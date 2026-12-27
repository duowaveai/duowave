//! Sound as samples: files, levels, the made echo.

use std::path::Path;

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use crate::cancel::{FRAME, RATE};

/// A 16 kHz mono file, −1…1.
pub fn read(path: &Path) -> Vec<f32> {
    let mut file = hound::WavReader::open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let spec = file.spec();
    assert_eq!((spec.sample_rate as usize, spec.channels), (RATE, 1), "{}: 16 kHz mono is wanted", path.display());
    file.samples::<i16>().map(|sample| f32::from(sample.expect("a sample")) / 32768.0).collect()
}

pub fn write(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut file = hound::WavWriter::create(path, spec).expect("the file opens");
    for &sample in samples {
        file.write_sample(to_i16(sample)).expect("the file takes a sample");
    }
    file.finalize().expect("the file closes");
}

pub fn to_i16(sample: f32) -> i16 {
    (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

pub fn power(samples: &[f32]) -> f64 {
    samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / samples.len().max(1) as f64
}

pub fn db(power: f64) -> f64 {
    10.0 * power.max(1e-12).log10()
}

/// The frames of 10 ms where a sound is active: within 20 dB of its loud frames.
pub fn active(samples: &[f32]) -> Vec<bool> {
    let levels: Vec<f64> = samples.chunks_exact(FRAME).map(power).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let loud = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0);
    levels.iter().map(|&level| level > loud / 100.0 && level > 0.0).collect()
}

/// The power of a sound where it is active: what «speech at −30 dB» means here.
pub fn speech_power(samples: &[f32]) -> f64 {
    let (mut sum, mut count) = (0.0, 0usize);
    for (frame, on) in samples.chunks_exact(FRAME).zip(active(samples)) {
        if on {
            sum += power(frame);
            count += 1;
        }
    }
    sum / count.max(1) as f64
}

/// The sound at a level, dB of full scale over its active frames.
pub fn at_level(samples: &[f32], level_db: f64) -> Vec<f32> {
    let gain = (10f64.powf(level_db / 10.0) / speech_power(samples).max(1e-12)).sqrt() as f32;
    samples.iter().map(|&s| s * gain).collect()
}

/// How an echo is made of what is played.
#[derive(Debug, Clone, Copy)]
pub struct Way {
    /// From the reference to the loudspeaker: the system's buffers, a wireless speaker.
    pub delay_ms: f64,
    /// The echo's level at the microphone, dB of full scale over its active frames.
    pub level_db: f64,
    /// The share of samples the loudspeaker clips (an amplifier driven too far); 0 — none.
    pub clipped: f64,
    /// How much faster the microphone's clock runs than the loudspeaker's, parts per million.
    pub ppm: f64,
    /// The delay jumps by so many ms at this second: a buffer lost.
    pub jump: Option<(f64, f64)>,
}

/// What the microphone hears of what is played: the loudspeaker's clipping, the delay, the two clocks, the room.
pub fn echo(played: &[f32], room: &[f32], way: Way) -> Vec<f32> {
    at_level(&echo_plain(played, room, way), way.level_db)
}

/// [`echo`] at whatever level the room gives it.
pub fn echo_plain(played: &[f32], room: &[f32], way: Way) -> Vec<f32> {
    let mut sound = played.to_vec();
    if way.clipped > 0.0 {
        let mut peaks: Vec<f32> = sound
            .chunks_exact(FRAME)
            .zip(active(&sound))
            .filter(|(_, on)| *on)
            .flat_map(|(f, _)| f)
            .map(|s| s.abs())
            .collect();
        peaks.sort_by(f32::total_cmp);
        let edge = peaks[((1.0 - way.clipped) * (peaks.len() - 1) as f64) as usize].max(1e-6);
        // Bent as it nears the edge, cut at the edge.
        for sample in &mut sound {
            let x = (*sample / edge).clamp(-1.0, 1.0);
            *sample = edge * (x - 0.15 * x * x * x) / 0.85;
        }
    }
    let late = |at: f64| {
        let jumped = way.jump.map_or(0.0, |(from, by)| if at / RATE as f64 >= from { by } else { 0.0 });
        at / (1.0 + way.ppm * 1e-6) - (way.delay_ms + jumped) * RATE as f64 / 1000.0
    };
    let shifted: Vec<f32> = (0..sound.len()).map(|n| between(&sound, late(n as f64))).collect();
    let mut heard = convolve(&shifted, room);
    heard.truncate(played.len());
    heard
}

/// The sound's value between two samples: a windowed sinc of 32 points.
fn between(sound: &[f32], at: f64) -> f32 {
    let base = at.floor();
    let part = at - base;
    let base = base as i64;
    if part < 1e-9 {
        return usize::try_from(base).ok().and_then(|i| sound.get(i)).copied().unwrap_or(0.0);
    }
    let mut sum = 0.0;
    for k in -15i64..=16 {
        let Some(&sample) = usize::try_from(base + k).ok().and_then(|i| sound.get(i)) else { continue };
        let x = part - k as f64;
        let pi_x = std::f64::consts::PI * x;
        let window = 0.5 + 0.5 * (pi_x / 16.5).cos();
        sum += f64::from(sample) * pi_x.sin() / pi_x * window;
    }
    sum as f32
}

fn convolve(sound: &[f32], room: &[f32]) -> Vec<f32> {
    let len = (sound.len() + room.len()).next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let (forward, back) = (planner.plan_fft_forward(len), planner.plan_fft_inverse(len));
    let spectrum = |x: &[f32]| {
        let mut x: Vec<Complex<f32>> = x.iter().map(|&s| Complex::new(s, 0.0)).collect();
        x.resize(len, Complex::new(0.0, 0.0));
        forward.process(&mut x);
        x
    };
    let (mut a, b) = (spectrum(sound), spectrum(room));
    a.iter_mut().zip(&b).for_each(|(a, b)| *a *= b);
    back.process(&mut a);
    a[..sound.len() + room.len()].iter().map(|c| c.re / len as f32).collect()
}

/// The microphone's own noise and a quiet room: soft noise, the same each time (`seed`).
pub fn noise(len: usize, level_db: f64, seed: u64) -> Vec<f32> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut low = 0.0f32;
    let mut out: Vec<f32> = (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let white = (state >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            low = 0.9 * low + 0.1 * white;
            low + 0.05 * white
        })
        .collect();
    let gain = (10f64.powf(level_db / 10.0) / power(&out)).sqrt() as f32;
    out.iter_mut().for_each(|s| *s *= gain);
    out
}

/// Sounds on top of each other, as a microphone of 16 bits gives them.
pub fn mix(parts: &[&[f32]]) -> Vec<f32> {
    (0..parts[0].len())
        .map(|n| f32::from(to_i16(parts.iter().map(|part| part.get(n).copied().unwrap_or(0.0)).sum())) / 32768.0)
        .collect()
}

/// Where in what is heard the played sound begins, ms, and how far that place stands out from all the others: the two
/// compared by phase alone (GCC-PHAT, 200 to 4000 Hz), so that an echo much quieter than a voice over it still shows.
pub fn found(played: &[f32], heard: &[f32]) -> (f64, f64) {
    let len = (played.len() * 2).next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(len);
    let spectrum = |sound: &[f32]| {
        let mut bins: Vec<Complex<f32>> = sound.iter().map(|&s| Complex::new(s, 0.0)).collect();
        bins.resize(len, Complex::default());
        forward.process(&mut bins);
        bins
    };
    let (played, heard) = (spectrum(played), spectrum(heard));
    let mut both: Vec<Complex<f32>> = (0..len)
        .map(|bin| {
            let hertz = bin.min(len - bin) * RATE / len;
            let both = heard[bin] * played[bin].conj();
            if (200..4000).contains(&hertz) {
                both / both.norm().max(1e-20)
            } else {
                Complex::default()
            }
        })
        .collect();
    planner.plan_fft_inverse(len).process(&mut both);
    let alike: Vec<f64> = both[..RATE * 6 / 10].iter().map(|c| f64::from(c.re.abs())).collect();
    let rest = (alike.iter().map(|a| a * a).sum::<f64>() / alike.len() as f64).sqrt().max(1e-20);
    let (at, most) = alike.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).expect("half a second of places");
    (at as f64 * 1000.0 / RATE as f64, most / rest)
}
