//! «Чутьё» `shape` as «Распределитель» asks it (docs/plans/widgets-apps.md, §4 and §5): the question's facts, and the
//! verdict checked before anything acts on it.
//!
//! - **The facts** come from above, as a hook the gateway sets (`ShapeFacts`, gateway/src/app.rs): the kit's parts,
//!   the recipes' cards and what the home has connected. The brain knows none of them itself (floors: sense < brain <
//!   apps).
//! - **The verdict** keeps only what is ours: a recipe among the given ids, missing parts the kit does not have, a set
//!   for a desk only (2 to 8 widgets, numbers first, then charts, then lists), the data and the reason cut short.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Value};

use crate::core::identity::Principal;
use crate::sense::{Answer, By};
use crate::talk::shape::{SetItem, Shape, Shaped, SET_MOST};

/// How long «Чутьё» `shape` may take: a `work_start` or the reader waits at most this on a make-like phrase.
pub const SHAPE_MS: u64 = 4_000;
/// The most missing parts kept.
const MISSING_MOST: usize = 6;
/// The characters of `data` and `why` kept.
const SHORT: usize = 120;

/// A recipe's card, as «Чутьё» reads it (`packages/recipes/cards.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecipeCard {
    pub id: String,
    pub title: String,
    #[serde(rename = "for")]
    pub good_for: String,
    pub shapes: Vec<String>,
}

/// What the home can build with, for the model part of the question.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// The kit's parts: a name and what it shows.
    pub parts: Vec<(String, String)>,
    pub recipes: Vec<RecipeCard>,
    /// `{mcp: [...], agents: [...], systems: [...], apps: n}`, as the person may see it.
    pub connected: Value,
}

impl Facts {
    /// The parts as the model reads them: «name — what».
    pub fn parts_view(&self) -> Vec<String> {
        self.parts.iter().map(|(name, what)| format!("{name} — {what}")).collect()
    }
}

/// The hook the gateway sets: the facts for a person.
pub type ShapeFacts = Arc<dyn Fn(&Principal) -> Facts + Send + Sync>;

/// A verdict of «Чутьё» `shape` that stood, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub shaped: Shaped,
    pub p: f32,
    pub by: By,
    pub why: Option<String>,
}

fn cut(text: &str) -> String {
    text.trim().chars().take(SHORT).collect()
}

/// A widget's kind in a set: an unknown one is a number.
fn kind_of(kind: Option<&str>) -> &'static str {
    match kind.map(str::trim) {
        Some("chart") => "chart",
        Some("list") => "list",
        _ => "number",
    }
}

fn order(kind: &str) -> u8 {
    match kind {
        "number" => 0,
        "chart" => 1,
        _ => 2,
    }
}

impl Verdict {
    /// The answer's pick as a thing to make, with only what is ours kept. None: `words`, or no pick.
    pub fn of(answer: &Answer, facts: &Facts) -> Option<Verdict> {
        let shape = Shape::parse(answer.pick.as_deref()?)?;
        let detail = answer.detail.clone().unwrap_or(Value::Null);
        let text = |key: &str| detail.get(key).and_then(Value::as_str).map(cut).filter(|text| !text.is_empty());
        let recipe = text("recipe").filter(|id| facts.recipes.iter().any(|recipe| recipe.id == *id));
        let known = |name: &str| facts.parts.iter().any(|(part, _)| part == name);
        let mut missing: Vec<String> = detail
            .get("missing")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(cut)
            .filter(|name| !name.is_empty() && !known(name))
            .collect();
        missing.dedup();
        missing.truncate(MISSING_MOST);
        let mut set: Vec<SetItem> = Vec::new();
        if shape == Shape::Desk {
            set = detail
                .get("set")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let title = item.get("title").and_then(Value::as_str).map(cut).filter(|title| !title.is_empty())?;
                    Some(SetItem { title, kind: kind_of(item.get("kind").and_then(Value::as_str)).to_string() })
                })
                .take(SET_MOST)
                .collect();
            set.sort_by_key(|item| order(&item.kind));
            if set.len() < 2 {
                set.clear();
            }
        }
        let shaped = Shaped {
            shape,
            recipe,
            missing,
            set,
            data: text("data"),
            by: Some(answer.by.as_str().into()),
            ..Shaped::default()
        };
        Some(Verdict { shaped, p: answer.sureness().unwrap_or(1.0), by: answer.by, why: text("why") })
    }

    /// The verdict as the journal's `detail` keeps it.
    pub fn detail(&self) -> Value {
        json!({
            "recipe": self.shaped.recipe,
            "missing": self.shaped.missing,
            "set": self.shaped.set,
            "data": self.shaped.data,
            "why": self.why,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            parts: vec![("number".into(), "a big number".into()), ("series".into(), "a chart".into())],
            recipes: vec![RecipeCard {
                id: "work-panel".into(),
                title: "Рабочая панель".into(),
                good_for: "a business".into(),
                shapes: vec!["desk".into()],
            }],
            connected: Value::Null,
        }
    }

    fn answer(pick: &str, detail: Value) -> Answer {
        Answer {
            pick: Some(pick.into()),
            p: vec![(pick.into(), 0.9)],
            by: By::Model,
            detail: Some(detail),
            ..Answer::default()
        }
    }

    #[test]
    fn the_verdict_keeps_only_what_is_ours() {
        let desk = answer(
            "desk",
            json!({
                "recipe": "work-panel",
                "missing": ["funnel", "number"],
                "set": [
                    {"title": "То, что ждёт вашего «да»", "kind": "list"},
                    {"title": "График за неделю", "kind": "chart"},
                    {"title": "Выручка", "kind": "number"},
                    {"title": "Гости", "kind": "gauge"}
                ],
                "data": "из кассы",
                "why": "несколько чисел бизнеса"
            }),
        );
        let verdict = Verdict::of(&desk, &facts()).unwrap();
        assert_eq!(verdict.shaped.shape, Shape::Desk);
        assert_eq!(verdict.shaped.recipe.as_deref(), Some("work-panel"));
        assert_eq!(verdict.shaped.missing, ["funnel"], "the kit has a number");
        let kinds: Vec<&str> = verdict.shaped.set.iter().map(|item| item.kind.as_str()).collect();
        assert_eq!(
            kinds,
            ["number", "number", "chart", "list"],
            "numbers, then charts, then lists; unknown is a number"
        );
        assert_eq!(verdict.shaped.set[0].title, "Выручка", "stable among the numbers");
        assert_eq!((verdict.p, verdict.shaped.data.as_deref()), (0.9, Some("из кассы")));

        let app = answer("app", json!({"recipe": "made-up", "set": [{"title": "a"}, {"title": "b"}]}));
        let verdict = Verdict::of(&app, &facts()).unwrap();
        assert_eq!(
            (verdict.shaped.recipe, verdict.shaped.set.len()),
            (None, 0),
            "a recipe not given; a set only for a desk"
        );
        let one = answer("desk", json!({"set": [{"title": "Выручка"}]}));
        assert!(Verdict::of(&one, &facts()).unwrap().shaped.set.is_empty(), "a set is two at least");
        let long = answer("service", json!({"data": "я".repeat(500)}));
        assert_eq!(Verdict::of(&long, &facts()).unwrap().shaped.data.unwrap().chars().count(), SHORT);
        assert_eq!(Verdict::of(&answer("words", Value::Null), &facts()), None);
        assert_eq!(Verdict::of(&Answer::default(), &facts()), None);
    }
}
