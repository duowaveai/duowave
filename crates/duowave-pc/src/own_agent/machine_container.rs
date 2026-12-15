//! The agent's machine as a container beside a gateway in Docker (docs/plans/self-host.md, stage 1;
//! deploy/server/agent.yaml): the same box as on a Mac, built to its image's `container` stage, on the same contract.
//! Docker runs the container, not DuoWave: the gateway gets no Docker socket. So the box's control words
//! (agent-box/control) do what a machine's start and stop do on a Mac: the container stays up, and its agent runs only
//! while DuoWave says `start`.
//!
//! The line is TCP over an internal network of Docker's, where the container has no other way out:
//! - the agent calls DuoWave's door on `DOOR_TCP` and its proxy on `PROXY_TCP`, relayed from 127.0.0.1:7781 and :3128
//!   inside the container (agent-box/init); only the agent container's own addresses are let in;
//! - DuoWave calls the agent's API on 8642 and the control word on 1024 at the container's name (AGENT_ADDRESS).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::machine::{Incoming, MachineState, Stream};
use super::{API_PORT, CONTROL_PORT, DOOR_PORT, PROXY_PORT};

/// DuoWave's door for the agent's container. Not 7781: on Linux that is the link's port (LINK_PORT is PORT + 1).
pub const DOOR_TCP: u16 = 7791;
/// DuoWave's proxy for the agent's container.
pub const PROXY_TCP: u16 = 3128;
/// How long the container may take to answer at a start: Docker may still be starting it.
pub const START_WAIT: Duration = Duration::from_secs(60);
/// A connection to the container, and the control word's answer.
const DIAL: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(3);
/// The container's name is looked up again no sooner than this after a stranger knocked: a flood of strangers makes no
/// flood of lookups.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// The agent container's addresses, by its name: the only ones let in to DuoWave's door and proxy.
#[derive(Debug)]
pub struct Peers {
    name: String,
    /// The addresses last found, and when they were looked up.
    known: Mutex<(Vec<IpAddr>, Option<Instant>)>,
}

impl Peers {
    pub fn new(name: &str) -> Peers {
        // An address named as such is known at once: no lookup to wait for before the first call is told apart.
        let known = name.trim_matches(['[', ']']).parse::<IpAddr>().map(|ip| vec![plain(ip)]).unwrap_or_default();
        Peers { name: name.to_string(), known: Mutex::new((known, None)) }
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, (Vec<IpAddr>, Option<Instant>)> {
        self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The addresses as last looked up.
    pub fn known(&self) -> Vec<IpAddr> {
        self.locked().0.clone()
    }

    /// The name looked up now. A lookup that finds nothing keeps what was known: Docker's names answer again in a
    /// moment.
    pub async fn look_up(&self) -> Vec<IpAddr> {
        let found: Vec<IpAddr> =
            match tokio::time::timeout(DIAL, tokio::net::lookup_host((self.name.as_str(), 0))).await {
                Ok(Ok(addresses)) => addresses.map(|address| plain(address.ip())).collect(),
                _ => Vec::new(),
            };
        let mut known = self.locked();
        if !found.is_empty() {
            known.0 = found;
        }
        known.1 = Some(Instant::now());
        known.0.clone()
    }

    /// Whether `ip` is the container's: as last looked up, or looked up again, as a container made anew may have
    /// another address.
    pub async fn admits(&self, ip: IpAddr) -> bool {
        let ip = plain(ip);
        let looked = {
            let known = self.locked();
            if known.0.contains(&ip) {
                return true;
            }
            known.1
        };
        if looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
            return false;
        }
        self.look_up().await.contains(&ip)
    }
}

/// An IPv4 address as itself, also when it comes mapped into IPv6.
pub fn plain(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v4 => v4,
    }
}

/// Where the agent's container is, and DuoWave's ports for it.
#[derive(Debug, Clone)]
pub struct Spec {
    /// Its host name on the internal network (AGENT_ADDRESS).
    pub address: String,
    /// The one address DuoWave listens on for it (AGENT_LISTEN); every address when none.
    pub listen: Option<IpAddr>,
    /// DuoWave's ports for its door and its proxy.
    pub door: u16,
    pub proxy: u16,
    /// The container's ports for the agent's API and the control word: the line's own numbers but in tests.
    pub api: u16,
    pub control: u16,
    /// The addresses let in, shared with the service (OwnAgent::is_machine_address).
    pub peers: Arc<Peers>,
}

impl Spec {
    pub fn new(address: &str, listen: Option<IpAddr>, peers: Arc<Peers>) -> Spec {
        Spec {
            address: address.to_string(),
            listen,
            door: DOOR_TCP,
            proxy: PROXY_TCP,
            api: API_PORT as u16,
            control: CONTROL_PORT as u16,
            peers,
        }
    }

    /// The container's port for one of the line's.
    fn remote(&self, port: u32) -> Option<u16> {
        match port {
            API_PORT => Some(self.api),
            CONTROL_PORT => Some(self.control),
            _ => None,
        }
    }
}

/// One control word to the container (agent-box/control); its answer, or none when it did not answer.
pub async fn tell(spec: &Spec, word: &str) -> Option<String> {
    let mut stream = dial(&spec.address, spec.control).await.ok()?;
    stream.write_all(format!("{word}\n").as_bytes()).await.ok()?;
    let mut answer = vec![0u8; 256];
    let read = tokio::time::timeout(ANSWER, stream.read(&mut answer)).await.ok()?.ok()?;
    Some(String::from_utf8_lossy(&answer[..read]).trim().to_string())
}

/// One control word, asked again each second until the container answers, for `wait` at most.
pub async fn ask(spec: &Spec, word: &str, wait: Duration, cancel: &CancellationToken) -> Result<String, String> {
    let until = Instant::now() + wait;
    loop {
        if let Some(answer) = tell(spec, word).await {
            return Ok(answer);
        }
        if cancel.is_cancelled() {
            return Err(crate::tr!("Остановлено."));
        }
        if Instant::now() >= until {
            return Err(crate::tr!(
                "Контейнер агента не отвечает ({address}). Он запущен? Смотрите deploy/server/agent.yaml.",
                address = &format!("{}:{}", spec.address, spec.control)
            ));
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            _ = cancel.cancelled() => {}
        }
    }
}

async fn dial(address: &str, port: u16) -> Result<TcpStream, String> {
    let stream = tokio::time::timeout(DIAL, TcpStream::connect((address, port)))
        .await
        .map_err(|_| format!("{address}:{port} did not answer"))?
        .map_err(|error| format!("{address}:{port}: {error}"))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// A listener on a port that the line of a machine before may have held a moment ago.
async fn bind(at: SocketAddr) -> Result<TcpListener, String> {
    let mut tries = 0;
    loop {
        let attempt = (|| {
            let socket = if at.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
            // Its connections of before may linger in TIME_WAIT.
            socket.set_reuseaddr(true)?;
            socket.bind(at)?;
            socket.listen(128)
        })();
        match attempt {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && tries < 20 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(error) => return Err(format!("{at}: {error}")),
        }
    }
}

/// The container's calls on one of DuoWave's ports, each as the line's `port`: a stranger's are dropped.
async fn take(
    listener: TcpListener,
    port: u32,
    peers: Arc<Peers>,
    incoming: mpsc::UnboundedSender<Incoming>,
    closed: CancellationToken,
) {
    loop {
        let accepted = tokio::select! {
            _ = closed.cancelled() => return,
            accepted = listener.accept() => accepted,
        };
        let (stream, from) = match accepted {
            Ok(accepted) => accepted,
            Err(error) => {
                // Out of descriptors, as a rule: a breath before the next.
                tracing::debug!(target: "own_agent", "the agent's port {port} did not accept: {error}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let (peers, incoming) = (peers.clone(), incoming.clone());
        tokio::spawn(async move {
            if peers.admits(from.ip()).await {
                let _ = stream.set_nodelay(true);
                let _ = incoming.send(Incoming { port, stream: Stream::Tcp(stream) });
            } else {
                tracing::warn!(target: "own_agent", "{from} is not the agent's container: not let in to its port {port}");
            }
        });
    }
}

/// The agent's container, its agent started.
pub struct Machine {
    spec: Spec,
    /// DuoWave's listeners for it end with this.
    closed: CancellationToken,
    /// Where they listen.
    listening: Vec<SocketAddr>,
}

impl Machine {
    /// DuoWave's door and proxy open for the container, then its agent is started (`start`). The container's calls
    /// come to `incoming`.
    pub async fn start(spec: Spec, incoming: mpsc::UnboundedSender<Incoming>) -> Result<Machine, String> {
        // Made first: a start that fails below closes what it opened as it is dropped.
        let mut machine = Machine { spec, closed: CancellationToken::new(), listening: Vec::new() };
        let host = machine.spec.listen.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        for (at, port) in [(machine.spec.door, DOOR_PORT), (machine.spec.proxy, PROXY_PORT)] {
            let listener = bind(SocketAddr::new(host, at)).await?;
            machine.listening.push(listener.local_addr().map_err(|error| error.to_string())?);
            let peers = machine.spec.peers.clone();
            tokio::spawn(take(listener, port, peers, incoming.clone(), machine.closed.clone()));
        }
        // The container's addresses known before its first call.
        machine.spec.peers.look_up().await;
        let said = ask(&machine.spec, "start", START_WAIT, &CancellationToken::new()).await?;
        if !matches!(said.as_str(), "starting" | "running") {
            return Err(crate::tr!("Контейнер агента не запустил агента ({said}).", said = &said));
        }
        Ok(machine)
    }

    /// A connection to one of the container's ports of the line (`API_PORT`, `CONTROL_PORT`).
    pub async fn connect(&self, port: u32) -> Result<TcpStream, String> {
        let remote = self.spec.remote(port).ok_or_else(|| format!("port {port} is not the agent's"))?;
        dial(&self.spec.address, remote).await
    }

    /// Its agent's state, as the container says (`state`): a container that does not answer has no agent running.
    pub async fn state(&self) -> MachineState {
        state_of(tell(&self.spec, "state").await.as_deref())
    }

    /// Its agent ended at once (`kill`): after it was asked to stop and did not.
    pub async fn stop(&self) -> Result<(), String> {
        tell(&self.spec, "kill").await.map(|_| ()).ok_or_else(|| "the agent's container did not answer".into())
    }

    /// DuoWave's listeners for it close.
    pub fn close(&self) {
        self.closed.cancel();
    }

    /// Where DuoWave listens for it: the door, then the proxy.
    pub fn listening(&self) -> &[SocketAddr] {
        &self.listening
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}

/// The answer to `state`.
fn state_of(said: Option<&str>) -> MachineState {
    match said {
        Some("running") => MachineState::Running,
        Some("stopping") => MachineState::Stopping,
        Some("stopped") | None => MachineState::Stopped,
        Some(_) => MachineState::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A container as the box's control answers in it (agent-box/control, DUOWAVE_MACHINE=container), on loopback:
    /// its control port, and the words it heard.
    async fn container(box_id: &'static str) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let state = Arc::new(Mutex::new("stopped"));
        let words = heard.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut line = vec![0u8; 256];
                let read = stream.read(&mut line).await.unwrap();
                let word = String::from_utf8_lossy(&line[..read]).trim().to_string();
                words.lock().unwrap().push(word.clone());
                let answer = {
                    let mut state = state.lock().unwrap();
                    match word.as_str() {
                        "start" => {
                            *state = "running";
                            "starting".to_string()
                        }
                        "stop" => {
                            *state = "stopped";
                            "stopping".to_string()
                        }
                        "kill" => "killed".to_string(),
                        "state" => state.to_string(),
                        "box" => box_id.to_string(),
                        other => format!("unknown: {other}"),
                    }
                };
                stream.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
            }
        });
        (port, heard)
    }

    /// The agent's API: says back what it got.
    async fn echo() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let (mut read, mut write) = stream.split();
                    let _ = tokio::io::copy(&mut read, &mut write).await;
                });
            }
        });
        port
    }

    fn spec(peer: &str, control: u16, api: u16) -> Spec {
        Spec {
            address: "127.0.0.1".into(),
            listen: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            door: 0,
            proxy: 0,
            api,
            control,
            peers: Arc::new(Peers::new(peer)),
        }
    }

    #[tokio::test]
    async fn only_the_agents_container_is_let_in() {
        let peers = Peers::new("192.0.2.7");
        assert!(peers.admits("192.0.2.7".parse().unwrap()).await);
        assert!(peers.admits("::ffff:192.0.2.7".parse().unwrap()).await, "the same address mapped into IPv6");
        assert!(!peers.admits("127.0.0.1".parse().unwrap()).await);
        assert!(!peers.admits("192.0.2.8".parse().unwrap()).await);
        assert_eq!(peers.known(), ["192.0.2.7".parse::<IpAddr>().unwrap()]);
        assert_eq!(plain("::ffff:10.0.0.1".parse().unwrap()), "10.0.0.1".parse::<IpAddr>().unwrap());
        assert_eq!(plain("::1".parse().unwrap()), "::1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn the_containers_state_is_its_word() {
        assert_eq!(state_of(Some("running")), MachineState::Running);
        assert_eq!(state_of(Some("stopping")), MachineState::Stopping);
        assert_eq!(state_of(Some("stopped")), MachineState::Stopped);
        assert_eq!(state_of(None), MachineState::Stopped, "no answer: no agent");
        assert_eq!(state_of(Some("unknown: state")), MachineState::Other, "an image older than the word");
        let spec = Spec::new("agent", None, Arc::new(Peers::new("agent")));
        assert_eq!((spec.door, spec.proxy, spec.api, spec.control), (7791, 3128, 8642, 1024));
        assert_eq!(
            (spec.remote(API_PORT), spec.remote(CONTROL_PORT), spec.remote(DOOR_PORT)),
            (Some(8642), Some(1024), None)
        );
    }

    /// The whole line on loopback: the start word, the door and the proxy for the container, its API, its state, and
    /// the end.
    #[tokio::test]
    async fn a_container_is_started_called_and_stopped_by_its_words() {
        let (control, heard) = container("hermes").await;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let machine = Machine::start(spec("127.0.0.1", control, echo().await), tx).await.unwrap();
        assert_eq!(heard.lock().unwrap().as_slice(), ["start"]);
        assert_eq!(machine.state().await, MachineState::Running);

        // The container calls the door: it comes as the line's door, whatever DuoWave's port for it.
        let mut agent = TcpStream::connect(machine.listening()[0]).await.unwrap();
        agent.write_all(b"GET /agent/v1/models").await.unwrap();
        let Incoming { port, mut stream } = rx.recv().await.unwrap();
        assert_eq!(port, DOOR_PORT);
        let mut got = [0u8; 20];
        stream.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"GET /agent/v1/models");
        let _proxy = TcpStream::connect(machine.listening()[1]).await.unwrap();
        assert_eq!(rx.recv().await.unwrap().port, PROXY_PORT);

        // DuoWave calls the agent's API.
        let mut api = machine.connect(API_PORT).await.unwrap();
        api.write_all(b"ping").await.unwrap();
        let mut back = [0u8; 4];
        api.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"ping");
        assert!(machine.connect(7781).await.is_err(), "not a port of the container");

        assert_eq!(tell(&machine.spec, "stop").await.as_deref(), Some("stopping"));
        assert_eq!(machine.state().await, MachineState::Stopped);
        machine.stop().await.unwrap();
        assert_eq!(heard.lock().unwrap().last().map(String::as_str), Some("kill"));

        // Closed: the ports are free at once for the next start.
        let door = machine.listening()[0];
        machine.close();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(TcpStream::connect(door).await.is_err(), "the door is closed");
        let again = bind(door).await.unwrap();
        assert_eq!(again.local_addr().unwrap(), door);
    }

    #[tokio::test]
    async fn a_stranger_on_the_network_is_not_let_in() {
        let (control, _) = container("hermes").await;
        let (tx, mut rx) = mpsc::unbounded_channel();
        // The agent's container is elsewhere: a call from loopback is a stranger's.
        let machine = Machine::start(spec("192.0.2.7", control, 9), tx).await.unwrap();
        let mut stranger = TcpStream::connect(machine.listening()[0]).await.unwrap();
        let mut got = [0u8; 1];
        let read = tokio::time::timeout(Duration::from_secs(5), stranger.read(&mut got)).await.unwrap();
        assert!(matches!(read, Ok(0) | Err(_)), "dropped: {read:?}");
        assert!(rx.try_recv().is_err(), "nothing came in");
    }

    #[tokio::test]
    async fn a_container_that_is_not_there_is_said_so_and_a_stop_cuts_the_wait() {
        let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let spec = spec("127.0.0.1", port, port);
        let why = ask(&spec, "box", Duration::from_millis(1500), &CancellationToken::new()).await.unwrap_err();
        assert!(why.contains(&format!("127.0.0.1:{port}")), "{why}");
        assert_eq!(state_of(tell(&spec, "state").await.as_deref()), MachineState::Stopped);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let started = Instant::now();
        assert_eq!(ask(&spec, "box", START_WAIT, &cancel).await.unwrap_err(), "Остановлено.");
        assert!(started.elapsed() < Duration::from_secs(5));
        let (control, _) = container("light").await;
        let spec = Spec { control, ..spec };
        assert_eq!(ask(&spec, "box", START_WAIT, &CancellationToken::new()).await.unwrap(), "light");
    }
}
