//! The agent-first way's tests (docs/plans/agent-first.md, stage 4): «Чутьё»'s verdict at the gate, the cap, an
//! agent's name with no model, the rights, and «Ответить быстро» that gives the phrase back to the face.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::{Principal, Role};
use crate::sense::{Journal, Missed, Mode, ModelStep};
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
struct Script {
    /// The step it stands on: the seat, or the small one, whose decision model only picks.
    by: By,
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
        self.by
    }

    fn mode(&self, kind: Kind) -> Mode {
        if kind == Kind::Agent {
            Mode::On
        } else {
            Mode::Off
        }
    }

    async fn ask(&self, question: &Question) -> Result<Answer, Missed> {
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
                return Ok(Answer { pick: Some("agent".into()), p, detail: Some(detail), ..Answer::default() });
            }
            _ if text.contains("подумай") => ("think", 0.9),
            _ if text.contains(GIDGET) => {
                let detail = json!({ "to": "new", "title": "Виджет «Цитата дня»" });
                let p = vec![("agent".into(), 0.95)];
                return Ok(Answer { pick: Some("agent".into()), p, detail: Some(detail), ..Answer::default() });
            }
            _ => ("self", 0.95),
        };
        let pick = if question.options.is_empty() || question.options.iter().any(|option| option == pick) {
            pick
        } else {
            "self"
        };
        Ok(Answer { pick: Some(pick.into()), p: vec![(pick.into(), p)], ..Answer::default() })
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
    bench_by(By::Model)
}

fn bench_by(by: By) -> Bench {
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let talk = TalkLayer::new(None, events);
    let systems = Systems::new();
    let can = Can { start: true, list: true, anywhere: true, takes: true, stop: true, ..Can::default() };
    let stand_in = Arc::new(StandIn::new("agent-k1", can));
    systems.add(stand_in.clone());
    let executor = SystemExecutor::new(&talk, &systems, false);
    let script = Arc::new(Script { by, calls: AtomicUsize::new(0), contexts: Default::default() });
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
        given_up: CancellationToken::new(),
    }
}

fn said(text: &str) -> Task {
    said_by(text, &admin())
}

/// A phrase written in the chat, by its own turn, as the door brings it.
fn written(text: &str, turn: &str) -> Task {
    let mut task = said(text);
    task.origin.turn = Some(turn.to_string());
    task.turn = Some(turn.to_string());
    task
}

impl Bench {
    async fn verdict(&self, task: Task) -> Beside {
        let lane = task.origin.lane().to_string();
        self.first.beside(task, None);
        self.first.gate(&lane).await
    }

    fn agent_works(&self) -> Vec<crate::talk::works::Work> {
        self.talk
            .works()
            .all(None, None)
            .into_iter()
            .filter(|work| work.system.as_deref() == Some("agent-k1"))
            .collect()
    }

    /// What the policy did with each question: a step's own row beside the answer says what became of the step.
    fn acted(&self) -> Vec<String> {
        self.journal.rows(Kind::Agent, 50).into_iter().filter(|row| !row.shadow).filter_map(|row| row.acted).collect()
    }
}

/// A sure `agent` gives the phrase to the home's agent: the gate says «Работаю над этим.», the work has the phrase, and
/// its two buttons stand while it goes.
#[tokio::test]
async fn a_sure_agent_hands_the_phrase_to_the_homes_agent() {
    let bench = bench();
    let Beside::Handed { work, said } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    assert_eq!(said, "Работаю над этим.");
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
    assert_eq!(handed.said, format!("Начну {when}."));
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
    assert!(said.starts_with("Начну в "), "{said}");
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
    let (origin, device) = (task.origin.clone(), task.origin.device.clone());
    assert_eq!(bench.verdict(task).await, Beside::Think);
    bench.first.skip(&origin);
    assert_eq!(bench.first.gate(&device).await, Beside::Free);
    let Beside::Handed { .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    bench.first.skip(&origin);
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
    let judged = bench.talk.judged_now(&device, None).expect("judged the face's");
    assert_eq!((judged.p, judged.lean), (0.95, Lean::Face { corrections: Vec::new() }));
    assert_eq!(bench.verdict(said("что-нибудь подешевле")).await, Beside::Free);
    bench.talk.works().phrase_on(&device, "что-нибудь подешевле");
    let leaned = bench.talk.judged_now(&device, None).expect("leaned to the agent");
    assert_eq!((leaned.p, leaned.lean), (0.6, Lean::Agent { bar: 0.85 }));
    bench.talk.works().phrase_on(&device, HELLO);
    assert_eq!(bench.talk.judged_now(&device, None), None);
    // A phrase handed over leaves no word of the one before it.
    let Beside::Handed { .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    bench.talk.works().phrase_on(&device, "что-нибудь подешевле");
    assert_eq!(bench.talk.judged_now(&device, None), None);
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
    settings.set(&lessons::SENSE_FOUND, &Lessons { examples, ..Lessons::default() }, None).unwrap();
    settings.set(&lessons::SENSE_LESSONS, &true, None).unwrap();
    let phrase = "найди пять идей для выходных у моря и поставь их на стол";
    assert_eq!(bench.verdict(said(phrase)).await, Beside::Free);
    let device = said(phrase).origin.device;
    bench.talk.works().phrase_on(&device, phrase);
    let judged = bench.talk.judged_now(&device, None).expect("judged the face's");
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
    let found = Lessons { examples: vec![example], moves: vec![raised("t-1"), raised("t-2")], ..Lessons::default() };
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

/// Two phrases written side by side (docs/plans/improvements.md, «Several people in a home»): each gate reads what was
/// decided on its own phrase, in whatever order they were decided, and each work keeps the phrase it was begun by.
#[tokio::test(start_paused = true)]
async fn phrases_written_side_by_side_each_have_their_own_verdict() {
    let bench = bench();
    let (asked, slow, task) = (written(HELLO, "t-1"), written(SOON, "t-2"), written(TICKETS, "t-3"));
    let origins = [asked.origin.clone(), slow.origin.clone(), task.origin.clone()];
    for one in [asked, slow, task] {
        bench.talk.works().phrase_said(&one.origin, &one.text);
        bench.first.beside(one, None);
    }
    let [asked, slow, task] = &origins;
    let Beside::Handed { work: quick, .. } = bench.first.gate(task.lane()).await else { panic!("handed over") };
    let Beside::Handed { work: later, .. } = bench.first.gate(slow.lane()).await else { panic!("handed over") };
    assert_eq!(bench.first.gate(asked.lane()).await, Beside::Free, "the question is the face's");
    assert_ne!(quick, later);
    let said = |id: &str| bench.talk.works().get(id).and_then(|work| work.said);
    assert_eq!((said(&quick).as_deref(), said(&later).as_deref()), (Some(TICKETS), Some(SOON)));
    // The work each phrase began, and none for the question.
    let began = |origin: &Origin| bench.talk.touched_since(origin, 0);
    assert_eq!((began(asked), began(slow), began(task)), (None, Some(later), Some(quick)));
    assert_eq!(bench.talk.works().phrase_of(asked).as_deref(), Some(HELLO), "its words are its own too");
    // The face answers the question while two tasks were given after it: its picture says what «Чутьё» made of this very
    // phrase, and nothing of it stands for the others or for the device.
    let judged = |of: Option<&Origin>| bench.talk.judged_now(&asked.device, of).map(|judged| judged.text);
    assert_eq!(judged(Some(asked)).as_deref(), Some(HELLO));
    assert_eq!((judged(Some(slow)), judged(Some(task)), judged(None)), (None, None, None));
    // One phrase, one act: each hand-over claimed its own phrase, and the one claimed after it took nothing from it.
    for its in [slow, task] {
        let turn = its.turn.as_deref().unwrap();
        assert!(!bench.talk.claim(its.lane(), turn, "act"), "handed over: no act of it");
    }
    assert!(bench.talk.claim(asked.lane(), "t-1", "act"), "the question is nobody's yet");
}

/// The words a new task begins with, for a model that only picks (docs/plans/sense-decision-models.md): its name and the
/// first phrase are the fast model's. The seat, which writes them itself, is not asked twice, and nothing is asked for a
/// phrase the face answers.
#[tokio::test]
async fn a_task_given_by_a_model_that_only_picks_begins_with_the_fast_models_words() {
    let plain = crate::talk::pack::of("ru").work.system.handed;
    let asked = Arc::new(AtomicUsize::new(0));
    let words = |bench: &Bench| {
        let asked = asked.clone();
        bench.first.set_words(Arc::new(move |question: Question| {
            assert_eq!((question.kind, question.text.as_str()), (Kind::Agent, TICKETS));
            asked.fetch_add(1, Ordering::SeqCst);
            let written = json!({ "title": "Билеты подешевле", "says": "Смотрю билеты на следующую неделю" });
            Box::pin(async move { Some(written) })
        }));
    };
    let bench = bench_by(By::Small);
    words(&bench);
    let Beside::Handed { work, said: line } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    assert_eq!(line, "Смотрю билеты на следующую неделю.");
    assert_eq!(bench.talk.works().get(&work).unwrap().title, "Билеты подешевле");
    // The face's phrase, and a lean under the bar: no task, no words.
    assert_eq!(bench.verdict(said(HELLO)).await, Beside::Free);
    assert_eq!(bench.verdict(said("что-нибудь подешевле")).await, Beside::Free);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // The seat had its say.
    let bench = bench_by(By::Model);
    words(&bench);
    let Beside::Handed { said: line, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    assert_eq!((line.as_str(), asked.load(Ordering::SeqCst)), (plain, 1));
}

/// Words that do not come in time leave the plain ones, and the task begins; three times in a row, and the next task
/// does not wait for them.
#[tokio::test(start_paused = true)]
async fn words_that_do_not_come_leave_the_plain_ones_and_are_not_waited_for_again() {
    let plain = crate::talk::pack::of("ru").work.system.handed;
    let bench = bench_by(By::Small);
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    bench.first.set_words(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::pending())
    }));
    for (turn, waits) in [("t-1", true), ("t-2", true), ("t-3", true), ("t-4", false)] {
        let began = tokio::time::Instant::now();
        let Beside::Handed { work, said: line } = bench.verdict(written(TICKETS, turn)).await else {
            panic!("handed over")
        };
        assert_eq!(line, plain, "{turn}");
        assert_eq!(bench.talk.works().get(&work).unwrap().said.as_deref(), Some(TICKETS));
        let waited = began.elapsed().as_millis() as u64;
        assert_eq!((WORDS_MS..WORDS_MS + 100).contains(&waited), waits, "{turn}: {waited} ms");
    }
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}

/// The person gives a phrase up while its words are being written: nothing begins.
#[tokio::test(start_paused = true)]
async fn a_phrase_given_up_while_its_words_are_written_begins_nothing() {
    let bench = bench_by(By::Small);
    bench.first.set_words(Arc::new(|_| {
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(WORDS_MS / 2)).await;
            Some(json!({ "title": "Билеты", "says": "Смотрю билеты." }))
        })
    }));
    let phrase = written(TICKETS, "t-1");
    let given_up = phrase.given_up.clone();
    bench.first.beside(phrase, None);
    tokio::time::sleep(Duration::from_millis(WORDS_MS / 4)).await;
    given_up.cancel();
    tokio::time::sleep(Duration::from_millis(CAP_MS)).await;
    assert!(bench.agent_works().is_empty());
    assert_eq!(bench.first.gate("t-1").await, Beside::Free);
}

/// A written phrase given up before «Чутьё» decided begins nothing: said again in other words, it is one task, not two.
#[tokio::test(start_paused = true)]
async fn a_written_phrase_given_up_before_the_answer_begins_nothing() {
    let bench = bench();
    let first = written(SOON, "t-1");
    let given_up = first.given_up.clone();
    bench.first.beside(first, None);
    tokio::task::yield_now().await;
    given_up.cancel();
    let Beside::Handed { .. } = bench.verdict(written(TICKETS, "t-2")).await else { panic!("handed over") };
    tokio::time::sleep(Duration::from_millis(CAP_MS)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert_eq!(bench.agent_works().len(), 1, "only the second phrase began a task");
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

/// Stage А of docs/plans/sense-decision-models.md: the small step's model is set through one door. A model its
/// provider calls a decision model is asked its own way, with no switch of the person's; a new model starts with no
/// check of its own and none of the nights' moves of the model before; the same model again keeps what it has.
#[test]
fn the_small_model_is_set_as_a_decision_model_when_its_provider_says_so_and_a_new_one_starts_anew() {
    use crate::dialog::dialog_service::tests::{deciding, words, DECIDES_AT};
    use crate::dialog::sense_models::{Checked, SenseModels, CHECK_TIMES, SENSE_MODELS};
    use crate::settings::definitions::BrainPick;
    use crate::sleep::sense_lessons::{self as lessons, Lessons, Move, State};
    let (_, _, dialog) = deciding(Box::new(|_, _| words("{}")), Box::new(|_| Ok(Default::default())));
    let settings = Arc::new(crate::settings::SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    let pick = |provider: &str, model: &str| BrainPick { provider: provider.into(), model: model.into() };
    // A chat model with `act` switched on, as the developer page sets it.
    let models = set_small(&dialog, &settings, Some(pick("ollama", "qwen3")), None).unwrap();
    let small = models.small.unwrap();
    assert_eq!((small.decides, small.kinds.is_empty()), (false, true));
    let mut kept = SenseModels::of(&settings);
    let now = kept.small.as_mut().unwrap();
    now.kinds.insert("act".into(), Mode::On);
    now.check = Some(Checked { provider: "ollama".into(), model: "qwen3".into(), passed: true, ..Checked::default() });
    settings.set(&SENSE_MODELS, &kept, None).unwrap();
    let moved = |id: &str, key: &str| Move {
        id: id.into(),
        key: key.into(),
        step: 0.03,
        from: 0.8,
        to: 0.83,
        wrong: 4,
        missed: 0,
        decisions: 20,
        night: "n1".into(),
        state: State::Applied,
    };
    let found = Lessons { moves: vec![moved("t-1", "small:ru"), moved("t-2", "seat:ru")], ..Lessons::default() };
    settings.set(&lessons::SENSE_FOUND, &found, None).unwrap();
    // The same model again: nothing of it changes, and the nights' moves stay.
    let same = set_small(&dialog, &settings, Some(pick("ollama", "qwen3")), None).unwrap().small.unwrap();
    assert_eq!((same.kinds.get("act"), same.check.is_some()), (Some(&Mode::On), true));
    let keys = |settings: &crate::settings::SettingsService| -> Vec<String> {
        let found: Lessons = settings.get(&lessons::SENSE_FOUND, None).unwrap_or_default();
        found.moves.into_iter().map(|one| one.key).collect()
    };
    assert_eq!(keys(&settings), vec!["small:ru".to_string(), "seat:ru".to_string()]);

    // A decision model of its provider: asked its own way, no switch carried over, in shadow until its checks.
    let models = set_small(&dialog, &settings, Some(pick(DECIDES_AT, "jev")), None).unwrap();
    let small = models.small.clone().unwrap();
    assert_eq!((small.decides, small.kinds.is_empty()), (true, true));
    assert_eq!(small.check_of(Kind::Agent), None, "the model before's check is not this one's");
    for kind in [Kind::Agent, Kind::Screen, Kind::Act] {
        assert_eq!(models.mode_in(By::Small, kind, Some("ru")), Mode::Shadow, "{kind:?}");
    }
    assert_eq!(keys(&settings), vec!["seat:ru".to_string()], "the model before's moves went");
    // Its own check passed: on.
    let mut kept = SenseModels::of(&settings);
    kept.small.as_mut().unwrap().check = Some(Checked {
        provider: DECIDES_AT.into(),
        model: "jev".into(),
        lang: "ru".into(),
        passed: true,
        times: Some(CHECK_TIMES),
        ..Checked::default()
    });
    settings.set(&SENSE_MODELS, &kept, None).unwrap();
    assert_eq!(SenseModels::of(&settings).mode_in(By::Small, Kind::Agent, Some("ru")), Mode::On);
    // Another decision model: in shadow again.
    let models = set_small(&dialog, &settings, Some(pick(DECIDES_AT, "jev-next")), None).unwrap();
    assert_eq!(models.mode_in(By::Small, Kind::Agent, Some("ru")), Mode::Shadow);
    // None.
    assert_eq!(set_small(&dialog, &settings, None, None).unwrap().small, None);

    // The models tried beside: decision models only, each once, three at most.
    let tried = vec![pick(DECIDES_AT, "clef"), pick(DECIDES_AT, "clef"), pick(DECIDES_AT, "d1")];
    let models = set_candidates(&dialog, &settings, tried, None).unwrap();
    assert_eq!(models.candidates, vec![pick(DECIDES_AT, "clef"), pick(DECIDES_AT, "d1")]);
    assert!(set_candidates(&dialog, &settings, vec![pick("ollama", "qwen3")], None).is_err(), "a chat model");
    let four = ["a", "b", "c", "d"].map(|model| pick(DECIDES_AT, model)).to_vec();
    assert!(set_candidates(&dialog, &settings, four, None).is_err());
    assert_eq!(SenseModels::of(&settings).candidates.len(), 2, "a refusal changes nothing");
    assert!(set_candidates(&dialog, &settings, Vec::new(), None).unwrap().candidates.is_empty());
}

/// The check of a decision model at the start and at its choice: every kind with no check of this model in the home's
/// language, one after another, alone and then as a reading asks it (stage Б6), each written to the course with its
/// kind; the panel is told a check runs meanwhile.
#[tokio::test]
async fn a_new_decision_model_is_checked_on_every_kind_it_takes_and_each_check_is_an_event() {
    use crate::dialog::dialog_service::tests::{deciding, words, DECIDES_AT};
    use crate::dialog::llm::decisions::Decided;
    use crate::dialog::sense_models::{named, SenseModels};
    use crate::settings::definitions::BrainPick;
    let (_, model, dialog) = deciding(
        Box::new(|_, _| words("{}")),
        // Sure of the first option of everything.
        Box::new(|request| {
            let answers = request
                .questions
                .iter()
                .map(|asked| {
                    let p = asked
                        .options
                        .iter()
                        .enumerate()
                        .map(|(at, (option, _))| (option.clone(), if at == 0 { 0.99 } else { 0.0 }));
                    (asked.id.clone(), p.collect())
                })
                .collect();
            Ok(Decided { answers, ..Decided::default() })
        }),
    );
    let db = Arc::new(Db::memory());
    let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), EventBus::new()));
    let pick = BrainPick { provider: DECIDES_AT.into(), model: "jev".into() };
    set_small(&dialog, &settings, Some(pick.clone()), None).unwrap();
    assert!(!checking(&named(&pick)));
    check_when_new(&dialog, &settings, Some(db.clone()));
    assert!(checking(&named(&pick)), "said before the first phrase is asked");
    for _ in 0..400 {
        if !checking(&named(&pick)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(!checking(&named(&pick)), "the checks ended");
    let small = SenseModels::of(&settings).small.unwrap();
    let checks = [Kind::Agent, Kind::Screen, Kind::Act].map(|kind| small.check_of(kind).cloned());
    assert!(checks
        .iter()
        .all(|check| check.as_ref().is_some_and(|check| check.lang == "ru" && check.times == Some(3))));
    assert!(checks.iter().all(|check| !check.as_ref().unwrap().passed), "sure of the first option is not right enough");
    // The same phrases asked as a reading asks them: a check of its own for each kind, kept apart.
    let in_a_reading = [Kind::Agent, Kind::Screen, Kind::Act].map(|kind| small.reading_of(kind).cloned());
    assert!(in_a_reading
        .iter()
        .zip(&checks)
        .all(|(reading, alone)| reading.as_ref().map(|check| check.total) == alone.as_ref().map(|check| check.total)));
    assert!(in_a_reading.iter().all(|check| check.as_ref().is_some_and(|check| check.times == Some(3))));
    // Each check is an event with its kind, and a reading's says so.
    let events = |db: &Arc<Db>| -> Vec<(String, Option<String>)> {
        duowave_base::course::flush(db);
        db.with(|c| {
            let mut found = c.prepare(
                "SELECT json_extract(data, '$.kind'), json_extract(data, '$.layout') FROM course_events \
                 WHERE kind = 'sense.check' ORDER BY id",
            )?;
            let rows = found.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap()
    };
    let (alone, reading) = (None::<String>, Some("reading".to_string()));
    let of = |kind: &str, layout: &Option<String>| (kind.to_string(), layout.clone());
    assert_eq!(
        events(&db),
        [
            of("agent", &alone),
            of("agent", &reading),
            of("screen", &alone),
            of("screen", &reading),
            of("act", &alone),
            of("act", &reading),
            of("allow", &alone)
        ]
    );
    // Checked for the home's language: the next start asks nothing.
    let asked = model.count();
    check_when_new(&dialog, &settings, Some(db.clone()));
    assert!(!checking(&named(&pick)));
    assert_eq!(model.count(), asked);
    // The check button asks them all again, alone and in a reading.
    let kinds = crate::dialog::sense_decisions::CHECKED;
    assert_eq!(check_decider_and_write(&dialog, &settings, Some(&db), &kinds).await, 4);
    assert_eq!(model.count(), asked * 2);

    // A model checked before readings were (a home that had stage А): the start makes the checks in a reading only.
    let mut kept = SenseModels::of(&settings);
    kept.small.as_mut().unwrap().reading.clear();
    settings.set(&crate::dialog::sense_models::SENSE_MODELS, &kept, None).unwrap();
    let (asked, written) = (model.count(), events(&db).len());
    check_when_new(&dialog, &settings, Some(db.clone()));
    for _ in 0..400 {
        if !checking(&named(&pick)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let small = SenseModels::of(&settings).small.unwrap();
    assert_eq!(small.reading.len(), 3, "{:?}", small.reading.keys());
    // `allow` is asked alone only, each phrase three times.
    let allow = 3 * crate::dialog::sense_models::allow_cases("ru").len();
    assert_eq!(model.count() - asked, (asked / 2 - allow) / 2, "half of one whole check: the readings alone");
    let new = events(&db).split_off(written);
    assert_eq!(new, [of("agent", &reading), of("screen", &reading), of("act", &reading)]);
    // Another model: nothing of the one before is its own, a reading's checks too.
    let next = BrainPick { provider: DECIDES_AT.into(), model: "jev-next".into() };
    let small = set_small(&dialog, &settings, Some(next), None).unwrap().small.unwrap();
    assert!(small.reading.is_empty() && small.check_of(Kind::Agent).is_none());
}

/// Stage Б1 and Б2 of docs/plans/sense-decision-models.md: the question of «сам или агенту» is made at the door from
/// the picture of the moment, and the phrase's turn asks it as it stands there, so that a reading planned with it
/// answers it. A phrase that will not be asked has no question at the door.
#[tokio::test]
async fn the_question_planned_at_the_door_is_the_one_the_phrase_is_asked() {
    use crate::dialog::sense_decisions::Asking;
    use crate::talk::reading::Planned;
    let bench = bench();
    let task = said(TICKETS);
    let device = task.origin.device.clone();
    let (picture, question) = bench.first.at_door(&task, None, true, true).expect("the talk layer");
    let question = question.expect("a live phrase with words is asked");
    assert_eq!(
        (question.kind, question.device.as_deref(), question.lang.as_deref()),
        (Kind::Agent, Some(&*device), Some("ru"))
    );
    assert_eq!(picture.place, crate::dialog::sense_decisions::CHAT);
    assert_eq!(question.state.data["device"], json!("a computer with the panel"));
    assert_eq!(question.state.data["recent"], json!(picture.recent));
    assert_eq!(question.state.data["cut"], json!(true), "the door knows the phrase cut the answer before it");
    assert!(question.options.is_empty(), "an admin may hand over: every pick is open");
    // Not asked: the turn will ask nothing, the phrase has no words, or it was given back by «Ответить быстро».
    assert_eq!(bench.first.at_door(&task, None, false, false).map(|(_, question)| question), Some(None));
    assert_eq!(bench.first.at_door(&said("  "), None, true, false).map(|(_, question)| question), Some(None));

    // The door's question stands in the plan, marked here to tell it from one made anew.
    let plan = |turn: &str, mut question: Question| {
        question.state.data["planned"] = json!(turn);
        let planned = Planned {
            turn: turn.into(),
            lane: device.clone(),
            text: question.text.clone(),
            questions: vec![question],
            asking: Asking { state: Vec::new(), questions: Vec::new() },
        };
        bench.talk.readings().plan(planned);
    };
    plan("t-1", question.clone());
    assert!(matches!(bench.verdict(task).await, Beside::Handed { .. }));
    assert_eq!(bench.script.context()["planned"], json!("t-1"), "asked as it was made at the door");
    // Another phrase on the device: the plan is not its, and its question is made anew.
    assert_eq!(bench.verdict(said(HELLO)).await, Beside::Free);
    assert_eq!(bench.script.context().get("planned"), None);
    // What may be picked changed since the door: made anew too.
    let mut narrow = question.clone();
    narrow.text = PLAN.into();
    narrow.options = vec!["self".into(), "think".into()];
    plan("t-2", narrow);
    bench.verdict(said(PLAN)).await;
    assert_eq!(bench.script.context().get("planned"), None);

    // Given back by «Ответить быстро»: no question at the door, and looking takes nothing from its turn.
    let Beside::Handed { work, .. } = bench.verdict(said(TICKETS)).await else { panic!("handed over") };
    let origin = Origin::computer(Activator::Text).of(&admin());
    bench.talk.take_back(&origin, &work, true).await.expect("taken back");
    assert_eq!(bench.first.at_door(&said(TICKETS), None, true, false).map(|(_, question)| question), Some(None));
    let calls = bench.script.calls.load(Ordering::SeqCst);
    assert_eq!(bench.verdict(said(TICKETS)).await, Beside::Free);
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), calls, "the phrase given back is still the face's");
}

/// «Пусть Codex найдёт билеты» with Codex turned off (talk/turned_off.rs): nobody takes the task before the person said
/// whether to do it without Codex, and no model is asked. With Codex on the phrase is judged as any other.
#[tokio::test]
async fn a_phrase_that_asks_a_program_turned_off_is_handed_to_nobody() {
    use crate::router::who::{assign, Assign, WorkSystemsSetup, WORK_SYSTEMS};
    let bench = bench();
    bench._keep.registry().add(Arc::new(StandIn::full("codex")));
    let settings = Arc::new(crate::settings::SettingsService::new(Arc::new(Db::memory()), EventBus::new()));
    bench._keep.set_settings(settings.clone());
    let turn = |how: Assign| {
        let mut setup = WorkSystemsSetup::default();
        assign(&mut setup, "codex", &how);
        settings.set(&WORK_SYSTEMS, &setup, None).unwrap();
    };
    let phrase = "пусть Codex найдёт билеты";
    turn(Assign::Off);
    assert_eq!(bench.verdict(said(phrase)).await, Beside::Free);
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), 0, "no model is asked");
    assert!(bench.agent_works().is_empty());
    turn(Assign::Named);
    assert!(matches!(bench.verdict(said(phrase)).await, Beside::Handed { .. }));
}
