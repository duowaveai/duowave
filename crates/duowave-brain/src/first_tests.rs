//! The agent-first way's tests (docs/plans/agent-first.md, stage 4): «Чутьё»'s verdict at the gate, the cap, an
//! agent's name with no model, the rights, and «Ответить быстро» that gives the phrase back to the face.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::{Principal, Role};
use crate::sense::{Journal, Mode, ModelStep};
use crate::storage::Db;
use crate::talk::system::stand_in::StandIn;
use crate::talk::system::Can;
use crate::talk::systems::{SystemExecutor, Systems};
use crate::talk::Activator;

const TICKETS: &str = "найди мне билеты подешевле на следующую неделю";
const PLAN: &str = "подумай, как лучше спланировать переезд";
const HELLO: &str = "привет, как дела";
const SLOW: &str = "медленно ответь";
/// Answered within the cap, but not at once: a later phrase can come before it.
const SOON: &str = "купи билеты чуть погодя";
/// A phrase misheard by the computer's ear (the hand check of 11.12, V2): «виджет» heard as «гиджет».
const GIDGET: &str = "Сделай гиджет. Цитата дня.";

/// The seat «Чутьё» as a script for `agent`: tickets are the agent's, «подумай» is `think`, anything else `self`; a
/// misheard «гиджет» is the agent's, with the model's own name for the new task. It keeps the context of each question.
#[derive(Default)]
struct Script {
    calls: AtomicUsize,
    contexts: std::sync::Mutex<Vec<Value>>,
}

impl Script {
    /// The context of the last question.
    fn context(&self) -> Value {
        self.contexts.lock().unwrap().last().cloned().unwrap_or_default()
    }
}

#[async_trait]
impl ModelStep for Script {
    fn by(&self) -> By {
        By::Model
    }

    fn mode(&self, kind: Kind) -> Mode {
        if kind == Kind::Agent {
            Mode::On
        } else {
            Mode::Off
        }
    }

    async fn ask(&self, question: &Question) -> Option<Answer> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.contexts.lock().unwrap().push(question.state.data.clone());
        let text = question.text.as_str();
        let (pick, p) = match () {
            _ if text.contains(SLOW) => {
                tokio::time::sleep(Duration::from_millis(CAP_MS * 3)).await;
                ("agent", 0.99)
            }
            _ if text.contains("погодя") => {
                tokio::time::sleep(Duration::from_millis(CAP_MS / 2)).await;
                ("agent", 0.99)
            }
            _ if text.contains("билеты") => ("agent", 0.9),
            _ if text.contains("подешевле") => ("agent", 0.6),
            _ if text.contains("крупнее") => ("agent", 0.95),
            _ if text.contains("отдельной задачей") || text.contains("продолжай") => {
                let detail = match text.contains("продолжай") {
                    false => json!({ "apart": "Отдельной задачей", "title": "Список вещей" }),
                    // The habits of a model that names a new task by itself: an address, words the phrase has not.
                    true if text.contains("файлом") => json!({ "to": "new", "title": "Скрипт в папке" }),
                    true => json!({ "apart": "отдельной задачей", "title": "Таблица" }),
                };
                let p = vec![("agent".into(), 0.95)];
                return Some(Answer { pick: Some("agent".into()), p, detail: Some(detail), ..Answer::default() });
            }
            _ if text.contains("подумай") => ("think", 0.9),
            _ if text.contains(GIDGET) => {
                let detail = json!({ "to": "new", "title": "Виджет «Цитата дня»" });
                let p = vec![("agent".into(), 0.95)];
                return Some(Answer { pick: Some("agent".into()), p, detail: Some(detail), ..Answer::default() });
            }
            _ => ("self", 0.95),
        };
        let pick = if question.options.is_empty() || question.options.iter().any(|option| option == pick) {
            pick
        } else {
            "self"
        };
        Some(Answer { pick: Some(pick.into()), p: vec![(pick.into(), p)], ..Answer::default() })
    }
}

struct Bench {
    first: Arc<AgentFirst>,
    talk: Arc<TalkLayer>,
    script: Arc<Script>,
    journal: Arc<Journal>,
    stand_in: Arc<StandIn>,
    _keep: Arc<SystemExecutor>,
}

fn admin() -> Principal {
    user_principal("p1", "Администратор", Role::Admin, None)
}

fn bench() -> Bench {
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let talk = TalkLayer::new(None, events);
    let systems = Systems::new();
    let can = Can { start: true, list: true, anywhere: true, takes: true, stop: true, ..Can::default() };
    let stand_in = Arc::new(StandIn::new("agent-k1", can));
    systems.add(stand_in.clone());
    let executor = SystemExecutor::new(&talk, &systems, false);
    let script = Arc::new(Script::default());
    let journal = Arc::new(Journal::new(db, 100));
    let sense = Arc::new(
        Sense::new(Vec::new())
            .with_models(vec![script.clone() as Arc<dyn crate::sense::ModelStep>])
            .with_journal(journal.clone()),
    );
    let people: People = Arc::new(|_: Option<&str>| admin());
    let first = AgentFirst::new(&sense, &talk, people);
    Bench { first, talk, script, journal, stand_in, _keep: executor }
}

fn said_by(text: &str, who: &Principal) -> Task {
    Task {
        text: text.to_string(),
        origin: Origin::computer(crate::core::origin::Activator::Text).of(who),
        person: Some(who.id.clone()),
        lang: Some("ru".to_string()),
        live: true,
        timer: false,
        speaker: false,
        at: now_ms(),
        turn: None,
    }
}

fn said(text: &str) -> Task {
    said_by(text, &admin())
}

impl Bench {
    async fn verdict(&self, task: Task) -> Beside {
        let device = task.origin.device.clone();
        self.first.beside(task, None);
        self.first.gate(&device).await
    }

    fn agent_works(&self) -> Vec<crate::talk::works::Work> {
        self.talk
            .works()
            .all(None, None)
            .into_iter()
            .filter(|work| work.system.as_deref() == Some("agent-k1"))
            .collect()
    }

    fn acted(&self) -> Vec<String> {
        self.journal.rows(Kind::Agent, 50).into_iter().filter_map(|row| row.acted).collect()
    }
}

/// A sure `agent` gives the phrase to the home's agent: the gate says «Передаю агенту.», the work has the phrase, and
/// its two buttons stand while it goes.
#[tokio::test]
async fn a_sure_agent_hands_the_phrase_to_the_homes_agent() {
    let bench = bench();
    let Beside::Handed { work, said } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    assert_eq!(said, "Передаю агенту.");
    let works = bench.agent_works();
    assert_eq!(works.len(), 1);
    assert_eq!((works[0].id.as_str(), works[0].brief.as_str()), (work.as_str(), TICKETS));
    assert_eq!((works[0].said.as_deref(), works[0].language.as_str()), (Some(TICKETS), "ru"), "the phrase as said");
    assert_eq!(bench.talk.handover_of(&work).map(|handover| handover.text), Some(TICKETS.to_string()));
    assert_eq!(bench.acted(), ["handed"]);
}

/// The hand check of 23.12, 40 and 41: on a regular task's page the words are its time and its work, which the face
/// sets, so nothing is asked and nothing is begun, however sure «Чутьё» would be.
#[tokio::test]
async fn words_on_a_regular_tasks_page_are_the_faces() {
    let bench = bench();
    let mut task = said(TICKETS);
    task.origin.timed = Some("tm-1".into());
    assert_eq!(bench.verdict(task).await, Beside::Free);
    assert!(bench.agent_works().is_empty() && bench.acted().is_empty());
}

/// The face hands over its own brief: the work keeps the person's phrase beside it, and «Ответить быстро» gives the
/// phrase back, not the brief (stage 1 of docs/plans/agent-first-decisions.md; the hand check of 09.12, finding 8).
#[tokio::test]
async fn the_faces_hand_over_keeps_the_persons_phrase() {
    let bench = bench();
    let origin = Origin::computer(Activator::Text).of(&admin());
    let phrase = "найди три рецепта ужина";
    bench.talk.works().phrase_on(&origin.device, phrase);
    let brief = "Найди в интернете три простых рецепта ужина и открой их на столе";
    let handed = bench
        .talk
        .give_to_agent(origin, brief, None, None, crate::talk::handover::Why::Face, None, Default::default())
        .unwrap();
    assert_eq!((handed.work.brief.as_str(), handed.work.said.as_deref()), (brief, Some(phrase)));
    assert_eq!(bench.talk.handover_of(&handed.work.id).map(|handover| handover.text).as_deref(), Some(phrase));
}

/// The hand check of 11.12, V3: a work is named by the face's `title` when it gives one; else by the task's own words
/// whole — not cut at the first stop —, and then an agent's card's title names it. A name given before stays.
#[tokio::test]
async fn a_work_is_named_by_the_face_else_by_its_words_then_by_its_card() {
    use crate::talk::works::WorkCard;
    let bench = bench();
    let origin = Origin::computer(Activator::Text).of(&admin());
    let face = crate::talk::handover::Why::Face;
    let phrase = "Сделай гиджет. Цитата дня.";
    let named = bench
        .talk
        .give_to_agent(origin.clone(), phrase, Some(" Виджет «Цитата дня» "), None, face, None, Default::default())
        .unwrap();
    assert_eq!(named.work.title, "Виджет «Цитата дня»");
    let card = |title: &str| WorkCard { title: Some(title.into()), ..WorkCard::default() };
    let kept = bench.talk.show_card(&named.work.id, card("Цитаты")).unwrap();
    assert_eq!(kept.title, "Виджет «Цитата дня»", "a name given stays");

    let words = bench.talk.give_to_agent(origin, phrase, None, None, face, None, Default::default()).unwrap();
    assert_eq!(words.work.title, "Сделай гиджет. Цитата дня", "every sentence of the words");
    assert!(crate::talk::folder::titled_by_words(&words.work));
    let renamed = bench.talk.show_card(&words.work.id, card("Цитата дня")).unwrap();
    assert_eq!(renamed.title, "Цитата дня", "the maker's name");
    assert!(!crate::talk::folder::titled_by_words(&renamed));
}

/// The hand check of 11.12, V2: every agent work begun by a phrase heard by ear goes with the note that its words may
/// be misheard — «Чутьё»'s and the face's hand-overs, a folder's work (`folder.rs`'s own test) —; a typed phrase, or a
/// start from the panel's form, with none.
#[tokio::test]
async fn words_heard_by_ear_go_to_the_agent_with_a_note() {
    let bench = bench();
    // The starts come in their own task: the n-th one, once it is there.
    let started = |n: usize| {
        let stand_in = bench.stand_in.clone();
        async move {
            for _ in 0..200 {
                if let Some(task) = stand_in.tasks().get(n) {
                    return task.clone();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("no start {n}: {:?}", stand_in.tasks());
        }
    };
    let voice = Origin::computer(Activator::Button).of(&admin());
    let device = voice.device.clone();
    let note = "heard by ear (speech recognition on this home's computer, gigaam-v3)";
    bench.talk.works().phrase_on(&device, GIDGET);
    bench.talk.works().heard_by(&device, GIDGET, Some("speech recognition on this home's computer, gigaam-v3".into()));
    let sense = crate::talk::handover::Why::Sense;
    bench.talk.give_to_agent(voice.clone(), GIDGET, None, None, sense, None, Default::default()).unwrap();
    let task = started(0).await;
    assert!(task.starts_with(GIDGET) && task.contains(note), "{task}");

    // The face's own brief of that phrase: the note too — it comes of words heard by ear.
    let face = crate::talk::handover::Why::Face;
    let brief = "Сделай виджет «Цитата дня»";
    bench.talk.give_to_agent(voice.clone(), brief, Some("Цитата дня"), None, face, None, Default::default()).unwrap();
    let task = started(1).await;
    assert!(task.starts_with(brief) && task.contains(note), "{task}");

    // Not begun by voice (the panel's form, an agent's start): none, whatever the device heard last.
    let typed = Origin::computer(Activator::Text).of(&admin());
    bench.talk.give_to_agent(typed, brief, None, None, face, None, Default::default()).unwrap();
    assert_eq!(started(2).await, brief);

    // A typed phrase: none.
    let tickets = "найди билеты в кино";
    bench.talk.works().phrase_on(&device, tickets);
    bench.talk.works().heard_by(&device, tickets, None);
    bench.talk.give_to_agent(voice, tickets, None, None, sense, None, Default::default()).unwrap();
    assert_eq!(started(3).await, tickets);
}

/// The hand check of 11.12, V2 and R2: «Чутьё» names a new task as the face does — its model's own `title`, in the
/// person's language and by what was meant —, not by the words heard.
#[tokio::test]
async fn sense_names_the_task_it_hands_over() {
    let bench = bench();
    let Beside::Handed { work, .. } = bench.verdict(said(GIDGET)).await else { panic!("handed over") };
    let work = bench.talk.works().get(&work).unwrap();
    assert_eq!((work.title.as_str(), work.brief.as_str()), ("Виджет «Цитата дня»", GIDGET));
    assert!(!crate::talk::folder::titled_by_words(&work), "a model's name");

    // No `title` in the answer: the work is named by its words.
    let Beside::Handed { work, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    let work = bench.talk.works().get(&work).unwrap();
    assert!(crate::talk::folder::titled_by_words(&work), "{}", work.title);
}

/// Stage 2 of docs/plans/agent-first-decisions.md: the face's fields go beside the person's words; a time later than
/// now waits, its card says when, and the work starts at its time with the fields its system gets (findings 25, 27).
#[tokio::test]
async fn a_task_with_a_time_waits_and_starts_with_its_fields() {
    use crate::talk::due;
    use crate::talk::works::{Asked, WorkState};
    let bench = bench();
    let origin = Origin::computer(Activator::Text).of(&admin());
    let phrase = "найди три рецепта ужина через минуту";
    let asked = Asked {
        when: Some("через минуту".into()),
        show: Some("Desk".into()),
        continues: Some("[р99]".into()),
        folder: Some("Сайт".into()),
    };
    let handed =
        bench.talk.give_to_agent(origin, phrase, None, None, crate::talk::handover::Why::Face, None, asked).unwrap();
    let work = handed.work;
    assert_eq!(work.state, WorkState::Queued, "it waits");
    let due_at = work.due_at.expect("its time");
    assert!(due_at.abs_diff(now_ms() + 60_000) < 5_000, "a minute on");
    let when = due::when_words("ru", due_at, now_ms(), due::zone());
    assert!(when.starts_with("в "), "{when}");
    assert_eq!(handed.said, format!("Передам агенту {when}."));
    assert_eq!(due::waits_line(&work), Some(format!("Начнётся {when}")));
    let kept = Asked {
        when: Some("через минуту".into()),
        show: Some("desk".into()),
        continues: None,
        folder: Some("Сайт".into()),
    };
    assert_eq!(work.asked, kept, "no work 99: nothing it goes on; no folders here: the name as said");
    assert_eq!(work.brief, phrase, "the person's words, unchanged");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(bench.stand_in.starts().is_empty(), "nothing started yet");

    // Its time comes: it starts, and its system gets the work's id, language, time, place and folder.
    bench.talk.works().update(&work.id, |work| work.due_at = Some(now_ms() - 1000));
    bench.talk.start_due(&work.id);
    assert!(bench.talk.works().get(&work.id).unwrap().going());
    for _ in 0..100 {
        if !bench.stand_in.starts().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let start = bench.stand_in.starts().first().cloned().expect("started");
    assert_eq!((start.task.as_str(), start.work.as_deref()), (phrase, Some(work.id.as_str())));
    assert_eq!((start.language.as_deref(), start.show.as_deref()), (Some("ru"), Some("desk")));
    assert_eq!((start.folder.as_deref(), start.due_at.is_some()), (Some("Сайт"), true));

    // Late by more than half an hour (the gateway was off): let go, never started.
    let origin = Origin::computer(Activator::Text).of(&admin());
    let asked = Asked { when: Some("через 10 минут".into()), ..Asked::default() };
    let late_phrase = "найди три рецепта ужина через 10 минут";
    let late = bench
        .talk
        .give_to_agent(origin, late_phrase, None, None, crate::talk::handover::Why::Face, None, asked)
        .unwrap();
    bench.talk.works().update(&late.work.id, |work| work.due_at = Some(now_ms() - due::LATE_MS - 60_000));
    bench.talk.start_due(&late.work.id);
    assert_eq!(bench.talk.works().get(&late.work.id).unwrap().state, WorkState::Interrupted);
    assert_eq!(bench.stand_in.starts().len(), 1);
}

/// The hand check of 11.12: «найти фильм на вечер» came with the face's `when` «через минуту» nobody said, and the work
/// waited a minute. A time not in the phrase is no time: the work goes at once, nothing of it kept.
#[tokio::test]
async fn a_time_the_person_did_not_say_is_not_waited_for() {
    use crate::talk::works::{Asked, WorkState};
    let bench = bench();
    let origin = Origin::computer(Activator::Text).of(&admin());
    let phrase = "найти фильм на вечер, триллер или боевик, что-то свежее";
    let asked = Asked { when: Some("через минуту".into()), ..Asked::default() };
    let handed =
        bench.talk.give_to_agent(origin, phrase, None, None, crate::talk::handover::Why::Face, None, asked).unwrap();
    assert_ne!(handed.work.state, WorkState::Queued, "it does not wait");
    assert_eq!((handed.work.due_at, handed.work.asked.when.as_deref()), (None, None));
    assert!(!handed.said.contains(" в "), "{}", handed.said);
}

/// «Чутьё» hands the phrase as it is: a time said at its head puts the work off (finding 25: «Через минуту найди…»
/// was done at once).
#[tokio::test]
async fn a_phrase_with_its_time_first_waits_for_it() {
    let bench = bench();
    let phrase = "через минуту найди мне билеты на следующую неделю";
    let Beside::Handed { said, .. } = bench.verdict(said(phrase)).await else { panic!("handed over") };
    assert!(said.starts_with("Передам агенту в "), "{said}");
    let works = bench.agent_works();
    assert_eq!(works[0].state, crate::talk::works::WorkState::Queued);
    assert_eq!((works[0].said.as_deref(), works[0].asked.when.as_deref()), (Some(phrase), None));
}

/// A phrase «Чутьё» does not look at (a window's, a tap) finds nothing of the phrase before: no second «Передаю
/// агенту.», no stale `think`.
#[tokio::test]
async fn a_phrase_not_looked_at_gets_nothing_of_the_one_before() {
    let bench = bench();
    let task = said(PLAN);
    let device = task.origin.device.clone();
    assert_eq!(bench.verdict(task).await, Beside::Think);
    bench.first.skip(&device);
    assert_eq!(bench.first.gate(&device).await, Beside::Free);
    let Beside::Handed { .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    bench.first.skip(&device);
    assert_eq!(bench.first.gate(&device).await, Beside::Free);
    assert_eq!(bench.agent_works().len(), 1);
}

/// `agent` under 0.85 stays the face's, and `think` gives the smart model; nothing begins.
#[tokio::test]
async fn an_unsure_agent_is_the_faces_and_think_is_the_smart_models() {
    let bench = bench();
    assert_eq!(bench.verdict(said("что-нибудь подешевле")).await, Beside::Free);
    assert_eq!(bench.verdict(said(PLAN)).await, Beside::Think);
    assert_eq!(bench.verdict(said(HELLO)).await, Beside::Free);
    assert!(bench.agent_works().is_empty());
    let mut acted = bench.acted();
    acted.sort();
    assert_eq!(acted, ["self", "think", "unsure"]);
    // The face's picture is told «Чутьё» judged the phrase it answers its own (the re-check of 11.12, N43), or leaned to
    // the agent on it (the hand check of 11.12, finding 13): after a tool that failed it may still hand it over.
    // Another phrase on the device is not that one.
    use crate::talk::handover::Lean;
    let device = said(HELLO).origin.device;
    bench.talk.works().phrase_on(&device, HELLO);
    let judged = bench.talk.judged_now(&device).expect("judged the face's");
    assert_eq!((judged.p, judged.lean), (0.95, Lean::Face { corrections: Vec::new() }));
    assert_eq!(bench.verdict(said("что-нибудь подешевле")).await, Beside::Free);
    bench.talk.works().phrase_on(&device, "что-нибудь подешевле");
    let leaned = bench.talk.judged_now(&device).expect("leaned to the agent");
    assert_eq!((leaned.p, leaned.lean), (0.6, Lean::Agent { bar: 0.85 }));
    bench.talk.works().phrase_on(&device, HELLO);
    assert_eq!(bench.talk.judged_now(&device), None);
    // A phrase handed over leaves no word of the one before it.
    let Beside::Handed { .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    bench.talk.works().phrase_on(&device, "что-нибудь подешевле");
    assert_eq!(bench.talk.judged_now(&device), None);
}

/// The re-check of 11.12, N43: «Чутьё» judged `self` a phrase like one this home corrected to «отвечать самой». The face
/// is told so with the corrections «Чутьё» read that answer `self` — none of those that answer `agent`.
#[tokio::test]
async fn the_face_hears_the_homes_corrections_that_made_a_phrase_its_own() {
    use crate::sleep::sense_lessons::{self as lessons, Example, Lessons, Part, State};
    use crate::talk::handover::Lean;
    let bench = bench();
    let settings = Arc::new(crate::settings::SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    bench.talk.keep_words_in(settings.clone());
    let example = |id: &str, said: &str, right: &str| Example {
        id: id.into(),
        part: Part::Sense,
        said: said.into(),
        right: right.into(),
        why: "gave_away".into(),
        at: 1,
        night: "n1".into(),
        state: State::Applied,
    };
    let corrected = "найди пять идей для выходных за городом и поставь их на стол";
    let examples = vec![example("x-1", corrected, "self"), example("x-2", "и хлеб тоже", "work")];
    settings.set(&lessons::SENSE_FOUND, &Lessons { examples, moves: Vec::new() }, None).unwrap();
    settings.set(&lessons::SENSE_LESSONS, &true, None).unwrap();
    let phrase = "найди пять идей для выходных у моря и поставь их на стол";
    assert_eq!(bench.verdict(said(phrase)).await, Beside::Free);
    let device = said(phrase).origin.device;
    bench.talk.works().phrase_on(&device, phrase);
    let judged = bench.talk.judged_now(&device).expect("judged the face's");
    assert_eq!(judged.lean, Lean::Face { corrections: vec![corrected.to_string()] });
}

/// Tuned from the record (stage 7 of docs/plans/agent-first-decisions.md): with «Чутьё учится» on, the bar of `agent`
/// is the night's, read at each question, and the context carries the examples applied; off, the code's bar and no
/// examples, from the next question.
#[tokio::test]
async fn the_tuned_bar_and_the_examples_are_read_at_each_question() {
    use crate::sleep::sense_lessons::{self as lessons, Example, Lessons, Move, Part, State};
    let bench = bench();
    let settings = Arc::new(crate::settings::SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    bench.talk.keep_words_in(settings.clone());
    // The code's 0.85: tickets at 0.9 go to the agent, and the context has no examples.
    assert!(matches!(bench.verdict(said("купи билеты в Казань")).await, Beside::Handed { .. }));
    assert!(bench.script.context().get("examples").is_none());
    // The nights raised the bar to 0.95 and kept an example: with the part on, both hold at the next question.
    let raised = |id: &str| Move {
        id: id.into(),
        key: lessons::AGENT.into(),
        step: 0.05,
        from: 0.85,
        to: 0.9,
        wrong: 5,
        missed: 0,
        decisions: 20,
        night: "n1".into(),
        state: State::Applied,
    };
    let example = Example {
        id: "x-1".into(),
        part: Part::Sense,
        said: "и хлеб тоже".into(),
        right: "work".into(),
        why: "moved".into(),
        at: 1,
        night: "n1".into(),
        state: State::Applied,
    };
    let found = Lessons { examples: vec![example], moves: vec![raised("t-1"), raised("t-2")] };
    settings.set(&lessons::SENSE_FOUND, &found, None).unwrap();
    settings.set(&lessons::SENSE_LESSONS, &true, None).unwrap();
    assert_eq!(bench.verdict(said("закажи билеты в театр")).await, Beside::Free, "0.9 is under the tuned 0.95");
    assert_eq!(
        bench.script.context()["examples"],
        json!([{ "said": "и хлеб тоже", "right": "agent, to: the work it goes on with" }])
    );
    // The part off: the code's bar and no examples again.
    settings.set(&lessons::SENSE_LESSONS, &false, None).unwrap();
    assert!(matches!(bench.verdict(said("найди билеты на поезд")).await, Beside::Handed { .. }));
    assert!(bench.script.context().get("examples").is_none());
}

/// Inside a task (docs/plans/task-threads.md, section 4, «Who answers inside a task»): a question is the face's; a piece
/// of work, with no address in the model's answer, is this task's, a month after its end too; only a phrase that asks
/// for a separate task begins one. The model is told which task is open.
#[tokio::test]
async fn inside_a_task_a_piece_of_work_is_that_tasks() {
    let bench = bench();
    let Beside::Handed { work: first, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    let task = bench.talk.works().get(&first).unwrap().task;
    let inside = |text: &str| {
        let mut phrase = said(text);
        phrase.origin = phrase.origin.in_task(Some(task.clone()));
        phrase
    };
    let question = bench.verdict(inside(HELLO)).await;
    assert!(!matches!(question, Beside::Handed { .. }), "a question is answered at once: {question:?}");
    let context = bench.script.context();
    assert_eq!(context["inside"]["title"], json!(bench.talk.works().get(&first).unwrap().title), "{context}");

    bench.talk.works().update(&first, |work| work.state = crate::talk::works::WorkState::Done);
    bench.talk.works().rewrite(&first, |work| work.ended_at = Some(1_000));
    let Beside::Handed { work: second, .. } = bench.verdict(inside("заголовок крупнее")).await else {
        panic!("handed over")
    };
    let second = bench.talk.works().get(&second).unwrap();
    assert_eq!((second.task.as_str(), second.from_work.as_deref()), (task.as_str(), Some(first.as_str())));

    // A model that says «new» with no words of the person's for it begins no task (the hand check of 23.12).
    let mut before = second.id.clone();
    for text in ["продолжай, но сохрани скрипт файлом", "продолжай и сделай ещё таблицу"]
    {
        bench.talk.works().update(&before, |work| work.state = crate::talk::works::WorkState::Done);
        let Beside::Handed { work, .. } = bench.verdict(inside(text)).await else { panic!("handed over: {text}") };
        assert_eq!(bench.talk.works().get(&work).unwrap().task, task, "{text}");
        before = work;
    }

    let Beside::Handed { work: apart, .. } = bench.verdict(inside("отдельной задачей собери список вещей")).await
    else {
        panic!("handed over")
    };
    let apart = bench.talk.works().get(&apart).unwrap();
    assert_eq!((apart.task.as_str(), apart.from_work.as_deref()), (apart.id.as_str(), None), "a task of its own");
}

/// An agent's name inside a task is that task's next run by it, not a new task.
#[tokio::test]
async fn an_agents_name_inside_a_task_is_its_next_run() {
    let bench = bench();
    let Beside::Handed { work: first, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    bench.talk.works().update(&first, |work| work.state = crate::talk::works::WorkState::Done);
    let task = bench.talk.works().get(&first).unwrap().task;
    let mut phrase = said("агент, проверь цены");
    phrase.origin = phrase.origin.in_task(Some(task.clone()));
    let Beside::Handed { work, .. } = bench.verdict(phrase).await else { panic!("handed over") };
    let next = bench.talk.works().get(&work).unwrap();
    assert_ne!(next.id, first);
    assert_eq!(next.task, task);
}

/// An agent's name hands over by the words, with no model asked.
#[tokio::test]
async fn an_agents_name_hands_over_with_no_model() {
    let bench = bench();
    let verdict = bench.verdict(said("агент, разбери мою почту")).await;
    assert!(matches!(verdict, Beside::Handed { .. }), "{verdict:?}");
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), 0);
    let rows = bench.journal.rows(Kind::Agent, 10);
    assert_eq!(rows[0].by.as_deref(), Some("words"));
}

/// Who may not give tasks to agents gets `self` or `think` only: the tickets stay the face's.
#[tokio::test]
async fn a_guest_never_hands_over() {
    let bench = bench();
    let guest = user_principal("p2", "Гость", Role::Guest, None);
    assert_eq!(bench.verdict(said_by(TICKETS, &guest)).await, Beside::Free);
    assert_eq!(bench.verdict(said_by("агент, разбери мою почту", &guest)).await, Beside::Free);
    assert!(bench.agent_works().is_empty());
}

/// No answer by the cap: the face goes on, and the answer after it begins nothing (the question's own deadline is the
/// cap, so it ends with no answer).
#[tokio::test(start_paused = true)]
async fn no_answer_by_the_cap_is_the_faces_and_a_late_answer_begins_nothing() {
    let bench = bench();
    assert_eq!(bench.verdict(said(SLOW)).await, Beside::Free);
    tokio::time::sleep(Duration::from_millis(CAP_MS * 4)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert!(bench.agent_works().is_empty(), "the late `agent` begins nothing");
    let acted = bench.acted();
    assert!(acted == ["none"] || acted == ["late"], "{acted:?}");
}

/// A later phrase before the answer on the one before: that answer is only written down, nothing is handed over.
#[tokio::test(start_paused = true)]
async fn an_answer_on_a_phrase_a_later_one_passed_begins_nothing() {
    let bench = bench();
    let first = said(SOON);
    let device = first.origin.device.clone();
    bench.first.beside(first, None);
    tokio::task::yield_now().await;
    assert_eq!(bench.verdict(said(HELLO)).await, Beside::Free);
    tokio::time::sleep(Duration::from_millis(CAP_MS)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert!(bench.agent_works().is_empty(), "the passed phrase's `agent` begins nothing");
    assert_eq!(bench.first.gate(&device).await, Beside::Free);
    let mut acted = bench.acted();
    acted.sort();
    assert_eq!(acted, ["late", "self"]);
}

/// «Ответить быстро»: the work stops, the phrase comes back once, and its next turn asks «Чутьё» nothing.
#[tokio::test]
async fn answer_quickly_gives_the_phrase_back_to_the_face_once() {
    let bench = bench();
    let Beside::Handed { work, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    let origin = Origin::computer(Activator::Text).of(&admin());
    let (_, again) = bench.talk.take_back(&origin, &work, true).await.expect("taken back");
    assert_eq!(again.as_deref(), Some(TICKETS));
    assert!(bench.talk.handover_of(&work).is_none(), "the buttons are gone");
    assert!(bench.talk.take_back(&origin, &work, true).await.is_err(), "taken back once");
    let calls = bench.script.calls.load(Ordering::SeqCst);
    let device = said(TICKETS).origin.device;
    assert_eq!(bench.verdict(said(TICKETS)).await, Beside::Free);
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), calls, "no question for the phrase given back");
    // The face answers it itself: its hand-over tool gives nothing away on it (the hand check of 09.12, finding 8),
    // and its picture and toolbox know the work given back (the hand check of 11.12, finding 14).
    assert!(bench.talk.quick_on(&device));
    assert_eq!(bench.talk.quick_work(&device), Some(work.clone()));
    // Its request writes no person's line: the chat has it already. The same request asks again; another does not.
    assert!(bench.talk.said_again(TICKETS, "r-1"));
    assert!(bench.talk.said_again(TICKETS, "r-1"));
    assert!(!bench.talk.said_again(TICKETS, "r-2"));
    // Said again later, it is asked about as any phrase.
    assert!(matches!(bench.verdict(said(TICKETS)).await, Beside::Handed { .. }));
    assert!(!bench.talk.quick_on(&device), "a new phrase is handed as any");
}

/// «Отменить»: the work stops and nothing is given back.
#[tokio::test]
async fn cancel_stops_the_work_and_gives_nothing_back() {
    let bench = bench();
    let Beside::Handed { work, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    let origin = Origin::computer(Activator::Text).of(&admin());
    let (_, again) = bench.talk.take_back(&origin, &work, false).await.expect("cancelled");
    assert_eq!(again, None);
    assert_eq!(bench.talk.given_back(TICKETS), None);
}

/// Stage 5: the removed parts' waiting rows, journal rows and settings go at start; what stays is kept, and a second
/// run finds nothing.
#[test]
fn the_removed_parts_old_rows_and_settings_are_cleaned_once() {
    let db = Db::memory();
    db.with(|c| {
        let inbox = "INSERT INTO agent_inbox (id, key, source, kind, body, root, state, created_at)
                     VALUES (?1, 'thread-1', 'system', 'message', ?2, 'system', ?3, 0)";
        c.execute(inbox, ["i1", r#"{"text":"x","dispatch":{"id":"d-1"}}"#, "pending"])?;
        c.execute(inbox, ["i2", r#"{"text":"x","dispatch":{"id":"d-2"}}"#, "done"])?;
        c.execute(inbox, ["i3", r#"{"text":"x"}"#, "pending"])?;
        let journal = "INSERT INTO sense_journal (at, kind, question) VALUES (0, ?1, '{}')";
        c.execute(journal, ["route"])?;
        c.execute(journal, ["speak"])?;
        let setting = "INSERT INTO settings (key, value, is_default, updated_at) VALUES (?1, 'true', 0, '')";
        c.execute(setting, ["agent_first.on"])?;
        c.execute(setting, ["dispatch.mode"])?;
        c.execute(setting, ["outbox.judge"])?;
        Ok(())
    })
    .unwrap();
    assert_eq!(clean_old_rows(&db), 4);
    let count = |sql: &str| db.with(|c| c.query_row(sql, [], |row| row.get::<_, i64>(0))).unwrap();
    assert_eq!(count("SELECT count(*) FROM agent_inbox"), 2, "a done row and a plain one stay");
    assert_eq!(count("SELECT count(*) FROM sense_journal WHERE kind = 'speak'"), 1);
    assert_eq!(count("SELECT count(*) FROM settings WHERE key = 'outbox.judge'"), 1);
    assert_eq!(clean_old_rows(&db), 0, "once");
}
