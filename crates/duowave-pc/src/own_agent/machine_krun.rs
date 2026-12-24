//! A machine of our own through libkrun, DuoWave's end (docs/plans/own-agent/agent-on-windows-linux.md, stage 2): on
//! Linux the same machine as on a Mac, on KVM. libkrun takes over the process that starts it, so the machine is a
//! worker, this same program started with `--agent-machine <file>` (worker.rs). It is named for libkrun and not for
//! Linux: the same worker can become the machine on another system.
//!
//! The line is a Unix socket for each of its ports, in a folder of this run's own that only this person opens:
//! - DuoWave listens on `7781` and `3128`, and libkrun passes the machine's calls there;
//! - libkrun listens on `8642` and `1024`, and DuoWave connects there.
//!
//! The machine's state is the worker's. It ends when the machine switches off; «off at once» ends it from here.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::machine::{Incoming, MachineState, Stream};
use super::{API_PORT, CONTROL_PORT, DOOR_PORT, PROXY_PORT};

/// The first argument that makes this program a machine's worker; the second is its file.
pub const WORKER_FLAG: &str = "--agent-machine";
/// How long the worker may take to put its fence on and say so.
const SAYS: Duration = Duration::from_secs(20);
/// The longest path a Unix socket may have, on the system where it is shortest (macOS: 104 with the closing zero).
const SOCKET_PATH: usize = 103;

/// A folder of this computer the machine sees, under its tag (agent-box/init mounts them by it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub tag: String,
    pub path: PathBuf,
    pub read_only: bool,
}

/// What the machine is made of. The worker reads it from its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineSpec {
    pub kernel: PathBuf,
    pub disk: PathBuf,
    pub console: PathBuf,
    pub shares: Vec<Share>,
    /// Every shared file is this person's, inside and here.
    pub uid: u32,
    pub gid: u32,
    pub cpus: u8,
    pub memory_mb: u32,
    pub command_line: String,
    /// The folder of the line's sockets; `start` makes it.
    #[serde(default)]
    pub sockets: PathBuf,
}

/// The ports the machine calls DuoWave on, and the ports DuoWave calls it on.
pub const MACHINE_CALLS: [u32; 2] = [DOOR_PORT, PROXY_PORT];
pub const DUOWAVE_CALLS: [u32; 2] = [API_PORT, CONTROL_PORT];

pub fn socket(sockets: &Path, port: u32) -> PathBuf {
    sockets.join(port.to_string())
}

/// The worker's one line on its output, once its fence is on: from there it is the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// `namespace`, `landlock`.
    pub fences: Vec<String>,
}

pub struct Machine {
    worker: Mutex<tokio::process::Child>,
    /// Kept while the machine runs: the folder goes with it.
    sockets: SocketsFolder,
    listeners: Vec<JoinHandle<()>>,
    fences: Vec<String>,
}

/// The run's folder of sockets, removed with it.
struct SocketsFolder(PathBuf);

impl Drop for SocketsFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A new folder only this person opens: under the session's own (`XDG_RUNTIME_DIR`), else the temporary one. Never
/// under the data folder, whose path may be longer than a socket's may be.
fn sockets_folder() -> Result<SocketsFolder, String> {
    use std::os::unix::fs::DirBuilderExt;
    let bases =
        [std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from), Some(std::env::temp_dir()), Some("/tmp".into())];
    let name = format!("duowave-agent-{}", crate::utils::ids::random_hex(6));
    let mut why = String::from("no folder for the machine's sockets");
    for base in bases.into_iter().flatten().filter(|base| base.is_absolute()) {
        let folder = base.join(&name);
        if socket(&folder, API_PORT).as_os_str().len() > SOCKET_PATH {
            continue;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(&folder) {
            Ok(()) => return Ok(SocketsFolder(folder)),
            Err(error) => why = format!("{}: {error}", folder.display()),
        }
    }
    Err(why)
}

impl Machine {
    /// Starts the machine; its connections to DuoWave's ports come to `incoming`.
    pub async fn start(spec: MachineSpec, incoming: mpsc::UnboundedSender<Incoming>) -> Result<Machine, String> {
        let exe = std::env::current_exe().map_err(|error| format!("this program's own path: {error}"))?;
        // The tests' program is not DuoWave: theirs is examples/agent_machine_worker.rs.
        #[cfg(test)]
        let exe = std::env::var_os("AGENT_MACHINE_WORKER").map(PathBuf::from).unwrap_or(exe);
        let mut command = tokio::process::Command::new(exe);
        command.arg(WORKER_FLAG);
        Machine::start_as(command, spec, incoming).await
    }

    /// The same with another worker: the tests' stand-in.
    async fn start_as(
        mut command: tokio::process::Command,
        mut spec: MachineSpec,
        incoming: mpsc::UnboundedSender<Incoming>,
    ) -> Result<Machine, String> {
        let sockets = sockets_folder()?;
        spec.sockets = sockets.0.clone();
        let mut listeners = Vec::new();
        let mut bound = Vec::new();
        for port in MACHINE_CALLS {
            let path = socket(&sockets.0, port);
            let listener = UnixListener::bind(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            bound.push((port, listener));
        }
        let file = sockets.0.join("machine.json");
        let text = serde_json::to_vec(&spec).map_err(|error| error.to_string())?;
        std::fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
        // The worker's own words, apart from the machine's console.
        let log = spec.console.with_file_name("machine.log");
        let words = std::fs::File::create(&log).map_err(|error| format!("{}: {error}", log.display()))?;
        let mut worker = command
            .arg(&file)
            // Held open and never written to: the worker ends when it closes, so with this program (worker.rs).
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(words))
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("the machine's worker: {error}"))?;
        let output = worker.stdout.take().ok_or("the worker has no output")?;
        let mut line = String::new();
        let heard = tokio::time::timeout(SAYS, BufReader::new(output).read_line(&mut line)).await;
        let said = match heard {
            Ok(Ok(_)) => serde_json::from_str::<Said>(&line).ok(),
            _ => None,
        };
        let Some(said) = said else {
            let _ = worker.start_kill();
            let _ = worker.wait().await;
            let last = super::tail_lines(&log, 1).pop().unwrap_or_default();
            return Err(crate::tr!(own_agent::machine_did_not_start, why = &last));
        };
        tracing::info!(target: "own_agent", "the machine's worker {} runs, held by {}", worker.id().unwrap_or(0),
            if said.fences.is_empty() { "nothing".into() } else { said.fences.join(" and ") });
        for (port, listener) in bound {
            let incoming = incoming.clone();
            listeners.push(tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((stream, _)) => {
                            if incoming.send(Incoming { port, stream: Stream::Unix(stream) }).is_err() {
                                break;
                            }
                        }
                        Err(error) => {
                            tracing::warn!(target: "own_agent", "a connection from the machine did not open: {error}");
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                }
            }));
        }
        Ok(Machine { worker: Mutex::new(worker), sockets, listeners, fences: said.fences })
    }

    /// What holds the worker (fence_linux.rs).
    pub fn fences(&self) -> &[String] {
        &self.fences
    }

    pub async fn connect(&self, port: u32) -> Result<UnixStream, String> {
        UnixStream::connect(socket(&self.sockets.0, port)).await.map_err(|error| error.to_string())
    }

    pub async fn state(&self) -> MachineState {
        let mut worker = self.worker.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match worker.try_wait() {
            Ok(None) => MachineState::Running,
            Ok(Some(_)) => MachineState::Stopped,
            Err(_) => MachineState::Error,
        }
    }

    /// The worker ended, and gone when this returns.
    pub async fn stop(&self) -> Result<(), String> {
        {
            let mut worker = self.worker.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Ok(None) = worker.try_wait() {
                worker.start_kill().map_err(|error| error.to_string())?;
            }
        }
        for _ in 0..100 {
            if self.state().await == MachineState::Stopped {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err("its worker does not end".into())
    }

    pub fn close(&self) {
        for listener in &self.listeners {
            listener.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn spec(dir: &Path) -> MachineSpec {
        MachineSpec {
            kernel: dir.join("kernel"),
            disk: dir.join("root.img"),
            console: dir.join("console.log"),
            shares: vec![Share { tag: "hermes-home".into(), path: dir.join("home"), read_only: false }],
            uid: 501,
            gid: 20,
            cpus: 2,
            memory_mb: 700,
            command_line: "console=hvc0".into(),
            sockets: PathBuf::new(),
        }
    }

    /// A shell in the worker's place: the file it gets is its first argument.
    fn shell(script: &str) -> tokio::process::Command {
        let mut command = tokio::process::Command::new("/bin/sh");
        command.args(["-c", script, "worker"]);
        command
    }

    #[tokio::test]
    async fn the_line_is_the_workers_sockets_and_its_state_is_the_workers() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let says = r#"echo '{"fences":["namespace","landlock"]}'; exec sleep 60"#;
        let machine = Machine::start_as(shell(says), spec(dir.path()), tx).await.unwrap();
        assert_eq!(machine.fences(), ["namespace", "landlock"]);
        assert_eq!(machine.state().await, MachineState::Running);

        // The file the worker gets names everything and the folder of the sockets.
        let sockets = machine.sockets.0.clone();
        let read: MachineSpec = serde_json::from_slice(&std::fs::read(sockets.join("machine.json")).unwrap()).unwrap();
        assert_eq!(read, MachineSpec { sockets: sockets.clone(), ..spec(dir.path()) });

        // The machine calls the proxy, as libkrun passes it.
        let mut call = UnixStream::connect(socket(&sockets, PROXY_PORT)).await.unwrap();
        call.write_all(b"CONNECT").await.unwrap();
        let mut came = rx.recv().await.unwrap();
        assert_eq!(came.port, PROXY_PORT);
        let mut heard = [0u8; 7];
        came.stream.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"CONNECT");

        // DuoWave calls the control word, where libkrun listens.
        let control = UnixListener::bind(socket(&sockets, CONTROL_PORT)).unwrap();
        let mut word = machine.connect(CONTROL_PORT).await.unwrap();
        word.write_all(b"ping\n").await.unwrap();
        let (mut taken, _) = control.accept().await.unwrap();
        let mut heard = [0u8; 5];
        taken.read_exact(&mut heard).await.unwrap();
        assert_eq!(&heard, b"ping\n");
        assert!(machine.connect(API_PORT).await.is_err(), "nothing listens there yet");

        machine.stop().await.unwrap();
        assert_eq!(machine.state().await, MachineState::Stopped);
        machine.close();
        drop(machine);
        assert!(!sockets.exists(), "the run's folder goes with it");
    }

    #[tokio::test]
    async fn a_worker_that_does_not_start_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::unbounded_channel();
        let refused = shell("echo 'no /dev/kvm' >&2; exit 2");
        let why = Machine::start_as(refused, spec(dir.path()), tx).await.err().unwrap();
        assert!(why.contains("no /dev/kvm"), "{why}");
    }

    #[test]
    fn the_sockets_folder_is_the_persons_alone_and_short() {
        use std::os::unix::fs::PermissionsExt;
        let folder = sockets_folder().unwrap();
        assert_eq!(std::fs::metadata(&folder.0).unwrap().permissions().mode() & 0o777, 0o700);
        assert!(socket(&folder.0, API_PORT).as_os_str().len() <= SOCKET_PATH);
    }
}
