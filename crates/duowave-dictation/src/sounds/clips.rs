//! The sounds as samples: Handy's marimba read from the program itself (as made, and the dictation's higher and
//! shorter), the beeps made on the spot.

use std::time::Duration;

use super::{CallTone, Tone};

/// Handy's files, unchanged: 16-bit PCM, stereo, 44.1 kHz.
const MARIMBA_START: &[u8] = include_bytes!("../../sounds/marimba_start.wav");
const MARIMBA_STOP: &[u8] = include_bytes!("../../sounds/marimba_stop.wav");

/// The call's sounds, made by `scripts/dev/call-sounds.py`: 16-bit PCM, one channel, 48 kHz.
const CALL_START: &[u8] = include_bytes!("../../sounds/call_start.wav");
const CALL_END: &[u8] = include_bytes!("../../sounds/call_end.wav");
const CALL_HEARD: &[u8] = include_bytes!("../../sounds/call_heard.wav");
const CALL_YOURS: &[u8] = include_bytes!("../../sounds/call_yours.wav");

/// How much higher the dictation plays the marimba: a fourth (B4 and B3 become E5 and E4).
const HIGHER: f64 = 4.0 / 3.0;
/// How much of the higher marimba the dictation keeps, start and stop, in ms: the tail is cut, faded.
const DICTATION_START_MS: u64 = 320;
const DICTATION_STOP_MS: u64 = 360;
/// The fade at a cut, in ms.
const CUT_FADE_MS: u64 = 40;

/// The beeps' rate: they hold nothing above 2 kHz.
const BEEP_RATE: u32 = 16_000;
/// The beeps' loudness, a little under the marimba's.
const BEEP_LEVEL: f32 = 0.15;

/// A sound ready to play: one channel, samples between -1 and 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub samples: Vec<f32>,
    /// Samples a second.
    pub rate: u32,
}

impl Clip {
    /// How long it plays.
    pub fn length(&self) -> Duration {
        if self.rate == 0 {
            return Duration::ZERO;
        }
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.rate))
    }

    /// The clip at `volume` (0 silent, 1 as made).
    pub fn at(mut self, volume: f32) -> Clip {
        let volume = volume.clamp(0.0, 1.0);
        for sample in &mut self.samples {
            *sample *= volume;
        }
        self
    }

    /// The clip played `factor` times faster: higher by it and shorter, at the same rate (straight lines between the
    /// samples).
    pub fn higher(self, factor: f64) -> Clip {
        let count = self.samples.len();
        if factor <= 0.0 || count < 2 {
            return self;
        }
        let last = (count - 1) as f64;
        let samples = (0..)
            .map(|step| step as f64 * factor)
            .take_while(|at| *at < last)
            .map(|at| {
                let index = at as usize;
                let part = (at - index as f64) as f32;
                self.samples[index] * (1.0 - part) + self.samples[index + 1] * part
            })
            .collect();
        Clip { samples, rate: self.rate }
    }

    /// The clip's first `ms`, faded to silence over its last [`CUT_FADE_MS`].
    pub fn cut(mut self, ms: u64) -> Clip {
        self.samples.truncate((u64::from(self.rate) * ms / 1000) as usize);
        let count = self.samples.len();
        let fade = ((u64::from(self.rate) * CUT_FADE_MS / 1000) as usize).min(count);
        for back in 0..fade {
            self.samples[count - 1 - back] *= back as f32 / fade as f32;
        }
        self
    }

    /// The samples as 16-bit PCM.
    pub fn pcm(&self) -> Vec<i16> {
        self.samples.iter().map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0) as i16).collect()
    }
}

/// The dictation's sound of `tone`, at full volume: the marimba a fourth higher and cut short at the start and the
/// stop, a beep otherwise.
pub fn clip(tone: Tone) -> Clip {
    match tone {
        Tone::Start => marimba(tone).higher(HIGHER).cut(DICTATION_START_MS),
        Tone::Stop => marimba(tone).higher(HIGHER).cut(DICTATION_STOP_MS),
        Tone::Soon | Tone::Nothing => beeps(tone),
    }
}

/// Handy's marimba as made, at full volume: its start (B4, 0.58 s) and its stop (B3, 0.79 s), the talk's «слушаю» and
/// «услышала». The other moments have no marimba: their beeps.
pub fn marimba(tone: Tone) -> Clip {
    let file = match tone {
        Tone::Start => Some(MARIMBA_START),
        Tone::Stop => Some(MARIMBA_STOP),
        Tone::Soon | Tone::Nothing => None,
    };
    // A file the program carries always reads; the beeps stand in should one not.
    file.and_then(wav).unwrap_or_else(|| beeps(tone))
}

/// The call's sound of `tone`, at full volume: four quick round drops at its start, three lower and slower ones at its
/// end, a muffled tom for a turn's two marks (the owner's pick of 26.12).
pub fn call(tone: CallTone) -> Clip {
    let (file, instead) = match tone {
        CallTone::Start => (CALL_START, Tone::Start),
        CallTone::End => (CALL_END, Tone::Stop),
        CallTone::Heard => (CALL_HEARD, Tone::Stop),
        CallTone::Yours => (CALL_YOURS, Tone::Start),
    };
    // A file the program carries always reads; the beeps stand in should one not.
    wav(file).unwrap_or_else(|| beeps(instead))
}

/// The beeps: plain sines, apart from the marimba. The start and the stop stand in for it only should its file not
/// read.
fn beeps(tone: Tone) -> Clip {
    let samples = match tone {
        Tone::Start => [beep(880.0, 60, 20), beep(1175.0, 80, 0)].concat(),
        Tone::Stop => [beep(1175.0, 60, 20), beep(880.0, 80, 0)].concat(),
        Tone::Soon => [beep(988.0, 70, 70), beep(988.0, 70, 0)].concat(),
        Tone::Nothing => beep(392.0, 140, 0),
    };
    Clip { samples, rate: BEEP_RATE }
}

/// A sine of `hz` for `ms`, faded in and out over 5 ms, then `gap_ms` of silence.
fn beep(hz: f64, ms: u64, gap_ms: u64) -> Vec<f32> {
    let count = (u64::from(BEEP_RATE) * ms / 1000) as usize;
    let fade = (BEEP_RATE as usize / 200).min(count / 2).max(1);
    let mut samples: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f64 / f64::from(BEEP_RATE);
            let edge = (i.min(count - 1 - i) as f64 / fade as f64).min(1.0);
            (f64::from(BEEP_LEVEL) * edge * (std::f64::consts::TAU * hz * t).sin()) as f32
        })
        .collect();
    samples.extend(std::iter::repeat_n(0.0, (u64::from(BEEP_RATE) * gap_ms / 1000) as usize));
    samples
}

/// A RIFF WAVE file of 16-bit PCM, its channels mixed into one. None for anything else.
fn wav(bytes: &[u8]) -> Option<Clip> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut format: Option<(u16, u32)> = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..at + 8 + size)?;
        match id {
            b"fmt " if body.len() >= 16 => {
                let kind = u16::from_le_bytes([body[0], body[1]]);
                let channels = u16::from_le_bytes([body[2], body[3]]);
                let rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
                let bits = u16::from_le_bytes([body[14], body[15]]);
                // 1: PCM; 0xFFFE: the extensible header, which Handy's files do not use.
                if kind != 1 || bits != 16 || channels == 0 || rate == 0 {
                    return None;
                }
                format = Some((channels, rate));
            }
            b"data" => {
                let (channels, rate) = format?;
                let channels = usize::from(channels);
                let samples = body
                    .chunks_exact(2 * channels)
                    .map(|frame| {
                        let sum: f32 = frame
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|&sample| f32::from(i16::from_le_bytes(sample)) / 32768.0)
                            .sum();
                        sum / channels as f32
                    })
                    .collect();
                return Some(Clip { samples, rate });
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        at += 8 + size + (size & 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(clip: &Clip) -> f32 {
        clip.samples.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    }

    #[test]
    fn the_marimba_reads_at_its_length() {
        let start = marimba(Tone::Start);
        assert_eq!(start.rate, 44_100);
        assert!((start.length().as_secs_f64() - 0.58).abs() < 0.01, "{:?}", start.length());
        let stop = marimba(Tone::Stop);
        assert!((stop.length().as_secs_f64() - 0.79).abs() < 0.01, "{:?}", stop.length());
        for tone in [Tone::Start, Tone::Stop] {
            let peak = peak(&marimba(tone));
            assert!(peak > 0.3 && peak <= 1.0, "{tone:?}: {peak}");
        }
    }

    #[test]
    fn the_dictation_has_the_marimba_a_fourth_higher_and_short() {
        for (tone, ms) in [(Tone::Start, DICTATION_START_MS), (Tone::Stop, DICTATION_STOP_MS)] {
            let made = marimba(tone);
            let dictation = clip(tone);
            assert_eq!(dictation.rate, made.rate);
            assert_eq!(dictation.length(), Duration::from_millis(ms));
            // The same sound in three quarters of the time, so higher by a fourth: every third sample of the
            // dictation's is every fourth of the marimba's, up to where the cut fades.
            let before_fade = dictation.samples.len() - (u64::from(dictation.rate) * CUT_FADE_MS / 1000) as usize;
            for third in (0..before_fade).step_by(3) {
                let (higher, as_made) = (dictation.samples[third], made.samples[third / 3 * 4]);
                assert!((higher - as_made).abs() < 1e-3, "{tone:?} at {third}: {higher} against {as_made}");
            }
            // The cut fades to silence; the strike keeps its loudness.
            assert!(dictation.samples.last().unwrap().abs() < 0.01);
            assert!((peak(&dictation) - peak(&made)).abs() < 0.05, "{tone:?}");
        }
    }

    #[test]
    fn the_call_has_its_own_sounds_and_its_marks_are_the_quieter() {
        for (tone, ms) in [(CallTone::Start, 330), (CallTone::End, 330), (CallTone::Heard, 450), (CallTone::Yours, 500)]
        {
            let sound = call(tone);
            assert_eq!((sound.rate, sound.length()), (48_000, Duration::from_millis(ms)), "{tone:?}");
            // No click at either end.
            assert!(sound.samples[0].abs() < 0.01 && sound.samples.last().unwrap().abs() < 0.01, "{tone:?}");
        }
        let marks = peak(&call(CallTone::Heard)).max(peak(&call(CallTone::Yours)));
        let ends = peak(&call(CallTone::Start)).min(peak(&call(CallTone::End)));
        assert!(marks > 0.1 && marks < ends, "{marks} against {ends}");
    }

    #[test]
    fn the_near_ceiling_and_the_miss_beep() {
        assert_eq!(clip(Tone::Soon), beeps(Tone::Soon));
        assert_eq!(clip(Tone::Nothing), beeps(Tone::Nothing));
        assert_eq!(beeps(Tone::Start).length(), Duration::from_millis(160));
    }

    #[test]
    fn the_volume_scales_and_silences() {
        let full = clip(Tone::Start);
        let half = full.clone().at(0.5);
        let index = full.samples.iter().position(|sample| sample.abs() > 0.1).unwrap();
        assert!((half.samples[index] - full.samples[index] / 2.0).abs() < 1e-6);
        assert!(full.clone().at(0.0).samples.iter().all(|sample| *sample == 0.0));
        assert_eq!(full.clone().at(2.0), full);
    }

    #[test]
    fn what_is_not_16_bit_pcm_is_not_read() {
        assert_eq!(wav(b"not a wave file"), None);
        let mut float = MARIMBA_START.to_vec();
        // The format's code at its place in the "fmt " chunk: 3, floats.
        let fmt = float.windows(4).position(|window| window == b"fmt ").unwrap();
        float[fmt + 8] = 3;
        assert_eq!(wav(&float), None);
    }
}
