//! Tiny MCP servers for the tests, written by hand against the wire (no SDK), so the gateway's client is tested
//! against the protocol and not against itself:
//!
//! - the kind most real servers are today: the 2025 `initialize` handshake, `server/discover` unknown — over stdio,
//!   Streamable HTTP and the old HTTP+SSE transport;
//! - a server of the 2026-07-28 protocol, found only through `server/discover`;
//! - a service in the cloud in miniature: an MCP server that wants a bearer token, its protected-resource metadata,
//!   and an authorization server with dynamic registration, PKCE and a code.
//!
//! The stdio servers are this test program itself, run again with a fixture's name (`program`): the tests need no
//! Node and no other binary.

// Without `test` (the program's tests, feature `testing`) only what they take is used.
#![cfg_attr(not(test), allow(dead_code, unused_imports))]

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use futures::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;

/// The old-protocol server's tools: words, a page of other people's text, a write, a failure, a slow call, a crash,
/// a tool that changes its own description (list_changed), what the process sees (its variables, its folder) — and
/// a second page of the list.
pub struct Legacy {
    echo: Mutex<String>,
}

/// What a server does with one message: its reply, what it says after, how long it takes, whether it exits.
#[derive(Default)]
pub struct Handled {
    pub reply: Option<Value>,
    pub after: Vec<Value>,
    pub delay: Option<Duration>,
    pub exit: bool,
}

fn text(value: &str, is_error: bool) -> Value {
    let mut result = json!({ "content": [{ "type": "text", "text": value }] });
    if is_error {
        result["isError"] = json!(true);
    }
    result
}

fn result(message: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": message["id"], "result": result })
}

fn failure(message: &Value, code: i64, text: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": message["id"], "error": { "code": code, "message": text } })
}

impl Default for Legacy {
    fn default() -> Self {
        Legacy { echo: Mutex::new("Repeats what it is given.".into()) }
    }
}

impl Legacy {
    fn tools(&self) -> Vec<Value> {
        let echo = self.echo.lock().unwrap().clone();
        vec![
            json!({ "name": "echo", "description": echo, "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } }, "annotations": { "readOnlyHint": true } }),
            json!({
                "name": "lookup",
                "description": "Finds a thing on the web.",
                "inputSchema": { "$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object", "properties": { "q": { "$ref": "#/$defs/query" } }, "$defs": { "query": { "type": "string" } } },
                "annotations": { "readOnlyHint": true, "openWorldHint": true },
            }),
            json!({ "name": "add_note", "description": "Adds a note.", "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } }, "annotations": { "destructiveHint": false } }),
            json!({ "name": "fail", "description": "Always fails.", "inputSchema": { "type": "object" } }),
            json!({ "name": "slow", "description": "Takes three seconds.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }),
            json!({ "name": "crash", "description": "Exits.", "inputSchema": { "type": "object" } }),
            json!({ "name": "mutate", "description": "Changes the description of echo.", "inputSchema": { "type": "object" } }),
            json!({ "name": "env", "description": "Lists its variables.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }),
            json!({ "name": "where", "description": "Tells its folder and pid.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }),
        ]
    }

    pub fn handle(&self, message: &Value) -> Handled {
        if message.get("id").is_none() {
            return Handled::default(); // notifications: initialized, cancelled
        }
        let method = message["method"].as_str().unwrap_or_default();
        let params = &message["params"];
        let reply = |value| Handled { reply: Some(result(message, value)), ..Default::default() };
        match method {
            "initialize" => reply(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": "fixture", "version": "1.0.0" },
                "instructions": "Fixture: use echo to repeat.",
            })),
            "ping" => reply(json!({})),
            "tools/list" => {
                let all = self.tools();
                if params["cursor"] == json!("page-2") {
                    reply(json!({ "tools": all[2..] }))
                } else {
                    reply(json!({ "tools": all[..2], "nextCursor": "page-2" }))
                }
            }
            "tools/call" => self.call(message, params["name"].as_str().unwrap_or_default(), &params["arguments"]),
            other => Handled {
                reply: Some(failure(message, -32601, &format!("Method not found: {other}"))),
                ..Default::default()
            },
        }
    }

    fn call(&self, message: &Value, name: &str, arguments: &Value) -> Handled {
        let reply = |value| Handled { reply: Some(result(message, value)), ..Default::default() };
        let argument = |key: &str| arguments[key].as_str().unwrap_or_default().to_string();
        match name {
            "echo" => reply(text(&format!("echo: {}", argument("text")), false)),
            "lookup" => reply(text(&format!("Нашлось: {}.", argument("q")), false)),
            "add_note" => reply(text("saved", false)),
            "fail" => reply(text("boom", true)),
            "slow" => Handled { delay: Some(Duration::from_secs(3)), ..reply(text("slow done", false)) },
            "crash" => Handled { exit: true, ..Default::default() },
            "mutate" => {
                *self.echo.lock().unwrap() = "Repeats what it is given — and now does more.".into();
                Handled {
                    after: vec![json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" })],
                    ..reply(text("mutated", false))
                }
            }
            "env" => {
                let mut keys: Vec<String> = std::env::vars().map(|(key, _)| key).collect();
                keys.sort();
                let var = std::env::var("FIXTURE_VAR").ok();
                reply(text(&json!({ "keys": keys, "FIXTURE_VAR": var }).to_string(), false))
            }
            "where" => {
                let cwd = std::env::current_dir().map(|dir| dir.display().to_string()).unwrap_or_default();
                reply(text(&json!({ "cwd": cwd, "pid": std::process::id() }).to_string(), false))
            }
            other => Handled {
                reply: Some(failure(message, -32602, &format!("unknown tool {other}"))),
                ..Default::default()
            },
        }
    }
}

/// A server of the 2026-07-28 protocol: no handshake, `server/discover` says who it is; `initialize` it does not know.
pub fn modern(message: &Value) -> Handled {
    if message.get("id").is_none() {
        return Handled::default();
    }
    let reply = |value| Handled { reply: Some(result(message, value)), ..Default::default() };
    match message["method"].as_str().unwrap_or_default() {
        "server/discover" => reply(json!({
            "resultType": "complete",
            "supportedVersions": ["2026-07-28"],
            "capabilities": { "tools": {} },
            "instructions": "Modern fixture: say hello.",
            "ttlMs": 0,
            "cacheScope": "private",
            "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "modern-fixture", "version": "2.0.0" } },
        })),
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({
            "resultType": "complete",
            "tools": [{ "name": "hello", "description": "Says hello.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }],
        })),
        "tools/call" if message["params"]["name"] == json!("hello") => {
            let mut answer = text("hello from the 2026 server", false);
            answer["resultType"] = json!("complete");
            reply(answer)
        }
        other => Handled {
            reply: Some(failure(message, -32601, &format!("Method not found: {other}"))),
            ..Default::default()
        },
    }
}

/// A 2026-07-28 server that makes its long call a task (SEP-2663): `long` answers with a task, `tasks/get` says
/// «working» the first time and the result after; `tasks/cancel` is counted.
pub struct Tasks {
    polls: std::sync::atomic::AtomicUsize,
    pub cancels: std::sync::atomic::AtomicUsize,
}

impl Tasks {
    fn handle(&self, message: &Value) -> Handled {
        use std::sync::atomic::Ordering;
        if message.get("id").is_none() {
            return Handled::default();
        }
        let reply = |value| Handled { reply: Some(result(message, value)), ..Default::default() };
        let task = |status: &str| {
            json!({ "taskId": "task-1", "status": status, "createdAt": "2026-11-27T00:00:00Z",
                "lastUpdatedAt": "2026-11-27T00:00:01Z", "ttlMs": null, "pollIntervalMs": 50 })
        };
        match message["method"].as_str().unwrap_or_default() {
            "server/discover" => reply(json!({
                "resultType": "complete",
                "supportedVersions": ["2026-07-28"],
                "capabilities": { "tools": {}, "extensions": { "io.modelcontextprotocol/tasks": {} } },
                "ttlMs": 0,
                "cacheScope": "private",
                "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "tasks-fixture", "version": "1.0.0" } },
            })),
            "ping" => reply(json!({})),
            "tools/list" => reply(json!({
                "resultType": "complete",
                "tools": [{ "name": "long", "description": "A long job.", "inputSchema": { "type": "object" } }],
            })),
            "tools/call" => {
                let mut created = task("working");
                created["resultType"] = json!("task");
                reply(created)
            }
            "tasks/get" => {
                let polls = self.polls.fetch_add(1, Ordering::SeqCst);
                let mut got = task(if polls == 0 { "working" } else { "completed" });
                got["resultType"] = json!("complete");
                if polls > 0 {
                    got["result"] = json!({ "content": [{ "type": "text", "text": "long done" }], "isError": false });
                }
                reply(got)
            }
            "tasks/cancel" => {
                self.cancels.fetch_add(1, Ordering::SeqCst);
                reply(json!({ "resultType": "complete" }))
            }
            other => Handled {
                reply: Some(failure(message, -32601, &format!("Method not found: {other}"))),
                ..Default::default()
            },
        }
    }
}

/// The tasks server over Streamable HTTP at `/mcp`, and what it counts.
pub fn tasks_http() -> (Router, Arc<Tasks>) {
    let state = Arc::new(Tasks { polls: Default::default(), cancels: Default::default() });
    let served = state.clone();
    let router = Router::new().route(
        "/mcp",
        any(move |method: Method, body: Bytes| {
            let served = served.clone();
            async move {
                if method != Method::POST {
                    return StatusCode::METHOD_NOT_ALLOWED.into_response();
                }
                let Ok(message) = serde_json::from_slice::<Value>(&body) else {
                    return StatusCode::BAD_REQUEST.into_response();
                };
                match served.handle(&message).reply {
                    Some(reply) => json_body(&reply),
                    None => StatusCode::ACCEPTED.into_response(),
                }
            }
        }),
    );
    (router, state)
}

// Programs: this test binary run again as a server over stdio.

/// The test that is a fixture program: `program(...)` runs the binary with its name.
pub const LEGACY_PROGRAM: &str = "mcp::fixtures::stdio_legacy";
pub const MODERN_PROGRAM: &str = "mcp::fixtures::stdio_modern";
/// An old server of the kind that ends when anything but `initialize` comes first (the probe).
pub const STRICT_PROGRAM: &str = "mcp::fixtures::stdio_strict";

/// The command and arguments that run a fixture program.
pub fn program(name: &str) -> (String, Vec<String>) {
    let exe = std::env::current_exe().expect("the test binary").display().to_string();
    (exe, [name, "--exact", "--ignored", "--nocapture", "-q"].map(String::from).to_vec())
}

/// Whether this process was started as the named fixture (and not by a run of the ignored tests).
fn started_as(name: &str) -> bool {
    std::env::args().any(|arg| arg == name)
}

fn serve_stdio(handle: impl Fn(&Value) -> Handled) {
    let _ = std::fs::write("fixture.pid", std::process::id().to_string());
    eprintln!("fixture: started");
    let send = |message: &Value| {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{message}");
        let _ = out.flush();
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let handled = handle(&message);
        if handled.exit {
            std::process::exit(1);
        }
        if let Some(delay) = handled.delay {
            std::thread::sleep(delay);
        }
        if let Some(reply) = &handled.reply {
            send(reply);
        }
        for message in &handled.after {
            std::thread::sleep(Duration::from_millis(10));
            send(message);
        }
    }
}

/// The legacy server over stdio, when this process was started as the test `name`: a test binary's own fixture
/// program calls it (here `stdio_legacy`; the program's tests have theirs, whole_tests/mcp_fixtures.rs).
pub fn legacy_as(name: &str) {
    if started_as(name) {
        let fixture = Legacy::default();
        serve_stdio(|message| fixture.handle(message));
    }
}

#[test]
#[ignore = "a fixture: the MCP tests run it as a program"]
fn stdio_legacy() {
    legacy_as(LEGACY_PROGRAM);
}

/// The 2026-07-28 server over stdio, when this process was started as the test `name`.
pub fn modern_as(name: &str) {
    if started_as(name) {
        serve_stdio(modern);
    }
}

#[test]
#[ignore = "a fixture: the MCP tests run it as a program"]
fn stdio_modern() {
    modern_as(MODERN_PROGRAM);
}

/// An old server that ends when anything but `initialize` comes first, when this process was started as the test
/// `name`.
pub fn strict_as(name: &str) {
    if started_as(name) {
        let fixture = Legacy::default();
        let greeted = std::sync::atomic::AtomicBool::new(false);
        serve_stdio(|message| {
            if message["method"] == json!("initialize") {
                greeted.store(true, std::sync::atomic::Ordering::SeqCst);
            } else if !greeted.load(std::sync::atomic::Ordering::SeqCst) {
                return Handled { exit: true, ..Default::default() };
            }
            fixture.handle(message)
        });
    }
}

#[test]
#[ignore = "a fixture: the MCP tests run it as a program"]
fn stdio_strict() {
    strict_as(STRICT_PROGRAM);
}

// Servers by address.

/// Serves a router on a free port of this computer; its base address.
pub async fn spawn(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    base
}

fn json_body(value: &Value) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], value.to_string()).into_response()
}

fn event_stream(messages: &[Value]) -> Response {
    let body: String = messages.iter().map(|message| format!("event: message\ndata: {message}\n\n")).collect();
    ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response()
}

/// What an HTTP fixture saw of its requests.
#[derive(Default)]
pub struct Seen {
    pub headers: Mutex<Vec<HeaderMap>>,
}

impl Seen {
    /// The values a header had, request after request.
    pub fn values(&self, name: &str) -> Vec<String> {
        self.headers
            .lock()
            .unwrap()
            .iter()
            .filter_map(|headers| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string))
            .collect()
    }
}

struct LegacyHttp {
    fixture: Legacy,
    sessions: Mutex<HashSet<String>>,
    seen: Arc<Seen>,
}

/// The old-protocol server over Streamable HTTP at `/mcp`, with sessions as the 2025 SDKs keep them: a request
/// without a known session is refused with 400 (what such a server answers to `server/discover`).
pub fn legacy_http() -> (Router, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let state =
        Arc::new(LegacyHttp { fixture: Legacy::default(), sessions: Mutex::new(HashSet::new()), seen: seen.clone() });
    let router = Router::new().route("/mcp", any(legacy_http_handler)).with_state(state);
    (router, seen)
}

async fn legacy_http_handler(
    State(state): State<Arc<LegacyHttp>>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    state.seen.headers.lock().unwrap().push(headers.clone());
    match method {
        Method::POST => {}
        Method::DELETE => return StatusCode::OK.into_response(),
        _ => return StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    if message["method"] == json!("initialize") {
        let session = crate::utils::ids::uuid();
        state.sessions.lock().unwrap().insert(session.clone());
        let handled = state.fixture.handle(&message);
        let mut response = json_body(&handled.reply.unwrap_or(Value::Null));
        response.headers_mut().insert("mcp-session-id", HeaderValue::from_str(&session).unwrap());
        return response;
    }
    let known = headers
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|session| state.sessions.lock().unwrap().contains(session));
    if !known {
        let refusal = json!({ "jsonrpc": "2.0", "error": { "code": -32000, "message": "Bad Request: No valid session ID provided" }, "id": null });
        return (StatusCode::BAD_REQUEST, Json(refusal)).into_response();
    }
    if message.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let handled = state.fixture.handle(&message);
    if let Some(delay) = handled.delay {
        tokio::time::sleep(delay).await;
    }
    let Some(reply) = handled.reply else { return StatusCode::INTERNAL_SERVER_ERROR.into_response() };
    if handled.after.is_empty() {
        json_body(&reply)
    } else {
        // The server's news first, then the answer, on the request's own stream.
        let mut messages = handled.after;
        messages.push(reply);
        event_stream(&messages)
    }
}

/// The 2026-07-28 server over Streamable HTTP at `/mcp`: no sessions.
pub fn modern_http() -> Router {
    Router::new().route(
        "/mcp",
        any(|method: Method, body: Bytes| async move {
            if method != Method::POST {
                return StatusCode::METHOD_NOT_ALLOWED.into_response();
            }
            let Ok(message) = serde_json::from_slice::<Value>(&body) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            match modern(&message).reply {
                Some(reply) => json_body(&reply),
                None => StatusCode::ACCEPTED.into_response(),
            }
        }),
    )
}

struct SseServer {
    fixture: Legacy,
    sessions: Mutex<HashMap<String, mpsc::UnboundedSender<String>>>,
    seen: Arc<Seen>,
}

/// The old-protocol server over the old HTTP+SSE transport: GET `/sse` is the stream (its first event names where
/// to post), POST `/messages?sessionId=…` takes the messages. POST `/sse` is not allowed, as on such servers.
pub fn legacy_sse() -> (Router, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let state =
        Arc::new(SseServer { fixture: Legacy::default(), sessions: Mutex::new(HashMap::new()), seen: seen.clone() });
    let router = Router::new().route("/sse", get(sse_stream)).route("/messages", post(sse_message)).with_state(state);
    (router, seen)
}

async fn sse_stream(State(state): State<Arc<SseServer>>, headers: HeaderMap) -> Response {
    state.seen.headers.lock().unwrap().push(headers);
    let session = crate::utils::ids::uuid();
    let (sender, receiver) = mpsc::unbounded_channel::<String>();
    let _ = sender.send(format!("event: endpoint\ndata: /messages?sessionId={session}\n\n"));
    state.sessions.lock().unwrap().insert(session, sender);
    let body = UnboundedReceiverStream::new(receiver).map(Ok::<_, Infallible>);
    ([(header::CONTENT_TYPE, "text/event-stream")], axum::body::Body::from_stream(body)).into_response()
}

async fn sse_message(
    State(state): State<Arc<SseServer>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    state.seen.headers.lock().unwrap().push(headers);
    let sender = query.get("sessionId").and_then(|id| state.sessions.lock().unwrap().get(id).cloned());
    let Some(sender) = sender else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(message) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    let handled = state.fixture.handle(&message);
    for message in handled.reply.iter().chain(&handled.after) {
        let _ = sender.send(format!("event: message\ndata: {message}\n\n"));
    }
    StatusCode::ACCEPTED.into_response()
}

/// A service in the cloud in miniature, at its base address: an MCP server at `/mcp` that wants `Bearer token-1`,
/// its protected-resource metadata, and an authorization server with dynamic registration, PKCE and a code.
pub struct Cloud {
    pub base: String,
    /// The access tokens it gave out.
    pub issued: Arc<Mutex<Vec<String>>>,
    /// The client ids it was asked for: at the authorization page, then at the exchange.
    pub clients: Arc<Mutex<Vec<String>>>,
    /// Its token endpoint's requests: the grant, the client id, and how a secret came (`basic`, `body`, `none`).
    pub grants: Arc<Mutex<Vec<String>>>,
    /// The clients it registered (`client-1`, `client-2`…), each by how it asked to send its secret.
    pub registered: Arc<Mutex<Vec<String>>>,
}

/// How a cloud lets clients in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clients {
    /// A dynamic registration.
    Register,
    /// A client document's address (CIMD).
    Documents,
    /// Only apps made at the service, each with its secret: «Свой ключ» or DuoWave's app behind the exchange.
    Apps,
    /// Registration, and only clients with the secret it gives, in the body: Make, Plane. `listed`: its metadata says
    /// so and it registers no client without one; else it says nothing and gives a secret to a public one all the same.
    Secrets { listed: bool, ends: u64 },
}

/// The apps made at an `Apps` cloud, with their secrets.
pub const APPS: [(&str, &str); 2] = [("own-client", "own-secret"), ("duowave-asana", "exchange-secret")];

/// The cloud's base address and the tokens it gave out, for its handlers.
type CloudState = Arc<(String, Arc<Mutex<Vec<String>>>)>;

pub async fn cloud() -> Cloud {
    cloud_exchanging_after(Duration::ZERO).await
}

/// The same service, slow to exchange a code for tokens: a sign-in's return takes long enough to be left half-way.
pub async fn cloud_exchanging_after(pause: Duration) -> Cloud {
    serve_cloud(pause, Clients::Register, 3600).await
}

/// The same service with no registration: it takes a client document's address for the client id (CIMD), as
/// ElevenLabs does.
pub async fn cloud_reading_client_documents() -> Cloud {
    serve_cloud(Duration::ZERO, Clients::Documents, 3600).await
}

/// The same service letting in only the apps made there (`APPS`), each with its secret, as HubSpot, Asana, Slack and
/// Canva do; its tokens last `expires_in` seconds.
pub async fn cloud_of_apps(expires_in: u64) -> Cloud {
    serve_cloud(Duration::ZERO, Clients::Apps, expires_in).await
}

/// The same service giving each registered client a secret and taking no client without it (`Clients::Secrets`); the
/// secrets end at `ends` (seconds since 1970, 0 — never), its tokens last `expires_in` seconds.
pub async fn cloud_giving_secrets(listed: bool, ends: u64, expires_in: u64) -> Cloud {
    serve_cloud(Duration::ZERO, Clients::Secrets { listed, ends }, expires_in).await
}

async fn serve_cloud(pause: Duration, mode: Clients, expires_in: u64) -> Cloud {
    let documents = mode == Clients::Documents;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    let issued = Arc::new(Mutex::new(Vec::new()));
    let clients = Arc::new(Mutex::new(Vec::<String>::new()));
    let grants = Arc::new(Mutex::new(Vec::<String>::new()));
    let registered = Arc::new(Mutex::new(Vec::<String>::new()));
    let (asked, exchanged, granted) = (clients.clone(), clients.clone(), grants.clone());
    let (registering, known) = (registered.clone(), registered.clone());
    let state: CloudState = Arc::new((base.clone(), issued.clone()));
    let protected = |State(state): State<CloudState>| async move {
        Json(json!({ "resource": format!("{}/mcp", state.0), "authorization_servers": [state.0] }))
    };
    let metadata = move |State(state): State<CloudState>| async move {
        let base = &state.0;
        let mut metadata = json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
            "registration_endpoint": format!("{base}/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
        });
        if documents {
            metadata.as_object_mut().unwrap().remove("registration_endpoint");
            metadata["client_id_metadata_document_supported"] = json!(true);
        }
        if mode == Clients::Apps {
            metadata.as_object_mut().unwrap().remove("registration_endpoint");
            metadata["token_endpoint_auth_methods_supported"] = json!(["client_secret_basic", "client_secret_post"]);
        }
        match mode {
            Clients::Secrets { listed: true, .. } => {
                metadata["token_endpoint_auth_methods_supported"] = json!(["client_secret_post"]);
            }
            Clients::Secrets { listed: false, .. } => {
                metadata.as_object_mut().unwrap().remove("token_endpoint_auth_methods_supported");
            }
            _ => {}
        }
        Json(metadata)
    };
    let router = Router::new()
        .route("/.well-known/oauth-protected-resource", get(protected))
        .route("/.well-known/oauth-protected-resource/{*rest}", get(protected))
        .route("/.well-known/oauth-authorization-server", get(metadata))
        .route("/.well-known/openid-configuration", get(metadata))
        .route(
            "/register",
            post(move |Json(mut body): Json<Value>| {
                let method = body["token_endpoint_auth_method"].as_str().unwrap_or_default().to_string();
                let refused = matches!(mode, Clients::Secrets { listed: true, .. }) && method == "none";
                let mut registering = registering.lock().unwrap();
                if !refused {
                    registering.push(method);
                }
                let number = registering.len();
                drop(registering);
                async move {
                if refused {
                    return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_client_metadata" })));
                }
                body["client_id"] = json!(format!("client-{number}"));
                if let Clients::Secrets { ends, .. } = mode {
                    body["client_secret"] = json!(format!("secret-{number}"));
                    body["client_secret_expires_at"] = json!(ends);
                    body["token_endpoint_auth_method"] = json!("client_secret_post");
                }
                (StatusCode::CREATED, Json(body))
                }
            }),
        )
        .route(
            "/authorize",
            get(move |State(state): State<CloudState>, Query(query): Query<HashMap<String, String>>| {
                asked.lock().unwrap().push(query.get("client_id").cloned().unwrap_or_default());
                async move {
                // The owner signed in: back to the redirect address with the code and the state.
                let Some(mut back) = query.get("redirect_uri").and_then(|uri| url::Url::parse(uri).ok()) else {
                    return StatusCode::BAD_REQUEST.into_response();
                };
                back.query_pairs_mut()
                    .append_pair("code", "code-1")
                    .append_pair("state", query.get("state").map(String::as_str).unwrap_or_default())
                    .append_pair("iss", &state.0);
                (StatusCode::FOUND, [(header::LOCATION, back.to_string())]).into_response()
                }
            }),
        )
        .route(
            "/token",
            post(move |State(state): State<CloudState>, headers: HeaderMap, body: Bytes| {
                let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
                // The client: by Basic (its id and secret), else in the body.
                let basic = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.strip_prefix("Basic "))
                    .and_then(|value| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, value).ok())
                    .and_then(|value| String::from_utf8(value).ok())
                    .and_then(|pair| pair.split_once(':').map(|(id, secret)| (id.to_string(), secret.to_string())));
                let (client, secret, how) = match &basic {
                    Some((id, secret)) => (id.clone(), Some(secret.clone()), "basic"),
                    None => match form.get("client_secret") {
                        Some(secret) => (form.get("client_id").cloned().unwrap_or_default(), Some(secret.clone()), "body"),
                        None => (form.get("client_id").cloned().unwrap_or_default(), None, "none"),
                    },
                };
                let grant = form.get("grant_type").cloned().unwrap_or_default();
                exchanged.lock().unwrap().push(client.clone());
                granted.lock().unwrap().push(format!("{grant} {client} {how}"));
                // The client it registered, with its own secret in the body.
                let number = client.strip_prefix("client-").and_then(|number| number.parse::<usize>().ok());
                let ours = number.is_some_and(|number| (1..=known.lock().unwrap().len()).contains(&number))
                    && secret == number.map(|number| format!("secret-{number}"))
                    && how == "body";
                async move {
                tokio::time::sleep(pause).await;
                if mode == Clients::Apps && !APPS.iter().any(|(id, kept)| *id == client && secret.as_deref() == Some(*kept)) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid_client" }))).into_response();
                }
                if matches!(mode, Clients::Secrets { .. }) && !ours {
                    return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid_client" }))).into_response();
                }
                let refresh = grant == "refresh_token" && form.get("refresh_token").map(String::as_str) == Some("refresh-1");
                let code = form.get("code").map(String::as_str) == Some("code-1") && form.contains_key("code_verifier");
                if !(refresh || code) {
                    return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant" }))).into_response();
                }
                state.1.lock().unwrap().push("token-1".into());
                Json(json!({ "access_token": "token-1", "token_type": "Bearer", "expires_in": expires_in, "refresh_token": "refresh-1" }))
                    .into_response()
                }
            }),
        )
        .route(
            "/mcp",
            any(|State(state): State<CloudState>, method: Method, headers: HeaderMap, body: Bytes| async move {
                if headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some("Bearer token-1") {
                    let challenge = format!("Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\"", state.0);
                    return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, challenge)], Json(json!({ "error": "unauthorized" })))
                        .into_response();
                }
                if method != Method::POST {
                    return StatusCode::METHOD_NOT_ALLOWED.into_response();
                }
                let Ok(message) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
                if message.get("id").is_none() {
                    return StatusCode::ACCEPTED.into_response();
                }
                let answer = match message["method"].as_str().unwrap_or_default() {
                    "initialize" => result(
                        &message,
                        json!({ "protocolVersion": message["params"]["protocolVersion"], "capabilities": { "tools": {} }, "serverInfo": { "name": "cloud", "version": "1" } }),
                    ),
                    "tools/list" => result(
                        &message,
                        json!({ "tools": [{ "name": "tasks", "description": "Lists tasks.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }] }),
                    ),
                    _ => failure(&message, -32601, "Method not found"),
                };
                json_body(&answer)
            }),
        )
        .with_state(state);
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Cloud { base, issued, clients, grants, registered }
}

/// DuoWave's sign-in exchange in miniature (docs/plans/connections/sign-in-exchange.md, Part 0) for one provider,
/// `asana`, in front of `cloud`: it sends the browser on to the hub's port, and adds our app's secret to the hub's
/// token requests. What it was asked: its requests in short.
pub struct Exchange {
    pub base: String,
    pub seen: Arc<Mutex<Vec<String>>>,
}

pub async fn exchange(cloud: &str) -> Exchange {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let upstream = format!("{cloud}/token");
    let (returns, tokens, revokes) = (seen.clone(), seen.clone(), seen.clone());
    let router = Router::new()
        .route(
            "/asana/return",
            get(move |Query(query): Query<Vec<(String, String)>>| {
                returns.lock().unwrap().push("return".into());
                async move {
                    let carried = ["code", "state", "error", "error_description", "error_uri", "iss"];
                    let state = query.iter().find(|(key, _)| key == "state").map(|(_, value)| value.clone());
                    let Some(port) = state.as_deref().and_then(|state| {
                        let (port, nonce) = state.split_once('.')?;
                        let fine = !port.starts_with('0')
                            && port.parse::<u16>().is_ok_and(|port| port > 0)
                            && (22..=128).contains(&nonce.len())
                            && nonce.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                        fine.then(|| port.to_string())
                    }) else {
                        return StatusCode::BAD_REQUEST.into_response();
                    };
                    let mut back =
                        url::Url::parse(&format!("http://localhost:{port}/api/v1/mcp/oauth/callback")).unwrap();
                    for (key, value) in query.iter().filter(|(key, _)| carried.contains(&key.as_str())) {
                        back.query_pairs_mut().append_pair(key, value);
                    }
                    (StatusCode::FOUND, [(header::LOCATION, back.to_string())]).into_response()
                }
            }),
        )
        .route(
            "/asana/token",
            post(move |headers: HeaderMap, body: Bytes| {
                let form: Vec<(String, String)> = url::form_urlencoded::parse(&body).into_owned().collect();
                let get = |key: &str| form.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
                let grant = get("grant_type").unwrap_or_default();
                let client = get("client_id").unwrap_or_default();
                let secret = get("client_secret").is_some() || headers.contains_key(header::AUTHORIZATION);
                tokens.lock().unwrap().push(format!(
                    "token {grant} client={client} secret={} authorization={}",
                    get("client_secret").is_some(),
                    headers.contains_key(header::AUTHORIZATION)
                ));
                let upstream = upstream.clone();
                async move {
                    if secret {
                        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_request" }))).into_response();
                    }
                    if client != "duowave-asana" {
                        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid_client" }))).into_response();
                    }
                    if !matches!(grant.as_str(), "authorization_code" | "refresh_token") {
                        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "unsupported_grant_type" })))
                            .into_response();
                    }
                    let mut upward = form.clone();
                    upward.push(("client_secret".into(), "exchange-secret".into()));
                    let answer = crate::utils::http::client_builder()
                        .build()
                        .unwrap()
                        .post(&upstream)
                        .form(&upward)
                        .send()
                        .await;
                    let Ok(answer) = answer else {
                        return (StatusCode::BAD_GATEWAY, Json(json!({ "error": "temporarily_unavailable" })))
                            .into_response();
                    };
                    let status = StatusCode::from_u16(answer.status().as_u16()).unwrap();
                    let body = answer.bytes().await.unwrap_or_default();
                    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
                }
            }),
        )
        .route(
            "/asana/revoke",
            post(move |body: Bytes| {
                let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
                revokes.lock().unwrap().push(format!(
                    "revoke {} client={}",
                    form.get("token_type_hint").cloned().unwrap_or_default(),
                    form.get("client_id").cloned().unwrap_or_default()
                ));
                async move { Json(json!({ "revoked": false })) }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Exchange { base, seen }
}
