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
//! - **The wait** is the asker's own: the question stands as long as whoever asked it waits (`system::Question::wait_ms`,
//!   `ask_on`), so no screen drops it before (the hand check of 23.12: a command's question was gone after two minutes,
//!   and the agent waited five).
//! - **Silence:** a permission gate whose wait runs out pauses its work the same way, the sheet still waiting and the
//!   reminders on (`hold_unanswered`). Such a hold does not age as a person's pause does (`pause.rs`): it waits for the
//!   person.
//! - **The answer to a kept gate** (`answer_kept`): the work goes on in its session with the answer in words. A yes lets
//!   the agent's next try of the very same step through once, with no new question (`let_through`): it is the work's,
//!   whichever of its runs tries again, as a hold cuts the run and the work goes on in a new one.
//! - **The hub's own stop** is no answer either: a work it cut while it waited for a yes is held over its question at
//!   the next start, as if the wait had run out (`pause.rs`, `hold_cut`).
//! - **«Продолжить» is no answer** (`pause.rs`, `resume_work_saying`): a work that keeps a gate asks it again. Other
//!   words for the work go round the gate (`drop_gate`): it goes on with them, and asks anew when it comes to the step.

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::asked::Kind;
use super::plans::{EntryState, Plan};
use super::system::Reply;
use super::works::{Outcome, Question, Work};
use super::TalkLayer;
use crate::utils::time::now_ms;

pub const COMMAND: &str = "command";
pub const SEND: &str = "send";
pub const PAY: &str = "pay";
pub const PUBLISH: &str = "publish";
pub const PLAN: &str = "plan";
pub const LIMIT: &str = "limit";
pub const OTHER: &str = "other";

/// «Free» as an agent writes it in place of a sum, in the home's languages.
const FREE: &[&str] = &[
    "бесплатно",
    "безкоштовно",
    "free",
    "free of charge",
    "kostenlos",
    "gratis",
    "gratuit",
    "gratuito",
    "grátis",
    "ücretsiz",
    "miễn phí",
    "libre",
    "मुफ़्त",
    "मुफ्त",
    "निःशुल्क",
    "বিনামূল্যে",
    "ফ্রি",
    "مفت",
];

/// Whether a sheet's sum says that nothing is paid: a zero, or the word itself (finding 26 of the hand checks of 26.12:
/// «Бесплатно» in the sum made a test notification a payment, and «Разрешаю» by voice was refused). Any other sum
/// with no number in it stays a payment: the more careful of the two.
pub fn free(sum: &str) -> bool {
    let sum = sum.trim().trim_end_matches(['.', '!']).to_lowercase();
    let mut digits = sum.chars().filter(|sign| sign.is_numeric()).peekable();
    match digits.peek() {
        Some(_) => digits.all(|digit| digit == '0'),
        None => FREE.contains(&sum.as_str()),
    }
}

/// The kind of a work system's question from its sheet (§4): a sum is a payment, unless it is none (`free`); a command (`code`, the icon
/// `command`) is a command; a sheet of any other step sends something out. A question with no sheet that expects a
/// choice or words is the agent's own; a bare permission is a command.
pub fn of_sheet(sheet: Option<&Value>, own_words: bool) -> &'static str {
    let Some(sheet) = sheet else {
        return if own_words { OTHER } else { COMMAND };
    };
    let icon = sheet.get("icon").and_then(Value::as_str);
    let sum = |total: &Value| total.get("sum").and_then(Value::as_str).is_some_and(free);
    if sheet.get("total").is_some_and(|total| !total.is_null() && !sum(total))
        || matches!(icon, Some("cart" | "ticket"))
    {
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

/// The exact words of a step as a question's record keeps them: two steps are the same when these are.
pub fn digest(step: &str) -> String {
    Sha256::digest(step.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A yes given to a kept gate: the step it lets through, the reply as the person gave it, and the sheet's question,
/// whose line takes the outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Let {
    step: String,
    pub reply: Reply,
    pub ask: Option<String>,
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
        let ask = ask_of(question).map(str::to_string);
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
        Some(if paused { crate::tr!(works::put_off_work) } else { crate::tr!(works::put_off_question) })
    }

    /// A gate whose wait ran out with no answer (§4): on a work that can pause, the question is kept, the sheet still
    /// waits, the reminders go on, and the work pauses. True — kept; false — today's «Ответа не было». The line of a
    /// work system asks it, by its id and its task.
    pub fn hold_unanswered(&self, system: &str, task: &str) -> bool {
        let target = format!("{system}/{task}");
        let Some(work) = self.works.going_on(super::systems::SYSTEM_EXECUTOR, &target) else { return false };
        if !asks_to_let(&work) || !self.can_pause(&work) {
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

    /// A sheet's question ended with no answer: its asker waits no more and went on without the person. The work asks
    /// it no longer. False — the work keeps the question past its wait, or the hub stops and takes the asker with it:
    /// it did not end.
    pub(super) fn unanswered(&self, id: &str, ask: &str) -> bool {
        if self.closing() {
            return false;
        }
        let asked = self.works.get(id).and_then(|work| work.question);
        let Some(question) = asked.filter(|question| ask_of(question) == Some(ask)) else { return true };
        if question.kept() {
            return false;
        }
        if let Some(changed) = self.works.update(id, |work| work.question = None) {
            self.told(&changed, "silent");
        }
        true
    }

    /// Whether a work asks to let a step through and keeps the question past its wait: its answer is `answer_kept`'s.
    pub fn keeps_a_gate(work: &Work) -> bool {
        work.state.paused()
            && work.question.as_ref().is_some_and(|question| {
                question.kept() && question.gate.is_some() && question.kind == Some(Kind::Permission)
            })
    }

    /// The work's question ends with no answer: the person gave the work other words than an answer to its kept gate,
    /// or the run that asked is gone.
    pub(super) fn drop_gate(&self, work: &Work) {
        self.works.update(&work.id, |work| work.question = None);
        if let (Some(chat), Some(ask)) = (self.chat(), work.question.as_ref().and_then(ask_of)) {
            chat.sheet_ended(&work.id, ask, super::sheet::Word::None, None);
        }
    }

    /// The person's yes to this very step of a system's task, given after its wait: taken once. None — the person is
    /// asked. `step`: its exact words, as the question named them.
    pub fn let_through(&self, system: &str, task: &str, step: &str) -> Option<Let> {
        let work = self.works.going_on(super::systems::SYSTEM_EXECUTOR, &format!("{system}/{task}"))?;
        let mut let_through = self.let_through.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let_through
            .get(&work.id)
            .is_some_and(|given| given.step == digest(step))
            .then(|| let_through.remove(&work.id))?
    }

    /// The answer to a gate kept on a paused work (by «Не сейчас» or by silence): the work goes on in its session with
    /// the answer in words, and a yes lets its next try of that step through. The words said; None — the work keeps no
    /// such question.
    pub fn answer_kept(&self, id: &str, reply: &Reply, who: &str) -> Option<String> {
        let work = self.works.get(id).filter(Self::keeps_a_gate)?;
        let question = work.question.clone()?;
        let yes = question.lets(reply);
        let lang = self.lang_of_work(&work);
        let words = &super::pack::of(lang).work;
        let executor = self.executor(&work.executor)?;
        // An executor whose run still stands takes the answer as it is; one whose run was cut has nobody to give it to.
        let _ = executor.answer_question(&work, yes);
        let ask = ask_of(&question);
        {
            let mut let_through = self.let_through.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let_through.retain(|id, _| self.works.get(id).is_some_and(|work| !work.ended()));
            // Before the work goes on: its first step may be this one.
            if let (true, Some(step)) = (yes, question.step.clone()) {
                let_through.insert(id.to_string(), Let { step, reply: reply.clone(), ask: ask.map(str::to_string) });
            }
        }
        self.ended_answered(id, if yes { Outcome::Answered } else { Outcome::Declined }, Some(reply.clone()));
        let said = if yes { "yes, do it now" } else { "no, do not do it" };
        let text = format!(
            "{} (The person answered your earlier question «{}»: {said}.)",
            words.folder.resume_prompt,
            spoken_cut(step_of(&question))
        );
        self.works.update(id, |work| work.question = None)?;
        let resumed = self.resume_work_saying(id, who, Some(&text));
        let changed = self.works.get(id)?;
        self.told(&changed, "answered");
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

/// Whether a work waits for the person's yes to a step of its system: a question whose wait may run out.
pub(super) fn asks_to_let(work: &Work) -> bool {
    work.question
        .as_ref()
        .is_some_and(|question| question.waits() && question.gate.is_some() && question.kind == Some(Kind::Permission))
}

/// Whether «Не сейчас» to a work's question pauses the work: a system's permission, whose wait runs out.
fn question_kind_pauses(work: &Work) -> bool {
    work.question.as_ref().and_then(|question| question.kind) == Some(Kind::Permission)
}

/// The id of the asking a question's sheet stands for.
pub(super) fn ask_of(question: &Question) -> Option<&str> {
    question.sheet.as_ref()?.get("ask")?.as_str()
}

/// What a gate asked for, as its agent knows it: the command, else the sheet's head, else the question's words.
fn step_of(question: &Question) -> &str {
    let of_sheet = |key: &str| question.sheet.as_ref().and_then(|sheet| sheet.get(key)).and_then(Value::as_str);
    of_sheet("code").or_else(|| of_sheet("head")).unwrap_or(&question.text)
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
            entries: states.iter().enumerate().map(|(n, state)| PlanEntry::new(format!("шаг {n}"), *state)).collect(),
            sub: None,
            from: PlanFrom::Tool,
            done: states.iter().filter(|state| **state == EntryState::Done).count(),
            total: states.len(),
            at: 0,
            last: 0,
            taking: false,
            closed: false,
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
        for sum in ["Бесплатно", "free.", "0 ₽", "0,00 $", "Gratis"] {
            assert_eq!(of_sheet(Some(&json!({ "total": { "sum": sum } })), false), SEND, "{sum}: nothing is paid");
        }
        for sum in ["две тысячи", "0,50 $", "10 ₽", "бесплатно, потом 300 ₽", "по тарифу"]
        {
            assert_eq!(of_sheet(Some(&json!({ "total": { "sum": sum } })), false), PAY, "{sum}");
        }
        let ticket = json!({ "icon": "ticket", "total": { "sum": "Бесплатно" } });
        assert_eq!(of_sheet(Some(&ticket), false), PAY, "a ticket is bought");
        assert_eq!(of_sheet(Some(&json!({ "icon": "cart" })), false), PAY);
        assert_eq!(of_sheet(Some(&json!({ "code": "rm -rf build" })), false), COMMAND);
        assert_eq!(of_sheet(Some(&json!({ "icon": "letter" })), false), SEND);
        assert_eq!(of_sheet(Some(&json!({ "icon": "letter" })), true), OTHER);
        assert_eq!(of_sheet(None, false), COMMAND);
        assert_eq!(of_sheet(None, true), OTHER);
    }
}
