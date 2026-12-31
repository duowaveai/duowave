//! One list of who hears and who speaks (`helpers/choices`, docs/plans/phone-live-voice.md, section 2): a speaker's hub
//! with a Mac in its home, the services, Yandex, DuoWave by subscription; on a computer its own models.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::helpers_computer::{asleep, hub, mac, until};
use super::home_character::key;
use super::phone_samples::{are_kept, Sample};
use crate::app::App;
use crate::core::events::GatewayEvent;
use crate::settings::definitions::{COMPUTERS_KNOWN, HELPERS_CHOSEN, LANGUAGE, PACKAGES_CATALOG, VOICE_PROVIDER};

pub(crate) const CHOICES: &str = "/api/v1/speech/choices";

/// Whoever asks the hub, with their rights.
pub(crate) struct Asks<'a> {
    app: &'a Arc<App>,
    key: String,
}

impl<'a> Asks<'a> {
    pub(crate) fn with(app: &'a Arc<App>, rights: &[&str]) -> Asks<'a> {
        Asks { app, key: key(app, rights) }
    }

    async fn raw(&self, method: &str, uri: &str, body: Value) -> (StatusCode, String, Vec<u8>) {
        let request = Request::builder().method(method).uri(uri).header("content-type", "application/json");
        let request = request.header("authorization", &self.key);
        let sent = if body.is_null() { HttpBody::empty() } else { HttpBody::from(body.to_string()) };
        let mut request = request.body(sent).unwrap();
        let from = std::net::SocketAddr::from(([192, 168, 1, 20], 5000));
        request.extensions_mut().insert(ConnectInfo(from));
        let response = crate::app::router(self.app.clone()).oneshot(request).await.unwrap();
        let kind = response.headers().get("content-type").map(|kind| kind.to_str().unwrap().to_string());
        let status = response.status();
        (status, kind.unwrap_or_default(), response.into_body().collect().await.unwrap().to_bytes().to_vec())
    }

    /// The whole answer in its envelope, as a phone gets it.
    pub(crate) async fn send(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        let (status, _, bytes) = self.raw(method, uri, body).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    pub(crate) async fn list(&self, part: &str) -> Value {
        let (status, body) = self.send("GET", &format!("{CHOICES}?part={part}"), Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["message"].clone()
    }

    /// A press that is taken: the list after it.
    pub(crate) async fn press(&self, body: Value) -> Value {
        let (status, told) = self.send("PUT", CHOICES, body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}: {told}");
        told["message"].clone()
    }

    /// A press that needs something first: its status, and what.
    pub(crate) async fn needs(&self, body: Value) -> (StatusCode, Value) {
        let (status, told) = self.send("PUT", CHOICES, body).await;
        (status, told["errors"]["needs"].clone())
    }
}

pub(crate) fn of<'a>(list: &'a Value, what: &str, id: &str) -> &'a Value {
    list[what].as_array().unwrap().iter().find(|one| one["id"] == id).unwrap_or(&Value::Null)
}

pub(crate) fn ids(list: &Value, what: &str) -> Vec<String> {
    list[what].as_array().unwrap().iter().map(|one| one["id"].as_str().unwrap().to_string()).collect()
}

fn chosen(app: &App, what: &str) -> Option<String> {
    app.settings.get(&HELPERS_CHOSEN, None).unwrap_or_default().remove(what)
}

/// The models of the Mac are kept for when it sleeps.
async fn known(app: &App) {
    until("its models are kept", || app.settings.get(&COMPUTERS_KNOWN, None).is_some()).await;
}

#[tokio::test]
async fn the_list_has_everybody_who_can_and_who_does_it_now() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let (viewer, owner) = (Asks::with(&app, &["station.view"]), Asks::with(&app, &["*"]));
    let nobody = Asks::with(&app, &["home.models"]);
    assert_eq!(nobody.send("GET", &format!("{CHOICES}?part=voice"), Value::Null).await.0, StatusCode::FORBIDDEN);

    let list = viewer.list("hearing").await;
    let clouds = ["openai", "openrouter", "gemini", "elevenlabs", "soniox", "groq", "mistral"];
    let who: Vec<&str> = [id.as_str()].into_iter().chain(clouds).collect();
    assert_eq!(
        (ids(&list, "groups"), &list["may"], &list["part"]),
        (to_strings(&who), &json!(false), &json!("hearing"))
    );
    let its = of(&list, "groups", &id);
    assert_eq!(
        (&its["kind"], &its["state"], &its["both"]),
        (&json!("computer"), &json!("ready"), &json!(true)),
        "{its}"
    );
    assert_eq!(ids(&list, "items"), [format!("{id}:gigaam-v4"), format!("{id}:gigaam-v4-ctc")]);
    let now = json!({ "id": format!("{id}:gigaam-v4"), "group": id, "title": "GigaAM v4 RNNT", "by": its["title"] });
    assert_eq!((&list["now"], &list["together"]), (&now, &json!(false)));

    // A service without a key: nothing of it yet, and all that a person wants to know before they give one.
    let openai = of(&list, "groups", "openai");
    assert_eq!((&openai["state"], &openai["both"], &openai["live"]), (&json!("key"), &json!(true), &json!(true)));
    assert_eq!((&openai["hour"], &openai["forget"]), (&json!(0.27), &Value::Null));
    assert_eq!(openai["key"], json!({ "page": "https://platform.openai.com/api-keys", "begins": ["sk-"] }));
    assert_eq!(openai["goes"], "Ваши фразы будут уходить в OpenAI, и сервис берёт за это деньги.");
    assert!(of(&list, "groups", "gemini")["note"].is_string());
    assert_eq!(of(&list, "groups", "groq")["both"], false);

    // Alice speaks until another is chosen, and only aloud on a speaker.
    let list = owner.list("voice").await;
    assert_eq!(
        (&list["may"], &list["now"]["title"], &list["now"]["by"]),
        (&json!(true), &json!("Алиса"), &json!("Яндекс"))
    );
    assert_eq!(of(&list, "items", "yandex:voice")["listen"], Value::Null);
    assert_eq!(of(&list, "groups", "groq"), &Value::Null, "it has no voices");
    let xenia = json!({
        "id": format!("{id}:silero-ru/xenia"), "group": id, "title": "Ксения", "model": "Silero", "languages": ["ru"],
        "sex": "female", "state": "ready", "listen": true,
    });
    assert_eq!(of(&list, "items", &format!("{id}:silero-ru/xenia")), &xenia);
    let irina = of(&list, "items", &format!("{id}:piper-irina"));
    assert_eq!(
        (&irina["state"], &irina["mb"], &irina["about"]),
        (&json!("download"), &json!(60), &json!("Среднее качество"))
    );

    // The live talk is off, and says with whom it would be.
    let live = &list["live"];
    assert_eq!(
        (&live["on"], &live["group"], &live["state"]),
        (&json!(false), &json!("openai"), &json!("key")),
        "{live}"
    );
    assert_eq!((&live["voice"], &live["hour"], &live["problem"]), (&json!("Marin"), &json!(3.0), &Value::Null));
    assert_eq!(live["goes"], openai["talk"]["goes"]);

    // Yandex hears for our answers only where he and they live side by side, and is not there to choose in «Ваш ИИ».
    app.modes.switch(Some(&json!("gateway")), None).unwrap();
    let list = owner.press(json!({ "part": "hearing", "id": "yandex:hearing" })).await;
    assert_eq!((&list["now"]["group"], &list["now"]["title"]), (&json!("yandex"), &json!("Яндекс")), "{list}");
    app.modes.switch(Some(&json!("own")), None).unwrap();
    let yandex = of(&owner.list("voice").await, "groups", "yandex").clone();
    assert_eq!((&yandex["state"], yandex["why"].is_string()), (&json!("closed"), true), "{yandex}");
}

fn to_strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| one.to_string()).collect()
}

#[tokio::test]
async fn one_press_gives_the_work_and_the_model_and_both_parts_when_asked() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let (viewer, owner) = (Asks::with(&app, &["station.view", "models.manage"]), Asks::with(&app, &["*"]));
    let of_mac = |rest: &str| format!("{id}:{rest}");
    let ctc = json!({ "part": "hearing", "id": of_mac("gigaam-v4-ctc") });
    assert_eq!(viewer.send("PUT", CHOICES, ctc.clone()).await.0, StatusCode::FORBIDDEN, "who does it is a choice too");
    assert!(mac.asked().is_empty() && chosen(&app, "hearing").is_none());
    for unknown in [of_mac("gigaam-v9"), "nobody:1".into(), String::new()] {
        let (status, told) = owner.send("PUT", CHOICES, json!({ "part": "hearing", "id": unknown })).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}: {told}");
    }

    let list = owner.press(ctc).await;
    assert_eq!((&list["now"]["title"], chosen(&app, "hearing")), (&json!("GigaAM v4 CTC"), Some(id.clone())), "{list}");
    assert_eq!(mac.asked(), [("PUT /hearing".into(), json!({ "model": "gigaam-v4-ctc" }))]);

    // Without a key nothing changes, and the service that wants it is named.
    let both = json!({ "part": "hearing", "id": "openai:gpt-transcribe", "both": true });
    assert_eq!(owner.needs(both.clone()).await, (StatusCode::CONFLICT, json!({ "key": "openai" })));
    app.secrets.set("llm:openai:key", Some("sk-test")).unwrap();
    app.secrets.set("llm:groq:key", Some("gsk_test")).unwrap();
    let list = owner.list("hearing").await;
    let openai = of(&list, "groups", "openai");
    assert_eq!((&openai["state"], &openai["key"], &openai["forget"]), (&json!("ready"), &Value::Null, &json!(true)));

    let list = owner.press(both).await;
    assert_eq!((&list["now"]["id"], &list["together"]), (&json!("openai:gpt-transcribe"), &json!(true)), "{list}");
    let list = owner.list("voice").await;
    assert_eq!((&list["now"]["title"], &list["now"]["by"]), (&json!("Marin"), &json!("OpenAI")), "its usual voice");
    assert_eq!((&list["live"]["on"], &list["live"]["state"]), (&json!(false), &json!("ready")));
    let marin = of(&list, "items", "openai:marin");
    assert_eq!((&marin["live"], &marin["listen"]), (&json!(true), &json!(true)), "{marin}");

    // Another voice of the same service, which the live talk would have too.
    let list = owner.press(json!({ "part": "voice", "id": "openai:cedar" })).await;
    assert_eq!((&list["now"]["title"], &list["live"]["voice"]), (&json!("Cedar"), &json!("Cedar")));

    // One that only hears cannot do both, and what it could do is not done by halves.
    let groq = json!({ "part": "hearing", "id": "groq:whisper-large-v3", "both": true });
    let (status, told) = owner.send("PUT", CHOICES, groq).await;
    assert_eq!((status, &told["message"]), (StatusCode::CONFLICT, &json!("«Groq» не умеет и слушать, и говорить.")));
    assert_eq!(owner.list("hearing").await["now"]["by"], "OpenAI");

    // The Mac again with a voice of its own: it hears with what it heard before.
    let list = owner.press(json!({ "part": "voice", "id": of_mac("silero-ru/baya"), "both": true })).await;
    assert_eq!((&list["now"]["title"], &list["together"]), (&json!("Байя"), &json!(true)), "{list}");
    let asked: Vec<(String, Value)> = mac.asked().split_off(1);
    let voice = json!({ "modelId": "silero-ru", "voiceId": "silero-ru/baya", "install": false, "anyway": false });
    let hearing = json!({ "model": "gigaam-v4-ctc" });
    assert_eq!(asked, [("PUT /voice".to_string(), voice), ("PUT /hearing".to_string(), hearing)]);

    // Alice's voice for the speakers.
    let list = owner.press(json!({ "part": "voice", "id": "yandex:voice" })).await;
    assert_eq!(
        (&list["now"]["group"], app.settings.get(&VOICE_PROVIDER, None).as_deref()),
        (&json!("yandex"), Some("yandex"))
    );
}

#[tokio::test]
async fn what_a_voice_needs_first_is_asked_before_anything_changes() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    let irina = |more: Value| {
        let mut press = json!({ "part": "voice", "id": format!("{id}:piper-irina") });
        press.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        press
    };
    let needs = json!({ "title": "Ирина", "mb": 60 });
    assert_eq!(owner.needs(irina(Value::Null)).await, (StatusCode::CONFLICT, needs.clone()));
    assert!(mac.asked().is_empty());

    // The computer itself knows better what it needs, and says it at length.
    let at_length =
        json!({ "needs": { "kind": "engine", "title": "Ирина", "downloadMb": 60, "engine": "piper", "minutes": 1 } });
    mac.say(
        StatusCode::CONFLICT,
        json!({ "code": "conflict", "message": "Голос нужно скачать.", "errors": at_length }),
    );
    assert_eq!(owner.needs(irina(json!({ "install": true }))).await, (StatusCode::CONFLICT, needs));
    mac.say(StatusCode::PRECONDITION_REQUIRED, json!({ "code": "x", "message": "Памяти мало. Всё равно?" }));
    let (status, told) = owner.send("PUT", CHOICES, irina(json!({ "install": true, "both": true }))).await;
    assert_eq!((status, &told["message"]), (StatusCode::PRECONDITION_REQUIRED, &json!("Памяти мало. Всё равно?")));
    assert!(mac.asked().iter().all(|(what, _)| what == "PUT /voice"), "the hearing stayed: {:?}", mac.asked());
    assert!(chosen(&app, "voice").is_none());

    owner.press(irina(json!({ "install": true, "anyway": true }))).await;
    let (_, asked) = mac.asked().pop().unwrap();
    assert_eq!((&asked["install"], &asked["anyway"], chosen(&app, "voice")), (&json!(true), &json!(true), Some(id)));
}

#[tokio::test]
async fn a_computer_that_sleeps_and_an_older_one_are_chosen_too() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    known(&app).await;
    asleep(&app, &mac, &id).await;
    let baya = format!("{id}:silero-ru/baya");
    let list = owner.list("voice").await;
    let its = of(&list, "groups", &id);
    assert_eq!(its["state"], "away", "{list}");
    assert!(its["why"].as_str().unwrap().contains("сейчас не на связи"), "{its}");
    assert_eq!(
        (&of(&list, "items", &baya)["title"], &of(&list, "items", &baya)["listen"]),
        (&json!("Байя"), &Value::Null)
    );
    let list = owner.press(json!({ "part": "voice", "id": baya })).await;
    assert_eq!(of(&list, "items", &baya)["state"], "waits", "{list}");
    assert_eq!(list["now"]["group"], "yandex", "till it is back the former one speaks");
    assert!(mac.asked().is_empty());

    // One that takes no model from here does the work with what was chosen on it.
    let mac = super::helpers_computer::mac().await;
    *mac.contract.lock().unwrap() = 4;
    let (app, id) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    let list = owner.list("hearing").await;
    let its = of(&list, "items", &format!("{id}:"));
    assert_eq!((&its["title"], &its["state"]), (&json!("gigaam-v4"), &json!("ready")), "{list}");
    assert!(of(&list, "groups", &id)["why"].as_str().unwrap().contains("старая версия DuoWave"), "{list}");
    let list = owner.list("voice").await;
    assert_eq!(of(&list, "items", &format!("{id}:"))["title"], "Голос, выбранный на самом Маке");
    let list = owner.press(json!({ "part": "voice", "id": format!("{id}:"), "both": true })).await;
    assert_eq!((&list["now"]["group"], &list["together"]), (&json!(id), &json!(true)), "{list}");
    assert_eq!((chosen(&app, "voice"), chosen(&app, "hearing")), (Some(id.clone()), Some(id)));
    assert!(mac.asked().is_empty());
}

#[tokio::test]
async fn the_live_talk_is_turned_on_with_whoever_can_and_off() {
    let mac = mac().await;
    let (app, _) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    let live = |on: bool, group: Value| json!({ "part": "live", "on": on, "group": group });
    let viewer = Asks::with(&app, &["station.view"]);
    assert_eq!(viewer.send("PUT", CHOICES, live(true, Value::Null)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(owner.needs(live(true, Value::Null)).await, (StatusCode::CONFLICT, json!({ "key": "openai" })));
    assert_eq!(owner.send("PUT", CHOICES, live(true, json!("groq"))).await.0, StatusCode::BAD_REQUEST);

    // The one with a key goes before the first of the list; the one that speaks, before both.
    app.secrets.set("llm:gemini:key", Some("AIza-test")).unwrap();
    assert_eq!(owner.list("voice").await["live"]["group"], "gemini");
    app.secrets.set("llm:openai:key", Some("sk-test")).unwrap();
    owner.press(json!({ "part": "voice", "id": "gemini:Kore" })).await;
    let list = owner.press(live(true, Value::Null)).await;
    let now = &list["live"];
    assert_eq!((&now["on"], &now["group"], &now["voice"]), (&json!(true), &json!("gemini"), &json!("Kore")), "{now}");
    assert_eq!((&now["state"], &now["problem"]), (&json!("ready"), &Value::Null), "{now}");
    let list = owner.press(live(true, json!("openai"))).await;
    assert_eq!((&list["live"]["group"], &list["live"]["voice"]), (&json!("openai"), &json!("Marin")));
    assert_eq!(list["now"]["by"], "Gemini", "the usual answers go on as they were");
    let list = owner.press(live(false, Value::Null)).await;
    assert_eq!((&list["live"]["on"], &list["live"]["group"]), (&json!(false), &json!("gemini")));
}

#[tokio::test]
async fn a_key_is_given_and_taken_away_with_all_that_goes_by_it() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    let at = |group: &str| format!("{CHOICES}/key/{group}");
    let key = |key: &str| json!({ "part": "voice", "key": key });
    // One of another service's goes to nobody.
    let (status, told) = owner.send("PUT", &at("openai"), key("sk-or-v1-1")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{told}");
    assert_eq!(owner.send("PUT", &at("custom"), key("sk-1")).await.0, StatusCode::NOT_FOUND);
    assert!(app.secrets.get("llm:openai:key").is_none());
    let viewer = Asks::with(&app, &["station.view", "models.manage"]);
    assert_eq!(viewer.send("DELETE", &at("openai"), Value::Null).await.0, StatusCode::FORBIDDEN);

    app.secrets.set("llm:openai:key", Some("sk-test")).unwrap();
    owner.press(json!({ "part": "voice", "id": "openai:cedar", "both": true })).await;
    owner.press(json!({ "part": "live", "on": true })).await;
    // Thinking goes by the same key: it is told first.
    let thinks = json!({ "preset": "openai", "title": "OpenAI" });
    app.brain.add(&crate::dialog::brain::ProviderInput::from_value(thinks), None).unwrap();
    let (status, told) = owner.send("DELETE", &at("openai"), Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT, "{told}");
    let also = told["errors"]["needs"]["also"].as_str().unwrap();
    assert!(also.contains("«Мышление»") && also.contains("OpenAI"), "{also}");
    assert!(app.secrets.get("llm:openai:key").is_some());

    let (status, told) = owner.send("DELETE", &format!("{}?part=hearing&anyway=1", at("openai")), Value::Null).await;
    let list = &told["message"];
    assert_eq!(
        (status, &list["part"], &list["live"]["on"]),
        (StatusCode::OK, &json!("hearing"), &json!(false)),
        "{told}"
    );
    assert_eq!(
        (&list["now"]["group"], &of(list, "groups", "openai")["state"]),
        (&json!(id), &json!("key")),
        "the Mac again"
    );
    assert!(app.secrets.get("llm:openai:key").is_none() && !app.voice.cloud_speaks());
}

#[tokio::test]
async fn a_voice_is_heard_before_it_is_chosen() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let owner = Asks::with(&app, &["*"]);
    let listen = format!("{CHOICES}/listen");
    let (status, kind, sound) = owner.raw("POST", &listen, json!({ "id": format!("{id}:silero-ru/baya") })).await;
    assert_eq!((status, kind.as_str(), sound.as_slice()), (StatusCode::OK, "audio/wav", &b"RIFF-voice"[..]));
    let (what, asked) = mac.asked().pop().unwrap();
    let phrase = json!({
        "text": "Привет! Так звучит голос, которым я отвечаю.", "modelId": "silero-ru", "voiceId": "silero-ru/baya",
    });
    assert_eq!((what.as_str(), asked), ("POST /speech", phrase));
    // Hers sounds only on a speaker, and a service without a key says nothing.
    let (status, told) = owner.send("POST", &listen, json!({ "id": "yandex:voice" })).await;
    assert!(status.is_client_error(), "{told}");
    let (status, told) = owner.send("POST", &listen, json!({ "id": "openai:marin" })).await;
    assert_eq!((status, &told["errors"]["needs"]["key"]), (StatusCode::CONFLICT, &json!("openai")), "{told}");
    let viewer = Asks::with(&app, &["station.view"]);
    let (status, _) = viewer.send("POST", &listen, json!({ "id": format!("{id}:silero-ru/baya") })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_burst_of_changes_is_one_word() {
    let mac = mac().await;
    let (app, _) = hub(&mac).await;
    known(&app).await;
    let owner = Asks::with(&app, &["*"]);
    app.secrets.set("llm:openai:key", Some("sk-test")).unwrap();
    crate::helpers::choices::watch(&app.events);
    let mut heard = app.events.subscribe();
    let mut words = async || {
        tokio::time::sleep(Duration::from_millis(700)).await;
        let events: Vec<_> = std::iter::from_fn(|| heard.try_recv().ok()).collect();
        let told = events.iter().filter(|event| matches!(&***event, GatewayEvent::SpeechChanged {})).count();
        (told, format!("{events:#?}"))
    };
    owner.press(json!({ "part": "voice", "id": "openai:cedar", "both": true })).await;
    let (told, events) = words().await;
    assert!((1..=2).contains(&told), "{events}");
    app.settings.set(&PACKAGES_CATALOG, &false, None).unwrap();
    let (told, events) = words().await;
    assert_eq!(told, 0, "of what the list has nothing of: {events}");
    app.settings.set(&LANGUAGE, &"en".to_string(), None).unwrap();
    let (told, events) = words().await;
    assert_eq!(told, 1, "its words are in the home's language: {events}");
}

/// DuoWave by subscription: its hearing is one, and of its voices only those of the home's plan can be chosen.
#[tokio::test]
async fn duowave_stands_in_the_list_while_the_plan_has_it() {
    use super::subscription::{cloud_hub, gateway};
    let dir = tempfile::tempdir().unwrap();
    let app = gateway(dir.path(), "station");
    let owner = Asks::with(&app, &["*"]);
    assert_eq!(of(&owner.list("voice").await, "groups", "duowave"), &Value::Null, "nobody signed in");
    app.brain.sign_in_at(&cloud_hub().await);
    app.brain.read_account().await;
    crate::links::subscription::look(&app).await;

    let list = owner.list("voice").await;
    let duowave = of(&list, "groups", "duowave");
    assert_eq!((&duowave["title"], &duowave["both"], &duowave["key"]), (&json!("DuoWave"), &json!(true), &Value::Null));
    let voices: Vec<String> = ids(&list, "items").into_iter().filter(|id| id.starts_with("duowave:")).collect();
    assert_eq!(voices, ["duowave:vera"], "another plan's voice is not offered");
    assert_eq!((&list["now"]["title"], &list["now"]["by"]), (&json!("Vera"), &json!("DuoWave")), "{list}");
    let list = owner.press(json!({ "part": "hearing", "id": "duowave:auto" })).await;
    let now = json!({ "id": "duowave:auto", "group": "duowave", "title": "DuoWave" });
    assert_eq!((&list["now"], &list["together"]), (&now, &json!(true)), "{list}");
}

/// What both phone apps are built against (docs/plans/phone-samples/README.md): the list as a person meets it, and what a
/// press needs first.
#[tokio::test]
async fn the_samples_of_the_list_are_what_a_phone_gets() {
    let mac = mac().await;
    let many = json!([
        "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hu", "it", "pl", "pt", "ru", "es", "uk"
    ]);
    let parakeet = json!({
        "id": "parakeet-v3", "title": "Parakeet v3", "description": "18 языков, ставит знаки препинания.", "active": false,
        "pending": true, "recommended": true,
        "local": { "runsHere": true, "installed": false, "size": 670_000_000, "languages": many },
    });
    let amy = json!({
        "id": "piper-amy", "engine": "piper", "title": "Amy · en", "description": "Среднее качество · en_US", "active": false,
        "installed": false, "recommended": true, "locale": "en_US",
        "needs": { "kind": "file", "title": "Amy", "downloadMb": 63 }, "voices": [{ "id": "piper-amy", "name": "Amy", "sex": "female" }],
    });
    let own = json!({
        "id": "own:v-1", "engine": "omni", "title": "Голос для сказок", "active": false, "installed": true, "group": "own",
        "own": { "id": "v-1", "samples": 1, "engineTitle": "OmniVoice" }, "voices": [{ "id": "own:v-1", "name": "Голос для сказок" }],
    });
    let comes = json!({ "model": "v4_rnnt", "phase": "downloading", "bytes": 268_000_000, "total": 670_000_000, "installed": ["v4_rnnt"] });
    let stopped = json!({ "modelId": "piper-amy", "state": "failed", "reason": "нет ответа вовремя (timed out)" });
    mac.has(json!({ "asr": [parakeet], "tts": [amy, own], "localAsr": comes, "ttsPending": stopped }));
    let (app, id) = hub(&mac).await;
    known(&app).await;
    let (owner, viewer) = (Asks::with(&app, &["*"]), Asks::with(&app, &["station.view"]));
    let mut samples = Vec::new();
    let mut keep = |name: &'static str, (status, got): (StatusCode, Value)| {
        // The Mac's own id is another one in every run.
        let mut got: Value = serde_json::from_str(&got.to_string().replace(&id, "home-1f0c5a2b")).unwrap();
        // The address of a mark changes with the gateway's version.
        for group in got.pointer_mut("/message/groups").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some((mark, _)) = group["iconUrl"].as_str().and_then(|url| url.split_once("?v=")) {
                group["iconUrl"] = json!(mark.to_string());
            }
        }
        let (answer, errors) = (got["message"].take(), got["errors"].take());
        samples.push(Sample { name, code: status.as_u16(), answer, errors, ..Sample::default() });
    };
    let of_mac = |rest: &str| format!("{id}:{rest}");
    let list = |part: &str| format!("{CHOICES}?part={part}");

    // A home as it begins: Alice speaks, the Mac hears, no service has a key.
    keep("choices-voice", owner.send("GET", &list("voice"), Value::Null).await);
    keep("choices-hearing", owner.send("GET", &list("hearing"), Value::Null).await);
    keep("choices-watch", viewer.send("GET", &list("voice"), Value::Null).await);
    keep("choices-needs-key", owner.send("PUT", CHOICES, json!({ "part": "live", "on": true })).await);
    let irina = |install: bool| json!({ "part": "voice", "id": of_mac("piper-irina"), "install": install });
    keep("choices-needs-download", owner.send("PUT", CHOICES, irina(false)).await);
    let tight = "Этому голосу нужно 2 ГБ свободного ОЗУ, а свободно 1 ГБ. Мак может начать тормозить.";
    mac.say(StatusCode::PRECONDITION_REQUIRED, json!({ "code": "tight", "message": tight }));
    keep("choices-tight", owner.send("PUT", CHOICES, irina(true)).await);

    // Two services with a key: long lists of voices, and the live talk with whoever speaks.
    for (key, value) in [("llm:openai:key", "sk-test"), ("llm:gemini:key", "AIza-test")] {
        app.secrets.set(key, Some(value)).unwrap();
    }
    let cedar = json!({ "part": "voice", "id": "openai:cedar", "both": true });
    keep("choices-both", owner.send("PUT", CHOICES, cedar).await);
    keep("choices-live", owner.send("PUT", CHOICES, json!({ "part": "live", "on": true })).await);
    app.brain
        .add(&crate::dialog::brain::ProviderInput::from_value(json!({ "preset": "openai", "title": "OpenAI" })), None)
        .unwrap();
    keep("choices-needs-also", owner.send("DELETE", &format!("{CHOICES}/key/openai"), Value::Null).await);

    // The Mac sleeps: its voice is chosen, and OpenAI speaks until it is back.
    asleep(&app, &mac, &id).await;
    keep("choices-away", owner.send("PUT", CHOICES, json!({ "part": "voice", "id": of_mac("silero-ru/baya") })).await);
    are_kept("phone-samples", &[], samples);
}
