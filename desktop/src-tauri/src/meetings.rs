//! Call notes' ears (docs/plans/hearing-core-and-apps.md, stage 3): the gateway records a meeting and writes it down
//! (crates/duowave-pc/src/meetings); this app gives it the microphone and what the computer plays, both from the
//! hearing core's `duowave-capture`, and the system's file manager for a meeting's folder.
//!
//! The microphone is the person at this computer («Вы»); what the computer plays is everyone else in the call
//! («Собеседники»). On a Mac what it plays is recorded through Core Audio's process taps, from macOS 14.6 (build.rs
//! links them weakly); below that, and on Linux, a meeting records the microphone alone.

use std::path::Path;
use std::sync::Arc;

use duowave::computer::meetings::port::{Frames, MeetingsPort, Microphone, Recording, Who};
use duowave_capture::{Choice, SystemSound, Track};

pub struct AppMeetings;

impl AppMeetings {
    pub fn new() -> Arc<AppMeetings> {
        Arc::new(AppMeetings)
    }
}

/// Whose a track is.
fn who(track: Track) -> Who {
    match track {
        Track::Microphone => Who::You,
        Track::System => Who::Others,
    }
}

/// An open recording: dropping it closes the microphone and the system's sound.
struct Open(duowave_capture::Recording);

impl Recording for Open {
    fn microphone(&self) -> String {
        self.0.device().name.clone()
    }

    fn fell_back(&self) -> bool {
        self.0.fell_back()
    }

    fn system_sound(&self) -> bool {
        self.0.system_sound()
    }

    fn without_system_sound(&self) -> Option<String> {
        self.0.without_system_sound().map(ToString::to_string)
    }

    fn failed(&self) -> Option<(Who, String)> {
        self.0.failed().map(|(track, why)| (who(track), why.to_string()))
    }
}

impl MeetingsPort for AppMeetings {
    fn system_sound(&self) -> Result<(), String> {
        SystemSound::check()
    }

    fn record(
        &self,
        microphone: Option<&str>,
        system_sound: bool,
        mut frames: Frames,
    ) -> Result<Box<dyn Recording>, String> {
        let choice = match microphone {
            Some(id) => Choice::Named(id.to_string()),
            None => Choice::Automatic,
        };
        // The sink runs on the audio threads: `frames` hands the frame to the meeting's own thread and returns.
        let open = duowave_capture::Recording::open(&choice, system_sound, move |track, frame| {
            frames(who(track), &frame.pcm, frame.at)
        })
        .map_err(|error| error.to_string())?;
        Ok(Box::new(Open(open)))
    }

    fn microphones(&self) -> Vec<Microphone> {
        crate::dictation::microphones()
    }

    fn reveal(&self, folder: &Path) -> Result<(), String> {
        tauri_plugin_opener::reveal_item_in_dir(folder).map_err(|error| error.to_string())
    }
}
