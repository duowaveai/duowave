//! The outbox (docs/plans/always-on.md, section 5): everything that wants to reach a person goes here first. A
//! background turn's message, «Готово», the door's notices, `/mcp/home` `say`, `notify` and its questions, a plugin's
//! `host.notify`, offers, reminders. Live answers do not.
//!
//! - An item is written first (`new`), then rules A (`rules.rs`) decide: it goes by a channel, waits (`held`, until a
//!   time), or is dropped, with its reason. Items rules A let through with `why` `result`, `news` or `offer` go to the
//!   judge (`judge.rs`), which can only make them quieter.
//! - The channels come from above (`Channels`): aloud near the person, the chat, the phone. The outbox knows nothing
//!   of speakers.
//! - Held items go when their time comes. Several of one source held for the quiet hours, «Не беспокоить» or the
//!   day's count come as one summary. Items the judge merged come as one message for the person.
//! - A `next_talk` item is in the chat at once and is said after the device's next talk.
//! - Every item stays written down: «Журнал» reads them, with the reasons in plain words.
//! - A restart: held items stay held. An item cut while being sent (`sending`) is decided again.

pub mod judge;
pub mod numbers;
pub mod routes;
pub mod rules;

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::core::settings::{SettingDefinition, SettingScope};
use crate::door::Urgency;
use crate::settings::definitions::QUIET_HOURS;
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

pub use judge::{After, Context, Judge, JudgeMode, Verdict, OUTBOX_JUDGE};
pub use rules::{decide, Channel, Decision, Facts, Freedom, Reason, Seen, Why};

/// The loop's tick.
pub const TICK: Duration = Duration::from_secs(15);
const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;
/// «Это надо было сказать» this many times on a source within `CORRECTIONS_MS` suggests a wish.
const CORRECTIONS: i64 = 3;
const CORRECTIONS_MS: u64 = 30 * DAY_MS;
/// The same text from the same source within this time is the same item.
const SAME_MS: u64 = 10 * MINUTE_MS;
/// A `next_talk` item not said by then stays in the chat only.
const NEXT_TALK_MS: u64 = 12 * HOUR_MS;
/// Said at one next talk at most.
const NEXT_TALK_AT_ONCE: usize = 3;
/// How long items stay: on a computer, on a station; a station keeps at most this many rows.
const KEEP_COMPUTER_MS: u64 = 30 * DAY_MS;
const KEEP_STATION_MS: u64 = 7 * DAY_MS;
const ROWS_STATION: i64 = 500;
/// The most of an item's text.
pub const TEXT_MAX: usize = 2000;
/// Skipped this many times in a row: the source goes to the chat only.
pub const SKIPS: u32 = 3;
/// What «Сейчас» shows of the chat-only items: how old at most, and how many.
const NOW_LINES_MS: u64 = 6 * HOUR_MS;
const NOW_LINES: usize = 3;

/// The agents' freedom (rule 4): the agent's id → its freedom. An agent not here has «Когда важно».
pub const AGENT_FREEDOM: SettingDefinition<BTreeMap<String, Freedom>> = SettingDefinition {
    key: "agent_freedom",
    scope: SettingScope::Global,
    description: "Свобода агента",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// Who wants to say something, as `source` names it.
pub mod sources {
    pub const THINKING: &str = "thinking";
    pub const SYSTEM: &str = "system";
    /// «Распределитель»'s question «Агент может заняться этим в фоне и написать, когда закончит. Поручить?» (docs/plans/always-on.md, section 6).
    pub const DISPATCH: &str = "dispatch";
    /// A contact's message from Telegram (talk/messages.rs): each one its own, never «the same» as the one before.
    pub const TELEGRAM: &str = "telegram";
    /// What a person put on did not begin to sound (talk/unplayed.rs): each time told anew, the words are the same.
    pub const PLAYER: &str = "player";

    /// An agent: a work system `agent-<id>`.
    pub fn agent(id: &str) -> String {
        format!("agent-{id}")
    }

    pub fn app(id: &str) -> String {
        format!("app-{id}")
    }

    pub fn work(id: &str) -> String {
        format!("work-{id}")
    }

    /// The agent a source speaks for.
    pub fn agent_of(source: &str) -> Option<&str> {
        source.strip_prefix("agent-").filter(|id| !id.is_empty())
    }
}

/// The fuses per source (rule 7): a name an item counts against, and its limit in its window.
pub mod fuses {
    use super::{DAY_MS, HOUR_MS};

    /// A plugin's `host.notify`: 20 an hour, as the plugins' schedules have it (plugins/schedule.rs).
    pub fn notify(app: &str) -> String {
        format!("notify:{app}")
    }

    /// Offers: 3 cards a day.
    pub fn offers(app: &str) -> String {
        format!("offers:{app}")
    }

    /// A watch: 3 news a day.
    pub fn watch(timer: &str) -> String {
        format!("watch:{timer}")
    }

    /// A fuse's limit and window.
    pub fn rule(name: &str) -> Option<(u32, u64)> {
        match name.split_once(':')?.0 {
            "notify" => Some((20, HOUR_MS)),
            "offers" => Some((3, DAY_MS)),
            "watch" => Some((3, DAY_MS)),
            _ => None,
        }
    }
}

/// An item's states.
pub mod states {
    pub const NEW: &str = "new";
    pub const SENDING: &str = "sending";
    pub const NEXT_TALK: &str = "next_talk";
    pub const SENT: &str = "sent";
    pub const HELD: &str = "held";
    pub const MERGED: &str = "merged";
    pub const DROPPED: &str = "dropped";
    pub const QUIET: &str = "quiet";
}

/// What the person did with an item.
pub mod reactions {
    pub const SKIPPED: &str = "skipped";
    pub const HEARD: &str = "heard";
    /// «Это надо было сказать».
    pub const SHOULD_HAVE_SAID: &str = "should_have_said";

    pub fn known(reaction: &str) -> bool {
        matches!(reaction, SKIPPED | HEARD | SHOULD_HAVE_SAID)
    }
}

/// Until when the person waits to hear the item, in its card (`NewItem::waits`).
const WAITS_UNTIL: &str = "waitsUntil";

/// An item to write.
#[derive(Debug, Clone)]
pub struct NewItem {
    pub key: String,
    pub source: String,
    pub person: Option<String>,
    pub device: Option<String>,
    pub why: Why,
    pub urgency: Urgency,
    pub text: String,
    pub card: Option<Value>,
    pub at_time: Option<u64>,
    pub until: Option<u64>,
    pub idem: Option<String>,
    pub fuse: Option<String>,
    /// Also written to the chat when it goes.
    pub chat: bool,
    /// The way the path asks for: the phone for an agent's `notify`. Rules A may make it quieter, never louder.
    pub channel: Option<Channel>,
}

impl NewItem {
    pub fn new(key: &str, source: &str, why: Why, urgency: Urgency, text: &str) -> NewItem {
        NewItem {
            key: key.to_string(),
            source: source.to_string(),
            person: None,
            device: None,
            why,
            urgency,
            text: crate::inbox::cut(text.trim(), TEXT_MAX),
            card: None,
            at_time: None,
            until: None,
            idem: None,
            fuse: None,
            chat: true,
            channel: None,
        }
    }

    /// The way the path asks for in place of its urgency's.
    pub fn channel(mut self, channel: Channel) -> NewItem {
        self.channel = Some(channel);
        self
    }

    pub fn person(mut self, person: Option<&str>) -> NewItem {
        self.person = person.filter(|person| !person.is_empty()).map(str::to_string);
        self
    }

    pub fn device(mut self, device: Option<&str>) -> NewItem {
        self.device = device.filter(|device| !device.is_empty()).map(str::to_string);
        self
    }

    pub fn card(mut self, card: Value) -> NewItem {
        self.card = Some(card);
        self
    }

    /// The person asked for it by voice and waits to hear it until then (rule 5). Kept in its card, so that an item
    /// decided again after a restart is decided as it was; after `card`, which it adds to.
    pub fn waits(mut self, until: Option<u64>) -> NewItem {
        if let Some(until) = until {
            self.card.get_or_insert_with(|| serde_json::json!({}))[WAITS_UNTIL] = until.into();
        }
        self
    }

    /// Goes at the time the person set.
    pub fn at(mut self, at: u64) -> NewItem {
        self.at_time = Some(at);
        self
    }

    /// A question's end.
    pub fn until(mut self, until: u64) -> NewItem {
        self.until = Some(until);
        self
    }

    pub fn idem(mut self, idem: &str) -> NewItem {
        self.idem = Some(idem.to_string());
        self
    }

    pub fn fuse(mut self, fuse: String) -> NewItem {
        self.fuse = Some(fuse);
        self
    }

    /// The path writes the chat itself.
    pub fn no_chat(mut self) -> NewItem {
        self.chat = false;
        self
    }
}

/// An item as it is written down.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub key: String,
    pub source: String,
    pub person: Option<String>,
    pub device: Option<String>,
    pub why: Why,
    pub urgency: Urgency,
    pub text: String,
    pub card: Option<Value>,
    pub state: String,
    pub chat: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
    pub reason: Option<String>,
    pub judge: Option<String>,
    pub deliver_at: Option<u64>,
    pub sent_at: Option<u64>,
    pub via: Option<String>,
    pub at_time: Option<u64>,
    pub until: Option<u64>,
    pub idem: Option<String>,
    pub fuse: Option<String>,
    pub reaction: Option<String>,
    pub merged_into: Option<String>,
    pub created_at: u64,
}

const COLUMNS: &str = "id, key, source, person, device, why, urgency, text, card, state, chat, reason, judge, \
                       deliver_at, sent_at, via, at_time, until_at, idem, fuse, reaction, merged_into, created_at, \
                       channel";

fn time(row: &Row, index: usize) -> rusqlite::Result<Option<u64>> {
    Ok(row.get::<_, Option<i64>>(index)?.map(|at| at.max(0) as u64))
}

#[cfg(test)]
impl Item {
    /// An item as the tests write it: an agent's news for now, not decided yet.
    pub fn for_tests(id: &str, text: &str) -> Item {
        Item {
            id: id.into(),
            key: "thread-t1".into(),
            source: "agent-a1".into(),
            person: None,
            device: None,
            why: Why::News,
            urgency: Urgency::Now,
            text: text.into(),
            card: None,
            state: states::NEW.into(),
            chat: true,
            channel: None,
            reason: None,
            judge: None,
            deliver_at: None,
            sent_at: None,
            via: None,
            at_time: None,
            until: None,
            idem: None,
            fuse: None,
            reaction: None,
            merged_into: None,
            created_at: 0,
        }
    }
}

impl Item {
    /// Its chat line is written already: an item a restart cut while being sent (section 10) does not write it twice.
    pub fn in_chat(&self) -> bool {
        self.via.as_deref() == Some("chat")
    }

    fn of(row: &Row) -> rusqlite::Result<Item> {
        Ok(Item {
            id: row.get(0)?,
            key: row.get(1)?,
            source: row.get(2)?,
            person: row.get(3)?,
            device: row.get(4)?,
            why: Why::parse(&row.get::<_, String>(5)?),
            urgency: urgency_of(&row.get::<_, String>(6)?),
            text: row.get(7)?,
            card: row.get::<_, Option<String>>(8)?.and_then(|card| serde_json::from_str(&card).ok()),
            state: row.get(9)?,
            chat: row.get::<_, i64>(10)? != 0,
            reason: row.get(11)?,
            judge: row.get(12)?,
            deliver_at: time(row, 13)?,
            sent_at: time(row, 14)?,
            via: row.get(15)?,
            at_time: time(row, 16)?,
            until: time(row, 17)?,
            idem: row.get(18)?,
            fuse: row.get(19)?,
            reaction: row.get(20)?,
            merged_into: row.get(21)?,
            created_at: row.get::<_, i64>(22)?.max(0) as u64,
            channel: row.get::<_, Option<String>>(23)?.as_deref().and_then(Channel::parse),
        })
    }

    /// As rules A see it.
    pub fn seen(&self) -> Seen {
        let waits_until = self.card.as_ref().and_then(|card| card.get(WAITS_UNTIL)).and_then(Value::as_u64);
        Seen { why: self.why, urgency: self.urgency, at_time: self.at_time, until: self.until, waits_until }
    }

    /// The thread a key names.
    pub fn thread(&self) -> Option<&str> {
        crate::inbox::keys::thread_of(&self.key)
    }
}

pub fn urgency_str(urgency: Urgency) -> &'static str {
    match urgency {
        Urgency::Now => "now",
        Urgency::NextTalk => "next_talk",
        Urgency::Whenever | Urgency::Other => "whenever",
    }
}

pub fn urgency_of(text: &str) -> Urgency {
    match text {
        "now" => Urgency::Now,
        "next_talk" => Urgency::NextTalk,
        _ => Urgency::Whenever,
    }
}

/// What happened to an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Went this way: `speaker:<device>`, `chat`, `phone`.
    Sent(String),
    /// In the chat, said after the next talk.
    NextTalk,
    Held {
        until: u64,
        reason: Reason,
    },
    /// In the chat with no sound: the judge kept it quiet.
    Quiet,
    Dropped(Reason),
    /// The same item was written before: its id.
    Same(String),
    /// Another delivery has it, or it is gone.
    Gone,
    /// Rules A let it through and it is on its way: the device near the person is busy (`send_within`).
    Going,
}

impl Outcome {
    /// It reached the person in some way now.
    pub fn reached(&self) -> bool {
        matches!(self, Outcome::Sent(_) | Outcome::NextTalk | Outcome::Quiet)
    }

    /// Said aloud.
    pub fn aloud(&self) -> bool {
        matches!(self, Outcome::Sent(via) if via.starts_with("speaker"))
    }
}

/// How an item reaches a person, from above.
#[async_trait]
pub trait Channels: Send + Sync {
    /// Says it aloud on the device near the person once the device is free (waits up to 10 minutes): where it was
    /// said (`speaker:<device>`), or none.
    async fn aloud(&self, item: &Item) -> Option<String>;
    /// Writes it into its chat with no sound; `quiet`: marked «Промолчал».
    async fn chat(&self, item: &Item, quiet: bool) -> bool;
    /// Sends it to the person's phone.
    async fn phone(&self, item: &Item) -> bool;
    /// The name of what speaks, as people see it: the agent's, the app's, the work's, the watch's. None: no name.
    fn title_of(&self, _item: &Item) -> Option<String> {
        None
    }

    /// The person reacted to an item («Это надо было сказать», «Да» on a suggested wish): its chat line keeps the
    /// reaction, so that the button is not offered again.
    fn reacted(&self, _item: &Item, _reaction: &str) {}
}

pub struct Outbox {
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    station: bool,
    zone: Arc<dyn Fn() -> Tz + Send + Sync>,
    /// «Не беспокоить»: until when, if it is on.
    dnd: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    signal: Arc<Notify>,
    channels: OnceLock<Arc<dyn Channels>>,
    judge: OnceLock<Arc<dyn Judge>>,
    stop: CancellationToken,
    cleaned: std::sync::atomic::AtomicU64,
}

impl Outbox {
    pub fn new(
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        station: bool,
        zone: Arc<dyn Fn() -> Tz + Send + Sync>,
        dnd: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    ) -> Arc<Outbox> {
        Arc::new(Outbox {
            db,
            settings,
            station,
            zone,
            dnd,
            signal: Arc::new(Notify::new()),
            channels: OnceLock::new(),
            judge: OnceLock::new(),
            stop: CancellationToken::new(),
            cleaned: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub fn set_channels(&self, channels: Arc<dyn Channels>) {
        let _ = self.channels.set(channels);
    }

    pub fn set_judge(&self, judge: Arc<dyn Judge>) {
        let _ = self.judge.set(judge);
    }

    fn channels(&self) -> Option<Arc<dyn Channels>> {
        self.channels.get().cloned()
    }

    pub fn settings(&self) -> &Arc<SettingsService> {
        &self.settings
    }

    /// The judge's mode now.
    pub fn judge_mode(&self) -> JudgeMode {
        self.settings.get(&OUTBOX_JUDGE, None).unwrap_or_default()
    }

    /// An agent's freedom.
    pub fn freedom_of(&self, agent: &str) -> Freedom {
        self.settings.get(&AGENT_FREEDOM, None).and_then(|all| all.get(agent).copied()).unwrap_or_default()
    }

    /// Writes an item and decides it at once, without waiting for it. Its id, or what kept it out (`Same`). With no
    /// ways out yet or outside a runtime, the loop takes it on its next round; the claim keeps it from going twice.
    pub fn put(self: &Arc<Self>, item: NewItem) -> Result<String, Outcome> {
        let item = self.insert(item, states::NEW, now_ms())?;
        match (self.channels().is_some(), tokio::runtime::Handle::try_current()) {
            (true, Ok(handle)) => {
                let (me, id) = (self.clone(), item.id.clone());
                handle.spawn(async move {
                    me.process(&id).await;
                });
            }
            _ => self.signal.notify_one(),
        }
        Ok(item.id)
    }

    /// As `send`, waiting at most `wait`: a caller that must answer soon (a tool's call) hears `Going` while a busy
    /// device keeps the item, and the delivery goes on without it.
    pub async fn send_within(self: &Arc<Self>, item: NewItem, wait: Duration) -> Outcome {
        let outbox = self.clone();
        let sending = tokio::spawn(async move { outbox.send(item).await });
        match tokio::time::timeout(wait, sending).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Outcome::Gone,
            Err(_) => Outcome::Going,
        }
    }

    /// Writes down an item a path delivered itself (a work's question asked by voice): «Журнал» shows it, and it
    /// counts for the day and the fuses as any sent item does.
    pub fn record(&self, item: NewItem, via: &str) -> Result<String, Outcome> {
        self.insert_via(item, states::SENT, Some(via), now_ms()).map(|item| item.id)
    }

    /// An item a path delivers itself now, by its own `way` (the computer's voice window says a work's line aloud, an
    /// app's offer card goes into the chat): rules A decide at once, without the judge. Ok: deliver it now — written as
    /// sent `via`. Err with the reason: not now — a quieter decision is written as kept quiet (what the path would say
    /// is in the chat already, or the path tries again later), a drop as dropped. The same item asked again (two
    /// Thinkings behind the door follow the same work) gets the first one's answer.
    pub fn said_by(&self, item: NewItem, way: Channel, via: &str) -> Result<(), Reason> {
        let now = now_ms();
        let item = match self.insert(item, states::SENDING, now) {
            Ok(item) => item,
            Err(Outcome::Same(id)) => {
                let earlier = self.get(&id);
                if earlier.as_ref().is_some_and(|item| item.state == states::SENT && item.via.as_deref() == Some(via)) {
                    return Ok(());
                }
                // It did not sound the first time: it goes once more.
                if earlier.as_ref().and_then(|item| item.reason.as_deref()) == Some(Reason::Unsaid.as_str()) {
                    let _ =
                        self.db.with(|c| c.execute("UPDATE agent_outbox SET reason = NULL WHERE id = ?1", params![id]));
                    self.mark(&id, states::SENT, None, Some(via));
                    return Ok(());
                }
                return Err(earlier
                    .and_then(|item| item.reason)
                    .and_then(|reason| Reason::parse(&reason))
                    .unwrap_or(Reason::Same));
            }
            Err(_) => return Err(Reason::Same),
        };
        let facts = self.facts(&item, now);
        let quieter = || {
            if facts.quiet_until.is_some() {
                Reason::QuietHours
            } else if facts.dnd_until.is_some() {
                Reason::Dnd
            } else {
                Reason::Skipped
            }
        };
        match decide(item.seen(), facts) {
            Decision::Send(channel) if channel.loudness() >= way.loudness() => {
                self.mark(&item.id, states::SENT, None, Some(via));
                Ok(())
            }
            Decision::Send(_) => {
                let reason = quieter();
                self.mark(&item.id, states::QUIET, Some(reason.as_str()), Some("chat"));
                Err(reason)
            }
            Decision::Hold { reason, .. } => {
                self.mark(&item.id, states::QUIET, Some(reason.as_str()), Some("chat"));
                Err(reason)
            }
            Decision::Drop(reason) => {
                self.mark(&item.id, states::DROPPED, Some(reason.as_str()), None);
                Err(reason)
            }
        }
    }

    /// An item a path took to deliver itself (`said_by`) and then let go (layer 5 of
    /// docs/plans/continuous-talk-b9-fixes.md: the computer's door lets a work's line go that waited too long to be
    /// said): its record says so with the reason. Its words are in the chat already.
    pub fn let_go(&self, source: &str, idem: &str, reason: Reason) {
        if let Some(id) = self.id_of(source, idem) {
            self.mark(&id, states::DROPPED, Some(reason.as_str()), None);
        }
    }

    /// An item a path took to say itself (`said_by`) and did not get heard: shown, cut, or its ear closed first
    /// (docs/plans/voiced-results.md, rule 4). Its record says so, and that the chat has it; `said_by` lets it through
    /// once more.
    pub fn not_heard(&self, source: &str, idem: &str) {
        if let Some(id) = self.id_of(source, idem) {
            self.mark(&id, states::QUIET, Some(Reason::Unsaid.as_str()), Some("chat"));
        }
    }

    /// A work's line said at last, after the item that was to say it went to the chat (its device was busy, or the line
    /// was cut): the newest item of the source says where it sounded.
    pub fn said_late(&self, source: &str, via: &str) {
        let id = self.db.with(|c| {
            c.query_row(
                "SELECT id FROM agent_outbox WHERE source = ?1 AND state = 'sent' AND via = 'chat'
                 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![source],
                |row| row.get::<_, String>(0),
            )
            .optional()
        });
        if let Ok(Some(id)) = id {
            self.mark(&id, states::SENT, None, Some(via));
        }
    }

    fn id_of(&self, source: &str, idem: &str) -> Option<String> {
        let id = self.db.with(|c| {
            c.query_row("SELECT id FROM agent_outbox WHERE source = ?1 AND idem = ?2", params![source, idem], |row| {
                row.get::<_, String>(0)
            })
            .optional()
        });
        id.ok().flatten()
    }

    /// Whether nothing goes aloud now: the quiet hours, or «Не беспокоить».
    pub fn hushed(&self) -> bool {
        let now = now_ms();
        let quiet = self.settings.get(&QUIET_HOURS, None).unwrap_or_default();
        quiet.holds(local_minute(now, (self.zone)())) || (self.dnd)().is_some_and(|until| until > now)
    }

    /// Writes an item and decides it now, waiting for its delivery (up to 10 minutes for a busy device): for a path
    /// that tells its caller what happened.
    pub async fn send(self: &Arc<Self>, item: NewItem) -> Outcome {
        match self.insert(item, states::SENDING, now_ms()) {
            Ok(item) => self.decided(item).await,
            Err(outcome) => outcome,
        }
    }

    /// The row; Err: the same item was there. `via`: where a path that delivered it itself said it.
    fn insert(&self, item: NewItem, state: &str, now: u64) -> Result<Item, Outcome> {
        self.insert_via(item, state, None, now)
    }

    fn insert_via(&self, item: NewItem, state: &str, via: Option<&str>, now: u64) -> Result<Item, Outcome> {
        let id = format!("o-{}", random_hex(8));
        let card = item.card.as_ref().map(Value::to_string);
        // Its course (docs/plans/course-and-lessons.md): this task's (a turn's words), a work's for a work's news, a
        // new one for what the home says by itself.
        let course = crate::course::current().or_else(|| {
            let work = item.key.strip_prefix("work-").or_else(|| item.source.strip_prefix("work-"))?;
            crate::course::course_of(&self.db, crate::course::Owner::Work, work)
        });
        let course = crate::course::course_or_new(course.as_deref());
        let written = self.db.transaction(|tx| {
            if let Some(idem) = &item.idem {
                let same: Option<String> = tx
                    .query_row(
                        "SELECT id FROM agent_outbox WHERE source = ?1 AND idem = ?2",
                        params![item.source, idem],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(same) = same {
                    return Ok(Err(Outcome::Same(same)));
                }
            }
            tx.execute(
                "INSERT INTO agent_outbox (id, key, source, person, device, why, urgency, text, card, state, chat,
                     at_time, until_at, idem, fuse, created_at, channel, via, sent_at, course)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
                params![
                    id,
                    item.key,
                    item.source,
                    item.person,
                    item.device,
                    item.why.as_str(),
                    urgency_str(item.urgency),
                    item.text,
                    card,
                    state,
                    item.chat as i64,
                    item.at_time.map(|at| at as i64),
                    item.until.map(|at| at as i64),
                    item.idem,
                    item.fuse,
                    now as i64,
                    item.channel.map(Channel::as_str),
                    via,
                    (state == states::SENT).then_some(now as i64),
                    course,
                ],
            )?;
            Ok(Ok(()))
        });
        match written {
            Ok(Ok(())) => {
                if state == states::SENT {
                    self.course_event(&id, crate::course::kinds::OUTBOX_SENT, via, None);
                }
                self.get(&id).ok_or(Outcome::Gone)
            }
            Ok(Err(outcome)) => Err(outcome),
            Err(error) => {
                tracing::warn!(target: "outbox", "an item of {} was not written: {error}", item.source);
                Err(Outcome::Gone)
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<Item> {
        self.db
            .with(|c| {
                c.query_row(&format!("SELECT {COLUMNS} FROM agent_outbox WHERE id = ?1"), params![id], Item::of)
                    .optional()
            })
            .ok()
            .flatten()
    }

    /// Whether «Не беспокоить» is off: what was held for it goes at once.
    fn undisturbed(&self, now: u64) -> bool {
        (self.dnd)().is_none_or(|until| until <= now)
    }

    /// One delivery per item: a `new` one, or a `held` one whose time came (`summaries`), becomes `sending`.
    fn claim(&self, id: &str, now: u64) -> Option<Item> {
        let free = self.undisturbed(now);
        let claimed = self
            .db
            .with(|c| {
                c.execute(
                    "UPDATE agent_outbox SET state = 'sending'
                     WHERE id = ?1 AND (state = 'new' OR (state = 'held'
                       AND (deliver_at <= ?2 OR (reason = 'dnd' AND ?3))))",
                    params![id, now as i64, free],
                )
            })
            .unwrap_or(0);
        if claimed == 0 {
            return None;
        }
        self.get(id)
    }

    /// Decides and delivers one item, if nothing else has it.
    pub async fn process(self: &Arc<Self>, id: &str) -> Outcome {
        match self.claim(id, now_ms()) {
            Some(item) => self.decided(item).await,
            None => Outcome::Gone,
        }
    }

    /// Rules A, the judge, the delivery, for an item this delivery holds (`sending`).
    async fn decided(self: &Arc<Self>, item: Item) -> Outcome {
        let now = now_ms();
        let facts = self.facts(&item, now);
        match decide(item.seen(), facts) {
            Decision::Drop(reason) => {
                self.mark(&item.id, states::DROPPED, Some(reason.as_str()), None);
                // A question nobody heard in time still lands in the chat.
                if reason == Reason::Late && item.chat && !item.in_chat() {
                    if let Some(channels) = self.channels() {
                        channels.chat(&item, false).await;
                    }
                }
                tracing::info!(target: "outbox", "{} from {}: dropped ({})", item.id, item.source, reason.as_str());
                Outcome::Dropped(reason)
            }
            Decision::Hold { until, reason } => {
                self.hold(&item.id, until, reason.as_str(), None);
                Outcome::Held { until, reason }
            }
            Decision::Send(channel) => {
                // The way the path asked for, when it is quieter than the urgency's: never louder.
                let channel = match item.channel {
                    Some(asked) if asked.loudness() < channel.loudness() => asked,
                    _ => channel,
                };
                // The system's own lines about the outbox are not news to judge.
                let judged = item.why.judged() && item.judge.is_none() && item.source != sources::SYSTEM;
                let after = if judged { self.judged(&item, channel, now).await } else { After::Send(channel) };
                if let Some(judge) = self.judge.get().filter(|_| judged) {
                    judge.acted(&item, judge::acted_word(after));
                }
                match after {
                    After::Send(channel) => self.deliver(&item, channel).await,
                    // A contact's message is not merged into a summary: a voice message would lose its sound.
                    After::Merge { .. } if item.source == sources::TELEGRAM => self.deliver(&item, channel).await,
                    After::Hold { until } => {
                        self.hold(&item.id, until, Reason::Judge.as_str(), None);
                        Outcome::Held { until, reason: Reason::Judge }
                    }
                    After::Merge { until } => {
                        // With the person's other news held to go together, when the first of them goes.
                        let until = self.merging(&item, now).unwrap_or(until);
                        self.hold(&item.id, until, Reason::Judge.as_str(), Some("merge"));
                        Outcome::Held { until, reason: Reason::Judge }
                    }
                    After::Quiet => {
                        if let Some(channels) = self.channels().filter(|_| !item.in_chat()) {
                            channels.chat(&item, true).await;
                        }
                        self.mark(&item.id, states::QUIET, Some(Reason::Judge.as_str()), Some("chat"));
                        Outcome::Quiet
                    }
                    After::Drop => {
                        self.mark(&item.id, states::DROPPED, Some(Reason::Judge.as_str()), None);
                        Outcome::Dropped(Reason::Judge)
                    }
                }
            }
        }
    }

    /// Asks the judge within its time limit, writes its word down, and applies it: never louder than rules A.
    async fn judged(&self, item: &Item, decided: Channel, now: u64) -> After {
        let mode = self.judge_mode();
        let Some(judge) = self.judge.get().cloned().filter(|_| mode != JudgeMode::Off) else {
            return After::Send(decided);
        };
        let context = self.context(item, now);
        let verdict = tokio::time::timeout(judge::limit_of(item.urgency), judge.judge(item, decided, &context))
            .await
            .ok()
            .flatten();
        // A watch's news with no verdict goes to the chat quietly: a watch speaks only when it matters, and with no
        // judge to say it does, it is not loud on every speaker (the hand check of 05.12).
        let careful = matches!(mode, JudgeMode::Careful | JudgeMode::Full);
        let watch = item.fuse.as_deref().is_some_and(|fuse| fuse.starts_with("watch:"));
        let word = match &verdict {
            Some((verdict, line)) if mode == JudgeMode::Shadow => format!("shadow {}: {line}", verdict.as_str()),
            Some((verdict, line)) => format!("{}: {line}", verdict.as_str()),
            None if careful && watch => "none: no answer in time, kept quiet".to_string(),
            None => "none".to_string(),
        };
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_outbox SET judge = ?2 WHERE id = ?1",
                params![item.id, crate::inbox::cut(&word, 300)],
            )
        });
        if verdict.is_none() && careful && watch {
            return After::Quiet;
        }
        judge::apply(mode, decided, verdict.map(|(verdict, _)| verdict), now_ms().max(now))
    }

    /// The works whose lines wait now (`held`: the quiet hours, a merge, the judge's «позже»): their «Готово» is not
    /// shown over the windows either, it comes when the line does (the hand check of 05.12).
    pub fn held_works(&self) -> std::collections::HashSet<String> {
        self.db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT card FROM agent_outbox WHERE state = 'held' AND card IS NOT NULL")?;
                let cards = statement.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
                Ok(cards)
            })
            .unwrap_or_default()
            .iter()
            .filter_map(|card| serde_json::from_str::<Value>(card).ok())
            .filter_map(|card| card.get("work").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    /// When the person's news held to go together go: the first of them still waiting. None: nothing waits.
    fn merging(&self, item: &Item, now: u64) -> Option<u64> {
        let person = item.person.clone().unwrap_or_default();
        self.db
            .with(|c| {
                c.query_row(
                    "SELECT MIN(deliver_at) FROM agent_outbox WHERE IFNULL(person, '') = ?1 AND state = 'held'
                       AND reason = 'judge' AND judge LIKE 'merge%' AND id != ?2 AND deliver_at > ?3",
                    params![person, item.id, now as i64],
                    |row| row.get::<_, Option<i64>>(0),
                )
            })
            .ok()
            .flatten()
            .map(|at| at.max(0) as u64)
    }

    /// What the judge reads besides the item.
    fn context(&self, item: &Item, now: u64) -> Context {
        let day = crate::clock::day_start(now, (self.zone)());
        let texts = |sql: &str, key: &str, since: u64| -> Vec<String> {
            self.db
                .with(|c| {
                    let mut statement = c.prepare(sql)?;
                    let rows = statement.query_map(params![key, since as i64, item.id], |row| row.get(0))?;
                    rows.collect()
                })
                .unwrap_or_default()
        };
        let person = item.person.clone().unwrap_or_default();
        let zone = (self.zone)();
        let quiet = self.settings.get(&QUIET_HOURS, None).unwrap_or_default();
        let local = Utc
            .timestamp_millis_opt(now as i64)
            .single()
            .map(|at| at.with_timezone(&zone).format("%A %Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        Context {
            waiting: self
                .db
                .with(|c| {
                    let mut statement = c.prepare(
                        "SELECT text FROM agent_outbox WHERE IFNULL(person, '') = ?1 AND state = 'held'
                           AND reason = 'judge' AND judge LIKE 'merge%' AND id != ?2
                         ORDER BY created_at, rowid LIMIT 10",
                    )?;
                    let rows = statement.query_map(params![person, item.id], |row| row.get(0))?;
                    rows.collect()
                })
                .unwrap_or_default(),
            local,
            morning: next_local(now, zone, quiet.to),
            now,
            said_today: texts(
                "SELECT text FROM agent_outbox WHERE IFNULL(person, '') = ?1 AND created_at >= ?2 AND id != ?3
                   AND state IN ('sent', 'next_talk') ORDER BY created_at DESC, rowid DESC LIMIT 10",
                &person,
                day,
            ),
            before: texts(
                "SELECT text FROM agent_outbox WHERE source = ?1 AND created_at >= ?2 AND id != ?3
                 ORDER BY created_at DESC, rowid DESC LIMIT 5",
                &item.source,
                now.saturating_sub(7 * DAY_MS),
            ),
        }
    }

    /// Delivers by a channel; the chat first, so that a long wait for a busy speaker keeps nothing from it.
    async fn deliver(self: &Arc<Self>, item: &Item, channel: Channel) -> Outcome {
        let Some(channels) = self.channels() else {
            // Nothing to deliver with yet: back for the next round.
            self.mark(&item.id, states::NEW, None, None);
            return Outcome::Gone;
        };
        // The chat line once: an item cut after it (a restart, section 10) goes again by its channel only.
        if item.chat && !item.in_chat() {
            channels.chat(item, false).await;
            let _ = self.db.with(|c| c.execute("UPDATE agent_outbox SET via = 'chat' WHERE id = ?1", params![item.id]));
        }
        let via = match channel {
            Channel::Chat => "chat".to_string(),
            Channel::Phone => {
                if channels.phone(item).await {
                    "phone".to_string()
                } else {
                    "chat".to_string()
                }
            }
            Channel::NextTalk => {
                self.mark(&item.id, states::NEXT_TALK, None, Some("chat"));
                return Outcome::NextTalk;
            }
            Channel::Aloud => channels.aloud(item).await.unwrap_or_else(|| "chat".to_string()),
        };
        self.mark(&item.id, states::SENT, None, Some(&via));
        tracing::info!(target: "outbox", "{} from {}: sent by {via}", item.id, item.source);
        Outcome::Sent(via)
    }

    /// `outbox.sent` or `outbox.held` of an item, in its course.
    fn course_event(&self, id: &str, kind: &str, via: Option<&str>, reason: Option<&str>) {
        use crate::course::{self, Event, How, Owner};
        let course = course::course_of(&self.db, Owner::Outbox, id).unwrap_or_else(|| course::NONE.into());
        let item = self.get(id);
        let mut event = Event::new(course, kind, course::DUOWAVE, How::Seen).data(serde_json::json!({
            "id": id,
            "key": item.as_ref().map(|item| item.key.clone()),
            "source": item.as_ref().map(|item| item.source.clone()),
            "via": via,
            "reason": reason,
        }));
        if let Some(item) = item {
            event = event.text(item.text);
        }
        self.db.course().write(event);
    }

    fn mark(&self, id: &str, state: &str, reason: Option<&str>, via: Option<&str>) {
        let sent = matches!(state, states::SENT | states::NEXT_TALK | states::QUIET).then(|| now_ms() as i64);
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_outbox SET state = ?2, reason = IFNULL(?3, reason), via = IFNULL(?4, via),
                     sent_at = IFNULL(?5, sent_at)
                 WHERE id = ?1",
                params![id, state, reason, via, sent],
            )
        });
        match state {
            states::SENT | states::NEXT_TALK => self.course_event(id, crate::course::kinds::OUTBOX_SENT, via, reason),
            states::QUIET => self.course_event(id, crate::course::kinds::OUTBOX_HELD, via, reason.or(Some("quiet"))),
            _ => {}
        }
    }

    fn hold(&self, id: &str, until: u64, reason: &str, judge: Option<&str>) {
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_outbox SET state = 'held', reason = ?3, deliver_at = ?2, judge = IFNULL(?4, judge)
                 WHERE id = ?1",
                params![id, until as i64, reason, judge],
            )
        });
        self.course_event(id, crate::course::kinds::OUTBOX_HELD, None, Some(reason));
    }

    /// The facts around an item now.
    fn facts(&self, item: &Item, now: u64) -> Facts {
        let zone = (self.zone)();
        let quiet = self.settings.get(&QUIET_HOURS, None).unwrap_or_default();
        let morning = next_local(now, zone, quiet.to);
        let quiet_until = quiet.holds(local_minute(now, zone)).then_some(morning);
        let dnd_until = (self.dnd)().filter(|until| *until > now);
        let freedom = sources::agent_of(&item.source).map(|agent| self.freedom_of(agent));
        let day = crate::clock::day_start(now, zone);
        let count = |sql: &str, values: &[&dyn rusqlite::ToSql]| -> u32 {
            self.db.with(|c| c.query_row(sql, values, |row| row.get::<_, i64>(0))).unwrap_or(0).max(0) as u32
        };
        let sent_today = count(
            "SELECT COUNT(*) FROM agent_outbox WHERE source = ?1 AND why IN ('result', 'news', 'offer')
               AND state IN ('sent', 'next_talk') AND sent_at >= ?2 AND id != ?3",
            &[&item.source, &(day as i64), &item.id],
        );
        // A question is about its own task, though its words are the same each time («Поручить?» of «Распределитель»,
        // hand check 05.12): only news and results repeat themselves.
        // A message from a contact is its own event: two voice messages have the same line «Голосовое сообщение: …»
        // (hand check 05.12: four of five were dropped as the same). So is a radio that did not begin once more.
        let same = item.why != Why::Question
            && ![sources::TELEGRAM, sources::PLAYER].contains(&item.source.as_str())
            && count(
                "SELECT COUNT(*) FROM agent_outbox WHERE source = ?1 AND text = ?2 AND id != ?3 AND created_at > ?4
                   AND state NOT IN ('dropped', 'merged')",
                &[&item.source, &item.text, &item.id, &(now.saturating_sub(SAME_MS) as i64)],
            ) > 0;
        let fuse = item.fuse.as_deref().and_then(|name| {
            let (limit, window) = fuses::rule(name)?;
            // A watch's fuse counts what was said aloud: its lines in the chat are quiet already, and over the fuse
            // they go there (rules A, 7).
            let said_only = i64::from(name.starts_with("watch:"));
            let used = count(
                "SELECT COUNT(*) FROM agent_outbox WHERE fuse = ?1 AND id != ?2 AND created_at > ?3
                   AND (?4 = 0 AND state IN ('sending', 'sent', 'next_talk', 'quiet')
                        OR ?4 = 1 AND state IN ('sending', 'sent', 'next_talk') AND (via IS NULL OR via NOT LIKE 'chat%'))",
                &[&name, &item.id, &(now.saturating_sub(window) as i64), &said_only],
            );
            Some((used, limit))
        });
        Facts {
            now,
            quiet_until,
            dnd_until,
            freedom,
            sent_today,
            same,
            fuse,
            fuse_to_chat: item.fuse.as_deref().is_some_and(|name| name.starts_with("watch:")),
            skipped: self.skipped(&item.source, Some(&item.id)),
            morning,
        }
    }

    /// How many of a source's last items the person skipped in a row.
    fn skipped(&self, source: &str, besides: Option<&str>) -> u32 {
        let reactions: Vec<Option<String>> = self
            .db
            .with(|c| {
                let mut statement = c.prepare(
                    "SELECT reaction FROM agent_outbox WHERE source = ?1 AND id != ?2
                       AND state IN ('sent', 'next_talk', 'quiet')
                     ORDER BY created_at DESC, rowid DESC LIMIT ?3",
                )?;
                let rows = statement
                    .query_map(params![source, besides.unwrap_or_default(), SKIPS as i64], |row| row.get(0))?;
                rows.collect()
            })
            .unwrap_or_default();
        reactions.iter().take_while(|reaction| reaction.as_deref() == Some(reactions::SKIPPED)).count() as u32
    }

    /// What the person did with an item. The third skip in a row of a source asks once whether it should write less.
    pub fn react(self: &Arc<Self>, id: &str, reaction: &str) -> bool {
        if !reactions::known(reaction) {
            return false;
        }
        let Some(item) = self.get(id) else { return false };
        let changed = self
            .db
            .with(|c| c.execute("UPDATE agent_outbox SET reaction = ?2 WHERE id = ?1", params![id, reaction]))
            .unwrap_or(0);
        if changed > 0 {
            if let Some(channels) = self.channels() {
                channels.reacted(&item, reaction);
            }
        }
        if changed > 0 && reaction == reactions::SHOULD_HAVE_SAID {
            if let Some(judge) = self.judge.get() {
                judge.outcome(&item, reaction);
            }
            self.suggest_wish(&item);
        }
        if changed > 0 && reaction == reactions::SKIPPED && self.skipped(&item.source, None) == SKIPS {
            let text = if sources::agent_of(&item.source).is_some() {
                crate::tr!(always_on::agent_writes_often)
            } else if item.source.starts_with("app-") {
                crate::tr!(always_on::app_writes_often)
            } else {
                crate::tr!(always_on::i_write_often)
            };
            let _ = self.put(
                NewItem::new(&item.key, sources::SYSTEM, Why::News, Urgency::Whenever, &text)
                    .person(item.person.as_deref())
                    .idem(&format!("rarer:{}:{}", item.source, item.id)),
            );
        }
        changed > 0
    }

    /// The person answered a question in its chat line («Да», «Нет», «Всегда так» of «Распределитель»): the line keeps
    /// the answer, `answer:<answer>`, and the first answer stands.
    pub fn answered(&self, id: &str, answer: &str) -> bool {
        let Some(item) = self.get(id) else { return false };
        let reaction = format!("answer:{answer}");
        let changed = self
            .db
            .with(|c| {
                c.execute(
                    "UPDATE agent_outbox SET reaction = ?2 WHERE id = ?1 AND reaction IS NULL",
                    params![id, reaction],
                )
            })
            .unwrap_or(0);
        if changed > 0 {
            if let Some(channels) = self.channels() {
                channels.reacted(&item, &reaction);
            }
        }
        changed > 0
    }

    /// The third «Это надо было сказать» on a source within 30 days suggests a wish, once (sections 5 and 8): the
    /// person taps «Да», and the judge reads the wish from then on.
    fn suggest_wish(self: &Arc<Self>, item: &Item) {
        let since = now_ms().saturating_sub(CORRECTIONS_MS);
        let corrected = self
            .db
            .with(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM agent_outbox WHERE source = ?1 AND reaction = ?2 AND created_at >= ?3",
                    params![item.source, reactions::SHOULD_HAVE_SAID, since as i64],
                    |row| row.get::<_, i64>(0),
                )
            })
            .unwrap_or(0);
        if corrected != CORRECTIONS {
            return;
        }
        let title = self.channels().and_then(|channels| channels.title_of(item));
        let topic = title.unwrap_or_else(|| crate::inbox::cut(item.text.lines().next().unwrap_or_default(), 60));
        let wish = crate::tr!(always_on::say_news_of, topic = topic);
        let text = crate::tr!(always_on::three_times_you, topic = topic);
        let suggestion = NewItem::new(&item.key, sources::SYSTEM, Why::Offer, Urgency::Whenever, &text)
            .person(item.person.as_deref())
            .idem(&format!("wish:{}", item.source))
            // The panel asks in its own language from the topic.
            .card(serde_json::json!({ "wish": wish, "topic": topic }));
        if let Err(outcome) = self.put(suggestion) {
            tracing::debug!(target: "outbox", "the wish for {} not suggested: {outcome:?}", item.source);
        }
    }

    /// «Это надо было сказать» on a quiet item: it is said now, as rules A said it would be.
    pub async fn should_have_said(self: &Arc<Self>, id: &str) -> Outcome {
        if !self.react(id, reactions::SHOULD_HAVE_SAID) {
            return Outcome::Gone;
        }
        let Some(item) = self.get(id).filter(|item| item.state == states::QUIET) else { return Outcome::Gone };
        let Some(channels) = self.channels() else { return Outcome::Gone };
        let via = channels.aloud(&item).await;
        if let Some(via) = &via {
            let _ = self.db.with(|c| {
                c.execute(
                    "UPDATE agent_outbox SET via = ?2, sent_at = ?3 WHERE id = ?1",
                    params![id, via, now_ms() as i64],
                )
            });
        }
        via.map(Outcome::Sent).unwrap_or(Outcome::Gone)
    }

    /// The device's talk ended: its `next_talk` items are said there now, at most three.
    pub fn talked(self: &Arc<Self>, device: &str) {
        let now = now_ms();
        let items: Vec<Item> = self
            .db
            .with(|c| {
                let mut statement = c.prepare(&format!(
                    "SELECT {COLUMNS} FROM agent_outbox WHERE state = 'next_talk' AND created_at > ?2
                       AND (device IS NULL OR device = '*' OR device = ?1)
                     ORDER BY created_at, rowid LIMIT ?3"
                ))?;
                let rows = statement.query_map(
                    params![device, now.saturating_sub(NEXT_TALK_MS) as i64, NEXT_TALK_AT_ONCE as i64],
                    Item::of,
                )?;
                rows.collect()
            })
            .unwrap_or_default();
        let claimed: Vec<Item> = items
            .into_iter()
            .filter(|item| {
                self.db
                    .with(|c| {
                        c.execute(
                            "UPDATE agent_outbox SET state = 'sending' WHERE id = ?1 AND state = 'next_talk'",
                            params![item.id],
                        )
                    })
                    .unwrap_or(0)
                    > 0
            })
            .collect();
        let (Some(channels), false) = (self.channels(), claimed.is_empty()) else { return };
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let me = self.clone();
        let device = device.to_string();
        handle.spawn(async move {
            for mut item in claimed {
                item.device = Some(device.clone());
                let via = channels.aloud(&item).await;
                me.mark(&item.id, states::SENT, None, Some(via.as_deref().unwrap_or("chat")));
            }
        });
    }

    /// «Скажу при разговоре»: when a conversation on a station ends (not one of our own lines said there), what
    /// waits for the next talk on that device is said there.
    pub fn follow_requests(self: &Arc<Self>, events: &crate::core::events::EventBus) {
        use crate::core::events::GatewayEvent;
        use crate::core::requests::{RequestKind, RequestStatus};
        let me = Arc::downgrade(self);
        events.on("outbox.next_talk", move |event| {
            let Some(outbox) = me.upgrade() else { return };
            let GatewayEvent::RequestUpdated { request } = event.as_ref() else { return };
            if request.status == RequestStatus::Active || request.kind == RequestKind::Say {
                return;
            }
            outbox.talked(&request.device);
        });
    }

    /// Starts the loop: a round on every signal and every 15 s.
    pub fn start(self: &Arc<Self>) {
        let back = self.restart();
        if back > 0 {
            tracing::info!(target: "outbox", "{back} item(s) cut while being sent are decided again");
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let me = Arc::downgrade(self);
        let signal = self.signal.clone();
        let stop = self.stop.clone();
        handle.spawn(async move {
            loop {
                match me.upgrade() {
                    Some(outbox) => outbox.round(now_ms()),
                    None => break,
                }
                tokio::select! {
                    _ = stop.cancelled() => break,
                    _ = signal.notified() => {}
                    _ = tokio::time::sleep(TICK) => {}
                }
            }
        });
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// After a start (docs/plans/always-on.md, section 10): an item cut while being sent is decided again, and goes
    /// again only by a channel it was not sent on: its chat line, written already, is not written twice. Held items
    /// stay held.
    pub fn restart(&self) -> usize {
        self.db.with(|c| c.execute("UPDATE agent_outbox SET state = 'new' WHERE state = 'sending'", [])).unwrap_or(0)
    }

    /// One round: new items, held items whose time came (as summaries where several wait), old `next_talk` items,
    /// and the cleaning once an hour.
    pub fn round(self: &Arc<Self>, now: u64) {
        // A move of the hub holds the home: what waits is sent by whoever is the hub after it.
        if self.channels().is_none() || self.db.held() {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let ids: Vec<String> = self
            .db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT id FROM agent_outbox WHERE state = 'new' ORDER BY created_at, rowid LIMIT 50")?;
                let rows = statement.query_map([], |row| row.get(0))?;
                rows.collect()
            })
            .unwrap_or_default();
        let mut due = ids;
        due.extend(self.summaries(now));
        for id in due {
            let me = self.clone();
            handle.spawn(async move {
                me.process(&id).await;
            });
        }
        // A `next_talk` item never said stays in the chat only.
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE agent_outbox SET state = 'sent' WHERE state = 'next_talk' AND created_at <= ?1",
                params![now.saturating_sub(NEXT_TALK_MS) as i64],
            )
        });
        let cleaned = self.cleaned.load(std::sync::atomic::Ordering::Relaxed);
        if now.saturating_sub(cleaned) >= HOUR_MS {
            self.cleaned.store(now, std::sync::atomic::Ordering::Relaxed);
            self.clean(now);
        }
    }

    /// A round now, not at the next tick: «Не беспокоить» was switched in the panel.
    pub fn look_again(&self) {
        self.signal.notify_one();
    }

    /// The held items whose time came, and those held for «Не беспокоить» once it is off. Several of one source held for
    /// the quiet hours, «Не беспокоить» or the day's count become one summary, and a person's items the judge merged one
    /// message: the ids to decide now.
    fn summaries(&self, now: u64) -> Vec<String> {
        let free = self.undisturbed(now);
        let due: Vec<Item> = self
            .db
            .with(|c| {
                let mut statement = c.prepare(&format!(
                    "SELECT {COLUMNS} FROM agent_outbox WHERE state = 'held'
                       AND (deliver_at <= ?1 OR (reason = 'dnd' AND ?2)) ORDER BY created_at"
                ))?;
                let rows = statement.query_map(params![now as i64, free], Item::of)?;
                rows.collect()
            })
            .unwrap_or_default();
        let mut groups: BTreeMap<(String, String, String), Vec<Item>> = BTreeMap::new();
        let mut ids = Vec::new();
        for item in due {
            let reason = item.reason.clone().unwrap_or_default();
            let merged = item.judge.as_deref().is_some_and(|judge| judge.starts_with("merge"));
            let group = match reason.as_str() {
                _ if merged => Some(("merge".to_string(), String::new())),
                "quiet_hours" | "dnd" | "day_limit" => Some((reason.clone(), item.source.clone())),
                _ => None,
            };
            match group {
                Some((reason, source)) => {
                    groups.entry((reason, source, item.person.clone().unwrap_or_default())).or_default().push(item)
                }
                None => ids.push(item.id),
            }
        }
        for ((reason, source, person), items) in groups {
            if items.len() == 1 {
                ids.extend(items.into_iter().map(|item| item.id));
                continue;
            }
            if let Some(id) = self.summary(&reason, &source, &person, &items, now) {
                ids.push(id);
            }
        }
        ids
    }

    /// One item for several: written `new`, the others `merged` into it.
    fn summary(&self, reason: &str, source: &str, person: &str, items: &[Item], now: u64) -> Option<String> {
        let head = match reason {
            "quiet_hours" => crate::tr!(always_on::during_quiet_hours),
            "dnd" => crate::tr!(always_on::while_do_not),
            "day_limit" => crate::tr!(always_on::put_off),
            _ => crate::tr!(always_on::some_news),
        };
        let lines: Vec<String> = items.iter().map(|item| format!("• {}", crate::inbox::cut(&item.text, 300))).collect();
        let loudest = items.iter().map(|item| item.urgency).max_by_key(|urgency| match urgency {
            Urgency::Now => 2,
            Urgency::NextTalk => 1,
            _ => 0,
        })?;
        let first = items.first()?;
        let source = if source.is_empty() { sources::SYSTEM } else { source };
        let summary = NewItem::new(&first.key, source, Why::News, loudest, &format!("{head}\n{}", lines.join("\n")))
            .person((!person.is_empty()).then_some(person));
        let written = self.insert(summary, states::NEW, now).ok()?;
        // Merged by the judge once: it does not see the message again.
        if reason == "merge" {
            let _ = self
                .db
                .with(|c| c.execute("UPDATE agent_outbox SET judge = 'merged' WHERE id = ?1", params![written.id]));
        }
        let _ = self.db.transaction(|tx| {
            for item in items {
                tx.execute(
                    "UPDATE agent_outbox SET state = 'merged', merged_into = ?2 WHERE id = ?1",
                    params![item.id, written.id],
                )?;
            }
            Ok(())
        });
        Some(written.id)
    }

    /// Old rows go: 30 days on a computer, 7 on a station, with at most 500 rows there.
    pub fn clean(&self, now: u64) -> usize {
        let keep = if self.station { KEEP_STATION_MS } else { KEEP_COMPUTER_MS };
        let mut gone = self
            .db
            .with(|c| {
                c.execute(
                    "DELETE FROM agent_outbox WHERE created_at < ?1 AND state NOT IN ('held', 'new', 'sending')",
                    params![now.saturating_sub(keep) as i64],
                )
            })
            .unwrap_or(0);
        if self.station {
            gone += self
                .db
                .with(|c| {
                    c.execute(
                        "DELETE FROM agent_outbox WHERE state NOT IN ('held', 'new', 'sending') AND id NOT IN
                           (SELECT id FROM agent_outbox ORDER BY created_at DESC, rowid DESC LIMIT ?1)",
                        params![ROWS_STATION],
                    )
                })
                .unwrap_or(0);
        }
        gone
    }

    /// «Журнал»: the newest items, of one source if named.
    pub fn journal(&self, source: Option<&str>, limit: usize) -> Vec<Item> {
        self.db
            .with(|c| {
                let mut statement = c.prepare(&format!(
                    "SELECT {COLUMNS} FROM agent_outbox WHERE (?1 IS NULL OR source = ?1)
                     ORDER BY created_at DESC, rowid DESC LIMIT ?2"
                ))?;
                let rows = statement.query_map(params![source, limit.min(500) as i64], Item::of)?;
                rows.collect()
            })
            .unwrap_or_default()
    }

    /// The last held and dropped items, newest first: «почему ты молчал?».
    pub fn unsaid(&self, limit: usize) -> Vec<Item> {
        self.db
            .with(|c| {
                let mut statement = c.prepare(&format!(
                    "SELECT {COLUMNS} FROM agent_outbox WHERE state IN ('held', 'dropped', 'quiet')
                     ORDER BY created_at DESC, rowid DESC LIMIT ?1"
                ))?;
                let rows = statement.query_map(params![limit as i64], Item::of)?;
                rows.collect()
            })
            .unwrap_or_default()
    }

    /// Lines for «Сейчас»: what went to the chat only in the last hours and nobody has heard. Not what did not begin to
    /// play: a minute later it means nothing, and an ear may have said it.
    pub fn now_lines(&self, now: u64) -> Vec<String> {
        self.db
            .with(|c| {
                let mut statement = c.prepare(
                    "SELECT text FROM agent_outbox WHERE state IN ('sent', 'next_talk', 'quiet') AND via = 'chat'
                       AND created_at > ?1 AND reaction IS NULL AND source NOT IN ('system', 'player')
                     ORDER BY created_at DESC, rowid DESC LIMIT ?2",
                )?;
                let rows = statement
                    .query_map(params![now.saturating_sub(NOW_LINES_MS) as i64, NOW_LINES as i64], |row| {
                        row.get::<_, String>(0)
                    })?;
                rows.collect::<rusqlite::Result<Vec<String>>>()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|text| crate::inbox::cut(text.lines().next().unwrap_or_default(), 120))
            .collect()
    }
}

/// An item's state in plain words, for «Журнал».
pub fn state_words(item: &Item) -> String {
    match item.state.as_str() {
        states::SENT if item.via.as_deref().is_some_and(|via| via.starts_with("speaker")) => {
            crate::tr!(always_on::said)
        }
        states::SENT if item.via.as_deref() == Some("phone") => crate::tr!(always_on::sent_to_phone),
        states::SENT => crate::tr!(always_on::written_to_chat),
        states::NEXT_TALK => crate::tr!(always_on::will_say_at),
        states::HELD => crate::tr!(always_on::put_off_2),
        states::MERGED => crate::tr!(always_on::said_with_others),
        states::QUIET => crate::tr!(always_on::kept_quiet),
        states::DROPPED => crate::tr!(always_on::not_said),
        _ => crate::tr!(always_on::sending),
    }
}

/// A reason's plain words, if the item has one.
pub fn reason_words(item: &Item) -> Option<String> {
    let reason = item.reason.as_deref()?;
    let known = [
        Reason::Same,
        Reason::At,
        Reason::Late,
        Reason::Freedom,
        Reason::Offers,
        Reason::DayLimit,
        Reason::QuietHours,
        Reason::Dnd,
        Reason::Fuse,
        Reason::Skipped,
        Reason::Judge,
    ];
    known.into_iter().find(|known| known.as_str() == reason).map(Reason::words)
}

/// The minute of the day by the home's clock.
pub fn local_minute(now: u64, zone: Tz) -> u16 {
    Utc.timestamp_millis_opt(now as i64)
        .single()
        .map(|at| {
            let local = at.with_timezone(&zone);
            (local.hour() * 60 + local.minute()) as u16
        })
        .unwrap_or_default()
}

/// The minute of the day by the home's clock now: what an ear reads the quiet hours by.
pub fn home_minute() -> u16 {
    local_minute(now_ms(), crate::talk::chat::home_zone())
}

/// The next time after `now` the home's clock shows this minute of the day.
pub fn next_local(now: u64, zone: Tz, minute: u16) -> u64 {
    let Some(local) = Utc.timestamp_millis_opt(now as i64).single().map(|at| at.with_timezone(&zone)) else {
        return now + DAY_MS;
    };
    let time = NaiveTime::from_hms_opt(u32::from(minute / 60), u32::from(minute % 60), 0).unwrap_or_default();
    for days in 0..3 {
        let date = local.date_naive() + chrono::Duration::days(days);
        if let Some(at) = zone.from_local_datetime(&date.and_time(time)).earliest() {
            let at = at.timestamp_millis().max(0) as u64;
            if at > now {
                return at;
            }
        }
    }
    now + DAY_MS
}

#[cfg(test)]
mod tests;
