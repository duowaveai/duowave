//! The sound as ReDimNet hears it (docs/plans/voices-apart.md), as the model's own `MelBanks` makes it: 72 mel bands
//! every 15 ms.
//!
//! 1. pre-emphasis: each sample less 0.97 of the one before it;
//! 2. frames every 240 samples, centred (the sound reflected at its edges), a periodic Hamming window of 400 samples
//!    in a frame of 512, the power of each of 257 frequencies;
//! 3. 72 triangular mel filters from 20 to 7600 Hz on the HTK scale, all of one height; the natural log, with 1e-6 in;
//! 4. less each band's own mean over the sound: a microphone's colour and its distance go with it.

use std::f64::consts::TAU;
use std::sync::OnceLock;

/// The rate the model hears.
pub const RATE: usize = 16_000;
const N_FFT: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 240;
const BINS: usize = N_FFT / 2 + 1;
/// The mel bands: the rows of the model's input.
pub const MELS: usize = 72;
const LOW_HZ: f64 = 20.0;
const HIGH_HZ: f64 = 7600.0;

/// What every sound's features are made with, made once.
struct Tables {
    /// The windowed cosines and sines of each frequency: `BINS` rows of `WINDOW`. Where the window stands in its frame
    /// only turns the phase, and the power has none.
    cos: Vec<f32>,
    sin: Vec<f32>,
    /// Each band's filter: its first frequency and the weights from there on.
    mel: Vec<(usize, Vec<f32>)>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut cos = Vec::with_capacity(BINS * WINDOW);
        let mut sin = Vec::with_capacity(BINS * WINDOW);
        for k in 0..BINS {
            for n in 0..WINDOW {
                let window = 0.54 - 0.46 * (TAU * n as f64 / WINDOW as f64).cos();
                let angle = TAU * ((k * n) % N_FFT) as f64 / N_FFT as f64;
                cos.push((window * angle.cos()) as f32);
                sin.push((window * angle.sin()) as f32);
            }
        }
        Tables { cos, sin, mel: mel_filters() }
    })
}

fn mel_filters() -> Vec<(usize, Vec<f32>)> {
    let to_mel = |hz: f64| 2595.0 * (1.0 + hz / 700.0).log10();
    let to_hz = |mel: f64| 700.0 * (10f64.powf(mel / 2595.0) - 1.0);
    let (low, high) = (to_mel(LOW_HZ), to_mel(HIGH_HZ));
    let edge = |i: usize| to_hz(low + (high - low) * i as f64 / (MELS + 1) as f64);
    (0..MELS)
        .map(|m| {
            let (lower, centre, upper) = (edge(m), edge(m + 1), edge(m + 2));
            let weight = |k: usize| {
                let hz = k as f64 * RATE as f64 / N_FFT as f64;
                ((hz - lower) / (centre - lower)).min((upper - hz) / (upper - centre)).max(0.0) as f32
            };
            let first = (0..BINS).find(|&k| weight(k) > 0.0).unwrap_or(0);
            (first, (first..BINS).map(weight).take_while(|&weight| weight > 0.0).collect())
        })
        .collect()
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

/// The model's input for a sound (16 kHz mono, −1…1): `MELS` rows, and how many frames each has. None for a sound
/// shorter than a frame.
pub fn mel(audio: &[f32]) -> Option<(Vec<f32>, usize)> {
    if audio.len() < N_FFT {
        return None;
    }
    let tables = tables();
    let before = |i: usize| if i == 0 { audio[1] } else { audio[i - 1] };
    let x: Vec<f32> = audio.iter().enumerate().map(|(i, sample)| sample - 0.97 * before(i)).collect();
    let last = x.len() as isize - 1;
    let at = |i: isize| {
        x[(if i < 0 {
            -i
        } else if i > last {
            2 * last - i
        } else {
            i
        }) as usize]
    };
    let frames = x.len() / HOP + 1;
    let mut features = vec![0f32; MELS * frames];
    let mut frame = vec![0f32; WINDOW];
    let mut power = vec![0f32; BINS];
    for t in 0..frames {
        let start = (t * HOP) as isize - (WINDOW / 2) as isize;
        for (n, value) in frame.iter_mut().enumerate() {
            *value = at(start + n as isize);
        }
        for (k, power) in power.iter_mut().enumerate() {
            let row = k * WINDOW..(k + 1) * WINDOW;
            let (re, im) = (dot(&frame, &tables.cos[row.clone()]), dot(&frame, &tables.sin[row]));
            *power = re * re + im * im;
        }
        for (m, (first, weights)) in tables.mel.iter().enumerate() {
            features[m * frames + t] = (dot(weights, &power[*first..first + weights.len()]) + 1e-6).ln();
        }
    }
    for band in features.chunks_mut(frames) {
        let mean = band.iter().sum::<f32>() / frames as f32;
        band.iter_mut().for_each(|value| *value -= mean);
    }
    Some((features, frames))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Two seconds the original code was given too, made of whole numbers so that both hear the same.
    pub(in crate::voices) fn known() -> Vec<f32> {
        (0..32_000i64)
            .map(|n| {
                let saw = (n * 137 % 16_000) as f64 / 16_000.0 - 0.5;
                let rough = (n * n / 7 % 9_973) as f64 / 9_973.0 - 0.5;
                (0.3 * saw + 0.2 * rough) as f32
            })
            .collect()
    }

    #[test]
    fn the_features_are_those_of_the_model_s_own_code() {
        let (features, frames) = mel(&known()).unwrap();
        assert_eq!((features.len(), frames), (MELS * 134, 134));
        // From `MelBanks(n_mels=72, hop_length=240)` of IDRnD/redimnet ce039a62 on the same sound.
        for (m, t, theirs) in [
            (0, 0, 5.5143),
            (5, 0, -0.3905),
            (20, 1, -0.2051),
            (40, 60, -0.077),
            (71, 133, -0.894),
            (33, 100, -0.3283),
            (71, 0, -3.1721),
        ] {
            let ours = features[m * frames + t];
            assert!((ours - theirs).abs() < 2e-3, "band {m}, frame {t}: {ours} against {theirs}");
        }
    }

    #[test]
    fn how_loud_a_sound_is_changes_nothing_and_a_scrap_has_no_features() {
        let loud = mel(&known()).unwrap().0;
        let quiet = mel(&known().iter().map(|sample| sample * 0.25).collect::<Vec<_>>()).unwrap().0;
        let apart = loud.iter().zip(&quiet).map(|(a, b)| (a - b).abs()).sum::<f32>() / loud.len() as f32;
        assert!(apart < 0.01, "{apart}");
        assert!(mel(&[0.1; 300]).is_none());
    }
}
