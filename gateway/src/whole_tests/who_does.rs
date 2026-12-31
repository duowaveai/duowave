//! Who recognises the speech and who speaks, chosen by a person (`helpers/charge.rs`, docs/plans/hub-and-devices.md,
//! stage 5): a computer of the home, the cloud, Yandex, on a speaker's hub and on a computer's; and that «Где сейчас»
//! says the same.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::helpers_computer::{events, hub, mac};
use super::home_character::{key, send};
use crate::app::App;
use crate::course::kinds;
use crate::settings::definitions::{HELPERS_CHOSEN, VOICE_PROVIDER};
use crate::speech::cloud_speech::{Change, Part};
use crate::speech::services::cards;

/// OpenAI with a key, for hearing or voice.
fn cloud(app: &App, part: Part) {
    let service = cards::at("https://api.openai.com/v1").unwrap().service();
    let key = Some("sk-test".into());
    let change = Change { part, service, model: None, voice: None, url: None, key, check: false };
    app.cloud_speech.set(&change, None).unwrap();
}

async fn give(app: &Arc<App>, who: &str, what: &str, device: Value) -> (StatusCode, Value) {
    let body = json!({ "ability": what, "device": device });
    send(app, "PUT", "/api/v1/helpers/chosen", who, body).await
}

/// Who does it now, by the page: `by`, the entry, the name.
fn now(view: &Value, what: &str) -> Value {
    let row = view["now"].as_array().unwrap().iter().find(|row| row["ability"] == what).unwrap();
    json!([row["by"], row["helper"], row["name"]])
}

fn chosen(app: &App, what: &str) -> Option<String> {
    app.settings.get(&HELPERS_CHOSEN, None).unwrap_or_default().remove(what)
}

#[tokio::test]
async fn on_a_speakers_hub_the_cloud_and_yandex_do_what_a_person_gave_them() {
    let mac = mac().await;
    let (app, id) = hub(&mac).await;
    let (viewer, owner) = (key(&app, &["station.view", "connectors.manage"]), key(&app, &["*"]));
    let (_, view) = send(&app, "GET", "/api/v1/helpers", &owner, Value::Null).await;
    assert_eq!(view["contract"], 5, "a newer panel asks its hub first");
    let name =
        view["helpers"].as_array().unwrap().iter().find(|entry| entry["id"] == id.as_str()).unwrap()["name"].clone();
    let by_mac = json!(["helper", id, name]);
    assert_eq!((now(&view, "hearing"), chosen(&app, "hearing")), (by_mac.clone(), None), "the list's order");

    // Not set up: what it needs is said, and nothing changes. Who speaks is a choice of the models too.
    for what in ["hearing", "voice"] {
        let (status, why) = give(&app, &owner, what, json!("cloud")).await;
        assert_eq!(status, StatusCode::CONFLICT, "{why}");
        let (status, _) = give(&app, &viewer, what, json!("cloud")).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(chosen(&app, what), None);
    }
    assert!(events(&app, kinds::SETTINGS_DOER).is_empty());

    cloud(&app, Part::Hearing);
    cloud(&app, Part::Voice);
    let (_, view) = send(&app, "GET", "/api/v1/helpers", &owner, Value::Null).await;
    assert_eq!(now(&view, "hearing"), by_mac, "set up is not chosen: it stands behind the computer");
    let (status, view) = give(&app, &owner, "hearing", json!("cloud")).await;
    assert_eq!((status, now(&view, "hearing")), (StatusCode::OK, json!(["cloud", null, "OpenAI"])), "{view}");
    assert_eq!(view["chosen"]["hearing"], "cloud");
    let (_, view) = give(&app, &owner, "voice", json!("cloud")).await;
    assert_eq!(now(&view, "voice"), json!(["cloud", null, "OpenAI"]));
    assert_eq!(app.settings.get(&VOICE_PROVIDER, None).as_deref(), Some("mixed"));
    assert!(app.voice.cloud_speaks());
    let (_, home) = send(&app, "GET", "/api/v1/models/home-voice", &owner, Value::Null).await;
    assert_eq!(home["chosen"], "cloud", "the former window says the same: {home}");

    // Yandex hears what is said to a speaker, with her ear on; the cloud's voice goes on.
    app.modes.set_yandex_ear(false, None).unwrap();
    let (_, view) = give(&app, &owner, "hearing", json!("yandex")).await;
    assert_eq!(
        (now(&view, "hearing"), now(&view, "voice")[0].clone()),
        (json!(["yandex", null, null]), json!("cloud"))
    );
    assert!(app.modes.yandex_ear() && app.modes.yandex_hears());

    // The Mac again, though it was told not to do it.
    let without =
        crate::helpers::Change { without: Some(vec![crate::helpers::contract::Ability::Voice]), ..Default::default() };
    app.helpers.update(&id, without, None).unwrap();
    let (status, view) = give(&app, &owner, "voice", json!(id)).await;
    assert_eq!((status, now(&view, "voice")), (StatusCode::OK, by_mac.clone()), "{view}");
    assert!(!app.voice.cloud_speaks());

    // Alice's voice leaves the choice of a computer as it was: phones hear it.
    let (_, view) = give(&app, &owner, "voice", json!("yandex")).await;
    assert_eq!((now(&view, "voice")[0].clone(), &view["chosen"]["voice"]), (json!("yandex"), &json!(id)));
    assert_eq!(app.settings.get(&VOICE_PROVIDER, None).as_deref(), Some("yandex"));

    let doers: Vec<Value> = events(&app, kinds::SETTINGS_DOER)
        .into_iter()
        .map(|data| json!([data["what"], data["from"], data["to"], data["service"]]))
        .collect();
    let told = [
        json!(["hearing", null, "cloud", "OpenAI"]),
        json!(["voice", "yandex", "cloud", "OpenAI"]),
        json!(["hearing", "cloud", "yandex", null]),
        json!(["voice", "cloud", id, null]),
        json!(["voice", id, "yandex", null]),
    ];
    assert_eq!(doers, told);

    // Forgotten: the list's order again.
    let (_, view) = give(&app, &owner, "hearing", Value::Null).await;
    assert_eq!((now(&view, "hearing"), chosen(&app, "hearing")), (by_mac, None));
}

#[cfg(feature = "pc")]
#[tokio::test]
async fn on_a_computers_hub_the_cloud_is_its_side_and_the_later_choice_wins() {
    use crate::config::{Config, Env};
    use crate::settings::definitions::{PendingWait, VoicePending, VOICE_PENDING};
    use crate::speech::cloud_speech::{ComputerSpeech, Side};
    let env = Env::from_pairs([
        ("STATE_DIR", ""),
        ("PLUGINS_BUNDLED", "false"),
        ("ASR_BASE_URL", "http://127.0.0.1:8090/v1"),
        ("TTS_OWN_URL", "http://127.0.0.1:8091/v1"),
        ("TTS_PROVIDER", "mixed"),
    ]);
    let app = App::build(Config::for_tests(&env)).unwrap();
    let owner = key(&app, &["*"]);
    let sides = |app: &App| {
        let sides = ComputerSpeech::read(&app.settings);
        (sides.hearing, sides.voice)
    };
    let (_, view) = send(&app, "GET", "/api/v1/helpers", &owner, Value::Null).await;
    assert_eq!((now(&view, "hearing")[1].clone(), now(&view, "voice")[1].clone()), (json!("self"), json!("self")));

    cloud(&app, Part::Hearing);
    cloud(&app, Part::Voice);
    let coming = || VoicePending {
        model_id: "piper-irina".into(),
        voice_id: None,
        wait_for: PendingWait { kind: "file".into(), id: "piper-irina".into() },
        anyway: false,
        state: "waiting".into(),
        reason: None,
        memory: None,
        recipe: None,
        since: "2026-12-29T10:00:00.000Z".into(),
    };
    app.settings.set(&VOICE_PENDING, &coming(), None).unwrap();
    let (status, view) = give(&app, &owner, "voice", json!("cloud")).await;
    assert_eq!((status, now(&view, "voice")), (StatusCode::OK, json!(["cloud", null, "OpenAI"])), "{view}");
    assert_eq!((sides(&app), chosen(&app, "voice")), ((Side::Here, Side::Cloud), None), "the side keeps it");
    assert!(app.settings.get(&VOICE_PENDING, None).is_none(), "a voice on its way would switch itself on over it");

    let (_, view) = give(&app, &owner, "hearing", json!("cloud")).await;
    assert_eq!((now(&view, "hearing"), sides(&app).0), (json!(["cloud", null, "OpenAI"]), Side::Cloud));

    // Yandex for the speakers of the home, then this computer again: each takes what the former left.
    let (_, view) = give(&app, &owner, "hearing", json!("yandex")).await;
    assert_eq!(
        (now(&view, "hearing")[0].clone(), chosen(&app, "hearing").as_deref()),
        (json!("yandex"), Some("yandex"))
    );
    let (_, view) = give(&app, &owner, "hearing", json!("cloud")).await;
    assert_eq!((now(&view, "hearing")[0].clone(), chosen(&app, "hearing")), (json!("cloud"), None));
    let (status, view) = give(&app, &owner, "hearing", json!("self")).await;
    assert_eq!((status, now(&view, "hearing")[1].clone()), (StatusCode::OK, json!("self")), "{view}");

    // A voice of this computer that is still on its way: the cloud speaks till it is here (`ModelsService::choose`).
    let awaited = || ComputerSpeech::read(&app.settings).voice_comes;
    // Without the internet it has failed before the work is given, and one the memory is short for waits for a word.
    for state in ["failed", "tight", "waiting"] {
        app.settings.set(&VOICE_PENDING, &VoicePending { state: state.into(), ..coming() }, None).unwrap();
        let (status, view) = give(&app, &owner, "voice", json!("self")).await;
        assert_eq!(
            (status, now(&view, "voice")),
            (StatusCode::OK, json!(["cloud", null, "OpenAI"])),
            "{state}: {view}"
        );
        assert!(awaited() && app.settings.get(&VOICE_PENDING, None).is_some(), "{state}: it goes on coming");
    }
    // The cloud chosen once more is the later choice.
    give(&app, &owner, "voice", json!("cloud")).await;
    assert!(!awaited() && app.settings.get(&VOICE_PENDING, None).is_none());
    // Nothing on its way: this computer speaks with what it has, at once.
    let (status, view) = give(&app, &owner, "voice", json!("self")).await;
    assert_eq!((status, now(&view, "voice")[1].clone()), (StatusCode::OK, json!("self")), "{view}");
    assert_eq!(sides(&app), (Side::Here, Side::Here));
    assert_eq!(app.voice.speaker().unwrap().base_url(), "http://127.0.0.1:8091/v1");

    // The cloud again: the page names it, not this computer, which was chosen before (30.12).
    for what in ["hearing", "voice"] {
        assert_eq!(chosen(&app, what).as_deref(), Some("self"));
        let (_, view) = give(&app, &owner, what, json!("cloud")).await;
        assert_eq!(now(&view, what), json!(["cloud", null, "OpenAI"]), "{what}: {view}");
    }
}
