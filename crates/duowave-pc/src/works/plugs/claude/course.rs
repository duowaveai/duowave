//! Claude Code by hand in the course (docs/plans/course-and-lessons.md, «Who writes what»). Its hooks' tool calls
//! become `step.tool` events: names, paths, commands and outcomes, never a tool's output. A prompt in a session that is
//! already a work becomes a `work.answer`. A turn's end becomes a `step.end`. The session's work is found by its
//! target, `claude-code/<session>`.
//!
//! The watch rules look at each tool call before it runs (`PreToolUse`). A rule that asks makes Claude Code ask in its
//! terminal. A rule that stops denies the call, and the work stops. The approved lessons of the work folder the
//! session is in go in as added context, once: at the session's start, else at its first prompt.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::{locked, ClaudeByHand, CLAUDE_BY_HAND};
use crate::course::{self, kinds, Event, How};
use crate::memory::lessons::{self, Used};
use crate::settings::definitions::WORK_FOLDERS;
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::works::events::{Place, Tool};
use crate::works::watch::{Action, Hit, Watcher};

/// The work folders now: their ids and paths.
pub type Folders = Arc<dyn Fn() -> Vec<(String, PathBuf)> + Send + Sync>;
/// The lessons of a folder as a block (memory/lessons.rs, `block_for`): the database, the folder's id, the language.
pub type Lessons = Arc<dyn Fn(&Db, &str, &str, Used<'_>) -> Option<String> + Send + Sync>;

/// A prompt's words in a `work.answer`: their start.
const ANSWER: usize = 300;
/// At most this many calls held before their end are kept; past it they are forgotten.
const HELD_KEPT: usize = 1000;

/// What the hooks need of the course: the event log, the watch rules, the work folders, the lessons. Given once at
/// wiring. Without it the hooks report to the works as before and write no events.
pub struct Course {
    pub db: Arc<Db>,
    pub watch: Option<Arc<Watcher>>,
    pub folders: Folders,
    pub lessons: Lessons,
}

impl Course {
    /// The course of this database: the folders from the settings, the lessons from memory.
    pub fn new(db: Arc<Db>, settings: Arc<SettingsService>, watch: Option<Arc<Watcher>>) -> Course {
        let folders: Folders = Arc::new(move || {
            settings
                .get(&WORK_FOLDERS, None)
                .unwrap_or_default()
                .into_iter()
                .map(|folder| (folder.id, PathBuf::from(folder.path)))
                .collect()
        });
        Course { db, watch, folders, lessons: Arc::new(lessons::block_for) }
    }

    /// The work folder a session works in: the deepest one its `cwd` is under.
    fn folder_of(&self, cwd: Option<&str>) -> Option<String> {
        let cwd = Path::new(cwd?);
        (self.folders)()
            .into_iter()
            .filter(|(_, path)| !path.as_os_str().is_empty() && cwd.starts_with(path))
            .max_by_key(|(_, path)| path.components().count())
            .map(|(id, _)| id)
    }
}

/// What the course keeps of a session.
#[derive(Debug, Clone, Default)]
pub(super) struct OfSession {
    /// The brain's work of the session and its course, once found.
    work: Option<(String, Option<String>)>,
    /// The lessons went in.
    lessons: bool,
    /// A prompt came since the gateway started.
    prompted: bool,
}

/// A tool call as the course knows it: its kind, the path and the command.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub kind: &'static str,
    pub path: Option<String>,
    pub command: Option<String>,
}

/// A Claude Code tool by its name and input, in the steps' words (works/harness, `ToolKind`).
pub fn call_of(tool: &str, input: &Value) -> Call {
    let field =
        |name: &str| input.get(name).and_then(Value::as_str).map(str::to_string).filter(|text| !text.is_empty());
    let kind = match tool {
        "Read" => "read",
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => "edit",
        "Bash" | "BashOutput" | "KillShell" | "KillBash" => "execute",
        "Glob" | "Grep" | "LS" => "search",
        "WebFetch" | "WebSearch" => "fetch",
        "TodoWrite" => "think",
        _ => "other",
    };
    let path = field("file_path").or_else(|| field("notebook_path")).or_else(|| field("path"));
    let command = if tool == "Bash" { field("command") } else { None };
    Call { kind, path, command }
}

/// The answer to `PreToolUse` when a rule asks (Claude Code asks in its terminal) or stops (the call is denied).
pub fn ask_answer(hit: &Hit) -> Value {
    let decision = if hit.action == Action::Stop { "deny" } else { "ask" };
    json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
        "permissionDecisionReason": format!("DuoWave: {}", hit.title),
    }})
}

/// The answer that adds context to the session (`SessionStart`, `UserPromptSubmit`).
pub fn context_answer(event: &str, block: &str) -> Value {
    json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": block}})
}

/// Whether a tool's answer says it went well: not interrupted, not an error.
fn went_well(response: Option<&Value>) -> bool {
    let Some(Value::Object(response)) = response else { return true };
    let flag = |name: &str| response.get(name).and_then(Value::as_bool);
    flag("interrupted") != Some(true) && flag("is_error") != Some(true) && flag("success") != Some(false)
}

fn text<'a>(input: &'a Value, name: &str) -> Option<&'a str> {
    input.get(name).and_then(Value::as_str).filter(|text| !text.is_empty())
}

impl ClaudeByHand {
    /// The course from now on: events, the watch rules, the lessons. Once, at wiring.
    pub fn attach(&self, course: Course) {
        let _ = self.course.set(course);
    }

    /// Where a session's events belong: its work and course once the brain has them, the folder by its `cwd`.
    fn place_of(&self, course: &Course, session: &str, cwd: Option<&str>) -> Place {
        let known = locked(&self.of_sessions).get(session).and_then(|of| of.work.clone());
        let work = known.or_else(|| {
            let found = course::work_of_target(&course.db, &format!("{CLAUDE_BY_HAND}/{session}"))?;
            locked(&self.of_sessions).entry(session.to_string()).or_default().work = Some(found.clone());
            Some(found)
        });
        let (work, of_course) = work.map_or((None, None), |(work, of_course)| (Some(work), of_course));
        Place {
            course: of_course,
            work,
            system: CLAUDE_BY_HAND.into(),
            folder: course.folder_of(cwd),
            cwd: cwd.map(str::to_string),
        }
    }

    /// A tool call of a hook's input as a `step.tool` event of its place.
    fn tool_event(place: &Place, input: &Value, ok: Option<bool>) -> Event {
        let name = text(input, "tool_name").unwrap_or("tool");
        let call = call_of(name, input.get("tool_input").unwrap_or(&Value::Null));
        Tool {
            tool: call.kind,
            title: Some(name),
            path: call.path.as_deref(),
            command: call.command.as_deref(),
            ok,
            call: text(input, "tool_use_id"),
            cwd: place.cwd.as_deref(),
        }
        .event(place)
    }

    /// The lessons of the session's folder as added context, when they did not go in yet.
    fn lessons(&self, course: &Course, session: &str, place: &Place, hook: &str) -> Option<Value> {
        let folder = place.folder.as_deref()?;
        if locked(&self.of_sessions).get(session).is_some_and(|of| of.lessons) {
            return None;
        }
        let language = crate::locale::text::language_now().unwrap_or_else(|| crate::locale::SOURCE.to_string());
        let used = Used {
            course: place.course.as_deref().unwrap_or(course::NONE),
            work: place.work.as_deref(),
            place: "hook",
        };
        let block = (course.lessons)(&course.db, folder, &language, used).filter(|block| !block.trim().is_empty())?;
        locked(&self.of_sessions).entry(session.to_string()).or_default().lessons = true;
        Some(context_answer(hook, &block))
    }

    /// `SessionStart`: the lessons of its folder.
    pub(super) fn course_start(&self, session: &str, cwd: Option<&str>) -> Option<Value> {
        let course = self.course.get()?;
        let place = self.place_of(course, session, cwd);
        self.lessons(course, session, &place, "SessionStart")
    }

    /// A person's prompt, before the brain hears it: the words added to a session that is already a work; the lessons
    /// at the first prompt when the start did not give them.
    pub(super) fn course_prompt(&self, session: &str, cwd: Option<&str>, prompt: &str) -> Option<Value> {
        let course = self.course.get()?;
        let place = self.place_of(course, session, cwd);
        if place.work.is_some() {
            let event = place.event(kinds::WORK_ANSWER, How::Said).text(course::cut(prompt.trim(), ANSWER));
            course.db.course().write(Event { who: course::HOUSEHOLD.into(), ..event });
        }
        let first = {
            let mut sessions = locked(&self.of_sessions);
            let of = sessions.entry(session.to_string()).or_default();
            !std::mem::replace(&mut of.prompted, true)
        };
        if first {
            self.lessons(course, session, &place, "UserPromptSubmit")
        } else {
            None
        }
    }

    /// `PreToolUse`: the watch rules before the call runs. A rule that asks or stops answers; else no decision.
    pub(super) fn course_before(&self, session: &str, cwd: Option<&str>, input: &Value) -> Option<Value> {
        let course = self.course.get()?;
        let watch = course.watch.as_ref()?;
        let place = self.place_of(course, session, cwd);
        let hit = watch.before(&Self::tool_event(&place, input, None))?;
        if let Some(call) = text(input, "tool_use_id") {
            let mut held = locked(&self.held);
            if held.len() >= HELD_KEPT {
                held.clear();
            }
            held.entry(call.to_string()).or_default().push(hit.rule.clone());
        }
        Some(ask_answer(&hit))
    }

    /// `PostToolUse` and `PostToolUseFailure`: the call as a `step.tool` event, with the rules already held before it.
    pub(super) fn course_after(&self, session: &str, cwd: Option<&str>, input: &Value, failed: bool) {
        let Some(course) = self.course.get() else { return };
        let place = self.place_of(course, session, cwd);
        let ok = !failed && went_well(input.get("tool_response"));
        let mut event = Self::tool_event(&place, input, Some(ok));
        let held = text(input, "tool_use_id").and_then(|call| locked(&self.held).remove(call));
        if let (Some(held), Some(Value::Object(data))) = (held, event.data.as_mut()) {
            data.insert("held".into(), json!(held));
        }
        course.db.course().write(event);
    }

    /// A turn's end as a `step.end` event.
    pub(super) fn course_end(&self, session: &str, cwd: Option<&str>, outcome: &str) {
        let Some(course) = self.course.get() else { return };
        let place = self.place_of(course, session, cwd);
        course.db.course().write(place.event(kinds::STEP_END, How::Seen).data(json!({ "outcome": outcome })));
    }

    /// The session ended: what the course kept of it goes.
    pub(super) fn course_forget(&self, session: &str) {
        locked(&self.of_sessions).remove(session);
    }
}

#[cfg(test)]
mod tests;
