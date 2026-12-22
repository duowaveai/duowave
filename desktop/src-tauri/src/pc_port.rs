//! The computer's own ear and voice on Windows and Linux: the audio port the gateway's voice channel stands on
//! (`duowave::ear::port::AudioPort`), built on cpal — the hearing core's microphone (duowave-capture) and an output
//! stream of its own for the voice.
//!
//! - No system voice processing: the port says it does not cancel echo, so the channel does not let a voice cut the
//!   answer (`barges`), and `voice` in `start_capture` changes nothing. The same microphone serves the key and the word
//!   (К10), so a switch between them is no gap: the stream stays open, only the receiver changes.
//! - The microphone closes a second after the last capture stopped (the system's microphone mark goes out).
//! - Each sound plays on a thread of its own that holds its output stream: pausing plays silence in its place, a stop
//!   ends every sound playing.
//! - Windows refuses the microphone when its privacy settings forbid it: `access` says so after such a refusal.
//!   Whether another program holds the microphone cannot be told here.
//!
//! On a Mac it stands instead of `audio_port::MacPort` when DUOWAVE_PC_PORT is set: the way to try it by hand.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, StreamConfig};
use duowave::ear::port::{Access, AudioPort, Frames};
use duowave_capture::{CaptureError, Choice, Microphone};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, oneshot};

/// The microphone stays open this long after the last capture stopped: a switch is no gap.
const CLOSE_AFTER: Duration = Duration::from_secs(1);
/// How long the system may take to open an output.
const OPEN_TIMEOUT: Duration = Duration::from_secs(2);
/// A sound's thread looks this often whether it is over or stopped.
const TICK: Duration = Duration::from_millis(20);
/// Kept open a little past the sound: what the device still holds in its buffer plays out.
const TAIL: Duration = Duration::from_millis(150);

/// A line of the port's own in the gateway's log (the app's `[app …]` lines).
fn note(app: &AppHandle, line: &str) {
    if let Some(gateway) = app.try_state::<Arc<crate::engine::Gateway>>() {
        gateway.note(line);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where the microphone's frames go now; None — nobody captures.
type Sink = Arc<Mutex<Option<mpsc::UnboundedSender<Vec<i16>>>>>;

/// The open microphone and the name it was opened for.
struct Open {
    microphone: Microphone,
    input: Option<String>,
}

pub struct PcPort {
    app: AppHandle,
    /// The microphone chosen in «Слух», by name; None — the system's.
    input: Mutex<Option<String>>,
    /// The speakers or headphones chosen for the voice, by name; None — the system's.
    output: Mutex<Option<String>>,
    open: Arc<Mutex<Option<Open>>>,
    sink: Sink,
    /// Bumped by every start and stop of the capture: a close planned before a start does not happen.
    capture_turn: Arc<AtomicU64>,
    /// The last open was refused by the system's privacy settings.
    denied: AtomicBool,
    /// Bumped by `stop_playing`: every sound playing ends, cut.
    stops: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
}

impl PcPort {
    pub fn new(app: AppHandle) -> Arc<PcPort> {
        Arc::new(PcPort {
            app,
            input: Mutex::new(None),
            output: Mutex::new(None),
            open: Arc::new(Mutex::new(None)),
            sink: Arc::new(Mutex::new(None)),
            capture_turn: Arc::new(AtomicU64::new(0)),
            denied: AtomicBool::new(false),
            stops: Arc::new(AtomicU64::new(0)),
            paused: Arc::new(AtomicBool::new(false)),
        })
    }

    /// The microphone for the chosen name: its id when the system lists it, else the system's.
    fn choice(input: Option<&str>) -> Choice {
        let named = input.and_then(|name| {
            duowave_capture::input_devices()
                .ok()?
                .into_iter()
                .find(|device| device.name == name)
                .map(|device| device.id)
        });
        named.map_or(Choice::Automatic, Choice::Named)
    }

    /// Opens the chosen microphone unless it is open and well.
    fn ensure_open(&self) -> Result<(), String> {
        let input = lock(&self.input).clone();
        let mut open = lock(&self.open);
        let well = open
            .as_ref()
            .is_some_and(|open| open.input == input && open.microphone.failed().is_none());
        if well {
            return Ok(());
        }
        if let Some(failed) = open.as_ref().and_then(|open| open.microphone.failed()) {
            note(
                &self.app,
                &format!("the computer's microphone failed ({failed}): it opens again"),
            );
        }
        *open = None;
        let sink = self.sink.clone();
        let opened = Microphone::open(&PcPort::choice(input.as_deref()), move |frame| {
            // The audio thread never waits: while the receiver is being changed the frame is dropped.
            if let Ok(sink) = sink.try_lock() {
                if let Some(sender) = sink.as_ref() {
                    let _ = sender.send(frame.pcm);
                }
            }
        });
        match opened {
            Ok(microphone) => {
                self.denied.store(false, Ordering::SeqCst);
                *open = Some(Open { microphone, input });
                Ok(())
            }
            Err(error) => {
                self.denied
                    .store(matches!(error, CaptureError::PermissionDenied(_)), Ordering::SeqCst);
                Err(error.to_string())
            }
        }
    }
}

impl AudioPort for PcPort {
    fn inputs(&self) -> Vec<String> {
        duowave_capture::input_devices()
            .map(|devices| devices.into_iter().map(|device| device.name).collect())
            .unwrap_or_default()
    }

    fn set_input(&self, name: Option<&str>) {
        // Taken at the next capture: `ensure_open` opens the microphone anew when the name differs.
        *lock(&self.input) = name.map(str::to_string);
    }

    fn outputs(&self) -> Vec<String> {
        duowave_dictation::sounds::outputs()
            .into_iter()
            .map(|device| device.name)
            .collect()
    }

    fn set_output(&self, name: Option<&str>) {
        // Taken at the next sound: each opens its device anew.
        *lock(&self.output) = name.map(str::to_string);
    }

    fn start_capture(&self, _voice: bool) -> Result<Frames, String> {
        self.capture_turn.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::unbounded_channel();
        *lock(&self.sink) = Some(sender);
        if let Err(error) = self.ensure_open() {
            *lock(&self.sink) = None;
            return Err(error);
        }
        Ok(receiver)
    }

    fn stop_capture(&self) {
        *lock(&self.sink) = None;
        let turn = self.capture_turn.fetch_add(1, Ordering::SeqCst) + 1;
        let (open, turns) = (self.open.clone(), self.capture_turn.clone());
        let _ = std::thread::Builder::new()
            .name("microphone-close".into())
            .spawn(move || {
                std::thread::sleep(CLOSE_AFTER);
                if turns.load(Ordering::SeqCst) == turn {
                    *lock(&open) = None;
                }
            });
    }

    fn play(&self, samples: Vec<i16>, rate: u32) -> Pin<Box<dyn Future<Output = bool> + Send + 'static>> {
        if samples.is_empty() || rate == 0 {
            return Box::pin(async { true });
        }
        let (done_by, done) = oneshot::channel::<bool>();
        let sound = Sound {
            samples,
            rate,
            output: lock(&self.output).clone(),
            stops: self.stops.clone(),
            stop: self.stops.load(Ordering::SeqCst),
            paused: self.paused.clone(),
        };
        let app = self.app.clone();
        let spawned = std::thread::Builder::new()
            .name("computer-voice".into())
            .spawn(move || {
                let played = sound.play().unwrap_or_else(|problem| {
                    note(&app, &format!("the computer's voice did not play: {problem}"));
                    false
                });
                let _ = done_by.send(played);
            });
        if let Err(problem) = spawned {
            note(&self.app, &format!("the computer's voice did not play: {problem}"));
            return Box::pin(async { false });
        }
        Box::pin(async move { done.await.unwrap_or(false) })
    }

    fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }

    fn stop_playing(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    fn cancels_echo(&self) -> bool {
        false
    }

    fn mic_busy(&self) -> bool {
        false
    }

    fn access(&self) -> Access {
        if self.denied.load(Ordering::SeqCst) {
            Access::Denied
        } else {
            Access::Granted
        }
    }

    fn notify(&self, title: &str, body: &str) {
        let (app, title, body) = (self.app.clone(), title.to_string(), body.to_string());
        let _ = self.app.run_on_main_thread(move || {
            let _ = app.notification().builder().title(title).body(body).show();
        });
    }
}

/// One sound to play on the system's output.
struct Sound {
    samples: Vec<i16>,
    rate: u32,
    /// The output chosen by name; None, or one that is gone — the system's.
    output: Option<String>,
    stops: Arc<AtomicU64>,
    /// `stops` when it began: a bump cuts it.
    stop: u64,
    paused: Arc<AtomicBool>,
}

impl Sound {
    fn cut(&self) -> bool {
        self.stops.load(Ordering::SeqCst) != self.stop
    }

    /// Opens the default output, plays the sound through and closes it; true — played to the end.
    fn play(self) -> Result<bool, String> {
        let host = cpal::default_host();
        let wanted = self.output.as_deref().and_then(|name| {
            duowave_dictation::sounds::outputs()
                .into_iter()
                .find(|device| device.name == name)
                .map(|device| device.id)
        });
        let named = wanted.and_then(|wanted| {
            host.output_devices()
                .ok()?
                .find(|device| device.id().is_ok_and(|id| id.to_string() == wanted))
        });
        let device = named
            .or_else(|| host.default_output_device())
            .ok_or("no speakers or headphones")?;
        let config = device.default_output_config().map_err(|error| error.to_string())?;
        let channels = usize::from(config.channels());
        let spread = Arc::new(spread(&self.samples, self.rate, config.sample_rate(), channels));
        let at = Arc::new(AtomicUsize::new(0));
        let feed = Feed {
            spread: spread.clone(),
            at: at.clone(),
            paused: self.paused.clone(),
        };
        let stream_config = config.config();
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, stream_config, feed),
            SampleFormat::F64 => build::<f64>(&device, stream_config, feed),
            SampleFormat::I16 => build::<i16>(&device, stream_config, feed),
            SampleFormat::I32 => build::<i32>(&device, stream_config, feed),
            SampleFormat::I8 => build::<i8>(&device, stream_config, feed),
            SampleFormat::U16 => build::<u16>(&device, stream_config, feed),
            SampleFormat::U32 => build::<u32>(&device, stream_config, feed),
            SampleFormat::U8 => build::<u8>(&device, stream_config, feed),
            other => return Err(format!("the output takes samples as {other}")),
        }
        .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;
        loop {
            if self.cut() {
                return Ok(false);
            }
            if at.load(Ordering::SeqCst) >= spread.len() {
                break;
            }
            std::thread::sleep(TICK);
        }
        std::thread::sleep(TAIL);
        Ok(!self.cut())
    }
}

/// What the output's callback reads: the sound at the device's rate and channels, and where it is.
struct Feed {
    spread: Arc<Vec<f32>>,
    at: Arc<AtomicUsize>,
    paused: Arc<AtomicBool>,
}

fn build<T>(device: &cpal::Device, config: StreamConfig, feed: Feed) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &OutputCallbackInfo| {
            let paused = feed.paused.load(Ordering::Relaxed);
            let mut at = feed.at.load(Ordering::Relaxed);
            for slot in data.iter_mut() {
                let sample = if paused {
                    0.0
                } else {
                    feed.spread.get(at).copied().unwrap_or(0.0)
                };
                if !paused {
                    at += 1;
                }
                *slot = T::from_sample(sample);
            }
            feed.at.store(at, Ordering::Relaxed);
        },
        |_| {},
        Some(OPEN_TIMEOUT),
    )
}

/// The samples at the device's rate (straight lines between samples), the same in every channel, interleaved, -1…1.
fn spread(samples: &[i16], from: u32, to: u32, channels: usize) -> Vec<f32> {
    if samples.is_empty() || from == 0 || to == 0 || channels == 0 {
        return Vec::new();
    }
    let step = f64::from(from) / f64::from(to);
    let count = (samples.len() as f64 / step).floor() as usize;
    let last = samples.len() - 1;
    let mut spread = Vec::with_capacity(count * channels);
    for i in 0..count {
        let at = i as f64 * step;
        let low = (at.floor() as usize).min(last);
        let high = (low + 1).min(last);
        let part = at - low as f64;
        let sample = ((f64::from(samples[low]) * (1.0 - part) + f64::from(samples[high]) * part) / 32768.0) as f32;
        spread.extend(std::iter::repeat_n(sample, channels));
    }
    spread
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_spread_to_the_devices_rate_and_channels() {
        let spread = spread(&[0, 16384, 0, -16384], 16_000, 32_000, 2);
        assert_eq!(spread.len(), 8 * 2, "twice the rate, two channels");
        assert_eq!(
            &spread[..4],
            &[0.0, 0.0, 0.25, 0.25],
            "half way between the first two, in both channels"
        );
        assert_eq!(spread[4], 0.5);
    }

    #[test]
    fn nothing_spreads_from_nothing() {
        assert!(spread(&[], 16_000, 48_000, 2).is_empty());
        assert!(spread(&[1, 2], 0, 48_000, 2).is_empty());
    }
}
