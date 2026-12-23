//! The tests of `touch/routes.rs` (crates/duowave-pc, docs/plans/touch.md) that need the whole gateway (`App`): its
//! crate does not have it, the program does. No app gives its hands here, so nothing is downloaded and nothing acts:
//! what is checked is who may ask, the switch, and the settings and the rights kept through the real store.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::app::App;
use crate::config::{Config, Env};

fn computer() -> Arc<App> {
    App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap()
}

async fn send(
    app: &Arc<App>,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Value,
    from: &str,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = if body.is_null() { HttpBody::empty() } else { HttpBody::from(body.to_string()) };
    let mut request = request.body(body).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::new(from.parse().unwrap(), 5000)));
    let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// «Управление экраном» is the person's at this computer: the admin from the home's Wi-Fi is refused like a stranger,
/// the admin here reads the page off and with no hands.
#[tokio::test]
async fn only_the_admin_at_this_computer_reads_touch() {
    let app = computer();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;

    let (status, _) = send(&app, "GET", "/api/v1/touch", None, Value::Null, "192.168.1.20").await;
    assert!(status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN, "{status}");
    let (status, answer) = send(&app, "GET", "/api/v1/touch", Some(&admin), Value::Null, "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the home's network is not this computer: {answer}");
    let (status, answer) = send(&app, "GET", "/api/v1/touch/rights", Some(&admin), Value::Null, "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    let (status, answer) = send(&app, "GET", "/api/v1/touch", Some(&admin), Value::Null, "127.0.0.1").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let view = &answer["message"];
    assert_eq!(view["app"], json!(false), "no app gave its hands in a test: {view}");
    assert_eq!(view["phase"], json!("off"), "{view}");
    let settings = json!({
        "on": false, "key": "Ctrl+Alt+Space", "tightOk": false, "stations": false, "sleepMinutes": 30,
        "aloud": true, "listenOn": true, "phones": false,
    });
    assert_eq!(view["settings"], settings, "{view}");
    assert_eq!(view["ready"], json!(false), "{view}");
    // A computer that cannot run the model has nothing to download: one without a card, as GitHub's own are.
    let model = view["sizes"]["model"].as_u64().unwrap();
    match view["machine"]["fit"].as_str() {
        Some("no") => assert_eq!(model, 0, "{view}"),
        _ => assert!(model > 4_000_000_000, "the weights' size is known before: {view}"),
    }
}

/// Off, nothing is downloaded and no command is taken; on, a command still needs the app's hands. The switch and the
/// key are kept.
#[tokio::test]
async fn the_switch_comes_first_and_a_command_needs_the_app() {
    let app = computer();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let here = "127.0.0.1";

    let (status, answer) = send(&app, "POST", "/api/v1/touch/install", Some(&admin), Value::Null, here).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    let (status, answer) =
        send(&app, "POST", "/api/v1/touch/command", Some(&admin), json!({ "text": "открой Заметки" }), here).await;
    assert_eq!(status, StatusCode::CONFLICT, "off, no command: {answer}");

    let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), json!({ "on": "да" }), here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let change = json!({ "on": true, "key": "Control+Shift+K" });
    let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), change, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, answer) = send(&app, "GET", "/api/v1/touch", Some(&admin), Value::Null, here).await;
    assert_eq!(answer["message"]["settings"]["on"], json!(true), "{answer}");
    assert_eq!(answer["message"]["settings"]["key"], json!("Control+Shift+K"), "{answer}");

    let (status, answer) =
        send(&app, "POST", "/api/v1/touch/command", Some(&admin), json!({ "text": "открой Заметки" }), here).await;
    assert_eq!(status, StatusCode::CONFLICT, "no hands, no work: {answer}");
    assert!(app.talk.works.all(None, None).iter().all(|work| work.kind != "touch"), "nothing was started");

    // «Кто может вызывать голосом» → «Вы и колонки дома» (docs/plans/touch-voice.md): kept like the switch.
    let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), json!({ "stations": "да" }), here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), json!({ "stations": true }), here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["message"]["settings"]["stations"], json!(true), "{answer}");
    // «Модель засыпает»: minutes up to a day, 0 — never.
    for wrong in [json!(-1), json!(1441), json!("30")] {
        let change = json!({ "sleepMinutes": wrong });
        let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), change, here).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }
    let (status, answer) = send(&app, "PUT", "/api/v1/touch", Some(&admin), json!({ "sleepMinutes": 0 }), here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["message"]["settings"]["sleepMinutes"], json!(0), "never: {answer}");
    // «Управлять голосом»: only here, and only once a command could act.
    let (status, answer) = send(&app, "POST", "/api/v1/touch/listen", Some(&admin), Value::Null, "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    let (status, answer) = send(&app, "POST", "/api/v1/touch/listen", Some(&admin), Value::Null, here).await;
    assert_eq!(status, StatusCode::CONFLICT, "no hands, no session: {answer}");
    let (status, answer) = send(&app, "DELETE", "/api/v1/touch/listen", Some(&admin), Value::Null, here).await;
    assert_eq!(status, StatusCode::OK, "«Хватит» without a session is no error: {answer}");
}

/// The sheet starts at «Можно» for pressing and opening and «Спрашивать» for the rest, with its limits; a change is kept
/// in the store, a dangerous step is never let go without asking, and DuoWave and the password apps stay never.
#[tokio::test]
async fn the_rights_sheet_is_kept_and_never_lets_a_dangerous_step_go() {
    let app = computer();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let here = "127.0.0.1";

    let (status, answer) = send(&app, "GET", "/api/v1/touch/rights", Some(&admin), Value::Null, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let rights = &answer["message"];
    for (right, starts) in [("act", "allow"), ("open", "allow"), ("dangerous", "ask"), ("online", "ask")] {
        assert_eq!(rights[right], json!(starts), "{right}: {rights}");
    }
    assert_eq!((rights["steps"].clone(), rights["minutes"].clone()), (json!(30), json!(4)), "{rights}");
    for bundle in ["app.duowave.desktop", "com.apple.keychainaccess", "com.apple.Passwords"] {
        assert!(rights["never"].as_array().unwrap().contains(&json!(bundle)), "{bundle}: {rights}");
    }

    let change = json!({ "act": "ask", "dangerous": "allow", "steps": 50,
        "apps": [{ "bundle": "com.apple.Notes", "name": "Заметки", "right": "allow" }] });
    let (status, answer) = send(&app, "PUT", "/api/v1/touch/rights", Some(&admin), change, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, answer) = send(&app, "GET", "/api/v1/touch/rights", Some(&admin), Value::Null, here).await;
    let rights = &answer["message"];
    assert_eq!(rights["act"], json!("ask"), "{rights}");
    assert_eq!(rights["dangerous"], json!("ask"), "«allow» reads as «ask» for a dangerous step: {rights}");
    assert_eq!(rights["steps"], json!(50), "{rights}");
    assert_eq!(rights["apps"][0]["bundle"], json!("com.apple.Notes"), "{rights}");

    let (status, answer) = send(&app, "PUT", "/api/v1/touch/rights", Some(&admin), json!({ "steps": 0 }), here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
}

/// Notes for an app (docs/plans/touch-ux.md, item 10) are kept through the real store, only here, within their limits;
/// an app left with no notes goes.
#[tokio::test]
async fn the_notes_for_apps_are_kept_here_within_their_limits() {
    let app = computer();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let here = "127.0.0.1";

    let (status, _) = send(&app, "GET", "/api/v1/touch/notes", Some(&admin), Value::Null, "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answer) = send(&app, "GET", "/api/v1/touch/notes", Some(&admin), Value::Null, here).await;
    assert_eq!((status, answer["message"]["apps"].clone()), (StatusCode::OK, json!([])), "{answer}");

    let mail = json!({ "apps": [{ "bundle": "com.apple.mail", "name": "Почта",
        "notes": ["  Подписывай   «С уважением»  ", ""] }] });
    let (status, answer) = send(&app, "PUT", "/api/v1/touch/notes", Some(&admin), mail, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, answer) = send(&app, "GET", "/api/v1/touch/notes", Some(&admin), Value::Null, here).await;
    assert_eq!(answer["message"]["apps"][0]["notes"], json!(["Подписывай «С уважением»"]), "{answer}");

    let long = json!({ "apps": [{ "bundle": "com.apple.mail", "name": "Почта", "notes": ["я".repeat(201)] }] });
    let (status, _) = send(&app, "PUT", "/api/v1/touch/notes", Some(&admin), long, here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let ours = json!({ "apps": [{ "bundle": "app.duowave.desktop", "name": "DuoWave", "notes": ["x"] }] });
    let (status, _) = send(&app, "PUT", "/api/v1/touch/notes", Some(&admin), ours, here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "DuoWave is never a screen work's app");

    let emptied = json!({ "apps": [{ "bundle": "com.apple.mail", "name": "Почта", "notes": [] }] });
    let (status, answer) = send(&app, "PUT", "/api/v1/touch/notes", Some(&admin), emptied, here).await;
    assert_eq!((status, answer["message"]["apps"].clone()), (StatusCode::OK, json!([])), "{answer}");
}

/// «Попробовать без нажатий» (item 9) is refused as a command is: off, or on with no app's hands, it starts nothing.
#[tokio::test]
async fn a_try_without_presses_is_refused_as_a_command_is() {
    let app = computer();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let here = "127.0.0.1";
    let try_it = json!({ "text": "открой Заметки" });

    let (status, _) = send(&app, "POST", "/api/v1/touch/try", Some(&admin), try_it.clone(), "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answer) = send(&app, "POST", "/api/v1/touch/try", Some(&admin), try_it.clone(), here).await;
    assert_eq!(status, StatusCode::CONFLICT, "off: {answer}");
    let (status, _) = send(&app, "PUT", "/api/v1/touch", Some(&admin), json!({ "on": true }), here).await;
    assert_eq!(status, StatusCode::OK);
    let (status, answer) = send(&app, "POST", "/api/v1/touch/try", Some(&admin), try_it, here).await;
    assert_eq!(status, StatusCode::CONFLICT, "no hands: {answer}");
    assert!(app.talk.works.all(None, None).iter().all(|work| work.kind != "touch"), "nothing was started");
}
