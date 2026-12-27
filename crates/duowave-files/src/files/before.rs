//! What a folder held before a run, and one step of what the run changed (docs/plans/file-marks.md, section 9).
//!
//! Before it the files are set aside in `file-history/.before/<key>/<n>/`: clones of all of them where the disk can,
//! elsewhere what is meant and the light ones. After it the changed ones get their versions, the original as the one
//! before, and the folder set aside goes. The hub stopped in between loses nothing: it is on the disk under the key.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{clone, what, Coming, History, Parts, Step, BEFORE};
use crate::utils::time::now_ms;

const MANIFEST: &str = "manifest.json";
/// How deep a folder is read, and how many entries of it.
const DEPTH: usize = 8;
const MOST: usize = 50_000;
/// A walk takes this long at most.
const WALK: Duration = Duration::from_secs(5);

/// A folder by its name that is never looked into: what a program brought, not what a person or an agent made.
pub fn left_out(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "__pycache__" | "target")
}

/// A file as the folder held it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Held {
    size: u64,
    /// When it was written, in nanoseconds: a text, for JSON has no number so big.
    written: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    disk: Option<String>,
    /// Its place among the files set aside; none: it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<usize>,
}

/// A folder as a run found it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Manifest {
    /// The address of the folder: the addresses of its files begin with it.
    prefix: String,
    root: PathBuf,
    files: BTreeMap<String, Held>,
}

/// A file as it was before a step.
pub(super) struct Original {
    pub parts: Parts,
    pub stamp: String,
    pub bytes: u64,
    /// When it was written, ms.
    pub at: u64,
}

/// The files below a folder by their paths there. None: there are too many, or it takes too long.
fn walk(root: &Path) -> Option<BTreeMap<String, Held>> {
    let began = Instant::now();
    let mut found = BTreeMap::new();
    let mut queue = vec![(root.to_path_buf(), String::new(), 0)];
    let mut seen = 0;
    while let Some((folder, under, depth)) = queue.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MOST || began.elapsed() > WALK {
                return None;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            // A link leads elsewhere: what it names is not this folder's.
            let Ok(kind) = entry.file_type() else { continue };
            if left_out(&name) {
                continue;
            }
            let path = if under.is_empty() { name } else { format!("{under}/{name}") };
            if kind.is_dir() && depth + 1 < DEPTH {
                queue.push((entry.path(), path, depth + 1));
            } else if kind.is_file() {
                let Ok(meta) = entry.metadata() else { continue };
                let (written, disk) = (clone::written(&meta).to_string(), clone::disk_number(&meta));
                found.insert(path, Held { size: meta.len(), written, disk, at: None });
            }
        }
    }
    Some(found)
}

/// The address of a file below a folder.
fn below(prefix: &str, path: &str) -> String {
    format!("{prefix}/{path}")
}

fn key_folder(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

impl History {
    fn aside(&self, key: &str) -> Option<PathBuf> {
        self.root().map(|root| root.join(BEFORE).join(key_folder(key)))
    }

    /// The folders set aside for a key, each with what it held.
    fn manifests(&self, key: &str) -> Vec<(PathBuf, Manifest)> {
        let Some(aside) = self.aside(key) else { return Vec::new() };
        let read = |folder: PathBuf| {
            let manifest = serde_json::from_slice(&std::fs::read(folder.join(MANIFEST)).ok()?).ok()?;
            Some((folder, manifest))
        };
        let folders = std::fs::read_dir(aside).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut all: Vec<(PathBuf, Manifest)> = folders.filter_map(read).collect();
        all.sort_by(|(one, _), (two, _)| one.cmp(two));
        all
    }

    /// Sets aside the files of a folder before a step with this key changes them; once for a folder. `prefix`: the
    /// folder's address. `meant`: the addresses the step is about, taken first and whatever their size.
    pub fn before(&self, key: &str, prefix: &str, root: &Path, meant: &[String]) {
        let Some(aside) = self.aside(key).filter(|_| root.is_dir()) else { return };
        let _one = self.one();
        let there = self.manifests(key);
        if there.iter().any(|(_, manifest)| manifest.prefix == prefix) {
            return;
        }
        let Some(mut files) = walk(root) else {
            tracing::info!(target: "files", "{prefix} is too big to be set aside before a run");
            return;
        };
        let began = Instant::now();
        let folder = aside.join(there.len().to_string());
        if std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        let is_meant = |path: &str| meant.iter().any(|meant| meant.strip_prefix(prefix) == Some(&format!("/{path}")));
        let mut order: Vec<(bool, u64, String)> =
            files.iter().map(|(path, held)| (!is_meant(path), held.size, path.clone())).collect();
        order.sort();
        let (mut clones, mut copied, mut left) = (true, 0, 0);
        for (at, (other, size, path)) in order.into_iter().enumerate() {
            if other && began.elapsed() > self.limits.aside_for {
                left += 1;
                continue;
            }
            let (from, to) = (root.join(&path), folder.join(at.to_string()));
            clones = clones && clone::clone(&from, &to).unwrap_or(false);
            let light = size <= self.limits.light && copied + size <= self.limits.aside_bytes;
            let there = clones || ((!other || light) && std::fs::copy(&from, &to).is_ok());
            copied += if clones { 0 } else { size };
            match files.get_mut(&path).filter(|_| there) {
                Some(held) => held.at = Some(at),
                None => left += 1,
            }
        }
        if left > 0 {
            tracing::info!(target: "files", "{left} files of {prefix} are not set aside before a run");
        }
        let manifest = Manifest { prefix: prefix.into(), root: root.to_path_buf(), files };
        if let Err(error) = std::fs::write(folder.join(MANIFEST), serde_json::to_vec(&manifest).unwrap_or_default()) {
            tracing::warn!(target: "files", "{prefix} is not set aside before a run: {error}");
            let _ = std::fs::remove_dir_all(&folder);
        }
    }

    /// What a file was before the step of this key, when the step changed it and it was set aside. None too: it was not
    /// there, or it is as it was.
    pub(super) fn original(&self, key: &str, coming: &Coming) -> Option<Original> {
        if !coming.placed {
            return None;
        }
        let (folder, manifest) = self.manifests(key).into_iter().find(|(_, manifest)| {
            coming.address.strip_prefix(manifest.prefix.as_str()).is_some_and(|rest| rest.starts_with('/'))
        })?;
        let path = coming.address.strip_prefix(manifest.prefix.as_str())?.trim_start_matches('/');
        // A page's other files are named by their paths below the page's own folder.
        let under = path.rsplit_once('/').map(|(under, _)| format!("{under}/")).unwrap_or_default();
        let mut parts = Vec::new();
        let mut changed = false;
        for (at, (place, name)) in coming.parts.iter().enumerate() {
            let its = if at == 0 { path.to_string() } else { format!("{under}{name}") };
            let Some(held) = manifest.files.get(&its) else {
                // Not there then: a page got a new picture. With no main file there was nothing.
                if at == 0 {
                    return None;
                }
                changed = true;
                continue;
            };
            let same = std::fs::metadata(place)
                .is_ok_and(|meta| meta.len() == held.size && clone::written(&meta).to_string() == held.written);
            changed |= !same;
            match held.at {
                Some(at) => parts.push((folder.join(at.to_string()), name.clone())),
                None if same => parts.push((place.clone(), name.clone())),
                None if at == 0 => return None,
                None => {}
            }
        }
        if !changed {
            return None;
        }
        let written: u128 = manifest.files.get(path)?.written.parse().ok()?;
        let (stamp, bytes) = clone::stamp_of(&parts)?;
        Some(Original { parts, stamp, bytes, at: (written / 1_000_000) as u64 })
    }

    /// The step of this key is over: what it changed in the folders set aside and nobody kept yet gets its versions, and
    /// what was set aside goes. `inside`: the addresses that are parts of a thing kept already. How many files changed;
    /// none: nothing was set aside for it.
    pub fn after(&self, key: &str, step: &Step, inside: &HashSet<String>) -> Option<usize> {
        let _one = self.one();
        let folders = self.manifests(key);
        let aside = self.aside(key)?;
        if folders.is_empty() {
            let _ = std::fs::remove_dir_all(aside);
            return None;
        }
        let step = Step { key: Some(key.to_string()), ..step.clone() };
        let (mut changed, mut left) = (0, 0);
        for (folder, manifest) in &folders {
            // The folder itself is gone, renamed or put elsewhere: nothing in it was removed one by one.
            let Some(now) = manifest.root.is_dir().then(|| walk(&manifest.root)).flatten() else { continue };
            let gone: Vec<(&String, &Held)> =
                manifest.files.iter().filter(|(path, _)| !now.contains_key(*path)).collect();
            for (path, held) in &now {
                let was = manifest.files.get(path);
                if was.is_some_and(|was| was.size == held.size && was.written == held.written) {
                    continue;
                }
                let address = below(&manifest.prefix, path);
                if inside.contains(&address) {
                    changed += 1;
                    continue;
                }
                let moved = held.disk.as_ref().filter(|_| was.is_none());
                let moved = moved.and_then(|disk| gone.iter().find(|(_, gone)| gone.disk.as_ref() == Some(disk)));
                let known = moved.and_then(|(from, _)| self.of_address(&below(&manifest.prefix, from)));
                if let Some(mut file) = known {
                    file.address = address.clone();
                    self.write_file(&file);
                    self.change(&step, &[(&file.id, what::MOVED, file.placed, file.placed)]);
                }
                if changed >= self.limits.step_files {
                    left += 1;
                    continue;
                }
                let name = path.rsplit('/').next().unwrap_or(path).to_string();
                let parts = [(manifest.root.join(path), name)];
                let over = self.of_address(&address).filter(|file| self.in_step(key, &file.id)).map(|file| file.head);
                let coming = Coming { file: None, address: &address, parts: &parts, placed: true, over };
                if held.size > 0 && self.keep_one(&coming, &step).is_some() {
                    changed += 1;
                }
            }
            for (path, held) in gone {
                if now.values().any(|other| other.disk.is_some() && other.disk == held.disk) {
                    continue;
                }
                if self.removed(
                    &step,
                    &below(&manifest.prefix, path),
                    held.at.map(|at| folder.join(at.to_string())),
                    held,
                ) {
                    changed += 1;
                }
            }
        }
        let _ = std::fs::remove_dir_all(aside);
        if changed > 0 || left > 0 {
            if left > 0 {
                self.write("UPDATE file_history_steps SET left_out = ?2 WHERE key = ?1", &[&key, &(left as i64)]);
            }
            self.tell(&step, changed, left);
        }
        Some(changed)
    }

    /// A step removed a file: what it was is kept for a while.
    fn removed(&self, step: &Step, address: &str, copy: Option<PathBuf>, held: &Held) -> bool {
        let name = address.rsplit('/').next().unwrap_or(address).to_string();
        let mut file = match (self.of_address(address), copy.filter(|_| held.size > 0)) {
            (Some(file), _) => file,
            (None, Some(copy)) => {
                let parts = [(copy, name)];
                let coming = Coming { file: None, address, parts: &parts, placed: false, over: None };
                let mut file = self.new_file(&coming, step);
                let Some((stamp, bytes)) = clone::stamp_of(&parts) else { return false };
                let at = (held.written.parse::<u128>().unwrap_or_default() / 1_000_000) as u64;
                if self.add_version(&mut file, &parts, (&stamp, bytes), at, None).is_none() {
                    return false;
                }
                file
            }
            _ => return false,
        };
        let was = file.placed.or(Some(file.head));
        (file.placed, file.disk, file.removed_at) = (None, None, Some(now_ms()));
        self.write_file(&file);
        self.change(step, &[(&file.id, what::REMOVED, was, None)]);
        true
    }

    /// The keys something is set aside for, as folders have them: a hub that starts asks which of them are over.
    pub fn set_aside(&self) -> Vec<String> {
        let Some(root) = self.root() else { return Vec::new() };
        let entries = std::fs::read_dir(root.join(BEFORE)).into_iter().flatten().flatten();
        entries.map(|entry| entry.file_name().to_string_lossy().to_string()).collect()
    }
}
