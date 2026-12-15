//! The Dexter server's keeper (docs/plans/touch.md, «Сервер»), as the own voice's (speech/tts/managed.rs): the
//! server runs on this Mac only while «Управление экраном» needs it. A work wakes it; ten quiet minutes put it to
//! sleep, since it holds about 4 GB of memory with the GPU's. Three falls in five minutes stop the tries until
//! «Повторить».
//!
//! The server (`dexter-server serve`, Dexter's own, from its environment) has no flag to end with its parent, so a
//! small launcher runs it: a thread reads the launcher's input to its end and ends the process then. DuoWave keeps
//! that input open while it runs: a DuoWave that falls, or quits, takes the server with it.
//!
//! The model is read from «Управление экраном»'s folder (`HF_HUB_CACHE`, `HF_HUB_OFFLINE=1`): the server never goes
//! online. Ready means its WebSocket answers Dexter's own probe, the way its client checks a server: an unserved
//! protocol version is refused with the close code 4400.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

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
/// Quiet this long, the server sleeps.
pub const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);
/// Three falls in this window stop the tries.
const FALLS_WINDOW: Duration = Duration::from_secs(5 * 60);
const FALLS_MAX: usize = 3;
/// A log above this starts over (the old one kept as `.1`).
const LOG_MAX: u64 = 5 * 1024 * 1024;

/// The launcher (launcher.py): ends the server when DuoWave's pipe closes, then runs Dexter's own command line.
const LAUNCHER: &str = include_str!("launcher.py");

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

pub struct Server {
    dir: PathBuf,
    /// Where `touch.server` goes (rule 4): None in tests.
    db: Option<Arc<crate::storage::Db>>,
    running: tokio::sync::Mutex<Option<Running>>,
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
        use crate::course::{self, kinds, Event, How};
        let Some(db) = &self.db else { return };
        let data = serde_json::json!({"phase": phase, "ms": ms, "why": why, "paused": paused});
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

    /// The address of a running server: started now when it sleeps, waited for while it loads. Why not: a fall is
    /// shown on the page in its own words too.
    pub async fn ensure(&self, cancel: &CancellationToken) -> Result<String, Down> {
        self.used();
        let mut running = self.running.lock().await;
        if let Some(server) = running.as_mut() {
            let alive = server.child.try_wait().map(|status| status.is_none()).unwrap_or(false);
            if alive && probe(server.port).await == Probe::Ready {
                return Ok(address(server.port));
            }
            if let Some(server) = running.take() {
                end(server).await;
            }
            self.fell(crate::tr!("Сервер Dexter-1 перестал отвечать."));
        }
        if locked(&self.shown).paused {
            return Err(Down::Paused);
        }
        if !install::installed(&self.dir) {
            return Err(Down::NotInstalled);
        }
        self.show(Phase::Starting, None);
        let mut server = match self.spawn() {
            Ok(server) => server,
            Err(why) => {
                self.fell(crate::tr!("Сервер Dexter-1 не запустился: {error}", error = why));
                return Err(Down::Failed(why));
            }
        };
        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = server.child.try_wait() {
                let line = last_line(&self.log());
                self.fell(crate::tr!(
                    "Сервер Dexter-1 остановился при запуске ({status}): {line}",
                    status = status,
                    line = line
                ));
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
                self.fell(crate::tr!("Сервер Dexter-1 не ответил за {seconds} с.", seconds = START_WITHIN.as_secs()));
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

    /// Puts the server to sleep: it ends, and its memory goes back to the Mac.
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

    fn spawn(&self) -> Result<Running, String> {
        let port = free_port().map_err(|error| error.to_string())?;
        let logs = install::logs(&self.dir);
        std::fs::create_dir_all(&logs).map_err(|error| error.to_string())?;
        let log_path = self.log();
        if std::fs::metadata(&log_path).is_ok_and(|meta| meta.len() > LOG_MAX) {
            let _ = std::fs::rename(&log_path, logs.join("server.log.1"));
        }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| e.to_string())?;
        let err = log.try_clone().map_err(|error| error.to_string())?;
        let python = install::python_of(&install::server_env(&self.dir));
        let mut command = tokio::process::Command::new(&python);
        command
            .args(server_args(port))
            .env_clear()
            .envs(server_env(&self.dir))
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

/// The launcher's arguments after the Python: the launcher, then Dexter's own command line.
pub fn server_args(port: u16) -> Vec<String> {
    let port = port.to_string();
    ["-c", LAUNCHER, "serve", "--host", "127.0.0.1", "--port", &port, "--device", "mlx"].map(str::to_string).to_vec()
}

/// What the server is given: the model's folder and nothing of the gateway's own variables.
pub fn server_env(dir: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = ["HOME", "USER", "LOGNAME", "TMPDIR", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| (name.to_string(), value)))
        .collect();
    env.push(("PATH".into(), "/usr/bin:/bin:/usr/sbin:/sbin".into()));
    env.push(("HF_HUB_CACHE".into(), model::hub_dir(dir).display().to_string()));
    env.push(("HF_HUB_OFFLINE".into(), "1".into()));
    env.push(("HF_HUB_DISABLE_TELEMETRY".into(), "1".into()));
    env.push(("TRANSFORMERS_OFFLINE".into(), "1".into()));
    env.push(("PYTHONUNBUFFERED".into(), "1".into()));
    env.push(("PYTHONPYCACHEPREFIX".into(), dir.join("pycache").display().to_string()));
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
        let _ = server.child.start_kill();
    }
    let _ = server.child.wait().await;
    tracing::info!(target: "touch", "the Dexter server ended");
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
    fn the_server_runs_through_the_launcher_on_this_mac_only() {
        let args = server_args(8765);
        assert_eq!(args[0], "-c");
        assert!(args[1].contains("sys.stdin.buffer.read()") && args[1].contains("os._exit(0)"));
        assert_eq!(&args[2..], ["serve", "--host", "127.0.0.1", "--port", "8765", "--device", "mlx"]);
        let env = server_env(Path::new("/t"));
        let get = |name: &str| env.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
        assert_eq!(get("HF_HUB_CACHE").as_deref(), Some("/t/hub"));
        assert_eq!(get("HF_HUB_OFFLINE").as_deref(), Some("1"));
        assert!(get("OPENAI_API_KEY").is_none());
    }

    /// The launcher reaches `-c` with its indentation, and Python compiles it where this machine has Python.
    #[test]
    fn the_launcher_is_python_as_written() {
        assert!(LAUNCHER.contains("\ndef _watch():\n    try:\n        sys.stdin.buffer.read()\n    finally:\n"));
        let checked = std::process::Command::new("python3")
            .args(["-c", "import sys; compile(sys.argv[1], '<launcher>', 'exec')", LAUNCHER])
            .output();
        match checked {
            Ok(output) => assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("no python3 here, the launcher is not compiled: {error}"),
        }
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
