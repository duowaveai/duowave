//! The computer's speakers and headphones, and a sound played on one of them, through cpal.

use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, StreamConfig};

use super::Clip;

/// How long the system may take to open a device.
const OPEN_TIMEOUT: Duration = Duration::from_secs(2);
/// Kept open a little past the clip: what the device still holds in its buffer plays out.
const TAIL: Duration = Duration::from_millis(300);

/// Devices of the program's own making, never a place to play a sound: the aggregate device that records what a Mac
/// plays (duowave-capture), and cpal's loopback.
const LEFT_OUT: [&str; 2] = ["app.duowave.", "com.cpal."];

/// A speaker or headphones, as a setting lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDevice {
    /// The system's id for it with cpal's host in front, the same from run to run where the system keeps one: what a
    /// setting keeps.
    pub id: String,
    /// Its name as the system shows it.
    pub name: String,
    /// The system's default output.
    pub default: bool,
}

/// The computer's speakers and headphones, the default among them. Listing opens nothing.
pub fn outputs() -> Vec<OutputDevice> {
    let host = cpal::default_host();
    let default_id = host.default_output_device().and_then(|device| device.id().ok());
    let Ok(devices) = host.output_devices() else { return Vec::new() };
    devices
        .filter_map(|device| {
            // A device without an id went away since it was listed.
            let id = device.id().ok()?;
            if LEFT_OUT.iter().any(|prefix| id.id().starts_with(prefix)) {
                return None;
            }
            let name = device.description().map_or_else(|_| id.id().to_owned(), |about| about.name().to_owned());
            Some(OutputDevice { default: default_id.as_ref() == Some(&id), id: id.to_string(), name })
        })
        .collect()
}

/// Plays `clip` on the output with this [`OutputDevice::id`], or on the default one (None, or a device that is gone).
/// Returns at once: the sound plays on a thread of its own, which closes the device when it is over.
pub fn play(clip: Clip, output: Option<&str>) {
    if clip.samples.is_empty() {
        return;
    }
    let output = output.map(str::to_string);
    let spawned = std::thread::Builder::new().name("dictation-sound".into()).spawn(move || {
        if let Err(problem) = play_here(&clip, output.as_deref()) {
            tracing::warn!(target: "dictation", "a sound did not play: {problem}");
        }
    });
    if let Err(problem) = spawned {
        tracing::warn!(target: "dictation", "a sound did not play: {problem}");
    }
}

/// Opens the device, plays the clip through and closes it: the stream lives on this thread.
fn play_here(clip: &Clip, output: Option<&str>) -> Result<(), String> {
    let host = cpal::default_host();
    let named = output.and_then(|wanted| {
        host.output_devices().ok()?.find(|device| device.id().is_ok_and(|id| id.to_string() == wanted))
    });
    let device = named.or_else(|| host.default_output_device()).ok_or("no speakers or headphones")?;
    let config = device.default_output_config().map_err(|error| error.to_string())?;
    let channels = usize::from(config.channels());
    let samples = spread(clip, config.sample_rate(), channels);
    let stream_config = config.config();
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, stream_config, samples),
        SampleFormat::F64 => build::<f64>(&device, stream_config, samples),
        SampleFormat::I16 => build::<i16>(&device, stream_config, samples),
        SampleFormat::I32 => build::<i32>(&device, stream_config, samples),
        SampleFormat::I8 => build::<i8>(&device, stream_config, samples),
        SampleFormat::U16 => build::<u16>(&device, stream_config, samples),
        SampleFormat::U32 => build::<u32>(&device, stream_config, samples),
        SampleFormat::U8 => build::<u8>(&device, stream_config, samples),
        other => return Err(format!("the device takes samples as {other}")),
    }
    .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    std::thread::sleep(clip.length() + TAIL);
    Ok(())
}

fn build<T>(device: &cpal::Device, config: StreamConfig, samples: Vec<f32>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let mut next = 0;
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &OutputCallbackInfo| {
            for slot in data.iter_mut() {
                let sample = samples.get(next).copied().unwrap_or(0.0);
                next += 1;
                *slot = T::from_sample(sample);
            }
        },
        |error| tracing::debug!(target: "dictation", "a sound's stream: {error}"),
        Some(OPEN_TIMEOUT),
    )
}

/// The clip at the device's rate (straight lines between samples: the sounds are short and soft), the same in every
/// channel, interleaved.
fn spread(clip: &Clip, rate: u32, channels: usize) -> Vec<f32> {
    if clip.samples.is_empty() || clip.rate == 0 || rate == 0 || channels == 0 {
        return Vec::new();
    }
    let step = f64::from(clip.rate) / f64::from(rate);
    let count = (clip.samples.len() as f64 / step).floor() as usize;
    let last = clip.samples.len() - 1;
    let mut spread = Vec::with_capacity(count * channels);
    for i in 0..count {
        let at = i as f64 * step;
        let left = (at.floor() as usize).min(last);
        let right = (left + 1).min(last);
        let part = (at - left as f64) as f32;
        let sample = clip.samples[left] * (1.0 - part) + clip.samples[right] * part;
        spread.extend(std::iter::repeat_n(sample, channels));
    }
    spread
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_spread_to_the_devices_rate_and_channels() {
        let clip = Clip { samples: vec![0.0, 1.0, 0.0, -1.0], rate: 16_000 };
        assert_eq!(spread(&clip, 16_000, 2), vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0, -1.0]);
        let doubled = spread(&clip, 32_000, 1);
        assert_eq!(doubled.len(), 8);
        assert_eq!(&doubled[..4], &[0.0, 0.5, 1.0, 0.5]);
        assert_eq!(spread(&clip, 8_000, 1), vec![0.0, 0.0]);
        assert!(spread(&clip, 0, 2).is_empty());
    }
}
