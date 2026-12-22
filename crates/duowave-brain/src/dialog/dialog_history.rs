//! The recent exchange per device, for follow-up questions. A long pause starts the dialog over — unless the device
//! is held: a work started from it goes on, and half an hour after it last changed (docs/plans/audio-interface.md,
//! «Разговор помнится»).

use std::collections::HashMap;

use crate::dialog::llm::{AssistantTurn, LlmMessage};
use crate::utils::time::now_ms;

pub struct DialogHistory {
    /// Question and answer pairs kept.
    max_turns: usize,
    ttl_ms: u64,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
    dialogs: HashMap<String, Dialog>,
    /// A device's dialog kept past the pause until then (ms since the epoch).
    holds: HashMap<String, u64>,
}

/// The device a conversation's history key is of: the station's tag, or the computer for the panel's talk
/// (`panel:<person>`). None for a history of its own (the workshop's agent, a game's host).
pub fn device_of(key: &str) -> Option<&str> {
    if key.starts_with("panel:") {
        return Some(crate::talk::COMPUTER);
    }
    (!key.contains(':')).then_some(key)
}

struct Dialog {
    turns: Vec<LlmMessage>,
    at: u64,
    /// What the device said or showed up to this time is in the turns already (`weave`).
    seen: u64,
}

/// Something the device said or showed outside this conversation's own answers (a work's result), at `at` (ms since
/// the epoch), in the words the history keeps it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub at: u64,
    pub text: String,
}

impl DialogHistory {
    pub fn new(max_turns: usize, ttl_ms: u64) -> DialogHistory {
        DialogHistory::with_clock(max_turns, ttl_ms, now_ms)
    }

    /// With its own clock: tests.
    pub fn with_clock(max_turns: usize, ttl_ms: u64, now: impl Fn() -> u64 + Send + Sync + 'static) -> DialogHistory {
        DialogHistory { max_turns, ttl_ms, now: Box::new(now), dialogs: HashMap::new(), holds: HashMap::new() }
    }

    /// The device's dialogs kept past the pause until `until` (ms since the epoch); a later hold replaces an earlier.
    pub fn hold(&mut self, device: &str, until: u64) {
        self.holds.insert(device.to_string(), until);
    }

    /// The questions and answers so far: user and assistant turns in order.
    pub fn turns(&mut self, key: &str) -> Vec<LlmMessage> {
        self.live(key).map(|dialog| dialog.turns.clone()).unwrap_or_default()
    }

    /// The dialog while it lasts: a long pause with no hold ends it.
    fn live(&mut self, key: &str) -> Option<&mut Dialog> {
        let now = (self.now)();
        let held = device_of(key).and_then(|device| self.holds.get(device)).is_some_and(|until| *until > now);
        let at = self.dialogs.get(key)?.at;
        if now.saturating_sub(at) > self.ttl_ms && !held {
            self.dialogs.remove(key);
            return None;
        }
        self.dialogs.get_mut(key)
    }

    /// Since when the device's sayings are not in the dialog yet (`weave`); None — no dialog to keep them in.
    pub fn seen(&mut self, key: &str) -> Option<u64> {
        self.live(key).map(|dialog| dialog.seen)
    }

    /// What the device said or showed after the last answer, kept as that answer's end in the order it came: each
    /// once (newer than what the dialog has seen). The turns still alternate: nothing is put in the person's mouth.
    pub fn weave(&mut self, key: &str, shown: &[Shown]) {
        let Some(dialog) = self.live(key) else { return };
        let mut shown: Vec<&Shown> = shown.iter().filter(|shown| shown.at > dialog.seen).collect();
        shown.sort_by_key(|shown| shown.at);
        // Kept with the question the answer was to, never in the answer: a model copies its own turns, and the face
        // once said «(After this answer, shown in the chat: …)» at the end of its answer (the owner's check of 19.12).
        if !matches!(dialog.turns.last(), Some(LlmMessage::Assistant(_))) {
            return;
        }
        let asked = dialog.turns.iter_mut().rev().find_map(|turn| match turn {
            LlmMessage::User(text) | LlmMessage::UserPictures { text, .. } => Some(text),
            _ => None,
        });
        let Some(asked) = asked else { return };
        for one in shown {
            *asked = format!("{}\n\n{}", asked.trim_end(), one.text.trim());
            dialog.seen = one.at;
        }
    }

    pub fn forget(&mut self, key: &str) {
        self.dialogs.remove(key);
    }

    /// `source`: where the answer came from (real data, a skill), kept with the question for the model to see.
    pub fn remember(&mut self, key: &str, question: &str, answer: &str, source: Option<&str>) {
        if self.max_turns == 0 || answer.is_empty() {
            return;
        }
        let asked = match source {
            Some(source) => format!("{question}\n\n({source})"),
            None => question.to_string(),
        };
        let mut turns = self.turns(key);
        // A new dialog has seen the device up to now: what was said before its first question is no part of it.
        let seen = self.dialogs.get(key).map_or_else(|| (self.now)(), |dialog| dialog.seen);
        turns.push(LlmMessage::User(asked));
        turns.push(LlmMessage::Assistant(AssistantTurn { content: answer.to_string(), ..AssistantTurn::default() }));
        let keep = self.max_turns * 2;
        if turns.len() > keep {
            turns.drain(..turns.len() - keep);
        }
        self.dialogs.insert(key.to_string(), Dialog { turns, at: (self.now)(), seen });
    }

    /// Words said right after the last answer (a correction of it, stage 6 of docs/plans/agent-first-decisions.md):
    /// kept as the end of that answer. None kept: nothing to add to.
    pub fn add_to_answer(&mut self, key: &str, words: &str) {
        let Some(dialog) = self.dialogs.get_mut(key) else { return };
        if let Some(LlmMessage::Assistant(answer)) = dialog.turns.last_mut() {
            answer.content = format!("{} {}", answer.content.trim_end(), words.trim());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    fn said(turns: &[LlmMessage]) -> Vec<String> {
        turns
            .iter()
            .map(|turn| match turn {
                LlmMessage::User(text) | LlmMessage::UserPictures { text, .. } => format!("user: {text}"),
                LlmMessage::Assistant(turn) => format!("assistant: {}", turn.content),
                LlmMessage::Tool(_) => "tool".into(),
            })
            .collect()
    }

    #[test]
    fn a_correction_said_after_the_answer_is_kept_as_its_end() {
        let mut history = DialogHistory::new(2, 60_000);
        history.add_to_answer("a", "Не сделала.");
        assert!(history.turns("a").is_empty(), "nothing to add to");
        history.remember("a", "подбери фильмы", "Запускаю: агент подберёт три фильма. ", None);
        history.add_to_answer("a", " Нет, я ничего не запустила. ");
        assert_eq!(
            said(&history.turns("a")),
            vec!["user: подбери фильмы", "assistant: Запускаю: агент подберёт три фильма. Нет, я ничего не запустила."]
        );
    }

    /// The re-check of 11.12, N48: the face named three dinners, then an agent's three games were shown in the chat,
    /// and «расскажи подробнее о второй» was answered about the second dinner — the history held only the face's own
    /// answers. What the device showed after an answer is that answer's end, once, in the order it came.
    #[test]
    fn what_the_device_showed_after_an_answer_is_kept_as_its_end_in_order_once() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let now = clock.clone();
        let mut history = DialogHistory::with_clock(4, 600_000, move || now.load(Ordering::SeqCst));
        let shown = |at: u64, text: &str| Shown { at, text: text.into() };
        history.weave("panel:u1", &[shown(900, "(игры)")]);
        assert!(history.turns("panel:u1").is_empty(), "no dialog: nothing to keep it in, and no turn made up");
        history.remember("panel:u1", "три варианта ужина", "Паста, лосось или ризотто.", None);
        assert_eq!(history.seen("panel:u1"), Some(1_000), "a new dialog has seen the device up to its answer");
        clock.store(5_000, Ordering::SeqCst);
        let before = shown(500, "(shown before the dialog began)");
        let games = shown(4_000, "(After this answer, shown in the chat: [р397] «Игры». Items: 1 «Билет на поезд».)");
        let more = shown(4_500, "(After this answer, said on the speaker: [р398] «Билет».)");
        history.weave("panel:u1", &[more.clone(), before.clone(), games.clone()]);
        history.weave("panel:u1", &[games.clone(), more.clone()]);
        let turns = said(&history.turns("panel:u1"));
        assert_eq!(
            turns,
            vec![
                format!("user: три варианта ужина\n\n{}\n\n{}", games.text, more.text),
                "assistant: Паста, лосось или ризотто.".to_string(),
            ]
        );
        history.remember("panel:u1", "расскажи подробнее о второй", "«7 чудес» — …", None);
        history.weave("panel:u1", std::slice::from_ref(&games));
        let turns = said(&history.turns("panel:u1"));
        assert_eq!(turns.len(), 4, "{turns:?}");
        assert_eq!(turns[3], "assistant: «7 чудес» — …", "a result kept once is not kept again");
    }

    #[test]
    fn keeps_the_last_exchanges_per_device_until_a_long_pause() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let now = clock.clone();
        let mut history = DialogHistory::with_clock(2, 60_000, move || now.load(Ordering::SeqCst));
        history.remember("a", "раз", "один", None);
        history.remember("a", "два", "два", Some("Ответ дан навыком колонки по настоящим данным."));
        history.remember("a", "три", "три", None);
        history.remember("a", "пусто", "", None);
        assert_eq!(
            said(&history.turns("a")),
            vec![
                "user: два\n\n(Ответ дан навыком колонки по настоящим данным.)",
                "assistant: два",
                "user: три",
                "assistant: три"
            ]
        );
        assert!(history.turns("b").is_empty(), "another device has its own dialog");
        clock.store(61_000, Ordering::SeqCst);
        assert_eq!(history.turns("a").len(), 4, "exactly the TTL still counts");
        clock.store(61_001, Ordering::SeqCst);
        assert!(history.turns("a").is_empty(), "a long pause starts over");
        history.remember("a", "снова", "да", None);
        history.forget("a");
        assert!(history.turns("a").is_empty());
        // A device held (a work goes on): its dialog stays past the pause until the hold ends.
        history.remember("a", "сделай виджет", "делаю", None);
        history.hold("a", 61_001 + 600_000);
        clock.store(61_001 + 300_000, Ordering::SeqCst);
        assert_eq!(history.turns("a").len(), 2, "ten minutes on, the talk is remembered");
        clock.store(61_001 + 600_001, Ordering::SeqCst);
        assert!(history.turns("a").is_empty(), "the hold ended: the pause counts again");
        history.remember("panel:u1", "сделай виджет", "делаю", None);
        history.hold(crate::talk::COMPUTER, 61_001 + 1_200_000);
        clock.store(61_001 + 900_000, Ordering::SeqCst);
        assert_eq!(history.turns("panel:u1").len(), 2, "the panel's talk is the computer's");
        let mut none = DialogHistory::new(0, 60_000);
        none.remember("a", "q", "a", None);
        assert!(none.turns("a").is_empty(), "DIALOG_HISTORY_TURNS=0 keeps nothing");
    }
}
