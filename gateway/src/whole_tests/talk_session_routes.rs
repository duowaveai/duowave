//! The call in the panel on this computer (docs/plans/simpler-hub.md, stage 1): `POST|PUT|DELETE
//! /api/v1/talk/voice/session` (crates/duowave-ears/src/channel/routes.rs) over the whole gateway, with a channel that
//! stands on a pretend microphone. What is checked: who may ask, the start, the microphone off and on, the end, and
//! the event log's `talk.session`.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use futures::future::BoxFuture;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

use crate::app::App;
use crate::channel::{Deps, Hear, NoTrips, Recognized, Speak, VoiceChannel};
use crate::config::{Config, Env};

struct Deaf;

impl Hear for Deaf {
    fn ready(&self) -> bool {
        true
    }

    fn at_home(&self) -> bool {
        true
    }

    fn recognize(&self, _pcm: Vec<i16>) -> BoxFuture<'static, Result<Recognized, String>> {
        Box::pin(async { Ok(Recognized { text: String::new(), language: None, model: None }) })
    }
}

struct Mute;

impl Speak for Mute {
    fn ready(&self) -> bool {
        true
    }

    fn synthesize(&self, _text: &str, _cancel: &CancellationToken) -> BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        Box::pin(async { None })
    }
}

/// A computer's gateway whose app gave it an ear: a pretend microphone; the `talk.session` events it writes.
fn with_ear() -> (Arc<App>, Arc<Mutex<Vec<crate::course::Event>>>) {
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let course = Arc::new(Mutex::new(Vec::new()));
    let channel = VoiceChannel::start(Deps {
        port: Arc::new(crate::ear::port::fake::FakePort::default()),
        thinking: Arc::new(crate::door::script::Script::saying("Хорошо.")),
        hear: Arc::new(Deaf),
        speak: Arc::new(Mute),
        settings: app.settings.clone(),
        events: app.events.clone(),
        others: Arc::new(Vec::new),
        trips: Arc::new(NoTrips),
        course: {
            let course = course.clone();
            Arc::new(move |event| course.lock().unwrap().push(event))
        },
        says_work: Arc::new(|_: &str| true),
        place: crate::channel::computer_place(),
        own: None,
        took: Arc::new(|_| {}),
        turn_model: None,
    });
    assert!(app.pc.voice.set(channel).is_ok());
    (app, course)
}

async fn send(app: &Arc<App>, method: &str, token: &str, body: Value, from: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri("/api/v1/talk/voice/session")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"));
    let body = if body.is_null() { HttpBody::empty() } else { HttpBody::from(body.to_string()) };
    let mut request = request.body(body).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::new(from.parse().unwrap(), 5000)));
    let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Without the app's ear there is no call on this computer: the panel runs its own.
#[tokio::test]
async fn without_the_app_s_ear_the_call_is_not_here() {
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    for method in ["POST", "PUT", "DELETE"] {
        let body = if method == "PUT" { json!({ "muted": true }) } else { Value::Null };
        let (status, answer) = send(&app, method, &admin, body, "127.0.0.1").await;
        assert_eq!(status, StatusCode::CONFLICT, "{method}: {answer}");
        assert!(answer["message"].as_str().unwrap_or_default().contains("нет уха"), "{answer}");
    }
}

/// The call begins on this computer only, its microphone goes off and on with the session standing, and its end is
/// in the event log as its start is.
#[tokio::test]
async fn the_call_begins_mutes_and_ends_on_this_computer_only() {
    let (app, course) = with_ear();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let here = "127.0.0.1";

    let (status, answer) = send(&app, "POST", &admin, Value::Null, "192.168.1.21").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a phone cannot open the computer's microphone: {answer}");
    let (status, answer) = send(&app, "PUT", &admin, json!({ "muted": true }), here).await;
    assert_eq!(status, StatusCode::CONFLICT, "no call to mute: {answer}");

    let (status, answer) = send(&app, "POST", &admin, Value::Null, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let state = &answer["message"]["state"];
    assert_eq!((state["session"].as_str(), state["state"].as_str()), (Some("talk"), Some("listening")), "{state}");
    assert_eq!(state.get("muted"), None, "the microphone is on: {state}");

    let (status, answer) = send(&app, "PUT", &admin, json!({ "muted": "yes" }), here).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let (status, answer) = send(&app, "PUT", &admin, json!({ "muted": true }), here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let state = &answer["message"]["state"];
    assert_eq!((state["muted"].as_bool(), state["state"].as_str()), (Some(true), Some("quiet")), "{state}");
    assert_eq!(state["session"], json!("talk"), "the session stands: {state}");

    let (status, answer) = send(&app, "PUT", &admin, json!({ "muted": false }), here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let state = &answer["message"]["state"];
    assert_eq!((state.get("muted"), state["session"].as_str()), (None, Some("talk")), "{state}");

    let (status, answer) = send(&app, "DELETE", &admin, Value::Null, here).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let state = &answer["message"]["state"];
    assert_eq!((state.get("session"), state["over"].as_str()), (None, Some("button")), "{state}");

    let sessions: Vec<(String, String, String)> = course
        .lock()
        .unwrap()
        .iter()
        .filter(|event| event.kind == crate::course::kinds::TALK_SESSION)
        .map(|event| {
            let field = |name: &str| event.field(name).unwrap_or_default().to_string();
            (field("part"), field("phase"), field("why"))
        })
        .collect();
    assert_eq!(
        sessions,
        [
            ("talk".to_string(), "began".to_string(), "button".to_string()),
            ("talk".to_string(), "ended".to_string(), "button".to_string())
        ]
    );
}

/// The small model on `aim` (docs/plans/continuous-talk-b.md, Б5) on «Сам или агенту»: off until the person puts it in
/// shadow (Q7); «Вкл» runs its check and is refused while it does not pass; with a passed check, on; a new model is in
/// shadow again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_small_model_on_aim_is_on_only_once_its_check_passed() {
    use crate::dialog::sense_models::{Checked, SenseModels, Small, SENSE_MODELS};
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let call = |method: &'static str, uri: &'static str, body: Value| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {admin}"))
                .body(HttpBody::from(body.to_string()))
                .unwrap();
            request.extensions_mut().insert(ConnectInfo(SocketAddr::new("127.0.0.1".parse().unwrap(), 5000)));
            let response = crate::app::router(app).oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    let (status, _) = call("PUT", "/api/v1/agent-first/aim", json!({ "mode": "shadow" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no small model");

    let small = Small {
        provider: "nowhere".into(),
        model: "tiny".into(),
        kinds: Default::default(),
        check: None,
        act_check: None,
    };
    app.settings.set(&SENSE_MODELS, &SenseModels { small: Some(small), ..SenseModels::default() }, None).unwrap();
    let (status, view) = call("GET", "/api/v1/agent-first", json!({})).await;
    assert_eq!((status, &view["message"]["small"]["aim"]["mode"]), (StatusCode::OK, &json!("off")), "{view}");
    let (_, view) = call("PUT", "/api/v1/agent-first/aim", json!({ "mode": "shadow" })).await;
    assert_eq!(view["message"]["small"]["aim"]["mode"], json!("shadow"));

    // A model nobody answers for: the check does not pass, and the mode stays.
    let (status, refused) = call("PUT", "/api/v1/agent-first/aim", json!({ "mode": "on" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    let (_, view) = call("GET", "/api/v1/agent-first", json!({})).await;
    assert_eq!(view["message"]["small"]["aim"]["mode"], json!("shadow"));

    let mut models = SenseModels::of(&app.settings);
    models.small.as_mut().unwrap().act_check = Some(Checked {
        provider: "nowhere".into(),
        model: "tiny".into(),
        lang: "ru".into(),
        right: 47,
        total: 50,
        sure_wrong: 0,
        agent_wrong: 0,
        inside: None,
        passed: true,
        ms: 1,
        at: 1,
    });
    app.settings.set(&SENSE_MODELS, &models, None).unwrap();
    let (status, view) = call("PUT", "/api/v1/agent-first/aim", json!({ "mode": "on" })).await;
    assert_eq!((status, &view["message"]["small"]["aim"]["mode"]), (StatusCode::OK, &json!("on")), "{view}");
    assert_eq!(view["message"]["small"]["aim"]["check"]["right"], json!(47));
    let (_, view) = call("PUT", "/api/v1/agent-first/small", json!({ "provider": "nowhere", "model": "other" })).await;
    assert_eq!(view["message"]["small"]["aim"]["mode"], json!("shadow"), "a new model: in shadow again");
}
