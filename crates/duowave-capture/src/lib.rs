//! Sound in for DuoWave's hearing core (docs/plans/hearing-core-and-apps.md, «duowave-capture»): the microphone and
//! what the computer plays, as 16 kHz mono frames timed on one clock. The microphone comes through cpal; what the
//! computer plays through cpal's loopback on Windows and a Core Audio process tap of this crate's own on a Mac.
//! DuoWave's dictation takes its microphone from here, and so do the dictation and call-notes programs.
//!
//! - [`devices`]: the computer's microphones, and the one a [`Choice`] means;
//! - [`microphone`]: one microphone as timed frames;
//! - [`system_sound`]: what the computer plays, where the system lets it be recorded;
//! - [`recording`]: both at once, as two [`Track`]s on one clock;
//! - [`alignment`]: the two tracks cut into common windows, for the echo canceller and the mix;
//! - [`resampler`]: any device's rate brought to 16 kHz;
//! - [`tracks`]: the frames, the tracks and the clock that times them;
//! - [`failure`]: what can go wrong.
//!
//! # The audio thread
//!
//! A sink given to [`Microphone::open`], [`SystemSound::open`] or [`Recording::open`] runs on the system's audio
//! thread, once for every device buffer. It must return at once and never wait: no lock another thread holds for
//! long, no disk, no network, no blocking send. It hands the frame over (a `try_send`, a lock-free queue) and returns;
//! a slow sink makes the system drop sound.
//!
//! A stream lives as long as its handle: dropping the handle closes the device. The handles may move between threads,
//! as cpal 0.18's streams are Send on every system, and so is a Mac's own tap.
//!
//! # What is tested here
//!
//! The parts that need no device: resampling, mixing channels down, the sample formats, the automatic choice, the
//! clock, the placing of a stream's times, the alignment, the Mac's version gate, and on a Mac the tap's description
//! and the aggregate device's (both only made as descriptions, never given to Core Audio). Opening a microphone or the
//! system's sound, and listing devices, need a real machine; no test here does either.
//!
//! # Older macOS
//!
//! Core Audio's process taps came in macOS 14.2, and both cpal 0.18 and [`system_sound`] call them, so a program
//! linked as it is will not start on an older Mac: the system's loader misses those functions. A program that is to
//! start on macOS 13.5 to 14.1 links Core Audio weakly, in its own build.rs:
//!
//! ```text
//! if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
//!     println!("cargo:rustc-link-arg=-Wl,-weak_framework,CoreAudio");
//! }
//! ```
//!
//! The missing functions are then null there, and nothing calls them: [`SystemSound::supported`] is false before
//! macOS 14.6, and the tap is opened only after that check.

pub mod alignment;
pub mod devices;
pub mod failure;
mod intake;
pub mod microphone;
pub mod recording;
pub mod resampler;
mod samples;
pub mod system_sound;
pub mod tracks;

pub use alignment::Alignment;
pub use alignment::Window;
pub use devices::choose;
pub use devices::input_devices;
pub use devices::Choice;
pub use devices::InputDevice;
pub use failure::CaptureError;
pub use microphone::Microphone;
pub use recording::Recording;
pub use resampler::Resampler;
pub use system_sound::SystemSound;
pub use tracks::Frame;
pub use tracks::Track;
pub use tracks::SAMPLE_RATE;
