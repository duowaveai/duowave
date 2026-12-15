//! The steps of works as events of their course (docs/plans/course-and-lessons.md, «Who writes what»: Runs, Claude
//! Code by hand, the command plug). A step becomes one short event: its kind, how it is known, a line and small data.
//! Names, paths, commands and outcomes only: never a tool's output, a file's content or a diff. The whole of a step
//! stays in the run's journal, and the event points at it by `steps:<work>/<n>#<seq>`.

use std::sync::Mutex;

use serde_json::{json, Map, Value};

use super::harness::{Chore, Step, ToolKind, ToolState};
use crate::course::{self, kinds, Event, How};
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The system of our own runner.
pub const DUOWAVE: &str = "duowave";

/// What a tool's title keeps in an event: its start.
const TITLE: usize = 120;

/// Where a step belongs: the work's course and id (the brain's work), the system, the work folder, and the folder the
/// agent works in (a work copy, a session's `cwd`) for the watch rules' «outside the folder».
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub course: Option<String>,
    pub work: Option<String>,
    pub system: String,
    pub folder: Option<String>,
    pub cwd: Option<String>,
}

impl Place {
    /// An event of this place: its course (`none` while unknown), the system as who, the work, the system, the folder.
    pub fn event(&self, kind: &str, how: How) -> Event {
        let mut event =
            Event::new(self.course.as_deref().unwrap_or(course::NONE), kind, course::system(&self.system), how)
                .system(self.system.clone());
        if let Some(work) = &self.work {
            event = event.work(work.clone());
        }
        if let Some(folder) = &self.folder {
            event = event.folder(folder.clone());
        }
        event
    }
}

/// A tool kind's name, as the steps' journal writes it: `read`, `edit`, `execute`…
pub fn tool_name(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Delete => "delete",
        ToolKind::Move => "move",
        ToolKind::Search => "search",
        ToolKind::Execute => "execute",
        ToolKind::Think => "think",
        ToolKind::Fetch => "fetch",
        ToolKind::SwitchMode => "switch_mode",
        ToolKind::Other => "other",
    }
}

fn chore_name(chore: Chore) -> &'static str {
    match chore {
        Chore::Copy => "copy",
        Chore::Prepare => "prepare",
        Chore::Commit => "commit",
        Chore::Fetch => "fetch",
        Chore::Check => "check",
    }
}

/// At most `max` characters.
fn short(text: &str, max: usize) -> String {
    course::cut(text.trim(), max)
}

/// The fields of data that are there.
fn data(fields: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (name, value) in fields {
        let empty = match value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            _ => false,
        };
        if !empty {
            map.insert(name.to_string(), value.clone());
        }
    }
    Value::Object(map)
}

/// What a tool call is, as an event's fields: the tool, its title when it says more than the path or the command, the
/// path, the command, whether it went well, the call's id, where the agent works.
pub struct Tool<'a> {
    pub tool: &'a str,
    pub title: Option<&'a str>,
    pub path: Option<&'a str>,
    pub command: Option<&'a str>,
    /// None: not ended yet (asked before it runs).
    pub ok: Option<bool>,
    pub call: Option<&'a str>,
    pub cwd: Option<&'a str>,
}

impl Tool<'_> {
    /// A `step.tool` event of this place: a line of what it did, and its names, path, command and outcome.
    pub fn event(&self, place: &Place) -> Event {
        let title = self
            .title
            .filter(|title| !title.trim().is_empty() && Some(*title) != self.path && Some(*title) != self.command);
        let what = self.command.or(self.path).or(title).unwrap_or_default();
        let line = if what.is_empty() { self.tool.to_string() } else { format!("{} {}", self.tool, short(what, 200)) };
        let mut fields = vec![
            ("tool", json!(self.tool)),
            ("title", json!(title.map(|title| short(title, TITLE)))),
            ("path", json!(self.path)),
            ("command", json!(self.command)),
            ("call", json!(self.call)),
            ("cwd", json!(self.cwd.or(place.cwd.as_deref()))),
        ];
        if let Some(ok) = self.ok {
            fields.push(("ok", json!(ok)));
        }
        place.event(kinds::STEP_TOOL, How::Seen).text(line).data(data(&fields))
    }
}

/// A run's step as an event of its place; None for what is not an event: the plan and the spend (the router has the
/// spend), the journal's cut, a tool call still going (its end is the event).
pub fn of_step(place: &Place, step: &Step, run: u32) -> Option<Event> {
    let how = step.how();
    let event = match step {
        Step::Begin { session, model, billing, version, protocol, .. } => {
            place.event(kinds::STEP_BEGIN, how).data(data(&[
                ("run", json!(run)),
                ("model", json!(model)),
                ("billing", json!(billing)),
                ("version", json!(version)),
                ("protocol", json!(protocol)),
                ("session", json!(session)),
            ]))
        }
        Step::Says { text, .. } => place.event(kinds::STEP_SAYS, how).text(text.clone()),
        Step::Thinks { text, .. } => place.event(kinds::STEP_THINKS, how).text(text.clone()),
        Step::Tool { id, kind, title, path, command, state, .. } => {
            let ok = match state {
                ToolState::Completed => true,
                ToolState::Failed => false,
                ToolState::Pending | ToolState::InProgress => return None,
            };
            let tool = Tool {
                tool: tool_name(*kind),
                title: Some(title.as_str()),
                path: path.as_deref(),
                command: command.as_deref(),
                ok: Some(ok),
                call: Some(id.as_str()).filter(|id| !id.is_empty()),
                cwd: None,
            };
            let mut event = tool.event(place);
            event.how = how;
            event
        }
        Step::Denied { tool, what } => place
            .event(kinds::STEP_DENIED, how)
            .text(format!("{tool}: {}", short(what, 200)))
            .data(data(&[("tool", json!(tool)), ("why", json!(short(what, 300)))])),
        Step::Retry { reason, attempt, wait_ms } => place
            .event(kinds::STEP_RETRY, how)
            .text(reason.clone())
            .data(data(&[("why", json!(reason)), ("attempt", json!(attempt)), ("wait_ms", json!(wait_ms))])),
        Step::Limit { until } => {
            place.event(kinds::STEP_LIMIT, how).data(data(&[("limit", json!("plan")), ("until", json!(until))]))
        }
        Step::Asks { tool, what, allowed } => place
            .event(kinds::STEP_ASKS, how)
            .text(format!("{tool}: {}", short(what, 200)))
            .data(data(&[("tool", json!(tool)), ("allowed", json!(allowed))])),
        Step::Chore { chore, command, ok, .. } => {
            let name = chore_name(*chore);
            let line = match command {
                Some(command) => format!("{name}: {}", short(command, 200)),
                None => name.to_string(),
            };
            place.event(kinds::STEP_CHORE, how).text(line).data(data(&[
                ("chore", json!(name)),
                ("command", json!(command)),
                ("ok", json!(ok)),
            ]))
        }
        Step::End { outcome, error, usd_micro, unknown, .. } => {
            let mut event = place.event(kinds::STEP_END, how).data(data(&[
                ("outcome", json!(outcome)),
                ("run", json!(run)),
                ("usd_micro", json!(usd_micro)),
                ("unknown", json!(unknown)),
            ]));
            if let Some(error) = error.as_deref().filter(|error| !error.trim().is_empty()) {
                event = event.text(short(error, 300));
            }
            event
        }
        Step::Plan { .. } | Step::Usage { .. } | Step::Cut => return None,
    };
    Some(event)
}

/// The events of one run of our runner: its place, with the brain's work and course looked up until found (the brain
/// names its work's target a moment after the run begins).
pub struct RunEvents {
    /// The folder work's id: the brain's work has it as its target, and the steps' journal is under it.
    target: String,
    run: u32,
    started_at: u64,
    place: Mutex<(Place, bool)>,
}

impl RunEvents {
    pub fn new(target: &str, run: u32, started_at: u64, place: Place) -> RunEvents {
        RunEvents { target: target.to_string(), run, started_at, place: Mutex::new((place, false)) }
    }

    /// The events of a run of a work a hub began (works/hub.rs): no work of this gateway's is looked up for it, the hub
    /// puts in its own course and work.
    pub fn for_hub(self) -> RunEvents {
        self.place.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).1 = true;
        self
    }

    fn place(&self, db: &Db) -> Place {
        let mut kept = self.place.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !kept.1 {
            if let Some((work, course)) = course::work_of_target(db, &self.target) {
                kept.0.work = Some(work);
                kept.0.course = course;
                kept.1 = true;
            }
        }
        kept.0.clone()
    }

    /// A step heard: its event queued, pointing at the step's place in the journal when it was written there.
    pub fn heard(&self, db: &Db, step: &Step, at: Option<u64>) {
        if let Some(event) = self.event(db, step, at) {
            db.course().write(event);
        }
    }

    /// A step's event, pointing at the step's place in the journal when it was written there; None for what is not
    /// one.
    pub fn event(&self, db: &Db, step: &Step, at: Option<u64>) -> Option<Event> {
        if matches!(step, Step::Plan { .. } | Step::Usage { .. } | Step::Cut)
            || matches!(step, Step::Tool { state: ToolState::Pending | ToolState::InProgress, .. })
        {
            return None;
        }
        let place = self.place(db);
        let mut event = of_step(&place, step, self.run)?;
        if matches!(step, Step::End { .. }) {
            if let Some(Value::Object(fields)) = event.data.as_mut() {
                fields.insert("ms".into(), json!(now_ms().saturating_sub(self.started_at)));
            }
        }
        if let Some(at) = at {
            event = event.reference(format!("steps:{}/{}#{at}", self.target, self.run));
        }
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::harness::Diff;

    fn place() -> Place {
        Place {
            course: Some("c-0123456789ab".into()),
            work: Some("17".into()),
            system: DUOWAVE.into(),
            folder: Some("sayt".into()),
            cwd: Some("/data/works/w1/copy".into()),
        }
    }

    fn tool(state: ToolState) -> Step {
        Step::Tool {
            id: "t1".into(),
            kind: ToolKind::Execute,
            title: "Run the tests".into(),
            path: None,
            command: Some("npm test".into()),
            output: Some("secret output of the tests".into()),
            diff: vec![Diff { path: "a.txt".into(), old: Some("the old line".into()), new: "the new line".into() }],
            state,
        }
    }

    /// Each step of a run is its event: the kind, how it is known, a line and small data; never a tool's output or a
    /// diff; the plan, the spend, the cut and a call still going are no events.
    #[test]
    fn steps_become_events_of_their_kinds_without_outputs_or_diffs() {
        let place = place();
        let kind = |step: Step| of_step(&place, &step, 2).map(|event| (event.kind.clone(), event.how));
        let begin = Step::Begin {
            session: Some("s1".into()),
            model: Some("sonnet".into()),
            billing: Some("plan".into()),
            version: None,
            protocol: None,
            prompt: Some("the whole task".into()),
        };
        let event = of_step(&place, &begin, 2).unwrap();
        assert_eq!((event.kind.as_str(), event.how), (kinds::STEP_BEGIN, How::Seen));
        assert_eq!(event.data, Some(json!({"run": 2, "model": "sonnet", "billing": "plan", "session": "s1"})));
        assert_eq!(event.course, "c-0123456789ab");
        assert_eq!(event.who, "system-duowave");
        assert_eq!(
            (event.work.as_deref(), event.system.as_deref(), event.folder.as_deref()),
            (Some("17"), Some("duowave"), Some("sayt"))
        );

        assert_eq!(kind(Step::says("Начинаю".into())), Some((kinds::STEP_SAYS.into(), How::Told)));
        assert_eq!(kind(Step::thinks("Думаю".into())), Some((kinds::STEP_THINKS.into(), How::Told)));
        let seen = Step::Says { text: "x".into(), how: Some(How::Seen) };
        assert_eq!(kind(seen), Some((kinds::STEP_SAYS.into(), How::Seen)), "the harness knows better");

        assert_eq!(kind(tool(ToolState::InProgress)), None, "its end is the event");
        let failed = of_step(&place, &tool(ToolState::Failed), 2).unwrap();
        assert_eq!((failed.kind.as_str(), failed.how), (kinds::STEP_TOOL, How::Seen));
        assert_eq!(
            failed.data,
            Some(json!({
                "tool": "execute",
                "title": "Run the tests",
                "command": "npm test",
                "call": "t1",
                "cwd": "/data/works/w1/copy",
                "ok": false,
            }))
        );
        assert_eq!(failed.text.as_deref(), Some("execute npm test"));
        let whole = serde_json::to_string(&failed).unwrap();
        assert!(
            !whole.contains("secret output")
                && !whole.contains("the old line")
                && !whole.contains("the new line")
                && !whole.contains("a.txt"),
            "{whole}"
        );
        let done = of_step(&place, &tool(ToolState::Completed), 2).unwrap();
        assert_eq!(done.data.unwrap()["ok"], json!(true));

        let denied = of_step(&place, &Step::Denied { tool: "Bash".into(), what: "rm -rf /".into() }, 2).unwrap();
        assert_eq!(denied.kind, kinds::STEP_DENIED);
        assert_eq!(denied.data, Some(json!({"tool": "Bash", "why": "rm -rf /"})));
        let retry = Step::Retry { reason: "rate_limit".into(), attempt: Some(2), wait_ms: Some(500) };
        assert_eq!(
            of_step(&place, &retry, 2).unwrap().data,
            Some(json!({"why": "rate_limit", "attempt": 2, "wait_ms": 500}))
        );
        assert_eq!(kind(Step::Limit { until: Some(5) }), Some((kinds::STEP_LIMIT.into(), How::Told)));
        let asks = Step::Asks { tool: "execute".into(), what: "git push".into(), allowed: false };
        let asked = of_step(&place, &asks, 2).unwrap();
        assert_eq!((asked.kind.as_str(), asked.text.as_deref()), (kinds::STEP_ASKS, Some("execute: git push")));
        let chore = Step::Chore {
            chore: Chore::Check,
            command: Some("make check".into()),
            ok: true,
            output: Some("all the output".into()),
        };
        let chore = of_step(&place, &chore, 2).unwrap();
        assert_eq!(chore.data, Some(json!({"chore": "check", "command": "make check", "ok": true})));
        let end = Step::End {
            outcome: "failed".into(),
            text: Some("the agent's last words".into()),
            error: Some("no key".into()),
            usd_micro: Some(120),
            unknown: None,
        };
        let end = of_step(&place, &end, 2).unwrap();
        assert_eq!((end.kind.as_str(), end.text.as_deref()), (kinds::STEP_END, Some("no key")));
        assert_eq!(end.data, Some(json!({"outcome": "failed", "run": 2, "usd_micro": 120})));

        assert_eq!(kind(Step::Plan { entries: Vec::new() }), None);
        assert_eq!(kind(Step::Usage { tokens: None, usd_micro: None, used: None, size: None }), None);
        assert_eq!(kind(Step::Cut), None);
    }

    /// A run's events find the brain's work by its target once it is there, and point at the step's place.
    #[test]
    fn a_runs_events_find_their_work_and_point_at_the_step() {
        let db = Db::memory();
        let events = RunEvents::new("w1", 3, now_ms(), Place { system: DUOWAVE.into(), ..Place::default() });
        events.heard(&db, &Step::says("до работы".into()), Some(0));
        db.with(|c| {
            c.execute(
                "INSERT INTO works (id, kind, executor, target, title, state, origin, device, started_at, updated_at, course)
                 VALUES ('9', 'folder', 'folder', 'w1', 'Контакты', 'working', '{}', 'pc', 1, 1, 'c-00000000000a')",
                [],
            )
        })
        .unwrap();
        events.heard(&db, &Step::says("в работе".into()), Some(1));
        events.heard(&db, &Step::Cut, None);
        let read = course::read(&db, &course::Filter::default()).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!((read[0].event.course.as_str(), read[0].event.work.as_deref()), (course::NONE, None));
        assert_eq!((read[1].event.course.as_str(), read[1].event.work.as_deref()), ("c-00000000000a", Some("9")));
        assert_eq!(read[1].event.reference.as_deref(), Some("steps:w1/3#1"));
    }
}
