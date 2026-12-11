//! Our timers. On a station the station keeps and rings them (timer_set_directive, field 15 as Yandex sends it); we
//! keep a copy per device for "how much is left", cancel and stop. Every command is in the shape we saw Yandex send
//! (relay journals, 31.10 and 02.11); cancel stays Yandex's while it is on the route, as it was before. A timer may
//! have a name — «поставь таймер на чай на пять минут» — for the panel's widget (docs/plans/desk.md, stage 2); the
//! station does not know it.
//!
//! The computer has no clock of its own for them (stage 6 of docs/plans/agent-first-decisions.md, the owner's decision
//! of 09.12): there the gateway keeps them and rings them itself (`kept`). The same words set, list, pause, resume and
//! cancel them, one by its name or all; the scheduler (`start`, `tick`) rings one at its time through the `Ringer` —
//! the computer's voice channel — with a line in the timer's language, until «стоп», the pill's button or ten minutes
//! (`RINGING_MS`). One that came due while the gateway was down rings at start when it is less than that late; an older
//! one is dropped without a word. Each step is an event of the course (rule 4): `timer.set`, `timer.rung`,
//! `timer.stopped`, `timer.cancelled`, `timer.missed`; the set, the cancel and the stop of a station's timers too,
//! where our skill does them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::{Principal, PrincipalKind};
use crate::course::{self, kinds, Event, How};
use crate::ear::command::new_timer_id;
use crate::ear::state::DeviceState;
use crate::ear::{Command, TimerSpec};
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::js;
use crate::skills::skill::{ContinuationRequest, ExecutionContext, Outcome, OwnSkill};
use crate::skills::text::parse_duration;
use crate::storage::StateStore;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredTimer {
    pub id: String,
    /// Unix seconds.
    pub start: u64,
    pub seconds: u64,
    /// Seconds left when paused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<u64>,
    /// What it is for, as said: «чай», «стирка».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The language it was set in: the line said when it rings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The course of the phrase that set it: what becomes of it later goes there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<String>,
    /// Unix ms when it began to ring (a timer the gateway keeps): `RINGING_MS` later it stops by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rang_at: Option<u64>,
}

/// A timer as the panel shows it: ours (with its name), the station's own, or one the gateway keeps on the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Seconds in all.
    pub seconds: u64,
    /// Seconds left now.
    pub left: u64,
    pub paused: bool,
    /// Unix ms when it rings (a paused one: if resumed now; a ringing one: when it came due).
    pub ends_at: u64,
    /// `own` — set through us, `station` — the station's own (Yandex set it), `computer` — the gateway keeps and
    /// rings it on the computer.
    pub source: &'static str,
    /// It rings now: a timer the gateway keeps, until it is stopped.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ringing: bool,
}

/// Rings the timers the gateway keeps (`kept`): the computer's voice channel, once it stands on the app's sound.
pub trait Ringer: Send + Sync {
    /// The device's timers now, the ringing ones marked: what the pill shows; the ring sounds while one rings.
    fn timers(&self, device: &str, timers: Vec<TimerView>);
    /// A timer came due just now: its line is said once (`line`, in the timer's language).
    fn rang(&self, device: &str, timer: &TimerView, line: &str);
}

/// The devices whose timers the gateway keeps and rings itself: the computer, which has no clock of its own for them.
pub fn kept(device: &str) -> bool {
    device == crate::core::origin::COMPUTER
}

/// How a ringing timer stopped: the course's `by`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// «Стоп», «хватит» said while it rang.
    Voice,
    /// The pill's or «Сейчас»'s button.
    Button,
    /// Rang `RINGING_MS` without a stop.
    Cap,
}

impl Stop {
    fn as_str(self) -> &'static str {
        match self {
            Stop::Voice => "voice",
            Stop::Button => "button",
            Stop::Cap => "cap",
        }
    }
}

/// A timer rings until stopped; after this long without a stop we take it for rung out (the one the gateway keeps
/// stops ringing then).
pub const RINGING_MS: u64 = 10 * 60_000;
/// A state the station took this soon after one of our timers was set may not list it yet: the request that set it
/// carried the state from before, and a state is stamped when its request is routed — after recognition, seconds
/// after the station took it.
const LISTED_AFTER_MS: u64 = 10_000;
/// How long "На сколько поставить таймер?" waits for the answer.
const ASK_MS: u64 = 30_000;
/// The scheduler looks again at least this often, whatever it waits for.
const LOOK_MS: u64 = 60_000;

/// When it rings, in ms, wide enough for any duration said: the quick rule takes any number of hours, and the TS
/// counted in floating point. In u64 a long one overflowed: a panic, or a timer wrapped into one that rings at once.
fn due_at(timer: &StoredTimer) -> i128 {
    (i128::from(timer.start) + i128::from(timer.seconds)) * 1000
}

/// A duration as said in a language; one past i64 (a saturated one) as i64's largest rather than wrapped to a
/// negative. `after`: the forms after «на» («на 1 минуту»).
fn say_seconds(language: &str, seconds: u64, after: bool) -> String {
    commands::say_duration(language, i64::try_from(seconds).unwrap_or(i64::MAX), after)
}

/// Who did it, as the course names them: a person, an agent's key, the household's voice, the hub.
fn who_of(speaker: Option<&Principal>) -> String {
    match speaker.map(|principal| (principal.kind, principal.id.as_str())) {
        Some((PrincipalKind::User, id)) => course::person(id),
        Some((PrincipalKind::ApiKey, id)) => course::agent(id),
        Some((PrincipalKind::System, _)) => course::DUOWAVE.to_string(),
        _ => course::HOUSEHOLD.to_string(),
    }
}

/// The name a call gives, as the timers keep names: trimmed, 40 letters at most.
fn name_of(intent: &Intent) -> Option<String> {
    intent
        .params
        .get("name")
        .and_then(|name| name.as_str())
        .map(|name| name.trim().chars().take(40).collect::<String>())
        .filter(|name| !name.is_empty())
}

/// The timers a name means: those whose name has it, or is in it («чай» and «на чай»); none — no timer is so named.
fn named(timers: &[StoredTimer], name: &str) -> Vec<StoredTimer> {
    let wanted = name.to_lowercase();
    timers
        .iter()
        .filter(|timer| {
            timer
                .name
                .as_deref()
                .map(str::to_lowercase)
                .is_some_and(|own| own.contains(&wanted) || wanted.contains(&own))
        })
        .cloned()
        .collect()
}

/// The line said when a timer rings, in its language: «Таймер на 3 минуты: время вышло.», «Таймер «чай»: время вышло.».
pub fn rang_line(timer: &StoredTimer) -> String {
    let language = timer
        .language
        .clone()
        .or_else(crate::locale::text::household_now)
        .unwrap_or_else(|| crate::locale::FALLBACK.to_string());
    match &timer.name {
        Some(name) => commands::say(&language, "timers.rang_named", &[("name", name)]),
        None => commands::say(&language, "timers.rang", &[("duration", &say_seconds(&language, timer.seconds, true))]),
    }
}

pub struct TimersSkill {
    store: StateStore<StoredTimer>,
    /// «Поставь таймер на чай»: the name waits for «на сколько» (device → name, until).
    pending: Mutex<HashMap<String, (String, u64)>>,
    /// Who rings the timers the gateway keeps: the computer's voice channel, once it stands.
    ringer: RwLock<Option<Arc<dyn Ringer>>>,
    /// The panel hears that the timers the gateway keeps changed: «Сейчас» and the desk's widget read them again.
    events: Option<EventBus>,
    /// Wakes the scheduler: a timer the gateway keeps was set, paused, resumed, stopped or cancelled.
    wake: Arc<Notify>,
    stop: CancellationToken,
}

impl TimersSkill {
    pub fn new(store: StateStore<StoredTimer>) -> TimersSkill {
        TimersSkill {
            store,
            pending: Mutex::new(HashMap::new()),
            ringer: RwLock::new(None),
            events: None,
            wake: Arc::new(Notify::new()),
            stop: CancellationToken::new(),
        }
    }

    /// The bus the panel hears the changes of the timers the gateway keeps on.
    pub fn with_events(mut self, events: EventBus) -> TimersSkill {
        self.events = Some(events);
        self
    }

    /// Who rings the timers the gateway keeps: the computer's voice channel. It is shown them at once, and a timer
    /// that came due before it stood rings now.
    pub fn attach_ringer(&self, ringer: Arc<dyn Ringer>) {
        *self.ringer.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(ringer.clone());
        let device = crate::core::origin::COMPUTER;
        ringer.timers(device, self.views(device, None, crate::utils::time::now_ms()));
        self.wake.notify_one();
    }

    /// Something rings the timers the gateway keeps: the computer declares its timers then (`ear::hands::computer`).
    pub fn rings(&self) -> bool {
        self.ringer().is_some()
    }

    fn ringer(&self) -> Option<Arc<dyn Ringer>> {
        self.ringer.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The scheduler of the timers the gateway keeps: a step now (a timer due while it was down rings or is dropped),
    /// then at the next time something is due, or when a timer changed, until `stop`. Inside the runtime.
    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let timers = Arc::downgrade(self);
        let (stop, wake) = (self.stop.clone(), self.wake.clone());
        tokio::spawn(async move {
            loop {
                let wait = {
                    let Some(timers) = timers.upgrade() else { break };
                    timers.tick(crate::utils::time::now_ms());
                    timers.next(crate::utils::time::now_ms())
                };
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = wake.notified() => {}
                    _ = tokio::time::sleep(wait) => {}
                }
            }
        })
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// One step of the scheduler at `now` (unix ms), for the timers the gateway keeps: one that came due rings — once
    /// something rings it, and not later than `RINGING_MS` after its time, else it is dropped without a word —, one
    /// that rang `RINGING_MS` stops by itself.
    pub fn tick(&self, now: u64) {
        let ringer = self.ringer();
        for device in self.store.devices().into_iter().filter(|device| kept(device)) {
            let mut left = Vec::new();
            let mut rang = Vec::new();
            let mut changed = false;
            for mut timer in self.store.get(&device) {
                let due = due_at(&timer);
                if timer.paused_at.is_some() || due > i128::from(now) {
                    left.push(timer);
                    continue;
                }
                let late = u64::try_from(i128::from(now) - due).unwrap_or(u64::MAX);
                match timer.rang_at {
                    Some(at) if now.saturating_sub(at) >= RINGING_MS => {
                        self.stopped(&device, &timer, Stop::Cap, course::DUOWAVE.to_string(), now);
                        changed = true;
                    }
                    Some(_) => left.push(timer),
                    None if late >= RINGING_MS => {
                        let event = self.event(
                            &device,
                            timer.course.as_deref(),
                            kinds::TIMER_MISSED,
                            course::DUOWAVE,
                            How::Seen,
                        );
                        self.put(event.data(json!({
                            "device": device,
                            "timer": timer.id,
                            "seconds": timer.seconds,
                            "name": timer.name,
                            "late_ms": late,
                        })));
                        tracing::info!(target: "skills", "{device}: timer {} came due {late} ms ago, too late to ring", timer.id);
                        self.ended_line(&timer.id, "missed", now);
                        changed = true;
                    }
                    // Nothing rings it yet (the gateway is starting): it waits, at most `RINGING_MS` after its time.
                    None if ringer.is_none() => left.push(timer),
                    None => {
                        timer.rang_at = Some(now);
                        let event =
                            self.event(&device, timer.course.as_deref(), kinds::TIMER_RUNG, course::DUOWAVE, How::Seen);
                        self.put(event.data(json!({
                            "device": device,
                            "timer": timer.id,
                            "seconds": timer.seconds,
                            "name": timer.name,
                            "late_ms": late,
                        })));
                        self.ended_line(&timer.id, "rang", now);
                        rang.push(timer.clone());
                        left.push(timer);
                        changed = true;
                    }
                }
            }
            if !changed {
                continue;
            }
            self.store.set(&device, left);
            self.changed(&device, now);
            if let Some(ringer) = &ringer {
                let views = self.views(&device, None, now);
                for timer in &rang {
                    if let Some(view) = views.iter().find(|view| view.id == timer.id) {
                        ringer.rang(&device, view, &rang_line(timer));
                    }
                }
            }
        }
    }

    /// How long the scheduler may sleep after `now`: till the next timer the gateway keeps comes due or stops ringing.
    pub fn next(&self, now: u64) -> Duration {
        let ringer = self.rings();
        let mut soonest = LOOK_MS;
        for device in self.store.devices().into_iter().filter(|device| kept(device)) {
            for timer in self.store.get(&device).iter().filter(|timer| timer.paused_at.is_none()) {
                let due = due_at(timer);
                let at = match timer.rang_at {
                    Some(at) => i128::from(at) + i128::from(RINGING_MS),
                    // Due, and nothing rings it yet: it is dropped once too late, unless the ringer comes first.
                    None if due <= i128::from(now) && !ringer => due + i128::from(RINGING_MS),
                    None => due,
                };
                let wait = u64::try_from((at - i128::from(now)).max(0)).unwrap_or(u64::MAX);
                soonest = soonest.min(wait);
            }
        }
        Duration::from_millis(soonest.max(20))
    }

    /// The timers of a device for the panel: ours with their names, then the station's own ones it reported (in
    /// `state`, taken at `observed`), counted down to `now` (unix ms). One of ours the station's list left out since
    /// it was set is gone: cancelled through Yandex (cancel stays Yandex's while it is on the route) or on the
    /// station itself — only the station keeps and rings them. The computer's are the gateway's own: going, paused
    /// and ringing (`kept`).
    pub fn views(&self, device: &str, state: Option<(&DeviceState, u64)>, now: u64) -> Vec<TimerView> {
        if kept(device) {
            return self.kept_views(device, now);
        }
        // The timers the station listed, when its alarm capability reported (an empty list says none, not «unknown»).
        let listed = state.filter(|(state, _)| state.alarms.is_some());
        let mut views: Vec<TimerView> = self
            .active(device, now)
            .into_iter()
            .filter(|timer| {
                listed.is_none_or(|(state, observed)| {
                    observed <= timer.start.saturating_mul(1000).saturating_add(LISTED_AFTER_MS)
                        || state.timer_ids.contains(&timer.id)
                })
            })
            .map(|timer| {
                // Any length said is counted (`due_at`): what is left, and when it rings, stop at u64's end.
                let left = match timer.paused_at {
                    Some(left) => left,
                    None => u64::try_from((due_at(&timer) - i128::from(now)).max(0) / 1000).unwrap_or(u64::MAX),
                };
                TimerView {
                    ends_at: now.saturating_add(left.saturating_mul(1000)),
                    id: timer.id,
                    name: timer.name,
                    seconds: timer.seconds,
                    left,
                    paused: timer.paused_at.is_some(),
                    source: "own",
                    ringing: false,
                }
            })
            .collect();
        if let Some((state, observed)) = state {
            for timer in &state.timers {
                if views.iter().any(|view| view.id == timer.id) {
                    continue;
                }
                let seconds = timer.duration.unwrap_or(0).max(0) as u64;
                let reported = timer.remaining.unwrap_or(seconds as i64).max(0) as u64;
                let passed = if timer.paused { 0 } else { now.saturating_sub(observed) / 1000 };
                let left = reported.saturating_sub(passed);
                if left == 0 && !timer.paused {
                    continue;
                }
                views.push(TimerView {
                    id: timer.id.clone(),
                    name: None,
                    seconds,
                    left,
                    paused: timer.paused,
                    ends_at: now.saturating_add(left.saturating_mul(1000)),
                    source: "station",
                    ringing: false,
                });
            }
        }
        views.sort_by_key(|view| (view.paused, view.left));
        views
    }

    /// The timers the gateway keeps on a device, as the pill and the panel show them: the ringing ones first, then
    /// those going, soonest first, then the paused ones.
    fn kept_views(&self, device: &str, now: u64) -> Vec<TimerView> {
        let mut views: Vec<TimerView> = self
            .store
            .get(device)
            .into_iter()
            .filter_map(|timer| {
                let due = due_at(&timer);
                let ringing =
                    timer.paused_at.is_none() && timer.rang_at.is_some_and(|at| now.saturating_sub(at) < RINGING_MS);
                let going = timer.paused_at.is_none() && due > i128::from(now);
                if !(ringing || going || timer.paused_at.is_some()) {
                    // Due, and not ringing yet (nothing rings it) or any more: nothing to show.
                    return None;
                }
                let left = match timer.paused_at {
                    Some(left) => left,
                    None => u64::try_from((due - i128::from(now)).max(0)).unwrap_or(u64::MAX).div_ceil(1000),
                };
                let ends_at = match timer.paused_at {
                    Some(left) => now.saturating_add(left.saturating_mul(1000)),
                    None => u64::try_from(due).unwrap_or(u64::MAX),
                };
                Some(TimerView {
                    id: timer.id,
                    name: timer.name,
                    seconds: timer.seconds,
                    left,
                    paused: timer.paused_at.is_some(),
                    ends_at,
                    source: "computer",
                    ringing,
                })
            })
            .collect();
        views.sort_by_key(|view| (!view.ringing, view.paused, view.ends_at));
        views
    }

    /// A name said for a timer whose length is still to come; taken once.
    fn take_pending(&self, device: &str, now: u64) -> Option<String> {
        let mut pending = self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.remove(device).filter(|(_, until)| *until >= now).map(|(name, _)| name)
    }

    /// Our timers that ring now: on a station, those due and not stopped — when it reports its timers, only those it
    /// still lists; on the computer, those the scheduler rings.
    pub fn ringing(&self, device: &str, state: Option<&DeviceState>, now: u64) -> Vec<String> {
        if kept(device) {
            return self
                .store
                .get(device)
                .into_iter()
                .filter(|timer| {
                    timer.paused_at.is_none() && timer.rang_at.is_some_and(|at| now.saturating_sub(at) < RINGING_MS)
                })
                .map(|timer| timer.id)
                .collect();
        }
        let timers = self.timers(device, now);
        let now = i128::from(now);
        timers
            .into_iter()
            .filter(|timer| {
                timer.paused_at.is_none() && due_at(timer) <= now && now - due_at(timer) < i128::from(RINGING_MS)
            })
            .filter(|timer| state.is_none_or(|state| state.timer_ids.is_empty() || state.timer_ids.contains(&timer.id)))
            .map(|timer| timer.id)
            .collect()
    }

    pub fn knows(&self, device: &str, timer_id: &str) -> bool {
        self.store.get(device).iter().any(|timer| timer.id == timer_id)
    }

    /// Timers still counting down (or paused).
    pub fn active(&self, device: &str, now: u64) -> Vec<StoredTimer> {
        self.timers(device, now)
            .into_iter()
            .filter(|timer| timer.paused_at.is_some() || due_at(timer) > i128::from(now))
            .collect()
    }

    /// The devices with timers of ours still counting down or paused: kept on disk, they outlive a restart.
    pub fn devices(&self, now: u64) -> Vec<String> {
        self.store.devices().into_iter().filter(|device| !self.active(device, now).is_empty()).collect()
    }

    /// The pill's or «Сейчас»'s «Стоп»: what rings on the device stops. How many stopped.
    pub fn hush(&self, device: &str, speaker: Option<&Principal>, now: u64) -> usize {
        let ids = self.ringing(device, None, now);
        self.stop_these(device, &ids, Stop::Button, who_of(speaker), now);
        ids.len()
    }

    /// «Сейчас»'s «Стоп» of one ringing timer: false — it does not ring (any more).
    pub fn stop_one(&self, device: &str, id: &str, speaker: Option<&Principal>, now: u64) -> bool {
        if !self.ringing(device, None, now).iter().any(|ringing| ringing == id) {
            return false;
        }
        self.stop_these(device, &[id.to_string()], Stop::Button, who_of(speaker), now);
        true
    }

    /// «Сейчас»'s «Отменить» of one timer the gateway keeps: false — no such timer going.
    pub fn cancel_one(&self, device: &str, id: &str, speaker: Option<&Principal>, now: u64) -> bool {
        let Some(timer) = self.active(device, now).into_iter().find(|timer| timer.id == id) else { return false };
        self.cancel_these(device, &[timer], "button", who_of(speaker), now);
        true
    }

    /// The ringing timers `ids` stop: gone from the store, `timer.stopped` in each one's course, the pill told.
    fn stop_these(&self, device: &str, ids: &[String], by: Stop, who: String, now: u64) {
        if ids.is_empty() {
            return;
        }
        let (stopped, left): (Vec<StoredTimer>, Vec<StoredTimer>) =
            self.store.get(device).into_iter().partition(|timer| ids.contains(&timer.id));
        self.store.set(device, left);
        for timer in &stopped {
            self.stopped(device, timer, by, who.clone(), now);
        }
        if kept(device) {
            self.changed(device, now);
        }
    }

    /// `timer.stopped` of one timer.
    fn stopped(&self, device: &str, timer: &StoredTimer, by: Stop, who: String, now: u64) {
        let how = if by == Stop::Cap { How::Seen } else { How::Said };
        let rang_ms = timer.rang_at.map(|at| now.saturating_sub(at));
        tracing::info!(target: "skills", "{device}: timer {} stopped ({})", timer.id, by.as_str());
        let event = self.event(device, timer.course.as_deref(), kinds::TIMER_STOPPED, who, how);
        self.put(event.data(json!({ "device": device, "timer": timer.id, "by": by.as_str(), "rang_ms": rang_ms })));
    }

    /// The timers cancelled before they rang: gone from the store, `timer.cancelled` in the course, the pill told.
    fn cancel_these(&self, device: &str, timers: &[StoredTimer], by: &str, who: String, now: u64) {
        let ids: Vec<&str> = timers.iter().map(|timer| timer.id.as_str()).collect();
        self.store.set(
            device,
            self.store.get(device).into_iter().filter(|timer| !ids.contains(&timer.id.as_str())).collect(),
        );
        let course = timers.iter().find_map(|timer| timer.course.clone());
        let event = self.event(device, course.as_deref(), kinds::TIMER_CANCELLED, who, How::Said);
        self.put(event.data(json!({ "device": device, "timers": ids, "by": by, "kept": kept(device) })));
        if kept(device) {
            for id in &ids {
                self.ended_line(id, "cancelled", now);
            }
            self.changed(device, now);
        }
    }

    /// A timer the gateway keeps is gone or rings: its line in the chat keeps how it ended (§4.4 of
    /// docs/plans/landing-chat-tasks.md), so the chat never reads the course for it; the chats it stands in redraw.
    fn ended_line(&self, timer: &str, end: &str, now: u64) {
        let threads = match crate::talk::threads::end_timer_line(self.store.db(), timer, end, now) {
            Ok(threads) => threads,
            Err(error) => {
                tracing::warn!(target: "skills", "timer {timer}: its line in the chat kept no end: {error}");
                return;
            }
        };
        if let Some(events) = &self.events {
            for thread in threads {
                events.emit(GatewayEvent::TalkChanged { thread });
            }
        }
    }

    /// A timer the gateway keeps changed: the scheduler wakes, the ringer shows the timers, the panel reads
    /// «Сейчас» again.
    fn changed(&self, device: &str, now: u64) {
        self.wake.notify_one();
        if let Some(ringer) = self.ringer() {
            ringer.timers(device, self.views(device, None, now));
        }
        if let Some(events) = &self.events {
            events.emit(GatewayEvent::ClientNow { why: "timer".into() });
        }
    }

    /// An event of the course about a device's timer: in `course` when the timer keeps one, else in the device's.
    fn event(&self, device: &str, course: Option<&str>, kind: &'static str, who: impl Into<String>, how: How) -> Event {
        let course = course
            .map(str::to_string)
            .or_else(|| self.store.db().course().now_of(device))
            .unwrap_or_else(|| course::NONE.to_string());
        Event::new(course, kind, who, how)
    }

    fn put(&self, event: Event) {
        self.store.db().course().write(event);
    }

    fn run(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let device = context.device_tag.as_str();
        let language = context.language.as_str();
        let now = context.now.timestamp_millis().max(0) as u64;
        let who = || who_of(context.speaker.as_ref());
        Ok(match intent.action.as_str() {
            "set" => {
                let seconds = js::to_number(intent.params.get("seconds"));
                let name = name_of(intent);
                if !(seconds.is_finite() && seconds >= 1.0) {
                    let question = match &name {
                        Some(name) => commands::say(language, "timers.ask_named", &[("name", name)]),
                        None => commands::say(language, "timers.ask", &[]),
                    };
                    if let Some(name) = name {
                        self.pending
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .insert(device.to_string(), (name, now + ASK_MS));
                    }
                    return Ok(Outcome {
                        speech: Some(question),
                        listen: true,
                        continuation: Some(ContinuationRequest { capability: CapabilityName::Timers, ttl_ms: ASK_MS }),
                        ..Outcome::default()
                    });
                }
                self.set(device, js::round(seconds) as u64, now, name, context)
            }
            "continue" => {
                let text = js::string_or_empty(intent.params.get("text"));
                match parse_duration(&text).filter(|seconds| *seconds > 0) {
                    Some(seconds) => {
                        let name = self.take_pending(device, now);
                        self.set(device, seconds, now, name, context)
                    }
                    None => Outcome::speech(commands::say(language, "timers.unclear", &[])),
                }
            }
            "stop" => {
                let ids: Vec<String> = match intent.params.get("timerIds").and_then(|ids| ids.as_array()) {
                    Some(ids) => ids.iter().filter_map(|id| id.as_str().map(str::to_string)).collect(),
                    None => self.ringing(device, context.device_state.as_ref(), now),
                };
                self.stop_these(device, &ids, Stop::Voice, who(), now);
                if kept(device) {
                    // The gateway rang it: nothing for a station to do, and nothing to say.
                    Outcome::default()
                } else {
                    Outcome::commands(ids.iter().map(|id| Command::TimerStop { id: id.clone() }).collect())
                }
            }
            "cancel" => {
                let all = self.active(device, now);
                if all.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none", &[])));
                }
                // One by its name, or the only one there is; without a name, all of them.
                let timers = match name_of(intent) {
                    Some(name) => match named(&all, &name) {
                        found if !found.is_empty() => found,
                        _ if all.len() == 1 => all,
                        _ => {
                            return Ok(Outcome::speech(commands::say(
                                language,
                                "timers.none_named",
                                &[("name", &name)],
                            )))
                        }
                    },
                    None => all,
                };
                self.cancel_these(device, &timers, "voice", who(), now);
                let said = commands::say(
                    language,
                    if timers.len() > 1 { "timers.cancelled_many" } else { "timers.cancelled_one" },
                    &[],
                );
                if kept(device) {
                    Outcome::speech(said)
                } else {
                    Outcome::said(
                        said,
                        timers.iter().map(|timer| Command::TimerCancel { id: timer.id.clone() }).collect(),
                    )
                }
            }
            "pause" => {
                let going: Vec<StoredTimer> =
                    self.active(device, now).into_iter().filter(|timer| timer.paused_at.is_none()).collect();
                let mut timers = self.chosen(going, intent);
                if timers.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none", &[])));
                }
                for timer in &mut timers {
                    let left = (due_at(timer) - i128::from(now)) as f64 / 1000.0;
                    timer.paused_at = Some(js::round(left).max(0.0) as u64);
                }
                self.save(device, &timers, now);
                let said = commands::say(language, "timers.paused", &[]);
                if kept(device) {
                    Outcome::speech(said)
                } else {
                    Outcome::said(
                        said,
                        timers.iter().map(|timer| Command::TimerPause { id: timer.id.clone() }).collect(),
                    )
                }
            }
            "resume" => {
                let paused: Vec<StoredTimer> =
                    self.active(device, now).into_iter().filter(|timer| timer.paused_at.is_some()).collect();
                let mut timers = self.chosen(paused, intent);
                if timers.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none_paused", &[])));
                }
                for timer in &mut timers {
                    let elapsed = timer.seconds.saturating_sub(timer.paused_at.unwrap_or(0));
                    timer.start = (js::round(now as f64 / 1000.0) as u64).saturating_sub(elapsed);
                    timer.paused_at = None;
                }
                self.save(device, &timers, now);
                let said = commands::say(language, "timers.resumed", &[]);
                if kept(device) {
                    Outcome::speech(said)
                } else {
                    Outcome::said(
                        said,
                        timers.iter().map(|timer| Command::TimerResume { id: timer.id.clone() }).collect(),
                    )
                }
            }
            "status" => {
                let mut timers = self.chosen(self.active(device, now), intent);
                timers.sort_by_key(due_at);
                let Some(timer) = timers.first() else {
                    return Ok(Outcome::speech(commands::say(language, "timers.not_set", &[])));
                };
                let left = |timer: &StoredTimer| {
                    timer
                        .paused_at
                        .unwrap_or_else(|| js::round((due_at(timer) - i128::from(now)) as f64 / 1000.0).max(1.0) as u64)
                };
                let line = if timer.paused_at.is_some() { "timers.left_paused" } else { "timers.left" };
                let speech = commands::say(language, line, &[("duration", &say_seconds(language, left(timer), false))]);
                // On the computer the face says it: every timer there, not only the soonest.
                let data = (kept(device) && timers.len() > 1).then(|| {
                    let lines: Vec<String> = timers
                        .iter()
                        .map(|timer| {
                            let what = match &timer.name {
                                Some(name) => format!("«{name}»"),
                                None => format!("one of {}", say_seconds("en", timer.seconds, false)),
                            };
                            let state = if timer.paused_at.is_some() { "paused, " } else { "" };
                            format!("- {what}: {state}{} left", say_seconds("en", left(timer), false))
                        })
                        .collect();
                    format!("The countdown timers here ({}):\n{}", timers.len(), lines.join("\n"))
                });
                Outcome { speech: Some(speech), data, ..Outcome::default() }
            }
            other => anyhow::bail!("timers: unknown action {other}"),
        })
    }

    /// The timers a call's name means among `timers`, or all of them when it names none or none is so named.
    fn chosen(&self, timers: Vec<StoredTimer>, intent: &Intent) -> Vec<StoredTimer> {
        match name_of(intent).map(|name| named(&timers, &name)) {
            Some(found) if !found.is_empty() => found,
            _ => timers,
        }
    }

    fn set(&self, device: &str, seconds: u64, now: u64, name: Option<String>, context: &ExecutionContext) -> Outcome {
        let language = context.language.as_str();
        let db = self.store.db();
        let timer = StoredTimer {
            id: new_timer_id(),
            start: js::round(now as f64 / 1000.0) as u64,
            seconds,
            paused_at: None,
            name: name.clone(),
            language: Some(language.to_string()),
            course: db.course().now_of(device),
            rang_at: None,
        };
        // The gateway's own drop no timer of its but by the scheduler, which says why (`timer.missed`, the cap).
        let mut timers = if kept(device) { self.store.get(device) } else { self.timers(device, now) };
        timers.push(timer.clone());
        self.store.set(device, timers);
        let mut event = self
            .event(device, timer.course.as_deref(), kinds::TIMER_SET, who_of(context.speaker.as_ref()), How::Said)
            .data(
                json!({ "device": device, "timer": timer.id, "seconds": seconds, "name": name, "kept": kept(device) }),
            );
        if let Some(name) = &name {
            event = event.text(name.clone());
        }
        self.put(event);
        // As Yandex answers it; a named one says its name.
        let said = match &name {
            Some(name) => commands::say(
                language,
                "timers.set_named",
                &[("name", name), ("duration", &say_seconds(language, seconds, true))],
            ),
            None => commands::say(language, "timers.set", &[("duration", &say_seconds(language, seconds, false))]),
        };
        if kept(device) {
            tracing::info!(target: "skills", "{device}: timer {} set for {seconds} s, the gateway rings it", timer.id);
            self.changed(device, now);
            // Its line under the answer, drawn live from the timer as «Сейчас» draws it.
            let card = json!({
                "kind": crate::talk::chat::TIMER,
                "timer": timer.id,
                "device": device,
                "name": name,
                "seconds": seconds,
            });
            return Outcome { card: Some(card), ..Outcome::speech(said) };
        }
        // A station's timer: a ring that counts to its time; the station rings it alone (§4.4).
        let ends = chrono::DateTime::from_timestamp(i64::try_from(timer.start.saturating_add(seconds)).unwrap_or(0), 0)
            .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        let label: String =
            name.clone().unwrap_or_else(|| say_seconds(language, seconds, false)).chars().take(40).collect();
        let card = ends.map(|ends| json!({ "rings": [{ "label": label, "endsAt": ends, "total": seconds }] }));
        let commands = vec![Command::TimerSet(TimerSpec { id: timer.id, start: timer.start, seconds })];
        Outcome { card, ..Outcome::said(said, commands) }
    }

    /// Stored timers without those long rung out.
    fn timers(&self, device: &str, now: u64) -> Vec<StoredTimer> {
        self.store
            .get(device)
            .into_iter()
            .filter(|timer| {
                timer.paused_at.is_some()
                    || i128::from(now) - due_at(timer) < i128::from(RINGING_MS)
                    || timer.rang_at.is_some_and(|at| now.saturating_sub(at) < RINGING_MS)
            })
            .collect()
    }

    fn save(&self, device: &str, changed: &[StoredTimer], now: u64) {
        let mut timers: Vec<StoredTimer> = self
            .store
            .get(device)
            .into_iter()
            .filter(|timer| !changed.iter().any(|other| other.id == timer.id))
            .collect();
        timers.extend_from_slice(changed);
        self.store.set(device, timers);
        if kept(device) {
            self.changed(device, now);
        }
    }
}

impl OwnSkill for TimersSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Timers
    }

    fn verified(&self, intent: &Intent) -> bool {
        if js::truthy(intent.params.get("external")) {
            return false;
        }
        matches!(intent.action.as_str(), "set" | "continue" | "stop" | "status" | "pause" | "resume")
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move { self.run(intent, context) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Db;
    use chrono::{DateTime, Utc};
    use serde_json::{json, Value};
    use std::sync::Arc;

    fn context(now: DateTime<Utc>) -> ExecutionContext {
        let mut context = ExecutionContext::new("h:test", now);
        context.timezone = Some("Asia/Dubai".into());
        context
    }

    fn intent(action: &str, params: Value) -> Intent {
        Intent {
            capability: CapabilityName::Timers,
            action: action.into(),
            params: params.as_object().cloned().unwrap(),
        }
    }

    fn skill() -> TimersSkill {
        TimersSkill::new(StateStore::open(Arc::new(Db::memory()), "timers"))
    }

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    /// The timer the ear is told to set (its Yandex shape: src/gateway/commands/typed.rs).
    fn timer_of(outcome: &Outcome) -> TimerSpec {
        match &outcome.commands[0] {
            Command::TimerSet(timer) => timer.clone(),
            other => panic!("not a timer: {other:?}"),
        }
    }

    #[tokio::test]
    async fn sets_a_timer_the_way_yandex_does_speech_and_timer_set_directive_with_the_timer_in_field_15() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let outcome = skill.execute(&intent("set", json!({"seconds": 60})), &context(now)).await.unwrap();
        assert_eq!(outcome.speech.as_deref(), Some("Хорошо. 1 минута. Отсчёт пошёл."));
        let timer = timer_of(&outcome);
        assert_eq!((timer.start, timer.seconds), (now.timestamp() as u64, 60));
        assert!(regex::Regex::new(r"^[0-9a-f]{8}(-[0-9a-f]{8}){3}$").unwrap().is_match(&timer.id));
    }

    #[tokio::test]
    async fn names_a_timer_asks_its_length_with_the_name_and_shows_it_to_the_panel() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let asked = skill.execute(&intent("set", json!({"name": "чай"})), &context(now)).await.unwrap();
        assert_eq!(asked.speech.as_deref(), Some("На сколько поставить таймер «чай»?"));
        let set = skill.execute(&intent("continue", json!({"text": "на три минуты"})), &context(now)).await.unwrap();
        assert_eq!(set.speech.as_deref(), Some("Хорошо. Таймер «чай» на 3 минуты. Отсчёт пошёл."));
        let views = skill.views("h:test", None, now.timestamp_millis() as u64 + 60_000);
        assert_eq!(views.len(), 1);
        assert_eq!(
            (views[0].name.as_deref(), views[0].seconds, views[0].left, views[0].source),
            (Some("чай"), 180, 120, "own")
        );
    }

    #[tokio::test]
    async fn shows_the_stations_own_timers_counted_down_from_when_it_reported_them() {
        let skill = skill();
        let observed = at("2026-11-01T10:00:00Z").timestamp_millis() as u64;
        let state = DeviceState {
            timers: vec![crate::ear::state::StationTimer {
                id: "yandex-1".into(),
                start: None,
                duration: Some(600),
                remaining: Some(500),
                paused: false,
            }],
            ..DeviceState::default()
        };
        let views = skill.views("h:test", Some((&state, observed)), observed + 100_000);
        assert_eq!(views.len(), 1);
        assert_eq!((views[0].id.as_str(), views[0].left, views[0].source), ("yandex-1", 400, "station"));
    }

    #[tokio::test]
    async fn tells_what_is_left_survives_a_restart_and_stops_the_timer_while_it_rings() {
        let start = at("2026-11-01T10:00:00Z");
        let db = Arc::new(Db::memory());
        let first = TimersSkill::new(StateStore::open(db.clone(), "timers"));
        let set = first.execute(&intent("set", json!({"seconds": 300})), &context(start)).await.unwrap();
        let id = timer_of(&set).id;

        let skill = TimersSkill::new(StateStore::open(db, "timers"));
        let minute_later = start + chrono::Duration::seconds(60);
        let status = skill.execute(&intent("status", json!({})), &context(minute_later)).await.unwrap();
        assert_eq!(status.speech.as_deref(), Some("Осталось 4 минуты."));

        let ringing_at = start + chrono::Duration::seconds(320);
        let ms = ringing_at.timestamp_millis() as u64;
        let listing = |ids: &[&str]| DeviceState {
            timer_ids: ids.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(skill.ringing("h:test", Some(&listing(&[&id])), ms), vec![id.clone()]);
        // The station no longer lists it: stopped on the device itself.
        assert!(skill.ringing("h:test", Some(&listing(&["other"])), ms).is_empty());
        let mut ringing = context(ringing_at);
        ringing.device_state = Some(listing(&[&id]));
        let stop = skill.execute(&intent("stop", json!({})), &ringing).await.unwrap();
        assert_eq!(stop.commands, vec![Command::TimerStop { id }]);
        assert!(skill.ringing("h:test", None, ms).is_empty());
    }

    #[tokio::test]
    async fn asks_for_the_duration_and_takes_the_answer_as_a_follow_up() {
        let skill = skill();
        let ask = skill.execute(&intent("set", json!({})), &context(Utc::now())).await.unwrap();
        assert_eq!(ask.speech.as_deref(), Some("На сколько поставить таймер?"));
        assert!(ask.listen);
        assert_eq!(ask.continuation.map(|c| c.capability), Some(CapabilityName::Timers));
        let set =
            skill.execute(&intent("continue", json!({"text": "на десять минут"})), &context(Utc::now())).await.unwrap();
        assert_eq!(set.speech.as_deref(), Some("Хорошо. 10 минут. Отсчёт пошёл."));
    }

    #[tokio::test]
    async fn pauses_resumes_and_cancels_what_counts_down() {
        let skill = skill();
        let start = at("2026-11-01T10:00:00Z");
        skill.execute(&intent("set", json!({"seconds": 300})), &context(start)).await.unwrap();
        let later = start + chrono::Duration::seconds(100);
        let pause = skill.execute(&intent("pause", json!({})), &context(later)).await.unwrap();
        assert_eq!(pause.speech.as_deref(), Some("Таймер на паузе."));
        let paused = skill.execute(&intent("status", json!({})), &context(later + chrono::Duration::hours(1))).await;
        assert_eq!(paused.unwrap().speech.as_deref(), Some("Таймер на паузе, осталось 3 минуты 20 секунд."));
        let resumed_at = later + chrono::Duration::hours(1);
        let resume = skill.execute(&intent("resume", json!({})), &context(resumed_at)).await.unwrap();
        assert_eq!(resume.commands[0].name(), "timer_resume");
        let left = skill.execute(&intent("status", json!({})), &context(resumed_at)).await.unwrap();
        assert_eq!(left.speech.as_deref(), Some("Осталось 3 минуты 20 секунд."));
        let cancel = skill.execute(&intent("cancel", json!({})), &context(resumed_at)).await.unwrap();
        assert_eq!(cancel.speech.as_deref(), Some("Таймер отменён."));
        assert!(skill.active("h:test", resumed_at.timestamp_millis() as u64).is_empty());
    }

    #[tokio::test]
    async fn says_what_it_did_in_russian_without_the_past_tense() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let unclear = skill.execute(&intent("continue", json!({"text": "не знаю"})), &context(now)).await.unwrap();
        assert_eq!(unclear.speech.as_deref(), Some("На сколько? Например: таймер на пять минут."));
        let example =
            skill.execute(&intent("continue", json!({"text": "таймер на пять минут"})), &context(now)).await.unwrap();
        assert_eq!(example.speech.as_deref(), Some("Хорошо. 5 минут. Отсчёт пошёл."));
        let named = skill.execute(&intent("set", json!({"seconds": 60, "name": "яйца"})), &context(now)).await.unwrap();
        assert_eq!(named.speech.as_deref(), Some("Хорошо. Таймер «яйца» на 1 минуту. Отсчёт пошёл."));
        let none_paused = skill.execute(&intent("resume", json!({})), &context(now)).await.unwrap();
        assert_eq!(none_paused.speech.as_deref(), Some("Таймеров на паузе нет."));
        let cancel = skill.execute(&intent("cancel", json!({})), &context(now)).await.unwrap();
        assert_eq!(cancel.speech.as_deref(), Some("Таймеры отменены."));
        assert_eq!(cancel.commands.len(), 2);
        for action in ["cancel", "pause"] {
            let none = skill.execute(&intent(action, json!({})), &context(now)).await.unwrap();
            assert_eq!(none.speech.as_deref(), Some("Таймеров нет."), "{action}");
        }
        let status = skill.execute(&intent("status", json!({})), &context(now)).await.unwrap();
        assert_eq!(status.speech.as_deref(), Some("Таймер не установлен."));
    }

    fn english(now: DateTime<Utc>) -> ExecutionContext {
        let mut context = context(now);
        context.language = "en".into();
        context
    }

    #[tokio::test]
    async fn sets_asks_and_tells_what_is_left_in_english_to_an_english_phrase() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let set = skill.execute(&intent("set", json!({"seconds": 90})), &english(now)).await.unwrap();
        assert_eq!(set.speech.as_deref(), Some("Okay, 1 minute 30 seconds. Starting now."));
        let asked = skill.execute(&intent("set", json!({})), &english(now)).await.unwrap();
        assert_eq!(asked.speech.as_deref(), Some("How long should I set the timer for?"));
        let named = skill.execute(&intent("set", json!({"name": "pasta"})), &english(now)).await.unwrap();
        assert_eq!(named.speech.as_deref(), Some("How long should I set the pasta timer for?"));
        let unclear = skill.execute(&intent("continue", json!({"text": "no idea"})), &english(now)).await.unwrap();
        assert_eq!(unclear.speech.as_deref(), Some("How long? For example: timer for five minutes."));
        // The example said back takes the name asked about.
        let example =
            skill.execute(&intent("continue", json!({"text": "timer for five minutes"})), &english(now)).await.unwrap();
        assert_eq!(example.speech.as_deref(), Some("Okay, pasta timer for 5 minutes. Starting now."));
        let left = skill.execute(&intent("status", json!({})), &english(now + chrono::Duration::seconds(30))).await;
        assert_eq!(left.unwrap().speech.as_deref(), Some("1 minute left."));
    }

    #[tokio::test]
    async fn pauses_resumes_and_cancels_in_english() {
        let skill = skill();
        let start = at("2026-11-01T10:00:00Z");
        let none = skill.execute(&intent("status", json!({})), &english(start)).await.unwrap();
        assert_eq!(none.speech.as_deref(), Some("No timer is set."));
        skill.execute(&intent("set", json!({"seconds": 300})), &english(start)).await.unwrap();
        let later = start + chrono::Duration::seconds(100);
        let pause = skill.execute(&intent("pause", json!({})), &english(later)).await.unwrap();
        assert_eq!(pause.speech.as_deref(), Some("Timer paused."));
        let paused = skill.execute(&intent("status", json!({})), &english(later)).await.unwrap();
        assert_eq!(paused.speech.as_deref(), Some("The timer is paused with 3 minutes 20 seconds left."));
        let resume = skill.execute(&intent("resume", json!({})), &english(later)).await.unwrap();
        assert_eq!(resume.speech.as_deref(), Some("Resuming."));
        let none_paused = skill.execute(&intent("resume", json!({})), &english(later)).await.unwrap();
        assert_eq!(none_paused.speech.as_deref(), Some("No timers are paused."));
        let cancel = skill.execute(&intent("cancel", json!({})), &english(later)).await.unwrap();
        assert_eq!(cancel.speech.as_deref(), Some("Timer cancelled."));
        let empty = skill.execute(&intent("cancel", json!({})), &english(later)).await.unwrap();
        assert_eq!(empty.speech.as_deref(), Some("There are no timers."));
    }

    #[tokio::test]
    async fn counts_a_timer_of_any_length_said_without_overflow_and_does_not_ring_it() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let ms = now.timestamp_millis() as u64;
        // «Поставь таймер на 10000000000000 часов»: its due time in ms is past u64.
        skill.execute(&intent("set", json!({"seconds": 36_000_000_000_000_000u64})), &context(now)).await.unwrap();
        // «… на 99999999999999999999 часов»: the duration saturates where it is read, past i64.
        let saturated = skill
            .execute(&intent("continue", json!({"text": "на 99999999999999999999 часов"})), &context(now))
            .await
            .unwrap();
        assert_eq!(
            saturated.speech.as_deref(),
            Some("Хорошо. 2562047788015215 часов 30 минут 7 секунд. Отсчёт пошёл.")
        );
        let status = skill.execute(&intent("status", json!({})), &context(now)).await.unwrap();
        assert_eq!(status.speech.as_deref(), Some("Осталось 10000000000000 часов."));
        assert!(skill.ringing("h:test", None, ms).is_empty());
        assert_eq!(skill.active("h:test", ms).len(), 2);
        // The panel's widget asks every 15 s (review G9): no overflow, no wrap — they ring at u64's end.
        let views = skill.views("h:test", None, ms);
        assert_eq!(views.len(), 2);
        assert!(views.iter().all(|view| view.ends_at == u64::MAX), "{views:?}");
        // So does a station's own timer as long as its state can say.
        let endless = DeviceState {
            timers: vec![crate::ear::state::StationTimer {
                id: "yandex-1".into(),
                start: None,
                duration: Some(i64::MAX),
                remaining: Some(i64::MAX),
                paused: false,
            }],
            ..DeviceState::default()
        };
        assert_eq!(skill.views("hall", Some((&endless, ms)), ms)[0].ends_at, u64::MAX);
    }

    /// The computer's timers: the gateway keeps them and rings them itself (stage 6 of
    /// docs/plans/agent-first-decisions.md).
    mod kept {
        use super::*;
        use crate::core::origin::COMPUTER;
        use crate::course::Filter;

        /// What the ringer was shown and what it rang.
        #[derive(Default)]
        struct Bell {
            shown: Mutex<Vec<Vec<TimerView>>>,
            rang: Mutex<Vec<(String, String)>>,
        }

        impl Ringer for Bell {
            fn timers(&self, device: &str, timers: Vec<TimerView>) {
                assert_eq!(device, COMPUTER);
                self.shown.lock().unwrap().push(timers);
            }

            fn rang(&self, device: &str, timer: &TimerView, line: &str) {
                assert_eq!(device, COMPUTER);
                self.rang.lock().unwrap().push((timer.id.clone(), line.to_string()));
            }
        }

        impl Bell {
            fn last(&self) -> Vec<TimerView> {
                self.shown.lock().unwrap().last().cloned().unwrap_or_default()
            }

            fn rang(&self) -> Vec<(String, String)> {
                self.rang.lock().unwrap().clone()
            }
        }

        fn computer(now: DateTime<Utc>) -> ExecutionContext {
            ExecutionContext::new(COMPUTER, now)
        }

        fn ringing(db: &Arc<Db>) -> (TimersSkill, Arc<Bell>) {
            let skill = TimersSkill::new(StateStore::open(db.clone(), "timers"));
            let bell = Arc::new(Bell::default());
            skill.attach_ringer(bell.clone());
            (skill, bell)
        }

        /// The timers' events of the course, as `kind by` («timer.stopped voice»).
        fn events(db: &Db) -> Vec<String> {
            let filter = Filter { kinds: vec!["timer.".into()], ..Filter::default() };
            crate::course::read(db, &filter)
                .unwrap()
                .into_iter()
                .map(|stored| {
                    let by = stored.event.data.as_ref().and_then(|data| data.get("by")).and_then(Value::as_str);
                    match by {
                        Some(by) => format!("{} {by}", stored.event.kind),
                        None => stored.event.kind,
                    }
                })
                .collect()
        }

        fn ms(at: DateTime<Utc>) -> u64 {
            at.timestamp_millis() as u64
        }

        #[tokio::test]
        async fn sets_one_with_no_command_for_a_station_rings_it_at_its_time_and_voice_stops_it() {
            let db = Arc::new(Db::memory());
            let (skill, bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            let set = skill.execute(&intent("set", json!({"seconds": 180})), &computer(start)).await.unwrap();
            assert_eq!(set.speech.as_deref(), Some("Хорошо. 3 минуты. Отсчёт пошёл."));
            assert!(set.commands.is_empty(), "the computer has no station to tell: {:?}", set.commands);
            assert!(skill.verified(&intent("set", json!({"seconds": 180}))));
            let shown = bell.last();
            assert_eq!(shown.len(), 1, "the pill shows it at once");
            assert_eq!((shown[0].left, shown[0].source, shown[0].ringing), (180, "computer", false));
            assert_eq!(shown[0].ends_at, ms(start) + 180_000);
            assert_eq!(skill.next(ms(start)), Duration::from_millis(60_000), "it looks at least every minute");
            assert_eq!(skill.next(ms(start) + 150_000), Duration::from_millis(30_000), "then wakes when it is due");

            skill.tick(ms(start) + 179_000);
            assert!(bell.rang().is_empty(), "not yet");
            skill.tick(ms(start) + 180_000);
            let rang = bell.rang();
            assert_eq!(rang.len(), 1);
            assert_eq!(rang[0].1, "Таймер на 3 минуты: время вышло.");
            assert!(bell.last()[0].ringing, "the pill shows it ringing");
            assert_eq!(skill.ringing(COMPUTER, None, ms(start) + 181_000), vec![rang[0].0.clone()]);
            skill.tick(ms(start) + 190_000);
            assert_eq!(bell.rang().len(), 1, "its line is said once");

            // «Стоп» while it rings: the router's stop, as a station's ringing timer takes it.
            let stop =
                skill.execute(&intent("stop", json!({})), &computer(start + chrono::Duration::seconds(200))).await;
            let stop = stop.unwrap();
            assert!(stop.commands.is_empty() && stop.speech.is_none(), "{stop:?}");
            assert!(bell.last().is_empty(), "the ring stops");
            assert!(skill.ringing(COMPUTER, None, ms(start) + 201_000).is_empty());
            assert_eq!(events(&db), ["timer.set", "timer.rung", "timer.stopped voice"]);
        }

        /// docs/plans/landing-chat-tasks.md §4.4: the computer's timer is a line of its own under its answer, drawn
        /// live; once it rings or is cancelled, the skill writes how it ended on the line. A station's is a ring.
        #[tokio::test]
        async fn a_timer_brings_its_card_and_writes_its_end_on_its_line() {
            use crate::talk::threads::{self, NewMessage, Who};
            let db = Arc::new(Db::memory());
            let (skill, _bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            let set = skill.execute(&intent("set", json!({"seconds": 60, "name": "чай"})), &computer(start)).await;
            let card = set.unwrap().card.unwrap();
            assert_eq!(
                (card["kind"].as_str(), card["name"].as_str(), card["seconds"].as_u64()),
                (Some("timer"), Some("чай"), Some(60))
            );
            assert!(card["timer"].as_str().is_some_and(|id| !id.is_empty()), "{card}");
            let thread = threads::main_of(&db, "u-1", ms(start)).unwrap();
            let line = NewMessage {
                thread: thread.id.clone(),
                at: ms(start) + 1,
                who: Some(Who::Character),
                card: Some(card),
                ..NewMessage::default()
            };
            threads::append(&db, line).unwrap();
            skill.tick(ms(start) + 60_000);
            let kept = threads::messages(&db, std::slice::from_ref(&thread.id), None, 10).unwrap();
            let card = kept[0].card.clone().unwrap();
            assert_eq!((card["end"].as_str(), card["endAt"].as_u64()), (Some("rang"), Some(ms(start) + 60_000)));

            let station = ExecutionContext::new("h:kitchen", start);
            let set = skill.execute(&intent("set", json!({"seconds": 180})), &station).await.unwrap();
            let rings = &set.card.unwrap()["rings"][0];
            assert_eq!((rings["endsAt"].as_str(), rings["total"].as_u64()), (Some("2026-12-10T10:03:00Z"), Some(180)));
        }

        #[tokio::test]
        async fn a_ring_nobody_stops_stops_by_itself_after_ten_minutes() {
            let db = Arc::new(Db::memory());
            let (skill, bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            let set = skill.execute(&intent("set", json!({"seconds": 60, "name": "чай"})), &computer(start)).await;
            assert_eq!(set.unwrap().speech.as_deref(), Some("Хорошо. Таймер «чай» на 1 минуту. Отсчёт пошёл."));
            skill.tick(ms(start) + 60_500);
            assert_eq!(bell.rang()[0].1, "Таймер «чай»: время вышло.");
            let rang_at = ms(start) + 60_500;
            assert_eq!(skill.next(rang_at), Duration::from_millis(LOOK_MS));
            assert_eq!(skill.next(rang_at + RINGING_MS - 30_000), Duration::from_millis(30_000), "the ring's end");
            skill.tick(rang_at + RINGING_MS - 1);
            assert!(bell.last()[0].ringing, "still ringing");
            skill.tick(rang_at + RINGING_MS);
            assert!(bell.last().is_empty() && skill.ringing(COMPUTER, None, rang_at + RINGING_MS).is_empty());
            assert_eq!(events(&db), ["timer.set", "timer.rung", "timer.stopped cap"]);
            let stopped =
                crate::course::read(&db, &Filter { kinds: vec!["timer.stopped".into()], ..Filter::default() });
            let stopped = stopped.unwrap().remove(0).event;
            assert_eq!((stopped.who.as_str(), stopped.how), (course::DUOWAVE, How::Seen));
            assert_eq!(stopped.data.unwrap()["rang_ms"], json!(RINGING_MS));
        }

        #[tokio::test]
        async fn after_a_restart_a_timer_due_meanwhile_rings_and_one_too_late_is_dropped_without_a_word() {
            let db = Arc::new(Db::memory());
            let start = at("2026-12-10T10:00:00Z");
            {
                let before = TimersSkill::new(StateStore::open(db.clone(), "timers"));
                for seconds in [60, 600] {
                    before.execute(&intent("set", json!({"seconds": seconds})), &computer(start)).await.unwrap();
                }
            }
            // The gateway was down from 10:00:30 till 10:12: the first came due 11 minutes ago, the second 2.
            let back = ms(start) + 12 * 60_000;
            let skill = TimersSkill::new(StateStore::open(db.clone(), "timers"));
            // Nothing rings them yet (the app's sound is not there): they wait.
            skill.tick(back);
            assert_eq!(events(&db), ["timer.set", "timer.set", "timer.missed"], "the first is too late to ring");
            let late = back + 7 * 60_000 + 30_000;
            assert_eq!(skill.next(late), Duration::from_millis(30_000), "the second waits till it is too late");
            let bell = Arc::new(Bell::default());
            skill.attach_ringer(bell.clone());
            skill.tick(back + 1_000);
            assert_eq!(bell.rang().len(), 1, "the second rings once something rings it");
            assert_eq!(bell.rang()[0].1, "Таймер на 10 минут: время вышло.");
            let rung = crate::course::read(&db, &Filter { kinds: vec!["timer.rung".into()], ..Filter::default() });
            assert_eq!(rung.unwrap()[0].event.data.as_ref().unwrap()["late_ms"], json!(2 * 60_000 + 1_000));
            let missed = crate::course::read(&db, &Filter { kinds: vec!["timer.missed".into()], ..Filter::default() });
            let missed = missed.unwrap().remove(0).event;
            assert_eq!((missed.who.as_str(), missed.how), (course::DUOWAVE, How::Seen));
            assert_eq!(missed.data.unwrap()["late_ms"], json!(11 * 60_000));
        }

        #[tokio::test]
        async fn lists_cancels_one_by_its_name_or_all_and_pauses_and_resumes_with_the_same_words() {
            let db = Arc::new(Db::memory());
            let (skill, bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            skill.execute(&intent("set", json!({"seconds": 300, "name": "чай"})), &computer(start)).await.unwrap();
            skill.execute(&intent("set", json!({"seconds": 600})), &computer(start)).await.unwrap();
            let later = start + chrono::Duration::seconds(60);
            let status = skill.execute(&intent("status", json!({})), &computer(later)).await.unwrap();
            assert_eq!(status.speech.as_deref(), Some("Осталось 4 минуты."), "the soonest, as a station says it");
            let all = status.data.expect("the face is given every timer");
            assert!(
                all.contains("«чай»: 4 minutes left") && all.contains("one of 10 minutes: 9 minutes left"),
                "{all}"
            );

            let pause = skill.execute(&intent("pause", json!({"name": "чай"})), &computer(later)).await.unwrap();
            assert_eq!(pause.speech.as_deref(), Some("Таймер на паузе."));
            assert!(pause.commands.is_empty());
            let shown = bell.last();
            assert!(shown.iter().any(|view| view.name.as_deref() == Some("чай") && view.paused && view.left == 240));
            assert!(shown.iter().any(|view| view.name.is_none() && !view.paused), "only the one named");
            let resumed = skill.execute(&intent("resume", json!({})), &computer(later)).await.unwrap();
            assert_eq!(resumed.speech.as_deref(), Some("Продолжаю."));

            let none = skill.execute(&intent("cancel", json!({"name": "яйца"})), &computer(later)).await.unwrap();
            assert_eq!(none.speech.as_deref(), Some("Таймера «яйца» нет."));
            let one = skill.execute(&intent("cancel", json!({"name": "чай"})), &computer(later)).await.unwrap();
            assert_eq!(one.speech.as_deref(), Some("Таймер отменён."));
            assert!(one.commands.is_empty());
            assert_eq!(bell.last().len(), 1, "the other goes on");
            let rest = skill.execute(&intent("cancel", json!({})), &computer(later)).await.unwrap();
            assert_eq!(rest.speech.as_deref(), Some("Таймер отменён."));
            assert!(bell.last().is_empty());
            assert_eq!(
                events(&db),
                ["timer.set", "timer.set", "timer.cancelled voice", "timer.cancelled voice"],
                "a pause is no event"
            );
            // Nothing rings what was cancelled.
            skill.tick(ms(start) + 700_000);
            assert!(bell.rang().is_empty());
        }

        #[tokio::test]
        async fn the_pills_stop_and_the_cards_cancel_say_who_did_it() {
            let db = Arc::new(Db::memory());
            let (skill, bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            let mut context = computer(start);
            context.speaker = Some(crate::core::identity::principal::user_principal(
                "u1",
                "Аня",
                crate::core::identity::Role::Member,
                None,
            ));
            skill.execute(&intent("set", json!({"seconds": 60})), &context).await.unwrap();
            skill.execute(&intent("set", json!({"seconds": 120})), &context).await.unwrap();
            let second = bell.last()[1].id.clone();
            assert!(skill.cancel_one(COMPUTER, &second, None, ms(start)));
            assert!(!skill.cancel_one(COMPUTER, &second, None, ms(start)), "no such timer any more");
            skill.tick(ms(start) + 61_000);
            assert_eq!(skill.hush(COMPUTER, context.speaker.as_ref(), ms(start) + 62_000), 1);
            assert_eq!(skill.hush(COMPUTER, None, ms(start) + 63_000), 0, "nothing rings");
            assert!(bell.last().is_empty());
            assert_eq!(
                events(&db),
                ["timer.set", "timer.set", "timer.cancelled button", "timer.rung", "timer.stopped button"]
            );
            let filter = Filter { kinds: vec!["timer.set".into(), "timer.stopped".into()], ..Filter::default() };
            for stored in crate::course::read(&db, &filter).unwrap() {
                assert_eq!((stored.event.who.as_str(), stored.event.how), ("person-u1", How::Said), "{stored:?}");
            }
        }

        #[tokio::test]
        async fn a_station_keeps_ringing_its_own_and_its_set_and_cancel_go_to_the_course_too() {
            let db = Arc::new(Db::memory());
            let (skill, bell) = ringing(&db);
            let start = at("2026-12-10T10:00:00Z");
            let set = skill.execute(&intent("set", json!({"seconds": 60})), &context(start)).await.unwrap();
            assert!(matches!(set.commands[0], Command::TimerSet(_)), "a station still sets it itself");
            skill.tick(ms(start) + 61_000);
            assert!(bell.rang().is_empty() && bell.shown.lock().unwrap().len() == 1, "the gateway rings none of it");
            let cancel = skill.execute(&intent("cancel", json!({})), &context(start)).await.unwrap();
            assert_eq!(cancel.commands.len(), 1);
            let filter = Filter { kinds: vec!["timer.".into()], ..Filter::default() };
            let kept: Vec<Value> = crate::course::read(&db, &filter)
                .unwrap()
                .into_iter()
                .map(|stored| stored.event.data.unwrap()["kept"].clone())
                .collect();
            assert_eq!(kept, [json!(false), json!(false)]);
        }
    }

    /// Review G6: «Отмени таймер» goes to Yandex while cancel is on its route, and our copy is not told. The station's
    /// list after it has the timer no more: the panel shows it no more either.
    #[tokio::test]
    async fn shows_a_timer_of_ours_only_while_the_station_lists_it_once_it_could() {
        let skill = skill();
        let now = at("2026-11-01T10:00:00Z");
        let set = skill.execute(&intent("set", json!({"seconds": 300, "name": "чай"})), &context(now)).await.unwrap();
        let id = timer_of(&set).id;
        let ms = now.timestamp_millis() as u64;
        let listing = |ids: &[&str]| DeviceState {
            timer_ids: ids.iter().map(|id| id.to_string()).collect(),
            alarms: Some(Vec::new()),
            ..DeviceState::default()
        };
        // The request that set it carried the state from before: no word on it yet.
        assert_eq!(skill.views("h:test", Some((&listing(&[]), ms)), ms + 1_000).len(), 1);
        // A later state lists it: it stays; one without it — cancelled on the station's side.
        let later = ms + 60_000;
        assert_eq!(skill.views("h:test", Some((&listing(&[&id]), later)), later)[0].name.as_deref(), Some("чай"));
        assert!(skill.views("h:test", Some((&listing(&["yandex-1"]), later)), later).iter().all(|view| view.id != id));
        // A state without the alarm capability says nothing of the timers.
        assert_eq!(skill.views("h:test", Some((&DeviceState::default(), later)), later).len(), 1);
    }
}
