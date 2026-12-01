//! The gateway's key in this Mac's Keychain (docs/plans/own-agent/home-agent.md, decision 14): the database and its
//! copies — the backups before migrations, a folder handed over — open only on this Mac.
//!
//! A small file beside the database, `secrets.keychain`, names the Keychain's item, so the folder may move. The key
//! file `secrets.key` goes only after the Keychain gave the same key back. With SECRETS_KEY_PLACE=file the key comes
//! back from the Keychain into its file, for a build that knows no Keychain.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::secret_box::{fresh, key_file, key_of, text_of, write_key_file, Key, LoadedKey, KEY_FILE};
use crate::utils::files::owner_only;
use crate::utils::ids::random_hex;
use crate::utils::time::now_iso;

/// The Keychain's service of the gateway's items: what «Связка ключей» shows as the item's name.
pub const SERVICE: &str = "DuoWave";
/// The file that names the Keychain's item.
pub const MARKER: &str = "secrets.keychain";

/// A store of values outside the folder: this Mac's Keychain, or a test's memory.
pub trait Vault: Sync {
    /// The value; None when there is no such item; an error when the store refuses (a «Запретить», a locked Keychain).
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn set(&self, account: &str, value: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// This system's Keychain, where there is one.
pub fn system() -> Option<&'static dyn Vault> {
    #[cfg(target_os = "macos")]
    {
        Some(&mac::Keychain)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    service: String,
    account: String,
    #[serde(default)]
    since: String,
}

fn marker_file(dir: &Path) -> PathBuf {
    dir.join(MARKER)
}

/// The account the marker names; None without a marker.
fn read_marker(dir: &Path) -> std::io::Result<Option<String>> {
    let file = marker_file(dir);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let marker: Marker = serde_json::from_str(&text)
        .map_err(|error| std::io::Error::other(format!("{} is not the Keychain's note: {error}", file.display())))?;
    if marker.account.trim().is_empty() {
        return Err(std::io::Error::other(format!("{} names no Keychain item", file.display())));
    }
    Ok(Some(marker.account))
}

fn write_marker(dir: &Path, account: &str) -> std::io::Result<()> {
    let marker = Marker { service: SERVICE.into(), account: account.into(), since: now_iso() };
    let text = serde_json::to_string_pretty(&marker).map_err(std::io::Error::other)?;
    let file = marker_file(dir);
    let temp = dir.join(format!("{MARKER}.tmp"));
    std::fs::write(&temp, format!("{text}\n"))?;
    owner_only(&temp);
    std::fs::rename(&temp, &file)
}

/// The key put into a new item, checked by reading it back, then named by the marker.
fn put(dir: &Path, vault: &dyn Vault, key: &Key) -> Result<String, String> {
    let account = format!("secrets-{}", random_hex(6));
    let text = text_of(key);
    vault.set(&account, &text)?;
    let back = vault.get(&account);
    if back.as_ref().ok().and_then(|back| back.as_deref()) != Some(text.as_str()) {
        let _ = vault.delete(&account);
        return Err(match back {
            Err(why) => why,
            Ok(_) => "the Keychain gave back another value".into(),
        });
    }
    if let Err(error) = write_marker(dir, &account) {
        let _ = vault.delete(&account);
        return Err(error.to_string());
    }
    Ok(account)
}

/// A key file left beside a marker (a stop between the marker and the file's removal): the same key goes, another is
/// set aside, never lost.
fn tidy_left_file(dir: &Path, key: &Key) -> Option<Key> {
    let file = key_file(dir);
    match super::secret_box::file_key(&file) {
        Ok(Some(left)) if &left == key => {
            let _ = std::fs::remove_file(&file);
            None
        }
        Ok(Some(left)) => {
            let aside = dir.join(format!("{KEY_FILE}.aside-{}", crate::utils::time::now_ms()));
            tracing::warn!("{} holds another key than the Keychain: kept as {}", file.display(), aside.display());
            let _ = std::fs::rename(&file, aside);
            Some(left)
        }
        _ => None,
    }
}

/// The key of a folder kept in the Keychain: the marker's item; or the file's key (a new one when there is none)
/// moved into the Keychain. When the Keychain does not take it, the key stays in its file. When the Keychain refuses
/// to give a key it holds, nothing new is made: the error stops the start.
pub fn in_vault(dir: &Path, vault: &dyn Vault) -> std::io::Result<LoadedKey> {
    if let Some(account) = read_marker(dir)? {
        match vault.get(&account) {
            Ok(Some(text)) => match key_of(&text) {
                Some(key) => {
                    let other = tidy_left_file(dir, &key);
                    return Ok(LoadedKey { key, created: false, file: None, keychain: true, other });
                }
                None => tracing::warn!("the Keychain's item {account} is not a key: a new key is made"),
            },
            Ok(None) => tracing::warn!(
                "the key is not in this Mac's Keychain ({SERVICE}, {account}): a new key is made, and the secrets \
                 sealed with the old one do not open"
            ),
            Err(why) => {
                return Err(std::io::Error::other(format!(
                    "the Keychain did not give DuoWave's key ({SERVICE}, {account}): {why}"
                )));
            }
        }
        let key = fresh();
        return match put(dir, vault, &key) {
            Ok(_) => Ok(LoadedKey { key, created: true, file: None, keychain: true, other: None }),
            Err(why) => {
                tracing::warn!("the new key stays in its file: the Keychain did not take it: {why}");
                let file = key_file(dir);
                write_key_file(dir, &file, &key)?;
                let _ = std::fs::remove_file(marker_file(dir));
                Ok(LoadedKey { key, created: true, file: Some(file), keychain: false, other: None })
            }
        };
    }
    let file = key_file(dir);
    let (key, created) = match super::secret_box::file_key(&file)? {
        Some(key) => (key, false),
        None => (fresh(), true),
    };
    std::fs::create_dir_all(dir)?;
    match put(dir, vault, &key) {
        Ok(account) => {
            if file.exists() {
                std::fs::remove_file(&file)?;
                tracing::info!(
                    "the secrets' key moved from {} into the Keychain ({SERVICE}, {account})",
                    file.display()
                );
            }
            Ok(LoadedKey { key, created, file: None, keychain: true, other: None })
        }
        Err(why) => {
            tracing::warn!("the secrets' key stays in {}: the Keychain did not take it: {why}", file.display());
            if created {
                write_key_file(dir, &file, &key)?;
            }
            Ok(LoadedKey { key, created, file: Some(file), keychain: false, other: None })
        }
    }
}

/// A folder whose key is in the Keychain, opened by a gateway that keeps its key in a file: the key comes back into
/// `secrets.key` and the Keychain's item goes. None without a marker. Without the key — no Keychain here, or it holds
/// no such item — the start stops rather than make a new key beside the old one.
pub fn back_to_file(dir: &Path, vault: Option<&dyn Vault>) -> std::io::Result<Option<LoadedKey>> {
    let Some(account) = read_marker(dir)? else { return Ok(None) };
    let Some(vault) = vault else {
        return Err(std::io::Error::other(format!(
            "the secrets' key is in a Mac's Keychain ({}), and this system has none",
            marker_file(dir).display()
        )));
    };
    let text = vault
        .get(&account)
        .map_err(|why| std::io::Error::other(format!("the Keychain did not give DuoWave's key ({account}): {why}")))?
        .ok_or_else(|| std::io::Error::other(format!("the Keychain holds no DuoWave key {account}")))?;
    let key =
        key_of(&text).ok_or_else(|| std::io::Error::other(format!("the Keychain's item {account} is not a key")))?;
    let file = key_file(dir);
    write_key_file(dir, &file, &key)?;
    std::fs::remove_file(marker_file(dir))?;
    if let Err(why) = vault.delete(&account) {
        tracing::warn!("the Keychain's item {account} stays: {why}");
    }
    tracing::info!("the secrets' key came back from the Keychain into {}", file.display());
    Ok(Some(LoadedKey { key, created: false, file: Some(file), keychain: false, other: None }))
}

#[cfg(target_os = "macos")]
mod mac {
    use security_framework::passwords::{
        delete_generic_password_options, generic_password, set_generic_password_options, PasswordOptions,
    };

    use super::{Vault, SERVICE};

    /// errSecItemNotFound.
    const ITEM_NOT_FOUND: i32 = -25300;

    pub struct Keychain;

    impl Vault for Keychain {
        fn get(&self, account: &str) -> Result<Option<String>, String> {
            match generic_password(PasswordOptions::new_generic_password(SERVICE, account)) {
                Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| "the item is not text".to_string()),
                Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        }

        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            set_generic_password_options(value.as_bytes(), PasswordOptions::new_generic_password(SERVICE, account))
                .map_err(|error| error.to_string())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            match delete_generic_password_options(PasswordOptions::new_generic_password(SERVICE, account)) {
                Ok(()) => Ok(()),
                Err(error) if error.code() == ITEM_NOT_FOUND => Ok(()),
                Err(error) => Err(error.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Memory {
        items: Mutex<HashMap<String, String>>,
        refuse_get: bool,
        refuse_set: bool,
    }

    impl Vault for Memory {
        fn get(&self, account: &str) -> Result<Option<String>, String> {
            if self.refuse_get {
                return Err("User interaction is not allowed.".into());
            }
            Ok(self.items.lock().unwrap().get(account).cloned())
        }

        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            if self.refuse_set {
                return Err("The user name or passphrase you entered is not correct.".into());
            }
            self.items.lock().unwrap().insert(account.into(), value.into());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.items.lock().unwrap().remove(account);
            Ok(())
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_folder_keeps_its_key_in_the_keychain_only() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        let first = in_vault(dir.path(), &vault).unwrap();
        assert!(first.created && first.keychain && first.file.is_none());
        assert_eq!(names(dir.path()), vec![MARKER.to_string()]);
        let again = in_vault(dir.path(), &vault).unwrap();
        assert!(!again.created);
        assert_eq!(first.key, again.key);
        assert_eq!(vault.items.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_file_moves_into_the_keychain_and_goes() {
        let dir = tempfile::tempdir().unwrap();
        let before = super::super::secret_box::load_key(Some(dir.path())).unwrap();
        let vault = Memory::default();
        let moved = in_vault(dir.path(), &vault).unwrap();
        assert!(!moved.created && moved.keychain);
        assert_eq!(moved.key, before.key, "the same key: every secret still opens");
        assert!(!dir.path().join(KEY_FILE).exists());
    }

    #[test]
    fn a_refusing_keychain_stops_the_start_and_makes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        let first = in_vault(dir.path(), &vault).unwrap();
        let refusing =
            Memory { items: Mutex::new(vault.items.lock().unwrap().clone()), refuse_get: true, ..Default::default() };
        assert!(in_vault(dir.path(), &refusing).is_err());
        assert_eq!(names(dir.path()), vec![MARKER.to_string()], "no new key file");
        assert_eq!(in_vault(dir.path(), &vault).unwrap().key, first.key);
    }

    #[test]
    fn a_keychain_that_does_not_take_the_key_leaves_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let before = super::super::secret_box::load_key(Some(dir.path())).unwrap();
        let vault = Memory { refuse_set: true, ..Default::default() };
        let kept = in_vault(dir.path(), &vault).unwrap();
        assert!(!kept.keychain);
        assert_eq!(kept.key, before.key);
        assert_eq!(names(dir.path()), vec![KEY_FILE.to_string()]);
        let fresh_dir = tempfile::tempdir().unwrap();
        let made = in_vault(fresh_dir.path(), &vault).unwrap();
        assert!(made.created && !made.keychain);
        assert!(fresh_dir.path().join(KEY_FILE).exists(), "a new key is kept somewhere");
    }

    #[test]
    fn a_lost_item_gives_a_new_key_under_a_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        let first = in_vault(dir.path(), &vault).unwrap();
        vault.items.lock().unwrap().clear();
        let second = in_vault(dir.path(), &vault).unwrap();
        assert!(second.created);
        assert_ne!(first.key, second.key);
        assert_eq!(vault.items.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_left_file_goes_when_it_is_the_same_key_and_stays_aside_when_not() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        let loaded = in_vault(dir.path(), &vault).unwrap();
        write_key_file(dir.path(), &key_file(dir.path()), &loaded.key).unwrap();
        in_vault(dir.path(), &vault).unwrap();
        assert_eq!(names(dir.path()), vec![MARKER.to_string()]);
        write_key_file(dir.path(), &key_file(dir.path()), &fresh()).unwrap();
        assert_eq!(in_vault(dir.path(), &vault).unwrap().key, loaded.key);
        let left = names(dir.path());
        assert!(left.iter().any(|name| name.starts_with("secrets.key.aside-")), "{left:?}");
    }

    #[test]
    fn the_key_comes_back_into_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        let kept = in_vault(dir.path(), &vault).unwrap();
        let back = back_to_file(dir.path(), Some(&vault)).unwrap().unwrap();
        assert_eq!(back.key, kept.key);
        assert_eq!(names(dir.path()), vec![KEY_FILE.to_string()]);
        assert!(vault.items.lock().unwrap().is_empty());
        assert!(back_to_file(dir.path(), Some(&vault)).unwrap().is_none(), "no marker, nothing to do");
        assert_eq!(super::super::secret_box::load_key(Some(dir.path())).unwrap().key, kept.key);
    }

    /// The real Keychain, by hand only (`cargo test -p duowave-base keychain -- --ignored`): an item of its own,
    /// removed at the end.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn the_real_keychain_keeps_and_gives_back() {
        let vault = system().unwrap();
        let account = format!("selftest-{}", random_hex(4));
        assert_eq!(vault.get(&account).unwrap(), None);
        vault.set(&account, "a value").unwrap();
        assert_eq!(vault.get(&account).unwrap().as_deref(), Some("a value"));
        vault.set(&account, "another").unwrap();
        assert_eq!(vault.get(&account).unwrap().as_deref(), Some("another"));
        vault.delete(&account).unwrap();
        assert_eq!(vault.get(&account).unwrap(), None);
        vault.delete(&account).unwrap();
    }

    /// By hand on a copy of a live state folder (KEYCHAIN_COPY_DIR: its `duowave.sqlite` and `secrets.key`), with the
    /// real Keychain: every secret opens before the move, after it and after the way back; no item stays.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn a_live_copy_keeps_every_secret_through_the_keychain_and_back() {
        use crate::secrets::{KeyPlace, SecretsService};
        let dir = std::path::PathBuf::from(std::env::var("KEYCHAIN_COPY_DIR").expect("KEYCHAIN_COPY_DIR"));
        assert!(dir.join(KEY_FILE).exists() && !dir.join(MARKER).exists(), "a copy whose key is in its file");
        let db = std::sync::Arc::new(crate::storage::db::Db::open(Some(&dir)).unwrap());
        let count = |place| SecretsService::opened(db.clone(), Some(&dir), place).unwrap().ids("").len();
        let before = count(KeyPlace::File);
        assert!(before > 0, "the copy holds secrets");
        assert_eq!(count(KeyPlace::Keychain), before, "every secret opens with the key from the Keychain");
        assert!(dir.join(MARKER).exists() && !dir.join(KEY_FILE).exists());
        assert_eq!(count(KeyPlace::Keychain), before, "and again, from the Keychain only");
        assert_eq!(count(KeyPlace::File), before, "and after the way back");
        assert!(dir.join(KEY_FILE).exists() && !dir.join(MARKER).exists());
        eprintln!("{before} secrets opened each time");
    }

    #[test]
    fn without_the_keychain_a_marked_folder_does_not_start() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Memory::default();
        in_vault(dir.path(), &vault).unwrap();
        assert!(back_to_file(dir.path(), None).is_err());
        assert!(back_to_file(dir.path(), Some(&Memory::default())).is_err(), "the item is not there");
        assert!(dir.path().join(MARKER).exists());
    }
}
