//! The sound as Smart Turn hears it: Whisper's log-mel features of the last 8 s of a turn, 80 mel bands of 100 frames a
//! second, made as Pipecat's own analyzer makes them for the model (its `compute_whisper_log_mel_features`):
//!
//! 1. the last 8 s, zeros in front of a shorter turn;
//! 2. zero mean and unit variance over the whole 8 s;
//! 3. frames of 400 samples every 160, centred (the sound reflected at its edges), a periodic Hann window, the power of
//!    each of 201 frequencies;
//! 4. 80 triangular mel filters from 0 to 8 kHz on Slaney's scale, each scaled to its width; log10 of their power, with
//!    a floor of 1e-10; the 801st frame dropped;
//! 5. nothing lower than 8 below the loudest; then (x + 4) / 4.
//!
//! The frames that lie wholly in the zeros in front are one and the same frame: it is counted once.

use std::sync::OnceLock;

/// The rate the model hears.
pub const RATE: usize = 16_000;
/// How much of the turn it hears: its end.
pub const SAMPLES: usize = RATE * 8;
const N_FFT: usize = 400;
const HOP: usize = 160;
const BINS: usize = N_FFT / 2 + 1;
/// The mel bands: the rows of the model's input.
pub const MELS: usize = 80;
/// The frames: the columns of the model's input.
pub const FRAMES: usize = SAMPLES / HOP;

/// What every turn's features are made with, made once.
struct Tables {
    window: Vec<f32>,
    /// The cosines and sines of each frequency over a frame: `BINS` rows of `N_FFT`.
    cos: Vec<f32>,
    sin: Vec<f32>,
    /// The mel filters: `MELS` rows of `BINS`.
    mel: Vec<f32>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let tau = std::f64::consts::TAU;
        let window = (0..N_FFT).map(|n| (0.5 - 0.5 * (tau * n as f64 / N_FFT as f64).cos()) as f32).collect();
        let mut cos = Vec::with_capacity(BINS * N_FFT);
        let mut sin = Vec::with_capacity(BINS * N_FFT);
        for k in 0..BINS {
            for n in 0..N_FFT {
                let angle = tau * ((k * n) % N_FFT) as f64 / N_FFT as f64;
                cos.push(angle.cos() as f32);
                sin.push(angle.sin() as f32);
            }
        }
        Tables { window, cos, sin, mel: mel_filters() }
    })
}

const MIN_LOG_HZ: f64 = 1000.0;
const MIN_LOG_MEL: f64 = 15.0;

/// Slaney's mel scale: linear below 1 kHz, logarithmic above.
fn hz_to_mel(hz: f64) -> f64 {
    if hz >= MIN_LOG_HZ {
        MIN_LOG_MEL + (hz / MIN_LOG_HZ).ln() * 27.0 / 6.4f64.ln()
    } else {
        3.0 * hz / 200.0
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    if mel >= MIN_LOG_MEL {
        MIN_LOG_HZ * ((mel - MIN_LOG_MEL) * 6.4f64.ln() / 27.0).exp()
    } else {
        200.0 * mel / 3.0
    }
}

/// The 80 filters: triangles between mel-spaced edges from 0 to 8 kHz, over the 201 frequencies 40 Hz apart, each
/// scaled by 2 / its width in Hz (Slaney's norm: about the same energy in every band).
fn mel_filters() -> Vec<f32> {
    let (low, high) = (hz_to_mel(0.0), hz_to_mel(RATE as f64 / 2.0));
    let edges: Vec<f64> = (0..MELS + 2).map(|i| mel_to_hz(low + (high - low) * i as f64 / (MELS + 1) as f64)).collect();
    let mut filters = vec![0f32; MELS * BINS];
    for m in 0..MELS {
        let (lower, centre, upper) = (edges[m], edges[m + 1], edges[m + 2]);
        let norm = 2.0 / (upper - lower);
        for k in 0..BINS {
            let hz = (RATE / 2) as f64 * k as f64 / (BINS - 1) as f64;
            let weight = ((hz - lower) / (centre - lower)).min((upper - hz) / (upper - centre)).max(0.0);
            filters[m * BINS + k] = (weight * norm) as f32;
        }
    }
    filters
}

/// A dot product in eight lanes, so the compiler gives it to the processor's vectors.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a_chunks, a_rest) = a.as_chunks::<8>();
    let (b_chunks, b_rest) = b.as_chunks::<8>();
    let mut lanes = [0f32; 8];
    for (a, b) in a_chunks.iter().zip(b_chunks) {
        for ((lane, a), b) in lanes.iter_mut().zip(a).zip(b) {
            *lane += a * b;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    lanes.iter().sum::<f32>() + rest
}

/// The model's input for a turn's sound (16 kHz mono, −1…1): `MELS` rows of `FRAMES`, row after row.
pub fn log_mel(audio: &[f32]) -> Vec<f32> {
    let tables = tables();
    // The last 8 s, zeros in front.
    let take = audio.len().min(SAMPLES);
    let zeros = SAMPLES - take;
    let mut x = vec![0f32; SAMPLES];
    x[zeros..].copy_from_slice(&audio[audio.len() - take..]);
    // Zero mean, unit variance, over the whole 8 s.
    let count = SAMPLES as f64;
    let mean = x.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
    let variance = x.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / count;
    let scale = 1.0 / (variance + 1e-7).sqrt();
    for value in &mut x {
        *value = ((f64::from(*value) - mean) * scale) as f32;
    }
    // A frame is centred on its hop: half a frame of the sound reflected in front of the first one and after the last.
    let last = SAMPLES as isize - 1;
    let at = |i: isize| -> f32 {
        let i = if i < 0 {
            -i
        } else if i > last {
            2 * last - i
        } else {
            i
        };
        x[i as usize]
    };
    let mut features = vec![0f32; MELS * FRAMES];
    let mut frame = vec![0f32; N_FFT];
    let mut power = vec![0f32; BINS];
    let mut bands = vec![0f32; MELS];
    // The bands of a frame wholly in the zeros in front, once counted.
    let mut in_zeros: Option<Vec<f32>> = None;
    for t in 0..FRAMES {
        let start = (t * HOP) as isize - (N_FFT / 2) as isize;
        let zero = t * HOP + N_FFT / 2 < zeros;
        match in_zeros.as_ref().filter(|_| zero) {
            Some(known) => bands.copy_from_slice(known),
            None => {
                for (n, value) in frame.iter_mut().enumerate() {
                    *value = at(start + n as isize) * tables.window[n];
                }
                for (k, power) in power.iter_mut().enumerate() {
                    let row = k * N_FFT..(k + 1) * N_FFT;
                    let (re, im) = (dot(&frame, &tables.cos[row.clone()]), dot(&frame, &tables.sin[row]));
                    *power = re * re + im * im;
                }
                for (m, band) in bands.iter_mut().enumerate() {
                    *band = dot(&tables.mel[m * BINS..(m + 1) * BINS], &power).max(1e-10).log10();
                }
                if zero {
                    in_zeros = Some(bands.clone());
                }
            }
        }
        for (m, band) in bands.iter().enumerate() {
            features[m * FRAMES + t] = *band;
        }
    }
    let loudest = features.iter().copied().fold(f32::MIN, f32::max);
    for value in &mut features {
        *value = (value.max(loudest - 8.0) + 4.0) / 4.0;
    }
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, seconds: f32) -> Vec<f32> {
        let n = (RATE as f32 * seconds) as usize;
        (0..n).map(|i| 0.3 * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin()).collect()
    }

    /// The band whose filter peaks nearest to `hz`.
    fn band_of(hz: f64) -> usize {
        let filters = &tables().mel;
        let bin = (hz / 40.0).round() as usize;
        (0..MELS).max_by(|a, b| filters[a * BINS + bin].total_cmp(&filters[b * BINS + bin])).unwrap()
    }

    #[test]
    fn silence_is_the_floor_everywhere() {
        let features = log_mel(&[0.0; 16_000]);
        assert_eq!(features.len(), MELS * FRAMES);
        assert!(features.iter().all(|&value| (value - -1.5).abs() < 1e-6), "log10(1e-10) = −10, (−10 + 4) / 4");
    }

    #[test]
    fn the_mel_scale_turns_at_a_kilohertz_and_the_filters_hold_the_same_energy() {
        assert!((hz_to_mel(1000.0) - 15.0).abs() < 1e-9);
        for hz in [0.0, 300.0, 1000.0, 2500.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(hz)) - hz).abs() < 1e-6, "{hz}");
        }
        let filters = &tables().mel;
        assert!(filters.iter().all(|&weight| weight >= 0.0));
        // Wide enough to be counted on the 40 Hz grid (above 3 kHz, 300 Hz wide and more): each holds about the same
        // area, 1.
        for m in 60..MELS {
            let area: f32 = filters[m * BINS..(m + 1) * BINS].iter().sum::<f32>() * 40.0;
            assert!((area - 1.0).abs() < 0.05, "filter {m}: {area}");
        }
    }

    #[test]
    fn a_tone_is_loudest_in_its_own_band_at_the_end_and_the_zeros_in_front_are_one_frame() {
        let features = log_mel(&tone(1000.0, 2.0));
        let at = |m: usize, t: usize| features[m * FRAMES + t];
        let last = FRAMES - 10;
        let loudest = (0..MELS).max_by(|a, b| at(*a, last).total_cmp(&at(*b, last))).unwrap();
        assert!(loudest.abs_diff(band_of(1000.0)) <= 1, "{loudest}");
        // Six seconds of zeros in front: every frame there is the same.
        assert!((0..MELS).all(|m| (at(m, 0) - at(m, 500)).abs() < 1e-6));
        assert!(at(loudest, last) > at(loudest, 100), "the tone is at the end, the zeros in front");
    }

    #[test]
    fn a_long_turn_is_heard_by_its_last_eight_seconds() {
        let mut long = tone(300.0, 4.0);
        long.extend(tone(2000.0, 8.0));
        let features = log_mel(&long);
        // A frame away from the edge, where the reflected sound smears nothing.
        let at = |m: usize| features[m * FRAMES + 100];
        let first = (0..MELS).max_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap();
        assert!(first.abs_diff(band_of(2000.0)) <= 1, "{first}");
        let low = at(band_of(300.0));
        assert!(low < at(first) - 1.0, "the 300 Hz in front is cut off: {low} against {}", at(first));
    }
}
