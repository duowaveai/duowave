//! What an app's answer does with the app's own page: `open` brings it to a screen, `tell` gives a word to the windows
//! that are open. Both stand beside anything else an answer says, in a phrase's answer and in a tool's alike, so
//! «открой …» and «пауза» work said to a speaker, to the computer and written in the chat (docs/plugins/AUTHORING.md).
//! `PluginHost::on_screens` does both, before the rest of the answer is read.
//!
//! `open: true` or `open: {tab?, item?, say?}`: the open panels go to the app's page (`talk.place`, `app:<package>/…`),
//! and DuoWave's window comes up when it was asked on the computer. `open.say` is what to say when there was a screen to
//! show it; the answer's own `say` is for when there was none.
//!
//! `tell: "pause"`: the open windows of the app hear the word at once (`packages.word`, the SDK's `useWord`). It is a
//! name the app made up, not a place for a person's words: every open panel of the home gets the event.
//!
//! So a personal app (person.rs) has neither: what it keeps is one person's, and its page would come up on everybody's
//! screen. Its answer goes on without them, and its journal says why.
//!
//! Only an answer may ask: words of a person brought it about. An app cannot call a screen up by itself.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::manifest::Manifest;

/// The way to the screens: the device the words came from and the place asked. False: no panel or window is open.
pub type Screens = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// The longest name of a place inside a page (a tab, an item).
const NAME_MAX: usize = 120;

/// The longest word for the app's windows.
const WORD_MAX: usize = 80;

/// The page an answer asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// As `talk.place` names it: `app:<package>[/<tab>[/<item>]]`.
    pub place: String,
    /// Said when it is shown.
    pub say: Option<String>,
}

/// What came of an answer's `tell` and `open`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnScreens {
    /// The app's open windows were given its word.
    pub told: bool,
    /// Its page is on a screen; false, no panel and no window is open to show it. None: it asked for no page, or has none.
    pub page: Option<bool>,
}

/// Whether an app has a page to bring up: a section its panel code draws, or an HTML window with a screen.
pub fn has_one(manifest: &Manifest) -> bool {
    let panel = manifest.contributes.panel.as_ref();
    let sections = panel.and_then(|panel| panel.get("sections")).and_then(Value::as_array);
    sections.is_some_and(|sections| !sections.is_empty()) || manifest.window().is_some_and(|window| window.screen)
}

/// Reads `open` of an answer; none — the app asks for nothing, or not in a form there is.
pub fn asked(plugin: &str, answer: &Map<String, Value>) -> Option<Asked> {
    let open = answer.get("open")?;
    if open != &Value::Bool(true) && !open.is_object() {
        return None;
    }
    let field = |key: &str| open.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty());
    let mut place = format!("app:{plugin}");
    // An item stands on a tab: without one, or with one that is no name, the page opens as it opens by itself.
    for part in [field("tab"), field("item")] {
        let Some(part) = part.filter(|part| is_name(part)) else { break };
        place.push('/');
        place.push_str(part);
    }
    Some(Asked { place, say: field("say").map(|say| say.chars().take(1000).collect()) })
}

/// Reads `tell` of an answer: the word for the app's open windows. None — there is none, or it is no name.
pub fn told(answer: &Map<String, Value>) -> Option<&str> {
    let word = answer.get("tell")?.as_str()?;
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.:".contains(letter);
    (!word.is_empty() && word.len() <= WORD_MAX && word.chars().all(plain)).then_some(word)
}

/// A place's name as an address holds it: letters and digits of any language, `-`, `_` and `.`.
fn is_name(part: &str) -> bool {
    part.chars().count() <= NAME_MAX && part.chars().all(|letter| letter.is_alphanumeric() || "-_.".contains(letter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(answer: Value) -> Option<Asked> {
        asked("p-0123456789ab", answer.as_object().unwrap())
    }

    #[test]
    fn an_answer_asks_for_the_app_s_page_and_a_place_in_it() {
        assert_eq!(read(json!({ "say": "Готово" })), None);
        assert_eq!(read(json!({ "open": false })), None);
        assert_eq!(read(json!({ "open": "watch" })), None, "no such form");
        let page = |place: &str| Some(Asked { place: place.into(), say: None });
        assert_eq!(read(json!({ "open": true })), page("app:p-0123456789ab"));
        assert_eq!(read(json!({ "open": {} })), page("app:p-0123456789ab"));
        assert_eq!(read(json!({ "open": { "tab": "watch", "item": "x-01" } })), page("app:p-0123456789ab/watch/x-01"));
        assert_eq!(
            read(json!({ "open": { "tab": "watch", "say": " Открываю. " } })),
            Some(Asked { place: "app:p-0123456789ab/watch".into(), say: Some("Открываю.".into()) })
        );
    }

    #[test]
    fn a_word_for_the_windows_is_a_name_and_not_a_sentence() {
        let word = |answer: Value| told(answer.as_object().unwrap()).map(str::to_string);
        assert_eq!(word(json!({ "say": "Пауза." })), None);
        assert_eq!(word(json!({ "tell": "pause:k3x9" })), Some("pause:k3x9".into()));
        assert_eq!(word(json!({ "tell": "" })), None);
        assert_eq!(word(json!({ "tell": { "what": "pause" } })), None);
        assert_eq!(word(json!({ "tell": "позвони маме" })), None, "what a person said has no place there");
        assert_eq!(word(json!({ "tell": "a".repeat(81) })), None);
    }

    #[test]
    fn a_name_that_would_lead_elsewhere_is_left_out() {
        let page = Some(Asked { place: "app:p-0123456789ab".into(), say: None });
        assert_eq!(read(json!({ "open": { "item": "x-01" } })), page, "an item without a tab");
        assert_eq!(read(json!({ "open": { "tab": "../settings", "item": "x" } })), page);
        assert_eq!(read(json!({ "open": { "tab": "a".repeat(200) } })), page);
    }
}
