//! Our reminders: a scheduler that, when the time comes, speaks on the station without a question (as the debug
//! API's say). That speech is not yet checked as a reminder (experiment 2), so reminders go to Yandex (its push)
//! while Yandex is on the route; ROUTES=reminders=own makes them ours. A reminder is said in the language it was set
//! in; the replies, in the language of the phrase they answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration as StdDuration;

use bytes::Bytes;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::alarms_skill::{zoned_clock, DEFAULT_TIMEZONE};
use super::clock_skill::{say_day_and_time, say_in, wall_clock};
use crate::core::private::Private;
use crate::ear::command::new_timer_id;
use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands::{self, When, Words};
use crate::skills::js;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};
use crate::storage::StateStore;
use crate::utils::time::now_ms;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredReminder {
    pub id: String,
    /// When to say it, ms since the epoch.
    pub at: i64,
    pub text: String,
    /// The language it was set in, and is said in.
    #[serde(default = "set_in_russian")]
    pub language: String,
}

/// The language of a reminder kept before reminders kept theirs: all of those were set in Russian.
fn set_in_russian() -> String {
    "ru".to_string()
}

/// Recorded audio played after the words (a contact's voice message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioClip {
    pub audio: Bytes,
    /// For the answer's text and the journal.
    pub label: String,
}

/// Speaks a text on a device now (`*`: on whichever station is connected), with recorded audio after it if given;
/// false when no such station is connected (or it could not speak).
pub trait Speaker: Send + Sync {
    fn say(&self, device_tag: String, text: String, clip: Option<AudioClip>) -> BoxFuture<'static, bool>;

    /// The same for words that are only said (core/private.rs): the request, the logs and the journals get their line.
    /// A speaker that has no such way says nothing, so the words are never kept by mistake.
    fn say_private(
        &self,
        device_tag: String,
        text: String,
        clip: Option<AudioClip>,
        private: Private,
    ) -> BoxFuture<'static, bool> {
        let _ = (device_tag, text, clip, private);
        Box::pin(async { false })
    }
}

const CHECK_MS: u64 = 15_000;
/// A reminder the device was offline for is tried this long, then dropped.
const GIVE_UP_MS: i64 = 6 * 3_600_000;

/// When and what to remind of.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedReminder {
    /// Milliseconds since the epoch, as the TS computed them, in floating point: a duration said in any number of
    /// hours neither overflows nor wraps into the past, and `set` turns down a moment no Date holds.
    pub at: f64,
    pub text: String,
    /// The person named a clock time: it is said back, not how long is left (28.12: «в 1:37» came back as «через 2
    /// минуты», and nobody could tell whether it was heard right).
    pub by_clock: bool,
}

/// Milliseconds since the epoch of a wall-clock time in a day `day_shift` days on, at an offset.
fn wall_ms(year: i32, month: u32, day: u32, day_shift: i64, hours: u32, minutes: u32, offset_seconds: i32) -> i64 {
    let date = NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default() + Duration::days(day_shift);
    date.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc().timestamp_millis()
        + (i64::from(hours) * 60 + i64::from(minutes)) * 60_000
        - i64::from(offset_seconds) * 1000
}

/// The longest «what» the quick rule takes as said; longer speech, with its «как его, погоди», is the model's to
/// sum up (`quick_request`).
const QUICK_TEXT_WORDS: usize = 10;

/// The moment of a «when» said at `now` where the station is: a clock time that has passed today is tomorrow's.
fn moment(when: When, now: DateTime<Utc>, timezone: &str) -> f64 {
    let now_ms = now.timestamp_millis();
    match when {
        When::After(seconds) => now_ms as f64 + seconds as f64 * 1000.0,
        When::At { day, clock } => {
            let wall = zoned_clock(now, timezone);
            let mut at = wall_ms(wall.year, wall.month, wall.day, day, clock.hours, clock.minutes, wall.offset_seconds);
            if at <= now_ms && day == 0 {
                at += 86_400_000;
            }
            at as f64
        }
    }
}

/// «через 5 минут выключить чайник», «in ten minutes to turn off the kettle»: the time and what to remind of, by a
/// pack's words; None without a time. The words around the time that change nothing («где-то», «around») are skipped.
pub fn parse_reminder_in(words: &Words, request: &str, now: DateTime<Utc>, timezone: &str) -> Option<ParsedReminder> {
    let read = words.read_request(&words.plain(request))?;
    let by_clock = matches!(read.when, When::At { .. });
    Some(ParsedReminder { at: moment(read.when, now, timezone), text: read.text, by_clock })
}

/// `parse_reminder_in` by the pack of the request's language (`commands::pack_for_text`).
pub fn parse_reminder(request: &str, now: DateTime<Utc>, timezone: &str) -> Option<ParsedReminder> {
    let request = commands::normalize(request);
    commands::read_as(&request, |words| parse_reminder_in(words, &request, now, timezone))
}

/// A request the quick rule may take, by a pack's words: a time they read and a short «what». The request with its
/// time first, as the skill reads it back; none — the model's, which sets the reminder with its tool: a time said some
/// other way, or speech too long to say back as it is.
pub fn quick_request_in(words: &Words, request: &str) -> Option<String> {
    let read = words.read_request(request)?;
    (read.text.split(' ').count() <= QUICK_TEXT_WORDS).then_some(read.time_first)
}

/// `quick_request_in` by the pack of the request's language.
pub fn quick_request(request: &str) -> bool {
    let request = commands::normalize(request);
    commands::read_as(&request, |words| quick_request_in(words, &request)).is_some()
}

pub struct RemindersSkill {
    store: StateStore<StoredReminder>,
    speaker: RwLock<Option<Arc<dyn Speaker>>>,
    delivering: AtomicBool,
    stop: CancellationToken,
}

impl RemindersSkill {
    pub fn new(store: StateStore<StoredReminder>) -> RemindersSkill {
        RemindersSkill {
            store,
            speaker: RwLock::new(None),
            delivering: AtomicBool::new(false),
            stop: CancellationToken::new(),
        }
    }

    /// How reminders are said: the session registry gives the live station of a device.
    pub fn attach_speaker(&self, speaker: Arc<dyn Speaker>) {
        *self.speaker.write().unwrap() = Some(speaker);
    }

    /// Checks for due reminders every 15 s until `stop`; inside the runtime.
    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let reminders = Arc::downgrade(self);
        let stop = self.stop.clone();
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(StdDuration::from_millis(CHECK_MS));
            ticks.tick().await;
            loop {
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = ticks.tick() => {}
                }
                let Some(reminders) = reminders.upgrade() else { break };
                reminders.deliver().await;
            }
        })
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    fn run(&self, intent: &Intent, context: &ExecutionContext) -> anyhow::Result<Outcome> {
        /// A card's rows: at most this many, each at most `ROW_TEXT` characters.
        const ROWS: usize = 20;
        const ROW_TEXT: usize = 80;
        let cut = |text: &str| -> String { text.chars().take(ROW_TEXT).collect() };
        let device = context.device_tag.as_str();
        let now = context.now;
        let timezone = context.timezone.as_deref().filter(|zone| !zone.is_empty()).unwrap_or(DEFAULT_TIMEZONE);
        let language = context.language.as_str();
        let say = |id: &str, slots: &[(&str, &str)]| Outcome::speech(commands::say(language, id, slots));
        Ok(match intent.action.as_str() {
            "set" => {
                let Some(parsed) = self.parse(&intent.params, now, timezone, language) else {
                    return Ok(say("reminders.ask", &[]));
                };
                // A moment no Date holds (any number of hours may be said): the TS's Intl threw «Invalid time
                // value» for it, though only after keeping the reminder; nothing is kept here.
                let Some(at) = js::date(parsed.at).map(|moment| moment.timestamp_millis()) else {
                    anyhow::bail!("Invalid time value");
                };
                let (Some(clock), Some(today)) = (at_clock(at, timezone), wall_clock(now, Some(timezone))) else {
                    anyhow::bail!("Invalid time value")
                };
                let mut reminders = self.store.get(device);
                reminders.push(StoredReminder {
                    id: new_timer_id(),
                    at,
                    text: parsed.text.clone(),
                    language: language.to_string(),
                });
                self.store.set(device, reminders);
                let in_seconds = js::round((at - now.timestamp_millis()) as f64 / 1000.0) as i64;
                let when = if in_seconds < 6 * 3600 && !parsed.by_clock {
                    say_in(language, in_seconds)
                } else {
                    say_day_and_time(language, &clock, &today)
                };
                // Its card, as an alarm's: the time large, the reminder's words and when under it; the list is `rows`
                // (docs/plans/landing-chat-tasks.md §4.3 as built, check LC18 of landing-chat-tasks-checks.md).
                let cap: String = format!("{} · {when}", cut(&parsed.text)).chars().take(120).collect();
                let card = json!({ "big": clock.format("%H:%M").to_string(), "cap": cap });
                Outcome { card: Some(card), ..say("reminders.set", &[("when", &when)]) }
            }
            "list" => {
                let mut reminders = self.store.get(device);
                if reminders.is_empty() {
                    return Ok(say("reminders.none", &[]));
                }
                reminders.sort_by_key(|reminder| reminder.at);
                let today = wall_clock(now, Some(timezone));
                let said: Option<Vec<String>> = reminders
                    .iter()
                    .map(|reminder| {
                        let when = say_day_and_time(language, &at_clock(reminder.at, timezone)?, today.as_ref()?);
                        Some(commands::say(language, "reminders.item", &[("when", &when), ("text", &reminder.text)]))
                    })
                    .collect();
                let Some(said) = said else { anyhow::bail!("Invalid time value") };
                let rows: Option<Vec<Value>> = reminders
                    .iter()
                    .take(ROWS)
                    .map(|reminder| {
                        let when = say_day_and_time(language, &at_clock(reminder.at, timezone)?, today.as_ref()?);
                        Some(json!({ "text": cut(&reminder.text), "value": cut(&when) }))
                    })
                    .collect();
                let card = rows.map(|rows| json!({ "rows": rows }));
                Outcome { card, ..say("reminders.list", &[("items", &said.join(", "))]) }
            }
            "cancel" => {
                let Some(which) = js::string_param(&intent.params, "which").filter(|which| !which.trim().is_empty())
                else {
                    self.store.set(device, Vec::new());
                    return Ok(say("reminders.cancelled", &[]));
                };
                let mut reminders = self.store.get(device);
                let found = named(&reminders, which, timezone);
                match found.as_slice() {
                    [] if reminders.is_empty() => say("reminders.none", &[]),
                    [] => say("reminders.no_such", &[("text", which.trim())]),
                    [id] => {
                        let at = reminders.iter().position(|reminder| reminder.id == *id).unwrap_or_default();
                        let gone = reminders.remove(at);
                        self.store.set(device, reminders);
                        say("reminders.cancelled_one", &[("text", &gone.text)])
                    }
                    several => {
                        let lines: Vec<String> = reminders
                            .iter()
                            .filter(|reminder| several.contains(&reminder.id))
                            .map(|reminder| {
                                let clock = at_clock(reminder.at, timezone);
                                let clock = clock.map(|clock| clock.format("%Y-%m-%d %H:%M ").to_string());
                                format!("{}{}", clock.unwrap_or_default(), reminder.text)
                            })
                            .collect();
                        let facts = format!(
                            "Nothing was cancelled: several reminders fit. Ask which one, by its time.\n{}",
                            lines.join("\n")
                        );
                        Outcome { data: Some(facts), ..Outcome::default() }
                    }
                }
            }
            other => anyhow::bail!("reminders: unknown action {other}"),
        })
    }

    /// The reminder of an intent: a request read in the phrase's language (the quick rule's, its time first), or the
    /// model's text with its seconds, its clock time, its date.
    fn parse(
        &self,
        params: &Map<String, Value>,
        now: DateTime<Utc>,
        timezone: &str,
        language: &str,
    ) -> Option<ParsedReminder> {
        if let Some(request) = js::string_param(params, "request") {
            let request = commands::normalize(request);
            return commands::pack(language)
                .and_then(|pack| parse_reminder_in(&pack.words, &request, now, timezone))
                .or_else(|| parse_reminder(&request, now, timezone));
        }
        let text = js::string_param(params, "text").filter(|text| !text.is_empty())?;
        if let Some(in_seconds) = js::number_param(params, "inSeconds") {
            let at = now.timestamp_millis() as f64 + in_seconds * 1000.0;
            return Some(ParsedReminder { at, text: text.into(), by_clock: false });
        }
        let at = js::string_param(params, "at")?;
        let Some(date) = js::string_param(params, "date") else {
            let clock = crate::skills::text::parse_clock(at)?;
            let at = moment(When::At { day: 0, clock }, now, timezone);
            return Some(ParsedReminder { at, text: text.into(), by_clock: true });
        };
        let numbers =
            |text: &str, separator: char| -> Vec<f64> { text.split(separator).map(js::string_to_number).collect() };
        let (day, time) = (numbers(date, '-'), numbers(at, ':'));
        if day.len() < 3 || time.len() < 2 || day.iter().chain(&time).any(|n| !n.is_finite()) {
            return None;
        }
        let clock = zoned_clock(now, timezone);
        let midnight = NaiveDate::from_ymd_opt(day[0] as i32, day[1] as u32, day[2] as u32)?;
        let at = midnight.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis() as f64
            + (time[0] * 60.0 + time[1]) * 60_000.0
            - f64::from(clock.offset_seconds) * 1000.0;
        Some(ParsedReminder { at, text: text.into(), by_clock: true })
    }

    /// Says what is due; a device that is offline is tried again until GIVE_UP_MS.
    pub async fn deliver(&self) {
        let Some(speaker) = self.speaker.read().unwrap().clone() else { return };
        if self.delivering.swap(true, Ordering::SeqCst) {
            return;
        }
        let now = now_ms() as i64;
        for device in self.store.devices() {
            let due: Vec<StoredReminder> = self.store.get(&device).into_iter().filter(|r| r.at <= now).collect();
            if due.is_empty() {
                continue;
            }
            let mut said = Vec::new();
            for reminder in due {
                let text = commands::say(&reminder.language, "reminders.fired", &[("text", &reminder.text)]);
                if speaker.say(device.clone(), text, None).await {
                    said.push(reminder.id);
                } else if now - reminder.at > GIVE_UP_MS {
                    tracing::warn!(
                        target: "reminders",
                        "reminder \"{}\" for {device}: the station was offline for {} h, dropped",
                        reminder.text,
                        GIVE_UP_MS / 3_600_000
                    );
                    said.push(reminder.id);
                }
            }
            if !said.is_empty() {
                self.store
                    .set(&device, self.store.get(&device).into_iter().filter(|r| !said.contains(&r.id)).collect());
            }
        }
        self.delivering.store(false, Ordering::SeqCst);
    }
}

/// The reminders a person's words name, by their ids: those that share the most words with them, a clock time among
/// the words. None shares any: an empty list; one that is named exactly is alone in it.
fn named(reminders: &[StoredReminder], which: &str, timezone: &str) -> Vec<String> {
    let clocks: Vec<String> = which
        .split(|c: char| !c.is_ascii_digit() && c != ':')
        .filter_map(|word| word.split_once(':'))
        .filter_map(|(hours, minutes)| Some((hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?)))
        .map(|(hours, minutes)| format!("{hours:02}:{minutes:02}"))
        .collect();
    let words = crate::memory::text::stems(which);
    let shared = |reminder: &StoredReminder| {
        let text = crate::memory::text::stems(&reminder.text);
        let clock = at_clock(reminder.at, timezone).map(|clock| clock.format("%H:%M").to_string());
        words.iter().filter(|word| text.contains(word)).count()
            + clocks.iter().filter(|said| Some(*said) == clock.as_ref()).count()
    };
    let most = reminders.iter().map(shared).max().unwrap_or(0);
    reminders.iter().filter(|_| most > 0).filter(|one| shared(one) == most).map(|one| one.id.clone()).collect()
}

/// The wall clock of a moment where the station is; None where no Date holds it, as no Intl formats it.
fn at_clock(at: i64, timezone: &str) -> Option<NaiveDateTime> {
    wall_clock(js::date(at as f64)?, Some(timezone))
}

impl OwnSkill for RemindersSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Reminders
    }

    fn verified(&self, _intent: &Intent) -> bool {
        false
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
    use serde_json::json;
    use std::sync::Mutex;

    fn now() -> DateTime<Utc> {
        // 14:00 in Dubai.
        "2026-11-01T10:00:00Z".parse().unwrap()
    }

    fn utc(year: i32, month: u32, day: u32, hours: u32, minutes: u32) -> f64 {
        wall_ms(year, month, day, 0, hours, minutes, 0) as f64
    }

    #[test]
    fn reads_when_and_what() {
        let base = now().timestamp_millis() as f64;
        let parsed = |text: &str| parse_reminder(text, now(), "Asia/Dubai");
        assert_eq!(
            parsed("через 5 минут выключить чайник"),
            Some(ParsedReminder {
                at: base + 300_000.0, text: "выключить чайник".into(), by_clock: false
            })
        );
        assert_eq!(
            parsed("через минуту что пора идти"),
            Some(ParsedReminder { at: base + 60_000.0, text: "пора идти".into(), by_clock: false })
        );
        assert_eq!(
            parsed("завтра в 9 утра купить хлеб"),
            Some(ParsedReminder { at: utc(2026, 11, 2, 5, 0), text: "купить хлеб".into(), by_clock: true })
        );
        assert_eq!(
            parsed("в 15:30 позвонить маме"),
            Some(ParsedReminder {
                at: utc(2026, 11, 1, 11, 30), text: "позвонить маме".into(), by_clock: true
            })
        );
        assert_eq!(parsed("купить хлеб"), None);
        // Live (06.12): «где-то» before «в» answered «Скажите, когда напомнить».
        assert_eq!(
            parsed("завтра где-то в 12:00 зарегаться в discord"),
            Some(ParsedReminder {
                at: utc(2026, 11, 2, 8, 0), text: "зарегаться в discord".into(), by_clock: true
            })
        );
        assert_eq!(
            parsed("завтра часов в 9 утра купить хлеб"),
            Some(ParsedReminder { at: utc(2026, 11, 2, 5, 0), text: "купить хлеб".into(), by_clock: true })
        );
        assert_eq!(
            parsed("примерно через 5 минут выключить чайник"),
            Some(ParsedReminder {
                at: base + 300_000.0, text: "выключить чайник".into(), by_clock: false
            })
        );
    }

    #[test]
    fn leaves_to_the_model_what_it_reads_badly() {
        assert!(quick_request("через минуту выключить чайник"));
        assert!(quick_request("завтра где-то в 12 зарегаться в discord"));
        assert!(!quick_request("про счета"), "no time");
        assert!(!quick_request("к обеду позвонить маме"), "a time said some other way");
        assert!(
            !quick_request(
                "завтра где-то в 12:00 чтобы я сделал этот как его сейчас секунду секунду погоди погоди погоди чтобы \
                 я зарегался в discord"
            ),
            "speech too long to say back as it is"
        );
    }

    struct Station {
        online: AtomicBool,
        said: Mutex<Vec<String>>,
    }

    impl Speaker for Arc<Station> {
        fn say(&self, _device: String, text: String, _clip: Option<AudioClip>) -> BoxFuture<'static, bool> {
            let online = self.online.load(Ordering::SeqCst);
            if online {
                self.said.lock().unwrap().push(text);
            }
            Box::pin(async move { online })
        }
    }

    fn set(params: Value) -> Intent {
        Intent {
            capability: CapabilityName::Reminders,
            action: "set".into(),
            params: params.as_object().cloned().unwrap(),
        }
    }

    fn context(language: &str, now: DateTime<Utc>) -> ExecutionContext {
        let mut context = ExecutionContext::new("h:test", now);
        context.timezone = Some("Asia/Dubai".into());
        context.language = language.into();
        context
    }

    fn station(online: bool) -> Arc<Station> {
        Arc::new(Station { online: AtomicBool::new(online), said: Mutex::new(Vec::new()) })
    }

    #[tokio::test]
    async fn says_a_due_reminder_on_the_station_and_keeps_one_for_an_offline_station() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let station = station(false);
        skill.attach_speaker(Arc::new(station.clone()));
        let context = context("ru", Utc::now() - Duration::seconds(2));
        let set = skill.execute(&set(json!({"text": "выключить чайник", "inSeconds": 1})), &context).await.unwrap();
        assert_eq!(set.speech.as_deref(), Some("Хорошо, напомню через 1 секунду."));
        skill.deliver().await;
        assert_eq!(skill.store.get("h:test").len(), 1);
        station.online.store(true, Ordering::SeqCst);
        skill.deliver().await;
        assert_eq!(*station.said.lock().unwrap(), ["Напоминаю: выключить чайник."]);
        assert!(skill.store.get("h:test").is_empty());
        skill.stop();
    }

    #[tokio::test]
    async fn lists_and_cancels_with_the_day_and_time_where_the_station_is() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let context = context("ru", now());
        let said = |outcome: anyhow::Result<Outcome>| outcome.unwrap().speech.unwrap_or_default();
        let tomorrow = skill.execute(&set(json!({"request": "завтра в 9 утра купить хлеб"})), &context).await;
        assert_eq!(said(tomorrow), "Хорошо, напомню завтра в 09:00.");
        let dated =
            skill.execute(&set(json!({"text": "полить цветы", "at": "15:30", "date": "2026-11-01"})), &context).await;
        assert_eq!(said(dated), "Хорошо, напомню в 15:30.", "a clock time is said back as one");
        let tonight = skill.execute(&set(json!({"text": "закрыть окна", "at": "23:00"})), &context).await;
        assert_eq!(said(tonight), "Хорошо, напомню в 23:00.");
        let list = skill.execute(&Intent::new(CapabilityName::Reminders, "list"), &context).await;
        assert_eq!(said(list), "Напоминания: в 15:30 полить цветы, в 23:00 закрыть окна, завтра в 09:00 купить хлеб.");
        let cancel = skill.execute(&Intent::new(CapabilityName::Reminders, "cancel"), &context).await;
        assert_eq!(said(cancel), "Напоминания отменены.");
        assert!(skill.store.get("h:test").is_empty());
        let none = skill.execute(&Intent::new(CapabilityName::Reminders, "list"), &context).await;
        assert_eq!(said(none), "Напоминаний нет.");
        let unread = skill.execute(&set(json!({"request": "купить хлеб"})), &context).await;
        assert_eq!(said(unread), "Скажите, когда напомнить: например, напомни через десять минут выключить чайник.");
    }

    /// 28.12: «отмени напоминание про чайник» took every reminder with it.
    #[tokio::test]
    async fn one_reminder_is_cancelled_by_its_words_or_its_time_and_the_rest_stay() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let context = context("ru", now());
        for (text, at) in [("выключить чайник", "15:30"), ("купить хлеб", "16:00"), ("купить молоко", "17:05")]
        {
            skill.execute(&set(json!({"text": text, "at": at})), &context).await.unwrap();
        }
        let cancel = |which: &str| Intent {
            params: json!({ "which": which }).as_object().cloned().unwrap(),
            ..Intent::new(CapabilityName::Reminders, "cancel")
        };
        let left = || -> Vec<String> { skill.store.get("h:test").into_iter().map(|one| one.text).collect() };
        let other = skill.execute(&cancel("полить цветы"), &context).await.unwrap();
        assert_eq!(other.speech.as_deref(), Some("Не нашла такого напоминания: полить цветы."));
        let both = skill.execute(&cancel("купить"), &context).await.unwrap();
        assert!(both.speech.is_none() && both.data.unwrap().contains("17:05 купить молоко"), "the model asks which");
        assert_eq!(left().len(), 3);
        let kettle = skill.execute(&cancel("про чайник"), &context).await.unwrap();
        assert_eq!(kettle.speech.as_deref(), Some("Напоминание отменено: выключить чайник."));
        skill.execute(&cancel("в 17:05"), &context).await.unwrap();
        assert_eq!(left(), ["купить хлеб"]);
    }

    #[tokio::test]
    async fn sets_lists_and_cancels_in_english() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let context = context("en", now());
        let said = |outcome: anyhow::Result<Outcome>| outcome.unwrap().speech.unwrap_or_default();
        let tomorrow = skill.execute(&set(json!({"request": "tomorrow at 9 am to buy bread"})), &context).await;
        assert_eq!(said(tomorrow), "OK, I'll remind you tomorrow at 09:00.");
        let soon = skill.execute(&set(json!({"request": "in ten minutes to turn off the kettle"})), &context).await;
        assert_eq!(said(soon), "OK, I'll remind you in 10 minutes.");
        let far =
            skill.execute(&set(json!({"text": "pay the bills", "at": "10:00", "date": "2026-11-20"})), &context).await;
        assert_eq!(said(far), "OK, I'll remind you on November 20 at 10:00.");
        let list = skill.execute(&Intent::new(CapabilityName::Reminders, "list"), &context).await;
        assert_eq!(
            said(list),
            "Reminders: turn off the kettle at 14:10, buy bread tomorrow at 09:00, pay the bills on November 20 at 10:00."
        );
        assert!(skill.store.get("h:test").iter().all(|reminder| reminder.language == "en"));
        let cancel = skill.execute(&Intent::new(CapabilityName::Reminders, "cancel"), &context).await;
        assert_eq!(said(cancel), "Reminders cancelled.");
        let none = skill.execute(&Intent::new(CapabilityName::Reminders, "list"), &context).await;
        assert_eq!(said(none), "You have no reminders.");
        let unread = skill.execute(&set(json!({"request": "buy bread"})), &context).await;
        assert_eq!(
            said(unread),
            "When should I remind you? For example: remind me in ten minutes to turn off the kettle."
        );
    }

    /// Check LC18 of docs/plans/landing-chat-tasks-checks.md: a reminder set has its card as an alarm has — the time
    /// large, its words and when under it —, and the list has its rows.
    #[tokio::test]
    async fn a_reminder_set_shows_its_time_large_and_the_list_its_rows() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let context = context("ru", now());
        let bread = set(json!({"text": "купить хлеб", "at": "10:00", "date": "2026-11-02"}));
        let set = skill.execute(&bread, &context).await.unwrap();
        assert_eq!(set.card, Some(json!({ "big": "10:00", "cap": "купить хлеб · завтра в 10:00" })));
        let list = skill.execute(&Intent::new(CapabilityName::Reminders, "list"), &context).await.unwrap();
        assert_eq!(list.card, Some(json!({ "rows": [{ "text": "купить хлеб", "value": "завтра в 10:00" }] })));
    }

    /// The plan's check: a reminder set in English fires in English after a restart; one kept before reminders kept
    /// their language fires in Russian.
    #[tokio::test]
    async fn a_reminder_fires_in_the_language_it_was_set_in_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        {
            let db = Arc::new(Db::open(Some(dir.path())).unwrap());
            let skill = RemindersSkill::new(StateStore::open(db.clone(), "reminders"));
            let context = context("en", Utc::now() - Duration::seconds(2));
            let set = skill.execute(&set(json!({"request": "in 1 second to turn off the kettle"})), &context).await;
            assert_eq!(set.unwrap().speech.as_deref(), Some("OK, I'll remind you in 1 second."));
            let old: StateStore<Value> = StateStore::open(db, "reminders");
            let mut kept = old.get("h:test");
            kept.push(json!({"id": "r-old", "at": 0, "text": "полить цветы"}));
            old.set("h:test", kept);
        }
        let db = Arc::new(Db::open(Some(dir.path())).unwrap());
        let skill = RemindersSkill::new(StateStore::open(db, "reminders"));
        let station = station(true);
        skill.attach_speaker(Arc::new(station.clone()));
        skill.deliver().await;
        assert_eq!(*station.said.lock().unwrap(), ["Reminder: turn off the kettle.", "Напоминаю: полить цветы."]);
        assert!(skill.store.get("h:test").is_empty());
    }

    #[test]
    fn every_reminders_reply_is_in_both_built_in_packs() {
        for language in ["ru", "en"] {
            let pack = commands::pack(language).unwrap();
            for id in ["ask", "set", "none", "list", "item", "cancelled", "cancelled_one", "no_such", "fired"] {
                assert!(pack.say.line(&format!("reminders.{id}")).is_some(), "{language}: reminders.{id}");
            }
        }
    }

    #[tokio::test]
    async fn fails_a_reminder_no_date_holds_as_the_ts_did_and_keeps_nothing() {
        let skill = RemindersSkill::new(StateStore::open(Arc::new(Db::memory()), "reminders"));
        let mut context = context("ru", now());
        context.timezone = Some("Europe/Moscow".into());
        // An hour before chrono's last moment, which Moscow's clock has passed.
        let edge = DateTime::<Utc>::MAX_UTC.timestamp() - 3600 - now().timestamp();
        let requests = [
            // Past i64 in ms.
            "через 10000000000000 часов выпить чай".to_string(),
            // Past what a Date holds.
            "через 3000000000 часов выпить чай".to_string(),
            format!("через {edge} секунд выпить чай"),
        ];
        for request in requests {
            let failed = skill.execute(&set(json!({ "request": request })), &context).await;
            assert_eq!(failed.unwrap_err().to_string(), "Invalid time value", "{request}");
        }
        // The model's clock time on a date, past any Date.
        let dated = json!({"text": "полить цветы", "at": "99999999999999:00", "date": "2026-11-01"});
        assert_eq!(skill.execute(&set(dated), &context).await.unwrap_err().to_string(), "Invalid time value");
        assert!(skill.store.get("h:test").is_empty());
        // A long way off, but a Date: the day and the time, as before.
        let later = skill.execute(&set(json!({"request": "через 2000000 часов выпить чай"})), &context).await;
        assert_eq!(later.unwrap().speech.as_deref(), Some("Хорошо, напомню 29 декабря в 21:00."));
    }
}
