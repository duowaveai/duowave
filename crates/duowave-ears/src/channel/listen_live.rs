//! The phone's live ear, stage 1: words while one speaks, for dictation (docs/plans/phone-ear.md, «Stage 1»;
//! docs/plans/self-host-phone-spec.md, 7.1). The phone streams its sound up as one long request, and the hub answers
//! with what it hears as it hears it.
//!
//! - `POST /api/v1/listen/live?mode=dictate&format=pcm|opus&echo=0|1` — the body is the sound as it is recorded, in
//!   pieces of any size: `pcm` is 16 kHz mono 16-bit little-endian; `opus` is 20 ms Opus packets of 16 kHz mono, each
//!   after its length in 2 bytes big-endian (`duowave-voice`'s codec decodes them). The right is `listen`'s
//!   (`station.say`). The answer is `application/x-ndjson`, one event a line:
//!   - `{"ear":"e-…"}` first: the ear's id, for `DELETE`;
//!   - `{"partial":"…"}`: the words so far, each replacing the one before;
//!   - `{"silence":true}`: the hub ended the thought itself (its pause, a short word, the two minutes, nobody spoke):
//!     the phone stops recording;
//!   - `{"text":"…","heard":"home"|"cloud","model"?:"…","final":true}`: the thought, as `POST /api/v1/listen` gives it.
//!     The stream ends after it.
//!   - `{"error":"…"}`: «Слух» did not answer, or the sound does not read. The stream ends after it, with no `final`.
//! - `DELETE /api/v1/listen/live/{ear}` — the person's ✕: the ear stops, nothing is kept, no `final`. The stream's own
//!   end before `final` (the phone's `up-cancel`, a broken line) is the same. The body's plain end (its end piece) is
//!   the phone's «готово»: what was heard so far is read and comes as `final`.
//!
//! The ear is the computer's (endpoint.rs) on the sound's own time: a piece cut at a 0.4 s pause or at its 14th second,
//! each read once by «Слух» in order and judged by «Чутьё»; the thought's ceiling is two minutes. With «Слух» at home
//! the open piece is read again each time it grows by half a second, so words come nearly one by one; one ear of the hub
//! at a time does it (the first that needs it, until it closes), the others get whole pieces. A cloud «Слух» hears the
//! open piece while it is said when it has a line (`Hear::line`), else it reads only whole pieces: the same sound is not
//! paid for twice.
//!
//! Nothing goes to Thinking, nothing is written: the text goes into the phone's field. No course events (the plan's
//! «The event log»: dictation decides nothing).

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_util::sync::CancellationToken;

use super::endpoint::{Ending, Endpoint, Step, RATE, START_WAIT_MS};
use super::phone::{self, PhoneTalks};
use super::{words_of, Hear, HomeHearing, Own, Recognized};
use crate::core::identity::permissions::STATION_SAY;
use crate::locale;
use crate::platform::http::{ok, ApiError, ApiResult, Caller, Uses};
use crate::sense;
use crate::speech::audio::opus::Decoder;
use crate::speech::audio::opus_frames::LengthPrefixed;
use crate::speech::line::{self, Coming, Line};
use crate::speech::SpeechService;

/// Dictation's thought at most this long from its first speech.
pub const DICTATION_MAX_MS: u64 = 120_000;
/// The open piece is read again each time it grows by this much sound: half a second.
const REREAD_EVERY: usize = RATE as usize / 2;
/// A body that brings nothing this long ends the ear, as the phone's line gives a silent body up.
const BODY_SILENCE: Duration = Duration::from_secs(30);
/// However the sound trickles, the ear ends this long after it opened: the ceiling, the start and a margin. What was
/// said is read then; «Слух» that has not answered this much later ends the ear with an error.
const WALL_MAX: Duration = Duration::from_secs(180);
const LAST_READ: Duration = Duration::from_secs(60);
/// One Opus packet's samples: 20 ms. A lost packet (an empty one) is this much silence.
const PACKET: usize = RATE as usize / 50;

crate::route_needs!(Arc<SpeechService>, Arc<PhoneTalks>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/listen/live", post(live).layer(DefaultBodyLimit::disable()))
        .route("/api/v1/listen/live/{ear}", delete(cancel))
        .route("/api/v1/listen/live/{ear}/play/{id}", get(play))
        .route("/api/v1/listen/live/{ear}/played", post(played))
        .route("/api/v1/listen/live/{ear}/press", post(press))
        .route("/api/v1/listen/live/{ear}/voice", post(voice))
}

/// The ear's query: `mode=dictate|talk`, `format=pcm|opus`, `echo=0|1` (the phone cancels its own speaker: the person
/// may speak over the answer), and for a talk (stage 2, docs/plans/phone-ear-talk-note.md) `aloud=0|1` (the phone's
/// «Читать ответы вслух»), `part=touch` (the talk is with «Управление экраном») and `voice=pcm|opus` (the app plays a
/// voice that comes piece by piece: docs/plans/phone-live-voice.md).
#[derive(Debug, Default, Deserialize)]
pub struct LiveQuery {
    pub mode: Option<String>,
    pub format: Option<String>,
    pub echo: Option<String>,
    pub aloud: Option<String>,
    pub part: Option<String>,
    pub voice: Option<String>,
}

/// How the sound comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Pcm,
    Opus,
}

impl Format {
    fn of(word: Option<&str>) -> Option<Format> {
        match word? {
            "pcm" => Some(Format::Pcm),
            "opus" => Some(Format::Opus),
            _ => None,
        }
    }
}

impl LiveQuery {
    /// The format of a dictation; a mode or a format it does not take is refused (400).
    pub fn dictation(&self) -> Result<Format, ApiError> {
        if self.mode.as_deref() != Some("dictate") {
            return Err(ApiError::bad_request(crate::tr!(services::live_mode_is_needed)));
        }
        self.format()
    }

    /// Whether this is a talk through the phone (`mode=talk`).
    pub fn talk(&self) -> bool {
        self.mode.as_deref() == Some("talk")
    }

    /// The talk's own settings: the phone's echo cancelling and «Читать ответы вслух» (on unless `aloud=0`).
    pub fn own(&self) -> Own {
        Own { aloud: self.aloud.as_deref() != Some("0"), echo: self.echo.as_deref() == Some("1") }
    }

    /// The talk's part: None — the talk's own; `touch` — «Управление экраном»; another is refused (400).
    pub fn talk_part(&self) -> Result<Option<&'static str>, ApiError> {
        match self.part.as_deref() {
            None | Some("") => Ok(None),
            Some(phone::TOUCH_PART) => Ok(Some(phone::TOUCH_PART)),
            Some(_) => Err(ApiError::bad_request(crate::tr!(services::live_part_is_touch))),
        }
    }

    pub fn format(&self) -> Result<Format, ApiError> {
        Format::of(self.format.as_deref())
            .ok_or_else(|| ApiError::bad_request(crate::tr!(services::live_format_is_needed)))
    }

    /// How the app wants a voice that comes piece by piece. None: it plays none, or wants it in a way this hub does not
    /// know, and gets whole sounds.
    pub fn voice(&self) -> Option<Format> {
        Format::of(self.voice.as_deref())
    }
}

/// The hub's live ears: each one's person and its ✕, and which of them reads its open piece again.
#[derive(Default)]
pub struct LiveEars {
    ears: Mutex<HashMap<String, Arc<OpenEar>>>,
    rereader: Mutex<Option<String>>,
}

struct OpenEar {
    owner: String,
    cancel: CancellationToken,
}

impl LiveEars {
    pub fn new() -> Arc<LiveEars> {
        Arc::new(LiveEars::default())
    }

    /// The hub's own: the routes', one per process.
    pub fn hub() -> Arc<LiveEars> {
        static HUB: OnceLock<Arc<LiveEars>> = OnceLock::new();
        HUB.get_or_init(LiveEars::new).clone()
    }

    fn open(self: &Arc<Self>, owner: &str) -> (String, CancellationToken) {
        let id = format!("e-{}", crate::utils::ids::random_hex(6));
        let cancel = CancellationToken::new();
        let ear = Arc::new(OpenEar { owner: owner.to_string(), cancel: cancel.clone() });
        locked(&self.ears).insert(id.clone(), ear);
        (id, cancel)
    }

    fn close(&self, id: &str) {
        locked(&self.ears).remove(id);
        let mut rereader = locked(&self.rereader);
        if rereader.as_deref() == Some(id) {
            *rereader = None;
        }
    }

    /// The person's ✕: true when their ear was open and is stopped now.
    pub fn cancel(&self, id: &str, owner: &str) -> bool {
        let ear = locked(&self.ears).get(id).filter(|ear| ear.owner == owner).cloned();
        ear.inspect(|ear| ear.cancel.cancel()).is_some()
    }

    /// How many ears are open.
    pub fn open_ears(&self) -> usize {
        locked(&self.ears).len()
    }

    /// Whether this ear reads its open piece again: it does already, or nobody does and it takes the turn.
    fn may_reread(&self, id: &str) -> bool {
        let mut rereader = locked(&self.rereader);
        match rereader.as_deref() {
            Some(holder) => holder == id,
            None => {
                *rereader = Some(id.to_string());
                true
            }
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The ear closes with its task, however it ends.
struct Closing {
    ears: Arc<LiveEars>,
    id: String,
}

impl Drop for Closing {
    fn drop(&mut self) {
        self.ears.close(&self.id);
    }
}

/// `POST /api/v1/listen/live`.
pub async fn live(
    Uses(speech): Uses<Arc<SpeechService>>,
    Uses(talks): Uses<Arc<PhoneTalks>>,
    caller: Caller,
    Query(query): Query<LiveQuery>,
    body: Body,
) -> Result<Response, ApiError> {
    let principal = caller.permitted(STATION_SAY)?.clone();
    let format = if query.talk() { query.format()? } else { query.dictation()? };
    let part = if query.talk() { query.talk_part()? } else { None };
    if !query.talk() {
        let hear: Arc<dyn Hear> = Arc::new(HomeHearing(speech));
        if !hear.ready() {
            return Err(ApiError::new(StatusCode::CONFLICT, crate::tr!(services::hearing_is_off)));
        }
        return Ok(open(LiveEars::hub(), hear, format, body, &principal.id));
    }
    // The talk through the phone (stage 2): the phone's own device, by its entry (a phone always comes over its line; a
    // request without one is the person's own, from the panel or a test).
    let device = format!("{}{}", crate::core::origin::PHONE_PREFIX, caller.own_entry().unwrap_or(&principal.id));
    let person = (principal.id.clone(), principal.name.clone());
    let open = phone::Open { device, person, own: query.own(), part, format, voice: query.voice() };
    talks.open(open, body).map_err(|refused| ApiError::new(StatusCode::CONFLICT, refused))
}

/// `DELETE /api/v1/listen/live/{ear}`: only the person whose ear it is. A dictation stops and keeps nothing; a talk
/// ends.
pub async fn cancel(Uses(talks): Uses<Arc<PhoneTalks>>, caller: Caller, Path(ear): Path<String>) -> ApiResult<Value> {
    let principal = caller.permitted(STATION_SAY)?;
    if !LiveEars::hub().cancel(&ear, &principal.id) && !talks.cancel(&ear, &principal.id) {
        return Err(ApiError::not_found(crate::tr!(services::live_ear_is_gone)));
    }
    Ok(ok(json!({ "cancelled": true })))
}

/// `GET /api/v1/listen/live/{ear}/play/{id}`: a sound of the talk, WAV, while it waits to be played.
pub async fn play(
    Uses(talks): Uses<Arc<PhoneTalks>>,
    caller: Caller,
    Path((ear, id)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let principal = caller.permitted(STATION_SAY)?;
    let wav = talks
        .sound(&ear, &principal.id, &id)
        .ok_or_else(|| ApiError::not_found(crate::tr!(services::live_sound_is_gone)))?;
    let mut response = (StatusCode::OK, Body::from(wav.as_ref().clone())).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// What the phone tells of a sound: played to its end, or cut.
#[derive(Debug, Deserialize)]
pub struct Played {
    pub id: String,
    pub end: bool,
}

/// `POST /api/v1/listen/live/{ear}/played` `{id, end}`.
pub async fn played(
    Uses(talks): Uses<Arc<PhoneTalks>>,
    caller: Caller,
    Path(ear): Path<String>,
    axum::Json(played): axum::Json<Played>,
) -> ApiResult<Value> {
    let principal = caller.permitted(STATION_SAY)?;
    if !talks.played(&ear, &principal.id, &played.id, played.end) {
        return Err(ApiError::not_found(crate::tr!(services::live_sound_is_gone)));
    }
    Ok(ok(json!({ "ok": true })))
}

/// `POST /api/v1/listen/live/{ear}/press`: the phone's talk button while the talk is on.
pub async fn press(Uses(talks): Uses<Arc<PhoneTalks>>, caller: Caller, Path(ear): Path<String>) -> ApiResult<Value> {
    let principal = caller.permitted(STATION_SAY)?;
    if !talks.press(&ear, &principal.id) {
        return Err(ApiError::not_found(crate::tr!(services::live_ear_is_gone)));
    }
    Ok(ok(json!({ "ok": true })))
}

/// Where a live model's voice is on the phone: it begins to sound at this place of it, in ms, or has fallen silent there.
#[derive(Debug, Deserialize)]
pub struct VoiceAt {
    pub at: u64,
    pub sounds: bool,
}

/// `POST /api/v1/listen/live/{ear}/voice` `{at, sounds}` (docs/plans/phone-live-voice.md, 1.4).
pub async fn voice(
    Uses(talks): Uses<Arc<PhoneTalks>>,
    caller: Caller,
    Path(ear): Path<String>,
    axum::Json(voice): axum::Json<VoiceAt>,
) -> ApiResult<Value> {
    let principal = caller.permitted(STATION_SAY)?;
    if !talks.voice_at(&ear, &principal.id, Duration::from_millis(voice.at), voice.sounds) {
        return Err(ApiError::not_found(crate::tr!(services::live_ear_is_gone)));
    }
    Ok(ok(json!({ "ok": true })))
}

/// An ear over this sound: its events as they come, one JSON a line.
pub fn open(ears: Arc<LiveEars>, hear: Arc<dyn Hear>, format: Format, body: Body, owner: &str) -> Response {
    let (id, cancel) = ears.open(owner);
    let (out, events) = mpsc::unbounded_channel::<Value>();
    let _ = out.send(json!({ "ear": id }));
    let closing = Closing { ears: ears.clone(), id: id.clone() };
    tokio::spawn(async move {
        let _closing = closing;
        Ear::new(ears, id, hear, format, out).run(body, cancel).await;
    });
    let lines =
        UnboundedReceiverStream::new(events).map(|event| Ok::<_, Infallible>(Bytes::from(format!("{event}\n"))));
    let mut response = (StatusCode::OK, Body::from_stream(lines)).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/x-ndjson; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

/// The body's bytes as samples.
pub(crate) enum Sound {
    /// A byte of a sample cut between two pieces waits for its other half.
    Pcm(Option<u8>),
    Opus(LengthPrefixed, Box<Decoder>),
}

impl Sound {
    pub(crate) fn new(format: Format) -> Result<Sound, String> {
        Ok(match format {
            Format::Pcm => Sound::Pcm(None),
            Format::Opus => {
                let decoder = Decoder::new(RATE, 1).map_err(|error| format!("Opus: {error}"))?;
                Sound::Opus(LengthPrefixed::new(), Box::new(decoder))
            }
        })
    }

    pub(crate) fn samples(&mut self, bytes: &[u8]) -> Result<Vec<i16>, String> {
        match self {
            Sound::Pcm(held) => {
                let mut joined = Vec::with_capacity(bytes.len() + 1);
                joined.extend(held.take());
                joined.extend_from_slice(bytes);
                let (pairs, rest) = joined.as_chunks::<2>();
                *held = rest.first().copied();
                Ok(pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect())
            }
            Sound::Opus(packets, decoder) => {
                let mut samples = Vec::new();
                for packet in packets.push(bytes).map_err(|error| error.to_string())? {
                    if packet.is_empty() {
                        samples.extend(std::iter::repeat_n(0, PACKET));
                        continue;
                    }
                    samples.extend(decoder.decode(&packet).map_err(|error| format!("Opus: {error}"))?);
                }
                Ok(samples)
            }
        }
    }
}

/// What a piece's reading brought: its number and the text, or why «Слух» did not answer.
type Read = (u32, Result<Recognized, String>);

/// A piece to read: its number, its sound, and its words when it was heard while it was said.
type Piece = (u32, Vec<i16>, Option<Coming>);

/// Pieces in, read once each, in order.
fn in_order(hear: Arc<dyn Hear>) -> (mpsc::UnboundedSender<Piece>, mpsc::UnboundedReceiver<Read>) {
    let (pieces, mut incoming) = mpsc::unbounded_channel::<Piece>();
    let (read_by, read) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some((n, pcm, coming)) = incoming.recv().await {
            let result = words_of(hear.as_ref(), pcm, coming).await;
            if read_by.send((n, result)).is_err() {
                return;
            }
        }
    });
    (pieces, read)
}

/// One dictation being heard.
struct Ear {
    ears: Arc<LiveEars>,
    id: String,
    hear: Arc<dyn Hear>,
    format: Format,
    out: mpsc::UnboundedSender<Value>,
    endpoint: Endpoint,
    /// Who hears the pieces while they are said, when «Слух» can.
    line: Option<Line>,
    pieces: Option<mpsc::UnboundedSender<Piece>>,
    /// The pieces' texts, in order.
    texts: Vec<String>,
    /// The open piece as last read again.
    open_text: String,
    said: String,
    over: bool,
    silence_said: bool,
    /// How long the open piece was when it was last read again.
    reread_len: usize,
}

impl Ear {
    fn new(
        ears: Arc<LiveEars>,
        id: String,
        hear: Arc<dyn Hear>,
        format: Format,
        out: mpsc::UnboundedSender<Value>,
    ) -> Ear {
        let mut endpoint = Endpoint::new(0, START_WAIT_MS);
        endpoint.ceiling(DICTATION_MAX_MS);
        Ear {
            ears,
            id,
            line: hear.line(),
            hear,
            format,
            out,
            endpoint,
            pieces: None,
            texts: Vec::new(),
            open_text: String::new(),
            said: String::new(),
            over: false,
            silence_said: false,
            reread_len: 0,
        }
    }

    async fn run(mut self, body: Body, cancel: CancellationToken) {
        let mut sound = match Sound::new(self.format) {
            Ok(sound) => sound,
            Err(error) => return self.fail(crate::tr!(services::live_sound_is_broken, error = error)),
        };
        let (pieces, mut read) = in_order(self.hear.clone());
        self.pieces = Some(pieces);
        let mut body = body.into_data_stream();
        let mut sound_ended = false;
        let mut last_sound = Instant::now();
        let wall = tokio::time::sleep(WALL_MAX);
        tokio::pin!(wall);
        let mut reread: Option<oneshot::Receiver<(u32, Option<String>)>> = None;
        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return,
                _ = self.out.closed() => return,
                Some((n, result)) = read.recv() => match result {
                    Ok(recognized) => self.read(n, recognized),
                    Err(error) => return self.fail(crate::tr!(services::hearing_did_not_answer, error = error)),
                },
                again = async { reread.as_mut().expect("a reading").await }, if reread.is_some() => {
                    reread = None;
                    if let Ok((n, Some(text))) = again {
                        if !self.over && n == self.endpoint.pieces() + 1 {
                            self.open_text = text.trim().to_string();
                            self.partial();
                        }
                    }
                }
                _ = line::changed(&mut self.line) => self.partial(),
                piece = body.next(), if !sound_ended => match piece {
                    Some(Ok(bytes)) => {
                        last_sound = Instant::now();
                        if self.over {
                            continue;
                        }
                        let samples = match sound.samples(&bytes) {
                            Ok(samples) => samples,
                            Err(error) => {
                                return self.fail(crate::tr!(services::live_sound_is_broken, error = error));
                            }
                        };
                        let steps = self.endpoint.push(&samples);
                        self.steps(steps);
                        if let (Some(line), Some(open)) = (self.line.as_mut(), self.endpoint.open_piece()) {
                            line.grows(open);
                        }
                        if reread.is_none() {
                            reread = self.read_again();
                        }
                    }
                    // The line broke: nothing is kept.
                    Some(Err(_)) => return,
                    // The phone's «готово»: what was said is read to its end.
                    None => {
                        sound_ended = true;
                        self.end_here();
                    }
                },
                // The sound stopped coming while the thought goes on: the line is gone. Once the thought is over,
                // the phone may stop sending before the last piece is read.
                _ = tokio::time::sleep_until(last_sound + BODY_SILENCE), if !sound_ended && !self.over => return,
                _ = &mut wall => {
                    if sound_ended && self.over {
                        let error = format!("no answer in {} s", LAST_READ.as_secs());
                        return self.fail(crate::tr!(services::hearing_did_not_answer, error = error));
                    }
                    sound_ended = true;
                    self.end_here();
                    wall.as_mut().reset(Instant::now() + LAST_READ);
                }
            }
            if self.over && self.endpoint.settled() {
                return self.finish();
            }
        }
    }

    /// The thought ends now, with what was said (the phone's end, the ear's own time up).
    fn end_here(&mut self) {
        if self.over {
            return;
        }
        self.over = true;
        if let Some(step) = self.endpoint.take_rest() {
            self.steps(vec![step]);
        }
    }

    fn steps(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Piece { n, pcm } => {
                    self.open_text.clear();
                    self.reread_len = 0;
                    let coming = self.line.as_mut().and_then(|line| line.ends(&pcm));
                    if let Some(pieces) = &self.pieces {
                        let _ = pieces.send((n, pcm, coming));
                    }
                }
                Step::Over(ending) => {
                    self.over = true;
                    if ending == Ending::Cap {
                        if let Some(step) = self.endpoint.take_rest() {
                            self.steps(vec![step]);
                        }
                    }
                    if !self.silence_said {
                        self.silence_said = true;
                        let _ = self.out.send(json!({ "silence": true }));
                    }
                }
                Step::Speech | Step::Level(_) => {}
            }
        }
    }

    /// A piece read: its text kept, judged by «Чутьё» for how long to wait for more.
    fn read(&mut self, n: u32, recognized: Recognized) {
        if let Some(line) = self.line.as_mut() {
            line.known();
        }
        let text = recognized.text.trim().to_string();
        let thought = (!text.is_empty()).then(|| {
            let lang =
                locale::phrase::decide(None, recognized.language.as_deref(), recognized.model.as_deref(), &text).code;
            sense::home().finished(&text, Some(&lang), n == 1)
        });
        if !text.is_empty() {
            self.texts.push(text);
        }
        let steps = self.endpoint.judged(thought.as_ref());
        self.steps(steps);
        self.partial();
    }

    /// The open piece read again, when «Слух» is at home, it grew by half a second and this ear has the turn.
    fn read_again(&mut self) -> Option<oneshot::Receiver<(u32, Option<String>)>> {
        if self.over || !self.hear.at_home() {
            return None;
        }
        let open = self.endpoint.open_piece()?;
        if open.len() < self.reread_len + REREAD_EVERY || !self.ears.may_reread(&self.id) {
            return None;
        }
        self.reread_len = open.len();
        let (pcm, n, hear) = (open.to_vec(), self.endpoint.pieces() + 1, self.hear.clone());
        let (done, reading) = oneshot::channel();
        tokio::spawn(async move {
            let text = hear.recognize(pcm).await.ok().map(|recognized| recognized.text);
            let _ = done.send((n, text));
        });
        Some(reading)
    }

    /// What is known so far, with the words of what is not: from its line, or as the open piece was last read.
    fn partial(&mut self) {
        let unknown = match &self.line {
            Some(line) => line.words(),
            None if self.over => String::new(),
            None => self.open_text.clone(),
        };
        let known = self.texts.iter().map(String::as_str);
        let words = known.chain([unknown.as_str()]).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ");
        if !words.is_empty() && words != self.said {
            let _ = self.out.send(json!({ "partial": words }));
            self.said = words;
        }
    }

    fn finish(self) {
        let heard = if self.hear.at_home() { "home" } else { "cloud" };
        let mut last = json!({ "text": self.texts.join(" "), "heard": heard, "final": true });
        if let Some(model) = self.hear.model() {
            last["model"] = json!(model);
        }
        let _ = self.out.send(last);
    }

    fn fail(self, message: String) {
        let _ = self.out.send(json!({ "error": message }));
    }
}

#[cfg(test)]
mod tests;
