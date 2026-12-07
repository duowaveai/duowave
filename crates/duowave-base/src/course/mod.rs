//! The event log (docs/architecture/course.md; the plan: docs/plans/course-and-lessons.md). One table,
//! `course_events`, that every part writes its short events to through one writer, and that screens, the night, the
//! watch rules and the export read. A course (`c-<12 hex>`) ties together everything one beginning caused: a person's
//! phrase, a timer, an outside event, an app's call. Rule 4 of docs/ARCHITECTURE.md: a new part whose actions someone
//! may want to look back at writes here, not into a journal of its own.
//!
//! The writer is the database's (`db.course()`), so every floor that has the database can write without a link
//! upward. It only queues: `write` never touches the connection, so it never blocks a phrase or a work and may be
//! called with the connection held. The queue goes to the table in one transaction by `flush` — every second from the
//! flusher the program starts (`spawn_flusher`), before every read, and when the database closes. A full queue drops
//! the oldest `step.*` events first and says so with a `log.dropped` event.

mod clean;
pub mod how;
pub mod kinds;
mod store;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use clean::{cut, redact, DATA_MAX, TEXT_MAX};
pub use how::How;
pub use store::{Filter, Stored};

use crate::storage::db::Db;
use crate::utils::{ids::random_hex, time::now_ms};

/// The course of an event that belongs to no beginning: a system's own.
pub const NONE: &str = "none";

/// Who: the hub itself.
pub const DUOWAVE: &str = "duowave";
/// Who: the household, when no person is known.
pub const HOUSEHOLD: &str = "household";

/// A new course's id: `c-<12 hex>`.
pub fn new_course() -> String {
    format!("c-{}", random_hex(6))
}

/// Whether `id` is a course's id (or `none`).
pub fn valid_course(id: &str) -> bool {
    id == NONE
        || (id.len() == 14
            && id.starts_with("c-")
            && id[2..].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
}

/// The course given, when it is one; a new one otherwise.
pub fn course_or_new(course: Option<&str>) -> String {
    course.filter(|id| valid_course(id) && *id != NONE).map(str::to_string).unwrap_or_else(new_course)
}

/// Who: a person.
pub fn person(id: &str) -> String {
    format!("person-{id}")
}
/// Who: a work system (`system-duowave`, `system-claude`, `system-bb`).
pub fn system(id: &str) -> String {
    format!("system-{id}")
}
/// Who: an agent.
pub fn agent(id: &str) -> String {
    format!("agent-{id}")
}
/// Who: an app.
pub fn app(id: &str) -> String {
    format!("app-{id}")
}

/// One event. Short: the whole of a thing (a run's output, a long answer, a diff) stays where it is and the event
/// points at it by `reference`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// ms since the epoch.
    pub at: u64,
    pub course: String,
    pub kind: String,
    pub who: String,
    pub how: How,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

impl Event {
    /// An event of `course` now. A course that is not one (empty, a typo) becomes `none`.
    pub fn new(course: impl Into<String>, kind: &str, who: impl Into<String>, how: How) -> Event {
        let course = course.into();
        debug_assert!(kinds::known(kind), "course kind {kind} is not in course/kinds.rs");
        Event {
            at: now_ms(),
            course: if valid_course(&course) { course } else { NONE.to_string() },
            kind: kind.to_string(),
            who: who.into(),
            how,
            work: None,
            system: None,
            folder: None,
            text: None,
            data: None,
            reference: None,
        }
    }

    pub fn work(mut self, work: impl Into<String>) -> Event {
        self.work = Some(work.into()).filter(|work: &String| !work.is_empty());
        self
    }

    pub fn system(mut self, system: impl Into<String>) -> Event {
        self.system = Some(system.into()).filter(|system: &String| !system.is_empty());
        self
    }

    pub fn folder(mut self, folder: impl Into<String>) -> Event {
        self.folder = Some(folder.into()).filter(|folder: &String| !folder.is_empty());
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Event {
        self.text = Some(text.into());
        self
    }

    pub fn data(mut self, data: Value) -> Event {
        self.data = Some(data);
        self
    }

    pub fn reference(mut self, reference: impl Into<String>) -> Event {
        self.reference = Some(reference.into());
        self
    }

    pub fn at(mut self, at: u64) -> Event {
        self.at = at;
        self
    }

    /// A field of the data, as text.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.data.as_ref()?.get(name)?.as_str()
    }
}

tokio::task_local! {
    /// The course of what this task does now: an inbox turn, a request's handling (`scope`).
    static CURRENT: String;
}

/// Runs `work` with `course` as the current course: everything it awaits in this task reads it with `current()`.
pub async fn scope<F: std::future::Future>(course: String, work: F) -> F::Output {
    CURRENT.scope(course, work).await
}

/// The current course of this task, when a `scope` set one.
pub fn current() -> Option<String> {
    CURRENT.try_with(Clone::clone).ok()
}

/// A door's course is the course of what that key does for this long after its last phrase.
const DOOR_MS: u64 = 15 * 60 * 1000;
/// At most this many doors are remembered.
const DOORS: usize = 2000;

/// What looks at every event before it is stored: the watch rules (computer only, crates/duowave-pc
/// `works/watch`). Quick, never blocking; it may write events of its own.
pub trait Watch: Send + Sync {
    fn seen(&self, event: &Event);
}

/// The writer's queue: at most this many events wait for the table.
const QUEUE: usize = 20_000;

/// The one writer (rule 4). Held by the database: `db.course().write(…)`.
pub struct CourseLog {
    queue: Mutex<VecDeque<Event>>,
    dropped: AtomicU64,
    watchers: RwLock<Vec<Arc<dyn Watch>>>,
    capacity: usize,
    /// The course each door (a device, a conversation's key) is on now: its last request's.
    doors: Mutex<HashMap<String, (String, u64)>>,
}

impl Default for CourseLog {
    fn default() -> CourseLog {
        CourseLog::with_capacity(QUEUE)
    }
}

impl CourseLog {
    pub fn with_capacity(capacity: usize) -> CourseLog {
        CourseLog {
            queue: Mutex::new(VecDeque::new()),
            dropped: AtomicU64::new(0),
            watchers: RwLock::new(Vec::new()),
            capacity: capacity.max(1),
            doors: Mutex::new(HashMap::new()),
        }
    }

    /// Queues an event, cleaned of secrets and cut to size, after the watchers have seen it. Never blocks on the
    /// database.
    pub fn write(&self, event: Event) {
        let event = clean::event(event);
        let watchers: Vec<Arc<dyn Watch>> =
            self.watchers.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().cloned().collect();
        for watcher in watchers {
            watcher.seen(&event);
        }
        let mut queue = self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if queue.len() >= self.capacity {
            let oldest_step = queue.iter().position(|queued| kinds::is_step(&queued.kind)).unwrap_or(0);
            queue.remove(oldest_step);
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        queue.push_back(event);
    }

    /// A watcher sees every event from now on (the computer's watch rules, at start).
    pub fn watch(&self, watcher: Arc<dyn Watch>) {
        self.watchers.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(watcher);
    }

    /// A beginning came in at a door (a device's phrase, a conversation's message): what that door does next belongs
    /// to `course` until another beginning comes there.
    pub fn open(&self, door: &str, course: &str) {
        if door.is_empty() || !valid_course(course) || course == NONE {
            return;
        }
        let now = now_ms();
        let mut doors = self.doors.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if doors.len() >= DOORS {
            doors.retain(|_, (_, at)| now.saturating_sub(*at) < DOOR_MS);
        }
        doors.insert(door.to_string(), (course.to_string(), now));
    }

    /// The course a door is on, when its beginning was lately.
    pub fn door(&self, door: &str) -> Option<String> {
        let doors = self.doors.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (course, at) = doors.get(door)?;
        (now_ms().saturating_sub(*at) < DOOR_MS).then(|| course.clone())
    }

    /// The course of what happens now for a door: the task's own (`scope`), else the door's last beginning.
    pub fn now_of(&self, door: &str) -> Option<String> {
        current().or_else(|| self.door(door))
    }

    /// How many events wait.
    pub fn waiting(&self) -> usize {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).len()
    }

    /// The waiting events, and a `log.dropped` event when some were dropped since the last time.
    fn take(&self) -> Vec<Event> {
        let mut events: Vec<Event> =
            self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain(..).collect();
        let dropped = self.dropped.swap(0, Ordering::Relaxed);
        if dropped > 0 {
            events.push(
                Event::new(NONE, kinds::LOG_DROPPED, DUOWAVE, How::Seen)
                    .text(format!("{dropped} events dropped: the queue was full"))
                    .data(serde_json::json!({ "count": dropped })),
            );
        }
        events
    }
}

/// Writes the waiting events to the table in one transaction. How many were written.
pub fn flush(db: &Db) -> usize {
    let events = db.course().take();
    if events.is_empty() {
        return 0;
    }
    match db.transaction(|tx| store::insert(tx, &events)) {
        Ok(()) => events.len(),
        Err(error) => {
            tracing::warn!("event log: {} events not written: {error}", events.len());
            0
        }
    }
}

/// The events a filter asks for, oldest first, after writing the waiting ones.
pub fn read(db: &Db, filter: &Filter) -> rusqlite::Result<Vec<Stored>> {
    flush(db);
    db.with(|connection| store::read(connection, filter))
}

/// The course a request, a work or an inbox item belongs to, from its row.
pub fn course_of(db: &Db, table: Owner, id: &str) -> Option<String> {
    flush(db);
    db.with(|connection| store::course_of(connection, table, id)).ok().flatten()
}

/// The newest work whose executor's thing is `target` (a folder work's `w…`, a system's `<system>/<id>`): its id and
/// course. The computer's floor finds the work of a run or a hook by it.
pub fn work_of_target(db: &Db, target: &str) -> Option<(String, Option<String>)> {
    db.with(|connection| store::work_of_target(connection, target)).ok().flatten()
}

/// A working table whose rows carry their course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Request,
    Work,
    Inbox,
    Outbox,
    Deal,
}

/// How long events are kept on this hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keep {
    /// Older events go.
    pub days: u64,
    /// At most this many bytes, the oldest go first (0: no limit).
    pub bytes: u64,
    /// At most this many events, the oldest go first (0: no limit).
    pub rows: u64,
}

impl Keep {
    /// A computer: 30 days and at most 200 MB. A station: the last 2000 events, as the bus journal.
    pub fn this_build() -> Keep {
        if cfg!(feature = "station") {
            Keep { days: 30, bytes: 0, rows: 2000 }
        } else {
            Keep { days: 30, bytes: 200 * 1024 * 1024, rows: 0 }
        }
    }
}

/// Removes what is older or more than `keep` allows. How many went.
pub fn keep(db: &Db, keep: Keep) -> usize {
    flush(db);
    db.with(|connection| store::keep(connection, keep, now_ms())).unwrap_or_else(|error| {
        tracing::warn!("event log: keeping failed: {error}");
        0
    })
}

/// The old steps of works thinned (hourly, with keeping): after 7 days a work keeps its start, handoffs, questions,
/// failures and end; its plain steps go. How many went.
pub fn thin(db: &Db) -> usize {
    flush(db);
    db.with(|connection| store::thin(connection, now_ms())).unwrap_or_else(|error| {
        tracing::warn!("event log: thinning failed: {error}");
        0
    })
}

/// Writes the queue every second, and every hour thins the old steps and keeps the table to its limits, while the
/// database lives.
pub fn spawn_flusher(db: &Arc<Db>) -> tokio::task::JoinHandle<()> {
    let weak: Weak<Db> = Arc::downgrade(db);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut ticks: u64 = 0;
        loop {
            tick.tick().await;
            let Some(db) = weak.upgrade() else { return };
            let keep_now = ticks % 3600 == 30;
            ticks += 1;
            // SQLite is synchronous: off the async threads.
            let _ = tokio::task::spawn_blocking(move || {
                flush(&db);
                if keep_now {
                    thin(&db);
                    keep(&db, Keep::this_build());
                }
            })
            .await;
        }
    })
}

#[cfg(test)]
mod tests;
