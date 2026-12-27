//! How far the home listens (layer 2 of docs/plans/continuous-talk-b9-fixes.md): every window of the talk in one table,
//! so its lengths are tuned in one place. The places that used to keep a clock of their own read it from here.
//!
//! Three windows decide which work a phrase means (`focus.rs`):
//! - `near`: a work talked about on the device this long ago is meant by a phrase that names none — acted on and named
//!   («Остановлено: виджет…»). By voice 30 s, typed 2 min (the owner's rule of 20.12); a phone's and a speaker's voice
//!   are voice.
//! - `REMEMBERED`: a work stays in a device's context this long after it was last talked about there. Older, a phrase
//!   that names it nothing reaches it; «какую?» never lists it.
//! - `LATE`: a spoken line not said this long after it was meant is not said.
//!
//! The rest are the lengths the talk had before, with their values (Appendix A of the plan).

use std::time::Duration;

use super::origin::{Origin, Via};

/// The channel a phrase came by: its windows are its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Said: this computer's microphone, a phone's ear, a speaker.
    Voice,
    /// Typed: the chat, the panel.
    Typed,
}

impl Channel {
    /// The channel of a phrase's origin: typed words are typed, everything else is voice.
    pub fn of(origin: &Origin) -> Channel {
        if origin.via == Via::Text {
            Channel::Typed
        } else {
            Channel::Voice
        }
    }
}

/// A work talked about on the device this long ago (ms) is meant by a phrase that names none.
pub fn near(channel: Channel) -> u64 {
    match channel {
        Channel::Voice => 30_000,
        Channel::Typed => 2 * 60_000,
    }
}

/// A work stays in a device's context this long after it was last talked about there (ms); a device's conversation is
/// remembered as long after its work last changed; a hold not taken back ends after it (`pause.rs`).
pub const REMEMBERED: u64 = 30 * 60_000;

/// A line not said in time is said late at most this long after it was meant (ms).
pub const LATE: u64 = 5 * 60_000;

/// The person who asked by voice waits to hear what came of it this long after their words (ms): said where they asked
/// at night and under «Не беспокоить» too (docs/plans/voiced-results.md).
pub const WAITED: u64 = 10 * 60_000;

/// A step's news (`news.rs`) the ear did not say in this long is said no more: the work went on meanwhile.
pub const NEWS_FRESH: u64 = 30_000;

/// At most one piece of news on a device in this long (`news.rs`).
pub const NEWS_GAP: Duration = Duration::from_secs(8);

/// A wish like a thing of this long ago is a question: edit it, or make a new one? (ms)
pub const SIMILAR: u64 = REMEMBERED;

/// A hand-over keeps its phrase for «Ответить быстро» this long: the buttons stand under a fresh hand-over only (ms).
pub const HANDOVER_KEPT: u64 = REMEMBERED;

/// A correction moves the device's last phrase's words when it comes this soon after them (ms).
pub const MOVED: u64 = 2 * 60_000;

/// The result said last on a device is given to the models whole this long after it was said (ms).
pub const HOT: u64 = 10 * 60_000;

/// A result said this long ago is still «lately» in the models' picture (ms).
pub const SAID: u64 = 2 * 60 * 60_000;

/// The thing a talk is about comes before a model that sees with the next phrases this long after it was spoken of
/// (`subject.rs`), ms.
pub const SIGHT: u64 = REMEMBERED;

/// After it the thing is only named, this long (ms); then the talk is about nothing.
pub const SUBJECT: u64 = 2 * 60 * 60_000;

/// A phrase of the device this old is still named in the picture with what it began (ms).
pub const RECENT_PHRASE: u64 = 10 * 60_000;

/// A work talked about this long ago keeps the device's phrases read first (ms).
pub const READ_WINDOW: u64 = 10 * 60_000;

/// A device's phrase is the one a work begun now was asked with this long after it was heard (ms).
pub const BEGUN_PHRASE: u64 = 2 * 60_000;

/// A work that got words and is stopped within this long: the words were likely not for it (ms, `stopped_soon`).
pub const STOPPED_SOON: u64 = 20_000;

/// A phrase without the wake word belongs to the question this long after it was asked: the station listens some
/// five seconds after the line, and the line takes a few to say.
pub const ANSWER_FOR: Duration = Duration::from_secs(20);

/// On the computer the panel itself closes its window six seconds after it finished saying the question, and it may
/// say a long answer first: the gateway only lets go of a question forgotten.
pub const COMPUTER_ANSWER_FOR: Duration = Duration::from_secs(60);

/// The face's offer waits this long for its yes on a speaker.
pub const OFFER_FOR: Duration = Duration::from_secs(2 * 60);

/// The same on the computer: the person reads the answer and thinks it over.
pub const COMPUTER_OFFER_FOR: Duration = Duration::from_secs(10 * 60);

/// An offer past its time is kept this long after it was made, for the picture's «no longer open».
pub const OFFER_KEPT: Duration = Duration::from_secs(60 * 60);

/// How long a window's phrase marks the person's next answer: the panel says it right after.
pub const OUTSIDE_PHRASE_WAIT: Duration = Duration::from_secs(60);

/// How long a window's context waits for the person's next answer.
pub const OUTSIDE_NOTE_WAIT: Duration = Duration::from_secs(REMEMBERED / 1000);

/// How long a word's agent keeps the device's talk after it spoke (ms).
pub const AGENT_TALK: u64 = 60_000;

/// How long the panel's open project stays in focus for the computer's own ear without the panel saying it again (ms).
pub const PROJECT_FOCUS: u64 = 10 * 60_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_words_are_near_longer_than_said_ones() {
        assert_eq!(near(Channel::Voice), 30_000);
        assert_eq!(near(Channel::Typed), 120_000);
        let typed = Origin::computer(super::super::Activator::Text);
        assert_eq!(Channel::of(&typed), Channel::Typed);
        let said = Origin::computer(super::super::Activator::Button);
        assert_eq!(Channel::of(&said), Channel::Voice);
    }
}
