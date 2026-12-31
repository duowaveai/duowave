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
use image::ImageFormat;
use serde_json::{json, Value};

use super::results_routes::{Answer as Got, Home, ANYA};
use crate::core::danger::{Danger, Place};
use crate::core::identity::principal::user_principal;
use crate::core::identity::Role;
use crate::course::{self, kinds, Event, How};
use crate::door::Doing;
use crate::mcp::sheet;
use crate::platform::http::UpOrigin;
use crate::talk::chat::work_card;
use crate::talk::executor::{self, ByVoice, Closed, Executor, Facts, NotAnswered, Put, Reporter, Started};
use crate::talk::given::Whose;
use crate::talk::marks::{State, Told};
use crate::talk::plans::{EntryState, PlanEntry, PlanFrom};
use crate::talk::ready::Answer;
use crate::talk::system::stand_in::StandIn;
use crate::talk::system::{Can, Expects, Hold, Question, Reply, SystemEvent, SystemState};
use crate::talk::threads::{self, NewMessage, Who};
use crate::talk::works::{End, NewWork, Work, WorkCard, WorkResult, WorkState, TOUCH};
use crate::talk::{Activator, Origin};
use crate::utils::time::now_ms;

/// What the apps say of themselves: the parts of a card they draw.
pub(super) const PARTS: &str = "android/1.0; parts=big,delta,cap,rows,progress,buttons,choice,input,toggle,empty";

/// An app that draws the cards' things too (docs/plans/phone-cards/README.md, section 3).
const PARTS_WITH_THINGS: &str =
    "android/1.0; parts=big,delta,cap,rows,progress,buttons,choice,input,toggle,empty,tiles,items,table";

/// An app that draws a card as a line of the chat too (section 6c of docs/plans/phone-tasks/README.md).
fn draws_lines() -> String {
    format!("{PARTS_WITH_THINGS}; lines=result")
}

/// The home's own agent.
const AGENT: &str = "agent-5a2f9c7d1e30";

/// A picture of one point.
const PHOTO: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mOQ798MAAIyAWIytxAtAAAAAElFTkSuQmCC";

impl Home {
    /// A request as an admin's phone sends it over its line, away from home.
    pub(super) async fn phone(&self, method: &str, path: &str, body: Value) -> Value {
        self.phone_with(PARTS, method, path, body).await
    }

    /// The same from an app that names these parts.
    async fn phone_with(&self, parts: &str, method: &str, path: &str, body: Value) -> Value {
        self.phone_sends(parts, false, method, path, body).await.said()
    }

    pub(super) async fn phone_sends(&self, parts: &str, near: bool, method: &str, path: &str, body: Value) -> Got {
        // Counted aside in a home: here every answer has them.
        self.app.talk.results().unwrap().history().count_hashes();
        let sent = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder().method(method).uri(format!("/api/v1/{path}"));
        let request = request.header("content-type", "application/json").header("accept-language", "ru");
        let mut request = request.header("x-duowave-client", parts).body(sent).unwrap();
        request.extensions_mut().insert(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0))));
        let principal = user_principal(ANYA.0, "Аня", Role::Admin, None);
        request.extensions_mut().insert(UpOrigin { entry: "phone-1".into(), principal, near, phone: true });
        self.send(request).await
    }

    /// A small picture the app sends before the mark it goes with: its id.
    async fn phone_picture(&self, name: &str, bytes: Vec<u8>) -> Value {
        self.send_to(ANYA, &format!("/files?name={name}"), "image/jpeg", bytes).await.said()["id"].clone()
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
    pub(super) fn begins(
        &self,
        by: &StandIn,
        words: &str,
        project: &str,
        task: Option<(&Work, Value)>,
        title: &str,
    ) -> Work {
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
    pub(super) fn leads(&self, id: &str, title: &str, can: Can) -> Arc<StandIn> {
        let mut system = StandIn::new(id, can);
        system.title = Some(title.into());
        let system = Arc::new(system);
        self.app.systems.add(system.clone());
        system
    }

    /// A system asks about a work, and the chat, which hears of it beside the test, has written the question down whole.
    pub(super) async fn asks(&self, by: &StandIn, work: &Work, question: Question) {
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
    fn status(&self, _work: &Work) -> Option<executor::Doing> {
        Some(executor::Doing::Writing)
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
    fn answer_reply(&self, _work: &Work, _reply: Reply) -> Result<(), NotAnswered> {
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
        danger: None,
        sheet: None,
        own: true,
        wait_ms: Some(300_000),
        step: None,
        aloud_after_ms: None,
        home: false,
        about: None,
    }
}

/// The home's own agent asks before a command, as its link does (mcp/agent_link.rs, `ask_approval`).
pub(super) fn before(id: &str, command: &str, why: &str) -> Question {
    let hub = sheet::Hub::command("ДиВи".into(), None, command.into(), Some(why.into()));
    Question {
        id: id.into(),
        text: why.into(),
        expects: Expects::YesNo,
        dangerous: true,
        danger: Some(Danger::Command),
        sheet: Some(sheet::build(None, hub)),
        own: false,
        wait_ms: Some(300_000),
        step: Some(command.into()),
        aloud_after_ms: None,
        home: false,
        about: None,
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
    let at_home = Origin::computer(Activator::Text).of(&admin).from_place(Place::Window);
    let said = home.app.talk.answer_work(at_home, &cost.id, Answer::Yes).await;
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
    home.app.talk.ask_on(
        TOUCH,
        &target,
        "ScreenWave",
        "Отправить письмо Ане?",
        Some(Expects::YesNo),
        Some(Danger::Outside),
        wait,
    );
    std::thread::sleep(Duration::from_millis(2));
    home.app
        .talk
        .answer_work(
            Origin::computer(Activator::Text)
                .of(&user_principal(ANYA.0, "Аня", Role::Admin, None))
                .from_place(Place::Window),
            &sent.id,
            Answer::Yes,
        )
        .await
        .unwrap();
    home.step(&sent, "act", "Нажимаю «Отправить»", "Почта", "send");
    home.plan(&sent, &steps, 3);
    let whose = Whose { owner: ANYA.0.into(), thread: None, from: Some("ScreenWave".into()) };
    let frame = picture(1280, 800, ImageFormat::Jpeg);
    let frame = home.app.chat.given().unwrap().hold(&frame, Some("Последний снимок экрана.jpg"), &whose);
    home.app.chat.note_frame(&sent.id, frame.as_ref());
    home.over(&sent, WorkState::Done, "Письмо отправлено.", "Письмо отправлено.");
    // The chat hears of the end beside the test: it keeps the path with its last screenshot, then writes its own line.
    let told = threads::work_lines(&home.app.db, &sent.id).unwrap().len();
    let heard = async {
        while threads::work_lines(&home.app.db, &sent.id).unwrap().len() == told {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), heard).await.expect("the end in the talk");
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
    let path_done = path(&sent).await;
    assert!(path_done["frame"].is_object(), "{path_done}");
    let path_going = path(&going).await;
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

/// What tasks do now (section 5a of the note), over a home of its own: a row read again at `work.doing`, of an agent
/// that reads a page and of one that asks a connection, with a plan.
async fn doings(home: &Home) -> [(&'static str, Value); 2] {
    let project = home.phone("POST", "talk/threads", json!({ "title": "Синтезатор" })).await;
    let project = project["id"].as_str().unwrap().to_string();
    let agent = home.leads(AGENT, "Агент", StandIn::full("").can);
    let row = |work: &Work, doing: Doing| {
        agent.tell_all(SystemEvent::Doing { work: there(work), doing: Some(doing) });
        let path = format!("talk/works/{}/row", work.id);
        async move { home.phone("GET", &path, Value::Null).await }
    };
    let find = home.begins(&agent, "найди синтезатор до тысячи евро", &project, None, "Синтезатор до 1000 €");
    let page = row(&find, Doing::page("https://www.thomann.example/ie/synthesizers.html?price=1000")).await;
    let plan = home.begins(&agent, "собери мои дела на неделю", &project, None, "Дела на неделю");
    home.plan(&plan, &["Прочитать календарь", "Собрать дела", "Сделать страницу"], 1);
    let asks = row(&plan, Doing::at(Some("Календарь"))).await;
    [("task-row-doing", page), ("task-row-doing-plan", asks)]
}

/// A picture of these sides.
fn picture(wide: u32, high: u32, format: ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(wide, high, image::Rgb([90, 130, 170])).write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// What answers show (section 6b of the note), over a home of its own: a picture alone, a table and a sound together, a
/// thing that is only held, and one that was given and not shown.
async fn shown(home: &Home) -> [(&'static str, Value); 5] {
    let chat = &home.app.chat;
    let thread = home.phone("POST", "talk/threads", json!({ "title": "Сцена" })).await;
    let thread = thread["id"].as_str().unwrap().to_string();
    let given = chat.given().unwrap();
    let hold = |bytes: &[u8], name: &str, from: &str| {
        let whose = Whose { owner: ANYA.0.into(), thread: None, from: Some(from.into()) };
        given.hold(bytes, Some(name), &whose).unwrap().id.clone()
    };
    // Each line at a moment of its own: the results go by it.
    let says = |text: &str, meta: Value| {
        std::thread::sleep(Duration::from_millis(2));
        let line = NewMessage {
            thread: thread.clone(),
            at: now_ms(),
            who: Some(Who::Character),
            text: text.into(),
            meta: Some(meta),
            ..NewMessage::default()
        };
        threads::append(&home.app.db, line).unwrap().unwrap().id
    };
    let unshown = |id: &str, look: &str| json!({ "unshown": { "id": id, "look": look } });
    let show = |line: i64, id: String| async move {
        home.phone("POST", &format!("talk/messages/{line}/show"), json!({ "id": id })).await
    };
    let scene = hold(&picture(1280, 720, ImageFormat::Png), "blender.png", "Blender");
    let line = says("Вот сцена.", unshown(&scene, "picture"));
    let drawn = show(line, scene).await;
    // Several things under one answer.
    let table = hold("Деталь;Штук\nБолт;4\n".as_bytes(), "Детали.csv", "Blender");
    let table = show(says("", unshown(&table, "table")), table).await["results"][0]["id"].clone();
    let sound = hold(b"ID3\x03\x00\x00\x00\x00\x00\x00", "Двигатель.mp3", "Звуки");
    let sound = show(says("", unshown(&sound, "sound")), sound).await["results"][0]["id"].clone();
    let both = json!([{ "id": table, "version": 1 }, { "id": sound, "version": 1 }]);
    says("Детали таблицей, и звук двигателя.", json!({ "results": both }));
    // The memory is off: held for a day. Then what the answer forgot.
    let held = hold(&picture(900, 1200, ImageFormat::Png), "chart.png", "Графики");
    says("Вот график.", json!({ "results": [{ "id": held }] }));
    let forgotten = hold(&picture(640, 480, ImageFormat::Png), "photo.png", "Почта");
    says("В письме есть фотография.", unshown(&forgotten, "picture"));
    let id = drawn["results"][0]["id"].as_str().unwrap().to_string();
    let listed = home.phone("GET", "talk/results?sort=shown", Value::Null).await;
    let opened = home.phone("GET", &format!("talk/results/{id}"), Value::Null).await;
    let whole = home.phone("GET", &format!("talk/threads/{thread}/messages"), Value::Null).await;
    // The last one: it leaves «Из чата».
    let kept = home.phone("POST", "talk/results", json!({ "result": id })).await;
    [
        ("line-shown", drawn),
        ("results-shown", listed),
        ("result-shown", opened),
        ("thread-with-shown", whole),
        ("result-shown-kept", kept),
    ]
}

/// A card under a quick answer (section 6c of the note), its pictures and its buttons, when the next question is asked
/// already.
async fn carded(home: &Home) -> [(&'static str, Value); 1] {
    let chat = &home.app.chat;
    let thread = home.phone("GET", "talk/threads", Value::Null).await;
    let thread = thread["main"]["id"].as_str().unwrap().to_string();
    let says = |who: Who, request: &str, text: &str| {
        // The card takes the moment right after its answer.
        std::thread::sleep(Duration::from_millis(4));
        let line = NewMessage {
            thread: thread.clone(),
            at: now_ms(),
            who: Some(who),
            text: text.into(),
            request: Some(request.into()),
            ..NewMessage::default()
        };
        threads::append(&home.app.db, line).unwrap().unwrap();
    };
    says(Who::Person, "q-1", "Что идёт в кино?");
    says(Who::Character, "q-1", "Лучше всех оценивают «Тихий берег».");
    says(Who::Person, "q-2", "А завтра?");
    let whose = Whose { owner: ANYA.0.into(), thread: None, from: Some("Поиск".into()) };
    let poster = picture(240, 340, ImageFormat::Png);
    let poster = chat.given().unwrap().hold(&poster, Some("poster.png"), &whose).unwrap().id.clone();
    let card = json!({
        "title": "Кино сегодня",
        "items": [
            { "title": "Тихий берег", "sub": "Драма", "value": "8,1", "picture": poster, "button": "Сеансы" },
            { "title": "Последний рейс", "sub": "Детектив", "value": "7,2", "button": "Сеансы" }
        ],
        "buttons": ["Где дешевле"]
    });
    let card = home.app.talk.cards().unwrap().made(card.as_object().unwrap(), ANYA.0).await.unwrap();
    assert!(chat.app_card_line("q-1", card), "the card stands under its answer");
    let path = format!("talk/threads/{thread}/messages");
    let mut whole = home.phone_with(&draws_lines(), "GET", &path, Value::Null).await;
    let picture = &mut whole["lines"][2]["card"]["parts"]["items"][0]["picture"]["url"];
    let (address, version) = picture.as_str().and_then(|url| url.split_once("&v=")).expect("the picture's address");
    assert!(address.starts_with("/api/v1/client/picture?") && !version.is_empty(), "{picture}");
    // The version is of the file's own folder, new each time.
    *picture = json!(format!("{address}&v={}", "0".repeat(version.len())));
    [("thread-with-card", whole)]
}

/// Files a person attached to their messages (section 6e of the note): a photo with no words, sent from the phone, and
/// two files with a question.
async fn attached(home: &Home) -> [(&'static str, Value); 1] {
    let files = home.app.chat.files().unwrap().clone();
    let thread = home.phone("GET", "talk/threads", Value::Null).await;
    let thread = home.app.chat.known(thread["main"]["id"].as_str()).unwrap();
    let says = |who: Who, request: &str, text: &str, more: &dyn Fn(&mut NewMessage)| {
        let mut line = NewMessage {
            thread: thread.id.clone(),
            at: now_ms(),
            who: Some(who),
            text: text.into(),
            request: Some(request.into()),
            ..NewMessage::default()
        };
        more(&mut line);
        threads::append(&home.app.db, line).unwrap().unwrap();
    };
    let carried = |ids: &[Value]| {
        let ids: Vec<String> = ids.iter().map(|id| id.as_str().unwrap().to_string()).collect();
        crate::talk::attach::card(&files.take(&ANYA.principal(), &thread, &ids, &[]).unwrap())
    };
    let photo = home.phone_picture("cat.jpg", picture(640, 427, ImageFormat::Jpeg)).await;
    let photo = carried(&[photo]);
    says(Who::Person, "q-1", "", &|line| {
        line.card = Some(photo.clone());
        line.channel = Some(crate::talk::chat::PHONE.into());
    });
    says(Who::Character, "q-1", "Рыжий кот на подоконнике.", &|_| {});
    let table = home.send_to(ANYA, "/files?name=costs.csv", "text/csv", "Работа;Цена\nКрыша;7500\n").await;
    let plan = home.send_to(ANYA, "/files?name=plan.txt", "text/plain", "Сначала крыша.").await;
    let both = carried(&[table.said()["id"].clone(), plan.said()["id"].clone()]);
    says(Who::Person, "q-2", "Хватит ли денег?", &|line| line.card = Some(both.clone()));
    let path = format!("talk/threads/{}/messages", thread.id);
    let texts = |said: &Value| -> Vec<String> {
        let lines = said["lines"].as_array().unwrap().iter();
        lines.map(|line| line["text"].as_str().unwrap().to_string()).collect()
    };
    let before = home.phone_with(&draws_lines(), "GET", &path, Value::Null).await;
    assert_eq!(texts(&before)[0], "cat.jpg", "an app that does not name `files` says what was sent");
    let whole = home.phone_with(&format!("{},files", draws_lines()), "GET", &path, Value::Null).await;
    assert_eq!(texts(&whole), ["", "Рыжий кот на подоконнике.", "Хватит ли денег?"]);
    [("thread-with-files", whole)]
}

/// Marks (section 6d of the note), over a home of its own: on a photo of the person's own folder and on a table, in one
/// message of the phone; what the agent told of them; the changed photo that waits for a press (section 8a).
async fn marked(home: &Home) -> [(&'static str, Value); 3] {
    home.app.memory.set_enabled(true, None).unwrap();
    // On the home network: the folder of photos is open there alone.
    let at_home = |method, path: String, body| async move { home.phone_sends(PARTS, true, method, &path, body).await };
    home.app.chat.start();
    let project = home.phone("POST", "talk/threads", json!({ "title": "Дом у озера" })).await;
    let project = project["id"].as_str().unwrap().to_string();
    let can = Can { places: false, open: false, anywhere: true, takes: true, build: true, ..StandIn::full("").can };
    let agent = home.leads(AGENT, "Агент", can);
    let house = "files/home/Photos/Дом.jpg";
    home.write(house, picture(1200, 800, ImageFormat::Jpeg));
    let first = home.begins(&agent, "собери всё про дом", &project, None, "Всё про дом");
    let results = home.app.talk.results().unwrap().clone();
    let table = format!("files/work/{}/Смета.csv", first.id);
    let table = home.leaves(&first, &table, "Работа;Цена\nКрыша;7500\n");
    home.over(&first, WorkState::Done, "Собрал.", "Собрал фото и смету.");

    let photo = at_home("POST", "talk/results".into(), json!({ "address": house })).await.said()["id"].clone();
    let shot = home.phone_picture("1.jpg", picture(640, 427, ImageFormat::Jpeg)).await;
    let marks = json!([
        { "result": photo, "version": 1, "place": { "x": 0.2, "y": 0.4 }, "words": "Убери провода", "shot": shot },
        { "result": photo, "version": 1, "words": "Небо теплее" },
        { "result": table, "version": 1, "place": { "from": "B2" }, "words": "Уточни цену" },
    ]);
    let said = json!({ "text": "Для объявления", "from": "phone", "via": "text", "task": first.task, "marks": marks });
    let answer = at_home("POST", "talk".into(), said).await.said();
    assert_eq!(answer["said"], "Делаю правки: 3.");

    let begun = async {
        loop {
            let run = home.app.talk.works().in_task(&first.task).pop().unwrap();
            if run.id != first.id && run.target.is_some() {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    let run = tokio::time::timeout(Duration::from_secs(10), begun).await.expect("the marks begin a run");
    let told = |n: u32, state: State, words: &str, options: &[&str]| Told {
        n,
        state,
        words: Some(words.into()),
        at: None,
        options: options.iter().map(|option| option.to_string()).collect(),
    };
    let asks = told(3, State::Asks, "Какую цену поставить?", &["8 200", "8 900"]);
    assert!(home.app.talk.marks_told(&run, &[told(1, State::Done, "Убрал провода", &[]), asks]).is_empty());
    let going = at_home("GET", format!("talk/works/{}/row", run.id), Value::Null).await.said();
    let copy = results.copy_for(&run, &home.place(house)).unwrap();
    std::fs::write(&copy, picture(1080, 720, ImageFormat::Jpeg)).unwrap();
    assert!(home.app.talk.marks_told(&run, &[told(2, State::Left, "Небо и так тёплое", &[])]).is_empty());
    agent.end(run.target.as_deref().unwrap().split_once('/').unwrap().1, SystemState::Ready, "Готово.");
    let written = async {
        while !results.get(photo.as_str().unwrap()).is_some_and(|kept| kept.version == 2)
            || threads::work_lines(&home.app.db, &run.id).unwrap().len() < 2
        {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), written).await.expect("the end in the talk");
    let opened = at_home("GET", format!("talk/results/{}", photo.as_str().unwrap()), Value::Null).await.said();
    assert!(opened["waits"].is_object() && opened["marks"][0]["now"]["version"] == 2, "{opened}");
    let mut talk = at_home("GET", format!("talk/tasks/{}/messages", first.task), Value::Null).await.said();
    let lines = talk["lines"].as_array().unwrap();
    let asked = lines.iter().find(|line| line["marks"].is_array()).unwrap()["id"].clone();
    let marked: Vec<&Value> = lines.iter().map(|line| &line["marked"]).filter(|marked| !marked.is_null()).collect();
    assert_eq!(marked, [&json!({ "lines": [asked], "done": 1, "asks": 1, "left": 1, "of": 3 })], "at its end alone");
    // The phrase's own id is another one each time.
    for request in talk["lines"].as_array_mut().unwrap().iter_mut().filter_map(|line| line.get_mut("request")) {
        if request.as_str().is_some_and(|id| !id.starts_with("q-")) {
            *request = json!(format!("q-{}", run.id));
        }
    }
    [("task-row-marks", going), ("result-marks", opened), ("task-talk-marks", talk)]
}

/// The apps installed before section 6c draw an empty bubble for a card under an answer: they get its words in place of
/// it, and no line at all when the answer has said the same. The panel, and an app that names the card, get it as it is.
#[tokio::test]
async fn an_app_that_does_not_draw_a_cards_line_gets_its_words() {
    use crate::talk::chat::{REPEATS, RESULT, TIMER, VIEW};
    let home = Home::new();
    let thread = home.phone("GET", "talk/threads", Value::Null).await;
    let thread = thread["main"]["id"].as_str().unwrap().to_string();
    let says = |text: &str, card: Option<Value>| {
        let line = NewMessage {
            thread: thread.clone(),
            at: now_ms(),
            who: Some(Who::Character),
            text: text.into(),
            card,
            ..NewMessage::default()
        };
        threads::append(&home.app.db, line).unwrap().unwrap();
    };
    let films = json!({ "items": [{ "title": "Тихий берег", "value": "8,1" }, { "title": "Последний рейс" }] });
    says("Вот что идёт.", Some(json!({ "kind": RESULT, "title": "Кино сегодня", "parts": films })));
    says("", Some(json!({ "kind": RESULT, "title": "Кино сегодня", "parts": films })));
    says("", Some(json!({ "kind": RESULT, "title": "Кино сегодня", "parts": films, REPEATS: true })));
    says("", Some(json!({ "kind": VIEW, "view": "v-1", "server": "Финансы", "tool": "Бюджет", "text": "{}" })));
    says("", Some(json!({ "kind": TIMER, "timer": "t-1", "seconds": 600 })));
    let euro = json!({ "big": "101,20 ₽", "cap": "Евро" });
    says("", Some(json!({ "kind": RESULT, "from": "Курсы", "parts": euro })));
    says("Готово.", None);
    let path = format!("talk/threads/{thread}/messages");
    let texts = |said: Value| -> Vec<String> {
        let lines = said["lines"].as_array().unwrap().iter();
        lines.map(|line| line["text"].as_str().unwrap().to_string()).collect()
    };
    let whole = "Эту карточку целиком показывает пульт.";
    assert_eq!(
        texts(home.phone_with(PARTS_WITH_THINGS, "GET", &path, Value::Null).await),
        [
            "Вот что идёт.".to_string(),
            format!("Кино сегодня: «Тихий берег» и «Последний рейс». {whole}"),
            format!("Бюджет. {whole}"),
            format!("Курсы: 101,20 ₽. Евро. {whole}"),
            "Готово.".to_string(),
        ]
    );
    let named = texts(home.phone_with(&draws_lines(), "GET", &path, Value::Null).await);
    assert_eq!(
        named,
        ["Вот что идёт.", "", "", &format!("Бюджет. {whole}"), "", "Готово."],
        "the cards it names, as they are"
    );
    let panel = texts(home.ask(ANYA, "GET", &format!("threads/{thread}/messages"), Value::Null).await.said());
    assert_eq!(panel, ["Вот что идёт.", "", "", "", "", "", "Готово."]);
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
        for part in text.split_inclusive(['/', ':', '.', '%']) {
            let word = part.trim_end_matches(['/', ':', '.', '%']);
            let id = word.rsplit_once('-').map_or(word, |(_, id)| id);
            let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
            if !matches!(id.len(), 12 | 24 | 32 | 48) || !id.bytes().all(hex) {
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

/// The mark of a question's id among the texts (`told`): eight signs, and a word of the answer may look like one.
const ASKED: &str = "asked:";

/// The id of a question told like the others, and numbered apart from them.
fn steady_asked(asked: &mut Ids, id: &str) -> String {
    asked.steady(&format!("0000{id}")).split_off(4)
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
                "q" => (key.clone(), Value::String(text(&format!("{ASKED}{}", value.as_str().unwrap_or_default())))),
                // The question a work keeps: its own id is the same one.
                "question" if value["id"].is_string() => {
                    let mut question = told(value, text, moment);
                    question["id"] =
                        Value::String(text(&format!("{ASKED}{}", value["id"].as_str().unwrap_or_default())));
                    (key.clone(), question)
                }
                _ => (key.clone(), told(value, text, moment)),
            };
            Value::Object(fields.iter().map(told).collect())
        }
        _ => value.clone(),
    }
}

/// An answer to a phone, with its code and the moment its home began.
#[derive(Default)]
pub(super) struct Sample {
    pub(super) name: &'static str,
    pub(super) began: u64,
    pub(super) code: u16,
    pub(super) answer: Value,
    /// What a refusal says for the app, beside its words.
    pub(super) errors: Value,
}

/// The samples of this folder are what the gateway answers now, or are written again. `known`: the ids that take the
/// first numbers.
pub(super) fn are_kept(folder: &str, known: &[String], samples: Vec<Sample>) {
    /// 23.12.2026, 07:00 UTC: a moment of the test becomes a minute after it.
    const MORNING: u64 = 1_798_009_200_000;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/plans").join(folder);
    let write = std::env::var_os("WRITE_PHONE_SAMPLES").is_some();
    // The public tree goes without docs/plans (scripts/release/exclude.txt): nothing to compare with there.
    if !write && !folder.is_dir() {
        return;
    }
    let (mut ids, mut asked) = (Ids::default(), Ids::default());
    for known in known {
        ids.steady(known);
    }
    let mut steady = |text: &str| match text.strip_prefix(ASKED) {
        Some(id) => steady_asked(&mut asked, id),
        None => ids.steady(text),
    };
    for Sample { name, began, code, answer, errors } in samples {
        let file = folder.join(format!("{name}.json"));
        if write {
            let minutes = |at: u64| match at.saturating_sub(began) {
                far @ 100_000.. => MORNING + far + 3_600_000,
                ms => MORNING + (ms + 1) * 60_000,
            };
            let mut whole = json!({ "message": told(&answer, &mut steady, &minutes), "code": code });
            if !errors.is_null() {
                whole["errors"] = told(&errors, &mut steady, &minutes);
            }
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(&file, serde_json::to_string_pretty(&whole).unwrap() + "\n").unwrap();
            continue;
        }
        let kept = std::fs::read_to_string(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
        let kept: Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["code"], json!(code), "{name}");
        for (what, now) in [("message", &answer), ("errors", &errors)] {
            let kept = told(&kept[what], &mut |text| text.trim_start_matches(ASKED).to_string(), &|_| 0);
            let now = told(now, &mut steady, &|_| 0);
            assert_eq!(now, kept, "{name}: the answer changed. Tell the phones, then write the samples again");
        }
    }
}

#[tokio::test]
async fn the_phones_samples_are_what_this_gateway_answers() {
    let began = now_ms();
    let home = Home::new();
    let answers = answers(&home).await;
    // The phones show a question once by this: its line and its card say it in the same words.
    let lines = answers["task-talk-asks"]["lines"].as_array().unwrap();
    let asks = lines.iter().find(|line| line["card"]["asked"] == true).unwrap();
    let cards = answers["now"].to_string();
    assert!(cards.contains(&format!("\"cap\":{}", asks["text"])), "{asks} in {cards}");
    // The first two numbers, whatever the samples hold: the project's and the agent's.
    let known = [answers["thread-with-tasks"]["thread"]["id"].as_str().unwrap().to_string(), AGENT.to_string()];
    // The moments of a home are told from its own beginning.
    let mut all: Vec<(u64, &'static str, Value)> =
        answers.into_iter().map(|(name, answer)| (began, name, answer)).collect();
    let began = now_ms();
    all.extend(paths(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let began = now_ms();
    all.extend(shown(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let began = now_ms();
    all.extend(doings(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let began = now_ms();
    all.extend(carded(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let began = now_ms();
    all.extend(marked(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let began = now_ms();
    all.extend(attached(&Home::new()).await.map(|(name, answer)| (began, name, answer)));
    let samples =
        all.into_iter().map(|(began, name, answer)| Sample { name, began, code: 200, answer, ..Sample::default() });
    are_kept("phone-tasks/samples", &known, samples.collect());
}
