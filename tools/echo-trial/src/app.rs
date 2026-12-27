//! What the app would do with the sound: when it pauses its own answer, and what it makes of the words
//! (crates/duowave-ears/src/channel at 068c75701). The judges are the app's own; the channel's few lines around them
//! are written again here, as the channel does not build without the gateway's floor.

use std::path::Path;

use duowave_hearing::vad::silero_vad::SileroVadEngine;
use duowave_hearing::vad::vad_engine::VadEngine;
use duowave_sense::sense::{self, act};

use crate::cancel::RATE;
use crate::sound::{db, power};

/// A window of the channel's ear.
const WINDOW: usize = RATE / 50;
/// The first second over our own speech is not listened to.
const DEAF: usize = RATE;
/// A window of Silero.
const SILERO: usize = 512;

/// When speech over the answer pauses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// As it is now: half a second after the first window 12 dB over the noise.
    Now,
    /// That, and Silero finds speech in at least half of a half second.
    Silero,
}

impl Rule {
    pub fn name(self) -> &'static str {
        match self {
            Rule::Now => "as now",
            Rule::Silero => "with Silero",
        }
    }
}

/// Silero's chance of speech in each of its windows.
pub fn chances(sound: &[f32]) -> Vec<f32> {
    let model = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/silero_vad.onnx");
    let engine = SileroVadEngine::load(&model).expect("Silero loads");
    let mut stream = engine.create_stream();
    sound.chunks_exact(SILERO).map(|window| stream.probability(window).expect("Silero runs") as f32).collect()
}

/// Where listening begun at `from` pauses the answer, if it does before `to`.
pub fn pause(sound: &[f32], chances: &[f32], from: usize, to: usize, rule: Rule) -> Option<usize> {
    let half = RATE / 2;
    let levels: Vec<f64> = sound[(from + DEAF).min(to)..to].chunks_exact(WINDOW).map(|w| db(power(w))).collect();
    let noise = levels.get(..8)?.iter().sum::<f64>() / 8.0;
    let edge = (noise + 12.0).max(-55.0);
    let first = from + DEAF + levels.iter().position(|&level| level > edge)? * WINDOW;
    let at = match rule {
        Rule::Now => first + half,
        Rule::Silero => (first + half..to).step_by(WINDOW).find(|&at| {
            let speech = chances[(at - half) / SILERO..at / SILERO].iter().filter(|&&chance| chance > 0.5).count();
            speech * SILERO * 2 >= half
        })?,
    };
    (at < to).then_some(at)
}

/// The pieces the ear sends to be recognized while the answer goes on, unpaused: from the first loud window to a pause of
/// 0.4 s, and with each how much of a voice was in it ([`voiced`]). The ear listens on after each at once, by the room's noise
/// as it was measured first.
pub fn pieces(sound: &[f32], chances: &[f32], from: usize, to: usize) -> Vec<(usize, usize, usize)> {
    let begin = from + DEAF;
    let levels: Vec<f64> = sound[begin.min(to)..to].chunks_exact(WINDOW).map(|w| db(power(w))).collect();
    let Some(first) = levels.get(..8) else { return Vec::new() };
    let edge = (first.iter().sum::<f64>() / 8.0 + 12.0).max(-55.0);
    let (mut told, mut began, mut last) = (Vec::new(), None, 0);
    for (at, &level) in levels.iter().enumerate() {
        if level > edge {
            began.get_or_insert(at);
            last = at;
        }
        if let Some(start) = began.filter(|_| at - last >= 20) {
            let (start, end) = (begin + start * WINDOW, begin + at * WINDOW);
            told.push((start, end, voiced(chances, start, end)));
            began = None;
        }
    }
    told
}

/// The most windows of Silero with speech in any half a second of a stretch, of its 16: the pause asks for 8.
pub fn voiced(chances: &[f32], from: usize, to: usize) -> usize {
    let part = &chances[from / SILERO..(to / SILERO).min(chances.len())];
    let speech = |half: &[f32]| half.iter().filter(|&&chance| chance > 0.5).count();
    part.windows(16.min(part.len()).max(1)).map(speech).max().unwrap_or(0)
}

/// The words over the answer ask it to stop or to wait: looked for before our own echo (2a50b5d0e).
pub fn hushes(text: &str) -> bool {
    sense::home().hush(text, Some("ru"), &[]).is_some()
}

/// What the app makes of words heard over its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No words, our own, or a nod: the answer goes on.
    GoesOn,
    /// «Stop» or any other words: the answer is cut.
    Cut,
}

pub fn verdict(text: &str, ours: &str) -> Verdict {
    let words = sense::words::household();
    let heard = words.split(text);
    let ours = words.split(ours);
    if heard.is_empty() || heard.iter().filter(|word| ours.contains(word)).count() * 2 >= heard.len() {
        return Verdict::GoesOn;
    }
    let moment = act::Moment { speaking: true, ..act::Moment::default() };
    let (_, answer) = sense::home().act(text, Some("ru"), &moment, false);
    match act::read(&answer, &moment) {
        act::Choice::Do(act::Act::Empty | act::Act::Nod, _) => Verdict::GoesOn,
        _ => Verdict::Cut,
    }
}
