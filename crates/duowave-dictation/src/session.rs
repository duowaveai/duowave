//! One dictation: the microphone's sound in, the text out (docs/plans/dictation.md, Д1). The sound is cut into pieces
//! on pauses ([`crate::pieces`]) and each piece is recognized as soon as it is cut, while the person is still talking,
//! one at a time and in order, so after a minute of dictation only the last piece is left at the end. The pieces are
//! joined with the language pack's rules ([`crate::joining`]); the text so far goes out as an [`Event::Text`] after
//! each piece.
//!
//! The dictation finishes on [`Control::Finish`]: [`Settings::tail`] more of sound is taken so the last syllable is not
//! lost, then the rest is recognized. [`Control::Cancel`] drops it: nothing more is recognized and no text comes back.
//! It also finishes at [`Settings::ceiling`], with an [`Event::CeilingSoon`] [`Settings::warning`] before.

use std::sync::Arc;
use std::time::Duration;

use duowave_hearing::heard::Heard;
use duowave_hearing::level::{dbfs, levels};
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::vad::vad_engine::VadEngine;
use duowave_hearing::SAMPLE_RATE;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::joining::{Joiner, Rules};
use crate::pieces::{Cutter, Cutting, Piece};

/// How a dictation goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub cutting: Cutting,
    pub rules: Rules,
    /// The language the person dictates in: its pack serves the pieces whose language the model does not say.
    pub language: Option<String>,
    /// Sound taken after the finish.
    pub tail: Duration,
    /// The longest dictation.
    pub ceiling: Duration,
    /// How long before the ceiling the warning comes.
    pub warning: Duration,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cutting: Cutting::default(),
            rules: Rules::default(),
            language: None,
            tail: Duration::from_millis(200),
            ceiling: Duration::from_secs(10 * 60),
            warning: Duration::from_secs(30),
        }
    }
}

/// What the program tells a dictation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// The key was let go (or pressed the second time, or the stop button): finish and give the text.
    Finish,
    /// Esc, or the key was part of a shortcut: drop everything.
    Cancel,
}

/// What a dictation tells the program's interface while it goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The microphone's level in dBFS, about twenty times a second.
    Level(f32),
    /// The text so far, after another piece was recognized.
    Text(String),
    /// The ceiling is near.
    CeilingSoon { left: Duration },
    /// Finishing: the tail and the last piece.
    Finishing,
}

/// How a dictation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Finished,
    /// It reached the ceiling.
    Ceiling,
    /// The microphone stopped giving sound.
    MicrophoneClosed,
}

/// A finished dictation.
#[derive(Debug, Clone, PartialEq)]
pub struct Dictated {
    /// Empty when nothing was said ([`Dictated::speech`] is false) or everything said was taken back.
    pub text: String,
    /// Whether any speech was heard.
    pub speech: bool,
    /// The language of the last recognized piece, or the one the person dictates in.
    pub language: Option<String>,
    /// How long the microphone was listened to.
    pub listened: Duration,
    pub words: usize,
    pub ended: Ended,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DictationError {
    #[error("the dictation was cancelled")]
    Cancelled,
    #[error("recognition failed: {0}")]
    Recognition(String),
}

fn samples(duration: Duration) -> u64 {
    (duration.as_secs_f64() * f64::from(SAMPLE_RATE)).round() as u64
}

/// The text kept while pieces come back.
struct Text<'a> {
    joiner: Joiner,
    language: Option<String>,
    settings: &'a Settings,
    events: &'a mpsc::UnboundedSender<Event>,
}

impl Text<'_> {
    fn heard(&mut self, heard: Heard, forced: bool) {
        let language = heard
            .language
            .as_deref()
            .and_then(duowave_hearing::language::normalize)
            .or_else(|| self.settings.language.clone());
        let pack = language.as_deref().and_then(duowave_hearing::packs::for_language);
        self.joiner.push(&heard.text, forced, language.as_deref(), pack.as_deref());
        if language.is_some() {
            self.language = language;
        }
        let _ = self.events.send(Event::Text(self.joiner.text()));
    }
}

/// Recognizes the pieces one at a time, in order; the first failure ends it.
async fn recognize_in_order(
    mut pieces: mpsc::UnboundedReceiver<Piece>,
    heard: mpsc::UnboundedSender<Result<(Heard, bool), String>>,
    recognizer: Arc<dyn Recognizer>,
    cancel: CancellationToken,
) {
    while let Some(piece) = pieces.recv().await {
        let result = tokio::select! {
            result = recognizer.recognize(&piece.pcm, SAMPLE_RATE, false, &cancel) => result,
            _ = cancel.cancelled() => return,
        };
        match result {
            Ok(said) => {
                if heard.send(Ok((said, piece.forced))).is_err() {
                    return;
                }
            }
            Err(error) => {
                let _ = heard.send(Err(format!("{error:#}")));
                return;
            }
        }
    }
}

/// The sound taken: cut into pieces sent to recognition, the level, the ceiling.
struct Intake<'a> {
    cutter: Cutter,
    to_recognize: Option<mpsc::UnboundedSender<Piece>>,
    events: &'a mpsc::UnboundedSender<Event>,
    taken: u64,
    level_due: u64,
    ceiling: u64,
    warn_at: u64,
    warned: bool,
}

impl Intake<'_> {
    /// Takes sound up to the ceiling; whether the ceiling is reached.
    fn take(&mut self, pcm: &[i16]) -> bool {
        let room = (self.ceiling - self.taken.min(self.ceiling)) as usize;
        let pcm = &pcm[..pcm.len().min(room)];
        self.taken += pcm.len() as u64;
        if self.taken >= self.level_due && !pcm.is_empty() {
            self.level_due = self.taken + u64::from(SAMPLE_RATE / 20);
            let _ = self.events.send(Event::Level(dbfs(levels(pcm).rms) as f32));
        }
        for piece in self.cutter.push(pcm) {
            if let Some(to_recognize) = &self.to_recognize {
                let _ = to_recognize.send(piece);
            }
        }
        if !self.warned && self.taken >= self.warn_at {
            self.warned = true;
            let left = (self.ceiling - self.taken.min(self.ceiling)) as f64 / f64::from(SAMPLE_RATE);
            let _ = self.events.send(Event::CeilingSoon { left: Duration::from_secs_f64(left) });
        }
        self.taken >= self.ceiling
    }

    /// The last piece goes to recognition, and nothing after it.
    fn close(&mut self) {
        if let (Some(piece), Some(to_recognize)) = (self.cutter.finish(), &self.to_recognize) {
            let _ = to_recognize.send(piece);
        }
        self.to_recognize = None;
    }
}

/// One dictation, from the first sound to the text. `frames`: the microphone's sound, 16 kHz mono, as it comes;
/// `control`: the program's finish or cancel; `events`: for its interface.
pub async fn dictate(
    mut frames: mpsc::Receiver<Vec<i16>>,
    mut control: mpsc::UnboundedReceiver<Control>,
    events: mpsc::UnboundedSender<Event>,
    recognizer: Arc<dyn Recognizer>,
    vad: &dyn VadEngine,
    settings: &Settings,
) -> Result<Dictated, DictationError> {
    let cancel = CancellationToken::new();
    let _cancel_on_drop = cancel.clone().drop_guard();
    let (to_recognize, pieces) = mpsc::unbounded_channel();
    let (heard_tx, mut heard) = mpsc::unbounded_channel();
    let worker = tokio::spawn(recognize_in_order(pieces, heard_tx, recognizer, cancel.clone()));
    let mut text = Text { joiner: Joiner::new(settings.rules), language: None, settings, events: &events };
    let ceiling = samples(settings.ceiling);
    let mut intake = Intake {
        cutter: Cutter::new(vad, settings.cutting),
        to_recognize: Some(to_recognize),
        events: &events,
        taken: 0,
        level_due: 0,
        ceiling,
        warn_at: ceiling.saturating_sub(samples(settings.warning)),
        warned: false,
    };
    let mut control_open = true;

    let mut ended = loop {
        tokio::select! {
            biased;
            order = control.recv(), if control_open => match order {
                Some(Control::Finish) => break Ended::Finished,
                Some(Control::Cancel) => return Err(DictationError::Cancelled),
                None => control_open = false,
            },
            said = heard.recv() => match said {
                Some(Ok((said, forced))) => text.heard(said, forced),
                Some(Err(error)) => return Err(DictationError::Recognition(error)),
                None => {}
            },
            frame = frames.recv() => match frame {
                Some(pcm) => {
                    if intake.take(&pcm) {
                        break Ended::Ceiling;
                    }
                }
                None => break Ended::MicrophoneClosed,
            },
        }
    };

    let _ = events.send(Event::Finishing);
    if ended == Ended::Finished {
        // What the microphone gave before the finish is the dictation's too.
        while let Ok(pcm) = frames.try_recv() {
            if intake.take(&pcm) {
                ended = Ended::Ceiling;
                break;
            }
        }
    }
    if ended == Ended::Finished {
        // The tail, by its sound, with a wall clock in case the microphone stalls.
        let mut left = samples(settings.tail);
        let deadline = tokio::time::Instant::now() + settings.tail + Duration::from_millis(400);
        while left > 0 {
            tokio::select! {
                order = control.recv(), if control_open => match order {
                    Some(Control::Cancel) => return Err(DictationError::Cancelled),
                    Some(Control::Finish) => {}
                    None => control_open = false,
                },
                frame = frames.recv() => match frame {
                    Some(pcm) => {
                        let part = &pcm[..pcm.len().min(left as usize)];
                        left -= part.len() as u64;
                        if intake.take(part) {
                            break;
                        }
                    }
                    None => break,
                },
                _ = tokio::time::sleep_until(deadline) => break,
            }
        }
    }
    drop(frames);
    intake.close();

    loop {
        tokio::select! {
            order = control.recv(), if control_open => match order {
                Some(Control::Cancel) => return Err(DictationError::Cancelled),
                Some(Control::Finish) => {}
                None => control_open = false,
            },
            said = heard.recv() => match said {
                Some(Ok((said, forced))) => text.heard(said, forced),
                Some(Err(error)) => return Err(DictationError::Recognition(error)),
                None => break,
            },
        }
    }
    let _ = worker.await;
    let joined = text.joiner.text();
    Ok(Dictated {
        words: joined.split_whitespace().count(),
        text: joined,
        speech: intake.cutter.heard_speech(),
        language: text.language.or_else(|| settings.language.clone()),
        listened: intake.cutter.taken(),
        ended,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::pieces::tests::{energy, silence, tone};

    /// A recognizer that says what it was told for each piece in turn, and counts the sound it got.
    struct Scripted {
        says: Mutex<Vec<&'static str>>,
        pieces: AtomicUsize,
        delay: Duration,
    }

    impl Scripted {
        fn new(says: &[&'static str]) -> Arc<Scripted> {
            Arc::new(Scripted { says: Mutex::new(says.to_vec()), pieces: AtomicUsize::new(0), delay: Duration::ZERO })
        }
    }

    #[async_trait]
    impl Recognizer for Scripted {
        async fn recognize(&self, pcm: &[i16], _: u32, _: bool, _: &CancellationToken) -> anyhow::Result<Heard> {
            assert!(!pcm.is_empty());
            tokio::time::sleep(self.delay).await;
            self.pieces.fetch_add(1, Ordering::SeqCst);
            let mut says = self.says.lock().unwrap();
            if says.is_empty() {
                anyhow::bail!("the model is not loaded");
            }
            Ok(Heard {
                text: says.remove(0).to_string(),
                language: Some("ru".into()),
                language_by: None,
                words: Vec::new(),
            })
        }

        fn ready(&self) -> bool {
            true
        }
    }

    struct Run {
        frames: mpsc::Sender<Vec<i16>>,
        control: mpsc::UnboundedSender<Control>,
        events: mpsc::UnboundedReceiver<Event>,
        done: tokio::task::JoinHandle<Result<Dictated, DictationError>>,
    }

    fn start(recognizer: Arc<Scripted>, settings: Settings) -> Run {
        let (frames, frames_rx) = mpsc::channel(1024);
        let (control, control_rx) = mpsc::unbounded_channel();
        let (events_tx, events) = mpsc::unbounded_channel();
        let done =
            tokio::spawn(
                async move { dictate(frames_rx, control_rx, events_tx, recognizer, &energy(), &settings).await },
            );
        Run { frames, control, events, done }
    }

    /// Sound as a microphone gives it, a tenth of a second at a time, each taken before the next comes (the dictation
    /// may have stopped taking it).
    async fn say(run: &Run, sound: Vec<i16>) {
        for chunk in sound.chunks(1600) {
            let _ = run.frames.send(chunk.to_vec()).await;
            tokio::task::yield_now().await;
        }
    }

    /// The key let go: the dictation hears it before more sound comes.
    async fn finish(run: &Run) {
        run.control.send(Control::Finish).unwrap();
        tokio::task::yield_now().await;
    }

    #[tokio::test]
    async fn pieces_are_recognized_while_talking_and_joined_at_the_finish() {
        let recognizer = Scripted::new(&["Привет, присылаю договор.", "Посмотри до пятницы."]);
        let mut run = start(recognizer.clone(), Settings::default());
        say(&run, [tone(1500), silence(800)].concat()).await;
        let mut texts = Vec::new();
        while texts.is_empty() {
            if let Some(Event::Text(text)) = run.events.recv().await {
                texts.push(text);
            }
        }
        assert_eq!(texts[0], "Привет, присылаю договор.", "the first piece came back before the finish");
        say(&run, tone(1200)).await;
        finish(&run).await;
        say(&run, tone(300)).await;
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!(dictated.text, "Привет, присылаю договор. Посмотри до пятницы.");
        assert_eq!(dictated.words, 6);
        assert!(dictated.speech);
        assert_eq!(dictated.language.as_deref(), Some("ru"));
        assert_eq!(dictated.ended, Ended::Finished);
        assert_eq!(recognizer.pieces.load(Ordering::SeqCst), 2);
        let listened = dictated.listened.as_secs_f64();
        assert!((3.6..3.75).contains(&listened), "only 0.2 s of the tail is taken: {listened}");
    }

    #[tokio::test]
    async fn a_dictation_of_silence_recognizes_nothing() {
        let recognizer = Scripted::new(&[]);
        let run = start(recognizer.clone(), Settings::default());
        say(&run, silence(3000)).await;
        finish(&run).await;
        drop(run.frames);
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!(dictated.text, "");
        assert!(!dictated.speech);
        assert_eq!(recognizer.pieces.load(Ordering::SeqCst), 0, "silence never reaches the model");
    }

    #[tokio::test]
    async fn a_cancelled_dictation_gives_no_text() {
        let recognizer = Scripted::new(&["Секрет."]);
        let run = start(recognizer, Settings::default());
        say(&run, tone(1000)).await;
        run.control.send(Control::Cancel).unwrap();
        assert_eq!(run.done.await.unwrap(), Err(DictationError::Cancelled));
    }

    #[tokio::test]
    async fn the_ceiling_finishes_a_dictation_after_a_warning() {
        let recognizer = Scripted::new(&["Раз.", "Два."]);
        let settings =
            Settings { ceiling: Duration::from_secs(3), warning: Duration::from_secs(1), ..Settings::default() };
        let mut run = start(recognizer, settings);
        say(&run, [tone(1000), silence(700), tone(3000)].concat()).await;
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!(dictated.ended, Ended::Ceiling);
        assert_eq!(dictated.text, "Раз. Два.");
        assert!((2.99..3.01).contains(&dictated.listened.as_secs_f64()));
        let mut warned = false;
        while let Ok(event) = run.events.try_recv() {
            warned |= matches!(event, Event::CeilingSoon { .. });
        }
        assert!(warned);
    }

    #[tokio::test]
    async fn a_recognition_failure_ends_the_dictation() {
        let recognizer = Scripted::new(&[]);
        let run = start(recognizer, Settings::default());
        say(&run, [tone(1000), silence(700)].concat()).await;
        let result = run.done.await.unwrap();
        assert!(
            matches!(result, Err(DictationError::Recognition(ref why)) if why.contains("not loaded")),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn the_microphone_closing_finishes_with_what_was_said() {
        let recognizer = Scripted::new(&["Всё."]);
        let run = start(recognizer, Settings::default());
        say(&run, tone(800)).await;
        drop(run.frames);
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!(dictated.ended, Ended::MicrophoneClosed);
        assert_eq!(dictated.text, "Всё.");
    }
}
