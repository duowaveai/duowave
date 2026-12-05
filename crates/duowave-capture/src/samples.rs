//! A device's samples as floats in one channel, and the floats back as 16-bit samples. cpal hands every format a
//! device may use (8 to 64-bit integers signed or not, 24-bit in 32, 32 and 64-bit floats); each becomes a float in
//! −1..1 the way cpal's own conversions do it (a power of two per format, so 16-bit samples come back unchanged).

use cpal::{FromSample, Sample};

/// Interleaved frames of `channels` samples, each frame averaged into one sample and appended to `mono`. The average,
/// not a sum: a stereo signal keeps its level, a microphone that fills one channel of two comes out 6 dB lower. A
/// trailing part of a frame is left out.
pub(crate) fn downmix<T>(data: &[T], channels: usize, mono: &mut Vec<f32>)
where
    T: Sample,
    f32: FromSample<T>,
{
    if channels <= 1 {
        mono.extend(data.iter().map(|&sample| sample.to_sample::<f32>()));
        return;
    }
    let scale = 1.0 / channels as f32;
    mono.extend(
        data.chunks_exact(channels)
            .map(|frame| frame.iter().map(|&sample| sample.to_sample::<f32>()).sum::<f32>() * scale),
    );
}

/// A float in −1..1 as a 16-bit sample: rounded, and clipped where the filter overshot.
pub(crate) fn pcm(value: f32) -> i16 {
    (value * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::{I24, U24};

    fn one<T>(sample: T) -> f32
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let mut mono = Vec::new();
        downmix(&[sample], 1, &mut mono);
        mono[0]
    }

    /// Silence, the lowest and the highest value of a format.
    fn range<T>(silence: T, low: T, high: T) -> [f32; 3]
    where
        T: Sample,
        f32: FromSample<T>,
    {
        [one(silence), one(low), one(high)]
    }

    #[test]
    fn every_format_cpal_gives_becomes_minus_one_to_one() {
        let formats = [
            ("i8", range(0i8, i8::MIN, i8::MAX)),
            ("i16", range(0i16, i16::MIN, i16::MAX)),
            ("i24", range(I24::EQUILIBRIUM, I24::new(-(1 << 23)).unwrap(), I24::new((1 << 23) - 1).unwrap())),
            ("i32", range(0i32, i32::MIN, i32::MAX)),
            ("i64", range(0i64, i64::MIN, i64::MAX)),
            ("u8", range(128u8, u8::MIN, u8::MAX)),
            ("u16", range(32_768u16, u16::MIN, u16::MAX)),
            ("u24", range(U24::EQUILIBRIUM, U24::new(0).unwrap(), U24::new((1 << 24) - 1).unwrap())),
            ("u32", range(1u32 << 31, u32::MIN, u32::MAX)),
            ("u64", range(1u64 << 63, u64::MIN, u64::MAX)),
            ("f32", range(0.0f32, -1.0, 1.0)),
            ("f64", range(0.0f64, -1.0, 1.0)),
        ];
        for (name, [silence, low, high]) in formats {
            assert_eq!(silence, 0.0, "{name}: silence is zero");
            assert_eq!(low, -1.0, "{name}: the lowest value is −1");
            assert!((0.99..=1.0).contains(&high), "{name}: the highest value is just under 1: {high}");
        }
    }

    #[test]
    fn sixteen_bit_samples_come_back_unchanged() {
        for sample in [i16::MIN, -12_345, -1, 0, 1, 255, 32_000, i16::MAX] {
            assert_eq!(pcm(one(sample)), sample);
        }
        assert_eq!(pcm(one(I24::new(0x12_34C0).unwrap())), 0x1235, "24 bits rounded to the nearest 16");
        assert_eq!(pcm(one(I24::new(0x12_3456).unwrap())), 0x1234, "24 bits rounded to the nearest 16");
        assert_eq!(pcm(one(-0.5f32)), -16_384);
    }

    #[test]
    fn floats_past_the_range_are_clipped() {
        assert_eq!(pcm(1.5), i16::MAX);
        assert_eq!(pcm(-2.0), i16::MIN);
        assert_eq!(pcm(f32::NAN), 0);
    }

    #[test]
    fn channels_are_averaged_into_one() {
        let mut mono = Vec::new();
        downmix(&[0.5f32, -0.5, 1.0, 0.0, 0.25, 0.25], 2, &mut mono);
        assert_eq!(mono, vec![0.0, 0.5, 0.25]);

        mono.clear();
        let six: Vec<i16> = (0..12).map(|n| if n < 6 { 6_000 } else { -3_000 }).collect();
        downmix(&six, 6, &mut mono);
        assert_eq!(mono.iter().map(|&value| pcm(value)).collect::<Vec<_>>(), vec![6_000, -3_000], "5.1 into one");

        mono.clear();
        downmix(&[1i16, 2, 3, 4, 5], 2, &mut mono);
        assert_eq!(mono.len(), 2, "half a frame at the end is left out");

        mono.clear();
        downmix(&[u8::MAX, 128], 1, &mut mono);
        assert_eq!(mono.len(), 2, "one channel passes as it is");
    }
}
