use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::core::events::EventBus;
use crate::course::{Filter, Stored};
use crate::settings::definitions::WorkFolder;
use crate::works::plugs::claude::ASK_WAIT;

const LESSONS: &str = "- Перед коммитом запусти npm test.";

/// A Claude Code by hand with its course: the folder `sayt` at `/work/site`, the watch rules live, lessons from a
/// double that has some for `sayt`.
fn bench() -> (Arc<Db>, ClaudeByHand) {
    let db = Arc::new(Db::memory());
    let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
    let folder: WorkFolder =
        serde_json::from_value(json!({"id": "sayt", "name": "Сайт", "path": "/work/site"})).unwrap();
    settings.set(&WORK_FOLDERS, &vec![folder], None).unwrap();
    let watch = Watcher::new(&db, Some(settings.clone()));
    db.course().watch(watch.clone());
    let system = ClaudeByHand::new(Arc::new(|| None));
    let mut course = Course::new(db.clone(), settings, Some(watch));
    course.lessons = Arc::new(|_: &Db, folder: &str, _: &str, used: Used<'_>| {
        (folder == "sayt" && used.place == "hook").then(|| LESSONS.to_string())
    });
    system.attach(course);
    (db, system)
}

fn hook(session: &str, cwd: &str, event: &str, more: Value) -> Value {
    let mut input = json!({"session_id": session, "cwd": cwd, "hook_event_name": event});
    if let (Some(input), Some(more)) = (input.as_object_mut(), more.as_object()) {
        input.extend(more.clone());
    }
    input
}

fn of_kind(db: &Db, kind: &str) -> Vec<Stored> {
    course::read(db, &Filter { kinds: vec![kind.into()], ..Filter::default() }).unwrap()
}

#[test]
fn claude_codes_tools_in_the_steps_words() {
    let edit = call_of("Edit", &json!({"file_path": "/work/site/a.ts", "old_string": "a", "new_string": "b"}));
    assert_eq!(edit, Call { kind: "edit", path: Some("/work/site/a.ts".into()), command: None });
    let bash = call_of("Bash", &json!({"command": "npm test", "description": "Run the tests"}));
    assert_eq!(bash, Call { kind: "execute", path: None, command: Some("npm test".into()) });
    assert_eq!(call_of("NotebookEdit", &json!({"notebook_path": "/n.ipynb"})).path.as_deref(), Some("/n.ipynb"));
    assert_eq!(call_of("Grep", &json!({"pattern": "x", "path": "/work/site"})).kind, "search");
    assert_eq!(call_of("mcp__duowave__home", &json!({})).kind, "other");
}

#[test]
fn the_answers_ask_deny_and_add_context() {
    let hit = Hit {
        rule: "secret-read".into(),
        title: "Читает секрет".into(),
        action: Action::Ask,
        severity: crate::works::watch::Severity::High,
    };
    assert_eq!(
        ask_answer(&hit),
        json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask",
            "permissionDecisionReason": "DuoWave: Читает секрет"}})
    );
    let stop = Hit { action: Action::Stop, ..hit };
    assert_eq!(ask_answer(&stop)["hookSpecificOutput"]["permissionDecision"], "deny");
    assert_eq!(
        context_answer("SessionStart", LESSONS),
        json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": LESSONS}})
    );
}

/// A secret read: the rule asks before it runs, its end is a `step.tool` event that says it was held, and the rule
/// is not marked again. A failed command: its event, no output in it.
#[tokio::test]
async fn tool_calls_are_events_and_the_rules_ask_before_they_run() {
    let (db, system) = bench();
    let read = json!({"tool_name": "Read", "tool_input": {"file_path": "/work/site/.env"}, "tool_use_id": "tu1"});
    let answer = system.hook(&hook("s1", "/work/site", "PreToolUse", read.clone()), ASK_WAIT).await;
    assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "ask");
    assert_eq!(
        answer["hookSpecificOutput"]["permissionDecisionReason"], "DuoWave: Читает секрет",
        "the source language in tests"
    );
    let mut after = read.clone();
    after["tool_response"] = json!({"file": {"content": "KEY=secret value"}});
    assert_eq!(system.hook(&hook("s1", "/work/site", "PostToolUse", after), ASK_WAIT).await, json!({}));

    let tools = of_kind(&db, kinds::STEP_TOOL);
    assert_eq!(tools.len(), 1, "one event a call, at its end");
    let event = &tools[0].event;
    assert_eq!((event.kind.as_str(), event.who.as_str(), event.how), ("step.tool", "system-claude-code", How::Seen));
    assert_eq!(
        (event.system.as_deref(), event.folder.as_deref(), event.course.as_str()),
        (Some("claude-code"), Some("sayt"), course::NONE)
    );
    assert_eq!(
        event.data,
        Some(json!({"tool": "read", "title": "Read", "path": "/work/site/.env", "call": "tu1", "cwd": "/work/site",
            "ok": true, "held": ["secret-read"]}))
    );
    let rules = of_kind(&db, kinds::RULE);
    assert_eq!(rules.len(), 1, "held before, not marked again");
    assert_eq!(rules[0].event.field("done"), Some("held"));

    let test = json!({"tool_name": "Bash", "tool_input": {"command": "npm test"}, "tool_use_id": "tu2"});
    assert_eq!(system.hook(&hook("s1", "/work/site", "PreToolUse", test.clone()), ASK_WAIT).await, json!({}));
    let mut failed = test.clone();
    failed["error"] = json!("Exit code 1\nsecret output of the tests");
    system.hook(&hook("s1", "/work/site", "PostToolUseFailure", failed), ASK_WAIT).await;
    let tools = of_kind(&db, kinds::STEP_TOOL);
    let event = &tools[1].event;
    assert_eq!(event.text.as_deref(), Some("execute npm test"));
    assert_eq!(event.data.as_ref().unwrap()["ok"], json!(false));
    let whole = serde_json::to_string(&course::read(&db, &Filter::default()).unwrap()).unwrap();
    assert!(!whole.contains("secret output") && !whole.contains("secret value"), "{whole}");

    // An interrupted command did not go well either.
    let mut cut = test.clone();
    cut["tool_response"] = json!({"stdout": "", "interrupted": true});
    system.hook(&hook("s1", "/work/site", "PostToolUse", cut), ASK_WAIT).await;
    assert_eq!(of_kind(&db, kinds::STEP_TOOL)[2].event.data.as_ref().unwrap()["ok"], json!(false));
}

/// The lessons go in once: at the start, else at the first prompt, and only in a work folder. A prompt to a session
/// that is a work already is the person's words added; the turn's end is a `step.end`.
#[tokio::test]
async fn the_lessons_go_in_once_and_a_prompt_to_a_work_is_its_answer() {
    let (db, system) = bench();
    let start =
        system.hook(&hook("s1", "/work/site/src", "SessionStart", json!({"source": "startup"})), ASK_WAIT).await;
    assert_eq!(start, context_answer("SessionStart", LESSONS));
    let first = hook("s1", "/work/site/src", "UserPromptSubmit", json!({"prompt": "Поправь опечатку"}));
    assert_eq!(system.hook(&first, ASK_WAIT).await, json!({}), "given at the start");
    assert!(of_kind(&db, kinds::WORK_ANSWER).is_empty(), "the first prompt begins the work");

    db.with(|c| {
        c.execute(
            "INSERT INTO works (id, kind, executor, target, title, state, origin, device, started_at, updated_at, course)
             VALUES ('9', 'system', 'system', 'claude-code/s1', 'Поправь опечатку', 'ready', '{}', 'pc', 1, 1,
                     'c-00000000000a')",
            [],
        )
    })
    .unwrap();
    let more = hook("s1", "/work/site/src", "UserPromptSubmit", json!({"prompt": "  и в CHANGELOG тоже  "}));
    assert_eq!(system.hook(&more, ASK_WAIT).await, json!({}));
    let answers = of_kind(&db, kinds::WORK_ANSWER);
    assert_eq!(answers.len(), 1);
    let answer = &answers[0].event;
    assert_eq!((answer.course.as_str(), answer.work.as_deref()), ("c-00000000000a", Some("9")));
    assert_eq!((answer.who.as_str(), answer.how), (course::HOUSEHOLD, How::Said));
    assert_eq!(answer.text.as_deref(), Some("и в CHANGELOG тоже"));
    assert_eq!((answer.system.as_deref(), answer.folder.as_deref()), (Some("claude-code"), Some("sayt")));

    system.hook(&hook("s1", "/work/site/src", "Stop", json!({"last_assistant_message": "Готово."})), ASK_WAIT).await;
    let ends = of_kind(&db, kinds::STEP_END);
    assert_eq!(ends.len(), 1);
    assert_eq!((ends[0].event.work.as_deref(), ends[0].event.field("outcome")), (Some("9"), Some("done")));

    // A session begun before the gateway: the lessons at its first prompt.
    let other = hook("s2", "/work/site", "UserPromptSubmit", json!({"prompt": "Что тут?"}));
    assert_eq!(system.hook(&other, ASK_WAIT).await, context_answer("UserPromptSubmit", LESSONS));
    let again = hook("s2", "/work/site", "UserPromptSubmit", json!({"prompt": "А ещё?"}));
    assert_eq!(system.hook(&again, ASK_WAIT).await, json!({}));
    // Outside the work folders: nothing to add.
    let outside = hook("s3", "/tmp/elsewhere", "SessionStart", json!({}));
    assert_eq!(system.hook(&outside, Duration::from_secs(1)).await, json!({}));
}
