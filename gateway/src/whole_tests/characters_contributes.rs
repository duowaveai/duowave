//! The tests of `characters/contributes.rs` that need the whole gateway (`App`): its crate does not have it, the
//! program does.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::characters::contributes::*;
use crate::plugins::registry::{read_package, tests::write_package, Candidate};

pub fn arthur_manifest(version: &str) -> Value {
    json!({
        "schema": 1, "kind": "character", "id": "arthur", "version": version, "api": "^2",
        "title": "Артур", "description": "ИИ-дворецкий: «сэр», сухой юмор",
        "runs": ["pc", "station", "stationServer"], "license": "CC BY-NC 4.0, некоммерчески",
        "contributes": { "characters": [{
            "id": "arthur", "gender": "male", "color": "#7A8CA5", "avatar": "avatar.webp",
            "prompt": "Ты — Артур, дворецкий умной колонки.",
            "tones": [{ "id": "irony", "title": "Ирония", "default": 1, "options": [
                { "label": "мало", "line": "Шутишь редко." },
                { "label": "в меру", "line": "Шутишь сухо и к месту." },
                { "label": "много", "line": "Шутишь при каждом удобном случае." }
            ] }],
            "samples": [{ "text": "Чай подан, сэр.", "file": "samples/1.opus" }],
            "fallbackVoice": "piper-denis",
            "voices": {
                "omnivoice": { "file": "voices/omnivoice.pt", "model": "c5fdb5cc" },
                "cosyvoice3": { "file": "voices/cosyvoice3.pt", "model": "0000000" },
                "f5tts": { "file": "voices/f5.pt", "model": "1" }
            },
            "ref": { "file": "voices/ref.wav", "text": "Чай подан, сэр. Изволите ещё что-нибудь?" },
            "voiceOrigin": "synthetic"
        }] }
    })
}

/// The package on disk with its files (made up: no voice is real).
pub fn write_arthur(root: &Path, manifest: &Value) -> CharacterPackage {
    let dir = write_package(root, manifest, None);
    let assets = dir.join("assets");
    std::fs::create_dir_all(assets.join("samples")).unwrap();
    std::fs::create_dir_all(assets.join("voices")).unwrap();
    std::fs::write(assets.join("avatar.webp"), b"RIFF\0\0\0\0WEBPVP8 ").unwrap();
    std::fs::write(assets.join("samples/1.opus"), b"OggS").unwrap();
    std::fs::write(assets.join("voices/omnivoice.pt"), b"snapshot omnivoice").unwrap();
    std::fs::write(assets.join("voices/cosyvoice3.pt"), b"snapshot cosyvoice3").unwrap();
    std::fs::write(assets.join("voices/ref.wav"), b"RIFF wav").unwrap();
    std::fs::create_dir_all(assets.join("words")).unwrap();
    std::fs::write(assets.join("words/arthur.bin"), b"a word's model").unwrap();
    let (id, version) = (manifest["id"].as_str().unwrap(), manifest["version"].as_str().unwrap());
    match read_package(&dir, id, version) {
        Candidate::Ready(package) => crate::plugins::character_package(&package),
        Candidate::Broken { problems, .. } => panic!("{problems:?}"),
    }
}

fn with(mut manifest: Value, pointer: &str, value: Value) -> Value {
    *manifest.pointer_mut(pointer).unwrap_or_else(|| panic!("{pointer}")) = value;
    manifest
}

fn problem(manifest: Value) -> String {
    let root = tempfile::tempdir().unwrap();
    let package = write_arthur(root.path(), &manifest);
    match read(&package).remove(0) {
        Err(rejected) => rejected.problem,
        Ok(character) => panic!("accepted: {character:?}"),
    }
}

#[test]
fn reads_the_plans_character_and_skips_an_engine_it_does_not_know() {
    let root = tempfile::tempdir().unwrap();
    let package = write_arthur(root.path(), &arthur_manifest("1.2.0"));
    let character = read(&package).remove(0).unwrap();
    assert_eq!((character.id.as_str(), character.title.as_str()), ("arthur:arthur", "Артур"));
    assert_eq!(character.gender, Some(Gender::Male));
    assert_eq!(character.avatar.as_deref(), Some("avatar.webp"));
    assert_eq!(character.voices.keys().collect::<Vec<_>>(), ["cosyvoice3", "omnivoice"]);
    assert_eq!(character.skipped, ["f5tts"], "an engine this gateway does not know is skipped");
    assert_eq!(character.voices["omnivoice"].model.as_deref(), Some("c5fdb5cc"));
    assert_eq!(character.reference.as_ref().unwrap().file, "voices/ref.wav");
    assert_eq!(character.tones[0].default, 1);
    assert_eq!(character.license.as_deref(), Some("CC BY-NC 4.0, некоммерчески"));
    assert!(character.speaks());
    let cat = tempfile::tempdir().unwrap();
    let bublik = with(arthur_manifest("1.0.0"), "/contributes/characters/0/gender", json!("any"));
    assert_eq!(read(&write_arthur(cat.path(), &bublik)).remove(0).unwrap().gender, Some(Gender::Any));
}

#[test]
fn composes_the_prompt_with_the_tones_chosen_or_their_defaults() {
    let root = tempfile::tempdir().unwrap();
    let character = read(&write_arthur(root.path(), &arthur_manifest("1.2.0"))).remove(0).unwrap();
    assert_eq!(character.text(None), "Ты — Артур, дворецкий умной колонки.\nШутишь сухо и к месту.");
    let much = BTreeMap::from([("irony".to_string(), 2)]);
    assert!(character.text(Some(&much)).ends_with("\nШутишь при каждом удобном случае."));
    let wrong = BTreeMap::from([("irony".to_string(), 9), ("nothing".to_string(), 0)]);
    assert_eq!(character.positions(Some(&wrong)), BTreeMap::from([("irony".to_string(), 1)]));
}

/// The hand check 47 of 05.12: with the interface in English, the character's sheet spoke its package's Russian. Its
/// texts in `locales.<code>.characters` are shown in the interface's language; its prompt and lines stay its own.
#[test]
fn shows_a_character_in_the_interfaces_language_and_keeps_its_prompt() {
    let root = tempfile::tempdir().unwrap();
    let mut manifest = arthur_manifest("1.2.0");
    manifest["languages"] = json!(["ru", "en"]);
    manifest["locales"] = json!({ "en": { "title": "Arthur", "characters": { "arthur": {
        "title": "Arthur", "description": "An AI butler: «sir», dry humour",
        "tones": { "irony": { "title": "Irony", "options": ["little", "", "much"] } }
    } } } });
    let character = read(&write_arthur(root.path(), &manifest)).remove(0).unwrap();
    let english = character.shown(&["en".to_string(), "ru".to_string()]);
    assert_eq!(
        (english.title.as_str(), english.description.as_deref()),
        ("Arthur", Some("An AI butler: «sir», dry humour"))
    );
    assert_eq!(english.tones[0].title, "Irony");
    let labels: Vec<&str> = english.tones[0].options.iter().map(|option| option.label.as_str()).collect();
    assert_eq!(labels, ["little", "в меру", "much"], "an empty label keeps its own");
    assert_eq!(english.text(None), character.text(None), "the model reads its own prompt and lines");
    // The package's own language first, or a language it has no texts in: its own texts.
    assert_eq!(character.shown(&["ru".to_string(), "en".to_string()]).tones[0].title, "Ирония");
    assert_eq!(character.shown(&["de".to_string()]).title, "Артур");
    // A character the package does not have is a problem of the manifest.
    let mut wrong = manifest.clone();
    wrong["locales"]["en"]["characters"] = json!({ "nobody": { "title": "Nobody" } });
    let dir = write_package(root.path(), &with(wrong, "/id", json!("arthur-two")), None);
    match read_package(&dir, "arthur-two", "1.2.0") {
        Candidate::Broken { problems, .. } => {
            assert!(problems.iter().any(|problem| problem.contains("nobody")), "{problems:?}")
        }
        Candidate::Ready(_) => panic!("accepted"),
    }
}

/// Arthur speaking English as himself: his own prompt, lines, sample, fallback and voice in it.
pub fn bilingual_manifest(version: &str) -> Value {
    let mut manifest = arthur_manifest(version);
    manifest["languages"] = json!(["ru", "en", "de"]);
    manifest["locales"] = json!({
        "en": { "title": "Arthur", "characters": { "arthur": {
            "title": "Arthur", "prompt": "You are Arthur, the butler of a smart home.",
            "tones": { "irony": { "title": "Irony", "options": ["little", "just right", "a lot"],
                "lines": ["You rarely joke.", "Your jokes are dry and to the point.", "You joke at every turn."] } },
            "samples": [{ "text": "Tea is served, sir.", "file": "samples/1.opus" }],
            "fallbackVoice": "piper-en_US-mike-medium",
            "voices": { "omnivoice": { "file": "voices/omnivoice.pt", "model": "c5fdb5cc" } },
            "ref": { "file": "voices/ref.wav", "text": "Tea is served, sir. Will there be anything else?" }
        } } },
        "de": { "title": "Arthur", "characters": { "arthur": { "description": "Ein Butler" } } }
    });
    manifest
}

/// Stage 1 of docs/plans/catalog-before-launch.md: a language with a `prompt` is one the character speaks as itself.
#[test]
fn a_kit_gives_a_character_its_own_text_samples_and_voice_in_another_language() {
    let root = tempfile::tempdir().unwrap();
    let character = read(&write_arthur(root.path(), &bilingual_manifest("1.0.0"))).remove(0).unwrap();
    assert_eq!(character.kits.keys().collect::<Vec<_>>(), ["en"], "a card only translated is no kit");
    let much = BTreeMap::from([("irony".to_string(), 2)]);
    let english = "You are Arthur, the butler of a smart home.\nYou joke at every turn.".to_string();
    assert_eq!(character.kit_texts(Some(&much)), Some(BTreeMap::from([("en".to_string(), english)])));
    assert!(character.text(Some(&much)).starts_with("Ты — Артур"), "its source is as it was");
    assert_eq!(character.prompt_in(Some("en-US")), "You are Arthur, the butler of a smart home.");
    assert_eq!(character.prompt_in(Some("de")), character.prompt);
    let kit = &character.kits["en"];
    assert_eq!(kit.voices.keys().collect::<Vec<_>>(), ["omnivoice"]);
    assert_eq!(kit.fallback_voice.as_deref(), Some("piper-en_US-mike-medium"));
    let shown = character.shown(&["en".to_string(), "ru".to_string()]);
    assert_eq!((shown.samples[0].text.as_str(), shown.tones[0].title.as_str()), ("Tea is served, sir.", "Irony"));
    assert_eq!(shown.tones[0].options[2].label, "a lot");
    assert_eq!(shown.tones[0].options[2].line, "You joke at every turn.");
    assert_eq!(character.shown(&["de".to_string()]).samples[0].text, "Чай подан, сэр.");
    // A character of one language has no kits at all: its choice is stored as before.
    let one = tempfile::tempdir().unwrap();
    let plain = read(&write_arthur(one.path(), &arthur_manifest("1.0.0"))).remove(0).unwrap();
    assert_eq!(plain.kit_texts(None), None);
}

/// Where its own voice cannot be, a character speaks the home's language: with the voice its package names for it, else
/// with the language's own (whoever knows it), never with a Russian one in another home.
#[test]
fn names_the_voices_that_stand_in_for_its_own_by_the_homes_language() {
    let root = tempfile::tempdir().unwrap();
    let mut manifest = bilingual_manifest("1.0.0");
    let character = read(&write_arthur(root.path(), &manifest)).remove(0).unwrap();
    let russian = character.fallbacks("ru");
    assert_eq!(russian[0], "piper-denis");
    assert!(russian.len() > 1, "then the Russian voices like it by its gender");
    assert_eq!(character.fallbacks("en"), ["piper-en_US-mike-medium"]);
    assert!(character.fallbacks("de").is_empty(), "it has no kit there");
    manifest["locales"]["en"]["characters"]["arthur"].as_object_mut().unwrap().remove("fallbackVoice");
    let nameless = read(&write_arthur(root.path(), &with(manifest, "/version", json!("1.0.1")))).remove(0).unwrap();
    assert!(nameless.fallbacks("en").is_empty(), "the source's voice speaks Russian");
}

/// The word that wakes the home for a character lies in its package, one for each language (the owner, 24.12).
#[test]
fn brings_the_word_it_is_called_by_in_the_homes_language() {
    let root = tempfile::tempdir().unwrap();
    let word = |title: &str| json!({ "title": title, "heard": ["Артур ", ""], "model": "words/arthur.bin" });
    let mut manifest = bilingual_manifest("1.0.0");
    manifest["contributes"]["characters"][0]["word"] = word("Артур");
    let character = read(&write_arthur(root.path(), &manifest)).remove(0).unwrap();
    let russian = character.word_in("ru").unwrap();
    assert_eq!((russian.title.as_str(), russian.model.as_str()), ("Артур", "words/arthur.bin"));
    assert_eq!(russian.heard, ["артур"]);
    assert_eq!(character.word_in("en"), Some(russian), "a name is a name: its source's word calls it anywhere");
    manifest["locales"]["en"]["characters"]["arthur"]["word"] = word("Arthur");
    let manifest = with(manifest, "/version", json!("1.0.1"));
    let character = read(&write_arthur(root.path(), &manifest)).remove(0).unwrap();
    let title = |home: &str| character.word_in(home).unwrap().title.clone();
    assert_eq!(
        [title("ru"), title("en"), title("de")],
        ["Артур", "Arthur", "Arthur"],
        "a third language: the English one"
    );
    let plain = read(&write_arthur(root.path(), &with(arthur_manifest("1.0.2"), "/title", json!("Артур")))).remove(0);
    assert_eq!(plain.unwrap().word_in("ru"), None);
    // A word that is not whole keeps the character out, and says what of it is wrong.
    let wrong = |word: Value| {
        let mut manifest = arthur_manifest("1.0.0");
        manifest["contributes"]["characters"][0]["word"] = word;
        problem(manifest)
    };
    assert!(wrong(json!({ "title": "Артур", "model": "words/none.bin" })).contains("words/none.bin"));
    assert!(wrong(json!({ "title": "Артур", "model": "avatar.webp" })).contains("word.model"));
    assert!(wrong(json!({ "title": "А".repeat(41), "model": "words/arthur.bin" })).contains("title"));
    assert!(wrong(json!({ "title": "Артур", "heard": "артур", "model": "words/arthur.bin" })).contains("heard"));
}

#[test]
fn refuses_a_kit_that_would_mix_the_languages_or_name_a_file_not_there() {
    let kit = "/locales/en/characters/arthur";
    let wrong = |path: &str, value: Value| problem(with(bilingual_manifest("1.0.0"), &format!("{kit}{path}"), value));
    let lines = wrong("/tones/irony/lines", json!(["You rarely joke."]));
    assert!(lines.starts_with("locales.en: tones.irony.lines"), "{lines}");
    let without = wrong("/tones", json!({}));
    assert!(without.contains("tones.irony.lines"), "a Russian line in an English prompt: {without}");
    assert!(wrong("/prompt", json!("")).starts_with("locales.en: "));
    assert!(wrong("/prompt", json!("x".repeat(4001))).starts_with("locales.en: "));
    assert!(wrong("/voices/omnivoice/file", json!("voices/none.pt")).contains("voices/none.pt"));
    // A voice in any of its languages says whose it is.
    let mut nameless = bilingual_manifest("1.0.0");
    let character = nameless["contributes"]["characters"][0].as_object_mut().unwrap();
    for key in ["voices", "ref", "voiceOrigin"] {
        character.remove(key);
    }
    assert!(problem(nameless).contains("voiceOrigin"));
}

#[test]
fn takes_a_voice_of_no_known_origin_and_keeps_the_word() {
    let root = tempfile::tempdir().unwrap();
    let manifest = with(arthur_manifest("1.0.0"), "/contributes/characters/0/voiceOrigin", json!("unknown"));
    let found = read(&write_arthur(root.path(), &manifest));
    assert_eq!(found[0].as_ref().unwrap().voice_origin.as_deref(), Some("unknown"));
}

#[test]
fn hides_a_character_that_does_not_check_out_and_says_why() {
    let cases = [
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/prompt", json!("")), "нет prompt"),
        (
            with(arthur_manifest("1.0.0"), "/contributes/characters/0/prompt", json!("а".repeat(MAX_PROMPT + 1))),
            "prompt: до 4000",
        ),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/avatar", json!("../secret.png")), "без «..»"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/avatar", json!("avatar.svg")), "webp, png"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/avatar", json!("missing.png")), "нет файла"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/color", json!("blue")), "color"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/gender", json!("robot")), "gender"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/voiceOrigin", json!("actor")), "voiceOrigin"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/tones/0/default", json!(5)), "default"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/ref/text", json!("")), "слова образца"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters/0/id", json!("Артур")), "id:"),
        (with(arthur_manifest("1.0.0"), "/contributes/characters", json!([])), "непустой список"),
    ];
    for (manifest, expected) in cases {
        let found = problem(manifest);
        assert!(found.contains(expected), "{expected}: {found}");
    }
    let mut anonymous = arthur_manifest("1.0.0");
    anonymous["contributes"]["characters"][0].as_object_mut().unwrap().remove("voiceOrigin");
    assert!(problem(anonymous).contains("voiceOrigin"), "whose voice it is must be said");
    // The rest of the package's characters stand.
    let mut two = arthur_manifest("1.0.0");
    let mut second = two["contributes"]["characters"][0].clone();
    second["id"] = json!("arthur-junior");
    second["prompt"] = json!("");
    two["contributes"]["characters"].as_array_mut().unwrap().push(second);
    let root = tempfile::tempdir().unwrap();
    let found = read(&write_arthur(root.path(), &two));
    assert!(found[0].is_ok());
    assert_eq!(found[1].as_ref().unwrap_err().id, "arthur:arthur-junior");
}
