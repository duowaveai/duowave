//! One microphone as timed 16 kHz frames.

use std::time::Instant;

use cpal::traits::DeviceTrait;

use crate::devices::{choose, listed, Choice, InputDevice};
use crate::failure::{from_cpal, CaptureError};
use crate::intake::{self, Failure};
use crate::tracks::Frame;

/// An open microphone. Dropping it closes the device.
pub struct Microphone {
    device: InputDevice,
    fell_back: bool,
    started: Instant,
    failure: Failure,
    _stream: cpal::Stream,
}

impl Microphone {
    /// Opens the microphone `choice` means ([`crate::devices::choose`]) in the device's own format, and hands every
    /// stretch of its sound to `sink` as a 16 kHz mono [`Frame`], timed from this moment.
    ///
    /// `sink` runs on the system's audio thread, once for every device buffer (5–20 ms apart). It must return at
    /// once: no waiting on a lock, a full channel, the disk or the network. Hand the frame over (a `try_send`) and
    /// return; a sink that dawdles makes the system drop sound.
    ///
    /// A Mac does not refuse a program without the microphone permission: it hands out silence. Windows refuses
    /// ([`CaptureError::PermissionDenied`]) when microphone access is off in the privacy settings.
    pub fn open<S>(choice: &Choice, sink: S) -> Result<Microphone, CaptureError>
    where
        S: FnMut(Frame) + Send + 'static,
    {
        Microphone::open_at(choice, Instant::now(), sink)
    }

    /// [`Microphone::open`] with frames timed from `origin`, a recording's zero.
    pub(crate) fn open_at<S>(choice: &Choice, origin: Instant, sink: S) -> Result<Microphone, CaptureError>
    where
        S: FnMut(Frame) + Send + 'static,
    {
        let mut listed = listed(&cpal::default_host())?;
        let devices: Vec<InputDevice> = listed.iter().map(|(device, _)| device.clone()).collect();
        let chosen = choose(choice, &devices).ok_or(CaptureError::NoDevice)?;
        let (device, handle) = listed.swap_remove(chosen.index);
        let config = handle.default_input_config().map_err(from_cpal)?;
        // Not the name: a headset's often holds its owner's.
        let kind = match (device.built_in, device.bluetooth) {
            (true, _) => "built in",
            (_, true) => "Bluetooth",
            _ => "attached",
        };
        tracing::info!(
            target: "capture",
            "microphone: {kind}{}, {} Hz, {} channels, {}{}",
            if device.default { ", the default" } else { "" },
            config.sample_rate(),
            config.channels(),
            config.sample_format(),
            if chosen.fell_back { ", the one chosen is gone" } else { "" }
        );
        let (stream, failure) = intake::open(&handle, &config, origin, sink, "microphone")?;
        Ok(Microphone { device, fell_back: chosen.fell_back, started: origin, failure, _stream: stream })
    }

    /// The microphone that hears.
    pub fn device(&self) -> &InputDevice {
        &self.device
    }

    /// A microphone was chosen by name and is not there: the automatic one hears instead.
    pub fn fell_back(&self) -> bool {
        self.fell_back
    }

    /// Zero on the frames' clock.
    pub fn started(&self) -> Instant {
        self.started
    }

    /// Why the stream stopped, if it did: the microphone went away or the system's sound failed. No more frames come;
    /// open it again to go on.
    pub fn failed(&self) -> Option<CaptureError> {
        intake::failed(&self.failure)
    }
}
