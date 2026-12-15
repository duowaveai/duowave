//! The agent's machine, whichever runs it (docs/plans/self-host.md, stage 1, «The agent's machine as a container on the
//! same contract»): the Linux machine on a Mac (machine_macos.rs), or a sibling container beside a gateway in Docker
//! (machine_container.rs). Both keep one contract (agent-box/README.md, «The machine's line»): the machine calls
//! DuoWave's door and proxy, DuoWave calls the agent's API and the control word. What runs the line (mod.rs, `run`)
//! does not tell them apart.

use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::mpsc;

use super::machine_container;
#[cfg(target_os = "macos")]
use super::machine_macos;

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

/// One connection of the line, either way.
pub enum Stream {
    #[cfg(target_os = "macos")]
    Vsock(machine_macos::VsockStream),
    Tcp(tokio::net::TcpStream),
}

impl AsyncRead for Stream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(target_os = "macos")]
            Stream::Vsock(stream) => Pin::new(stream).poll_read(cx, buf),
            Stream::Tcp(stream) => Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            #[cfg(target_os = "macos")]
            Stream::Vsock(stream) => Pin::new(stream).poll_write(cx, buf),
            Stream::Tcp(stream) => Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(target_os = "macos")]
            Stream::Vsock(stream) => Pin::new(stream).poll_flush(cx),
            Stream::Tcp(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(target_os = "macos")]
            Stream::Vsock(stream) => Pin::new(stream).poll_shutdown(cx),
            Stream::Tcp(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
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
    Container(machine_container::Spec),
}

/// A machine that runs.
pub enum Machine {
    #[cfg(target_os = "macos")]
    Vm(machine_macos::Machine),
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
            Machine::Container(machine) => machine.connect(port).await.map(Stream::Tcp),
        }
    }

    /// Its state now.
    pub async fn state(&self) -> MachineState {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(machine) => machine.state().await,
            Machine::Container(machine) => machine.state().await,
        }
    }

    /// Off at once: after the machine was asked to stop and did not.
    pub async fn stop(&self) -> Result<(), String> {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(machine) => machine.stop().await,
            Machine::Container(machine) => machine.stop().await,
        }
    }

    /// DuoWave's end of the line closes: a container's listeners go at once, so the next start finds its ports free.
    /// A Linux machine on a Mac goes with its last reference.
    pub fn close(&self) {
        match self {
            #[cfg(target_os = "macos")]
            Machine::Vm(_) => {}
            Machine::Container(machine) => machine.close(),
        }
    }
}
