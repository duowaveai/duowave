//! The samples both phone apps are built and tested against (docs/plans/phone-tasks/samples): each is what this gateway
//! itself answers to a phone, over a made-up home. An answer of another shape than its sample fails here, so a change of
//! the wire is seen before a phone sees it. `WRITE_PHONE_SAMPLES=1 cargo test -p duowave --lib phone_samples` writes
//! them again.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::Request;
use base64::Engine;
use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::results_routes::{Home, ANYA};
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;
use crate::course::{self, kinds, Event, How};
use crate::mcp::sheet;
use crate::platform::http::UpOrigin;
use crate::talk::chat::work_card;
use crate::talk::executor::{ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Put, Reporter, Started};
use crate::talk::plans::{EntryState, PlanEntry, PlanFrom};
use crate::talk::ready::Answer;
use crate::talk::system::stand_in::StandIn;
use crate::talk::system::{Can, Expects, Hold, Question, Reply};
use crate::talk::threads::{self, NewMessage, Who};
use crate::talk::works::{End, NewWork, Work, WorkCard, WorkResult, WorkState, TOUCH};
use crate::talk::{Activator, Origin};
use crate::utils::time::now_ms;

/// What the apps say of themselves: the parts of a card they draw.
const PARTS: &str = "android/1.0; parts=big,delta,cap,rows,progress,buttons,choice,input,toggle,empty";

/// The home's own agent.
const AGENT: &str = "agent-5a2f9c7d1e30";

/// A picture of one point.
const PHOTO: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mOQ798MAAIyAWIytxAtAAAAAElFTkSuQmCC";

impl Home {
    /// A request as an admin's phone sends it over its line, away from home.
    async fn phone(&self, method: &str, path: &str, body: Value) -> Value {
        let sent = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder().method(method).uri(format!("/api/v1/{path}"));
        let request = request.header("content-type", "application/json").header("accept-language", "ru");
        let mut request = request.header("x-duowave-client", PARTS).body(sent).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let principal = user_principal(ANYA.0, "Аня", Role::Admin, None);
        request.extensions_mut().insert(UpOrigin { entry: "phone-1".into(), principal, near: false, phone: true });
        self.send(request).await.said()
    }

    fn says(&self, work: &Work, who: Who, text: &str, more: impl FnOnce(&mut NewMessage)) -> i64 {
        let mut line = NewMessage {
            thread: work.origin.thread.clone().unwrap(),
            at: now_ms(),
            who: Some(who),
            text: text.into(),
            task: Some(work.task.clone()),
            ..NewMessage::default()
        };
        more(&mut line);
        threads::append(&self.app.db, line).unwrap().unwrap().id
    }

    /// The next run of a task, or its first one, in this chat, led by this system: the phrase and the line that says the
    /// run began.
    fn begins(&self, by: &StandIn, words: &str, project: &str, task: Option<(&Work, Value)>, title: &str) -> Work {
        let run = self.run(words, ANYA.0);
        let run = self.app.talk.works().update(&run.id, |work| {
            work.origin.thread = Some(project.into());
            (work.title, work.system) = (title.into(), Some(by.id.clone()));
            work.target = Some(format!("{}/{}", by.id, there(work)));
            if let Some((first, _)) = &task {
                (work.task, work.origin.task) = (first.task.clone(), Some(first.task.clone()));
            }
        });
        let run = run.unwrap();
        // The words and the answer to them are of one request: by it the talk beside a result finds both.
        let request = Some(format!("q-{}", run.id));
        self.says(&run, Who::Person, words, |line| {
            (line.request, line.meta) = (request.clone(), Some(json!({ "via": "voice" })));
            line.side = task.is_some();
            line.about = task.as_ref().map(|(_, about)| about.clone());
        });
        let began = if task.is_some() { "Меняю." } else { "Отдал агенту." };
        self.says(&run, Who::Character, began, |line| {
            (line.request, line.card) = (request, Some(work_card(&run)));
            line.side = task.is_some();
        });
        run
    }

    /// Who leads the tasks: what it asks and tells of them comes to the hub as from a real one.
    fn leads(&self, id: &str, title: &str, can: Can) -> Arc<StandIn> {
        let mut system = StandIn::new(id, can);
        system.title = Some(title.into());
        let system = Arc::new(system);
        self.app.systems.add(system.clone());
        system
    }

    /// A system asks about a work, and the chat, which hears of it beside the test, has written the question down whole.
    async fn asks(&self, by: &StandIn, work: &Work, question: Question) {
        let written = || {
            let sheets = threads::sheet_lines(&self.app.db, &work.id).unwrap().len();
            threads::work_lines(&self.app.db, &work.id).unwrap().len() + sheets
        };
        let whole = written() + 1 + usize::from(question.sheet.is_some());
        by.asks(&there(work), question);
        let heard = async {
            while written() < whole {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), heard).await.expect("the question in the talk");
    }

    fn plan(&self, work: &Work, entries: &[&str], done: usize) {
        // A step takes a while: `took` is 0 only of several ticked off at once.
        std::thread::sleep(Duration::from_millis(2));
        let state = |at: usize| match at {
            at if at < done => EntryState::Done,
            at if at == done => EntryState::Working,
            _ => EntryState::Pending,
        };
        let entries = entries.iter().enumerate().map(|(at, text)| PlanEntry::new(*text, state(at))).collect();
        self.app.talk.plan_set(&work.id, entries, None, PlanFrom::Native).unwrap();
    }

    fn over(&self, work: &Work, state: WorkState, line: &str, whole: &str) {
        let ended = |work: &mut Work| {
            let result = WorkResult { line: line.into(), data: Some(whole.into()), ..WorkResult::default() };
            (work.state, work.ended_at, work.result) = (state, Some(now_ms()), Some(result));
        };
        let work = self.app.talk.works().update(&work.id, ended).unwrap();
        self.says(&work, Who::Character, line, |line| line.card = Some(work_card(&work)));
    }

    /// A task a person paused at a step of its plan, and «Сейчас» with it.
    async fn paused(&self, by: &StandIn, project: &str) -> Value {
        let work = self.begins(by, "собери список вещей", project, None, "Вещи в дорогу");
        self.plan(&work, &["Узнать погоду", "Собрать список", "Проверить багаж"], 1);
        self.app.talk.works().update(&work.id, |work| work.state = WorkState::Paused).unwrap();
        self.phone("GET", "client/now", Value::Null).await
    }

    /// A question asked inside a task and answered at once by the quick model.
    fn quickly(&self, work: &Work, asked: &str, answer: &str) {
        let request = Some(format!("quick-{}", work.id));
        self.says(work, Who::Person, asked, |line| (line.request, line.side) = (request.clone(), true));
        self.says(work, Who::Character, answer, |line| {
            (line.request, line.side) = (request.clone(), true);
            line.meta = Some(json!({ "by": "face", "kind": "model" }));
        });
    }
}

/// ScreenWave as the hub sees it, without a screen: it types at this moment, and takes any answer.
struct Hands;

impl Executor for Hands {
    fn name(&self) -> &'static str {
        TOUCH
    }
    fn listen(&self, _reports: Reporter) {}
    fn start(&self, _work: &Work) -> Result<Started, String> {
        Err("it has no screen".into())
    }
    fn add(&self, _work: &Work, _text: &str) -> bool {
        true
    }
    fn thing(&self, _name: &str) -> Option<Started> {
        None
    }
    fn open<'a>(&'a self, _target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        Box::pin(async { Err(Closed::Failed("it has no things".into())) })
    }
    fn status(&self, _work: &Work) -> Option<Doing> {
        Some(Doing::Writing)
    }
    fn says(&self, _work: &Work) -> Option<String> {
        Some("Печатаю текст".into())
    }
    fn details(&self, _work: &Work) -> Option<String> {
        None
    }
    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        Box::pin(async { Facts::default() })
    }
    fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        Box::pin(async { Ok(Put::Parked) })
    }
    fn stop(&self, _work: &Work) -> bool {
        true
    }
    fn running(&self, _work: &Work) -> Option<bool> {
        Some(true)
    }
    fn pausable(&self, _work: &Work) -> bool {
        true
    }
    fn answer_reply(&self, _work: &Work, _reply: Reply, _by_voice: bool) -> Result<(), NotAnswered> {
        Ok(())
    }
}

impl Home {
    /// A command for the screen, said in this chat, and the line that says ScreenWave began.
    fn touches(&self, words: &str, title: &str, thread: &str) -> Work {
        let run = self.app.talk.works().create(NewWork {
            kind: TOUCH,
            face: None,
            executor: TOUCH.into(),
            target: Some(format!("t-{}", title.chars().count())),
            title: title.into(),
            brief: words.into(),
            origin: Origin::computer(Activator::Text)
                .of(&user_principal(ANYA.0, "Аня", Role::Admin, None))
                .in_thread(Some(thread.into())),
            again: false,
        });
        self.says(&run, Who::Person, words, |line| line.meta = Some(json!({ "via": "voice" })));
        self.says(&run, Who::Character, "Делаю на экране.", |line| line.card = Some(work_card(&run)));
        run
    }

    /// A step as ScreenWave writes it (crates/duowave-pc/src/touch/work.rs, `course`).
    fn step(&self, work: &Work, what: &str, text: &str, app: &str, effect: &str) {
        std::thread::sleep(Duration::from_millis(2));
        let actions = usize::from(what == "act");
        let data = json!({ "what": what, "name": app, "effect": effect, "actions": actions, "failed": false, "ms": 1 });
        let event = Event::new(course::NONE, kinds::TOUCH_STEP, course::DUOWAVE, How::Seen);
        self.app.db.course().write(event.work(work.id.clone()).text(text.to_string()).data(data));
    }
}

/// A path's steps under numbers of their own: an event's number is the log's, and other parts write there too.
fn numbered(mut path: Value) -> Value {
    let steps = path["stages"].as_array_mut().unwrap().iter_mut().flat_map(|stage| stage["steps"].as_array_mut());
    for (nth, step) in steps.flatten().enumerate() {
        step["id"] = json!(501 + nth);
    }
    path
}

/// A work's id in the system that leads it.
fn there(work: &Work) -> String {
    format!("dw-{}", work.id)
}

/// A system's own question, with the answers it takes.
fn choice(text: &str, options: [&str; 2]) -> Question {
    Question {
        id: "q-1".into(),
        text: text.into(),
        expects: Expects::Choice { options: options.map(str::to_string).into() },
        dangerous: false,
        sheet: None,
        own: true,
        wait_ms: Some(300_000),
        step: None,
    }
}

/// The home's own agent asks before a command, as its link does (mcp/agent_link.rs, `ask_approval`).
fn before(id: &str, command: &str, why: &str) -> Question {
    let hub = sheet::Hub::command("ДиВи".into(), None, command.into(), Some(why.into()));
    Question {
        id: id.into(),
        text: why.into(),
        expects: Expects::YesNo,
        dangerous: true,
        sheet: Some(sheet::build(None, hub)),
        own: false,
        wait_ms: Some(300_000),
        step: Some(command.into()),
    }
}

/// Every answer the note for the phones shows (docs/plans/phone-tasks/README.md), by its file's name.
async fn answers(home: &Home) -> BTreeMap<&'static str, Value> {
    // It writes a question and a sheet into the talk as they are asked.
    home.app.chat.start();
    let project = home.phone("POST", "talk/threads", json!({ "title": "Поездка в Лиссабон" })).await;
    let project = project["id"].as_str().unwrap().to_string();
    let can = StandIn::full("").can;
    let coder = home.leads("claude-code", "Claude Code", can.clone());
    // The home's own agent, in its box: a task of its is named by the app's own words (`agent.place`).
    let can = Can { places: false, open: false, anywhere: true, takes: true, build: true, hold: Hold::Cut, ..can };
    let agent = home.leads(AGENT, "Агент", can);

    // Done: three results, a question inside it answered at once.
    let trains = home.begins(&agent, "сравни рейсы из Лиссабона в Порту", &project, None, "Рейсы в Порту");
    for done in 0..=2 {
        home.plan(&trains, &["Найти рейсы", "Сверить багаж"], done);
    }
    let table = "Рейс;Вылет;Цена\nTP 1953;18:30;66 €\nFR 2099;21:45;25 €\n";
    home.leaves(&trains, &format!("files/work/{}/Рейсы.csv", trains.id), table);
    home.leaves(
        &trains,
        &format!("files/work/{}/Заметки.md", trains.id),
        "# Багаж\n\n- С багажом выгоднее **18:30**\n",
    );
    let photo = base64::engine::general_purpose::STANDARD.decode(PHOTO).unwrap();
    home.leaves(&trains, &format!("files/work/{}/Набережная.png", trains.id), photo);
    let flights = json!([["TP 1953", "66 €"], ["FR 2099", "25 €"]]);
    let card = WorkCard {
        title: Some("Два рейса".into()),
        parts: json!({ "cap": "Завтра вечером", "table": { "head": ["Рейс", "Цена"], "rows": flights } }),
        words: "TP 1953 66 €, FR 2099 25 €".into(),
        ..WorkCard::default()
    };
    home.app.talk.show_card(&trains.id, card).unwrap();
    let said = "Самый дешёвый в 21:45 за 25 €.\n\nС багажом выгоднее 18:30.";
    home.over(&trains, WorkState::Done, "Самый дешёвый в 21:45 за 25 €.", said);
    home.quickly(&trains, "а поезд сколько идёт?", "Два часа пятьдесят минут.");

    // Failed, in the same project.
    let hotel = home.begins(&coder, "напиши письмо в гостиницу", &project, None, "Письмо в гостиницу");
    home.over(&hotel, WorkState::Failed, "Почта не открылась.", "Почта не открылась: войдите в неё ещё раз.");

    // Waits for the person: a page of two versions, changed by words about a place of it.
    let steps = ["Прочитать план", "Собрать страницу", "Подобрать отель"];
    let first = home.begins(&coder, "собери план на Лиссабон на четыре дня", &project, None, "Лиссабон на четыре дня");
    let page = format!("files/work/{}/index.html", first.id);
    let site = |days: &str| format!("<html><head><title>Лиссабон</title></head><body><h1>{days}</h1></body></html>");
    let lisbon = home.leaves(&first, &page, site("Три дня"));
    home.over(&first, WorkState::Done, "Собрал страницу с планом.", "Собрал страницу с планом на три дня.");
    let about =
        json!({ "result": lisbon, "version": 1, "place": { "text": "День 3, Синтра", "path": "main>h2:nth(3)" } });
    let words = "добавь четвёртый день и подбери отель";
    let second = home.begins(&coder, words, &project, Some((&first, about)), "Лиссабон на четыре дня");
    home.leaves(&second, &page, site("Четыре дня"));
    home.plan(&second, &steps, 2);
    home.asks(&coder, &second, choice("Какой отель взять?", ["Мемориа, 96 €", "Каза, 118 €"])).await;

    // An answer of the chat, kept by a tap.
    let quick = home.says(&trains, Who::Character, "Мост Луиша I: **1886** год.", |line| line.task = None);
    let kept = home.phone("POST", "talk/results", json!({ "line": quick })).await;

    // Asks before a command: one was allowed at the computer, the next one waits.
    let cost = home.begins(&agent, "посчитай, во сколько обойдётся поездка", &project, None, "Стоимость поездки");
    home.asks(&agent, &cost, before("ap-1", "pip install tabulate", "Ставит программу из интернета")).await;
    let admin = user_principal(ANYA.0, "Аня", Role::Admin, None);
    let said = home.app.talk.answer_work(Origin::computer(Activator::Text).of(&admin), &cost.id, Answer::Yes).await;
    assert_eq!(said.as_deref(), Some("Разрешаю."));
    agent.settled(&there(&cost), "ap-1", "allowed");
    agent.tail(&there(&cost), "tabulate установлена");
    let count =
        "python3 cost.py \\\n  --flights \"Рейсы.csv\" \\\n  --nights 3 --people 2 \\\n  --out \"Стоимость.csv\"";
    home.asks(&agent, &cost, before("ap-2", count, "Запускает программу, которую написал сам")).await;

    // The app on the computer took a small picture of the page's newest version.
    home.taken(&home.ticket().await);

    let listed = home.phone("GET", "talk/results", Value::Null).await;
    let named = |title: &str| {
        let found = listed["results"].as_array().unwrap().iter().find(|one| one["title"] == title);
        found.unwrap_or_else(|| panic!("{title} in {listed}"))["id"].as_str().unwrap().to_string()
    };
    let (table, notes) = (named("Рейсы"), named("Заметки"));
    let (photo, card) = (named("Набережная"), named("Два рейса"));
    let task = |work: &Work, more: &str| format!("talk/tasks/{}{more}", work.task);
    let get = |path: String| async move { home.phone("GET", &path, Value::Null).await };
    BTreeMap::from([
        ("now", get("client/now".into()).await),
        ("tasks", get("talk/tasks".into()).await),
        ("task", get(task(&first, "")).await),
        ("task-talk-asks", get(task(&first, "/messages")).await),
        ("task-talk-done", get(task(&trains, "/messages")).await),
        ("task-talk-sheet", get(task(&cost, "/messages")).await),
        ("thread-with-tasks", get(format!("talk/threads/{project}/messages")).await),
        ("thread-holds", get(format!("talk/threads/{project}/holds")).await),
        ("results", listed.clone()),
        ("result-kept", kept),
        ("result", get(format!("talk/results/{lisbon}")).await),
        ("result-old-version", get(format!("talk/results/{lisbon}?version=1")).await),
        (
            "result-page",
            home.phone("POST", &format!("talk/results/{lisbon}/page"), json!({ "at": "duowave-panel://panel" })).await,
        ),
        ("result-card", get(format!("talk/results/{card}")).await),
        ("result-media", get(format!("talk/results/{photo}/media")).await),
        ("result-text-table", get(format!("talk/results/{table}/text")).await),
        ("result-text-markdown", get(format!("talk/results/{notes}/text")).await),
        ("task-renamed", home.phone("PATCH", &task(&hotel, ""), json!({ "title": "Письмо в отель" })).await),
        ("task-deleted", home.phone("DELETE", &task(&hotel, ""), Value::Null).await),
        // The last one: it changes the home the others are of.
        ("now-paused", home.paused(&coder, &project).await),
    ])
}

/// The path of a screen run (section 6a of the note), over a home of its own, so the other samples stay as they are: a
/// run that ended, with a question answered inside it, and one that goes.
async fn paths(home: &Home) -> [(&'static str, Value); 3] {
    home.app.chat.start();
    home.app.talk.add_executor(Arc::new(Hands));
    let screen = home.phone("POST", "talk/threads", json!({ "title": "Почта" })).await;
    let screen = screen["id"].as_str().unwrap().to_string();
    let steps = ["Открыть почту", "Написать письмо", "Отправить"];
    let sent = home.touches("напиши Ане письмо о встрече", "Письмо Ане", &screen);
    home.step(&sent, "look", "", "Finder", "none");
    home.plan(&sent, &steps, 0);
    home.step(&sent, "open", "Открываю «Почту»", "Почта", "none");
    home.plan(&sent, &steps, 1);
    home.step(&sent, "act", "Нажимаю «Написать»", "Почта", "none");
    home.step(&sent, "type", "Печатаю текст", "Почта", "none");
    home.plan(&sent, &steps, 2);
    let wait = Duration::from_secs(300);
    let target = sent.target.clone().unwrap();
    home.app.talk.ask_on(TOUCH, &target, "ScreenWave", "Отправить письмо Ане?", Some(Expects::YesNo), true, wait);
    std::thread::sleep(Duration::from_millis(2));
    home.app
        .talk
        .answer_work(
            Origin::computer(Activator::Text).of(&user_principal(ANYA.0, "Аня", Role::Admin, None)),
            &sent.id,
            Answer::Yes,
        )
        .await
        .unwrap();
    home.step(&sent, "act", "Нажимаю «Отправить»", "Почта", "send");
    home.plan(&sent, &steps, 3);
    home.over(&sent, WorkState::Done, "Письмо отправлено.", "Письмо отправлено.");
    let going = home.touches("ответь на письмо из гостиницы", "Ответ гостинице", &screen);
    let steps = ["Найти письмо", "Написать ответ", "Показать вам"];
    home.plan(&going, &steps, 0);
    home.step(&going, "act", "Открываю письмо из гостиницы", "Почта", "none");
    home.plan(&going, &steps, 1);
    home.step(&going, "act", "Нажимаю «Ответить»", "Почта", "none");
    let path = |work: &Work| {
        let path = format!("talk/works/{}/path", work.id);
        async move { numbered(home.phone("GET", &path, Value::Null).await) }
    };
    let (path_done, path_going) = (path(&sent).await, path(&going).await);
    // The chat has the same path without its steps, on the line that tells of the run first.
    let with_path = home.phone("GET", &format!("talk/threads/{screen}/messages"), Value::Null).await;
    let short: Vec<&Value> = with_path["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| &line["card"]["path"])
        .filter(|it| !it.is_null())
        .collect();
    assert_eq!(short.len(), 2, "{with_path}");
    assert!(short.iter().all(|path| path["stages"][0].get("steps").is_none()), "{with_path}");
    assert_eq!((&short[0]["state"], &short[0]["acts"]), (&json!("done"), &json!(4)), "{path_done}");
    [("path-done", path_done), ("path-going", path_going), ("thread-with-path", with_path)]
}

/// What is open on a phone is what its own ear speaks about; this computer's screen stays its own.
#[tokio::test]
async fn a_phone_says_what_is_open_on_its_own_screen() {
    let home = Home::new();
    let work = home.run("собери план", ANYA.0);
    let open = |device: &str| home.app.chat.open_now(device).and_then(|place| place.task);
    let phone = format!("{}phone-1", crate::core::origin::PHONE_PREFIX);
    home.phone("PUT", "talk/focus", json!({ "task": work.task })).await;
    assert_eq!((open(&phone).as_ref(), open(crate::talk::COMPUTER)), (Some(&work.task), None));
    home.ask(ANYA, "PUT", "focus", json!({ "task": work.task })).await.said();
    home.phone("PUT", "talk/focus", json!({ "task": null })).await;
    assert_eq!((open(&phone), open(crate::talk::COMPUTER).as_ref()), (None, Some(&work.task)));
}

/// The ids given so far, the same number for one id in every sample: they differ from run to run.
#[derive(Default)]
struct Ids(Vec<String>);

impl Ids {
    fn steady(&mut self, text: &str) -> String {
        let mut out = String::new();
        // An id stands between marks that no id has.
        for part in text.split_inclusive(['/', ':', '.']) {
            let word = part.trim_end_matches(['/', ':', '.']);
            let id = word.rsplit_once('-').map_or(word, |(_, id)| id);
            let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
            if !matches!(id.len(), 12 | 32 | 48) || !id.bytes().all(hex) {
                out.push_str(part);
                continue;
            }
            let place = self.0.iter().position(|known| known == id).unwrap_or(self.0.len());
            if place == self.0.len() {
                self.0.push(id.into());
            }
            out.push_str(&part.replace(id, &format!("{:0width$x}", place + 1, width = id.len())));
        }
        // The piece of an id the name of a project's folder ends with.
        for (place, id) in self.0.iter().enumerate().filter(|(_, id)| id.len() == 12) {
            out = out.replace(&format!("_{}", &id[..6]), &format!("_{}", &format!("{:012x}", place + 1)[..6]));
        }
        out
    }
}

/// The answer with every text and every moment of it told this way.
fn told(value: &Value, text: &mut dyn FnMut(&str) -> String, moment: &dyn Fn(u64) -> u64) -> Value {
    match value {
        Value::String(words) => Value::String(text(words)),
        Value::Number(number) => {
            number.as_u64().filter(|at| *at > 1_600_000_000_000).map_or_else(|| value.clone(), |at| json!(moment(at)))
        }
        Value::Array(items) => items.iter().map(|item| told(item, text, moment)).collect(),
        Value::Object(fields) => {
            let told = |(key, value): (&String, &Value)| match key.as_str() {
                // How long a step took: here, a few milliseconds. None of several ticked off at once.
                "took" if *value != json!(0) => (key.clone(), json!(90_000)),
                _ => (key.clone(), told(value, text, moment)),
            };
            Value::Object(fields.iter().map(told).collect())
        }
        _ => value.clone(),
    }
}

#[tokio::test]
async fn the_phones_samples_are_what_this_gateway_answers() {
    /// 23.12.2026, 07:00 UTC: a moment of the test becomes a minute after it.
    const MORNING: u64 = 1_798_009_200_000;
    let began = now_ms();
    let home = Home::new();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/plans/phone-tasks/samples");
    let write = std::env::var_os("WRITE_PHONE_SAMPLES").is_some();
    // The public tree goes without docs/plans (scripts/release/exclude.txt): nothing to compare with there.
    if !write && !folder.is_dir() {
        return;
    }
    let answers = answers(&home).await;
    // The phones show a question once by this: its line and its card say it in the same words.
    let lines = answers["task-talk-asks"]["lines"].as_array().unwrap();
    let asks = lines.iter().find(|line| line["card"]["asked"] == true).unwrap();
    let cards = answers["now"].to_string();
    assert!(cards.contains(&format!("\"cap\":{}", asks["text"])), "{asks} in {cards}");
    let mut ids = Ids::default();
    // The first two numbers, whatever the samples hold: the project's and the agent's.
    for known in [answers["thread-with-tasks"]["thread"]["id"].as_str().unwrap(), AGENT] {
        ids.steady(known);
    }
    for (name, answer) in answers.into_iter().chain(paths(&Home::new()).await) {
        let file = folder.join(format!("{name}.json"));
        if write {
            let minutes = |at: u64| match at.saturating_sub(began) {
                far @ 100_000.. => MORNING + far + 3_600_000,
                ms => MORNING + (ms + 1) * 60_000,
            };
            let whole = json!({ "message": told(&answer, &mut |text| ids.steady(text), &minutes), "code": 200 });
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(&file, serde_json::to_string_pretty(&whole).unwrap() + "\n").unwrap();
            continue;
        }
        let kept = std::fs::read_to_string(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
        let kept: Value = serde_json::from_str(&kept).unwrap();
        let kept = told(&kept["message"], &mut |text| text.to_string(), &|_| 0);
        let now = told(&answer, &mut |text| ids.steady(text), &|_| 0);
        assert_eq!(now, kept, "{name}: the answer changed. Tell the phones, then write the samples again");
    }
}
