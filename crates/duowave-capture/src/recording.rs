//! Both tracks at once: the microphone and what the computer plays, timed on one clock.
//!
//! The frames of both come to one sink with their [`Track`]; the program cuts them into common windows on a thread of
//! its own ([`crate::alignment::Alignment`]), not in the sink.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::devices::{Choice, InputDevice};
use crate::failure::CaptureError;
use crate::microphone::Microphone;
use crate::system_sound::SystemSound;
use crate::tracks::{Frame, Track};

/// A microphone and, where it could be opened, what the computer plays. Dropping it closes both.
pub struct Recording {
    microphone: Microphone,
    system: Option<Result<SystemSound, CaptureError>>,
    started: Instant,
}

// The handles hold their streams and may move between threads: cpal 0.18's streams are Send on every system, and so
// is a Mac's own tap (system_sound/tap.rs).
const _: () = {
    const fn send<T: Send>() {}
    send::<Microphone>();
    send::<SystemSound>();
    send::<Recording>();
};

impl Recording {
    /// Opens the microphone `choice` means and, with `system_sound`, what the computer plays, both timed from this
    /// moment. Every frame goes to `sink` with its track.
    ///
    /// `sink` runs on the audio threads of both, which take turns at it: it must return at once, as
    /// [`Microphone::open`] says. The microphone is a must; what the computer plays is left out when it cannot be
    /// recorded here, and [`Recording::without_system_sound`] tells why.
    pub fn open<S>(choice: &Choice, system_sound: bool, sink: S) -> Result<Recording, CaptureError>
    where
        S: FnMut(Track, Frame) + Send + 'static,
    {
        let started = Instant::now();
        let sink = Arc::new(Mutex::new(sink));
        let to = |track: Track| {
            let sink = Arc::clone(&sink);
            move |frame: Frame| {
                let mut sink = sink.lock().unwrap_or_else(PoisonError::into_inner);
                (*sink)(track, frame);
            }
        };
        let microphone = Microphone::open_at(choice, started, to(Track::Microphone))?;
        let system = system_sound.then(|| SystemSound::open_at(started, to(Track::System)));
        if let Some(Err(why)) = &system {
            tracing::info!(target: "capture", "recording without the system's sound: {why}");
        }
        Ok(Recording { microphone, system, started })
    }

    /// The microphone that hears.
    pub fn device(&self) -> &InputDevice {
        self.microphone.device()
    }

    /// A microphone was chosen by name and is not there: the automatic one hears instead.
    pub fn fell_back(&self) -> bool {
        self.microphone.fell_back()
    }

    /// Whether what the computer plays is recorded.
    pub fn system_sound(&self) -> bool {
        matches!(self.system, Some(Ok(_)))
    }

    /// Why what the computer plays is not recorded although it was asked for: this system cannot (Linux, macOS before
    /// 14.6), or the system's sound would not open.
    pub fn without_system_sound(&self) -> Option<&CaptureError> {
        match &self.system {
            Some(Err(why)) => Some(why),
            _ => None,
        }
    }

    /// Zero on both tracks' clock.
    pub fn started(&self) -> Instant {
        self.started
    }

    /// A track whose stream stopped, and why: the microphone first. A stopped microphone ends the recording; a stopped
    /// system sound only its track.
    pub fn failed(&self) -> Option<(Track, CaptureError)> {
        let system = || match &self.system {
            Some(Ok(system)) => system.failed().map(|why| (Track::System, why)),
            _ => None,
        };
        self.microphone.failed().map(|why| (Track::Microphone, why)).or_else(system)
    }
}
