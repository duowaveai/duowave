//! The gateway's secrets — model keys, MCP tokens and variables, OAuth tokens, the plugins' private settings — sealed
//! in the database (secret_box.rs), open in memory only. Ids are paths: `llm:<provider>:key`, `mcp:<server>:env:NAME`,
//! `plugin:<package>:<key>`. No API returns a value; the panel sees masks. Values that do not open (the key file was
//! lost) read as unset: the panel asks for them again, nothing breaks.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use rusqlite::params;
use serde::Serialize;

use super::secret_box::{hint, load_key_in, open, seal, Key, KeyPlace, LoadedKey, Sealed};
use crate::platform::http::ApiError;
use crate::storage::db::Db;
use crate::utils::time::now_iso;

/// The prefix of the plugins' private settings (`"secret": true` in a manifest): a key, a private link.
pub const PLUGIN_SECRETS: &str = "plugin:";

/// Where a plugin's private setting lives in the safe: `plugin:<package>:<key>`.
pub fn plugin_secret(package: &str, key: &str) -> String {
    format!("{PLUGIN_SECRETS}{package}:{key}")
}

/// The prefix of one plugin's private settings: what its removal takes, what its copy copies.
pub fn plugin_secrets(package: &str) -> String {
    format!("{PLUGIN_SECRETS}{package}:")
}

/// The shortest value `redact` hides: a plugin's key may be short (a PIN, a four-digit code), the gateway's own keys
/// are long, and hiding a short common word of theirs would garble the text.
fn hidden_from(id: &str) -> usize {
    if id.starts_with(PLUGIN_SECRETS) {
        4
    } else {
        8
    }
}

/// What the panel may know of a secret: whether it is set and its last characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecretMask {
    pub set: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

pub struct SecretsService {
    db: Arc<Db>,
    key: Key,
    values: RwLock<BTreeMap<String, String>>,
}

impl SecretsService {
    /// The secrets of the database, opened with the key in `state_dir` (made when there is none).
    pub fn new(db: Arc<Db>, state_dir: Option<&Path>) -> std::io::Result<SecretsService> {
        SecretsService::opened(db, state_dir, KeyPlace::File)
    }

    /// The secrets of the database, opened with the key `place` keeps for `state_dir`: the desktop app on a Mac keeps
    /// it in the Keychain.
    pub fn opened(db: Arc<Db>, state_dir: Option<&Path>, place: KeyPlace) -> std::io::Result<SecretsService> {
        let loaded = load_key_in(state_dir, place)?;
        Ok(SecretsService::with_key(db, loaded))
    }

    /// The secrets opened with the key of a file kept apart from the database (SECRETS_KEY_FILE): read only.
    pub fn opened_from(db: Arc<Db>, file: &Path) -> std::io::Result<SecretsService> {
        let loaded = super::secret_box::load_key_file(file)?;
        Ok(SecretsService::with_key(db, loaded))
    }

    /// The secrets opened with a loaded key. Those that open only with the other key found beside it (an older build
    /// made one while the key was in the Keychain, hand check 30.11) are sealed again with this key, so they stay.
    fn with_key(db: Arc<Db>, loaded: LoadedKey) -> SecretsService {
        let rows: Vec<(String, Sealed)> = db
            .with(|c| {
                let mut statement = c.prepare("SELECT id, ciphertext, iv, tag FROM secrets")?;
                let rows = statement.query_map([], |row| {
                    Ok((row.get(0)?, Sealed { ciphertext: row.get(1)?, iv: row.get(2)?, tag: row.get(3)? }))
                })?;
                rows.collect()
            })
            .unwrap_or_default();
        let place = match (&loaded.file, loaded.keychain) {
            (Some(file), _) => file.display().to_string(),
            (None, true) => "the key in the Keychain".into(),
            (None, false) => "this key".into(),
        };
        let mut values = BTreeMap::new();
        let mut unreadable = 0;
        let mut again = Vec::new();
        for (id, sealed) in rows {
            if let Some(value) = open(&loaded.key, &id, &sealed) {
                values.insert(id, value);
            } else if let Some(value) = loaded.other.as_ref().and_then(|other| open(other, &id, &sealed)) {
                again.push(id.clone());
                values.insert(id, value);
            } else {
                unreadable += 1;
            }
        }
        let created = loaded.created;
        let service = SecretsService { db, key: loaded.key, values: RwLock::new(values) };
        let sealed_again = again
            .iter()
            .filter(|id| service.get(id).is_some_and(|value| service.set(id, Some(&value)).is_ok()))
            .count();
        if sealed_again > 0 {
            tracing::info!(
                "{sealed_again} secret(s) sealed with another key by an older build: sealed again with {place}"
            );
        }
        if unreadable > 0 {
            tracing::warn!(
                "{unreadable} secret(s) do not open with {place}{}: enter them again in the panel",
                if created { " (made just now)" } else { "" }
            );
        }
        service
    }

    /// Whether the home is held (a move of the hub, `Db::held`): a secret that would change at its service too — a
    /// renewed sign-in — waits for the move to end.
    pub fn held(&self) -> bool {
        self.db.held()
    }

    pub fn get(&self, id: &str) -> Option<String> {
        self.values.read().unwrap().get(id).cloned()
    }

    pub fn has(&self, id: &str) -> bool {
        self.values.read().unwrap().contains_key(id)
    }

    pub fn mask(&self, id: &str) -> SecretMask {
        match self.values.read().unwrap().get(id) {
            Some(value) => SecretMask { set: true, hint: Some(hint(value)) },
            None => SecretMask { set: false, hint: None },
        }
    }

    /// The ids under a prefix (`mcp:home:`), for a connector's whole set.
    pub fn ids(&self, prefix: &str) -> Vec<String> {
        self.values.read().unwrap().keys().filter(|id| id.starts_with(prefix)).cloned().collect()
    }

    /// Stores a value; an empty one removes it.
    pub fn set(&self, id: &str, value: Option<&str>) -> Result<(), ApiError> {
        let Some(value) = value.filter(|value| !value.is_empty()) else {
            return self.delete(id);
        };
        let sealed = seal(&self.key, id, value);
        self.db.with(|c| {
            c.execute(
                "INSERT INTO secrets (id, ciphertext, iv, tag, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (id) DO UPDATE SET ciphertext = excluded.ciphertext, iv = excluded.iv, tag = excluded.tag,
                 updated_at = excluded.updated_at",
                params![id, sealed.ciphertext, sealed.iv, sealed.tag, now_iso()],
            )
        })?;
        self.values.write().unwrap().insert(id.to_string(), value.to_string());
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<(), ApiError> {
        self.db.with(|c| c.execute("DELETE FROM secrets WHERE id = ?1", params![id]))?;
        self.values.write().unwrap().remove(id);
        Ok(())
    }

    /// Removes every secret under a prefix: a deleted provider or server takes its keys with it.
    pub fn delete_all(&self, prefix: &str) -> Result<(), ApiError> {
        self.delete_all_but(prefix, None)
    }

    /// The same, but for one that something else goes by.
    pub fn delete_all_but(&self, prefix: &str, kept: Option<&str>) -> Result<(), ApiError> {
        self.db.with(|c| {
            c.execute(
                "DELETE FROM secrets WHERE substr(id, 1, ?1) = ?2 AND id IS NOT ?3",
                params![prefix.chars().count() as i64, prefix, kept],
            )
        })?;
        self.values.write().unwrap().retain(|id, _| !id.starts_with(prefix) || kept == Some(id.as_str()));
        Ok(())
    }

    /// Every secret this gateway holds, sealed with `key` into the `secrets` of another database — a hub's snapshot
    /// (docs/plans/self-host.md, 2.3) —, whose rows it replaces: this gateway's own key never leaves it. How many.
    pub fn seal_into(&self, connection: &rusqlite::Connection, key: &Key) -> rusqlite::Result<usize> {
        let values = self.values.read().unwrap().clone();
        let transaction = connection.unchecked_transaction()?;
        transaction.execute("DELETE FROM secrets", [])?;
        let now = now_iso();
        for (id, value) in &values {
            let sealed = seal(key, id, value);
            transaction.execute(
                "INSERT INTO secrets (id, ciphertext, iv, tag, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, sealed.ciphertext, sealed.iv, sealed.tag, now],
            )?;
        }
        transaction.commit()?;
        Ok(values.len())
    }

    /// The `secrets` of another database sealed with `from` — a snapshot taken in — sealed again with this gateway's
    /// own key; a row that does not open with `from` is dropped. How many were kept and how many dropped.
    pub fn reseal_from(&self, connection: &rusqlite::Connection, from: &Key) -> rusqlite::Result<(usize, usize)> {
        let rows: Vec<(String, Sealed)> = {
            let mut statement = connection.prepare("SELECT id, ciphertext, iv, tag FROM secrets")?;
            let rows = statement.query_map([], |row| {
                Ok((row.get(0)?, Sealed { ciphertext: row.get(1)?, iv: row.get(2)?, tag: row.get(3)? }))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let transaction = connection.unchecked_transaction()?;
        let (mut kept, mut dropped) = (0, 0);
        for (id, sealed) in rows {
            match open(from, &id, &sealed) {
                Some(value) => {
                    let again = seal(&self.key, &id, &value);
                    transaction.execute(
                        "UPDATE secrets SET ciphertext = ?2, iv = ?3, tag = ?4 WHERE id = ?1",
                        params![id, again.ciphertext, again.iv, again.tag],
                    )?;
                    kept += 1;
                }
                None => {
                    transaction.execute("DELETE FROM secrets WHERE id = ?1", params![id])?;
                    dropped += 1;
                }
            }
        }
        transaction.commit()?;
        Ok((kept, dropped))
    }

    /// Hides every known secret value in a text before it reaches a log or the journal: the gateway's keys from 8
    /// characters, the plugins' from 4. The longest first, so a value inside another does not leave the rest of it.
    pub fn redact(&self, text: &str) -> String {
        let values = self.values.read().unwrap();
        let mut hidden: Vec<&str> = values
            .iter()
            .filter(|(id, value)| value.chars().count() >= hidden_from(id))
            .map(|(_, value)| value.as_str())
            .collect();
        hidden.sort_by_key(|value| std::cmp::Reverse(value.len()));
        let mut out = text.to_string();
        for value in hidden {
            if out.contains(value) {
                out = out.replace(value, "•••");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_values_sealed_and_open_across_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let secrets = SecretsService::new(db.clone(), Some(dir.path())).unwrap();
        secrets.set("llm:claude:key", Some("sk-ant-0123456789")).unwrap();
        secrets.set("mcp:home:env:TOKEN", Some("token-abcdefgh")).unwrap();
        secrets.set("mcp:home:header:X", Some("value-123456")).unwrap();
        let stored: String = db
            .with(|c| c.query_row("SELECT ciphertext FROM secrets WHERE id = 'llm:claude:key'", [], |r| r.get(0)))
            .unwrap();
        assert!(!stored.contains("sk-ant"));
        let again = SecretsService::new(db, Some(dir.path())).unwrap();
        assert_eq!(again.get("llm:claude:key").as_deref(), Some("sk-ant-0123456789"));
        assert_eq!(again.mask("llm:claude:key"), SecretMask { set: true, hint: Some("…6789".into()) });
        assert_eq!(again.ids("mcp:home:"), vec!["mcp:home:env:TOKEN", "mcp:home:header:X"]);
        again.delete_all("mcp:home:").unwrap();
        assert!(again.ids("mcp:").is_empty());
        again.set("llm:claude:key", Some("")).unwrap();
        assert!(!again.has("llm:claude:key"));
    }

    /// Self-host 2.3: a hub's secrets go into its snapshot sealed with the move's key, never with its own; the new
    /// hub seals them again with its own key, and a row that does not open with the move's key is dropped.
    #[test]
    fn a_snapshots_secrets_travel_under_the_moves_key_and_are_sealed_again_with_the_receivers() {
        let (hub_key, move_key, own_key) =
            (super::super::secret_box::fresh(), super::super::secret_box::fresh(), super::super::secret_box::fresh());
        let loaded = |key: &Key| LoadedKey { key: *key, created: false, file: None, keychain: false, other: None };
        let hub = SecretsService::with_key(Arc::new(Db::memory()), loaded(&hub_key));
        hub.set("llm:duowave:key", Some("dw-0123456789")).unwrap();
        hub.set("home:key", Some("ab".repeat(32).as_str())).unwrap();
        let snapshot = Db::memory();
        snapshot.with(|c| hub.seal_into(c, &move_key)).unwrap();
        snapshot
            .with(|c| {
                let stray = seal(&hub_key, "connector:x", "sealed-with-the-hubs-own-key");
                c.execute(
                    "INSERT INTO secrets (id, ciphertext, iv, tag, updated_at) VALUES ('connector:x', ?1, ?2, ?3, '')",
                    params![stray.ciphertext, stray.iv, stray.tag],
                )
            })
            .unwrap();
        let receiver = SecretsService::with_key(Arc::new(Db::memory()), loaded(&own_key));
        assert_eq!(snapshot.with(|c| receiver.reseal_from(c, &move_key)).unwrap(), (2, 1));
        let db = Arc::new(snapshot);
        let opened = SecretsService::with_key(db, loaded(&own_key));
        assert_eq!(opened.get("llm:duowave:key").as_deref(), Some("dw-0123456789"));
        assert_eq!(opened.ids(""), vec!["home:key", "llm:duowave:key"]);
    }

    /// Hand check 30.11: an older build ran while the key was in the Keychain, made a key file of its own and sealed
    /// three secrets with it. The Keychain's key opens the rest, and those three are sealed again with it.
    #[test]
    fn secrets_an_older_build_sealed_with_its_own_key_are_sealed_again() {
        let db = Arc::new(Db::memory());
        let (keychain, older) = (super::super::secret_box::fresh(), super::super::secret_box::fresh());
        let loaded =
            |key: &Key, other: Option<Key>| LoadedKey { key: *key, created: false, file: None, keychain: true, other };
        SecretsService::with_key(db.clone(), loaded(&keychain, None))
            .set("llm:duowave:key", Some("dw-0123456789"))
            .unwrap();
        SecretsService::with_key(db.clone(), loaded(&older, None)).set("panel:secret", Some("panel-abcdefgh")).unwrap();
        let secrets = SecretsService::with_key(db.clone(), loaded(&keychain, Some(older)));
        assert_eq!(secrets.get("llm:duowave:key").as_deref(), Some("dw-0123456789"));
        assert_eq!(secrets.get("panel:secret").as_deref(), Some("panel-abcdefgh"));
        let again = SecretsService::with_key(db, loaded(&keychain, None));
        assert_eq!(again.get("panel:secret").as_deref(), Some("panel-abcdefgh"), "sealed with the Keychain's key now");
    }

    /// A copy of a live data folder after an older build ran on it: SECRETS_COPY_DIR holds `duowave.sqlite`, `main.key`
    /// (the Keychain's key as a key file) and `other.key` (the older build's). Every secret opens, and opens with the main
    /// key alone after. Run by hand: `SECRETS_COPY_DIR=… cargo test -p duowave-base --lib live_copy -- --ignored`.
    #[test]
    #[ignore]
    fn a_live_copy_with_an_older_builds_key_keeps_every_secret() {
        let dir = std::path::PathBuf::from(std::env::var("SECRETS_COPY_DIR").expect("SECRETS_COPY_DIR"));
        let key = |name: &str| super::super::secret_box::file_key(&dir.join(name)).unwrap().expect(name);
        let db = Arc::new(Db::open(Some(&dir)).unwrap());
        let rows: usize =
            db.with(|c| c.query_row("SELECT COUNT(*) FROM secrets", [], |r| r.get::<_, i64>(0))).unwrap() as usize;
        let loaded =
            |other: Option<Key>| LoadedKey { key: key("main.key"), created: false, file: None, keychain: true, other };
        let secrets = SecretsService::with_key(db.clone(), loaded(Some(key("other.key"))));
        assert_eq!(secrets.ids("").len(), rows, "every secret opens");
        let again = SecretsService::with_key(db, loaded(None));
        assert_eq!(again.ids("").len(), rows, "and with the main key alone after");
        println!("{rows} secret(s) open");
    }

    #[test]
    fn redacts_known_values() {
        let secrets = SecretsService::new(Arc::new(Db::memory()), None).unwrap();
        secrets.set("a", Some("supersecretvalue")).unwrap();
        secrets.set("b", Some("short")).unwrap();
        assert_eq!(secrets.redact("key=supersecretvalue short"), "key=••• short");
    }

    /// A plugin's key is hidden from 4 characters: a PIN in its journal is not shown to the workshop's agent.
    #[test]
    fn redacts_a_plugins_short_key_too() {
        let secrets = SecretsService::new(Arc::new(Db::memory()), None).unwrap();
        secrets.set(&plugin_secret("todo", "token"), Some("4721")).unwrap();
        secrets.set(&plugin_secret("todo", "pin"), Some("472")).unwrap();
        secrets.set("llm:claude:key", Some("sk-4721-long-enough")).unwrap();
        assert_eq!(plugin_secret("todo", "token"), "plugin:todo:token");
        assert_eq!(secrets.ids(&plugin_secrets("todo")), vec!["plugin:todo:pin", "plugin:todo:token"]);
        assert_eq!(
            secrets.redact("pin 4721 with key sk-4721-long-enough, 472 left"),
            "pin ••• with key •••, 472 left",
            "the longer key first: the short one inside it does not cut it apart; 3 characters stay"
        );
    }
}
