//! When a person last chose this computer's hearing model and its voice (`COMPUTER_CHOICES`, docs/plans/hub-and-devices.md,
//! stage 4): in its own panel, or from the hub of its home (home_server/computer.rs). A choice the hub kept while this
//! computer was away comes with how long ago it was made, and gives way to a later one made here. A voice chosen by a
//! person also stays when the home names the same character again (home_server/serve.rs, `character`).

use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::settings::definitions::COMPUTER_CHOICES;
use crate::settings::SettingsService;

pub const HEARING: &str = "hearing";
pub const VOICE: &str = "voice";

/// The moment a choice made this long ago was made at, by this computer's own clock.
pub fn made(ago: Duration) -> DateTime<Utc> {
    chrono::TimeDelta::from_std(ago).ok().and_then(|ago| Utc::now().checked_sub_signed(ago)).unwrap_or_default()
}

/// A person chose this part at that moment.
pub fn note(settings: &SettingsService, part: &str, at: DateTime<Utc>) {
    let mut choices = settings.get(&COMPUTER_CHOICES, None).unwrap_or_default();
    choices.insert(part.to_string(), crate::utils::time::iso(at));
    if let Err(error) = settings.set(&COMPUTER_CHOICES, &choices, None) {
        tracing::warn!("models: when the {part} was chosen is not kept: {}", error.message);
    }
}

/// When a person last chose this part.
pub fn at(settings: &SettingsService, part: &str) -> Option<DateTime<Utc>> {
    settings.get(&COMPUTER_CHOICES, None)?.get(part)?.parse().ok()
}

/// A person's choice of this part is over: another character came with its own voice.
pub fn forget(settings: &SettingsService, part: &str) {
    let mut choices = settings.get(&COMPUTER_CHOICES, None).unwrap_or_default();
    if choices.remove(part).is_none() {
        return;
    }
    if let Err(error) = settings.set(&COMPUTER_CHOICES, &choices, None) {
        tracing::warn!("models: when the {part} was chosen is kept: {}", error.message);
    }
}

/// Whether a person chose this part here after that moment.
pub fn later(settings: &SettingsService, part: &str, than: DateTime<Utc>) -> bool {
    at(settings, part).is_some_and(|chosen| chosen > than)
}
