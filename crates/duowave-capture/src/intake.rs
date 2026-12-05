//! A cpal input stream made into timed 16 kHz frames: what runs on the audio thread for every device buffer. A Mac's
//! own process tap (system_sound/tap.rs) hands its buffers to the same [`Intake`].
//!
//! Each buffer is mixed down to one channel, resampled, turned into 16-bit samples, timed and handed to the program's
//! sink, all inside the callback: some microseconds of arithmetic for every 10 ms of sound. The working buffers are
//! kept between calls, so only the frame handed out is allocated.
//!
//! A buffer is timed by the stream's own report: when its first sample was captured, on the stream's clock (Core
//! Audio's host time, Windows' performance counter, ALSA's timestamps), moved onto the recording's clock by an offset
//! learned from the buffers' arrivals ([`Placement`]). The stream's times do not jitter with the audio thread's
//! wake-ups the way arrivals do; arrivals stand in where the stream's clock stands still or says nonsense.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{
    ErrorKind, FromSample, InputCallbackInfo, Sample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig,
    I24, U24,
};

use crate::failure::{from_cpal, CaptureError};
use crate::resampler::Resampler;
use crate::samples;
use crate::tracks::{Frame, TrackClock};

/// How long a stream may take to start.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// A stream's own delay from capture to callback is believed up to this.
const MOST_DELAY: i64 = 1_000_000_000;
/// How far a capture time may stand from the arrival less the stream's delay (a thread woken late) before it is taken
/// for nonsense.
const TRUST: i64 = 500_000_000;
/// The offset rises to the least delayed arrival of each such stretch, in case the stream's clock runs slower than
/// the computer's (it falls at once).
const OFFSET_WINDOW: i64 = 2_000_000_000;

/// The first error that stopped a stream, kept for its handle to tell.
pub(crate) type Failure = Arc<Mutex<Option<CaptureError>>>;

/// The error kept in `failure`, if any.
pub(crate) fn failed(failure: &Failure) -> Option<CaptureError> {
    failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Opens an input stream on `device` in `config` and starts it; every frame goes to `sink`, timed from `origin`.
/// `what` names the stream in the log. Dropping the stream closes it.
pub(crate) fn open<S>(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    origin: Instant,
    sink: S,
    what: &'static str,
) -> Result<(cpal::Stream, Failure), CaptureError>
where
    S: FnMut(Frame) + Send + 'static,
{
    let intake = Intake::new(config.sample_rate(), usize::from(config.channels()), origin, sink)
        .ok_or_else(|| CaptureError::Unsupported(format!("{what}: a sample rate of zero")))?;
    let failure = Failure::default();
    let errors = errors(failure.clone(), what);
    let stream_config = config.config();
    let stream = match config.sample_format() {
        SampleFormat::I8 => build::<i8, S, _>(device, stream_config, intake, errors),
        SampleFormat::I16 => build::<i16, S, _>(device, stream_config, intake, errors),
        SampleFormat::I24 => build::<I24, S, _>(device, stream_config, intake, errors),
        SampleFormat::I32 => build::<i32, S, _>(device, stream_config, intake, errors),
        SampleFormat::I64 => build::<i64, S, _>(device, stream_config, intake, errors),
        SampleFormat::U8 => build::<u8, S, _>(device, stream_config, intake, errors),
        SampleFormat::U16 => build::<u16, S, _>(device, stream_config, intake, errors),
        SampleFormat::U24 => build::<U24, S, _>(device, stream_config, intake, errors),
        SampleFormat::U32 => build::<u32, S, _>(device, stream_config, intake, errors),
        SampleFormat::U64 => build::<u64, S, _>(device, stream_config, intake, errors),
        SampleFormat::F32 => build::<f32, S, _>(device, stream_config, intake, errors),
        SampleFormat::F64 => build::<f64, S, _>(device, stream_config, intake, errors),
        // DSD, and whatever a later cpal adds.
        other => return Err(CaptureError::Unsupported(format!("{what}: samples as {other}"))),
    }
    .map_err(from_cpal)?;
    stream.play().map_err(from_cpal)?;
    Ok((stream, failure))
}

fn build<T, S, E>(
    device: &cpal::Device,
    config: StreamConfig,
    mut intake: Intake<S>,
    errors: E,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
    S: FnMut(Frame) + Send + 'static,
    E: FnMut(cpal::Error) + Send + 'static,
{
    device.build_input_stream(
        config,
        move |data: &[T], info: &InputCallbackInfo| intake.take(data, info),
        errors,
        Some(OPEN_TIMEOUT),
    )
}

/// What a stream reports besides sound: lost sound and a changed route go to the log, anything else is kept as the
/// stream's failure (the first one).
fn errors(failure: Failure, what: &'static str) -> impl FnMut(cpal::Error) + Send + 'static {
    move |error: cpal::Error| match error.kind() {
        ErrorKind::Xrun => tracing::debug!(target: "capture", "{what}: sound lost: {error}"),
        ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => tracing::info!(target: "capture", "{what}: {error}"),
        _ => {
            tracing::warn!(target: "capture", "{what}: the stream failed: {error}");
            let mut kept = failure.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.is_none() {
                *kept = Some(from_cpal(error));
            }
        }
    }
}

/// One stream's way from device buffers to frames.
pub(crate) struct Intake<S> {
    channels: usize,
    resampler: Resampler,
    clock: TrackClock,
    placement: Placement,
    /// Zero on the recording's clock.
    origin: Instant,
    /// The buffer in one channel, then at 16 kHz: kept between calls.
    mono: Vec<f32>,
    out: Vec<f32>,
    /// 16 kHz samples handed out so far: the next frame's first sample's index.
    handed: u64,
    sink: S,
}

impl<S: FnMut(Frame)> Intake<S> {
    /// The way for a stream of `channels` interleaved channels at `rate` samples a second, its frames timed from
    /// `origin` and handed to `sink`; None for a rate of zero.
    pub(crate) fn new(rate: u32, channels: usize, origin: Instant, sink: S) -> Option<Intake<S>> {
        Some(Intake {
            channels: channels.max(1),
            resampler: Resampler::new(rate)?,
            clock: TrackClock::new(rate),
            placement: Placement::default(),
            origin,
            mono: Vec::with_capacity(8192),
            out: Vec::with_capacity(4096),
            handed: 0,
            sink,
        })
    }

    /// One cpal buffer, timed by cpal's report.
    fn take<T>(&mut self, data: &[T], info: &InputCallbackInfo)
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let timestamp = info.timestamp();
        self.take_timed(data, self.channels, nanos(timestamp.callback.as_nanos()), nanos(timestamp.capture.as_nanos()));
    }

    /// One buffer of `channels` interleaved channels: `callback` and `capture` are the stream's times of the callback
    /// and of the buffer's first sample, in ns on the stream's clock (zero for none).
    pub(crate) fn take_timed<T>(&mut self, data: &[T], channels: usize, callback: i64, capture: i64)
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let arrival = nanos(self.origin.elapsed().as_nanos());
        self.mono.clear();
        samples::downmix(data, channels, &mut self.mono);
        if self.mono.is_empty() {
            return;
        }
        let measured = self.placement.place(arrival, callback, capture);
        self.clock.arrive(measured, self.mono.len());
        self.out.clear();
        self.resampler.push(&self.mono, &mut self.out);
        if self.out.is_empty() {
            return;
        }
        let at = self.clock.at(self.handed);
        self.handed += self.out.len() as u64;
        (self.sink)(Frame { pcm: self.out.iter().map(|&value| samples::pcm(value)).collect(), at });
    }
}

fn nanos(value: u128) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Moves a stream's capture times onto the recording's clock: the offset between the two clocks is the least delay
/// seen from a callback's time to its arrival, which a thread woken late only ever makes larger.
#[derive(Debug, Default)]
pub(crate) struct Placement {
    /// The recording's clock less the stream's, in ns.
    offset: Option<i64>,
    /// The least (arrival − callback) since `since`.
    low: i64,
    since: i64,
    /// The last callback's time: a stream's clock that does not move on is not used.
    last: Option<i64>,
}

impl Placement {
    /// Where a buffer's first sample falls on the recording's clock, in ns: `arrival` is when the callback ran on that
    /// clock; `callback` and `capture` are the stream's times of the callback and of the buffer's first sample.
    pub(crate) fn place(&mut self, arrival: i64, callback: i64, capture: i64) -> i64 {
        let by_arrival = arrival - (callback - capture).clamp(0, MOST_DELAY);
        let moving = self.last.is_none_or(|last| callback > last);
        self.last = Some(callback);
        if !moving {
            // A clock that stands still (no times at all) or went back: the arrival tells, and the offset is learned
            // anew once the clock moves.
            self.offset = None;
            return by_arrival;
        }
        let observed = arrival - callback;
        let offset = match self.offset {
            Some(offset) if observed >= offset => {
                self.low = self.low.min(observed);
                if arrival - self.since < OFFSET_WINDOW {
                    offset
                } else {
                    self.since = arrival;
                    std::mem::replace(&mut self.low, i64::MAX)
                }
            }
            // The first buffer, or one that came sooner after its callback than any before.
            _ => {
                self.low = i64::MAX;
                self.since = arrival;
                observed
            }
        };
        self.offset = Some(offset);
        let measured = capture + offset;
        if (measured - by_arrival).abs() > TRUST {
            by_arrival
        } else {
            measured
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    fn jitter(seed: &mut u64, most: i64) -> i64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((*seed >> 33) as i64) % (most + 1)
    }

    #[test]
    fn the_stream_s_times_are_kept_and_the_thread_s_wake_ups_left_out() {
        // A stream whose clock counts from elsewhere (Core Audio's host time), 10 ms buffers, a callback 10 ms after
        // the capture, and an audio thread woken up to 5 ms late.
        let epoch = 987_654 * 1_000 * MS;
        let mut placement = Placement::default();
        let mut seed = 3;
        for buffer in 0..3000 {
            let capture = buffer * 10 * MS;
            let arrival = capture + 10 * MS + jitter(&mut seed, 5 * MS);
            let placed = placement.place(arrival, epoch + capture + 10 * MS, epoch + capture);
            let error = placed - capture;
            assert!((0..=5 * MS).contains(&error), "buffer {buffer}: {error} ns off");
            if buffer >= 100 {
                assert!(error <= MS / 2, "once a timely arrival was seen, the wake-ups are left out: {error} ns");
            }
        }
    }

    #[test]
    fn a_stream_clock_that_stands_still_or_jumps_gives_way_to_the_arrival() {
        let mut placement = Placement::default();
        // No times at all.
        for buffer in 0..50 {
            let arrival = buffer * 10 * MS + 2 * MS;
            assert_eq!(placement.place(arrival, 0, 0), arrival);
        }
        // A clock that starts: learned from its first buffer.
        assert_eq!(placement.place(500 * MS, 7_000 * MS, 6_990 * MS), 490 * MS);
        assert_eq!(placement.place(510 * MS, 7_010 * MS, 7_000 * MS), 500 * MS);
        // It jumps ahead by an hour: the offset follows at once.
        let hour = 3_600_000 * MS;
        assert_eq!(placement.place(520 * MS, hour + 7_020 * MS, hour + 7_010 * MS), 510 * MS);
        assert_eq!(placement.place(530 * MS, hour + 7_030 * MS, hour + 7_020 * MS), 520 * MS);
        // It goes back: the arrival, then learned again.
        assert_eq!(placement.place(540 * MS, 10 * MS, 0), 530 * MS);
        assert_eq!(placement.place(550 * MS, 20 * MS, 10 * MS), 540 * MS);
        // A capture time that makes no sense next to its callback: the arrival less the delay believed.
        assert_eq!(placement.place(560 * MS, 30 * MS, -50_000 * MS), 560 * MS - MOST_DELAY);
    }

    #[test]
    fn a_stream_clock_that_runs_slow_is_followed() {
        // The stream's clock runs 100 ppm slower than the computer's: an hour of buffers.
        let mut placement = Placement::default();
        let mut worst = 0;
        for buffer in 0..360_000_i64 {
            let capture = buffer * 10 * MS;
            let stream = |time: i64| (time as f64 * 0.9999) as i64;
            let placed = placement.place(capture + 10 * MS, stream(capture + 10 * MS), stream(capture));
            worst = worst.max((placed - capture).abs());
        }
        assert!(worst <= MS, "within a millisecond after an hour: {worst} ns");
    }
}
