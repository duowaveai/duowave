//! Echo: a loudspeaker's sound taken out of a microphone's (docs/plans/echo-canceller.md). One trait, [`EchoCanceller`],
//! for the computer's own ear and for the call notes, and behind it (feature `echo`):
//!
//! - [`SoftwareEcho`]: WebRTC's AEC3 in pure Rust, the crate sonora;
//! - [`own`]: the computer's own voice taken out of its ear, where the system does not do it: what is played and what is
//!   heard lined up in time, on a thread of its own;
//! - [`seen`]: whether our sound reaches the microphone at all. In headphones it does not, and there a canceller would
//!   only take from the person's words.

#[cfg(feature = "echo")]
pub mod own;
#[cfg(feature = "echo")]
pub mod seen;
#[cfg(feature = "echo")]
mod software;

#[cfg(feature = "echo")]
pub use own::OwnEcho;
#[cfg(feature = "echo")]
pub use software::SoftwareEcho;

/// Takes what the computer plays out of the microphone's sound. It is fed frames of 16 kHz mono in turn: what the computer
/// played during a frame ([`EchoCanceller::reference`]), then the microphone's frame of the same moment
/// ([`EchoCanceller::cancel`]). The echo reaches the microphone later than its reference (the speakers, the room);
/// finding that delay is the canceller's own work, as AEC3 does. It must never come before its reference.
pub trait EchoCanceller: Send {
    /// The frames' length in samples: AEC3 works in 10 ms.
    fn frame(&self) -> usize {
        160
    }

    /// What the computer played during the next frame.
    fn reference(&mut self, system: &[i16]);

    /// The microphone's frame of the same moment; the echo is taken out in place.
    fn cancel(&mut self, microphone: &mut [i16]);
}

/// No canceller: the microphone's sound as it is.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEcho;

impl EchoCanceller for NoEcho {
    fn reference(&mut self, _system: &[i16]) {}

    fn cancel(&mut self, _microphone: &mut [i16]) {}
}
