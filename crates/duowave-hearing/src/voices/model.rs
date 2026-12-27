//! ReDimNet B2 (IDRnD, MIT, `models/REDIMNET_LICENSE`; the `ptn` weights) on rten, an engine in pure Rust: the same on
//! every system, an Intel Mac and an old Linux too, with no library to download. `models/redimnet-b2.onnx` is carried
//! inside the program. Its weights are in half precision (rten reads them as f32; ONNX Runtime does not take the
//! file as it is): 10.6 MB for 20.7, and the voice prints differ from the full ones by less than 0.00001.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use rten::{Model, NodeId, RunOptions, ThreadPool, Value};
use rten_tensor::prelude::*;
use rten_tensor::Tensor;

use super::features::{mel, MELS};
use super::Print;

static MODEL: &[u8] = include_bytes!("../../models/redimnet-b2.onnx");

/// The model, loaded once. One thread of its own: it works beside recognition.
pub struct Voices {
    model: Model,
    input: NodeId,
    output: NodeId,
    threads: Arc<ThreadPool>,
}

impl Voices {
    pub fn load() -> Result<Voices> {
        let model = Model::load_static_slice(MODEL).map_err(|error| anyhow!("the voices' model: {error}"))?;
        let (Some(&input), Some(&output)) = (model.input_ids().first(), model.output_ids().first()) else {
            return Err(anyhow!("the voices' model has no input or no output"));
        };
        Ok(Voices { model, input, output, threads: Arc::new(ThreadPool::with_num_threads(1)) })
    }

    /// Whose voice a sound is, as the model hears it: 16 kHz mono, −1…1, speech with little silence, `secs` of it.
    pub fn print(&self, audio: &[f32], secs: f32) -> Result<Print> {
        let (features, frames) = mel(audio).ok_or_else(|| anyhow!("too short for a voice"))?;
        let input = Value::from_shape(&[1, MELS, frames], features).map_err(|error| anyhow!("{error}"))?;
        let options = RunOptions::default().with_thread_pool(Some(self.threads.clone()));
        let mut outputs = self
            .model
            .run(vec![(self.input, input.into())], &[self.output], Some(options))
            .map_err(|error| anyhow!("the voices' model: {error}"))?;
        let output: Tensor<f32> =
            outputs.remove(0).try_into().map_err(|error| anyhow!("the voices' model gave no numbers: {error:?}"))?;
        Print::new(output.to_vec(), secs).ok_or_else(|| anyhow!("no voice in the sound"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first numbers of the print the original weights give the same sound on ONNX Runtime.
    #[test]
    fn the_print_is_that_of_the_original_model() {
        let print = Voices::load().unwrap().print(&super::super::features::tests::known(), 2.0).unwrap();
        let theirs = [-0.0994, -0.1466, -0.0598, -0.0398, 0.0671, 0.0349, 0.0048, -0.1911];
        assert_eq!(print.of.len(), 192);
        for (ours, theirs) in print.of.iter().zip(theirs) {
            assert!((ours - theirs).abs() < 2e-3, "{:?} against {theirs:?}", &print.of[..8]);
        }
    }

    /// A hand check on real speech: the first file of VOICES_WAVS (raw 16 kHz mono 16-bit sound, paths split by `:`)
    /// begins the talk, each next is judged against it, with its time, and adds to it when
    /// it is surely the same voice, as in a talk.
    ///
    /// VOICES_WAVS=a.pcm:b.pcm cargo test -p duowave-hearing --features voices --lib voices::model -- --ignored --nocapture
    #[test]
    #[ignore = "a hand check: VOICES_WAVS names raw 16 kHz mono 16-bit sounds"]
    fn judges_the_sounds_named() {
        let voices = Voices::load().unwrap();
        let mut talker: Option<super::super::Talker> = None;
        let paths = std::env::var("VOICES_WAVS").expect("VOICES_WAVS names the files");
        for path in paths.split(':').filter(|path| !path.is_empty()) {
            let bytes = std::fs::read(path).unwrap();
            let (samples, _) = bytes.as_chunks::<2>();
            let audio: Vec<f32> = samples.iter().map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0).collect();
            let started = std::time::Instant::now();
            let (speech, secs) = super::super::speech(&audio).unwrap();
            let print = voices.print(speech, secs).unwrap();
            let ms = started.elapsed().as_millis();
            match &mut talker {
                Some(talker) => {
                    let (voice, score) = talker.judge(&print);
                    if voice == super::super::Voice::Same {
                        talker.heard(&print);
                    }
                    println!("{voice:?} {score:.2} {:.1} s {ms} ms {path}", print.secs);
                }
                None => talker = Some(super::super::Talker::new(&print)),
            }
        }
    }
}
