//! The clock (docs/plans/always-on.md, section 4): one table, `agent_timers`, for everything that wakes by time — an
//! agent's follow-ups and watches, regular tasks with a thread, our own reminders, the apps' rhythms and the delayed
//! commands. The station's own timers and alarms stay the station's; sleep stays as it is.
//!
//! - **The clock only writes events.** When a timer comes, it writes an inbox event for the timer's key and moves
//!   `next_at`. It runs nothing itself: the worker gives the turn, and an app's rhythm reaches the app's code
//!   `at_most_once`, with no «Распределитель» and no model.
//! - **One tick of 15 s,** at the centre only.
//! - **Fuses:** an agent sets at most 20 timers; a rhythm runs at most once in 5 minutes (a watch once in 15 minutes by
//!   default) and 48 times a day; 5 failures in a row turn a timer off, with a line to the person; a run late by over
//!   6 hours is given up, and after a sleep only the latest late run goes.
//! - **Timers travel with a move** in the settings package. The inbox, the outbox and the journals do not.
//! - **The apps' rhythms and the delayed commands** are rows here too (rows.rs), run by their own rules on this one
//!   tick (`Rider`): the plugins' fuses and speech, the commands' «late by 10 minutes». The clock writes no event for
//!   them, and «Расписание» switches and removes them through their source.

pub mod connector;
pub mod last;
pub mod rhythm;
pub mod routes;
pub mod rows;
pub mod tools;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;

use futures::future::BoxFuture;

use chrono_tz::Tz;
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::inbox::worker::{Ended, Turn};
use crate::inbox::{Delivery, EventKind, Inbox, NewEvent, Put};
use crate::router::budgets::Act;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;
use last::{LastRun, CHECK_FAILED};
use rhythm::{next_after, When};

/// The tick.
pub const TICK: Duration = Duration::from_secs(15);
/// Timers an agent keeps at most.
pub const AGENT_TIMERS: usize = 20;
/// A rhythm of an agent runs at most once in this many minutes.
pub const EVERY_MIN_AGENT: u32 = 5;
/// A watch runs at most once in this many minutes, unless the person asked for more often.
pub const WATCH_MIN: u32 = 15;
/// Runs a day, at most, by default.
pub const PER_DAY: u32 = 48;
/// Failures in a row that turn a timer off.
pub const FAILURES: u32 = 5;
/// A run late by more than this is given up.
pub const GIVE_UP_MS: u64 = 6 * 3_600_000;
const DAY_MS: u64 = 24 * 3_600_000;

/// What a timer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerKind {
    /// Once, at a moment.
    Once,
    /// A rhythm: a regular task, an app's rhythm.
    Every,
    /// A rhythm that watches something and says when it changes.
    Watch,
}

impl TimerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TimerKind::Once => "once",
            TimerKind::Every => "every",
            TimerKind::Watch => "watch",
        }
    }

    fn parse(text: &str) -> TimerKind {
        match text {
            "every" => TimerKind::Every,
            "watch" => TimerKind::Watch,
            _ => TimerKind::Once,
        }
    }
}

/// A row of `agent_timers`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    pub id: String,
    /// Who set it: `agent-<id>`, `thinking`, `app-<id>`, `person-<id>`, `system`.
    pub owner: String,
    /// Which key gets the event.
    pub key: String,
    pub kind: TimerKind,
    /// The rhythm; none for a once.
    pub rhythm: Option<When>,
    /// What the executor gets.
    pub task: String,
    pub title: String,
    /// The executor the event names; none — «Распределитель» picks.
    pub executor: Option<String>,
    /// The source's own data.
    pub data: Value,
    pub until_at: Option<u64>,
    pub next_at: Option<u64>,
    pub last_at: Option<u64>,
    /// What the last run came to, or why it did not come (last.rs).
    pub last: Option<String>,
    pub per_day: u32,
    /// The day's runs: the day (`YYYY-MM-DD` on the home's clock) and how many.
    pub day_runs: Option<(String, u32)>,
    pub failures: u32,
    pub enabled: bool,
    pub root: String,
    pub budget_micro: Option<u64>,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Timer {
    fn of(row: &Row<'_>) -> rusqlite::Result<Timer> {
        let rhythm: Option<String> = row.get("rhythm")?;
        let data: Option<String> = row.get("data")?;
        let day_runs: Option<String> = row.get("day_runs")?;
        let number = |name: &str| -> rusqlite::Result<Option<u64>> {
            Ok(row.get::<_, Option<i64>>(name)?.map(|value| value.max(0) as u64))
        };
        Ok(Timer {
            id: row.get("id")?,
            owner: row.get("owner")?,
            key: row.get("key")?,
            kind: TimerKind::parse(&row.get::<_, String>("kind")?),
            rhythm: rhythm.and_then(|text| serde_json::from_str(&text).ok()),
            task: row.get("task")?,
            title: row.get("title")?,
            executor: row.get("executor")?,
            data: data.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null),
            until_at: number("until_at")?,
            next_at: number("next_at")?,
            last_at: number("last_at")?,
            last: row.get("last")?,
            per_day: row.get::<_, i64>("per_day")?.max(0) as u32,
            day_runs: day_runs.and_then(|text| {
                let (day, runs) = text.split_once(':')?;
                Some((day.to_string(), runs.parse().ok()?))
            }),
            failures: row.get::<_, i64>("failures")?.max(0) as u32,
            enabled: row.get::<_, i64>("enabled")? != 0,
            root: row.get("root")?,
            budget_micro: number("budget_micro")?,
            created_at: row.get::<_, i64>("created_at")?.max(0) as u64,
            updated_at: row.get::<_, i64>("updated_at")?.max(0) as u64,
        })
    }

    /// The work it was set for (docs/plans/projects-board.md, §9): an agent's timer set in a task names it in its
    /// data. That task's rule line is the timer, and the task stays on the board while it is on.
    pub fn work(&self) -> Option<&str> {
        self.data.get("work").and_then(Value::as_str).filter(|work| !work.is_empty())
    }

    /// The thread its runs write to: the key's, or the one its data names.
    pub fn thread(&self) -> Option<String> {
        self.data
            .get("thread")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| crate::inbox::keys::thread_of(&self.key).map(str::to_string))
    }

    fn runs_on(&self, day: &str) -> u32 {
        match &self.day_runs {
            Some((known, runs)) if known == day => *runs,
            _ => 0,
        }
    }
}

/// A timer to set.
#[derive(Debug, Clone)]
pub struct NewTimer {
    pub owner: String,
    pub key: String,
    pub kind: TimerKind,
    pub rhythm: Option<When>,
    /// A once: when (ms).
    pub at: Option<u64>,
    pub task: String,
    pub title: String,
    pub executor: Option<String>,
    pub data: Value,
    pub until_at: Option<u64>,
    pub per_day: u32,
    pub root: String,
    pub budget_micro: Option<u64>,
}

impl NewTimer {
    pub fn once(owner: &str, key: &str, at: u64, task: &str) -> NewTimer {
        NewTimer {
            owner: owner.to_string(),
            key: key.to_string(),
            kind: TimerKind::Once,
            rhythm: None,
            at: Some(at),
            task: task.to_string(),
            title: title_of(task),
            executor: None,
            data: Value::Null,
            until_at: None,
            per_day: PER_DAY,
            root: owner.to_string(),
            budget_micro: None,
        }
    }

    pub fn every(owner: &str, key: &str, kind: TimerKind, rhythm: When, task: &str) -> NewTimer {
        NewTimer { kind, rhythm: Some(rhythm), at: None, ..NewTimer::once(owner, key, 0, task) }
    }
}

/// What of a timer changes; none: it stays as it was.
#[derive(Debug, Clone, Default)]
pub struct Change {
    pub rhythm: Option<When>,
    /// A once: when (ms).
    pub at: Option<u64>,
    pub until_at: Option<u64>,
    pub task: Option<String>,
    pub title: Option<String>,
}

impl Change {
    pub fn nothing(&self) -> bool {
        self.rhythm.is_none()
            && self.at.is_none()
            && self.until_at.is_none()
            && self.task.is_none()
            && self.title.is_none()
    }
}

/// A timer's title from its task: its first words.
pub fn title_of(task: &str) -> String {
    let line = task.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= 60 {
        return line.to_string();
    }
    let mut title: String = line.chars().take(59).collect();
    title.push('…');
    title
}

/// How a run went, as the turn's end tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    Done(String),
    Failed(String),
}

/// A line to the person about a timer: turned off by its failures, its budget spent.
pub type TimerNote = Arc<dyn Fn(&Timer, &str) + Send + Sync>;
/// The step a watch's day reached in its budget («Слежка», router/budgets.rs): `cheaper` — its runs go on a cheaper
/// model, `ask` or `stop` — it pauses till tomorrow. None: below the first step, or no budget known.
pub type WatchSpend = Arc<dyn Fn(&Timer) -> Option<Act> + Send + Sync>;
/// A timer was set, switched on or off, changed or removed: the screens showing it read it again (a project's rhythm
/// on the board, the hand check of 11.12: «Каждый день в 08:00» came only after a reload).
pub type TimerChanged = Arc<dyn Fn(&Timer) + Send + Sync>;

/// Asks the clock for its next tick now.
pub type Nudge = Arc<dyn Fn() + Send + Sync>;

/// A source that keeps its rows by its own rules (rows.rs): the clock's tick runs it, «Расписание» switches and
/// removes its rows through it.
pub trait Rider: Send + Sync {
    /// Its rows' source: `rows::APPS`, `rows::LATER`.
    fn source(&self) -> &'static str;
    /// One tick of its own: what is due runs. It keeps a second tick from running beside the first itself.
    fn ride(&self) -> BoxFuture<'_, ()>;
    /// The clock runs it now: its own loop, if it has one, stays off; `nudge` asks the clock for a tick at once.
    fn on_the_clock(&self, _nudge: Nudge) {}
    /// «Выключить», «Включить» in «Расписание»: Err — why not, in words.
    fn switch(&self, timer: &Timer, on: bool) -> Result<(), String>;
    /// «Удалить»: whether it was there; Err — why not, in words.
    fn remove(&self, timer: &Timer) -> Result<bool, String>;
}

pub struct Clock {
    db: Arc<Db>,
    inbox: Arc<Inbox>,
    zone: Arc<dyn Fn() -> Tz + Send + Sync>,
    note: RwLock<Option<TimerNote>>,
    spend: RwLock<Option<WatchSpend>>,
    changed: RwLock<Option<TimerChanged>>,
    /// Only the centre ticks: a helper that only helps a station does not, or timers would run twice.
    leads: Arc<dyn Fn() -> bool + Send + Sync>,
    ticking: AtomicBool,
    /// The zone the rhythms' next times were counted in, as the last tick saw it.
    counted: Mutex<Option<Tz>>,
    cancel: CancellationToken,
    /// The sources with rules of their own, ticked with the clock.
    riders: RwLock<Vec<Weak<dyn Rider>>>,
    /// A tick before its time: an app came into force, its first data rhythm should not wait.
    nudged: Arc<tokio::sync::Notify>,
}

const COLUMNS: &str = "id, owner, key, kind, rhythm, task, title, executor, data, until_at, next_at, last_at, last, \
                       per_day, day_runs, failures, enabled, root, budget_micro, created_at, updated_at";

impl Clock {
    pub fn new(
        db: Arc<Db>,
        inbox: Arc<Inbox>,
        zone: Arc<dyn Fn() -> Tz + Send + Sync>,
        leads: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<Clock> {
        Arc::new(Clock {
            db,
            inbox,
            zone,
            note: RwLock::new(None),
            spend: RwLock::new(None),
            changed: RwLock::new(None),
            leads,
            ticking: AtomicBool::new(false),
            counted: Mutex::new(None),
            cancel: CancellationToken::new(),
            riders: RwLock::new(Vec::new()),
            nudged: Arc::new(tokio::sync::Notify::new()),
        })
    }

    /// A source with rules of its own rides the clock's tick from now on.
    pub fn ride(&self, rider: &Arc<dyn Rider>) {
        let nudged = self.nudged.clone();
        rider.on_the_clock(Arc::new(move || nudged.notify_one()));
        self.riders.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Arc::downgrade(rider));
    }

    fn riders(&self) -> Vec<Arc<dyn Rider>> {
        self.riders.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().filter_map(Weak::upgrade).collect()
    }

    fn rider_of(&self, timer: &Timer) -> Option<Arc<dyn Rider>> {
        let source = timer.executor.as_deref()?;
        self.riders().into_iter().find(|rider| rider.source() == source)
    }

    /// The next tick now, not in up to 15 s.
    pub fn nudge(&self) {
        self.nudged.notify_one();
    }

    pub fn set_note(&self, note: TimerNote) {
        *self.note.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(note);
    }

    pub fn set_spend(&self, spend: WatchSpend) {
        *self.spend.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(spend);
    }

    /// Who hears of every timer set, switched, changed or removed: one place, whichever way it came (a tool, a route,
    /// a rider's rules).
    pub fn set_changed(&self, changed: TimerChanged) {
        *self.changed.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(changed);
    }

    fn told(&self, timer: &Timer) {
        let changed = self.changed.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if let Some(changed) = changed {
            changed(timer);
        }
    }

    pub fn zone(&self) -> Tz {
        (self.zone)()
    }

    /// The step a watch's day reached in its budget, as the spend hook says: none without one.
    pub fn step_of(&self, timer: &Timer) -> Option<Act> {
        let spend = self.spend.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        spend.and_then(|spend| spend(timer))
    }

    pub fn inbox(&self) -> &Arc<Inbox> {
        &self.inbox
    }

    /// Sets a timer: its next time counted now. A rhythm that never comes again is refused.
    pub fn set(&self, timer: NewTimer) -> Result<Timer, String> {
        self.set_at(timer, now_ms())
    }

    pub fn set_at(&self, timer: NewTimer, now: u64) -> Result<Timer, String> {
        let zone = self.zone();
        let next_at = match (&timer.rhythm, timer.at) {
            (Some(rhythm), _) => next_after(rhythm, now as i64, zone, &|_| None).map(|at| at.max(0) as u64),
            (None, Some(at)) => Some(at),
            (None, None) => None,
        };
        let Some(next_at) = next_at else {
            return Err(crate::tr!(always_on::this_time_will));
        };
        if timer.until_at.is_some_and(|until| until <= now) {
            return Err(crate::tr!(always_on::end_date_has));
        }
        let id = format!("tm-{}", random_hex(6));
        let rhythm = timer.rhythm.as_ref().and_then(|rhythm| serde_json::to_string(rhythm).ok());
        let data = (!timer.data.is_null()).then(|| timer.data.to_string());
        self.db
            .with(|c| {
                c.execute(
                    "INSERT INTO agent_timers (id, owner, key, kind, rhythm, task, title, executor, data, until_at,
                         next_at, per_day, failures, enabled, root, budget_micro, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, 1, ?13, ?14, ?15, ?15)",
                    params![
                        id,
                        timer.owner,
                        timer.key,
                        timer.kind.as_str(),
                        rhythm,
                        timer.task,
                        timer.title,
                        timer.executor,
                        data,
                        timer.until_at.map(|at| at as i64),
                        next_at as i64,
                        timer.per_day as i64,
                        timer.root,
                        timer.budget_micro.map(|micro| micro as i64),
                        now as i64,
                    ],
                )
            })
            .map_err(|error| error.to_string())?;
        tracing::info!(target: "clock", "{} set a {} timer {id} for {}", timer.owner, timer.kind.as_str(), timer.key);
        let set = self.get(&id).ok_or_else(|| "the timer just set is not there".to_string())?;
        self.told(&set);
        Ok(set)
    }

    /// Changes a timer in its place (the hand check of 23.12: «по средам и субботам в девять» set a second regular task
    /// beside the first one): its id, its conversation and its runs stay, its next time is counted from now when the
    /// time changes. One that is off stays off.
    pub fn change(&self, id: &str, change: Change, now: u64) -> Result<Timer, String> {
        let was = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        let moves = change.rhythm.is_some() || change.at.is_some();
        let changed = Timer {
            rhythm: change.rhythm.or(was.rhythm),
            task: change.task.unwrap_or(was.task),
            title: change.title.unwrap_or(was.title),
            until_at: change.until_at.or(was.until_at),
            ..was
        };
        let next_at = match (moves, change.at) {
            (false, _) => changed.next_at,
            (true, Some(at)) => Some(at),
            (true, None) => self.next_of(&changed, now),
        };
        if next_at.is_none() {
            return Err(crate::tr!(always_on::this_time_will));
        }
        if changed.until_at.is_some_and(|until| until <= now) {
            return Err(crate::tr!(always_on::end_date_has));
        }
        let rhythm = changed.rhythm.as_ref().and_then(|rhythm| serde_json::to_string(rhythm).ok());
        self.db
            .with(|c| {
                c.execute(
                    "UPDATE agent_timers SET rhythm = ?2, task = ?3, title = ?4, until_at = ?5, next_at = ?6,
                         failures = 0, updated_at = ?7 WHERE id = ?1",
                    params![
                        id,
                        rhythm,
                        changed.task,
                        changed.title,
                        changed.until_at.map(|at| at as i64),
                        next_at.map(|at| at as i64),
                        now as i64,
                    ],
                )
            })
            .map_err(|error| error.to_string())?;
        tracing::info!(target: "clock", "timer {id} of {} changed", changed.owner);
        let changed = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        self.told(&changed);
        Ok(changed)
    }

    /// A timer.
    pub fn get(&self, id: &str) -> Option<Timer> {
        self.db
            .with(|c| c.query_row(&format!("SELECT {COLUMNS} FROM agent_timers WHERE id = ?1"), params![id], Timer::of))
            .optional()
            .ok()
            .flatten()
    }

    /// Every timer, the soonest first; the switched-off ones last.
    pub fn all(&self) -> Vec<Timer> {
        self.select("1 = 1", &[])
    }

    /// The timers of an owner.
    pub fn of_owner(&self, owner: &str) -> Vec<Timer> {
        self.select("owner = ?1", &[owner])
    }

    fn select(&self, filter: &str, values: &[&str]) -> Vec<Timer> {
        select(&self.db, filter, values)
    }

    /// Turns a timer on or off. Turned on again, its next time is counted from now and its failures are forgotten.
    pub fn switch(&self, id: &str, on: bool) -> Result<Timer, String> {
        let timer = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        let now = now_ms();
        let next = if on { self.next_of(&timer, now) } else { timer.next_at };
        self.db
            .with(|c| {
                c.execute(
                    "UPDATE agent_timers SET enabled = ?2, next_at = ?3, failures = CASE WHEN ?2 = 1 THEN 0 ELSE failures END,
                         updated_at = ?4 WHERE id = ?1",
                    params![id, on as i64, next.map(|at| at as i64), now as i64],
                )
            })
            .map_err(|error| error.to_string())?;
        let switched = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        self.told(&switched);
        Ok(switched)
    }

    /// «Выключить», «Включить» in «Расписание»: a row of a source with rules of its own goes through it.
    pub fn switch_any(&self, id: &str, on: bool) -> Result<Timer, String> {
        let timer = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        if !self.is_own_rules(&timer) {
            return self.switch(id, on);
        }
        let rider = self.rider_of(&timer).ok_or_else(|| crate::tr!(always_on::this_schedule_cannot))?;
        rider.switch(&timer, on)?;
        self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))
    }

    /// «Удалить» in «Расписание»: a row of a source with rules of its own goes through it.
    pub fn remove_any(&self, id: &str) -> Result<bool, String> {
        let Some(timer) = self.get(id) else { return Ok(false) };
        if !self.is_own_rules(&timer) {
            return Ok(self.remove(id));
        }
        let rider = self.rider_of(&timer).ok_or_else(|| crate::tr!(always_on::this_schedule_cannot))?;
        rider.remove(&timer)
    }

    /// Whether a row is run by its source's own rules (rows.rs).
    pub fn is_own_rules(&self, timer: &Timer) -> bool {
        timer.executor.as_deref().is_some_and(|source| rows::OWN_RULES.contains(&source))
    }

    /// Removes a timer.
    pub fn remove(&self, id: &str) -> bool {
        let timer = self.get(id);
        let removed =
            self.db.with(|c| c.execute("DELETE FROM agent_timers WHERE id = ?1", params![id])).unwrap_or(0) > 0;
        if let Some(timer) = timer.filter(|_| removed) {
            self.told(&timer);
        }
        removed
    }

    /// Changes a timer's data and task: an app's job kept in its row.
    pub fn update_data(&self, id: &str, data: &Value) {
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_timers SET data = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, data.to_string(), now_ms() as i64],
            )
        });
        if let Some(timer) = self.get(id) {
            self.told(&timer);
        }
    }

    /// The loop: a tick now, then every 15 s or when nudged, until the gateway closes. The riders tick with it, each
    /// on its own task: a slow app does not hold the others.
    pub fn start(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let (cancel, nudged) = (self.cancel.clone(), self.nudged.clone());
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(TICK);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = ticks.tick() => {}
                    _ = nudged.notified() => {}
                }
                let Some(clock) = me.upgrade() else { break };
                // A move of the hub holds the home: the agents' timers wait for whoever is the hub after it. The riders
                // decide for themselves: the apps' schedules wait too, a delayed command to a station runs at its time
                // (the station stays with this device).
                if !clock.db.held() {
                    clock.tick(now_ms());
                }
                for rider in clock.riders() {
                    tokio::spawn(async move { rider.ride().await });
                }
            }
        });
    }

    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// One tick: every due timer writes its event and moves on. Returns the events written.
    pub fn tick(&self, now: u64) -> usize {
        if !(self.leads)() || self.ticking.swap(true, Ordering::SeqCst) {
            return 0;
        }
        self.zone_moved(now);
        // The rows of a source with rules of its own are its to run (`Rider`).
        let own = rows::OWN_RULES.iter().map(|source| format!("'{source}'")).collect::<Vec<_>>().join(", ");
        let due = self.select(
            &format!("enabled = 1 AND next_at IS NOT NULL AND next_at <= ?1 AND (executor IS NULL OR executor NOT IN ({own}))"),
            &[&now.to_string()],
        );
        let mut written = 0;
        // A paused project's timers are held (docs/plans/projects-board.md, §6).
        let paused = crate::talk::threads::paused_projects(&self.db);
        for timer in due {
            if timer.thread().is_some_and(|thread| paused.contains(&thread)) {
                self.held(&timer, now);
                continue;
            }
            if self.come(&timer, now) {
                written += 1;
            }
        }
        self.ticking.store(false, Ordering::SeqCst);
        written
    }

    /// The home's zone is another one since the last tick (a person chose it, the computer travelled): the rhythms'
    /// next times are counted again, «08:00» is 08:00 there. What is due already runs, a once keeps its moment.
    fn zone_moved(&self, now: u64) {
        let zone = self.zone();
        let before = self.counted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).replace(zone);
        if before.is_none_or(|before| before == zone) {
            return;
        }
        let own = rows::OWN_RULES.iter().map(|source| format!("'{source}'")).collect::<Vec<_>>().join(", ");
        let waiting = self.select(
            &format!(
                "enabled = 1 AND rhythm IS NOT NULL AND next_at > ?1 AND (executor IS NULL OR executor NOT IN ({own}))"
            ),
            &[&now.to_string()],
        );
        for timer in waiting {
            if let Some(next) = self.next_of(&timer, now) {
                self.moved(&timer, Some(next), timer.enabled, None, None);
            }
        }
    }

    /// «Запустить сейчас» (hand check 21): a watch, a regular task or a once runs at once as at its time, through the
    /// inbox, the outbox and the judge; a rhythm's next run counts from now, a once is used up. An app's rhythm runs by
    /// its app, a delayed command by its device. Why not, in words.
    pub fn run_now(&self, id: &str, now: u64) -> Result<(), String> {
        let timer = self.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        if timer.owner.starts_with(rows::APP_PREFIX)
            || timer.owner.starts_with(rows::DEVICE_PREFIX)
            || self.is_own_rules(&timer)
        {
            return Err(crate::tr!(always_on::this_schedule_is));
        }
        if !timer.enabled {
            return Err(crate::tr!(always_on::turn_it_on));
        }
        let at_once = Timer { next_at: Some(now), ..timer };
        if self.come(&at_once, now) {
            Ok(())
        } else {
            let last = self.get(id).and_then(|timer| timer.last).unwrap_or_default();
            Err(if last.is_empty() { crate::tr!(always_on::it_did_not) } else { last })
        }
    }

    /// A due timer of a paused project: a rhythm moves to its next time, with «Пропущено: проект на паузе.»; a once
    /// waits, its time kept at now, so «Продолжить» runs it at once and never as given up.
    fn held(&self, timer: &Timer, now: u64) {
        match self.next_of(timer, now) {
            Some(next) => self.moved(timer, Some(next), true, Some(crate::tr!(always_on::missed_project_is)), None),
            None => self.moved(timer, Some(now), true, Some(crate::tr!(always_on::waiting_project_is)), None),
        }
    }

    /// A due timer: its event, its next time.
    fn come(&self, timer: &Timer, now: u64) -> bool {
        let Some(due) = timer.next_at else { return false };
        let zone = self.zone();
        let day = crate::talk::chat::day_of(now, zone);
        let next = self.next_of(timer, now);
        // Its end came: it goes off and stays in the list.
        if timer.until_at.is_some_and(|until| until <= now) {
            self.moved(timer, None, false, Some(crate::tr!(always_on::watch_s_time)), None);
            return false;
        }
        let late = now.saturating_sub(due);
        if late > GIVE_UP_MS {
            tracing::info!(target: "clock", "the timer {} was due {} min ago: given up", timer.id, late / 60_000);
            let last = crate::tr!(always_on::missed_computer_was);
            self.moved(timer, next, next.is_some(), Some(last), None);
            return false;
        }
        if timer.runs_on(&day) >= timer.per_day {
            self.moved(timer, next, true, None, None);
            return false;
        }
        // A watch whose day's budget is spent pauses till tomorrow.
        if timer.kind == TimerKind::Watch && matches!(self.step_of(timer), Some(Act::Ask | Act::Stop)) {
            let tomorrow = day_start(now, zone) + DAY_MS;
            let next = timer
                .rhythm
                .as_ref()
                .and_then(|rhythm| next_after(rhythm, tomorrow as i64 - 1, zone, &|_| None))
                .map(|at| at.max(0) as u64);
            let first = timer.last.as_deref() != Some(&budget_line());
            self.moved(timer, next, true, Some(budget_line()), None);
            if first {
                self.tell(timer, &budget_line());
            }
            return false;
        }
        let event = NewEvent {
            key: timer.key.clone(),
            source: crate::inbox::sources::timer(&timer.id),
            kind: EventKind::Timer,
            executor: timer.executor.clone(),
            body: json!({
                "text": timer.task,
                "timer": timer.id,
                "title": timer.title,
                "kind": timer.kind.as_str(),
                "last": timer.last,
                "data": timer.data,
                "due": due,
                "late": late,
            }),
            root: timer.root.clone(),
            hops: 0,
            idem: Some(format!("{}:{due}", timer.id)),
            delivery: if crate::inbox::keys::app_of(&timer.key).is_some() {
                Delivery::AtMostOnce
            } else {
                Delivery::AtLeastOnce
            },
            not_before: 0,
        };
        let put = self.inbox.put_at(event, now);
        let runs = Some((day, timer.runs_on(&crate::talk::chat::day_of(now, zone)) + 1));
        self.moved(timer, next, next.is_some() || timer.kind != TimerKind::Once, None, runs);
        matches!(put, Put::Written(_))
    }

    /// Its next time after `now`: a rhythm counts from now, so missed runs are not caught up; a once has none.
    fn next_of(&self, timer: &Timer, now: u64) -> Option<u64> {
        let rhythm = timer.rhythm.as_ref()?;
        next_after(rhythm, now as i64, self.zone(), &|_| None).map(|at| at.max(0) as u64)
    }

    fn moved(
        &self,
        timer: &Timer,
        next: Option<u64>,
        enabled: bool,
        last: Option<String>,
        runs: Option<(String, u32)>,
    ) {
        let now = now_ms() as i64;
        let runs = runs.map(|(day, runs)| format!("{day}:{runs}"));
        let said = last.is_some() && last != timer.last;
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_timers SET next_at = ?2, enabled = ?3, last = COALESCE(?4, last),
                     last_at = CASE WHEN ?4 IS NULL THEN last_at ELSE ?6 END,
                     day_runs = COALESCE(?5, day_runs), updated_at = ?6 WHERE id = ?1",
                params![timer.id, next.map(|at| at as i64), enabled as i64, last, runs, now],
            )
        });
        // Its next time moves at every run; the screens show its turning off, and why a run did not come.
        if enabled != timer.enabled || said {
            if let Some(timer) = self.get(&timer.id) {
                self.told(&timer);
            }
        }
    }

    /// A run ended: its summary is the timer's `last`, and the screens read it again. Five failures in a row turn it
    /// off, with a line to the person. A once that ran is removed.
    pub fn ran(&self, id: &str, ran: Ran) {
        let Some(timer) = self.get(id) else { return };
        let now = now_ms();
        match ran {
            Ran::Done(summary) => {
                if timer.kind == TimerKind::Once && timer.next_at.is_none() && timer.owner != "system" {
                    self.remove(id);
                    return;
                }
                let _ = self.db.with(|c| {
                    c.execute(
                        "UPDATE agent_timers SET last = ?2, last_at = ?3, failures = 0, updated_at = ?3 WHERE id = ?1",
                        params![id, crate::inbox::cut(&summary, 300), now as i64],
                    )
                });
            }
            Ran::Failed(error) => {
                let failures = timer.failures + 1;
                let off = failures >= FAILURES;
                let last = crate::tr!(always_on::did_not_work, error = crate::inbox::cut(&error, 200));
                let _ = self.db.with(|c| {
                    c.execute(
                        "UPDATE agent_timers SET last = ?2, last_at = ?3, failures = ?4,
                             enabled = CASE WHEN ?5 THEN 0 ELSE enabled END, updated_at = ?3 WHERE id = ?1",
                        params![id, last, now as i64, failures as i64, off],
                    )
                });
                if off {
                    let line = crate::tr!(always_on::title_failed_five, title = timer.title);
                    self.tell(&timer, &line);
                }
            }
        }
        self.told(&timer);
    }

    /// The worker's turn ended: the runs of its timers are noted. A turn done whose check could not be done
    /// (`CHECK_FAILED`) is a failure of its timer, though the turn itself ended well.
    pub fn settled(&self, turn: &Turn, ended: &Ended) {
        for event in &turn.events {
            let Some(id) = event.source.strip_prefix("timer-") else { continue };
            match ended {
                Ended::Done(result) if result.starts_with(CHECK_FAILED) => {
                    self.ran(id, Ran::Failed(result[CHECK_FAILED.len()..].to_string()))
                }
                Ended::Done(result) => self.ran(id, Ran::Done(result.clone())),
                Ended::Fail(error) => self.ran(id, Ran::Failed(error.clone())),
                Ended::Retry(error) if event.tries + 1 >= crate::inbox::TRIES => {
                    self.ran(id, Ran::Failed(error.clone()))
                }
                _ => {}
            }
        }
    }

    fn tell(&self, timer: &Timer, line: &str) {
        let note = self.note.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        match note {
            Some(note) => note(timer, line),
            None => tracing::info!(target: "clock", "{}: {line}", timer.id),
        }
    }

    /// The timers a move carries (`carried_out`).
    pub fn export(&self) -> Vec<Value> {
        self.db.with(carried_out).unwrap_or_default()
    }

    /// Takes the timers a move carried (`carried_in`): they replace this gateway's, but the apps'.
    pub fn import(&self, timers: &[Value]) -> usize {
        self.db.transaction(|tx| carried_in(tx, timers)).unwrap_or(0)
    }

    /// The timers to show: «Расписание» as one list.
    pub fn views(&self) -> Vec<TimerView> {
        let zone = self.zone();
        self.all().into_iter().map(|timer| TimerView::of(timer, zone)).collect()
    }
}

/// The timers a move carries (placement/transfer.rs, `Bundle.timers`): every row but the apps' — an app's rhythms and
/// the tasks its code set go with its plugin's state (`PluginState.jobs`), for the packages both sides have. The
/// delayed commands go along: a station's commands run where its gateway is.
pub fn carried_out(c: &rusqlite::Connection) -> rusqlite::Result<Vec<Value>> {
    let mut statement = c.prepare(&format!(
        "SELECT {COLUMNS} FROM agent_timers WHERE owner NOT LIKE '{}%'
         ORDER BY enabled DESC, next_at IS NULL, next_at, created_at",
        rows::APP_PREFIX
    ))?;
    let timers = statement.query_map([], Timer::of)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(timers.iter().filter_map(|timer| serde_json::to_value(Kept::of(timer)).ok()).collect())
}

/// Takes the timers a move carried: they replace every timer here but the apps' — the gateway moved with them, as its
/// conversations did. A timer that does not read is left out.
pub fn carried_in(c: &rusqlite::Connection, timers: &[Value]) -> rusqlite::Result<usize> {
    let now = now_ms();
    c.execute(&format!("DELETE FROM agent_timers WHERE owner NOT LIKE '{}%'", rows::APP_PREFIX), [])?;
    let mut taken = 0;
    for value in timers {
        let Ok(kept) = serde_json::from_value::<Kept>(value.clone()) else { continue };
        if kept.owner.starts_with(rows::APP_PREFIX) {
            continue;
        }
        let rhythm = kept.rhythm.as_ref().and_then(|rhythm| serde_json::to_string(rhythm).ok());
        c.execute(
            "INSERT OR REPLACE INTO agent_timers (id, owner, key, kind, rhythm, task, title, executor, data, until_at,
                 next_at, last_at, last, per_day, failures, enabled, root, budget_micro, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, ?15, ?16, ?17, ?18, ?19)",
            params![
                kept.id,
                kept.owner,
                kept.key,
                kept.kind.as_str(),
                rhythm,
                kept.task,
                kept.title,
                kept.executor,
                (!kept.data.is_null()).then(|| kept.data.to_string()),
                kept.until_at.map(|at| at as i64),
                kept.next_at.map(|at| at as i64),
                kept.last_at.map(|at| at as i64),
                kept.last,
                kept.per_day as i64,
                kept.enabled as i64,
                kept.root,
                kept.budget_micro.map(|micro| micro as i64),
                kept.created_at as i64,
                now as i64,
            ],
        )?;
        taken += 1;
    }
    Ok(taken)
}

/// The local midnight of `now`'s day on the home's clock, in ms.
pub fn day_start(now: u64, zone: Tz) -> u64 {
    use chrono::{TimeZone, Utc};
    let Some(local) = Utc.timestamp_millis_opt(now as i64).single().map(|at| at.with_timezone(&zone)) else {
        return now;
    };
    local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| zone.from_local_datetime(&midnight).earliest())
        .map(|start| start.timestamp_millis().max(0) as u64)
        .unwrap_or(now)
}

/// The line a watch gets when its day's budget is spent.
fn budget_line() -> String {
    crate::tr!(always_on::watch_s_budget)
}

/// A timer as a move carries it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub id: String,
    pub owner: String,
    pub key: String,
    pub kind: TimerKind,
    #[serde(default)]
    pub rhythm: Option<When>,
    pub task: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub executor: Option<String>,
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub until_at: Option<u64>,
    #[serde(default)]
    pub next_at: Option<u64>,
    #[serde(default)]
    pub last_at: Option<u64>,
    #[serde(default)]
    pub last: Option<String>,
    #[serde(default = "per_day")]
    pub per_day: u32,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub root: String,
    #[serde(default)]
    pub budget_micro: Option<u64>,
    #[serde(default)]
    pub created_at: u64,
}

fn per_day() -> u32 {
    PER_DAY
}

fn yes() -> bool {
    true
}

impl Kept {
    fn of(timer: &Timer) -> Kept {
        Kept {
            id: timer.id.clone(),
            owner: timer.owner.clone(),
            key: timer.key.clone(),
            kind: timer.kind,
            rhythm: timer.rhythm.clone(),
            task: timer.task.clone(),
            title: timer.title.clone(),
            executor: timer.executor.clone(),
            data: timer.data.clone(),
            until_at: timer.until_at,
            next_at: timer.next_at,
            last_at: timer.last_at,
            last: timer.last.clone(),
            per_day: timer.per_day,
            enabled: timer.enabled,
            root: timer.root.clone(),
            budget_micro: timer.budget_micro,
            created_at: timer.created_at,
        }
    }
}

/// A line of «Расписание»: who set it, when it runs next, what it did last.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    pub id: String,
    pub title: String,
    pub task: String,
    pub kind: TimerKind,
    /// Who set it: `agent`, `thinking`, `app`, `person`, `device` (a station's delayed command), `system`.
    pub by: String,
    pub owner: String,
    pub key: String,
    /// The rhythm in words: «по будням в 07:30», «каждые 15 мин с 08:00 до 22:00», «один раз».
    pub rhythm: String,
    pub next_at: Option<u64>,
    pub next: Option<String>,
    pub last: Option<String>,
    pub last_at: Option<u64>,
    /// The last run for a person's screen; none: it has not run yet. `last` is its line as the log keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ran: Option<LastRun>,
    pub until_at: Option<u64>,
    pub enabled: bool,
    pub failures: u32,
    /// The chat it says into, when it names one (a project's «Правила», docs/plans/widgets-apps.md, stage 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// Whether the caller may switch or remove it: only in a project's list (`?thread=`), where everyone who sees the
    /// project sees its timers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub may_change: Option<bool>,
}

impl TimerView {
    fn of(timer: Timer, zone: Tz) -> TimerView {
        let by = timer.owner.split('-').next().unwrap_or_default().to_string();
        TimerView {
            id: timer.id.clone(),
            title: timer.title.clone(),
            task: timer.task.clone(),
            kind: timer.kind,
            by,
            owner: timer.owner.clone(),
            key: timer.key.clone(),
            rhythm: rhythm_words(timer.rhythm.as_ref()),
            next_at: timer.next_at,
            next: timer.next_at.and_then(|at| local_time(at, zone)),
            last: timer.last.clone(),
            last_at: timer.last_at,
            ran: LastRun::of(&timer),
            until_at: timer.until_at,
            enabled: timer.enabled,
            failures: timer.failures,
            thread: timer.thread(),
            may_change: None,
        }
    }
}

/// A moment on the home's clock: `2026-12-04 07:30`.
pub fn local_time(at: u64, zone: Tz) -> Option<String> {
    use chrono::TimeZone;
    zone.timestamp_millis_opt(at as i64).single().map(|time| time.format("%Y-%m-%d %H:%M").to_string())
}

/// Every timer of the home, read where the clock is not at hand (the board, docs/plans/projects-board.md, §9): the
/// soonest first, the switched-off ones last.
pub fn all_of(db: &Db) -> Vec<Timer> {
    select(db, "1 = 1", &[])
}

fn select(db: &Db, filter: &str, values: &[&str]) -> Vec<Timer> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {COLUMNS} FROM agent_timers WHERE {filter}
             ORDER BY enabled DESC, next_at IS NULL, next_at, created_at"
        ))?;
        let rows = statement.query_map(rusqlite::params_from_iter(values.iter()), Timer::of)?.collect();
        rows
    })
    .unwrap_or_default()
}

/// A rhythm as a title says it, from a capital letter: «Каждый день в 8:00» under a project's title (§9).
pub fn rhythm_title(rhythm: Option<&When>) -> String {
    let words = rhythm_words(rhythm);
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

/// A rhythm in words.
pub fn rhythm_words(rhythm: Option<&When>) -> String {
    match rhythm {
        None | Some(When::Once { .. }) => crate::tr!(always_on::once),
        Some(When::At { at, days }) => {
            let days = match days {
                rhythm::Days::Daily => crate::tr!(always_on::every_day),
                rhythm::Days::Weekdays => crate::tr!(always_on::on_weekdays),
                rhythm::Days::Weekends => crate::tr!(always_on::on_weekends),
                rhythm::Days::On(days) => {
                    let names = [
                        crate::tr!(always_on::mon),
                        crate::tr!(always_on::tue),
                        crate::tr!(always_on::wed),
                        crate::tr!(always_on::thu),
                        crate::tr!(always_on::fri),
                        crate::tr!(always_on::sat),
                        crate::tr!(always_on::sun),
                    ];
                    days.iter().filter_map(|day| names.get(*day as usize).cloned()).collect::<Vec<_>>().join(", ")
                }
            };
            crate::tr!(always_on::days_at_at, days = days, at = at)
        }
        Some(When::Every { minutes, from, to }) => {
            let every = if minutes % 1440 == 0 {
                crate::tr!(always_on::once_day)
            } else if minutes % 60 == 0 {
                crate::tr!(always_on::every_hours_h, hours = minutes / 60)
            } else {
                crate::tr!(always_on::every_minutes_min, minutes = minutes)
            };
            crate::tr!(always_on::every_from_from, every = every, from = from, to = to)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::RowState;

    fn clock() -> (Arc<Clock>, Arc<Inbox>) {
        let db = Arc::new(Db::memory());
        let inbox = Inbox::new(db.clone(), false);
        let clock = Clock::new(db, inbox.clone(), Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true));
        (clock, inbox)
    }

    fn at(text: &str) -> u64 {
        chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis() as u64
    }

    /// The hand check of 11.12: a project's «Каждый день в 08:00» showed only after a reload. Every timer set, switched
    /// or removed is heard, with its conversation.
    #[test]
    fn every_change_of_a_timer_is_heard_with_its_conversation() {
        let db = Arc::new(Db::memory());
        let inbox = Inbox::new(db.clone(), false);
        let clock = Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true));
        let heard = Arc::new(std::sync::Mutex::new(Vec::<(String, Option<String>)>::new()));
        let into = heard.clone();
        clock.set_changed(Arc::new(move |timer: &Timer| into.lock().unwrap().push((timer.id.clone(), timer.thread()))));
        let mut new = NewTimer::once("u-1", "thread-t1", now_ms() + 60_000, "Спроси, как прошла встреча");
        new.data = serde_json::json!({ "thread": "t1" });
        let timer = clock.set(new).unwrap();
        clock.switch(&timer.id, false).unwrap();
        assert!(clock.remove(&timer.id));
        assert!(!clock.remove(&timer.id), "nothing left to remove, nothing heard");
        let heard = heard.lock().unwrap().clone();
        assert_eq!(heard, vec![(timer.id.clone(), Some("t1".to_string())); 3], "set, switched off, removed");
    }

    #[test]
    fn a_follow_up_writes_one_event_at_its_time_and_goes_once_it_ran() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T10:00:00+03:00");
        let timer = clock
            .set_at(NewTimer::once("thinking", "thread-t1", now + 30 * 60_000, "Спроси, как прошла встреча"), now)
            .unwrap();
        assert_eq!(clock.tick(now + 60_000), 0, "not yet");
        assert_eq!(clock.tick(now + 30 * 60_000 + 5_000), 1);
        assert_eq!(clock.tick(now + 30 * 60_000 + 20_000), 0, "once");
        let events = inbox.list(Some("thread-t1"), 10);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].text(), "Спроси, как прошла встреча");
        assert_eq!(events[0].source, format!("timer-{}", timer.id));
        clock.ran(&timer.id, Ran::Done("спросил".into()));
        assert!(clock.get(&timer.id).is_none(), "a once that ran is gone");
    }

    /// «Каждый день в 08:00» is 08:00 where the home is: a zone chosen in the settings moves it at the next tick.
    #[test]
    fn another_zone_of_the_home_moves_the_rhythms_and_leaves_a_once_at_its_moment() {
        let db = Arc::new(Db::memory());
        let home = Arc::new(std::sync::Mutex::new("Europe/Moscow".parse::<Tz>().unwrap()));
        let read = home.clone();
        let clock =
            Clock::new(db.clone(), Inbox::new(db, false), Arc::new(move || *read.lock().unwrap()), Arc::new(|| true));
        let now = at("2026-12-04T10:00:00+03:00");
        let daily = When::At { at: "08:00".into(), days: crate::clock::rhythm::Days::Daily };
        let news =
            clock.set_at(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, daily, "Новости"), now).unwrap();
        let once = clock.set_at(NewTimer::once("thinking", "thread-t1", now + 60 * 60_000, "Позвонить"), now).unwrap();
        assert_eq!(news.next_at, Some(at("2026-12-05T08:00:00+03:00")));
        clock.tick(now);
        assert_eq!(clock.get(&news.id).unwrap().next_at, news.next_at, "the same zone moves nothing");
        *home.lock().unwrap() = "Europe/Lisbon".parse().unwrap();
        clock.tick(now + 15_000);
        assert_eq!(clock.get(&news.id).unwrap().next_at, Some(at("2026-12-04T08:00:00+00:00")));
        assert_eq!(clock.get(&once.id).unwrap().next_at, once.next_at);
    }

    #[test]
    fn a_watch_runs_on_its_rhythm_and_only_the_latest_late_run_goes() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T10:00:00+03:00");
        let every = When::Every { minutes: 60, from: "08:00".into(), to: "22:00".into() };
        let watch = clock
            .set_at(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, every, "Проверь цену билета"), now)
            .unwrap();
        assert_eq!(watch.next_at, Some(at("2026-12-04T11:00:00+03:00")));
        // The Mac slept from 11 till 14:10: one run, not three.
        assert_eq!(clock.tick(at("2026-12-04T14:10:00+03:00")), 1);
        assert_eq!(clock.get(&watch.id).unwrap().next_at, Some(at("2026-12-04T15:00:00+03:00")));
        assert_eq!(inbox.list(None, 10).len(), 1);
    }

    /// A paused project's timers are held (docs/plans/projects-board.md, §6): a watch moves to its next time with no
    /// event, a once waits with its time at now; after «Продолжить» the once runs at the next tick.
    #[test]
    fn a_paused_project_holds_its_timers() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T10:20:00+03:00");
        clock
            .db
            .with(|c| {
                c.execute(
                    "INSERT INTO talk_threads (id, kind, owner, title, created_at, updated_at, paused_at)
                     VALUES ('t1', 'project', 'p1', 'Отпуск', 0, 0, 1)",
                    [],
                )
            })
            .unwrap();
        let every = When::Every { minutes: 60, from: "08:00".into(), to: "22:00".into() };
        let watch = clock
            .set_at(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, every, "Цена билета"), now)
            .unwrap();
        let once = clock.set_at(NewTimer::once("thinking", "thread-t1", now + 60_000, "Спроси"), now).unwrap();
        let later = at("2026-12-04T13:10:00+03:00");
        assert_eq!(clock.tick(later), 0, "nothing runs while the project is paused");
        assert_eq!(clock.get(&watch.id).unwrap().next_at, Some(at("2026-12-04T14:00:00+03:00")));
        assert_eq!(clock.get(&once.id).unwrap().next_at, Some(later), "the once waits at now");
        assert!(inbox.list(Some("thread-t1"), 10).is_empty());
        clock.db.with(|c| c.execute("UPDATE talk_threads SET paused_at = NULL WHERE id = 't1'", [])).unwrap();
        assert_eq!(clock.tick(later + 30_000), 1, "after «Продолжить» the once runs, not given up");
    }

    /// «Запустить сейчас»: a watch runs at once and its next run counts from now; a once is used up; one that is off
    /// and an app's rhythm do not run from here.
    #[test]
    fn run_now_runs_a_watch_and_a_once_at_once() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T10:20:00+03:00");
        let every = When::Every { minutes: 60, from: "08:00".into(), to: "22:00".into() };
        let watch = clock
            .set_at(NewTimer::every("thinking", "thread-t1", TimerKind::Watch, every, "Цена кружки"), now)
            .unwrap();
        clock.run_now(&watch.id, now).unwrap();
        assert_eq!(inbox.list(Some("thread-t1"), 10).len(), 1);
        assert_eq!(clock.get(&watch.id).unwrap().next_at, Some(at("2026-12-04T11:00:00+03:00")));
        let once = clock.set_at(NewTimer::once("thinking", "thread-t2", now + 3_600_000, "Спроси"), now).unwrap();
        clock.run_now(&once.id, now).unwrap();
        assert_eq!(inbox.list(Some("thread-t2"), 10).len(), 1);
        clock.tick(now + 3_600_000 + 1_000);
        assert_eq!(inbox.list(Some("thread-t2"), 10).len(), 1, "used up");
        clock.switch(&watch.id, false).unwrap();
        assert!(clock.run_now(&watch.id, now).is_err(), "off");
        let app =
            clock.set_at(NewTimer::once(&format!("{}weather", rows::APP_PREFIX), "app-w", now + 60_000, "x"), now);
        assert!(clock.run_now(&app.unwrap().id, now).is_err(), "an app's");
    }

    #[test]
    fn a_run_late_by_over_six_hours_is_given_up() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T10:00:00+03:00");
        let timer = clock.set_at(NewTimer::once("thinking", "thread-t1", now + 60_000, "x"), now).unwrap();
        assert_eq!(clock.tick(now + 7 * 3_600_000), 0);
        assert!(inbox.list(None, 10).is_empty());
        let timer = clock.get(&timer.id).unwrap();
        assert!(!timer.enabled && timer.last.is_some());
    }

    #[test]
    fn five_failures_in_a_row_turn_a_timer_off_with_a_line() {
        let (clock, _) = clock();
        let told = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = told.clone();
        clock.set_note(Arc::new(move |_: &Timer, line: &str| heard.lock().unwrap().push(line.to_string())));
        let every = When::Every { minutes: 15, from: "00:00".into(), to: "24:00".into() };
        let timer = clock.set(NewTimer::every("agent-k1", "thread-t1", TimerKind::Watch, every, "x")).unwrap();
        for _ in 0..FAILURES {
            clock.ran(&timer.id, Ran::Failed("the page did not open".into()));
        }
        assert!(!clock.get(&timer.id).unwrap().enabled);
        assert_eq!(told.lock().unwrap().len(), 1);
        // Turned on again, its failures are forgotten.
        let again = clock.switch(&timer.id, true).unwrap();
        assert!(again.enabled && again.failures == 0 && again.next_at.is_some());
    }

    #[test]
    fn a_watch_pauses_till_tomorrow_when_its_budget_is_spent() {
        let (clock, inbox) = clock();
        clock.set_spend(Arc::new(|_: &Timer| Some(Act::Ask)));
        let now = at("2026-12-04T10:00:00+03:00");
        let every = When::Every { minutes: 60, from: "08:00".into(), to: "22:00".into() };
        let watch = clock.set_at(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, every, "x"), now).unwrap();
        assert_eq!(clock.tick(at("2026-12-04T11:00:05+03:00")), 0);
        assert!(inbox.list(None, 10).is_empty());
        assert_eq!(clock.get(&watch.id).unwrap().next_at, Some(at("2026-12-05T08:00:00+03:00")));
    }

    #[test]
    fn a_day_has_at_most_its_runs() {
        let (clock, inbox) = clock();
        let now = at("2026-12-04T08:00:00+03:00");
        let every = When::Every { minutes: 15, from: "08:00".into(), to: "24:00".into() };
        let mut timer = NewTimer::every("agent-k1", "thread-t1", TimerKind::Watch, every, "x");
        timer.per_day = 2;
        let watch = clock.set_at(timer, now).unwrap();
        for minutes in [15, 30, 45] {
            clock.tick(now + minutes * 60_000 + 1000);
        }
        assert_eq!(inbox.list(None, 10).len(), 2);
        assert!(clock.get(&watch.id).unwrap().enabled);
    }

    #[test]
    fn a_turn_that_ended_notes_the_run_of_its_timer() {
        let (clock, inbox) = clock();
        let now = now_ms();
        let every = When::Every { minutes: 15, from: "00:00".into(), to: "24:00".into() };
        let watch = clock.set_at(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, every, "x"), now).unwrap();
        clock.tick(watch.next_at.unwrap() + 1000);
        let events = inbox.take("thread-t1", now_ms() + 3_600_000);
        let turn = Turn::of("thread-t1", events);
        assert_eq!(clock.views()[0].ran, None, "it has not run yet");
        let heard = Arc::new(std::sync::Mutex::new(0));
        let into = heard.clone();
        clock.set_changed(Arc::new(move |_: &Timer| *into.lock().unwrap() += 1));
        clock.settled(&turn, &Ended::Done(last::told("written", "3200, не дешевле")));
        assert_eq!(clock.get(&watch.id).unwrap().last.as_deref(), Some("written: 3200, не дешевле"));
        assert!(inbox.list(None, 10).iter().all(|event| event.state == RowState::Taken));
        // A person's screen reads it again and tells what came of the run, not the log's words.
        assert_eq!(*heard.lock().unwrap(), 1);
        let ran = clock.views()[0].ran.clone().unwrap();
        assert_eq!((ran.how, ran.words.as_deref()), (last::RunEnd::Told, Some("3200, не дешевле")));
        assert!(ran.at.is_some_and(|at| at >= now));
    }

    /// A move carries the timers but the apps' (they go with their plugins' state) and they replace the other side's.
    #[test]
    fn timers_travel_with_a_move_but_the_apps_do_not() {
        let (clock, _) = clock();
        let every = When::Every { minutes: 60, from: "08:00".into(), to: "22:00".into() };
        clock.set(NewTimer::every("person-p1", "thread-t1", TimerKind::Watch, every.clone(), "x")).unwrap();
        clock
            .set(NewTimer::every("app-p-123456789abc", "app-p-123456789abc", TimerKind::Every, every.clone(), "y"))
            .unwrap();
        let kept = clock.export();
        assert_eq!(kept.len(), 1);
        let (other, _) = self::clock();
        other.set(NewTimer::every("person-p1", "thread-t2", TimerKind::Every, every.clone(), "stale")).unwrap();
        other.set(NewTimer::every("app-p-0000000000aa", "app-p-0000000000aa", TimerKind::Every, every, "own")).unwrap();
        assert_eq!(other.import(&kept), 1);
        let tasks: Vec<String> = other.all().into_iter().map(|timer| timer.task).collect();
        assert_eq!(tasks.len(), 2, "{tasks:?}");
        assert!(tasks.contains(&"x".to_string()) && tasks.contains(&"own".to_string()), "the stale one is gone");
    }

    #[test]
    fn a_rhythm_reads_in_words() {
        assert_eq!(
            rhythm_words(Some(&When::At { at: "07:30".into(), days: rhythm::Days::Weekdays })),
            "по будням в 07:30"
        );
        assert_eq!(
            rhythm_words(Some(&When::Every { minutes: 120, from: "09:00".into(), to: "21:00".into() })),
            "каждые 2 ч с 09:00 до 21:00"
        );
    }
}
