//! The hash of a version (docs/plans/file-marks.md, section 7): the SHA-256 of a file alone, as `shasum -a 256` says it,
//! and of a page the one of the list of its files. It stands beside the bytes and is not their name: a version stays a
//! plain file that is opened, played and cloned.
//!
//! - It is counted once for a version, on a thread of its own: a film is read whole, and no work waits for that.
//! - It is asked before a version goes back anywhere: bytes spoilt on the disk never take the place of a good file. A
//!   version not counted yet is taken as it is.

use std::collections::HashSet;
use std::io::{ErrorKind, Read, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use rusqlite::params;
use sha2::{Digest, Sha256};

use super::{History, Version};

const PIECE: usize = 1024 * 1024;

fn of_file(place: &Path) -> Result<String> {
    let mut file = std::fs::File::open(place)?;
    let (mut hash, mut piece) = (Sha256::new(), vec![0; PIECE]);
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(hex::encode(hash.finalize())),
            Ok(read) => hash.update(&piece[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// The hash of a version's files. Of several: of their hashes and names, one a line, in the order of the names.
pub(super) fn of_parts(parts: &[(PathBuf, String)]) -> Result<String> {
    if let [(place, _)] = parts {
        return of_file(place);
    }
    let mut each = Vec::new();
    for (place, name) in parts {
        each.push((name, of_file(place)?));
    }
    each.sort();
    let list: String = each.iter().map(|(name, hash)| format!("{hash}  {name}\n")).collect();
    Ok(hex::encode(Sha256::digest(list.as_bytes())))
}

impl History {
    /// Counts what is not counted yet, aside. Many versions kept in a row start it once.
    pub(super) fn count_later(&self) {
        let Some(me) = self.me.upgrade().filter(|_| !self.called.swap(true, Ordering::SeqCst)) else { return };
        std::thread::spawn(move || me.count_hashes());
    }

    /// Every version whose bytes are here gets its hash, the small ones first. The history is not held while the files
    /// are read: a version that changed meanwhile is counted again.
    pub fn count_hashes(&self) {
        let _turn = self.counting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.called.store(false, Ordering::SeqCst);
        let mut tried = HashSet::new();
        loop {
            let mut rows = self.version_rows("WHERE kept IS NOT NULL AND hash IS NULL ORDER BY bytes, at", &[]);
            rows.retain(|row| tried.insert((row.file.clone(), row.version, row.at, row.stamp.clone())));
            if rows.is_empty() {
                return;
            }
            for row in rows {
                self.count_one(&row);
            }
        }
    }

    fn count_one(&self, row: &Version) {
        // Cleaned away or written anew meanwhile: it has another row by now, or none.
        let Some(parts) = self.files_of(row) else { return };
        let hash = match of_parts(&parts) {
            Ok(hash) => hash,
            Err(error) => {
                tracing::warn!(target: "files", "{}: version {} is not read: {error}", row.file, row.version);
                return;
            }
        };
        let _one = self.one();
        self.write(
            "UPDATE file_history_versions SET hash = ?6
             WHERE file = ?1 AND version = ?2 AND at = ?3 AND stamp IS ?4 AND kept = ?5 AND hash IS NULL",
            params![row.file, row.version, row.at as i64, row.stamp, row.kept, hash],
        );
    }

    /// Whether a version's bytes are not what they were when it was kept.
    pub fn is_spoilt(&self, file: &str, version: u32) -> bool {
        let Some(row) = self.version(file, version) else { return false };
        let (Some(hash), Some(parts)) = (&row.hash, self.files_of(&row)) else { return false };
        let spoilt = of_parts(&parts).is_ok_and(|now| now != *hash);
        if spoilt {
            tracing::warn!(target: "files", "{file}: version {version} is spoilt on the disk");
        }
        spoilt
    }
}
