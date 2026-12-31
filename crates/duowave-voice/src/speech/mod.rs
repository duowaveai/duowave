//! Speech: the station's Ogg/Opus in, the end of the command and its text out (gain, VAD, the endpointer,
//! recognition), and our own synthesis back (an OpenAI-compatible /audio/speech, or a service with a form of its own).

pub mod asr;
pub mod cloud_speech;
pub mod interim_recognition;
pub mod program;
pub mod speech_pipeline;
pub mod speech_service;
pub mod tts;
pub mod voice_service;
pub mod wake_word_gains;

use std::sync::Arc;

// The VAD, the end of speech and what hears a phrase while it is said are the hearing core's (crates/duowave-hearing).
pub use duowave_hearing::{endpoint, heard, line, turn, vad, voices};
// The services, the audio and its codecs are the speech core's (crates/duowave-speech); asr and tts are its too, with
// what DuoWave hands them already in.
pub use duowave_speech::{audio, services, test_audio};
pub use speech_service::{Recognition, SpeechService, SpeechStatus};
pub use voice_service::VoiceService;

crate::route_needs!(Arc<cloud_speech::CloudSpeech>, Arc<SpeechService>, Arc<crate::settings::SettingsService>);
