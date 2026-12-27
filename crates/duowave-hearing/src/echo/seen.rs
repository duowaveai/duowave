//! Whether our own sound reaches the microphone loud enough to be heard there. Loudness alone does not tell it: a USB
//! microphone may hear a loudspeaker only 5 dB over the room, and a person who speaks at once in headphones is louder than
//! any echo (the owner's check of 26.12, docs/plans/echo-canceller.md). So our sound itself is looked for in what is
//! heard, a second at a time: an echo stands at one place all along, and chance does not.

use crate::SAMPLE_RATE;

/// A second at a time.
pub const LOOKED: usize = SAMPLE_RATE as usize;
/// The echo is looked for this far after its reference.
const FARTHEST: usize = LOOKED * 6 / 10;
/// Ours is loud enough in this second to leave an echo.
const SPOKEN_DB: f64 = -40.0;
/// The place stands out from the others at least this many times. On the owner's recordings chance gave 8 at the most.
const CLEAR: f64 = 8.0;
/// An echo this far under the room is not heard. On the owner's recordings 21 to 36 seconds of 36 pass it with a
/// loudspeaker, and none in headphones: their faint leak was 21 dB under the room at its loudest.
const UNDER_ROOM_DB: f64 = 18.0;
/// Two seconds agree when their places are this close, in samples: 3 ms.
const SAME: usize = SAMPLE_RATE as usize * 3 / 1000;
/// Our speech this many seconds with no echo found: there is none.
const ENOUGH: usize = 3;

/// The level of a sound, dB of full scale.
fn level(sound: &[i16]) -> f64 {
    let sum: f64 = sound.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    10.0 * (sum / sound.len().max(1) as f64 / (32768.0 * 32768.0)).max(1e-12).log10()
}

/// Where in what is heard the played sound begins, in samples, and how far that place stands out from the others: the two
/// compared by phase alone (GCC-PHAT, 200 to 4000 Hz), so that an echo much quieter than a voice over it still shows.
pub fn found(played: &[i16], heard: &[i16]) -> (usize, f64) {
    let len = (played.len().max(heard.len()) * 2).next_power_of_two();
    let spectrum = |sound: &[i16]| {
        let mut bins = vec![(0.0f32, 0.0f32); len];
        for (bin, &sample) in bins.iter_mut().zip(sound) {
            bin.0 = f32::from(sample) / 32768.0;
        }
        fourier(&mut bins);
        bins
    };
    let (played, heard) = (spectrum(played), spectrum(heard));
    let mut both: Vec<(f32, f32)> = (0..len)
        .map(|bin| {
            let hertz = bin.min(len - bin) * SAMPLE_RATE as usize / len;
            if !(200..4000).contains(&hertz) {
                return (0.0, 0.0);
            }
            let ((a, b), (c, d)) = (heard[bin], played[bin]);
            let (re, im) = (a * c + b * d, b * c - a * d);
            let size = re.hypot(im).max(1e-20);
            // Conjugated: the transform there and the one back differ by the sign alone.
            (re / size, -im / size)
        })
        .collect();
    fourier(&mut both);
    let alike = &both[..FARTHEST.min(len)];
    let rest = (alike.iter().map(|(re, _)| f64::from(re * re)).sum::<f64>() / alike.len() as f64).sqrt().max(1e-20);
    let (at, most) = alike.iter().map(|(re, _)| f64::from(re.abs())).enumerate().fold((0, 0.0), |best, next| {
        if next.1 > best.1 {
            next
        } else {
            best
        }
    });
    (at, most / rest)
}

/// The Fourier transform in place, of a power of two.
fn fourier(bins: &mut [(f32, f32)]) {
    let len = bins.len();
    let bits = len.trailing_zeros();
    for at in 0..len {
        let to = at.reverse_bits() >> (usize::BITS - bits);
        if at < to {
            bins.swap(at, to);
        }
    }
    let turns: Vec<(f32, f32)> = (0..len / 2)
        .map(|k| {
            let (sin, cos) = (-2.0 * std::f64::consts::PI * k as f64 / len as f64).sin_cos();
            (cos as f32, sin as f32)
        })
        .collect();
    let mut half = 1;
    while half < len {
        let step = len / (2 * half);
        for block in bins.chunks_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let (cos, sin) = turns[k * step];
                let turned = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                *b = (a.0 - turned.0, a.1 - turned.1);
                *a = (a.0 + turned.0, a.1 + turned.1);
            }
        }
        half *= 2;
    }
}

/// How loud the echo standing at a place is, dB of full scale: the share of what is heard that follows what is played.
fn echo_level(played: &[i16], heard: &[i16], at: usize) -> f64 {
    let (mut both, mut ours, mut theirs) = (0.0f64, 0.0f64, 0.0f64);
    for (&p, &h) in played.iter().zip(&heard[at..]) {
        let (p, h) = (f64::from(p), f64::from(h));
        both += p * h;
        ours += p * p;
        theirs += h * h;
    }
    let share = both * both / (ours * theirs).max(1e-9);
    level(&heard[at..]) + 10.0 * share.max(1e-12).log10()
}

/// The room's own level in a second: its quiet tenth, by pieces of 20 ms.
fn room(heard: &[i16]) -> f64 {
    let mut levels: Vec<f64> = heard.chunks(SAMPLE_RATE as usize / 50).map(level).collect();
    levels.sort_by(f64::total_cmp);
    levels.get(levels.len() / 10).copied().unwrap_or(-120.0)
}

/// Is there an echo with these loudspeakers? Asked second by second while an answer sounds.
#[derive(Debug, Default)]
pub struct Seen {
    /// Our seconds of this answer, and the places where they were heard.
    spoken: usize,
    places: Vec<usize>,
    /// The quietest the room was in this answer, dB.
    room: Option<f64>,
    /// An echo was heard with these loudspeakers, and the answers since without one.
    known: bool,
    without: u32,
    /// None is heard: the canceller stands aside.
    aside: bool,
}

impl Seen {
    pub fn aside(&self) -> bool {
        self.aside
    }

    /// A second of what was played and what was heard, lined up.
    pub fn second(&mut self, played: &[i16], heard: &[i16]) {
        let quiet = room(heard);
        let room = self.room.map_or(quiet, |was| was.min(quiet));
        self.room = Some(room);
        if level(played) < SPOKEN_DB {
            return;
        }
        self.spoken += 1;
        let (at, clear) = found(played, heard);
        if clear < CLEAR || echo_level(played, heard, at) < room - UNDER_ROOM_DB {
            return;
        }
        if self.places.iter().any(|&place| place.abs_diff(at) <= SAME) {
            (self.known, self.without, self.aside) = (true, 0, false);
        }
        self.places.push(at);
    }

    /// The answer is over. With no echo in it the next one is heard as it is; where one was heard before, a person may have
    /// spoken over the whole answer, so two in a row are asked for.
    pub fn over(&mut self) {
        let heard = self
            .places
            .iter()
            .enumerate()
            .any(|(n, place)| self.places[..n].iter().any(|before| before.abs_diff(*place) <= SAME));
        if self.spoken >= ENOUGH && !heard {
            self.without += 1;
            self.aside |= self.without >= if self.known { 2 } else { 1 };
        }
        (self.spoken, self.room) = (0, None);
        self.places.clear();
    }
}
