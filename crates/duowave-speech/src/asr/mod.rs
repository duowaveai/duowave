//! Recognition by an OpenAI-compatible /audio/transcriptions or by a service with a form of its own, and the command out
//! of what was heard. The computer's own engine is the hearing core's.

use std::path::PathBuf;

pub mod by_service;
pub mod openai_transcriber;
pub mod speech_recognizer;
pub mod transcript;

/// What a recognizer heard, with times: the hearing core's (crates/duowave-hearing).
pub use duowave_hearing::heard::{Heard, HeardWord, LanguageBy};

/// What a recognizer is set up with.
#[derive(Debug, Clone)]
pub struct AsrConfig {
    /// openai (any OpenAI-compatible /audio/transcriptions), local (this computer's own engine) or none.
    pub enabled: bool,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    /// ASR_LANGUAGE as the .env sets it: unset (None) — the household's language; blank — none, the model hears
    /// which for itself; a code — always that one ([`wanted_language`]).
    pub language: Option<String>,
    pub prompt: Option<String>,
    pub timeout_ms: u64,
    pub wake_words: Vec<String>,
    /// Recognition on this computer itself (the hearing core's); None: the server at `base_url` recognises.
    pub local: Option<LocalAsrConfig>,
}

#[cfg(test)]
impl AsrConfig {
    pub(crate) fn for_tests(base_url: &str) -> AsrConfig {
        AsrConfig {
            enabled: true,
            base_url: base_url.to_string(),
            api_key: None,
            model: "gigaam-v3".into(),
            language: None,
            prompt: None,
            timeout_ms: 8000,
            wake_words: vec![],
            local: None,
        }
    }
}

/// ASR_PROVIDER=local: GigaAM, Parakeet or Whisper as GGUF in a worker of this program (a build with local-asr).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAsrConfig {
    /// ASR_LOCAL_DIR, else DATA_DIR/speech: the models and the worker's log.
    pub dir: PathBuf,
    /// ASR_MODELS_MIRROR: a folder of the model files by name, asked before Hugging Face.
    pub mirror: Option<String>,
    /// ASR_LOCAL_GPU=0 keeps recognition on the processor.
    pub gpu: bool,
}

/// The language to recognise in: ASR_LANGUAGE when the .env sets it (blank — none: the model hears which for itself),
/// else the household's language ([`crate::program::Program::household`]), else none.
pub fn wanted_language(configured: Option<&str>, household: Option<String>) -> Option<String> {
    duowave_hearing::language::wanted(configured, household)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_env_s_language_comes_first_a_blank_one_is_none_and_unset_is_the_household_s() {
        assert_eq!(wanted_language(None, Some("en".into())).as_deref(), Some("en"));
        assert_eq!(wanted_language(None, None), None);
        assert_eq!(wanted_language(Some("ru"), Some("en".into())).as_deref(), Some("ru"));
        assert_eq!(wanted_language(Some(" en-GB "), Some("ru".into())).as_deref(), Some("en"));
        assert_eq!(wanted_language(Some(""), Some("en".into())), None);
    }
}
