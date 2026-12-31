//! One station connection on /uni.ws. Owns the protocol state of that connection: which wire format it speaks, its
//! voice requests by stream id, and the order of everything we send back.
//!
//! The state is `Inner` behind one lock: each synchronous stretch of the TS (the code between two awaits) takes it
//! once and holds it to the end of the stretch, never across an await — so each stretch runs whole, as JavaScript
//! ran it, and the logic that depends on it holds. What the session sends goes through its outbox and its journal,
//! which take no lock of the state's: an answer, a relay or our session with Yandex may send while the state is
//! held, and none of them is called back with its own lock held.
//!
//! The locks, in the one order they are taken (only ever under locks above, never under one below):
//!
//! 1. the session's state (`Inner`);
//! 2. the state of what the session drives: an answer (SpokenAnswer), a relay (YandexRelay), a request's trip, our
//!    session with Yandex (YandexSession), which an answer or a relay may call;
//! 3. a phrase or an exchange of our session with Yandex;
//! 4. the journal (SessionJournal): a leaf, whose methods take nothing else and never hand its guard out.
//!
//! None of 2–4 takes the session's state: their way to the station (`Link`) is the outbox and the journal, and what
//! does need the state (a push from Yandex, a relayed answer's response) is called after they let their own lock
//! go. So no two threads can wait for each other: a sessions poll (`snapshot`) reads the state, our Yandex session's
//! with it, and then the journal on its own, while our Yandex session journals under its own state.
//!
//! A slow answer keeps the station waiting with silence on its stream (spoken_answer). One the station stopped
//! waiting for — past ANSWER_WAIT_MAX_MS, or the station said it gave up (requestStat) — is deferred: it leaves the
//! current-answer slot, so a new request neither stops it nor is spoken over by it. Its words, once complete within
//! DEFERRED_MAX_MS of its start, are said through our push as a reminder's are (`say`), when the station is free:
//! no answer speaking or still playing, nobody talking, no push of ours waiting. «стоп» with nothing else to stop, a
//! cancel of its request, or the station's session closing drop it, journaled as deferredAnswer.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use axum::extract::ws::WebSocket;
use bytes::Bytes;
use futures::future::{BoxFuture, FutureExt};
use futures::stream::StreamExt;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::device_tag::device_tag_of;
use super::relay_session::recorded_headers;
use super::relay_trips::{yandex_heard, yandex_recognized};
use super::spoken_answer::{
    describe, without_markup, AnswerObserver, AnswerOutcome, AnswerOutput, AnswerPart, AnswerParts, ResponseHeader,
    SpokenAnswer, SpokenAnswerOptions, Synthesize,
};
use super::summaries::{summarize_client, summarize_server};
use super::uniproxy_server::{pump, Handshake, Liveness, Outbox, Outgoing, SocketEnd};
use super::voice_request::{AllAudio, RawVoice, UtteranceView, VoiceRequest};
use super::yandex_relay::{
    RelayOutcome, RelayOutput, YandexAnswer, YandexRelay, YandexRelayOptions, NO_EVENTS, RECOGNITION_EVENTS,
};
use crate::access::{HouseholdService, SpeakerHint};
use crate::activator::{Activation, Starter, Wake, WakeOutcome};
use crate::config::{GatewayConfig, ListenMode, ModelProfile, TtsProvider};
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::Principal;
use crate::core::private::Private;
use crate::core::requests::{
    Owner, Place, RequestHandle, RequestKind, RequestPhase, RequestStart, RequestStarter, RequestStatus,
};
use crate::dialog::connectors::{ContributedOffer, ContributedTools};
use crate::dialog::generator::generate;
use crate::dialog::llm::ToolCall;
use crate::dialog::{
    with_error_phrase, AnsweredBy, DialogContext, DialogService, PhraseStream, ToolBox, ToolOutcome, LOOKUP_FILLER,
};
use crate::ear::mode::ModeService;
use crate::gateway::observability::session_recorder::{clock_tag, EventDirection, SessionJournal, SessionRecorder};
use crate::gateway::protocol::aapi_codec::AapiCodec;
use crate::gateway::protocol::ids::{new_message_id, new_session_id};
use crate::gateway::protocol::proto_edit::{
    answer_without_approval, cancel_request, continue_request, detach_voice_session, edit_frame, get_bytes, get_string,
    is_aapi, restream, retext_text_input, voice_to_text_input, wait_for_approval, waits_for_approval, FrameEdit,
};
use crate::gateway::protocol::proto_object::{bytes_value, is_js_space};
use crate::gateway::protocol::protocol_types::{
    AliceEvent, AliceEventType, AliceRequest, ClientEvent, ClientInfo, ClientMessage, CloseReason, Directive,
    DirectiveType, EventHeader, PlayerState, ServerMessage, StreamAction, StreamControlEvent, WireFormat,
};
use crate::gateway::yandex::yandex_session::{
    upstream_headers, Exchange, StationCredentials, Synthesis, UpstreamJournal, YandexEvents, YandexSession,
    YandexSessionOptions,
};
use crate::settings::definitions::OnLimit;
use crate::skills::capabilities::{is_capability, CapabilityName, Intent};
use crate::skills::media::recording::FileRecording;
use crate::skills::own::reminders_skill::AudioClip;
use crate::skills::quick_commands::is_stop;
use crate::skills::router::{Continuation, Decision, ModelState, Resolution, RouteInput, RESTRICTED};
use crate::skills::routes::RouteStep;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};
use crate::skills::skill_stats::{Executor, Unsupported};
use crate::skills::tools::{lookup_question, tools_for, without_doubles, ToolsKind, SAFE_AFTER_OUTSIDE};
use crate::skills::{SkillsService, OUR_CALLBACK_PREFIX};
use crate::speech::audio::ogg_opus_joiner::OggOpusJoiner;
use crate::speech::audio::opus_pcm_decoder::SPEECH_SAMPLE_RATE;
use crate::speech::audio::pcm::encode_wav;
use crate::speech::interim_recognition::{InterimOptions, InterimRecognition};
use crate::speech::speech_pipeline::{SpeechEvent, SpeechReport, UtteranceAudio};
use crate::speech::{Recognition, SpeechService, VoiceService};
use crate::talk::tools::{McpTools, ServerTools};
use crate::utils::time::{now_iso, now_ms};

/// What every station session is built from: the gateway's services.
pub struct SessionDeps {
    pub codec: Arc<AapiCodec>,
    pub config: Arc<GatewayConfig>,
    pub speech: Arc<SpeechService>,
    pub dialog: Arc<DialogService>,
    pub skills: Arc<SkillsService>,
    /// Whose voice answers, read per answer (the panel changes it at runtime), and our engine.
    pub voice: Arc<VoiceService>,
    /// Whether anything may go to Yandex now: «Свой» says no — no session with it, no route step.
    pub modes: Arc<ModeService>,
    /// Who spoke: the household until people are recognised; the router checks their rights.
    pub household: Arc<HouseholdService>,
    /// The station said who it is (synchronizeState): its model and colour, for its record and look.
    pub events: EventBus,
    /// Where requests are followed as they go: the panel's live trip and the journal (src/requests).
    pub requests: Option<Arc<dyn RequestStarter>>,
    /// MCP servers' tools for the model (src/mcp); without it the model has only the station's own.
    /// The MCP servers' tools (src/mcp, a floor above, gives them through the talk's `McpTools`).
    pub mcp: Option<Arc<dyn McpTools>>,
    /// The tools the connectors give the model (the plugins', src/plugins), by the speaker's rights.
    pub tools: Option<Arc<dyn ContributedTools>>,
    /// What gives the station back to Yandex for the emergency words (rescue.rs): the station's own gateway changes
    /// its files, a computer's goes over SSH. None: the words are answered with where to do it instead.
    pub rescue: Option<Arc<dyn super::rescue::StationRescue>>,
    /// The talk's layer (src/talk): its reader reads a phrase about the works before the model answers it.
    pub talk: Option<Arc<crate::talk::TalkLayer>>,
    /// Who answers a request an activator's word began (src/activator): today the word's character becomes the
    /// house's. None: the house's character answers every request.
    pub characters: Option<Arc<dyn crate::activator::WordCharacter>>,
    /// The door to Thinking for the station's chain (docs/plans/audio-interface-3.md, part Н): its skills, its reader,
    /// a command by the model and its conversation go through it, the turn's work prepared by the session.
    pub door: Arc<crate::talk::thinking::DialogThinking>,
    /// Thinking for the station's phrases (docs/plans/thinking.md, «The station behind the door»): while it takes the
    /// station, a phrase goes to it plain and the station does what comes back. None: the chain above, as before.
    pub thinking: Option<StationThinking>,
    /// The apps' titles: an app's tool is named by its app on the journal's step, as on the computer (the hand check
    /// of 11.12, finding 20). None: an app's tool has no name there.
    pub titles: Option<duowave_brain::thinking::catalog::AppTitles>,
}

/// The door the station's phrases go through when Thinking takes the station (the setting `thinking.implementation`
/// for `station`: `ours`).
#[derive(Clone)]
pub struct StationThinking {
    /// The switch in front of our Thinking: it picks who answers, as for the computer.
    pub door: Arc<dyn crate::door::Thinking>,
    /// Whether it takes the station now: the setting, read per phrase.
    pub takes: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Whether a phrase calls one of the computer's own parts by its words («На компьютере …», «Управление экраном»,
    /// docs/plans/touch-voice.md): such a phrase goes through the door whatever the setting and the station's routes.
    pub calls: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// Where the station's request is offered for the brain to go on in: one request per phrase.
    pub offers: Arc<crate::core::requests::RequestOffers>,
}

/// The station's model and firmware, as the debug API shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

impl DeviceView {
    pub fn of(info: &ClientInfo) -> DeviceView {
        DeviceView {
            device_model: info.device_model.clone(),
            firmware_version: info.firmware_version.clone(),
            timezone: info.timezone.clone(),
            lang: info.lang.clone(),
            platform: info.platform.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub id: String,
    /// relay: the station talks to Yandex through us and we only journal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    pub device_tag: String,
    pub remote_address: String,
    pub connected_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wire: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<DeviceView>,
    pub active_voice_requests: usize,
    /// The station's credentials arrived, so answers can be voiced by Yandex.
    pub can_speak: bool,
    /// Our session with Yandex is up: speech, pushes, the Yandex route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yandex_connected: Option<bool>,
    pub events: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal: Option<String>,
}

/// What `say` came to: an answer's outcome, or nothing spoken at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SayOutcome {
    Answer(AnswerOutcome),
    Failed,
}

impl SayOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            SayOutcome::Answer(outcome) => outcome.as_str(),
            SayOutcome::Failed => "failed",
        }
    }
}

/// Whose voice says a typed phrase (the panel's «Сказать», owner 20.11): the character's — our engine — or Alice's —
/// Yandex's synthesis through the station's own credentials. Without a choice the phrase is said as the speech is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SayVoice {
    Own,
    Alice,
}

impl SayVoice {
    pub fn parse(text: &str) -> Option<SayVoice> {
        match text {
            "own" | "character" => Some(SayVoice::Own),
            "alice" | "yandex" => Some(SayVoice::Alice),
            _ => None,
        }
    }
}

/// The silent check of the speech session (the debug API's /tts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisCheck {
    pub format: String,
    pub bytes: usize,
    pub audio_ms: u64,
    pub first_audio_ms: u64,
    pub total_ms: u64,
}

/// Audio the station attaches to LogSpotter: the wake word it heard, raw PCM. Kept as a WAV for analysis.
struct SpotterLog {
    stream_id: u32,
    format: Option<String>,
    transcript: Option<String>,
    time: String,
    chunks: Vec<Bytes>,
    bytes: usize,
}

/// 30 s of 16-bit 16 kHz PCM.
const MAX_SPOTTER_LOG_BYTES: usize = 960_000;
/// Recent requests whose frames the Yandex route may still need.
const KEPT_REQUESTS: usize = 8;
/// Message ids Yandex owns (its pushes, the callbacks it answers): the station's acks of them go back.
const KEPT_YANDEX_IDS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    VoiceInput,
    TextInput,
}

/// A station request as it came: the Yandex route builds its own request from it.
struct RequestFrame {
    message_id: String,
    kind: FrameKind,
    frame: Bytes,
    /// Voice for Yandex (YANDEX_VOICE): the station's audio as it came, the wake word's end among it.
    audio: Option<Vec<Bytes>>,
    spotter_end_chunk: Option<usize>,
    stream_id: Option<u32>,
}

/// The capability a callback of a Yandex command belongs to, for its follow-ups.
pub fn callback_capability(name: &str) -> CapabilityName {
    let lower = name.to_lowercase();
    if lower.contains("call") {
        return CapabilityName::Calls;
    }
    if ["music", "audio", "radio", "player"].iter().any(|word| lower.contains(word)) {
        return CapabilityName::Music;
    }
    CapabilityName::Skills
}

/// What became of a station's hand, told at once: ok — the command is in the answer (the station does it when the
/// answer comes, and tells nothing later); else why it is not.
fn hands_done(door: &dyn crate::door::Thinking, call: String, done: Result<(), String>) {
    let (ok, error) = match done {
        Ok(()) => (true, None),
        Err(error) => (false, Some(error)),
    };
    crate::door::Thinking::tell(
        door,
        crate::door::News::new(crate::door::Told::HandsDone { call, ok, note: None, error }),
    );
}

/// How the station answers a turn Thinking takes, as its own chain answers the same decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answering {
    /// Our skill: `early` — one that sends the station no commands answers early with the jingle when slow to speak
    /// (later for a display's skill, whose command joins the response).
    Skill { early: bool, display: bool },
    /// The model's conversation: the response and the jingle at once.
    Conversation,
    /// A command the model picks: its commands join the response.
    Command,
}

/// What a handoff to Alice needs of the request (`hand_to_yandex`). The capability is the skill's: for a command by
/// the model, the one its call resolved to (`command_work`).
#[derive(Clone)]
struct Handoff {
    r#ref: String,
    request: AliceRequest,
    text: String,
    capability: Arc<Mutex<CapabilityName>>,
}

fn seconds(ms: f64) -> String {
    format!("{:.2}", ms / 1000.0)
}

/// A number as JavaScript prints it.
fn js_text(value: f64) -> String {
    crate::gateway::protocol::proto_object::js_number(value).to_string()
}

/// A model enum as the TS model spelled it (its serde name).
fn name_of(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

/// The first eight characters of an id, as the log writes them.
fn tag8(id: &str) -> String {
    id.chars().take(8).collect()
}

fn single(text: impl Into<String>) -> AnswerParts {
    futures::stream::iter([AnswerPart::Text(text.into())]).boxed()
}

/// How long our skill may take to its first words before the response goes out early, with the jingle.
const OWN_EARLY_MS: u64 = 300;
/// The same for a skill that shows its result on the display (the weather): the display command can only go with
/// the response, and the forecast takes ~0,8 s (a city seen before) to ~1,7 s.
const OWN_DISPLAY_EARLY_MS: u64 = 2000;

/// How long Thinking's question waits for its answer in the station's window.
const THINKING_ASKED_MS: u64 = 30_000;

/// The reason an answer stops when Yandex takes its request.
const HANDED_TO_YANDEX: &str = "handed to Yandex";

/// Why the station's answer stopped, in the door's words (its cancel's reason).
fn stop_why(reason: Option<&str>) -> crate::door::StopWhy {
    use crate::door::StopWhy;
    match reason {
        Some("superseded") => StopWhy::New,
        Some("«стоп»") => StopWhy::Word,
        Some("disconnected" | "the station's session closed") => StopWhy::Gone,
        _ => StopWhy::Other,
    }
}
/// How long the answer to the model's question about a command («На сколько поставить таймер?») stays a command.
const COMMAND_QUESTION_MS: u64 = 30_000;
/// How long «Пока передавать вопросы Алисе?» waits for its «да» or «нет» (docs/plans/provider-limits.md).
const LIMIT_QUESTION_MS: u64 = 60_000;
/// How long a callback for Yandex waits for our session with it while the session opens (the station just
/// connected).
const YANDEX_OPENING_WAIT_MS: u64 = 5000;
/// The same when its last opens failed: the open the request starts may find the internet back, or not.
const YANDEX_UNREACHABLE_WAIT_MS: u64 = 2000;
/// After the emergency words are said and played, a moment more before the station is given back.
const RESCUE_AFTER_MS: u64 = 3000;
/// After connecting, the station's request to continue its player is its own, from before the break (a button's
/// comes later).
const RECONNECT_CONTINUE_MS: u64 = 15_000;
/// How long the exchange of a request we took from Yandex (Yandex's ear, docs/plans/yandex-ear.md) stays ours: an
/// answer Yandex sends all the same reaches the cancelled relay — dropped, and noted — not the station as a push.
const DECLINED_EXCHANGE_MS: u64 = 15_000;
/// Callbacks of Yandex's player: they report on the music, the dialog goes on beside them.
pub fn player_callback(name: &str) -> bool {
    name.starts_with("music_thin_client_") || name.starts_with("@@mm_stack_engine_")
}
/// Quiet speech with this many windows of pitch in a row is distant speech, not a whisper (voicing.rs). Live under
/// the radio, a whisper had 2 windows 2 s apart; on 02.11 a whispered «включи кино» had 2 in a row, distant speech
/// 4–8.
const VOICED_SPEECH_RUN: usize = 3;
/// A wake word this quiet was whispered too: the whole request is. Recordings of 01–02.11: whispers −59…−79 dBFS,
/// speech −41…−60. VAD may still hear a whisper after the gain (a whispered «какая погода» at −72 dBFS, answered
/// aloud on 02.11), so it is checked for a voice as quiet speech is.
const WHISPERED_WAKE_DBFS: f64 = -60.0;
/// Our server_action for speech nobody asked for: pushed to the station, which calls back and gets the speech.
static SAY_CALLBACK: LazyLock<String> = LazyLock::new(|| format!("{OUR_CALLBACK_PREFIX}say"));
/// How long a push waits for the station's callback before the speech counts as failed.
const SAY_CALLBACK_MS: u64 = 5000;

/// What LogSpotter's format says of raw 16-bit 16 kHz mono PCM, which keeps as a WAV.
const PCM_FORMAT: [&str; 4] = ["audio/x-pcm", "bit=16", "rate=16000", "channels=1"];

/// The station's request to continue its player: a semantic frame whose analytics (field 2) name `player_continue`.
pub fn is_player_continue(request: &AliceRequest) -> bool {
    let (Some("@@mm_semantic_frame"), Some(raw)) = (request.event.name.as_deref(), &request.event.payload_raw) else {
        return false;
    };
    let analytics = match get_bytes(raw, 2) {
        Ok(analytics) => analytics.unwrap_or_default(),
        Err(_) => return false,
    };
    matches!(get_string(analytics, 3), Ok(Some(purpose)) if purpose == "player_continue")
}

/// A whole text as phrases (Thinking's splitter: the station's skills speak it too).
pub use crate::dialog::split_phrases;

fn phrase_stream(phrases: Vec<String>) -> PhraseStream {
    futures::stream::iter(phrases.into_iter().map(Ok)).boxed()
}

/// `"command" (heard "raw")`: what the recognizer returned and what is left after cleaning.
fn heard(recognition: &Recognition) -> String {
    let raw =
        if recognition.raw != recognition.text { format!(" (heard \"{}\")", recognition.raw) } else { String::new() };
    format!("\"{}\"{raw}", recognition.text)
}

fn describe_recognition(voice: &VoiceRequest) -> String {
    let mut parts = Vec::new();
    if let Some(recognition) = &voice.recognition {
        parts.push(heard(recognition));
    }
    if let Some(all) = &voice.all_audio {
        parts.push(format!("all audio: {}", heard(&all.recognition)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {}", parts.join(", "))
    }
}

fn describe_speech(speech: &SpeechReport, voice: &VoiceRequest) -> String {
    let mut parts = vec![
        format!("audio {:.1}s", speech.decoded_ms as f64 / 1000.0),
        format!("gain +{}dB", js_text(speech.gain_db)),
    ];
    let vad = &speech.vad;
    match vad.speech_start_ms {
        Some(start) => {
            let end = vad.speech_end_ms.map_or_else(|| "…".to_string(), seconds);
            parts.push(format!("speech {}–{end}s", seconds(start)));
        }
        None => parts.push(format!("no speech after the wake word (vad max {})", js_text(vad.max_probability))),
    }
    if voice.interim.quiet() {
        parts.push("quiet speech".into());
    }
    if let Some(voicing) = &voice.voicing {
        parts.push(if voicing.longest_run >= VOICED_SPEECH_RUN {
            format!("voiced ({} windows in a row), not a whisper", voicing.longest_run)
        } else {
            format!("a whisper, no voice ({} windows of pitch, {} in a row)", voicing.windows, voicing.longest_run)
        });
    }
    if let Some(recognition) = &voice.recognition {
        parts.push(format!("asr {}ms", recognition.latency_ms));
    }
    if let Some(all) = &voice.all_audio {
        parts.push(format!("all-audio asr {}ms", all.recognition.latency_ms));
    }
    if voice.interim.count() > 0 {
        parts.push(format!("interims {}", voice.interim.count()));
    }
    if voice.partials > 0 {
        parts.push(format!("partials {}", voice.partials));
    }
    if speech.decode_errors > 0 {
        parts.push(format!(
            "decode errors {} ({})",
            speech.decode_errors,
            speech.last_decode_error.as_deref().unwrap_or("undefined")
        ));
    }
    if speech.skipped_bytes > 0 {
        parts.push(format!("skipped {}B", speech.skipped_bytes));
    }
    if let Some(error) = &voice.error {
        parts.push(error.clone());
    }
    parts.join(", ")
}

/// The station closes the stream of an answer it gave up on, then says why: wait this long for its word.
const STATION_REASON_WAIT_MS: u64 = 1000;
/// A deferred answer is said once the station has been free this long (a follow-up's listening starts within it),
/// looked at this often.
const IDLE_SETTLE_MS: u64 = 1000;
const IDLE_CHECK_MS: u64 = 250;

/// The station's requestStat errors that say it no longer waits for an answer's response or speech (the session
/// journals, 01–06.11): its 15 s for the response, its 10 s for the first audio and between audio, its player gone.
fn station_gave_up_on(error: &str) -> bool {
    ["Vins request timeout", "Synthesis start timeout", "Synthesis chunk timeout", "Audioclient disconnected"]
        .iter()
        .any(|what| error.contains(what))
}

/// «5 min», «90 s».
fn minutes(ms: u64) -> String {
    if ms >= 60_000 && ms.is_multiple_of(60_000) {
        format!("{} min", ms / 60_000)
    } else {
        format!("{} s", ms / 1000)
    }
}

/// A request's end from its answer's: spoken is answered; text alone is silent — failed when a phrase failed;
/// a command without words is answered (the radio's audio_play, «громче»: live 05.11 two radio requests were
/// journaled as silence).
pub fn status_of(outcome: SayOutcome, failed: bool, commanded: bool) -> RequestStatus {
    match outcome {
        SayOutcome::Answer(AnswerOutcome::Spoken) => RequestStatus::Answered,
        SayOutcome::Answer(AnswerOutcome::Silent) => {
            if failed {
                RequestStatus::Failed
            } else {
                RequestStatus::Silent
            }
        }
        SayOutcome::Answer(AnswerOutcome::Empty) => {
            if commanded {
                RequestStatus::Answered
            } else {
                RequestStatus::Silent
            }
        }
        SayOutcome::Answer(AnswerOutcome::Cancelled) => RequestStatus::Cancelled,
        // Still going: its words follow, and its request ends with them.
        SayOutcome::Answer(AnswerOutcome::Deferred) => RequestStatus::Active,
        SayOutcome::Failed => RequestStatus::Failed,
    }
}

/// The journal's name of what we send.
fn kind_of(message: &ServerMessage) -> &'static str {
    match message {
        ServerMessage::SynchronizeStateResponse { .. } => "synchronizeStateResponse",
        ServerMessage::InputStartAck { .. } => "inputStartAck",
        ServerMessage::AsrResult { .. } => "asrResult",
        ServerMessage::SpotterValidation { .. } => "spotterValidation",
        ServerMessage::LogAck { .. } => "logAck",
        ServerMessage::RequestStatAck { .. } => "requestStatAck",
        ServerMessage::AliceResponse { .. } => "aliceResponse",
        ServerMessage::TtsSpeak { .. } => "ttsSpeak",
        ServerMessage::StreamClose { .. } => "streamClose",
        ServerMessage::Push { .. } => "push",
    }
}

fn arrow(dir: EventDirection) -> &'static str {
    match dir {
        EventDirection::In => "←",
        EventDirection::Out => "→",
        EventDirection::Note => "·",
        EventDirection::ToYandex => "⇢ yandex",
        EventDirection::FromYandex => "⇠ yandex",
    }
}

/// An empty request, for a response when the request's own frame is gone.
pub fn unknown_request() -> AliceRequest {
    AliceRequest {
        request_id: None,
        sequence_number: None,
        dialog_id: None,
        application: None,
        event: AliceEvent {
            r#type: AliceEventType::Unknown,
            text: None,
            name: None,
            payload: None,
            payload_raw: None,
            asr_whisper: None,
        },
        enable_spotter_validation: None,
        spotter_phrase: None,
        activation_type: None,
        lang: None,
        topic: None,
        device_state: None,
    }
}

/// A request's id, when the station gave one.
fn request_id_of(request: &AliceRequest) -> Option<&str> {
    request.request_id.as_deref().filter(|id| !id.is_empty())
}

/// Whether the station listens again after the last answer: decided by that answer.
enum FollowUp {
    /// Our answer: it knows once its text is complete.
    Answer(Arc<SpokenAnswer>),
    /// Yandex's: its should_listen.
    Listens(bool),
}

/// A request whose answer the station still plays: it ends with the speech, or when something new begins.
struct Lingering {
    r#ref: String,
    id: u64,
    status: RequestStatus,
    error: Option<String>,
    owner: Owner,
    timer: CancellationToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VoiceKey {
    stream_id: u32,
    serial: u64,
}

/// What a callback of our push brings: the request it answers.
pub type SayCallback = (String, AliceRequest);

/// A voice request for Yandex that came before our session with it was open: its frames, the VoiceInput first, wait
/// here in the order they came until it is.
struct HeldVoice {
    message_id: String,
    stream_id: Option<u32>,
    request: AliceRequest,
    frames: Vec<Bytes>,
    /// Yandex is asked to wait after its recognition (Yandex's ear).
    gated: bool,
}

/// The station's streams given to Yandex as they are, the newest kept: what Yandex says on them is the station's.
const KEPT_STATION_STREAMS: usize = 8;

/// What is known of a phrase's language (`locale::phrase::decide`).
#[derive(Debug, Clone, Default)]
struct PhraseLanguage {
    text: String,
    heard: Option<String>,
    /// The language of a recognition model that knows one only.
    model: Option<String>,
    matched: Option<String>,
}

pub struct Inner {
    /// The language of the phrase being answered (docs/plans/multilingual-speech.md): its text, the language the
    /// recognizer heard it in, the language of the pack whose rule took it.
    phrase_language: Option<PhraseLanguage>,
    closed_at: Option<String>,
    wire: Option<WireFormat>,
    client_info: Option<ClientInfo>,
    /// In the order they started, as a JS Map keeps them; one per stream.
    voice_requests: Vec<VoiceRequest>,
    spotter_logs: Vec<SpotterLog>,
    orphan_streams: HashSet<u32>,
    json_warned: bool,
    /// The station's SynchronizeState frame: it opens our speech session with Yandex. Memory only.
    synchronize_state: Option<Bytes>,
    /// Our session with Yandex: speech, pushes, the Yandex route. Open while the station is connected.
    pub yandex: Option<Arc<YandexSession>>,
    /// A request Yandex answers right now, relayed to the station.
    yandex_relay: Option<Arc<YandexRelay>>,
    /// Callbacks of the player Yandex answers beside the dialog, by the station's message id.
    player_relays: Vec<(String, Arc<YandexRelay>)>,
    request_frames: Vec<RequestFrame>,
    yandex_ids: Vec<String>,
    /// Streams Yandex opened with a push (it speaks): ours by its id.
    push_streams: Vec<(u32, u32)>,
    /// The station's streams that go to Yandex as they are (music recognition, a voice nothing here recognises).
    forwarded_streams: HashSet<u32>,
    /// The same, still known after the station closed them: Yandex may answer on them later.
    station_streams_at_yandex: VecDeque<u32>,
    /// A voice request waiting for our session with Yandex to open.
    held_voice: Option<HeldVoice>,
    /// Yandex's ear (docs/plans/yandex-ear.md): the station's message id of the request Yandex recognizes and holds
    /// for our decision, and its relay.
    yandex_ear: Option<(String, Arc<YandexRelay>)>,
    stray_stream_noted: bool,
    /// Whether the station's next listening without the wake word is wanted: set by the last answer.
    follow_up: Option<FollowUp>,
    /// The gain the last wake word gave: a request without one (listening on after a question) starts with it.
    /// Before the session's first, the station's typical one (SpeechService::wake_word_gain).
    last_gain_db: Option<f64>,
    /// The answer being spoken; a new request or a cancel stops it.
    answer: Option<Arc<SpokenAnswer>>,
    /// Follow-ups go to a Yandex dialog or our game while it lasts.
    continuation: Option<Continuation>,
    /// Until when the next request answers the model's question about a command, and so is a command too.
    command_question_until: u64,
    /// Thinking's question the station listens for the answer to (`ask`), and until when: the next phrase heard in
    /// the window gives it back (`context.answer_to`).
    thinking_asked: Option<(String, u64)>,
    /// «Пока передавать вопросы Алисе?» was asked (a limit, no backup, «Вместе»): the question it was asked for, and
    /// until when the answer counts. «Да» gives that question to Alice.
    limit_question: Option<(String, u64)>,
    /// The request that was whispered: its answer is whispered too.
    whispered: Option<String>,
    /// The requests being followed (their trip: steps, words, end), by the station's message id.
    trips: Vec<(String, Arc<RequestHandle>)>,
    lingering: Vec<Lingering>,
    /// Speech pushed to the station, waiting for its callback: by our id, oldest first.
    pub pending_says: Vec<(String, oneshot::Sender<SayCallback>)>,
    /// Answers the station stopped waiting for, going on in the background: their words follow through our push.
    /// Not the current answer: a new request does not stop them.
    deferred: Vec<Arc<SpokenAnswer>>,
    /// A deferred answer is being said now: the next waits.
    delivering: bool,
    /// An activator's word asked the station to listen (src/activator): the request it began takes the sound before
    /// the word.
    pub pending_wake: Option<PendingWake>,
    /// It brought a request of the station's: the connection her talk goes through.
    talked: bool,
    /// It brought the sound of a wake word and no request so far: the station opens such a connection beside her own
    /// after every wake, for that sound alone, and closes it in seconds.
    only_logs: bool,
    /// When the station's last request began, ms: a word heard right after it is that request's own wake word's.
    last_voice_at_ms: u64,
    /// The requests an activator's word began, by the station's message id: the word and its character.
    activations: VecDeque<(String, Activation)>,
}

/// An activator's word waiting for the station's request it asked for.
pub struct PendingWake {
    wake: Wake,
    asked_at_ms: u64,
    /// A request that begins later than this is not the word's.
    until_ms: u64,
    started: Option<oneshot::Sender<WakeOutcome>>,
}

impl PendingWake {
    /// The word is told what came of it.
    fn tell(&mut self, outcome: WakeOutcome) {
        if let Some(started) = self.started.take() {
            let _ = started.send(outcome);
        }
    }
}

/// Why an activator's word does not wake the station now: it listens, it was woken just now, or a word is waiting.
fn wake_refused(inner: &Inner, now: u64) -> Option<String> {
    if inner.voice_requests.iter().any(|voice| voice.state == super::voice_request::VoiceState::Listening) {
        return Some(crate::tr!(services::speaker_is_already));
    }
    if now.saturating_sub(inner.last_voice_at_ms) < WAKE_YIELD_MS {
        return Some(crate::tr!(services::speaker_was_called));
    }
    if inner.pending_wake.as_ref().is_some_and(|pending| now < pending.until_ms) {
        return Some(crate::tr!(services::speaker_is_already_being));
    }
    None
}

/// A word heard right after the station began a request is that request's: the station's own wake word won.
const WAKE_YIELD_MS: u64 = 1_500;
/// How long the station is waited for to begin the request a word asked for (it took 0.06–0.13 s live, 16.11); then
/// it is asked once more.
const WAKE_CONFIRM_MS: u64 = 1_200;
/// The same on a station that is short of processor: its request came 2.6 s after the word (28.12), and the second
/// press cut the listening the first one had begun.
const WAKE_CONFIRM_BUSY_MS: u64 = 3_000;
/// The programs that wait for a processor, for each one there is, from which the station is short of it.
const BUSY_LOAD: f64 = 1.5;

/// How long the word waits for its request, by the load for each processor: a busy station begins late.
fn confirm_ms(load: Option<f64>) -> u64 {
    if load.is_some_and(|load| load >= BUSY_LOAD) {
        WAKE_CONFIRM_BUSY_MS
    } else {
        WAKE_CONFIRM_MS
    }
}

/// The load of the last minute for each processor, as Linux counts it; None where there is no such count.
fn load() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    let load: f64 = text.split_whitespace().next()?.parse().ok()?;
    Some(load / std::thread::available_parallelism().ok()?.get() as f64)
}

/// A request that begins later than this after the word is not the word's.
const WAKE_PENDING_MS: u64 = 3_000;
/// The requests an activator began, remembered for their answers.
const ACTIVATIONS_KEPT: usize = 8;

impl Inner {
    /// What is known of the language of this phrase: only of the phrase being answered.
    fn phrase_language(&self, text: &str) -> Option<&PhraseLanguage> {
        self.phrase_language.as_ref().filter(|known| known.text == text)
    }

    /// The language of a phrase by the rule of `locale::of_phrase`: the pack that took it, the recognizer's, the
    /// letters, the household's.
    fn language_of(&self, text: &str) -> String {
        self.decided_language(text).code
    }

    /// The phrase's language and where it came from (layer 6 of docs/plans/continuous-talk-b9-fixes.md): decided here
    /// once, and the phrase carries it to Thinking.
    fn decided_language(&self, text: &str) -> crate::locale::phrase::Language {
        let known = self.phrase_language(text);
        crate::locale::phrase::decide(
            known.and_then(|known| known.matched.as_deref()),
            known.and_then(|known| known.heard.as_deref()),
            known.and_then(|known| known.model.as_deref()),
            text,
        )
    }

    fn voice(&mut self, key: VoiceKey) -> Option<&mut VoiceRequest> {
        self.voice_requests.iter_mut().find(|voice| voice.stream_id == key.stream_id && voice.serial == key.serial)
    }

    pub fn voice_by_stream(&mut self, stream_id: u32) -> Option<&mut VoiceRequest> {
        self.voice_requests.iter_mut().find(|voice| voice.stream_id == stream_id)
    }

    fn request_frame(&self, message_id: &str) -> Option<&RequestFrame> {
        self.request_frames.iter().find(|kept| kept.message_id == message_id)
    }

    /// A voice request and its kept frame's audio, both borrowed.
    fn voice_and_raw(&mut self, key: VoiceKey) -> Option<(&mut VoiceRequest, Option<RawVoice<'_>>)> {
        let Inner { voice_requests, request_frames, .. } = self;
        let voice =
            voice_requests.iter_mut().find(|voice| voice.stream_id == key.stream_id && voice.serial == key.serial)?;
        let raw = if voice.raw {
            request_frames
                .iter_mut()
                .find(|kept| kept.message_id == voice.message_id)
                .map(|kept| RawVoice { audio: &mut kept.audio, spotter_end_chunk: &mut kept.spotter_end_chunk })
        } else {
            None
        };
        Some((voice, raw))
    }

    /// The activator's word that began a request (src/activator), if one did.
    pub fn activation(&self, r#ref: &str) -> Option<Activation> {
        self.activations.iter().find(|(known, _)| known == r#ref).map(|(_, activation)| activation.clone())
    }

    /// The activator's word that began a request, kept for its answer: the word's character gives it.
    fn began_by(&mut self, message_id: &str, activation: Activation) {
        self.activations.push_back((message_id.to_string(), activation));
        while self.activations.len() > ACTIVATIONS_KEPT {
            self.activations.pop_front();
        }
    }

    /// Whether a wake word began the request: the station's own, or an activator's.
    pub fn by_wake_word(&self, r#ref: &str, request: &AliceRequest) -> bool {
        request.activation_type.as_deref() == Some("spotter") || self.activation(r#ref).is_some()
    }

    fn trip(&self, r#ref: &str) -> Option<Arc<RequestHandle>> {
        self.trips.iter().find(|(known, _)| known == r#ref).map(|(_, trip)| trip.clone())
    }

    fn push_stream(&self, yandex_stream: u32) -> Option<u32> {
        self.push_streams.iter().find(|(theirs, _)| *theirs == yandex_stream).map(|(_, ours)| *ours)
    }
}

pub struct StationSession {
    pub id: String,
    pub connected_at: String,
    connected: Instant,
    pub device_tag: String,
    pub remote_address: String,
    /// The host the station reached us at (its Host header): our /media lives there too.
    host: Option<String>,
    /// The station's handshake headers: they open our speech session with Yandex. Memory only.
    handshake_headers: Vec<(String, String)>,
    pub deps: Arc<SessionDeps>,
    outbox: Arc<Outbox>,
    /// A leaf lock (see SessionJournal): anything may journal under its own lock.
    journal: Arc<SessionJournal>,
    next_stream_id: AtomicU32,
    next_serial: AtomicU64,
    inner: Mutex<Inner>,
    me: Weak<StationSession>,
}

/// The session as our answers, relays and Yandex session see it; nothing once the session is gone.
pub struct Link(Weak<StationSession>);

impl AnswerOutput for Link {
    fn send(&self, message: ServerMessage) {
        if let Some(session) = self.0.upgrade() {
            session.send(&message, false);
        }
    }

    fn send_audio(&self, stream_id: u32, bytes: &[u8]) {
        if let Some(session) = self.0.upgrade() {
            session.send_audio(stream_id, bytes);
        }
    }

    fn new_stream_id(&self) -> u32 {
        self.0.upgrade().map_or(0, |session| session.new_stream_id())
    }
}

impl RelayOutput for Link {
    fn send_frame(&self, frame: Bytes, kind: &str, summary: String, decoded: &Value) {
        if let Some(session) = self.0.upgrade() {
            session.send_raw(frame, kind, summary, decoded);
        }
    }

    fn send_audio(&self, frame: Bytes) {
        if let Some(session) = self.0.upgrade() {
            session.outbox.send_binary(frame);
        }
    }

    fn close_stream(&self, stream_id: u32, reason: CloseReason) {
        if let Some(session) = self.0.upgrade() {
            session.send(&ServerMessage::StreamClose { stream_id, reason }, false);
        }
    }

    fn new_stream_id(&self) -> u32 {
        self.0.upgrade().map_or(0, |session| session.new_stream_id())
    }
}

impl UpstreamJournal for Link {
    fn record(&self, dir: EventDirection, kind: &str, summary: Option<String>, data: Option<Value>) {
        if let Some(session) = self.0.upgrade() {
            session.record(dir, kind, summary, data.as_ref(), false);
        }
    }

    fn note(&self, kind: &str, summary: &str) {
        if let Some(session) = self.0.upgrade() {
            session.note(kind, summary, None);
        }
    }
}

impl YandexEvents for Link {
    fn on_push(&self, frame: Bytes, kind: &str, decoded: &Value) {
        if let Some(session) = self.0.upgrade() {
            session.on_yandex_push(frame, kind, decoded);
        }
    }

    fn on_stray_stream(&self, frame: Bytes, stream_id: u32, is_control: bool) {
        if let Some(session) = self.0.upgrade() {
            session.on_yandex_stray(frame, stream_id, is_control);
        }
    }
}

/// The request's trip follows the answer: its text as it grows, its speech's start.
struct TripObserver {
    trip: Arc<RequestHandle>,
    by: Place,
    what: Option<String>,
}

impl AnswerObserver for TripObserver {
    fn text(&self, text: &str) {
        self.trip.answered(text);
    }

    fn speaking(&self) {
        self.trip.step(RequestPhase::Speak, Some(self.by), self.what.as_deref());
    }
}

/// Which model thinks and where.
struct Brain {
    by: Place,
    what: String,
}

impl StationSession {
    /// The session for a station that just connected, and its socket's queue.
    pub fn new(
        handshake: &Handshake,
        deps: Arc<SessionDeps>,
    ) -> (Arc<StationSession>, mpsc::UnboundedReceiver<Outgoing>) {
        let id = new_session_id();
        let connected_at = now_iso();
        let device_tag = device_tag_of(&handshake.headers, deps.config.recorder.redact);
        let recorder = SessionRecorder::new(&deps.config.recorder, &id, &device_tag, &connected_at);
        let journal = Arc::new(SessionJournal::new(recorder, deps.config.session_events_limit));
        let host = handshake
            .headers
            .get("host")
            .and_then(|host| host.to_str().ok())
            .filter(|host| !host.is_empty())
            .map(str::to_string);
        let (outbox, outgoing) = Outbox::new();
        let session = Arc::new_cyclic(|me| StationSession {
            id,
            connected_at,
            connected: Instant::now(),
            device_tag,
            remote_address: if handshake.remote_address.is_empty() {
                "?".into()
            } else {
                handshake.remote_address.clone()
            },
            host,
            handshake_headers: upstream_headers(&handshake.headers),
            deps,
            outbox,
            journal,
            next_stream_id: AtomicU32::new(2),
            next_serial: AtomicU64::new(1),
            inner: Mutex::new(Inner {
                phrase_language: None,
                closed_at: None,
                wire: None,
                client_info: None,
                voice_requests: Vec::new(),
                spotter_logs: Vec::new(),
                orphan_streams: HashSet::new(),
                json_warned: false,
                synchronize_state: None,
                yandex: None,
                yandex_relay: None,
                player_relays: Vec::new(),
                request_frames: Vec::new(),
                yandex_ids: Vec::new(),
                push_streams: Vec::new(),
                forwarded_streams: HashSet::new(),
                station_streams_at_yandex: VecDeque::new(),
                held_voice: None,
                yandex_ear: None,
                stray_stream_noted: false,
                follow_up: None,
                last_gain_db: None,
                answer: None,
                continuation: None,
                command_question_until: 0,
                thinking_asked: None,
                limit_question: None,
                whispered: None,
                trips: Vec::new(),
                lingering: Vec::new(),
                pending_says: Vec::new(),
                deferred: Vec::new(),
                delivering: false,
                pending_wake: None,
                talked: false,
                only_logs: false,
                last_voice_at_ms: 0,
                activations: VecDeque::new(),
            }),
            me: me.clone(),
        });
        (session, outgoing)
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn link(&self) -> Arc<Link> {
        Arc::new(Link(self.me.clone()))
    }

    fn new_stream_id(&self) -> u32 {
        self.next_stream_id.fetch_add(2, Ordering::SeqCst)
    }

    /// The station's socket until it closes (or is cut, silent: STATION_PING_MS); then the session's end, and how
    /// the socket ended.
    pub async fn run(
        self: &Arc<Self>,
        socket: WebSocket,
        outgoing: mpsc::UnboundedReceiver<Outgoing>,
        handshake: Handshake,
        stopping: CancellationToken,
    ) -> SocketEnd {
        self.note(
            "connected",
            &format!("from {} device={}", self.remote_address, self.device_tag),
            Some(json!({ "headers": recorded_headers(&handshake.headers) })),
        );
        // Where it fetches our /media, before any phrase of its own: what is asked for it from a phone or the computer
        // may need the gateway's way at once (31.12: the radio asked from a phone right after a start stayed silent).
        if let Some(base) = self.deps.skills.media_base_url(self.host.as_deref()) {
            self.deps.skills.player.set_media_base(&self.device_tag, &base);
        }
        let me = self.clone();
        let liveness = Liveness::every(self.deps.config.station_ping_ms);
        let end =
            pump(socket, outgoing, stopping, liveness, move |frame, is_binary| me.on_message(frame, is_binary)).await;
        if let Some(error) = &end.error {
            self.note("socketError", error, None);
        }
        self.outbox.closed();
        self.on_close(end.code, &end.reason);
        end
    }

    /// Closes the station's socket (a mode switch): it reconnects into the new mode.
    pub fn close_socket(&self, code: u16, reason: &str) {
        self.outbox.close(code, reason);
    }

    pub fn closed_at(&self) -> Option<String> {
        self.lock().closed_at.clone()
    }

    /// The session's state is read first and let go; the journal's own lock is taken after, on its own.
    pub fn snapshot(&self) -> SessionSnapshot {
        let mut snapshot = {
            let inner = self.lock();
            SessionSnapshot {
                id: self.id.clone(),
                mode: Some("gateway"),
                device_tag: self.device_tag.clone(),
                remote_address: self.remote_address.clone(),
                connected_at: self.connected_at.clone(),
                closed_at: inner.closed_at.clone(),
                wire: inner.wire.map(|wire| match wire {
                    WireFormat::Aapi => "aapi",
                    WireFormat::Json => "json",
                }),
                device: inner.client_info.as_ref().map(DeviceView::of),
                active_voice_requests: inner.voice_requests.len(),
                can_speak: inner.synchronize_state.is_some(),
                // Our Yandex session's own lock, under the session's (the order everywhere: session, then Yandex).
                yandex_connected: Some(inner.yandex.as_ref().is_some_and(|yandex| yandex.connected())),
                events: 0,
                journal: None,
            }
        };
        snapshot.events = self.journal.events();
        snapshot.journal = self.journal.dir_display();
        snapshot
    }

    pub fn can_speak(&self) -> bool {
        self.lock().synchronize_state.is_some()
    }

    /// The station's connection for her logs, not the one she talks through.
    pub fn only_logs(&self) -> bool {
        self.lock().only_logs
    }

    pub fn yandex_connected(&self) -> bool {
        self.lock().yandex.as_ref().is_some_and(|yandex| yandex.connected())
    }

    /// Whether words may be given to Yandex on this station now: allowed here, and its session is up.
    pub fn yandex_takes_words(&self) -> bool {
        self.yandex_available(&self.lock())
    }

    pub fn journal(&self) -> Arc<SessionJournal> {
        self.journal.clone()
    }

    /// Speaks on the station without a question (the debug API, our reminders, a call announced), with recorded
    /// audio after the text if given (a voice message).
    ///
    /// The speech runs on its own task, whatever its caller does: a Node promise ran to its end when the HTTP client
    /// left, so the station hears the whole speech, its stream closes and its trip ends. A caller that stops waiting
    /// (a closed panel tab, a client's timeout) only misses the outcome.
    pub async fn say(self: &Arc<Self>, text: String, clip: Option<AudioClip>) -> SayOutcome {
        self.say_in(text, clip, None).await
    }

    /// The same for words that are only said (core/private.rs): the request, the logs and the session's journal have
    /// their line, and a voice of the home says them when there is one.
    pub async fn say_private(self: &Arc<Self>, text: String, clip: Option<AudioClip>, private: Private) -> SayOutcome {
        self.say_as(text, clip, None, Some(private)).await
    }

    /// Whether a typed phrase can be said in that voice now; Err — why not, in plain words.
    pub fn can_say_in(&self, voice: SayVoice) -> Result<(), String> {
        match voice {
            SayVoice::Own if self.deps.voice.speaker().is_none() => Err(crate::tr!(placement::there_is_no_voice)),
            SayVoice::Alice if self.lock().yandex.is_none() => Err(crate::tr!(placement::speaker_s_own)),
            _ => Ok(()),
        }
    }

    /// The same in a voice chosen for this phrase (the panel's «Сказать»); None — as the speech is set.
    pub async fn say_in(
        self: &Arc<Self>,
        text: String,
        clip: Option<AudioClip>,
        voice: Option<SayVoice>,
    ) -> SayOutcome {
        self.say_as(text, clip, voice, None).await
    }

    async fn say_as(
        self: &Arc<Self>,
        text: String,
        clip: Option<AudioClip>,
        voice: Option<SayVoice>,
        private: Option<Private>,
    ) -> SayOutcome {
        let session = self.clone();
        match tokio::spawn(async move { session.speak(text, clip, voice, private).await }).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::error!(target: "session", "Session {}: the speech failed: {error}", tag8(&self.id));
                SayOutcome::Failed
            }
        }
    }

    async fn speak(
        self: Arc<Self>,
        text: String,
        clip: Option<AudioClip>,
        voice: Option<SayVoice>,
        private: Option<Private>,
    ) -> SayOutcome {
        // Of private words, their line; a recording's own name may tell as much as they do.
        let shown = private.as_ref().map_or(&text, |private| &private.instead);
        let recording = clip.as_ref().map(|clip| if private.is_some() { "a recording" } else { clip.label.as_str() });
        let label = match recording {
            Some(recording) => format!("say \"{shown}\" + {recording}"),
            None => format!("say \"{shown}\""),
        };
        let asked = match (recording, &private) {
            (Some(recording), None) => format!("{shown} [{recording}]"),
            _ => shown.clone(),
        };
        let answer = self
            .ask_by_push(&label, asked, |inner, r#ref, request| {
                let mut options = self.answer_options(inner, r#ref, request);
                options.listen = ListenMode::Never;
                options.hold_response_ms = 0;
                // Said through our push already (a reminder, a deferred answer): past the wait it stops.
                options.deferrable = false;
                let answer = self.start_answer_in(inner, options, voice);
                if let Some(private) = private {
                    self.only_say(inner, &answer, private);
                }
                answer
            })
            .await;
        let Some(answer) = answer else { return SayOutcome::Failed };
        let mut parts = vec![AnswerPart::Text(text)];
        if let Some(clip) = clip {
            parts.push(AnswerPart::Clip(clip));
        }
        self.play_answer(answer, futures::stream::iter(parts).boxed(), label).await
    }

    /// Our own skill's answer to a push: the turn timer's «время вышло» (plugins/skill.rs). The station is asked as
    /// for our speech, and its request is answered as a phrase is — said, played, listened after, the conversation
    /// going on. `still` is asked once the station calls back: no longer wanted (the person's words came first), the
    /// callback gets an empty response and the answer being spoken plays on. False when nothing was spoken to its
    /// end.
    pub async fn answer_pushed(
        self: &Arc<Self>,
        intent: Intent,
        label: String,
        still: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> bool {
        let session = self.clone();
        // On its own task, as `say`: a caller that stops waiting does not cut the answer short.
        tokio::spawn(async move { session.push_answer(intent, label, still).await }).await.unwrap_or(false)
    }

    async fn push_answer(
        self: Arc<Self>,
        intent: Intent,
        label: String,
        still: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> bool {
        let Some(skill) = self.deps.skills.router.implementation(&intent) else { return false };
        let started = self
            .ask_by_push(&label, label.clone(), |inner, r#ref, request| {
                if !still() {
                    self.send_empty_response(r#ref, request, Vec::new());
                    self.end_trip(inner, r#ref, RequestStatus::Silent, Some("no longer wanted"), None);
                    return None;
                }
                let mut options = self.answer_options(inner, r#ref, request);
                // The outcome asks the station to listen when the conversation goes on (apply_outcome).
                options.listen = ListenMode::Never;
                options.hold_response_ms = 0;
                options.deferrable = false;
                let answer = self.start_answer(inner, options);
                // Our own words in their time (a push nobody asked for): nothing here goes on to Yandex.
                let context = self.execution_context(inner, "", request, answer.token(), None);
                Some((answer, context, request.clone()))
            })
            .await
            .flatten();
        let Some((answer, context, request)) = started else { return false };
        let session = self.clone();
        let phrases_answer = answer.clone();
        let phrases: PhraseStream = generate(move |y| async move {
            let outcome = match skill.execute(&intent, &context).await {
                Ok(outcome) => outcome,
                Err(error) => return y.send(Err(error)).await,
            };
            let mut phrases = session.apply_outcome(&phrases_answer, &request, "", outcome, None);
            while let Some(phrase) = phrases.next().await {
                y.send(phrase).await;
            }
        });
        // A push answer has no question behind it: the household's language.
        let parts = self.with_errors(&answer, phrases, crate::locale::of_phrase(None, None, ""));
        self.play_answer(answer, parts, label).await == SayOutcome::Answer(AnswerOutcome::Spoken)
    }

    /// Words run in their time as if said now (a delayed command, skills/own/later_skill.rs): the station is asked by
    /// a push, and its request is served as these words — the same routes, rules and answers. False when it did not
    /// call back.
    pub async fn run_words(self: &Arc<Self>, text: String) -> bool {
        let session = self.clone();
        tokio::spawn(async move {
            let label = format!("отложенное «{text}»");
            session
                .ask_by_push(&label, text.clone(), |inner, r#ref, request| {
                    session.handle_request(inner, r#ref, request, &text, false)
                })
                .await
                .is_some()
        })
        .await
        .unwrap_or(false)
    }

    /// The person's words are being heard now: a voice request still listening with words in it (without interim
    /// recognition, any still listening), or one being recognized — the turn timer waits for them.
    pub fn hearing(&self) -> bool {
        use super::voice_request::VoiceState;
        let interim = self.deps.config.partial_interval_ms > 0;
        let inner = self.lock();
        inner.voice_requests.iter().any(|voice| match voice.state {
            VoiceState::Recognizing => true,
            VoiceState::Listening => !interim || !voice.interim.text().is_empty(),
            VoiceState::Done => false,
        })
    }

    /// An activator's word (src/activator): the station is asked to listen as by its button, and the request it
    /// begins takes the sound before the word. Not while it listens, nor right after it began a request (its own wake
    /// word came first); while it speaks, the word interrupts — the button does. Asked once more when no request came
    /// within `confirm_ms` (live, one word in six had none).
    pub fn wake_by_activator(self: &Arc<Self>, wake: Wake, starter: Starter) -> BoxFuture<'static, WakeOutcome> {
        let session = self.clone();
        async move {
            let (started, mut told) = oneshot::channel();
            let asked_at_ms = now_ms();
            let confirm_ms = confirm_ms(load());
            {
                let mut inner = session.lock();
                if let Some(reason) = wake_refused(&inner, asked_at_ms) {
                    return WakeOutcome::Skipped(reason);
                }
                let until_ms = asked_at_ms + WAKE_PENDING_MS.max(2 * confirm_ms + WAKE_YIELD_MS);
                inner.pending_wake = Some(PendingWake { wake, asked_at_ms, until_ms, started: Some(started) });
            }
            let confirm = Duration::from_millis(confirm_ms);
            for attempt in 1..=2 {
                if let Err(error) = starter().await {
                    session.drop_wake(asked_at_ms);
                    return WakeOutcome::Failed(error);
                }
                match tokio::time::timeout(confirm, &mut told).await {
                    Ok(Ok(outcome)) => return outcome,
                    Ok(Err(_)) => return WakeOutcome::Failed(crate::tr!(services::speaker_disconnected)),
                    Err(_) if attempt == 1 => {
                        // Begun meanwhile (the word's or another): its word comes; else the station is asked again.
                        if !session.waits_for(asked_at_ms) {
                            return match tokio::time::timeout(confirm, &mut told).await {
                                Ok(Ok(outcome)) => outcome,
                                _ => WakeOutcome::Skipped(crate::tr!(services::speaker_began_another)),
                            };
                        }
                        session.note(
                            "activatorRetry",
                            &format!("no request within {confirm_ms} ms of the word: the station is asked again"),
                            None,
                        );
                    }
                    Err(_) => {}
                }
            }
            session.drop_wake(asked_at_ms);
            session.note("activatorLost", "the station began no request for the word", None);
            WakeOutcome::Failed(crate::tr!(services::speaker_did_not_start))
        }
        .boxed()
    }

    /// The word asked at `asked_at_ms` still waits for its request, nothing listens yet, and no request began since it
    /// asked (one that went to Yandex whole takes no word, but it is the station listening all the same).
    fn waits_for(&self, asked_at_ms: u64) -> bool {
        let inner = self.lock();
        inner.pending_wake.as_ref().is_some_and(|pending| pending.asked_at_ms == asked_at_ms)
            && inner.last_voice_at_ms < asked_at_ms
            && !inner.voice_requests.iter().any(|voice| voice.state == super::voice_request::VoiceState::Listening)
    }

    /// The word a request that begins now is of (src/activator): «activation directive», soon after the word. Any
    /// other request is not the word's, and the word waiting is told so.
    fn take_wake(&self, inner: &mut Inner, request: &AliceRequest, now: u64) -> Option<PendingWake> {
        let mut pending = inner.pending_wake.take()?;
        if request.activation_type.as_deref() == Some("directive") && now <= pending.until_ms {
            return Some(pending);
        }
        pending.tell(WakeOutcome::Skipped(crate::tr!(services::speaker_began_another)));
        None
    }

    /// The word asked at `asked_at_ms` waits no more.
    fn drop_wake(&self, asked_at_ms: u64) {
        let mut inner = self.lock();
        if inner.pending_wake.as_ref().is_some_and(|pending| pending.asked_at_ms == asked_at_ms) {
            inner.pending_wake = None;
        }
    }

    /// The station's player plays, as it last said (its device state in a request).
    pub fn playing(&self) -> bool {
        self.deps.skills.player_memory.get(&self.device_tag).is_some_and(|player| player.playing)
    }

    /// An alarm or a timer of ours rings on the station now.
    pub fn ringing(&self) -> bool {
        self.deps.skills.ringing_now(&self.device_tag, None, now_ms())
    }

    /// Someone is with the station: it rings, words are being heard, or a conversation goes on (a game, a question) —
    /// speech by a plugin's schedule waits (plugins/schedule.rs).
    pub fn busy(&self) -> bool {
        let talking = self.lock().continuation.is_some_and(|continuation| continuation.until > now_ms());
        talking || self.ringing() || self.hearing()
    }

    /// The station's time zone as it said it.
    pub fn zone(&self) -> Option<String> {
        self.lock().client_info.as_ref().and_then(|info| info.timezone.clone())
    }

    /// Asks the station by a push to call back and answers its request with `answer`, under the session's state. The
    /// station ignores speech for a request it never sent (live: /say "spoken", the station silent); as Yandex rings
    /// a reminder, a push makes the station ask, and our words are the answer to that request. None when no
    /// callback came: the trip `asked` ends failed.
    async fn ask_by_push<R>(
        &self,
        label: &str,
        asked: String,
        answer: impl FnOnce(&mut Inner, &str, &AliceRequest) -> R,
    ) -> Option<R> {
        let id = new_message_id();
        let trip = self.deps.requests.as_ref().map(|requests| {
            requests.begin(RequestStart {
                device: self.device_tag.clone(),
                session: Some(self.id.clone()),
                kind: RequestKind::Say,
                text: Some(asked),
                parent: None,
            })
        });
        let (resolve, called_back) = oneshot::channel::<SayCallback>();
        {
            let mut inner = self.lock();
            inner.pending_says.push((id.clone(), resolve));
            let mut payload = Map::new();
            payload.insert("id".into(), json!(id));
            let directive = Directive {
                r#type: DirectiveType::ServerAction,
                name: SAY_CALLBACK.clone(),
                analytics_type: Some(SAY_CALLBACK.clone()),
                payload: Some(payload),
                typed_payload: None,
                is_led_silent: Some(true),
                ignore_answer: None,
            };
            self.send(&ServerMessage::Push { id: id.clone(), directive }, false);
        }
        let callback = match tokio::time::timeout(Duration::from_millis(SAY_CALLBACK_MS), called_back).await {
            Ok(Ok(callback)) => Some(callback),
            _ => None,
        };
        let mut inner = self.lock();
        inner.pending_says.retain(|(pending, _)| *pending != id);
        let Some((r#ref, request)) = callback else {
            self.note(
                "sayFailed",
                &format!("{label}: no {} from the station in {SAY_CALLBACK_MS} ms", *SAY_CALLBACK),
                Some(json!({ "id": id })),
            );
            if let Some(trip) = trip {
                trip.finish(
                    RequestStatus::Failed,
                    Some(&format!("no callback from the station in {SAY_CALLBACK_MS} ms")),
                    None,
                );
            }
            return None;
        };
        if let Some(trip) = trip {
            Self::set_trip(&mut inner, &r#ref, trip);
        }
        Some(answer(&mut inner, &r#ref, &request))
    }

    /// A command of ours nobody asked for (the player's retry through the gateway, stage 5а): pushed, and the station
    /// calls back for it as for our speech.
    pub fn push(&self, directive: Directive) {
        self.note("push", &directive.name, None);
        self.send(&ServerMessage::Push { id: new_message_id(), directive }, false);
    }

    /// The station's callback to our push: the speech waiting under its id (the oldest, when it brings none).
    pub fn on_say_callback(&self, inner: &mut Inner, r#ref: &str, request: &AliceRequest) {
        let id = match request.event.payload.as_ref().and_then(|payload| payload.get("id")) {
            Some(Value::String(id)) => id.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        let index = inner
            .pending_says
            .iter()
            .position(|(pending, _)| *pending == id)
            .or_else(|| (!inner.pending_says.is_empty()).then_some(0));
        let Some(index) = index else {
            self.note(
                "callback",
                &format!("{}: no speech waits for it (late or repeated), an empty response", *SAY_CALLBACK),
                None,
            );
            return self.send_empty_response(r#ref, request, Vec::new());
        };
        let (_, resolve) = inner.pending_says.remove(index);
        // The speech stopped waiting a moment ago (its time ran out and it has not yet taken its entry back): the
        // late callback gets its empty response, as in the TS, where the speech's give-up and its entry's removal
        // came before any frame.
        if resolve.send((r#ref.to_string(), request.clone())).is_err() {
            self.note(
                "callback",
                &format!("{}: its speech no longer waits for it (late), an empty response", *SAY_CALLBACK),
                None,
            );
            self.send_empty_response(r#ref, request, Vec::new());
        }
    }

    /// Debug API: synthesizes a text through Yandex without playing it, to check the speech session silently. On
    /// its own task, as `say`: a caller that leaves does not cut the phrase short.
    pub async fn synthesize_only(self: &Arc<Self>, text: &str) -> anyhow::Result<SynthesisCheck> {
        let session = self.clone();
        let text = text.to_string();
        tokio::spawn(async move { session.check_synthesis(&text).await })
            .await
            .unwrap_or_else(|error| Err(anyhow::anyhow!("the check failed: {error}")))
    }

    async fn check_synthesis(&self, text: &str) -> anyhow::Result<SynthesisCheck> {
        let started = Instant::now();
        let synthesize = {
            let inner = self.lock();
            self.synthesizer(&inner)
        };
        let cancel = CancellationToken::new();
        let timeout = cancel.clone();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            timeout.cancel();
        });
        let synthesis = synthesize(text.to_string(), cancel).await;
        let first_audio_ms = started.elapsed().as_millis() as u64;
        let synthesis = match synthesis {
            Ok(synthesis) => synthesis,
            Err(error) => {
                timer.abort();
                return Err(error);
            }
        };
        let mut joiner = OggOpusJoiner::new();
        let _ = joiner.begin_segment();
        let mut bytes = 0;
        let mut audio = synthesis.audio;
        while let Some(chunk) = audio.next().await {
            let chunk = chunk?;
            bytes += chunk.len();
            joiner.push(&chunk)?;
        }
        timer.abort();
        let check = SynthesisCheck {
            format: synthesis.format,
            bytes,
            audio_ms: joiner.duration_ms(),
            first_audio_ms,
            total_ms: started.elapsed().as_millis() as u64,
        };
        self.note(
            "ttsCheck",
            &format!(
                "\"{text}\": {} bytes, {:.1}s of audio, first audio +{}ms",
                check.bytes,
                check.audio_ms as f64 / 1000.0,
                check.first_audio_ms
            ),
            None,
        );
        Ok(check)
    }

    // ---------------------------------------------------------------- inbound

    fn on_message(self: &Arc<Self>, frame: Bytes, is_binary: bool) {
        let mut inner = self.lock();
        let handled = if !is_binary {
            self.on_text_frame(&mut inner, &String::from_utf8_lossy(&frame));
            Ok(())
        } else if AapiCodec::is_aapi_frame(&frame) {
            self.on_proto_frame(&mut inner, frame.clone())
        } else {
            self.on_stream_frame(&mut inner, &frame)
        };
        if let Err(error) = handled {
            let message = format!("{error:#}");
            tracing::error!(target: "session", "Session {} cannot handle frame ({} bytes): {message}", tag8(&self.id), frame.len());
            let head = &frame[..frame.len().min(256)];
            self.note("frameError", &message, Some(json!({ "frame": bytes_value(head) })));
        }
    }

    fn on_text_frame(&self, inner: &mut Inner, text: &str) {
        if inner.wire.is_none() {
            inner.wire = Some(WireFormat::Json);
        }
        if !inner.json_warned {
            inner.json_warned = true;
            tracing::warn!(target: "session", "Session {} station speaks the legacy JSON protocol, which is not supported yet", tag8(&self.id));
        }
        let parsed = serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_string()));
        self.record(EventDirection::In, "json", None, Some(&parsed), false);
    }

    fn on_proto_frame(self: &Arc<Self>, inner: &mut Inner, frame: Bytes) -> anyhow::Result<()> {
        if inner.wire.is_none() {
            inner.wire = Some(WireFormat::Aapi);
        }
        let decoded = self.deps.codec.decode_client(&frame).map_err(|error| anyhow::anyhow!("{error}"))?;
        let message = decoded.message;
        if let ClientMessage::Event(event) = &message {
            match event {
                // Kept whole: the tokens in it are not in our schema, and our session with Yandex repeats it.
                ClientEvent::SynchronizeState { .. } => inner.synchronize_state = Some(frame.clone()),
                ClientEvent::VoiceInput { header, .. } => {
                    Self::keep_request_frame(inner, &header.message_id, FrameKind::VoiceInput, &frame)
                }
                ClientEvent::TextInput { header, .. } => {
                    Self::keep_request_frame(inner, &header.message_id, FrameKind::TextInput, &frame)
                }
                _ => {}
            }
        }
        let kind = match &message {
            ClientMessage::StreamControl(_) => "streamControl",
            ClientMessage::Event(event) => event.kind(),
        };
        self.record(EventDirection::In, kind, Some(summarize_client(&message)), Some(&decoded.decoded), false);
        if self.to_yandex(inner, &message, &frame) {
            return Ok(());
        }
        self.dispatch(inner, message, frame);
        Ok(())
    }

    fn keep_request_frame(inner: &mut Inner, message_id: &str, kind: FrameKind, frame: &Bytes) {
        let kept = RequestFrame {
            message_id: message_id.to_string(),
            kind,
            frame: frame.clone(),
            audio: None,
            spotter_end_chunk: None,
            stream_id: None,
        };
        match inner.request_frames.iter_mut().find(|known| known.message_id == message_id) {
            Some(known) => *known = kept,
            None => inner.request_frames.push(kept),
        }
        while inner.request_frames.len() > KEPT_REQUESTS {
            inner.request_frames.remove(0);
        }
    }

    /// The station's frames about what Yandex started go back to Yandex as they are: sync push responses, acks and
    /// playback states of its pushes and answers, the streams of a music recognition. True when sent there.
    fn to_yandex(self: &Arc<Self>, inner: &mut Inner, message: &ClientMessage, frame: &Bytes) -> bool {
        let Some(yandex) = inner.yandex.clone() else { return false };
        let event = match message {
            ClientMessage::StreamControl(control) => {
                if !inner.forwarded_streams.contains(&control.stream_id) {
                    return false;
                }
                if control.action == StreamAction::Close {
                    inner.forwarded_streams.remove(&control.stream_id);
                }
                if let Some(held) = inner.held_voice.as_mut().filter(|held| held.stream_id == Some(control.stream_id)) {
                    held.frames.push(frame.clone());
                    return true;
                }
                return yandex.send(frame.clone(), "streamControl");
            }
            ClientMessage::Event(event) => event,
        };
        match event {
            ClientEvent::Unknown { name, .. } if name == "syncPushResponse" => {
                yandex.send(frame.clone(), "syncPushResponse")
            }
            ClientEvent::Ack { received_message_id: Some(received), .. } if inner.yandex_ids.contains(received) => {
                yandex.send(frame.clone(), "ack")
            }
            ClientEvent::TtsUpdateState { request_message_id: Some(r#ref), .. } if inner.yandex_ids.contains(r#ref) => {
                yandex.send(frame.clone(), "ttsUpdateState")
            }
            ClientEvent::Unknown { name, header, .. } if name == "musicInput" => {
                // The music recognizer Yandex started: the station's recording and its stream go to Yandex.
                if let Some(stream_id) = header.stream_id {
                    Self::forward_stream(inner, stream_id);
                }
                self.relay_yandex(
                    inner,
                    None,
                    &header.message_id,
                    vec![frame.clone()],
                    CapabilityName::MusicRecognition,
                    "music recognition",
                    NO_EVENTS,
                    "musicInput",
                    false,
                    false,
                );
                true
            }
            _ => false,
        }
    }

    fn on_stream_frame(self: &Arc<Self>, inner: &mut Inner, frame: &Bytes) -> anyhow::Result<()> {
        if frame.len() < 4 {
            anyhow::bail!("stream frame shorter than its 4-byte stream id");
        }
        let stream_id = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let payload = &frame[4..];
        if inner.forwarded_streams.contains(&stream_id) {
            if let Some(held) = inner.held_voice.as_mut().filter(|held| held.stream_id == Some(stream_id)) {
                held.frames.push(frame.clone());
            } else if let Some(yandex) = &inner.yandex {
                yandex.send(frame.clone(), "audio");
            }
            return Ok(());
        }
        if let Some(key) = inner.voice_by_stream(stream_id).map(|voice| VoiceKey { stream_id, serial: voice.serial }) {
            if let Some((voice, raw)) = inner.voice_and_raw(key) {
                voice.append(payload, raw);
            }
            self.flush_voice(inner, key);
            return Ok(());
        }
        if let Some(log) = inner.spotter_logs.iter_mut().find(|log| log.stream_id == stream_id) {
            if log.bytes + payload.len() <= MAX_SPOTTER_LOG_BYTES {
                log.chunks.push(Bytes::copy_from_slice(payload));
            }
            log.bytes += payload.len();
            return Ok(());
        }
        if inner.orphan_streams.insert(stream_id) {
            self.note("orphanStream", &format!("audio for stream {stream_id} without an open voice request"), None);
        }
        Ok(())
    }

    /// What the speech pipeline found in the audio queued so far: the speech's start, the end, a failure.
    fn flush_voice(self: &Arc<Self>, inner: &mut Inner, key: VoiceKey) {
        let Some(voice) = inner.voice(key) else { return };
        let events = voice.speech.flush();
        for event in events {
            match event {
                SpeechEvent::SpeechStart { at_ms } => {
                    if let Some(voice) = inner.voice(key) {
                        voice.timeline.mark("speechStart");
                        tracing::debug!(target: "session", "voice {}: speech starts at {}s of audio", voice.tag(), seconds(at_ms));
                    }
                }
                SpeechEvent::End { reason, .. } => self.complete_voice(inner, key, reason.as_str()),
                SpeechEvent::Error(error) => {
                    if let Some(voice) = inner.voice(key) {
                        voice.error = Some(format!("speech: {error}"));
                    }
                    self.complete_voice(inner, key, "speechError");
                }
            }
        }
    }

    fn dispatch(self: &Arc<Self>, inner: &mut Inner, message: ClientMessage, frame: Bytes) {
        let event = match message {
            ClientMessage::StreamControl(control) => return self.on_stream_control(inner, &control),
            ClientMessage::Event(event) => event,
        };
        match event {
            ClientEvent::SynchronizeState { header, application, .. } => {
                inner.client_info = application;
                self.send(
                    &ServerMessage::SynchronizeStateResponse { r#ref: header.message_id, session_id: self.id.clone() },
                    false,
                );
                let info = inner.client_info.clone();
                self.deps.skills.prepare(info.as_ref().and_then(|info| info.timezone.as_deref()));
                self.deps.events.emit(GatewayEvent::StationSynced {
                    device_tag: self.device_tag.clone(),
                    device_model: info.as_ref().and_then(|info| info.device_model.clone()),
                    device_color: info.as_ref().and_then(|info| info.device_color.clone()),
                    firmware: info.as_ref().and_then(|info| info.firmware_version.clone()),
                });
                self.open_yandex(inner);
            }
            ClientEvent::VoiceInput { header, request } => {
                (inner.talked, inner.only_logs) = (true, false);
                self.remember_player(&request);
                // Nothing here recognises speech (a station's gateway with no computer and no cloud): the request
                // goes to Yandex whole, voice and all, as in «Яндекс» — closed with an empty answer, the station fell
                // silent (live, 07.11). So does one in a home whose person chose Yandex to recognise speech, while
                // Yandex can be reached: it tells the words, and our router answers (docs/plans/hub-and-devices.md,
                // stage 5).
                let to_yandex = !self.deps.speech.recognition_enabled() || self.yandex_hears(inner);
                if to_yandex && inner.yandex.is_some() {
                    // A request begun all the same: an activator's word waiting for one must not ask the station again
                    // (`waits_for`) — a second press into a listening Alice cut the first (clean-path check 18.11, 21).
                    let now = now_ms();
                    inner.last_voice_at_ms = now;
                    // The word is told its request began all the same: Yandex hears it, the station listens. Where our
                    // router answers what Yandex heard, the word's character does.
                    if let Some(mut pending) = self.take_wake(inner, &request, now) {
                        self.note(
                            "activatorWake",
                            &format!(
                                "«{}» ({:.2}) of {}: the station listens, Yandex hears it",
                                pending.wake.title, pending.wake.score, pending.wake.app
                            ),
                            Some(json!({
                                "app": pending.wake.app,
                                "word": pending.wake.word,
                                "score": pending.wake.score,
                                "askedMs": now.saturating_sub(pending.asked_at_ms),
                            })),
                        );
                        inner.began_by(&header.message_id, pending.wake.activation());
                        pending.tell(WakeOutcome::Started);
                    }
                    return self.voice_to_yandex(inner, header, request, frame);
                }
                self.start_voice(inner, header, request);
            }
            ClientEvent::TextInput { header, request } => {
                (inner.talked, inner.only_logs) = (true, false);
                if !is_player_continue(&request) {
                    self.remember_player(&request);
                }
                self.on_text_input(inner, header, request, frame);
            }
            ClientEvent::LogSpotter { header, format, transcript, firmware, .. } => {
                inner.only_logs = !inner.talked;
                // Its firmware is said here alone: kept with its record, a change of it is an update.
                if firmware.is_some() {
                    self.deps.events.emit(GatewayEvent::StationSynced {
                        device_tag: self.device_tag.clone(),
                        device_model: None,
                        device_color: None,
                        firmware: firmware.clone(),
                    });
                }
                if let Some(stream_id) = header.stream_id {
                    inner.spotter_logs.retain(|log| log.stream_id != stream_id);
                    inner.spotter_logs.push(SpotterLog {
                        stream_id,
                        format,
                        transcript,
                        time: clock_tag(),
                        chunks: Vec::new(),
                        bytes: 0,
                    });
                }
                self.send(&ServerMessage::LogAck { r#ref: header.message_id }, false);
            }
            // Without the ack the station keeps resending the statistics.
            ClientEvent::RequestStat { header, request_message_id, error } => {
                self.send(&ServerMessage::RequestStatAck { r#ref: header.message_id }, false);
                if let (Some(r#ref), Some(error)) = (request_message_id.as_deref(), error.as_deref()) {
                    self.on_station_error(inner, r#ref, error);
                }
            }
            ClientEvent::CancelRequest { request_message_id, reason, .. } => {
                let reason = format!("cancel:{}", name_of(reason));
                let player = request_message_id.as_deref().and_then(|r#ref| {
                    inner.player_relays.iter().find(|(id, _)| id == r#ref).map(|(_, relay)| relay.clone())
                });
                if let Some(player) = player {
                    return player.cancel(&reason);
                }
                let r#ref = request_message_id.as_deref().filter(|r#ref| !r#ref.is_empty());
                if let Some(answer) = &inner.answer {
                    if r#ref.is_none_or(|r#ref| answer.options.r#ref == r#ref) {
                        answer.cancel(&reason);
                    }
                }
                for deferred in inner.deferred.iter().filter(|answer| r#ref == Some(answer.options.r#ref.as_str())) {
                    deferred.cancel(&reason);
                }
                if let Some(relay) = &inner.yandex_relay {
                    relay.cancel(&reason);
                }
                if inner.held_voice.as_ref().is_some_and(|held| r#ref.is_none_or(|r#ref| held.message_id == r#ref)) {
                    self.drop_held_voice(inner, RequestStatus::Cancelled, &reason);
                }
                self.cancel_voice(inner, r#ref, &reason);
            }
            ClientEvent::TtsGenerate { header, text, .. } => {
                // The station asks to speak a text itself (vocalize, alice-say.py): TtsSpeak and audio, no
                // AliceResponse.
                self.begin_trip(inner, &header.message_id, RequestKind::Say, Some(&text));
                let answer = self.start_answer(inner, SpokenAnswerOptions::speech_only(&header.message_id));
                let label = format!("TtsGenerate \"{text}\"");
                self.spawn_answer(answer, single(text), label);
            }
            // ack, ping, matchedUser, ttsUpdateState, unknown: journal only for now
            _ => {}
        }
    }

    fn on_stream_control(self: &Arc<Self>, inner: &mut Inner, control: &StreamControlEvent) {
        let close = control.action == StreamAction::Close;
        let reason = control.reason.map_or_else(|| "ok".to_string(), name_of);
        if close && inner.spotter_logs.iter().any(|log| log.stream_id == control.stream_id) {
            return self.save_spotter_log(inner, control.stream_id);
        }
        if close {
            if let Some(answer) = inner.answer.clone().filter(|answer| answer.stream_id() == Some(control.stream_id)) {
                let reason = format!("station:{reason}");
                if control.reason == Some(CloseReason::Cancel) || !answer.options.deferrable {
                    return answer.cancel(&reason);
                }
                // The station closes the stream of an answer it gave up on, and says why just after (requestStat:
                // 5 ms later on 06.11). Until then nothing goes to the stream; without a reason the answer stops.
                answer.station_closed_stream();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(STATION_REASON_WAIT_MS)).await;
                    if !answer.is_deferred() {
                        answer.cancel(&reason);
                    }
                });
                return;
            }
        }
        let Some(key) = inner
            .voice_by_stream(control.stream_id)
            .map(|voice| VoiceKey { stream_id: voice.stream_id, serial: voice.serial })
        else {
            return;
        };
        if control.action == StreamAction::SpotterEnd {
            if let Some((voice, raw)) = inner.voice_and_raw(key) {
                voice.mark_spotter_end(raw);
            }
            return self.flush_voice(inner, key);
        }
        if !close {
            return;
        }
        if let Some(voice) = inner.voice(key) {
            voice.station_closed = true;
        }
        if control.reason == Some(CloseReason::Cancel) {
            return self.abort_voice(inner, key, "station:cancel");
        }
        self.complete_voice(inner, key, &format!("station:{reason}"));
    }

    // ---------------------------------------------------------------- voice requests

    pub fn start_voice(self: &Arc<Self>, inner: &mut Inner, header: EventHeader, request: AliceRequest) {
        // A new request supersedes whatever the station asked before (a new wake word interrupts us).
        let previous: Vec<VoiceKey> = inner
            .voice_requests
            .iter()
            .map(|voice| VoiceKey { stream_id: voice.stream_id, serial: voice.serial })
            .collect();
        for key in previous {
            self.abort_voice(inner, key, "superseded");
        }
        if let Some(answer) = &inner.answer {
            answer.cancel("superseded");
        }
        if let Some(relay) = &inner.yandex_relay {
            relay.cancel("superseded");
        }

        let stream_id = header.stream_id.unwrap_or(1);
        let message_id = header.message_id.clone();
        self.send(
            &ServerMessage::InputStartAck {
                r#ref: message_id.clone(),
                request_start_time_us: (now_ms() * 1000) as i64,
            },
            false,
        );
        if request.activation_type.as_deref() == Some("auto_listening") && !self.follow_up_wanted(inner) {
            return self.dismiss_follow_up(inner, &message_id, &request, stream_id);
        }
        if let Some(own) = self.deps.voice.speaker().filter(|_| self.tts_provider() != TtsProvider::Yandex) {
            own.soon();
        }
        let now = now_ms();
        inner.last_voice_at_ms = now;
        let woken = self.take_wake(inner, &request, now);
        // The speech session opens while the user speaks, so the answer does not wait for it.
        if let Some(yandex) = &inner.yandex {
            yandex.warm_up();
        }
        if let Some(trip) = self.begin_trip(inner, &message_id, RequestKind::Voice, None) {
            trip.step(RequestPhase::Listen, Some(Place::Own), self.ear_name().as_deref());
        }

        let name = format!("{}_{}.in.ogg", clock_tag(), request_id_of(&request).unwrap_or(&message_id));
        let audio = self.journal.open_audio(&name);
        // The session's last wake word, else the station's typical one: after a restart or a reconnect, or with a
        // wake word of our own only, the session has heard none.
        let assumed = inner.last_gain_db.or_else(|| self.deps.speech.wake_word_gain(&self.device_tag));
        // The sound before an activator's word goes in front of the station's: the word in it picks the gain, and the
        // command starts where the word ended — as after the station's own wake word.
        let preroll = woken.as_ref().and_then(|pending| pending.wake.preroll());
        let mut speech = match &preroll {
            Some(_) => self.deps.speech.create_pipeline(Some("spotter"), assumed),
            None => self.deps.speech.create_pipeline(request.activation_type.as_deref(), assumed),
        };
        if let Some((pcm, word_end)) = &preroll {
            speech.push_pcm(&pcm[..*word_end]);
            speech.mark_spotter_end();
            speech.push_pcm(&pcm[*word_end..]);
        }
        let by_word = woken.map(|mut pending| {
            let wake = &pending.wake;
            let sound_ms = preroll.as_ref().map_or(0, |(pcm, _)| pcm.len() as u64 / 16);
            self.note(
                "activatorWake",
                &format!(
                    "«{}» ({:.2}) of {}: {sound_ms} ms of sound before the station's, the word ended {} ms before the request",
                    wake.title,
                    wake.score,
                    wake.app,
                    (now as i64).saturating_sub(wake.at_ms)
                ),
                Some(json!({
                    "app": wake.app,
                    "word": wake.word,
                    "score": wake.score,
                    "soundMs": sound_ms,
                    "askedMs": now.saturating_sub(pending.asked_at_ms),
                })),
            );
            let activation = wake.activation();
            pending.tell(WakeOutcome::Started);
            activation
        });
        let interim = InterimRecognition::new(self.interim_options());
        let serial = self.next_serial.fetch_add(1, Ordering::SeqCst);
        let activation = request.activation_type.clone();
        let mut voice = VoiceRequest::new(serial, message_id.clone(), stream_id, request, audio, speech, interim);
        if let Some(by_word) = by_word {
            inner.began_by(&message_id, by_word.clone());
            voice.activation = Some(by_word);
        }
        // Voice for Yandex (YANDEX_VOICE, a whisper): the station's audio as it came, until the route is decided.
        let keeps = !self.deps.skills.config.yandex_voice.is_empty() || self.deps.dialog.config.whisper_reply;
        if let Some(kept) = inner.request_frames.iter_mut().find(|kept| kept.message_id == message_id).filter(|_| keeps)
        {
            kept.audio = Some(Vec::new());
            kept.stream_id = Some(stream_id);
            voice.raw = true;
        }
        let key = VoiceKey { stream_id, serial };
        let timer = voice.timer.clone();
        let me = Arc::downgrade(self);
        let max_ms = self.deps.config.max_utterance_ms;
        tokio::spawn(async move {
            tokio::select! {
                _ = timer.cancelled() => {}
                _ = tokio::time::sleep(Duration::from_millis(max_ms)) => {
                    if let Some(session) = me.upgrade() {
                        let mut inner = session.lock();
                        session.complete_voice(&mut inner, key, "timeout");
                    }
                }
            }
        });
        let interval_ms = self.deps.config.partial_interval_ms;
        if interval_ms > 0 {
            let timer = voice.partial_timer.clone();
            let me = Arc::downgrade(self);
            tokio::spawn(async move {
                let period = Duration::from_millis(interval_ms);
                let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
                loop {
                    tokio::select! {
                        _ = timer.cancelled() => return,
                        _ = ticks.tick() => {}
                    }
                    let Some(session) = me.upgrade() else { return };
                    let mut inner = session.lock();
                    if let Some(voice) = inner.voice(key) {
                        Self::send_partial(&session, voice);
                    }
                    session.recognize_interim(&mut inner, key);
                }
            });
        }
        let tag = voice.tag();
        inner.voice_requests.retain(|known| known.stream_id != stream_id);
        inner.voice_requests.push(voice);
        tracing::info!(
            target: "session",
            "Session {} voice {tag}: started on stream {stream_id}, activation {}",
            tag8(&self.id),
            activation.as_deref().unwrap_or("?")
        );
    }

    /// Interim result with the text recognised so far. Without them the station closes its stream with NO_SPEECH
    /// ~5 s after VoiceInput; empty ones do not stop that even mid-sentence, the text does.
    fn send_partial(&self, voice: &mut VoiceRequest) {
        voice.partials += 1;
        let message = ServerMessage::AsrResult {
            r#ref: voice.message_id.clone(),
            text: voice.interim.text().to_string(),
            end_of_utt: false,
        };
        self.send(&message, true);
    }

    /// Interim recognition is a decision of the speech side; the session runs it, one request at a time. A cloud
    /// that hears gets one request after the end of speech, not one every half second: each costs (the owner's
    /// decision 2, docs/plans/speaker-alone.md).
    fn interim_options(&self) -> InterimOptions {
        let config = &self.deps.config;
        let interim = self.deps.speech.recognition_enabled() && self.deps.speech.at_home();
        InterimOptions {
            interval_ms: if interim { config.interim_interval_ms } else { 0 },
            quiet_speech: config.quiet_speech,
            quiet_end_ms: config.quiet_end_ms,
            unchanged_end_ms: config.unchanged_end_ms,
            stop_end_ms: config.stop_end_ms,
            guard_ms: self.deps.speech.config().endpoint.guard_ms,
        }
    }

    /// While the command is spoken, recognise it so far (or all audio after the wake word while VAD hears nothing).
    /// New text goes to the station at once; quiet speech that stopped changing ends the command.
    fn recognize_interim(self: &Arc<Self>, inner: &mut Inner, key: VoiceKey) {
        let Some(voice) = inner.voice(key) else { return };
        if voice.state != super::voice_request::VoiceState::Listening || voice.interim_abort.is_some() {
            return;
        }
        let Some(job) = voice.interim.next(&voice.speech) else { return };
        let number = self.next_serial.fetch_add(1, Ordering::SeqCst);
        let abort = voice.abort.child_token();
        voice.interim_abort = Some((number, abort.clone()));
        let extra = extra_wake_words(voice);
        let session = self.clone();
        tokio::spawn(async move {
            let recognized = session.deps.speech.recognize(&job.audio, &extra, &abort).await;
            let mut inner = session.lock();
            let Some(voice) = inner.voice(key) else { return };
            let listening = voice.state == super::voice_request::VoiceState::Listening;
            let mut end = None;
            match recognized {
                Ok(recognition) if listening => {
                    let stop = is_stop(&recognition.text);
                    let outcome = voice.interim.accept(&mut voice.speech, &job, &recognition.text, stop);
                    let source = if job.all_audio { "all audio " } else { "" };
                    let ended = outcome.end.map(|end| format!(", {}: end", end.describe())).unwrap_or_default();
                    let summary = format!(
                        "{} {source}{} at {}s of audio, {}ms{ended}",
                        voice.tag(),
                        heard(&recognition),
                        seconds(job.at_ms),
                        recognition.latency_ms
                    );
                    tracing::debug!(target: "session", "interim {summary}");
                    if outcome.changed {
                        session.send_partial(voice);
                        let text = voice.interim.text().to_string();
                        let message_id = voice.message_id.clone();
                        session.record(EventDirection::Note, "interimAsr", Some(summary), None, false);
                        if let Some(trip) = inner.trip(&message_id) {
                            trip.partial(&text);
                        }
                    } else {
                        session.record(EventDirection::Note, "interimAsr", Some(summary), None, false);
                    }
                    end = outcome.end;
                }
                Ok(_) => {}
                Err(error) => {
                    // Aborted by the final recognition or the end of the request: nothing to say.
                    if listening {
                        tracing::warn!(target: "session", "voice {}: interim recognition failed: {}", voice.tag(), describe(&error));
                    }
                }
            }
            if let Some(end) = end {
                session.complete_voice(&mut inner, key, end.outcome());
            }
            if let Some(voice) = inner.voice(key) {
                if voice.interim_abort.as_ref().is_some_and(|(running, _)| *running == number) {
                    voice.interim_abort = None;
                }
            }
        });
    }

    fn cancel_voice(self: &Arc<Self>, inner: &mut Inner, request_message_id: Option<&str>, reason: &str) {
        let keys: Vec<VoiceKey> = inner
            .voice_requests
            .iter()
            .filter(|voice| request_message_id.is_none_or(|r#ref| voice.message_id == r#ref))
            .map(|voice| VoiceKey { stream_id: voice.stream_id, serial: voice.serial })
            .collect();
        for key in keys {
            self.abort_voice(inner, key, reason);
        }
    }

    /// Listening is over (end of speech, no speech, the station closed its stream, safety timeout): recognise the
    /// command, then close the request in the order the station expects. Interim results keep going until the
    /// final AsrResult, so the station waits for recognition. The first stretch runs here, the rest in a task.
    fn complete_voice(self: &Arc<Self>, inner: &mut Inner, key: VoiceKey, outcome: &str) {
        let Some(voice) = inner.voice(key) else { return };
        if !voice.begin_recognition(outcome) {
            return;
        }
        // A station close can overtake audio that is still queued for VAD.
        self.flush_voice(inner, key);
        let enabled = self.deps.speech.recognition_enabled();
        // The gain an activator's sound gave is the app's channel's, not the station's stream's: not remembered.
        if let Some(picked) =
            inner.voice(key).filter(|voice| voice.activation.is_none()).and_then(|voice| voice.speech.picked_gain_db())
        {
            inner.last_gain_db = Some(picked);
            self.deps.speech.note_wake_word_gain(&self.device_tag, picked);
        }
        let Some(voice) = inner.voice(key) else { return };
        // Also after the station's own NO_SPEECH: it gives up on a timer, possibly mid-sentence. Quiet speech goes
        // to recognition whole: the VAD-cut audio would drop the quiet words.
        let audio = if voice.interim.quiet() { None } else { voice.speech.utterance_audio() };
        let message_id = voice.message_id.clone();
        if let Some(audio) = &audio {
            let file = self.save_recognition_audio(voice, "asr", audio);
            voice.utterance =
                Some(UtteranceView { from_ms: audio.from_ms, to_ms: audio.to_ms, gain_db: audio.gain_db, file });
            if enabled {
                voice.timeline.mark("asrStart");
            }
        }
        let cancel = voice.abort.clone();
        let extra = extra_wake_words(voice);
        if audio.is_some() && enabled {
            if let Some(trip) = inner.trip(&message_id) {
                trip.step(RequestPhase::Recognize, Some(Place::Own), self.ear_name().as_deref());
            }
        }
        let session = self.clone();
        let outcome = outcome.to_string();
        tokio::spawn(async move { session.recognize_voice(key, audio, extra, cancel, outcome).await });
    }

    /// The rest of `complete_voice`: recognition, then quiet speech's look at all the audio, then the answer.
    async fn recognize_voice(
        self: Arc<Self>,
        key: VoiceKey,
        audio: Option<UtteranceAudio>,
        extra: Vec<String>,
        cancel: CancellationToken,
        outcome: String,
    ) {
        let enabled = self.deps.speech.recognition_enabled();
        let mut failure: Option<anyhow::Error> = None;
        if let (Some(audio), true) = (&audio, enabled) {
            match self.deps.speech.recognize(audio, &extra, &cancel).await {
                Ok(recognition) => {
                    let mut inner = self.lock();
                    let Some(voice) = inner.voice(key) else { return };
                    voice.recognition = Some(recognition);
                    voice.timeline.mark("asrDone");
                }
                Err(error) => failure = Some(error),
            }
        }
        if failure.is_none() {
            let all = {
                let mut inner = self.lock();
                let Some(voice) = inner.voice(key) else { return };
                let heard_nothing = voice.recognition.as_ref().is_none_or(|recognition| recognition.text.is_empty());
                if heard_nothing && self.deps.config.quiet_speech && enabled {
                    self.prepare_all_audio(&mut inner, key, audio.as_ref())
                } else {
                    None
                }
            };
            if let Some((all, file)) = all {
                match self.deps.speech.recognize(&all, &extra, &cancel).await {
                    Ok(recognition) => {
                        let mut inner = self.lock();
                        let Some(voice) = inner.voice(key) else { return };
                        voice.all_audio = Some(AllAudio { recognition, from_ms: all.from_ms, to_ms: all.to_ms, file });
                        voice.timeline.mark("allAudioAsrDone");
                    }
                    Err(error) => failure = Some(error),
                }
            }
        }
        let mut inner = self.lock();
        let Some(voice) = inner.voice(key) else { return };
        if let Some(error) = failure {
            voice.error = Some(format!("recognition failed: {}", describe(&error)));
            tracing::warn!(target: "session", "voice {}: {}", voice.tag(), voice.error.as_deref().unwrap_or_default());
        }
        let recognition = match &voice.recognition {
            Some(recognition) if !recognition.text.is_empty() => Some(recognition.clone()),
            _ => voice.all_audio.as_ref().map(|all| all.recognition.clone()),
        };
        let restarted = recognition.as_ref().is_some_and(|recognition| recognition.restarted);
        let message_id = voice.message_id.clone();
        let raw = voice.raw;
        if restarted && raw {
            let kept = inner.request_frames.iter_mut().find(|kept| kept.message_id == message_id);
            if let Some(kept) = kept.filter(|kept| kept.audio.is_some()) {
                // The voice holds what came before the repeated wake word too: Yandex gets our text (live, 02.11:
                // «Алиса, стоп. Алиса, включи кино» as voice, Yandex heard «стоп»).
                kept.audio = None;
                let text = recognition.as_ref().map(|recognition| recognition.text.clone()).unwrap_or_default();
                self.note(
                    "voiceKept",
                    &format!("\"{text}\" follows a repeated wake word: Yandex gets the text, not the voice"),
                    None,
                );
            }
        }
        let heard = recognition.as_ref().and_then(|recognition| recognition.language.clone());
        let model = recognition.as_ref().and_then(|recognition| recognition.model_language.clone());
        let text = recognition.map(|recognition| recognition.text).unwrap_or_default();
        inner.phrase_language = Some(PhraseLanguage { text: text.clone(), heard, model, matched: None });
        self.answer_voice(&mut inner, key, &text);
        self.end_voice(&mut inner, key, &outcome);
    }

    /// Quiet speech, or no command in the VAD-cut audio: whispered or distant speech can sit below VAD's threshold
    /// even after the gain. All audio after the wake word goes to recognition; room noise comes back empty.
    fn prepare_all_audio(
        &self,
        inner: &mut Inner,
        key: VoiceKey,
        cut: Option<&UtteranceAudio>,
    ) -> Option<(UtteranceAudio, Option<String>)> {
        let voice = inner.voice(key)?;
        let audio = voice.speech.command_audio()?;
        if cut.is_some_and(|cut| audio.pcm.len() <= cut.pcm.len()) {
            return None;
        }
        let file = self.save_recognition_audio(voice, "asr-all", &audio);
        voice.timeline.mark("allAudioAsrStart");
        let message_id = voice.message_id.clone();
        if let Some(trip) = inner.trip(&message_id) {
            trip.step(RequestPhase::Recognize, Some(Place::Own), self.ear_name().as_deref());
        }
        Some((audio, file))
    }

    fn save_recognition_audio(&self, voice: &VoiceRequest, kind: &str, audio: &UtteranceAudio) -> Option<String> {
        let id = request_id_of(&voice.request).unwrap_or(&voice.message_id);
        let name = format!("{}_{id}.{kind}.wav", clock_tag());
        let file = self.journal.save_audio(&name, encode_wav(&audio.pcm, SPEECH_SAMPLE_RATE));
        file.map(|file| file.to_string_lossy().into_owned())
    }

    /// Final AsrResult, the stream close, spotter validation, then the spoken answer (its own timeline). With no
    /// command or no dialog the response is empty and the station goes idle.
    fn answer_voice(self: &Arc<Self>, inner: &mut Inner, key: VoiceKey, text: &str) {
        let Some(voice) = inner.voice(key) else { return };
        voice.stop_partials();
        let message_id = voice.message_id.clone();
        self.send(
            &ServerMessage::AsrResult { r#ref: message_id.clone(), text: text.to_string(), end_of_utt: true },
            false,
        );
        // The station keeps streaming until the server closes its input stream.
        if !voice.station_closed {
            self.send(&ServerMessage::StreamClose { stream_id: voice.stream_id, reason: CloseReason::Ok }, false);
        }
        if voice.request.enable_spotter_validation == Some(true) {
            self.send(&ServerMessage::SpotterValidation { r#ref: message_id.clone(), valid: true }, false);
        }
        let request = voice.request.clone();
        if !text.is_empty() {
            voice.timeline.mark("answerStart");
            // Heard only as quiet speech, or after a whispered wake word: a whisper gets a whisper back. Speech from
            // across the room is quiet too but keeps its pitch (live, 01.11: a distant «привет» was answered in a
            // whisper).
            let heard_whole = voice.recognition.as_ref().is_some_and(|recognition| !recognition.text.is_empty());
            let quiet = voice.interim.quiet()
                || (!heard_whole && voice.all_audio.as_ref().is_some_and(|all| !all.recognition.text.is_empty()));
            let whispered_wake = voice.speech.report().wake_word_dbfs.unwrap_or(0.0) <= WHISPERED_WAKE_DBFS;
            let mut whispered = false;
            if quiet || whispered_wake {
                let voicing = voice.speech.command_voicing();
                whispered = voicing.longest_run < VOICED_SPEECH_RUN;
                voice.voicing = Some(voicing);
            }
            if whispered {
                inner.whispered = Some(message_id.clone());
            }
            if let Some(trip) = inner.trip(&message_id) {
                trip.heard(text);
            }
            return self.handle_request(inner, &message_id, &request, text, false);
        }
        let error = voice.error.clone();
        let by_wake_word = request.activation_type.as_deref() == Some("spotter") || voice.activation.is_some();
        if by_wake_word && self.deps.skills.ringing_now(&self.device_tag, request.device_state.as_ref(), now_ms()) {
            // While its timer rings the station sends next to nothing (live, 02.11: «Алиса, стоп» at −70 dBFS, no
            // words): the wake word alone then means stop.
            voice.timeline.mark("answerStart");
            self.note("ringingStop", "no words while a timer or an alarm rings: taken for «стоп»", None);
            if let Some(trip) = inner.trip(&message_id) {
                trip.heard("Стоп.");
            }
            return self.handle_request(inner, &message_id, &request, "Стоп.", false);
        }
        voice.timeline.mark("responseSent");
        // Not recognised for want of a way out: the recorded phrase, not silence.
        let offline = error.is_some() && self.no_way_out(inner);
        if !(offline && self.answer_offline(inner, &message_id, &request)) {
            self.send_empty_response(&message_id, &request, Vec::new());
        }
        // Nothing after the wake word (or nothing recognised): the request ends without a word.
        let status = if error.is_some() { RequestStatus::Failed } else { RequestStatus::Silent };
        self.end_trip(inner, &message_id, status, error.as_deref(), None);
    }

    /// The station listens after an early response whenever should_listen was set before the text was known. If the
    /// finished answer did not ask for a follow-up (question mode, no question at the end), that listening ends at
    /// once: an empty result, the stream closed, an empty response.
    fn follow_up_wanted(&self, inner: &Inner) -> bool {
        match &inner.follow_up {
            Some(FollowUp::Answer(answer)) => answer.expects_follow_up(),
            Some(FollowUp::Listens(listens)) => *listens,
            None => false,
        }
    }

    fn dismiss_follow_up(&self, inner: &mut Inner, r#ref: &str, request: &AliceRequest, stream_id: u32) {
        inner.follow_up = None;
        // Its audio may still come: dropped without an orphan-stream note.
        inner.orphan_streams.insert(stream_id);
        self.send(&ServerMessage::AsrResult { r#ref: r#ref.to_string(), text: String::new(), end_of_utt: true }, false);
        self.send(&ServerMessage::StreamClose { stream_id, reason: CloseReason::Ok }, false);
        self.send_empty_response(r#ref, request, Vec::new());
        self.note(
            "followUpDismissed",
            &format!("listening after an answer that did not ask for it: request {} closed", tag8(r#ref)),
            None,
        );
    }

    /// A response without speech: nothing (the station goes idle) or commands alone.
    fn send_empty_response(&self, r#ref: &str, request: &AliceRequest, directives: Vec<Directive>) {
        let response = crate::gateway::protocol::protocol_types::AliceResponseModel {
            request_id: request_id_of(request).map_or_else(new_message_id, str::to_string),
            response_id: new_message_id(),
            sequence_number: request.sequence_number,
            dialog_id: request.dialog_id.clone(),
            directives,
            ..Default::default()
        };
        self.send(&ServerMessage::AliceResponse { r#ref: r#ref.to_string(), response }, false);
    }

    // ---------------------------------------------------------------- requests: our skills, the model, Yandex or "not yet"

    /// A recognised or typed request goes where the router sends it; each decision is journaled. The emergency words
    /// go first, past everything (rescue.rs).
    pub fn handle_request(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        waited: bool,
    ) {
        if let Some(rescue) = super::rescue::rescue_of(text) {
            return self.rescue(inner, r#ref, request, text, rescue);
        }
        // The answer to «Пока передавать вопросы Алисе?»: kept as «Когда кончился лимит»; «да» gives the question it
        // was asked for to Alice. Anything else is a new request, and the question is not asked again this pause.
        if let Some((question, until)) = inner.limit_question.take().filter(|(_, until)| *until > now_ms()) {
            let _ = until;
            match crate::dialog::llm::limits::yes_or_no(text) {
                Some(true) => {
                    self.deps.dialog.set_on_limit(OnLimit::Alice);
                    self.record(
                        EventDirection::Note,
                        "route",
                        Some(format!("«да»: while a limit is out, Alice answers; \"{question}\" → Yandex")),
                        Some(&json!({ "executor": "yandex", "why": "limit", "onLimit": "alice", "text": question })),
                        false,
                    );
                    if self.yandex_available(inner) {
                        return self.ask_yandex(inner, r#ref, request, &question, CapabilityName::Chat, true);
                    }
                    return self.say_words(
                        inner,
                        r#ref,
                        request,
                        text,
                        crate::tr!(services::all_right_but),
                        ListenMode::Never,
                    );
                }
                Some(false) => {
                    self.deps.dialog.set_on_limit(OnLimit::Say);
                    self.record(
                        EventDirection::Note,
                        "route",
                        Some("«нет»: while a limit is out, the station says when it renews".to_string()),
                        Some(&json!({ "why": "limit", "onLimit": "say" })),
                        false,
                    );
                    return self.say_words(
                        inner,
                        r#ref,
                        request,
                        text,
                        crate::tr!(services::all_right_i),
                        ListenMode::Never,
                    );
                }
                None => {}
            }
        }
        let router = self.deps.skills.router.clone();
        // A request an activator's word began, now with words: the word's character answers it — today the house's
        // from here on (src/activator, `WordCharacter`). A word heard in silence never gets here.
        if let (Some(activation), Some(characters)) = (inner.activation(r#ref), self.deps.characters.as_ref()) {
            if let Some(character) = activation.character.as_deref() {
                if characters.answer_as(character, &activation.title) {
                    self.note(
                        "activatorCharacter",
                        &format!("«{}» called {character}: the house's character from now on", activation.title),
                        Some(json!({ "word": activation.title, "character": character })),
                    );
                }
            }
        }
        let input = self.route_input(inner, r#ref, text, request);
        // Where the phrase came from: this station, by its wake word (or an activator's) or as the answer to its
        // question.
        if let Some(trip) = inner.trip(r#ref) {
            let who = input.principal.as_ref().map(|principal| principal.name.clone());
            trip.set_origin(self.origin(inner.activation(r#ref).as_ref(), request, text).by(who));
        }
        // «На компьютере …» (docs/plans/touch-voice.md): the computer's own part takes it before Yandex and the
        // station's routes, and says itself whether this station may command that screen.
        if let Some(thinking) = self.deps.thinking.clone().filter(|thinking| (thinking.calls)(text)) {
            self.record(
                EventDirection::Note,
                "route",
                Some(format!("the computer's part: \"{text}\"")),
                Some(&json!({ "executor": "part", "text": text })),
                false,
            );
            if let Some(trip) = inner.trip(r#ref) {
                trip.routed(None, "own");
            }
            return self.think(inner, r#ref, request, text, &thinking, Answering::Conversation);
        }
        // Right after connecting a request can come before our session with Yandex is up (live 02.11: «Кто сейчас
        // играет?» 80 ms early got «Этого я пока не умею»): what Yandex would take waits for the opening session.
        if let (false, Some(yandex), false) = (waited, inner.yandex.clone(), input.yandex_available) {
            let with_yandex = router.decide(&RouteInput { yandex_available: true, ..input.clone() });
            let to_yandex = match &with_yandex {
                Decision::YandexDialog { .. } | Decision::ModelAway => true,
                Decision::Intent { resolution, .. } => *resolution == Resolution::Yandex,
                _ => false,
            };
            if to_yandex {
                let session = self.clone();
                let (r#ref, request, text) = (r#ref.to_string(), request.clone(), text.to_string());
                tokio::spawn(async move {
                    yandex.ready(YANDEX_OPENING_WAIT_MS).await;
                    let mut inner = session.lock();
                    session.handle_request(&mut inner, &r#ref, &request, &text, true);
                });
                return;
            }
        }
        let decision = router.decide(&input);
        // A new request let go of Yandex's dialog; an answer of Yandex's opens it again if it asks.
        if !matches!(decision, Decision::YandexDialog { .. })
            && inner.continuation.is_some_and(|continuation| continuation.executor == RouteStep::Yandex)
        {
            inner.continuation = None;
        }
        // Thinking takes the station (docs/plans/thinking.md, «The station behind the door»): our skills' phrases and
        // the model's go to it plain (below), routed and journaled as today. Where the station's routes send a phrase
        // stays the station's: Yandex (its route, its own dialog going on, no model to ask in «Вместе»), a route that
        // is off; and what it asks about the model itself (its limit, its server).
        let thinking = self.deps.thinking.clone().filter(|thinking| (thinking.takes)());
        // The pack whose rule took the phrase says its language: the reply is said in it.
        if let Decision::Intent { language: Some(language), .. } = &decision {
            let known = inner.phrase_language.take().filter(|known| known.text == text);
            let (heard, model) = known.map(|known| (known.heard, known.model)).unwrap_or_default();
            let matched = Some(language.clone());
            inner.phrase_language = Some(PhraseLanguage { text: text.to_string(), heard, model, matched });
        }
        // The request's journal keeps the phrase's language (the event log's `phrase`).
        if let Some(trip) = inner.trip(r#ref) {
            trip.heard_in(&inner.language_of(text));
        }
        match decision {
            Decision::Intent { intent, source, rule, resolution, .. } => {
                self.record_route(text, intent.capability, &resolution, source.as_str(), rule);
                if let Some(trip) = inner.trip(r#ref) {
                    trip.routed(Some(intent.capability.as_str()), resolution.kind());
                    // An app's phrase (its quick rule is «plugin:<id>») that we serve: the journal names the app on
                    // the step it thinks in (docs/plans/start-desk.md, «Поставить на стол?»).
                    if let (Some(app), Resolution::Own(_)) =
                        (rule.and_then(|rule| rule.strip_prefix("plugin:")), &resolution)
                    {
                        trip.app_step(RequestPhase::Think, Some(Place::Own), None, app);
                    }
                }
                if let (Some(thinking), Resolution::Own(_)) = (&thinking, &resolution) {
                    // «стоп» with nothing else to stop: the answers still to be said later are not wanted either.
                    if intent.capability == CapabilityName::Playback && intent.action == "silence" {
                        for answer in &inner.deferred {
                            answer.cancel("«стоп»");
                        }
                    }
                    let info = intent.capability.info();
                    let early = !info.station && self.deps.dialog.config.early_response;
                    let answering = Answering::Skill { early, display: info.display };
                    return self.think(inner, r#ref, request, text, thinking, answering);
                }
                self.serve_intent(inner, r#ref, request, text, intent, resolution);
            }
            Decision::YandexDialog { capability } => {
                self.record_route(text, capability, &Resolution::Yandex, "continuation", None);
                if let Some(trip) = inner.trip(r#ref) {
                    trip.routed(Some(capability.as_str()), "yandex");
                }
                self.ask_yandex(inner, r#ref, request, text, capability, false);
            }
            Decision::Model { command: chosen, profile } => {
                // «Поставь таймер» → «На сколько?» → «На две минуты»: the answer needs the command's tools. So does the
                // answer to Thinking's question, which may be a command's too: its commands join the response.
                let answers_thinking = inner.thinking_asked.as_ref().is_some_and(|(_, until)| *until > now_ms());
                let command = chosen || inner.command_question_until > now_ms() || answers_thinking;
                inner.command_question_until = 0;
                let kind = if command { "a command: its choice first" } else { "a conversation" };
                let answering = if command && !chosen { ", answering its question" } else { "" };
                let profile_name = name_of(profile);
                self.record(
                    EventDirection::Note,
                    "route",
                    Some(format!("the model ({kind}{answering}, {profile_name}) \"{text}\"")),
                    Some(&json!({ "executor": "model", "command": command, "profile": profile_name, "text": text })),
                    false,
                );
                if let Some(trip) = inner.trip(r#ref) {
                    trip.routed(if command { None } else { Some("chat") }, "model");
                }
                // The profile's provider is out of its limit and nothing stands in for it (docs/plans/provider-limits.md):
                // in «Вместе», while the owner has not said, the station asks once a pause whether Alice may answer.
                if self.yandex_available(inner) && self.deps.dialog.on_limit() == OnLimit::Ask {
                    if let Some(cell) = self.deps.dialog.limit(profile) {
                        if let Some(limit) = cell.take_ask() {
                            let words = crate::dialog::llm::limits::ask_words_now(&limit, cell.title());
                            self.record(
                                EventDirection::Note,
                                "route",
                                Some(format!("{}: out of its limit, no backup — asked about Alice", cell.title())),
                                Some(&json!({ "executor": "own", "why": "limit", "text": text })),
                                false,
                            );
                            inner.limit_question = Some((text.to_string(), now_ms() + LIMIT_QUESTION_MS));
                            return self.say_words(inner, r#ref, request, text, words, ListenMode::Always);
                        }
                    }
                }
                // «Выход в интернет» (src/egress): the model goes through the person's server and that server does not
                // answer — Alice answers instead, while Yandex is here («Вместе»); without her the model's call says
                // «VPN не отвечает» at once (dialog/llm/llm_client.rs). Nothing goes out directly with the key.
                if self.yandex_available(inner) && self.brain_refused(profile) {
                    self.record(
                        EventDirection::Note,
                        "route",
                        Some(format!("the model's server does not answer (VPN): \"{text}\" → Yandex")),
                        Some(&json!({ "executor": "yandex", "why": "egress", "text": text })),
                        false,
                    );
                    return self.ask_yandex(inner, r#ref, request, text, CapabilityName::Chat, false);
                }
                if let Some(thinking) = &thinking {
                    let answering = if command { Answering::Command } else { Answering::Conversation };
                    return self.think(inner, r#ref, request, text, thinking, answering);
                }
                // A phrase about the works is read first: the layer does and says it (src/talk/reader.rs).
                if let Some(reader) = self.reader_for(text) {
                    return self.read_first(inner, r#ref, request, text, profile, command, reader);
                }
                if command {
                    return self.command_by_model(inner, r#ref, request, text, profile);
                }
                // A conversation with the model is a served chat request of ours; commands and tool calls count
                // where they land (record_route).
                self.deps.skills.stats.count(CapabilityName::Chat, Executor::Own);
                self.converse(inner, r#ref, request, text, profile);
            }
            // No model may be asked now (the helper with it away, no backup): in «Вместе» Alice answers instead of the
            // words (the owner, 15.11).
            Decision::ModelAway => {
                self.record_route(text, CapabilityName::Chat, &Resolution::Yandex, "model away", None);
                if let Some(trip) = inner.trip(r#ref) {
                    trip.routed(Some(CapabilityName::Chat.as_str()), "yandex");
                }
                self.ask_yandex(inner, r#ref, request, text, CapabilityName::Chat, false);
            }
            Decision::Unsupported { capability, reason } => {
                let resolution = Resolution::Unsupported { reason: reason.clone() };
                self.record_route(text, capability, &resolution, "model", None);
                if let Some(trip) = inner.trip(r#ref) {
                    trip.routed(Some(capability.as_str()), "unsupported");
                }
                self.say_unsupported(inner, r#ref, request, text, capability, &reason);
            }
        }
    }

    /// The emergency words: said what happens, then — once the station has said it — done: the station given back to
    /// Yandex (its voice, a reboot) or the mode «Яндекс».
    fn rescue(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        rescue: super::rescue::Rescue,
    ) {
        use super::rescue::Rescue;
        let can = match rescue {
            Rescue::GiveBack => self.deps.rescue.is_some(),
            Rescue::YandexMode => true,
        };
        let speech = match (rescue, can) {
            (Rescue::GiveBack, true) => {
                "Аварийный возврат: отдаю колонку Яндексу и перезагружаю её. Через минуту она заговорит как обычная Алиса."
            }
            (Rescue::GiveBack, false) => "Отсюда вернуть колонку не получится: это делают в пульте — «Вернуть к Яндексу».",
            (Rescue::YandexMode, _) => "Перевожу колонку в режим «Алиса»: дальше отвечает Яндекс, как до DuoWave. Вернуть — в пульте.",
        };
        self.record(
            EventDirection::Note,
            "rescue",
            Some(format!("{}: \"{text}\"{}", rescue.as_str(), if can { "" } else { " — no way to do it here" })),
            Some(&json!({ "rescue": rescue.as_str(), "text": text, "can": can })),
            false,
        );
        if let Some(trip) = inner.trip(r#ref) {
            trip.routed(Some("rescue"), "own");
        }
        let mut options = self.answer_options(inner, r#ref, request);
        options.listen = ListenMode::Never;
        let answer = self.start_answer(inner, options);
        let parts = self.with_errors(&answer, phrase_stream(split_phrases(speech)), inner.language_of(text));
        let actor = Some(crate::core::events::Actor::from(&self.speaker(text)));
        let session = self.clone();
        let question = text.to_string();
        tokio::spawn(async move {
            let said = answer.clone();
            session.play_answer(answer, parts, question).await;
            if !can {
                return;
            }
            // The words are out before anything changes: the station plays them first, then a moment more.
            let left = said.playback_left_ms(now_ms());
            tokio::time::sleep(Duration::from_millis(left + RESCUE_AFTER_MS)).await;
            let done = match rescue {
                Rescue::GiveBack => {
                    let Some(giver) = session.deps.rescue.clone() else { return };
                    let address = session.remote_address.clone();
                    tokio::task::spawn_blocking(move || giver.give_back(&address, actor))
                        .await
                        .map_err(|error| error.to_string())
                        .and_then(|result| result)
                }
                Rescue::YandexMode => {
                    session.deps.modes.switch(Some(&json!("relay")), actor).map(|_| ()).map_err(|error| error.message)
                }
            };
            match done {
                Ok(()) => tracing::warn!(target: "session", "emergency words: {} done", rescue.as_str()),
                Err(error) => {
                    tracing::error!(target: "session", "emergency words: {} failed: {error}", rescue.as_str())
                }
            }
        });
    }

    /// Where a phrase of this station came from: an activator's word (src/activator), the station's own wake word, or
    /// neither — the answer to its question. Its place with it (talk/place.rs): the project its words name, else the
    /// general chat of whoever said it.
    pub fn origin(&self, activation: Option<&Activation>, request: &AliceRequest, text: &str) -> crate::talk::Origin {
        let origin = match activation {
            Some(activation) => {
                crate::talk::Origin::station_word(&self.device_tag, &activation.title, activation.character.clone())
            }
            None => {
                crate::talk::Origin::station(&self.device_tag, request.activation_type.as_deref() == Some("spotter"))
            }
        };
        match &self.deps.talk {
            Some(talk) => talk.placed(origin, &self.speaker(text), text),
            None => origin,
        }
    }

    /// A skill's card, for the line under the answer in the chat.
    fn skill_card(&self, card: Option<serde_json::Value>) {
        if let Some(talk) = &self.deps.talk {
            talk.skill_card(&self.device_tag, None, card);
        }
    }

    /// The short memory a phrase of this station goes to: the station's own, or the project's its words named.
    fn talk_key(&self, text: &str) -> crate::dialog::TalkKey {
        match &self.deps.talk {
            Some(talk) => {
                let speaker = self.speaker(text);
                let origin = talk.placed(crate::talk::Origin::station(&self.device_tag, true), &speaker, text);
                talk.key_at(&origin, true, &speaker)
            }
            None => self.device_tag.as_str().into(),
        }
    }

    fn speaker(&self, text: &str) -> Principal {
        self.deps.household.speaker(Some(&SpeakerHint { device_tag: self.device_tag.clone(), text: text.to_string() }))
    }

    fn route_input(&self, inner: &Inner, r#ref: &str, text: &str, request: &AliceRequest) -> RouteInput {
        let now = now_ms();
        // What the station holds now — its player, its timers — for the panel between requests; where it is — its
        // time zone, where it fetches our /media — for Thinking, which hears no request of its own.
        self.deps.skills.note_device_state(&self.device_tag, request.device_state.as_ref(), now);
        self.deps.skills.note_device_context(
            &self.device_tag,
            crate::skills::DeviceContext {
                timezone: self.timezone(inner, request),
                media_base_url: self.deps.skills.media_base_url(self.host.as_deref()),
            },
        );
        RouteInput {
            text: text.to_string(),
            device_tag: self.device_tag.clone(),
            device_state: request.device_state.clone(),
            continuation: inner.continuation,
            yandex_available: self.yandex_available(inner),
            ringing: self.deps.skills.ringing_now(&self.device_tag, request.device_state.as_ref(), now),
            wake_word: inner.by_wake_word(r#ref, request),
            principal: Some(self.speaker(text)),
            model: ModelState {
                enabled: self.deps.dialog.enabled(),
                tools: self.deps.dialog.tools_enabled(),
                unreachable_fast: !self.deps.dialog.reachable(ModelProfile::Fast),
                unreachable_smart: !self.deps.dialog.reachable(ModelProfile::Smart),
                limited_fast: self.deps.dialog.limit(ModelProfile::Fast).is_some(),
                limited_smart: self.deps.dialog.limit(ModelProfile::Smart).is_some(),
                limit_to_alice: self.deps.dialog.on_limit() == OnLimit::Alice,
            },
            heard_language: inner.phrase_language(text).and_then(|known| known.heard.clone()),
            now,
        }
    }

    fn serve_intent(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        intent: Intent,
        resolution: Resolution,
    ) {
        // «стоп» with nothing else to stop: the answers still to be said later are not wanted either.
        if intent.capability == CapabilityName::Playback && intent.action == "silence" {
            for answer in &inner.deferred {
                answer.cancel("«стоп»");
            }
        }
        match resolution {
            Resolution::Own(skill) => self.run_own(inner, r#ref, request, text, intent, skill),
            Resolution::Yandex => {
                // A phrase read as another command goes to Yandex as that command (live: «Что дальше?» → «Не
                // поняла», «Мьют» → a song called so), as text: the voice says what Yandex misreads.
                let said = intent.params.get("yandexText").and_then(Value::as_str).unwrap_or(text).to_string();
                let text_only = said != text;
                self.ask_yandex(inner, r#ref, request, &said, intent.capability, text_only);
            }
            Resolution::Unsupported { reason } => {
                self.say_unsupported(inner, r#ref, request, text, intent.capability, &reason)
            }
        }
    }

    /// Our implementation: its commands and its speech in one answer. One that sends the station no commands
    /// (weather, news) and is slow to speak answers early with the jingle, as a conversation does. The skill runs
    /// behind the door (part Н): the session prepares it and puts what comes back into its answer (`door_answer`).
    fn run_own(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        intent: Intent,
        skill: Arc<dyn OwnSkill>,
    ) {
        let capability = intent.capability.info();
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(Place::Own), Some(capability.title));
        }
        let may_answer_early = !capability.station && self.deps.dialog.config.early_response;
        // tts_play_placeholder makes no sound on our station (live, with listen=false and true alike): the early
        // response only tells the station an answer is coming, so it does not ask to listen.
        let mut options = self.answer_options(inner, r#ref, request);
        options.listen = ListenMode::Never;
        let answer = self.start_answer(inner, options);
        let early = CancellationToken::new();
        if may_answer_early {
            let (early, answer) = (early.clone(), answer.clone());
            let wait = if capability.display { OWN_DISPLAY_EARLY_MS } else { OWN_EARLY_MS };
            tokio::spawn(async move {
                tokio::select! {
                    _ = early.cancelled() => {}
                    _ = tokio::time::sleep(Duration::from_millis(wait)) => answer.respond_early(),
                }
            });
        }
        let context = self.execution_context(inner, text, request, answer.token(), Some(intent.capability));
        let turn = self.door_turn(r#ref);
        let activation = inner.activation(r#ref);
        self.deps.door.prepare(
            &turn,
            crate::talk::thinking::Prepared {
                key: self.talk_key(text),
                context: self.words_context(inner, request),
                cancel: answer.token(),
                work: crate::talk::thinking::StationWork::Skill {
                    skill,
                    intent: intent.clone(),
                    context: Box::new(context),
                },
                wording: Some(self.wording(inner, r#ref)),
            },
        );
        let phrase = self.door_phrase(inner, &turn, request, text, activation.as_ref());
        let handoff = Handoff {
            r#ref: r#ref.to_string(),
            request: request.clone(),
            text: text.to_string(),
            capability: Arc::new(Mutex::new(intent.capability)),
        };
        let phrases =
            self.door_answer(None, &answer, turn, phrase, Some(handoff), Some((may_answer_early, early.clone())));
        let parts = self.with_errors(&answer, phrases, inner.language_of(text));
        let session = self.clone();
        let question = text.to_string();
        tokio::spawn(async move {
            session.play_answer(answer, parts, question).await;
            early.cancel();
        });
    }

    /// The request is Yandex's after all (nothing of ours for it, its route says so): with Yandex up, our answer ends
    /// silently and Yandex answers the request. False: Yandex is not there — our words are said.
    ///
    /// Our response may be out already (the jingle of a conversation, a slow model): what Yandex would play goes only
    /// with a response, and the station takes one for a request. Then it is asked by a push, as for a delayed command
    /// (`run_words`), and Yandex answers the request it makes.
    #[allow(clippy::too_many_arguments)]
    fn hand_to_yandex(
        self: &Arc<Self>,
        answer: &Arc<SpokenAnswer>,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        capability: CapabilityName,
        text_only: bool,
    ) -> bool {
        let mut inner = self.lock();
        if !self.yandex_available(&inner) {
            return false;
        }
        let late = answer.has_responded();
        answer.cancel(HANDED_TO_YANDEX);
        let how = if late { ", asked by a push: our response is out" } else { "" };
        self.note("toYandex", &format!("{capability}: Yandex answers{how}"), None);
        if !late {
            self.ask_yandex(&mut inner, r#ref, request, text, capability, text_only);
            return true;
        }
        let (session, text) = (self.clone(), text.to_string());
        tokio::spawn(async move {
            let label = format!("Yandex, «{text}»");
            session
                .ask_by_push(&label, text.clone(), |inner, r#ref, request| {
                    session.ask_yandex(inner, r#ref, request, &text, capability, true)
                })
                .await
        });
        true
    }

    /// An outcome's commands join the response; then its speech, or, for a lookup's data, the model's words for it
    /// (`on_data`: the model that called the tool goes on; otherwise a new answer with the data as facts).
    ///
    /// Private speech is said and kept nowhere (`only_say`).
    fn apply_outcome(
        self: &Arc<Self>,
        answer: &Arc<SpokenAnswer>,
        request: &AliceRequest,
        text: &str,
        outcome: Outcome,
        on_data: Option<Box<dyn FnOnce(String) -> PhraseStream + Send>>,
    ) -> PhraseStream {
        let Outcome {
            speech,
            phrases,
            commands,
            listen,
            data,
            continuation,
            record_audio,
            done,
            kept,
            on_spoken,
            to_yandex: _,
            card,
            private,
        } = outcome;
        self.skill_card(card);
        if let Some(on_spoken) = on_spoken {
            answer.after_spoken(on_spoken);
        }
        let directives = crate::gateway::commands::directives_of(&commands);
        if !directives.is_empty() {
            if let Err(error) = answer.add_directives(directives) {
                return futures::stream::iter([Err(anyhow::anyhow!(error))]).boxed();
            }
        }
        if listen {
            if let Err(error) = answer.set_listen(ListenMode::Always) {
                return futures::stream::iter([Err(anyhow::anyhow!(error))]).boxed();
            }
        }
        if let Some(file) = record_audio {
            answer.record(Arc::new(FileRecording::new(file)));
        }
        let timezone = {
            let mut inner = self.lock();
            inner.continuation = continuation.map(|continuation| Continuation {
                capability: continuation.capability,
                executor: RouteStep::Own,
                until: now_ms() + continuation.ttl_ms,
            });
            self.timezone(&inner, request)
        };
        if let Some(phrases) = phrases {
            return phrases;
        }
        if let (Some(data), true) = (&data, self.deps.dialog.enabled()) {
            // The model puts the skill's data into words.
            let brain = self.brain_of(None);
            let trip = self.lock().trip(&answer.options.r#ref);
            if let Some(trip) = trip {
                trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
            }
            if let Some(on_data) = on_data {
                return on_data(data.clone());
            }
            let context = DialogContext {
                spoken: true,
                timezone,
                profile: Some(ModelProfile::Fast),
                facts: Some(data.clone()),
                system: None,
                model: None,
                // A spoken answer: a few sentences (docs/plans/audio-interface.md, decision 14).
                max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
                device: Some(self.device_tag.clone()),
                ..DialogContext::default()
            };
            return self.deps.dialog.answer(self.talk_key(text), text, context, answer.token(), None);
        }
        if let Some(speech) = speech {
            let line = private.as_ref().map(|private| private.instead.as_str());
            let remembered = line.or(kept.as_deref()).unwrap_or(&speech);
            self.deps.dialog.remember(self.talk_key(text), text, remembered, AnsweredBy::Skill, done.as_deref());
            if let Some(private) = private {
                self.only_say(&self.lock(), answer, private);
            }
            return phrase_stream(split_phrases(&speech));
        }
        futures::stream::empty().boxed()
    }

    /// The answer's words from here on are only said (core/private.rs): its request, the logs, the session's journal
    /// and the text the station gets beside the sound have the line in their place. Before their first phrase.
    fn only_say(&self, inner: &Inner, answer: &SpokenAnswer, private: Private) {
        if let Some(trip) = inner.trip(&answer.options.r#ref) {
            trip.private(&private.instead);
        }
        let voice = self.private_synthesizer(inner, private.home);
        answer.make_private(private, voice);
    }

    /// The talk's reader, when this phrase is about the works (src/talk/reader.rs).
    fn reader_for(&self, text: &str) -> Option<Arc<crate::talk::reader::Reader>> {
        let reader = self.deps.talk.as_ref()?.reader()?;
        reader.wants(&self.device_tag, text).then_some(reader)
    }

    /// A phrase about the works: the reader reads it and the layer does and says it; read as conversation, it goes on
    /// as it would have — a command's choice or the conversation, in the same answer (the jingle already playing).
    /// All of it behind the door (part Н).
    #[allow(clippy::too_many_arguments)]
    fn read_first(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        profile: ModelProfile,
        command: bool,
        reader: Arc<crate::talk::reader::Reader>,
    ) {
        let brain = self.brain_of(Some(profile));
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        let mut options = self.answer_options(inner, r#ref, request);
        options.early = self.deps.dialog.config.early_response;
        let answer = self.start_answer(inner, options);
        let context = self.model_context(inner, request, text, profile);
        let activation = inner.activation(r#ref);
        let origin = self.origin(activation.as_ref(), request, text).of(&self.speaker(text));
        let capability = Arc::new(Mutex::new(CapabilityName::Chat));
        let then = if command {
            self.command_work(inner, &answer, r#ref, request, text, profile, capability.clone())
        } else {
            let toolbox = self.lookup_toolbox(r#ref, request, text, &answer, profile, None, activation.as_ref());
            let session = self.clone();
            crate::talk::thinking::StationWork::Converse {
                toolbox,
                start: Some(Box::new(move || session.deps.skills.stats.count(CapabilityName::Chat, Executor::Own))),
            }
        };
        let turn = self.door_turn(r#ref);
        self.deps.door.prepare(
            &turn,
            crate::talk::thinking::Prepared {
                key: self.talk_key(text),
                context,
                cancel: answer.token(),
                work: crate::talk::thinking::StationWork::Read { reader, origin, then: Box::new(then) },
                wording: Some(self.wording(inner, r#ref)),
            },
        );
        let phrase = self.door_phrase(inner, &turn, request, text, activation.as_ref());
        let handoff =
            Handoff { r#ref: r#ref.to_string(), request: request.clone(), text: text.to_string(), capability };
        let phrases = self.door_answer(None, &answer, turn, phrase, Some(handoff), None);
        let parts = self.with_errors(&answer, phrases, inner.language_of(text));
        self.spawn_answer(answer, parts, text.to_string());
    }

    /// A command the quick rules do not know: the model picks a tool before anything is said — behind the door
    /// (part Н).
    fn command_by_model(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        profile: ModelProfile,
    ) {
        let brain = self.brain_of(Some(profile));
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        let options = self.answer_options(inner, r#ref, request);
        let answer = self.start_answer(inner, options);
        let capability = Arc::new(Mutex::new(CapabilityName::Chat));
        let work = self.command_work(inner, &answer, r#ref, request, text, profile, capability.clone());
        let turn = self.door_turn(r#ref);
        let activation = inner.activation(r#ref);
        self.deps.door.prepare(
            &turn,
            crate::talk::thinking::Prepared {
                key: self.talk_key(text),
                context: self.model_context(inner, request, text, profile),
                cancel: answer.token(),
                work,
                wording: Some(self.wording(inner, r#ref)),
            },
        );
        let phrase = self.door_phrase(inner, &turn, request, text, activation.as_ref());
        let handoff =
            Handoff { r#ref: r#ref.to_string(), request: request.clone(), text: text.to_string(), capability };
        let phrases = self.door_answer(None, &answer, turn, phrase, Some(handoff), None);
        let parts = self.with_errors(&answer, phrases, inner.language_of(text));
        self.spawn_answer(answer, parts, text.to_string());
    }

    /// The context of the model's words on this station.
    fn model_context(&self, inner: &Inner, request: &AliceRequest, text: &str, profile: ModelProfile) -> DialogContext {
        DialogContext {
            spoken: true,
            timezone: self.timezone(inner, request),
            profile: Some(profile),
            facts: None,
            system: None,
            model: None,
            // A spoken answer: a few sentences (docs/plans/audio-interface.md, decision 14).
            max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
            // Who answers in this station's room (docs/plans/home-and-devices.md, «Комнаты»).
            device: Some(self.device_tag.clone()),
            // Why the rule gave this model, for the deal (src/router).
            reason: Some(crate::skills::quick_commands::profile_reason_in(&inner.language_of(text), text, profile)),
            ..DialogContext::default()
        }
    }

    /// The context a skill's data is put into words in (Thinking adds the facts).
    fn words_context(&self, inner: &Inner, request: &AliceRequest) -> DialogContext {
        DialogContext {
            spoken: true,
            timezone: self.timezone(inner, request),
            profile: Some(ModelProfile::Fast),
            facts: None,
            system: None,
            model: None,
            max_tokens: Some(crate::dialog::SPEECH_MAX_TOKENS),
            device: Some(self.device_tag.clone()),
            ..DialogContext::default()
        }
    }

    /// The journal's step when the model puts a skill's data into words.
    fn wording(&self, inner: &Inner, r#ref: &str) -> Box<dyn FnOnce() + Send + Sync> {
        let trip = inner.trip(r#ref);
        let brain = self.brain_of(None);
        Box::new(move || {
            if let Some(trip) = trip {
                trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
            }
        })
    }

    /// A command by the model as Thinking's work: the station's tools for it, and the station's ways to go on — a
    /// connected server's or an app's call goes on as a conversation with its lookups, an intent is resolved by the
    /// station's router (Yandex's own goes there at once).
    #[allow(clippy::too_many_arguments)]
    fn command_work(
        self: &Arc<Self>,
        inner: &Inner,
        answer: &Arc<SpokenAnswer>,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        profile: ModelProfile,
        resolved: Arc<Mutex<CapabilityName>>,
    ) -> crate::talk::thinking::StationWork {
        let principal = self.speaker(text);
        let mcp = self.mcp_offer(&principal);
        let mut tools = tools_for(ToolsKind::Command, Some(&principal));
        if let Some(mcp) = &mcp {
            tools.extend(mcp.tools().iter().cloned());
        }
        let contributed = self.contributed_offer(&principal, &tools);
        if let Some(contributed) = &contributed {
            tools.extend(contributed.tools.iter().cloned());
        }
        without_doubles(&mut tools);
        let instructions = mcp.as_ref().map(|mcp| mcp.instructions().to_string());
        let (aside_mcp, aside_contributed) = (mcp.clone(), contributed.clone());
        let aside = Box::new(move |name: &str| {
            aside_mcp.as_ref().is_some_and(|mcp| mcp.owns(name))
                || aside_contributed.as_ref().is_some_and(|contributed| contributed.owns(name))
        });
        let activation = inner.activation(r#ref);
        let (session, lookup_answer) = (self.clone(), answer.clone());
        let (lookup_ref, lookup_request, lookup_text) = (r#ref.to_string(), request.clone(), text.to_string());
        let lookups = Box::new(move || {
            session.lookup_toolbox(
                &lookup_ref,
                &lookup_request,
                &lookup_text,
                &lookup_answer,
                profile,
                Some(mcp.clone()),
                activation.as_ref(),
            )
        });
        let (session, resolve_answer) = (self.clone(), answer.clone());
        let (resolve_ref, resolve_request, resolve_text) = (r#ref.to_string(), request.clone(), text.to_string());
        let resolve = Box::new(move |found: &Intent, tool: &str| {
            use crate::talk::thinking::Resolved;
            let (resolution, intent, context) = {
                let mut inner = session.lock();
                let router = session.deps.skills.router.clone();
                let intent =
                    router.rewrite(found, &session.route_input(&inner, &resolve_ref, &resolve_text, &resolve_request));
                let resolution = router.resolve(&intent, session.yandex_available(&inner), Some(&principal));
                session.record_route(&resolve_text, intent.capability, &resolution, "model", Some(tool));
                if let Some(trip) = inner.trip(&resolve_ref) {
                    trip.routed(Some(intent.capability.as_str()), resolution.kind());
                    if matches!(resolution, Resolution::Own(_)) {
                        let named = session.tool_named(&inner.language_of(&resolve_text), None, None, tool);
                        trip.step(RequestPhase::Tool, Some(Place::Own), named.as_deref());
                    }
                }
                if resolution == Resolution::Yandex {
                    // Nothing was sent for this answer yet: it ends silently and Yandex answers the request.
                    resolve_answer.cancel("handed to Yandex");
                    session.ask_yandex(
                        &mut inner,
                        &resolve_ref,
                        &resolve_request,
                        &resolve_text,
                        intent.capability,
                        false,
                    );
                    return Resolved::HandedOff;
                }
                let context = session.execution_context(
                    &inner,
                    &resolve_text,
                    &resolve_request,
                    resolve_answer.token(),
                    Some(intent.capability),
                );
                (resolution, intent, context)
            };
            match resolution {
                Resolution::Own(skill) => {
                    *resolved.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = intent.capability;
                    Resolved::Own { skill, intent, context: Box::new(context) }
                }
                Resolution::Unsupported { reason } => {
                    session.note_unsupported(&resolve_text, intent.capability, &reason);
                    Resolved::Unsupported { phrase: session.unsupported_phrase(&reason) }
                }
                Resolution::Yandex => Resolved::HandedOff,
            }
        });
        let session = self.clone();
        let ignored = Box::new(move |names: &[String]| {
            session.note("toolCallsIgnored", &format!("one command per request: {} not run", names.join(", ")), None);
        });
        crate::talk::thinking::StationWork::Command(Box::new(crate::talk::thinking::Command {
            tools,
            instructions,
            aside,
            lookups,
            resolve,
            ignored,
        }))
    }

    /// The turn of the door for a request of this station.
    fn door_turn(&self, r#ref: &str) -> String {
        format!("{}:{}", self.device_tag, r#ref)
    }

    /// Thinking's answer, as the door brings it, put into the station's answer: `say` its phrases, `hands` its
    /// commands (and the answer's recording), `ask` «listen after» or the command's question, `follow` the skill
    /// going on, `wait` the jingle, `handoff` Alice, a failed `end` the error the station's own words of failure read.
    /// The end of the speech is told back (`said`): a skill's «after the speech» starts then.
    #[allow(clippy::too_many_arguments)]
    fn door_answer(
        self: &Arc<Self>,
        thinking: Option<Arc<dyn crate::door::Thinking>>,
        answer: &Arc<SpokenAnswer>,
        turn: String,
        phrase: crate::door::Phrase,
        handoff: Option<Handoff>,
        early: Option<(bool, CancellationToken)>,
    ) -> PhraseStream {
        use crate::door::What;
        // Thinking's own turn (it takes the station): what comes too late for the answer is let go, not the answer.
        let lenient = thinking.is_some();
        let door: Arc<dyn crate::door::Thinking> = thinking.unwrap_or_else(|| self.deps.door.clone());
        {
            let (door, turn) = (door.clone(), turn.clone());
            answer.after_spoken(Box::new(move |at| {
                door.tell(crate::door::News::new(crate::door::Told::Said { turn, at: Some(at) }))
            }));
        }
        // The door is asked on a task of its own, never under this session's state, which our caller holds: Thinking
        // looks at the home's devices as it takes a phrase, and this station is one of them. Asked here, the phrase
        // waited for its own session for ever, and after it everyone who looked at the sessions: the whole hub stood
        // (29.12.2026, with a decision model for «Чутьё»).
        let going = CancellationToken::new();
        let asked = {
            let (door, answer, going) = (door.clone(), answer.clone(), going.clone());
            tokio::spawn(async move {
                let events = door.phrase(phrase);
                // Thinking's turn going on: the answer stopped before it ended (a new request, «стоп», the station
                // gone) is told to it, as the contract's `stop`, once it has the phrase; the answer then reads no more
                // of it.
                if lenient {
                    tokio::spawn(async move {
                        let stopped = answer.token();
                        tokio::select! {
                            biased;
                            _ = stopped.cancelled() => {
                                let reason = answer.cancel_reason();
                                // A handoff stops the answer itself: the turn handed the phrase on and ended.
                                if reason.as_deref() != Some(HANDED_TO_YANDEX) {
                                    let why = stop_why(reason.as_deref());
                                    let stop = crate::door::Told::Stop { turn, why, heard: None };
                                    door.tell(crate::door::News::new(stop));
                                }
                            }
                            _ = going.cancelled() => {}
                        }
                    });
                }
                events
            })
        };
        let read = going.drop_guard();
        let (session, answer) = (self.clone(), answer.clone());
        generate(move |y| async move {
            let _read = read;
            let mut events = match asked.await {
                Ok(events) => events,
                Err(error) => {
                    y.send(Err(anyhow::anyhow!("Thinking did not take the phrase: {error}"))).await;
                    return;
                }
            };
            // After a handoff or a broken answer, the rest is not said: Thinking's turn still ends.
            let mut done = false;
            // A display's commands joined the response, which goes once they all have.
            let mut respond = false;
            while let Some(event) = events.next().await {
                if done {
                    continue;
                }
                if respond && !matches!(event.what, What::Hands { .. }) {
                    respond = false;
                    answer.respond_early();
                }
                match event.what {
                    // An act for another device of the home is not ours to do: Thinking tells it to that device.
                    What::Hands { call, device, hand, .. } if device != session.device_tag => {
                        let elsewhere = format!("{hand} is for {device}, not for this station");
                        session.note("handElsewhere", &elsewhere, None);
                        hands_done(&*door, call, Err(elsewhere));
                    }
                    What::Private { instead, home, .. } => {
                        session.only_say(&session.lock(), &answer, Private { instead, home, ..Private::default() });
                    }
                    What::Say { text, .. } => {
                        if let Some((_, timer)) = &early {
                            timer.cancel();
                        }
                        y.send(Ok(text)).await;
                    }
                    What::Hands { call, hand, args, .. } if hand == crate::talk::thinking::RECORD_AUDIO => {
                        let recorded = match args.get("file").and_then(Value::as_str) {
                            Some(file) => {
                                answer.record(Arc::new(FileRecording::new(std::path::PathBuf::from(file))));
                                Ok(())
                            }
                            None => Err("no file to record into".to_string()),
                        };
                        hands_done(&*door, call, recorded);
                    }
                    What::Hands { call, hand, args, .. } if hand == crate::door::hands::ASK_ASSISTANT => {
                        // A lookup for the model: Yandex answers quietly, its words go back as the hand's note. The
                        // turn's events go on being read meanwhile.
                        let Some(handoff) = handoff.clone() else {
                            hands_done(&*door, call, Err("no request of the station to ask Yandex in".into()));
                            continue;
                        };
                        let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                        let (question, phrase) = (text("question"), text("phrase"));
                        let (session, door, cancel) = (session.clone(), door.clone(), answer.token());
                        tokio::spawn(async move {
                            let said = session
                                .ask_yandex_quietly(&handoff.r#ref, &handoff.request, &question, &phrase, &cancel)
                                .await;
                            door.tell(crate::door::News::new(crate::door::Told::HandsDone {
                                call,
                                ok: true,
                                note: Some(said),
                                error: None,
                            }));
                        });
                    }
                    What::Hands { call, hand, args, .. } => {
                        let Some(command) = crate::ear::hands::command_of(&args) else {
                            let unknown = format!("a hand this station does not know: {hand}");
                            session.note("handUnknown", &unknown, None);
                            hands_done(&*door, call, Err(unknown));
                            continue;
                        };
                        let directives = crate::gateway::commands::directives_of(&[command]);
                        if directives.is_empty() {
                            hands_done(&*door, call, Err(format!("the station has no command for {hand}")));
                            continue;
                        }
                        match &early {
                            // The display's command joins the response, which goes at once: the model still has to
                            // word the result. A response already out (a slow forecast) goes without it.
                            Some((true, timer)) => {
                                let names: Vec<String> =
                                    directives.iter().map(|directive| directive.name.clone()).collect();
                                if answer.add_directives(directives).is_err() {
                                    session.note(
                                        "displayLate",
                                        &format!("{hand}: answered early, {} not sent", names.join(", ")),
                                        None,
                                    );
                                    hands_done(&*door, call, Err("answered early: not sent".to_string()));
                                } else {
                                    timer.cancel();
                                    respond = true;
                                    hands_done(&*door, call, Ok(()));
                                }
                            }
                            _ => match answer.add_directives(directives) {
                                Ok(()) => hands_done(&*door, call, Ok(())),
                                // As a conversation's lookups are: the answer went out, the command is let go.
                                Err(error) if lenient => {
                                    session.note(
                                        "commandLate",
                                        &format!("{hand}: the answer went out, not sent"),
                                        None,
                                    );
                                    hands_done(&*door, call, Err(error.to_string()));
                                }
                                Err(error) => {
                                    hands_done(&*door, call, Err(error.to_string()));
                                    y.send(Err(anyhow::anyhow!(error))).await;
                                    done = true;
                                }
                            },
                        }
                    }
                    What::Ask { question, .. } if question == crate::talk::thinking::COMMAND_QUESTION => {
                        session.lock().command_question_until = now_ms() + COMMAND_QUESTION_MS;
                    }
                    What::Ask { question, .. } => {
                        if lenient {
                            // Its answer comes in the window: the phrase heard there gives the question back.
                            session.lock().thinking_asked = Some((question, now_ms() + THINKING_ASKED_MS));
                        }
                        match answer.set_listen(ListenMode::Always) {
                            Ok(()) => {}
                            // The question was the answer's last words: the station listens after a question anyway.
                            Err(_) if lenient => {}
                            Err(error) => {
                                y.send(Err(anyhow::anyhow!(error))).await;
                                done = true;
                            }
                        }
                    }
                    What::Follow { capability, ttl_ms } => {
                        let mut inner = session.lock();
                        inner.continuation = is_capability(&capability).filter(|_| ttl_ms > 0).map(|capability| {
                            Continuation { capability, executor: RouteStep::Own, until: now_ms() + ttl_ms }
                        });
                    }
                    What::Wait { why, name, .. } => {
                        // Which tool works, for the station's debugging: a connection's title, a skill's, an app's.
                        if let (crate::door::WaitWhy::Tool, Some(name)) = (why, &name) {
                            session.note("tool", name, None);
                        }
                        if session.deps.dialog.config.early_response {
                            answer.respond_early();
                        }
                    }
                    What::Handoff { capability: named, text: words } => {
                        if let Some(handoff) = &handoff {
                            // Whose it is: as Thinking names it, else the skill's the session knows.
                            let capability = named.as_deref().and_then(is_capability).unwrap_or_else(|| {
                                *handoff.capability.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
                            });
                            // A rule's rewrite goes as text: the voice says what Yandex misreads.
                            let said = words.unwrap_or_else(|| handoff.text.clone());
                            let text_only = said != handoff.text;
                            if session.hand_to_yandex(
                                &answer,
                                &handoff.r#ref,
                                &handoff.request,
                                &said,
                                capability,
                                text_only,
                            ) {
                                done = true;
                            }
                        }
                    }
                    What::End { outcome: crate::door::Outcome::Failed, error, .. } => {
                        y.send(Err(anyhow::anyhow!(error.unwrap_or_else(|| "Thinking failed".to_string())))).await;
                        done = true;
                    }
                    _ => {}
                }
            }
            if respond {
                answer.respond_early();
            }
        })
    }

    /// Thinking takes the station: the phrase goes to it plain, as the computer's does, with the station's hands (its
    /// assistant while Yandex is on the line) and the question it answers; the session keeps the request (offered to
    /// the brain, ended once the answer is spoken) and does what comes back (`door_answer`). A slow answer gets the
    /// jingle, as our skills' do.
    fn think(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        thinking: &StationThinking,
        answering: Answering,
    ) {
        self.record(
            EventDirection::Note,
            "thinking",
            Some(format!("Thinking answers \"{text}\"")),
            Some(&json!({ "text": text })),
            false,
        );
        let mut options = self.answer_options(inner, r#ref, request);
        match answering {
            // tts_play_placeholder makes no sound on our station: a skill's early response does not ask to listen.
            Answering::Skill { .. } => options.listen = ListenMode::Never,
            Answering::Conversation => options.early = self.deps.dialog.config.early_response,
            Answering::Command => {}
        }
        let answer = self.start_answer(inner, options);
        if let Some(trip) = inner.trip(r#ref) {
            trip.claim(answer.owner);
            thinking.offers.offer(&self.device_tag, trip);
        }
        let turn = self.door_turn(r#ref);
        let activation = inner.activation(r#ref);
        let mut phrase = self.door_phrase(inner, &turn, request, text, activation.as_ref());
        // Its own assistant only while Yandex is on the line: a handoff it could not take would leave silence.
        if !self.yandex_available(inner) {
            phrase.hands.retain(|group| group != crate::door::hands::ASSISTANT);
        }
        // The answer to Thinking's question, heard in its window.
        let asked = inner.thinking_asked.take().filter(|(_, until)| *until > now_ms());
        if let (Some((question, _)), crate::door::Opened::Window) = (asked, phrase.opened) {
            phrase.context.answer_to = Some(question);
            phrase.context.after = Some(crate::door::After::Ask);
        }
        let handoff = Handoff {
            r#ref: r#ref.to_string(),
            request: request.clone(),
            text: text.to_string(),
            capability: Arc::new(Mutex::new(CapabilityName::Chat)),
        };
        // As the station's own chain answers the same decision: a skill that sends the station no commands and is
        // slow to speak answers early with the jingle, its display's command in it; a conversation answered at once
        // (above); a command's commands join the response.
        let early = CancellationToken::new();
        let lead = match answering {
            Answering::Skill { early: may, display } => {
                if may {
                    let (early, answer) = (early.clone(), answer.clone());
                    let wait = if display { OWN_DISPLAY_EARLY_MS } else { OWN_EARLY_MS };
                    tokio::spawn(async move {
                        tokio::select! {
                            _ = early.cancelled() => {}
                            _ = tokio::time::sleep(Duration::from_millis(wait)) => answer.respond_early(),
                        }
                    });
                }
                Some((may, early.clone()))
            }
            Answering::Conversation | Answering::Command => None,
        };
        let phrases = self.door_answer(Some(thinking.door.clone()), &answer, turn, phrase, Some(handoff), lead);
        let parts = self.with_errors(&answer, phrases, inner.language_of(text));
        let session = self.clone();
        let question = text.to_string();
        tokio::spawn(async move {
            session.play_answer(answer, parts, question).await;
            early.cancel();
        });
    }

    /// A conversation: the response and the jingle at once, the model's words as they come, lookups as its tools —
    /// behind the door (part Н).
    fn converse(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        profile: ModelProfile,
    ) {
        let brain = self.brain_of(Some(profile));
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        let mut options = self.answer_options(inner, r#ref, request);
        options.early = self.deps.dialog.config.early_response;
        let answer = self.start_answer(inner, options);
        let context = self.model_context(inner, request, text, profile);
        let activation = inner.activation(r#ref);
        let toolbox = self.lookup_toolbox(r#ref, request, text, &answer, profile, None, activation.as_ref());
        let turn = self.door_turn(r#ref);
        self.deps.door.prepare(
            &turn,
            crate::talk::thinking::Prepared {
                key: self.talk_key(text),
                context,
                cancel: answer.token(),
                work: crate::talk::thinking::StationWork::Converse { toolbox, start: None },
                wording: None,
            },
        );
        let phrase = self.door_phrase(inner, &turn, request, text, activation.as_ref());
        let phrases = self.door_answer(None, &answer, turn, phrase, None, None);
        let parts = self.with_errors(&answer, phrases, inner.language_of(text));
        self.spawn_answer(answer, parts, text.to_string());
    }

    /// The station's phrase in the door's words: who it is said to (the word, the window), the station's hands, its
    /// voice budget.
    fn door_phrase(
        &self,
        inner: &Inner,
        turn: &str,
        request: &AliceRequest,
        text: &str,
        activation: Option<&Activation>,
    ) -> crate::door::Phrase {
        use crate::door::{Budget, By, Context, Kind, Opened, Phrase, Place, To, Who, V};
        let origin = self.origin(activation, request, text);
        let word = origin.activator == crate::talk::Activator::Word;
        let language = inner.decided_language(text);
        Phrase {
            v: V,
            turn: turn.to_string(),
            text: text.to_string(),
            lang: Some(language.code),
            lang_from: Some(language.source.as_str().to_string()),
            alts: Vec::new(),
            who: Who::default(),
            to: To {
                agent: origin.character.clone(),
                by: if word { By::Word } else { By::Window },
                name: origin.name.clone(),
                part: None,
            },
            place: Place {
                device: self.device_tag.clone(),
                room: None,
                kind: Kind::Station,
                screen: false,
                speaker: true,
            },
            hands: {
                // A station whose mode lets Yandex in has an assistant of its own: Thinking may hand a phrase to it.
                let mut hands = crate::door::hands::groups(&crate::ear::hands::station());
                if self.deps.modes.yandex_allowed_for(Some(&self.device_tag)) {
                    hands.push(crate::door::hands::ASSISTANT.to_string());
                }
                hands
            },
            opened: if word { Opened::Word } else { Opened::Window },
            context: Context::default(),
            budget: Budget { voice: true, first_word_ms: Some(1_500), limit_ms: None },
            heard: None,
            at: Some(now_ms()),
        }
    }

    /// The model's tools in a conversation: lookups (commands for the station are not among them) and the MCP
    /// servers' tools; a command that went to a server keeps its command tools (`from`: the command's offer). After
    /// a text from outside the house (a web page, the news) only the tools that change nothing stay offered.
    #[allow(clippy::too_many_arguments)]
    fn lookup_toolbox(
        self: &Arc<Self>,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        answer: &Arc<SpokenAnswer>,
        profile: ModelProfile,
        from: Option<Option<Arc<dyn ServerTools>>>,
        activation: Option<&Activation>,
    ) -> Option<ToolBox> {
        if !self.deps.dialog.tools_enabled() {
            return None;
        }
        let principal = self.speaker(text);
        let command = from.is_some();
        let mcp = match from {
            Some(mcp) => mcp,
            None => self.mcp_offer(&principal),
        };
        let mut tools = tools_for(if command { ToolsKind::Command } else { ToolsKind::Conversation }, Some(&principal));
        if let Some(mcp) = &mcp {
            tools.extend(mcp.tools().iter().cloned());
        }
        let contributed = self.contributed_offer(&principal, &tools);
        if let Some(contributed) = &contributed {
            tools.extend(contributed.tools.iter().cloned());
        }
        without_doubles(&mut tools);
        // Where the phrase came from: this station, by its wake word (or an activator's) or as the answer to its
        // question.
        let origin = self.origin(activation, request, text).of(&principal);
        let session = self.clone();
        let (r#ref, request, text) = (r#ref.to_string(), request.clone(), text.to_string());
        let (tool_answer, tool_mcp, tool_contributed) = (answer.clone(), mcp.clone(), contributed.clone());
        let mut toolbox = ToolBox::new(tools, move |call: ToolCall, cancel: CancellationToken| {
            let session = session.clone();
            let (r#ref, request, text) = (r#ref.clone(), request.clone(), text.clone());
            let (answer, mcp, principal) = (tool_answer.clone(), tool_mcp.clone(), principal.clone());
            let (contributed, origin) = (tool_contributed.clone(), origin.clone());
            async move {
                if let Some(offer) = contributed.filter(|offer| offer.owns(&call.name)) {
                    let lang = session.lock().language_of(&text);
                    return Ok(session
                        .run_contributed(&r#ref, &answer, profile, &offer, &principal, &call, cancel, origin, &lang)
                        .await);
                }
                session.run_tool(&r#ref, &request, &text, &answer, profile, mcp, &principal, call, cancel, origin).await
            }
        });
        toolbox.filler = Some(LOOKUP_FILLER);
        // A call cut by the spoken answer's limit (a long wish): the model tries again, shorter.
        toolbox.cut_note = Some(crate::dialog::speech_cut_note);
        if let Some(mcp) = &mcp {
            toolbox.rounds = Some(3);
            toolbox.instructions = Some(mcp.instructions().to_string());
        } else if contributed.is_some() {
            toolbox.rounds = Some(3);
        }
        toolbox.held_back = contributed.as_ref().map(|offer| offer.held_back.clone()).unwrap_or_default();
        let safe_mcp = mcp.clone();
        let safe_contributed = contributed.clone();
        toolbox.safe_after_taint = Some(Arc::new(move |offered: &[crate::dialog::llm::LlmTool]| {
            offered
                .iter()
                .filter(|tool| {
                    SAFE_AFTER_OUTSIDE.contains(&tool.name.as_str())
                        || safe_mcp.as_ref().is_some_and(|mcp| mcp.owns(&tool.name) && mcp.safe(&tool.name))
                        || safe_contributed
                            .as_ref()
                            .is_some_and(|offer| offer.owns(&tool.name) && offer.safe(&tool.name))
                })
                .cloned()
                .collect()
        }));
        Some(toolbox)
    }

    /// One call of the model's in a conversation.
    #[allow(clippy::too_many_arguments)]
    async fn run_tool(
        self: &Arc<Self>,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        answer: &Arc<SpokenAnswer>,
        profile: ModelProfile,
        mcp: Option<Arc<dyn ServerTools>>,
        principal: &Principal,
        call: ToolCall,
        cancel: CancellationToken,
        origin: crate::talk::Origin,
    ) -> anyhow::Result<ToolOutcome> {
        let lang = self.lock().language_of(text);
        if let Some(mcp) = mcp.filter(|mcp| mcp.owns(&call.name)) {
            return self.run_mcp(r#ref, profile, &*mcp, &call, &cancel, origin, &lang).await;
        }
        let intent = match self.deps.skills.intent_of(&call) {
            Ok(intent) => intent,
            Err(error) => return Ok(ToolOutcome::error(format!("error: {error}"))),
        };
        let info = intent.capability.info();
        if info.station && answer.has_responded() {
            // The station's command goes only with the response, and this one is out already.
            return Ok(ToolOutcome::error(
                "error: this station command cannot run inside this answer; ask the user to say it again",
            ));
        }
        let brain = self.brain_of(Some(profile));
        let (resolution, trip, context) = {
            let inner = self.lock();
            let resolution = self.deps.skills.router.resolve(&intent, self.yandex_available(&inner), Some(principal));
            self.record_route(text, intent.capability, &resolution, "model", Some(&call.name));
            let trip = inner.trip(r#ref);
            // A lookup's result is the model's to say: it hands nothing on.
            let context = self.execution_context(&inner, text, request, cancel.clone(), None);
            (resolution, trip, context)
        };
        match &resolution {
            Resolution::Unsupported { .. } => {}
            Resolution::Yandex => {
                if let Some(trip) = &trip {
                    trip.step(
                        RequestPhase::Tool,
                        Some(Place::Yandex),
                        self.tool_named(&lang, None, None, &call.name).as_deref(),
                    );
                }
            }
            Resolution::Own(_) => {
                if let Some(trip) = &trip {
                    trip.step(
                        RequestPhase::Tool,
                        Some(Place::Own),
                        self.tool_named(&lang, None, None, &call.name).as_deref(),
                    );
                }
            }
        }
        let skill = match resolution {
            Resolution::Unsupported { reason } => {
                self.note_unsupported(text, intent.capability, &reason);
                return Ok(ToolOutcome::from(if reason == RESTRICTED {
                    "Not allowed for this person: tell the user in one short sentence that this is not permitted."
                } else {
                    "Not available yet: tell the user in one short sentence that you cannot do this yet."
                }));
            }
            Resolution::Yandex => {
                let question = lookup_question(&call.name, &call.input, text);
                let said = self.ask_yandex_quietly(r#ref, request, &question, text, &cancel).await;
                if let Some(trip) = &trip {
                    trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
                }
                return Ok(ToolOutcome::from(said));
            }
            Resolution::Own(skill) => skill,
        };
        let outcome = skill.execute(&intent, &context).await?.whole().await?;
        if let Some(trip) = &trip {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        let directives = crate::gateway::commands::directives_of(&outcome.commands);
        if !directives.is_empty() {
            let names: Vec<String> = directives.iter().map(|directive| directive.name.clone()).collect();
            if answer.add_directives(directives).is_err() {
                // A conversation answers at once: a lookup's display command comes too late to join it.
                self.note(
                    "displayLate",
                    &format!("{}: the conversation answered at once, {} not sent", intent.capability, names.join(", ")),
                    None,
                );
            }
        }
        self.skill_card(outcome.card.clone());
        // A lookup's words are the model's, an act's speech is said as its own line (fix 4).
        Ok(outcome.into_tool(intent.capability))
    }

    /// A tool's name for people on the journal's step, in the phrase's language: the one source the computer's turn
    /// uses too (`talk::tools::name_for_people`) — an app's tool by its app, a connection's by its title, ours by the
    /// language pack's word; never the tool's id (the hand check of 11.12, finding 20).
    fn tool_named(
        &self,
        lang: &str,
        mcp: Option<&dyn ServerTools>,
        contributed: Option<&ContributedOffer>,
        name: &str,
    ) -> Option<String> {
        crate::talk::tools::name_for_people(self.deps.titles.as_ref(), lang, mcp, contributed, name)
    }

    /// MCP servers' tools for this speaker: by voice only the servers open to the voice, by the routes of their
    /// capability.
    fn mcp_offer(&self, principal: &Principal) -> Option<Arc<dyn ServerTools>> {
        let mcp = self.deps.mcp.as_ref().filter(|_| self.deps.dialog.tools_enabled())?;
        let routes = self.deps.skills.router.routes().describe();
        let allowed = |capability: CapabilityName| {
            routes.get(&capability).is_some_and(|route| route.split(',').any(|step| step == "own"))
        };
        mcp.offer_by_voice(principal, &allowed)
    }

    /// The tools the connectors give (the plugins'), for this speaker: by the routes of their capability, as the
    /// MCP servers' are; a name offered already keeps its owner.
    fn contributed_offer(
        &self,
        principal: &Principal,
        taken: &[crate::dialog::llm::LlmTool],
    ) -> Option<Arc<ContributedOffer>> {
        let source = self.deps.tools.as_ref().filter(|_| self.deps.dialog.tools_enabled())?;
        let routes = self.deps.skills.router.routes().describe();
        let contributions = source
            .tools(principal)
            .into_iter()
            .filter(|contribution| {
                let capability = contribution.permission.strip_prefix("use:").and_then(is_capability);
                capability.is_none_or(|capability| {
                    routes.get(&capability).is_some_and(|route| route.split(',').any(|step| step == "own"))
                })
            })
            .collect();
        ContributedOffer::new(contributions, taken).map(Arc::new)
    }

    /// One call of a connector's tool (a plugin's): the trip shows it, never its arguments.
    #[allow(clippy::too_many_arguments)]
    async fn run_contributed(
        &self,
        r#ref: &str,
        answer: &Arc<SpokenAnswer>,
        profile: ModelProfile,
        offer: &ContributedOffer,
        principal: &Principal,
        call: &ToolCall,
        cancel: CancellationToken,
        origin: crate::talk::Origin,
        lang: &str,
    ) -> ToolOutcome {
        let trip = self.lock().trip(r#ref);
        if let Some(trip) = &trip {
            let named = self.tool_named(lang, None, Some(offer), &call.name);
            match offer.app_of(&call.name) {
                Some(app) => trip.app_step(RequestPhase::Tool, Some(Place::Own), named.as_deref(), app),
                None => trip.step(RequestPhase::Tool, Some(Place::Own), named.as_deref()),
            }
        }
        // A plugin's tool that acts (plays, speaks) adds its commands to this answer.
        let station = {
            let answer = answer.clone();
            crate::ear::EarAct {
                device: self.device_tag.clone(),
                media_base_url: self.deps.skills.media_base_url(self.host.as_deref()),
                add: Arc::new(move |commands: Vec<crate::ear::Command>| {
                    answer.add_directives(crate::gateway::commands::directives_of(&commands)).is_ok()
                }),
            }
        };
        let outcome = offer.run_for(call, principal, cancel, Some(station), Some(origin)).await;
        // Private words the model reads now: from here on the answer is only said (core/private.rs).
        if let Some(private) = &outcome.private {
            self.only_say(&self.lock(), answer, private.clone());
        }
        // An app's question («Отправить Анне: …?»): the station listens on, and the next phrase is the app's.
        if let Some(asks) = &outcome.asks {
            self.lock().continuation = Some(Continuation {
                capability: asks.capability,
                executor: RouteStep::Own,
                until: now_ms() + asks.ttl_ms,
            });
            // The answer is out already: a question at its end opens the listening by itself.
            let _ = answer.set_listen(ListenMode::Always);
        }
        let failed = if outcome.is_error { " failed" } else { "" };
        self.note("tool", &format!("{}{failed}", call.name), None);
        let brain = self.brain_of(Some(profile));
        if let Some(trip) = &trip {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        outcome
    }

    /// One MCP call: the trip shows which server works and whether it is outside the house; never the arguments.
    #[allow(clippy::too_many_arguments)]
    async fn run_mcp(
        &self,
        r#ref: &str,
        profile: ModelProfile,
        mcp: &dyn ServerTools,
        call: &ToolCall,
        cancel: &CancellationToken,
        origin: crate::talk::Origin,
        lang: &str,
    ) -> anyhow::Result<ToolOutcome> {
        let server = mcp.server_of(&call.name);
        let trip = self.lock().trip(r#ref);
        if let Some(trip) = &trip {
            let by = if server.as_ref().is_some_and(|(_, cloud)| *cloud) { Place::Cloud } else { Place::Own };
            trip.step(RequestPhase::Tool, Some(by), self.tool_named(lang, Some(mcp), None, &call.name).as_deref());
        }
        let outcome = mcp.run(call, cancel, Some(origin)).await.map_err(|cancelled| anyhow::anyhow!("{cancelled}"))?;
        let title = server.as_ref().map_or(call.name.as_str(), |(title, _)| title.as_str());
        let failed = if outcome.is_error { " failed" } else { "" };
        self.note("mcp", &format!("{title}: {}{failed}", call.name), None);
        let brain = self.brain_of(Some(profile));
        if let Some(trip) = &trip {
            trip.step(RequestPhase::Think, Some(brain.by), Some(&brain.what));
        }
        Ok(outcome)
    }

    fn say_unsupported(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        capability: CapabilityName,
        reason: &str,
    ) {
        self.note_unsupported(text, capability, reason);
        if let Some(trip) = inner.trip(r#ref) {
            trip.routed(Some(capability.as_str()), "unsupported");
            trip.step(RequestPhase::Think, Some(Place::Own), None);
        }
        let mut options = self.answer_options(inner, r#ref, request);
        options.listen = ListenMode::Never;
        let answer = self.start_answer(inner, options);
        self.spawn_answer(answer, single(self.unsupported_phrase(reason)), text.to_string());
    }

    /// Our own words as the answer, the station listening after them as asked (a question asks for the answer).
    fn say_words(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        words: String,
        listen: ListenMode,
    ) {
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(Place::Own), None);
        }
        let mut options = self.answer_options(inner, r#ref, request);
        options.listen = listen;
        let answer = self.start_answer(inner, options);
        self.spawn_answer(answer, single(words), text.to_string());
    }

    /// What the station says when nobody serves a request: not yet, or not for this person.
    fn unsupported_phrase(&self, reason: &str) -> String {
        if reason == RESTRICTED {
            // Not «I can't» but «not by voice», and where to allow it: «Просьбы голосом» in «Люди и доступ».
            crate::tr!(services::this_isn_t)
        } else {
            self.deps.skills.config.unsupported_phrase.clone()
        }
    }

    /// The provider in force for this answer: the panel's choice, with «Свой» keeping Alice's voice out.
    fn tts_provider(&self) -> TtsProvider {
        self.deps.voice.provider(self.deps.modes.yandex_allowed_for(Some(&self.device_tag)))
    }

    fn note_unsupported(&self, text: &str, capability: CapabilityName, reason: &str) {
        let route = self.deps.skills.router.routes().describe_one(capability);
        let entry = self.deps.skills.stats.unsupported(Unsupported {
            device: self.device_tag.clone(),
            capability,
            text: text.to_string(),
            route: route.clone(),
            reason: reason.to_string(),
        });
        self.note(
            "unsupported",
            &format!("{capability} \"{text}\": {reason} (route {route})"),
            serde_json::to_value(entry).ok(),
        );
    }

    fn record_route(
        &self,
        text: &str,
        capability: CapabilityName,
        resolution: &Resolution,
        source: &str,
        detail: Option<&str>,
    ) {
        match resolution {
            Resolution::Own(_) => self.deps.skills.stats.count(capability, Executor::Own),
            Resolution::Yandex => self.deps.skills.stats.count(capability, Executor::Yandex),
            Resolution::Unsupported { .. } => {}
        }
        let target = match resolution.reason() {
            Some(reason) => format!("not yet ({reason})"),
            None => resolution.kind().to_string(),
        };
        let detail_part =
            detail.filter(|detail| !detail.is_empty()).map(|detail| format!(" {detail}")).unwrap_or_default();
        let summary = format!("{capability} → {target}, {source}{detail_part}: \"{text}\"");
        tracing::info!(target: "session", "Session {} route {summary}", tag8(&self.id));
        let mut data =
            json!({ "capability": capability, "executor": resolution.kind(), "source": source, "text": text });
        if let Some(detail) = detail {
            data["detail"] = json!(detail);
        }
        if let Some(reason) = resolution.reason() {
            data["reason"] = json!(reason);
        }
        self.record(EventDirection::Note, "route", Some(summary), Some(&data), false);
    }

    /// The answer's phrases, the error phrase in `language` (the question's) when they fail before any was said.
    fn with_errors(&self, answer: &Arc<SpokenAnswer>, phrases: PhraseStream, language: String) -> AnswerParts {
        let failed = answer.clone();
        with_error_phrase(phrases, language, answer.token(), move |error| {
            failed.push_error(format!("dialog: {}", describe(&error)))
        })
        .map(AnswerPart::Text)
        .boxed()
    }

    fn answer_options(&self, inner: &Inner, r#ref: &str, request: &AliceRequest) -> SpokenAnswerOptions {
        let config = &self.deps.dialog.config;
        SpokenAnswerOptions {
            r#ref: r#ref.to_string(),
            response: Some(ResponseHeader {
                request_id: request_id_of(request).map_or_else(new_message_id, str::to_string),
                sequence_number: request.sequence_number,
                dialog_id: request.dialog_id.clone(),
            }),
            hold_response_ms: config.hold_response_ms,
            listen: config.listen,
            early: false,
            jingle: config.jingle,
            directives: Vec::new(),
            whisper: config.whisper_reply && inner.whispered.as_deref() == Some(r#ref),
            // Yandex's markup means nothing to other engines.
            markup: self.deps.voice.markup(self.deps.modes.yandex_allowed_for(Some(&self.device_tag))),
            wait_max_ms: self.deps.config.answer_wait_max_ms,
            deferrable: true,
        }
    }

    /// `capability`: whose skill gets it, where the request may still go on to Yandex by that capability's route
    /// (`ExecutionContext::yandex_next`).
    fn execution_context(
        &self,
        inner: &Inner,
        text: &str,
        request: &AliceRequest,
        cancel: CancellationToken,
        capability: Option<CapabilityName>,
    ) -> ExecutionContext {
        let router = &self.deps.skills.router;
        let language = inner.language_of(text);
        // A push of ours has no words behind it.
        let asked = (!text.is_empty()).then(|| self.origin(None, request, text));
        ExecutionContext {
            device_tag: self.device_tag.clone(),
            text: text.to_string(),
            timezone: self.timezone(inner, request),
            device_state: request.device_state.clone(),
            media_base_url: self.deps.skills.media_base_url(self.host.as_deref()),
            now: chrono::Utc::now(),
            cancel,
            speaker: Some(self.speaker(text)),
            asked: asked.map(|asked| crate::talk::Origin { language: Some(language.clone()), ..asked }),
            language,
            aloud: true,
            yandex_next: capability.is_some_and(|capability| router.goes_on(capability, self.yandex_available(inner))),
        }
    }

    fn timezone(&self, inner: &Inner, request: &AliceRequest) -> Option<String> {
        request
            .application
            .as_ref()
            .and_then(|application| application.timezone.clone())
            .or_else(|| inner.client_info.as_ref().and_then(|info| info.timezone.clone()))
    }

    // ---------------------------------------------------------------- the Yandex route

    /// Whether requests can go to Yandex now: our session with it is up.
    fn yandex_available(&self, inner: &Inner) -> bool {
        self.deps.modes.yandex_allowed_for(Some(&self.device_tag))
            && inner.yandex.as_ref().is_some_and(|yandex| yandex.connected())
    }

    /// Pushes, speech and the Yandex route need our session; it opens with the station's SynchronizeState.
    fn open_yandex(&self, inner: &mut Inner) {
        let Some(synchronize_state) = inner.synchronize_state.clone() else { return };
        if inner.yandex.is_some() || !self.deps.modes.yandex_allowed_for(Some(&self.device_tag)) {
            return;
        }
        let config = &self.deps.config;
        let routes = self.deps.skills.router.routes().describe();
        let needed = self.tts_provider() == TtsProvider::Yandex
            || config.yandex_pushes_pass
            || routes.values().any(|route| route.contains("yandex"));
        if !needed {
            return;
        }
        let link = self.link();
        let yandex = YandexSession::new(
            YandexSessionOptions {
                url: config.yandex_url.clone(),
                tts: config.tts.clone(),
                ping_ms: config.yandex_ping_ms,
                reconnect_ms: vec![1000, 2000, 5000, 10_000, 30_000],
            },
            StationCredentials { headers: self.handshake_headers.clone(), synchronize_state },
            self.deps.codec.clone(),
            link.clone(),
            link,
        );
        inner.yandex = Some(yandex.clone());
        yandex.start();
    }

    /// A push from Yandex (a reminder, a call, a notification): to the station as it is (YANDEX_PUSHES=pass).
    fn on_yandex_push(&self, frame: Bytes, kind: &str, decoded: &Value) {
        if !self.deps.config.yandex_pushes_pass {
            let summary = format!("{kind} from Yandex (YANDEX_PUSHES=drop)");
            return self.record(EventDirection::Note, "pushDropped", Some(summary), None, false);
        }
        let mut inner = self.lock();
        let header = decoded.get("event").and_then(|event| event.get("header"));
        if let Some(message_id) = header.and_then(|header| header.get("messageId")).and_then(Value::as_str) {
            if !message_id.is_empty() {
                Self::owned_by_yandex(&mut inner, message_id);
            }
        }
        let yandex_stream = header
            .and_then(|header| header.get("streamId"))
            .and_then(Value::as_u64)
            .filter(|&id| id != 0)
            .and_then(|id| u32::try_from(id).ok());
        if let Some(stream) = yandex_stream {
            if inner.push_stream(stream).is_none() {
                let ours = self.new_stream_id();
                inner.push_streams.push((stream, ours));
            }
        }
        let edited = match yandex_stream {
            None => Ok(frame.clone()),
            Some(_) => {
                let map = |id: u32| inner.push_stream(id);
                edit_frame(&frame, &FrameEdit { stream_id: Some(&map), ..Default::default() }).map(Bytes::from)
            }
        };
        match edited {
            Ok(edited) => self.send_raw(edited, kind, "push from Yandex".into(), decoded),
            Err(error) => self.note("yandexFrameError", &error.to_string(), None),
        }
    }

    fn on_yandex_stray(&self, frame: Bytes, stream_id: u32, is_control: bool) {
        let mut inner = self.lock();
        let Some(ours) = inner.push_stream(stream_id) else {
            // The station's own stream, given to Yandex as it was: what Yandex says on it is the station's, as in
            // «Яндекс». Its numbering is the station's (odd, from 1 on a new socket); Yandex's own streams are even.
            if inner.station_streams_at_yandex.contains(&stream_id) {
                if !is_control {
                    self.outbox.send_binary(frame);
                    return;
                }
                let summary = format!("stream={stream_id}: the station's own, from Yandex");
                return self.send_raw(frame, "streamControl", summary, &json!({}));
            }
            if !inner.stray_stream_noted {
                let what = if is_control { "a stream control" } else { "audio" };
                self.note(
                    "strayYandexStream",
                    &format!("Yandex stream {stream_id} ({what}) belongs to nothing of ours: dropped (noted once)"),
                    None,
                );
            }
            inner.stray_stream_noted = true;
            return;
        };
        if !is_control {
            if let Ok(audio) = restream(&frame, ours) {
                self.outbox.send_binary(Bytes::from(audio));
            }
            return;
        }
        let map = |id: u32| inner.push_stream(id);
        if let Ok(edited) = edit_frame(&frame, &FrameEdit { stream_id: Some(&map), ..Default::default() }) {
            let summary = format!("stream={ours} (Yandex {stream_id})");
            self.send_raw(Bytes::from(edited), "streamControl", summary, &json!({}));
        }
        inner.push_streams.retain(|(theirs, _)| *theirs != stream_id);
    }

    fn owned_by_yandex(inner: &mut Inner, message_id: &str) {
        if !inner.yandex_ids.iter().any(|known| known == message_id) {
            inner.yandex_ids.push(message_id.to_string());
        }
        while inner.yandex_ids.len() > KEPT_YANDEX_IDS {
            inner.yandex_ids.remove(0);
        }
    }

    /// A station's stream goes to Yandex as it is from here on.
    fn forward_stream(inner: &mut Inner, stream_id: u32) {
        inner.forwarded_streams.insert(stream_id);
        inner.station_streams_at_yandex.retain(|&known| known != stream_id);
        inner.station_streams_at_yandex.push_back(stream_id);
        while inner.station_streams_at_yandex.len() > KEPT_STATION_STREAMS {
            inner.station_streams_at_yandex.pop_front();
        }
    }

    /// The station's voice, nothing here to recognise it: to Yandex whole, voice and all, as in «Яндекс», and
    /// followed as any request — Yandex hears it (its AsrResult is the request's words) and answers it. Before, the
    /// request was not followed and went nowhere in the journal or on the panel (live, 08.11).
    ///
    /// A station that reconnects and speaks at once is ahead of our session with Yandex, which its SynchronizeState
    /// only began to open (live, 08.11: the voice 77 ms after the socket). Its voice waits for the session, as a
    /// callback does; before, the request was cancelled at once and the station fell silent, while its audio still
    /// went to Yandex once the session was up, on a stream Yandex never heard opened.
    fn voice_to_yandex(self: &Arc<Self>, inner: &mut Inner, header: EventHeader, request: AliceRequest, frame: Bytes) {
        if inner.held_voice.is_some() {
            self.drop_held_voice(inner, RequestStatus::Cancelled, "superseded");
        }
        let message_id = header.message_id.clone();
        if let Some(stream_id) = header.stream_id {
            Self::forward_stream(inner, stream_id);
        }
        let (frame, gated) = self.ask_to_wait(&message_id, frame);
        // Not held for our router: Yandex answers it, though the station asked it to wait (answer_without_approval).
        let frame = if gated {
            frame
        } else {
            match answer_without_approval(&frame) {
                Ok(answered) => Bytes::from(answered),
                Err(error) => {
                    self.note("frameError", &format!("could not drop the approval wait: {error}"), None);
                    frame
                }
            }
        };
        if let Some(trip) = self.begin_trip(inner, &message_id, RequestKind::Voice, None) {
            if gated {
                // Yandex only hears: who answers is decided on its recognition.
                trip.step(RequestPhase::Listen, Some(Place::Yandex), None);
            } else {
                trip.step(RequestPhase::Listen, Some(Place::Yandex), Some("Алиса"));
                trip.routed(None, "yandex");
            }
        }
        let Some(yandex) = inner.yandex.clone() else { return };
        // No route or Wi-Fi link: Yandex cannot hear it, even while its socket has not noticed the drop yet (its pings
        // tell in 15–30 s) — no relay and no wait, the answer at once. Its last opens failed (the router lost its
        // internet, 22.11): a short wait for the open this request starts — the internet may be back —, then the answer.
        let no_route = station_offline();
        let wait = if no_route {
            0
        } else if yandex.unreachable() {
            YANDEX_UNREACHABLE_WAIT_MS
        } else {
            YANDEX_OPENING_WAIT_MS
        };
        if yandex.connected() && !no_route {
            return self.voice_relayed(inner, &message_id, vec![frame], gated);
        }
        // Between its reconnects, it opens now.
        yandex.warm_up();
        inner.held_voice = Some(HeldVoice {
            message_id: message_id.clone(),
            stream_id: header.stream_id,
            request,
            frames: vec![frame],
            gated,
        });
        self.note("voiceHeld", &format!("request {}: waits for our session with Yandex", tag8(&message_id)), None);
        let session = self.clone();
        tokio::spawn(async move {
            let ready = wait > 0 && yandex.ready(wait).await;
            let mut inner = session.lock();
            let Some(held) = inner.held_voice.take() else { return };
            if held.message_id != message_id {
                inner.held_voice = Some(held);
                return;
            }
            if !ready {
                inner.held_voice = Some(held);
                return session.drop_held_voice(&mut inner, RequestStatus::Failed, "Yandex is not reachable");
            }
            session.voice_relayed(&mut inner, &held.message_id, held.frames, held.gated);
        });
    }

    fn voice_relayed(self: &Arc<Self>, inner: &mut Inner, message_id: &str, frames: Vec<Bytes>, gated: bool) {
        self.relay_yandex(
            inner,
            None,
            message_id,
            frames,
            CapabilityName::Chat,
            if self.deps.modes.yandex_hears() { "Yandex recognises speech here" } else { "no recognition here" },
            NO_EVENTS,
            if gated { "voiceInput (Yandex's ear)" } else { "voiceInput" },
            false,
            gated,
        );
    }

    /// Yandex was chosen to recognise speech, this speaker's mode lets it, and it can be reached: what the home hears
    /// with itself takes over otherwise.
    fn yandex_hears(&self, inner: &Inner) -> bool {
        self.deps.modes.yandex_hears()
            && self.deps.modes.yandex_allowed_for(Some(&self.device_tag))
            && inner.yandex.as_ref().is_some_and(|yandex| !yandex.unreachable())
            && !station_offline()
    }

    /// Yandex's ear (docs/plans/yandex-ear.md): whether Yandex only hears this voice — it recognizes it and waits, and
    /// our router decides who answers — or hears and answers it, as before. Only in «Вместе» with the switch on; the
    /// frame is the station's with the wait asked for. A frame that cannot be marked goes as it was.
    fn ask_to_wait(&self, message_id: &str, frame: Bytes) -> (Bytes, bool) {
        if !self.deps.modes.yandex_ear() || !self.deps.modes.yandex_allowed_for(Some(&self.device_tag)) {
            return (frame, false);
        }
        match wait_for_approval(&frame) {
            Ok(gated) if waits_for_approval(&gated) => (Bytes::from(gated), true),
            Ok(_) => {
                self.note(
                    "yandexEar",
                    &format!("request {}: no request body to mark, Yandex answers", tag8(message_id)),
                    None,
                );
                (frame, false)
            }
            Err(error) => {
                self.note("yandexEar", &format!("request {}: {error}, Yandex answers", tag8(message_id)), None);
                (frame, false)
            }
        }
    }

    /// Yandex recognized a request it holds for us: it answers it itself where our router sends it to Yandex (a
    /// skill's dialog, a capability routed to Yandex as it was said, nothing heard) — ContinueRequest; anything else
    /// is ours, as if our own ear had heard it — CancelRequest, and the request goes on here with Yandex's words.
    fn on_yandex_ear(self: &Arc<Self>, inner: &mut Inner, message_id: &str, text: &str) {
        let Some((_, relay)) = inner.yandex_ear.take_if(|(held, _)| held == message_id) else { return };
        let Some(yandex) = inner.yandex.clone() else { return };
        let request = inner
            .request_frame(message_id)
            .and_then(|kept| self.deps.codec.decode_client(&kept.frame).ok())
            .and_then(|decoded| match decoded.message {
                ClientMessage::Event(ClientEvent::VoiceInput { request, .. }) => Some(request),
                _ => None,
            })
            .unwrap_or_else(unknown_request);
        let text = text.trim();
        let yandex_answers = text.is_empty() || self.yandex_takes(inner, message_id, text, &request);
        if yandex_answers {
            let continued = match inner.request_frame(message_id) {
                Some(kept) => continue_request(&kept.frame, &new_message_id()),
                None => Err(crate::gateway::protocol::proto_edit::ProtoError::new("the request's frame is gone")),
            };
            match continued {
                Ok(frame) => {
                    yandex.tell(
                        Bytes::from(frame),
                        "continueRequest",
                        &format!("ref={}: Yandex answers", tag8(message_id)),
                    );
                }
                Err(error) => {
                    // Yandex keeps waiting and the station with it: the request is ours after all.
                    self.note(
                        "yandexEar",
                        &format!("request {}: no ContinueRequest ({error}), ours", tag8(message_id)),
                        None,
                    );
                    return self.take_from_yandex(inner, message_id, &request, text, &relay, &yandex);
                }
            }
            let what = if text.is_empty() { "nothing heard".to_string() } else { format!("\"{text}\"") };
            self.record(
                EventDirection::Note,
                "yandexEar",
                Some(format!("{} continue: {what} → Yandex answers", tag8(message_id))),
                Some(&json!({ "ref": message_id, "text": text, "answers": "yandex" })),
                false,
            );
            if let Some(trip) = inner.trip(message_id) {
                trip.step(RequestPhase::Think, Some(Place::Yandex), Some("Алиса"));
            }
            return;
        }
        self.take_from_yandex(inner, message_id, &request, text, &relay, &yandex);
    }

    /// The held request is ours: Yandex drops it (CancelRequest, local execution), its relay stops, and the request
    /// goes where our router sends it, with Yandex's words.
    fn take_from_yandex(
        self: &Arc<Self>,
        inner: &mut Inner,
        message_id: &str,
        request: &AliceRequest,
        text: &str,
        relay: &Arc<YandexRelay>,
        yandex: &Arc<YandexSession>,
    ) {
        relay.decline("answered here (Yandex's ear)");
        let cancel = Bytes::from(cancel_request(&new_message_id(), message_id));
        yandex.tell(cancel, "cancelRequest", &format!("ref={}: answered here", tag8(message_id)));
        self.record(
            EventDirection::Note,
            "yandexEar",
            Some(format!("{} cancel: \"{text}\" → ours", tag8(message_id))),
            Some(&json!({ "ref": message_id, "text": text, "answers": "own" })),
            false,
        );
        if text.is_empty() {
            self.send_empty_response(message_id, request, Vec::new());
            return self.end_trip(inner, message_id, RequestStatus::Silent, None, None);
        }
        self.handle_request(inner, message_id, request, text, false);
    }

    /// Whether our router gives this request to Yandex as it was said: then Yandex, holding it, answers it itself.
    /// What it would get as other words (`yandexText`), the emergency words, our skills, the model and «не умею» are
    /// ours. The route is journaled here as `handle_request` would.
    fn yandex_takes(&self, inner: &mut Inner, message_id: &str, text: &str, request: &AliceRequest) -> bool {
        if super::rescue::rescue_of(text).is_some() {
            return false;
        }
        let decision = self.deps.skills.router.decide(&self.route_input(inner, message_id, text, request));
        let (capability, source, rule) = match &decision {
            Decision::YandexDialog { capability } => (*capability, "continuation", None),
            Decision::ModelAway => (CapabilityName::Chat, "model away", None),
            Decision::Intent { intent, source, rule, resolution: Resolution::Yandex, .. }
                if intent.params.get("yandexText").and_then(Value::as_str).is_none_or(|said| said == text) =>
            {
                if intent.capability == CapabilityName::Playback && intent.action == "silence" {
                    for answer in &inner.deferred {
                        answer.cancel("«стоп»");
                    }
                }
                (intent.capability, source.as_str(), *rule)
            }
            _ => return false,
        };
        if !matches!(decision, Decision::YandexDialog { .. })
            && inner.continuation.is_some_and(|continuation| continuation.executor == RouteStep::Yandex)
        {
            inner.continuation = None;
        }
        self.record_route(text, capability, &Resolution::Yandex, source, rule);
        if let Some(trip) = inner.trip(message_id) {
            trip.routed(Some(capability.as_str()), "yandex");
        }
        true
    }

    /// A held voice request that will not go to Yandex: its stream stops going there, its trip ends, and the station,
    /// unless it cancelled it itself, stops listening and waiting (an empty result, its stream closed, an empty
    /// response).
    fn drop_held_voice(self: &Arc<Self>, inner: &mut Inner, status: RequestStatus, reason: &str) {
        let Some(held) = inner.held_voice.take() else { return };
        if let Some(stream_id) = held.stream_id {
            inner.forwarded_streams.remove(&stream_id);
            inner.orphan_streams.insert(stream_id);
        }
        if status == RequestStatus::Failed {
            let r#ref = held.message_id.clone();
            self.send(&ServerMessage::AsrResult { r#ref: r#ref.clone(), text: String::new(), end_of_utt: true }, false);
            if let Some(stream_id) = held.stream_id {
                self.send(&ServerMessage::StreamClose { stream_id, reason: CloseReason::Ok }, false);
            }
            // Yandex out of reach — the internet gone, as often as not (22.11: the station kept its Wi-Fi, the router
            // lost its link): the recorded phrase, not silence.
            if !self.answer_offline(inner, &r#ref, &held.request) {
                self.send_empty_response(&r#ref, &held.request, Vec::new());
            }
        }
        self.note("voiceDropped", &format!("request {}: {reason}", tag8(&held.message_id)), None);
        self.end_trip(inner, &held.message_id, status, Some(reason), None);
    }

    /// Whether the model that answers this profile now goes through a server of «Выход в интернет» that does not answer:
    /// the chosen one, or the one in its place while its helper is away (dialog/brain: «Мозг» never puts a model whose
    /// VPN does not answer there). A brain that cannot tell who answers: the chosen one.
    fn brain_refused(&self, profile: ModelProfile) -> bool {
        let answering = self.deps.dialog.now(profile).and_then(|now| now.provider).or_else(|| {
            let profiles = self.deps.dialog.brain().profiles;
            let slot = match profile {
                ModelProfile::Fast => profiles.fast,
                ModelProfile::Smart => profiles.smart,
            };
            slot.map(|slot| slot.provider)
        });
        answering.is_some_and(|provider| crate::utils::http::refused_row(&format!("provider:{provider}")))
    }

    /// The request goes to Yandex: as text (the station's own request with our recognised text, the voice stays
    /// here) or as the station's voice: for capabilities in YANDEX_VOICE, and for a whisper, which Yandex answers in
    /// a whisper only when it hears one (live, 02.11: «Включаю Miyagi» whispered back to a whispered request).
    /// Yandex's answer is relayed.
    fn ask_yandex(
        self: &Arc<Self>,
        inner: &mut Inner,
        r#ref: &str,
        request: &AliceRequest,
        text: &str,
        capability: CapabilityName,
        text_only: bool,
    ) {
        if !self.yandex_available(inner) {
            return self.say_unsupported(inner, r#ref, request, text, capability, "Yandex is not reachable");
        }
        if let Some(trip) = inner.trip(r#ref) {
            trip.step(RequestPhase::Think, Some(Place::Yandex), Some(capability.info().title));
        }
        let message_id = new_message_id();
        let whisper = self.deps.dialog.config.whisper_reply && inner.whispered.as_deref() == Some(r#ref);
        let as_voice = !text_only && (self.deps.skills.config.yandex_voice.contains(&capability) || whisper);
        let voice = match inner.request_frame(r#ref) {
            Some(kept) if kept.audio.is_some() && as_voice => self.voice_frames(kept, &message_id).ok(),
            _ => None,
        };
        if voice.is_some() && whisper {
            self.note(
                "whisperToYandex",
                &format!("\"{text}\" was whispered: Yandex gets the voice, to whisper back"),
                None,
            );
        }
        let label = if voice.is_some() { "voiceInput" } else { "textInput" };
        let mut frames = match voice {
            Some(frames) => frames,
            None => match self.text_frame(inner, r#ref, &message_id, request, text, None) {
                Ok(frame) => vec![frame],
                Err(error) => return self.note("frameError", &format!("{error:#}"), None),
            },
        };
        // The station asked Yandex to wait for its approval, which never names our message id: Yandex answers this
        // one itself (answer_without_approval).
        for frame in &mut frames {
            if !is_aapi(frame) {
                continue;
            }
            match answer_without_approval(frame) {
                Ok(answered) => *frame = Bytes::from(answered),
                Err(error) => self.note("frameError", &format!("could not drop the approval wait: {error}"), None),
            }
        }
        // A follow-up of our own question («Что включить?») is auto_listening inside a voice
        // session Yandex never opened: it goes as a new request.
        // A follow-up of Yandex's own question keeps the session, and a fresh wake word is not this.
        let yandex_dialog = inner.continuation.is_some_and(|continuation| continuation.executor == RouteStep::Yandex);
        if request.activation_type.as_deref() == Some("auto_listening") && !yandex_dialog {
            for frame in &mut frames {
                if !is_aapi(frame) {
                    continue;
                }
                match detach_voice_session(frame) {
                    Ok(detached) => *frame = Bytes::from(detached),
                    Err(error) => {
                        self.note("frameError", &format!("could not detach the voice session: {error}"), None)
                    }
                }
            }
        }
        self.relay_yandex(
            inner,
            Some(r#ref),
            &message_id,
            frames,
            capability,
            text,
            RECOGNITION_EVENTS,
            label,
            false,
            false,
        );
    }

    /// Our recognised text in the station's own request, or, without one, in a request of our own.
    fn text_frame(
        &self,
        inner: &Inner,
        r#ref: &str,
        message_id: &str,
        request: &AliceRequest,
        text: &str,
        request_id: Option<&str>,
    ) -> anyhow::Result<Bytes> {
        let frame = match inner.request_frame(r#ref) {
            Some(kept) if kept.kind == FrameKind::VoiceInput => {
                voice_to_text_input(&kept.frame, message_id, text, request_id)?
            }
            Some(kept) => retext_text_input(&kept.frame, message_id, text, request_id)?,
            None => {
                let application = inner.client_info.as_ref().map_or_else(|| json!({}), |info| json!(info));
                let request_id = request_id
                    .map(str::to_string)
                    .or_else(|| request.request_id.clone())
                    .unwrap_or_else(new_message_id);
                let lang = request
                    .lang
                    .clone()
                    .or_else(|| inner.client_info.as_ref().and_then(|info| info.lang.clone()))
                    .unwrap_or_else(|| "ru-RU".into());
                let object = json!({ "event": {
                    "header": { "messageId": message_id },
                    "textInput": {
                        "header": { "requestId": request_id, "sequenceNumber": request.sequence_number.unwrap_or(0) },
                        "application": application,
                        "request": { "event": { "type": "text_input", "text": text }, "voiceSession": true },
                        "lang": lang,
                    },
                } });
                return self.deps.codec.encode_client_object(&object).map_err(|error| anyhow::anyhow!("{error}"));
            }
        };
        Ok(Bytes::from(frame))
    }

    /// The station's VoiceInput (another message id) and its audio, the wake word's end marked where it was.
    fn voice_frames(&self, kept: &RequestFrame, message_id: &str) -> anyhow::Result<Vec<Bytes>> {
        let stream_id = kept.stream_id.unwrap_or(1);
        let prefix = stream_id.to_be_bytes();
        let control = |body: Value| -> anyhow::Result<Bytes> {
            let mut control = json!({ "streamId": stream_id, "messageId": new_message_id() });
            if let (Value::Object(control), Value::Object(body)) = (&mut control, body) {
                control.extend(body);
            }
            self.deps
                .codec
                .encode_client_object(&json!({ "streamControl": control }))
                .map_err(|error| anyhow::anyhow!("{error}"))
        };
        let chunk = |chunk: &Bytes| Bytes::from([&prefix[..], chunk].concat());
        let chunks = kept.audio.as_deref().unwrap_or_default();
        let spotter_end = kept.spotter_end_chunk.unwrap_or(0).min(chunks.len());
        let mut frames = vec![Bytes::from(edit_frame(
            &kept.frame,
            &FrameEdit { message_id: Some(message_id), ..Default::default() },
        )?)];
        frames.extend(chunks[..spotter_end].iter().map(chunk));
        if kept.spotter_end_chunk.is_some() {
            frames.push(control(json!({ "spotterEnd": {} }))?);
        }
        frames.extend(chunks[spotter_end..].iter().map(chunk));
        frames.push(control(json!({ "close": { "reason": "CLOSE_OK" } }))?);
        Ok(frames)
    }

    /// Relays Yandex's answer to a request of ours (`station_ref`: the station's message id it answers) or to the
    /// station's own frame (`station_ref` None: the ids already match). The station hears Yandex's answer;
    /// should_listen and the dialog decide where follow-ups go.
    #[allow(clippy::too_many_arguments)]
    fn relay_yandex(
        self: &Arc<Self>,
        inner: &mut Inner,
        station_ref: Option<&str>,
        message_id: &str,
        frames: Vec<Bytes>,
        capability: CapabilityName,
        text: &str,
        drop: &'static [&'static str],
        label: &str,
        player: bool,
        gated: bool,
    ) {
        let yandex = inner.yandex.clone();
        // The player's own callbacks (a track started, the next one wanted) go beside the dialog: live, the next
        // track's request cancelled our answer while it was being synthesized.
        if !player {
            if let Some(answer) = &inner.answer {
                answer.cancel("superseded");
            }
            if let Some(relay) = &inner.yandex_relay {
                relay.cancel("superseded");
            }
        }
        let r#ref = station_ref.unwrap_or(message_id).to_string();
        // The request's trip, when one is followed: the player's own callbacks are not requests.
        let trip = if player { None } else { inner.trip(&r#ref) };
        let revoicing = self.tts_provider() == TtsProvider::Own && self.deps.voice.speaker().is_some();
        let mut options = YandexRelayOptions::new(drop, self.deps.config.yandex_timeout_ms);
        options.station_ref = station_ref.map(str::to_string);
        if revoicing {
            let me = self.me.clone();
            let r#ref = r#ref.clone();
            options.revoice = Some(Box::new(move |speech: String| {
                if let Some(session) = me.upgrade() {
                    let mut inner = session.lock();
                    session.revoice(&mut inner, &r#ref, &speech);
                }
            }));
        }
        if !player {
            let me = self.me.clone();
            let trip = trip.clone();
            options.on_response = Some(Box::new(move |answer: &YandexAnswer| {
                if let Some(session) = me.upgrade() {
                    let mut inner = session.lock();
                    session.follow_yandex(&mut inner, answer, capability);
                }
                if let Some(trip) = &trip {
                    if !answer.text.is_empty() {
                        trip.answered(&answer.text);
                    }
                    // Alice speaks it; with our voice instead, our answer says when it speaks (revoice).
                    if answer.has_voice && !revoicing {
                        trip.step(RequestPhase::Speak, Some(Place::Yandex), Some("Алиса"));
                    }
                }
            }));
        }
        // Yandex hears what nothing here did: its recognition is the request's words. Holding the request, it only
        // hears: who answers is decided on its final recognition (on_yandex_ear).
        if let Some(trip) = trip.clone().filter(|_| !drop.contains(&"asrResult")) {
            options.on_asr = Some(Box::new(move |asr_result: &Value| {
                if gated {
                    yandex_recognized(&trip, Some(asr_result));
                } else {
                    yandex_heard(&trip, Some(asr_result));
                }
            }));
        }
        if gated {
            let me = self.me.clone();
            let held = message_id.to_string();
            options.approval = Some(Box::new(move |text: String| {
                if let Some(session) = me.upgrade() {
                    let mut inner = session.lock();
                    session.on_yandex_ear(&mut inner, &held, &text);
                }
            }));
            let me = self.me.clone();
            let held = message_id.to_string();
            options.on_ignored = Some(Box::new(move || {
                let Some(session) = me.upgrade() else { return };
                tracing::warn!(target: "session", "Session {} request {}: Yandex answered though told not to (Yandex's ear does not hold here)", tag8(&session.id), tag8(&held));
                session.note(
                    "yandexEarIgnored",
                    &format!(
                        "request {}: Yandex answered though told not to; its answer dropped, ours stays",
                        tag8(&held)
                    ),
                    None,
                );
            }));
        }
        let relay = YandexRelay::new(options, self.link());
        if gated {
            inner.yandex_ear = Some((message_id.to_string(), relay.clone()));
        }
        if let Some(trip) = &trip {
            trip.claim(relay.owner);
        }
        if player {
            inner.player_relays.retain(|(id, _)| id != message_id);
            inner.player_relays.push((message_id.to_string(), relay.clone()));
        } else {
            inner.yandex_relay = Some(relay.clone());
        }
        if station_ref.is_none() {
            Self::owned_by_yandex(inner, message_id);
        }
        let started = Instant::now();
        let exchange: Option<Arc<Exchange>> = match &yandex {
            None => {
                relay.cancel("no session with Yandex");
                None
            }
            Some(yandex) => match yandex.exchange(message_id, frames, relay.clone(), label) {
                Ok(exchange) => Some(exchange),
                Err(error) => {
                    relay.cancel(&describe(&error));
                    None
                }
            },
        };
        let session = self.clone();
        let (message_id, text) = (message_id.to_string(), text.to_string());
        tokio::spawn(async move {
            let answer = relay.done().await;
            let mut inner = session.lock();
            let declined = relay.declined();
            if let (Some(exchange), Some(yandex)) = (exchange, &yandex) {
                yandex.end_exchange(exchange, if declined { DECLINED_EXCHANGE_MS } else { 3000 });
            }
            if inner.yandex_ear.as_ref().is_some_and(|(_, held)| Arc::ptr_eq(held, &relay)) {
                inner.yandex_ear = None;
            }
            if inner.yandex_relay.as_ref().is_some_and(|current| Arc::ptr_eq(current, &relay)) {
                inner.yandex_relay = None;
            }
            inner.player_relays.retain(|(id, kept)| !(id == &message_id && Arc::ptr_eq(kept, &relay)));
            // A request taken from Yandex is ours from here: our answer ends its trip.
            if let Some(trip) = trip.as_ref().filter(|_| !declined) {
                if !answer.text.is_empty() {
                    trip.answered(&answer.text);
                }
                let status = match answer.outcome {
                    RelayOutcome::Cancelled => RequestStatus::Cancelled,
                    RelayOutcome::Answered if answer.responded => RequestStatus::Answered,
                    _ => RequestStatus::Failed,
                };
                let error = if status == RequestStatus::Answered { None } else { answer.error.as_deref() };
                session.end_trip(&mut inner, &r#ref, status, error, Some(relay.owner));
            }
            let ms = started.elapsed().as_millis() as u64;
            // What Yandex starts on the station, as its answer describes it (a request, the next track of its queue).
            session.deps.skills.note_yandex_tracks(&session.device_tag, &answer.tracks);
            session.after_yandex_answer(&mut inner, &answer, &r#ref, capability, &text, ms);
        });
    }

    fn after_yandex_answer(
        self: &Arc<Self>,
        inner: &mut Inner,
        answer: &YandexAnswer,
        r#ref: &str,
        capability: CapabilityName,
        text: &str,
        ms: u64,
    ) {
        let directives = if answer.directives.is_empty() { "-".to_string() } else { answer.directives.join(",") };
        let mut parts = vec![
            format!("listen={}", answer.should_listen),
            format!("directives={directives}"),
            format!("streams {}", answer.streams),
            format!("{ms}ms"),
        ];
        if let Some(heard) = &answer.heard {
            parts.push(format!("heard \"{heard}\""));
        }
        if let Some(error) = &answer.error {
            parts.push(error.clone());
        }
        let outcome = answer.outcome.as_str();
        let summary = format!("{outcome} \"{}\" for \"{text}\" | {}", answer.text, parts.join(", "));
        if matches!(answer.outcome, RelayOutcome::Answered | RelayOutcome::Cancelled) {
            tracing::info!(target: "session", "Session {} yandex answer {}: {summary}", tag8(&self.id), tag8(r#ref));
        } else {
            tracing::warn!(target: "session", "Session {} yandex answer {}: {summary}", tag8(&self.id), tag8(r#ref));
        }
        let mut data = json!({ "ref": r#ref, "capability": capability, "text": text });
        if let (Value::Object(data), Ok(Value::Object(fields))) = (&mut data, serde_json::to_value(answer)) {
            data.extend(fields);
        }
        data["ms"] = json!(ms);
        self.record(
            EventDirection::Note,
            "yandexAnswer",
            Some(format!("{} {summary}", tag8(r#ref))),
            Some(&data),
            false,
        );
        if answer.outcome == RelayOutcome::Cancelled {
            return;
        }
        if !answer.responded && self.outbox.is_open() {
            // The station still waits for its response: ours, so it does not wait in vain.
            let request = inner
                .request_frame(r#ref)
                .and_then(|kept| self.deps.codec.decode_client(&kept.frame).ok())
                .and_then(|decoded| match decoded.message {
                    ClientMessage::Event(
                        ClientEvent::VoiceInput { request, .. } | ClientEvent::TextInput { request, .. },
                    ) => Some(request),
                    _ => None,
                })
                .unwrap_or_else(unknown_request);
            // Something else is being said by now (a reminder, an app's words): it goes on, and the journal has the rest.
            if inner.answer.as_ref().is_some_and(|answer| answer.options.r#ref != r#ref) {
                return self.send_empty_response(r#ref, &request, Vec::new());
            }
            let mut options = self.answer_options(inner, r#ref, &request);
            options.listen = ListenMode::Never;
            let reply = self.start_answer(inner, options);
            self.spawn_answer(reply, single(crate::tr!(services::yandex_did_not_answer)), text.to_string());
        }
    }

    /// A skill or a clarifying question keeps the dialog with Yandex until it lets go or time runs out.
    fn follow_yandex(&self, inner: &mut Inner, answer: &YandexAnswer, capability: CapabilityName) {
        if answer.ends_dialog || !answer.should_listen {
            if inner.continuation.is_some_and(|continuation| continuation.executor == RouteStep::Yandex) {
                inner.continuation = None;
            }
        } else {
            inner.continuation = Some(Continuation {
                capability,
                executor: RouteStep::Yandex,
                until: now_ms() + self.deps.skills.config.continuation_ms,
            });
        }
        inner.follow_up = Some(FollowUp::Listens(answer.should_listen));
    }

    /// A lookup for the model in a conversation: Yandex's answer as text; nothing of it reaches the station. The
    /// question is the model's call put into words, the phrase what the user said.
    async fn ask_yandex_quietly(
        &self,
        r#ref: &str,
        request: &AliceRequest,
        question: &str,
        phrase: &str,
        cancel: &CancellationToken,
    ) -> String {
        let message_id = new_message_id();
        let (yandex, frame) = {
            let inner = self.lock();
            let Some(yandex) = inner.yandex.clone().filter(|yandex| yandex.connected()) else {
                return "Yandex is not reachable: tell the user in one short sentence that you cannot do it now."
                    .into();
            };
            // A request id of its own: this is not the station's request, which our model answers.
            let request_id = new_message_id();
            (yandex, self.text_frame(&inner, r#ref, &message_id, request, question, Some(&request_id)))
        };
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) => return format!("error: {}", describe(&error)),
        };
        let mut options = YandexRelayOptions::new(NO_EVENTS, self.deps.config.yandex_timeout_ms);
        options.quiet = true;
        let relay = YandexRelay::new(options, self.link());
        let watched = relay.clone();
        let stop = cancel.clone();
        let watcher = tokio::spawn(async move {
            tokio::select! {
                _ = stop.cancelled() => watched.cancel("the answer was cancelled"),
                _ = watched.done() => {}
            }
        });
        let exchange = match yandex.exchange(&message_id, vec![frame], relay.clone(), "textInput (lookup)") {
            Ok(exchange) => exchange,
            Err(error) => {
                watcher.abort();
                return format!("error: {}", describe(&error));
            }
        };
        let answer = relay.done().await;
        watcher.abort();
        yandex.end_exchange(exchange, 10_000);
        let asked =
            if question == phrase { format!("\"{question}\"") } else { format!("\"{question}\" (for \"{phrase}\")") };
        let mut data = json!({ "question": question, "phrase": phrase });
        if let (Value::Object(data), Ok(Value::Object(fields))) = (&mut data, serde_json::to_value(&answer)) {
            data.extend(fields);
        }
        self.record(
            EventDirection::Note,
            "yandexLookup",
            Some(format!("{asked} → \"{}\" ({})", answer.text, answer.outcome.as_str())),
            Some(&data),
            false,
        );
        if answer.text.is_empty() {
            "Yandex had no answer: tell the user you cannot find out now.".into()
        } else {
            format!("Yandex answered: {}", answer.text)
        }
    }

    // ---------------------------------------------------------------- answers

    /// One voice at a time: a new answer stops the one being spoken.
    fn start_answer(&self, inner: &mut Inner, options: SpokenAnswerOptions) -> Arc<SpokenAnswer> {
        self.start_answer_in(inner, options, None)
    }

    /// The same, in a voice chosen for this answer; None — as the speech is set.
    fn start_answer_in(
        &self,
        inner: &mut Inner,
        mut options: SpokenAnswerOptions,
        voice: Option<SayVoice>,
    ) -> Arc<SpokenAnswer> {
        if let Some(answer) = &inner.answer {
            answer.cancel("superseded");
        }
        options.wait_max_ms = self.deps.config.answer_wait_max_ms;
        let follows = options.response.is_some();
        let synthesize = match voice {
            None => self.synthesizer(inner),
            Some(voice) => self.synthesizer_in(inner, voice),
        };
        let answer = SpokenAnswer::new(options, self.link(), synthesize);
        inner.answer = Some(answer.clone());
        if follows {
            inner.follow_up = Some(FollowUp::Answer(answer.clone()));
        }
        answer
    }

    /// The answer plays in its own task, as `void this.playAnswer(…)` did.
    fn spawn_answer(self: &Arc<Self>, answer: Arc<SpokenAnswer>, phrases: AnswerParts, question: String) {
        let session = self.clone();
        tokio::spawn(async move {
            session.play_answer(answer, phrases, question).await;
        });
    }

    async fn play_answer(
        self: &Arc<Self>,
        answer: Arc<SpokenAnswer>,
        phrases: AnswerParts,
        question: String,
    ) -> SayOutcome {
        let trip = self.lock().trip(&answer.options.r#ref);
        if let Some(trip) = &trip {
            trip.claim(answer.owner);
            let (by, what) = self.voice_of();
            answer.observe(Arc::new(TripObserver { trip: trip.clone(), by, what }));
        }
        let outcome = SayOutcome::Answer(answer.play(phrases).await);
        // Spoken, so the network was there: the phrase for an outage in this voice, when none is kept (offline_phrase).
        if outcome == SayOutcome::Answer(AnswerOutcome::Spoken) {
            self.record_offline_phrase();
        }
        // Whoever counts from the end of the speech (the turn timer): the audio still to be played is known.
        if let Some(spoken) =
            answer.take_after_spoken().filter(|_| outcome == SayOutcome::Answer(AnswerOutcome::Spoken))
        {
            let now = now_ms();
            spoken(now + answer.playback_left_ms(now));
        }
        let deferred = outcome == SayOutcome::Answer(AnswerOutcome::Deferred);
        let errors = answer.errors();
        let text = answer.noted_text();
        {
            let mut inner = self.lock();
            if inner.answer.as_ref().is_some_and(|current| Arc::ptr_eq(current, &answer)) {
                inner.answer = None;
            }
            // A deferred answer's request ends when its words are said (deliver).
            if let Some(trip) = trip.as_ref().filter(|_| !deferred) {
                trip.answered(&without_markup(&text));
                let status = status_of(outcome, !errors.is_empty(), answer.has_directives());
                let error = if errors.is_empty() { None } else { Some(errors.join("; ")) };
                // The audio went out faster than it is played: the request ends when the station stops speaking.
                let playing = if outcome == SayOutcome::Answer(AnswerOutcome::Spoken) {
                    answer.playback_left_ms(now_ms())
                } else {
                    0
                };
                if playing > 0 {
                    self.end_trip_later(&mut inner, &answer.options.r#ref, playing, status, error, answer.owner);
                } else {
                    self.end_trip(&mut inner, &answer.options.r#ref, status, error.as_deref(), Some(answer.owner));
                }
            }
        }
        let tag = tag8(&answer.options.r#ref);
        let failed =
            if answer.failed_phrases() > 0 { format!(" ({} failed)", answer.failed_phrases()) } else { String::new() };
        let audio_ms = answer.audio_ms();
        let mut counts =
            vec![format!("phrases {}{failed}", answer.phrases()), format!("audio {:.1}s", audio_ms as f64 / 1000.0)];
        if let Some(stream_id) = answer.stream_id() {
            counts.push(format!("stream {stream_id}"));
        }
        let silence_ms = answer.silence_ms();
        if silence_ms > 0 {
            counts.push(format!("kept waiting with {:.1}s of silence", silence_ms as f64 / 1000.0));
        }
        let caught_up_ms = answer.caught_up_ms();
        if caught_up_ms > 0 {
            counts.push(format!("{:.1}s of it to catch up with the station's clock", caught_up_ms as f64 / 1000.0));
        }
        let expects = answer.expects_follow_up();
        if answer.should_listen() {
            counts.push(if expects { "listens after" } else { "listening closed after" }.into());
        }
        let errors_part = if errors.is_empty() { String::new() } else { format!(" | {}", errors.join("; ")) };
        let summary = format!(
            "{} \"{text}\" | {} | {}{errors_part}",
            outcome.as_str(),
            answer.timeline_summary(),
            counts.join(", ")
        );
        if errors.is_empty() {
            tracing::info!(target: "session", "Session {} answer {tag}: {summary}", tag8(&self.id));
        } else {
            tracing::warn!(target: "session", "Session {} answer {tag}: {summary}", tag8(&self.id));
        }
        let mut data = json!({
            "ref": answer.options.r#ref,
            "question": question,
            "outcome": outcome.as_str(),
            "text": text,
            "timeline": answer.timeline_json(),
            "phrases": answer.phrases(),
            "failedPhrases": answer.failed_phrases(),
            "audioMs": audio_ms,
            "shouldListen": answer.should_listen(),
            "expectsFollowUp": expects,
            "dialog": self.deps.dialog.description(),
        });
        if let Some(stream_id) = answer.stream_id() {
            data["streamId"] = json!(stream_id);
        }
        if !errors.is_empty() {
            data["errors"] = json!(errors);
        }
        if silence_ms > 0 {
            data["silenceMs"] = json!(silence_ms);
        }
        if caught_up_ms > 0 {
            data["caughtUpMs"] = json!(caught_up_ms);
        }
        if let Some(reason) = answer.deferred_reason() {
            data["deferred"] = json!(reason);
        }
        self.record(EventDirection::Note, "answerTimeline", Some(format!("{tag} {summary}")), Some(&data), false);
        if deferred {
            self.deliver_later(answer);
        }
        outcome
    }

    // ---------------------------------------------------------------- deferred answers

    /// The station says it gave up on a request (requestStat): an answer of ours still going for it no longer
    /// reaches it, and goes on to be said later; one that cannot be stops.
    fn on_station_error(&self, inner: &mut Inner, r#ref: &str, error: &str) {
        if !station_gave_up_on(error) {
            return;
        }
        let Some(answer) = inner.answer.clone().filter(|answer| answer.options.r#ref == r#ref) else { return };
        if !answer.station_gave_up(error) {
            answer.cancel(&format!("station: {error}"));
        }
    }

    /// An answer the station stopped waiting for goes on detached from the current answer: a new request does not
    /// stop it; «стоп» with nothing else to stop, a cancel of its request or the station's session closing do. Its
    /// words, once complete within DEFERRED_MAX_MS of its start, are said through our push as a reminder is (`say`),
    /// when the station is free (see `free`): it never speaks over a reply.
    fn deliver_later(self: &Arc<Self>, answer: Arc<SpokenAnswer>) {
        let reason = answer.deferred_reason().unwrap_or_default();
        let within = minutes(self.deps.config.deferred_max_ms);
        self.lock().deferred.push(answer.clone());
        self.note_deferred(
            &answer,
            "deferred",
            &format!("{reason}; its words follow through our push within {within}"),
        );
        let session = self.clone();
        tokio::spawn(async move { session.deliver(answer).await });
    }

    async fn deliver(self: Arc<Self>, answer: Arc<SpokenAnswer>) {
        let max_ms = self.deps.config.deferred_max_ms;
        let deadline = answer.started_at().unwrap_or_else(tokio::time::Instant::now) + Duration::from_millis(max_ms);
        let words = match tokio::time::timeout_at(deadline, answer.deferred_text()).await {
            Err(_) => {
                let why = format!("its words were not complete within {}", minutes(max_ms));
                answer.cancel(&why);
                Err(why)
            }
            Ok(None) => Err(answer.cancel_reason().unwrap_or_else(|| "stopped".into())),
            Ok(Some(text)) if without_markup(&text).is_empty() => Err("no words left to say".into()),
            Ok(Some(text)) => self.wait_until_free(&answer, deadline).await.map(|()| text),
        };
        let (status, error) = match words {
            Err(why) => {
                self.note_deferred(&answer, "dropped", &why);
                (RequestStatus::Cancelled, Some(why))
            }
            Ok(text) => {
                // Private words are private still when they come later.
                let private = answer.private();
                let noted = private.as_ref().map_or_else(|| without_markup(&text), |private| private.instead.clone());
                self.note_deferred(&answer, "saying", &format!("\"{noted}\""));
                let said = self.say_as(text, None, None, private).await;
                self.lock().delivering = false;
                self.note_deferred(&answer, said.as_str(), &format!("\"{noted}\""));
                let failed =
                    (said != SayOutcome::Answer(AnswerOutcome::Spoken)).then(|| format!("deferred: {}", said.as_str()));
                (status_of(said, failed.is_some(), false), failed)
            }
        };
        let mut inner = self.lock();
        inner.deferred.retain(|deferred| !Arc::ptr_eq(deferred, &answer));
        self.end_trip(&mut inner, &answer.options.r#ref, status, error.as_deref(), Some(answer.owner));
    }

    /// Waits until the station is free for a moment (`IDLE_SETTLE_MS`), and takes the turn to speak.
    async fn wait_until_free(&self, answer: &SpokenAnswer, deadline: tokio::time::Instant) -> Result<(), String> {
        let mut free_since: Option<tokio::time::Instant> = None;
        loop {
            {
                let mut inner = self.lock();
                if inner.closed_at.is_some() {
                    return Err("the station's session closed".into());
                }
                if answer.cancelled() {
                    return Err(answer.cancel_reason().unwrap_or_else(|| "stopped".into()));
                }
                if Self::free(&inner) {
                    let since = *free_since.get_or_insert_with(tokio::time::Instant::now);
                    if since.elapsed() >= Duration::from_millis(IDLE_SETTLE_MS) {
                        inner.delivering = true;
                        return Ok(());
                    }
                } else {
                    free_since = None;
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(format!("the station was busy for {}", minutes(self.deps.config.deferred_max_ms)));
            }
            tokio::time::sleep(Duration::from_millis(IDLE_CHECK_MS)).await;
        }
    }

    /// Nothing for a deferred answer to speak over: no answer going or still playing, nobody talking, Yandex not
    /// answering, no push of ours waiting, no other deferred answer being said.
    fn free(inner: &Inner) -> bool {
        inner.answer.is_none()
            && inner.voice_requests.is_empty()
            && inner.lingering.is_empty()
            && inner.yandex_relay.is_none()
            && inner.pending_says.is_empty()
            && !inner.delivering
    }

    fn note_deferred(&self, answer: &SpokenAnswer, event: &str, summary: &str) {
        let r#ref = &answer.options.r#ref;
        self.note(
            "deferredAnswer",
            &format!("{} {event}: {summary}", tag8(r#ref)),
            Some(json!({ "ref": r#ref, "event": event })),
        );
    }

    /// Speech for our answers, as TTS_PROVIDER chooses and nothing else: Yandex through our session with the
    /// station's credentials, or our engine (mixed, own). No fallback from one to the other (the owner's choice,
    /// 02.11).
    fn synthesizer(&self, inner: &Inner) -> Synthesize {
        let provider = self.tts_provider();
        if matches!(provider, TtsProvider::Mixed | TtsProvider::Own) {
            return match self.deps.voice.speaker() {
                // A refusal of the Turbo's voice is not silence: the phrase goes to Alice's voice (22.11: Windows'
                // Smart App Control blocked a Windows Turbo's voice engine, and every answer was silent).
                Some(own) => match inner.yandex.clone() {
                    Some(yandex) => with_alice_after(own_synthesizer(own), yandex),
                    None => own_synthesizer(own),
                },
                None => {
                    let reason = format!("TTS_PROVIDER={} without TTS_OWN_URL", provider.as_str());
                    failing(reason)
                }
            };
        }
        if let (TtsProvider::Yandex, Some(yandex)) = (provider, inner.yandex.clone()) {
            // The phrase is asked for at the call, in the answer's order.
            return Arc::new(move |text: String, cancel: CancellationToken| yandex.synthesize(&text, &cancel));
        }
        failing(if provider == TtsProvider::None {
            "speech is off (TTS_PROVIDER=none)".into()
        } else {
            "no SynchronizeState from the station yet: no credentials for Yandex speech".into()
        })
    }

    /// Who says private words (core/private.rs): a voice of the home, whatever voice is chosen, so their text goes to
    /// no cloud. Without one, the voice as set; where the app keeps them from the clouds (`only_home`), nobody says
    /// them, and the voice as set says why, once. No word of them, nor of a voice's own complaint, goes to a log.
    fn private_synthesizer(&self, inner: &Inner, only_home: bool) -> Synthesize {
        let provider = self.tts_provider();
        if provider == TtsProvider::None {
            return failing("speech is off (TTS_PROVIDER=none)".into());
        }
        let at_home = self.deps.voice.at_home();
        let mut voices: Vec<Synthesize> = at_home.iter().cloned().map(own_synthesizer).collect();
        if !only_home {
            if matches!(provider, TtsProvider::Mixed | TtsProvider::Own) {
                let ours = self.deps.voice.speaker();
                let other = ours.filter(|ours| !at_home.as_ref().is_some_and(|home| Arc::ptr_eq(home, ours)));
                voices.extend(other.map(own_synthesizer));
            }
            voices.extend(inner.yandex.clone().map(|yandex| -> Synthesize {
                Arc::new(move |text: String, cancel: CancellationToken| yandex.synthesize_private(&text, &cancel))
            }));
        }
        let why = only_home.then(|| (self.synthesizer(inner), crate::tr!(services::private_needs_home_voice)));
        first_of(voices, why)
    }

    /// Speech in the voice chosen for one phrase (the panel's «Сказать»): ours or Alice's, whatever TTS_PROVIDER says —
    /// the person chose it for this phrase; `can_say_in` told them before if it is not there.
    fn synthesizer_in(&self, inner: &Inner, voice: SayVoice) -> Synthesize {
        match (voice, self.deps.voice.speaker(), inner.yandex.clone()) {
            (SayVoice::Own, Some(own), _) => own_synthesizer(own),
            (SayVoice::Alice, _, Some(yandex)) => {
                Arc::new(move |text: String, cancel: CancellationToken| yandex.synthesize(&text, &cancel))
            }
            (SayVoice::Own, None, _) => failing("no own voice to say it in".into()),
            (SayVoice::Alice, _, None) => failing("no SynchronizeState from the station yet: no Yandex speech".into()),
        }
    }

    /// Yandex's speech in our voice (TTS_PROVIDER=own): its response went to the station as it came, its stream
    /// stays here, and we say its text.
    fn revoice(self: &Arc<Self>, inner: &mut Inner, r#ref: &str, text: &str) {
        self.note("revoiced", &format!("Yandex's \"{text}\" in our voice"), None);
        let answer = self.start_answer(inner, SpokenAnswerOptions::speech_only(r#ref));
        self.spawn_answer(answer, single(text), format!("Yandex's speech \"{text}\""));
    }

    /// Silent end: cancelled, superseded by a new wake word, or the connection is gone.
    fn abort_voice(&self, inner: &mut Inner, key: VoiceKey, reason: &str) {
        // Still listening or recognising: the request ends here, unanswered.
        if let Some(message_id) = inner.voice(key).map(|voice| voice.message_id.clone()) {
            self.end_trip(inner, &message_id, RequestStatus::Cancelled, Some(reason), None);
        }
        self.end_voice(inner, key, reason);
    }

    /// Releases the request and writes its one-line summary plus the full report to the journal.
    fn end_voice(&self, inner: &mut Inner, key: VoiceKey, outcome: &str) {
        let Some(index) = inner
            .voice_requests
            .iter()
            .position(|voice| voice.stream_id == key.stream_id && voice.serial == key.serial)
        else {
            return;
        };
        let previous = inner.voice_requests[index].outcome.clone();
        if !inner.voice_requests[index].close(outcome) {
            return;
        }
        let voice = inner.voice_requests.remove(index);
        let label = match previous.filter(|previous| previous != outcome) {
            Some(previous) => format!("{outcome} (after {previous})"),
            None => outcome.to_string(),
        };
        let speech = voice.speech.report();
        let summary = format!(
            "{label}{} | {} | {}",
            describe_recognition(&voice),
            voice.timeline.summary(),
            describe_speech(&speech, &voice)
        );
        tracing::info!(target: "session", "Session {} voice {}: {summary}", tag8(&self.id), voice.tag());
        let mut data = json!({
            "outcome": label,
            "timeline": voice.timeline,
            "audio": { "bytes": voice.audio_bytes, "frames": voice.audio_frames },
            "speech": speech,
            "interims": voice.interim.count(),
            "partials": voice.partials,
        });
        if let Some(request_id) = &voice.request.request_id {
            data["requestId"] = json!(request_id);
        }
        if let Some(at) = voice.spotter_end_at_bytes {
            data["audio"]["spotterEndAtBytes"] = json!(at);
        }
        if let Some(file) = voice.audio_file() {
            data["audio"]["file"] = json!(file);
        }
        for (key, value) in [
            ("utterance", serde_json::to_value(&voice.utterance).ok()),
            ("recognition", serde_json::to_value(&voice.recognition).ok()),
            ("allAudio", serde_json::to_value(&voice.all_audio).ok()),
            ("voicing", serde_json::to_value(voice.voicing).ok()),
        ] {
            if let Some(value) = value.filter(|value| !value.is_null()) {
                data[key] = value;
            }
        }
        if !voice.interim.text().is_empty() {
            data["lastInterimText"] = json!(voice.interim.text());
        }
        if voice.interim.quiet() {
            data["quietSpeech"] = json!(true);
        }
        if let Some(error) = &voice.error {
            data["error"] = json!(error);
        }
        self.record(
            EventDirection::Note,
            "voiceTimeline",
            Some(format!("{} {summary}", voice.tag())),
            Some(&data),
            false,
        );
    }

    fn save_spotter_log(&self, inner: &mut Inner, stream_id: u32) {
        let Some(index) = inner.spotter_logs.iter().position(|log| log.stream_id == stream_id) else { return };
        let log = inner.spotter_logs.remove(index);
        if log.bytes == 0 {
            return;
        }
        let raw: Vec<u8> = log.chunks.concat();
        let format = log.format.clone().unwrap_or_default();
        let wav = PCM_FORMAT.iter().all(|part| format.contains(part));
        let data = if wav {
            let pcm: Vec<i16> = raw.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
            encode_wav(&pcm, SPEECH_SAMPLE_RATE)
        } else {
            raw
        };
        let name = format!("{}_spotter_{stream_id}.{}", log.time, if wav { "wav" } else { "bin" });
        let file = self.journal.save_audio(&name, data).map(|file| file.to_string_lossy().into_owned());
        let mut details = Map::new();
        if let Some(file) = file {
            details.insert("file".into(), json!(file));
        }
        if let Some(transcript) = &log.transcript {
            details.insert("transcript".into(), json!(transcript));
        }
        self.record(
            EventDirection::Note,
            "spotterLog",
            Some(format!("stream {stream_id}: {} bytes {format}", log.bytes)),
            Some(&Value::Object(details)),
            false,
        );
    }

    fn on_text_input(self: &Arc<Self>, inner: &mut Inner, header: EventHeader, request: AliceRequest, frame: Bytes) {
        if request.event.r#type == AliceEventType::ServerAction {
            return self.on_callback(inner, header, request, frame, false);
        }
        let text = match request.event.r#type {
            AliceEventType::TextInput => {
                request.event.text.as_deref().map(|text| text.trim_matches(is_js_space).to_string())
            }
            _ => None,
        };
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            // Nobody waits for the phrase before any more, as with a new voice request (start_voice): silent Yandex would
            // be told of in the middle of this one's answer.
            if let Some(relay) = &inner.yandex_relay {
                relay.cancel("superseded");
            }
            self.begin_trip(inner, &header.message_id, RequestKind::Text, Some(&text));
            return self.handle_request(inner, &header.message_id, &request, &text, false);
        }
        self.send_empty_response(&header.message_id, &request, Vec::new());
    }

    /// A callback of a command the station ran (server_action): ours by our prefix, the rest are Yandex's commands.
    /// Either way the station gets an empty response, as Yandex sends it; a callback nobody takes is journaled.
    fn on_callback(
        self: &Arc<Self>,
        inner: &mut Inner,
        header: EventHeader,
        request: AliceRequest,
        frame: Bytes,
        waited: bool,
    ) {
        let name = request.event.name.clone().unwrap_or_default();
        let message_id = header.message_id.clone();
        if !waited && self.drops_player_continue(&request) {
            return self.send_empty_response(&message_id, &request, Vec::new());
        }
        if !waited {
            self.deps.skills.player_memory.note_callback(&self.device_tag, &name, chrono::Utc::now());
            // Yandex's player between requests: the panel's widget follows its track and its pauses.
            if !name.starts_with(OUR_CALLBACK_PREFIX) {
                let payload = request.event.payload.clone().map(serde_json::Value::Object);
                self.deps.skills.note_yandex_player(&self.device_tag, &name, payload.as_ref(), now_ms());
            }
            // The station's player started (Yandex's music, our radio): an app that played by itself gives way.
            if name.ends_with("_on_started") {
                self.deps.skills.station_player_started(&self.device_tag);
            }
        }
        if name == *SAY_CALLBACK {
            return self.on_say_callback(inner, &message_id, &request);
        }
        if let Some(handler) = self.deps.skills.callback_handler(&name, request.event.payload.as_ref()) {
            // Ours: an empty response, or one with the commands it brings (the next track).
            let session = self.clone();
            let payload = request.event.payload.clone().unwrap_or_default();
            let device = self.device_tag.clone();
            tokio::spawn(async move {
                let outcome = handler(device, name, payload).await;
                let directives = outcome
                    .map(|outcome| crate::gateway::commands::directives_of(&outcome.commands))
                    .unwrap_or_default();
                session.send_empty_response(&message_id, &request, directives);
            });
            return;
        }
        let ours = name.starts_with(OUR_CALLBACK_PREFIX);
        if !ours && !waited && !self.yandex_available(inner) {
            if let Some(yandex) = inner.yandex.clone() {
                // Right after connecting the station sends what it kept while away, a second before our session is
                // up.
                let session = self.clone();
                tokio::spawn(async move {
                    yandex.ready(YANDEX_OPENING_WAIT_MS).await;
                    let mut inner = session.lock();
                    session.on_callback(&mut inner, header, request, frame, true);
                });
                return;
            }
        }
        if !ours && self.yandex_available(inner) {
            // Yandex's command calls back: Yandex answers it (the next block of a show, a call's next step).
            let label = format!("callback {name}");
            return self.relay_yandex(
                inner,
                None,
                &message_id,
                vec![frame],
                callback_capability(&name),
                &name,
                NO_EVENTS,
                &label,
                player_callback(&name),
                false,
            );
        }
        let shown = if name.is_empty() { "(no name)" } else { name.as_str() };
        let why = if ours { "no handler of ours" } else { "Yandex is not reachable" };
        self.note("callback", &format!("{shown}: {why}, journaled only"), None);
        self.send_empty_response(&message_id, &request, Vec::new());
    }

    /// What the station says of its player in a request: playing, or idle or stopped.
    fn remember_player(&self, request: &AliceRequest) {
        let state = request.device_state.as_ref().and_then(|state| state.player.as_ref()).map(|player| player.state);
        if let Some(state) = state.filter(|state| *state != PlayerState::Unknown) {
            self.deps.skills.player_memory.note(
                &self.device_tag,
                state == PlayerState::Playing,
                "device state",
                chrono::Utc::now(),
                None,
            );
        }
    }

    /// Reconnecting, the station asks to continue its player, and Yandex starts music even an hour after it was
    /// stopped. Right after connecting it goes on only if the player played before the break; later it is a
    /// button's.
    fn drops_player_continue(&self, request: &AliceRequest) -> bool {
        if !is_player_continue(request) || self.connected.elapsed() > Duration::from_millis(RECONNECT_CONTINUE_MS) {
            return false;
        }
        let before = self.deps.skills.player_memory.get(&self.device_tag);
        let now = request
            .device_state
            .as_ref()
            .and_then(|state| state.player.as_ref())
            .map_or_else(|| "not reported".to_string(), |player| name_of(player.state));
        let drop = !before.as_ref().is_some_and(|before| before.playing);
        let action = if drop { "dropped" } else { "passed to Yandex" };
        let was = match &before {
            Some(before) => {
                format!("{} ({}, {})", if before.playing { "playing" } else { "not playing" }, before.by, before.at)
            }
            None => "unknown".into(),
        };
        self.note(
            "playerContinue",
            &format!("{action}: before the break {was}; the station now: {now}"),
            Some(json!({ "before": before, "now": now, "drop": drop })),
        );
        drop
    }

    // ---------------------------------------------------------------- outbound

    /// `quiet` keeps frequent events (interim results) in the journal but out of the console.
    fn send(&self, message: &ServerMessage, quiet: bool) {
        if !self.outbox.is_open() {
            return;
        }
        match self.deps.codec.encode_server(message) {
            Ok(encoded) => {
                self.outbox.send_binary(encoded.frame);
                self.record(
                    EventDirection::Out,
                    kind_of(message),
                    Some(summarize_server(message)),
                    Some(&encoded.encoded),
                    quiet,
                );
            }
            Err(error) => tracing::error!(target: "session", "cannot encode {}: {error}", kind_of(message)),
        }
    }

    /// A frame from Yandex for the station, already edited (refs, stream ids); journaled under its kind.
    fn send_raw(&self, frame: Bytes, kind: &str, summary: String, decoded: &Value) {
        if !self.outbox.is_open() {
            return;
        }
        self.outbox.send_binary(frame);
        self.record(EventDirection::Out, kind, Some(summary), Some(decoded), false);
    }

    /// Audio of an answer: [u32 BE stream id][Ogg pages]. Counted in the answer's timeline, not journaled frame by
    /// frame.
    fn send_audio(&self, stream_id: u32, bytes: &[u8]) {
        if !self.outbox.is_open() || bytes.is_empty() {
            return;
        }
        let mut frame = Vec::with_capacity(4 + bytes.len());
        frame.extend_from_slice(&stream_id.to_be_bytes());
        frame.extend_from_slice(bytes);
        self.outbox.send_binary(Bytes::from(frame));
    }

    // ---------------------------------------------------------------- lifecycle and journal

    fn on_close(&self, code: u16, reason: &str) {
        {
            let mut inner = self.lock();
            if let Some(answer) = &inner.answer {
                answer.cancel("disconnected");
            }
            for answer in &inner.deferred {
                answer.cancel("the station's session closed");
            }
            if let Some(relay) = &inner.yandex_relay {
                relay.cancel("disconnected");
            }
            for (_, relay) in &inner.player_relays {
                relay.cancel("disconnected");
            }
            if let Some(yandex) = &inner.yandex {
                yandex.close();
            }
            let voices: Vec<VoiceKey> = inner
                .voice_requests
                .iter()
                .map(|voice| VoiceKey { stream_id: voice.stream_id, serial: voice.serial })
                .collect();
            for key in voices {
                self.abort_voice(&mut inner, key, "disconnected");
            }
            let logs: Vec<u32> = inner.spotter_logs.iter().map(|log| log.stream_id).collect();
            for stream_id in logs {
                self.save_spotter_log(&mut inner, stream_id);
            }
            self.end_lingering(&mut inner);
            let refs: Vec<String> = inner.trips.iter().map(|(r#ref, _)| r#ref.clone()).collect();
            for r#ref in refs {
                self.end_trip(&mut inner, &r#ref, RequestStatus::Cancelled, Some("disconnected"), None);
            }
            inner.closed_at = Some(now_iso());
        }
        let reason = if reason.is_empty() { String::new() } else { format!(" reason={reason}") };
        self.note("disconnected", &format!("code={code}{reason}"), None);
        self.journal.close();
    }

    // ---------------------------------------------------------------- the request's trip (src/core/requests)

    fn set_trip(inner: &mut Inner, r#ref: &str, trip: Arc<RequestHandle>) {
        match inner.trips.iter_mut().find(|(known, _)| known == r#ref) {
            Some(entry) => entry.1 = trip,
            None => inner.trips.push((r#ref.to_string(), trip)),
        }
    }

    /// Starts following a request under the station's message id; an answer still being played has ended by now.
    fn begin_trip(
        &self,
        inner: &mut Inner,
        r#ref: &str,
        kind: RequestKind,
        text: Option<&str>,
    ) -> Option<Arc<RequestHandle>> {
        self.end_lingering(inner);
        let handle = self.deps.requests.as_ref()?.begin(RequestStart {
            device: self.device_tag.clone(),
            session: Some(self.id.clone()),
            kind,
            text: text.map(str::to_string),
            parent: None,
        });
        Self::set_trip(inner, r#ref, handle.clone());
        // What our player starts from here on is this request's: the station's answers go into its journal.
        let media_base = self.deps.skills.media_base_url(self.host.as_deref());
        self.deps.skills.player.note_request(&self.device_tag, &handle.id(), media_base);
        Some(handle)
    }

    /// Ends a request once the station has said its answer (at most a minute on): its speech step lasts as long.
    fn end_trip_later(
        &self,
        inner: &mut Inner,
        r#ref: &str,
        after_ms: u64,
        status: RequestStatus,
        error: Option<String>,
        owner: Owner,
    ) {
        if let Some(index) = inner.lingering.iter().position(|lingering| lingering.r#ref == r#ref) {
            let earlier = inner.lingering.remove(index);
            earlier.timer.cancel();
            self.end_trip(inner, &earlier.r#ref, earlier.status, earlier.error.as_deref(), Some(earlier.owner));
        }
        let id = self.next_serial.fetch_add(1, Ordering::SeqCst);
        let timer = CancellationToken::new();
        let stop = timer.clone();
        let me = self.me.clone();
        let watched = r#ref.to_string();
        tokio::spawn(async move {
            tokio::select! {
                _ = stop.cancelled() => {}
                _ = tokio::time::sleep(Duration::from_millis(after_ms.min(60_000))) => {
                    let Some(session) = me.upgrade() else { return };
                    let mut inner = session.lock();
                    let Some(index) = inner.lingering.iter().position(|lingering| lingering.r#ref == watched && lingering.id == id) else {
                        return;
                    };
                    let lingering = inner.lingering.remove(index);
                    session.end_trip(&mut inner, &lingering.r#ref, lingering.status, lingering.error.as_deref(), Some(lingering.owner));
                }
            }
        });
        inner.lingering.push(Lingering { r#ref: r#ref.to_string(), id, status, error, owner, timer });
    }

    /// Whatever is still being played ends now: a new request, the station gone.
    fn end_lingering(&self, inner: &mut Inner) {
        for lingering in std::mem::take(&mut inner.lingering) {
            lingering.timer.cancel();
            self.end_trip(inner, &lingering.r#ref, lingering.status, lingering.error.as_deref(), Some(lingering.owner));
        }
    }

    /// Ends a request (only by its claimant, when one is named) and forgets it once it has ended.
    fn end_trip(
        &self,
        inner: &mut Inner,
        r#ref: &str,
        status: RequestStatus,
        error: Option<&str>,
        owner: Option<Owner>,
    ) {
        let Some(handle) = inner.trip(r#ref) else { return };
        handle.finish(status, error, owner);
        if !handle.active() {
            inner.trips.retain(|(known, _)| known != r#ref);
        }
    }

    /// Our recognition's model, as its server says: the one that really listens, not the one ASR_MODEL names.
    fn ear_name(&self) -> Option<String> {
        self.deps.speech.ear()
    }

    /// Which model thinks and where: in the cloud or at home, by the router's profile.
    fn brain_of(&self, profile: Option<ModelProfile>) -> Brain {
        let brain = self.deps.dialog.brain();
        let profile = profile.unwrap_or(ModelProfile::Fast);
        let slot = match profile {
            ModelProfile::Fast => brain.profiles.fast.as_ref(),
            ModelProfile::Smart => brain.profiles.smart.as_ref().or(brain.profiles.fast.as_ref()),
        };
        let cloud = slot.map_or(brain.cloud, |slot| slot.cloud);
        let what = slot.map(|slot| slot.model.clone()).unwrap_or_else(|| match profile {
            ModelProfile::Fast => brain.models.fast.clone(),
            ModelProfile::Smart => brain.models.smart.clone(),
        });
        Brain { by: if cloud { Place::Cloud } else { Place::Own }, what }
    }

    /// Whose voice says our answers now: Alice's through Yandex, or ours.
    fn voice_of(&self) -> (Place, Option<String>) {
        if self.tts_provider() == TtsProvider::Yandex {
            return (Place::Yandex, Some("Алиса".into()));
        }
        (Place::Own, self.deps.voice.own_choice().map(|choice| choice.voice))
    }

    /// No way out now: no route or Wi-Fi link (operations/network_watch.rs), or our session with Yandex cannot open.
    fn no_way_out(&self, inner: &Inner) -> bool {
        station_offline() || inner.yandex.as_ref().is_some_and(|yandex| yandex.unreachable())
    }

    /// The voice that answers now, as the phrase for an outage is kept by it: «Yandex:Алиса», «Own:<voice>».
    fn voice_key(&self) -> String {
        let (place, voice) = self.voice_of();
        format!("{place:?}:{}", voice.unwrap_or_default())
    }

    /// No way out (operations/network_watch.rs): the station says so at once, in the voice that answered while it was
    /// online — not 10 s of waiting for the cloud and then silence or «Не получилось получить ответ» (a tester's Mini 2,
    /// 22.11). The voice that answers now may be another (the Turbo gone with the Wi-Fi): the phrase kept plays all the
    /// same. Called where the request's voice is over and an empty answer would go. False — nothing recorded: the
    /// caller answers as before.
    fn answer_offline(self: &Arc<Self>, inner: &mut Inner, r#ref: &str, request: &AliceRequest) -> bool {
        let Some(audio) = super::offline_phrase::to_play() else { return false };
        self.note("offline", "no way out: the phrase recorded for it, at once", None);
        let mut options = self.answer_options(inner, r#ref, request);
        options.listen = ListenMode::Never;
        options.hold_response_ms = 0;
        let answer = self.start_answer(inner, options);
        let words = super::offline_phrase::words();
        let clip = AudioClip { audio, label: words.clone() };
        self.spawn_answer(answer, futures::stream::iter(vec![AnswerPart::Clip(clip)]).boxed(), words);
        true
    }

    /// After an answer that was spoken: on the station, while it has its way out, the phrase for an outage in the voice
    /// that answers, when none is kept for it (offline_phrase.rs) — one synthesis in the background, tried again only
    /// after a while if it fails.
    fn record_offline_phrase(self: &Arc<Self>) {
        if crate::operations::network_watch::shared().is_none()
            || crate::operations::network_watch::online_now() != Some(true)
        {
            return;
        }
        let voice = self.voice_key();
        if !super::offline_phrase::wanted(&voice) {
            return;
        }
        let synthesize = {
            let inner = self.lock();
            self.synthesizer(&inner)
        };
        let session = self.clone();
        tokio::spawn(async move {
            let cancel = CancellationToken::new();
            let timeout = cancel.clone();
            let timer = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(30)).await;
                timeout.cancel();
            });
            let recorded: anyhow::Result<Bytes> = async {
                let synthesis = synthesize(super::offline_phrase::words(), cancel).await?;
                anyhow::ensure!(synthesis.format == "audio/opus", "the voice gives {}, not Ogg/Opus", synthesis.format);
                let mut audio = Vec::new();
                let mut chunks = synthesis.audio;
                while let Some(chunk) = chunks.next().await {
                    audio.extend_from_slice(&chunk?);
                    anyhow::ensure!(audio.len() <= super::offline_phrase::BIGGEST, "too long for a phrase");
                }
                anyhow::ensure!(!audio.is_empty(), "no audio");
                Ok(Bytes::from(audio))
            }
            .await;
            timer.abort();
            match recorded {
                Ok(audio) => {
                    session.note("offlinePhrase", &format!("recorded in {voice}: {} bytes", audio.len()), None);
                    super::offline_phrase::keep(&voice, audio);
                }
                Err(error) => session.note("offlinePhrase", &format!("not recorded in {voice}: {error}"), None),
            }
        });
    }

    fn note(&self, kind: &str, summary: &str, data: Option<Value>) {
        tracing::info!(target: "session", "Session {} {kind}: {summary}", tag8(&self.id));
        self.record(EventDirection::Note, kind, Some(summary.to_string()), data.as_ref(), false);
    }

    fn record(&self, dir: EventDirection, kind: &str, summary: Option<String>, data: Option<&Value>, quiet: bool) {
        if dir != EventDirection::Note && !quiet {
            let line =
                summary.as_deref().filter(|summary| !summary.is_empty()).map(|s| format!(" {s}")).unwrap_or_default();
            tracing::debug!(target: "session", "Session {} {} {kind}{line}", tag8(&self.id), arrow(dir));
        }
        self.journal.record(dir, kind, summary, data);
    }
}

/// The spotter phrase the station reports is removed from the text along with WAKE_WORDS.
pub fn extra_wake_words(voice: &VoiceRequest) -> Vec<String> {
    let activator = voice.activation.iter().flat_map(|activation| activation.words.iter().cloned());
    voice.request.spotter_phrase.iter().cloned().chain(activator).collect()
}

/// The station has no way out now (operations/network_watch.rs). Only on the station, whose watch runs: a computer's
/// gateway has its own network, not the station's.
fn station_offline() -> bool {
    crate::operations::network_watch::shared().is_some()
        && crate::operations::network_watch::online_now() == Some(false)
}

/// A synthesis that cannot be: every phrase fails with the reason.
/// Our engine's speech: a phrase that begins with a ready one (src/speech/tts/phrase_cache.rs) has its sound at once,
/// the rest synthesized after it, on the same stream.
fn own_synthesizer(own: Arc<crate::speech::tts::own_speech::OwnSpeech>) -> Synthesize {
    Arc::new(move |text: String, cancel: CancellationToken| {
        let own = own.clone();
        async move {
            if let Some((head, rest)) = own.head(&text) {
                let first = futures::stream::once(async move { Ok::<Bytes, anyhow::Error>(head) });
                if rest.trim().is_empty() {
                    return Ok(Synthesis { format: "audio/opus".into(), audio: first.boxed() });
                }
                let tail =
                    futures::stream::once(
                        async move { own.synthesize(&rest, &cancel).await.map(|spoken| spoken.audio) },
                    );
                return Ok(Synthesis { format: "audio/opus".into(), audio: first.chain(tail).boxed() });
            }
            let spoken = own.synthesize(&text, &cancel).await?;
            let audio = futures::stream::once(async move { Ok::<Bytes, anyhow::Error>(spoken.audio) });
            Ok(Synthesis { format: spoken.format, audio: audio.boxed() })
        }
        .boxed()
    })
}

/// Our voice first; when it refuses (before any sound), the phrase in Alice's voice — and «Состояние дома» says why
/// (home/status.rs, `note_turbo_voice`). After a refusal our voice rests a couple of minutes: the phrases go to
/// Alice's at once rather than wait for the same refusal each time.
fn with_alice_after(own: Synthesize, yandex: Arc<YandexSession>) -> Synthesize {
    Arc::new(move |text: String, cancel: CancellationToken| -> BoxFuture<'static, anyhow::Result<Synthesis>> {
        let (own, yandex) = (own.clone(), yandex.clone());
        async move {
            if crate::core::helpers::turbo_voice_failed(crate::core::helpers::VOICE_REST).is_none() {
                match own(text.clone(), cancel.clone()).await {
                    Ok(synthesis) => {
                        crate::core::helpers::note_turbo_voice(None);
                        return Ok(synthesis);
                    }
                    Err(error) if cancel.is_cancelled() => return Err(error),
                    Err(error) => {
                        let why = format!("{error:#}");
                        tracing::warn!(target: "session", "our voice refused, the phrase in Alice's voice: {why}");
                        crate::core::helpers::note_turbo_voice(Some(&why));
                    }
                }
            }
            yandex.synthesize(&text, &cancel).await
        }
        .boxed()
    })
}

/// The first of these voices that takes a private phrase; none — `why` in its own voice, once, and the rest unsaid.
fn first_of(voices: Vec<Synthesize>, why: Option<(Synthesize, String)>) -> Synthesize {
    let voices: Arc<[Synthesize]> = voices.into();
    let told = Arc::new(std::sync::atomic::AtomicBool::new(false));
    Arc::new(move |text: String, cancel: CancellationToken| -> BoxFuture<'static, anyhow::Result<Synthesis>> {
        let (voices, why, told) = (voices.clone(), why.clone(), told.clone());
        async move {
            for voice in voices.iter() {
                match voice(text.clone(), cancel.clone()).await {
                    Ok(synthesis) => return Ok(synthesis),
                    Err(_) if cancel.is_cancelled() => break,
                    Err(_) => tracing::info!(target: "session", "a voice did not take private words"),
                }
            }
            match why.filter(|_| !cancel.is_cancelled() && !told.swap(true, Ordering::Relaxed)) {
                Some((voice, why)) => voice(why, cancel).await,
                None => Err(anyhow::anyhow!("no voice for private words")),
            }
        }
        .boxed()
    })
}

fn failing(reason: String) -> Synthesize {
    Arc::new(move |_text: String, _cancel: CancellationToken| -> BoxFuture<'static, anyhow::Result<Synthesis>> {
        let reason = reason.clone();
        async move { Err(anyhow::anyhow!(reason)) }.boxed()
    })
}

#[cfg(test)]
mod private_tests {
    use super::*;

    /// A voice that writes down what it was asked and takes it or refuses it.
    fn voice(name: &'static str, takes: bool, asked: &Arc<Mutex<Vec<String>>>) -> Synthesize {
        let asked = asked.clone();
        Arc::new(move |text: String, _: CancellationToken| -> BoxFuture<'static, anyhow::Result<Synthesis>> {
            asked.lock().unwrap().push(format!("{name}: {text}"));
            let sound = Synthesis { format: "audio/opus".into(), audio: futures::stream::empty().boxed() };
            let answer = if takes { Ok(sound) } else { Err(anyhow::anyhow!("refused «{text}»")) };
            async move { answer }.boxed()
        })
    }

    fn asked(of: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        std::mem::take(&mut *of.lock().unwrap())
    }

    /// A voice of the home says private words; the next is asked only when it cannot.
    #[tokio::test]
    async fn private_words_go_to_the_first_voice_that_takes_them() {
        let log = Arc::default();
        let say = first_of(vec![voice("home", true, &log), voice("cloud", true, &log)], None);
        assert!(say("Пароль семь.".into(), CancellationToken::new()).await.is_ok());
        assert_eq!(asked(&log), ["home: Пароль семь."]);

        let say = first_of(vec![voice("home", false, &log), voice("cloud", true, &log)], None);
        assert!(say("Пароль семь.".into(), CancellationToken::new()).await.is_ok());
        assert_eq!(asked(&log), ["home: Пароль семь.", "cloud: Пароль семь."]);

        // Cancelled (a new wake word): the words go no further.
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(say("Пароль семь.".into(), cancel).await.is_err());
        assert_eq!(asked(&log), ["home: Пароль семь."]);
    }

    /// For the home's voice alone and it does not take them: the voice as set gets the reason, once, and no word of
    /// theirs, and the error has none either.
    #[tokio::test]
    async fn words_for_the_home_alone_are_not_said_by_another_voice() {
        let log = Arc::default();
        let why = (voice("cloud", true, &log), "Голос дома не готов.".to_string());
        let say = first_of(vec![voice("home", false, &log)], Some(why));
        assert!(say("Пароль семь.".into(), CancellationToken::new()).await.is_ok());
        let error = say("Код девять.".into(), CancellationToken::new()).await.err().unwrap();
        assert_eq!(asked(&log), ["home: Пароль семь.", "cloud: Голос дома не готов.", "home: Код девять."]);
        assert!(!format!("{error:#}").contains("девять"), "{error:#}");
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    /// Speech that went out: the request is answered.
    #[test]
    fn a_spoken_answer_is_answered() {
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Spoken), false, false), RequestStatus::Answered);
    }

    /// The words were there, the sound was not: the request is not answered just because its text was made.
    #[test]
    fn text_without_sound_is_silent() {
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Silent), false, false), RequestStatus::Silent);
    }

    /// A phrase that failed is the stronger word: the same silence is a failure.
    #[test]
    fn text_without_sound_and_a_failed_phrase_is_failed() {
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Silent), true, false), RequestStatus::Failed);
    }

    /// A command without words (the radio's audio_play) is answered; one that only has no words is silence.
    #[test]
    fn a_command_without_words_is_answered() {
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Empty), false, true), RequestStatus::Answered);
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Empty), false, false), RequestStatus::Silent);
    }

    /// An answer the station stopped waiting for is still going: its words follow.
    #[test]
    fn a_deferred_answer_is_active() {
        assert_eq!(status_of(SayOutcome::Answer(AnswerOutcome::Deferred), false, false), RequestStatus::Active);
    }
}

#[cfg(test)]
mod waking {
    use super::*;

    /// A station short of processor begins its request late: the word waits longer before it asks once more.
    #[test]
    fn a_busy_station_is_waited_for_longer() {
        assert_eq!(confirm_ms(None), WAKE_CONFIRM_MS);
        assert_eq!(confirm_ms(Some(0.8)), WAKE_CONFIRM_MS);
        assert_eq!(confirm_ms(Some(2.4)), WAKE_CONFIRM_BUSY_MS);
    }
}
