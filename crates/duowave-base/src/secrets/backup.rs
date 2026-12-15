//! An encrypted copy of a home (docs/plans/self-host.md, stage 1): its database and its secrets' key in one file,
//! sealed with a passphrase, to be kept off the server. Whoever holds the file and not the passphrase reads nothing;
//! whoever has both gets the home back on another machine (`duowave backup`, `duowave restore`).
//!
//! The file: `DWBACKUP1\n`, the scrypt salt (16 bytes), the nonce (12), then AES-256-GCM of: the key's text length
//! (u32, little end), the key's text, the database. The magic line is the cipher's associated data, so another
//! format is never read as this one. The cipher's key is scrypt of the passphrase (N = 2^16, r = 8, p = 1: 64 MB).

use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

use crate::utils::ids::random_bytes;

/// The first line of every copy.
pub const MAGIC: &[u8] = b"DWBACKUP1\n";
/// The shortest passphrase taken: the copy leaves the server, so only the passphrase guards it.
pub const SHORTEST: usize = 12;
const SALT: usize = 16;
const NONCE: usize = 12;
const LOG_N: u8 = 16;

/// What went wrong with a copy, in words for the command line.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CopyError {
    #[error("the passphrase is shorter than {SHORTEST} characters")]
    ShortPassphrase,
    #[error("this is not a DuoWave copy")]
    NotACopy,
    #[error("the passphrase does not open this copy, or the copy is damaged")]
    WrongPassphrase,
}

fn cipher_of(passphrase: &str, salt: &[u8]) -> Aes256Gcm {
    let params = scrypt::Params::new(LOG_N, 8, 1).expect("the scrypt parameters are valid");
    let mut key = [0u8; 32];
    scrypt::scrypt(passphrase.as_bytes(), salt, &params, &mut key).expect("a 32-byte output is valid");
    Aes256Gcm::new_from_slice(&key).expect("a 32-byte key")
}

/// A copy of the database with its key, sealed with the passphrase.
pub fn seal_copy(passphrase: &str, key_text: &str, database: &[u8]) -> Result<Vec<u8>, CopyError> {
    if passphrase.chars().count() < SHORTEST {
        return Err(CopyError::ShortPassphrase);
    }
    let (salt, nonce) = (random_bytes(SALT), random_bytes(NONCE));
    let key = key_text.trim().as_bytes();
    let mut plain = Vec::with_capacity(4 + key.len() + database.len());
    plain.extend_from_slice(&(key.len() as u32).to_le_bytes());
    plain.extend_from_slice(key);
    plain.extend_from_slice(database);
    let nonce_of = Nonce::try_from(&nonce[..]).expect("a 12-byte nonce");
    let sealed = cipher_of(passphrase, &salt)
        .encrypt(&nonce_of, Payload { msg: &plain, aad: MAGIC })
        .map_err(|_| CopyError::NotACopy)?;
    let mut copy = Vec::with_capacity(MAGIC.len() + SALT + NONCE + sealed.len());
    copy.extend_from_slice(MAGIC);
    copy.extend_from_slice(&salt);
    copy.extend_from_slice(&nonce);
    copy.extend_from_slice(&sealed);
    Ok(copy)
}

/// The key's text and the database of a copy.
pub fn open_copy(passphrase: &str, copy: &[u8]) -> Result<(String, Vec<u8>), CopyError> {
    let rest = copy.strip_prefix(MAGIC).ok_or(CopyError::NotACopy)?;
    if rest.len() < SALT + NONCE + 16 {
        return Err(CopyError::NotACopy);
    }
    let (salt, rest) = rest.split_at(SALT);
    let (nonce, sealed) = rest.split_at(NONCE);
    let nonce = Nonce::try_from(nonce).map_err(|_| CopyError::NotACopy)?;
    let plain = cipher_of(passphrase, salt)
        .decrypt(&nonce, Payload { msg: sealed, aad: MAGIC })
        .map_err(|_| CopyError::WrongPassphrase)?;
    let length = plain.get(..4).ok_or(CopyError::NotACopy)?;
    let length = u32::from_le_bytes(length.try_into().map_err(|_| CopyError::NotACopy)?) as usize;
    let key = plain.get(4..4 + length).ok_or(CopyError::NotACopy)?;
    let key = String::from_utf8(key.to_vec()).map_err(|_| CopyError::NotACopy)?;
    Ok((key, plain[4 + length..].to_vec()))
}

/// A whole, consistent copy of a database file into `into` (a file that is not there yet), while the gateway may be
/// writing to it: SQLite's own `VACUUM INTO`, read-only, so no migration runs and nothing in the home changes.
pub fn snapshot(database: &Path, into: &Path) -> rusqlite::Result<()> {
    let connection = rusqlite::Connection::open_with_flags(
        database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.execute("VACUUM INTO ?1", [into.to_string_lossy()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy opens with its passphrase only, and gives back the key and the database as they were.
    #[test]
    fn a_copy_opens_with_its_passphrase_only() {
        let copy = seal_copy("длинная фраза дома", "a2V5", b"SQLite format 3\0...").unwrap();
        assert!(copy.starts_with(MAGIC));
        assert_eq!(open_copy("длинная фраза дома", &copy), Ok(("a2V5".into(), b"SQLite format 3\0...".to_vec())));
        assert_eq!(open_copy("другая фраза дома", &copy), Err(CopyError::WrongPassphrase));
        assert_eq!(open_copy("длинная фраза дома", b"SQLite format 3"), Err(CopyError::NotACopy));
        let mut broken = copy.clone();
        *broken.last_mut().unwrap() ^= 1;
        assert_eq!(open_copy("длинная фраза дома", &broken), Err(CopyError::WrongPassphrase));
        assert_eq!(seal_copy("коротко", "a2V5", b""), Err(CopyError::ShortPassphrase));
    }

    /// The database is copied while it is open for writing, read-only, and the copy reads.
    #[test]
    fn a_snapshot_of_an_open_database_reads() {
        let dir = std::env::temp_dir().join(format!("duowave-backup-{}", crate::utils::time::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("home.sqlite");
        let open = rusqlite::Connection::open(&file).unwrap();
        open.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE notes (text TEXT); INSERT INTO notes VALUES ('да');")
            .unwrap();
        let copy = dir.join("copy.sqlite");
        snapshot(&file, &copy).unwrap();
        let read: String = rusqlite::Connection::open(&copy)
            .unwrap()
            .query_row("SELECT text FROM notes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(read, "да");
        drop(open);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
