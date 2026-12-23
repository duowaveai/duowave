//! The keeper of a model's server (docs/plans/touch.md, «Сервер»), as the own voice's (speech/tts/managed.rs): the
//! server runs on this computer only while «Управление экраном» needs it. A work wakes it; quiet minutes put it to sleep
//! (`TouchSettings::sleep_minutes`, 30 unless chosen, or never), since it holds about 2.5 GB of a Mac's memory, or a
//! good part of a card's. Three falls in five minutes stop the tries until «Повторить».
//!
//! Which server and on what it runs is the model's description's (catalog.rs, `Model::serve`): for Dexter-1
//! `dexter-server serve`, Dexter's own. It has no flag to end with its parent, so a small launcher runs it: a thread
//! watches the launcher's input and ends the process with it. DuoWave keeps that input open while it runs: a DuoWave that
//! falls, or quits, takes the server with it.
//!
//! The model is read from its own folder (`HF_HUB_CACHE`, `HF_HUB_OFFLINE=1`): the server never goes online. Ready means
//! its WebSocket answers Dexter's own probe, the way its client checks a server: an unserved protocol version is refused
//! with the close code 4400.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use super::catalog::Model;
use super::machine::Device;
use super::trial::{Failed, Trial};
use super::{install, model};

/// The server's route.
const ROUTE: &str = "/ws";
/// `{"protocol_version": 0}` in MessagePack: a version no Dexter-1 server serves, so it answers with its close code.
const PROBE: [u8; 19] =
    [0x81, 0xb0, b'p', b'r', b'o', b't', b'o', b'c', b'o', b'l', b'_', b'v', b'e', b'r', b's', b'i', b'o', b'n', 0x00];
/// Dexter's close codes (vla_protocol/config.py): refused as a Dexter-1 server refuses, busy, the key refused.
const CLOSE_REFUSED: u16 = 4400;
const CLOSE_POLICY: u16 = 1008;
const CLOSE_KEY_REFUSED: u16 = 4401;
/// The model loads from disk into memory: a few seconds warm, longer the first time.
const START_WITHIN: Duration = Duration::from_secs(240);
const PROBE_EVERY: Duration = Duration::from_millis(500);
const ROUND_TRIP: Duration = Duration::from_secs(5);
/// After its input closes, the server ends within this, or it is killed.
const END_WAIT: Duration = Duration::from_secs(3);
/// Three falls in this window stop the tries.
const FALLS_WINDOW: Duration = Duration::from_secs(5 * 60);
const FALLS_MAX: usize = 3;
/// A log above this starts over (the old one kept as `.1`).
const LOG_MAX: u64 = 5 * 1024 * 1024;

/// What the probe heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// A Dexter-1 server answers.
    Ready,
    /// It answers and serves someone else.
    Busy,
    /// It answers and wants a key.
    KeyRefused,
    /// Nothing, or not a Dexter-1 server.
    Nothing,
}

/// The server's phase, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Asleep,
    Starting,
    Running,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub phase: Phase,
    pub error: Option<String>,
    /// Three falls in five minutes: no more tries until «Повторить».
    pub paused: bool,
}

/// Why the server is not up for the work that waited on it. The work says it in the person's language
/// (`ScreenWords`); the page shows the server's own words (`ServerView::error`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Down {
    /// It fell three times in five minutes: no more tries until «Повторить».
    Paused,
    /// The model is not downloaded.
    NotInstalled,
    /// It did not start: its own words — the error, or its exit and its log's last line.
    Failed(String),
    /// It did not answer while it started: the seconds it was given.
    Slow(u64),
    /// The work or the gateway stopped while it waited.
    Stopped,
}

struct Running {
    child: tokio::process::Child,
    /// Held open while the server should run: its end ends the server.
    input: Option<tokio::process::ChildStdin>,
    port: u16,
}

/// What the keeper keeps: a model on a device.
pub type Kept = (&'static Model, Device);

pub struct Server {
    dir: PathBuf,
    /// Where `touch.server` goes (rule 4): None in tests.
    db: Option<Arc<crate::storage::Db>>,
    running: tokio::sync::Mutex<Option<Running>>,
    /// Who the server was started for last, for the event log.
    kept: Mutex<Option<Kept>>,
    shown: Mutex<ServerView>,
    falls: Mutex<VecDeque<Instant>>,
    used: Mutex<Instant>,
    stop: CancellationToken,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Server {
    pub fn new(dir: PathBuf, db: Option<Arc<crate::storage::Db>>) -> Server {
        Server {
            dir,
            db,
            running: tokio::sync::Mutex::new(None),
            kept: Mutex::new(None),
            shown: Mutex::new(ServerView { phase: Phase::Asleep, error: None, paused: false }),
            falls: Mutex::new(VecDeque::new()),
            used: Mutex::new(Instant::now()),
            stop: CancellationToken::new(),
        }
    }

    pub fn view(&self) -> ServerView {
        locked(&self.shown).clone()
    }

    /// `touch.server` in the course: the server started, fell or went to sleep.
    fn note(&self, phase: &str, ms: Option<u64>, why: Option<&str>, paused: bool) {
        self.write(serde_json::json!({"phase": phase, "ms": ms, "why": why, "paused": paused}));
    }

    /// The same event for the trial answer of an install (trial.rs).
    pub fn note_trial(&self, kept: Kept, answered: &Result<Trial, Failed>) {
        *locked(&self.kept) = Some(kept);
        self.write(match answered {
            Ok(trial) => serde_json::json!({
                "phase": "tried", "ms": trial.ms, "memory_mb": trial.memory_mb, "card": trial.card,
            }),
            Err(Failed::Stopped) => return,
            Err(failed) => serde_json::json!({"phase": "tried", "why": failed.why()}),
        });
    }

    fn write(&self, mut data: serde_json::Value) {
        use crate::course::{self, kinds, Event, How};
        let Some(db) = &self.db else { return };
        if let Some((model, device)) = *locked(&self.kept) {
            data["model"] = model.id.into();
            data["on"] = device.kind().into();
        }
        db.course().write(Event::new(course::NONE, kinds::TOUCH_SERVER, course::DUOWAVE, How::Seen).data(data));
    }

    fn show(&self, phase: Phase, error: Option<String>) {
        let mut shown = locked(&self.shown);
        shown.phase = phase;
        shown.error = error;
    }

    /// The server is in use now: the quiet starts over.
    pub fn used(&self) {
        *locked(&self.used) = Instant::now();
    }

    /// How long nobody used it.
    pub fn quiet_for(&self) -> Duration {
        locked(&self.used).elapsed()
    }

    /// «Повторить»: the falls are forgotten, the next work starts it again.
    pub fn retry(&self) {
        locked(&self.falls).clear();
        let mut shown = locked(&self.shown);
        shown.paused = false;
        shown.error = None;
        if shown.phase == Phase::Failed {
            shown.phase = Phase::Asleep;
        }
    }

    /// The address of the running server of a model: started now when it sleeps, waited for while it loads. Why not: a
    /// fall is shown on the page in its own words too.
    pub async fn ensure(&self, kept: Kept, cancel: &CancellationToken) -> Result<String, Down> {
        self.used();
        let mut running = self.running.lock().await;
        *locked(&self.kept) = Some(kept);
        if let Some(server) = running.as_mut() {
            let alive = server.child.try_wait().map(|status| status.is_none()).unwrap_or(false);
            if alive && probe(server.port).await == Probe::Ready {
                return Ok(address(server.port));
            }
            if let Some(server) = running.take() {
                end(server).await;
            }
            self.fell(crate::tr!(touch::model_server, model = kept.0.name));
        }
        if locked(&self.shown).paused {
            return Err(Down::Paused);
        }
        if !install::installed_model(&self.dir, kept.0) {
            return Err(Down::NotInstalled);
        }
        self.show(Phase::Starting, None);
        let mut server = match self.spawn(kept) {
            Ok(server) => server,
            Err(why) => {
                self.fell(crate::tr!(touch::model_server_did, model = kept.0.name, error = why));
                return Err(Down::Failed(why));
            }
        };
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = server.child.try_wait() {
                let line = last_line(&self.log());
                let name = kept.0.name;
                self.fell(crate::tr!(touch::model_server_stopped, model = name, status = status, line = line));
                return Err(Down::Failed(format!("{status}: {line}")));
            }
            if probe(server.port).await == Probe::Ready {
                let port = server.port;
                *running = Some(server);
                self.show(Phase::Running, None);
                self.used();
                self.note("running", Some(started.elapsed().as_millis() as u64), None, false);
                return Ok(address(port));
            }
            if started.elapsed() > START_WITHIN {
                end(server).await;
                let (name, seconds) = (kept.0.name, START_WITHIN.as_secs());
                self.fell(crate::tr!(touch::model_server_did_not, model = name, seconds = seconds));
                return Err(Down::Slow(START_WITHIN.as_secs()));
            }
            tokio::select! {
                _ = tokio::time::sleep(PROBE_EVERY) => {}
                _ = cancel.cancelled() => {
                    end(server).await;
                    self.show(Phase::Asleep, None);
                    return Err(Down::Stopped);
                }
                _ = self.stop.cancelled() => {
                    end(server).await;
                    return Err(Down::Stopped);
                }
            }
        }
    }

    /// Puts the server to sleep: it ends, and its memory goes back to the computer.
    pub async fn sleep(&self) {
        let server = self.running.lock().await.take();
        if let Some(server) = server {
            end(server).await;
            self.note("asleep", None, None, false);
        }
        if locked(&self.shown).phase != Phase::Failed {
            self.show(Phase::Asleep, None);
        }
    }

    /// The gateway stops: the server with it.
    pub async fn shutdown(&self) {
        self.stop.cancel();
        self.sleep().await;
    }

    fn log(&self) -> PathBuf {
        install::logs(&self.dir).join("server.log")
    }

    /// A fall: counted, and the third in five minutes pauses the tries.
    fn fell(&self, why: String) {
        let mut falls = locked(&self.falls);
        falls.push_back(Instant::now());
        while falls.front().is_some_and(|at| at.elapsed() > FALLS_WINDOW) {
            falls.pop_front();
        }
        let paused = falls.len() >= FALLS_MAX;
        drop(falls);
        tracing::warn!(target: "touch", "the Dexter server fell: {why}");
        self.note("failed", None, Some(&why), paused);
        let mut shown = locked(&self.shown);
        shown.phase = Phase::Failed;
        shown.error = Some(why);
        shown.paused = paused;
    }

    fn spawn(&self, (model, device): Kept) -> Result<Running, String> {
        let port = free_port().map_err(|error| error.to_string())?;
        let logs = install::logs(&self.dir);
        std::fs::create_dir_all(&logs).map_err(|error| error.to_string())?;
        let log_path = self.log();
        if std::fs::metadata(&log_path).is_ok_and(|meta| meta.len() > LOG_MAX) {
            let _ = std::fs::rename(&log_path, logs.join("server.log.1"));
        }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| e.to_string())?;
        let err = log.try_clone().map_err(|error| error.to_string())?;
        let python = install::python_of(&install::server_env(&self.dir, model));
        let mut command = crate::utils::process::quiet(&python);
        command
            .args((model.serve)(port, device))
            .env_clear()
            .envs(env_of(&self.dir, model, device))
            .current_dir(&self.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(err))
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let input = child.stdin.take();
        tracing::info!(target: "touch", "the Dexter server starts on port {port}");
        Ok(Running { child, input, port })
    }
}

/// The address the MCP is given.
pub fn address(port: u16) -> String {
    format!("ws://127.0.0.1:{port}{ROUTE}")
}

/// What the system itself must give a program so that it runs, and nothing of the gateway's own variables.
#[cfg(unix)]
const OF_THE_SYSTEM: &[&str] = &["HOME", "USER", "LOGNAME", "TMPDIR", "LANG"];
#[cfg(windows)]
const OF_THE_SYSTEM: &[&str] = &[
    "APPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "USERNAME",
    "USERPROFILE",
    "WINDIR",
];

/// Where a program finds the system's own programs.
fn system_path() -> String {
    if cfg!(windows) {
        let root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| r"C:\Windows".into());
        format!(r"{root}\System32;{root};{root}\System32\Wbem")
    } else if cfg!(target_os = "linux") {
        // A C compiler, when there is one, is looked for here (catalog.rs, `dexter_server_without`).
        "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".into()
    } else {
        "/usr/bin:/bin:/usr/sbin:/sbin".into()
    }
}

/// What a model's programs are given, the server and the trial answer alike: the model's folder, the card they run on,
/// and nothing of the gateway's own variables.
pub fn env_of(dir: &Path, model: &Model, device: Device) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = OF_THE_SYSTEM
        .iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| (name.to_string(), value)))
        .collect();
    let mut set = |name: &str, value: String| env.push((name.to_string(), value));
    let home = install::home_of(dir, model);
    set("PATH", system_path());
    set("HF_HUB_CACHE", model::hub_dir(&home).display().to_string());
    set("HF_HUB_OFFLINE", "1".into());
    set("HF_HUB_DISABLE_TELEMETRY", "1".into());
    set("TRANSFORMERS_OFFLINE", "1".into());
    set("PYTHONUNBUFFERED", "1".into());
    set("PYTHONUTF8", "1".into());
    set("PYTHONPYCACHEPREFIX", dir.join("pycache").display().to_string());
    if let Device::Cuda(index) = device {
        // The card is counted as nvidia-smi counts it, and no other is seen: for the program it is the first.
        set("CUDA_DEVICE_ORDER", "PCI_BUS_ID".into());
        set("CUDA_VISIBLE_DEVICES", index.to_string());
        // The programs a card builds for itself, and the hard links the server makes to the model as it loads: beside
        // the model, not in the person's folders, and on its disk (else 4.4 GB are copied at every start).
        set("TRITON_CACHE_DIR", home.join("kernels").display().to_string());
        let temporary = home.join("tmp");
        if std::fs::create_dir_all(&temporary).is_ok() {
            for name in ["TMPDIR", "TEMP", "TMP"] {
                set(name, temporary.display().to_string());
            }
        }
    }
    env
}

/// The server ends: its input closes, and what is left of its group is killed after a moment.
async fn end(mut server: Running) {
    drop(server.input.take());
    let ended = tokio::time::timeout(END_WAIT, server.child.wait()).await.is_ok();
    #[cfg(unix)]
    if let Some(group) = server.child.id().and_then(|pid| i32::try_from(pid).ok()) {
        // SAFETY: killpg has no memory effects; a group that is gone answers ESRCH, which is fine here.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
    if !ended {
        kill(&mut server.child).await;
    }
    let _ = server.child.wait().await;
    tracing::info!(target: "touch", "the Dexter server ended");
}

/// Ends a program at once, on Windows with everything it started: an environment's Python there is a small program that
/// starts the real one, and killed alone it could leave it running.
pub(super) async fn kill(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        crate::utils::process::kill_tree(pid);
        let _ = tokio::time::timeout(END_WAIT, child.wait()).await;
    }
    let _ = child.start_kill();
    let _ = child.wait().await;
}

fn free_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

/// The last line of a log, for an error.
fn last_line(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("").chars().take(200).collect()
}

/// What a close code means.
pub fn read_close(code: u16) -> Probe {
    match code {
        CLOSE_REFUSED => Probe::Ready,
        CLOSE_POLICY => Probe::Busy,
        CLOSE_KEY_REFUSED => Probe::KeyRefused,
        _ => Probe::Nothing,
    }
}

/// Dexter's probe: connect, send a version no server serves, read the close code.
pub async fn probe(port: u16) -> Probe {
    use tokio_tungstenite::tungstenite::Message;
    let url = address(port);
    let Ok(Ok((mut socket, _))) = tokio::time::timeout(ROUND_TRIP, tokio_tungstenite::connect_async(url)).await else {
        return Probe::Nothing;
    };
    if socket.send(Message::Binary(PROBE.to_vec().into())).await.is_err() {
        return Probe::Nothing;
    }
    let deadline = tokio::time::Instant::now() + ROUND_TRIP;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Ok(Some(Ok(Message::Close(Some(frame))))) => return read_close(u16::from(frame.code)),
            Ok(Some(Ok(_))) => continue,
            _ => return Probe::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::catalog::DEXTER_1;
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
    use tokio_tungstenite::tungstenite::protocol::CloseFrame;
    use tokio_tungstenite::tungstenite::Message;

    #[test]
    fn the_probe_is_msgpack_of_protocol_version_zero() {
        assert_eq!(PROBE[0], 0x81, "a map of one");
        assert_eq!(PROBE[1], 0xa0 | 16, "a string of 16 bytes");
        assert_eq!(&PROBE[2..18], b"protocol_version");
        assert_eq!(PROBE[18], 0, "a positive fixint 0");
    }

    #[test]
    fn dexters_close_codes_read_as_its_client_reads_them() {
        assert_eq!(read_close(4400), Probe::Ready);
        assert_eq!(read_close(1008), Probe::Busy);
        assert_eq!(read_close(4401), Probe::KeyRefused);
        assert_eq!(read_close(1000), Probe::Nothing);
    }

    #[test]
    fn a_models_programs_get_its_folder_and_nothing_of_the_gateways() {
        let dir = tempfile::tempdir().unwrap();
        let env = |device: Device| env_of(dir.path(), &DEXTER_1, device);
        let get = |env: &[(String, String)], name: &str| {
            env.iter().rev().find(|(key, _)| key == name).map(|(_, value)| value.clone())
        };
        let mac = env(Device::Mlx);
        let home = dir.path().join("models").join("dexter-1");
        assert_eq!(get(&mac, "HF_HUB_CACHE"), Some(home.join("hub").display().to_string()));
        assert_eq!(get(&mac, "HF_HUB_OFFLINE").as_deref(), Some("1"));
        assert!(get(&mac, "OPENAI_API_KEY").is_none() && get(&mac, "CUDA_VISIBLE_DEVICES").is_none());
        // The second card of two: the program sees it alone, as its first.
        let card = env(Device::Cuda(1));
        assert_eq!(get(&card, "CUDA_VISIBLE_DEVICES").as_deref(), Some("1"));
        assert_eq!(get(&card, "CUDA_DEVICE_ORDER").as_deref(), Some("PCI_BUS_ID"));
        assert_eq!(get(&card, "TEMP"), Some(home.join("tmp").display().to_string()));
        assert!(home.join("tmp").is_dir());
    }

    /// Dexter's server in the launcher's eyes. On Windows the start of numpy waits for any read of the input to end: with
    /// it there (trial-app.yml), a launcher that reads never gets to «up».
    const DEXTERS_SERVER: &str = r#"
import sys
import time

def main():
    try:
        import numpy
    except ImportError:
        pass
    print("up", *sys.argv, flush=True)
    time.sleep(60)
"#;

    /// The launcher as the keeper starts it: the server's libraries load, and it ends with its input.
    #[tokio::test]
    async fn the_launcher_lets_the_server_load_and_ends_with_its_input() {
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        let dexter = tempfile::tempdir().unwrap();
        let package = dexter.path().join("dexter_server");
        std::fs::create_dir(&package).unwrap();
        std::fs::write(package.join("__init__.py"), "").unwrap();
        std::fs::write(package.join("server.py"), DEXTERS_SERVER).unwrap();
        let started = tokio::process::Command::new("python3")
            .args((DEXTER_1.serve)(8765, Device::Cuda(0)))
            .env("PYTHONPATH", dexter.path())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let mut child = match started {
            Ok(child) => child,
            Err(error) => return eprintln!("no python3 here, the launcher did not run: {error}"),
        };
        let input = child.stdin.take();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let up = tokio::time::timeout(Duration::from_secs(60), lines.next_line()).await.expect("it loads").unwrap();
        let args = "serve --host 127.0.0.1 --port 8765 --device cuda:0 --keep-running";
        assert_eq!(up, Some(format!("up dexter-server {args}")));
        assert!(child.try_wait().unwrap().is_none(), "it runs while its input is open");
        drop(input);
        let ended = tokio::time::timeout(Duration::from_secs(10), child.wait()).await.expect("it ends with its input");
        assert!(ended.unwrap().success());
    }

    /// A stand-in for a model's server: refuses every probe as Dexter's does, ends when its input closes.
    #[cfg(unix)]
    const STAND_IN: &str = r#"
import base64, hashlib, os, socket, sys, threading

threading.Thread(target=lambda: (sys.stdin.buffer.read(), os._exit(0)), daemon=True).start()
door = socket.create_server(("127.0.0.1", int(sys.argv[1])))
while True:
    line, _ = door.accept()
    rows = line.recv(4096).decode().split("\r\n")
    key = next((row.split(": ")[1] for row in rows if row.lower().startswith("sec-websocket-key")), "")
    proof = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
    said = ["HTTP/1.1 101 Switching Protocols", "Upgrade: websocket", "Connection: Upgrade"]
    said += ["Sec-WebSocket-Accept: " + base64.b64encode(proof).decode(), "", ""]
    line.sendall("\r\n".join(said).encode())
    line.recv(4096)
    line.sendall(b"\x88\x02" + (4400).to_bytes(2, "big"))
    line.close()
"#;

    /// The keeper with a model of the test's own: its server starts, answers, sleeps, and a fall is counted.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_models_server_wakes_for_a_work_and_sleeps_after_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let Some(python) = ["/usr/bin/python3", "/usr/local/bin/python3", "/opt/homebrew/bin/python3"]
            .into_iter()
            .find(|path| Path::new(path).exists())
        else {
            eprintln!("no python3 here, the stand-in server is not run");
            return;
        };
        let serve = |port: u16, _: Device| vec!["-c".to_string(), STAND_IN.into(), port.to_string()];
        let files = crate::touch::catalog::Weights { files: &[], ..DEXTER_1.weights };
        let model: &'static Model = Box::leak(Box::new(Model { serve, weights: files, ..DEXTER_1 }));
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(dir.path().to_path_buf(), None);
        let kept = (model, Device::Cuda(0));
        let cancel = CancellationToken::new();
        assert_eq!(server.ensure(kept, &cancel).await, Err(Down::NotInstalled));

        let env = install::server_env(dir.path(), model);
        let program = install::python_of(&env);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(env.join(install::WHOLE), "").unwrap();
        std::fs::write(&program, format!("#!/bin/sh\nexec {python} \"$@\"\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let named = model::main_ref(&install::home_of(dir.path(), model), &model.weights);
        std::fs::create_dir_all(named.parent().unwrap()).unwrap();
        std::fs::write(&named, model.weights.revision).unwrap();
        let record = serde_json::json!({
            "commit": model.server.sources.commit, "revision": model.weights.revision, "installedAt": 1,
        });
        std::fs::write(install::home_of(dir.path(), model).join("ready.json"), record.to_string()).unwrap();

        let place = server.ensure(kept, &cancel).await.unwrap();
        let port = server.running.lock().await.as_ref().unwrap().port;
        assert_eq!((server.view().phase, &place), (Phase::Running, &address(port)));
        assert_eq!(server.ensure(kept, &cancel).await, Ok(place), "the same server");
        server.sleep().await;
        assert_eq!((server.view().phase, probe(port).await), (Phase::Asleep, Probe::Nothing));

        server.ensure(kept, &cancel).await.unwrap();
        if let Some(running) = server.running.lock().await.as_mut() {
            kill(&mut running.child).await;
        }
        server.ensure(kept, &cancel).await.unwrap();
        assert_eq!(locked(&server.falls).len(), 1, "it fell by itself once");
        server.shutdown().await;
    }

    #[tokio::test]
    async fn a_server_that_refuses_with_4400_is_ready() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let hello = socket.next().await.unwrap().unwrap();
            assert_eq!(hello, Message::Binary(PROBE.to_vec().into()));
            let frame = CloseFrame { code: CloseCode::from(4400), reason: "refused".into() };
            let _ = socket.close(Some(frame)).await;
        });
        assert_eq!(probe(port).await, Probe::Ready);
        assert_eq!(probe(free_port().unwrap()).await, Probe::Nothing);
    }
}
