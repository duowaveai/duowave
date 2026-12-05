//! A program's edition: the languages it offers, the models it gives a language instead of the catalog's, and where
//! its catalog and language packs come from, signed by whose keys. Each program has its own `edition.json` (DuoWave:
//! `crates/duowave-pc/edition.json`) and hands it to the core first thing ([`set`]).
//!
//! ```json
//! {
//!   "languages": "all",
//!   "models": { "en": { "first": "whisper-base", "better": "whisper-large-v3" } },
//!   "sources": {
//!     "catalog": "https://example.org/hearing/models.json",
//!     "packs": "https://example.org/hearing/packs.json",
//!     "keys": ["RW…"]
//!   }
//! }
//! ```

use std::collections::HashMap;
use std::sync::RwLock;

use serde::Deserialize;

use crate::local::catalog::RawChoice;

/// What a program offers and where its data comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edition {
    /// The languages the program offers; None: every language of the catalog.
    pub languages: Option<Vec<String>>,
    /// A language's models instead of the catalog's (a model that does not know the language is ignored).
    pub models: HashMap<String, RawChoice>,
    /// Where the catalog and the packs are refreshed from; None: the built-in ones only.
    pub sources: Option<Sources>,
}

/// The program's server: each address has its minisign signature beside it (`<address>.minisig`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Sources {
    /// The models' catalog (`catalog/models.json` as the server has it).
    pub catalog: String,
    /// The language packs, all of them in one file (`{"version": …, "packs": {"en": {…}, …}}`).
    pub packs: String,
    /// The public keys a copy may be signed by: minisign's base64 lines, the release key and a reserve.
    pub keys: Vec<String>,
}

#[derive(Deserialize)]
struct RawEdition {
    languages: Offered,
    #[serde(default)]
    models: HashMap<String, RawChoice>,
    #[serde(default)]
    sources: Option<Sources>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Offered {
    All(String),
    These(Vec<String>),
}

/// Why an edition file does not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the edition: {0}")]
pub struct EditionError(pub String);

impl Edition {
    pub fn parse(text: &str) -> Result<Edition, EditionError> {
        let raw: RawEdition = serde_json::from_str(text).map_err(|error| EditionError(error.to_string()))?;
        let tag = |language: &str| crate::language::normalize(language).as_deref() == Some(language);
        let languages = match raw.languages {
            Offered::All(all) if all == "all" => None,
            Offered::All(other) => {
                return Err(EditionError(format!("languages: «{other}», neither \"all\" nor a list")))
            }
            Offered::These(list) => {
                if list.is_empty() {
                    return Err(EditionError("languages: an empty list".into()));
                }
                if let Some(wrong) = list.iter().find(|language| !tag(language)) {
                    return Err(EditionError(format!("languages: «{wrong}» is not a primary tag")));
                }
                Some(list)
            }
        };
        if let Some(wrong) = raw.models.keys().find(|language| !tag(language)) {
            return Err(EditionError(format!("models: «{wrong}» is not a primary tag")));
        }
        if let Some(sources) = &raw.sources {
            if sources.keys.is_empty() {
                return Err(EditionError("sources: no key".into()));
            }
            crate::signed::public_keys(&sources.keys).map_err(|error| EditionError(error.to_string()))?;
            for address in [&sources.catalog, &sources.packs] {
                if !address.starts_with("https://") {
                    return Err(EditionError(format!("sources: «{address}» is not an https address")));
                }
            }
        }
        Ok(Edition { languages, models: raw.models, sources: raw.sources })
    }

    /// Whether the program offers the language.
    pub fn offers(&self, language: &str) -> bool {
        self.languages.as_ref().is_none_or(|languages| languages.iter().any(|offered| offered == language))
    }
}

static EDITION: RwLock<Option<&'static Edition>> = RwLock::new(None);

/// The program's edition, handed to the core once at its start.
pub fn set(edition: Edition) {
    *EDITION.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::leak(Box::new(edition)));
}

/// The program's edition; None: it handed none (the catalog's choices, the built-in data only).
pub fn current() -> Option<&'static Edition> {
    *EDITION.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "RWSLrNO6+oKsjiLFtnXvEFyemkMMVIscwC/dbnRVlQd2hEXbAqEk866K";

    #[test]
    fn an_edition_offers_all_or_its_list_and_its_sources_are_signed_https_addresses() {
        let all = Edition::parse(r#"{"languages": "all"}"#).unwrap();
        assert!(all.offers("haw"));
        assert_eq!(all.sources, None);
        let two = Edition::parse(&format!(
            r#"{{"languages": ["ru", "en"], "sources": {{"catalog": "https://x.org/m.json",
                "packs": "https://x.org/p.json", "keys": ["{KEY}"]}}}}"#
        ))
        .unwrap();
        assert!(two.offers("en"));
        assert!(!two.offers("de"));
        assert!(Edition::parse(r#"{"languages": "some"}"#).is_err());
        assert!(Edition::parse(r#"{"languages": ["english"]}"#).is_err());
        assert!(Edition::parse(r#"{"languages": "all", "models": {"EN": {"first": "x"}}}"#).is_err());
        let insecure = format!(
            r#"{{"languages": "all", "sources": {{"catalog": "http://x.org/m.json",
                "packs": "https://x.org/p.json", "keys": ["{KEY}"]}}}}"#
        );
        assert!(Edition::parse(&insecure).is_err());
        let no_key =
            r#"{"languages": "all", "sources": {"catalog": "https://x/m", "packs": "https://x/p", "keys": ["nope"]}}"#;
        assert!(Edition::parse(no_key).is_err());
    }
}
