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
//! - **«Слушаю» when it hears** (Д8): the line and the start's sound wait for the microphone's first real sound, which
//!   a Bluetooth headset gives a few tenths of a second after it was opened.
//! - **One after another** (Д8): the key pressed while the last dictation is still being recognised begins the next one.
//!   Each has its own field, and the texts go in in the order they were said, never while the key is held: the paste
//!   would become another shortcut.
//! - **Nothing said is lost** (Д8, kept.rs): the sound lies on this computer's disk until the text is delivered, and a
//!   day when it was not recognised.
//! - **Quiet unless asked**: the sounds are off until the person turns them on; then Handy's marimba, on the speakers
//!   chosen. «Приглушать звук компьютера» mutes the computer once the start's sound has played
//!   and gives the sound back before the stop's, and only a mute it made itself.

pub mod hearing;
mod kept;
pub mod port;
pub mod routes;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use duowave_dictation::gesture::{Gesture, Gestures, KeyInput, KeyKind, Mode, Timing};
use duowave_dictation::joining::Rules;
use duowave_dictation::session::{self, Control, Dictated, DictationError, Event, Keep, KeepNothing};
use duowave_hearing::vad::vad_engine::VadEngine;
use serde::Serialize;
use tokio::sync::{broadcast, mpsc, oneshot, Notify};

use self::hearing::{Chosen, Deaf, Hearings};
use self::kept::{Kept, KeptView, Recording};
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
/// The same for a line with a button: «Ещё раз» for a kept sound, «Разрешить» where macOS let nothing be typed.
const KEPT_SHOWN: Duration = Duration::from_secs(10);
/// The sound taken after the key is let go, from a Bluetooth microphone: the air and the headset's own buffers hold the
/// last syllable longer than a wire does. An estimate with a margin, not a measurement.
const BLUETOOTH_TAIL: Duration = Duration::from_millis(450);
/// A key held with no dictation behind it (a hands-free one finished by a press) keeps the text waiting this long.
const KEY_HELD: Duration = Duration::from_secs(1);
/// Sounds older than a day are looked for this often.
const PURGE_EVERY: Duration = Duration::from_secs(10 * 60);
/// The computer is muted this long after the start's sound ends: what the speakers still hold plays out.
const MUTE_AFTER_SOUND: Duration = Duration::from_millis(150);

/// What the pill and the settings page hear (`GET /api/v1/dictation/events`, this computer only).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Shown {
    /// The microphone is being opened and gives no sound yet: speaking now would be lost.
    #[serde(rename_all = "camelCase")]
    Opening { hands_free: bool, trying: bool, microphone: String, fell_back: bool },
    /// The microphone hears: held, or hands-free (the pill shows a timer and the stop button).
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
    /// Dictations begun before the one shown: how many are still being recognised, and how one has just ended.
    Queue {
        left: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        ending: Option<Ending>,
    },
    /// How the dictation ended. `kept`: its sound, for «Ещё раз».
    #[serde(rename_all = "camelCase")]
    Done {
        ending: Ending,
        words: usize,
        seconds: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        kept: Option<String>,
    },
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
    /// «В облаке» is DuoWave's hearing, closed by its budget or its plan: «DuoWave сейчас не слышит».
    CloudClosed,
    NoMicrophone,
    RecognitionFailed,
    /// Not recognised, and its sound is kept for a day: «Распознать ещё раз».
    Kept,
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
            Deaf::CloudClosed => Ending::CloudClosed,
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
            Ending::CloudClosed => "the cloud's hearing is closed",
            Ending::NoMicrophone => "no microphone",
            Ending::RecognitionFailed => "recognition failed",
            Ending::Kept => "recognition failed, the sound is kept",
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

/// A dictation: the one the microphone listens for, or one whose text is still to come.
struct Current {
    id: u64,
    control: mpsc::UnboundedSender<Control>,
    trying: bool,
    hands_free: bool,
    microphone: String,
    fell_back: bool,
    /// The microphone gave its first real sound.
    hears: bool,
    /// When the key was let go: the test says how long the text took after it.
    finished_at: Option<Instant>,
}

impl Current {
    fn shown(&self) -> Shown {
        let (hands_free, trying) = (self.hands_free, self.trying);
        let (microphone, fell_back) = (self.microphone.clone(), self.fell_back);
        if self.hears {
            Shown::Listening { hands_free, trying, microphone, fell_back }
        } else {
            Shown::Opening { hands_free, trying, microphone, fell_back }
        }
    }
}

/// Where a dictation stands among the others: after the one before it, before the next.
struct Place {
    /// The dictation before, still going when this one began: the text it put into the field, once it is over.
    before: Option<oneshot::Receiver<Option<String>>>,
    /// That one is for the same field, as far as the system can tell.
    same_field: bool,
    after: oneshot::Sender<Option<String>>,
}

impl Place {
    /// Waits for the dictation before; the text it put into this one's field.
    async fn turn(&mut self) -> Option<String> {
        let inserted = self.before.take()?.await.ok().flatten();
        inserted.filter(|_| self.same_field)
    }

    /// This one is over: the next may put its text in. The one before is waited for whatever happened to this one, and
    /// when this one put nothing in, the next goes after that one's text.
    async fn over(mut self, inserted: Option<String>) {
        let before = self.turn().await;
        let _ = self.after.send(inserted.or(before));
    }
}

/// What a dictation is made of, besides its settings.
struct Run {
    id: u64,
    frames: mpsc::Receiver<Vec<i16>>,
    control: mpsc::UnboundedReceiver<Control>,
    chosen: Chosen,
    listening: Box<dyn Listening>,
    recording: Option<Recording>,
    place: Place,
    opened: Instant,
}

#[derive(Default)]
struct Inner {
    watched: Option<Watched>,
    /// Why the key is not watched: the settings say it.
    key_problem: Option<String>,
    /// The dictation the microphone listens for.
    current: Option<Current>,
    /// Those that listen no more and are being recognised or put in, the earliest first.
    finishing: Vec<Current>,
    /// The last dictation begun: the next one's text goes after its.
    before_next: Option<oneshot::Receiver<Option<String>>>,
    /// The pill's last hiding to come: a later line has a later one.
    hiding: u64,
    /// The gateway stops: what is dropped now is not the person's cancel, and its sound stays.
    stopping: bool,
    /// «Попробовать» waits for the next dictation until then.
    trying_until: Option<Instant>,
    /// The panel records a new key until then: the one set now is not watched, so pressing it starts nothing.
    /// On tokio's clock: the pause's end is slept for, and a test's paused clock must see the same time.
    paused_until: Option<tokio::time::Instant>,
    last: Option<Last>,
    serial: u64,
}

impl Inner {
    fn idle(&self) -> bool {
        self.current.is_none() && self.finishing.is_empty()
    }

    /// The dictation the pill shows: the last one begun that is not over.
    fn front(&self) -> Option<u64> {
        self.current.iter().chain(&self.finishing).map(|dictation| dictation.id).max()
    }

    /// A place among the dictations for the one that begins now.
    fn place(&mut self, same_field: bool) -> Place {
        let (after, next) = oneshot::channel();
        let before = self.before_next.replace(next).filter(|_| !self.idle());
        Place { before, same_field, after }
    }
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
    /// The sounds of the dictations not recognised.
    kept: Kept,
    /// The key was let go, or a dictation listens no more: a text that waited for it may go in.
    let_go: Notify,
    /// A text is being put in: the paste keys are ours, not the person's shortcut.
    inserting: AtomicBool,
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
            kept: Kept::default(),
            let_go: Notify::new(),
            inserting: AtomicBool::new(false),
            me: me.clone(),
        })
    }

    /// What can hear: this computer's recognition when it is made, the cloud once the gateway is built.
    pub fn set_hearings(&self, hearings: Hearings) {
        *lock(&self.hearings) = hearings;
    }

    /// Where the dictations' sounds are kept until their texts are delivered. Without a folder: in memory.
    pub fn keep_in(&self, folder: PathBuf) {
        self.kept.keep_in(folder);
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
            let me = self.me.clone();
            runtime.spawn(async move {
                loop {
                    tokio::time::sleep(PURGE_EVERY).await;
                    let Some(service) = me.upgrade() else { return };
                    service.kept.purge(chrono::Utc::now());
                }
            });
            *lock(&self.runtime) = Some(runtime);
        }
        self.lock().stopping = false;
        self.kept.restore(chrono::Utc::now());
        self.apply();
    }

    /// The gateway stops: the dictations going on are dropped, their sounds stay for the next start, the key is let go.
    pub fn shutdown(&self) {
        let dropped: Vec<Current> = {
            let mut inner = self.lock();
            inner.stopping = true;
            let current = inner.current.take();
            current.into_iter().chain(std::mem::take(&mut inner.finishing)).collect()
        };
        for dictation in dropped {
            let _ = dictation.control.send(Control::Cancel);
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
        // The key is watched anew: one held until now is not waited for.
        self.let_go.notify_waiters();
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
        // The paste of the dictation before, pressed by us: not the person's shortcut with the key.
        if input == KeyInput::Other && self.inserting.load(Ordering::SeqCst) {
            return;
        }
        let now = Instant::now();
        let (gesture, deadline) = {
            let mut inner = self.lock();
            let Some(watched) = inner.watched.as_mut() else { return };
            let gesture = watched.gestures.key(input, now);
            (gesture, watched.gestures.deadline())
        };
        if input == KeyInput::Up {
            self.let_go.notify_waiters();
        }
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
                    current.shown()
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
    /// also takes back «Попробовать» still waiting (its window closed): the next dictation is a real one again; with
    /// nothing listening it drops a test whose text is still to come.
    pub fn finish(&self, cancel: bool) {
        let id = {
            let mut inner = self.lock();
            if cancel {
                inner.trying_until = None;
            }
            let Some(current) = inner.current.as_mut() else {
                if let Some(test) = inner.finishing.iter().find(|dictation| cancel && dictation.trying) {
                    let _ = test.control.send(Control::Cancel);
                }
                return;
            };
            if !cancel {
                current.finished_at.get_or_insert_with(Instant::now);
            }
            let _ = current.control.send(if cancel { Control::Cancel } else { Control::Finish });
            current.id
        };
        self.listens_no_more(id);
    }

    /// Dictation `id` listens no more (its tail is still taken): the key and Esc are free for the next one.
    fn listens_no_more(&self, id: u64) {
        {
            let mut inner = self.lock();
            let Some(current) = inner.current.take_if(|current| current.id == id) else { return };
            inner.finishing.push(current);
        }
        self.key_spent();
        if let Some(port) = self.port() {
            port.hold_escape(false);
        }
        self.let_go.notify_waiters();
    }

    /// Whether a dictation goes on now: it listens, or its text is still to come.
    pub fn dictating(&self) -> bool {
        !self.lock().idle()
    }

    /// The sounds of the dictations that were not recognised.
    pub fn kept(&self) -> Vec<KeptView> {
        self.kept.list()
    }

    /// The person deletes a kept sound; whether there was one.
    pub fn delete_kept(&self, id: &str) -> bool {
        self.kept.delete(id)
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

    /// What dictation `id` shows, unless a later one is on the pill.
    fn show_of(&self, id: u64, shown: Shown) {
        if self.lock().front().is_none_or(|front| front <= id) {
            self.show(shown);
        }
    }

    /// Dictation `id` is over: its line on the pill, or a word of it beside the later one's.
    fn ended(&self, id: u64, ending: Option<Ending>, line: Shown, shown_for: Duration) {
        let queue = {
            let mut inner = self.lock();
            inner.finishing.retain(|dictation| dictation.id != id);
            let later = inner.front().filter(|&front| front > id);
            later.map(|front| inner.finishing.iter().filter(|dictation| dictation.id < front).count())
        };
        match queue {
            Some(left) => self.show(Shown::Queue { left, ending }),
            None => {
                self.show(line);
                self.hide_pill(shown_for);
            }
        }
    }

    /// Opens the microphone and starts the dictation. Err(None): nothing to say (off, no port); Err(Some): why
    /// nothing was heard, for the pill.
    fn begin(&self, hands_free: bool, trying: bool) -> Result<(), Option<Ending>> {
        let port = self.port().ok_or(None)?;
        let runtime = lock(&self.runtime).clone().ok_or(None)?;
        let me = self.me.upgrade().ok_or(None)?;
        let settings = self.settings();
        if !settings.on && !trying {
            return Err(None);
        }
        if settings.pill {
            port.pill(true);
        }
        let id = self.next_id();
        // A password field never opens the microphone (Д4, step 1); the test inserts nothing, so any field will do.
        if !trying && port.field(id) == Field::Password {
            port.forget(id);
            return Err(Some(Ending::PasswordField));
        }
        let (frames, heard) = mpsc::channel(64);
        // The sound the dictation before muted is back first: this one mutes it anew after its own start's sound.
        self.give_sound_back(None, port.as_ref());
        let opened = Instant::now();
        let ready = self.hearings().choose(self.hears(settings.hearing)).map_err(Ending::from).and_then(|chosen| {
            let listening = port.listen(settings.microphone.as_deref(), frames).map_err(|problem| {
                tracing::warn!(target: "dictation", "the microphone did not open: {problem}");
                Ending::NoMicrophone
            })?;
            Ok((chosen, listening))
        });
        let (chosen, listening) = match ready {
            Ok(ready) => ready,
            Err(ending) => {
                port.forget(id);
                return Err(Some(ending));
            }
        };
        let (control, controlled) = mpsc::unbounded_channel();
        let current = Current {
            id,
            control,
            trying,
            hands_free,
            microphone: listening.name(),
            fell_back: listening.fell_back(),
            hears: false,
            finished_at: None,
        };
        let shown = current.shown();
        let before = self.lock().front();
        let same_field = before.is_none_or(|before| port.same_field(before, id) != Some(false));
        let (place, left) = {
            let mut inner = self.lock();
            let place = inner.place(same_field);
            inner.current = Some(current);
            (place, inner.finishing.len())
        };
        port.hold_escape(true);
        self.show(shown);
        if left > 0 {
            self.show(Shown::Queue { left, ending: None });
        }
        // A test's sound is not kept: nothing is lost with it.
        let recording = (!trying).then(|| self.kept.record(chrono::Utc::now()));
        let run = Run { id, frames: heard, control: controlled, chosen, listening, recording, place, opened };
        runtime.spawn(me.run(run, settings));
        Ok(())
    }

    fn next_id(&self) -> u64 {
        let mut inner = self.lock();
        inner.serial += 1;
        inner.serial
    }

    fn session(&self, settings: &Dictation, chosen: &Chosen) -> session::Settings {
        session::Settings {
            rules: Rules { commands: settings.commands, spoken_marks: !hearing::punctuates(&chosen.model) },
            language: settings.language.clone().or_else(|| crate::locale::household(&self.settings)),
            at_once: chosen.at_once(),
            ..session::Settings::default()
        }
    }

    /// One dictation from the open microphone to the text in its place.
    async fn run(self: Arc<Self>, run: Run, settings: Dictation) {
        let Run { id, frames, control, chosen, listening, mut recording, mut place, opened } = run;
        let mut session = self.session(&settings, &chosen);
        let bluetooth = listening.bluetooth();
        if bluetooth {
            session.tail = BLUETOOTH_TAIL;
        }
        let (events, mut told) = mpsc::unbounded_channel();
        let forward = {
            let me = self.clone();
            let settings = settings.clone();
            tokio::spawn(async move {
                let mut listening = Some(listening);
                while let Some(event) = told.recv().await {
                    if event == Event::Hearing {
                        // What the start costs on each kind of microphone: the log tells it, never a guess.
                        let kind = if bluetooth { "Bluetooth" } else { "wired or built in" };
                        let after = opened.elapsed().as_millis();
                        tracing::info!(target: "dictation", "the microphone hears {after} ms after the key ({kind})");
                    }
                    if event == Event::Closed {
                        me.closed(id, listening.take(), &settings);
                    }
                    me.told(id, event, &settings);
                }
                // Dropped before its end: the microphone is still open.
                if let Some(listening) = listening {
                    me.closed(id, Some(listening), &settings);
                }
            })
        };
        let started = Instant::now();
        let mut nothing = KeepNothing;
        let keep: &mut dyn Keep = match recording.as_mut() {
            Some(recording) => recording,
            None => &mut nothing,
        };
        let vad = self.vad.clone();
        let recognizer = chosen.recognizer.clone();
        let result = session::dictate_kept(frames, control, events, recognizer, vad.as_ref(), &session, keep).await;
        let _ = forward.await;
        self.listens_no_more(id);
        // Only a test keeps no sound.
        let trying = recording.is_none();
        let (finished_at, stopping) = {
            let inner = self.lock();
            let dictation = inner.finishing.iter().find(|dictation| dictation.id == id);
            (dictation.and_then(|dictation| dictation.finished_at), inner.stopping)
        };
        let seconds = started.elapsed().as_secs_f64();
        let port = self.port();
        let mut inserted = None;
        let (mut kept, mut words) = (None, 0);
        let ending = match result {
            Ok(dictated) if trying => {
                let recognized_ms = finished_at.map_or(0, |at| at.elapsed().as_millis() as u64);
                let line = Shown::Tried {
                    per_minute: per_minute(dictated.words, dictated.listened),
                    text: dictated.text.clone(),
                    seconds: dictated.listened.as_secs_f64(),
                    words: dictated.words,
                    recognized_ms,
                    at_home: chosen.at_home,
                    model: chosen.model.clone(),
                };
                // A test: its text is on the settings page, and the pill goes as after a dictation.
                tracing::info!(target: "dictation", "dictation test: {seconds:.0} s, {} words", dictated.words);
                self.ended(id, None, line, RESULT_SHOWN);
                None
            }
            Ok(dictated) => {
                words = dictated.words;
                let before = place.turn().await;
                let text = duowave_dictation::joining::after(before.as_deref().unwrap_or(""), &dictated.text);
                let ending = self.deliver(id, text, &dictated, &settings, port.clone()).await;
                if matches!(ending, Ending::Inserted | Ending::InsertedKept) {
                    inserted = Some(dictated.text);
                }
                Some(ending)
            }
            Err(DictationError::Cancelled) => Some(Ending::Cancelled),
            Err(DictationError::Recognition(problem)) => {
                tracing::warn!(target: "dictation", "recognition failed: {problem}");
                if let Some(recording) = recording.take() {
                    kept = self.kept.keep(recording).await;
                }
                Some(if kept.is_some() { Ending::Kept } else { Ending::RecognitionFailed })
            }
        };
        // The text is delivered, or the person dropped it: the sound goes. When the gateway stops, it stays.
        if let Some(recording) = recording {
            if !(stopping && ending == Some(Ending::Cancelled)) {
                recording.discard();
            }
        }
        if let Some(port) = &port {
            port.forget(id);
        }
        if let Some(ending) = ending {
            self.over(id, ending, words, seconds, kept, &settings);
        }
        place.over(inserted).await;
    }

    /// A dictation's last word: the journal's line, the sound of a miss, the pill's line.
    fn over(&self, id: u64, ending: Ending, words: usize, seconds: f64, kept: Option<String>, settings: &Dictation) {
        // The journal gets the length and where it went, never the words (principle 3).
        tracing::info!(target: "dictation", "dictation: {seconds:.0} s, {words} words, {}", ending.name());
        if settings.sounds && !ending.delivered() && ending != Ending::Cancelled {
            if let Some(port) = self.port() {
                port.tone(Tone::Nothing, &Sound::of(settings));
            }
        }
        let shown_for = match ending {
            Ending::Kept => KEPT_SHOWN,
            Ending::NoPermission if cfg!(target_os = "macos") => KEPT_SHOWN,
            ending if ending.delivered() => RESULT_SHOWN,
            _ => PROBLEM_SHOWN,
        };
        self.ended(id, Some(ending), Shown::Done { ending, words, seconds, kept }, shown_for);
    }

    /// The text into its field, the last dictation kept.
    async fn deliver(
        &self,
        id: u64,
        text: String,
        dictated: &Dictated,
        settings: &Dictation,
        port: Option<Arc<dyn DictationPort>>,
    ) -> Ending {
        if dictated.text.trim().is_empty() {
            return Ending::NothingHeard;
        }
        let Some(port) = port else { return Ending::Failed };
        self.key_let_go().await;
        let typing = settings.typing;
        self.inserting.store(true, Ordering::SeqCst);
        let outcome = tokio::task::spawn_blocking(move || port.insert(id, &text, typing)).await;
        self.inserting.store(false, Ordering::SeqCst);
        let ending = Ending::from(outcome.unwrap_or(Outcome::Failed));
        self.remember(dictated, ending);
        ending
    }

    fn remember(&self, dictated: &Dictated, ending: Ending) {
        self.lock().last = Some(Last {
            text: dictated.text.clone(),
            at: chrono::Utc::now().to_rfc3339(),
            ending,
            seconds: dictated.listened.as_secs_f64(),
            words: dictated.words,
            language: dictated.language.clone(),
        });
    }

    /// Waits until the dictation key is up: ⌘V pressed over a held ⌥ is another shortcut, and another key over a held
    /// one drops the dictation that listens. A key held with nothing listening is waited for a moment only.
    async fn key_let_go(&self) {
        let enough = tokio::time::Instant::now() + KEY_HELD;
        loop {
            let let_go = self.let_go.notified();
            tokio::pin!(let_go);
            let_go.as_mut().enable();
            let (down, listens) = {
                let inner = self.lock();
                (inner.watched.as_ref().is_some_and(|watched| watched.gestures.key_down()), inner.current.is_some())
            };
            if !down {
                return;
            }
            if listens {
                let_go.await;
            } else if tokio::time::timeout_at(enough, let_go).await.is_err() {
                return;
            }
        }
    }

    /// «Распознать ещё раз»: a kept sound is recognised with what hears now, and its text goes into the clipboard,
    /// since the field it was for is long gone. None: there is no such sound, or it is being recognised already.
    pub fn recognize_kept(&self, kept: &str) -> Option<Result<(), Ending>> {
        let (me, runtime) = (self.me.upgrade()?, lock(&self.runtime).clone()?);
        let settings = self.settings();
        let taken = self.kept.take(kept)?;
        let chosen = match self.hearings().choose(self.hears(settings.hearing)) {
            Ok(chosen) => chosen,
            Err(deaf) => {
                self.kept.give_back(kept);
                return Some(Err(deaf.into()));
            }
        };
        let (control, controlled) = mpsc::unbounded_channel();
        let id = self.next_id();
        let place = {
            let mut inner = self.lock();
            let place = inner.place(true);
            inner.finishing.push(Current {
                id,
                control,
                trying: false,
                hands_free: false,
                microphone: String::new(),
                fell_back: false,
                hears: true,
                finished_at: None,
            });
            place
        };
        if let Some(port) = self.port().filter(|_| settings.pill) {
            port.pill(true);
        }
        self.show_of(id, Shown::Finishing);
        runtime.spawn(me.run_kept(id, kept.to_string(), taken, controlled, chosen, settings, place));
        Some(Ok(()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_kept(
        self: Arc<Self>,
        id: u64,
        kept: String,
        taken: kept::Taken,
        control: mpsc::UnboundedReceiver<Control>,
        chosen: Chosen,
        settings: Dictation,
        mut place: Place,
    ) {
        let started = Instant::now();
        let mut session = self.session(&settings, &chosen);
        // All of it is there already: it has no ceiling of its own, and no words to show while they are said.
        session.ceiling = Duration::from_secs(24 * 60 * 60);
        session.as_said = false;
        let (events, mut told) = mpsc::unbounded_channel();
        let me = self.clone();
        let forward = tokio::spawn(async move {
            while let Some(event) = told.recv().await {
                if matches!(event, Event::Text(_)) {
                    me.show_of(id, Shown::Finishing);
                }
            }
        });
        let result = match tokio::task::spawn_blocking(move || taken.pcm()).await {
            Ok(Ok(pcm)) => {
                let (frames, sound) = mpsc::channel(64);
                let feed = tokio::spawn(async move {
                    for chunk in pcm.chunks(1600) {
                        if frames.send(chunk.to_vec()).await.is_err() {
                            return;
                        }
                    }
                });
                let vad = self.vad.clone();
                let heard = session::dictate(sound, control, events, chosen.recognizer, vad.as_ref(), &session).await;
                feed.abort();
                heard
            }
            Ok(Err(error)) => Err(DictationError::Recognition(error.to_string())),
            Err(error) => Err(DictationError::Recognition(error.to_string())),
        };
        let _ = forward.await;
        let mut words = 0;
        let ending = match result {
            Ok(dictated) if dictated.text.trim().is_empty() => Ending::NothingHeard,
            Ok(dictated) => {
                words = dictated.words;
                let _ = place.turn().await;
                let copied = self.port().is_some_and(|port| port.copy(&dictated.text).is_ok());
                let ending = if copied { Ending::PasteByHand } else { Ending::Failed };
                self.remember(&dictated, ending);
                ending
            }
            Err(DictationError::Cancelled) => Ending::Cancelled,
            Err(DictationError::Recognition(problem)) => {
                tracing::warn!(target: "dictation", "recognition failed again: {problem}");
                Ending::Kept
            }
        };
        // The text is there (in «Последняя диктовка» at the least): the sound is needed no more.
        let still = if words > 0 {
            self.kept.delete(&kept);
            None
        } else {
            self.kept.give_back(&kept);
            Some(kept)
        };
        self.over(id, ending, words, started.elapsed().as_secs_f64(), still, &settings);
        place.over(None).await;
    }

    /// The microphone of dictation `id` closes: the computer's sound is back, then the stop's sound, unless the next
    /// dictation listens already and would hear it.
    fn closed(&self, id: u64, listening: Option<Box<dyn Listening>>, settings: &Dictation) {
        drop(listening);
        let Some(port) = self.port() else { return };
        self.give_sound_back(Some(id), port.as_ref());
        let next = self.lock().current.as_ref().is_some_and(|current| current.id != id);
        if settings.sounds && !next {
            port.tone(Tone::Stop, &Sound::of(settings));
        }
    }

    fn told(&self, id: u64, event: Event, settings: &Dictation) {
        let shown = match event {
            Event::Hearing => {
                let shown = {
                    let mut inner = self.lock();
                    let Some(current) = inner.current.as_mut().filter(|current| current.id == id) else { return };
                    current.hears = true;
                    current.shown()
                };
                self.show_of(id, shown);
                self.start_sound(id, settings);
                return;
            }
            Event::Level(level) => Shown::Level { level },
            Event::Text(text) => Shown::Text { text },
            Event::CeilingSoon { left } => {
                if let (Some(port), true) = (self.port(), settings.sounds) {
                    port.tone(Tone::Soon, &Sound::of(settings));
                }
                Shown::Soon { left: left.as_secs() }
            }
            Event::Finishing => {
                self.listens_no_more(id);
                Shown::Finishing
            }
            Event::Closed => return,
        };
        self.show_of(id, shown);
    }

    /// The microphone hears: the start's sound says so, and the computer is muted after it.
    fn start_sound(&self, id: u64, settings: &Dictation) {
        let Some(port) = self.port() else { return };
        let playing = if settings.sounds { port.tone(Tone::Start, &Sound::of(settings)) } else { Duration::ZERO };
        if settings.mute_while_dictating {
            self.mute_after(id, if playing.is_zero() { Duration::ZERO } else { playing + MUTE_AFTER_SOUND });
        }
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
        self.show(Shown::Done { ending, words: 0, seconds: 0.0, kept: None });
        self.hide_pill(PROBLEM_SHOWN);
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

    /// The pill goes after its result was shown, unless another dictation goes on then or a later line is shown.
    fn hide_pill(&self, after: Duration) {
        let hiding = {
            let mut inner = self.lock();
            inner.hiding += 1;
            inner.hiding
        };
        let Some(runtime) = lock(&self.runtime).clone() else { return };
        let me = self.me.clone();
        runtime.spawn(async move {
            tokio::time::sleep(after).await;
            let Some(service) = me.upgrade() else { return };
            let quiet = {
                let inner = service.lock();
                inner.idle() && inner.hiding == hiding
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
