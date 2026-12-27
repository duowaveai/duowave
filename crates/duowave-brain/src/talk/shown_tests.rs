//! What an answer shows: on its line, in the results, and what the hub adds itself.

use std::sync::Arc;

use super::*;
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;
use crate::storage::Db;
use crate::talk::given::{Limits, Whose};

struct Bench {
    dir: tempfile::TempDir,
    chat: Arc<Chat>,
    results: Arc<Results>,
    given: Arc<Given>,
}

fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let talk = crate::talk::TalkLayer::new(Some(db.clone()), events.clone());
    let chat = Chat::new(db.clone(), events.clone(), talk.clone(), None);
    let results = Results::new(db.clone(), events, crate::files::History::new(db, Some(dir.path().into())));
    talk.set_results(results.clone());
    let given = Arc::new(Given::new(dir.path().join("given"), Limits::COMPUTER));
    chat.set_given(given.clone());
    Bench { dir, chat, results, given }
}

impl Bench {
    fn piece(&self, owner: &str, text: &str) -> Piece {
        let whose = Whose { owner: owner.into(), thread: None, from: Some("Почта".into()) };
        self.given.hold(text.as_bytes(), Some("заметка.txt"), &whose).unwrap()
    }
}

fn person(id: &str, name: &str) -> Principal {
    user_principal(id, name, Role::Member, None)
}

fn origin(who: &str) -> Origin {
    let mut origin = Origin::computer(crate::talk::Activator::Button);
    origin.who = Some(who.into());
    origin
}

#[test]
fn what_is_shown_is_a_result_of_the_chat_and_the_same_thing_is_one() {
    let bench = bench();
    let thread = bench.chat.household().unwrap();
    let piece = bench.piece(HOUSEHOLD, "привет");
    let thing = Thing::Piece { id: piece.id.clone(), title: Some("Письмо".into()) };
    let first = bench.chat.kept_shown(&thread, None, std::slice::from_ref(&thing));
    let id = first[0]["id"].as_str().unwrap().to_string();
    let kept = bench.results.get(&id).unwrap();
    assert!(kept.shown && kept.work.is_none() && kept.seen_by("p1"));
    assert_eq!((kept.title.as_str(), kept.of.from.as_deref()), ("Письмо", Some("Почта")));
    let version = bench.results.version(&id, 1).unwrap();
    assert_eq!(std::fs::read_to_string(bench.results.file_of(&kept, &version).unwrap()).unwrap(), "привет");
    assert_eq!(bench.chat.kept_shown(&thread, None, &[thing]), first, "shown again, it is the same row");
    // Moved to «Основное», it is spared by the limit; what is only shown goes, the oldest first.
    bench.results.keep_shown(&id, HOUSEHOLD).unwrap();
    for text in ["один", "два"] {
        let piece = bench.piece(HOUSEHOLD, text);
        bench.chat.kept_shown(&thread, None, &[Thing::Piece { id: piece.id, title: None }]);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert_eq!(bench.results.would_go(1), "один".len() as u64);
    assert_eq!(bench.results.keep_within(1), 1);
    assert!(bench.results.get(&id).is_some());
    assert_eq!(bench.results.shown_bytes(), "два".len() as u64);
    drop(bench.dir);
}

#[test]
fn a_note_is_taken_by_its_request_once_and_only_by_its_person() {
    let bench = bench();
    let (one, two) = (bench.piece("p1", "а"), bench.piece("p1", "б"));
    let thing = |piece: &Piece| Thing::Piece { id: piece.id.clone(), title: None };
    bench.chat.note_shown(&origin("Аня"), vec![thing(&one), thing(&one), thing(&two)]);
    let now = now_ms();
    let took = |who: &str| bench.chat.took_shows("r1", (COMPUTER, None), Some(who), now - 50, now + 50);
    assert!(took("Борис").things.is_empty());
    assert_eq!(took("Аня").things, vec![thing(&one), thing(&two)]);
    assert!(took("Аня").things.is_empty());
    // A button gives way to a thing shown after all.
    bench.chat.note_unshown("r2", &one);
    bench.chat.note_forgotten("r2", &two);
    let took = bench.chat.took_shows("r2", (COMPUTER, None), None, now, now);
    assert_eq!((took.things.len(), took.unshown), (1, None));
    // A program turned off that the answer told of goes on its line, once.
    bench.chat.note_off(&origin("Аня"), "codex");
    let now = now_ms();
    let took = |who: &str| bench.chat.took_shows("r3", (COMPUTER, None), Some(who), now - 50, now + 50).off;
    assert_eq!((took("Борис"), took("Аня"), took("Аня")), (None, Some("codex".to_string()), None));
    assert_eq!(with_off(None, Some("codex".into())), Some(json!({ "off": "codex" })));
    assert_eq!(with_off(None, None), None);
}

#[test]
fn a_person_shows_only_what_is_theirs() {
    let bench = bench();
    let (anya, boris) = (person("p1", "Аня"), person("p2", "Борис"));
    let piece = bench.piece("p1", "тайна");
    assert!(bench.chat.thing_of(&anya, &piece.id, None).is_some());
    assert!(bench.chat.thing_of(&boris, &piece.id, None).is_none());
    let thread = bench.chat.main_of(&anya).unwrap();
    let kept = bench.chat.kept_shown(&thread, None, &[Thing::Piece { id: piece.id, title: None }]);
    let name = format!("results:{}", kept[0]["id"].as_str().unwrap());
    assert!(bench.chat.thing_of(&anya, &name, None).is_some());
    assert!(bench.chat.thing_of(&boris, &name, None).is_none());
    assert!(bench.chat.thing_of(&anya, "results:r-000000000000", None).is_none());
}
