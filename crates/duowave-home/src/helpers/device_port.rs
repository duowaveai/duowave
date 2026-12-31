//! The devices' port of a station hub: a phone at home calls the station straight (dial_in.rs, direct.rs), as it calls a
//! computer's link port (link_serve.rs, duowave-pc). The station helps no home over the link, so this port ends TLS with
//! the hub's outside key only and serves nothing but the devices' door. No relay and no panel from outside here: the
//! station has no memory for them.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use axum::extract::ConnectInfo;
use axum::Router;
use tokio::net::TcpListener;

use super::dial_in::{direct_router, DialIn, Listens};
use super::direct::DirectCall;
use super::link_port::{locked, outside_tls, Limits, LinkListener};
use crate::secrets::SecretsService;

/// Connections to the port, in all and from one source: a household's phones, each with one call and a try to call again.
const CONNECTIONS: usize = 16;
const CONNECTIONS_PER_SOURCE: usize = 8;

/// Where the devices' port listens; none before it is bound.
#[derive(Clone, Default)]
pub struct DevicePort(Arc<Mutex<Option<SocketAddr>>>);

impl DevicePort {
    /// What the devices' door asks (`DialIn::new`).
    pub fn listens(&self) -> Listens {
        let at = self.0.clone();
        Arc::new(move || *locked(&at))
    }

    /// The port beside the main one, on the same address. A port taken, or no outside key, is logged: the gateway serves
    /// without it, and no phone is offered a way here.
    pub async fn bind(&self, secrets: &SecretsService, main: &TcpListener, port: Option<u16>) -> Option<LinkListener> {
        let ip = main.local_addr().ok()?.ip();
        let listener = match TcpListener::bind((ip, port?)).await {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!("devices: the port is not free, phones cannot call: {error}");
                return None;
            }
        };
        let tls = match outside_tls(secrets) {
            Ok((tls, _)) => tls,
            Err(error) => {
                tracing::warn!("devices: the hub's outside key is not there, phones cannot call: {error}");
                return None;
            }
        };
        let at = listener.local_addr().ok()?;
        *locked(&self.0) = Some(at);
        tracing::info!("devices: listening on port {} (TLS)", at.port());
        Some(LinkListener::devices_only(listener, tls, Limits::new(CONNECTIONS, CONNECTIONS_PER_SOURCE)))
    }
}

/// Per connection: the devices' door with where the call came from and to, and its deadline.
#[derive(Clone)]
struct DeviceService(Router);

impl<'a> tower::Service<axum::serve::IncomingStream<'a, LinkListener>> for DeviceService {
    type Response = Router;
    type Error = Infallible;
    type Future = std::future::Ready<Result<Router, Infallible>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, stream: axum::serve::IncomingStream<'a, LinkListener>) -> Self::Future {
        let from = *stream.remote_addr();
        let local = stream.io().direct().unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));
        let door = self.0.clone().layer(axum::Extension(DirectCall { from, local }));
        let door = door.layer(axum::Extension(ConnectInfo(from))).layer(axum::Extension(stream.io().deadline()));
        std::future::ready(Ok(door))
    }
}

/// The devices' port served until `stop`.
pub async fn serve(
    dial: Arc<DialIn>,
    listener: LinkListener,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, DeviceService(direct_router(dial))).with_graceful_shutdown(stop).await
}
