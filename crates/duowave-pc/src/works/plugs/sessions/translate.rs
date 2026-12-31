//! How a program's answers are written (docs/plans/agent-sessions.md, «The common layer»): the small translator beside
//! a program's card. The common part (mod.rs) decides what to answer; the translator says it in the program's words.
//! What most programs share is the trait's default, in Claude Code's form, which others took over; a translator
//! overrides only what differs. It also knows its plugin: the version written now, and the first one whose sessions
//! take words on the way, a stop and a wake.

use serde_json::{json, Value};

use super::plugin::{self, Plugged, PluginTo, PluginView};

/// The answer to a step while a stop is asked.
pub struct Halt {
    pub answer: Value,
    /// The turn ends with this answer; else the program only passes the step over and ends the turn itself.
    pub ends: bool,
}

/// Why a step is not run after a stop: the program's model reads it.
const STOPPED: &str = "The person asked to stop (DuoWave). Do nothing more in this turn.";

pub trait Tongue: Send + Sync {
    /// The plugin's version written now.
    fn plugin(&self) -> &'static str;

    /// The first version of the plugin whose sessions take words on the way, a stop and a wake.
    fn full(&self) -> &'static str;

    /// The answer «yes» to a question; `input` is the step's input with the person's choice in it.
    fn allow(&self, event: &str, input: Option<Value>) -> Value {
        let mut decision = json!({ "behavior": "allow" });
        if let Some(input) = input {
            decision["updatedInput"] = input;
        }
        json!({ "hookSpecificOutput": { "hookEventName": event, "decision": decision } })
    }

    /// The answer «no» with why; `end`: the turn ends with it.
    fn deny(&self, event: &str, why: &str, end: bool) -> Value {
        let mut decision = json!({ "behavior": "deny", "message": why });
        if end {
            decision["interrupt"] = json!(true);
        }
        json!({ "hookSpecificOutput": { "hookEventName": event, "decision": decision } })
    }

    /// Words added beside what happens: the lessons, the person's words on the way.
    fn context(&self, event: &str, text: &str) -> Value {
        json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": text } })
    }

    /// The turn does not end yet: it goes on with these words.
    fn go_on(&self, text: &str) -> Value {
        json!({ "decision": "block", "reason": text })
    }

    /// The next step while a stop is asked.
    fn halt(&self, event: &str) -> Halt {
        Halt {
            answer: json!({ "continue": false, "stopReason": STOPPED, "hookSpecificOutput": {
                "hookEventName": event, "permissionDecision": "deny", "permissionDecisionReason": STOPPED,
            }}),
            ends: true,
        }
    }

    /// A step that just ran while a stop is asked. None: the next one tells it.
    fn halt_after(&self) -> Option<Halt> {
        None
    }

    /// Its questions with options and its plans are answered through a hook.
    fn takes_choice(&self) -> bool {
        true
    }

    /// A hook of its plugin waits in an open session for the person's words, and wakes it with them.
    fn wakes(&self) -> bool {
        true
    }

    /// The plugin's files, and the commands that install and remove it.
    fn write(&self, to: &PluginTo) -> std::io::Result<PluginView>;

    /// The program's commands for `install`, `update` or `remove` that DuoWave may run on the person's press. None: the
    /// person does it, by the commands shown.
    fn commands(&self, _action: &str, _dir: &str) -> Option<Vec<Vec<String>>> {
        None
    }

    /// Whose plugin the program has now; `dir` is this DuoWave's folder of it.
    fn plugged(&self, _dir: &std::path::Path) -> Plugged {
        Plugged::Untold
    }
}

/// Claude Code. What it does with these answers was tried on a sealed copy (docs/plans/agent-sessions.md, «What was
/// proven»): a denied step with `continue: false` ends the turn, and neither `Stop` nor `Interrupt` comes after it.
pub struct ClaudeTongue;

impl Tongue for ClaudeTongue {
    fn plugin(&self) -> &'static str {
        plugin::PLUGIN_VERSION
    }

    fn full(&self) -> &'static str {
        "1.3.0"
    }

    fn write(&self, to: &PluginTo) -> std::io::Result<PluginView> {
        plugin::claude(to)
    }

    fn commands(&self, action: &str, dir: &str) -> Option<Vec<Vec<String>>> {
        plugin::claude_commands(action, dir)
    }

    fn plugged(&self, dir: &std::path::Path) -> Plugged {
        crate::works::home().map_or(Plugged::Untold, |home| plugin::claude_plugged(&home, dir))
    }
}

/// Codex, by its documentation (learn.chatgpt.com/docs, read 26.12.2026), not tried on a live program yet. A denied step
/// does not end its turn, a step that ran may; a rule cannot make it ask; its hooks change no step's input, so a
/// question with options is answered in Codex.
pub struct CodexTongue;

impl Tongue for CodexTongue {
    fn plugin(&self) -> &'static str {
        plugin::CODEX_VERSION
    }

    fn full(&self) -> &'static str {
        "1.0.0"
    }

    fn allow(&self, event: &str, _input: Option<Value>) -> Value {
        json!({ "hookSpecificOutput": { "hookEventName": event, "decision": { "behavior": "allow" } } })
    }

    fn deny(&self, event: &str, why: &str, _end: bool) -> Value {
        json!({ "hookSpecificOutput": { "hookEventName": event, "decision": { "behavior": "deny", "message": why } } })
    }

    fn halt(&self, event: &str) -> Halt {
        Halt {
            answer: json!({ "hookSpecificOutput": {
                "hookEventName": event, "permissionDecision": "deny", "permissionDecisionReason": STOPPED,
            }}),
            ends: false,
        }
    }

    fn halt_after(&self) -> Option<Halt> {
        Some(Halt { answer: json!({ "continue": false, "stopReason": STOPPED }), ends: true })
    }

    fn takes_choice(&self) -> bool {
        false
    }

    fn wakes(&self) -> bool {
        false
    }

    fn write(&self, to: &PluginTo) -> std::io::Result<PluginView> {
        plugin::codex(to)
    }
}

/// The translators there are, as the manifest's check names them too (`plugins::manifest::TONGUES`).
pub fn of(name: &str) -> Option<Box<dyn Tongue>> {
    match name {
        "claude-code" => Some(Box::new(ClaudeTongue)),
        "codex" => Some(Box::new(CodexTongue)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_decision_in_two_tongues() {
        let (claude, codex) = (ClaudeTongue, CodexTongue);
        let input = json!({ "questions": [], "answers": { "?": "SQLite" } });
        let said = claude.allow("PermissionRequest", Some(input.clone()));
        assert_eq!(said["hookSpecificOutput"]["decision"], json!({ "behavior": "allow", "updatedInput": input }));
        let said = codex.allow("PermissionRequest", Some(input));
        assert_eq!(said["hookSpecificOutput"]["decision"], json!({ "behavior": "allow" }), "Codex takes no new input");
        let halt = claude.halt("PreToolUse");
        assert!(halt.ends && halt.answer["continue"] == json!(false));
        let halt = codex.halt("PreToolUse");
        assert!(!halt.ends && halt.answer.get("continue").is_none());
        assert!(codex.halt_after().unwrap().ends && claude.halt_after().is_none());
    }

    #[test]
    fn a_tongue_is_found_by_its_name() {
        assert!(of("claude-code").is_some() && of("codex").is_some() && of("else").is_none());
    }
}
