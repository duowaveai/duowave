//! The tasks' routes (talk/task_routes.rs, client/tasks.rs) over the whole gateway: a task's row, its talk with the
//! steps between the lines, its one place in the chat, and who may see and change it.

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::results_routes::{By, Home, ANYA, BORYA};
use crate::core::events::GatewayEvent;
use crate::core::identity::Role;
use crate::talk::chat::work_card;
use crate::talk::plans::{EntryState, PlanEntry, PlanFrom};
use crate::talk::systems::SYSTEM_EXECUTOR;
use crate::talk::threads::{self, NewMessage, Who};
use crate::talk::works::{Work, WorkResult, WorkState, WORKSHOP};
use crate::utils::time::now_ms;

/// The same person when they run the home.
const ANYA_ADMIN: By = By(ANYA.0, Role::Admin, true);

/// Waits until the gateway has done what it does beside the test.
async fn until(what: &str, holds: impl Fn() -> bool) {
    let waits = async {
        while !holds() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    let done = tokio::time::timeout(std::time::Duration::from_secs(10), waits).await;
    assert!(done.is_ok(), "never: {what}");
}

impl Home {
    /// A line of the task's talk: `side`, said inside it.
    fn line(&self, work: &Work, who: Who, text: &str, side: bool, more: impl FnOnce(&mut NewMessage)) -> i64 {
        let mut line = NewMessage {
            thread: work.origin.thread.clone().unwrap(),
            at: now_ms(),
            who: Some(who),
            text: text.into(),
            task: Some(work.task.clone()),
            side,
            ..NewMessage::default()
        };
        more(&mut line);
        threads::append(&self.app.db, line).unwrap().unwrap().id
    }

    /// The run's plan with so many of its entries done.
    fn plans(&self, work: &Work, done: usize) {
        let state = |at: usize| if at < done { EntryState::Done } else { EntryState::Pending };
        let entries = ["Найти музеи", "Сверить часы"];
        let entries = entries.iter().enumerate().map(|(at, text)| PlanEntry::new(*text, state(at))).collect();
        self.app.talk.plan_set(&work.id, entries, None, PlanFrom::Native).unwrap();
    }

    /// A task done, as the chat and its agent left it: the phrase, the run's beginning, two steps, a page, its end.
    fn museums(&self) -> Work {
        let work = self.run("найди музеи", ANYA.0);
        self.line(&work, Who::Person, "найди музеи", false, |line| line.request = Some("q-1".into()));
        self.line(&work, Who::Character, "Отдал агенту.", false, |line| line.card = Some(work_card(&work)));
        for done in 0..=2 {
            self.plans(&work, done);
        }
        self.leaves(&work, &format!("files/work/{}/музеи.html", work.id), "<p>три музея</p>");
        let ended = |work: &mut Work| {
            let result = WorkResult {
                line: "Нашла три музея.".into(),
                data: Some("Нашла три музея. Один бесплатный.".into()),
                ..WorkResult::default()
            };
            (work.state, work.ended_at, work.result) = (WorkState::Done, Some(now_ms()), Some(result));
        };
        let work = self.app.talk.works().update(&work.id, ended).unwrap();
        self.line(&work, Who::Character, "Нашла три музея.", false, |line| {
            line.card = Some(work_card(&work))
        });
        work
    }
}

fn texts(lines: &Value) -> Vec<&str> {
    lines.as_array().unwrap().iter().map(|line| line["text"].as_str().unwrap()).collect()
}

/// The hand check of 23.12: a page an agent made for a task of the general chat was nobody's result. The agent put its
/// task into a project on its way, as DuoWave tells it to (`project_start`), and wrote where the answer said; what a run
/// made was looked for in its project's folder as it was when the run began, and it had no project then.
#[tokio::test]
async fn what_a_task_made_in_the_project_it_became_is_its_result() {
    use crate::core::identity::{Principal, PrincipalKind};
    let home = Home::new();
    home.app.chat.start();
    let agent = Principal {
        kind: PrincipalKind::ApiKey,
        id: "a1b2c3".into(),
        name: "Hermes".into(),
        role: None,
        grants: vec!["agent.*".into()],
        denies: Vec::new(),
    };
    let work = home.run("оформи поездку страницей", ANYA.0);
    let given = |work: &mut Work| {
        (work.executor, work.target) = (SYSTEM_EXECUTOR.into(), Some(format!("agent-{}/dw-7", agent.id)));
    };
    home.app.talk.works().update(&work.id, given).unwrap();
    let asked = json!({ "task": "dw-7", "title": "Поездка в Порту" });
    let said = home.app.home_line.call(&agent, "project_start", asked.as_object().unwrap()).await.unwrap();
    let folder = said.split_once("projects it is /opt/data/DuoWave/Projects/").unwrap().1.split_once(". ").unwrap().0;
    let page = r#"<title>Четыре дня в Порту</title><link rel="stylesheet" href="bridges.css"><p>мосты</p>"#;
    for (name, text) in [("index.html", page), ("bridges.css", "p { color: teal }"), ("make.py", "print('мосты')")]
    {
        home.write(&format!("files/project/{folder}/{name}"), text);
    }
    home.ends(&work);
    let ended =
        GatewayEvent::WorkChanged { work: work.id.clone(), device: work.device().into(), change: "done".into() };
    home.app.events.emit(ended);

    // The page is the task's result, its style is the page's own, and the script it came of only served it: no sheet.
    let sheets = |talk: &Value| -> Vec<String> {
        let files = talk["lines"].as_array().unwrap().iter().filter_map(|line| line.pointer("/card/sheet/file/name"));
        files.map(|name| name.as_str().unwrap().to_string()).collect()
    };
    let task = format!("tasks/{}", work.task);
    let mut page = Value::Null;
    for _ in 0..200 {
        page = home.get(ANYA, &task).await.said();
        if page["row"]["made"] == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(page["row"]["made"], 1, "{page}");
    let talk = home.get(ANYA, &format!("{task}/messages")).await.said();
    assert!(sheets(&talk).is_empty(), "{talk}");
    assert_eq!(page["card"]["can"]["promote"], false, "it is in a project already: {page}");
    let made = &page["row"]["results"][0];
    assert_eq!((made["kind"].as_str(), made["title"].as_str()), (Some("page"), Some("Четыре дня в Порту")), "{page}");
    assert_eq!(made["project"], page["row"]["project"], "{page}");
    // Its talk went to the project; the chat it was asked in keeps one line, with the way there.
    let chat = home.get(ANYA, "threads/main/messages").await.said();
    let left = chat["lines"].as_array().unwrap().last().unwrap().clone();
    let way = json!({ "kind": "promoted", "project": made["project"]["id"], "title": "Поездка в Порту" });
    assert_eq!(left["card"], way, "{chat}");
}

impl Home {
    /// A run of a task in the general chat that an agent does, the task's own folder named `folder`.
    fn given(&self, words: &str, agent: &str, folder: &str) -> Work {
        let work = self.run(words, ANYA.0);
        threads::folder_of_task(&self.app.db, &work.task, folder).unwrap();
        let given = |work: &mut Work| {
            (work.executor, work.target) = (SYSTEM_EXECUTOR.into(), Some(format!("agent-{agent}/dw-7")));
        };
        self.app.talk.works().update(&work.id, given).unwrap()
    }

    fn told(&self, work: &Work, change: &str) {
        let (work, device) = (work.id.clone(), work.device().into());
        self.app.events.emit(GatewayEvent::WorkChanged { work, device, change: change.into() });
    }

    /// The run ends, and the chat has done what it does then: the task's talk has as many things.
    async fn ends_with(&self, work: &Work, things: usize) -> Value {
        self.ends(work);
        self.told(work, "done");
        let mut page = Value::Null;
        for _ in 0..200 {
            page = self.get(ANYA, &format!("tasks/{}", work.task)).await.said();
            if page["row"]["made"] == things && !self.app.chat.files_wait(&work.task) {
                return page;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("never {things} things: {page}");
    }

    /// The addresses of the task's results, by name.
    fn lie(&self, work: &Work) -> Vec<String> {
        let mut all: Vec<String> =
            self.app.talk.results().unwrap().of_task(&work.task).into_iter().map(|kept| kept.of.id).collect();
        all.sort();
        all
    }
}

/// The owner's word of 24.12 (task-threads-fixes.md, item 72): a task in no project keeps its files, and «Сделать
/// проектом» takes them along: its folder with what no result names, and what it left among other tasks' things. What
/// another task made stays. Pressed while the run writes, they go at its end, and everything opens as before.
#[tokio::test]
async fn a_task_that_becomes_a_project_takes_its_files_along() {
    let home = Home::new();
    home.app.chat.start();
    let other = home.run("меню на неделю", ANYA.0);
    home.leaves(&other, "files/home/Agent/menu.md", "суп");
    home.ends(&other);
    let work = home.given("поездка в Порту", "a1b2c3", "porto_w7");
    home.leaves(&work, "files/home/Agent/route.md", "мосты");
    let page = r#"<title>Порту</title><link rel="stylesheet" href="css/bridges.css"><p>мосты</p>"#;
    for (name, text) in [("index.html", page), ("css/bridges.css", "p { color: teal }"), ("notes/raw.txt", "черновик")]
    {
        home.write(&format!("files/home/Agent/porto_w7/{name}"), text);
    }
    // Named by the agent, so it has a sheet in the chat, and the sheet's address has to follow it.
    home.leaves(&work, "files/home/Agent/porto_w7/make.py", "print()");

    let project = home.app.chat.promote(&ANYA.principal(), &work.id).unwrap();
    assert!(home.app.chat.files_wait(&work.task), "its run still writes them");
    assert!(home.place("files/home/Agent/porto_w7/index.html").is_file());

    // How the folder was at the run's start is not known here, as after a restart: the draft goes, and is no result.
    let said = home.ends_with(&work, 2).await;
    let folder = project.folder_name().unwrap();
    let at = |name: &str| format!("files/project/{folder}/{name}");
    assert_eq!(home.lie(&work), [at("index.html"), at("route.md")], "{said}");
    for name in ["index.html", "css/bridges.css", "make.py", "notes/raw.txt", "route.md"] {
        assert!(home.place(&at(name)).is_file(), "{name}");
    }
    assert!(!home.place("files/home/Agent/porto_w7").exists());
    assert!(home.place("files/home/Agent/menu.md").is_file(), "another task's stays");
    assert_eq!(home.lie(&other), ["files/home/Agent/menu.md"]);
    // The base says where they are now, in every place that is still used.
    let run = home.app.talk.works().get(&work.id).unwrap();
    assert!(run.made.iter().all(|thing| thing.id.starts_with(&at(""))), "{:?}", run.made);
    let sheets = threads::sheet_lines(&home.app.db, &work.id).unwrap();
    let told = sheets.iter().filter_map(|line| line.card.as_ref()).map(Value::to_string).collect::<String>();
    assert!(!told.contains("porto_w7") && told.contains(&folder), "{told}");
    // The next run is told of the project's folder and of the one that is no more.
    let next = home.app.talk.works().get(&work.id).unwrap();
    let kept = threads::task_folder(&home.app.db, &next.task).unwrap().unwrap();
    assert!(kept.moved_at.is_some() && kept.project.as_deref() == Some(project.id.as_str()), "{kept:?}");
}

/// The hub was closed between the button and the end of the run: its start finishes it.
#[tokio::test]
async fn files_that_waited_go_at_the_hubs_start() {
    let home = Home::new();
    let work = home.given("поездка в Порту", "a1b2c3", "porto_w7");
    home.leaves(&work, "files/home/Agent/porto_w7/route.md", "мосты");
    let project = home.app.chat.promote(&ANYA.principal(), &work.id).unwrap();
    home.ends(&work);
    assert!(home.app.chat.files_wait(&work.task));
    home.app.chat.start();
    assert!(!home.app.chat.files_wait(&work.task));
    assert_eq!(home.lie(&work), [format!("files/project/{}/route.md", project.folder_name().unwrap())]);
}

/// The agent the person asked for a project: what it has made goes before it is told the folder, and is its result
/// beside what it makes there after.
#[tokio::test]
async fn an_agents_project_has_what_it_made_before() {
    use crate::core::identity::{Principal, PrincipalKind};
    let home = Home::new();
    home.app.chat.start();
    let agent = Principal {
        kind: PrincipalKind::ApiKey,
        id: "a1b2c3".into(),
        name: "Hermes".into(),
        role: None,
        grants: vec!["agent.*".into()],
        denies: Vec::new(),
    };
    let work = home.given("поездка в Порту", &agent.id, "porto_w7");
    home.told(&work, "started");
    home.write("files/home/Agent/porto_w7/route.md", "мосты");
    let asked = json!({ "task": "dw-7", "title": "Поездка в Порту" });
    let said = home.app.home_line.call(&agent, "project_start", asked.as_object().unwrap()).await.unwrap();
    assert!(said.contains("with the files it has made"), "{said}");
    let project = threads::task_folder(&home.app.db, &work.task).unwrap().unwrap().project.unwrap();
    let folder = threads::thread(&home.app.db, &project).unwrap().unwrap().folder_name().unwrap();
    let at = |name: &str| format!("files/project/{folder}/{name}");
    assert!(home.place(&at("route.md")).is_file(), "{said}");
    home.write(&at("hotels.md"), "отели");
    home.ends_with(&work, 2).await;
    assert_eq!(home.lie(&work), [at("hotels.md"), at("route.md")]);
}

/// The same by words: of the task they are said in, of a work they name, once; with a name alone a new empty one.
#[tokio::test]
async fn a_project_is_made_by_words() {
    use crate::core::origin::{Activator, Origin};
    let home = Home::new();
    let work = home.given("поездка в Порту", "a1b2c3", "porto_w7");
    home.leaves(&work, "files/home/Agent/porto_w7/route.md", "мосты");
    home.ends(&work);
    let origin = || Origin::computer(Activator::Text).of(&ANYA.principal()).in_thread(work.origin.thread.clone());
    let inside = || origin().in_task(Some(work.task.clone()));
    let said = home.app.talk.make_project(&inside(), None, Some("Порту весной")).await.unwrap();
    assert!(said.contains("Порту весной"), "{said}");
    let project = home.app.chat.project_said(Some(ANYA.0), "Порту весной").unwrap();
    assert_eq!(home.lie(&work), [format!("files/project/{}/route.md", project.folder_name().unwrap())]);
    let again = home.app.talk.make_project(&inside(), None, None).await.unwrap();
    assert_ne!(again, said);

    let named = home.given("рецепты ужина", "a1b2c3", "uzhin_w8");
    home.app.talk.make_project(&origin(), Some("рецепты ужина"), None).await.unwrap();
    assert!(home.app.chat.files_wait(&named.task), "its run goes: they follow at its end");
    home.app.talk.make_project(&origin(), None, Some("Ремонт")).await.unwrap();
    let empty = home.app.chat.project_said(Some(ANYA.0), "Ремонт").unwrap();
    let of_named = home.app.talk.works().get(&named.id).unwrap().origin.thread;
    assert!(of_named.is_some_and(|thread| thread != empty.id), "nothing was put into it");
}

/// An agent that waits for the answer to the home's question ends its turn, and the answer begins the next one in the same
/// run (docs/plans/home-questions.md): each end says its own words, and what the run came to stands at the last, in the
/// task and in the chat.
#[tokio::test]
async fn a_run_that_ended_twice_has_what_it_came_to_at_the_last_end() {
    let home = Home::new();
    let work = home.run("добавь рецепт", ANYA.0);
    let ends = |state: WorkState, line: &str, whole: &str| {
        let result = WorkResult { line: line.into(), data: Some(whole.into()), ..WorkResult::default() };
        let ended = |work: &mut Work| (work.state, work.ended_at, work.result) = (state, Some(now_ms()), Some(result));
        let work = home.app.talk.works().update(&work.id, ended).unwrap();
        home.line(&work, Who::Character, line, false, |line| line.card = Some(work_card(&work)));
    };
    // Of each line that says an end: the state then, the whole answer, how many things.
    let said = |talk: &Value| -> Vec<(String, Option<String>, usize)> {
        let of = |line: &Value, at: &str| line["card"][at].as_str().map(str::to_string);
        let things = |line: &Value| line["card"]["results"].as_array().map_or(0, Vec::len);
        let lines = talk["lines"].as_array().unwrap().iter().filter(|line| line["card"]["then"].is_string());
        lines.map(|line| (of(line, "then").unwrap(), of(line, "answer"), things(line))).collect()
    };
    let end = |state: &str, answer: Option<&str>, things| (state.to_string(), answer.map(str::to_string), things);
    let task = format!("tasks/{}/messages", work.task);

    home.leaves(&work, "files/home/Agent/рецепт.md", "мука");
    ends(WorkState::Ready, "Жду ответа.", "Жду ответа про папку.");
    let waits = [end("ready", Some("Жду ответа про папку."), 1)];
    assert_eq!(said(&home.get(ANYA, &task).await.said()), waits);
    ends(WorkState::Done, "Начала.", "Начала работу в папке.");
    let both = [end("ready", None, 0), end("done", Some("Начала работу в папке."), 1)];
    assert_eq!(said(&home.get(ANYA, &task).await.said()), both);
    let chat = home.get(ANYA, "threads/main/messages").await.said();
    assert_eq!(said(&chat), [end("ready", None, 0), end("done", None, 1)], "{chat}");

    // What became of the thing since then changes the run, and not where its answer stands.
    home.app.talk.works().update(&work.id, |work| work.state = WorkState::Stopped).unwrap();
    assert_eq!(said(&home.get(ANYA, &task).await.said()), both);

    // Stopped while it waited once more: the stop is no end of its own, in the task and in the chat.
    let let_go = |work: &mut Work| {
        work.result.as_mut().unwrap().before_stop = true;
    };
    let work = home.app.talk.works().update(&work.id, let_go).unwrap();
    home.line(&work, Who::Character, "Остановлено.", false, |line| line.card = Some(work_card(&work)));
    let stop = end("stopped", None, 0);
    let after = [both[0].clone(), both[1].clone(), stop.clone()];
    assert_eq!(said(&home.get(ANYA, &task).await.said()), after);
    let chat = home.get(ANYA, "threads/main/messages").await.said();
    assert_eq!(said(&chat), [end("ready", None, 0), end("done", None, 1), stop], "{chat}");
}

/// The phones' check of 30.12 (docs/plans/phone-tasks/README.md, check 18), as both apps read the answers: a task given
/// on a phone is signed by it, the home's question stands once when the agent leaves its turn to wait for the answer,
/// and «Остановить» says nothing that was said before it: what the run came to stays where it was said.
#[tokio::test]
async fn a_task_of_a_phone_says_each_thing_once() {
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::system::{Can, Expects, Question, SystemState};
    const AGENT: &str = "agent-5a2f9c7d1e30";
    let home = Home::new();
    home.app.chat.start();
    let can = Can { places: false, open: false, anywhere: true, takes: true, build: true, ..StandIn::full("").can };
    let agent = home.leads(AGENT, "Агент", can);
    let project = home.phone("POST", "talk/threads", json!({ "title": "Рецепты" })).await["id"].clone();
    let given = json!({ "text": "добавь рецепт борща", "thread": project, "agent": AGENT });
    let begun = home.phone("POST", "talk/tasks", given).await["work"].clone();
    let work = || home.app.talk.works().get(begun.as_str().unwrap()).unwrap();
    until("the agent has it", || work().target.is_some_and(|target| !target.contains('~'))).await;
    let first = work();
    let inside = first.target.clone().unwrap().split_once('/').unwrap().1.to_string();
    let page = format!("talk/tasks/{}/messages", first.task);
    let talk = || home.phone("GET", &page, Value::Null);
    let lines = |talk: &Value| talk["lines"].as_array().unwrap().clone();
    // Of each line of the run: how it stood, the words a phone draws, what stands under them.
    let drawn = |talk: &Value| -> Vec<(String, String, usize)> {
        let runs = lines(talk).into_iter().filter(|line| line["card"]["kind"] == "run");
        let words = |line: &Value| line["card"]["answer"].as_str().or(line["text"].as_str()).unwrap().to_string();
        let things = |line: &Value| line["card"]["results"].as_array().map_or(0, Vec::len);
        runs.map(|line| (line["card"]["then"].as_str().unwrap().into(), words(&line), things(&line))).collect()
    };
    let end = |then: &str, words: &str, things| (then.to_string(), words.to_string(), things);
    let said = talk().await;
    let person = &lines(&said)[0];
    assert_eq!((person["text"].as_str(), person["channel"].as_str()), (Some("добавь рецепт борща"), Some("phone")));

    let ask = "Папку «recipes» я нашла сама. Работать в ней?";
    let question = Question {
        id: "q-1".into(),
        text: ask.into(),
        expects: Expects::YesNo,
        dangerous: false,
        danger: None,
        sheet: None,
        own: true,
        wait_ms: None,
        step: None,
        aloud_after_ms: None,
        home: true,
        about: None,
    };
    let count = || threads::work_lines(&home.app.db, &first.id).unwrap().len();
    let before = count();
    agent.asks(&inside, question);
    until("the question in the talk", || count() == before + 1).await;
    home.leaves(&first, "files/home/Agent/борщ.md", "свёкла");
    agent.end(&inside, SystemState::Ready, "Жду вашего ответа.");
    until("the end in the talk", || count() == before + 2).await;
    let waits = talk().await;
    let stands = drawn(&waits).split_off(before);
    assert_eq!(stands.len(), 2, "{waits}");
    assert_eq!((stands[0].1.as_str(), stands[0].2), (ask, 0), "{waits}");
    assert_eq!(stands[1], end("ready", "Жду вашего ответа.", 1), "{waits}");

    let stop = json!({ "card": format!("work:{}", first.id), "tap": "stop" });
    home.phone("POST", "client/tap", stop).await;
    until("the stop in the talk", || count() == before + 3).await;
    let stopped = talk().await;
    let stands = drawn(&stopped).split_off(before + 1);
    let state = format!("Остановлено: {}.", home.app.talk.works().name_of_task(&first));
    assert_eq!(stands, [end("ready", "Жду вашего ответа.", 1), end("stopped", &state, 0)], "{stopped}");
    let row = home.phone("GET", &format!("talk/tasks/{}", first.task), Value::Null).await["row"].clone();
    assert_eq!((row["state"].as_str(), row.get("line")), (Some("stopped"), None), "{row}");
}

/// A task is one row; its page has its whole talk with what was done in between, and the chat only the phrase, the row
/// and the end with what it made.
#[tokio::test]
async fn a_tasks_talk_is_on_its_page_and_the_chat_has_its_row_and_its_end() {
    let home = Home::new();
    let work = home.museums();
    home.line(&work, Who::Person, "а сколько стоит вход?", true, |line| {
        line.request = Some("q-2".into())
    });
    home.line(&work, Who::Character, "От десяти евро.", true, |line| {
        line.request = Some("q-2".into());
        line.meta = Some(json!({ "by": "face", "kind": "model" }));
    });

    let page = home.get(ANYA, "tasks").await.said();
    let row = &page["tasks"][0];
    assert_eq!((page["tasks"].as_array().unwrap().len(), page.get("next")), (1, None), "{page}");
    assert_eq!((row["title"].as_str(), row["state"].as_str()), (Some("найди музеи"), Some("done")));
    assert_eq!((row["line"].as_str(), row["said"].as_u64()), (Some("Нашла три музея."), Some(5)), "{row}");
    assert_eq!((row["made"].as_u64(), row["fresh"].as_bool()), (Some(1), Some(true)));
    assert_eq!(
        (row["plan"].clone(), row["results"][0]["kind"].as_str()),
        (json!({ "done": 2, "total": 2 }), Some("page"))
    );

    let one = home.get(ANYA, &format!("tasks/{}", work.id)).await.said();
    assert_eq!(
        (one["runs"][0]["words"].as_str(), one["results"][0]["title"].as_str()),
        (Some("найди музеи"), Some("музеи"))
    );
    assert_eq!(one["card"]["row"]["id"].as_str(), Some(format!("w-{}", work.id).as_str()), "{one}");

    let messages = format!("tasks/{}/messages", work.id);
    let talk = home.get(ANYA, &messages).await.said();
    let said = ["найди музеи", "Отдал агенту.", "Нашла три музея.", "а сколько стоит вход?", "От десяти евро."];
    assert_eq!(texts(&talk["lines"]), said, "{talk}");
    assert_eq!(texts(&talk["steps"]), ["Найти музеи", "Сверить часы"]);
    let (began, end) = (&talk["lines"][1]["card"], &talk["lines"][2]["card"]);
    assert_eq!(
        (began["kind"].as_str(), began["then"].as_str(), began.get("results")),
        (Some("run"), Some("working"), None)
    );
    assert_eq!(
        (end["then"].as_str(), end["answer"].as_str()),
        (Some("done"), Some("Нашла три музея. Один бесплатный."))
    );
    assert_eq!(end["results"][0]["title"], "музеи", "{end}");
    assert_eq!(talk["card"]["id"], format!("work:{}", work.id), "{}", talk["card"]);
    // The last quick answer may go to the agent, when the person may give it work.
    let gives = |talk: &Value| talk["lines"][4].get("give").is_some();
    assert!(!gives(&talk) && gives(&home.get(ANYA_ADMIN, &messages).await.said()));
    let older = home.get(ANYA, &format!("{messages}?limit=2")).await.said();
    assert_eq!(
        (texts(&older["lines"]), texts(&older["steps"]).len(), older["more"].as_bool()),
        (said[3..].to_vec(), 0, Some(true))
    );
    let before = older["lines"][0]["id"].as_i64().unwrap();
    let older = home.get(ANYA, &format!("{messages}?before={before}")).await.said();
    assert_eq!((texts(&older["lines"]), texts(&older["steps"]).len()), (said[..3].to_vec(), 2));

    let chat = work.origin.thread.clone().unwrap();
    let column = home.get(ANYA, &format!("threads/{chat}/messages")).await.said();
    assert_eq!(texts(&column["lines"]), said[..3], "what was said inside it is not here");
    let (row, end) = (&column["lines"][1]["card"], &column["lines"][2]["card"]);
    assert_eq!(
        (row["row"]["id"].as_str(), row["row"]["state"].as_str()),
        (Some(work.id.as_str()), Some("done")),
        "{row}"
    );
    assert_eq!((end.get("row"), end["results"][0]["title"].as_str()), (None, Some("музеи")), "{end}");

    // It goes on: the row moves to where its next run began, and stands once.
    let next = home.run("только бесплатные", ANYA.0);
    let next = home.app.talk.works().update(&next.id, |run| run.task = work.task.clone()).unwrap();
    home.line(&next, Who::Character, "Агент продолжает.", false, |line| {
        line.card = Some(work_card(&next))
    });
    let column = home.get(ANYA, &format!("threads/{chat}/messages")).await.said();
    let rows: Vec<_> =
        column["lines"].as_array().unwrap().iter().map(|line| line["card"]["row"]["work"].as_str()).collect();
    assert_eq!(rows, [None, None, None, Some(next.id.as_str())]);
    assert_eq!(home.get(ANYA, "tasks").await.said()["tasks"].as_array().unwrap().len(), 1);
}

/// What a rule of the talk did («пауза», «какую?») nobody thought: its line names no one, a line written before the rule
/// was left out neither, and there is no question in it for the agent. A question asked by a sheet stands once, as its
/// sheet; and a later run's card has the task's name, not the words it was given.
#[tokio::test]
async fn a_tasks_talk_says_a_thing_once_and_by_its_name() {
    use crate::talk::asked::Kind;
    use crate::talk::works::Question;
    let home = Home::new();
    let work = home.museums();
    let answer = |text: &str, name: &str| {
        home.line(&work, Who::Character, text, true, |line| {
            line.meta = Some(json!({ "by": "own", "kind": "skill", "name": name }));
        })
    };
    let (paused, timer) = (answer("На паузе: найди музеи.", "pause"), answer("Поставила.", "Таймер"));
    let messages = format!("tasks/{}/messages", work.id);
    let find = |talk: &Value, id: i64| -> Value {
        let lines = talk["lines"].as_array().unwrap();
        lines.iter().find(|line| line["id"].as_i64() == Some(id)).cloned().unwrap_or_default()
    };
    let talk = home.get(ANYA_ADMIN, &messages).await.said();
    let (paused, timer) = (find(&talk, paused), find(&talk, timer));
    assert_eq!((paused["text"].as_str(), paused.get("thought")), (Some("На паузе: найди музеи."), None), "{paused}");
    assert_eq!(timer["thought"]["name"], "Таймер", "{timer}");
    assert!(paused.get("give").is_none() && timer.get("give").is_some(), "{talk}");

    let next = home.run("купи билеты на завтра", ANYA.0);
    let asks = |run: &mut Work| {
        run.task = work.task.clone();
        let mut question = Question::new("Купить два билета?".into(), u64::MAX, Kind::Permission);
        question.sheet = Some(json!({ "head": "Купить два билета", "facts": [], "yes": "allow" }));
        run.question = Some(question);
    };
    let next = home.app.talk.works().update(&next.id, asks).unwrap();
    let marked = home.line(&next, Who::Character, "Агент просит разрешения.", false, |line| {
        let mut card = work_card(&next);
        (card["asks"], card["sheet"]) = (json!(true), json!(true));
        line.card = Some(card);
    });
    let talk = home.get(ANYA_ADMIN, &messages).await.said();
    assert_eq!(find(&talk, marked), Value::Null, "its sheet says it");
    assert_eq!(talk["card"]["title"], "найди музеи", "{}", talk["card"]);
    assert_eq!(talk["card"]["card"]["cap"], "Купить два билета", "{}", talk["card"]);
    let now = home.app.talk.works().update(&next.id, |run| run.question = None).unwrap();
    let going = home.get(ANYA_ADMIN, &messages).await.said()["card"].clone();
    assert_eq!(
        (going["title"].as_str(), going["card"]["rows"][0]["text"].as_str()),
        (Some("найди музеи"), Some(now.brief.as_str()))
    );
}

/// Section 11: a task is new to each person from its end until they look at it, whether it left a thing or words alone;
/// a run that ends after they looked is news again, and a stopped one is none. Opening what it made is looking at it.
#[tokio::test]
async fn a_task_is_new_from_its_end_until_its_person_looks_at_it() {
    let home = Home::new();
    let fresh = |row: &Value| row["fresh"].as_bool().unwrap();
    let row = |task: String| {
        let home = &home;
        async move { home.get(ANYA, &format!("tasks/{task}")).await.said()["row"].clone() }
    };
    let ends_as = |work: &Work, state: WorkState| {
        std::thread::sleep(std::time::Duration::from_millis(3));
        home.app.talk.works().update(&work.id, |work| work.state = state).unwrap();
    };
    let look = |path: String| {
        let home = &home;
        async move { home.ask(ANYA, "POST", &path, json!({})).await.said() }
    };

    let words = home.run("сколько стоит вход?", ANYA.0);
    assert!(!fresh(&row(words.id.clone()).await), "it goes");
    look(format!("tasks/{}/seen", words.id)).await;
    ends_as(&words, WorkState::Done);
    assert!(fresh(&row(words.id.clone()).await), "looked at while it went, and ended since");
    assert!(!fresh(&look(format!("tasks/{}/seen", words.id)).await));
    assert!(!fresh(&home.get(ANYA, "tasks").await.said()["tasks"][0]));
    let next = home.run("а для детей?", ANYA.0);
    home.app.talk.works().update(&next.id, |work| work.task = words.id.clone()).unwrap();
    ends_as(&next, WorkState::Failed);
    assert!(fresh(&row(words.id.clone()).await), "its next run ended");

    let stopped = home.run("найди отель", ANYA.0);
    ends_as(&stopped, WorkState::Stopped);
    assert!(!fresh(&row(stopped.id).await), "a person stopped it");

    // Claude Code in a terminal: its person sees the end there. «Следи за этой» makes it news like ours.
    let by_hand = home.run("поправь опечатку", ANYA.0);
    home.app.talk.works().update(&by_hand.id, |work| work.outside = true).unwrap();
    ends_as(&by_hand, WorkState::Done);
    assert!(!fresh(&row(by_hand.id.clone()).await), "begun by hand in its own program");
    home.app.talk.works().update(&by_hand.id, |work| work.watched = true).unwrap();
    assert!(fresh(&row(by_hand.id).await), "a followed one");

    let page = home.run("оформи страницей", ANYA.0);
    let made = home.leaves(&page, &format!("files/work/{}/план.html", page.id), "<p>план</p>");
    ends_as(&page, WorkState::Done);
    assert!(fresh(&row(page.id.clone()).await));
    assert!(!fresh(&look(format!("results/{made}/seen")).await));
    assert!(!fresh(&row(page.id.clone()).await), "what it made was opened");

    // Each person has marks of their own; a deleted task leaves none.
    let shared = home.run("что купить домой?", threads::HOUSEHOLD);
    ends_as(&shared, WorkState::Done);
    look(format!("tasks/{}/seen", shared.id)).await;
    let of_borya = home.get(BORYA, &format!("tasks/{}", shared.id)).await.said();
    assert!(fresh(&of_borya["row"]) && !fresh(&row(shared.id).await), "{of_borya}");
    let marks = |task: &str| threads::task_seen_at(&home.app.db, task, ANYA.0).unwrap();
    assert!(marks(&words.id) > 0);
    home.ask(ANYA, "DELETE", &format!("tasks/{}", words.id), Value::Null).await.said();
    assert_eq!(marks(&words.id), 0);
}

/// Section 16: «Выполнено» by the button, by whoever leads the task; a task deleted leaves no mark.
#[tokio::test]
async fn a_task_is_said_done_by_its_person() {
    let home = Home::new();
    let page = home.run("оформи страницей", ANYA.0);
    home.leaves(&page, &format!("files/work/{}/план.html", page.id), "<p>план</p>");
    home.app.talk.works().update(&page.id, |work| work.state = WorkState::Done).unwrap();
    let row = home.get(ANYA, &format!("tasks/{}", page.id)).await.said()["row"].clone();
    assert_eq!(
        (row["state"].as_str(), row["check"].as_str(), &row["can"]["check"]),
        (Some("done"), Some("waits"), &json!(true))
    );
    let path = format!("tasks/{}/check", page.id);
    let passed = home.ask(ANYA, "POST", &path, json!({ "passed": true })).await.said();
    assert_eq!((passed["check"].as_str(), &passed["fresh"]), (Some("passed"), &json!(false)), "{passed}");
    let back = home.ask(ANYA, "POST", &path, json!({ "passed": false })).await.said();
    assert_eq!(back["check"], "waits");
    home.ask(ANYA, "POST", &path, json!({ "passed": true })).await.said();
    assert!(threads::task_checked(&home.app.db, &page.id).unwrap().is_some_and(|(who, _)| who == ANYA.0));

    let shared = home.run("меню на неделю", threads::HOUSEHOLD);
    home.leaves(&shared, &format!("files/work/{}/меню.html", shared.id), "<p>суп</p>");
    home.app.talk.works().update(&shared.id, |work| work.state = WorkState::Done).unwrap();
    let of_borya = home.get(BORYA, &format!("tasks/{}", shared.id)).await.said();
    assert_eq!((of_borya["row"]["check"].as_str(), &of_borya["row"]["can"]["check"]), (Some("waits"), &json!(false)));
    let refused = home.ask(BORYA, "POST", &format!("tasks/{}/check", shared.id), json!({ "passed": true })).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    home.ask(ANYA, "DELETE", &format!("tasks/{}", page.id), Value::Null).await.said();
    assert_eq!(threads::task_checked(&home.app.db, &page.id).unwrap(), None);
}

/// A thing of the Workshop that waits for a key asks for it on its task's page too: what it is, where it stands, the
/// field and never its value.
#[tokio::test]
async fn a_key_the_workshops_thing_waits_for_is_asked_on_its_tasks_page() {
    let home = Home::new();
    let workshop = &home.app.workshop;
    workshop.create("todo", Some("widget"), Some("Дела"), None).unwrap();
    let mut manifest: Value = serde_json::from_str(&workshop.read("todo", "manifest.json").unwrap()).unwrap();
    manifest["settings"] = json!([{ "key": "token", "type": "string", "title": "Ключ Todoist", "secret": true }]);
    workshop.write("todo", "manifest.json", &manifest.to_string()).unwrap();
    let work = home.run("сделай виджет дел", ANYA.0);
    let makes = |work: &mut Work| {
        (work.executor, work.target) = (WORKSHOP.into(), Some("todo".into()));
    };
    let work = home.app.talk.works().update(&work.id, makes).unwrap();

    let talk = home.get(ANYA, &format!("tasks/{}/messages", work.id)).await.said();
    assert_eq!((talk["draft"]["id"].as_str(), talk["placed"].as_str()), (Some("todo"), Some("draft")), "{talk}");
    let field = &talk["draft"]["fields"][0];
    assert_eq!((field["key"].as_str(), field["secret"].as_bool()), (Some("token"), Some(true)), "{field}");
    assert_eq!(field.get("value"), None, "{field}");
    let plain = home.museums();
    let talk = home.get(ANYA, &format!("tasks/{}/messages", plain.id)).await.said();
    assert_eq!((talk.get("draft"), talk.get("placed")), (None, None), "a task that makes nothing there");
}

/// Only who may give work to an agent begins a task on the page, in a chat they see, by an agent there is.
#[tokio::test]
async fn a_task_is_begun_by_who_may_give_one() {
    let home = Home::new();
    let give = |by: By, body: Value| home.ask(by, "POST", "tasks", body);
    give(ANYA_ADMIN, json!({ "text": "  " })).await.refused(StatusCode::BAD_REQUEST, "Напишите, что поручить.");
    let of_no_chat = json!({ "text": "найди отели", "thread": "t-none" });
    give(ANYA_ADMIN, of_no_chat).await.refused(StatusCode::NOT_FOUND, "");
    let to_nobody = json!({ "text": "найди отели", "agent": "nobody" });
    give(ANYA_ADMIN, to_nobody).await.refused(StatusCode::BAD_REQUEST, "Такого агента нет.");
    give(ANYA, json!({ "text": "найди отели" })).await.refused(StatusCode::FORBIDDEN, "");
    give(ANYA_ADMIN, json!({ "line": 7 })).await.refused(StatusCode::CONFLICT, "");
    assert_eq!(home.get(ANYA, "tasks").await.said()["tasks"], json!([]));
}

/// Another person's task is not there for them. Its own takes another name and another chat, and goes with all it has.
#[tokio::test]
async fn a_task_is_named_moved_and_deleted_by_whose_it_is() {
    let home = Home::new();
    let work = home.museums();
    home.line(&work, Who::Person, "а сколько стоит вход?", true, |_| {});
    let task = format!("tasks/{}", work.id);
    let messages = format!("{task}/messages");
    for (method, path) in [("GET", &task), ("GET", &messages), ("PATCH", &task), ("DELETE", &task)] {
        home.ask(BORYA, method, path, json!({ "title": "x" })).await.refused(StatusCode::NOT_FOUND, "");
    }
    assert_eq!(home.get(BORYA, "tasks").await.said()["tasks"], json!([]));

    home.ask(ANYA, "PATCH", &task, json!({ "title": " " })).await.refused(StatusCode::BAD_REQUEST, "Назовите");
    assert_eq!(home.ask(ANYA, "PATCH", &task, json!({ "title": "Музеи" })).await.said()["title"], "Музеи");
    assert_eq!(home.ask(ANYA, "POST", &format!("{task}/seen"), json!({})).await.said()["fresh"], false);

    let project = home.ask(ANYA, "POST", "threads", json!({ "title": "Поездка" })).await.said()["id"].clone();
    let project = project.as_str().unwrap().to_string();
    let holds = format!("threads/{project}/holds");
    assert_eq!(home.get(ANYA, &holds).await.said(), json!({ "tasks": 0, "results": 0 }));
    let row = home.ask(ANYA, "POST", &format!("{task}/move"), json!({ "thread": project })).await.said();
    assert_eq!(row["project"]["title"], "Поездка", "{row}");
    assert_eq!(home.get(ANYA, &holds).await.said(), json!({ "tasks": 1, "results": 1 }));
    home.get(BORYA, &holds).await.refused(StatusCode::NOT_FOUND, "");
    let of_project = home.get(ANYA, &format!("tasks?project={project}")).await.said();
    assert_eq!(of_project["tasks"].as_array().unwrap().len(), 1);
    let chat = work.origin.thread.clone().unwrap();
    assert_eq!(home.get(ANYA, &format!("threads/{chat}/messages")).await.said()["lines"], json!([]));

    let gone = home.ask(ANYA, "DELETE", &task, Value::Null).await.said();
    assert_eq!(gone, json!({ "deleted": true, "results": 1 }));
    home.get(ANYA, &task).await.refused(StatusCode::NOT_FOUND, "");
    assert_eq!(home.get(ANYA, &holds).await.said(), json!({ "tasks": 0, "results": 0 }));
    assert_eq!(home.get(ANYA, "results").await.said()["results"], json!([]));
    let left = home.get(ANYA, &format!("threads/{project}/messages")).await.said();
    assert_eq!(
        texts(&left["lines"]),
        ["найди музеи", "Отдал агенту.", "Нашла три музея."],
        "the chat keeps its own lines"
    );
}
