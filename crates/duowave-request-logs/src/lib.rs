//! DuoWave's floor «Журнал запросов» (docs/ARCHITECTURE.md, «Этажи»; docs/plans/voice-engine.md): the requests' journal
//! (`requests`), a source of the home's search, and the panel's live channel (`live`), which shows each request as it
//! goes. An ear writes its request through `core::requests` and knows neither; the gateway (`duowave`) passes them on
//! under their own names.

// The floors below under their own names, as the gateway passes them: `crate::core`, `crate::talk` read as they did.
pub use duowave_base::{config, core, course, platform, settings, storage, utils};
pub use duowave_base::{route_needs, tr};
pub use duowave_brain::{dialog, router, talk};
pub use duowave_search::search;
pub use duowave_voice::ear;

pub mod live;
pub mod requests;
