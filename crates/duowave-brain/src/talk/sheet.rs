//! The sheet before an action (docs/plans/landing-chat-tasks.md §5–§7): what an agent is about to do, shown to the
//! person before the yes. `duowave-apps` builds it (`mcp/sheet.rs`) from the agent's part and the hub's facts; it rides
//! on the work's question (`Question.sheet`), and the chat keeps it as a line of its own:
//! `{kind: "sheet", work, ask, sheet, state, dangerous, always, outcome?}`.
//!
//! - **The states:** `waiting`, `yes`, `no`, `expired`. `later` comes with the board's pause.
//! - **The outcome's first word is the hub's** (`Word`): what the person said, or what the step the hub ran returned.
//!   Its tail is the agent's (`task_step`'s `outcome`), after «·».
//! - **Rule 4:** each outcome is the event `work.outcome` of the work's course.

use serde_json::{json, Value};

use super::works::{Question, Work};

/// The chat line's kind.
pub const KIND: &str = "sheet";
/// The tail an agent gives an outcome, at most this many characters.
pub const TAIL_MAX: usize = 80;

/// The state of a sheet's question.
pub mod state {
    pub const WAITING: &str = "waiting";
    pub const YES: &str = "yes";
    pub const NO: &str = "no";
    pub const EXPIRED: &str = "expired";
    /// «Не сейчас» (docs/plans/projects-board.md, §4): the question stays, the work is paused where it can be.
    pub const LATER: &str = "later";
}

/// The first word of a sheet's outcome (§7): set by the hub, never by an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    /// A yes to an agent's own question: the person allowed it; what the agent did next is the tail.
    Allowed,
    /// A yes, and the step the hub itself ran returned.
    Done,
    /// A yes, and the step failed: the error's first line follows.
    Failed,
    /// A no.
    Declined,
    /// The wait ran out.
    None,
    /// A thing that is only opened was opened.
    Opened,
    /// A thing was saved to «Документы».
    Saved,
    /// «Не сейчас»: put off, the question stays (docs/plans/projects-board.md, §4).
    Later,
}

impl Word {
    pub fn as_str(self) -> &'static str {
        match self {
            Word::Allowed => "allowed",
            Word::Done => "done",
            Word::Failed => "failed",
            Word::Declined => "declined",
            Word::None => "none",
            Word::Opened => "opened",
            Word::Saved => "saved",
            Word::Later => "later",
        }
    }

    pub fn parse(word: &str) -> Option<Word> {
        [Word::Allowed, Word::Done, Word::Failed, Word::Declined, Word::None, Word::Opened, Word::Saved, Word::Later]
            .into_iter()
            .find(|known| known.as_str() == word)
    }

    /// The word as the person reads it.
    pub fn text(self) -> String {
        match self {
            Word::Allowed => crate::tr!(works::allowed),
            Word::Done => crate::tr!(works::done_2),
            Word::Failed => crate::tr!(works::did_not_work_2),
            Word::Declined => crate::tr!(works::declined),
            Word::None => crate::tr!(works::no_answer),
            Word::Opened => crate::tr!(works::opened_2),
            Word::Saved => crate::tr!(works::saved_to_documents),
            Word::Later => crate::tr!(works::put_off),
        }
    }

    /// The state a sheet's question is in once its outcome has this word.
    pub fn state(self) -> &'static str {
        match self {
            Word::Declined => state::NO,
            Word::None => state::EXPIRED,
            Word::Later => state::LATER,
            _ => state::YES,
        }
    }
}

/// A file saved to «Документы» under its copy's name: the same words as a card's file says them (panel
/// cards/file-part.tsx, `fileSaved`; the hand check of 11.12, finding 23).
pub fn saved_as(name: &str) -> String {
    crate::tr!(works::saved_to_documents_as, name = name)
}

/// The outcome as the line keeps it: `{word, text, error?}`; the tail comes later.
pub fn outcome(word: Word, error: Option<&str>) -> Value {
    let mut outcome = json!({ "word": word.as_str(), "text": word.text() });
    if let Some(error) = error.and_then(|error| error.lines().map(str::trim).find(|line| !line.is_empty())) {
        outcome["error"] = Value::String(error.chars().take(200).collect());
    }
    outcome
}

/// What a sheet asks about, as a row says it: its head and its sum.
pub fn line_of(sheet: &Value) -> String {
    let head = sheet.get("head").and_then(Value::as_str).unwrap_or_default().trim().trim_end_matches('.');
    match sheet.get("total").and_then(|total| total.get("sum")).and_then(Value::as_str) {
        Some(sum) if !sum.trim().is_empty() => format!("{head}, {}", sum.trim()),
        _ => head.to_string(),
    }
}

/// How a question's yes can be said where it is asked aloud, by the one rule (talk/allow.rs, `said_how`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aloud {
    /// «Да» is enough.
    Yes,
    /// The act has to be named: the words that say how.
    Named(String),
    /// No voice allows it there.
    OnScreen,
}

/// What a sheet's question says aloud: its line, then «Разрешить?», how to say its yes, or «Ответьте на экране.»;
/// «Открыть?» for a thing that is only opened.
pub fn voice_of(sheet: &Value, aloud: Aloud) -> String {
    let ask = match aloud {
        Aloud::OnScreen => crate::tr!(works::answer_on_screen),
        Aloud::Named(how) => how,
        Aloud::Yes if sheet.get("yes").and_then(Value::as_str) == Some("open") => crate::tr!(works::open_it),
        Aloud::Yes => crate::tr!(works::allow_it),
    };
    format!("{}. {ask}", line_of(sheet))
}

/// The chat line of a work's question with a sheet, as it is written when the question is asked. None: no sheet.
pub fn line_card(work: &Work, question: &Question) -> Option<Value> {
    let sheet = question.sheet.as_ref()?;
    let ask = sheet.get("ask").and_then(Value::as_str).unwrap_or_default();
    Some(json!({
        "kind": KIND,
        "work": work.id,
        "ask": ask,
        "sheet": sheet,
        "state": state::WAITING,
        "dangerous": question.dangerous,
        "always": sheet.get("always").and_then(Value::as_bool).unwrap_or(false),
        "q": question.id,
    }))
}

/// The sheet of a thing a work made that is only opened (§8): a file's head, its first lines, where it is saved, and
/// «Открыть» with «Сохранить в Документы». Not a question of the work: its yes is the chat's own (`Chat::opened`).
pub fn file_line(work: &Work, made: &super::works::Made, glance: &super::attach::Glance) -> Value {
    let title = Some(made.title.trim()).filter(|title| !title.is_empty()).unwrap_or(&glance.name);
    let mut file = json!({ "path": made.id, "name": glance.name, "folder": glance.folder });
    if !glance.lines.is_empty() {
        file["lines"] = json!(glance.lines);
    }
    json!({
        "kind": KIND,
        "work": work.id,
        "ask": format!("{FILE_ASK}{}", made.id),
        "sheet": {
            "head": title,
            "icon": "file",
            "yes": "open",
            "facts": [[crate::tr!(works::saved_on_this), glance.folder]],
            "file": file,
        },
        "state": state::WAITING,
        "dangerous": false,
        "always": false,
    })
}

/// The `ask` of a file's sheet: no question of the work stands behind it.
pub const FILE_ASK: &str = "file-";

/// Whether a sheet only opens a thing: it waits past its work's end.
pub fn opens(card: &Value) -> bool {
    card.get("sheet").and_then(|sheet| sheet.get("yes")).and_then(Value::as_str) == Some("open")
}

/// The most of a sheet's command the log keeps, in characters.
const CODE_KEPT: usize = 300;

/// What `work.question` adds to its data from a sheet: what is wanted, the sum, the yes (§ «Events»), and the command
/// it is about, so that the log says what was allowed. Not the peek: an agent's words are not kept twice.
pub fn question_data(sheet: &Value) -> Value {
    let code = sheet.get("code").and_then(Value::as_str).map(|code| crate::course::cut(code.trim(), CODE_KEPT));
    json!({
        "code": code,
        "wants": sheet.get("wants"),
        "sum": sheet.get("total").and_then(|total| total.get("sum")),
        "yes": sheet.get("yes"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_is_said_with_its_sum_and_how_its_yes_can_be_given() {
        let sheet = json!({ "head": "ДиВи хочет оплатить два места", "total": { "label": "Два места", "sum": "24 $" },
            "yes": "allow" });
        assert_eq!(voice_of(&sheet, Aloud::Yes), "ДиВи хочет оплатить два места, 24 $. Разрешить?");
        assert_eq!(voice_of(&sheet, Aloud::OnScreen), "ДиВи хочет оплатить два места, 24 $. Ответьте на экране.");
        let named = Aloud::Named("Скажите «да, оплати».".into());
        assert_eq!(voice_of(&sheet, named), "ДиВи хочет оплатить два места, 24 $. Скажите «да, оплати».");
        let letter = json!({ "head": "ДиВи хочет отправить письмо Анне", "yes": "allow" });
        assert_eq!(voice_of(&letter, Aloud::Yes), "ДиВи хочет отправить письмо Анне. Разрешить?");
        assert_eq!(
            outcome(Word::Failed, Some("\nboom\nmore")),
            json!({ "word": "failed", "text": "Не вышло", "error": "boom" })
        );
        assert_eq!((Word::Declined.state(), Word::None.state(), Word::Done.state()), ("no", "expired", "yes"));
    }
}
