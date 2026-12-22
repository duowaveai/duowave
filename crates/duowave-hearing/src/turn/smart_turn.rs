//! Smart Turn v3.2 on ONNX Runtime: the int8 model `assets/smart-turn-v3.2-cpu.onnx`, from pipecat-ai/smart-turn-v3 on
//! Hugging Face at commit f766f81d, SHA-256 2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f
//! (BSD-2-Clause, `assets/SMART_TURN_LICENSE`). One session for all turns; a turn's last 8 s in, the chance it is
//! whole out.

use std::path::Path;
use std::sync::Mutex;

use anyhow::{anyhow, Context, Result};
use ort::session::Session;
use ort::value::Tensor;

use super::features::{log_mel, FRAMES, MELS};

/// Above it the model takes the turn as whole (Pipecat's own line).
pub const WHOLE: f32 = 0.5;

/// The model, loaded once.
pub struct SmartTurn {
    session: Mutex<Session>,
}

impl SmartTurn {
    pub fn load(model_path: &Path) -> Result<SmartTurn> {
        let session = (|| -> ort::Result<Session> {
            let mut builder = Session::builder()?.with_intra_threads(1)?.with_inter_threads(1)?;
            builder.commit_from_file(model_path)
        })()
        .map_err(|error| anyhow!("{error}"))
        .with_context(|| format!("{}", model_path.display()))?;
        Ok(SmartTurn { session: Mutex::new(session) })
    }

    /// How likely the turn is whole, 0–1: its sound, 16 kHz mono, −1…1 (only the last 8 s are heard).
    pub fn whole(&self, audio: &[f32]) -> Result<f32> {
        let features = log_mel(audio);
        let run = || -> ort::Result<f32> {
            let input = Tensor::from_array(([1usize, MELS, FRAMES], features))?;
            let mut session = self.session.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let outputs = session.run(ort::inputs!["input_features" => input])?;
            let (_, output) = outputs[0].try_extract_tensor::<f32>()?;
            Ok(output.first().copied().unwrap_or(0.0))
        };
        run().map_err(|error| anyhow!("smart turn: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> SmartTurn {
        let model = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/smart-turn-v3.2-cpu.onnx");
        SmartTurn::load(&model).expect("the model in assets/ loads")
    }

    #[test]
    fn the_model_in_assets_gives_a_chance_for_any_turn() {
        let model = model();
        let tone: Vec<f32> = (0..16_000 * 3).map(|i| (i as f32 * 0.07).sin() * 0.3).collect();
        for audio in [Vec::new(), vec![0.0; 16_000], vec![0.0; 16_000 * 10], tone] {
            let chance = model.whole(&audio).expect("a turn runs");
            assert!((0.0..=1.0).contains(&chance), "not a chance: {chance}");
        }
    }

    /// A 16 kHz mono 16-bit WAV file's sound, −1…1.
    fn wav(path: &str) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
        assert!(bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "{path}: not a WAV file");
        let (mut format, mut data) = (None, None);
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
            let body = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
            match &bytes[at..at + 4] {
                b"fmt " => format = Some(body),
                b"data" => data = Some(body),
                _ => {}
            }
            at += 8 + size + size % 2;
        }
        let format = format.unwrap_or_else(|| panic!("{path}: no fmt chunk"));
        let channels = u16::from_le_bytes([format[2], format[3]]);
        let rate = u32::from_le_bytes([format[4], format[5], format[6], format[7]]);
        let bits = u16::from_le_bytes([format[14], format[15]]);
        assert_eq!((channels, rate, bits), (1, 16_000, 16), "{path}: 16 kHz mono 16-bit only");
        let data = data.unwrap_or_else(|| panic!("{path}: no data chunk"));
        let (samples, _) = data.as_chunks::<2>();
        samples.iter().map(|sample| f32::from(i16::from_le_bytes(*sample)) / 32768.0).collect()
    }

    /// A hand check on real speech, the model and the features together: each WAV file named in SMART_TURN_WAVS
    /// (paths split by `:`) gets its chance and the time it took.
    ///
    /// SMART_TURN_WAVS=a.wav:b.wav cargo test -p duowave-hearing --features silero --lib smart_turn -- --ignored --nocapture
    #[test]
    #[ignore = "a hand check: SMART_TURN_WAVS names 16 kHz mono 16-bit WAV files"]
    fn scores_the_wav_files_named() {
        let model = model();
        let paths = std::env::var("SMART_TURN_WAVS").expect("SMART_TURN_WAVS names the files");
        for path in paths.split(':').filter(|path| !path.is_empty()) {
            let audio = wav(path);
            let started = std::time::Instant::now();
            let chance = model.whole(&audio).expect("a turn runs");
            let ms = started.elapsed().as_millis();
            let verdict = if chance > WHOLE { "whole" } else { "not yet" };
            println!("{chance:.3} {verdict:<7} {ms:>4} ms  {:.1} s  {path}", audio.len() as f32 / 16_000.0);
        }
    }
}
