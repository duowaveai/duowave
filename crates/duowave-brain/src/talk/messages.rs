//! A contact's messages from Telegram through the inbox (docs/plans/always-on.md, stage 1). The bot's message is
//! written down first (`entry`), with the contact's chat as its key. A turn of its own tells it: the messages that
//! came while one was being told wait and go together, so «привет» and «как дела» make one line. The line goes to the
//! outbox, where quiet hours and «Не беспокоить» hold it, and it is said as the calls skill says a message: the
//! stations here and those this computer helps, a voice message as its sound.
//!
//! A message the computer passed on to a station's gateway (`discard`: a copy for playing) is told at once, as
//! before: that copy has nowhere to wait.
//!
//! **A station at the centre** (docs/plans/always-on.md, section 12) has no bot: the home's bot runs on the Турбо it
//! handed it to. There the bot's messages wait for the centre (`ForCentre`), which reads them every few seconds
//! (`GET /home/v1/messenger/inbox`) and puts them into its own inbox. While no centre reads, they go into this
//! gateway's inbox as before.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::door::Urgency;
use crate::inbox::worker::{Ended, Executor, Turn};
use crate::inbox::{sources, Event, Inbox, NewEvent, Put};
use crate::outbox::{Item, NewItem, Outbox, Why};
use crate::skills::own::calls_skill::{IncomingMessage, MessageEntry};

/// The executor that tells a contact's messages.
pub const EXECUTOR: &str = "telegram";
/// The outbox's source of these lines.
pub const SOURCE: &str = crate::outbox::sources::TELEGRAM;

/// A contact's chat as the inbox's key.
pub fn key_of(chat_id: &str) -> String {
    format!("telegram-{chat_id}")
}

/// The bot's messages go into the inbox. A copy to play (`discard`) and an empty message do not.
pub fn entry(inbox: &Arc<Inbox>) -> MessageEntry {
    let inbox = Arc::downgrade(inbox);
    Arc::new(move |message: &IncomingMessage| {
        let empty = message.file.is_none() && message.text.as_deref().is_none_or(str::is_empty);
        let Some(inbox) = inbox.upgrade().filter(|_| !message.discard && !empty) else { return false };
        let body = json!({
            "text": message.text,
            "from": message.from,
            "chatId": message.chat_id,
            "file": message.file.as_ref().map(|file| file.to_string_lossy().to_string()),
        });
        let event = NewEvent::message(&key_of(&message.chat_id), sources::TELEGRAM, "home", "").to(EXECUTOR).body(body);
        matches!(inbox.put(event), Put::Written(_) | Put::Same(_))
    })
}

/// A centre that read within this long reads on: a message waits here for it.
const CENTRE_READS_MS: u64 = 30_000;
/// The messages kept for the centre, at most, and for how long.
const FOR_CENTRE_MAX: usize = 200;
const FOR_CENTRE_MS: u64 = 6 * 60 * 60_000;

/// A message of the bot kept for the home's centre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// Grows across restarts: the time it came, in ms, or one more than the last.
    pub id: u64,
    pub at: u64,
    pub message: IncomingMessage,
}

/// The bot's messages a station centre reads from this computer (docs/plans/always-on.md, section 12).
#[derive(Default)]
pub struct ForCentre {
    list: Mutex<VecDeque<Kept>>,
    read_at: AtomicU64,
}

impl ForCentre {
    /// Whether a centre reads them: it read within the last 30 s.
    pub fn read_lately(&self, now: u64) -> bool {
        let at = self.read_at.load(Ordering::Relaxed);
        at > 0 && now.saturating_sub(at) < CENTRE_READS_MS
    }

    /// Keeps a message for the centre: its id.
    pub fn keep(&self, message: &IncomingMessage, now: u64) -> u64 {
        let mut list = self.list.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = list.back().map_or(now, |last| now.max(last.id + 1));
        list.push_back(Kept { id, at: now, message: message.clone() });
        while list.len() > FOR_CENTRE_MAX {
            list.pop_front();
        }
        id
    }

    /// The centre's read: the messages after `after`, the last it has. What it had is gone, and so is a message kept
    /// for 6 hours.
    pub fn read(&self, after: u64, now: u64) -> Vec<Kept> {
        self.read_at.store(now, Ordering::Relaxed);
        let mut list = self.list.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        list.retain(|kept| kept.id > after && now.saturating_sub(kept.at) < FOR_CENTRE_MS);
        list.iter().cloned().collect()
    }
}

/// This program's messages for the centre.
pub fn for_centre() -> &'static ForCentre {
    static FOR_CENTRE: LazyLock<ForCentre> = LazyLock::new(ForCentre::default);
    &FOR_CENTRE
}

/// The bot's entry on a computer that may run the home's bot: a message waits for the centre while it reads them,
/// else it takes the entry given (this gateway's inbox).
pub fn entry_for_home(own: MessageEntry, centre: &'static ForCentre) -> MessageEntry {
    Arc::new(move |message: &IncomingMessage| {
        let empty = message.file.is_none() && message.text.as_deref().is_none_or(str::is_empty);
        let now = crate::utils::time::now_ms();
        if !message.discard && !empty && centre.read_lately(now) {
            let id = centre.keep(message, now);
            tracing::info!(target: "inbox", "a message from Telegram waits for the centre ({id})");
            return true;
        }
        own(message)
    })
}

/// A message the centre read from the Турбо, into its inbox: by its id there, so a second read writes nothing.
pub fn from_turbo(inbox: &Inbox, turbo: &str, id: u64, message: &IncomingMessage) -> Put {
    let body = json!({ "text": message.text, "from": message.from, "chatId": message.chat_id });
    let event = NewEvent::message(&key_of(&message.chat_id), sources::TELEGRAM, "home", "")
        .to(EXECUTOR)
        .body(body)
        .idem(&format!("turbo:{turbo}:{id}"));
    inbox.put(event)
}

/// An event's message, as the calls skill takes it.
pub fn message_of(event: &Event) -> Option<IncomingMessage> {
    let text = |name: &str| event.body.get(name).and_then(Value::as_str).map(str::to_string);
    Some(IncomingMessage {
        from: text("from")?,
        chat_id: text("chatId").unwrap_or_default(),
        file: text("file").map(PathBuf::from),
        text: text("text").filter(|text| !text.trim().is_empty()),
        discard: false,
    })
}

/// An outbox item's message, when it is one.
pub fn of_item(item: &Item) -> Option<IncomingMessage> {
    let message = item.card.as_ref()?.get("telegram")?;
    let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::to_string);
    Some(IncomingMessage {
        from: text("from")?,
        chat_id: text("chatId").unwrap_or_default(),
        file: text("file").map(PathBuf::from),
        text: text("text"),
        discard: false,
    })
}

/// The messages of a batch in order, a sender's texts in a row joined into one: voice messages stay one by one.
pub fn merged(events: &[Event]) -> Vec<(String, IncomingMessage)> {
    let mut merged: Vec<(String, IncomingMessage)> = Vec::new();
    for event in events {
        let Some(message) = message_of(event) else { continue };
        if let Some((_, last)) = merged.last_mut() {
            let both_texts = last.file.is_none() && message.file.is_none();
            if both_texts && last.from == message.from {
                if let (Some(before), Some(text)) = (last.text.as_mut(), message.text.as_deref()) {
                    let ends = before.trim_end().ends_with(['.', '!', '?', '…']);
                    before.push_str(if ends { " " } else { ". " });
                    before.push_str(text.trim());
                }
                continue;
            }
        }
        merged.push((event.id.clone(), message));
    }
    merged
}

/// The words of a message as the chat and «Журнал» show them, and as the station says them.
pub fn words_of(message: &IncomingMessage) -> String {
    match (&message.file, &message.text) {
        (Some(_), _) => crate::tr!("Голосовое сообщение: {from}.", from = message.from),
        (None, Some(text)) => crate::tr!("{from} пишет: {text}", from = capitalized(&message.from), text = text),
        (None, None) => String::new(),
    }
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub struct MessageTurns {
    outbox: Weak<Outbox>,
}

impl MessageTurns {
    pub fn new(outbox: &Arc<Outbox>) -> Arc<MessageTurns> {
        Arc::new(MessageTurns { outbox: Arc::downgrade(outbox) })
    }
}

#[async_trait]
impl Executor for MessageTurns {
    async fn turn(&self, turn: Turn, _stop: CancellationToken) -> Ended {
        let Some(outbox) = self.outbox.upgrade() else { return Ended::Retry("the outbox is not running".into()) };
        let messages = merged(&turn.events);
        if messages.is_empty() {
            return Ended::Fail("no message in the events".into());
        }
        let mut told = Vec::new();
        for (first, message) in messages {
            let card = json!({ "telegram": {
                "from": message.from,
                "chatId": message.chat_id,
                "text": message.text,
                "file": message.file.as_ref().map(|file| file.to_string_lossy().to_string()),
            }});
            // A contact's message is news for the home: quiet hours hold it till the morning.
            let item = NewItem::new(&turn.key, SOURCE, Why::News, Urgency::Now, &words_of(&message))
                .card(card)
                .idem(&format!("tg:{first}"));
            told.push(format!("{:?}", outbox.send(item).await));
        }
        Ended::Done(told.join(", "))
    }
}

/// A line to the person for messages given up: «Не получилось разобрать сообщение из Telegram. Вот оно.»
pub fn given_up(outbox: &Arc<Outbox>, events: &[Event]) {
    for event in events.iter().filter(|event| event.source == sources::TELEGRAM) {
        let words = message_of(event).map(|message| words_of(&message)).unwrap_or_else(|| event.text());
        let text = format!("{}\n{words}", crate::tr!("Не получилось разобрать сообщение из Telegram. Вот оно."));
        let _ = outbox.put(
            NewItem::new(&event.key, crate::outbox::sources::SYSTEM, Why::Asked, Urgency::Whenever, &text)
                .idem(&format!("gave-up:{}", event.id)),
        );
    }
}

/// The events a restart cut that must not run twice (docs/plans/always-on.md, section 10): a line to the person each,
/// since it may have acted already. A message from Telegram is given back as it was.
pub fn cut_by_restart(outbox: &Arc<Outbox>, events: &[Event]) {
    given_up(outbox, events);
    for event in events.iter().filter(|event| event.source != sources::TELEGRAM) {
        let what = crate::inbox::cut(event.text().trim(), 200);
        let text = if what.is_empty() {
            crate::tr!("DuoWave перезапустился посреди дела и не стал его повторять: оно могло уже выполниться.")
        } else {
            crate::tr!(
                "DuoWave перезапустился посреди дела «{what}» и не стал его повторять: оно могло уже выполниться.",
                what = what
            )
        };
        let person = crate::talk::background::person_of(&event.root).map(|id| id.to_string());
        let _ = outbox.put(
            NewItem::new(&event.key, crate::outbox::sources::SYSTEM, Why::Asked, Urgency::Whenever, &text)
                .person(person.as_deref())
                .idem(&format!("cut:{}", event.id)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::{Delivery, EventKind, RowState};

    fn event(id: &str, from: &str, text: Option<&str>, file: Option<&str>) -> Event {
        Event {
            id: id.into(),
            key: "telegram-42".into(),
            source: sources::TELEGRAM.into(),
            kind: EventKind::Message,
            executor: Some(EXECUTOR.into()),
            body: json!({"from": from, "chatId": "42", "text": text, "file": file}),
            root: "home".into(),
            hops: 0,
            idem: None,
            delivery: Delivery::AtLeastOnce,
            state: RowState::Taken,
            tries: 0,
            not_before: 0,
            reason: None,
            result: None,
            taken_at: None,
            done_at: None,
            created_at: 0,
            course: None,
        }
    }

    /// A restart cut events that must not run twice (always-on.md, section 10): a line to the person each, once; a
    /// message from Telegram is given back as it was.
    #[tokio::test]
    async fn the_events_a_restart_cut_are_told_to_the_person_once() {
        let db = Arc::new(crate::storage::Db::memory());
        let settings =
            Arc::new(crate::settings::SettingsService::new(db.clone(), crate::core::events::EventBus::new()));
        let outbox = Outbox::new(db, settings, false, Arc::new(|| chrono_tz::Europe::Moscow), Arc::new(|| None));
        let mut order = event("e2", "мама", None, None);
        order.source = crate::inbox::sources::PERSON.into();
        order.key = "thread-t1".into();
        order.root = "person-anna".into();
        order.executor = Some("agent".into());
        order.body = json!({ "text": "закажи пиццу" });
        let events = [event("e1", "мама", Some("привет"), None), order];
        cut_by_restart(&outbox, &events);
        cut_by_restart(&outbox, &events);
        let lines: Vec<(String, Option<String>)> =
            outbox.journal(None, 10).into_iter().rev().map(|item| (item.text, item.person)).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].0.starts_with("Не получилось разобрать сообщение из Telegram."), "{lines:?}");
        assert_eq!(
            lines[1],
            (
                "DuoWave перезапустился посреди дела «закажи пиццу» и не стал его повторять: оно могло уже выполниться."
                    .to_string(),
                Some("anna".to_string())
            )
        );
    }

    /// Section 12: while a station centre reads them, the bot's messages wait here for it, and it takes each once into
    /// its inbox; a centre that stopped reading leaves them to this gateway's inbox.
    #[test]
    fn the_bots_messages_wait_for_the_centre_while_it_reads_them() {
        let centre: &'static ForCentre = Box::leak(Box::default());
        let own_took = Arc::new(Mutex::new(Vec::new()));
        let own: MessageEntry = {
            let own_took = own_took.clone();
            Arc::new(move |message: &IncomingMessage| {
                own_took.lock().unwrap().push(message.text.clone().unwrap_or_default());
                true
            })
        };
        let entry = entry_for_home(own, centre);
        let message = |text: &str| IncomingMessage {
            from: "мама".into(),
            chat_id: "42".into(),
            file: None,
            text: Some(text.into()),
            discard: false,
        };
        assert!(entry(&message("привет")));
        assert_eq!(*own_took.lock().unwrap(), ["привет"], "no centre reads: this gateway's inbox");
        let now = crate::utils::time::now_ms();
        assert!(centre.read(0, now).is_empty());
        assert!(entry(&message("как дела?")) && entry(&message("ты тут?")));
        assert_eq!(own_took.lock().unwrap().len(), 1, "they wait for the centre");
        let read = centre.read(0, now);
        assert_eq!(read.len(), 2);
        assert!(read[1].id > read[0].id);

        // The centre puts them into its inbox once, by their ids.
        let inbox = Inbox::new(Arc::new(crate::storage::Db::memory()), true);
        for kept in &read {
            assert!(matches!(from_turbo(&inbox, "mac", kept.id, &kept.message), Put::Written(_)));
        }
        assert!(matches!(from_turbo(&inbox, "mac", read[0].id, &read[0].message), Put::Same(_)), "read twice");
        let events = inbox.list(None, 10);
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|event| event.key == "telegram-42" && event.executor.as_deref() == Some(EXECUTOR)));
        // What it had is gone at its next read.
        assert!(centre.read(read[1].id, now).is_empty());
        // It stopped reading: this gateway's inbox again.
        assert!(!centre.read_lately(now + CENTRE_READS_MS));
    }

    #[test]
    fn a_senders_texts_in_a_row_make_one_line() {
        let events = [
            event("e1", "мама", Some("привет"), None),
            event("e2", "мама", Some("как дела?"), None),
            event("e3", "мама", None, Some("/tmp/voice.ogg")),
            event("e4", "папа", Some("еду"), None),
        ];
        let merged = merged(&events);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].0, "e1");
        assert_eq!(words_of(&merged[0].1), "Мама пишет: привет. как дела?");
        assert_eq!(words_of(&merged[1].1), "Голосовое сообщение: мама.");
        assert_eq!(words_of(&merged[2].1), "Папа пишет: еду");
    }
}
