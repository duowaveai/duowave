//! The clock's rows a source keeps by its own rules (docs/plans/always-on.md, stage 5): an app's rhythms and the tasks
//! its code set (plugins/schedule.rs), the delayed commands (skills/own/later_skill.rs). Each item is a row of
//! `agent_timers`, so «Расписание» lists them with everything else and a move carries them: the clock's columns say
//! what it is and when it runs next, `data` keeps the whole item.
//!
//! - **Their own rules stay theirs.** The fuses, the speech that waits for the station, the late runs: the source runs
//!   its items on the clock's one tick (`Clock::ride`), and the clock writes no event for them.
//! - **The data moves once:** the items a source kept in the `state` table before are written here at its first start
//!   and the old rows go (`TimerRows::moving`). A move from a gateway of an earlier build stages its apps' jobs in
//!   `state` again (placement/transfer.rs), and they move the same way.
//! - **The same calls as before:** `get`, `set`, `devices`, as the `state` table's store has them, so the sources'
//!   code and tests stay as they were.

use std::marker::PhantomData;
use std::sync::Arc;

use rusqlite::params;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::rhythm::When;
use super::{TimerKind, PER_DAY};
use crate::storage::{Db, StateStore};
use crate::utils::time::now_ms;

/// The source of the apps' rhythms and of the tasks their code set (plugins/schedule.rs).
pub const APPS: &str = "apps";
/// The source of the delayed commands («через 10 минут выключи свет», skills/own/later_skill.rs).
pub const LATER: &str = "later";
/// The sources that run their rows by their own rules: the clock's tick writes no event for them.
pub const OWN_RULES: [&str; 2] = [APPS, LATER];

/// The key prefix of an app's rows: `app-<id>`.
pub const APP_PREFIX: &str = "app-";
/// The key prefix of a station's delayed commands: `device-<id>`.
pub const DEVICE_PREFIX: &str = "device-";

/// What the clock's columns show of an item: «Расписание» and a move read them, the source reads `data`.
#[derive(Debug, Clone)]
pub struct Face {
    pub kind: TimerKind,
    pub rhythm: Option<When>,
    pub title: String,
    /// What it does, in a few words: the words it says, the function it calls, the command it runs.
    pub task: String,
    pub next_at: Option<u64>,
    pub enabled: bool,
    pub failures: u32,
    pub last_at: Option<u64>,
    pub last: Option<String>,
}

/// An item a source keeps on the clock.
pub trait OnClock: Serialize + DeserializeOwned + Clone + Send + Sync {
    /// Its id among its group's items.
    fn clock_id(&self) -> &str;
    fn face(&self) -> Face;
}

/// A source's rows of `agent_timers`, in groups: an app's by its id, a station's by its device.
pub struct TimerRows<T> {
    db: Arc<Db>,
    source: &'static str,
    prefix: &'static str,
    _items: PhantomData<T>,
}

impl<T: OnClock> TimerRows<T> {
    pub fn open(db: Arc<Db>, source: &'static str, prefix: &'static str) -> TimerRows<T> {
        TimerRows { db, source, prefix, _items: PhantomData }
    }

    /// The rows, with what `old` kept in the `state` table moved here once: a group the old store has replaces the
    /// rows of that group (a move staged it there), and the old rows go.
    pub fn moving(db: Arc<Db>, source: &'static str, prefix: &'static str, old: &StateStore<T>) -> TimerRows<T> {
        let rows = TimerRows::open(db, source, prefix);
        let groups = old.devices();
        for group in &groups {
            rows.set(group, old.get(group));
            old.set(group, Vec::new());
        }
        if !groups.is_empty() {
            tracing::info!(target: "clock", "{}: {} group(s) moved onto the clock", old.kind(), groups.len());
        }
        rows
    }

    pub fn source(&self) -> &'static str {
        self.source
    }

    pub fn db(&self) -> &Arc<Db> {
        &self.db
    }

    /// The key of a group's rows: `app-<id>`, `device-<id>`.
    pub fn key_of(&self, group: &str) -> String {
        format!("{}{group}", self.prefix)
    }

    /// The group a key names; none — not one of this source's.
    pub fn group_of<'a>(&self, key: &'a str) -> Option<&'a str> {
        key.strip_prefix(self.prefix)
    }

    /// The group's items, in their order (a copy).
    pub fn get(&self, group: &str) -> Vec<T> {
        let key = self.key_of(group);
        let texts: Vec<String> = self
            .db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT data FROM agent_timers WHERE executor = ?1 AND key = ?2 ORDER BY seq, rowid")?;
                let rows = statement.query_map(params![self.source, key], |row| row.get::<_, Option<String>>(0))?;
                rows.filter_map(|row| row.transpose()).collect()
            })
            .unwrap_or_else(|error| {
                tracing::warn!(target: "clock", "{} of {group}: not read: {error}", self.source);
                Vec::new()
            });
        texts
            .into_iter()
            .filter_map(|text| match serde_json::from_str(&text) {
                Ok(item) => Some(item),
                Err(error) => {
                    tracing::warn!(target: "clock", "{} of {group}: an item left out: {error}", self.source);
                    None
                }
            })
            .collect()
    }

    /// The groups with items.
    pub fn devices(&self) -> Vec<String> {
        let keys: Vec<String> = self
            .db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT DISTINCT key FROM agent_timers WHERE executor = ?1 ORDER BY key")?;
                let rows = statement.query_map(params![self.source], |row| row.get::<_, String>(0))?;
                rows.collect()
            })
            .unwrap_or_default();
        keys.iter().filter_map(|key| self.group_of(key).map(str::to_string)).collect()
    }

    /// The group's items, whole: the rows it had are replaced, an empty list removes them.
    pub fn set(&self, group: &str, items: Vec<T>) {
        let key = self.key_of(group);
        let now = now_ms() as i64;
        let written = self.db.transaction(|tx| {
            tx.execute("DELETE FROM agent_timers WHERE executor = ?1 AND key = ?2", params![self.source, key])?;
            for (seq, item) in items.iter().enumerate() {
                let face = item.face();
                let data = serde_json::to_string(item).unwrap_or_else(|_| "null".into());
                let rhythm = face.rhythm.as_ref().and_then(|rhythm| serde_json::to_string(rhythm).ok());
                tx.execute(
                    "INSERT OR REPLACE INTO agent_timers (id, owner, key, kind, rhythm, task, title, executor, data,
                         next_at, last_at, last, per_day, failures, enabled, root, seq, created_at, updated_at)
                     VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?2, ?15, ?16, ?16)",
                    params![
                        row_id(self.source, group, item.clock_id()),
                        key,
                        face.kind.as_str(),
                        rhythm,
                        face.task,
                        face.title,
                        self.source,
                        data,
                        face.next_at.map(|at| at as i64),
                        face.last_at.map(|at| at as i64),
                        face.last,
                        PER_DAY as i64,
                        face.failures as i64,
                        face.enabled as i64,
                        seq as i64,
                        now,
                    ],
                )?;
            }
            Ok(())
        });
        if let Err(error) = written {
            tracing::warn!(target: "clock", "{} of {group}: not written: {error}", self.source);
        }
    }
}

/// A row's id: the same for the same item of the same group, so a row keeps its id while its item is kept.
pub fn row_id(source: &str, group: &str, id: &str) -> String {
    let hash = Sha256::digest(format!("{source}\u{1f}{group}\u{1f}{id}").as_bytes());
    let hex: String = hash.iter().take(6).map(|byte| format!("{byte:02x}")).collect();
    format!("tm-{hex}")
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Item {
        id: String,
        at: u64,
    }

    impl OnClock for Item {
        fn clock_id(&self) -> &str {
            &self.id
        }
        fn face(&self) -> Face {
            Face {
                kind: TimerKind::Once,
                rhythm: None,
                title: self.id.clone(),
                task: self.id.clone(),
                next_at: Some(self.at),
                enabled: true,
                failures: 0,
                last_at: None,
                last: None,
            }
        }
    }

    fn item(id: &str, at: u64) -> Item {
        Item { id: id.into(), at }
    }

    /// The items a `state` kind kept move onto the clock once, keep their order, and «Расписание» sees them.
    #[test]
    fn moves_the_old_items_once_and_keeps_them_in_order() {
        let db = Arc::new(Db::memory());
        let old: StateStore<Item> = StateStore::open(db.clone(), "later_commands");
        old.set("kitchen", vec![item("b", 20), item("a", 10)]);
        let rows = TimerRows::moving(db.clone(), LATER, DEVICE_PREFIX, &old);
        assert_eq!(rows.get("kitchen"), [item("b", 20), item("a", 10)], "in the order kept");
        assert_eq!(rows.devices(), ["kitchen"]);
        let again: StateStore<Item> = StateStore::open(db.clone(), "later_commands");
        assert!(again.devices().is_empty(), "the old rows are gone");
        // The clock's columns, for «Расписание» and a move.
        let (key, next, executor): (String, i64, String) = db
            .with(|c| {
                c.query_row(
                    "SELECT key, next_at, executor FROM agent_timers WHERE id = ?1",
                    params![row_id(LATER, "kitchen", "a")],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
            })
            .unwrap();
        assert_eq!((key.as_str(), next, executor.as_str()), ("device-kitchen", 10, LATER));
        // Written whole: one gone, one changed; an empty list removes the group.
        rows.set("kitchen", vec![item("a", 15)]);
        assert_eq!(rows.get("kitchen"), [item("a", 15)]);
        rows.set("kitchen", Vec::new());
        assert!(rows.devices().is_empty() && rows.get("kitchen").is_empty());
    }
}
