//! Every voice at one loudness. The engines give their sound as loud as they were taught: on 29.12.2026 GigaEdge spoke
//! 6–13 dB quieter than Silero and Piper and Pokka Mini 1–6 dB, so a change of the voice was a change of the volume.
//!
//! - Loudness is measured as broadcasting does it (ITU-R BS.1770: the K filter, blocks of 400 ms, two gates), so pauses
//!   do not count and a low voice is not taken for a loud one.
//! - The gain belongs to the voice, not to the phrase: it goes by all that the voice has said lately. By each phrase
//!   alone a short «Да.» would jump out of the talk.
//! - A raised peak that would clip is bent down around itself (`amplify`), the rest of the phrase stays as it is.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Mutex;

use super::pcm::{dbfs, from_db, js_round, js_to_i16, levels, Wav};

/// Where every voice is brought, LUFS: the middle of Silero's and Piper's voices, which nobody called quiet.
pub const TARGET_LUFS: f64 = -19.0;
/// The most a voice is raised and lowered, dB: past this it is no voice's habit but a broken sound.
const MOST_UP: f64 = 15.0;
const MOST_DOWN: f64 = 12.0;
/// A difference nobody hears: the sound goes on as the server gave it.
const UNHEARD: f64 = 0.5;
/// The highest peak after the gain: -1 dBFS, for the codec's own overshoot.
const CEILING: f64 = 0.89;
/// A gain bent for a peak goes down for this long before it and comes back for this long after it.
const BEND_MS: f64 = 5.0;
const RETURN_MS: f64 = 60.0;
/// How much of a voice is remembered, in blocks (100 ms each): a voice changed under the same name is learned anew.
const REMEMBERED: f64 = 600.0;
/// The K filter is made for sound with speech's whole band.
const LEAST_RATE: u32 = 8_000;
/// BS.1770's gates: what is quieter than -70 LUFS is silence, what is 10 dB under the rest is a pause.
const SILENCE_LUFS: f64 = -70.0;
const PAUSE_DB: f64 = 10.0;

/// Speech as it was measured: the mean energy of its blocks (after the K filter) and how many they were.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    energy: f64,
    blocks: f64,
}

impl Loudness {
    /// How loud the speech in this sound is; None — nothing but silence, or a rate no speech has.
    pub fn of(pcm: &[i16], rate: u32) -> Option<Loudness> {
        if rate < LEAST_RATE || pcm.is_empty() {
            return None;
        }
        let step = rate as usize / 10;
        let mut filter = [Biquad::shelf(f64::from(rate)), Biquad::high_pass(f64::from(rate))];
        let steps: Vec<(f64, usize)> = pcm
            .chunks(step)
            .map(|chunk| {
                let energy = chunk
                    .iter()
                    .map(|&sample| {
                        let heard = filter.iter_mut().fold(f64::from(sample) / 32768.0, |x, stage| stage.next(x));
                        heard * heard
                    })
                    .sum();
                (energy, chunk.len())
            })
            .collect();
        // A phrase shorter than a block is one block.
        let blocks: Vec<f64> = steps
            .windows(steps.len().min(4))
            .map(|window| {
                let (energy, count) = window.iter().fold((0.0, 0), |(e, n), (energy, count)| (e + energy, n + count));
                energy / count as f64
            })
            .collect();
        let loud = Loudness::over(&blocks, energy_of(SILENCE_LUFS))?;
        Loudness::over(&blocks, energy_of(loud.lufs() - PAUSE_DB).max(energy_of(SILENCE_LUFS)))
    }

    fn over(blocks: &[f64], gate: f64) -> Option<Loudness> {
        let (sum, count) =
            blocks.iter().filter(|&&energy| energy > gate).fold((0.0, 0.0), |(s, n), e| (s + e, n + 1.0));
        (count > 0.0).then_some(Loudness { energy: sum / count, blocks: count })
    }

    pub fn lufs(&self) -> f64 {
        10.0 * self.energy.log10() - 0.691
    }

    /// What was known of the voice with one more phrase of it.
    fn with(self, phrase: Loudness) -> Loudness {
        let before = self.blocks.min(REMEMBERED);
        let blocks = before + phrase.blocks;
        Loudness { energy: (self.energy * before + phrase.energy * phrase.blocks) / blocks, blocks }
    }

    /// The gain that brings this voice to the common loudness, dB.
    fn gain(&self) -> f64 {
        (TARGET_LUFS - self.lufs()).clamp(-MOST_DOWN, MOST_UP)
    }
}

fn energy_of(lufs: f64) -> f64 {
    10f64.powf((lufs + 0.691) / 10.0)
}

/// How loud each voice speaks, by what it has said since the start.
#[derive(Debug, Default)]
pub struct EvenVoices {
    known: Mutex<HashMap<String, Loudness>>,
}

impl EvenVoices {
    /// A phrase of this voice at the common loudness; None — it is there already.
    pub fn even(&self, voice: &str, wav: &Wav) -> Option<Wav> {
        let phrase = Loudness::of(&wav.pcm, wav.sample_rate)?;
        let known = {
            let mut known = self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let voice =
                known.entry(voice.to_string()).and_modify(|before| *before = before.with(phrase)).or_insert(phrase);
            *voice
        };
        let gain = known.gain();
        tracing::debug!(target: "tts", "{voice}: {:.1} LUFS, {:.1} by all it said, {gain:+.1} dB", phrase.lufs(), known.lufs());
        if gain.abs() < UNHEARD {
            return None;
        }
        Some(Wav { pcm: amplify(&wav.pcm, wav.sample_rate, gain), sample_rate: wav.sample_rate })
    }
}

/// The sound with this gain, its peaks kept under the ceiling. The whole phrase is here, so the gain begins to bend
/// before the peak comes: the slopes are straight and never above what the peak asks for.
pub fn amplify(pcm: &[i16], rate: u32, db: f64) -> Vec<i16> {
    let gain = from_db(db);
    let louder = |sample: i16, gain: f64| js_to_i16(js_round(f64::from(sample) * gain).clamp(-32768.0, 32767.0));
    let peak = levels(pcm).peak;
    if peak * gain <= CEILING || gain <= 1.0 {
        return pcm.iter().map(|&sample| louder(sample, gain)).collect();
    }
    let mut gains: Vec<f32> =
        pcm.iter().map(|&sample| gain.min(CEILING * 32768.0 / f64::from(sample).abs().max(1.0)) as f32).collect();
    let slope = |ms: f64| (gain / (f64::from(rate) * ms / 1000.0).max(1.0)) as f32;
    let (down, up) = (slope(BEND_MS), slope(RETURN_MS));
    let mut allowed = gain as f32;
    for one in gains.iter_mut().rev() {
        allowed = one.min(allowed + down);
        *one = allowed;
    }
    let mut allowed = gain as f32;
    for one in gains.iter_mut() {
        allowed = one.min(allowed + up);
        *one = allowed;
    }
    tracing::debug!(target: "tts", "a peak of {:.1} dBFS bent under {:.1}", dbfs(peak * gain), dbfs(CEILING));
    pcm.iter().zip(&gains).map(|(&sample, &gain)| louder(sample, f64::from(gain))).collect()
}

/// A second-order filter.
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    /// BS.1770's first stage at any rate: the head lifts what is above 2 kHz.
    fn shelf(rate: f64) -> Biquad {
        let (q, k) = (0.707_175_236_955_419_6, (PI * 1_681.974_450_955_533 / rate).tan());
        let high = from_db(3.999_843_853_973_347);
        let band = high.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Biquad {
            b: [(high + band * k / q + k * k) / a0, 2.0 * (k * k - high) / a0, (high - band * k / q + k * k) / a0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        }
    }

    /// The second one: what is under 40 Hz is not heard.
    fn high_pass(rate: f64) -> Biquad {
        let (q, k) = (0.500_327_037_323_877_3, (PI * 38.135_470_876_024_44 / rate).tan());
        let a0 = 1.0 + k / q + k * k;
        Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] }
    }

    fn next(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone of this level, dBFS by its peak.
    fn tone(hz: f64, db: f64, ms: usize, rate: u32) -> Vec<i16> {
        let amplitude = from_db(db) * 32767.0;
        (0..rate as usize * ms / 1000)
            .map(|i| js_to_i16(js_round((2.0 * PI * hz * i as f64 / f64::from(rate)).sin() * amplitude)))
            .collect()
    }

    fn lufs(pcm: &[i16], rate: u32) -> f64 {
        Loudness::of(pcm, rate).unwrap().lufs()
    }

    fn wav(pcm: Vec<i16>) -> Wav {
        Wav { pcm, sample_rate: 24_000 }
    }

    /// BS.1770's own check: a full-scale 997 Hz tone in one channel is -3.01 LUFS, at every rate a voice server has.
    #[test]
    fn measures_as_the_standard_does() {
        for rate in [16_000, 22_050, 24_000, 44_100, 48_000] {
            assert!((lufs(&tone(997.0, 0.0, 2000, rate), rate) + 3.01).abs() < 0.1, "{rate}");
            assert!((lufs(&tone(997.0, -20.0, 2000, rate), rate) + 23.01).abs() < 0.1, "{rate}");
        }
        // The ear's way: a low hum of the same level is quieter than a high tone.
        assert!(
            lufs(&tone(60.0, -20.0, 2000, 24_000), 24_000) + 3.0 < lufs(&tone(3000.0, -20.0, 2000, 24_000), 24_000)
        );
    }

    #[test]
    fn pauses_do_not_make_a_voice_quiet_and_silence_is_no_voice() {
        let speech = tone(300.0, -20.0, 1500, 24_000);
        let mut slow = speech.clone();
        slow.extend(vec![0; 24_000 * 3]);
        slow.extend(&speech);
        assert!((lufs(&slow, 24_000) - lufs(&speech, 24_000)).abs() < 1.0);
        assert_eq!(Loudness::of(&vec![0; 24_000], 24_000), None);
        assert_eq!(Loudness::of(&[], 24_000), None);
        assert_eq!(Loudness::of(&speech, 1_000), None, "no speech has such a rate");
        // «Да.»: shorter than a block.
        assert!((lufs(&tone(997.0, -20.0, 150, 24_000), 24_000) + 23.0).abs() < 1.0);
    }

    #[test]
    fn a_quiet_voice_and_a_loud_one_come_out_alike() {
        let voices = EvenVoices::default();
        for (voice, db) in [("gigaedge/voice_2", -28.0), ("pokka/ru", -20.0), ("piper/dmitri", -10.0)] {
            let evened = voices.even(voice, &wav(tone(300.0, db, 1500, 24_000))).unwrap();
            assert!((lufs(&evened.pcm, 24_000) - TARGET_LUFS).abs() < 0.3, "{voice}");
            assert_eq!((evened.sample_rate, evened.pcm.len()), (24_000, 36_000));
        }
    }

    #[test]
    fn a_voice_that_is_there_already_is_left_as_it_is() {
        let near = tone(997.0, TARGET_LUFS + 3.01 + 0.3, 1500, 24_000);
        assert_eq!(EvenVoices::default().even("silero/baya", &wav(near)), None);
        assert_eq!(EvenVoices::default().even("silero/baya", &wav(vec![0; 24_000])), None);
    }

    /// The gain is the voice's: a word said softly after a long talk stays softer than the talk.
    #[test]
    fn a_short_phrase_goes_by_the_voice_and_not_by_itself() {
        let voices = EvenVoices::default();
        for _ in 0..5 {
            voices.even("v", &wav(tone(300.0, -26.0, 3000, 24_000)));
        }
        let talk = voices.even("v", &wav(tone(300.0, -26.0, 3000, 24_000))).unwrap();
        let word = voices.even("v", &wav(tone(300.0, -32.0, 300, 24_000))).unwrap();
        let softer = lufs(&talk.pcm, 24_000) - lufs(&word.pcm, 24_000);
        assert!((softer - 6.0).abs() < 0.7, "{softer}");
        // Another voice under another name begins with its own first phrase.
        let other = voices.even("w", &wav(tone(300.0, -28.0, 1500, 24_000))).unwrap();
        assert!((lufs(&other.pcm, 24_000) - TARGET_LUFS).abs() < 0.3);
    }

    #[test]
    fn a_voice_changed_under_its_name_is_learned_anew() {
        let voices = EvenVoices::default();
        for _ in 0..60 {
            voices.even("own/me", &wav(tone(300.0, -30.0, 3000, 24_000)));
        }
        let mut last = None;
        for _ in 0..60 {
            last = voices.even("own/me", &wav(tone(300.0, -10.0, 3000, 24_000)));
        }
        assert!((lufs(&last.unwrap().pcm, 24_000) - TARGET_LUFS).abs() < 1.0);
    }

    #[test]
    fn no_voice_is_raised_or_lowered_past_the_bounds() {
        let quiet = Loudness::of(&tone(997.0, -50.0, 1000, 24_000), 24_000).unwrap();
        let loud = Loudness::of(&tone(997.0, 0.0, 1000, 24_000), 24_000).unwrap();
        assert_eq!((quiet.gain(), loud.gain()), (MOST_UP, -MOST_DOWN));
    }

    #[test]
    fn a_peak_is_bent_under_the_ceiling_and_the_rest_is_raised_whole() {
        let rate = 24_000;
        let mut pcm = tone(300.0, -30.0, 1000, rate);
        for sample in &mut pcm[12_000..12_024] {
            *sample = 16_000;
        }
        let out = amplify(&pcm, rate, 12.0);
        let ceiling = (CEILING * 32768.0) as i32 + 1;
        assert!(out.iter().all(|&sample| i32::from(sample).abs() <= ceiling));
        assert!(i32::from(out[12_010]) > ceiling - 40, "the peak itself reaches the ceiling");
        // 5 ms before the peak and 60 ms after it the gain is whole again.
        let whole = |at: usize| f64::from(out[at]) / f64::from(pcm[at]);
        for at in [20, 5_020, 11_860, 13_500, 20_020] {
            assert!((whole(at) - from_db(12.0)).abs() < 0.05, "{at}: {}", whole(at));
        }
        // The gain never jumps: a jump is a click.
        let steady = (1..pcm.len()).filter(|&i| pcm[i - 1].abs() > 700 && pcm[i].abs() > 700);
        let steepest = steady.map(|i| (whole(i) - whole(i - 1)).abs()).fold(0.0, f64::max);
        assert!(steepest < 0.05, "{steepest}");
        assert_eq!(amplify(&[i16::MIN, i16::MAX, 0], rate, 0.0), [i16::MIN, i16::MAX, 0]);
        assert_eq!(amplify(&[20_000, -20_000], rate, -6.0), [10_024, -10_024]);
    }
}
