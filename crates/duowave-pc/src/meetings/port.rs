//! What the desktop app gives call notes: the ears. The gateway knows what to do with a meeting's sound; the app has
//! the microphone and what the computer plays (`duowave-capture`), and the system's file manager. Set once when the app
//! starts, as dictation's port is. A gateway without it (Docker, a server, the station) records no meetings, and the
//! routes say so.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub use duowave_meetings::transcript::Who;

pub use crate::dictation::port::Microphone;

/// Where a recording's frames go: the track, 16 kHz mono samples, and the first sample's time from the recording's
/// start. It runs on the system's audio threads: it hands the frame over and returns at once.
pub type Frames = Box<dyn FnMut(Who, &[i16], Duration) + Send>;

/// An open recording: dropping it closes the microphone and stops recording what the computer plays.
pub trait Recording: Send {
    /// The microphone that hears, as the system names it.
    fn microphone(&self) -> String;
    /// A chosen microphone was not there, and the automatic one hears instead.
    fn fell_back(&self) -> bool;
    /// What the computer plays is recorded too.
    fn system_sound(&self) -> bool;
    /// Why what the computer plays is not recorded, when it was asked for.
    fn without_system_sound(&self) -> Option<String>;
    /// A track stopped on its own (a microphone unplugged): which one and why.
    fn failed(&self) -> Option<(Who, String)>;
}

pub trait MeetingsPort: Send + Sync {
    /// Whether this computer can record what it plays: Err says why not (macOS before 14.6, Linux).
    fn system_sound(&self) -> Result<(), String>;
    /// Opens the microphone (None: the automatic one) and, with `system_sound`, what the computer plays; their frames
    /// go to `frames` until the handle drops.
    fn record(
        &self,
        microphone: Option<&str>,
        system_sound: bool,
        frames: Frames,
    ) -> Result<Box<dyn Recording>, String>;
    /// This computer's microphones.
    fn microphones(&self) -> Vec<Microphone>;
    /// Shows a meeting's folder in the system's file manager.
    fn reveal(&self, folder: &Path) -> Result<(), String>;
}

static PORT: OnceLock<Arc<dyn MeetingsPort>> = OnceLock::new();

/// The app's port, set once when it starts.
pub fn set_port(port: Arc<dyn MeetingsPort>) {
    let _ = PORT.set(port);
}

/// The app's port, when it gave it.
pub fn port() -> Option<Arc<dyn MeetingsPort>> {
    PORT.get().cloned()
}
