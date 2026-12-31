//! The computer's own player as its voice channel uses it (docs/plans/radio-and-package-languages.md, A5): its music goes
//! quieter while the computer listens and speaks, its keys are the computer's hands while it holds something, and a hand
//! sent to the computer is done there. The player itself is the skills', a floor above (skills/media/here.rs).

use serde_json::Value;

pub trait ComputerPlayer: Send + Sync {
    /// The computer listens, thinks or speaks: the music goes quieter, and back after.
    fn duck(&self, on: bool);
    /// Something of ours sounds or stands paused on it: its playback and its volume are hands (`hands::computer`).
    fn holds(&self) -> bool;
    /// A hand sent to `device`, if it is a command of this player: done, or why not. None — not one of its commands, or
    /// not its device.
    fn hand(&self, device: &str, args: &Value) -> Option<Result<(), String>>;
}

/// No player: a channel without one, in tests.
#[cfg(any(test, feature = "testing"))]
pub struct NoPlayer;

#[cfg(any(test, feature = "testing"))]
impl ComputerPlayer for NoPlayer {
    fn duck(&self, _on: bool) {}

    fn holds(&self) -> bool {
        false
    }

    fn hand(&self, _device: &str, _args: &Value) -> Option<Result<(), String>> {
        None
    }
}
