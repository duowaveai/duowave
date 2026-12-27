//! Words that are only said (docs/plugins/AUTHORING.md, «Личные слова»): what somebody wrote to a person of the home,
//! read aloud by an app. Nothing keeps them. The talk's history and the memory, the request journal and the event log,
//! the gateway's log, a station's session journal and every screen get `instead` in their place.

use serde::{Deserialize, Serialize};

/// A picture beside private words (docs/plans/show-in-chat.md, section 6a): held in memory for a while, never on the disk
/// (`talk/given.rs`, `hold_private`). Its id goes to the screen that asked and to nobody else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    /// `g-` and 12 hex digits.
    pub id: String,
    pub name: String,
    pub size: u64,
    pub wide: u32,
    pub high: u32,
    /// The app, for people.
    pub from: Option<String>,
    pub at: u64,
    /// When it goes, ms since the epoch.
    pub until: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Private {
    /// The line that stands for the words: whose they are, never what they say.
    pub instead: String,
    /// Only a voice of the home may say them: a cloud's would get the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
    /// The pictures the words came with. Nothing writes them down.
    #[serde(skip)]
    pub things: Vec<Thing>,
}

impl Private {
    /// An app's own mark: `true`, or `"home"` for a voice of the home alone, or an object that says the same in fields
    /// (`{"home": true}`) and may let the talk's model read them (`model_may_read`). Anything else is no mark.
    pub fn of(mark: Option<&serde_json::Value>, instead: impl FnOnce() -> String) -> Option<Private> {
        let home = match mark? {
            serde_json::Value::Bool(true) => false,
            serde_json::Value::String(only) if only == "home" => true,
            serde_json::Value::Object(fields) => fields.get("home") == Some(&serde_json::Value::Bool(true)),
            _ => return None,
        };
        Some(Private { instead: instead(), home, things: Vec::new() })
    }
}

/// `{"model": true}`: the model of the home's own talk may read the words, for the answer it gives now. All it says in
/// that answer is as private as they are: the history, the memory, the journals and every screen but the one the
/// question was typed on have the line in its place. A model whose talk somebody else keeps (an agent's, another
/// app's) gets the line alone, as of any private words.
pub fn model_may_read(mark: Option<&serde_json::Value>) -> bool {
    mark.and_then(|mark| mark.get("model")) == Some(&serde_json::Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_app_marks_its_words_private_and_may_keep_them_from_the_clouds() {
        let of = |mark: serde_json::Value| Private::of(Some(&mark), || "A letter.".into());
        assert_eq!(of(json!(true)), Some(Private { instead: "A letter.".into(), ..Private::default() }));
        assert_eq!(of(json!("home")), Some(Private { instead: "A letter.".into(), home: true, ..Private::default() }));
        for none in [json!(false), json!(null), json!("yes"), json!(1)] {
            assert_eq!(of(none.clone()), None, "{none}");
        }
        assert_eq!(Private::of(None, || "A letter.".into()), None);
    }

    #[test]
    fn a_model_reads_them_only_where_the_app_says_so_in_a_field() {
        let of = |mark: serde_json::Value| Private::of(Some(&mark), || "A letter.".into()).map(|private| private.home);
        // Any object is a mark: a field nobody knows never lets the words out.
        assert_eq!(of(json!({})), Some(false));
        assert_eq!(of(json!({ "model": true, "home": true })), Some(true));
        assert!(model_may_read(Some(&json!({ "model": true }))));
        for closed in [json!(true), json!("home"), json!({}), json!({ "model": "yes" }), json!({ "home": true })] {
            assert!(!model_may_read(Some(&closed)), "{closed}");
        }
        assert!(!model_may_read(None));
    }
}
