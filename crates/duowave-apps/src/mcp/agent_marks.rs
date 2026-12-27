//! `marks_done`: an agent tells what became of the marks a person made on files (docs/plans/file-marks.md, section 5),
//! by their numbers, as it goes. What is kept of it, and what an agent that never calls it is read by, is
//! `talk/marks.rs`.

use serde_json::{json, Map, Value};

use super::home_line::HomeLine;
use crate::core::identity::Principal;
use crate::files::mark::{Place, MARKS_MOST};
use crate::talk::marks::{sets_of, State, Told};

pub const DONE: &str = "marks_done";

pub fn tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({ "name": DONE,
        "description": "What became of the marks a person made on files, by their numbers. Call it as you go, one mark or \
several at once: people see each tick at its mark. Words in the person's language.",
        "inputSchema": { "type": "object", "required": ["task", "marks"], "properties": {
            "task": text("The task: DuoWave's id from the task line (dw-…)."),
            "marks": { "type": "array", "maxItems": MARKS_MOST, "items": {
                "type": "object", "required": ["n", "state"], "properties": {
                    "n": { "type": "integer", "description": "The mark's number." },
                    "state": { "type": "string", "enum": ["done", "asks", "left"], "description":
                        "asks: you need an answer to do it; left: it is not done." },
                    "words": text("What you did, in a few words. Of asks: the question. Of left: why."),
                    "options": { "type": "array", "maxItems": 4, "items": { "type": "string" },
                        "description": "Of asks: short answers to choose from, when there are some." },
                    "at": { "type": "object", "description":
                        "Where the place is in the new version, when it moved: {at, to?} in seconds, as after a cut before it." }
                } } } } } })
}

/// One mark as an agent tells of it. None: no number, or no state there is.
fn told(one: &Value) -> Option<Told> {
    let words = one.get("words").and_then(Value::as_str).map(str::trim).filter(|words| !words.is_empty());
    let state = match one.get("state").and_then(Value::as_str)? {
        "done" => State::Done,
        "asks" => State::Asks,
        "left" => State::Left,
        _ => return None,
    };
    let options = one.get("options").and_then(Value::as_array).into_iter().flatten();
    Some(Told {
        n: one.get("n").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())?,
        // A question with no words asks nothing.
        state: if state == State::Asks && words.is_none() { State::Left } else { state },
        words: words.map(str::to_string),
        at: one.get("at").and_then(Place::read),
        options: options.filter_map(|option| Some(option.as_str()?.to_string())).collect(),
    })
}

impl HomeLine {
    pub(super) fn marks_done(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        let task = args.get("task").and_then(Value::as_str).map(str::trim).filter(|task| !task.is_empty());
        let task = task.ok_or_else(|| crate::tr!(works::field_field_is, field = "task"))?;
        let marks: Vec<Told> = args
            .get("marks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(told)
            .take(MARKS_MOST)
            .collect();
        if marks.is_empty() {
            return Err(crate::tr!(works::field_field_is, field = "marks"));
        }
        let talk = self.talk().ok_or_else(|| crate::tr!(own_agent::duowave_is_not))?;
        let work = talk
            .system_work(&format!("agent-{}/{task}", principal.id))
            .ok_or_else(|| crate::tr!(own_agent::there_is_no_such, task = task))?;
        let unknown = talk.marks_told(&work, &marks);
        let numbers = |numbers: &[u32]| numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        if unknown.len() == marks.len() {
            return Err(format!("this task has no marks {}", numbers(&unknown)));
        }
        let mut said = match unknown.is_empty() {
            true => "noted".to_string(),
            false => format!("noted; this task has no marks {}", numbers(&unknown)),
        };
        // What it has not told of yet, so that none is forgotten.
        let kept = talk.marks().cloned();
        let left: Vec<u32> = kept.map(|marks| marks.waiting(&sets_of(&work))).unwrap_or_default();
        if !left.is_empty() {
            said.push_str(&format!("; still waiting: {}", numbers(&left)));
        }
        Ok(said)
    }
}
