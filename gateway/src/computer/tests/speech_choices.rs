//! This computer's own models in the list of who hears and who speaks (`helpers/own_models.rs` of duowave-pc). The list
//! itself: whole_tests/speech_choices.rs.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};

use crate::app::App;
use crate::config::{Config, Env};
use crate::settings::definitions::ASR_MODEL;
use crate::speech::cloud_speech::{ComputerSpeech, Side};
use crate::whole_tests::speech_choices::{ids, of, Asks, CHOICES};

/// A computer that hears by a server of recognition and has a voice server; its models are the showcase's.
async fn computer() -> Arc<App> {
    let env = Env::from_pairs([
        ("STATE_DIR", ""),
        ("PACKAGES_FEED_URL", "off"),
        ("ASR_BASE_URL", "http://127.0.0.1:8090/v1"),
        ("TTS_OWN_URL", "http://127.0.0.1:8091/v1"),
        ("TTS_PROVIDER", "mixed"),
    ]);
    let mut config = Config::for_tests(&env);
    config.models.piper_registry = super::models_controller::registry().await;
    let app = App::build(config).unwrap();
    app.identity.rename(Some("Мак в кабинете"), None).unwrap();
    app.pc.models.start().await.unwrap();
    app
}

#[tokio::test]
async fn the_hubs_own_computer_is_the_first_of_the_list_and_its_models_are_chosen_there() {
    let app = computer().await;
    let owner = Asks::with(&app, &["*"]);
    let list = owner.list("hearing").await;
    let own = &list["groups"][0];
    assert_eq!((&own["id"], &own["title"], &own["state"]), (&json!("self"), &json!("Мак в кабинете"), &json!("ready")));
    assert_eq!((&own["both"], &own["goes"]), (&json!(true), &Value::Null), "nothing leaves the home with it");
    assert!(ids(&list, "items").contains(&"self:gigaam-v4-ctc".to_string()));
    let list = owner.press(json!({ "part": "hearing", "id": "self:gigaam-v4-ctc" })).await;
    assert_eq!(app.settings.get(&ASR_MODEL, None).as_deref(), Some("gigaam-v4-ctc"));
    // A recognition server takes the model when it starts anew: until then the list says who hears, not with what.
    assert_eq!(list["now"], json!({ "group": "self", "title": "Мак в кабинете" }), "{list}");

    // Its voices are not here yet: what would come down is said first.
    let list = owner.list("voice").await;
    let items = list["items"].as_array().unwrap();
    let far = items.iter().find(|item| item["group"] == "self" && item["state"] == "download").unwrap();
    let (status, needs) = owner.needs(json!({ "part": "voice", "id": far["id"] })).await;
    assert_eq!((status, &needs["title"], &needs["mb"]), (StatusCode::CONFLICT, &far["title"], &far["mb"]), "{far}");
    assert!(items.iter().all(|item| item["group"] != "yandex"), "no speaker in this home");

    // A service hears and speaks, then this computer again by the word that its key is gone.
    app.secrets.set("llm:openai:key", Some("sk-test")).unwrap();
    owner.press(json!({ "part": "hearing", "id": "openai:gpt-transcribe", "both": true })).await;
    let sides = ComputerSpeech::read(&app.settings);
    assert_eq!((sides.hearing, sides.voice), (Side::Cloud, Side::Cloud));
    let (status, told) = owner.send("DELETE", &format!("{CHOICES}/key/openai?part=hearing"), Value::Null).await;
    assert_eq!((status, &told["message"]["now"]["group"]), (StatusCode::OK, &json!("self")), "{told}");
    let sides = ComputerSpeech::read(&app.settings);
    assert_eq!((sides.hearing, sides.voice), (Side::Here, Side::Here));
    assert_eq!(of(&told["message"], "groups", "openai")["state"], "key");
}
