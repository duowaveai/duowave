//! One dictation: the microphone's sound in, the text out (docs/plans/dictation.md, Д1). The sound is cut into pieces
//! on pauses ([`crate::pieces`]) and each piece is recognized as soon as it is cut, while the person is still talking,
//! [`Settings::at_once`] at a time, so after a minute of dictation only the last piece is left at the end. Whatever
//! comes back first, the pieces are joined in the order they were said, with the language pack's rules
//! ([`crate::joining`]); the text so far goes out as an [`Event::Text`] after each piece.
//!
//! A recognizer that hears while one speaks ([`Recognizer::line`]) is given the open piece as it grows, once there is a
//! voice in it: its words are in the text at once, and may change until the piece is known. A piece its line loses is
//! recognized whole, as any other.
//!
//! A microphone that was opened does not hear yet: a Bluetooth headset gives nothing, or zeros, for a few tenths of a
//! second. [`Event::Hearing`] comes with its first real sound: that is when the program may say «speak».
//!
//! The dictation finishes on [`Control::Finish`]: [`Settings::tail`] more of sound is taken so the last syllable is not
//! lost, then [`Event::Closed`] says that the microphone may be closed, and the rest is recognized.
//! [`Control::Cancel`] drops it: nothing more is recognized and no text comes back. It also finishes at
//! [`Settings::ceiling`], with an [`Event::CeilingSoon`] [`Settings::warning`] before, and when the microphone gives no
//! sound at all any more ([`NO_SOUND`]: headphones that went away).
//!
//! All the sound also goes to a [`Keep`], as it was taken, so a program can save it. A piece that could not be
//! recognized does not stop the listening: the person speaks on, all of it is kept, and the failure is told at the end.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use duowave_hearing::heard::Heard;
use duowave_hearing::level::{dbfs, levels};
use duowave_hearing::line::{self, Coming, Line};
use duowave_hearing::recognizer::Recognizer;
use duowave_hearing::vad::vad_engine::VadEngine;
use duowave_hearing::SAMPLE_RATE;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::joining::{after, Joiner, Rules};
use crate::pieces::{Cutter, Cutting, Piece};

/// How a dictation goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub cutting: Cutting,
    pub rules: Rules,
    /// The language the person dictates in: its pack serves the pieces whose language the model does not say.
    pub language: Option<String>,
    /// Sound taken after the finish. A Bluetooth microphone's sound comes later than it was said: it needs a longer one.
    pub tail: Duration,
    /// How many pieces are recognized at a time: one for a model on this computer, a few for a cloud.
    pub at_once: usize,
    /// The longest dictation.
    pub ceiling: Duration,
    /// How long before the ceiling the warning comes.
    pub warning: Duration,
    /// The words as they are said, where the recognizer hears them so. Not for a sound recorded before: it comes all at
    /// once.
    pub as_said: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cutting: Cutting::default(),
            rules: Rules::default(),
            language: None,
            tail: Duration::from_millis(200),
            at_once: 1,
            ceiling: Duration::from_secs(30 * 60),
            warning: Duration::from_secs(30),
            as_said: true,
        }
    }
}

/// A microphone that gave sound and then gives none at all for this long is gone.
pub const NO_SOUND: Duration = Duration::from_secs(3);
/// The same before its first sound: the system may be asking the person about the microphone.
pub const NO_SOUND_YET: Duration = Duration::from_secs(60);
/// A microphone that gives only zeros for this long is taken as hearing: a muted one never gives anything else, and the
/// person must not wait for a sign that does not come.
const ONLY_ZEROS: Duration = Duration::from_millis(1500);

/// Where a dictation's sound is kept as it is taken: 16 kHz mono. It is called between the sound's frames, so it must
/// return at once.
pub trait Keep: Send {
    fn take(&mut self, pcm: &[i16]);
}

/// Keeps nothing.
pub struct KeepNothing;

impl Keep for KeepNothing {
    fn take(&mut self, _: &[i16]) {}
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
    /// The microphone's first real sound: it hears now. Once.
    Hearing,
    /// The microphone's level in dBFS, about twenty times a second.
    Level(f32),
    /// The text so far, after another piece was recognized, or more words of the open one were heard.
    Text(String),
    /// The ceiling is near.
    CeilingSoon { left: Duration },
    /// Finishing: the tail and the last piece.
    Finishing,
    /// The tail is taken: the microphone may be closed.
    Closed,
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
    }

    /// The text so far, with the words not known yet at its end.
    fn show(&self, line: Option<&Line>) {
        let text = self.joiner.text();
        let words = line.map(Line::words).unwrap_or_default();
        let _ = self.events.send(Event::Text(format!("{text}{}", after(&text, &words))));
    }
}

/// A piece to recognize, and its words when they are on their way already.
type Cut = (Piece, Option<Coming>);
/// What was heard in a piece, and whether it was cut by force.
type Said = Result<(Heard, bool), String>;

/// The piece's words: those its line has settled, else it is recognized whole.
async fn hear((piece, coming): Cut, recognizer: &dyn Recognizer, cancel: &CancellationToken) -> Said {
    if let Some(coming) = coming {
        match coming.settled(line::SETTLES_IN).await {
            Ok(heard) => return Ok((heard, piece.forced)),
            Err(error) => {
                tracing::warn!(target: "dictation", "the line lost a piece, it is recognized whole: {error:#}");
            }
        }
    }
    let heard = recognizer.recognize(&piece.pcm, SAMPLE_RATE, false, cancel).await;
    heard.map(|heard| (heard, piece.forced)).map_err(|error| format!("{error:#}"))
}

/// Recognizes the pieces, `at_once` at a time, and gives them back in the order they were cut; the first failure ends it.
async fn recognize_in_order(
    mut pieces: mpsc::UnboundedReceiver<Cut>,
    heard: mpsc::UnboundedSender<Said>,
    recognizer: Arc<dyn Recognizer>,
    at_once: usize,
    cancel: CancellationToken,
) {
    // The pieces asked about, the earliest first. Dropping one of these stops its request.
    let mut asked: VecDeque<AbortOnDrop> = VecDeque::new();
    let mut more = true;
    while more || !asked.is_empty() {
        let result = tokio::select! {
            piece = pieces.recv(), if more && asked.len() < at_once.max(1) => {
                match piece {
                    Some(cut) => {
                        let (recognizer, cancel) = (recognizer.clone(), cancel.clone());
                        let said = async move { hear(cut, recognizer.as_ref(), &cancel).await };
                        asked.push_back(AbortOnDrop(tokio::spawn(said)));
                    }
                    None => more = false,
                }
                continue;
            }
            result = first(&mut asked), if !asked.is_empty() => result,
            _ = cancel.cancelled() => return,
        };
        asked.pop_front();
        let failed = result.is_err();
        if heard.send(result).is_err() || failed {
            return;
        }
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<Said>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The earliest piece's answer.
async fn first(asked: &mut VecDeque<AbortOnDrop>) -> Said {
    match asked.front_mut() {
        Some(piece) => (&mut piece.0).await.unwrap_or_else(|error| Err(error.to_string())),
        None => std::future::pending().await,
    }
}

/// The sound taken: cut into pieces sent to recognition, the level, the ceiling.
struct Intake<'a> {
    cutter: Cutter,
    /// The recognizer's line, when it hears while one speaks.
    line: Option<Line>,
    to_recognize: Option<mpsc::UnboundedSender<Cut>>,
    events: &'a mpsc::UnboundedSender<Event>,
    keep: &'a mut dyn Keep,
    /// The microphone gave a real sound ([`Event::Hearing`] was told).
    hears: bool,
    taken: u64,
    level_due: u64,
    /// The energy of the sound since the last level, and its samples: a level is of all of it, not of its last frame.
    level_of: (f64, u64),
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
        self.keep.take(pcm);
        if !self.hears && (pcm.iter().any(|&sample| sample != 0) || self.taken >= samples(ONLY_ZEROS)) {
            self.hears = true;
            let _ = self.events.send(Event::Hearing);
        }
        self.level_of.0 += levels(pcm).rms.powi(2) * pcm.len() as f64;
        self.level_of.1 += pcm.len() as u64;
        if self.taken >= self.level_due && !pcm.is_empty() {
            self.level_due = self.taken + u64::from(SAMPLE_RATE / 20);
            let (energy, samples) = std::mem::take(&mut self.level_of);
            let _ = self.events.send(Event::Level(dbfs((energy / samples as f64).sqrt()) as f32));
        }
        for piece in self.cutter.push(pcm) {
            self.recognize(piece);
        }
        if let (Some(line), Some(open)) = (self.line.as_mut(), self.cutter.open()) {
            line.grows(open);
        }
        if !self.warned && self.taken >= self.warn_at {
            self.warned = true;
            let left = (self.ceiling - self.taken.min(self.ceiling)) as f64 / f64::from(SAMPLE_RATE);
            let _ = self.events.send(Event::CeilingSoon { left: Duration::from_secs_f64(left) });
        }
        self.taken >= self.ceiling
    }

    fn recognize(&mut self, piece: Piece) {
        let coming = self.line.as_mut().and_then(|line| line.ends(&piece.pcm));
        if let Some(to_recognize) = &self.to_recognize {
            let _ = to_recognize.send((piece, coming));
        }
    }

    /// The last piece goes to recognition, and nothing after it.
    fn close(&mut self) {
        if let Some(piece) = self.cutter.finish() {
            self.recognize(piece);
        }
        self.to_recognize = None;
    }

    /// The earliest piece not known yet is known now.
    fn known(&mut self) {
        if let Some(line) = self.line.as_mut() {
            line.known();
        }
    }
}

/// One dictation, from the first sound to the text. `frames`: the microphone's sound, 16 kHz mono, as it comes;
/// `control`: the program's finish or cancel; `events`: for its interface.
pub async fn dictate(
    frames: mpsc::Receiver<Vec<i16>>,
    control: mpsc::UnboundedReceiver<Control>,
    events: mpsc::UnboundedSender<Event>,
    recognizer: Arc<dyn Recognizer>,
    vad: &dyn VadEngine,
    settings: &Settings,
) -> Result<Dictated, DictationError> {
    dictate_kept(frames, control, events, recognizer, vad, settings, &mut KeepNothing).await
}

/// [`dictate`], with all the sound taken given to `keep` too.
pub async fn dictate_kept(
    mut frames: mpsc::Receiver<Vec<i16>>,
    mut control: mpsc::UnboundedReceiver<Control>,
    events: mpsc::UnboundedSender<Event>,
    recognizer: Arc<dyn Recognizer>,
    vad: &dyn VadEngine,
    settings: &Settings,
    keep: &mut dyn Keep,
) -> Result<Dictated, DictationError> {
    let cancel = CancellationToken::new();
    let _cancel_on_drop = cancel.clone().drop_guard();
    let (to_recognize, pieces) = mpsc::unbounded_channel();
    let (heard_tx, mut heard) = mpsc::unbounded_channel();
    let line = if settings.as_said { recognizer.line() } else { None };
    let worker = tokio::spawn(recognize_in_order(pieces, heard_tx, recognizer, settings.at_once, cancel.clone()));
    let mut text = Text { joiner: Joiner::new(settings.rules), language: None, settings, events: &events };
    let ceiling = samples(settings.ceiling);
    let mut intake = Intake {
        cutter: Cutter::new(vad, settings.cutting),
        line,
        to_recognize: Some(to_recognize),
        events: &events,
        keep,
        hears: false,
        taken: 0,
        level_due: 0,
        level_of: (0.0, 0),
        ceiling,
        warn_at: ceiling.saturating_sub(samples(settings.warning)),
        warned: false,
    };
    let mut control_open = true;
    // The first piece that could not be recognized: told at the end, when the person has said everything.
    let mut failed: Option<String> = None;
    let mut quiet_until = Instant::now() + NO_SOUND_YET;

    let mut ended = loop {
        tokio::select! {
            biased;
            order = control.recv(), if control_open => match order {
                Some(Control::Finish) => break Ended::Finished,
                Some(Control::Cancel) => return Err(DictationError::Cancelled),
                None => control_open = false,
            },
            said = heard.recv(), if failed.is_none() => match said {
                Some(Ok((said, forced))) => {
                    intake.known();
                    text.heard(said, forced);
                    text.show(intake.line.as_ref());
                }
                Some(Err(error)) => failed = Some(error),
                None => failed = Some("the recognition stopped".into()),
            },
            _ = line::changed(&mut intake.line), if failed.is_none() => text.show(intake.line.as_ref()),
            frame = frames.recv() => match frame {
                Some(pcm) => {
                    quiet_until = Instant::now() + NO_SOUND;
                    if intake.take(&pcm) {
                        break Ended::Ceiling;
                    }
                }
                None => break Ended::MicrophoneClosed,
            },
            _ = tokio::time::sleep_until(quiet_until) => break Ended::MicrophoneClosed,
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
        let deadline = Instant::now() + settings.tail + Duration::from_millis(400);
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
    let _ = events.send(Event::Closed);

    while failed.is_none() {
        tokio::select! {
            order = control.recv(), if control_open => match order {
                Some(Control::Cancel) => return Err(DictationError::Cancelled),
                Some(Control::Finish) => {}
                None => control_open = false,
            },
            said = heard.recv() => match said {
                Some(Ok((said, forced))) => {
                    intake.known();
                    text.heard(said, forced);
                    text.show(intake.line.as_ref());
                }
                Some(Err(error)) => failed = Some(error),
                None => break,
            },
        }
    }
    if let Some(error) = failed {
        return Err(DictationError::Recognition(error));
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
    use duowave_hearing::line::Order;
    use tokio::sync::oneshot;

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

    struct Kept(Arc<Mutex<Vec<i16>>>);

    impl Keep for Kept {
        fn take(&mut self, pcm: &[i16]) {
            self.0.lock().unwrap().extend_from_slice(pcm);
        }
    }

    /// Answers after a wait that is shorter for each next piece, and counts how many it was asked at a time.
    struct Overtaking {
        asked: AtomicUsize,
        now: AtomicUsize,
        most: AtomicUsize,
    }

    #[async_trait]
    impl Recognizer for Overtaking {
        async fn recognize(&self, _: &[i16], _: u32, _: bool, _: &CancellationToken) -> anyhow::Result<Heard> {
            let turn = self.asked.fetch_add(1, Ordering::SeqCst);
            let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(9 - turn as u64)).await;
            self.now.fetch_sub(1, Ordering::SeqCst);
            Ok(Heard { text: format!("Раз{turn}."), ..Heard::default() })
        }

        fn ready(&self) -> bool {
            true
        }
    }

    /// Hears while one speaks: the test holds the other end of its line. By phrase it says it had to.
    struct ByLine(Mutex<Option<Line>>);

    #[async_trait]
    impl Recognizer for ByLine {
        async fn recognize(&self, _: &[i16], _: u32, _: bool, _: &CancellationToken) -> anyhow::Result<Heard> {
            Ok(Heard { text: "Распознано целиком.".into(), ..Heard::default() })
        }

        fn ready(&self) -> bool {
            true
        }

        fn line(&self) -> Option<Line> {
            self.0.lock().unwrap().take()
        }
    }

    /// The sound of the phrase the line's end has got, up to the phrase's end or for a while.
    async fn sound_of(hearing: &mut line::Hearing) -> (usize, Option<oneshot::Sender<anyhow::Result<Heard>>>) {
        let mut sound = 0;
        while let Ok(Some(order)) = tokio::time::timeout(Duration::from_millis(50), hearing.next()).await {
            match order {
                Order::Sound(pcm) => sound += pcm.len(),
                Order::End(settled) => return (sound, Some(settled)),
            }
        }
        (sound, None)
    }

    struct Run {
        frames: mpsc::Sender<Vec<i16>>,
        control: mpsc::UnboundedSender<Control>,
        events: mpsc::UnboundedReceiver<Event>,
        done: tokio::task::JoinHandle<Result<Dictated, DictationError>>,
    }

    fn start(recognizer: Arc<dyn Recognizer>, settings: Settings) -> Run {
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

    #[tokio::test(start_paused = true)]
    async fn the_words_show_while_they_are_said_and_a_piece_the_line_loses_is_recognized_whole() {
        async fn text(run: &mut Run) -> String {
            loop {
                if let Some(Event::Text(text)) = run.events.recv().await {
                    return text;
                }
            }
        }
        let (line, mut hearing) = Line::open();
        let mut run = start(Arc::new(ByLine(Mutex::new(Some(line)))), Settings::default());
        say(&run, silence(2000)).await;
        assert_eq!(sound_of(&mut hearing).await.0, 0, "a quiet room goes nowhere");
        say(&run, tone(1000)).await;
        let (sound, end) = sound_of(&mut hearing).await;
        assert!((14_000..=22_000).contains(&sound) && end.is_none(), "the speech and a short lead-in: {sound}");
        hearing.say("посмотри до".into());
        assert_eq!(text(&mut run).await, "посмотри до");
        hearing.say("посмотри до пятницы".into());
        assert_eq!(text(&mut run).await, "посмотри до пятницы");
        say(&run, silence(700)).await;
        let (_, end) = sound_of(&mut hearing).await;
        end.unwrap().send(Ok(Heard { text: "Посмотри до пятницы.".into(), ..Heard::default() })).unwrap();
        assert_eq!(text(&mut run).await, "Посмотри до пятницы.", "settled");
        // The next piece begins: its words stand after the text. Then the line is lost with it.
        say(&run, tone(500)).await;
        sound_of(&mut hearing).await;
        hearing.say("и".into());
        assert_eq!(text(&mut run).await, "Посмотри до пятницы. и");
        drop(hearing);
        finish(&run).await;
        say(&run, silence(300)).await;
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!(dictated.text, "Посмотри до пятницы. Распознано целиком.");
    }

    #[tokio::test]
    async fn a_sound_recorded_before_goes_by_no_line() {
        let (line, mut hearing) = Line::open();
        let recognizer = Arc::new(ByLine(Mutex::new(Some(line))));
        let run = start(recognizer.clone(), Settings { as_said: false, ..Settings::default() });
        say(&run, tone(1000)).await;
        finish(&run).await;
        say(&run, silence(300)).await;
        assert_eq!(run.done.await.unwrap().unwrap().text, "Распознано целиком.");
        assert!(recognizer.0.lock().unwrap().is_some(), "nobody took it");
        assert_eq!(sound_of(&mut hearing).await.0, 0);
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
    async fn after_a_recognition_failure_the_person_speaks_on_and_all_the_sound_is_kept() {
        let (frames, frames_rx) = mpsc::channel(1024);
        let (control, control_rx) = mpsc::unbounded_channel();
        let (events_tx, events) = mpsc::unbounded_channel();
        let kept = Arc::new(Mutex::new(Vec::new()));
        let mut keep = Kept(kept.clone());
        let done = tokio::spawn(async move {
            let settings = Settings::default();
            dictate_kept(frames_rx, control_rx, events_tx, Scripted::new(&[]), &energy(), &settings, &mut keep).await
        });
        let run = Run { frames, control, events, done };
        let sound = [tone(1000), silence(700), tone(900), silence(700)].concat();
        say(&run, sound.clone()).await;
        assert!(!run.done.is_finished(), "a piece failed, and the dictation listens on");
        finish(&run).await;
        drop(run.frames);
        let result = run.done.await.unwrap();
        assert_eq!(*kept.lock().unwrap(), sound);
        assert!(
            matches!(result, Err(DictationError::Recognition(ref why)) if why.contains("not loaded")),
            "{result:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn pieces_recognized_together_come_back_in_the_order_they_were_said() {
        for (at_once, most) in [(1, 1), (3, 3)] {
            let recognizer = Arc::new(Overtaking { asked: 0.into(), now: 0.into(), most: 0.into() });
            let (frames, frames_rx) = mpsc::channel(1024);
            let (_control, control_rx) = mpsc::unbounded_channel();
            let (events_tx, _events) = mpsc::unbounded_channel();
            for _ in 0..5 {
                for chunk in [tone(1000), silence(700)].concat().chunks(1600) {
                    frames.send(chunk.to_vec()).await.unwrap();
                }
            }
            drop(frames);
            let settings = Settings { at_once, ..Settings::default() };
            let dictated =
                dictate(frames_rx, control_rx, events_tx, recognizer.clone(), &energy(), &settings).await.unwrap();
            assert_eq!(dictated.text, "Раз0. Раз1. Раз2. Раз3. Раз4.");
            assert_eq!(recognizer.most.load(Ordering::SeqCst), most);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_microphone_hears_from_its_first_real_sound_and_may_close_after_the_tail() {
        let mut run = start(Scripted::new(&["Да."]), Settings::default());
        say(&run, silence(400)).await;
        tokio::time::sleep(Duration::from_millis(1)).await;
        while let Ok(event) = run.events.try_recv() {
            assert!(!matches!(event, Event::Hearing), "a headset's zeros are not a sound yet");
        }
        say(&run, tone(900)).await;
        finish(&run).await;
        say(&run, tone(300)).await;
        run.done.await.unwrap().unwrap();
        let mut told = Vec::new();
        while let Ok(event) = run.events.try_recv() {
            match event {
                Event::Hearing => told.push("hearing"),
                Event::Finishing => told.push("finishing"),
                Event::Closed => told.push("closed"),
                Event::Text(_) => told.push("text"),
                _ => {}
            }
        }
        assert_eq!(told, ["hearing", "finishing", "closed", "text"]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_level_is_of_all_the_sound_since_the_last_one() {
        let mut run = start(Scripted::new(&[]), Settings::default());
        // 10 ms frames: the loud ones never end a level's 50 ms.
        for _ in 0..10 {
            for frame in [tone(40), silence(10)].concat().chunks(160) {
                run.frames.send(frame.to_vec()).await.unwrap();
            }
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
        let mut heard = Vec::new();
        while let Ok(event) = run.events.try_recv() {
            if let Event::Level(level) = event {
                heard.push(level);
            }
        }
        assert!(heard.len() > 5 && heard.iter().all(|&level| level > -30.0), "{heard:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_muted_microphone_is_taken_as_hearing_after_a_while() {
        let mut run = start(Scripted::new(&[]), Settings::default());
        say(&run, silence(1600)).await;
        tokio::time::sleep(Duration::from_millis(1)).await;
        let mut hears = false;
        while let Ok(event) = run.events.try_recv() {
            hears |= event == Event::Hearing;
        }
        assert!(hears);
    }

    #[tokio::test(start_paused = true)]
    async fn a_microphone_that_went_away_finishes_with_what_was_said() {
        let run = start(Scripted::new(&["Успел."]), Settings::default());
        say(&run, tone(800)).await;
        // The channel stays open and nothing comes: headphones switched off.
        let dictated = run.done.await.unwrap().unwrap();
        assert_eq!((dictated.text.as_str(), dictated.ended), ("Успел.", Ended::MicrophoneClosed));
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
