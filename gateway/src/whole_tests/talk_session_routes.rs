//! The call in the panel on this computer (docs/plans/simpler-hub.md, stage 1): `POST|PUT|DELETE
//! /api/v1/talk/voice/session` (crates/duowave-ears/src/channel/routes.rs) over the whole gateway, with a channel that
//! stands on a pretend microphone. What is checked: who may ask, the start, the microphone off and on, the end, and
//! the event log's `talk.session`. And the switch of the app's echo canceller, on `/api/v1/talk/voice` itself.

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
use crate::ear::player::NoPlayer;
use crate::ear::port::fake::FakePort;
use crate::ear::port::{Canceller, Echo};
use crate::settings::definitions::{EchoCheck, TalkVoice, TALK_VOICE};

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
    with_port(Arc::new(FakePort::default()))
}

fn with_port(port: Arc<FakePort>) -> (Arc<App>, Arc<Mutex<Vec<crate::course::Event>>>) {
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let course = Arc::new(Mutex::new(Vec::new()));
    let channel = VoiceChannel::start(Deps {
        port,
        thinking: Arc::new(crate::door::script::Script::saying("Хорошо.")),
        hear: Arc::new(Deaf),
        speak: Arc::new(Mute),
        settings: app.settings.clone(),
        events: app.events.clone(),
        others: Arc::new(Vec::new),
        names: Arc::new(Vec::new),
        trips: Arc::new(NoTrips),
        course: {
            let course = course.clone();
            Arc::new(move |event| course.lock().unwrap().push(event))
        },
        says_work: Arc::new(|_: &str| true),
        place: crate::channel::computer_place(),
        player: Arc::new(NoPlayer),
        home_minute: Arc::new(|| 0),
        own: None,
        took: Arc::new(|_| {}),
        turn_model: None,
        voice_model: None,
        live: None,
    });
    assert!(app.pc.voice.set(channel).is_ok());
    (app, course)
}

async fn send(app: &Arc<App>, method: &str, token: &str, body: Value, from: &str) -> (StatusCode, Value) {
    send_to("/api/v1/talk/voice/session", app, method, token, body, from).await
}

async fn send_to(uri: &str, app: &Arc<App>, method: &str, token: &str, body: Value, from: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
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

/// The app's echo canceller (docs/plans/echo-canceller.md): on trial it is off until it is switched on, trusted it is on
/// from the start; the switch reaches the port and is kept, and an echo check made before it says nothing any more.
#[tokio::test]
async fn the_echo_canceller_is_as_the_system_has_it_until_it_is_switched() {
    for (canceller, trial) in [(Canceller::Trial, true), (Canceller::Working, false)] {
        let port = Arc::new(FakePort::default());
        port.set_no_echo_cancelling();
        port.give_canceller(canceller);
        let (app, _) = with_port(port.clone());
        assert_eq!(port.canceller_on(), Some(!trial), "told at the start");
        let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
        let kept = TalkVoice { echo: Some(EchoCheck { ok: false, at: 1 }), ..Default::default() };
        app.settings.set(&TALK_VOICE, &kept, None).unwrap();

        let voice = "/api/v1/talk/voice";
        let (status, seen) = send_to(voice, &app, "GET", &admin, Value::Null, "127.0.0.1").await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        let seen = &seen["message"];
        assert_eq!(seen["canceller"], json!({ "on": !trial, "trial": trial, "works": false }));
        assert_eq!((&seen["cancelsEcho"], &seen["echo"]["ok"]), (&json!(false), &json!(false)));

        let (status, seen) = send_to(voice, &app, "PUT", &admin, json!({ "canceller": trial }), "127.0.0.1").await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        let seen = &seen["message"];
        assert_eq!((port.canceller_on(), &seen["canceller"]["on"]), (Some(trial), &json!(trial)));
        assert!(seen.get("echo").is_none(), "the check was of the microphone as it was: {seen}");

        port.set_echo(Echo::Software);
        let (_, seen) = send_to(voice, &app, "GET", &admin, Value::Null, "127.0.0.1").await;
        let seen = &seen["message"];
        assert_eq!((&seen["cancelsEcho"], &seen["canceller"]["works"]), (&json!(true), &json!(true)));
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
        ..Small::default()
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
        ..Checked::default()
    });
    app.settings.set(&SENSE_MODELS, &models, None).unwrap();
    let (status, view) = call("PUT", "/api/v1/agent-first/aim", json!({ "mode": "on" })).await;
    assert_eq!((status, &view["message"]["small"]["aim"]["mode"]), (StatusCode::OK, &json!("on")), "{view}");
    assert_eq!(view["message"]["small"]["aim"]["check"]["right"], json!(47));
    let (_, view) = call("PUT", "/api/v1/agent-first/small", json!({ "provider": "nowhere", "model": "other" })).await;
    assert_eq!(view["message"]["small"]["aim"]["mode"], json!("shadow"), "a new model: in shadow again");
}

/// The decision model of «Чутьё» through the panel's routes (docs/plans/sense-decision-models.md, stage А): only a
/// decision model of a connected provider is taken; it is checked at once on every kind it takes, asked its own way at
/// its provider's address, three times a phrase; it has no switch of the person's; the models tried beside it are
/// decision models too; «Нет» takes it away. Each kind is checked twice (stage Б6): asked alone, and as a reading asks
/// it, and the view tells the two apart.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_decision_model_is_chosen_checked_and_taken_away_through_the_panels_routes() {
    use crate::dialog::sense_models::SenseModels;
    use duowave_brain::dialog::llm::decisions::tests::stub;
    use duowave_brain::sense::Kind;
    let (stub, url) = stub().await;
    // A model that says the same to everything: the face answers, not a screen command, the conversation's phrase.
    let even = |options: &[&str]| -> Value {
        let numbers: serde_json::Map<String, Value> = options
            .iter()
            .enumerate()
            .map(|(at, option)| (option.to_string(), json!(if at == 0 { 0.9 } else { 0.02 })))
            .collect();
        json!({ "type": "choice", "choice": options[0], "probabilities": numbers })
    };
    *stub.answer.lock().unwrap() = (
        200,
        json!({
            "model": "jev-test",
            "answers": {
                "who": even(&["self", "think", "agent"]),
                "screen": even(&["other", "screen"]),
                "act": even(&["home", "pause", "cancel", "status"]),
                "to": even(&["none"]),
            },
            "usage": { "input_tokens": 700, "output_tokens": 4 }
        }),
    );
    let app = App::build(Config::for_tests(&Env::from_pairs([("STATE_DIR", "")]))).unwrap();
    let admin = app.access.auth.setup("admin-password-1", "Мама", "test").await.unwrap().unwrap().token;
    let call = |method: &'static str, uri: String, body: Value| {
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
    let decider = || "/api/v1/agent-first/decider".to_string();
    let (status, view) = call("GET", decider(), json!({})).await;
    assert_eq!((status, &view["message"]["model"]), (StatusCode::OK, &Value::Null), "{view}");

    // A model server at an address of one's own, and a decision model named by hand on its card.
    let (status, added) =
        call("POST", "/api/v1/brain/providers".into(), json!({ "preset": "custom-openai", "baseUrl": url })).await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let provider = added["message"]["id"].as_str().unwrap().to_string();
    let (status, named) =
        call("PUT", format!("/api/v1/brain/providers/{provider}/decision-models"), json!({ "models": ["jev-test"] }))
            .await;
    assert_eq!((status, &named["message"]["decisionModels"]), (StatusCode::OK, &json!(["jev-test"])), "{named}");

    // A chat model is refused; the decision model is taken, and its checks begin.
    let (status, refused) = call("PUT", decider(), json!({ "provider": provider, "model": "chat-model" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(SenseModels::of(&app.settings).small, None);
    let (status, view) = call("PUT", decider(), json!({ "provider": provider, "model": "jev-test" })).await;
    assert_eq!((status, &view["message"]["model"]["model"]), (StatusCode::OK, &json!("jev-test")), "{view}");
    let kinds: Vec<&str> =
        view["message"]["kinds"].as_array().unwrap().iter().filter_map(|kind| kind["kind"].as_str()).collect();
    assert_eq!(kinds, ["agent", "screen", "act", "allow"]);
    assert!(view["message"]["kinds"].as_array().unwrap().iter().all(|kind| kind["mode"] == json!("shadow")), "{view}");
    for _ in 0..600 {
        let (_, view) = call("GET", decider(), json!({})).await;
        if view["message"]["checking"] == json!(false) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let small = SenseModels::of(&app.settings).small.expect("the decision model is set");
    assert!(small.decides);
    let agent = small.check_of(Kind::Agent).expect("its check of `agent` is kept").clone();
    assert_eq!((agent.total, agent.times, agent.passed), (54, Some(3), false), "{agent:?}");
    assert!(agent.right > 0 && agent.right < 54 && agent.bar.is_some() && agent.ms_median.is_some(), "{agent:?}");
    assert!(small.check_of(Kind::Screen).is_some() && small.check_of(Kind::Act).is_some());
    // The same phrases asked as a reading asks them: a check of its own for each kind.
    let in_a_reading = small.reading_of(Kind::Agent).expect("its check of `agent` in a reading is kept").clone();
    assert_eq!((in_a_reading.total, in_a_reading.times), (54, Some(3)), "{in_a_reading:?}");
    assert!(small.reading_of(Kind::Screen).is_some() && small.reading_of(Kind::Act).is_some());
    {
        let asked = stub.asked.lock().unwrap();
        assert!(
            asked.len() >= 54 * 3 * 2,
            "each phrase of `agent` three times, alone and in a reading: {}",
            asked.len()
        );
        assert!(asked.iter().all(|(path, ..)| path == "/v1/systemone"));
        // A reading names the place and asks the groups of tools beside the kind's own question.
        let readings = asked
            .iter()
            .filter_map(|(_, body, _)| serde_json::from_str::<Value>(body).ok())
            .filter(|body| body["state"].get("place").is_some())
            .collect::<Vec<_>>();
        assert!(readings.len() >= 54 * 3, "{}", readings.len());
        assert!(readings.iter().all(|body| body["questions"].get("groups").is_some()));
    }
    // The view tells the two ways of each kind apart: asked alone, and in one reading.
    let (_, view) = call("GET", decider(), json!({})).await;
    for kind in view["message"]["kinds"].as_array().unwrap() {
        let allow = kind["kind"] == json!("allow");
        assert_eq!(kind["reading"].is_null(), allow, "a dangerous question is asked alone only: {kind}");
        for way in ["alone", "reading"].into_iter().filter(|way| !(allow && *way == "reading")) {
            assert_eq!(kind[way]["mode"], json!("shadow"), "{kind}");
            assert!(kind[way]["check"]["total"].as_u64().is_some_and(|total| total > 0), "{way}: {kind}");
        }
        assert_eq!(kind["mode"], json!("shadow"), "it decides neither way yet: {kind}");
        assert_eq!(kind["check"], kind["alone"]["check"], "the check shown is the one of the way in use");
    }

    // A decision model has no switch, and the developer page's view tells it and the models tried beside it.
    let (status, refused) = call("PUT", "/api/v1/agent-first/aim".into(), json!({ "mode": "on" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    let tried = json!({ "models": [{ "provider": provider, "model": "jev-test" }] });
    let (status, view) = call("PUT", "/api/v1/agent-first/candidates".into(), tried).await;
    assert_eq!((status, view["message"]["candidates"].as_array().map(Vec::len)), (StatusCode::OK, Some(1)), "{view}");
    assert_eq!(view["message"]["small"]["decides"], json!(true));
    assert_eq!(view["message"]["decider"]["model"]["model"], json!("jev-test"));
    let chat = json!({ "models": [{ "provider": provider, "model": "chat-model" }] });
    let (status, _) = call("PUT", "/api/v1/agent-first/candidates".into(), chat).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The check button asks every kind again and answers with the view.
    let before = stub.asked.lock().unwrap().len();
    let (status, view) = call("POST", "/api/v1/agent-first/decider/check".into(), json!({})).await;
    assert_eq!((status, &view["message"]["checking"]), (StatusCode::OK, &json!(false)), "{view}");
    assert!(stub.asked.lock().unwrap().len() >= before + 54 * 3 * 2);

    // «Нет»: no decision model, and nothing left to check.
    let (status, view) = call("PUT", decider(), json!({})).await;
    assert_eq!((status, &view["message"]["model"]), (StatusCode::OK, &Value::Null), "{view}");
    assert_eq!(SenseModels::of(&app.settings).small, None);
    let (status, _) = call("POST", "/api/v1/agent-first/decider/check".into(), json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
