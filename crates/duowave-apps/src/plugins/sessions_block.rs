//! The block `sessions` of an agent's card (docs/plans/agent-sessions.md, «The common layer»): what the program calls
//! the moments of the sessions a person begins in it by hand, and how its sessions are listed, opened and gone on with.
//! Plain data, checked here before the card is shown; the common part reads it (works/plugs/sessions/card.rs).

use serde_json::{Map, Value};

use super::manifest::{agent_program, SYSTEM_STATES};

/// The translators this version has (works/plugs/sessions/translate.rs).
pub const TONGUES: [&str; 2] = ["claude-code", "codex"];
/// The moments of a session.
const MOMENTS: [&str; 11] = [
    "opened",
    "prompt",
    "before",
    "after",
    "after_failed",
    "asks",
    "turn_end",
    "turn_failed",
    "interrupted",
    "gone",
    "nothing",
];
const TOOLS: [&str; 6] = ["read", "edit", "execute", "search", "fetch", "think"];
/// What an argument may be as a whole placeholder.
const PLACES: [&str; 4] = ["{session}", "{short}", "{mode}", "{words}"];
/// The most a block may be, as JSON.
const MOST: usize = 16 * 1024;

fn line(value: &Value) -> bool {
    value.as_str().is_some_and(|text| text.chars().count() <= 100 && !text.contains('\n'))
}

fn name(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= 64 && !text.contains('\n')
}

fn list_of(value: &Value, most: usize, fits: impl Fn(&Value) -> bool) -> bool {
    value.as_array().is_some_and(|items| items.len() <= most && items.iter().all(fits))
}

fn map_of(value: &Value, most: usize, fits: impl Fn(&Value) -> bool) -> bool {
    value
        .as_object()
        .is_some_and(|map| map.len() <= most && map.iter().all(|(key, value)| key.chars().count() <= 64 && fits(value)))
}

fn one_of(value: &Value, words: &[&str]) -> bool {
    value.as_str().is_some_and(|word| words.contains(&word))
}

/// A command's arguments: a placeholder is a whole argument, so a value never becomes a part of a flag. One that is
/// JSON (a setting of the program for this run) may have braces of its own.
fn args(value: &Value) -> bool {
    list_of(value, 24, |arg| {
        arg.as_str().is_some_and(|arg| {
            let placed = PLACES.iter().any(|place| arg.contains(place));
            !arg.is_empty() && arg.len() <= 200 && !arg.contains('\n') && (!placed || PLACES.contains(&arg))
        })
    })
}

/// A field of a program's answer, or several tried in turn.
fn paths(value: &Value) -> bool {
    line(value) || list_of(value, 8, line)
}

/// The block as it is when it reads whole; else what is wrong with it.
pub fn sessions_block(value: &Value, problems: &mut Vec<String>) -> Option<Value> {
    let mut wrong: Vec<String> = Vec::new();
    let empty = Map::new();
    let block = value.as_object().unwrap_or(&empty);
    let size = serde_json::to_string(value).map(|text| text.len()).unwrap_or(usize::MAX);
    if block.is_empty() || size > MOST {
        wrong.push("sessions".into());
    }
    let mut check = |field: &str, found: Option<&Value>, needed: bool, fits: &dyn Fn(&Value) -> bool| {
        if found.map_or(needed, |value| !fits(value)) {
            wrong.push(format!("sessions.{field}"));
        }
    };
    check("contract", block.get("contract"), false, &|value| value.as_u64() == Some(1));
    check("program", block.get("program"), false, &|value| value.as_str().is_some_and(agent_program));
    check("tongue", block.get("tongue"), true, &|value| one_of(value, &TONGUES));
    check("names", block.get("names"), false, &|value| map_of(value, 40, |said| list_of(said, 10, line)));
    check("events", block.get("events"), true, &|value| {
        map_of(value, 40, |moment| one_of(moment, &MOMENTS))
            && value.as_object().is_some_and(|map| map.keys().all(|key| name(key)))
    });
    check("ownPrompts", block.get("ownPrompts"), false, &|value| list_of(value, 8, line));
    check("asks", block.get("asks"), false, &|value| map_of(value, 16, |kind| one_of(kind, &["choice", "plan"])));
    check("tools", block.get("tools"), false, &|value| map_of(value, 80, |kind| one_of(kind, &TOOLS)));
    check("errors", block.get("errors"), false, &|value| map_of(value, 2, |words| list_of(words, 16, line)));
    check("tell", block.get("tell"), false, &args);
    check("since", block.get("since"), false, &|value| map_of(value, 16, line));
    for (field, needed, optional) in [
        ("list", &["run", "id"][..], &["each", "title", "place", "state", "line", "at", "short", "kind", "back"][..]),
        ("goOn", &["run"], &[]),
        ("open", &["run"], &["back"]),
    ] {
        let Some(found) = block.get(field) else { continue };
        for key in needed.iter().chain(optional) {
            let whole = *key == "run" || (field == "open" && *key == "back");
            let fits: &dyn Fn(&Value) -> bool = if whole { &args } else { &paths };
            check(&format!("{field}.{key}"), found.get(key), needed.contains(key), fits);
        }
    }
    let states = block.get("list").and_then(|list| list.get("states"));
    check("list.states", states, false, &|value| map_of(value, 40, |state| one_of(state, &SYSTEM_STATES)));
    let go_on = block.get("goOn");
    check("goOn.modes", go_on.and_then(|go| go.get("modes")), false, &|value| map_of(value, 16, line));
    check("goOn.stays", go_on.and_then(|go| go.get("stays")), false, &Value::is_boolean);
    if wrong.is_empty() {
        return Some(value.clone());
    }
    problems.extend(wrong.into_iter().map(|field| crate::tr!(works::session_card_field, field = field)));
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn wrong(block: &Value) -> Vec<String> {
        let mut problems = Vec::new();
        let read = sessions_block(block, &mut problems);
        assert_eq!(read.is_none(), !problems.is_empty());
        problems
    }

    #[test]
    fn a_cards_sessions_are_data_and_a_placeholder_is_a_whole_argument() {
        let block = json!({
            "contract": 1, "program": "codex", "tongue": "codex",
            "events": { "UserPromptSubmit": "prompt", "Stop": "turn_end" },
            "goOn": { "run": ["exec", "resume", "{session}", "{words}"], "stays": true },
            "tell": ["queue", "--thread", "{session}", "--message", "{words}"],
            "open": { "run": ["resume", "{session}"] }
        });
        assert_eq!(wrong(&block), Vec::<String>::new());
        let spoiled = |change: &dyn Fn(&mut Value)| {
            let mut other = block.clone();
            change(&mut other);
            wrong(&other)
        };
        assert!(spoiled(&|block| block["tongue"] = json!("gemini"))[0].contains("sessions.tongue"));
        assert!(spoiled(&|block| block["program"] = json!("bash"))[0].contains("sessions.program"));
        assert!(spoiled(&|block| block["events"]["Stop"] = json!("end"))[0].contains("sessions.events"));
        assert!(spoiled(&|block| block["goOn"]["run"] = json!(["--say={words}"]))[0].contains("sessions.goOn.run"));
        assert!(spoiled(&|block| block["open"] = json!({}))[0].contains("sessions.open.run"));
        assert!(!wrong(&json!([])).is_empty());
    }
}
