//! The rule line of a project or a task (docs/plans/projects-board.md, §5): one switch at the foot of the card, which
//! the three doors that ask today read through `rules_for`.
//!
//! - **The rules:** `ask.send` (asking before sending and paying, one line because the box knows them as one right),
//!   `ask.publish` (asking before code is sent: a work folder's), `aloud` (a project's `every` timer said aloud).
//! - **The store:** JSON `{rule: bool}` on the project (`talk_threads.rules`) and on a task's work (`works.rules`).
//!   Nothing stored: the home's own rights decide, as today.
//! - **Switching a question off** is an admin's tap (decision 4): the route checks it; it is written to `audit_log`
//!   with the project or the work, and to the event log (`project.change`, `work.rule`).

use serde_json::{json, Value};

use super::layer::TalkLayer;
use super::works::Work;
use crate::core::identity::Principal;
use crate::storage::Db;

/// Ask before sending and paying.
pub const ASK_SEND: &str = "ask.send";
/// Ask before code is sent (a work folder's branch).
pub const ASK_PUBLISH: &str = "ask.publish";
/// A project's `every` timer said aloud.
pub const ALOUD: &str = "aloud";

/// The rules a line may switch.
pub fn known(rule: &str) -> bool {
    matches!(rule, ASK_SEND | ASK_PUBLISH | ALOUD)
}

/// A rule that asks a person: switched off, nothing is asked.
pub fn asks(rule: &str) -> bool {
    rule.starts_with("ask.")
}

/// One rule as stored: on, off, or none (the home decides).
pub fn stored(rules: Option<&Value>, rule: &str) -> Option<bool> {
    rules?.get(rule)?.as_bool()
}

/// What decides a work's asking: the project's rules for a project's work, the work's own for a task.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkRules {
    /// `ask.send`: Some(true) — asked in this project, whatever the home's «Всегда можно»; Some(false) — not asked;
    /// None — the home's rights.
    pub ask_send: Option<bool>,
    pub ask_publish: Option<bool>,
    pub aloud: Option<bool>,
}

impl TalkLayer {
    /// The project a work is in: the project thread of its chat. None — a task, outside any project.
    pub fn project_of(&self, work: &Work) -> Option<super::threads::Thread> {
        self.project(work.origin.thread.as_deref()?)
    }

    /// A thread that is a project. None — the general chat, or one that is gone.
    pub(super) fn project(&self, thread: &str) -> Option<super::threads::Thread> {
        self.chat()
            .and_then(|chat| super::threads::thread(chat.db(), thread).ok().flatten())
            .filter(|thread| thread.kind == super::threads::ThreadKind::Project)
    }

    /// The rules of the hub's going work a system's task is (§5), and whether it is a project's. None — the hub has no
    /// such work going.
    pub fn rules_of_system_task(&self, system: &str, task: &str) -> Option<(WorkRules, bool)> {
        let work = self.works.going_on(super::systems::SYSTEM_EXECUTOR, &format!("{system}/{task}"))?;
        Some((self.rules_for(&work), self.project_of(&work).is_some()))
    }

    /// The rules of a work (§5): its project's, else its own.
    pub fn rules_for(&self, work: &Work) -> WorkRules {
        let project = self.project_of(work);
        let rules = match &project {
            Some(thread) => thread.rules.clone(),
            None => work.rules.clone(),
        };
        WorkRules {
            ask_send: stored(rules.as_ref(), ASK_SEND),
            ask_publish: stored(rules.as_ref(), ASK_PUBLISH),
            aloud: stored(rules.as_ref(), ALOUD),
        }
    }

    /// The rules of a task's line, stored on its work.
    pub fn set_work_rules(&self, work: &str, rules: Value) -> Option<Work> {
        let changed = self.works.update(work, |work| work.rules = Some(rules.clone()))?;
        self.told(&changed, "rules");
        Some(changed)
    }
}

/// A rule switched, in `audit_log` (`project.rule`) and in the event log.
pub fn audit(db: &Db, principal: &Principal, thread: Option<&str>, work: Option<&str>, rule: &str, on: bool) {
    let details = json!({ "thread": thread, "work": work, "rule": rule, "on": on }).to_string();
    let kind = format!("{:?}", principal.kind).to_lowercase();
    let written = db.with(|c| {
        c.execute(
            "INSERT INTO audit_log (at, action, actor_kind, actor_id, actor_name, details) VALUES (?1, 'project.rule', ?2, ?3, ?4, ?5)",
            rusqlite::params![crate::utils::time::now_iso(), kind, principal.id, principal.name, details],
        )
    });
    if let Err(error) = written {
        tracing::warn!(target: "talk", "a rule's switch is not in the audit log: {error}");
    }
    if let Some(work) = work {
        use crate::course::{self, kinds, Event, How};
        let event = Event::new(
            course::new_course(),
            kinds::WORK_RULE,
            course::person(&super::chat::owner_of(principal)),
            How::Said,
        )
        .work(work.to_string())
        .data(json!({ "rule": rule, "on": on }));
        db.course().write(event);
    }
}
