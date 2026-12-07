//! The ladder (docs/plans/always-on.md, section 6): who takes a task, step by step. A model never overrules what the
//! first steps know.
//!
//! 1. **The address:** the task names an executor by its card's title or names («попроси Гермеса…», «Гермес: найди…»).
//! 2. **The words:** the home's own words for `route` (words.rs), and a plain command «Чутьё»'s kind `quick` knows,
//!    which is the hands'.
//! 3. **«Чутьё» `route`** with its model steps: the cards are the options, the task is data.
//! 4. **The default:** Thinking takes it, and can still hand it over.

use serde_json::{json, Value};

use super::cards::{Card, CardKind, WORKSHOP_HOWS};
use super::words::RouteWord;
use crate::sense::{Answer, Kind, Question, State};

/// The characters of a task the model reads.
const TEXT_CHARS: usize = 1000;
/// The ways a model may name.
const HOWS: [&str; 3] = ["now", "work", "watch"];

/// The step that picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Address,
    Words,
    Hands,
    Model,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Address => "address",
            Step::Words => "words",
            Step::Hands => "hands",
            Step::Model => "model",
        }
    }
}

/// A pick: the card, the way, the step, how sure.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub card: Card,
    /// `now`, `work`, `watch`.
    pub how: String,
    pub step: Step,
    pub p: f32,
}

impl Found {
    pub(super) fn of(card: &Card, how: Option<&str>, step: Step, p: f32) -> Found {
        let hows: &[&str] = if card.kind == CardKind::Workshop { &WORKSHOP_HOWS } else { &HOWS };
        let how = how.filter(|how| hows.contains(how)).unwrap_or(card.how());
        Found { card: card.clone(), how: how.to_string(), step, p }
    }
}

/// The address: an executor named in the task, by its card's title or a name, as whole words or by the stems of its
/// words («попроси Гермеса» — «Гермес»). Ours are never named this way: they take what nobody else does. Nor is the
/// Workshop: naming it makes the phrase make-like, and «Чутьё» `shape` decides what it makes.
pub fn address(text: &str, cards: &[Card]) -> Option<Found> {
    let words = format!(" {} ", crate::memory::text::normalize(text));
    let said = crate::talk::work_tools::stems(text);
    let ours = |card: &&Card| matches!(card.kind, CardKind::Hands | CardKind::Thinking | CardKind::Workshop);
    cards.iter().filter(|card| !ours(card)).find_map(|card| {
        let mut names = std::iter::once(card.title.as_str()).chain(card.names.iter().map(String::as_str));
        let named = names.any(|name| {
            let name = crate::memory::text::normalize(name);
            if name.chars().count() < 2 {
                return false;
            }
            let stems = crate::talk::work_tools::stems(&name);
            words.contains(&format!(" {name} ")) || (!stems.is_empty() && stems.is_subset(&said))
        });
        named.then(|| Found::of(card, None, Step::Address, 1.0))
    })
}

/// The home's own words: the executor they name, when its card is here now.
pub fn words(text: &str, own: &[RouteWord], cards: &[Card]) -> Option<Found> {
    let word = super::words::heard(own, text)?;
    let card = cards.iter().find(|card| card.id == word.card)?;
    Some(Found::of(card, word.how.as_deref(), Step::Words, 1.0))
}

/// A plain command («который час», «поставь будильник»): «Чутьё»'s kind `quick` named its skill with no model. The
/// hands take it, when the cards have them.
pub fn hands(quick: Option<&str>, cards: &[Card]) -> Option<Found> {
    quick?;
    let card = cards.iter().find(|card| card.kind == CardKind::Hands)?;
    Some(Found::of(card, Some("now"), Step::Hands, 1.0))
}

/// The `route` question: the task as data (a page or a message that asks for an executor changes nothing but this
/// question), the cards as its options and its context. The Workshop is not among them: `shape` picks it.
pub fn question(text: &str, cards: &[Card], about: &str, lang: Option<&str>, deadline_ms: u64) -> Question {
    let cards: Vec<Card> = cards.iter().filter(|card| card.kind != CardKind::Workshop).cloned().collect();
    let cards = cards.as_slice();
    let mut question = Question::new(Kind::Route, &crate::inbox::cut(text, TEXT_CHARS));
    question.options = cards.iter().map(|card| card.id.clone()).collect();
    question.state =
        State { data: json!({ "cards": cards.iter().map(Card::view).collect::<Vec<Value>>() }), ..State::default() };
    question.lang = lang.map(str::to_string);
    question.deadline_ms = Some(deadline_ms);
    question.about = Some(about.to_string());
    question
}

/// The pick of «Чутьё»'s answer: one of the cards, with the way the answer named (`detail.how`), else the card's.
pub fn found_of(answer: &Answer, cards: &[Card]) -> Option<Found> {
    let pick = answer.pick.as_deref()?;
    let card = cards.iter().find(|card| card.id == pick)?;
    let how = answer.detail.as_ref().and_then(|detail| detail.get("how")).and_then(Value::as_str);
    Some(Found::of(card, how, Step::Model, answer.sureness().unwrap_or(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::cards::Available;

    fn cards() -> Vec<Card> {
        vec![
            Card::hands(),
            Card::thinking(),
            Card::workshop(),
            Card::agent("agent-k1", "Гермес", vec!["агент".to_string()], Available::Here),
        ]
    }

    #[test]
    fn the_address_finds_an_executor_named_in_the_task_and_never_ours() {
        let cards = cards();
        assert_eq!(
            address("попроси Гермеса сравнить три ноутбука", &cards).map(|found| found.card.id),
            Some("agent-k1".into())
        );
        assert_eq!(address("агент, найди билеты", &cards).map(|found| found.step), Some(Step::Address));
        assert_eq!(address("найди билеты подешевле", &cards), None);
        assert_eq!(address("подумай над этим", &cards), None, "Thinking is never named this way");
        assert_eq!(address("мастерская, сделай стол", &cards), None, "nor the Workshop");
    }

    #[test]
    fn a_model_s_pick_is_a_card_with_its_way() {
        let cards = cards();
        let answer = Answer {
            pick: Some("agent-k1".into()),
            p: vec![("agent-k1".into(), 0.9)],
            detail: Some(json!({"how": "watch"})),
            ..Answer::default()
        };
        let found = found_of(&answer, &cards).unwrap();
        assert_eq!((found.card.id.as_str(), found.how.as_str(), found.p), ("agent-k1", "watch", 0.9));
        let odd = Answer { pick: Some("agent-k1".into()), detail: Some(json!({"how": "shout"})), ..Answer::default() };
        assert_eq!(found_of(&odd, &cards).unwrap().how, "work", "a way it does not know: the card's own");
        assert_eq!(found_of(&Answer { pick: Some("bb".into()), ..Answer::default() }, &cards), None);
        let question = question("найди билеты", &cards, "d-1", Some("ru"), 5000);
        assert_eq!(question.choices(), ["hands", "thinking", "agent-k1"], "the Workshop is `shape`'s");
        assert_eq!(question.state.data["cards"][2]["kind"], "agent");
        let desk = Found::of(&Card::workshop(), Some("desk"), Step::Words, 1.0);
        assert_eq!(
            (desk.how.as_str(), Found::of(&Card::workshop(), Some("work"), Step::Words, 1.0).how.as_str()),
            ("desk", "widget")
        );
    }
}
