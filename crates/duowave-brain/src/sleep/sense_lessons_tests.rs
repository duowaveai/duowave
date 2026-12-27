//! «Чутьё учится»'s tests (stage 7 of docs/plans/agent-first-decisions.md): the record read into decisions and what
//! came after them, the examples, the threshold moves within their bounds and steps and only with enough evidence, a
//! night's mark, a rolled back night read again, and what is in use read at each question.

use std::sync::Arc;

use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;

const HOUR: u64 = 3_600_000;

fn admin() -> Principal {
    user_principal("p1", "Админ", Role::Admin, None)
}

fn sense(at: u64, device: &str, text: &str, by: &str, pick: Option<&str>, top: Option<&str>, p: f32) -> Event {
    Event::new(course::NONE, kinds::SENSE, course::DUOWAVE, How::Guessed)
        .text(text)
        .data(json!({ "question": "agent", "pick": pick, "p": p, "by": by, "ms": 900, "lang": "ru", "device": device, "top": top }))
        .at(at)
}

fn pick(at: u64, device: &str, text: &str, by: &str, to: &str, work: Option<&str>) -> Event {
    let mut data = json!({ "by": by, "to": to, "device": device });
    if let Some(work) = work {
        data["work"] = json!(work);
    }
    let event = Event::new(course::NONE, kinds::PICK, course::person("p1"), How::Guessed).text(text).data(data).at(at);
    match work {
        Some(work) => event.work(work),
        None => event,
    }
}

fn cancelled(at: u64, work: &str) -> Event {
    Event::new(course::NONE, kinds::ROUTE, course::DUOWAVE, How::Said)
        .work(work)
        .data(json!({ "why": "cancelled", "kind": "agent" }))
        .at(at)
}

fn stopped(at: u64, work: &str) -> Event {
    Event::new(course::NONE, kinds::WORK_STATE, course::system("agent-k1"), How::Seen)
        .work(work)
        .data(json!({ "to": "stopped", "change": "stopped" }))
        .at(at)
}

fn moved(at: u64, device: &str, text: &str, to: &str) -> Event {
    Event::new(course::NONE, kinds::PICK_MOVED, course::person("p1"), How::Said)
        .text(text)
        .data(json!({ "device": device, "from": "new", "to": to, "was": "sense", "by": "face", "said": "нет, это к списку" }))
        .at(at)
}

fn phrase(at: u64, device: &str, text: &str, activator: &str) -> Event {
    Event::new(course::NONE, kinds::PHRASE, course::person("p1"), How::Said)
        .text(text)
        .data(json!({ "device": device, "kind": "talk", "via": "voice", "activator": activator }))
        .at(at)
}

fn dropped(at: u64, device: &str, text: &str, why: &str) -> Event {
    Event::new(course::NONE, kinds::WINDOW_DROPPED, course::person("p1"), How::Guessed)
        .text(text)
        .data(json!({ "device": device, "why": why, "after": "ready" }))
        .at(at)
}

fn stored(events: Vec<Event>) -> Vec<Stored> {
    events.into_iter().enumerate().map(|(at, event)| Stored { id: at as i64 + 1, event }).collect()
}

fn decision(by: &str, pick: Option<&str>, lean: &str, p: f32, handed: bool, after: After) -> Decision {
    Decision {
        id: 1,
        at: 0,
        text: "задача".into(),
        device: "computer".into(),
        lang: "ru".into(),
        by: by.into(),
        pick: pick.map(str::to_string),
        lean: Some(lean.into()),
        p,
        handed,
        after,
    }
}

fn code(key: &str) -> f32 {
    code_of(key).expect("a known key").0
}

/// What came after each answer: a work begun and cancelled or stopped within a minute, words moved, a «self» the face
/// gave away or the person asked an agent for — and the same after a minute, or after the device's next answer, is
/// nothing.
#[test]
fn the_record_says_what_came_after_each_answer() {
    let t = 10 * HOUR;
    let events = stored(vec![
        // Handed and cancelled within a minute.
        sense(t, "computer", "найди билеты в Казань", "model", Some("agent"), None, 0.9),
        pick(t + 1_000, "computer", "найди билеты в Казань", "sense", "new", Some("w1")),
        cancelled(t + 20_000, "w1"),
        // Handed and stopped two minutes later: fine.
        sense(t + 300_000, "computer", "сделай презентацию", "model", Some("agent"), None, 0.9),
        pick(t + 301_000, "computer", "сделай презентацию", "sense", "new", Some("w2")),
        stopped(t + 421_000, "w2"),
        // Handed, and its words moved to a work.
        sense(t + 600_000, "kitchen", "и молоко", "small", Some("agent"), None, 0.95),
        pick(t + 601_000, "kitchen", "и молоко", "sense", "new", Some("w3")),
        moved(t + 610_000, "kitchen", "и молоко", "w0"),
        // Left to the face, which gave it away itself.
        sense(t + 900_000, "computer", "собери отзывы о пылесосах", "model", None, Some("agent"), 0.45),
        pick(t + 905_000, "computer", "собери отзывы о пылесосах", "face", "new", Some("w4")),
        // Left to the face; the person named the agent next.
        sense(t + 1_200_000, "kitchen", "сравни тарифы", "model", Some("agent"), None, 0.8),
        pick(t + 1_230_000, "kitchen", "агент, сравни тарифы", "rules", "new", Some("w5")),
        // Left to the face; another answer came on the device before the face gave a task away: that one's.
        sense(t + 1_500_000, "computer", "привет", "model", Some("self"), None, 0.95),
        sense(t + 1_510_000, "computer", "найди рецепт плова", "model", Some("self"), None, 0.7),
        pick(t + 1_515_000, "computer", "найди рецепт плова", "face", "new", Some("w6")),
        // Handed, moved to a work, and the new task stopped: where the words belonged wins.
        sense(t + 1_520_000, "kitchen", "и сыр", "model", Some("agent"), None, 0.9),
        pick(t + 1_521_000, "kitchen", "и сыр", "sense", "new", Some("w7")),
        moved(t + 1_530_000, "kitchen", "и сыр", "w0"),
        cancelled(t + 1_531_000, "w7"),
        // Left to the face, which gave it away and the person stopped it at once: «self» was right.
        sense(t + 1_560_000, "kitchen", "расскажи сказку", "model", Some("self"), None, 0.9),
        pick(t + 1_565_000, "kitchen", "расскажи сказку", "face", "new", Some("w8")),
        stopped(t + 1_575_000, "w8"),
        // The background's answer (no device) and the words' are not «Чутьё»'s guesses on a phrase.
        Event::new(course::NONE, kinds::SENSE, course::DUOWAVE, How::Guessed)
            .text("письмо")
            .data(json!({ "question": "agent", "pick": "agent", "p": 0.9, "by": "model" }))
            .at(t + 1_600_000),
        sense(t + 1_700_000, "computer", "агент, разбери почту", "words", Some("agent"), None, 1.0),
    ]);
    let record = judge(&events);
    let after: Vec<(&str, After, bool)> =
        record.decisions.iter().map(|decision| (decision.text.as_str(), decision.after, decision.handed)).collect();
    assert_eq!(
        after,
        vec![
            ("найди билеты в Казань", After::Undone, true),
            ("сделай презентацию", After::Fine, true),
            ("и молоко", After::Moved { to_new: false }, true),
            ("собери отзывы о пылесосах", After::GaveAway, false),
            ("сравни тарифы", After::AskedAgent, false),
            ("привет", After::Fine, false),
            ("найди рецепт плова", After::GaveAway, false),
            ("и сыр", After::Moved { to_new: false }, true),
            ("расскажи сказку", After::Fine, false),
        ]
    );
    assert_eq!(record.decisions[3].lean.as_deref(), Some("agent"), "no pick stood: the top option");
    let shown: Vec<(Part, &str, &str)> =
        examples_of(&record).iter().map(|shown| (shown.part, shown.right, shown.why)).collect();
    assert_eq!(
        shown,
        vec![
            (Part::Sense, "self", "undone"),
            (Part::Sense, "work", "moved"),
            (Part::Sense, "new", "gave_away"),
            (Part::Sense, "new", "asked_agent"),
            (Part::Sense, "new", "gave_away"),
            (Part::Sense, "work", "moved"),
        ]
    );
}

/// A work handed to another agent ends stopped, often within a minute of «Чутьё»'s pick: the task goes on there, so
/// the stop is no correction of the pick (the hand check of 11.12, N42). The same stop with no handoff still is.
#[test]
fn a_work_stopped_by_a_handoff_corrects_nothing() {
    let t = 10 * HOUR;
    let handoff = |at: u64, work: &str, to: &str| {
        Event::new(course::NONE, kinds::HANDOFF, course::HOUSEHOLD, How::Seen)
            .work(work)
            .text("Передана Простой агент.")
            .data(json!({ "to_work": to, "to_system": "agent-k2", "way": "brief" }))
            .at(at)
    };
    let ended = |at: u64, work: &str| {
        Event::new(course::NONE, kinds::WORK_END, course::system("agent-k1"), How::Told)
            .work(work)
            .text("Остановлено.")
            .data(json!({ "outcome": "stopped" }))
            .at(at)
    };
    let events = stored(vec![
        sense(t, "computer", "составь план уборки", "model", Some("agent"), None, 0.9),
        pick(t + 1_000, "computer", "составь план уборки", "sense", "new", Some("w1")),
        handoff(t + 30_000, "w1", "w2"),
        ended(t + 30_001, "w1"),
        sense(t + 300_000, "computer", "составь список дел", "model", Some("agent"), None, 0.9),
        pick(t + 301_000, "computer", "составь список дел", "sense", "new", Some("w3")),
        ended(t + 330_000, "w3"),
    ]);
    let record = judge(&events);
    let after: Vec<(&str, After)> =
        record.decisions.iter().map(|decision| (decision.text.as_str(), decision.after)).collect();
    assert_eq!(after, vec![("составь план уборки", After::Fine), ("составь список дел", After::Undone)]);
    assert!(KINDS.contains(&kinds::HANDOFF), "the night reads the handoffs it judges by");
}

/// A phrase the window dropped as noise and the person said again soon with the wake word, the button or in text: it
/// was said to the home. Said again as a window's answer, later, in other words, or dropped for no reader: no example.
#[test]
fn a_dropped_phrase_said_again_is_a_window_example() {
    let t = 10 * HOUR;
    let events = stored(vec![
        dropped(t, "kitchen", "добавь ещё хлеб в список", "noise"),
        phrase(t + 8_000, "kitchen", "Алиса, добавь ещё хлеб в список", "word"),
        dropped(t + 100_000, "kitchen", "а что с погодой завтра", "noise"),
        phrase(t + 105_000, "kitchen", "а что с погодой завтра", "answer"),
        dropped(t + 200_000, "computer", "напомни про встречу", "noise"),
        phrase(t + 290_000, "computer", "напомни про встречу", "button"),
        dropped(t + 400_000, "computer", "включи свет в зале", "no_reader"),
        phrase(t + 402_000, "computer", "включи свет в зале", "text"),
        dropped(t + 500_000, "computer", "сколько стоит доставка", "noise"),
        phrase(t + 503_000, "kitchen", "сколько стоит доставка", "word"),
    ]);
    let record = judge(&events);
    let again: Vec<bool> = record.drops.iter().map(|drop| drop.again).collect();
    assert_eq!(again, vec![true, false, false, true, false]);
    let shown = examples_of(&record);
    assert_eq!(shown.len(), 1, "a drop for no reader is no reader's mistake");
    assert_eq!(
        (shown[0].part, shown[0].said.as_str(), shown[0].right),
        (Part::Window, "добавь ещё хлеб в список", "take")
    );
}

/// The rule: wrong picks above a threshold raise it, corrected «self» answers just under it lower it, a step of 0.01
/// for each correction more, at most 0.05 a night, only from 20 relevant decisions and a lead of 2.
#[test]
fn wrong_picks_raise_and_corrected_selfs_lower_with_enough_evidence() {
    let lessons = Lessons::default();
    let bar = |key: &str| lessons.value(key);
    // 19 decisions, 3 of them handed over and undone: not enough yet.
    let mut decisions: Vec<Decision> =
        (0..16).map(|_| decision("model", Some("agent"), "agent", 0.9, true, After::Fine)).collect();
    decisions.extend((0..3).map(|_| decision("model", Some("agent"), "agent", 0.9, true, After::Undone)));
    let mut counts = BTreeMap::new();
    count(&decisions, &bar, &mut counts);
    assert_eq!(counts[AGENT], Count { decisions: 19, wrong: 3, missed: 0 });
    assert!(moves(&mut counts, &lessons, "n1").is_empty(), "19 decisions are not enough");
    assert_eq!(counts[AGENT].decisions, 19, "they wait for more");
    // The 20th: up by 0.03, for `agent` and for the seat whose `agent` stood; both start counting again.
    count(&[decision("model", Some("agent"), "agent", 0.9, true, After::Fine)], &bar, &mut counts);
    let found = moves(&mut counts, &lessons, "n1");
    let made: Vec<(&str, f64, f64)> = found.iter().map(|one| (one.key.as_str(), two(one.from), two(one.to))).collect();
    assert_eq!(made, vec![(AGENT, two(0.85), two(0.88)), ("seat:ru", two(0.5), two(0.53))]);
    assert!(found.iter().all(|one| one.state == State::Proposed && one.night == "n1" && one.wrong == 3));
    assert_eq!((counts[AGENT], counts["seat:ru"]), (Count::default(), Count::default()));

    // Corrected «self» answers just under the bar lower it; an answer far under it is not relevant.
    let mut counts = BTreeMap::new();
    let mut decisions: Vec<Decision> =
        (0..4).map(|_| decision("model", Some("agent"), "agent", 0.8, false, After::GaveAway)).collect();
    decisions.extend((0..16).map(|_| decision("model", Some("agent"), "agent", 0.8, false, After::Fine)));
    decisions.push(decision("model", None, "agent", 0.3, false, After::AskedAgent));
    count(&decisions, &bar, &mut counts);
    assert_eq!(counts[AGENT], Count { decisions: 20, wrong: 0, missed: 4 });
    let found = moves(&mut counts, &lessons, "n2");
    assert_eq!((found[0].key.as_str(), two(found[0].to), two(found[0].step)), (AGENT, two(0.81), two(-0.04)));

    // At most 0.05 a night; a lead of one moves nothing.
    let mut counts = BTreeMap::from([(AGENT.to_string(), Count { decisions: 40, wrong: 12, missed: 0 })]);
    assert_eq!(two(moves(&mut counts, &lessons, "n3")[0].to), two(0.90));
    let mut counts = BTreeMap::from([(AGENT.to_string(), Count { decisions: 40, wrong: 3, missed: 2 })]);
    assert!(moves(&mut counts, &lessons, "n3").is_empty());
    assert_eq!(counts[AGENT].decisions, 40, "no move: it goes on counting");

    // The seat's «self» that stood and was corrected is its wrong pick; its unsure `agent` just under, corrected, a
    // missed one.
    let mut counts = BTreeMap::new();
    count(&[decision("model", Some("self"), "self", 0.7, false, After::GaveAway)], &bar, &mut counts);
    count(&[decision("small", None, "agent", 0.75, false, After::AskedAgent)], &bar, &mut counts);
    assert_eq!(counts["seat:ru"], Count { decisions: 1, wrong: 1, missed: 0 });
    assert_eq!(counts["small:ru"], Count { decisions: 1, wrong: 0, missed: 1 });
}

/// Never past the bounds set in code: a threshold at its bound moves no further, and starts counting again; a move
/// that waits for a person holds its key.
#[test]
fn the_bounds_and_a_waiting_move_hold() {
    let applied = |key: &str, step: f32, state: State| Move {
        id: format!("t-{step}"),
        key: key.into(),
        step,
        from: 0.0,
        to: 0.0,
        wrong: 0,
        missed: 0,
        decisions: 20,
        night: "n0".into(),
        state,
    };
    let lessons = Lessons {
        examples: Vec::new(),
        moves: vec![
            applied(AGENT, 0.05, State::Applied),
            applied(AGENT, 0.04, State::Applied),
            applied("seat:ru", -0.05, State::Applied),
            applied("seat:ru", -0.05, State::Applied),
            applied("seat:ru", -0.05, State::Applied),
        ],
        ..Lessons::default()
    };
    assert_eq!(two(lessons.tuned(AGENT).unwrap()), two(0.94));
    assert_eq!(two(lessons.tuned("seat:ru").unwrap()), two(0.4), "0.5 less 0.15, kept at 0.4");
    assert_eq!(lessons.tuned("small:ru"), None, "nothing applied: the code's");
    let mut counts = BTreeMap::from([
        (AGENT.to_string(), Count { decisions: 20, wrong: 9, missed: 0 }),
        ("seat:ru".to_string(), Count { decisions: 20, wrong: 0, missed: 9 }),
    ]);
    let found = moves(&mut counts, &lessons, "n1");
    assert_eq!(found.len(), 1, "the seat is at its bound: {found:?}");
    assert_eq!((two(found[0].from), two(found[0].to), two(found[0].step)), (two(0.94), two(0.95), two(0.01)));
    assert_eq!(counts["seat:ru"], Count::default(), "at a bound it starts counting again");
    let waiting = Lessons { moves: vec![applied("small:ru", 0.02, State::Proposed)], ..Lessons::default() };
    let mut counts = BTreeMap::from([("small:ru".to_string(), Count { decisions: 30, wrong: 5, missed: 0 })]);
    assert!(moves(&mut counts, &waiting, "n2").is_empty());
    assert_eq!(counts["small:ru"].decisions, 30);
    assert_eq!((code(AGENT), code("small:ru"), code("seat:ru"), code("seat:en")), (0.85, 0.8, 0.5, 0.6));
}

struct Bench {
    settings: Arc<SettingsService>,
    part: SenseLessons,
    db: Arc<Db>,
}

fn bench() -> Bench {
    let db = Arc::new(Db::memory());
    let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
    let part = SenseLessons::new(settings.clone(), db.clone());
    settings.set(&SENSE_LESSONS, &true, None).unwrap();
    Bench { settings, part, db }
}

fn night(id: &str) -> Night {
    Night { run_id: id.into(), zone: chrono_tz::Tz::UTC, cancel: CancellationToken::new() }
}

impl Bench {
    fn write(&self, events: Vec<Event>) {
        for event in events {
            self.db.course().write(event);
        }
        course::flush(&self.db);
    }

    fn found(&self) -> Lessons {
        found(&self.settings)
    }

    /// The night's findings' states in «За ночь».
    fn states(&self, night: &str) -> Vec<String> {
        let details = self.part.details(night);
        let items = details["items"].as_array().cloned().unwrap_or_default();
        items.iter().map(|item| item["state"].as_str().unwrap_or_default().to_string()).collect()
    }

    fn reviews(&self) -> Vec<String> {
        let filter = Filter { kinds: vec![kinds::SENSE_LESSON_REVIEW.to_string()], ..Filter::default() };
        course::read(&self.db, &filter)
            .unwrap()
            .iter()
            .map(|stored| stored.event.field("review").unwrap_or_default().to_string())
            .collect()
    }

    /// An hour ago: a task undone, a «self» given away, a window's drop said again, a plain answer.
    fn a_day(&self) {
        let t = now_ms() - HOUR;
        self.write(vec![
            sense(t, "computer", "найди билеты в Казань", "model", Some("agent"), None, 0.9),
            pick(t + 1_000, "computer", "найди билеты в Казань", "sense", "new", Some("w1")),
            cancelled(t + 20_000, "w1"),
            sense(t + 60_000, "computer", "собери отзывы о пылесосах", "model", Some("self"), None, 0.7),
            pick(t + 65_000, "computer", "собери отзывы о пылесосах", "face", "new", Some("w2")),
            dropped(t + 120_000, "kitchen", "добавь ещё хлеб в список", "noise"),
            phrase(t + 128_000, "kitchen", "Алиса, добавь ещё хлеб в список", "word"),
            sense(t + 180_000, "computer", "который час", "model", Some("self"), None, 0.95),
        ]);
    }
}

/// A night proposes what the day showed and nothing is used before «Принять»; the next night reads only what came
/// after; a rolled back night's findings go, and its day is read again by the next one.
#[tokio::test]
async fn a_night_proposes_and_a_rolled_back_night_is_read_again() {
    let bench = bench();
    bench.a_day();
    let report = bench.part.run(&night("n1")).await;
    assert_eq!(report.state, PartState::Done, "{report:?}");
    assert_eq!(report.lines.len(), 3, "{report:?}");
    let found = bench.found();
    let examples: Vec<(Part, &str, State)> =
        found.examples.iter().map(|example| (example.part, example.right.as_str(), example.state)).collect();
    assert_eq!(
        examples,
        vec![
            (Part::Sense, "self", State::Proposed),
            (Part::Sense, "new", State::Proposed),
            (Part::Window, "take", State::Proposed)
        ]
    );
    assert!(found.examples.iter().all(|example| example.night == "n1"));
    assert!(
        sense_examples(&bench.settings).is_empty() && window_examples(&bench.settings).is_none(),
        "nothing used yet"
    );
    let mark = bench.part.mark();
    assert_eq!((mark.run.as_deref(), mark.before), (Some("n1"), 0));
    assert_eq!(mark.counts["seat:ru"], Count { decisions: 3, wrong: 2, missed: 0 });
    assert_eq!(bench.part.traces("n1"), 3);
    assert_eq!(bench.part.details("n1")["items"].as_array().map(Vec::len), Some(3));

    // The next night: nothing new.
    assert_eq!(bench.part.run(&night("n2")).await.state, PartState::Nothing);

    // Rolled back: its findings go, its day is read again.
    assert_eq!(bench.part.roll_back("n1", &admin()), Ok(3));
    assert!(bench.found().examples.is_empty());
    assert_eq!(bench.part.mark().after, 0);
    assert!(bench.part.mark().counts.is_empty());
    assert_eq!(bench.states("n1"), vec!["rolled_back"; 3], "the record says how they went");
    let report = bench.part.run(&night("n3")).await;
    assert_eq!(report.lines.len(), 3, "{report:?}");
    assert!(bench.found().examples.iter().all(|example| example.night == "n3"));
    assert_eq!(bench.part.mark().counts["seat:ru"], Count { decisions: 3, wrong: 2, missed: 0 }, "counted once");
    assert_eq!(bench.reviews(), vec!["rolled_back"; 3]);
}

/// «Принять» puts the examples in use from the next question; «Убрать» and the part switched off take them away;
/// «Отклонить» drops what waits. Each is an event.
#[tokio::test]
async fn accepted_examples_are_used_and_removed_ones_are_not() {
    let bench = bench();
    bench.a_day();
    bench.part.run(&night("n1")).await;
    let sense_ids: Vec<String> =
        bench.found().examples.iter().filter(|example| example.part == Part::Sense).map(|e| e.id.clone()).collect();
    assert_eq!(bench.part.review(&sense_ids, Review::Accepted, &admin()), Ok(2));
    let used = sense_examples(&bench.settings);
    assert_eq!(
        used,
        vec![
            json!({ "said": "собери отзывы о пылесосах", "right": "agent, to: new" }),
            json!({ "said": "найди билеты в Казань", "right": "self" }),
        ],
        "the newest first"
    );
    assert!(window_examples(&bench.settings).is_none(), "the window's still waits");
    assert_eq!(bench.part.review(&[], Review::Rejected, &admin()), Ok(1), "the rest: rejected");
    assert!(bench.found().examples.iter().all(|example| example.state == State::Applied));
    bench.settings.set(&SENSE_LESSONS, &false, None).unwrap();
    assert!(sense_examples(&bench.settings).is_empty(), "the part off: none used");
    bench.settings.set(&SENSE_LESSONS, &true, None).unwrap();
    assert!(bench.part.review(&[], Review::Removed, &admin()).is_err(), "«Убрать» names what");
    assert_eq!(bench.part.review(&sense_ids[..1], Review::Removed, &admin()), Ok(1));
    assert_eq!(sense_examples(&bench.settings).len(), 1);
    assert_eq!(bench.reviews(), vec!["accepted", "accepted", "rejected", "removed"]);
    let window_id = bench.part.found_in("n1").iter().find_map(|stored| {
        (stored.event.field("part") == Some("window")).then(|| stored.event.field("id").unwrap().to_string())
    });
    let state_of = |id: &str| {
        let details = bench.part.details("n1");
        let items = details["items"].as_array().unwrap().clone();
        items.iter().find(|item| item["id"] == id).map(|item| item["state"].as_str().unwrap().to_string())
    };
    assert_eq!(state_of(&window_id.unwrap()).as_deref(), Some("rejected"));
    assert_eq!(state_of(&sense_ids[0]).as_deref(), Some("removed"));
    assert_eq!(state_of(&sense_ids[1]).as_deref(), Some("applied"));
    assert_eq!(bench.part.reset(&admin()), Ok(1));
    assert_eq!(state_of(&sense_ids[1]).as_deref(), Some("reset"));
    assert_eq!(state_of(&sense_ids[0]).as_deref(), Some("removed"), "a later reset is not its end");
}

/// A gone finding's end is read from the record: its own last review, or a reset while it was in use — not one
/// while it waited, nor one before it was found.
#[test]
fn a_gone_finding_ends_as_the_record_says() {
    let found = |id: &str, state: &str| {
        Event::new(course::NONE, kinds::SENSE_LESSON, course::DUOWAVE, How::Guessed)
            .data(json!({ "what": "example", "id": id, "state": state, "night": "n1" }))
    };
    let review = |id: Option<&str>, what: &str, review: &str| {
        Event::new(course::NONE, kinds::SENSE_LESSON_REVIEW, course::person("p1"), How::Said)
            .data(json!({ "id": id, "what": what, "review": review, "night": "n1" }))
    };
    let log = stored(vec![
        review(None, "all", "reset"),
        found("a", "proposed"),
        found("b", "proposed"),
        found("c", "applied"),
        found("d", "proposed"),
        found("e", "applied"),
        found("f", "proposed"),
        review(Some("b"), "example", "accepted"),
        review(None, "all", "reset"),
        review(Some("a"), "example", "rejected"),
        review(Some("d"), "example", "dropped"),
        review(Some("e"), "example", "removed"),
        review(Some("f"), "example", "rolled_back"),
        found("g", "applied"),
    ]);
    let (finds, reviews): (Vec<Stored>, Vec<Stored>) =
        log.into_iter().partition(|stored| stored.event.kind == kinds::SENSE_LESSON);
    let ends: Vec<Standing> = finds.iter().map(|find| standing(find, &reviews)).collect();
    assert_eq!(
        ends,
        vec![
            Standing::Rejected,
            Standing::Reset,
            Standing::Reset,
            Standing::Gone,
            Standing::Reset,
            Standing::RolledBack,
            Standing::Gone
        ]
    );
    assert_eq!(json!(Standing::RolledBack), json!("rolled_back"));
}

/// With «Применять самой» on, the night applies its threshold moves: the bars read at each question are the tuned
/// ones; «Вернуть как было» or rolling the night back makes them the code's again from the next question.
#[tokio::test]
async fn applied_moves_are_read_at_each_question_until_taken_back() {
    let bench = bench();
    bench.settings.set(&SENSE_APPLY, &true, None).unwrap();
    let t = now_ms() - 2 * HOUR;
    let mut events = Vec::new();
    for n in 0..20u64 {
        let text = format!("задача номер {n}");
        let at = t + n * 120_000;
        events.push(sense(at, "computer", &text, "model", Some("agent"), None, 0.9));
        events.push(pick(at + 1_000, "computer", &text, "sense", "new", Some(&format!("w{n}"))));
        if n < 3 {
            events.push(cancelled(at + 10_000, &format!("w{n}")));
        }
    }
    bench.write(events);
    assert_eq!((agent_sure(&bench.settings), bar(&bench.settings, By::Model, "ru")), (0.85, 0.5));
    let report = bench.part.run(&night("n1")).await;
    assert_eq!(report.state, PartState::Done, "{report:?}");
    let found = bench.found();
    assert!(found.moves.iter().all(|one| one.state == State::Applied) && found.moves.len() == 2, "{found:?}");
    assert_eq!(found.examples.len(), 3, "an example a correction, applied");
    assert_eq!((two(agent_sure(&bench.settings)), two(bar(&bench.settings, By::Model, "ru"))), (two(0.88), two(0.53)));
    assert_eq!(bar(&bench.settings, By::Small, "ru"), 0.8, "the small model's is the code's");
    let view = bench.part.view();
    let agent = view.thresholds.iter().find(|threshold| threshold.key == AGENT).unwrap();
    assert_eq!((agent.code, agent.tuned, agent.min, agent.max), (0.85, Some(0.88), 0.75, 0.95));

    // «Вернуть как было»: the code's again.
    assert_eq!(bench.part.reset(&admin()), Ok(5));
    assert_eq!((agent_sure(&bench.settings), bar(&bench.settings, By::Model, "ru")), (0.85, 0.5));
    assert!(sense_examples(&bench.settings).is_empty());

    // Found again after the night is rolled back, applied again; the rollback takes it back.
    bench.part.roll_back("n1", &admin()).unwrap();
    bench.part.run(&night("n2")).await;
    assert_eq!(two(agent_sure(&bench.settings)), two(0.88));
    bench.part.roll_back("n2", &admin()).unwrap();
    assert_eq!(agent_sure(&bench.settings), 0.85);
}

/// The examples in a question stay within about 600 characters, the newest first, each phrase cut to 120; the
/// limits keep the newest 8 for «Чутьё».
#[test]
fn the_examples_stay_small() {
    let bench = bench();
    let long = "очень длинная фраза про то, что нужно сделать дома и на работе, и ещё про планы на выходные ".repeat(3);
    let shown = examples_of(&Record {
        decisions: vec![Decision {
            text: long.clone(),
            ..decision("model", Some("self"), "self", 0.9, false, After::GaveAway)
        }],
        drops: Vec::new(),
    });
    assert_eq!(shown[0].said.chars().count(), SAID_CHARS);
    assert!(shown[0].said.ends_with('…'));
    let mut lessons = Lessons::default();
    for n in 0..10u64 {
        lessons.examples.push(Example {
            id: format!("x-{n}"),
            part: Part::Sense,
            said: format!("{n} {}", shown[0].said.chars().take(110).collect::<String>()),
            right: "new".into(),
            why: "gave_away".into(),
            at: n,
            night: "n1".into(),
            state: State::Applied,
        });
    }
    let dropped = lessons.trim();
    assert_eq!(dropped.iter().map(|example| example.id.as_str()).collect::<Vec<_>>(), vec!["x-1", "x-0"]);
    bench.settings.set(&SENSE_FOUND, &lessons, None).unwrap();
    let used = sense_examples(&bench.settings);
    let size = serde_json::to_string(&used).unwrap().chars().count();
    assert!(size <= PROMPT_CHARS && used.len() >= 3, "{size}: {used:?}");
    assert!(used[0]["said"].as_str().unwrap().starts_with('9'), "the newest first");

    // The window's: the newest 6 kept, within 600 characters, none with the part off.
    let mut lessons = Lessons::default();
    for n in 0..7u64 {
        lessons.examples.push(Example {
            id: format!("w-{n}"),
            part: Part::Window,
            said: format!("фраза номер {n}: {}", shown[0].said.chars().take(100).collect::<String>()),
            right: "take".into(),
            why: "again".into(),
            at: n,
            night: "n1".into(),
            state: State::Applied,
        });
    }
    assert_eq!(lessons.trim().len(), 1);
    bench.settings.set(&SENSE_FOUND, &lessons, None).unwrap();
    let block = window_examples(&bench.settings).unwrap();
    assert!(block.chars().count() <= PROMPT_CHARS, "{block}");
    assert!(block.contains("фраза номер 6") && !block.contains("фраза номер 0"), "{block}");
    bench.settings.set(&SENSE_LESSONS, &false, None).unwrap();
    assert!(window_examples(&bench.settings).is_none());
}

/// Stage А4 of docs/plans/sense-decision-models.md: a decision model's bar for `agent` comes from its own check, and
/// the night's steps are counted over it, never under it; a new model on the small step starts with none of them.
#[test]
fn a_decision_model_s_checked_bar_is_the_base_the_night_moves_and_a_new_model_starts_anew() {
    use crate::dialog::sense_models::{Checked, SenseModels, Small, CHECK_TIMES, SENSE_MODELS};
    let bench = bench();
    let step = |id: &str, key: &str, step: f32, state: State| Move {
        id: id.into(),
        key: key.into(),
        step,
        from: 0.0,
        to: 0.0,
        wrong: 0,
        missed: 0,
        decisions: 20,
        night: "n0".into(),
        state,
    };
    // A chat model on the small step: the code's 0.8 for Russian, as before.
    assert_eq!(two(bar(&bench.settings, By::Small, "ru")), 0.8);
    // A decision model whose check of `agent` in Russian set 0.88.
    let check = Checked {
        provider: "lab".into(),
        model: "jev".into(),
        lang: "ru".into(),
        right: 54,
        total: 54,
        passed: true,
        bar: Some(0.88),
        times: Some(CHECK_TIMES),
        ..Checked::default()
    };
    let small =
        Small { provider: "lab".into(), model: "jev".into(), decides: true, check: Some(check), ..Small::default() };
    let models = SenseModels { small: Some(small), ..SenseModels::default() };
    bench.settings.set(&SENSE_MODELS, &models, None).unwrap();
    assert_eq!(two(bar(&bench.settings, By::Small, "ru")), 0.88, "its check's bar");
    assert_eq!(two(bar(&bench.settings, By::Small, "en")), 0.9, "another language: the code's");
    assert_eq!(two(bar(&bench.settings, By::Model, "ru")), 0.5, "the seat's is untouched");
    let found = bench.found();
    assert_eq!(
        found.base("small:ru").map(|(base, (low, high))| (two(base), two(low), two(high))),
        Some((0.88, 0.88, 0.95))
    );
    assert_eq!((two(found.value("small:ru")), found.tuned("small:ru")), (0.88, None));
    // The part off: the base still holds.
    bench.settings.set(&SENSE_LESSONS, &false, None).unwrap();
    assert_eq!(two(bar(&bench.settings, By::Small, "ru")), 0.88);
    bench.settings.set(&SENSE_LESSONS, &true, None).unwrap();
    // The night's steps go over the base: up within the bound, and never under the base.
    let up = Lessons { moves: vec![step("t-1", "small:ru", 0.04, State::Applied)], ..Lessons::default() };
    bench.settings.set(&SENSE_FOUND, &up, None).unwrap();
    assert_eq!(two(bar(&bench.settings, By::Small, "ru")), 0.92);
    let down = Lessons {
        moves: vec![
            step("t-2", "small:ru", -0.05, State::Applied),
            step("t-3", "seat:ru", -0.05, State::Applied),
            step("t-4", "small:en", 0.02, State::Proposed),
            step("t-5", AGENT, 0.02, State::Applied),
        ],
        ..Lessons::default()
    };
    bench.settings.set(&SENSE_FOUND, &down, None).unwrap();
    assert_eq!(two(bar(&bench.settings, By::Small, "ru")), 0.88, "a step down stops at the checked bar");
    // A threshold at its base moves no further down, and starts counting again.
    let mut counts = BTreeMap::from([("small:ru".to_string(), Count { decisions: 20, wrong: 0, missed: 9 })]);
    assert!(moves(&mut counts, &bench.found(), "n1").is_empty());
    assert_eq!(counts["small:ru"], Count::default());
    // The view shows the base as the threshold's own value.
    let view = serde_json::to_value(bench.part.view()).unwrap();
    let shown = view["thresholds"].as_array().unwrap().iter().find(|one| one["key"] == "small:ru").cloned().unwrap();
    assert_eq!((shown["code"].as_f64(), shown["min"].as_f64()), (Some(0.88), Some(0.88)), "{shown}");

    // A new model on the small step: the small step's moves and counts go, the rest stays.
    let mark = Mark {
        counts: BTreeMap::from([
            ("small:ru".to_string(), Count { decisions: 7, wrong: 2, missed: 0 }),
            ("seat:ru".to_string(), Count { decisions: 5, wrong: 1, missed: 0 }),
        ]),
        counts_before: BTreeMap::from([("small:en".to_string(), Count { decisions: 3, wrong: 0, missed: 1 })]),
        ..Mark::default()
    };
    bench.settings.set(&SENSE_LESSONS_MARK, &mark, None).unwrap();
    assert_eq!(forget_small(&bench.settings), 2, "the applied one and the one that waited");
    let left: Vec<String> = bench.found().moves.iter().map(|one| one.key.clone()).collect();
    assert_eq!(left, vec!["seat:ru".to_string(), AGENT.to_string()]);
    let mark = bench.part.mark();
    assert_eq!(mark.counts.keys().collect::<Vec<_>>(), vec!["seat:ru"]);
    assert!(mark.counts_before.is_empty());
    assert_eq!(forget_small(&bench.settings), 0, "once");
}
