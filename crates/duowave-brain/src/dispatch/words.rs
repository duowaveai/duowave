//! The home's own words for `route` (docs/plans/always-on.md, sections 6 and 8): «Всегда так» on «Распределитель»'s
//! question keeps the task's first words with the executor it went to. From then on a task with those words goes there
//! with no question and no model: the ladder's second step, and the hand-off's (R1).
//!
//! - A task is known by its first two words of four letters or more («найди мне билеты подешевле» — «найди билеты»),
//!   matched by their stems, so «найди билеты в Казань» is known too.
//! - The same words again take the new executor. At most 50, the oldest go. They travel with the settings package.

use serde::{Deserialize, Serialize};

use crate::core::settings::{SettingDefinition, SettingScope};

/// The most words kept.
const MAX: usize = 50;
/// The words a task is known by.
const KEPT: usize = 2;

/// The home's own words for an executor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteWord {
    pub words: String,
    /// The card's id: `agent-<key>`, `thinking`.
    pub card: String,
    /// How: `now`, `work`, `watch`. None: the card's own way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
}

pub const ROUTE_WORDS: SettingDefinition<Vec<RouteWord>> = SettingDefinition {
    key: "dispatch.words",
    scope: SettingScope::Global,
    description: "Свои слова «Распределителя»",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The words a task is known by: its first words of four letters or more, as said. None: too short a task.
pub fn words_of(text: &str) -> Option<String> {
    let normalized = crate::memory::text::normalize(text);
    let words: Vec<&str> = normalized.split_whitespace().filter(|word| word.chars().count() >= 4).take(KEPT).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The home's words a task is known by: every stem of an entry is among the task's. The newest entry first.
pub fn heard<'a>(own: &'a [RouteWord], text: &str) -> Option<&'a RouteWord> {
    let said = crate::talk::work_tools::stems(text);
    own.iter().rev().find(|word| {
        let stems = crate::talk::work_tools::stems(&word.words);
        !stems.is_empty() && stems.is_subset(&said)
    })
}

/// Keeps the words of a task for a card. False: the task is too short to be known by.
pub fn keep(own: &mut Vec<RouteWord>, task: &str, card: &str, how: Option<&str>) -> bool {
    let Some(words) = words_of(task) else { return false };
    own.retain(|word| word.words != words);
    own.push(RouteWord { words, card: card.to_string(), how: how.map(str::to_string) });
    while own.len() > MAX {
        own.remove(0);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_known_by_its_first_words_and_their_stems() {
        let mut own = Vec::new();
        assert!(keep(&mut own, "найди мне билеты подешевле на следующую неделю", "agent-k1", Some("work")));
        assert_eq!(own[0].words, "найди билеты");
        assert_eq!(heard(&own, "Найди билеты в Казань").map(|word| word.card.as_str()), Some("agent-k1"));
        assert_eq!(heard(&own, "найди рецепт пирога"), None);
        assert!(!keep(&mut own, "да", "agent-k1", None), "too short");
        // The same words again take the new executor.
        assert!(keep(&mut own, "найди билеты", "thinking", None));
        assert_eq!((own.len(), own[0].card.as_str()), (1, "thinking"));
    }
}
