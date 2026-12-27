//! A phone's ear of the talk (docs/plans/phone-ear.md, stage 2; the phone's contract: docs/plans/phone-ear-talk-note.md).
//! The phone streams its microphone up for the whole talk, one long `up` request (`listen/live?mode=talk`), and the
//! hub runs a voice channel of the phone's own on it: the same ear, «Слух», «Чутьё», Thinking, works and screen as the
//! computer's, so stage А of docs/plans/continuous-talk.md works on the phone with nothing written again in the app.
//!
//! - **The port** (`PhonePort`) is the phone's sound: the body's samples are its capture; what the channel plays
//!   becomes a `play` event, its WAV fetched by id, and the play ends when the phone says `played`; pause, resume,
//!   hush and notifications are events too.
//! - **What is seen** of the channel (its `View`) goes down as events: the state, the words so far, the phrase, where
//!   it went, the answer's lines, the ear's own notes and problems.
//! - **The talk is a session** of the channel's own (`TALK`), or of «Управление экраном» (`part=touch`): it listens
//!   again after each answer and ends after its quiet, by «хватит», or when the phone ends the body.
//! - **The talk moves** (the owner's decision 1): a person's phone talk opening silences their talk on the computer
//!   and on their other phones; the computer's key, word or session's button ends their phone talks (`took_on_computer`).
//!   A work's «Готово» goes where the person talks now (`talking_on`).

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_util::sync::CancellationToken;

use super::listen_live::{Format, Sound};
use super::{Deps, Own, State, View, VoiceChannel, DEVICE, TALK};
use crate::course::{self, kinds, How};
use crate::ear::port::{Access, AudioPort, Echo, Frames};
use crate::speech::audio::pcm::encode_wav;

/// A sound the phone does not tell played counts as played this long after its own length.
const PLAY_MARGIN: Duration = Duration::from_secs(10);
/// A talk whose session has not begun this long after it opened ends: the channel could not listen.
const SESSION_WAIT: Duration = Duration::from_secs(5);
/// The phone sends its sound all the time, silence too, about every 100 ms: this long without a byte, it is gone — a
/// line that broke without a word, a half-open connection (the phone session's note of 18.12).
const SOUND_GONE: Duration = Duration::from_secs(10);
/// The capture's frames: 20 ms at 16 kHz, as the computer's port gives them.
const FRAME: usize = 320;

/// Why a talk ended, as its last event says it (`{"end": …}`). `phone`: the phone ended it, nothing is said.
pub mod why {
    pub const PHONE: &str = "phone";
    pub const STOPPED: &str = "stopped";
    pub const MOVED: &str = "moved";
    pub const OFF: &str = "off";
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
    /// takes no phone talk or the channel cannot stand.
    pub fn open(self: &Arc<Self>, open: Open, body: Body) -> Result<Response, String> {
        let build = self.build.get().ok_or_else(|| crate::tr!(services::live_talk_is_off))?;
        let ear = format!("e-{}", crate::utils::ids::random_hex(6));
        let (out, events) = mpsc::unbounded_channel::<Value>();
        let _ = out.send(json!({ "ear": ear }));
        let port = Arc::new(PhonePort::new(out.clone(), open.own.echo));
        let deps = build(PhoneAt {
            device: open.device.clone(),
            person: open.person.clone(),
            own: open.own,
            port: port.clone(),
        })?;
        let channel = VoiceChannel::start(deps);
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
            follow(&talk, &out).await;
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
async fn follow(talk: &Talk, out: &mpsc::UnboundedSender<Value>) {
    let mut view = talk.channel.watch();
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
            changed = view.changed() => {
                if changed.is_err() {
                    return talk.end(why::OFF);
                }
                let now = view.borrow_and_update().clone();
                for event in seen(&last, &now) {
                    let _ = out.send(event);
                }
                session_seen |= now.session.is_some();
                if session_seen && now.session.is_none() {
                    let why = match now.over.as_deref() {
                        Some("moved") => why::MOVED,
                        Some("quiet") => "quiet",
                        Some("closing") | Some("stop") | Some("button") => why::STOPPED,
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
    let fresh = |now: &Option<String>, last: &Option<String>| now.clone().filter(|text| Some(text) != last.as_ref());
    if let Some(heard) = fresh(&now.heard, &last.heard) {
        events.push(json!({ "partial": heard }));
    }
    if let Some(phrase) = fresh(&now.phrase, &last.phrase) {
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
    if let Some(problem) = now.problem.clone() {
        events.push(json!({ "problem": problem }));
    }
    events
}

/// A sound waiting to be played on the phone.
struct Waiting {
    wav: Arc<Vec<u8>>,
    done: Option<oneshot::Sender<bool>>,
}

/// The phone's sound as the channel's port.
pub struct PhonePort {
    out: mpsc::UnboundedSender<Value>,
    echo: bool,
    capture: Mutex<Option<mpsc::UnboundedSender<Vec<i16>>>>,
    /// The samples of a frame not yet whole.
    rest: Mutex<Vec<i16>>,
    sounds: Arc<Mutex<HashMap<String, Waiting>>>,
    next: AtomicU64,
    /// The talk is over: nothing more goes down.
    closed: std::sync::atomic::AtomicBool,
}

impl PhonePort {
    pub fn new(out: mpsc::UnboundedSender<Value>, echo: bool) -> PhonePort {
        PhonePort {
            out,
            echo,
            capture: Mutex::new(None),
            rest: Mutex::new(Vec::new()),
            sounds: Arc::default(),
            next: AtomicU64::new(0),
            closed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// An event for the phone, while the talk is on.
    fn send(&self, event: Value) {
        if !self.closed.load(Ordering::SeqCst) {
            let _ = self.out.send(event);
        }
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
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
        locked(&self.sounds).get(id).map(|waiting| waiting.wav.clone())
    }

    fn played(&self, id: &str, end: bool) -> bool {
        let Some(mut waiting) = locked(&self.sounds).remove(id) else { return false };
        if let Some(done) = waiting.done.take() {
            let _ = done.send(end);
        }
        true
    }

    /// Every sound waiting is dropped as cut.
    fn hush(&self) {
        for (_, mut waiting) in locked(&self.sounds).drain() {
            if let Some(done) = waiting.done.take() {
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
        let id = format!("p-{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let ms = samples.len() as u64 * 1000 / u64::from(rate);
        let (done, played) = oneshot::channel();
        let wav = Arc::new(encode_wav(&samples, rate));
        locked(&self.sounds).insert(id.clone(), Waiting { wav, done: Some(done) });
        self.send(json!({ "play": { "id": id, "ms": ms } }));
        let sounds = self.sounds.clone();
        async move {
            match tokio::time::timeout(Duration::from_millis(ms) + PLAY_MARGIN, played).await {
                Ok(Ok(end)) => end,
                // Dropped: the talk ended.
                Ok(Err(_)) => false,
                // The phone never told it: it counts as played.
                Err(_) => {
                    locked(&sounds).remove(&id);
                    true
                }
            }
        }
        .boxed()
    }

    fn pause(&self) {
        self.send(json!({ "pause": true }));
    }

    fn resume(&self) {
        self.send(json!({ "resume": true }));
    }

    fn stop_playing(&self) {
        self.send(json!({ "hush": true }));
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
        self.send(json!({ "notice": { "title": title, "body": body } }));
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
