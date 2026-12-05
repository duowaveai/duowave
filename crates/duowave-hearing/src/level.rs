//! How loud a sound is.

/// Level of an amplitude (1.0 = full scale) in dBFS, floored at -200.
pub fn dbfs(amplitude: f64) -> f64 {
    20.0 * amplitude.max(1e-10).log10()
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LevelStats {
    /// Largest absolute sample, 0..1.
    pub peak: f64,
    /// Root mean square, 0..1.
    pub rms: f64,
}

/// Levels of 16-bit samples.
pub fn levels(samples: &[i16]) -> LevelStats {
    levels_of(samples.iter().map(|&sample| f64::from(sample) / 32768.0), samples.len())
}

/// Levels of float samples in -1..1.
pub fn levels_f32(samples: &[f32]) -> LevelStats {
    levels_of(samples.iter().map(|&sample| f64::from(sample)), samples.len())
}

fn levels_of(values: impl Iterator<Item = f64>, count: usize) -> LevelStats {
    let mut peak = 0.0;
    let mut energy = 0.0;
    for value in values {
        let magnitude = value.abs();
        if magnitude > peak {
            peak = magnitude;
        }
        energy += value * value;
    }
    LevelStats { peak, rms: if count > 0 { (energy / count as f64).sqrt() } else { 0.0 } }
}
