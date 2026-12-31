//! What DuoWave hands the speech core (crates/duowave-speech): the shared HTTP client, the household's language, how a
//! text's language is told, and what counts as home.

use std::sync::Arc;

pub use duowave_speech::program::Program;
use duowave_speech::services::cards::{word_by, Note};

use crate::operations::networks::is_local_url;

/// The program around every voice and recognizer of the home.
pub fn program() -> Program {
    with_client(crate::utils::http::client())
}

/// The same over an HTTP client of its own: a helper's voice and hearing follow no redirect.
pub fn with_client(http: reqwest::Client) -> Program {
    Program {
        http,
        household: Arc::new(crate::locale::text::household_now),
        language_of: Arc::new(|text| crate::locale::of_phrase(None, None, text)),
        at_home: Arc::new(|url| is_local_url(Some(url))),
    }
}

/// The services' notes in the household's language; the core has them in English.
pub fn word_the_notes() {
    word_by(|note| match note {
        Note::GeminiFreeLevel => crate::tr!(services::gemini_free_level),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::services::cards::CARDS;

    #[test]
    fn the_core_is_told_what_is_home_and_in_which_language_a_text_is() {
        let program = program();
        for url in ["http://127.0.0.1:8091/v1", "http://192.168.1.5:9000/v1"] {
            assert!((program.at_home)(url), "{url}");
        }
        assert!(!(program.at_home)("https://api.openai.com/v1"));
        assert_eq!((program.language_of)("Привет, как дела?"), "ru");
    }

    #[test]
    fn a_services_note_is_in_the_catalogs_words() {
        word_the_notes();
        let notes: Vec<String> = CARDS.iter().filter_map(|card| card.note).map(|note| note()).collect();
        assert_eq!(notes, [crate::tr!(services::gemini_free_level)]);
    }
}
