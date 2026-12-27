//! Whose voice a phrase was said in: the person's the home talks with, or another's — someone else in the room, a TV
//! (docs/plans/voices-apart.md, «Различать голоса»). The ear says it beside the words; what to do with it is
//! Thinking's to decide.
//!
//! A model (feature `voices`) turns a second or more of speech into a print, 192 numbers; two prints of one voice point
//! the same way. The person's own phrases, the ones they opened by the key or the word, begin the talk's sample, and
//! phrases surely theirs are kept beside them. No voice is known by name, and nothing here is written anywhere: the sample is
//! a [`Talker`] in the memory of whoever holds it.
//!
//! - [`features`]: the sound as the model hears it;
//! - [`model`]: the model itself.

pub mod features;
#[cfg(feature = "voices")]
pub mod model;

use serde::{Deserialize, Serialize};

/// A phrase with less speech in it is nobody's for sure: the prints of one voice differ too much there.
pub const LEAST_SECS: f32 = 1.0;
/// The most of a sample's past that counts against a new phrase, in seconds of speech.
const SAMPLE_SECS: f32 = 15.0;

/// By how much speech the phrase has: below the first likeness it is another's voice, from the second on the same one.
/// Between them nobody can tell.
///
/// Measured on 259 people the model never heard, in a made-up room (research of 26.12.2026): of a person's own phrases
/// two or three in a hundred fall below the first line, of other people's as many reach the second. In the trial at
/// home none of the person's own, near, far or over a TV, fell below the first.
const LINES: [(f32, f32, f32); 5] =
    [(1.0, 0.10, 0.30), (1.5, 0.18, 0.32), (2.0, 0.18, 0.34), (3.0, 0.23, 0.35), (5.0, 0.26, 0.37)];

/// Whose voice a phrase was said in, against the talk's sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    /// The person's the home talks with.
    Same,
    /// Another's.
    Other,
    /// Nobody can tell: too little speech, no sample yet, or a likeness between the lines.
    Unsure,
}

impl Voice {
    pub fn as_str(self) -> &'static str {
        match self {
            Voice::Same => "same",
            Voice::Other => "other",
            Voice::Unsure => "unsure",
        }
    }
}

/// The windows a piece's speech is looked for by, 20 ms each.
const WINDOW: usize = features::RATE / 50;
/// How far under the loudest speech of a piece speech may be, in decibels.
const UNDER_LOUDEST_DB: f32 = 24.0;

/// The speech of a piece of sound (16 kHz mono, −1…1): the piece without the quiet before and after it, with a tenth
/// of a second left at each side, and how many seconds of it are speech. None: nothing in it is loud enough.
pub fn speech(audio: &[f32]) -> Option<(&[f32], f32)> {
    let level = |window: &[f32]| {
        let power = window.iter().map(|sample| sample * sample).sum::<f32>() / window.len() as f32;
        10.0 * (power + 1e-10).log10()
    };
    let levels: Vec<f32> = audio.as_chunks::<WINDOW>().0.iter().map(|window| level(window)).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // The loudest but a few: a click is no speech.
    let loudest = *sorted.get(sorted.len().saturating_sub(1 + sorted.len() / 30))?;
    let line = (loudest - UNDER_LOUDEST_DB).max(-65.0);
    let loud = |i: usize| levels.get(i).is_some_and(|level| *level > line);
    // A window counts with another loud one beside it.
    let speech: Vec<usize> =
        (0..levels.len()).filter(|&i| loud(i) && (loud(i + 1) || i.checked_sub(1).is_some_and(loud))).collect();
    let (first, last) = (*speech.first()?, *speech.last()?);
    let from = (first * WINDOW).saturating_sub(5 * WINDOW);
    let to = ((last + 6) * WINDOW).min(audio.len());
    Some((&audio[from..to], (speech.len() * WINDOW) as f32 / features::RATE as f32))
}

/// One sound's voice: the model's numbers, of length one, and how much speech they were made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Print {
    pub of: Vec<f32>,
    pub secs: f32,
}

impl Print {
    /// None: numbers that point nowhere.
    pub fn new(of: Vec<f32>, secs: f32) -> Option<Print> {
        Some(Print { of: unit(of)?, secs })
    }
}

fn unit(mut of: Vec<f32>) -> Option<Vec<f32>> {
    let length = of.iter().map(|value| value * value).sum::<f32>().sqrt();
    if !length.is_finite() || length <= f32::EPSILON {
        return None;
    }
    of.iter_mut().for_each(|value| *value /= length);
    Some(of)
}

/// How much closer than surely the same a phrase must be to the person's own ones to be kept as theirs.
const TO_KEEP: f32 = 0.05;

/// Phrases of one voice together, each by how long it was.
#[derive(Debug, Clone, PartialEq)]
struct Sample {
    of: Vec<f32>,
    secs: f32,
}

impl Sample {
    fn new(print: &Print) -> Sample {
        Sample { of: print.of.clone(), secs: print.secs }
    }

    fn add(&mut self, print: &Print) {
        let before = self.secs.min(SAMPLE_SECS);
        let both = self.of.iter().zip(&print.of).map(|(was, new)| was * before + new * print.secs).collect();
        if let Some(of) = unit(both) {
            self.of = of;
            self.secs += print.secs;
        }
    }

    fn like(&self, print: &Print) -> f32 {
        self.of.iter().zip(&print.of).map(|(a, b)| a * b).sum()
    }
}

/// The voice the home talks with: the phrases the person surely said, by the key or the word, and beside them the ones
/// heard after that are surely theirs — from across the room, over a TV. A new phrase is held against the closer.
///
/// What was only heard is kept apart, and only when it is close to the person's own phrases themselves: a sample that
/// grew by whatever was close to it drifted, phrase by phrase, from the person talking over a TV to the TV (the trial
/// at home, 26.12.2026: three quarters of the TV's phrases were taken for the person's at its end).
#[derive(Debug, Clone, PartialEq)]
pub struct Talker {
    own: Sample,
    heard: Option<Sample>,
}

impl Talker {
    /// Begun by a phrase the person surely said.
    pub fn new(print: &Print) -> Talker {
        Talker { own: Sample::new(print), heard: None }
    }

    /// How much speech it was made of, in seconds.
    pub fn secs(&self) -> f32 {
        self.own.secs + self.heard.as_ref().map_or(0.0, |heard| heard.secs)
    }

    /// Another phrase the person surely said.
    pub fn add(&mut self, print: &Print) {
        self.own.add(print);
    }

    /// A phrase only heard, judged to be theirs: kept if it is close enough to their own ones.
    pub fn heard(&mut self, print: &Print) {
        if self.own.like(print) < lines(print.secs).1 + TO_KEEP {
            return;
        }
        match self.heard.as_mut() {
            Some(heard) => heard.add(print),
            None => self.heard = Some(Sample::new(print)),
        }
    }

    /// Whose voice a phrase was said in, and how alike the two are (−1…1).
    pub fn judge(&self, print: &Print) -> (Voice, f32) {
        let like = self.heard.as_ref().map_or(-1.0, |heard| heard.like(print)).max(self.own.like(print));
        let (other, same) = lines(print.secs);
        let voice = if print.secs < LEAST_SECS {
            Voice::Unsure
        } else if like < other {
            Voice::Other
        } else if like >= same {
            Voice::Same
        } else {
            Voice::Unsure
        };
        (voice, like)
    }
}

/// The two lines for a phrase of so many seconds.
fn lines(secs: f32) -> (f32, f32) {
    let (_, first_other, first_same) = LINES[0];
    let mut lines = (first_other, first_same);
    for pair in LINES.windows(2) {
        let ((from, other, same), (to, next_other, next_same)) = (pair[0], pair[1]);
        let way = ((secs - from) / (to - from)).clamp(0.0, 1.0);
        if way > 0.0 {
            lines = (other + (next_other - other) * way, same + (next_same - same) * way);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A print as alike the first axis as told.
    fn like(alike: f32, secs: f32) -> Print {
        Print::new(vec![alike, (1.0 - alike * alike).sqrt(), 0.0], secs).unwrap()
    }

    #[test]
    fn a_phrase_is_the_same_voice_another_s_or_nobody_can_tell() {
        let talker = Talker::new(&like(1.0, 3.0));
        for (alike, secs, voice) in [
            (0.60, 2.0, Voice::Same),
            (0.05, 2.0, Voice::Other),
            (0.25, 2.0, Voice::Unsure),
            // The longer the phrase, the more is asked of it.
            (0.24, 1.5, Voice::Unsure),
            (0.24, 6.0, Voice::Other),
            // Too little speech tells nothing, however unlike.
            (-0.30, 0.9, Voice::Unsure),
            (0.90, 0.9, Voice::Unsure),
        ] {
            assert_eq!(talker.judge(&like(alike, secs)).0, voice, "{alike} in {secs} s");
        }
    }

    #[test]
    fn the_lines_run_between_the_lengths_measured() {
        let close = |ours: (f32, f32), theirs: (f32, f32)| {
            assert!((ours.0 - theirs.0).abs() < 1e-5 && (ours.1 - theirs.1).abs() < 1e-5, "{ours:?} {theirs:?}");
        };
        for (secs, other, same) in LINES {
            close(lines(secs), (other, same));
        }
        close(lines(4.0), (0.245, 0.36));
        close(lines(0.5), (0.10, 0.30));
        close(lines(60.0), (0.26, 0.37));
    }

    #[test]
    fn a_sample_grows_and_a_long_past_does_not_hold_it() {
        let mut talker = Talker::new(&like(1.0, 2.0));
        let far = like(0.3, 2.0);
        assert_eq!(talker.judge(&far).0, Voice::Unsure);
        talker.add(&far);
        assert_eq!(talker.judge(&far).0, Voice::Same, "it knows how the voice sounds from there now");
        for _ in 0..200 {
            talker.add(&like(1.0, 5.0));
        }
        for _ in 0..6 {
            talker.add(&far);
        }
        assert!(talker.judge(&far).1 > 0.7, "an hour of the past does not outweigh the last phrases");
    }

    /// The trial at home: the person over a TV sounds a little like the TV, and step by step the sample became it.
    #[test]
    fn a_sample_does_not_drift_from_the_person_to_a_tv() {
        let mut talker = Talker::new(&like(1.0, 3.0));
        for step in (-100..=100).rev() {
            let print = like(step as f32 / 100.0, 3.0);
            if talker.judge(&print).0 == Voice::Same {
                talker.heard(&print);
            }
        }
        assert_eq!(talker.judge(&like(-0.9, 3.0)).0, Voice::Other);
        assert_eq!(talker.judge(&like(1.0, 3.0)).0, Voice::Same);
        // What was surely theirs from afar is known the next time.
        let mut talker = Talker::new(&like(1.0, 3.0));
        assert_eq!(talker.judge(&like(0.1, 3.0)).0, Voice::Other);
        talker.heard(&like(0.45, 3.0));
        assert_eq!(talker.judge(&like(0.1, 3.0)).0, Voice::Same);
    }

    #[test]
    fn the_quiet_around_a_phrase_is_no_speech_of_it() {
        let tone =
            |ms: usize, loud: f32| (0..ms * 16).map(move |n| loud * (n as f32 * 0.3).sin()).collect::<Vec<f32>>();
        let piece = [tone(600, 0.001), tone(1_200, 0.2), tone(400, 0.001)].concat();
        let (cut, secs) = speech(&piece).unwrap();
        assert!((secs - 1.2).abs() < 0.05, "{secs}");
        assert!((cut.len() as f32 / 16_000.0 - 1.4).abs() < 0.05, "a tenth of a second at each side: {}", cut.len());
        assert_eq!(speech(&tone(800, 0.0)), None);
        assert_eq!(speech(&[]), None);
    }

    #[test]
    fn numbers_that_point_nowhere_are_no_print() {
        assert_eq!(Print::new(vec![0.0; 4], 2.0), None);
        assert_eq!(Print::new(vec![f32::NAN, 1.0], 2.0), None);
    }
}
