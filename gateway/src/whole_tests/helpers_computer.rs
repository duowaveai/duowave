//! A computer of the home led from its hub (`helpers/computer.rs`), the computer played by the test: what is chosen for
//! one that sleeps, who may choose, an older one. What the computer itself does when it is asked:
//! computer/tests/home_server_computer.rs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::home_character::{key, send};
use crate::app::App;
use crate::config::{Config, Env};
use crate::core::events::GatewayEvent;
use crate::course::{self, kinds};
use crate::helpers::contract::Ability;
use crate::helpers::tests::KEY;
use crate::helpers::{AddInput, HelperKind};
use crate::platform::http::Provides;
use crate::settings::definitions::{WaitingUpdate, COMPUTERS_WAITING, HELPERS, HELPERS_CHOSEN};

/// The computer's own id, as its contract says it.
const MAC: &str = "g-mac";

/// The home's Mac as its hub reaches it.
#[derive(Default)]
pub(super) struct Mac {
    url: String,
    /// Off the line: its status misses, and a call gets the link's plain words instead of an answer.
    away: AtomicBool,
    /// Its contract's version and its DuoWave's.
    pub(super) contract: Mutex<u64>,
    pub(super) version: Mutex<String>,
    /// The version its own feed offers it, and the speakers it updates.
    pub(super) offer: Mutex<Option<String>>,
    pub(super) speakers: Mutex<Value>,
    /// The model it recognizes speech with, by the name its contract says, and the voice it speaks in.
    hears: Mutex<String>,
    speaks: Mutex<String>,
    /// More of its models than most tests need, by their list: cards of `asr` and `tts` go after its own, anything else
    /// of `models` takes the place of its own.
    more: Mutex<Value>,
    /// What it was asked to change: the way, and the body.
    asked: Mutex<Vec<(String, Value)>>,
    /// What it answers to the next change instead of taking it.
    says: Mutex<Option<(StatusCode, Value)>>,
}

impl Mac {
    pub(super) fn asked(&self) -> Vec<(String, Value)> {
        self.asked.lock().unwrap().clone()
    }

    pub(super) fn say(&self, status: StatusCode, body: Value) {
        *self.says.lock().unwrap() = Some((status, body));
    }

    pub(super) fn has(&self, more: Value) {
        *self.more.lock().unwrap() = more;
    }

    fn status(&self) -> Value {
        json!({
            "version": *self.version.lock().unwrap(), "peerApi": 2, "asr": true, "tts": true, "llm": false, "os": "mac",
            "contract": {
                "version": *self.contract.lock().unwrap(),
                "helper": { "id": MAC, "name": "Мак в кабинете" },
                "abilities": [
                    { "id": "hearing", "ready": true, "details": { "title": *self.hears.lock().unwrap() } },
                    { "id": "voice", "ready": true }
                ],
            }
        })
    }

    fn computer(&self) -> Value {
        let (hears, speaks) = (self.hears.lock().unwrap().clone(), self.speaks.lock().unwrap().clone());
        let its = speaks.split('/').next().unwrap_or_default().to_string();
        let mut computer = json!({
            "os": "mac", "version": *self.version.lock().unwrap(), "hearing": "here", "voice": "here",
            "update": {
                "current": *self.version.lock().unwrap(), "installing": false, "canInstall": true,
                "available": self.offer.lock().unwrap().as_ref().map(|version| json!({ "version": version })),
            },
            "speakers": *self.speakers.lock().unwrap(),
            "models": {
                "asr": [
                    { "id": "gigaam-v4", "model": "v4_rnnt", "title": "GigaAM v4 RNNT", "active": hears == "gigaam-v4" },
                    { "id": "gigaam-v4-ctc", "model": "v4_ctc", "title": "GigaAM v4 CTC", "active": hears == "gigaam-v4-ctc" }
                ],
                "tts": [
                    { "id": "silero-ru", "engine": "silero", "title": "Silero", "active": its == "silero-ru",
                      "installed": true, "locale": "ru_RU", "voices": [
                        { "id": "silero-ru/xenia", "name": "Ксения", "sex": "female" },
                        { "id": "silero-ru/baya", "name": "Байя", "sex": "female" }
                    ] },
                    { "id": "piper-irina", "engine": "piper", "title": "Ирина", "description": "Среднее качество · ru_RU",
                      "active": its == "piper-irina", "installed": false, "locale": "ru_RU",
                      "needs": { "kind": "file", "title": "Ирина", "downloadMb": 60 },
                      "voices": [{ "id": "piper-irina", "name": "Ирина" }] }
                ],
                "ttsActive": { "modelId": its, "voiceId": speaks },
                "localAsr": { "model": "v4_rnnt", "bytes": 5, "total": 10, "installed": ["v4_rnnt"] },
                "downloads": [{ "id": "x", "bytes": 1 }]
            }
        });
        for (name, more) in self.more.lock().unwrap().as_object().into_iter().flatten() {
            let its = &mut computer["models"][name];
            match (its.as_array_mut(), more.as_array()) {
                (Some(cards), Some(more)) => cards.extend(more.iter().cloned()),
                _ => *its = more.clone(),
            }
        }
        computer
    }

    async fn led(&self, method: axum::http::Method, path: String, body: Value) -> Response {
        if self.away.load(Ordering::SeqCst) {
            return (StatusCode::SERVICE_UNAVAILABLE, "не на связи").into_response();
        }
        if method == axum::http::Method::GET {
            return axum::Json(self.computer()).into_response();
        }
        let what = format!("{method} {}", path.trim_start_matches("/home/v1/computer"));
        self.asked.lock().unwrap().push((what.clone(), body.clone()));
        let says = self.says.lock().unwrap().take();
        let changed = match what.as_str() {
            "PUT /hearing" => Some((&self.hears, &body["model"])),
            "PUT /voice" => Some((&self.speaks, &body["voiceId"])),
            _ => None,
        };
        if let Some((what, to)) = changed.filter(|_| says.is_none()) {
            *what.lock().unwrap() = to.as_str().unwrap_or_default().to_string();
        }
        match says {
            Some((status, body)) => (status, axum::Json(body)).into_response(),
            None if what == "POST /speech" => ([("content-type", "audio/wav")], &b"RIFF-voice"[..]).into_response(),
            None => axum::Json(json!({ "taken": true, "version": "0.47.0" })).into_response(),
        }
    }
}

pub(super) async fn mac() -> Arc<Mac> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mac = Arc::new(Mac {
        url: format!("http://{}", listener.local_addr().unwrap()),
        contract: Mutex::new(5),
        version: Mutex::new("0.46.0".into()),
        hears: Mutex::new("gigaam-v4".into()),
        speaks: Mutex::new("silero-ru/xenia".into()),
        speakers: Mutex::new(json!([])),
        ..Mac::default()
    });
    let (looked, led) = (mac.clone(), mac.clone());
    let status = move || {
        let mac = looked.clone();
        async move {
            match mac.away.load(Ordering::SeqCst) {
                true => Err(StatusCode::INTERNAL_SERVER_ERROR),
                false => Ok(axum::Json(mac.status())),
            }
        }
    };
    let led = move |method: axum::http::Method, uri: axum::http::Uri, body: axum::body::Bytes| {
        let mac = led.clone();
        async move {
            let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
            mac.led(method, uri.path().to_string(), body).await
        }
    };
    let router = Router::new().route("/home/v1/status", get(status)).fallback(led);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    mac
}

/// The hub on a speaker with this Mac in its home, watching for it; the Mac's entry.
pub(super) async fn hub(mac: &Arc<Mac>) -> (Arc<App>, String) {
    hub_with(mac, &[("DUOWAVE_ROLE", "station")]).await
}

pub(super) async fn hub_with(mac: &Arc<Mac>, pairs: &[(&str, &str)]) -> (Arc<App>, String) {
    let base = [("STATE_DIR", ""), ("PLUGINS_BUNDLED", "false")];
    let env = Env::from_pairs(base.into_iter().chain(pairs.iter().copied()));
    let app = App::build(Config::for_tests(&env)).unwrap();
    let weak = Arc::downgrade(&app);
    crate::helpers::computer::watch(&app.events, move || {
        let app = weak.upgrade()?;
        Some((app.provide(), app.provide()))
    });
    let add = AddInput { url: mac.url.clone(), key: KEY.into(), kind: Some(HelperKind::Home), ..AddInput::default() };
    let id = app.helpers.add(add, None).await.unwrap();
    app.helpers.check(&id).await.unwrap();
    (app, id)
}

/// The Mac falls asleep: two looks in a row without an answer.
pub(super) async fn asleep(app: &App, mac: &Mac, id: &str) {
    mac.away.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        let _ = app.helpers.check(id).await;
    }
}

pub(super) async fn awake(app: &App, mac: &Mac, id: &str) {
    mac.away.store(false, Ordering::SeqCst);
    app.helpers.check(id).await.unwrap();
}

/// Waits until this holds: the watch gives what waits half a second after the computer is back.
pub(super) async fn until(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..200 {
        if holds() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("not in time: {what}");
}

fn waits(app: &App) -> Value {
    json!(app.settings.get(&COMPUTERS_WAITING, None).unwrap_or_default().remove(MAC))
}

pub(super) fn events(app: &App, kind: &str) -> Vec<Value> {
    let filter = course::Filter { kinds: vec![kind.into()], ..Default::default() };
    course::flush(&app.db);
    course::read(&app.db, &filter).unwrap().into_iter().filter_map(|kept| kept.event.data).collect()
}

#[tokio::test]
async fn a_computers_models_are_read_and_changed_from_its_hub() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let (viewer, owner) = (key(&app, &["station.view"]), key(&app, &["*"]));
    let at = |what: &str| format!("/api/v1/helpers/{id}/computer{what}");

    // Its system and its version are kept for when it sleeps, and the list of devices knows its system.
    let entry = app.settings.get(&HELPERS, None).unwrap().into_iter().find(|entry| entry.id == id).unwrap();
    assert_eq!((entry.os.as_deref(), entry.program.as_deref()), (Some("mac"), Some("0.46.0")));
    let (_, devices) = send(&app, "GET", "/api/v1/home/devices", &owner, Value::Null).await;
    let device = devices["devices"].as_array().unwrap().iter().find(|device| device["gatewayId"] == MAC).unwrap();
    assert_eq!(device["os"], "mac", "{device}");

    let (status, view) = send(&app, "GET", &at(""), &viewer, Value::Null).await;
    assert_eq!((status, &view["state"], &view["waits"]), (StatusCode::OK, &json!("up"), &json!({})), "{view}");
    assert_eq!(view["computer"]["models"]["asr"][0]["title"], "GigaAM v4 RNNT");

    // Whoever may only look changes nothing.
    let choice = json!({ "model": "gigaam-v4-ctc" });
    for (method, what) in [("PUT", "/hearing"), ("PUT", "/voice"), ("POST", "/update"), ("DELETE", "/hearing")] {
        let (status, _) = send(&app, method, &at(what), &viewer, choice.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {what}");
    }
    assert!(mac.asked().is_empty());

    // Another model chosen: the list of helpers names it with the answer itself, not at the hub's next look, and the
    // open panels are told of it.
    let names = |list: Value| list["helpers"][0]["abilities"][0]["details"]["title"].clone();
    let (_, before) = send(&app, "GET", "/api/v1/helpers", &owner, Value::Null).await;
    assert_eq!(names(before), "gigaam-v4");
    let mut heard = app.events.subscribe();
    let (status, told) = send(&app, "PUT", &at("/hearing"), &owner, choice).await;
    assert_eq!((status, &told["taken"]), (StatusCode::OK, &json!(true)), "{told}");
    let (_, after) = send(&app, "GET", "/api/v1/helpers", &owner, Value::Null).await;
    assert_eq!(names(after), "gigaam-v4-ctc");
    let mut news = Vec::new();
    while let Ok(event) = heard.try_recv() {
        if let GatewayEvent::HelpersChanged { change, .. } = &*event {
            news.push(change.clone());
        }
    }
    assert_eq!(news, ["models"], "once, and what it gives is as it was");
    assert_eq!(mac.asked(), [("PUT /hearing".into(), json!({ "model": "gigaam-v4-ctc" }))], "no time: it is now");
    let changed = events(&app, kinds::DEVICE_CHANGED);
    assert_eq!((&changed[0]["to"], &changed[0]["outcome"]), (&json!("GigaAM v4 CTC"), &json!("taken")), "{changed:?}");

    // What the voice needs is the computer's own answer, passed on whole; nothing is kept of it.
    let needs = json!({ "code": "conflict", "message": "Голос нужно скачать.", "errors": { "needs": { "mb": 60 } } });
    mac.say(StatusCode::CONFLICT, needs);
    let voice = json!({ "modelId": "silero-ru", "voiceId": "silero-ru/baya", "install": true });
    let (status, told) = send(&app, "PUT", &at("/voice"), &owner, voice).await;
    assert_eq!((status, told), (StatusCode::CONFLICT, json!("Голос нужно скачать.")));
    let asked = mac.asked().pop().unwrap().1;
    assert_eq!((&asked["voiceId"], &asked["install"]), (&json!("silero-ru/baya"), &json!(true)));
    assert_eq!(waits(&app), Value::Null);

    let (status, _) = send(&app, "GET", "/api/v1/helpers/nobody/computer", &owner, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_choice_made_while_the_computer_sleeps_is_given_once_when_it_is_back() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = key(&app, &["*"]);
    let at = |what: &str| format!("/api/v1/helpers/{id}/computer{what}");
    until("its models are kept", || app.settings.get(&crate::settings::definitions::COMPUTERS_KNOWN, None).is_some())
        .await;
    // Not taken from it now, and to be: the choice brings the work with it.
    let kept_from = crate::helpers::Change { without: Some(vec![Ability::Hearing]), ..Default::default() };
    app.helpers.update(&id, kept_from, None).unwrap();
    asleep(&app, &mac, &id).await;

    let (_, view) = send(&app, "GET", &at(""), &owner, Value::Null).await;
    assert_eq!(view["state"], "away", "{view}");
    assert!(view["at"].is_string(), "{view}");
    let kept = &view["computer"]["models"];
    assert_eq!(kept["asr"][1]["title"], "GigaAM v4 CTC", "its models as it said them last");
    assert_eq!((&kept["downloads"], &kept["localAsr"]["bytes"]), (&Value::Null, &Value::Null), "nothing of a moment");

    let choice = json!({ "model": "gigaam-v4-ctc", "take": true });
    let (status, told) = send(&app, "PUT", &at("/hearing"), &owner, choice).await;
    assert_eq!((status, &told["waits"]["hearing"]["title"]), (StatusCode::ACCEPTED, &json!("GigaAM v4 CTC")), "{told}");
    // Only what it said it has is kept for it.
    let (status, _) = send(&app, "PUT", &at("/hearing"), &owner, json!({ "model": "gigaam-v9" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Called off, and chosen again.
    let (_, told) = send(&app, "DELETE", &at("/hearing"), &owner, Value::Null).await;
    assert_eq!((told, waits(&app)), (json!({ "waits": {} }), Value::Null));
    let choice = json!({ "model": "gigaam-v4-ctc", "take": true });
    send(&app, "PUT", &at("/hearing"), &owner, choice).await;
    assert!(mac.asked().is_empty());

    awake(&app, &mac, &id).await;
    until("the choice is given", || !mac.asked().is_empty()).await;
    until("nothing waits", || waits(&app).is_null()).await;
    let asked = mac.asked();
    assert_eq!((&asked[0].0, &asked[0].1["model"]), (&"PUT /hearing".to_string(), &json!("gigaam-v4-ctc")));
    assert!(asked[0].1["ago"].is_u64(), "how long ago it was made: {asked:?}");
    until("the work goes to it", || {
        app.settings.get(&HELPERS_CHOSEN, None).unwrap_or_default().get("hearing") == Some(&id)
    })
    .await;
    assert!(app.helpers.entry(&id).unwrap().without.is_empty());

    asleep(&app, &mac, &id).await;
    awake(&app, &mac, &id).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(mac.asked().len(), 1, "given once");
    let outcomes: Vec<Value> =
        events(&app, kinds::DEVICE_CHANGED).iter().map(|event| event["outcome"].clone()).collect();
    assert_eq!(outcomes, [Value::Null, json!("called_off"), Value::Null, json!("taken")]);
}

#[tokio::test]
async fn a_later_choice_on_the_computer_stays_and_a_refused_one_is_not_given_again() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = key(&app, &["*"]);
    let at = |what: &str| format!("/api/v1/helpers/{id}/computer{what}");
    until("its models are kept", || app.settings.get(&crate::settings::definitions::COMPUTERS_KNOWN, None).is_some())
        .await;
    asleep(&app, &mac, &id).await;
    let voice = json!({ "modelId": "silero-ru", "voiceId": "silero-ru/baya" });
    let (status, told) = send(&app, "PUT", &at("/voice"), &owner, voice.clone()).await;
    assert_eq!((status, &told["waits"]["voice"]["title"]), (StatusCode::ACCEPTED, &json!("Silero, Байя")), "{told}");
    mac.say(StatusCode::OK, json!({ "taken": false, "why": "later" }));
    awake(&app, &mac, &id).await;
    until("the later one stays", || waits(&app).is_null()).await;
    assert_eq!(mac.asked()[0].1["install"], true, "its download was agreed to with the choice");
    assert_eq!(events(&app, kinds::DEVICE_CHANGED).last().unwrap()["outcome"], "later");

    asleep(&app, &mac, &id).await;
    send(&app, "PUT", &at("/voice"), &owner, voice).await;
    mac.say(StatusCode::PRECONDITION_REQUIRED, json!({ "code": "x", "message": "Мало памяти." }));
    awake(&app, &mac, &id).await;
    until("why it was not taken is kept", || waits(&app)["voice"]["why"] == "Мало памяти.").await;
    asleep(&app, &mac, &id).await;
    awake(&app, &mac, &id).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(mac.asked().len(), 2, "a refused one is not given again");
}

#[tokio::test]
async fn an_older_computer_and_one_the_home_does_not_use_are_not_led_from_here() {
    let mac = mac().await;
    *mac.contract.lock().unwrap() = 4;
    let (app, id) = hub(&mac).await;
    let owner = key(&app, &["*"]);
    let at = |what: &str| format!("/api/v1/helpers/{id}/computer{what}");
    let (status, view) = send(&app, "GET", &at(""), &owner, Value::Null).await;
    assert_eq!((status, &view["state"], &view["computer"]), (StatusCode::OK, &json!("older"), &Value::Null), "{view}");
    let (status, why) = send(&app, "PUT", &at("/hearing"), &owner, json!({ "model": "gigaam-v4-ctc" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(why.as_str().unwrap().contains("старая версия DuoWave"), "{why}");
    let (status, _) = send(&app, "POST", &at("/update"), &owner, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);

    *mac.contract.lock().unwrap() = 5;
    app.helpers.check(&id).await.unwrap();
    app.helpers.update(&id, crate::helpers::Change { enabled: Some(false), ..Default::default() }, None).unwrap();
    let (_, view) = send(&app, "GET", &at(""), &owner, Value::Null).await;
    assert_eq!(view["state"], "off", "{view}");
    let (status, _) = send(&app, "PUT", &at("/hearing"), &owner, json!({ "model": "gigaam-v4-ctc" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(mac.asked().is_empty());

    // An older version was put on it again: what it told while it was newer is not how it works now.
    app.helpers.update(&id, crate::helpers::Change { enabled: Some(true), ..Default::default() }, None).unwrap();
    app.helpers.check(&id).await.unwrap();
    until("its models are kept", || app.settings.get(&crate::settings::definitions::COMPUTERS_KNOWN, None).is_some())
        .await;
    *mac.contract.lock().unwrap() = 4;
    app.helpers.check(&id).await.unwrap();
    let (_, view) = send(&app, "GET", &at(""), &owner, Value::Null).await;
    assert_eq!((&view["state"], &view["computer"]), (&json!("older"), &Value::Null), "{view}");
}

#[tokio::test]
async fn an_update_waits_a_day_and_no_longer_and_its_new_version_is_told() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = key(&app, &["*"]);
    let at = |what: &str| format!("/api/v1/helpers/{id}/computer{what}");
    until("its models are kept", || app.settings.get(&crate::settings::definitions::COMPUTERS_KNOWN, None).is_some())
        .await;
    asleep(&app, &mac, &id).await;
    let (status, told) = send(&app, "POST", &at("/update"), &owner, json!({})).await;
    assert_eq!((status, told["waits"]["update"].is_object()), (StatusCode::ACCEPTED, true), "{told}");

    // Asked more than a day ago: nobody expects it any more.
    let old = chrono::Utc::now() - chrono::TimeDelta::hours(25);
    let mut waiting = app.settings.get(&COMPUTERS_WAITING, None).unwrap();
    waiting.get_mut(MAC).unwrap().update =
        Some(WaitingUpdate { at: crate::utils::time::iso(old), ..WaitingUpdate::default() });
    app.settings.set(&COMPUTERS_WAITING, &waiting, None).unwrap();
    awake(&app, &mac, &id).await;
    until("the old one is dropped", || waits(&app).is_null()).await;
    assert!(mac.asked().is_empty());

    // A fresh one is given, and is told as going until the new version is seen.
    asleep(&app, &mac, &id).await;
    send(&app, "POST", &at("/update"), &owner, json!({ "what": "all" })).await;
    awake(&app, &mac, &id).await;
    until("the computer took it", || waits(&app)["update"]["given"].is_string()).await;
    let asked = mac.asked();
    assert_eq!((&asked[0].0, &asked[0].1["what"]), (&"POST /update".to_string(), &json!("all")));
    assert_eq!(waits(&app)["update"]["to"], "0.47.0");
    *mac.version.lock().unwrap() = "0.47.0".into();
    app.helpers.check(&id).await.unwrap();
    until("it runs the new version", || waits(&app).is_null()).await;
    let updated = events(&app, kinds::DEVICE_UPDATED);
    assert_eq!(updated.len(), 1, "{updated:?}");
    let told = [&updated[0]["from"], &updated[0]["to"], &updated[0]["by"], &updated[0]["outcome"]];
    assert_eq!(told, [&json!("0.46.0"), &json!("0.47.0"), &json!("hub"), &json!("done")]);

    // One the computer has nothing newer for: said, and nothing is kept.
    mac.say(StatusCode::OK, json!({ "taken": false, "why": "latest", "version": "0.47.0" }));
    let (status, told) = send(&app, "POST", &at("/update"), &owner, json!({})).await;
    assert_eq!((status, &told["why"]), (StatusCode::OK, &json!("latest")), "{told}");
    assert_eq!(waits(&app), Value::Null);
    // Removed from the home: what was kept of it goes.
    app.helpers.remove(&id, None).unwrap();
    let known = app.settings.get(&crate::settings::definitions::COMPUTERS_KNOWN, None).unwrap_or_default();
    assert!(known.is_empty());
}

/// «Послушать» at a voice of a far computer (docs/plans/hub-and-devices.md, stage 5): its sound comes through as it is,
/// its refusal in its own words, and a sleeping one says nothing.
#[tokio::test]
async fn a_far_computers_voice_is_heard_through_the_hub_before_it_is_chosen() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let (member, stranger) = (key(&app, &["use:chat"]), key(&app, &["station.view"]));
    let path = format!("/api/v1/helpers/{id}/computer/speech");
    let asked = json!({ "text": "Привет", "modelId": "silero-ru", "voiceId": "silero-ru/baya" });
    let say = |key: &str| {
        let request = Request::post(&path).header("content-type", "application/json").header("authorization", key);
        let mut request = request.body(HttpBody::from(asked.to_string())).unwrap();
        request.extensions_mut().insert(ConnectInfo(std::net::SocketAddr::from(([192, 168, 1, 20], 5000))));
        crate::app::router(app.clone()).oneshot(request)
    };
    let answer = say(&member).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(answer.headers()["content-type"], "audio/wav");
    assert_eq!(&answer.into_body().collect().await.unwrap().to_bytes()[..], b"RIFF-voice");
    assert_eq!(mac.asked(), [("POST /speech".into(), asked.clone())]);
    assert_eq!(say(&stranger).await.unwrap().status(), StatusCode::FORBIDDEN);

    mac.say(StatusCode::CONFLICT, json!({ "message": "Голос запускается: попробуйте через несколько секунд." }));
    let (status, why) = send(&app, "POST", &path, &member, asked.clone()).await;
    assert_eq!((status, why), (StatusCode::CONFLICT, json!("Голос запускается: попробуйте через несколько секунд.")));

    asleep(&app, &mac, &id).await;
    let (status, why) = send(&app, "POST", &path, &member, asked).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{why}");
    assert!(why.as_str().unwrap().contains("не на связи"), "{why}");
}
