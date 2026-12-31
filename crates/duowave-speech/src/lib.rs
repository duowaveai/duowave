//! DuoWave's speech core: a text said and speech heard by a service or a server outside the program, with no DuoWave
//! floor inside. DuoWave builds on it, and another program takes it from the public repository by tag
//! (docs/plans/voice-engine.md, step 3).
//!
//! - [`tts`]: a phrase said by an OpenAI-compatible `/audio/speech`, the text made sayable for it, ready phrases kept on
//!   disk;
//! - [`asr`]: speech heard by an OpenAI-compatible `/audio/transcriptions`, and the command out of what was heard;
//! - [`services`]: the clouds that hear, speak and talk by themselves, a card for each and a file for one with a form of
//!   its own;
//! - [`audio`]: Ogg/Opus in and out, WAV, levels and the gain, every voice at one loudness;
//! - [`languages`]: the languages by name, a phrase by its letters;
//! - [`program`]: what the program hands in: its HTTP client, the household's language, what is at home, who counts the
//!   calls of a paid plan;
//! - [`test_audio`]: a station's sound made for tests.
//!
//! Recognition on the computer itself, voice activity and the end of speech are the hearing core's (`duowave-hearing`).
//!
//! The core knows no home: which voice speaks, whose key it goes by and what the settings say is the program's. It makes
//! no HTTP client: [`program::Program::http`] uses rustls without a crypto provider of its own, so the program installs
//! one, or hands a preconfigured TLS backend.

pub mod asr;
pub mod audio;
pub mod languages;
pub mod program;
pub mod services;
pub mod test_audio;
pub mod tts;

/// The tests' HTTP client: rustls with ring, the way a program sets it up.
#[cfg(test)]
pub(crate) fn test_http() -> reqwest::Client {
    test_http_builder().build().expect("the tests' HTTP client builds")
}

#[cfg(test)]
pub(crate) fn test_http_builder() -> reqwest::ClientBuilder {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
}

/// What the tests hand in: that client, and the rest as a program that says nothing has it.
#[cfg(test)]
pub(crate) fn test_program() -> program::Program {
    program::Program::new(test_http())
}
