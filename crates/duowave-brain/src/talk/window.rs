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
use super::origin::{Origin, Voice};
use super::reader::Verdict;
use super::rules::{Heard, TalkRules};
use super::works::Outcome;
use super::{Activator, Parts, Talk, TalkEvent, Turn};
use crate::config::ModelProfile;
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestPhase};
use crate::course;
use crate::dialog::{DialogContext, TalkKey};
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
pub fn sift(parts: &Parts, text: &str, origin: &Origin) -> Sift {
    let layer = &parts.talk;
    let device = origin.device.as_str();
    let rules = TalkRules::new(layer);
    let normalized = crate::skills::text::normalize(text);
    let reads = layer.reader().is_some_and(|reader| reader.ready());
    // Another's voice (docs/plans/voices-apart.md) answers no question here and closes nothing by its words alone: the
    // reader reads whether it is said to the home at all, and with none it is let go.
    if origin.voice == Some(Voice::Other) {
        return if reads { Sift::Read } else { Sift::Drop };
    }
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
    let moment = layer.moment(origin, false, false);
    if moment.works.len() > 1 {
        let (_, answer) = layer.sense().act(text, Some(layer.lang(device)), &moment, false);
        if matches!(crate::sense::act::read(&answer, &moment), crate::sense::Choice::Which(..)) {
            return Sift::Brain;
        }
    }
    if layer.sense().window(text, None) == crate::sense::Window::Close {
        return Sift::Close;
    }
    if layer.asked.open_any(device).is_some_and(|question| question.kind == Kind::Talk) {
        return Sift::Brain;
    }
    // The rules' own words about the work in focus or the question open: «и ещё…», «как там», «подробнее».
    let focus = layer.asked.open(device).is_some() || !matches!(layer.meant(origin, None), crate::sense::Pick::None);
    if let Some(heard) = rules.hear(&normalized, origin).filter(|heard| focus && of_the_work(heard)) {
        return Sift::Rules(heard);
    }
    if reads {
        Sift::Read
    } else {
        unread(layer, text, origin)
    }
}

/// A phrase of the window no model can read: a work talked about here just now takes it «вдогонку», never let go (the
/// focus, talk/focus.rs; the owner's check 65 of 20.12: a correction 1.4 s after «Передаю агенту» was dropped); else
/// it is let go.
fn unread(layer: &super::layer::TalkLayer, text: &str, origin: &Origin) -> Sift {
    match layer.near_work(origin) {
        Some(work) => {
            let label = format!("{}{}", super::pack::of(layer.lang(&origin.device)).work.label, work.id);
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
    match sift(parts, &turn.text, &turn.origin) {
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

/// Where a phrase went that is asked about: nobody knows yet whether it was said to the home.
const ASKED: &str = "asked";

/// What the window decided about a phrase, for the course.
enum Decision {
    /// Taken: by the rules, a word that closes, the brain's question, the reader's act (`act`), or the face.
    Taken { to: &'static str, act: Option<super::reader::Act> },
    /// Not taken, and why: `noise` (the reader: not said to the home), `unread`, `no_reader`.
    Dropped { why: &'static str },
}

/// `window.taken` or `window.dropped` in the course (rule 4): the phrase, the device, the work whose result was said
/// last there (`TalkLayer::hot_on`; its course, when it has one — the window is that talk's), and what was decided.
fn decided(parts: &Parts, principal: &Principal, turn: &Turn, decision: Decision, how: course::How) {
    match &decision {
        // Asked about: nobody knows yet whether they were said to the home, so the talk's language stays what it was.
        Decision::Taken { to: ASKED, .. } => parts.talk.works().let_go(&turn.origin.device),
        Decision::Taken { .. } => parts.talk.works().taken(&turn.origin.device),
        Decision::Dropped { .. } => parts.talk.works().let_go(&turn.origin.device),
    }
    let Some(db) = parts.talk.works().db() else { return };
    let device = &turn.origin.device;
    let hot = parts.talk.hot_on(device);
    let course = hot
        .as_ref()
        .and_then(|work| work.course.clone())
        .or_else(|| db.course().now_of(device))
        .unwrap_or_else(|| course::NONE.into());
    let voice = turn.origin.voice.map(Voice::as_str);
    let (kind, data) = match decision {
        Decision::Taken { to, act } => (
            course::kinds::WINDOW_TAKEN,
            serde_json::json!({ "device": device, "to": to, "act": act.map(|act| format!("{act:?}").to_lowercase()), "why": turn.origin.why, "voice": voice }),
        ),
        Decision::Dropped { why } => (
            course::kinds::WINDOW_DROPPED,
            serde_json::json!({ "device": device, "why": why, "after": turn.origin.why, "voice": voice }),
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
    key: &TalkKey,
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
        Verdict::Asked { .. } => {
            decided(parts, principal, turn, Decision::Taken { to: ASKED, act: None }, course::How::Guessed);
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
    let key = parts.talk.key_of(&turn, &principal);
    tokio::spawn(async move {
        let started = Instant::now();
        let since = now_ms();
        let context = DialogContext {
            spoken: true,
            phrase: Some(turn.origin.clone()),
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
        // A question only shown has no voice on this route: it stands in the chat as any line.
        let verdict = match verdict {
            Verdict::Asked { said, .. } => {
                Verdict::Did(super::reader::Read { said, listen: true, act: super::reader::Act::Add })
            }
            verdict => verdict,
        };
        match verdict {
            Verdict::Did(read) => {
                let origin = turn.origin.clone().of(&principal);
                let trip = super::journal(&parts, &turn, &origin, "plugins", "talk:window");
                trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:read"));
                let _ = events.send(TalkEvent::Start { request: trip.id(), by: "home" });
                super::spoken(&parts, &trip, turn.voice, &read.said);
                let _ = events.send(TalkEvent::Phrase { text: read.said.clone(), written: None });
                let work = parts.talk.touched_since(&turn.origin, since);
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
            Verdict::Noise | Verdict::Unread | Verdict::Asked { .. } => {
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
        let work = going(&layer, "Отели на Пхукете");
        let label = format!("р{}", work.id);
        assert_eq!(
            unread(&layer, " только с бассейном ", &voice()),
            Sift::Rules(Heard::Add { text: "только с бассейном".into(), thing: Some(label) })
        );
        layer.works.rewrite(&work.id, |work| {
            work.started_at = now_ms() - 60_000;
            work.updated_at = now_ms() - 60_000;
        });
        assert_eq!(unread(&layer, "ну что, пойдём обедать", &voice()), Sift::Drop);
    }

    /// The window's reader over a phrase in a voice, the model reading it as `act`.
    async fn read_as(layer: &std::sync::Arc<super::super::TalkLayer>, act: &str, voice: Option<Voice>) -> Verdict {
        use crate::dialog::dialog_service::tests::{scripted, words};
        let answer = serde_json::json!({ "act": act }).to_string();
        let (_model, dialog) = scripted(Box::new(move |_, _| words(&answer)));
        let reader = super::super::reader::Reader::new(layer, &dialog);
        let origin = Origin { voice, ..Origin::computer(Activator::Answer) };
        let key = TalkKey::from("computer".to_string());
        let (context, cancel) = (DialogContext::default(), CancellationToken::new());
        reader.read_in(&key, origin, "а он ей и говорит", context, cancel, true).await
    }

    /// The owner's log of 25.12: the room's talk went into a task, because words the model read as noise were taken
    /// for more of the wish while a work was near. By the voice (docs/plans/voices-apart.md): another's are let go, the
    /// person's own are asked about aloud, and where nobody can tell the question is only shown. With voices not told
    /// apart it is as it was.
    #[tokio::test]
    async fn noise_near_a_work_goes_by_whose_voice_it_is() {
        for (voice, added, expected) in [
            (Some(Voice::Other), 0, Verdict::Noise),
            (Some(Voice::Same), 0, Verdict::Asked { said: "Это к «Отели на Пхукете»?".into(), aloud: true }),
            (Some(Voice::Unsure), 0, Verdict::Asked { said: "Это к «Отели на Пхукете»?".into(), aloud: false }),
        ] {
            let (layer, keeper) = layer();
            going(&layer, "Отели на Пхукете");
            assert_eq!(read_as(&layer, "noise", voice).await, expected, "{voice:?}");
            assert_eq!(keeper.added.lock().unwrap().len(), added, "{voice:?}");
        }
        let (layer, keeper) = layer();
        going(&layer, "Отели на Пхукете");
        assert!(matches!(read_as(&layer, "noise", None).await, Verdict::Did(_)));
        assert_eq!(*keeper.added.lock().unwrap(), ["а он ей и говорит"]);
    }

    /// Words the model does read as said for the work: another's wait for the person's yes, the person's go in.
    #[tokio::test]
    async fn another_s_words_for_a_work_wait_for_a_yes() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Отели на Пхукете");
        let Verdict::Did(read) = read_as(&layer, "add", Some(Voice::Other)).await else { panic!("the layer's") };
        assert_eq!(read.said, "Это к «Отели на Пхукете»?");
        assert!(read.listen && keeper.added.lock().unwrap().is_empty(), "asked, not added");
        assert_eq!(layer.asked.open("computer").unwrap().kind, Kind::Meant);
        // The yes itself may come in that voice too: it is not asked about again.
        let rules = TalkRules::new(&layer);
        let yes = Origin { voice: Some(Voice::Other), ..Origin::computer(Activator::Answer) };
        let heard = rules.answer_on("да", "computer").unwrap();
        rules.act(heard, yes).await.unwrap();
        assert_eq!(*keeper.added.lock().unwrap(), ["а он ей и говорит"]);
        assert_eq!(layer.asked.open("computer").map(|question| question.kind), None);

        // A no lets them go.
        read_as(&layer, "add", Some(Voice::Other)).await;
        let heard = rules.answer_on("нет", "computer").unwrap();
        assert_eq!(rules.act(heard, voice()).await.unwrap(), "Хорошо, не добавляю.");
        assert_eq!(keeper.added.lock().unwrap().len(), 1);

        // The person's own words, and those nobody can tell, go in as they did.
        for (n, voice) in [(2, Some(Voice::Same)), (3, Some(Voice::Unsure)), (4, None)] {
            assert!(matches!(read_as(&layer, "add", voice).await, Verdict::Did(_)));
            assert_eq!(keeper.added.lock().unwrap().len(), n, "{voice:?}");
        }
        assert!(layer.works.get(&work.id).unwrap().going());
    }

    /// A question waiting on the device is not put aside for «Это к …?».
    #[tokio::test]
    async fn a_question_waiting_here_is_not_put_aside_for_noise() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Отели на Пхукете");
        layer.asked.ask_with("computer", &work.id, Kind::Extra, super::super::asked::Pending::default());
        assert_eq!(read_as(&layer, "noise", Some(Voice::Unsure)).await, Verdict::Noise);
        assert_eq!(layer.asked.open("computer").unwrap().kind, Kind::Extra);
        assert!(keeper.added.lock().unwrap().is_empty());
    }

    /// Nor is a work's question that is being said here now: it is the device's only once it was said (31.12: «Это к …?»
    /// stood in the chat while the voice asked about the folder, and the «да» answered the voice).
    #[tokio::test]
    async fn a_question_about_to_be_said_here_is_not_asked_beside() {
        let (layer, keeper) = layer();
        let work = going(&layer, "Отели на Пхукете");
        let folder = crate::talk::works::Question::new("Работать в папке «Сайт»?".into(), 0, Kind::Question);
        layer.works.update(&work.id, |work| work.question = Some(folder));
        assert_eq!(read_as(&layer, "noise", Some(Voice::Unsure)).await, Verdict::Noise);
        assert!(layer.asked.open("computer").is_none() && keeper.added.lock().unwrap().is_empty());
    }

    /// A noise heard as a word of another language: what is asked about it is in the talk's own, and the talk stays in it
    /// (31.12: «Sir.» made the home ask in English, the agent's question about the folder too).
    #[tokio::test]
    async fn a_noise_in_another_language_does_not_turn_the_questions() {
        let (layer, _) = layer();
        let work = going(&layer, "Отели на Пхукете");
        layer.heard_in("computer", "ru");
        layer.turn_in(&Origin::computer(Activator::Answer), "en");
        assert_eq!(layer.lang("computer"), "en", "its own rules are read in its language");
        assert_eq!(layer.ask_meant(&voice(), &work, "Sir."), "Это к «Отели на Пхукете»?");
        // An agent's call for a work begun in Russian, meanwhile.
        let call = Origin { language: Some("ru".into()), ..Origin::computer(Activator::Button) };
        assert_eq!(layer.lang_of_origin(&call), "ru");
    }
}
