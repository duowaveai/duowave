//! Any rate to 16 kHz: a polyphase windowed-sinc filter (Kaiser window), written here rather than taken from a crate.
//! rubato is not in the tree (and brings an FFT library by default), and its output trails the input by a delay that
//! every frame time would have to take off. This one is a few dozen lines, has no dependency, and places its output
//! exactly: output sample `k` is the input's band-limited value at the moment `k / 16 000` s after the input's first
//! sample, so the frame times of [`crate::tracks`] need no correction for the filter. The price is a look-ahead: an
//! output sample comes out once the input reaches half the filter past it (2.5 ms at 48 kHz).
//!
//! The filter is flat to 7/8 of the lower Nyquist frequency and 80 dB down from it on: going down to 16 kHz, nothing
//! above 8 kHz folds back into speech, and 0–7 kHz passes untouched; coming up from 8 kHz, the images above 4 kHz are
//! gone. A rate that is a ratio of small numbers to 16 kHz (every common one: 48 and 44.1 kHz, 96, 24, 22.05, 8 kHz…)
//! gets one exact filter per position; any other gets 256 positions, each output rounded to the nearest (at most
//! 1/512 of an input sample off).

use std::f64::consts::PI;

use crate::tracks::SAMPLE_RATE;

/// How far down the filter pushes what would fold over or mirror: 80 dB, below any microphone's own noise.
const ATTENUATION_DB: f64 = 80.0;
/// The passband ends at this share of the lower Nyquist frequency; the stopband begins at the frequency itself.
const PASSBAND: f64 = 0.875;
/// Exact positions up to this many (44.1 kHz needs 160, 11.025 kHz 640).
const EXACT_PHASES: u64 = 1024;
/// The positions an odd rate is rounded to.
const ROUNDED_PHASES: u64 = 256;

/// One input stream brought to [`SAMPLE_RATE`]. Feed it the stream's samples as they come ([`Resampler::push`]); the
/// output is the same however the input is cut into pieces.
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Output samples per `down` input samples: 16 000 / gcd and rate / gcd.
    up: u64,
    down: u64,
    /// Input samples on each side of an output sample that the filter reads; zero: the input is already 16 kHz.
    half: usize,
    /// Filters in the table: `up`, or [`ROUNDED_PHASES`] for an odd rate.
    phases: u64,
    /// `phases` filters of `2 · half` taps each; filter `p` places the output `p / phases` of an input sample after
    /// an input sample.
    table: Vec<f32>,
    /// The input samples still needed, from absolute index `first` on.
    history: Vec<f32>,
    first: i64,
    /// Input samples so far.
    taken: u64,
    /// The next output sample's index.
    next: u64,
}

impl Resampler {
    /// A resampler for a stream at `rate` samples a second; None for a rate of zero.
    pub fn new(rate: u32) -> Option<Resampler> {
        if rate == 0 {
            return None;
        }
        let target = u64::from(SAMPLE_RATE);
        let divisor = gcd(u64::from(rate), target);
        let (up, down) = (target / divisor, u64::from(rate) / divisor);
        let mut resampler = Resampler {
            up,
            down,
            half: 0,
            phases: 1,
            table: Vec::new(),
            history: Vec::new(),
            first: 0,
            taken: 0,
            next: 0,
        };
        if rate == SAMPLE_RATE {
            return Some(resampler);
        }

        // In cycles per input sample: where the stopband begins, the cutoff in the middle of the transition.
        let stop = f64::from(rate.min(SAMPLE_RATE)) / 2.0 / f64::from(rate);
        let width = stop * (1.0 - PASSBAND);
        let cutoff = stop - width / 2.0;
        // Kaiser's estimates of the length and the window's shape for the attenuation.
        let length = (ATTENUATION_DB - 8.0) / (2.285 * 2.0 * PI * width);
        let half = (length / 2.0).ceil() as usize;
        let beta = 0.1102 * (ATTENUATION_DB - 8.7);
        let phases = if up <= EXACT_PHASES { up } else { ROUNDED_PHASES };

        let taps = 2 * half;
        let window_scale = bessel_i0(beta);
        let mut table = Vec::with_capacity(phases as usize * taps);
        let mut filter = vec![0.0f64; taps];
        for phase in 0..phases {
            let fraction = phase as f64 / phases as f64;
            for (tap, value) in filter.iter_mut().enumerate() {
                // How far before the output the tap's input sample lies (negative: after it).
                let distance = (half as f64 - 1.0 - tap as f64) + fraction;
                let x = distance / half as f64;
                let window = if x.abs() <= 1.0 { bessel_i0(beta * (1.0 - x * x).sqrt()) / window_scale } else { 0.0 };
                *value = 2.0 * cutoff * sinc(2.0 * cutoff * distance) * window;
            }
            // Every position passes a constant at exactly its level: no faint tone at the rate the positions repeat.
            let sum: f64 = filter.iter().sum();
            table.extend(filter.iter().map(|value| (value / sum) as f32));
        }

        resampler.half = half;
        resampler.phases = phases;
        resampler.table = table;
        // The samples before the first are silence: the first output is read from them and the first inputs.
        resampler.history = vec![0.0; half - 1];
        resampler.first = 1 - half as i64;
        Some(resampler)
    }

    /// The next input samples; the output they complete is appended to `out`.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.taken += input.len() as u64;
        if self.half == 0 {
            out.extend_from_slice(input);
            self.next += input.len() as u64;
            return;
        }
        self.history.extend_from_slice(input);
        self.run(None, out);
    }

    /// The end of the stream: the output still owed for the last input samples (read against silence after them) is
    /// appended to `out`. Pushed `n` samples at rate `r` come out as exactly ⌈n · 16 000 / r⌉ in all.
    pub fn finish(mut self, out: &mut Vec<f32>) {
        if self.half == 0 {
            return;
        }
        let end = (self.taken * self.up).div_ceil(self.down);
        self.history.extend(std::iter::repeat_n(0.0, self.half + 1));
        self.run(Some(end), out);
    }

    /// Every output sample whose input is all here (and below `end`, when given).
    fn run(&mut self, end: Option<u64>, out: &mut Vec<f32>) {
        let taps = 2 * self.half;
        let available = self.first + self.history.len() as i64;
        while end.is_none_or(|end| self.next < end) {
            // The output's place in input samples: `index` and `remainder / up` after it.
            let place = self.next * self.down;
            let mut index = (place / self.up) as i64;
            let remainder = place % self.up;
            let phase = if self.phases == self.up {
                remainder
            } else {
                let rounded = (remainder * self.phases + self.up / 2) / self.up;
                if rounded == self.phases {
                    index += 1;
                    0
                } else {
                    rounded
                }
            };
            if index + self.half as i64 >= available {
                break;
            }
            let start = (index + 1 - self.half as i64 - self.first) as usize;
            let filter = &self.table[phase as usize * taps..(phase as usize + 1) * taps];
            out.push(dot(filter, &self.history[start..start + taps]));
            self.next += 1;
        }
        // What no later output reads goes.
        let needed = (self.next * self.down / self.up) as i64 + 1 - self.half as i64;
        let spent = (needed - self.first).clamp(0, self.history.len() as i64) as usize;
        self.history.drain(..spent);
        self.first += spent as i64;
    }
}

/// The filter's sum over its taps, in eight lanes the compiler can keep in vector registers.
fn dot(filter: &[f32], samples: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 8];
    let (filter_chunks, filter_tail) = filter.as_chunks::<8>();
    let (sample_chunks, sample_tail) = samples.as_chunks::<8>();
    for (taps, values) in filter_chunks.iter().zip(sample_chunks) {
        for ((lane, tap), value) in lanes.iter_mut().zip(taps).zip(values) {
            *lane += tap * value;
        }
    }
    let tail: f32 = filter_tail.iter().zip(sample_tail).map(|(tap, value)| tap * value).sum();
    lanes.iter().sum::<f32>() + tail
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The modified Bessel function of the first kind, order zero, by its series: the Kaiser window's shape.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    loop {
        let factor = x / (2.0 * k);
        term *= factor * factor;
        sum += term;
        if term < sum * 1e-17 {
            return sum;
        }
        k += 1.0;
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, frequency: f64, amplitude: f64, seconds: f64) -> Vec<f32> {
        let count = (f64::from(rate) * seconds).round() as usize;
        (0..count).map(|n| (amplitude * (2.0 * PI * frequency * n as f64 / f64::from(rate)).sin()) as f32).collect()
    }

    /// The whole input through a resampler, cut into pieces of every size from 1 to 2000 samples.
    fn resampled(rate: u32, input: &[f32]) -> Vec<f32> {
        let mut resampler = Resampler::new(rate).unwrap();
        let mut out = Vec::new();
        let mut seed = 5u64;
        let mut rest = input;
        while !rest.is_empty() {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let size = ((seed >> 33) % 2000 + 1).min(rest.len() as u64) as usize;
            resampler.push(&rest[..size], &mut out);
            rest = &rest[size..];
        }
        resampler.finish(&mut out);
        out
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    /// The largest difference from the ideal 16 kHz sine, between the first and the last 20 ms (the filter reads
    /// silence before and after the input there), and the ratio of the levels.
    fn against_ideal(out: &[f32], frequency: f64, amplitude: f64) -> (f64, f64) {
        let ideal: Vec<f32> = (0..out.len())
            .map(|k| (amplitude * (2.0 * PI * frequency * k as f64 / f64::from(SAMPLE_RATE)).sin()) as f32)
            .collect();
        let inner = 320..out.len() - 320;
        let error = inner.clone().map(|k| f64::from((out[k] - ideal[k]).abs())).fold(0.0, f64::max);
        (error, rms(&out[inner.clone()]) / rms(&ideal[inner]))
    }

    fn zero_crossings(samples: &[f32]) -> usize {
        samples.windows(2).filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0)).count()
    }

    #[test]
    fn a_1_khz_sine_at_48_and_44_1_khz_comes_out_at_16_khz_unchanged() {
        for rate in [48_000, 44_100] {
            let out = resampled(rate, &sine(rate, 1000.0, 0.5, 1.0));
            assert_eq!(out.len(), 16_000, "{rate} Hz: one second is 16 000 samples");
            let (error, level) = against_ideal(&out, 1000.0, 0.5);
            eprintln!("{rate} Hz → 16 kHz: largest error {error:.2e} of full scale, level ×{level:.6}");
            assert!(error < 1e-4, "{rate} Hz: the same sine, at the same moments: off by {error}");
            assert!((level - 1.0).abs() < 1e-3, "{rate} Hz: the same level: ×{level}");
            // 0.96 s of 1 kHz between the edges: 960 periods, two crossings each.
            let crossings = zero_crossings(&out[320..16_000 - 320]);
            assert!((1918..=1922).contains(&crossings), "{rate} Hz: still 1 kHz: {crossings} zero crossings");
        }
    }

    #[test]
    fn other_rates_up_and_down_keep_the_sine() {
        // 96 and 24 kHz (some Macs' AirPods), 8 kHz up (a Bluetooth headset), 22.05 kHz, and an odd rate that gets
        // rounded positions.
        for (rate, limit) in [(96_000, 1e-4), (24_000, 1e-4), (8_000, 1e-4), (22_050, 1e-4), (44_056, 5e-4)] {
            let out = resampled(rate, &sine(rate, 1000.0, 0.5, 1.0));
            assert_eq!(out.len(), 16_000, "{rate} Hz: one second is 16 000 samples");
            let (error, level) = against_ideal(&out, 1000.0, 0.5);
            eprintln!("{rate} Hz → 16 kHz: largest error {error:.2e}, level ×{level:.6}");
            assert!(error < limit && (level - 1.0).abs() < 2e-3, "{rate} Hz: off by {error}, level ×{level}");
        }
    }

    #[test]
    fn what_cannot_be_heard_at_16_khz_does_not_fold_back() {
        let input = sine(48_000, 12_000.0, 0.5, 1.0);
        let out = resampled(48_000, &input);
        let suppressed = rms(&out[320..out.len() - 320]) / rms(&input);
        eprintln!("12 kHz at 48 kHz → 16 kHz: {:.1} dB", 20.0 * suppressed.log10());
        assert!(suppressed < 1e-4, "a 12 kHz tone would fold to 4 kHz: it is 80 dB down instead ({suppressed})");
    }

    #[test]
    fn pieces_join_without_a_click() {
        let input = sine(44_100, 1000.0, 0.9, 2.0);
        let mut whole = Vec::new();
        let mut resampler = Resampler::new(44_100).unwrap();
        resampler.push(&input, &mut whole);
        resampler.finish(&mut whole);
        assert_eq!(resampled(44_100, &input), whole, "cut anywhere, the output is the same to the bit");
        // A 1 kHz sine at 16 kHz moves at most 2π · 1000 / 16 000 = π/8 of its amplitude from one sample to the next.
        let largest_step =
            whole[320..whole.len() - 320].windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        let most = 0.9 * std::f32::consts::FRAC_PI_8;
        assert!(largest_step < most + 1e-3, "no jump between samples: {largest_step}, at most {most}");
    }

    #[test]
    fn sixteen_khz_passes_through_and_the_output_keeps_up() {
        let input = sine(16_000, 440.0, 0.3, 0.1);
        assert_eq!(resampled(16_000, &input), input);
        assert!(Resampler::new(0).is_none());

        // Streaming at 48 kHz, the output trails the input by half the filter only.
        let mut resampler = Resampler::new(48_000).unwrap();
        let mut out = Vec::new();
        resampler.push(&vec![0.0; 4800], &mut out);
        assert!((1550..=1600).contains(&out.len()), "100 ms in, {} samples out", out.len());
    }
}
