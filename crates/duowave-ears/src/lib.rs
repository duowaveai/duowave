//! DuoWave's floor «Уши» (docs/ARCHITECTURE.md, «Этажи»; docs/plans/voice-engine.md): the voice channel, the computer's
//! own and a phone's on every hub. It hears and speaks through «Голос», talks to Thinking through the door, and is
//! given the rest at its start (`channel::Deps`): nothing of the floors above is named here, and the crate builds
//! without them. The Yandex station's ear is an adapter of its own, above Thinking (crates/duowave-yandex-station).

// The floors below under their own names, as the gateway passes them: `crate::core`, `crate::speech` read as they did.
pub use duowave_base::{core, course, locale, platform, settings, storage, utils};
pub use duowave_base::{route_needs, tr};
pub use duowave_door::door;
pub use duowave_sense::sense;
pub use duowave_voice::{ear, speech};

/// The voice channel (docs/plans/audio-interface-3.md, part К): the computer's own, and a phone's on every hub.
pub mod channel;
