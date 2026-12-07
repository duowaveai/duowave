//! «Через 10 минут выключи свет» (docs/plans/plugin-schedules.md, stage 9): the person's own words, done later. The
//! gateway keeps them and, in their time, runs them on the same station as a new request — quick rules, the plugins'
//! phrases, «Мозг» — as if said then. Not a plugin's: the person sets it, so a plugin needs nothing for it.
//!
//! - From a minute to a day ahead; up to 20 per station.
//! - Messages and calls are asked back first («Через 10 минут: «передай маме купи хлеба». Верно?»): the words may be
//!   misheard, and in their time nobody is there to ask.
//! - Never a delayed command inside another: only words a person said are put off, so nothing goes round.
//! - Late by more than 10 minutes (the Mac slept, the gateway was off): not run — «выключи свет» two hours late is not
//!   what was asked — and the owner is told, in the language the command was said in.
//! - It waits while the station rings or someone talks to it.
//! - «отмени отложенное» (the last), «отмени все отложенные», «что отложено».
//! - They are rows of the clock (docs/plans/always-on.md, stage 5: clock/rows.rs), run on its one tick by these rules,
//!   so «Расписание» lists them with the rest and a move carries them. The ones kept in the `state` table before move
//!   there once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::Duration as StdDuration;

use chrono::{Duration, TimeZone, Utc};
use chrono_tz::Tz;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::alarms_skill::DEFAULT_TIMEZONE;
use super::clock_skill::{say_day_and_time, say_in, wall_clock};
use crate::clock::rows::{self, Face, OnClock, TimerRows};
use crate::clock::{Nudge, Rider, Timer, TimerKind};
use crate::platform::http::Uses;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands::{self, When, Words};
use crate::skills::quick_commands::match_quick_command;
use crate::skills::skill::{ContinuationRequest, ExecutionContext, Outcome, OwnSkill};
use crate::skills::text::normalize;
use crate::skills::SkillsService;
use crate::storage::StateStore;
use crate::utils::time::now_ms;

const TICK: StdDuration = StdDuration::from_secs(15);
const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;
/// Late by more than this, a command is not run.
const LATE_MS: i64 = 10 * 60_000;
/// Delayed commands per station, at most.
const PER_STATION: usize = 20;
/// How long a «верно?» waits for its answer.
const ASK_MS: u64 = 60_000;

/// Words put off: what to run and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaterCommand {
    pub id: String,
    /// The words to run, as said.
    pub command: String,
    /// When (ms since the epoch).
    pub at: i64,
    pub set_at: i64,
    /// The language the words were said in: what is told of them later is told in it.
    #[serde(default = "said_in_russian")]
    pub language: String,
}

/// The language of a command kept before delayed commands kept theirs: all of those were said in Russian.
fn said_in_russian() -> String {
    "ru".to_string()
}

impl OnClock for LaterCommand {
    fn clock_id(&self) -> &str {
        &self.id
    }

    fn face(&self) -> Face {
        Face {
            kind: TimerKind::Once,
            rhythm: None,
            title: crate::clock::title_of(&format!("«{}»", self.command)),
            task: self.command.clone(),
            next_at: Some(self.at.max(0) as u64),
            enabled: true,
            failures: 0,
            last_at: None,
            last: None,
        }
    }
}

/// The station side (the session registry): the words run as a new request on the device's live station.
pub trait CommandRunner: Send + Sync {
    /// It rings, or someone talks to it: the words wait.
    fn busy(&self, device: &str) -> bool;
    /// The words as a request on the device's station; false when no station of it took them.
    fn run(&self, device: &str, command: String) -> BoxFuture<'static, bool>;
}

/// «через 10 минут …», «в 18:30 …», «завтра в 9 утра …», «in ten minutes …»: the intent to put the rest off, by a
/// pack's words; None — not a delayed command (no time first, a day past tomorrow, or nothing after it). The words
/// come normalized (quick_commands.rs).
pub fn intent_in(words: &Words, text: &str) -> Option<Intent> {
    let said: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    let (when, end) = words.when_first(&said)?;
    let mut intent = Intent::new(CapabilityName::Later, "set");
    match when {
        When::After(seconds) => {
            intent.params.insert("after".into(), Value::from(seconds));
        }
        When::At { day, clock } if day <= 1 => {
            intent.params.insert("hours".into(), Value::from(clock.hours));
            intent.params.insert("minutes".into(), Value::from(clock.minutes));
            intent.params.insert("tomorrow".into(), Value::Bool(day == 1));
        }
        When::At { .. } => return None,
    }
    let command = said.get(end..).map(|rest| rest.join(" ")).unwrap_or_default();
    // «напомни …» has its own time and its own skill.
    if !words.later_command(&command) {
        return None;
    }
    intent.params.insert("command".into(), Value::String(command));
    Some(intent)
}

/// `intent_in` by the pack of the text's language (`commands::pack_for_text`).
pub fn intent_of(text: &str) -> Option<Intent> {
    commands::read_as(text, |words| intent_in(words, text))
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct LaterSkill {
    store: TimerRows<LaterCommand>,
    runner: RwLock<Option<Arc<dyn CommandRunner>>>,
    /// The owner told of a command not run (operations/station_watch.rs), once the app wires it.
    notice: OnceLock<Arc<dyn Fn(String) + Send + Sync>>,
    /// A message or a call waiting for its «да», per device, and until when.
    asked: Mutex<std::collections::HashMap<String, (LaterCommand, i64)>>,
    /// One edit of the store at a time: the tick and the person.
    edit: Mutex<()>,
    delivering: AtomicBool,
    stop: CancellationToken,
    /// The clock ticks it (`Rider`): its own loop stays off.
    ridden: AtomicBool,
}

impl LaterSkill {
    /// The delayed commands, on the clock: what `store` kept in the `state` table moves there once.
    pub fn new(store: StateStore<LaterCommand>) -> LaterSkill {
        LaterSkill {
            store: TimerRows::moving(store.db().clone(), rows::LATER, rows::DEVICE_PREFIX, &store),
            runner: RwLock::new(None),
            notice: OnceLock::new(),
            asked: Mutex::new(std::collections::HashMap::new()),
            edit: Mutex::new(()),
            delivering: AtomicBool::new(false),
            stop: CancellationToken::new(),
            ridden: AtomicBool::new(false),
        }
    }

    /// How the words run in their time: the session registry gives the live station of a device.
    pub fn attach_runner(&self, runner: Arc<dyn CommandRunner>) {
        *self.runner.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(runner);
    }

    /// How the owner hears of a command not run.
    pub fn set_notice(&self, notice: Arc<dyn Fn(String) + Send + Sync>) {
        let _ = self.notice.set(notice);
    }

    /// Every station's delayed commands, the soonest first, for the panel.
    pub fn all(&self) -> Vec<(String, LaterCommand)> {
        let mut all: Vec<(String, LaterCommand)> = self
            .store
            .devices()
            .into_iter()
            .flat_map(|device| self.store.get(&device).into_iter().map(move |command| (device.clone(), command)))
            .collect();
        all.sort_by_key(|(_, command)| command.at);
        all
    }

    /// The panel's «Снять»: whether there was such a command.
    pub fn remove(&self, id: &str) -> bool {
        let _edit = locked(&self.edit);
        for device in self.store.devices() {
            let commands = self.store.get(&device);
            if commands.iter().any(|command| command.id == id) {
                self.store.set(&device, commands.into_iter().filter(|command| command.id != id).collect());
                return true;
            }
        }
        false
    }

    /// Checks for due commands every 15 s until `stop`; inside the runtime. Ridden by the clock, it has no loop of
    /// its own.
    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let me = Arc::downgrade(self);
        let stop = self.stop.clone();
        let ridden = self.ridden.load(Ordering::SeqCst);
        tokio::spawn(async move {
            if ridden {
                return;
            }
            let mut ticks = tokio::time::interval(TICK);
            ticks.tick().await;
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = ticks.tick() => {}
                }
                let Some(later) = me.upgrade() else { break };
                later.deliver().await;
            }
        })
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// Runs what is due; a busy or offline station is tried again until the command is 10 minutes late.
    pub async fn deliver(&self) {
        let Some(runner) = self.runner.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone() else { return };
        if self.delivering.swap(true, Ordering::SeqCst) {
            return;
        }
        let now = now_ms() as i64;
        for device in self.store.devices() {
            let due: Vec<LaterCommand> =
                self.store.get(&device).into_iter().filter(|command| command.at <= now).collect();
            let mut gone = Vec::new();
            for command in due {
                if now - command.at > LATE_MS {
                    let language = command.language.as_str();
                    let late = commands::say_duration(language, (now - command.at) / MINUTE_MS * 60, true);
                    let text =
                        commands::say(language, "later.not_run", &[("late", &late), ("command", &command.command)]);
                    tracing::warn!(target: "later", "{device}: {text}");
                    if let Some(notice) = self.notice.get() {
                        notice(text);
                    }
                    gone.push(command.id);
                    continue;
                }
                if runner.busy(&device) {
                    continue;
                }
                if runner.run(&device, command.command.clone()).await {
                    tracing::info!(target: "later", "{device}: ran «{}»", command.command);
                    gone.push(command.id);
                }
            }
            if !gone.is_empty() {
                let _edit = locked(&self.edit);
                self.store
                    .set(&device, self.store.get(&device).into_iter().filter(|c| !gone.contains(&c.id)).collect());
            }
        }
        self.delivering.store(false, Ordering::SeqCst);
    }

    fn zone(context: &ExecutionContext) -> Tz {
        context
            .timezone
            .as_deref()
            .and_then(|zone| zone.parse().ok())
            .unwrap_or_else(|| DEFAULT_TIMEZONE.parse().unwrap_or(Tz::UTC))
    }

    /// «в 18:30», «завтра в 09:00»: when a command runs, where the station is, in a language.
    fn said_at(language: &str, at: i64, now: i64, zone: Tz) -> String {
        let wall =
            |ms: i64| Utc.timestamp_millis_opt(ms).single().and_then(|moment| wall_clock(moment, Some(zone.name())));
        match (wall(at), wall(now)) {
            (Some(at), Some(now)) => say_day_and_time(language, &at, &now),
            _ => String::new(),
        }
    }

    fn set(&self, intent: &Intent, context: &ExecutionContext) -> Outcome {
        let device = &context.device_tag;
        let language = context.language.as_str();
        let say = |id: &str| Outcome::speech(commands::say(language, id, &[]));
        let number = |key: &str| intent.params.get(key).and_then(Value::as_u64);
        let command = intent.params.get("command").and_then(Value::as_str).unwrap_or_default().to_string();
        let (now, zone) = (context.now.timestamp_millis(), LaterSkill::zone(context));
        let (at, when) = match number("after") {
            Some(seconds) => (now + seconds as i64 * 1000, say_in(language, seconds as i64)),
            None => {
                let tomorrow = intent.params.get("tomorrow").and_then(Value::as_bool).unwrap_or(false);
                let (hours, minutes) = (number("hours").unwrap_or(0) as u32, number("minutes").unwrap_or(0) as u32);
                let mut day = context.now.with_timezone(&zone).date_naive();
                if tomorrow {
                    day += Duration::days(1);
                }
                let wall = day.and_hms_opt(hours, minutes, 0);
                let Some(mut at) =
                    wall.and_then(|wall| zone.from_local_datetime(&wall).earliest()).map(|at| at.timestamp_millis())
                else {
                    return say("later.no_such_time");
                };
                // «в 7:30» said at 8:00: tomorrow's.
                if at <= now && !tomorrow {
                    at += DAY_MS;
                }
                (at, LaterSkill::said_at(language, at, now, zone))
            }
        };
        if at < now + MINUTE_MS {
            return say("later.too_soon");
        }
        if at > now + DAY_MS {
            return say("later.too_far");
        }
        if intent_of(&normalize(&command)).is_some() {
            return say("later.nested");
        }
        if self.store.get(device).len() >= PER_STATION {
            return Outcome::speech(commands::say(language, "later.too_many", &[("count", &PER_STATION.to_string())]));
        }
        let later = LaterCommand {
            id: format!("later-{now}"),
            command: command.clone(),
            at,
            set_at: now,
            language: language.to_string(),
        };
        let slots = [("when", when.as_str()), ("command", command.as_str())];
        // A message or a call: asked back first.
        if match_quick_command(&command).is_some_and(|heard| heard.intent.capability == CapabilityName::Calls) {
            locked(&self.asked).insert(device.clone(), (later, now + ASK_MS as i64));
            return Outcome {
                speech: Some(capitalized(&commands::say(language, "later.ask", &slots))),
                listen: true,
                continuation: Some(ContinuationRequest { capability: CapabilityName::Later, ttl_ms: ASK_MS }),
                ..Outcome::default()
            };
        }
        self.keep(device, later);
        Outcome::speech(commands::say(language, "later.set", &slots))
    }

    fn keep(&self, device: &str, later: LaterCommand) {
        let _edit = locked(&self.edit);
        let mut commands = self.store.get(device);
        commands.push(later);
        self.store.set(device, commands);
    }

    /// The answer to «Верно?», said in the answer's language.
    fn answer(&self, context: &ExecutionContext) -> Outcome {
        let say = |id: &str| Outcome::speech(commands::say(&context.language, id, &[]));
        let asked = locked(&self.asked).remove(&context.device_tag);
        let Some((later, until)) = asked.filter(|(_, until)| *until >= context.now.timestamp_millis()) else {
            return say("later.nothing_asked");
        };
        // The words of yes of the answer's language (its command pack's `yes`), else English.
        if commands::pack_or_english(&context.language).words.says_yes(&normalize(&context.text)) {
            let _ = until;
            self.keep(&context.device_tag, later);
            return say("later.confirmed");
        }
        say("later.declined")
    }

    /// Cancels the command put off last, or all of them.
    fn cancel(&self, context: &ExecutionContext, all: bool) -> Outcome {
        let (device, language) = (context.device_tag.as_str(), context.language.as_str());
        let _edit = locked(&self.edit);
        let mut kept = self.store.get(device);
        if kept.is_empty() {
            return Outcome::speech(commands::say(language, "later.none", &[]));
        }
        if all {
            let count = kept.len() as u64;
            self.store.set(device, Vec::new());
            return Outcome::speech(commands::count(language, "later.cancelled_all", count));
        }
        kept.sort_by_key(|command| command.set_at);
        let last = kept.pop().map(|command| command.command).unwrap_or_default();
        self.store.set(device, kept);
        Outcome::speech(commands::say(language, "later.cancelled", &[("command", &last)]))
    }

    fn list(&self, context: &ExecutionContext) -> Outcome {
        let language = context.language.as_str();
        let mut kept = self.store.get(&context.device_tag);
        if kept.is_empty() {
            return Outcome::speech(commands::say(language, "later.empty", &[]));
        }
        kept.sort_by_key(|command| command.at);
        let (now, zone) = (context.now.timestamp_millis(), LaterSkill::zone(context));
        let said: Vec<String> = kept
            .iter()
            .map(|command| {
                let when = LaterSkill::said_at(language, command.at, now, zone);
                commands::say(language, "later.item", &[("when", &when), ("command", &command.command)])
            })
            .collect();
        Outcome::speech(commands::say(language, "later.list", &[("items", &said.join(", "))]))
    }
}

/// The clock's one tick runs the delayed commands; «Расписание» removes one through here, and has nothing to switch.
impl Rider for LaterSkill {
    fn source(&self) -> &'static str {
        rows::LATER
    }

    fn ride(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.deliver())
    }

    fn on_the_clock(&self, _nudge: Nudge) {
        self.ridden.store(true, Ordering::SeqCst);
    }

    fn switch(&self, _timer: &Timer, _on: bool) -> Result<(), String> {
        Err(crate::tr!("Отложенную команду можно только снять."))
    }

    fn remove(&self, timer: &Timer) -> Result<bool, String> {
        let id = timer.data.get("id").and_then(Value::as_str).unwrap_or_default();
        Ok(self.remove(id))
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

impl OwnSkill for LaterSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Later
    }

    fn verified(&self, _intent: &Intent) -> bool {
        // Speech only; what runs later is verified as it runs.
        true
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        let outcome = match intent.action.as_str() {
            "set" => self.set(intent, context),
            "continue" => self.answer(context),
            "cancel" => self.cancel(context, false),
            "cancelAll" => self.cancel(context, true),
            "list" => self.list(context),
            _ => Outcome::speech(commands::say(&context.language, "later.unknown", &[])),
        };
        Box::pin(async move { Ok(outcome) })
    }
}

/// `/api/v1/later`: the delayed commands for the panel — whoever sees the station sees them, a person at home cancels
/// one.
pub fn routes<S: crate::skills::RouteNeeds>() -> axum::Router<S> {
    use crate::core::identity::permissions::STATION_VIEW;
    use crate::platform::http::{ok, ApiError, ApiResult, Caller, Zone};
    use axum::extract::Path;
    use axum::routing::{delete, get};

    async fn list(Uses(skills): Uses<Arc<SkillsService>>, caller: Caller) -> ApiResult<Value> {
        caller.permitted(STATION_VIEW)?;
        let commands: Vec<Value> = skills
            .later
            .all()
            .into_iter()
            .map(|(device, command)| {
                serde_json::json!({ "id": command.id, "device": device, "command": command.command, "at": command.at })
            })
            .collect();
        Ok(ok(Value::Array(commands)))
    }

    async fn remove(
        Uses(skills): Uses<Arc<SkillsService>>,
        caller: Caller,
        Path(id): Path<String>,
    ) -> ApiResult<Value> {
        caller.zone_at_least(Zone::Home)?;
        caller.permitted(STATION_VIEW)?;
        if !skills.later.remove(&id) {
            return Err(ApiError::not_found(crate::tr!("Нет отложенной команды {id}.", id = id)));
        }
        Ok(ok(Value::Bool(true)))
    }

    axum::Router::new().route("/api/v1/later", get(list)).route("/api/v1/later/{id}", delete(remove))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Db;
    use std::sync::atomic::AtomicUsize;

    fn context(text: &str) -> ExecutionContext {
        let mut context = ExecutionContext::new("kitchen", Utc::now());
        context.text = text.into();
        context.timezone = Some("Europe/Moscow".into());
        context.language = "ru".into();
        context
    }

    fn english(text: &str) -> ExecutionContext {
        ExecutionContext { language: "en".into(), ..context(text) }
    }

    #[test]
    fn reads_when_and_what_to_put_off() {
        let after = intent_of("через 10 минут выключи свет").unwrap();
        assert_eq!(
            (after.params["after"].as_u64(), after.params["command"].as_str()),
            (Some(600), Some("выключи свет"))
        );
        let clock = intent_of("в 18:30 включи радио").unwrap();
        assert_eq!((clock.params["hours"].as_u64(), clock.params["minutes"].as_u64()), (Some(18), Some(30)));
        let tomorrow = intent_of("завтра в 9 утра включи радио").unwrap();
        assert_eq!(tomorrow.params["tomorrow"], Value::Bool(true));
        assert!(intent_of("через сколько обед").is_none());
        assert!(intent_of("в спальне включи свет").is_none());
        assert!(intent_of("через 5 минут напомни купить хлеб").is_none(), "the reminders' own");
        assert!(intent_of("через 10 минут").is_none(), "nothing to put off");
    }

    #[tokio::test]
    async fn puts_off_asks_back_for_a_message_and_cancels() {
        let later = LaterSkill::new(StateStore::open(Arc::new(Db::memory()), "later_commands"));
        let run = |text: &str| {
            let intent = intent_of(text).unwrap();
            later.set(&intent, &context(text))
        };
        assert_eq!(
            run("через 10 минут выключи свет").speech.as_deref(),
            Some("Хорошо, через 10 минут: «выключи свет».")
        );
        assert_eq!(later.store.get("kitchen").len(), 1);
        // Sooner than a minute, further than a day, one inside another.
        assert_eq!(run("через 30 секунд выключи свет").speech.as_deref(), Some("Отложить можно на минуту и больше."));
        assert!(run("через 25 часов выключи свет").speech.unwrap().contains("Дальше суток"));
        assert!(run("через 10 минут через 5 минут выключи свет").speech.unwrap().contains("без второго времени"));
        // A message: asked back, kept only after «да».
        let asked = run("через 10 минут передай маме купи хлеба");
        assert_eq!(asked.speech.as_deref(), Some("Через 10 минут: «передай маме купи хлеба». Верно?"));
        assert!(asked.listen && asked.continuation.is_some());
        assert_eq!(later.store.get("kitchen").len(), 1);
        assert_eq!(later.answer(&context("да")).speech.as_deref(), Some("Хорошо, отложено."));
        assert_eq!(later.store.get("kitchen").len(), 2);
        run("через 10 минут позвони маме");
        assert_eq!(later.answer(&context("нет")).speech.as_deref(), Some("Не откладываю."));
        assert_eq!(later.answer(&context("да")).speech.as_deref(), Some("Подтверждать нечего."));
        assert_eq!(later.store.get("kitchen").len(), 2);
        // What is put off, and cancelling.
        let list = later.list(&context("что отложено")).speech.unwrap();
        assert!(
            list.starts_with("Отложено: «выключи свет» ") && list.contains(", «передай маме купи хлеба» "),
            "{list}"
        );
        let cancel = |all: bool| later.cancel(&context("отмени отложенное"), all).speech.unwrap();
        assert_eq!(cancel(false), "Отменено: «передай маме купи хлеба».");
        assert_eq!(cancel(true), "Отменена 1 отложенная команда.");
        assert_eq!(cancel(true), "Отложенных команд нет.");
        assert_eq!(later.list(&context("что отложено")).speech.as_deref(), Some("Ничего не отложено."));
        assert_eq!(commands::count("ru", "later.cancelled_all", 3), "Отменены 3 отложенные команды.");
        assert_eq!(commands::count("ru", "later.cancelled_all", 5), "Отменено 5 отложенных команд.");
    }

    #[tokio::test]
    async fn puts_off_asks_back_and_cancels_in_english() {
        let later = LaterSkill::new(StateStore::open(Arc::new(Db::memory()), "later_commands"));
        let run = |text: &str| {
            let intent = intent_of(text).unwrap();
            later.set(&intent, &english(text)).speech.unwrap()
        };
        assert_eq!(run("in 10 minutes turn off the light"), "OK, in 10 minutes: “turn off the light”.");
        assert_eq!(later.store.get("kitchen")[0].language, "en");
        assert_eq!(run("in 30 seconds turn off the light"), "A command can be delayed by a minute or more.");
        assert_eq!(
            run("in 25 hours turn off the light"),
            "I don't delay commands by more than a day. Set a reminder instead."
        );
        assert_eq!(
            run("in 10 minutes in 5 minutes turn off the light"),
            "Only the command itself can be delayed, without a second time."
        );
        // A call: asked back; the English pack's words of yes keep it.
        assert_eq!(run("in 10 minutes call mom"), "In 10 minutes: “call mom”. Is that right?");
        assert_eq!(later.answer(&english("yes, that's right")).speech.as_deref(), Some("OK, it's set."));
        assert_eq!(later.answer(&english("yes")).speech.as_deref(), Some("There's nothing to confirm."));
        run("in 10 minutes call mom");
        assert_eq!(later.answer(&english("no")).speech.as_deref(), Some("OK, I won't delay it."));
        let list = later.list(&english("what's postponed")).speech.unwrap();
        assert!(
            list.starts_with("Delayed commands: “turn off the light” ") && list.contains(", “call mom” "),
            "{list}"
        );
        assert_eq!(
            later.cancel(&english("cancel the delayed command"), false).speech.as_deref(),
            Some("Cancelled: “call mom”.")
        );
        assert_eq!(
            later.cancel(&english("cancel all delayed commands"), true).speech.as_deref(),
            Some("Cancelled 1 delayed command.")
        );
        assert_eq!(
            later.cancel(&english("cancel all delayed commands"), true).speech.as_deref(),
            Some("There are no delayed commands.")
        );
        assert_eq!(later.list(&english("what's postponed")).speech.as_deref(), Some("Nothing is delayed."));
    }

    #[test]
    fn says_when_a_command_runs_where_the_station_is() {
        let zone: Tz = "Europe/Moscow".parse().unwrap();
        // 14:00 in Moscow.
        let now = Utc.with_ymd_and_hms(2026, 11, 1, 11, 0, 0).unwrap().timestamp_millis();
        let at = |hours: i64| now + hours * 3_600_000;
        assert_eq!(LaterSkill::said_at("ru", at(4), now, zone), "в 18:00");
        assert_eq!(LaterSkill::said_at("ru", at(19), now, zone), "завтра в 09:00");
        assert_eq!(LaterSkill::said_at("en", at(4), now, zone), "at 18:00");
        assert_eq!(LaterSkill::said_at("en", at(19), now, zone), "tomorrow at 09:00");
    }

    #[test]
    fn a_command_kept_before_its_language_was_kept_is_russian() {
        let old = serde_json::json!({"id": "later-1", "command": "выключи свет", "at": 2, "setAt": 1});
        let read: LaterCommand = serde_json::from_value(old).unwrap();
        assert_eq!(read.language, "ru");
    }

    #[test]
    fn every_later_reply_is_in_both_built_in_packs() {
        let lines = [
            "set",
            "ask",
            "no_such_time",
            "too_soon",
            "too_far",
            "nested",
            "too_many",
            "nothing_asked",
            "confirmed",
            "declined",
            "none",
            "cancelled",
            "empty",
            "list",
            "item",
            "unknown",
            "not_run",
        ];
        for language in ["ru", "en"] {
            let pack = commands::pack(language).unwrap();
            for id in lines {
                assert!(pack.say.line(&format!("later.{id}")).is_some(), "{language}: later.{id}");
            }
            assert!(pack.say.plural("later.cancelled_all", language, 2).is_some(), "{language}: later.cancelled_all");
        }
    }

    #[derive(Default)]
    struct Station {
        ran: Mutex<Vec<String>>,
        busy: AtomicBool,
        calls: AtomicUsize,
    }

    impl CommandRunner for Station {
        fn busy(&self, _: &str) -> bool {
            self.busy.load(Ordering::Relaxed)
        }
        fn run(&self, _: &str, command: String) -> BoxFuture<'static, bool> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.ran.lock().unwrap().push(command);
            Box::pin(async { true })
        }
    }

    #[tokio::test]
    async fn runs_what_is_due_waits_for_a_busy_station_and_drops_what_is_too_late() {
        let later = LaterSkill::new(StateStore::open(Arc::new(Db::memory()), "later_commands"));
        let station = Arc::new(Station::default());
        later.attach_runner(station.clone());
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        let heard = told.clone();
        later.set_notice(Arc::new(move |text| heard.lock().unwrap().push(text)));
        let now = now_ms() as i64;
        let command = |id: &str, words: &str, ago: i64, language: &str| LaterCommand {
            id: id.into(),
            command: words.into(),
            at: now - ago,
            set_at: now - 600_000,
            language: language.into(),
        };
        later.store.set(
            "kitchen",
            vec![
                command("a", "выключи свет", 1_000, "ru"),
                command("b", "включи радио", 30 * MINUTE_MS, "ru"),
                command("c", "turn on the radio", 75 * MINUTE_MS, "en"),
            ],
        );
        // Busy: nothing runs, the late ones are dropped and the owner told, each in the language it was said in.
        station.busy.store(true, Ordering::Relaxed);
        later.deliver().await;
        assert_eq!(station.calls.load(Ordering::Relaxed), 0);
        assert_eq!(later.store.get("kitchen").len(), 1);
        assert_eq!(
            *told.lock().unwrap(),
            [
                "Отложенная команда «включи радио» не выполнена: опоздала на 30 минут. DuoWave не работал или колонка \
                 была занята.",
                "The delayed command “turn on the radio” didn't run: it was 1 hour 15 minutes late. DuoWave was off or \
                 the speaker was busy.",
            ]
        );
        // Free: it runs and goes.
        station.busy.store(false, Ordering::Relaxed);
        later.deliver().await;
        assert_eq!(*station.ran.lock().unwrap(), ["выключи свет"]);
        assert!(later.store.get("kitchen").is_empty());
    }
}
