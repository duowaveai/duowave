//! The works in folders end to end through the API (docs/plans/router-and-works.md, stage 3), with the stub
//! `claude` (`duowave-test-stub`, src/bin/test_stub.rs): the agent found and signed in, a folder added (one without git refused),
//! «Новая работа» — its «Готово» with the branch, the checks and the dollars, its deal on the seat «Исполнитель», its
//! runs, its journal read from a place and its raw file; one work in folders at a time; a plan's limit asked and
//! answered from the page; a stop and «Продолжить» in the same session. A phrase said to the panel that names a folder
//! goes to the home's agent with the folder beside its words (agent-first, stage 2). Each test starts its own gateway.

mod fakes;
mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use fakes::{ChatStub, Scripted};
use reqwest::StatusCode;
use serde_json::{json, Value};
use support::{bearer, message, send, Gateway};

/// The stub's name is its role (src/bin/test_stub.rs).
const CLAUDE: &str = if cfg!(windows) { "claude.exe" } else { "claude" };
/// The folder's own commands, as the household writes them for its system: sh, and cmd on Windows.
const PREPARE: &str = if cfg!(windows) { "exit /b 0" } else { "true" };
const CHECK: &str =
    if cfg!(windows) { "if exist contacts.txt (exit /b 0) else (exit /b 1)" } else { "test -f contacts.txt" };

trait Signed {
    fn signed(self, token: &str) -> Self;
}

impl Signed for reqwest::RequestBuilder {
    fn signed(self, token: &str) -> Self {
        let (name, value) = bearer(token);
        self.header(name, value)
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A gateway with its admin, the stub `claude` set for Claude Code, and a folder «Сайт» with git.
struct Bench {
    gateway: Gateway,
    admin: String,
    stub: PathBuf,
    folder: PathBuf,
    _outside: tempfile::TempDir,
}

impl Bench {
    async fn new() -> Bench {
        Bench::with(&[]).await
    }

    async fn with(vars: &[(&str, &str)]) -> Bench {
        let gateway = Gateway::start(vars).await;
        let setup = message(
            gateway.post("/api/v1/auth/setup").json(&json!({ "password": "admin-password-1" })),
            StatusCode::CREATED,
        );
        let admin = setup.await["token"].as_str().expect("a token").to_string();
        let outside = tempfile::tempdir().unwrap();
        let stub = outside.path().join("stub");
        std::fs::create_dir_all(&stub).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_duowave-test-stub"), stub.join(CLAUDE)).unwrap();
        let folder = outside.path().join("site");
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "--quiet", "-b", "main"]);
        git(&folder, &["config", "user.name", "Owner"]);
        git(&folder, &["config", "user.email", "owner@example.com"]);
        std::fs::write(folder.join("app.txt"), "app\n").unwrap();
        git(&folder, &["add", "-A"]);
        git(&folder, &["commit", "--quiet", "-m", "first"]);
        Bench { gateway, admin, stub, folder, _outside: outside }
    }

    fn mode(&self, mode: &str) {
        std::fs::write(self.stub.join("mode"), mode).unwrap();
    }

    async fn get(&self, path: &str) -> Value {
        message(self.gateway.get(path).signed(&self.admin), StatusCode::OK).await
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        message(self.gateway.post(path).signed(&self.admin).json(&body), StatusCode::OK).await
    }

    /// The talk's work once `check` holds for it.
    async fn work_until(&self, id: &str, what: &str, check: impl Fn(&Value) -> bool) -> Value {
        let mut last = Value::Null;
        for _ in 0..400 {
            last = self.get(&format!("/api/v1/works/{id}")).await;
            if check(&last) {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the work {id} never: {what}; it is {last}");
    }

    async fn agent_and_folder(&self) {
        let claude = message(
            self.gateway
                .put("/api/v1/harnesses/claude-code")
                .signed(&self.admin)
                .json(&json!({ "path": self.stub.join(CLAUDE).display().to_string() })),
            StatusCode::OK,
        )
        .await;
        assert_eq!(claude["ready"]["version"], "2.1.302");
        assert_eq!(claude["ready"]["signedIn"], true);
        assert_eq!(claude["ready"]["pays"], "plan");
        assert!(claude["ready"]["not"].is_null(), "{claude}");
        let folder = self
            .post(
                "/api/v1/work-folders",
                json!({
                    "name": "Сайт",
                    "path": self.folder.display().to_string(),
                    "prepare": [PREPARE],
                    "checks": [CHECK],
                }),
            )
            .await;
        assert_eq!(
            (folder["id"].as_str(), folder["branch"].as_str(), folder["git"].as_bool()),
            (Some("sayt"), Some("main"), Some(true))
        );
    }

    async fn start(&self, task: &str) -> (String, String) {
        let begun = self.post("/api/v1/work-folders/sayt/start", json!({ "task": task })).await;
        let id = begun["work"]["id"].as_str().expect("a work").to_string();
        assert_eq!(begun["work"]["kind"], "folder");
        (id, begun["said"].as_str().unwrap_or_default().to_string())
    }
}

/// The whole way: an agent ready, a folder, a work, its «Готово», its deal, its runs and journal.
#[tokio::test]
async fn a_work_in_a_folder_goes_from_the_panel_to_its_branch_deal_and_journal() {
    let bench = Bench::new().await;
    let (status, body) = send(bench.gateway.get("/api/v1/work-folders")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    bench.agent_and_folder().await;
    // A folder without git is refused with words why.
    let plain = bench._outside.path().join("notes");
    std::fs::create_dir_all(&plain).unwrap();
    let (status, body) = send(
        bench
            .gateway
            .post("/api/v1/work-folders")
            .signed(&bench.admin)
            .json(&json!({ "path": plain.display().to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("git"), "{body}");

    let (id, said) = bench.start("сделай страницу контактов с формой").await;
    assert_eq!(said, "Взяла в работу в папке «Сайт»: «Сделай страницу контактов с формой». Скажу, когда будет готово.");
    let work = bench.work_until(&id, "done", |work| work["state"] == "done").await;
    let line = work["result"]["line"].as_str().unwrap_or_default();
    assert_eq!(
        line,
        "Сделай страницу контактов с формой: готово. Ветка duowave/sdelay-stranitsu-kontaktov, проверки прошли, ≈ $1.20 по подписке. Рассказать, что написал агент?"
    );
    assert_eq!(git(&bench.folder, &["symbolic-ref", "--short", "HEAD"]), "main");
    git(&bench.folder, &["rev-parse", "--verify", "refs/heads/duowave/sdelay-stranitsu-kontaktov"]);

    // Its deal: «Исполнитель», Claude Code's way, its own dollars, by the plan.
    let deals = bench.get(&format!("/api/v1/works/{id}/deals")).await;
    let deal = &deals["deals"][0];
    assert_eq!(deal["seat"], "worker");
    assert_eq!(deal["via"], "harness:claude-code");
    assert_eq!(deal["provider"], "claude-code");
    assert_eq!(deal["model"], "claude-sonnet-5-5");
    assert_eq!(deal["usdMicro"], 1_200_000);
    assert_eq!(deal["billing"], "plan");
    assert_eq!(deal["price"]["from"], "harness");
    let listed = bench.get("/api/v1/works?group=recent").await;
    let item = listed.as_array().unwrap().iter().find(|item| item["id"] == id.as_str()).cloned().unwrap();
    assert_eq!(item["spent"]["usdMicro"], 1_200_000);
    assert_eq!(item["model"]["seat"], "worker");

    // Its runs: one, with the session and the command to open it in a terminal.
    let runs = bench.get(&format!("/api/v1/works/{id}/runs")).await;
    assert_eq!(runs["runs"].as_array().unwrap().len(), 1);
    assert_eq!(runs["work"]["branch"], "duowave/sdelay-stranitsu-kontaktov");
    assert_eq!(runs["work"]["agentTitle"], "Claude Code");
    let session = runs["work"]["session"].as_str().unwrap().to_string();
    assert!(runs["work"]["resumeCommand"].as_str().unwrap().ends_with(&format!("--resume {session}")));
    // Its journal from a place, only the troubles, its raw file.
    let log = bench.get(&format!("/api/v1/works/{id}/runs/1/log?after=0")).await;
    let steps = log["steps"].as_array().unwrap();
    assert!(steps.len() > 8, "{log}");
    assert_eq!(log["going"], false);
    assert!(steps.iter().any(|step| step["parent"] == "task1"));
    let next = log["next"].as_u64().unwrap();
    let rest = bench.get(&format!("/api/v1/works/{id}/runs/1/log?after={next}")).await;
    assert_eq!(rest["steps"].as_array().unwrap().len(), 0);
    let troubles = bench.get(&format!("/api/v1/works/{id}/runs/1/log?trouble=1")).await;
    assert_eq!(troubles["steps"].as_array().unwrap().len(), 0, "{troubles}");
    let found = bench.get(&format!("/api/v1/works/{id}/runs/1/log?find=contacts")).await;
    assert!(!found["steps"].as_array().unwrap().is_empty());
    let raw = bench.gateway.get(&format!("/api/v1/works/{id}/runs/1/raw")).signed(&bench.admin).send().await.unwrap();
    assert_eq!(raw.status(), StatusCode::OK);
    assert_eq!(raw.headers()["content-type"], "application/x-ndjson");
    assert!(raw.text().await.unwrap().contains("\"subtype\":\"init\""));
}

/// «Поручить задачу» with the folder chosen (docs/plans/task-threads.md, section 10): its words and our answer with the
/// task's row stand in the chat named, in the general one with none named, and the page «Задачи» has the task under its
/// project. A chat that is not there begins nothing.
#[tokio::test]
async fn a_task_given_with_a_folder_stands_in_its_chat() {
    let bench = Bench::new().await;
    bench.agent_and_folder().await;
    let made = bench.gateway.post("/api/v1/talk/threads").signed(&bench.admin).json(&json!({ "title": "Студия" }));
    let project = message(made, StatusCode::OK).await["id"].as_str().expect("a project").to_string();
    let main = bench.get("/api/v1/talk/threads").await["main"]["id"].as_str().expect("a general chat").to_string();
    let start = "/api/v1/work-folders/sayt/start";
    for (named, thread, asked) in
        [(json!(project), &project, "сделай страницу контактов с формой"), (Value::Null, &main, "поправь подвал")]
    {
        let begun = bench.post(start, json!({ "task": asked, "thread": named })).await;
        let task = begun["work"]["id"].as_str().expect("a work").to_string();
        bench.work_until(&task, "done", |work| work["state"] == "done").await;
        let page = bench.get(&format!("/api/v1/talk/threads/{thread}/messages")).await;
        let lines = page["lines"].as_array().unwrap();
        let said: Vec<&str> = lines.iter().take(2).filter_map(|line| line["text"].as_str()).collect();
        assert_eq!(said, [asked, begun["said"].as_str().unwrap()], "{page}");
        assert!(lines.iter().take(2).all(|line| line["task"] == task.as_str()), "{page}");
        let row = bench.get(&format!("/api/v1/talk/tasks/{task}")).await["row"].clone();
        let its = (named != Value::Null).then_some(project.as_str());
        assert_eq!((row["project"]["id"].as_str(), row["state"].as_str()), (its, Some("done")), "{row}");
        // Who does it is the coding agent, and at the end stand its words, not the helper's record.
        let agent =
            json!({ "id": "system:claude-code", "kind": "system", "title": "Claude Code", "mark": "claude-code" });
        assert_eq!(row["agent"], agent, "{row}");
        let talk = bench.get(&format!("/api/v1/talk/tasks/{task}/messages")).await;
        let end = talk["lines"].as_array().unwrap().last().unwrap();
        let card = &end["card"];
        let told = (card["kind"].as_str(), card["agent"].as_str(), card["answer"].as_str());
        assert_eq!(told, (Some("run"), Some("Claude Code"), Some("Done: the contacts page.")), "{talk}");
    }
    let before = bench.get("/api/v1/works").await.as_array().unwrap().len();
    let nowhere = json!({ "task": "ещё страница", "thread": "nowhere" });
    message(bench.gateway.post(start).signed(&bench.admin).json(&nowhere), StatusCode::NOT_FOUND).await;
    assert_eq!(bench.get("/api/v1/works").await.as_array().unwrap().len(), before);
}

/// One work in folders at a time: the next waits in the queue and starts by itself; a plan's limit asks from the
/// page, «подождать» waits and it goes on in the same session.
#[tokio::test]
async fn one_at_a_time_and_a_plans_limit_asks_from_the_page() {
    let bench = Bench::new().await;
    bench.agent_and_folder().await;
    bench.mode("slow");
    let (first, _) = bench.start("первая страница").await;
    let (second, said) = bench.start("вторая страница").await;
    let ways = duowave::talk::pack::of("ru").work.say.queued_next.0;
    assert!(ways.iter().any(|way| said == way.replace("{title}", "Вторая страница")), "{said}");
    let queued = bench.get("/api/v1/works?group=queued").await;
    let item = queued.as_array().unwrap().iter().find(|item| item["id"] == second.as_str()).cloned().unwrap();
    assert_eq!(item["wait"]["why"], "busy");
    std::fs::write(bench.stub.join("go-on"), "").unwrap();
    bench.work_until(&first, "done", |work| work["state"] == "done").await;
    bench.work_until(&second, "done", |work| work["state"] == "done").await;

    std::fs::remove_file(bench.stub.join("go-on")).unwrap();
    bench.mode("limit");
    let (id, _) = bench.start("третья страница").await;
    let asking = bench.work_until(&id, "asks", |work| work["group"] == "asking").await;
    let question = asking["question"]["text"].as_str().unwrap_or_default();
    // Only what is possible (docs/plans/work-systems.md, stage 5): no other system is here, the cheaper set is.
    assert!(question.starts_with("Лимит Claude Code кончился до "), "{question}");
    assert!(question.ends_with(". Подождать, остановить или перейти на «Экономно»?"), "{question}");
    let offers = &asking["question"]["offers"];
    assert_eq!(offers, &json!([{ "kind": "switch", "id": "economy", "title": "Экономно" }]), "{asking}");
    let waiting = bench.get("/api/v1/works?waiting=1").await;
    assert!(waiting.as_array().unwrap().iter().any(|work| work["id"] == id.as_str()));
    let said = bench.post(&format!("/api/v1/works/{id}/do"), json!({ "action": "answer", "answer": "yes" })).await;
    assert_eq!(said["said"], "Жду. Продолжу сам, когда лимит сбросится.");
    let done = bench.work_until(&id, "done", |work| work["state"] == "done").await;
    // The limit's question went; the one of «Готово» asks whether to read what the agent wrote (stage 5).
    let asks = done["question"]["text"].as_str().unwrap_or_default();
    assert!(asks.ends_with(" Рассказать, что написал агент?"), "{done}");
    let runs = bench.get(&format!("/api/v1/works/{id}/runs")).await;
    let outcomes: Vec<&str> =
        runs["runs"].as_array().unwrap().iter().map(|run| run["outcome"].as_str().unwrap()).collect();
    assert_eq!(outcomes, ["limit", "ok"]);
}

/// «Остановить», then «Продолжить»: the agent goes on in its session; «как дела» says what it is at.
#[tokio::test]
async fn a_stopped_work_goes_on_in_its_session() {
    let bench = Bench::new().await;
    bench.agent_and_folder().await;
    bench.mode("slow");
    let (id, _) = bench.start("страница контактов").await;
    let going =
        bench.work_until(&id, "runs", |work| work["step"].as_str().is_some_and(|step| step.contains("тесты"))).await;
    // The step in words, never the raw command (docs/plans/works-context.md).
    assert_eq!(going["step"], "гоняет тесты");
    let status = bench.post(&format!("/api/v1/works/{id}/do"), json!({ "action": "status" })).await;
    assert!(status["said"].as_str().unwrap().contains(": гоняет тесты."), "{status}");
    let stopped = bench.post(&format!("/api/v1/works/{id}/do"), json!({ "action": "stop" })).await;
    assert!(stopped["said"].as_str().unwrap().starts_with("Остановлено"), "{stopped}");
    bench.work_until(&id, "stopped", |work| work["state"] == "stopped").await;
    bench.mode("ok");
    let went_on = bench.post(&format!("/api/v1/works/{id}/do"), json!({ "action": "continue" })).await;
    assert!(went_on["said"].as_str().unwrap().starts_with("Продолжаю: "), "{went_on}");
    let works = bench.get("/api/v1/works").await;
    let again =
        works.as_array().unwrap().iter().find(|work| work["again"] == true).cloned().expect("a record of going on");
    let again_id = again["id"].as_str().unwrap().to_string();
    bench.work_until(&again_id, "done", |work| work["state"] == "done").await;
    let runs = bench.get(&format!("/api/v1/works/{again_id}/runs")).await;
    let whats: Vec<&str> = runs["runs"].as_array().unwrap().iter().map(|run| run["what"].as_str().unwrap()).collect();
    assert_eq!(whats, ["work", "resume"]);
    let sessions: Vec<&str> =
        runs["runs"].as_array().unwrap().iter().filter_map(|run| run["session"].as_str()).collect();
    assert!(sessions.len() == 2 && sessions[0] == sessions[1], "{sessions:?}");
}

/// The tools a request of the model offers, by name.
fn offered(request: &Value) -> Vec<String> {
    let tools = request["tools"].as_array().cloned().unwrap_or_default();
    tools.iter().filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string)).collect()
}

/// Stage 2 of docs/plans/agent-first-decisions.md: a phrase naming a folder goes to the home's agent (agent-first), the
/// folder a field beside the person's words, never written into them. The work keeps the phrase, the brief as the face
/// gave it and the folder's own name; the agent's line names the folder and the work's language in English; the
/// agent's answer is the work's result.
#[tokio::test]
async fn a_phrase_to_the_panel_naming_a_folder_goes_to_the_homes_agent_with_the_folder_beside_its_words() {
    let llm = ChatStub::start().await;
    let bench =
        Bench::with(&[("DIALOG_PROVIDER", "openai"), ("LLM_BASE_URL", llm.url.as_str()), ("LLM_MODEL", "test-llm")])
            .await;
    const PHRASE: &str = "В папке Сайт сделай страницу контактов с формой";
    llm.set_sense(|_| ("self", 0.95));
    llm.set_responder(|request| {
        if by_simple_agent(request) {
            return Some(Scripted::reply("Готово: страница контактов с формой. Ссылку добавил в меню."));
        }
        let answered = request["messages"].to_string().contains("\"role\":\"tool\"");
        if offered(request).iter().any(|tool| tool == "work_start") && !answered {
            return Some(Scripted::call("work_start", json!({ "brief": PHRASE, "folder": "сайт", "show": "chat" })));
        }
        None
    });
    bench.agent_and_folder().await;
    let said = bench.post("/api/v1/talk", json!({ "text": PHRASE, "via": "button" })).await;
    assert_eq!(said["said"], "Работаю над этим.", "{said}");
    let mut id = String::new();
    for _ in 0..100 {
        let works = bench.get("/api/v1/works").await;
        if let Some(work) = works.as_array().unwrap().iter().find(|work| work["said"] == PHRASE) {
            id = work["id"].as_str().unwrap().to_string();
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!id.is_empty(), "a work keeps the phrase");
    let work = bench.work_until(&id, "done", |work| work["state"] == "done").await;
    assert_eq!((work["kind"].as_str(), work["brief"].as_str()), (Some("system"), Some(PHRASE)), "{work}");
    assert_eq!(work["asked"], json!({ "show": "chat", "folder": "Сайт" }), "the folder's own name: {work}");
    assert!(work["result"].to_string().contains("страница контактов с формой"), "{work}");
    // The agent got the person's words as they are, and its line names the folder and the language.
    let asked = llm.requests().into_iter().find(by_simple_agent).expect("the agent was asked");
    let messages = asked["messages"].to_string();
    assert!(messages.contains("The person named the folder «Сайт»: do the task in it."), "{messages}");
    assert!(
        messages.contains("in Russian — your steps") && messages.contains("Show the result in the chat"),
        "{messages}"
    );
    assert!(messages.contains(PHRASE), "{messages}");

    // The face's tool says to keep the person's words (finding 27) and takes the fields beside them.
    let asked = llm.requests().into_iter().find(|request| offered(request).iter().any(|tool| tool == "work_start"));
    let start = asked.expect("the face was offered work_start")["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["function"]["name"] == "work_start")
        .cloned()
        .unwrap();
    let properties = &start["function"]["parameters"]["properties"];
    for field in ["brief", "title", "agent", "when", "show", "continues", "folder"] {
        assert!(properties.get(field).is_some(), "{field}: {start}");
    }
    assert_eq!(properties["show"]["enum"], json!(["chat", "desk", "speaker"]));
    assert!(start["function"]["description"].as_str().unwrap().contains("nothing translated or added"), "{start}");
}

/// The simple agent's own model request: its rules come first.
fn by_simple_agent(request: &Value) -> bool {
    request["messages"][0]["content"].as_str().unwrap_or_default().starts_with("You are DuoWave's simple agent")
}
