//! DuoWave's floor «Поиск» (docs/ARCHITECTURE.md, «Этажи»; docs/architecture/search.md): one search of the home's
//! past for the model and, later, for agents. The sources' contract, their registry, the shared FTS5 index in the
//! gateway's database and the words of any language, split and stemmed the same way for a thing and for a question.
//! Each floor above brings its own sources (the works and the chat from «Мозг», the journal from «Уши»). It stands on
//! the base floor alone; the crates above pass `search` on under its own name.

// The base floor's modules under their own names, as the gateway passes them: `crate::storage` reads as it does.
pub use duowave_base::{config, core, course, locale, operations, platform, secrets, settings, storage, utils};
pub use duowave_base::{route_needs, tr, ApiError, VERSION};

pub mod search;
