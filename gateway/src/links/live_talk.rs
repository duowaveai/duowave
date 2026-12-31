//! The live model the home turned on, for the calls of a device (docs/plans/audio-providers.md, stage 4;
//! docs/plans/phone-live-voice.md): it hears and speaks, DuoWave thinks. The computer's own ear and every phone's take the
//! same one, by the same setting; only the dangerous questions are each device's own.

use std::sync::{Arc, Weak};

use crate::app::App;
use crate::channel::{LiveTalk, LiveTalks};
use crate::speech::services::live::{Exchange, Start, Talk};

/// The home's live model for the calls of `device`.
pub fn of(app: &Arc<App>, device: &str) -> Arc<dyn LiveTalks> {
    Arc::new(HomeLive { app: Arc::downgrade(app), device: device.to_string() })
}

struct HomeLive {
    app: Weak<App>,
    device: String,
}

impl LiveTalks for HomeLive {
    fn ready(&self) -> bool {
        self.app.upgrade().is_some_and(|app| app.cloud_speech.live().is_some())
    }

    fn open(&self, _person: Option<&str>, before: Vec<Exchange>) -> Option<LiveTalk> {
        let app = self.app.upgrade()?;
        let model = app.cloud_speech.live()?;
        // Whom it speaks as here, and in which language.
        let start =
            Start { character: app.personas.character_on_computer(), language: app.personas.home_language(), before };
        Some(LiveTalk {
            service: model.service,
            title: model.title,
            model: model.model,
            talk: Talk::with(model.talks, crate::utils::http::client(), start),
        })
    }

    fn went(&self, service: &'static str, why: Option<&str>) -> Option<String> {
        self.app.upgrade()?.cloud_speech.live_went(service, why)
    }

    /// Of the questions asked on this device. The hub of a Турбо takes no voice from here for a yes to them anyway.
    fn own_ear(&self) -> bool {
        self.app.upgrade().is_some_and(|app| app.talk.risky_on(&self.device).is_some())
    }
}
