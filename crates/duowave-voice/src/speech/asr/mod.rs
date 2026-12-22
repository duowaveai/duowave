//! Recognition: an OpenAI-compatible /audio/transcriptions, or the computer's own engine (local/), and the command
//! out of what it heard.

pub mod openai_transcriber;
pub mod speech_recognizer;
pub mod transcript;

/// What a recognizer heard, with times: the hearing core's (crates/duowave-hearing).
pub use duowave_hearing::heard::{Heard, HeardWord, LanguageBy};

/// The language to recognise in: ASR_LANGUAGE when the .env sets it (blank — none: the model hears which for itself),
/// else the household's language (`crate::locale`), else none.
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
