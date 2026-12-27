//! The two cancellers behind the shape DuoWave already has for one (`EchoCanceller` in
//! crates/duowave-meetings/src/echo.rs): 16 kHz mono, frames of 10 ms, what was played first, then what was heard.

use aec3::nodes::audio::AudioFormat;
use aec3::pipelines::linear;
use sonora::config::{EchoCanceller as SonoraEcho, EchoCanceller3Config, NoiseSuppression, NoiseSuppressionLevel};
use sonora::{AudioProcessing, Config, StreamConfig};

pub const RATE: usize = 16_000;
pub const FRAME: usize = RATE / 100;

pub trait EchoCanceller {
    /// What the computer played during the next frame.
    fn reference(&mut self, played: &[f32]);
    /// The microphone's frame of the same moment; the echo is taken out in place.
    fn cancel(&mut self, heard: &mut [f32]);
}

/// Which canceller runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The microphone's sound as it is.
    None,
    Sonora,
    Aec3,
    /// Sonora with its noise suppressor after the canceller.
    SonoraQuiet,
    /// Sonora told to expect a room that rings longer: a longer filter and a slower tail.
    SonoraLong,
    SonoraTail,
    SonoraBoth,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::None => "none",
            Kind::Sonora => "sonora 0.3.0",
            Kind::Aec3 => "aec3 0.5.0",
            Kind::SonoraQuiet => "sonora + its noise suppressor",
            Kind::SonoraLong => "sonora, filter 120 ms",
            Kind::SonoraTail => "sonora, tail 0.92",
            Kind::SonoraBoth => "sonora, filter 120 ms, tail 0.92",
        }
    }

    pub fn make(self) -> Box<dyn EchoCanceller> {
        match self {
            Kind::None => Box::new(NoEcho),
            Kind::Sonora => Box::new(Sonora::new(false, None)),
            Kind::Aec3 => Box::new(Aec3::new()),
            Kind::SonoraQuiet => Box::new(Sonora::new(true, None)),
            Kind::SonoraLong => Box::new(Sonora::new(false, Some(room(30, 0.83)))),
            Kind::SonoraTail => Box::new(Sonora::new(false, Some(room(13, 0.92)))),
            Kind::SonoraBoth => Box::new(Sonora::new(false, Some(room(30, 0.92)))),
        }
    }
}

/// AEC3 for a room: the filters' length in blocks of 4 ms, the share of the tail's power left after each block.
fn room(blocks: usize, tail: f32) -> EchoCanceller3Config {
    let mut config = EchoCanceller3Config::default();
    config.filter.refined.length_blocks = blocks;
    config.filter.coarse.length_blocks = blocks;
    config.ep_strength.default_len = tail;
    config.ep_strength.nearend_len = tail;
    config
}

struct NoEcho;

impl EchoCanceller for NoEcho {
    fn reference(&mut self, _played: &[f32]) {}
    fn cancel(&mut self, _heard: &mut [f32]) {}
}

struct Sonora {
    apm: AudioProcessing,
    out: Vec<f32>,
}

impl Sonora {
    fn new(quiet: bool, room: Option<EchoCanceller3Config>) -> Sonora {
        let config = Config {
            echo_canceller: Some(SonoraEcho::default()),
            noise_suppression: quiet
                .then(|| NoiseSuppression { level: NoiseSuppressionLevel::High, ..Default::default() }),
            ..Default::default()
        };
        let stream = StreamConfig::new(RATE as u32, 1);
        let mut builder = AudioProcessing::builder().config(config).capture_config(stream).render_config(stream);
        if let Some(room) = room {
            builder = builder.echo_canceller3_config(room);
        }
        Sonora { apm: builder.build(), out: vec![0.0; FRAME] }
    }
}

impl EchoCanceller for Sonora {
    fn reference(&mut self, played: &[f32]) {
        self.apm.process_render_f32(&[played], &mut [&mut self.out]).expect("sonora takes the reference");
    }

    fn cancel(&mut self, heard: &mut [f32]) {
        self.apm.process_capture_f32(&[heard], &mut [&mut self.out]).expect("sonora takes the microphone");
        heard.copy_from_slice(&self.out);
    }
}

struct Aec3 {
    pipeline: linear::LinearPipeline,
    out: Vec<f32>,
}

impl Aec3 {
    fn new() -> Aec3 {
        let format = AudioFormat::ten_ms(RATE as u32, 1);
        let pipeline = linear::builder(format, format)
            .enable_noise_suppression(false)
            .enable_gain_controller2(false)
            .enable_post_filter(false)
            .build()
            .expect("aec3 builds its pipeline");
        Aec3 { pipeline, out: vec![0.0; FRAME] }
    }
}

impl EchoCanceller for Aec3 {
    fn reference(&mut self, played: &[f32]) {
        self.pipeline.handle_render_frame(played).expect("aec3 takes the reference");
    }

    fn cancel(&mut self, heard: &mut [f32]) {
        self.pipeline.process_capture_frame(heard, &mut self.out).expect("aec3 takes the microphone");
        heard.copy_from_slice(&self.out);
    }
}

/// A whole recording through a canceller, frame after frame.
pub fn run(canceller: &mut dyn EchoCanceller, played: &[f32], heard: &[f32]) -> Vec<f32> {
    let mut out = heard.to_vec();
    for (at, frame) in out.chunks_exact_mut(FRAME).enumerate() {
        let from = at * FRAME;
        let mut reference = [0.0f32; FRAME];
        if let Some(part) = played.get(from..from + FRAME) {
            reference.copy_from_slice(part);
        }
        canceller.reference(&reference);
        canceller.cancel(frame);
    }
    out
}
