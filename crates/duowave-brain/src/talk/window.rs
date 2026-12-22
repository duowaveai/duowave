//! The open window (docs/plans/audio-interface-2.md, «К2»; docs/plans/agent-first-decisions.md, stage 4): a phrase
//! the microphone heard by itself — after our question or a work's line, without the button or the wake word. The
//! people in the room may be talking to each other: the window decides whether the phrase is said to the home.
//!
//! - A word that closes the window, the whole phrase («нет», «хватит», «спасибо»; «Чутьё»'s kind `window`): the
//!   question is declined, nothing is said. The answer to the layer's question in its pack's words, and the rules'
//!   own words about the work in focus («и ещё…», «как там», «подробнее»), are taken as they are.
//! - The answer to the brain's own question: the brain's, as before.
//! - Anything else the reader reads with the device's picture (talk/recent.rs, in its prompt beside «Сейчас»): what was
//!   said there lately, the result said last whole, the question open. Said to the home, it is taken — an act on its
//!   work (words to it, «подробнее», the answer), or the conversation's: the face answers with the hot result in its
//!   prompt («Расскажи больше о фильме …» right after the films, finding 20 of the hand check of 09.12). Not said to
//!   the home (`noise`), or nothing could read it: dropped — no request of the journal, nothing in the history, the
//!   audio side hears `dropped` and makes a short sound.
//!
//! No list of the acts the window takes: the picture decides, and each decision is an event of the course —
//! `window.taken`, `window.dropped` — for the night to learn from (stage 7).

use std::time::Instant;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::asked::Kind;
use super::reader::Verdict;
use super::rules::{Heard, TalkRules};
use super::works::Outcome;
use super::{Activator, Parts, Talk, TalkEvent, Turn};
use crate::config::ModelProfile;
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestPhase};
use crate::course;
use crate::dialog::DialogContext;
use crate::utils::time::now_ms;

/// What the window does with a phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sift {
    /// A word that closes the window: the question is declined.
    Close,
    /// The layer's rules took it.
    Rules(Heard),
    /// The reader decides with the device's picture.
    Read,
    /// The brain asked: the phrase is its answer.
    Brain,
    /// Not taken: no model can read it.
    Drop,
}

/// The rules' words that stay the window's about the work in focus.
fn of_the_work(heard: &Heard) -> bool {
    matches!(heard, Heard::Add { .. } | Heard::Status { .. } | Heard::Details)
}

/// What the window does with a phrase heard without the button on a device.
pub fn sift(parts: &Parts, text: &str, device: &str) -> Sift {
    let layer = &parts.talk;
    let rules = TalkRules::new(layer);
    let normalized = crate::skills::text::normalize(text);
    let reads = layer.reader().is_some_and(|reader| reader.ready());
    // «Нет, не надо» to «Что-то ещё добавить?» closes the window silently: nothing to add, the work goes on (20.11).
    if layer.asked.open(device).is_some_and(|question| question.kind == Kind::Extra)
        && super::ready::extra_answer(super::pack::of(layer.lang(device)), &normalized)
            == Some(super::ready::Answer::No)
    {
        return Sift::Close;
    }
    // The answer to the device's question first — a work's, else MagicPlace's («Поставить «Ленту»?»): «нет» to it is
    // its answer; to «Что-то ещё добавить?» it closes the window.
    if let Some(heard) = rules.answer_on(&normalized, device) {
        return Sift::Rules(heard);
    }
    // An act on a work when several fit («стоп» with two works going) is not the window's to close: the face asks
    // which one (Б4; the owner's check 68 of 19.12 — said right after the second «Передаю агенту», it only closed the
    // window). «Чутьё»'s `act` by its words, against the device's moment (Б9, step 2).
    let moment = layer.moment(device, super::windows::Channel::Voice, false, false);
    if moment.works.len() > 1 {
        let (_, answer) = crate::sense::home().act(text, Some(layer.lang(device)), &moment, false);
        if matches!(crate::sense::act::read(&answer, &moment), crate::sense::Choice::Which(..)) {
            return Sift::Brain;
        }
    }
    if crate::sense::home().window(text, None) == crate::sense::Window::Close {
        return Sift::Close;
    }
    if layer.asked.open_any(device).is_some_and(|question| question.kind == Kind::Talk) {
        return Sift::Brain;
    }
    // The rules' own words about the work in focus or the question open: «и ещё…», «как там», «подробнее».
    let focus = layer.asked.open(device).is_some()
        || !matches!(layer.meant(device, super::windows::Channel::Voice, None), crate::sense::Pick::None);
    if let Some(heard) = rules.hear(&normalized, device).filter(|heard| focus && of_the_work(heard)) {
        return Sift::Rules(heard);
    }
    if reads {
        Sift::Read
    } else {
        unread(layer, text, device)
    }
}

/// A phrase of the window no model can read: a work talked about here just now takes it «вдогонку», never let go (the
/// focus, talk/focus.rs; the owner's check 65 of 20.12: a correction 1.4 s after «Передаю агенту» was dropped); else
/// it is let go.
fn unread(layer: &super::layer::TalkLayer, text: &str, device: &str) -> Sift {
    match layer.near_work(device, super::windows::Channel::Voice) {
        Some(work) => {
            let label = format!("{}{}", super::pack::of(layer.lang(device)).work.label, work.id);
            Sift::Rules(Heard::Add { text: text.trim().to_string(), thing: Some(label) })
        }
        None => Sift::Drop,
    }
}

/// A phrase of the window: done here, or None — not the window's (said after the button), or the brain's answer.
pub fn begin(parts: &Parts, principal: &Principal, turn: &Turn) -> Option<Talk> {
    if turn.origin.activator != Activator::Answer {
        return None;
    }
    let device = turn.origin.device.clone();
    match sift(parts, &turn.text, &device) {
        Sift::Brain => {
            decided(parts, principal, turn, Decision::Taken { to: "brain", act: None }, course::How::Seen);
            None
        }
        Sift::Rules(heard) => {
            decided(parts, principal, turn, Decision::Taken { to: "rules", act: None }, course::How::Seen);
            Some(super::by_heard(parts, principal, turn, TalkRules::new(&parts.talk), heard))
        }
        Sift::Close => {
            if let Some(question) = parts.talk.asked.take(&device) {
                parts.talk.ended_asking(&question.work, Outcome::Declined);
            }
            tracing::info!(target: "talk", "the window on {device} was closed by a word");
            decided(parts, principal, turn, Decision::Taken { to: "close", act: None }, course::How::Seen);
            Some(nothing(false))
        }
        Sift::Drop => {
            tracing::info!(target: "talk", "the window on {device} did not take a phrase: no model reads");
            decided(parts, principal, turn, Decision::Dropped { why: "no_reader" }, course::How::Seen);
            Some(nothing(true))
        }
        Sift::Read => Some(read(parts, principal, turn)),
    }
}

/// An answer with nothing in it: the window closed by a word, or a phrase not taken.
fn nothing(dropped: bool) -> Talk {
    let (events, receiver) = mpsc::unbounded_channel();
    let _ = events.send(dropped_or_closed(dropped));
    Talk { events: receiver, cancel: CancellationToken::new() }
}

fn dropped_or_closed(dropped: bool) -> TalkEvent {
    TalkEvent::Done {
        said: String::new(),
        written: None,
        by: "home",
        ms: 0,
        work: None,
        asks: false,
        remind: None,
        dropped,
    }
}

/// What the window decided about a phrase, for the course.
enum Decision {
    /// Taken: by the rules, a word that closes, the brain's question, the reader's act (`act`), or the face.
    Taken { to: &'static str, act: Option<super::reader::Act> },
    /// Not taken, and why: `noise` (the reader: not said to the home), `unread`, `no_reader`.
    Dropped { why: &'static str },
}

/// `window.taken` or `window.dropped` in the course (rule 4): the phrase, the device, the work whose result was said
/// last there (its course, when it has one — the window is that talk's), and what was decided.
fn decided(parts: &Parts, principal: &Principal, turn: &Turn, decision: Decision, how: course::How) {
    let Some(db) = parts.talk.works().db() else { return };
    let device = &turn.origin.device;
    let works = parts.talk.works().all(None, None);
    let hot = super::recent::hot(&works, device, now_ms());
    let course = hot
        .and_then(|work| work.course.clone())
        .or_else(|| db.course().now_of(device))
        .unwrap_or_else(|| course::NONE.into());
    let (kind, data) = match decision {
        Decision::Taken { to, act } => (
            course::kinds::WINDOW_TAKEN,
            serde_json::json!({ "device": device, "to": to, "act": act.map(|act| format!("{act:?}").to_lowercase()), "why": turn.origin.why }),
        ),
        Decision::Dropped { why } => (
            course::kinds::WINDOW_DROPPED,
            serde_json::json!({ "device": device, "why": why, "after": turn.origin.why }),
        ),
    };
    let mut event = course::Event::new(course, kind, course::person(&principal.id), how)
        .text(turn.text.chars().take(300).collect::<String>())
        .data(data);
    if let Some(work) = hot {
        event = event.work(work.id.clone());
    }
    db.course().write(event);
}

/// The window's reader on a phrase (`Sift::Read`): it decides with the device's picture whether the phrase is said
/// to the home, and the decision is the course's. Thinking's turn (thinking/turn.rs) calls it before its request
/// of the journal, the talk layer's route (`read`) the same.
pub async fn judge(
    parts: &Parts,
    principal: &Principal,
    turn: &Turn,
    key: &str,
    context: DialogContext,
    cancel: CancellationToken,
) -> Verdict {
    let origin = turn.origin.clone().of(principal);
    let verdict = match parts.talk.reader() {
        Some(reader) => reader.read_in(key, origin, &turn.text, context, cancel, true).await,
        None => Verdict::Unread,
    };
    let device = &turn.origin.device;
    // A phrase nothing could read goes on to the face, never dropped unanswered: only what the reader read as noise is
    // let go (fix 13 of the recheck of 21.12: «А-а, как там статус?» and «Да, расскажи, чё говорили?» after a «Готово»
    // were dropped when the reader read nothing; the owner's check 70 of 19.12 was the same in «Разговор»).
    match &verdict {
        Verdict::Did(read) => {
            let to = Decision::Taken { to: "work", act: Some(read.act) };
            decided(parts, principal, turn, to, course::How::Guessed);
        }
        Verdict::Talk => {
            tracing::info!(target: "talk", "the window on {device} took a phrase for the conversation");
            decided(parts, principal, turn, Decision::Taken { to: "face", act: None }, course::How::Guessed);
        }
        Verdict::Noise => {
            tracing::info!(target: "talk", "the window on {device} did not take a phrase: not said to the home");
            decided(parts, principal, turn, Decision::Dropped { why: "noise" }, course::How::Guessed);
        }
        Verdict::Unread => {
            tracing::info!(target: "talk", "the window on {device}: nothing read the phrase, the conversation answers it");
            decided(parts, principal, turn, Decision::Taken { to: "face", act: None }, course::How::Seen);
            return Verdict::Talk;
        }
    }
    verdict
}

/// The reader decides with the device's picture; taken — the layer does and says it, or the face answers, and only
/// then the journal has it. Not taken — `dropped`.
fn read(parts: &Parts, principal: &Principal, turn: &Turn) -> Talk {
    let (events, receiver) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let (parts, principal, turn, answering) = (parts.clone(), principal.clone(), turn.clone(), cancel.clone());
    let key = format!("panel:{}", principal.id);
    tokio::spawn(async move {
        let started = Instant::now();
        let since = now_ms();
        let context = DialogContext {
            spoken: true,
            profile: Some(ModelProfile::Fast),
            channel: crate::dialog::Channel::Computer,
            language: turn.origin.language.clone(),
            max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
            timezone: crate::dialog::llm::limits::home_timezone(),
            ..DialogContext::default()
        };
        let verdict = tokio::select! {
            _ = answering.cancelled() => return,
            verdict = judge(&parts, &principal, &turn, &key, context, answering.clone()) => verdict,
        };
        let device = turn.origin.device.clone();
        match verdict {
            Verdict::Did(read) => {
                let origin = turn.origin.clone().of(&principal);
                let trip = super::journal(&parts, &turn, &origin, "plugins", "talk:window");
                trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:read"));
                let _ = events.send(TalkEvent::Start { request: trip.id(), by: "home" });
                super::spoken(&parts, &trip, turn.voice, &read.said);
                let _ = events.send(TalkEvent::Phrase { text: read.said.clone(), written: None });
                let work = parts.talk.touched_since(&device, since);
                let ms = started.elapsed().as_millis() as u64;
                let (asks, remind) = super::closing(&parts, &device, &read.said, turn.voice, false);
                let _ = events.send(TalkEvent::Done {
                    said: read.said,
                    written: None,
                    by: "home",
                    ms,
                    work,
                    asks,
                    remind,
                    dropped: false,
                });
            }
            // Said to the home, for the conversation: the face answers, the hot result in its prompt.
            Verdict::Talk => {
                let mut talk = match super::answer(&parts, &principal, turn, false) {
                    Ok(talk) => talk,
                    Err(error) => {
                        let _ = events.send(TalkEvent::Error { message: error.message, spoken: None });
                        return;
                    }
                };
                loop {
                    tokio::select! {
                        _ = answering.cancelled() => {
                            talk.cancel.cancel();
                            return;
                        }
                        next = talk.events.recv() => match next {
                            Some(event) => {
                                if events.send(event).is_err() {
                                    talk.cancel.cancel();
                                    return;
                                }
                            }
                            None => return,
                        },
                    }
                }
            }
            // `judge` gives no `Unread`: a phrase nothing read is the conversation's.
            Verdict::Noise | Verdict::Unread => {
                let _ = events.send(dropped_or_closed(true));
            }
        }
    });
    Talk { events: receiver, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::acts::tests::{going, layer, voice};

    /// Layer 2 of docs/plans/continuous-talk-b9-fixes.md: a phrase right after a work began on the device is more of
    /// that wish, never noise; a minute later, with no model to read it, it is let go.
    #[test]
    fn a_phrase_right_after_a_work_began_goes_to_it_and_later_one_is_let_go() {
        let (layer, _keeper) = layer();
        let device = voice().device;
        let work = going(&layer, "Отели на Пхукете");
        let label = format!("р{}", work.id);
        assert_eq!(
            unread(&layer, " только с бассейном ", &device),
            Sift::Rules(Heard::Add { text: "только с бассейном".into(), thing: Some(label) })
        );
        layer.works.rewrite(&work.id, |work| {
            work.started_at = now_ms() - 60_000;
            work.updated_at = now_ms() - 60_000;
        });
        assert_eq!(unread(&layer, "ну что, пойдём обедать", &device), Sift::Drop);
    }
}
