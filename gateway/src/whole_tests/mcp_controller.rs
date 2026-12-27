//! The tests of `mcp/mcp_controller.rs` that need the whole gateway (`App`): its crate does not have it, the program
//! does.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::Path;
use axum::http::StatusCode;
use axum::Router;

use crate::platform::http::{Body, Caller, Uses};

use axum::extract::ConnectInfo;
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use serde_json::json;
use tower::ServiceExt;

use crate::app::App;
use crate::config::{Config, Env};
use crate::core::identity::principal::{api_key_principal, user_principal};
use crate::core::identity::Role;
use crate::mcp::fixtures;
use crate::mcp::mcp_controller::*;
use crate::mcp::mcp_service::tests::{until, READY};
use crate::mcp::mcp_service::ServerState;
use axum::response::IntoResponse;

// The Node e2e signed people in over HTTP; access is ported on its own (the Rust stub signs nobody in), so the
// handlers here are called as the guard would let these people through.

pub(crate) fn app(dir: &std::path::Path) -> Arc<App> {
    let env = Env::from_pairs([("STATE_DIR", dir.to_str().unwrap())]);
    App::build(Config::for_tests(&env)).unwrap()
}

pub(crate) fn admin(app: &Arc<App>) -> Caller {
    Caller::local(app.clone(), Some(user_principal("u1", "admin", Role::Admin, None)))
}

pub(crate) fn member(app: &Arc<App>) -> Caller {
    Caller::local(app.clone(), Some(user_principal("u2", "Аня", Role::Member, None)))
}

pub(crate) fn body<T: DeserializeOwned>(value: serde_json::Value) -> Body<T> {
    Body(serde_json::from_value(value).unwrap())
}

pub(crate) async fn answer(response: impl IntoResponse) -> (StatusCode, serde_json::Value) {
    let response = response.into_response();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
}

pub(crate) fn ready(app: &Arc<App>, id: &str) -> bool {
    app.mcp.states().iter().any(|server| server.id == id && server.state == ServerState::Ready)
}

#[tokio::test]
async fn lets_the_household_see_the_servers_but_not_add_change_or_try_them() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let (router, _) = fixtures::legacy_http();
    let base = fixtures::spawn(router).await;
    let given = json!({ "transport": "http", "title": "Fixture", "url": format!("{base}/mcp") });
    let (status, _) = answer(add(Uses::of(&app), admin(&app), body(given)).await).await;
    assert_eq!(status, StatusCode::CREATED);
    until("the fixture is up", || ready(&app, "fixture"), READY).await;

    assert_eq!(answer(view(Uses::of(&app), member(&app)).await).await.0, StatusCode::OK);
    let program = body(json!({ "transport": "stdio", "command": "echo" }));
    assert_eq!(answer(add(Uses::of(&app), member(&app), program).await).await.0, StatusCode::FORBIDDEN);
    let tool = Path(("fixture".to_string(), "echo".to_string()));
    let on = body(json!({ "on": true }));
    assert_eq!(answer(set_tool(Uses::of(&app), member(&app), tool, on).await).await.0, StatusCode::FORBIDDEN);
    let tool = Path(("fixture".to_string(), "echo".to_string()));
    assert_eq!(
        answer(try_tool(Uses::of(&app), member(&app), tool, body(json!({}))).await).await.0,
        StatusCode::FORBIDDEN
    );
    // A key may hold every right and still adds nothing: a program is someone's decision.
    let key = Caller::local(app.clone(), Some(api_key_principal("k1", "script", &["*".into()])));
    let program = body(json!({ "transport": "stdio", "command": "echo" }));
    let refused = add(Uses::of(&app), key, program).await.err().unwrap();
    assert_eq!(refused.message, "Это для людей, не для ключей.");

    let tool = Path(("fixture".to_string(), "echo".to_string()));
    let tried =
        answer(try_tool(Uses::of(&app), admin(&app), tool, body(json!({ "arguments": { "text": "да" } }))).await).await;
    assert_eq!(tried.0, StatusCode::OK);
    assert_eq!(tried.1["message"]["content"], json!("echo: да"));
    assert_eq!(tried.1["message"]["isError"], json!(false));
    app.shutdown().await;
}

pub(crate) async fn request(router: &Router, method: &str, uri: &str, from: [u8; 4]) -> (StatusCode, String) {
    send(router, method, uri, from, None, String::new()).await
}

/// A request as it comes over the network from `from`, signed with the token when there is one.
pub(crate) async fn send(
    router: &Router,
    method: &str,
    uri: &str,
    from: [u8; 4],
    token: Option<&str>,
    body: String,
) -> (StatusCode, String) {
    let mut request = axum::http::Request::builder().method(method).uri(uri);
    if !body.is_empty() {
        request = request.header("content-type", "application/json");
    }
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let mut request = request.body(axum::body::Body::from(body)).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 5000))));
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn reads_no_bigger_body_than_express_did_before_it_asks_who_calls() {
    let dir = tempfile::tempdir().unwrap();
    let router = crate::app::router(app(dir.path()));
    // An object of many keys in a loose field, from someone who has not signed in: refused at the size, as
    // Express refused it, before anything parses it (axum alone would read up to 2 MB).
    let keys: Vec<String> = (0..20_000).map(|n| format!("\"{n:06}\":0")).collect();
    let big = format!("{{\"question\":{{{}}}}}", keys.join(","));
    assert!(big.len() > crate::mcp::BODY_LIMIT && big.len() < 2 * 1024 * 1024);
    for uri in ["/api/v1/brain/ask", "/api/v1/mcp/servers", "/api/v1/mcp/import", "/api/v1/mcp/oauth/complete"] {
        let (status, text) = send(&router, "POST", uri, [127, 0, 0, 1], None, big.clone()).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{uri}: {text}");
    }
    let (status, text) = send(&router, "PATCH", "/api/v1/mcp/servers/x", [127, 0, 0, 1], None, big.clone()).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
    let small = json!({ "question": "Ты здесь?" }).to_string();
    let (status, text) = send(&router, "POST", "/api/v1/brain/ask", [127, 0, 0, 1], None, small).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a small one is read: {text}");
}

#[tokio::test]
async fn answers_the_panel_after_sign_in_only_and_the_services_return_with_a_page() {
    let dir = tempfile::tempdir().unwrap();
    let router = crate::app::router(app(dir.path()));
    let (status, text) = request(&router, "GET", "/api/v1/mcp", [127, 0, 0, 1]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(text.contains("Нужно войти."), "{text}");
    assert_eq!(request(&router, "DELETE", "/api/v1/mcp/servers/x", [127, 0, 0, 1]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(request(&router, "POST", "/api/v1/brain/ask", [127, 0, 0, 1]).await.0, StatusCode::UNAUTHORIZED);
    let (status, page) = request(&router, "GET", "/api/v1/mcp/oauth/callback?state=x&code=y", [127, 0, 0, 1]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.starts_with("<!doctype html>") && page.contains("Этот вход устарел или начат не здесь"), "{page}");
    let (status, text) = request(&router, "GET", "/api/v1/mcp/oauth/callback?state=x", [8, 8, 8, 8]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(text.contains("Только из домашней сети."), "{text}");
}

/// A page as the panel's frame asks for it, from `from`: its status, its headers, its body.
async fn framed(router: &Router, uri: &str, from: [u8; 4]) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut request = axum::http::Request::builder().uri(uri).body(axum::body::Body::empty()).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from((from, 5000))));
    let response = router.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&bytes).into_owned())
}

/// A window's call of its server's tool, as the admin's panel sends it: the answer's message.
async fn called(app: &Arc<App>, id: &str, name: &str, confirmed: bool) -> serde_json::Value {
    let asked = body(json!({ "name": name, "arguments": {}, "confirmed": confirmed }));
    answer(view_call(Uses::of(app), admin(app), Path(id.to_string()), asked).await).await.1["message"].clone()
}

/// docs/plans/mcp-apps.md, stages 1 and 3, through the gateway: the windows' switch, a call with a window as the talk
/// makes it, its page for the frame with the content policy built from what it declares, the view for the panel, the
/// window's own calls kept to its server, and its words into the talk.
#[tokio::test]
async fn opens_a_tools_window_for_the_panel_and_keeps_it_to_its_own_server() {
    use crate::mcp::mcp_service::tests::windows_fixture;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let router = crate::app::router(app.clone());
    let (status, switch) = answer(windows(Uses::of(&app), member(&app)).await).await;
    // On where nobody set it (docs/plans/chat-flow.md, section 3); only the admin turns it off and on again.
    assert_eq!((status, &switch["message"]), (StatusCode::OK, &json!({ "on": true })), "on until turned off");
    for on in [false, true] {
        let set = || body(json!({ "on": on }));
        assert_eq!(answer(set_windows(Uses::of(&app), member(&app), set()).await).await.0, StatusCode::FORBIDDEN);
        assert_eq!(
            answer(set_windows(Uses::of(&app), admin(&app), set()).await).await.1["message"],
            json!({ "on": on })
        );
        let (_, switch) = answer(windows(Uses::of(&app), member(&app)).await).await;
        assert_eq!(switch["message"], json!({ "on": on }), "it stays as it was set");
    }

    let base = fixtures::spawn(windows_fixture()).await;
    let given = json!({ "transport": "http", "title": "Charts", "url": format!("{base}/mcp") });
    assert_eq!(answer(add(Uses::of(&app), admin(&app), body(given)).await).await.0, StatusCode::CREATED);
    until("the server is up", || ready(&app, "charts"), READY).await;
    let read = || app.mcp.view().servers[0].tools.iter().any(|tool| tool.window.as_ref().is_some_and(|w| w.read));
    until("its page is read ahead", read, READY).await;
    let chart = Path(("charts".to_string(), "chart".to_string()));
    let tool_on = body(json!({ "on": true }));
    assert_eq!(answer(set_tool(Uses::of(&app), admin(&app), chart, tool_on).await).await.0, StatusCode::OK);

    let principal = user_principal("u1", "admin", Role::Admin, None);
    let offer = app.mcp.offer(&principal, crate::mcp::OfferOptions::default()).unwrap();
    let input = json!({ "city": "Казань" }).as_object().unwrap().clone();
    let call = crate::dialog::llm::ToolCall {
        id: "c1".into(),
        name: "mcp_charts__chart".into(),
        input,
        error: None,
        written: None,
    };
    let origin = crate::talk::Origin::computer(crate::talk::Activator::Text);
    let cancel = tokio_util::sync::CancellationToken::new();
    let outcome = offer.run(&call, &cancel, Some(origin)).await.unwrap();
    let id = outcome.view.expect("the call made a view").id;
    assert_eq!(id.len(), 32, "a random id: the frame's only key");

    // The page: by its id alone, the storage first, the policy in the header; from outside the home, nothing.
    let (status, headers, page) = framed(&router, &format!("/mcp-view/{id}"), [127, 0, 0, 1]).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers["content-type"], "text/html; charset=utf-8");
    assert_eq!(headers["x-frame-options"], "SAMEORIGIN");
    let policy = headers["content-security-policy"].to_str().unwrap().to_string();
    for directive in [
        "sandbox allow-scripts allow-forms",
        "default-src 'none'",
        "connect-src https://api.example.com",
        "frame-src 'none'",
        "object-src 'none'",
        "frame-ancestors 'self'",
    ] {
        assert!(policy.split("; ").any(|said| said == directive), "{directive} in {policy}");
    }
    assert!(!policy.contains("plain.example.com"), "an address over plain http is never taken");
    assert!(page.find("localStorage").unwrap() < page.find("document.title").unwrap(), "{page}");
    assert_eq!(framed(&router, &format!("/mcp-view/{id}"), [8, 8, 8, 8]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        framed(&router, "/mcp-view/0123456789abcdef0123456789abcdef", [127, 0, 0, 1]).await.0,
        StatusCode::NOT_FOUND
    );

    // The view for the panel: only for its person.
    let (status, view) = answer(view_info(Uses::of(&app), admin(&app), Path(id.clone())).await).await;
    assert_eq!(status, StatusCode::OK);
    let view = &view["message"];
    assert_eq!(
        (view["alive"].clone(), view["server"].clone(), view["tool"].clone()),
        (json!(true), json!("Charts"), json!("chart"))
    );
    assert_eq!(view["arguments"], json!({ "city": "Казань" }));
    assert_eq!(view["toolInfo"]["_meta"]["ui"]["resourceUri"], json!("ui://charts/chart.html"));
    assert_eq!(view["result"]["structuredContent"]["tool"], json!("chart"));
    assert_eq!(answer(view_info(Uses::of(&app), member(&app), Path(id.clone())).await).await.0, StatusCode::FORBIDDEN);
    let (status, _, _) = framed(&router, &format!("/api/v1/mcp/views/{id}"), [127, 0, 0, 1]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "the view's data only after sign-in");

    // Its calls: its own server's tools that are for windows; one that changes data asks first.
    let asked = |name: &str, confirmed: bool| body(json!({ "name": name, "arguments": {}, "confirmed": confirmed }));
    let echo = view_call(Uses::of(&app), admin(&app), Path(id.clone()), asked("echo", false)).await.err().unwrap();
    assert_eq!(echo.status, StatusCode::FORBIDDEN);
    assert_eq!(echo.message, "Окошко вызывает только инструменты своего сервера.");
    let model = view_call(Uses::of(&app), admin(&app), Path(id.clone()), asked("model_only", false)).await;
    assert_eq!(model.err().unwrap().message, "Этот инструмент окошку не разрешён.");
    assert_eq!(called(&app, &id, "refresh", false).await["result"]["content"][0]["text"], json!("refresh done"));
    let wipe = called(&app, &id, "wipe", false).await;
    assert_eq!(wipe["confirm"]["destructive"], json!(true));
    assert!(wipe.get("result").is_none());
    assert_eq!(called(&app, &id, "wipe", true).await["result"]["content"][0]["text"], json!("wipe done"));

    // Its words into the talk: asked first when it writes by itself, the phrase after a touch.
    let said = |touched: bool| body(json!({ "text": "Покажи за неделю", "touched": touched, "touch": 7 }));
    let by_itself = answer(view_message(Uses::of(&app), admin(&app), Path(id.clone()), said(false)).await).await;
    assert_eq!(
        by_itself.1["message"]["ask"],
        json!("Окошко «Charts» само хочет сказать: «Покажи за неделю». Отправить?")
    );
    let touched = answer(view_message(Uses::of(&app), admin(&app), Path(id.clone()), said(true)).await).await;
    assert_eq!(touched.1["message"]["phrase"], json!("Из окошка «Charts»: Покажи за неделю"));
    let context = body(json!({ "text": "Выбрана неделя 48" }));
    assert_eq!(
        answer(view_context(Uses::of(&app), admin(&app), Path(id.clone()), context).await).await.0,
        StatusCode::OK
    );
    let line = body(json!({ "level": "info", "logger": "chart", "data": { "drawn": 7 } }));
    assert_eq!(answer(view_log(Uses::of(&app), admin(&app), Path(id.clone()), line).await).await.0, StatusCode::OK);

    // «В результаты»: what the window holds is kept (docs/plans/task-threads.md, section 8).
    let kept = keep_window(&app, &id).await;

    // Closed: the page and the view are gone, the panel's line keeps the tool's text.
    let closed = close_view(Uses::of(&app), admin(&app), Path(id.clone())).await.unwrap();
    assert_eq!(closed, StatusCode::NO_CONTENT);
    assert_eq!(framed(&router, &format!("/mcp-view/{id}"), [127, 0, 0, 1]).await.0, StatusCode::NOT_FOUND);
    let (_, gone) = answer(view_info(Uses::of(&app), admin(&app), Path(id.clone())).await).await;
    assert_eq!(gone["message"], json!({ "id": id, "alive": false }));
    kept_window_opens(&app, &kept).await;
    app.shutdown().await;
}

/// A request of the admin's panel to the results' routes: the answer's message, or why not.
async fn of_results(
    app: &Arc<App>,
    method: &str,
    path: &str,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let request = axum::http::Request::builder().method(method).uri(format!("/api/v1/talk/results{path}"));
    let request = request.header("content-type", "application/json");
    let mut request = request.body(axum::body::Body::from(body.to_string())).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
    let principal = user_principal("u1", "admin", Role::Admin, None);
    let from = crate::platform::http::UpOrigin { entry: "panel-1".into(), principal, near: true, phone: false };
    request.extensions_mut().insert(from);
    let (status, answer) = answer(crate::app::router(app.clone()).oneshot(request).await.unwrap()).await;
    (status, answer["message"].clone())
}

/// The window's line in the chat, kept as a result: its id.
async fn keep_window(app: &Arc<App>, view: &str) -> String {
    use crate::talk::threads::{self, NewMessage, Who};
    let chat = threads::main_of(&app.db, "u1", crate::utils::time::now_ms()).unwrap();
    let card = json!({ "kind": "window", "view": view, "server": "Charts", "tool": "chart", "text": "chart done" });
    let said = NewMessage {
        thread: chat.id,
        at: chat.created_at,
        who: Some(Who::Character),
        card: Some(card),
        ..Default::default()
    };
    let line = threads::append(&app.db, said).unwrap().unwrap().id;
    let (status, kept) = of_results(app, "POST", "", json!({ "line": line })).await;
    assert_eq!(
        (status, kept["kind"].as_str(), kept["window"]["reads"].as_bool()),
        (StatusCode::OK, Some("window"), Some(true)),
        "{kept}"
    );
    kept["id"].as_str().unwrap().to_string()
}

/// A kept window opens with the data it was given and the addresses it was let reach, and never calls its server by
/// itself; «Обновить» asks its tool again, for it only reads.
async fn kept_window_opens(app: &Arc<App>, kept: &str) {
    let path = format!("/{kept}/page");
    let open = || of_results(app, "POST", &path, json!({ "at": "http://127.0.0.1:7780" }));
    let (status, page) = open().await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let window = &page["window"];
    assert_eq!((&window["server"], &window["tool"]), (&json!("Charts"), &json!("chart")));
    assert_eq!((&window["arguments"], &window["text"]), (&json!({ "city": "Казань" }), &json!("chart done")));
    assert_eq!(window["result"]["structuredContent"]["tool"], json!("chart"));
    let router = crate::app::router(app.clone());
    let policy = |headers: &axum::http::HeaderMap| headers["content-security-policy"].to_str().unwrap().to_string();
    let address = page["address"].as_str().unwrap().to_string();
    let (status, headers, html) = framed(&router, &address, [127, 0, 0, 1]).await;
    assert_eq!(status, StatusCode::OK, "{html}");
    assert!(html.contains("duowavePage") && policy(&headers).contains("connect-src https://api.example.com"));

    let (_, one) = of_results(app, "GET", &format!("/{kept}"), json!({})).await;
    assert_eq!(one["can"]["refresh"], json!(true), "{one}");
    let (status, again) = of_results(app, "POST", &format!("/{kept}/refresh"), json!({})).await;
    assert_eq!((status, &again["newest"]), (StatusCode::OK, &json!(2)), "{again}");
    // The owner takes the tool away: the window still opens with its data, reaching nothing, and is not asked again.
    let chart = Path(("charts".to_string(), "chart".to_string()));
    let off = set_tool(Uses::of(app), admin(app), chart, body(json!({ "on": false, "domains": [] }))).await;
    assert_eq!(answer(off).await.0, StatusCode::OK);
    let (_, one) = of_results(app, "GET", &format!("/{kept}"), json!({})).await;
    assert_eq!(one["can"]["refresh"], json!(false), "{one}");
    let (status, why) = of_results(app, "POST", &format!("/{kept}/refresh"), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{why}");
    app.mcp.remove("charts", None).await.unwrap();
    let (status, page) = open().await;
    assert_eq!((status, &page["window"]["domains"]["allowed"]["connect"]), (StatusCode::OK, &json!([])), "{page}");
    let (_, headers, _) = framed(&router, page["address"].as_str().unwrap(), [127, 0, 0, 1]).await;
    assert!(policy(&headers).contains("connect-src 'none'"), "a server that is gone lets nothing");
}
