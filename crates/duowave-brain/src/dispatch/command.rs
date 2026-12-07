//! «Чутьё» `command` as «Распределитель» asks it (docs/plans/widgets-apps.md, §4 «Commands in any language»): a short
//! phrase no pattern took may still be a command, said in other words or in another language.
//!
//! - **What it may pick:** a server command that fits here, by its pack key with one example and the names it takes
//!   (`chat.desk` with the projects the person sees; the panel's places when a panel sent the phrase), or one of the
//!   panel's phrases on screen (`screen`, each with an action id), or nothing (`none`).
//! - **Beside Thinking, never in front of it:** asked at the same time as Thinking answers. Ready before Thinking's
//!   first word, its words (none for a panel's action) are the turn's answer (`Beside::Took`). Later, it still acts, and
//!   Thinking's next round hears it was done.
//! - **Only small things:** open, show, pick a look. The server commands offered are only these; the panel sends only
//!   such phrases.
//! - **The panel's action** goes back on the talk's event stream as `{"type": "action", "id": …}`: the route registers
//!   the screen (`Dispatch::screen`) and holds the answer's end until the command settled.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::sense::{Kind, Question};

/// How long «Чутьё» `command` may take.
pub const COMMAND_MS: u64 = 3_000;
/// The most phrases on screen read.
pub const SCREEN_MOST: usize = 30;
/// The most words of a phrase a command may have.
pub const COMMAND_WORDS: usize = 8;
/// The pick of no command.
pub const NONE: &str = "none";
/// A panel's action among the options: `panel:<id>`.
pub const PANEL: &str = "panel:";
/// The characters of a phrase on screen kept.
const WORDS_CHARS: usize = 80;

/// A phrase on the panel's screen with its action's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnScreen {
    pub id: String,
    pub words: String,
}

/// The phrases on screen a talk came with, the way back for the action picked, and the talk's own mark.
pub(super) struct Screen {
    pub phrases: Vec<OnScreen>,
    pub actions: UnboundedSender<String>,
    pub token: String,
}

/// A server command offered: its pack key, one example in the phrase's language, the names it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offered {
    pub key: String,
    pub example: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
}

/// What «Чутьё» picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// A server command with the name said: `chat.desk` and a project, `chat.places.<place>`.
    Server { key: String, name: Option<String> },
    /// The panel's action of a phrase on screen.
    Panel(String),
}

/// The phrases on screen as the panel sent them, kept short and few; an empty id or phrase is dropped.
pub fn screen_of(value: Option<&Value>) -> Vec<OnScreen> {
    let Some(items) = value.and_then(Value::as_array) else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
            Some(OnScreen {
                id: text("id")?.chars().take(40).collect(),
                words: text("words")?.chars().take(WORDS_CHARS).collect(),
            })
        })
        .take(SCREEN_MOST)
        .collect()
}

/// The question: the phrase as data, the commands and the phrases on screen as its options.
pub fn question(text: &str, offered: &[Offered], screen: &[OnScreen], about: &str, lang: Option<&str>) -> Question {
    let mut question = Question::new(Kind::Command, &crate::inbox::cut(text, 300));
    question.options = std::iter::once(NONE.to_string())
        .chain(offered.iter().map(|offer| offer.key.clone()))
        .chain(screen.iter().map(|phrase| format!("{PANEL}{}", phrase.id)))
        .collect();
    question.state.data = json!({ "commands": offered, "screen": screen });
    question.lang = lang.map(str::to_string);
    question.deadline_ms = Some(COMMAND_MS);
    question.about = Some(about.to_string());
    question
}

/// The answer's pick, checked: a command offered with a name it takes, or a phrase on screen.
pub fn picked(pick: Option<&str>, detail: Option<&Value>, offered: &[Offered], screen: &[OnScreen]) -> Option<Picked> {
    let pick = pick.filter(|pick| *pick != NONE)?;
    if let Some(id) = pick.strip_prefix(PANEL) {
        return screen.iter().any(|phrase| phrase.id == id).then(|| Picked::Panel(id.to_string()));
    }
    let offer = offered.iter().find(|offer| offer.key == pick)?;
    let said = detail.and_then(|detail| detail.get("name")).and_then(Value::as_str).map(str::trim);
    let name = match said.filter(|name| !name.is_empty()) {
        Some(name) => {
            let normalized = crate::skills::text::normalize(name);
            let known = offer.names.iter().find(|known| crate::skills::text::normalize(known) == normalized)?;
            Some(known.clone())
        }
        None if offer.names.is_empty() => None,
        None => return None,
    };
    Some(Picked::Server { key: pick.to_string(), name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_one_of_the_offered_with_a_name_it_takes() {
        let offered = vec![
            Offered {
                key: "chat.desk".into(), example: "открой стол кофейни".into(), names: vec!["Кофейня".into()]
            },
            Offered { key: "chat.places.chat".into(), example: "открой чат".into(), names: Vec::new() },
        ];
        let screen =
            screen_of(Some(&json!([{"id": "a1", "words": "другой вид"}, {"id": "", "words": "x"}, {"id": "a2"}])));
        assert_eq!(screen, [OnScreen { id: "a1".into(), words: "другой вид".into() }]);
        let name = json!({"name": "кофейня"});
        assert_eq!(
            picked(Some("chat.desk"), Some(&name), &offered, &screen),
            Some(Picked::Server { key: "chat.desk".into(), name: Some("Кофейня".into()) })
        );
        assert_eq!(picked(Some("chat.desk"), Some(&json!({"name": "пекарня"})), &offered, &screen), None);
        assert_eq!(picked(Some("chat.desk"), None, &offered, &screen), None, "a desk needs its project");
        assert_eq!(
            picked(Some("chat.places.chat"), None, &offered, &screen),
            Some(Picked::Server { key: "chat.places.chat".into(), name: None })
        );
        assert_eq!(picked(Some("panel:a1"), None, &offered, &screen), Some(Picked::Panel("a1".into())));
        assert_eq!(picked(Some("panel:a9"), None, &offered, &screen), None);
        assert_eq!(picked(Some(NONE), None, &offered, &screen), None);
        let question = question("покажи по-другому", &offered, &screen, "d-1", Some("ru"));
        assert_eq!(question.choices(), ["none", "chat.desk", "chat.places.chat", "panel:a1"]);
        assert_eq!(question.state.data["screen"][0]["words"], "другой вид");
    }
}
