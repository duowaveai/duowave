//! The short memory of each talk (docs/plans/task-threads.md, section 4): the exchanges a follow-up question needs.
//! Whose talk it is says its key (talk_key.rs), and each remembers for its own time:
//!
//! - the general chat of a person, a speaker, a history of its own: the last exchanges, until a long pause — unless the
//!   device is held: a work started from it goes on, and half an hour after it last changed
//!   (docs/plans/audio-interface.md, «Разговор помнится»);
//! - a project: its last exchanges, with no end;
//! - a task: its whole talk, folded once it is long (`fold`).
//!
//! What a project's or a task's talk had before the program started is read from the chat's lines once (`begin`), in
//! the words the history would have kept them with; and again when words of it were written elsewhere (`reread`: a
//! phrase of the chat that went to a task).

use std::collections::HashMap;

use super::dialog_service::estimate_tokens;
use super::talk_key::{TalkKey, TalkOf};
use crate::dialog::llm::{AssistantTurn, LlmMessage};
use crate::utils::time::now_ms;

/// A task's talk at most, in tokens: past it the older answers keep their first phrase (`fold`).
pub const TASK_TOKENS: u32 = 6_000;
/// The talks that stay (projects, tasks) the program holds at most: the one not used the longest goes, its lines keep
/// it.
const HELD: usize = 24;
/// The exchanges at a talk's end that stay whole when it is folded.
const WHOLE: usize = 2;
/// A first phrase at most, in characters.
const FIRST: usize = 200;
/// An exchange older than this says how long ago it was, in a talk with no end.
const OLD_MS: u64 = 60 * 60_000;

pub struct DialogHistory {
    /// Question and answer pairs kept.
    max_turns: usize,
    ttl_ms: u64,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
    /// By the key's string.
    dialogs: HashMap<String, Dialog>,
    /// A device's dialog kept past the pause until then (ms since the epoch).
    holds: HashMap<String, u64>,
}

/// What stands before an answer, in its order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    /// The person's words.
    Asked(String),
    /// A note of the gateway's: where an answer came from, what was shown after the answer before.
    Note(String),
}

impl Part {
    fn text(&self) -> &str {
        match self {
            Part::Asked(text) | Part::Note(text) => text,
        }
    }
}

/// A question and its answer. The last of a talk may still wait for one: the next question goes on with it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Exchange {
    at: u64,
    parts: Vec<Part>,
    answer: Option<String>,
}

impl Exchange {
    fn asked(&self) -> String {
        joined(self.parts.iter().map(Part::text))
    }

    fn tokens(&self) -> u32 {
        self.parts.iter().map(|part| estimate_tokens(part.text())).sum::<u32>()
            + self.answer.as_deref().map_or(0, estimate_tokens)
    }
}

fn joined<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    texts.map(str::trim).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n\n")
}

struct Dialog {
    exchanges: Vec<Exchange>,
    at: u64,
    /// What the talk was shown up to this time is in the exchanges already (`weave`).
    seen: u64,
    /// Its lines have words the exchanges have not: they are read again (`reread`).
    behind: bool,
}

/// Something shown or said in a talk outside its own answers (a work's result), at `at` (ms since the epoch), in the
/// words the history keeps it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub at: u64,
    pub text: String,
}

/// A line of a talk as the chat's store keeps it, for a talk the program does not hold (`begin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The person's words.
    Asked { at: u64, text: String },
    /// The answer to them.
    Answered { at: u64, text: String },
    /// Anything else that stood there, as the history keeps it.
    Shown(Shown),
}

impl DialogHistory {
    pub fn new(max_turns: usize, ttl_ms: u64) -> DialogHistory {
        DialogHistory::with_clock(max_turns, ttl_ms, now_ms)
    }

    /// With its own clock: tests.
    pub fn with_clock(max_turns: usize, ttl_ms: u64, now: impl Fn() -> u64 + Send + Sync + 'static) -> DialogHistory {
        DialogHistory { max_turns, ttl_ms, now: Box::new(now), dialogs: HashMap::new(), holds: HashMap::new() }
    }

    /// The talk is kept past the pause until `until` (ms since the epoch): a work asked for in it goes on. A later hold
    /// replaces an earlier. A project's and a task's have no pause.
    pub fn hold(&mut self, talk: &TalkOf, until: u64) {
        if !talk.stays() {
            self.holds.insert(talk.name(), until);
        }
    }

    /// The questions and answers so far: user and assistant turns in order.
    pub fn turns(&mut self, key: impl Into<TalkKey>) -> Vec<LlmMessage> {
        let (key, now) = (key.into(), (self.now)());
        let stays = key.of.stays();
        let Some(dialog) = self.live(&key) else { return Vec::new() };
        dialog
            .exchanges
            .iter()
            .filter_map(|exchange| Some((exchange, exchange.answer.as_ref()?)))
            .flat_map(|(exchange, answer)| {
                let old = Some(now.saturating_sub(exchange.at)).filter(|ago| stays && *ago > OLD_MS).map(long_ago);
                let asked = exchange.asked();
                let asked = joined([asked.as_str(), old.as_deref().unwrap_or_default()].into_iter());
                let answer = AssistantTurn { content: answer.clone(), ..AssistantTurn::default() };
                [LlmMessage::User(asked), LlmMessage::Assistant(answer)]
            })
            .collect()
    }

    /// The person's words that got no answer yet, and what was shown before the talk's first question: they go before
    /// the next question, in its message, so the turns alternate and nothing is put in anybody's mouth.
    pub fn waiting(&mut self, key: impl Into<TalkKey>) -> Option<String> {
        let last = self.live(&key.into())?.exchanges.last()?;
        (last.answer.is_none()).then(|| last.asked()).filter(|text| !text.is_empty())
    }

    /// The dialog while it lasts: a long pause with no hold ends it. A project's and a task's do not end.
    fn live(&mut self, key: &TalkKey) -> Option<&mut Dialog> {
        let now = (self.now)();
        let id = key.id();
        let dialog = self.dialogs.get(&id)?;
        if !key.of.stays() {
            let held = self.holds.get(&key.of.name()).is_some_and(|until| *until > now);
            if now.saturating_sub(dialog.at) > self.ttl_ms && !held {
                self.dialogs.remove(&id);
                return None;
            }
        }
        self.dialogs.get_mut(&id)
    }

    /// Whether the talk is one the chat's lines keep and the program does not hold, or holds behind them (`reread`):
    /// they are read then (`begin`). An agent's own history is not in them: a line does not say which agent's view it
    /// was.
    pub fn asleep(&self, key: &TalkKey) -> bool {
        let held = || self.dialogs.get(&key.id()).is_some_and(|dialog| !dialog.behind);
        self.max_turns > 0 && key.of.stays() && key.agent.is_none() && !held()
    }

    /// Words of the talk were written elsewhere: its lines are read again before the next answer.
    pub fn reread(&mut self, talk: &TalkOf) {
        if let Some(dialog) = self.dialogs.get_mut(&talk.name()).filter(|_| talk.stays()) {
            dialog.behind = true;
        }
    }

    /// The talk as its lines keep it, the oldest first. Nothing when the program holds it already. Lines with no words
    /// (the memory is off) take nothing from what it holds.
    pub fn begin(&mut self, key: &TalkKey, lines: Vec<Line>) {
        if !self.asleep(key) {
            return;
        }
        let now = (self.now)();
        if lines.is_empty() {
            if let Some(held) = self.dialogs.get_mut(&key.id()) {
                held.behind = false;
                return;
            }
        }
        let mut seen = 0;
        let mut exchanges: Vec<Exchange> = Vec::new();
        for line in lines {
            match line {
                Line::Asked { at, text } => {
                    seen = seen.max(at);
                    add(&mut exchanges, at, Part::Asked(text), true);
                }
                Line::Answered { at, text } => {
                    seen = seen.max(at);
                    match exchanges.last_mut() {
                        // Of its answer's time, as `remember` keeps it: older words may have waited for it.
                        Some(open) if open.answer.is_none() => (open.at, open.answer) = (at, Some(text)),
                        // An answer to nothing the lines keep (a work begun by a tap): what was shown.
                        _ => add(
                            &mut exchanges,
                            at,
                            Part::Note(format!("(Shown in this talk: «{}»)", text.trim())),
                            false,
                        ),
                    }
                }
                Line::Shown(shown) => {
                    seen = seen.max(shown.at);
                    add(&mut exchanges, shown.at, Part::Note(shown.text), false);
                }
            }
        }
        self.trim(key, &mut exchanges);
        // A talk with no lines yet has seen everything up to now.
        let seen = if exchanges.is_empty() { now } else { seen };
        self.keep(key, Dialog { exchanges, at: now, seen, behind: false });
    }

    /// Keeps a dialog; the staying talk not used the longest goes when there are too many.
    fn keep(&mut self, key: &TalkKey, dialog: Dialog) {
        self.dialogs.insert(key.id(), dialog);
        if !key.of.stays() {
            return;
        }
        let mut staying: Vec<(String, u64)> = self
            .dialogs
            .iter()
            .filter(|(id, _)| TalkKey::from(id.as_str()).of.stays())
            .map(|(id, dialog)| (id.clone(), dialog.at))
            .collect();
        staying.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        for (id, _) in staying.into_iter().skip(HELD) {
            if id != key.id() {
                self.dialogs.remove(&id);
            }
        }
    }

    /// A talk as long as its kind keeps it.
    fn trim(&self, key: &TalkKey, exchanges: &mut Vec<Exchange>) {
        if let TalkOf::Task(_) = key.of {
            return fold(exchanges, TASK_TOKENS);
        }
        let answered = exchanges.iter().filter(|exchange| exchange.answer.is_some()).count();
        let over = answered.saturating_sub(self.max_turns);
        exchanges.drain(..over);
    }

    /// Since when what was shown is not in the dialog yet (`weave`); None — no dialog to keep it in.
    pub fn seen(&mut self, key: impl Into<TalkKey>) -> Option<u64> {
        self.live(&key.into()).map(|dialog| dialog.seen)
    }

    /// What the talk was shown after its last answer, kept as that answer's end in the order it came: each once (newer
    /// than what the dialog has seen). The turns still alternate: nothing is put in the person's mouth.
    pub fn weave(&mut self, key: impl Into<TalkKey>, shown: &[Shown]) {
        let key = key.into();
        let Some(dialog) = self.live(&key) else { return };
        let mut shown: Vec<&Shown> = shown.iter().filter(|shown| shown.at > dialog.seen).collect();
        shown.sort_by_key(|shown| shown.at);
        // Kept with the question the answer was to, never in the answer: a model copies its own turns, and the face
        // once said «(After this answer, shown in the chat: …)» at the end of its answer (the owner's check of 19.12).
        for one in shown {
            add(&mut dialog.exchanges, one.at, Part::Note(one.text.trim().to_string()), false);
            dialog.seen = one.at;
        }
    }

    /// The talk starts over. A project's and a task's lines stay in the chat, and the program does not read them again
    /// while it runs.
    pub fn forget(&mut self, key: impl Into<TalkKey>) {
        let (key, now) = (key.into(), (self.now)());
        if key.of.stays() {
            return self.keep(&key, Dialog { exchanges: Vec::new(), at: now, seen: now, behind: false });
        }
        self.dialogs.remove(&key.id());
    }

    /// `source`: where the answer came from (real data, a skill), kept with the question for the model to see.
    pub fn remember(&mut self, key: impl Into<TalkKey>, question: &str, answer: &str, source: Option<&str>) {
        if self.max_turns == 0 || answer.is_empty() {
            return;
        }
        let (key, now) = (key.into(), (self.now)());
        // A new dialog has seen the talk up to now: what was shown before its first question is no part of it.
        let (mut exchanges, seen, behind) = match self.live(&key) {
            Some(dialog) => (std::mem::take(&mut dialog.exchanges), dialog.seen, dialog.behind),
            None => (Vec::new(), now, false),
        };
        // Words that still wait for an answer, and what was shown before the first question, go with this one.
        let mut asked = match exchanges.pop_if(|last| last.answer.is_none()) {
            Some(open) => open.parts,
            None => Vec::new(),
        };
        asked.push(Part::Asked(question.to_string()));
        asked.extend(source.map(|source| Part::Note(format!("({source})"))));
        exchanges.push(Exchange { at: now, parts: asked, answer: Some(answer.to_string()) });
        self.trim(&key, &mut exchanges);
        self.keep(&key, Dialog { exchanges, at: now, seen, behind });
    }

    /// Words said right after the last answer (a correction of it, stage 6 of docs/plans/agent-first-decisions.md):
    /// kept as the end of that answer. None kept: nothing to add to.
    pub fn add_to_answer(&mut self, key: impl Into<TalkKey>, words: &str) {
        let Some(dialog) = self.dialogs.get_mut(&key.into().id()) else { return };
        let answered = dialog.exchanges.iter_mut().rev().find_map(|exchange| exchange.answer.as_mut());
        if let Some(answer) = answered {
            *answer = format!("{} {}", answer.trim_end(), words.trim());
        }
    }
}

/// A part goes to the exchange it belongs to: the person's words begin a new one (`asks`) unless the last still waits
/// for its answer; what was shown stands with the last question, answered or not.
fn add(exchanges: &mut Vec<Exchange>, at: u64, part: Part, asks: bool) {
    if part.text().trim().is_empty() {
        return;
    }
    match exchanges.last_mut() {
        Some(last) if !asks || last.answer.is_none() => last.parts.push(part),
        _ => exchanges.push(Exchange { at, parts: vec![part], answer: None }),
    }
}

/// How long ago an exchange was, as the model is told.
fn long_ago(ms: u64) -> String {
    let hours = ms / 3_600_000;
    match hours {
        0..=47 => format!("(Said {hours} h ago.)"),
        hours => format!("(Said {} days ago.)", hours / 24),
    }
}

/// A text's first phrase: its first line up to the end of its first sentence, at most `FIRST` characters.
fn first_phrase(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    let chars: Vec<char> = line.chars().collect();
    let end = (0..chars.len()).find(|at| {
        matches!(chars[*at], '.' | '!' | '?' | '…' | '。' | '！' | '？')
            && chars.get(at + 1).is_none_or(|next| next.is_whitespace())
    });
    let phrase: String = chars[..end.map_or(chars.len(), |at| at + 1)].iter().collect();
    let whole = phrase.chars().count() == text.trim().chars().count();
    let mut kept: String = phrase.chars().take(FIRST).collect();
    if !whole && !kept.ends_with('…') {
        kept.push_str(" …");
    }
    kept
}

/// A long talk made shorter by code, not by a model: the first words, all the person's words, the last answers whole,
/// the older ones (and what was shown) by their first phrase. Still too long, the person's middle words keep their
/// first phrase, then the middle goes.
fn fold(exchanges: &mut Vec<Exchange>, limit: u32) {
    let total = |exchanges: &[Exchange]| exchanges.iter().map(Exchange::tokens).sum::<u32>();
    if total(exchanges) <= limit {
        return;
    }
    let older = exchanges.len().saturating_sub(WHOLE);
    for at in 0..older {
        let exchange = &mut exchanges[at];
        exchange.answer = exchange.answer.as_deref().map(first_phrase);
        for part in &mut exchange.parts {
            if let Part::Note(text) = part {
                *text = first_phrase(text);
            }
        }
        if total(exchanges) <= limit {
            return;
        }
    }
    for at in 1..older {
        for part in &mut exchanges[at].parts {
            if let Part::Asked(text) = part {
                *text = first_phrase(text);
            }
        }
        if total(exchanges) <= limit {
            return;
        }
    }
    while exchanges.len() > WHOLE + 1 && total(exchanges) > limit {
        exchanges.remove(1);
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
        // A talk held (a work asked for in it goes on) stays past the pause until the hold ends.
        history.remember("a", "сделай виджет", "делаю", None);
        history.hold(&TalkOf::Device("a".into()), 61_001 + 600_000);
        clock.store(61_001 + 300_000, Ordering::SeqCst);
        assert_eq!(history.turns("a").len(), 2, "ten minutes on, the talk is remembered");
        clock.store(61_001 + 600_001, Ordering::SeqCst);
        assert!(history.turns("a").is_empty(), "the hold ended: the pause counts again");
        history.remember("panel:u1", "сделай виджет", "делаю", None);
        history.remember("panel:u2", "сколько времени", "полдень", None);
        history.hold(&TalkOf::Person("u1".into()), 61_001 + 1_200_000);
        clock.store(61_001 + 900_000, Ordering::SeqCst);
        assert_eq!(history.turns("panel:u1").len(), 2, "the talk the work was asked for in");
        assert!(history.turns("panel:u2").is_empty(), "another person's at the same computer ended");
        let mut none = DialogHistory::new(0, 60_000);
        none.remember("a", "q", "a", None);
        assert!(none.turns("a").is_empty(), "DIALOG_HISTORY_TURNS=0 keeps nothing");
    }

    /// Words written into a task from elsewhere (docs/plans/task-threads.md, section 3): its talk is behind, reads its
    /// lines again before the next answer, and keeps what it holds when the lines have no words.
    #[test]
    fn a_task_reads_its_lines_again_after_words_from_elsewhere() {
        let mut history = DialogHistory::new(8, 60_000);
        let task = TalkOf::Task("7".into());
        let key = TalkKey::new(task.clone());
        let asked = |at: u64, text: &str| Line::Asked { at, text: text.into() };
        let answered = |at: u64, text: &str| Line::Answered { at, text: text.into() };
        assert!(history.asleep(&key), "held nothing yet");
        history.begin(&key, vec![asked(1, "сделай страницу"), answered(2, "Передаю.")]);
        assert!(!history.asleep(&key));
        history.reread(&task);
        assert!(history.asleep(&key), "behind its lines");
        history.begin(&key, Vec::new());
        assert_eq!(history.turns(&key).len(), 2, "the memory is off: what it holds stays");
        assert!(!history.asleep(&key));
        history.reread(&task);
        history.begin(
            &key,
            vec![asked(1, "сделай страницу"), answered(2, "Передаю."), asked(3, "и карту"), answered(4, "Да.")],
        );
        assert_eq!(history.turns(&key).len(), 4, "{:?}", said(&history.turns(&key)));
        // A general chat is not read from its lines.
        history.remember("panel:u1", "привет", "Привет!", None);
        history.reread(&TalkOf::Person("u1".into()));
        assert_eq!(history.turns("panel:u1").len(), 2);
    }

    /// A project's talk has no pause, and says how long ago its older exchanges were; a general one ends.
    #[test]
    fn a_project_s_talk_does_not_end_and_says_how_long_ago_it_was() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let now = clock.clone();
        let mut history = DialogHistory::with_clock(2, 60_000, move || now.load(Ordering::SeqCst));
        for key in ["panel:u1", "project:t-1"] {
            history.remember(key, "сколько стоит переезд", "Около тысячи евро.", None);
        }
        clock.store(1_000 + 3 * 24 * 3_600_000, Ordering::SeqCst);
        assert!(history.turns("panel:u1").is_empty(), "the general chat starts over");
        assert_eq!(
            said(&history.turns("project:t-1")),
            vec!["user: сколько стоит переезд\n\n(Said 3 days ago.)", "assistant: Около тысячи евро."]
        );
        for n in 1..=3 {
            history.remember("project:t-1", &format!("вопрос {n}"), "ответ", None);
        }
        assert_eq!(history.turns("project:t-1").len(), 4, "its last exchanges only");
        history.forget("project:t-1");
        assert!(history.turns("project:t-1").is_empty());
        assert!(!history.asleep(&"project:t-1".into()), "started over: its lines are not read again");
    }

    /// A talk the program does not hold is read from its lines once, in the words the history would have kept.
    #[test]
    fn a_talk_that_stays_begins_from_its_lines() {
        let clock = Arc::new(AtomicU64::new(10_000));
        let now = clock.clone();
        let mut history = DialogHistory::with_clock(8, 60_000, move || now.load(Ordering::SeqCst));
        let task = TalkKey::from("task:7");
        assert!(history.asleep(&task) && !history.asleep(&"panel:u1".into()));
        let shown = |at: u64, text: &str| Line::Shown(Shown { at, text: text.into() });
        history.begin(
            &task,
            vec![
                shown(1, "(The task's agent began.)"),
                Line::Asked { at: 2, text: "сделай страницу о Лиссабоне".into() },
                Line::Answered { at: 3, text: "Передаю агенту.".into() },
                shown(4, "(The task's agent: «Готово, четыре раздела».)"),
                Line::Asked { at: 5, text: "заголовок крупнее".into() },
            ],
        );
        assert_eq!(
            said(&history.turns(&task)),
            vec![
                "user: (The task's agent began.)\n\nсделай страницу о Лиссабоне\n\n(The task's agent: «Готово, \
                 четыре раздела».)",
                "assistant: Передаю агенту."
            ]
        );
        assert_eq!(history.waiting(&task).as_deref(), Some("заголовок крупнее"), "words with no answer yet");
        assert_eq!(history.seen(&task), Some(5));
        history.begin(&task, vec![Line::Asked { at: 9, text: "другое".into() }]);
        assert_eq!(history.waiting(&task).as_deref(), Some("заголовок крупнее"), "a talk held is not read again");
        history.remember(&task, "и цвет светлее", "Передала.", None);
        let turns = said(&history.turns(&task));
        assert_eq!(turns[2], "user: заголовок крупнее\n\nи цвет светлее");
        assert_eq!(history.waiting(&task), None);
        assert!(!history.asleep(&"task:8#butler".into()), "an agent's own view is not in the lines");
    }

    /// Words that waited days for an answer, read back from the lines: the exchange is as old as its answer, so the
    /// newest one is not marked as an old one.
    #[test]
    fn an_exchange_read_back_is_as_old_as_its_answer() {
        let now = 100 * OLD_MS;
        let mut history = DialogHistory::with_clock(8, 60_000, move || now);
        let task = TalkKey::from("task:7");
        history.begin(
            &task,
            vec![
                Line::Asked { at: now - 9 * OLD_MS, text: "найди билеты".into() },
                Line::Answered { at: now - 8 * OLD_MS, text: "Нашла два рейса.".into() },
                Line::Asked { at: now - 7 * OLD_MS, text: "а подешевле?".into() },
                Line::Answered { at: now - 1_000, text: "Есть с пересадкой.".into() },
            ],
        );
        let turns = said(&history.turns(&task));
        assert_ne!(turns[0], "user: найди билеты", "answered long ago, and it says so");
        assert_eq!(turns[2], "user: а подешевле?", "answered a moment ago");
    }

    /// A long talk of a task is folded by code: the first words, all the person's words and the last answers stay
    /// whole, the older answers keep their first phrase.
    #[test]
    fn a_long_talk_of_a_task_keeps_the_person_s_words_and_the_last_answers_whole() {
        let mut history = DialogHistory::new(8, 60_000);
        let long = format!("Сделано, раздел готов. {}", "Подробности раздела. ".repeat(100));
        for n in 1..=12 {
            history.remember("task:7", &format!("просьба номер {n}"), &long, None);
        }
        let turns = said(&history.turns("task:7"));
        assert_eq!(turns.len(), 24, "every exchange is there");
        for n in 1..=12 {
            assert_eq!(turns[(n - 1) * 2], format!("user: просьба номер {n}"));
        }
        assert_eq!(turns[1], "assistant: Сделано, раздел готов. …");
        assert!(turns[23].len() > long.len(), "the last answer is whole");
        let size: u32 = turns.iter().map(|turn| estimate_tokens(turn)).sum();
        assert!(size <= TASK_TOKENS + 200, "{size}");
    }

    #[test]
    fn a_first_phrase_is_the_first_sentence() {
        assert_eq!(first_phrase("Готово."), "Готово.");
        assert_eq!(first_phrase("Готово. Четыре раздела.\nИ карта."), "Готово. …");
        assert_eq!(first_phrase("Цена 3.50 евро за билет"), "Цена 3.50 евро за билет");
        assert!(first_phrase(&"слово ".repeat(100)).chars().count() <= FIRST + 2);
    }

    /// The talks that stay are held by the program up to a number: the one not used the longest is read from its lines
    /// the next time.
    #[test]
    fn only_so_many_staying_talks_are_held_at_once() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let now = clock.clone();
        let mut history = DialogHistory::with_clock(8, 60_000, move || now.load(Ordering::SeqCst));
        for n in 0..=HELD {
            clock.fetch_add(1, Ordering::SeqCst);
            history.remember(format!("task:{n}"), "вопрос", "ответ", None);
        }
        assert!(history.asleep(&"task:0".into()));
        assert!(!history.asleep(&"task:1".into()) && !history.asleep(&TalkKey::from(format!("task:{HELD}"))));
    }
}
