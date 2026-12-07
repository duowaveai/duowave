//! The inbox (docs/plans/always-on.md, section 2): the durable queue of events that want a turn — a Telegram message,
//! a timer that came, a work's result or question, an app's event. An event is written down before it is handled, so
//! it survives a restart and the person can see what happened to it. The worker (`worker.rs`) takes the events of a
//! key, merges what waited and gives one turn.
//!
//! - **Written first, then the worker is signalled** (a `Notify` with no content). The event bus stays for the
//!   panel's live updates and no longer carries work.
//! - **Fuses.** At most 200 pending per key. Per source an hour: Telegram 60, an app 60, `/mcp/home` 120. Over a fuse
//!   the oldest pending row goes, `dropped` with its reason, and the new one is kept.
//! - **Retries:** 30 s, 2 min, then 10 min between tries, `failed` after five. An `at_most_once` row is never tried
//!   again: it fails at once.
//! - **How long rows stay:** done rows 7 days on a computer and 2 days on a station, with at most 500 rows on a station.

pub mod worker;

use std::sync::Arc;

use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Notify;

use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

/// A turn takes at most this many events; the rest wait for the next one.
pub const BATCH: usize = 20;
/// Pending rows a key keeps at most.
pub const PENDING_PER_KEY: usize = 200;
/// A body is cut to this size: files go by reference.
pub const BODY_MAX: usize = 16 * 1024;
/// A chain longer than this is dropped (section 11).
pub const MAX_HOPS: u32 = 4;
/// Tries before a row fails.
pub const TRIES: u32 = 5;
/// The pauses between tries.
const PAUSES_MS: [u64; 3] = [30_000, 120_000, 600_000];
const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 24 * HOUR_MS;

/// Where an event came from, as `source` names it.
pub mod sources {
    pub const TELEGRAM: &str = "telegram";
    pub const MCP: &str = "mcp";
    pub const SYSTEM: &str = "system";
    pub const PERSON: &str = "person";

    pub fn timer(id: &str) -> String {
        format!("timer-{id}")
    }

    pub fn app(id: &str) -> String {
        format!("app-{id}")
    }

    pub fn work(id: &str) -> String {
        format!("work-{id}")
    }
}

/// What a turn is about, as `key` names it.
pub mod keys {
    pub fn thread(id: &str) -> String {
        format!("thread-{id}")
    }

    pub fn work(id: &str) -> String {
        format!("work-{id}")
    }

    pub fn app(id: &str) -> String {
        format!("app-{id}")
    }

    /// The conversation a key is about: `thread-<id>` → `<id>`.
    pub fn thread_of(key: &str) -> Option<&str> {
        key.strip_prefix("thread-")
    }

    /// The app a key is about: `app-<id>` → `<id>`.
    pub fn app_of(key: &str) -> Option<&str> {
        key.strip_prefix("app-")
    }

    /// An agent's own events (its timers): `agent-<key id>`.
    pub fn agent(id: &str) -> String {
        format!("agent-{id}")
    }

    /// The agent a key is about: `agent-<id>` → `<id>`.
    pub fn agent_of(key: &str) -> Option<&str> {
        key.strip_prefix("agent-").filter(|id| !id.is_empty())
    }
}

/// What an event is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Message,
    Timer,
    Result,
    Question,
    Event,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Message => "message",
            EventKind::Timer => "timer",
            EventKind::Result => "result",
            EventKind::Question => "question",
            EventKind::Event => "event",
        }
    }

    fn parse(text: &str) -> EventKind {
        match text {
            "message" => EventKind::Message,
            "timer" => EventKind::Timer,
            "result" => EventKind::Result,
            "question" => EventKind::Question,
            _ => EventKind::Event,
        }
    }
}

/// How often an event may be handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// A turn that only thinks: tried again after an error or a restart.
    AtLeastOnce,
    /// An app's code, an outward act: never twice, it fails instead.
    AtMostOnce,
}

impl Delivery {
    pub fn as_str(self) -> &'static str {
        match self {
            Delivery::AtLeastOnce => "at_least_once",
            Delivery::AtMostOnce => "at_most_once",
        }
    }

    fn parse(text: &str) -> Delivery {
        if text == "at_most_once" {
            Delivery::AtMostOnce
        } else {
            Delivery::AtLeastOnce
        }
    }
}

/// Where a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    Pending,
    Taken,
    /// Waits for a person's answer («Агент может заняться этим в фоне и написать, когда закончит. Поручить?»).
    Waiting,
    Done,
    Failed,
    Dropped,
}

impl RowState {
    pub fn as_str(self) -> &'static str {
        match self {
            RowState::Pending => "pending",
            RowState::Taken => "taken",
            RowState::Waiting => "waiting",
            RowState::Done => "done",
            RowState::Failed => "failed",
            RowState::Dropped => "dropped",
        }
    }

    fn parse(text: &str) -> RowState {
        match text {
            "taken" => RowState::Taken,
            "waiting" => RowState::Waiting,
            "done" => RowState::Done,
            "failed" => RowState::Failed,
            "dropped" => RowState::Dropped,
            _ => RowState::Pending,
        }
    }
}

/// An event to write.
#[derive(Debug, Clone)]
pub struct NewEvent {
    pub key: String,
    pub source: String,
    pub kind: EventKind,
    /// The executor the source named: none — «Распределитель» picks.
    pub executor: Option<String>,
    pub body: Value,
    /// Who started the chain: `person-<id>`, `agent-<id>`, `app-<id>`, `system`.
    pub root: String,
    pub hops: u32,
    /// The idempotency key: a second event with the same key and idem is the same event.
    pub idem: Option<String>,
    pub delivery: Delivery,
    /// Not taken before this time (ms); 0 — at once.
    pub not_before: u64,
}

impl NewEvent {
    /// A message with its text: a turn that only thinks.
    pub fn message(key: &str, source: &str, root: &str, text: &str) -> NewEvent {
        NewEvent {
            key: key.to_string(),
            source: source.to_string(),
            kind: EventKind::Message,
            executor: None,
            body: serde_json::json!({ "text": text }),
            root: root.to_string(),
            hops: 0,
            idem: None,
            delivery: Delivery::AtLeastOnce,
            not_before: 0,
        }
    }

    pub fn to(mut self, executor: &str) -> NewEvent {
        self.executor = Some(executor.to_string());
        self
    }

    pub fn idem(mut self, idem: &str) -> NewEvent {
        self.idem = Some(idem.to_string());
        self
    }

    pub fn kind(mut self, kind: EventKind) -> NewEvent {
        self.kind = kind;
        self
    }

    pub fn body(mut self, body: Value) -> NewEvent {
        self.body = body;
        self
    }

    pub fn once(mut self) -> NewEvent {
        self.delivery = Delivery::AtMostOnce;
        self
    }

    pub fn hops(mut self, hops: u32) -> NewEvent {
        self.hops = hops;
        self
    }
}

/// A row of `agent_inbox`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub key: String,
    pub source: String,
    pub kind: EventKind,
    pub executor: Option<String>,
    pub body: Value,
    pub root: String,
    pub hops: u32,
    pub idem: Option<String>,
    pub delivery: Delivery,
    pub state: RowState,
    pub tries: u32,
    pub not_before: u64,
    pub reason: Option<String>,
    pub result: Option<String>,
    pub taken_at: Option<u64>,
    pub done_at: Option<u64>,
    pub created_at: u64,
    /// The course it began or belongs to (docs/plans/course-and-lessons.md).
    pub course: Option<String>,
}

impl Event {
    /// The event's words: the body's `text`, or the body itself.
    pub fn text(&self) -> String {
        match self.body.get("text").and_then(Value::as_str) {
            Some(text) => text.to_string(),
            None if self.body.is_null() => String::new(),
            None => self.body.to_string(),
        }
    }

    /// Who the event's words are from, when the source says: a person's name, a chat's title.
    pub fn from(&self) -> Option<String> {
        self.body.get("from").and_then(Value::as_str).map(str::to_string)
    }

    fn of(row: &Row<'_>) -> rusqlite::Result<Event> {
        let body: String = row.get("body")?;
        Ok(Event {
            id: row.get("id")?,
            key: row.get("key")?,
            source: row.get("source")?,
            kind: EventKind::parse(&row.get::<_, String>("kind")?),
            executor: row.get("executor")?,
            body: serde_json::from_str(&body).unwrap_or(Value::String(body)),
            root: row.get("root")?,
            hops: row.get::<_, i64>("hops")?.max(0) as u32,
            idem: row.get("idem")?,
            delivery: Delivery::parse(&row.get::<_, String>("delivery")?),
            state: RowState::parse(&row.get::<_, String>("state")?),
            tries: row.get::<_, i64>("tries")?.max(0) as u32,
            not_before: row.get::<_, i64>("not_before")?.max(0) as u64,
            reason: row.get("reason")?,
            result: row.get("result")?,
            taken_at: row.get::<_, Option<i64>>("taken_at")?.map(|at| at.max(0) as u64),
            done_at: row.get::<_, Option<i64>>("done_at")?.map(|at| at.max(0) as u64),
            created_at: row.get::<_, i64>("created_at")?.max(0) as u64,
            course: row.get("course")?,
        })
    }
}

/// What `put` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Put {
    /// Written, the worker signalled.
    Written(String),
    /// The same key and idem were written before: nothing new.
    Same(String),
    /// Not written: the chain is too long. The reason is the journal's.
    Dropped(String),
}

impl Put {
    pub fn id(&self) -> Option<&str> {
        match self {
            Put::Written(id) | Put::Same(id) => Some(id),
            Put::Dropped(_) => None,
        }
    }
}

/// What a failed turn did to its rows.
#[derive(Debug, Default)]
pub struct Failed {
    /// Back to `pending` for another try.
    pub again: usize,
    /// Failed for good: the person gets a line.
    pub given_up: Vec<Event>,
    /// The try that failed (the highest of the rows), and when the next one may come (ms): for the log.
    pub tries: u32,
    pub next_at: Option<u64>,
}

/// How many events a source writes in an hour at most; none — no fuse.
pub fn per_hour(source: &str) -> Option<usize> {
    match source {
        sources::TELEGRAM => Some(60),
        sources::MCP => Some(120),
        _ if source.starts_with("app-") => Some(60),
        _ => None,
    }
}

/// The durable queue.
pub struct Inbox {
    db: Arc<Db>,
    signal: Arc<Notify>,
    /// A station keeps fewer rows for less time.
    station: bool,
}

const COLUMNS: &str = "id, key, source, kind, executor, body, root, hops, idem, delivery, state, tries, not_before, \
                       reason, result, taken_at, done_at, created_at, course";

impl Inbox {
    pub fn new(db: Arc<Db>, station: bool) -> Arc<Inbox> {
        Arc::new(Inbox { db, signal: Arc::new(Notify::new()), station })
    }

    /// The worker waits on it.
    pub fn signal(&self) -> Arc<Notify> {
        self.signal.clone()
    }

    /// Writes an event, then signals the worker.
    pub fn put(&self, event: NewEvent) -> Put {
        self.put_at(event, now_ms())
    }

    pub fn put_at(&self, mut event: NewEvent, now: u64) -> Put {
        if event.hops > MAX_HOPS {
            tracing::info!(target: "inbox", "an event of {} from {} dropped: its chain took {} steps", event.key, event.source, event.hops);
            return Put::Dropped("hops".to_string());
        }
        let body = fitted(&mut event.body);
        let id = format!("e-{}", random_hex(8));
        let course = self.course_of(&event.key);
        let written = self.db.transaction(|tx| {
            if let Some(idem) = &event.idem {
                let same: Option<String> = tx
                    .query_row(
                        "SELECT id FROM agent_inbox WHERE key = ?1 AND idem = ?2",
                        params![event.key, idem],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(same) = same {
                    return Ok(Put::Same(same));
                }
            }
            // The key's fuse: the oldest pending row goes.
            let pending: i64 = tx.query_row(
                "SELECT COUNT(*) FROM agent_inbox WHERE key = ?1 AND state = 'pending'",
                params![event.key],
                |row| row.get(0),
            )?;
            if pending as usize >= PENDING_PER_KEY {
                drop_oldest(tx, "key = ?1", &event.key, "fuse:key", now)?;
            }
            // The source's fuse an hour.
            if let Some(cap) = per_hour(&event.source) {
                let written: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM agent_inbox WHERE source = ?1 AND created_at > ?2 AND state != 'dropped'",
                    params![event.source, now.saturating_sub(HOUR_MS) as i64],
                    |row| row.get(0),
                )?;
                if written as usize >= cap {
                    drop_oldest(tx, "source = ?1", &event.source, "fuse:source", now)?;
                }
            }
            tx.execute(
                "INSERT INTO agent_inbox (id, key, source, kind, executor, body, root, hops, idem, delivery, state,
                     tries, not_before, created_at, course)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'pending', 0, ?11, ?12, ?13)",
                params![
                    id,
                    event.key,
                    event.source,
                    event.kind.as_str(),
                    event.executor,
                    body,
                    event.root,
                    event.hops as i64,
                    event.idem,
                    event.delivery.as_str(),
                    event.not_before as i64,
                    now as i64,
                    course,
                ],
            )?;
            Ok(Put::Written(id.clone()))
        });
        match written {
            Ok(put) => {
                if matches!(put, Put::Written(_)) {
                    self.course_in(&course, &id, &event);
                    self.signal.notify_one();
                }
                put
            }
            Err(error) => {
                tracing::warn!(target: "inbox", "an event of {} was not written: {error}", event.key);
                Put::Dropped(format!("db:{error}"))
            }
        }
    }

    /// Writes an event that needs no turn, as done: a work's result its own path told already (docs/plans/always-on.md,
    /// stage 3). Nothing is lost, and what reads a key's events (the restart rules, the wake card) finds it with the
    /// rest. No fuse, no signal.
    pub fn record(&self, mut event: NewEvent, result: &str) -> Put {
        let now = now_ms();
        let body = fitted(&mut event.body);
        let id = format!("e-{}", random_hex(8));
        let course = self.course_of(&event.key);
        let written = self.db.transaction(|tx| {
            if let Some(idem) = &event.idem {
                let same: Option<String> = tx
                    .query_row(
                        "SELECT id FROM agent_inbox WHERE key = ?1 AND idem = ?2",
                        params![event.key, idem],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(same) = same {
                    return Ok(Put::Same(same));
                }
            }
            tx.execute(
                "INSERT INTO agent_inbox (id, key, source, kind, executor, body, root, hops, idem, delivery, state,
                     tries, not_before, result, done_at, created_at, course)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'done', 0, 0, ?11, ?12, ?12, ?13)",
                params![
                    id,
                    event.key,
                    event.source,
                    event.kind.as_str(),
                    event.executor,
                    body,
                    event.root,
                    event.hops as i64,
                    event.idem,
                    event.delivery.as_str(),
                    cut(result, 300),
                    now as i64,
                    course,
                ],
            )?;
            Ok(Put::Written(id.clone()))
        });
        written.unwrap_or_else(|error| {
            tracing::warn!(target: "inbox", "a record of {} was not written: {error}", event.key);
            Put::Dropped(format!("db:{error}"))
        })
    }

    /// The keys with a pending row that is due and no turn taken, oldest first.
    pub fn ready_keys(&self, now: u64) -> Vec<String> {
        self.db
            .with(|c| {
                let mut statement = c.prepare(
                    "SELECT key FROM agent_inbox WHERE state = 'pending' AND not_before <= ?1
                       AND key NOT IN (SELECT key FROM agent_inbox WHERE state = 'taken')
                     GROUP BY key ORDER BY MIN(created_at)",
                )?;
                let keys = statement.query_map(params![now as i64], |row| row.get(0))?.collect();
                keys
            })
            .unwrap_or_default()
    }

    /// When the next pending row is due, if any is waiting for its pause.
    pub fn next_due(&self) -> Option<u64> {
        self.db
            .with(|c| {
                c.query_row("SELECT MIN(not_before) FROM agent_inbox WHERE state = 'pending'", [], |row| {
                    row.get::<_, Option<i64>>(0)
                })
            })
            .ok()
            .flatten()
            .map(|at| at.max(0) as u64)
    }

    /// Takes a key's batch: its due pending rows in order, at most `BATCH`, marked `taken`.
    pub fn take(&self, key: &str, now: u64) -> Vec<Event> {
        self.db
            .transaction(|tx| {
                let busy: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM agent_inbox WHERE key = ?1 AND state = 'taken'",
                    params![key],
                    |row| row.get(0),
                )?;
                if busy > 0 {
                    return Ok(Vec::new());
                }
                let events: Vec<Event> = {
                    let mut statement = tx.prepare(&format!(
                        "SELECT {COLUMNS} FROM agent_inbox WHERE key = ?1 AND state = 'pending' AND not_before <= ?2
                         ORDER BY created_at, rowid LIMIT ?3"
                    ))?;
                    let rows = statement.query_map(params![key, now as i64, BATCH as i64], Event::of)?;
                    rows.collect::<rusqlite::Result<_>>()?
                };
                for event in &events {
                    tx.execute(
                        "UPDATE agent_inbox SET state = 'taken', taken_at = ?2 WHERE id = ?1",
                        params![event.id, now as i64],
                    )?;
                }
                Ok(events
                    .into_iter()
                    .map(|mut event| {
                        event.state = RowState::Taken;
                        event.taken_at = Some(now);
                        event
                    })
                    .collect())
            })
            .inspect(|events: &Vec<Event>| {
                use crate::course::{self, kinds, Event as Logged, How};
                for event in events {
                    self.db.course().write(
                        Logged::new(
                            event.course.as_deref().unwrap_or(course::NONE),
                            kinds::INBOX_TAKEN,
                            course::DUOWAVE,
                            How::Seen,
                        )
                        .data(serde_json::json!({ "key": event.key, "id": event.id, "tries": event.tries })),
                    );
                }
            })
            .unwrap_or_default()
    }

    /// The database the inbox is kept in.
    pub fn db(&self) -> &Arc<Db> {
        &self.db
    }

    /// The course of an event that comes in: this task's (a turn's own words), a work's for a work's result, a new
    /// one otherwise: an outside message, a timer, an app's event are beginnings.
    fn course_of(&self, key: &str) -> String {
        use crate::course::{self, Owner};
        let known = course::current().or_else(|| {
            let work = key.strip_prefix("work-")?;
            course::course_of(&self.db, Owner::Work, work)
        });
        course::course_or_new(known.as_deref())
    }

    /// `inbox.in`: who the chain began with, the key, the source and the kind.
    fn course_in(&self, course: &str, id: &str, event: &NewEvent) {
        use crate::course::{self, kinds, Event as Logged, How};
        let who = if event.root == "system" { course::DUOWAVE.to_string() } else { event.root.clone() };
        let text = event.body.get("text").and_then(Value::as_str).unwrap_or_default();
        self.db.course().write(Logged::new(course, kinds::INBOX_IN, who, How::Seen).text(text).data(
            serde_json::json!({
                "id": id,
                "key": event.key,
                "source": event.source,
                "kind": event.kind.as_str(),
                "executor": event.executor,
            }),
        ));
    }

    /// The turn ended well: its rows are done, with what it did.
    pub fn finish(&self, ids: &[String], result: &str) {
        let now = now_ms() as i64;
        let result = cut(result, 1000);
        let _ = self.db.transaction(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE agent_inbox SET state = 'done', done_at = ?2, result = ?3 WHERE id = ?1",
                    params![id, now, result],
                )?;
            }
            Ok(())
        });
    }

    /// The turn failed: each row goes back for another try after its pause, or fails — an `at_most_once` row at once,
    /// any row after its last try.
    pub fn fail(&self, ids: &[String], error: &str, now: u64) -> Failed {
        let error = cut(error, 500);
        let mut failed = Failed::default();
        let _ = self.db.transaction(|tx| {
            for id in ids {
                let Some(event) = get(tx, id)? else { continue };
                let tries = event.tries + 1;
                failed.tries = failed.tries.max(tries);
                if event.delivery == Delivery::AtMostOnce || tries >= TRIES {
                    tx.execute(
                        "UPDATE agent_inbox SET state = 'failed', tries = ?2, reason = ?3, done_at = ?4 WHERE id = ?1",
                        params![id, tries as i64, error, now as i64],
                    )?;
                    let mut event = event;
                    event.state = RowState::Failed;
                    event.tries = tries;
                    event.reason = Some(error.clone());
                    failed.given_up.push(event);
                } else {
                    let pause = PAUSES_MS[(tries as usize - 1).min(PAUSES_MS.len() - 1)];
                    tx.execute(
                        "UPDATE agent_inbox SET state = 'pending', tries = ?2, reason = ?3, not_before = ?4,
                             taken_at = NULL WHERE id = ?1",
                        params![id, tries as i64, error, (now + pause) as i64],
                    )?;
                    failed.again += 1;
                    failed.next_at = Some(failed.next_at.map_or(now + pause, |next: u64| next.max(now + pause)));
                }
            }
            Ok(())
        });
        failed
    }

    /// The turn failed in a way no try mends: its rows fail now.
    pub fn give_up(&self, ids: &[String], error: &str, now: u64) -> Vec<Event> {
        let error = cut(error, 500);
        let mut given_up = Vec::new();
        let _ = self.db.transaction(|tx| {
            for id in ids {
                let Some(mut event) = get(tx, id)? else { continue };
                tx.execute(
                    "UPDATE agent_inbox SET state = 'failed', reason = ?2, done_at = ?3 WHERE id = ?1",
                    params![id, error, now as i64],
                )?;
                event.state = RowState::Failed;
                event.reason = Some(error.clone());
                given_up.push(event);
            }
            Ok(())
        });
        given_up
    }

    /// The live lane took the key: the rows go back for the next turn, no try counted.
    pub fn give_back(&self, ids: &[String]) {
        let _ = self.db.transaction(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE agent_inbox SET state = 'pending', taken_at = NULL WHERE id = ?1 AND state = 'taken'",
                    params![id],
                )?;
            }
            Ok(())
        });
        self.signal.notify_one();
    }

    /// What the turn needs is not there now (a computer asleep, docs/plans/always-on.md, section 12): the rows go back
    /// as pending from `until` on, no try counted.
    pub fn later(&self, ids: &[String], reason: &str, until: u64) {
        let _ = self.db.transaction(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE agent_inbox SET state = 'pending', reason = ?2, not_before = ?3, taken_at = NULL
                     WHERE id = ?1 AND state = 'taken'",
                    params![id, reason, until as i64],
                )?;
            }
            Ok(())
        });
    }

    /// The rows wait for a person's answer, at most until `until`; then they go on as pending.
    pub fn wait(&self, ids: &[String], reason: &str, until: u64) {
        let _ = self.db.transaction(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE agent_inbox SET state = 'waiting', reason = ?2, not_before = ?3, taken_at = NULL
                     WHERE id = ?1",
                    params![id, reason, until as i64],
                )?;
            }
            Ok(())
        });
    }

    /// A person answered: the waiting rows of `reason` go on as pending at once, with the answer in `result`.
    pub fn answered(&self, reason: &str, answer: &str) -> Vec<String> {
        let ids: Vec<String> = self
            .db
            .with(|c| {
                let mut statement = c.prepare("SELECT id FROM agent_inbox WHERE state = 'waiting' AND reason = ?1")?;
                let ids = statement.query_map(params![reason], |row| row.get(0))?.collect();
                ids
            })
            .unwrap_or_default();
        let _ = self.db.transaction(|tx| {
            for id in &ids {
                tx.execute(
                    "UPDATE agent_inbox SET state = 'pending', not_before = 0, result = ?2 WHERE id = ?1",
                    params![id, format!("answer:{answer}")],
                )?;
            }
            Ok(())
        });
        if !ids.is_empty() {
            self.signal.notify_one();
        }
        ids
    }

    /// An event written as waiting for a person's answer at once (docs/plans/always-on.md, section 6): a live phrase
    /// «Распределитель» asked about. Not taken before `until`: the answer, or the end of the wait, moves it on.
    pub fn put_waiting(&self, mut event: NewEvent, reason: &str, until: u64) -> Put {
        event.not_before = until;
        let put = self.put(event);
        if let Put::Written(id) = &put {
            self.wait(std::slice::from_ref(id), reason, until);
        }
        put
    }

    /// The rows waiting for the answer of `reason`.
    pub fn waiting_of(&self, reason: &str) -> Vec<Event> {
        self.db
            .with(|c| {
                let mut statement = c.prepare(&format!(
                    "SELECT {COLUMNS} FROM agent_inbox WHERE state = 'waiting' AND reason = ?1 ORDER BY created_at, rowid"
                ))?;
                let rows = statement.query_map(params![reason], Event::of)?.collect();
                rows
            })
            .unwrap_or_default()
    }

    /// Writes `value` under `name` in the rows' bodies: «Распределитель»'s question, which the rows carry while they
    /// wait for its answer.
    pub fn note(&self, ids: &[String], name: &str, value: &Value) {
        let path = format!("$.{name}");
        let value = value.to_string();
        let _ = self.db.transaction(|tx| {
            for id in ids {
                tx.execute(
                    "UPDATE agent_inbox SET body = json_set(body, ?2, json(?3)) WHERE id = ?1 AND json_valid(body)",
                    params![id, path, value],
                )?;
            }
            Ok(())
        });
    }

    /// The rows done with this result: a work begun by a turn (`work <id>`).
    pub fn done_with(&self, result: &str) -> Vec<Event> {
        self.db
            .with(|c| {
                let mut statement =
                    c.prepare(&format!("SELECT {COLUMNS} FROM agent_inbox WHERE state = 'done' AND result = ?1"))?;
                let rows = statement.query_map(params![result], Event::of)?.collect();
                rows
            })
            .unwrap_or_default()
    }

    /// Waiting rows whose wait ended with no answer go on as pending: the default takes them.
    pub fn wake_waiting(&self, now: u64) -> usize {
        let woken = self
            .db
            .with(|c| {
                c.execute(
                    "UPDATE agent_inbox SET state = 'pending', result = 'answer:none'
                     WHERE state = 'waiting' AND not_before <= ?1",
                    params![now as i64],
                )
            })
            .unwrap_or(0);
        if woken > 0 {
            self.signal.notify_one();
        }
        woken
    }

    /// The gateway started again (section 10): a taken row goes back to pending with one more try; an
    /// `at_most_once` one fails, since it may have acted. Waiting rows keep waiting.
    pub fn restart(&self, now: u64) -> Vec<Event> {
        let taken: Vec<Event> = self
            .db
            .with(|c| {
                let mut statement = c.prepare(&format!("SELECT {COLUMNS} FROM agent_inbox WHERE state = 'taken'"))?;
                let rows = statement.query_map([], Event::of)?.collect();
                rows
            })
            .unwrap_or_default();
        let mut failed = Vec::new();
        let _ = self.db.transaction(|tx| {
            for event in &taken {
                let tries = event.tries + 1;
                if event.delivery == Delivery::AtMostOnce || tries >= TRIES {
                    tx.execute(
                        "UPDATE agent_inbox SET state = 'failed', tries = ?2, reason = 'restart', done_at = ?3
                         WHERE id = ?1",
                        params![event.id, tries as i64, now as i64],
                    )?;
                    let mut event = event.clone();
                    event.state = RowState::Failed;
                    event.tries = tries;
                    event.reason = Some("restart".to_string());
                    failed.push(event);
                } else {
                    tx.execute(
                        "UPDATE agent_inbox SET state = 'pending', tries = ?2, taken_at = NULL WHERE id = ?1",
                        params![event.id, tries as i64],
                    )?;
                }
            }
            Ok(())
        });
        if !taken.is_empty() {
            tracing::info!(target: "inbox", "{} event(s) were in a turn when the gateway stopped: {} go again, {} failed", taken.len(), taken.len() - failed.len(), failed.len());
            self.signal.notify_one();
        }
        failed
    }

    /// Ended rows older than their keeping time go; a station keeps at most 500 rows.
    pub fn clean(&self, now: u64) -> usize {
        let keep = if self.station { 2 * DAY_MS } else { 7 * DAY_MS };
        let mut removed = self
            .db
            .with(|c| {
                c.execute(
                    "DELETE FROM agent_inbox WHERE state IN ('done', 'failed', 'dropped') AND created_at < ?1",
                    params![now.saturating_sub(keep) as i64],
                )
            })
            .unwrap_or(0);
        if self.station {
            removed += self
                .db
                .with(|c| {
                    c.execute(
                        "DELETE FROM agent_inbox WHERE state IN ('done', 'failed', 'dropped') AND id NOT IN
                           (SELECT id FROM agent_inbox ORDER BY created_at DESC LIMIT 500)",
                        [],
                    )
                })
                .unwrap_or(0);
        }
        removed
    }

    /// A row.
    pub fn get(&self, id: &str) -> Option<Event> {
        self.db.with(|c| get(c, id)).ok().flatten()
    }

    /// The newest rows, of one key or all, for the panel and «Журнал».
    pub fn list(&self, key: Option<&str>, limit: usize) -> Vec<Event> {
        self.db
            .with(|c| match key {
                Some(key) => {
                    let mut statement = c.prepare(&format!(
                        "SELECT {COLUMNS} FROM agent_inbox WHERE key = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2"
                    ))?;
                    let rows = statement.query_map(params![key, limit as i64], Event::of)?.collect();
                    rows
                }
                None => {
                    let mut statement = c.prepare(&format!(
                        "SELECT {COLUMNS} FROM agent_inbox ORDER BY created_at DESC, rowid DESC LIMIT ?1"
                    ))?;
                    let rows = statement.query_map(params![limit as i64], Event::of)?.collect();
                    rows
                }
            })
            .unwrap_or_default()
    }

    /// How many rows are in each state: the developer page's numbers.
    pub fn counts(&self) -> Vec<(String, u64)> {
        self.db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT state, COUNT(*) FROM agent_inbox GROUP BY state ORDER BY state")?;
                let rows = statement
                    .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?.max(0) as u64)))?
                    .collect();
                rows
            })
            .unwrap_or_default()
    }
}

fn get(c: &rusqlite::Connection, id: &str) -> rusqlite::Result<Option<Event>> {
    c.query_row(&format!("SELECT {COLUMNS} FROM agent_inbox WHERE id = ?1"), params![id], Event::of).optional()
}

/// Drops the oldest pending row that matches `filter` (one `?1` parameter); none pending — nothing.
fn drop_oldest(
    tx: &rusqlite::Transaction<'_>,
    filter: &str,
    value: &str,
    reason: &str,
    now: u64,
) -> rusqlite::Result<()> {
    let oldest: Option<String> = tx
        .query_row(
            &format!(
                "SELECT id FROM agent_inbox WHERE {filter} AND state = 'pending' ORDER BY created_at, rowid LIMIT 1"
            ),
            params![value],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(oldest) = oldest {
        tracing::info!(target: "inbox", "the event {oldest} dropped: {reason}");
        tx.execute(
            "UPDATE agent_inbox SET state = 'dropped', reason = ?2, done_at = ?3 WHERE id = ?1",
            params![oldest, reason, now as i64],
        )?;
    }
    Ok(())
}

/// The body as text, cut to `BODY_MAX`: a long `text` is shortened, anything else too long keeps only its text.
fn fitted(body: &mut Value) -> String {
    let text = body.to_string();
    if text.len() <= BODY_MAX {
        return text;
    }
    if let Some(Value::String(words)) = body.get_mut("text") {
        let over = text.len() - BODY_MAX + 64;
        let keep = words.len().saturating_sub(over);
        *words = format!("{}…", cut(words, keep));
        let text = body.to_string();
        if text.len() <= BODY_MAX {
            return text;
        }
    }
    serde_json::json!({ "text": cut(&text, BODY_MAX - 64), "cut": true }).to_string()
}

/// At most `max` bytes, on a character's edge.
pub fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inbox() -> Arc<Inbox> {
        Inbox::new(Arc::new(Db::memory()), false)
    }

    #[test]
    fn events_of_a_key_wait_and_go_in_one_batch_in_order() {
        let inbox = inbox();
        let now = 1_000_000;
        inbox.put_at(NewEvent::message("thread-a", "telegram", "person-1", "привет"), now);
        inbox.put_at(NewEvent::message("thread-a", "telegram", "person-1", "как дела"), now + 1);
        inbox.put_at(NewEvent::message("thread-b", "telegram", "person-2", "другое"), now + 2);
        assert_eq!(inbox.ready_keys(now + 10), vec!["thread-a".to_string(), "thread-b".to_string()]);
        let batch = inbox.take("thread-a", now + 10);
        assert_eq!(batch.iter().map(Event::text).collect::<Vec<_>>(), vec!["привет", "как дела"]);
        // A key with a turn going takes no second batch, and is not ready.
        inbox.put_at(NewEvent::message("thread-a", "telegram", "person-1", "ещё"), now + 20);
        assert!(inbox.take("thread-a", now + 30).is_empty());
        assert_eq!(inbox.ready_keys(now + 30), vec!["thread-b".to_string()]);
        inbox.finish(&batch.iter().map(|e| e.id.clone()).collect::<Vec<_>>(), "answered");
        let next = inbox.take("thread-a", now + 40);
        assert_eq!(next.iter().map(Event::text).collect::<Vec<_>>(), vec!["ещё"]);
    }

    #[test]
    fn the_same_idem_is_one_event() {
        let inbox = inbox();
        let first = inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "x").idem("tg-1"));
        let second = inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "x").idem("tg-1"));
        assert!(matches!(first, Put::Written(_)));
        assert_eq!(second, Put::Same(first.id().unwrap().to_string()));
        assert_eq!(inbox.list(None, 10).len(), 1);
    }

    #[test]
    fn a_batch_is_at_most_twenty() {
        let inbox = inbox();
        for n in 0..25 {
            inbox.put_at(NewEvent::message("thread-a", "system", "system", &n.to_string()), 1000 + n);
        }
        assert_eq!(inbox.take("thread-a", 2000).len(), BATCH);
    }

    #[test]
    fn a_failed_turn_tries_again_after_its_pause_and_gives_up_after_five() {
        let inbox = inbox();
        let id = inbox.put_at(NewEvent::message("thread-a", "telegram", "person-1", "x"), 0).id().unwrap().to_string();
        let mut now = 10;
        for attempt in 1..TRIES {
            let batch = inbox.take("thread-a", now);
            assert_eq!(batch.len(), 1, "attempt {attempt}");
            let failed = inbox.fail(std::slice::from_ref(&id), "model down", now);
            assert_eq!(failed.again, 1);
            assert!(inbox.take("thread-a", now + 1).is_empty(), "waits for its pause");
            now += 600_001;
        }
        inbox.take("thread-a", now);
        let failed = inbox.fail(std::slice::from_ref(&id), "model down", now);
        assert_eq!(failed.given_up.len(), 1);
        assert_eq!(inbox.get(&id).unwrap().state, RowState::Failed);
    }

    #[test]
    fn an_at_most_once_event_never_goes_twice() {
        let inbox = inbox();
        let id = inbox.put(NewEvent::message("app-x", "app-x", "app-x", "tick").once()).id().unwrap().to_string();
        inbox.take("app-x", now_ms());
        let failed = inbox.fail(std::slice::from_ref(&id), "code threw", now_ms());
        assert_eq!(failed.given_up.len(), 1);
        // And a restart in the middle of its turn fails it as well.
        let other = inbox.put(NewEvent::message("app-y", "app-y", "app-y", "tick").once()).id().unwrap().to_string();
        inbox.take("app-y", now_ms());
        let failed = inbox.restart(now_ms());
        assert_eq!(failed.iter().map(|e| e.id.clone()).collect::<Vec<_>>(), vec![other]);
    }

    #[test]
    fn a_restart_gives_a_taken_turn_back_with_one_more_try() {
        let inbox = inbox();
        let id = inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "x")).id().unwrap().to_string();
        inbox.take("thread-a", now_ms());
        assert!(inbox.restart(now_ms()).is_empty());
        let event = inbox.get(&id).unwrap();
        assert_eq!((event.state, event.tries), (RowState::Pending, 1));
        // A waiting row keeps waiting.
        inbox.take("thread-a", now_ms());
        inbox.wait(std::slice::from_ref(&id), "ask-1", now_ms() + 60_000);
        inbox.restart(now_ms());
        assert_eq!(inbox.get(&id).unwrap().state, RowState::Waiting);
        assert_eq!(inbox.answered("ask-1", "yes"), vec![id.clone()]);
        assert_eq!(inbox.get(&id).unwrap().state, RowState::Pending);
    }

    #[test]
    fn the_fuses_drop_the_oldest() {
        let inbox = inbox();
        let now = 10_000_000;
        let first = inbox.put_at(NewEvent::message("thread-a", "telegram", "p", "0"), now).id().unwrap().to_string();
        for n in 1..60 {
            inbox.put_at(NewEvent::message(&format!("thread-{n}"), "telegram", "p", "x"), now + n);
        }
        // The 61st message of the hour: the oldest pending one goes.
        inbox.put_at(NewEvent::message("thread-z", "telegram", "p", "new"), now + 100);
        let dropped = inbox.get(&first).unwrap();
        assert_eq!((dropped.state, dropped.reason.as_deref()), (RowState::Dropped, Some("fuse:source")));
        // A chain of more than four steps is not written.
        assert_eq!(
            inbox.put(NewEvent::message("thread-a", "system", "agent-1", "x").hops(5)),
            Put::Dropped("hops".to_string())
        );
    }

    #[test]
    fn a_long_body_is_cut() {
        let inbox = inbox();
        let long = "а".repeat(20_000);
        let id = inbox.put(NewEvent::message("thread-a", "telegram", "p", &long)).id().unwrap().to_string();
        let event = inbox.get(&id).unwrap();
        assert!(event.body.to_string().len() <= BODY_MAX);
        assert!(event.text().ends_with('…'));
    }

    #[test]
    fn the_live_lane_gives_the_rows_back_with_no_try() {
        let inbox = inbox();
        let id = inbox.put(NewEvent::message("thread-a", "telegram", "p", "x")).id().unwrap().to_string();
        inbox.take("thread-a", now_ms());
        inbox.give_back(std::slice::from_ref(&id));
        let event = inbox.get(&id).unwrap();
        assert_eq!((event.state, event.tries), (RowState::Pending, 0));
    }

    #[test]
    fn old_ended_rows_are_cleaned() {
        let inbox = Inbox::new(Arc::new(Db::memory()), true);
        let id = inbox.put_at(NewEvent::message("thread-a", "telegram", "p", "x"), 0).id().unwrap().to_string();
        inbox.take("thread-a", 1);
        inbox.finish(std::slice::from_ref(&id), "ok");
        assert_eq!(inbox.clean(3 * DAY_MS), 1);
        assert!(inbox.get(&id).is_none());
    }

    #[test]
    fn a_result_told_by_its_path_is_written_down_as_done_and_wants_no_turn() {
        let inbox = inbox();
        let record = || {
            NewEvent::message("thread-a", &sources::work("w1"), "person-1", "")
                .kind(EventKind::Result)
                .body(serde_json::json!({ "work": "w1", "text": "Готово" }))
                .idem("result:w1:ready")
        };
        let written = inbox.record(record(), "ready");
        let id = written.id().unwrap().to_string();
        assert_eq!(inbox.record(record(), "ready"), Put::Same(id.clone()), "once a work and an end");
        let event = inbox.get(&id).unwrap();
        assert_eq!(
            (event.state, event.kind, event.result.as_deref()),
            (RowState::Done, EventKind::Result, Some("ready"))
        );
        assert!(inbox.ready_keys(now_ms() + 1000).is_empty());
    }
}
