//! The policy after the ladder (docs/plans/always-on.md, section 6): what is done with a pick.
//!
//! - **What the person's or the home's own words name acts:** the address, the home's words, a plain command.
//! - **A model's pick, by risk:** a cheap one that is undone easily (an answer now, a hand) acts from 0.75. A noticeable
//!   one (a background work, a wake of a Турбо, a spend) acts alone only in the full mode, from 0.85. In the careful
//!   mode (the default, D7) it is the question «Агент может заняться этим в фоне и написать, когда закончит. Поручить?», however sure. Writing to what others
//!   share, money and sending outward never act alone.
//! - **The full mode** is per kind of pick, by the owner's switch on the developer page (stage 10).
//! - **What the Workshop makes** (`act_shape`, docs/plans/widgets-apps.md, stage 3): a widget acts when the words or
//!   the fast path name it, or a model is sure from 0.75; a desk, an app, a service act alone only by the home's words,
//!   or in the full mode of their own key (`shape.desk`…) from 0.85; else the person is asked. Decided after Thinking's
//!   first word (late), nothing begins: a widget is a hint, the others a question.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::cards::{CardKind, Risk};
use super::ladder::{Found, Step};
use crate::core::settings::{as_one_of, SettingDefinition, SettingScope};

/// How sure a model must be for a cheap pick to act, and for a noticeable one in the full mode.
pub const CHEAP: f32 = 0.75;
pub const NOTICEABLE: f32 = 0.85;

/// The mode of a kind of pick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// A noticeable pick is a question.
    #[default]
    Careful,
    /// A noticeable pick sure enough acts alone.
    Full,
}

/// The kinds of pick the full mode is for. Ours (the hands, Thinking) are cheap and act anyway.
pub const FULL_KINDS: [CardKind; 4] = [CardKind::Agent, CardKind::System, CardKind::App, CardKind::Workshop];

/// The keys of the full mode for what the Workshop makes: a desk, an app, a service. A widget acts anyway; an agent
/// goes by the agents' key.
pub const SHAPE_KEYS: [&str; 3] = ["shape.desk", "shape.app", "shape.service"];

/// A kind of pick with its mode, as the developer page shows it: a card's kind (`agent`) or a shape's key
/// (`shape.desk`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KindMode {
    pub kind: String,
    pub mode: Mode,
}

/// The mode per kind of pick (`agent`, `system`…). A kind not here is careful.
pub const DISPATCH_MODE: SettingDefinition<BTreeMap<String, Mode>> = SettingDefinition {
    key: "dispatch.mode",
    scope: SettingScope::Global,
    description: "«Распределитель»: полный режим по видам",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The ladder's steps that are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    pub address: bool,
    pub words: bool,
    pub model: bool,
}

impl Default for Steps {
    fn default() -> Steps {
        Steps { address: true, words: true, model: true }
    }
}

pub const DISPATCH_STEPS: SettingDefinition<Steps> = SettingDefinition {
    key: "dispatch.steps",
    scope: SettingScope::Global,
    description: "«Распределитель»: ступени",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// Beside Thinking in the live lane (R3), or not at all there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Live {
    #[default]
    Beside,
    Off,
}

pub const DISPATCH_LIVE: SettingDefinition<Live> = SettingDefinition {
    key: "dispatch.live",
    scope: SettingScope::Global,
    description: "«Распределитель» рядом с «Мышлением»",
    sensitive: false,
    parse: |value| {
        as_one_of(value, &["beside", "off"]).map(|live| if live == "off" { Live::Off } else { Live::Beside })
    },
};

/// What is done with a pick, as the journal writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// The pick acts.
    Go,
    /// Thinking hears it and decides.
    Hint,
    /// The person is asked first.
    Ask,
    /// Thinking takes it.
    Default,
}

impl Act {
    pub fn as_str(self) -> &'static str {
        match self {
            Act::Go => "acted",
            Act::Hint => "hint",
            Act::Ask => "asked",
            Act::Default => "default",
        }
    }
}

/// The mode of a kind of pick, as the setting has it.
pub fn mode_of(modes: &BTreeMap<String, Mode>, kind: CardKind) -> Mode {
    modes.get(kind.as_str()).copied().unwrap_or_default()
}

/// The mode of a key: a card's kind or a shape's.
pub fn mode_of_key(modes: &BTreeMap<String, Mode>, key: &str) -> Mode {
    modes.get(key).copied().unwrap_or_default()
}

/// What is done with a shape the Workshop makes (`found.how`: `widget`, `desk`, `app`, `service`). `late`: decided
/// after Thinking's first word, with nothing waiting for it.
pub fn act_shape(found: &Found, modes: &BTreeMap<String, Mode>, late: bool) -> Act {
    let named = matches!(found.step, Step::Address | Step::Words | Step::Hands);
    let widget = found.how == "widget";
    let act = if widget {
        if named || found.p >= CHEAP {
            Act::Go
        } else {
            Act::Hint
        }
    } else if named || (mode_of_key(modes, &format!("shape.{}", found.how)) == Mode::Full && found.p >= NOTICEABLE) {
        Act::Go
    } else {
        Act::Ask
    };
    match act {
        Act::Go if late && widget => Act::Hint,
        Act::Go if late => Act::Ask,
        act => act,
    }
}

/// What is done with a pick in a mode.
pub fn act(found: Option<&Found>, mode: Mode) -> Act {
    let Some(found) = found else { return Act::Default };
    match found.step {
        Step::Address | Step::Words | Step::Hands => Act::Go,
        Step::Model => match found.card.risk {
            Risk::Reversible if found.p >= CHEAP => Act::Go,
            Risk::Reversible => Act::Hint,
            Risk::Noticeable if mode == Mode::Full && found.p >= NOTICEABLE => Act::Go,
            Risk::Noticeable | Risk::Shared => Act::Ask,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::cards::{Available, Card};

    fn found(card: Card, step: Step, p: f32) -> Found {
        Found { how: card.how().to_string(), card, step, p }
    }

    /// D7: in the careful mode a noticeable pick is always a question, however sure; in the full mode it acts from
    /// 0.85. What the person's or the home's words name acts in either.
    #[test]
    fn the_careful_mode_asks_before_a_noticeable_pick_and_the_full_one_acts_when_sure() {
        let agent = || Card::agent("agent-k1", "Агент", Vec::new(), Available::Here);
        for p in [0.5, 0.9, 1.0] {
            assert_eq!(act(Some(&found(agent(), Step::Model, p)), Mode::Careful), Act::Ask, "{p}");
        }
        assert_eq!(act(Some(&found(agent(), Step::Model, 0.9)), Mode::Full), Act::Go);
        assert_eq!(act(Some(&found(agent(), Step::Model, 0.8)), Mode::Full), Act::Ask);
        assert_eq!(act(Some(&found(agent(), Step::Words, 1.0)), Mode::Careful), Act::Go);
        assert_eq!(act(Some(&found(agent(), Step::Address, 1.0)), Mode::Careful), Act::Go);
        assert_eq!(act(Some(&found(Card::hands(), Step::Model, 0.8)), Mode::Careful), Act::Go);
        assert_eq!(act(Some(&found(Card::thinking(), Step::Model, 0.6)), Mode::Careful), Act::Hint);
        assert_eq!(act(None, Mode::Full), Act::Default);
        let mut shared = agent();
        shared.risk = Risk::Shared;
        assert_eq!(act(Some(&found(shared, Step::Model, 1.0)), Mode::Full), Act::Ask, "never alone");
    }

    /// A widget acts when sure, a desk, an app, a service only by the words or in their own full mode; late, nothing
    /// begins.
    #[test]
    fn a_shape_acts_by_its_own_rules() {
        let shape = |how: &str, step, p| Found { how: how.into(), ..found(Card::workshop(), step, p) };
        let careful = BTreeMap::new();
        let full: BTreeMap<String, Mode> = [("shape.app".to_string(), Mode::Full)].into();
        assert_eq!(act_shape(&shape("widget", Step::Model, 0.8), &careful, false), Act::Go);
        assert_eq!(act_shape(&shape("widget", Step::Model, 0.6), &careful, false), Act::Hint);
        assert_eq!(act_shape(&shape("widget", Step::Model, 0.9), &careful, true), Act::Hint, "late");
        assert_eq!(act_shape(&shape("app", Step::Model, 0.95), &careful, false), Act::Ask);
        assert_eq!(act_shape(&shape("app", Step::Model, 0.95), &full, false), Act::Go);
        assert_eq!(act_shape(&shape("app", Step::Model, 0.8), &full, false), Act::Ask);
        assert_eq!(act_shape(&shape("service", Step::Model, 0.95), &full, false), Act::Ask, "its own key");
        assert_eq!(act_shape(&shape("desk", Step::Words, 1.0), &careful, false), Act::Go);
        assert_eq!(act_shape(&shape("desk", Step::Words, 1.0), &careful, true), Act::Ask, "late");
    }
}
