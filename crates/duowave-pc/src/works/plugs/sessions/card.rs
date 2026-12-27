//! What one program calls the moments of its sessions (docs/plans/agent-sessions.md, «The common layer»): which of its
//! events is which moment, which tool asks a choice or shows a plan, which error is a limit and which a lost sign-in,
//! how its sessions are listed, opened and gone on with. Claude Code's card comes with the app; another program's
//! comes from its card in the store, in the block `sessions`. How the program's answers are written is not here: that
//! is its translator's (translate.rs), named by `tongue`.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::talk::system::SystemState;

/// A moment of a session, whatever its program calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    /// The session opened.
    Opened,
    /// The person's prompt: a turn begins.
    Prompt,
    /// A step is about to run.
    Before,
    /// A step ran.
    After,
    AfterFailed,
    /// The program asks the person: a right, a choice, a plan.
    Asks,
    /// The turn ended by itself.
    TurnEnd,
    /// The turn was cut by an error.
    TurnFailed,
    /// The person stopped it in the program.
    Interrupted,
    /// The session closed.
    Gone,
    /// Known, and means nothing here.
    Nothing,
}

/// What a tool that asks the person asks for, beside a right to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    /// A question with options.
    Choice,
    /// A plan to approve.
    Plan,
}

/// The program's words for the errors that end a turn: a part of its error is enough.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Errors {
    pub limit: Vec<String>,
    pub signin: Vec<String>,
}

/// One field of an answer, or several tried in turn.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Fields {
    One(String),
    Some(Vec<String>),
}

impl Default for Fields {
    fn default() -> Fields {
        Fields::Some(Vec::new())
    }
}

impl Fields {
    /// The first of the fields `value` has as words or a number.
    pub fn text(&self, value: &Value) -> Option<String> {
        let one = |path: &str| match super::super::command::at(value, path)? {
            Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        };
        match self {
            Fields::One(path) => one(path),
            Fields::Some(paths) => paths.iter().find_map(|path| one(path)),
        }
    }
}

/// How the program lists its sessions: a command that prints them as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub run: Vec<String>,
    /// Where the list is in the answer; empty: the answer itself.
    #[serde(default)]
    pub each: String,
    pub id: Fields,
    #[serde(default)]
    pub title: Fields,
    #[serde(default)]
    pub place: Fields,
    #[serde(default)]
    pub state: Fields,
    #[serde(default)]
    pub line: Fields,
    #[serde(default)]
    pub at: Fields,
    /// The short name the program calls a session by where it prints one.
    #[serde(default)]
    pub short: Fields,
    /// Whether a session runs in a terminal or in the program's own service, and the word for the second.
    #[serde(default)]
    pub kind: Fields,
    #[serde(default)]
    pub back: String,
    /// The process of a session open in a terminal: its window is brought forward by it.
    #[serde(default)]
    pub pid: Fields,
    /// The program's states in the contract's; one not named is ready for the next prompt.
    #[serde(default)]
    pub states: BTreeMap<String, SystemState>,
}

/// How the program goes on with a session that is closed, with the person's words.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoOn {
    /// The arguments; `{session}`, `{mode}` and `{words}` stand as whole arguments.
    pub run: Vec<String>,
    /// The mode a session goes on in, by the one it was in: «everything allowed» does not go on by itself. The empty
    /// name: a session whose mode is not known. One not named keeps its own.
    #[serde(default)]
    pub modes: BTreeMap<String, String>,
    /// The command stays for the whole turn, instead of leaving the turn to a service of the program.
    #[serde(default)]
    pub stays: bool,
}

/// How the program opens a session in a terminal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Open {
    pub run: Vec<String>,
    /// The same for a session that runs in the program's own service (`List::back`); `{short}` is its short name.
    #[serde(default)]
    pub back: Vec<String>,
}

/// The card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsCard {
    #[serde(default)]
    pub contract: u32,
    /// The program whose sessions these are, when the card's own program is another one (Codex is run through
    /// `codex-acp`).
    #[serde(default)]
    pub program: Option<String>,
    /// The translator: how the program's answers are written and how its plugin is made.
    pub tongue: String,
    /// The names a person says it by, by language.
    #[serde(default)]
    pub names: BTreeMap<String, Vec<String>>,
    pub events: BTreeMap<String, Moment>,
    /// How a prompt begins that the program writes by itself (a background command ended): it goes on in the work of
    /// the person's last prompt, and begins none.
    #[serde(default)]
    pub own_prompts: Vec<String>,
    #[serde(default)]
    pub asks: BTreeMap<String, Asking>,
    /// The program's tools in the steps' words (works/harness, `ToolKind`).
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
    #[serde(default)]
    pub errors: Errors,
    #[serde(default)]
    pub list: Option<List>,
    #[serde(default)]
    pub go_on: Option<GoOn>,
    /// The command that gives words to an open session whose turn is over, where no hook can wake it: its arguments,
    /// with `{session}` and `{words}` as whole ones.
    #[serde(default)]
    pub tell: Vec<String>,
    #[serde(default)]
    pub open: Option<Open>,
    /// The events only a later version of the program knows, each with that version: its plugin names them no earlier.
    #[serde(default)]
    pub since: BTreeMap<String, String>,
}

/// Why a turn was cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    Limit,
    Signin,
    Other,
}

impl SessionsCard {
    /// Claude Code's card, which comes with the app.
    pub fn claude_code() -> SessionsCard {
        serde_json::from_str(include_str!("claude-code.json")).expect("the bundled card reads")
    }

    /// A store card's block `sessions`, already checked by the manifest (`plugins::manifest::sessions_block`).
    pub fn of(block: &Value) -> Option<SessionsCard> {
        serde_json::from_value(block.clone())
            .inspect_err(|error| tracing::warn!(target: "works", "a card's block «sessions» did not read: {error}"))
            .ok()
    }

    pub fn moment(&self, event: &str) -> Option<Moment> {
        self.events.get(event).copied()
    }

    /// The program's own name of a moment: the one its answers name.
    pub fn event_of(&self, moment: Moment) -> Option<&str> {
        self.events.iter().find(|(_, of)| **of == moment).map(|(name, _)| name.as_str())
    }

    /// A tool in the steps' words.
    pub fn tool(&self, name: &str) -> &'static str {
        const KINDS: [&str; 6] = ["read", "edit", "execute", "search", "fetch", "think"];
        let said = self.tools.get(name).map(String::as_str).unwrap_or_default();
        KINDS.into_iter().find(|kind| *kind == said).unwrap_or("other")
    }

    pub fn cut(&self, why: &str) -> Cut {
        let has = |words: &[String]| words.iter().any(|word| !word.is_empty() && why.contains(word.as_str()));
        if has(&self.errors.limit) {
            Cut::Limit
        } else if has(&self.errors.signin) {
            Cut::Signin
        } else {
            Cut::Other
        }
    }

    /// The mode a session goes on in.
    pub fn mode(&self, was: Option<&str>) -> String {
        let was = was.unwrap_or_default();
        let told = self.go_on.as_ref().and_then(|go_on| go_on.modes.get(was)).cloned();
        told.unwrap_or_else(|| if was.is_empty() { "default".into() } else { was.to_string() })
    }

    /// A prompt the program wrote by itself.
    pub fn wrote_itself(&self, prompt: &str) -> bool {
        let prompt = prompt.trim_start();
        self.own_prompts.iter().any(|start| !start.is_empty() && prompt.starts_with(start.as_str()))
    }

    /// Every name it is said by, its title first.
    pub fn all_names(&self, title: &str) -> Vec<String> {
        let mut names = vec![title.to_string()];
        for name in self.names.values().flatten() {
            if !names.iter().any(|known| known.to_lowercase() == name.to_lowercase()) {
                names.push(name.clone());
            }
        }
        names
    }
}

/// The arguments with their places filled in: a place is a whole argument, so a value never becomes a flag's part.
pub fn filled(run: &[String], places: &[(&str, &str)]) -> Vec<String> {
    run.iter()
        .map(|arg| {
            places.iter().find(|(name, _)| arg == name).map_or_else(|| arg.clone(), |(_, value)| value.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_codes_card_reads_and_names_its_moments() {
        let card = SessionsCard::claude_code();
        assert_eq!(card.moment("PreToolUse"), Some(Moment::Before));
        assert_eq!(card.moment("Interrupt"), Some(Moment::Interrupted));
        assert_eq!(card.moment("SomethingNew"), None);
        assert_eq!(card.event_of(Moment::TurnEnd), Some("Stop"));
        assert_eq!(card.asks.get("AskUserQuestion"), Some(&Asking::Choice));
        assert_eq!((card.tool("Bash"), card.tool("mcp__x__y")), ("execute", "other"));
        assert_eq!(card.cut("rate_limit"), Cut::Limit);
        assert_eq!(card.cut("authentication_failed"), Cut::Signin);
        assert_eq!(card.cut("server_error"), Cut::Other);
        assert_eq!(card.all_names("Claude Code"), vec!["Claude Code", "клод код", "клод"]);
    }

    /// «Everything allowed» does not go on by itself; another mode does; one not known goes on as the usual one.
    #[test]
    fn a_session_goes_on_in_its_mode_but_never_with_everything_allowed() {
        let card = SessionsCard::claude_code();
        assert_eq!(card.mode(Some("bypassPermissions")), "default");
        assert_eq!(card.mode(Some("acceptEdits")), "acceptEdits");
        assert_eq!(card.mode(None), "default");
        let run = filled(
            &card.go_on.as_ref().unwrap().run,
            &[("{session}", "s-1"), ("{mode}", "plan"), ("{words}", "The person said: --bg {session}")],
        );
        assert_eq!(run[..3], ["--resume", "s-1", "--bg"]);
        assert_eq!(run.last().unwrap(), "The person said: --bg {session}", "the words are one argument, as they are");
    }
}
