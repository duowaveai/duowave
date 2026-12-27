//! A message sent twice is taken once (docs/plans/file-marks.md, section 2). A phone loses its connection more often
//! than a computer does: the hub may have taken twenty marks while the `start` never came back, and the person presses
//! «Отправить» again. With `once`, a key the screen makes for its message, the second one is answered with the first
//! one's own `start` and `done`, and no work begins twice.
//!
//! What a message given up on left behind is nothing: stopped before a word was said and before anybody took it
//! (`Chat::on_request`), its key is free again, and the same message begins anew.
//!
//! The keys are held in memory for a day. After a restart of the hub a key is new, and the screen looks into the talk
//! for its message first.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::Notify;

use crate::utils::time::now_ms;

/// Keys held, at most, and for how long.
const MOST: usize = 1_000;
const HELD_MS: u64 = 24 * 3_600_000;
/// Requests that ended before their key knew them, held at most.
const EARLY_MOST: usize = 32;
/// So long the second message waits for the end of the first.
const WAIT: Duration = Duration::from_secs(120);

/// How a message ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ended {
    pub said: String,
    /// What the screen shows, when it is not what is said.
    pub written: Option<String>,
    pub work: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    /// Being taken: it has no request yet.
    Taken,
    Going(String),
    /// Over, with its answer.
    Over(String, Ended),
}

#[derive(Debug)]
struct Entry {
    who: String,
    key: String,
    at: u64,
    state: State,
}

#[derive(Debug, Default)]
struct Held {
    entries: Vec<Entry>,
    /// What ended before its key was told of its request: the answer may be over before the route has read its start.
    early: Vec<(String, Option<Ended>)>,
}

/// The keys of the messages taken.
#[derive(Debug, Default)]
pub struct Once {
    held: Mutex<Held>,
    moved: Notify,
}

/// What becomes of a message with a key.
pub enum Taking {
    /// Nobody sent it yet, or what was sent was given up on.
    New(Slot),
    /// It was taken already: its request, and how it ended; `None` while it still goes on.
    Same(String, Option<Ended>),
    /// The first one is still being taken in.
    Busy,
}

/// The place of a message on its way in. Dropped before a request is told, it frees its key: nothing was begun.
pub struct Slot {
    once: Arc<Once>,
    who: String,
    key: String,
    bound: bool,
}

impl Slot {
    /// The request the message became.
    pub fn began(&mut self, request: &str) {
        if self.bound {
            return;
        }
        self.bound = true;
        let mut held = self.once.held();
        let early = held.early.iter().position(|(known, _)| known == request).map(|at| held.early.remove(at).1);
        let Some(at) = held.find(&self.who, &self.key) else { return };
        match early {
            None => held.entries[at].state = State::Going(request.to_string()),
            Some(Some(ended)) => held.entries[at].state = State::Over(request.to_string(), ended),
            Some(None) => {
                held.entries.remove(at);
            }
        }
        drop(held);
        self.once.moved.notify_waiters();
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.bound {
            return;
        }
        let mut held = self.once.held();
        if let Some(at) = held.find(&self.who, &self.key) {
            held.entries.remove(at);
        }
        drop(held);
        self.once.moved.notify_waiters();
    }
}

impl Held {
    fn find(&self, who: &str, key: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.who == who && entry.key == key)
    }
}

/// A key a screen may give: 8 to 64 letters, digits, `-` and `_`.
pub fn valid(key: &str) -> bool {
    (8..=64).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

impl Once {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes a message in by its key. While the first one goes on, the second waits for its end: whether it left
    /// anything behind is known only then.
    pub async fn take(self: &Arc<Self>, who: &str, key: &str) -> Taking {
        self.take_within(who, key, WAIT).await
    }

    async fn take_within(self: &Arc<Self>, who: &str, key: &str, wait: Duration) -> Taking {
        let until = tokio::time::Instant::now() + wait;
        loop {
            let moved = self.moved.notified();
            tokio::pin!(moved);
            // Heard from here on: a change between the look below and the wait is not missed.
            moved.as_mut().enable();
            let state = {
                let mut held = self.held();
                let old = now_ms().saturating_sub(HELD_MS);
                held.entries.retain(|entry| entry.at > old);
                match held.find(who, key) {
                    Some(at) => held.entries[at].state.clone(),
                    None => {
                        let over = (held.entries.len() + 1).saturating_sub(MOST);
                        held.entries.drain(..over);
                        let (who, key) = (who.to_string(), key.to_string());
                        let entry = Entry { who: who.clone(), key: key.clone(), at: now_ms(), state: State::Taken };
                        held.entries.push(entry);
                        return Taking::New(Slot { once: self.clone(), who, key, bound: false });
                    }
                }
            };
            if let State::Over(request, ended) = state {
                return Taking::Same(request, Some(ended));
            }
            if tokio::time::timeout_at(until, moved).await.is_err() {
                return match state {
                    State::Going(request) => Taking::Same(request, None),
                    _ => Taking::Busy,
                };
            }
        }
    }

    /// A request ended: with an answer, or given up on with nothing left of it.
    pub fn ended(&self, request: &str, ended: Option<Ended>) {
        let mut held = self.held();
        let its = held.entries.iter().position(|entry| matches!(&entry.state, State::Going(known) if known == request));
        match (its, ended) {
            (Some(at), Some(ended)) => held.entries[at].state = State::Over(request.to_string(), ended),
            (Some(at), None) => {
                held.entries.remove(at);
            }
            (None, ended) => {
                if held.entries.iter().any(|entry| entry.state == State::Taken) {
                    held.early.push((request.to_string(), ended));
                    let over = held.early.len().saturating_sub(EARLY_MOST);
                    held.early.drain(..over);
                }
                return;
            }
        }
        drop(held);
        self.moved.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0f8e1c52-1111";

    fn new(taking: Taking) -> Slot {
        match taking {
            Taking::New(slot) => slot,
            _ => panic!("the key is taken"),
        }
    }

    fn over(said: &str) -> Option<Ended> {
        Some(Ended { said: said.into(), written: None, work: Some("7".into()) })
    }

    #[test]
    fn a_key_is_plain_letters() {
        assert!(valid(KEY));
        for wrong in ["", "short", "with space here", "ключ-по-русски", &"a".repeat(65)] {
            assert!(!valid(wrong), "{wrong}");
        }
    }

    #[tokio::test]
    async fn the_second_message_gets_the_first_ones_answer() {
        let once = Arc::new(Once::default());
        new(once.take("anna", KEY).await).began("r-1");
        // The second comes while the first goes on, and waits for its end.
        let (again, telling) = (once.clone(), once.clone());
        let second = tokio::spawn(async move { again.take("anna", KEY).await });
        tokio::task::yield_now().await;
        telling.ended("r-1", over("Делаю правки: 3."));
        assert!(
            matches!(second.await.unwrap(), Taking::Same(request, ended) if request == "r-1" && ended == over("Делаю правки: 3."))
        );
        // Another person's key of the same letters is another message.
        assert!(matches!(once.take("boris", KEY).await, Taking::New(_)));
    }

    #[tokio::test]
    async fn what_was_refused_or_given_up_on_begins_anew() {
        let once = Arc::new(Once::default());
        // Refused before a request was made.
        drop(new(once.take("anna", KEY).await));
        // Given up on: stopped before a word.
        new(once.take("anna", KEY).await).began("r-1");
        once.ended("r-1", None);
        assert!(matches!(once.take("anna", KEY).await, Taking::New(_)));
    }

    #[tokio::test]
    async fn an_answer_over_before_its_start_was_read_is_known() {
        let once = Arc::new(Once::default());
        let mut slot = new(once.take("anna", KEY).await);
        once.ended("r-1", over("Готово."));
        slot.began("r-1");
        assert!(matches!(once.take("anna", KEY).await, Taking::Same(request, Some(_)) if request == "r-1"));
    }

    #[tokio::test]
    async fn the_wait_has_an_end() {
        let once = Arc::new(Once::default());
        let short = Duration::from_millis(5);
        let mut slot = new(once.take("anna", KEY).await);
        assert!(matches!(once.take_within("anna", KEY, short).await, Taking::Busy));
        slot.began("r-1");
        assert!(matches!(once.take_within("anna", KEY, short).await, Taking::Same(request, None) if request == "r-1"));
    }
}
