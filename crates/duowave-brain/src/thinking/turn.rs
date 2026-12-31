//! A turn that reached the brain (docs/plans/thinking.md, §2, steps 3–6): one request of the journal, the reader when
//! the phrase is about works, then the model with the card and the rounds. The same request, the same history and the
//! same events as the talk layer gives today (`talk::begin`), so `OurThinking` changes nothing for people until a
//! setting does.

use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::config::ModelProfile;
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestHandle, RequestKind, RequestPhase, RequestStart, RequestStatus};
use crate::dialog::{DialogContext, TalkKey};
use crate::door::{Expects, Failure, Kind, Outcome, Phrase, WaitWhy};
use crate::talk::reader::{Act, Read, Verdict};
use crate::talk::{Brain, Parts, TalkEvent, Turn, Via, Why};

use super::card;
use super::out::{ask_and_end, work_of, Ended, Out};
use super::settings::{Settings, Where};

/// The prompt's channel: a station's words, or a computer's.
pub(super) fn channel(kind: Kind) -> crate::dialog::Channel {
    match kind {
        Kind::Station | Kind::Box => crate::dialog::Channel::Station,
        Kind::Computer | Kind::Phone | Kind::Other => crate::dialog::Channel::Computer,
    }
}

/// The request of the journal for the brain's answer: where it was heard, where it came from.
fn trip_of(parts: &Parts, principal: &Principal, turn: &Turn, brain: &Brain) -> Arc<RequestHandle> {
    let kind = if turn.origin.via == Via::Voice { RequestKind::Voice } else { RequestKind::Text };
    let trip = (parts.journal)(RequestStart {
        device: turn.origin.device.clone(),
        session: None,
        kind,
        text: Some(turn.text.clone()),
        parent: None,
    });
    if let Some(heard) = &turn.heard {
        trip.heard_before(heard.by, heard.what.as_deref(), heard.ms.unwrap_or(0));
    }
    trip.set_origin(turn.origin.clone().of(principal));
    trip.routed(Some("chat"), "model");
    trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
    trip
}

/// The voice's step, once the first phrase is ready, when it will be heard.
fn speaking(parts: &Parts, trip: &RequestHandle, voice: bool) {
    if voice {
        let voice = parts.voice.own_choice().map(|choice| choice.voice);
        trip.step(RequestPhase::Speak, Some(Place::Own), voice.as_deref());
    }
}

/// What the brain's part of a turn needs.
pub struct Brainwork<'a> {
    pub parts: &'a Parts,
    pub principal: &'a Principal,
    pub phrase: &'a Phrase,
    pub turn: &'a Turn,
    pub settings: &'a Settings,
    pub out: &'a Out,
    pub cancel: &'a CancellationToken,
    /// The turn's line, as the rounds go.
    pub record: &'a super::line::Record,
    /// The apps' names for people (the catalog's lines).
    pub titles: Option<super::catalog::AppTitles>,
    /// The places' usual tools, as the last night counted them.
    pub usual: super::usual::Usual,
    /// The hands of the place, when the device has any.
    pub place: Option<std::sync::Arc<super::hands::Place>>,
    /// The models' expected round times (rounds.rs).
    pub expected: super::rounds::Expected,
    /// Who it is said to (agent.rs).
    pub agent: &'a super::agent::Agent,
    /// A phrase of the open window for its reader (fast.rs, `Taken::Window`): read with the device's picture before
    /// the request — taken, or dropped with nothing kept.
    pub window: bool,
    /// The skills' dialogs by device: an app that asked by its tool waits there for the next phrase.
    pub dialogs: &'a std::sync::Arc<super::hands::Dialogs>,
    /// The home's devices: a call this device has no way for says which speaker can.
    pub devices: &'a [crate::door::Device],
}

/// The brain answers the turn: the request, the reader, the model. Its events go through `out`, to `end`.
/// A piece of the answer to the device: said with its written text, or (a screen's details) only shown.
fn tell(out: &Out, said: &mut Vec<String>, spoken: &str, piece: crate::dialog::Piece) {
    match piece.voice {
        Some(voice) => {
            out.say_written(&voice, Some(piece.written));
            said.push(voice);
        }
        None => out.show_written(spoken, piece.written),
    }
}

pub async fn answer(work: Brainwork<'_>) -> Ended {
    let Brainwork {
        parts,
        principal,
        phrase,
        turn,
        settings,
        out,
        cancel,
        record,
        titles,
        usual,
        place: hands,
        expected,
        agent,
        window,
        dialogs,
        devices,
    } = work;
    let device = turn.origin.device.clone();
    if !parts.dialog.enabled() {
        // No model: its words, then the end, as the talk layer refuses.
        let words = crate::tr!(plugins::no_model_chosen);
        out.say(&words);
        out.end_said(Outcome::Failed, Some(Failure::NoModel), String::new(), Some(words.clone()));
        return Ended { outcome: Outcome::Failed, said: String::new(), work: None, error: Some(words) };
    }
    let key = super::agent::history_key(parts.talk.key_of(turn, principal), agent, settings);
    // As the model reads it and the short memory keeps it: with the result it points at.
    let told = turn.origin.told(&turn.text);
    if turn.fresh {
        parts.dialog.forget(&key);
        parts.talk.subject_over(&key);
    }
    let brain = Brain::of(parts);
    let started = Instant::now();
    let since = crate::utils::time::now_ms();
    let place = Where::of(phrase.place.kind, phrase.budget.voice);
    // On a screen the voice says the answer's first part, the rest is only shown (dialog/voice_part.rs).
    let aloud = crate::dialog::Aloud::of(turn.screen, &turn.text);
    let context = DialogContext {
        spoken: true,
        phrase: Some(turn.origin.clone()),
        channel: channel(phrase.place.kind),
        // The answer in the phrase's language, by name.
        language: turn.origin.language.clone(),
        // A spoken answer: a few sentences (docs/plans/audio-interface.md, decision 14); a screen's, with its details.
        max_tokens: Some(if aloud == crate::dialog::Aloud::All {
            crate::dialog::SPEECH_MAX_TOKENS
        } else {
            crate::dialog::SCREEN_MAX_TOKENS
        }),
        aloud,
        device: matches!(phrase.place.kind, Kind::Station | Kind::Box).then(|| device.clone()),
        // The zone chosen for the home; else the device's, as its last request said (a station's); else the home's.
        timezone: crate::dialog::llm::limits::zone_at(parts.skills.device_context(&device).timezone),
        // The agent of the turn brings its persona, its view of memory and its note in the history.
        persona: agent.prompt.clone(),
        viewer: agent.own().then(|| agent.id.clone()).flatten(),
        note: super::agent::note_of(agent),
        // What stands in front of the person: a project's desk by the apps' names (docs/plans/widgets-apps.md, stage 2),
        // the timers set in it («напоминание про …» finds its timer: the hand check of 11.12, finding 31), the result
        // their words point at.
        desk: {
            let titles = titles.as_deref().map(|titles| titles as &dyn Fn(&str) -> Option<String>);
            parts.talk.in_front(&turn.origin, titles)
        },
        ..DialogContext::default()
    };
    // The fast model first; «Чутьё»'s `think` moves the turn to the smart one (docs/plans/agent-first.md, §3).
    let station = matches!(phrase.place.kind, Kind::Station | Kind::Box);
    let profile = ModelProfile::Fast;
    let mut context = DialogContext {
        profile: Some(profile),
        reason: station.then(|| crate::skills::quick_commands::profile_reason(&turn.text, profile)),
        ..context
    };
    let origin = turn.origin.clone().of(principal);

    // The open window (stage 4 of docs/plans/agent-first-decisions.md): its reader decides with the device's picture
    // whether the phrase is said to the home, before any request — a phrase not taken leaves nothing in the journal.
    let mut verdict = None;
    // In «Разговор» «сам или агенту» decided the window's phrase too (fix 2 of the recheck of 21.12): its hand-over is
    // the answer, and the window's reader does not read the phrase after it (one phrase, one act).
    let mut beside = None;
    if window {
        if parts.talk.talks_on(&device) {
            let gated = tokio::select! {
                _ = cancel.cancelled() => {
                    return Ended { outcome: Outcome::Other, said: out.said(), work: None, error: None };
                }
                gated = parts.talk.beside(&turn.origin) => gated,
            };
            beside = Some(gated);
        }
        if !matches!(beside, Some(crate::talk::Beside::Handed { .. })) {
            let judged = tokio::select! {
                _ = cancel.cancelled() => {
                    return Ended { outcome: Outcome::Other, said: out.said(), work: None, error: None };
                }
                judged = crate::talk::window::judge(parts, principal, turn, &key, context.clone(), cancel.clone()) => judged,
            };
            if matches!(judged, Verdict::Noise | Verdict::Unread) {
                out.end_said(Outcome::Dropped, None, String::new(), None);
                return Ended { outcome: Outcome::Dropped, said: String::new(), work: None, error: None };
            }
            verdict = Some(judged);
        }
    }
    let trip = trip_of(parts, principal, turn, &brain);
    out.begun(&trip.id(), brain.place());
    let mut again = false;
    match beside {
        Some(crate::talk::Beside::Handed { work, said }) => {
            return begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told))
        }
        Some(crate::talk::Beside::Think) => again = true,
        _ => {}
    }
    // «Это к «…»?» where nobody can tell whose voice it was (docs/plans/voices-apart.md): shown, not said, and nothing
    // listens for the answer. Asked of the person's own voice, it is said as any answer.
    if let Some(Verdict::Asked { said, aloud: false }) = &verdict {
        trip.answered(said);
        trip.finish_unclaimed(RequestStatus::Answered, None);
        out.show(said);
        return end_of_answer(parts, out, said.clone(), None, false, None);
    }
    if let Some(Verdict::Asked { said, .. }) = verdict {
        verdict = Some(Verdict::Did(Read { said, listen: true, act: Act::Add }));
    }
    if let Some(Verdict::Did(read)) = verdict.take() {
        trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:read"));
        record.with(|line| line.fast = Some("window".into()));
        speaking(parts, &trip, turn.voice);
        trip.answered(&read.said);
        trip.finish_unclaimed(RequestStatus::Answered, None);
        out.say(&read.said);
        let work = parts.talk.touched_since(&turn.origin, since);
        let (asks, remind) = crate::talk::closing(parts, &device, &read.said, turn.voice, false);
        return end_of_answer(parts, out, read.said, work, asks, remind);
    }

    // A phrase about the works is read first: the layer does and says it (reader.rs). The window's is read already; a
    // phrase «Ответить быстро» gave back is the face's own, with no works (the hand check of 11.12, finding 14). Works
    // a reading at the door was sure the phrase does nothing to are not read for again (stage Б3 of
    // docs/plans/sense-decision-models.md).
    let quick = parts.talk.quick_on(turn.origin.lane());
    // A program turned off in «Программы с ИИ» is asked to do a task: said so before anyone takes it, and the person
    // decides (talk/turned_off.rs).
    if let Some(said) = (!quick).then(|| parts.talk.asks_without(&origin, &turn.text)).flatten() {
        parts.dialog.remember(&key, &told, &said, crate::dialog::AnsweredBy::Skill, None);
        trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:off"));
        record.with(|line| line.fast = Some("off".into()));
        speaking(parts, &trip, turn.voice);
        trip.answered(&said);
        trip.finish_unclaimed(RequestStatus::Answered, None);
        out.say(&said);
        let (asks, remind) = crate::talk::closing(parts, &device, &said, turn.voice, false);
        return end_of_answer(parts, out, said, None, asks, remind);
    }
    let apart = parts.talk.read_apart(&turn.origin, &turn.text);
    let reader = settings
        .fast
        .runs("reader", phrase.place.kind)
        .then(|| parts.talk.reader())
        .flatten()
        .filter(|reader| !window && !quick && reader.wants_but(&device, &turn.text, &apart));
    // «Чутьё» on the same phrase (docs/plans/agent-first.md, §3): with the task handed to the agent, its line is the
    // answer; `think`: the face answers on the smart model, once.
    let reader = match reader {
        Some(reader) => match parts.talk.beside(&turn.origin).await {
            crate::talk::Beside::Handed { work, said } => {
                return begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told))
            }
            crate::talk::Beside::Think => {
                again = true;
                None
            }
            crate::talk::Beside::Free => Some(reader),
        },
        None => None,
    };
    if again {
        context = smart(parts, &trip, context, station, &turn.text);
    }
    if let Some(reader) = reader {
        let read = tokio::select! {
            _ = cancel.cancelled() => {
                trip.finish_unclaimed(RequestStatus::Cancelled, None);
                return Ended { outcome: Outcome::Other, said: out.said(), work: None, error: None };
            }
            read = reader.read(&key, origin.clone(), &turn.text, context.clone(), cancel.clone()) => read,
        };
        if let Some(read) = read {
            trip.step(RequestPhase::Tool, Some(Place::Own), Some("talk:read"));
            record.with(|line| line.fast = Some("reader".into()));
            speaking(parts, &trip, turn.voice);
            trip.answered(&read.said);
            trip.finish_unclaimed(RequestStatus::Answered, None);
            out.say(&read.said);
            let work = parts.talk.touched_since(&turn.origin, since);
            let (asks, remind) = crate::talk::closing(parts, &device, &read.said, turn.voice, false);
            return end_of_answer(parts, out, read.said, work, asks, remind);
        }
    }

    // What the face is shown of the works, as their records have them before its turn: the check of its words reads a
    // retelling of a result by it (receipts.rs; the hand check of 11.12, finding 10).
    let shown = parts.talk.shown(&key.of, &device);
    // The face's round, again on the smart model when «Чутьё» says `think` (docs/plans/agent-first.md, §3).
    let ended = 'turn: loop {
        // The tools' talk events (a tool at work) are said as `wait`, and what they do as `doing`.
        let (tool_events, mut tool_heard) = mpsc::unbounded_channel::<TalkEvent>();
        let waits = {
            let out = out.clone();
            tokio::spawn(async move {
                while let Some(event) = tool_heard.recv().await {
                    match event {
                        TalkEvent::Tool { name } => out.tool(name),
                        TalkEvent::Doing(doing) => out.doing(doing),
                        _ => {}
                    }
                }
            })
        };
        let mut variant = settings.card_variant(place);
        // D7: a model at home keeps every tool.
        if variant != super::settings::CardVariant::All && brain.by == Place::Own && settings.card.local_all {
            variant = super::settings::CardVariant::All;
        }
        let opened = super::more::Opened::default();
        // The provider of the fast profile's model: its delivery and its cache's rounds.
        let provider = match parts.dialog.brain().provider {
            crate::config::DialogProvider::Anthropic => Some("anthropic".to_string()),
            crate::config::DialogProvider::OpenAi => Some("openai".to_string()),
            _ => None,
        };
        let on_provider = super::settings::Where { provider: provider.as_deref(), ..place };
        let delivery = settings.delivery(on_provider);
        let lang = crate::talk::thinking::language_of(phrase);
        let made = card::maker(variant).make(card::Input {
            parts,
            principal,
            text: &turn.text,
            origin: origin.clone(),
            trip: trip.clone(),
            events: tool_events,
            brain: brain.clone(),
            hands: &phrase.hands,
            settings,
            device: &device,
            lang: &lang,
            usual: usual.top(&device, settings.card.caps.usual),
            used: usual.counts(&device),
            titles: titles.clone(),
            place: hands.clone(),
            opened: Some(opened.clone()),
            delivery,
            provider: provider.clone(),
            devices,
        });
        record.with(|line| {
            line.variants.card = super::line::name_of(&made.variant);
            if let Some(start) = &made.start {
                let card = line.card.get_or_insert_with(Default::default);
                card.groups = start.catalog.groups.len() as u32;
                card.picked = start.picked.clone();
                card.from = start.from.clone();
            }
        });
        let shadow_card = made
            .start
            .as_ref()
            .filter(|_| made.variant == super::settings::CardVariant::All)
            .map(|start| (start.names(), start.tokens()));
        // The rounds' policy: live, or in shadow beside today's (rounds.rs).
        let policy = settings.rounds_policy(place);
        let limits = super::rounds::Limits::of(settings, place, &phrase.budget);
        let decisions = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let steered = super::rounds::steer(
            policy,
            settings.shadows("rounds"),
            limits.clone(),
            expected.clone(),
            &lang,
            out,
            decisions.clone(),
        );
        let mut toolbox = made.toolbox;
        // A turn's later rounds cached too, where the setting says so for this provider.
        if let Some(toolbox) = toolbox.as_mut() {
            toolbox.cache_history = settings.card.cache_rounds.at(on_provider, &false);
        }
        // The model's own stop: «Чутьё»'s `think` and `agent` take its place.
        let answering = cancel.child_token();
        // What stopped the face's round at a tool: «Чутьё»'s answer, read when its stream ends.
        let stopped: std::sync::Arc<std::sync::Mutex<Option<crate::talk::Beside>>> = Default::default();
        if let Some(toolbox) = toolbox.as_mut() {
            toolbox.run = gated(
                toolbox.run.clone(),
                parts.talk.clone(),
                turn.origin.clone(),
                answering.clone(),
                stopped.clone(),
                again,
            );
        }
        let actual = if made.variant == super::settings::CardVariant::All {
            super::settings::Delivery::Append
        } else {
            super::more::delivered(delivery, provider.as_deref())
        };
        record.with(|line| line.variants.delivery = super::line::name_of(&actual));
        if policy == super::settings::RoundsPolicy::ByTime {
            if let Some(toolbox) = toolbox.as_mut() {
                // No spoken filler of Thinking's own: the door's `wait` takes its place.
                toolbox.filler = None;
                toolbox.rounds = Some(toolbox.rounds.unwrap_or(2).max(limits.ceiling));
                toolbox.budget_ms = Some(limits.limit_ms);
            }
        }
        // Every call of the face with what came of it, for the check of its words at the end (receipts.rs).
        let receipts = std::sync::Arc::new(super::receipts::Receipts::default());
        // The line of private words the model has read in this answer (core/private.rs, `model_may_read`): from then on
        // the turn is as private as they are, and everything it writes down has the line.
        let unkept: std::sync::Arc<std::sync::OnceLock<String>> = Default::default();
        let kept = |said: &[String]| unkept.get().cloned().unwrap_or_else(|| said.join(" "));
        let steer = {
            let watched = super::receipts::steer(&receipts, record);
            let (ran, trip, out, dialogs) = (watched.ran.clone(), trip.clone(), out.clone(), dialogs.clone());
            let (unkept, device, shown) = (unkept.clone(), device.clone(), !phrase.budget.voice);
            crate::dialog::Steer {
                before: steered.before,
                slow: steered.slow,
                slow_ms: steered.slow_ms,
                ran: Some(std::sync::Arc::new(move |called: &[crate::dialog::Called]| {
                    for private in called.iter().filter_map(|call| call.private.as_ref()) {
                        if unkept.set(private.instead.clone()).is_ok() {
                            trip.private(&private.instead);
                            out.private(private, shown);
                        } else {
                            out.given(private, shown);
                        }
                    }
                    if let Some(asks) = called.iter().rev().find_map(|call| call.asks.as_ref()) {
                        dialogs.asks(&device, asks);
                        let capability = asks.capability.as_str().to_string();
                        out.send(crate::door::What::Follow { capability, ttl_ms: asks.ttl_ms });
                    }
                    if let Some(ran) = &ran {
                        ran(called);
                    }
                })),
                ..watched
            }
        };
        // The answer as the model writes it goes to the screen and the chat; its phrases, cleaned, to the voice.
        let written = crate::dialog::AsWritten::new();
        let asked = DialogContext { written: Some(written.clone()), ..context.clone() };
        let mut phrases = parts.dialog.answer_steered(&key, &told, asked, answering.clone(), toolbox, steer);
        let mut said: Vec<String> = Vec::new();
        let mut writing = crate::dialog::Writing::new(Some(written));
        let mut gated = false;
        // «Чутьё»'s answer that came before the face's first word is acted on at once: a face that thinks for long would
        // leave the screen at «Думаю» with the task already going.
        let decided = parts.talk.beside(&turn.origin);
        tokio::pin!(decided);
        let ended = loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => {
                    trip.finish_unclaimed(RequestStatus::Cancelled, None);
                    break Ended { outcome: Outcome::Other, said: kept(&said), work: None, error: None };
                }
                verdict = &mut decided, if !gated => {
                    gated = true;
                    match verdict {
                        crate::talk::Beside::Handed { work, said } => {
                            answering.cancel();
                            break begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told));
                        }
                        // Nothing was said or done yet, as at the first word below.
                        crate::talk::Beside::Think if !again => {
                            answering.cancel();
                            again = true;
                            waits.abort();
                            context = smart(parts, &trip, context, station, &turn.text);
                            continue 'turn;
                        }
                        crate::talk::Beside::Think | crate::talk::Beside::Free => continue,
                    }
                }
                next = phrases.next() => next,
            };
            // A tool of the face waited for «Чутьё», and its answer stopped the round.
            let at_tool =
                if answering.is_cancelled() { stopped.lock().unwrap_or_else(|p| p.into_inner()).take() } else { None };
            match at_tool {
                Some(crate::talk::Beside::Think) if !again => {
                    again = true;
                    waits.abort();
                    context = smart(parts, &trip, context, station, &turn.text);
                    continue 'turn;
                }
                Some(crate::talk::Beside::Handed { work, said }) => {
                    break begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told))
                }
                _ => {}
            }
            // A tool gave the phrase to the device's own assistant (`hands::Place`): the answer is the assistant's, and
            // whatever the model would still write is nobody's.
            if out.handed_off() {
                answering.cancel();
                trip.finish_unclaimed(RequestStatus::Silent, None);
                out.end_said(Outcome::HandedOff, None, String::new(), None);
                break Ended { outcome: Outcome::HandedOff, said: String::new(), work: None, error: None };
            }
            match next {
                Some(Ok(text)) => {
                    // One answer to a phrase: the face's first word waits for «Чутьё» (docs/plans/agent-first.md,
                    // §3).
                    if !gated {
                        gated = true;
                        match first_word_gate(parts, out, &turn.origin, turn.voice).await {
                            crate::talk::Beside::Handed { work, said } => {
                                answering.cancel();
                                break begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told));
                            }
                            // Nothing was said or done yet: the round is dropped, and the face starts again on the smart
                            // model (once).
                            crate::talk::Beside::Think if !again => {
                                answering.cancel();
                                again = true;
                                waits.abort();
                                context = smart(parts, &trip, context, station, &turn.text);
                                continue 'turn;
                            }
                            crate::talk::Beside::Think | crate::talk::Beside::Free => {}
                        }
                    }
                    // The journal and the chat keep the answer as written: its paragraphs, lists and code; and what
                    // the voice said of it, apart.
                    let piece = writing.piece(&text);
                    if said.is_empty() && piece.voice.is_some() {
                        speaking(parts, &trip, turn.voice);
                    }
                    trip.answered(writing.text());
                    trip.voiced(&writing.voice());
                    tell(out, &mut said, &text, piece);
                }
                Some(Err(error)) => {
                    if cancel.is_cancelled() {
                        trip.finish_unclaimed(RequestStatus::Cancelled, None);
                        break Ended { outcome: Outcome::Other, said: kept(&said), work: None, error: None };
                    }
                    let message: String = parts.secrets.redact(&format!("{error:#}")).chars().take(300).collect();
                    let spoken = crate::talk::pack::spoken_of(&error);
                    let pack = crate::talk::pack::of(parts.talk.lang(&device));
                    crate::talk::broke_off(&trip, pack, writing.text(), spoken.as_deref(), &message);
                    tracing::info!(target: "thinking", "an answer on {device} broke off: {message}");
                    out.say(&crate::talk::pack::failed_words(pack, spoken.as_deref()));
                    out.end_said(Outcome::Failed, Some(Failure::Error), String::new(), Some(message.clone()));
                    break Ended { outcome: Outcome::Failed, said: String::new(), work: None, error: Some(message) };
                }
                None => {
                    // No «done» without a receipt (stage 6 of docs/plans/agent-first-decisions.md): the face's own
                    // words are checked while they are said, before the request ends — the chat's lines are written
                    // then. A claim no call backs is taken back right after the answer, once. A turn that handed its
                    // words to a work (started one, or added to one) is not checked. Nor is a private one: the check
                    // writes down what it reads.
                    let checked = unkept.get().is_none() && parts.talk.touched_since(&turn.origin, since).is_none();
                    let mut showed = false;
                    if !said.is_empty() && checked {
                        // The answer as the chat has it: the voice's own lines («Подробности в чате.») are DuoWave's, no
                        // claim of the face, and what they speak of is here (fix 36 of
                        // docs/plans/continuous-talk-b9-fixes.md).
                        let answer = writing.text().to_string();
                        let request = trip.id();
                        let check = super::receipts::after(
                            &receipts,
                            super::receipts::Answered {
                                parts,
                                key: &key,
                                context: &context,
                                phrase: &turn.text,
                                answer: &answer,
                                request: &request,
                                shown: &shown,
                                lang: &lang,
                                origin: &origin,
                                live: !settings.shadows(super::receipts::PART),
                                record,
                                cancel,
                            },
                        );
                        // Cut while the answer is said: it stands as it was, with nothing after it.
                        let after = tokio::select! {
                            _ = cancel.cancelled() => super::receipts::After::default(),
                            after = check => after,
                        };
                        showed = after.showed;
                        let taken_back = after.take_back;
                        if let Some(words) = taken_back.filter(|_| !cancel.is_cancelled()) {
                            let piece = writing.piece(&words);
                            tell(out, &mut said, &words, piece);
                            trip.answered(writing.text());
                            trip.voiced(&writing.voice());
                            if let Some(chat) = parts.talk.chat() {
                                chat.note_correction(&trip.id(), &words);
                            }
                        }
                    }
                    // A turn never ends in silence (the hand check of 11.12, finding 13): the face that said nothing
                    // and did nothing the person meets (a device's act, a work) is asked once more, with no tools and
                    // the turn's receipts, to say what happened; else the pack's failure words are said, as when an
                    // answer broke off.
                    let answered_otherwise = out.acted() || parts.talk.touched_since(&turn.origin, since).is_some();
                    if said.is_empty() && !answered_otherwise && !cancel.is_cancelled() {
                        // Its sentence is the turn's first word: it waits for «Чутьё» as any first word does.
                        if !gated {
                            match first_word_gate(parts, out, &turn.origin, turn.voice).await {
                                crate::talk::Beside::Handed { work, said } => {
                                    break begun_end(parts, &trip, out, turn.voice, said, work, (&key, &told));
                                }
                                crate::talk::Beside::Think if !again => {
                                    again = true;
                                    waits.abort();
                                    context = smart(parts, &trip, context, station, &turn.text);
                                    continue 'turn;
                                }
                                crate::talk::Beside::Think | crate::talk::Beside::Free => {}
                            }
                        }
                        let unsaid = super::receipts::Unsaid {
                            parts,
                            key: &key,
                            context: &context,
                            phrase: &turn.text,
                            lang: &lang,
                            origin: &origin,
                            cancel,
                        };
                        let words = tokio::select! {
                            _ = cancel.cancelled() => Err(None),
                            words = super::receipts::unsaid(&receipts, unsaid) => words,
                        };
                        match words {
                            Ok(words) => {
                                speaking(parts, &trip, turn.voice);
                                let piece = writing.piece(&words);
                                tell(out, &mut said, &words, piece);
                                trip.answered(writing.text());
                                trip.voiced(&writing.voice());
                            }
                            Err(_) if cancel.is_cancelled() => {
                                trip.finish_unclaimed(RequestStatus::Cancelled, None);
                                break Ended { outcome: Outcome::Other, said: String::new(), work: None, error: None };
                            }
                            Err(spoken) => {
                                let message = "the answer had no words".to_string();
                                let pack = crate::talk::pack::of(parts.talk.lang(&device));
                                crate::talk::broke_off(&trip, pack, "", spoken.as_deref(), &message);
                                out.say(&crate::talk::pack::failed_words(pack, spoken.as_deref()));
                                out.end_said(
                                    Outcome::Failed,
                                    Some(Failure::Error),
                                    String::new(),
                                    Some(message.clone()),
                                );
                                break Ended {
                                    outcome: Outcome::Failed,
                                    said: String::new(),
                                    work: None,
                                    error: Some(message),
                                };
                            }
                        }
                    }
                    let status = if said.is_empty() { RequestStatus::Silent } else { RequestStatus::Answered };
                    trip.finish_unclaimed(status, None);
                    let work = parts.talk.touched_since(&turn.origin, since);
                    // The words are whole. A list, a table or numbers with nothing shown beside them: its card is made
                    // now and comes under them (docs/plans/chat-flow.md, section 2). A speaker's answer has no screen,
                    // and a private one is written nowhere.
                    let words_only = !said.is_empty() && !station && !showed && checked && work.is_none();
                    if words_only && !cancel.is_cancelled() {
                        card_later(parts, principal, turn, &receipts.calls(), writing.text(), trip.id());
                    }
                    // A work's line («Делаю: … Что-то ещё добавить?») is the layer's question, not the brain's. Nor is a
                    // private answer's, whose words the device's picture would keep, and an app's own question.
                    let brain = work.is_none() && unkept.get().is_none() && dialogs.asked(&device).is_none();
                    let (asks, remind) = crate::talk::closing(parts, &device, &said.join(" "), turn.voice, brain);
                    break end_of_answer(parts, out, kept(&said), work, asks, remind);
                }
            }
        };
        waits.abort();
        // The groups the model opened, on the rounds that opened them.
        let mut opens = opened.all().into_iter();
        record.with(|line| {
            for round in line.rounds.iter_mut().filter(|round| round.calls.iter().any(|call| call == super::card::OPEN))
            {
                round.opened = opens.next().unwrap_or_default();
            }
        });
        // The rounds' policy's decisions: live, or what it would have done.
        let decided = decisions.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if policy == super::settings::RoundsPolicy::ByTime || settings.shadows("rounds") {
            let live = policy == super::settings::RoundsPolicy::ByTime;
            record.with(|line| {
                line.shadow.push(super::line::Shadow {
                    part: "rounds".into(),
                    variant: "by_time".into(),
                    hit: if live { "live" } else { "shadow" }.into(),
                    decisions: decided,
                    ..super::line::Shadow::default()
                })
            });
        }
        // The card in shadow: would it have been enough for what was called?
        if let Some((tools, tokens)) = shadow_card {
            record.with(|line| {
                let shadow = super::shadow::card("card", tokens, tools, line);
                line.shadow.push(shadow);
            });
        }
        break 'turn ended;
    };
    tracing::debug!(target: "thinking", "the brain answered on {device} in {} ms", started.elapsed().as_millis());
    ended
}

/// The card of a quick answer nobody showed one for, made after the turn. Not when a call of the turn showed something:
/// a card, a thing, a window.
fn card_later(
    parts: &Parts,
    principal: &Principal,
    turn: &Turn,
    calls: &[crate::dialog::Called],
    answer: &str,
    request: String,
) {
    use crate::talk::{card_check, given};
    let Some(cards) = parts.talk.cards().filter(|_| card_check::form(answer).is_some()) else { return };
    let shown = |call: &crate::dialog::Called| {
        call.windowed || (call.failed.is_none() && [given::SHOW, given::CARD_TOOL].contains(&call.name.as_str()))
    };
    if calls.iter().any(shown) {
        return;
    }
    let quick = card_check::Quick {
        phrase: turn.text.clone(),
        answer: answer.to_string(),
        heard: calls.iter().map(|call| call.result.as_str()).collect::<Vec<_>>().join("\n"),
        request,
        owner: crate::talk::chat::owner_of(principal),
        device: turn.origin.device.clone(),
        course: crate::course::current(),
    };
    let talk = parts.talk.clone();
    tokio::spawn(async move { cards.after_quick(&talk, quick).await });
}

/// Thinking's first word waits at the gate. A spoken phrase whose wait passes 1 s gets the
/// door's `wait` (a short sound or light on a speaker: the phrase was taken, docs/plans/agent-first.md, decision 13).
async fn first_word_gate(parts: &Parts, out: &Out, origin: &crate::talk::Origin, voice: bool) -> crate::talk::Beside {
    let gate = parts.talk.beside(origin);
    if !voice {
        return gate.await;
    }
    tokio::pin!(gate);
    match tokio::time::timeout(std::time::Duration::from_millis(1_000), &mut gate).await {
        Ok(verdict) => verdict,
        Err(_) => {
            out.wait(WaitWhy::Model, None, None);
            gate.await
        }
    }
}

/// The context on the smart model, for `think`: the router's deal says why. The request's step names the model that
/// answers from now on: the line under the answer and its steps say it, not the fast one that was stopped (the hand
/// check of 11.12, finding 3).
fn smart(parts: &Parts, trip: &RequestHandle, context: DialogContext, station: bool, text: &str) -> DialogContext {
    let brain = crate::talk::Brain::smart_of(parts);
    trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
    DialogContext {
        profile: Some(ModelProfile::Smart),
        reason: station.then(|| crate::skills::quick_commands::profile_reason(text, ModelProfile::Smart)),
        ..context
    }
}

/// The face's tools behind the one gate (docs/plans/agent-first.md, §3): each call waits for «Чутьё»'s answer on the
/// phrase. Free (or `think` once on the smart model): it runs. Anything else: it does not run, the round stops, and the turn reads why from `stopped`.
fn gated(
    run: crate::dialog::ToolRun,
    talk: std::sync::Arc<crate::talk::TalkLayer>,
    origin: crate::talk::Origin,
    answering: CancellationToken,
    stopped: std::sync::Arc<std::sync::Mutex<Option<crate::talk::Beside>>>,
    again: bool,
) -> crate::dialog::ToolRun {
    std::sync::Arc::new(move |call, cancel| {
        let (run, talk, origin, answering, stopped) =
            (run.clone(), talk.clone(), origin.clone(), answering.clone(), stopped.clone());
        Box::pin(async move {
            match talk.beside(&origin).await {
                crate::talk::Beside::Free => run(call, cancel).await,
                // Already on the smart model: `think` holds nothing more.
                crate::talk::Beside::Think if again => run(call, cancel).await,
                verdict => {
                    *stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(verdict);
                    answering.cancel();
                    Err(anyhow::anyhow!("{}", crate::talk::AGAIN))
                }
            }
        })
    })
}

/// The end of a turn whose task the hand-over gave to the home's agent: its line, and the work's card.
fn begun_end(
    parts: &Parts,
    trip: &RequestHandle,
    out: &Out,
    voice: bool,
    given: String,
    work: String,
    (key, asked): (&TalkKey, &str),
) -> Ended {
    // The exchange goes into the history as any answer's: «Нет, в Пхукете» right after «Найди отели в Сочи» →
    // «Передаю агенту» is about that work, not about what was talked of before (the owner's check 65 of 19.12: it
    // was read as about the weather asked earlier).
    let done = format!("the task went to the agent as work {work}");
    parts.dialog.remember(key, asked, &given, crate::dialog::AnsweredBy::Skill, Some(&done));
    speaking(parts, trip, voice);
    trip.answered(&given);
    trip.finish_unclaimed(RequestStatus::Answered, None);
    out.say(&given);
    end_of_answer(parts, out, given, Some(work), false, None)
}

/// The end of an answer: the work it touched, the reminder of a question nobody answered, the question it asks.
fn end_of_answer(
    parts: &Parts,
    out: &Out,
    said: String,
    work: Option<String>,
    asks: bool,
    remind: Option<String>,
) -> Ended {
    if let Some(id) = &work {
        out.send(work_of(parts, id));
    }
    let why = if remind.is_some() {
        Some(Why::Ready)
    } else if asks {
        Some(Why::Question)
    } else {
        None
    };
    if let Some(remind) = &remind {
        out.say(remind);
    }
    let outcome = ask_and_end(out, why, Expects::Free, said.clone());
    Ended { outcome, said, work, error: None }
}
