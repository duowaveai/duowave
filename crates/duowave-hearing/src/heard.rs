//! What a recognizer heard.

use serde::{Deserialize, Serialize};

/// What a recognizer heard, with times: the text, the language when it tells one and how it knows it, and each word's
/// start and end in seconds from the audio's start (empty when the engine gives no times).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    pub text: String,
    pub language: Option<String>,
    /// How the recognizer knows `language`: only a `Detected` one was heard (layer 6 of
    /// docs/plans/continuous-talk-b9-fixes.md: a language it was told, reported as heard, made every phrase English
    /// after the home's language was switched). None with a language: as an older recognizer wrote it, told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_by: Option<LanguageBy>,
    pub words: Vec<HeardWord>,
}

/// How a recognizer knows the language of what it heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageBy {
    /// The engine detected it in the sound.
    Detected,
    /// It was told it (a setting, the household's language): the text is in it most likely, nothing was heard.
    Told,
    /// The model knows this language only: it writes in it, whatever was said.
    Model,
}

impl Heard {
    /// The language heard in the sound: none when it was told one, or the model knows one only.
    pub fn detected(&self) -> Option<&str> {
        self.language.as_deref().filter(|_| self.language_by == Some(LanguageBy::Detected))
    }

    /// The language of a model that knows one only.
    pub fn model_language(&self) -> Option<&str> {
        self.language.as_deref().filter(|_| self.language_by == Some(LanguageBy::Model))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeardWord {
    pub word: String,
    pub start: f64,
    pub end: f64,
}
