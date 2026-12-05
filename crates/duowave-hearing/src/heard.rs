//! What a recognizer heard.

use serde::{Deserialize, Serialize};

/// What a recognizer heard, with times: the text, the language when it tells one, and each word's start and end in
/// seconds from the audio's start (empty when the engine gives no times).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    pub text: String,
    pub language: Option<String>,
    pub words: Vec<HeardWord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeardWord {
    pub word: String,
    pub start: f64,
    pub end: f64,
}
