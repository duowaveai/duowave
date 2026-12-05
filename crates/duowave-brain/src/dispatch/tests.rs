//! «Распределитель»'s tests (docs/plans/always-on.md, stage 9): the question in the chat and the agent's work on «Да»,
//! the plain command that never leaves the hands, the ladder with every model step off, the journal of each decision.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::inbox::worker::Worker;
use crate::inbox::{Event, RowState};
use crate::outbox::{Channels, Item};
use crate::sense::{Journal, Mode, ModelStep, Step};
use crate::storage::Db;
use crate::talk::agent_events::{AgentEvents, AGENT};
use crate::talk::system::stand_in::StandIn;
use crate::talk::system::Can;
use crate::talk::systems::{SystemExecutor, Systems};
use crate::talk::Activator;

const TICKETS: &str = "найди мне билеты подешевле на следующую неделю";

/// The plain commands «Чутьё»'s kind `quick` knows, as the skills' router would.
struct Plain;

impl Step for Plain {
    fn by(&self) -> By {
        By::Words
    }

    fn ask(&self, question: &Question) -> Option<Answer> {
        if question.kind != Kind::Quick {
            return None;
        }
        if question.text.contains("который час") {
            return Some(Answer { pick: Some("time".into()), p: vec![("time".into(), 1.0)], ..Answer::default() });
        }
        Some(Answer::default())
    }
}

/// The seat «Чутьё» as a script: tickets are the agent's, anything else Thinking's.
#[derive(Default)]
struct Script {
    off: AtomicBool,
    calls: AtomicUsize,
}

#[async_trait]
impl ModelStep for Script {
    fn by(&self) -> By {
        By::Model
    }

    fn mode(&self, kind: Kind) -> Mode {
        if kind == Kind::Route && !self.off.load(Ordering::SeqCst) {
            Mode::On
        } else {
            Mode::Off
        }
    }

    async fn ask(&self, question: &Question) -> Option<Answer> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let watch = question.text.contains("следи");
        let pick = if question.text.contains("билеты") || watch { "agent-k1" } else { THINKING };
        let how = if watch { "watch" } else { "work" };
        Some(Answer {
            pick: Some(pick.into()),
            p: vec![(pick.into(), 0.9)],
            detail: Some(json!({ "how": how, "why": "долгий поиск" })),
            ..Answer::default()
        })
    }
}

/// The chat as a test sees it: its lines, and the answers its lines keep.
#[derive(Default)]
struct Chat {
    lines: Mutex<Vec<Item>>,
    reactions: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl Channels for Chat {
    async fn aloud(&self, _item: &Item) -> Option<String> {
        None
    }

    async fn chat(&self, item: &Item, _quiet: bool) -> bool {
        lock(&self.lines).push(item.clone());
        true
    }

    async fn phone(&self, _item: &Item) -> bool {
        false
    }

    fn reacted(&self, item: &Item, reaction: &str) {
        lock(&self.reactions).push((item.id.clone(), reaction.to_string()));
    }
}

/// Thinking in the background as a test sees it: the batches it took.
#[derive(Default)]
struct Took(Mutex<Vec<String>>);

#[async_trait]
impl Executor for Took {
    async fn turn(&self, turn: Turn, _stop: CancellationToken) -> Ended {
        lock(&self.0).push(turn.merged());
        Ended::Done("said".into())
    }
}

struct Bench {
    dispatch: Arc<Dispatch>,
    settings: Arc<SettingsService>,
    inbox: Arc<Inbox>,
    talk: Arc<TalkLayer>,
    worker: Arc<Worker>,
    script: Arc<Script>,
    chat: Arc<Chat>,
    thinking: Arc<Took>,
    journal: Arc<Journal>,
    _keep: (Arc<SystemExecutor>, Arc<Outbox>),
}

fn admin() -> Principal {
    user_principal("p1", "Аня", Role::Admin, None)
}

/// The home: an agent of its own (`agent-k1`), «Чутьё» with the plain commands and the scripted seat, the inbox, the
/// outbox into the chat, the worker with the agent's family and Thinking.
fn bench() -> Bench {
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
    let talk = TalkLayer::new(None, events);
    let systems = Systems::new();
    systems.add(Arc::new(StandIn::new("agent-k1", Can { start: true, list: true, anywhere: true, ..Can::default() })));
    let executor = SystemExecutor::new(&talk, &systems, false);
    let script = Arc::new(Script::default());
    let journal = Arc::new(Journal::new(db.clone(), 100));
    let sense = Arc::new(
        Sense::new(vec![Box::new(Plain)])
            .with_models(vec![script.clone() as Arc<dyn ModelStep>])
            .with_journal(journal.clone()),
    );
    let inbox = Inbox::new(db.clone(), false);
    let zone = Arc::new(|| "Europe/Moscow".parse().unwrap());
    let outbox = Outbox::new(db, settings.clone(), false, zone, Arc::new(|| None));
    let chat = Arc::new(Chat::default());
    outbox.set_channels(chat.clone());
    let people: People = Arc::new(|_: Option<&str>| admin());
    let dispatch = Dispatch::new(&settings, &sense, &talk, &inbox, &outbox, people.clone());
    // Thinking's `work_start` with no folder asks it, as the gateway sets it (R1).
    let handing = Arc::downgrade(&dispatch);
    talk.set_hand_off(Arc::new(move |origin: &Origin, task: &str| handing.upgrade()?.hand_off(origin, task)));
    let worker = Worker::new(inbox.clone(), false);
    worker.set_picker(dispatch.clone());
    let thinking = Arc::new(Took::default());
    worker.register(THINKING, thinking.clone());
    worker.register(AGENT, AgentEvents::new(&talk, people));
    worker.register(ANSWERED, Arc::new(Answered));
    Bench { dispatch, settings, inbox, talk, worker, script, chat, thinking, journal, _keep: (executor, outbox) }
}

fn said(text: &str) -> Task {
    Task {
        text: text.to_string(),
        origin: Origin::computer(Activator::Text).of(&admin()),
        person: Some("p1".to_string()),
        lang: Some("ru".to_string()),
        live: true,
        timer: false,
    }
}

/// Where the hints for Thinking's next round go, as a list.
fn heard() -> (Tell, Arc<Mutex<Vec<String>>>) {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let kept = lines.clone();
    (Arc::new(move |line| lock(&kept).push(line)), lines)
}

async fn until(what: &str, check: impl Fn() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

impl Bench {
    fn agent_works(&self) -> Vec<crate::talk::works::Work> {
        let mut works: Vec<_> = self
            .talk
            .works()
            .all(None, None)
            .into_iter()
            .filter(|work| work.system.as_deref() == Some("agent-k1"))
            .collect();
        works.sort_by_key(|work| work.started_at);
        works
    }

    /// One look of the worker, waited for.
    async fn round(&self) {
        self.worker.round(now_ms());
        until("the turns", || self.worker.running().is_empty()).await;
    }

    fn row(&self, about: &str) -> crate::sense::journal::Row {
        let rows = self.journal.rows(Kind::Route, 50);
        rows.into_iter().find(|row| row.about.as_deref() == Some(about)).expect("the decision's row")
    }
}

/// The stage's first test: a long task said in the chat gets «Агент может заняться этим в фоне и написать, когда закончит. Поручить?» there, Thinking's next
/// round hears that the person is asked, and «Да» gives it to the agent as a background work. The journal shows the
/// decision, what was done with it and what the person did next; the work's stop is the last of those.
#[tokio::test]
async fn a_long_task_in_the_chat_is_asked_about_and_goes_to_the_agent_on_yes() {
    let bench = bench();
    let (tell, hints) = heard();
    let decision = bench.dispatch.beside_now(said(TICKETS), Some("t1".into()), tell).await;
    let found = decision.found.clone().unwrap();
    assert_eq!((found.card.id.as_str(), found.step, decision.act), ("agent-k1", ladder::Step::Model, Act::Ask));
    until("the question in the chat", || !lock(&bench.chat.lines).is_empty()).await;
    let line = lock(&bench.chat.lines)[0].clone();
    assert_eq!(line.text, "Агент может заняться этим в фоне и написать, когда закончит. Поручить?");
    assert_eq!((line.key.as_str(), line.source.as_str()), ("thread-t1", sources::DISPATCH));
    let title = found.card.title.clone();
    assert_eq!(line.card, Some(json!({ "ask": decision.id, "agent": true, "title": title })));
    assert!(lock(&hints)[0].contains("The person is asked in the chat"), "{:?}", lock(&hints));
    assert!(bench.agent_works().is_empty(), "nothing begun before the answer");
    // The phrase waits for the answer, and the worker leaves it.
    assert_eq!(bench.inbox.waiting_of(&decision.id).len(), 1);
    bench.round().await;
    assert!(bench.agent_works().is_empty());

    // Someone else in the home may not answer it for the person; the person may.
    let guest = user_principal("p2", "Гость", Role::Guest, None);
    assert!(bench.dispatch.answer(&decision.id, "yes", &guest).is_err());
    bench.dispatch.answer(&decision.id, "yes", &admin()).unwrap();
    assert_eq!(*lock(&bench.chat.reactions), [(line.id.clone(), "answer:yes".to_string())], "the line keeps it");
    assert!(bench.dispatch.answer(&decision.id, "no", &admin()).is_err(), "answered once");
    bench.round().await;
    let works = bench.agent_works();
    assert_eq!(works.len(), 1, "the agent's background work");
    assert_eq!(works[0].brief, TICKETS);
    assert_eq!(works[0].origin.thread.as_deref(), Some("t1"), "it reports back in the same chat");
    assert!(lock(&bench.thinking.0).is_empty(), "Thinking answered it live already");

    let row = bench.row(&decision.id);
    assert_eq!(
        (row.pick.as_deref(), row.by.as_deref(), row.acted.as_deref(), row.outcome.as_deref()),
        (Some("agent-k1"), Some("model"), Some("asked"), Some("yes"))
    );
    bench.dispatch.work_changed(&works[0].id, "stopped");
    assert_eq!(bench.row(&decision.id).outcome.as_deref(), Some("stopped"));
}

/// «Который час» never leaves the hands: «Чутьё»'s `quick` names it with no model, nobody is asked, nothing is
/// hinted, and the journal has the decision by the words.
#[tokio::test]
async fn a_plain_command_never_leaves_the_hands() {
    let bench = bench();
    let (tell, hints) = heard();
    let decision = bench.dispatch.beside_now(said("который час"), Some("t1".into()), tell).await;
    let found = decision.found.clone().unwrap();
    assert_eq!((found.card.id.as_str(), found.step, decision.act), (cards::HANDS, ladder::Step::Hands, Act::Go));
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), 0, "no model");
    assert!(lock(&hints).is_empty());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(lock(&bench.chat.lines).is_empty(), "no question");
    let row = bench.row(&decision.id);
    assert_eq!(
        (row.pick.as_deref(), row.by.as_deref(), row.acted.as_deref()),
        (Some("hands"), Some("words"), Some("acted"))
    );
}

/// A person who may not give an agent a task sees only our cards: whatever a model picked, the hands and Thinking would
/// take the phrase as they do now. So no model is asked, and the call is not paid.
/// Hand check 05.12: Thinking, beside «Распределитель», gave the task to the agent itself while «Поручить агенту?»
/// waited, and «Нет» changed nothing. While the question waits its `work_start` begins nothing; a task Thinking gave
/// away first gets no question after it.
#[tokio::test]
async fn thinking_begins_nothing_while_the_question_waits_and_a_task_it_gave_away_is_not_asked_about() {
    let bench = bench();
    let (tell, _) = heard();
    let asked = bench.dispatch.beside_now(said(TICKETS), Some("t1".into()), tell).await;
    assert_eq!(asked.act, Act::Ask);
    let origin = said("x").origin;
    assert!(matches!(bench.dispatch.hand_off(&origin, TICKETS), Some(Handed::Asked)));
    let said_back = bench.talk.start_folder_said(origin.clone(), TICKETS, None, None).unwrap();
    assert!(said_back.starts_with("Not started"), "{said_back}");
    assert!(bench.agent_works().is_empty());

    // The next phrase: Thinking gives it away before «Распределитель» decides, so no question comes.
    let (tell, _) = heard();
    let next = said("найди мне отель в Пхукете на выходные подешевле");
    bench.dispatch.beside(next.clone(), Some("t1".into()), tell.clone());
    assert!(bench.dispatch.hand_off(&origin, &next.text).is_none());
    let lines = lock(&bench.chat.lines).len();
    bench.dispatch.beside_now(next, Some("t1".into()), tell).await;
    assert_eq!(lock(&bench.chat.lines).len(), lines, "no question after the task was given away");
}

#[tokio::test]
async fn with_no_card_but_ours_no_model_is_asked() {
    let bench = bench();
    let guest = user_principal("p2", "Гость", Role::Guest, None);
    let task =
        Task { origin: Origin::computer(Activator::Text).of(&guest), person: Some("p2".into()), ..said(TICKETS) };
    let (tell, hints) = heard();
    let decision = bench.dispatch.beside_now(task, Some("t2".into()), tell).await;
    assert_eq!((decision.found.is_none(), decision.act), (true, Act::Default));
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), 0, "no model");
    assert!(lock(&hints).is_empty());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(lock(&bench.chat.lines).is_empty(), "no question");
    assert_eq!(bench.row(&decision.id).acted.as_deref(), Some("default"));
}

/// With every model step off the ladder still answers: the address and the home's own words act, the rest is
/// Thinking's. «Всегда так» on a question writes those words, and Thinking's `work_start` on the phrase gets the work
/// begun beside it, never a second one (R1).
#[tokio::test]
async fn with_the_model_off_the_address_and_the_words_still_answer_and_thinking_takes_the_rest() {
    let bench = bench();
    // A question asked while the model was on; «Всегда так» keeps the task's words for the agent.
    let (tell, _) = heard();
    let asked = bench.dispatch.beside_now(said(TICKETS), Some("t1".into()), tell).await;
    bench.dispatch.answer(&asked.id, "always", &admin()).unwrap();
    let own = bench.settings.get(&ROUTE_WORDS, None).unwrap();
    assert_eq!((own[0].words.as_str(), own[0].card.as_str()), ("найди билеты", "agent-k1"));
    bench.round().await;
    assert_eq!(bench.agent_works().len(), 1, "«Всегда так» gives this one too");

    bench.script.off.store(true, Ordering::SeqCst);
    let calls = bench.script.calls.load(Ordering::SeqCst);
    // Nothing names an executor: Thinking, with no question.
    let (tell, hints) = heard();
    let plain = bench.dispatch.beside_now(said("расскажи про погоду на марсе"), Some("t1".into()), tell).await;
    assert_eq!((plain.found.is_none(), plain.act), (true, Act::Default));
    assert!(lock(&hints).is_empty());
    // The address: the agent named in the phrase.
    let (tell, hints) = heard();
    let named = bench.dispatch.beside_now(said("agent-k1, найди отель в Казани"), Some("t1".into()), tell).await;
    assert_eq!((named.found.as_ref().unwrap().step, named.act), (ladder::Step::Address, Act::Go));
    assert_eq!(bench.agent_works().len(), 2);
    assert!(lock(&hints)[0].contains("Do not start it again"), "{:?}", lock(&hints));
    // The home's words: the tickets go to the agent at once, and Thinking's own `work_start` gets that work.
    let (tell, _) = heard();
    let words = bench.dispatch.beside_now(said("найди билеты в Казань"), Some("t1".into()), tell).await;
    assert_eq!((words.found.as_ref().unwrap().step, words.act), (ladder::Step::Words, Act::Go));
    assert_eq!(bench.agent_works().len(), 3);
    let origin = said("x").origin;
    assert!(matches!(bench.dispatch.hand_off(&origin, "найти билеты в Казань"), Some(Handed::Begun(_))));
    let given = bench.talk.start_folder_said(origin, "найти билеты в Казань", None, None).unwrap();
    assert!(given.starts_with("Передала"), "{given}");
    assert_eq!(bench.agent_works().len(), 3, "no second work");
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), calls, "no model was asked");
    assert!(lock(&bench.chat.lines).len() == 1, "no question but the first");
    // Each decision is in the journal, with what was done with it.
    let acted: Vec<Option<String>> = [&plain.id, &named.id, &words.id].iter().map(|id| bench.row(id).acted).collect();
    assert_eq!(acted, [Some("default".into()), Some("acted".into()), Some("acted".into())]);
    assert_eq!(bench.row(&asked.id).outcome.as_deref(), Some("always"));
}

/// The owner's switch (stage 10): the full mode is per kind of pick, and only for kinds not ours. In it the sure pick
/// of the tickets is given to the agent at once, with no question; back in the careful mode it is asked again, and the
/// careful mode, the default, is not kept.
#[tokio::test]
async fn the_full_mode_is_switched_per_kind_and_gives_a_sure_pick_away_with_no_question() {
    let bench = bench();
    let careful = |kind| policy::KindMode { kind, mode: policy::Mode::Careful };
    assert_eq!(bench.dispatch.modes(&[]), [careful(CardKind::Agent)]);
    assert_eq!(
        bench.dispatch.set_mode(CardKind::Agent, policy::Mode::Full, None).unwrap(),
        policy::KindMode { kind: CardKind::Agent, mode: policy::Mode::Full }
    );
    assert_eq!(
        bench.dispatch.modes(&[CardKind::System, CardKind::Hands]),
        [policy::KindMode { kind: CardKind::Agent, mode: policy::Mode::Full }, careful(CardKind::System)],
        "the kinds picked are shown, ours never"
    );
    assert!(bench.dispatch.set_mode(CardKind::Hands, policy::Mode::Full, None).is_err(), "ours have no mode");

    let (tell, hints) = heard();
    let given = bench.dispatch.beside_now(said(TICKETS), Some("t1".into()), tell).await;
    assert_eq!((given.found.as_ref().unwrap().step, given.act), (ladder::Step::Model, Act::Go));
    assert_eq!(bench.agent_works().len(), 1, "given at once");
    assert!(lock(&hints)[0].contains("Do not start it again"), "{:?}", lock(&hints));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(lock(&bench.chat.lines).is_empty(), "no question");
    assert_eq!(bench.row(&given.id).acted.as_deref(), Some("acted"));

    bench.dispatch.set_mode(CardKind::Agent, policy::Mode::Careful, None).unwrap();
    assert!(bench.settings.get(&DISPATCH_MODE, None).unwrap_or_default().is_empty(), "the default is not kept");
    let (tell, _) = heard();
    let asked = bench.dispatch.beside_now(said(TICKETS), Some("t1".into()), tell).await;
    assert_eq!(asked.act, Act::Ask);
}

/// A batch in the background that names nobody: the question makes it wait, «Нет» gives it to Thinking. A timer's run
/// is never asked about: who set it decided then.
#[tokio::test]
async fn a_background_batch_waits_for_the_answer_and_a_timer_is_never_asked_about() {
    let bench = bench();
    let event = NewEvent::message("thread-t2", crate::inbox::sources::MCP, "person-p1", TICKETS);
    let id = bench.inbox.put(event).id().unwrap().to_string();
    bench.round().await;
    let waiting: Event = bench.inbox.get(&id).unwrap();
    assert_eq!(waiting.state, RowState::Waiting);
    let asked = Asked::of(&waiting).expect("the question rides on the event");
    assert!(!asked.live);
    until("the question in the chat", || !lock(&bench.chat.lines).is_empty()).await;
    bench.dispatch.answer(&asked.id, "no", &admin()).unwrap();
    bench.round().await;
    assert_eq!(*lock(&bench.thinking.0), [TICKETS.to_string()], "the default takes it");
    assert!(bench.agent_works().is_empty());
    assert_eq!(bench.row(&asked.id).outcome.as_deref(), Some("no"));

    let calls = bench.script.calls.load(Ordering::SeqCst);
    let mut timer = NewEvent::message("thread-t2", &crate::inbox::sources::timer("w1"), "person-p1", TICKETS);
    timer.kind = EventKind::Timer;
    bench.inbox.put(timer);
    bench.round().await;
    assert_eq!(lock(&bench.thinking.0).len(), 2, "Thinking, as when it was set");
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), calls, "no model for a timer's run");
}

/// Hand check 05.12: one phrase got «Это надолго. Поручить агенту?» above and the model's advice below it, and a
/// widget began beside it. Thinking's first word and its tools that begin something wait for the decision beside
/// them: the question is the turn's answer, and nothing begins while it waits. A phrase with nothing to decide waits
/// for nothing.
#[tokio::test]
async fn thinking_waits_for_the_decision_beside_it_and_the_question_is_the_answer() {
    let bench = bench();
    let gating = Arc::downgrade(&bench.dispatch);
    bench.talk.set_beside(Arc::new(move |device: &str| {
        let (gating, device) = (gating.clone(), device.to_string());
        Box::pin(async move { gating.upgrade().unwrap().gate(&device).await })
    }));
    let device = said("x").origin.device;
    assert_eq!(bench.talk.beside(&device).await, Beside::Free, "nothing decided on: at once");

    let (tell, hints) = heard();
    bench.dispatch.beside(said(TICKETS), Some("t1".into()), tell);
    // Asked before the decision: the answer waits for it.
    let beside = bench.talk.beside(&device).await;
    assert_eq!(beside, Beside::Asked("Агент может заняться этим в фоне и написать, когда закончит. Поручить?".into()));
    assert_eq!(lock(&hints).len(), 1, "Thinking's next round hears it too");

    // A short answer to us is not decided on: nothing to wait for, and the question is no longer this phrase's.
    let (tell, _) = heard();
    bench.dispatch.beside(said("ага"), Some("t1".into()), tell);
    assert_eq!(bench.talk.beside(&device).await, Beside::Free);
}

/// Hand check 05.12: «следи за ценой биткоина» got «Это надолго. Поручить агенту?». A watch is the home's own clock:
/// the model's pick of an agent for it is neither acted on nor asked about, and Thinking keeps it.
#[tokio::test]
async fn a_watch_is_never_asked_about() {
    let bench = bench();
    let (tell, hints) = heard();
    let decision = bench.dispatch.beside_now(said("следи за ценой биткоина"), Some("t1".into()), tell).await;
    assert_eq!((decision.found.is_none(), decision.act), (true, Act::Default));
    assert_eq!(bench.script.calls.load(Ordering::SeqCst), 1);
    assert!(lock(&hints).is_empty());
    assert_eq!(bench.dispatch.gate(&said("x").origin.device).await, Beside::Free);
}
