//! The tests of `characters/mod.rs` that need the whole gateway (`App`): its crate does not have it, the program does.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use crate::app::App;
use crate::characters::*;
use crate::config::{Config, Env};
use crate::core::events::GatewayEvent;
use crate::dialog::system_prompt::{wake_word_line, ALICE};
use crate::plugins::registry::tests::write_package;
use crate::whole_tests::characters_contributes::{arthur_manifest, bilingual_manifest, write_arthur};

/// A gateway with its packages in a folder of the test's own.
pub fn app(dir: &std::path::Path) -> Arc<App> {
    let env = Env::from_pairs([
        ("STATE_DIR", String::new()),
        ("PACKAGES_DIR", dir.join("packages").to_string_lossy().into_owned()),
        ("VOICE_LAB_DIR", dir.join("voice-lab").to_string_lossy().into_owned()),
        ("VOICE_LAB_RUNTIME_DIR", dir.join("runtime").to_string_lossy().into_owned()),
        ("TTS_MODELS_DIR", dir.join("voices").to_string_lossy().into_owned()),
        ("PACKAGES_FEED_URL", "off".into()),
    ]);
    App::build(Config::for_tests(&env)).unwrap()
}

fn rows(app: &App) -> Vec<(String, Option<String>)> {
    app.db
        .with(|c| {
            let mut statement = c.prepare("SELECT id, package FROM characters ORDER BY rowid")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
        .unwrap()
}

#[tokio::test]
async fn keeps_the_packages_characters_in_the_table_beside_the_built_in_ones_and_drops_those_gone() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.2.0"));
    app.characters.sync();
    let found = rows(&app);
    assert_eq!(found.len(), 2, "ДиВи and the package's character");
    assert_eq!(found[1], ("arthur:arthur".into(), Some("arthur".into())));
    let view = app.characters.view().await.unwrap();
    let arthur = view.characters.iter().find(|character| character.id == "arthur:arthur").unwrap();
    assert_eq!(arthur.avatar.as_deref(), Some("/media/packages/arthur/avatar.webp"));
    assert_eq!(arthur.samples[0].url, "/media/packages/arthur/samples/1.opus");
    assert_eq!(arthur.package.as_ref().unwrap().license.as_deref(), Some("CC BY-NC 4.0, некоммерчески"));
    let json = serde_json::to_value(arthur).unwrap();
    assert_eq!(
        json["tones"][0],
        json!({"id": "irony", "title": "Ирония", "default": 1, "options": [{"label": "мало"}, {"label": "в меру"}, {"label": "много"}]})
    );
    assert!(view.characters[0].builtin && view.characters[0].id == "alice");

    // The choice by id of the old screen takes it too.
    app.personas.set(json!({"presetId": "arthur:arthur"}).as_object().unwrap(), None).unwrap();
    assert!(app.personas.system_prompt(None).text.contains(&wake_word_line()));

    std::fs::remove_dir_all(dir.path().join("packages/arthur")).unwrap();
    app.characters.sync();
    assert_eq!(rows(&app).len(), 1, "a package gone takes its characters' rows");
}

/// The owner's wish of 23.12 (docs/plans/app-windows.md, «Characters»): a character, its voice and its word work
/// together. Its own word, at rest while another one listened, listens again with the choice; `word: false` leaves the
/// words as they are, and so does a character without a word of its own.
#[tokio::test]
async fn a_characters_own_word_listens_again_with_the_choice() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("packages");
    for (id, title, character) in [("word-arthur", "Артур", "arthur:arthur"), ("word-otto", "Отто", "otto:otto")]
    {
        let manifest = json!({
            "schema": 1, "id": id, "version": "1.0.0", "title": format!("Слово «{title}»"), "api": "^2",
            "runs": ["pc", "station", "stationServer"], "permissions": ["call:system/activator"],
            "contributes": { "activators": [{ "id": id, "title": title, "character": character }] }
        });
        write_package(&packages, &manifest, Some("export function f() { return 1; }"));
    }
    write_arthur(&packages, &arthur_manifest("1.2.0"));
    let app = app(dir.path());
    app.plugins.enable("word-arthur", None).await.unwrap();
    app.plugins.enable("word-otto", None).await.unwrap();
    let listens = || ["word-arthur", "word-otto"].map(|id| app.plugins.is_switched_on(id));
    assert_eq!(listens(), [false, true]);

    let body = |word| ChooseBody { voice: Some(false), word, ..ChooseBody::default() };
    let answer = app.characters.choose("arthur:arthur", body(Some(false)), false, None).await.unwrap();
    assert_eq!((answer.word, listens()), (None, [false, true]));
    let answer = app.characters.choose("arthur:arthur", body(None), false, None).await.unwrap();
    assert_eq!((answer.word.as_deref(), listens()), (Some("Артур"), [true, false]));
    let answer = app.characters.choose("alice", ChooseBody::default(), false, None).await.unwrap();
    assert_eq!((answer.word, listens()), (None, [true, false]));
}

/// The owner's wish of 24.12: a character's word lies in its own package, and a character without one is called by the
/// home's. The home's word app hears both (src/plugins/words.rs): it is told which at its start.
#[tokio::test]
async fn the_homes_word_app_hears_the_word_of_the_character_who_answers() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("packages");
    let word_app = |id: &str, title: &str, contributes: serde_json::Value| {
        let manifest = json!({
            "schema": 1, "id": id, "version": "1.0.0", "title": title, "api": "^2", "languages": ["ru", "en"],
            "runs": ["pc", "station", "stationServer"], "permissions": ["call:system/activator"],
            "contributes": contributes, "locales": { "en": { "activators": { "divi": { "title": "Hey Deevi" } } } }
        });
        write_package(&packages, &manifest, Some("export function f() { return 1; }"));
    };
    word_app("word", "Слово", json!({ "activators": [{ "id": "divi", "title": "Эй ДиВи" }], "characterWords": true }));
    let otto = json!([{ "id": "otto", "title": "Отто", "character": "otto:otto" }]);
    word_app("word-otto", "Слово «Отто»", json!({ "activators": otto }));
    let mut arthur = arthur_manifest("1.2.0");
    let word = json!({ "title": "Артур", "heard": ["артур"], "model": "words/arthur.bin" });
    arthur["contributes"]["characters"][0]["word"] = word;
    write_arthur(&packages, &arthur);
    let app = app(dir.path());
    app.settings.set(&crate::settings::definitions::LANGUAGE, &"ru".to_string(), None).unwrap();
    let body = |word| ChooseBody { voice: Some(false), word, ..ChooseBody::default() };
    let own = json!({ "own": true, "words": [] });
    let model = "/media/packages/arthur/words/arthur.bin";
    let arthurs = json!({ "own": false, "words": [{ "id": "arthur:arthur", "title": "Артур", "model": model }] });
    let view = |id: &'static str| {
        let plugins = app.plugins.clone();
        async move { serde_json::to_value(plugins.view_one(id).await.unwrap()).unwrap()["word"].clone() }
    };

    // Nobody listens yet: a character chosen switches nothing on.
    let answer = app.characters.choose("arthur:arthur", body(None), false, None).await.unwrap();
    assert_eq!((answer.word, app.plugins.is_switched_on("word")), (None, false));
    assert_eq!(view("arthur").await, json!({ "title": "Артур", "listens": false, "by": "word" }));

    app.plugins.enable("word", None).await.unwrap();
    assert_eq!(app.plugins.words_told("word"), own);
    assert_eq!(view("word").await, json!({ "title": "Эй ДиВи", "listens": true }));
    let answer = app.characters.choose("arthur:arthur", body(Some(false)), false, None).await.unwrap();
    assert_eq!((answer.word, app.plugins.words_told("word")), (None, own.clone()), "the words were to stay");
    let answer = app.characters.choose("arthur:arthur", body(None), false, None).await.unwrap();
    assert_eq!((answer.word.as_deref(), app.plugins.words_told("word")), (Some("Артур"), arthurs.clone()));
    assert_eq!(view("arthur").await, json!({ "title": "Артур", "listens": true, "by": "word" }));
    assert_eq!(view("word").await, json!({ "title": "Эй ДиВи", "listens": false }));
    let named = app.plugins.words_of("word").into_iter().map(|word| (word.id, word.character)).collect::<Vec<_>>();
    assert_eq!(named, [("divi".into(), None), ("arthur:arthur".into(), Some("arthur:arthur".to_string()))]);
    assert_eq!(app.plugins.words_told("word-otto"), own, "an app apart hears its own word only");

    // ДиВи, as every character without a word, is called by the home's own.
    let answer = app.characters.choose("alice", body(None), false, None).await.unwrap();
    assert_eq!((answer.word.as_deref(), app.plugins.words_told("word")), (Some("Эй ДиВи"), own.clone()));

    // The list of words: a character's one is picked and put away by its package; an app apart takes the place of both.
    app.plugins.enable("arthur", None).await.unwrap();
    assert_eq!(app.plugins.words_told("word"), arthurs);
    app.plugins.disable("arthur", None).await.unwrap();
    assert_eq!((app.plugins.words_told("word"), app.plugins.is_switched_on("word")), (own.clone(), true));
    // Switched off by a person, it stays so until it is switched on: its character answers to the home's own word.
    assert_eq!(view("arthur").await, json!({ "title": "Артур", "listens": false, "by": "word", "leftOff": true }));
    let answer = app.characters.choose("arthur:arthur", body(None), false, None).await.unwrap();
    assert_eq!((answer.word.as_deref(), app.plugins.words_told("word")), (Some("Эй ДиВи"), own.clone()));
    app.plugins.enable("arthur", None).await.unwrap();
    assert_eq!(view("arthur").await, json!({ "title": "Артур", "listens": true, "by": "word" }));
    app.plugins.enable("word-otto", None).await.unwrap();
    let on = || ["word", "word-otto"].map(|id| app.plugins.is_switched_on(id));
    assert_eq!((on(), app.plugins.character_word()), ([false, true], None));
    let answer = app.characters.choose("arthur:arthur", body(None), false, None).await.unwrap();
    assert_eq!((answer.word.as_deref(), on()), (Some("Артур"), [true, false]));

    // Switched off by hand, no choice brings a word back.
    app.plugins.disable("word", None).await.unwrap();
    let answer = app.characters.choose("alice", body(None), false, None).await.unwrap();
    assert_eq!((answer.word, on()), (None, [false, false]));
}

/// The home's word app is started anew when what it was told no longer holds: the character's package is gone, or the
/// home speaks another language.
#[tokio::test]
async fn the_homes_word_app_is_told_anew_when_the_character_goes_or_the_language_changes() {
    let dir = tempfile::tempdir().unwrap();
    let packages = dir.path().join("packages");
    let manifest = json!({
        "schema": 1, "id": "word", "version": "1.0.0", "title": "Слово", "api": "^2", "runs": ["pc", "station"],
        "permissions": ["call:system/activator"],
        "contributes": { "activators": [{ "id": "divi", "title": "Эй ДиВи" }], "characterWords": true }
    });
    write_package(&packages, &manifest, Some("export function f() { return 1; }"));
    let word = |title: &str| json!({ "title": title, "model": "words/arthur.bin" });
    let mut arthur = bilingual_manifest("1.2.0");
    arthur["contributes"]["characters"][0]["word"] = word("Артур");
    arthur["locales"]["en"]["characters"]["arthur"]["word"] = word("Arthur");
    write_arthur(&packages, &arthur);
    let app = app(dir.path());
    app.plugins.start();
    let starts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = starts.clone();
    let _seen = app.events.on("word-starts", move |event| {
        if matches!(event.as_ref(), GatewayEvent::PackagesChanged { change, package_id, .. }
            if change == "enabled" && package_id == "word")
        {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });
    let started = |times: usize| {
        let starts = starts.clone();
        async move {
            for _ in 0..200 {
                if starts.load(std::sync::atomic::Ordering::SeqCst) >= times {
                    return true;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            false
        }
    };
    app.plugins.enable("word", None).await.unwrap();
    app.plugins.enable("arthur", None).await.unwrap();
    // The program asks at its start; here the test does.
    assert_eq!(app.plugins.words_told("word")["words"][0]["title"], "Артур");
    assert!(started(2).await);

    app.settings.set(&crate::settings::definitions::LANGUAGE, &"en".to_string(), None).unwrap();
    assert!(started(3).await, "the English word has a model of its own");
    assert_eq!(app.plugins.words_told("word")["words"][0]["title"], "Arthur");

    std::fs::remove_dir_all(packages.join("arthur")).unwrap();
    app.plugins.rescan();
    app.plugins.announce("arthur", "removed", None, None);
    assert!(started(4).await, "the home's own word again");
    assert_eq!(app.plugins.words_told("word"), json!({ "own": true, "words": [] }));
    app.plugins.shutdown();
}

/// A hub on a home server has no voice server of ours: neither a character's own voice nor a fallback one sounds there,
/// and the hub says so instead of refusing the choice when the character answers already.
#[cfg(feature = "pc")]
#[tokio::test]
async fn without_a_voice_server_of_ours_a_character_answers_in_the_voice_there_is() {
    let dir = tempfile::tempdir().unwrap();
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.2.0"));
    let app = app(dir.path());
    let view = app.characters.view().await.unwrap();
    let arthur = view.characters.iter().find(|character| character.id == "arthur:arthur").unwrap();
    assert_eq!((arthur.voice.state, arthur.voice.fallback.is_none()), (VoiceState::Unsupported, true));
    let body = ChooseBody { install: true, ..ChooseBody::default() };
    let answer = app.characters.choose("arthur:arthur", body, true, None).await.unwrap();
    assert_eq!(answer.voice.state, VoiceState::Unsupported);
    assert_eq!(app.personas.chosen().unwrap().preset_id.as_deref(), Some("arthur:arthur"));
}

/// The list read again and again writes nothing: the row keeps its time and the settings revision stays, so the
/// computer of the pair takes no copy for a look (live, 11.11). A package updated changes its row, and the
/// revision with it.
#[tokio::test]
async fn reading_the_list_again_rewrites_no_row_and_moves_no_revision() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.2.0"));
    app.characters.view().await.unwrap();
    let revision = || crate::placement::transfer::revision(&app.db, &app.secrets).unwrap();
    let written = || -> String {
        app.db
            .with(|c| c.query_row("SELECT updated_at FROM characters WHERE id = 'arthur:arthur'", [], |row| row.get(0)))
            .unwrap()
    };
    let (before, at) = (revision(), written());
    // The times are to the millisecond: a row written anew would show it.
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    app.characters.view().await.unwrap();
    app.characters.sync();
    assert_eq!((revision(), written()), (before, at.clone()));

    std::fs::remove_dir_all(dir.path().join("packages/arthur")).unwrap();
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.3.0"));
    app.characters.view().await.unwrap();
    assert_eq!(revision(), before + 1);
    assert_ne!(written(), at);
}

#[tokio::test]
async fn a_character_that_does_not_check_out_stays_installed_and_is_not_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let mut broken = arthur_manifest("1.0.0");
    broken["contributes"]["characters"][0]["prompt"] = json!("");
    write_arthur(&dir.path().join("packages"), &broken);
    let view = app.characters.view().await.unwrap();
    let arthur = view.characters.iter().find(|character| character.id == "arthur:arthur").unwrap();
    assert!(arthur.problem.as_deref().unwrap().contains("нет prompt"));
    assert!(app.plugins.installed("arthur").is_some(), "the package stays");
    assert_eq!(rows(&app).len(), 1, "not offered for the choice by id");
    let refused = app.characters.choose("arthur:arthur", ChooseBody::default(), true, None).await.unwrap_err();
    assert_eq!(refused.status.as_u16(), 400);
}

#[tokio::test]
async fn a_character_its_feed_hides_is_not_offered_and_gives_its_place_to_alisa() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let mut manifest = arthur_manifest("1.2.0");
    manifest["contributes"]["characters"][0]["voiceOrigin"] = json!("unknown");
    write_arthur(&dir.path().join("packages"), &manifest);
    let body = ChooseBody { voice: Some(false), ..ChooseBody::default() };
    app.characters.choose("arthur:arthur", body, false, None).await.unwrap();
    let view = app.characters.view().await.unwrap();
    let arthur = view.characters.iter().find(|character| character.id == "arthur:arthur").unwrap();
    assert_eq!(arthur.voice_origin.as_deref(), Some("unknown"), "the panel says no one checked it");

    // Its feed hides it: not offered, ДиВи answers; its package stays on disk.
    crate::plugins::registry::set_installed(&app.db, "arthur", crate::plugins::registry::SOURCE_CATALOG, false, None)
        .unwrap();
    crate::plugins::registry::set_hidden(&app.db, "arthur", true).unwrap();
    let view = app.characters.view().await.unwrap();
    assert!(view.characters.iter().all(|character| character.id != "arthur:arthur"));
    assert_eq!(view.active.id.as_deref(), Some(ALICE));
    assert!(app.plugins.installed("arthur").is_some());
    // Shown again: offered again; the choice stays ДиВи's.
    crate::plugins::registry::set_hidden(&app.db, "arthur", false).unwrap();
    let view = app.characters.view().await.unwrap();
    assert!(view.characters.iter().any(|character| character.id == "arthur:arthur"));
    assert_eq!(view.active.id.as_deref(), Some(ALICE));
}

/// docs/plans/wake-word-station.md: an activator's word makes its character the house's — once, and only when that
/// character is here.
#[tokio::test]
async fn a_word_makes_its_character_the_houses_once_and_only_when_it_is_here() {
    use crate::ear::word::WordCharacter;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.2.0"));
    app.characters.sync();
    assert!(!app.characters.answer_as("butler:otto", "Отто"), "a word whose character is not installed");
    assert!(app.characters.answer_as("arthur:arthur", "Артур"));
    assert_eq!(app.personas.chosen().and_then(|chosen| chosen.preset_id).as_deref(), Some("arthur:arthur"));
    assert!(app.personas.system_prompt(None).text.starts_with("Ты — Артур, дворецкий умной колонки."));
    assert!(!app.characters.answer_as("arthur:arthur", "Артур"), "answers already");
}

/// A character of several languages: each phrase finds its text in its own, a newer kit is told and not applied, and
/// an owner's edit speaks in every language.
#[tokio::test]
async fn a_character_of_two_languages_answers_each_phrase_in_its_own() {
    use crate::dialog::Channel;
    use crate::whole_tests::characters_contributes::bilingual_manifest;
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let packages = dir.path().join("packages");
    write_arthur(&packages, &bilingual_manifest("1.0.0"));
    let without_voice = || ChooseBody { voice: Some(false), ..ChooseBody::default() };
    app.characters.choose("arthur:arthur", without_voice(), false, None).await.unwrap();
    let says = |language: Option<&str>| app.personas.system_prompt_in(None, Channel::Computer, language).text;
    assert!(says(Some("en")).starts_with("You are Arthur, the butler of a smart home.\nYour jokes are dry"));
    assert!(says(Some("ru")).starts_with("Ты — Артур, дворецкий умной колонки.\nШутишь сухо"));
    assert!(says(None).starts_with("Ты — Артур"), "a home with no language set is Russian");
    assert!(says(Some("de")).starts_with("Ты — Артур"), "no German of his own: the home's language");
    let station = app.personas.system_prompt_in(Some("kitchen"), Channel::Station, Some("en")).text;
    assert!(station.starts_with("You are Arthur") && station.contains(&wake_word_line()));
    app.settings.set(&crate::settings::definitions::LANGUAGE, &"en".to_string(), None).unwrap();
    assert!(says(None).starts_with("You are Arthur") && says(Some("de")).starts_with("You are Arthur"));
    assert!(says(Some("ru")).starts_with("Ты — Артур"));
    let shown = app.personas.view().unwrap().persona;
    assert!(shown.starts_with("You are Arthur"), "an English home reads his English text");

    // Saved as the panel shows it: no edit, both languages stay.
    app.personas.set(json!({"presetId": "arthur:arthur", "text": shown}).as_object().unwrap(), None).unwrap();
    let active = app.characters.view().await.unwrap().active;
    assert_eq!((active.edited, &active.update), (false, &json!(false)));
    assert!(says(Some("ru")).starts_with("Ты — Артур") && says(Some("en")).starts_with("You are Arthur"));

    // A newer text in the other language alone is news, never applied unasked.
    let mut newer = bilingual_manifest("1.1.0");
    newer["locales"]["en"]["characters"]["arthur"]["prompt"] = json!("You are Arthur. Version two.");
    std::fs::remove_dir_all(packages.join("arthur")).unwrap();
    write_arthur(&packages, &newer);
    let active = app.characters.view().await.unwrap().active;
    let told = "You are Arthur. Version two.\nYour jokes are dry and to the point.";
    assert_eq!((active.edited, &active.update), (false, &json!(told)));
    assert!(says(Some("en")).starts_with("You are Arthur, the butler"));
    app.characters.choose("arthur:arthur", without_voice(), false, None).await.unwrap();
    assert!(says(Some("en")).starts_with("You are Arthur. Version two."));

    // The owner's own words: said as written, whatever the language; his text back brings both languages back.
    let edit = |text: &str| {
        app.personas.set(json!({"presetId": "arthur:arthur", "text": text}).as_object().unwrap(), None).unwrap();
    };
    edit("You are Arthur. Speak in verse.");
    assert!(app.characters.view().await.unwrap().active.edited);
    assert!(says(Some("ru")).starts_with("You are Arthur. Speak in verse."));
    edit(told);
    assert!(!app.characters.view().await.unwrap().active.edited);
    assert!(says(Some("ru")).starts_with("Ты — Артур"));

    // Chosen by the id alone (an older panel): both languages too.
    app.personas.set(json!({"presetId": "alice"}).as_object().unwrap(), None).unwrap();
    app.personas.set(json!({"presetId": "arthur:arthur"}).as_object().unwrap(), None).unwrap();
    assert!(says(Some("en")).starts_with("You are Arthur. Version two.") && says(Some("ru")).starts_with("Ты — Артур"));
}

#[tokio::test]
async fn an_update_asked_for_brings_the_new_words_and_leaves_a_persons_own_alone() {
    use crate::settings::definitions::{RoomSetting, ROOMS};
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let update = |version: &str, prompt: &str| {
        let mut manifest = arthur_manifest(version);
        manifest["contributes"]["characters"][0]["prompt"] = json!(prompt);
        let _ = std::fs::remove_dir_all(dir.path().join("packages/arthur"));
        write_arthur(&dir.path().join("packages"), &manifest);
    };
    let says = |room: Option<&str>| {
        app.personas.system_prompt_in(room, crate::dialog::system_prompt::Channel::Station, None).text
    };
    update("1.2.0", "Ты — Артур, дворецкий.");
    let tones = Some(BTreeMap::from([("irony".to_string(), 2)]));
    let body = ChooseBody { tones, voice: Some(false), ..ChooseBody::default() };
    app.characters.choose("arthur:arthur", body, false, None).await.unwrap();
    let nursery = RoomSetting {
        character: Some("arthur:arthur".into()),
        persona: Some(app.characters.persona_for("arthur:arthur").unwrap()),
        ..RoomSetting::default()
    };
    app.settings.set(&ROOMS, &BTreeMap::from([("nursery".to_string(), nursery)]), None).unwrap();

    update("2.0.0", "Ты — Эрл Грей, дворецкий.");
    app.characters.renew("bublik", None).unwrap();
    assert!(says(None).starts_with("Ты — Артур, дворецкий."), "another package's update is not his");
    app.characters.renew("arthur", None).unwrap();
    assert!(says(None).starts_with("Ты — Эрл Грей, дворецкий.\nШутишь при каждом удобном случае."), "in his positions");
    assert!(says(Some("nursery")).starts_with("Ты — Эрл Грей, дворецкий.\n"), "the room that chose him too");
    let active = app.characters.view().await.unwrap().active;
    assert_eq!((active.edited, &active.update), (false, &json!(false)), "nothing left to press");

    let edit = json!({"presetId": "arthur:arthur", "text": "Ты — Артур. Отвечай стихами."});
    app.personas.set(edit.as_object().unwrap(), None).unwrap();
    update("2.1.0", "Ты — Эрл Грей. Новая версия.");
    app.characters.renew("arthur", None).unwrap();
    assert!(says(None).starts_with("Ты — Артур. Отвечай стихами."), "the words of a person stay");
    assert!(says(Some("nursery")).starts_with("Ты — Эрл Грей. Новая версия."));
    let active = app.characters.view().await.unwrap().active;
    assert!(active.edited && active.update.as_str().unwrap().starts_with("Ты — Эрл Грей. Новая версия."), "told");
}

#[tokio::test]
async fn chooses_a_character_with_its_tones_and_tells_edits_and_a_newer_text_apart() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    write_arthur(&dir.path().join("packages"), &arthur_manifest("1.2.0"));
    let body = ChooseBody {
        tones: Some(BTreeMap::from([("irony".to_string(), 2)])),
        voice: Some(false),
        ..ChooseBody::default()
    };
    let answer = app.characters.choose("arthur:arthur", body, false, None).await.unwrap();
    assert_eq!(answer.character.id, "arthur:arthur");
    let prompt = app.personas.system_prompt(None).text;
    assert!(
        prompt.starts_with("Ты — Артур, дворецкий умной колонки.\nШутишь при каждом удобном случае.\n"),
        "{prompt}"
    );
    assert!(prompt.contains(&wake_word_line()) && prompt.contains("Каждый ответ будет озвучен"));
    let active = app.characters.view().await.unwrap().active;
    assert_eq!((active.id.as_deref(), active.edited, &active.update), (Some("arthur:arthur"), false, &json!(false)));
    assert_eq!(active.tones, BTreeMap::from([("irony".to_string(), 2)]));

    // The owner's edit: kept; a newer text in the package is told, not applied.
    app.personas
        .set(json!({"presetId": "arthur:arthur", "text": "Ты — Артур. Отвечай стихами."}).as_object().unwrap(), None)
        .unwrap();
    let mut newer = arthur_manifest("1.3.0");
    newer["contributes"]["characters"][0]["prompt"] = json!("Ты — Артур, дворецкий. Новая версия.");
    std::fs::remove_dir_all(dir.path().join("packages/arthur")).unwrap();
    write_arthur(&dir.path().join("packages"), &newer);
    let active = app.characters.view().await.unwrap().active;
    assert!(active.edited);
    assert_eq!(active.update, json!("Ты — Артур, дворецкий. Новая версия.\nШутишь при каждом удобном случае."));
    assert!(app.personas.system_prompt(None).text.starts_with("Ты — Артур. Отвечай стихами."), "the edit stays");
    // «Обновить»: chosen again.
    let body = ChooseBody { voice: Some(false), tones: Some(active.tones), ..ChooseBody::default() };
    app.characters.choose("arthur:arthur", body, false, None).await.unwrap();
    let active = app.characters.view().await.unwrap().active;
    assert_eq!((active.edited, &active.update), (false, &json!(false)));
    assert!(app.personas.system_prompt(None).text.starts_with("Ты — Артур, дворецкий. Новая версия."));

    // ДиВи, built in, in the positions given and without a voice of her own (hers is the one chosen).
    let tones = BTreeMap::from([("irony".to_string(), 0), ("warmth".to_string(), 2)]);
    let body = ChooseBody { tones: Some(tones), ..ChooseBody::default() };
    let answer = app.characters.choose("alice", body, false, None).await.unwrap();
    assert_eq!((answer.character.builtin, answer.voice.state), (true, VoiceState::None));
    assert_eq!(answer.character.tones.len(), 3);
    let prompt = app.personas.system_prompt(None).text;
    assert!(prompt.starts_with("Ты — ДиВи,") && prompt.contains(&wake_word_line()), "{prompt}");
    assert!(prompt.contains("без шуток") && prompt.contains("близкая подруга"));
    let active = app.characters.view().await.unwrap().active;
    assert_eq!(active.id.as_deref(), Some("alice"));
    assert_eq!(active.tones, BTreeMap::from([("detail".into(), 1), ("irony".into(), 0), ("warmth".into(), 2)]));
    assert_eq!((active.edited, &active.update), (false, &json!(false)));
    // Its voice is not this caller's to change.
    let refused = app.characters.choose("arthur:arthur", ChooseBody::default(), false, None).await.unwrap_err();
    assert_eq!(refused.status.as_u16(), 403);
    assert_eq!(
        app.characters.choose("nobody", ChooseBody::default(), true, None).await.unwrap_err().status.as_u16(),
        404
    );
}
