use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use bytes::Bytes;
use regex::Regex;
use reqwest::header::HeaderMap;
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio_util::sync::CancellationToken;

use super::phrase_cache::Sound as Kept;
use super::say_latin::say_latin;
use super::say_numbers::say_numbers;
use crate::asr::transcript::is_js_space;
use crate::audio::even::EvenVoices;
use crate::audio::ogg_opus_demuxer::{OggOpusDemuxer, OggOpusEvent};
use crate::audio::ogg_opus_encoder::{encode_ogg_opus, EncodeRate};
use crate::audio::opus_pcm_decoder::{OpusPcmDecoder, SPEECH_SAMPLE_RATE};
use crate::audio::pcm::{decode_wav, encode_wav, try_resample};
use crate::languages::letters_to_read;
use crate::program::{Counter, Program, Refusal};
use crate::services::{self, Phrase, Says, Sound};

/// An OpenAI-compatible /audio/speech: tts-server/, OpenAI, …
#[derive(Debug, Clone)]
pub struct OwnSpeechConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub voice: String,
    /// wav or opus.
    pub format: String,
    pub timeout_ms: u64,
}

/// Our synthesis of one phrase: Ogg/Opus, whole (the server's answer is read to its end). The TS gave it as an
/// async iterable of one chunk (the shared Synthesis of the Yandex session).
#[derive(Debug, Clone, PartialEq)]
pub struct Synthesis {
    /// "audio/opus": Ogg/Opus.
    pub format: String,
    pub audio: Bytes,
}

/// Synthesis markup, the way Yandex writes it in output_speech.
static MARKUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<speaker[^>]*>|sil<\[[0-9]+\]>|<\[[^\]]*\]>").expect("a valid pattern"));

/// The text without synthesis markup: other engines would read it aloud. (The same as the station session's
/// withoutMarkup in gateway/uniproxy/spoken-answer.)
fn without_markup(text: &str) -> String {
    let spaced = MARKUP.replace_all(text, " ");
    spaced.split(is_js_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The language a voice of the computer's server speaks, when its name says it: a Piper voice is named by its locale
/// (`en_US-lessac-medium` → `en`), Pokka's and Supertonic's begin with their language (`ru-f`, `en-us-m2`, `uk-m1`).
/// None: the name does not say (Silero's voices, the voice lab's) — they speak Russian.
pub fn voice_language(model: &str, voice: &str) -> Option<String> {
    if matches!(model, "pokka" | "supertonic") {
        let language = voice.split('-').next().unwrap_or(voice);
        let named = language.len() == 2 && language.chars().all(|c| c.is_ascii_lowercase());
        return named.then(|| language.to_string());
    }
    if model != "piper" {
        return None;
    }
    let (locale, _) = voice.split_once('-')?;
    let (language, region) = locale.split_once('_')?;
    let tag = |part: &str, upper: bool| {
        (2..=3).contains(&part.len())
            && part.chars().all(|c| if upper { c.is_ascii_uppercase() } else { c.is_ascii_lowercase() })
    };
    (tag(language, false) && tag(region, true)).then(|| language.to_string())
}

/// Whether text for this voice goes in Russian letters and Russian number words: a Russian voice, or one whose name
/// says no language.
pub fn speaks_russian(model: &str, voice: &str) -> bool {
    voice_language(model, voice).is_none_or(|language| language == "ru")
}

/// Whether numbers and Latin go to this voice as Russian words: by its language when that is known, else by its name.
/// GigaEdge reads them itself, dates and cases too.
fn wants_words(model: &str, voice: &str, language: Option<&str>) -> bool {
    model != "gigaedge" && language.map_or_else(|| speaks_russian(model, voice), |language| language == "ru")
}

/// A voice of the computer's server: the pair it is asked by, and the language it speaks, when its name or its file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputerVoice {
    pub model: String,
    pub voice: String,
    pub language: Option<String>,
}

/// The voices in a server's list of its models. A Piper voice goes by its short name (`alba`), which says no language:
/// `files`, in the order of `voices`, says it (`en_GB-alba-medium`). A server that gives no `files` leaves it out.
fn voices_of(answer: &serde_json::Value) -> Vec<ComputerVoice> {
    let mut list = Vec::new();
    for model in answer["data"].as_array().into_iter().flatten() {
        let (Some(id), Some(voices)) = (model["id"].as_str(), model["voices"].as_array()) else { continue };
        for (at, voice) in voices.iter().enumerate() {
            let Some(voice) = voice.as_str() else { continue };
            let file = model["files"][at].as_str().unwrap_or(voice);
            list.push(ComputerVoice {
                model: id.to_string(),
                voice: voice.to_string(),
                language: voice_language(id, voice).or_else(|| voice_language(id, file)),
            });
        }
    }
    list
}

/// Who says a phrase when the chosen cloned voice cannot: its server is stuck, starting or broken. One of the
/// computer's simple voices (Pokka, Piper, Silero), so a home that is asked is never silent (25.12).
pub trait StandIn: Send + Sync {
    /// The simple voice here now that reads this text, as its server is asked for it (model, voice). None: there is none.
    fn voice(&self, text: &str) -> Option<(String, String)>;
    /// It may be needed in a moment: its server is started, and kept for a while.
    fn wake(&self);
    /// The computer's own server of simple voices, while it is being started or started again: over once it is up, or
    /// once it is not worth waiting for. A voice chosen a moment ago is said a little later, not never (28.12: the
    /// speaker kept silent after «Да, расскажи», its new voice's server was up eight seconds later).
    fn coming(&self) -> futures::future::BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

/// How long a phrase may be in work before the stand-in says it. The owner's word (25.12): longer than a few seconds,
/// so a voice that is only slow is still heard.
const LATE_AFTER: Duration = Duration::from_secs(15);
/// The stand-in's server takes a few seconds to come up: it is started before it is surely needed.
const WAKE_AFTER: Duration = Duration::from_secs(5);
/// A phrase in work for this long holds the voice for all the next ones: its server is started again.
const STUCK_AFTER: Duration = Duration::from_secs(60);
/// How long nobody has been answered before the ready phrases are made.
const QUIET_BEFORE_WARM: Duration = Duration::from_secs(8);
/// How long the stand-in's server is waited for.
const STAND_IN_STARTS: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy)]
struct Patience {
    wake: Duration,
    late: Duration,
    stuck: Duration,
}

const PATIENCE: Patience = Patience { wake: WAKE_AFTER, late: LATE_AFTER, stuck: STUCK_AFTER };

/// Phrases in flight and waiting: for tests and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RouteLoad {
    pub active: usize,
    pub waiting: usize,
}

/// Where a voice is synthesized and how: the env's server (Silero, Piper) or a cloned voice's own server. A cloned
/// voice's model speaks one phrase at a time, while an answer asks for all its phrases at once (spoken-answer): the
/// route queues them here, and a phrase's timeout starts when it is sent, not while it waits.
pub struct SpeechRoute {
    base_url: String,
    timeout_ms: u64,
    /// None: as many at once as asked.
    max_concurrent: Option<usize>,
    slots: Option<Semaphore>,
    load: Mutex<RouteLoad>,
    /// When the phrase in work was sent, on a route of one phrase at a time.
    sent_at: Mutex<Option<Instant>>,
    /// Told when a phrase has been in work for minutes: the server is to be started again.
    on_stuck: Option<Box<dyn Fn() + Send + Sync>>,
    /// Told when the server does not answer at all (refused, gone): it can be started again.
    on_unreachable: Option<Box<dyn Fn() + Send + Sync>>,
    /// Which voice of the server says a phrase in place of the chosen one (`Voices`).
    voices: Option<Voices>,
}

/// A voice of several languages (a character's): by the chosen voice's id and the letters of a phrase
/// (`ru` or `en`, [`letters_to_read`]), the voice that says it and its language. None — the chosen one, whatever
/// the phrase.
pub type Voices = Box<dyn Fn(&str, &str) -> Option<(String, String)> + Send + Sync>;

/// A place on the route; it frees itself when dropped.
pub struct RoutePlace<'a> {
    route: &'a SpeechRoute,
    _permit: Option<SemaphorePermit<'a>>,
}

impl Drop for RoutePlace<'_> {
    fn drop(&mut self) {
        let mut load = self.route.lock();
        load.active = load.active.saturating_sub(1);
        drop(load);
        *self.route.sent() = None;
    }
}

/// A phrase waiting for its place.
struct Waiting<'a>(&'a SpeechRoute);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut load = self.0.lock();
        load.waiting = load.waiting.saturating_sub(1);
    }
}

impl SpeechRoute {
    /// A route that takes every phrase at once.
    pub fn new(base_url: &str, timeout_ms: u64) -> SpeechRoute {
        SpeechRoute::build(base_url, timeout_ms, None, None)
    }

    /// A route that takes `max_concurrent` phrases at a time, the rest wait their turn in order.
    pub fn limited(
        base_url: &str,
        timeout_ms: u64,
        max_concurrent: usize,
        on_unreachable: Option<Box<dyn Fn() + Send + Sync>>,
    ) -> SpeechRoute {
        SpeechRoute::build(base_url, timeout_ms, Some(max_concurrent), on_unreachable)
    }

    fn build(
        base_url: &str,
        timeout_ms: u64,
        max_concurrent: Option<usize>,
        on_unreachable: Option<Box<dyn Fn() + Send + Sync>>,
    ) -> SpeechRoute {
        SpeechRoute {
            base_url: base_url.trim_end_matches('/').to_string(),
            timeout_ms,
            max_concurrent,
            slots: max_concurrent.map(Semaphore::new),
            load: Mutex::new(RouteLoad::default()),
            sent_at: Mutex::new(None),
            on_stuck: None,
            on_unreachable,
            voices: None,
        }
    }

    /// The route of a server whose voices may speak several languages.
    pub fn with_voices(self, voices: Voices) -> SpeechRoute {
        SpeechRoute { voices: Some(voices), ..self }
    }

    /// The route of a server that can be started again when it is stuck in a phrase.
    pub fn with_restart(self, restart: Box<dyn Fn() + Send + Sync>) -> SpeechRoute {
        SpeechRoute { on_stuck: Some(restart), ..self }
    }

    fn sent(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.sent_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// How long the phrase in work has been there; None: the route is free.
    fn in_work(&self) -> Option<Duration> {
        self.sent().map(|at| at.elapsed())
    }

    /// The voice that says a phrase, and its language when the voice's owner knows it.
    fn voice_of(&self, voice: &str, text: &str) -> (String, Option<String>) {
        let letters = letters_to_read(text);
        let found = self.voices.as_ref().zip(letters).and_then(|(voices, letters)| voices(voice, letters));
        match found {
            Some((voice, language)) => (voice, Some(language)),
            None => (voice.to_string(), None),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// Phrases sent at a time; None: as many as asked.
    pub fn max_concurrent(&self) -> Option<usize> {
        self.max_concurrent
    }

    pub fn load(&self) -> RouteLoad {
        *self.lock()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RouteLoad> {
        self.load.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A place in the queue; a cancel while waiting leaves it.
    pub async fn acquire(&self, cancel: &CancellationToken) -> Result<RoutePlace<'_>> {
        let permit = match &self.slots {
            None => None,
            Some(slots) => match slots.try_acquire() {
                Ok(permit) => Some(permit),
                Err(_) => {
                    if cancel.is_cancelled() {
                        bail!("aborted while waiting for the voice");
                    }
                    // Counted while waiting, also when the caller drops the wait.
                    self.lock().waiting += 1;
                    let waiting = Waiting(self);
                    let waited = tokio::select! {
                        permit = slots.acquire() => permit.ok(),
                        _ = cancel.cancelled() => None,
                    };
                    drop(waiting);
                    match waited {
                        Some(permit) => Some(permit),
                        None => bail!("aborted while waiting for the voice"),
                    }
                }
            },
        };
        self.lock().active += 1;
        *self.sent() = Some(Instant::now());
        Ok(RoutePlace { route: self, _permit: permit })
    }

    /// A phrase never ended: whoever runs the server starts it again.
    fn stuck(&self) {
        if let Some(told) = &self.on_stuck {
            told();
        }
    }

    /// The server did not answer at all: whoever runs it is told (a cloned voice's server is started again).
    pub fn unreachable(&self) {
        if let Some(told) = &self.on_unreachable {
            told();
        }
    }
}

impl std::fmt::Debug for SpeechRoute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpeechRoute")
            .field("base_url", &self.base_url)
            .field("timeout_ms", &self.timeout_ms)
            .field("max_concurrent", &self.max_concurrent)
            .field("load", &self.load())
            .finish()
    }
}

/// The phrase sent, and its sound; the route is told when nothing answers there. `heard` is told the answer's status and
/// headers first, and may make a refusal an error of its own (DuoWave's account).
async fn exchange(
    route: &SpeechRoute,
    request: reqwest::RequestBuilder,
    heard: impl FnOnce(u16, &HeaderMap) -> Result<()>,
) -> Result<Bytes> {
    let answer = async {
        let response = request.send().await?;
        let (status, headers) = (response.status(), response.headers().clone());
        Ok::<_, reqwest::Error>((status, headers, response.bytes().await?))
    };
    let (status, headers, bytes) = answer.await.inspect_err(|error| {
        if unreachable(error) {
            route.unreachable();
        }
    })?;
    heard(status.as_u16(), &headers)?;
    if !status.is_success() {
        let text: String = String::from_utf8_lossy(&bytes).chars().take(200).collect();
        bail!("own speech: HTTP {} {text}", status.as_u16());
    }
    Ok(bytes)
}

/// Whether a synthesis failed because nothing answered at all: the voice server is not up (yet).
pub fn is_unreachable(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.downcast_ref::<reqwest::Error>().is_some_and(unreachable))
}

/// The rate of a WAV made from a kept Ogg/Opus: a voice server's usual one.
const KEPT_WAV_RATE: u32 = 24_000;

/// Ogg/Opus as a WAV, mono, at one of the codec's rates.
fn opus_to_wav(audio: &[u8], rate: u32) -> Result<Vec<u8>> {
    let mut decoder = OpusPcmDecoder::at(rate);
    let mut pcm = Vec::new();
    for event in OggOpusDemuxer::new().push(audio) {
        match event {
            OggOpusEvent::Head { head, .. } => decoder.reset(&head),
            OggOpusEvent::Packet { data, .. } => pcm.extend(decoder.decode(&data)),
        }
    }
    if pcm.is_empty() {
        bail!("own speech: no sound in the Ogg/Opus");
    }
    Ok(encode_wav(&pcm, rate))
}

/// Nothing answered: refused, reset, unknown host — not an HTTP error from a server that is there, not a timeout.
fn unreachable(error: &reqwest::Error) -> bool {
    if error.is_timeout() {
        return false;
    }
    if error.is_connect() {
        return true;
    }
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(current) = cause {
        if let Some(io) = current.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind::*;
            if matches!(io.kind(), ConnectionRefused | ConnectionReset | ConnectionAborted | NotConnected | BrokenPipe)
            {
                return true;
            }
        }
        // hyper: the other side closed the connection before its answer (undici's UND_ERR_SOCKET).
        if current.to_string().contains("connection closed before message completed") {
            return true;
        }
        cause = current.source();
    }
    false
}

/// A voice by its full name: the pair and the server that speaks it.
fn named(model: &str, voice: &str, route: &SpeechRoute) -> String {
    format!("{model}/{voice}@{}", route.base_url())
}

struct Chosen {
    config: OwnSpeechConfig,
    route: Arc<SpeechRoute>,
}

/// Our own synthesis through an OpenAI-compatible `POST /audio/speech`, or by a service with a form of its own
/// (speech/services). The station plays Ogg/Opus from TtsSpeak, so a WAV comes back encoded. Yandex's markup is taken
/// out: other engines would read it aloud.
pub struct OwnSpeech {
    env_route: Arc<SpeechRoute>,
    /// Who says the phrases of the voice it was made with, when that one has a form of its own.
    service: Option<Arc<dyn Says>>,
    chosen: Mutex<Chosen>,
    /// Ready phrases kept on disk (phrase_cache.rs): said at once, the rest synthesized after them.
    cache: std::sync::OnceLock<Arc<super::phrase_cache::PhraseCache>>,
    /// What the program handed in; a helper's voice has a client that follows no redirect.
    program: Program,
    /// The voices the env's server named last (`computer_voices`), for the language of one asked by its short name.
    listed: Mutex<Vec<ComputerVoice>>,
    stand_in: std::sync::OnceLock<Arc<dyn StandIn>>,
    patience: Patience,
    /// When a person's phrase was last asked for: the ready ones wait for a pause (`warm`).
    asked_at: Mutex<Option<Instant>>,
    /// DuoWave's voice by subscription: its calls are marked and carry the text's language, and their answers tell
    /// the account's board what the budget is and whether the use is held (docs/plans/cloud-subscription.md, stage
    /// 2). None: any other server.
    counted: Option<Arc<dyn Counter>>,
    /// Told the voice's id when the cloud hub says the plan does not hold it.
    voice_refused: Option<VoiceRefused>,
    /// Told how each phrase asked of the server ended.
    went: std::sync::OnceLock<Went>,
    /// How loud each voice speaks: they all come out at one loudness (`even`).
    even: Arc<EvenVoices>,
}

/// Who is told that a plan does not hold a voice: its id.
pub type VoiceRefused = Box<dyn Fn(&str) + Send + Sync>;

/// Who is told how a phrase ended. None: it was said.
pub type Went = Box<dyn Fn(Option<&anyhow::Error>) + Send + Sync>;

/// One phrase as `POST /audio/speech` takes it; with the text's language where the server reads many.
fn phrase_body(model: &str, voice: &str, input: &str, format: &str, language: Option<String>) -> serde_json::Value {
    let mut body = serde_json::json!({
        "model": model,
        "voice": voice,
        "input": input,
        "response_format": format,
    });
    if let Some(language) = language.filter(|language| !language.trim().is_empty()) {
        body["language"] = serde_json::Value::String(language);
    }
    body
}

/// One phrase ready to be asked for: where, and in what format it comes.
struct Asked {
    route: Arc<SpeechRoute>,
    request: reqwest::RequestBuilder,
    format: String,
    /// The voice asked for, when it is DuoWave's: its answer is the account's too (`account_told`).
    counted: Option<String>,
    /// Who says it, for its loudness (`named`).
    voice: String,
}

/// A phrase's work, ended when nobody waits for it any more, unless it is left to finish (`leave`).
struct Work(Option<tokio::task::JoinHandle<Result<Bytes>>>);

impl Work {
    fn leave(&mut self) {
        self.0 = None;
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        if let Some(work) = self.0.take() {
            work.abort();
        }
    }
}

impl OwnSpeech {
    pub fn new(config: OwnSpeechConfig, program: Program) -> OwnSpeech {
        let service = services::says(&config, &program.http);
        let env_route = Arc::new(match service {
            Some(_) => SpeechRoute::limited(&config.base_url, config.timeout_ms, services::AT_ONCE, None),
            None => SpeechRoute::new(&config.base_url, config.timeout_ms),
        });
        OwnSpeech {
            chosen: Mutex::new(Chosen { config, route: env_route.clone() }),
            env_route,
            service,
            cache: std::sync::OnceLock::new(),
            program,
            listed: Mutex::new(Vec::new()),
            stand_in: std::sync::OnceLock::new(),
            patience: PATIENCE,
            asked_at: Mutex::new(None),
            counted: None,
            voice_refused: None,
            went: std::sync::OnceLock::new(),
            even: Arc::default(),
        }
    }

    /// DuoWave's voice by subscription: the common form, never more than `at_once` phrases asked at a time (the
    /// contract's section 8), each marked and counted on the account's board. `voice_refused` hears of a voice the plan
    /// does not hold.
    pub fn counted(
        config: OwnSpeechConfig,
        program: Program,
        counted: Arc<dyn Counter>,
        at_once: usize,
        voice_refused: VoiceRefused,
    ) -> OwnSpeech {
        let env_route = Arc::new(SpeechRoute::limited(&config.base_url, config.timeout_ms, at_once.max(1), None));
        OwnSpeech {
            chosen: Mutex::new(Chosen { config, route: env_route.clone() }),
            env_route,
            service: None,
            cache: std::sync::OnceLock::new(),
            program,
            listed: Mutex::new(Vec::new()),
            stand_in: std::sync::OnceLock::new(),
            patience: PATIENCE,
            asked_at: Mutex::new(None),
            counted: Some(counted),
            voice_refused: Some(voice_refused),
            went: std::sync::OnceLock::new(),
            even: Arc::default(),
        }
    }

    /// Who says a cloned voice's phrase when its server is stuck or not there.
    pub fn set_stand_in(&self, stand_in: Arc<dyn StandIn>) {
        let _ = self.stand_in.set(stand_in);
    }

    /// The store of ready phrases, once the gateway knows where it lives.
    pub fn set_cache(&self, cache: Arc<super::phrase_cache::PhraseCache>) {
        let _ = self.cache.set(cache);
    }

    /// The voice as the store keys its phrases: the pair that says this one and the server that speaks it.
    fn voice_key(&self, text: &str) -> String {
        let (model, voice, route) = {
            let chosen = self.lock();
            (chosen.config.model.clone(), chosen.config.voice.clone(), chosen.route.clone())
        };
        let (voice, _) = route.voice_of(&voice, &without_markup(text));
        named(&model, &voice, &route)
    }

    /// What a voice's server gave, as loud as every other voice (audio/even.rs). A server that answers in Ogg/Opus is
    /// left as it is: a helper's voice is evened by the helper, and a cloud's would be encoded twice.
    async fn even(&self, voice: String, format: String, bytes: Bytes) -> Result<(String, Bytes)> {
        if format == "opus" {
            return Ok((format, bytes));
        }
        let even = self.even.clone();
        let bytes = tokio::task::spawn_blocking(move || {
            // What is no WAV is told of by whoever reads it next.
            let evened = decode_wav(&bytes).ok().and_then(|wav| even.even(&voice, &wav));
            evened.map_or(bytes, |wav| Bytes::from(encode_wav(&wav.pcm, wav.sample_rate)))
        })
        .await
        .map_err(|error| anyhow!("own speech: the loudness stopped: {error}"))?;
        Ok((format, bytes))
    }

    /// The phrase as the store keeps it in this voice, never asked of the server: None — not kept.
    fn kept(&self, text: &str, sound: Kept) -> Option<Bytes> {
        self.cache.get()?.get(&self.voice_key(text), sound, text)
    }

    /// The same as a WAV, made of the Ogg/Opus where that alone is kept (a hub on the speaker). For a short phrase.
    pub fn kept_wav(&self, text: &str) -> Option<Bytes> {
        self.kept(text, Kept::Wav).or_else(|| {
            let opus = self.kept(text, Kept::Opus)?;
            opus_to_wav(&opus, KEPT_WAV_RATE).ok().map(Bytes::from)
        })
    }

    /// A phrase that begins with a ready one: its Ogg/Opus, and what is left to synthesize after it.
    pub fn head(&self, text: &str) -> Option<(Bytes, String)> {
        let cache = self.cache.get()?;
        cache.head(&self.voice_key(text), Kept::Opus, text)
    }

    /// Ready phrases kept ahead in this voice, in the kinds of sound the store keeps: what is kept already only noted, the
    /// rest synthesized one after another. A phrase that fails is left out.
    pub async fn warm(&self, texts: &[String], cancel: &CancellationToken) {
        let Some(cache) = self.cache.get().cloned() else { return };
        for text in texts {
            if cancel.is_cancelled() {
                return;
            }
            let voice = self.voice_key(text);
            if cache.has(&voice, text) {
                cache.note(&voice, text);
                continue;
            }
            self.pause(cancel).await;
            if cancel.is_cancelled() {
                return;
            }
            // Said once for every kind: a slow voice took twice as long to make each phrase twice.
            let said = match self.ask(text, cancel).await {
                Ok(said) => said,
                Err(error) => {
                    tracing::debug!(target: "tts", "a ready phrase is not kept: {error:#}");
                    continue;
                }
            };
            let made = async {
                let opus = Self::in_opus(said.clone()).await?.audio;
                let wav = if cache.keeps(Kept::Wav) { Some(Self::in_wav(said).await?) } else { None };
                Ok::<_, anyhow::Error>((opus, wav))
            };
            match made.await {
                Ok((opus, wav)) => {
                    cache.put(&voice, Kept::Opus, text, &opus);
                    if let Some(wav) = wav {
                        cache.put(&voice, Kept::Wav, text, &wav);
                    }
                }
                Err(error) => tracing::debug!(target: "tts", "a ready phrase is not kept: {error:#}"),
            }
        }
    }

    /// Waits till nobody is being answered in this voice: a ready phrase takes no place of a person's (28.12: a cloned
    /// voice made the ready ones for two minutes, and an answer waited behind each).
    async fn pause(&self, cancel: &CancellationToken) {
        loop {
            let load = self.lock().route.load();
            let asked = self.asked().map(|at| at.elapsed());
            let quiet = asked.is_none_or(|since| since >= QUIET_BEFORE_WARM);
            if (quiet && load.active == 0 && load.waiting == 0) || cancel.is_cancelled() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    fn asked(&self) -> Option<Instant> {
        *self.asked_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A person is answered now.
    fn person(&self) {
        *self.asked_at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Chosen> {
        self.chosen.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// What speaks now — the pair can change at runtime (the panel's model settings).
    pub fn description(&self) -> String {
        let form = if self.service().is_some() { "" } else { "/audio/speech" };
        let chosen = self.lock();
        format!("{}/{} via {}{form}", chosen.config.model, chosen.config.voice, chosen.route.base_url())
    }

    /// Who says a phrase of the voice chosen now by a form of its own. None: it goes by the common one.
    fn service(&self) -> Option<&dyn Says> {
        self.service.as_deref().filter(|_| Arc::ptr_eq(&self.lock().route, &self.env_route))
    }

    /// A person has begun to speak: the voice may be asked for a phrase soon.
    pub fn soon(&self) {
        if let Some(service) = self.service() {
            let voice = self.lock().config.voice.clone();
            service.soon(&voice);
        }
    }

    /// The server the current voice is asked from.
    pub fn base_url(&self) -> String {
        self.lock().route.base_url().to_string()
    }

    /// The env's server (TTS_OWN_URL), whatever voice speaks now: the apps' voices are asked from it
    /// (`synthesize_wav_as`, `computer_voices`).
    pub fn env_base_url(&self) -> &str {
        self.env_route.base_url()
    }

    /// Another voice from the next request on: the server picks the engine by the pair in each call. Without a route
    /// the env's server speaks (Silero, Piper); a cloned voice brings its own.
    pub fn choose(&self, model: &str, voice: &str, route: Option<Arc<SpeechRoute>>) {
        let mut chosen = self.lock();
        chosen.config.model = model.to_string();
        chosen.config.voice = voice.to_string();
        chosen.route = route.unwrap_or_else(|| self.env_route.clone());
    }

    pub async fn synthesize(&self, text: &str, cancel: &CancellationToken) -> Result<Synthesis> {
        self.person();
        if let Some(audio) = self.kept(text, Kept::Opus) {
            return Ok(Synthesis { format: "audio/opus".into(), audio });
        }
        Self::in_opus(self.ask_or_stand_in(text, cancel).await?).await
    }

    async fn in_opus((format, bytes): (String, Bytes)) -> Result<Synthesis> {
        if format == "opus" {
            return Ok(Synthesis { format: "audio/opus".into(), audio: bytes });
        }
        // Full band: at 16 kHz our voice sounded like a phone line next to Alice's. Encoding is CPU work, off the
        // async threads. The rate is the server's word: bounded, so a bogus one fails this phrase, not the gateway.
        let audio = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
            let wav = decode_wav(&bytes)?;
            encode_ogg_opus(&try_resample(&wav.pcm, wav.sample_rate, 48000)?, EncodeRate::FullBand)
        })
        .await
        .map_err(|error| anyhow!("own speech: the encoder stopped: {error}"))??;
        Ok(Synthesis { format: "audio/opus".into(), audio: Bytes::from(audio) })
    }

    /// The same phrase for a computer's speakers (the talk without a station) and a phone's: a WAV, 16-bit mono.
    /// The server's WAV keeps its rate — only its header is written anew, whole; a server that answers in Ogg/Opus is
    /// decoded, which gives 16 kHz. A ready phrase kept as Ogg/Opus alone (a hub on the speaker) is decoded at once,
    /// without the voice server.
    pub async fn synthesize_wav(&self, text: &str, cancel: &CancellationToken) -> Result<Bytes> {
        self.person();
        if let Some(wav) = self.kept(text, Kept::Wav) {
            return Ok(wav);
        }
        if let Some(opus) = self.kept(text, Kept::Opus) {
            match tokio::task::spawn_blocking(move || opus_to_wav(&opus, KEPT_WAV_RATE)).await {
                Ok(Ok(wav)) => return Ok(Bytes::from(wav)),
                Ok(Err(error)) => tracing::warn!(target: "tts", "a ready phrase is not read, said anew: {error:#}"),
                Err(error) => tracing::warn!(target: "tts", "a ready phrase is not read, said anew: {error}"),
            }
        }
        Self::in_wav(self.ask_or_stand_in(text, cancel).await?).await
    }

    async fn in_wav((format, bytes): (String, Bytes)) -> Result<Bytes> {
        let wav = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
            if format == "opus" {
                return opus_to_wav(&bytes, SPEECH_SAMPLE_RATE);
            }
            let wav = decode_wav(&bytes)?;
            Ok(encode_wav(&wav.pcm, wav.sample_rate))
        })
        .await
        .map_err(|error| anyhow!("own speech: the decoder stopped: {error}"))??;
        Ok(Bytes::from(wav))
    }

    /// The phrase in the chosen voice, or in the stand-in's when a cloned voice is late with it or cannot say it. Late
    /// is by the phrase in work: the ones behind it in the queue are not late while it goes on. A phrase left behind
    /// is finished for nobody, so the queue knows when the server is free; one that never ends has it started again.
    async fn ask_or_stand_in(&self, text: &str, cancel: &CancellationToken) -> Result<(String, Bytes)> {
        let stand_in = self.stand_in.get().filter(|_| {
            // Only for a cloned voice, and never a cloud's: private words come here too.
            !Arc::ptr_eq(&self.lock().route, &self.env_route) && (self.program.at_home)(self.env_route.base_url())
        });
        let Some(stand_in) = stand_in else { return self.ask(text, cancel).await };
        let Asked { route, request, format, voice, .. } = self.request_of(text);
        let sent = Arc::new(AtomicBool::new(false));
        let Patience { late, stuck, .. } = self.patience;
        let mut work = Work(Some(tokio::spawn({
            let (route, sent, cancel) = (route.clone(), sent.clone(), cancel.clone());
            async move {
                let place = route.acquire(&cancel).await?;
                sent.store(true, Ordering::SeqCst);
                let began = Instant::now();
                let answered = tokio::time::timeout(stuck, exchange(&route, request, |_, _| Ok(()))).await;
                drop(place);
                let answer =
                    answered.unwrap_or_else(|_| Err(anyhow!("own speech: no answer in {} s", stuck.as_secs())));
                // The minute is over, or the silent connection broke before it (reqwest gives one up after about half a
                // minute): the server is stuck all the same. An answer that refuses the phrase is an answer.
                let silent = |error: &anyhow::Error| !error.to_string().contains("HTTP ");
                if began.elapsed() >= late && answer.as_ref().is_err_and(silent) {
                    route.stuck();
                }
                answer
            }
        })));
        let asked_at = Instant::now();
        let mut woken = false;
        let why = loop {
            let Some(running) = work.0.as_mut() else { bail!("own speech cancelled") };
            tokio::select! {
                biased;
                _ = cancel.cancelled() => bail!("own speech cancelled"),
                done = running => {
                    work.leave();
                    match done.map_err(|error| anyhow!("own speech: {error}")).and_then(|answer| answer) {
                        Ok(bytes) => return self.even(voice, format, bytes).await,
                        Err(_) if cancel.is_cancelled() => bail!("own speech cancelled"),
                        Err(error) => break error,
                    }
                }
                _ = tokio::time::sleep(self.patience.wake.min(Duration::from_millis(250))) => {
                    let in_work = route.in_work().unwrap_or_default();
                    if in_work >= self.patience.wake && !woken {
                        woken = true;
                        if stand_in.voice(text).is_some() {
                            stand_in.wake();
                        }
                    }
                    // With nobody to stand in the phrase is waited for as long as before.
                    if in_work >= self.patience.late && stand_in.voice(text).is_some() {
                        break anyhow!("no answer in {} s", asked_at.elapsed().as_secs());
                    }
                    if in_work >= Duration::from_millis(route.timeout_ms()).max(self.patience.late) {
                        if sent.load(Ordering::SeqCst) {
                            work.leave();
                        }
                        bail!("own speech: no answer in {} s", asked_at.elapsed().as_secs());
                    }
                }
            }
        };
        if sent.load(Ordering::SeqCst) {
            work.leave();
        }
        let Some((model, voice)) = stand_in.voice(text) else { return Err(why) };
        tracing::warn!(target: "tts", "the chosen voice does not say a phrase ({why:#}): {model}/{voice} stands in");
        stand_in.wake();
        let deadline = Instant::now() + STAND_IN_STARTS;
        loop {
            match self.synthesize_wav_as(&model, &voice, text, cancel).await {
                Ok(wav) => return Ok(("wav".into(), wav)),
                Err(error) if is_unreachable(&error) && Instant::now() < deadline => tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(300)) => {}
                    _ = cancel.cancelled() => bail!("own speech cancelled"),
                },
                Err(error) if cancel.is_cancelled() => return Err(error),
                Err(error) => {
                    tracing::warn!(target: "tts", "the stand-in voice {model}/{voice} does not speak: {error:#}");
                    // The chosen voice's own reason: it is what is to be put right.
                    return Err(why);
                }
            }
        }
    }

    /// One phrase asked of the voice server: the format it answered in (`opus`, or a WAV) and its bytes.
    async fn ask(&self, text: &str, cancel: &CancellationToken) -> Result<(String, Bytes)> {
        if let Some(server) = self.stand_in.get().filter(|_| Arc::ptr_eq(&self.lock().route, &self.env_route)) {
            tokio::select! {
                _ = server.coming() => {}
                _ = cancel.cancelled() => bail!("own speech cancelled"),
            }
        }
        if let Some(service) = self.service() {
            return self.ask_service(service, text, cancel).await;
        }
        let Asked { route, request, format, counted, voice } = self.request_of(text);
        let place = route.acquire(cancel).await?;
        let request = request.timeout(Duration::from_millis(route.timeout_ms()));
        let heard = |status: u16, headers: &HeaderMap| match &counted {
            Some(voice) => self.account_told(voice, status, headers),
            None => Ok(()),
        };
        let answered = tokio::select! {
            answered = exchange(&route, request, heard) => answered,
            _ = cancel.cancelled() => bail!("own speech cancelled"),
        };
        drop(place);
        self.tells(answered.as_ref().err());
        self.even(voice, format, answered?).await
    }

    /// The account's board hears of every answer of DuoWave's voice: the pocket it names, and a refusal that holds the
    /// voice (the budget, the plan, the key). A hold is an error of its own: the next voice says the phrase, and nothing
    /// says that a voice broke.
    fn account_told(&self, voice: &str, status: u16, headers: &HeaderMap) -> Result<()> {
        let Some(counted) = &self.counted else { return Ok(()) };
        match counted.answered(status, headers) {
            Some(Refusal::Held(held)) => {
                tracing::info!(target: "tts", "{held}: the next voice speaks");
                return Err(held);
            }
            Some(Refusal::Voice) => {
                if let Some(told) = &self.voice_refused {
                    told(voice);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A phrase asked of a service with a form of its own, by the same rules: its turn, its time, the cancel.
    async fn ask_service(&self, service: &dyn Says, text: &str, cancel: &CancellationToken) -> Result<(String, Bytes)> {
        let (text, voice) = (without_markup(text), self.lock().config.voice.clone());
        if !text.contains(char::is_alphanumeric) {
            bail!("own speech: no words to say");
        }
        let language = (self.program.language_of)(&text);
        let phrase = Phrase { text: &text, language: &language, voice: &voice };
        let _place = self.env_route.acquire(cancel).await?;
        let time = Duration::from_millis(self.env_route.timeout_ms());
        let said = tokio::select! {
            said = tokio::time::timeout(time, service.say(phrase)) => said,
            _ = cancel.cancelled() => bail!("own speech cancelled"),
        };
        let said = said.unwrap_or_else(|_| Err(anyhow!("own speech: no answer in {} s", time.as_secs())));
        self.tells(said.as_ref().err());
        let (format, bytes) = match said? {
            Sound::Opus(bytes) => ("opus", bytes),
            Sound::Wav(bytes) => ("wav", bytes),
        };
        self.even(self.voice_key(&text), format.into(), bytes).await
    }

    fn tells(&self, error: Option<&anyhow::Error>) {
        if let Some(went) = self.went.get() {
            went(error);
        }
    }

    /// Who is to know how each phrase ends.
    pub fn on_went(&self, went: Went) {
        let _ = self.went.set(went);
    }

    /// The request for a phrase in the voice chosen now.
    fn request_of(&self, text: &str) -> Asked {
        let (config, route) = {
            let chosen = self.lock();
            (chosen.config.clone(), chosen.route.clone())
        };
        // The env's server keeps its key and format; a cloned voice's server is ours: no key, WAV.
        let env = Arc::ptr_eq(&route, &self.env_route);
        let api_key = if env { config.api_key.clone() } else { None };
        let format = if env { config.format.clone() } else { "wav".to_string() };
        // Silero and Piper at home skip digits and Latin: for a Russian voice numbers go in words, Latin in Russian
        // letters. A voice of another language reads its own text as it is (docs/plans/onboarding-computer.md, part
        // E), and a cloud's voice reads everything itself, in any language.
        let plain = without_markup(text);
        let local = (self.program.at_home)(route.base_url());
        // A character of several languages: the voice of the phrase's own. What the voice is given goes by that voice.
        let (voice, language) = route.voice_of(&config.voice, &plain);
        let words = local && wants_words(&config.model, &voice, language.as_deref());
        let input = if words { say_numbers(&say_latin(&plain)) } else { plain };
        // DuoWave's voice reads many languages: it is told the phrase's, by its letters, else the home's (the contract's
        // section 8). No other server knows the field.
        let counted = self.counted.as_ref().filter(|_| env);
        let told = counted.map(|_| language.unwrap_or_else(|| (self.program.language_of)(&input)));
        let body = phrase_body(&config.model, &voice, &input, &format, told);
        let asked = services::cards::asked_at(&format!("{}/audio/speech", route.base_url()));
        let mut request = self.program.http.post(asked).json(&body);
        if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        if let Some(counted) = counted {
            request = counted.mark(request);
        }
        let counted = counted.map(|_| config.voice.clone());
        let voice = named(&config.model, &voice, &route);
        Asked { route, request, format, counted, voice }
    }

    /// A voice of the computer's own server (Silero, Piper), chosen by the asker, apart from the household's: a WAV at the
    /// server's rate, as loud as every voice (`system/voice` → `synth`, docs/plans/feed.md, stage 4). An app voices its
    /// lines into its folder with it.
    pub async fn synthesize_wav_as(
        &self,
        model: &str,
        voice: &str,
        text: &str,
        cancel: &CancellationToken,
    ) -> Result<Bytes> {
        let api_key = self.lock().config.api_key.clone();
        let route = self.env_route.clone();
        let plain = without_markup(text);
        let words = wants_words(model, voice, self.language_of(model, voice).await.as_deref());
        let input = if words { say_numbers(&say_latin(&plain)) } else { plain };
        let body = serde_json::json!({
            "model": model,
            "voice": voice,
            "input": input,
            "response_format": "wav",
        });
        let place = route.acquire(cancel).await?;
        let mut request = self
            .program
            .http
            .post(format!("{}/audio/speech", route.base_url()))
            .json(&body)
            .timeout(Duration::from_millis(route.timeout_ms().max(30_000)));
        if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        let answered = tokio::select! {
            answered = async {
                let response = request.send().await?;
                let status = response.status();
                Ok::<_, reqwest::Error>((status, response.bytes().await?))
            } => answered,
            _ = cancel.cancelled() => {
                drop(place);
                bail!("own speech cancelled");
            }
        };
        drop(place);
        let (status, bytes) = answered?;
        if !status.is_success() {
            let text: String = String::from_utf8_lossy(&bytes).chars().take(200).collect();
            bail!("сервер голоса: HTTP {} {text}", status.as_u16());
        }
        decode_wav(&bytes).map_err(|error| anyhow!("сервер голоса ответил не WAV: {error}"))?;
        Ok(self.even(named(model, voice, &route), "wav".into(), bytes).await?.1)
    }

    /// The computer server's voices, one after another, as it lists them (`GET /models`).
    pub async fn computer_voices(&self) -> Result<Vec<ComputerVoice>> {
        let api_key = self.lock().config.api_key.clone();
        let mut request =
            self.program.http.get(format!("{}/models", self.env_route.base_url())).timeout(Duration::from_secs(5));
        if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        let answer: serde_json::Value = request.send().await?.error_for_status()?.json().await?;
        let voices = voices_of(&answer);
        *self.listed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = voices.clone();
        Ok(voices)
    }

    /// The language of a Piper voice, by its name or by the server's list; one the list does not have yet makes it asked
    /// for again. None: nobody says, or it is not Piper's.
    async fn language_of(&self, model: &str, voice: &str) -> Option<String> {
        if model != "piper" {
            return None;
        }
        let named = voice_language(model, voice);
        if named.is_some() {
            return named;
        }
        let of = |list: &[ComputerVoice]| {
            list.iter().find(|one| one.model == model && one.voice == voice).map(|one| one.language.clone())
        };
        let known = of(&self.listed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        match known {
            Some(language) => language,
            None => of(&self.computer_voices().await.unwrap_or_default()).flatten(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use axum::Router;
    use serde_json::Value;
    use tokio::net::TcpListener;

    use super::*;
    use crate::audio::even::{Loudness, TARGET_LUFS};
    use crate::audio::ogg_opus_demuxer::{OggOpusDemuxer, OggOpusEvent};
    use crate::audio::pcm::{dbfs, encode_wav, levels, resample};
    use crate::test_audio::voice;
    use crate::tts::phrase_cache::PhraseCache;

    #[test]
    fn a_voice_of_another_language_gets_its_text_as_it_is_and_russian_ones_get_russian_letters() {
        assert_eq!(voice_language("piper", "en_US-lessac-medium").as_deref(), Some("en"));
        assert_eq!(voice_language("piper", "ru_RU-denis-medium").as_deref(), Some("ru"));
        assert_eq!(voice_language("piper", "de_DE-thorsten-high").as_deref(), Some("de"));
        assert_eq!(voice_language("piper", "denis"), None, "a short name says no language");
        assert_eq!(voice_language("silero", "xenia"), None);
        assert!(!speaks_russian("piper", "en_US-lessac-medium"));
        assert!(speaks_russian("piper", "ru_RU-irina-medium"));
        assert!(speaks_russian("silero", "baya"), "Silero's voices are Russian");
        assert!(speaks_russian("cosyvoice", "own-voice-1"), "the voice lab's: as before");
        assert!(wants_words("pokka", "ru", None) && wants_words("pokka", "ru-f", None));
        assert!(!wants_words("pokka", "en-us-m2", None) && !wants_words("supertonic", "uk-m1", None));
        assert!(!wants_words("gigaedge", "ru", None), "GigaEdge reads numbers and Latin itself");
        assert!(!wants_words("gigaedge", "ru", Some("ru")), "also when the language is known");
        assert!(wants_words("omnivoice", "c-arthur", Some("ru")));
        assert!(!wants_words("omnivoice", "c-arthur-en", Some("en")), "by the voice that says the phrase");
    }

    #[tokio::test]
    async fn a_voice_that_goes_by_its_short_name_is_read_to_in_its_own_language() {
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let asked = Arc::new(AtomicUsize::new(0));
        let wav = encode_wav(&resample(&voice(300.0, -20.0), 16000, 22050), 22050);
        // `files`: a server of ours says each Piper voice's file; an older one or somebody else's does not.
        let serve = |files: bool| {
            let (heard, asked, wav) = (heard.clone(), asked.clone(), wav.clone());
            async move {
                let app = Router::new()
                    .route(
                        "/v1/audio/speech",
                        post(move |body: String| async move {
                            let body: Value = serde_json::from_str(&body).unwrap();
                            heard.lock().unwrap().push(body["input"].as_str().unwrap().to_string());
                            ([("content-type", "audio/wav")], wav)
                        }),
                    )
                    .route(
                        "/v1/models",
                        axum::routing::get(move || async move {
                            asked.fetch_add(1, Ordering::SeqCst);
                            let mut piper = serde_json::json!({ "id": "piper", "voices": ["alba", "irina"] });
                            if files {
                                piper["files"] = serde_json::json!(["en_GB-alba-medium", "ru_RU-irina-medium"]);
                            }
                            axum::Json(serde_json::json!({ "data": [piper, { "id": "silero", "voices": ["baya"] }] }))
                        }),
                    );
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let url = format!("http://{}/v1", listener.local_addr().unwrap());
                tokio::spawn(async move { axum::serve(listener, app).await });
                url
            }
        };
        let cancel = CancellationToken::new();

        let speech = own_voice(config(&serve(true).await, "wav"));
        for (voice, text) in [("alba", "The cat, 14 of them."), ("irina", "14 котов"), ("en_GB-alba-medium", "Bye 5")]
        {
            speech.synthesize_wav_as("piper", voice, text, &cancel).await.unwrap();
        }
        speech.synthesize_wav_as("silero", "baya", "5 котов", &cancel).await.unwrap();
        assert_eq!(*heard.lock().unwrap(), ["The cat, 14 of them.", "четырнадцать котов", "Bye 5", "пять котов"]);
        assert_eq!(asked.load(Ordering::SeqCst), 1, "the list is asked for once, not at every line");
        let languages: Vec<_> = speech.computer_voices().await.unwrap().into_iter().map(|one| one.language).collect();
        assert_eq!(languages, [Some("en".to_string()), Some("ru".to_string()), None]);

        heard.lock().unwrap().clear();
        let older = own_voice(config(&serve(false).await, "wav"));
        older.synthesize_wav_as("piper", "irina", "14 котов", &cancel).await.unwrap();
        assert_eq!(*heard.lock().unwrap(), ["четырнадцать котов"], "as before");
    }

    #[derive(Default)]
    struct Heard {
        requests: Mutex<Vec<(Value, Option<String>)>>,
        in_flight: AtomicUsize,
        most_at_once: AtomicUsize,
    }

    /// A voice server: answers every phrase with `ms` of speech at `rate` after `delay_ms`, as Piper (22 kHz) or a
    /// cloned voice (24 kHz, one phrase at a time) would.
    async fn voice_server(ms: f64, rate: u32, delay_ms: u64) -> (String, Arc<Heard>) {
        wav_server(encode_wav(&resample(&voice(ms, -20.0), 16000, rate), rate), delay_ms).await
    }

    /// A voice server that answers every phrase with this WAV after `delay_ms`.
    async fn wav_server(wav: Vec<u8>, delay_ms: u64) -> (String, Arc<Heard>) {
        let heard = Arc::new(Heard::default());
        let app = Router::new()
            .route(
                "/v1/audio/speech",
                post(move |State(heard): State<Arc<Heard>>, headers: HeaderMap, body: String| {
                    let wav = wav.clone();
                    async move {
                        let now = heard.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                        heard.most_at_once.fetch_max(now, Ordering::SeqCst);
                        let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).map(str::to_string);
                        heard.requests.lock().unwrap().push((serde_json::from_str(&body).unwrap(), auth));
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        heard.in_flight.fetch_sub(1, Ordering::SeqCst);
                        ([("content-type", "audio/wav")], wav)
                    }
                }),
            )
            .with_state(heard.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, heard)
    }

    fn config(url: &str, format: &str) -> OwnSpeechConfig {
        OwnSpeechConfig {
            base_url: url.to_string(),
            api_key: None,
            model: "silero".into(),
            voice: "xenia".into(),
            format: format.into(),
            timeout_ms: 20_000,
        }
    }

    fn own_voice(config: OwnSpeechConfig) -> OwnSpeech {
        OwnSpeech::new(config, crate::test_program())
    }

    fn packets(audio: &[u8]) -> usize {
        OggOpusDemuxer::new().push(audio).iter().filter(|event| matches!(event, OggOpusEvent::Packet { .. })).count()
    }

    /// What a speaker's hub makes ahead: Ogg alone. A phone's WAV comes from it, whole and at the voice's own band, with
    /// nothing asked of the server again.
    #[tokio::test]
    async fn a_hub_on_the_speaker_keeps_ready_phrases_as_ogg_and_makes_a_phones_wav_from_it() {
        let (url, heard) = voice_server(500.0, 24000, 0).await;
        let dir = tempfile::tempdir().unwrap();
        let speech = own_voice(config(&url, "wav"));
        speech.set_cache(Arc::new(PhraseCache::on_a_station(dir.path().to_path_buf())));
        let cancel = CancellationToken::new();
        speech.warm(&["Делаю.".to_string()], &cancel).await;
        let kinds: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path().extension().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(kinds, ["ogg"]);

        let wav = decode_wav(&speech.synthesize_wav("Делаю.", &cancel).await.unwrap()).unwrap();
        assert_eq!((wav.sample_rate, wav.pcm.len()), (24000, 12000));
        // A last word, said when the voice is closed, comes from the store alone.
        assert_eq!(rate_of(&speech.kept_wav("Делаю.").expect("kept")), 24000);
        assert_eq!(speech.kept_wav("Готово."), None);
        assert!((dbfs(levels(&wav.pcm).rms) + 20.0).abs() < 3.0, "the sound itself, not silence");
        assert_eq!(packets(&speech.synthesize("Делаю.", &cancel).await.unwrap().audio), 25);
        assert_eq!(heard.requests.lock().unwrap().len(), 1, "said once");
        speech.warm(&["Делаю.".to_string()], &cancel).await;
        assert_eq!(heard.requests.lock().unwrap().len(), 1, "and kept");

        // A file that is no sound any more: the phrase is said anew.
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            std::fs::write(entry.unwrap().path(), b"broken").unwrap();
        }
        assert_eq!(rate_of(&speech.synthesize_wav("Делаю.", &cancel).await.unwrap()), 24000);
        assert_eq!(heard.requests.lock().unwrap().len(), 2);
    }

    /// A service with a form of its own is as loud as any other voice: its sound comes by another way than a server's.
    #[tokio::test]
    async fn a_services_own_voice_comes_out_as_loud_as_the_rest() {
        struct Quiet;
        impl Says for Quiet {
            fn say<'a>(&'a self, _: Phrase<'a>) -> futures::future::BoxFuture<'a, Result<Sound>> {
                Box::pin(async { Ok(Sound::Wav(encode_wav(&voice(1000.0, -32.0), SPEECH_SAMPLE_RATE).into())) })
            }
        }
        let mut speech = own_voice(config("http://127.0.0.1:9/v1", "wav"));
        speech.service = Some(Arc::new(Quiet));
        let wav = speech.synthesize_wav("Делаю.", &CancellationToken::new()).await.unwrap();
        let wav = decode_wav(&wav).unwrap();
        let loud = Loudness::of(&wav.pcm, wav.sample_rate).unwrap().lufs();
        assert!((loud - TARGET_LUFS).abs() < 1.0, "{loud}");
    }

    #[tokio::test]
    async fn a_computer_keeps_ready_phrases_in_both_kinds_of_sound() {
        let (url, heard) = voice_server(500.0, 22050, 0).await;
        let dir = tempfile::tempdir().unwrap();
        let speech = own_voice(config(&url, "wav"));
        speech.set_cache(Arc::new(PhraseCache::with(dir.path().to_path_buf(), &[Kept::Opus, Kept::Wav], 1 << 20)));
        let cancel = CancellationToken::new();
        speech.warm(&["Делаю.".to_string()], &cancel).await;
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        assert_eq!(rate_of(&speech.synthesize_wav("Делаю.", &cancel).await.unwrap()), 22050, "the server's own WAV");
        assert_eq!(heard.requests.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn asks_an_openai_compatible_server_and_gives_the_station_ogg_opus_yandex_markup_taken_out() {
        // 0.5 s at 22050 Hz, as Piper voices speak.
        let (url, heard) = voice_server(500.0, 22050, 0).await;
        let speech = own_voice(config(&url, "wav"));
        let synthesis =
            speech.synthesize("<speaker is_whisper=\"true\"> Привет.", &CancellationToken::new()).await.unwrap();
        assert_eq!(
            heard.requests.lock().unwrap().last().unwrap().0,
            serde_json::json!({"model": "silero", "voice": "xenia", "input": "Привет.", "response_format": "wav"})
        );
        assert_eq!(synthesis.format, "audio/opus");
        assert_eq!(packets(&synthesis.audio), 25);
    }

    fn loudness(wav: &[u8]) -> f64 {
        let wav = decode_wav(wav).unwrap();
        Loudness::of(&wav.pcm, wav.sample_rate).unwrap().lufs()
    }

    /// A person of 29.12.2026: «GigaEdge прямо очень тихий». Whichever voice is chosen and whoever asks for it — a
    /// speaker, a computer, an app, a ready phrase —, it is as loud as the others.
    #[tokio::test]
    async fn every_voice_comes_out_equally_loud_by_every_way() {
        let cancel = CancellationToken::new();
        for db in [-31.0, -24.0, -12.0] {
            let (url, heard) = wav_server(encode_wav(&resample(&voice(900.0, db), 16000, 24000), 24000), 0).await;
            let as_loud = |what: &str, wav: &[u8]| {
                assert!((loudness(wav) - TARGET_LUFS).abs() < 1.0, "{what} of {db} dBFS: {}", loudness(wav));
            };
            let speech = own_voice(config(&url, "wav"));
            as_loud("a computer", &speech.synthesize_wav("Привет.", &cancel).await.unwrap());
            as_loud("an app", &speech.synthesize_wav_as("silero", "xenia", "Привет.", &cancel).await.unwrap());
            let station = speech.synthesize("Привет.", &cancel).await.unwrap().audio;
            as_loud("a speaker", &opus_to_wav(&station, KEPT_WAV_RATE).unwrap());

            let dir = tempfile::tempdir().unwrap();
            speech.set_cache(Arc::new(PhraseCache::new(dir.path().to_path_buf())));
            speech.warm(&["Делаю.".to_string()], &cancel).await;
            let asked = heard.requests.lock().unwrap().len();
            as_loud("a ready phrase", &speech.synthesize_wav("Делаю.", &cancel).await.unwrap());
            as_loud("a ready phrase", &opus_to_wav(&speech.head("Делаю.").unwrap().0, KEPT_WAV_RATE).unwrap());
            assert_eq!(heard.requests.lock().unwrap().len(), asked, "kept as it is said");

            let cloned = SpeechRoute::limited(&url, 5_000, 1, None);
            speech.choose("omnivoice", "v-abc", Some(Arc::new(cloned)));
            as_loud("an own voice", &speech.synthesize_wav("Привет.", &cancel).await.unwrap());
        }
    }

    /// A helper's voice comes evened by the helper: a speaker's hub neither measures it nor encodes it again.
    #[tokio::test]
    async fn a_voice_that_comes_in_ogg_opus_goes_on_as_it_came() {
        let ogg = encode_ogg_opus(&voice(500.0, -40.0), EncodeRate::Speech).unwrap();
        let (url, _) = wav_server(ogg.clone(), 0).await;
        let speech = own_voice(config(&url, "opus"));
        assert_eq!(speech.synthesize("Привет.", &CancellationToken::new()).await.unwrap().audio, ogg);
    }

    #[tokio::test]
    async fn gives_a_computer_the_phrase_as_a_wav_at_the_servers_rate_and_decodes_a_server_that_answers_in_opus() {
        // 0.5 s at 22050 Hz, as Piper voices speak: the WAV keeps the rate, its header is written whole.
        let (url, heard) = voice_server(500.0, 22050, 0).await;
        let speech = own_voice(config(&url, "wav"));
        let wav = speech.synthesize_wav("<speaker voice=\"x\"> 5 минут", &CancellationToken::new()).await.unwrap();
        assert_eq!(heard.requests.lock().unwrap().last().unwrap().0["input"], "пять минут", "the same preparation");
        assert_eq!((&wav[0..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16, "16-bit");
        let decoded = decode_wav(&wav).unwrap();
        assert_eq!((decoded.sample_rate, decoded.pcm.len()), (22050, 11025));
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize, decoded.pcm.len() * 2);

        // A server in the opus format: decoded to PCM, which is 16 kHz.
        let opus = encode_ogg_opus(&resample(&voice(500.0, -20.0), 16000, 48000), EncodeRate::FullBand).unwrap();
        let (opus_url, _) = wav_server(opus, 0).await;
        let speech = own_voice(config(&opus_url, "opus"));
        let wav = speech.synthesize_wav("Привет.", &CancellationToken::new()).await.unwrap();
        let decoded = decode_wav(&wav).unwrap();
        assert_eq!(decoded.sample_rate, 16000);
        assert!((7000..=8200).contains(&decoded.pcm.len()), "about half a second: {}", decoded.pcm.len());

        // Nothing listens there: the error says the server did not answer at all.
        let gone = own_voice(config("http://127.0.0.1:9/v1", "wav"));
        let error = gone.synthesize_wav("Привет.", &CancellationToken::new()).await.unwrap_err();
        assert!(is_unreachable(&error), "{error:#}");
    }

    #[tokio::test]
    async fn sends_an_answers_phrases_one_at_a_time_each_timed_from_its_sending_in_wav_and_without_the_envs_key() {
        let (url, _) = voice_server(500.0, 22050, 0).await;
        // One phrase at a time takes 150 ms, as a cloned voice's model works through its lock.
        let (slow_url, slow) = voice_server(300.0, 24000, 150).await;
        let speech = own_voice(OwnSpeechConfig {
            api_key: Some("env-key".into()),
            model: "tts-1".into(),
            voice: "alloy".into(),
            ..config(&url, "opus")
        });
        // Three phrases of 150 ms each under a 250 ms timeout: queued, none of them times out.
        let route = Arc::new(SpeechRoute::limited(&format!("{slow_url}/"), 250, 1, None));
        speech.choose("omnivoice", "v-abc", Some(route));
        assert_eq!(speech.description(), format!("omnivoice/v-abc via {slow_url}/audio/speech"));
        let cancel = CancellationToken::new();
        let phrases =
            futures::future::join_all(["Раз.", "Два.", "Три."].map(|text| speech.synthesize(text, &cancel))).await;
        let formats: Vec<String> = phrases.into_iter().map(|phrase| phrase.unwrap().format).collect();
        assert_eq!(formats, ["audio/opus", "audio/opus", "audio/opus"]);
        assert_eq!(slow.most_at_once.load(Ordering::SeqCst), 1);
        let seen = slow.requests.lock().unwrap();
        let inputs: Vec<&str> = seen.iter().map(|(body, _)| body["input"].as_str().unwrap()).collect();
        assert_eq!(inputs, ["Раз.", "Два.", "Три."]);
        assert_eq!(
            seen[0],
            (
                serde_json::json!({"model": "omnivoice", "voice": "v-abc", "input": "Раз.", "response_format": "wav"}),
                None
            )
        );

        // Back to the env's voice: its server, its format and key again.
        speech.choose("silero", "xenia", None);
        assert_eq!(speech.base_url(), url);
    }

    /// A character of two languages (stage 1 of docs/plans/catalog-before-launch.md): an English phrase goes to its
    /// English voice as it is, a Russian one to its Russian voice with Latin in Russian letters.
    #[tokio::test]
    async fn a_phrase_is_said_by_the_voice_of_its_language() {
        let (url, _) = voice_server(500.0, 22050, 0).await;
        let (own_url, own) = voice_server(300.0, 24000, 0).await;
        let speech = own_voice(config(&url, "wav"));
        let route = SpeechRoute::limited(&own_url, 5_000, 1, None).with_voices(Box::new(|voice, letters| {
            (voice == "c-arthur").then(|| match letters {
                "en" => ("c-arthur-en".to_string(), "en".to_string()),
                _ => ("c-arthur".to_string(), "ru".to_string()),
            })
        }));
        let route = Arc::new(route);
        speech.choose("omnivoice", "c-arthur", Some(route.clone()));
        let cancel = CancellationToken::new();
        for phrase in ["Playing Daft Punk, 2 songs.", "Играет Daft Punk.", "12"] {
            speech.synthesize_wav(phrase, &cancel).await.unwrap();
        }
        assert_ne!(speech.voice_key("Hello."), speech.voice_key("Привет."), "ready phrases are kept apart");
        speech.choose("omnivoice", "v-mine", Some(route));
        speech.synthesize_wav("Hello.", &cancel).await.unwrap();
        let seen = own.requests.lock().unwrap();
        let asked: Vec<(&str, &str)> =
            seen.iter().map(|(body, _)| (body["voice"].as_str().unwrap(), body["input"].as_str().unwrap())).collect();
        assert_eq!(asked[0], ("c-arthur-en", "Playing Daft Punk, 2 songs."));
        assert_eq!(asked[1].0, "c-arthur");
        assert!(!asked[1].1.contains("Daft"), "{}", asked[1].1);
        assert_eq!(asked[2].0, "c-arthur", "no letters at all: the chosen voice");
        assert_eq!(asked[3].0, "v-mine", "the owner's own voice says everything");
        assert!(!asked[3].1.contains("Hello"), "and reads Latin in Russian letters, as before");
    }

    #[tokio::test]
    async fn lets_a_waiting_phrase_go_when_the_answer_is_cancelled_and_the_queue_moves_on() {
        let (url, _) = voice_server(500.0, 22050, 0).await;
        let (slow_url, _) = voice_server(300.0, 24000, 150).await;
        let route = Arc::new(SpeechRoute::limited(&slow_url, 5_000, 1, None));
        let speech = Arc::new(own_voice(OwnSpeechConfig { timeout_ms: 5_000, ..config(&url, "wav") }));
        speech.choose("omnivoice", "v-abc", Some(route.clone()));
        let first = tokio::spawn({
            let speech = speech.clone();
            async move { speech.synthesize("Первая.", &CancellationToken::new()).await }
        });
        while route.load().active == 0 {
            tokio::task::yield_now().await;
        }
        let cancel = CancellationToken::new();
        let second = tokio::spawn({
            let (speech, cancel) = (speech.clone(), cancel.clone());
            async move { speech.synthesize("Вторая.", &cancel).await }
        });
        while route.load().waiting == 0 {
            tokio::task::yield_now().await;
        }
        cancel.cancel();
        let error = second.await.unwrap().unwrap_err();
        assert_eq!(error.to_string(), "aborted while waiting for the voice");
        first.await.unwrap().unwrap();
        assert_eq!(route.load(), RouteLoad { active: 0, waiting: 0 });
    }

    #[tokio::test]
    async fn tells_the_route_when_nothing_answers_at_all_so_the_server_can_be_started_again() {
        let (url, _) = voice_server(500.0, 22050, 0).await;
        let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = gone.local_addr().unwrap().port();
        drop(gone);
        let told = Arc::new(AtomicUsize::new(0));
        let counter = told.clone();
        let speech = own_voice(OwnSpeechConfig { timeout_ms: 5_000, ..config(&url, "wav") });
        let route = SpeechRoute::limited(
            &format!("http://127.0.0.1:{port}/v1"),
            5_000,
            1,
            Some(Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            })),
        );
        speech.choose("omnivoice", "v-abc", Some(Arc::new(route)));
        assert!(speech.synthesize("Привет.", &CancellationToken::new()).await.is_err());
        assert_eq!(told.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn fails_the_phrase_not_the_gateway_when_the_servers_wav_names_a_bogus_rate() {
        let speech = |url: &str| own_voice(config(url, "wav"));
        // The header says 1 Hz: at 48 kHz these 20 samples would make 20 s, a phrase's worth of them gigabytes.
        let mut bogus = encode_wav(&[100; 20], 22050);
        bogus[24..28].copy_from_slice(&1u32.to_le_bytes());
        let (url, _) = wav_server(bogus, 0).await;
        let error = speech(&url).synthesize("Привет.", &CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.to_string(), "WAV with 1 channel(s) at 1 Hz");

        // A rate audio has, but six minutes of it: more than resampling makes for a phrase.
        let (url, _) = wav_server(encode_wav(&vec![0; 360_000], 1_000), 0).await;
        let error = speech(&url).synthesize("Привет.", &CancellationToken::new()).await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "resampling 360000 samples from 1000 Hz to 48000 Hz makes 17280000: more than 14400000"
        );
    }

    struct Simple {
        woken: AtomicUsize,
        here: bool,
    }

    impl StandIn for Simple {
        fn voice(&self, _text: &str) -> Option<(String, String)> {
            self.here.then(|| ("piper".to_string(), "ru_RU-irina-medium".to_string()))
        }

        fn wake(&self) {
            self.woken.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A cloned voice over a server that takes `slow_ms` for a phrase, a simple one beside it, and the server's
    /// restarts counted. Late after 300 ms, stuck after 900.
    async fn cloned(
        slow_ms: u64,
        here: bool,
    ) -> (Arc<OwnSpeech>, Arc<Heard>, Arc<Heard>, Arc<Simple>, Arc<AtomicUsize>, Arc<SpeechRoute>) {
        let (url, simple) = voice_server(500.0, 22050, 0).await;
        let (slow_url, slow) = voice_server(300.0, 24000, slow_ms).await;
        let restarts = Arc::new(AtomicUsize::new(0));
        let counter = restarts.clone();
        let route = SpeechRoute::limited(&slow_url, 600, 1, None).with_restart(Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        let route = Arc::new(route);
        let mut speech = own_voice(config(&url, "wav"));
        let ms = Duration::from_millis;
        speech.patience = Patience { wake: ms(100), late: ms(300), stuck: ms(900) };
        let stand_in = Arc::new(Simple { woken: AtomicUsize::new(0), here });
        speech.set_stand_in(stand_in.clone());
        speech.choose("voxtream3", "c-rick", Some(route.clone()));
        (Arc::new(speech), slow, simple, stand_in, restarts, route)
    }

    fn rate_of(wav: &[u8]) -> u32 {
        decode_wav(wav).unwrap().sample_rate
    }

    #[tokio::test]
    async fn a_phrase_the_cloned_voice_is_stuck_in_is_said_by_the_stand_in_and_the_server_is_started_again() {
        let (speech, slow, simple, stand_in, restarts, route) = cloned(5_000, true).await;
        let cancel = CancellationToken::new();
        let began = Instant::now();
        // The whole answer at once: nobody waits for the ones behind the stuck one either.
        let said = futures::future::join_all(["Раз.", "Два."].map(|text| speech.synthesize_wav(text, &cancel))).await;
        assert_eq!(said.iter().map(|wav| rate_of(wav.as_ref().unwrap())).collect::<Vec<_>>(), [22050, 22050]);
        assert!(said.iter().all(|wav| (loudness(wav.as_ref().unwrap()) - TARGET_LUFS).abs() < 0.5));
        assert!(began.elapsed() >= Duration::from_millis(300), "not before it is late");
        assert!(stand_in.woken.load(Ordering::SeqCst) >= 1);
        assert_eq!(simple.requests.lock().unwrap()[0].0["voice"], "ru_RU-irina-medium");
        assert_eq!(slow.requests.lock().unwrap().len(), 1, "the second never reached the stuck server");
        // The next answer does not wait again: the server is known to be stuck.
        let again = Instant::now();
        assert_eq!(rate_of(&speech.synthesize_wav("Три.", &cancel).await.unwrap()), 22050);
        assert!(again.elapsed() < Duration::from_millis(280), "{:?}", again.elapsed());
        assert_eq!(restarts.load(Ordering::SeqCst), 0, "not at once");
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
        assert_eq!(route.load(), RouteLoad { active: 0, waiting: 0 }, "the queue is free");
    }

    #[tokio::test]
    async fn a_silent_connection_that_breaks_before_the_minute_is_a_stuck_server_too() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    drop(socket);
                });
            }
        });
        let (speech, _, _, _, restarts, _) = cloned(0, true).await;
        let counter = restarts.clone();
        let silent =
            SpeechRoute::limited(&format!("http://{address}/v1"), 600, 1, None).with_restart(Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }));
        speech.choose("voxtream3", "c-rick", Some(Arc::new(silent)));
        let cancel = CancellationToken::new();
        assert_eq!(rate_of(&speech.synthesize_wav("Раз.", &cancel).await.unwrap()), 22050);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn phrases_behind_a_working_one_wait_for_their_own_voice() {
        // Four of 200 ms: the last is ready after 800 ms, past the 300 that make one late, and none is.
        let (speech, slow, simple, _, restarts, _) = cloned(200, true).await;
        let cancel = CancellationToken::new();
        let texts = ["Раз.", "Два.", "Три.", "Четыре."];
        let said = futures::future::join_all(texts.map(|text| speech.synthesize_wav(text, &cancel))).await;
        assert!(said.iter().all(|wav| rate_of(wav.as_ref().unwrap()) == 24000));
        assert!(said.iter().all(|wav| (loudness(wav.as_ref().unwrap()) - TARGET_LUFS).abs() < 0.5));
        assert_eq!((slow.requests.lock().unwrap().len(), simple.requests.lock().unwrap().len()), (4, 0));
        assert_eq!(restarts.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn with_nobody_to_stand_in_a_late_phrase_is_waited_for_as_before_and_then_fails() {
        let (speech, _, simple, stand_in, _, _) = cloned(450, false).await;
        let cancel = CancellationToken::new();
        assert_eq!(rate_of(&speech.synthesize_wav("Раз.", &cancel).await.unwrap()), 24000, "late, but its own");
        let (stuck, ..) = cloned(5_000, false).await;
        assert!(stuck.synthesize_wav("Раз.", &cancel).await.is_err());
        assert_eq!((simple.requests.lock().unwrap().len(), stand_in.woken.load(Ordering::SeqCst)), (0, 0));
    }

    #[tokio::test]
    async fn a_cloned_voice_that_is_not_up_is_stood_in_for_at_once_and_a_cancelled_phrase_is_not() {
        let (speech, _, simple, _, _, _) = cloned(0, true).await;
        speech.choose(
            "voxtream3",
            "c-rick",
            Some(Arc::new(SpeechRoute::limited("http://127.0.0.1:9/v1", 600, 1, None))),
        );
        let cancel = CancellationToken::new();
        assert_eq!(rate_of(&speech.synthesize_wav("Раз.", &cancel).await.unwrap()), 22050);

        let (stuck, _, other, _, _, route) = cloned(5_000, true).await;
        let hung_up = tokio::time::timeout(Duration::from_millis(150), stuck.synthesize_wav("Раз.", &cancel)).await;
        assert!(hung_up.is_err());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(route.load(), RouteLoad::default(), "nobody waits for it: its work is dropped");
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert!(stuck.synthesize_wav("Два.", &cancelled).await.is_err());
        assert_eq!(simple.requests.lock().unwrap().len(), 1);
        assert!(other.requests.lock().unwrap().is_empty());
        // Ready phrases are kept in the chosen voice only: the stand-in never says one ahead.
        assert!(stuck.ask("Три.", &cancel).await.is_err());
        assert!(other.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn takes_the_markup_out() {
        assert_eq!(without_markup("<speaker voice=\"x\">Раз sil<[300]> два <[a b]>  три"), "Раз два три");
    }

    // ───── A voice by a plan, its calls counted ─────

    /// Marks every call and answers of each as it is told to.
    struct Counts(fn() -> Option<Refusal>);

    impl Counter for Counts {
        fn mark(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
            request.bearer_auth("the plan's mark")
        }

        fn answered(&self, _status: u16, _headers: &HeaderMap) -> Option<Refusal> {
            (self.0)()
        }
    }

    #[tokio::test]
    async fn a_counted_voice_marks_its_calls_names_the_language_and_gives_a_hold_on_as_it_is() {
        let (url, heard) = voice_server(300.0, 22050, 0).await;
        let refused: Arc<Mutex<Vec<String>>> = Arc::default();
        let speech = |answers: fn() -> Option<Refusal>| {
            let refused = refused.clone();
            let told = Box::new(move |voice: &str| refused.lock().unwrap().push(voice.to_string()));
            // The pretend server is on this computer: taken for a cloud here, which gets a text as it is written.
            let program = Program { at_home: Arc::new(|_| false), ..crate::test_program() };
            OwnSpeech::counted(config(&url, "wav"), program, Arc::new(Counts(answers)), 6, told)
        };
        let cancel = CancellationToken::new();

        speech(|| None).synthesize_wav("Hello.", &cancel).await.unwrap();
        let (asked, mark) = heard.requests.lock().unwrap()[0].clone();
        assert_eq!((asked["language"].as_str(), mark.as_deref()), (Some("en"), Some("Bearer the plan's mark")));

        // A voice the plan does not hold: whoever picks the voice is told of it.
        let _ = speech(|| Some(Refusal::Voice)).synthesize_wav("Hello.", &cancel).await;
        assert_eq!(*refused.lock().unwrap(), ["xenia"]);

        let held = speech(|| Some(Refusal::Held(anyhow!("the budget is spent"))));
        assert_eq!(held.synthesize_wav("Hello.", &cancel).await.unwrap_err().to_string(), "the budget is spent");
    }

    #[test]
    fn duowaves_voice_is_told_the_language_of_the_text_and_no_other_server_is() {
        let config = config("https://api.duowave.dev/v1", "opus");
        let told = phrase_body(&config.model, &config.voice, "Привет.", "opus", Some("ru".into()));
        assert_eq!(told["language"], "ru");
        let plain = phrase_body(&config.model, &config.voice, "Привет.", "opus", None);
        assert_eq!(
            plain,
            serde_json::json!({"model": "silero", "voice": "xenia", "input": "Привет.", "response_format": "opus"})
        );
    }
}
