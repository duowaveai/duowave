//! One task over many runs, and what its doer knows of it (docs/plans/task-threads.md, section 4): two made-up agents,
//! the chat, and a short memory that holds what a test says was said.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use super::address::More;
use super::chat::Chat;
use super::handover::{Handed, Why};
use super::layer::TalkLayer;
use super::origin::{About, Activator, Origin, Shown, COMPUTER};
use super::place::Place;
use super::results::Results;
use super::results_tests::Disk;
use super::system::stand_in::StandIn;
use super::system::{Can, Start, SystemState};
use super::systems::{SystemExecutor, Systems};
use super::tasks::{Asked, Check, Page, TaskRow, TaskState, Tasks};
use super::threads::{NewMessage, Who};
use super::work_tools::Refusal;
use super::works::{made, Made, Work, WorkState};
use crate::core::events::EventBus;
use crate::core::identity::principal::user_principal;
use crate::core::identity::{Principal, Role};
use crate::dialog::llm::{AssistantTurn, LlmMessage};
use crate::dialog::{ShortMemory, TalkKey, TalkOf};
use crate::storage::Db;

/// The short memory: what was said in each talk, by its name, and the talks that read their lines again.
#[derive(Default)]
struct Said {
    turns: Mutex<HashMap<String, Vec<LlmMessage>>>,
    reread: Mutex<Vec<String>>,
}

impl Said {
    fn at(&self, of: TalkOf, asked: &str, answer: &str) {
        let mut turns = self.turns.lock().unwrap();
        let turns = turns.entry(of.name()).or_default();
        turns.push(LlmMessage::User(asked.into()));
        turns.push(LlmMessage::Assistant(AssistantTurn { content: answer.into(), ..AssistantTurn::default() }));
    }
}

impl ShortMemory for Said {
    fn hold(&self, _of: &TalkOf, _until: u64) {}
    fn so_far(&self, key: &TalkKey) -> Vec<LlmMessage> {
        self.turns.lock().unwrap().get(&key.of.name()).cloned().unwrap_or_default()
    }
    fn reread(&self, of: &TalkOf) {
        self.reread.lock().unwrap().push(of.name());
    }
}

pub(super) struct Bench {
    pub(super) talk: Arc<TalkLayer>,
    pub(super) chat: Arc<Chat>,
    pub(super) one: Arc<StandIn>,
    two: Arc<StandIn>,
    said: Arc<Said>,
    pub(super) dir: tempfile::TempDir,
    _keep: Arc<SystemExecutor>,
}

pub(super) fn admin() -> Principal {
    user_principal("p1", "Аня", Role::Admin, None)
}

/// Typed on the computer by the home's admin, in the chat.
pub(super) fn typed() -> Origin {
    Origin::computer(Activator::Text).of(&admin())
}

/// As the built-in agent: takes tasks with no folder, words on the way and after the end.
fn agent(id: &str) -> Arc<StandIn> {
    let can = Can {
        start: true,
        list: true,
        anywhere: true,
        takes: true,
        tell_now: true,
        tell_after: true,
        stop: true,
        result: true,
        ..Can::default()
    };
    Arc::new(StandIn::new(id, can))
}

pub(super) fn bench() -> Bench {
    let db = Arc::new(Db::memory());
    let events = EventBus::new();
    let talk = TalkLayer::new(Some(db.clone()), events.clone());
    let chat = Chat::new(db.clone(), events.clone(), talk.clone(), None);
    talk.set_chat(Arc::downgrade(&chat));
    let dir = tempfile::tempdir().unwrap();
    let results = Results::new(db.clone(), events, crate::files::History::new(db, Some(dir.path().into())));
    results.set_files(Arc::new(Disk(dir.path().to_path_buf())));
    talk.set_results(results);
    talk.set_marks(super::marks::Marks::new(talk.works().db().cloned().unwrap(), Some(dir.path().join("talk"))));
    let systems = Systems::new();
    let (one, two) = (agent("one"), agent("two"));
    systems.add(one.clone());
    systems.add(two.clone());
    let executor = SystemExecutor::new(&talk, &systems, false);
    let said = Arc::new(Said::default());
    let memory: Arc<dyn ShortMemory> = said.clone();
    talk.set_memory(&memory);
    Bench { talk, chat, one, two, said, dir, _keep: executor }
}

fn more(named: Option<&str>) -> More<'_> {
    More { named, ..More::by(Why::Sense) }
}

pub(super) async fn until(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{what}: never");
}

impl Bench {
    /// A task given in the chat, begun by its agent.
    pub(super) async fn task(&self, text: &str) -> Work {
        let origin = typed().in_thread(Some(self.chat.main_of(&admin()).unwrap().id));
        let handed = self.talk.give_to_agent(origin, text, None, None, Why::Sense, None, Default::default()).unwrap();
        self.begun(&handed.work.id).await
    }

    /// The run once its agent named it.
    pub(super) async fn begun(&self, id: &str) -> Work {
        let named = || {
            let work = self.talk.works().get(id)?;
            work.target.as_deref().is_some_and(|target| !target.contains('~')).then_some(work)
        };
        until("the agent began it", || named().is_some()).await;
        named().unwrap()
    }

    /// The run ends at its agent with these words.
    pub(super) async fn end(&self, agent: &StandIn, work: &Work, words: &str) {
        let id = work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
        agent.end(&id, SystemState::Ready, words);
        until("it ended", || self.talk.works().get(&work.id).is_some_and(|work| work.ended())).await;
    }

    /// Said inside a task.
    async fn inside(&self, task: &str, text: &str, named: Option<&str>) -> Result<Handed, Refusal> {
        let origin = typed().in_task(Some(task.to_string()));
        self.talk.go_on_in(origin, task, text, more(named)).await
    }

    fn state(&self, id: &str) -> WorkState {
        self.talk.works().get(id).unwrap().state
    }

    /// A run leaves a page with these words.
    fn leaves(&self, work: &Work, name: &str, text: &str) {
        self.leaves_at(work, &format!("files/work/{}/{name}", work.id), text);
    }

    pub(super) fn leaves_at(&self, work: &Work, address: &str, text: &str) {
        let file = self.dir.path().join(address);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        let title = super::results::name_in(address).to_string();
        let thing = Made { kind: made::FILE.into(), id: address.into(), title, at: crate::utils::time::now_ms() };
        let work = self.talk.works().made(&work.id, thing.clone()).unwrap();
        self.talk.results().unwrap().made(&work, &thing);
    }

    /// The page of tasks this person sees.
    fn page(&self, who: &Principal, asked: &Asked) -> Page {
        Tasks::new(&self.talk, who).unwrap().page(asked)
    }

    fn row(&self, who: &Principal, task: &str) -> Option<TaskRow> {
        Tasks::new(&self.talk, who).unwrap().one(task).map(|whole| whole.row)
    }

    /// A phrase said in the task's own talk.
    fn says(&self, task: &str, who: Who, text: &str) {
        let thread = self.chat.thread_of_task(task).unwrap();
        assert!(self.chat.keep(NewMessage {
            thread: thread.id,
            at: crate::utils::time::now_ms(),
            who: Some(who),
            text: text.into(),
            task: Some(task.to_string()),
            side: true,
            ..NewMessage::default()
        }));
    }

    /// The last start an agent got, once there are `n`.
    async fn start(&self, agent: &StandIn, n: usize) -> Start {
        until("the start", || agent.starts().len() >= n).await;
        agent.starts().last().cloned().unwrap()
    }
}

/// Finding 24 of the hand checks of 26.12: words said in the talk of a session its system only watches are told why
/// they have no way to it, and nobody makes a task of them; an agent the person names takes them.
#[tokio::test]
async fn words_in_the_talk_of_a_session_not_heard_are_told_why_and_go_to_nobody() {
    let bench = bench();
    let session = bench.one.begin_watched("tes-d3");
    let of = || bench.talk.works().of_target(super::systems::SYSTEM_EXECUTOR, &format!("one/{session}"));
    until("the session is a work", || of().is_some()).await;
    let task = of().unwrap().task;
    let text = "сделай ещё 2 подобных файла";
    let refused = bench.inside(&task, text, None).await;
    assert!(matches!(&refused, Err(Refusal::Said(why)) if why == "Этот сеанс не слышит DuoWave."), "refused with why");
    assert!(bench.one.starts().is_empty() && bench.two.starts().is_empty(), "nobody else took it");
    assert_eq!(bench.talk.unheard_in(&task, None).map(|(work, _)| work.id), of().map(|work| work.id));
    let given = bench.inside(&task, text, Some("two")).await.unwrap();
    assert_eq!(given.work.system.as_deref(), Some("two"), "the agent named has it");
}

/// Finding 25 of the same: a session no hook tells of waits for its person and goes on by its list alone, and the
/// words of the wait do not stay.
#[tokio::test]
async fn a_listed_session_s_wait_is_told_and_its_words_go_with_it() {
    let bench = bench();
    let session = bench.one.begin_watched("tes-d3");
    let of = || bench.talk.works().of_target(super::systems::SYSTEM_EXECUTOR, &format!("one/{session}"));
    until("the session is a work", || of().is_some()).await;
    let executor = bench.talk.systems().unwrap();
    let step = || bench.talk.work_notes(&of().unwrap()).step;
    bench.one.lists(&session, SystemState::WaitsPerson, Some("Ждёт вашего ответа в терминале."));
    executor.poll().await;
    assert_eq!(step().as_deref(), Some("Ждёт вашего ответа в терминале."));
    bench.one.lists(&session, SystemState::Working, None);
    executor.poll().await;
    assert_eq!(step(), None);
    bench.one.lists(&session, SystemState::WaitsPerson, Some("Ждёт вашего ответа в терминале."));
    executor.poll().await;
    bench.one.lists(&session, SystemState::Ready, None);
    executor.poll().await;
    until("it ended", || of().is_some_and(|work| work.ended())).await;
    let line = of().unwrap().result.map(|result| result.line).unwrap_or_default();
    assert!(!line.contains("Ждёт вашего ответа"), "a wait is no result: {line}");
}

/// A file sent with words for a run that waits goes to it with them (docs/plans/chat-attach.md, section 9).
#[tokio::test]
async fn a_file_sent_to_a_run_that_waits_stands_in_its_task() {
    use super::attach::{AttachedFile, Content, Kind};
    let bench = bench();
    let first = bench.task("сделай страницу о поездке").await;
    let next = bench.inside(&first.task, "проверь тексты", Some("two")).await.unwrap().work.id;
    let origin = Origin { turn: Some("with-a-file".into()), ..typed().in_task(Some(first.task.clone())) };
    bench.talk.works().phrase_said(&origin, "и вот этот файл");
    let path = bench.dir.path().join("Chat/план.md");
    bench.talk.attached(
        &origin,
        &[AttachedFile {
            id: "a-1".into(),
            name: "план.md".into(),
            place: "Chat/план.md".into(),
            address: "files/home/Chat/план.md".into(),
            path: path.clone(),
            size: 4,
            kind: Kind::Other,
            content: Content::Text("план".into()),
        }],
    );
    bench.talk.go_on_in(origin, &first.task, "и вот этот файл", more(Some("two"))).await.unwrap();
    assert_eq!(bench.state(&next), WorkState::Queued);

    bench.end(&bench.one, &first, "Страница готова.").await;
    let start = bench.start(&bench.two, 1).await;
    assert!(start.task.contains("и вот этот файл"), "{}", start.task);
    assert!(start.task.contains(&path.display().to_string()), "{}", start.task);
}

/// Words said inside a task whose run goes are that run's; after its end they begin its next run, by the same agent,
/// from its own last talk, and both are one task.
#[tokio::test]
async fn more_work_on_a_task_is_the_same_task_by_the_same_agent() {
    let bench = bench();
    let first = bench.task("найди отели в Лиссабоне").await;
    assert_eq!(first.task, first.id, "the first run names the task");
    let reader = admin();
    let mut tasks = Tasks::new(&bench.talk, &reader).unwrap();
    let whole = tasks.one(&first.task).unwrap();
    let at_home = bench.talk.agent_at_home("one").unwrap().kind;
    assert_eq!((whole.row.agent.kind, whole.row.agent.place), ("agent", Some(at_home)));
    let runs = tasks.runs(&whole.runs);
    assert_eq!(runs[0].place, Some(at_home), "a screen names the home's own agent in its own words");
    let handed = bench.inside(&first.task, "только с завтраком", None).await.unwrap();
    assert!(!handed.began && handed.work.id == first.id, "the words go into the run that goes");
    let told = first.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    until("told", || !bench.one.told(&told).is_empty()).await;
    assert_eq!(bench.one.told(&told), ["только с завтраком"]);

    bench.end(&bench.one, &first, "Нашла три отеля.").await;
    // Long after the end: `go_on_with` would begin a new task here.
    bench.talk.works().rewrite(&first.id, |work| work.ended_at = Some(1_000));
    let handed = bench.inside(&first.task, "добавь цены", None).await.unwrap();
    assert!(handed.began);
    let second = bench.begun(&handed.work.id).await;
    assert_eq!((second.task.as_str(), second.system.as_deref()), (first.id.as_str(), Some("one")));
    assert_eq!(second.from_work.as_deref(), Some(first.id.as_str()));
    let start = bench.start(&bench.one, 2).await;
    assert_eq!(start.after.as_deref(), Some(told.as_str()), "it goes on from its own last run");
    assert_eq!(start.task, "добавь цены");
    let whole = start.memory.talk.expect("for an agent that lost it");
    assert!(whole.contains("Нашла три отеля."), "{whole}");
    // A follow-up of a follow-up has the first run's task.
    bench.end(&bench.one, &second, "Добавила цены.").await;
    let third = bench.inside(&first.task, "и карту", None).await.unwrap().work;
    assert_eq!(third.task, first.id);
    assert_eq!(bench.talk.works().in_task(&first.id).len(), 3);
}

/// The model that sent the words into a task that goes wrote what the person is told of it: they hear that, not a ready
/// line (the owner's word of 25.12). With another task going beside it, the line names this one.
#[tokio::test]
async fn words_into_a_going_task_are_answered_by_the_model_that_sent_them() {
    let bench = bench();
    let first = bench.task("найди отели в Лиссабоне").await;
    let says = async |text: &str, says: &str| {
        let origin = typed().in_task(Some(first.task.clone()));
        let more = More { says: Some(says), ..more(None) };
        bench.talk.go_on_in(origin, &first.task, text, more).await.unwrap()
    };
    let handed = says("и сколько стоит завтрак", "Посмотрю и завтраки, чуть позже").await;
    assert_eq!((handed.said.as_str(), handed.began), ("Посмотрю и завтраки, чуть позже.", false));
    assert_eq!(handed.work.id, first.id, "the words are in the run that goes");

    bench.task("найди билеты в Лиссабон").await;
    let handed = says("и у моря", "Посмотрю те, что у моря, чуть позже.").await;
    assert!(super::taken::tests::names(&handed.said, &first.title), "{}", handed.said);
}

/// A task has one run at a time: another agent named takes the next one once this one ends, and is told the task's
/// talk, for it holds nothing of it. The first agent called back hears what came between.
#[tokio::test]
async fn another_agent_waits_for_the_run_that_goes_and_is_told_the_task() {
    let bench = bench();
    let first = bench.task("сделай страницу о поездке").await;
    bench.said.at(TalkOf::Task(first.task.clone()), "сделай страницу о поездке", "Передаю агенту.");
    let handed = bench.inside(&first.task, "проверь тексты", Some("two")).await.unwrap();
    let next = handed.work.id.clone();
    assert!(handed.began);
    assert_eq!(bench.state(&next), WorkState::Queued, "it waits");
    assert!(super::taken::tests::waits(&handed.said, "Проверь тексты"), "{}", handed.said);
    assert!(bench.two.starts().is_empty());

    // Words for the run that waits are read when it begins.
    let added = bench.inside(&first.task, "и заголовки", Some("two")).await.unwrap();
    assert_eq!((added.work.id.as_str(), added.began), (next.as_str(), false));

    bench.end(&bench.one, &first, "Страница готова.").await;
    let start = bench.start(&bench.two, 1).await;
    assert!(start.task.starts_with("проверь тексты") && start.task.contains("и заголовки"), "{}", start.task);
    assert_eq!(start.after, None, "it made no run of this task");
    let whole = start.memory.talk.unwrap();
    assert!(whole.contains("Person: сделай страницу о поездке") && whole.contains("Страница готова."), "{whole}");
    assert!(start.memory.since.is_none());
    let second = bench.begun(&next).await;
    assert!(second.unread().is_empty(), "read with the start");
    bench.end(&bench.two, &second, "Исправила две ошибки.").await;

    let handed = bench.inside(&first.task, "сделай заголовок крупнее", Some("one")).await.unwrap();
    assert!(handed.began);
    let start = bench.start(&bench.one, 2).await;
    assert!(start.after.is_some(), "its own last run");
    let since = start.memory.since.unwrap();
    assert!(since.contains("Another agent worked on this task") && since.contains("Исправила две ошибки."), "{since}");
}

/// The agent that made the last run is gone: the home's agent goes on with the task.
#[tokio::test]
async fn an_agent_that_is_gone_gives_way() {
    let bench = bench();
    let first = bench.task("собери список покупок").await;
    bench.end(&bench.one, &first, "Готово.").await;
    bench.one.away.store(true, std::sync::atomic::Ordering::Relaxed);
    let next = bench.inside(&first.task, "добавь молоко", None).await.unwrap().work;
    assert_eq!((next.system.as_deref(), next.task.as_str()), (Some("two"), first.id.as_str()));
}

/// What was said in the chat just before a task goes with it, once: a next run has the task's own talk.
#[tokio::test]
async fn a_task_is_told_what_was_said_just_before_it() {
    let bench = bench();
    bench.said.at(TalkOf::Person("p1".into()), "какие музеи есть в Лиссабоне", "Музей плитки и Гюльбенкян.");
    bench.said.at(TalkOf::Project("t-else".into()), "секрет проекта", "Хорошо.");
    let first = bench.task("оформи это страницей").await;
    let start = bench.start(&bench.one, 1).await;
    let before = start.memory.before.expect("the chat's words");
    assert_eq!(before, "Person: какие музеи есть в Лиссабоне\nDuoWave: Музей плитки и Гюльбенкян.");
    assert!(start.memory.talk.is_none() && start.memory.since.is_none(), "a task that begins has no talk of its own");
    bench.end(&bench.one, &first, "Страница готова.").await;
    bench.inside(&first.task, "добавь карту", None).await.unwrap();
    let start = bench.start(&bench.one, 2).await;
    assert_eq!(start.memory.before, None, "said inside the task: its own talk is what came before");
}

/// In a project the face and a new task's agent are told by name what was made there; the agent is told of the other
/// tasks' things only, and of no other project's.
#[tokio::test]
async fn a_project_names_what_its_tasks_made() {
    let bench = bench();
    let now = crate::utils::time::now_ms();
    let folder = Some("Projects/Поездка");
    let trip = super::threads::create_project(bench.chat.db(), "p1", "Поездка", folder, now).unwrap();
    let other = bench.chat.create_project(&admin(), "Ремонт").unwrap();
    let give = async |thread: &str, text: &str| {
        let origin = typed().in_thread(Some(thread.to_string()));
        let handed = bench.talk.give_to_agent(origin, text, None, None, Why::Sense, None, Default::default()).unwrap();
        bench.begun(&handed.work.id).await
    };
    let hotels = give(&trip.id, "сравни отели").await;
    assert_eq!(bench.start(&bench.one, 1).await.project.unwrap().made, Vec::<String>::new());
    bench.leaves_at(&hotels, "files/project/Поездка/hotels.md", "# Отели");
    bench.leaves(&hotels, "map.html", "<title>Карта</title>");
    bench.end(&bench.one, &hotels, "Сравнила.").await;
    let paint = give(&other.id, "подбери краску").await;
    bench.leaves(&paint, "paint.md", "# Краска");
    bench.end(&bench.one, &paint, "Подобрала.").await;

    let museums = give(&trip.id, "найди музеи рядом с отелем").await;
    let made = bench.start(&bench.one, 3).await.project.unwrap().made;
    let results = bench.talk.results().unwrap();
    let kept = results.of_task(&hotels.task);
    let id = |title: &str| kept.iter().find(|kept| kept.title == title).unwrap().id.clone();
    let mut told = made.clone();
    told.sort();
    let mut wanted = vec![
        format!("«hotels», file, version 1, hotels.md in its folder [results:{}]", id("hotels")),
        format!("«Карта», page, version 1 [results:{}]", id("Карта")),
    ];
    wanted.sort();
    assert_eq!(told, wanted);
    bench.leaves(&museums, "museums.md", "# Музеи");
    bench.end(&bench.one, &museums, "Нашла музеи.").await;

    // The next run of the same task: its own things are in its memory, not in this list.
    let inside = typed().in_thread(Some(trip.id.clone())).in_task(Some(museums.task.clone()));
    bench.talk.go_on_in(inside, &museums.task, "добавь часы", more(None)).await.unwrap();
    let next = bench.start(&bench.one, 4).await.project.unwrap().made;
    assert_eq!(next, made);

    let picture = bench.talk.recent_in(&TalkOf::Project(trip.id), COMPUTER, super::recent::Reader::Face);
    let head = picture.lines().find(|line| line.contains("inside the project «Поездка»")).unwrap();
    assert!(head.contains("What was made in it, the newest first: results:r-"), "{head}");
    assert!(head.contains("«museums»") && head.contains("«hotels»") && !head.contains("paint"), "{head}");
}

/// «Передать агенту» under a quick answer: the phrase it answered goes to the task's agent, the words are written once,
/// and the agent hears of the other questions the quick model answered.
#[tokio::test]
async fn a_quick_answer_is_given_to_the_tasks_agent() {
    let bench = bench();
    let first = bench.task("сделай страницу о поездке").await;
    bench.end(&bench.one, &first, "Страница готова, четыре раздела.").await;
    let thread = bench.chat.thread_of_task(&first.task).unwrap();
    let line = |who: Who, text: &str, request: &str| {
        bench.chat.keep(NewMessage {
            thread: thread.id.clone(),
            at: crate::utils::time::now_ms() + 1,
            who: Some(who),
            text: text.into(),
            request: Some(request.into()),
            task: Some(first.task.clone()),
            side: true,
            ..NewMessage::default()
        });
    };
    line(Who::Person, "а сколько там разделов", "r1");
    line(Who::Character, "Четыре.", "r1");
    line(Who::Person, "проверь ссылки", "r2");
    line(Who::Character, "Ссылки обычно проверяют вручную.", "r2");
    let lines = bench.chat.lines_of_task(&first.task, None, 20).unwrap();
    let answer = lines.iter().find(|line| line.text.starts_with("Ссылки обычно")).unwrap().id;

    let (said, work) = bench.talk.give_answered(typed(), &first.task, answer).await.unwrap();
    assert!(!said.is_empty());
    let next = bench.talk.works().get(&work).unwrap();
    assert_eq!((next.task.as_str(), next.brief.as_str()), (first.task.as_str(), "проверь ссылки"));
    let start = bench.start(&bench.one, 2).await;
    let since = start.memory.since.unwrap();
    assert!(since.contains("Person: а сколько там разделов\nDuoWave: Четыре."), "{since}");
    let lines = bench.chat.lines_of_task(&first.task, None, 20).unwrap();
    assert_eq!(lines.iter().filter(|line| line.text == "проверь ссылки").count(), 1, "said once");
    let begun = lines.iter().find(|line| line.card.as_ref().is_some_and(|card| card["work"] == json!(work))).unwrap();
    assert!(begun.side && begun.who == Who::Character, "the answer stands in the task: {begun:?}");
    assert!(matches!(bench.talk.give_answered(typed(), &first.task, 999_999).await, Err(Refusal::NoText)));
}

/// «Сделать задачей» on an answer of the chat: the phrase behind it begins a task of its own, with the file it carried
/// and the talk it was said in. Both are the task's first lines, and the chat gets the task's row under them.
#[tokio::test]
async fn a_line_of_the_chat_becomes_a_task() {
    let bench = bench();
    bench.chat.set_files(Arc::new(Disk(bench.dir.path().to_path_buf())));
    let address = "files/home/Chat/смета.csv";
    let file = bench.dir.path().join(address);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "билеты,300").unwrap();
    let chat = bench.chat.main_of(&admin()).unwrap();
    let now = crate::utils::time::now_ms();
    let minute = 60_000;
    let says = |ago: u64, who: Who, text: &str, request: &str, files: bool| {
        assert!(bench.chat.keep(NewMessage {
            thread: chat.id.clone(),
            at: now - ago * minute,
            who: Some(who),
            text: text.into(),
            request: Some(request.into()),
            card: files.then(|| json!({ "kind": "files", "files": [{ "name": "смета.csv", "address": address }] })),
            ..NewMessage::default()
        }));
    };
    says(200, Who::Person, "купи хлеб", "r0", false);
    says(200, Who::Character, "Записала.", "r0", false);
    says(60, Who::Person, "в марте едем в Лиссабон", "r1", false);
    says(60, Who::Character, "Хорошее время.", "r1", false);
    says(50, Who::Person, "собери смету поездки", "r2", true);
    says(50, Who::Character, "Примерно тысяча евро.", "r2", false);
    says(2, Who::Person, "какая сейчас погода", "r3", false);
    says(2, Who::Character, "Солнечно.", "r3", false);
    bench.said.at(TalkOf::Person("p1".into()), "какая сейчас погода", "Солнечно.");
    let lines = || bench.chat.lines(std::slice::from_ref(&chat.id), None, 20).unwrap();
    let line = |text: &str| lines().into_iter().find(|line| line.text == text).unwrap().id;

    let answer = line("Примерно тысяча евро.");
    let (said, task) = bench.talk.task_of_line(typed(), &admin(), answer).unwrap();
    let start = bench.start(&bench.one, 1).await;
    assert!(start.task.starts_with("собери смету поездки"), "{}", start.task);
    let copy = bench.dir.path().join("files/home/Agent/Chat/смета.csv");
    let slashed = |text: &str| text.replace('\\', "/");
    let named = slashed(&start.task).contains(&slashed(&copy.to_string_lossy()));
    assert!(named, "its own file, as a copy to change: {}", start.task);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "билеты,300");
    assert_eq!(
        start.memory.before.unwrap(),
        "Person: в марте едем в Лиссабон\nDuoWave: Хорошее время.\n\
         Person: собери смету поездки\nDuoWave: Примерно тысяча евро.",
        "the talk it was said in, not the one that goes now and not the one before it"
    );
    let of_task: Vec<String> =
        bench.chat.lines_of_task(&task, None, 20).unwrap().into_iter().map(|line| line.text).collect();
    assert_eq!(of_task, ["собери смету поездки", "Примерно тысяча евро.", said.as_str()]);
    let last = lines().pop().unwrap();
    assert_eq!((last.text.as_str(), last.side, last.task.as_deref()), (said.as_str(), false, Some(task.as_str())));
    assert_eq!(last.card.unwrap()["work"], json!(task));
    assert_eq!(lines().iter().filter(|line| line.text == "собери смету поездки").count(), 1, "written once");
    crate::course::flush(bench.chat.db());
    let filter = crate::course::Filter { kinds: vec![crate::course::kinds::PICK.into()], ..Default::default() };
    let picks = crate::course::read(bench.chat.db(), &filter).unwrap();
    let pick = &picks.last().unwrap().event;
    assert_eq!((pick.field("by"), pick.field("to")), (Some("tap"), Some("new")));

    // A phrase that is a task's already begins one more, and stays where it stands.
    let (_, other) = bench.talk.task_of_line(typed(), &admin(), line("собери смету поездки")).unwrap();
    assert_ne!(other, task);
    assert_eq!(bench.chat.lines_of_task(&other, None, 20).unwrap().len(), 1, "its row in the chat");
    // Another person's chat is not there for them, and a line that answers nobody has no phrase.
    let stranger = user_principal("p2", "Боря", Role::Admin, None);
    let refused = |who: &Principal, line: i64| bench.talk.task_of_line(typed(), who, line).unwrap_err();
    assert!(matches!(refused(&stranger, answer), Refusal::NoText));
    assert!(matches!(refused(&admin(), last.id), Refusal::NoText));
}

/// «Поручить задачу»: a new task in the chat chosen, by the agent chosen, with its words in that chat as said there. It
/// goes on with nothing said in the chat before.
#[tokio::test]
async fn a_task_is_given_on_the_page_of_tasks() {
    let bench = bench();
    let trip = bench.chat.create_project(&admin(), "Поездка").unwrap();
    bench.said.at(TalkOf::Project(trip.id.clone()), "а что с погодой", "Солнечно.");
    let origin = || typed().in_thread(Some(trip.id.clone()));
    let (said, task) = bench.talk.new_task(origin(), " найди отели ", Some("two"), &[]).unwrap();
    let start = bench.start(&bench.two, 1).await;
    assert_eq!((start.task.as_str(), start.memory.before), ("найди отели", None));
    let lines = bench.chat.lines(std::slice::from_ref(&trip.id), None, 20).unwrap();
    let lines: Vec<_> = lines.iter().map(|line| (line.who, line.text.as_str(), line.task.as_deref())).collect();
    let task = Some(task.as_str());
    assert_eq!(lines, [(Who::Person, "найди отели", task), (Who::Character, said.as_str(), task)]);
    let page = bench.page(&admin(), &Asked { project: Some(trip.id.clone()), limit: 10, ..Asked::default() });
    assert_eq!(page.tasks.len(), 1);
    assert!(matches!(bench.talk.new_task(origin(), "  ", None, &[]), Err(Refusal::NoText)));
    let member = Origin::computer(Activator::Text).of(&user_principal("p3", "Вера", Role::Member, None));
    assert!(matches!(bench.talk.new_task(member, "найди отели", None, &[]), Err(Refusal::Said(_))));
}

/// The words of a task's page go to its run and stand in its talk, once, with the answer; the chat's own column has
/// none of them.
#[tokio::test]
async fn words_from_the_tasks_page_stand_in_its_talk() {
    let bench = bench();
    let first = bench.task("сделай страницу о поездке").await;
    let thread = bench.chat.thread_of_task(&first.task).unwrap();
    let origin = typed().in_thread(Some(thread.id)).in_task(Some(first.task.clone()));
    let said = bench.talk.add_written(origin, &first, "крупнее заголовок").await.unwrap();
    let lines = bench.chat.lines_of_task(&first.task, None, 20).unwrap();
    let mine: Vec<_> = lines.iter().filter(|line| line.side).collect();
    assert_eq!(mine.len(), 2, "{lines:?}");
    assert_eq!((mine[0].text.as_str(), mine[1].text.as_str()), ("крупнее заголовок", said.as_str()));
    assert!(bench.said.reread.lock().unwrap().is_empty(), "said in the task itself: it knows");

    // Answered at its card in the chat: the task's own memory reads its lines again.
    bench.chat.card_reply(&typed(), &first, "и карту", "Передала.", None);
    assert_eq!(bench.said.reread.lock().unwrap().as_slice(), [TalkOf::Task(first.task.clone()).name()]);
}

/// An answer pressed on a question of a task stands in its talk as the person's own words, whichever way it is given: an
/// option, words written into the question's field, a plain «Да». One that was not taken leaves no line.
#[tokio::test]
async fn an_answer_pressed_on_a_question_stands_in_the_tasks_talk() {
    use super::ready::Answer;
    use super::system::{Expects, Reply};
    let bench = bench();
    let work = bench.task("найди отели в Лиссабоне").await;
    let id = work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    let asks = |expects: Expects| {
        bench.one.ask_own(&id, "Какой взять?", expects);
        let waits = || bench.talk.works().get(&work.id).unwrap().question.is_some_and(|question| question.waits());
        until("it asks", waits)
    };
    let said = || {
        let lines = bench.chat.lines_of_task(&work.task, None, 50).unwrap();
        lines.into_iter().filter(|line| line.who == Who::Person).map(|line| (line.text, line.side)).collect::<Vec<_>>()
    };
    let options = || Expects::Choice { options: vec!["У реки".into(), "В центре".into()] };
    asks(options()).await;
    bench.talk.reply_work(typed(), &work.id, Reply::Choice(9)).await;
    assert!(said().is_empty(), "no such option");
    bench.talk.reply_work(typed(), &work.id, Reply::Choice(1)).await.unwrap();
    asks(Expects::Free).await;
    bench.talk.reply_work(typed(), &work.id, Reply::Free("до ста евро".into())).await.unwrap();
    asks(Expects::YesNo).await;
    bench.talk.answer_work(typed(), &work.id, Answer::Yes).await.unwrap();
    assert_eq!(said(), [("В центре".into(), true), ("до ста евро".into(), true), ("Да".into(), true)]);
    let column = bench.chat.lines(&[bench.chat.main_of(&admin()).unwrap().id], None, 50).unwrap();
    assert!(column.iter().all(|line| line.who != Who::Person), "the chat has none of them: {column:?}");
}

/// The line of a task that asks is the question alone: its row says beside it that somebody waits and whose task it is,
/// and what a narrow row cuts off is the question's end. The chat's line keeps the question as the voice says it.
#[tokio::test]
async fn a_task_that_asks_has_the_question_alone_as_its_line() {
    use super::system::Expects;
    let bench = bench();
    let work = bench.task("найди отели в Лиссабоне").await;
    let id = work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    let asked = || bench.talk.works().get(&work.id).unwrap().question.unwrap();
    let line = || bench.row(&admin(), &work.task).unwrap().line.unwrap();
    let who = "Stand-in one спрашивает:";

    bench.one.ask_own(&id, "Какой взять?", Expects::Choice { options: vec!["У реки".into(), "В центре".into()] });
    until("a choice", || bench.talk.works().get(&work.id).unwrap().question.is_some()).await;
    assert_eq!((line(), asked().text), ("Какой взять?".into(), format!("{who} Какой взять?")));

    // A step to allow: whether to is what the state and the buttons ask.
    bench.one.ask(&id, "Bash: npm test", false);
    until("a step", || asked().text.contains("npm test")).await;
    assert_eq!((line(), asked().text), ("Bash: npm test".into(), format!("{who} Bash: npm test. Разрешить?")));

    // With a sheet: its head, none of the words for the voice.
    bench.one.ask_step(&id, "npm publish", Duration::from_secs(300));
    until("a sheet", || asked().sheet.is_some()).await;
    let head = asked().sheet.unwrap()["head"].as_str().unwrap().trim_end_matches('.').to_string();
    assert!(line() == head && asked().text.starts_with(&head) && asked().text != head, "{}", asked().text);

    // One an earlier version wrote down has no such words apart.
    let earlier = |work: &mut Work| {
        let text = "Stand-in one спрашивает: Какой взять?".into();
        work.question = Some(super::works::Question::new(text, u64::MAX, super::asked::Kind::Question));
    };
    bench.talk.works().rewrite(&work.id, earlier);
    assert_eq!(line(), format!("{who} Какой взять?"));
}

/// How long a step took is known when it was ticked off alone: of several at once nobody can say.
#[tokio::test]
async fn steps_ticked_off_together_do_not_say_how_long_each_took() {
    use super::plans::{EntryState, PlanEntry, PlanFrom};
    let bench = bench();
    let work = bench.task("найди отели в Лиссабоне").await;
    bench.talk.works().rewrite(&work.id, |work| work.started_at -= 60_000);
    for done in [1, 3] {
        let state = |at: usize| if at < done { EntryState::Done } else { EntryState::Pending };
        let names = ["Найти", "Сравнить", "Записать"].iter().enumerate();
        let entries = names.map(|(at, text)| PlanEntry::new(*text, state(at))).collect();
        bench.talk.plan_set(&work.id, entries, None, PlanFrom::Native).unwrap();
    }
    let runs = bench.talk.works().in_task(&work.task);
    let steps = super::tasks::steps_of(bench.chat.db(), &runs, 0, None);
    assert_eq!(steps.iter().map(|step| step.text.as_str()).collect::<Vec<_>>(), ["Найти", "Сравнить", "Записать"]);
    assert!(steps[0].took >= 60_000 && steps[1].took == 0 && steps[2].took == 0, "{steps:?}");
}

/// A step's time is the time its run was worked at: not the wait for an answer, a pause, or the hub's own stop.
#[tokio::test]
async fn a_steps_time_is_without_the_time_its_run_stood() {
    use crate::course::{self, kinds, Event, How};
    let bench = bench();
    let work = bench.task("найди отели в Лиссабоне").await;
    let db = bench.chat.db();
    course::flush(db);
    let start = work.started_at + 1_000_000;
    bench.talk.works().rewrite(&work.id, |work| work.started_at = start);
    let plan = |states: [&str; 2]| {
        let entries =
            ["Найти", "Сравнить"].iter().zip(states).map(|(text, state)| json!({ "text": text, "state": state }));
        json!({ "from": "tool", "entries": entries.collect::<Vec<_>>() })
    };
    let told = [
        (0, kinds::WORK_PLAN, plan(["working", "pending"])),
        (5, kinds::WORK_PLAN, plan(["done", "working"])),
        // A question, the hub's stop while it waits, the yes to it, and the plan set anew.
        (7, kinds::WORK_QUESTION, json!({ "gate": "command" })),
        (10, kinds::WORK_STATE, json!({ "change": "paused", "from": "working:stop" })),
        (100, kinds::WORK_ANSWER, json!({ "change": "answered", "reply": "yes" })),
        (100, kinds::WORK_STATE, json!({ "change": "resumed", "from": "working:stop" })),
        (101, kinds::WORK_PLAN, plan(["done", "pending"])),
        (102, kinds::WORK_PLAN, plan(["done", "working"])),
        // Words on the way, and a pause.
        (103, kinds::WORK_ANSWER, json!({})),
        (104, kinds::WORK_STATE, json!({ "change": "paused", "from": "working" })),
        (204, kinds::WORK_STATE, json!({ "change": "resumed", "from": "working" })),
        (207, kinds::WORK_PLAN, plan(["done", "done"])),
    ];
    for (second, kind, data) in told {
        let event = Event::new(course::NONE, kind, course::HOUSEHOLD, How::Seen).work(work.id.clone()).data(data);
        db.course().write(Event { at: start + second * 1_000, ..event });
    }
    let runs = bench.talk.works().in_task(&work.task);
    let steps = super::tasks::steps_of(db, &runs, 0, None);
    let took = steps.iter().map(|step| (step.text.as_str(), step.took)).collect::<Vec<_>>();
    assert_eq!(took, [("Найти", 5_000), ("Сравнить", 2_000 + 4_000 + 3_000)]);
}

/// A task has one name whatever run stands for it: a project made of it takes that name, and so do its cards and what is
/// said of it.
#[tokio::test]
async fn a_task_is_called_by_its_own_name() {
    let bench = bench();
    let first = bench.task("найди отели в Лиссабоне").await;
    bench.end(&bench.one, &first, "Нашла три отеля.").await;
    let next = bench.inside(&first.id, "добавь одиннадцатый день", None).await.unwrap().work;
    let next = bench.begun(&next.id).await;
    assert_ne!(next.title, first.title);
    assert_eq!(bench.talk.work_notes(&next).name, first.title);
    let stopped = bench.talk.act_by_button(&typed(), "stop", &next.id).await.unwrap();
    assert_eq!(stopped, format!("Остановлено: {}.", first.title));
    until("it stopped", || !bench.talk.works().get(&next.id).unwrap().going()).await;
    assert_eq!(bench.chat.promote(&admin(), &next.id).unwrap().title, first.title);
}

/// «Стоп», «продолжай» and «как там» inside a task mean its run, whatever else goes on the device; typed with nothing
/// to act on there, they touch nothing outside it, and said aloud they mean what they mean at the device.
#[tokio::test]
async fn an_act_inside_a_task_means_its_own_run() {
    use super::focus::Spot;
    use super::windows::Channel;
    use crate::sense::{Act, Pick};
    let bench = bench();
    let mine = bench.task("сделай страницу о поездке").await;
    let other = bench.task("найди рецепт плова").await;
    let at = |channel: Channel| Spot { task: Some(&mine.task), ..Spot::at("computer", channel) };
    for channel in [Channel::Typed, Channel::Voice] {
        let meant = bench.talk.meant(at(channel), Some(Act::Cancel));
        assert!(matches!(&meant, Pick::Near(work) if work.id == mine.id), "{meant:?}");
    }
    let origin = typed().in_task(Some(mine.task.clone()));
    let said = bench.talk.act(&origin, "stop", None).await.unwrap();
    assert!(!said.contains('?'), "no «какую?»: {said}");
    until("it stopped", || !bench.talk.works().get(&mine.id).unwrap().going()).await;
    assert!(bench.talk.works().get(&other.id).unwrap().going(), "the other goes on");

    // Nothing left to stop in it.
    bench.talk.works().update(&mine.id, |work| work.state = WorkState::Stopped);
    assert!(matches!(bench.talk.meant(at(Channel::Typed), Some(Act::Cancel)), Pick::None));
    let aloud = bench.talk.meant(at(Channel::Voice), Some(Act::Cancel));
    assert!(matches!(&aloud, Pick::Near(work) | Pick::Only(work) if work.id == other.id), "{aloud:?}");
}

fn boris(role: Role) -> Principal {
    user_principal("p2", "Борис", role, None)
}

fn first_page() -> Asked {
    Asked { limit: 40, ..Asked::default() }
}

/// A task is one row whatever runs it had: its name is the first one's, its state and its line the last one's.
#[tokio::test]
async fn a_task_is_one_row_with_its_results_and_its_talk() {
    let bench = bench();
    let first = bench.task("найди отели в Лиссабоне").await;
    let row = bench.row(&admin(), &first.id).unwrap();
    assert_eq!((row.state, row.work.as_str(), row.made, row.fresh), (TaskState::Going, first.id.as_str(), 0, false));
    assert!(row.can.stop && !row.can.again && row.talk && row.project.is_none(), "{row:?}");

    // What its agent does now is the row's, in words of the screen's own; an ended task does nothing.
    let id = bench.begun(&first.id).await.target.unwrap().split_once('/').unwrap().1.to_string();
    let does = |kind| {
        let doing = Some(crate::door::Doing::of(kind));
        bench.one.tell_all(super::system::SystemEvent::Doing { work: id.clone(), doing });
    };
    assert_eq!(bench.row(&admin(), &first.id).unwrap().doing, None);
    does(crate::door::DoingKind::Search);
    until("the row says it", || bench.row(&admin(), &first.id).unwrap().doing.is_some()).await;
    let row = serde_json::to_value(bench.row(&admin(), &first.id).unwrap()).unwrap();
    assert_eq!(row["doing"], serde_json::json!({ "kind": "search" }));

    bench.leaves(&first, "hotels.html", "<p>три отеля</p>");
    bench.end(&bench.one, &first, "Нашла три отеля. Все рядом с рекой.").await;
    does(crate::door::DoingKind::Read);
    let row = bench.row(&admin(), &first.id).unwrap();
    assert_eq!((row.state, row.line.as_deref()), (TaskState::Done, Some("Нашла три отеля.")));
    assert_eq!(row.doing, None);
    assert_eq!((row.made, row.fresh, row.results[0].title.as_str()), (1, true, "hotels"));
    assert_eq!(Some(row.at), row.ended_at);

    let next = bench.inside(&first.id, "только с завтраком", None).await.unwrap().work;
    bench.begun(&next.id).await;
    bench.says(&first.id, Who::Person, "только с завтраком");
    let page = bench.page(&admin(), &first_page());
    assert_eq!((page.tasks.len(), page.next), (1, None), "two runs, one row");
    let row = &page.tasks[0];
    assert_eq!((row.id.as_str(), row.work.as_str()), (first.id.as_str(), next.id.as_str()));
    assert_eq!((row.title.as_str(), row.state), (first.title.as_str(), TaskState::Going));
    assert!(row.said >= 1 && row.ended_at.is_none());

    // The board has it once too, with the run that goes; its first run's id leads there.
    let reader = super::board_routes::reader_of(&admin());
    let board = super::board::rows(&bench.talk, &reader, Vec::new(), &|_| None);
    let on_board: Vec<_> = board.iter().map(|row| (row.id.as_str(), row.title.as_str(), row.work.as_deref())).collect();
    let id = format!("w-{}", first.id);
    assert_eq!(on_board, [(id.as_str(), first.title.as_str(), Some(next.id.as_str()))]);
    let stands = |id: &str| super::board::work_of_row(&bench.talk, id, &[]).unwrap().id;
    assert_eq!((stands(&first.id), stands(&next.id)), (next.id.clone(), next.id.clone()));

    let anna = admin();
    let tasks = Tasks::new(&bench.talk, &anna).unwrap();
    let runs = tasks.runs(&bench.talk.works().in_task(&first.id));
    let words: Vec<_> = runs.iter().map(|run| (run.words.as_str(), run.state)).collect();
    let asked = [("найди отели в Лиссабоне", TaskState::Done), ("только с завтраком", TaskState::Going)];
    assert_eq!(words, asked);
}

/// Section 16: what a done task made waits for «Выполнено», whatever was looked at; words alone wait for nothing, and what
/// a later run makes waits again.
#[tokio::test]
async fn what_a_task_made_waits_for_its_person() {
    let bench = bench();
    let who = admin();
    let check = |task: &str| bench.row(&who, task).unwrap().check;
    let words = bench.task("сколько стоит вход?").await;
    bench.end(&bench.one, &words, "Вход стоит 12 евро.").await;
    assert_eq!(check(&words.id), None);
    assert!(!bench.talk.check_task(&words.id, true, "p1", "person-p1"), "it made nothing");

    let first = bench.task("найди отели в Лиссабоне").await;
    bench.leaves(&first, "hotels.html", "<p>три отеля</p>");
    assert_eq!(check(&first.id), None, "it goes");
    bench.end(&bench.one, &first, "Нашла три отеля.").await;
    Tasks::new(&bench.talk, &who).unwrap().seen(&first.id).unwrap();
    let row = bench.row(&who, &first.id).unwrap();
    assert_eq!((row.check, row.fresh, row.can.check), (Some(Check::Waits), false, true), "looked at, not said done");
    assert!(!bench.row(&boris(Role::Member), &first.id).is_some_and(|row| row.can.check), "it is Anya's");

    // By words too, in any of them: the model calls the act.
    let said = bench.talk.act(&typed(), "checked", Some(&first.title)).await.unwrap();
    assert!(said.contains(&first.title), "{said}");
    assert_eq!(check(&first.id), Some(Check::Passed));
    assert!(bench.talk.check_task(&first.id, false, "p1", "person-p1"));
    assert_eq!(check(&first.id), Some(Check::Waits), "taken back");
    bench.talk.check_task(&first.id, true, "p1", "person-p1");

    std::thread::sleep(Duration::from_millis(3));
    let next = bench.inside(&first.id, "добавь четвёртый", None).await.unwrap().work;
    let next = bench.begun(&next.id).await;
    bench.leaves(&next, "hotels.html", "<p>четыре отеля</p>");
    bench.end(&bench.one, &next, "Добавила.").await;
    assert_eq!(check(&first.id), Some(Check::Waits), "a new version");

    // One of a timer comes at each of its times: looking at it is enough.
    bench.talk.works().update(&first.id, |work| work.origin.timer = Some("утро".into())).unwrap();
    assert_eq!(check(&first.id), None);
}

/// However long ago it ended, a task that waits for «Выполнено» stands on the first page, once.
#[tokio::test]
async fn the_tasks_to_check_stand_on_the_first_page() {
    let bench = bench();
    let mut ids = Vec::new();
    for n in 0..5 {
        let work = bench.task(&format!("задача номер {n}")).await;
        if n == 0 {
            bench.leaves(&work, "plan.html", "<p>план</p>");
        }
        bench.end(&bench.one, &work, "Готово.").await;
        bench.talk.works().rewrite(&work.id, |work| work.ended_at = Some(1_000 * (n + 1)));
        ids.push(work.id);
    }
    let pages = || {
        let mut asked = Asked { limit: 2, ..Asked::default() };
        let mut pages = Vec::new();
        loop {
            let page = bench.page(&admin(), &asked);
            pages.push(page.tasks.iter().map(|row| row.id.clone()).collect::<Vec<_>>());
            let Some(next) = page.next else { return pages };
            asked.before = Some(next);
        }
    };
    let found = pages();
    assert_eq!(found[0][0], ids[0], "{found:?}");
    assert_eq!(found.concat().len(), 5, "none twice, none lost: {found:?}");
    bench.talk.check_task(&ids[0], true, "p1", "person-p1");
    let found = pages();
    assert_eq!((found[0][0].as_str(), found.concat().last()), (ids[4].as_str(), Some(&ids[0])), "{found:?}");
}

/// The open tasks stand before all, once; the ended ones go by pages, none twice and none lost, those that ended in one
/// moment on one page.
#[tokio::test]
async fn the_pages_of_the_list_lose_no_task() {
    let bench = bench();
    let mut ids = Vec::new();
    for n in 0..7 {
        let work = bench.task(&format!("задача номер {n}")).await;
        bench.end(&bench.one, &work, "Готово.").await;
        // The third and the fourth ended in one moment.
        let end = 1_000 * if n == 3 { 2 } else { n } + 500;
        bench.talk.works().rewrite(&work.id, |work| work.ended_at = Some(end));
        ids.push(work.id);
    }
    let open = bench.task("сделай страницу о поездке").await;
    let mut asked = Asked { limit: 2, ..Asked::default() };
    let mut pages = Vec::new();
    loop {
        let page = bench.page(&admin(), &asked);
        pages.push(page.tasks.iter().map(|row| row.id.clone()).collect::<Vec<_>>());
        let Some(next) = page.next else { break };
        asked.before = Some(next);
    }
    let id = |n: usize| ids[n].clone();
    assert_eq!(pages[0], [open.id.clone(), id(6), id(5)]);
    assert_eq!(pages[1][0], id(4));
    assert_eq!(pages.concat().len(), 8, "{pages:?}");
    let mut met = pages.concat();
    met.sort();
    met.dedup();
    assert_eq!(met.len(), 8, "none twice: {pages:?}");
    assert!(pages.iter().any(|page| page.contains(&id(2)) && page.contains(&id(3))), "{pages:?}");
}

/// A task is seen by those who see its chat; an admin sees that another's goes and may stop it, and nothing said or
/// made in it.
#[tokio::test]
async fn another_persons_task_is_theirs() {
    let bench = bench();
    let mine = bench.task("найди подарок Борису").await;
    bench.leaves(&mine, "gift.html", "<p>часы</p>");
    bench.says(&mine.id, Who::Person, "только не шарф");
    assert!(bench.row(&boris(Role::Member), &mine.id).is_none());
    assert!(bench.page(&boris(Role::Member), &first_page()).tasks.is_empty());

    let boris = boris(Role::Admin);
    let theirs = bench.chat.main_of(&boris).unwrap();
    let origin = Origin::computer(Activator::Text).of(&boris).in_thread(Some(theirs.id));
    let given = bench.talk.give_to_agent(origin, "купи билеты", None, None, Why::Sense, None, Default::default());
    let given = bench.begun(&given.unwrap().work.id).await;
    bench.leaves(&given, "tickets.html", "<p>два билета</p>");
    bench.says(&given.id, Who::Person, "на пятницу");
    let row = bench.row(&admin(), &given.id).unwrap();
    assert!(!row.talk && row.can.stop, "{row:?}");
    assert_eq!((row.made, row.said, row.results.len(), row.fresh), (0, 0, 0, false));
    assert_eq!(bench.row(&boris, &given.id).map(|row| (row.talk, row.made, row.said)), Some((true, 1, 1)));
}

/// «Ещё раз»: the words the last run was asked begin the next one, in the same task; not while it goes.
#[tokio::test]
async fn once_more_is_the_same_task_with_the_same_words() {
    let bench = bench();
    let first = bench.task("собери сводку новостей").await;
    assert!(matches!(bench.talk.task_again(typed(), &first.id).await, Err(Refusal::Said(_))), "it goes");
    let id = first.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    bench.one.end(&id, SystemState::Failed, "нет сети");
    until("it failed", || bench.state(&first.id) == WorkState::Failed).await;
    let row = bench.row(&admin(), &first.id).unwrap();
    assert!(row.state == TaskState::Failed && row.can.again && row.line.is_some(), "{row:?}");

    let (said, work) = bench.talk.task_again(typed(), &first.id).await.unwrap();
    assert!(!said.is_empty());
    let next = bench.begun(&work).await;
    assert_eq!((next.task.as_str(), next.brief.as_str()), (first.id.as_str(), "собери сводку новостей"));
    let lines = bench.chat.lines_of_task(&first.id, None, 20).unwrap();
    let begun = lines.iter().find(|line| line.card.as_ref().is_some_and(|card| card["work"] == json!(work)));
    assert!(begun.is_some_and(|line| line.side), "its answer stands in the task: {lines:?}");
    assert_eq!(bench.page(&admin(), &first_page()).tasks.len(), 1);
}

/// A task takes another name and another chat with all it has.
#[tokio::test]
async fn a_task_moves_with_its_runs_its_talk_and_its_results() {
    let bench = bench();
    let first = bench.task("найди плитку для кухни").await;
    bench.leaves(&first, "tiles.html", "<p>плитка</p>");
    bench.says(&first.id, Who::Person, "матовую");
    bench.end(&bench.one, &first, "Нашла.").await;
    let next = bench.inside(&first.id, "и затирку", None).await.unwrap().work;
    bench.begun(&next.id).await;

    assert!(bench.talk.rename_task(&first.id, "  ").is_none());
    bench.talk.rename_task(&first.id, "Плитка и затирка").unwrap();
    assert_eq!(bench.row(&admin(), &first.id).unwrap().title, "Плитка и затирка");

    let kitchen = bench.chat.create_project(&admin(), "Ремонт кухни").unwrap();
    assert!(bench.talk.move_task(&first.id, &kitchen, "person:p1"));
    let row = bench.row(&admin(), &first.id).unwrap();
    assert_eq!(row.project.map(|project| project.id), Some(kitchen.id.clone()));
    for run in bench.talk.works().in_task(&first.id) {
        assert_eq!(run.origin.thread.as_deref(), Some(kitchen.id.as_str()));
    }
    let lines = bench.chat.lines_of_task(&first.id, None, 20).unwrap();
    assert!(!lines.is_empty() && lines.iter().all(|line| line.thread == kitchen.id), "{lines:?}");
    let kept = bench.talk.results().unwrap().of_task(&first.id);
    assert_eq!(kept[0].thread.as_deref(), Some(kitchen.id.as_str()));
    let of = |project: &str| Asked { project: Some(project.to_string()), ..first_page() };
    assert_eq!(bench.page(&admin(), &of(&kitchen.id)).tasks.len(), 1);
    let empty = bench.chat.create_project(&admin(), "Переезд").unwrap();
    assert!(bench.page(&admin(), &of(&empty.id)).tasks.is_empty());
}

/// A task deleted is stopped first; its runs, its talk and its results go, the chat keeps its lines, and the file in its
/// folder stays.
#[tokio::test]
async fn a_task_deleted_takes_its_talk_and_its_results() {
    let bench = bench();
    let first = bench.task("сделай страницу о поездке").await;
    let thread = bench.chat.thread_of_task(&first.id).unwrap();
    bench.leaves(&first, "trip.html", "<p>поездка</p>");
    bench.says(&first.id, Who::Person, "с картой");
    // The chat's own line of it.
    bench.chat.keep(NewMessage {
        thread: thread.id.clone(),
        at: crate::utils::time::now_ms(),
        who: Some(Who::Person),
        text: "сделай страницу о поездке".into(),
        task: Some(first.id.clone()),
        ..NewMessage::default()
    });
    let gone = bench.talk.delete_task(&typed(), &first.id, "person:p1").await.unwrap();
    assert_eq!(gone, 1);
    let agents = first.target.as_deref().unwrap().split_once('/').unwrap().1;
    assert_eq!(bench.one.state_of(agents), Some(SystemState::Stopped), "stopped at its agent");
    assert!(bench.talk.works().get(&first.id).is_none() && bench.row(&admin(), &first.id).is_none());
    assert!(bench.chat.lines_of_task(&first.id, None, 20).unwrap().is_empty());
    let left = super::threads::messages(bench.chat.db(), std::slice::from_ref(&thread.id), None, 20).unwrap();
    assert!(left.iter().any(|line| line.text == "сделай страницу о поездке" && line.task.is_none()), "{left:?}");
    assert!(left.iter().all(|line| line.text != "с картой"), "{left:?}");
    assert!(bench.dir.path().join(format!("files/work/{}/trip.html", first.id)).is_file(), "the file stays");
    assert!(matches!(bench.talk.delete_task(&typed(), &first.id, "person:p1").await, Err(Refusal::NoThing)));
}

/// A project deleted takes its tasks and their results.
#[tokio::test]
async fn a_project_deleted_takes_its_tasks() {
    let bench = bench();
    let kitchen = bench.chat.create_project(&admin(), "Ремонт кухни").unwrap();
    let mine = bench.task("найди отели").await;
    let first = bench.task("найди плитку").await;
    bench.talk.move_task(&first.id, &kitchen, "person:p1");
    bench.leaves(&bench.talk.works().get(&first.id).unwrap(), "tiles.html", "<p>плитка</p>");
    let origin = typed().in_thread(Some(kitchen.id.clone()));
    bench.chat.delete_project(&admin(), &origin, &kitchen.id).await.unwrap();
    assert!(bench.talk.works().get(&first.id).is_none());
    assert!(bench.talk.results().unwrap().of_task(&first.id).is_empty());
    assert!(bench.talk.works().get(&mine.id).is_some_and(|work| work.going()), "another chat's goes on");
}

/// Words may point at a result and a place in it (section 9): its doer, the quick model and «Чутьё» are told which one
/// and where, the person's own words stay as they were said, and the same words about its next version are a new wish.
#[tokio::test]
async fn words_about_a_result_say_which_one_and_where() {
    let bench = bench();
    let first = bench.task("сделай страницу про чай").await;
    bench.leaves(&first, "чай.md", "Пять сортов чая");
    bench.end(&bench.one, &first, "Готово.").await;
    let results = bench.talk.results().unwrap();
    let kept = results.of_task(&first.task).pop().unwrap();
    let place = Shown { text: "Пять сортов".into(), path: "main > h1".into() };
    let asked =
        About { result: kept.id.clone(), version: 9, place: Some(place), words: Some("чужие слова".into()) };
    let about = bench.talk.pointing(&admin(), asked.clone()).unwrap();
    assert_eq!(about.version, 1, "a version it has not is the newest");
    let thing = about.words.clone().unwrap();
    assert!(thing.contains("«чай»") && thing.contains("version 1 of 1") && thing.contains("«Пять сортов»"), "{thing}");
    assert!(!thing.contains("чужие слова") && thing.contains("`main > h1`"), "{thing}");

    let inside = typed().in_task(Some(first.task.clone()));
    let origin = inside.clone().pointing_at(Some(about.clone()));
    let front = bench.talk.in_front(&origin, None).unwrap();
    assert!(front.contains("«чай» open") && front.contains("Пять сортов чая"), "{front}");
    assert_eq!(bench.talk.inside(&first.task).unwrap()["results"][0], "«чай», file, version 1");

    let next = bench.talk.go_on_in(origin.clone(), &first.task, "крупнее", more(None)).await.unwrap().work;
    let start = bench.start(&bench.one, 2).await;
    assert_eq!(start.task, format!("крупнее\n[These words are about {thing}.]"));
    let next = bench.begun(&next.id).await;
    assert_eq!((next.brief.as_str(), next.said.as_deref()), ("крупнее", Some("крупнее")));
    // On the way, with the note as it was said.
    bench.talk.go_on_in(origin.clone(), &first.task, "и жирнее", more(None)).await.unwrap();
    let told = next.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
    until("told", || !bench.one.told(&told).is_empty()).await;
    assert_eq!(bench.one.told(&told), [format!("и жирнее\n[These words are about {thing}.]")]);
    assert_eq!(bench.talk.works().get(&next.id).unwrap().notes[0].text, "и жирнее");
    bench.leaves(&next, "чай.md", "ПЯТЬ СОРТОВ ЧАЯ");
    bench.end(&bench.one, &next, "Крупнее.").await;

    let about = bench.talk.pointing(&admin(), About { version: 2, ..asked }).unwrap();
    assert_eq!(about.version, 2);
    let again = inside.clone().pointing_at(Some(about));
    let third = bench.talk.go_on_in(again, &first.task, "крупнее", more(None)).await.unwrap();
    assert!(third.began && third.work.id != next.id, "still larger");
    let whose = user_principal("p2", "Борис", Role::Admin, None);
    let its = About { result: kept.id, version: 1, place: None, words: None };
    assert!(bench.talk.pointing(&whose, its).is_none(), "another person's result is not theirs to point at");
}

/// An answer kept from the chat belongs to no task until the first words about it begin one. The result open on this
/// computer is what a phrase said by voice is about, as it is now.
#[tokio::test]
async fn a_kept_answer_goes_into_the_task_its_first_words_begin() {
    let bench = bench();
    let chat = bench.chat.main_of(&admin()).unwrap();
    let line = NewMessage {
        thread: chat.id.clone(),
        at: crate::utils::time::now_ms(),
        who: Some(Who::Character),
        text: "Три места: Алфама, Белен, Шиаду.".into(),
        ..NewMessage::default()
    };
    assert!(bench.chat.keep(line));
    let line = bench.chat.lines(std::slice::from_ref(&chat.id), None, 1).unwrap().pop().unwrap();
    let results = bench.talk.results().unwrap();
    let kept = results.keep("p1", &chat, &line).unwrap();
    assert_eq!(kept.task, None);
    let about = About { result: kept.id.clone(), version: 1, place: None, words: None };
    let shown = Place { thread: Some(chat.id.clone()), about: Some(about), ..Place::default() };
    bench.chat.set_focus(&admin(), COMPUTER, shown).unwrap();
    let place = bench.chat.place_of(&admin(), COMPUTER, "Сделай из этого страницу", Default::default());
    assert_eq!(place.thread.as_deref(), Some(chat.id.as_str()));
    let about = place.about.expect("what is open in front of the person");
    assert!(about.words.as_deref().is_some_and(|words| words.contains("«Три места»")), "{about:?}");

    let origin = typed().in_thread(Some(chat.id.clone())).pointing_at(Some(about));
    let handed =
        bench.talk.give_to_agent(origin, "Сделай из этого страницу", None, None, Why::Sense, None, Default::default());
    let work = bench.begun(&handed.unwrap().work.id).await;
    assert_eq!(results.get(&kept.id).unwrap().task.as_deref(), Some(work.task.as_str()));
    assert_eq!(results.of_task(&work.task).len(), 1, "it is that task's from now on");
}

/// The hand check of 26.12: «сделай фото светлее» in one project went as words to the task of another, and «стоп» there
/// asked which of the two projects' tasks. In a project a phrase that names no task means the project's own.
#[tokio::test]
async fn in_a_project_a_phrase_that_names_no_task_means_the_projects_own() {
    use crate::sense::{Act, Pick};
    let bench = bench();
    let project = |title: &str| bench.chat.create_project(&admin(), title).unwrap().id;
    let (house, photos) = (project("Дом"), project("Два фото"));
    let give = |thread: &str, text: &str| {
        let origin = typed().in_thread(Some(thread.to_string()));
        bench.talk.give_to_agent(origin, text, None, None, Why::Sense, None, Default::default()).unwrap().work.id
    };
    let first = bench.begun(&give(&house, "сделай дом жёлтым")).await;
    let at = |thread: &str| typed().in_thread(Some(thread.to_string()));
    let aloud = |thread: &str| Origin { via: crate::talk::origin::Via::Voice, ..at(thread) };

    // Nothing of its own goes in the project: typed words mean no other's; a stop said aloud still finds what goes.
    assert!(matches!(bench.talk.meant(&at(&photos), Some(Act::Add)), Pick::None));
    assert!(bench.talk.moment(&at(&photos), false, false).works.is_empty());
    assert_eq!(bench.talk.moment(&aloud(&photos), false, false).works.len(), 1);

    let second = bench.begun(&give(&photos, "сделай фото светлее")).await;
    for origin in [at(&photos), aloud(&photos)] {
        let moment = bench.talk.moment(&origin, false, false);
        assert_eq!(moment.works.iter().map(|work| work.id.as_str()).collect::<Vec<_>>(), [second.id.as_str()]);
        assert!(matches!(bench.talk.meant(&origin, Some(Act::Cancel)), Pick::Near(work) if work.id == second.id));
    }
    assert!(matches!(bench.talk.meant(&at(&house), Some(Act::Cancel)), Pick::Near(work) if work.id == first.id));
    // The general chat sees both, and asks.
    let main = bench.chat.main_of(&admin()).unwrap().id;
    assert!(matches!(bench.talk.meant(&at(&main), Some(Act::Cancel)), Pick::Which(both) if both.len() == 2));
}
