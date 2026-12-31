//! `speech.changed`: another one hears, speaks or holds the live talk, or somebody else can now, wherever it was changed.
//! The panels and the phones read the list again on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::core::events::{EventBus, GatewayEvent};
use crate::helpers::Helpers;
use crate::settings::definitions::{
    ASR_MODEL, AWAY, CLOUD_SPEECH, COMPUTERS_KNOWN, COMPUTERS_WAITING, COMPUTER_SPEECH, DUOWAVE_VOICES, HELPERS,
    HELPERS_CHOSEN, LANGUAGE, VOICE_CHOICE, VOICE_PENDING, VOICE_PROVIDER, YANDEX_EAR,
};

/// One press changes several settings, one after another: together they are one word.
const BURST: Duration = Duration::from_millis(300);
/// How soon a list with something on its way is worth reading again.
const MOVES: Duration = Duration::from_secs(2);

/// The settings the list is made of, the language its words are in among them.
const SETTINGS: [&str; 14] = [
    ASR_MODEL.key,
    AWAY.key,
    CLOUD_SPEECH.key,
    COMPUTERS_KNOWN.key,
    COMPUTERS_WAITING.key,
    COMPUTER_SPEECH.key,
    DUOWAVE_VOICES.key,
    HELPERS.key,
    HELPERS_CHOSEN.key,
    LANGUAGE.key,
    VOICE_CHOICE.key,
    VOICE_PENDING.key,
    VOICE_PROVIDER.key,
    YANDEX_EAR.key,
];

fn moves_the_list(event: &GatewayEvent) -> bool {
    match event {
        GatewayEvent::SettingsChanged { key, user_id: None, .. } => SETTINGS.contains(&key.as_str()),
        // A key of Thinking's is a service's too.
        GatewayEvent::BrainChanged { change, .. } => change.starts_with("provider."),
        GatewayEvent::HelpersChanged { .. }
        | GatewayEvent::HelperUp { .. }
        | GatewayEvent::HelperDown { .. }
        | GatewayEvent::ModeChanged { .. }
        | GatewayEvent::ModelInstalled { .. }
        | GatewayEvent::ModelRemoved { .. }
        | GatewayEvent::ModelServerRestarted { .. }
        | GatewayEvent::PersonaChanged { .. }
        | GatewayEvent::VoiceChanged { .. }
        | GatewayEvent::VoiceOwnCreated { .. }
        | GatewayEvent::VoiceOwnRenamed { .. }
        | GatewayEvent::VoiceOwnDeleted { .. } => true,
        _ => false,
    }
}

pub fn watch(events: &EventBus) {
    let pending = Arc::new(AtomicBool::new(false));
    let bus = events.clone();
    events.on("speech.choices", move |event| {
        if !moves_the_list(&event) || pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let (pending, bus) = (pending.clone(), bus.clone());
        tokio::spawn(async move {
            tokio::time::sleep(BURST).await;
            pending.store(false, Ordering::SeqCst);
            bus.emit(GatewayEvent::SpeechChanged {});
        });
    });
}

/// A list with something on its way was read: whoever reads it hears once more soon how far that is. Nobody reads, and
/// nothing is said.
pub(super) fn moves(helpers: &Arc<Helpers>) {
    if helpers.led.moves.swap(true, Ordering::SeqCst) {
        return;
    }
    let helpers = helpers.clone();
    tokio::spawn(async move {
        tokio::time::sleep(MOVES).await;
        helpers.led.moves.store(false, Ordering::SeqCst);
        helpers.events.emit(GatewayEvent::SpeechChanged {});
    });
}
