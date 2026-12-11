//! The gates of a work's plan (docs/plans/projects-board.md, §4): a question of a work that holds one entry of its
//! plan, and the answer «Не сейчас» (`later`).
//!
//! - **The kinds:** `command`, `send`, `pay`, `publish`, `plan`, `limit`, `other`. The hub sets the kind and the entry
//!   when the question is stored, from what it knows: the sheet's sum is a payment, a command's sheet is a command, a
//!   limit is a limit, «С планом» holds the whole plan.
//! - **The entry:** the working one, else the first pending; none for `plan` (every entry waits); the hub's own last
//!   entry for `publish`; the one an agent named (`entry` of its sheet) for `other`.
//! - **«Не сейчас»:** the question stays, its reminders stop, its sheet's line says «Отложено», and a system's
//!   permission pauses its work where the executor can (§6). A plan's or a limit's question waits for the person
//!   anyway: its work goes on waiting.
//! - **Silence:** a permission gate whose wait runs out pauses its work the same way, the sheet still waiting and the
//!   reminders on (`hold_unanswered`).
//! - **The answer to a kept gate** goes to the system (an approval lets the agent's next try through) and the work goes
//!   on in its session with the answer in words (`answer_kept`).

use serde_json::Value;

use super::asked::Kind;
use super::plans::{EntryState, Plan};
use super::works::{Question, Work};
use super::TalkLayer;
use crate::utils::time::now_ms;

pub const COMMAND: &str = "command";
pub const SEND: &str = "send";
pub const PAY: &str = "pay";
pub const PUBLISH: &str = "publish";
pub const PLAN: &str = "plan";
pub const LIMIT: &str = "limit";
pub const OTHER: &str = "other";

/// The kind of a work system's question from its sheet (§4): a sum is a payment; a command (`code`, the icon
/// `command`) is a command; a sheet of any other step sends something out. A question with no sheet that expects a
/// choice or words is the agent's own; a bare permission is a command.
pub fn of_sheet(sheet: Option<&Value>, own_words: bool) -> &'static str {
    let Some(sheet) = sheet else {
        return if own_words { OTHER } else { COMMAND };
    };
    let icon = sheet.get("icon").and_then(Value::as_str);
    if sheet.get("total").is_some_and(|total| !total.is_null()) || matches!(icon, Some("cart" | "ticket")) {
        return PAY;
    }
    if sheet.get("code").is_some_and(|code| !code.is_null()) || icon == Some("command") {
        return COMMAND;
    }
    if own_words {
        return OTHER;
    }
    SEND
}

/// The entry a gate holds (§4). `named` — the one an agent named, for its own question.
pub fn entry_of(plan: Option<&Plan>, gate: &str, named: Option<usize>) -> Option<usize> {
    let plan = plan?;
    let entries = &plan.entries;
    match gate {
        PLAN => None,
        PUBLISH => entries.iter().rposition(|entry| entry.hub).or_else(|| entries.len().checked_sub(1)),
        _ => named
            .filter(|at| *at < entries.len())
            .or_else(|| entries.iter().position(|entry| entry.state == EntryState::Working))
            .or_else(|| entries.iter().position(|entry| entry.state == EntryState::Pending)),
    }
}

/// Marks a question as a gate of the work's plan: its kind and the entry it holds.
pub fn hold(question: &mut Question, plan: Option<&Plan>, gate: &str, named: Option<usize>) {
    question.gate = Some(gate.to_string());
    question.entry = entry_of(plan, gate, named);
}

/// The entry an agent named in its sheet (`entry`), counted from one as people count, or from zero.
pub fn named_entry(sheet: Option<&Value>) -> Option<usize> {
    sheet?.get("entry")?.as_u64().map(|at| at as usize)
}

impl TalkLayer {
    /// «Не сейчас» to a gate (§4): the question stays and is not asked again, its sheet's line says «Отложено», and the
    /// work pauses where it can (§6). None — the work asks nothing, or its question is no gate.
    pub fn put_off(&self, id: &str, who: &str) -> Option<String> {
        let work = self.works.get(id)?;
        let question = work.question.as_ref().filter(|question| question.gate.is_some() && question.waits())?;
        let ask =
            question.sheet.as_ref().and_then(|sheet| sheet.get("ask")).and_then(Value::as_str).map(str::to_string);
        let now = now_ms();
        let changed = self.works.update(id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.later_at = Some(now);
                question.reminded = true;
            }
        })?;
        self.told(&changed, "later");
        if let (Some(chat), Some(ask)) = (self.chat(), ask.as_deref()) {
            chat.sheet_ended(id, ask, super::sheet::Word::Later, None);
        }
        // Only a question with a wait pauses its work: a plan's or a limit's waits for the person anyway.
        let paused =
            question_kind_pauses(&changed) && self.can_pause(&changed) && self.pause_work(id, who, false).is_ok();
        Some(if paused {
            crate::tr!("Отложено. Работа на паузе, вопрос ждёт вас.")
        } else {
            crate::tr!("Отложено. Вопрос ждёт вас.")
        })
    }

    /// A gate whose wait ran out with no answer (§4): on a work that can pause, the question is kept, the sheet still
    /// waits, the reminders go on, and the work pauses. True — kept; false — today's «Ответа не было». The line of a
    /// work system asks it, by its id and its task.
    pub fn hold_unanswered(&self, system: &str, task: &str) -> bool {
        let target = format!("{system}/{task}");
        let Some(work) = self.works.going_on(super::systems::SYSTEM_EXECUTOR, &target) else { return false };
        let holds = work.question.as_ref().is_some_and(|question| {
            question.waits() && question.gate.is_some() && question.kind == Some(Kind::Permission)
        });
        if !holds || !self.can_pause(&work) {
            return false;
        }
        let now = now_ms();
        self.works.update(&work.id, |work| {
            if let Some(question) = work.question.as_mut() {
                question.held_at = Some(now);
            }
        });
        if self.pause_work(&work.id, crate::course::DUOWAVE, false).is_err() {
            self.works.update(&work.id, |work| {
                if let Some(question) = work.question.as_mut() {
                    question.held_at = None;
                }
            });
            return false;
        }
        true
    }

    /// The answer to a gate kept on a paused work (by «Не сейчас» or by silence): the system takes it (an approval
    /// given now lets the agent's next try through), and the work goes on in its session with the answer in words.
    /// The words said; None — the work keeps no such question.
    pub fn answer_kept(&self, id: &str, yes: bool, who: &str) -> Option<String> {
        let work = self.works.get(id).filter(|work| work.state.paused())?;
        let question = work
            .question
            .clone()
            .filter(|question| question.kept() && question.gate.is_some() && question.kind == Some(Kind::Permission))?;
        let lang = self.lang_of_work(&work);
        let words = &super::pack::of(lang).work;
        let executor = self.executor(&work.executor)?;
        // The line waits no more: a yes is kept for the agent's next try; a no needs nothing.
        let _ = executor.answer_question(&work, yes, false);
        let said = if yes { "yes, do it now" } else { "no, do not do it" };
        let text = format!(
            "{} (The person answered your earlier question «{}»: {said}.)",
            words.folder.resume_prompt,
            spoken_cut(&question.text)
        );
        self.works.update(id, |work| work.question = None)?;
        let resumed = self.resume_work_saying(id, who, Some(&text));
        let changed = self.works.get(id)?;
        self.told(&changed, "answered");
        let ask = question.sheet.as_ref().and_then(|sheet| sheet.get("ask")).and_then(Value::as_str);
        if let (Some(chat), Some(ask)) = (self.chat(), ask) {
            let word = if yes { super::sheet::Word::Allowed } else { super::sheet::Word::Declined };
            chat.sheet_ended(id, ask, word, None);
        }
        Some(match resumed {
            Ok(_) => (if yes { words.system.allowed } else { words.system.denied }).to_string(),
            Err(why) => why,
        })
    }
}

/// Whether «Не сейчас» to a work's question pauses the work: a system's permission, whose wait runs out.
fn question_kind_pauses(work: &Work) -> bool {
    work.question.as_ref().and_then(|question| question.kind) == Some(Kind::Permission)
}

/// A question's words as the agent is reminded of them: one line, at most 200 characters.
fn spoken_cut(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(200) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::plans::{PlanEntry, PlanFrom};
    use serde_json::json;

    fn plan(states: &[EntryState]) -> Plan {
        Plan {
            entries: states
                .iter()
                .enumerate()
                .map(|(n, state)| PlanEntry { text: format!("шаг {n}"), state: *state, hub: false })
                .collect(),
            sub: None,
            from: PlanFrom::Tool,
            done: states.iter().filter(|state| **state == EntryState::Done).count(),
            total: states.len(),
            at: 0,
        }
    }

    #[test]
    fn a_gate_holds_the_working_entry_else_the_first_pending() {
        let working = plan(&[EntryState::Done, EntryState::Working, EntryState::Pending]);
        assert_eq!(entry_of(Some(&working), PAY, None), Some(1));
        let pending = plan(&[EntryState::Done, EntryState::Pending, EntryState::Pending]);
        assert_eq!(entry_of(Some(&pending), SEND, None), Some(1));
        assert_eq!(entry_of(Some(&pending), PLAN, None), None);
        assert_eq!(entry_of(Some(&pending), OTHER, Some(2)), Some(2));
        assert_eq!(entry_of(Some(&pending), OTHER, Some(9)), Some(1));
        assert_eq!(entry_of(None, PAY, None), None);
        let mut publish = plan(&[EntryState::Done, EntryState::Pending]);
        publish.entries[1].hub = true;
        assert_eq!(entry_of(Some(&publish), PUBLISH, None), Some(1));
    }

    #[test]
    fn the_sheet_says_what_kind_of_gate_it_is() {
        assert_eq!(of_sheet(Some(&json!({ "total": { "sum": "412 €" } })), false), PAY);
        assert_eq!(of_sheet(Some(&json!({ "icon": "cart" })), false), PAY);
        assert_eq!(of_sheet(Some(&json!({ "code": "rm -rf build" })), false), COMMAND);
        assert_eq!(of_sheet(Some(&json!({ "icon": "letter" })), false), SEND);
        assert_eq!(of_sheet(Some(&json!({ "icon": "letter" })), true), OTHER);
        assert_eq!(of_sheet(None, false), COMMAND);
        assert_eq!(of_sheet(None, true), OTHER);
    }
}
