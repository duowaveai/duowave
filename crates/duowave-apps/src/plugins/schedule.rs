//! The plugins' schedules (docs/plans/plugin-schedules.md, stages 1–2): a plugin acts by itself in time. Rhythms come
//! from its manifest («по будням в 7:30», «каждые 2 часа с 9 до 21»); the gateway keeps the times and loads the plugin
//! only for its moment, on a 15 s tick as the built-in reminders. A job either calls the plugin's function, whose
//! answer the gateway carries out (`say` — the station speaks, right `voice.say`), or carries a ready answer the
//! gateway says without loading the plugin at all.
//!
//! The fuses are the gateway's, whatever a plugin does (the plan's «Предохранители»):
//! - at most 12 speeches an hour per plugin, the rest journaled «не сказано: слишком часто»;
//! - after a stop (the Mac slept, the gateway was off) at most 3 late speeches in a row per plugin; repeats never
//!   catch up, a once late by more than 6 hours is dropped;
//! - speech waits while the station rings or someone talks to it, and while it is offline: a once up to 6 hours, a
//!   repeat until its next time;
//! - 5 failures in a row pause a job, with the reason;
//! - PLUGINS_SCHEDULES=off (and the panel's switch) stops them all, the jobs kept;
//! - only the gateway that keeps the station's session runs them: a computer that only helps a station does not, or
//!   they would run twice.
//!
//! The jobs are rows of the clock (docs/plans/always-on.md, stage 5: clock/rows.rs): «Расписание» lists them with the
//! agents' timers and the delayed commands, and the clock's one tick runs them by these rules (`Rider`). The jobs kept
//! in the `state` table before move there once. A plugin's message to the owner goes through the outbox when there is
//! one: quiet hours hold it, «Журнал» shows it, its 20 an hour are the outbox's rule for its source too.
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration as StdDuration, Instant};

use chrono::{NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::controller::PluginHost;
use super::manifest::{asks, identifier, valid_id, Permission, ScheduleSpec};
use super::runtime::CallKind;
use crate::bus::Level;
use crate::clock::rhythm::{moment, when_of};
pub use crate::clock::rhythm::{next_after, Days, When};
use crate::clock::rows::{self, Face, OnClock, TimerRows};
use crate::clock::{Nudge, Rider, Timer as ClockTimer, TimerKind};
use crate::core::private::Private;
use crate::skills::own::alarms_skill::DEFAULT_TIMEZONE;
use crate::storage::{Db, StateStore};
use crate::utils::time::now_ms;

/// The jobs' kind in the `state` table: a move carries it with the plugins' data (placement/transfer.rs).
pub const STORE: &str = "plugin_schedules";
const TICK: StdDuration = StdDuration::from_secs(15);
/// A once late by more than this (the gateway was off) is dropped; its speech waits for the station this long.
const GIVE_UP_MS: i64 = 6 * 3_600_000;
/// Late by more than this, a job counts as late (a stop came between).
const LATE_MS: i64 = 60_000;
/// At most this many late speeches in a row per plugin, the rest «пропущено».
const LATE_IN_A_ROW: u32 = 3;
/// At most this many speeches an hour per plugin.
const SPEECHES_AN_HOUR: usize = 12;
/// Failures in a row that pause a job.
const FAILURES: u32 = 5;
/// Rhythms in a manifest, at most.
pub const MAX_RHYTHMS: usize = 10;
const TITLE_MAX: usize = 40;
/// Tasks the code sets, at most, per plugin.
const MAX_TASKS: usize = 50;
/// `set` calls an hour, at most, per plugin: a function that sets itself again and again stops here.
const SETS_AN_HOUR: usize = 60;
/// A task's `data`, at most, as JSON.
const DATA_MAX: usize = 4 * 1024;
/// A once at most a year ahead, and not sooner than a minute: shorter is the turn timer's, in a conversation.
const YEAR_MS: i64 = 366 * 86_400_000;
const MINUTE_MS: i64 = 60_000;

/// What a job does when it comes due: the plugin's function, or a ready answer.
///
/// A ready answer (`say`, `notify`) instead of a handler: the gateway says or sends it itself and never loads the
/// plugin — nothing out of the station's memory, and a phone can make it a system notification (the owner's
/// decision 8, 12.11.2026).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Then {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
    /// A message to the owner (right `notify`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<String>,
}

/// How a job ended the last time it came due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    pub at_ms: i64,
    pub outcome: String,
}

/// A plugin's job as the gateway keeps it: a rhythm of its manifest or a task its code set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub title: String,
    /// A rhythm of the manifest (the code cannot take it away; a person pauses it), or a task of the code.
    pub manifest: bool,
    pub when: When,
    pub then: Then,
    /// What the code gave the task, back to its function.
    #[serde(default)]
    pub data: Value,
    /// The station it speaks on: the one of the conversation it was set in; none — whichever is connected.
    #[serde(default)]
    pub device: Option<String>,
    /// When it comes due next (ms since the epoch); none — never again (a once that went).
    #[serde(default)]
    pub next_ms: Option<i64>,
    #[serde(default)]
    pub paused: bool,
    /// Why the gateway paused it (failures in a row).
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub failures: u32,
    /// Speech that waits for the station (offline, busy), and until when.
    #[serde(default)]
    pub pending: Option<(String, i64)>,
    #[serde(default)]
    pub last: Option<LastRun>,
    /// The first run of a data rhythm (`keeps_data`) after the install or a change of the home's language, not run
    /// yet: it comes due at once, and its speech and message are not carried out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warm: bool,
    /// A rhythm `at: "{key}"`: the setting's value its next run was counted with. Another value now counts the next
    /// run again, so a new time is in force at once, not after the old one ran (docs/plans/day-offers.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyed: Option<String>,
}

impl Job {
    fn of(spec: &ScheduleSpec) -> Job {
        Job {
            id: spec.id.clone(),
            title: spec.title.clone(),
            manifest: true,
            when: spec.when.clone(),
            then: spec.then.clone(),
            data: Value::Null,
            device: None,
            next_ms: None,
            paused: false,
            problem: None,
            failures: 0,
            pending: None,
            last: None,
            warm: false,
            keyed: None,
        }
    }

    /// A rhythm of a manifest just seen (the app installed, or a version that brings it): one that keeps the app's data
    /// — every so many minutes, by its function — runs once at once (`warm`), not at its first time. Its window of the
    /// day starts at 08:00: an app put on the desk at night showed nothing till morning, its card read an empty `kv`
    /// (check 19.11: «0 recent tracks», «Bitcoin» loading). A rhythm at a time of day (a briefing at 7:30) waits for it.
    fn first(spec: &ScheduleSpec) -> Job {
        let job = Job::of(spec);
        Job { warm: job.keeps_data(), ..job }
    }

    /// A rhythm that keeps the app's data: every so many minutes, by its function.
    fn keeps_data(&self) -> bool {
        self.manifest && matches!(self.when, When::Every { .. }) && self.then.handler.is_some()
    }

    fn repeats(&self) -> bool {
        !matches!(self.when, When::Once { .. })
    }

    /// The setting a rhythm `at: "{key}"` reads its time from.
    fn time_key(&self) -> Option<&str> {
        match &self.when {
            When::At { at, .. } => at.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')),
            _ => None,
        }
    }

    /// Its next run counted from `after`, with the setting's value the count read.
    fn count(&mut self, after: i64, zone: Tz, setting: &dyn Fn(&str) -> Option<String>) {
        self.next_ms = next_after(&self.when, after, zone, setting);
        self.keyed = self.time_key().and_then(setting);
    }

    /// Its time setting changed since its next run was counted. A job counted before this was kept (`keyed` none)
    /// takes the value as it is: a run due after a sleep is not lost to the change.
    fn time_moved(&mut self, setting: &dyn Fn(&str) -> Option<String>) -> bool {
        let Some(now) = self.time_key().map(setting) else { return false };
        match &self.keyed {
            Some(known) => now.as_ref() != Some(known),
            None => {
                self.keyed = now;
                false
            }
        }
    }
}

/// A rhythm of `contributes.schedules`, checked; None (and the problems said) when it does not read.
pub fn rhythm(item: &Value, at: &str, permissions: &[Permission], problems: &mut Vec<String>) -> Option<ScheduleSpec> {
    let before = problems.len();
    let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    if !valid_id(&id) {
        problems.push(crate::tr!(plugins::at_id_lower_case, at = at));
    }
    let title = item.get("title").and_then(Value::as_str).map(str::trim).filter(|title| !title.is_empty());
    let title = title.unwrap_or(&id).to_string();
    if title.chars().count() > TITLE_MAX {
        problems.push(crate::tr!(plugins::at_title_up, at = at, TITLE_MAX = TITLE_MAX));
    }
    let when = when_of(item, at, problems);
    if item.get("once").is_some() || item.get("after").is_some() {
        problems.push(crate::tr!(plugins::at_once_and, at = at));
    }
    let then = then_of(item, at, permissions, problems);
    if problems.len() > before {
        return None;
    }
    Some(ScheduleSpec { id, title, when: when?, then: then? })
}

fn default_zone() -> Tz {
    DEFAULT_TIMEZONE.parse().unwrap_or(Tz::UTC)
}

/// The workshop's sandbox for `host.schedule.set`: the task checked as the gateway checks it, set nowhere.
pub fn try_task(input: &Value, permissions: &[Permission]) -> Result<Value, String> {
    let (now, zone) = (now_ms() as i64, default_zone());
    let job = task_of(input, now, zone, permissions)?;
    let next = next_after(&job.when, now, zone, &|_| None).ok_or_else(|| crate::tr!(plugins::time_will_not))?;
    Ok(json!({ "id": job.id, "next": iso(next, zone) }))
}

/// The workshop's sandbox for `host.schedule.parse`.
pub fn parse_now(text: &str) -> Value {
    parse(text, now_ms() as i64, default_zone()).unwrap_or(Value::Null)
}

/// A moment as the station's clock shows it, with its offset: `2026-11-13T09:00:00+03:00`.
pub fn iso(ms: i64, zone: Tz) -> Option<String> {
    Some(Utc.timestamp_millis_opt(ms).single()?.with_timezone(&zone).to_rfc3339())
}

/// A task the code sets (`host.schedule.set`): `after` (seconds) or `once` (`YYYY-MM-DDTHH:MM` where the station is),
/// or a repeat as a rhythm has it; `handler` or `say`; `id`, `title`, `data`, `device` if it likes.
fn task_of(input: &Value, now: i64, zone: Tz, permissions: &[Permission]) -> Result<Job, String> {
    let mut problems = Vec::new();
    let text = |key: &str| input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let id = text("id").map(str::to_string).unwrap_or_else(|| format!("task-{}", now % 1_000_000_000));
    if !valid_id(&id) {
        problems.push(crate::tr!(plugins::id_lower_case_latin_letters));
    }
    let title = text("title").unwrap_or(&id).to_string();
    if title.chars().count() > TITLE_MAX {
        problems.push(crate::tr!(plugins::title_up_to, TITLE_MAX = TITLE_MAX));
    }
    let once = |at_ms: i64| -> Result<When, String> {
        if at_ms < now + MINUTE_MS {
            return Err(crate::tr!(plugins::sooner_than_in));
        }
        if at_ms > now + YEAR_MS {
            return Err(crate::tr!(plugins::no_further_than));
        }
        Ok(When::Once { at_ms })
    };
    let when = match (input.get("after"), input.get("once"), input.get("at").or(input.get("every"))) {
        (Some(after), None, None) => match after.as_f64() {
            Some(seconds) => once(now + (seconds * 1000.0) as i64).map_err(|why| problems.push(why)).ok(),
            None => {
                problems.push(crate::tr!(plugins::after_seconds));
                None
            }
        },
        (None, Some(moment_at), None) => {
            let wall =
                moment_at.as_str().and_then(|text| NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%dT%H:%M").ok());
            match wall.and_then(|wall| moment(zone, wall)) {
                Some(at_ms) => once(at_ms).map_err(|why| problems.push(why)).ok(),
                None => {
                    problems.push(crate::tr!(plugins::once_home_s));
                    None
                }
            }
        }
        (None, None, Some(_)) => when_of(input, "повтор", &mut problems),
        _ => {
            problems.push(crate::tr!(plugins::exactly_one_after));
            None
        }
    };
    let then = then_of(input, "задача", permissions, &mut problems);
    let data = input.get("data").cloned().unwrap_or(Value::Null);
    if data.to_string().len() > DATA_MAX {
        problems.push(crate::tr!(plugins::data_up_to));
    }
    match (when, then) {
        (Some(when), Some(then)) if problems.is_empty() => Ok(Job {
            id,
            title,
            manifest: false,
            when,
            then,
            data,
            device: text("device").map(str::to_string),
            next_ms: None,
            paused: false,
            problem: None,
            failures: 0,
            pending: None,
            last: None,
            warm: false,
            keyed: None,
        }),
        _ => Err(problems.join("; ")),
    }
}

/// «каждый день в девять пить таблетки», «через час выключить чайник»: when, as `host.schedule.set` takes it, and
/// what remains — on the built-in reminders' reading of time (the owner's decision 4). None without a time.
pub fn parse(text: &str, now: i64, zone: Tz) -> Option<Value> {
    use crate::skills::own::reminders_skill::parse_reminder;
    use crate::skills::text::{normalize, parse_clock, parse_duration};
    let normalized = normalize(text);
    // The words of the text's language: its numbers, units and clock words (docs/plans/multilingual-speech.md).
    let said = &crate::skills::commands::pack_for_text(&normalized).words;
    let words: Vec<&str> = normalized.split(' ').collect();
    let rest = |from: usize| said.without_about(&words[from.min(words.len())..]).join(" ");
    let starts = |prefix: &[&str]| words.len() > prefix.len() && words[..prefix.len()] == *prefix;
    let days = [
        (&["каждый", "день"][..], "daily"),
        (&["ежедневно"][..], "daily"),
        (&["по", "будням"][..], "weekdays"),
        (&["в", "будни"][..], "weekdays"),
        (&["по", "выходным"][..], "weekends"),
        (&["в", "выходные"][..], "weekends"),
    ];
    if let Some((prefix, days)) = days.iter().find(|(prefix, _)| starts(prefix)) {
        let start = prefix.len() + usize::from(words.get(prefix.len()) == Some(&"в"));
        let mut end = start;
        while end < words.len() && said.clock_word(&words, end) {
            end += 1;
        }
        let clock = parse_clock(&words[start..end].join(" "))?;
        let rest = rest(end);
        return (!rest.is_empty()).then(|| {
            json!({ "spec": { "at": format!("{:02}:{:02}", clock.hours, clock.minutes), "days": days }, "rest": rest })
        });
    }
    if words[0] == "каждые" || words[0] == "каждый" || words[0] == "каждую" {
        let mut end = 1;
        while end < words.len() && said.duration_word(&words, end) {
            end += 1;
        }
        // «каждый час»: one of them.
        let said = words[1..end].join(" ");
        let seconds =
            parse_duration(&said).or_else(|| parse_duration(&format!("1 {said}"))).filter(|seconds| *seconds > 0)?;
        let rest = rest(end);
        return (!rest.is_empty()).then(|| json!({ "spec": { "every": format!("{}m", seconds / 60) }, "rest": rest }));
    }
    let zone_name = zone.name();
    let reminder = parse_reminder(text, Utc.timestamp_millis_opt(now).single()?, zone_name)?;
    let wall = Utc.timestamp_millis_opt(reminder.at as i64).single()?.with_timezone(&zone);
    Some(json!({ "spec": { "once": wall.format("%Y-%m-%dT%H:%M").to_string() }, "rest": reminder.text }))
}

/// What a job does: the plugin's function (`handler`), or a ready answer (`say` and/or `notify`) — one or the other.
pub fn then_of(item: &Value, at: &str, permissions: &[Permission], problems: &mut Vec<String>) -> Option<Then> {
    let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let (handler, say, notify) = (text("handler"), text("say"), text("notify"));
    let short = |text: &str| -> String { text.chars().take(1000).collect() };
    match (handler, say.is_some() || notify.is_some()) {
        (Some(handler), false) if identifier(handler) => {
            Some(Then { handler: Some(handler.into()), say: None, notify: None })
        }
        (Some(handler), false) => {
            problems.push(crate::tr!(plugins::at_handler_handler, at = at, handler = handler));
            None
        }
        (None, true) => {
            if say.is_some() && !asks(permissions, "system/voice", Level::Call) {
                problems.push(crate::tr!(plugins::at_say_speech, at = at));
                return None;
            }
            if notify.is_some() && !asks(permissions, "system/notify", Level::Call) {
                problems.push(crate::tr!(plugins::at_notify_message, at = at));
                return None;
            }
            Some(Then { handler: None, say: say.map(short), notify: notify.map(short) })
        }
        (Some(_), true) => {
            problems.push(crate::tr!(plugins::at_exactly_one, at = at));
            None
        }
        (None, false) => {
            problems.push(crate::tr!(plugins::at_handler_or, at = at));
            None
        }
    }
}

/// What a job's function answered, as the gateway carries it out: its speech (a message and music come with stages 4
/// and 5).
fn speech_of(answer: &Value) -> Option<String> {
    let text = match answer {
        Value::String(text) => text.as_str(),
        Value::Object(answer) => answer.get("say").and_then(Value::as_str)?,
        _ => return None,
    };
    Some(text.trim().chars().take(1000).collect::<String>()).filter(|text| !text.is_empty())
}

/// What a job's function asked to send the owner (`{notify}`).
fn notice_of(answer: &Value) -> Option<String> {
    let text = answer.get("notify").and_then(Value::as_str)?;
    Some(text.trim().chars().take(1000).collect::<String>()).filter(|text| !text.is_empty())
}

/// The way to the owner (operations/station_watch.rs): the chat «Оповещения», the webhook, the Mac's notifications.
pub trait OwnerNotice: Send + Sync {
    /// Whether a word reaches the owner now; why not, in words for the plugin and the panel.
    fn ready(&self) -> Result<(), String>;
    /// Sends `text` by every way there is.
    fn tell(&self, text: String) -> BoxFuture<'static, ()>;
}

/// Messages to the owner an hour, at most, per plugin.
const NOTICES_AN_HOUR: usize = 20;

/// The station side of the schedules: the ear contract's (src/ear).
pub use crate::ear::ScheduleStation;

impl OnClock for Job {
    fn clock_id(&self) -> &str {
        &self.id
    }

    fn face(&self) -> Face {
        let task = [&self.then.say, &self.then.notify, &self.then.handler].into_iter().flatten().next().cloned();
        Face {
            kind: if self.repeats() { TimerKind::Every } else { TimerKind::Once },
            rhythm: Some(self.when.clone()),
            title: self.title.clone(),
            task: task.unwrap_or_default(),
            next_at: self.next_ms.map(|next| next.max(0) as u64),
            enabled: !self.paused,
            failures: self.failures,
            last_at: self.last.as_ref().map(|last| last.at_ms.max(0) as u64),
            last: self.last.as_ref().map(|last| last.outcome.clone()),
        }
    }
}

pub struct Scheduler {
    jobs: TimerRows<Job>,
    /// This side's own: the station's last known zone under `station`, the panel's switch under `switch`.
    own: StateStore<String>,
    host: Weak<PluginHost>,
    station: OnceLock<Arc<dyn ScheduleStation>>,
    /// The way to the owner, once the station watch stands.
    notice: OnceLock<Arc<dyn OwnerNotice>>,

    /// When each plugin sent the owner a message within the last hour.
    notices: Mutex<HashMap<String, VecDeque<i64>>>,
    /// This gateway keeps the station's times: a computer that only helps a station does not.
    leads: Arc<dyn Fn() -> bool + Send + Sync>,
    /// PLUGINS_SCHEDULES: off — nothing runs whatever the panel says, the jobs stay.
    allowed: bool,
    /// The panel's switch «Расписания плагинов»: off — nothing runs, the jobs stay.
    on: AtomicBool,
    /// When each plugin spoke by its schedule within the last hour.
    spoken: Mutex<HashMap<String, VecDeque<i64>>>,
    /// When each plugin's code set a task within the last hour.
    sets: Mutex<HashMap<String, VecDeque<i64>>>,
    /// One edit of the jobs at a time: the tick, the code's tasks, the panel.
    edit: Mutex<()>,
    /// The plugins that were on at the last tick: one back on counts its rhythms from now.
    active: Mutex<HashSet<String>>,
    /// The zone the rhythms' next runs were counted in, as the last tick saw it.
    counted: Mutex<Option<Tz>>,
    /// The language the apps spoke at the last tick: another one now, and their data is of the wrong language.
    spoke: Mutex<Option<String>>,
    ticking: AtomicBool,
    /// A tick before its time: an app came into force (`soon`), its first data rhythm should not wait.
    soon: Arc<tokio::sync::Notify>,
    stop: CancellationToken,
    /// The clock ticks it (`Rider`): its own loop stays off, and `soon` asks the clock.
    nudge: OnceLock<Nudge>,
    /// The way to a person with rules A (docs/plans/always-on.md, section 5): the messages to the owner go there.
    outbox: OnceLock<Weak<crate::outbox::Outbox>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether one more fits `limit` an hour for this plugin; counted when it does.
fn within_an_hour(times: &Mutex<HashMap<String, VecDeque<i64>>>, plugin: &str, now: i64, limit: usize) -> bool {
    let mut times = locked(times);
    let times = times.entry(plugin.to_string()).or_default();
    while times.front().is_some_and(|at| now - at >= 3_600_000) {
        times.pop_front();
    }
    if times.len() >= limit {
        return false;
    }
    times.push_back(now);
    true
}

/// A job as the code and the panel see it.
pub fn job_view(job: &Job, zone: Tz) -> Value {
    json!({
        "id": job.id,
        "title": job.title,
        "source": if job.manifest { "manifest" } else { "code" },
        "spec": job.when,
        "say": job.then.say,
        "handler": job.then.handler,
        "next": job.next_ms.and_then(|next| iso(next, zone)),
        "paused": job.paused,
        "problem": job.problem,
        "last": job.last,
    })
}

impl Scheduler {
    pub fn new(db: Arc<Db>, host: Weak<PluginHost>, leads: Arc<dyn Fn() -> bool + Send + Sync>, on: bool) -> Scheduler {
        Scheduler {
            jobs: TimerRows::moving(db.clone(), rows::APPS, rows::APP_PREFIX, &StateStore::open(db.clone(), STORE)),
            own: StateStore::open(db, "plugin_schedules_own"),
            host,
            station: OnceLock::new(),
            notice: OnceLock::new(),
            notices: Mutex::new(HashMap::new()),
            leads,
            allowed: on,
            on: AtomicBool::new(true),
            spoken: Mutex::new(HashMap::new()),
            sets: Mutex::new(HashMap::new()),
            edit: Mutex::new(()),
            active: Mutex::new(HashSet::new()),
            counted: Mutex::new(None),
            spoke: Mutex::new(None),
            ticking: AtomicBool::new(false),
            soon: Arc::new(tokio::sync::Notify::new()),
            stop: CancellationToken::new(),
            nudge: OnceLock::new(),
            outbox: OnceLock::new(),
        }
        .switched()
    }

    /// The panel's switch as it was left.
    fn switched(self) -> Scheduler {
        let off = self.own.get("switch").first().is_some_and(|switch| switch == "off");
        self.on.store(!off, Ordering::Relaxed);
        self
    }

    /// The stations, once the session registry stands.
    pub fn set_station(&self, station: Arc<dyn ScheduleStation>) {
        let _ = self.station.set(station);
    }

    /// The way to the owner, once the station watch stands.
    /// Whether `plugin` may reach `to`'s `handle` by its schedule: the bus's word through the plugins' host (its links,
    /// the owner's «да»), or without a host what its manifest asked for.
    fn may(&self, plugin: &str, permissions: &[Permission], to: &str, handle: &str) -> Result<(), String> {
        match self.host.upgrade() {
            Some(host) => host.may(plugin, to, handle),
            None if asks(permissions, to, Level::Call) => Ok(()),
            None => Err(crate::tr!(plugins::no_link_call, to = to)),
        }
    }

    pub fn set_notice(&self, notice: Arc<dyn OwnerNotice>) {
        let _ = self.notice.set(notice);
    }

    /// The outbox the messages to the owner go through.
    pub fn set_outbox(&self, outbox: &Arc<crate::outbox::Outbox>) {
        let _ = self.outbox.set(Arc::downgrade(outbox));
    }

    /// A plugin's message to the owner (`host.notify`, `{notify}`, a ready `notify`): the plugin's name first, never
    /// anyone else, 20 an hour at most per plugin.
    pub async fn notify(&self, plugin: &str, text: &str) -> Result<(), String> {
        let notice = self.notice.get().cloned().ok_or_else(|| crate::tr!(plugins::message_to_owner))?;
        notice.ready()?;
        let text: String = text.trim().chars().take(1000).collect();
        if text.is_empty() {
            return Err(crate::tr!(plugins::empty_message));
        }
        if !within_an_hour(&self.notices, plugin, now_ms() as i64, NOTICES_AN_HOUR) {
            return Err(crate::tr!(plugins::no_more_than_notices, NOTICES_AN_HOUR = NOTICES_AN_HOUR));
        }
        let title = self.host.upgrade().and_then(|host| {
            host.package(plugin).map(|package| package.manifest.title_in(&crate::locale::preferences(host.settings())))
        });
        let text = format!("{}: {text}", title.as_deref().unwrap_or(plugin));
        if let Some(outbox) = self.outbox.get().and_then(Weak::upgrade) {
            return outbox_notice(&outbox, plugin, text).await;
        }
        notice.tell(text).await;
        Ok(())
    }

    /// The panel's switch «Расписания плагинов» for every plugin, kept over a restart; the jobs stay either way.
    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
        self.own.set("switch", if on { Vec::new() } else { vec!["off".into()] });
    }

    /// The schedules run: PLUGINS_SCHEDULES allows them and the panel's switch is on.
    pub fn is_on(&self) -> bool {
        self.allowed && self.on.load(Ordering::Relaxed)
    }

    /// What the panel shows of the switch: whether it is on, and whether PLUGINS_SCHEDULES lets it be.
    pub fn switch_view(&self) -> Value {
        json!({ "on": self.on.load(Ordering::Relaxed), "allowed": self.allowed })
    }

    /// A plugin's schedule for the panel: its jobs, when each comes next where the station is.
    pub fn view(&self, plugin: &str) -> Value {
        let zone = self.zone_now();
        // The titles of the manifest's rhythms in the language of the request (docs/plans/i18n.md).
        let host = self.host.upgrade();
        let texts = host.as_ref().and_then(|host| {
            host.package(plugin).map(|package| (package.manifest.clone(), crate::locale::preferences(host.settings())))
        });
        let jobs: Vec<Value> = self
            .jobs
            .get(plugin)
            .iter()
            .map(|job| {
                let mut view = job_view(job, zone);
                let title = texts
                    .as_ref()
                    .filter(|_| job.manifest)
                    .and_then(|(manifest, preferences)| manifest.schedule_title_in(&job.id, preferences));
                if let Some(title) = title {
                    view["title"] = json!(title);
                }
                view
            })
            .collect();
        json!({ "on": self.is_on(), "jobs": jobs })
    }

    /// The panel's «Пауза»: a job pauses or goes on (a job paused for its failures starts them over).
    pub fn pause(&self, plugin: &str, id: &str, paused: bool) -> Result<(), String> {
        let host = self.host.upgrade().ok_or_else(|| crate::tr!(plugins::there_are_no_apps_2))?;
        let (now, zone) = (now_ms() as i64, self.zone_now());
        {
            let _edit = locked(&self.edit);
            let mut jobs = self.jobs.get(plugin);
            let job =
                jobs.iter_mut().find(|job| job.id == id).ok_or_else(|| crate::tr!(plugins::no_task_id, id = id))?;
            job.paused = paused;
            if !paused {
                (job.failures, job.problem) = (0, None);
                if job.repeats() {
                    job.count(now, zone, &|key| Scheduler::setting(&host, plugin, key));
                }
            }
            self.jobs.set(plugin, jobs);
        }
        host.schedule_changed(plugin);
        Ok(())
    }

    /// The panel's «Снять»: a task of the code goes; a rhythm of the manifest only pauses.
    pub fn remove(&self, plugin: &str, id: &str) -> Result<bool, String> {
        let gone = self.code(plugin, "cancel", json!({ "id": id }))?.as_bool().unwrap_or(false);
        if let Some(host) = self.host.upgrade() {
            host.schedule_changed(plugin);
        }
        Ok(gone)
    }

    /// The panel's «Запустить сейчас»: the job runs as if it came due now, by the same rules; what it did.
    pub async fn run_now(&self, plugin: &str, id: &str) -> Result<String, String> {
        let host = self.host.upgrade().ok_or_else(|| crate::tr!(plugins::there_are_no_apps_2))?;
        let package = host.package(plugin).ok_or_else(|| crate::tr!(plugins::app_is_off_2))?;
        let (now, zone) = (now_ms() as i64, self.zone_now());
        let mut job = self
            .jobs
            .get(plugin)
            .into_iter()
            .find(|job| job.id == id)
            .ok_or_else(|| crate::tr!(plugins::no_task_id, id = id))?;
        let next = job.next_ms;
        (job.next_ms, job.paused) = (Some(now), false);
        let mut late = 0;
        self.run(&host, plugin, &package.manifest.permissions, &mut job, now, zone, &mut late, true).await;
        let outcome = job.last.as_ref().map(|last| last.outcome.clone()).unwrap_or_default();
        {
            let _edit = locked(&self.edit);
            let mut jobs = self.jobs.get(plugin);
            if let Some(slot) = jobs.iter_mut().find(|stored| stored.id == id) {
                // A repeat keeps its time; a once that ran is done.
                (job.paused, job.next_ms) = (slot.paused, if job.repeats() { next.or(job.next_ms) } else { None });
                *slot = job;
            }
            jobs.retain(|job| job.repeats() || job.next_ms.is_some() || job.pending.is_some());
            self.jobs.set(plugin, jobs);
        }
        host.schedule_changed(plugin);
        Ok(outcome)
    }

    /// A plugin's jobs as they stand.
    pub fn jobs(&self, plugin: &str) -> Vec<Job> {
        self.jobs.get(plugin)
    }

    /// A plugin's jobs for the history's snapshot of its data (history/data.rs): without what changes by itself —
    /// the last run and the speech waiting for the station.
    pub fn export(&self, plugin: &str) -> Vec<Value> {
        self.jobs
            .get(plugin)
            .iter()
            .filter_map(|job| {
                let mut value = serde_json::to_value(job).ok()?;
                if let Some(fields) = value.as_object_mut() {
                    fields.remove("last");
                    fields.remove("pending");
                }
                Some(value)
            })
            .collect()
    }

    /// A plugin's jobs replaced by those the history kept: a repeat counts its next time from now, a once already
    /// past is left out — a step back of the data never says yesterday's reminder again.
    pub fn import(&self, plugin: &str, jobs: &[Value]) -> Result<(), String> {
        let jobs: Vec<Job> = jobs
            .iter()
            .map(|job| serde_json::from_value(job.clone()))
            .collect::<Result<_, _>>()
            .map_err(|error| crate::tr!(plugins::tasks_cannot_be, error = error))?;
        let host = self.host.upgrade();
        let (now, zone) = (now_ms() as i64, self.zone_now());
        let jobs: Vec<Job> = jobs
            .into_iter()
            .filter_map(|mut job| {
                // A step back of the data is not an install: its rhythms keep their times.
                job.warm = false;
                if job.repeats() {
                    if let Some(host) = &host {
                        job.count(now, zone, &|key| Scheduler::setting(host, plugin, key));
                    }
                    Some(job)
                } else {
                    job.next_ms.is_some_and(|next| next > now).then_some(job)
                }
            })
            .collect();
        {
            let _edit = locked(&self.edit);
            self.jobs.set(plugin, jobs);
        }
        if let Some(host) = host {
            host.schedule_changed(plugin);
        }
        Ok(())
    }

    /// The tick every 15 s until `stop`; inside the runtime. Ridden by the clock, it has no loop of its own.
    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let me = Arc::downgrade(self);
        let (stop, soon) = (self.stop.clone(), self.soon.clone());
        let ridden = self.nudge.get().is_some();
        tokio::spawn(async move {
            if ridden {
                return;
            }
            let mut ticks = tokio::time::interval(TICK);
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = ticks.tick() => {}
                    _ = soon.notified() => {}
                }
                let Some(scheduler) = me.upgrade() else { break };
                scheduler.tick().await;
            }
        })
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// An app was installed, switched on or updated: the next tick now, not in up to 15 s — its first data rhythm
    /// (`Job::first`) fills what its card shows while the person still looks at the desk.
    pub fn soon(&self) {
        match self.nudge.get() {
            Some(nudge) => nudge(),
            None => self.soon.notify_one(),
        }
    }

    /// The package news that bring an app into force: after them, a tick at once (`soon`).
    pub fn brings_into_force(change: &str) -> bool {
        matches!(change, "installed" | "enabled" | "reloaded")
    }

    /// The home's zone: the one chosen, else a computer's own clock's, else the station's as it says it now, else the
    /// last it said, else the gateway's default.
    fn zone_now(&self) -> Tz {
        let own = if cfg!(test) { None } else { crate::dialog::llm::limits::own_zone() };
        if let Some(zone) = own.and_then(|zone| zone.parse().ok()) {
            return zone;
        }
        let said = self.station.get().and_then(|station| station.timezone()).filter(|zone| zone.parse::<Tz>().is_ok());
        if let Some(zone) = &said {
            if self.own.get("station").first() != Some(zone) {
                self.own.set("station", vec![zone.clone()]);
            }
        }
        said.or_else(|| self.own.get("station").into_iter().next())
            .and_then(|zone| zone.parse().ok())
            .unwrap_or_else(default_zone)
    }

    /// A string setting of a plugin, as its code reads it.
    fn setting(host: &PluginHost, plugin: &str, key: &str) -> Option<String> {
        host.settings_of(plugin).get(key).and_then(Value::as_str).map(str::to_string)
    }

    /// Every job due is run, after the manifests' rhythms are brought in line with the plugins in force.
    pub async fn tick(&self) {
        // A move of the hub holds the home: the apps' jobs run on whoever is the hub after it.
        if !self.is_on() || !(self.leads)() || self.jobs.db().held() || self.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
        let now = now_ms() as i64;
        let zone = self.zone_now();
        self.reconcile(now, zone);
        let host = self.host.upgrade();
        // Short of memory, work in the background waits; so do the schedules (budget.rs).
        if let Some(host) = host.filter(|host| !host.deferring()) {
            for plugin in self.jobs.devices() {
                let Some(package) = host.package(&plugin) else { continue };
                let mut jobs = self.jobs.get(&plugin);
                let before = jobs.clone();
                let mut late = 0;
                for job in jobs.iter_mut() {
                    self.run(&host, &plugin, &package.manifest.permissions, job, now, zone, &mut late, false).await;
                }
                if jobs != before {
                    // A task the code set while the job ran is not lost: only the jobs run are written back.
                    let _edit = locked(&self.edit);
                    let mut stored = self.jobs.get(&plugin);
                    for job in jobs {
                        if let Some(slot) = stored.iter_mut().find(|stored| stored.id == job.id) {
                            *slot = job;
                        }
                    }
                    stored.retain(|job| job.repeats() || job.next_ms.is_some() || job.pending.is_some());
                    self.jobs.set(&plugin, stored);
                    host.schedule_changed(&plugin);
                }
            }
        }
        self.ticking.store(false, Ordering::SeqCst);
    }

    /// The manifests' rhythms as the plugins in force have them; a plugin gone takes its jobs along, one back on counts
    /// its rhythms from now (what it missed is not caught up).
    fn reconcile(&self, now: i64, zone: Tz) {
        let Some(host) = self.host.upgrade() else { return };
        let _edit = locked(&self.edit);
        let installed: HashSet<String> = host.ids().into_iter().collect();
        for plugin in self.jobs.devices() {
            if !installed.contains(&plugin) && !self.jobs.get(&plugin).is_empty() {
                self.jobs.set(&plugin, Vec::new());
            }
        }
        // Another zone of the home: «07:30» is 07:30 there. A run due already goes as it is.
        let zone_moved = locked(&self.counted).replace(zone).is_some_and(|before| before != zone);
        // Another language of the home: the data is taken again at once (the news of its sites, the country's radio). A
        // new home chooses its language after the apps came into force and filled their data in the first one.
        let language = crate::locale::current(host.settings());
        let language_moved = locked(&self.spoke).replace(language.clone()).is_some_and(|before| before != language);
        let mut active = locked(&self.active);
        let mut now_active = HashSet::new();
        for plugin in installed {
            let Some(package) = host.package(&plugin) else { continue };
            let woke = !active.contains(&plugin);
            now_active.insert(plugin.clone());
            let specs = &package.manifest.contributes.schedules;
            let mut jobs = self.jobs.get(&plugin);
            if specs.is_empty() && jobs.is_empty() {
                continue;
            }
            let before = jobs.clone();
            jobs.retain(|job| !job.manifest || specs.iter().any(|spec| spec.id == job.id));
            for spec in specs {
                match jobs.iter_mut().find(|job| job.manifest && job.id == spec.id) {
                    Some(job) if job.when != spec.when || job.then != spec.then || job.title != spec.title => {
                        (job.when, job.then, job.title, job.next_ms) =
                            (spec.when.clone(), spec.then.clone(), spec.title.clone(), None);
                    }
                    Some(_) => {}
                    None => jobs.push(Job::first(spec)),
                }
            }
            let setting = |key: &str| Scheduler::setting(&host, &plugin, key);
            for job in jobs.iter_mut().filter(|job| job.repeats()) {
                if language_moved && job.keeps_data() && !job.paused {
                    (job.warm, job.next_ms) = (true, Some(now));
                }
                if job.warm {
                    // Its first run is now, whatever its window: the app's data, as soon as it is in force.
                    job.next_ms.get_or_insert(now);
                } else if job.time_moved(&setting) || woke || job.next_ms.is_none_or(|next| zone_moved && next > now) {
                    job.count(now, zone, &setting);
                }
            }
            if jobs != before {
                self.jobs.set(&plugin, jobs);
            }
        }
        *active = now_active;
    }

    /// Whether the plugin may speak once more this hour; counts it when it may.
    fn may_speak(&self, plugin: &str, now: i64) -> bool {
        within_an_hour(&self.spoken, plugin, now, SPEECHES_AN_HOUR)
    }

    /// The code's own schedule (`host.schedule.*` through `host.call`, right `schedule`): `set`, `list`, `cancel`,
    /// `parse`.
    pub fn code(&self, plugin: &str, action: &str, input: Value) -> Result<Value, String> {
        let host = self.host.upgrade().ok_or_else(|| crate::tr!(plugins::there_are_no_apps_2))?;
        let package = host.package(plugin).ok_or_else(|| crate::tr!(plugins::app_is_off_2))?;
        let (now, zone) = (now_ms() as i64, self.zone_now());
        let text = |key: &str| input.get(key).and_then(Value::as_str).map(str::to_string);
        match action {
            "set" => {
                if !within_an_hour(&self.sets, plugin, now, SETS_AN_HOUR) {
                    return Err(crate::tr!(plugins::more_than_sets, SETS_AN_HOUR = SETS_AN_HOUR));
                }
                let mut job = task_of(&input, now, zone, &package.manifest.permissions)?;
                job.count(now, zone, &|key| Scheduler::setting(&host, plugin, key));
                let Some(next) = job.next_ms else {
                    return Err(crate::tr!(plugins::time_will_not));
                };
                let _edit = locked(&self.edit);
                let mut jobs = self.jobs.get(plugin);
                if jobs.iter().any(|known| known.manifest && known.id == job.id) {
                    return Err(crate::tr!(plugins::id_is_manifest, id = job.id));
                }
                jobs.retain(|known| known.id != job.id);
                if jobs.iter().filter(|known| !known.manifest).count() >= MAX_TASKS {
                    return Err(crate::tr!(plugins::more_than_max_tasks, MAX_TASKS = MAX_TASKS));
                }
                let answer = json!({ "id": job.id, "next": iso(next, zone) });
                host.note_line(
                    plugin,
                    "info",
                    &crate::tr!(plugins::id_set_due, id = job.id, zone = iso(next, zone).unwrap_or_default()),
                );
                jobs.push(job);
                self.jobs.set(plugin, jobs);
                host.schedule_changed(plugin);
                Ok(answer)
            }
            "list" => Ok(Value::Array(self.jobs.get(plugin).iter().map(|job| job_view(job, zone)).collect())),
            "cancel" => {
                let id = text("id").ok_or_else(|| crate::tr!(plugins::cancel_id_task))?;
                let _edit = locked(&self.edit);
                let mut jobs = self.jobs.get(plugin);
                if jobs.iter().any(|known| known.manifest && known.id == id) {
                    return Err(crate::tr!(plugins::id_is_manifest, id = id));
                }
                let before = jobs.len();
                jobs.retain(|known| known.id != id);
                let gone = jobs.len() < before;
                if gone {
                    self.jobs.set(plugin, jobs);
                }
                Ok(Value::Bool(gone))
            }
            "parse" => Ok(parse(&text("text").unwrap_or_default(), now, zone).unwrap_or(Value::Null)),
            other => Err(crate::tr!(plugins::no_function_schedule, other = other)),
        }
    }

    /// Says a job's words, or keeps them waiting for the station until `until`.
    async fn speak(&self, job: &mut Job, text: String, until: i64) -> String {
        let device = job.device.clone().unwrap_or_else(|| "*".into());
        let Some(station) = self.station.get().cloned() else {
            job.pending = Some((text, until));
            return crate::tr!(plugins::waiting_for_speaker);
        };
        if station.busy(&device) {
            job.pending = Some((text, until));
            return crate::tr!(plugins::waiting_speaker_is);
        }
        if station.say(&device, text.clone()).await {
            job.pending = None;
            return crate::tr!(plugins::said_text, text = text);
        }
        job.pending = Some((text, until));
        crate::tr!(plugins::waiting_for_speaker)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run(
        &self,
        host: &PluginHost,
        plugin: &str,
        permissions: &[Permission],
        job: &mut Job,
        now: i64,
        zone: Tz,
        late_said: &mut u32,
        hand: bool,
    ) {
        // Words still waiting for the station go first, while they are still wanted.
        if let Some((text, until)) = job.pending.clone() {
            if now > until {
                job.pending = None;
                host.note_line(plugin, "warn", &crate::tr!(plugins::id_scheduled_not, id = job.id));
            } else {
                let outcome = self.speak(job, text, until).await;
                if job.pending.is_none() {
                    host.note_line(
                        plugin,
                        "info",
                        &crate::tr!(plugins::id_scheduled_outcome, id = job.id, outcome = outcome),
                    );
                }
            }
        }
        if job.paused {
            return;
        }
        let Some(due) = job.next_ms.filter(|due| *due <= now) else { return };
        // The first run of a data rhythm (`Job::first`) is never late, and runs once: a failure waits for its time.
        let warm = std::mem::take(&mut job.warm);
        let late = if warm { 0 } else { now - due };
        // A repeat counts on from now: a slow call or a stop never runs it twice, and what it missed is not caught up.
        if job.repeats() {
            job.count(now, zone, &|key| Scheduler::setting(host, plugin, key));
        } else {
            job.next_ms = None;
        }
        let done = |job: &mut Job, outcome: String, level: &str| {
            host.note_line(plugin, level, &crate::tr!(plugins::id_scheduled_outcome, id = job.id, outcome = outcome));
            job.last = Some(LastRun { at_ms: now, outcome });
        };
        if !job.repeats() && late > GIVE_UP_MS {
            return done(job, crate::tr!(plugins::skipped_hours_h, hours = late / 3_600_000), "warn");
        }
        if late > LATE_MS {
            if *late_said >= LATE_IN_A_ROW {
                return done(job, crate::tr!(plugins::skipped_after_break), "warn");
            }
            *late_said += 1;
        }
        let began = Instant::now();
        let mut private = false;
        let said = match job.then.handler.clone() {
            Some(handler) => {
                let mut schedule = json!({ "id": job.id, "title": job.title, "due": due, "late": late / 1000 });
                if hand {
                    // «Запустить сейчас» in the panel: a person asked for it, so an app may skip its own «not yet».
                    schedule["hand"] = json!(true);
                }
                let input = json!({ "schedule": schedule, "data": job.data });
                match host.call(plugin, &handler, input, CallKind::Background).await {
                    Ok(answer) => {
                        job.failures = 0;
                        job.problem = None;
                        let words = (speech_of(&answer), notice_of(&answer));
                        // Private words are only said, and a schedule keeps its own: the job until a station is free,
                        // the app's journal, the message for the phone.
                        private = Private::of(answer.get("private"), String::new).is_some() && words != (None, None);
                        if private {
                            (None, None)
                        } else {
                            words
                        }
                    }
                    Err(error) => {
                        job.failures += 1;
                        if job.failures >= FAILURES {
                            job.paused = true;
                            job.problem =
                                Some(crate::tr!(plugins::failures_errors_in, FAILURES = FAILURES, error = error));
                        }
                        return done(job, crate::tr!(plugins::error_error, error = error), "error");
                    }
                }
            }
            None => (job.then.say.clone(), job.then.notify.clone()),
        };
        let ms = began.elapsed().as_millis();
        // The first run only fills the app's data: what it would say at its time is not said at night on install.
        let (said, notice) = if warm { (None, None) } else { said };
        let mut outcome = vec![crate::tr!(plugins::answered_in_ms, ms = ms)];
        if warm {
            outcome.insert(0, crate::tr!(plugins::first_run_after));
        }
        let mut warn = private;
        if private {
            outcome.push(crate::tr!(plugins::private_not_scheduled));
        }
        // A message to the owner first: it goes now whatever the station does.
        if let Some(notice) = notice {
            outcome.push(match self.may(plugin, permissions, "system/notify", "send") {
                Err(why) => {
                    warn = true;
                    crate::tr!(plugins::not_sent_why, why = why)
                }
                Ok(()) => match self.notify(plugin, &notice).await {
                    Ok(()) => crate::tr!(plugins::sent_notice, notice = notice),
                    Err(why) => {
                        warn = true;
                        crate::tr!(plugins::not_sent_why, why = why)
                    }
                },
            });
        }
        let speech = said.as_ref().map(|_| self.may(plugin, permissions, "system/voice", "say"));
        match said {
            None if outcome.len() == 1 => outcome.push(crate::tr!(plugins::silently)),
            None => {}
            Some(_) if matches!(speech, Some(Err(_))) => {
                warn = true;
                outcome.push(crate::tr!(
                    plugins::not_said_result,
                    result = speech.and_then(Result::err).unwrap_or_default()
                ))
            }
            Some(_) if !self.may_speak(plugin, now) => {
                warn = true;
                outcome.push(crate::tr!(plugins::not_said_too))
            }
            Some(text) => {
                // Waits for the station: a once up to 6 hours, a repeat until its next time.
                let until = match job.next_ms {
                    Some(next) if job.repeats() => next,
                    _ => due + GIVE_UP_MS,
                };
                outcome.push(self.speak(job, text, until).await);
            }
        }
        done(job, outcome.join(", "), if warn { "warn" } else { "info" });
    }
}

/// A plugin's message to the owner through the outbox: news for the phone, held in quiet hours and under «Не
/// беспокоить», within the source's fuse. Err — why it did not go, in words.
async fn outbox_notice(outbox: &Arc<crate::outbox::Outbox>, plugin: &str, text: String) -> Result<(), String> {
    use crate::outbox::{fuses, sources, Channel, NewItem, Outcome, Why};
    let source = sources::app(plugin);
    let item = NewItem::new(&crate::inbox::keys::app(plugin), &source, Why::News, crate::door::Urgency::Now, &text)
        .channel(Channel::Phone)
        .fuse(fuses::notify(plugin));
    match outbox.send(item).await {
        Outcome::Dropped(reason) => Err(reason.words()),
        _ => Ok(()),
    }
}

/// The clock's one tick runs the jobs by the rules above; «Расписание» pauses and removes them through here.
impl Rider for Scheduler {
    fn source(&self) -> &'static str {
        rows::APPS
    }

    fn ride(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.tick())
    }

    fn on_the_clock(&self, nudge: Nudge) {
        let _ = self.nudge.set(nudge);
    }

    fn switch(&self, timer: &ClockTimer, on: bool) -> Result<(), String> {
        let (plugin, id) = job_of(timer)?;
        self.pause(plugin, id, !on)
    }

    fn remove(&self, timer: &ClockTimer) -> Result<bool, String> {
        let (plugin, id) = job_of(timer)?;
        if self.jobs(plugin).iter().any(|job| job.id == id && job.manifest) {
            return Err(crate::tr!(always_on::app_s_own));
        }
        self.remove(plugin, id)
    }
}

/// The app and the job a row of the clock is.
fn job_of(timer: &ClockTimer) -> Result<(&str, &str), String> {
    let plugin = timer.key.strip_prefix(rows::APP_PREFIX);
    let id = timer.data.get("id").and_then(Value::as_str);
    plugin.zip(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right(text: &str) -> Permission {
        Permission::parse(text).unwrap()
    }

    fn at(text: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis()
    }

    fn moscow() -> Tz {
        "Europe/Moscow".parse().unwrap()
    }

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn counts_a_time_of_day_on_its_days_where_the_station_is() {
        let weekdays = When::At { at: "07:30".into(), days: Days::Weekdays };
        // Friday 13.11.2026 08:00 in Moscow: the next weekday at 7:30 is Monday.
        let friday = at("2026-11-13T08:00:00+03:00");
        assert_eq!(next_after(&weekdays, friday, moscow(), &none), Some(at("2026-11-16T07:30:00+03:00")));
        // Before 7:30 on Friday: the same day.
        assert_eq!(
            next_after(&weekdays, at("2026-11-13T07:00:00+03:00"), moscow(), &none),
            Some(at("2026-11-13T07:30:00+03:00"))
        );
        let days = When::At { at: "09:00".into(), days: Days::On(vec![2]) };
        assert_eq!(next_after(&days, friday, moscow(), &none), Some(at("2026-11-18T09:00:00+03:00")), "Wednesday");
        // A setting gives the time; without it, never.
        let set = When::At { at: "{time}".into(), days: Days::Daily };
        let six = |key: &str| (key == "time").then(|| "06:15".to_string());
        assert_eq!(next_after(&set, friday, moscow(), &six), Some(at("2026-11-14T06:15:00+03:00")));
        assert_eq!(next_after(&set, friday, moscow(), &none), None);
        // The end of the month and of the year.
        assert_eq!(
            next_after(
                &When::At { at: "00:05".into(), days: Days::Daily },
                at("2026-12-31T23:00:00+03:00"),
                moscow(),
                &none
            ),
            Some(at("2027-01-01T00:05:00+03:00"))
        );
    }

    #[test]
    fn counts_every_so_often_inside_the_window_of_the_day() {
        let water = When::Every { minutes: 120, from: "09:00".into(), to: "21:00".into() };
        assert_eq!(
            next_after(&water, at("2026-11-13T09:30:00+03:00"), moscow(), &none),
            Some(at("2026-11-13T11:00:00+03:00"))
        );
        // 21:00 is the last; after it — tomorrow's first.
        assert_eq!(
            next_after(&water, at("2026-11-13T20:00:00+03:00"), moscow(), &none),
            Some(at("2026-11-13T21:00:00+03:00"))
        );
        assert_eq!(
            next_after(&water, at("2026-11-13T21:00:00+03:00"), moscow(), &none),
            Some(at("2026-11-14T09:00:00+03:00"))
        );
        let all_day = When::Every { minutes: 30, from: "00:00".into(), to: "24:00".into() };
        assert_eq!(
            next_after(&all_day, at("2026-11-13T23:45:00+03:00"), moscow(), &none),
            Some(at("2026-11-14T00:00:00+03:00"))
        );
    }

    #[test]
    fn a_time_the_clock_skips_moves_on_and_one_it_repeats_is_the_first() {
        let berlin: Tz = "Europe/Berlin".parse().unwrap();
        // 29.03.2026: 02:00 → 03:00 in Berlin; 02:30 does not exist, so 03:00 (+02:00) it is.
        let skipped = When::At { at: "02:30".into(), days: Days::Daily };
        assert_eq!(
            next_after(&skipped, at("2026-03-29T00:00:00+01:00"), berlin, &none),
            Some(at("2026-03-29T03:00:00+02:00"))
        );
        // 25.10.2026: 03:00 → 02:00; 02:30 comes twice, the first (+02:00) is taken.
        assert_eq!(
            next_after(&skipped, at("2026-10-25T00:00:00+02:00"), berlin, &none),
            Some(at("2026-10-25T02:30:00+02:00"))
        );
    }

    #[test]
    fn reads_the_manifests_rhythms_and_says_what_is_wrong() {
        let rights = [right("call:system/schedule"), right("call:system/voice")];
        let mut problems = Vec::new();
        let brief = rhythm(
            &json!({ "id": "brief", "title": "Сводка", "at": "07:30", "days": "weekdays", "handler": "brief" }),
            "s[0]",
            &rights,
            &mut problems,
        )
        .unwrap();
        assert_eq!(brief.when, When::At { at: "07:30".into(), days: Days::Weekdays });
        let water =
            rhythm(&json!({ "id": "water", "every": "2h", "say": "Пора попить воды" }), "s[1]", &rights, &mut problems)
                .unwrap();
        assert_eq!(water.when, When::Every { minutes: 120, from: "08:00".into(), to: "22:00".into() });
        assert_eq!(water.then.say.as_deref(), Some("Пора попить воды"));
        assert!(problems.is_empty(), "{problems:?}");
        let wrong = [
            (json!({ "id": "a", "every": "1m", "handler": "f" }), "не чаще раза в 5 минут"),
            (json!({ "id": "b", "at": "25:00", "handler": "f" }), "ЧЧ:ММ"),
            (json!({ "id": "c", "at": "07:00", "every": "1h", "handler": "f" }), "ровно одно из at и every"),
            (json!({ "id": "d", "at": "07:00", "handler": "f", "say": "x" }), "ровно одно — handler"),
            (json!({ "id": "e", "at": "07:00" }), "нужен handler или готовый ответ"),
            (json!({ "id": "f", "every": "1h", "from": "22:00", "to": "08:00", "handler": "f" }), "from раньше to"),
            (json!({ "id": "g", "at": "07:00", "days": ["mon", "funday"], "handler": "f" }), "mon … sun"),
        ];
        for (item, why) in wrong {
            let mut problems = Vec::new();
            assert!(rhythm(&item, "s", &rights, &mut problems).is_none(), "{item}");
            assert!(problems.iter().any(|problem| problem.contains(why)), "{item}: {problems:?}");
        }
        // A ready `say` is speech without a request: the right voice.say first.
        let mut problems = Vec::new();
        assert!(rhythm(
            &json!({ "id": "w", "every": "1h", "say": "x" }),
            "s",
            &[right("call:system/schedule")],
            &mut problems
        )
        .is_none());
        assert!(problems[0].contains("call:system/voice"), "{problems:?}");
    }

    /// The station as the session registry gives it to the schedules: what it said, busy or not, there or not.
    #[derive(Default)]
    struct Station {
        said: Mutex<Vec<String>>,
        busy: AtomicBool,
        away: AtomicBool,
    }

    impl ScheduleStation for Station {
        fn say(&self, _device: &str, text: String) -> BoxFuture<'static, bool> {
            let there = !self.away.load(Ordering::Relaxed);
            if there {
                self.said.lock().unwrap().push(text);
            }
            Box::pin(async move { there })
        }

        fn busy(&self, _: &str) -> bool {
            self.busy.load(Ordering::Relaxed)
        }

        fn timezone(&self) -> Option<String> {
            Some("Europe/Moscow".into())
        }
    }

    const REPEAT: &str = r#"
        export function brief({ schedule }) { return { say: `Сводка: ${schedule.id}${schedule.hand ? " вручную" : ""}` }; }
        export function broken() { throw new Error("сломалось"); }
        export function both() { return { say: "Сводка готова", notify: "Сводка: всё спокойно" }; }
        export function mine() { return { say: "Пароль семь", notify: "Пароль восемь", private: true }; }
        export async function ping() { await host.bus.call("system/notify", "send", { text: "Привет из кода" }); return null; }
        export async function add({ text }) {
            const parsed = await host.bus.call("system/schedule", "parse", { text });
            if (!parsed) return "Не поняла, когда.";
            return await host.bus.call("system/schedule", "set", { ...parsed.spec, title: parsed.rest, say: `Напоминаю: ${parsed.rest}` });
        }
    "#;

    /// The gateway's services as far as the schedules go: `host.schedule.*` to the scheduler.
    #[derive(Default)]
    struct Schedules(OnceLock<Weak<Scheduler>>);

    impl crate::plugins::host_api::HostServices for Schedules {
        fn content(&self, _: &str, _: Option<String>, _: usize) -> BoxFuture<'static, Vec<Value>> {
            Box::pin(async { Vec::new() })
        }
        fn smart_home_devices(&self) -> BoxFuture<'static, Result<Value, String>> {
            Box::pin(async { Err("нет".to_string()) })
        }
        fn smart_home_act(&self, _: String, _: String, _: Option<f64>) -> BoxFuture<'static, Result<String, String>> {
            Box::pin(async { Err("нет".to_string()) })
        }
        fn weather_place(&self) -> Option<String> {
            None
        }
        fn news_feeds(&self) -> Vec<Value> {
            Vec::new()
        }
        fn schedule(&self, caller: &str, action: &str, input: Value) -> BoxFuture<'static, Result<Value, String>> {
            let answer = self
                .0
                .get()
                .and_then(Weak::upgrade)
                .ok_or("нет".to_string())
                .and_then(|s| s.code(caller, action, input));
            Box::pin(async move { answer })
        }
        fn notify(&self, caller: &str, text: String) -> BoxFuture<'static, Result<Value, String>> {
            let (scheduler, caller) = (self.0.get().and_then(Weak::upgrade), caller.to_string());
            Box::pin(async move {
                scheduler.ok_or("нет".to_string())?.notify(&caller, &text).await.map(|()| Value::Bool(true))
            })
        }
        /// Host API 2: the code's letters to `system/schedule` and `system/notify`, as the bus would carry them.
        fn bus(
            &self,
            caller: &str,
            name: &str,
            input: Value,
            _: Option<crate::bus::Trail>,
        ) -> Option<BoxFuture<'static, Result<Value, String>>> {
            assert_eq!(name, "bus.call");
            let letter = input["input"].clone();
            Some(match (input["to"].as_str(), input["handle"].as_str()) {
                (Some("system/schedule"), Some(action)) => self.schedule(caller, action, letter),
                (Some("system/notify"), Some("send")) => {
                    self.notify(caller, letter["text"].as_str().unwrap_or_default().to_string())
                }
                (to, _) => {
                    let to = to.unwrap_or_default().to_string();
                    Box::pin(async move { Err(format!("нет такого: {to}")) })
                }
            })
        }
    }

    /// The way to the owner: what it was told, and whether there is a way at all.
    #[derive(Default)]
    struct Owner {
        told: Mutex<Vec<String>>,
        nowhere: AtomicBool,
    }

    impl OwnerNotice for Owner {
        fn ready(&self) -> Result<(), String> {
            if self.nowhere.load(Ordering::Relaxed) {
                Err("некуда прислать".into())
            } else {
                Ok(())
            }
        }
        fn tell(&self, text: String) -> BoxFuture<'static, ()> {
            self.told.lock().unwrap().push(text);
            Box::pin(async {})
        }
    }

    async fn scheduler(dir: &std::path::Path) -> (Arc<Scheduler>, Arc<Station>, Arc<PluginHost>) {
        let (scheduler, station, host, _owner) = with_owner(dir).await;
        (scheduler, station, host)
    }

    async fn with_owner(dir: &std::path::Path) -> (Arc<Scheduler>, Arc<Station>, Arc<PluginHost>, Arc<Owner>) {
        let manifest = json!({
            "schema": 1, "id": "repeat", "version": "1.0.0", "title": "Повторы", "api": "^2", "runs": ["pc"],
            "permissions": ["call:system/schedule", "call:system/voice", "call:system/notify"],
            "contributes": { "schedules": [
                { "id": "water", "every": "5m", "from": "00:00", "to": "24:00", "say": "Пора попить воды" },
                { "id": "brief", "at": "07:30", "handler": "brief" },
                { "id": "broken", "at": "08:00", "handler": "broken" },
                { "id": "pills", "at": "09:00", "notify": "Пора принять таблетки" },
                { "id": "both", "at": "10:00", "handler": "both" }
            ] }
        });
        with_manifest(dir, &manifest).await
    }

    /// The scheduler with the app `repeat` of this manifest in force.
    async fn with_manifest(
        dir: &std::path::Path,
        manifest: &Value,
    ) -> (Arc<Scheduler>, Arc<Station>, Arc<PluginHost>, Arc<Owner>) {
        use crate::config::PluginsConfig;
        use crate::core::availability::Placement;
        use crate::core::events::EventBus;
        use crate::plugins::controller::PluginsDeps;
        use crate::plugins::registry::tests::write_package;
        use crate::settings::SettingsService;
        use crate::skills::media::sources::MediaSources;
        write_package(&dir.join("packages"), manifest, Some(REPEAT));
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let services = Arc::new(Schedules::default());
        let host = PluginHost::new(PluginsDeps {
            config: PluginsConfig {
                packages_dir: dir.join("packages"),
                disabled: false,
                idle_unload_s: 600,
                feed_url: None,
                catalog_dir: dir.join("packages-catalog"),
                dev_dir: dir.join("packages-dev"),
                catalog_key: None,
                reserve_mb: Some(40),
                storage_reserve_mb: Some(15),
                pressure_action: crate::plugins::budget::PressureAction::Sleep,
                bundled: false,
                schedules: true,
                node_dir: std::path::PathBuf::from("node"),
                own_node: None,
                node_mirror: None,
                mirrors: None,
            },
            db: db.clone(),
            settings: Arc::new(SettingsService::new(db.clone(), events.clone())),
            events,
            media: MediaSources::new(Vec::new()),
            placement: Arc::new(|| Placement::Pc),
            runtime: Arc::new(crate::plugins::quickjs::QuickJs),
            memory: crate::plugins::budget::fake::plenty(),
            gauge: Default::default(),
            bundled: Vec::new(),
            player: None,
            watch: None,
            home: None,
            gateway_url: "http://127.0.0.1:9".into(),
            services: Some(services.clone()),
            secrets: Arc::new(
                crate::secrets::SecretsService::new(Arc::new(crate::storage::Db::memory()), None).unwrap(),
            ),
        });
        host.enable("repeat", None).await.unwrap();
        let scheduler = Arc::new(Scheduler::new(db, Arc::downgrade(&host), Arc::new(|| true), true));
        let _ = services.0.set(Arc::downgrade(&scheduler));
        let station = Arc::new(Station::default());
        scheduler.set_station(station.clone());
        let owner = Arc::new(Owner::default());
        scheduler.set_notice(owner.clone());
        (scheduler, station, host, owner)
    }

    /// Brings jobs due `ago` ms ago.
    fn due(scheduler: &Scheduler, ids: &[&str], ago: i64) {
        let now = now_ms() as i64;
        let mut jobs = scheduler.jobs("repeat");
        for job in jobs.iter_mut().filter(|job| ids.contains(&job.id.as_str())) {
            job.next_ms = Some(now - ago);
        }
        scheduler.jobs.set("repeat", jobs);
    }

    fn job(scheduler: &Scheduler, id: &str) -> Job {
        scheduler.jobs("repeat").into_iter().find(|job| job.id == id).unwrap()
    }

    #[tokio::test]
    async fn a_rhythm_at_a_settings_time_follows_a_new_time_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = json!({
            "schema": 1, "id": "repeat", "version": "1.0.0", "title": "Повторы", "api": "^2", "runs": ["pc"],
            "permissions": ["call:system/schedule"],
            "settings": [{ "key": "time", "type": "string", "title": "Во сколько", "default": "09:00" }],
            "contributes": { "schedules": [{ "id": "offer", "at": "{time}", "handler": "brief" }] }
        });
        let (scheduler, _station, host, _owner) = with_manifest(dir.path(), &manifest).await;
        let (now, zone) = (now_ms() as i64, scheduler.zone_now());
        let at_time = |time: &'static str| {
            next_after(&job(&scheduler, "offer").when, now, zone, &|_: &str| Some(time.to_string()))
        };
        scheduler.reconcile(now, zone);
        let first = job(&scheduler, "offer");
        assert_eq!((first.keyed.as_deref(), first.next_ms), (Some("09:00"), at_time("09:00")));
        let set = |time: &str| {
            let checked = crate::plugins::controller::CheckedSettings {
                plain: vec![("time".into(), Some(json!(time)))],
                private: Vec::new(),
                lists: Vec::new(),
            };
            host.keep_settings("repeat", &checked, None).unwrap();
        };
        // A new time counts the next run again at the next tick, not after 9:00 came.
        set("21:30");
        scheduler.reconcile(now, zone);
        let moved = job(&scheduler, "offer");
        assert_eq!((moved.keyed.as_deref(), moved.next_ms), (Some("21:30"), at_time("21:30")));
        // The same time: the run stays where it was, a run due after a sleep is not moved on.
        due(&scheduler, &["offer"], 60_000);
        let waiting = job(&scheduler, "offer").next_ms;
        scheduler.reconcile(now, zone);
        assert_eq!(job(&scheduler, "offer").next_ms, waiting);
        // Another zone of the home: a run due already goes, the next ones are counted there.
        let there: Tz = "Asia/Tokyo".parse().unwrap();
        scheduler.reconcile(now, there);
        assert_eq!(job(&scheduler, "offer").next_ms, waiting);
        set("21:35");
        scheduler.reconcile(now, there);
        scheduler.reconcile(now, zone);
        assert_eq!(job(&scheduler, "offer").next_ms, at_time("21:35"));
    }

    #[test]
    fn a_job_kept_before_its_time_was_noted_takes_the_time_as_it_is() {
        let spec = ScheduleSpec {
            id: "offer".into(),
            title: "Что дальше".into(),
            when: When::At { at: "{time}".into(), days: Days::Daily },
            then: Then { handler: Some("offer".into()), say: None, notify: None },
        };
        let nine = |key: &str| (key == "time").then(|| "09:00".to_string());
        let mut kept = Job { next_ms: Some(1_000), ..Job::of(&spec) };
        assert!(!kept.time_moved(&nine), "no count: its due run stays");
        assert_eq!((kept.keyed.as_deref(), kept.next_ms), (Some("09:00"), Some(1_000)));
        assert!(kept.time_moved(&|_: &str| Some("08:30".to_string())));
        assert!(kept.time_moved(&|_: &str| None), "the time taken away");
        let mut fixed = Job::of(&ScheduleSpec { when: When::At { at: "07:30".into(), days: Days::Daily }, ..spec });
        assert!(!fixed.time_moved(&nine) && fixed.keyed.is_none(), "a fixed time never moves");
    }

    #[tokio::test]
    async fn a_hand_run_tells_the_function_a_person_asked_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, station, _host) = scheduler(dir.path()).await;
        scheduler.tick().await;
        due(&scheduler, &["brief"], 1_000);
        scheduler.tick().await;
        let next = job(&scheduler, "brief").next_ms;
        scheduler.run_now("repeat", "brief").await.unwrap();
        assert_eq!(*station.said.lock().unwrap(), ["Сводка: brief", "Сводка: brief вручную"]);
        assert_eq!(job(&scheduler, "brief").next_ms, next, "a hand run keeps the rhythm's time");
    }

    #[tokio::test]
    async fn runs_due_rhythms_says_their_words_and_waits_for_a_busy_station() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, station, host) = scheduler(dir.path()).await;
        scheduler.tick().await;
        let now = now_ms() as i64;
        assert_eq!(scheduler.jobs("repeat").len(), 5);
        assert!(scheduler.jobs("repeat").iter().all(|job| job.next_ms.is_some_and(|next| next > now)));
        // Due: the ready words are said without the plugin, the function's answer is said.
        due(&scheduler, &["water", "brief"], 1_000);
        scheduler.tick().await;
        assert_eq!(*station.said.lock().unwrap(), ["Пора попить воды", "Сводка: brief"]);
        assert!(job(&scheduler, "brief").last.unwrap().outcome.contains("сказал «Сводка: brief»"));
        assert!(job(&scheduler, "water").next_ms.is_some_and(|next| next > now), "a repeat counts on from now");
        assert!(host
            .journal("repeat")
            .iter()
            .any(|line| line.message.starts_with("brief (по расписанию): ответил за")));
        // The station is busy: the words wait, and are said when it is free.
        station.busy.store(true, Ordering::Relaxed);
        due(&scheduler, &["water"], 1_000);
        scheduler.tick().await;
        assert_eq!(station.said.lock().unwrap().len(), 2);
        assert!(job(&scheduler, "water").pending.is_some());
        station.busy.store(false, Ordering::Relaxed);
        scheduler.tick().await;
        assert_eq!(station.said.lock().unwrap().len(), 3);
        assert!(job(&scheduler, "water").pending.is_none());
        // Off: nothing runs, the jobs stay.
        scheduler.set_on(false);
        due(&scheduler, &["water"], 1_000);
        scheduler.tick().await;
        assert_eq!(station.said.lock().unwrap().len(), 3);
        assert_eq!(scheduler.jobs("repeat").len(), 5);
        // A move of the hub holds the home: nothing runs until it is let go.
        scheduler.set_on(true);
        scheduler.jobs.db().hold(true);
        due(&scheduler, &["water"], 1_000);
        scheduler.tick().await;
        assert_eq!(station.said.lock().unwrap().len(), 3, "held");
        scheduler.jobs.db().hold(false);
        scheduler.tick().await;
        assert_eq!(station.said.lock().unwrap().len(), 4, "after the hold the due job runs");
    }

    /// A schedule keeps what it will say: words marked private are neither said, nor sent, nor written anywhere.
    #[tokio::test]
    async fn words_marked_private_are_not_a_schedules() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = json!({
            "schema": 1, "id": "repeat", "version": "1.0.0", "title": "Повторы", "api": "^2", "runs": ["pc"],
            "permissions": ["call:system/schedule", "call:system/voice", "call:system/notify"],
            "contributes": { "schedules": [{ "id": "mine", "every": "1h", "handler": "mine" }] }
        });
        let (scheduler, station, host, owner) = with_manifest(dir.path(), &manifest).await;
        scheduler.tick().await;
        station.busy.store(true, Ordering::Relaxed);
        due(&scheduler, &["mine"], 1_000);
        scheduler.tick().await;
        station.busy.store(false, Ordering::Relaxed);
        scheduler.tick().await;
        assert!(station.said.lock().unwrap().is_empty() && owner.told.lock().unwrap().is_empty());
        let mine = job(&scheduler, "mine");
        assert!(mine.pending.is_none() && mine.last.unwrap().outcome.contains("private"));
        assert!(host.journal("repeat").iter().all(|line| !line.message.contains("Пароль")));
    }

    #[tokio::test]
    async fn keeps_the_fuses_too_often_late_in_a_row_and_failures_in_a_row() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, station, _host) = scheduler(dir.path()).await;
        scheduler.tick().await;
        // Twelve speeches this hour already: the thirteenth is not said.
        let now = now_ms() as i64;
        for _ in 0..SPEECHES_AN_HOUR {
            assert!(scheduler.may_speak("repeat", now));
        }
        due(&scheduler, &["water"], 1_000);
        scheduler.tick().await;
        assert!(station.said.lock().unwrap().is_empty());
        assert!(job(&scheduler, "water").last.unwrap().outcome.ends_with("не сказано: слишком часто"));
        scheduler.spoken.lock().unwrap().clear();
        // After a stop: four onces late, three said, the fourth «пропущено».
        let mut jobs = scheduler.jobs("repeat");
        for index in 0..4 {
            jobs.push(Job {
                id: format!("once-{index}"),
                manifest: false,
                when: When::Once { at_ms: now - 600_000 },
                then: Then { handler: None, say: Some(format!("Разовое {index}")), notify: None },
                next_ms: Some(now - 600_000),
                ..Job::of(&ScheduleSpec {
                    id: String::new(),
                    title: "Разовое".into(),
                    when: When::Once { at_ms: 0 },
                    then: Then { handler: None, say: None, notify: None },
                })
            });
        }
        scheduler.jobs.set("repeat", jobs);
        scheduler.tick().await;
        assert_eq!(*station.said.lock().unwrap(), ["Разовое 0", "Разовое 1", "Разовое 2"]);
        // The onces that went are gone from the list.
        assert!(scheduler.jobs("repeat").iter().all(|job| job.repeats()));
        // A function that fails five times in a row: the job pauses with the reason.
        for _ in 0..FAILURES {
            due(&scheduler, &["broken"], 1_000);
            scheduler.tick().await;
        }
        let broken = job(&scheduler, "broken");
        assert!(
            broken.paused && broken.problem.as_deref().is_some_and(|why| why.contains("5 ошибок подряд")),
            "{broken:?}"
        );
        // A computer that only helps a station runs nothing.
        let helper = Scheduler::new(Arc::new(Db::memory()), Weak::new(), Arc::new(|| false), true);
        helper.tick().await;
        assert!(helper.jobs("repeat").is_empty());
    }

    #[test]
    fn reads_when_in_russian_as_the_reminders_do() {
        let now = at("2026-11-13T08:00:00+03:00");
        let spec = |text: &str| parse(text, now, moscow());
        assert_eq!(
            spec("каждый день в девять пить таблетки"),
            Some(json!({ "spec": { "at": "09:00", "days": "daily" }, "rest": "пить таблетки" }))
        );
        assert_eq!(
            spec("по будням в 7:30 утреннюю сводку"),
            Some(json!({ "spec": { "at": "07:30", "days": "weekdays" }, "rest": "утреннюю сводку" }))
        );
        assert_eq!(spec("каждые 2 часа пить воду"), Some(json!({ "spec": { "every": "120m" }, "rest": "пить воду" })));
        assert_eq!(spec("каждый час размяться"), Some(json!({ "spec": { "every": "60m" }, "rest": "размяться" })));
        assert_eq!(
            spec("через 10 минут выключить чайник"),
            Some(json!({ "spec": { "once": "2026-11-13T08:10" }, "rest": "выключить чайник" }))
        );
        assert_eq!(spec("привет"), None);
    }

    /// Check 19.11: a widget put on the desk at night showed «0 recent tracks» and «Bitcoin» loading — its card reads
    /// `kv`, and the rhythm that fills it waited for 08:00. A data rhythm (every, by a function) runs once as soon as the
    /// app is in force, quietly; a rhythm at a time of day waits for it; a restart or a second tick runs nothing again.
    #[tokio::test]
    async fn an_app_just_in_force_fills_its_data_at_once_and_quietly() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = json!({
            "schema": 1, "id": "rates", "version": "1.0.0", "title": "Курсы", "api": "^2", "runs": ["pc"],
            "permissions": ["call:system/schedule", "call:system/voice", "call:system/notify"],
            "contributes": { "schedules": [
                // The default window, 08:00–22:00: at night its first time is the morning.
                { "id": "refresh", "every": "60m", "handler": "refresh" },
                { "id": "morning", "at": "07:30", "handler": "morning" }
            ] }
        });
        let code = r#"
            export function refresh() {
                host.kv.set("rates", { btc: 63155 });
                return { say: "Курс обновлён", notify: "Курс обновлён" };
            }
            export function morning() { return { say: "Доброе утро" }; }
            export function read() { return host.kv.get("rates") ?? null; }
        "#;
        crate::plugins::registry::tests::write_package(&dir.path().join("packages"), &manifest, Some(code));
        let (scheduler, station, host, owner) = with_owner(dir.path()).await;
        host.enable("rates", None).await.unwrap();
        let before = now_ms() as i64;
        scheduler.tick().await;
        let jobs = scheduler.jobs("rates");
        let refresh = jobs.iter().find(|job| job.id == "refresh").unwrap();
        let morning = jobs.iter().find(|job| job.id == "morning").unwrap();
        // The data is there at once, nothing said or sent, and it counts on from now.
        let data = host.call("rates", "read", json!({}), CallKind::Tool).await.unwrap();
        assert_eq!(data, json!({ "btc": 63155 }));
        assert!(station.said.lock().unwrap().is_empty(), "the first run says nothing");
        assert!(owner.told.lock().unwrap().is_empty(), "the first run sends nothing");
        let last = refresh.last.clone().unwrap();
        assert!(last.outcome.starts_with("первый прогон после установки"), "{last:?}");
        assert!(!refresh.warm && refresh.next_ms.is_some_and(|next| next > before), "{refresh:?}");
        // A time of day waits for its time; the other app's rhythms too.
        assert!(morning.last.is_none() && !morning.warm, "{morning:?}");
        assert!(scheduler.jobs("repeat").iter().all(|job| job.last.is_none() && !job.warm));
        // Another tick: not again.
        scheduler.tick().await;
        assert_eq!(scheduler.jobs("rates").iter().find(|job| job.id == "refresh").unwrap().last, Some(last.clone()));
        // The home speaks another language now: the data is taken again at once, as quietly; a time of day waits on.
        host.settings().set(&crate::settings::definitions::LANGUAGE, &"de".to_string(), None).unwrap();
        scheduler.tick().await;
        let again = scheduler.jobs("rates").iter().find(|job| job.id == "refresh").unwrap().last.clone().unwrap();
        assert!(again.at_ms >= last.at_ms && again.outcome.starts_with("первый прогон"), "{again:?}");
        assert_ne!(again, last);
        assert!(station.said.lock().unwrap().is_empty() && owner.told.lock().unwrap().is_empty());
        assert!(scheduler.jobs("rates").iter().find(|job| job.id == "morning").unwrap().last.is_none());
        scheduler.tick().await;
        let last = scheduler.jobs("rates").iter().find(|job| job.id == "refresh").unwrap().last.clone();
        assert_eq!(last, Some(again), "once a change");
        // Kept as it was: a restart is not an install.
        assert!(!serde_json::to_string(&scheduler.jobs("rates")).unwrap().contains("warm"));
        // A version that brings a new data rhythm: that one runs at once, the one known already does not.
        let job = Job::first(&ScheduleSpec {
            id: "news".into(),
            title: "Новости".into(),
            when: When::Every { minutes: 30, from: "08:00".into(), to: "22:00".into() },
            then: Then { handler: Some("refresh".into()), say: None, notify: None },
        });
        assert!(job.warm);
        let ready = Job::first(&ScheduleSpec {
            id: "water".into(),
            title: "Вода".into(),
            when: When::Every { minutes: 30, from: "08:00".into(), to: "22:00".into() },
            then: Then { handler: None, say: Some("Пора попить воды".into()), notify: None },
        });
        assert!(!ready.warm, "a ready answer has no data to fill");
    }

    /// Stage 5 of docs/plans/always-on.md: the jobs are rows of the clock. Its list shows them with who set them, its
    /// tick writes no event for them (their own rules run them), and «Выключить», «Удалить» go through the scheduler: a
    /// rhythm of the manifest only pauses, a task of the code goes.
    #[tokio::test]
    async fn the_jobs_are_rows_of_the_clock_and_its_list_pauses_them_through_the_scheduler() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, _station, _host) = scheduler(dir.path()).await;
        scheduler.tick().await;
        let db = scheduler.jobs.db().clone();
        let inbox = crate::inbox::Inbox::new(db.clone(), false);
        let clock = crate::clock::Clock::new(db, inbox.clone(), Arc::new(moscow), Arc::new(|| true));
        let rider: Arc<dyn Rider> = scheduler.clone();
        clock.ride(&rider);
        let views = clock.views();
        assert_eq!(views.len(), 5, "{views:?}");
        assert!(views.iter().all(|view| view.by == "app" && view.owner == "app-repeat"));
        let water = views.iter().find(|view| view.task == "Пора попить воды").unwrap().id.clone();
        // Due by the clock's own reading: still not its to run.
        due(&scheduler, &["water", "brief"], 1_000);
        assert_eq!(clock.tick(now_ms()), 0);
        assert!(inbox.ready_keys(now_ms()).is_empty(), "no event for an app's rhythm");
        // «Выключить»: paused in the scheduler, and the row says so.
        assert!(!clock.switch_any(&water, false).unwrap().enabled);
        assert!(job(&scheduler, "water").paused);
        assert!(clock.switch_any(&water, true).unwrap().enabled && !job(&scheduler, "water").paused);
        assert!(clock.remove_any(&water).unwrap_err().contains("можно выключить"));
        // A task the code set goes.
        scheduler.code("repeat", "set", json!({ "id": "vitamins", "at": "09:00", "say": "Таблетки" })).unwrap();
        let vitamins = clock.views().into_iter().find(|view| view.task == "Таблетки").unwrap().id;
        assert_eq!(clock.remove_any(&vitamins), Ok(true));
        assert!(scheduler.jobs("repeat").iter().all(|job| job.id != "vitamins"));
        // Ridden, it has no loop of its own, and `soon` asks the clock.
        scheduler.soon();
        assert!(scheduler.start().await.is_ok());
    }

    #[tokio::test]
    async fn the_code_sets_lists_and_cancels_its_tasks_within_the_fuses() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, station, host) = scheduler(dir.path()).await;
        scheduler.tick().await;
        // The plugin's own code: «через 10 минут выключить чайник» read and set, through host.call.
        let set = host
            .call("repeat", "add", json!({ "text": "через 10 минут выключить чайник" }), CallKind::Tool)
            .await
            .unwrap();
        let id = set["id"].as_str().unwrap().to_string();
        assert!(set["next"].as_str().is_some_and(|next| next.ends_with("+03:00")), "{set}");
        let task = job(&scheduler, &id);
        assert!(!task.manifest && matches!(task.when, When::Once { .. }));
        assert_eq!(task.then.say.as_deref(), Some("Напоминаю: выключить чайник"));
        // Due: said, and gone from the list.
        due(&scheduler, &[id.as_str()], 1_000);
        scheduler.tick().await;
        assert_eq!(*station.said.lock().unwrap(), ["Напоминаю: выключить чайник"]);
        assert!(scheduler.jobs("repeat").iter().all(|job| job.id != id));
        // The fuses: sooner than a minute is the turn timer's; a rhythm of the manifest is a person's to pause.
        let code = |action: &str, input: Value| scheduler.code("repeat", action, input);
        let soon = code("set", json!({ "after": 30, "say": "x" })).unwrap_err();
        assert!(soon.contains("таймер хода"), "{soon}");
        assert!(code("set", json!({ "id": "water", "after": 600, "say": "x" }))
            .unwrap_err()
            .contains("ритм манифеста"));
        assert!(code("cancel", json!({ "id": "water" })).unwrap_err().contains("ритм манифеста"));
        assert!(code("set", json!({ "every": "1m", "say": "x" })).unwrap_err().contains("не чаще раза в 5 минут"));
        // The same id replaces; cancel takes it away.
        code("set", json!({ "id": "vitamins", "at": "09:00", "say": "Таблетки" })).unwrap();
        code("set", json!({ "id": "vitamins", "at": "10:00", "say": "Таблетки" })).unwrap();
        let listed = code("list", json!({})).unwrap();
        let pills: Vec<&Value> = listed.as_array().unwrap().iter().filter(|job| job["id"] == "vitamins").collect();
        assert_eq!((pills.len(), &pills[0]["spec"]["at"], &pills[0]["source"]), (1, &json!("10:00"), &json!("code")));
        assert_eq!(code("cancel", json!({ "id": "vitamins" })).unwrap(), json!(true));
        assert_eq!(code("cancel", json!({ "id": "vitamins" })).unwrap(), json!(false));
        // 50 tasks at most; 60 sets an hour at most.
        for index in 0..MAX_TASKS {
            code("set", json!({ "id": format!("t-{index}"), "after": 3600, "say": "x" })).unwrap();
        }
        assert!(code("set", json!({ "id": "one-more", "after": 3600, "say": "x" }))
            .unwrap_err()
            .contains("больше 50 задач"));
        let mut refused = None;
        for index in 0..SETS_AN_HOUR {
            if let Err(why) = code("set", json!({ "id": format!("t-{index}"), "after": 3600, "say": "x" })) {
                refused = Some(why);
                break;
            }
        }
        assert!(refused.is_some_and(|why| why.contains("больше 60 в час")));
    }

    #[tokio::test]
    async fn sends_the_owner_its_messages_by_the_plugins_name_and_within_the_fuses() {
        let dir = tempfile::tempdir().unwrap();
        let (scheduler, station, host, owner) = with_owner(dir.path()).await;
        scheduler.tick().await;
        // A ready message, and a function's speech with a message.
        due(&scheduler, &["pills", "both"], 1_000);
        scheduler.tick().await;
        assert_eq!(*owner.told.lock().unwrap(), ["Повторы: Пора принять таблетки", "Повторы: Сводка: всё спокойно"]);
        assert_eq!(*station.said.lock().unwrap(), ["Сводка готова"]);
        assert!(job(&scheduler, "both").last.unwrap().outcome.contains("прислал «Сводка: всё спокойно»"));
        // The plugin's own code: host.notify.
        host.call("repeat", "ping", json!({}), CallKind::Tool).await.unwrap();
        assert_eq!(owner.told.lock().unwrap().last().unwrap(), "Повторы: Привет из кода");
        // No way to the owner: said why, nothing sent.
        owner.nowhere.store(true, Ordering::Relaxed);
        due(&scheduler, &["pills"], 1_000);
        scheduler.tick().await;
        assert!(job(&scheduler, "pills").last.unwrap().outcome.contains("не прислано: некуда прислать"));
        owner.nowhere.store(false, Ordering::Relaxed);
        // 20 an hour at most: three went already.
        for _ in 0..17 {
            scheduler.notify("repeat", "ещё").await.unwrap();
        }
        assert!(scheduler.notify("repeat", "ещё").await.unwrap_err().contains("не больше 20 сообщений в час"));
        // A ready message without the right is a problem of the manifest.
        let mut problems = Vec::new();
        let item = json!({ "id": "n", "at": "09:00", "notify": "x" });
        assert!(rhythm(&item, "s", &[right("call:system/schedule")], &mut problems).is_none());
        assert!(problems[0].contains("call:system/notify"), "{problems:?}");
    }
}
