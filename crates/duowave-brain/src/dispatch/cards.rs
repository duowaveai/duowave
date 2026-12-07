//! Executor cards (docs/plans/always-on.md, section 6): what an executor can do, how long it takes, what it costs, where
//! it runs, whether it is there now. A card is data: a new executor needs no code in «Распределитель».
//!
//! - **Ours are built in:** the hands of the place and our Thinking.
//! - **The agents** come from the systems registry (`talk/systems.rs`): the systems that take a task with no folder.
//!   Only a person who may give an agent a task sees their cards (the home's admin, or the household by the setting
//!   «Агенту голосом»).
//! - **The Workshop** (docs/plans/widgets-apps.md, stage 3): what the home makes, a widget, a desk, an app, a service.
//!   Offered to a person who may have things made. «Чутьё» `shape` picks it, never `route`: the address and the route
//!   model leave it out, the home's words may name it with its shape.
//! - A `route` question offers at most `MAX_CARDS`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The most cards a `route` question offers.
pub const MAX_CARDS: usize = 10;
/// The hands of the place: the plain commands (the time, an alarm, the volume, the light).
pub const HANDS: &str = "hands";
/// Our Thinking: the worker's default executor.
pub const THINKING: &str = crate::inbox::worker::THINKING;
/// The shapes the Workshop takes, as a pick's `how`.
pub const WORKSHOP_HOWS: [&str; 4] = ["widget", "desk", "app", "service"];
/// The characters of a card's `can` kept.
const CAN_CHARS: usize = 200;

/// What kind of executor a card is: the journal's numbers and the full mode's switches go by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Hands,
    Thinking,
    Agent,
    System,
    App,
    Workshop,
}

impl CardKind {
    pub const ALL: [CardKind; 6] =
        [CardKind::Hands, CardKind::Thinking, CardKind::Agent, CardKind::System, CardKind::App, CardKind::Workshop];

    pub fn as_str(self) -> &'static str {
        match self {
            CardKind::Hands => "hands",
            CardKind::Thinking => "thinking",
            CardKind::Agent => "agent",
            CardKind::System => "system",
            CardKind::App => "app",
            CardKind::Workshop => "workshop",
        }
    }

    pub fn parse(text: &str) -> Option<CardKind> {
        CardKind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    /// The kind of a card by its id, as the journal keeps the picks: `agent-<key>` is an agent's.
    pub fn of_id(id: &str) -> CardKind {
        match id {
            HANDS => CardKind::Hands,
            THINKING => CardKind::Thinking,
            _ if id.starts_with("agent-") => CardKind::Agent,
            _ if id.starts_with("app-") => CardKind::App,
            "workshop" => CardKind::Workshop,
            _ => CardKind::System,
        }
    }
}

/// How long it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Takes {
    Now,
    Minutes,
    Hours,
}

/// What it costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cost {
    None,
    Low,
    High,
}

/// Whether it is there now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Available {
    Here,
    /// On a computer of the home that sleeps: the worker wakes it.
    Wake,
    Off,
}

impl Available {
    pub fn as_str(self) -> &'static str {
        match self {
            Available::Here => "here",
            Available::Wake => "wake",
            Available::Off => "off",
        }
    }
}

/// What a mistake costs: the policy's thresholds go by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Cheap and undone easily: an answer now, a hand.
    Reversible,
    /// A background work, a wake of a Турбо, a spend.
    Noticeable,
    /// Writes to what others share, money, sending outward: never alone.
    Shared,
}

/// An executor's card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub kind: CardKind,
    pub title: String,
    /// What it does, at most 200 characters, in the home's language.
    pub can: String,
    /// The words that name it.
    pub names: Vec<String>,
    pub takes: Takes,
    pub cost: Cost,
    /// `centre`, `turbo`, `cloud`.
    #[serde(rename = "where")]
    pub place: String,
    pub available: Available,
    /// Grants, a folder, a key.
    pub needs: Vec<String>,
    pub risk: Risk,
}

impl Card {
    /// The hands of the place.
    pub fn hands() -> Card {
        Card {
            id: HANDS.to_string(),
            kind: CardKind::Hands,
            title: crate::tr!("Руки"),
            can: crate::tr!("Простые команды: время, будильник, таймер, громкость, свет, музыка"),
            names: Vec::new(),
            takes: Takes::Now,
            cost: Cost::None,
            place: "centre".to_string(),
            available: Available::Here,
            needs: Vec::new(),
            risk: Risk::Reversible,
        }
    }

    /// Our Thinking.
    pub fn thinking() -> Card {
        Card {
            id: THINKING.to_string(),
            kind: CardKind::Thinking,
            title: crate::tr!("Мышление"),
            can: crate::tr!("Разговор и короткие ответы сейчас, с инструментами дома и поиском"),
            names: Vec::new(),
            takes: Takes::Now,
            cost: Cost::Low,
            place: "centre".to_string(),
            available: Available::Here,
            needs: Vec::new(),
            risk: Risk::Reversible,
        }
    }

    /// An agent of its own: a long task in the background, as a work of its system.
    pub fn agent(id: &str, title: &str, names: Vec<String>, available: Available) -> Card {
        Card {
            id: id.to_string(),
            kind: CardKind::Agent,
            title: title.to_string(),
            can: crate::tr!(
                "Долгие задачи в фоне: найти, сравнить, собрать, следить. Отвечает, когда закончит, иногда через часы"
            ),
            names,
            takes: Takes::Hours,
            cost: Cost::High,
            place: if available == Available::Wake { "turbo" } else { "centre" }.to_string(),
            available,
            needs: vec!["admin".to_string()],
            risk: Risk::Noticeable,
        }
    }

    /// The Workshop: what the home makes.
    pub fn workshop() -> Card {
        Card {
            id: crate::talk::works::WORKSHOP.to_string(),
            kind: CardKind::Workshop,
            title: crate::tr!("Мастерская"),
            can: crate::tr!(
                "Делает вещи для дома: виджет на стол, стол из нескольких виджетов, приложение с окном, службу по расписанию"
            ),
            names: vec![
                crate::tr!("мастерская"),
                crate::tr!("мастерской"),
                crate::tr!("мастерскую"),
                "workshop".to_string(),
            ],
            takes: Takes::Minutes,
            cost: Cost::Low,
            place: "centre".to_string(),
            available: Available::Here,
            needs: Vec::new(),
            risk: Risk::Reversible,
        }
    }

    /// How it takes a task: `now` for the quick ones, else as a background work; the Workshop makes a widget.
    pub fn how(&self) -> &'static str {
        if self.kind == CardKind::Workshop {
            return WORKSHOP_HOWS[0];
        }
        match self.takes {
            Takes::Now => "now",
            Takes::Minutes | Takes::Hours => "work",
        }
    }

    /// What the model reads of it.
    pub fn view(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "title": self.title,
            "can": self.can.chars().take(CAN_CHARS).collect::<String>(),
            "takes": self.takes,
            "cost": self.cost,
            "where": self.place,
            "available": self.available,
            "risk": self.risk,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_s_kind_is_known_by_its_id() {
        assert_eq!(CardKind::of_id("agent-k1"), CardKind::Agent);
        assert_eq!(CardKind::of_id(HANDS), CardKind::Hands);
        assert_eq!(CardKind::of_id(THINKING), CardKind::Thinking);
        assert_eq!(CardKind::of_id("bb"), CardKind::System);
        assert_eq!(Card::agent("agent-k1", "Агент", Vec::new(), Available::Here).how(), "work");
        assert_eq!(Card::hands().how(), "now");
        assert_eq!(Card::thinking().view()["kind"], "thinking");
        assert_eq!((Card::workshop().how(), CardKind::of_id(&Card::workshop().id)), ("widget", CardKind::Workshop));
    }
}
