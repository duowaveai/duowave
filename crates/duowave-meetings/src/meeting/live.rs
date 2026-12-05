//! Recognition while the meeting goes, and the live transcript it makes.
//!
//! Pieces of both tracks are recognised one at a time, in the order they were cut. Each becomes a segment that goes
//! out at once, except a `You` segment already known to be the others' voice. An `Others` segment can also show that
//! an earlier `You` segment of the same moment was their voice (that piece was cut and recognised first): an
//! [`Event::Echo`] then drops or trims the line. Each `You` segment is judged again against all the `Others`
//! segments of its moment whenever one comes, so the live transcript ends as the fallback over the whole meeting
//! ([`crate::echo::clean`]) would leave it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use duowave_dictation::pieces::Piece;
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::SAMPLE_RATE;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_util::sync::CancellationToken;

use super::Event;
use crate::echo::{judge, EchoRule};
use crate::transcript::{Segment, Transcript, Who};

/// A piece to recognise, and whose it is.
pub(crate) struct Job {
    pub(crate) who: Who,
    pub(crate) piece: Piece,
}

/// The live transcript.
pub(crate) struct Live {
    rule: EchoRule,
    /// Every segment as recognised; a segment's id is its place here.
    raw: Vec<Segment>,
    /// What the transcript shows for each: None when it is the others' voice.
    shown: Vec<Option<Segment>>,
}

impl Live {
    pub(crate) fn new(rule: EchoRule) -> Live {
        Live { rule, raw: Vec::new(), shown: Vec::new() }
    }

    /// The next segment's id.
    pub(crate) fn next_id(&self) -> u32 {
        self.raw.len() as u32
    }

    /// A segment recognised (its id [`Live::next_id`]): what the live transcript is told.
    pub(crate) fn add(&mut self, segment: Segment) -> Vec<Event> {
        debug_assert_eq!(segment.id, self.next_id());
        let mut events = Vec::new();
        self.raw.push(segment.clone());
        if segment.who == Who::You {
            let shown = judge(&segment, &self.raw, &self.rule).apply(&segment);
            events.extend(shown.clone().map(Event::Segment));
            self.shown.push(shown);
            return events;
        }
        self.shown.push(Some(segment.clone()));
        events.push(Event::Segment(segment.clone()));
        let far = self.rule.far.as_millis() as u64;
        for index in 0..self.raw.len() {
            let you = &self.raw[index];
            if you.who != Who::You
                || !segment.overlaps(you.start_ms.saturating_sub(far), you.end_ms.saturating_add(far))
            {
                continue;
            }
            let now = judge(you, &self.raw, &self.rule).apply(you);
            if now == self.shown[index] {
                continue;
            }
            events.push(match (&self.shown[index], &now) {
                (None, Some(segment)) => Event::Segment(segment.clone()),
                _ => Event::Echo { id: index as u32, kept: now.clone() },
            });
            self.shown[index] = now;
        }
        events
    }

    /// The transcript as it stands: by time, the echo out.
    pub(crate) fn transcript(&self) -> Transcript {
        Transcript::new(self.shown.iter().flatten().cloned().collect())
    }
}

/// What the recognition task works with.
pub(crate) struct Recognition {
    pub(crate) recognizer: Arc<dyn Recognizer>,
    pub(crate) cancel: CancellationToken,
    pub(crate) events: UnboundedSender<Event>,
    /// The raw segments' lines for the next checkpoint.
    pub(crate) lines: Arc<Mutex<Vec<u8>>>,
    /// Pieces cut and not recognised yet.
    pub(crate) waiting: Arc<AtomicUsize>,
    /// The meeting's language, for the pieces whose language the recognizer does not say.
    pub(crate) language: Option<String>,
    pub(crate) rule: EchoRule,
}

fn ms(samples: u64) -> u64 {
    samples * 1000 / u64::from(SAMPLE_RATE)
}

/// Recognises the pieces one at a time, in order, until the sound's side stops sending them or the meeting is
/// dropped. A piece that fails is told and skipped: its sound is in the recording, and the meeting goes on.
pub(crate) async fn recognize(mut jobs: UnboundedReceiver<Job>, run: Recognition) -> Live {
    let mut live = Live::new(run.rule);
    while let Some(Job { who, piece }) = jobs.recv().await {
        let (start_ms, end_ms) = (ms(piece.start), ms(piece.start + piece.pcm.len() as u64));
        let heard = tokio::select! {
            biased;
            _ = run.cancel.cancelled() => break,
            heard = run.recognizer.recognize(&piece.pcm, SAMPLE_RATE, true, &run.cancel) => heard,
        };
        run.waiting.fetch_sub(1, Ordering::SeqCst);
        match heard {
            Ok(heard) => {
                let id = live.next_id();
                if let Some(segment) = Segment::from_heard(id, who, start_ms, end_ms, heard, run.language.as_deref()) {
                    run.lines.lock().unwrap_or_else(PoisonError::into_inner).extend(segment.line());
                    for event in live.add(segment) {
                        let _ = run.events.send(event);
                    }
                }
            }
            Err(error) => {
                tracing::warn!(target: "meetings", "a piece of {} was not recognised: {error:#}", who.as_str());
                let error = format!("{error:#}");
                let _ = run.events.send(Event::NotRecognized { who, start_ms, end_ms, error });
            }
        }
    }
    live
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::Word;

    fn said(id: u32, who: Who, start_ms: u64, text: &str) -> Segment {
        let words: Vec<Word> = text
            .split_whitespace()
            .enumerate()
            .map(|(index, word)| {
                let start = start_ms + index as u64 * 300;
                Word { word: word.into(), start_ms: start, end_ms: start + 250 }
            })
            .collect();
        Segment {
            id,
            who,
            start_ms,
            end_ms: words.last().map_or(start_ms, |word| word.end_ms),
            text: text.into(),
            words,
            language: None,
        }
    }

    #[test]
    fn an_echo_recognised_before_its_original_is_taken_back_when_the_original_comes() {
        let mut live = Live::new(EchoRule::default());
        let mine = said(0, Who::You, 1_000, "let us start");
        assert_eq!(live.add(mine.clone()), vec![Event::Segment(mine)]);
        let echo = said(1, Who::You, 5_080, "the numbers look fine to me");
        assert_eq!(live.add(echo.clone()), vec![Event::Segment(echo)], "nothing of the others' yet to judge it by");
        let original = said(2, Who::Others, 5_000, "the numbers look fine to me");
        assert_eq!(
            live.add(original.clone()),
            vec![Event::Segment(original.clone()), Event::Echo { id: 1, kept: None }],
            "the line goes once the others' words of that moment are known"
        );
        let again = said(3, Who::You, 5_120, "the numbers look fine to me");
        assert_eq!(live.add(again), vec![], "an echo of known words is never shown");
        let transcript = live.transcript();
        let ids: Vec<u32> = transcript.segments.iter().map(|segment| segment.id).collect();
        assert_eq!(ids, vec![0, 2]);
        assert_eq!(transcript.segments, crate::echo::clean(&live.raw, &EchoRule::default()));
    }

    #[test]
    fn a_line_spoken_over_the_echo_is_trimmed_in_place() {
        let mut live = Live::new(EchoRule::default());
        let mixed = said(0, Who::You, 10_000, "yes and the plan is approved by the board");
        live.add(mixed);
        let events = live.add(said(1, Who::Others, 10_600, "the plan is approved by the board"));
        let Some(Event::Echo { id: 0, kept: Some(kept) }) = events.get(1) else { panic!("{events:?}") };
        assert_eq!(kept.text, "yes and");
        assert_eq!(live.transcript().segments[0].text, "yes and");
    }
}
