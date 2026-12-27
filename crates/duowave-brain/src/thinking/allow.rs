//! A phrase said or typed while a dangerous question waits for its answer (docs/plans/dangerous-yes.md, «A spoken yes»):
//! read here before any other step of the turn, by the word, the key or the open microphone.
//!
//! The language pack reads it first (`talk::allow::read`): a yes that names the act, a bare yes, a refusal. A refusal
//! is final. What the pack does not know, and may still be a yes, goes to «Чутьё»'s `allow`: the decision model, else
//! the fast model on its seat, each only once it passed the check of the home's language. It is told the kind of the act,
//! its sum and the phrase, and never a word of the one who asks. Late, unsure, or with nobody to ask, it is not a yes:
//! the person hears how to say one.
//!
//! Whether the yes counts from where it came is not decided here: every answer goes the one way of all answers
//! (`TalkLayer::answer`), where `core::danger::counts` judges it.

use tokio_util::sync::CancellationToken;

use crate::core::origin::Via;
use crate::sense::{By as Step, Kind};
use crate::talk::allow::{self, Act, Awaited, By};
use crate::talk::pack::{self, Pack};
use crate::talk::ready::Answer;
use crate::talk::rules::{Heard, TalkRules};

use super::fast::Ctx;
use super::out::{forward, Ended, Out};

/// How long a model may think over a yes: late is no yes.
const DEADLINE_MS: u64 = 2_000;

/// Whether the phrase is this step's: an answer the pack reads, or one a model is asked about. «Сам или агенту» is not
/// asked of it beside the turn: a yes begins no work.
pub fn takes(parts: &crate::talk::Parts, turn: &crate::talk::Turn) -> bool {
    let Some(awaited) = parts.talk.awaited(&turn.origin) else { return false };
    let pack = pack::of(parts.talk.lang(&turn.origin.device));
    allow::answer_in(pack, awaited.act, &turn.text).is_some() || thought_over(pack, &awaited, &turn.text)
}

/// Whether a model is asked what the phrase means.
fn thought_over(pack: &Pack, awaited: &Awaited, text: &str) -> bool {
    awaited.may && allow::near(pack, awaited.act, text)
}

/// What a phrase the pack does not know came to.
enum Thought {
    /// An answer to the question.
    Answer(Answer),
    /// A question, a condition, a yes to something else: a phrase like any other, and the question waits.
    Other,
    /// Nobody could tell in time.
    Unsure,
}

/// The turn of a phrase that answers the dangerous question of its device. None: nothing dangerous is asked there, or
/// the phrase is no answer to it, and it goes on as any other.
pub async fn turn(ctx: &Ctx<'_>, out: &Out, record: &super::line::Record, cancel: &CancellationToken) -> Option<Ended> {
    let (parts, turn) = (ctx.parts, ctx.turn);
    let device = turn.origin.device.as_str();
    let awaited = parts.talk.awaited(&turn.origin)?;
    let pack = pack::of(parts.talk.lang(device));
    let answer = match allow::answer_in(pack, awaited.act, &turn.text) {
        Some(answer) => Some(answer),
        None if thought_over(pack, &awaited, &turn.text) => match thought(ctx, record, &awaited).await {
            Thought::Answer(answer) => Some(answer),
            // Words with no yes in them, and typed ones, are not told how to say one: the face answers them.
            Thought::Unsure
                if turn.origin.via == Via::Voice && allow::agrees_somewhere(pack, awaited.act, &turn.text) =>
            {
                None
            }
            Thought::Unsure | Thought::Other => return None,
        },
        None => return None,
    };
    if !parts.talk.claim(turn.origin.lane(), &ctx.phrase.turn, "allow") {
        return None;
    }
    record.with(|line| line.fast = Some("allow".into()));
    let question = &awaited.question;
    let talk = match answer {
        Some(answer) => {
            tracing::info!(target: "thinking", "«{}» on {device} answers a question about {}", turn.text, awaited.act.as_str());
            let heard =
                Heard::Answer { work: question.work.clone(), question: question.kind, again: question.again, answer };
            crate::talk::by_heard(parts, ctx.principal, turn, TalkRules::new(&parts.talk), heard)
        }
        None => {
            parts.talk.one_more_try(device, &question.work);
            crate::talk::by_line(parts, ctx.principal, turn, allow::how_to_say(pack, awaited.act))
        }
    };
    Some(forward(parts, device, talk, out, cancel).await)
}

async fn thought(ctx: &Ctx<'_>, record: &super::line::Record, awaited: &Awaited) -> Thought {
    let (parts, turn) = (ctx.parts, ctx.turn);
    let sum = awaited.sum.as_deref();
    if allow::other_sum(&turn.text, sum) {
        return Thought::Other;
    }
    // Checked once for the model the seat stands on, if the question itself has not begun it (`TalkLayer::ask_aloud`).
    parts.talk.seat_check(Kind::Allow);
    let lang = turn.origin.language.as_deref();
    let mut question = crate::dialog::sense_models::allow_question(awaited.act, sum, &turn.text, lang);
    question.device = Some(turn.origin.device.clone());
    question.about = Some(ctx.phrase.turn.clone());
    question.deadline_ms = Some(DEADLINE_MS);
    let sense = parts.talk.sense();
    let answer = sense.ask_async(&question).await;
    record.with(|line| line.sense.push(super::sense::sensed(Kind::Allow, &answer)));
    if let (Some(pick), Some(journal)) = (&answer.pick, sense.journal()) {
        journal.acted(Kind::Allow, &ctx.phrase.turn, pick);
    }
    let by = match answer.by {
        Step::Words => By::Words,
        Step::Small => By::Small,
        Step::Model => By::Model,
    };
    match answer.pick.as_deref() {
        Some("allow") => Thought::Answer(Answer::Allow { by }),
        Some("bare") => Thought::Answer(Answer::Yes),
        Some("refuse") if awaited.act == Act::Raise => Thought::Answer(Answer::Stop),
        Some("refuse") => Thought::Answer(Answer::No),
        Some(_) => Thought::Other,
        None => Thought::Unsure,
    }
}
