//! The machine the agent runs in, whatever kind this computer has (docs/plans/own-agent/agent-on-windows-linux.md, «The
//! seam»). The kinds and the choice between them are in this file alone; the rest of the agent never asks which system
//! it is on. A kind answers five things:
//! 1. what this computer lacks for it (`Backend::standing`, setup.rs);
//! 2. which form of the box it takes (`Backend::form`, release.rs);
//! 3. how it starts and gives its line (`Machine::start`): connections the machine opens come to `incoming` with their
//!    port, and `Machine::connect` opens one to a port of the machine's;
//! 4. whether it runs (`Machine::state`);
//! 5. how it ends at once (`Machine::stop`) and what is left to drop after it (`Machine::close`). Its files all lie in
//!    the box's folder `machine`, which «Удалить» removes.
//!
//! All keep one contract (agent-box/README.md, «The machine's line»): the machine calls DuoWave's door and proxy,
//! DuoWave calls the agent's API and the control word. What runs the line (mod.rs, `run`) does not tell them apart.
//!
//! A new kind is a file of its own, its line in each `match` here, and its words in `Backend::of`. The kind in use is
//! remembered (`own_agent_machine`), so that a later one knows whose home it finds.

use std::net::IpAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::mpsc;

#[cfg(unix)]
use super::install;
use super::install::BoxFiles;
use super::machine_container;
#[cfg(unix)]
use super::machine_krun;
#[cfg(target_os = "macos")]
use super::machine_macos;
#[cfg(windows)]
use super::machine_wslc;
use super::release::Form;
use super::setup::Standing;
use super::Paths;
use crate::config::{AgentMachineConfig, AgentMachineKind};

/// Whether this program carries the machine through libkrun (the feature `agent-machine`).
const HAS_KRUN: bool = cfg!(all(unix, feature = "agent-machine"));

/// Where this gateway's agent runs. A container sits beside a gateway in Docker and is not DuoWave's to start: its
/// line is TCP and its calls are in mod.rs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// A machine of this Mac's own (machine_macos.rs).
    Vm,
    /// A machine of this computer's own through libkrun (machine_krun.rs): Linux.
    Krun,
    /// A WSL container session (machine_wslc.rs): Windows.
    Wslc,
    /// A sibling container's name on the internal network, and the address DuoWave opens its line's ports on.
    Container { address: String, listen: Option<IpAddr> },
    /// None on this computer.
    None,
}

/// What a kind is asked with.
#[derive(Debug, Clone, Default)]
pub struct Around {
    /// The desktop app runs this gateway.
    pub managed: bool,
    /// Boxes built here are named (AGENT_BOXES): a developer's gateway.
    pub local_boxes: bool,
    /// The gateway itself runs in Docker.
    pub in_container: bool,
    /// Some box is released for this computer in this kind's form.
    pub released: bool,
    /// The system's installer ran for a step and the system was not restarted since (setup.rs).
    pub installed_since_start: bool,
}

impl Backend {
    /// The one place that chooses: AGENT_MACHINE, else this system's own kind.
    pub fn of(config: &AgentMachineConfig) -> Backend {
        match config.kind {
            AgentMachineKind::Container if cfg!(unix) => {
                Backend::Container { address: config.address.clone(), listen: config.listen }
            }
            AgentMachineKind::Krun if HAS_KRUN => Backend::Krun,
            AgentMachineKind::Wslc if cfg!(windows) => Backend::Wslc,
            AgentMachineKind::System if cfg!(target_os = "macos") => Backend::Vm,
            AgentMachineKind::System if cfg!(target_os = "linux") && HAS_KRUN => Backend::Krun,
            AgentMachineKind::System if cfg!(windows) => Backend::Wslc,
            _ => Backend::None,
        }
    }

    /// The kind's name, as AGENT_MACHINE has it and as it is remembered.
    pub fn name(&self) -> &'static str {
        match self {
            Backend::Vm => "vm",
            Backend::Krun => "krun",
            Backend::Wslc => "wslc",
            Backend::Container { .. } => "container",
            Backend::None => "none",
        }
    }

    pub fn is_container(&self) -> bool {
        matches!(self, Backend::Container { .. })
    }

    /// The box's form this kind takes. None: DuoWave gives it no box.
    pub fn form(&self) -> Option<Form> {
        match self {
            Backend::Vm | Backend::Krun => Some(Form::Disk),
            Backend::Wslc => Some(Form::Image),
            Backend::Container { .. } | Backend::None => None,
        }
    }

    /// Whether this computer can carry the agent now, and what it lacks. It may ask the system: not for the runtime's
    /// own threads.
    pub fn standing(&self, around: &Around) -> Standing {
        let no = |words: String| Standing::No(words);
        match self {
            Backend::Container { .. } => return Standing::Ready,
            // Beside a container Docker runs, a machine of ours would be a second wall for no reason: it is told how.
            Backend::Krun | Backend::None if around.in_container => return no(crate::tr!(own_agent::on_server_built)),
            Backend::None => return no(crate::tr!(own_agent::built_in_agent_is)),
            Backend::Vm if !around.managed && !around.local_boxes => return no(crate::tr!(own_agent::built_in_agent)),
            // The app for x64 has no kit for an ARM processor, and no box is made for one.
            Backend::Wslc if super::release::this_arch() != "x86_64" => {
                return no(crate::tr!(own_agent::no_agent_on_arm))
            }
            _ if !around.released && !around.local_boxes => return no(crate::tr!(own_agent::agent_s_machine_is)),
            _ => {}
        }
        match self {
            #[cfg(target_os = "linux")]
            Backend::Krun => super::setup::of_kvm(super::setup::kvm()),
            #[cfg(windows)]
            Backend::Wslc => super::setup::of_windows(super::setup::windows(around.installed_since_start)),
            _ => Standing::Ready,
        }
    }
}

/// What a box's machine is made with, besides its files.
#[derive(Debug, Clone)]
pub struct Made {
    /// The machine's own folder (`Paths::machine`): the disk it runs on, or its system's store.
    pub machine: PathBuf,
    /// The agent's home, /opt/data inside.
    pub home: PathBuf,
    pub ram_mb: u64,
}

impl Made {
    /// The folders it sees, by the tags agent-box/init mounts them by, with the read-only ones said.
    fn shares(&self, paths: &Paths) -> [(&'static str, PathBuf, bool); 4] {
        [
            ("duowave-policy", paths.policy(), true),
            ("hermes-home", self.home.clone(), false),
            ("agent-folder", paths.agent_folder(), false),
            ("projects-folder", paths.projects_folder(), false),
        ]
    }
}

/// The processors given to a machine.
fn cpus() -> usize {
    std::thread::available_parallelism().map(|cpus| cpus.get()).unwrap_or(4).clamp(2, 4)
}

/// The kernel's line for a machine of our own: its disk, its first process, and who owns the shared files here.
#[cfg(unix)]
fn command_line() -> String {
    // SAFETY: plain getters.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    format!(
        "console=hvc0 root=/dev/vda rw rootfstype=ext4 init=/duowave/init loglevel=4 duowave.uid={uid} duowave.gid={gid}"
    )
}

impl Backend {
    /// What a machine of this kind is started from, its disk made when the box's number is new. The two kinds whose
    /// box is not DuoWave's to give have none.
    #[cfg_attr(windows, allow(unused_variables))]
    pub fn launch(&self, files: BoxFiles, made: &Made, paths: &Paths) -> Result<Launch, String> {
        let console = paths.logs().join("console.log");
        match self {
            #[cfg(target_os = "macos")]
            Backend::Vm => Ok(Launch::Vm(machine_macos::MachineSpec {
                kernel: files.kernel(),
                disk: install::root_disk(&made.machine, &files)?,
                console,
                shares: made.shares(paths).into_iter().map(|(tag, path, ro)| (tag.to_string(), path, ro)).collect(),
                cpus: cpus(),
                memory_mb: made.ram_mb,
                command_line: command_line(),
                listen: vec![super::DOOR_PORT, super::PROXY_PORT],
            })),
            #[cfg(unix)]
            Backend::Krun => {
                // SAFETY: plain getters.
                let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
                Ok(Launch::Krun(machine_krun::MachineSpec {
                    kernel: files.kernel(),
                    disk: install::root_disk(&made.machine, &files)?,
                    console,
                    shares: made
                        .shares(paths)
                        .into_iter()
                        .map(|(tag, path, read_only)| machine_krun::Share { tag: tag.to_string(), path, read_only })
                        .collect(),
                    uid,
                    gid,
                    cpus: cpus() as u8,
                    memory_mb: made.ram_mb as u32,
                    // libkrun takes a restart for the machine's end (agent-box/init, `duowave.off`).
                    command_line: format!("{} duowave.off=reboot reboot=k", command_line()),
                    sockets: PathBuf::new(),
                }))
            }
            #[cfg(windows)]
            Backend::Wslc => {
                /// Where agent-box/init looks for the folders of each tag.
                const PLACES: [&str; 4] =
                    ["/duowave/policy", "/opt/data", "/opt/data/DuoWave/Agent", "/opt/data/DuoWave/Projects"];
                let volumes = made
                    .shares(paths)
                    .into_iter()
                    .zip(PLACES)
                    .map(|((_, windows, read_only), inside)| super::wslc_sys::Volume {
                        windows,
                        inside: inside.to_string(),
                        read_only,
                    })
                    .collect();
                // The places of the two inner folders, so that WSL need not make them.
                for inner in [super::AGENT_FOLDER, crate::bus::providers::files::PROJECTS] {
                    let place = made.home.join("DuoWave").join(inner);
                    std::fs::create_dir_all(&place).map_err(|error| format!("{}: {error}", place.display()))?;
                }
                Ok(Launch::Wslc(Box::new(machine_wslc::Spec {
                    session: session_name(&paths.agent),
                    machine: made.machine.clone(),
                    files,
                    volumes,
                    environment: Vec::new(),
                    console,
                    cpus: cpus() as u32,
                    memory_mb: made.ram_mb as u32,
                })))
            }
            _ => Err(crate::tr!(own_agent::built_in_agent_is)),
        }
    }
}

/// This home's session: another DuoWave on the same computer (a trial app) has its own.
#[cfg(any(windows, test))]
fn session_name(agent: &std::path::Path) -> String {
    use sha2::Digest;
    format!("DuoWave-agent-{}", hex::encode(&sha2::Sha256::digest(agent.to_string_lossy().as_bytes())[..6]))
}

/// A connection over the line, whatever carries it.
pub enum Stream {
    #[cfg(target_os = "macos")]
    Vsock(machine_macos::VsockStream),
    #[cfg(unix)]
    Unix(tokio::net::UnixStream),
    Tcp(tokio::net::TcpStream),
    /// One of many over a single pipe (crates/duowave-line).
    #[cfg(any(windows, test))]
    Line(duowave_line::Stream),
}

/// The same work for whichever stream it is.
macro_rules! each {
    ($stream:expr, $inner:ident => $work:expr) => {
        match $stream {
            #[cfg(target_os = "macos")]
            Stream::Vsock($inner) => $work,
            #[cfg(unix)]
            Stream::Unix($inner) => $work,
            Stream::Tcp($inner) => $work,
            #[cfg(any(windows, test))]
            Stream::Line($inner) => $work,
        }
    };
}

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        each!(self.get_mut(), stream => Pin::new(stream).poll_read(cx, buf))
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        each!(self.get_mut(), stream => Pin::new(stream).poll_write(cx, buf))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        each!(self.get_mut(), stream => Pin::new(stream).poll_flush(cx))
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        each!(self.get_mut(), stream => Pin::new(stream).poll_shutdown(cx))
    }
}

/// The machine's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineState {
    Stopped,
    Running,
    Paused,
    Error,
    Starting,
    Stopping,
    Other,
}

/// A connection the machine made to one of DuoWave's ports, by the line's port number (mod.rs, `DOOR_PORT`,
/// `PROXY_PORT`), whatever port it came in on.
pub struct Incoming {
    pub port: u32,
    pub stream: Stream,
}

/// What a machine is started from.
pub enum Launch {
    #[cfg(target_os = "macos")]
    Vm(machine_macos::MachineSpec),
    #[cfg(unix)]
    Krun(machine_krun::MachineSpec),
    #[cfg(windows)]
    Wslc(Box<machine_wslc::Spec>),
    Container(machine_container::Spec),
}

/// A machine that runs.
pub enum Machine {
    #[cfg(target_os = "macos")]
    Vm(machine_macos::Machine),
    #[cfg(unix)]
    Krun(machine_krun::Machine),
    #[cfg(windows)]
    Wslc(machine_wslc::Machine),
    Container(machine_container::Machine),
}

impl Machine {
    /// Starts the machine; its connections to DuoWave's ports come to `incoming`.
    pub async fn start(launch: Launch, incoming: mpsc::UnboundedSender<Incoming>) -> Result<Machine, String> {
        match launch {
            #[cfg(target_os = "macos")]
            Launch::Vm(spec) => {
                let (raw_tx, mut raw_rx) = mpsc::unbounded_channel::<machine_macos::RawConnection>();
                let machine = machine_macos::Machine::start(spec, raw_tx).await?;
                // The vsock connections as streams. It ends with the machine (its listener holds the sender) or when
                // nobody takes them any more.
                tokio::spawn(async move {
                    while let Some(raw) = raw_rx.recv().await {
                        let port = raw.port;
                        match raw.into_stream() {
                            Ok(stream) => {
                                if incoming.send(Incoming { port, stream: Stream::Vsock(stream) }).is_err() {
                                    break;
                                }
                            }
                            Err(error) => {
                                tracing::warn!(target: "own_agent", "a connection from the machine did not open: {error}")
                            }
                        }
                    }
                });
                Ok(Machine::Vm(machine))
            }
            #[cfg(unix)]
            Launch::Krun(spec) => machine_krun::Machine::start(spec, incoming).await.map(Machine::Krun),
            #[cfg(windows)]
            Launch::Wslc(spec) => machine_wslc::Machine::start(*spec, incoming).await.map(Machine::Wslc),
            Launch::Container(spec) => Ok(Machine::Container(machine_container::Machine::start(spec, incoming).await?)),
        }
    }

    /// A connection to the machine's `port` (`API_PORT`, `CONTROL_PORT`).
    pub async fn connect(&self, port: u32) -> Result<Stream, String> {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(machine) => {
                machine.connect(port).await?.into_stream().map(Stream::Vsock).map_err(|error| error.to_string())
            }
            #[cfg(unix)]
            Machine::Krun(machine) => machine.connect(port).await.map(Stream::Unix),
            #[cfg(windows)]
            Machine::Wslc(machine) => machine.connect(port).await.map(Stream::Line),
            Machine::Container(machine) => machine.connect(port).await.map(Stream::Tcp),
        }
    }

    /// Its state now.
    pub async fn state(&self) -> MachineState {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(machine) => machine.state().await,
            #[cfg(unix)]
            Machine::Krun(machine) => machine.state().await,
            #[cfg(windows)]
            Machine::Wslc(machine) => machine.state().await,
            Machine::Container(machine) => machine.state().await,
        }
    }

    /// What holds a process of ours that is the machine (fence_linux.rs); nothing for a machine the system runs.
    pub fn fences(&self) -> &[String] {
        match self {
            #[cfg(unix)]
            Machine::Krun(machine) => machine.fences(),
            _ => &[],
        }
    }

    /// Off at once: after the machine was asked to stop and did not.
    pub async fn stop(&self) -> Result<(), String> {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(machine) => machine.stop().await,
            #[cfg(unix)]
            Machine::Krun(machine) => machine.stop().await,
            #[cfg(windows)]
            Machine::Wslc(machine) => machine.stop().await,
            Machine::Container(machine) => machine.stop().await,
        }
    }

    /// DuoWave's end of the line closes: a container's listeners go at once, so the next start finds its ports free.
    /// A Linux machine on a Mac goes with its last reference.
    pub fn close(&self) {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(_) => {}
            #[cfg(unix)]
            Machine::Krun(machine) => machine.close(),
            #[cfg(windows)]
            Machine::Wslc(machine) => machine.close(),
            Machine::Container(machine) => machine.close(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around() -> Around {
        Around { managed: true, local_boxes: false, in_container: false, released: true, installed_since_start: false }
    }

    fn why(backend: &Backend, around: Around) -> String {
        backend.standing(&around).why().unwrap_or_default()
    }

    #[test]
    fn the_kind_is_the_systems_own_or_the_one_named() {
        let named = |kind| Backend::of(&AgentMachineConfig { kind, ..Default::default() });
        let own = named(AgentMachineKind::System);
        if cfg!(target_os = "macos") {
            assert_eq!(own, Backend::Vm);
        } else if cfg!(windows) {
            assert_eq!(own, Backend::Wslc);
        } else {
            assert_eq!(own, if HAS_KRUN { Backend::Krun } else { Backend::None });
        }
        assert_eq!(named(AgentMachineKind::Krun), if HAS_KRUN { Backend::Krun } else { Backend::None });
        assert_eq!(named(AgentMachineKind::Wslc), if cfg!(windows) { Backend::Wslc } else { Backend::None });
        if cfg!(unix) {
            let listen = Some("172.30.0.2".parse().unwrap());
            let config = AgentMachineConfig { kind: AgentMachineKind::Container, listen, ..Default::default() };
            assert_eq!(Backend::of(&config), Backend::Container { address: "agent".into(), listen }, "on a Mac too");
        }
        assert_eq!((Backend::Vm.form(), Backend::Krun.form()), (Some(Form::Disk), Some(Form::Disk)));
        assert_eq!((Backend::Wslc.form(), Backend::None.form()), (Some(Form::Image), None));
    }

    #[test]
    fn a_kind_says_why_it_cannot_run_here() {
        let container = Backend::Container { address: "agent".into(), listen: None };
        assert!(container.standing(&Around::default()).is_ready(), "it runs wherever it is named");
        // This Mac's machine: in the app, or with a box built here.
        assert!(Backend::Vm.standing(&around()).is_ready());
        let developer = Around { local_boxes: true, ..Default::default() };
        assert!(Backend::Vm.standing(&developer).is_ready());
        let not_app = why(&Backend::Vm, Around { managed: false, ..around() });
        assert!(not_app.contains("приложении DuoWave"), "{not_app}");
        for beside in [Backend::None, Backend::Krun] {
            let docker = why(&beside, Around { in_container: true, ..around() });
            assert!(docker.contains("deploy/server/agent.yaml"), "a gateway in Docker is told how: {docker}");
        }
        let elsewhere = why(&Backend::None, around());
        assert!(elsewhere.contains("подключите своего"), "{elsewhere}");
        // No box is released for it: said before any step, so nobody installs a part of Windows for nothing.
        let unreleased = why(&Backend::Krun, Around { released: false, ..around() });
        assert!(unreleased.contains("не выпущена"), "{unreleased}");
    }

    #[test]
    fn a_session_is_named_for_its_home() {
        let one = session_name(std::path::Path::new("/a/agent"));
        assert_eq!(one, session_name(std::path::Path::new("/a/agent")));
        assert_ne!(one, session_name(std::path::Path::new("/b/agent")));
        assert!(one.len() < 40 && one.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    }
}
