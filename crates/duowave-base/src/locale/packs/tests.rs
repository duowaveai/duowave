//! The foundation against a local server: a newer signed pack is taken and used at once; every bad case is refused
//! and the pack in use stays; 404 leaves the built-in packs serving.

use std::sync::Arc;

use axum::routing::get;
use serde::Deserialize;

use super::refresh::{hash, Index, Refresh};
use super::*;

/// A test kind's shape: words, and a «pattern» that must compile.
#[derive(Debug, Deserialize)]
struct Words {
    words: Vec<String>,
    #[serde(default)]
    pattern: Option<String>,
}

fn parse(text: &str) -> Result<Parsed, String> {
    let words: Words = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if let Some(pattern) = &words.pattern {
        regex::Regex::new(pattern).map_err(|error| format!("a pattern does not compile: {error}"))?;
    }
    Ok(Arc::new(words))
}

const RU: &str = r#"{"language": "ru", "version": 1, "format": 1, "status": "checked", "words": ["да"]}"#;
const EN: &str = r#"{"language": "en", "version": 1, "format": 1, "status": "checked", "words": ["yes"]}"#;

fn packs() -> Arc<Packs> {
    let packs = Arc::new(Packs::new());
    packs.register(Spec { kind: Kind::Sense, format: 1, parse, check: None, built_in: &[("ru", RU), ("en", EN)] });
    packs
}

fn words(packs: &Packs, code: &str) -> Option<Vec<String>> {
    packs.current::<Words>(Kind::Sense, code).map(|words| words.words.clone())
}

fn pack(code: &str, version: u64, format: u32, words: &str) -> String {
    format!(
        r#"{{"language": "{code}", "version": {version}, "format": {format}, "status": "draft", "words": [{words}]}}"#
    )
}

#[test]
fn the_built_in_packs_serve_and_a_language_without_one_has_none() {
    let packs = packs();
    assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string()]));
    assert_eq!(words(&packs, "en-GB"), Some(vec!["yes".to_string()]));
    assert_eq!(words(&packs, "de"), None);
    assert_eq!(packs.languages(Kind::Sense), ["en", "ru"]);
    assert_eq!(packs.header(Kind::Sense, "ru").map(|header| header.status), Some(Status::Checked));
    assert!(!packs.registered(Kind::Talk));
}

#[test]
fn an_offered_pack_is_taken_only_newer_readable_and_checked() {
    let packs = packs();
    assert!(packs.offer(Kind::Sense, "de", &pack("de", 1, 1, r#""ja""#)).is_ok(), "a new language");
    assert_eq!(words(&packs, "de"), Some(vec!["ja".to_string()]));
    assert!(packs.fetched(Kind::Sense, "de"));
    let refused = |code: &str, text: &str| packs.offer(Kind::Sense, code, text).unwrap_err();
    assert!(matches!(refused("de", &pack("de", 1, 1, r#""jein""#)), Refusal::NotNewer { .. }));
    assert!(matches!(refused("ru", &pack("ru", 1, 1, r#""ага""#)), Refusal::NotNewer { .. }), "not over the built-in");
    assert!(matches!(refused("de", &pack("de", 2, 2, r#""jein""#)), Refusal::Format { found: 2, reads: 1 }));
    assert!(matches!(refused("de", &pack("fr", 2, 1, r#""oui""#)), Refusal::Language { .. }));
    let broken = r#"{"language": "de", "version": 2, "format": 1, "words": ["ja"], "pattern": "(ja"}"#;
    assert!(matches!(refused("de", broken), Refusal::Check(_)));
    assert!(matches!(refused("de", "{}"), Refusal::Header(_)));
    assert!(matches!(packs.offer(Kind::Talk, "de", &pack("de", 2, 1, "")).unwrap_err(), Refusal::Unknown(Kind::Talk)));
    assert_eq!(words(&packs, "de"), Some(vec!["ja".to_string()]), "every refusal left the pack in use");
    assert!(packs.offer(Kind::Sense, "ru", &pack("ru", 2, 1, r#""да", "ага""#)).is_ok(), "newer than the built-in");
    assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string(), "ага".to_string()]));
}

/// A kind's check: «jein» is no word of a pack.
fn no_jein(pack: &Parsed) -> Result<(), String> {
    let words = pack.downcast_ref::<Words>().ok_or("not a test pack")?;
    match words.words.iter().any(|word| word == "jein") {
        true => Err("«jein» is no answer".into()),
        false => Ok(()),
    }
}

#[test]
fn a_kind_s_check_refuses_an_offered_pack_and_leaves_the_built_in_one_alone() {
    let packs = Packs::new();
    const BUILT_IN: &str = r#"{"language": "de", "version": 1, "format": 1, "status": "checked", "words": ["jein"]}"#;
    packs.register(Spec { kind: Kind::Sense, format: 1, parse, check: Some(no_jein), built_in: &[("de", BUILT_IN)] });
    assert_eq!(words(&packs, "de"), Some(vec!["jein".to_string()]), "a built-in pack is read, not checked");
    let refused = packs.offer(Kind::Sense, "de", &pack("de", 2, 1, r#""ja", "jein""#)).unwrap_err();
    assert_eq!(refused, Refusal::Check("«jein» is no answer".into()));
    assert_eq!(words(&packs, "de"), Some(vec!["jein".to_string()]), "the pack in use stays");
    assert!(packs.offer(Kind::Sense, "de", &pack("de", 2, 1, r#""ja""#)).is_ok());
    assert_eq!(words(&packs, "de"), Some(vec!["ja".to_string()]));
}

#[test]
fn the_home_holds_ru_en_the_household_s_and_what_was_heard() {
    let packs = packs();
    assert!(packs.held().starts_with(&["ru".to_string(), "en".to_string()]));
    assert!(packs.hold("de-AT"));
    assert!(!packs.hold("de"), "held already");
    assert!(!packs.hold("ru"));
    assert!(!packs.hold("not a code"));
    assert!(packs.held().contains(&"de".to_string()));
}

/// The server: an index signed by `signer`, the packs as given.
struct Server {
    key: minisign::KeyPair,
}

impl Server {
    fn new() -> Server {
        Server { key: minisign::KeyPair::generate_unencrypted_keypair().unwrap() }
    }

    fn public(&self) -> String {
        self.key.pk.to_base64()
    }

    fn sign(&self, data: &[u8]) -> String {
        minisign::sign(Some(&self.key.pk), &self.key.sk, std::io::Cursor::new(data), None, None).unwrap().to_string()
    }

    /// Serves an index with its signature (none: the index alone) and the files `served`.
    async fn serve(index: Option<(String, Option<String>)>, served: Vec<(String, String)>) -> String {
        let mut app = axum::Router::new();
        if let Some((index, signature)) = index {
            app = app.route("/packs/index.json", get(move || async move { index }));
            if let Some(signature) = signature {
                app = app.route("/packs/index.json.minisig", get(move || async move { signature }));
            }
        }
        for (path, body) in served {
            app = app.route(&format!("/packs/{path}"), get(move || async move { body }));
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}/packs")
    }
}

fn index_of(listed: &[(&str, &str, u64, u32, &str)]) -> String {
    let mut index = Index { format: 1, ..Index::default() };
    for (kind, code, version, format, text) in listed {
        index.packs.entry(kind.to_string()).or_default().insert(
            code.to_string(),
            refresh::Entry { version: *version, format: *format, status: Status::Draft, sha256: hash(text.as_bytes()) },
        );
    }
    serde_json::to_string(&index).unwrap()
}

fn refresh(packs: &Arc<Packs>, folder: &std::path::Path, server: &str, key: &str) -> Refresh {
    Refresh::new(packs.clone(), folder.to_path_buf(), server, &[key.to_string()], crate::utils::http::client()).unwrap()
}

#[tokio::test]
async fn a_newer_signed_pack_is_taken_used_at_once_kept_and_taken_again_at_the_next_start() {
    let server = Server::new();
    let german = pack("de", 3, 1, r#""ja""#);
    let russian = pack("ru", 2, 1, r#""да", "ага""#);
    let index = index_of(&[("sense", "de", 3, 1, &german), ("sense", "ru", 2, 1, &russian)]);
    let signature = server.sign(index.as_bytes());
    let url = Server::serve(
        Some((index, Some(signature))),
        vec![("sense/de.json".into(), german.clone()), ("sense/ru.json".into(), russian.clone())],
    )
    .await;
    let folder = tempfile::tempdir().unwrap();
    let packs = packs();
    let refresh = refresh(&packs, folder.path(), &url, &server.public());
    let pass = refresh.once().await;
    assert_eq!(pass.taken, [(Kind::Sense, "ru".to_string())], "German is not held: not fetched");
    assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string(), "ага".to_string()]), "used at once");
    packs.hold("de");
    let pass = refresh.once().await;
    assert_eq!(pass.taken, [(Kind::Sense, "de".to_string())]);
    assert_eq!(words(&packs, "de"), Some(vec!["ja".to_string()]));
    assert!(refresh.once().await.taken.is_empty(), "nothing newer");
    // The next start: the kept copies, without the server; the heard language is held again.
    let restarted = self::packs();
    let again = self::refresh(&restarted, folder.path(), "http://127.0.0.1:9/packs", &server.public());
    let mut kept = again.take_kept();
    kept.sort();
    assert_eq!(kept, [(Kind::Sense, "de".to_string()), (Kind::Sense, "ru".to_string())]);
    assert_eq!(words(&restarted, "de"), Some(vec!["ja".to_string()]));
    assert!(restarted.held().contains(&"de".to_string()));
    // A kept pack changed on the disk is not taken.
    std::fs::write(folder.path().join("sense/ru.json"), pack("ru", 9, 1, r#""нет""#)).unwrap();
    let third = self::packs();
    let taken = self::refresh(&third, folder.path(), "http://127.0.0.1:9/packs", &server.public()).take_kept();
    assert_eq!(taken, [(Kind::Sense, "de".to_string())]);
    assert_eq!(words(&third, "ru"), Some(vec!["да".to_string()]));
}

#[tokio::test]
async fn an_index_without_its_signature_or_with_a_foreign_one_is_refused() {
    let server = Server::new();
    let russian = pack("ru", 2, 1, r#""ага""#);
    let index = index_of(&[("sense", "ru", 2, 1, &russian)]);
    let foreign = Server::new().sign(index.as_bytes());
    for signature in [Some(foreign), None] {
        let served = vec![("sense/ru.json".to_string(), russian.clone())];
        let url = Server::serve(Some((index.clone(), signature)), served).await;
        let packs = packs();
        let folder = tempfile::tempdir().unwrap();
        let pass = refresh(&packs, folder.path(), &url, &server.public()).once().await;
        assert!(pass.taken.is_empty());
        assert!(!pass.not_served, "an index is served, its signature is not good");
        assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string()]));
        assert!(!folder.path().join("index.json").exists(), "an unsigned index is not kept");
    }
}

#[tokio::test]
async fn a_pack_whose_hash_version_format_or_check_fails_is_refused_and_the_one_in_use_stays() {
    let server = Server::new();
    let named = pack("ru", 2, 1, r#""ага""#);
    let other = pack("ru", 2, 1, r#""ого""#);
    let wrong_version = pack("en", 3, 1, r#""yeah""#);
    let newer_format = pack("de", 2, 2, r#""ja""#);
    let broken = r#"{"language": "fr", "version": 2, "format": 1, "words": ["oui"], "pattern": "(oui"}"#.to_string();
    let index = index_of(&[
        ("sense", "ru", 2, 1, &named),
        ("sense", "en", 2, 1, &wrong_version),
        ("sense", "de", 2, 2, &newer_format),
        ("sense", "fr", 2, 1, &broken),
        ("lexicon", "ru", 1, 1, &named),
    ]);
    let signature = server.sign(index.as_bytes());
    let url = Server::serve(
        Some((index, Some(signature))),
        vec![
            ("sense/ru.json".into(), other),
            ("sense/en.json".into(), wrong_version),
            ("sense/de.json".into(), newer_format),
            ("sense/fr.json".into(), broken),
        ],
    )
    .await;
    let packs = packs();
    packs.hold("de");
    packs.hold("fr");
    let folder = tempfile::tempdir().unwrap();
    let pass = refresh(&packs, folder.path(), &url, &server.public()).once().await;
    assert!(pass.taken.is_empty(), "{pass:?}");
    let mut refused: Vec<String> = pass.refused.iter().map(|(_, code, _)| code.clone()).collect();
    refused.sort();
    assert_eq!(refused, ["de", "en", "fr", "ru"], "{pass:?}");
    assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string()]));
    assert_eq!(words(&packs, "en"), Some(vec!["yes".to_string()]));
    assert_eq!(words(&packs, "de"), None);
    assert!(!folder.path().join("sense/ru.json").exists(), "a refused pack is not kept");
}

#[tokio::test]
async fn the_languages_a_home_may_speak_are_the_commands_packs_here_and_on_the_server() {
    let server = Server::new();
    let entry = |status| refresh::Entry { version: 1, format: 1, status, sha256: hash(b"none") };
    let mut index = Index { format: 1, ..Index::default() };
    for (kind, code, status) in [
        ("commands", "de", Status::Checked),
        ("sense", "de", Status::Draft),
        ("commands", "fr", Status::Checked),
        ("talk", "fr", Status::Checked),
        ("sense", "it", Status::Checked),
        ("commands", "en", Status::Draft),
    ] {
        index.packs.entry(kind.to_string()).or_default().insert(code.to_string(), entry(status));
    }
    let index = serde_json::to_string(&index).unwrap();
    let signature = server.sign(index.as_bytes());
    let url = Server::serve(Some((index, Some(signature))), Vec::new()).await;
    let packs = packs();
    packs.register(Spec { kind: Kind::Commands, format: 1, parse, check: None, built_in: &[("en", EN), ("ru", RU)] });
    let spoken = |packs: &Packs| -> Vec<(String, Status)> {
        packs.spoken().into_iter().map(|spoken| (spoken.code, spoken.status)).collect()
    };
    let built_in = vec![("ru".to_string(), Status::Checked), ("en".to_string(), Status::Checked)];
    assert_eq!(spoken(&packs), built_in, "ru and en first, before the server is asked");
    let folder = tempfile::tempdir().unwrap();
    refresh(&packs, folder.path(), &url, &server.public()).once().await;
    let expected = vec![
        ("ru".to_string(), Status::Checked),
        ("en".to_string(), Status::Draft),
        ("de".to_string(), Status::Draft),
        ("fr".to_string(), Status::Checked),
    ];
    assert_eq!(spoken(&packs), expected, "a draft while any kind of it is; Italian has no commands' pack");
    // The next start, without the server: the kept index names them again.
    let restarted = self::packs();
    restarted.register(Spec {
        kind: Kind::Commands,
        format: 1,
        parse,
        check: None,
        built_in: &[("ru", RU), ("en", EN)],
    });
    self::refresh(&restarted, folder.path(), "http://127.0.0.1:9/packs", &server.public()).take_kept();
    assert_eq!(spoken(&restarted), expected);
}

#[tokio::test]
async fn a_server_with_no_packs_yet_leaves_the_built_in_ones_serving() {
    let url = Server::serve(None, Vec::new()).await;
    let packs = packs();
    let folder = tempfile::tempdir().unwrap();
    let pass = refresh(&packs, folder.path(), &url, &Server::new().public()).once().await;
    assert!(pass.not_served);
    assert_eq!(words(&packs, "ru"), Some(vec!["да".to_string()]));
}

#[test]
fn the_language_of_a_phrase_is_the_matched_pack_s_the_heard_one_the_letters_then_the_household_s() {
    use crate::locale::of_phrase;
    assert_eq!(of_phrase(Some("de"), Some("en"), "lauter"), "de");
    assert_eq!(of_phrase(None, Some("de-DE"), "lauter"), "de");
    // The household's language is the process's; none set — Russian, where the letters decide between ru and en.
    if crate::locale::text::household_now().is_none() {
        assert_eq!(of_phrase(None, None, "Louder"), "en");
        assert_eq!(of_phrase(None, None, "Громче"), "ru");
        assert_eq!(of_phrase(None, None, "123"), "ru");
        assert_eq!(
            of_phrase(None, None, "Открой Clodie code"),
            "ru",
            "a Cyrillic word in a Russian home: the rest are names"
        );
        assert_eq!(of_phrase(None, None, "Открой Safari"), "ru");
        assert_eq!(of_phrase(None, Some("en"), "Открой Clodie code"), "en", "the recognizer's language comes first");
    }
}
