//! The frames a recording hands out, its two tracks, and the clock that times them.
//!
//! Every frame carries its first sample's time on the recording's clock, whose zero is the moment the recording (or the
//! microphone alone) was opened. A track's times advance by its sample count, so frames that follow each other join
//! without a gap or an overlap, and the two tracks are comparable because both measure against the same zero.
//!
//! Counting alone drifts: a device's clock runs some 10–100 ppm off the computer's (up to 20 ms in 3 minutes), a
//! device may lose a stretch of sound, and Windows hands no sound from its loopback while nothing plays. So each device
//! buffer's first sample is also measured on the computer's clock (intake.rs), and the count is moved to the
//! measurement (a re-sync) when the two part:
//!
//! - by more than `RESYNC_STEP` (20 ms): the smallest difference over half a second is taken, since a measurement
//!   that comes late (a thread woken late) only ever makes the difference larger;
//! - by more than `RESYNC_JUMP` (100 ms) ahead: at once, the device stopped delivering for a while.
//!
//! So each track stays within about 20 ms of the computer's clock, and the two tracks within about 40 ms of each other
//! at worst (one device fast, the other slow); a counted clock moved more often would jitter with the thread's
//! wake-ups instead. A re-sync leaves a small gap or a small overlap between two frames of the track; the alignment
//! ([`crate::alignment`]) fills a gap with silence and keeps the first of two overlapping samples.

use std::time::Duration;

/// The rate every frame comes out at: 16 kHz mono, what speech recognition takes.
pub const SAMPLE_RATE: u32 = 16_000;

/// How long one sample at [`SAMPLE_RATE`] lasts: exactly 62 500 ns, so times and sample counts convert without
/// rounding.
pub(crate) const SAMPLE_NANOS: u64 = 1_000_000_000 / SAMPLE_RATE as u64;

/// How often the counted time is held against the measured one.
const RESYNC_EVERY: i64 = 500_000_000;
/// How far the count may drift from the measurement before it is moved.
pub(crate) const RESYNC_STEP: i64 = 20_000_000;
/// How far ahead a measurement moves the count at once.
pub(crate) const RESYNC_JUMP: i64 = 100_000_000;

/// A stretch of one track: 16 kHz mono samples and where the first one falls on the recording's clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The samples, at [`SAMPLE_RATE`], one channel.
    pub pcm: Vec<i16>,
    /// The first sample's time: zero is when the recording (or the microphone alone) was opened.
    pub at: Duration,
}

impl Frame {
    /// The time just after the last sample: where the next frame of the track begins unless a re-sync moved it.
    pub fn end(&self) -> Duration {
        self.at + Duration::from_nanos(self.pcm.len() as u64 * SAMPLE_NANOS)
    }
}

/// Which of a recording's two tracks a frame belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Track {
    /// The microphone: the person at the computer.
    Microphone,
    /// What the computer plays: the other side of a call. Also the echo canceller's reference.
    System,
}

/// One track's times: its device's samples counted from the first buffer, kept near the measured time by re-syncs.
#[derive(Debug, Clone)]
pub(crate) struct TrackClock {
    /// The device's rate: samples in a second.
    rate: u64,
    /// Where the device's first sample falls on the recording's clock, in ns; moved by every re-sync.
    anchor: Option<i64>,
    /// The device's samples so far.
    taken: u64,
    /// The smallest difference (measured − counted) since `since`.
    low: Option<i64>,
    /// When the current half second of comparison began.
    since: i64,
}

impl TrackClock {
    pub(crate) fn new(rate: u32) -> TrackClock {
        TrackClock { rate: u64::from(rate.max(1)), anchor: None, taken: 0, low: None, since: 0 }
    }

    /// A device buffer of `frames` samples came in; `measured`: where its first sample falls on the recording's
    /// clock as measured, in ns (below zero for sound captured just before the recording opened).
    pub(crate) fn arrive(&mut self, measured: i64, frames: usize) {
        let anchor = match self.anchor {
            Some(anchor) => anchor,
            None => {
                self.anchor = Some(measured);
                self.since = measured;
                measured
            }
        };
        let counted = anchor + nanos(self.taken, self.rate);
        let difference = measured - counted;
        if difference > RESYNC_JUMP {
            self.anchor = Some(anchor + difference);
            self.low = None;
            self.since = measured;
        } else {
            let low = self.low.map_or(difference, |low| low.min(difference));
            if measured - self.since >= RESYNC_EVERY {
                if low.abs() > RESYNC_STEP {
                    self.anchor = Some(anchor + low);
                }
                self.low = None;
                self.since = measured;
            } else {
                self.low = Some(low);
            }
        }
        self.taken += frames as u64;
    }

    /// Where output sample `index` falls on the recording's clock: `index` counts the track's samples at
    /// [`SAMPLE_RATE`] from its first, which the resampler places exactly where the device's first sample was.
    pub(crate) fn at(&self, index: u64) -> Duration {
        let nanos = self.anchor.unwrap_or(0) + (index * SAMPLE_NANOS) as i64;
        Duration::from_nanos(nanos.max(0) as u64)
    }
}

/// `samples` at `rate` as nanoseconds.
fn nanos(samples: u64, rate: u64) -> i64 {
    (i128::from(samples) * 1_000_000_000 / i128::from(rate)) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    /// A small deterministic generator for the tests' jitter.
    fn jitter(seed: &mut u64, range: i64) -> i64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((*seed >> 33) as i64) % (2 * range + 1) - range
    }

    fn nanos_of(at: Duration) -> i64 {
        at.as_nanos() as i64
    }

    #[test]
    fn a_steady_device_is_timed_by_its_sample_count() {
        let mut clock = TrackClock::new(48_000);
        let start = 37 * MS;
        for buffer in 0..1000 {
            clock.arrive(start + buffer * 10 * MS, 480);
        }
        assert_eq!(clock.at(0), Duration::from_millis(37));
        assert_eq!(clock.at(16_000), Duration::from_millis(1037), "16 000 samples later is a second later");
        assert_eq!(clock.at(160_001), Duration::from_nanos(10_037_000_000 + 62_500));
        let frame = Frame { pcm: vec![0; 160], at: clock.at(160) };
        assert_eq!(frame.end(), clock.at(320), "a frame ends where the next begins");
    }

    #[test]
    fn late_and_early_measurements_do_not_move_the_count() {
        let mut clock = TrackClock::new(48_000);
        let mut seed = 7;
        let first = jitter(&mut seed, 3 * MS);
        clock.arrive(first, 480);
        for buffer in 1..6000 {
            clock.arrive(buffer * 10 * MS + jitter(&mut seed, 3 * MS), 480);
            assert_eq!(nanos_of(clock.at(buffer as u64 * 160)) - buffer * 10 * MS, first, "no re-sync");
        }
    }

    #[test]
    fn a_drifting_device_is_kept_within_the_step() {
        // The device runs 100 ppm fast: in ten minutes the count alone would be 60 ms ahead.
        let mut clock = TrackClock::new(48_000);
        let mut worst = 0;
        for buffer in 0..60_000_i64 {
            let truth = (buffer as f64 * 0.01 / 1.0001 * 1e9) as i64;
            clock.arrive(truth, 480);
            let error = nanos_of(clock.at(buffer as u64 * 160)) - truth;
            worst = worst.max(error.abs());
        }
        assert!(worst <= RESYNC_STEP + MS, "the count stays within 20 ms of the device: {worst} ns");
        assert!(worst >= RESYNC_STEP, "and is moved only past the step: {worst} ns");
    }

    #[test]
    fn a_device_that_stopped_delivering_is_timed_right_when_it_comes_back() {
        // Windows' loopback hands nothing while nothing plays: 30 s without a buffer, then sound again.
        let mut clock = TrackClock::new(44_100);
        for buffer in 0..500 {
            clock.arrive(buffer * 10 * MS, 441);
        }
        let back = 35_000 * MS;
        clock.arrive(back, 441);
        assert_eq!(nanos_of(clock.at(500 * 160)), back, "the first buffer after the pause is where it was captured");
        clock.arrive(back + 10 * MS, 441);
        assert_eq!(nanos_of(clock.at(501 * 160)), back + 10 * MS, "and the count goes on from there");
    }

    #[test]
    fn two_tracks_of_different_devices_stay_comparable() {
        // A 48 kHz microphone 60 ppm fast and a 44.1 kHz output 60 ppm slow, twenty minutes, measured with jitter.
        let mut microphone = TrackClock::new(48_000);
        let mut system = TrackClock::new(44_100);
        let mut seed = 11;
        let (mut worst, mut apart) = (0, 0);
        for buffer in 0..120_000_i64 {
            let truth_microphone = (buffer as f64 * 0.01 / 1.00006 * 1e9) as i64;
            let truth_system = (buffer as f64 * 0.01 / 0.99994 * 1e9) as i64 + 3 * MS;
            microphone.arrive(truth_microphone + jitter(&mut seed, MS), 480);
            system.arrive(truth_system + jitter(&mut seed, MS), 441);
            let index = buffer as u64 * 160;
            let errors = [nanos_of(microphone.at(index)) - truth_microphone, nanos_of(system.at(index)) - truth_system];
            worst = worst.max(errors[0].abs()).max(errors[1].abs());
            apart = apart.max((errors[0] - errors[1]).abs());
        }
        assert!(worst <= RESYNC_STEP + 2 * MS, "each track within the step of the truth: {worst} ns");
        assert!(apart <= 2 * RESYNC_STEP + 4 * MS, "so within two steps of each other: {apart} ns");
    }

    #[test]
    fn sound_captured_before_the_start_is_at_zero() {
        let mut clock = TrackClock::new(16_000);
        clock.arrive(-5 * MS, 160);
        assert_eq!(clock.at(0), Duration::ZERO);
        assert_eq!(clock.at(160), Duration::from_millis(5));
    }
}
