//! The built-in agent (docs/plans/own-agent/home-agent.md, decisions 12–14, stage 1). DuoWave runs an agent in a Linux
//! machine of its own and connects it as one of «Свой агент»'s connections (crates/duowave-apps/src/mcp/
//! agent_link.rs), so the chat, works, questions and «Стоп» do not tell it from an agent the person connected. Which
//! machine it is depends on the computer (docs/plans/own-agent/agent-on-windows-linux.md): Virtualization.framework on
//! a Mac, libkrun on Linux, a WSL container session on Windows, and a sibling container beside a gateway in Docker
//! (AGENT_MACHINE=container, deploy/server/agent.yaml; docs/plans/self-host.md, stage 1). All keep one contract.
//!
//! The machine is one of the boxes (`boxes.rs`, docs/plans/own-agent/light-box-build.md): Hermes by default, or the
//! light box with FreeHand. One runs at a time, under the same connection «Агент», key and loopback port.
//!
//! - the boxes: `boxes.rs`; the machine: `machine.rs`, the one file that knows the kinds (`machine_macos.rs`,
//!   `machine_krun.rs` with its worker `worker.rs` and fence `fence_linux.rs`, `machine_wslc.rs`,
//!   `machine_container.rs`); what the computer lacks for it: `setup.rs`; its files: `install.rs`; where they come
//!   from: `release.rs`; what each kind must pass: `machine_check.rs`;
//! - DuoWave's settings for the agent: `config.rs`;
//! - the door to the model and the home line: `door.rs`; the internet: `proxy.rs`;
//! - the panel's routes: `routes.rs`.
//!
//! Folders, under `DATA_DIR/agent`, each box's own as `boxes.rs` names them (Hermes's: `box/<number>` the release's
//! kernel and disk, `machine` the disk it runs on, `hermes/home` its home: notes, skills, sessions), and shared:
//! `policy` (DuoWave's settings for the agent), `logs` (the console, the hosts it opened). In the home folder: `Agent`
//! and `Projects`, shared with the machine.

pub mod boxes;
pub mod config;
pub mod door;
#[cfg(all(target_os = "linux", feature = "agent-machine"))]
mod fence_linux;
pub mod install;
pub mod machine;
#[cfg(test)]
mod machine_check;
pub mod machine_container;
#[cfg(unix)]
pub mod machine_krun;
#[cfg(target_os = "macos")]
pub mod machine_macos;
#[cfg(windows)]
pub mod machine_wslc;
pub mod proxy;
pub mod release;
pub mod rights;
pub mod routes;
pub mod setup;
#[cfg(all(unix, feature = "agent-machine"))]
pub mod worker;
#[cfg(windows)]
pub mod wslc_sys;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::access::AccessService;
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::mcp::agent_link::AgentLinks;
use crate::secrets::SecretsService;
use crate::settings::SettingsService;

use machine::{Around, Backend};
use setup::Standing;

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

/// The kind of machine the agent was last brought up on (`Backend::name`): another kind on Windows may not open its
/// home in place, as each keeps Linux's file modes on a Windows disk in its own way.
pub const OWN_AGENT_MACHINE: SettingDefinition<String> = SettingDefinition {
    key: "own_agent_machine",
    scope: SettingScope::Global,
    description: "На какой машине работал встроенный агент",
    sensitive: false,
    parse: |value| value.as_str().map(str::to_string),
};

/// Where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Not on this computer, or not until its set-up steps are done (`OwnAgentStatus::setup`).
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
    /// What the person does once before it can run (setup.rs), in order; empty when nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub setup: Vec<setup::StepView>,
    /// The kind of machine: `vm`, `krun`, `wslc`, `container`, `none`.
    pub machine: &'static str,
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
    /// The chosen box (boxes.rs), and its agent's version.
    #[serde(rename = "box")]
    pub box_id: &'static str,
    pub version: String,
    /// Every box, for the choice.
    pub boxes: Vec<boxes::BoxView>,
}

/// «Что ему можно» as the panel reads it (`GET /api/v1/own-agent/rights`): the rights, and the hosts refused while their
/// right asks, the newest first, for «Разрешить».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RightsView {
    #[serde(flatten)]
    pub rights: rights::Rights,
    pub asked: Vec<String>,
    /// The chosen box has no approvals (the light box, D1): its commands row is «Разрешать», fixed.
    pub commands_fixed: bool,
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
    /// When the download's or the unpacking's progress was last told (`own-agent.changed`).
    progress_told: Option<Instant>,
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
    /// The box's agent's home, shared with its machine as /opt/data.
    pub fn home(&self, kind: &boxes::BoxKind) -> PathBuf {
        kind.home_in(&self.agent)
    }
    pub fn policy(&self) -> PathBuf {
        self.agent.join("policy")
    }
    pub fn machine(&self, kind: &boxes::BoxKind) -> PathBuf {
        kind.machine_in(&self.agent)
    }
    pub fn logs(&self) -> PathBuf {
        self.agent.join("logs")
    }
    /// The box's unpacked numbers.
    pub fn boxes(&self, kind: &boxes::BoxKind) -> PathBuf {
        kind.boxes_in(&self.agent)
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
const FAILURES: usize = 3;
const FAILURE_WINDOW: Duration = Duration::from_secs(300);
/// How often a download's or an unpacking's progress is told at most (`own-agent.changed`).
const PROGRESS_TOLD: Duration = Duration::from_secs(2);
/// How long the agent may take to answer after the machine started (Hermes's first start seeds its home).
const AGENT_READY: Duration = Duration::from_secs(240);
/// The supervisor looks this often.
const LOOK_EVERY: Duration = Duration::from_secs(30);
/// The machine's clock is set again this often (a Mac's sleep stops it).
const CLOCK_EVERY: Duration = Duration::from_secs(300);
/// A work going when the person changed the machine ends with this line in «Работы».
fn switched_line() -> String {
    crate::tr!(own_agent::agent_s_machine)
}
/// What this computer lacks is asked again no sooner than this.
const LOOKED_FRESH: Duration = Duration::from_secs(3);
/// The mark that the system's installer ran, in the agent's folder (setup.rs).
const SETUP_MARK: &str = "setup-restart";
/// The line's ports (agent-box/README.md): vsock on a Mac; over TCP in a container but DuoWave's door, which is
/// `machine_container::DOOR_TCP` there.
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
    /// Which machine runs it.
    backend: Backend,
    /// The agent container's addresses, the only ones let in to its door and proxy (a container only).
    peers: Arc<machine_container::Peers>,
    managed: bool,
    /// Whether it can run here and what the computer lacks, as last looked at and when.
    standing: Mutex<(Standing, Option<Instant>)>,
    /// The set-up step whose installer is at work.
    installing: Mutex<Option<setup::Lack>>,
    /// The event log's database (`agent.machine`).
    log: OnceLock<Arc<crate::storage::Db>>,
    /// AGENT_BOX_FILE: boxes built here, instead of the releases' (each file says its box).
    local_boxes: Vec<PathBuf>,
    state: Mutex<State>,
    wake: Notify,
    stop: CancellationToken,
    /// The bringing up under way (a download, an unpacking, a start): «Выключить» and «Удалить» cut it short.
    bringing: Mutex<Option<CancellationToken>>,
    running: tokio::sync::Mutex<Option<run::Running>>,
    /// The outside servers passed to it (docs/plans/own-agent/result-cards.md, stage 7), as Hermes got them at its
    /// start and as seen at the last look.
    servers: Mutex<ServersSeen>,
    /// Where the packages lie: «Рецепты» for its skill are this home's, the build's while unset.
    packages_dir: Mutex<Option<PathBuf>>,
    /// The home's skills (docs/plans/agent-first.md, §8): every skill switched on goes into the box's skills folder.
    skills: Mutex<Option<std::sync::Weak<crate::agent_skills::SkillStore>>>,
    /// Where `own-agent.changed` goes: screens that show the agent (the phones' «Дом») follow it instead of asking.
    events: OnceLock<EventBus>,
}

/// The box ready to start: its files unpacked, or beside a gateway in Docker the container that runs it.
enum Ready {
    // Boxed: the files' paths and box info are many times the container's name and ports.
    Files(Box<install::BoxFiles>),
    Container(machine_container::Spec),
}

/// The list of outside servers' tools, each as one line (agent_servers.rs, `signature`).
#[derive(Default)]
struct ServersSeen {
    started: Option<String>,
    seen: Option<String>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl OwnAgent {
    /// The service for this computer. `managed` — the desktop app runs this gateway (its signature may run machines);
    /// `machine` — AGENT_MACHINE and the rest; `local_boxes` — AGENT_BOX_FILE.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        paths: Paths,
        gateway_port: u16,
        managed: bool,
        machine: &crate::config::AgentMachineConfig,
        local_boxes: Vec<PathBuf>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        access: Arc<AccessService>,
        links: Arc<AgentLinks>,
    ) -> Arc<OwnAgent> {
        let backend = Backend::of(machine);
        if backend.is_container() {
            // The agent's container mounts these (deploy/server/agent.yaml): Docker needs them there before it starts
            // the container, which waits for this gateway's health. The places of `Agent` and `Projects` in each home
            // are made here too, so they are the gateway's user's and not Docker's root's.
            let mut folders = vec![paths.agent_folder(), paths.projects_folder(), paths.logs()];
            folders.extend(container_mounts(&paths));
            for folder in folders {
                if let Err(error) = std::fs::create_dir_all(&folder) {
                    tracing::warn!(target: "own_agent", "{}: {error}", folder.display());
                }
            }
        }
        let net = Arc::new(proxy::NetLog::new(Some(paths.logs().join("net.log"))));
        // Its rights reach Hermes's approvals and its tasks' note through its connection (rights.rs).
        // A task's chat files are given at the machine's places (docs/plans/chat-attach.md, 3.4).
        let rules = MachineRules { rules: rights::StoredRules(settings.clone()), home: paths.home_files.clone() };
        links.set_own_rules(Arc::new(rules));
        let agent = Arc::new(OwnAgent {
            paths,
            settings,
            secrets,
            access,
            links,
            door: door::Door::new(gateway_port),
            net,
            peers: Arc::new(machine_container::Peers::new(&machine.address)),
            // Until it is looked at: on Windows that asks WSL, so it is done in the background (`start`).
            standing: Mutex::new((Standing::No(crate::tr!(own_agent::built_in_agent_is)), None)),
            backend,
            managed,
            installing: Mutex::new(None),
            log: OnceLock::new(),
            local_boxes,
            state: Mutex::new(State::default()),
            wake: Notify::new(),
            stop: CancellationToken::new(),
            bringing: Mutex::new(None),
            running: tokio::sync::Mutex::new(None),
            servers: Mutex::new(ServersSeen::default()),
            packages_dir: Mutex::new(None),
            skills: Mutex::new(None),
            events: OnceLock::new(),
        });
        if agent.backend != Backend::Wslc {
            agent.look();
        }
        agent
    }

    /// The machine's history goes to the event log of `db` from now on.
    pub fn log_to(&self, db: &Arc<crate::storage::Db>) {
        let _ = self.log.set(db.clone());
    }

    /// `agent.machine` in the event log (course/kinds.rs).
    fn note(&self, what: &str, why: Option<&str>, mut data: serde_json::Value) {
        self.note_by(crate::course::DUOWAVE.to_string(), what, why, &mut data);
    }

    fn note_by(&self, who: String, what: &str, why: Option<&str>, data: &mut serde_json::Value) {
        use crate::course::{self, kinds, Event, How};
        let Some(db) = self.log.get() else { return };
        data["what"] = what.into();
        data["machine"] = self.backend.name().into();
        let mut event = Event::new(course::NONE, kinds::AGENT_MACHINE, who, How::Seen).data(data.take());
        if let Some(why) = why {
            event = event.text(why);
        }
        db.course().write(event);
    }

    /// What this computer lacks, looked at now. It may ask the system and wait for it.
    fn look(&self) {
        let standing = self.backend.standing(&Around {
            managed: self.managed,
            local_boxes: boxes::ALL.iter().any(|kind| self.local_for(kind).is_some()),
            in_container: crate::stations::connect::station_connect::in_container(),
            released: boxes::ALL.iter().any(|kind| self.file_here(kind).is_some()),
            installed_since_start: setup::installed_since_start(&self.paths.agent.join(SETUP_MARK)),
        });
        let changed = {
            let mut held = locked(&self.standing);
            let changed = held.0 != standing;
            *held = (standing, Some(Instant::now()));
            changed
        };
        if changed {
            self.tell(&locked(&self.state));
        }
    }

    /// The same for the routes and the supervisor: not on the runtime's own threads, and not again right after a look.
    /// A look that runs is not waited for long, so a slow system does not hold the page.
    pub async fn looked(self: &Arc<Self>) {
        const WAITS: Duration = Duration::from_secs(5);
        let fresh = locked(&self.standing).1.is_some_and(|at| at.elapsed() < LOOKED_FRESH);
        if fresh || self.backend.is_container() || self.backend == Backend::None {
            return;
        }
        let this = self.clone();
        let _ = tokio::time::timeout(WAITS, tokio::task::spawn_blocking(move || this.look())).await;
    }

    fn standing(&self) -> Standing {
        locked(&self.standing).0.clone()
    }

    /// A set-up step's own installer (`POST /api/v1/own-agent/setup`), started in the background; the step shows it at
    /// work.
    pub fn set_up(
        self: &Arc<Self>,
        step: &str,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<(), crate::platform::http::ApiError> {
        let step = setup::by_id(step)
            .filter(|step| self.standing().steps().contains(step) && step.installer().is_some())
            .ok_or_else(|| crate::platform::http::ApiError::bad_request(crate::tr!(own_agent::no_such_step)))?;
        {
            let mut installing = locked(&self.installing);
            if installing.is_some() {
                return Ok(());
            }
            *installing = Some(step);
        }
        let who = course_who(actor.as_ref());
        self.note_by(who, "setup", None, &mut serde_json::json!({ "step": step.id() }));
        self.tell(&locked(&self.state));
        let this = self.clone();
        tokio::spawn(async move {
            let done = tokio::task::spawn_blocking(move || setup::install(step)).await;
            let done = done.unwrap_or_else(|error| Err(error.to_string()));
            this.note(
                "setup.end",
                done.as_ref().err().map(String::as_str),
                serde_json::json!({ "step": step.id(), "ok": done.is_ok() }),
            );
            match &done {
                Ok(()) => {
                    let _ = std::fs::create_dir_all(&this.paths.agent);
                    setup::leave_mark(&this.paths.agent.join(SETUP_MARK));
                }
                Err(why) => tracing::warn!(target: "own_agent", "the step {} is not done: {why}", step.id()),
            }
            let look = this.clone();
            let _ = tokio::task::spawn_blocking(move || look.look()).await;
            *locked(&this.installing) = None;
            this.tell(&locked(&this.state));
            this.wake.notify_one();
        });
        Ok(())
    }

    /// Where the packages lie (PACKAGES_DIR): the skill's «Рецепты» are read from there.
    pub fn set_packages_dir(&self, dir: PathBuf) {
        *locked(&self.packages_dir) = Some(dir);
    }

    /// The home's skills: written into the box before each start, and again after each change while its home is
    /// there.
    pub fn set_skills(self: &Arc<Self>, skills: &Arc<crate::agent_skills::SkillStore>) {
        *locked(&self.skills) = Some(Arc::downgrade(skills));
        let me = Arc::downgrade(self);
        skills.on_change(move |_, _, _| {
            if let Some(me) = me.upgrade() {
                let kind = me.chosen();
                let home = me.paths.home(kind);
                if home.is_dir() {
                    if let Err(error) = me.write_skills(&home, kind) {
                        tracing::warn!(target: "own_agent", "the skills not written again: {error}");
                    }
                }
            }
        });
    }

    /// The skills into the box's home: the home's store when there is one, else the cards and «Рецепты» as before.
    fn write_skills(&self, home: &std::path::Path, kind: &'static boxes::BoxKind) -> std::io::Result<()> {
        let store = locked(&self.skills).as_ref().and_then(std::sync::Weak::upgrade);
        let folder = std::path::Path::new(kind.skill).parent().and_then(std::path::Path::parent);
        match (store, folder) {
            (Some(store), Some(folder)) => store.write_into(&home.join(folder)),
            _ => {
                let recipes = match locked(&self.packages_dir).clone() {
                    Some(packages) => crate::plugins::recipes::Recipes::at(&packages),
                    None => crate::plugins::recipes::Recipes::built_in(),
                };
                config::write_skills(home, kind.skill, &recipes)
            }
        }
    }

    fn setting(&self) -> OwnAgentSetting {
        self.settings.get(&OWN_AGENT, None).unwrap_or_default()
    }

    fn keep(&self, setting: &OwnAgentSetting) {
        if let Err(error) = self.settings.set(&OWN_AGENT, setting, None) {
            tracing::warn!(target: "own_agent", "the setting was not kept: {}", error.message);
        }
    }

    /// The box the person chose (`own_agent_box`): Hermes's unless another is chosen.
    pub fn chosen(&self) -> &'static boxes::BoxKind {
        boxes::chosen(&self.settings)
    }

    /// The file built here for a box (AGENT_BOX_FILE), when one of them is that box in the form this machine takes.
    fn local_for(&self, kind: &boxes::BoxKind) -> Option<PathBuf> {
        let wanted = (kind.id.to_string(), self.backend.form()?);
        self.local_boxes.iter().find(|path| install::box_of(path).as_ref() == Some(&wanted)).cloned()
    }

    /// The release's file for this computer and this machine.
    fn file_here(&self, kind: &boxes::BoxKind) -> Option<&'static release::BoxFile> {
        // A kernel from before libkrun's devices does not start there.
        if self.backend == Backend::Krun && kind.number.parse::<u32>().is_ok_and(|number| number < kind.krun_from) {
            return None;
        }
        kind.file_here(self.backend.form()?)
    }

    /// Where a box's files are; none for a machine DuoWave gives no files to.
    fn place(&self, kind: &boxes::BoxKind) -> Option<install::Place> {
        let form = self.backend.form()?;
        Some(install::Place { boxes: self.paths.boxes(kind), machine: self.paths.machine(kind), form })
    }

    /// The box unpacked here, for its source: the release's number, or the file built here.
    fn unpacked(&self, kind: &boxes::BoxKind, local: bool) -> Option<install::BoxInfo> {
        install::downloaded(&self.place(kind)?, kind, local).map(|files| files.info)
    }

    /// What a box takes on the disk: a container's image is built on the server, so the descriptor's guess there.
    fn disk_mb(&self, kind: &boxes::BoxKind) -> u64 {
        self.backend.form().map(|form| kind.disk_mb_here(form)).unwrap_or(kind.disk_mb)
    }

    /// A box as the panel shows it for the choice.
    fn view(&self, kind: &boxes::BoxKind) -> boxes::BoxView {
        if self.backend.is_container() {
            // The container is built from its image: nothing to download here.
            return boxes::BoxView {
                id: kind.id.into(),
                agent: kind.agent.into(),
                version: kind.agent_version.into(),
                download_mb: 0,
                disk_mb: kind.disk_mb,
                ram_mb: kind.ram_mb,
                downloaded: true,
                available: true,
                needs_strong_model: kind.needs_strong_model,
            };
        }
        let local = self.local_for(kind).is_some();
        let unpacked = self.unpacked(kind, local);
        let version = unpacked.as_ref().and_then(|info| info.agent_version()).unwrap_or(kind.agent_version);
        let file = self.file_here(kind);
        boxes::BoxView {
            id: kind.id.into(),
            agent: kind.agent.into(),
            version: version.into(),
            // A file built here downloads nothing.
            download_mb: file.filter(|_| !local).map(|file| file.size.div_ceil(1024 * 1024)).unwrap_or(0),
            disk_mb: self.disk_mb(kind),
            ram_mb: kind.ram_mb,
            downloaded: unpacked.is_some(),
            available: file.is_some() || local,
            needs_strong_model: kind.needs_strong_model,
        }
    }

    pub fn status(&self) -> OwnAgentStatus {
        let setting = self.setting();
        let kind = self.chosen();
        // In a container the box is the image's (`AGENT_BOX`): only it is shown, so the panel offers no switch.
        let boxes: Vec<boxes::BoxView> = boxes::ALL
            .iter()
            .filter(|each| !self.backend.is_container() || each.id == kind.id)
            .map(|each| self.view(each))
            .collect();
        let version = boxes.iter().find(|view| view.id == kind.id).map(|view| view.version.clone()).unwrap_or_default();
        let standing = self.standing();
        let installing = *locked(&self.installing);
        let state = locked(&self.state);
        OwnAgentStatus {
            supported: standing.is_ready(),
            why_not: standing.why(),
            setup: standing.steps().iter().map(|step| step.view(installing == Some(*step))).collect(),
            machine: self.backend.name(),
            on: setting.on,
            phase: phase_of(&standing, &state),
            bytes: state.bytes,
            total: state.total,
            error: state.error.clone(),
            paused: state.paused,
            disk_mb: self.disk_mb(kind),
            ram_mb: kind.ram_mb,
            link: setting.link,
            box_id: kind.id,
            version,
            boxes,
        }
    }

    fn phase(&self, phase: Phase) {
        let mut state = locked(&self.state);
        let changed = state.phase != Some(phase);
        state.phase = Some(phase);
        if !matches!(phase, Phase::Downloading | Phase::Unpacking) {
            state.bytes = 0;
            state.total = 0;
        }
        if changed {
            self.tell(&state);
        }
    }

    /// Its changes go to `events` from now on (`own-agent.changed`).
    pub fn tell_to(&self, events: &EventBus) {
        let _ = self.events.set(events.clone());
    }

    /// `own-agent.changed` with where it is now: a new phase, «Включить» and «Выключить», a failure, the progress.
    fn tell(&self, state: &State) {
        let Some(events) = self.events.get() else { return };
        let phase = phase_of(&self.standing(), state);
        let phase = serde_json::to_value(phase).ok().and_then(|phase| phase.as_str().map(str::to_string));
        events.emit(GatewayEvent::OwnAgentChanged {
            phase: phase.unwrap_or_default(),
            bytes: state.bytes,
            total: state.total,
        });
    }

    /// The download's or the unpacking's progress, told at most each `PROGRESS_TOLD`; a new phase at once.
    fn progress(&self, phase: Phase, bytes: u64, total: u64) {
        let mut state = locked(&self.state);
        let changed = state.phase != Some(phase);
        state.phase = Some(phase);
        (state.bytes, state.total) = (bytes, total);
        let now = Instant::now();
        let due = state.progress_told.is_none_or(|told| now.duration_since(told) >= PROGRESS_TOLD);
        if changed || due || bytes == total {
            state.progress_told = Some(now);
            self.tell(&state);
        }
    }

    /// «Включить агента на этом компьютере».
    pub fn turn_on(&self) -> Result<(), String> {
        if let Some(why) = self.standing().why() {
            return Err(why);
        }
        let mut setting = self.setting();
        setting.on = true;
        self.keep(&setting);
        {
            let mut state = locked(&self.state);
            state.paused = false;
            state.failures.clear();
            state.error = None;
            state.next_try = None;
            self.tell(&state);
        }
        self.wake.notify_one();
        Ok(())
    }

    /// «Выключить»: the machine stops, its files stay.
    pub fn turn_off(&self) {
        let mut setting = self.setting();
        setting.on = false;
        self.keep(&setting);
        // Away at once: a task said now goes to the next agent of «Кто берёт задачи», not to this one.
        if let Some(link) = &setting.link {
            self.links.seen_away(link);
        }
        self.cut_short();
        self.tell(&locked(&self.state));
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

    /// The person chose another box (`PUT /api/v1/own-agent/box`): the running machine stops and its files stay (D5);
    /// the chosen one is downloaded when it is not here and started, under the same connection. A work going ends with
    /// its line in «Работы».
    pub fn choose(
        &self,
        id: &str,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<(), crate::platform::http::ApiError> {
        let kind = boxes::by_id(id).ok_or_else(|| {
            crate::platform::http::ApiError::bad_request(crate::tr!(own_agent::there_is_no_such_machine))
        })?;
        if kind.id == self.chosen().id {
            return Ok(());
        }
        if self.backend.is_container() {
            // The container is chosen where it is started; the gateway takes the box it runs (`container_box`).
            return Err(crate::platform::http::ApiError::new(
                axum::http::StatusCode::CONFLICT,
                crate::tr!(own_agent::on_this_server),
            ));
        }
        if self.local_for(kind).is_none() && self.file_here(kind).is_none() {
            return Err(crate::platform::http::ApiError::new(
                axum::http::StatusCode::CONFLICT,
                crate::tr!(own_agent::this_machine_is),
            ));
        }
        self.settings.set(&boxes::OWN_AGENT_BOX, &kind.id.to_string(), actor)?;
        tracing::info!(target: "own_agent", "the box chosen: {} ({})", kind.id, kind.agent);
        if let Some(link) = self.setting().link {
            self.links.seen_away(&link);
            let ended = self.links.interrupt(&link, &switched_line());
            if ended > 0 {
                tracing::info!(target: "own_agent", "{ended} works ended: the machine changed");
            }
        }
        self.cut_short();
        {
            let mut state = locked(&self.state);
            state.paused = false;
            state.failures.clear();
            state.error = None;
            state.next_try = None;
            // The panel's answer is at once: the machine that ran is said as stopping, not as the chosen one running.
            if matches!(state.phase, Some(Phase::Running | Phase::Starting | Phase::Downloading | Phase::Unpacking)) {
                state.phase = Some(Phase::Stopping);
            }
        }
        self.wake.notify_one();
        Ok(())
    }

    /// One box's files go (`DELETE /api/v1/own-agent?box=<id>`): its unpacked box and its machine's disk, its agent's
    /// notes too unless `keep_notes`. The chosen box stops first and the agent is turned off; its connection stays.
    pub async fn remove_box(&self, kind: &'static boxes::BoxKind, keep_notes: bool) -> Result<(), String> {
        if kind.id == self.chosen().id {
            let mut setting = self.setting();
            setting.on = false;
            self.keep(&setting);
            self.cut_short();
            self.halt(Duration::from_secs(8)).await;
            *locked(&self.state) = State::default();
        }
        self.remove_files(kind, keep_notes)?;
        self.note("removed", None, serde_json::json!({ "box": kind.id }));
        tracing::info!(target: "own_agent", "the box {} is removed{}", kind.id, if keep_notes { ", its notes kept" } else { "" });
        Ok(())
    }

    /// The folders the agent's container has mounted (deploy/server/agent.yaml): emptied, never removed, so that its
    /// mounts stay on the folders the gateway writes. None on a Mac.
    fn mounted(&self) -> Vec<PathBuf> {
        if !self.backend.is_container() {
            return Vec::new();
        }
        container_mounts(&self.paths)
    }

    /// A box's own folders, and what is left empty of them.
    fn remove_files(&self, kind: &boxes::BoxKind, keep_notes: bool) -> Result<(), String> {
        let mut gone = vec![self.paths.boxes(kind), self.paths.machine(kind)];
        if !keep_notes {
            gone.push(self.paths.agent.join(kind.notes));
        }
        let mounted = self.mounted();
        for folder in &gone {
            if folder.exists() {
                remove_tree(folder, &mounted).map_err(|error| format!("{}: {error}", folder.display()))?;
            }
        }
        // `light/box` and `light/machine` gone: `light` too when nothing of it is left.
        for folder in &gone {
            let mut up = folder.parent();
            while let Some(parent) =
                up.filter(|parent| parent.starts_with(&self.paths.agent) && *parent != self.paths.agent)
            {
                if std::fs::remove_dir(parent).is_err() {
                    break;
                }
                up = parent.parent();
            }
        }
        Ok(())
    }

    /// «Удалить»: the machine, every box's files and its connection go; the agents' notes too unless `keep_notes`.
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
        self.door.set_builds(false);
        let _ = self.secrets.delete(HOME_KEY);
        let _ = self.secrets.delete(API_KEY);
        for kind in boxes::ALL {
            self.remove_files(kind, keep_notes)?;
        }
        let mounted = self.mounted();
        for folder in [self.paths.policy(), self.paths.logs()] {
            if folder.exists() {
                remove_tree(&folder, &mounted).map_err(|error| format!("{}: {error}", folder.display()))?;
            }
        }
        *locked(&self.state) = State::default();
        if !keep_notes {
            // No home is left that another kind of machine could not open.
            let _ = self.settings.set(&OWN_AGENT_MACHINE, &String::new(), None);
        }
        self.note("removed", None, serde_json::json!({}));
        tracing::info!(target: "own_agent", "the built-in agent is removed{}", if keep_notes { ", its notes kept" } else { "" });
        Ok(())
    }

    /// At the gateway's start: it runs again when it was on.
    pub fn start(self: &Arc<Self>) {
        if self.backend == Backend::None {
            return;
        }
        if self.backend.is_container() {
            // The container's addresses known early (`is_machine_address`), before its first call.
            let peers = self.peers.clone();
            tokio::spawn(async move { peers.look_up().await });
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

    fn failed(&self, why: String) {
        tracing::warn!(target: "own_agent", "{why}");
        let mut state = locked(&self.state);
        let now = Instant::now();
        state.failures.retain(|at| now.duration_since(*at) < FAILURE_WINDOW);
        state.failures.push(now);
        state.phase = Some(Phase::Failed);
        if state.failures.len() >= FAILURES {
            state.paused = true;
            state.error = Some(crate::tr!(own_agent::agent_did_not, count = &FAILURES.to_string(), why = &why));
        } else {
            state.error = Some(why);
            let wait = if state.failures.len() == 1 { 2 } else { 10 };
            state.next_try = Some(now + Duration::from_secs(wait));
        }
        self.tell(&state);
    }

    /// The supervisor's look: on and not running — up; off and running — down; a machine that stopped by itself is
    /// a failure.
    async fn settle(self: &Arc<Self>) {
        let wanted = self.setting().on;
        if self.running.lock().await.is_none() {
            // What a person did outside DuoWave (a restart, the virtualization on) is seen here too.
            self.looked().await;
            if !self.standing().is_ready() {
                return;
            }
        }
        let (paused, next_try) = {
            let state = locked(&self.state);
            (state.paused, state.next_try)
        };
        if !wanted {
            self.halt(Duration::from_secs(8)).await;
            self.phase(Phase::Off);
            return;
        }
        let kind = self.chosen();
        let other = self.running.lock().await.as_ref().is_some_and(|run| run.kind.id != kind.id);
        if other {
            // The person chose another box: this one stops, its files stay, the chosen one comes up below.
            self.halt(Duration::from_secs(8)).await;
        }
        {
            let mut running = self.running.lock().await;
            if let Some(run) = running.as_mut() {
                match run.machine.state().await {
                    machine::MachineState::Running => {
                        run.keep_time().await;
                        drop(running);
                        self.follow_servers().await;
                        return;
                    }
                    other => {
                        let run = running.take().expect("running");
                        run.end();
                        drop(running);
                        self.failed(crate::tr!(own_agent::agent_s_machine_stopped, state = &format!("{other:?}")));
                        return;
                    }
                }
            }
        }
        if paused || next_try.is_some_and(|at| Instant::now() < at) || self.stop.is_cancelled() {
            return;
        }
        locked(&self.state).next_try = None;
        if let Err(why) = self.bring_up(kind).await {
            self.halt(Duration::from_secs(2)).await;
            *locked(&self.bringing) = None;
            if self.chosen().id != kind.id {
                // Another box was chosen while this one came up: not a failure, the chosen one comes up next.
                self.phase(Phase::Off);
                self.wake.notify_one();
            } else if self.setting().on && !self.stop.is_cancelled() {
                self.note("failed", Some(&why), serde_json::json!({ "box": kind.id }));
                self.failed(why);
            } else {
                // Turned off while it came up: not a failure.
                self.phase(Phase::Off);
            }
        }
    }

    /// The outside servers it may use changed (agent_servers.rs): Hermes reads DuoWave's tools only at its start, so
    /// it restarts once the new list is the same at two looks in a row (a server that drops and comes back changes
    /// nothing) and no task of it is going. An agent that reads them at each call (the light box) is left as it is.
    async fn follow_servers(&self) {
        let restarts = self.running.lock().await.as_ref().is_some_and(|run| run.kind.restarts_for_servers);
        if !restarts {
            return;
        }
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
        tracing::info!(target: "own_agent", "the servers passed to it changed: the agent restarts to read them");
        let address = format!("http://127.0.0.1:{port}");
        match self.restart_agent(&address, &api_key, &self.stop.clone()).await {
            Ok(()) => locked(&self.servers).started = Some(now),
            Err(why) => tracing::warn!(target: "own_agent", "the agent did not restart for the servers: {why}"),
        }
    }

    /// Asks the machine to stop and waits `grace`; then it is switched off.
    async fn halt(&self, grace: Duration) {
        let Some(run) = self.running.lock().await.take() else { return };
        self.phase(Phase::Stopping);
        run.halt(grace).await;
        self.door.set_key(None);
        self.door.set_builds(false);
        self.phase(Phase::Off);
        tracing::info!(target: "own_agent", "the agent's machine stopped");
    }

    /// The box ready to start, and the token that cuts its bringing up short. On a Mac its release downloaded and
    /// unpacked; beside a gateway in Docker the box its container runs, which may not be the chosen one.
    async fn ready_box(
        self: &Arc<Self>,
        kind: &'static boxes::BoxKind,
    ) -> Result<(&'static boxes::BoxKind, Ready, CancellationToken), String> {
        match &self.backend {
            Backend::Container { address, listen } => {
                let cancel = self.stop.child_token();
                *locked(&self.bringing) = Some(cancel.clone());
                // Docker may still be starting the container: the panel says «Запускается» while it is asked.
                self.phase(Phase::Starting);
                let spec = machine_container::Spec::new(address, *listen, self.peers.clone());
                let kind = self.container_box(&spec, kind, &cancel).await?;
                Ok((kind, Ready::Container(spec), cancel))
            }
            _ => {
                let place = self.place(kind).ok_or_else(|| self.standing().why().unwrap_or_default())?;
                let source = match (self.local_for(kind), self.file_here(kind)) {
                    (Some(path), _) => install::Source::Local(path),
                    (None, Some(file)) => install::Source::Release(*file),
                    (None, None) => {
                        return Err(crate::tr!(own_agent::agent_s_machine_is));
                    }
                };
                let this = self.clone();
                let step = move |step: install::Step| match step {
                    install::Step::Download { bytes, total } => this.progress(Phase::Downloading, bytes, total),
                    install::Step::Unpack { bytes, total } => this.progress(Phase::Unpacking, bytes, total),
                };
                let cancel = self.stop.child_token();
                *locked(&self.bringing) = Some(cancel.clone());
                let files = install::prepare(&place, kind, source, &step, &cancel).await?;
                Ok((kind, Ready::Files(Box::new(files)), cancel))
            }
        }
    }

    /// Another kind of machine finds this home: on Unix all kinds see the same files the same way, on Windows each
    /// kind keeps Linux's modes and owners its own way, and carrying a home over is not built
    /// (docs/plans/own-agent/agent-on-windows-linux.md, «The seam», 7).
    fn home_fits(&self, home: &Path) -> Result<(), String> {
        let kept = self.settings.get(&OWN_AGENT_MACHINE, None).unwrap_or_default();
        if cfg!(unix) || kept.is_empty() || kept == self.backend.name() || !home.is_dir() {
            return Ok(());
        }
        Err(crate::tr!(own_agent::home_of_another_machine, machine = &kept))
    }

    /// The box the agent's container runs (agent-box/control `box`). The container is chosen where it is started, not
    /// here (deploy/server/agent.yaml, AGENT_BOX), so its box becomes the chosen one.
    async fn container_box(
        &self,
        spec: &machine_container::Spec,
        chosen: &'static boxes::BoxKind,
        cancel: &CancellationToken,
    ) -> Result<&'static boxes::BoxKind, String> {
        let said = machine_container::ask(spec, "box", machine_container::START_WAIT, cancel).await?;
        let kind = boxes::by_id(&said).ok_or_else(|| crate::tr!(own_agent::agent_s_container_did_not, said = &said))?;
        if kind.id != chosen.id {
            self.settings.set(&boxes::OWN_AGENT_BOX, &kind.id.to_string(), None).map_err(|error| error.message)?;
            tracing::info!(target: "own_agent", "the agent's container runs the box {}: it is the chosen one now", kind.id);
        }
        Ok(kind)
    }

    /// The chosen box's machine ready, started, its agent answering, the connection made.
    async fn bring_up(self: &Arc<Self>, kind: &'static boxes::BoxKind) -> Result<(), String> {
        let (kind, ready, cancel) = self.ready_box(kind).await?;
        if cancel.is_cancelled() {
            return Err(crate::tr!(services::stopped));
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
        config::write(&self.paths.policy(), &api_key).map_err(|error| format!("the agent's settings: {error}"))?;
        let home = self.paths.home(kind);
        self.home_fits(&home)?;
        for folder in [home.clone(), self.paths.agent_folder(), self.paths.projects_folder(), self.paths.logs()] {
            std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        // The home's skills (docs/plans/agent-first.md, §8): the cards, «Рецепты» and the rest, anew before each start.
        self.write_skills(&home, kind).map_err(|error| format!("the agent's skills: {error}"))?;
        let (launch, box_number, version) = match ready {
            Ready::Files(files) => {
                let version = files.info.agent_version().unwrap_or(kind.agent_version).to_string();
                let number = files.info.version.clone();
                let made = machine::Made { machine: self.paths.machine(kind), home: home.clone(), ram_mb: kind.ram_mb };
                (self.backend.launch(*files, &made, &self.paths)?, number, version)
            }
            Ready::Container(spec) => {
                (machine::Launch::Container(spec), kind.number.to_string(), kind.agent_version.to_string())
            }
        };
        let mut setting = self.setting();
        // A connection kept from an earlier start: its key is on the door before Hermes starts, so Hermes finds
        // DuoWave's tools at its start (a server it could not reach then, it tries again only after 5 minutes).
        if let Some(port) = setting.port {
            if let Some(link) = self.kept_link(&format!("http://127.0.0.1:{port}")) {
                self.door.set_key(self.secrets.get(HOME_KEY));
                // The Workshop's bench too, when the kept key already carries the right to build.
                self.door.set_builds(self.links.has_all_grants(&self.access.keys, &link.id));
            }
        }
        let run = run::Running::start(run::Start {
            kind,
            launch,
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
        if self.settings.get(&OWN_AGENT_MACHINE, None).as_deref() != Some(self.backend.name()) {
            let _ = self.settings.set(&OWN_AGENT_MACHINE, &self.backend.name().to_string(), None);
        }
        let fences = run.machine.fences().to_vec();
        let address = format!("http://127.0.0.1:{}", run.port);
        if setting.port != Some(run.port) {
            setting.port = Some(run.port);
            self.keep(&setting);
        }
        let mut running = self.running.lock().await;
        *running = Some(run);
        drop(running);
        self.wait_for_agent(&address, &api_key, &cancel).await?;
        if self.connect(&address, &api_key).await? && kind.restarts_for_servers {
            // A new connection: Hermes looked for DuoWave's tools before the door had the key, so it starts again.
            self.restart_agent(&address, &api_key, &cancel).await?;
        }
        // The outside servers' tools it read at its start (follow_servers).
        let now = self.links.servers_signature();
        *locked(&self.servers) = ServersSeen { started: Some(now.clone()), seen: Some(now) };
        *locked(&self.bringing) = None;
        if let Some(link) = self.setting().link {
            self.links.look_again(&link);
        }
        let mut state = locked(&self.state);
        state.phase = Some(Phase::Running);
        state.error = None;
        state.failures.clear();
        drop(state);
        self.note("started", None, serde_json::json!({ "box": kind.id, "number": box_number, "fences": fences }));
        tracing::info!(target: "own_agent", "the built-in agent runs: {} {version} (box {} {box_number}) at {address}", kind.agent, kind.id);
        Ok(())
    }

    /// The agent's API answers with its key.
    async fn wait_for_agent(&self, address: &str, key: &str, cancel: &CancellationToken) -> Result<(), String> {
        let client = crate::utils::http::client_builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|error| error.to_string())?;
        let until = Instant::now() + AGENT_READY;
        loop {
            if cancel.is_cancelled() {
                return Err(crate::tr!(services::stopped));
            }
            if let Ok(answer) = client.get(format!("{address}/v1/models")).bearer_auth(key).send().await {
                if answer.status().is_success() {
                    return Ok(());
                }
            }
            let alive = match self.running.lock().await.as_ref() {
                Some(run) => run.machine.state().await == machine::MachineState::Running,
                None => false,
            };
            if !alive {
                return Err(if self.backend.is_container() {
                    // The container's console is Docker's.
                    crate::tr!(own_agent::agent_in_its)
                } else {
                    crate::tr!(
                        own_agent::agent_s_machine_stopped_while,
                        file = &self.paths.logs().join("console.log").display().to_string()
                    )
                });
            }
            if Instant::now() > until {
                return Err(crate::tr!(own_agent::agent_did_not_answer));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// The agent in the machine stops and starts again (agent-box/control `restart`); its API answers again after.
    async fn restart_agent(&self, address: &str, key: &str, cancel: &CancellationToken) -> Result<(), String> {
        let asked = match self.running.lock().await.as_ref() {
            Some(run) => run.tell("restart").await,
            None => None,
        };
        if asked.as_deref() != Some("restarting") {
            tracing::warn!(target: "own_agent", "the agent was not restarted ({asked:?}): DuoWave's tools come within 5 minutes");
            return Ok(());
        }
        // The old agent answers until it has stopped: the wait is for the new one.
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
        tracing::info!(target: "own_agent", "the agent restarted with the home line's key");
        self.wait_for_agent(address, key, cancel).await
    }

    /// The connection kept from an earlier start, when it is still there and still at `address`.
    fn kept_link(&self, address: &str) -> Option<crate::mcp::agent_link::AgentLink> {
        let id = self.setting().link?;
        self.links.links().into_iter().find(|link| link.id == id && link.address == address)
    }

    /// Its connection in «Свой агент»: made once, kept with its address; the door gets its home line key. True when
    /// a new connection was made (and with it a new key).
    async fn connect(&self, address: &str, api_key: &str) -> Result<bool, String> {
        let mut setting = self.setting();
        if let Some(link) = self.kept_link(address) {
            // A key made before a newer grant (`agent.servers`) is replaced: a new connection, and Hermes restarts.
            // A key made before a newer grant gets it in place; only a key that cannot is replaced.
            let current = self.links.has_all_grants(&self.access.keys, &link.id)
                || self.links.refresh_grants(&self.access.keys, &link.id);
            if !current {
                tracing::info!(target: "own_agent", "its key lacks a newer grant: it connects anew");
            }
            // Both keys of the kept connection must still fit: the agent's own (the one its settings were just written
            // with) and the home line's (a live key of the hub). One that does not (the owner's check 16.12: «Ключ не
            // подходит» both ways after a hub move, the agent «недоступен») is made anew, and Hermes restarts.
            let agent_key = self.links.keeps_key(&link.id, api_key);
            let home_key = self.secrets.get(HOME_KEY).filter(|key| self.access.keys.verify(key).is_some());
            if current && (!agent_key || home_key.is_none()) {
                tracing::warn!(target: "own_agent", "its kept keys do not fit (agent's {agent_key}, home line's {}): it connects anew",
                    home_key.is_some());
            }
            if let Some(home_key) = home_key.filter(|_| current && agent_key) {
                // The first built-in agents were connected as any agent («Hermes»): theirs is «Агент» now.
                if !link.own {
                    if let Err(error) = self.links.make_own(&link.id) {
                        tracing::warn!(target: "own_agent", "its connection keeps its old name: {}", error.message);
                    }
                }
                self.door.set_key(Some(home_key));
                self.door.set_builds(true);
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
            .map_err(|error| crate::tr!(own_agent::agent_did_not_connect, why = &error.message))?;
        let token = connected
            .snippet
            .map(|snippet| snippet.token)
            .ok_or_else(|| "the connection gave no key of the home line".to_string())?;
        self.secrets.set(HOME_KEY, Some(&token)).map_err(|error| error.message)?;
        self.door.set_key(Some(token));
        self.door.set_builds(true);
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
        let kind = self.chosen();
        let rights = rights::effective(rights::read(&self.settings), kind);
        let asked = self.net.asked(&rights.hosts);
        RightsView { rights, asked, commands_fixed: !kind.approvals }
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
    pub async fn machine(&self) -> MachineView {
        let machine = self.running.lock().await.as_ref().map(|run| run.machine.clone());
        let Some(machine) = machine else { return MachineView { running: false, memory: None, disk: None } };
        if machine.state().await != machine::MachineState::Running {
            return MachineView { running: false, memory: None, disk: None };
        }
        let (memory, disk) = run::tell(&machine, "stats").await.map(|answer| stats_of(&answer)).unwrap_or_default();
        MachineView { running: true, memory, disk }
    }

    /// Whether an address is the agent's container's (AGENT_MACHINE=container), as last looked up: a call from it to
    /// the gateway's own port is the agent's, never the home's. Always false with any other machine.
    pub fn is_machine_address(&self, ip: std::net::IpAddr) -> bool {
        self.backend.is_container() && self.peers.known().contains(&machine_container::plain(ip))
    }
}

/// The gateway's folders the agent's container mounts (deploy/server/agent.yaml): the policy, each box's home, and in
/// each home the places where `Agent` and `Projects` are mounted over it (MACHINE_HOME inside).
fn container_mounts(paths: &Paths) -> Vec<PathBuf> {
    let mut mounts = vec![paths.policy()];
    let inside = Path::new(MACHINE_HOME).file_name().unwrap_or_default();
    for kind in boxes::ALL {
        let home = paths.home(kind);
        mounts.extend(SHARED_FOLDERS.iter().map(|folder| home.join(inside).join(folder)));
        mounts.push(home);
    }
    mounts
}

/// A folder and all in it, but the folders of `kept`: they stay, emptied, and so do the folders above them.
fn remove_tree(folder: &Path, kept: &[PathBuf]) -> std::io::Result<()> {
    let holds_kept = kept.iter().any(|kept| kept.starts_with(folder));
    if !holds_kept {
        return std::fs::remove_dir_all(folder);
    }
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        // A link is removed as itself, never followed.
        if entry.file_type()?.is_dir() {
            remove_tree(&entry.path(), kept)?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Who began it, for the event log.
fn course_who(actor: Option<&crate::core::events::Actor>) -> String {
    match actor {
        Some(actor) => crate::course::person(&actor.id),
        None => crate::course::DUOWAVE.to_string(),
    }
}

/// Where it is: nowhere while the computer lacks something for it.
fn phase_of(standing: &Standing, state: &State) -> Phase {
    if standing.is_ready() {
        state.phase.unwrap_or(Phase::Off)
    } else {
        Phase::Unsupported
    }
}

/// The machine and the tasks that serve its line.
mod run {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use super::machine::{Incoming, Launch, Machine, MachineState};
    use super::{boxes, door, proxy, API_PORT, CONTROL_PORT, DOOR_PORT, PROXY_PORT};

    pub struct Start {
        pub kind: &'static boxes::BoxKind,
        /// What the machine is started from.
        pub launch: Launch,
        /// The loopback port kept from before.
        pub port: Option<u16>,
        pub door: Arc<door::Door>,
        pub net: Arc<proxy::NetLog>,
        /// The proxy's rules for each connection (the agent's rights).
        pub rules: Arc<dyn Fn() -> proxy::Rules + Send + Sync>,
    }

    /// One word to a machine's control port (agent-box/control); its answer.
    pub(super) async fn tell(machine: &Machine, word: &str) -> Option<String> {
        let mut stream = machine.connect(CONTROL_PORT).await.ok()?;
        stream.write_all(format!("{word}\n").as_bytes()).await.ok()?;
        let mut answer = vec![0u8; 256];
        let read = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut answer)).await.ok()?.ok()?;
        Some(String::from_utf8_lossy(&answer[..read]).trim().to_string())
    }

    pub struct Running {
        /// The box it runs.
        pub kind: &'static boxes::BoxKind,
        pub machine: Arc<Machine>,
        /// Hermes's API on this computer's loopback.
        pub port: u16,
        tasks: Vec<JoinHandle<()>>,
        clock: Instant,
    }

    impl Running {
        pub async fn start(start: Start) -> Result<Running, String> {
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
            let (incoming_tx, mut incoming_rx) = mpsc::unbounded_channel::<Incoming>();
            let machine = Arc::new(Machine::start(start.launch, incoming_tx).await?);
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
                while let Some(Incoming { port, stream }) = incoming_rx.recv().await {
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

            // The agent's API, on this computer's loopback only.
            let to = machine.clone();
            tasks.push(tokio::spawn(async move {
                loop {
                    let Ok((mut client, _)) = listener.accept().await else { continue };
                    let machine = to.clone();
                    tokio::spawn(async move {
                        let stream = match machine.connect(API_PORT).await {
                            Ok(stream) => stream,
                            Err(why) => {
                                tracing::debug!(target: "own_agent", "the agent's API is not there: {why}");
                                return;
                            }
                        };
                        let mut stream = stream;
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut stream).await;
                    });
                }
            }));
            let running =
                Running { kind: start.kind, machine, port, tasks, clock: Instant::now() - Duration::from_secs(3600) };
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

        /// The line's tasks end and DuoWave's end of it closes; the machine goes with the last reference.
        pub fn end(self) {
            for task in &self.tasks {
                task.abort();
            }
            self.machine.close();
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

    fn sending(&self) -> Option<bool> {
        self.rules.sending()
    }

    fn note(&self) -> Option<String> {
        self.rules.note()
    }

    fn task(&self, task: &str) -> String {
        task_in_machine(task, &self.home)
    }

    fn home(&self) -> Option<String> {
        let theirs = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok();
        Some(home_as_named(&self.home, theirs.as_deref()))
    }
}

/// The home folder as the person names it (fix 17 of docs/plans/continuous-talk-b9-fixes.md): under their own folder
/// with `~` (`~/DuoWave`), so neither the agent's note nor its lines carry the account's name; elsewhere as it is.
fn home_as_named(home: &Path, theirs: Option<&str>) -> String {
    let theirs = theirs.map(|theirs| theirs.trim_end_matches('/')).filter(|theirs| !theirs.is_empty());
    match theirs.and_then(|theirs| home.strip_prefix(theirs).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => home.to_string_lossy().trim_end_matches('/').to_string(),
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

    /// The service with its stores in memory: a gateway without the desktop app, the files built here named.
    fn service(agent: &Path, local_boxes: Vec<PathBuf>) -> Arc<OwnAgent> {
        service_with(agent, local_boxes, &crate::config::AgentMachineConfig::default())
    }

    /// The same beside a gateway in Docker, its agent in a sibling container.
    fn in_container(agent: &Path) -> Arc<OwnAgent> {
        let machine = crate::config::AgentMachineConfig {
            kind: crate::config::AgentMachineKind::Container,
            ..Default::default()
        };
        service_with(agent, Vec::new(), &machine)
    }

    fn service_with(
        agent: &Path,
        local_boxes: Vec<PathBuf>,
        machine: &crate::config::AgentMachineConfig,
    ) -> Arc<OwnAgent> {
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let access = Arc::new(AccessService::new(db, events, settings.clone(), &secrets).unwrap());
        let home = crate::mcp::home_line::HomeLine::new(
            crate::talk::systems::Systems::new(),
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        let links = AgentLinks::new(home, settings.clone(), secrets.clone(), 7780);
        let paths = Paths { agent: agent.to_path_buf(), home_files: agent.join("home") };
        OwnAgent::new(paths, 7780, false, machine, local_boxes, settings, secrets, access, links)
    }

    /// Beside a gateway in Docker: the agent may be turned on, the folders the container mounts are there from the
    /// start, the box is the container's, and «Удалить» empties the mounted folders but never removes them.
    #[cfg(unix)]
    #[tokio::test]
    async fn in_a_container_the_mounted_folders_are_there_and_stay() {
        let dir = tempfile::tempdir().unwrap();
        let agent = in_container(dir.path());
        let status = agent.status();
        assert!(status.supported && status.why_not.is_none(), "{status:?}");
        assert_eq!(status.phase, Phase::Off);
        for folder in ["policy", "hermes/home/DuoWave/Agent", "light/home/DuoWave/Projects", "home/Agent", "logs"] {
            assert!(dir.path().join(folder).is_dir(), "{folder}");
        }
        // Nothing to download: the image is built on the server.
        assert!(status.boxes.iter().all(|view| view.available && view.downloaded && view.download_mb == 0));
        // The box is chosen where the container is started.
        assert_eq!(agent.choose("light", None).unwrap_err().status, axum::http::StatusCode::CONFLICT);
        assert_eq!(agent.chosen().id, "hermes");
        assert!(agent.choose("hermes", None).is_ok(), "the one chosen: nothing to change");

        std::fs::write(dir.path().join("policy/.env"), "API_SERVER_KEY=x").unwrap();
        std::fs::create_dir_all(dir.path().join("hermes/home").join("skills").join("x")).unwrap();
        std::fs::write(dir.path().join("hermes/home/notes.md"), "notes").unwrap();
        std::os::unix::fs::symlink("/", dir.path().join("hermes/home/root")).unwrap();
        std::fs::create_dir_all(dir.path().join("hermes/other")).unwrap();
        agent.remove_box(&boxes::HERMES, false).await.unwrap();
        assert!(dir.path().join("hermes/home").is_dir(), "the container's mount stays");
        let left = |folder: &str| {
            let mut names: Vec<String> = std::fs::read_dir(dir.path().join(folder))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            names
        };
        assert_eq!(left("hermes/home"), ["DuoWave"], "emptied but the places of the shared folders");
        assert_eq!(left("hermes/home/DuoWave"), ["Agent", "Projects"]);
        assert!(!dir.path().join("hermes/other").exists());
        agent.remove(false).await.unwrap();
        assert!(dir.path().join("policy").is_dir() && !dir.path().join("policy/.env").exists());
        assert!(dir.path().join("light/home").is_dir());
        assert!(!dir.path().join("logs").exists(), "not mounted: gone");
        assert!(!agent.is_machine_address("127.0.0.1".parse().unwrap()), "not looked up yet");
    }

    #[test]
    fn a_tree_goes_but_the_folders_kept_and_those_above_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("a");
        for folder in ["a/b/kept/deep", "a/c"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        std::fs::write(dir.path().join("a/file"), "x").unwrap();
        std::fs::write(dir.path().join("a/b/kept/deep/file"), "x").unwrap();
        remove_tree(&root, &[dir.path().join("a/b/kept")]).unwrap();
        assert!(dir.path().join("a/b/kept").is_dir());
        assert!(!dir.path().join("a/b/kept/deep").exists() && !dir.path().join("a/c").exists());
        assert!(!dir.path().join("a/file").exists());
        remove_tree(&root, &[]).unwrap();
        assert!(!root.exists(), "nothing kept: all of it gone");
    }

    #[tokio::test]
    async fn hermes_is_the_default_and_the_released_light_box_may_be_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let agent = service(dir.path(), Vec::new());
        assert_eq!(agent.chosen().id, "hermes");
        let status = agent.status();
        assert_eq!((status.box_id, status.ram_mb), ("hermes", boxes::HERMES.ram_mb));
        let ids: Vec<&str> = status.boxes.iter().map(|view| view.id.as_str()).collect();
        assert_eq!(ids, ["hermes", "light"]);
        let light = &status.boxes[1];
        // Its file is there to download where one is released (a Mac; Linux and Windows when theirs come), nothing is
        // downloaded yet.
        assert_eq!(light.available, agent.file_here(&boxes::LIGHT).is_some(), "{light:?}");
        assert!(light.available || cfg!(not(target_os = "macos")), "{light:?}");
        assert!(!light.downloaded && light.needs_strong_model, "{light:?}");
        assert_eq!(light.ram_mb, 700);

        assert_eq!(agent.choose("nope", None).unwrap_err().status, axum::http::StatusCode::BAD_REQUEST);
        assert_eq!(agent.chosen().id, "hermes", "unchanged");
        if !light.available {
            assert_eq!(agent.choose("light", None).unwrap_err().status, axum::http::StatusCode::CONFLICT);
            assert_eq!(agent.chosen().id, "hermes", "unchanged");
            return;
        }
        agent.choose("light", None).unwrap();
        assert_eq!(agent.chosen().id, "light");
        agent.choose("hermes", None).unwrap();
        assert_eq!(agent.chosen().id, "hermes");
    }

    #[tokio::test]
    async fn removing_one_box_leaves_the_other_and_the_shared_folders() {
        let dir = tempfile::tempdir().unwrap();
        let agent = service(dir.path(), Vec::new());
        for folder in ["box/1", "machine", "hermes/home/notes", "light/box/1", "light/machine", "light/home", "policy"]
        {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        agent.remove_box(&boxes::LIGHT, false).await.unwrap();
        assert!(!dir.path().join("light").exists(), "nothing of it left");
        for kept in ["box/1", "machine", "hermes/home/notes", "policy"] {
            assert!(dir.path().join(kept).exists(), "{kept}");
        }
        agent.remove_box(&boxes::HERMES, true).await.unwrap();
        assert!(!dir.path().join("box").exists() && !dir.path().join("machine").exists());
        assert!(dir.path().join("hermes/home/notes").exists(), "notes kept");
        assert!(!agent.setting().on);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_box_built_here_can_be_chosen_and_says_its_version() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("light.tar");
        let info = serde_json::json!({
            "box": "light", "version": "1", "arch": release::this_arch(),
            "agent": {"name": "freehand", "source": "", "version": "freehand-test"},
            "kernel": {"file": "kernel", "sha256": "00"}, "disk": {"file": "disk.img.zst", "sha256": "00"}
        });
        let bytes = serde_json::to_vec(&info).unwrap();
        let mut builder = tar::Builder::new(std::fs::File::create(&file).unwrap());
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, "box.json", bytes.as_slice()).unwrap();
        builder.finish().unwrap();
        drop(builder);

        let agent = service(&dir.path().join("agent"), vec![file]);
        assert!(agent.status().boxes[1].available);
        agent.choose("light", None).unwrap();
        let status = agent.status();
        assert_eq!((status.box_id, status.ram_mb), ("light", 700));
        assert_eq!(status.version, boxes::LIGHT.agent_version, "not unpacked yet: the descriptor's");
    }

    /// Fix 17 of the Б9 recheck: the agent is told the home folder where the person has it, by `~` under their own
    /// folder, never by the account's name.
    #[test]
    fn the_home_folder_is_named_as_the_person_has_it() {
        let named = |home: &str, theirs: Option<&str>| home_as_named(Path::new(home), theirs);
        assert_eq!(named("/Users/user/DuoWave", Some("/Users/user")), "~/DuoWave");
        assert_eq!(named("/Users/user/DuoWave/", Some("/Users/user/")), "~/DuoWave");
        assert_eq!(named("/Users/user", Some("/Users/user")), "~");
        assert_eq!(named("/Users/owner/DuoWave", Some("/Users/user")), "/Users/owner/DuoWave");
        assert_eq!(named("/data/files/home", None), "/data/files/home");
        assert_eq!(named("/data/files/home", Some("")), "/data/files/home");
    }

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
