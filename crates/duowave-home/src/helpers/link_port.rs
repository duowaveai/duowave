//! The link port's own parts, for a computer that helps (link_serve.rs, duowave-pc) and for a hub's devices that call it
//! straight (dial_in.rs) on a computer and on a station alike: the certificate the program makes for itself, the
//! listener that ends TLS within its limits, the throttle of wrong keys, axum's socket as the link's wire.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures::{SinkExt, StreamExt};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{Instant, Sleep};
use tokio_rustls::server::TlsStream;

use super::link::{sha256, Wire, WireSink, WireStream};
use crate::secrets::SecretsService;

/// The secret of this computer's own link certificate: it never travels (`helping:` is no travelling prefix).
pub const TLS_SECRET: &str = "helping:tls";
/// Our apps' ALPN through the relay: the panel's HTTP inside the hub's own TLS.
pub const APP_ALPN: &[u8] = b"duowave/1";
/// The hub's outside key. Not the device's own (`OWN_SECRETS`): it moves with the home, so our apps' pins hold.
pub const OUTSIDE_TLS: &str = "outside:tls";
/// Connections to the link port, in all and from one source; TLS handshakes at once, in all and from one source, the
/// time a connection has to say its ClientHello, and the whole handshake's.
pub const CONNECTIONS: usize = 128;
pub const CONNECTIONS_PER_SOURCE: usize = 8;
const HANDSHAKES: usize = 32;
pub const HANDSHAKES_PER_SOURCE: usize = 2;
const HELLO: Duration = Duration::from_secs(3);
const HANDSHAKE: Duration = Duration::from_secs(10);
/// From the end of the TLS handshake to the upgrade.
const TO_UPGRADE: Duration = Duration::from_secs(3);
/// From a link's upgrade to its proof of the key.
pub const PROOF: Duration = Duration::from_secs(3);
/// A pairing's first frame, after the upgrade: a gateway says it at once; a socket that keeps silent gives its place up.
pub const PAIR_FIRST: Duration = Duration::from_secs(3);
/// A pairing's whole exchange.
pub const PAIR_EXCHANGE: Duration = Duration::from_secs(10);
/// The sources `LinkThrottle` keeps.
pub const SOURCES: usize = 4096;

pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The place failures and connections are counted by: an IPv4 address, an IPv6 network's /56 — what one home or one
/// rented server is usually given, so its addresses are one place.
pub fn source_of(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let segments = v6.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/56", segments[0], segments[1], segments[2], segments[3] & 0xff00)
            }
        },
    }
}

// ── The certificate ──

/// The helper's own TLS identity: an ECDSA P-256 key made by ring and a minimal self-signed certificate written
/// here, kept in the secret `helping:tls`. Its SHA-256 is what gateways pin.
pub struct TlsIdentity {
    pub cert: Vec<u8>,
    key: Vec<u8>,
    pub fingerprint: [u8; 32],
}

impl TlsIdentity {
    /// The one kept, else one made now and kept.
    pub fn load_or_make(secrets: &SecretsService) -> anyhow::Result<TlsIdentity> {
        TlsIdentity::load_or_make_at(secrets, TLS_SECRET)
    }

    /// The same, kept under another secret: the hub's outside key (`outside:tls`, helpers/outside.rs).
    pub fn load_or_make_at(secrets: &SecretsService, secret: &str) -> anyhow::Result<TlsIdentity> {
        let b64 = base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        if let Some(stored) = secrets.get(secret) {
            let value: Value = serde_json::from_str(&stored)?;
            let field = |name: &str| -> anyhow::Result<Vec<u8>> {
                Ok(b64.decode(value.get(name).and_then(Value::as_str).unwrap_or(""))?)
            };
            let (cert, key) = (field("cert")?, field("key")?);
            let identity = TlsIdentity { fingerprint: sha256(&cert), cert, key };
            identity.server_config()?;
            return Ok(identity);
        }
        let identity = TlsIdentity::make()?;
        let stored = json!({ "cert": b64.encode(&identity.cert), "key": b64.encode(&identity.key) });
        secrets.set(secret, Some(&stored.to_string())).map_err(|error| anyhow::anyhow!(error.message))?;
        Ok(identity)
    }

    pub fn make() -> anyhow::Result<TlsIdentity> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
            .map_err(|_| anyhow::anyhow!("no key pair"))?;
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|error| anyhow::anyhow!("the key pair does not read: {error}"))?;
        let cert = self_signed(&pair, &rng)?;
        Ok(TlsIdentity { fingerprint: sha256(&cert), cert, key: pkcs8.as_ref().to_vec() })
    }

    /// TLS 1.3 only (both ends are ours), HTTP/1.1, no tickets and no session cache: every link is a full handshake.
    pub fn server_config(&self) -> anyhow::Result<Arc<ServerConfig>> {
        self.server_config_with(vec![b"http/1.1".to_vec()])
    }

    /// The same with these ALPN protocols.
    pub fn server_config_with(&self, alpn: Vec<Vec<u8>>) -> anyhow::Result<Arc<ServerConfig>> {
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()));
        let mut config = ServerConfig::builder_with_provider(super::link::provider())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(self.cert.clone())], key)?;
        config.alpn_protocols = alpn;
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
        Ok(Arc::new(config))
    }
}

/// A DER element: its tag, its length, its body.
fn der(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match body.len() {
        length if length < 0x80 => out.push(length as u8),
        length if length < 0x100 => out.extend([0x81, length as u8]),
        length => out.extend([0x82, (length >> 8) as u8, length as u8]),
    }
    out.extend_from_slice(body);
    out
}

const ECDSA_WITH_SHA256: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const EC_PUBLIC_KEY: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const PRIME256V1: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const COMMON_NAME: &[u8] = &[0x06, 0x03, 0x55, 0x04, 0x03];

/// A minimal X.509 v3 certificate for the key pair, signed by itself: a random serial, a random 16-hex-character
/// name (no product name in it), valid from yesterday for thirty years, no extensions — what rustls and webpki read.
/// The tests make their impostor's certificate the same way.
pub fn self_signed(pair: &EcdsaKeyPair, rng: &dyn SecureRandom) -> anyhow::Result<Vec<u8>> {
    let mut serial = [0u8; 16];
    rng.fill(&mut serial).map_err(|_| anyhow::anyhow!("no random serial"))?;
    // Positive and minimal: the top bit cleared, the first byte never zero.
    serial[0] = (serial[0] & 0x7f) | 0x40;
    let mut random = [0u8; 8];
    rng.fill(&mut random).map_err(|_| anyhow::anyhow!("no random name"))?;
    let common = hex::encode(random);
    let name = der(0x30, &der(0x31, &der(0x30, &[COMMON_NAME, &der(0x0c, common.as_bytes())].concat())));
    let algorithm = der(0x30, ECDSA_WITH_SHA256);
    let now = chrono::Utc::now();
    let from = (now - chrono::TimeDelta::days(1)).format("%y%m%d%H%M%SZ").to_string();
    let until = (now + chrono::TimeDelta::days(365 * 30)).format("%Y%m%d%H%M%SZ").to_string();
    let validity = der(0x30, &[der(0x17, from.as_bytes()), der(0x18, until.as_bytes())].concat());
    let point = pair.public_key().as_ref();
    let key_info = der(
        0x30,
        &[der(0x30, &[EC_PUBLIC_KEY, PRIME256V1].concat()), der(0x03, &[&[0u8][..], point].concat())].concat(),
    );
    let tbs = der(
        0x30,
        &[der(0xa0, &der(0x02, &[2])), der(0x02, &serial), algorithm.clone(), name.clone(), validity, name, key_info]
            .concat(),
    );
    let signature = pair.sign(rng, &tbs).map_err(|_| anyhow::anyhow!("the certificate is not signed"))?;
    Ok(der(0x30, &[tbs, algorithm, der(0x03, &[&[0u8][..], signature.as_ref()].concat())].concat()))
}

// ── The link port's listener ──

/// Counted places: connections or links, in all, per source and (links) per home; a place given back when its permit
/// goes. All three are counted under one lock: parallel takes never pass a limit together.
pub struct Limits {
    pub counts: Mutex<Counts>,
    in_all: usize,
    per_source: usize,
    per_client: usize,
}

#[derive(Default)]
pub struct Counts {
    pub all: usize,
    sources: HashMap<String, usize>,
    clients: HashMap<String, usize>,
}

fn count_in(places: &mut HashMap<String, usize>, key: &str) {
    *places.entry(key.to_string()).or_default() += 1;
}

fn count_out(places: &mut HashMap<String, usize>, key: &str) {
    if let Some(here) = places.get_mut(key) {
        *here = here.saturating_sub(1);
        if *here == 0 {
            places.remove(key);
        }
    }
}

impl Limits {
    pub fn new(in_all: usize, per_source: usize) -> Arc<Limits> {
        Limits::with_clients(in_all, per_source, usize::MAX)
    }

    pub fn with_clients(in_all: usize, per_source: usize, per_client: usize) -> Arc<Limits> {
        Arc::new(Limits { counts: Mutex::default(), in_all, per_source, per_client })
    }

    pub fn take(self: &Arc<Self>, source: &str) -> Option<Permit> {
        self.take_for(source, None)
    }

    /// A place for a source, and for a home when given.
    pub fn take_for(self: &Arc<Self>, source: &str, client: Option<&str>) -> Option<Permit> {
        let mut counts = locked(&self.counts);
        let here = counts.sources.get(source).copied().unwrap_or(0);
        let held = client.map_or(0, |client| counts.clients.get(client).copied().unwrap_or(0));
        if counts.all >= self.in_all || here >= self.per_source || held >= self.per_client {
            return None;
        }
        counts.all += 1;
        count_in(&mut counts.sources, source);
        if let Some(client) = client {
            count_in(&mut counts.clients, client);
        }
        Some(Permit { limits: self.clone(), source: source.to_string(), client: client.map(str::to_string) })
    }
}

/// A place taken among `Limits`.
pub struct Permit {
    limits: Arc<Limits>,
    source: String,
    client: Option<String>,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut counts = locked(&self.limits.counts);
        counts.all = counts.all.saturating_sub(1);
        count_out(&mut counts.sources, &self.source);
        if let Some(client) = &self.client {
            count_out(&mut counts.clients, client);
        }
    }
}

/// The time a link connection has to ask for its upgrade, from the end of its TLS handshake; and its place among the
/// connections, held until a link proves its key (from then on LINKS counts it) or a pairing socket ends.
pub struct Deadline {
    armed: AtomicBool,
    permit: Mutex<Option<Permit>>,
}

impl Deadline {
    /// The upgrade came in time.
    pub fn disarm(&self) {
        self.armed.store(false, Ordering::SeqCst);
    }

    /// The connection's place given back.
    pub fn release(&self) {
        locked(&self.permit).take();
    }
}

/// One connection of the link port: its TLS stream, and the deadline until its upgrade — reads and writes fail after it
/// unless the upgrade disarmed it — with its place.
pub struct LinkIo {
    stream: TlsStream<TcpStream>,
    deadline: Arc<Deadline>,
    expires: Pin<Box<Sleep>>,
    /// The address of this computer a device's direct call came to (our app's ALPN); none for a home's link.
    direct: Option<SocketAddr>,
}

impl LinkIo {
    /// The address of this computer a device's direct call came to; none for a home's link.
    pub fn direct(&self) -> Option<SocketAddr> {
        self.direct
    }

    /// The connection's deadline, which its upgrade disarms.
    pub fn deadline(&self) -> Arc<Deadline> {
        self.deadline.clone()
    }

    fn expired(&mut self, cx: &mut Context<'_>) -> bool {
        self.deadline.armed.load(Ordering::SeqCst) && self.expires.as_mut().poll(cx).is_ready()
    }
}

fn too_late() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "the link was not asked for in time")
}

impl AsyncRead for LinkIo {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.expired(cx) {
            return Poll::Ready(Err(too_late()));
        }
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for LinkIo {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if self.expired(cx) {
            return Poll::Ready(Err(too_late()));
        }
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// The link port's listener: TLS ended here, handshakes in parallel (at most 32, two from one source, the ClientHello
/// within 3 s and the whole within 10 s), every connection within the places of `Limits`. Dropped at shutdown, it frees
/// the port at once and drops the handshakes going on.
pub struct LinkListener {
    listener: TcpListener,
    /// The link's own TLS, for the homes this computer helps; none on a station's port, which takes devices only.
    tls: Option<Arc<ServerConfig>>,
    /// The hub's outside TLS for the devices' direct calls (`with_dial`); none: a home's link only.
    dial: Option<Arc<ServerConfig>>,
    handshakes: JoinSet<Option<(LinkIo, SocketAddr)>>,
    limits: Arc<Limits>,
    shaking: Arc<Limits>,
    /// From the TLS handshake's end to the upgrade, and for the TLS handshake (`TO_UPGRADE`, `HANDSHAKE`; tests
    /// shorten them).
    to_upgrade: Duration,
    handshake: Duration,
}

impl LinkListener {
    pub fn new(listener: TcpListener, tls: Arc<ServerConfig>, limits: Arc<Limits>) -> LinkListener {
        LinkListener::with(listener, Some(tls), None, limits)
    }

    /// A port for the devices' direct calls alone (a station's): any other ClientHello ends its connection.
    pub fn devices_only(listener: TcpListener, dial: Arc<ServerConfig>, limits: Arc<Limits>) -> LinkListener {
        LinkListener::with(listener, None, Some(dial), limits)
    }

    fn with(
        listener: TcpListener,
        tls: Option<Arc<ServerConfig>>,
        dial: Option<Arc<ServerConfig>>,
        limits: Arc<Limits>,
    ) -> LinkListener {
        LinkListener {
            listener,
            tls,
            dial,
            handshakes: JoinSet::new(),
            limits,
            shaking: Limits::new(HANDSHAKES, HANDSHAKES_PER_SOURCE),
            to_upgrade: TO_UPGRADE,
            handshake: HANDSHAKE,
        }
    }

    /// The devices' direct calls too (direct.rs): a ClientHello that offers our app's ALPN gets the hub's outside TLS.
    pub fn with_dial(mut self, dial: Arc<ServerConfig>) -> LinkListener {
        self.dial = Some(dial);
        self
    }

    /// For tests: shorter times to the TLS handshake and the upgrade.
    pub fn with_times(mut self, handshake: Duration, to_upgrade: Duration) -> LinkListener {
        self.handshake = handshake;
        self.to_upgrade = to_upgrade;
        self
    }
}

impl axum::serve::Listener for LinkListener {
    type Io = LinkIo;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (LinkIo, SocketAddr) {
        loop {
            tokio::select! {
                accepted = self.listener.accept() => match accepted {
                    Ok((tcp, address)) => {
                        let source = source_of(address.ip());
                        let Some(permit) = self.limits.take(&source) else { continue };
                        // Handshakes going on: a few sources holding silent sockets never take them all.
                        let Some(shaking) = self.shaking.take(&source) else { continue };
                        let (tls, handshake, to_upgrade) = (self.tls.clone(), self.handshake, self.to_upgrade);
                        let dial = self.dial.clone();
                        let accepted = Instant::now();
                        self.handshakes.spawn(async move {
                            let _ = tcp.set_nodelay(true);
                            let local = tcp.local_addr().unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)));
                            let hello = tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp);
                            let start = tokio::time::timeout(HELLO.min(handshake), hello).await.ok()?.ok()?;
                            // Our app's ALPN is a device's direct call: the hub's outside key, the devices' door.
                            let device = dial.filter(|_| {
                                start.client_hello().alpn().is_some_and(|mut protocols| {
                                    protocols.any(|protocol| protocol == APP_ALPN)
                                })
                            });
                            let direct = device.is_some().then_some(local);
                            let config = device.or(tls)?;
                            let stream =
                                tokio::time::timeout_at(accepted + handshake, start.into_stream(config)).await.ok()?.ok()?;
                            drop(shaking);
                            let deadline =
                                Arc::new(Deadline { armed: AtomicBool::new(true), permit: Mutex::new(Some(permit)) });
                            let expires = Box::pin(tokio::time::sleep(to_upgrade));
                            Some((LinkIo { stream, deadline, expires, direct }, address))
                        });
                    }
                    Err(error) => {
                        // As axum meets them: a connection's own error is nothing; running out of files waits a little.
                        if !matches!(
                            error.kind(),
                            io::ErrorKind::ConnectionRefused | io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset
                        ) {
                            tracing::warn!("link: accept: {error}");
                            tokio::time::sleep(Duration::from_secs(1)).await;
                        }
                    }
                },
                Some(done) = self.handshakes.join_next(), if !self.handshakes.is_empty() => {
                    if let Ok(Some(connection)) = done {
                        return connection;
                    }
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// The hub's outside TLS: its own key, kept as `outside:tls` (made the first time), TLS 1.3 only, `duowave/1` only.
pub fn outside_tls(secrets: &SecretsService) -> anyhow::Result<(Arc<ServerConfig>, [u8; 32])> {
    let identity = TlsIdentity::load_or_make_at(secrets, OUTSIDE_TLS)?;
    Ok((identity.server_config_with(vec![APP_ALPN.to_vec()])?, identity.fingerprint))
}

/// The soft limit of open files raised to 4096 (or the hard one): the desktop app starts with 256 on a Mac, and the
/// link's connections share them with the gateway's own.
pub fn raise_open_files() {
    #[cfg(unix)]
    {
        let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: plain system calls on a struct of our own.
        unsafe {
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 {
                let wanted = limit.rlim_max.min(4096);
                if limit.rlim_cur < wanted {
                    limit.rlim_cur = wanted;
                    libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
                }
            }
        }
    }
}

// ── Throttles ──

/// Failures per source within a window: a source with `limit` of them waits until they age out. At most `SOURCES`
/// sources are kept; the one failing longest ago goes first.
pub struct LinkThrottle {
    pub failures: Mutex<HashMap<String, VecDeque<Instant>>>,
    limit: usize,
    window: Duration,
}

impl LinkThrottle {
    pub fn new(limit: usize, window: Duration) -> LinkThrottle {
        LinkThrottle { failures: Mutex::new(HashMap::new()), limit, window }
    }

    pub fn blocked(&self, source: &str) -> bool {
        let now = Instant::now();
        let mut failures = locked(&self.failures);
        let Some(times) = failures.get_mut(source) else { return false };
        while times.front().is_some_and(|at| now.duration_since(*at) >= self.window) {
            times.pop_front();
        }
        if times.is_empty() {
            failures.remove(source);
            return false;
        }
        times.len() >= self.limit
    }

    pub fn fail(&self, source: &str) {
        let now = Instant::now();
        let mut failures = locked(&self.failures);
        let times = failures.entry(source.to_string()).or_default();
        times.push_back(now);
        while times.len() > self.limit {
            times.pop_front();
        }
        if failures.len() > SOURCES {
            let oldest =
                failures.iter().min_by_key(|(_, times)| times.back().copied()).map(|(source, _)| source.clone());
            if let Some(oldest) = oldest {
                failures.remove(&oldest);
            }
        }
    }

    pub fn sources(&self) -> usize {
        locked(&self.failures).len()
    }
}

/// axum's socket as the link's two halves.
pub fn axum_wire(socket: WebSocket) -> (WireSink, WireStream) {
    let (sink, stream) = socket.split();
    let sink = sink.sink_map_err(|_| ()).with(|wire: Wire| {
        futures::future::ready(Ok(match wire {
            Wire::Text(text) => Message::Text(text.into()),
            Wire::Binary(bytes) => Message::Binary(bytes),
            Wire::Ping(bytes) => Message::Ping(bytes),
            Wire::Pong(bytes) => Message::Pong(bytes),
            Wire::Close(code, reason) => Message::Close(Some(CloseFrame { code, reason: reason.into() })),
        }))
    });
    let stream = stream.take_while(|item| futures::future::ready(item.is_ok())).filter_map(|item| {
        futures::future::ready(item.ok().map(|message| match message {
            Message::Text(text) => Wire::Text(text.to_string()),
            Message::Binary(bytes) => Wire::Binary(bytes),
            Message::Ping(bytes) => Wire::Ping(bytes),
            Message::Pong(bytes) => Wire::Pong(bytes),
            Message::Close(frame) => match frame {
                Some(frame) => Wire::Close(frame.code, frame.reason.to_string()),
                None => Wire::Close(1005, String::new()),
            },
        }))
    });
    (Box::pin(sink), Box::pin(stream))
}
