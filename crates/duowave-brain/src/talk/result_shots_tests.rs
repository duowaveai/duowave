//! The small pictures the app takes (result_shots.rs): what is asked for, who may open it, what is kept.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::params;

use super::result_shots::{looks_at, Word};
use super::results::{Kept, Results, PAGE};
use super::works::made;
use crate::core::events::EventBus;
use crate::core::identity::can;
use crate::core::identity::permissions::PLUGINS_MANAGE;
use crate::files::History;
use crate::storage::Db;
use crate::utils::preview::Taken;

const SOON: Duration = Duration::from_millis(20);

struct Bench {
    dir: tempfile::TempDir,
    db: Arc<Db>,
    results: Arc<Results>,
}

fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::memory());
    let results = Results::new(db.clone(), EventBus::new(), History::new(db.clone(), Some(dir.path().into())));
    Bench { dir, db, results }
}

impl Bench {
    /// A result made long ago, the later ones with a bigger `at`.
    fn holds(&self, id: &str, kind: &str, of: &str, at: i64) -> Kept {
        let of = serde_json::json!({ "id": of }).to_string();
        self.db
            .with(|c| {
                c.execute(
                    "INSERT INTO talk_results (id, kind, title, owner, ref, version, seen, created_at, updated_at)
                     VALUES (?1, ?2, ?1, 'p1', ?3, 1, '[]', ?4, ?4)",
                    params![id, kind, of, at],
                )?;
                c.execute(
                    "INSERT INTO talk_result_versions (result, version, at, bytes) VALUES (?1, 1, ?2, 0)",
                    params![id, at],
                )
            })
            .unwrap();
        self.results.shots.wake();
        self.results.get(id).unwrap()
    }

    fn picture(&self, id: &str) -> PathBuf {
        self.dir.path().join("results").join(id).join("small-1.jpg")
    }
}

fn id(last: u32) -> String {
    format!("r-{last:012x}")
}

/// A window with something in it.
fn window() -> Taken {
    let rgba = (0..780 * 1040).flat_map(|at| if at < 780 * 60 { [0, 0, 0, 255] } else { [255; 4] }).collect();
    Taken::Pixels { width: 780, height: 1040, rgba }
}

#[test]
fn only_what_a_browser_alone_can_draw_is_taken_the_newest_first() {
    let bench = bench();
    bench.holds(&id(1), made::CARD, "card", 9);
    bench.holds(&id(2), made::DRAFT, "p-1", 8);
    bench.holds(&id(3), made::FILE, "files/work/1/photo.png", 7);
    bench.holds(&id(4), made::FILE, "files/work/1/plan.md", 6);
    bench.holds(&id(5), made::WIDGET, "p-2", 5);
    bench.holds(&id(6), made::FILE, "files/work/1/map.svg", 4);
    let mut taken = Vec::new();
    while let Some(ticket) = bench.results.next_shot(SOON) {
        let (kept, _, _) = bench.results.shot_opened(&ticket).unwrap();
        bench.results.shot_taken(&ticket, window(), 520).unwrap();
        taken.push(kept.id);
    }
    assert_eq!(taken, [id(5), id(6)]);
    assert!(bench.results.shot(&id(5), 1).is_some() && bench.results.shot(&id(1), 1).is_none());
}

#[test]
fn a_ticket_opens_once_and_its_key_opens_one_thing_while_it_is_taken() {
    let bench = bench();
    bench.holds(&id(1), made::WIDGET, "p-0123456789ab", 5);
    let ticket = bench.results.next_shot(SOON).unwrap();
    assert!(bench.results.shot_opened("another").is_none());
    let (_, _, key) = bench.results.shot_opened(&ticket).unwrap();
    assert!(bench.results.shot_opened(&ticket).is_none(), "once");
    assert!(bench.results.shot_of(&ticket).is_none(), "the ticket is no key");
    let bearer = format!("Bearer {key}");
    let who = bench.results.shot_principal(Some(&bearer)).unwrap();
    assert_eq!(who.grants, [looks_at("p-0123456789ab")]);
    assert!(who.role.is_none() && !can(Some(&who), PLUGINS_MANAGE));
    assert!(bench.results.shot_principal(Some("Bearer shot-0")).is_none());
    bench.results.shot_taken(&ticket, window(), 520).unwrap();
    assert!(bench.results.shot_of(&key).is_none() && bench.results.shot_principal(Some(&bearer)).is_none());
}

#[test]
fn a_page_has_no_right_of_the_workshop() {
    let bench = bench();
    bench.holds(&id(1), PAGE, "files/work/1/a.html", 5);
    let ticket = bench.results.next_shot(SOON).unwrap();
    let (_, _, key) = bench.results.shot_opened(&ticket).unwrap();
    assert!(bench.results.shot_principal(Some(&format!("Bearer {key}"))).unwrap().grants.is_empty());
}

#[test]
fn the_word_of_the_page_is_waited_for() {
    let bench = bench();
    bench.holds(&id(1), PAGE, "files/work/1/a.html", 5);
    let ticket = bench.results.next_shot(SOON).unwrap();
    assert_eq!(bench.results.shot_word(&ticket, SOON), Word::Failed, "it said nothing");
    let (_, _, key) = bench.results.shot_opened(&ticket).unwrap();
    assert!(!bench.results.shot_said("shot-0", Word::Nothing));
    let results = bench.results.clone();
    let page = std::thread::spawn(move || results.shot_said(&key, Word::Drawn(300)));
    assert_eq!(bench.results.shot_word(&ticket, Duration::from_secs(5)), Word::Drawn(300));
    assert!(page.join().unwrap());
}

/// Nothing to look at is remembered; what did not come out, an empty window among it, is tried three times.
#[test]
fn what_cannot_be_taken_does_not_go_round_for_ever() {
    let bench = bench();
    bench.holds(&id(1), made::GAME, "p-1", 5);
    let ticket = bench.results.next_shot(SOON).unwrap();
    bench.results.shot_nothing(&ticket);
    assert!(bench.picture(&id(1)).is_file() && bench.results.shot(&id(1), 1).is_none());
    assert!(bench.results.next_shot(SOON).is_none());

    bench.holds(&id(2), PAGE, "files/work/1/a.html", 6);
    let empty = || Taken::Pixels { width: 78, height: 104, rgba: vec![255; 78 * 104 * 4] };
    for _ in 0..3 {
        let ticket = bench.results.next_shot(SOON).unwrap();
        assert!(bench.results.shot_taken(&ticket, empty(), 520).is_err());
    }
    assert!(bench.results.next_shot(SOON).is_none() && !bench.picture(&id(2)).exists());
    // The version holds something else now: it is looked at again.
    bench.results.drop_shot(&id(2), 1);
    bench.results.shots.wake();
    assert!(bench.results.next_shot(SOON).is_some());
}

/// A station keeps no copies, and no pictures either.
/// The agent wrote the page again while its picture was being taken.
#[test]
fn a_picture_of_what_was_is_not_kept() {
    let bench = bench();
    bench.holds(&id(1), PAGE, "files/work/1/a.html", 5);
    let ticket = bench.results.next_shot(SOON).unwrap();
    bench.results.drop_shot(&id(1), 1);
    assert_eq!(bench.results.shot_word(&ticket, SOON), Word::Failed);
    assert!(bench.results.shot_taken(&ticket, window(), 520).is_err() && !bench.picture(&id(1)).exists());
    bench.results.shots.wake();
    let ticket = bench.results.next_shot(SOON).unwrap();
    bench.results.shot_taken(&ticket, window(), 520).unwrap();
    assert!(bench.picture(&id(1)).exists());
}

#[test]
fn a_station_takes_none() {
    let db = Arc::new(Db::memory());
    let results = Results::new(db.clone(), EventBus::new(), History::new(db.clone(), None));
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench { dir, db, results };
    bench.holds(&id(1), PAGE, "files/work/1/a.html", 5);
    assert!(bench.results.next_shot(SOON).is_none());
}
