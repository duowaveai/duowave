use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;
use crate::storage::db::Db;

fn tool(course: &str, work: &str, n: u64) -> Event {
    Event::new(course, kinds::STEP_TOOL, system("duowave"), How::Seen)
        .work(work)
        .folder("f-1")
        .data(json!({ "tool": "read", "n": n }))
        .reference(format!("steps:{work}/1#{n}"))
}

#[test]
fn ids_are_courses() {
    let id = new_course();
    assert!(valid_course(&id), "{id}");
    assert_eq!(id.len(), 14);
    assert!(valid_course(NONE));
    for bad in ["", "c-", "c-XYZ", "c-0000000000000", "x-000000000000", "c-ABCDEF012345"] {
        assert!(!valid_course(bad), "{bad}");
    }
    assert_eq!(course_or_new(Some("c-0123456789ab")), "c-0123456789ab");
    assert_ne!(course_or_new(Some("none")), "none");
    assert!(valid_course(&course_or_new(None)));
    assert_eq!(Event::new("typo", kinds::PHRASE, HOUSEHOLD, How::Said).course, NONE);
}

#[test]
fn writes_wait_in_the_queue_until_a_flush_and_read_back_in_order() {
    let db = Db::memory();
    let course = new_course();
    db.course().write(Event::new(&course, kinds::PHRASE, person("p1"), How::Said).text("сделай виджет"));
    for n in 0..3 {
        db.course().write(tool(&course, "w-1", n));
    }
    db.course().write(Event::new(new_course(), kinds::PHRASE, person("p2"), How::Said).text("другое"));
    assert_eq!(db.course().waiting(), 5);
    let count: i64 = db.with(|c| c.query_row("SELECT COUNT(*) FROM course_events", [], |r| r.get(0))).unwrap();
    assert_eq!(count, 0, "nothing in the table before a flush");

    let events = read(&db, &Filter { course: Some(course.clone()), ..Filter::default() }).unwrap();
    assert_eq!(db.course().waiting(), 0);
    assert_eq!(events.len(), 4);
    assert_eq!(events[0].event.kind, kinds::PHRASE);
    assert_eq!(events[0].event.how, How::Said);
    assert_eq!(events[0].event.text.as_deref(), Some("сделай виджет"));
    assert_eq!(events[3].event.data, Some(json!({ "tool": "read", "n": 2 })));
    assert_eq!(events[3].event.reference.as_deref(), Some("steps:w-1/1#2"));
    assert!(events.windows(2).all(|pair| pair[0].id < pair[1].id));

    let steps = read(&db, &Filter { work: Some("w-1".into()), kinds: vec!["step.".into()], ..Filter::default() });
    assert_eq!(steps.unwrap().len(), 3);
    let page = read(&db, &Filter { after: Some(events[1].id), limit: 1, ..Filter::default() }).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, events[2].id);
    let last = read(&db, &Filter { course: Some(course), limit: 2, newest: true, ..Filter::default() }).unwrap();
    assert_eq!(last.iter().map(|s| s.id).collect::<Vec<_>>(), vec![events[2].id, events[3].id]);
    let folder = read(&db, &Filter { folder: Some("f-1".into()), ..Filter::default() }).unwrap();
    assert_eq!(folder.len(), 3);
}

#[test]
fn a_full_queue_drops_steps_first_and_says_so() {
    let log = CourseLog::with_capacity(3);
    let course = new_course();
    log.write(Event::new(&course, kinds::WORK_START, person("p1"), How::Said));
    log.write(tool(&course, "w-1", 1));
    log.write(tool(&course, "w-1", 2));
    log.write(Event::new(&course, kinds::WORK_END, system("duowave"), How::Told));
    let events = log.take();
    let kinds: Vec<&str> = events.iter().map(|event| event.kind.as_str()).collect();
    assert_eq!(kinds, vec![kinds::WORK_START, kinds::STEP_TOOL, kinds::WORK_END, kinds::LOG_DROPPED]);
    assert_eq!(events[1].data.as_ref().unwrap()["n"], json!(2), "the oldest step went");
    assert_eq!(events[3].data, Some(json!({ "count": 1 })));
    assert!(log.take().is_empty(), "the drop is said once");
}

#[test]
fn watchers_see_cleaned_events_before_they_are_stored() {
    struct Seen(Mutex<Vec<String>>);
    impl Watch for Seen {
        fn seen(&self, event: &Event) {
            self.0.lock().unwrap().push(event.text.clone().unwrap_or_default());
        }
    }
    let db = Db::memory();
    let seen = Arc::new(Seen(Mutex::new(Vec::new())));
    db.course().watch(seen.clone());
    db.course().write(
        Event::new(new_course(), kinds::STEP_TOOL, system("claude"), How::Seen)
            .text("cat key sk-abcdefghijklmnopqrstu"),
    );
    assert_eq!(seen.0.lock().unwrap().as_slice(), ["cat key [secret]"]);
}

#[test]
fn keeping_removes_old_and_too_many() {
    let db = Db::memory();
    let now = crate::utils::time::now_ms();
    let day = 24 * 3600 * 1000;
    db.course().write(tool("none", "w-old", 1).at(now - 40 * day));
    for n in 0..10 {
        db.course().write(tool("none", "w-new", n).at(now - day));
    }
    assert_eq!(keep(&db, Keep { days: 30, bytes: 0, rows: 0 }), 1);
    assert_eq!(keep(&db, Keep { days: 30, bytes: 0, rows: 4 }), 6);
    let left = read(&db, &Filter::default()).unwrap();
    assert_eq!(
        left.iter().map(|s| s.event.data.as_ref().unwrap()["n"].as_u64().unwrap()).collect::<Vec<_>>(),
        vec![6, 7, 8, 9]
    );
    let gone = keep(&db, Keep { days: 30, bytes: 300, rows: 0 });
    assert!(gone >= 1, "over the bytes the oldest go");
    let left = read(&db, &Filter::default()).unwrap();
    assert!(!left.is_empty() && left.last().unwrap().event.data.as_ref().unwrap()["n"] == json!(9));
}

#[test]
fn the_night_thins_old_plain_steps_of_works() {
    let db = Db::memory();
    let now = crate::utils::time::now_ms();
    let old = now - 8 * 24 * 3600 * 1000;
    let course = new_course();
    db.course().write(Event::new(&course, kinds::WORK_START, person("p1"), How::Said).work("w-1").at(old));
    db.course().write(tool(&course, "w-1", 1).at(old));
    db.course().write(
        Event::new(&course, kinds::STEP_TOOL, system("duowave"), How::Seen)
            .work("w-1")
            .data(json!({"ok": false}))
            .at(old),
    );
    db.course().write(Event::new(&course, kinds::STEP_DENIED, system("duowave"), How::Seen).work("w-1").at(old));
    db.course().write(Event::new(&course, kinds::STEP_SAYS, system("duowave"), How::Told).work("w-1").at(old));
    db.course().write(tool(&course, "w-1", 2));
    db.course().write(Event::new(&course, kinds::WORK_END, system("duowave"), How::Told).work("w-1").at(old));
    assert_eq!(thin(&db), 2, "the old plain tool step and the old line");
    let kinds: Vec<String> = read(&db, &Filter::default()).unwrap().into_iter().map(|s| s.event.kind).collect();
    assert_eq!(kinds, vec!["work.start", "step.tool", "step.denied", "step.tool", "work.end"]);
}

#[test]
fn the_database_writes_its_queue_when_it_closes() {
    let dir = tempfile::tempdir().unwrap();
    let course = new_course();
    {
        let db = Db::open(Some(dir.path())).unwrap();
        db.course().write(Event::new(&course, kinds::PHRASE, person("p1"), How::Said));
    }
    let db = Db::open(Some(dir.path())).unwrap();
    assert_eq!(read(&db, &Filter { course: Some(course), ..Filter::default() }).unwrap().len(), 1);
}

#[test]
fn rows_point_back_at_their_course() {
    let db = Db::memory();
    db.with(|c| {
        c.execute(
            "INSERT INTO works (id, kind, executor, title, state, origin, device, started_at, updated_at, course)
             VALUES ('w-1', 'folder', 'duowave', 't', 'done', 'panel', 'panel', 0, 0, 'c-0123456789ab')",
            [],
        )
    })
    .unwrap();
    assert_eq!(course_of(&db, Owner::Work, "w-1").as_deref(), Some("c-0123456789ab"));
    assert_eq!(course_of(&db, Owner::Work, "w-2"), None);
    assert_eq!(course_of(&db, Owner::Request, "r-1"), None);
}

#[tokio::test(start_paused = true)]
async fn the_flusher_writes_every_second_and_stops_with_the_database() {
    let db = Arc::new(Db::memory());
    let flusher = spawn_flusher(&db);
    db.course().write(Event::new(new_course(), kinds::PHRASE, person("p1"), How::Said));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    for _ in 0..50 {
        if db.course().waiting() == 0 {
            break;
        }
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(db.course().waiting(), 0);
    drop(db);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(flusher.is_finished());
}

#[test]
fn doors_remember_the_course_of_their_last_beginning() {
    let log = CourseLog::default();
    assert_eq!(log.door("station-1"), None);
    log.open("station-1", "c-0123456789ab");
    log.open("", "c-0123456789ab");
    log.open("panel", "none");
    assert_eq!(log.door("station-1").as_deref(), Some("c-0123456789ab"));
    assert_eq!(log.now_of("station-1").as_deref(), Some("c-0123456789ab"));
    assert_eq!(log.door("panel"), None);
    log.open("station-1", "c-ba9876543210");
    assert_eq!(log.door("station-1").as_deref(), Some("c-ba9876543210"));
}

#[tokio::test]
async fn a_scope_sets_the_course_of_its_task() {
    assert_eq!(current(), None);
    let log = CourseLog::default();
    log.open("station-1", "c-0123456789ab");
    let inside = scope("c-111111111111".into(), async { (current(), log.now_of("station-1")) }).await;
    assert_eq!(inside, (Some("c-111111111111".into()), Some("c-111111111111".into())));
    assert_eq!(current(), None);
}

#[test]
fn a_work_is_found_by_its_target() {
    let db = Db::memory();
    db.with(|c| {
        c.execute_batch(
            "INSERT INTO works (id, kind, executor, target, title, state, origin, device, started_at, updated_at, course)
             VALUES ('1', 'folder', 'folder', 'w0000aaaa', 't', 'done', 'panel', 'panel', 1, 1, 'c-0123456789ab'),
                    ('2', 'folder', 'folder', 'w0000aaaa', 't', 'working', 'panel', 'panel', 2, 2, NULL);",
        )
    })
    .unwrap();
    assert_eq!(work_of_target(&db, "w0000aaaa"), Some(("2".into(), None)));
    assert_eq!(work_of_target(&db, "w0000bbbb"), None);
}
