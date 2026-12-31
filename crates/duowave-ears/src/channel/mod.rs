//! The computer's voice channel (docs/plans/audio-interface-3.md, part К): the computer is spoken to as the station
//! is — called from any program by the key, its answer heard from its own speakers, cut by a word, and its «Готово»
//! said by itself, the panel's window open or not. The ears and the voice are the app's (its audio port,
//! `ear::port`); the panel and the strip only show and let one press.
//!
//! - **Press** (`press`): speaking — fall silent and listen; listening — end the thought now; otherwise listen (the
//!   «слушаю» tone), going on with a thought left hanging. **Let go** after holding longer than 0.6 s — the thought
//!   ends now. **Stop** — everything ends.
//! - **The ear** (endpoint.rs) cuts the sound into pieces; each is recognized once («Слух», `SpeechService`) and judged
//!   by «Чутьё» (`finished`). The thought is over — the «услышала» tone, and the phrase goes through the door to
//!   Thinking (`door::Thinking`), as `opened: button` (`window` after our question, `word` after an app's word).
//! - **The voice** (mouth.rs): the answer's `say` in order, in the computer's voice.
//! - **The window**: the answer asks (`ask`), or touched a work — the computer listens six seconds by itself; the
//!   phrase goes back with `context`, and the talk layer's closed window takes it or not.
//! - **«Готово»** (К6): Thinking's `notice` is said when the computer is free — not listening, not speaking, the
//!   microphone not held by a call —; at night, in a call or without a voice of its own, a notification instead;
//!   `delivered` tells Thinking what became of it.
//! - **Speaking over** (К7): where the system cancels the echo, the microphone listens while the computer speaks; half
//!   a second of speech pauses the sound, the piece is recognized: our own echo or nothing — the sound goes on; a stop
//!   cuts it; other words wait for their voice (docs/plans/voices-apart.md): another's lets the sound go on, else they
//!   cut the answer and go to the window with why `barge`.
//! - **Two ears in a room** (К9): a phrase heard by itself that begins with a station's word is the station's.
//! - **The word** (К10, share.rs): while «Слушать слово» is on, the capture runs all the time and its sound goes only
//!   to the word's program; its `wake` opens the thought with the sound before the word.
//! - **The live talk** (live.rs): in a call the person began a live model of a cloud hears them and speaks with them by
//!   itself, where the home chose one, and gives every request to Thinking through the same door.
//!
//! The channel is one task: what it is asked, the sound, the answer's events, the mouth's news and the notices come to
//! it in turn, so its state has one owner. What it does is seen in `view()` and on the live channel (`voice`).

pub mod endpoint;
pub mod listen_live;
mod live;
pub mod mouth;
pub mod phone;
pub mod routes;
mod shadow;
pub mod share;
pub mod strip;
mod voices;
mod word;

pub use live::{LiveTalk, LiveTalks};
pub use shadow::TurnModel;
pub use voices::VoiceModel;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{FutureExt, StreamExt};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
// The test's clock: the channel's timers follow tokio's time, so a test runs them as fast as it likes.
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use self::endpoint::{Ending, Endpoint, Keyed, Step, RATE};
use self::mouth::{tones, Ask as Say, Mouth, Told as Spoken};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::private::Private;
use crate::core::requests::{self as journal, Owner, RequestHandle, RequestPhase, RequestStatus};
use crate::door::{
    self, After, Budget, By, Context, Delivery, Events, Kind, News, Notice, Notices, Opened, Outcome, Phrase, Place,
    StopWhy, Thinking, To, Told, Unasked, What, Who,
};
use crate::ear::player::ComputerPlayer;
use crate::ear::port::{Access, AudioPort, Echo, Frames};
use crate::ear::timers::{Ringer, TimerView};
use crate::locale;
use crate::sense::{self, End, EndsCall, ForUs, Hush, Window};
use crate::settings::definitions::{EchoCheck, KeyActivation, QuietHours, TalkVoice, QUIET_HOURS, TALK_VOICE};
use crate::settings::SettingsService;
use crate::speech::line::{self, Coming, Line};
use crate::speech::speech_pipeline::UtteranceAudio;
use crate::speech::tts::own_speech::OwnSpeech;
use crate::speech::vad::vad_engine::{VadEngine, VadStream};
use crate::speech::voices::Print;
use crate::speech::{SpeechService, VoiceService};
use crate::utils::time::now_ms;

/// The device the computer's channel is: the talk layer's computer.
pub const DEVICE: &str = crate::core::origin::COMPUTER;
/// The session of the talk itself, with no part (a phone's talk, docs/plans/phone-ear.md, stage 2): what is said goes
/// as any phrase does, and the channel listens again after each answer, as in a part's session.
pub const TALK: &str = "talk";

/// Where the computer's channel stands: this computer, with its screen and its speaker.
pub fn computer_place() -> Place {
    Place { device: DEVICE.to_string(), room: None, kind: Kind::Computer, screen: true, speaker: true }
}

/// A device's own talk settings over the household's (`TalkVoice`): a phone's ear says its own «Читать ответы вслух»
/// and whether it cancels its own speaker's sound (docs/plans/phone-ear.md, «Decided here»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Own {
    pub aloud: bool,
    /// The device cancels its echo: speaking over the answer works there as after the computer's echo check.
    pub echo: bool,
}
/// What the phrases of this ear are called in their origin (`Origin.name`): the app's ear, not the panel.
pub const APP: &str = "app";
/// How long the window listens by itself after our question or a work's line.
pub const WINDOW_MS: u64 = 6_000;
/// The same on a phone: held in a hand, a person thinks longer than at the computer (the phone session's note of
/// 18.12).
pub const PHONE_WINDOW_MS: u64 = 12_000;
/// Held at least this long, the key is a walkie-talkie: letting it go ends the thought; shorter, a tap (Handy's
/// `hold_threshold_ms`, its default).
pub const HOLD_MS: u64 = 300;
/// A sound of ours begun while the microphone listens reaches it this much later: the speakers' and the capture's lag.
/// The room's noise is measured by then.
const TONE_LAG_MS: u64 = 120;
/// A thought left hanging waits this long for the next press.
const PARK_MS: u64 = crate::sense::thought::PARK_MS;
/// «Готово» waits this long for the computer to be free; then the next talk reminds of it.
const NOTICE_WAITS: Duration = Duration::from_secs(10 * 60);
/// The level goes to the strip at most this often.
const LEVEL_EVERY: Duration = Duration::from_millis(125);
/// The key goes up with the last syllable, or a little before its end: a person speaking then is heard this much longer
/// (dictation's tail, docs/plans/dictation.md).
const KEY_TAIL_MS: u64 = 200;
/// A piece «Слух» failed on is asked again once, after this pause…
const HEAR_AGAIN: Duration = Duration::from_millis(300);
/// …unless the failure itself took longer than this: the person has waited enough.
const HEAR_AGAIN_WITHIN: Duration = Duration::from_secs(4);
/// The first second of our own speech is not listened to: the echo cancelling settles.
const BARGE_DEAF_MS: u64 = 1_000;
/// Speech this long over ours pauses it.
const BARGE_SPEECH_MS: u64 = 500;
/// A paused answer goes on at most this late when what was heard is not for us.
const BARGE_RESUME: Duration = Duration::from_secs(2);
/// Words over the answer wait for their voice (`Held`) at most this long, the answer paused.
const HELD_MOST: Duration = Duration::from_secs(3);
/// No more speech for this long: the words over the answer are over.
const HELD_QUIET: Duration = Duration::from_millis(600);
/// Another's voice is believed over the answer from this much speech on, or once the words are over: the longer, the
/// surer, and a paused answer costs the person who speaks nothing.
const HELD_SURE_SECS: f32 = 2.0;
/// The channel's own words heard back over its speech this many times, with no echo check made: it hears itself.
const OWN_WORDS_TIMES: u8 = 2;
/// Fewer words than this may be the person's own, said after ours.
const OWN_WORDS_LEAST: usize = 3;
/// Beside another's voice the words over the answer are read in pieces of this length at most: a TV makes no pauses, and
/// «хватит» said over it must not wait for one.
const ASIDE_PIECE: Duration = Duration::from_millis(2_500);
/// What is said after the speech over the answer was cut off to be heard is kept this long for the rest of the phrase.
const BARGE_KEPT: usize = RATE as usize * 10;
/// The echo check's phrase is heard for this long after it was said.
const CHECK_TAIL_MS: u64 = 600;
/// Less sound than this while the check's phrase was said: the microphone gave nothing, and that is no check.
const CHECK_SOUND_LEAST_MS: u64 = 500;
/// How long Thinking may say nothing at all before the channel gives up on the turn (the contract's rule 7).
const TURN_SILENT: Duration = Duration::from_secs(60);
/// A part's session (docs/plans/touch-voice.md) listens this long without a word, then ends.
const SESSION_QUIET: Duration = Duration::from_secs(60);
/// While a work the session began may act, the quiet does not count, up to this: the work's «готово» counts as a word.
const SESSION_WORK: Duration = Duration::from_secs(5 * 60);
/// A session's listening shorter than this is not begun: the quiet is over.
const SESSION_LEAST: Duration = Duration::from_secs(1);
/// A session with its microphone off (the call's «Выключить микрофон», docs/plans/simpler-hub.md, stage 1) does not
/// count its quiet; left so this long, it ends.
const SESSION_MUTED: Duration = Duration::from_secs(30 * 60);
/// The microphone gives no sound at all this long: the ear stops listening (27.11, the trial of main: with macOS's
/// question about the microphone open, no frames came and «Слушаю» stayed on for good).
const NO_SOUND: Duration = Duration::from_secs(20);
/// The same before the thought's first sound: macOS's question about the microphone is read, the hand goes to
/// «Разрешить» (27.11, the owner: 20 s closed the listening just before the answer).
const NO_SOUND_YET: Duration = Duration::from_secs(60);
/// The first sound after this long a wait (macOS asked): the «слушаю» tone again — now it hears.
const LATE_SOUND: Duration = Duration::from_millis(1500);
/// The plain sound kept while «Микрофон всегда включён» is on: the thought an app's word opens takes what came after
/// the word from it, the room's noise from what came before.
const HEARD_KEEP_MS: i64 = 3_000;
/// An app's word over an answer pauses it while the word is checked (`Overheard`), no longer than this: a check not
/// back by then leaves the word as it was heard. It takes a third of a second: the sound after the word and the look.
const OVERHEARD_MOST: Duration = Duration::from_millis(1_500);
/// A ringing timer's ring comes again this often, from one ring's start to the next (stage 6 of
/// docs/plans/agent-first-decisions.md).
const RING_EVERY: Duration = Duration::from_millis(2_500);
/// The least loudness of a timer's ring, in percent, whatever the talk's sounds are set to: a timer is to be heard.
const RING_LEAST: u8 = 50;

/// What the channel does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Quiet,
    Listening,
    Recognizing,
    Thinking,
    Speaking,
    /// Listening by itself after our question, a work's line, a notice.
    Window,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Quiet => "quiet",
            State::Listening => "listening",
            State::Recognizing => "recognizing",
            State::Thinking => "thinking",
            State::Speaking => "speaking",
            State::Window => "window",
        }
    }
}

/// What is seen of the channel: its state and the strip's details.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub state: State,
    /// Why the window is open: `question`, `work`, `ready`, `barge`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Seconds left of the window, or of the silence a hanging thought waits for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<u64>,
    /// The journal's request of the turn going on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// The thought left hanging, which the next press goes on with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parked: Option<String>,
    /// A line the channel said of itself last («Жду.», «Слушать некому…»), for the strip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the ear has heard of the thought so far, piece by piece, while the person speaks (the pill shows it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
    /// The phrase of the answer that sounds now (the pill underlines it in the answer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saying: Option<String>,
    /// It heard its own words back over its speech, with no echo check made: a voice does not cut it until it starts
    /// again or the check passes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hears_itself: bool,
    /// Why the ear could not do its part, as a code the pill turns into words and a button (`Problem`). Told once,
    /// in the view of the moment it happened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The same in a person's words, where the code does not say it all: why a service does not talk («У вас на счёте в
    /// сервисе нет денег.»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem_why: Option<String>,
    /// The language «Слух» hears in (`ru`, `en`); none — the model tells it by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The timers the gateway keeps on this computer, the ringing ones first: the pill counts down the soonest and
    /// shows a ringing one with its «Стоп» (stage 6 of docs/plans/agent-first-decisions.md).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub timers: Vec<TimerView>,
    /// The part whose session stands (docs/plans/touch-voice.md): `touch` — every thought goes to «Управление экраном»
    /// and the channel listens again after each. The pill shows it with its «Хватит».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The part the phrase heard or answered now is said to, in a session or by its key held (`touch`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Where the last phrase went while a work acted (docs/plans/continuous-talk.md, А4): `added` into the work,
    /// `queued` behind it, `stopped` it. The island shows it under the session's name; the next phrase clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub went: Option<String>,
    /// The answer's lines shown and not said (А5: «Отвечать голосом» off), until the next phrase.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// The phrase that went to Thinking last, until the next listening: a phone shows it as the person's line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase: Option<String>,
    /// A line of the person's that a live model answers by itself, for a phone's screen. Told once.
    #[serde(skip)]
    pub said: Option<String>,
    /// Why the last session ended (`quiet`, `closing`, `stop`, `moved`, `muted`…), until another begins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<String>,
    /// The session stands with its microphone off (the call's «Выключить микрофон», docs/plans/simpler-hub.md, stage
    /// 1): the ear is closed and opens again when it is turned back on; the session does not end by its quiet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// The service whose live model hears and speaks in this call («OpenAI»): all that is said goes to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
    /// The same by its id, for a phone's screen.
    #[serde(skip)]
    pub live_by: Option<&'static str>,
}

impl Default for View {
    fn default() -> View {
        View {
            state: State::Quiet,
            why: None,
            wait: None,
            request: None,
            parked: None,
            note: None,
            heard: None,
            saying: None,
            hears_itself: false,
            problem: None,
            problem_why: None,
            language: None,
            timers: Vec::new(),
            session: None,
            part: None,
            went: None,
            shown: None,
            phrase: None,
            over: None,
            muted: false,
            live: None,
            live_by: None,
            said: None,
        }
    }
}

/// Why the ear could not do its part (`View::problem`): each has its own words and button in the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The system gives DuoWave no microphone.
    Mic,
    /// Nobody to recognize: «Слух» is not chosen.
    Hearing,
    /// The microphone gave no sound at all.
    Silent,
    /// Thinking said nothing for a minute.
    Thinking,
    /// The computer has no voice of its own: the answer is only shown.
    Voice,
    /// The live model's line broke: the call goes on with our own ear and voice.
    Live,
    /// The same, and the line never opened.
    NoLive,
}

impl Problem {
    pub fn as_str(self) -> &'static str {
        match self {
            Problem::Mic => "mic",
            Problem::Hearing => "hearing",
            Problem::Silent => "silent",
            Problem::Thinking => "thinking",
            Problem::Voice => "voice",
            Problem::Live => "live",
            Problem::NoLive => "no_live",
        }
    }
}

/// What the channel needs: the device's sound, the door, recognition and the computer's voice, the settings, the bus.
#[derive(Clone)]
pub struct Deps {
    pub port: Arc<dyn AudioPort>,
    pub thinking: Arc<dyn Thinking>,
    /// «Слух»: the home's recognition (SpeechService, through «Дом»'s chain).
    pub hear: Arc<dyn Hear>,
    /// The computer's voice (VoiceService::for_computer).
    pub speak: Arc<dyn Speak>,
    pub settings: Arc<SettingsService>,
    pub events: EventBus,
    /// The words of the home's stations — their «Алиса» and their activator apps' words (К9).
    pub others: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    /// What the assistant is called here: the character's name and the words it is called by. A stop said over the
    /// answer may have it beside («ДиВи, хватит»).
    pub names: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    /// Where the question's trip is written, as every ear writes it (`Trips`).
    pub trips: Arc<dyn Trips>,
    /// The event log (`course_events`, rule 4 of docs/ARCHITECTURE.md): a part's session begun and ended, with why
    /// (`talk.session`, docs/plans/continuous-talk.md, А1).
    pub course: Arc<dyn Fn(crate::course::Event) + Send + Sync>,
    /// Whether a work's notice is said: its part's «Отвечать голосом» (the screen's, docs/plans/continuous-talk.md,
    /// А5). The computer's own switch is the channel's to read (`TalkVoice::aloud`).
    pub says_work: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// Where the channel stands: the computer (`computer_place`), or a phone's ear (docs/plans/phone-ear.md, stage 2).
    /// The computer's own hands, its music and the live channel's `voice` are the computer's only.
    pub place: Place,
    /// The computer's own player: quieter under the computer's talk, its keys among the computer's hands, and the hands
    /// Thinking sends it. A phone's ear passes those on too.
    pub player: Arc<dyn ComputerPlayer>,
    /// The minute of the day by the home's clock now: the quiet hours are read by it.
    pub home_minute: Arc<dyn Fn() -> u16 + Send + Sync>,
    /// The device's own talk settings; None — the household's, as the settings hold them.
    pub own: Option<Own>,
    /// The person began to talk here by their own act (a press, an app's word, a session's button): their talk on
    /// another device ends (decision 1 of docs/plans/phone-ear.md). Given the channel's person, if it knows one.
    pub took: Arc<dyn Fn(Option<String>) + Send + Sync>,
    /// Smart Turn, in shadow (`shadow`): it reads at each pause whether the turn is whole, and decides nothing. None —
    /// no model here.
    pub turn_model: Option<TurnModel>,
    /// «Различать голоса» (`voices`): it reads whose voice a phrase was said in. None — no model here, and no phrase
    /// is judged.
    pub voice_model: Option<VoiceModel>,
    /// The home's live model, for the calls begun here (`live`). None: the channel's own ear and voice only.
    pub live: Option<Arc<dyn LiveTalks>>,
}

impl Deps {
    /// Whether a call begun here is a live model's: the home has one, and this device says answers aloud and can play a
    /// voice that comes piece by piece.
    fn takes_live(&self, aloud: bool) -> bool {
        aloud && self.port.plays_on() && self.live.as_ref().is_some_and(|live| live.ready())
    }
}

/// Where an ear writes the question's trip — the same for every ear, a station's session writes it so too
/// (`core::requests`, the journal): the ear opens the trip when it starts listening, writes its own steps (listen,
/// recognize, speak) and ends it once the answer is said; Thinking on this gateway goes on in the same trip, one
/// request per phrase. The panel's orbit follows any ear's trip, not only a station's (the owner, 27.11: «не
/// привязано к колонке… любое ухо тоже сообщает»).
pub trait Trips: Send + Sync {
    /// A question begins on this ear; None — no journal now (the gateway stops).
    fn begin(&self) -> Option<Arc<RequestHandle>>;
    /// The question goes to Thinking: Thinking here goes on in this trip; Thinking on another gateway (the hub of a
    /// Турбо) opens its own, which the trip names when it begins (`RequestHandle::thought_in`).
    fn offer(&self, trip: Arc<RequestHandle>);
}

/// No journal: the trips go nowhere (a channel without one, in tests).
pub struct NoTrips;

impl Trips for NoTrips {
    fn begin(&self) -> Option<Arc<RequestHandle>> {
        None
    }

    fn offer(&self, _trip: Arc<RequestHandle>) {}
}

/// «Слух», as the channel uses it: a piece of 16 kHz mono in, its text out.
pub trait Hear: Send + Sync {
    /// Somebody is there to recognize.
    fn ready(&self) -> bool;
    /// It hears at home, not in a cloud.
    fn at_home(&self) -> bool;
    /// The model that hears now, for the journal's Recognize step (docs/plans/onboarding-computer.md, part G).
    fn model(&self) -> Option<String> {
        None
    }
    /// The language it hears in (`ru`, `en`), for the pill's letters; none — the model tells it by itself.
    fn language(&self) -> Option<String> {
        None
    }
    /// The model that tells a voice from any other sound; none — this computer has none.
    fn voice_check(&self) -> Option<Arc<dyn VadEngine>> {
        None
    }
    fn recognize(&self, pcm: Vec<i16>) -> futures::future::BoxFuture<'static, Result<Recognized, String>>;
    /// The same without asking first whether there is a voice in the piece. For the second check of a word alone
    /// (channel/word.rs): said quietly, the word has no voice for that model, and recognition still reads it; what it
    /// makes up of a click is not like the word.
    fn recognize_any(&self, pcm: Vec<i16>) -> futures::future::BoxFuture<'static, Result<Recognized, String>> {
        self.recognize(pcm)
    }
    /// A line that hears a piece while it is said, for one ear (docs/plans/audio-providers.md, stage 3); none — whole
    /// pieces only, as at home.
    fn line(&self) -> Option<Line> {
        None
    }
    /// What the line settled, `took` after the piece's end, as `recognize` gives it.
    fn read(&self, heard: crate::speech::heard::Heard, took: Duration) -> Recognized {
        let _ = took;
        Recognized { text: heard.text, ..Recognized::default() }
    }
}

/// A piece's words: those its line has settled, else it is recognized whole.
async fn words_of(hear: &dyn Hear, pcm: Vec<i16>, coming: Option<Coming>) -> Result<Recognized, String> {
    if let Some(coming) = coming {
        let ended = Instant::now();
        match coming.settled(line::SETTLES_IN).await {
            Ok(heard) => return Ok(hear.read(heard, ended.elapsed())),
            Err(error) => tracing::warn!(target: "talk", "the line lost a piece, it is recognized whole: {error:#}"),
        }
    }
    hear.recognize(pcm).await
}

/// What «Слух» heard in a piece: its text, the language the recognizer detected in it (never one it was told), and the
/// language of a recognition model that knows one only. The phrase's language follows `locale::phrase::decide`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recognized {
    pub text: String,
    pub language: Option<String>,
    pub model: Option<String>,
}

/// The computer's voice, as the channel uses it: a phrase in, its sound and rate out.
pub trait Speak: Send + Sync {
    /// The home has a voice of its own for the computer.
    fn ready(&self) -> bool;
    fn synthesize(
        &self,
        text: &str,
        cancel: &CancellationToken,
    ) -> futures::future::BoxFuture<'static, Option<(Vec<i16>, u32)>>;
    /// The person has begun to speak: an answer may be said soon.
    fn soon(&self) {}
    /// The voice of one answer whose words are only said (core/private.rs): a voice of the home, else, unless they are
    /// kept from the clouds (`only_home`), the voice as set. One that does not know the way says none of them.
    fn for_private(&self, only_home: bool) -> Arc<dyn Speak> {
        let _ = only_home;
        Arc::new(NoVoice)
    }
}

/// No voice at all.
struct NoVoice;

impl Speak for NoVoice {
    fn ready(&self) -> bool {
        false
    }

    fn synthesize(
        &self,
        _text: &str,
        _cancel: &CancellationToken,
    ) -> futures::future::BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        Box::pin(async { None })
    }
}

/// The home's «Слух» for the channel: `SpeechService::recognize`, with «Дом»'s chain behind it (a Турбо, the own
/// server, the cloud) under `away`.
pub struct HomeHearing(pub Arc<SpeechService>);

impl Hear for HomeHearing {
    fn ready(&self) -> bool {
        self.0.recognizes()
    }

    fn at_home(&self) -> bool {
        self.0.at_home()
    }

    fn model(&self) -> Option<String> {
        self.0.ear()
    }

    /// ASR_LANGUAGE, else the household's language: what recognition is asked to hear (`speech::asr::wanted_language`).
    fn language(&self) -> Option<String> {
        crate::speech::asr::wanted_language(
            self.0.config().asr.language.as_deref(),
            crate::locale::text::household_now(),
        )
    }

    fn voice_check(&self) -> Option<Arc<dyn VadEngine>> {
        self.0.voice_check()
    }

    fn recognize(&self, pcm: Vec<i16>) -> futures::future::BoxFuture<'static, Result<Recognized, String>> {
        let speech = self.0.clone();
        Box::pin(async move {
            // Only a voice is recognized (finding 52 of docs/plans/continuous-talk-b9-fixes.md): of a click or a breath
            // the model makes «Okay.», of our own «слушаю» tone «Да.», and they went into works' names and plans.
            let pcm = match speech.voice_check() {
                Some(vad) => match voiced(vad, pcm).await {
                    Some(pcm) => pcm,
                    None => return Ok(Recognized::default()),
                },
                None => pcm,
            };
            heard_in(&speech, pcm).await
        })
    }

    fn recognize_any(&self, pcm: Vec<i16>) -> futures::future::BoxFuture<'static, Result<Recognized, String>> {
        let speech = self.0.clone();
        Box::pin(async move { heard_in(&speech, pcm).await })
    }

    /// Only a voice goes out, as in `recognize`.
    fn line(&self) -> Option<Line> {
        let line = self.0.line()?;
        Some(match self.0.voice_check() {
            Some(vad) => line.once_voiced(vad),
            None => line,
        })
    }

    fn read(&self, heard: crate::speech::heard::Heard, took: Duration) -> Recognized {
        self.0.read(heard, &[], took).into()
    }
}

impl From<crate::speech::Recognition> for Recognized {
    fn from(heard: crate::speech::Recognition) -> Recognized {
        Recognized { text: heard.text, language: heard.language, model: heard.model_language }
    }
}

/// What the home's recognition hears in the piece, as it is.
async fn heard_in(speech: &SpeechService, pcm: Vec<i16>) -> Result<Recognized, String> {
    let to_ms = pcm.len() as f64 * 1000.0 / f64::from(RATE);
    let audio = UtteranceAudio { pcm, from_ms: 0.0, to_ms, gain_db: 0.0 };
    let heard = speech.recognize(&audio, &[], &CancellationToken::new()).await;
    heard.map(Recognized::from).map_err(|error| format!("{error:#}"))
}

/// The piece from its first voice on, by the model that tells a voice from any other sound; None — no voice in it.
async fn voiced(vad: Arc<dyn VadEngine>, pcm: Vec<i16>) -> Option<Vec<i16>> {
    let ms = pcm.len() as u64 * 1000 / u64::from(RATE);
    let checked = pcm.clone();
    match tokio::task::spawn_blocking(move || duowave_dictation::pieces::voiced_or_why(vad.as_ref(), &checked)).await {
        Ok(Ok(voice)) => Some(voice),
        Ok(Err(why)) => {
            tracing::info!(
                target: "talk",
                "a piece of {ms} ms has no voice in it: not recognized (speech {} ms, likeliest {:.2}, peak {:.0} dB)",
                why.speech.as_millis(),
                why.likeliest,
                why.peak_db
            );
            None
        }
        // The check itself failed: the piece is recognized as it came.
        Err(_) => Some(pcm),
    }
}

/// The computer's voice for the channel: `VoiceService::for_computer` — the Турбо's voice, the own server, the cloud,
/// its ready phrases first.
pub struct HomeVoice {
    voice: Arc<VoiceService>,
    engine: Engine,
}

/// Which of the home's voices speaks here now.
type Engine = fn(&VoiceService) -> Option<Arc<OwnSpeech>>;

impl HomeVoice {
    pub fn of_computer(voice: Arc<VoiceService>) -> HomeVoice {
        HomeVoice { voice, engine: VoiceService::for_computer }
    }

    /// A phone's: with Alice's voice chosen it speaks too (`VoiceService::for_phone`).
    pub fn of_phone(voice: Arc<VoiceService>) -> HomeVoice {
        HomeVoice { voice, engine: VoiceService::for_phone }
    }
}

impl Speak for HomeVoice {
    fn ready(&self) -> bool {
        // DuoWave's voice closed by its budget, and no other: what was kept ahead is still said.
        (self.engine)(&self.voice).is_some() || self.voice.duowave_closed().is_some()
    }

    fn soon(&self) {
        if let Some(speech) = (self.engine)(&self.voice) {
            speech.soon();
        }
    }

    fn synthesize(
        &self,
        text: &str,
        cancel: &CancellationToken,
    ) -> futures::future::BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        let Some(speech) = (self.engine)(&self.voice) else {
            let kept = self.voice.last_word(text).and_then(|wav| crate::speech::audio::pcm::decode_wav(&wav).ok());
            return Box::pin(async move { kept.map(|wav| (wav.pcm, wav.sample_rate)) });
        };
        let (text, cancel) = (text.to_string(), cancel.clone());
        Box::pin(async move { sound_of(&speech, &text, &cancel, false).await })
    }

    fn for_private(&self, only_home: bool) -> Arc<dyn Speak> {
        Arc::new(PrivateVoice { voice: self.voice.clone(), engine: self.engine, only_home, told: Arc::default() })
    }
}

/// A phrase's sound and rate; None — the voice did not give it, and the log says why. Of private words it says only
/// that: a voice's own complaint may repeat what it was asked to say.
async fn sound_of(
    speech: &OwnSpeech,
    text: &str,
    cancel: &CancellationToken,
    private: bool,
) -> Option<(Vec<i16>, u32)> {
    match speech.synthesize_wav(text, cancel).await {
        Ok(wav) => match crate::speech::audio::pcm::decode_wav(&wav) {
            Ok(wav) => Some((wav.pcm, wav.sample_rate)),
            Err(error) => {
                tracing::warn!(target: "talk", "the computer's voice gave a sound it cannot play: {error:#}");
                None
            }
        },
        Err(_) if cancel.is_cancelled() => None,
        Err(_) if private => {
            tracing::info!(target: "talk", "a voice did not take private words");
            None
        }
        Err(error) => {
            tracing::warn!(target: "talk", "the computer's voice did not answer: {error:#}");
            None
        }
    }
}

/// The computer's voice for one answer of private words (`Speak::for_private`).
struct PrivateVoice {
    voice: Arc<VoiceService>,
    engine: Engine,
    only_home: bool,
    /// Said already that no voice of the home could say them.
    told: Arc<std::sync::atomic::AtomicBool>,
}

impl Speak for PrivateVoice {
    fn ready(&self) -> bool {
        self.voice.at_home().is_some() || (self.engine)(&self.voice).is_some()
    }

    fn synthesize(
        &self,
        text: &str,
        cancel: &CancellationToken,
    ) -> futures::future::BoxFuture<'static, Option<(Vec<i16>, u32)>> {
        let (at_home, as_set) = (self.voice.at_home(), (self.engine)(&self.voice));
        let (only_home, told) = (self.only_home, self.told.clone());
        let (text, cancel) = (text.to_string(), cancel.clone());
        Box::pin(async move {
            if let Some(home) = &at_home {
                let sound = sound_of(home, &text, &cancel, true).await;
                if sound.is_some() || cancel.is_cancelled() {
                    return sound;
                }
            }
            let as_set = as_set?;
            if !only_home {
                let same = at_home.is_some_and(|home| Arc::ptr_eq(&home, &as_set));
                return if same { None } else { sound_of(&as_set, &text, &cancel, true).await };
            }
            // Why it is quiet, once, in the voice as set.
            if told.swap(true, std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            sound_of(&as_set, &crate::tr!(services::private_needs_home_voice), &cancel, false).await
        })
    }
}

/// An app's word heard on the computer (К10): which word, the agent it names, the sound before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Woken {
    pub word: String,
    /// The forms recognition may write it in: the text loses them at its start.
    pub heard: Vec<String>,
    pub agent: Option<String>,
    pub before: Vec<i16>,
    /// When the word ended (unix ms, the word app's clock): the thought takes the computer's own sound from then on,
    /// and `before` only when the channel kept none. None — `before` only.
    pub at_ms: Option<i64>,
    /// The sound up to the word's moment, for the second check of the word by the home's recognition (`word`): its
    /// package asks for it. None — the word stands as it was heard.
    pub check: Option<Vec<i16>>,
}

/// An app's word heard over an answer, or while one is thought, and checked before anything stops: the answer waits,
/// paused, and goes on from where it was when the word was none.
struct Overheard {
    woken: Woken,
    until: Instant,
    /// The microphone's sound since, when the channel keeps none by itself (`Actor::heard`): the command's beginning.
    after: Vec<i16>,
    /// What was recognized over the answer meanwhile: it is weighed only once the word was none.
    over: Vec<Heard>,
}

/// What the echo check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checked {
    pub ok: bool,
    pub heard: String,
}

enum Command {
    /// The gateway stops: the microphone and the sound end, and the channel with them.
    Shutdown,
    /// «Сказать» or the key; `held` — the key is down now and its release ends the thought. `part`: a part's own key
    /// (`touch`), the phrase is said to it.
    Press {
        held: bool,
        part: Option<&'static str>,
    },
    Release {
        held_ms: u64,
    },
    /// The held key typed something with another one: its press means nothing.
    Drop,
    Stop,
    /// The person's talk moved to another device of theirs (docs/plans/phone-ear.md, decision 1): everything stops
    /// as by `Stop`, and a session ends by `moved`.
    Moved,
    Word(Woken),
    Check(oneshot::Sender<Result<Checked, String>>),
    /// The timers the gateway keeps here, as they are now (`Ringer::timers`).
    Timers(Vec<TimerView>),
    /// A timer came due: its line, said after a ring (`Ringer::rang`).
    Rang(String),
    /// A part's session begins (docs/plans/touch-voice.md), and why: `button`; `command`, a command said to the part,
    /// which listens on (docs/plans/continuous-talk.md, А2); `phrase`, the talk's own asked for in words; `answer`,
    /// after an answer with «Разговор после ответа» on (docs/plans/continuous-talk-b.md, Б2). All but `button` leave
    /// what goes on to finish.
    Session {
        part: &'static str,
        why: &'static str,
    },
    /// The settings changed: the capture follows them.
    Settings,
    /// The session ends by its button.
    SessionEnd,
    /// The session's microphone goes off or on again; the session stands (docs/plans/simpler-hub.md, stage 1).
    SessionMute(bool),
}

/// How the app hears the key «Сказать» (desktop/src-tauri/src/hotkey.rs tells it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyHeard {
    /// Another program holds it: the app could not register it.
    pub taken: bool,
    /// The app hears it in every program.
    pub everywhere: bool,
    /// A modifier alone that waits for Accessibility.
    pub needs_access: bool,
    /// The combination that works beside it.
    pub spare: Option<&'static str>,
}

/// Who is given every view of a channel.
type Followers = Arc<Mutex<Vec<mpsc::UnboundedSender<View>>>>;

/// The view as the channel changes it: seen now by whoever looks, and each in turn by those who follow it.
struct Views {
    now: watch::Sender<View>,
    each: Followers,
}

impl Views {
    fn send_modify(&self, change: impl FnOnce(&mut View)) {
        self.now.send_modify(change);
        let mut each = self.each.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !each.is_empty() {
            let view = self.now.borrow().clone();
            each.retain(|follower| follower.send(view.clone()).is_ok());
        }
    }
}

/// The channel's handle: what the routes, the app's key and the word ask it.
pub struct VoiceChannel {
    commands: mpsc::UnboundedSender<Command>,
    view: watch::Receiver<View>,
    followers: Followers,
    /// The person signed in on this computer's panel who pressed «Сказать» last: their talk and memory.
    person: Arc<Mutex<Option<(String, String)>>>,
    settings: Arc<SettingsService>,
    port: Arc<dyn AudioPort>,
    sound: broadcast::Sender<Arc<Vec<i16>>>,
    /// The key «Сказать» as chosen (К4): the app registers it, and again when it changes.
    key: watch::Sender<String>,
    /// How the app hears the key.
    key_heard: Mutex<KeyHeard>,
    /// Whether an activator app stands on this computer: «Слушать слово» shows only then (К10).
    word_apps: std::sync::OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
}

impl VoiceChannel {
    /// The channel starts its task.
    pub fn start(deps: Deps) -> Arc<VoiceChannel> {
        // The microphone chosen before (the first steps or «Слух»): the port listens with it from the first capture.
        let chosen = deps.settings.get(&TALK_VOICE, None).unwrap_or_default();
        deps.port.set_input(chosen.input.as_deref());
        deps.port.set_output(chosen.output.as_deref());
        if let Some(canceller) = deps.port.canceller() {
            deps.port.set_canceller(canceller.on(chosen.canceller));
        }
        let (commands, receiver) = mpsc::unbounded_channel();
        let (now, view) = watch::channel(View::default());
        let followers = Followers::default();
        let view_by = Views { now, each: followers.clone() };
        let person = Arc::new(Mutex::new(None));
        let (sound, _) = broadcast::channel(64);
        let channel = Arc::new(VoiceChannel {
            commands,
            view,
            followers,
            person: person.clone(),
            settings: deps.settings.clone(),
            port: deps.port.clone(),
            sound: sound.clone(),
            key: watch::channel(crate::settings::definitions::talk_key(&deps.settings)).0,
            key_heard: Mutex::default(),
            word_apps: std::sync::OnceLock::new(),
        });
        let (told_by, told) = mpsc::unbounded_channel();
        let mouth = Mouth::start(deps.port.clone(), deps.speak.clone(), told_by);
        let notices = deps.thinking.notices();
        let actor = Actor {
            mouth,
            told,
            notices,
            view: view_by,
            person,
            sound,
            state: State::Quiet,
            capture: Capture::Off,
            frames: None,
            ear: None,
            turn: None,
            parked: None,
            waiting: VecDeque::new(),
            telling: None,
            barge: None,
            check: None,
            proof: None,
            overheard: None,
            next: 0,
            level_at: Instant::now(),
            loudest: 0.0,
            window_until: None,
            word_on: false,
            heard: VecDeque::new(),
            owner: journal::new_owner(),
            saying: None,
            problem: None,
            problem_why: None,
            unsaid: false,
            timers: Vec::new(),
            ring_at: None,
            ring_lines: VecDeque::new(),
            struck: false,
            ring_saying: None,
            own_saying: None,
            sounding: None,
            cut_by: None,
            part: None,
            key_part: None,
            key_talk: None,
            session: None,
            quiet_next: false,
            tone_at: None,
            ending_until: None,
            went: None,
            shown: None,
            voices: voices::Voices::default(),
            own_words: 0,
            live: None,
            exchanges: VecDeque::new(),
            deps,
        };
        tokio::spawn(actor.run(receiver));
        channel
    }

    pub fn press(&self) {
        let _ = self.commands.send(Command::Press { held: false, part: None });
    }

    /// The key went down: as `press`, and while it is held no pause ends the thought — its release does.
    pub fn press_held(&self) {
        let _ = self.commands.send(Command::Press { held: true, part: None });
    }

    /// A part's own key went down (docs/plans/touch.md: ⌃⌥ Space, «Управление экраном»): as `press_held`, and the
    /// thought is said to that part (`To::part`).
    pub fn press_held_for(&self, part: &'static str) {
        let _ = self.commands.send(Command::Press { held: true, part: Some(part) });
    }

    /// The gateway stops: the microphone closes, the sound stops, the channel ends.
    /// A part's session begins (docs/plans/touch-voice.md, the button of «Управление экраном»): the microphone opens,
    /// every thought goes to the part, and the channel listens again after each, until a minute of quiet, «хватит» or
    /// `end_session`.
    pub fn session(&self, part: &'static str) {
        let _ = self.commands.send(Command::Session { part, why: "button" });
    }

    /// A command said to the part by this computer's voice listens on (docs/plans/continuous-talk.md, А2): the part's
    /// session begins with no button, and what goes on — the command's own turn, its line — is not stopped: the session
    /// listens once it is over. A session that stands goes on.
    pub fn listen_on(&self, part: &'static str) {
        let _ = self.commands.send(Command::Session { part, why: "command" });
    }

    /// The session ends; what it began goes on.
    pub fn end_session(&self) {
        let _ = self.commands.send(Command::SessionEnd);
    }

    /// The session's microphone goes off (`muted`) or on again; the session stands (the call's «Выключить микрофон»,
    /// docs/plans/simpler-hub.md, stage 1). Without a session it does nothing.
    pub fn mute_session(&self, muted: bool) {
        let _ = self.commands.send(Command::SessionMute(muted));
    }

    pub fn shutdown(&self) {
        let _ = self.commands.send(Command::Shutdown);
    }

    pub fn release(&self, held_ms: u64) {
        let _ = self.commands.send(Command::Release { held_ms });
    }

    /// The key held was a part of a shortcut or of a letter (the right ⌥ and another key): what its press opened
    /// closes with nothing sent, and a talk that stood listens on.
    pub fn drop_held(&self) {
        let _ = self.commands.send(Command::Drop);
    }

    /// The person stopped the talk (the strip's ×): silence. The strip's page folds the pill into its line at once
    /// (27.11: the × did nothing a person could see; 28.11: the page folds it, the window stays as the line).
    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    /// The pill's «Хватит»: the talk stops as by `stop`, but the pill stays with its words to be read.
    pub fn hush(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    /// The person went on talking on another device of theirs: this one falls silent (docs/plans/phone-ear.md,
    /// decision 1). A channel that does nothing stays as it is.
    pub fn moved(&self) {
        let _ = self.commands.send(Command::Moved);
    }

    /// Whom this channel hears now: the person set last (`set_person`), by id; None — the household's voice.
    pub fn person(&self) -> Option<String> {
        self.person.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().map(|(id, _)| id.clone())
    }

    /// An app's word woke the computer (К10).
    pub fn woken(&self, woken: Woken) {
        let _ = self.commands.send(Command::Word(woken));
    }

    /// The echo check (К7): the computer says a phrase and listens to itself.
    pub async fn check(&self) -> Result<Checked, String> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(Command::Check(reply)).map_err(|_| crate::tr!(devices::voice_channel_has))?;
        answer.await.map_err(|_| crate::tr!(devices::voice_channel_has))?
    }

    /// The person on this computer's panel: who speaks into its microphone from now on.
    pub fn set_person(&self, id: &str, name: &str) {
        *self.person.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((id.to_string(), name.to_string()));
    }

    pub fn view(&self) -> View {
        self.view.borrow().clone()
    }

    /// The view as it changes: the app's strip follows it (К8).
    pub fn watch(&self) -> watch::Receiver<View> {
        self.view.clone()
    }

    /// Every view from now on, none passed by: a problem and a line of an answer are in one of them only, and a phone
    /// shows them all.
    pub fn follow(&self) -> mpsc::UnboundedReceiver<View> {
        let (follower, views) = mpsc::unbounded_channel();
        self.followers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(follower);
        views
    }

    pub fn settings(&self) -> TalkVoice {
        self.settings.get(&TALK_VOICE, None).unwrap_or_default()
    }

    pub fn port(&self) -> &Arc<dyn AudioPort> {
        &self.port
    }

    /// The ear's sound as it is captured, for the word's program (share.rs): only while «Слушать слово» is on.
    pub fn sound(&self) -> broadcast::Receiver<Arc<Vec<i16>>> {
        self.sound.subscribe()
    }

    /// The strip asked for the panel's window: the app follows this (К8).
    pub fn open_panel(&self) {
        strip::bus().open_panel();
    }

    pub fn panel_asked(&self) -> watch::Receiver<u64> {
        strip::bus().panel_asked()
    }

    /// The key «Сказать» as it changes: the app follows it.
    pub fn key(&self) -> watch::Receiver<String> {
        self.key.subscribe()
    }

    /// Whether a person chose the key: the usual one has a spare beside it.
    pub fn key_chosen(&self) -> bool {
        self.settings.get(&crate::settings::definitions::TALK_KEY, None).is_some()
    }

    /// A new key was chosen (the routes).
    pub fn key_changed(&self, key: &str) {
        self.key.send_replace(key.to_string());
    }

    /// How the app hears the key now: another program may hold it, a modifier alone may wait for Accessibility.
    pub fn set_key_heard(&self, heard: KeyHeard) {
        *self.key_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = heard;
    }

    pub fn key_heard(&self) -> KeyHeard {
        *self.key_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Who tells whether an activator app stands here (the gateway, once its apps are known).
    pub fn set_word_apps(&self, word_apps: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.word_apps.set(word_apps);
    }

    /// An activator app stands on this computer.
    pub fn word_app(&self) -> bool {
        self.word_apps.get().is_some_and(|word_apps| word_apps())
    }

    /// The settings changed (the routes): the capture follows «Слушать слово» at once.
    pub fn settings_changed(&self) {
        // The task reads the settings on every step; a press-free change of the word's switch is picked up here.
        let _ = self.commands.send(Command::Settings);
    }
}

/// The channel rings the timers the gateway keeps on this computer (the skill's scheduler tells it when).
impl Ringer for VoiceChannel {
    fn timers(&self, device: &str, timers: Vec<TimerView>) {
        if device == DEVICE {
            let _ = self.commands.send(Command::Timers(timers));
        }
    }

    fn rang(&self, device: &str, _timer: &TimerView, line: &str) {
        if device == DEVICE {
            let _ = self.commands.send(Command::Rang(line.to_string()));
        }
    }
}

/// Who ends a thought the key does not hold (a tap, «два нажатия», «Сказать»): «Чутьё»'s pause and the next press
/// (`auto_end`, the default), or the next press only — Handy's way (the owner, 27.11).
fn untouched(voice: &TalkVoice) -> Keyed {
    if voice.auto_end {
        Keyed::Free
    } else {
        Keyed::Locked
    }
}

/// How the port captures now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Capture {
    Off,
    Plain,
    Voice,
}

/// A thought being heard.
struct Ear {
    endpoint: Endpoint,
    opened: Opened,
    after: Option<After>,
    answer_to: Option<String>,
    over: Option<String>,
    /// Opened by a phrase said while a turn thought (docs/plans/continuous-talk-b.md, Б1): a stop word stops it and
    /// nothing goes; else it goes after `joins`.
    harked: bool,
    /// Begun over our voice: a stop with a name or a thanks beside it is a stop, and after «подожди» nothing goes.
    over_voice: bool,
    /// The phrase of the turn it stopped, which nothing had answered yet: sent as one with this one.
    joins: Option<String>,
    /// The turn it stopped took a second look at a stop or a correction (`WaitWhy::Look`): a stop word said now goes
    /// with it («стоп… стоп!»), it does not quiet it.
    looked: bool,
    word: Option<Woken>,
    /// Its word is being checked (`Actor::proof`): a word that was none closes it.
    doubted: bool,
    texts: Vec<String>,
    /// Who hears its pieces while they are said, when «Слух» can.
    line: Option<Line>,
    pieces: mpsc::UnboundedSender<Piece>,
    heard: mpsc::UnboundedReceiver<Heard>,
    ending: Option<Ending>,
    /// The key was let go in the middle of a word: the thought ends then (KEY_TAIL_MS).
    tail: Option<Instant>,
    /// The key was pressed again before the thought went: it goes on (`goes_on_by_key`).
    again: bool,
    /// A piece was said and not recognized: what is known of the thought is not the whole of it.
    lost: bool,
    by_cloud: bool,
    ms: u64,
    /// The parked thought it goes on with.
    goes_on: Option<String>,
    /// When the microphone last gave a frame.
    sound_at: Instant,
    /// The microphone gave a frame for this thought at all.
    heard_any: bool,
    /// The question's trip in the journal: from the press, or from the first speech in a window.
    trip: Option<Arc<RequestHandle>>,
    /// The part the thought is said to: its own key was pressed (`Command::Press`), or a part's session stands.
    part: Option<&'static str>,
    /// Opened by a part's session: it waits as long as the session's quiet, its trip begins with the speech, and a
    /// notice or a ring takes its place while nobody speaks.
    session: bool,
    /// The language «Слух» detected, of the longest piece that told one: (its characters, the code).
    language: Option<(usize, String)>,
    /// The language of the recognition model, when it knows one only.
    model: Option<String>,
    /// Smart Turn's reading of its pauses, when the channel has the model.
    shadow: Option<shadow::Shadow>,
    /// Its speech so far, for the model that tells voices apart; None — the channel does not.
    saying: Option<voices::Saying>,
    /// The voice of its speech up to the last piece heard.
    print: Option<Print>,
    /// Whose voice that is, once the thought is over (`Actor::voice_of`).
    voice: Option<door::Voice>,
}

impl Ear {
    /// A piece cut: to its recognizer, with what the models read of its sound beside it.
    fn send_piece(&mut self, n: u32, pcm: Vec<i16>) {
        let chance = self.shadow.as_mut().map(|shadow| shadow.cut(n));
        let voice = self.saying.as_mut().and_then(|saying| {
            saying.add(&pcm);
            saying.read()
        });
        let coming = self.line.as_mut().and_then(|line| line.ends(&pcm));
        let _ = self.pieces.send(Piece { n, pcm, coming, chance, voice, scrap: false });
    }

    /// The piece not cut yet goes to who hears it while it is said.
    fn send_open(&mut self) {
        if let (Some(line), Some(open)) = (self.line.as_mut(), self.endpoint.open_piece()) {
            line.grows(open);
        }
    }

    /// The next piece recognized; None: more words of one that is not.
    async fn next(&mut self) -> Option<Heard> {
        tokio::select! {
            Some(heard) = self.heard.recv() => Some(heard),
            _ = line::changed(&mut self.line) => None,
        }
    }

    /// The thought as it is known now: the hanging one it goes on with, the pieces recognized, the words of the rest.
    fn so_far(&self) -> Option<String> {
        let words = self.line.as_ref().map(Line::words).unwrap_or_default();
        let known = self.goes_on.as_deref().into_iter().chain(self.texts.iter().map(String::as_str));
        let all: Vec<&str> = known.chain([words.as_str()]).filter(|text| !text.trim().is_empty()).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// The language «Слух» detected for the thought, if it told one.
    fn language(&self) -> Option<String> {
        self.language.as_ref().map(|(_, code)| code.clone())
    }

    /// The language of a text the thought holds, decided once (`locale::phrase::decide`): the one «Слух» detected,
    /// the model's, then the text's and the household's.
    fn language_of(&self, text: &str) -> locale::phrase::Language {
        locale::phrase::decide(None, self.language().as_deref(), self.model.as_deref(), text)
    }
}

/// A phrase on its way to Thinking: its words, and what the ear that heard them knows of them.
struct Thought {
    text: String,
    /// The same as a live model understood it.
    reading: Option<String>,
    /// What of it a phone's screen has not got as a line of the person's yet: a live model answers their words by itself
    /// too. None: all of it.
    line: Option<String>,
    opened: Opened,
    word: Option<Woken>,
    part: Option<&'static str>,
    answer_to: Option<String>,
    after: Option<After>,
    over: Option<String>,
    language: locale::phrase::Language,
    voice: Option<door::Voice>,
    by_cloud: bool,
    /// The live model that gave it. A model stands between the person and these words, so they are nobody's «да» to
    /// anything dangerous (docs/plans/dangerous-yes.md).
    by_live: Option<String>,
    ms: u64,
    trip: Option<Arc<RequestHandle>>,
}

/// A piece recognized.
struct Heard {
    text: String,
    /// «Слух» did not answer: something was said, nobody knows what.
    failed: bool,
    thought: Option<sense::Thought>,
    cloud: bool,
    ms: u64,
    /// The language «Слух» detected in it.
    language: Option<String>,
    /// The language of the recognition model, when it knows one only.
    model: Option<String>,
    /// Smart Turn's chance at the piece's pause that the person's turn is whole, when the ear has the model.
    turn: Option<f32>,
    /// The voice of the thought up to this piece, when the ear tells voices apart and there was speech enough.
    print: Option<Print>,
    /// Heard over the answer after the app's own echo canceller, with no voice in it (`Voiced`): a scrap of ours.
    scrap: bool,
}

/// A piece to recognize.
struct Piece {
    /// Its number in the thought, from 1.
    n: u32,
    pcm: Vec<i16>,
    /// Its words, when it was heard while it was said.
    coming: Option<Coming>,
    /// Smart Turn's chance at its pause, when the ear has the model.
    chance: Option<shadow::Chance>,
    /// The voice of the thought up to its end, when the ear tells voices apart.
    voice: Option<voices::Reading>,
    /// As `Heard::scrap`.
    scrap: bool,
}

/// How long a recognized piece waits for what the models read of its sound, at most: Smart Turn reads a pause in some
/// 40 ms, the voices' model a phrase in some 100.
const TURN_WAIT_MS: u64 = 300;

/// A turn going on behind the door.
struct Turn {
    id: String,
    /// The phrase that began it.
    text: String,
    events: Events,
    ended: Option<Outcome>,
    asked: Option<String>,
    work: bool,
    /// The work it touched last (`work`): a question of it waiting as a notice is the turn's own once it asks.
    work_id: Option<String>,
    request: Option<String>,
    /// The phrases sent to the mouth and how much of each was heard.
    said: Vec<(u64, String, Option<bool>)>,
    last_event: Instant,
    /// The question's trip, the ear's: it ends once the answer is said.
    trip: Option<Arc<RequestHandle>>,
    /// It takes a second look at a stop or a correction now (`WaitWhy::Look`).
    looks: bool,
    /// The talk it was said in ended before its answer did: that answer begins no talk anew («Разговор после ответа»).
    talk_over: bool,
    /// The part its phrase was said to.
    part: Option<&'static str>,
    /// Its words from here on are only said (`What::Private`): what is shown and written of them instead, and the
    /// voice that says them. `said` keeps the words, in memory: the echo of its own voice is told by them.
    private: Option<(Private, Arc<dyn Speak>)>,
    /// A live model gave this request, says its answer and waits for the end of it (`live`).
    ask: Option<String>,
}

impl Turn {
    /// A line of it as it may be shown and written down.
    fn noted(&self, text: &str) -> String {
        self.private.as_ref().map_or(text, |(private, _)| private.instead.as_str()).to_string()
    }
}

/// A thought left hanging.
struct Parked {
    text: String,
    until: Instant,
}

/// The answer listened to while it plays (К7).
struct Barge {
    endpoint: Endpoint,
    heard_from: Option<Instant>,
    /// When the speech over the answer was cut off to be heard.
    cut: Option<Instant>,
    /// The answer was paused for it: on the Mac at once; on a phone never, as the echo of its loudspeaker passes
    /// for speech (the phone session's note of 18.12) — there only the words heard stop the answer. Nor where the app
    /// cancels the echo itself and has no model to tell a voice by (`voiced`).
    paused: bool,
    /// The sound since the cut: the rest of the phrase, if it is the person's.
    kept: Vec<i16>,
    pieces: mpsc::UnboundedSender<Piece>,
    heard: mpsc::UnboundedReceiver<Heard>,
    /// The sound of its pieces so far: the first words of the phrase, if it is the person's (`voices`).
    begun: Vec<i16>,
    /// Words heard over the answer that wait for their voice; the answer is paused meanwhile.
    held: Option<Held>,
    /// Another's voice was heard over this answer: nothing pauses it now, and only the voice the talk is with, or a
    /// stop in any voice, cuts it.
    aside: bool,
    /// Listening while the turn thinks, before anything is said (docs/plans/continuous-talk-b.md, Б1): nothing is
    /// paused for it, and a sound or fillers only let the turn go on.
    thinking: bool,
    /// Where the app cancels the echo itself: a voice is asked for before the answer is paused.
    voiced: Option<Voiced>,
}

/// Whether a voice sounds now, by the model that tells one from any other sound. What the software canceller leaves of
/// our own speech is loud enough to pause the answer, and is no voice: by loudness alone the computer paused itself in 3
/// answers of 4, with this in none (docs/plans/echo-canceller.md, «The numbers»).
struct Voiced {
    stream: Box<dyn VadStream>,
    window: usize,
    rest: Vec<f32>,
    /// The windows of the last half a second.
    last: VecDeque<bool>,
    /// A voice sounded since the last piece was cut.
    spoke: bool,
}

impl Voiced {
    fn new(model: &dyn VadEngine) -> Voiced {
        Voiced {
            stream: model.create_stream(),
            window: model.window_samples().max(1),
            rest: Vec::new(),
            last: VecDeque::new(),
            spoke: false,
        }
    }

    fn hear(&mut self, frame: &[i16]) {
        self.rest.extend(frame.iter().map(|&sample| f32::from(sample) / 32768.0));
        let half = (RATE as usize / 2).div_ceil(self.window);
        let whole = self.rest.len() / self.window * self.window;
        for window in self.rest[..whole].chunks_exact(self.window) {
            // A model that failed does not keep the person from cutting in.
            self.last.push_back(self.stream.probability(window).map_or(true, |chance| chance > 0.5));
            if self.last.len() > half {
                self.last.pop_front();
            }
            self.spoke |= self.now();
        }
        self.rest.drain(..whole);
    }

    /// A voice in at least half of the last half a second.
    fn now(&self) -> bool {
        let voice = self.last.iter().filter(|&&voice| voice).count();
        voice * self.window * 4 >= RATE as usize
    }
}

impl Barge {
    /// True: it was a scrap, a sound with no voice in it where the app cancels the echo.
    fn send_piece(&mut self, n: u32, pcm: Vec<i16>) -> bool {
        let scrap = self.voiced.as_mut().is_some_and(|voiced| !std::mem::take(&mut voiced.spoke));
        if !scrap {
            self.begun.extend_from_slice(&pcm);
        }
        let _ = self.pieces.send(Piece { n, pcm, coming: None, chance: None, voice: None, scrap });
        scrap
    }

    /// A scrap is no beginning of a phrase: the next sound is listened to anew, in the room's noise as it was measured,
    /// while the scrap is still looked at for a stop.
    fn after_scrap(&mut self) {
        let rest = self.endpoint.since_cut();
        self.endpoint = self.endpoint.afresh();
        self.heard_from = self.endpoint.push(&rest).contains(&Step::Speech).then(Instant::now);
    }

    /// Listening beside another's voice: each piece is a phrase of its own, read with its voice, and the next is
    /// listened to afresh.
    fn beside(&mut self, frame: &[i16], model: Option<VoiceModel>) {
        let mut piece = None;
        for step in self.endpoint.push(frame) {
            match step {
                Step::Speech => self.heard_from = Some(Instant::now()),
                Step::Piece { pcm, .. } => piece = Some(pcm),
                Step::Level(_) | Step::Over(_) => {}
            }
        }
        if piece.is_none() && self.heard_from.is_some_and(|from| from.elapsed() >= ASIDE_PIECE) {
            if let Some(Step::Piece { pcm, .. }) = self.endpoint.take_rest() {
                piece = Some(pcm);
            }
        }
        let Some(pcm) = piece else { return };
        self.endpoint = self.endpoint.afresh();
        self.heard_from = None;
        let voice = model.and_then(|model| voices::Saying::of(model, &pcm).read());
        self.begun.clone_from(&pcm);
        let _ = self.pieces.send(Piece { n: 1, pcm, coming: None, chance: None, voice, scrap: false });
    }
}

/// Words heard over the answer, not a stop, whose voice is not known yet (docs/plans/voices-apart.md, «Over the
/// answer»).
struct Held {
    heard: Heard,
    since: Instant,
    /// How much of the sound was looked at, the speech in it in seconds, and when that last grew.
    looked: usize,
    secs: f32,
    grew: Instant,
    /// The voice being read, and the speech it is read from.
    reading: Option<voices::Reading>,
    read: f32,
    /// The last verdict.
    weighed: Option<voices::Weighed>,
}

impl Held {
    fn new(heard: Heard) -> Held {
        let now = Instant::now();
        Held { heard, since: now, looked: 0, secs: 0.0, grew: now, reading: None, read: 0.0, weighed: None }
    }
}

/// The echo check going on.
struct Check {
    id: u64,
    sound: Vec<i16>,
    phrase: String,
    said_at: Option<Instant>,
    reply: oneshot::Sender<Result<Checked, String>>,
}

struct Actor {
    deps: Deps,
    /// The part the press being taken is for (`Command::Press`): the thought it opens takes it.
    part: Option<&'static str>,
    /// A part's own key is down and holds the thought it opened: its release tells a tap from a hold
    /// (docs/plans/screenwave-look.md, decision 7).
    key_part: Option<&'static str>,
    /// The key «Сказать» is down in «Держать или нажать»: whether a talk stood when it went down. Its release tells a
    /// tap, which begins the talk or ends the one that stood, from a hold, which is one phrase (finding 54 of
    /// docs/plans/continuous-talk-b9-fixes.md).
    key_talk: Option<bool>,
    mouth: Mouth,
    told: mpsc::UnboundedReceiver<Spoken>,
    notices: Notices,
    view: Views,
    person: Arc<Mutex<Option<(String, String)>>>,
    sound: broadcast::Sender<Arc<Vec<i16>>>,
    state: State,
    capture: Capture,
    frames: Option<Frames>,
    ear: Option<Ear>,
    turn: Option<Turn>,
    parked: Option<Parked>,
    /// The one queue of what the device says unasked (М5 of docs/plans/continuous-talk-b9-fixes.md): a work's
    /// «Готово» and question, its news and receipts, the outbox's lines — in their class, said one at a time when the
    /// device is free. A line never cuts another; a work's news not begun when it asks or ends is taken back.
    waiting: VecDeque<(Notice, Instant)>,
    telling: Option<(Notice, u64)>,
    barge: Option<Barge>,
    check: Option<Check>,
    /// The word that opened the ear (`Ear::doubted`) or waits over an answer (`overheard`), being checked.
    proof: Option<word::Check>,
    overheard: Option<Overheard>,
    next: u64,
    level_at: Instant,
    /// The loudest since the level was shown last: a window of 20 ms picked out of 125 may be a pause between sounds.
    loudest: f32,
    window_until: Option<Instant>,
    /// «Слушать слово» as the capture last followed it: the frames go to the word's program then.
    word_on: bool,
    /// The last HEARD_KEEP_MS of that sound, with when each frame came (unix ms).
    heard: VecDeque<(i64, Vec<i16>)>,
    /// The channel's claim on its trips: Thinking going on in one does not end it, the channel does once it is said.
    owner: Owner,
    /// The answer's phrase that sounds now (`View::saying`).
    saying: Option<String>,
    /// Why the ear could not do its part last (`View::problem`); the next try clears it.
    problem: Option<Problem>,
    /// The same in a person's words (`View::problem_why`).
    problem_why: Option<String>,
    /// Told already that the voice was too late for this answer (`unsaid`).
    unsaid: bool,
    /// The timers the gateway keeps here (`View::timers`).
    timers: Vec<TimerView>,
    /// When a ringing timer's next step is due: a ring, or the line of one that came due.
    ring_at: Option<Instant>,
    /// The lines of the timers that came due, said after a ring.
    ring_lines: VecDeque<String>,
    /// A ring sounded last: the line waiting comes next.
    struck: bool,
    /// The line of a timer the mouth says now, by its id.
    ring_saying: Option<(u64, String)>,
    /// The channel's own line the mouth says now («Жду.», a refusal), by its id: heard over as an answer is.
    own_saying: Option<(u64, String)>,
    /// The line that sounds now, for the event log at its end (`talk.line`).
    sounding: Option<Sounding>,
    /// Why the channel stopped the mouth last: what cut the line that sounded (`hush`).
    cut_by: Option<&'static str>,
    /// A part's session that stands (`Command::Session`).
    session: Option<Session>,
    /// The next listening makes no sound: the session listens on after a silence.
    quiet_next: bool,
    /// The key is down and may yet be a tap, which begins or ends a call: «слушаю» sounds then, once it is a hold
    /// (docs/plans/call-sounds.md).
    tone_at: Option<Instant>,
    /// The call's end sounds until then: the plain capture waits for it (`follow_capture`).
    ending_until: Option<Instant>,
    /// Where the last phrase went while a work acted (`What::Went`), until the next phrase.
    went: Option<String>,
    /// The last answer's lines shown and not said, until the next phrase.
    shown: Option<String>,
    /// The voice it talks with (`voices`).
    voices: voices::Voices,
    /// How many times it heard its own words over its speech, with no echo check made.
    own_words: u8,
    /// The line to the live model of the call (`live`).
    live: Option<live::LiveLine>,
    /// What was said here last, for a live model that joins the talk later.
    exchanges: VecDeque<live::Kept>,
}

/// A line the mouth says now (fix 19 of docs/plans/continuous-talk-b9-fixes.md): what it is, its work, its words and
/// when it began; written at its end with how it ended (`talk.line`).
struct Sounding {
    id: u64,
    what: String,
    work: Option<String>,
    request: Option<String>,
    text: String,
    began: u64,
    since: Instant,
}

/// A part's session (docs/plans/touch-voice.md): each thought heard in it goes to the part, and after each answer, the
/// work's «готово» or a silence the channel listens again — until the quiet, a closing word, another key or a call.
struct Session {
    part: &'static str,
    /// When it began: its length goes to the event log at its end.
    began: Instant,
    /// Since when nothing was said or told in it.
    quiet_from: Instant,
    /// A turn of it began a work: the quiet waits for the work's «готово», up to `SESSION_WORK`.
    work_from: Option<Instant>,
    /// The question of a work told in it that waits for its answer (`ask:<work>`): «спасибо» heard over it does not
    /// close the session (finding 42 of docs/plans/continuous-talk-b9-fixes.md).
    asks: Option<String>,
    /// «Хватит», «стоп» said in it: the part stops what it does, and then the session ends.
    closing: bool,
    /// Since when its microphone is off (`Command::SessionMute`): it does not listen, and its quiet does not count.
    muted_from: Option<Instant>,
    /// With its microphone off the person pressed to speak: that one thought is heard.
    pressed: bool,
    /// A part's session begun by a command said in a talk runs inside the talk (layer 5 of
    /// docs/plans/continuous-talk-b9-fixes.md): the talk stands while it does, and ends with it. When the talk began.
    talk: Option<Instant>,
    /// The call's start has sounded (docs/plans/call-sounds.md): from now on its listening begins with a mark, and its
    /// end sounds.
    rang: bool,
    /// A live model hears and speaks in it (`live`).
    live: bool,
}

impl Session {
    fn new(part: &'static str) -> Session {
        Session {
            part,
            began: Instant::now(),
            quiet_from: Instant::now(),
            work_from: None,
            asks: None,
            closing: false,
            muted_from: None,
            pressed: false,
            talk: None,
            rang: false,
            live: false,
        }
    }

    /// The talk stands while it does: it is the talk's, or a part's begun in a talk.
    fn talks(&self) -> bool {
        self.part == TALK || self.talk.is_some()
    }

    /// How long it listens now; None — its quiet is over. With the microphone off the quiet does not count.
    fn left(&self) -> Option<Duration> {
        if self.muted_from.is_some() {
            return Some(SESSION_QUIET);
        }
        if self.work_from.is_some_and(|from| from.elapsed() < SESSION_WORK) {
            return Some(SESSION_QUIET);
        }
        SESSION_QUIET.checked_sub(self.quiet_from.elapsed()).filter(|left| *left >= SESSION_LEAST)
    }

    fn heard(&mut self) {
        self.quiet_from = Instant::now();
    }

    /// A work's notice was told in it: its question waits from now, any other word of a work ends the waiting.
    fn asks_now(&mut self, notice: &Notice) {
        self.asks = Some(notice.notice.clone()).filter(|id| id.starts_with("ask:"));
    }

    /// The part its phrases go to; None — the talk's own session (`TALK`): they go as any phrase does.
    fn part(&self) -> Option<&'static str> {
        Some(self.part).filter(|part| *part != TALK)
    }

    /// Whether a phrase said in it ends it, once it is answered. While a work of the session acts
    /// (docs/plans/continuous-talk.md, А3), «спасибо», «нет» go into the work, and a stop holds it where it can
    /// (docs/plans/continuous-talk-b9.md, rule 2): the session listens on for «продолжай» or «отмени», its quiet counted
    /// from now; only a cancel ends it. With none acting, the window's closing words end it.
    fn ended_by(&mut self, text: &str, lang: &str) -> bool {
        if self.work_from.is_none() && self.asks.is_none() {
            return sense::home().window(text, Some(lang)) == Window::Close;
        }
        let intent = sense::home().intent(text, Some(lang));
        if matches!(intent, Some(sense::Intent::Stop | sense::Intent::Cancel)) {
            self.work_from = None;
            self.asks = None;
        }
        intent == Some(sense::Intent::Cancel)
    }

    /// Whether a phrase ends the call whatever work goes on in it: it asks to («сбрось звонок»), or it is a goodbye to
    /// the talk itself, with no question of a work open, which it might answer («что написать?» — «до связи»).
    fn hangs_up(&self, text: &str, lang: &str, names: &[String]) -> bool {
        match sense::home().ends_call(text, Some(lang), names) {
            Some(EndsCall::Asked) => true,
            Some(EndsCall::Bye) => self.part == TALK && self.asks.is_none(),
            None => false,
        }
    }
}

/// The next of an optional receiver, or never.
async fn next_of<T>(receiver: &mut Option<mpsc::UnboundedReceiver<T>>) -> Option<T> {
    match receiver.as_mut() {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

impl Actor {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        self.follow_capture();
        loop {
            let tail = self.ear.as_ref().and_then(|ear| ear.tail);
            tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Shutdown) | None => {
                        self.hush("gone");
                        // A phone that hung up ends the talk with nobody told: Thinking hears that it stands no more,
                        // and what was not said yet is told as not said.
                        self.session_over("gone");
                        let telling = self.telling.take().map(|(notice, _)| notice);
                        let waiting = std::mem::take(&mut self.waiting).into_iter().map(|(notice, _)| notice);
                        for notice in telling.into_iter().chain(waiting) {
                            self.delivered(&notice, Delivery::Later);
                        }
                        self.stop_turn(StopWhy::Gone);
                        self.live_follows();
                        if self.capture != Capture::Off {
                            self.deps.port.stop_capture();
                        }
                        return;
                    }
                    Some(command) => self.command(command),
                },
                frame = next_of(&mut self.frames) => match frame {
                    Some(frame) => self.frame(frame),
                    None => {
                        // The port stopped the capture by itself (a device changed): heard so far is the thought.
                        self.frames = None;
                        self.capture = Capture::Off;
                        if self.ear.is_some() {
                            self.end_thought(Ending::Silence);
                        }
                    }
                },
                heard = async {
                    match self.ear.as_mut() {
                        Some(ear) => ear.next().await,
                        None => std::future::pending().await,
                    }
                } => match heard {
                    Some(heard) => self.piece_heard(heard),
                    None => self.show(None),
                },
                heard = async {
                    match self.barge.as_mut() {
                        Some(barge) => barge.heard.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(heard) = heard {
                        self.barge_heard(heard);
                    }
                },
                event = async {
                    match self.turn.as_mut() {
                        Some(turn) if turn.ended.is_none() => turn.events.next().await,
                        _ => std::future::pending().await,
                    }
                } => self.event(event),
                spoken = self.told.recv() => {
                    if let Some(spoken) = spoken {
                        self.spoken(spoken);
                    }
                },
                outside = self.notices.next() => {
                    if let Some(outside) = outside {
                        self.outside(outside.what);
                    }
                },
                _ = async {
                    match self.ring_at {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => self.ring(),
                _ = async {
                    match self.tone_at {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => self.key_holds(),
                _ = async {
                    match tail {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => self.end_by_key(),
                verdict = word::Check::verdict(&mut self.proof) => self.word_judged(verdict),
                told = live::next(&mut self.live) => self.live_told(told),
                _ = async {
                    match self.overheard.as_ref() {
                        Some(word) => tokio::time::sleep_until(word.until).await,
                        None => std::future::pending().await,
                    }
                } => self.word_judged(word::Verdict {
                    said: None,
                    like: 0.0,
                    ms: OVERHEARD_MOST.as_millis() as u64,
                }),
                _ = tick.tick() => self.tick(),
            }
        }
    }

    fn voice_settings(&self) -> TalkVoice {
        let mut voice: TalkVoice = self.deps.settings.get(&TALK_VOICE, None).unwrap_or_default();
        // A device's ear of its own (a phone's): its «Читать ответы вслух», its echo cancelling, no word and no
        // microphone of the computer's.
        if let Some(own) = self.deps.own {
            voice.aloud = own.aloud;
            voice.echo = Some(EchoCheck { ok: own.echo, at: 0 });
            voice.word = false;
            voice.input = None;
            voice.output = None;
        }
        voice
    }

    /// The person begins to talk here: their talk on another device ends (`Deps::took`).
    /// How long a window listens on this channel's device.
    fn window_ms(&self) -> u64 {
        if self.deps.place.kind == Kind::Phone {
            PHONE_WINDOW_MS
        } else {
            WINDOW_MS
        }
    }

    fn took(&self) {
        let person =
            self.person.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().map(|(id, _)| id.clone());
        (self.deps.took)(person);
    }

    /// The channel is the computer's own, not a phone's ear.
    fn on_computer(&self) -> bool {
        self.deps.place.kind == Kind::Computer
    }

    /// A talk sound at the chosen volume; none with the sounds off or silent.
    fn talk_sound(&self, sound: fn(u8) -> tones::Sound) -> Option<tones::Sound> {
        let voice = self.voice_settings();
        (voice.sounds && voice.sound_volume > 0).then(|| sound(voice.sound_volume))
    }

    /// A call's mark at the marks' own volume; none with «Метки в звонке» off or silent.
    fn mark(&self, sound: fn(u8) -> tones::Sound) -> Option<tones::Sound> {
        let voice = self.voice_settings();
        (voice.marks && voice.marks_volume > 0).then(|| sound(voice.marks_volume))
    }

    /// A call stands: the talk's own session, or a part's begun in it. It has sounds of its own
    /// (docs/plans/call-sounds.md); a phrase by itself and a part's own session keep the marimba.
    fn in_call(&self) -> bool {
        self.session.as_ref().is_some_and(Session::talks)
    }

    /// What says «слушаю» now: a call's mark, or the marimba.
    fn listen_sound(&self) -> Option<tones::Sound> {
        if self.in_call() {
            self.mark(tones::mark_yours)
        } else {
            self.talk_sound(tones::listen)
        }
    }

    /// The call's start sounds, once in a call. How long the ear takes it for no speech, in ms; None — it is no call,
    /// or its start has sounded.
    fn call_begins(&mut self) -> Option<u64> {
        let session = self.session.as_mut().filter(|session| session.talks() && !session.rang)?;
        session.rang = true;
        let tone = self.talk_sound(tones::call_start).unwrap_or_default();
        // Its last drop is over by then, as the marimba's loud part is. No longer: the room's noise is measured right
        // after, and the voice of a person who speaks at once would be taken for it.
        let ms = tone.ms().min(tones::QUIET_MS);
        if ms > 0 {
            self.mouth.ask(Say::Sound(tone));
        }
        Some(ms)
    }

    /// The key is held past a tap: «слушаю» — unless the person speaks already, who needs no sign and would be
    /// spoken over by it.
    fn key_holds(&mut self) {
        self.tone_at = None;
        let waits = self
            .ear
            .as_ref()
            .is_some_and(|ear| ear.endpoint.keyed_by() == Keyed::Held && !ear.endpoint.spoke() && ear.ending.is_none());
        if !waits {
            return;
        }
        let Some(tone) = self.listen_sound() else { return };
        if let Some(ear) = self.ear.as_mut() {
            ear.endpoint.deafen(tone.ms().min(tones::QUIET_MS) + TONE_LAG_MS);
        }
        mouth::sound(&self.deps.port, tone);
    }

    fn quiet_hours(&self) -> QuietHours {
        self.deps.settings.get(&QUIET_HOURS, None).unwrap_or_default()
    }

    /// It hears its own words over its speech, and no echo check said otherwise.
    fn hears_itself(&self) -> bool {
        self.own_words >= OWN_WORDS_TIMES && self.voice_settings().echo.is_none()
    }

    /// Why the computer does not listen over its own speech, for the log; None — it does: somebody recognizes here, and
    /// nothing keeps its own sound in the microphone.
    fn no_barge(&self) -> Option<&'static str> {
        // A call of a live model stands without «Слух».
        self.hears_echo().or_else(|| (!self.deps.hear.ready()).then_some("nobody recognizes here"))
    }

    /// Why what the microphone hears over our speech is not listened to; None — it is: speaking over is on, the system
    /// or the app cancels the echo, and neither the echo check nor its own answers showed that it hears itself.
    fn hears_echo(&self) -> Option<&'static str> {
        let settings = self.voice_settings();
        if !settings.barge_in {
            Some("speaking over it is off")
        } else if settings.echo.is_some_and(|echo| !echo.ok) {
            Some("the echo check has not passed")
        } else if self.hears_itself() {
            Some("it heard its own words over its speech")
        } else if self.deps.port.echo() == Echo::Nobody {
            Some("the microphone has no echo cancelling")
        } else {
            None
        }
    }

    /// The line asked for, or the turn's next one, will be listened over: a notice, the channel's own line, an answer.
    /// A timer's line never.
    fn hears_over_next(&self) -> bool {
        (self.telling.is_some() || self.own_saying.is_some() || self.turn.is_some())
            && self.ring_saying.is_none()
            && !self.muted()
            && self.no_barge().is_none()
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    // ── what is seen ──────────────────────────────────────────────────────────────────────────────────────────────

    fn set(&mut self, state: State) {
        // The computer's own music goes quieter while it listens, thinks and speaks, back once the talk is quiet.
        if self.on_computer() {
            self.deps.player.duck(state != State::Quiet);
        }
        self.state = state;
        self.follow_capture();
        self.show(None);
    }

    fn note(&mut self, note: String) {
        self.view.send_modify(|view| view.note = Some(note));
    }

    /// The view and the live channel's `voice` (the level only while listening).
    fn show(&mut self, level: Option<f32>) {
        let why = self.ear.as_ref().and_then(|ear| match ear.opened {
            Opened::Window if ear.session => Some("session"),
            Opened::Window => Some(match (ear.over.is_some(), ear.after) {
                (true, _) => "barge",
                (_, Some(After::Work)) => "work",
                (_, Some(After::Notice)) => "ready",
                _ => "question",
            }),
            _ => None,
        });
        let wait = self.window_until.map(|until| until.saturating_duration_since(Instant::now()).as_secs());
        let request = self.turn.as_ref().and_then(|turn| turn.request.clone());
        let parked = self.parked.as_ref().map(|parked| parked.text.clone());
        let state = self.state;
        let heard =
            self.ear.as_ref().and_then(Ear::so_far).or_else(|| self.live.as_ref().and_then(|line| line.heard()));
        let live = self.live.as_ref().and_then(|line| line.serves());
        let (live_by, live) = (live.map(|(id, _)| id), live.map(|(_, title)| title.to_string()));
        let saying = if state == State::Speaking { self.saying.clone() } else { None };
        // A problem is told once, when it happens: the pill keeps it as long as it needs, and the same problem again
        // (a second press without the microphone) is a new one.
        let problem = self.problem.take().map(|problem| problem.as_str().to_string());
        let problem_why = self.problem_why.take().filter(|_| problem.is_some());
        let language = self.deps.hear.language();
        let timers = self.timers.clone();
        let session = self.session.as_ref().map(|session| session.part.to_string());
        let part = match (self.ear.as_ref(), self.turn.as_ref()) {
            (Some(ear), _) => ear.part,
            (None, Some(turn)) => turn.part,
            (None, None) => None,
        }
        .map(str::to_string);
        let muted = self.muted();
        let went = self.went.clone();
        let shown = self.shown.clone();
        let hears_itself = self.hears_itself();
        self.view.send_modify(|view| {
            view.hears_itself = hears_itself;
            view.state = state;
            view.why = why.map(str::to_string);
            view.wait = wait;
            view.request = request.clone();
            view.parked = parked.clone();
            view.heard = heard.clone();
            view.saying = saying.clone();
            view.problem = problem.clone();
            view.problem_why = problem_why.clone();
            view.language = language.clone();
            view.timers = timers.clone();
            view.session = session.clone();
            view.part = part.clone();
            view.muted = muted;
            view.live = live.clone();
            view.live_by = live_by;
            view.said = None;
            view.went = went.clone();
            view.shown = shown.clone();
            if state != State::Quiet && state != State::Speaking {
                view.note = None;
            }
        });
        // The live channel's `voice` is the computer's ear, the island's: a phone's ear tells its own phone only.
        if !self.on_computer() {
            return;
        }
        self.deps.events.emit(GatewayEvent::VoiceChannel {
            device: DEVICE.to_string(),
            state: state.as_str().to_string(),
            level,
            why: why.map(str::to_string),
            wait,
            request,
            parked,
            heard,
            saying,
            problem,
            problem_why: problem_why.map(Into::into),
            language,
            timers: timers.iter().filter_map(|timer| serde_json::to_value(timer).ok()).collect(),
            session,
            part,
            went,
            shown,
            muted,
            live: live.map(Into::into),
        });
    }

    // ── the capture ───────────────────────────────────────────────────────────────────────────────────────────────

    /// The capture as the state wants it: with voice processing while we listen, speak (to be cut) or check; plain
    /// all the time while «Слушать слово» is on; off otherwise.
    fn follow_capture(&mut self) {
        let word = self.voice_settings().word && !self.deps.port.mic_busy();
        self.word_on = word;
        // A thought the word opened keeps the plain capture: switching to voice processing restarts the engine, and the
        // command said right after the word would fall into that gap.
        let by_word = self.ear.as_ref().is_some_and(|ear| ear.opened == Opened::Word);
        let wanted = match self.state {
            // Off by the person's hand: off for everything, «Слушать слово» too, whatever state comes next.
            _ if self.kept_off() => Capture::Off,
            // A live model hears all the while its call stands.
            _ if self.live.as_ref().is_some_and(|line| line.serves().is_some()) => Capture::Voice,
            State::Listening | State::Recognizing if by_word && word && self.capture == Capture::Plain => {
                Capture::Plain
            }
            State::Listening | State::Window | State::Recognizing if self.ear.is_some() => Capture::Voice,
            State::Speaking if self.barge.is_some() || self.check.is_some() => Capture::Voice,
            State::Thinking if self.barge.is_some() => Capture::Voice,
            // Before the line sounds, not at its first syllable: from the plain capture to voice processing the Mac's
            // engine stops for a moment, and what plays is gone with it (finding 23 of the hand checks of 26.12: the
            // work's question and its «Готово» were cut at 254 ms, «Слушать слово» on).
            State::Speaking if self.hears_over_next() => Capture::Voice,
            State::Thinking if word && self.hears_over_next() => Capture::Voice,
            _ if word => Capture::Plain,
            _ => Capture::Off,
        };
        if wanted == self.capture {
            return;
        }
        // From voice processing to the plain capture the Mac's port wants a fresh engine, which it cannot take while
        // something plays: the call's end sounds first, and the clock comes back here.
        if wanted == Capture::Plain && self.ending_until.is_some_and(|until| until > Instant::now()) {
            return;
        }
        if self.capture != Capture::Off {
            self.deps.port.stop_capture();
            self.frames = None;
        }
        self.capture = Capture::Off;
        if wanted == Capture::Off {
            return;
        }
        match self.deps.port.start_capture(wanted == Capture::Voice) {
            Ok(frames) => {
                self.frames = Some(frames);
                self.capture = wanted;
            }
            Err(error) => tracing::warn!(target: "talk", "the computer's microphone did not open: {error}"),
        }
    }

    fn frame(&mut self, frame: Vec<i16>) {
        if self.word_on {
            let _ = self.sound.send(Arc::new(frame.clone()));
            let now = now_ms() as i64;
            // A word that waits over an answer needs all since it: its command may be said already.
            while self.overheard.is_none() && self.heard.front().is_some_and(|(at, _)| now - at > HEARD_KEEP_MS) {
                self.heard.pop_front();
            }
            self.heard.push_back((now, frame.clone()));
        } else {
            self.heard.clear();
            if let Some(word) = self.overheard.as_mut() {
                word.after.extend_from_slice(&frame);
            }
        }
        if let Some(check) = self.check.as_mut() {
            check.sound.extend_from_slice(&frame);
            return;
        }
        if let Some(proof) = self.proof.as_mut() {
            proof.heard(&frame, &self.deps.hear);
        }
        if self.live.is_some() {
            self.live_frame(&frame);
        }
        if self.ear.is_some() {
            return self.ear_frame(&frame);
        }
        if self.barge.is_some() {
            self.barge_frame(&frame);
        }
    }

    // ── listening ─────────────────────────────────────────────────────────────────────────────────────────────────

    /// The microphone opens for a thought. Every way of listening comes through here: a window under an answer or a
    /// question, a session's listening on, a word, the person's press.
    fn listen(&mut self, opened: Opened, after: Option<After>, answer_to: Option<String>, over: Option<String>) {
        if self.muted() {
            if opened != Opened::Button {
                return self.listens_not(answer_to);
            }
            if let Some(session) = self.session.as_mut() {
                session.pressed = true;
            }
        }
        if self.live_listens(opened, after, answer_to.as_deref()) {
            return;
        }
        if let Some((refused, problem)) = self.cannot_listen() {
            self.problem = Some(problem);
            // Without the microphone a part's session cannot go on.
            self.session_over("microphone");
            self.say_own(refused);
            return;
        }
        // What a live model still says does not sound over our own ear.
        self.live_hush("ear");
        // A new try: what went wrong before is not shown any more, nor the phrase before.
        self.problem = None;
        if self.barge.as_ref().is_some_and(|barge| barge.thinking) {
            self.barge = None;
        }
        self.view.send_modify(|view| view.phrase = None);
        let window = opened == Opened::Window;
        // A part's session (docs/plans/touch-voice.md): what is said goes to the part — not an answer to a question,
        // which goes home, nor what an app's word opened, which goes to its own.
        let session = self.session.as_ref().filter(|_| answer_to.is_none() && opened != Opened::Word);
        let session_part = session.and_then(Session::part);
        let session_wait = session.filter(|_| over.is_none()).map(|session| session.left().unwrap_or(SESSION_LEAST));
        // After an app's word no tone: the plain capture has no echo cancelling, the tone would be heard as speech. A
        // session listening on after a silence makes none either, nor a window under an answer shown and not said: its
        // soft sound has just told it (17.12, the owner's check 51: two sounds in a row).
        let quiet = std::mem::take(&mut self.quiet_next) || (window && self.shown.is_some());
        // The key went down: a tap begins a call or ends it, with sounds of their own, so «слушаю» waits until the key
        // is held (`key_holds`).
        let by_key = opened == Opened::Button && self.key_talk.is_some();
        self.tone_at = by_key.then(|| Instant::now() + Duration::from_millis(HOLD_MS));
        let tone_ms = if opened == Opened::Word || by_key {
            0
        } else if let Some(ms) = self.call_begins() {
            ms
        } else if quiet {
            0
        } else {
            let tone = self.listen_sound().unwrap_or_default();
            let ms = tone.ms().min(tones::QUIET_MS);
            if ms > 0 {
                // After the stop of what the press cut, not before it.
                self.mouth.ask(Say::Sound(tone));
            }
            ms
        };
        // A thought left hanging goes on with the next press, or with the session's next listening.
        let goes_on =
            if window && session_wait.is_none() { None } else { self.parked.take().map(|parked| parked.text) };
        let (pieces, heard) = recognizer(self.deps.hear.clone(), true);
        // A press, a word: a question begins now. A window, a session: only once someone speaks in it.
        let trip = if window || session_wait.is_some() { None } else { self.trip_begins() };
        let wait_ms = match session_wait {
            Some(wait) => wait.as_millis() as u64,
            None if window => self.window_ms(),
            None => endpoint::START_WAIT_MS,
        };
        self.ear = Some(Ear {
            endpoint: Endpoint::new(tone_ms, wait_ms),
            opened,
            after,
            answer_to,
            over,
            harked: false,
            over_voice: false,
            joins: None,
            looked: false,
            word: None,
            doubted: false,
            texts: Vec::new(),
            line: self.deps.hear.line(),
            pieces,
            heard,
            ending: None,
            tail: None,
            again: false,
            lost: false,
            by_cloud: false,
            ms: 0,
            goes_on,
            sound_at: Instant::now(),
            heard_any: false,
            trip,
            part: match opened {
                Opened::Button => self.part.take().or(session_part),
                Opened::Window => session_part,
                _ => None,
            },
            session: session_wait.is_some(),
            language: None,
            model: None,
            shadow: self.deps.turn_model.clone().map(shadow::Shadow::new),
            saying: self.voice_model().map(voices::Saying::new),
            print: None,
            voice: None,
        });
        self.window_until = window.then(|| Instant::now() + Duration::from_millis(wait_ms));
        self.set(if window { State::Window } else { State::Listening });
    }

    /// The person turned the microphone off, so nothing opens it by itself. A question waits on the screen; once the
    /// microphone is on again the session listens, and what is said answers the question that still stands.
    fn listens_not(&mut self, answer_to: Option<String>) {
        if let Some(question) = answer_to {
            self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
        }
        if self.state != State::Quiet && self.turn.is_none() {
            self.set(State::Quiet);
        }
        self.tell_next();
    }

    /// Why the microphone cannot open now, in words and as the pill's code; None — it can.
    fn cannot_listen(&self) -> Option<(String, Problem)> {
        if self.deps.port.access() == Access::Denied {
            return Some((crate::tr!(devices::no_access_to), Problem::Mic));
        }
        if !self.deps.hear.ready() {
            return Some((crate::tr!(devices::there_is_nobody), Problem::Hearing));
        }
        None
    }

    fn ear_frame(&mut self, frame: &[i16]) {
        let Some(ear) = self.ear.as_mut() else { return };
        let late = !ear.heard_any && ear.sound_at.elapsed() >= LATE_SOUND;
        ear.sound_at = Instant::now();
        ear.heard_any = true;
        if late {
            // The sound came only now (macOS's question answered): as if the key were pressed now.
            tracing::info!(target: "talk", "the computer's microphone gives sound now: «слушаю» again");
            if let Some(tone) = self.listen_sound() {
                mouth::sound(&self.deps.port, tone);
            }
        }
        let Some(ear) = self.ear.as_mut() else { return };
        if let Some(shadow) = ear.shadow.as_mut() {
            shadow.heard(frame);
        }
        let steps = ear.endpoint.push(frame);
        for step in steps {
            match step {
                Step::Level(level) => {
                    self.loudest = self.loudest.max(level);
                    if self.level_at.elapsed() >= LEVEL_EVERY {
                        self.level_at = Instant::now();
                        let loudest = std::mem::take(&mut self.loudest);
                        self.show(Some(loudest));
                    }
                }
                Step::Speech => {
                    self.window_until = None;
                    if self.voice_settings().aloud {
                        self.deps.speak.soon();
                    }
                    if self.ear.as_ref().is_some_and(|ear| ear.trip.is_none()) {
                        let trip = self.trip_begins();
                        if let Some(ear) = self.ear.as_mut() {
                            ear.trip = trip;
                        }
                    }
                    if self.state == State::Window {
                        self.state = State::Listening;
                        self.show(None);
                    }
                }
                Step::Piece { n, pcm } => {
                    if let Some(ear) = self.ear.as_mut() {
                        ear.send_piece(n, pcm);
                    }
                }
                Step::Over(ending) => self.end_thought(ending),
            }
        }
        if let Some(ear) = self.ear.as_mut() {
            ear.send_open();
        }
    }

    fn piece_heard(&mut self, heard: Heard) {
        let Some(ear) = self.ear.as_mut() else { return };
        if let Some(line) = ear.line.as_mut() {
            line.known();
        }
        ear.ms += heard.ms;
        ear.by_cloud |= heard.cloud;
        if let Some(language) = heard.language.clone() {
            let length = heard.text.trim().chars().count();
            if ear.language.as_ref().is_none_or(|(longest, _)| length > *longest) {
                ear.language = Some((length, language));
            }
        }
        if heard.model.is_some() {
            ear.model = heard.model.clone();
        }
        if heard.print.is_some() {
            ear.print = heard.print.clone();
        }
        // Smart Turn where the words are unsure (layer 7 of docs/plans/continuous-talk-b9-fixes.md): a piece left
        // hanging whose sound says the turn is whole waits the plain time.
        let words = heard.thought.as_ref().map(|thought| thought.end);
        let thought = heard.thought.clone().map(|thought| thought.by_sound(heard.turn));
        let by_sound =
            words == Some(End::Hanging) && thought.as_ref().is_some_and(|thought| thought.end != End::Hanging);
        if by_sound {
            tracing::info!(target: "talk", "the words left a piece hanging, its sound says the turn is whole: it ends");
        }
        if let Some(shadow) = ear.shadow.as_mut() {
            shadow.judged(words.map(End::as_str), by_sound);
        }
        let before = ear.texts.len();
        if let Some(thought) = &heard.thought {
            if !thought.text.trim().is_empty() {
                ear.texts.push(thought.text.trim().to_string());
            }
        } else if !heard.text.trim().is_empty() {
            ear.texts.push(heard.text.trim().to_string());
        }
        if ear.texts.len() != before {
            // The pill shows the words while the person still speaks.
            self.show(None);
        }
        let Some(ear) = self.ear.as_mut() else { return };
        ear.lost |= heard.failed;
        let steps = if heard.failed { ear.endpoint.lost() } else { ear.endpoint.judged(thought.as_ref()) };
        let finishing = ear.ending;
        let settled = ear.endpoint.settled();
        for step in steps {
            if let Step::Over(ending) = step {
                self.end_thought(ending);
            }
        }
        if let (Some(ending), true) = (finishing, settled) {
            self.complete(ending);
        }
    }

    /// The ear heard the thought's end: once every piece is recognized, it goes.
    fn end_thought(&mut self, ending: Ending) {
        let Some(ear) = self.ear.as_mut() else { return };
        if ear.ending.is_some() {
            return;
        }
        if let Some(Step::Piece { n, pcm }) = ear.endpoint.take_rest() {
            ear.send_piece(n, pcm);
        }
        ear.ending = Some(ending);
        ear.tail = None;
        let settled = ear.endpoint.settled();
        if ending != Ending::Nobody {
            if let Some(trip) = ear.trip.as_ref() {
                let by = if self.deps.hear.at_home() { journal::Place::Own } else { journal::Place::Cloud };
                let model = self.deps.hear.model();
                trip.step(RequestPhase::Recognize, Some(by), model.as_deref());
            }
        }
        self.window_until = None;
        if ending != Ending::Nobody {
            self.state = State::Recognizing;
        }
        if settled {
            self.complete(ending);
        } else {
            self.set(State::Recognizing);
        }
    }

    /// The thought is heard whole: parked, dropped, or sent through the door.
    fn complete(&mut self, ending: Ending) {
        let Some(mut ear) = self.ear.take() else { return };
        self.window_until = None;
        let window = ear.opened == Opened::Window;
        let said = ear.texts.join(" ");
        let mut said = strip_word(&said, ear.word.as_ref());
        if let Some(shadow) = ear.shadow.take().filter(|_| ending != Ending::Nobody && !said.trim().is_empty()) {
            self.endpoint_event(shadow, ending, ear.trip.as_ref());
        }
        if ear.lost && !self.stops(&ear, &said) {
            return self.not_caught(ear);
        }
        if ending == Ending::Nobody || said.trim().is_empty() {
            // A session's silence: it listens on without a sound, or ends (`session_listens`).
            self.quiet_next = ear.session;
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Silent);
            if let (true, Some(question)) = (window, ear.answer_to.clone()) {
                self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
            }
            if let Some(goes_on) = ear.goes_on {
                self.parked = Some(Parked { text: goes_on, until: Instant::now() + Duration::from_millis(PARK_MS) });
            }
            self.set(State::Quiet);
            return self.tell_next();
        }
        // The phrase's language (layer 6 of docs/plans/continuous-talk-b9-fixes.md): the one «Слух» detected, the
        // model's, the text's, the household's, decided once. The channel's own questions to «Чутьё» are asked in it,
        // and the phrase carries it to Thinking.
        let (language, model) = (ear.language(), ear.model.clone());
        let lang_of = |text: &str| locale::phrase::decide(None, language.as_deref(), model.as_deref(), text).code;
        // «Стоп», «отмена» take a hanging thought away.
        if ear.goes_on.is_some() && sense::home().window(&said, Some(&lang_of(&said))) == Window::Close {
            self.trip_heard(ear.trip.as_ref(), &said);
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled);
            self.set(State::Quiet);
            return self.tell_next();
        }
        // Said over our voice: «подожди» asked for quiet alone, nothing goes; «ДиВи, хватит, спасибо» goes on as the
        // stop it is.
        if ear.over_voice {
            match self.hush_asked(&said, &lang_of(&said), true) {
                Some(Hush::Wait) => {
                    self.trip_heard(ear.trip.as_ref(), &said);
                    self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled);
                    self.set(State::Quiet);
                    return self.tell_next();
                }
                Some(Hush::Stop(stop)) if !ours_quieted(&said, &lang_of(&said), true) => said = stop,
                _ => {}
            }
        }
        // Said while a turn thought (docs/plans/continuous-talk-b.md, Б1): a stop word stopped it, and nothing goes —
        // the session closes as after «стоп» over an answer. Else the phrase goes as one with the stopped turn's.
        // «Чутьё»'s `act` against a moment where our turn thinks (Б9, step 2): a stop, a cancel, «замолчи» quiet it.
        if ear.harked && !ear.looked && matches!(self.hush_asked(&said, &lang_of(&said), false), Some(Hush::Stop(_))) {
            tracing::info!(target: "talk", "the computer heard a stop while it thought: nothing goes");
            self.joined_event(ear.over.as_deref(), None, "stopped");
            self.trip_heard(ear.trip.as_ref(), &said);
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled);
            if let Some(session) = self.session.as_mut() {
                session.closing = true;
            }
            self.set(State::Quiet);
            return self.tell_next();
        }
        // Whose voice it is (`voices`). Another's, said while it thought, is no part of the person's phrase: theirs
        // alone goes again, and with none stopped the words go as a window's, read for whether they are said to us.
        ear.voice = self.voice_of(&ear);
        let another = ear.voice == Some(door::Voice::Other);
        let joined = ear.harked.then(|| {
            let how = match &ear.joins {
                Some(_) if another => "another",
                Some(_) => "joined",
                None => "alone",
            };
            (ear.over.clone(), how)
        });
        if another && ear.harked && ear.joins.is_none() {
            ear.opened = Opened::Window;
        }
        let text = match (&ear.joins, &ear.goes_on) {
            (Some(before), _) if another => {
                (ear.voice, ear.language) = (None, None);
                before.clone()
            }
            (Some(before), _) | (None, Some(before)) => format!("{before} {said}"),
            (None, None) => said.clone(),
        };
        let lang = ear.language_of(&text).code;
        // Left hanging after «и…» or «подожди»: it waits for the next press. In a talk or a part's session a hanging
        // thought whose wait ran out is answered (layer 7 of docs/plans/continuous-talk-b9-fixes.md: «Ты чё, как?»
        // waited for the next phrase with «Жду» shown); only «подожди» waits on there.
        let waits = match ear.endpoint.end() {
            End::Wait => true,
            End::Hanging => !ear.session,
            _ => false,
        };
        if ending == Ending::Silence && waits && !another && (!window || ear.session) {
            // The thought waits for the next press, which begins a trip of its own with the whole of it.
            self.trip_heard(ear.trip.as_ref(), &text);
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Silent);
            self.parked = Some(Parked { text, until: Instant::now() + Duration::from_millis(PARK_MS) });
            self.say_own(crate::tr!(devices::waiting));
            return;
        }
        // Heard by itself, it begins with a station's word: the station's (К9).
        if window && sense::home().for_us(&text, Some(&lang), &(self.deps.others)()) == ForUs::Station {
            tracing::info!(target: "talk", "the computer's window let a phrase to a station go");
            self.trip_heard(ear.trip.as_ref(), &text);
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled);
            if let Some(question) = ear.answer_to.clone() {
                self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
            }
            self.set(State::Quiet);
            return self.tell_next();
        }
        // A part's session: its quiet counts from this; «хватит» said to the part ends it once the part answered.
        // Another's voice neither keeps the session nor ends it: a TV would hold it open for hours.
        if let Some(session) = self.session.as_mut().filter(|_| !another) {
            session.heard();
            // The talk's own session: a phrase that answers a question or an app's word does not close it.
            let its = match session.part() {
                Some(part) => ear.part == Some(part),
                None => ear.answer_to.is_none() && ear.word.is_none(),
            };
            if its {
                // Said while a turn thought, it goes as one with that turn's phrase, and hangs up by its own words.
                let hangs_up = session.hangs_up(&said, &lang, &(self.deps.names)());
                session.closing |= session.ended_by(&text, &lang) || hangs_up;
            }
        }
        let heard = if self.in_call() { self.mark(tones::mark_heard) } else { self.talk_sound(tones::heard) };
        let tone_ms = match heard {
            Some(tone) => {
                let ms = tone.ms();
                mouth::sound(&self.deps.port, tone);
                ms
            }
            None => 0,
        };
        self.send(text, ear, tone_ms);
        if let Some((over, how)) = joined {
            let turn = self.turn.as_ref().map(|turn| turn.id.clone());
            self.joined_event(over.as_deref(), turn.as_deref(), how);
        }
    }

    /// The words known of a thought partly lost are a stop or its closing word: they are enough.
    fn stops(&self, ear: &Ear, said: &str) -> bool {
        if said.trim().is_empty() {
            return false;
        }
        let lang = ear.language_of(said).code;
        sense::home().window(said, Some(&lang)) == Window::Close
            || ours_quieted(said, &lang, false)
            || ear.over_voice && self.hush_asked(said, &lang, true).is_some()
    }

    /// What a phrase said over our voice, or while our turn thinks, asks of it: a stop in any of its words, also with
    /// the assistant's name or a thanks beside it; over the voice, «подожди» too. A listener's «сейчас», «ага» is none.
    fn hush_asked(&self, text: &str, lang: &str, speaking: bool) -> Option<Hush> {
        if ours_quieted(text, lang, speaking) {
            return Some(Hush::Stop(text.to_string()));
        }
        match sense::home().hush(text, Some(lang), &(self.deps.names)())? {
            Hush::Wait if !speaking || listened(text, lang, speaking) => None,
            hush => Some(hush),
        }
    }

    /// Something was said and «Слух» did not answer, asked twice: the person is told, where it was silence before.
    /// A part of a phrase does not go: without the piece lost it may mean another thing.
    fn not_caught(&mut self, ear: Ear) {
        tracing::warn!(target: "talk", "a thought on {} was not recognized: said so", self.deps.place.device);
        self.trip_ends(ear.trip.as_ref(), RequestStatus::Failed);
        if let Some(question) = ear.answer_to {
            self.deps.thinking.tell(News::new(Told::NoAnswer { question }));
        }
        // What was said before it is known: the next try goes on from there.
        if let Some(text) = ear.joins.or(ear.goes_on) {
            self.parked = Some(Parked { text, until: Instant::now() + Duration::from_millis(PARK_MS) });
        }
        self.say_own(crate::tr!(devices::did_not_catch));
    }

    /// The ear's phrase goes through the door; in a session the channel hears on while it thinks, deaf for `deaf_ms` (the
    /// `heard` tone).
    fn send(&mut self, text: String, ear: Ear, deaf_ms: u64) {
        // Its language, decided once here; Thinking takes it as it is.
        let language = ear.language_of(&text);
        let thought = Thought {
            text,
            reading: None,
            line: None,
            opened: ear.opened,
            word: ear.word,
            part: ear.part,
            answer_to: ear.answer_to,
            after: ear.after,
            over: ear.over,
            language,
            voice: ear.voice,
            by_cloud: ear.by_cloud,
            by_live: None,
            ms: ear.ms,
            trip: ear.trip,
        };
        self.goes(thought, None);
        self.hark(deaf_ms);
        self.set(State::Thinking);
    }

    /// A phrase as Thinking takes it, of the turn `turn`.
    fn phrase_of(&self, turn: &str, thought: Thought) -> Phrase {
        let person = self.person.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        // Said to the part whose session stands: a tap of its key began it, the first phrase too (the press opens the
        // ear, the release begins the session), not only those it listens on for.
        let session = thought.word.is_none()
            && thought.answer_to.is_none()
            && thought.part.is_some_and(|part| self.session.as_ref().and_then(Session::part) == Some(part));
        let (to, opened) = match thought.word {
            Some(woken) => (To { agent: woken.agent, by: By::Word, name: Some(woken.word), part: None }, Opened::Word),
            None => (
                To {
                    agent: None,
                    by: if thought.opened == Opened::Window { By::Window } else { By::Button },
                    name: Some(APP.to_string()),
                    part: thought.part.map(str::to_string),
                },
                thought.opened,
            ),
        };
        Phrase {
            v: door::V,
            turn: turn.to_string(),
            text: thought.text,
            lang: Some(thought.language.code),
            lang_from: Some(thought.language.source.as_str().to_string()),
            alts: thought.reading.into_iter().collect(),
            who: Who {
                person: person.as_ref().map(|(id, _)| id.clone()),
                name: person.as_ref().map(|(_, name)| name.clone()),
                sure: if person.is_some() { door::Sure::Guess } else { door::Sure::Unknown },
                voice: thought.voice,
            },
            to,
            place: self.deps.place.clone(),
            // The computer's own hands: the timers the gateway keeps and this channel rings; its own player's keys
            // and volume while it holds something. A phone's ear has none of them.
            hands: if self.on_computer() {
                door::hands::groups(&crate::ear::hands::computer(true, self.deps.player.holds()))
            } else {
                Vec::new()
            },
            opened,
            // The chat: the one the panel has open, which the chat reads when the phrase ends (src/talk/chat.rs).
            // Heard by this computer's microphone, or a window's of this home: said at home.
            context: Context {
                answer_to: thought.answer_to,
                after: thought.after,
                over: thought.over,
                fresh: false,
                thread: None,
                task: None,
                about: None,
                timed: None,
                named: false,
                home: true,
                session,
                from: thought.by_live.is_some().then(|| crate::core::danger::Place::Nobody.as_str()),
            },
            budget: Budget { voice: true, first_word_ms: Some(1_500), limit_ms: Some(TURN_SILENT.as_millis() as u64) },
            heard: Some(door::Heard {
                by: if thought.by_cloud { "cloud" } else { "home" }.to_string(),
                ms: Some(thought.ms),
                model: thought.by_live,
            }),
            at: Some(now_ms()),
        }
    }

    /// The phrase goes through the door, and its turn begins. `ask`: a live model gave it and waits for the answer.
    fn goes(&mut self, thought: Thought, ask: Option<String>) {
        let id = self.id();
        let turn = format!("t-{}-{id}", now_ms());
        let (text, trip, part) = (thought.text.clone(), thought.trip.clone(), thought.part);
        let line = thought.line.clone().unwrap_or_else(|| text.clone());
        let phrase = self.phrase_of(&turn, thought);
        let opened = phrase.opened;
        tracing::info!(target: "talk", "the computer's thought goes to Thinking: turn {turn}, opened {opened:?}");
        self.went = None;
        self.shown = None;
        self.view.send_modify(|view| {
            view.phrase = Some(line.clone()).filter(|line| !line.is_empty());
            view.heard = None;
        });
        // What was asked, and Thinking here goes on in the ear's trip (one request per phrase).
        if let Some(trip) = trip.as_ref() {
            trip.heard(&text);
            self.deps.trips.offer(trip.clone());
        }
        let events = self.deps.thinking.phrase(phrase);
        self.unsaid = false;
        self.turn = Some(Turn {
            id: turn,
            text,
            events,
            ended: None,
            asked: None,
            work: false,
            work_id: None,
            request: None,
            said: Vec::new(),
            last_event: Instant::now(),
            trip,
            looks: false,
            talk_over: false,
            part,
            private: None,
            ask,
        });
    }

    /// While the turn thinks, a session hears on (docs/plans/continuous-talk-b.md, Б1): a phrase said then is heard,
    /// as one over an answer is. Only in a session, with «Перебивать голосом» on and the microphone not off; deaf
    /// for `deaf_ms`, the `heard` tone — nothing else sounds while it thinks.
    fn hark(&mut self, deaf_ms: u64) {
        // In a live model's call it is the one that hears.
        if self.live_hears_on()
            || self.session.is_none()
            || self.muted()
            || self.check.is_some()
            || !self.voice_settings().barge_in
        {
            return;
        }
        self.barge = Some(Barge { thinking: true, ..barge_from(self.deps.hear.clone(), deaf_ms) });
    }

    /// A `talk.endpoint` event: Smart Turn's chance at each pause of a thought, beside «Чутьё»'s verdicts and how the
    /// ear ended it (`shadow`); written once every chance is in.
    fn endpoint_event(&self, shadow: shadow::Shadow, ending: Ending, trip: Option<&Arc<RequestHandle>>) {
        use crate::course::{self, kinds, Event, How};
        let course = self.deps.course.clone();
        let request = trip.map(|trip| trip.id());
        let device = (!self.on_computer()).then(|| self.deps.place.device.clone());
        tokio::spawn(async move {
            let mut data = shadow.data(ending.as_str()).await;
            data["request"] = request.into();
            if let Some(device) = device {
                data["device"] = device.into();
            }
            course(Event::new(course::NONE, kinds::TALK_ENDPOINT, course::DUOWAVE, How::Seen).data(data));
        });
    }

    /// The model that tells voices apart, while «Различать голоса» is on.
    fn voice_model(&self) -> Option<VoiceModel> {
        self.deps.voice_model.clone().filter(|_| self.voice_settings().voices)
    }

    /// Whose voice a thought is, against the one this channel talks with; None — the person's own act opened it, or
    /// voices are not told apart here. Written as `talk.voice`: numbers, neither the voice nor the words.
    fn voice_of(&mut self, ear: &Ear) -> Option<door::Voice> {
        use crate::course::{self, kinds, Event, How};
        if ear.saying.is_none() {
            self.voices.forget();
            return None;
        }
        let person = self.person_id();
        let own = !ear.harked && matches!(ear.opened, Opened::Button | Opened::Word);
        let judged = self.voices.judge(ear.print.as_ref(), own, person.as_deref(), self.session.is_some());
        let mut data = judged.data;
        data["request"] = ear.trip.as_ref().map(|trip| trip.id()).into();
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        tracing::info!(target: "talk", "the computer's thought, by its voice: {data}");
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_VOICE, course::DUOWAVE, How::Seen).data(data));
        judged.voice
    }

    /// A `talk.joined` event: a phrase said while a turn thought (docs/plans/continuous-talk-b.md, Б1 and Б7) —
    /// `joined` with the stopped turn's phrase, `alone` (that turn had begun a work or said a line), or `stopped`
    /// (a stop word: nothing went), or `another` (another's voice: the stopped turn's phrase went again without it).
    /// `over` is the stopped turn, `turn` the new one.
    fn joined_event(&self, over: Option<&str>, turn: Option<&str>, how: &str) {
        use crate::course::{self, kinds, Event, How};
        let mut data = serde_json::json!({ "over": over, "turn": turn, "how": how });
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_JOINED, course::DUOWAVE, How::Seen).data(data));
    }

    /// A line of the channel's own («Жду.», «Слушать некому…»): said, and the strip shows it.
    fn say_own(&mut self, line: String) {
        self.note(line.clone());
        if self.deps.speak.ready() {
            let id = self.id();
            self.own_saying = Some((id, line.clone()));
            self.set(State::Speaking);
            self.ours_says(Say::Say { id, text: line });
        } else {
            self.set(State::Quiet);
        }
    }

    // ── the trip (`Trips`) ────────────────────────────────────────────────────────────────────────────────────────

    /// A question begins on the ear: its trip, the channel's, listening now.
    fn trip_begins(&self) -> Option<Arc<RequestHandle>> {
        let trip = self.deps.trips.begin()?;
        trip.claim(self.owner);
        trip.step(RequestPhase::Listen, Some(journal::Place::Own), None);
        Some(trip)
    }

    /// What was heard, on a trip that ends without Thinking.
    fn trip_heard(&self, trip: Option<&Arc<RequestHandle>>, text: &str) {
        if let Some(trip) = trip {
            trip.heard(text);
        }
    }

    fn trip_ends(&self, trip: Option<&Arc<RequestHandle>>, status: RequestStatus) {
        if let Some(trip) = trip {
            trip.finish(status, None, Some(self.owner));
        }
    }

    /// The ear goes without its thought (a stop, a press over a window, a word): its trip ends cancelled.
    fn drop_ear(&mut self) {
        self.tone_at = None;
        if let Some(ear) = self.ear.take() {
            self.trip_ends(ear.trip.as_ref(), RequestStatus::Cancelled);
        }
    }

    // ── the answer ────────────────────────────────────────────────────────────────────────────────────────────────

    fn event(&mut self, event: Option<door::Event>) {
        let Some(turn) = self.turn.as_mut() else { return };
        turn.last_event = Instant::now();
        let Some(event) = event else {
            // The answer ended without its end: as if it ended.
            turn.ended = Some(Outcome::Answered);
            self.live_answered();
            return self.maybe_after_turn();
        };
        match event.what {
            What::Begun { request, by } => {
                if let Some(trip) = turn.trip.as_ref().filter(|trip| trip.id() != request) {
                    // Thinking thinks on another gateway (the hub of a Турбо): the trip names its request there and
                    // keeps the brain's step itself.
                    trip.thought_in(&request);
                    let by = match by.as_str() {
                        "cloud" => journal::Place::Cloud,
                        "yandex" => journal::Place::Yandex,
                        _ => journal::Place::Own,
                    };
                    trip.step(RequestPhase::Think, Some(by), None);
                }
                turn.request = Some(request);
                self.show(None);
            }
            What::Private { instead, home, .. } => {
                if let Some(trip) = &turn.trip {
                    trip.private(&instead);
                }
                let voice = self.deps.speak.for_private(home);
                turn.private = Some((Private { instead: instead.clone(), home, ..Private::default() }, voice));
                self.live_learns(&live::said_by_us(&instead));
            }
            What::Say { text, aloud, .. } => {
                let private = turn.private.as_ref().map(|(_, voice)| voice.clone());
                let id = self.next + 1;
                self.next = id;
                // Shown and not said (docs/plans/continuous-talk.md, А5): the part's «Отвечать голосом» or the
                // computer's is off. The island shows it, a soft sound tells it came; it counts as told to its end.
                if !aloud || !self.voice_settings().aloud {
                    if let Some(turn) = self.turn.as_mut() {
                        turn.said.push((id, text.clone(), Some(true)));
                    }
                    // In a call it is the mark of the person's turn: the listening after it makes no other sound.
                    if self.shown.is_none() {
                        let tone =
                            if self.in_call() { self.mark(tones::mark_yours) } else { self.talk_sound(tones::shown) };
                        if let Some(tone) = tone {
                            mouth::sound(&self.deps.port, tone);
                        }
                    }
                    if private.is_none() {
                        self.live_learns(&text);
                    }
                    self.shown = Some(match self.shown.take() {
                        // Private words are for hearing, and nobody hears them now: the line says so, once.
                        _ if private.is_some() => crate::tr!(services::private_not_aloud),
                        Some(before) => format!("{before} {text}"),
                        None => text,
                    });
                    return self.show(None);
                }
                if private.is_none() && self.live_says(id, &text) {
                    return;
                }
                let ready = private.as_ref().unwrap_or(&self.deps.speak).ready();
                if !ready && self.problem != Some(Problem::Voice) {
                    // No voice of its own: the answer is only shown, and the pill says why.
                    self.problem = Some(Problem::Voice);
                    self.show(None);
                }
                if let Some(turn) = self.turn.as_mut() {
                    turn.said.push((id, text.clone(), None));
                }
                let text = speakable(&text, &(self.deps.others)());
                self.ours_says(match private {
                    Some(voice) => Say::SayBy { id, text, voice },
                    None => Say::Say { id, text },
                });
            }
            What::Ask { question, .. } => turn.asked = Some(question),
            What::Work { work, .. } => {
                turn.work = true;
                turn.work_id = Some(work);
            }
            What::Went { to } => {
                self.went = Some(to);
                self.show(None);
            }
            // «Разговор» asked for in words (docs/plans/continuous-talk-b.md, Б2): it begins once the turn is over, or
            // the session standing ends; the turn goes on either way.
            What::Talk { on: true } => self.start_session(TALK, "phrase"),
            What::Talk { on: false } => self.end_session("phrase"),
            What::End { outcome, .. } => {
                turn.ended = Some(outcome);
                self.live_answered();
                self.maybe_after_turn();
            }
            // The computer's own player: a skill's play, pause, «дальше», «громче» for this computer.
            What::Hands { call, device, args, .. } => {
                if let Some(done) = self.deps.player.hand(&device, &args) {
                    let (ok, error) = match done {
                        Ok(()) => (true, None),
                        Err(error) => (false, Some(error)),
                    };
                    self.deps.thinking.tell(door::News::new(door::Told::HandsDone { call, ok, note: None, error }));
                }
            }
            What::Wait { why: door::WaitWhy::Look, .. } => turn.looks = true,
            // A skill going on is the station's (its rules read it); the computer's talk keeps its own window.
            What::Wait { .. }
            | What::Doing(_)
            | What::Given { .. }
            | What::Handoff { .. }
            | What::Follow { .. }
            | What::Unknown => {}
        }
    }

    /// The mouth stops now, and `by` is what cut the line it said (`talk.line`).
    fn hush(&mut self, by: &'static str) {
        // What waited for its word to be checked is stopped: nothing is left to go on with.
        if self.overheard.take().is_some() {
            self.proof = None;
        }
        self.live_hush(by);
        self.hush_ours(by);
    }

    /// The same for our own voice alone.
    fn hush_ours(&mut self, by: &'static str) {
        self.cut_by = Some(by);
        self.mouth.ask(Say::Stop);
    }

    /// What was paused goes on, unless something else still holds it: a voice over it, a word being checked.
    fn say_on(&mut self) {
        if self.overheard.is_none() && !self.barge.as_ref().is_some_and(|barge| barge.paused) {
            self.mouth.ask(Say::Resume);
        }
    }

    /// Nothing is listened for over the voice any more: a pause of that listening does not outlive it.
    fn drop_barge(&mut self) {
        if self.barge.take().is_some_and(|barge| barge.paused) {
            self.say_on();
        }
    }

    /// A line began to sound: what it is, kept until its end (fix 19 of docs/plans/continuous-talk-b9-fixes.md: the
    /// order of lines said can be read afterwards). A stop asked before it cut nothing of it.
    fn line_began(&mut self, id: u64) {
        self.cut_by = None;
        let answer = self.turn.as_ref().filter(|turn| turn.said.iter().any(|(said, _, _)| *said == id));
        let notice = self.telling.as_ref().filter(|(_, telling)| *telling == id).map(|(notice, _)| notice);
        let what = if answer.is_some() {
            "answer".to_string()
        } else if let Some(notice) = notice {
            serde_json::to_value(notice.why).ok().and_then(|why| why.as_str().map(str::to_string)).unwrap_or_default()
        } else if self.ring_saying.as_ref().is_some_and(|(saying, _)| *saying == id) {
            "ring".to_string()
        } else if self.own_saying.as_ref().is_some_and(|(own, _)| *own == id) {
            "own".to_string()
        } else if self.check.as_ref().is_some_and(|check| check.id == id) {
            "check".to_string()
        } else {
            return;
        };
        tracing::info!(target: "talk", "{}: a line begins ({what}, {id})", self.deps.place.device);
        self.sounding = Some(Sounding {
            id,
            what,
            work: notice.and_then(|notice| notice.work.clone()),
            request: answer.and_then(|turn| turn.request.clone()),
            text: self.saying.clone().unwrap_or_default(),
            began: now_ms(),
            since: Instant::now(),
        });
    }

    /// A line ended, to its end or cut, and by what: `talk.line`.
    fn line_ended(&mut self, id: u64, full: bool) {
        let Some(line) = self.sounding.take_if(|line| line.id == id) else { return };
        let by = (!full).then(|| self.cut_by.unwrap_or("voice"));
        self.line_event(line, by);
    }

    /// `by`: what cut it; None — it was said to its end.
    fn line_event(&self, line: Sounding, by: Option<&str>) {
        let end = if by.is_none() { "said" } else { "cut" };
        let ms = line.since.elapsed().as_millis() as u64;
        tracing::info!(target: "talk", "{}: a line {end} ({}, {}, {ms} ms{})", self.deps.place.device, line.what, line.id,
            by.map(|by| format!(", by {by}")).unwrap_or_default());
        use crate::course::{self, kinds, Event, How};
        let mut data = serde_json::json!({
            "what": line.what,
            "end": end,
            "by": by,
            "began": line.began,
            "ms": ms,
            "request": line.request,
        });
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        let mut event = Event::new(course::NONE, kinds::TALK_LINE, course::DUOWAVE, How::Seen).data(data);
        if !line.text.is_empty() {
            event = event.text(line.text);
        }
        if let Some(work) = line.work {
            event = event.work(work);
        }
        (self.deps.course)(event);
    }

    /// The voice stood there and made no sound of a phrase, asked twice (31.12: the Mac was busy, a phrase took it
    /// half a minute, and two answers of a call went by in silence). The words are in the chat: the pill says so, and a
    /// soft sound where the voice was waited for.
    fn unsaid(&mut self, id: u64) {
        let words = self.turn.as_ref().and_then(|turn| turn.said.iter().find(|(said, _, _)| *said == id));
        let words = words.map(|(_, text, _)| text.clone());
        tracing::warn!(target: "talk", "{}: line {id} is not said: its voice made no sound of it", self.deps.place.device);
        use crate::course::{self, kinds, Event, How};
        let mut data = serde_json::json!({ "what": "answer", "end": "unsaid", "by": "voice" });
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        let mut event = Event::new(course::NONE, kinds::TALK_LINE, course::DUOWAVE, How::Seen).data(data);
        if let Some(words) = words {
            event = event.text(words);
        }
        (self.deps.course)(event);
        // Once in an answer; without a voice at all it was said as the phrase came.
        if self.unsaid || !self.deps.speak.ready() {
            return;
        }
        self.unsaid = true;
        (self.problem, self.problem_why) = (Some(Problem::Voice), Some(crate::tr!(devices::voice_late)));
        let tone = if self.in_call() { self.mark(tones::mark_yours) } else { self.talk_sound(tones::shown) };
        if let Some(tone) = tone {
            mouth::sound(&self.deps.port, tone);
        }
        self.show(None);
    }

    fn spoken(&mut self, spoken: Spoken) {
        let spoken = match spoken {
            Spoken::Unsaid { id } => {
                self.unsaid(id);
                Spoken::Ended { id, full: false }
            }
            spoken => spoken,
        };
        match spoken {
            // Taken above: it ends as a phrase cut does.
            Spoken::Unsaid { .. } => {}
            Spoken::Started { id } => {
                if let Some(trip) = self.turn.as_ref().and_then(|turn| turn.trip.as_ref()) {
                    trip.step(RequestPhase::Speak, Some(journal::Place::Own), None);
                }
                // The phrase that sounds now: an answer's, or a «Готово» the channel tells.
                self.saying = self
                    .turn
                    .as_ref()
                    .and_then(|turn| {
                        turn.said.iter().find(|(said, _, _)| *said == id).map(|(_, text, _)| turn.noted(text))
                    })
                    .or_else(|| {
                        self.telling
                            .as_ref()
                            .filter(|(_, telling)| *telling == id)
                            .map(|(notice, _)| notice.text.clone())
                    })
                    .or_else(|| {
                        self.ring_saying.as_ref().filter(|(saying, _)| *saying == id).map(|(_, line)| line.clone())
                    })
                    .or_else(|| self.own_saying.as_ref().filter(|(own, _)| *own == id).map(|(_, line)| line.clone()));
                self.line_began(id);
                // Listened over: an answer's line, a notice, the channel's own line, and the rest of a turn after its
                // voice went idle (docs/plans/continuous-talk-b.md, Б1). A timer's line never.
                let ring = self.ring_saying.as_ref().is_some_and(|(saying, _)| *saying == id);
                // The ear of a turn that thought: whether the person speaks into it already.
                let harking =
                    self.barge.as_ref().filter(|barge| barge.thinking).map(|barge| barge.heard_from.is_some());
                if !ring && (self.barge.is_none() || harking.is_some()) {
                    // Why it does not listen over itself goes to the log (17.12: the owner found no speaking over, and
                    // the log could not tell why).
                    match self.no_barge() {
                        // A session with its microphone off hears nothing, over the answer neither.
                        None if self.muted() => self.barge = None,
                        // The person began before the answer: heard on, as speaking over it.
                        None if harking == Some(true) => {
                            let pauses = self.deps.place.kind != Kind::Phone;
                            if let Some(barge) = self.barge.as_mut() {
                                barge.thinking = false;
                                if barge.cut.is_some() && pauses {
                                    barge.paused = true;
                                    self.mouth.ask(Say::Pause);
                                }
                            }
                        }
                        None if self.check.is_none() => self.barge = Some(barge(self.deps.hear.clone())),
                        None => {}
                        Some(why) => {
                            if harking.is_some() {
                                self.barge = None;
                            }
                            if self.state != State::Speaking {
                                tracing::info!(target: "talk", "the computer speaks, not listening over it: {why}")
                            }
                        }
                    }
                }
                if self.state != State::Speaking {
                    self.set(State::Speaking);
                } else {
                    // Already speaking (a notice, a line after the voice went idle): the barge armed now needs the
                    // microphone.
                    self.follow_capture();
                    self.show(None);
                }
            }
            Spoken::Ended { id, full } => {
                self.line_ended(id, full);
                if self.ring_saying.as_ref().is_some_and(|(saying, _)| *saying == id) {
                    self.ring_saying = None;
                }
                if self.own_saying.as_ref().is_some_and(|(own, _)| *own == id) {
                    self.own_saying = None;
                }
                if let Some(turn) = self.turn.as_mut() {
                    if let Some(said) = turn.said.iter_mut().find(|(said, _, _)| *said == id) {
                        said.2 = Some(full);
                    }
                }
                if let Some((notice, telling)) = self.telling.take() {
                    if telling == id {
                        return self.told_notice(notice, if full { Delivery::Said } else { Delivery::Cut });
                    }
                    self.telling = Some((notice, telling));
                }
                if self.check.as_ref().is_some_and(|check| check.id == id) {
                    if let Some(check) = self.check.as_mut() {
                        check.said_at = Some(Instant::now());
                    }
                }
            }
            Spoken::Idle => {
                // Words that waited for their voice when the answer ended: the person's, as far as anyone can tell.
                if self.barge.as_ref().is_some_and(|barge| barge.held.is_some()) {
                    return self.held_over("ended");
                }
                // The ear of a turn that thinks stays: the idle may be the stopped answer's, come late.
                if !self.barge.as_ref().is_some_and(|barge| barge.thinking) {
                    self.drop_barge();
                }
                // What a live model says waited for our own line to end.
                if self.live_goes_on() {
                    return;
                }
                self.saying = None;
                if self.check.is_some() {
                    return;
                }
                if self.turn.is_some() {
                    return self.maybe_after_turn();
                }
                if self.state == State::Speaking {
                    self.set(State::Quiet);
                    self.tell_next();
                }
            }
        }
    }

    /// Thinking's part is over and everything said: the window opens, or the channel goes quiet.
    fn maybe_after_turn(&mut self) {
        let Some((outcome, turn)) = self.turn_over() else { return };
        match outcome {
            Outcome::Asked => self.listen(Opened::Window, Some(After::Ask), turn.asked, None),
            Outcome::Answered if turn.work => self.listen(Opened::Window, Some(After::Work), None, None),
            _ => {
                self.set(State::Quiet);
                self.tell_next();
            }
        }
    }

    /// The turn, once Thinking's part of it is over and everything said: its trip ends, and the home hears of it.
    fn turn_over(&mut self) -> Option<(Outcome, Turn)> {
        let turn = self.turn.as_ref()?;
        let outcome = turn.ended?;
        // Still saying it: the mouth's `idle` comes back here, or a live model's silence.
        if turn.said.iter().any(|(_, _, done)| done.is_none()) || self.live_holds(turn) {
            return None;
        }
        let turn = self.turn.take()?;
        self.drop_barge();
        let full = turn.said.iter().filter(|(_, _, done)| *done == Some(true)).count();
        tracing::info!(target: "talk", "the computer's turn {} is over: {outcome:?}, {full} of {} phrases said to the end",
            turn.id, turn.said.len());
        if let Some(trip) = turn.trip.as_ref() {
            let said: Vec<&str> = turn.said.iter().map(|(_, text, _)| text.as_str()).collect();
            trip.answered(&said.join(" "));
            let status = match outcome {
                Outcome::Failed => RequestStatus::Failed,
                Outcome::Dropped if turn.said.is_empty() => RequestStatus::Silent,
                _ => RequestStatus::Answered,
            };
            self.trip_ends(Some(trip), status);
        }
        // An answer heard to its end: Thinking's «after the speech» starts now (`said`).
        if !turn.said.is_empty() && turn.said.iter().all(|(_, _, done)| *done == Some(true)) {
            self.deps.thinking.tell(News::new(Told::Said { turn: turn.id.clone(), at: Some(now_ms()) }));
        }
        // A phrase of the window the home let go (not said to it): a short sound, not silence. In a call the mark of the
        // listening that goes on says it.
        if outcome == Outcome::Dropped && turn.said.is_empty() && !self.in_call() {
            if let Some(tone) = self.talk_sound(tones::let_go) {
                mouth::sound(&self.deps.port, tone);
            }
        }
        // The turn asked about the work it touched: that work's question waiting as a notice is the turn's own now (Б3).
        if let (Outcome::Asked, Some(work)) = (outcome, turn.work_id.as_deref()) {
            let asked = format!("ask:{work}");
            if let Some(at) = self.waiting.iter().position(|(waits, _)| waits.notice == asked) {
                if let Some((notice, _)) = self.waiting.remove(at) {
                    self.delivered(&notice, Delivery::Dropped);
                }
            }
        }
        // «Разговор после ответа» (docs/plans/continuous-talk-b.md, Б2): an answer begins the computer's own «Разговор».
        // Not the answer whose talk was ended while it was thought or said: who ended it does not end it twice.
        let answered =
            matches!(outcome, Outcome::Answered | Outcome::Asked) && !turn.said.is_empty() && !turn.talk_over;
        if answered && self.session.is_none() && self.on_computer() && self.voice_settings().after_answer {
            self.start_session(TALK, "answer");
        }
        // A part's session: its quiet counts from the answer, and a work the turn began keeps it listening until the
        // work's word comes (`Session::left`).
        if let Some(session) = self.session.as_mut() {
            session.heard();
            if turn.work {
                session.work_from = Some(Instant::now());
            }
        }
        self.live_keeps(&turn);
        Some((outcome, turn))
    }

    /// The turn going on is stopped: what was heard of it goes to Thinking.
    fn stop_turn(&mut self, why: StopWhy) {
        let Some(turn) = self.turn.take() else { return };
        self.saying = None;
        tracing::info!(target: "talk", "the computer's turn {} is stopped: {why:?}", turn.id);
        self.live_stopped(&turn, why);
        let said: Vec<&str> =
            turn.said.iter().filter(|(_, _, done)| done.is_some()).map(|(_, text, _)| text.as_str()).collect();
        if let Some(trip) = turn.trip.as_ref() {
            trip.answered(&said.join(" "));
        }
        self.trip_ends(turn.trip.as_ref(), RequestStatus::Cancelled);
        let chars: usize =
            turn.said.iter().filter(|(_, _, done)| *done == Some(true)).map(|(_, text, _)| text.chars().count()).sum();
        self.deps.thinking.tell(News::new(Told::Stop {
            turn: turn.id,
            why,
            heard: Some(door::Played { chars: Some(chars as u64), ms: None }),
        }));
    }

    // ── what is asked ─────────────────────────────────────────────────────────────────────────────────────────────

    fn command(&mut self, command: Command) {
        match command {
            Command::Press { held, part } => {
                self.deps.port.pressed();
                // The person's own act: the listening is theirs now, whatever the word was.
                self.proof = None;
                if self.overheard.take().is_some() {
                    self.say_on();
                }
                // The part's own key again while its session stands: the mode ends (ScreenWave, decision 7); what was
                // already said to the part goes on.
                if let Some(part) =
                    part.filter(|part| self.session.as_ref().is_some_and(|session| session.part == *part))
                {
                    tracing::info!(target: "talk", "the key of «{part}» again: its session ends");
                    self.key_part = None;
                    self.key_talk = None;
                    return self.end_session("key");
                }
                let stood = self.session.as_ref().is_some_and(Session::talks);
                let taps = held && part.is_none() && self.voice_settings().activation == KeyActivation::HoldOrToggle;
                self.key_talk = taps.then_some(stood);
                // Another key than the session's: the talk as usual from now on.
                if self.session.as_ref().is_some_and(|session| session.part() != part) {
                    self.end_session("key");
                }
                self.part = part;
                self.key_press(held);
                self.part = None;
                // The part's key holds the thought it opened: its release says whether it was a tap or a hold.
                self.key_part = part.filter(|part| {
                    held && self
                        .ear
                        .as_ref()
                        .is_some_and(|ear| ear.endpoint.keyed_by() == Keyed::Held && ear.part == Some(*part))
                });
            }
            Command::Release { held_ms } => self.key_release(held_ms),
            Command::Drop => self.key_drop(),
            Command::Settings => self.follow_capture(),
            Command::Stop => self.stop_all("stop"),
            Command::Moved => {
                if self.state != State::Quiet || self.session.is_some() || self.telling.is_some() {
                    tracing::info!(target: "talk", "the talk on {} moved to another device of the person's",
                        self.deps.place.device);
                    self.stop_all("moved");
                }
            }
            Command::Word(woken) => self.woken(woken),
            Command::Check(reply) => self.start_check(reply),
            Command::Timers(timers) => self.timers_now(timers),
            Command::Rang(line) => {
                // A ring first, then its line.
                self.ring_lines.push_back(line);
                self.struck = false;
                self.ring_at = Some(Instant::now());
            }
            Command::Session { part, why } => self.start_session(part, why),
            Command::SessionEnd => self.end_session("button"),
            Command::SessionMute(muted) => self.mute_session(muted),
            Command::Shutdown => {}
        }
    }

    /// Everything stops: the session ends by `why`, the voice, the turn, the ear and what waits to be said.
    fn stop_all(&mut self, why: &'static str) {
        // The voice first: the call's end sounds after its stop, not cut by it.
        self.hush(why);
        self.session_over(why);
        self.stop_turn(StopWhy::Word);
        self.live_follows();
        self.drop_ear();
        self.barge = None;
        self.parked = None;
        self.window_until = None;
        self.ring_saying = None;
        if let Some((notice, _)) = self.telling.take() {
            // Stopped by the person here, not by their talk going on elsewhere: it is not said again.
            self.told_notice(notice, if why == "stop" { Delivery::Stopped } else { Delivery::Cut });
        }
        self.set(State::Quiet);
    }

    // ── a part's session (docs/plans/touch-voice.md) ──────────────────────────────────────────────────────────────

    /// The session begins: what goes on stops as for a press, and the microphone opens for the part. Begun by a
    /// command said to the part (`command`), it stops nothing: the command's turn, a notice, the window after them go
    /// on, and the session listens once they are over (`maybe_after_turn`, `tell_next`).
    fn start_session(&mut self, part: &'static str, why: &'static str) {
        // Begun by anything but its button, what goes on now finishes first.
        let command = why != "button";
        // A talk asked for by a command or a phrase stands already where a part's session runs inside one; its button
        // begins it anew.
        let standing = self
            .session
            .as_ref()
            .filter(|session| session.part == part || (part == TALK && command && session.talks()));
        if command && standing.is_some() {
            return;
        }
        let (began, work_from) = standing.map_or((None, None), |session| (Some(session.began), session.work_from));
        let mut rang = standing.is_some_and(|session| session.rang);
        // A command said in a talk: its part's session runs inside the talk, which is not ended by it (layer 5 of
        // docs/plans/continuous-talk-b9-fixes.md; the owner's check 97 of 20.12: a screen command ended «Разговор» as by
        // a key, and «Учтено» was never said).
        let talk = self
            .session
            .as_ref()
            .filter(|session| command && part != TALK && session.talks())
            .map(|session| (session.talk.unwrap_or(session.began), session.rang));
        let talk = talk.map(|(began, call_rang)| {
            rang |= call_rang;
            began
        });
        // The call the person began themself is a live model's, where the home has one; it needs no «Слух» of ours.
        let live = part == TALK && why != "answer" && self.live_ready();
        if let Some((refused, problem)) =
            self.cannot_listen().filter(|(_, problem)| !live || *problem != Problem::Hearing)
        {
            if command {
                tracing::info!(target: "talk", "the computer's session for «{part}» does not begin: {problem:?}");
                return;
            }
            self.problem = Some(problem);
            self.say_own(refused);
            return;
        }
        tracing::info!(target: "talk", "the computer's session for «{part}» begins ({why}), in state {}", self.state.as_str());
        // Another part's session gives way — by the key when the button began this one, else by what began it; the
        // part's own, begun again, goes on from its start. A talk this one runs inside stands on.
        if began.is_none() {
            if talk.is_some() {
                self.session = None;
            } else {
                self.session_over(if command { why } else { "key" });
            }
            self.session_event(part, "began", why, None);
            self.view.send_modify(|view| view.over = None);
            // The person began to talk here by the session's button: their talk elsewhere ends.
            if !command {
                self.took();
                self.voices.begins();
            }
            // A session begun by the button shows nothing of a phrase said before it. One begun by a command keeps its
            // turn's: what became of the command comes after.
            if !command {
                self.went = None;
                self.shown = None;
            }
        }
        let session =
            Session { began: began.unwrap_or_else(Instant::now), work_from, talk, rang, live, ..Session::new(part) };
        // The live call it takes the place of listens no more.
        if self.live_listening() && !live {
            self.state = State::Quiet;
        }
        match self.state {
            // A thought heard now is the session's first, unless it answers a question or an app's word opened it.
            State::Listening | State::Recognizing => {
                self.session = Some(session);
                if self.live_takes_ear() {
                    return;
                }
                if let Some(ear) = self.ear.as_mut().filter(|ear| ear.answer_to.is_none() && ear.word.is_none()) {
                    ear.part = Some(part).filter(|part| *part != TALK);
                }
                // The microphone is open already (the key's tap): the call's start sounds into it.
                if let Some(ms) = self.call_begins() {
                    if let Some(ear) = self.ear.as_mut() {
                        ear.endpoint.deafen(ms);
                    }
                }
                return self.show(None);
            }
            State::Speaking | State::Thinking | State::Window if command => {
                self.session = Some(session);
                return self.show(None);
            }
            State::Speaking | State::Thinking => {
                self.hush("session");
                self.stop_turn(StopWhy::Word);
                self.barge = None;
                if let Some((notice, _)) = self.telling.take() {
                    self.told_notice(notice, Delivery::Cut);
                }
            }
            State::Window => {
                self.drop_ear();
                self.window_until = None;
            }
            State::Quiet => {}
        }
        self.session = Some(session);
        // Something is still said (a notice, a ring's line): the session listens once it is over (`tell_next`).
        if self.ear.is_none() && self.telling.is_none() && self.ring_saying.is_none() && self.check.is_none() {
            self.listen(Opened::Button, None, None, None);
        } else {
            self.show(None);
        }
    }

    /// The session ends by `why`; what was already said to the part goes on. Its ear nobody speaks into closes.
    fn end_session(&mut self, why: &'static str) {
        if self.session_over(why).is_none() {
            return;
        }
        if self.session_ear_quiet() || self.live_listening() {
            self.drop_ear();
            self.window_until = None;
            self.set(State::Quiet);
            return self.tell_next();
        }
        self.show(None);
    }

    /// The session is over: the log and the event log say why (docs/plans/continuous-talk.md, А1) — `quiet`,
    /// `closing` (a closing word said in it), `busy` (another program took the microphone: the port names it in the
    /// log), `button`, `key` (another key), `stop`, `microphone` (it cannot open), `silent` (it gives no sound), `live`
    /// (the live model's line broke, and nobody of ours hears), `long` (a live model's call has its longest).
    fn session_over(&mut self, why: &'static str) -> Option<Session> {
        let session = self.session.take()?;
        if session.talks() {
            if let Some(turn) = self.turn.as_mut() {
                turn.talk_over = true;
            }
        }
        self.went = None;
        // Hearing while it thinks is the session's: it ends with it.
        if self.barge.as_ref().is_some_and(|barge| barge.thinking) {
            self.barge = None;
            self.follow_capture();
        }
        self.view.send_modify(|view| view.over = Some(why.to_string()));
        let ms = session.began.elapsed().as_millis() as u64;
        tracing::info!(target: "talk", "the computer's session for «{}» is over: {why}, after {} s", session.part,
            ms / 1000);
        self.session_event(session.part, "ended", why, Some(ms));
        // The talk it ran inside ends with it, by the same why.
        if let Some(talk) = session.talk {
            self.session_event(TALK, "ended", why, Some(talk.elapsed().as_millis() as u64));
        }
        // The call's end, whatever ended it, for a call whose start sounded.
        if session.talks() && session.rang {
            if let Some(tone) = self.talk_sound(tones::call_end) {
                self.ending_until = Some(Instant::now() + Duration::from_millis(tone.ms() + TONE_LAG_MS));
                self.ours_says(Say::Sound(tone));
            }
        }
        self.live_follows();
        // «Слушать слово» hears again: the microphone was off for this session alone.
        if session.muted_from.is_some() {
            self.follow_capture();
        }
        Some(session)
    }

    /// A `talk.session` event: a part's session began or ended.
    fn session_event(&self, part: &str, phase: &str, why: &str, ms: Option<u64>) {
        use crate::course::{self, kinds, Event, How};
        let mut data = serde_json::json!({ "part": part, "phase": phase, "why": why });
        if let Some(ms) = ms {
            data["ms"] = ms.into();
        }
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_SESSION, course::DUOWAVE, How::Seen).data(data));
        // A talk stands here or not: while it does, a work's question is said when it comes
        // (docs/plans/continuous-talk-b.md, Б3).
        if part == TALK {
            let device = self.deps.place.device.clone();
            self.deps.thinking.tell(News::new(Told::Talk { device, on: phase == "began" }));
        }
    }

    /// The session's ear is open and nobody speaks into it.
    fn session_ear_quiet(&self) -> bool {
        self.live_quiet()
            || self.ear.as_ref().is_some_and(|ear| ear.session && !ear.endpoint.spoke() && ear.ending.is_none())
    }

    /// The session stands with its microphone off.
    fn muted(&self) -> bool {
        self.session.as_ref().is_some_and(|session| session.muted_from.is_some())
    }

    /// Whether the microphone gives no sound at all: the person turned it off in the session, and neither pressed to
    /// speak since nor asked for the echo check.
    fn kept_off(&self) -> bool {
        let pressed = self.ear.is_some() && self.session.as_ref().is_some_and(|session| session.pressed);
        self.muted() && !pressed && self.check.is_none()
    }

    /// The session's microphone goes off or on again (docs/plans/simpler-hub.md, stage 1). Off: the ear closes, a
    /// question's window too, what was begun goes on, and nothing listens again but the person's own press. On: its
    /// quiet counts from now, and it listens once nothing goes on.
    fn mute_session(&mut self, muted: bool) {
        let Some(session) = self.session.as_mut() else { return };
        if session.muted_from.is_some() == muted {
            return;
        }
        tracing::info!(target: "talk", "the computer's session for «{}»: the microphone {}", session.part,
            if muted { "off" } else { "on again" });
        if !muted {
            session.muted_from = None;
            session.pressed = false;
            session.heard();
            let idle = self.state == State::Quiet
                && self.ear.is_none()
                && self.turn.is_none()
                && self.telling.is_none()
                && self.ring_saying.is_none()
                && self.check.is_none();
            if idle {
                return self.session_listens();
            }
            // On again while it thinks: it hears on.
            self.live_follows();
            if self.state == State::Thinking && self.barge.is_none() {
                self.hark(0);
                self.follow_capture();
            }
            return self.show(None);
        }
        session.muted_from = Some(Instant::now());
        session.pressed = false;
        self.drop_barge();
        // No sound comes any more to check a word by: it opens nothing.
        if self.overheard.take().is_some() {
            self.proof = None;
            self.say_on();
        }
        // The ear closes, whatever it was open for and whatever was said into it: the microphone is off now.
        self.live_follows();
        if self.live_listening() || self.ear.as_ref().is_some_and(|ear| ear.ending.is_none()) {
            let question = self.ear.as_ref().and_then(|ear| ear.answer_to.clone());
            self.drop_ear();
            self.window_until = None;
            self.set(State::Quiet);
            return self.listens_not(question);
        }
        self.follow_capture();
        self.show(None);
    }

    /// Nothing goes on and nothing waits: the session listens again, or ends — its quiet is over, «хватит» was said
    /// in it, or the microphone is in a call. With its microphone off it waits.
    fn session_listens(&mut self) {
        let Some(session) = self.session.as_ref() else { return };
        if session.muted_from.is_some() && !session.closing {
            return self.show(None);
        }
        let over = if session.closing {
            Some("closing")
        } else if session.left().is_none() {
            Some("quiet")
        } else if self.deps.port.mic_busy() {
            Some("busy")
        } else {
            None
        };
        if let Some(why) = over {
            self.session_over(why);
            return self.show(None);
        }
        self.listen(Opened::Window, None, None, None);
    }

    /// Something is to be said (a notice, a ring): the session's ear nobody speaks into gives way, and the session
    /// listens again once it is said.
    fn session_yields(&mut self) {
        if self.session_ear_quiet() {
            self.drop_ear();
            self.window_until = None;
            self.set(State::Quiet);
        }
    }

    /// The key went down (`held`) or «Сказать» was pressed, as Handy's coordinator takes it (the owner, 27.11): a
    /// thought the key began is ended by the key, never by a pause.
    fn key_press(&mut self, held: bool) {
        self.took();
        let keyed = self.ear.as_ref().map(|ear| ear.endpoint.keyed_by());
        tracing::info!(target: "talk", "the computer's {} down, in state {}, the thought {keyed:?}",
            if held { "key" } else { "«Сказать»" }, self.state.as_str());
        if self.goes_on_by_key(held) {
            return;
        }
        // In a talk that listens the key takes the thought heard now: let go after a hold it goes, a tap ends the talk.
        if self.state == State::Listening && self.key_talk == Some(true) {
            if let Some(ear) = self.ear.as_mut().filter(|ear| ear.ending.is_none()) {
                ear.endpoint.keyed(Keyed::Held);
                return;
            }
        }
        if self.state == State::Listening {
            match self.ear.as_ref().map(|ear| ear.endpoint.keyed_by()) {
                // A thought locked on by a tap (or in «два нажатия»): this press ends it.
                Some(Keyed::Locked) => return self.end_by_key(),
                // The key is down already: a repeat of the same press.
                Some(Keyed::Held) => return,
                // A tapped thought that ends by itself too (`auto_end`): the press ends it now.
                Some(Keyed::Free) if self.ear.as_ref().is_some_and(|ear| ear.opened == Opened::Button) => {
                    return self.end_by_key();
                }
                Some(Keyed::Free) | None => {}
            }
        }
        self.press();
        let voice = self.voice_settings();
        let keyed = if held && voice.activation != KeyActivation::Toggle { Keyed::Held } else { untouched(&voice) };
        if self.state == State::Listening {
            if let Some(ear) = self.ear.as_mut().filter(|ear| ear.opened == Opened::Button) {
                if ear.endpoint.keyed_by() == Keyed::Free && ear.ending.is_none() {
                    ear.endpoint.keyed(keyed);
                }
            }
        }
    }

    /// The key pressed again while the thought it began is still being recognized: the person has more to say, and the
    /// two go as one phrase. The microphone is open yet, so not a word is lost. False — it is another press.
    fn goes_on_by_key(&mut self, held: bool) -> bool {
        if !matches!(self.state, State::Listening | State::Recognizing) {
            return false;
        }
        let voice = self.voice_settings();
        let part = self.part;
        let Some(ear) = self.ear.as_mut().filter(|ear| {
            (ear.tail.is_some() || ear.ending.is_some_and(|ending| ending != Ending::Nobody))
                && (ear.opened == Opened::Button || ear.session)
                && ear.part == part
                && ear.answer_to.is_none()
        }) else {
            return false;
        };
        tracing::info!(target: "talk", "the key again before the thought went: it goes on");
        if ear.ending.take().is_some() {
            ear.endpoint.go_on(endpoint::START_WAIT_MS);
        }
        ear.tail = None;
        ear.again = true;
        ear.endpoint.keyed(if held && voice.activation != KeyActivation::Toggle {
            Keyed::Held
        } else {
            untouched(&voice)
        });
        self.set(State::Listening);
        true
    }

    /// The key came up after `held_ms`.
    fn key_release(&mut self, held_ms: u64) {
        self.tone_at = None;
        // A tap while the thought before it was being recognized adds nothing to it and begins nothing: the thought
        // goes. A call that stands is ended by a tap as ever (below).
        if held_ms < HOLD_MS
            && self.key_talk != Some(true)
            && self.ear.as_ref().is_some_and(|ear| ear.again && ear.endpoint.keyed_by() == Keyed::Held)
        {
            self.key_part = None;
            self.key_talk = None;
            return self.end_by_key();
        }
        // A part's own key tapped (ScreenWave, docs/plans/screenwave-look.md, decision 7): its mode, every phrase a
        // command to the part until «хватит», a minute of quiet or the key again. Held, it is one command, as below.
        if let Some(part) = self.key_part.take() {
            let holds =
                self.ear.as_ref().is_some_and(|ear| ear.endpoint.keyed_by() == Keyed::Held && ear.part == Some(part));
            if holds && held_ms < HOLD_MS {
                tracing::info!(target: "talk", "the key of «{part}» tapped ({held_ms} ms): its session begins");
                if let Some(ear) = self.ear.as_mut() {
                    ear.endpoint.keyed(Keyed::Free);
                }
                // As its button: what goes on stops, and the part's session begins anew.
                return self.start_session(part, "button");
            }
        }
        // «Сказать» tapped: the call (the owner, 22.12: a short press is the call, a hold is the walkie-talkie).
        if let Some(stood) = self.key_talk.take().filter(|_| held_ms < HOLD_MS) {
            if stood {
                tracing::info!(target: "talk", "the computer's key tapped ({held_ms} ms): the talk ends");
                return self.stop_all("key");
            }
            if let Some(ear) = self.ear.as_mut().filter(|ear| ear.endpoint.keyed_by() == Keyed::Held) {
                tracing::info!(target: "talk", "the computer's key tapped ({held_ms} ms): the talk begins");
                ear.endpoint.keyed(Keyed::Free);
                return self.start_session(TALK, "button");
            }
        }
        let mode = self.voice_settings().activation;
        let keyed = self.ear.as_ref().map(|ear| ear.endpoint.keyed_by());
        tracing::info!(target: "talk", "the computer's key up after {held_ms} ms ({mode:?}), the thought {keyed:?}");
        if self.ear.as_ref().is_some_and(|ear| ear.endpoint.keyed_by() == Keyed::Held && !ear.heard_any) {
            // No sound yet: macOS asks about the microphone, and the hand left the key for «Разрешить» (27.11, the
            // owner). The thought waits as after a tap: once the sound comes, it goes on as if the key were pressed.
            let keyed = untouched(&self.voice_settings());
            if let Some(ear) = self.ear.as_mut() {
                ear.endpoint.keyed(keyed);
            }
            tracing::info!(target: "talk", "the key let go before any sound came (macOS asking?): the thought waits");
            return;
        }
        if self.ear.as_ref().is_some_and(|ear| ear.endpoint.keyed_by() == Keyed::Held) {
            match mode {
                KeyActivation::PushToTalk => return self.end_by_release(),
                KeyActivation::HoldOrToggle if held_ms >= HOLD_MS => return self.end_by_release(),
                // «Два нажатия»: the thought goes on until the next press (or its end, `auto_end`).
                KeyActivation::HoldOrToggle | KeyActivation::Toggle => {
                    let keyed = untouched(&self.voice_settings());
                    if let Some(ear) = self.ear.as_mut() {
                        ear.endpoint.keyed(keyed);
                    }
                    return;
                }
            }
        }
        self.follow_capture();
    }

    /// The held key came up: a person speaking at that moment is heard a little longer.
    fn end_by_release(&mut self) {
        match self.ear.as_mut() {
            Some(ear) if ear.ending.is_none() && ear.endpoint.speaks(KEY_TAIL_MS) => {
                ear.tail = Some(Instant::now() + Duration::from_millis(KEY_TAIL_MS));
            }
            _ => self.end_by_key(),
        }
    }

    /// The key held went with another key: the right ⌥ types letters too. The thought its press opened closes without
    /// a word; in a talk that stood the microphone goes on listening, its pauses end the thought again.
    fn key_drop(&mut self) {
        self.tone_at = None;
        self.key_part = None;
        let stood = self.key_talk.take() == Some(true);
        let Some(ear) = self.ear.as_mut().filter(|ear| ear.endpoint.keyed_by() == Keyed::Held) else { return };
        ear.endpoint.keyed(Keyed::Free);
        tracing::info!(target: "talk", "the computer's key was a part of a shortcut: its press is dropped");
        if stood || ear.ending.is_some() {
            return;
        }
        let goes_on = ear.goes_on.take();
        self.drop_ear();
        if let Some(text) = goes_on {
            self.parked = Some(Parked { text, until: Instant::now() + Duration::from_millis(PARK_MS) });
        }
        self.set(State::Quiet);
        self.tell_next();
    }

    /// The key ends the thought: what was said goes; nothing said — the microphone closes.
    /// (The thought the key does not hold: see `untouched`.)
    fn end_by_key(&mut self) {
        let Some(ear) = self.ear.as_mut() else { return };
        let spoke = ear.endpoint.spoke();
        ear.endpoint.keyed(Keyed::Free);
        self.end_thought(if spoke { Ending::Silence } else { Ending::Nobody });
    }

    fn press(&mut self) {
        tracing::info!(target: "talk", "the computer's key, in state {}", self.state.as_str());
        match self.state {
            State::Listening if self.ear.as_ref().is_some_and(|ear| ear.endpoint.spoke()) => {
                self.end_thought(Ending::Silence);
            }
            State::Listening | State::Recognizing => {}
            State::Speaking | State::Thinking => {
                self.hush("key");
                self.stop_turn(StopWhy::Word);
                if let Some((notice, _)) = self.telling.take() {
                    self.told_notice(notice, Delivery::Cut);
                }
                self.barge = None;
                self.listen(Opened::Button, None, None, None);
            }
            State::Window => {
                self.drop_ear();
                self.listen(Opened::Button, None, None, None);
            }
            State::Quiet => self.listen(Opened::Button, None, None, None),
        }
    }

    /// An app's word (К10): as the key, the sound before the word the thought's beginning.
    fn woken(&mut self, woken: Woken) {
        // With the microphone off by the person's hand no word opens it, one heard a moment before neither.
        if matches!(self.state, State::Listening | State::Recognizing) || self.overheard.is_some() || self.muted() {
            return;
        }
        // Checked at home only: the sound of a room goes to no cloud for it.
        let sound = woken.check.clone().filter(|sound| !sound.is_empty() && self.deps.hear.at_home());
        let mut proof =
            sound.map(|sound| word::Check::new(sound, [vec![woken.word.clone()], woken.heard.clone()].concat()));
        // Over an answer the check comes first: a false word would cut a long story for good. The echo check takes the
        // microphone's sound to itself, so nothing is held over it.
        let answers = matches!(self.state, State::Speaking | State::Thinking)
            && self.check.is_none()
            && self.capture != Capture::Off;
        if let Some(mut proof) = proof.take_if(|_| answers) {
            for (_, frame) in self.heard.iter().filter(|(came, _)| woken.at_ms.is_some_and(|at| *came >= at)) {
                proof.heard(frame, &self.deps.hear);
            }
            self.proof = Some(proof);
            let until = Instant::now() + OVERHEARD_MOST;
            self.overheard = Some(Overheard { woken, until, after: Vec::new(), over: Vec::new() });
            return self.mouth.ask(Say::Pause);
        }
        self.word_opens(woken, proof, Vec::new());
    }

    /// The word opens the ear: what goes on stops. `proof` — it is still to be checked; `since` — the sound after it
    /// when the channel kept none.
    fn word_opens(&mut self, woken: Woken, proof: Option<word::Check>, since: Vec<i16>) {
        self.took();
        if matches!(self.state, State::Speaking | State::Thinking) {
            self.hush("word");
            self.stop_turn(StopWhy::New);
            self.barge = None;
        }
        self.drop_ear();
        let before = woken.before.clone();
        self.proof = proof;
        // The sound the channel kept: before the word's end the room (and the word), after it the command.
        let (room, after): (Vec<_>, Vec<_>) = match woken.at_ms {
            Some(at) => std::mem::take(&mut self.heard).into_iter().partition(|(came, _)| *came < at),
            None => Default::default(),
        };
        self.listen(Opened::Word, None, None, None);
        let Some(ear) = self.ear.as_mut() else {
            self.proof = None;
            return;
        };
        ear.word = Some(woken);
        ear.doubted = self.proof.is_some();
        if room.is_empty() && after.is_empty() {
            for sound in [before, since].iter().filter(|sound| !sound.is_empty()) {
                self.ear_frame(sound);
            }
            return;
        }
        let room: Vec<i16> = room.into_iter().flat_map(|(_, frame)| frame).collect();
        ear.endpoint.noise_from(&room);
        let after: Vec<i16> = after.into_iter().flat_map(|(_, frame)| frame).collect();
        if !after.is_empty() {
            if let Some(proof) = self.proof.as_mut() {
                proof.heard(&after, &self.deps.hear);
            }
            self.ear_frame(&after);
        }
    }

    /// What the home's recognition says of the word that opened the ear: not the word, and nothing went to Thinking
    /// yet — the listening closes with no sound, as if there had been none. Written as `talk.word`: never what was heard.
    fn word_judged(&mut self, verdict: word::Verdict) {
        self.proof = None;
        if let Some(word) = self.overheard.take() {
            return self.overheard_judged(word, verdict);
        }
        // The thought that word opened, not one that came after it.
        let Some(ear) = self.ear.take_if(|ear| ear.doubted && verdict.said == Some(false)) else {
            if let Some(ear) = self.ear.as_mut() {
                ear.doubted = false;
            }
            return self.word_event(verdict, false, false);
        };
        tracing::info!(target: "talk", "the word that woke the computer was none: {verdict:?}, the listening closes");
        self.word_event(verdict, true, false);
        self.window_until = None;
        self.trip_ends(ear.trip.as_ref(), RequestStatus::Silent);
        if let Some(goes_on) = ear.goes_on {
            self.parked = Some(Parked { text: goes_on, until: Instant::now() + Duration::from_millis(PARK_MS) });
        }
        self.set(State::Quiet);
        self.tell_next();
    }

    /// The same of a word heard over an answer: none — the answer goes on from where it was, and what else was heard
    /// over it is weighed as ever; else it stops, and the ear opens with all that was said since the word.
    fn overheard_judged(&mut self, word: Overheard, verdict: word::Verdict) {
        let none = verdict.said == Some(false);
        self.word_event(verdict, none, true);
        if !none && !matches!(self.state, State::Listening | State::Recognizing) {
            // The answer may have ended meanwhile: nothing will stop the paused mouth then, and «слушаю» is to sound.
            if !matches!(self.state, State::Speaking | State::Thinking) {
                self.say_on();
            }
            return self.word_opens(word.woken, None, word.after);
        }
        if none {
            tracing::info!(target: "talk", "the word heard over the answer was none: {verdict:?}, the answer goes on");
        }
        self.say_on();
        for heard in word.over {
            if self.barge.is_some() {
                self.barge_heard(heard);
            }
        }
    }

    /// `closed` — it was none, and nothing came of it; `over` — it was heard over an answer, which went on then.
    fn word_event(&self, verdict: word::Verdict, closed: bool, over: bool) {
        use crate::course::{self, kinds, Event, How};
        let said = match verdict.said {
            Some(true) => "word",
            Some(false) => "other",
            None => "unsure",
        };
        let like = (verdict.like * 100.0).round() / 100.0;
        let mut data = serde_json::json!({ "as": said, "like": like, "ms": verdict.ms, "closed": closed });
        if over {
            data["over"] = true.into();
        }
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_WORD, course::DUOWAVE, How::Seen).data(data));
    }

    // ── «Готово» and the other notices ────────────────────────────────────────────────────────────────────────────

    fn outside(&mut self, what: Unasked) {
        match what {
            Unasked::Notice(notice) => {
                let elsewhere = notice
                    .to
                    .as_ref()
                    .and_then(|to| to.device.as_deref())
                    .is_some_and(|device| device != self.deps.place.device);
                if elsewhere {
                    return;
                }
                self.waiting.retain(|(waits, _)| waits.notice != notice.notice);
                // In its class, after the ones that came before it (docs/plans/continuous-talk-b.md, Б3).
                let class = class_of(&notice);
                let at =
                    self.waiting.iter().position(|(waits, _)| class_of(waits) > class).unwrap_or(self.waiting.len());
                self.waiting.insert(at, (notice, Instant::now()));
                self.session_yields();
                if !self.free() || self.rings() {
                    tracing::info!(target: "talk", "a notice waits, the computer is {}: {} in the queue",
                        self.state.as_str(), self.waiting.len());
                }
                self.tell_next();
            }
            Unasked::Withdraw { notice } => {
                let before = self.waiting.len();
                self.waiting.retain(|(waits, _)| waits.notice != notice);
                if let Some(session) = self.session.as_mut() {
                    session.asks.take_if(|asks| *asks == notice);
                }
                if self.waiting.len() < before {
                    tracing::info!(target: "talk", "the notice {notice} is withdrawn before it was said");
                }
            }
            Unasked::Hands { .. } | Unasked::Unknown => {}
        }
    }

    /// The first notice waiting is said now, if the computer is free; at night or in a call, a notification. The night
    /// holds back neither what the person asked for and waits to hear nor anything in a talk that stands: they are with
    /// it (docs/plans/voiced-results.md).
    fn tell_next(&mut self) {
        // A ringing timer goes first: the notices wait for its stop.
        if !self.free() || self.rings() {
            return;
        }
        // While the person speaks to a live model a notice waits for a quiet moment (`live_tick`).
        if self.live_spoken_to() {
            return self.session_listens();
        }
        let Some((notice, since)) = self.waiting.pop_front() else { return self.session_listens() };
        if notice.until.is_some_and(|until| until < now_ms()) {
            self.delivered(&notice, Delivery::Dropped);
            return self.tell_next();
        }
        let night = self.quiet_hours().holds((self.deps.home_minute)()) && !notice.waited && self.session.is_none();
        let call = self.deps.port.mic_busy();
        let voiceless = !self.deps.speak.ready();
        // «Отвечать голосом» off, the computer's or the work's part's (docs/plans/continuous-talk.md, А5).
        let unsaid =
            !self.voice_settings().aloud || notice.work.as_deref().is_some_and(|work| !(self.deps.says_work)(work));
        // A work's news is for the ear only (docs/plans/continuous-talk-b9.md, step 5): where it cannot be said, it
        // is let go, never a notification.
        if (night || call || voiceless || unsaid) && notice.why == door::NoticeWhy::WorkStep {
            self.delivered(&notice, Delivery::Dropped);
            return self.tell_next();
        }
        if night || call || voiceless || unsaid {
            self.deps.port.notify("DuoWave", &notice.text);
            self.delivered(&notice, Delivery::Shown);
            // The work a session waited for told its word, shown: the session's quiet counts from now.
            if let Some(session) = self.session.as_mut().filter(|_| notice.work.is_some()) {
                session.heard();
                session.work_from = None;
            }
            return self.tell_next();
        }
        let _ = since;
        let id = self.id();
        let text = speakable(&notice.text, &(self.deps.others)());
        self.telling = Some((notice, id));
        // The microphone first, the phrase after it (`hears_over_next`).
        self.set(State::Speaking);
        self.mouth.ask(Say::Say { id, text });
    }

    fn told_notice(&mut self, notice: Notice, outcome: Delivery) {
        let full = outcome == Delivery::Said;
        self.delivered(&notice, outcome);
        if full {
            self.live_knows(&live::said_by_us(&notice.text));
        }
        // A part's session: a notice told counts as a word, and the work it waited for has said its own — a work's
        // news is not its word: the session waits on for it.
        if let Some(session) = self.session.as_mut() {
            session.heard();
            if notice.why != door::NoticeWhy::WorkStep {
                session.work_from = None;
                session.asks_now(&notice);
            }
        }
        match (full, notice.question.clone()) {
            (true, Some(question)) => self.listen(Opened::Window, Some(After::Notice), Some(question), None),
            _ => {
                if self.state == State::Speaking && self.turn.is_none() {
                    self.set(State::Quiet);
                }
                self.tell_next();
            }
        }
    }

    fn delivered(&self, notice: &Notice, outcome: Delivery) {
        // A line never said leaves no `talk.line`: the log says what became of it (finding 35 of
        // docs/plans/continuous-talk-b9-fixes.md).
        if !matches!(outcome, Delivery::Said) {
            tracing::info!(target: "talk", "the computer's notice {} ({:?}): {outcome:?}", notice.notice, notice.why);
        }
        self.deps.thinking.tell(News::new(Told::Delivered {
            notice: Some(notice.notice.clone()),
            outcome,
            device: self.deps.place.device.clone(),
            heard: None,
        }));
    }

    // ── the timers the gateway keeps here (stage 6 of docs/plans/agent-first-decisions.md) ───────────────────────

    /// Nothing goes on: no talk, no listening, no check, nothing said.
    fn free(&self) -> bool {
        self.state == State::Quiet
            && self.turn.is_none()
            && self.ear.is_none()
            && self.check.is_none()
            && self.telling.is_none()
            && self.ring_saying.is_none()
            && !self.live_sounds()
    }

    /// A timer rings here now.
    fn rings(&self) -> bool {
        self.timers.iter().any(|timer| timer.ringing)
    }

    /// The timers as they are now: the pill shows them; the ring goes on while one rings, and stops with the last.
    fn timers_now(&mut self, timers: Vec<TimerView>) {
        self.timers = timers;
        if self.rings() {
            self.ring_at.get_or_insert_with(Instant::now);
        } else {
            self.ring_at = None;
            self.ring_lines.clear();
            if self.ring_saying.take().is_some() {
                self.hush_ours("ring");
            }
        }
        self.show(None);
        self.tell_next();
    }

    /// A ringing timer's step: its ring, then the line of one that came due — said in the computer's voice, or shown
    /// as a notification in a call or without a voice; the ring again every `RING_EVERY`. While the computer talks
    /// or listens (a «стоп» to it), the step waits.
    fn ring(&mut self) {
        self.ring_at = None;
        if !self.rings() {
            self.ring_lines.clear();
            return;
        }
        let now = Instant::now();
        self.session_yields();
        if !self.free() {
            self.ring_at = Some(now + RING_EVERY);
            return;
        }
        if self.struck {
            if let Some(line) = self.ring_lines.pop_front() {
                self.struck = false;
                self.ring_at = Some(now + RING_EVERY);
                if self.deps.port.mic_busy() || !self.deps.speak.ready() {
                    self.deps.port.notify("DuoWave", &line);
                    return;
                }
                let id = self.id();
                self.mouth.ask(Say::Say { id, text: line.clone() });
                self.ring_saying = Some((id, line));
                self.set(State::Speaking);
                return;
            }
        }
        let volume = self.voice_settings().sound_volume.max(RING_LEAST);
        let sound = tones::ring(volume);
        let length = Duration::from_millis(sound.ms());
        mouth::sound(&self.deps.port, sound);
        self.struck = true;
        // The line waiting follows the ring at once; else the next ring.
        self.ring_at =
            Some(now + if self.ring_lines.is_empty() { RING_EVERY } else { length + Duration::from_millis(150) });
    }

    // ── speaking over (К7) ────────────────────────────────────────────────────────────────────────────────────────

    fn barge_frame(&mut self, frame: &[i16]) {
        // While it thinks nothing sounds: nothing to pause.
        let pauses = self.deps.place.kind != Kind::Phone && self.state == State::Speaking;
        let software = pauses && self.deps.port.echo() == Echo::Software;
        let model = self.barge.as_ref().filter(|barge| barge.aside).and_then(|_| self.voice_model());
        let Some(barge) = self.barge.as_mut() else { return };
        if barge.cut.is_some() {
            if barge.kept.len() < BARGE_KEPT {
                barge.kept.extend_from_slice(frame);
            }
            return self.weigh_held();
        }
        if barge.aside {
            return barge.beside(frame, model);
        }
        if software && barge.voiced.is_none() {
            barge.voiced = self.deps.hear.voice_check().map(|model| Voiced::new(model.as_ref()));
        }
        // With no such model nothing is paused by loudness, as on a phone: only the words heard stop the answer.
        let pauses = pauses && (!software || barge.voiced.is_some());
        // Before the pieces: one cut now is told by the voice up to here.
        let voice = match barge.voiced.as_mut().filter(|_| software) {
            Some(voiced) => {
                voiced.hear(frame);
                voiced.now()
            }
            None => true,
        };
        for step in barge.endpoint.push(frame) {
            match step {
                Step::Speech => barge.heard_from = Some(Instant::now()),
                Step::Piece { n, pcm } => {
                    if barge.send_piece(n, pcm) {
                        barge.after_scrap();
                    }
                }
                Step::Level(_) | Step::Over(_) => {}
            }
        }
        let long = barge.heard_from.is_some_and(|from| from.elapsed() >= Duration::from_millis(BARGE_SPEECH_MS));
        if long && voice {
            barge.cut = Some(Instant::now());
            if pauses {
                barge.paused = true;
                self.mouth.ask(Say::Pause);
            }
            if let Some(Step::Piece { n, pcm }) = barge.endpoint.take_rest() {
                barge.send_piece(n, pcm);
            }
        }
    }

    fn barge_heard(&mut self, mut heard: Heard) {
        // The word itself, more often than not: first whether it was one.
        if let Some(word) = self.overheard.as_mut() {
            return word.over.push(heard);
        }
        let text = heard.thought.as_ref().map_or(heard.text.clone(), |thought| thought.text.clone());
        let thinking = self.barge.as_ref().is_some_and(|barge| barge.thinking);
        // What sounds now is ours: the answer's lines, a notice, the channel's own line.
        let mut ours: String = self
            .turn
            .as_ref()
            .map(|turn| turn.said.iter().map(|(_, text, _)| text.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        if let Some(saying) = self.saying.as_ref().filter(|saying| !ours.contains(saying.as_str())) {
            ours = format!("{ours} {saying}");
        }
        // While it thinks nothing of ours sounds: only a sound, fillers («э-э», «ну») or a nod are nothing. Over the
        // answer: its own words as the microphone heard them too — «угу», «да-да, понятно», «да, продолжай» tell «I am
        // listening», and the answer goes on (the owner's check 69 of 19.12: «Да.» cut it). «Чутьё»'s `act` against
        // the moment (Б9, step 2).
        let lang = locale::phrase::decide(None, heard.language.as_deref(), heard.model.as_deref(), &heard.text).code;
        // A stop comes before the echo: «хватит» is a stop also when the answer has the word in it, and Spanish «para»
        // is in every other answer («for»). Anybody's, so before the voices too. The thought's text has no «подожди»:
        // that is looked for in the words as they were heard.
        let hush = match thinking {
            true => None,
            false => self.hush_asked(&text, &lang, true).or_else(|| self.hush_asked(&heard.text, &lang, true)),
        };
        if let Some(hush) = hush {
            let waits = hush == Hush::Wait;
            self.over_event(true, if waits { "wait" } else { "stop" }, None);
            if waits {
                // Nothing of it is for Thinking; the ear listens on, as after any «подожди» (`End::Wait`).
                heard.text.clear();
                if let Some(thought) = heard.thought.as_mut() {
                    thought.text.clear();
                }
            }
            return self.spoken_over(heard);
        }
        // What the app's canceller leaves of our own speech has no voice in it, and is still heard as a word now and then
        // («спасибо»): some 50 times an hour of speech it would cut the answer. A stop above needs no voice: one said
        // quietly under a loud answer often has too little left of it, and a scrap was heard as one twice in 88 minutes
        // (docs/plans/echo-canceller.md). The ear listens on already (`after_scrap`).
        if heard.scrap {
            tracing::debug!(target: "talk", "a scrap of the computer's own speech over its answer: the answer goes on");
            return;
        }
        let nothing = (!thinking && is_echo(&text, &ours)) || listened(&text, &lang, !thinking);
        if text.trim().is_empty() || nothing {
            let what = if text.trim().is_empty() {
                "no words"
            } else if thinking {
                "no words of its own"
            } else if is_echo(&text, &ours) {
                "its own words"
            } else {
                "a listener's nod"
            };
            let over = if thinking { "while it thinks: it thinks on" } else { "over its answer: the answer goes on" };
            tracing::info!(target: "talk", "the computer heard {what} {over}");
            let own = !text.trim().is_empty() && !thinking && is_echo(&text, &ours);
            if !thinking && !text.trim().is_empty() {
                self.over_event(false, if own { "echo" } else { "nod" }, None);
            }
            if own && self.hears_own(&text) {
                self.barge = None;
                self.say_on();
                self.follow_capture();
                return self.show(None);
            }
            if self.barge.as_ref().is_some_and(|barge| barge.aside) {
                return;
            }
            if let Some(barge) = self.barge.as_mut().filter(|barge| barge.paused) {
                barge.paused = false;
                self.say_on();
            }
            // While it thinks, what was said after the fillers is heard on, in the room's noise as measured: «э-э, нет,
            // в Пхукет» loses nothing.
            let going_on = self.barge.as_mut().filter(|_| thinking).map(|barge| {
                let mut rest = barge.endpoint.since_cut();
                rest.append(&mut barge.kept);
                (rest, barge.endpoint.afresh())
            });
            match going_on {
                Some((rest, endpoint)) => {
                    self.barge = Some(Barge { thinking: true, endpoint, ..barge_after(self.deps.hear.clone()) });
                    self.barge_frame(&rest);
                }
                None => self.barge = Some(barge(self.deps.hear.clone())),
            }
            return;
        }
        // While it thinks nothing sounds: the phrase stops the turn as it is.
        if thinking {
            return self.spoken_over(heard);
        }
        // Whose voice it is (`voices`): another's does not cut the answer, a TV would never let it be said.
        let (person, standing) = (self.person_id(), self.session.is_some());
        if self.barge.as_ref().is_some_and(|barge| barge.aside) {
            let weighed = heard.print.as_ref().and_then(|print| self.voices.weigh(print, person.as_deref(), standing));
            let same = weighed.as_ref().is_some_and(|weighed| weighed.voice == door::Voice::Same);
            // Its scraps, too short to tell, are not written: a TV gives them all along.
            if let Some(weighed) = weighed {
                self.over_event(same, weighed.why(), Some(weighed));
            }
            if same {
                self.spoken_over(heard);
            }
            return;
        }
        let known = self.voice_model().is_some() && self.voices.knows(person.as_deref(), standing);
        if let Some(barge) = self.barge.as_mut().filter(|_| known) {
            barge.held = Some(Held::new(heard));
            return self.weigh_held();
        }
        self.over_event(true, "unknown", None);
        self.spoken_over(heard);
    }

    /// Words of the channel's own heard back while no echo check was made; true — often enough: it hears itself.
    fn hears_own(&mut self, text: &str) -> bool {
        let words = sense::words::household().split(text).len();
        if words < OWN_WORDS_LEAST || self.voice_settings().echo.is_some() {
            return false;
        }
        self.own_words = self.own_words.saturating_add(1);
        let itself = self.hears_itself();
        if itself {
            tracing::info!(target: "talk", "the computer hears itself: a voice does not cut it until it starts again");
        }
        itself
    }

    /// The words held over the answer, as their sound grows: the voice is read from a second of speech on, and again
    /// with each half a second more. The talk's own voice cuts the answer at once; another's lets it go on; when
    /// nobody can tell, the words cut it once they are over.
    fn weigh_held(&mut self) {
        let (person, standing, model) = (self.person_id(), self.session.is_some(), self.voice_model());
        let Some(barge) = self.barge.as_mut() else { return };
        let paused = barge.paused;
        let Some(held) = barge.held.as_mut() else { return };
        if let Some(reading) = held.reading.take() {
            match reading.clone().now_or_never() {
                Some(print) => {
                    held.weighed = print.and_then(|print| self.voices.weigh(&print, person.as_deref(), standing));
                }
                None => held.reading = Some(reading),
            }
        }
        let sound = barge.begun.len() + barge.kept.len();
        let mut saying = None;
        // Looked at anew each fifth of a second.
        if let Some(model) = model.filter(|_| held.looked == 0 || sound >= held.looked + RATE as usize / 5) {
            held.looked = sound;
            let now = voices::Saying::of(model, &[barge.begun.as_slice(), barge.kept.as_slice()].concat());
            if now.secs() > held.secs + 0.05 {
                (held.secs, held.grew) = (now.secs(), Instant::now());
            }
            saying = Some(now);
        }
        let over = held.grew.elapsed() >= HELD_QUIET || held.since.elapsed() >= HELD_MOST;
        if let Some(saying) = saying.filter(|_| held.reading.is_none()) {
            if held.read == 0.0 || held.secs >= held.read + if over { 0.2 } else { 0.5 } {
                held.reading = saying.read();
                if held.reading.is_some() {
                    held.read = held.secs;
                }
            }
        }
        let late = held.since.elapsed() >= HELD_MOST + Duration::from_millis(TURN_WAIT_MS);
        if held.reading.is_some() && !late {
            return;
        }
        match held.weighed.as_ref().map(|weighed| weighed.voice) {
            Some(door::Voice::Same) => self.held_over("same"),
            // An answer that cannot be paused (a phone's) goes by the first verdict.
            Some(door::Voice::Other) if over || !paused || held.read >= HELD_SURE_SECS => self.set_aside(),
            Some(_) if over || !paused => self.held_over("unsure"),
            None if over => self.held_over("short"),
            _ => {}
        }
    }

    /// The words held are the person's, or nobody can tell: they cut the answer.
    fn held_over(&mut self, why: &'static str) {
        let Some(held) = self.barge.as_mut().and_then(|barge| barge.held.take()) else { return };
        self.over_event(true, why, held.weighed);
        self.spoken_over(held.heard);
    }

    /// Another's voice over the answer: the answer goes on from where it was, and that voice pauses it no more. What it
    /// went on to say is still heard for a stop.
    fn set_aside(&mut self) {
        let Some(mut barge) = self.barge.take() else { return };
        let Some(held) = barge.held.take() else { return };
        self.over_event(false, "other", held.weighed);
        tracing::info!(target: "talk", "the computer heard another's voice over its answer: the answer goes on");
        if barge.paused {
            self.say_on();
        }
        let mut next = Barge { aside: true, endpoint: barge.endpoint.afresh(), ..barge_after(self.deps.hear.clone()) };
        if !barge.kept.is_empty() {
            next.send_piece(1, std::mem::take(&mut barge.kept));
        }
        self.barge = Some(next);
    }

    /// Who speaks here, by their id.
    fn person_id(&self) -> Option<String> {
        let person = self.person.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        person.as_ref().map(|(id, _)| id.clone())
    }

    /// A `talk.over` event: words heard over our speech, whether they cut it, and why. Numbers of the voice, no words.
    fn over_event(&self, cut: bool, why: &str, weighed: Option<voices::Weighed>) {
        use crate::course::{self, kinds, Event, How};
        let mut data = weighed.map(voices::Weighed::data).unwrap_or_else(|| serde_json::json!({}));
        data["as"] = if cut { "cut" } else { "on" }.into();
        data["why"] = why.into();
        data["request"] = self.turn.as_ref().and_then(|turn| turn.request.clone()).into();
        data["canceller"] = serde_json::json!(self.deps.port.echo());
        if let Some(taken) = self.deps.port.echo_taken() {
            data["taken"] = taken.into();
        }
        if !self.on_computer() {
            data["device"] = self.deps.place.device.clone().into();
        }
        (self.deps.course)(Event::new(course::NONE, kinds::TALK_OVER, course::DUOWAVE, How::Seen).data(data));
    }

    /// Spoken over: the answer stops, the phrase is heard to its end (the phone session's note of 18.12: «Что ты
    /// говорил?» was answered as «Что» — the phrase went with its first piece), then it goes as a window's.
    fn spoken_over(&mut self, heard: Heard) {
        let text = heard.thought.as_ref().map_or(heard.text.clone(), |thought| thought.text.clone());
        let thinking = self.barge.as_ref().is_some_and(|barge| barge.thinking);
        let Some(mut barge) = self.barge.take() else { return };
        let mut rest = barge.endpoint.since_cut();
        rest.append(&mut barge.kept);
        let over = self.turn.as_ref().map(|turn| turn.id.clone());
        // Said while it thought: the stopped turn's phrase goes with this one, unless the turn began a work or said a
        // line — then this one goes alone, over it (docs/plans/continuous-talk-b.md, Б1).
        let joins = self
            .turn
            .as_ref()
            .filter(|turn| thinking && !turn.work && turn.said.is_empty())
            .map(|turn| turn.text.clone());
        let looked = joins.is_some() && self.turn.as_ref().is_some_and(|turn| turn.looks);
        if thinking {
            tracing::info!(target: "talk", "the computer heard a phrase while it thought: the turn stops");
        }
        self.hush("over");
        self.stop_turn(StopWhy::Over);
        // A notice or the channel's own line spoken over is cut; the next notice waits for this phrase.
        let cut = self.telling.take();
        self.own_saying = None;
        let mut endpoint = barge.endpoint.going_on(self.window_ms());
        let short = endpoint.judged(heard.thought.as_ref()).contains(&Step::Over(Ending::Short));
        let (pieces, receiver) = recognizer(self.deps.hear.clone(), true);
        let saying = self.voice_model().map(|model| {
            let mut saying = voices::Saying::new(model);
            saying.add(&barge.begun);
            saying
        });
        let ear = Ear {
            endpoint,
            // Said while it thought, in a session: a phrase of the talk as the one it stops, not a window's — a
            // window's phrase is read for whether it was said to us, and «…где этот документ? Угу.» was let go as
            // noise (the owner's check of 19.12).
            opened: if thinking { Opened::Button } else { Opened::Window },
            after: None,
            answer_to: None,
            over,
            harked: thinking,
            over_voice: !thinking,
            joins,
            looked,
            word: None,
            doubted: false,
            texts: Some(text.trim().to_string()).filter(|text| !text.is_empty()).into_iter().collect(),
            line: self.deps.hear.line(),
            pieces,
            heard: receiver,
            ending: None,
            tail: None,
            again: false,
            lost: false,
            by_cloud: heard.cloud,
            ms: heard.ms,
            goes_on: None,
            sound_at: Instant::now(),
            heard_any: true,
            // Said over the answer: a question of its own — a part's, while its session stands.
            trip: self.trip_begins(),
            part: self.session.as_ref().and_then(Session::part),
            session: false,
            language: heard.language.clone().map(|code| (text.trim().chars().count(), code)),
            model: heard.model.clone(),
            // Its first piece was heard over the answer, its sound not kept: Smart Turn reads ordinary thoughts only.
            shadow: None,
            saying,
            print: None,
            voice: None,
        };
        self.ear = Some(ear);
        if let Some((notice, _)) = cut {
            self.notice_cut(&notice);
        }
        self.window_until = None;
        self.set(State::Listening);
        if short {
            // «Стоп», «хватит»: a short word is all of it.
            return self.end_thought(Ending::Short);
        }
        self.ear_frame(&rest);
    }

    /// A notice was spoken over: its work's question waits for its answer all the same.
    fn notice_cut(&mut self, notice: &Notice) {
        self.delivered(notice, Delivery::Cut);
        if let Some(session) = self.session.as_mut() {
            session.heard();
            session.work_from = None;
            session.asks_now(notice);
        }
    }

    // ── the echo check (К7) ───────────────────────────────────────────────────────────────────────────────────────

    fn start_check(&mut self, reply: oneshot::Sender<Result<Checked, String>>) {
        if self.state != State::Quiet || self.turn.is_some() {
            let _ = reply.send(Err(crate::tr!(devices::computer_is_in)));
            return;
        }
        if !self.deps.speak.ready() {
            let _ = reply.send(Err(crate::tr!(devices::computer_has_no)));
            return;
        }
        let phrase = crate::tr!(devices::checking_whether_i);
        let id = self.id();
        self.check = Some(Check { id, sound: Vec::new(), phrase: phrase.clone(), said_at: None, reply });
        self.set(State::Speaking);
        self.mouth.ask(Say::Say { id, text: phrase });
    }

    /// The check's phrase was said and its tail heard: what the microphone caught is recognized.
    fn finish_check(&mut self) {
        let Some(check) = self.check.take() else { return };
        self.set(State::Quiet);
        let caught_ms = check.sound.len() as u64 * 1000 / u64::from(RATE);
        if caught_ms < CHECK_SOUND_LEAST_MS {
            tracing::warn!(target: "talk", "the echo check caught {caught_ms} ms of sound: no check");
            let _ = check.reply.send(Err(crate::tr!(devices::microphone_gave_no)));
            return;
        }
        let (hear, settings) = (self.deps.hear.clone(), self.deps.settings.clone());
        tokio::spawn(async move {
            let heard = match hear.recognize(check.sound).await {
                Ok(recognized) => recognized.text,
                Err(error) => {
                    let _ = check.reply.send(Err(crate::tr!(services::hearing_did_not_answer, error = error)));
                    return;
                }
            };
            // 27.11, before the first check by hand: nothing recognized was taken as our echo, so a microphone that
            // cancels the echo fully failed the check. Nothing heard is the echo cancelled; its own words — it hears
            // itself. The log counts the words only: the room may have been heard too.
            let ok = !says_ours(&heard, &check.phrase);
            tracing::info!(
                target: "talk",
                "the echo check: {caught_ms} ms caught, {} words heard: {}",
                sense::words::household().split(&heard).len(),
                if ok { "the echo is cancelled" } else { "the computer hears itself" }
            );
            let mut voice = settings.get(&TALK_VOICE, None).unwrap_or_default();
            voice.echo = Some(EchoCheck { ok, at: now_ms() });
            let _ = settings.set(&TALK_VOICE, &voice, None);
            let _ = check.reply.send(Ok(Checked { ok, heard }));
        });
    }

    // ── the clock ─────────────────────────────────────────────────────────────────────────────────────────────────

    fn tick(&mut self) {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.muted_from.is_some_and(|from| from.elapsed() > SESSION_MUTED))
        {
            self.session_over("muted");
            self.show(None);
        }
        if self.ear.as_ref().is_some_and(|ear| {
            ear.ending.is_none() && ear.sound_at.elapsed() > if ear.heard_any { NO_SOUND } else { NO_SOUND_YET }
        }) {
            tracing::warn!(target: "talk", "the computer's microphone gave no sound for {NO_SOUND:?}: it stops listening");
            self.problem = Some(Problem::Silent);
            self.session_over("silent");
            self.end_thought(Ending::Nobody);
        }
        self.live_tick();
        if self.parked.as_ref().is_some_and(|parked| parked.until <= Instant::now()) {
            self.parked = None;
            self.show(None);
        }
        if self.window_until.is_some() {
            self.show(None);
        }
        if let Some(check) = self.check.as_ref() {
            if check.said_at.is_some_and(|at| at.elapsed() >= Duration::from_millis(CHECK_TAIL_MS)) {
                self.finish_check();
            }
        }
        if let Some(barge) = self.barge.as_ref() {
            if barge.held.is_some() {
                self.weigh_held();
            } else if barge.cut.is_some_and(|at| at.elapsed() >= BARGE_RESUME) {
                // Nothing came of it in time: the answer goes on.
                let (thinking, paused) = (barge.thinking, barge.paused);
                self.barge = Some(Barge { thinking, ..barge_after(self.deps.hear.clone()) });
                if paused {
                    self.say_on();
                }
            }
        }
        if let Some(turn) = self.turn.as_ref() {
            if turn.ended.is_none() && turn.last_event.elapsed() > TURN_SILENT {
                tracing::warn!(target: "talk", "Thinking said nothing for a minute on {}: the turn is given up",
                    self.deps.place.device);
                self.hush("timeout");
                self.stop_turn(StopWhy::Timeout);
                self.problem = Some(Problem::Thinking);
                self.say_own(crate::tr!(devices::i_could_not));
            }
        }
        // A notice past its age is let go as it waits (layer 5 of docs/plans/continuous-talk-b9-fixes.md: a work's
        // «Готово» waited 19 minutes behind questions and windows and was said then): the hub keeps its words in the
        // chat.
        if self.waiting.iter().any(|(notice, _)| notice.until.is_some_and(|until| until < now_ms())) {
            let (old, kept) = std::mem::take(&mut self.waiting)
                .into_iter()
                .partition(|(notice, _)| notice.until.is_some_and(|until| until < now_ms()));
            self.waiting = kept;
            for (notice, _) in old.into_iter().collect::<Vec<(Notice, Instant)>>() {
                self.delivered(&notice, Delivery::Dropped);
            }
        }
        // A notice that waited too long: the next talk reminds of it. The classes put a later one before an older.
        if self.waiting.iter().any(|(_, since)| since.elapsed() > NOTICE_WAITS) {
            let (old, kept) =
                std::mem::take(&mut self.waiting).into_iter().partition(|(_, since)| since.elapsed() > NOTICE_WAITS);
            self.waiting = kept;
            for (notice, _) in old.into_iter().collect::<Vec<(Notice, Instant)>>() {
                self.delivered(&notice, Delivery::Later);
            }
        }
        if self.state == State::Quiet {
            self.follow_capture();
            self.tell_next();
        }
    }
}

/// The class of a waiting notice (docs/plans/continuous-talk-b.md, Б3): what waits for the person's answer goes first
/// (a work's question, a «Готово» that asks), a work's end that asks nothing next, the rest last.
fn class_of(notice: &Notice) -> u8 {
    match notice.why {
        door::NoticeWhy::WorkQuestion => 0,
        door::NoticeWhy::WorkReady => 1,
        _ => 2,
    }
}

/// A thought's recognizer: pieces in, in order, each recognized once and judged by «Чутьё», with Smart Turn's chance
/// at its pause when it has one (layer 7 of docs/plans/continuous-talk-b9-fixes.md): the model reads a pause in some
/// 40 ms, the recognizer longer, so the chance is in by then and the piece is judged with it. `again`: a piece «Слух»
/// failed on is asked once more; not what is heard over our own answer, which stands paused meanwhile.
fn recognizer(hear: Arc<dyn Hear>, again: bool) -> (mpsc::UnboundedSender<Piece>, mpsc::UnboundedReceiver<Heard>) {
    let (pieces, mut incoming) = mpsc::unbounded_channel::<Piece>();
    let (heard_by, heard) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(Piece { n, pcm, coming, chance, voice, scrap }) = incoming.recv().await {
            let started = Instant::now();
            let kept = again.then(|| pcm.clone());
            let mut answer = words_of(hear.as_ref(), pcm, coming).await;
            if let (Err(error), Some(pcm)) = (&answer, kept.filter(|_| started.elapsed() < HEAR_AGAIN_WITHIN)) {
                tracing::warn!(target: "talk", "«Слух» did not hear a piece of the computer's thought, asked again: {error}");
                tokio::time::sleep(HEAR_AGAIN).await;
                answer = hear.recognize(pcm).await;
            }
            let failed = answer.is_err();
            let Recognized { text, language, model } = answer.unwrap_or_else(|error| {
                tracing::warn!(target: "talk", "«Слух» did not hear a piece of the computer's thought: {error}");
                Recognized::default()
            });
            let lang = (!text.trim().is_empty())
                .then(|| locale::phrase::decide(None, language.as_deref(), model.as_deref(), &text).code);
            let thought = lang.map(|lang| sense::home().finished(&text, Some(&lang), n == 1));
            let ms = started.elapsed().as_millis() as u64;
            // Read beside the recognizer, the chance is in by now; a model held up past the cap leaves the piece to
            // its words.
            let until = Instant::now() + Duration::from_millis(TURN_WAIT_MS);
            let turn = match chance {
                Some(chance) => tokio::time::timeout_at(until, chance).await.ok().flatten(),
                None => None,
            };
            let print = match voice {
                Some(voice) => tokio::time::timeout_at(until, voice).await.ok().flatten(),
                None => None,
            };
            let cloud = !hear.at_home();
            let heard = Heard { text, failed, thought, cloud, ms, language, model, turn, print, scrap };
            if heard_by.send(heard).is_err() {
                return;
            }
        }
    });
    (pieces, heard)
}

/// The answer listened to while it plays: the first second is deaf.
fn barge(hear: Arc<dyn Hear>) -> Barge {
    barge_from(hear, BARGE_DEAF_MS)
}

/// Listened to again after a pause that came to nothing: no deaf second.
fn barge_after(hear: Arc<dyn Hear>) -> Barge {
    barge_from(hear, 0)
}

fn barge_from(hear: Arc<dyn Hear>, deaf_ms: u64) -> Barge {
    let (pieces, heard) = recognizer(hear, false);
    Barge {
        endpoint: Endpoint::new(deaf_ms, u64::MAX / 4),
        heard_from: None,
        cut: None,
        paused: false,
        kept: Vec::new(),
        pieces,
        heard,
        begun: Vec::new(),
        held: None,
        aside: false,
        thinking: false,
        voiced: None,
    }
}

/// What was heard over our speech is our own echo: no words at all, or mostly our phrase's.
/// «Чутьё»'s `act` of a phrase said while our voice speaks (`speaking`) or a turn of ours thinks, with no work in the
/// moment: the audio side knows none (Б9, step 2).
fn ours_act(text: &str, lang: &str, speaking: bool) -> sense::Choice {
    let moment = sense::Moment { speaking, thinking: !speaking, ..sense::Moment::default() };
    let (_, answer) = sense::home().act(text, Some(lang), &moment, false);
    sense::act::read(&answer, &moment)
}

/// The phrase stops our voice or our turn: a stop, a cancel, «замолчи».
fn ours_quieted(text: &str, lang: &str, speaking: bool) -> bool {
    matches!(ours_act(text, lang, speaking), sense::Choice::Do(sense::Act::Quiet, _))
}

/// The phrase is a listener's: a sound, a hesitation, a nod.
fn listened(text: &str, lang: &str, speaking: bool) -> bool {
    matches!(ours_act(text, lang, speaking), sense::Choice::Do(sense::Act::Empty | sense::Act::Nod, _))
}

fn is_echo(heard: &str, ours: &str) -> bool {
    sense::words::household().split(heard).is_empty() || says_ours(heard, ours)
}

/// Whether the words heard are mostly our own phrase's. Nothing heard is not our phrase.
fn says_ours(heard: &str, ours: &str) -> bool {
    let words = sense::words::household();
    let heard = words.split(heard);
    if heard.is_empty() {
        return false;
    }
    let ours = words.split(ours);
    let shared = heard.iter().filter(|word| ours.contains(word)).count();
    shared * 2 >= heard.len()
}

/// The thought's text without the word that woke it (К10).
fn strip_word(text: &str, woken: Option<&Woken>) -> String {
    let Some(woken) = woken else { return text.trim().to_string() };
    let words = sense::words::household();
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for form in std::iter::once(&woken.word).chain(woken.heard.iter()) {
        let form = words.split(form);
        if form.is_empty() {
            continue;
        }
        let head = words.split(&tokens.iter().take(form.len()).copied().collect::<Vec<_>>().join(" "));
        if head == form {
            return tokens[form.len()..].join(" ").trim_start_matches([',', '.', '!', ' ']).to_string();
        }
    }
    text.trim().to_string()
}

/// What the computer says aloud: without a station's word, so that it does not wake the station beside it (Н4). The
/// word becomes «колонка», its punctuation kept around it; the strip shows the text as it was.
fn speakable(text: &str, others: &[String]) -> String {
    let words = sense::words::household();
    let theirs: Vec<Vec<String>> = others.iter().map(|word| words.split(word)).filter(|word| word.len() == 1).collect();
    let mut said: Vec<String> = Vec::new();
    for token in text.split_whitespace() {
        let normal = words.split(token);
        let station = normal.len() == 1 && theirs.iter().any(|word| stem_of(&word[0]) == stem_of(&normal[0]));
        if !station {
            said.push(token.to_string());
            continue;
        }
        let first = token.find(char::is_alphanumeric).unwrap_or(0);
        let last = token
            .rfind(char::is_alphanumeric)
            .map_or(token.len(), |at| at + token[at..].chars().next().map_or(1, char::len_utf8));
        said.push(format!("{}{}{}", &token[..first], crate::tr!(devices::speaker), &token[last..]));
    }
    said.join(" ")
}

/// A word without its ending, so that «Алисе» and «Алису» are «Алиса» too.
fn stem_of(word: &str) -> String {
    let count = word.chars().count();
    if count < 4 {
        return word.to_string();
    }
    word.chars().take(count - 1).collect()
}

#[cfg(test)]
mod tests;
