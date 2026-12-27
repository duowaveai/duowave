//! DuoWave's floor «Files» (docs/ARCHITECTURE.md, Floors; docs/plans/file-marks.md): what became of a file and what a
//! person says about its places. It stands on the base floor alone and knows no chats, tasks, projects or panels:
//! whoever uses it gives it paths, a label of its own and the words. The crates above pass `files` on under its name.

// The base floor's modules under their own names, as the gateway passes them: `crate::storage` reads as it does.
pub use duowave_base::{config, core, course, locale, operations, platform, secrets, settings, storage, utils};
pub use duowave_base::{route_needs, tr, ApiError, VERSION};

pub mod files;
