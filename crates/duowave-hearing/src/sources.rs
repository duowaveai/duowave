//! The catalog and the language packs from the program's server ([`crate::edition::Sources`]). The copies kept since
//! the last refresh are taken at the start, before anything asks the catalog ([`take_kept`]); a refresh in the
//! background fetches newer ones, takes them and keeps them ([`refresh`]). Every copy is signed by the edition's keys
//! ([`crate::signed`]). A copy that does not read, is not signed or is not newer changes nothing.

use std::path::Path;

use crate::edition::Edition;
use crate::local::catalog::{self, Catalog};
use crate::packs::{self, Packs};
use crate::signed::{self, Signed};

/// The kept copies' names in the program's folder for them.
pub const CATALOG_FILE: &str = "models.json";
pub const PACKS_FILE: &str = "packs.json";

/// What a start or a refresh took.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub catalog: bool,
    pub packs: bool,
}

/// The copies kept in `folder`, taken when they are still signed and newer than the data in use.
pub fn take_kept(folder: &Path, edition: &Edition) -> Taken {
    let Some(keys) = keys_of(edition) else { return Taken::default() };
    let catalog = signed::read_kept(&folder.join(CATALOG_FILE), &keys)
        .and_then(|copy| newer_catalog(&copy, catalog::current().version))
        .is_some_and(catalog::take);
    let packs = signed::read_kept(&folder.join(PACKS_FILE), &keys)
        .and_then(|copy| newer_packs(&copy, packs::current().version))
        .is_some_and(packs::take);
    Taken { catalog, packs }
}

/// Fetches the catalog and the packs from the edition's server with the program's client: what is newer is taken
/// and kept in `folder`. Troubles go to the log: the data in use stays.
pub async fn refresh(http: &reqwest::Client, edition: &Edition, folder: &Path) -> Taken {
    let (Some(sources), Some(keys)) = (&edition.sources, keys_of(edition)) else { return Taken::default() };
    let mut taken = Taken::default();
    match signed::fetch(http, &sources.catalog, &keys).await {
        Ok(copy) => {
            if let Some(fresh) = newer_catalog(&copy, catalog::current().version) {
                taken.catalog = catalog::take(fresh);
                keep(folder, CATALOG_FILE, &copy);
            }
        }
        Err(error) => tracing::info!(target: "speech", "recognition models' catalog not refreshed: {error}"),
    }
    match signed::fetch(http, &sources.packs, &keys).await {
        Ok(copy) => {
            if let Some(fresh) = newer_packs(&copy, packs::current().version) {
                taken.packs = packs::take(fresh);
                keep(folder, PACKS_FILE, &copy);
            }
        }
        Err(error) => tracing::info!(target: "speech", "language packs not refreshed: {error}"),
    }
    taken
}

fn keys_of(edition: &Edition) -> Option<Vec<minisign_verify::PublicKey>> {
    let sources = edition.sources.as_ref()?;
    signed::public_keys(&sources.keys)
        .map_err(|error| tracing::warn!(target: "speech", "the edition's keys: {error}"))
        .ok()
}

fn keep(folder: &Path, name: &str, copy: &Signed) {
    if let Err(error) = signed::keep(&folder.join(name), copy) {
        tracing::warn!(target: "speech", "{}: not kept: {error}", folder.join(name).display());
    }
}

/// The catalog in a signed copy, when it reads and is newer than `than`.
fn newer_catalog(copy: &Signed, than: u64) -> Option<Catalog> {
    let text = std::str::from_utf8(&copy.data).ok()?;
    match Catalog::parse(text) {
        Ok(fresh) if fresh.version > than => Some(fresh),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(target: "speech", "a signed catalog does not read: {error}");
            None
        }
    }
}

/// The packs in a signed copy, when they read and are newer than `than`.
fn newer_packs(copy: &Signed, than: u64) -> Option<Packs> {
    let text = std::str::from_utf8(&copy.data).ok()?;
    match Packs::parse_bundle(text) {
        Ok(fresh) if fresh.version > than => Some(fresh),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(target: "speech", "signed language packs do not read: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signed::tests::TestKey;

    fn signed_by(key: &TestKey, text: &str) -> Signed {
        Signed { data: text.as_bytes().to_vec(), signature: key.sign(text.as_bytes()) }
    }

    #[test]
    fn a_copy_is_taken_only_when_it_reads_and_is_newer() {
        let key = TestKey::new();
        let mut catalog: serde_json::Value = serde_json::from_str(catalog::BUILT_IN).unwrap();
        catalog["version"] = 7.into();
        let copy = signed_by(&key, &catalog.to_string());
        assert_eq!(newer_catalog(&copy, 6).map(|fresh| fresh.version), Some(7));
        assert!(newer_catalog(&copy, 7).is_none(), "not newer");
        assert!(newer_catalog(&signed_by(&key, "{}"), 0).is_none(), "does not read");
        let bundle = r#"{"version": 20991231, "packs": {"en": {"language": "en", "status": "draft",
            "commands": {"comma": ["comma"]}}}}"#;
        let copy = signed_by(&key, bundle);
        assert_eq!(newer_packs(&copy, packs::BUILT_IN_VERSION).map(|fresh| fresh.version), Some(20991231));
        assert!(newer_packs(&copy, 20991231).is_none());
    }

    #[test]
    fn nothing_is_kept_or_fetched_for_an_edition_without_sources() {
        let edition = Edition::parse(r#"{"languages": "all"}"#).unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(take_kept(dir.path(), &edition), Taken::default());
    }
}
