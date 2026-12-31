//! The tests of `home_server/computer.rs` that need the whole gateway (`App`): this computer led from the hub of its
//! home. How the hub asks, and what it keeps for a computer that sleeps: whole_tests/helpers_computer.rs.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body as HttpBody;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Map, Value};
use tower::ServiceExt;

use crate::app::App;
use crate::config::{Config, Env};
use crate::helpers::clients::Names;
use crate::helpers::contract::{Abilities, HelperIdentity};
use crate::models::choices;
use crate::platform::http::LinkOrigin;
use crate::settings::definitions::ASR_MODEL;
use crate::whole_tests::characters_contributes::{arthur_manifest, write_arthur};

const COMPUTER: &str = "/home/v1/computer";
const HEARING: &str = "/home/v1/computer/hearing";
const VOICE: &str = "/home/v1/computer/voice";
const UPDATE: &str = "/home/v1/computer/update";
const SPEECH: &str = "/home/v1/computer/speech";
const SPEAKER: &str = "/home/v1/computer/speaker";

/// This computer, its recognition a server of its own, its models the showcase's.
async fn computer() -> Arc<App> {
    computer_with(&[]).await
}

async fn computer_with(pairs: &[(&str, &str)]) -> Arc<App> {
    let base = [("STATE_DIR", ""), ("PACKAGES_FEED_URL", "off")];
    let env = Env::from_pairs(base.into_iter().chain(pairs.iter().copied()));
    let mut config = Config::for_tests(&env);
    config.models.piper_registry = super::models_controller::registry().await;
    let app = App::build(config).unwrap();
    app.identity.rename(Some("Мак в кабинете"), None).unwrap();
    app.pc.models.start().await.unwrap();
    app
}

/// A hub's request over its link.
async fn asked(
    app: &Arc<App>,
    method: &str,
    uri: &str,
    (client, own_home): (&str, bool),
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    let request = request.header("authorization", "Bearer anything").header("accept-language", "ru");
    let mut request = request.body(HttpBody::from(body.to_string())).unwrap();
    over_the_link(&mut request, (client, own_home));
    answered(app, request).await
}

fn over_the_link(request: &mut Request<HttpBody>, (client, own_home): (&str, bool)) {
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 5000))));
    request.extensions_mut().insert(LinkOrigin {
        client: client.to_string(),
        own_home,
        home: HelperIdentity { id: "home-1".into(), name: "Дача".into() },
        gateway: HelperIdentity { id: "gw-1".into(), name: "Колонка".into() },
        near: false,
    });
}

/// The same from the home network with a key of this computer's API.
async fn by_key(app: &Arc<App>, uri: &str, grants: &[&str]) -> StatusCode {
    let input = Map::from_iter([("name".into(), json!("Колонка")), ("grants".into(), json!(grants))]);
    let key = format!("Bearer {}", app.access.keys.create(&input, None).unwrap().secret);
    let mut request = Request::get(uri).header("authorization", key).body(HttpBody::empty()).unwrap();
    request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([192, 168, 1, 20], 5000))));
    answered(app, request).await.0
}

async fn answered(app: &Arc<App>, request: Request<HttpBody>) -> (StatusCode, Value) {
    let response = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// A home paired with this computer: its client id.
fn client(app: &App, own_home: bool) -> String {
    let (id, _) = app.pc.clients.pair("home-1", "gw-1", own_home, None).unwrap();
    assert!(app.pc.clients.confirm(&id, Names::default()));
    id
}

fn words(body: &Value) -> &str {
    body["message"].as_str().unwrap_or_default()
}

/// Its own home and the hub it joined and helps lead it; a home it only lends its strength to never does, nor does a
/// person's sign-in or a key without the right.
#[tokio::test]
async fn only_the_hub_of_its_home_leads_this_computer() {
    let app = computer().await;
    let other = client(&app, false);
    let choice = json!({ "model": "gigaam-v4-ctc" });
    let ways = [
        ("GET", COMPUTER),
        ("PUT", HEARING),
        ("PUT", VOICE),
        ("DELETE", VOICE),
        ("POST", UPDATE),
        ("POST", SPEECH),
        ("PUT", SPEAKER),
    ];
    let change = json!({ "model": "gigaam-v4-ctc", "modelId": "silero", "auto": true });
    for (method, uri) in ways {
        let body = if method == "GET" { Value::Null } else { change.clone() };
        let (status, body) = asked(&app, method, uri, (&other, false), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {body}");
        assert!(words(&body).starts_with("«Мак в кабинете» помогает вашему дому, но хаб у него свой."), "{body}");
    }
    assert!(app.settings.get(&ASR_MODEL, None).is_none(), "nothing was chosen");

    // The hub it joined: a window first, then it helps.
    let (joined, _) = app.pc.clients.pair_giving("home-2", "gw-2", false, None, Abilities::NONE, true, true).unwrap();
    assert!(app.pc.clients.confirm(&joined, Names::default()));
    let (status, body) = asked(&app, "GET", COMPUTER, (&joined, false), Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(words(&body).contains("Помогать хабу"), "{body}");
    app.pc.clients.set_helping(&joined, true, None).unwrap();
    let (status, body) = asked(&app, "GET", COMPUTER, (&joined, false), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = asked(&app, "PUT", HEARING, (&joined, false), choice).await;
    assert_eq!((status, &body["taken"]), (StatusCode::OK, &json!(true)), "{body}");

    // The speaker's plain entry calls by an address with the home's key; a key for something else does not.
    assert_eq!(by_key(&app, COMPUTER, &["home.models"]).await, StatusCode::OK);
    assert_eq!(by_key(&app, COMPUTER, &["station.view"]).await, StatusCode::FORBIDDEN);
}

/// What the hub's panel shows of a far computer: the same models as here, how it stands with versions, and its system.
#[tokio::test]
async fn it_says_its_models_its_version_and_its_system() {
    let app = computer().await;
    let own = client(&app, true);
    let own = (own.as_str(), true);
    let (status, body) = asked(&app, "GET", COMPUTER, own, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((&body["version"], &body["os"]), (&json!(crate::VERSION), &json!(crate::core::build::own_os())));
    assert_eq!((&body["hearing"], &body["voice"]), (&json!("here"), &json!("here")));
    assert_eq!(body["update"]["current"], crate::VERSION);
    assert_eq!(body["speakers"], json!([]));
    let cards = body["models"]["asr"].as_array().unwrap();
    assert!(cards.iter().any(|card| card["id"] == "gigaam-v4-ctc" && card["title"] == "GigaAM v4 CTC"), "{body}");
    assert!(body["models"]["tts"].as_array().unwrap().iter().any(|card| card["id"] == "silero"));

    let (_, only) = asked(&app, "GET", "/home/v1/computer?only=update", own, Value::Null).await;
    assert_eq!((&only["models"], &only["update"]["current"]), (&Value::Null, &json!(crate::VERSION)), "{only}");
}

/// A choice the hub kept while this computer was away: a later one made here stays, an earlier one gives way.
#[tokio::test]
async fn of_two_choices_the_later_one_stays() {
    let app = computer().await;
    let own = client(&app, true);
    let own = (own.as_str(), true);
    let hour = 3600;
    let made = |ago: u64| choices::made(Duration::from_secs(ago));
    choices::note(&app.settings, choices::HEARING, made(hour));
    let choose = |ago: Option<u64>| json!({ "model": "gigaam-v4-ctc", "ago": ago });
    let (status, body) = asked(&app, "PUT", HEARING, own, choose(Some(2 * hour))).await;
    assert_eq!((status, &body), (StatusCode::OK, &json!({ "taken": false, "why": "later" })));
    assert!(app.settings.get(&ASR_MODEL, None).is_none(), "the one made here stays");
    let (_, body) = asked(&app, "PUT", HEARING, own, choose(Some(600))).await;
    assert_eq!(body["taken"], true, "{body}");
    assert_eq!(app.settings.get(&ASR_MODEL, None).as_deref(), Some("gigaam-v4-ctc"));
    let at = choices::at(&app.settings, choices::HEARING).unwrap();
    assert!(at < made(500), "it counts from when the person chose, not from when it came: {at}");
    // Chosen now: always taken.
    choices::note(&app.settings, choices::HEARING, made(0));
    let (_, body) = asked(&app, "PUT", HEARING, own, choose(None)).await;
    assert_eq!(body["taken"], true, "{body}");

    let (status, _) = asked(&app, "PUT", HEARING, own, json!({ "model": "no-such" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A voice chosen from the hub: one that is not here says what it needs, Alice's own is never a computer's; the one
/// chosen stays when the home names the same character again, and goes when another model is named for its voice.
#[tokio::test]
async fn a_chosen_voice_stays_while_the_home_names_the_same_character() {
    let lab = crate::computer::tests::voice_lab_testing::lab().await;
    let app = &lab.app;
    app.pc.models.start().await.unwrap();
    write_arthur(&app.config.plugins.packages_dir, &arthur_manifest("1.2.0"));
    app.characters.sync();
    let own = client(app, true);
    let own = (own.as_str(), true);
    let speaks = || app.pc.models.chosen_voice().map(|chosen| chosen.model_id);
    let named = |engine: &str| json!({ "id": "arthur:arthur", "engine": engine, "anyway": true });
    let (status, body) = asked(app, "POST", "/home/v1/character", own, named("omnivoice")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(speaks().as_deref(), Some("own:c-arthur-arthur-omnivoice"));

    let (status, body) = asked(app, "PUT", VOICE, own, json!({ "modelId": "silero" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "its file is not here: {body}");
    assert!(body["errors"]["needs"].is_object(), "what it needs goes to the hub whole: {body}");
    let (status, _) = asked(app, "PUT", VOICE, own, json!({ "modelId": "yandex" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(speaks().as_deref(), Some("own:c-arthur-arthur-omnivoice"), "nothing changed");

    let (_, shop) = asked(app, "GET", COMPUTER, own, Value::Null).await;
    let silero = shop["models"]["tts"].as_array().unwrap().iter().find(|card| card["id"] == "silero").unwrap().clone();
    let folder = app.config.models.tts_dir.join("silero");
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["v4_ru.pt", "v5_ru.pt", "v5_6_ru.pt"] {
        std::fs::write(folder.join(file), b"a voice").unwrap();
    }
    let voice = silero["voices"][1]["id"].clone();
    let (status, body) = asked(app, "PUT", VOICE, own, json!({ "modelId": "silero", "voiceId": voice })).await;
    assert_eq!((status, &body["taken"]), (StatusCode::OK, &json!(true)), "{body}");
    assert_eq!(speaks().as_deref(), Some("silero"));

    // On every reconnect of this computer its home names its character again.
    let (status, _) = asked(app, "POST", "/home/v1/character", own, named("omnivoice")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(speaks().as_deref(), Some("silero"), "the voice a person chose stays");
    // «Вернуть голос персонажа» from the hub is a voice like any other.
    let back = json!({ "modelId": "own:c-arthur-arthur-omnivoice" });
    let (status, body) = asked(app, "PUT", VOICE, own, back).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(speaks().as_deref(), Some("own:c-arthur-arthur-omnivoice"));

    // Without a person's choice the character's voice comes back: a ready-made one was the program's own pick.
    app.pc.models.choose(crate::models::models_service::VoiceRequest::card("silero"), None).await.unwrap();
    choices::forget(&app.settings, choices::VOICE);
    let (_, _) = asked(app, "POST", "/home/v1/character", own, named("omnivoice")).await;
    assert_eq!(speaks().as_deref(), Some("own:c-arthur-arthur-omnivoice"));
}

/// An update asked from the hub is this computer's own: its feed, its updater. With nothing to look at it says why.
#[tokio::test]
async fn an_update_is_taken_from_this_computers_own_feed() {
    let app = computer().await;
    let own = client(&app, true);
    let own = (own.as_str(), true);
    // No speaker is updated from here, so there is nothing to give and nothing to switch.
    let (status, body) = asked(&app, "POST", UPDATE, own, json!({ "what": "all" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = asked(&app, "PUT", SPEAKER, own, json!({ "speaker": "kitchen", "auto": true })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    // The versions alone, for the list of the home; `check` reads the feed first, and a gateway without one says as much.
    let (status, body) = asked(&app, "GET", &format!("{COMPUTER}?only=update&check=1"), own, Value::Null).await;
    assert_eq!((status, &body["version"]), (StatusCode::OK, &json!(crate::VERSION)), "{body}");
    assert_eq!((&body["speakers"], &body["models"]), (&json!([]), &Value::Null), "{body}");
    assert!(body["update"].is_object(), "{body}");
    // A version the home has seen and this computer has not: its own feed is asked, nothing is taken on trust.
    for wanted in [json!({}), json!({ "version": "99.0.0" })] {
        let (status, body) = asked(&app, "POST", UPDATE, own, wanted).await;
        let latest = (status, &body["why"]) == (StatusCode::OK, &json!("latest"));
        assert!(latest || status.is_client_error() || status.is_server_error(), "{body}");
        assert!(body["taken"] != true, "{body}");
    }
}

/// «Послушать» from the hub's panel: the phrase in the voice asked for, not in the chosen one; a voice made here gives its
/// own sample, and Alice's is no computer's.
#[tokio::test]
async fn it_says_a_phrase_in_one_of_its_voices_before_it_is_chosen() {
    use axum::routing::post;
    let asked_of_server = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let kept = asked_of_server.clone();
    // A real WAV, too short to have a loudness of its own: it goes on as it is.
    let wav = crate::speech::audio::pcm::encode_wav(&[7, -7, 7, -7], 24_000);
    let spoken = wav.clone();
    let speech = move |body: axum::Json<Value>| {
        kept.lock().unwrap().push(body.0);
        std::future::ready(spoken.clone())
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = format!("http://{}/v1", listener.local_addr().unwrap());
    let router = axum::Router::new().route("/v1/audio/speech", post(speech));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let app = computer_with(&[("TTS_OWN_URL", server.as_str())]).await;
    let own = client(&app, true);
    let own = (own.as_str(), true);

    let phrase = json!({ "text": "Привет", "modelId": "silero", "voiceId": "silero/baya" });
    let mut request = Request::post(SPEECH).header("content-type", "application/json");
    request = request.header("authorization", "Bearer anything");
    let mut request = request.body(HttpBody::from(phrase.to_string())).unwrap();
    over_the_link(&mut request, own);
    let answer = crate::app::router(app.clone()).oneshot(request).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(answer.headers()["content-type"], "audio/wav");
    assert_eq!(&answer.into_body().collect().await.unwrap().to_bytes()[..], &wav[..]);
    let said = asked_of_server.lock().unwrap().pop().unwrap();
    assert_eq!((&said["model"], &said["voice"]), (&json!("silero"), &json!("baya")), "{said}");

    for (body, status) in [
        (json!({ "modelId": "silero" }), StatusCode::BAD_REQUEST),
        (json!({ "text": "Привет", "modelId": "nobody" }), StatusCode::NOT_FOUND),
        (json!({ "text": "Привет", "modelId": "yandex" }), StatusCode::CONFLICT),
        (json!({ "modelId": "own:nobody" }), StatusCode::NOT_FOUND),
    ] {
        let (got, why) = asked(&app, "POST", SPEECH, own, body.clone()).await;
        assert_eq!(got, status, "{body}: {why}");
    }
}
