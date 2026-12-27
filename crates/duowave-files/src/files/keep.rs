//! What stays (docs/plans/file-marks.md, section 8): one struct of numbers, no settings and no screen. The steps stay
//! when the bytes go: who, when, the words, the size.

use std::time::Duration;

use rusqlite::params;

use super::{File, History, Version, BEFORE};
use crate::operations::system_memory::free_disk_mb;
use crate::utils::time::now_ms;

const MB: u64 = 1024 * 1024;

/// How much of the past is kept.
#[derive(Debug, Clone)]
pub struct Limits {
    /// A version up to this is a light one, in bytes.
    pub light: u64,
    /// So many versions of a light file, and of a heavy one with the newest among them.
    pub light_versions: usize,
    pub heavy_versions: usize,
    /// All of it at most, and no more than this part of what is free on the disk.
    pub room: u64,
    pub part_of_free: u64,
    /// Nothing younger goes, ms.
    pub young: u64,
    /// The versions of a file its person removed stay so long, ms.
    pub removed: u64,
    /// A step holds so many files.
    pub step_files: usize,
    /// Setting aside before a run: how long, and how much where the disk shares nothing.
    pub aside_for: Duration,
    pub aside_bytes: u64,
    /// More than this is copied beside the work where the disk shares nothing.
    pub slow: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            light: 20 * MB,
            light_versions: 20,
            heavy_versions: 3,
            room: 10 * 1024 * MB,
            part_of_free: 5,
            young: 10 * 60 * 1000,
            removed: 30 * 24 * 3600 * 1000,
            step_files: 500,
            aside_for: Duration::from_secs(5),
            aside_bytes: 200 * MB,
            slow: 200 * MB,
        }
    }
}

impl History {
    /// The room for all of it, in bytes. What is kept already is counted as free: it is the history's own.
    pub(super) fn room(&self) -> u64 {
        let free = self.data.as_deref().and_then(free_disk_mb).map(|mb| mb.saturating_mul(MB));
        free.map_or(self.limits.room, |free| {
            (free.saturating_add(self.bytes()) / self.limits.part_of_free).min(self.limits.room)
        })
    }

    /// What all the kept versions take, as their sizes say. A clone is counted as if it took the room.
    pub fn bytes(&self) -> u64 {
        let all = "SELECT COALESCE(SUM(bytes), 0) FROM file_history_versions WHERE kept IS NOT NULL";
        self.db.with(|c| c.query_row(all, [], |row| row.get::<_, i64>(0))).unwrap_or(0).max(0) as u64
    }

    /// The bytes of a version go, its row stays.
    fn let_go(&self, mut version: Version) {
        if let Some(folder) = self.folder_of(&version) {
            let _ = std::fs::remove_dir_all(folder);
        }
        version.kept = None;
        self.write_version(&version);
    }

    /// The oldest versions of a file over the number go. Never the newest, nor the one that lies in the folder while
    /// another waits to take its place.
    pub(super) fn trim(&self, file: &File) {
        let young = now_ms().saturating_sub(self.limits.young);
        let kept: Vec<Version> = self.versions(&file.id).into_iter().filter(Version::is_kept).collect();
        let (mut light, mut heavy) = (0, 0);
        for version in kept {
            let needed = version.version == file.head || Some(version.version) == file.placed;
            let (count, most) = if version.bytes > self.limits.light {
                heavy += 1;
                (heavy, self.limits.heavy_versions)
            } else {
                light += 1;
                (light, self.limits.light_versions)
            };
            // The number of the light ones holds at once, as it did: they are many and small.
            let may = version.bytes <= self.limits.light || version.at < young;
            if count > most && may && !needed {
                self.let_go(version);
            }
        }
    }

    /// The upkeep's pass: the versions over the numbers, those of files removed long ago, what is over the room, the
    /// heavy ones first, and folders nobody names. `in_use`: the files somebody has among their things: such a one is not
    /// forgotten with its place. How many bytes went.
    pub fn clean(&self, in_use: &dyn Fn(&str) -> bool) -> u64 {
        let Some(root) = self.root().filter(|root| root.is_dir() || self.bytes() > 0) else { return 0 };
        let _one = self.one();
        let before = self.bytes();
        let now = now_ms();
        let ids = |sql: &str, value: i64| {
            self.read(|c| {
                let mut asked = c.prepare(sql)?;
                let rows = asked.query_map([value], |row| row.get::<_, String>(0))?.collect();
                rows
            })
        };
        let several =
            "SELECT file FROM file_history_versions WHERE kept IS NOT NULL GROUP BY file HAVING COUNT(*) >= ?1";
        for file in ids(several, self.limits.heavy_versions as i64).iter().filter_map(|id| self.file(id)) {
            self.trim(&file);
        }
        let gone = "SELECT id FROM file_history_files WHERE removed_at < ?1";
        for id in ids(gone, now.saturating_sub(self.limits.removed) as i64).iter().filter(|id| !in_use(id)) {
            self.erase(id);
        }
        self.within_room(now);
        for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let ours = name.starts_with("f-") && self.file(&name).is_none();
            // One being written now is younger than an hour.
            let old = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
            let left = name.starts_with(".new-") && old.is_some_and(|old| old > Duration::from_secs(3600));
            if ours || left {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        // Those kept before there were hashes, and those a stop of the hub left without.
        self.count_later();
        before.saturating_sub(self.bytes())
    }

    fn within_room(&self, now: u64) {
        let (mut taken, room) = (self.bytes(), self.room());
        if taken <= room {
            return;
        }
        // Heavy before light, old before new; never the newest, the one in the folder, or a young one.
        let may_go = "WHERE kept IS NOT NULL AND at < ?1 AND NOT EXISTS (
                 SELECT 1 FROM file_history_files f WHERE f.id = file AND (f.head = version OR f.placed = version))
             ORDER BY bytes <= ?2, at";
        let young = now.saturating_sub(self.limits.young) as i64;
        for version in self.version_rows(may_go, &[&young, &(self.limits.light as i64)]) {
            if taken <= room {
                return;
            }
            taken = taken.saturating_sub(version.bytes);
            self.let_go(version);
        }
    }

    /// A file's whole history goes; the file itself stays where it lies.
    pub fn forget(&self, file: &str) {
        let _one = self.one();
        self.erase(file);
    }

    fn erase(&self, id: &str) {
        for version in self.versions(id) {
            if let Some(folder) = self.folder_of(&version) {
                let _ = std::fs::remove_dir_all(folder);
            }
        }
        if let Some(root) = self.root().filter(|_| id.starts_with("f-") && !id.contains(['/', '\\', '.'])) {
            let _ = std::fs::remove_dir_all(root.join(id));
        }
        for sql in [
            "DELETE FROM file_history_changes WHERE file = ?1",
            "DELETE FROM file_history_copies WHERE file = ?1",
            "DELETE FROM file_history_versions WHERE file = ?1",
            "DELETE FROM file_history_files WHERE id = ?1",
        ] {
            self.write(sql, params![id]);
        }
        self.write(
            "DELETE FROM file_history_steps WHERE pinned = 0 AND id NOT IN (SELECT step FROM file_history_changes)",
            params![],
        );
    }

    /// The history of everything under a label goes: its project is deleted, or its task. But what is `in_use`.
    pub fn forget_label(&self, label: &str, in_use: &dyn Fn(&str) -> bool) {
        let _one = self.one();
        for file in self.of_label(label).into_iter().filter(|file| !in_use(&file.id)) {
            self.erase(&file.id);
        }
    }

    /// What was set aside for a step that will never be told of goes.
    pub fn drop_aside(&self, key: &str) {
        if let Some(root) = self.root().filter(|_| !key.contains(['/', '\\', '.'])) {
            let _ = std::fs::remove_dir_all(root.join(BEFORE).join(key));
        }
    }
}
