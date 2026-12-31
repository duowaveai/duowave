//! DuoWave's hearing core: what turns sound into text on the person's own computer, with no DuoWave floor inside.
//! DuoWave builds on it, and so do the dictation and call-notes programs, which take it from the public repository by
//! tag (docs/plans/hearing-core-and-apps.md).
//!
//! - [`local`]: recognition in a worker process of the program (GigaAM, Parakeet and Whisper as GGUF through
//!   transcribe.cpp): the models' catalog, their download, the worker and the supervisor that keeps it serving;
//! - [`edition`]: what a program offers (its languages, its own choice of models) and where its data comes from;
//! - [`packs`]: the language packs, dictation's spoken commands and filler words for each language;
//! - [`sources`], [`signed`]: the catalog and the packs refreshed from the program's server, signed by its keys;
//! - [`vad`]: voice activity detection, Silero on ONNX Runtime (feature `silero`) or the energy VAD;
//! - [`endpoint`]: where speech ends;
//! - [`echo`]: the computer's own voice taken out of its microphone (AEC3, feature `echo`);
//! - [`turn`]: whether a person finished their turn, read from the sound (Smart Turn, feature `silero`);
//! - [`voices`]: whose voice a phrase was said in, the same person's or another's (ReDimNet, feature `voices`);
//! - [`audio`]: the sound the core works with (16 kHz mono);
//! - [`level`]: how loud a sound is;
//! - [`heard`]: what a recognizer heard, the text with its language and each word's time;
//! - [`language`]: language tags as the models' lists keep them;
//! - [`says`]: what hearing tells a person, as data the program words in its own language;
//! - [`recognizer`]: the [`recognizer::Recognizer`] a program hands its parts (this computer's worker, or a cloud of
//!   the program's own).
//! - [`line`]: a recognizer's open line, which hears a phrase while it is said.
//!
//! The core holds no language of its own. Every text a person may see comes out as a [`says::Say`], and the program
//! words it ([`says::Wording`]; English when it gives none).
//!
//! The models come with the program's own HTTP client ([`local::supervisor::LocalAsrOptions::http`]). The client uses
//! rustls without a crypto provider of its own: the program installs one, or hands a preconfigured TLS backend.

pub mod audio;
pub mod echo;
pub mod edition;
pub mod endpoint;
pub mod heard;
pub mod language;
pub mod level;
pub mod line;
pub mod local;
pub mod packs;
pub mod recognizer;
pub mod says;
pub mod signed;
pub mod sources;
pub mod turn;
pub mod vad;
pub mod voices;

pub use audio::SAMPLE_RATE;

/// The tests' HTTP client: rustls with ring, the way a program sets it up.
#[cfg(test)]
pub(crate) fn test_http() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder().build().expect("the tests' HTTP client builds")
}
