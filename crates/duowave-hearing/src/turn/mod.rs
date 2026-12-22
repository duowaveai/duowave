//! Whether a person finished their turn, read from the sound itself: Smart Turn v3.2 (pipecat-ai, BSD-2-Clause, an
//! 8 MB int8 ONNX model on a Whisper Tiny encoder, 23 languages) on ONNX Runtime (feature `silero`, as Silero VAD).
//! It hears the last 8 s of the turn and answers how likely the turn is whole: a falling voice, a finished thought, as
//! opposed to «я хочу пойти в…» with a pause in it. The words are not needed, and nor is the language.
//!
//! - [`features`]: the sound as the model hears it, Whisper's log-mel features;
//! - [`smart_turn`]: the model itself.

pub mod features;
#[cfg(feature = "silero")]
pub mod smart_turn;
