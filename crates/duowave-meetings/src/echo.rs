//! Echo: with speakers instead of headphones the microphone hears the others too, and their words would come back as
//! the person's own. Two remedies, one on the sound and one on the transcript:
//!
//! - an [`EchoCanceller`] on the microphone's sound, with what the computer plays as its reference. WebRTC's AEC3 is
//!   the one to plug in (a later step: it builds C++); until then [`NoEcho`] passes the sound as it is. The meeting
//!   lines the two tracks up for it ([`Aligner`]).
//! - the fallback on the transcript ([`judge`], [`clean`]): a `You` segment whose words repeat the `Others` words of
//!   the same moment is the others' voice. It is dropped when nearly all of it repeats them, and the repeated runs
//!   are cut out of it when only a part does (the person spoke over the echo).

use std::collections::VecDeque;
use std::time::Duration;

use crate::transcript::{Segment, Who, Word};

/// Takes the others' voice out of the microphone's sound. It is fed frames of 16 kHz mono in turn: what the computer
/// played during a frame ([`EchoCanceller::reference`]), then the microphone's frame of the same moment
/// ([`EchoCanceller::cancel`]). The echo reaches the microphone later than its reference (the speakers, the room);
/// finding that delay is the canceller's own work, as AEC3 does.
pub trait EchoCanceller: Send {
    /// The frames' length in samples: AEC3 works in 10 ms.
    fn frame(&self) -> usize {
        160
    }

    /// What the computer played during the next frame.
    fn reference(&mut self, system: &[i16]);

    /// The microphone's frame of the same moment; the echo is taken out in place.
    fn cancel(&mut self, microphone: &mut [i16]);
}

/// No canceller: the microphone's sound as it is (headphones, or until AEC3 comes).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEcho;

impl EchoCanceller for NoEcho {
    fn reference(&mut self, _system: &[i16]) {}

    fn cancel(&mut self, _microphone: &mut [i16]) {}
}

/// Samples at 16 kHz in a duration.
fn samples(duration: Duration) -> u64 {
    (duration.as_secs_f64() * f64::from(duowave_hearing::SAMPLE_RATE)).round() as u64
}

/// The most reference kept ahead of the microphone: 10 s.
const KEEP_REFERENCE: usize = 10 * duowave_hearing::SAMPLE_RATE as usize;

/// Feeds an [`EchoCanceller`] the two tracks lined up. The microphone's frame of a moment waits for the system's
/// sound of the same moment and goes on without it, as silence, when it does not come within `wait`: Windows hands no
/// system sound while nothing plays, and a meeting may have no system sound at all. Both tracks come in as placed on
/// the meeting's clock: each from its zero, without gaps.
pub(crate) struct Aligner {
    canceller: Box<dyn EchoCanceller>,
    frame: usize,
    wait: u64,
    /// The system's sound kept as the reference: from `reference_from` up to `reference_end`, where its track is.
    reference: VecDeque<i16>,
    reference_from: u64,
    reference_end: u64,
    /// The microphone's sound waiting for its reference, from `mic_at`.
    mic: Vec<i16>,
    mic_at: u64,
}

impl Aligner {
    pub(crate) fn new(canceller: Box<dyn EchoCanceller>, wait: Duration) -> Aligner {
        let frame = canceller.frame().max(1);
        Aligner {
            canceller,
            frame,
            wait: samples(wait),
            reference: VecDeque::new(),
            reference_from: 0,
            reference_end: 0,
            mic: Vec::new(),
            mic_at: 0,
        }
    }

    /// The system's sound, next on its track: the microphone's sound it lets go on, the echo taken out.
    pub(crate) fn system(&mut self, pcm: &[i16]) -> Vec<i16> {
        self.reference.extend(pcm.iter().copied());
        self.reference_end += pcm.len() as u64;
        self.forget();
        self.release(false)
    }

    /// The microphone's sound, next on its track: what of it can go on, the echo taken out.
    pub(crate) fn microphone(&mut self, pcm: &[i16]) -> Vec<i16> {
        self.mic.extend_from_slice(pcm);
        self.release(false)
    }

    /// The meeting ends: all of the microphone's sound goes on, with what reference there is.
    pub(crate) fn finish(&mut self) -> Vec<i16> {
        let mut out = self.release(true);
        if !self.mic.is_empty() {
            let real = self.mic.len();
            let mut frame = std::mem::take(&mut self.mic);
            frame.resize(self.frame, 0);
            self.cancel_frame(&mut frame);
            frame.truncate(real);
            out.extend(frame);
        }
        out
    }

    fn release(&mut self, all: bool) -> Vec<i16> {
        let mut out = Vec::new();
        let mut used = 0;
        while self.mic.len() - used >= self.frame {
            let frame_end = self.mic_at + self.frame as u64;
            let mic_end = self.mic_at + (self.mic.len() - used) as u64;
            if !all && self.reference_end < frame_end && mic_end < frame_end + self.wait {
                break;
            }
            let mut frame = self.mic[used..used + self.frame].to_vec();
            self.cancel_frame(&mut frame);
            out.extend_from_slice(&frame);
            used += self.frame;
        }
        self.mic.drain(..used);
        out
    }

    /// The microphone's frame at `mic_at`: its reference first (silence where the system's sound is not there), then
    /// the frame.
    fn cancel_frame(&mut self, frame: &mut [i16]) {
        let reference: Vec<i16> = (self.mic_at..self.mic_at + frame.len() as u64)
            .map(|at| {
                if (self.reference_from..self.reference_end).contains(&at) {
                    self.reference[(at - self.reference_from) as usize]
                } else {
                    0
                }
            })
            .collect();
        self.canceller.reference(&reference);
        self.canceller.cancel(frame);
        self.mic_at += frame.len() as u64;
        self.forget();
    }

    /// Drops the reference of moments the microphone has passed, and keeps no more than [`KEEP_REFERENCE`] of it.
    fn forget(&mut self) {
        let passed = self.mic_at.saturating_sub(self.reference_from).min(self.reference.len() as u64) as usize;
        let excess = (self.reference.len() - passed).saturating_sub(KEEP_REFERENCE);
        self.reference.drain(..passed + excess);
        self.reference_from += (passed + excess) as u64;
    }
}

/// When a `You` segment counts as the others' voice heard by the microphone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EchoRule {
    /// A repeated word on its own is an echo only this close to the others' word. The echo comes tens of ms late
    /// (Bluetooth speakers: up to some 300); a reply that repeats a word («да?» — «Да.») comes later.
    pub near: Duration,
    /// Words repeated in a run may be this far from the others' words: the recognizers' word times are rough.
    pub far: Duration,
    /// Repeated words in a row that make a run. A word between two repeated ones (misheard on one side) does not
    /// break it.
    pub run: usize,
    /// The share of a segment's words heard from the others at which the whole segment is theirs and is dropped;
    /// below it only the runs are cut out.
    pub drop_share: f64,
}

impl Default for EchoRule {
    fn default() -> EchoRule {
        EchoRule { near: Duration::from_millis(350), far: Duration::from_millis(1000), run: 3, drop_share: 0.8 }
    }
}

/// What the fallback does with a `You` segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The person's own words.
    Keep,
    /// The others' voice.
    Drop,
    /// The person spoke over the echo: what is left once the others' runs are cut out.
    Trim(Segment),
}

impl Verdict {
    /// The segment as it stays in the transcript, if it stays.
    pub fn apply(self, segment: &Segment) -> Option<Segment> {
        match self {
            Verdict::Keep => Some(segment.clone()),
            Verdict::Drop => None,
            Verdict::Trim(trimmed) => Some(trimmed),
        }
    }
}

/// A word as the fallback compares words.
struct Token<'a> {
    /// Lower case, letters and digits only.
    norm: String,
    /// As written.
    text: &'a str,
    start_ms: u64,
    end_ms: u64,
    /// The timed word it is, when the segment has times.
    word: Option<&'a Word>,
}

fn normalize(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A segment's words with their times; without the recognizer's times, the segment's span is shared out evenly.
fn tokens(segment: &Segment) -> Vec<Token<'_>> {
    if !segment.words.is_empty() {
        return segment
            .words
            .iter()
            .filter_map(|word| {
                let norm = normalize(&word.word);
                (!norm.is_empty()).then_some(Token {
                    norm,
                    text: &word.word,
                    start_ms: word.start_ms,
                    end_ms: word.end_ms,
                    word: Some(word),
                })
            })
            .collect();
    }
    let parts: Vec<&str> = segment.text.split_whitespace().collect();
    let count = parts.len().max(1) as u64;
    let span = segment.end_ms.saturating_sub(segment.start_ms);
    parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            let norm = normalize(part);
            let index = index as u64;
            (!norm.is_empty()).then_some(Token {
                norm,
                text: part,
                start_ms: segment.start_ms + span * index / count,
                end_ms: segment.start_ms + span * (index + 1) / count,
                word: None,
            })
        })
        .collect()
}

/// The longest common run of words of the two, in order, pairing only words no further apart than `far`: the
/// indexes of each pair.
fn common(mine: &[Token], theirs: &[Token], far: u64) -> Vec<(usize, usize)> {
    let (rows, width) = (mine.len(), theirs.len() + 1);
    let same =
        |i: usize, j: usize| mine[i].norm == theirs[j].norm && mine[i].start_ms.abs_diff(theirs[j].start_ms) <= far;
    // table[i * width + j]: the longest common run of mine[i..] and theirs[j..].
    let mut table = vec![0u32; (rows + 1) * width];
    for i in (0..rows).rev() {
        for j in (0..theirs.len()).rev() {
            table[i * width + j] = if same(i, j) {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < rows && j < theirs.len() {
        if same(i, j) {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

fn share(part: usize, whole: usize) -> f64 {
    part as f64 / whole.max(1) as f64
}

/// Whether a `You` segment is the others' voice: its words against the words of the `Others` segments of the same
/// moment (`others` may hold segments of both sides; only the others' count). A pair of the same word counts when it
/// is part of a run of [`EchoRule::run`] repeated words within [`EchoRule::far`], or on its own within
/// [`EchoRule::near`].
pub fn judge(you: &Segment, others: &[Segment], rule: &EchoRule) -> Verdict {
    if you.who != Who::You {
        return Verdict::Keep;
    }
    let far = rule.far.as_millis() as u64;
    let near = rule.near.as_millis() as u64;
    let (from, to) = (you.start_ms.saturating_sub(far), you.end_ms.saturating_add(far));
    let mine = tokens(you);
    let mut theirs: Vec<Token> = others
        .iter()
        .filter(|segment| segment.who == Who::Others && segment.overlaps(from, to))
        .flat_map(tokens)
        .filter(|token| (from..=to).contains(&token.start_ms))
        .collect();
    if mine.is_empty() || theirs.is_empty() {
        return Verdict::Keep;
    }
    theirs.sort_by_key(|token| token.start_ms);
    let pairs = common(&mine, &theirs, far);

    let mut echo = vec![false; mine.len()];
    let mut in_run = vec![false; mine.len()];
    let mut first = 0;
    while first < pairs.len() {
        let mut last = first;
        while last + 1 < pairs.len() && pairs[last + 1].0 - pairs[last].0 <= 2 && pairs[last + 1].1 - pairs[last].1 <= 2
        {
            last += 1;
        }
        if last + 1 - first >= rule.run {
            let run = pairs[first].0..=pairs[last].0;
            echo[run.clone()].fill(true);
            in_run[run].fill(true);
        } else {
            for &(i, j) in &pairs[first..=last] {
                if mine[i].start_ms.abs_diff(theirs[j].start_ms) <= near {
                    echo[i] = true;
                }
            }
        }
        first = last + 1;
    }

    let heard = echo.iter().filter(|&&echo| echo).count();
    if heard == 0 {
        return Verdict::Keep;
    }
    if share(heard, mine.len()) >= rule.drop_share {
        return Verdict::Drop;
    }
    let kept: Vec<usize> = (0..mine.len()).filter(|&index| !in_run[index]).collect();
    if kept.len() == mine.len() {
        // Only single words repeated: too little to cut words out of a sentence.
        return Verdict::Keep;
    }
    if kept.is_empty() || share(kept.iter().filter(|&&index| echo[index]).count(), kept.len()) >= rule.drop_share {
        return Verdict::Drop;
    }
    let left: Vec<&Token> = kept.iter().map(|&index| &mine[index]).collect();
    Verdict::Trim(Segment {
        id: you.id,
        who: you.who,
        start_ms: left[0].start_ms,
        end_ms: left.iter().map(|token| token.end_ms).max().unwrap_or(you.end_ms),
        text: left.iter().map(|token| token.text).collect::<Vec<_>>().join(" "),
        words: left.iter().filter_map(|token| token.word.cloned()).collect(),
        language: you.language.clone(),
    })
}

/// The fallback over a whole meeting: every `You` segment judged against the `Others` segments of its moment. The
/// order is kept.
pub fn clean(segments: &[Segment], rule: &EchoRule) -> Vec<Segment> {
    segments
        .iter()
        .filter_map(|segment| match segment.who {
            Who::Others => Some(segment.clone()),
            Who::You => judge(segment, segments, rule).apply(segment),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A segment whose words are a quarter of a second each, from `start_ms`.
    fn said(id: u32, who: Who, start_ms: u64, text: &str) -> Segment {
        let words: Vec<Word> = text
            .split_whitespace()
            .enumerate()
            .map(|(index, word)| {
                let start = start_ms + index as u64 * 250;
                Word { word: word.into(), start_ms: start, end_ms: start + 220 }
            })
            .collect();
        Segment {
            id,
            who,
            start_ms,
            end_ms: words.last().map_or(start_ms, |word| word.end_ms),
            text: text.into(),
            words,
            language: Some("en".into()),
        }
    }

    fn judged(you: &Segment, others: &[Segment]) -> Verdict {
        judge(you, others, &EchoRule::default())
    }

    #[test]
    fn the_others_voice_heard_by_the_microphone_is_dropped() {
        let others = said(0, Who::Others, 10_000, "We should sign the contract by Friday.");
        // The echo: 60 ms late, one word misheard.
        let echo = said(1, Who::You, 10_060, "we should sign a contract by friday");
        assert_eq!(judged(&echo, std::slice::from_ref(&others)), Verdict::Drop);
        // A single word too, when it is that close.
        let short_others = said(2, Who::Others, 20_000, "Yes?");
        let short_echo = said(3, Who::You, 20_120, "Yes.");
        assert_eq!(judged(&short_echo, &[short_others]), Verdict::Drop);
    }

    #[test]
    fn a_reply_that_repeats_a_word_is_the_person_s_own() {
        let others = said(0, Who::Others, 10_000, "Shall we meet on Friday?");
        let reply = said(1, Who::You, 11_500, "Friday works.");
        assert_eq!(judged(&reply, std::slice::from_ref(&others)), Verdict::Keep);
        let quick = said(2, Who::You, 10_000 + 4 * 250 + 450, "Friday.");
        assert_eq!(
            judged(&quick, std::slice::from_ref(&others)),
            Verdict::Keep,
            "half a second after the others' word"
        );
        let elsewhere = said(3, Who::You, 40_000, "we meet on friday");
        assert_eq!(judged(&elsewhere, &[others]), Verdict::Keep, "the same words at another moment");
    }

    #[test]
    fn the_person_s_words_over_the_echo_stay_and_the_echo_is_cut_out() {
        let others = said(0, Who::Others, 10_750, "the budget is approved for next year");
        let mixed = said(1, Who::You, 10_000, "okay great so the budget is approved for next year");
        let Verdict::Trim(trimmed) = judged(&mixed, std::slice::from_ref(&others)) else { panic!("trimmed") };
        assert_eq!(trimmed.text, "okay great so");
        assert_eq!((trimmed.id, trimmed.start_ms, trimmed.end_ms), (1, 10_000, 10_720));
        assert_eq!(trimmed.words.len(), 3);
        // Judged again, what is left stays: the fallback settles.
        assert_eq!(judged(&trimmed, &[others]), Verdict::Keep);
    }

    #[test]
    fn segments_without_word_times_are_judged_by_their_spans() {
        let mut others = said(0, Who::Others, 5_000, "please send me the report today");
        let mut echo = said(1, Who::You, 5_050, "please send me the report today");
        others.words.clear();
        echo.words.clear();
        assert_eq!(judged(&echo, &[others]), Verdict::Drop);
    }

    #[test]
    fn a_whole_meeting_is_cleaned_in_its_order() {
        let segments = vec![
            said(0, Who::Others, 1_000, "how was the trip"),
            said(1, Who::You, 1_040, "how was the trip"),
            said(2, Who::You, 3_000, "it was long but fine"),
            said(3, Who::Others, 6_000, "good to hear"),
        ];
        let cleaned = clean(&segments, &EchoRule::default());
        let ids: Vec<u32> = cleaned.iter().map(|segment| segment.id).collect();
        assert_eq!(ids, vec![0, 2, 3]);
        assert_eq!(clean(&cleaned, &EchoRule::default()), cleaned, "cleaning twice changes nothing");
    }

    type Calls = Arc<Mutex<Vec<(char, i16, usize)>>>;

    /// Logs what it is fed, and turns the microphone's sound upside down so the tests see it went through.
    struct Logging(Calls);

    impl EchoCanceller for Logging {
        fn reference(&mut self, system: &[i16]) {
            self.0.lock().unwrap().push(('r', system[0], system.len()));
        }

        fn cancel(&mut self, microphone: &mut [i16]) {
            self.0.lock().unwrap().push(('m', microphone[0], microphone.len()));
            microphone.iter_mut().for_each(|sample| *sample = -*sample);
        }
    }

    fn ramp(from: usize, to: usize) -> Vec<i16> {
        (from..to).map(|sample| sample as i16).collect()
    }

    #[test]
    fn the_microphone_waits_for_its_reference_and_each_frame_follows_its_own() {
        let calls = Calls::default();
        let mut aligner = Aligner::new(Box::new(Logging(calls.clone())), Duration::from_millis(500));
        assert!(aligner.microphone(&ramp(0, 1000)).is_empty(), "no reference yet");
        let out = aligner.system(&ramp(0, 500));
        assert_eq!(out, ramp(0, 480).iter().map(|sample| -sample).collect::<Vec<_>>());
        let calls = calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![('r', 0, 160), ('m', 0, 160), ('r', 160, 160), ('m', 160, 160), ('r', 320, 160), ('m', 320, 160)],
            "the reference of a moment comes just before the microphone's frame of that moment"
        );
        let rest = aligner.finish();
        assert_eq!(rest.len(), 520, "at the end everything goes, the last part frame too");
    }

    #[test]
    fn without_system_sound_the_microphone_goes_on_after_the_wait() {
        let calls = Calls::default();
        let mut aligner = Aligner::new(Box::new(Logging(calls.clone())), Duration::from_millis(100));
        let out = aligner.microphone(&ramp(1, 3201));
        assert_eq!(out.len(), 1600, "all but the last 0.1 s");
        assert!(calls.lock().unwrap().iter().filter(|call| call.0 == 'r').all(|call| call.1 == 0), "silence");
        // The system's sound comes late: what the microphone passed is dropped, the rest lines up again.
        calls.lock().unwrap().clear();
        let out = aligner.system(&ramp(0, 2000));
        assert_eq!(out.len(), 320);
        assert_eq!(calls.lock().unwrap()[0], ('r', 1600, 160));
    }

    #[test]
    fn the_pass_through_canceller_changes_nothing() {
        let mut aligner = Aligner::new(Box::new(NoEcho), Duration::from_millis(500));
        let mut out = aligner.microphone(&ramp(0, 900));
        out.extend(aligner.system(&ramp(0, 900)));
        out.extend(aligner.finish());
        assert_eq!(out, ramp(0, 900));
    }
}
