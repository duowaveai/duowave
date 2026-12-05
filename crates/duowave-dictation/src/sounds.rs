//! The sounds of a dictation: a short sound when the microphone opens and when it closes, a double beep when the
//! ceiling is near, a low one when nothing went in.
//!
//! The moments ([`Tone`]) and their clips ([`clip`], [`marimba`]) are here for every program, with nothing to build
//! but the files. With the feature `sounds` the core also plays them: the computer's speakers and headphones
//! ([`outputs`], [`play`]), and the computer's own sound muted while the person dictates ([`OutputMute`]).
//!
//! The marimba is Handy's (github.com/cjpais/Handy, MIT, © 2025 CJ Pais), its two files unchanged in `sounds/`; there
//! is no other sound to choose (owner's decision). As made, it is the talk's («Сказать», duowave-ears); the dictation
//! has it a fourth higher and shorter, so the two are told apart (owner, 06.12). The near ceiling and the miss are
//! beeps of our own, since Handy has none for them.

mod clips;
#[cfg(feature = "sounds")]
mod mute;
#[cfg(feature = "sounds")]
mod output;

pub use clips::{clip, marimba, Clip};
#[cfg(feature = "sounds")]
pub use mute::OutputMute;
#[cfg(feature = "sounds")]
pub use output::{outputs, play, OutputDevice};

/// A moment of a dictation that has a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The microphone opened.
    Start,
    /// The microphone closed.
    Stop,
    /// The ceiling is near.
    Soon,
    /// Nothing went in: dropped, not heard, a password field.
    Nothing,
}
