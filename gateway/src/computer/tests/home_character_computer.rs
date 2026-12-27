//! The computer's part of whole_tests/home_character.rs: what only a computer has, tested with the whole gateway built.

use axum::http::StatusCode;
use serde_json::{json, Value};

use crate::whole_tests::home_character::*;

/// A computer as the home's centre: the voice waiting on it is its own, answered here and not passed on to its Турбо
/// (the rest of the scenario: whole_tests/home_character.rs, the centre and the voice waiting on its Турбо).
#[tokio::test]
async fn a_computer_that_is_the_centre_answers_its_own_waiting_voice_itself() {
    const PENDING: &str = "/api/v1/home/voice/pending";
    let dir = tempfile::tempdir().unwrap();
    let (app, turbo) = centre(dir.path(), None).await;
    let (viewer, owner) = (key(&app, &["station.view"]), key(&app, &["station.view", "models.manage"]));
    use crate::settings::definitions::{PendingWait, VoicePending, VOICE_PENDING};
    let own = VoicePending {
        model_id: "piper-denis".into(),
        voice_id: None,
        wait_for: PendingWait { kind: "file".into(), id: "piper-denis".into() },
        anyway: false,
        state: "failed".into(),
        reason: Some("файл голоса не скачался".into()),
        memory: None,
        recipe: None,
        since: "2026-11-19T10:00:00Z".into(),
    };
    app.settings.set(&VOICE_PENDING, &own, None).unwrap();
    let (_, view) = send(&app, "GET", PENDING, &viewer, Value::Null).await;
    assert_eq!((&view["turbo"], &view["pending"]["modelId"]), (&Value::Null, &json!("piper-denis")), "{view}");
    assert_eq!(view["pending"]["reason"], "файл голоса не скачался");
    let (status, view) = send(&app, "POST", PENDING, &owner, json!({ "answer": "cancel" })).await;
    assert_eq!((status, &view["pending"]), (StatusCode::OK, &Value::Null), "{view}");
    assert!(app.pc.models.pending().is_none(), "forgotten here");
    assert!(turbo.answers.lock().unwrap().is_empty(), "the centre's own voice is not the Турбо's");
}

/// One computer and no Турбо: the models of a character's voice are this computer's own, and the one chosen is taken
/// here (25.12: with one Mac the choice was never shown).
#[tokio::test]
async fn a_computer_alone_plans_a_characters_voice_by_its_own_models_and_takes_the_choice() {
    use crate::characters::ChooseBody;
    use crate::settings::definitions::HOME_VOICE_ENGINES;
    use crate::whole_tests::characters_contributes::{arthur_manifest, write_arthur};
    const VOICE: &str = "/api/v1/home/voice";
    let lab = crate::computer::tests::voice_lab_testing::lab().await;
    let app = &lab.app;
    write_arthur(&app.config.plugins.packages_dir, &arthur_manifest("1.2.0"));
    app.characters.sync();
    let owner = key(app, &["station.view", "models.manage"]);
    let asked = format!("{VOICE}?character=arthur:arthur");
    let (status, view) = send(app, "GET", &asked, &owner, Value::Null).await;
    assert_eq!((status, &view["turbo"], &view["chosen"]), (StatusCode::OK, &Value::Null, &Value::Null), "{view}");
    let engines = view["plan"]["engines"].as_array().unwrap();
    let of = |id: &str| engines.iter().find(|engine| engine["id"] == id).unwrap().clone();
    assert_eq!((&of("omnivoice")["state"], &of("omnivoice")["bestQuality"]), (&json!("ready"), &json!(true)), "{view}");
    assert_eq!(of("voxtream3")["recommended"], true, "{view}");

    // Chosen by the package, before the character answers: kept, and its voice goes with it when it is chosen.
    let choice = |of: &str, id: &str, engine: &str| json!({ of: id, "engine": engine });
    let (status, view) = send(app, "PUT", VOICE, &owner, choice("package", "arthur", "omnivoice")).await;
    assert_eq!((status, &view["plan"]["chosen"]), (StatusCode::OK, &json!("omnivoice")), "{view}");
    let body = ChooseBody { anyway: true, ..ChooseBody::default() };
    app.characters.choose("arthur:arthur", body, true, None).await.unwrap();
    assert_eq!(app.pc.models.chosen_voice().unwrap().model_id, "own:c-arthur-arthur-omnivoice");

    // Another one chosen by the package goes with the character too, though nobody named it for a Турбо.
    let (status, view) = send(app, "PUT", VOICE, &owner, choice("package", "arthur", "cosyvoice3")).await;
    assert_eq!((status, &view["plan"]["chosen"]), (StatusCode::OK, &json!("cosyvoice3")), "{view}");
    assert!(view["plan"]["voiceOn"].as_bool().unwrap(), "the one that speaks speaks on");

    // Back to the one that is here, by the character who answers now: it speaks with it at once.
    app.pc.models.choose(crate::models::models_service::VoiceRequest::card("yandex"), None).await.unwrap();
    let (status, view) = send(app, "PUT", VOICE, &owner, choice("character", "arthur:arthur", "omnivoice")).await;
    assert_eq!((status, &view["plan"]["chosen"]), (StatusCode::OK, &json!("omnivoice")), "{view}");
    assert_eq!(app.pc.models.chosen_voice().unwrap().model_id, "own:c-arthur-arthur-omnivoice");
    assert_eq!(app.settings.get(&HOME_VOICE_ENGINES, None).unwrap().len(), 1);

    // No room for it: refused in words before anything is kept.
    lab.memory.free_disk_mb.store(300, std::sync::atomic::Ordering::SeqCst);
    let (status, _) = send(app, "PUT", VOICE, &owner, choice("character", "arthur:arthur", "cosyvoice3")).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(app.settings.get(&HOME_VOICE_ENGINES, None).unwrap()["arthur:arthur"], "omnivoice");
}
