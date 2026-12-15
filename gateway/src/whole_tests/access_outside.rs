//! The panel from outside, whole (docs/plans/self-host-stage3.md, 2.3, 2.5 and 2.6): a request through the relay is
//! outside the home before anything else. It is let in only while «Внешний пульт» is on, and only under the home's
//! outside name. It signs in with the password, then the code, and its token counts from outside; a token of home
//! does not, and one from outside more than a day old comes back renewed.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::access::tokens::{issue_token, read_token, Scope, TokenClaims};
use crate::app::App;
use crate::config::{Config, Env};
use crate::platform::http::RelayOrigin;
use crate::utils::time::now_ms;

const NAME: &str = "home-ab12.duowave.app";
const DAY_MS: u64 = 86_400_000;

/// An answer: its status, what it says (the `message` of the gateway's `{code, message}`), its headers.
struct Answer {
    status: StatusCode,
    body: Value,
    headers: HeaderMap,
}

/// A request as the outside listener hands it on: from the relay, for a browser at 203.0.113.7.
async fn outside(app: &Arc<App>, host: &str, method: &str, uri: &str, body: Value, token: Option<&str>) -> Answer {
    let origin = RelayOrigin {
        entry: "relay".into(),
        from: Some("203.0.113.7:51000".parse().unwrap()),
        edge: true,
        names: Arc::new(vec![NAME.into()]),
    };
    send(app, host, SocketAddr::from(([0, 0, 0, 0], 0)), Some(origin), method, uri, body, token).await
}

/// A request from this computer.
async fn home(app: &Arc<App>, method: &str, uri: &str, body: Value, token: Option<&str>) -> Answer {
    send(app, "localhost", "127.0.0.1:5000".parse().unwrap(), None, method, uri, body, token).await
}

#[allow(clippy::too_many_arguments)]
async fn send(
    app: &Arc<App>,
    host: &str,
    peer: SocketAddr,
    origin: Option<RelayOrigin>,
    method: &str,
    uri: &str,
    body: Value,
    token: Option<&str>,
) -> Answer {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", host)
        .header("content-type", "application/json")
        .header("user-agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let body = if body.is_null() { String::new() } else { body.to_string() };
    let mut request = request.body(HttpBody::from(body)).unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    if let Some(origin) = origin {
        request.extensions_mut().insert(origin);
    }
    let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let whole: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Answer { status, body: whole["message"].clone(), headers }
}

fn memory_gateway() -> Arc<App> {
    App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap()
}

/// The code the person's app shows now, for the secret the setup gave.
fn code_now(secret: &str) -> String {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut bytes, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for letter in secret.chars() {
        buffer = (buffer << 5) | ALPHABET.find(letter).unwrap() as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    crate::access::totp::code_at(&bytes, crate::access::totp::step_of(now_ms()))
}

#[tokio::test]
async fn the_panel_from_outside_opens_with_the_switch_and_signs_in_with_the_password_and_then_the_code() {
    let app = memory_gateway();
    let admin = app.access.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    let login = json!({ "name": "Аня", "password": "admin-password-1", "deviceName": "Safari · iPhone" });
    // Off by default: the relay's requests are refused, sign-in included.
    let refused = outside(&app, NAME, "POST", "/api/v1/auth/login", login.clone(), None).await;
    assert_eq!((refused.status, refused.body.as_str()), (StatusCode::FORBIDDEN, Some("Внешний пульт выключен.")));
    // The switch waits for the admin's own codes.
    let early = home(&app, "PUT", "/api/v1/access/outside", json!({ "on": true }), Some(&admin.token)).await;
    assert_eq!(early.status, StatusCode::CONFLICT, "{:?}", early.body);
    let begun = home(&app, "POST", "/api/v1/auth/factor/begin", Value::Null, Some(&admin.token)).await;
    assert_eq!(begun.status, StatusCode::OK, "{:?}", begun.body);
    let secret = begun.body["secret"].as_str().unwrap().to_string();
    assert!(begun.body["uri"].as_str().unwrap().starts_with("otpauth://totp/"));
    let wrong = home(&app, "POST", "/api/v1/auth/factor/confirm", json!({ "code": "12345" }), Some(&admin.token)).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    let confirmed =
        home(&app, "POST", "/api/v1/auth/factor/confirm", json!({ "code": code_now(&secret) }), Some(&admin.token))
            .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{:?}", confirmed.body);
    let recovery: Vec<String> = serde_json::from_value(confirmed.body["recovery"].clone()).unwrap();
    assert_eq!(recovery.len(), 10);
    let on = home(&app, "PUT", "/api/v1/access/outside", json!({ "on": true }), Some(&admin.token)).await;
    assert_eq!(on.status, StatusCode::OK, "{:?}", on.body);
    let view = home(&app, "GET", "/api/v1/access/outside", Value::Null, Some(&admin.token)).await;
    assert_eq!((view.body["on"].clone(), view.body["mine"].clone()), (json!(true), json!(true)));
    assert_eq!(view.body["people"][0]["codes"], json!(true));
    // Only under the home's outside name.
    let other = outside(&app, "evil.example", "POST", "/api/v1/auth/login", login.clone(), None).await;
    assert_eq!(other.status, StatusCode::MISDIRECTED_REQUEST);
    // A token of home does not count from outside.
    let me = outside(&app, NAME, "GET", "/api/v1/auth/me", Value::Null, Some(&admin.token)).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    // The password, then the code (a recovery code here: the app's code of this step was taken by the setup).
    let first = outside(&app, NAME, "POST", "/api/v1/auth/login", login.clone(), None).await;
    assert_eq!((first.status, first.body["next"].as_str()), (StatusCode::OK, Some("code")), "{:?}", first.body);
    assert!(first.body.get("token").is_none(), "no token before the code");
    assert_eq!(first.headers.get("strict-transport-security").unwrap(), "max-age=31536000");
    let ticket = first.body["ticket"].as_str().unwrap().to_string();
    let step = json!({ "ticket": ticket, "recovery": recovery[0], "remember": true, "deviceName": "Safari · iPhone" });
    let signed = outside(&app, NAME, "POST", "/api/v1/auth/login/code", step, None).await;
    assert_eq!(signed.status, StatusCode::OK, "{:?}", signed.body);
    let token = signed.body["token"].as_str().unwrap().to_string();
    let mark = signed.body["device"].as_str().unwrap().to_string();
    let me = outside(&app, NAME, "GET", "/api/v1/auth/me", Value::Null, Some(&token)).await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.body);
    assert!(me.headers.get("x-duowave-token").is_none(), "a fresh token is not renewed");
    assert_eq!(home(&app, "GET", "/api/v1/auth/me", Value::Null, Some(&token)).await.status, StatusCode::OK);
    // The device remembered: the password alone.
    let mut remembered = login.clone();
    remembered["device"] = json!(mark);
    let again = outside(&app, NAME, "POST", "/api/v1/auth/login", remembered, None).await;
    assert_eq!(again.status, StatusCode::OK, "{:?}", again.body);
    assert!(again.body["token"].is_string(), "{:?}", again.body);
    let devices = outside(&app, NAME, "GET", "/api/v1/auth/devices", Value::Null, Some(&token)).await;
    assert_eq!(devices.body[0]["name"], json!("Safari · iPhone"), "{:?}", devices.body);
    // The codes are set up at home only.
    let from_outside = outside(&app, NAME, "POST", "/api/v1/auth/factor/off", Value::Null, Some(&token)).await;
    assert_eq!(from_outside.status, StatusCode::FORBIDDEN);
    // Off again: the relay's requests are refused, a session from outside too.
    let off = home(&app, "PUT", "/api/v1/access/outside", json!({ "on": false }), Some(&admin.token)).await;
    assert_eq!(off.status, StatusCode::OK);
    let closed = outside(&app, NAME, "GET", "/api/v1/auth/me", Value::Null, Some(&token)).await;
    assert_eq!(closed.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_session_from_outside_in_use_comes_back_with_a_fresh_token_after_a_day() {
    let app = memory_gateway();
    let admin = app.access.auth.setup("admin-password-1", "Аня", "setup").await.unwrap().unwrap();
    app.access.set_outside(true, None).unwrap();
    let secret = app.secrets.get(crate::access::auth_service::PANEL_SECRET).unwrap();
    let now = now_ms();
    let given = read_token(&admin.token, &secret, now).unwrap();
    // As if signed in from outside two days ago.
    let claims = TokenClaims { expires_at: now + 28 * DAY_MS, since: now - 2 * DAY_MS, scope: Scope::Outside, ..given };
    let old = issue_token(&claims, &secret);
    let answer = outside(&app, NAME, "GET", "/api/v1/auth/me", Value::Null, Some(&old)).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.body);
    let fresh = answer.headers.get("x-duowave-token").unwrap().to_str().unwrap();
    let renewed = read_token(fresh, &secret, now).unwrap();
    assert_eq!((renewed.since, renewed.scope), (now - 2 * DAY_MS, Scope::Outside));
    assert!(renewed.expires_at >= now + 30 * DAY_MS - 60_000, "a month from now");
    let refused = outside(&app, NAME, "GET", "/api/v1/auth/me", Value::Null, Some("nonsense")).await;
    assert!(refused.headers.get("x-duowave-token").is_none());
}
