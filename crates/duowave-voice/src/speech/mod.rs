//! Speech: the station's Ogg/Opus in, the end of the command and its text out (gain, VAD, the endpointer,
//! recognition), and our own synthesis back (an OpenAI-compatible /audio/speech).

pub mod asr;
pub mod audio;
pub mod cloud_speech;
pub mod interim_recognition;
pub mod speech_pipeline;
pub mod speech_service;
pub mod test_audio;
pub mod tts;
pub mod voice_service;
pub mod wake_word_gains;

use std::sync::Arc;

// The VAD and the end of speech are the hearing core's (crates/duowave-hearing).
pub use duowave_hearing::{endpoint, turn, vad, voices};
pub use speech_service::{Recognition, SpeechService, SpeechStatus};
pub use voice_service::VoiceService;

crate::route_needs!(Arc<cloud_speech::CloudSpeech>, Arc<SpeechService>, Arc<crate::settings::SettingsService>);
