//! The own voice's server (tts-server: Silero and Piper) set up and kept by the desktop app itself
//! (docs/plans/speech-servers.md, stage 5). Nothing to install by hand on a new computer:
//!
//! - The first own voice chosen installs its Python: uv (the app's own, DUOWAVE_UV) makes an environment in
//!   DATA_DIR/speech/tts with PyTorch for this computer (PyPI's on a Mac, the processor's build elsewhere), the
//!   server's packages and Piper's environment beside it (Piper is GPL-3.0: its own program, never in the server's
//!   process). The folders carry the requirements' hash (`env-1a2b3c4d`): an app with other pins installs beside the
//!   old ones — never moved, uv's launchers know their folder — and `ready.json`, written last, says which serve.
//! - While an own voice is chosen the server runs: started with the gateway, raised again after a crash (2 s, 10 s;
//!   three failures in five minutes pause it until «Повторить»), stopped when another voice speaks.
//! - It ends with the app: started with a pipe on its stdin (`--exit-with-parent`), it ends when the pipe closes —
//!   the app's quit or crash alike.
//! - A part checks itself (the voice kit, fix 10 of docs/plans/continuous-talk-b9-fixes.md): Piper's folder in the
//!   shared short root carries this app's mark (`piper-1a2b3c4d-5e6f70`), so no app's install takes another's away;
//!   the kit counts as here only while its Python and Piper with its own Python are in place, and Piper ran at its
//!   install; a kit that lost a part is put back once by itself, the environment kept when it is whole.
//! - Pokka and GigaEdge are parts beside the kit, each in a folder of its own that its first voice brings: Pokka's
//!   Python environment, GigaEdge's library of audio.cpp (a pinned release, checked by its hash). They stand on the
//!   light kit, so neither needs PyTorch, and a kit that is here is not installed again for them.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::core::events::{EventBus, GatewayEvent};

/// The id the panel's «Голосу нужна модель …» and a pending voice know the environment by.
pub const RUNTIME_ID: &str = "tts-runtime";
pub const RUNTIME_TITLE: &str = "Свой голос (Silero и Piper)";
/// The light environment's title: Piper alone.
pub const PIPER_TITLE: &str = "Голос Piper";
pub const POKKA_TITLE: &str = "Голос Pokka";
pub const GIGAEDGE_TITLE: &str = "Голос GigaEdge";
pub const SUPERTONIC_TITLE: &str = "Голос Supertonic";

/// audio.cpp's C library that speaks GigaEdge (Apache-2.0), its release and the archive of each system by its hash.
const AUDIOCPP_VERSION: &str = "0.9.9";
const AUDIOCPP_LIBRARIES: &[(&str, &str, &str, &str)] = &[
    (
        "macos",
        "aarch64",
        "macos-arm64-metal.tar.gz",
        "8c32913588233c2d99c055dc8c2630b27dd4166bf9dcdc0a6cf3263910f9597d",
    ),
    ("macos", "x86_64", "macos-x64-cpu.tar.gz", "af53b757ca832a780345da026f910844cb1ee909584d35ebb4eff7258498a152"),
    (
        "linux",
        "x86_64",
        "ubuntu-x64-cpu-portable.tar.gz",
        "d90e855a1e5f7bb34f53a39333a44ada6fa233dc96f3777246837dcac394c6b1",
    ),
    (
        "windows",
        "x86_64",
        "windows-x64-cpu-portable.zip",
        "c840d7ec02983597be12f9362af2d3552f7353795788d3b5504f2059496e7fe8",
    ),
];
/// The systems pokka-tts has a wheel for.
const POKKA_SYSTEMS: &[(&str, &str)] =
    &[("macos", "aarch64"), ("linux", "x86_64"), ("linux", "aarch64"), ("windows", "x86_64")];
/// The systems the pinned onnxruntime of Supertonic has a wheel for.
const SUPERTONIC_SYSTEMS: &[(&str, &str)] = POKKA_SYSTEMS;

fn audiocpp_library() -> Option<(&'static str, &'static str)> {
    AUDIOCPP_LIBRARIES
        .iter()
        .find(|(os, arch, ..)| (*os, *arch) == (std::env::consts::OS, std::env::consts::ARCH))
        .map(|(_, _, file, hash)| (*file, *hash))
}

/// What an install sets up (docs/plans/onboarding-computer.md, part E): Piper alone — its own environment and the
/// server's without PyTorch, the light first voice of a new computer — or everything, PyTorch for Silero too. The
/// server imports torch only for a Silero voice, so it runs on the light kit with Piper's voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    Piper,
    Full,
    /// The light kit and Pokka's environment beside it.
    Pokka,
    /// The light kit and GigaEdge's library beside it.
    GigaEdge,
    /// The light kit and Supertonic's environment beside it.
    Supertonic,
}

impl Kit {
    /// The kit a voice of this engine needs: Piper's voices the light one, every other engine all of it.
    pub fn for_engine(engine: &str) -> Kit {
        match engine {
            "piper" => Kit::Piper,
            "pokka" => Kit::Pokka,
            "gigaedge" => Kit::GigaEdge,
            "supertonic" => Kit::Supertonic,
            _ => Kit::Full,
        }
    }

    /// Whether it can be installed on this system: the parts come built for some of them only.
    pub fn runs_here(self) -> bool {
        match self {
            Kit::Piper | Kit::Full => true,
            Kit::Pokka => POKKA_SYSTEMS.contains(&(std::env::consts::OS, std::env::consts::ARCH)),
            Kit::GigaEdge => audiocpp_library().is_some(),
            Kit::Supertonic => SUPERTONIC_SYSTEMS.contains(&(std::env::consts::OS, std::env::consts::ARCH)),
        }
    }

    /// A part beside a kit rather than a kit of its own.
    fn is_part(self) -> bool {
        matches!(self, Kit::Pokka | Kit::GigaEdge | Kit::Supertonic)
    }

    /// The pins of a part that is a Python environment of its own; GigaEdge is a library.
    fn part_pins(self) -> Option<&'static str> {
        match self {
            Kit::Pokka => Some("requirements-pokka.txt"),
            Kit::Supertonic => Some("requirements-supertonic.txt"),
            Kit::Piper | Kit::Full | Kit::GigaEdge => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kit::Piper => "piper",
            Kit::Full => "full",
            Kit::Pokka => "pokka",
            Kit::GigaEdge => "gigaedge",
            Kit::Supertonic => "supertonic",
        }
    }
}

/// Written last into a part's folder: the part is whole.
const PART_READY: &str = "ready";
/// Where the app's own uv is (set by the app before the gateway starts).
const BUNDLED_UV_ENV: &str = crate::voice_lab::platform::BUNDLED_UV_ENV;
const PYTHON: &str = "3.12";
/// The server's /health within this long after its start, or the start failed.
const START_TIMEOUT: Duration = Duration::from_secs(90);
const FAILURE_WINDOW: Duration = Duration::from_secs(300);
const FAILURE_LIMIT: usize = 3;
const LOOK_EVERY: Duration = Duration::from_secs(30);
const LOG_ROTATE_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsPhase {
    /// Not installed: nothing asked for it yet.
    Missing,
    Installing,
    /// Installed, no own voice chosen: the server is not running.
    Idle,
    Starting,
    Ready,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatus {
    pub phase: TtsPhase,
    /// The install's step, for the panel: «Ставлю PyTorch».
    pub stage: Option<String>,
    pub percent: u32,
    pub error: Option<String>,
    pub paused: bool,
    pub port: u16,
}

pub struct ManagedTtsOptions {
    /// DATA_DIR/speech/tts: the environments, ready.json, the logs.
    pub dir: PathBuf,
    /// tts-server: server.py and its requirements (the app's resources, the repository's folder elsewhere).
    pub server_dir: PathBuf,
    /// The voices' folder (TTS_MODELS_DIR): the gateway downloads into it, the server reads it.
    pub models_dir: PathBuf,
    /// Where Piper's environment goes: a short path. espeak-ng inside piper-tts keeps the path to its data in 160
    /// bytes, and DATA_DIR on a Mac (~/Library/Application Support/app.duowave.desktop/…) leaves no room for it.
    pub piper_root: PathBuf,
    pub port: u16,
}

#[derive(Default)]
struct State {
    installing: bool,
    /// The kit the last install was asked for: «Повторить» installs it again.
    kit: Option<Kit>,
    stage: Option<String>,
    percent: u32,
    error: Option<String>,
    wanted: bool,
    /// Kept up till then though another voice is chosen: it stands in for a cloned one (`lend`).
    lent_until: Option<Instant>,
    running: bool,
    starting: bool,
    paused: bool,
    failures: VecDeque<Instant>,
    /// A kit that lost a part was put back once by itself in this process: a second loss waits for «Повторить».
    healed: bool,
}

pub struct ManagedTts {
    options: ManagedTtsOptions,
    events: EventBus,
    state: Mutex<State>,
    child: tokio::sync::Mutex<Option<tokio::process::Child>>,
    wake: Arc<Notify>,
    stop: CancellationToken,
    /// Told when the server has come up or gone (`on_turn`).
    turned: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Drop for ManagedTts {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// This app's mark in the shared Piper root (the voice kit, fix 10 of docs/plans/continuous-talk-b9-fixes.md): its
/// data folder, hashed short. Apps with the same pins keep their Piper apart, so an install never takes another app's.
fn app_mark(dir: &Path) -> String {
    Sha256::digest(dir.to_string_lossy().as_bytes()).iter().take(3).map(|byte| format!("{byte:02x}")).collect()
}

/// The environment's programs, where uv puts them on each system.
fn program(env: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        env.join("Scripts").join(format!("{name}.exe"))
    } else {
        env.join("bin").join(name)
    }
}

/// PyTorch's processor build outside a Mac (PyPI's is the CUDA one there: gigabytes); a Mac takes PyPI's.
fn torch_index() -> Option<&'static str> {
    (!cfg!(target_os = "macos")).then_some("https://download.pytorch.org/whl/cpu")
}

/// The pinned `torch==…` line of a requirements file.
fn torch_pin(requirements: &str) -> Option<String> {
    requirements.lines().map(str::trim).find(|line| line.starts_with("torch==")).map(str::to_string)
}

/// The pinned `numpy==…` line: all the server itself needs besides the standard library (Piper is its own program).
fn numpy_pin(requirements: &str) -> Option<String> {
    requirements.lines().map(str::trim).find(|line| line.starts_with("numpy==")).map(str::to_string)
}

/// audio.cpp's library archive, fetched, checked against its pinned hash and unpacked into `dir`. Nothing of an archive
/// that is not the pinned one is unpacked.
async fn fetch_library(file: &str, hash: &str, dir: &Path, stop: &CancellationToken) -> Result<(), String> {
    let url = format!(
        "https://github.com/0xShug0/audio.cpp/releases/download/v{AUDIOCPP_VERSION}/audio-v{AUDIOCPP_VERSION}-lib-{file}"
    );
    let fetched = async {
        let answer = crate::utils::http::client().get(&url).send().await?.error_for_status()?;
        answer.bytes().await
    };
    let packed = tokio::select! {
        packed = fetched => packed.map_err(|error| error.to_string())?,
        _ = stop.cancelled() => return Err("canceled".into()),
    };
    let (dir, hash, zipped) = (dir.to_path_buf(), hash.to_string(), file.ends_with(".zip"));
    tokio::task::spawn_blocking(move || unpack_library(&packed, &hash, zipped, &dir))
        .await
        .map_err(|error| error.to_string())?
}

fn unpack_library(packed: &[u8], hash: &str, zipped: bool, dir: &Path) -> Result<(), String> {
    let got: String = Sha256::digest(packed).iter().map(|byte| format!("{byte:02x}")).collect();
    if got != hash {
        return Err(format!("audio.cpp's archive is not the pinned one ({got})"));
    }
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    // Both keep their entries inside the folder themselves.
    if zipped {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(packed)).map_err(|error| error.to_string())?;
        archive.extract(dir).map_err(|error| error.to_string())
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(packed)).unpack(dir).map_err(|error| error.to_string())
    }
}

impl ManagedTts {
    pub fn new(options: ManagedTtsOptions, events: EventBus) -> Arc<ManagedTts> {
        let log = options.dir.join("logs").join("tts-server.log");
        if std::fs::metadata(&log).is_ok_and(|meta| meta.len() > LOG_ROTATE_BYTES) {
            let _ = std::fs::rename(&log, log.with_extension("log.1"));
        }
        Arc::new(ManagedTts {
            options,
            events,
            state: Mutex::new(State::default()),
            child: tokio::sync::Mutex::new(None),
            wake: Arc::new(Notify::new()),
            stop: CancellationToken::new(),
            turned: OnceLock::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        locked(&self.state)
    }

    /// `told` runs each time the server has come up or gone: whoever shows who speaks looks at it then, and not at its
    /// next round (31.12: a voice just started, and the home said for 15 seconds more that nobody speaks).
    pub fn on_turn(&self, told: impl Fn() + Send + Sync + 'static) {
        let _ = self.turned.set(Box::new(told));
    }

    fn turn(&self) {
        if let Some(told) = self.turned.get() {
            told();
        }
    }

    pub fn port(&self) -> u16 {
        self.options.port
    }

    /// ready.json: which environments serve, for which requirements.
    fn ready(&self) -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(self.options.dir.join("ready.json")).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn ready_dir(&self, key: &str) -> PathBuf {
        let name =
            self.ready().and_then(|ready| ready.get(key).and_then(serde_json::Value::as_str).map(str::to_string));
        self.options.dir.join(name.unwrap_or_else(|| key.to_string()))
    }

    fn env_dir(&self) -> PathBuf {
        self.ready_dir("env")
    }

    fn piper_dir(&self) -> PathBuf {
        let path = self
            .ready()
            .and_then(|ready| ready.get("piperPath").and_then(serde_json::Value::as_str).map(PathBuf::from));
        path.unwrap_or_else(|| self.ready_dir("piper"))
    }

    fn logs(&self) -> PathBuf {
        self.options.dir.join("logs")
    }

    /// The requirements of a kit this app carries, hashed: an environment of other pins is installed anew. The light
    /// kit's are the server's numpy pin and Piper's environment.
    fn requirements_hash_of(&self, kit: Kit) -> String {
        let read = |name: &str| std::fs::read(self.options.server_dir.join(name)).unwrap_or_default();
        let mut hasher = Sha256::new();
        match kit {
            Kit::Full => {
                for name in ["requirements.txt", "requirements-piper.txt"] {
                    hasher.update(read(name));
                }
                hasher.update(PYTHON.as_bytes());
                hasher.update(torch_index().unwrap_or("pypi").as_bytes());
            }
            Kit::Piper => {
                let pins = String::from_utf8_lossy(&read("requirements.txt")).into_owned();
                hasher.update(numpy_pin(&pins).unwrap_or_default().as_bytes());
                hasher.update(read("requirements-piper.txt"));
                hasher.update(PYTHON.as_bytes());
                hasher.update(b"piper-only");
            }
            Kit::Pokka | Kit::Supertonic => {
                hasher.update(read(kit.part_pins().unwrap_or_default()));
                hasher.update(PYTHON.as_bytes());
            }
            Kit::GigaEdge => hasher.update(audiocpp_library().map_or("", |(_, hash)| hash).as_bytes()),
        }
        hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The kit ready.json names, for these very requirements, whether or not its parts are in place.
    fn named_kit(&self) -> Option<Kit> {
        let ready = self.ready()?;
        let hash = ready.get("requirements").and_then(serde_json::Value::as_str)?;
        [Kit::Full, Kit::Piper].into_iter().find(|kit| self.requirements_hash_of(*kit) == hash)
    }

    /// The kit that is here, for these requirements: ready.json names it and every part of it is in place.
    fn ready_kit(&self) -> Option<Kit> {
        self.named_kit().filter(|_| self.env_whole() && self.piper_whole())
    }

    /// The server's environment is in place. A link into a folder that is gone counts as missing (`exists` follows it).
    fn env_whole(&self) -> bool {
        program(&self.env_dir(), "python").exists()
    }

    /// Piper is in place: its command line and the Python it runs on (the voice kit, fix 10: on 20.12 another app's
    /// install took this app's Piper folder away, and its voices answered «not loaded» while the kit counted as here).
    fn piper_whole(&self) -> bool {
        let piper = self.piper_dir();
        program(&piper, "piper").exists() && program(&piper, "python").exists()
    }

    /// The kit this app installed that lost a part since: it is put back (`settle`).
    fn lost_part(&self) -> Option<Kit> {
        self.named_kit().filter(|_| !(self.env_whole() && self.piper_whole()))
    }

    /// An environment is here, for these requirements: the light one or all of it.
    pub fn installed(&self) -> bool {
        self.ready_kit().is_some()
    }

    /// A part's folder, by its pins: another version installs beside the old one.
    fn part_dir(&self, part: Kit) -> PathBuf {
        self.options.dir.join(format!("{}-{}", part.name(), &self.requirements_hash_of(part)[..8]))
    }

    /// A part is here, whole, and what the server is started with for it: its Python, GigaEdge's folder.
    fn part(&self, part: Kit) -> Option<PathBuf> {
        let dir = self.part_dir(part);
        if !dir.join(PART_READY).exists() {
            return None;
        }
        let serves = if part.part_pins().is_some() { program(&dir, "python") } else { dir };
        serves.exists().then_some(serves)
    }

    /// What is here serves this kit: everything serves Piper too; the parts stand on either.
    pub fn installed_for(&self, kit: Kit) -> bool {
        if kit.is_part() {
            return self.installed() && self.part(kit).is_some();
        }
        matches!((self.ready_kit(), kit), (Some(Kit::Full), _) | (Some(Kit::Piper), Kit::Piper))
    }

    pub fn installing(&self) -> bool {
        self.lock().installing
    }

    pub fn status(&self) -> TtsStatus {
        let installed = self.installed();
        let state = self.lock();
        let phase = if state.installing {
            TtsPhase::Installing
        } else if state.running && !state.starting {
            TtsPhase::Ready
        } else if state.starting {
            TtsPhase::Starting
        } else if state.error.is_some() {
            TtsPhase::Failed
        } else if installed {
            TtsPhase::Idle
        } else {
            TtsPhase::Missing
        };
        TtsStatus {
            phase,
            stage: state.stage.clone(),
            percent: state.percent,
            error: state.error.clone(),
            paused: state.paused,
            port: self.options.port,
        }
    }

    /// About what the install of everything takes here, MB: downloaded and on the disk.
    pub fn sizes() -> (u64, u64) {
        Self::sizes_of(Kit::Full)
    }

    /// About what a kit's install takes here, MB: downloaded and on the disk. The light kit is Python, numpy and
    /// Piper with onnxruntime: measured on a Mac 28.11 (docs/plans/onboarding-computer.md, stage 0) at 25 MB of
    /// Python and 62 MB of Piper's packages, 74 and 153 MB on the disk; Windows from its wheels' sizes.
    pub fn sizes_of(kit: Kit) -> (u64, u64) {
        match kit {
            Kit::Piper if cfg!(target_os = "macos") => (90, 260),
            Kit::Piper => (90, 280),
            Kit::Full if cfg!(target_os = "macos") => (250, 900),
            Kit::Full => (450, 1_600),
            // The parts alone, as measured on a Mac 24.12: Pokka's wheels; GigaEdge's library (36 MB on Linux).
            Kit::Pokka => (60, 160),
            Kit::GigaEdge => (36, 110),
            Kit::Supertonic => (45, 135),
        }
    }

    /// What installing a kit takes here now, MB: a part brings the light kit too when no kit is here.
    pub fn sizes_now(&self, kit: Kit) -> (u64, u64) {
        let (download, disk) = Self::sizes_of(kit);
        if !kit.is_part() || self.installed() {
            return (download, disk);
        }
        let base = Self::sizes_of(Kit::Piper);
        (download + base.0, disk + base.1)
    }

    /// The needs' title of a kit, as the panel shows it.
    pub fn title_of(kit: Kit) -> &'static str {
        match kit {
            Kit::Piper => PIPER_TITLE,
            Kit::Full => RUNTIME_TITLE,
            Kit::Pokka => POKKA_TITLE,
            Kit::GigaEdge => GIGAEDGE_TITLE,
            Kit::Supertonic => SUPERTONIC_TITLE,
        }
    }

    /// Whether an own voice is chosen: the server runs while it is, and stops when another voice speaks.
    pub fn want(&self, wanted: bool) {
        {
            let mut state = self.lock();
            if state.wanted == wanted {
                return;
            }
            state.wanted = wanted;
        }
        self.wake.notify_one();
    }

    /// The server is up for this long though another voice is chosen: one of its voices stands in for a cloned one
    /// that is late or down. Asked again, it stays longer.
    pub fn lend(&self, time: Duration) {
        let up = {
            let mut state = self.lock();
            state.lent_until = Some(Instant::now() + time);
            state.running || state.starting
        };
        if !up {
            self.wake.notify_one();
        }
    }

    /// The gateway stops: the server ends now, an install stops, and nothing starts again (the desktop app's restart
    /// of the gateway keeps the process, and the old gateway's parts are not always dropped).
    pub async fn shutdown(&self) {
        self.stop.cancel();
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
            tracing::info!("own voice server: stopped with the gateway");
        }
        self.lock().running = false;
    }

    /// «Повторить» / «Перезапустить»: the server started anew, the failures forgotten; an install that failed runs
    /// again. Nothing that is here is installed again, and a server on its way up is left to come up: it reads the
    /// voices as they are now (28.12: a voice chosen after the app's restart brought all of PyTorch to a home that has
    /// the light kit, and the speaker was silent meanwhile).
    pub async fn restart(self: &Arc<Self>) {
        let reinstall = {
            let mut state = self.lock();
            state.paused = false;
            state.failures.clear();
            state.error = None;
            let kit = self.kit_to_repeat(state.kit);
            if kit.is_none() && state.starting {
                return;
            }
            kit.filter(|_| !state.installing && state.wanted)
        };
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
        self.lock().running = false;
        if let Some(kit) = reinstall {
            self.install_kit(kit);
        }
        self.wake.notify_one();
    }

    /// The kit «Повторить» installs: the one asked for in this process, if it did not come to be here; else the one the
    /// home had and lost; else everything, when there is nothing at all. None: what is asked of it is here.
    fn kit_to_repeat(&self, asked: Option<Kit>) -> Option<Kit> {
        match asked {
            Some(kit) => (!self.installed_for(kit)).then_some(kit),
            None => (!self.installed()).then(|| self.named_kit().unwrap_or(Kit::Full)),
        }
    }

    /// A server wanted and not up yet, which will be: it starts, starts again after a failure, or its part is being
    /// installed.
    fn on_its_way(&self) -> bool {
        let (waits, installing) = {
            let state = self.lock();
            let lent = state.lent_until.is_some_and(|until| Instant::now() < until);
            ((state.wanted || lent) && !state.running && !state.paused, state.installing)
        };
        waits && !self.stop.is_cancelled() && (installing || self.installed())
    }

    /// Over once the server is up, or is not coming, or `most` has passed: a phrase waits for it that long.
    pub async fn coming(self: Arc<Self>, most: Duration) {
        let until = Instant::now() + most;
        while self.on_its_way() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// The background that keeps the server as the choice wants it; it holds the service weakly.
    pub fn start(self: &Arc<Self>) {
        let weak: Weak<ManagedTts> = Arc::downgrade(self);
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

    async fn settle(self: &Arc<Self>) {
        let (wanted, paused, installing) = {
            let state = self.lock();
            let lent = state.lent_until.is_some_and(|until| Instant::now() < until);
            (state.wanted || lent, state.paused, state.installing)
        };
        let mut child = self.child.lock().await;
        if !wanted {
            if let Some(mut running) = child.take() {
                let _ = running.kill().await;
                tracing::info!("own voice server: stopped (no own voice speaks)");
            }
            if std::mem::replace(&mut self.lock().running, false) {
                self.turn();
            }
            return;
        }
        if installing || paused || self.stop.is_cancelled() {
            return;
        }
        if !self.installed() {
            // A part of the kit is gone (another app's install, a cleaner, a move): it is put back once by itself, and
            // the server, which runs on the old paths, starts again on the new ones.
            if let Some(kit) = self.lost_part().filter(|_| !std::mem::replace(&mut self.lock().healed, true)) {
                tracing::warn!("own voice server: a part of the {} kit is gone: installing it again", kit.name());
                if let Some(mut running) = child.take() {
                    let _ = running.kill().await;
                }
                self.lock().running = false;
                drop(child);
                self.install_kit(kit);
            }
            return;
        }
        if let Some(running) = child.as_mut() {
            match running.try_wait() {
                Ok(None) => return,
                ended => {
                    // How it ended, for the log: a Windows crash status or a signal says more than its log's tail.
                    match &ended {
                        Ok(Some(status)) => tracing::warn!(
                            "own voice server: ended by itself — {}",
                            crate::speech::asr::local::words::exit_words(status)
                        ),
                        Err(error) => tracing::warn!("own voice server: its state is not read: {error}"),
                        Ok(None) => {}
                    }
                    child.take();
                    self.lock().running = false;
                    let tail = self.log_tail();
                    self.note_failure(crate::tr!(services::voice_server_stopped, tail = tail));
                    if self.lock().paused {
                        return;
                    }
                }
            }
        }
        let pause = match self.lock().failures.len() {
            0 => Duration::ZERO,
            1 => Duration::from_secs(2),
            _ => Duration::from_secs(10),
        };
        if !pause.is_zero() {
            tokio::select! {
                _ = tokio::time::sleep(pause) => {}
                _ = self.stop.cancelled() => return,
            }
        }
        match self.spawn().await {
            Ok(started) => {
                *child = Some(started);
                drop(child);
                self.lock().starting = true;
                let me = self.clone();
                tokio::spawn(async move { me.await_health().await });
            }
            Err(error) => self.note_failure(error),
        }
    }

    async fn spawn(&self) -> Result<tokio::process::Child, String> {
        let logs = self.logs();
        std::fs::create_dir_all(&logs).map_err(|error| format!("{}: {error}", logs.display()))?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(logs.join("tts-server.log"))
            .map_err(|error| error.to_string())?;
        let err = log.try_clone().map_err(|error| error.to_string())?;
        let python = program(&self.env_dir(), "python");
        let mut command = crate::utils::process::quiet(&python);
        command
            .arg("-u")
            .arg(self.options.server_dir.join("server.py"))
            .args(["--host", "127.0.0.1", "--port", &self.options.port.to_string(), "--exit-with-parent"])
            .arg("--models")
            .arg(&self.options.models_dir)
            .arg("--piper")
            .arg(program(&self.piper_dir(), "piper"));
        for (flag, part) in [("--pokka", Kit::Pokka), ("--gigaedge", Kit::GigaEdge), ("--supertonic", Kit::Supertonic)]
        {
            if let Some(serves) = self.part(part) {
                command.arg(flag).arg(serves);
            }
        }
        command
            // Compiled files in a cache of the app's own, never beside the code in the app's bundle (its signature).
            .env("PYTHONPYCACHEPREFIX", self.options.dir.join("pycache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(err))
            .kill_on_drop(true);
        let child = command.spawn().map_err(|error| crate::tr!(services::voice_server_did_not_start, error = error))?;
        tracing::info!("own voice server: starting on port {}", self.options.port);
        Ok(child)
    }

    /// The new server's /health, or why it is not up.
    async fn await_health(self: Arc<Self>) {
        let url = format!("http://127.0.0.1:{}/health", self.options.port);
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            let up = crate::utils::http::client()
                .get(&url)
                .timeout(Duration::from_millis(1500))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success());
            let exited = {
                let mut child = self.child.lock().await;
                // Stopped by us meanwhile (another voice speaks, «Перезапустить»): no failure of the server.
                if child.is_none() {
                    self.lock().starting = false;
                    return;
                }
                match child.as_mut() {
                    Some(child) => match child.try_wait() {
                        Ok(None) => false,
                        Ok(Some(status)) => {
                            tracing::warn!(
                                "own voice server: ended while starting — {}",
                                crate::speech::asr::local::words::exit_words(&status)
                            );
                            true
                        }
                        Err(_) => true,
                    },
                    None => true,
                }
            };
            if up && !exited {
                {
                    let mut state = self.lock();
                    state.starting = false;
                    state.running = true;
                    state.error = None;
                }
                tracing::info!("own voice server: up on port {}", self.options.port);
                self.turn();
                return;
            }
            if exited || Instant::now() > deadline {
                self.lock().starting = false;
                let tail = self.log_tail();
                let why = if exited {
                    crate::tr!(services::voice_server_did_not_start_tail, tail = tail)
                } else {
                    crate::tr!(services::voice_server_did_not_answer, seconds = START_TIMEOUT.as_secs(), tail = tail)
                };
                if let Some(mut child) = self.child.lock().await.take() {
                    let _ = child.kill().await;
                }
                self.note_failure(why);
                self.wake.notify_one();
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                _ = self.stop.cancelled() => return,
            }
        }
    }

    fn note_failure(&self, why: String) {
        tracing::warn!("own voice server: {why}");
        let mut state = self.lock();
        let now = Instant::now();
        state.failures.push_back(now);
        while state.failures.front().is_some_and(|at| now.duration_since(*at) > FAILURE_WINDOW) {
            state.failures.pop_front();
        }
        state.error = Some(why.clone());
        if state.failures.len() >= FAILURE_LIMIT {
            state.paused = true;
            state.error = Some(crate::tr!(services::voice_server_crashed, count = state.failures.len(), why = why));
        }
        drop(state);
        self.turn();
    }

    /// The server log's last line, as «: …», or nothing.
    fn log_tail(&self) -> String {
        let text = std::fs::read_to_string(self.logs().join("tts-server.log")).unwrap_or_default();
        text.lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .map(|line| format!(": {}", line.chars().take(200).collect::<String>()))
            .unwrap_or_default()
    }

    /// Installs everything in the background (`install_kit`).
    pub fn install(self: &Arc<Self>) {
        self.install_kit(Kit::Full);
    }

    /// Installs a kit in the background (a second call while one runs does nothing: a pending voice asks again when
    /// it ends, and gets the rest then). Its end wakes a pending voice (VoiceEngineInstalled with RUNTIME_ID).
    pub fn install_kit(self: &Arc<Self>, kit: Kit) {
        {
            let mut state = self.lock();
            if state.installing {
                return;
            }
            state.installing = true;
            state.kit = Some(kit);
            state.error = None;
            state.stage = Some(crate::tr!(services::preparing_installation));
            state.percent = 1;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let result = me.install_now(kit).await;
            {
                let mut state = me.lock();
                state.installing = false;
                state.stage = None;
                match &result {
                    Ok(()) => {
                        state.percent = 100;
                        state.error = None;
                    }
                    Err(why) => {
                        state.percent = 0;
                        state.error = Some(why.clone());
                    }
                }
            }
            if result.is_ok() {
                // A server of the old environment, if one runs: the next look starts it on the new one.
                if let Some(mut child) = me.child.lock().await.take() {
                    let _ = child.kill().await;
                }
                me.lock().running = false;
            }
            match result {
                Ok(()) => {
                    tracing::info!("own voice server: its environment is installed");
                    me.events.emit(GatewayEvent::VoiceEngineInstalled {
                        engine: RUNTIME_ID.into(),
                        device: "cpu".into(),
                        actor: None,
                    });
                }
                Err(why) => {
                    tracing::warn!("own voice server: the install failed: {why}");
                    // A pending voice learns of it the same way and fails with the reason.
                    me.events.emit(GatewayEvent::VoiceEngineInstalled {
                        engine: RUNTIME_ID.into(),
                        device: String::new(),
                        actor: None,
                    });
                }
            }
            me.wake.notify_one();
        });
    }

    fn stage(&self, label: &'static str, percent: u32) {
        let mut state = self.lock();
        state.stage = Some(crate::locale::text::translate(label, &[]));
        state.percent = percent;
    }

    async fn install_now(&self, kit: Kit) -> Result<(), String> {
        if !kit.is_part() {
            return self.install_base(kit).await;
        }
        if !self.installed() {
            self.install_base(Kit::Piper).await?;
        }
        self.install_part(kit).await
    }

    /// A part beside the kit: into its own folder from the start, the mark last.
    async fn install_part(&self, part: Kit) -> Result<(), String> {
        let dir = self.part_dir(part);
        let free = crate::voice_lab::platform::free_disk_bytes(&self.options.dir) / 1_000_000;
        let need = Self::sizes_of(part).1 + 500;
        if free > 0 && free < need {
            return Err(crate::tr!(services::free_mb_of, free = free, need = need));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let path = |p: &Path| p.to_string_lossy().into_owned();
        let worker = self.options.server_dir.join("worker.py");
        let (python, mut check) = if let Some(pins) = part.part_pins() {
            let label = if part == Kit::Pokka { "Ставлю Pokka" } else { "Ставлю Supertonic" };
            let uv = find_uv().await.ok_or_else(|| crate::tr!(services::could_not_find_uv))?;
            self.stage(label, 40);
            self.uv(&uv, &["venv".into(), "--python".into(), PYTHON.into(), path(&dir)]).await?;
            let python = program(&dir, "python");
            let pins = path(&self.options.server_dir.join(pins));
            self.stage(label, 55);
            self.uv(&uv, &["pip".into(), "install".into(), "-p".into(), path(&python), "-r".into(), pins]).await?;
            let _ = std::fs::remove_dir_all(self.options.dir.join("cache"));
            (python, vec![part.name().to_string()])
        } else {
            let (file, hash) = audiocpp_library().ok_or_else(|| crate::tr!(services::voice_not_for_system))?;
            self.stage("Ставлю GigaEdge", 50);
            fetch_library(file, hash, &dir, &self.stop).await?;
            (
                program(&self.env_dir(), "python"),
                vec!["gigaedge".to_string(), "--library".into(), dir.to_string_lossy().into_owned()],
            )
        };
        self.stage("Проверяю установку", 92);
        check.push("--check".into());
        let checked = crate::utils::process::quiet(&python)
            .arg(&worker)
            .args(&check)
            .env("PYTHONPYCACHEPREFIX", self.options.dir.join("pycache"))
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| crate::tr!(services::check_did_not, error = error))?;
        if !checked.status.success() {
            return Err(crate::tr!(
                services::voice_libraries_did,
                why = String::from_utf8_lossy(&checked.stderr).lines().last().unwrap_or("")
            ));
        }
        std::fs::write(dir.join(PART_READY), crate::utils::time::now_iso()).map_err(|error| error.to_string())?;
        // The same part of other pins: nothing serves it any more.
        let prefix = format!("{}-", part.name());
        for entry in std::fs::read_dir(&self.options.dir).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) && entry.path() != dir {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        Ok(())
    }

    async fn install_base(&self, kit: Kit) -> Result<(), String> {
        let uv = find_uv().await.ok_or_else(|| crate::tr!(services::could_not_find_uv))?;
        let dir = &self.options.dir;
        std::fs::create_dir_all(self.logs()).map_err(|error| format!("{}: {error}", dir.display()))?;
        let free = crate::voice_lab::platform::free_disk_bytes(dir) / 1_000_000;
        let need = Self::sizes_of(kit).1 + 500;
        if free > 0 && free < need {
            return Err(crate::tr!(services::free_mb_of, free = free, need = need));
        }
        let requirements = self.options.server_dir.join("requirements.txt");
        let piper_requirements = self.options.server_dir.join("requirements-piper.txt");
        let pins =
            std::fs::read_to_string(&requirements).map_err(|error| format!("{}: {error}", requirements.display()))?;
        let hash = self.requirements_hash_of(kit);
        let tag = &hash[..8];
        // A kit that lost only Piper gets Piper: the environment of these very requirements stays, whole. Any other
        // install builds both anew, as a person's «Установить» always did.
        let kept_env = self.lost_part() == Some(kit) && self.env_whole();
        let env_name = match self.ready().and_then(|ready| ready["env"].as_str().map(str::to_string)) {
            Some(env) if kept_env => env,
            _ => format!("env-{tag}"),
        };
        let mark = app_mark(dir);
        let piper_name = format!("piper-{tag}-{mark}");
        let (env_new, piper_new) = (dir.join(&env_name), self.options.piper_root.join(&piper_name));
        // A try that stopped halfway leaves its folders: from the start. Both are this app's own: the environment
        // lives in its data folder, and Piper's folder carries its mark.
        let _ = std::fs::remove_dir_all(&piper_new);
        if !kept_env {
            let _ = std::fs::remove_dir_all(&env_new);
        }
        let run = |args: Vec<String>, label: &'static str, percent: u32| {
            let uv = uv.clone();
            async move {
                self.stage(label, percent);
                self.uv(&uv, &args).await
            }
        };
        let path = |p: &Path| p.to_string_lossy().into_owned();
        let python = path(&program(&env_new, "python"));
        match kit {
            _ if kept_env => {}
            Kit::Full => {
                run(vec!["venv".into(), "--python".into(), PYTHON.into(), path(&env_new)], "Ставлю Python", 5).await?;
                if let (Some(index), Some(torch)) = (torch_index(), torch_pin(&pins)) {
                    run(
                        vec![
                            "pip".into(),
                            "install".into(),
                            "-p".into(),
                            python.clone(),
                            torch,
                            "--index-url".into(),
                            index.into(),
                        ],
                        "Ставлю PyTorch",
                        15,
                    )
                    .await?;
                }
                run(
                    vec!["pip".into(), "install".into(), "-p".into(), python.clone(), "-r".into(), path(&requirements)],
                    "Ставлю библиотеки голоса",
                    45,
                )
                .await?;
            }
            _ => {
                run(vec!["venv".into(), "--python".into(), PYTHON.into(), path(&env_new)], "Ставлю Python", 5).await?;
                let numpy = numpy_pin(&pins).unwrap_or_else(|| "numpy".into());
                run(
                    vec!["pip".into(), "install".into(), "-p".into(), python.clone(), numpy],
                    "Ставлю библиотеки голоса",
                    30,
                )
                .await?;
            }
        }
        run(vec!["venv".into(), "--python".into(), PYTHON.into(), path(&piper_new)], "Ставлю Piper", 75).await?;
        let piper_python = path(&program(&piper_new, "python"));
        run(
            vec!["pip".into(), "install".into(), "-p".into(), piper_python, "-r".into(), path(&piper_requirements)],
            "Ставлю Piper",
            80,
        )
        .await?;
        self.stage("Проверяю установку", 92);
        let probe = match kit {
            Kit::Full => "import torch, numpy, scipy; print(torch.__version__)",
            _ => "import numpy; print('')",
        };
        let check = crate::utils::process::quiet(&python)
            .args(["-c", probe])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| crate::tr!(services::check_did_not, error = error))?;
        if !check.status.success() {
            return Err(crate::tr!(
                services::voice_libraries_did,
                why = String::from_utf8_lossy(&check.stderr).lines().last().unwrap_or("")
            ));
        }
        let torch = String::from_utf8_lossy(&check.stdout).trim().to_string();
        // Piper itself runs: its package loads in its own Python (the kit counts as here only then).
        let piper_check = crate::utils::process::quiet(program(&piper_new, "python"))
            .args(["-c", "import piper"])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| crate::tr!(services::check_did_not, error = error))?;
        if !piper_check.status.success() {
            return Err(crate::tr!(
                services::voice_libraries_did,
                why = String::from_utf8_lossy(&piper_check.stderr).lines().last().unwrap_or("")
            ));
        }
        // The Piper this app served before: the only one of the shared root that is ours to take away.
        let piper_before = std::fs::read_to_string(dir.join("ready.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|ready| ready["piper"].as_str().map(str::to_string));
        let ready = serde_json::json!({
            "requirements": hash,
            "kit": kit.name(),
            "env": env_name,
            "piper": piper_name,
            "piperPath": piper_new.to_string_lossy(),
            "torch": (!torch.is_empty()).then_some(torch),
            "installedAt": crate::utils::time::now_iso(),
        });
        std::fs::write(dir.join("ready.json"), serde_json::to_string_pretty(&ready).unwrap_or_default())
            .map_err(|error| error.to_string())?;
        // The wheels are in the environments now: the download cache only takes the disk. Older environments go —
        // one a running server still holds stays until the next install (Windows does not let it go).
        let _ = std::fs::remove_dir_all(dir.join("cache"));
        // The Piper root is short and shared by every DuoWave on this computer (a trial app beside the installed one):
        // another app's Piper there is not ours, only the one this app served before goes, and only when it carries
        // this app's mark (the owner's checks of 19.12 and 20.12: an install of one app took the other's Piper away,
        // and its voice fell silent). A folder of the time before the marks may be another app's: it stays.
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let old = (name.starts_with("env-") && name != env_name)
                    || (name.starts_with("piper-") && name != piper_name);
                if old {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
        let ours = |name: &str| name.starts_with("piper-") && name.ends_with(&format!("-{mark}"));
        if let Some(before) = piper_before.filter(|before| before != &piper_name && ours(before)) {
            let _ = std::fs::remove_dir_all(self.options.piper_root.join(before));
        }
        Ok(())
    }

    /// One uv command with its Python and cache inside DATA_DIR/speech/tts; its output into the install log.
    async fn uv(&self, uv: &str, args: &[String]) -> Result<(), String> {
        let dir = &self.options.dir;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.logs().join("install.log"))
            .map_err(|error| error.to_string())?;
        let err = log.try_clone().map_err(|error| error.to_string())?;
        let mut command = crate::utils::process::quiet(uv);
        command
            .args(args)
            .env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
            .env("UV_CACHE_DIR", dir.join("cache"))
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(err))
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| crate::tr!(services::uv_did_not, error = error))?;
        let status = tokio::select! {
            status = child.wait() => status.map_err(|error| error.to_string())?,
            _ = self.stop.cancelled() => {
                let _ = child.kill().await;
                return Err(crate::tr!(services::stopped_2));
            }
        };
        if status.success() {
            return Ok(());
        }
        let text = std::fs::read_to_string(self.logs().join("install.log")).unwrap_or_default();
        let last = text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("");
        Err(format!(
            "uv {}: {}",
            args.first().map(String::as_str).unwrap_or(""),
            last.chars().take(200).collect::<String>()
        ))
    }
}

/// The app's own uv (DUOWAVE_UV), else uv on PATH. «Управление экраном» builds its environments with the same one
/// (touch/install.rs).
pub(crate) async fn find_uv() -> Option<String> {
    if let Some(bundled) = std::env::var_os(BUNDLED_UV_ENV).map(PathBuf::from).filter(|path| path.is_file()) {
        return Some(bundled.to_string_lossy().into_owned());
    }
    let answered = crate::utils::process::quiet("uv")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|status| status.success());
    answered.then(|| "uv".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tts(dir: &Path) -> Arc<ManagedTts> {
        tts_at(dir, 18091)
    }

    fn tts_at(dir: &Path, port: u16) -> Arc<ManagedTts> {
        let server = dir.join("tts-server");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(server.join("requirements.txt"), "numpy==2.5.4\ntorch==2.15.0\nscipy==1.18.1\n").unwrap();
        std::fs::write(server.join("requirements-piper.txt"), "piper-tts==1.8.0\n").unwrap();
        ManagedTts::new(
            ManagedTtsOptions {
                dir: dir.join("speech").join("tts"),
                server_dir: server,
                models_dir: dir.join("voices"),
                piper_root: dir.join("piper"),
                port,
            },
            EventBus::new(),
        )
    }

    /// The light kit is here, and its server is a program that only runs.
    #[cfg(unix)]
    fn runs(dir: &Path, tts: &ManagedTts) {
        use std::os::unix::fs::PermissionsExt;
        let speech = dir.join("speech").join("tts");
        let piper = dir.join("piper").join("piper-00aa11bb-123456");
        parts(&speech, "env-00aa11bb", &piper);
        let ready = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Piper), "kit": "piper", "env": "env-00aa11bb", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), ready.to_string()).unwrap();
        let python = program(&tts.env_dir(), "python");
        std::fs::write(&python, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_torch_pin_is_read_from_the_requirements() {
        assert_eq!(torch_pin("# x\nnumpy==2.5.4\ntorch==2.15.0\n").as_deref(), Some("torch==2.15.0"));
        assert_eq!(torch_pin("numpy==2.5.4\n"), None);
    }

    /// A kit's parts as an install leaves them: the server's Python, and Piper with its own.
    fn parts(speech: &Path, env: &str, piper: &Path) {
        for file in [program(&speech.join(env), "python"), program(piper, "piper"), program(piper, "python")] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
    }

    #[test]
    fn installed_means_ready_json_for_these_very_requirements() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        assert!(!tts.installed());
        assert_eq!(tts.status().phase, TtsPhase::Missing);
        let speech = dir.path().join("speech").join("tts");
        let piper = dir.path().join("piper").join("piper-1a2b3c4d");
        parts(&speech, "env-1a2b3c4d", &piper);
        let ready = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Full), "env": "env-1a2b3c4d", "piper": "piper-1a2b3c4d", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), ready.to_string()).unwrap();
        assert!(tts.installed());
        assert_eq!(tts.status().phase, TtsPhase::Idle);
        // The app's new pins: installed anew.
        std::fs::write(dir.path().join("tts-server").join("requirements.txt"), "torch==2.16.0\n").unwrap();
        assert!(!tts.installed());
    }

    #[test]
    fn the_light_kit_serves_piper_and_not_silero_and_everything_serves_both() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        let speech = dir.path().join("speech").join("tts");
        let piper = dir.path().join("piper").join("piper-00aa11bb");
        parts(&speech, "env-00aa11bb", &piper);
        let light = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Piper), "kit": "piper", "env": "env-00aa11bb", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), light.to_string()).unwrap();
        assert!(tts.installed());
        assert!(tts.installed_for(Kit::Piper));
        assert!(!tts.installed_for(Kit::Full), "a Silero voice needs PyTorch: everything is installed then");
        let full = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Full), "kit": "full", "env": "env-00aa11bb", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), full.to_string()).unwrap();
        assert!(tts.installed_for(Kit::Piper) && tts.installed_for(Kit::Full));
        assert_eq!(Kit::for_engine("piper"), Kit::Piper);
        assert_eq!(Kit::for_engine("silero"), Kit::Full);
        // Pokka is a part beside either kit: here when its own folder is whole, and only itself is downloaded then.
        assert_eq!(Kit::for_engine("pokka"), Kit::Pokka);
        assert!(!tts.installed_for(Kit::Pokka));
        assert_eq!(tts.sizes_now(Kit::Pokka), ManagedTts::sizes_of(Kit::Pokka));
        let part = tts.part_dir(Kit::Pokka);
        let python = program(&part, "python");
        std::fs::create_dir_all(python.parent().unwrap()).unwrap();
        std::fs::write(&python, "").unwrap();
        assert!(!tts.installed_for(Kit::Pokka), "an install cut short has no mark");
        std::fs::write(part.join(PART_READY), "").unwrap();
        assert!(tts.installed_for(Kit::Pokka) && !tts.installed_for(Kit::GigaEdge));
        assert_eq!(tts.part(Kit::Pokka), Some(python));
        assert_eq!(Kit::for_engine("supertonic"), Kit::Supertonic);
        assert!(!tts.installed_for(Kit::Supertonic), "each part has a folder and pins of its own");
        let server = &tts.options.server_dir;
        std::fs::create_dir_all(server).unwrap();
        std::fs::write(server.join("requirements-supertonic.txt"), "supertonic==1.3.1\n").unwrap();
        assert_ne!(tts.requirements_hash_of(Kit::Supertonic), tts.requirements_hash_of(Kit::Pokka));
        assert!(ManagedTts::sizes_of(Kit::Piper).1 < ManagedTts::sizes_of(Kit::Full).1);
        assert_eq!(numpy_pin("numpy==2.5.4\ntorch==2.15.0\n").as_deref(), Some("numpy==2.5.4"));
    }

    #[test]
    fn an_archive_of_another_hash_is_not_unpacked() {
        let dir = tempfile::tempdir().unwrap();
        let mut zipped = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zipped.start_file("libs/audiocpp.dll", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zipped, b"library").unwrap();
        let packed = zipped.finish().unwrap().into_inner();
        let hash: String = Sha256::digest(&packed).iter().map(|byte| format!("{byte:02x}")).collect();
        let to = dir.path().join("gigaedge-00aa11bb");
        assert!(unpack_library(&packed, &"0".repeat(64), true, &to).unwrap_err().contains("not the pinned one"));
        assert!(!to.exists());
        unpack_library(&packed, &hash, true, &to).unwrap();
        assert_eq!(std::fs::read(to.join("libs/audiocpp.dll")).unwrap(), b"library");
    }

    /// The voice kit (fix 10 of docs/plans/continuous-talk-b9-fixes.md): a kit whose Piper folder is gone — or whose
    /// Piper's Python is — is not here, and it is the lost part to put back; the environment of these requirements
    /// is whole and stays. Apps keep their Piper apart by their data folder's mark.
    #[test]
    fn a_kit_that_lost_its_piper_is_not_here_and_is_put_back() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        let speech = dir.path().join("speech").join("tts");
        let piper = dir.path().join("piper").join("piper-00aa11bb-123456");
        parts(&speech, "env-00aa11bb", &piper);
        let ready = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Piper), "kit": "piper", "env": "env-00aa11bb", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), ready.to_string()).unwrap();
        assert!(tts.installed());
        assert_eq!(tts.lost_part(), None);
        std::fs::remove_file(program(&piper, "python")).unwrap();
        assert!(!tts.installed(), "Piper's Python gone: Piper does not run");
        std::fs::remove_dir_all(&piper).unwrap();
        assert!(!tts.installed() && !tts.installed_for(Kit::Piper));
        assert_eq!(tts.lost_part(), Some(Kit::Piper));
        assert!(tts.env_whole(), "the environment stays");
        // Other pins since: nothing of this app's to put back, a new install.
        std::fs::write(dir.path().join("tts-server").join("requirements-piper.txt"), "piper-tts==1.9.0\n").unwrap();
        assert_eq!(tts.lost_part(), None);
        let (one, two) = (app_mark(&dir.path().join("a")), app_mark(&dir.path().join("b")));
        assert_eq!(one.len(), 6);
        assert_ne!(one, two, "each app its own Piper");
        assert_eq!(app_mark(&dir.path().join("a")), one);
    }

    /// 28.12: the app started again forgot what its last install was, and a voice chosen then installed everything over
    /// the light kit, 16 s of silence and a gigabyte.
    #[tokio::test]
    async fn a_restart_installs_nothing_that_is_here_and_leaves_a_starting_server() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        assert_eq!(tts.kit_to_repeat(None), Some(Kit::Full), "nothing here and nothing asked: everything");
        let speech = dir.path().join("speech").join("tts");
        let piper = dir.path().join("piper").join("piper-00aa11bb");
        parts(&speech, "env-00aa11bb", &piper);
        let ready = serde_json::json!({ "requirements": tts.requirements_hash_of(Kit::Piper), "kit": "piper", "env": "env-00aa11bb", "piperPath": piper });
        std::fs::write(speech.join("ready.json"), ready.to_string()).unwrap();
        assert_eq!(tts.kit_to_repeat(None), None, "the light kit is here: it is enough");
        assert_eq!(tts.kit_to_repeat(Some(Kit::Full)), Some(Kit::Full), "an install that failed is repeated");
        {
            let mut state = tts.lock();
            (state.wanted, state.starting) = (true, true);
        }
        tts.restart().await;
        assert!(tts.lock().starting && !tts.lock().installing);
        std::fs::remove_dir_all(&piper).unwrap();
        assert_eq!(tts.kit_to_repeat(None), Some(Kit::Piper), "what was lost is put back, no more");
    }

    #[tokio::test]
    async fn a_phrase_waits_for_a_server_on_its_way_and_for_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        let most = Duration::from_secs(5);
        let took = |began: Instant| began.elapsed();
        let began = Instant::now();
        tts.clone().coming(most).await;
        assert!(took(began) < Duration::from_millis(150), "nothing is wanted");
        {
            let mut state = tts.lock();
            (state.wanted, state.installing) = (true, true);
        }
        let waits = tokio::spawn(tts.clone().coming(most));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!waits.is_finished());
        tts.lock().running = true;
        tokio::time::timeout(Duration::from_secs(1), waits).await.unwrap().unwrap();
        {
            let mut state = tts.lock();
            (state.running, state.paused) = (false, true);
        }
        let began = Instant::now();
        tts.clone().coming(most).await;
        assert!(took(began) < Duration::from_millis(150), "it failed for good");
    }

    #[tokio::test]
    async fn not_wanted_nothing_runs_and_wanted_without_an_install_nothing_starts() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        tts.settle().await;
        assert!(tts.child.lock().await.is_none());
        tts.want(true);
        tts.settle().await;
        assert!(tts.child.lock().await.is_none());
        assert_eq!(tts.status().phase, TtsPhase::Missing);
    }

    /// Lent, the server is up though a cloned voice is chosen, and goes when the time is over.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_lent_server_runs_for_its_time_and_then_goes() {
        let dir = tempfile::tempdir().unwrap();
        let tts = tts(dir.path());
        runs(dir.path(), &tts);

        tts.lend(Duration::from_millis(400));
        tts.settle().await;
        assert!(tts.child.lock().await.is_some(), "up for whoever stands in");
        tokio::time::sleep(Duration::from_millis(500)).await;
        tts.settle().await;
        assert!(tts.child.lock().await.is_none(), "its time is over");
        // Stopped by us while it was starting: no failure to show.
        tokio::time::sleep(Duration::from_millis(700)).await;
        let state = tts.lock();
        assert!(state.failures.is_empty() && state.error.is_none() && !state.starting, "{:?}", state.error);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_server_that_came_up_or_went_is_told_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        // Its answer to /health, for the program that only runs.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tts = tts_at(dir.path(), listener.local_addr().unwrap().port());
        let health = axum::Router::new().route("/health", axum::routing::get(|| async { "ok" }));
        tokio::spawn(async move { axum::serve(listener, health).await });
        runs(dir.path(), &tts);
        let turns = Arc::new(AtomicUsize::new(0));
        let told = turns.clone();
        tts.on_turn(move || {
            told.fetch_add(1, Ordering::SeqCst);
        });

        tts.settle().await;
        assert_eq!(turns.load(Ordering::SeqCst), 0, "nothing ran, nothing went");
        tts.want(true);
        tts.settle().await;
        let up = async {
            while tts.status().phase != TtsPhase::Ready || turns.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), up).await.expect("it is up, and that is told");
        assert_eq!(turns.load(Ordering::SeqCst), 1);
        tts.want(false);
        tts.settle().await;
        assert_eq!(turns.load(Ordering::SeqCst), 2, "another voice speaks: it went");
        tts.settle().await;
        assert_eq!(turns.load(Ordering::SeqCst), 2, "once");
    }
}
