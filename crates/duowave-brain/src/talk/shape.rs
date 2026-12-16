//! What «Чутьё» `shape` decided for a thing the Workshop makes (docs/plans/widgets-apps.md, §4 and stage 3): the
//! value, the recipe, the parts the kit lacks, a desk's set and where the data comes from. It rides with the work as a
//! note under its brief (`with_note`, under `works::NOTES_MARK`): the person sees only their words, the Workshop reads
//! the note (`note_of`) and the builder is told.
//!
//! - A desk is a set of widget works, one after another (`TalkLayer::start_set`): the first starts, the rest wait in the
//!   queue until the one before ended. The items after the first hold nothing back: no voice limit, no day's count.
//! - What a thing becomes is the agent's choice now (docs/plans/agent-first.md): the notes of works made before stay
//!   readable, and a set already in the queue goes on one after another.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::layer::TalkLayer;
use super::origin::Origin;
use super::works::{Work, NOTES_MARK, WORKSHOP};

/// The line of the note that carries the shape.
const LINE: &str = "shape: ";
/// The most widgets a desk's set makes.
pub const SET_MOST: usize = 8;
/// The recipe of a desk with no set, and of a desk's widgets.
pub const WORK_PANEL: &str = "work-panel";

/// What a thing becomes (`sense::shape::SHAPES` without `words`, which makes nothing).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Card,
    #[default]
    Widget,
    Desk,
    App,
    Service,
    Agent,
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Card, Shape::Widget, Shape::Desk, Shape::App, Shape::Service, Shape::Agent];

    pub fn as_str(self) -> &'static str {
        match self {
            Shape::Card => "card",
            Shape::Widget => "widget",
            Shape::Desk => "desk",
            Shape::App => "app",
            Shape::Service => "service",
            Shape::Agent => "agent",
        }
    }

    pub fn parse(text: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|shape| shape.as_str() == text.trim())
    }

    /// The Workshop makes it.
    pub fn built(self) -> bool {
        matches!(self, Shape::Widget | Shape::Desk | Shape::App | Shape::Service)
    }
}

/// One widget of a desk's set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetItem {
    pub title: String,
    /// `number`, `chart` or `list`.
    pub kind: String,
}

/// What was decided for a thing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shaped {
    pub shape: Shape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// A desk's widgets, numbers first, then charts, then lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set: Vec<SetItem>,
    /// This work's place in its set (0 is the first) and the set's size.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub step: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub of: usize,
    /// The set's own id: the decision it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Where the data comes from, as the person or the model said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// The desk it lands on: `project:<thread>` for a project's chat; none for the person's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desk: Option<String>,
    /// Who decided: `fast`, `words`, `model`, `named` (Thinking's `work_start`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl Shaped {
    pub fn of(shape: Shape) -> Shaped {
        Shaped { shape, ..Shaped::default() }
    }

    /// Nothing more than a plain widget: no note is needed for it.
    pub fn plain(&self) -> bool {
        self.shape == Shape::Widget
            && self.recipe.is_none()
            && self.missing.is_empty()
            && self.set.is_empty()
            && self.data.is_none()
            && self.desk.is_none()
    }

    /// The widget of a set this work makes.
    pub fn item(&self) -> Option<&SetItem> {
        self.set.get(self.step)
    }
}

/// A brief with the shape's note under it.
pub fn with_note(brief: &str, shaped: &Shaped) -> String {
    let (brief, _) = note_of(brief);
    let line = format!("{LINE}{}", serde_json::to_string(shaped).unwrap_or_else(|_| "{}".into()));
    if brief.contains(NOTES_MARK) {
        format!("{}\n{line}", brief.trim_end())
    } else {
        format!("{}\n\n{NOTES_MARK}\n{line}", brief.trim_end())
    }
}

/// A brief without the shape's line, and the shape it carried. The other notes stay; a mark left with no note goes.
pub fn note_of(brief: &str) -> (String, Option<Shaped>) {
    let Some((words, notes)) = brief.split_once(NOTES_MARK) else { return (brief.to_string(), None) };
    let mut shaped = None;
    let mut kept = Vec::new();
    for line in notes.lines() {
        match line.strip_prefix(LINE) {
            Some(json) if shaped.is_none() => shaped = serde_json::from_str::<Shaped>(json.trim()).ok(),
            _ => kept.push(line),
        }
    }
    let rest = kept.join("\n");
    let brief = if rest.trim().is_empty() {
        words.trim_end().to_string()
    } else {
        format!("{words}{NOTES_MARK}{rest}").trim_end().to_string()
    };
    (brief, shaped)
}

/// A work after the first of a desk's set: it waits for the one before and holds nothing back.
pub fn follows(brief: &str) -> bool {
    brief.contains(NOTES_MARK) && note_of(brief).1.is_some_and(|shaped| shaped.step > 0)
}

impl TalkLayer {
    /// Whether this person may have things made: the Workshop is here and they may use the apps (`work_start`'s
    /// right).
    pub fn can_build(&self, principal: &crate::core::identity::Principal) -> bool {
        use crate::core::identity::permissions::use_of;
        use crate::skills::capabilities::CapabilityName;
        self.executor(WORKSHOP).is_some()
            && crate::core::identity::can(Some(principal), &use_of(CapabilityName::Plugins))
    }

    /// Whether the home has things made at all: the Workshop is here.
    pub fn builds(&self) -> bool {
        self.executor(WORKSHOP).is_some()
    }

    /// The desk a thing asked in this chat lands on: the project's, for a project's chat.
    pub fn desk_of(&self, origin: &Origin) -> Option<String> {
        let thread = origin.thread.as_deref()?;
        let chat = self.chat()?;
        let found = super::threads::thread(chat.db(), thread).ok().flatten()?;
        (found.kind == super::threads::ThreadKind::Project).then(|| format!("project:{thread}"))
    }

    /// A work of a set waits until the one before it ended.
    pub(super) fn waits_for_its_turn(&self, work: &Work) -> bool {
        let Some(shaped) = note_of(&work.brief).1.filter(|shaped| shaped.step > 0) else { return false };
        let before = shaped.step - 1;
        self.works.all(None, None).into_iter().any(|other| {
            other.id != work.id
                && note_of(&other.brief).1.is_some_and(|known| known.group == shaped.group && known.step == before)
                && (other.going() || other.state.queued())
        })
    }
}

/// «5 виджетов», «2 widgets».
pub fn widgets(count: usize) -> String {
    let (one, few, many) = (crate::tr!(works::widget), crate::tr!(works::widgets), crate::tr!(works::widgets_2));
    let noun = duowave_base::locale::plural(count as i64, &one, &few, &many);
    format!("{count} {noun}")
}

/// «a, b и c».
pub fn list_of(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => crate::tr!(plugins::list_and_last, list = rest.join(", "), last = last),
    }
}

/// The ids of a set's works that are still to come, for the tests and the panel.
pub fn set_of(works: &[Work], group: &str) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = works
        .iter()
        .filter_map(|work| {
            let shaped = note_of(&work.brief).1?;
            (shaped.group.as_deref() == Some(group)).then(|| (shaped.step, work.id.clone()))
        })
        .collect();
    found.sort();
    let mut seen = HashSet::new();
    found.retain(|(step, _)| seen.insert(*step));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::works::brief_of_person;

    #[test]
    fn the_note_rides_under_the_brief_and_comes_back_whole() {
        let shaped = Shaped {
            shape: Shape::Desk,
            recipe: Some(WORK_PANEL.into()),
            set: vec![SetItem { title: "Выручка".into(), kind: "number".into() }],
            step: 0,
            of: 1,
            group: Some("d-1".into()),
            data: Some("касса".into()),
            ..Shaped::default()
        };
        let brief = with_note("сделай стол для кофейни", &shaped);
        assert_eq!(brief_of_person(&brief), "сделай стол для кофейни", "the person sees their words");
        let (words, back) = note_of(&brief);
        assert_eq!((words.as_str(), back), ("сделай стол для кофейни", Some(shaped.clone())));
        // Another note under the mark stays; a second shape replaces the first.
        let files = format!("сделай виджет\n\n{NOTES_MARK}\nfiles: a.txt");
        let both = with_note(&files, &shaped);
        let (words, back) = note_of(&both);
        assert!(words.ends_with("files: a.txt") && back.is_some(), "{words}");
        let again = with_note(&both, &Shaped::of(Shape::App));
        assert_eq!(note_of(&again).1.map(|shaped| shaped.shape), Some(Shape::App));
        assert_eq!(again.matches(LINE).count(), 1);
        assert_eq!(note_of("просто слова"), ("просто слова".to_string(), None));
        assert!(!follows(&brief) && follows(&with_note("x", &Shaped { step: 2, ..shaped })));
    }

    #[test]
    fn the_words_of_a_set() {
        assert_eq!(widgets(5), "5 виджетов");
        assert_eq!(widgets(2), "2 виджета");
        assert_eq!(widgets(1), "1 виджет");
        let list = ["выручка", "заказы", "гости"].map(String::from);
        assert_eq!(list_of(&list), "выручка, заказы и гости");
        assert_eq!(list_of(&list[..1]), "выручка");
        assert_eq!(Shape::parse("service"), Some(Shape::Service));
        assert!(Shape::Desk.built() && !Shape::Card.built() && !Shape::Agent.built());
    }
}
