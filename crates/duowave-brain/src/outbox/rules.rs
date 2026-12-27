//! Rules A (docs/plans/always-on.md, section 5): what an item that wants to reach a person does now — goes, by which
//! channel, waits, or is dropped. The first rule that applies decides. A pure function over the item and the facts
//! around it, so that the rules are a table of cases in the tests.
//!
//! 1. The same item twice: dropped.
//! 2. Asked for a time («напомни в 7»): goes at that time, aloud too, since the person set it. «Не беспокоить» still
//!    keeps it off the speaker: the chat and the phone.
//! 3. A question always goes. In quiet hours and under «Не беспокоить» only to the phone or the chat, unless the person
//!    waits for it (rule 5). A question that outlived its end is dropped.
//! 4. The agent's freedom: «Только когда прошу» lets only `asked` and questions pass; «Когда важно» results and news
//!    too, 5 a day; «Чаще» offers too, 10 a day. Over the day's count an item waits for the morning.
//! 5. Quiet hours: nothing aloud but what the person waits for — they asked by voice at most 10 minutes ago, or a talk
//!    stands on the device now (`Seen::waits_until`, docs/plans/voiced-results.md): it is said where it was asked, as
//!    by day. What was asked longer ago or typed goes to the chat silently, the rest waits for the end of the quiet
//!    hours and comes as one morning summary per agent.
//! 6. «Не беспокоить»: as quiet hours, until it ends.
//! 7. Fuses per source: over its fuse an item is dropped, a watch's news goes to the chat with no sound. A source
//!    the person skipped three times in a row goes to the chat only.
//! 8. The channel by urgency: `now` aloud near the person, `next_talk` at the next talk, `whenever` the chat and a
//!    line in «Сейчас».

use serde::{Deserialize, Serialize};

use crate::door::Urgency;

/// Why an item wants to reach a person. It comes from the path, never from the text: an agent cannot raise its own
/// item's class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The chain began with a person's request: their reminder, their work's result, the answer to their message.
    Asked,
    /// `ask_yes_no`, `ask_choice`, «Распределитель»'s question.
    Question,
    Result,
    News,
    Offer,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Asked => "asked",
            Why::Question => "question",
            Why::Result => "result",
            Why::News => "news",
            Why::Offer => "offer",
        }
    }

    pub fn parse(text: &str) -> Why {
        match text {
            "asked" => Why::Asked,
            "question" => Why::Question,
            "result" => Why::Result,
            "offer" => Why::Offer,
            _ => Why::News,
        }
    }

    /// The kinds the judge looks at (D8): never what was asked, never a question.
    pub fn judged(self) -> bool {
        matches!(self, Why::Result | Why::News | Why::Offer)
    }
}

/// The agent's freedom (`agent_freedom`, per agent).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freedom {
    /// «Только когда прошу»: only what was asked, and questions.
    Asked,
    /// «Когда важно»: results and news too, at most 5 a day.
    #[default]
    Important,
    /// «Чаще»: offers too, at most 10 a day.
    More,
}

impl Freedom {
    /// Results, news and offers a day at most.
    pub fn per_day(self) -> u32 {
        match self {
            Freedom::Asked => 0,
            Freedom::Important => 5,
            Freedom::More => 10,
        }
    }
}

/// How an item goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Aloud on the device near the person when it is free (up to 10 minutes), else the chat.
    Aloud,
    /// Said at the next talk; in the chat meanwhile.
    NextTalk,
    /// The chat and a line in «Сейчас», with no sound.
    Chat,
    /// The phone and the chat, never the speaker.
    Phone,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Aloud => "aloud",
            Channel::NextTalk => "next_talk",
            Channel::Chat => "chat",
            Channel::Phone => "phone",
        }
    }

    pub fn parse(text: &str) -> Option<Channel> {
        [Channel::Aloud, Channel::NextTalk, Channel::Chat, Channel::Phone]
            .into_iter()
            .find(|channel| channel.as_str() == text)
    }

    /// The channel by urgency (rule 8).
    pub fn of(urgency: Urgency) -> Channel {
        match urgency {
            Urgency::Now => Channel::Aloud,
            Urgency::NextTalk => Channel::NextTalk,
            Urgency::Whenever | Urgency::Other => Channel::Chat,
        }
    }

    /// How loud: the judge may only make an item quieter.
    pub fn loudness(self) -> u8 {
        match self {
            Channel::Chat => 0,
            Channel::Phone => 1,
            Channel::NextTalk => 2,
            Channel::Aloud => 3,
        }
    }
}

/// Why an item was held or dropped: «Журнал» says it in plain words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Said already.
    Same,
    /// Waits for the time the person set.
    At,
    /// A question that outlived its end.
    Late,
    /// The agent's freedom «Только когда прошу» does not let it through.
    Freedom,
    /// The agent's freedom «Когда важно» lets no offers through.
    Offers,
    /// Over the day's count of the agent's freedom.
    DayLimit,
    QuietHours,
    Dnd,
    /// Over the source's fuse.
    Fuse,
    /// The person skipped this source three times in a row.
    Skipped,
    /// The judge kept it for later, merged it, or kept it quiet.
    Judge,
    /// It was to be said and did not sound to its end: the chat has it.
    Unsaid,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Same => "same",
            Reason::At => "at",
            Reason::Late => "late",
            Reason::Freedom => "freedom",
            Reason::Offers => "offers",
            Reason::DayLimit => "day_limit",
            Reason::QuietHours => "quiet_hours",
            Reason::Dnd => "dnd",
            Reason::Fuse => "fuse",
            Reason::Skipped => "skipped",
            Reason::Judge => "judge",
            Reason::Unsaid => "unsaid",
        }
    }

    pub fn parse(text: &str) -> Option<Reason> {
        [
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
            Reason::Unsaid,
        ]
        .into_iter()
        .find(|reason| reason.as_str() == text)
    }

    /// In plain words, for «Журнал».
    pub fn words(self) -> String {
        match self {
            Reason::Same => crate::tr!(always_on::said_already),
            Reason::At => crate::tr!(always_on::waits_for_its),
            Reason::Late => crate::tr!(always_on::question_is_out),
            // The setting's own words: the person finds what to change by them (the hand check of 05.12).
            Reason::Freedom => crate::tr!(always_on::only_when_i),
            Reason::Offers => crate::tr!(always_on::when_it_matters),
            Reason::DayLimit => crate::tr!(always_on::enough_for_today),
            Reason::QuietHours => crate::tr!(always_on::quiet_hours),
            Reason::Dnd => crate::tr!(always_on::do_not_disturb),
            Reason::Fuse => crate::tr!(always_on::too_often),
            Reason::Skipped => crate::tr!(always_on::you_skipped_such),
            Reason::Judge => crate::tr!(always_on::sense_decided),
            Reason::Unsaid => crate::tr!(always_on::was_not_heard),
        }
    }
}

/// What rules A decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Goes now by this channel.
    Send(Channel),
    /// Waits until then.
    Hold { until: u64, reason: Reason },
    /// Not said; written down with its reason.
    Drop(Reason),
}

/// The item as rules A see it.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub why: Why,
    pub urgency: Urgency,
    /// The time the person set («напомни в 7»).
    pub at_time: Option<u64>,
    /// A question's end.
    pub until: Option<u64>,
    /// The person asked for it by voice and waits to hear it until then.
    pub waits_until: Option<u64>,
}

/// The facts around the item.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts {
    pub now: u64,
    /// In quiet hours now: until when.
    pub quiet_until: Option<u64>,
    /// «Не беспокоить» on now: until when.
    pub dnd_until: Option<u64>,
    /// The freedom of the agent that says it; none — not an agent's (an app, a work, the system).
    pub freedom: Option<Freedom>,
    /// The agent's results, news and offers sent today.
    pub sent_today: u32,
    /// The same idem was seen, or the same text from the same source within 10 minutes.
    pub same: bool,
    /// The source's fuse: sent in its window, and its limit.
    pub fuse: Option<(u32, u32)>,
    /// Over its fuse the item goes to the chat with no sound instead of away: a watch's news.
    pub fuse_to_chat: bool,
    /// The person skipped this source this many times in a row.
    pub skipped: u32,
    /// The next end of the quiet hours: an item over the day's count waits for it.
    pub morning: u64,
}

/// Rules A, in order.
pub fn decide(item: Seen, facts: Facts) -> Decision {
    // What the person waits for is said at night too: they are awake, and they asked.
    let waits = item.waits_until.is_some_and(|until| until > facts.now);
    // 1. The same item twice.
    if facts.same {
        return Decision::Drop(Reason::Same);
    }
    // 2. Asked for a time.
    if let Some(at) = item.at_time {
        if at > facts.now {
            return Decision::Hold { until: at, reason: Reason::At };
        }
        if facts.dnd_until.is_some() {
            return Decision::Send(Channel::Phone);
        }
        return Decision::Send(Channel::Aloud);
    }
    // 3. A question.
    if item.why == Why::Question {
        if item.until.is_some_and(|until| until <= facts.now) {
            return Decision::Drop(Reason::Late);
        }
        if !waits && (facts.quiet_until.is_some() || facts.dnd_until.is_some()) {
            return Decision::Send(Channel::Phone);
        }
        return Decision::Send(Channel::of(item.urgency));
    }
    // 4. The agent's freedom.
    if item.why != Why::Asked {
        if let Some(freedom) = facts.freedom {
            let lets = match freedom {
                Freedom::Asked => false,
                Freedom::Important => item.why != Why::Offer,
                Freedom::More => true,
            };
            if !lets {
                return Decision::Drop(if freedom == Freedom::Asked { Reason::Freedom } else { Reason::Offers });
            }
            if facts.sent_today >= freedom.per_day() {
                return Decision::Hold { until: facts.morning, reason: Reason::DayLimit };
            }
        }
    }
    let waits = waits && item.why == Why::Asked;
    // 5. Quiet hours.
    if let Some(until) = facts.quiet_until.filter(|_| !waits) {
        if item.why == Why::Asked {
            return Decision::Send(Channel::Chat);
        }
        return Decision::Hold { until, reason: Reason::QuietHours };
    }
    // 6. «Не беспокоить».
    if let Some(until) = facts.dnd_until.filter(|_| !waits) {
        if item.why == Why::Asked {
            return Decision::Send(Channel::Chat);
        }
        return Decision::Hold { until, reason: Reason::Dnd };
    }
    // 7. Fuses per source.
    if item.why != Why::Asked {
        // Over its fuse an item goes to the chat with no sound, not away: a watch's real news came over a fuse spent
        // on empty runs and was lost (the hand check of 05.12).
        if let Some((count, limit)) = facts.fuse {
            if count >= limit && facts.fuse_to_chat {
                return Decision::Send(Channel::Chat);
            }
            if count >= limit {
                return Decision::Drop(Reason::Fuse);
            }
        }
        if facts.skipped >= 3 {
            return Decision::Send(Channel::Chat);
        }
    }
    // 8. The channel by urgency.
    Decision::Send(Channel::of(item.urgency))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000_000;
    const MORNING: u64 = 9_000_000;

    fn item(why: Why, urgency: Urgency) -> Seen {
        Seen { why, urgency, at_time: None, until: None, waits_until: None }
    }

    fn facts() -> Facts {
        Facts { now: NOW, morning: MORNING, freedom: Some(Freedom::Important), ..Facts::default() }
    }

    /// Rules A as a table of cases: the item, the facts, what is decided.
    #[test]
    fn rules_a_as_a_table() {
        let quiet = Facts { quiet_until: Some(MORNING), ..facts() };
        let dnd = Facts { dnd_until: Some(MORNING), ..facts() };
        let reminder = Seen { at_time: Some(NOW - 1), ..item(Why::Asked, Urgency::Now) };
        let early = Seen { at_time: Some(NOW + 60_000), ..item(Why::Asked, Urgency::Now) };
        let old_question = Seen { until: Some(NOW - 1), ..item(Why::Question, Urgency::Now) };
        let waited = |why: Why| Seen { waits_until: Some(NOW + 1), ..item(why, Urgency::Now) };
        let waited_long = Seen { waits_until: Some(NOW), ..item(Why::Asked, Urgency::Now) };
        let cases: Vec<(&str, Seen, Facts, Decision)> = vec![
            (
                "the same twice",
                item(Why::Asked, Urgency::Now),
                Facts { same: true, ..facts() },
                Decision::Drop(Reason::Same),
            ),
            ("a reminder at its time, aloud", reminder, facts(), Decision::Send(Channel::Aloud)),
            ("a reminder in quiet hours, still aloud", reminder, quiet, Decision::Send(Channel::Aloud)),
            ("a reminder under do not disturb, off the speaker", reminder, dnd, Decision::Send(Channel::Phone)),
            (
                "a reminder before its time waits",
                early,
                facts(),
                Decision::Hold { until: NOW + 60_000, reason: Reason::At },
            ),
            ("a question goes", item(Why::Question, Urgency::Now), facts(), Decision::Send(Channel::Aloud)),
            (
                "a question in quiet hours, to the phone",
                item(Why::Question, Urgency::Now),
                quiet,
                Decision::Send(Channel::Phone),
            ),
            ("a question past its end", old_question, facts(), Decision::Drop(Reason::Late)),
            (
                "a question passes «only when asked»",
                item(Why::Question, Urgency::Now),
                Facts { freedom: Some(Freedom::Asked), ..facts() },
                Decision::Send(Channel::Aloud),
            ),
            (
                "news under «only when asked» is refused",
                item(Why::News, Urgency::Now),
                Facts { freedom: Some(Freedom::Asked), ..facts() },
                Decision::Drop(Reason::Freedom),
            ),
            (
                "an offer under «when it matters» is refused",
                item(Why::Offer, Urgency::Whenever),
                facts(),
                Decision::Drop(Reason::Offers),
            ),
            (
                "an offer under «more often» goes",
                item(Why::Offer, Urgency::Whenever),
                Facts { freedom: Some(Freedom::More), ..facts() },
                Decision::Send(Channel::Chat),
            ),
            (
                "the sixth news of the day waits for the morning",
                item(Why::News, Urgency::Now),
                Facts { sent_today: 5, ..facts() },
                Decision::Hold { until: MORNING, reason: Reason::DayLimit },
            ),
            (
                "news in quiet hours waits for the morning",
                item(Why::News, Urgency::Now),
                quiet,
                Decision::Hold { until: MORNING, reason: Reason::QuietHours },
            ),
            (
                "an asked result in quiet hours goes silently",
                item(Why::Asked, Urgency::Now),
                quiet,
                Decision::Send(Channel::Chat),
            ),
            ("what the person waits for, at night", waited(Why::Asked), quiet, Decision::Send(Channel::Aloud)),
            ("and under do not disturb", waited(Why::Asked), dnd, Decision::Send(Channel::Aloud)),
            ("its question too", waited(Why::Question), quiet, Decision::Send(Channel::Aloud)),
            ("asked too long ago: silently", waited_long, quiet, Decision::Send(Channel::Chat)),
            (
                "nobody waits for news at night",
                waited(Why::News),
                quiet,
                Decision::Hold { until: MORNING, reason: Reason::QuietHours },
            ),
            (
                "news under do not disturb waits",
                item(Why::Result, Urgency::Now),
                dnd,
                Decision::Hold { until: MORNING, reason: Reason::Dnd },
            ),
            (
                "over its source's fuse",
                item(Why::News, Urgency::Now),
                Facts { fuse: Some((3, 3)), ..facts() },
                Decision::Drop(Reason::Fuse),
            ),
            (
                "a watch's news over its fuse, to the chat with no sound",
                item(Why::News, Urgency::Now),
                Facts { fuse: Some((3, 3)), fuse_to_chat: true, ..facts() },
                Decision::Send(Channel::Chat),
            ),
            (
                "an asked result passes the fuse",
                item(Why::Asked, Urgency::Now),
                Facts { fuse: Some((3, 3)), ..facts() },
                Decision::Send(Channel::Aloud),
            ),
            (
                "skipped three times: the chat only",
                item(Why::News, Urgency::Now),
                Facts { skipped: 3, ..facts() },
                Decision::Send(Channel::Chat),
            ),
            ("news now: aloud", item(Why::News, Urgency::Now), facts(), Decision::Send(Channel::Aloud)),
            (
                "a result at the next talk",
                item(Why::Result, Urgency::NextTalk),
                facts(),
                Decision::Send(Channel::NextTalk),
            ),
            ("whenever: the chat", item(Why::News, Urgency::Whenever), facts(), Decision::Send(Channel::Chat)),
            (
                "an app's news has no freedom",
                item(Why::News, Urgency::Now),
                Facts { freedom: None, sent_today: 50, ..facts() },
                Decision::Send(Channel::Aloud),
            ),
        ];
        for (name, item, facts, decided) in cases {
            assert_eq!(decide(item, facts), decided, "{name}");
        }
    }

    #[test]
    fn only_results_news_and_offers_are_judged() {
        assert!(!Why::Asked.judged() && !Why::Question.judged());
        assert!(Why::Result.judged() && Why::News.judged() && Why::Offer.judged());
    }
}
