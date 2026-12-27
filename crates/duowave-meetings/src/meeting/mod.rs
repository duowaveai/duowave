//! One meeting: the program's two tracks in, the transcript out.
//!
//! The program pushes each track's frames as its capture gives them, timed on one clock ([`Meeting::push`]):
//! [`Who::You`], the microphone, and [`Who::Others`], what the computer plays. Each track is placed on the meeting's
//! clock (a gap filled with silence, a moment given twice taken once), the microphone goes through the echo canceller
//! with the system's sound as its reference ([`crate::echo`]), then each track is cut into pieces on pauses on its own
//! (the dictation's cutter with a call's longer pieces, [`call_cutting`]) and saved ([`crate::checkpoints`]).
//!
//! Each piece is recognised with word times while the meeting goes, one at a time and in the order they were cut,
//! and becomes a segment on the meeting's clock that goes out at once as an [`Event::Segment`] for a live transcript:
//! when the meeting ends, only its last pieces are left. [`Meeting::finish`] gives the transcript by time, with the
//! others' voice heard by the microphone taken out.
//!
//! The sound's work (placing, echo, cutting, encoding, saving) runs on a thread of its own, so [`Meeting::push`] only
//! hands the frame over and may be called from a capture's callback; recognition runs as a task on the program's
//! Tokio runtime.

mod live;
mod sound;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use duowave_dictation::pieces::{Cutter, Cutting};
use duowave_hearing::echo::{EchoCanceller, NoEcho};
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::vad::vad_engine::VadEngine;
use duowave_hearing::SAMPLE_RATE;
use tokio::sync::{mpsc as channel, oneshot};
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};

use self::live::{Live, Recognition};
use self::sound::{Input, Sound};
use crate::checkpoints::{self, MeetingInfo, Recorded, Recorder, State};
use crate::echo::{Aligner, EchoRule};
use crate::transcript::{Segment, Who};

/// Where a call's tracks are cut: longer pieces than dictation's, since a call is read afterwards and a cut
/// mid-sentence costs more than a late line. A pause of 0.8 s ends a piece; one is cut by force at 25 s, under
/// Whisper's 30 s window; a piece with less than 0.2 s of speech (a click, a cough) is no piece.
pub fn call_cutting() -> Cutting {
    Cutting {
        pause: Duration::from_millis(800),
        longest: Duration::from_secs(25),
        lead_in: Duration::from_millis(300),
        least_speech: Duration::from_millis(200),
        threshold: 0.5,
    }
}

/// How a meeting goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Where each track is cut: [`call_cutting`].
    pub cutting: Cutting,
    /// The meeting's language when the person chose one: it stands for the pieces whose language the recognizer does
    /// not say, and for the meeting's. None: the language most of the transcript is in.
    pub language: Option<String>,
    /// How often what was recorded is made safe on disk, on the meeting's clock: a crash loses at most this much.
    pub checkpoint_every: Duration,
    /// Each track's Opus bitrate, bits a second: 24 kbit/s is about 11 MB an hour a track.
    pub bitrate: u32,
    /// The echo fallback on the transcript.
    pub echo: EchoRule,
    /// How long the microphone's sound waits for the system's sound of the same moment, the echo canceller's
    /// reference, before it goes on without it.
    pub reference_wait: Duration,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cutting: call_cutting(),
            language: None,
            checkpoint_every: Duration::from_secs(30),
            bitrate: 24_000,
            echo: EchoRule::default(),
            reference_wait: Duration::from_millis(500),
        }
    }
}

/// What a meeting tells the program's interface while it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new line of the live transcript.
    Segment(Segment),
    /// The `You` line `id`, shown before, holds the others' voice heard by the microphone (speakers instead of
    /// headphones): the live transcript shows `kept` in its place, or drops the line when it is None.
    Echo { id: u32, kept: Option<Segment> },
    /// A piece could not be recognised: the transcript misses it, its sound is in the recording. `error` is the
    /// recognizer's.
    NotRecognized { who: Who, start_ms: u64, end_ms: u64, error: String },
    /// A checkpoint: what was recorded up to `length_ms` is safe on disk.
    Checkpoint { length_ms: u64 },
    /// The recording could not be written (the disk is full, say): told once. What was not written waits in memory
    /// for the next checkpoint; the live transcript goes on.
    SavingFailed { error: String },
    /// [`Meeting::finish`] was called: `pieces` are left to recognise.
    Finishing { pieces: usize },
}

/// Why a meeting could not start or finish.
#[derive(Debug, thiserror::Error)]
pub enum MeetingError {
    /// [`Meeting::start`] runs inside a Tokio runtime, which recognition runs on.
    #[error("a meeting starts inside a Tokio runtime, and there is none here")]
    NoRuntime,
    /// The folder could not be written; `AlreadyExists`: it holds a meeting already.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The sound's thread is gone.
    #[error("the meeting's sound stopped")]
    SoundStopped,
    /// The recognition task is gone.
    #[error("the meeting's recognition stopped: {0}")]
    RecognitionStopped(String),
}

/// Where a track's sound goes in: a meeting's [`Meeting::push`] for a capture thread of its own. Sound pushed after
/// the meeting's finish began is not the meeting's.
#[derive(Debug, Clone)]
pub struct Inlet(mpsc::Sender<Input>);

impl Inlet {
    /// See [`Meeting::push`].
    pub fn push(&self, who: Who, pcm: &[i16], at: Duration) {
        let _ = self.0.send(Input::Sound { who, pcm: pcm.to_vec(), at });
    }
}

/// Tells the sound's thread when the meeting is dropped without its finish.
struct Abandon(mpsc::Sender<Input>);

impl Drop for Abandon {
    fn drop(&mut self) {
        let _ = self.0.send(Input::Abandon);
    }
}

/// A meeting being recorded. Dropped without [`Meeting::finish`], recognition stops, what was recorded is written,
/// and the folder stays `recording` for [`checkpoints::restore`].
pub struct Meeting {
    input: mpsc::Sender<Input>,
    done: oneshot::Receiver<io::Result<[u64; 2]>>,
    recognition: JoinHandle<Live>,
    cancel: DropGuard,
    events: channel::UnboundedSender<Event>,
    waiting: Arc<AtomicUsize>,
    info: MeetingInfo,
    folder: PathBuf,
    abandon: Abandon,
}

impl Meeting {
    /// Starts a meeting into `folder` (created when missing; one that holds a meeting already is refused), with the
    /// microphone's sound as it is ([`NoEcho`]). Recognition comes as the program's [`Recognizer`], voice activity
    /// as its [`VadEngine`]. Inside a Tokio runtime. The events go out on the receiver.
    pub fn start(
        folder: impl Into<PathBuf>,
        recognizer: Arc<dyn Recognizer>,
        vad: &dyn VadEngine,
        settings: Settings,
    ) -> Result<(Meeting, channel::UnboundedReceiver<Event>), MeetingError> {
        Meeting::start_with_canceller(folder, recognizer, vad, Box::new(NoEcho), settings)
    }

    /// [`Meeting::start`] with an echo canceller for the microphone's sound.
    pub fn start_with_canceller(
        folder: impl Into<PathBuf>,
        recognizer: Arc<dyn Recognizer>,
        vad: &dyn VadEngine,
        canceller: Box<dyn EchoCanceller>,
        settings: Settings,
    ) -> Result<(Meeting, channel::UnboundedReceiver<Event>), MeetingError> {
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| MeetingError::NoRuntime)?;
        let folder = folder.into();
        let language = settings.language.as_deref().and_then(duowave_hearing::language::normalize);
        let info = MeetingInfo {
            id: uuid::Uuid::new_v4().simple().to_string(),
            started: Local::now().fixed_offset(),
            ended: None,
            language: language.clone(),
            state: State::Recording,
            length_ms: 0,
            summary_template: None,
        };
        let recorder = Recorder::create(&folder, &info, settings.bitrate)?;

        let (events, receiver) = channel::unbounded_channel();
        let (jobs, pieces) = channel::unbounded_channel();
        let lines = Arc::default();
        let waiting = Arc::new(AtomicUsize::new(0));
        let cancel = CancellationToken::new();
        let recognition = runtime.spawn(live::recognize(
            pieces,
            Recognition {
                recognizer,
                cancel: cancel.clone(),
                events: events.clone(),
                lines: Arc::clone(&lines),
                waiting: Arc::clone(&waiting),
                language,
                rule: settings.echo,
            },
        ));
        let cancel = cancel.drop_guard();
        let every = (settings.checkpoint_every.as_secs_f64() * f64::from(SAMPLE_RATE)).round().max(1.0) as u64;
        let sound = Sound {
            recorder,
            cutters: [Cutter::new(vad, settings.cutting), Cutter::new(vad, settings.cutting)],
            aligner: Aligner::new(canceller, settings.reference_wait),
            placed: [0; 2],
            fed: [0; 2],
            jobs,
            waiting: Arc::clone(&waiting),
            lines,
            events: events.clone(),
            every,
            next_checkpoint: every,
            saving_failed: false,
        };
        let (input, orders) = mpsc::channel();
        let (finished, done) = oneshot::channel();
        std::thread::Builder::new().name("meeting-sound".into()).spawn(move || sound.run(orders, finished))?;
        let abandon = Abandon(input.clone());
        Ok((Meeting { input, done, recognition, cancel, events, waiting, info, folder, abandon }, receiver))
    }

    /// The meeting's id.
    pub fn id(&self) -> &str {
        &self.info.id
    }

    /// Its folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Its card as it was written at the start.
    pub fn info(&self) -> &MeetingInfo {
        &self.info
    }

    /// A track's sound: 16 kHz mono, as capture gives it, and `at`, its first sample's time on the meeting's clock
    /// (zero: when the recording was opened; capture's `Frame::at`). Only hands the frame over.
    pub fn push(&self, who: Who, pcm: &[i16], at: Duration) {
        let _ = self.input.send(Input::Sound { who, pcm: pcm.to_vec(), at });
    }

    /// Where a track's sound goes in, for a capture thread of its own.
    pub fn inlet(&self) -> Inlet {
        Inlet(self.input.clone())
    }

    /// Ends the meeting: the last pieces are recognised (an [`Event::Finishing`] says how many), the tracks end, and
    /// the folder gets the transcript by time with the echo taken out, and `meeting.json` as `finished`.
    pub async fn finish(self) -> Result<Recorded, MeetingError> {
        let ended = Local::now().fixed_offset();
        let Meeting { input, done, recognition, cancel, events, waiting, info, folder, abandon } = self;
        let _ = input.send(Input::Finish);
        let taken = done.await.map_err(|_| MeetingError::SoundStopped)??;
        let _ = events.send(Event::Finishing { pieces: waiting.load(Ordering::SeqCst) });
        let live = recognition.await.map_err(|error| MeetingError::RecognitionStopped(error.to_string()))?;
        drop((cancel, abandon));
        let transcript = live.transcript();
        let tracks_ms = taken[0].max(taken[1]) * 1000 / u64::from(SAMPLE_RATE);
        let info = MeetingInfo {
            ended: Some(ended),
            language: info.language.or_else(|| transcript.language()),
            state: State::Finished,
            length_ms: tracks_ms.max(transcript.end_ms()),
            ..info
        };
        let written = (folder.clone(), info.clone(), transcript.clone());
        tokio::task::spawn_blocking(move || checkpoints::write_final(&written.0, &written.1, &written.2))
            .await
            .map_err(|error| io::Error::other(error.to_string()))??;
        Ok(Recorded { folder, info, transcript, summary: None })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use async_trait::async_trait;
    use duowave_hearing::heard::{Heard, HeardWord};
    use duowave_hearing::vad::energy_vad::EnergyVadEngine;

    use super::*;
    use crate::ogg::stream::{self, tests::tone};

    /// A recognizer that hears a tone's pitch and says the words its script gives that pitch, spread over the loud
    /// part of the piece as a recognizer's word times are; a pitch in `fails` fails.
    struct ByTone {
        script: Vec<(f64, &'static str)>,
        fails: Option<f64>,
    }

    impl ByTone {
        fn new(script: &[(f64, &'static str)]) -> Arc<ByTone> {
            Arc::new(ByTone { script: script.to_vec(), fails: None })
        }
    }

    #[async_trait]
    impl Recognizer for ByTone {
        async fn recognize(&self, pcm: &[i16], rate: u32, words: bool, _: &CancellationToken) -> anyhow::Result<Heard> {
            assert_eq!(rate, 16_000);
            assert!(words, "call notes want word times");
            let loud: Vec<usize> = (0..pcm.len()).filter(|&i| pcm[i].unsigned_abs() > 200).collect();
            let (Some(&first), Some(&last)) = (loud.first(), loud.last()) else { return Ok(Heard::default()) };
            let crossings = pcm[first..=last].windows(2).filter(|pair| (pair[0] >= 0) != (pair[1] >= 0)).count();
            let hz = crossings as f64 / 2.0 / ((last - first) as f64 / 16_000.0);
            let &(pitch, text) =
                self.script.iter().min_by(|a, b| (a.0 - hz).abs().total_cmp(&(b.0 - hz).abs())).expect("a script");
            if self.fails == Some(pitch) {
                anyhow::bail!("the model is not loaded");
            }
            let said: Vec<&str> = text.split_whitespace().collect();
            let (start, end) = (first as f64 / 16_000.0, last as f64 / 16_000.0);
            let step = (end - start) / said.len() as f64;
            let words = said
                .iter()
                .enumerate()
                .map(|(index, word)| {
                    let at = start + step * index as f64;
                    HeardWord { word: word.to_string(), start: at, end: at + step * 0.9 }
                })
                .collect();
            Ok(Heard { text: text.into(), language: Some("en".into()), language_by: None, words })
        }

        fn ready(&self) -> bool {
            true
        }
    }

    const CONTRACT: f64 = 300.0;
    const AGREE: f64 = 700.0;
    const BYE: f64 = 1100.0;

    fn script() -> Vec<(f64, &'static str)> {
        vec![(CONTRACT, "We sign the contract on Friday."), (AGREE, "Sounds good to me."), (BYE, "See you then.")]
    }

    /// A track: `millis` of silence with tones laid in at their times.
    fn track(millis: u64, tones: &[(u64, u64, f64, f64)]) -> Vec<i16> {
        let mut pcm = vec![0i16; (millis * 16) as usize];
        for &(from, length, hz, amplitude) in tones {
            let sound = tone(hz, length, amplitude);
            let at = (from * 16) as usize;
            pcm[at..at + sound.len()].copy_from_slice(&sound);
        }
        pcm
    }

    /// The two tracks of a call: the others say one thing; the speakers' echo of it reaches the microphone 60 ms
    /// later and quieter; the person answers; the others say goodbye.
    fn call() -> (Vec<i16>, Vec<i16>) {
        let others = track(8_500, &[(500, 2_000, CONTRACT, 8_000.0), (6_000, 1_000, BYE, 8_000.0)]);
        let you = track(8_500, &[(560, 2_000, CONTRACT, 2_500.0), (4_000, 1_000, AGREE, 8_000.0)]);
        (you, others)
    }

    /// Pushes both tracks a tenth of a second at a time, as two captures would, from `from_ms` up to `to_ms`.
    fn play(meeting: &Meeting, you: &[i16], others: &[i16], from_ms: u64, to_ms: u64) {
        for at in (from_ms..to_ms).step_by(100) {
            let range = (at * 16) as usize..((at + 100) * 16) as usize;
            meeting.push(Who::Others, &others[range.clone()], Duration::from_millis(at));
            meeting.push(Who::You, &you[range], Duration::from_millis(at));
        }
    }

    fn settings() -> Settings {
        Settings { checkpoint_every: Duration::from_secs(2), ..Settings::default() }
    }

    fn vad() -> EnergyVadEngine {
        EnergyVadEngine::new(-45.0)
    }

    #[tokio::test]
    async fn a_call_becomes_a_transcript_while_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        let (meeting, mut events) =
            Meeting::start(dir.path().join("call"), ByTone::new(&script()), &vad(), settings()).unwrap();
        let (you, others) = call();
        play(&meeting, &you, &others, 0, 4_000);
        // The others' first words come back while the meeting goes on.
        let first = loop {
            match events.recv().await.unwrap() {
                Event::Segment(segment) => break segment,
                Event::Checkpoint { .. } => {}
                other => panic!("{other:?}"),
            }
        };
        assert_eq!((first.who, first.text.as_str()), (Who::Others, "We sign the contract on Friday."));
        assert!(first.start_ms.abs_diff(500) <= 40, "on the meeting's clock: {}", first.start_ms);
        play(&meeting, &you, &others, 4_000, 8_500);
        let recorded = meeting.finish().await.unwrap();

        let lines: Vec<(Who, &str)> =
            recorded.transcript.segments.iter().map(|segment| (segment.who, segment.text.as_str())).collect();
        assert_eq!(
            lines,
            [
                (Who::Others, "We sign the contract on Friday."),
                (Who::You, "Sounds good to me."),
                (Who::Others, "See you then."),
            ],
            "by time, the echo of the others' words left out"
        );
        let answer = &recorded.transcript.segments[1];
        assert!(answer.start_ms.abs_diff(4_000) <= 40 && answer.end_ms.abs_diff(5_000) <= 60, "{answer:?}");
        assert_eq!(answer.words.len(), 4);
        assert_eq!(answer.language.as_deref(), Some("en"));

        let mut seen = vec![first];
        let mut checkpoints = Vec::new();
        let mut finishing = false;
        while let Ok(event) = events.try_recv() {
            match event {
                Event::Segment(segment) => seen.push(segment),
                Event::Checkpoint { length_ms } => checkpoints.push(length_ms),
                Event::Finishing { .. } => finishing = true,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(seen.len(), 3, "the echo was never shown: {seen:?}");
        assert!(finishing);
        assert!(checkpoints.len() >= 3, "a checkpoint every 2 s of the meeting: {checkpoints:?}");

        let info = &recorded.info;
        assert_eq!(info.state, State::Finished);
        assert_eq!(info.length_ms, 8_500);
        assert_eq!(info.language.as_deref(), Some("en"));
        assert!(info.ended.unwrap() >= info.started);
        assert_eq!(checkpoints::read(&recorded.folder).unwrap(), recorded, "the folder holds what finish gave");
        for who in Who::BOTH {
            let track = stream::inspect(&recorded.folder.join(checkpoints::sound_file(who))).unwrap();
            assert!(track.ended);
            assert_eq!(track.length, Duration::from_millis(8_500));
        }
    }

    /// A canceller that hears everything away, and notes whether it ever got the others' voice as its reference.
    #[derive(Default)]
    struct Silencer {
        heard_reference: Arc<AtomicBool>,
    }

    impl EchoCanceller for Silencer {
        fn reference(&mut self, system: &[i16]) {
            if system.iter().any(|&sample| sample != 0) {
                self.heard_reference.store(true, Ordering::SeqCst);
            }
        }

        fn cancel(&mut self, microphone: &mut [i16]) {
            microphone.fill(0);
        }
    }

    #[tokio::test]
    async fn the_echo_canceller_works_on_the_microphone_with_the_system_s_sound_as_reference() {
        let dir = tempfile::tempdir().unwrap();
        let silencer = Silencer::default();
        let heard_reference = Arc::clone(&silencer.heard_reference);
        let (meeting, _events) =
            Meeting::start_with_canceller(dir.path(), ByTone::new(&script()), &vad(), Box::new(silencer), settings())
                .unwrap();
        let (you, others) = call();
        play(&meeting, &you, &others, 0, 8_500);
        let recorded = meeting.finish().await.unwrap();
        assert!(recorded.transcript.segments.iter().all(|segment| segment.who == Who::Others));
        assert_eq!(recorded.transcript.len(), 2);
        assert!(heard_reference.load(Ordering::SeqCst));
        let you = stream::decode(&dir.path().join("you.opus")).unwrap();
        assert!(
            you.iter().all(|&sample| sample.unsigned_abs() < 50),
            "the microphone's file holds the cancelled sound"
        );
    }

    #[tokio::test]
    async fn a_track_s_gap_is_silence_and_a_moment_given_twice_is_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let (meeting, _events) =
            Meeting::start(dir.path(), ByTone::new(&script()), &vad(), Settings::default()).unwrap();
        let inlet = meeting.inlet();
        // The others' track gives no frames from 1 s to 4 s (Windows' loopback while nothing plays)...
        inlet.push(Who::Others, &vec![0; 16_000], Duration::ZERO);
        inlet.push(Who::Others, &vec![0; 16_000], Duration::from_secs(4));
        // ...then a frame that begins 0.3 s before the end of the one before (a capture's re-sync).
        let bye = [vec![0; 4_800], tone(BYE, 1_000, 8_000.0)].concat();
        inlet.push(Who::Others, &bye, Duration::from_millis(4_700));
        inlet.push(Who::Others, &vec![0; 32_000], Duration::from_secs(6));
        meeting.push(Who::You, &vec![0; 128_000], Duration::ZERO);
        let recorded = meeting.finish().await.unwrap();
        assert_eq!(recorded.transcript.len(), 1);
        let bye = &recorded.transcript.segments[0];
        assert_eq!(bye.text, "See you then.");
        assert!(bye.start_ms.abs_diff(5_000) <= 40, "at 5 s, not 2.3 s nor 5.3 s: {}", bye.start_ms);
        assert_eq!(recorded.info.length_ms, 8_000);
    }

    #[tokio::test]
    async fn a_piece_that_fails_is_told_and_the_meeting_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let recognizer = Arc::new(ByTone { script: script(), fails: Some(AGREE) });
        let (meeting, mut events) = Meeting::start(dir.path(), recognizer, &vad(), settings()).unwrap();
        let (you, others) = call();
        play(&meeting, &you, &others, 0, 8_500);
        let recorded = meeting.finish().await.unwrap();
        assert_eq!(recorded.transcript.len(), 2, "the others' two lines");
        let mut failed = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Event::NotRecognized { who, start_ms, error, .. } = event {
                failed.push((who, start_ms, error));
            }
        }
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, Who::You);
        assert!(failed[0].1 < 4_000 && failed[0].2.contains("not loaded"), "{failed:?}");
    }

    /// Copies a meeting's folder as a crash would leave it.
    fn snapshot(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }

    #[tokio::test]
    async fn a_meeting_cut_by_a_crash_is_restored_from_its_last_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, crashed) = (dir.path().join("live"), dir.path().join("crashed"));
        let (meeting, mut events) = Meeting::start(&folder, ByTone::new(&script()), &vad(), settings()).unwrap();
        let (you, others) = call();
        play(&meeting, &you, &others, 0, 4_000);
        while !matches!(events.recv().await, Some(Event::Segment(_))) {}
        // The next checkpoint after the first line was recognised writes it.
        play(&meeting, &you, &others, 4_000, 6_000);
        while !matches!(events.recv().await, Some(Event::Checkpoint { length_ms }) if length_ms >= 6_000) {}
        snapshot(&folder, &crashed);
        play(&meeting, &you, &others, 6_000, 8_500);
        let finished = meeting.finish().await.unwrap();
        assert_eq!(finished.transcript.len(), 3);

        assert!(checkpoints::needs_restore(&crashed).unwrap());
        let restored = checkpoints::restore(&crashed).unwrap();
        assert_eq!(restored.info.state, State::Cut);
        assert_eq!(restored.info.id, finished.info.id);
        let texts: Vec<&str> = restored.transcript.segments.iter().map(|segment| segment.text.as_str()).collect();
        assert_eq!(texts[0], "We sign the contract on Friday.");
        assert!(!texts.contains(&"See you then."), "said after the checkpoint");
        assert!((5_900..=6_000).contains(&restored.info.length_ms), "{}", restored.info.length_ms);
    }

    #[test]
    fn a_meeting_needs_a_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let started = Meeting::start(dir.path(), ByTone::new(&script()), &vad(), Settings::default());
        assert!(matches!(started, Err(MeetingError::NoRuntime)));
        assert!(!dir.path().join(checkpoints::MEETING_FILE).exists(), "nothing written");
    }
}
