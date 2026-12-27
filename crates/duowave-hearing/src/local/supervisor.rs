//! The program's side of recognition on this computer: [`LocalAsr`] owns the worker process and keeps it serving.
//!
//! - The chosen model's file is fetched once (download.rs) into DATA_DIR/speech/models.
//! - A worker (this program with `--asr-worker`) loads it; recognition goes to it over its stdin and stdout.
//! - A worker that dies, hangs or loses its GPU is ended and replaced, the phrase asked again once. A GPU at fault
//!   puts the next workers on the processor until «Повторить». Three failures in five minutes pause the restarts:
//!   the panel shows why, and «Повторить» starts again.
//! - A new model loads in a new worker while the old one goes on serving; it takes over once it is in.
//! - The worker ends with the program: it reads its stdin, and the program's end closes it, a crash too.
//! - The model follows the household's language (catalog::pick): a one-language choice gives way to a model that is
//!   here and knows the language; none here — the choice serves, and the status names the model to fetch. A fresh
//!   computer fetches nothing before the language is known, then the language's small first model.
//! - Hearing through the internet chosen for this computer: the model rests, out of memory (`rest`).
//!
//! - Every text a person may see is a [`Say`], worded by the program ([`LocalAsrOptions::wording`]).
//!
//! The way Handy keeps its engine (engine_supervisor/supervisor.rs, MIT), cut to what a program needs: one model,
//! whole phrases, no streaming.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::catalog::{self, GgufModel};
use super::download::{self, DownloadError, Expected};
use super::protocol::{receive, send, Request, Response, WorkerFault};
use super::{CPU_ONLY_FLAG, WORKER_FLAG};
use crate::audio::SAMPLE_RATE;
use crate::heard::{Heard, HeardWord, LanguageBy};
use crate::says::{Exit, Say, Wording};

/// A load: the first Metal start compiles its shaders (~15 s after an install or update), a big model reads ~1 GB.
const LOAD_TIMEOUT: Duration = Duration::from_secs(180);
/// A phrase: at least this long, longer for long audio (a slow processor, the first run after a load).
const RUN_FLOOR: Duration = Duration::from_secs(30);
const RUN_PER_AUDIO_SECOND: Duration = Duration::from_secs(4);
/// Failures counted within this window; this many pause the restarts.
const FAILURE_WINDOW: Duration = Duration::from_secs(300);
const FAILURE_LIMIT: usize = 3;
/// How often the background looks at the worker without being woken.
const LOOK_EVERY: Duration = Duration::from_secs(30);
/// A log above this size moves to `.1` when the program starts.
const LOG_ROTATE_BYTES: u64 = 5 * 1024 * 1024;
/// A phrase that comes while the model is still loading (the program's first seconds) waits this long for it.
const LOADING_WAIT: Duration = Duration::from_secs(15);
/// Megabytes as people count them (the files' sizes on Hugging Face).
const MB: u64 = 1_000_000;

/// A started worker's two pipes, and the process to end it by (none for a test's worker in memory).
pub struct Conn {
    pub reader: Box<dyn AsyncRead + Send + Unpin>,
    pub writer: Box<dyn AsyncWrite + Send + Unpin>,
    pub child: Option<tokio::process::Child>,
    /// The worker's log and where this worker's stderr starts in it: what it said before it died is read from there.
    pub log_from: Option<(PathBuf, u64)>,
}

impl Conn {
    async fn call(&mut self, request: &Request, pcm: &[f32], deadline: Duration) -> Result<Response, Broken> {
        let exchange = async {
            send(&mut self.writer, request, pcm).await?;
            receive::<Response>(&mut self.reader).await.map(|(response, _)| response)
        };
        match tokio::time::timeout(deadline, exchange).await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(error)) => Err(Broken::Died(error.to_string())),
            Err(_) => Err(Broken::Hung(deadline)),
        }
    }

    /// Why a worker that broke off is gone, for the reason it fails with: its exit — waited for a moment, as its
    /// pipe closes just before the process ends — and the last line it wrote. All it wrote goes to the program's log too:
    /// the Windows test of 21.11 had only «early eof» there, and nothing said why.
    async fn post_mortem(&mut self, wording: &dyn Wording) -> String {
        let exit = match &mut self.child {
            Some(child) => match tokio::time::timeout(EXIT_WAIT, child.wait()).await {
                Ok(Ok(status)) => Some(wording.say(&Say::Exit(Exit::of(&status)))),
                Ok(Err(error)) => Some(wording.say(&Say::ExitUnknown { error: error.to_string() })),
                Err(_) => None,
            },
            None => None,
        };
        let said = self.log_from.as_ref().map(|(log, from)| said_since(log, *from)).unwrap_or_default();
        tracing::warn!(
            target: "speech",
            "local recognition: the worker broke off — {}; it wrote: {}",
            exit.as_deref().unwrap_or("still running"),
            if said.is_empty() { "nothing".to_string() } else { said.join(" | ") }
        );
        let mut words = String::new();
        if let Some(exit) = exit {
            words.push_str(&format!("; {exit}"));
        }
        if let Some(last) = said.last() {
            words.push_str(&format!(": {}", last.chars().take(200).collect::<String>()));
        }
        words
    }

    /// Whether the process is still there (a test's worker always is: its end shows on the next call).
    fn alive(&mut self) -> bool {
        match &mut self.child {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }
}

/// How long a worker whose pipe closed is given to end, for its exit code.
const EXIT_WAIT: Duration = Duration::from_secs(3);

/// What a worker wrote to its log from `from` on: its last lines, the empty ones left out.
fn said_since(log: &Path, from: u64) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(log) else { return Vec::new() };
    let length = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    // A log rotated or cut since: what is there now.
    let from = if from > length { 0 } else { from.max(length.saturating_sub(16 * 1024)) };
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect();
    lines[lines.len().saturating_sub(20)..].to_vec()
}

/// What this processor lacks of the instructions the build's engine is made with. The releases for x86-64 Windows
/// and Linux pin AVX2 with FMA, F16C and BMI2 (release.yml, TRANSCRIBE_CMAKE_ARGS); a worker on a processor without
/// them dies at its first instruction (STATUS_ILLEGAL_INSTRUCTION / SIGILL — «early eof», with nothing in its log).
/// Until 0.17 the Windows build was tuned to the CI's own processor instead (the Windows test of 21.11).
#[cfg(all(target_arch = "x86_64", not(target_os = "macos")))]
pub fn missing_cpu_features() -> Vec<&'static str> {
    let mut missing = Vec::new();
    if !std::arch::is_x86_feature_detected!("avx") {
        missing.push("AVX");
    }
    if !std::arch::is_x86_feature_detected!("avx2") {
        missing.push("AVX2");
    }
    if !std::arch::is_x86_feature_detected!("fma") {
        missing.push("FMA");
    }
    if !std::arch::is_x86_feature_detected!("f16c") {
        missing.push("F16C");
    }
    if !std::arch::is_x86_feature_detected!("bmi2") {
        missing.push("BMI2");
    }
    missing
}

/// Elsewhere the build's floor is the platform's own (a Mac's, an ARM board's).
#[cfg(not(all(target_arch = "x86_64", not(target_os = "macos"))))]
pub fn missing_cpu_features() -> Vec<&'static str> {
    Vec::new()
}

/// How a worker went wrong in a call.
#[derive(Debug)]
enum Broken {
    Died(String),
    Hung(Duration),
}

impl Broken {
    fn say(&self) -> Say {
        match self {
            Broken::Died(why) => Say::WorkerDied { error: why.clone() },
            Broken::Hung(after) => Say::WorkerHung { seconds: after.as_secs() },
        }
    }
}

/// How a worker is started: this program again, or a test's worker in memory.
pub trait Launch: Send + Sync {
    fn launch(&self, cpu_only: bool) -> std::io::Result<Conn>;
}

/// This program with `--asr-worker`: its stderr into the worker's log, no console window on Windows, ended when
/// dropped.
pub struct ProcessLaunch {
    pub exe: PathBuf,
    pub log: PathBuf,
}

impl Launch for ProcessLaunch {
    fn launch(&self, cpu_only: bool) -> std::io::Result<Conn> {
        if let Some(dir) = self.log.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&self.log)?;
        let from = log.metadata().map(|meta| meta.len()).unwrap_or(0);
        let mut command = tokio::process::Command::new(&self.exe);
        command.arg(WORKER_FLAG);
        if cpu_only {
            command.arg(CPU_ONLY_FLAG);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(log)).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn()?;
        let reader = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let writer = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        tracing::info!(target: "speech", "local recognition: worker {} started{}", child.id().unwrap_or(0), if cpu_only { " (processor only)" } else { "" });
        Ok(Conn {
            reader: Box::new(reader),
            writer: Box::new(writer),
            child: Some(child),
            log_from: Some((self.log.clone(), from)),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// No model chosen yet.
    Idle,
    Downloading,
    Loading,
    Ready,
    /// The last try failed; `error` says why. Restarts are paused after too many failures.
    Failed,
}

/// What the panel and health see.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalStatus {
    /// The chosen model (the catalog's name).
    pub model: Option<String>,
    pub phase: Phase,
    /// The download, while there is one.
    pub bytes: u64,
    pub total: u64,
    /// The model the worker holds now: the old one while a new one downloads or loads.
    pub serving: Option<String>,
    pub backend: Option<String>,
    pub device: Option<String>,
    pub error: Option<String>,
    /// A GPU failed: the processor recognises until «Повторить».
    pub gpu_failed: bool,
    /// Restarts paused after too many failures in a row.
    pub paused: bool,
    /// The models whose file is here.
    pub installed: Vec<String>,
    /// The model the choice names (the default without one), when another serves for the household's language.
    pub instead_of: Option<String>,
    /// The language recognition is for: ASR_LANGUAGE, else the household's; none — the model hears which itself.
    pub language: Option<String>,
    /// The model to fetch for that language: nothing here knows it (the person fetches it, nothing is fetched).
    pub needs: Option<String>,
    /// The internet hears for this computer: the model is not in memory (`LocalAsr::rest`).
    pub resting: bool,
}

/// The household's language now (DuoWave reads its setting; a dictation program, the system's; a test says it).
pub type Household = Arc<dyn Fn() -> Option<String> + Send + Sync>;

pub struct LocalAsrOptions {
    /// DATA_DIR/speech: models/ and the worker's log live here.
    pub dir: PathBuf,
    pub mirror: Option<String>,
    /// ASR_LANGUAGE as the .env sets it: unset — the household's; blank — none (`language::wanted`).
    pub language: Option<String>,
    /// The household's language: what recognition follows when ASR_LANGUAGE is unset. None by default.
    pub household: Household,
    /// Whether a GPU may be used at all (ASR_LOCAL_GPU).
    pub gpu: bool,
    /// How long a phrase may take at the least (30 s; a test's is short).
    pub run_floor: Duration,
    /// The pauses before a new worker after one and after two recent failures (2 s, 10 s).
    pub pauses: [Duration; 2],
    /// The program's HTTP client: the models are fetched with it.
    pub http: reqwest::Client,
    /// The program's words for what recognition tells a person (English by default).
    pub wording: Arc<dyn Wording>,
    /// Whether this computer carries the language's better model: a fresh computer that is not weak fetches it in
    /// place of the first (catalog::pick_with). Asked each time a model is picked; false by default.
    pub better: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl LocalAsrOptions {
    pub fn new(
        dir: PathBuf,
        mirror: Option<String>,
        language: Option<String>,
        gpu: bool,
        http: reqwest::Client,
    ) -> LocalAsrOptions {
        LocalAsrOptions {
            dir,
            mirror,
            language,
            household: Arc::new(|| None),
            gpu,
            run_floor: RUN_FLOOR,
            pauses: [Duration::from_secs(2), Duration::from_secs(10)],
            http,
            wording: crate::says::english(),
            better: Arc::new(|| false),
        }
    }
}

struct Live {
    conn: Conn,
    model: String,
    cpu_only: bool,
    backend: String,
    device: String,
}

#[derive(Default)]
struct State {
    /// The person's choice as last given to `serve` (None: none yet — the default).
    asked: Option<String>,
    /// The model that choice names (`wanted_model`), once `serve` was asked.
    wanted: Option<&'static str>,
    /// The model the household's language wants fetched (catalog::Pick::needs).
    needs: Option<String>,
    chosen: Option<String>,
    phase: Option<Phase>,
    bytes: u64,
    total: u64,
    error: Option<String>,
    gpu_failed: bool,
    paused: bool,
    failures: VecDeque<Instant>,
    /// The download under way and the model it is for: a new choice stops it.
    downloading: Option<(String, CancellationToken)>,
    /// The internet hears for this computer (`rest`): no worker, no download.
    resting: bool,
}

pub struct LocalAsr {
    options: LocalAsrOptions,
    launch: Arc<dyn Launch>,
    state: Mutex<State>,
    live: Arc<tokio::sync::Mutex<Option<Live>>>,
    /// What `serving` says without waiting for the worker's lock: model, backend, device.
    serving: Mutex<Option<(String, String, String)>>,
    wake: Arc<Notify>,
    stop: CancellationToken,
}

impl Drop for LocalAsr {
    fn drop(&mut self) {
        self.stop.cancel();
        if let Some((_, cancel)) = self.lock().downloading.take() {
            cancel.cancel();
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl LocalAsr {
    /// The real one: workers are this program again.
    pub fn new(options: LocalAsrOptions) -> Result<Arc<LocalAsr>> {
        let exe = std::env::current_exe().map_err(|error| anyhow!("where this program is: {error}"))?;
        let log = log_path(&options.dir);
        rotate(&log);
        Ok(LocalAsr::with_launch(options, Arc::new(ProcessLaunch { exe, log })))
    }

    pub fn with_launch(options: LocalAsrOptions, launch: Arc<dyn Launch>) -> Arc<LocalAsr> {
        Arc::new(LocalAsr {
            options,
            launch,
            state: Mutex::new(State::default()),
            live: Arc::new(tokio::sync::Mutex::new(None)),
            serving: Mutex::new(None),
            wake: Arc::new(Notify::new()),
            stop: CancellationToken::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        locked(&self.state)
    }

    pub fn models_dir(&self) -> PathBuf {
        self.options.dir.join("models")
    }

    pub fn log_path(&self) -> PathBuf {
        log_path(&self.options.dir)
    }

    fn file_of(&self, entry: &GgufModel) -> PathBuf {
        self.models_dir().join(entry.file)
    }

    /// The background that keeps the chosen model serving: woken by a choice, a retry or a failure, and every
    /// 30 s besides to see the worker is still there. It holds the service weakly: the program's end ends it.
    pub fn start(self: &Arc<Self>) {
        let weak: Weak<LocalAsr> = Arc::downgrade(self);
        let (wake, stop) = (self.wake.clone(), self.stop.clone());
        tokio::spawn(async move {
            loop {
                let Some(me) = weak.upgrade() else { break };
                me.settle().await;
                drop(me);
                tokio::select! {
                    _ = wake.notified() => {}
                    _ = tokio::time::sleep(LOOK_EVERY) => {}
                    _ = stop.cancelled() => break,
                }
            }
        });
    }

    /// The model to serve. A new one stops a download of another; the old model serves until the new one is in.
    pub fn choose(&self, model: &str) {
        {
            let mut state = self.lock();
            if state.chosen.as_deref() == Some(model) {
                return;
            }
            state.chosen = Some(model.to_string());
            state.error = None;
            state.paused = false;
            state.failures.clear();
            if let Some((other, cancel)) = state.downloading.take() {
                if other != model {
                    cancel.cancel();
                } else {
                    state.downloading = Some((other, cancel));
                }
            }
        }
        self.wake.notify_one();
    }

    pub fn chosen(&self) -> Option<String> {
        self.lock().chosen.clone()
    }

    /// Nothing to serve (a fresh computer before its household's language is known): a download stops.
    fn unchoose(&self) {
        {
            let mut state = self.lock();
            state.chosen = None;
            state.phase = None;
            state.error = None;
            if let Some((_, cancel)) = state.downloading.take() {
                cancel.cancel();
            }
        }
        self.wake.notify_one();
    }

    /// Hearing through the internet chosen for this computer (docs/plans/onboarding-computer.md, part D): the model
    /// is not kept in memory — the worker ends, a download stops, nothing loads — until local hearing is wanted again.
    pub fn rest(&self, resting: bool) {
        {
            let mut state = self.lock();
            if state.resting == resting {
                return;
            }
            state.resting = resting;
            if resting {
                if let Some((_, cancel)) = state.downloading.take() {
                    cancel.cancel();
                }
            }
        }
        tracing::info!(
            target: "speech",
            "local recognition: {}",
            if resting { "resting, the internet hears" } else { "this computer hears again" }
        );
        self.wake.notify_one();
    }

    pub fn resting(&self) -> bool {
        self.lock().resting
    }

    /// The language recognition is for now: ASR_LANGUAGE, else the household's.
    pub fn language(&self) -> Option<String> {
        crate::language::wanted(self.options.language.as_deref(), (self.options.household)())
    }

    /// The person's choice (None: none yet), served as the household's language allows (catalog::pick): a model that
    /// does not know the language gives way to one here that does; none here — it serves still, and the status names
    /// the model to fetch. Only the person's own choice is fetched, and on a fresh computer the language's first
    /// model (catalog::first_for) once the language is known: before it nothing serves and nothing is fetched. A
    /// fresh computer that is not weak ([`LocalAsrOptions::better`]) fetches the language's better model instead.
    pub fn serve(&self, asked: Option<&str>) {
        if let Some(other) = asked.filter(|model| catalog::find(model).is_none()) {
            tracing::warn!(target: "speech", "asr: {other} runs only on a recognition server; this computer hears with its own");
        }
        let language = self.language();
        let models_dir = self.models_dir();
        let better = (self.options.better)();
        let pick = catalog::pick_with(asked, language.as_deref(), better, |entry| {
            download::present(&models_dir.join(entry.file), entry.size)
        });
        let Some(pick) = pick else {
            tracing::info!(target: "speech", "local recognition: no model here yet; the household's language comes first");
            {
                let mut state = self.lock();
                state.asked = asked.map(str::to_string);
                state.wanted = None;
                state.needs = None;
            }
            self.unchoose();
            return;
        };
        // No choice of the person: what serves is what they have, never «instead of» anything.
        let wanted = asked.and_then(catalog::find).map_or(pick.model, |entry| entry.model);
        if pick.model != wanted {
            tracing::info!(
                target: "speech",
                "local recognition: {wanted} does not know {}; {} hears instead",
                language.as_deref().unwrap_or("?"),
                pick.model
            );
        }
        if let (Some(needs), Some(language)) = (pick.needs, &language) {
            tracing::info!(target: "speech", "local recognition: for {language} the panel offers {needs} to fetch");
        }
        {
            let mut state = self.lock();
            state.asked = asked.map(str::to_string);
            state.wanted = Some(wanted);
            state.needs = pick.needs.map(str::to_string);
        }
        self.choose(pick.model);
    }

    /// The model a fresh computer gets for this language: the better one when it carries it, else the first.
    pub fn fresh_model(&self, language: &str) -> Option<&'static str> {
        catalog::pick_with(None, Some(language), (self.options.better)(), |_| false).map(|pick| pick.model)
    }

    /// The household's language changed: the same choice served again for it.
    pub fn relook(&self) {
        let asked = self.lock().asked.clone();
        self.serve(asked.as_deref());
    }

    /// «Повторить»: the failures forgotten, the GPU tried again, the chosen model fetched or loaded anew.
    pub fn retry(&self) {
        {
            let mut state = self.lock();
            state.error = None;
            state.paused = false;
            state.gpu_failed = false;
            state.failures.clear();
        }
        self.wake.notify_one();
    }

    /// The program stops: the background ends, a download stops, the worker ends now, and nothing starts another.
    /// Called by the program's own shutdown — in DuoWave's desktop app a restart of the gateway keeps the process, and
    /// the old gateway's parts are not always dropped (12.11: a worker with its model stayed behind every restart).
    pub async fn shutdown(&self) {
        self.stop.cancel();
        if let Some((_, cancel)) = self.lock().downloading.take() {
            cancel.cancel();
        }
        if let Some(mut live) = self.live.lock().await.take() {
            if let Some(child) = live.conn.child.as_mut() {
                let _ = child.kill().await;
            }
        }
        *locked(&self.serving) = None;
        tracing::info!(target: "speech", "local recognition: stopped with the program");
    }

    /// «Перезапустить»: a new worker, as after «Повторить».
    pub async fn restart(&self) {
        self.retry();
        self.live.lock().await.take();
        *locked(&self.serving) = None;
        self.wake.notify_one();
    }

    pub fn status(&self) -> LocalStatus {
        let serving = locked(&self.serving).clone();
        let installed = catalog::models()
            .iter()
            .filter(|entry| download::present(&self.file_of(entry), entry.size))
            .map(|entry| entry.model.to_string())
            .collect();
        let language = self.language();
        let state = self.lock();
        let phase = match (state.phase, &state.chosen) {
            _ if state.resting => Phase::Idle,
            (Some(phase), _) => phase,
            (None, None) => Phase::Idle,
            (None, Some(_)) => Phase::Loading,
        };
        LocalStatus {
            model: state.chosen.clone(),
            phase,
            bytes: state.bytes,
            total: state.total,
            serving: serving.as_ref().map(|(model, _, _)| model.clone()),
            backend: serving.as_ref().map(|(_, backend, _)| backend.clone()),
            device: serving.as_ref().map(|(_, _, device)| device.clone()).filter(|device| !device.is_empty()),
            error: state.error.clone(),
            gpu_failed: state.gpu_failed,
            paused: state.paused,
            installed,
            instead_of: state
                .wanted
                .filter(|wanted| state.chosen.as_deref().is_some_and(|chosen| chosen != *wanted))
                .map(str::to_string),
            language,
            needs: state.needs.clone(),
            resting: state.resting,
        }
    }

    /// The model that serves now, else the chosen one, else the language's first (the catalog's first while the
    /// language is not known).
    pub fn model(&self) -> String {
        locked(&self.serving).as_ref().map(|(model, _, _)| model.clone()).or_else(|| self.chosen()).unwrap_or_else(
            || match self.language() {
                Some(language) => catalog::first_for(&language).model.to_string(),
                None => catalog::models()[0].model.to_string(),
            },
        )
    }

    /// Whether a phrase can be recognised now.
    pub fn ready(&self) -> bool {
        locked(&self.serving).is_some()
    }

    /// A thing to tell a person, in the program's words.
    fn say(&self, what: Say) -> String {
        self.options.wording.say(&what)
    }

    /// A worker's failure in the program's words: its fault with the engine's message, or the message alone.
    fn worker_says(&self, fault: Option<WorkerFault>, message: String) -> String {
        match fault {
            Some(fault) => self.say(Say::Worker { fault, error: message }),
            None => message,
        }
    }

    fn set_phase(&self, phase: Phase) {
        self.lock().phase = Some(phase);
    }

    fn fail(&self, why: String) {
        let mut state = self.lock();
        state.phase = Some(Phase::Failed);
        state.error = Some(why);
    }

    /// A worker failed: counted; too many in the window pause the restarts. `gpu`: the GPU was at fault.
    fn note_failure(&self, why: &str, gpu: bool) {
        let mut state = self.lock();
        let now = Instant::now();
        state.failures.push_back(now);
        while state.failures.front().is_some_and(|at| now.duration_since(*at) > FAILURE_WINDOW) {
            state.failures.pop_front();
        }
        if gpu && !state.gpu_failed {
            state.gpu_failed = true;
            tracing::warn!(target: "speech", "local recognition: the GPU failed ({why}); the processor recognises now");
        } else {
            tracing::warn!(target: "speech", "local recognition: {why}");
        }
        if state.failures.len() >= FAILURE_LIMIT {
            state.paused = true;
            state.phase = Some(Phase::Failed);
            let count = state.failures.len();
            state.error = Some(self.say(Say::KeepsFailing { count, why: why.to_string() }));
        }
    }

    fn may_restart(&self) -> bool {
        !self.lock().paused
    }

    fn cpu_only(&self) -> bool {
        !self.options.gpu || self.lock().gpu_failed
    }

    /// What the model is told: a one-language model its language; else ASR_LANGUAGE as it is set, or the
    /// household's language when the model knows it; else nothing — it hears which for itself.
    fn language_for(&self, entry: &GgufModel) -> Option<String> {
        if let [only] = entry.languages {
            return Some(only.to_string());
        }
        match self.options.language.as_deref().map(str::trim) {
            Some("") => None,
            Some(_) => self.language(),
            None => entry.hint(self.language().as_deref()).map(str::to_string),
        }
    }

    /// What the model is told for a recording whose caller names its language: a one-language model its own whatever
    /// is asked, another the one asked when it knows it. An empty one (or one it does not know): nothing, it hears
    /// which for itself. None: as for a phrase of the household.
    fn language_asked(&self, entry: &GgufModel, asked: Option<&str>) -> Option<String> {
        match asked {
            None => self.language_for(entry),
            Some(asked) => entry.hint(Some(asked.trim())).map(str::to_string),
        }
    }

    /// One look: the chosen model fetched if missing, loaded if not serving, a dead worker replaced.
    async fn settle(&self) {
        if self.resting() {
            if self.live.lock().await.take().is_some() {
                tracing::info!(target: "speech", "local recognition: the worker ends while the internet hears");
            }
            *locked(&self.serving) = None;
            self.lock().phase = None;
            return;
        }
        let Some(model) = self.chosen() else { return };
        if self.lock().paused {
            return;
        }
        // A processor the engine cannot run on: said once, plainly, instead of workers that die one after another.
        let missing = missing_cpu_features();
        if !missing.is_empty() {
            let why = self.say(Say::ProcessorLacks { features: missing.join(", ") });
            let mut state = self.lock();
            if state.error.as_deref() != Some(why.as_str()) {
                tracing::warn!(target: "speech", "local recognition: this processor lacks {}", missing.join(", "));
            }
            state.phase = Some(Phase::Failed);
            state.error = Some(why);
            state.paused = true;
            return;
        }
        let Some(entry) = catalog::find(&model) else {
            self.fail(self.say(Say::NoSuchModel { model: model.clone() }));
            return;
        };
        let path = self.file_of(entry);
        if !download::present(&path, entry.size) {
            if let Err(error) = self.fetch(entry, &path).await {
                if error != DownloadError::Cancelled {
                    let error = self.say(Say::Download(error));
                    self.fail(self.say(Say::DownloadFailed { error }));
                }
                return;
            }
        }
        {
            let mut live = self.live.lock().await;
            if let Some(worker) = live.as_mut() {
                if worker.conn.alive() && worker.model == model {
                    *locked(&self.serving) =
                        Some((worker.model.clone(), worker.backend.clone(), worker.device.clone()));
                    let mut state = self.lock();
                    state.phase = Some(Phase::Ready);
                    state.error = None;
                    return;
                }
                if !worker.conn.alive() {
                    live.take();
                    *locked(&self.serving) = None;
                    drop(live);
                    self.note_failure(&self.say(Say::WorkerEnded), false);
                    if !self.may_restart() {
                        return;
                    }
                }
            }
        }
        // A pause after recent failures: 2 s after the first, 10 s after the second.
        let pause = match self.lock().failures.len() {
            0 => Duration::ZERO,
            1 => self.options.pauses[0],
            _ => self.options.pauses[1],
        };
        if !pause.is_zero() {
            tokio::select! {
                _ = tokio::time::sleep(pause) => {}
                _ = self.stop.cancelled() => return,
            }
        }
        self.set_phase(Phase::Loading);
        match self.spawn_loaded(entry, &path).await {
            Ok(worker) => {
                tracing::info!(
                    target: "speech",
                    "local recognition: {} loaded on {}{}",
                    worker.model,
                    worker.backend,
                    if worker.device.is_empty() { String::new() } else { format!(" ({})", worker.device) }
                );
                // Stopped while it loaded: it ends here (its process is killed when dropped).
                if self.stop.is_cancelled() {
                    return;
                }
                *locked(&self.serving) = Some((worker.model.clone(), worker.backend.clone(), worker.device.clone()));
                // The old worker, if any, ends here (its process is killed when dropped).
                *self.live.lock().await = Some(worker);
                let mut state = self.lock();
                state.phase = Some(Phase::Ready);
                state.error = None;
            }
            Err(error) => {
                // A file that will not load may be damaged on the disk (its size alone made it «here»): checked by
                // its hash, and a damaged one is fetched again instead of failing for good.
                if !file_matches(&path, entry.sha256).await {
                    tracing::warn!(target: "speech", "local recognition: {} is damaged on the disk; fetching it again", entry.file);
                    let _ = tokio::fs::remove_file(&path).await;
                    let mut state = self.lock();
                    state.failures.clear();
                    state.error = None;
                    drop(state);
                    self.wake.notify_one();
                    return;
                }
                let why = error.to_string().replace(&*path.to_string_lossy(), entry.file);
                self.fail(why);
                // Asked again after the pause, unless the failures paused it.
                if self.may_restart() {
                    self.wake.notify_one();
                }
            }
        }
    }

    async fn fetch(&self, entry: &GgufModel, path: &Path) -> Result<(), DownloadError> {
        let cancel = CancellationToken::new();
        {
            let mut state = self.lock();
            state.downloading = Some((entry.model.to_string(), cancel.clone()));
            state.phase = Some(Phase::Downloading);
            state.bytes = 0;
            state.total = entry.size;
            state.error = None;
        }
        tracing::info!(target: "speech", "local recognition: fetching {} ({} MB)", entry.model, entry.size / MB);
        let urls = entry.urls(self.options.mirror.as_deref());
        let progress = |bytes: u64, total: u64| {
            let mut state = self.lock();
            state.bytes = bytes;
            state.total = total;
        };
        let stop = self.stop.clone();
        let both = cancel.clone();
        let watch = tokio::spawn(async move {
            stop.cancelled().await;
            both.cancel();
        });
        let result = download::fetch(
            &self.options.http,
            &urls,
            path,
            Expected { size: entry.size, sha256: entry.sha256 },
            &progress,
            &cancel,
        )
        .await;
        watch.abort();
        let mut state = self.lock();
        if state.downloading.as_ref().is_some_and(|(model, _)| model == entry.model) {
            state.downloading = None;
        }
        if result.is_ok() {
            tracing::info!(target: "speech", "local recognition: {} is here", entry.model);
        }
        result
    }

    /// A new worker with the model in it; the GPU's failure in the load puts it on the processor and tries again.
    async fn spawn_loaded(&self, entry: &GgufModel, path: &Path) -> Result<Live> {
        if self.stop.is_cancelled() {
            bail!(self.say(Say::Stopped));
        }
        let cpu_only = self.cpu_only();
        match self.try_spawn_loaded(entry, path, cpu_only).await {
            Ok(worker) => Ok(worker),
            Err((why, gpu)) if gpu && !cpu_only => {
                self.note_failure(&why, true);
                self.try_spawn_loaded(entry, path, true).await.map_err(|(why, _)| anyhow!(why))
            }
            Err((why, _)) => {
                self.note_failure(&why, false);
                Err(anyhow!(why))
            }
        }
    }

    /// Err: why, and whether the GPU is to blame (a GPU worker that crashed, hung or reported its backend).
    async fn try_spawn_loaded(&self, entry: &GgufModel, path: &Path, cpu_only: bool) -> Result<Live, (String, bool)> {
        let mut conn = self
            .launch
            .launch(cpu_only)
            .map_err(|error| (self.say(Say::WorkerDidNotStart { error: error.to_string() }), false))?;
        let request = Request::Load { path: path.to_path_buf() };
        match conn.call(&request, &[], LOAD_TIMEOUT).await {
            Ok(Response::Loaded { backend, device }) => {
                Ok(Live { conn, model: entry.model.to_string(), cpu_only, backend, device })
            }
            Ok(Response::Error { message, backend, fault }) => {
                Err((self.worker_says(fault, message), backend && !cpu_only))
            }
            Ok(other) => Err((self.say(Say::WrongAnswer { answer: format!("{other:?}") }), false)),
            Err(broken @ Broken::Died(_)) => {
                let words = conn.post_mortem(&*self.options.wording).await;
                Err((format!("{}{words}", self.say(broken.say())), !cpu_only))
            }
            Err(broken) => Err((self.with_log_tail(self.say(broken.say())), !cpu_only)),
        }
    }

    /// The reason with the worker log's last line, when there is one.
    fn with_log_tail(&self, why: String) -> String {
        match log_tail(&self.log_path()) {
            Some(tail) => format!("{why}: {tail}"),
            None => why,
        }
    }

    /// Recognises one phrase. A worker that fails is replaced and the phrase asked once more; a cancel leaves the
    /// worker to finish the phrase (its answer is read and dropped), so the stream never loses its frame.
    pub async fn recognize(
        self: &Arc<Self>,
        pcm: &[i16],
        sample_rate: u32,
        cancel: &CancellationToken,
    ) -> Result<String> {
        Ok(self.recognize_run(pcm, sample_rate, false, None, cancel).await?.text)
    }

    /// The whole of an audio with each word's time and the language (the hearing for apps, `system/hearing`; what is
    /// said in a recording). `language`: `language_asked`.
    pub async fn recognize_heard(
        self: &Arc<Self>,
        pcm: &[i16],
        sample_rate: u32,
        language: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Heard> {
        self.recognize_run(pcm, sample_rate, true, language, cancel).await
    }

    /// A phrase, with each word's time and the language when `words` (the [`crate::recognizer::Recognizer`]'s way).
    pub async fn hear(
        self: &Arc<Self>,
        pcm: &[i16],
        sample_rate: u32,
        words: bool,
        cancel: &CancellationToken,
    ) -> Result<Heard> {
        self.recognize_run(pcm, sample_rate, words, None, cancel).await
    }

    async fn recognize_run(
        self: &Arc<Self>,
        pcm: &[i16],
        sample_rate: u32,
        words: bool,
        language: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Heard> {
        self.wait_loading(cancel).await;
        let audio = to_f32_16k(pcm, sample_rate);
        let (me, language) = (self.clone(), language.map(str::to_string));
        let task = tokio::spawn(async move { me.recognize_now(audio, words, language.as_deref()).await });
        tokio::select! {
            result = task => result.map_err(|error| anyhow!("recognition task: {error}"))?,
            _ = cancel.cancelled() => bail!("recognition cancelled"),
        }
    }

    /// While a model is being chosen or loaded and none serves yet, a phrase waits a little for it instead of
    /// failing at once; a download or a failure does not make it wait.
    async fn wait_loading(&self, cancel: &CancellationToken) {
        let deadline = Instant::now() + LOADING_WAIT;
        while !self.ready() && Instant::now() < deadline && !cancel.is_cancelled() {
            let loading = matches!(self.lock().phase, None | Some(Phase::Idle) | Some(Phase::Loading));
            if !loading {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn recognize_now(&self, audio: Vec<f32>, words: bool, asked: Option<&str>) -> Result<Heard> {
        if self.stop.is_cancelled() {
            bail!(self.say(Say::Stopped));
        }
        for attempt in 0..2 {
            let mut live = self.live.clone().lock_owned().await;
            let Some(worker) = live.as_mut() else {
                drop(live);
                self.wake.notify_one();
                bail!(self.not_ready());
            };
            let Some(entry) = catalog::find(&worker.model) else { bail!("unknown model {}", worker.model) };
            let language = self.language_asked(entry, asked);
            let request = Request::Run { language: language.clone(), words };
            let seconds = audio.len() as u32 / SAMPLE_RATE;
            let deadline = self.options.run_floor.max(RUN_PER_AUDIO_SECOND * seconds);
            let gpu = !worker.cpu_only;
            let why = match worker.conn.call(&request, &audio, deadline).await {
                Ok(Response::Text { text, words, language: heard }) => {
                    // What it detected is heard; a model of one language writes in it; a language told is only told.
                    let by = match (&heard, entry.languages) {
                        (Some(_), _) => Some(LanguageBy::Detected),
                        (None, [_]) => Some(LanguageBy::Model),
                        (None, _) => language.as_ref().map(|_| LanguageBy::Told),
                    };
                    return Ok(Heard {
                        text,
                        language: heard.or(language),
                        language_by: by,
                        words: words
                            .into_iter()
                            .map(|word| HeardWord {
                                word: word.text,
                                start: word.t0_ms as f64 / 1000.0,
                                end: word.t1_ms as f64 / 1000.0,
                            })
                            .collect(),
                    });
                }
                Ok(Response::Error { message, backend: false, fault }) => bail!(self.worker_says(fault, message)),
                Ok(Response::Error { message, backend: true, fault }) => self.worker_says(fault, message),
                Ok(other) => self.say(Say::WrongAnswer { answer: format!("{other:?}") }),
                Err(broken @ Broken::Died(_)) => {
                    let words = worker.conn.post_mortem(&*self.options.wording).await;
                    format!("{}{words}", self.say(broken.say()))
                }
                Err(broken) => self.with_log_tail(self.say(broken.say())),
            };
            // The worker is unusable: it ends here, another one comes.
            let model = worker.model.clone();
            live.take();
            *locked(&self.serving) = None;
            drop(live);
            self.note_failure(&why, gpu);
            if attempt == 1 || !self.may_restart() {
                self.wake.notify_one();
                bail!(why);
            }
            let Some(entry) = catalog::find(&model) else { bail!(why) };
            self.set_phase(Phase::Loading);
            match self.spawn_loaded(entry, &self.file_of(entry)).await {
                Ok(worker) => {
                    *locked(&self.serving) =
                        Some((worker.model.clone(), worker.backend.clone(), worker.device.clone()));
                    *self.live.lock().await = Some(worker);
                    self.set_phase(Phase::Ready);
                }
                Err(error) => {
                    self.fail(error.to_string());
                    self.wake.notify_one();
                    bail!(error);
                }
            }
        }
        bail!(self.not_ready())
    }

    fn not_ready(&self) -> String {
        let state = self.lock();
        match (state.phase, &state.error) {
            (Some(Phase::Downloading), _) => {
                self.say(Say::StillDownloading { done_mb: state.bytes / MB, total_mb: state.total / MB })
            }
            (_, Some(error)) => error.clone(),
            (Some(Phase::Idle), _) | (None, _) => self.say(Say::NoModelChosen),
            _ => self.say(Say::Loading),
        }
    }
}

/// Whether the file on disk has the expected SHA-256 (read on a blocking thread: hundreds of megabytes).
async fn file_matches(path: &Path, sha256: &str) -> bool {
    let (path, sha256) = (path.to_path_buf(), sha256.to_string());
    tokio::task::spawn_blocking(move || {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        let Ok(mut file) = std::fs::File::open(&path) else { return false };
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        loop {
            match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => hasher.update(&buffer[..read]),
                Err(_) => return false,
            }
        }
        let hex: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        hex.eq_ignore_ascii_case(&sha256)
    })
    .await
    .unwrap_or(false)
}

fn log_path(dir: &Path) -> PathBuf {
    dir.join("logs").join("asr-worker.log")
}

fn rotate(log: &Path) {
    if std::fs::metadata(log).is_ok_and(|meta| meta.len() > LOG_ROTATE_BYTES) {
        let _ = std::fs::rename(log, log.with_extension("log.1"));
    }
}

/// The log's last meaningful line, cut short.
fn log_tail(log: &Path) -> Option<String> {
    let text = std::fs::read_to_string(log).ok()?;
    let line = text.lines().map(str::trim).rfind(|line| !line.is_empty())?;
    Some(line.chars().take(200).collect())
}

/// 16-bit PCM at any rate as 16 kHz f32 in [-1, 1] (linear resampling; the stations already send 16 kHz).
pub fn to_f32_16k(pcm: &[i16], sample_rate: u32) -> Vec<f32> {
    let samples: Vec<f32> = pcm.iter().map(|&sample| f32::from(sample) / 32768.0).collect();
    if sample_rate == SAMPLE_RATE || sample_rate == 0 || samples.is_empty() {
        return samples;
    }
    let ratio = f64::from(sample_rate) / f64::from(SAMPLE_RATE);
    let count = ((samples.len() as f64) / ratio).floor() as usize;
    (0..count)
        .map(|index| {
            let at = index as f64 * ratio;
            let left = at.floor() as usize;
            let right = (left + 1).min(samples.len() - 1);
            let fraction = (at - left as f64) as f32;
            samples[left] * (1.0 - fraction) + samples[right] * fraction
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// GigaAM v3 with punctuation: a model that knows Russian only.
    const GIGAAM: &str = "v3_e2e_rnnt";
    /// GigaAM v4: the first model of Russian.
    const GIGAAM_V4: &str = "v4_rnnt";
    use crate::local::protocol::{read_message, write_message};

    /// What a worker in memory does with each run, in order; past the list it hears «привет».
    #[derive(Clone, Copy, Debug)]
    enum Act {
        Hear,
        Crash,
        GpuFault,
        Hang,
    }

    struct MemoryLaunch {
        acts: Mutex<VecDeque<Act>>,
        launches: AtomicUsize,
        cpu_only_launches: AtomicUsize,
        /// The load fails on a GPU worker with a backend error.
        gpu_load_fails: bool,
        /// Every load fails as a bad file does.
        load_fails: bool,
        /// The language each phrase was told.
        told: Arc<Mutex<Vec<Option<String>>>>,
    }

    impl MemoryLaunch {
        fn new(acts: &[Act]) -> Arc<MemoryLaunch> {
            Arc::new(MemoryLaunch {
                acts: Mutex::new(acts.iter().copied().collect()),
                launches: AtomicUsize::new(0),
                cpu_only_launches: AtomicUsize::new(0),
                gpu_load_fails: false,
                load_fails: false,
                told: Arc::default(),
            })
        }
    }

    impl Launch for MemoryLaunch {
        fn launch(&self, cpu_only: bool) -> std::io::Result<Conn> {
            self.launches.fetch_add(1, Ordering::SeqCst);
            if cpu_only {
                self.cpu_only_launches.fetch_add(1, Ordering::SeqCst);
            }
            let (gateway_side, worker_side) = tokio::io::duplex(1 << 20);
            let (gateway_read, gateway_write) = tokio::io::split(gateway_side);
            let act = self.acts.lock().unwrap().pop_front();
            let gpu_load_fails = self.gpu_load_fails && !cpu_only;
            let load_fails = self.load_fails;
            let told = self.told.clone();
            std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                runtime.block_on(async move {
                    use tokio::io::AsyncReadExt;
                    let (mut reader, mut writer) = tokio::io::split(worker_side);
                    loop {
                        let mut buffer = Vec::new();
                        // One frame: lengths are read as the real worker would.
                        let mut head = [0u8; 4];
                        if reader.read_exact(&mut head).await.is_err() {
                            return;
                        }
                        let json_len = u32::from_le_bytes(head) as usize;
                        let mut json = vec![0u8; json_len];
                        reader.read_exact(&mut json).await.unwrap();
                        reader.read_exact(&mut head).await.unwrap();
                        let mut audio = vec![0u8; u32::from_le_bytes(head) as usize];
                        reader.read_exact(&mut audio).await.unwrap();
                        buffer.extend_from_slice(&(json_len as u32).to_le_bytes());
                        buffer.extend_from_slice(&json);
                        buffer.extend_from_slice(&(audio.len() as u32).to_le_bytes());
                        buffer.extend_from_slice(&audio);
                        let (request, _) = read_message::<Request>(&mut buffer.as_slice()).unwrap().unwrap();
                        let response = match request {
                            Request::Load { .. } if gpu_load_fails => {
                                Response::Error { message: "no GPU".into(), backend: true, fault: None }
                            }
                            Request::Load { path } if load_fails => Response::Error {
                                message: format!("load {}: gguf load error", path.display()),
                                backend: false,
                                fault: Some(WorkerFault::ModelDidNotLoad),
                            },
                            Request::Load { .. } => Response::Loaded {
                                backend: if cpu_only { "cpu".into() } else { "metal".into() },
                                device: String::new(),
                            },
                            Request::Run { language, .. } => match act {
                                Some(Act::Crash) => return,
                                Some(Act::Hang) => std::future::pending().await,
                                Some(Act::GpuFault) => {
                                    Response::Error { message: "device lost".into(), backend: true, fault: None }
                                }
                                Some(Act::Hear) | None => {
                                    // As the engine: a language detected only when none was told.
                                    let detected = language.is_none().then(|| "uk".to_string());
                                    told.lock().unwrap().push(language);
                                    Response::Text {
                                        text: "привет".into(), words: Vec::new(), language: detected
                                    }
                                }
                            },
                        };
                        let mut out = Vec::new();
                        write_message(&mut out, &response, &[]).unwrap();
                        use tokio::io::AsyncWriteExt;
                        if writer.write_all(&out).await.is_err() {
                            return;
                        }
                    }
                });
            });
            Ok(Conn { reader: Box::new(gateway_read), writer: Box::new(gateway_write), child: None, log_from: None })
        }
    }

    /// A service with the default model's file in place (a few bytes of the right size are not needed: `present`
    /// only checks the size, so a sparse file of that size stands in).
    fn service(launch: Arc<MemoryLaunch>, gpu: bool) -> (Arc<LocalAsr>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let entry = catalog::find(GIGAAM).unwrap();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        let file = std::fs::File::create(models.join(entry.file)).unwrap();
        file.set_len(entry.size).unwrap();
        let mut options = LocalAsrOptions::new(dir.path().to_path_buf(), None, None, gpu, crate::test_http());
        options.run_floor = Duration::from_millis(300);
        options.pauses = [Duration::ZERO, Duration::ZERO];
        (LocalAsr::with_launch(options, launch), dir)
    }

    /// A service with these models' files in place, the household speaking `household` (changed through the
    /// returned cell) and ASR_LANGUAGE as `env`.
    fn speaking(
        launch: Arc<MemoryLaunch>,
        models: &[&str],
        household: &str,
        env: Option<&str>,
    ) -> (Arc<LocalAsr>, Arc<Mutex<String>>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("models");
        std::fs::create_dir_all(&folder).unwrap();
        for model in models {
            let entry = catalog::find(model).unwrap();
            std::fs::File::create(folder.join(entry.file)).unwrap().set_len(entry.size).unwrap();
        }
        let cell = Arc::new(Mutex::new(household.to_string()));
        let mut options =
            LocalAsrOptions::new(dir.path().to_path_buf(), None, env.map(str::to_string), false, crate::test_http());
        let read = cell.clone();
        options.household = Arc::new(move || Some(read.lock().unwrap().clone()));
        options.run_floor = Duration::from_millis(300);
        options.pauses = [Duration::ZERO, Duration::ZERO];
        (LocalAsr::with_launch(options, launch), cell, dir)
    }

    async fn heard_with(asr: &Arc<LocalAsr>, launch: &MemoryLaunch) -> Option<String> {
        asr.settle().await;
        assert_eq!(asr.status().phase, Phase::Ready, "{:?}", asr.status());
        asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.unwrap();
        launch.told.lock().unwrap().pop().unwrap()
    }

    #[tokio::test]
    async fn an_english_household_with_only_gigaam_keeps_it_and_names_the_model_to_fetch() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _cell, _dir) = speaking(launch.clone(), &[GIGAAM], "en", None);
        asr.serve(None);
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("ru"), "GigaAM is told its own language");
        let status = asr.status();
        assert_eq!(status.model.as_deref(), Some(GIGAAM));
        assert_eq!(status.needs.as_deref(), Some("whisper-small"));
        assert_eq!(status.language.as_deref(), Some("en"));
        assert_eq!(status.instead_of, None);
        // Nothing was fetched for the language: only GigaAM is here.
        assert_eq!(status.installed, vec![GIGAAM.to_string()]);
    }

    #[tokio::test]
    async fn an_english_household_hears_with_a_model_here_that_knows_english_and_russian_brings_the_choice_back() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, cell, _dir) = speaking(launch.clone(), &[GIGAAM, "parakeet-0.6b-v3"], "en", None);
        asr.serve(Some(GIGAAM));
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("en"));
        let status = asr.status();
        assert_eq!(status.serving.as_deref(), Some("parakeet-0.6b-v3"));
        assert_eq!(status.instead_of.as_deref(), Some(GIGAAM));
        assert_eq!(status.needs, None);

        *cell.lock().unwrap() = "ru".into();
        asr.relook();
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("ru"));
        let status = asr.status();
        assert_eq!(status.serving.as_deref(), Some(GIGAAM));
        assert_eq!(status.instead_of, None);
    }

    /// Layer 6 of docs/plans/continuous-talk-b9-fixes.md: a language the model was told is reported as told, one it
    /// detected as heard, and GigaAM's as the model's.
    #[tokio::test]
    async fn the_language_reported_says_whether_it_was_heard_told_or_the_model_s() {
        let hear = |asr: Arc<LocalAsr>| async move {
            asr.settle().await;
            asr.hear(&[0i16; 1_600], 16_000, false, &CancellationToken::new()).await.unwrap()
        };
        let both = [GIGAAM, "parakeet-0.6b-v3"];
        let (asr, _cell, _dir) = speaking(MemoryLaunch::new(&[]), &both, "en", None);
        asr.serve(Some("parakeet-0.6b-v3"));
        let heard = hear(asr.clone()).await;
        assert_eq!((heard.language.as_deref(), heard.language_by), (Some("en"), Some(LanguageBy::Told)));
        assert_eq!((heard.detected(), heard.model_language()), (None, None), "told is not heard");

        let (asr, _cell, _dir) = speaking(MemoryLaunch::new(&[]), &both, "en", Some(""));
        asr.serve(Some("parakeet-0.6b-v3"));
        let heard = hear(asr.clone()).await;
        assert_eq!((heard.detected(), heard.language_by), (Some("uk"), Some(LanguageBy::Detected)));

        let (asr, _cell, _dir) = speaking(MemoryLaunch::new(&[]), &[GIGAAM], "en", None);
        asr.serve(None);
        let heard = hear(asr.clone()).await;
        assert_eq!((heard.model_language(), heard.detected()), (Some("ru"), None), "GigaAM writes Russian");
    }

    #[tokio::test]
    async fn asr_language_in_the_env_wins_over_the_household_and_a_blank_one_tells_nothing() {
        let launch = MemoryLaunch::new(&[]);
        let both = [GIGAAM, "parakeet-0.6b-v3"];
        let (asr, _cell, _dir) = speaking(launch.clone(), &both, "en", Some("ru"));
        asr.serve(None);
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("ru"));
        assert_eq!(asr.status().serving.as_deref(), Some(GIGAAM), "Russian wanted: GigaAM stays");
        asr.serve(Some("parakeet-0.6b-v3"));
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("ru"));

        let launch = MemoryLaunch::new(&[]);
        let (asr, _cell, _dir) = speaking(launch.clone(), &both, "en", Some(""));
        asr.serve(Some("parakeet-0.6b-v3"));
        assert_eq!(heard_with(&asr, &launch).await, None, "blank: the model hears which itself");
        asr.serve(None);
        assert_eq!(heard_with(&asr, &launch).await.as_deref(), Some("ru"));
        assert_eq!(asr.status().serving.as_deref(), Some(GIGAAM), "no language: the choice serves");
    }

    /// A recording is not of the household: its language is the one named, else the model hears it.
    #[tokio::test]
    async fn a_recording_is_told_the_language_asked_and_never_the_households() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _cell, _dir) = speaking(launch.clone(), &[GIGAAM, "parakeet-0.6b-v3"], "ru", None);
        asr.serve(Some("parakeet-0.6b-v3"));
        asr.settle().await;
        let cancel = CancellationToken::new();
        for (asked, told) in [(Some(""), None), (Some("en"), Some("en")), (Some("ja"), None), (None, Some("ru"))] {
            asr.recognize_heard(&[0i16; 1_600], 16_000, asked, &cancel).await.unwrap();
            let last = launch.told.lock().unwrap().last().cloned().flatten();
            assert_eq!(last.as_deref(), told, "{asked:?}");
        }
        // A model of one language is told its own, and says that it knows no other.
        asr.serve(Some(GIGAAM));
        asr.settle().await;
        let heard = asr.recognize_heard(&[0i16; 1_600], 16_000, Some("en"), &cancel).await.unwrap();
        assert_eq!(heard.model_language(), Some("ru"));
    }

    #[tokio::test]
    async fn a_fresh_computer_fetches_nothing_before_the_language_then_the_small_first_model() {
        let launch = MemoryLaunch::new(&[]);
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        // No household language yet (the cell is blank): the gateway's start serves nothing.
        let cell = Arc::new(Mutex::new(String::new()));
        let household = cell.clone();
        let mut options = LocalAsrOptions::new(dir.path().to_path_buf(), None, None, false, crate::test_http());
        options.household = Arc::new(move || Some(household.lock().unwrap().clone()).filter(|code| !code.is_empty()));
        let asr = LocalAsr::with_launch(options, launch.clone());
        asr.serve(None);
        asr.settle().await;
        let status = asr.status();
        assert_eq!(status.model, None, "{status:?}");
        assert_eq!(status.phase, Phase::Idle);
        assert_eq!(status.needs, None);
        assert!(status.installed.is_empty());
        assert_eq!(launch.launches.load(Ordering::SeqCst), 0);

        // The language arrives (the start screen, the first sign-in): the small model for it is chosen and fetched.
        *cell.lock().unwrap() = "en".into();
        asr.relook();
        let status = asr.status();
        assert_eq!(status.model.as_deref(), Some("whisper-small"));
        assert_eq!(status.instead_of, None, "no choice was made: nothing is «instead of» another");
        *cell.lock().unwrap() = "ru".into();
        asr.relook();
        assert_eq!(asr.status().model.as_deref(), Some(GIGAAM_V4), "Russian starts with GigaAM v4");
    }

    #[tokio::test]
    async fn a_resting_computer_keeps_no_worker_and_hears_again_when_woken() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _dir) = service(launch.clone(), false);
        ready(&asr).await;
        asr.rest(true);
        asr.settle().await;
        let status = asr.status();
        assert!(status.resting);
        assert_eq!(status.phase, Phase::Idle);
        assert_eq!(status.serving, None, "the model is not kept in memory");
        assert!(!asr.ready());
        asr.rest(false);
        asr.settle().await;
        assert_eq!(asr.status().phase, Phase::Ready);
        assert_eq!(launch.launches.load(Ordering::SeqCst), 2, "a new worker after the rest");
    }

    async fn ready(asr: &Arc<LocalAsr>) {
        asr.choose(GIGAAM);
        asr.settle().await;
        assert_eq!(asr.status().phase, Phase::Ready, "{:?}", asr.status());
    }

    #[tokio::test]
    async fn a_chosen_model_on_disk_loads_in_a_worker_and_a_phrase_is_heard() {
        let launch = MemoryLaunch::new(&[Act::Hear]);
        let (asr, _dir) = service(launch.clone(), true);
        assert_eq!(asr.status().phase, Phase::Idle);
        ready(&asr).await;
        let status = asr.status();
        assert_eq!(status.serving.as_deref(), Some(GIGAAM));
        assert_eq!(status.backend.as_deref(), Some("metal"));
        assert_eq!(status.installed, vec![GIGAAM.to_string()]);
        let text = asr.recognize(&[0i16; 16_000], 16_000, &CancellationToken::new()).await.unwrap();
        assert_eq!(text, "привет");
        assert_eq!(launch.launches.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_worker_that_crashes_is_replaced_and_the_phrase_asked_again() {
        let launch = MemoryLaunch::new(&[Act::Crash]);
        let (asr, _dir) = service(launch.clone(), true);
        ready(&asr).await;
        let text = asr.recognize(&[0i16; 16_000], 16_000, &CancellationToken::new()).await.unwrap();
        assert_eq!(text, "привет");
        assert_eq!(launch.launches.load(Ordering::SeqCst), 2);
        // A crash on a GPU worker is the GPU's: the new one is on the processor.
        assert_eq!(launch.cpu_only_launches.load(Ordering::SeqCst), 1);
        assert!(asr.status().gpu_failed);
        assert_eq!(asr.status().backend.as_deref(), Some("cpu"));
    }

    #[tokio::test]
    async fn a_gpu_fault_moves_recognition_to_the_processor_until_retry() {
        let launch = MemoryLaunch::new(&[Act::GpuFault]);
        let (asr, _dir) = service(launch.clone(), true);
        ready(&asr).await;
        assert_eq!(asr.recognize(&[0i16; 8_000], 16_000, &CancellationToken::new()).await.unwrap(), "привет");
        assert!(asr.status().gpu_failed);
        asr.restart().await;
        assert!(!asr.status().gpu_failed);
        asr.settle().await;
        assert_eq!(asr.status().backend.as_deref(), Some("metal"));
    }

    #[tokio::test]
    async fn a_hung_worker_is_ended_after_its_deadline_and_another_answers() {
        let launch = MemoryLaunch::new(&[Act::Hang]);
        let (asr, _dir) = service(launch.clone(), false);
        ready(&asr).await;
        let text = asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.unwrap();
        assert_eq!(text, "привет");
        assert_eq!(launch.launches.load(Ordering::SeqCst), 2);
        // GPU not allowed: every worker was on the processor, so it is not the GPU's fault.
        assert!(!asr.status().gpu_failed);
    }

    #[tokio::test]
    async fn three_failures_in_five_minutes_pause_the_restarts_until_retry() {
        let launch = MemoryLaunch::new(&[Act::Crash, Act::Crash, Act::Crash]);
        let (asr, _dir) = service(launch.clone(), false);
        ready(&asr).await;
        // The phrase fails twice: the worker and its replacement both crash.
        assert!(asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.is_err());
        // The background brings a third worker; it crashes too, and the restarts stop.
        asr.settle().await;
        assert!(asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.is_err());
        let status = asr.status();
        assert!(status.paused, "{status:?}");
        assert_eq!(status.phase, Phase::Failed);
        assert!(status.error.unwrap().contains("times in 5 minutes"));
        asr.retry();
        asr.settle().await;
        assert_eq!(asr.status().phase, Phase::Ready);
        assert_eq!(asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.unwrap(), "привет");
    }

    #[tokio::test]
    async fn a_load_that_fails_on_the_gpu_is_done_again_on_the_processor() {
        let launch = Arc::new(MemoryLaunch {
            acts: Mutex::new(VecDeque::new()),
            launches: AtomicUsize::new(0),
            cpu_only_launches: AtomicUsize::new(0),
            gpu_load_fails: true,
            load_fails: false,
            told: Arc::default(),
        });
        let (asr, _dir) = service(launch.clone(), true);
        ready(&asr).await;
        assert_eq!(asr.status().backend.as_deref(), Some("cpu"));
        assert!(asr.status().gpu_failed);
    }

    #[tokio::test]
    async fn a_file_that_will_not_load_and_is_not_whole_is_deleted_to_be_fetched_again() {
        let launch = Arc::new(MemoryLaunch {
            acts: Mutex::new(VecDeque::new()),
            launches: AtomicUsize::new(0),
            cpu_only_launches: AtomicUsize::new(0),
            gpu_load_fails: false,
            load_fails: true,
            told: Arc::default(),
        });
        let (asr, dir) = service(launch, false);
        asr.choose(GIGAAM);
        asr.settle().await;
        let entry = catalog::find(GIGAAM).unwrap();
        // The stand-in file is zeros: its hash is not the model's, so it goes, and no failure is left standing.
        assert!(!dir.path().join("models").join(entry.file).exists());
        let status = asr.status();
        assert_eq!(status.error, None);
        assert!(!status.paused);
    }

    #[tokio::test]
    async fn a_model_without_gguf_says_so_and_nothing_starts() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _dir) = service(launch.clone(), true);
        asr.choose("v2_rnnt");
        asr.settle().await;
        let status = asr.status();
        assert_eq!(status.phase, Phase::Failed);
        assert!(status.error.unwrap().contains("v2_rnnt"));
        assert_eq!(launch.launches.load(Ordering::SeqCst), 0);
        let error = asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.unwrap_err();
        assert!(error.to_string().contains("v2_rnnt"), "{error}");
    }

    #[tokio::test]
    async fn a_stopped_engine_ends_its_worker_and_starts_no_other() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _dir) = service(launch.clone(), true);
        ready(&asr).await;
        asr.shutdown().await;
        assert!(asr.live.lock().await.is_none());
        assert!(!asr.ready());
        assert!(asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await.is_err());
        asr.settle().await;
        assert_eq!(launch.launches.load(Ordering::SeqCst), 1, "no worker after the stop");
    }

    #[tokio::test]
    async fn a_phrase_in_the_first_seconds_waits_for_the_model_instead_of_failing() {
        let launch = MemoryLaunch::new(&[]);
        let (asr, _dir) = service(launch, true);
        let early = {
            let asr = asr.clone();
            tokio::spawn(async move { asr.recognize(&[0i16; 1_600], 16_000, &CancellationToken::new()).await })
        };
        tokio::time::sleep(Duration::from_millis(200)).await;
        ready(&asr).await;
        assert_eq!(early.await.unwrap().unwrap(), "привет");
    }

    #[test]
    fn audio_at_another_rate_comes_to_16_khz_and_16_khz_stays_as_it_is() {
        assert_eq!(to_f32_16k(&[16384, -16384], 16_000), vec![0.5, -0.5]);
        assert_eq!(to_f32_16k(&[0; 48_000], 48_000).len(), 16_000);
        assert_eq!(to_f32_16k(&[0; 8_000], 8_000).len(), 16_000);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_that_dies_says_how_and_what_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("asr-worker.log");
        std::fs::write(&log, "an earlier worker's words\n").unwrap();
        let from = std::fs::metadata(&log).unwrap().len();
        let stderr = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        let child = tokio::process::Command::new("sh")
            .args(["-c", "echo 'ggml: cannot run here' >&2; kill -ILL $$"])
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr))
            .spawn()
            .unwrap();
        let mut conn = Conn {
            reader: Box::new(tokio::io::empty()),
            writer: Box::new(tokio::io::sink()),
            child: Some(child),
            log_from: Some((log.clone(), from)),
        };
        let words = conn.post_mortem(&crate::says::English).await;
        assert!(words.contains("signal 4: the processor does not know an instruction"), "{words}");
        assert!(words.ends_with(": ggml: cannot run here"), "{words}");
        assert_eq!(said_since(&log, 0).first().map(String::as_str), Some("an earlier worker's words"));
        assert_eq!(said_since(&log, 10_000), said_since(&log, 0), "a log cut since: all of it");
    }

    /// Windows, test 21.11: the engine built for the CI's processor died at its first AVX-512 instruction — exit
    /// status 0xC000001D. A worker that ends so is named by it, with its last line.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_worker_that_dies_on_windows_says_how_and_what_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("asr-worker.log");
        std::fs::write(&log, "an earlier worker's words\n").unwrap();
        let from = std::fs::metadata(&log).unwrap().len();
        let stderr = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        let child = tokio::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::Error.WriteLine('ggml: cannot run here'); exit -1073741795",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr))
            .spawn()
            .unwrap();
        let mut conn = Conn {
            reader: Box::new(tokio::io::empty()),
            writer: Box::new(tokio::io::sink()),
            child: Some(child),
            log_from: Some((log.clone(), from)),
        };
        let words = conn.post_mortem(&crate::says::English).await;
        assert!(words.contains("exit code 0xC000001D: the processor does not know an instruction"), "{words}");
        assert!(words.ends_with(": ggml: cannot run here"), "{words}");
    }
}
