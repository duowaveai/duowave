//! The meeting's sound, on a thread of its own: each track placed on the meeting's clock, the microphone through the
//! echo canceller, both cut into pieces for recognition and saved, a checkpoint every so often.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use duowave_dictation::pieces::{Cutter, Piece};
use duowave_hearing::SAMPLE_RATE;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::live::Job;
use super::Event;
use crate::checkpoints::Recorder;
use crate::echo::Aligner;
use crate::transcript::Who;

/// What the program hands the sound's thread.
pub(crate) enum Input {
    /// A track's frame: its first sample's time on the meeting's clock.
    Sound { who: Who, pcm: Vec<i16>, at: Duration },
    /// The meeting ends: the last pieces, the tracks' ends, the last write.
    Finish,
    /// The meeting was dropped without its finish: what was recorded is written, and the meeting stays
    /// `recording` for [`crate::checkpoints::restore`] to find.
    Abandon,
}

/// A time on the meeting's clock as a sample: one is 62.5 µs at 16 kHz.
fn sample_at(at: Duration) -> u64 {
    ((at.as_nanos() + 31_250) / 62_500) as u64
}

fn ms(samples: u64) -> u64 {
    samples * 1000 / u64::from(SAMPLE_RATE)
}

pub(crate) struct Sound {
    pub(super) recorder: Recorder,
    /// Each track's cutter, by [`Who::index`].
    pub(super) cutters: [Cutter; 2],
    pub(super) aligner: Aligner,
    /// How far each track is placed on the meeting's clock, in samples.
    pub(super) placed: [u64; 2],
    /// How far each track went on into its cutter and its file (the microphone waits in the aligner).
    pub(super) fed: [u64; 2],
    pub(super) jobs: UnboundedSender<Job>,
    pub(super) waiting: Arc<AtomicUsize>,
    /// The recognised segments' lines, for the next checkpoint.
    pub(super) lines: Arc<Mutex<Vec<u8>>>,
    pub(super) events: UnboundedSender<Event>,
    /// Samples between checkpoints, and where the next one is due.
    pub(super) every: u64,
    pub(super) next_checkpoint: u64,
    /// Whether saving failed: told once.
    pub(super) saving_failed: bool,
}

impl Sound {
    /// The thread's work, until the meeting ends or is dropped.
    pub(crate) fn run(mut self, input: Receiver<Input>, done: oneshot::Sender<io::Result<[u64; 2]>>) {
        while let Ok(order) = input.recv() {
            match order {
                Input::Sound { who, pcm, at } => self.take(who, &pcm, at),
                Input::Finish => {
                    let _ = done.send(self.finish());
                    return;
                }
                Input::Abandon => break,
            }
        }
        self.checkpoint();
    }

    /// A frame of a track, put where it belongs on the meeting's clock. A gap before it (the track gave no sound for
    /// a while: Windows' loopback while nothing plays) is filled with silence, so the tracks stay on one clock; of a
    /// moment given twice (a capture's re-sync) the first stays.
    fn take(&mut self, who: Who, pcm: &[i16], at: Duration) {
        let at = sample_at(at);
        let placed = self.placed[who.index()];
        if at > placed {
            let silence = vec![0i16; SAMPLE_RATE as usize];
            let mut gap = at - placed;
            while gap > 0 {
                let part = gap.min(silence.len() as u64) as usize;
                self.place(who, &silence[..part]);
                gap -= part as u64;
            }
        }
        let skip = self.placed[who.index()].saturating_sub(at).min(pcm.len() as u64) as usize;
        self.place(who, &pcm[skip..]);
    }

    /// Sound that follows on its track.
    fn place(&mut self, who: Who, pcm: &[i16]) {
        if pcm.is_empty() {
            return;
        }
        self.placed[who.index()] += pcm.len() as u64;
        match who {
            Who::You => {
                let ready = self.aligner.microphone(pcm);
                self.feed(Who::You, &ready);
            }
            Who::Others => {
                self.feed(Who::Others, pcm);
                let ready = self.aligner.system(pcm);
                self.feed(Who::You, &ready);
            }
        }
    }

    /// Sound ready for its cutter and its file.
    fn feed(&mut self, who: Who, pcm: &[i16]) {
        if pcm.is_empty() {
            return;
        }
        if let Err(error) = self.recorder.push(who, pcm) {
            self.failed(error);
        }
        for piece in self.cutters[who.index()].push(pcm) {
            self.send(who, piece);
        }
        self.fed[who.index()] += pcm.len() as u64;
        let length = self.fed[0].max(self.fed[1]);
        if length >= self.next_checkpoint {
            self.checkpoint();
            self.next_checkpoint = (length / self.every + 1) * self.every;
        }
    }

    fn send(&mut self, who: Who, piece: Piece) {
        self.waiting.fetch_add(1, Ordering::SeqCst);
        if self.jobs.send(Job { who, piece }).is_err() {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// The new pages and lines onto the disk.
    fn checkpoint(&mut self) {
        let lines = std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner));
        self.recorder.lines(lines);
        match self.recorder.checkpoint() {
            Ok(()) => {
                let _ = self.events.send(Event::Checkpoint { length_ms: ms(self.fed[0].max(self.fed[1])) });
            }
            Err(error) => self.failed(error),
        }
    }

    /// Saving failed: the program is told once; what was not written waits for the next checkpoint.
    fn failed(&mut self, error: io::Error) {
        tracing::warn!(target: "meetings", "the meeting could not be saved: {error}");
        if !self.saving_failed {
            self.saving_failed = true;
            let _ = self.events.send(Event::SavingFailed { error: error.to_string() });
        }
    }

    /// The end: the microphone's sound held for its reference, the last pieces, the tracks' ends and the last write.
    /// The pieces' channel closes with the thread, so recognition finishes the queue and stops.
    fn finish(mut self) -> io::Result<[u64; 2]> {
        let ready = self.aligner.finish();
        self.feed(Who::You, &ready);
        for who in Who::BOTH {
            if let Some(piece) = self.cutters[who.index()].finish() {
                self.send(who, piece);
            }
        }
        let lines = std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner));
        self.recorder.lines(lines);
        self.recorder.finish()
    }
}
