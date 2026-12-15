//! Sealing secrets for the database: AES-256-GCM with a key that lives in its own file beside the database, so the
//! database and its copies (backups before migrations, a file handed over for debugging) hold only ciphertext. Each
//! value is bound to its id: a sealed value moved to another row does not open.

use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;

use crate::utils::files::owner_only;
use crate::utils::ids::random_bytes;

/// A sealed value as stored: base64 parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    pub ciphertext: String,
    pub iv: String,
    pub tag: String,
}

pub const KEY_BYTES: usize = 32;
const TAG_BYTES: usize = 16;

pub type Key = [u8; KEY_BYTES];

pub fn seal(key: &Key, id: &str, value: &str) -> Sealed {
    let cipher = Aes256Gcm::new_from_slice(key).expect("a 32-byte key");
    let iv = random_bytes(12);
    let nonce = Nonce::try_from(&iv[..]).expect("a 12-byte nonce");
    let mut sealed =
        cipher.encrypt(&nonce, Payload { msg: value.as_bytes(), aad: id.as_bytes() }).expect("AES-GCM seals any value");
    let tag = sealed.split_off(sealed.len() - TAG_BYTES);
    Sealed { ciphertext: B64.encode(&sealed), iv: B64.encode(&iv), tag: B64.encode(&tag) }
}

/// The value, or None when the key or the id does not fit (another key file, a row moved by hand).
pub fn open(key: &Key, id: &str, sealed: &Sealed) -> Option<String> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let iv = B64.decode(&sealed.iv).ok()?;
    let nonce = Nonce::try_from(&iv[..]).ok()?;
    let mut message = B64.decode(&sealed.ciphertext).ok()?;
    message.extend(B64.decode(&sealed.tag).ok()?);
    let plain = cipher.decrypt(&nonce, Payload { msg: &message, aad: id.as_bytes() }).ok()?;
    String::from_utf8(plain).ok()
}

pub struct LoadedKey {
    pub key: Key,
    pub created: bool,
    /// The key's file, when it is kept in one.
    pub file: Option<PathBuf>,
    /// The key is in this Mac's Keychain (keychain.rs).
    pub keychain: bool,
    /// Another key found beside it: a key file an older build made while the key was in the Keychain (it found no
    /// file and made one). Secrets that open only with it are sealed again with `key` (service.rs).
    pub other: Option<Key>,
}

/// Where the key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlace {
    /// `<dir>/secrets.key`, readable by the owner only.
    File,
    /// This Mac's Keychain: the desktop app on a Mac (keychain.rs). A file on a system without one.
    Keychain,
}

/// The key file's name in its folder.
pub const KEY_FILE: &str = "secrets.key";

pub(crate) fn key_file(dir: &Path) -> PathBuf {
    dir.join(KEY_FILE)
}

pub(crate) fn fresh() -> Key {
    let mut key = [0u8; KEY_BYTES];
    key.copy_from_slice(&random_bytes(KEY_BYTES));
    key
}

/// A key written as text: base64 of its 32 bytes.
pub(crate) fn text_of(key: &Key) -> String {
    B64.encode(key)
}

pub(crate) fn key_of(text: &str) -> Option<Key> {
    let bytes = B64.decode(text.trim()).ok()?;
    let key: Key = bytes.try_into().ok()?;
    Some(key)
}

/// The key in `file`. None when there is none, or when the file holds no key (edited by hand?): then it is kept
/// aside, never overwritten.
pub(crate) fn file_key(file: &Path) -> std::io::Result<Option<Key>> {
    if !file.exists() {
        return Ok(None);
    }
    if let Some(key) = key_of(&std::fs::read_to_string(file)?) {
        owner_only(file);
        return Ok(Some(key));
    }
    let aside = file.with_file_name(format!("{KEY_FILE}.broken-{}", crate::utils::time::now_ms()));
    std::fs::rename(file, aside)?;
    Ok(None)
}

/// The key into its file, readable by the owner only: written beside, then put in place.
pub(crate) fn write_key_file(dir: &Path, file: &Path, key: &Key) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{KEY_FILE}.tmp"));
    std::fs::write(&temp, format!("{}\n", text_of(key)))?;
    owner_only(&temp);
    std::fs::rename(&temp, file)?;
    owner_only(file);
    Ok(())
}

/// The key from `<dir>/secrets.key`, made on first use (readable by the owner only). Without a directory (a
/// database in memory) the key lives in memory and dies with the process.
pub fn load_key(dir: Option<&Path>) -> std::io::Result<LoadedKey> {
    let Some(dir) = dir else {
        return Ok(LoadedKey { key: fresh(), created: true, file: None, keychain: false, other: None });
    };
    let file = key_file(dir);
    if let Some(key) = file_key(&file)? {
        return Ok(LoadedKey { key, created: false, file: Some(file), keychain: false, other: None });
    }
    let key = fresh();
    write_key_file(dir, &file, &key)?;
    Ok(LoadedKey { key, created: true, file: Some(file), keychain: false, other: None })
}

/// The key from a file kept apart from the database (SECRETS_KEY_FILE, docs/plans/self-host.md, stage 1): a server's
/// own disk or a secret its container is given, never the data volume. It is only read: none there, or no key in it,
/// is an error and the gateway does not start. A new key would make a new home, and the old secrets would never open.
pub fn load_key_file(file: &Path) -> std::io::Result<LoadedKey> {
    let text = std::fs::read_to_string(file).map_err(|error| {
        std::io::Error::new(
            error.kind(),
            format!("the secrets' key {} (SECRETS_KEY_FILE) cannot be read: {error}", file.display()),
        )
    })?;
    let key = key_of(&text).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{} (SECRETS_KEY_FILE) holds no key: base64 of 32 bytes is expected", file.display()),
        )
    })?;
    Ok(LoadedKey { key, created: false, file: Some(file.to_path_buf()), keychain: false, other: None })
}

/// A key's text, as its file keeps it: for a copy of the home (backup.rs).
pub fn key_text(key: &Key) -> String {
    text_of(key)
}

/// A key read back from its text, as a copy of the home carries it.
pub fn key_from_text(text: &str) -> Option<Key> {
    key_of(text)
}

/// The key of a folder from where `place` keeps it. A folder whose key moved into the Keychain and is opened with
/// [`KeyPlace::File`] gets its key back into the file (keychain.rs).
pub fn load_key_in(dir: Option<&Path>, place: KeyPlace) -> std::io::Result<LoadedKey> {
    let Some(dir) = dir else { return load_key(None) };
    match (place, super::keychain::system()) {
        (KeyPlace::Keychain, Some(vault)) => super::keychain::in_vault(dir, vault),
        (_, vault) => match super::keychain::back_to_file(dir, vault)? {
            Some(loaded) => Ok(loaded),
            None => load_key(Some(dir)),
        },
    }
}

/// «…a1b2»: enough to tell two keys apart, never enough to use one.
pub fn hint(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() > 8 {
        format!("…{}", chars[chars.len() - 4..].iter().collect::<String>())
    } else {
        "…".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens_bound_to_the_id() {
        let key = load_key(None).unwrap().key;
        let sealed = seal(&key, "llm:claude:key", "sk-ant-secret");
        assert_eq!(open(&key, "llm:claude:key", &sealed).as_deref(), Some("sk-ant-secret"));
        assert_eq!(open(&key, "llm:other:key", &sealed), None, "moved to another row");
        let other = load_key(None).unwrap().key;
        assert_eq!(open(&other, "llm:claude:key", &sealed), None, "another key");
    }

    #[test]
    fn keeps_the_key_in_its_file_and_sets_a_broken_one_aside() {
        let dir = tempfile::tempdir().unwrap();
        let first = load_key(Some(dir.path())).unwrap();
        assert!(first.created);
        let again = load_key(Some(dir.path())).unwrap();
        assert!(!again.created);
        assert_eq!(first.key, again.key);
        std::fs::write(dir.path().join("secrets.key"), "not a key").unwrap();
        let fresh = load_key(Some(dir.path())).unwrap();
        assert!(fresh.created);
        assert!(std::fs::read_dir(dir.path()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("secrets.key.broken-")));
    }

    #[test]
    fn hints_only_the_end() {
        assert_eq!(hint("sk-ant-api03-abcd1234"), "…1234");
        assert_eq!(hint("short"), "…");
    }
}
