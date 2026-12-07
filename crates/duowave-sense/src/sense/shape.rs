//! «Чутьё»'s kind `shape` (docs/plans/widgets-apps.md, §4): what a request to make something becomes. One of seven
//! values: `words` (Thinking answers), `card` (a one-time look in the chat), `widget`, `desk` (a set of widgets),
//! `app` (a window), `service` (schedules and a backend), `agent` (a long task for an agent). A window is never a value
//! of its own: an app has one.
//!
//! The rules come first and cost nothing (`rules`): who asks cannot build, the talk pack's fast path, a phrase the talk
//! layer or the hands take, the card's words, and the make words of the language. Only a make-like phrase passes to the
//! model steps. The question's `state.data` carries what the rules read:
//!
//! | Key | What |
//! |---|---|
//! | `builder` | the person may build (the Workshop is here and they have the right) |
//! | `fast` | the face the talk pack's fast path named («сделай виджет …»), none when it did not take the phrase |
//! | `taken` | the talk layer takes the phrase (the workshop's door, the works' words) |
//! | `quick` | the plain command the hands take |
//! | `where` | `speaker`, `project` or `desk` |
//!
//! The model part (`project`, `lines`, `parts`, `recipes`, `connected`) is only put for a make-like phrase.

use serde_json::{json, Value};

use super::{Answer, Question, Words};

/// The values, in the order the model reads them.
pub const SHAPES: [&str; 7] = ["words", "card", "widget", "desk", "app", "service", "agent"];

/// A sure answer of the rules.
fn sure(pick: &str, detail: Option<Value>) -> Option<Answer> {
    Some(Answer { pick: Some(pick.to_string()), p: vec![(pick.to_string(), 1.0)], detail, ..Answer::default() })
}

/// The rules before the model, in order. A sure pick, or an answer with no pick for a make-like phrase: the model
/// steps decide it.
pub fn rules(question: &Question, words: &Words) -> Option<Answer> {
    let data = &question.state.data;
    let flag = |key: &str| data.get(key).and_then(Value::as_bool).unwrap_or(false);
    let text = |key: &str| data.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    if !flag("builder") {
        return sure("words", None);
    }
    if let Some(face) = text("fast") {
        return sure("widget", Some(json!({ "fast": face })));
    }
    if flag("taken") || text("quick").is_some() {
        return sure("words", None);
    }
    if words.asks_card(&question.text) {
        return sure(if text("where") == Some("speaker") { "words" } else { "card" }, None);
    }
    if words.makes(&question.text) {
        return Some(Answer::default());
    }
    sure("words", None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sense::{words, Kind};

    fn ask(text: &str, lang: &str, data: Value) -> Option<String> {
        let mut question = Question::new(Kind::Shape, text);
        question.lang = Some(lang.to_string());
        question.state.data = data;
        rules(&question, words::of(lang)).and_then(|answer| answer.pick)
    }

    fn builder() -> Value {
        json!({ "builder": true, "where": "desk" })
    }

    #[test]
    fn the_rules_pick_what_they_know_and_pass_a_make_like_phrase_on() {
        assert_eq!(ask("который час", "ru", builder()).as_deref(), Some("words"));
        assert_eq!(ask("сделай стол для кофейни", "ru", builder()), None, "the model decides");
        assert_eq!(ask("сделай приложение для заказов", "ru", builder()), None);
        assert_eq!(ask("хочу видеть на столе погоду", "ru", builder()), None);
        assert_eq!(
            ask("сделай, чтобы каждое утро собиралась сводка заказов и приходила кассиру", "ru", builder()),
            None
        );
        assert_eq!(
            ask("сделай мне подборку недорогих билетов на следующую неделю", "ru", builder()).as_deref(),
            Some("words"),
            "no thing to make: the route decides on an agent"
        );
        assert_eq!(ask("покажи выручку за неделю карточкой", "ru", builder()).as_deref(), Some("card"));
        let speaker = json!({ "builder": true, "where": "speaker" });
        assert_eq!(ask("покажи выручку за неделю карточкой", "ru", speaker).as_deref(), Some("words"), "no screen");
        let fast = json!({ "builder": true, "fast": "widget" });
        assert_eq!(ask("сделай виджет курса доллара", "ru", fast).as_deref(), Some("widget"));
        let quick = json!({ "builder": true, "quick": "time" });
        assert_eq!(ask("сделай стол для кофейни", "ru", quick).as_deref(), Some("words"));
        let taken = json!({ "builder": true, "taken": true });
        assert_eq!(ask("сделай стол для кофейни", "ru", taken).as_deref(), Some("words"));
        assert_eq!(ask("сделай стол для кофейни", "ru", json!({})).as_deref(), Some("words"), "no builder");
    }

    #[test]
    fn english_has_the_same_rules() {
        assert_eq!(ask("what's the weather tomorrow?", "en", builder()).as_deref(), Some("words"));
        assert_eq!(ask("make a dashboard for the coffee shop", "en", builder()), None);
        assert_eq!(ask("build an app to take orders", "en", builder()), None);
        assert_eq!(ask("I want to see the weather on my desk", "en", builder()), None);
        assert_eq!(
            ask("set up a service that checks new orders every hour and messages the cashier", "en", builder()),
            None
        );
        assert_eq!(ask("make me a list of cheap flights for next week", "en", builder()).as_deref(), Some("words"));
        assert_eq!(ask("show this week's revenue as a card", "en", builder()).as_deref(), Some("card"));
        let fast = json!({ "builder": true, "fast": "widget" });
        assert_eq!(ask("make a widget with the dollar rate", "en", fast).as_deref(), Some("widget"));
        assert_eq!(ask("make a dashboard for the coffee shop", "de", builder()).as_deref(), Some("words"), "no words");
    }
}
