//! A working copy for somebody who may change it (docs/plans/file-marks.md, sections 9 and 10): an agent in its own
//! machine does not see the person's folders, so it gets a copy where it can write. The copy is bound to its file and
//! to the version it was made of: what is saved over it is the file's next version, and an old copy is never given as
//! the file of now.

use std::path::{Path, PathBuf};

use rusqlite::params;

use super::{clone, Coming, History, Step};
use crate::utils::time::now_ms;

/// A working copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub path: PathBuf,
    pub file: String,
    /// The version it was made of, or the last one that was saved over it and kept.
    pub version: u32,
    stamp: Option<String>,
    used_by: Option<String>,
}

fn stamp(path: &Path) -> Option<String> {
    clone::stamp_of(&[(path.to_path_buf(), String::new())]).map(|(stamp, _)| stamp)
}

impl History {
    fn copies(&self, tail: &str, values: &[&dyn rusqlite::ToSql]) -> Vec<Copied> {
        self.read(|c| {
            let sql = format!("SELECT path, file, version, stamp, used_by FROM file_history_copies {tail}");
            let mut asked = c.prepare(&sql)?;
            let rows = asked
                .query_map(values, |row| {
                    Ok(Copied {
                        path: PathBuf::from(row.get::<_, String>(0)?),
                        file: row.get(1)?,
                        version: row.get(2)?,
                        stamp: row.get(3)?,
                        used_by: row.get(4)?,
                    })
                })?
                .collect();
            rows
        })
    }

    fn write_copy(&self, copy: &Copied) {
        self.write(
            "INSERT OR REPLACE INTO file_history_copies (path, file, version, stamp, used_by, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![copy.path.to_string_lossy(), copy.file, copy.version, copy.stamp, copy.used_by, now_ms() as i64],
        );
    }

    /// A copy of the newest version of the file at `address`, which lies at `source`, in `folder`, for `used_by`. The
    /// file as it lies is kept first, so whatever is saved over the copy has a version before it. The same copy is given
    /// again while it is still that version; one that somebody else has is left to them. `go_on`: a version that waits for
    /// a press is this one's to go on from; else it gets the file as its folder has it.
    pub fn lend(
        &self,
        address: &str,
        source: &Path,
        folder: &Path,
        used_by: Option<&str>,
        go_on: bool,
    ) -> Option<PathBuf> {
        let _one = self.one();
        let file = self.as_it_lies(address, source, &Step::hand())?;
        // A newer version waits to be put into the folder: the work goes on from it.
        let newest = || self.open(&file.id, file.head)?.into_iter().next().map(|(held, _)| (held, file.head));
        let as_it_lies = (source.to_path_buf(), file.placed.unwrap_or(file.head));
        let (from, version) = newest().filter(|_| go_on && file.is_behind()).unwrap_or(as_it_lies);
        self.hand(&file.id, version, &from, folder, used_by)
    }

    /// The same of a thing that lies in no folder: what a tool gave, a picture of an answer.
    pub fn lend_kept(&self, file: &str, version: u32, folder: &Path, used_by: Option<&str>) -> Option<PathBuf> {
        let _one = self.one();
        let (from, _) = self.open(file, version)?.into_iter().next()?;
        self.hand(file, version, &from, folder, used_by)
    }

    fn hand(&self, file: &str, version: u32, from: &Path, folder: &Path, used_by: Option<&str>) -> Option<PathBuf> {
        let name = from.file_name()?.to_string_lossy().to_string();
        std::fs::create_dir_all(folder).ok()?;
        // Kept by its real place, and told as whoever asked names the folder.
        let told = |path: &Path| path.file_name().map(|name| folder.join(name));
        let real = folder.canonicalize().ok()?;
        let free = |copy: &Copied| copy.used_by.is_none() || copy.used_by.as_deref() == used_by;
        let as_given = |copy: &Copied| copy.stamp.is_some() && stamp(&copy.path) == copy.stamp;
        let mine = self.copies("WHERE file = ?1 ORDER BY at DESC", &[&file]);
        let mine: Vec<Copied> =
            mine.into_iter().filter(|copy| copy.path.parent() == Some(&real) && free(copy)).collect();
        if let Some(copy) = mine.iter().find(|copy| copy.version == version && as_given(copy)) {
            self.write_copy(&Copied { used_by: used_by.map(str::to_string), ..copy.clone() });
            return told(&copy.path);
        }
        // An older copy nobody changed since makes room for this one under the same name; else a free name.
        let path = match mine.into_iter().find(|copy| as_given(copy) || !copy.path.exists()) {
            Some(old) => {
                let _ = std::fs::remove_file(&old.path);
                old.path
            }
            None => free_name(&real, &name),
        };
        if let Err(error) = clone::copy(from, &path) {
            tracing::warn!(target: "files", "a working copy is not made: {error}");
            return None;
        }
        writable(&path);
        self.write_copy(&Copied {
            stamp: stamp(&path),
            path: path.clone(),
            file: file.to_string(),
            version,
            used_by: used_by.map(str::to_string),
        });
        told(&path)
    }

    /// The file at `address` as it lies there now is its newest version, or the one before what waits. A file met for
    /// the first time gets its number and its first version.
    pub fn as_lies(&self, address: &str, source: &Path, step: &Step) -> Option<super::File> {
        let _one = self.one();
        self.as_it_lies(address, source, step)
    }

    fn as_it_lies(&self, address: &str, source: &Path, step: &Step) -> Option<super::File> {
        let name = source.file_name()?.to_string_lossy().to_string();
        let parts = [(source.to_path_buf(), name)];
        let known = self.of_address(address);
        if let Some(file) = &known {
            // It waits to be replaced: what lies there is told apart at that press (put.rs).
            if file.is_behind() {
                return known;
            }
            // A page has more files than the one named: its result looks after them.
            if self.version(&file.id, file.head).is_some_and(|head| head.parts > 1) {
                return known;
            }
        }
        let coming = Coming { file: None, address, parts: &parts, placed: true, over: None };
        let kept = self.keep_one(&coming, step)?;
        self.file(&kept.file)
    }

    /// The working copy that lies at this place.
    pub fn copy_at(&self, place: &Path) -> Option<Copied> {
        let place = place.canonicalize().ok()?;
        self.copies("WHERE path = ?1", &[&place.to_string_lossy()]).pop()
    }

    /// What was saved over a working copy is this version now.
    pub fn copy_is(&self, place: &Path, file: &str, version: u32, used_by: Option<&str>) {
        let Ok(path) = place.canonicalize() else { return };
        let used_by = used_by.map(str::to_string);
        self.write_copy(&Copied { stamp: stamp(&path), path, file: file.into(), version, used_by });
    }

    /// The copies somebody has that were changed since they were given or kept.
    pub fn changed_copies(&self, used_by: &str) -> Vec<Copied> {
        let mine = self.copies("WHERE used_by = ?1 ORDER BY path", &[&used_by]);
        mine.into_iter().filter(|copy| stamp(&copy.path).is_some_and(|now| Some(now) != copy.stamp)).collect()
    }

    /// Whoever had working copies is done with them.
    pub fn given_back(&self, used_by: &str) {
        self.write("UPDATE file_history_copies SET used_by = NULL WHERE used_by = ?1", &[&used_by]);
    }

    /// Who has working copies now.
    pub fn users(&self) -> Vec<String> {
        self.read(|c| {
            let mut asked = c.prepare("SELECT DISTINCT used_by FROM file_history_copies WHERE used_by IS NOT NULL")?;
            let rows = asked.query_map([], |row| row.get(0))?.collect();
            rows
        })
    }
}

/// A name nobody has in the folder: « (2)» before the extension when it is taken.
pub(super) fn free_name(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    // «Договор (2).docx» copied once more is «Договор (3).docx».
    let numbered = stem.strip_suffix(')').and_then(|rest| rest.rsplit_once(" ("));
    let stem = numbered.filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(stem, |(stem, _)| stem);
    let taken = |path: &Path| path.symlink_metadata().is_ok();
    let as_it_is = folder.join(name);
    if !taken(&as_it_is) {
        return as_it_is;
    }
    let mut n = 2;
    loop {
        let path = folder.join(format!("{stem} ({n}){extension}"));
        if !taken(&path) {
            return path;
        }
        n += 1;
    }
}

/// A copy of a file closed for writing is to be written all the same.
fn writable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mode = meta.permissions().mode();
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o600));
        }
    }
    #[cfg(not(unix))]
    if let Ok(meta) = std::fs::metadata(path) {
        let mut rights = meta.permissions();
        rights.set_readonly(false);
        let _ = std::fs::set_permissions(path, rights);
    }
}
