// Adapted from Meetily (https://github.com/Zackriya-Solutions/meetily), frontend/src-tauri/src/audio/pipeline.rs: the
// positioned ring buffer (AudioMixerRingBuffer with add_samples_at and extract_aligned), its mixer and its tests. MIT
// License, Copyright (c) 2024 Zackriya Solutions; the license text is in THIRD_PARTY.md.

//! The two tracks of a recording cut into common windows: the same stretch of time from the microphone and from the
//! system, sample against sample. The echo canceller takes the system's window as its reference for the microphone's,
//! and a recording of the whole call is the two mixed ([`Window::mixed`]).
//!
//! Each frame is placed by its time ([`Frame::at`]), not by the order it came in, so the tracks' different delivery
//! (one device's buffers are larger, one thread runs late) does not shift them against each other. A window goes out
//! when both tracks have reached its end; a track that lags is waited for until the other is [`Alignment::new`]'s
//! `lead` past the window, then the window goes out with silence for it, so a stalled track (Windows' loopback while
//! nothing plays, a device gone) never stops the other. Sound that comes too late for a window already out is
//! dropped, and of two samples for the same moment the first kept; a gap within a track is silence.

use std::collections::VecDeque;
use std::time::Duration;

use crate::tracks::{Frame, Track, SAMPLE_NANOS};

/// Meetily's window: 600 ms.
const WINDOW: Duration = Duration::from_millis(600);
/// Meetily's wait for a lagging track: a second; sources differ in delivery by 150–330 ms (measured on PipeWire).
const LEAD: Duration = Duration::from_secs(1);

/// The same stretch of time from both tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The first sample's time on the recording's clock.
    pub at: Duration,
    /// The microphone's samples, silence where it had none.
    pub microphone: Vec<i16>,
    /// The system's samples, silence where it had none.
    pub system: Vec<i16>,
}

impl Window {
    /// Both tracks in one, for a recording of the whole call: summed as they are, without ducking, clipped at the
    /// ends of the range (Meetily's mixer).
    pub fn mixed(&self) -> Vec<i16> {
        self.microphone
            .iter()
            .zip(&self.system)
            .map(|(&microphone, &system)| microphone.saturating_add(system))
            .collect()
    }
}

/// A run of one track's samples from a known position.
#[derive(Debug)]
struct Piece {
    start: u64,
    samples: VecDeque<i16>,
}

/// The two tracks' frames, waiting to go out as windows.
#[derive(Debug)]
pub struct Alignment {
    /// Microphone first, then system.
    tracks: [VecDeque<Piece>; 2],
    /// Real samples held per track (gaps take none).
    held: [usize; 2],
    dropped: [u64; 2],
    window: usize,
    lead: u64,
    capacity: usize,
    /// The next window's first position, in samples on the recording's clock: set by the first frame.
    cursor: Option<u64>,
    /// Whether a window went out: until then an earlier frame of the other track may still move the start back.
    emitted: bool,
}

impl Default for Alignment {
    /// Windows of 600 ms, a lagging track waited for until the other is a second ahead (Meetily's values).
    fn default() -> Alignment {
        Alignment::new(WINDOW, LEAD)
    }
}

impl Alignment {
    /// Windows of `window` (10 ms suits an echo canceller), a lagging track waited for until the other is `lead`
    /// past the window. Each track holds at most four times `window + lead` of sound; past that the newest is dropped
    /// and counted ([`Alignment::dropped`]).
    pub fn new(window: Duration, lead: Duration) -> Alignment {
        let window = in_samples(window).max(1) as usize;
        let lead = in_samples(lead);
        Alignment {
            tracks: [VecDeque::new(), VecDeque::new()],
            held: [0; 2],
            dropped: [0; 2],
            window,
            lead,
            capacity: 4 * (window + lead as usize),
            cursor: None,
            emitted: false,
        }
    }

    /// A frame of one track, placed by its time.
    pub fn push(&mut self, track: Track, frame: Frame) {
        self.push_at(track, frame.pcm, in_samples(frame.at));
    }

    /// The next full window, once both tracks have reached its end or one has waited too long for the other.
    pub fn next_window(&mut self) -> Option<Window> {
        self.extract(false)
    }

    /// At the end of a recording: the next window whatever is missing, the last one shorter. Call until None.
    pub fn flush(&mut self) -> Option<Window> {
        self.extract(true)
    }

    /// Samples dropped for want of room since last asked: microphone, system.
    pub fn dropped(&mut self) -> (u64, u64) {
        let dropped = (self.dropped[0], self.dropped[1]);
        self.dropped = [0; 2];
        dropped
    }

    fn push_at(&mut self, track: Track, samples: Vec<i16>, position: u64) {
        if samples.is_empty() {
            return;
        }
        let mut cursor = *self.cursor.get_or_insert(position);
        if !self.emitted && position < cursor {
            cursor = position;
            self.cursor = Some(position);
        }
        let index = slot(track);
        let buffer = &mut self.tracks[index];
        let end = buffer.back().map_or(cursor, |piece| piece.start + piece.samples.len() as u64).max(cursor);
        let skip = end.saturating_sub(position).min(samples.len() as u64) as usize;
        if skip == samples.len() {
            return;
        }
        // Gaps take time on the clock, not room that the sound after them needs.
        let accepted = (samples.len() - skip).min(self.capacity - self.held[index]);
        self.dropped[index] += (samples.len() - skip - accepted) as u64;
        if accepted > 0 {
            buffer.push_back(Piece {
                start: position + skip as u64,
                samples: samples.into_iter().skip(skip).take(accepted).collect(),
            });
            self.held[index] += accepted;
        }
    }

    fn extract(&mut self, flush: bool) -> Option<Window> {
        let cursor = self.cursor?;
        let ends = [&self.tracks[0], &self.tracks[1]]
            .map(|buffer| buffer.back().map_or(cursor, |piece| piece.start + piece.samples.len() as u64));
        let available = ends[0].max(ends[1]) - cursor;
        if available == 0 || (!flush && available < self.window as u64) {
            return None;
        }
        let count = available.min(self.window as u64) as usize;
        let end = cursor + count as u64;
        // Pad a lagging track only once the other is `lead` past this window. Sources differ in delivery, and
        // padding sooner filled the window with silence and then dropped the real samples when they came.
        if !flush && ends[0].min(ends[1]) < end && ends[0].max(ends[1]) < end + self.lead {
            return None;
        }
        let mut take = |index: usize| {
            let buffer = &mut self.tracks[index];
            let mut samples = vec![0; count];
            while let Some(piece) = buffer.front_mut() {
                if piece.start >= end {
                    break;
                }
                let offset = (piece.start - cursor) as usize;
                let taken = piece.samples.len().min(count - offset);
                for (output, input) in samples[offset..offset + taken].iter_mut().zip(piece.samples.drain(..taken)) {
                    *output = input;
                }
                self.held[index] -= taken;
                piece.start += taken as u64;
                if piece.samples.is_empty() {
                    buffer.pop_front();
                } else {
                    break;
                }
            }
            samples
        };
        let microphone = take(0);
        let system = take(1);
        self.emitted = true;
        self.cursor = Some(end);
        Some(Window { at: Duration::from_nanos(cursor * SAMPLE_NANOS), microphone, system })
    }
}

fn slot(track: Track) -> usize {
    match track {
        Track::Microphone => 0,
        Track::System => 1,
    }
}

/// A stretch of time, or a time on the recording's clock, in samples: to the nearest.
fn in_samples(time: Duration) -> u64 {
    ((time.as_nanos() + u128::from(SAMPLE_NANOS / 2)) / u128::from(SAMPLE_NANOS)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const MICROPHONE: Track = Track::Microphone;
    const SYSTEM: Track = Track::System;

    /// Meetily's ring at 48 kHz scaled to 16 kHz: windows of 9 600 samples, a lead of 16 000.
    fn ring() -> Alignment {
        Alignment::default()
    }

    fn sized(window: usize, capacity: usize) -> Alignment {
        let mut ring = ring();
        ring.window = window;
        ring.capacity = capacity;
        ring
    }

    /// A sample whose value tells its position.
    fn marked(position: u64) -> i16 {
        (position % 30_000) as i16
    }

    #[test]
    fn unequal_delivery_boundaries_do_not_expand_the_timeline() {
        let mut ring = ring();
        let mut positions = [0u64; 2];
        let mut output = [Vec::new(), Vec::new()];
        for _ in 0..6 {
            for (track, index, count) in [(MICROPHONE, 0, 16_384), (SYSTEM, 1, 8_192), (SYSTEM, 1, 8_192)] {
                let samples = (positions[index]..positions[index] + count).map(marked).collect();
                ring.push_at(track, samples, positions[index]);
                positions[index] += count;
                while let Some(window) = ring.next_window() {
                    output[0].extend(window.microphone);
                    output[1].extend(window.system);
                }
            }
        }
        while let Some(window) = ring.flush() {
            output[0].extend(window.microphone);
            output[1].extend(window.system);
        }
        let expected: Vec<_> = (0..98_304).map(marked).collect();
        assert_eq!(output[0], expected);
        assert_eq!(output[1], expected);
    }

    #[test]
    fn counterpart_within_lead_is_kept_and_beyond_lead_is_padded_once() {
        let mut ring = ring();
        // The microphone leads by 330 ms, the delivery spread measured between PipeWire sources.
        ring.push_at(MICROPHONE, vec![1; 9_600 + 5_280], 0);
        assert!(ring.next_window().is_none());
        ring.push_at(SYSTEM, vec![3; 9_600], 0);
        let window = ring.next_window().unwrap();
        assert_eq!(window.microphone, vec![1; 9_600]);
        assert_eq!(window.system, vec![3; 9_600]);
        // A silent counterpart is padded only once the leader is a full second past the window.
        ring.push_at(MICROPHONE, vec![2; 35_199 - 14_880], 14_880);
        assert!(ring.next_window().is_none());
        ring.push_at(MICROPHONE, vec![2], 35_199);
        let window = ring.next_window().unwrap();
        assert_eq!(&window.microphone[..5_280], &[1; 5_280]);
        assert_eq!(window.system, vec![0; 9_600]);
        // Its late arrival is not replayed into later windows.
        ring.push_at(SYSTEM, vec![3; 9_600], 9_600);
        while let Some(window) = ring.flush() {
            assert!(window.system.iter().all(|&sample| sample == 0));
        }
    }

    #[test]
    fn earlier_counterpart_is_retained_before_the_first_window_is_emitted() {
        let mut ring = ring();
        ring.push_at(SYSTEM, vec![2; 3], 2);
        ring.push_at(MICROPHONE, vec![1; 5], 0);
        let window = ring.flush().unwrap();
        assert_eq!(window.microphone, vec![1; 5]);
        assert_eq!(window.system, vec![0, 0, 2, 2, 2]);
    }

    #[test]
    fn single_role_flush_preserves_exact_partial_window_and_gaps() {
        let mut ring = ring();
        ring.push_at(SYSTEM, vec![1; 3], 10);
        ring.push_at(SYSTEM, vec![2; 2], 15);
        let window = ring.flush().unwrap();
        assert_eq!(window.microphone, vec![0; 7]);
        assert_eq!(window.system, vec![1, 1, 1, 0, 0, 2, 2]);
        assert_eq!(window.at, Duration::from_nanos(10 * SAMPLE_NANOS));
    }

    #[test]
    fn recovery_gap_preserves_the_tail_and_every_recovered_sample() {
        for track in [MICROPHONE, SYSTEM] {
            for gap in [76_801, 6 * 16_000] {
                let mut ring = ring();
                ring.push_at(track, vec![4; 9_611], 0);
                ring.flush().unwrap();
                ring.push_at(track, vec![3; 320], 9_611 + gap);
                let mut output = Vec::new();
                while let Some(window) = ring.flush() {
                    output.extend(if track == MICROPHONE { window.microphone } else { window.system });
                }
                let mut expected = vec![4; 11];
                expected.resize(11 + gap as usize, 0);
                expected.extend(vec![3; 320]);
                assert_eq!(output.len(), expected.len());
                assert_eq!(output, expected);
                assert_eq!(ring.dropped(), (0, 0));
            }
        }
    }

    #[test]
    fn overlapping_packets_keep_first_arrival_and_partial_tails() {
        let mut ring = sized(4, 1_000);
        ring.push_at(MICROPHONE, vec![1, 2, 3, 4, 5], 10);
        ring.push_at(MICROPHONE, vec![9, 9, 6, 7], 13);
        let first = ring.flush().unwrap().microphone;
        let tail = ring.flush().unwrap().microphone;
        assert_eq!(first, vec![1, 2, 3, 4]);
        assert_eq!(tail, vec![5, 6, 7]);
        assert!(ring.flush().is_none());
    }

    #[test]
    fn capacity_counts_real_samples_and_drops_only_the_newest_overflow() {
        let mut ring = sized(4, 8);
        ring.push_at(MICROPHONE, vec![1; 3], 0);
        ring.push_at(MICROPHONE, vec![2; 6], 100);
        assert_eq!(ring.dropped(), (1, 0));
        let mut output = Vec::new();
        while let Some(window) = ring.flush() {
            output.extend(window.microphone);
        }
        assert_eq!(output.len(), 105);
        assert_eq!(&output[..3], &[1; 3]);
        assert!(output[3..100].iter().all(|&sample| sample == 0));
        assert_eq!(&output[100..], &[2; 5]);
    }

    // Beyond Meetily's tests: frames placed by their times, and a stalled track.

    #[test]
    fn frames_are_placed_by_their_times_whatever_order_they_come_in() {
        let mut ring = Alignment::new(Duration::from_millis(10), Duration::from_millis(100));
        let frame = |first: u64, count: u64| Frame {
            pcm: (first..first + count).map(marked).collect(),
            at: Duration::from_nanos(first * SAMPLE_NANOS),
        };
        // The system's frames come in larger and later than the microphone's.
        ring.push(MICROPHONE, frame(0, 100));
        ring.push(MICROPHONE, frame(100, 100));
        assert!(ring.next_window().is_none(), "the system is waited for");
        ring.push(SYSTEM, frame(0, 441));
        let window = ring.next_window().unwrap();
        assert_eq!(window.at, Duration::ZERO);
        assert_eq!(window.microphone, window.system, "sample against sample");
        assert_eq!(window.microphone, (0..160).map(marked).collect::<Vec<_>>());
        assert!(ring.next_window().is_none(), "the microphone has not reached the next window's end");
    }

    #[test]
    fn a_stalled_track_never_stops_the_other() {
        let mut ring = Alignment::default();
        let mut windows = Vec::new();
        // Five seconds of microphone in 10 ms frames; the system sends nothing.
        for frame in 0..500u64 {
            ring.push(MICROPHONE, Frame { pcm: vec![7; 160], at: Duration::from_millis(frame * 10) });
            windows.extend(std::iter::from_fn(|| ring.next_window()));
        }
        assert_eq!(windows.len(), 6, "every window that the microphone is a second past went out");
        assert!(windows.iter().all(|window| window.microphone == vec![7; 9_600] && window.system == vec![0; 9_600]));
        assert_eq!(windows[5].at, Duration::from_millis(3_000));
        assert_eq!(windows[0].mixed(), vec![7; 9_600]);
    }

    #[test]
    fn the_mix_is_clipped_at_the_ends_of_the_range() {
        let window =
            Window { at: Duration::ZERO, microphone: vec![30_000, -30_000, 100], system: vec![10_000, -10_000, -50] };
        assert_eq!(window.mixed(), vec![i16::MAX, i16::MIN, 50]);
    }
}
