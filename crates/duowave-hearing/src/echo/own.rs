//! The computer's own voice taken out of its own ear, where the system does not do it: on Windows and Linux, and on a Mac
//! whose microphone was chosen by name. The program's port tells what it plays and what it hears, each with its moment;
//! what comes out is the microphone's sound, every sample of it once, with the echo gone.
//!
//! - The two sounds are lined up by the clock where they begin and by their samples from there on: two devices' clocks part
//!   by milliseconds in a minute, and a canceller loses the room at every small step. A line is put by the clock anew at
//!   each answer, and when it strays by [`STRAY`] (a device lost some of its sound).
//! - The reference goes [`HEAD`] ahead of its moment: early costs nothing, up to half a second, and late it is of no use
//!   (docs/plans/echo-canceller.md, «Two clocks»).
//! - While an answer sounds, the microphone waits for the reference of its moment, [`WAIT`] at the most. While nothing
//!   sounds it goes on at once, as it came.
//! - Before an answer the canceller hears the room as it was just now ([`BEFORE`]), and the line steps back by the head
//!   start: what went out already is not given again, but without it the answer's first 100 ms had no place, and the
//!   words after them came through (the owner's recordings, 26.12).
//! - In headphones ([`Seen`]) it goes on as it came, too.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::seen::{Seen, LOOKED};
use super::{EchoCanceller, SoftwareEcho};
use crate::SAMPLE_RATE;

const RATE: i64 = SAMPLE_RATE as i64;
/// The reference's head start: 100 ms.
const HEAD: i64 = RATE / 10;
/// The microphone waits this long for a reference that does not come: 400 ms.
const WAIT: i64 = RATE * 4 / 10;
/// Its last blocks may be told this long after nothing plays any more: 300 ms.
const LATE: i64 = RATE * 3 / 10;
/// The room and the devices still give our sound this long after its end: 600 ms.
const TAIL: i64 = RATE * 6 / 10;
/// The quiet before an answer that the canceller hears first: 2 s.
const BEFORE: usize = 2 * SAMPLE_RATE as usize;
/// A line may stray from its clock by this much: 60 ms.
const STRAY: i64 = RATE * 6 / 100;
/// Blocks in a row that strayed before the line is put anew: one late callback is no lost sound.
const STRAYED: u32 = 5;
/// The most reference kept while nobody hears: 2 s.
const KEPT: usize = 2 * SAMPLE_RATE as usize;
/// Louder than this a sample of ours is a sound, about -60 dB.
const LOUD: u16 = 32;
/// Nothing was cancelled yet.
const NOTHING: i32 = i32::MIN;

/// What the port tells.
enum Told {
    /// A new capture: what the one before left is not its own.
    Begins,
    Heard {
        at: Instant,
        pcm: Vec<i16>,
    },
    Played {
        sound: u64,
        at: Instant,
        pcm: Vec<i16>,
    },
    Sounds(Instant, bool),
    /// Another microphone or other speakers.
    Devices,
}

/// The canceller of the computer's own voice, on a thread of its own: telling it never waits.
pub struct OwnEcho {
    to: mpsc::Sender<Told>,
    taken: Arc<AtomicI32>,
}

impl OwnEcho {
    /// `out` is given the microphone's sound, on the canceller's thread.
    pub fn new(out: impl Fn(Vec<i16>) + Send + 'static) -> std::io::Result<OwnEcho> {
        let (to, told) = mpsc::channel();
        let taken = Arc::new(AtomicI32::new(NOTHING));
        let mut line = Line::new(taken.clone(), || Box::new(SoftwareEcho::new()));
        std::thread::Builder::new().name("own-echo".into()).spawn(move || {
            for what in told {
                let pcm = line.told(what);
                if !pcm.is_empty() {
                    out(pcm);
                }
            }
        })?;
        Ok(OwnEcho { to, taken })
    }

    /// A capture begins.
    pub fn begins(&self) {
        let _ = self.to.send(Told::Begins);
    }

    /// The microphone's sound, 16 kHz mono; `at`: when its first sample was heard.
    pub fn heard(&self, at: Instant, pcm: Vec<i16>) {
        let _ = self.to.send(Told::Heard { at, pcm });
    }

    /// What the computer plays, 16 kHz mono; `at`: when its first sample leaves for the speakers. `sound` tells apart
    /// sounds that play side by side or one after another, each counted by its own samples.
    pub fn played(&self, sound: u64, at: Instant, pcm: Vec<i16>) {
        let _ = self.to.send(Told::Played { sound, at, pcm });
    }

    /// Something of ours plays now, or nothing does.
    pub fn sounds(&self, sounds: bool) {
        let _ = self.to.send(Told::Sounds(Instant::now(), sounds));
    }

    /// Another microphone or other speakers: whether they are headphones is found out anew.
    pub fn devices(&self) {
        let _ = self.to.send(Told::Devices);
    }

    /// By how much the microphone's sound became quieter over this answer, or over the last one, dB. None: nothing was
    /// taken out of it, no answer yet or headphones.
    pub fn taken(&self) -> Option<i32> {
        Some(self.taken.load(Ordering::Relaxed)).filter(|&taken| taken != NOTHING)
    }
}

/// A stretch of sound on the line: put there by the clock, counted by its samples after.
#[derive(Default)]
struct Place {
    next: Option<i64>,
    strayed: u32,
}

impl Place {
    /// Where a block of `len` samples begins, when the clock says `at`.
    fn take(&mut self, at: i64, len: usize) -> i64 {
        let strays = self.next.is_some_and(|next| (at - next).abs() > STRAY);
        self.strayed = if strays { self.strayed + 1 } else { 0 };
        let from = match self.next {
            Some(next) if self.strayed < STRAYED => next,
            _ => {
                self.strayed = 0;
                at
            }
        };
        self.next = Some(from + len as i64);
        from
    }
}

type Make = Box<dyn Fn() -> Box<dyn EchoCanceller> + Send>;

/// The two sounds on one line of samples, and the canceller between them.
struct Line {
    zero: Instant,
    make: Make,
    canceller: Option<Box<dyn EchoCanceller>>,
    seen: Seen,
    /// What plays, from `played_from` on, and each sound's place.
    played: VecDeque<i16>,
    played_from: i64,
    sounds: HashMap<u64, Place>,
    /// Just past our last loud sample.
    loud: i64,
    /// Something plays, or its reference may still come up to `till`; an answer goes on, with the pauses between its
    /// phrases and its tail.
    plays: bool,
    till: i64,
    answer: bool,
    /// The microphone's sound that waits, from `heard_from` on; its first `given` samples went out as they came.
    heard: Vec<i16>,
    heard_from: i64,
    place: Place,
    given: usize,
    /// What the microphone heard last while nothing sounded.
    before: VecDeque<i16>,
    /// A second of both, lined up, for `seen`.
    second: (Vec<i16>, Vec<i16>),
    /// The answer's power before and after.
    power: (f64, f64),
    taken: Arc<AtomicI32>,
}

impl Line {
    fn new(taken: Arc<AtomicI32>, make: impl Fn() -> Box<dyn EchoCanceller> + Send + 'static) -> Line {
        Line {
            zero: Instant::now(),
            make: Box::new(make),
            canceller: None,
            seen: Seen::default(),
            played: VecDeque::new(),
            played_from: 0,
            sounds: HashMap::new(),
            loud: i64::MIN / 2,
            plays: false,
            till: i64::MIN / 2,
            answer: false,
            heard: Vec::new(),
            heard_from: 0,
            place: Place::default(),
            given: 0,
            before: VecDeque::new(),
            second: (Vec::new(), Vec::new()),
            power: (0.0, 0.0),
            taken,
        }
    }

    /// A moment on the line.
    fn at(&self, moment: Instant) -> i64 {
        let samples = |time: Duration| (time.as_secs_f64() * RATE as f64).round() as i64;
        match moment.checked_duration_since(self.zero) {
            Some(after) => samples(after),
            None => -samples(self.zero.duration_since(moment)),
        }
    }

    /// What the microphone's sound is let out by it.
    fn told(&mut self, what: Told) -> Vec<i16> {
        match what {
            Told::Begins => {
                self.heard.clear();
                self.given = 0;
                self.before.clear();
                self.place = Place::default();
                return Vec::new();
            }
            Told::Heard { at, pcm } => {
                let from = self.place.take(self.at(at), pcm.len());
                self.heard_from = from - self.heard.len() as i64;
                self.heard.extend(pcm);
            }
            Told::Played { sound, at, pcm } => {
                let at = self.at(at) - HEAD;
                let from = self.sounds.entry(sound).or_default().take(at, pcm.len());
                self.plays_at(from, &pcm);
            }
            Told::Sounds(now, sounds) => {
                self.plays = sounds;
                self.till = self.at(now) + LATE;
            }
            Told::Devices => {
                self.seen = Seen::default();
                self.canceller = None;
            }
        }
        self.release()
    }

    /// Our sound laid on the line, over what plays there already.
    fn plays_at(&mut self, from: i64, pcm: &[i16]) {
        if self.played.is_empty() {
            self.played_from = from;
        }
        let late = (self.played_from - from).clamp(0, pcm.len() as i64) as usize;
        let start = (from + late as i64 - self.played_from) as usize;
        let end = start + pcm.len() - late;
        if self.played.len() < end {
            self.played.resize(end, 0);
        }
        for (n, &sample) in pcm.iter().enumerate().skip(late) {
            let slot = &mut self.played[start + n - late];
            *slot = slot.saturating_add(sample);
        }
        if let Some(last) = pcm.iter().rposition(|sample| sample.unsigned_abs() > LOUD) {
            self.loud = self.loud.max(from + last as i64 + 1);
        }
        let over = self.played.len().saturating_sub(KEPT + WAIT as usize);
        self.played.drain(..over);
        self.played_from += over as i64;
    }

    fn release(&mut self) -> Vec<i16> {
        let mut out = Vec::new();
        loop {
            // The reference is ahead of the sound by the head start, so our sound ends that much later here.
            let plays = self.plays || self.heard_from < self.till;
            let answer = plays || self.heard_from < self.loud + HEAD + TAIL;
            if answer != self.answer {
                self.turned(answer);
            }
            if !answer || self.seen.aside() {
                out.extend_from_slice(&self.heard[self.given..]);
                self.given = self.heard.len();
            }
            if !answer {
                self.heard_from += self.heard.len() as i64;
                self.before.extend(self.heard.drain(..));
                let over = self.before.len().saturating_sub(BEFORE);
                self.before.drain(..over);
                self.given = 0;
                break;
            }
            let frame = self.canceller.as_ref().map_or(160, |canceller| canceller.frame());
            let end = self.heard_from + frame as i64;
            let known = self.played_from + self.played.len() as i64;
            let waited = self.heard_from + self.heard.len() as i64 - end;
            if waited < 0 || (plays && known < end && waited < WAIT) {
                break;
            }
            self.frame(frame, &mut out);
        }
        // What the microphone has passed.
        let passed = (self.heard_from - self.played_from).clamp(0, self.played.len() as i64);
        self.played.drain(..passed as usize);
        self.played_from += passed;
        out
    }

    /// An answer begins, or is over.
    fn turned(&mut self, answer: bool) {
        self.answer = answer;
        self.second = (Vec::new(), Vec::new());
        if answer {
            self.power = (0.0, 0.0);
            self.taken.store(NOTHING, Ordering::Relaxed);
            // The next blocks are put by the clock.
            self.place = Place::default();
            self.sounds.clear();
            let mut before: Vec<i16> = self.before.drain(..).collect();
            let ahead = before.split_off(before.len().saturating_sub(HEAD as usize));
            self.heard_from -= ahead.len() as i64;
            self.given += ahead.len();
            self.heard.splice(..0, ahead);
            if !self.seen.aside() {
                let canceller = self.canceller.get_or_insert_with(|| (self.make)());
                let silence = vec![0; canceller.frame()];
                for frame in before.chunks_exact(silence.len()) {
                    canceller.reference(&silence);
                    canceller.cancel(&mut frame.to_vec());
                }
            }
        } else {
            self.seen.over();
        }
    }

    /// The microphone's next frame, with the reference of its moment.
    fn frame(&mut self, len: usize, out: &mut Vec<i16>) {
        let played: Vec<i16> = (self.heard_from..self.heard_from + len as i64)
            .map(|at| usize::try_from(at - self.played_from).ok().and_then(|at| self.played.get(at)).copied())
            .map(Option::unwrap_or_default)
            .collect();
        let mut frame: Vec<i16> = self.heard.drain(..len).collect();
        self.heard_from += len as i64;
        self.second.0.extend_from_slice(&played);
        self.second.1.extend_from_slice(&frame);
        if !self.seen.aside() {
            let canceller = self.canceller.get_or_insert_with(|| (self.make)());
            self.power.0 += power(&frame);
            canceller.reference(&played);
            canceller.cancel(&mut frame);
            self.power.1 += power(&frame);
            let taken = 10.0 * (self.power.0.max(1.0) / self.power.1.max(1.0)).log10();
            self.taken.store(taken.round() as i32, Ordering::Relaxed);
        }
        out.extend_from_slice(&frame[self.given.min(len)..]);
        self.given = self.given.saturating_sub(len);
        if self.second.0.len() >= LOOKED {
            self.seen.second(&self.second.0, &self.second.1);
            self.second.0.clear();
            self.second.1.clear();
        }
    }
}

fn power(sound: &[i16]) -> f64 {
    sound.iter().map(|&sample| f64::from(sample) * f64::from(sample)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise from a seed, `loud` at its loudest.
    fn noise(seed: u64, len: usize, loud: f64) -> Vec<i16> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (((state >> 40) as f64 / f64::from(1 << 23) - 1.0) * loud) as i16
            })
            .collect()
    }

    /// Something like speech: noise in syllables, with the stops between them.
    fn speech(seed: u64, len: usize) -> Vec<i16> {
        let mut before = 0.0;
        noise(seed, len, 16_000.0)
            .iter()
            .enumerate()
            .map(|(at, &sample)| {
                before = 0.7 * before + 0.3 * f64::from(sample);
                let syllable = (at as f64 / f64::from(SAMPLE_RATE) * 4.0 * std::f64::consts::PI).sin().max(0.0);
                let word = if at / 1600 % 9 == 8 { 0.0 } else { 1.0 };
                (before * syllable * word) as i16
            })
            .collect()
    }

    /// What a microphone hears of it: late by `delay` samples, through a room's few reflections, over its noise.
    fn room(played: &[i16], delay: usize, share: f64) -> Vec<i16> {
        let mut heard: Vec<f64> = noise(7, played.len(), 12.0).iter().map(|&n| f64::from(n)).collect();
        for (after, part) in [(0, 1.0), (37, -0.5), (160, 0.3), (700, 0.12), (1500, 0.05)] {
            for at in delay + after..heard.len() {
                heard[at] += f64::from(played[at - delay - after]) * share * part;
            }
        }
        heard.iter().map(|&sample| sample.clamp(-32768.0, 32767.0) as i16).collect()
    }

    fn line() -> Line {
        Line::new(Arc::new(AtomicI32::new(NOTHING)), || Box::new(SoftwareEcho::new()))
    }

    fn moment(line: &Line, at: usize) -> Instant {
        line.zero + Duration::from_secs(1) + Duration::from_secs_f64(at as f64 / f64::from(SAMPLE_RATE))
    }

    /// An answer: what is played and heard told in blocks as a Mac's taps give them, the reference's block after the
    /// microphone's. What comes out, and the most samples that waited.
    fn answer(line: &mut Line, from: usize, played: &[i16], heard: &[i16]) -> (Vec<i16>, usize) {
        let (mut out, mut most) = (line.told(Told::Sounds(moment(line, from), true)), 0);
        for (n, (ours, theirs)) in played.chunks(1600).zip(heard.chunks(1600)).enumerate() {
            // The clock's own unevenness: a few milliseconds.
            let at = from + n * 1600 + [0, 40, 13, 70][n % 4];
            let at = moment(line, at);
            out.extend(line.told(Told::Heard { at, pcm: theirs.to_vec() }));
            most = most.max(line.heard.len());
            out.extend(line.told(Told::Played { sound: 0, at, pcm: ours.to_vec() }));
        }
        out.extend(line.told(Told::Sounds(moment(line, from + played.len()), false)));
        (out, most)
    }

    fn level(sound: &[i16]) -> f64 {
        10.0 * (power(sound) / sound.len() as f64).max(1e-3).log10()
    }

    #[test]
    fn our_own_voice_is_taken_out_and_no_sample_is_lost() {
        let played = speech(1, 16_000 * 8);
        let heard = room(&played, 900, 0.2);
        let mut line = line();
        let (mut out, most) = answer(&mut line, 0, &played, &heard);
        let quiet = noise(9, 32_000, 12.0);
        out.extend(line.told(Told::Heard { at: moment(&line, heard.len()), pcm: quiet.clone() }));
        out.extend(line.told(Told::Heard { at: moment(&line, heard.len() + 32_000), pcm: quiet }));
        assert_eq!(out.len(), heard.len() + 64_000, "every sample once");
        let taken = level(&heard[48_000..]) - level(&out[48_000..heard.len()]);
        assert!(taken > 15.0, "{taken:.1} dB");
        assert!(line.taken.load(Ordering::Relaxed) > 5);
        assert!(!line.seen.aside(), "speakers, not headphones");
        assert!(most <= 1600 * 3, "waited for {most} samples");
    }

    #[test]
    fn while_nothing_sounds_the_microphone_goes_on_at_once_as_it_is() {
        let mut line = line();
        let heard = speech(3, 5_000);
        for (n, block) in heard.chunks(441).enumerate() {
            let at = moment(&line, n * 441);
            assert_eq!(line.told(Told::Heard { at, pcm: block.to_vec() }), block);
            // A Mac's mixer gives its silence all along.
            assert!(line.told(Told::Played { sound: 0, at, pcm: vec![0; 441] }).is_empty());
        }
        assert!(line.canceller.is_none());
    }

    #[test]
    fn in_headphones_it_stands_aside_until_an_echo_is_heard() {
        let played = speech(1, 16_000 * 6);
        let mut line = line();
        let silent = noise(5, played.len(), 40.0);
        answer(&mut line, 0, &played, &silent);
        line.told(Told::Heard { at: moment(&line, played.len()), pcm: silent[..32_000].to_vec() });
        assert!(line.seen.aside(), "an answer with no echo in it");

        let from = played.len() + 32_000;
        let theirs = speech(11, played.len());
        let (out, _) = answer(&mut line, from, &played, &theirs);
        assert_eq!(out, theirs, "as it came");
        line.told(Told::Heard { at: moment(&line, from + played.len()), pcm: silent[..32_000].to_vec() });

        // The headphones are off: the speakers are heard, and the canceller is back within the answer.
        let from = from + played.len() + 32_000;
        let heard = room(&played, 900, 0.2);
        let (mut out, _) = answer(&mut line, from, &played, &heard);
        assert!(!line.seen.aside());
        // The microphone goes on after the answer, and what waited for its last reference is out.
        out.extend(line.told(Told::Heard { at: moment(&line, from + played.len()), pcm: silent[..16_000].to_vec() }));
        assert_eq!(out.len(), heard.len() + 16_000, "every sample once");
        out.truncate(heard.len());
        let taken = level(&heard[64_000..]) - level(&out[64_000..]);
        assert!(taken > 12.0, "{taken:.1} dB");
    }

    #[test]
    fn a_person_over_the_answer_does_not_make_headphones_of_the_speakers() {
        let played = speech(1, 16_000 * 8);
        let mut heard = room(&played, 900, 0.2);
        for (sample, theirs) in heard.iter_mut().zip(speech(23, 16_000 * 8)) {
            *sample = sample.saturating_add(theirs / 2);
        }
        let mut line = line();
        answer(&mut line, 0, &played, &heard);
        line.told(Told::Heard { at: moment(&line, heard.len()), pcm: vec![0; 32_000] });
        assert!(!line.seen.aside());
    }

    #[test]
    fn the_first_moment_of_an_answer_has_its_reference() {
        let mut line = line();
        line.told(Told::Heard { at: moment(&line, 0), pcm: vec![1; 8000] });
        line.told(Told::Sounds(moment(&line, 8000), true));
        line.told(Told::Played { sound: 0, at: moment(&line, 8000), pcm: vec![1000; 1600] });
        assert_eq!((line.heard_from, line.heard.len(), line.given), (line.played_from, 0, 0), "all of it was used");
        let out = line.told(Told::Heard { at: moment(&line, 8000), pcm: vec![1; 1600] });
        assert!(out.is_empty(), "the reference of this moment is not known yet");
        assert_eq!(line.heard.len(), 1600);
    }

    #[test]
    fn a_reference_that_never_comes_does_not_hold_the_microphone() {
        let mut line = line();
        line.told(Told::Sounds(moment(&line, 0), true));
        let mut out = 0;
        for n in 0..20 {
            out += line.told(Told::Heard { at: moment(&line, n * 1600), pcm: vec![5; 1600] }).len();
        }
        assert_eq!(out, 20 * 1600 - WAIT as usize);
        // Nothing plays any more, and the last of it may still be told: the wait goes on for so long, and then it is over.
        out += line.told(Told::Sounds(moment(&line, 20 * 1600), false)).len();
        out += line.told(Told::Heard { at: moment(&line, 20 * 1600), pcm: vec![5; LATE as usize] }).len();
        assert_eq!(out, 20 * 1600 + LATE as usize - WAIT as usize);
        let from = 20 * 1600 + LATE as usize;
        out += line.told(Told::Heard { at: moment(&line, from), pcm: vec![5; WAIT as usize] }).len();
        assert_eq!(out, from + WAIT as usize, "every sample once");
        out += line.told(Told::Heard { at: moment(&line, from + WAIT as usize), pcm: vec![5; 441] }).len();
        assert_eq!(out, from + WAIT as usize + 441, "at once again");
    }

    #[test]
    fn sounds_side_by_side_lie_over_each_other_each_at_its_own_moment() {
        let mut line = line();
        line.told(Told::Sounds(moment(&line, 0), true));
        line.told(Told::Played { sound: 1, at: moment(&line, 0), pcm: vec![100; 320] });
        line.told(Told::Played { sound: 2, at: moment(&line, 160), pcm: vec![10; 320] });
        line.told(Told::Played { sound: 1, at: moment(&line, 325), pcm: vec![100; 160] });
        let laid: Vec<i16> = line.played.iter().copied().collect();
        assert_eq!(laid, [vec![100; 160], vec![110; 320]].concat(), "the first is counted by its samples");
    }

    #[test]
    fn a_line_is_put_anew_only_when_it_strays_for_good() {
        let mut place = Place::default();
        assert_eq!(place.take(1000, 100), 1000);
        assert_eq!(place.take(1400, 100), 1100, "a late callback");
        assert_eq!(place.take(5000, 100), 1200, "a very late one");
        assert_eq!(place.take(1300, 100), 1300);
        for n in 1..STRAYED as i64 {
            assert_eq!(place.take(5000 + n * 100, 100), 1300 + n * 100);
        }
        assert_eq!(place.take(5500, 100), 5500, "the device lost its sound");
    }

    #[test]
    fn the_thread_gives_the_sound_out() {
        let (sender, receiver) = mpsc::channel();
        let echo = OwnEcho::new(move |pcm| sender.send(pcm).unwrap_or_default()).expect("a thread");
        echo.begins();
        echo.heard(Instant::now(), vec![3; 480]);
        assert_eq!(receiver.recv_timeout(Duration::from_secs(5)).expect("the sound"), vec![3; 480]);
        assert_eq!(echo.taken(), None);
    }
}
