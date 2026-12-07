//! Our timers: the station keeps and rings them (timer_set_directive, field 15 as Yandex sends it); we keep a copy
//! per device for "how much is left", cancel and stop. Every command is in the shape we saw Yandex send (relay
//! journals, 31.10 and 02.11); cancel stays Yandex's while it is on the route, as it was before. A timer may have a
//! name — «поставь таймер на чай на пять минут» — for the panel's widget (docs/plans/desk.md, stage 2); the station
//! does not know it.

use std::collections::HashMap;
use std::sync::Mutex;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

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
}

/// A timer as the panel shows it: ours (with its name) or the station's own.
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
    /// Unix ms when it rings (a paused one: if resumed now).
    pub ends_at: u64,
    /// `own` — set through us, `station` — the station's own (Yandex set it).
    pub source: &'static str,
}

/// A timer rings until stopped; after this long without a stop we take it for rung out.
const RINGING_MS: u64 = 10 * 60_000;
/// A state the station took this soon after one of our timers was set may not list it yet: the request that set it
/// carried the state from before, and a state is stamped when its request is routed — after recognition, seconds
/// after the station took it.
const LISTED_AFTER_MS: u64 = 10_000;
/// How long "На сколько поставить таймер?" waits for the answer.
const ASK_MS: u64 = 30_000;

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

pub struct TimersSkill {
    store: StateStore<StoredTimer>,
    /// «Поставь таймер на чай»: the name waits for «на сколько» (device → name, until).
    pending: Mutex<HashMap<String, (String, u64)>>,
}

impl TimersSkill {
    pub fn new(store: StateStore<StoredTimer>) -> TimersSkill {
        TimersSkill { store, pending: Mutex::new(HashMap::new()) }
    }

    /// The timers of a device for the panel: ours with their names, then the station's own ones it reported (in
    /// `state`, taken at `observed`), counted down to `now` (unix ms). One of ours the station's list left out since
    /// it was set is gone: cancelled through Yandex (cancel stays Yandex's while it is on the route) or on the
    /// station itself — only the station keeps and rings them.
    pub fn views(&self, device: &str, state: Option<(&DeviceState, u64)>, now: u64) -> Vec<TimerView> {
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
                });
            }
        }
        views.sort_by_key(|view| (view.paused, view.left));
        views
    }

    /// A name said for a timer whose length is still to come; taken once.
    fn take_pending(&self, device: &str, now: u64) -> Option<String> {
        let mut pending = self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.remove(device).filter(|(_, until)| *until >= now).map(|(name, _)| name)
    }

    /// Our timers that are due and not stopped; when the station reports its timers, only those it still lists.
    pub fn ringing(&self, device: &str, state: Option<&DeviceState>, now: u64) -> Vec<String> {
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

    fn run(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        let device = context.device_tag.as_str();
        let language = context.language.as_str();
        let now = context.now.timestamp_millis().max(0) as u64;
        Ok(match intent.action.as_str() {
            "set" => {
                let seconds = js::to_number(intent.params.get("seconds"));
                let name = intent
                    .params
                    .get("name")
                    .and_then(|name| name.as_str())
                    .map(|name| name.trim().chars().take(40).collect::<String>())
                    .filter(|name| !name.is_empty());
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
                self.set(device, js::round(seconds) as u64, now, name, language)
            }
            "continue" => {
                let text = js::string_or_empty(intent.params.get("text"));
                match parse_duration(&text).filter(|seconds| *seconds > 0) {
                    Some(seconds) => {
                        let name = self.take_pending(device, now);
                        self.set(device, seconds, now, name, language)
                    }
                    None => Outcome::speech(commands::say(language, "timers.unclear", &[])),
                }
            }
            "stop" => {
                let ids: Vec<String> = match intent.params.get("timerIds").and_then(|ids| ids.as_array()) {
                    Some(ids) => ids.iter().filter_map(|id| id.as_str().map(str::to_string)).collect(),
                    None => self.ringing(device, context.device_state.as_ref(), now),
                };
                self.store
                    .set(device, self.store.get(device).into_iter().filter(|timer| !ids.contains(&timer.id)).collect());
                Outcome::commands(ids.iter().map(|id| Command::TimerStop { id: id.clone() }).collect())
            }
            "cancel" => {
                let timers = self.active(device, now);
                if timers.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none", &[])));
                }
                let cancelled: Vec<&str> = timers.iter().map(|timer| timer.id.as_str()).collect();
                self.store.set(
                    device,
                    self.store
                        .get(device)
                        .into_iter()
                        .filter(|timer| !cancelled.contains(&timer.id.as_str()))
                        .collect(),
                );
                Outcome::said(
                    commands::say(
                        language,
                        if timers.len() > 1 { "timers.cancelled_many" } else { "timers.cancelled_one" },
                        &[],
                    ),
                    timers.iter().map(|timer| Command::TimerCancel { id: timer.id.clone() }).collect(),
                )
            }
            "pause" => {
                let mut timers: Vec<StoredTimer> =
                    self.active(device, now).into_iter().filter(|timer| timer.paused_at.is_none()).collect();
                if timers.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none", &[])));
                }
                for timer in &mut timers {
                    let left = (due_at(timer) - i128::from(now)) as f64 / 1000.0;
                    timer.paused_at = Some(js::round(left).max(0.0) as u64);
                }
                self.save(device, &timers);
                Outcome::said(
                    commands::say(language, "timers.paused", &[]),
                    timers.iter().map(|timer| Command::TimerPause { id: timer.id.clone() }).collect(),
                )
            }
            "resume" => {
                let mut timers: Vec<StoredTimer> =
                    self.active(device, now).into_iter().filter(|timer| timer.paused_at.is_some()).collect();
                if timers.is_empty() {
                    return Ok(Outcome::speech(commands::say(language, "timers.none_paused", &[])));
                }
                for timer in &mut timers {
                    let elapsed = timer.seconds.saturating_sub(timer.paused_at.unwrap_or(0));
                    timer.start = (js::round(now as f64 / 1000.0) as u64).saturating_sub(elapsed);
                    timer.paused_at = None;
                }
                self.save(device, &timers);
                Outcome::said(
                    commands::say(language, "timers.resumed", &[]),
                    timers.iter().map(|timer| Command::TimerResume { id: timer.id.clone() }).collect(),
                )
            }
            "status" => {
                let mut timers = self.active(device, now);
                timers.sort_by_key(due_at);
                let Some(timer) = timers.first() else {
                    return Ok(Outcome::speech(commands::say(language, "timers.not_set", &[])));
                };
                let left = timer
                    .paused_at
                    .unwrap_or_else(|| js::round((due_at(timer) - i128::from(now)) as f64 / 1000.0).max(1.0) as u64);
                let line = if timer.paused_at.is_some() { "timers.left_paused" } else { "timers.left" };
                Outcome::speech(commands::say(language, line, &[("duration", &say_seconds(language, left, false))]))
            }
            other => anyhow::bail!("timers: unknown action {other}"),
        })
    }

    fn set(&self, device: &str, seconds: u64, now: u64, name: Option<String>, language: &str) -> Outcome {
        let timer = StoredTimer {
            id: new_timer_id(),
            start: js::round(now as f64 / 1000.0) as u64,
            seconds,
            paused_at: None,
            name: name.clone(),
        };
        let mut timers = self.timers(device, now);
        timers.push(timer.clone());
        self.store.set(device, timers);
        // As Yandex answers it; a named one says its name.
        let said = match &name {
            Some(name) => commands::say(
                language,
                "timers.set_named",
                &[("name", name), ("duration", &say_seconds(language, seconds, true))],
            ),
            None => commands::say(language, "timers.set", &[("duration", &say_seconds(language, seconds, false))]),
        };
        Outcome::said(said, vec![Command::TimerSet(TimerSpec { id: timer.id, start: timer.start, seconds })])
    }

    /// Stored timers without those long rung out.
    fn timers(&self, device: &str, now: u64) -> Vec<StoredTimer> {
        self.store
            .get(device)
            .into_iter()
            .filter(|timer| timer.paused_at.is_some() || i128::from(now) - due_at(timer) < i128::from(RINGING_MS))
            .collect()
    }

    fn save(&self, device: &str, changed: &[StoredTimer]) {
        let mut timers: Vec<StoredTimer> = self
            .store
            .get(device)
            .into_iter()
            .filter(|timer| !changed.iter().any(|other| other.id == timer.id))
            .collect();
        timers.extend_from_slice(changed);
        self.store.set(device, timers);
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
