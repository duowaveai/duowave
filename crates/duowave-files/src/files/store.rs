//! The rows of the history (migration 0041).

use rusqlite::{params, OptionalExtension, Row, ToSql, Transaction};

use super::{what, History, Step};
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

/// A file as its row has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub id: String,
    pub address: String,
    pub name: String,
    pub came: String,
    pub label: Option<String>,
    /// Its newest version.
    pub head: u32,
    /// The version that lies at its address.
    pub placed: Option<u32>,
    pub(super) disk: Option<String>,
    pub made_from: Option<String>,
    pub created_at: u64,
    pub removed_at: Option<u64>,
}

impl File {
    /// Whether what lies in its folder is not its newest version.
    pub fn is_behind(&self) -> bool {
        self.placed.is_some_and(|placed| placed != self.head)
    }
}

/// A version of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub file: String,
    pub version: u32,
    pub at: u64,
    pub made_from: Option<u32>,
    pub name: String,
    pub parts: u32,
    pub bytes: u64,
    pub(super) stamp: Option<String>,
    pub(super) kept: Option<String>,
    /// What its bytes are, once counted (hash.rs). It stays when they go.
    pub(super) hash: Option<String>,
}

impl Version {
    /// Whether its bytes are still here.
    pub fn is_kept(&self) -> bool {
        self.kept.is_some()
    }

    /// Whether it is known what it was, with its bytes here or not.
    pub fn is_known(&self) -> bool {
        self.stamp.is_some() || self.kept.is_some()
    }
}

const FILE: &str = "id, address, name, came, label, head, placed, disk, made_from, created_at, removed_at";
const VERSION: &str = "file, version, at, made_from, name, parts, bytes, stamp, kept, hash";

fn ms(row: &Row, at: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(at).map(|value| value.max(0) as u64)
}

fn file_of(row: &Row) -> rusqlite::Result<File> {
    Ok(File {
        id: row.get(0)?,
        address: row.get(1)?,
        name: row.get(2)?,
        came: row.get(3)?,
        label: row.get(4)?,
        head: row.get(5)?,
        placed: row.get(6)?,
        disk: row.get(7)?,
        made_from: row.get(8)?,
        created_at: ms(row, 9)?,
        removed_at: row.get::<_, Option<i64>>(10)?.map(|at| at.max(0) as u64),
    })
}

fn version_of(row: &Row) -> rusqlite::Result<Version> {
    Ok(Version {
        file: row.get(0)?,
        version: row.get(1)?,
        at: ms(row, 2)?,
        made_from: row.get(3)?,
        name: row.get(4)?,
        parts: row.get(5)?,
        bytes: ms(row, 6)?,
        stamp: row.get(7)?,
        kept: row.get(8)?,
        hash: row.get(9)?,
    })
}

fn put_file(t: &rusqlite::Connection, file: &File) -> rusqlite::Result<()> {
    t.execute(
        &format!(
            "INSERT INTO file_history_files ({FILE}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (id) DO UPDATE SET address = excluded.address, name = excluded.name, label = excluded.label,
                 head = excluded.head, placed = excluded.placed, disk = excluded.disk, made_from = excluded.made_from,
                 removed_at = excluded.removed_at"
        ),
        params![
            file.id,
            file.address,
            file.name,
            file.came,
            file.label,
            file.head,
            file.placed,
            file.disk,
            file.made_from,
            file.created_at as i64,
            file.removed_at.map(|at| at as i64),
        ],
    )?;
    Ok(())
}

fn put_version(t: &rusqlite::Connection, version: &Version) -> rusqlite::Result<()> {
    t.execute(
        &format!(
            "INSERT OR REPLACE INTO file_history_versions ({VERSION}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
        ),
        params![
            version.file,
            version.version,
            version.at as i64,
            version.made_from,
            version.name,
            version.parts,
            version.bytes as i64,
            version.stamp,
            version.kept,
            version.hash,
        ],
    )?;
    Ok(())
}

/// The step of a key, else a new one. Its id.
fn put_step(t: &Transaction, step: &Step) -> rusqlite::Result<String> {
    if let Some(key) = &step.key {
        let known = t.query_row("SELECT id FROM file_history_steps WHERE key = ?1", [key], |row| row.get(0));
        if let Some(known) = known.optional()? {
            return Ok(known);
        }
    }
    let id = format!("s-{}", random_hex(6));
    let data = (!step.data.is_null()).then(|| step.data.to_string());
    t.execute(
        "INSERT INTO file_history_steps (id, key, label, at, who, how, what, words, data)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, step.key, step.label, now_ms() as i64, step.who, step.how.as_str(), step.what, step.words, data],
    )?;
    Ok(id)
}

impl History {
    fn files(&self, tail: &str, values: &[&dyn ToSql]) -> Vec<File> {
        self.read(|c| {
            let mut asked = c.prepare(&format!("SELECT {FILE} FROM file_history_files {tail}"))?;
            let rows = asked.query_map(values, file_of)?.collect();
            rows
        })
    }

    pub(super) fn version_rows(&self, tail: &str, values: &[&dyn ToSql]) -> Vec<Version> {
        self.read(|c| {
            let mut asked = c.prepare(&format!("SELECT {VERSION} FROM file_history_versions {tail}"))?;
            let rows = asked.query_map(values, version_of)?.collect();
            rows
        })
    }

    pub(super) fn read<T>(&self, read: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<Vec<T>>) -> Vec<T> {
        self.db.with(read).unwrap_or_else(|error| {
            tracing::warn!(target: "files", "the history is not read: {error}");
            Vec::new()
        })
    }

    pub(super) fn write(&self, sql: &str, values: &[&dyn ToSql]) {
        if let Err(error) = self.db.with(|c| c.execute(sql, values)) {
            tracing::warn!(target: "files", "the history is not written: {error}");
        }
    }

    pub fn file(&self, id: &str) -> Option<File> {
        self.files("WHERE id = ?1", &[&id]).pop()
    }

    /// The file of an address: of two histories the one that changed last.
    pub fn of_address(&self, address: &str) -> Option<File> {
        let newest = "WHERE address = ?1 AND address != '' ORDER BY removed_at IS NOT NULL, (SELECT MAX(at) FROM
             file_history_versions v WHERE v.file = file_history_files.id) DESC LIMIT 1";
        self.files(newest, &[&address]).pop()
    }

    /// The file this one on the disk is under another name: renamed by hand, or by a program. Only when its old place
    /// is empty: a second file never takes the history of the first.
    pub fn renamed(&self, place: &std::path::Path, gone: &dyn Fn(&str) -> bool) -> Option<File> {
        let number = super::clone::disk_number(&std::fs::metadata(place).ok()?)?;
        let known = self.files("WHERE disk = ?1 ORDER BY created_at DESC", &[&number]);
        known.into_iter().find(|file| gone(&file.address))
    }

    /// Files go to another project or task: they are a part of its history from now on.
    pub fn relabel(&self, files: &[String], label: &str) {
        for file in files {
            self.write("UPDATE file_history_files SET label = ?2 WHERE id = ?1", &[file, &label]);
        }
    }

    /// Everything of a task goes to a project's history: what became no result too.
    pub fn relabel_all(&self, from: &str, to: &str) {
        self.write("UPDATE file_history_files SET label = ?2 WHERE label = ?1", &[&from, &to]);
        self.write("UPDATE file_history_steps SET label = ?2 WHERE label = ?1", &[&from, &to]);
    }

    pub(super) fn of_label(&self, label: &str) -> Vec<File> {
        self.files("WHERE label = ?1", &[&label])
    }

    /// A file's versions, the newest first.
    pub fn versions(&self, file: &str) -> Vec<Version> {
        self.version_rows("WHERE file = ?1 ORDER BY version DESC", &[&file])
    }

    /// The versions somebody made under another label: a person's own task changed a file others see too.
    pub fn made_under_others(&self, file: &str, label: Option<&str>) -> Vec<u32> {
        let others = "SELECT c.to_version FROM file_history_changes c JOIN file_history_steps s ON s.id = c.step
             WHERE c.file = ?1 AND c.to_version IS NOT NULL AND c.what IN ('made', 'changed')
                 AND s.label IS NOT NULL AND s.label IS NOT ?2";
        self.read(|c| {
            let mut asked = c.prepare(others)?;
            let rows = asked.query_map(params![file, label], |row| row.get(0))?.collect();
            rows
        })
    }

    pub fn version(&self, file: &str, version: u32) -> Option<Version> {
        self.version_rows("WHERE file = ?1 AND version = ?2", &[&file, &version]).pop()
    }

    pub(super) fn write_file(&self, file: &File) {
        if let Err(error) = self.db.with(|c| put_file(c, file)) {
            tracing::warn!(target: "files", "{} is not written: {error}", file.id);
        }
    }

    pub(super) fn write_version(&self, version: &Version) {
        if let Err(error) = self.db.with(|c| put_version(c, version)) {
            tracing::warn!(target: "files", "{}: version {} is not written: {error}", version.file, version.version);
        }
    }

    /// A file with its next version, and the step that made it: `from`, the version before.
    pub(super) fn insert(
        &self,
        file: &File,
        version: &Version,
        step: Option<(&Step, Option<u32>)>,
    ) -> rusqlite::Result<()> {
        self.db.transaction(|t| {
            put_file(t, file)?;
            put_version(t, version)?;
            let Some((step, from)) = step else { return Ok(()) };
            let id = put_step(t, step)?;
            let went_on = t.execute(
                "UPDATE file_history_changes SET to_version = ?3
                 WHERE step = ?1 AND file = ?2 AND what IN ('made', 'changed')",
                params![id, file.id, version.version],
            )?;
            if went_on == 0 {
                let what = if from.is_some() { what::CHANGED } else { what::MADE };
                put_change(t, &id, &file.id, what, from, Some(version.version))?;
            }
            Ok(())
        })
    }

    /// What a step did to files without a new version: moved, removed, put, returned.
    pub(super) fn change(&self, step: &Step, changes: &[(&str, &'static str, Option<u32>, Option<u32>)]) {
        let written = self.db.transaction(|t| {
            let id = put_step(t, step)?;
            for (file, what, from, to) in changes {
                put_change(t, &id, file, what, *from, *to)?;
            }
            Ok(())
        });
        if let Err(error) = written {
            tracing::warn!(target: "files", "a step is not written: {error}");
        }
    }

    /// The last change of this sort a file has: from which version to which.
    pub(super) fn last_change(&self, file: &str, what: &str) -> Option<(Option<u32>, Option<u32>)> {
        let last = "SELECT c.from_version, c.to_version FROM file_history_changes c
             JOIN file_history_steps s ON s.id = c.step
             WHERE c.file = ?1 AND c.what = ?2 ORDER BY s.at DESC, s.rowid DESC LIMIT 1";
        self.read(|c| {
            let mut asked = c.prepare(last)?;
            let rows = asked.query_map(params![file, what], |row| Ok((row.get(0)?, row.get(1)?)))?.collect();
            rows
        })
        .pop()
    }

    /// Whether the step of a key has this file among what it made or changed.
    pub(super) fn in_step(&self, key: &str, file: &str) -> bool {
        let there = "SELECT 1 FROM file_history_changes c JOIN file_history_steps s ON s.id = c.step
             WHERE s.key = ?1 AND c.file = ?2";
        !self
            .read(|c| {
                let mut asked = c.prepare(there)?;
                let rows = asked.query_map(params![key, file], |_| Ok(()))?.collect();
                rows
            })
            .is_empty()
    }
}

fn put_change(
    t: &Transaction,
    step: &str,
    file: &str,
    what: &str,
    from: Option<u32>,
    to: Option<u32>,
) -> rusqlite::Result<()> {
    t.execute(
        "INSERT OR REPLACE INTO file_history_changes (step, file, what, from_version, to_version)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![step, file, what, from, to],
    )?;
    Ok(())
}
