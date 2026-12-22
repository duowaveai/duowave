//! Dictation in any program (docs/plans/dictation.md): hold the key, speak, let go — the text goes where the cursor
//! is. The heart is the hearing core's `duowave-dictation`: the key's gestures, the pieces cut on pauses and
//! recognised while the person talks, the joining by the language's pack. Here is DuoWave's part: this computer's
//! setting, what hears (hearing.rs), the app's hands through a port (port.rs), the routes and the stream the pill
//! listens to (routes.rs).
//!
//! - **Only the key opens the microphone** (principle 1): the app watches the key and gives each press here; the
//!   gestures decide.
//! - **Dictation is not talk** (principle 3): the words never reach «Мозг», the talk, the journal or memory. The
//!   journal gets «dictation: 12 s, 41 words, inserted»; the pill hears the words on a stream of this computer only,
//!   never on the home's live channel; the last dictation stays in memory until the gateway stops (owner's decision 7).
//! - **Never insert blind** (principle 7): the field under the cursor is remembered at the key's press; a password
//!   field never opens the microphone, and a field that changed meanwhile gets nothing pasted (port.rs, the app).
//! - **Quiet unless asked**: the sounds are off until the person turns them on; then Handy's marimba, on the speakers
//!   chosen. «Приглушать звук компьютера» mutes the computer once the start's sound has played
//!   and gives the sound back before the stop's, and only a mute it made itself.

pub mod hearing;
pub mod port;
pub mod routes;

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use duowave_dictation::gesture::{Gesture, Gestures, KeyInput, KeyKind, Mode, Timing};
use duowave_dictation::joining::Rules;
use duowave_dictation::session::{self, Control, Dictated, DictationError, Event};
use duowave_hearing::vad::vad_engine::VadEngine;
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};

use self::hearing::{Chosen, Deaf, Hearings};
use self::port::{DictationPort, Field, Listening, Outcome, Sound, Tone};
use crate::settings::definitions::{Dictation, DictationHearing, DICTATION};
use crate::settings::SettingsService;
use crate::speech::cloud_speech::ComputerSpeech;

crate::route_needs!(Arc<DictationService>);

/// How long the test waits for its dictation after «Попробовать».
const TRY_FOR: Duration = Duration::from_secs(120);
/// How long the key may rest while the panel records a new one, if the page goes away without saying so.
const PAUSE_FOR: Duration = Duration::from_secs(60);
/// How long the pill shows a result, and a dictation that put nothing in.
const RESULT_SHOWN: Duration = Duration::from_secs(2);
const PROBLEM_SHOWN: Duration = Duration::from_secs(4);
/// The computer is muted this long after the start's sound ends: what the speakers still hold plays out.
const MUTE_AFTER_SOUND: Duration = Duration::from_millis(150);

/// What the pill and the settings page hear (`GET /api/v1/dictation/events`, this computer only).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Shown {
    /// The microphone is open: held, or hands-free (the pill shows a timer and the stop button).
    #[serde(rename_all = "camelCase")]
    Listening { hands_free: bool, trying: bool, microphone: String, fell_back: bool },
    /// The microphone's level, dBFS.
    Level { level: f32 },
    /// The text so far.
    Text { text: String },
    /// The ceiling is near: seconds left.
    Soon { left: u64 },
    /// The tail and the last piece.
    Finishing,
    /// How the dictation ended.
    #[serde(rename_all = "camelCase")]
    Done { ending: Ending, words: usize, seconds: f64 },
    /// The test's result: shown, never inserted.
    #[serde(rename_all = "camelCase")]
    Tried {
        text: String,
        seconds: f64,
        words: usize,
        per_minute: u32,
        recognized_ms: u64,
        at_home: bool,
        model: String,
    },
}

/// How a dictation ended, as the pill says it: where the text went (port.rs, `Outcome`), or why nothing went in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Inserted,
    InsertedKept,
    Copied,
    PasswordField,
    FieldChanged,
    NoPermission,
    Elevated,
    PasteByHand,
    Failed,
    /// No speech in the whole dictation: «Не расслышал».
    NothingHeard,
    /// Esc, the stop button's cancel, or the key was part of a shortcut.
    Cancelled,
    /// This computer does not hear by itself.
    NoHome,
    /// The model is not in yet: «Слух не готов».
    NotReady,
    /// «В облаке» is chosen, and no cloud is set up for hearing.
    NoCloud,
    NoMicrophone,
    RecognitionFailed,
}

impl From<Outcome> for Ending {
    fn from(outcome: Outcome) -> Ending {
        match outcome {
            Outcome::Inserted => Ending::Inserted,
            Outcome::InsertedKept => Ending::InsertedKept,
            Outcome::Copied => Ending::Copied,
            Outcome::PasswordField => Ending::PasswordField,
            Outcome::FieldChanged => Ending::FieldChanged,
            Outcome::NoPermission => Ending::NoPermission,
            Outcome::Elevated => Ending::Elevated,
            Outcome::PasteByHand => Ending::PasteByHand,
            Outcome::Failed => Ending::Failed,
        }
    }
}

impl From<Deaf> for Ending {
    fn from(deaf: Deaf) -> Ending {
        match deaf {
            Deaf::NoHome => Ending::NoHome,
            Deaf::NotReady => Ending::NotReady,
            Deaf::NoCloud => Ending::NoCloud,
        }
    }
}

impl Ending {
    /// The text went into the field or waits in the clipboard.
    pub fn delivered(self) -> bool {
        matches!(
            self,
            Ending::Inserted
                | Ending::InsertedKept
                | Ending::Copied
                | Ending::FieldChanged
                | Ending::NoPermission
                | Ending::Elevated
                | Ending::PasteByHand
        )
    }

    fn name(self) -> &'static str {
        match self {
            Ending::Inserted => "inserted",
            Ending::InsertedKept => "inserted, kept in the clipboard",
            Ending::Copied => "copied",
            Ending::PasswordField => "a password field",
            Ending::FieldChanged => "the field changed, copied",
            Ending::NoPermission => "no permission, copied",
            Ending::Elevated => "an administrator's window, copied",
            Ending::PasteByHand => "to paste by hand",
            Ending::Failed => "failed",
            Ending::NothingHeard => "nothing heard",
            Ending::Cancelled => "cancelled",
            Ending::NoHome => "no recognition on this computer",
            Ending::NotReady => "recognition not ready",
            Ending::NoCloud => "no cloud hearing",
            Ending::NoMicrophone => "no microphone",
            Ending::RecognitionFailed => "recognition failed",
        }
    }
}

/// The last dictation: in memory until the gateway stops, never on disk (owner's decision 7).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Last {
    pub text: String,
    pub at: String,
    pub ending: Ending,
    pub seconds: f64,
    pub words: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// The key as it is watched now.
struct Watched {
    gestures: Gestures,
}

/// The dictation going on.
struct Current {
    id: u64,
    control: mpsc::UnboundedSender<Control>,
    trying: bool,
    hands_free: bool,
    microphone: String,
    fell_back: bool,
    /// When the key was let go: the test says how long the text took after it.
    finished_at: Option<Instant>,
}

#[derive(Default)]
struct Inner {
    watched: Option<Watched>,
    /// Why the key is not watched: the settings say it.
    key_problem: Option<String>,
    current: Option<Current>,
    /// «Попробовать» waits for the next dictation until then.
    trying_until: Option<Instant>,
    /// The panel records a new key until then: the one set now is not watched, so pressing it starts nothing.
    /// On tokio's clock: the pause's end is slept for, and a test's paused clock must see the same time.
    paused_until: Option<tokio::time::Instant>,
    last: Option<Last>,
    serial: u64,
}

pub struct DictationService {
    settings: Arc<SettingsService>,
    hearings: Mutex<Hearings>,
    vad: Arc<dyn VadEngine>,
    shown: broadcast::Sender<Shown>,
    inner: Mutex<Inner>,
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    /// The app's hands: the one it set (port.rs), or a test's.
    port: Mutex<Option<Arc<dyn DictationPort>>>,
    /// The computer's sound muted for a dictation, or about to be. Its own lock: the mute is set and given back under
    /// it, so a mute that comes late never outlives its dictation.
    muting: Mutex<Muting>,
    me: Weak<DictationService>,
}

/// The computer's sound and a dictation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Muting {
    #[default]
    Not,
    /// This dictation mutes it once its start's sound has played.
    Waiting(u64),
    /// This dictation muted it.
    Muted(u64),
}

impl DictationService {
    pub fn new(settings: Arc<SettingsService>, vad: Arc<dyn VadEngine>) -> Arc<DictationService> {
        Arc::new_cyclic(|me| DictationService {
            settings,
            hearings: Mutex::new(Hearings::default()),
            vad,
            shown: broadcast::channel(256).0,
            inner: Mutex::new(Inner::default()),
            runtime: Mutex::new(None),
            port: Mutex::new(None),
            muting: Mutex::new(Muting::Not),
            me: me.clone(),
        })
    }

    /// What can hear: this computer's recognition when it is made, the cloud once the gateway is built.
    pub fn set_hearings(&self, hearings: Hearings) {
        *lock(&self.hearings) = hearings;
    }

    pub fn hearings(&self) -> Hearings {
        lock(&self.hearings).clone()
    }

    /// What «Как в разговоре» hears with now: this computer or the cloud, as talk does (`computer_speech`).
    pub fn talk_hears(&self) -> DictationHearing {
        hearing::resolve(DictationHearing::Talk, ComputerSpeech::read(&self.settings).hearing)
    }

    /// What a choice hears with now, «Как в разговоре» resolved.
    fn hears(&self, choice: DictationHearing) -> DictationHearing {
        if choice == DictationHearing::Talk {
            self.talk_hears()
        } else {
            choice
        }
    }

    /// The app's hands, when it gave them.
    pub fn port(&self) -> Option<Arc<dyn DictationPort>> {
        lock(&self.port).clone().or_else(port::port)
    }

    #[cfg(test)]
    fn use_port(&self, port: Arc<dyn DictationPort>) {
        *lock(&self.port) = Some(port);
    }

    /// The gateway starts: the key is watched when dictation is on and the app gave its hands.
    pub fn start(&self) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            *lock(&self.runtime) = Some(runtime);
        }
        self.apply();
    }

    /// The gateway stops: a dictation going on is dropped, the key let go.
    pub fn shutdown(&self) {
        let current = self.lock().current.take();
        if let Some(current) = current {
            let _ = current.control.send(Control::Cancel);
        }
        if let Some(port) = self.port() {
            let _ = port.watch(None, Arc::new(|_| {}));
            port.hold_escape(false);
            port.pill(false);
            self.give_sound_back(None, port.as_ref());
        }
        self.lock().watched = None;
    }

    pub fn settings(&self) -> Dictation {
        self.settings.get(&DICTATION, None).unwrap_or_default()
    }

    /// Stores the settings and watches the key they name.
    pub fn save(&self, settings: &Dictation, actor: Option<crate::core::events::Actor>) -> Result<(), crate::ApiError> {
        self.settings.set(&DICTATION, settings, actor)?;
        self.apply();
        Ok(())
    }

    /// Watches the key the settings name, or none; says why it cannot.
    pub fn apply(&self) {
        let Some(port) = self.port() else { return };
        let settings = self.settings();
        let paused = self.lock().paused_until.is_some_and(|until| tokio::time::Instant::now() < until);
        if !settings.on || paused {
            let _ = port.watch(None, self.presses());
            let mut inner = self.lock();
            inner.watched = None;
            inner.key_problem = None;
            return;
        }
        let watched = port
            .key_kind(&settings.key)
            .and_then(|kind| port.watch(Some(&settings.key), self.presses()).map(|()| kind));
        let mut inner = self.lock();
        match watched {
            Ok(kind) => {
                inner.watched = Some(Watched { gestures: Gestures::new(kind, Timing::default()) });
                inner.key_problem = None;
            }
            Err(problem) => {
                tracing::warn!(target: "dictation", "the key {} is not watched: {problem}", settings.key);
                inner.watched = None;
                inner.key_problem = Some(problem);
            }
        }
    }

    /// The panel records a new key: the one set now rests, so pressing it there starts no dictation. A minute at
    /// most, in case the page goes away without saying so.
    pub fn pause(&self, paused: bool) {
        let until = paused.then(|| tokio::time::Instant::now() + PAUSE_FOR);
        self.lock().paused_until = until;
        self.apply();
        let (Some(until), Some(runtime)) = (until, lock(&self.runtime).clone()) else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep_until(until).await;
            let Some(service) = me.upgrade() else { return };
            let over = {
                let mut inner = service.lock();
                let over = inner.paused_until == Some(until);
                if over {
                    inner.paused_until = None;
                }
                over
            };
            if over {
                service.apply();
            }
        });
    }

    /// Why the key is not watched now.
    pub fn key_problem(&self) -> Option<String> {
        self.lock().key_problem.clone()
    }

    /// The kind of the key watched now.
    pub fn key_kind(&self) -> Option<KeyKind> {
        self.lock().watched.as_ref().map(|watched| watched.gestures.kind())
    }

    fn presses(&self) -> port::Presses {
        let me = self.me.clone();
        Arc::new(move |input| {
            if let Some(service) = me.upgrade() {
                service.key(input);
            }
        })
    }

    /// A press or a release of the watched key, or another key while it is held (the app's key watch).
    pub fn key(&self, input: KeyInput) {
        let now = Instant::now();
        let (gesture, deadline) = {
            let mut inner = self.lock();
            let Some(watched) = inner.watched.as_mut() else { return };
            let gesture = watched.gestures.key(input, now);
            (gesture, watched.gestures.deadline())
        };
        if let Some(deadline) = deadline {
            self.tick_at(deadline);
        }
        if let Some(gesture) = gesture {
            self.act(gesture);
        }
    }

    /// The gestures' time: a modifier held long enough opens the microphone.
    fn tick_at(&self, deadline: Instant) {
        let Some(runtime) = lock(&self.runtime).clone() else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep_until(deadline.into()).await;
            let Some(service) = me.upgrade() else { return };
            let gesture = {
                let mut inner = service.lock();
                inner.watched.as_mut().and_then(|watched| watched.gestures.tick(Instant::now()))
            };
            if let Some(gesture) = gesture {
                service.act(gesture);
            }
        });
    }

    fn act(&self, gesture: Gesture) {
        match gesture {
            Gesture::Start(mode) => {
                if self.lock().current.is_some() {
                    // The panel's own dictation goes on: the key finishes it, and its release means nothing.
                    self.finish(false);
                    self.key_spent();
                    return;
                }
                let trying = self.take_trying();
                if let Err(ending) = self.begin(mode == Mode::HandsFree, trying) {
                    self.key_spent();
                    if let Some(ending) = ending {
                        self.nothing(ending);
                    }
                }
            }
            Gesture::HandsFree => {
                let shown = {
                    let mut inner = self.lock();
                    let Some(current) = inner.current.as_mut() else { return };
                    current.hands_free = true;
                    Shown::Listening {
                        hands_free: true,
                        trying: current.trying,
                        microphone: current.microphone.clone(),
                        fell_back: current.fell_back,
                    }
                };
                self.show(shown);
            }
            Gesture::Finish => self.finish(false),
            Gesture::Cancel(_) => self.finish(true),
        }
    }

    /// The key is still held after its dictation ended: its release means nothing.
    fn key_spent(&self) {
        let mut inner = self.lock();
        if let Some(watched) = inner.watched.as_mut() {
            let down = watched.gestures.key_down();
            watched.gestures.ended(down);
        }
    }

    fn take_trying(&self) -> bool {
        let mut inner = self.lock();
        let trying = inner.trying_until.is_some_and(|until| Instant::now() < until);
        inner.trying_until = None;
        trying
    }

    /// «Попробовать»: the next dictation is a test — its text is shown, never inserted. `now`: it starts at once,
    /// hands-free (the settings' button, for a key not set up yet).
    pub fn try_next(&self, now: bool) -> Result<(), Ending> {
        if now {
            if self.lock().current.is_some() {
                return Ok(());
            }
            return self.begin(true, true).map_err(|ending| match ending {
                Some(ending) => {
                    self.nothing(ending);
                    ending
                }
                None => Ending::Cancelled,
            });
        }
        self.lock().trying_until = Some(Instant::now() + TRY_FOR);
        Ok(())
    }

    /// The pill's stop button, the settings' «Готово», the key: finish the dictation going on, or drop it. A cancel
    /// also takes back «Попробовать» still waiting (its window closed): the next dictation is a real one again.
    pub fn finish(&self, cancel: bool) {
        let mut inner = self.lock();
        if cancel {
            inner.trying_until = None;
        }
        let Some(current) = inner.current.as_mut() else { return };
        if !cancel {
            current.finished_at.get_or_insert_with(Instant::now);
        }
        let _ = current.control.send(if cancel { Control::Cancel } else { Control::Finish });
    }

    /// Whether a dictation goes on now.
    pub fn dictating(&self) -> bool {
        self.lock().current.is_some()
    }

    pub fn last(&self) -> Option<Last> {
        self.lock().last.clone()
    }

    /// What the pill hears from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Shown> {
        self.shown.subscribe()
    }

    fn show(&self, shown: Shown) {
        let _ = self.shown.send(shown);
    }

    /// Opens the microphone and starts the dictation. Err(None): nothing to say (off, no port); Err(Some): why
    /// nothing was heard, for the pill.
    fn begin(&self, hands_free: bool, trying: bool) -> Result<(), Option<Ending>> {
        let port = self.port().ok_or(None)?;
        let runtime = lock(&self.runtime).clone().ok_or(None)?;
        let settings = self.settings();
        if !settings.on && !trying {
            return Err(None);
        }
        if settings.pill {
            port.pill(true);
        }
        // A password field never opens the microphone (Д4, step 1); the test inserts nothing, so any field will do.
        if !trying && port.field() == Field::Password {
            return Err(Some(Ending::PasswordField));
        }
        let chosen = self.hearings().choose(self.hears(settings.hearing)).map_err(|deaf| Some(Ending::from(deaf)))?;
        let (frames, heard) = mpsc::channel(64);
        let listening = port.listen(settings.microphone.as_deref(), frames).map_err(|problem| {
            tracing::warn!(target: "dictation", "the microphone did not open: {problem}");
            Some(Ending::NoMicrophone)
        })?;
        let (control, controlled) = mpsc::unbounded_channel();
        let (id, shown) = {
            let mut inner = self.lock();
            inner.serial += 1;
            let current = Current {
                id: inner.serial,
                control,
                trying,
                hands_free,
                microphone: listening.name(),
                fell_back: listening.fell_back(),
                finished_at: None,
            };
            let shown = Shown::Listening {
                hands_free,
                trying,
                microphone: current.microphone.clone(),
                fell_back: current.fell_back,
            };
            let id = current.id;
            inner.current = Some(current);
            (id, shown)
        };
        let playing = if settings.sounds { port.tone(Tone::Start, &Sound::of(&settings)) } else { Duration::ZERO };
        if settings.mute_while_dictating {
            self.mute_after(id, if playing.is_zero() { Duration::ZERO } else { playing + MUTE_AFTER_SOUND });
        }
        port.hold_escape(true);
        self.show(shown);
        let me = self.me.upgrade().ok_or(None)?;
        runtime.spawn(me.run(id, heard, controlled, chosen, settings, listening));
        Ok(())
    }

    /// One dictation from the open microphone to the text in its place.
    async fn run(
        self: Arc<Self>,
        id: u64,
        frames: mpsc::Receiver<Vec<i16>>,
        control: mpsc::UnboundedReceiver<Control>,
        chosen: Chosen,
        settings: Dictation,
        listening: Box<dyn Listening>,
    ) {
        let session = session::Settings {
            rules: Rules { commands: settings.commands, spoken_marks: !hearing::punctuates(&chosen.model) },
            language: settings.language.clone().or_else(|| crate::locale::household(&self.settings)),
            ..session::Settings::default()
        };
        let (events, mut told) = mpsc::unbounded_channel();
        let sound = settings.sounds.then(|| Sound::of(&settings));
        let forward = {
            let me = self.clone();
            let sound = sound.clone();
            tokio::spawn(async move {
                while let Some(event) = told.recv().await {
                    me.told(event, sound.as_ref());
                }
            })
        };
        let started = Instant::now();
        let result =
            session::dictate(frames, control, events, chosen.recognizer.clone(), self.vad.as_ref(), &session).await;
        drop(listening);
        let _ = forward.await;
        let port = self.port();
        if let Some(port) = &port {
            port.hold_escape(false);
            self.give_sound_back(Some(id), port.as_ref());
            if let Some(sound) = &sound {
                port.tone(Tone::Stop, sound);
            }
        }
        let (trying, finished_at) = {
            let inner = self.lock();
            let current = inner.current.as_ref().filter(|current| current.id == id);
            (current.is_some_and(|current| current.trying), current.and_then(|current| current.finished_at))
        };
        let seconds = started.elapsed().as_secs_f64();
        let (ending, words) = match result {
            Ok(dictated) if trying => {
                let recognized_ms = finished_at.map_or(0, |at| at.elapsed().as_millis() as u64);
                self.show(Shown::Tried {
                    per_minute: per_minute(dictated.words, dictated.listened),
                    text: dictated.text.clone(),
                    seconds: dictated.listened.as_secs_f64(),
                    words: dictated.words,
                    recognized_ms,
                    at_home: chosen.at_home,
                    model: chosen.model.clone(),
                });
                (None, dictated.words)
            }
            Ok(dictated) => (Some(self.deliver(&dictated, &settings, port.clone()).await), dictated.words),
            Err(DictationError::Cancelled) => (Some(Ending::Cancelled), 0),
            Err(DictationError::Recognition(problem)) => {
                tracing::warn!(target: "dictation", "recognition failed: {problem}");
                (Some(Ending::RecognitionFailed), 0)
            }
        };
        {
            let mut inner = self.lock();
            if inner.current.as_ref().is_some_and(|current| current.id == id) {
                inner.current = None;
            }
        }
        self.key_spent();
        if let Some(ending) = ending {
            // The journal gets the length and where it went, never the words (principle 3).
            tracing::info!(target: "dictation", "dictation: {seconds:.0} s, {words} words, {}", ending.name());
            if !ending.delivered() && ending != Ending::Cancelled {
                if let (Some(port), Some(sound)) = (&port, &sound) {
                    port.tone(Tone::Nothing, sound);
                }
            }
            self.show(Shown::Done { ending, words, seconds });
            self.hide_pill(id, if ending.delivered() { RESULT_SHOWN } else { PROBLEM_SHOWN });
        } else {
            // A test: its text is on the settings page, and the pill goes as after a dictation.
            tracing::info!(target: "dictation", "dictation test: {seconds:.0} s, {words} words");
            self.hide_pill(id, RESULT_SHOWN);
        }
    }

    /// The text into its field, the last dictation kept.
    async fn deliver(&self, dictated: &Dictated, settings: &Dictation, port: Option<Arc<dyn DictationPort>>) -> Ending {
        if dictated.text.trim().is_empty() {
            return Ending::NothingHeard;
        }
        let Some(port) = port else { return Ending::Failed };
        let (text, typing) = (dictated.text.clone(), settings.typing);
        let outcome = tokio::task::spawn_blocking(move || port.insert(&text, typing)).await.unwrap_or(Outcome::Failed);
        let ending = Ending::from(outcome);
        self.lock().last = Some(Last {
            text: dictated.text.clone(),
            at: chrono::Utc::now().to_rfc3339(),
            ending,
            seconds: dictated.listened.as_secs_f64(),
            words: dictated.words,
            language: dictated.language.clone(),
        });
        ending
    }

    fn told(&self, event: Event, sound: Option<&Sound>) {
        let shown = match event {
            Event::Level(level) => Shown::Level { level },
            Event::Text(text) => Shown::Text { text },
            Event::CeilingSoon { left } => {
                if let (Some(port), Some(sound)) = (self.port(), sound) {
                    port.tone(Tone::Soon, sound);
                }
                Shown::Soon { left: left.as_secs() }
            }
            Event::Finishing => Shown::Finishing,
        };
        self.show(shown);
    }

    /// A dictation that did not start: the pill says why, and goes.
    fn nothing(&self, ending: Ending) {
        tracing::info!(target: "dictation", "dictation: {}", ending.name());
        if let Some(port) = self.port() {
            let settings = self.settings();
            if settings.sounds {
                port.tone(Tone::Nothing, &Sound::of(&settings));
            }
        }
        self.show(Shown::Done { ending, words: 0, seconds: 0.0 });
        let id = self.lock().serial;
        self.hide_pill(id, PROBLEM_SHOWN);
    }

    /// Mutes the computer's sound for dictation `id` after `after`, if it still listens then.
    fn mute_after(&self, id: u64, after: Duration) {
        *lock(&self.muting) = Muting::Waiting(id);
        let Some(runtime) = lock(&self.runtime).clone() else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep(after).await;
            let Some(service) = me.upgrade() else { return };
            let Some(port) = service.port() else { return };
            let mut muting = lock(&service.muting);
            if *muting == Muting::Waiting(id) {
                port.mute_output(true);
                *muting = Muting::Muted(id);
            }
        });
    }

    /// The computer's sound back after dictation `id` (None: whichever muted it), and no mute to come for it.
    fn give_sound_back(&self, id: Option<u64>, port: &dyn DictationPort) {
        let mut muting = lock(&self.muting);
        match *muting {
            Muting::Waiting(waiting) if id.is_none_or(|id| id == waiting) => *muting = Muting::Not,
            Muting::Muted(muted) if id.is_none_or(|id| id == muted) => {
                port.mute_output(false);
                *muting = Muting::Not;
            }
            _ => {}
        }
    }

    /// The pill goes after its result was shown, unless another dictation began meanwhile.
    fn hide_pill(&self, id: u64, after: Duration) {
        let Some(runtime) = lock(&self.runtime).clone() else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep(after).await;
            let Some(service) = me.upgrade() else { return };
            let quiet = {
                let inner = service.lock();
                inner.current.is_none() && inner.serial == id
            };
            if quiet {
                if let Some(port) = service.port() {
                    port.pill(false);
                }
            }
        });
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }
}

/// The gateway's voice activity check for dictation's pieces; the energy one when Silero cannot load.
pub fn vad(config: &crate::config::VadConfig) -> Arc<dyn VadEngine> {
    match duowave_hearing::vad::vad_engine::create_vad_engine(config) {
        Ok(vad) => vad,
        Err(error) => {
            tracing::warn!(target: "dictation", "the voice activity check falls back to energy: {error}");
            Arc::new(duowave_hearing::vad::energy_vad::EnergyVadEngine::new(config.energy_threshold_dbfs))
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Words a minute, for the test's line.
fn per_minute(words: usize, listened: Duration) -> u32 {
    let minutes = listened.as_secs_f64() / 60.0;
    if minutes < 0.01 {
        return 0;
    }
    (words as f64 / minutes).round() as u32
}
