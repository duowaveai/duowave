//! The history of files (docs/plans/file-marks.md, sections 7–10).
//!
//! - **A file has a number** (`f-…`) and versions. A version is all its files: one, or a page with its pictures. The
//!   bytes lie in `DATA_DIR/file-history/<file>/<version>/`, the rows in the base (migration 0041). Where the bytes of a
//!   version lie is known to its row alone (`kept`).
//! - **A step** is one thing done with files: a run, a change by hand, a press of a person. What it changed are its
//!   changes. A step never changes later but by the same run going on, and a way back is a step of its own.
//! - **Nothing is lost:** before a run its files are set aside (`before.rs`), so the first change has a version before
//!   it; a working copy is bound to its file (`lend.rs`); a file in a person's folder is replaced by their press alone,
//!   and what was there is kept first (`put.rs`).
//! - **What stays** is for `keep.rs` to say: so many versions, so much room.
//! - **What was kept is what comes back:** each version has a hash, counted aside (`hash.rs`), and bytes spoilt on the
//!   disk never go back into a folder.
//! - **It knows no chats and no tasks.** Whoever uses it gives a label, a key for a step, the words, and a piece of JSON
//!   that is kept and not read. With no folder of its own (a station) it keeps nothing and answers so.
//! - **Rule 4:** a step of files is the event `file.step`; the tables hold what is now.

mod before;
pub mod clone;
pub mod diff;
mod hash;
mod keep;
mod lend;
pub mod mark;
mod put;
mod store;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use serde_json::{json, Value};

pub use before::left_out;
pub use keep::Limits;
pub use lend::Copied;
pub use put::{same_sort, Going, No};
pub use store::{File, Version};

use crate::course::{self, kinds, Event, How};
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

/// The folder of the history in DATA_DIR.
pub const FOLDER: &str = "file-history";
/// Where a run's files are set aside, inside it.
const BEFORE: &str = ".before";

/// What a step was.
pub mod what {
    pub const RUN: &str = "run";
    pub const HAND: &str = "hand";
    pub const CAME: &str = "came";
    pub const PUT: &str = "put";
    pub const BESIDE: &str = "beside";
    pub const BACK: &str = "back";
    pub const RESTORED: &str = "restored";
    /// What a step did to one file.
    pub const MADE: &str = "made";
    pub const CHANGED: &str = "changed";
    pub const REMOVED: &str = "removed";
    pub const MOVED: &str = "moved";
    pub const RETURNED: &str = "returned";
}

/// One thing done with files.
#[derive(Debug, Clone)]
pub struct Step {
    /// The same key is the same step: a run writes several times.
    pub key: Option<String>,
    pub what: &'static str,
    /// Whose history it is a part of.
    pub label: Option<String>,
    /// As in the event log.
    pub who: String,
    pub how: How,
    pub course: Option<String>,
    pub words: Option<String>,
    /// Kept, and not read here.
    pub data: Value,
}

impl Step {
    pub fn new(what: &'static str, who: impl Into<String>, how: How) -> Step {
        Step { key: None, what, label: None, who: who.into(), how, course: None, words: None, data: Value::Null }
    }

    /// Found changed, and nobody knows by whom.
    pub fn hand() -> Step {
        Step::new(what::HAND, course::HOUSEHOLD, How::Seen)
    }

    pub fn key(mut self, key: impl Into<String>) -> Step {
        self.key = Some(key.into());
        self
    }

    pub fn label(mut self, label: Option<String>) -> Step {
        self.label = label;
        self
    }

    pub fn course(mut self, course: Option<String>) -> Step {
        self.course = course;
        self
    }

    pub fn words(mut self, words: Option<String>) -> Step {
        self.words = words;
        self
    }

    pub fn data(mut self, data: Value) -> Step {
        self.data = data;
        self
    }
}

/// A version's files: each one's place and its name in the version, the one it begins with first.
pub type Parts = Vec<(PathBuf, String)>;

/// A file as it comes to its history.
#[derive(Debug, Clone)]
pub struct Coming<'a> {
    /// Its number, when it is known already.
    pub file: Option<&'a str>,
    /// What it is the same by.
    pub address: &'a str,
    pub parts: &'a [(PathBuf, String)],
    /// Whether these very bytes lie at its address.
    pub placed: bool,
    /// The version of the same step they take the place of.
    pub over: Option<u32>,
}

/// What a file became.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub file: String,
    pub version: u32,
    pub bytes: u64,
    /// A new version, or a new content of the one named; not: it was there already.
    pub new: bool,
}

/// The history of the home's files.
pub struct History {
    db: Arc<Db>,
    /// DATA_DIR; none: nothing is kept (a station).
    data: Option<PathBuf>,
    limits: Limits,
    me: Weak<History>,
    /// One change at a time.
    one: Mutex<()>,
    /// One count of hashes at a time, and whether the next one is called already.
    counting: Mutex<()>,
    called: AtomicBool,
}

impl History {
    pub fn new(db: Arc<Db>, data: Option<PathBuf>) -> Arc<History> {
        History::within(db, data, Limits::default())
    }

    pub fn within(db: Arc<Db>, data: Option<PathBuf>, limits: Limits) -> Arc<History> {
        Arc::new_cyclic(|me| History {
            db,
            data,
            limits,
            me: me.clone(),
            one: Mutex::new(()),
            counting: Mutex::new(()),
            called: AtomicBool::new(false),
        })
    }

    fn one(&self) -> MutexGuard<'_, ()> {
        self.one.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether a history is kept here at all.
    pub fn keeps(&self) -> bool {
        self.data.is_some()
    }

    pub fn data(&self) -> Option<&Path> {
        self.data.as_deref()
    }

    fn root(&self) -> Option<PathBuf> {
        self.data.as_ref().map(|data| data.join(FOLDER))
    }

    // ───────── What comes ─────────

    /// A file as it is now: its next version, or its first. With what it was before the step, when that was set aside
    /// and nobody has kept it. The same content again is no new version. None: nothing is kept here, or it is gone.
    pub fn keep(&self, coming: &Coming, step: &Step) -> Option<Kept> {
        let _one = self.one();
        let kept = self.keep_one(coming, step)?;
        if step.key.is_none() && kept.new {
            self.tell(step, 1, 0);
        }
        Some(kept)
    }

    fn keep_one(&self, coming: &Coming, step: &Step) -> Option<Kept> {
        self.data.as_ref()?;
        let (stamp, bytes) = clone::stamp_of(coming.parts)?;
        let known = coming.file.and_then(|id| self.file(id)).or_else(|| self.of_address(coming.address));
        let mut file = known.unwrap_or_else(|| self.new_file(coming, step));
        let kept = |file: &File, version: u32, new: bool| Kept { file: file.id.clone(), version, bytes, new };
        let over = coming.over.filter(|over| *over == file.head);
        if let Some(over) = over.and_then(|over| self.version(&file.id, over)) {
            let same = self.holds(&over, coming.parts);
            if !same {
                self.replace_version(&over, coming.parts, &stamp, bytes);
            }
            self.lies(&mut file, coming, over.version);
            return Some(kept(&file, over.version, !same));
        }
        if let Some(original) = step.key.as_deref().and_then(|key| self.original(key, coming)) {
            let head = self.version(&file.id, file.head);
            if !head.is_some_and(|head| self.holds(&head, &original.parts)) {
                let at = original.at.min(now_ms().saturating_sub(1));
                let version = self.add_version(&mut file, &original.parts, (&original.stamp, original.bytes), at, None);
                file.placed = version.or(file.placed);
            }
        }
        if let Some(head) = self.version(&file.id, file.head).filter(|head| self.holds(head, coming.parts)) {
            self.lies(&mut file, coming, head.version);
            return Some(kept(&file, head.version, false));
        }
        let version = self.add_version(&mut file, coming.parts, (&stamp, bytes), now_ms(), Some(step))?;
        self.lies(&mut file, coming, version);
        self.trim(&file);
        Some(kept(&file, version, true))
    }

    fn new_file(&self, coming: &Coming, step: &Step) -> File {
        File {
            id: format!("f-{}", random_hex(6)),
            address: coming.address.to_string(),
            name: coming.parts.first().map(|(_, name)| name.clone()).unwrap_or_default(),
            came: step.what.to_string(),
            label: step.label.clone(),
            head: 0,
            placed: None,
            disk: None,
            made_from: None,
            created_at: now_ms(),
            removed_at: None,
        }
    }

    /// Its bytes lie at its address from now on, when these are they.
    fn lies(&self, file: &mut File, coming: &Coming, version: u32) {
        let before = file.clone();
        if coming.placed {
            let meta = coming.parts.first().and_then(|(place, _)| std::fs::metadata(place).ok());
            file.placed = Some(version);
            file.address = coming.address.to_string();
            file.disk = meta.as_ref().and_then(clone::disk_number);
            file.removed_at = None;
            if let Some((_, name)) = coming.parts.first() {
                file.name = name.clone();
            }
        }
        if *file != before {
            self.write_file(file);
        }
    }

    /// Whether a version holds the very content of these files. The same sizes and times are the same content of a big
    /// file; a small one is read.
    fn holds(&self, version: &Version, parts: &[(PathBuf, String)]) -> bool {
        let Some((stamp, bytes)) = clone::stamp_of(parts) else { return false };
        let same_stamp = version.stamp.as_deref() == Some(stamp.as_str());
        if version.bytes != bytes {
            return false;
        }
        match self.files_of(version) {
            Some(held) if !same_stamp || bytes <= READ_WHOLE => {
                held.len() == parts.len()
                    && parts.iter().all(|(place, name)| {
                        // A file alone is the same under any name.
                        let named = |held_as: &String| held_as == name || parts.len() == 1;
                        held.iter().any(|(copy, held_as)| named(held_as) && clone::same_bytes(place, copy))
                    })
            }
            _ => same_stamp && version.parts as usize == parts.len(),
        }
    }

    /// Whether the newest version of a file, or the one named, holds the very content of these files.
    pub fn is(&self, file: &str, version: u32, parts: &[(PathBuf, String)]) -> bool {
        self.version(file, version).is_some_and(|version| self.holds(&version, parts))
    }

    /// A version's files written to where their thing lies, the one it begins with at `place`; where each lies now.
    pub fn lay(&self, parts: &[(PathBuf, String)], place: &Path) -> std::io::Result<Parts> {
        put::put_parts(parts, place)?;
        Ok(put::named(parts, place))
    }

    // ───────── Bytes ─────────

    /// The folder a version's bytes lie in. None: they are not kept.
    pub fn folder(&self, file: &str, version: u32) -> Option<PathBuf> {
        self.folder_of(&self.version(file, version)?)
    }

    fn folder_of(&self, version: &Version) -> Option<PathBuf> {
        let kept = version.kept.as_deref()?;
        // Only a folder of the history's own naming, or of the results' as they stood before it.
        let ours =
            [FOLDER, "results"].iter().any(|top| kept.strip_prefix(top).is_some_and(|rest| rest.starts_with('/')));
        (ours && !kept.split('/').any(|part| part == "..")).then(|| self.data.as_ref().map(|data| data.join(kept)))?
    }

    /// A version as files on the disk, the one it begins with first: opened, played from any second, compared.
    pub fn open(&self, file: &str, version: u32) -> Option<Parts> {
        self.files_of(&self.version(file, version)?)
    }

    fn files_of(&self, version: &Version) -> Option<Parts> {
        let folder = self.folder_of(version)?;
        // Of a version kept as a result before the history began nobody wrote how many files it has.
        if version.parts <= 1 && version.stamp.is_some() {
            let file = folder.join(&version.name);
            return file.is_file().then(|| vec![(file, version.name.clone())]);
        }
        let mut found = Vec::new();
        below(&folder, "", &mut found);
        found.sort_by(|(_, one), (_, two)| (one != &version.name, one).cmp(&(two != &version.name, two)));
        found.first().is_some_and(|(_, name)| *name == version.name).then_some(found)
    }

    /// Writes a version's bytes; where they lie, below DATA_DIR. None: they are not kept, or not yet.
    fn write_bytes(&self, file: &str, version: u32, parts: &[(PathBuf, String)], stamp: (&str, u64)) -> Option<String> {
        let (stamp, bytes) = stamp;
        if bytes > self.room() {
            tracing::info!(target: "files", "{file}: version {version} is too big to be kept: {bytes} bytes");
            return None;
        }
        let root = self.root()?;
        let new = root.join(format!(".new-{}", random_hex(6)));
        let kept = format!("{FOLDER}/{file}/{version}");
        let slow = bytes > self.limits.slow;
        match write_parts(&new, parts, !slow) {
            Ok(true) => {}
            // A film on a disk that shares nothing is copied beside the work, which does not wait for it.
            Ok(false) => {
                let (me, parts) = (self.me.upgrade()?, parts.to_vec());
                let (file, stamp) = (file.to_string(), stamp.to_string());
                std::thread::spawn(move || me.write_later(&file, version, &parts, &stamp, &new));
                return None;
            }
            Err(error) => {
                tracing::warn!(target: "files", "{file}: version {version} is not kept: {error}");
                let _ = std::fs::remove_dir_all(&new);
                return None;
            }
        }
        match into_place(&new, &root.join(file).join(version.to_string())) {
            Ok(()) => Some(kept),
            Err(error) => {
                tracing::warn!(target: "files", "{file}: version {version} is not kept: {error}");
                let _ = std::fs::remove_dir_all(&new);
                None
            }
        }
    }

    fn write_later(&self, file: &str, version: u32, parts: &[(PathBuf, String)], stamp: &str, new: &Path) {
        let _ = std::fs::remove_dir_all(new);
        let written = write_parts(new, parts, true);
        let _one = self.one();
        // Changed while it was read: the copy is of neither.
        let still = clone::stamp_of(parts).is_some_and(|(now, _)| now == stamp);
        let wanted =
            self.version(file, version).filter(|row| row.kept.is_none() && row.stamp.as_deref() == Some(stamp));
        let to = self.root().map(|root| root.join(file).join(version.to_string()));
        if let (Ok(true), true, Some(mut row), Some(to)) = (written, still, wanted, to) {
            if into_place(new, &to).is_ok() {
                row.kept = Some(format!("{FOLDER}/{file}/{version}"));
                self.write_version(&row);
                self.count_later();
                return;
            }
        }
        tracing::warn!(target: "files", "{file}: version {version} is not kept");
        let _ = std::fs::remove_dir_all(new);
    }

    /// The next version of a file, with the step that made it.
    fn add_version(
        &self,
        file: &mut File,
        parts: &[(PathBuf, String)],
        stamp: (&str, u64),
        at: u64,
        step: Option<&Step>,
    ) -> Option<u32> {
        let version = file.head + 1;
        let row = Version {
            file: file.id.clone(),
            version,
            at,
            made_from: Some(file.head).filter(|head| *head > 0),
            name: parts.first().map(|(_, name)| name.clone())?,
            parts: parts.len() as u32,
            bytes: stamp.1,
            stamp: Some(stamp.0.to_string()),
            kept: self.write_bytes(&file.id, version, parts, stamp),
            hash: None,
        };
        let from = Some(file.head).filter(|head| *head > 0);
        file.head = version;
        let written = self.insert(file, &row, step.map(|step| (step, from)));
        if let Err(error) = written {
            tracing::warn!(target: "files", "{}: version {version} is not written: {error}", file.id);
            file.head -= 1;
            if let Some(folder) = self.folder_of(&row) {
                let _ = std::fs::remove_dir_all(folder);
            }
            return None;
        }
        if row.is_kept() {
            self.count_later();
        }
        Some(version)
    }

    /// Another content of the same version: the same step wrote it again.
    fn replace_version(&self, version: &Version, parts: &[(PathBuf, String)], stamp: &str, bytes: u64) {
        let old = self.folder_of(version);
        let mut row = version.clone();
        (row.at, row.stamp, row.bytes, row.parts) = (now_ms(), Some(stamp.to_string()), bytes, parts.len() as u32);
        row.name = parts.first().map(|(_, name)| name.clone()).unwrap_or(row.name);
        row.kept = self.write_bytes(&version.file, version.version, parts, (stamp, bytes));
        row.hash = None;
        if let Some(old) = old.filter(|old| self.folder_of(&row).as_ref() != Some(old)) {
            let _ = std::fs::remove_dir_all(old);
        }
        self.write_version(&row);
        if row.is_kept() {
            self.count_later();
        }
    }

    /// The event of a step: how many files it changed, how many of them are not in it.
    fn tell(&self, step: &Step, files: usize, left_out: usize) {
        let course = step.course.clone().or_else(course::current).unwrap_or_else(|| course::NONE.into());
        let mut data = json!({ "what": step.what, "files": files });
        if left_out > 0 {
            data["leftOut"] = json!(left_out);
        }
        let mut event = Event::new(course, kinds::FILE_STEP, step.who.clone(), step.how).data(data);
        if let Some(work) = step.data.get("work").and_then(Value::as_str) {
            event = event.work(work);
        }
        self.db.course().write(event);
    }
}

/// A file up to this is read to be compared; of a bigger one the same size and time are enough.
const READ_WHOLE: u64 = 2 * 1024 * 1024;

/// Writes files into a new folder. `false`: the disk shares nothing and a slow copy was not wanted; nothing is there.
fn write_parts(new: &Path, parts: &[(PathBuf, String)], slow_too: bool) -> std::io::Result<bool> {
    std::fs::create_dir_all(new)?;
    for (place, name) in parts {
        let to = new.join(name);
        to.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        if !clone::clone(place, &to)? {
            if !slow_too {
                std::fs::remove_dir_all(new)?;
                return Ok(false);
            }
            std::fs::copy(place, &to)?;
        }
    }
    Ok(true)
}

fn into_place(new: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    to.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::rename(new, to)
}

const SYSTEMS_OWN: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// Every file below a folder of ours with its name there.
fn below(folder: &Path, under: &str, found: &mut Parts) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let name = if under.is_empty() { name } else { format!("{under}/{name}") };
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => below(&entry.path(), &name, found),
            // What a system leaves in a folder somebody looked into is no part of the version.
            Ok(kind) if kind.is_file() && !SYSTEMS_OWN.iter().any(|own| entry.file_name() == *own) => {
                found.push((entry.path(), name));
            }
            _ => {}
        }
    }
}
