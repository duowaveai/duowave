//! WebRTC's AEC3 through sonora, with its own settings: a longer filter, a longer tail and its noise suppressor were tried
//! and not taken (docs/plans/echo-canceller.md, «The numbers»).

use sonora::config::EchoCanceller as Aec3;
use sonora::{AudioProcessing, Config, StreamConfig};

use super::EchoCanceller;
use crate::SAMPLE_RATE;

/// 10 ms.
const FRAME: usize = SAMPLE_RATE as usize / 100;

/// The software canceller. What it learnt of the room stays with it from one answer to the next.
pub struct SoftwareEcho {
    apm: AudioProcessing,
    given: Vec<f32>,
    out: Vec<f32>,
}

impl SoftwareEcho {
    pub fn new() -> SoftwareEcho {
        let stream = StreamConfig::new(SAMPLE_RATE, 1);
        let apm = AudioProcessing::builder()
            .config(Config { echo_canceller: Some(Aec3::default()), ..Config::default() })
            .capture_config(stream)
            .render_config(stream)
            .build();
        SoftwareEcho { apm, given: vec![0.0; FRAME], out: vec![0.0; FRAME] }
    }

    /// The frame as floats; a shorter one is not a frame, and nothing is done with it.
    fn take(&mut self, frame: &[i16]) -> bool {
        if frame.len() != FRAME {
            return false;
        }
        for (float, sample) in self.given.iter_mut().zip(frame) {
            *float = f32::from(*sample) / 32768.0;
        }
        true
    }
}

impl Default for SoftwareEcho {
    fn default() -> SoftwareEcho {
        SoftwareEcho::new()
    }
}

impl EchoCanceller for SoftwareEcho {
    fn frame(&self) -> usize {
        FRAME
    }

    fn reference(&mut self, system: &[i16]) {
        if self.take(system) {
            // It refuses only a frame of another length or rate, and both are fixed here.
            let _ = self.apm.process_render_f32(&[&self.given], &mut [&mut self.out]);
        }
    }

    fn cancel(&mut self, microphone: &mut [i16]) {
        if self.take(microphone) && self.apm.process_capture_f32(&[&self.given], &mut [&mut self.out]).is_ok() {
            for (sample, float) in microphone.iter_mut().zip(&self.out) {
                *sample = (float.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
        }
    }
}
