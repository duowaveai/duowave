use std::sync::Arc;

use super::*;
use crate::utils::test_stub;

/// The plugin of today: its sessions take words on the way, a stop and a wake.
const NOW: Option<&str> = Some(plugin::PLUGIN_VERSION);
/// The plugin installed before 1.3.0.
const OLD: Option<&str> = Some("1.2.0");

fn system() -> Arc<SessionSystem> {
    let system = SessionSystem::claude_code(Arc::new(|| None));
    system.wait_at_most(Duration::from_secs(5));
    system
}

fn heard(system: &SessionSystem) -> Arc<Mutex<Vec<SystemEvent>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let kept = events.clone();
    system.listen(Arc::new(move |_: &str, event: SystemEvent| kept.lock().unwrap().push(event)));
    events
}

fn last(events: &Mutex<Vec<SystemEvent>>) -> SystemEvent {
    events.lock().unwrap().last().cloned().expect("an event")
}

fn hook(event: &str, more: Value) -> Value {
    let mut input = json!({"session_id": "s1", "cwd": "/work/site", "hook_event_name": event});
    if let (Some(input), Some(more)) = (input.as_object_mut(), more.as_object()) {
        input.extend(more.clone());
    }
    input
}

fn prompt(words: &str) -> Value {
    hook("UserPromptSubmit", json!({ "prompt": words }))
}

fn step(event: &str, command: &str) -> Value {
    hook(event, json!({"tool_name": "Bash", "tool_input": {"command": command}, "tool_use_id": command}))
}

/// A hook that waits, in a task of its own.
fn sent(system: &Arc<SessionSystem>, input: Value, plugin: Option<&'static str>) -> tokio::task::JoinHandle<Value> {
    let system = system.clone();
    tokio::spawn(async move { system.hook(&input, plugin).await })
}

fn waiting(system: &Arc<SessionSystem>, event: &'static str) -> tokio::task::JoinHandle<String> {
    let system = system.clone();
    tokio::spawn(async move { system.waits(&hook(event, json!({})), NOW).await })
}

async fn asked(system: &SessionSystem) -> Question {
    for _ in 0..200 {
        if let Some(question) = system.questions("s1").await.into_iter().next() {
            return question;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no question came");
}

async fn waits(system: &SessionSystem) {
    for _ in 0..200 {
        if locked(&system.sessions).get("s1").is_some_and(|heard| heard.waiter.is_some()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no hook waits");
}

/// A session begun in a terminal: its prompt begins a work begun outside; a question of rights waits for the
/// person and goes back as the hook's allow; the end comes with the last message as the summary.
#[tokio::test]
async fn a_session_by_hand_reports_by_its_hooks_and_takes_answers() {
    let system = system();
    let events = heard(&system);
    system.hook(&hook("SessionStart", json!({"source": "startup"})), NOW).await;
    system.hook(&prompt("Поправь опечатку в README"), NOW).await;
    let began = events.lock().unwrap().clone();
    assert!(
        matches!(&began[..], [SystemEvent::Began { seen }] if seen.id == "s1" && seen.outside && seen.title == "Поправь опечатку в README"),
        "{began:?}"
    );
    let asking = sent(&system, step("PermissionRequest", "npm test"), NOW);
    let question = asked(&system).await;
    assert_eq!(question.text, "Bash: npm test");
    assert!(!question.dangerous);
    // The person at the terminal has the first word: aloud only after a while.
    assert_eq!(question.aloud_after_ms, Some(15_000));
    system.answer("s1", &question.id, Reply::Yes).await.unwrap();
    assert_eq!(asking.await.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "allow");
    // No answer in time: no decision, Claude Code asks in its terminal alone.
    system.wait_at_most(Duration::from_millis(50));
    assert_eq!(system.hook(&step("PermissionRequest", "git push"), NOW).await, json!({}));
    assert!(matches!(last(&events), SystemEvent::Answered { .. }), "nobody waits for it now");
    system.wait_at_most(Duration::from_secs(5));
    let said = "Поправил опечатку в README и в CHANGELOG. Проверил сборку: всё собирается.";
    assert_eq!(system.hook(&hook("Stop", json!({"last_assistant_message": said})), NOW).await, json!({}));
    let ended = last(&events);
    assert!(
        matches!(&ended, SystemEvent::Ended { work, state: SystemState::Ready, outcome } if work == "s1" && outcome.summary.as_deref() == Some(said)),
        "{ended:?}"
    );
    assert_eq!(system.result("s1").await.unwrap().summary.as_deref(), Some(said));
    assert_eq!(system.open("s1").unwrap().command.as_deref(), Some("cd /work/site && claude --resume s1"));
    // Claude Code's own turn — a background command ended — begins no work.
    let before = events.lock().unwrap().len();
    system.hook(&prompt("<task-notification> done"), NOW).await;
    assert_eq!(events.lock().unwrap().len(), before, "no work of its own");
    // A limit cuts a turn: not finished. A lost sign-in says what to do.
    system.hook(&prompt("Ещё одно"), NOW).await;
    system.hook(&hook("StopFailure", json!({"error": "rate_limit"})), NOW).await;
    assert!(matches!(last(&events), SystemEvent::Ended { state: SystemState::Unfinished, .. }));
    system.hook(&prompt("И ещё"), NOW).await;
    system.hook(&hook("StopFailure", json!({"error": "authentication_failed"})), NOW).await;
    let cut = last(&events);
    assert!(
        matches!(&cut, SystemEvent::Ended { state: SystemState::Unfinished, outcome, .. } if outcome.summary.as_deref() == Some("Claude Code просит войти заново.")),
        "{cut:?}"
    );
}

/// Words told while its turn goes reach its main agent beside the step that just ran, once.
#[tokio::test]
async fn words_on_the_way_come_with_the_next_step() {
    let system = system();
    let events = heard(&system);
    system.hook(&prompt("Три шага"), NOW).await;
    assert!(system.tells_now("s1") && system.takes_words("s1"));
    system.tell("s1", "и в CHANGELOG тоже", When::Now).await.unwrap();
    let mut of_agent = step("PostToolUse", "ls");
    of_agent["agent_id"] = json!("a-1");
    assert_eq!(system.hook(&of_agent, NOW).await, json!({}), "a subagent's step takes no words");
    let answer = system.hook(&step("PostToolUse", "ls"), NOW).await;
    assert_eq!(
        answer["hookSpecificOutput"]["additionalContext"],
        "The person said through DuoWave: и в CHANGELOG тоже"
    );
    assert!(matches!(last(&events), SystemEvent::Read { .. }));
    assert_eq!(system.hook(&step("PostToolUse", "pwd"), NOW).await, json!({}), "once");
    // Told in its last step: the turn goes on with them.
    system.tell("s1", "и проверь", When::Now).await.unwrap();
    let stop = system.hook(&hook("Stop", json!({"last_assistant_message": "Поправил."})), NOW).await;
    assert_eq!(stop, json!({"decision": "block", "reason": "The person said through DuoWave: и проверь"}));
}

/// An old plugin's session takes words at the end of its turn only, and none after it.
#[tokio::test]
async fn an_old_plugins_session_takes_words_at_its_turns_end() {
    let system = system();
    system.hook(&prompt("Поправь"), OLD).await;
    assert!(system.takes_words("s1") && !system.tells_now("s1"));
    assert!(system.tell("s1", "сейчас", When::Now).await.unwrap_err().cannot);
    system.tell("s1", "и в CHANGELOG", When::After).await.unwrap();
    assert!(system.stop("s1").await.is_err(), "it does not stop either");
    let stop = system.hook(&hook("Stop", json!({})), OLD).await;
    assert_eq!(stop["decision"], "block");
    system.hook(&hook("Stop", json!({})), OLD).await;
    assert!(!system.takes_words("s1"));
    assert!(system.tell("s1", "ещё", When::After).await.is_err());
}

/// «Стоп»: the step that would run next does not, and the turn ends told once. A question that waits ends it too.
#[tokio::test]
async fn a_stop_ends_the_turn_at_the_next_step_or_the_question() {
    let system = system();
    let events = heard(&system);
    system.hook(&prompt("Три шага"), NOW).await;
    system.stop("s1").await.unwrap();
    let answer = system.hook(&step("PreToolUse", "npm test"), NOW).await;
    assert_eq!(answer["continue"], json!(false));
    assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "deny");
    let ends = |events: &Mutex<Vec<SystemEvent>>| {
        let events = events.lock().unwrap();
        events.iter().filter(|event| matches!(event, SystemEvent::Ended { state: SystemState::Stopped, .. })).count()
    };
    assert_eq!(ends(&events), 1);
    system.hook(&hook("SessionEnd", json!({})), NOW).await;
    assert_eq!(ends(&events), 1, "told once");
    // While it asks.
    system.hook(&prompt("Ещё"), NOW).await;
    let asking = sent(&system, step("PermissionRequest", "npm test"), NOW);
    asked(&system).await;
    system.stop("s1").await.unwrap();
    let decision = asking.await.unwrap()["hookSpecificOutput"]["decision"].clone();
    assert_eq!((&decision["behavior"], &decision["interrupt"]), (&json!("deny"), &json!(true)));
    assert_eq!(ends(&events), 2);
    // Esc in the terminal.
    system.hook(&prompt("И ещё"), NOW).await;
    system.hook(&hook("Interrupt", json!({"source": "user"})), NOW).await;
    assert_eq!(ends(&events), 3);
    assert!(!system.stopping("s1"), "the next prompt goes");
}

/// The hook that waits in an open session wakes it with the person's words; a newer one lets the older go.
#[tokio::test]
async fn words_after_the_turn_wake_an_open_session() {
    let system = system();
    let events = heard(&system);
    system.hook(&prompt("Поправь"), NOW).await;
    system.hook(&hook("Stop", json!({"last_assistant_message": "Готово."})), NOW).await;
    let first = waiting(&system, "SessionStart");
    waits(&system).await;
    let second = waiting(&system, "Stop");
    assert_eq!(first.await.unwrap(), "", "another waits in its place");
    assert!(system.takes_words("s1"));
    system.tell("s1", "добавь тест", When::After).await.unwrap();
    assert_eq!(second.await.unwrap(), "The person said through DuoWave: добавь тест");
    assert!(matches!(last(&events), SystemEvent::State { state: SystemState::Working, .. }));
    // How Claude Code tells of the wake: the same work goes on.
    let count = events.lock().unwrap().len();
    system.hook(&prompt("<task-notification>The person said through DuoWave: добавь тест"), NOW).await;
    assert_eq!(events.lock().unwrap().len(), count);
    system.hook(&hook("Stop", json!({"last_assistant_message": "Добавил."})), NOW).await;
    assert!(matches!(last(&events), SystemEvent::Ended { state: SystemState::Ready, .. }));
    // Nothing said for long: it asks again.
    system.wait_at_most(Duration::from_millis(30));
    assert_eq!(waiting(&system, "Stop").await.unwrap(), "again");
}

/// Answered in the terminal: the step ran, so the question here is no more.
#[tokio::test]
async fn an_answer_in_the_terminal_takes_the_question_away() {
    let system = system();
    let events = heard(&system);
    system.hook(&prompt("Тесты"), NOW).await;
    let asking = sent(&system, step("PermissionRequest", "npm test"), NOW);
    let question = asked(&system).await;
    system.hook(&step("PostToolUse", "npm test"), NOW).await;
    assert_eq!(asking.await.unwrap(), json!({}), "no decision of ours");
    assert!(events
        .lock()
        .unwrap()
        .iter()
        .any(|event| matches!(event, SystemEvent::Answered { ask, .. } if *ask == question.id)));
    assert!(system.answer("s1", &question.id, Reply::Yes).await.is_err(), "too late");
}

/// Its own questions with options, one after another, and a plan: the answers go back as its tools take them.
#[tokio::test]
async fn a_choice_and_a_plan_are_answered() {
    let system = system();
    system.hook(&prompt("Выбери базу"), NOW).await;
    let one = |question: &str, options: [&str; 2]| json!({"question": question, "options": options.map(|label| json!({"label": label}))});
    let input = json!({"questions": [one("Какую базу?", ["SQLite", "Postgres"]), one("С тестами?", ["Да", "Нет"])]});
    let more = json!({"tool_name": "AskUserQuestion", "tool_input": input});
    let asking = sent(&system, hook("PermissionRequest", more), NOW);
    let first = asked(&system).await;
    assert_eq!(first.text, "Какую базу?");
    assert!(
        matches!(&first.expects, crate::talk::system::Expects::Choice { options } if options == &["SQLite", "Postgres"])
    );
    system.answer("s1", &first.id, Reply::Choice(1)).await.unwrap();
    let second = asked(&system).await;
    assert_eq!((second.text.as_str(), second.aloud_after_ms), ("С тестами?", None), "the person answers here already");
    system.answer("s1", &second.id, Reply::Free("только главные".into())).await.unwrap();
    let decision = asking.await.unwrap()["hookSpecificOutput"]["decision"].clone();
    assert_eq!(decision["behavior"], "allow");
    assert_eq!(decision["updatedInput"]["answers"], json!({"Какую базу?": "Postgres", "С тестами?": "только главные"}));
    assert_eq!(decision["updatedInput"]["questions"].as_array().unwrap().len(), 2);
    let plan = json!({"tool_name": "ExitPlanMode", "tool_input": {"plan": "1. Поправить.\n2. Проверить."}});
    let asking = sent(&system, hook("PermissionRequest", plan), NOW);
    let question = asked(&system).await;
    assert!(question.text.contains("1. Поправить. 2. Проверить."), "{}", question.text);
    system.answer("s1", &question.id, Reply::Yes).await.unwrap();
    let decision = asking.await.unwrap()["hookSpecificOutput"]["decision"].clone();
    assert_eq!(decision["updatedInput"]["plan"], "1. Поправить.\n2. Проверить.");
}

/// A turn whose own agents still run is not over; a build behind it is told with the end.
#[tokio::test]
async fn what_still_runs_behind_a_turn() {
    let system = system();
    let events = heard(&system);
    system.hook(&prompt("Проверь всё"), NOW).await;
    let task = |kind: &str, what: &str| json!({"id": "t", "type": kind, "status": "running", "description": what});
    let end = |tasks: Value| hook("Stop", json!({"last_assistant_message": "Жду.", "background_tasks": tasks}));
    system.hook(&end(json!([task("subagent", "Ищет ошибки")])), NOW).await;
    assert!(
        matches!(last(&events), SystemEvent::State { state: SystemState::Working, line, .. } if line.as_deref() == Some("Ищет ошибки"))
    );
    system.hook(&end(json!([task("shell", "npm run build")])), NOW).await;
    let ended = last(&events);
    assert!(
        matches!(&ended, SystemEvent::Ended { state: SystemState::Ready, outcome, .. } if outcome.summary.as_deref() == Some("Жду. В фоне ещё идёт: npm run build.")),
        "{ended:?}"
    );
}

/// A program that notes what it was called with, and lists no sessions.
fn stub(dir: &std::path::Path, list: &str) -> std::path::PathBuf {
    let program = test_stub::put(dir, "claude");
    std::fs::write(dir.join("agents.json"), list).unwrap();
    program
}

/// A closed session goes on in its own folder, in the background, and its new turn is the same work.
#[tokio::test]
async fn a_closed_session_goes_on_as_the_same_work() {
    let dir = tempfile::tempdir().unwrap();
    let program = stub(dir.path(), "[]");
    let system = SessionSystem::claude_code(Arc::new(move || Some(program.clone())));
    let events = heard(&system);
    let here = json!(dir.path().display().to_string());
    let at = |mut input: Value| {
        input["cwd"] = here.clone();
        input["permission_mode"] = json!("bypassPermissions");
        input
    };
    system.hook(&at(prompt("Поправь")), NOW).await;
    system.hook(&at(hook("Stop", json!({"last_assistant_message": "Готово."}))), NOW).await;
    system.hook(&at(hook("SessionEnd", json!({}))), NOW).await;
    assert!(system.takes_words("s1"));
    system.tell("s1", "добавь тест", When::After).await.unwrap();
    let ran = std::fs::read_to_string(dir.path().join("resumed.log")).unwrap();
    let args: Vec<String> = serde_json::from_str(ran.trim()).unwrap();
    let words = "The person said through DuoWave: добавь тест";
    assert_eq!(args[..3], ["--resume", "s1", "--bg"]);
    assert_eq!(args[args.len() - 3..], ["--permission-mode", "default", words]);
    // The program made a copy: its prompt is ours, so it is the same work.
    let count = events.lock().unwrap().len();
    let mut copy = at(prompt(words));
    copy["session_id"] = json!("s1-copy");
    system.hook(&copy, NOW).await;
    let told = events.lock().unwrap()[count..].to_vec();
    assert!(
        matches!(&told[..], [SystemEvent::State { work, state: SystemState::Working, .. }] if work == "s1"),
        "{told:?}"
    );
    copy["hook_event_name"] = json!("PermissionRequest");
    copy["tool_name"] = json!("Bash");
    copy["tool_input"] = json!({"command": "npm test"});
    let asking = sent(&system, copy, NOW);
    let question = asked(&system).await;
    assert_eq!(question.aloud_after_ms, None, "nobody sits at its terminal");
    system.answer("s1", &question.id, Reply::No).await.unwrap();
    assert_eq!(asking.await.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "deny");
}

/// A session still open where it began is not begun a second time.
#[tokio::test]
async fn a_session_open_in_a_terminal_is_not_doubled() {
    let dir = tempfile::tempdir().unwrap();
    let list = r#"[{"kind": "interactive", "sessionId": "s1", "name": "site", "status": "idle"}]"#;
    let program = stub(dir.path(), list);
    let system = SessionSystem::claude_code(Arc::new(move || Some(program.clone())));
    let mut end = hook("SessionEnd", json!({}));
    end["cwd"] = json!(dir.path().display().to_string());
    let mut begun = prompt("Поправь");
    begun["cwd"] = end["cwd"].clone();
    system.hook(&begun, NOW).await;
    system.hook(&end, NOW).await;
    let refused = system.tell("s1", "ещё", When::After).await.unwrap_err();
    assert!(refused.why.contains("ещё открыта"), "{}", refused.why);
}

/// A dangerous command is marked so (only a tap approves it); a long last message is cut to its first sentences.
#[test]
fn a_dangerous_command_is_marked_and_a_long_message_is_cut_at_a_sentence() {
    assert!(asks::dangerous(&json!({"command": "git push origin HEAD"})));
    assert!(asks::dangerous(&json!({"command": ["sudo", "rm"]})), "as its words");
    assert!(!asks::dangerous(&json!({"command": "npm test"})));
    let long = format!("{} Второе предложение.", "Первое предложение. ".repeat(20));
    let (summary, more) = summary_of(&long);
    assert!(summary.ends_with('.') && summary.chars().count() <= SUMMARY, "{summary}");
    assert_eq!(more.as_deref(), Some(long.trim()));
}

/// Its sessions as Claude Code lists them, also those its hooks did not tell (begun before the plugin).
#[tokio::test]
async fn it_lists_the_sessions_claude_code_lists() {
    let dir = tempfile::tempdir().unwrap();
    let program = stub(
        dir.path(),
        r#"[{"pid": 7, "cwd": "/work/site", "kind": "interactive", "startedAt": 1764200000000,
            "sessionId": "s-hand", "name": "site-3f", "status": "busy"},
           {"pid": 8, "cwd": "/work/blog", "kind": "interactive", "startedAt": 1764200000001,
            "sessionId": "s-idle", "name": "blog-1a", "status": "idle"},
           {"pid": 9, "cwd": "/work/fish", "kind": "interactive", "startedAt": 1764200000002,
            "sessionId": "s-waits", "name": "tes-d3", "status": "waiting", "waitingFor": "permission prompt"}]"#,
    );
    let system = SessionSystem::claude_code(Arc::new(move || Some(program.clone())));
    assert!(system.ready().await.ready);
    let listed = system.list().await;
    let busy = listed.iter().find(|seen| seen.id == "s-hand").unwrap();
    assert_eq!((busy.title.as_str(), busy.state, busy.outside), ("site-3f", SystemState::Working, true));
    assert_eq!(busy.place.as_deref(), Some("/work/site"));
    let idle = listed.iter().find(|seen| seen.id == "s-idle").unwrap();
    assert_eq!(idle.state, SystemState::Ready);
    // Its wait in the home's words, not in the program's own English ones (finding 25 of the hand checks of 26.12).
    let waits = listed.iter().find(|seen| seen.id == "s-waits").unwrap();
    let line = waits.line.as_deref();
    assert_eq!((waits.state, line), (SystemState::WaitsPerson, Some("Ждёт вашего ответа в терминале.")));
    assert!(system.why_no_words("s-waits").is_some_and(|why| why.contains("Подключите DuoWave")));
    // A session the list alone shows is only watched: it takes no words, and says so before any is sent (the
    // re-check of 11.12, N44).
    assert!(!system.takes_words("s-hand"));
    assert!(system.tell("s-hand", "и ещё", When::After).await.is_err());
    assert_eq!(crate::talk::system::check(&*system, None).await, Vec::<String>::new());
    // DuoWave's own runs in its works' copies are not works begun outside (the hand check of 27.11).
    system.ours_under(std::path::PathBuf::from("/work/blog"));
    assert!(system.list().await.iter().all(|seen| seen.id != "s-idle"));
}

#[test]
fn an_old_plugin_is_heard_and_forgotten_once_updated() {
    let system = system();
    assert_eq!(system.plugin_old(), None, "no hook yet");
    system.heard_plugin(None);
    let need = plugin::PLUGIN_VERSION.to_string();
    assert_eq!(system.plugin_old(), Some(PluginOld { heard: "1.0.0".into(), need: need.clone() }));
    system.plugin_updated();
    assert_eq!(system.plugin_old(), None);
    system.heard_plugin(Some(&need));
    assert_eq!(system.plugin_old(), None);
}

/// The refusal names the true reason and what helps (29.12: every session was told «Подключите DuoWave», while Claude
/// Code was connected, to another DuoWave on the same computer).
#[test]
fn a_session_not_heard_says_why() {
    use plugin::Plugged;
    let why = |plugged: Plugged| why_not_heard(&plugged, "Claude Code");
    let elsewhere = why(Plugged::Elsewhere("/other/claude-plugin".into()));
    assert!(elsewhere.contains("к другой DuoWave") && !elsewhere.contains("/other"), "{elsewhere}");
    assert!(why(Plugged::Here).contains("начат до того"));
    assert_eq!(why(Plugged::Nobody), why(Plugged::Untold), "with no record to read nothing is made up");
    assert!(why(Plugged::Nobody).contains("Подключите DuoWave к Claude Code"));
}
