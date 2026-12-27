//! Into a person's folder, beside it, and the way back (docs/plans/file-marks.md, section 10). Only a person's press
//! comes here. Nothing of theirs is lost on any step: what lies there is kept first, the new file takes its place by one
//! rename, and of several files either all go or none.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::lend::free_name;
use super::{clone, what, Coming, File, History, Step};
use crate::utils::time::now_ms;

/// A version that goes to where its file lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Going {
    pub file: String,
    pub version: u32,
    /// Its place in the folder.
    pub place: PathBuf,
}

/// Why a file did not go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// There is nothing to put: the version's bytes are not kept, or the folder is gone.
    Gone,
    /// The version's bytes were spoilt on the disk since it was kept.
    Spoilt,
    /// The person changed the file there meanwhile.
    Changed,
    /// Another kind of file: a JPEG does not take the place of a PNG.
    Other,
    /// No room to keep what lies there.
    NoRoom,
    /// Another program holds it open.
    Busy,
    /// Nothing may be written there.
    Closed,
    Failed(String),
}

impl From<std::io::Error> for No {
    fn from(error: std::io::Error) -> No {
        match error.kind() {
            ErrorKind::NotFound => No::Gone,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => No::NoRoom,
            ErrorKind::PermissionDenied if cfg!(windows) => No::Busy,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => No::Closed,
            ErrorKind::ResourceBusy => No::Busy,
            _ => No::Failed(error.to_string()),
        }
    }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, extension)| extension.to_lowercase()).unwrap_or_default()
}

/// Whether a file of one name may take the place of the other: the same kind of file.
pub fn same_sort(one: &str, two: &str) -> bool {
    let sort = |name: &str| match extension(name).as_str() {
        "jpeg" => "jpg".to_string(),
        "htm" => "html".to_string(),
        other => other.to_string(),
    };
    sort(one) == sort(two)
}

impl History {
    /// Whether a version of a file is newer than the one in its folder: it waits for its person's word. Put beside, it
    /// waits for nothing.
    pub fn waits(&self, file: &File, version: u32) -> bool {
        file.placed.is_some_and(|placed| placed < version)
            && self.last_change(&file.id, what::BESIDE).is_none_or(|(_, to)| to != Some(version))
    }

    /// The version that lay in the folder before what lies there now was put, when it can go back.
    pub fn before_put(&self, file: &File) -> Option<u32> {
        let (from, to) = self.last_change(&file.id, what::PUT)?;
        let from = from.filter(|_| to.is_some() && file.placed == to)?;
        self.version(&file.id, from).filter(|version| version.is_kept()).map(|version| version.version)
    }

    /// Whether what lies at a place is the version the history says is there.
    fn as_placed(&self, file: &File, place: &Path) -> bool {
        let placed = file.placed.and_then(|placed| self.version(&file.id, placed));
        placed.is_some_and(|version| self.holds(&version, &[(place.to_path_buf(), version.name.clone())]))
    }

    /// «Заменить в папке»: each version takes its file's place. `anyway`: also where the person changed the file
    /// meanwhile; what they changed is kept as a version before it. The version that lies there now, for each. On a
    /// refusal nothing is changed: which of them it was, and why.
    pub fn put(&self, goings: &[Going], anyway: bool, step: &Step) -> Result<Vec<u32>, (usize, No)> {
        let _one = self.one();
        let mut files = Vec::new();
        for (at, going) in goings.iter().enumerate() {
            let file = self.file(&going.file).ok_or((at, No::Gone))?;
            let version = self.version(&going.file, going.version).ok_or((at, No::Gone))?;
            let parts = self.open(&going.file, going.version).ok_or((at, No::Gone))?;
            if !going.place.parent().is_some_and(Path::is_dir) {
                return Err((at, No::Gone));
            }
            if !same_sort(&version.name, &going.place.to_string_lossy()) {
                return Err((at, No::Other));
            }
            let there = going.place.exists();
            let changed = there && !self.as_placed(&file, &going.place);
            // It may lie there already: the hub stopped between the rename and the row.
            let done = there && self.holds(&version, &named(&parts, &going.place));
            if changed && !done && !anyway {
                return Err((at, No::Changed));
            }
            if !done && self.is_spoilt(&going.file, going.version) {
                return Err((at, No::Spoilt));
            }
            files.push((file, parts, there, changed && !done));
        }
        // What lies there is kept, whatever its size: only then anything is replaced.
        let mut before = Vec::new();
        for (at, ((file, _, there, changed), going)) in files.iter_mut().zip(goings).enumerate() {
            before.push(self.keep_what_lies(file, &going.place, *there, *changed).map_err(|no| (at, no))?);
        }
        for (at, ((_, parts, ..), going)) in files.iter().zip(goings).enumerate() {
            if let Err(error) = put_parts(parts, &going.place) {
                for (back, held) in goings[..at].iter().zip(&before).rev() {
                    let put_back = match held.and_then(|held| self.open(&back.file, held)) {
                        Some(parts) => put_parts(&parts, &back.place),
                        None => std::fs::remove_file(&back.place),
                    };
                    if let Err(error) = put_back {
                        tracing::warn!(target: "files", "{} is not put back: {error}", back.file);
                    }
                }
                return Err((at, No::from(error)));
            }
        }
        let mut now = Vec::new();
        let mut changes = Vec::new();
        for (((file, _, _, changed), going), held) in files.iter_mut().zip(goings).zip(&before) {
            // The person's own change became the newest version meanwhile: what was put goes after it.
            let version =
                if *changed { self.again(file, going.version).unwrap_or(going.version) } else { going.version };
            self.lies_at(file, &going.place, version);
            changes.push((file.id.clone(), *held, version));
            now.push(version);
        }
        let changes: Vec<_> =
            changes.iter().map(|(file, from, to)| (file.as_str(), what::PUT, *from, Some(*to))).collect();
        self.change(step, &changes);
        Ok(now)
    }

    /// What lies at a file's place is one of its versions, with its bytes here. Which one; none: nothing lies there.
    fn keep_what_lies(&self, file: &mut File, place: &Path, there: bool, changed: bool) -> Result<Option<u32>, No> {
        if !there {
            return Ok(None);
        }
        let name = place.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        let parts = [(place.to_path_buf(), name)];
        let (stamp, bytes) = clone::stamp_of(&parts).ok_or(No::Gone)?;
        let version = match file.placed.filter(|_| !changed) {
            Some(placed) => placed,
            None => self.add_version(file, &parts, (&stamp, bytes), now_ms(), Some(&Step::hand())).ok_or(No::NoRoom)?,
        };
        let row = self.version(&file.id, version).ok_or(No::Gone)?;
        if row.is_kept() && self.files_of(&row).is_some() {
            return Ok(Some(version));
        }
        // Too big for the rules, or being copied: this one is kept all the same. The two names of one file cost
        // nothing, and the folder's name goes to the new one.
        let root = self.root().ok_or(No::Gone)?;
        let kept = format!("{}/{}/{version}", super::FOLDER, file.id);
        let folder = root.join(&file.id).join(version.to_string());
        std::fs::create_dir_all(&folder)?;
        let copy = folder.join(&row.name);
        let _ = std::fs::remove_file(&copy);
        if std::fs::hard_link(place, &copy).is_err() {
            clone::copy(place, &copy)?;
        }
        self.write_version(&super::Version { kept: Some(kept), stamp: Some(stamp), bytes, hash: None, ..row });
        self.count_later();
        Ok(Some(version))
    }

    /// The same content once more, as the newest version.
    fn again(&self, file: &mut File, version: u32) -> Option<u32> {
        let parts = self.open(&file.id, version)?;
        let (stamp, bytes) = clone::stamp_of(&parts)?;
        self.add_version(file, &parts, (&stamp, bytes), now_ms(), None)
    }

    fn lies_at(&self, file: &mut File, place: &Path, version: u32) {
        file.placed = Some(version);
        file.disk = std::fs::metadata(place).ok().as_ref().and_then(clone::disk_number);
        file.removed_at = None;
        self.write_file(file);
        // The stamp of a version is that of where it was taken from: from now on it is known by the folder's file.
        let name = self.version(&file.id, version).map(|row| row.name).unwrap_or_default();
        if let (Some(mut row), Some((stamp, _))) =
            (self.version(&file.id, version), clone::stamp_of(&[(place.to_path_buf(), name)]))
        {
            if row.parts == 1 {
                row.stamp = Some(stamp);
                self.write_version(&row);
            }
        }
    }

    /// «Вернуть прежний»: what lay there before the last press lies there again. The version put then waits once more.
    pub fn put_back(&self, goings: &[(String, PathBuf)], step: &Step) -> Result<(), (usize, No)> {
        let _one = self.one();
        for (at, (id, place)) in goings.iter().enumerate() {
            let mut file = self.file(id).ok_or((at, No::Gone))?;
            let before = self.before_put(&file).ok_or((at, No::Gone))?;
            let parts = self.open(id, before).ok_or((at, No::Gone))?;
            if place.exists() && !self.as_placed(&file, place) {
                return Err((at, No::Changed));
            }
            if self.is_spoilt(id, before) {
                return Err((at, No::Spoilt));
            }
            let was = file.placed;
            put_parts(&parts, place).map_err(|error| (at, No::from(error)))?;
            self.lies_at(&mut file, place, before);
            self.change(step, &[(id, what::RETURNED, was, Some(before))]);
        }
        Ok(())
    }

    /// «Положить рядом»: the version goes into the same folder under a free name, a file of its own from now on, which
    /// remembers what it was made from. Several go into a new folder beside, called `folder`. Where each lies now.
    pub fn beside(&self, goings: &[Going], folder: &str, step: &Step) -> Result<Vec<PathBuf>, (usize, No)> {
        let _one = self.one();
        let near = |place: &Path| place.parent().map(Path::to_path_buf);
        let first = goings.first().and_then(|going| near(&going.place)).ok_or((0, No::Gone))?;
        let to = if goings.len() > 1 { free_name(&first, folder) } else { first };
        let mut made: Vec<PathBuf> = Vec::new();
        let undo = |made: &[PathBuf]| {
            made.iter().for_each(|file| drop(std::fs::remove_file(file)));
            if goings.len() > 1 {
                let _ = std::fs::remove_dir(&to);
            }
        };
        for (at, going) in goings.iter().enumerate() {
            let put = || -> Result<PathBuf, No> {
                let parts = self.open(&going.file, going.version).ok_or(No::Gone)?;
                if self.is_spoilt(&going.file, going.version) {
                    return Err(No::Spoilt);
                }
                let place = going.place.file_name().map(|name| name.to_string_lossy().to_string()).ok_or(No::Gone)?;
                std::fs::create_dir_all(&to)?;
                // Its own name with the kind of file it is now.
                let name = match (place.rsplit_once('.'), parts[0].1.rsplit_once('.')) {
                    (Some((stem, _)), Some((_, extension))) if !same_sort(&place, &parts[0].1) => {
                        format!("{stem}.{extension}")
                    }
                    _ => place,
                };
                let new = free_name(&to, &name);
                put_parts(&parts, &new)?;
                Ok(new)
            };
            match put() {
                Ok(new) => made.push(new),
                Err(no) => {
                    undo(&made);
                    return Err((at, no));
                }
            }
        }
        let changes: Vec<_> = goings
            .iter()
            .map(|going| (going.file.as_str(), what::BESIDE, Some(going.version), Some(going.version)))
            .collect();
        self.change(step, &changes);
        Ok(made)
    }

    /// A copy put beside is a file with a history of its own: its first version, and what it was made from.
    pub fn is_copy_of(&self, address: &str, place: &Path, going: &Going, step: &Step) -> Option<String> {
        let _one = self.one();
        let name = place.file_name()?.to_string_lossy().to_string();
        let parts = [(place.to_path_buf(), name)];
        let coming = Coming { file: None, address, parts: &parts, placed: true, over: None };
        let kept = self.keep_one(&coming, step)?;
        let mut file = self.file(&kept.file)?;
        file.made_from = Some(format!("{}:{}", going.file, going.version));
        self.write_file(&file);
        Some(file.id)
    }
}

/// The same files as the version has them, looked at where they lie.
pub(super) fn named(parts: &[(PathBuf, String)], place: &Path) -> Vec<(PathBuf, String)> {
    let near = place.parent().map(Path::to_path_buf).unwrap_or_default();
    let each = parts.iter().enumerate();
    each.map(|(at, (_, name))| (if at == 0 { place.to_path_buf() } else { near.join(name) }, name.clone())).collect()
}

/// A version's files to where the thing lies: its other files first, the one it begins with last.
pub(super) fn put_parts(parts: &[(PathBuf, String)], place: &Path) -> std::io::Result<()> {
    let near = place.parent().ok_or(ErrorKind::NotFound)?.canonicalize()?;
    for (part, name) in parts.iter().skip(1) {
        let to = near.join(name);
        let folder = to.parent().unwrap_or(&near);
        std::fs::create_dir_all(folder)?;
        // A folder may have become a link to another place meanwhile: nothing is written through one.
        if !folder.canonicalize()?.starts_with(&near) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        clone::put_over(part, &to)?;
    }
    let (first, _) = parts.first().ok_or(ErrorKind::NotFound)?;
    clone::put_over(first, place)
}
