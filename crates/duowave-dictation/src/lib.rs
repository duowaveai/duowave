//! The dictation heart of DuoWave's hearing core, with no interface (docs/plans/hearing-core-and-apps.md,
//! «duowave-dictation»; how DuoWave's own dictation behaves: docs/plans/dictation.md). DuoWave builds on it, and so
//! does the dictation program, which takes it from the public repository by tag.
//!
//! - [`gesture`]: what the dictation key's presses mean: hold to dictate, two taps or a short press for hands-free,
//!   Esc and shortcuts cancel;
//! - [`talk`]: what a modifier alone means as the talk key: a tap is the call, a hold the walkie-talkie;
//! - [`pieces`]: the sound cut into pieces on pauses, so each is recognized while the person still talks;
//! - [`joining`]: the recognized pieces joined into one text, with the language pack's commands and filler words;
//! - [`session`]: one dictation from the first sound to the text, with events for the program's interface;
//! - [`field`]: what is under the cursor, and where the text goes;
//! - [`sounds`]: the moments that have a sound and their clips (Handy's marimba, our beeps); with the feature `sounds`,
//!   played on any speakers or headphones, and the computer's sound muted while the person dictates;
//! - [`keyboard`] (feature `keys`): the dictation key from any program;
//! - [`insertion`] (feature `insert`): the text put where the cursor is.
//!
//! The program owns what a person sees: the key's default, the windows, the words, and when a sound plays. Recognition comes in
//! as a [`duowave_hearing::recognizer::Recognizer`], voice activity as a [`duowave_hearing::vad::vad_engine::VadEngine`].

pub mod field;
pub mod gesture;
#[cfg(feature = "insert")]
pub mod insertion;
pub mod joining;
#[cfg(feature = "keys")]
pub mod keyboard;
pub mod pieces;
pub mod session;
pub mod sounds;
pub mod talk;
