//! DuoWave's end of the machine's door (vsock port 7781; inside the machine 127.0.0.1:7781, agent-box/init): the model
//! (`/agent/v1/…`, crates/duowave-apps/src/mcp/agent_model.rs) and the home line (`/mcp/home`), forwarded to this
//! gateway with the built-in agent's own key. The machine holds no key: the line itself says who is calling. The
//! Workshop's bench (`/mcp/workshop`) too, while the agent's key carries the right to build there. Any other path is
//! not this door's.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use futures::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// Headers that belong to one hop, never forwarded.
const HOP: [HeaderName; 6] = [
    header::HOST,
    header::AUTHORIZATION,
    header::CONNECTION,
    header::TRANSFER_ENCODING,
    header::CONTENT_LENGTH,
    header::UPGRADE,
];

/// The door: where this gateway listens, and the key the built-in agent got when it was connected.
pub struct Door {
    client: reqwest::Client,
    base: String,
    key: RwLock<Option<String>>,
    /// The agent's key may build in the Workshop: the bench is open through the door.
    builds: AtomicBool,
}

impl Door {
    /// The door to the gateway at `port` on this computer's loopback.
    pub fn new(port: u16) -> Arc<Door> {
        // A model's answer streams for minutes: no total timeout, only the connection's own.
        let client = crate::utils::http::client_builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .expect("the HTTP client builds");
        Arc::new(Door {
            client,
            base: format!("http://127.0.0.1:{port}"),
            key: RwLock::new(None),
            builds: AtomicBool::new(false),
        })
    }

    /// The built-in agent's key of the home line: set when it is connected, gone when it is removed.
    pub fn set_key(&self, key: Option<String>) {
        *self.key.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = key;
    }

    fn key(&self) -> Option<String> {
        self.key.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Whether the agent's key builds in the Workshop: set with a key that carries `agent.build`, off with no key.
    pub fn set_builds(&self, builds: bool) {
        self.builds.store(builds, Ordering::Relaxed);
    }

    fn builds(&self) -> bool {
        self.builds.load(Ordering::Relaxed)
    }
}

/// The paths the machine may reach through the door; the Workshop's bench only while the agent builds.
pub fn allowed(path: &str, builds: bool) -> bool {
    path.starts_with("/agent/v1/")
        || path == "/mcp/home"
        || path.starts_with("/mcp/home/")
        || (builds && (path == "/mcp/workshop" || path.starts_with("/mcp/workshop/")))
}

/// The door as a router, for the machine's connections on its port.
pub fn router(door: Arc<Door>) -> Router {
    Router::new().fallback(forward).with_state(door)
}

async fn forward(State(door): State<Arc<Door>>, request: Request) -> Response {
    let path = request.uri().path().to_string();
    if !allowed(&path, door.builds()) {
        return (StatusCode::NOT_FOUND, "not this door's").into_response();
    }
    let Some(key) = door.key() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "the agent is not connected yet").into_response();
    };
    let target = request.uri().path_and_query().map(|value| value.as_str().to_string()).unwrap_or(path);
    let mut outgoing = door.client.request(request.method().clone(), format!("{}{target}", door.base));
    for (name, value) in request.headers() {
        if !HOP.contains(name) {
            outgoing = outgoing.header(name, value);
        }
    }
    let body = request.into_body().into_data_stream().map_err(std::io::Error::other);
    let answer = match outgoing.bearer_auth(key).body(reqwest::Body::wrap_stream(body)).send().await {
        Ok(answer) => answer,
        Err(error) => {
            tracing::warn!(target: "own_agent", "the door did not reach the gateway: {error}");
            return (StatusCode::BAD_GATEWAY, "the gateway did not answer").into_response();
        }
    };
    let mut response = Response::builder().status(answer.status());
    for (name, value) in answer.headers() {
        if !HOP.contains(name) {
            response = response.header(name, value);
        }
    }
    response.body(Body::from_stream(answer.bytes_stream())).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

/// The machine's connections to one of DuoWave's ports, as a listener `axum::serve` takes.
pub struct Incoming<S> {
    rx: mpsc::UnboundedReceiver<S>,
}

impl<S> Incoming<S> {
    pub fn new(rx: mpsc::UnboundedReceiver<S>) -> Incoming<S> {
        Incoming { rx }
    }
}

impl<S> axum::serve::Listener for Incoming<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Io = S;
    type Addr = ();

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.rx.recv().await {
            Some(stream) => (stream, ()),
            // The machine is gone: no more connections, ever.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::any;
    use tower::ServiceExt;

    /// A gateway that says what it got.
    async fn gateway() -> u16 {
        let app = Router::new().route(
            "/{*path}",
            any(|request: Request| async move {
                let auth = request
                    .headers()
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let path = request.uri().to_string();
                let body = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
                format!("{path}|{auth}|{}", String::from_utf8_lossy(&body))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        port
    }

    async fn call(door: &Arc<Door>, path: &str, body: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .method("POST")
            .uri(path)
            .header(header::AUTHORIZATION, "Bearer duowave")
            .body(Body::from(body.to_string()))
            .unwrap();
        let answer = router(door.clone()).oneshot(request).await.unwrap();
        let status = answer.status();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap();
        (status, String::from_utf8_lossy(&body).to_string())
    }

    #[tokio::test]
    async fn the_door_adds_the_agents_key_and_lets_only_its_paths_through() {
        let door = Door::new(gateway().await);
        let (status, _) = call(&door, "/agent/v1/models", "").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "no key before the agent is connected");
        door.set_key(Some("vgw_agent".into()));
        let (status, said) = call(&door, "/agent/v1/chat/completions?x=1", "{\"stream\":true}").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            said, "/agent/v1/chat/completions?x=1|Bearer vgw_agent|{\"stream\":true}",
            "the machine's own key is replaced"
        );
        let (status, said) = call(&door, "/mcp/home", "{}").await;
        assert_eq!((status, said.as_str()), (StatusCode::OK, "/mcp/home|Bearer vgw_agent|{}"));
        for elsewhere in ["/api/v1/secrets", "/agent/v2/x", "/mcp/homeland", "/", "/mcp/workshop"] {
            assert_eq!(call(&door, elsewhere, "").await.0, StatusCode::NOT_FOUND, "{elsewhere}");
        }
        // The bench only while the agent's key builds.
        door.set_builds(true);
        let (status, said) = call(&door, "/mcp/workshop", "{}").await;
        assert_eq!((status, said.as_str()), (StatusCode::OK, "/mcp/workshop|Bearer vgw_agent|{}"));
        assert_eq!(call(&door, "/mcp/workshopping", "").await.0, StatusCode::NOT_FOUND);
        door.set_builds(false);
        assert_eq!(call(&door, "/mcp/workshop", "{}").await.0, StatusCode::NOT_FOUND);
    }

    #[test]
    fn names_its_paths() {
        for builds in [false, true] {
            assert!(
                allowed("/agent/v1/chat/completions", builds)
                    && allowed("/mcp/home", builds)
                    && allowed("/mcp/home/stream", builds)
            );
            assert!(
                !allowed("/agent/v1", builds)
                    && !allowed("/mcp/plugins", builds)
                    && !allowed("/api/v1/agent-links", builds)
                    && !allowed("/mcp/workshops", builds)
            );
            assert_eq!(allowed("/mcp/workshop", builds), builds);
            assert_eq!(allowed("/mcp/workshop/x", builds), builds);
        }
    }
}
