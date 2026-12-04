//! The built-in agent (docs/plans/own-agent/home-agent.md, decisions 12–14, stage 1). On a Mac DuoWave runs Hermes in
//! its own Linux machine and connects it as one of «Свой агент»'s connections (crates/duowave-apps/src/mcp/
//! agent_link.rs), so the chat, works, questions and «Стоп» do not tell it from an agent the person connected. On
//! Windows and Linux the person connects their own for now.
//!
//! - the machine: `machine_macos.rs`; its files: `install.rs`; which machine: `release.rs`;
//! - Hermes's settings: `config.rs`;
//! - the door to the model and the home line: `door.rs`; the internet: `proxy.rs`;
//! - the panel's routes: `routes.rs`.
//!
//! Folders, under `DATA_DIR/agent`: `box/<number>` (the release's kernel and disk), `machine` (the disk it runs on),
//! `hermes/home` (Hermes's home: its notes, skills, sessions), `policy` (DuoWave's settings for Hermes), `logs`
//! (the console, the hosts it opened). In the home folder: `Agent` and `Projects`, shared with the machine.

pub mod config;
pub mod door;
#[cfg(target_os = "macos")]
pub mod install;
#[cfg(target_os = "macos")]
pub mod machine_macos;
pub mod proxy;
pub mod release;
pub mod rights;
pub mod routes;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::access::AccessService;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::mcp::agent_link::AgentLinks;
use crate::secrets::SecretsService;
use crate::settings::SettingsService;

/// What the person chose, and what keeps the connection the same across starts.
pub const OWN_AGENT: SettingDefinition<OwnAgentSetting> = SettingDefinition {
    key: "own_agent",
    scope: SettingScope::Global,
    description: "Встроенный агент",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentSetting {
    /// The person turned it on.
    #[serde(default)]
    pub on: bool,
    /// The loopback port DuoWave reaches Hermes's API at: kept, so the connection keeps its address.
    #[serde(default)]
    pub port: Option<u16>,
    /// Its connection in «Свой агент».
    #[serde(default)]
    pub link: Option<String>,
}

/// Where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Not on this computer: Windows, Linux, or a gateway without the desktop app.
    Unsupported,
    Off,
    Downloading,
    Unpacking,
    Starting,
    Running,
    Stopping,
    Failed,
}

/// What the panel shows (crates/duowave-pc/src/own_agent/routes.rs).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentStatus {
    pub supported: bool,
    /// Why not here, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
    pub on: bool,
    pub phase: Phase,
    pub bytes: u64,
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Three failures in five minutes: it waits for «Повторить».
    pub paused: bool,
    /// What it takes, said before the tap: memory (the disk) and RAM, in MB.
    pub disk_mb: u64,
    pub ram_mb: u64,
    /// Its connection in «Свой агент»: the panel shows it as the built-in one, not among the connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub hermes: &'static str,
}

/// «Что ему можно» as the panel reads it (`GET /api/v1/own-agent/rights`): the rights, and the hosts refused while their
/// right asks, the newest first, for «Разрешить».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RightsView {
    #[serde(flatten)]
    pub rights: rights::Rights,
    pub asked: Vec<String>,
}

/// The machine as the panel's «Его компьютер» shows it (docs/plans/one-interface.md, stage 10): running, and its memory
/// and its own disk now when it says them (agent-box/control `stats`; a machine from before the word says nothing).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryUse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<DiskUse>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryUse {
    pub used_mb: u64,
    pub total_mb: u64,
}

/// In GB, to a tenth.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUse {
    pub used_gb: f64,
    pub total_gb: f64,
}

/// What `stats` answers, in KB: `mem <total> <available> disk <size> <used>`. A part that is not there or not a
/// number is not said.
pub fn stats_of(answer: &str) -> (Option<MemoryUse>, Option<DiskUse>) {
    let words: Vec<&str> = answer.split_whitespace().collect();
    let pair = |name: &str| -> Option<(u64, u64)> {
        let at = words.iter().position(|word| *word == name)?;
        Some((words.get(at + 1)?.parse().ok()?, words.get(at + 2)?.parse().ok()?))
    };
    let memory = pair("mem")
        .filter(|(total, _)| *total > 0)
        .map(|(total, available)| MemoryUse { used_mb: (total - available.min(total)) / 1024, total_mb: total / 1024 });
    let gb = |kb: u64| (kb as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
    let disk = pair("disk")
        .filter(|(size, _)| *size > 0)
        .map(|(size, used)| DiskUse { used_gb: gb(used.min(size)), total_gb: gb(size) });
    (memory, disk)
}

/// The machine's logs the panel reads: the hosts it opened or was refused (`net.log`, a JSON line each) and its
/// console (`console.log`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Net,
    Console,
}

impl LogKind {
    pub fn parse(text: &str) -> Option<LogKind> {
        match text {
            "net" => Some(LogKind::Net),
            "console" => Some(LogKind::Console),
            _ => None,
        }
    }
}

/// The most of a log's end read for its tail.
const TAIL_BYTES: u64 = 512 * 1024;
/// A line longer than this is cut.
const LINE_MAX: usize = 2000;

/// A console's line as people read it: its colours and other escapes out, its control characters but tabs dropped.
fn plain_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                // CSI: parameters, then one final byte.
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: up to BEL or ST.
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.peek() == Some(&'\\')) {
                            if c == '\u{1b}' {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            }
            continue;
        }
        if c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    if out.chars().count() > LINE_MAX {
        out = out.chars().take(LINE_MAX).collect::<String>() + "…";
    }
    out
}

/// The last `lines` lines of a file, oldest first; none when there is no file.
pub fn tail_lines(file: &Path, lines: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut opened) = std::fs::File::open(file) else { return Vec::new() };
    let size = opened.metadata().map(|meta| meta.len()).unwrap_or(0);
    let from = size.saturating_sub(TAIL_BYTES);
    if opened.seek(SeekFrom::Start(from)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if opened.take(TAIL_BYTES).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut all: Vec<&str> = text.split('\n').collect();
    // Read from the middle: the first line is only its end.
    if from > 0 && !all.is_empty() {
        all.remove(0);
    }
    if all.last().is_some_and(|last| last.is_empty()) {
        all.pop();
    }
    let skip = all.len().saturating_sub(lines);
    all.into_iter().skip(skip).map(|line| plain_line(line.trim_end_matches('\r'))).collect()
}

/// The last `lines` lines of a log in the folder `logs`: the hosts with their older file before them when the newer one
/// is short (proxy.rs turns `net.log` over into `net.log.1`).
fn log_of(logs: &Path, kind: LogKind, lines: usize) -> Vec<String> {
    let file = logs.join(match kind {
        LogKind::Net => "net.log",
        LogKind::Console => "console.log",
    });
    let mut tail = tail_lines(&file, lines);
    if kind == LogKind::Net && tail.len() < lines {
        let mut older = tail_lines(&file.with_extension("log.1"), lines - tail.len());
        older.append(&mut tail);
        tail = older;
    }
    tail
}

#[derive(Default)]
struct State {
    phase: Option<Phase>,
    bytes: u64,
    total: u64,
    error: Option<String>,
    paused: bool,
    failures: Vec<Instant>,
    next_try: Option<Instant>,
}

/// Where its folders are.
#[derive(Debug, Clone)]
pub struct Paths {
    /// `DATA_DIR/agent`.
    pub agent: PathBuf,
    /// The person's home folder, `~/DuoWave` in the desktop app.
    pub home_files: PathBuf,
}

impl Paths {
    pub fn hermes_home(&self) -> PathBuf {
        self.agent.join("hermes").join("home")
    }
    pub fn policy(&self) -> PathBuf {
        self.agent.join("policy")
    }
    pub fn machine(&self) -> PathBuf {
        self.agent.join("machine")
    }
    pub fn logs(&self) -> PathBuf {
        self.agent.join("logs")
    }
    pub fn boxes(&self) -> PathBuf {
        self.agent.join("box").join(release::BOX_VERSION)
    }
    pub fn agent_folder(&self) -> PathBuf {
        self.home_files.join(AGENT_FOLDER)
    }
    pub fn projects_folder(&self) -> PathBuf {
        self.home_files.join(crate::bus::providers::files::PROJECTS)
    }
}

/// The secret of Hermes's own API key (its API server's, inside the machine).
const API_KEY: &str = "own-agent:api-key";
/// The secret of the home line's key its connection got: the door adds it to the machine's calls.
const HOME_KEY: &str = "own-agent:home-key";
/// Failures this close together pause it.
#[cfg(target_os = "macos")]
const FAILURES: usize = 3;
#[cfg(target_os = "macos")]
const FAILURE_WINDOW: Duration = Duration::from_secs(300);
/// How long Hermes may take to answer after the machine started (its first start seeds its home).
#[cfg(target_os = "macos")]
const HERMES_READY: Duration = Duration::from_secs(240);
/// The supervisor looks this often.
const LOOK_EVERY: Duration = Duration::from_secs(30);
/// The machine's clock is set again this often (a Mac's sleep stops it).
#[cfg(target_os = "macos")]
const CLOCK_EVERY: Duration = Duration::from_secs(300);
/// vsock ports (agent-box/README.md).
pub const DOOR_PORT: u32 = 7781;
pub const PROXY_PORT: u32 = 3128;
pub const API_PORT: u32 = 8642;
pub const CONTROL_PORT: u32 = 1024;

/// The built-in agent's service.
pub struct OwnAgent {
    paths: Paths,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    access: Arc<AccessService>,
    links: Arc<AgentLinks>,
    door: Arc<door::Door>,
    net: Arc<proxy::NetLog>,
    /// Why it cannot run here; Ok when it can.
    supported: Result<(), String>,
    /// AGENT_BOX_FILE: a machine built here, instead of the release's.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    local_box: Option<PathBuf>,
    state: Mutex<State>,
    wake: Notify,
    stop: CancellationToken,
    /// The bringing up under way (a download, an unpacking, a start): «Выключить» and «Удалить» cut it short.
    bringing: Mutex<Option<CancellationToken>>,
    #[cfg(target_os = "macos")]
    running: tokio::sync::Mutex<Option<run::Running>>,
    /// The outside servers passed to it (docs/plans/own-agent/result-cards.md, stage 7), as Hermes got them at its
    /// start and as seen at the last look.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    servers: Mutex<ServersSeen>,
}

/// The list of outside servers' tools, each as one line (agent_servers.rs, `signature`).
#[derive(Default)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct ServersSeen {
    started: Option<String>,
    seen: Option<String>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl OwnAgent {
    /// The service for this computer. `managed` — the desktop app runs this gateway (its signature may run machines);
    /// `local_box` — AGENT_BOX_FILE.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        paths: Paths,
        gateway_port: u16,
        managed: bool,
        local_box: Option<PathBuf>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        access: Arc<AccessService>,
        links: Arc<AgentLinks>,
    ) -> Arc<OwnAgent> {
        let supported = if !cfg!(target_os = "macos") {
            Err(crate::tr!("Встроенный агент пока есть только на Mac. Здесь подключите своего."))
        } else if !managed && local_box.is_none() {
            Err(crate::tr!("Встроенный агент работает в приложении DuoWave для Mac."))
        } else {
            Ok(())
        };
        let net = Arc::new(proxy::NetLog::new(Some(paths.logs().join("net.log"))));
        // Its rights reach Hermes's approvals and its tasks' note through its connection (rights.rs).
        // A task's chat files are given at the machine's places (docs/plans/chat-attach.md, 3.4).
        let rules = MachineRules { rules: rights::StoredRules(settings.clone()), home: paths.home_files.clone() };
        links.set_own_rules(Arc::new(rules));
        Arc::new(OwnAgent {
            paths,
            settings,
            secrets,
            access,
            links,
            door: door::Door::new(gateway_port),
            net,
            supported,
            local_box,
            state: Mutex::new(State::default()),
            wake: Notify::new(),
            stop: CancellationToken::new(),
            bringing: Mutex::new(None),
            #[cfg(target_os = "macos")]
            running: tokio::sync::Mutex::new(None),
            servers: Mutex::new(ServersSeen::default()),
        })
    }

    fn setting(&self) -> OwnAgentSetting {
        self.settings.get(&OWN_AGENT, None).unwrap_or_default()
    }

    fn keep(&self, setting: &OwnAgentSetting) {
        if let Err(error) = self.settings.set(&OWN_AGENT, setting, None) {
            tracing::warn!(target: "own_agent", "the setting was not kept: {}", error.message);
        }
    }

    /// RAM given to the machine: 4 GB on a Mac with 16 GB or more, else 2 GB.
    fn ram_mb(&self) -> u64 {
        let total = crate::operations::system_memory::read_counters().map(|counters| counters.total_mb).unwrap_or(0);
        if total >= 16 * 1024 {
            4096
        } else {
            2048
        }
    }

    /// What it takes on the disk: the release's file, unpacked.
    fn disk_mb(&self) -> u64 {
        release::file_here().map(|file| file.size * 4 / (1024 * 1024)).unwrap_or(6000)
    }

    pub fn status(&self) -> OwnAgentStatus {
        let setting = self.setting();
        let state = locked(&self.state);
        let phase = match (&self.supported, state.phase) {
            (Err(_), _) => Phase::Unsupported,
            (Ok(()), Some(phase)) => phase,
            (Ok(()), None) => Phase::Off,
        };
        OwnAgentStatus {
            supported: self.supported.is_ok(),
            why_not: self.supported.clone().err(),
            on: setting.on,
            phase,
            bytes: state.bytes,
            total: state.total,
            error: state.error.clone(),
            paused: state.paused,
            disk_mb: self.disk_mb(),
            ram_mb: self.ram_mb(),
            link: setting.link,
            hermes: release::HERMES_VERSION,
        }
    }

    #[cfg(target_os = "macos")]
    fn phase(&self, phase: Phase) {
        let mut state = locked(&self.state);
        state.phase = Some(phase);
        if !matches!(phase, Phase::Downloading | Phase::Unpacking) {
            state.bytes = 0;
            state.total = 0;
        }
    }

    /// «Включить агента на этом Mac».
    pub fn turn_on(&self) -> Result<(), String> {
        self.supported.clone()?;
        let mut setting = self.setting();
        setting.on = true;
        self.keep(&setting);
        {
            let mut state = locked(&self.state);
            state.paused = false;
            state.failures.clear();
            state.error = None;
            state.next_try = None;
        }
        self.wake.notify_one();
        Ok(())
    }

    /// «Выключить»: the machine stops, its files stay.
    pub fn turn_off(&self) {
        let mut setting = self.setting();
        setting.on = false;
        self.keep(&setting);
        self.cut_short();
        self.wake.notify_one();
    }

    /// A download or a start under way stops.
    fn cut_short(&self) {
        if let Some(bringing) = locked(&self.bringing).take() {
            bringing.cancel();
        }
    }

    /// «Повторить» after three failures.
    pub fn retry(&self) {
        {
            let mut state = locked(&self.state);
            state.paused = false;
            state.failures.clear();
            state.error = None;
            state.next_try = None;
        }
        self.wake.notify_one();
    }

    /// «Удалить»: the machine, its files and its connection go; Hermes's notes too unless `keep_notes`.
    pub async fn remove(&self, keep_notes: bool) -> Result<(), String> {
        let mut setting = self.setting();
        setting.on = false;
        self.keep(&setting);
        self.cut_short();
        self.halt(Duration::from_secs(8)).await;
        if let Some(link) = setting.link.take() {
            if let Err(error) = self.links.disconnect(&self.access.keys, None, &link) {
                tracing::info!(target: "own_agent", "its connection was not there: {}", error.message);
            }
        }
        setting.port = None;
        self.keep(&setting);
        self.door.set_key(None);
        let _ = self.secrets.delete(HOME_KEY);
        let _ = self.secrets.delete(API_KEY);
        let mut gone = vec![self.paths.agent.join("box"), self.paths.machine(), self.paths.policy(), self.paths.logs()];
        if !keep_notes {
            gone.push(self.paths.agent.join("hermes"));
        }
        for folder in gone {
            if folder.exists() {
                std::fs::remove_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
            }
        }
        *locked(&self.state) = State::default();
        tracing::info!(target: "own_agent", "the built-in agent is removed{}", if keep_notes { ", its notes kept" } else { "" });
        Ok(())
    }

    /// At the gateway's start: it runs again when it was on.
    pub fn start(self: &Arc<Self>) {
        if self.supported.is_err() {
            return;
        }
        let weak: Weak<OwnAgent> = Arc::downgrade(self);
        let stop = self.stop.clone();
        tokio::spawn(async move {
            loop {
                let Some(this) = weak.upgrade() else { break };
                this.settle().await;
                let wake = async {
                    tokio::select! {
                        _ = this.wake.notified() => {}
                        _ = tokio::time::sleep(LOOK_EVERY) => {}
                    }
                };
                tokio::select! {
                    _ = wake => {}
                    _ = stop.cancelled() => break,
                }
            }
        });
    }

    /// The gateway ends: the machine is asked to stop and given a little time.
    pub async fn shutdown(&self) {
        self.stop.cancel();
        self.halt(Duration::from_secs(4)).await;
    }

    #[cfg(target_os = "macos")]
    fn failed(&self, why: String) {
        tracing::warn!(target: "own_agent", "{why}");
        let mut state = locked(&self.state);
        let now = Instant::now();
        state.failures.retain(|at| now.duration_since(*at) < FAILURE_WINDOW);
        state.failures.push(now);
        state.phase = Some(Phase::Failed);
        if state.failures.len() >= FAILURES {
            state.paused = true;
            state.error = Some(crate::tr!(
                "Агент не запустился {count} раза за 5 минут: {why}",
                count = &FAILURES.to_string(),
                why = &why
            ));
        } else {
            state.error = Some(why);
            let wait = if state.failures.len() == 1 { 2 } else { 10 };
            state.next_try = Some(now + Duration::from_secs(wait));
        }
    }

    #[cfg(not(target_os = "macos"))]
    async fn settle(self: &Arc<Self>) {}

    #[cfg(not(target_os = "macos"))]
    async fn halt(&self, _grace: Duration) {}

    /// The supervisor's look: on and not running — up; off and running — down; a machine that stopped by itself is
    /// a failure.
    #[cfg(target_os = "macos")]
    async fn settle(self: &Arc<Self>) {
        let wanted = self.setting().on;
        let (paused, next_try) = {
            let state = locked(&self.state);
            (state.paused, state.next_try)
        };
        if !wanted {
            self.halt(Duration::from_secs(8)).await;
            self.phase(Phase::Off);
            return;
        }
        {
            let mut running = self.running.lock().await;
            if let Some(run) = running.as_mut() {
                match run.machine.state().await {
                    machine_macos::MachineState::Running => {
                        run.keep_time().await;
                        drop(running);
                        self.follow_servers().await;
                        return;
                    }
                    other => {
                        let run = running.take().expect("running");
                        run.end();
                        drop(running);
                        self.failed(crate::tr!(
                            "машина агента остановилась сама ({state}).",
                            state = &format!("{other:?}")
                        ));
                        return;
                    }
                }
            }
        }
        if paused || next_try.is_some_and(|at| Instant::now() < at) || self.stop.is_cancelled() {
            return;
        }
        locked(&self.state).next_try = None;
        if let Err(why) = self.bring_up().await {
            self.halt(Duration::from_secs(2)).await;
            *locked(&self.bringing) = None;
            if self.setting().on && !self.stop.is_cancelled() {
                self.failed(why);
            } else {
                // Turned off while it came up: not a failure.
                self.phase(Phase::Off);
            }
        }
    }

    /// The outside servers it may use changed (agent_servers.rs): Hermes reads DuoWave's tools only at its start, so
    /// it restarts once the new list is the same at two looks in a row (a server that drops and comes back changes
    /// nothing) and no task of it is going.
    #[cfg(target_os = "macos")]
    async fn follow_servers(&self) {
        let now = self.links.servers_signature();
        let (started, seen) = {
            let mut servers = locked(&self.servers);
            (servers.started.clone(), servers.seen.replace(now.clone()))
        };
        if started.as_ref() == Some(&now) || seen.as_ref() != Some(&now) {
            return;
        }
        let setting = self.setting();
        let (Some(link), Some(port), Some(api_key)) = (setting.link, setting.port, self.secrets.get(API_KEY)) else {
            return;
        };
        if self.links.busy(&link) {
            return;
        }
        tracing::info!(target: "own_agent", "the servers passed to it changed: Hermes restarts to read them");
        let address = format!("http://127.0.0.1:{port}");
        match self.restart_hermes(&address, &api_key, &self.stop.clone()).await {
            Ok(()) => locked(&self.servers).started = Some(now),
            Err(why) => tracing::warn!(target: "own_agent", "Hermes did not restart for the servers: {why}"),
        }
    }

    /// Asks the machine to stop and waits `grace`; then it is switched off.
    #[cfg(target_os = "macos")]
    async fn halt(&self, grace: Duration) {
        let Some(run) = self.running.lock().await.take() else { return };
        self.phase(Phase::Stopping);
        run.halt(grace).await;
        self.door.set_key(None);
        self.phase(Phase::Off);
        tracing::info!(target: "own_agent", "the agent's machine stopped");
    }

    /// The machine ready, started, Hermes answering, the connection made.
    #[cfg(target_os = "macos")]
    async fn bring_up(self: &Arc<Self>) -> Result<(), String> {
        let source = match (&self.local_box, release::file_here()) {
            (Some(path), _) => install::Source::Local(path.clone()),
            (None, Some(file)) => install::Source::Release(*file),
            (None, None) => {
                return Err(crate::tr!("Машина для агента ещё не выпущена для этой версии DuoWave."));
            }
        };
        let this = self.clone();
        let step = move |step: install::Step| {
            let mut state = locked(&this.state);
            match step {
                install::Step::Download { bytes, total } => {
                    state.phase = Some(Phase::Downloading);
                    (state.bytes, state.total) = (bytes, total);
                }
                install::Step::Unpack { bytes, total } => {
                    state.phase = Some(Phase::Unpacking);
                    (state.bytes, state.total) = (bytes, total);
                }
            }
        };
        let cancel = self.stop.child_token();
        *locked(&self.bringing) = Some(cancel.clone());
        let files = install::prepare(&self.paths.boxes(), source, &step, &cancel).await?;
        if cancel.is_cancelled() {
            return Err(crate::tr!("Остановлено."));
        }
        self.phase(Phase::Starting);
        let api_key = match self.secrets.get(API_KEY) {
            Some(key) => key,
            None => {
                let key = crate::utils::ids::random_hex(24);
                self.secrets.set(API_KEY, Some(&key)).map_err(|error| error.message)?;
                key
            }
        };
        config::write(&self.paths.policy(), &api_key).map_err(|error| format!("Hermes's settings: {error}"))?;
        for folder in
            [self.paths.hermes_home(), self.paths.agent_folder(), self.paths.projects_folder(), self.paths.logs()]
        {
            std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        // The cards' examples (docs/plans/own-agent/result-cards.md): anew before each start.
        config::write_skills(&self.paths.hermes_home()).map_err(|error| format!("Hermes's skill: {error}"))?;
        let root = install::root_disk(&self.paths.machine(), &files)?;
        let mut setting = self.setting();
        // A connection kept from an earlier start: its key is on the door before Hermes starts, so Hermes finds
        // DuoWave's tools at its start (a server it could not reach then, it tries again only after 5 minutes).
        if let Some(port) = setting.port {
            if self.kept_link(&format!("http://127.0.0.1:{port}")).is_some() {
                self.door.set_key(self.secrets.get(HOME_KEY));
            }
        }
        let run = run::Running::start(run::Start {
            files: &files,
            root: &root,
            paths: &self.paths,
            ram_mb: self.ram_mb(),
            port: setting.port,
            door: self.door.clone(),
            net: self.net.clone(),
            rules: {
                // The rights as stored at each connection (rights.rs): a change applies to the next one.
                let settings = self.settings.clone();
                Arc::new(move || proxy::Rules::now(&rights::read(&settings)))
            },
        })
        .await?;
        let address = format!("http://127.0.0.1:{}", run.port);
        if setting.port != Some(run.port) {
            setting.port = Some(run.port);
            self.keep(&setting);
        }
        let mut running = self.running.lock().await;
        *running = Some(run);
        drop(running);
        self.wait_for_hermes(&address, &api_key, &cancel).await?;
        if self.connect(&address, &api_key).await? {
            // A new connection: Hermes looked for DuoWave's tools before the door had the key, so it starts again.
            self.restart_hermes(&address, &api_key, &cancel).await?;
        }
        // The outside servers' tools it read at its start (follow_servers).
        let now = self.links.servers_signature();
        *locked(&self.servers) = ServersSeen { started: Some(now.clone()), seen: Some(now) };
        *locked(&self.bringing) = None;
        let mut state = locked(&self.state);
        state.phase = Some(Phase::Running);
        state.error = None;
        state.failures.clear();
        tracing::info!(target: "own_agent", "the built-in agent runs: Hermes {} at {address}", release::HERMES_VERSION);
        Ok(())
    }

    /// Hermes's API answers with its key.
    #[cfg(target_os = "macos")]
    async fn wait_for_hermes(&self, address: &str, key: &str, cancel: &CancellationToken) -> Result<(), String> {
        let client = crate::utils::http::client_builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|error| error.to_string())?;
        let until = Instant::now() + HERMES_READY;
        loop {
            if cancel.is_cancelled() {
                return Err(crate::tr!("Остановлено."));
            }
            if let Ok(answer) = client.get(format!("{address}/v1/models")).bearer_auth(key).send().await {
                if answer.status().is_success() {
                    return Ok(());
                }
            }
            let alive = match self.running.lock().await.as_ref() {
                Some(run) => run.machine.state().await == machine_macos::MachineState::Running,
                None => false,
            };
            if !alive {
                return Err(crate::tr!(
                    "Машина агента остановилась при запуске. Её журнал: {file}",
                    file = &self.paths.logs().join("console.log").display().to_string()
                ));
            }
            if Instant::now() > until {
                return Err(crate::tr!("Агент не ответил за 4 минуты."));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// Hermes in the machine stops and starts again (agent-box/control `restart`); its API answers again after.
    #[cfg(target_os = "macos")]
    async fn restart_hermes(&self, address: &str, key: &str, cancel: &CancellationToken) -> Result<(), String> {
        let asked = match self.running.lock().await.as_ref() {
            Some(run) => run.tell("restart").await,
            None => None,
        };
        if asked.as_deref() != Some("restarting") {
            tracing::warn!(target: "own_agent", "Hermes was not restarted ({asked:?}): DuoWave's tools come within 5 minutes");
            return Ok(());
        }
        // The old Hermes answers until it has stopped: the wait is for the new one.
        let client = crate::utils::http::client_builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|error| error.to_string())?;
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            let answer = client.get(format!("{address}/v1/models")).bearer_auth(key).send().await;
            if !answer.is_ok_and(|answer| answer.status().is_success()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        tracing::info!(target: "own_agent", "Hermes restarted with the home line's key");
        self.wait_for_hermes(address, key, cancel).await
    }

    /// The connection kept from an earlier start, when it is still there and still at `address`.
    #[cfg(target_os = "macos")]
    fn kept_link(&self, address: &str) -> Option<crate::mcp::agent_link::AgentLink> {
        let id = self.setting().link?;
        self.links.links().into_iter().find(|link| link.id == id && link.address == address)
    }

    /// Its connection in «Свой агент»: made once, kept with its address; the door gets its home line key. True when
    /// a new connection was made (and with it a new key).
    #[cfg(target_os = "macos")]
    async fn connect(&self, address: &str, api_key: &str) -> Result<bool, String> {
        let mut setting = self.setting();
        if let Some(link) = self.kept_link(address) {
            // A key made before a newer grant (`agent.servers`) is replaced: a new connection, and Hermes restarts.
            let current = self.links.has_all_grants(&self.access.keys, &link.id);
            if !current {
                tracing::info!(target: "own_agent", "its key lacks a newer grant: it connects anew");
            }
            if let Some(home_key) = self.secrets.get(HOME_KEY).filter(|_| current) {
                // The first built-in agents were connected as any agent («Hermes»): theirs is «Агент» now.
                if !link.own {
                    if let Err(error) = self.links.make_own(&link.id) {
                        tracing::warn!(target: "own_agent", "its connection keeps its old name: {}", error.message);
                    }
                }
                self.door.set_key(Some(home_key));
                return Ok(false);
            }
        }
        let kept = setting.link.as_ref().and_then(|id| self.links.links().into_iter().find(|link| &link.id == id));
        if let Some(old) = kept {
            let _ = self.links.disconnect(&self.access.keys, None, &old.id);
        }
        let connected = self
            .links
            .connect_own(&self.access.keys, address, api_key)
            .await
            .map_err(|error| crate::tr!("Агент не подключился: {why}", why = &error.message))?;
        let token = connected
            .snippet
            .map(|snippet| snippet.token)
            .ok_or_else(|| "the connection gave no key of the home line".to_string())?;
        self.secrets.set(HOME_KEY, Some(&token)).map_err(|error| error.message)?;
        self.door.set_key(Some(token));
        setting.link = Some(connected.link.id);
        self.keep(&setting);
        Ok(true)
    }

    /// The folders, for the routes and the hand sheet.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// «Что ему можно» (rights.rs): the rights as stored, and the hosts refused while asking.
    pub fn rights(&self) -> RightsView {
        let rights = rights::read(&self.settings);
        let asked = self.net.asked(&rights.hosts);
        RightsView { rights, asked }
    }

    /// A part of the rights from the panel over the stored ones: the proxy takes them at its next connection, Hermes's
    /// approvals at its next question.
    pub fn set_rights(
        &self,
        body: &serde_json::Value,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<RightsView, crate::platform::http::ApiError> {
        let next = rights::changed(rights::read(&self.settings), body)?;
        self.settings.set(&rights::OWN_AGENT_RIGHTS, &next, actor)?;
        tracing::info!(
            target: "own_agent",
            "the agent's rights: sites {:?}, commands {:?}, sending {:?}, home network {:?}, {} hosts allowed",
            next.sites,
            next.commands,
            next.purchases,
            next.home_network,
            next.hosts.len()
        );
        Ok(self.rights())
    }

    /// The last `lines` lines of one of the machine's logs, oldest first (docs/plans/one-interface.md, stage 10): the
    /// hosts with the file turned over before it (proxy.rs, `LOG_MAX`) when this one is short. A secret the gateway
    /// keeps never leaves in them.
    pub fn log_tail(&self, kind: LogKind, lines: usize) -> Vec<String> {
        log_of(&self.paths.logs(), kind, lines).into_iter().map(|line| self.secrets.redact(&line)).collect()
    }

    /// The machine now: running, with its memory and its own disk when it says them (agent-box/control `stats`).
    #[cfg(target_os = "macos")]
    pub async fn machine(&self) -> MachineView {
        let machine = self.running.lock().await.as_ref().map(|run| run.machine.clone());
        let Some(machine) = machine else { return MachineView { running: false, memory: None, disk: None } };
        if machine.state().await != machine_macos::MachineState::Running {
            return MachineView { running: false, memory: None, disk: None };
        }
        let (memory, disk) = run::tell(&machine, "stats").await.map(|answer| stats_of(&answer)).unwrap_or_default();
        MachineView { running: true, memory, disk }
    }

    #[cfg(not(target_os = "macos"))]
    pub async fn machine(&self) -> MachineView {
        MachineView { running: false, memory: None, disk: None }
    }
}

/// The machine and the tasks that serve its line.
#[cfg(target_os = "macos")]
mod run {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use super::machine_macos::{Machine, MachineSpec, MachineState, RawConnection};
    use super::{door, install, proxy, Paths, API_PORT, CONTROL_PORT, DOOR_PORT, PROXY_PORT};

    pub struct Start<'a> {
        pub files: &'a install::BoxFiles,
        pub root: &'a Path,
        pub paths: &'a Paths,
        pub ram_mb: u64,
        /// The loopback port kept from before.
        pub port: Option<u16>,
        pub door: Arc<door::Door>,
        pub net: Arc<proxy::NetLog>,
        /// The proxy's rules for each connection (the agent's rights).
        pub rules: Arc<dyn Fn() -> proxy::Rules + Send + Sync>,
    }

    /// One word to a machine's control port (agent-box/control); its answer.
    pub(super) async fn tell(machine: &Machine, word: &str) -> Option<String> {
        let raw = machine.connect(CONTROL_PORT).await.ok()?;
        let mut stream = raw.into_stream().ok()?;
        stream.write_all(format!("{word}\n").as_bytes()).await.ok()?;
        let mut answer = vec![0u8; 256];
        let read = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut answer)).await.ok()?.ok()?;
        Some(String::from_utf8_lossy(&answer[..read]).trim().to_string())
    }

    pub struct Running {
        pub machine: Arc<Machine>,
        /// Hermes's API on this computer's loopback.
        pub port: u16,
        tasks: Vec<JoinHandle<()>>,
        clock: Instant,
    }

    impl Running {
        pub async fn start(start: Start<'_>) -> Result<Running, String> {
            let cpus = std::thread::available_parallelism().map(|cpus| cpus.get()).unwrap_or(4).clamp(2, 4);
            // SAFETY: plain getters.
            let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
            let paths = start.paths;
            let spec = MachineSpec {
                kernel: start.files.kernel.clone(),
                disk: start.root.to_path_buf(),
                console: paths.logs().join("console.log"),
                shares: vec![
                    ("duowave-policy".into(), paths.policy(), true),
                    ("hermes-home".into(), paths.hermes_home(), false),
                    ("agent-folder".into(), paths.agent_folder(), false),
                    ("projects-folder".into(), paths.projects_folder(), false),
                ],
                cpus,
                memory_mb: start.ram_mb,
                command_line: format!(
                    "console=hvc0 root=/dev/vda rw rootfstype=ext4 init=/duowave/init loglevel=4 duowave.uid={uid} duowave.gid={gid}"
                ),
                listen: vec![DOOR_PORT, PROXY_PORT],
            };
            // The loopback port first, so a port that is taken stops nothing.
            let listener = match start.port {
                Some(port) => match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                    Ok(listener) => listener,
                    Err(_) => {
                        tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(|error| error.to_string())?
                    }
                },
                None => tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(|error| error.to_string())?,
            };
            let port = listener.local_addr().map_err(|error| error.to_string())?.port();
            let (incoming_tx, mut incoming_rx) = mpsc::unbounded_channel::<RawConnection>();
            let machine = Arc::new(Machine::start(spec, incoming_tx).await?);
            let mut tasks = Vec::new();

            // The machine's calls: the door to the gateway, and the internet.
            let (door_tx, door_rx) = mpsc::unbounded_channel();
            let router = door::router(start.door.clone());
            tasks.push(tokio::spawn(async move {
                if let Err(error) = axum::serve(door::Incoming::new(door_rx), router).await {
                    tracing::warn!(target: "own_agent", "the door stopped: {error}");
                }
            }));
            let net = start.net.clone();
            let rules = start.rules.clone();
            tasks.push(tokio::spawn(async move {
                while let Some(raw) = incoming_rx.recv().await {
                    let port = raw.port;
                    let stream = match raw.into_stream() {
                        Ok(stream) => stream,
                        Err(error) => {
                            tracing::warn!(target: "own_agent", "a connection from the machine did not open: {error}");
                            continue;
                        }
                    };
                    match port {
                        DOOR_PORT => {
                            let _ = door_tx.send(stream);
                        }
                        PROXY_PORT => {
                            let (net, rules) = (net.clone(), rules.clone());
                            tokio::spawn(async move { proxy::serve(stream, &net, rules()).await });
                        }
                        other => tracing::info!(target: "own_agent", "the machine called port {other}: not ours"),
                    }
                }
            }));

            // Hermes's API, on this computer's loopback only.
            let to = machine.clone();
            tasks.push(tokio::spawn(async move {
                loop {
                    let Ok((mut client, _)) = listener.accept().await else { continue };
                    let machine = to.clone();
                    tokio::spawn(async move {
                        let stream = match machine
                            .connect(API_PORT)
                            .await
                            .and_then(|raw| raw.into_stream().map_err(|e| e.to_string()))
                        {
                            Ok(stream) => stream,
                            Err(why) => {
                                tracing::debug!(target: "own_agent", "Hermes's API is not there: {why}");
                                return;
                            }
                        };
                        let mut stream = stream;
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut stream).await;
                    });
                }
            }));
            let running = Running { machine, port, tasks, clock: Instant::now() - Duration::from_secs(3600) };
            running.say_time().await;
            Ok(running)
        }

        /// One word to the machine's control port; its answer.
        pub(super) async fn tell(&self, word: &str) -> Option<String> {
            tell(&self.machine, word).await
        }

        async fn say_time(&self) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or(0);
            if self.tell(&format!("time {now}")).await.as_deref() != Some("ok") {
                tracing::debug!(target: "own_agent", "the machine's clock was not set (yet)");
            }
        }

        /// The machine's clock again, after a while or after the Mac slept.
        pub async fn keep_time(&mut self) {
            if self.clock.elapsed() >= super::CLOCK_EVERY {
                self.clock = Instant::now();
                self.say_time().await;
            }
        }

        /// The machine asked to stop, `grace` to do it, then switched off; the line's tasks end.
        pub async fn halt(self, grace: Duration) {
            let asked = self.tell("stop").await;
            tracing::info!(target: "own_agent", "the machine was asked to stop: {}", asked.as_deref().unwrap_or("no answer"));
            let until = Instant::now() + grace;
            while Instant::now() < until {
                if self.machine.state().await == MachineState::Stopped {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            if self.machine.state().await != MachineState::Stopped {
                if let Err(why) = self.machine.stop().await {
                    tracing::warn!(target: "own_agent", "the machine did not switch off: {why}");
                }
            }
            self.end();
        }

        /// The line's tasks end; the machine goes with the last reference.
        pub fn end(self) {
            for task in &self.tasks {
                task.abort();
            }
        }
    }
}

/// The home folder inside the agent's machine: its `Agent` and `Projects` are shared there (agent-box/init). Defined
/// once with the shared folders' names, where an agent's card maps its paths back (duowave-apps, mcp/agent_media.rs).
pub use crate::mcp::agent_media::MACHINE_HOME;
use crate::mcp::agent_media::{AGENT_FOLDER, SHARED_FOLDERS};
/// Where a file of the home folder the machine does not see is copied for a task: `Agent/Chat`.
const COPIED: &str = "Chat";

/// The built-in agent's rights, and its home folder: a task's files at the machine's places.
struct MachineRules {
    rules: rights::StoredRules,
    home: PathBuf,
}

impl crate::mcp::agent_link::OwnRules for MachineRules {
    fn approval(&self) -> Option<bool> {
        self.rules.approval()
    }

    fn note(&self) -> Option<String> {
        self.rules.note()
    }

    fn task(&self, task: &str) -> String {
        task_in_machine(task, &self.home)
    }
}

/// A task's lines that are a file of the home folder (`- /Users/…/DuoWave/Projects/Ремонт/смета.csv`, as a work's
/// brief lists the chat's files) at the machine's places: `Projects` and `Agent` are shared with it as they are; a file
/// of another folder — the general chat's `Chat` above all — is copied into `Agent/Chat/` and given there (the owner's
/// choice on 03.12.2026). On a Mac the copy is an APFS clone and takes no room; it stays for later works. The same file
/// copied before is given again, not copied anew.
pub fn task_in_machine(task: &str, home: &Path) -> String {
    let home_text = home.to_string_lossy().trim_end_matches('/').to_string();
    task.lines()
        .map(|line| {
            let Some(path) = line.strip_prefix("- ").filter(|path| path.starts_with(&format!("{home_text}/"))) else {
                return line.to_string();
            };
            let rest = &path[home_text.len() + 1..];
            let shared = SHARED_FOLDERS
                .iter()
                .any(|folder| rest.strip_prefix(folder).is_some_and(|after| after.starts_with('/')));
            if shared {
                return format!("- {MACHINE_HOME}/{rest}");
            }
            match copy_for_machine(Path::new(path), &home.join(AGENT_FOLDER).join(COPIED)) {
                Some(name) => format!("- {MACHINE_HOME}/{AGENT_FOLDER}/{COPIED}/{name}"),
                None => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A file copied into a folder the machine sees: its name there. The same file copied before (its name, its size) is
/// not copied again; a name taken by another file gets « (2)».
fn copy_for_machine(source: &Path, folder: &Path) -> Option<String> {
    let name = source.file_name()?.to_string_lossy().to_string();
    let size = std::fs::metadata(source).ok()?.len();
    std::fs::create_dir_all(folder).ok()?;
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), format!(".{extension}")),
        _ => (name.clone(), String::new()),
    };
    for n in 1.. {
        let candidate = if n == 1 { name.clone() } else { format!("{stem} ({n}){extension}") };
        let target = folder.join(&candidate);
        match std::fs::metadata(&target) {
            Ok(meta) if meta.len() == size => return Some(candidate),
            Ok(_) => continue,
            Err(_) => {
                if let Err(error) = std::fs::copy(source, &target) {
                    tracing::warn!(target: "own_agent", "a chat's file is not copied for the agent: {error}");
                    return None;
                }
                return Some(candidate);
            }
        }
    }
    None
}

/// The folders for this computer: `DATA_DIR/agent` and the home folder.
pub fn paths_of(data_dir: &Path, home_files: Option<&Path>) -> Paths {
    Paths {
        agent: data_dir.join("agent"),
        home_files: home_files.map(Path::to_path_buf).unwrap_or_else(|| data_dir.join("files").join("home")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tasks_files_are_given_where_the_machine_sees_them() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("DuoWave");
        std::fs::create_dir_all(home.join("Chat")).unwrap();
        std::fs::write(home.join("Chat").join("кот.jpg"), b"cat").unwrap();
        std::fs::create_dir_all(home.join("Agent").join("Chat")).unwrap();
        std::fs::write(home.join("Agent").join("Chat").join("кот.jpg"), b"another").unwrap();
        let home_text = home.display().to_string();
        let task = format!(
            "сравни\n\nFiles attached in the chat (read them whole):\n- {home_text}/Projects/Ремонт/смета.csv\n- \
             {home_text}/Chat/кот.jpg\n- /elsewhere/x.txt"
        );
        let given = task_in_machine(&task, &home);
        assert_eq!(
            given,
            "сравни\n\nFiles attached in the chat (read them whole):\n- /opt/data/DuoWave/Projects/Ремонт/смета.csv\n- \
             /opt/data/DuoWave/Agent/Chat/кот (2).jpg\n- /elsewhere/x.txt"
        );
        assert_eq!(std::fs::read(home.join("Agent").join("Chat").join("кот (2).jpg")).unwrap(), b"cat");
        assert_eq!(task_in_machine(&task, &home), given, "the same file is given again, not copied anew");
        assert!(!home.join("Agent").join("Chat").join("кот (3).jpg").exists());
    }

    #[test]
    fn reads_the_machines_memory_and_disk_from_its_word() {
        let (memory, disk) = stats_of("mem 4028716 3000000 disk 8191416 2097152");
        assert_eq!(memory, Some(MemoryUse { used_mb: 1004, total_mb: 3934 }));
        assert_eq!(disk, Some(DiskUse { used_gb: 2.0, total_gb: 7.8 }));
        assert_eq!(
            serde_json::to_value(MachineView { running: true, memory, disk }).unwrap(),
            serde_json::json!({
                "running": true,
                "memory": { "usedMb": 1004, "totalMb": 3934 },
                "disk": { "usedGb": 2.0, "totalGb": 7.8 },
            })
        );
        // A machine from before the word, a broken answer, nothing at all: nothing is said.
        assert_eq!(stats_of("unknown: stats"), (None, None));
        assert_eq!(stats_of("mem x 1 disk 0 0"), (None, None));
        assert_eq!(stats_of(""), (None, None));
        // More available than there is (a racing read) is none used.
        assert_eq!(stats_of("mem 2048 4096").0, Some(MemoryUse { used_mb: 0, total_mb: 2 }));
        let stopped = MachineView { running: false, memory: None, disk: None };
        assert_eq!(serde_json::to_value(stopped).unwrap(), serde_json::json!({ "running": false }));
    }

    #[test]
    fn a_consoles_line_loses_its_escapes_and_a_long_one_is_cut() {
        assert_eq!(plain_line("\u{1b}[1;32m[ OK ]\u{1b}[0m Started\tHermes\r"), "[ OK ] Started\tHermes");
        assert_eq!(plain_line("\u{1b}]0;title\u{7}after"), "after");
        assert_eq!(plain_line("a\u{1b}]8;;http://x\u{1b}\\b"), "ab");
        assert_eq!(plain_line("bell\u{7} and nul\u{0}"), "bell and nul");
        let long = plain_line(&"я".repeat(LINE_MAX + 10));
        assert_eq!(long.chars().count(), LINE_MAX + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn the_tail_of_a_log_is_its_last_lines_the_hosts_with_their_older_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(log_of(dir.path(), LogKind::Console, 10).is_empty(), "no file: no lines");
        std::fs::write(dir.path().join("console.log"), "one\r\ntwo\nthree\n").unwrap();
        assert_eq!(log_of(dir.path(), LogKind::Console, 2), ["two", "three"]);
        assert_eq!(log_of(dir.path(), LogKind::Console, 10), ["one", "two", "three"]);
        std::fs::write(dir.path().join("net.log.1"), "{\"host\":\"a\"}\n{\"host\":\"b\"}\n").unwrap();
        std::fs::write(dir.path().join("net.log"), "{\"host\":\"c\"}\n").unwrap();
        assert_eq!(log_of(dir.path(), LogKind::Net, 2), ["{\"host\":\"b\"}", "{\"host\":\"c\"}"]);
        assert_eq!(log_of(dir.path(), LogKind::Net, 1), ["{\"host\":\"c\"}"]);
        // Past the bytes read from its end, a long log gives its last whole lines only.
        let mut big = String::new();
        for at in 0..60_000 {
            big.push_str(&format!("line {at:05}\n"));
        }
        std::fs::write(dir.path().join("console.log"), &big).unwrap();
        let tail = log_of(dir.path(), LogKind::Console, 100_000);
        assert_eq!(tail.last().map(String::as_str), Some("line 59999"));
        assert!(tail.iter().all(|line| line.starts_with("line ") && line.len() == 10), "no cut line");
        assert!((tail.len() as u64) < TAIL_BYTES / 10 + 1);
    }
}
