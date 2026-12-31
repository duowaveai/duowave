//! DuoWave's floor «Колонка Яндекса» (docs/ARCHITECTURE.md, «Этажи»; docs/plans/voice-engine.md): the Station's adapter
//! to the ear contract — Yandex's protocol, the uniproxy server and sessions, the relay to Yandex, the Station's
//! commands (`gateway`, behind the feature `yandex-station`) and the media it plays (`gateway::media`, in every
//! build) —, the stations and their connection (`stations`) and Alice's listener (`activator`). It stands on
//! «Мышление», which its session still calls past the door; the gateway (`duowave`) passes its modules on under their
//! own names.

// The floors below under their own names, as the gateway passes them: `crate::core`, `crate::talk` read as they did.
pub use duowave_base::{config, core, locale, operations, platform, secrets, settings, storage, utils};
pub use duowave_base::{route_needs, tr};
pub use duowave_brain::{dialog, skills, talk};
pub use duowave_door::door;
pub use duowave_rights::{access, rights};
pub use duowave_voice::{ear, speech};

#[cfg(feature = "yandex-station")]
pub mod activator;
pub mod gateway;
pub mod stations;
