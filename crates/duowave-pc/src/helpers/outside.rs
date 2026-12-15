//! The panel from outside the home (docs/plans/self-host-stage3.md, 2.3): the pipes of the home's relay
//! (duowave-home, helpers/pipes.rs) served by the same router as the panel at home. A `tls` pipe is our app's own TLS,
//! ended here with the hub's outside key (`outside:tls`: TLS 1.3, ALPN `duowave/1`); an `http` pipe is a browser's,
//! whose TLS the relay ended with the zone's certificate (`edge`). Every request carries `RelayOrigin`, put there by
//! this listener, never read from a header: its caller is outside the home before anything else
//! (duowave-base, platform/http/caller.rs), and only the home's outside name is let in (security.rs).
//!
//! A computer's part only: a station carries no outside panel (its memory), and its links never ask for pipes.

use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::extract::ConnectInfo;
use axum::middleware::AddExtension;
use axum::Router;
use rustls::ServerConfig;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio_rustls::server::TlsStream;
use tokio_util::either::Either;
use tower::Layer;

use super::link_serve::TlsIdentity;
use super::pipes::{Pipe, PipeInfo, PipeKind, PipeStream, Why};
use crate::platform::http::caller::RelayOrigin;
use crate::secrets::SecretsService;

/// Our apps' ALPN through the relay: the panel's HTTP inside the hub's own TLS.
pub const APP_ALPN: &[u8] = b"duowave/1";
/// The hub's outside key. Not the device's own (`OWN_SECRETS`): it moves with the home, so our apps' pins hold.
pub const OUTSIDE_TLS: &str = "outside:tls";
/// Pipes waiting for the listener: one more is refused with `busy` (the door's `try_send`).
pub const WAITING: usize = 16;
/// A `tls` pipe's ClientHello within this, its whole handshake within `HANDSHAKE`.
const HELLO: Duration = Duration::from_secs(3);
const HANDSHAKE: Duration = Duration::from_secs(10);
/// TLS handshakes at once; one more pipe is refused with `busy`.
const HANDSHAKES: usize = 32;

/// A pipe as it is served: the browser's bytes as they came (`http`), or our app's inside the hub's TLS.
pub type OutsideIo = Either<PipeStream, TlsStream<PipeStream>>;

/// The hub's outside TLS: its own key, kept as `outside:tls` (made the first time), TLS 1.3 only, `duowave/1` only.
pub fn outside_tls(secrets: &SecretsService) -> anyhow::Result<(Arc<ServerConfig>, [u8; 32])> {
    let identity = TlsIdentity::load_or_make_at(secrets, OUTSIDE_TLS)?;
    Ok((identity.server_config_with(vec![APP_ALPN.to_vec()])?, identity.fingerprint))
}

/// The relay's pipes as an `axum::serve` listener: an `http` pipe at once, a `tls` one once its handshake ended —
/// handshakes in parallel, `HANDSHAKES` at most. Dropped at the stop, it drops the handshakes going on.
pub struct OutsideListener {
    pipes: mpsc::Receiver<Pipe>,
    closed: bool,
    tls: Arc<ServerConfig>,
    handshakes: JoinSet<Option<(OutsideIo, RelayOrigin)>>,
}

impl OutsideListener {
    pub fn new(pipes: mpsc::Receiver<Pipe>, tls: Arc<ServerConfig>) -> OutsideListener {
        OutsideListener { pipes, closed: false, tls, handshakes: JoinSet::new() }
    }
}

/// What a request in the pipe carries: the relay's word on its client, and who ended its TLS.
fn origin(info: &PipeInfo, edge: bool) -> RelayOrigin {
    RelayOrigin { entry: info.entry.clone(), from: info.from, edge, names: info.names.clone() }
}

/// A `tls` pipe's handshake: `duowave/1` with the hub's outside key; `acme-tls/1` (2.4, `through`) and anything else
/// is `off` in stage 3. A ClientHello that does not come in time, or a handshake that fails, drops the pipe (`gone`).
async fn handshake(stream: PipeStream, info: PipeInfo, tls: Arc<ServerConfig>) -> Option<(OutsideIo, RelayOrigin)> {
    let handle = stream.handle();
    let started = tokio::time::Instant::now();
    let hello = tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), stream);
    let start = tokio::time::timeout(HELLO, hello).await.ok()?.ok()?;
    let ours = start.client_hello().alpn().is_some_and(|mut protocols| protocols.any(|protocol| protocol == APP_ALPN));
    if !ours {
        handle.reset(Why::Off);
        return None;
    }
    let stream = tokio::time::timeout_at(started + HANDSHAKE, start.into_stream(tls)).await.ok()?.ok()?;
    Some((Either::Right(stream), origin(&info, false)))
}

impl axum::serve::Listener for OutsideListener {
    type Io = OutsideIo;
    type Addr = RelayOrigin;

    async fn accept(&mut self) -> (OutsideIo, RelayOrigin) {
        loop {
            tokio::select! {
                pipe = self.pipes.recv(), if !self.closed => match pipe {
                    Some(Pipe { stream, info }) => match info.kind {
                        PipeKind::Http => return (Either::Left(stream), origin(&info, true)),
                        PipeKind::Tls if self.handshakes.len() >= HANDSHAKES => stream.handle().reset(Why::Busy),
                        PipeKind::Tls => {
                            self.handshakes.spawn(handshake(stream, info, self.tls.clone()));
                        }
                    },
                    // The helpers are gone: no pipe comes any more.
                    None => self.closed = true,
                },
                Some(done) = self.handshakes.join_next(), if !self.handshakes.is_empty() => {
                    if let Ok(Some(connection)) = done {
                        return connection;
                    }
                }
                else => std::future::pending::<()>().await,
            }
        }
    }

    fn local_addr(&self) -> io::Result<RelayOrigin> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "the relay's pipes have no address of their own"))
    }
}

/// The router a pipe's requests go to: with the client's origin, and a socket address that is neither this computer
/// nor the home, for the routes that read the socket's (as a helper's own requests over its link have).
pub type OutsideRouter = AddExtension<AddExtension<Router, ConnectInfo<SocketAddr>>, RelayOrigin>;

/// Per pipe: the gateway's router with the pipe's origin.
#[derive(Clone)]
pub struct OutsideService {
    router: Router,
}

impl<'a> tower::Service<axum::serve::IncomingStream<'a, OutsideListener>> for OutsideService {
    type Response = OutsideRouter;
    type Error = Infallible;
    type Future = std::future::Ready<Result<OutsideRouter, Infallible>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, stream: axum::serve::IncomingStream<'a, OutsideListener>) -> Self::Future {
        let nowhere = axum::Extension(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0)))).layer(self.router.clone());
        std::future::ready(Ok(axum::Extension(stream.remote_addr().clone()).layer(nowhere)))
    }
}

/// Serves the relay's pipes with `router` until `stop`, as the main port is served.
pub async fn serve(
    router: Router,
    pipes: mpsc::Receiver<Pipe>,
    tls: Arc<ServerConfig>,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    axum::serve(OutsideListener::new(pipes, tls), OutsideService { router }).with_graceful_shutdown(stop).await
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
