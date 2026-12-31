//! A phone's ear of the talk (docs/plans/phone-ear.md, stage 2; the phone's contract: docs/plans/phone-ear-talk-note.md).
//! The phone streams its microphone up for the whole talk, one long `up` request (`listen/live?mode=talk`), and the
//! hub runs a voice channel of the phone's own on it: the same ear, «Слух», «Чутьё», Thinking, works and screen as the
//! computer's, so stage А of docs/plans/continuous-talk.md works on the phone with nothing written again in the app.
//!
//! - **The port** (`PhonePort`) is the phone's sound: the body's samples are its capture; what the channel plays
//!   becomes a `play` event, its WAV fetched by id, and the play ends when the phone says `played`; pause, resume,
//!   hush and notifications are events too. The phone plays its sounds one after another, so a short sound that never
//!   comes to its end there would hold the answer back: the hub hushes it and sends the rest again (`Line`).
//! - **The live voice** (docs/plans/phone-live-voice.md): an app that can play a voice piece by piece says so with its
//!   request, and the calls on it are the home's live model's, as on the computer (live.rs). The pieces go down as `voice`
//!   events as they are made. The phone tells where the voice is only when it begins to sound and when it falls silent;
//!   between its words the hub counts by its own clock.
//! - **What is seen** of the channel (its `View`) goes down as events: the state, the words so far, the phrase, where
//!   it went, the answer's lines, the ear's own notes and problems.
//! - **The talk is a session** of the channel's own (`TALK`), or of «Управление экраном» (`part=touch`): it listens
//!   again after each answer and ends after its quiet, by «хватит», or when the phone ends the body.
//! - **The talk moves** (the owner's decision 1): a person's phone talk opening silences their talk on the computer
//!   and on their other phones; the computer's key, word or session's button ends their phone talks (`took_on_computer`).
//!   A work's «Готово» goes where the person talks now (`talking_on`).

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_util::sync::CancellationToken;

use super::listen_live::{Format, Sound};
use super::{Deps, Own, State, View, VoiceChannel, DEVICE, TALK};
use crate::course::{self, kinds, How};
use crate::ear::port::{Access, AudioPort, Echo, Frames};
use crate::speech::audio::ogg_opus_encoder::{EncodeRate, OpusPcmEncoder};
use crate::speech::audio::opus_frames;
use crate::speech::audio::pcm::encode_wav;
use crate::speech::services::live::VOICE_RATE;

/// A sound the phone does not tell played counts as played this long after its own length.
const PLAY_MARGIN: Duration = Duration::from_secs(10);
/// A short sound (`tone`) the phone has fetched and not told played this long after its end is stuck there. In Bluetooth
/// headphones a player's end never came, and the answer behind the sound was not heard (31.12.2026).
const STUCK: Duration = Duration::from_secs(3);
/// A short sound is watched no longer than this, whatever stands before it.
const TONE_WAIT: Duration = Duration::from_secs(60);
/// A talk whose session has not begun this long after it opened ends: the channel could not listen.
const SESSION_WAIT: Duration = Duration::from_secs(5);
/// The phone sends its sound all the time, silence too, about every 100 ms: this long without a byte, it is gone — a
/// line that broke without a word, a half-open connection (the phone session's note of 18.12).
const SOUND_GONE: Duration = Duration::from_secs(10);
/// The capture's frames: 20 ms at 16 kHz, as the computer's port gives them.
const FRAME: usize = 320;
/// The live voice's Opus packet, and how many of them go in one event: 0.2 s at most.
const PACKET: Duration = Duration::from_millis(20);
const PACKETS: usize = 10;
/// The same of its plain samples.
const SAMPLES: usize = VOICE_RATE as usize / 5;
/// The phone counts what has sounded by its player's clock: fallen silent this near a piece's end, it has said all of it.
const NEAR: Duration = Duration::from_millis(100);

/// Why a talk ended, as its last event says it (`{"end": …}`). `phone`: the phone ended it, nothing is said.
pub mod why {
    pub const PHONE: &str = "phone";
    pub const STOPPED: &str = "stopped";
    pub const MOVED: &str = "moved";
    pub const OFF: &str = "off";
    /// A live model's call has its longest.
    pub const LONG: &str = "long";
}

/// The part of a session that moves to the phone with the talk: only «Управление экраном» (`touch`); the talk's own
/// and none are the phone's plain talk.
fn carried(session: Option<&str>) -> Option<&'static str> {
    (session == Some(TOUCH_PART)).then_some(TOUCH_PART)
}

/// The part «Управление экраном» (`part=touch`; docs/plans/touch-voice.md).
pub const TOUCH_PART: &str = "touch";

/// What the hub needs to stand a phone's channel: the phone's place and person, its own settings and its port.
pub struct PhoneAt {
    /// The phone's device: `phone:<its entry>` (`core::origin::PHONE_PREFIX`).
    pub device: String,
    /// The phone's person, id and name: their talk and memory.
    pub person: (String, String),
    pub own: Own,
    pub port: Arc<dyn AudioPort>,
}

/// The gateway's part: the channel's needs for a phone (Thinking, «Слух», the voice, the event log…).
pub type Build = Arc<dyn Fn(PhoneAt) -> Result<Deps, String> + Send + Sync>;

/// What a talk is opened with.
pub struct Open {
    pub device: String,
    pub person: (String, String),
    pub own: Own,
    /// The session's part: None — the talk's own (`TALK`); `touch` — «Управление экраном».
    pub part: Option<&'static str>,
    pub format: Format,
    /// The app plays a voice that comes piece by piece, and wants it so. None: whole sounds only.
    pub voice: Option<Format>,
}

/// The hub's phone talks: one per person at a time.
#[derive(Default)]
pub struct PhoneTalks {
    talks: Mutex<HashMap<String, Arc<Talk>>>,
    build: OnceLock<Build>,
    /// The computer's own channel, when this hub has one: it falls silent for the person's phone, and its key takes
    /// the talk back.
    computer: OnceLock<Arc<dyn Fn() -> Option<Arc<VoiceChannel>> + Send + Sync>>,
    /// The event log (`talk.moved`).
    course: OnceLock<Arc<dyn Fn(course::Event) + Send + Sync>>,
}

/// A phone talk going on.
struct Talk {
    person: String,
    device: String,
    channel: Arc<VoiceChannel>,
    port: Arc<PhonePort>,
    end: CancellationToken,
    why: Mutex<Option<&'static str>>,
    opened: std::time::Instant,
}

impl Talk {
    fn end(&self, why: &'static str) {
        locked(&self.why).get_or_insert(why);
        self.end.cancel();
    }
}

impl PhoneTalks {
    pub fn new() -> Arc<PhoneTalks> {
        Arc::new(PhoneTalks::default())
    }

    /// The gateway gives what a phone's channel needs: from now on the hub takes phone talks (`welcome.takes`).
    pub fn set_build(&self, build: Build) {
        let _ = self.build.set(build);
    }

    pub fn set_computer(&self, computer: Arc<dyn Fn() -> Option<Arc<VoiceChannel>> + Send + Sync>) {
        let _ = self.computer.set(computer);
    }

    pub fn set_course(&self, course: Arc<dyn Fn(course::Event) + Send + Sync>) {
        let _ = self.course.set(course);
    }

    /// Whether the hub takes a phone's talk.
    pub fn takes(&self) -> bool {
        self.build.get().is_some()
    }

    /// The device the person talks through now, when it is one of their phones.
    pub fn talking_on(&self, person: &str) -> Option<String> {
        locked(&self.talks).values().find(|talk| talk.person == person).map(|talk| talk.device.clone())
    }

    /// Whether a call of the phone is open now.
    pub fn on(&self, device: &str) -> bool {
        locked(&self.talks).values().any(|talk| talk.device == device)
    }

    /// The phone the computer's own «Готово» goes to now (a work its ear began): the phone its person talks on. The
    /// computer that knows no person is everyone's: the phone talk opened last. None — the computer says it.
    pub fn computer_notices_to(&self) -> Option<String> {
        let person = self.computer.get().and_then(|computer| computer()).and_then(|computer| computer.person());
        let talks = locked(&self.talks);
        let talk = match person {
            Some(person) => talks.values().find(|talk| talk.person == person),
            None => talks.values().max_by_key(|talk| talk.opened),
        };
        talk.map(|talk| talk.device.clone())
    }

    /// The person began to talk on the computer (its key, its word, its session's button): their phone talks end. The
    /// computer that knows no person is everyone's: every phone talk ends.
    pub fn took_on_computer(&self, person: Option<&str>) {
        let ending: Vec<Arc<Talk>> = locked(&self.talks)
            .values()
            .filter(|talk| person.is_none_or(|person| talk.person == person))
            .cloned()
            .collect();
        for talk in ending {
            tracing::info!(target: "talk", "the talk on {} moves back to the computer", talk.device);
            self.moved(&talk.person, &talk.device, DEVICE);
            talk.end(why::MOVED);
        }
    }

    /// The person's ✕: their talk ends. False — no talk of theirs by this id.
    pub fn cancel(&self, ear: &str, owner: &str) -> bool {
        self.talk(ear, owner).inspect(|talk| talk.end(why::STOPPED)).is_some()
    }

    /// The phone's talk button while the talk is on: as the computer's key.
    pub fn press(&self, ear: &str, owner: &str) -> bool {
        let Some(talk) = self.talk(ear, owner) else { return false };
        talk.channel.press();
        true
    }

    /// A sound of the talk, as WAV, while it waits to be played.
    pub fn sound(&self, ear: &str, owner: &str, id: &str) -> Option<Arc<Vec<u8>>> {
        self.talk(ear, owner)?.port.fetch(id)
    }

    /// The phone played a sound to its end, or cut it. False — no such talk or sound.
    pub fn played(&self, ear: &str, owner: &str, id: &str, end: bool) -> bool {
        self.talk(ear, owner).is_some_and(|talk| talk.port.played(id, end))
    }

    /// The live voice begins to sound on the phone from this place of it, or has fallen silent there. False — no such
    /// talk.
    pub fn voice_at(&self, ear: &str, owner: &str, at: Duration, sounds: bool) -> bool {
        self.talk(ear, owner).inspect(|talk| talk.port.voice_at(at, sounds)).is_some()
    }

    /// How many phone talks go on.
    pub fn open_talks(&self) -> usize {
        locked(&self.talks).len()
    }

    fn talk(&self, ear: &str, owner: &str) -> Option<Arc<Talk>> {
        locked(&self.talks).get(ear).filter(|talk| talk.person == owner).cloned()
    }

    /// A `talk.moved` event: the person's talk went from one device to another.
    fn moved(&self, person: &str, from: &str, to: &str) {
        let Some(course) = self.course.get() else { return };
        course(
            course::Event::new(course::NONE, kinds::TALK_MOVED, course::person(person), How::Seen)
                .data(json!({ "from": from, "to": to })),
        );
    }

    /// A phone's talk opens over this sound: its events as they come, one JSON a line. Refused (409) when the hub
    /// takes no phone talk, the channel cannot stand, or nobody hears: neither «Слух» nor a live model.
    pub fn open(self: &Arc<Self>, open: Open, body: Body) -> Result<Response, String> {
        let build = self.build.get().ok_or_else(|| crate::tr!(services::live_talk_is_off))?;
        let ear = format!("e-{}", crate::utils::ids::random_hex(6));
        let (out, events) = mpsc::unbounded_channel::<Value>();
        let _ = out.send(json!({ "ear": ear }));
        let port = Arc::new(PhonePort::new(out.clone(), open.own.echo, open.voice));
        let deps = build(PhoneAt {
            device: open.device.clone(),
            person: open.person.clone(),
            own: open.own,
            port: port.clone(),
        })?;
        if !deps.hear.ready() && !(open.part.is_none() && deps.takes_live(open.own.aloud)) {
            return Err(crate::tr!(services::hearing_is_off));
        }
        let channel = VoiceChannel::start(deps);
        let views = channel.follow();
        channel.set_person(&open.person.0, &open.person.1);
        let talk = Arc::new(Talk {
            person: open.person.0.clone(),
            device: open.device.clone(),
            channel: channel.clone(),
            port: port.clone(),
            end: CancellationToken::new(),
            why: Mutex::new(None),
            opened: std::time::Instant::now(),
        });
        // One talk per person: their other phone's talk and the computer's fall silent (decision 1). The talk moves
        // whole: a session with «Управление экраном» goes on with it on the phone (the owner's check 58 of 18.12: the
        // phone's talk went to the chat while the screen's work went on).
        let mut part = open.part;
        let others: Vec<Arc<Talk>> =
            locked(&self.talks).values().filter(|other| other.person == talk.person).cloned().collect();
        for other in others {
            part = part.or_else(|| carried(other.channel.view().session.as_deref()));
            self.moved(&talk.person, &other.device, &talk.device);
            other.end(why::MOVED);
        }
        if let Some(computer) = self.computer.get().and_then(|computer| computer()) {
            let theirs = computer.person().is_none_or(|person| person == talk.person);
            let view = computer.view();
            if theirs && (view.state != State::Quiet || view.session.is_some()) {
                part = part.or_else(|| carried(view.session.as_deref()));
                self.moved(&talk.person, DEVICE, &talk.device);
                computer.moved();
            }
        }
        locked(&self.talks).insert(ear.clone(), talk.clone());
        tracing::info!(target: "talk", "a phone's talk opens on {} ({part:?})", talk.device);
        channel.session(part.unwrap_or(TALK));
        tokio::spawn(hear(body, open.format, port, talk.clone()));
        let talks = self.clone();
        tokio::spawn(async move {
            follow(&talk, views, &out).await;
            let why = locked(&talk.why).unwrap_or(why::PHONE);
            tracing::info!(target: "talk", "the phone's talk on {} is over: {why}", talk.device);
            // Nothing of the port's after `end`: the channel's stop would say `hush` to a talk that is over.
            talk.port.close();
            if why != why::PHONE {
                let _ = out.send(json!({ "end": why }));
            }
            talk.channel.shutdown();
            talk.port.hush();
            locked(&talks.talks).remove(&ear);
        });
        let lines =
            UnboundedReceiverStream::new(events).map(|event| Ok::<_, Infallible>(Bytes::from(format!("{event}\n"))));
        let mut response = (StatusCode::OK, Body::from_stream(lines)).into_response();
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/x-ndjson; charset=utf-8"));
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
        headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
        Ok(response)
    }
}

/// The body is the phone's microphone: its samples go to the channel's capture until it ends, breaks or the talk does.
async fn hear(body: Body, format: Format, port: Arc<PhonePort>, talk: Arc<Talk>) {
    let mut sound = match Sound::new(format) {
        Ok(sound) => sound,
        Err(error) => {
            tracing::warn!(target: "talk", "the phone's sound cannot be read: {error}");
            return talk.end(why::PHONE);
        }
    };
    let mut body = body.into_data_stream();
    loop {
        tokio::select! {
            _ = talk.end.cancelled() => return,
            _ = tokio::time::sleep(SOUND_GONE) => {
                tracing::info!(target: "talk", "the phone's talk on {}: no sound for {} s, the phone is gone",
                    talk.device, SOUND_GONE.as_secs());
                return talk.end(why::PHONE);
            }
            piece = body.next() => match piece {
                Some(Ok(bytes)) => match sound.samples(&bytes) {
                    Ok(samples) => port.heard(&samples),
                    Err(error) => {
                        tracing::warn!(target: "talk", "the phone's sound broke: {error}");
                        return talk.end(why::PHONE);
                    }
                },
                // The body's end, a broken line, `up-cancel`: the phone ended the talk.
                Some(Err(_)) | None => return talk.end(why::PHONE),
            },
        }
    }
}

/// What is seen of the channel goes down as events, until the talk ends: by the phone, by the hub (`end`), or with
/// its session (its quiet, «хватит»).
async fn follow(talk: &Talk, mut views: mpsc::UnboundedReceiver<View>, out: &mpsc::UnboundedSender<Value>) {
    let mut last = View::default();
    let mut session_seen = false;
    let wait = tokio::time::sleep(SESSION_WAIT);
    tokio::pin!(wait);
    loop {
        tokio::select! {
            _ = talk.end.cancelled() => return,
            _ = &mut wait, if !session_seen => {
                tracing::info!(target: "talk", "the phone's talk on {} never began to listen", talk.device);
                return talk.end(why::OFF);
            }
            now = views.recv() => {
                let Some(now) = now else { return talk.end(why::OFF) };
                for event in seen(&last, &now) {
                    let _ = out.send(event);
                }
                session_seen |= now.session.is_some();
                if session_seen && now.session.is_none() {
                    let why = match now.over.as_deref() {
                        Some("moved") => why::MOVED,
                        Some("quiet") => "quiet",
                        // `phrase`: in words, «сбрось звонок».
                        Some("closing") | Some("stop") | Some("button") | Some("phrase") => why::STOPPED,
                        Some("long") => why::LONG,
                        _ => why::OFF,
                    };
                    return talk.end(why);
                }
                last = now;
            }
        }
    }
}

/// The events a change of the view gives the phone.
pub(crate) fn seen(last: &View, now: &View) -> Vec<Value> {
    let mut events = Vec::new();
    if now.state != last.state || now.why != last.why {
        let mut state = json!({ "state": now.state.as_str() });
        if let Some(why) = now.why.as_deref().filter(|_| now.state == State::Window) {
            state["why"] = why.into();
        }
        events.push(state);
    }
    if now.live != last.live {
        let live = now.live.as_ref().map(|title| json!({ "service": now.live_by, "title": title }));
        events.push(json!({ "live": live }));
    }
    let fresh = |now: &Option<String>, last: &Option<String>| now.clone().filter(|text| Some(text) != last.as_ref());
    let (said, phrase) = (fresh(&now.said, &last.said), fresh(&now.phrase, &last.phrase));
    if let Some(heard) = fresh(&now.heard, &last.heard) {
        events.push(json!({ "partial": heard }));
    } else if now.live.is_some() && last.heard.is_some() && now.heard.is_none() && said.is_none() && phrase.is_none() {
        // A live model hears all that is said in the room: these words came to nothing.
        events.push(json!({ "partial": "" }));
    }
    if let Some(said) = said {
        events.push(json!({ "said": said }));
    }
    if let Some(phrase) = phrase {
        events.push(json!({ "phrase": phrase }));
    }
    if let Some(went) = fresh(&now.went, &last.went) {
        events.push(json!({ "went": went }));
    }
    if let Some(shown) = fresh(&now.shown, &last.shown) {
        // The lines shown and not said grow by a line at a time: only the new one goes.
        let line = match last.shown.as_deref() {
            Some(before) if shown.starts_with(before) => shown[before.len()..].trim().to_string(),
            _ => shown,
        };
        if !line.is_empty() {
            events.push(json!({ "line": line, "aloud": false }));
        }
    }
    if let Some(saying) = fresh(&now.saying, &last.saying) {
        events.push(json!({ "line": saying, "aloud": true }));
    }
    if let Some(note) = fresh(&now.note, &last.note) {
        events.push(json!({ "note": note }));
    }
    if let Some(problem) = now.problem.as_ref().filter(|_| now.problem != last.problem) {
        let mut problem = json!({ "problem": problem });
        if let Some(why) = now.problem_why.as_deref() {
            problem["why"] = why.into();
        }
        events.push(problem);
    }
    events
}

/// A sound that went down to the phone and is not told played yet.
struct Waiting {
    /// Which sound it is; its id is another one each time it goes down.
    key: u64,
    id: String,
    long: Duration,
    wav: Arc<Vec<u8>>,
    done: Option<oneshot::Sender<bool>>,
    /// Since when the phone may play it: nothing stands before it.
    first: Option<Instant>,
    fetched: Option<Instant>,
}

/// The sounds the phone has, in the order it plays them: one after another.
#[derive(Default)]
struct Line {
    waiting: VecDeque<Waiting>,
    /// How many ids were given.
    ids: u64,
}

impl Line {
    fn id(&mut self) -> String {
        self.ids += 1;
        format!("p-{}", self.ids)
    }

    /// A sound at the end of the line: its key and its `play` event.
    fn add(&mut self, wav: Vec<u8>, long: Duration, done: oneshot::Sender<bool>) -> (u64, Value) {
        let id = self.id();
        let key = self.ids;
        let first = self.waiting.is_empty().then(Instant::now);
        let waiting = Waiting { key, id, long, wav: Arc::new(wav), done: Some(done), first, fetched: None };
        let event = waiting.event();
        self.waiting.push_back(waiting);
        (key, event)
    }

    fn take(&mut self, this: impl Fn(&Waiting) -> bool) -> Option<Waiting> {
        let taken = self.waiting.iter().position(this).and_then(|at| self.waiting.remove(at));
        self.begin();
        taken
    }

    /// What stands first now may play.
    fn begin(&mut self) {
        if let Some(first) = self.waiting.front_mut() {
            first.first.get_or_insert_with(Instant::now);
        }
    }

    /// When a sound that stands first has to be taken as stuck. None: something stands before it, or it is gone.
    fn stuck_at(&self, key: u64) -> Option<Instant> {
        let sound = self.waiting.front().filter(|sound| sound.key == key)?;
        let first = sound.first?;
        Some(match sound.fetched {
            Some(fetched) => fetched.max(first) + sound.long + STUCK,
            // A slow network: the phone may still be fetching it.
            None => first + sound.long + PLAY_MARGIN,
        })
    }

    /// The first sound is given up. The phone drops all it has at a `hush`, so the rest go down again, each by a new id:
    /// what it tells of the old ones is of nothing.
    fn give_up(&mut self) -> Vec<Value> {
        self.waiting.pop_front();
        let mut rest = std::mem::take(&mut self.waiting);
        let mut events = vec![json!({ "hush": true })];
        for sound in &mut rest {
            sound.id = self.id();
            sound.fetched = None;
            events.push(sound.event());
        }
        self.waiting = rest;
        self.begin();
        events
    }
}

impl Waiting {
    fn event(&self) -> Value {
        json!({ "play": { "id": self.id, "ms": self.long.as_millis() as u64 } })
    }
}

/// A live model's voice on its way down.
struct Running {
    /// Its Opus packets; None: plain samples.
    encoder: Option<OpusPcmEncoder>,
    /// How much of the call's voice has gone down.
    sent: Duration,
}

impl Running {
    fn new(format: Format) -> anyhow::Result<Running> {
        let encoder = match format {
            Format::Opus => Some(OpusPcmEncoder::new(EncodeRate::Voice)?),
            Format::Pcm => None,
        };
        Ok(Running { encoder, sent: Duration::ZERO })
    }

    /// The next of the voice as events. An end that is no whole packet waits for more.
    fn events(&mut self, samples: &[i16]) -> Vec<Value> {
        let pieces: Vec<(Duration, Vec<u8>)> = match self.encoder.as_mut().map(|encoder| encoder.encode(samples)) {
            Some(Ok(packets)) => {
                packets.chunks(PACKETS).map(|some| (PACKET * some.len() as u32, opus_frames::frame(some))).collect()
            }
            Some(Err(error)) => {
                tracing::warn!(target: "talk", "a piece of the live voice does not go to the phone: {error:#}");
                Vec::new()
            }
            None => {
                let bytes = |some: &[i16]| some.iter().flat_map(|sample| sample.to_le_bytes()).collect();
                let long = |some: &[i16]| Duration::from_secs(some.len() as u64) / VOICE_RATE;
                samples.chunks(SAMPLES).map(|some| (long(some), bytes(some))).collect()
            }
        };
        let mut events = Vec::with_capacity(pieces.len());
        for (long, sound) in pieces {
            let at = self.sent.as_millis() as u64;
            events.push(json!({ "voice": { "at": at, "sound": STANDARD.encode(sound) } }));
            self.sent += long;
        }
        events
    }
}

/// Where that voice is on the phone, by its last word.
#[derive(Debug, Clone, Copy)]
struct Place {
    at: Duration,
    told: Instant,
    sounds: bool,
    /// Up to here it was dropped by a hush: that never sounds, whatever the phone told before it heard of the hush.
    dropped: Duration,
}

impl Place {
    fn now(&self) -> Duration {
        self.at + if self.sounds { self.told.elapsed() } else { Duration::ZERO }
    }
}

/// The live voice, sent at `sent`, has sounded up to here. False: it was cut before that, or the phone has told nothing
/// more of it and it could have ended long ago.
async fn sounded(end: Duration, sent: Instant, mut place: watch::Receiver<Place>) -> bool {
    loop {
        let last = *place.borrow_and_update();
        if last.dropped >= end {
            return false;
        }
        let left = end.saturating_sub(last.at);
        let silent = !last.sounds && last.told >= sent;
        if left.is_zero() || silent && left <= NEAR {
            return true;
        }
        let over = match last.sounds {
            true => last.told + left,
            false => last.told.max(sent) + left + PLAY_MARGIN,
        };
        tokio::select! {
            _ = tokio::time::sleep_until(over) => return last.sounds,
            told = place.changed() => if told.is_err() {
                return false;
            },
        }
    }
}

/// The phone's sound as the channel's port.
pub struct PhonePort {
    down: Arc<Down>,
    echo: bool,
    capture: Mutex<Option<mpsc::UnboundedSender<Vec<i16>>>>,
    /// The samples of a frame not yet whole.
    rest: Mutex<Vec<i16>>,
}

/// What goes down to the phone, and what is known of it there.
struct Down {
    out: mpsc::UnboundedSender<Value>,
    /// The live voice, when the app plays one.
    running: Option<Mutex<Running>>,
    place: watch::Sender<Place>,
    line: Mutex<Line>,
    /// The talk is over: nothing more goes down.
    closed: AtomicBool,
}

impl Down {
    /// An event for the phone, while the talk is on.
    fn send(&self, event: Value) {
        if !self.closed.load(Ordering::SeqCst) {
            let _ = self.out.send(event);
        }
    }

    /// How much of the live voice nobody has heard yet. None: the app plays none.
    fn unheard(&self) -> Option<Duration> {
        let sent = locked(self.running.as_ref()?).sent;
        Some(sent.saturating_sub(self.place.borrow().now()))
    }

    /// A sound goes down; what the phone says of its end comes by the receiver.
    fn give(&self, samples: &[i16], rate: u32) -> (u64, Duration, oneshot::Receiver<bool>) {
        let long = Duration::from_millis(samples.len() as u64 * 1000 / u64::from(rate));
        let (done, played) = oneshot::channel();
        // In the line's own order: another sound may be going down at the same time.
        let mut line = locked(&self.line);
        let (key, event) = line.add(encode_wav(samples, rate), long, done);
        self.send(event);
        (key, long, played)
    }

    /// A short sound came to be stuck on the phone, or it is told played, or it is over with the talk.
    async fn unstuck(&self, key: u64) {
        loop {
            let at = locked(&self.line).stuck_at(key);
            match at {
                Some(at) if at > Instant::now() => tokio::time::sleep_until(at).await,
                Some(_) => break,
                None => tokio::time::sleep(STUCK).await,
            }
        }
        // A hush drops a live voice too, and that one is not kept to go down again.
        if self.unheard().is_some_and(|unheard| !unheard.is_zero()) {
            return;
        }
        let mut line = locked(&self.line);
        if line.stuck_at(key).is_some() {
            let again = line.give_up();
            tracing::warn!(target: "talk", "a short sound is stuck on the phone: it is dropped, {} sent again",
                again.len() - 1);
            again.into_iter().for_each(|event| self.send(event));
        }
    }
}

impl PhonePort {
    pub fn new(out: mpsc::UnboundedSender<Value>, echo: bool, voice: Option<Format>) -> PhonePort {
        let running = voice.and_then(|format| {
            let failed =
                |error: &anyhow::Error| tracing::warn!(target: "talk", "no live voice for the phone: {error:#}");
            Running::new(format).inspect_err(failed).ok()
        });
        let place = Place { at: Duration::ZERO, told: Instant::now(), sounds: false, dropped: Duration::ZERO };
        let down = Down {
            out,
            running: running.map(Mutex::new),
            place: watch::channel(place).0,
            line: Mutex::default(),
            closed: AtomicBool::new(false),
        };
        PhonePort { down: Arc::new(down), echo, capture: Mutex::new(None), rest: Mutex::new(Vec::new()) }
    }

    fn close(&self) {
        self.down.closed.store(true, Ordering::SeqCst);
    }

    /// The phone's microphone brought these samples: in frames of 20 ms to the capture, when it is on.
    pub fn heard(&self, samples: &[i16]) {
        let capture = locked(&self.capture).clone();
        let mut rest = locked(&self.rest);
        let Some(capture) = capture else {
            rest.clear();
            return;
        };
        rest.extend_from_slice(samples);
        let whole = rest.len() / FRAME * FRAME;
        for frame in rest.drain(..whole).collect::<Vec<_>>().chunks(FRAME) {
            if capture.send(frame.to_vec()).is_err() {
                return;
            }
        }
    }

    /// A sound waiting to be played, as WAV.
    pub(crate) fn fetch(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let mut line = locked(&self.down.line);
        let sound = line.waiting.iter_mut().find(|sound| sound.id == id)?;
        sound.fetched.get_or_insert_with(Instant::now);
        Some(sound.wav.clone())
    }

    pub(crate) fn played(&self, id: &str, end: bool) -> bool {
        let taken = locked(&self.down.line).take(|sound| sound.id == id);
        let Some(mut sound) = taken else { return false };
        if let Some(done) = sound.done.take() {
            let _ = done.send(end);
        }
        true
    }

    /// The live voice begins to sound on the phone at this place of it, or has fallen silent there.
    pub(crate) fn voice_at(&self, at: Duration, sounds: bool) {
        let Some(running) = self.down.running.as_ref() else { return };
        let at = at.min(locked(running).sent);
        self.down.place.send_modify(|place| {
            // Of what a hush has dropped since: it came before the phone heard of the hush.
            if at >= place.dropped {
                (place.at, place.told, place.sounds) = (at, Instant::now(), sounds);
            }
        });
    }

    /// Every sound waiting is dropped as cut, and the live voice with them.
    fn hush(&self) {
        if let Some(running) = self.down.running.as_ref() {
            let mut running = locked(running);
            let sent = running.sent;
            if let Some(encoder) = running.encoder.as_mut() {
                encoder.forget();
            }
            self.down.place.send_modify(|place| {
                *place = Place { at: sent, told: Instant::now(), sounds: false, dropped: sent };
            });
        }
        for mut sound in std::mem::take(&mut locked(&self.down.line).waiting) {
            if let Some(done) = sound.done.take() {
                let _ = done.send(false);
            }
        }
    }
}

impl AudioPort for PhonePort {
    fn start_capture(&self, _voice: bool) -> Result<Frames, String> {
        let (frames_by, frames) = mpsc::unbounded_channel();
        *locked(&self.capture) = Some(frames_by);
        Ok(frames)
    }

    fn stop_capture(&self) {
        *locked(&self.capture) = None;
    }

    fn play(&self, samples: Vec<i16>, rate: u32) -> BoxFuture<'static, bool> {
        if samples.is_empty() || rate == 0 {
            return async { true }.boxed();
        }
        let (key, long, played) = self.down.give(&samples, rate);
        let down = self.down.clone();
        async move {
            match tokio::time::timeout(long + PLAY_MARGIN, played).await {
                Ok(Ok(end)) => end,
                // Dropped: the talk ended.
                Ok(Err(_)) => false,
                // The phone never told it: it counts as played.
                Err(_) => {
                    locked(&down.line).take(|sound| sound.key == key);
                    true
                }
            }
        }
        .boxed()
    }

    fn tone(&self, samples: Vec<i16>, rate: u32) -> BoxFuture<'static, bool> {
        if samples.is_empty() || rate == 0 {
            return async { true }.boxed();
        }
        let (key, _, played) = self.down.give(&samples, rate);
        let down = self.down.clone();
        async move {
            tokio::select! {
                told = played => return told.unwrap_or(false),
                _ = down.unstuck(key) => {}
                _ = tokio::time::sleep(TONE_WAIT) => {}
            }
            locked(&down.line).take(|sound| sound.key == key);
            false
        }
        .boxed()
    }

    fn play_on(&self, samples: Vec<i16>, rate: u32) -> BoxFuture<'static, bool> {
        let Some(running) = self.down.running.as_ref().filter(|_| rate == VOICE_RATE) else {
            return self.play(samples, rate);
        };
        let mut running = locked(running);
        let before = running.sent;
        let events = running.events(&samples);
        if events.is_empty() {
            return async { true }.boxed();
        }
        // All of what came before has sounded, and the phone's word of it is still on the way: this begins now, not then.
        self.down.place.send_if_modified(|place| {
            let dry = place.sounds && place.now() >= before;
            if dry {
                (place.at, place.told) = (before, Instant::now());
            }
            dry
        });
        for event in events {
            self.down.send(event);
        }
        sounded(running.sent, Instant::now(), self.down.place.subscribe()).boxed()
    }

    fn plays_on(&self) -> bool {
        self.down.running.is_some()
    }

    /// The phone gathers the pieces itself.
    fn gathers(&self) -> Duration {
        Duration::ZERO
    }

    fn unheard(&self) -> Option<Duration> {
        self.down.unheard()
    }

    /// An app that plays a running voice drops all that comes until this word: it left before the press was known here.
    fn pressed(&self) {
        if self.down.running.is_some() {
            self.down.send(json!({ "hush": true }));
        }
    }

    fn pause(&self) {
        self.down.send(json!({ "pause": true }));
    }

    fn resume(&self) {
        self.down.send(json!({ "resume": true }));
    }

    fn stop_playing(&self) {
        self.down.send(json!({ "hush": true }));
        self.hush();
    }

    fn play_grace(&self) -> Duration {
        PLAY_MARGIN
    }

    fn echo(&self) -> Echo {
        if self.echo {
            Echo::System
        } else {
            Echo::Nobody
        }
    }

    /// A call on the phone takes its microphone, and the app ends the talk itself.
    fn mic_busy(&self) -> bool {
        false
    }

    fn access(&self) -> Access {
        Access::Granted
    }

    fn notify(&self, title: &str, body: &str) {
        self.down.send(json!({ "notice": { "title": title, "body": body } }));
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
