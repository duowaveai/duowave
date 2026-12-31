//! The panel's model shop: an orchestrator over the catalog (CatalogDb: what is offered), the files on disk
//! (ModelFiles: what is installed) and the Python servers (ModelServers: what is loaded). Choices refer to catalog
//! rows by id and go to the voice (whose voice answers: src/speech's VoiceService) and the settings — the config is
//! never written. A voice switches with no restart anywhere; a new voice file reaches the voice server by a rescan,
//! a recognition model by a load over HTTP, and an older server asks for its restart (a Mac's only). As in Handy: a
//! card, a size, one button.
//!
//! src/voice-lab is the Node gateway's, removed from the tree: git tag `node-gateway-last`.

use std::any::Any;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use chrono::Datelike;
use futures::future::{BoxFuture, FutureExt, Shared};
use futures::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::catalog_db::{AsrModelRecord, CatalogDb, VoiceEntry, VoiceModelRecord};
use super::choices;
use super::model_files::{safe_name, ModelFiles, Progress, Removed};
use super::model_servers::{ModelServers, ModelServersOptions, ServerName, TtsLoaded, TtsStatus, HEALTH};
use crate::config::{Config, TtsProvider, UniproxyMode};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::platform::http::ApiError;
use crate::settings::definitions::{
    Dictation, DictationHearing, MemoryTight, PanelMode, PendingWait, VoicePending, VoiceRecipe, ASR_MODEL,
    COMPUTER_SPEECH, DICTATION, LANGUAGE, MODE, VOICE_CHOICE, VOICE_INPUT, VOICE_PENDING, VOICE_PROVIDER,
};
use crate::settings::SettingsService;
use crate::speech::asr::local::catalog as local_catalog;
use crate::speech::asr::local::supervisor::{LocalAsr, LocalStatus};
use crate::speech::cloud_speech::{ComputerSpeech, Sex, Side};
use crate::speech::tts::managed::{Kit, ManagedTts, TtsPhase, TtsStatus as ManagedTtsStatus, RUNTIME_ID};
use crate::storage::Db;
use crate::utils::time::now_iso;
use crate::voice_lab::clone_engines::{spec, EngineId, ENGINE_IDS};

const SILERO: &str = "silero";
const PIPER: &str = "piper";
const POKKA: &str = "pokka";
const GIGAEDGE: &str = "gigaedge";
const SUPERTONIC: &str = "supertonic";

/// An own voice's card id: `own:<voice id>`.
pub const OWN_PREFIX: &str = "own:";

/// Why a voice file is not downloaded from here (Silero's are given out by hand).
fn by_hand() -> String {
    crate::tr!(services::this_voice_cannot)
}

/// The five voices a Silero model keeps inside: the name its server knows, the name for people, and whose it sounds
/// like. A Piper model is one voice.
const SILERO_VOICES: &[(&str, &str, Sex)] = &[
    ("aidar", "Айдар", Sex::Male),
    ("baya", "Бая", Sex::Female),
    ("kseniya", "Ксения 2", Sex::Female),
    ("xenia", "Ксения", Sex::Female),
    ("eugene", "Евгений", Sex::Male),
];

/// How long a new home waits for its person to settle its language; the system's stands after that.
const GUESS_STANDS: Duration = Duration::from_secs(10 * 60);
/// The registry is re-read in the background at most this often; the database serves it in between.
const REGISTRY_REFRESH: Duration = Duration::from_secs(6 * 3600);
const REGISTRY_PAGE_TIMEOUT: Duration = Duration::from_secs(20);
const REGISTRY_PAGES: usize = 20;

/// The showcase (showcase.json): what seeds the catalog on every start, upserted by id.
const SHOWCASE_JSON: &str = include_str!("showcase.json");

#[derive(Debug, Clone, Deserialize)]
struct Showcase {
    asr: Vec<ShowcaseAsr>,
    tts: Vec<ShowcaseTts>,
}

#[derive(Debug, Clone, Deserialize)]
struct ShowcaseAsr {
    id: String,
    model: String,
    title: String,
    description: String,
    badge: Option<String>,
    license: Option<String>,
    source: Option<String>,
    /// Shown in «Советуем»: the models we advise (GigaAM v4, and v3 where v4 does not run yet); the rest behind «ещё».
    #[serde(default)]
    recommended: bool,
    /// The model that takes this one's place in «Советуем» wherever it runs: on a recognition server at once, on this
    /// computer once it has a GGUF (GigaAM v3 → v4).
    successor: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ShowcaseTts {
    id: String,
    /// yandex, silero or piper.
    engine: String,
    title: String,
    description: String,
    badge: Option<String>,
    license: Option<String>,
    locale: Option<String>,
    quality: Option<String>,
    size: Option<String>,
    url: Option<String>,
    file: Option<String>,
    voice: Option<String>,
    /// Whose voice it sounds like, of a model that is one voice.
    sex: Option<Sex>,
    /// The voices a model of several keeps inside (Pokka, GigaEdge, Supertonic), with their names for people.
    #[serde(default)]
    voices: Vec<ShowcaseVoice>,
    /// The files the model needs beside its own, by the folder they come from.
    #[serde(default)]
    beside: Vec<Beside>,
    /// The model that takes this one's place in the list: this one is shown only where it is installed.
    successor: Option<String>,
}

/// A voice inside a model: its row of the catalog, and what the catalog's tables do not keep of it.
#[derive(Debug, Clone, Deserialize)]
struct ShowcaseVoice {
    #[serde(flatten)]
    entry: VoiceEntry,
    sex: Option<Sex>,
    /// Its own language, where the model speaks several.
    language: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Beside {
    base: String,
    paths: Vec<String>,
}

/// A recognition model's name for people, by what the engine calls it: «GigaAM v4 RNNT». Without the words some have
/// after it («Parakeet TDT v3 — 25 языков»): a helper's contract says it, in no language.
pub fn asr_title(model: &str) -> Option<&'static str> {
    let entry = SHOWCASE.asr.iter().find(|entry| entry.model == model)?;
    entry.title.split(" — ").next()
}

/// Whose voice it sounds like and its own language, where the showcase says so. An open voice says neither: its card has
/// the language it was recorded in.
fn voice_told(record: &VoiceModelRecord, voice: &str) -> (Option<Sex>, Option<String>) {
    if record.engine == SILERO {
        return (SILERO_VOICES.iter().find(|(name, ..)| *name == voice).map(|(.., sex)| *sex), None);
    }
    let Some(card) = SHOWCASE.tts.iter().find(|card| card.id == record.id) else { return (None, None) };
    match card.voices.iter().find(|one| one.entry.name == voice) {
        Some(one) => (one.sex, one.language.clone()),
        None => (card.sex, None),
    }
}

/// The files a showcase model needs beside its own: `(path in its folder, URL)`.
fn beside_of(id: &str) -> Vec<(String, String)> {
    let entry = SHOWCASE.tts.iter().find(|entry| entry.id == id);
    entry
        .into_iter()
        .flat_map(|entry| &entry.beside)
        .flat_map(|from| from.paths.iter().map(|path| (path.clone(), format!("{}{path}", from.base))))
        .collect()
}

static SHOWCASE: LazyLock<Showcase> =
    LazyLock::new(|| serde_json::from_str(SHOWCASE_JSON).expect("the built-in showcase parses"));

// What the shop asks of the modules it drives (src/speech, src/voice-lab): the gateway implements these traits over
// them (src/links); without them (a test) the shop works and says so where they are needed.

/// Whose voice the panel shows: Alice's, or ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Whose {
    Yandex,
    Own,
}

/// A voice as our engine is asked for it: the model (silero, piper, an own voice's engine) and the voice in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicePair {
    pub model: String,
    pub voice: String,
}

/// A choice by catalog ids, as voice.changed and the settings carry it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceIds {
    pub model_id: String,
    pub voice_id: String,
}

/// The way to an own voice's own server (speech's SpeechRoute: its address and its one-phrase-at-a-time queue).
/// The voice lab makes it and the voice takes it; the shop only carries it from one to the other (src/links puts it
/// in and takes it out).
pub type OwnRoute = Arc<dyn Any + Send + Sync>;

/// The voice that answers (src/speech: VoiceService) — whose voice speaks, and which of ours. The env gives the
/// start; the shop's choice overrides it at runtime.
pub trait Voice: Send + Sync {
    /// Our engine is configured (TTS_OWN_URL): only then can a voice of ours be chosen.
    fn has_own_speech(&self) -> bool;
    /// The provider as chosen: the env's, or the panel's.
    fn chosen_provider(&self) -> TtsProvider;
    /// Whose voice the panel shows, with Yandex allowed or not («Свой» forbids it).
    fn whose(&self, yandex_allowed: bool) -> Whose;
    /// The pair our engine is asked for now.
    fn own_choice(&self) -> Option<VoicePair>;
    /// Alice's voice from the next answer on (voice.changed).
    fn use_yandex(&self);
    /// Our voice from the next answer on; an own voice brings the route to its server (voice.changed).
    fn use_own(&self, own: VoicePair, ids: VoiceIds, route: Option<OwnRoute>) -> Result<(), ApiError>;
    /// At start: what the settings say, without an event (nothing changed).
    fn restore(&self, provider: Option<TtsProvider>, own: Option<VoicePair>, route: Option<OwnRoute>);
    /// The cloud speaks for this computer now: its person chose it for the voice, and it is set up.
    fn cloud_speaks(&self) -> bool {
        false
    }
}

/// The voice a computer speaks with in its household's language until its person picks one
/// (docs/plans/onboarding-computer.md, part E, owner decision 11; docs/plans/simpler-hub.md, 6c): Piper, for its light
/// kit — a medium voice of the language and its country (60–100 MB, on the processor), the same on every computer.
/// Russian and English speak with Pokka Mini's female voices by the owner's word (25.12), and where Pokka has no build
/// with Ирина and Alba ([`default_voice_where`]); Ukrainian Тетяна in high quality (109 MB). A language with no Piper
/// voice speaks with Alba ([`FALLBACK_VOICE`]; today Filipino). The registry's ids
/// (`piper-<locale>-<name>-<quality>`, rhasspy/piper-voices voices.json); Pokka is the showcase's card. The owner
/// listens to the others before the release: this is where they change. A home that has its voice keeps it
/// (`default_voice`): the table is read only when a computer has none yet.
pub const DEFAULT_VOICES: &[(&str, &str, &str)] = &[
    ("ru", "pokka-mini", "ru-f"),
    ("en", "pokka-mini", "en-us-f"),
    ("uk", "piper-uk_UA-tetiana-high", "uk_UA-tetiana-high"),
    ("de", "piper-de_DE-thorsten-medium", "de_DE-thorsten-medium"),
    ("es", "piper-es_ES-davefx-medium", "es_ES-davefx-medium"),
    ("fr", "piper-fr_FR-siwis-medium", "fr_FR-siwis-medium"),
    ("pt", "piper-pt_BR-faber-medium", "pt_BR-faber-medium"),
    ("bn", "piper-bn_BD-google-medium", "bn_BD-google-medium"),
    ("hi", "piper-hi_IN-priyamvada-medium", "hi_IN-priyamvada-medium"),
    ("id", "piper-id_ID-news_tts-medium", "id_ID-news_tts-medium"),
    ("tl", FALLBACK_VOICE.0, FALLBACK_VOICE.1),
    ("tr", "piper-tr_TR-dfki-medium", "tr_TR-dfki-medium"),
    ("ur", "piper-ur_PK-aegis_female-medium", "ur_PK-aegis_female-medium"),
    ("vi", "piper-vi_VN-vais1000-medium", "vi_VN-vais1000-medium"),
];

/// The voice of a language that has no Piper voice of its own, and English where Pokka has no build: Alba (en_GB).
pub const FALLBACK_VOICE: (&str, &str) = ("piper-en_GB-alba-medium", "en_GB-alba-medium");

/// The Russian voice where Pokka has no build (a Mac on Intel, Windows on ARM): Irina.
pub const RUSSIAN_ELSEWHERE: (&str, &str) = ("piper-irina", "ru_RU-irina-medium");

/// A household language's default voice (model id, voice): its own from [`DEFAULT_VOICES`], else Alba.
pub fn default_voice_for(language: &str) -> (&'static str, &'static str) {
    default_voice_where(language, Kit::Pokka.runs_here())
}

pub(crate) fn default_voice_where(language: &str, pokka: bool) -> (&'static str, &'static str) {
    match (language, pokka) {
        ("ru", false) => return RUSSIAN_ELSEWHERE,
        ("en", false) => return FALLBACK_VOICE,
        _ => {}
    }
    DEFAULT_VOICES
        .iter()
        .find(|(code, ..)| *code == language)
        .map_or(FALLBACK_VOICE, |(_, model_id, voice)| (*model_id, *voice))
}

/// A default voice as a card's id. Pokka speaks several languages, so its voice is named too: the card alone is its first
/// voice, a Russian one.
fn default_voice_card((card, voice): (&str, &str)) -> String {
    if card.starts_with(POKKA) {
        format!("{card}/{voice}")
    } else {
        card.to_string()
    }
}

/// One of the owner's own voices as its card needs it (the voice lab's voicesForCards).
#[derive(Debug, Clone, PartialEq)]
pub struct OwnVoiceCard {
    pub id: String,
    pub name: String,
    /// The engine it speaks with (omnivoice, cosyvoice3), its title and licence.
    pub engine: String,
    pub engine_title: String,
    pub engine_license: String,
    pub created_at: String,
    pub ref_seconds: Option<f64>,
    pub samples: usize,
    /// Its engine is installed: the card can be chosen.
    pub ready: bool,
    /// Its engine's server answers.
    pub serving: bool,
    /// It keeps what a reimprint under another engine needs: its reference and words, or its takes.
    pub reimprint: bool,
    /// `package`: a character's voice its package brought.
    pub origin: Option<String>,
}

/// An engine of the own voices as it stands here: what choosing a voice of it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineState {
    pub id: String,
    pub title: String,
    /// ready, installing, missing, unsupported.
    pub status: String,
    /// Why it does not run here.
    pub reason: Option<String>,
    /// The install's download and its room on disk, MB.
    pub download_mb: u64,
    pub disk_mb: u64,
}

/// «Отменить» waits for the stopped job this long: the job's grace (TERM, then KILL) and a little more.
const CANCEL_WAIT: Duration = Duration::from_secs(8);

/// The voice lab's job, running or the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabJob {
    /// install, imprint.
    pub kind: String,
    pub engine: String,
    pub running: bool,
    pub percent: u32,
    /// What it does now, in words: «Скачиваю веса модели · 603 из ~2 300 МБ · 1,2 МБ/с» (п. 66).
    pub label: String,
    /// Its log's last line (a program's own, e.g. huggingface's «Fetching 13 files: 92%…»): details under the words.
    pub last_line: Option<String>,
    /// Why it failed or was stopped.
    pub failed: Option<String>,
}

/// An own voice made ready to speak: its engine's server answering, and the route to it.
pub struct PreparedVoice {
    pub engine: String,
    pub route: OwnRoute,
    pub name: String,
}

/// An own voice at start: the route at once, its server coming up in the background.
pub struct RestoredVoice {
    pub engine: String,
    pub route: OwnRoute,
}

/// The owner's own voices (src/voice-lab): their cards, and a chosen one's server and route.
pub trait OwnVoices: Send + Sync {
    fn voices_for_cards(&self) -> BoxFuture<'_, Vec<OwnVoiceCard>>;
    /// Its engine's server answering (tight on memory only with `anyway`: 428 otherwise), other engines' stopped.
    fn prepare(&self, id: String, anyway: bool) -> BoxFuture<'_, Result<PreparedVoice, ApiError>>;
    /// None: the voice is gone.
    fn restore(&self, id: &str) -> Option<RestoredVoice>;
    /// No own voice speaks any more: their servers give their memory back (in the background).
    fn release(&self);
    /// The engines and how they stand here.
    fn engines(&self) -> BoxFuture<'_, Vec<EngineState>>;
    /// An engine's install started (the voice lab's job).
    fn install_engine(&self, engine: String, actor: Option<Actor>) -> BoxFuture<'_, Result<(), ApiError>>;
    /// A voice imprinted from a reference with known words (a character's): the voice lab's job.
    fn imprint(&self, recipe: VoiceRecipe, anyway: bool, actor: Option<Actor>) -> BoxFuture<'_, Result<(), ApiError>>;
    /// The voice lab's job running, else its last one.
    fn job(&self) -> Option<LabJob>;
    /// Stops the lab's running job when it is this one (`kind`: install, imprint; `engine` empty — any): its program
    /// taken down, TERM then KILL (п. 68: «Отменить» forgot the choice, and the hung download lived on). false — none such.
    fn stop_job(&self, kind: &str, engine: &str) -> bool;
    /// An own voice's engine; None: no such voice.
    fn voice_engine(&self, id: &str) -> Option<String>;
    /// An own voice's name; None: no such voice.
    fn voice_name(&self, id: &str) -> Option<String>;
}

/// The modules the shop drives besides its own parts; None in a test that gives none.
#[derive(Clone, Default)]
pub struct ModelsLinks {
    pub voice: Option<Arc<dyn Voice>>,
    pub own_voices: Option<Arc<dyn OwnVoices>>,
    /// Recognition on this computer itself (ASR_PROVIDER=local): the model choice goes to it, not to a server.
    pub local_asr: Option<Arc<LocalAsr>>,
    /// The own voice's server the app sets up and keeps (src/speech/tts/managed.rs): its environment is a voice's
    /// need like a voice lab engine, and it runs while a Silero or Piper voice is chosen.
    pub managed_tts: Option<Arc<ManagedTts>>,
}

/// The shop's own parts: tests give their own folder and servers.
pub struct ModelsParts {
    pub files: ModelFiles,
    pub servers: ModelServers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPhase {
    Downloading,
    Done,
    Error,
    Canceled,
}

/// What a download looks like to the panel. A finished one leaves the list: the card's `installed` says the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DownloadState {
    pub id: String,
    pub state: DownloadPhase,
    pub bytes: u64,
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CardVoice {
    pub id: String,
    pub name: String,
    /// Whose voice it sounds like, where the model says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    /// Its own language, where the model speaks several.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// An own voice's details: its id in the voice lab, when it was taken, its reference and samples.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnDetails {
    pub id: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ref_seconds: Option<f64>,
    pub samples: usize,
    pub engine_title: String,
    /// Its model in a few words, and whether it is the one advised or the closest to the voice: the same words as where
    /// a model is chosen.
    pub about: String,
    pub recommended: bool,
    pub best_quality: bool,
    pub serving: bool,
    /// Other models of own voices installed here it can be imprinted for from its own recordings, in about a
    /// minute and without a new recording — offered always, not only when its own model is gone (test 19.11,
    /// remark 11). A model it already has a twin for (a voice of the same name made with it) is not offered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub retake: Vec<Retake>,
    /// Another model is here, but its recordings did not keep what a new imprint needs: say so, record anew.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retake_none: Option<String>,
}

/// A model an own voice can be imprinted for from its recordings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Retake {
    pub engine: String,
    pub title: String,
}

/// What an own voice can be re-taken for here (`OwnDetails::retake`): the ready models of own voices other than its
/// own and those its twins of the same name already use; or, when it keeps nothing to imprint from, why not.
fn retakes(voice: &OwnVoiceCard, voices: &[OwnVoiceCard], engines: &[EngineState]) -> (Vec<Retake>, Option<String>) {
    if voice.origin.as_deref() == Some("package") {
        return (Vec::new(), None);
    }
    let twins: Vec<&str> =
        voices.iter().filter(|other| other.name == voice.name).map(|other| other.engine.as_str()).collect();
    let others: Vec<Retake> = engines
        .iter()
        .filter(|engine| engine.status == "ready" && !twins.contains(&engine.id.as_str()))
        .map(|engine| Retake { engine: engine.id.clone(), title: engine.title.clone() })
        .collect();
    if others.is_empty() || voice.reimprint {
        return (if voice.reimprint { others } else { Vec::new() }, None);
    }
    let names: Vec<&str> = others.iter().map(|other| other.title.as_str()).collect();
    (Vec::new(), Some(crate::tr!(services::this_voice_cannot_be, models = names.join(", "))))
}

/// A voice card as the panel sees it: the catalog row with the world laid over it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsCard {
    pub id: String,
    /// yandex, silero, piper, or an own voice's engine.
    pub engine: String,
    /// own: one of the owner's own voices (an imprint, src/voice-lab), shown after the recommended cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// builtin: a recommended card of the showcase; registry: the open Piper voices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnDetails>,
    pub title: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The short word of the first voice — for search and lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// The voices inside the model (Silero keeps five, Piper one): what a synthesis request asks for.
    pub voices: Vec<CardVoice>,
    /// The files are on disk, all of them (a Piper voice needs its .onnx.json too).
    pub installed: bool,
    /// The file is on disk and the voice server has it loaded: only such a voice can really speak.
    pub loaded: bool,
    pub active: bool,
    /// Can be downloaded from here (Silero's files are given out by hand).
    pub downloadable: bool,
    /// Advised for the household's language: the panel's windows show these before the rest of the catalog.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
    /// ready, needs (its model or file is not here), installing (it is coming: `progress`), unsupported (`reason`).
    pub state: CardState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What choosing it needs first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<VoiceNeeds>,
}

/// Whether a voice can speak here now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardState {
    Ready,
    Needs,
    Installing,
    Unsupported,
}

/// Another way to a voice whose engine is not here: an own voice imprinted anew under an engine that is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Alternative {
    pub kind: &'static str,
    pub engine: String,
}

/// What a voice needs before it speaks (docs/plans/characters.md, section 5): an engine of the own voices, or a voice
/// file (Piper, Silero). The packages' catalog speaks the same language in its `needs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceNeeds {
    /// engine, file.
    pub kind: &'static str,
    pub id: String,
    pub title: String,
    pub download_mb: Option<u64>,
    pub disk_mb: Option<u64>,
    /// About how long, for the panel's «~2 минуты».
    pub minutes: Option<u64>,
    pub alternatives: Vec<Alternative>,
}

/// About how many minutes a download takes: measured, OmniVoice's 4 GB came down in 1 min 46 s.
fn minutes_for(download_mb: u64) -> u64 {
    download_mb.div_ceil(2_400).max(1)
}

/// An engine's needs as a voice's.
pub fn engine_needs(engine: &EngineState, alternatives: Vec<Alternative>) -> VoiceNeeds {
    VoiceNeeds {
        kind: "engine",
        id: engine.id.clone(),
        title: engine.title.clone(),
        download_mb: Some(engine.download_mb),
        disk_mb: Some(engine.disk_mb),
        minutes: Some(minutes_for(engine.download_mb)),
        alternatives,
    }
}

/// A voice file's needs: its size as the catalog writes it («60 МБ»).
fn file_needs(record: &VoiceModelRecord) -> VoiceNeeds {
    let megabytes = record
        .size
        .as_deref()
        .and_then(|size| size.split_whitespace().next())
        .and_then(|number| number.replace(',', ".").parse::<f64>().ok())
        .map(|number| number.round() as u64);
    VoiceNeeds {
        kind: "file",
        id: record.id.clone(),
        title: shown(&record.title),
        download_mb: megabytes,
        disk_mb: megabytes,
        minutes: Some(1),
        alternatives: Vec::new(),
    }
}

/// A pending voice as the panel shows it (`ttsPending`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingView {
    pub model_id: String,
    pub voice_id: Option<String>,
    pub wait_for: PendingWait,
    /// waiting, tight (memory: it waits for the owner's «всё равно?»), failed.
    pub state: String,
    pub progress: Option<u32>,
    /// What the install does now, in words — the download's megabytes and speed, «скачивание стояло — повторяю» (п. 66).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Why; tight memory — written from `memory` in the reader's language.
    pub reason: Option<String>,
    /// Tight memory as numbers (MB): the panel may write it its own way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryTight>,
    pub since: String,
}

/// A choice of a voice: by catalog ids (or the older pair), with the owner's answers — download what it needs and
/// switch it on then (`install`), start it on tight memory (`anyway`). `recipe`: a character's voice its package
/// gives no snapshot for, imprinted from its reference first — never from the panel's body.
#[derive(Debug, Clone, Default)]
pub struct VoiceRequest {
    pub body: Value,
    pub install: bool,
    pub anyway: bool,
    pub recipe: Option<VoiceRecipe>,
}

impl VoiceRequest {
    /// A card by its id, or one voice of a card with several: `pokka-mini/ru`.
    pub fn card(model_id: &str) -> VoiceRequest {
        VoiceRequest { body: json!({ "modelId": model_id }), ..VoiceRequest::default() }
    }

    /// The panel's body: `{modelId, voiceId?, install?, anyway?}`.
    pub fn of(body: &Value) -> VoiceRequest {
        VoiceRequest {
            body: body.clone(),
            install: body.get("install") == Some(&Value::Bool(true)),
            anyway: body.get("anyway") == Some(&Value::Bool(true)),
            recipe: None,
        }
    }
}

/// What a choice came to: the voice speaks from the next answer, or it is pending until what it needs is there. An
/// answer of one choice, never kept: its size (the pending voice's tight memory as numbers) does not matter.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Chosen {
    Active(Activated),
    Pending(PendingView),
}

/// A recognition card: `model` is what the recognition server loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsrCard {
    #[serde(flatten)]
    pub record: AsrModelRecord,
    /// One of the models we advise: the panel shows them in «Советуем».
    pub recommended: bool,
    pub active: bool,
    /// Chosen in the panel but not serving yet: the recognition server needs its restart.
    pub pending: bool,
    /// With recognition on this computer: whether the model runs here, its file's size and whether it is here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local: Option<LocalCard>,
}

/// Whether we advise a recognition model («Советуем»): the showcase's advice, unless its successor runs where the
/// recognition runs. A recognition server runs every model; this computer (`on_computer`) only the ones with a GGUF,
/// and with a language wanted only those that know it, the language's own model among them.
fn advised(card: &AsrModelRecord, on_computer: bool, language: Option<&str>) -> bool {
    let runs = |model: &str| !on_computer || local_catalog::find(model).is_some();
    let showcase = SHOWCASE
        .asr
        .iter()
        .find(|entry| entry.id == card.id)
        .is_some_and(|entry| entry.recommended && !entry.successor.as_deref().is_some_and(runs));
    if !on_computer {
        return showcase;
    }
    let Some(gguf) = local_catalog::find(&card.model) else { return false };
    let Some(language) = language else { return showcase };
    gguf.knows(language)
        && (showcase || local_catalog::default_for(language).is_some_and(|own| own.model == gguf.model))
}

/// A recognition model as this computer's own engine sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCard {
    /// It has a GGUF for transcribe.cpp; false: only an external recognition server runs it.
    pub runs_here: bool,
    /// Its file, bytes (0 when it does not run here).
    pub size: u64,
    pub installed: bool,
    /// The languages it knows. Empty: any (Whisper), or it does not run here.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub languages: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsView {
    pub asr: Vec<AsrCard>,
    pub tts: Vec<TtsCard>,
    /// What speaks now, by catalog ids: `yandex` — Alice's own voice.
    pub tts_active: VoiceIds,
    /// Whose voice is chosen: Yandex's or ours (what «Свой» warns about).
    pub voice: Whose,
    /// Whose voice speaks after the mode: in «Свой» Alice's gives way to ours.
    pub speaking: Whose,
    /// The station's mode: in relay Yandex answers and hears everything itself.
    pub mode: PanelMode,
    /// The recognition server's reality: which model it loaded; null when it is down.
    pub asr_loaded: Option<String>,
    /// Recognition on this computer itself: its download, load, device and failure. None: a server recognises.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_asr: Option<LocalStatus>,
    /// The own voice's server the app keeps: its install, start and failure. None: a server of one's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tts_managed: Option<ManagedTtsStatus>,
    /// The voice server answers its /health.
    pub tts_up: bool,
    pub downloads: Vec<DownloadState>,
    /// Whether a new model or voice can be put to work from here: a server that takes it over HTTP, or the Mac's
    /// restart.
    pub can_restart: bool,
    /// Whether our voice server is configured at all (TTS_OWN_URL).
    pub own_voice_server: bool,
    /// A restart that is running now: its server's name.
    pub restarting: Option<ServerName>,
    /// A voice chosen before its model or file was here: switched on when they are.
    pub tts_pending: Option<PendingView>,
}

/// What a choice answers: whether the server has yet to take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activated {
    pub needs_restart: bool,
}

/// The voice of ours chosen in the panel, by catalog ids and as the voice server names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChosenVoice {
    pub model_id: String,
    pub voice_id: String,
    /// silero, piper, or an own voice's engine.
    pub engine: String,
    pub voice: String,
}

/// The choice in force, by catalog ids and as the voice server names it; an own voice brings its server's route.
#[derive(Clone)]
struct Choice {
    model_id: String,
    voice_id: String,
    engine: String,
    voice: String,
    route: Option<OwnRoute>,
}

impl Choice {
    fn ids(&self) -> VoiceIds {
        VoiceIds { model_id: self.model_id.clone(), voice_id: self.voice_id.clone() }
    }
}

/// A choice as the settings keep it: `{modelId, voiceId}`.
fn stored_ids(ids: &VoiceIds) -> Map<String, Value> {
    let mut stored = Map::new();
    stored.insert("modelId".into(), Value::String(ids.model_id.clone()));
    stored.insert("voiceId".into(), Value::String(ids.voice_id.clone()));
    stored
}

/// The voice id of an own voice's card id (`own:<id>`).
fn own_id(model_id: Option<&Value>) -> Option<String> {
    model_id
        .and_then(Value::as_str)
        .and_then(|id| id.strip_prefix(OWN_PREFIX))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

struct Download {
    id: String,
    progress: Progress,
    cancel: CancellationToken,
    phase: Mutex<(DownloadPhase, Option<String>)>,
}

impl Download {
    fn new(id: &str) -> Download {
        Download {
            id: id.to_string(),
            progress: Progress::default(),
            cancel: CancellationToken::new(),
            phase: Mutex::new((DownloadPhase::Downloading, None)),
        }
    }

    fn phase(&self) -> DownloadPhase {
        lock(&self.phase).0
    }

    fn set(&self, phase: DownloadPhase, error: Option<String>) {
        *lock(&self.phase) = (phase, error);
    }

    fn state(&self) -> DownloadState {
        let (state, error) = lock(&self.phase).clone();
        DownloadState { id: self.id.clone(), state, bytes: self.progress.bytes(), total: self.progress.total(), error }
    }
}

struct Restarting {
    which: ServerName,
    done: Shared<BoxFuture<'static, Result<(), String>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Clears the one Silero install at a time however the install ends.
struct SileroSlot<'a>(&'a Mutex<Option<String>>);

impl Drop for SileroSlot<'_> {
    fn drop(&mut self) {
        *lock(self.0) = None;
    }
}

pub struct ModelsService {
    catalog: CatalogDb,
    settings: Arc<SettingsService>,
    events: EventBus,
    files: ModelFiles,
    servers: Arc<ModelServers>,
    links: ModelsLinks,
    /// The env's voice before any panel choice (TTS_PROVIDER, TTS_OWN_MODEL/VOICE) and the station's mode before any
    /// panel switch (UNIPROXY_MODE).
    env_provider: TtsProvider,
    env_own: Option<VoicePair>,
    env_mode: PanelMode,
    registry_url: String,
    /// Where the registry's next pages may be: its own host.
    registry_origin: String,
    downloads: Mutex<Vec<Arc<Download>>>,
    /// The catalog as one list, re-read from the database after a registry refresh lands.
    models: Mutex<Option<Arc<Vec<VoiceModelRecord>>>>,
    registry_at: Mutex<Option<Instant>>,
    /// One registry refresh at a time.
    refreshing: Mutex<Option<Shared<BoxFuture<'static, ()>>>>,
    /// The first fetch of a catalog without the registry: everyone waits for it.
    first_refresh: Mutex<Option<Shared<BoxFuture<'static, ()>>>>,
    /// One Silero install at a time: two generations on disk would race for the server's first .pt.
    silero_install: Mutex<Option<String>>,
    /// One server restart at a time: a second click joins the first.
    restarting: Mutex<Option<Restarting>>,
    /// Our voice by catalog ids, when it is one of the catalog's (the env's pair may be none of them).
    choice: Mutex<Option<Choice>>,
    asr_chosen: Mutex<Option<AsrModelRecord>>,
    /// One look at the pending voice at a time.
    pending_turn: tokio::sync::Mutex<()>,
    /// One who names a voice for this computer from its hub at a time: the home's character, or a person's choice
    /// (home_server/computer.rs). Both come at once when this computer is on the line again.
    pub voice_turn: tokio::sync::Mutex<()>,
    /// The gateway stops.
    stop: CancellationToken,
    /// DuoWave's hearing, chosen for the cloud, does not serve now (`cloud_moved`): this computer's model stays in.
    cloud_hearing_closed: AtomicBool,
}

impl ModelsService {
    /// The shop over the configured folder and servers: TTS_MODELS_DIR, ASR_BASE_URL, TTS_OWN_URL.
    pub fn new(
        config: &Config,
        db: Arc<Db>,
        events: EventBus,
        settings: Arc<SettingsService>,
        links: ModelsLinks,
    ) -> ModelsService {
        let asr = &config.speech.asr;
        let own = config.gateway.tts.own.as_ref();
        let servers = ModelServers::new(
            // Recognition on this computer has no server to ask or restart.
            (asr.enabled && asr.local.is_none()).then_some(asr.base_url.as_str()),
            own.map(|own| own.base_url.as_str()),
            None,
            ModelServersOptions {
                asr_api_key: asr.api_key.clone(),
                tts_api_key: own.and_then(|own| own.api_key.clone()),
                mac_deploy: config.models.mac_deploy_dir.clone(),
                ..Default::default()
            },
        );
        let parts = ModelsParts { files: ModelFiles::new(&config.models.tts_dir), servers };
        ModelsService::with_parts(config, db, events, settings, links, parts)
    }

    pub fn with_parts(
        config: &Config,
        db: Arc<Db>,
        events: EventBus,
        settings: Arc<SettingsService>,
        links: ModelsLinks,
        parts: ModelsParts,
    ) -> ModelsService {
        let registry_url = config.models.piper_registry.clone();
        let registry_origin = url::Url::parse(&registry_url)
            .map(|url| format!("{}/", url.origin().ascii_serialization()))
            .unwrap_or_else(|_| "https://huggingface.co/".into());
        ModelsService {
            catalog: CatalogDb::new(db),
            settings,
            events,
            files: parts.files,
            servers: Arc::new(parts.servers),
            links,
            env_provider: config.gateway.tts.provider,
            env_own: config
                .gateway
                .tts
                .own
                .as_ref()
                .map(|own| VoicePair { model: own.model.clone(), voice: own.voice.clone() }),
            env_mode: match config.gateway.mode {
                UniproxyMode::Gateway => PanelMode::Gateway,
                UniproxyMode::Relay => PanelMode::Relay,
            },
            registry_url,
            registry_origin,
            downloads: Mutex::new(Vec::new()),
            models: Mutex::new(None),
            registry_at: Mutex::new(None),
            refreshing: Mutex::new(None),
            first_refresh: Mutex::new(None),
            silero_install: Mutex::new(None),
            restarting: Mutex::new(None),
            choice: Mutex::new(None),
            asr_chosen: Mutex::new(None),
            pending_turn: tokio::sync::Mutex::new(()),
            voice_turn: tokio::sync::Mutex::new(()),
            stop: CancellationToken::new(),
            cloud_hearing_closed: AtomicBool::new(false),
        }
    }

    /// The catalog's repository.
    pub fn catalog(&self) -> &CatalogDb {
        &self.catalog
    }

    /// The local recognition and voice servers: their addresses and what they loaded.
    pub fn servers(&self) -> &ModelServers {
        &self.servers
    }

    /// Our voice as chosen in the panel (or the env's pair, when it is one of the catalog's).
    pub fn chosen_voice(&self) -> Option<ChosenVoice> {
        lock(&self.choice).as_ref().map(|choice| ChosenVoice {
            model_id: choice.model_id.clone(),
            voice_id: choice.voice_id.clone(),
            engine: choice.engine.clone(),
            voice: choice.voice.clone(),
        })
    }

    /// The voice of ours the home speaks with now: the chosen one, unless Alice speaks or nobody does.
    pub fn speaking_voice(&self) -> Option<ChosenVoice> {
        let ours = matches!(self.chosen_provider(), TtsProvider::Own | TtsProvider::Mixed);
        self.chosen_voice().filter(|_| ours)
    }

    /// The chosen voice as people name it. None: nothing is chosen, or it is no voice of the catalog or the lab.
    pub fn voice_called(&self) -> Option<VoiceCalled> {
        let choice = self.chosen_voice()?;
        if let Some(id) = choice.model_id.strip_prefix(OWN_PREFIX) {
            let title = self.links.own_voices.as_ref()?.voice_name(id)?;
            return Some(VoiceCalled { title, name: None });
        }
        let record = self.card_record(&choice.model_id)?;
        let title = title_alone(&shown(&record.title)).to_string();
        let several = record.voices.len() > 1;
        let voice = record.voices.iter().find(|voice| several && voice.name == choice.voice);
        let name = voice.map(|voice| voice.short.as_deref().map(shown).unwrap_or_else(|| voice.name.clone()));
        Some(VoiceCalled { title, name })
    }

    /// The recognition card chosen in the panel; its `model` is what the recognition server loads.
    pub fn chosen_asr(&self) -> Option<AsrModelRecord> {
        lock(&self.asr_chosen).clone()
    }

    /// At start: what a crash left mid-download goes, the showcase seeds the catalog, the stored choices come back.
    pub async fn start(self: &Arc<Self>) -> Result<(), ApiError> {
        let removed = self.files.cleanup();
        if !removed.is_empty() {
            tracing::info!("models: half-downloaded files removed: {}", removed.join(", "));
        }
        // The showcase seeds the catalog: re-seeding upserts by id, so nothing ever duplicates.
        let voices: Vec<VoiceModelRecord> =
            SHOWCASE.tts.iter().filter(|entry| entry.engine != "yandex").map(showcase_voice_model).collect();
        self.catalog.save_voice_models(&voices)?;
        let asr: Vec<AsrModelRecord> = SHOWCASE
            .asr
            .iter()
            .filter(|entry| entry.model != "yandex")
            .map(|entry| AsrModelRecord {
                id: entry.id.clone(),
                model: entry.model.clone(),
                title: entry.title.clone(),
                description: entry.description.clone(),
                badge: entry.badge.clone(),
                license: entry.license.clone(),
                source: entry.source.clone(),
            })
            .collect();
        self.catalog.save_asr(&asr)?;
        self.restore().await?;
        // A pending voice is looked at again whenever an install, a download or an imprint ends.
        let me = Arc::downgrade(self);
        self.events.on("voice-pending", move |event| {
            let ended = matches!(
                &*event,
                GatewayEvent::VoiceEngineInstalled { .. }
                    | GatewayEvent::ModelInstalled { .. }
                    | GatewayEvent::VoiceJobFinished { .. }
                    | GatewayEvent::VoiceOwnCreated { .. }
            );
            if let (true, Some(shop)) = (ended, me.upgrade()) {
                shop.look_at_pending();
            }
        });
        // One from before a restart: what it waited for ended with the gateway, and goes on now.
        let shop = self.clone();
        tokio::spawn(async move { shop.look(true).await });
        // Recognition here follows the household's language: a new one is served at once.
        if self.links.local_asr.is_some() {
            let me = Arc::downgrade(self);
            self.events.on("asr-language", move |event| {
                if let GatewayEvent::SettingsChanged { key, user_id: None, .. } = &*event {
                    if let (true, Some(shop)) = (key == LANGUAGE.key, me.upgrade()) {
                        shop.serve_hearing();
                    }
                }
            });
        }
        // A new home's language is the system's guess until the first steps settle it. Nobody walked them: it is kept
        // after a while, or the home would never hear.
        if crate::locale::guessed(&self.settings) {
            let settings = self.settings.clone();
            let stop = self.stop.clone();
            tokio::spawn(async move {
                tokio::select! {
                    _ = tokio::time::sleep(GUESS_STANDS) => crate::locale::settle(&settings),
                    _ = stop.cancelled() => {}
                }
            });
        }
        // Where this computer hears and speaks (`computer_speech`), and its default voice once its language and its
        // own microphone are known (docs/plans/onboarding-computer.md, parts D and E).
        let me = Arc::downgrade(self);
        self.events.on("computer-speech", move |event| {
            let GatewayEvent::SettingsChanged { key, user_id: None, .. } = &*event else { return };
            let Some(shop) = me.upgrade() else { return };
            // The provider too: the voice given to Alice or taken back from her in «Голос» (helpers/charge.rs).
            if key == COMPUTER_SPEECH.key || key == DICTATION.key || key == VOICE_PROVIDER.key {
                shop.apply_sides();
            } else if key == LANGUAGE.key || key == VOICE_INPUT.key {
                // This computer's own microphone is chosen: whoever did so is past the language.
                if key == VOICE_INPUT.key {
                    crate::locale::settle(&shop.settings);
                }
                tokio::spawn(async move { shop.default_voice().await });
            }
        });
        // The default voice comes with the first steps (the language and «Начать» are set then), never by itself at
        // a start: an install that answers in text keeps doing so after an update.
        self.apply_sides();
        Ok(())
    }

    /// Where this computer hears and speaks (`computer_speech`): hearing through the internet rests the computer's
    /// model out of memory, a voice through the internet gives the own voice's server its memory back. Dictation that
    /// hears on this computer keeps the model in (the owner's dictation, 19.12: talk in the cloud put it to rest and
    /// dictation said «not ready»). So does DuoWave's hearing while its budget or its plan closes it: the model here
    /// hears until the cloud serves again. At the start, on every change of either setting and when DuoWave's parts
    /// open or close.
    fn apply_sides(&self) {
        let sides = ComputerSpeech::read(&self.settings);
        if let Some(local) = &self.links.local_asr {
            let dictation: Dictation = self.settings.get(&DICTATION, None).unwrap_or_default();
            let cloud_closed = self.cloud_hearing_closed.load(Ordering::Relaxed);
            local.rest(rests(sides.hearing, &dictation, cloud_closed));
        }
        if let Some(tts) = &self.links.managed_tts {
            let cloud = self.links.voice.as_ref().is_some_and(|voice| voice.cloud_speaks());
            tts.want(!cloud && self.own_voice_speaks());
        }
    }

    /// DuoWave's hearing or voice opened or closed (docs/plans/cloud-subscription.md, stage 2): a refusal by budget or
    /// by plan moves on to what this computer has of its own. `hearing_closed`: DuoWave's hearing is the cloud's part
    /// and does not serve now, so the model here is kept in though the cloud is chosen. The own voice's server follows
    /// by itself: the cloud's voice does not count as speaking while it is closed.
    pub fn cloud_moved(&self, hearing_closed: bool) {
        self.cloud_hearing_closed.store(hearing_closed, Ordering::Relaxed);
        self.apply_sides();
    }

    /// Recognition on this computer serves the person's choice. Nobody chose: a model that is here from before stays;
    /// one the gateway fetches by itself is the household language's own, and a new language brings its own, as the
    /// default voice does.
    fn serve_hearing(&self) {
        let Some(local) = &self.links.local_asr else { return };
        let chosen = self.chosen_asr().map(|chosen| chosen.model);
        let mut sides = ComputerSpeech::read(&self.settings);
        let ours = chosen.is_none() && (sides.default_hearing.is_some() || local.status().installed.is_empty());
        let fresh = local.language().filter(|_| ours).and_then(|code| Some((local.fresh_model(&code)?, code)));
        let Some((model, language)) = fresh else { return local.serve(chosen.as_deref()) };
        if sides.default_hearing.as_deref() != Some(language.as_str()) {
            sides.default_hearing = Some(language);
            if let Err(error) = sides.write(&self.settings, None) {
                tracing::warn!("asr: the default hearing is not remembered: {}", error.message);
            }
        }
        local.serve(Some(model));
    }

    /// The gateway stops: its downloads end here and nothing is switched on any more. The desktop app restarts the
    /// gateway in its own process (a password set in the first steps does), and an old one that went on downloading
    /// switched the voice on for itself and forgot it was awaited: the new one never spoke (28.12).
    pub async fn shutdown(&self) {
        self.stop.cancel();
        let running = || {
            let downloads = lock(&self.downloads);
            let running = downloads.iter().filter(|download| download.phase() == DownloadPhase::Downloading);
            running.map(|download| download.cancel.cancel()).count()
        };
        let ended = async {
            while running() > 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let _turn = self.pending_turn.lock().await;
        };
        let _ = tokio::time::timeout(Duration::from_secs(3), ended).await;
    }

    /// A Silero or Piper voice of the catalog is chosen and ours speaks: the app's voice server is wanted.
    fn own_voice_speaks(&self) -> bool {
        let catalog_voice = lock(&self.choice).as_ref().is_some_and(|choice| !choice.model_id.starts_with(OWN_PREFIX));
        let speaks = self
            .links
            .voice
            .as_ref()
            .is_some_and(|voice| matches!(voice.chosen_provider(), TtsProvider::Own | TtsProvider::Mixed));
        catalog_voice && speaks
    }

    /// A computer that talks through its own microphone, its household's language known and no voice chosen by a
    /// person: the language's default voice (`DEFAULT_VOICES`) is installed and switched on by itself, so the first
    /// answer is heard, not only read. A voice a person chose is never replaced; one the gateway installed by itself
    /// follows a new language. Only the desktop app sets up its own voice; the speaker's path is left as it is.
    pub async fn default_voice(self: &Arc<Self>) {
        if self.links.managed_tts.is_none() || !crate::ear::input::on_computer(&self.settings) {
            return;
        }
        let Some(language) = crate::locale::household(&self.settings) else { return };
        let mut sides = ComputerSpeech::read(&self.settings);
        let by_default = sides.default_voice.is_some();
        let chosen = self.settings.get(&VOICE_PROVIDER, None).is_some()
            || self.settings.get(&VOICE_CHOICE, None).is_some()
            || self.settings.get(&VOICE_PENDING, None).is_some();
        if (chosen && !by_default)
            || sides.default_voice.as_deref() == Some(language.as_str())
            || sides.voice == Side::Cloud
        {
            return;
        }
        let (model_id, voice) = default_voice_for(&language);
        // A voice of another language than Russian is the open registry's: read once, from where its file comes too.
        if let Err(error) = self.voice_models().await {
            tracing::warn!("tts: the voice catalog is not read: {}", error.message);
        }
        let request = VoiceRequest {
            body: json!({ "modelId": model_id, "voiceId": format!("{model_id}/{voice}"), "install": true }),
            install: true,
            anyway: false,
            recipe: None,
        };
        match self.choose(request, None).await {
            Ok(_) => {
                tracing::info!("tts: the default voice for {language} ({model_id}) is set up by itself");
                sides.default_voice = Some(language);
                if let Err(error) = sides.write(&self.settings, None) {
                    tracing::warn!("tts: the default voice is not remembered: {}", error.message);
                }
            }
            Err(error) => tracing::warn!("tts: the default voice for {language} did not start: {}", error.message),
        }
    }

    /// A voice of this computer speaks from now on. Chosen by a person it is theirs: no default follows the language, and
    /// the cloud gives way to it. One the cloud spoke for till now takes the work by itself.
    fn voice_chosen_by(&self, actor: &Option<Actor>) {
        self.change_sides(actor, |sides| {
            let awaited = std::mem::take(&mut sides.voice_comes);
            if actor.is_some() {
                sides.default_voice = None;
            }
            if sides.voice == Side::Cloud && (awaited || actor.is_some()) {
                (sides.voice, sides.variant) = (Side::Here, None);
            }
        });
    }

    /// The same for a voice that is not here yet: the cloud speaks till it comes, if it does now. A home with no other
    /// voice was mute until the download ended, and for good when it failed (30.12).
    fn voice_awaited_by(&self, actor: &Option<Actor>) {
        if actor.is_some() {
            self.change_sides(actor, |sides| {
                (sides.default_voice, sides.voice_comes) = (None, sides.voice == Side::Cloud);
            });
        }
    }

    fn change_sides(&self, actor: &Option<Actor>, change: impl FnOnce(&mut ComputerSpeech)) {
        let before = ComputerSpeech::read(&self.settings);
        let mut sides = before.clone();
        change(&mut sides);
        if sides == before {
            return;
        }
        if let Err(error) = sides.write(&self.settings, actor.clone()) {
            tracing::warn!("tts: where the voice speaks is not remembered: {}", error.message);
        }
    }

    async fn restore(self: &Arc<Self>) -> Result<(), ApiError> {
        let stored_value = self.settings.get(&VOICE_CHOICE, None).map(Value::Object);
        let stored = match &stored_value {
            Some(value) => self.resolve_choice(value, true).await?,
            None => None,
        };
        let lost_own = stored_value.as_ref().and_then(|value| own_id(value.get("modelId")));
        if let (Some(lost), None) = (&lost_own, &stored) {
            tracing::error!(
                "own voice {lost} is chosen but gone from the voice lab: the env's voice speaks until another is chosen"
            );
        }
        let provider = self.settings.get(&VOICE_PROVIDER, None).and_then(|provider| TtsProvider::parse(&provider));
        // A stored «ours» without a voice server of ours cannot speak: the env's provider stays.
        let usable = provider
            .filter(|provider| matches!(provider, TtsProvider::Yandex | TtsProvider::None) || self.has_own_speech());
        if let (Some(provider), None) = (provider, usable) {
            tracing::warn!(
                "stored tts provider {} needs TTS_OWN_URL; the env's {} stays",
                provider.as_str(),
                self.chosen_provider().as_str()
            );
        }
        if let Some(voice) = &self.links.voice {
            voice.restore(
                usable,
                stored.as_ref().map(|stored| VoicePair { model: stored.engine.clone(), voice: stored.voice.clone() }),
                stored.as_ref().and_then(|stored| stored.route.clone()),
            );
        }
        let choice = match stored {
            Some(stored) => {
                tracing::info!("tts: {}/{} speaks (from the settings)", stored.model_id, stored.voice_id);
                Some(stored)
            }
            None => match &self.env_own {
                Some(pair) => self.resolve_choice(&json!({"model": pair.model, "voice": pair.voice}), false).await?,
                None => None,
            },
        };
        *lock(&self.choice) = choice;
        // The app's own voice server runs while a Silero or Piper voice speaks (an own voice of the voice lab has a
        // server of its own): started with the gateway, so the voice is there after a restart of the computer.
        if let Some(tts) = &self.links.managed_tts {
            let catalog_voice =
                lock(&self.choice).as_ref().is_some_and(|choice| !choice.model_id.starts_with(OWN_PREFIX));
            let speaks = self
                .links
                .voice
                .as_ref()
                .is_some_and(|voice| matches!(voice.chosen_provider(), TtsProvider::Own | TtsProvider::Mixed));
            // The cloud chosen for this computer's voice speaks instead: the server stays off (`apply_sides`).
            let cloud = self.links.voice.as_ref().is_some_and(|voice| voice.cloud_speaks());
            tts.want(catalog_voice && speaks && !cloud);
            // A Silero or Piper voice chosen before this app set up its server (a server of one's own then, or an
            // update with other pins): its environment is installed now, and the voice speaks once it is.
            let kit = lock(&self.choice).as_ref().map_or(Kit::Full, |choice| Kit::for_engine(&choice.engine));
            if catalog_voice && speaks && !cloud && !tts.installed_for(kit) && !tts.installing() {
                tracing::info!("tts: the chosen voice needs the own voice server's environment: installing it");
                tts.install_kit(kit);
            }
        }

        if let Some(asr) = self.settings.get(&ASR_MODEL, None) {
            let chosen = self.catalog.list_asr()?.into_iter().find(|entry| entry.id == asr || entry.model == asr);
            *lock(&self.asr_chosen) = chosen;
        }
        // Recognition on this computer serves the chosen model, or GigaAM v3 on a new computer — as the household's
        // language allows (a model here that knows it, when the choice does not). A choice it cannot run (an
        // external server's model) leaves the default serving here.
        self.serve_hearing();
        // The choice lives in the settings, the Mac's run script reads a file: for a server that takes a new model
        // only with its restart, the file follows the choice, or a restart by launchd brings the default model back.
        if let Some(chosen) = self.chosen_asr() {
            if self.servers.mac_restart() {
                let servers = self.servers.clone();
                tokio::spawn(async move { sync_asr_file(&servers, &chosen.model).await });
            }
        }
        Ok(())
    }

    /// The voice catalog: the showcase rows plus the open registry, from the database. The first run has no
    /// registry rows and fetches HuggingFace once (the panel's first open waits it out); later the database serves
    /// the list at once, and the registry is re-read in the background every few hours.
    pub async fn voice_models(self: &Arc<Self>) -> Result<Arc<Vec<VoiceModelRecord>>, ApiError> {
        let first = {
            let mut models = lock(&self.models);
            if models.is_none() {
                let listed = self.catalog.list_voice_models()?;
                let without_registry = !listed.iter().any(|model| model.source == "registry");
                *models = Some(Arc::new(listed));
                if without_registry {
                    *lock(&self.first_refresh) = Some(self.refresh_registry());
                }
            }
            lock(&self.first_refresh).clone()
        };
        // Whoever asks while the first fetch runs waits for it; once it is over this is at once.
        if let Some(first) = first {
            first.await;
        }
        let stale = lock(&self.registry_at).is_none_or(|at| at.elapsed() > REGISTRY_REFRESH);
        if stale {
            // In the background: the database serves meanwhile.
            drop(self.refresh_registry());
        }
        Ok(lock(&self.models).clone().unwrap_or_default())
    }

    /// The catalog with reality laid over it: what the servers loaded, what is installed, what downloads.
    pub async fn view(self: &Arc<Self>) -> Result<ModelsView, ApiError> {
        let own_voices = async {
            match &self.links.own_voices {
                Some(lab) => (lab.voices_for_cards().await, lab.engines().await),
                None => (Vec::new(), Vec::new()),
            }
        };
        let (asr_status, tts_status, models, own_voices) = tokio::join!(
            self.servers.asr_status(HEALTH),
            self.servers.tts_status(HEALTH),
            self.voice_models(),
            own_voices
        );
        let models = models?;
        let (own_voices, engines) = own_voices;
        let job = self.links.own_voices.as_ref().and_then(|lab| lab.job());
        let downloads: Vec<DownloadState> = lock(&self.downloads).iter().map(|download| download.state()).collect();
        let asr_cards = self.catalog.list_asr()?;
        let local_asr = self.links.local_asr.as_ref().map(|local| local.status());
        let asr_loaded = match &local_asr {
            Some(local) => local.serving.clone(),
            None => asr_status.as_ref().and_then(|status| status.model.clone()),
        };
        let tts_loaded = tts_status.as_ref().map(|status| status.loaded.clone());
        let yandex_allowed = self.yandex_allowed();
        let yandex_voice = self.whose(true) == Whose::Yandex;
        let choice = lock(&self.choice).clone();
        let own = if self.whose(yandex_allowed) == Whose::Own { choice.clone() } else { None };
        let advised_ids = match crate::locale::household(&self.settings) {
            Some(language) => {
                let here = |record: &VoiceModelRecord| self.files.installed(&record.id, record.file.as_deref());
                advised_voices(&language, &models, here)
            }
            None => Vec::new(),
        };
        let card = |record: &VoiceModelRecord| {
            let installed = self.files.installed(&record.id, record.file.as_deref());
            let downloadable = self.files.allows(record.url.as_deref());
            let (state, progress, reason, needs) = file_state(record, installed, downloadable, &downloads);
            TtsCard {
                id: record.id.clone(),
                engine: record.engine.clone(),
                group: None,
                source: Some(record.source.clone()),
                own: None,
                title: shown(&record.title),
                description: shown(&record.description),
                badge: record.badge.as_deref().map(shown),
                license: record.license.as_deref().map(shown),
                locale: record.locale.clone(),
                quality: record.quality.clone(),
                size: record.size.as_deref().map(shown),
                url: record.url.clone(),
                file: record.file.clone(),
                voice: record
                    .voices
                    .first()
                    .map(|voice| voice.short.as_deref().map(shown).unwrap_or_else(|| voice.name.clone())),
                voices: record
                    .voices
                    .iter()
                    .map(|voice| {
                        let (sex, language) = voice_told(record, &voice.name);
                        let name = voice.short.as_deref().map(shown).unwrap_or_else(|| voice.name.clone());
                        CardVoice { id: format!("{}/{}", record.id, voice.name), name, sex, language }
                    })
                    .collect(),
                installed,
                loaded: installed && is_loaded(record, tts_loaded.as_ref()),
                active: own.as_ref().is_some_and(|own| own.model_id == record.id),
                downloadable,
                recommended: advised_ids.contains(&record.id),
                state,
                progress,
                reason,
                needs,
            }
        };
        // The owner's own voices right after the recommended ones: a chosen one starts its server, so «loaded» is
        // «its engine is installed» — the card can always be chosen.
        let own_cards: Vec<TtsCard> = advised_first(&own_voices)
            .into_iter()
            .map(|voice| {
                let model = EngineId::parse(&voice.engine).map(spec);
                let id = format!("{OWN_PREFIX}{}", voice.id);
                let (state, progress, reason, needs) = engine_state(voice, &engines, job.as_ref());
                let character = voice.origin.as_deref() == Some("package");
                let (retake, retake_none) = retakes(voice, &own_voices, &engines);
                TtsCard {
                    id: id.clone(),
                    engine: voice.engine.clone(),
                    group: Some(if character { "character" } else { "own" }.into()),
                    source: None,
                    own: Some(OwnDetails {
                        id: voice.id.clone(),
                        created_at: voice.created_at.clone(),
                        ref_seconds: voice.ref_seconds,
                        samples: voice.samples,
                        engine_title: voice.engine_title.clone(),
                        about: model.map(|model| crate::locale::text::translate(model.about, &[])).unwrap_or_default(),
                        recommended: model.is_some_and(|model| model.recommended),
                        best_quality: model.is_some_and(|model| model.best_quality),
                        serving: voice.serving,
                        retake,
                        retake_none,
                    }),
                    title: voice.name.clone(),
                    description: if character {
                        crate::tr!(services::character_voice_engine, engine = voice.engine_title)
                    } else {
                        crate::tr!(
                            services::your_voice_engine,
                            engine = voice.engine_title,
                            date = day_and_month(&voice.created_at)
                        )
                    },
                    badge: Some(if character { crate::tr!(services::character) } else { crate::tr!(plugins::own) }),
                    license: Some(voice.engine_license.clone()),
                    locale: None,
                    quality: None,
                    size: None,
                    url: None,
                    file: None,
                    voice: Some(voice.name.clone()),
                    voices: vec![CardVoice { id: id.clone(), name: voice.name.clone(), ..CardVoice::default() }],
                    installed: voice.ready,
                    loaded: voice.ready,
                    active: own.as_ref().is_some_and(|own| own.model_id == id),
                    downloadable: false,
                    recommended: false,
                    state,
                    progress,
                    reason,
                    needs,
                }
            })
            .collect();
        let own_chosen =
            choice.as_ref().and_then(|choice| choice.model_id.strip_prefix(OWN_PREFIX)).filter(|id| !id.is_empty());
        let mut registry: Vec<&VoiceModelRecord> = models.iter().filter(|model| model.source == "registry").collect();
        registry.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| locale_compare(&a.title, &b.title)));
        // Alice's voice comes through a station: while the household talks by the computer's microphone (src/talk) its
        // card is not sent.
        let mut tts = Vec::new();
        if !crate::ear::input::on_computer(&self.settings) {
            tts.push(yandex_card(yandex_voice));
        }
        let builtin = models.iter().filter(|model| model.source == "builtin");
        tts.extend(builtin.filter(|model| self.offered(model, tts_status.as_ref())).map(&card));
        tts.extend(own_cards);
        tts.extend(registry.into_iter().map(&card));
        // What waits to serve: on this computer the model it was told to serve (the household's language may have
        // put another in place of the choice); with a server, the choice.
        let asr_chosen = match &local_asr {
            Some(local) => local.model.clone(),
            None => self.chosen_asr().map(|chosen| chosen.model),
        };
        let language = local_asr.as_ref().and_then(|local| local.language.clone());
        Ok(ModelsView {
            asr: asr_cards
                .into_iter()
                .map(|entry| AsrCard {
                    recommended: advised(&entry, local_asr.is_some(), language.as_deref()),
                    active: asr_loaded.as_deref() == Some(entry.model.as_str()),
                    pending: asr_chosen.as_deref() == Some(entry.model.as_str())
                        && asr_loaded.as_deref() != Some(entry.model.as_str()),
                    local: local_asr.as_ref().map(|local| {
                        let gguf = local_catalog::find(&entry.model);
                        LocalCard {
                            runs_here: gguf.is_some(),
                            size: gguf.map_or(0, |gguf| gguf.size),
                            installed: local.installed.contains(&entry.model),
                            languages: gguf
                                .filter(|gguf| !gguf.writes_told_language)
                                .map(|gguf| gguf.languages)
                                .unwrap_or_default(),
                        }
                    }),
                    record: AsrModelRecord {
                        title: shown(&entry.title),
                        description: shown(&entry.description),
                        badge: entry.badge.as_deref().map(shown),
                        license: entry.license.as_deref().map(shown),
                        ..entry
                    },
                })
                .collect(),
            tts,
            tts_active: if yandex_voice && yandex_allowed {
                VoiceIds { model_id: "yandex".into(), voice_id: String::new() }
            } else {
                match &own {
                    Some(own) => own.ids(),
                    None => VoiceIds { model_id: String::new(), voice_id: String::new() },
                }
            },
            voice: self.whose(true),
            speaking: self.whose(yandex_allowed),
            mode: self.mode(),
            asr_loaded,
            // Recognition on this computer and the app's own voice server restart from here everywhere.
            can_restart: local_asr.is_some()
                || self.links.managed_tts.is_some()
                || self.servers.can_restart(asr_status.as_ref(), tts_status.as_ref()),
            local_asr,
            tts_managed: self.links.managed_tts.as_ref().map(|tts| tts.status()),
            // An own voice speaks through its own server: that is the one that must answer.
            tts_up: match own_chosen {
                Some(own_chosen) => {
                    own_voices.iter().find(|voice| voice.id == own_chosen).is_some_and(|voice| voice.serving)
                }
                None => tts_status.is_some(),
            },
            tts_pending: self.pending_view(job.as_ref(), &downloads),
            downloads,
            own_voice_server: self.has_own_speech(),
            restarting: lock(&self.restarting).as_ref().map(|restarting| restarting.which),
        })
    }

    /// Downloads a voice — showcase or registry — into tts-server/models/<id>/. A second click joins the first.
    pub async fn install_tts(self: &Arc<Self>, id: &str, actor: Option<Actor>) -> Result<DownloadState, ApiError> {
        let record = self.voice_model(id).await?;
        let Some((record, file)) = record.and_then(|record| {
            let file = record.file.clone().filter(|file| safe_name(file) && safe_name(&record.id))?;
            Some((record, file))
        }) else {
            return Err(ApiError::not_found(crate::tr!(services::there_is_no_downloadable, id = id)));
        };
        if !self.files.allows(record.url.as_deref()) {
            return Err(ApiError::bad_request(by_hand()));
        }
        let url = record.url.clone().unwrap_or_default();
        let download = {
            let mut downloads = lock(&self.downloads);
            if let Some(running) =
                downloads.iter().find(|download| download.id == id && download.phase() == DownloadPhase::Downloading)
            {
                return Ok(running.state());
            }
            if record.engine == SILERO {
                let mut silero = lock(&self.silero_install);
                if silero.as_deref().is_some_and(|other| other != id) {
                    return Err(ApiError::conflict(crate::tr!(services::another_silero_model)));
                }
                *silero = Some(id.to_string());
            }
            let download = Arc::new(Download::new(id));
            // A new download of the same voice takes its place in the list, as a Map's set did.
            match downloads.iter_mut().find(|entry| entry.id == id) {
                Some(entry) => *entry = download.clone(),
                None => downloads.push(download.clone()),
            }
            download
        };
        let this = self.clone();
        let running = download.clone();
        tokio::spawn(async move {
            let files = async {
                let beside = beside_of(&record.id);
                // Several files: the bar goes over all of them, by the size on the card.
                if let (false, Some(mb)) = (beside.is_empty(), file_needs(&record).download_mb) {
                    running.progress.expect(mb * 1_000_000);
                }
                this.files.download_beside(&record.id, &beside, &running.progress, &running.cancel).await?;
                this.files.download(&record.id, &file, &url, &running.progress, &running.cancel).await
            };
            let outcome = match files.await {
                Ok(()) => {
                    running.set(DownloadPhase::Done, None);
                    match this.after_install(&record).await {
                        Ok(()) => {
                            let heard = is_loaded(&record, this.reread_voices().await.as_ref());
                            // Done: the card's `installed` says it now; a 'done' kept here would outlive a later delete.
                            this.forget_download(&running);
                            this.events.emit(GatewayEvent::ModelInstalled {
                                kind: "tts".into(),
                                id: record.id.clone(),
                                actor,
                            });
                            tracing::info!(
                                "voice {} downloaded ({} МБ) — {}",
                                record.id,
                                (running.progress.total() as f64 / 1_048_576.0).round(),
                                if heard { "the voice server has it" } else { "restart the voice server to hear it" }
                            );
                            Ok(())
                        }
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            };
            if let Err(error) = outcome {
                if running.cancel.is_cancelled() {
                    running.set(DownloadPhase::Canceled, None);
                    tracing::info!("voice {}: download canceled", record.id);
                } else {
                    tracing::warn!("voice {}: {error}", record.id);
                    running.set(DownloadPhase::Error, Some(error));
                }
                // A voice waiting for this file is told it will not come.
                this.look_at_pending();
            }
            let mut silero = lock(&this.silero_install);
            if silero.as_deref() == Some(running.id.as_str()) {
                *silero = None;
            }
        });
        Ok(download.state())
    }

    /// Stops a running download; its half file leaves with it.
    pub fn cancel_tts(&self, id: &str) {
        let downloads = lock(&self.downloads);
        for download in downloads.iter().filter(|download| download.id == id) {
            download.cancel.cancel();
        }
    }

    /// Deletes a downloaded voice — not the one speaking, not one downloading. The voice server forgets it at once
    /// when it can read its folder again (an older one, after its restart).
    pub async fn uninstall_tts(self: &Arc<Self>, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        let record = self.voice_model(id).await?;
        let Some((record, file)) = record.and_then(|record| {
            let file = record.file.clone()?;
            Some((record, file))
        }) else {
            return Err(ApiError::not_found(crate::tr!(services::there_is_no_downloadable, id = id)));
        };
        if lock(&self.downloads)
            .iter()
            .any(|download| download.id == id && download.phase() == DownloadPhase::Downloading)
        {
            return Err(ApiError::conflict(crate::tr!(services::voice_is_downloading)));
        }
        if !self.files.installed(&record.id, Some(&file)) {
            return Err(ApiError::not_found(crate::tr!(services::this_voice_is)));
        }
        if self.speaks(&record) {
            return Err(ApiError::conflict(crate::tr!(services::this_voice_is_speaking)));
        }
        if self.files.remove(&record.id, &file).map_err(ApiError::internal)? == Removed::Later {
            // Windows: still open in the voice server — it lets go once it reads the folder (below), then it goes.
            self.reread_voices().await;
            let _ = self.files.remove(&record.id, &file);
        }
        self.files.remove_beside(&record.id, &beside_of(&record.id));
        lock(&self.downloads).retain(|download| download.id != id);
        self.events.emit(GatewayEvent::ModelRemoved { kind: "tts".into(), id: record.id.clone(), actor });
        let forgotten = self.reread_voices().await.is_some();
        tracing::info!(
            "voice {} deleted{}",
            record.id,
            if forgotten { "" } else { "; the voice server forgets it after its restart" }
        );
        Ok(())
    }

    /// A Silero model file, placed by hand: it is not downloadable from a catalog (the models are given out on
    /// silero.ai under CC BY-NC), so the panel sends the file itself, into its card's folder. Only the files the
    /// showcase knows (v4_ru.pt, v5_ru.pt): what is on disk is always a card of the catalog.
    pub async fn place_silero<S, E>(
        self: &Arc<Self>,
        name: Option<&str>,
        body: S,
        actor: Option<Actor>,
    ) -> Result<(), ApiError>
    where
        S: Stream<Item = Result<Bytes, E>> + Unpin,
        E: std::fmt::Display,
    {
        let card = SHOWCASE
            .tts
            .iter()
            .find(|entry| entry.engine == SILERO && entry.file.is_some() && entry.file.as_deref() == name)
            .and_then(|entry| Some((entry.id.clone(), entry.file.clone()?)));
        let Some((card_id, card_file)) = card else {
            let known: Vec<&str> = SHOWCASE
                .tts
                .iter()
                .filter(|entry| entry.engine == SILERO)
                .map(|entry| entry.file.as_deref().unwrap_or(""))
                .collect();
            return Err(ApiError::bad_request(crate::tr!(services::silero_file_from, files = known.join(", "))));
        };
        let placed = {
            {
                let mut silero = lock(&self.silero_install);
                if silero.is_some() {
                    return Err(ApiError::conflict(crate::tr!(services::silero_model_is)));
                }
                *silero = Some(card_id.clone());
            }
            let _slot = SileroSlot(&self.silero_install);
            async {
                self.files.place(&card_id, &card_file, body).await?;
                if let Some(record) = self.voice_model(&card_id).await.map_err(|error| error.message)? {
                    self.after_install(&record).await?;
                }
                Ok::<(), String>(())
            }
            .await
        };
        if let Err(error) = placed {
            return Err(ApiError::bad_request(crate::tr!(services::file_was_not, error = error)));
        }
        self.events.emit(GatewayEvent::ModelInstalled { kind: "tts".into(), id: card_id, actor });
        let heard =
            self.reread_voices().await.and_then(|loaded| loaded.silero_file).as_deref() == Some(card_file.as_str());
        tracing::info!(
            "silero model file placed: {card_file} — {}",
            if heard { "the voice server has its voices" } else { "restart the voice server for its voices" }
        );
        Ok(())
    }

    /// The synthesis choice from the next request on, never pending (the older callers): see [`ModelsService::choose`].
    pub async fn activate_tts(self: &Arc<Self>, body: &Value, actor: Option<Actor>) -> Result<Activated, ApiError> {
        let request = VoiceRequest { install: false, ..VoiceRequest::of(body) };
        match self.choose(request, actor).await? {
            Chosen::Active(activated) => Ok(activated),
            Chosen::Pending(_) => Err(ApiError::internal("a choice without install came out pending")),
        }
    }

    /// The synthesis choice from the next request on: a voice of ours by catalog ids (the older {model, voice} pair
    /// still resolves), or `yandex` — Alice's own voice, as the station came. One the server has not loaded yet asks
    /// for its restart. A voice whose engine or file is not here answers 409 with what it `needs` (in the error's
    /// `errors`); with `install` that is installed or downloaded and the choice waits for it (setting voice_pending)
    /// — then it is switched on by itself. Any choice that succeeds forgets a pending one.
    /// A person's choice is noted with its time (choices.rs).
    pub async fn choose(self: &Arc<Self>, request: VoiceRequest, actor: Option<Actor>) -> Result<Chosen, ApiError> {
        let by_person = actor.is_some();
        let chosen = self.take_voice(request, actor).await?;
        if by_person {
            choices::note(&self.settings, choices::VOICE, chrono::Utc::now());
        }
        Ok(chosen)
    }

    async fn take_voice(self: &Arc<Self>, request: VoiceRequest, actor: Option<Actor>) -> Result<Chosen, ApiError> {
        let body = &request.body;
        let voice =
            self.links.voice.clone().ok_or_else(|| ApiError::unavailable(crate::tr!(services::speech_synthesis_is)))?;
        if body.get("modelId").and_then(Value::as_str) == Some("yandex") {
            // Alice speaks: the app's own voice server gives its memory back.
            if let Some(tts) = &self.links.managed_tts {
                tts.want(false);
            }
            voice.use_yandex();
            self.settings.set(&VOICE_PROVIDER, &TtsProvider::Yandex.as_str().to_string(), actor.clone())?;
            self.clear_pending(actor);
            tracing::info!("tts: Alice (Yandex) speaks now");
            return Ok(Chosen::Active(Activated { needs_restart: false }));
        }
        if !voice.has_own_speech() {
            return Err(ApiError::bad_request(crate::tr!(services::own_voice_server_is)));
        }
        if let Some(own) = own_id(body.get("modelId")) {
            if let Some(pending) = self.own_needs(&own, &request, actor.clone()).await? {
                return Ok(Chosen::Pending(pending));
            }
            // An own voice: its engine's server answering first (started under the memory rules: tight on memory,
            // only with the owner's «всё равно»), then the route.
            let lab = self
                .links
                .own_voices
                .clone()
                .ok_or_else(|| ApiError::not_found(crate::tr!(services::no_such_voice)))?;
            let prepared = lab.prepare(own.clone(), request.anyway).await?;
            let model_id = format!("{OWN_PREFIX}{own}");
            let choice = Choice {
                model_id: model_id.clone(),
                voice_id: model_id,
                engine: prepared.engine.clone(),
                voice: own.clone(),
                route: Some(prepared.route.clone()),
            };
            let ids = choice.ids();
            *lock(&self.choice) = Some(choice);
            voice.use_own(
                VoicePair { model: prepared.engine.clone(), voice: own.clone() },
                ids.clone(),
                Some(prepared.route),
            )?;
            self.settings.set(&VOICE_CHOICE, &stored_ids(&ids), actor.clone())?;
            self.settings.set(&VOICE_PROVIDER, &voice.chosen_provider().as_str().to_string(), actor.clone())?;
            self.voice_chosen_by(&actor);
            self.clear_pending(actor);
            if let Some(tts) = &self.links.managed_tts {
                tts.want(false);
            }
            tracing::info!("tts: own voice {own} («{}», {}) speaks now", prepared.name, prepared.engine);
            return Ok(Chosen::Active(Activated { needs_restart: false }));
        }
        let by_id = match body.get("modelId").and_then(Value::as_str) {
            Some(model_id) => self.choice_by_id(model_id, body.get("voiceId").and_then(Value::as_str)).await?,
            None => None,
        };
        let choice = match by_id {
            Some(choice) => Some(choice),
            None => {
                self.resolve_choice(&json!({"model": body.get("model"), "voice": body.get("voice")}), false).await?
            }
        };
        let Some(choice) = choice else {
            return Err(ApiError::not_found(crate::tr!(services::no_such_voice)));
        };
        let record = self
            .voice_model(&choice.model_id)
            .await?
            .ok_or_else(|| ApiError::not_found(crate::tr!(services::no_such_voice)))?;
        // The app's own voice server: its Python first — a voice's need like a voice lab engine. With `install`
        // it is installed in the background and the voice waits for it (then its file, then it speaks).
        if let Some(tts) = &self.links.managed_tts {
            // A Piper voice needs only the light kit (no PyTorch); a Silero voice everything.
            let kit = Kit::for_engine(&choice.engine);
            if !tts.installed_for(kit) {
                if !kit.runs_here() {
                    return Err(ApiError::conflict(crate::tr!(services::voice_not_for_system)));
                }
                let (download_mb, disk_mb) = tts.sizes_now(kit);
                let needs = VoiceNeeds {
                    kind: "engine",
                    id: RUNTIME_ID.into(),
                    title: crate::locale::text::translate(ManagedTts::title_of(kit), &[]).to_string(),
                    download_mb: Some(download_mb),
                    disk_mb: Some(disk_mb),
                    minutes: Some(minutes_for(download_mb)),
                    alternatives: Vec::new(),
                };
                if !request.install {
                    return Err(needed(&needs, tts.installing()));
                }
                tts.install_kit(kit);
                let wait = PendingWait { kind: "engine".into(), id: RUNTIME_ID.into() };
                let pending = self.set_pending(
                    &choice.model_id,
                    Some(choice.voice_id.clone()),
                    wait,
                    request.anyway,
                    None,
                    actor,
                )?;
                return Ok(Chosen::Pending(pending));
            }
        }
        if !self.files.installed(&record.id, record.file.as_deref()) {
            return self.file_needed(&record, &choice, &request, actor).await.map(Chosen::Pending);
        }
        let ids = choice.ids();
        let pair = VoicePair { model: choice.engine.clone(), voice: choice.voice.clone() };
        *lock(&self.choice) = Some(choice);
        voice.use_own(pair, ids.clone(), None)?;
        self.settings.set(&VOICE_CHOICE, &stored_ids(&ids), actor.clone())?;
        self.settings.set(&VOICE_PROVIDER, &voice.chosen_provider().as_str().to_string(), actor.clone())?;
        self.voice_chosen_by(&actor);
        // Its server only now, with the voice's file here: started for a voice still on its way it stopped at once,
        // and that was counted as its failure (28.12).
        if let Some(tts) = &self.links.managed_tts {
            tts.want(true);
        }
        self.clear_pending(actor);
        tracing::info!("tts: {}/{} speaks now", ids.model_id, ids.voice_id);
        // No own voice speaks any more: its server gives its memory back.
        if let Some(lab) = &self.links.own_voices {
            lab.release();
        }
        if is_loaded(&record, self.servers.tts_loaded().await.as_ref()) {
            return Ok(Chosen::Active(Activated { needs_restart: false }));
        }
        // Our own server on its way up reads the voices as they are now: nothing to start again.
        if self
            .links
            .managed_tts
            .as_ref()
            .is_some_and(|tts| !matches!(tts.status().phase, TtsPhase::Ready | TtsPhase::Failed))
        {
            return Ok(Chosen::Active(Activated { needs_restart: false }));
        }
        // On disk, not in the server (put there by hand, or the rescan after its download failed): it reads its
        // folder again rather than restart; an older server still needs the restart.
        Ok(Chosen::Active(Activated { needs_restart: !is_loaded(&record, self.reread_voices().await.as_ref()) }))
    }

    /// An own voice whose engine is not here, or a character's voice not imprinted yet: 409 with what it needs, or —
    /// with `install` — the engine's install or the imprint started and the choice pending. None: it can speak now.
    async fn own_needs(
        self: &Arc<Self>,
        own: &str,
        request: &VoiceRequest,
        actor: Option<Actor>,
    ) -> Result<Option<PendingView>, ApiError> {
        let Some(lab) = self.links.own_voices.clone() else { return Ok(None) };
        let exists = lab.voice_engine(own);
        let recipe = request.recipe.clone().filter(|recipe| recipe.voice == own);
        let Some(engine_id) = exists.clone().or_else(|| recipe.as_ref().map(|recipe| recipe.engine.clone())) else {
            return Err(ApiError::not_found(crate::tr!(services::no_such_voice)));
        };
        let engines = lab.engines().await;
        let Some(engine) = engines.iter().find(|engine| engine.id == engine_id) else {
            // The voice lab says nothing of its engines (a test): the voice's own preparation decides.
            return Ok(None);
        };
        let voices = lab.voices_for_cards().await;
        let reimprint = voices.iter().any(|voice| voice.id == own && voice.reimprint);
        let alternatives: Vec<Alternative> = engines
            .iter()
            .filter(|other| reimprint && other.id != engine.id && other.status == "ready")
            .map(|other| Alternative { kind: "reimprint", engine: other.id.clone() })
            .collect();
        let model_id = format!("{OWN_PREFIX}{own}");
        match engine.status.as_str() {
            "unsupported" => {
                let reason =
                    engine.reason.clone().unwrap_or_else(|| crate::tr!(services::title_does_not, title = engine.title));
                Err(ApiError {
                    status: axum::http::StatusCode::CONFLICT,
                    message: reason.clone(),
                    errors: Some(json!({ "state": "unsupported", "reason": reason })),
                })
            }
            "ready" if exists.is_some() => Ok(None),
            "ready" => {
                // A character's voice its package has no snapshot for: imprinted from its reference first.
                let recipe = recipe.ok_or_else(|| ApiError::not_found(crate::tr!(services::no_such_voice)))?;
                lab.imprint(recipe.clone(), request.anyway, actor.clone()).await?;
                let wait = PendingWait { kind: "imprint".into(), id: own.to_string() };
                Ok(Some(self.set_pending(&model_id, None, wait, request.anyway, Some(recipe), actor)?))
            }
            status => {
                let needs = engine_needs(engine, alternatives);
                if !request.install {
                    return Err(needed(&needs, status == "installing"));
                }
                if status != "installing" {
                    lab.install_engine(engine.id.clone(), actor.clone()).await?;
                }
                let wait = PendingWait { kind: "engine".into(), id: engine.id.clone() };
                Ok(Some(self.set_pending(&model_id, None, wait, request.anyway, recipe, actor)?))
            }
        }
    }

    /// A catalog voice whose file is not here: 409 with what it needs, or — with `install` — its download started
    /// (or joined) and the choice pending.
    async fn file_needed(
        self: &Arc<Self>,
        record: &VoiceModelRecord,
        choice: &Choice,
        request: &VoiceRequest,
        actor: Option<Actor>,
    ) -> Result<PendingView, ApiError> {
        let needs = file_needs(record);
        if !self.files.allows(record.url.as_deref()) {
            return Err(ApiError {
                status: axum::http::StatusCode::CONFLICT,
                message: by_hand(),
                errors: Some(json!({ "state": "needs", "needs": needs, "reason": by_hand() })),
            });
        }
        let downloading = lock(&self.downloads)
            .iter()
            .any(|download| download.id == record.id && download.phase() == DownloadPhase::Downloading);
        if !request.install {
            return Err(needed(&needs, downloading));
        }
        if !downloading {
            self.install_tts(&record.id, actor.clone()).await?;
        }
        let wait = PendingWait { kind: "file".into(), id: record.id.clone() };
        self.set_pending(&choice.model_id, Some(choice.voice_id.clone()), wait, request.anyway, None, actor)
    }

    /// The pending voice: kept in the settings, told to the panel.
    fn set_pending(
        &self,
        model_id: &str,
        voice_id: Option<String>,
        wait_for: PendingWait,
        anyway: bool,
        recipe: Option<VoiceRecipe>,
        actor: Option<Actor>,
    ) -> Result<PendingView, ApiError> {
        let pending = VoicePending {
            model_id: model_id.to_string(),
            voice_id,
            wait_for,
            anyway,
            state: "waiting".into(),
            reason: None,
            memory: None,
            recipe,
            since: now_iso(),
        };
        self.voice_awaited_by(&actor);
        self.settings.set(&VOICE_PENDING, &pending, actor)?;
        tracing::info!("tts: {} waits for its {} {}", pending.model_id, pending.wait_for.kind, pending.wait_for.id);
        Ok(pending_view(&pending, None))
    }

    /// The pending voice as the panel sees it, without the catalog: the home's centre asks it often
    /// (`/home/v1/voice/pending`, so that a voice waiting for the owner is seen from any panel).
    pub fn pending(&self) -> Option<PendingView> {
        let job = self.links.own_voices.as_ref().and_then(|lab| lab.job());
        let downloads: Vec<DownloadState> = lock(&self.downloads).iter().map(|download| download.state()).collect();
        self.pending_view(job.as_ref(), &downloads)
    }

    /// The card of the voice waiting for its engine or file, if one waits.
    pub fn pending_card(&self) -> Option<String> {
        self.settings.get(&VOICE_PENDING, None).map(|pending| pending.model_id)
    }

    /// The owner's «Отменить» (`DELETE /api/v1/models/tts/pending`): the voice lab's job the pending voice waits for is
    /// stopped — its program gone, not left downloading (п. 68), — and the choice forgotten. Waits for the job to end
    /// (TERM, then KILL after the grace), so «Скачать и включить» right after starts a new job, not the dying one.
    /// true — a job was stopped.
    pub async fn cancel_pending(&self, actor: Option<Actor>) -> bool {
        let stopped = match (self.settings.get(&VOICE_PENDING, None), self.links.own_voices.as_ref()) {
            (Some(pending), Some(lab)) => match pending.wait_for.kind.as_str() {
                "engine" if pending.wait_for.id != RUNTIME_ID => lab.stop_job("install", &pending.wait_for.id),
                "imprint" => lab.stop_job("imprint", ""),
                _ => false,
            },
            _ => false,
        };
        self.clear_pending(actor);
        if stopped {
            if let Some(lab) = self.links.own_voices.as_ref() {
                let until = tokio::time::Instant::now() + CANCEL_WAIT;
                while lab.job().is_some_and(|job| job.running) && tokio::time::Instant::now() < until {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
        stopped
    }

    /// Forgets the pending voice: another was chosen, or the owner said no (`DELETE /api/v1/models/tts/pending`).
    pub fn clear_pending(&self, actor: Option<Actor>) {
        if self.settings.get(&VOICE_PENDING, None).is_none() {
            return;
        }
        let forgotten =
            self.settings.forget(&VOICE_PENDING).and_then(|_| ComputerSpeech::no_voice_comes(&self.settings));
        if let Err(error) = forgotten {
            tracing::warn!("tts: the pending voice is not forgotten: {}", error.message);
            return;
        }
        self.events.emit(GatewayEvent::SettingsChanged { key: VOICE_PENDING.key.into(), user_id: None, actor });
    }

    /// The pending voice as the panel sees it, with the progress of what it waits for.
    fn pending_view(&self, job: Option<&LabJob>, downloads: &[DownloadState]) -> Option<PendingView> {
        let pending = self.settings.get(&VOICE_PENDING, None)?;
        let progress = match pending.wait_for.kind.as_str() {
            "file" => downloads
                .iter()
                .find(|download| download.id == pending.wait_for.id && download.state == DownloadPhase::Downloading)
                .and_then(|download| (download.bytes * 100).checked_div(download.total).map(|p| p.min(100) as u32)),
            "engine" if pending.wait_for.id == RUNTIME_ID => self
                .links
                .managed_tts
                .as_ref()
                .map(|tts| tts.status())
                .filter(|status| status.phase == crate::speech::tts::managed::TtsPhase::Installing)
                .map(|status| status.percent),
            "engine" => job
                .filter(|job| job.running && job.kind == "install" && job.engine == pending.wait_for.id)
                .map(|job| job.percent),
            _ => job.filter(|job| job.running && job.kind == "imprint").map(|job| job.percent),
        };
        // Going — its words (megabytes, speed); failed — the program's last line under the words (п. 68).
        let install = job.filter(|job| {
            job.kind == "install" && pending.wait_for.kind == "engine" && job.engine == pending.wait_for.id
        });
        let detail = match install {
            Some(job) if job.running => Some(job.label.clone()),
            Some(job) if pending.state == "failed" => job.last_line.clone(),
            _ => None,
        }
        .filter(|line| !line.is_empty());
        Some(PendingView { detail, ..pending_view(&pending, progress) })
    }

    /// The pending voice, looked at again after an install, a download or an imprint ended: what it waited for is
    /// here — switched on (a character's voice imprinted from its reference first); tight on memory — it waits for
    /// the owner's «всё равно» (`tight`); what it waited for failed — `failed` with why.
    pub async fn try_pending(self: &Arc<Self>) {
        self.look(false).await;
    }

    /// [`ModelsService::try_pending`]; `began`: the gateway has just started, and an install or a download the last one
    /// did not finish begins again instead of failing.
    async fn look(self: &Arc<Self>, began: bool) {
        let _turn = self.pending_turn.lock().await;
        if self.stop.is_cancelled() {
            return;
        }
        let Some(mut pending) = self.settings.get(&VOICE_PENDING, None) else { return };
        if pending.state != "waiting" {
            return;
        }
        let lab = self.links.own_voices.clone();
        let job = lab.as_ref().and_then(|lab| lab.job());
        let running = job.as_ref().is_some_and(|job| job.running);
        let failed_job = |kind: &str, engine: Option<&str>| {
            job.as_ref()
                .filter(|job| !job.running && job.kind == kind && engine.is_none_or(|engine| job.engine == engine))
                .and_then(|job| job.failed.clone())
        };
        let own = own_id(Some(&Value::String(pending.model_id.clone())));
        match pending.wait_for.kind.as_str() {
            // The app's own voice server's environment: installed — the voice goes on (its file next); failed —
            // the voice fails with the reason.
            "engine" if pending.wait_for.id == RUNTIME_ID => {
                let Some(tts) = &self.links.managed_tts else { return };
                if tts.installing() {
                    return;
                }
                // The kit this voice needs: a light install that is here does not serve a Silero voice.
                let engine = self.voice_model(&pending.model_id).await.ok().flatten().map(|record| record.engine);
                if !began && !tts.installed_for(engine.as_deref().map_or(Kit::Full, Kit::for_engine)) {
                    let why = tts.status().error.unwrap_or_else(|| crate::tr!(services::voice_installation_was));
                    self.pending_failed(pending, why);
                    return;
                }
            }
            "engine" => {
                let Some(lab) = &lab else { return };
                let engines = lab.engines().await;
                let status = engines.iter().find(|engine| engine.id == pending.wait_for.id).map(|e| e.status.clone());
                match status.as_deref() {
                    Some("ready") => {
                        let missing = own.as_deref().is_some_and(|own| lab.voice_engine(own).is_none());
                        if let (true, Some(recipe)) = (missing, pending.recipe.clone()) {
                            // The engine's job may still be ending: the next event tries again.
                            if running {
                                return;
                            }
                            match lab.imprint(recipe, pending.anyway, None).await {
                                Ok(()) => {
                                    pending.wait_for =
                                        PendingWait { kind: "imprint".into(), id: own.unwrap_or_default() };
                                    let _ = self.settings.set(&VOICE_PENDING, &pending, None);
                                }
                                Err(error) => self.pending_ended(pending, &error),
                            }
                            return;
                        }
                    }
                    Some("installing") => return,
                    _ => {
                        let why = failed_job("install", Some(&pending.wait_for.id))
                            .unwrap_or_else(|| crate::tr!(services::model_installation_was));
                        self.pending_failed(pending, why);
                        return;
                    }
                }
            }
            "imprint" => {
                let made =
                    own.as_deref().is_some_and(|own| lab.as_ref().is_some_and(|lab| lab.voice_engine(own).is_some()));
                if !made {
                    if running {
                        return;
                    }
                    let why = failed_job("imprint", None).unwrap_or_else(|| crate::tr!(services::imprint_was_not));
                    self.pending_failed(pending, why);
                    return;
                }
            }
            "file" => {
                let record = match self.voice_model(&pending.wait_for.id).await {
                    Ok(Some(record)) => record,
                    _ => return self.pending_failed(pending, crate::tr!(services::no_such_voice)),
                };
                if !began && !self.files.installed(&record.id, record.file.as_deref()) {
                    let download =
                        lock(&self.downloads).iter().find(|download| download.id == record.id).map(|d| d.state());
                    match download {
                        Some(download) if download.state == DownloadPhase::Downloading => return,
                        Some(download) => {
                            let why = download.error.unwrap_or_else(|| crate::tr!(services::download_was_stopped));
                            self.pending_failed(pending, why);
                        }
                        None => self.pending_failed(pending, crate::tr!(services::download_was_interrupted)),
                    }
                    return;
                }
            }
            _ => return,
        }
        let mut body = json!({ "modelId": pending.model_id });
        if let Some(voice_id) = &pending.voice_id {
            body["voiceId"] = json!(voice_id);
        }
        // After the app's own voice server's environment the voice's file may still be missing: the choice goes on
        // with its download (and waits for it) instead of failing for want of it.
        let runtime = pending.wait_for.kind == "engine" && pending.wait_for.id == RUNTIME_ID;
        let install = runtime || (began && pending.wait_for.kind == "file");
        let request = VoiceRequest { body, install, anyway: pending.anyway, recipe: None };
        match self.choose(request, None).await {
            Ok(Chosen::Active(_)) => tracing::info!("tts: the pending {} speaks now", pending.model_id),
            Ok(Chosen::Pending(next)) => {
                tracing::info!("tts: the pending {} goes on: it waits for its {}", pending.model_id, next.wait_for.kind)
            }
            Err(error) => self.pending_ended(pending, &error),
        }
    }

    /// [`ModelsService::try_pending`] in the background. Boxed: the look may choose a voice, and a choice may start
    /// the download whose end looks again.
    fn look_at_pending(self: &Arc<Self>) {
        let shop = self.clone();
        let look: BoxFuture<'static, ()> = Box::pin(async move { shop.try_pending().await });
        tokio::spawn(look);
    }

    /// A pending voice that could not be switched on: tight memory waits for the owner, anything else failed.
    fn pending_ended(&self, mut pending: VoicePending, error: &ApiError) {
        if error.status == axum::http::StatusCode::PRECONDITION_REQUIRED {
            pending.state = "tight".into();
            pending.reason = Some(error.message.clone());
            pending.memory = error
                .errors
                .as_ref()
                .and_then(|errors| errors.get("memory"))
                .and_then(|memory| serde_json::from_value(memory.clone()).ok());
            tracing::info!("tts: the pending {} waits for «всё равно»: {}", pending.model_id, error.message);
            let _ = self.settings.set(&VOICE_PENDING, &pending, None);
        } else {
            self.pending_failed(pending, error.message.clone());
        }
    }

    fn pending_failed(&self, mut pending: VoicePending, why: String) {
        tracing::warn!("tts: the pending {} is not switched on: {why}", pending.model_id);
        pending.state = "failed".into();
        pending.reason = Some(why);
        pending.memory = None;
        let _ = self.settings.set(&VOICE_PENDING, &pending, None);
    }

    /// A catalog voice by its card id: its title and whether its file is here (a character's fallback voice).
    /// From the catalog in the database as it is: asking never waits for the open registry.
    pub fn voice_card(&self, id: &str) -> Option<(String, bool)> {
        let (_, voice) = card_of(id);
        let record = self.card_record(id)?;
        let installed = self.files.installed(&record.id, record.file.as_deref());
        if !installed && !self.can_come(&record) {
            return None;
        }
        // In the reader's words, as every card: the waiting voice of an English home said its Russian title (28.11).
        let title = shown(&record.title);
        let Some(voice) = voice else { return Some((title, installed)) };
        let voice = record.voices.iter().find(|entry| entry.name == voice)?;
        Some((of_several(&title, &shown(voice.short.as_deref().unwrap_or(&voice.name))), installed))
    }

    /// The catalog's record of a card named by its id or by one voice of it.
    fn card_record(&self, id: &str) -> Option<VoiceModelRecord> {
        let (id, _) = card_of(id);
        let cached = lock(&self.models).clone();
        match cached {
            Some(models) => models.iter().find(|record| record.id == id).cloned(),
            None => self.catalog.list_voice_models().ok()?.into_iter().find(|record| record.id == id),
        }
    }

    /// The cards of a language's default voice this gateway can have, the usual one first: a server without the app's
    /// own voice server (Docker, one's own) has no way to bring Pokka, whatever its system, and a home set up before
    /// Pokka was the usual one has the other.
    pub fn default_cards(&self, language: &str) -> Vec<String> {
        let elsewhere = default_voice_where(language, false).0.to_string();
        let usual = default_voice_card(default_voice_for(language));
        if usual == elsewhere || self.voice_card(&usual).is_none() {
            return vec![elsewhere];
        }
        vec![usual, elsewhere]
    }

    /// Whether a voice not here yet can be brought: Pokka, GigaEdge and Supertonic come only by the app's own voice
    /// server and only for some systems.
    fn can_come(&self, record: &VoiceModelRecord) -> bool {
        !matches!(record.engine.as_str(), POKKA | GIGAEDGE | SUPERTONIC)
            || (self.links.managed_tts.is_some() && Kit::for_engine(&record.engine).runs_here())
    }

    /// A voice card's file size, MB, as the catalog writes it («60 МБ»); None when it does not say.
    pub fn voice_card_mb(&self, id: &str) -> Option<u64> {
        file_needs(&self.card_record(id)?).download_mb
    }

    /// Notes the recognition model by its card's id (the model string still resolves); it serves after the server
    /// loads it («перезапустить»: over HTTP, or the Mac's restart).
    pub async fn activate_asr(&self, id_or_model: &str, actor: Option<Actor>) -> Result<Activated, ApiError> {
        let card =
            self.catalog.list_asr()?.into_iter().find(|entry| entry.id == id_or_model || entry.model == id_or_model);
        let Some(card) = card else {
            return Err(ApiError::not_found(format!("no model {id_or_model}")));
        };
        if !safe_name(&card.model) {
            return Err(ApiError::bad_request(format!("not a model name: {}", card.model)));
        }
        if self.links.local_asr.is_some() && local_catalog::find(&card.model).is_none() {
            return Err(ApiError::bad_request(crate::tr!(services::this_model_works)));
        }
        if actor.is_some() {
            choices::note(&self.settings, choices::HEARING, chrono::Utc::now());
        }
        // On this computer: the model is fetched if it is not here and takes over once it is in — no restart.
        if let Some(local) = &self.links.local_asr {
            *lock(&self.asr_chosen) = Some(card.clone());
            self.settings.set(&ASR_MODEL, &card.id, actor)?;
            local.serve(Some(&card.model));
            return Ok(Activated { needs_restart: false });
        }
        *lock(&self.asr_chosen) = Some(card.clone());
        self.settings.set(&ASR_MODEL, &card.id, actor)?;
        let status = self.servers.asr_status(HEALTH).await;
        // The Mac's run script file follows the choice at once only for a server that takes a model with its
        // restart; one that loads over HTTP gets it written when the model has loaded.
        if self.servers.mac_restart() && !status.as_ref().is_some_and(|status| status.can("load")) {
            self.servers.choose_asr(&card.model).map_err(ApiError::internal)?;
        }
        Ok(Activated { needs_restart: status.and_then(|status| status.model).as_deref() != Some(card.model.as_str()) })
    }

    /// Puts the chosen recognition model or the voices on disk to work: over HTTP when the server can, otherwise by
    /// the Mac's restart (macOS only; elsewhere it says it cannot). One at a time: a second click joins the running
    /// one. The recognition model is taken when the click comes, so a choice changed during a long load waits for
    /// the next click instead of slipping in unchecked. The restart runs on even if the asking request goes away.
    pub async fn restart_server(self: &Arc<Self>, which: ServerName, actor: Option<Actor>) -> Result<(), ApiError> {
        let done = {
            let mut restarting = lock(&self.restarting);
            if let Some(running) = &*restarting {
                if running.which != which {
                    return Err(ApiError::conflict(crate::tr!(services::another_server_is)));
                }
                running.done.clone()
            } else {
                let model = match which {
                    ServerName::Asr => self.chosen_asr().map(|chosen| chosen.model),
                    ServerName::Tts => None,
                };
                let this = self.clone();
                let task = tokio::spawn(async move {
                    let result = match (&this.links.local_asr, &this.links.managed_tts, which) {
                        // On this computer: a new worker, the failures forgotten, the GPU tried again.
                        (Some(local), _, ServerName::Asr) => {
                            local.restart().await;
                            Ok(())
                        }
                        // The app's own voice server: started anew (an install that failed runs again).
                        (_, Some(tts), ServerName::Tts) => {
                            tts.restart().await;
                            Ok(())
                        }
                        _ => this.servers.restart(which, model.as_deref()).await,
                    };
                    if result.is_ok() {
                        this.events.emit(GatewayEvent::ModelServerRestarted { which: which.as_str().into(), actor });
                        let what = match (&model, which) {
                            (Some(model), _) => format!("model {model} serves"),
                            (None, ServerName::Tts) => "the voices on disk are put to work".into(),
                            (None, ServerName::Asr) => "restarted".into(),
                        };
                        tracing::info!("{} server: {what}", which.as_str());
                    }
                    *lock(&this.restarting) = None;
                    result
                });
                let done = async move { task.await.unwrap_or_else(|error| Err(error.to_string())) }.boxed().shared();
                *restarting = Some(Restarting { which, done: done.clone() });
                done
            }
        };
        done.await.map_err(ApiError::bad_request)
    }

    /// The open registry into the catalog (upsert by id), and the fresh list served. One at a time; it runs to its
    /// end in the background whether anyone waits for it or not.
    fn refresh_registry(self: &Arc<Self>) -> Shared<BoxFuture<'static, ()>> {
        let mut refreshing = lock(&self.refreshing);
        if let Some(running) = &*refreshing {
            return running.clone();
        }
        *lock(&self.registry_at) = Some(Instant::now());
        let this = self.clone();
        let task = tokio::spawn(async move { this.read_registry().await });
        let done = async move {
            let _ = task.await;
        }
        .boxed()
        .shared();
        *refreshing = Some(done.clone());
        done
    }

    async fn read_registry(&self) {
        let builtin_files: HashSet<String> = self
            .catalog
            .list_voice_models()
            .map(|models| {
                models.into_iter().filter(|model| model.source == "builtin").filter_map(|model| model.file).collect()
            })
            .unwrap_or_default();
        let mut seen = HashSet::new();
        let mut records = Vec::new();
        let read = async {
            let mut url = Some(self.registry_url.clone());
            let mut page = 0;
            while let Some(current) = url.take() {
                if page >= REGISTRY_PAGES {
                    break;
                }
                page += 1;
                let response = crate::utils::http::client()
                    .get(&current)
                    .timeout(REGISTRY_PAGE_TIMEOUT)
                    .send()
                    .await
                    .map_err(|error| error.to_string())?;
                if !response.status().is_success() {
                    break;
                }
                let link = response
                    .headers()
                    .get("link")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                let entries: Vec<RegistryFile> = response.json().await.map_err(|error| error.to_string())?;
                for file in &entries {
                    records.extend(registry_record(file, &mut seen, &builtin_files));
                }
                url = next_page(&link).filter(|next| next.starts_with(&self.registry_origin));
            }
            Ok::<(), String>(())
        };
        match read.await {
            Ok(()) => match self.catalog.save_voice_models(&records) {
                Ok(()) => tracing::info!("piper registry: {} voices upserted into the catalog", records.len()),
                Err(error) => tracing::warn!("piper registry: not saved ({error}); serving what the database has"),
            },
            Err(error) => {
                tracing::warn!("piper registry refresh failed ({error}); serving what the database has");
            }
        }
        if let Ok(models) = self.catalog.list_voice_models() {
            *lock(&self.models) = Some(Arc::new(models));
        }
        *lock(&self.refreshing) = None;
    }

    /// Whether a showcase voice is on the list. An installed one always is. One with a successor is not offered anew;
    /// Pokka, GigaEdge and Supertonic are where their part can be: this app's own server on a system they are built for, or a
    /// server that says in its features it has it.
    fn offered(&self, record: &VoiceModelRecord, server: Option<&TtsStatus>) -> bool {
        if self.files.installed(&record.id, record.file.as_deref()) {
            return true;
        }
        let entry = SHOWCASE.tts.iter().find(|entry| entry.id == record.id);
        if entry.is_some_and(|entry| entry.successor.is_some()) {
            return false;
        }
        match record.engine.as_str() {
            POKKA | GIGAEDGE | SUPERTONIC if self.links.managed_tts.is_some() => {
                Kit::for_engine(&record.engine).runs_here()
            }
            POKKA | GIGAEDGE | SUPERTONIC => server.is_some_and(|server| server.can(&record.engine)),
            _ => true,
        }
    }

    /// After a voice lands: one Silero generation stays (the server loads the first .pt), and the choice follows it.
    /// A failure says its cause: the download's card and the upload's answer show it.
    async fn after_install(self: &Arc<Self>, record: &VoiceModelRecord) -> Result<(), String> {
        if record.engine != SILERO {
            return Ok(());
        }
        for other in &SHOWCASE.tts {
            if other.engine != SILERO || other.id == record.id {
                continue;
            }
            let Some(file) = &other.file else {
                continue;
            };
            if self.files.installed(&other.id, Some(file)) {
                // Windows: the voice server still has the old generation open. Marked, it is out of the server's
                // next read of the folder; read, the server lets it go, and it goes now — else at the next start.
                if self.files.remove(&other.id, file)? == Removed::Later {
                    self.reread_voices().await;
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    if self.files.remove(&other.id, file)? == Removed::Later {
                        tracing::info!(
                            "tts: {}/{file} is still open in the voice server; it goes at the next start",
                            other.id
                        );
                    }
                }
            }
        }
        let current = lock(&self.choice).clone();
        if let Some(current) = current.filter(|choice| choice.engine == SILERO && choice.model_id != record.id) {
            let moved = self
                .choice_by_id(&record.id, Some(&format!("{}/{}", record.id, current.voice)))
                .await
                .map_err(|error| error.message)?;
            if let Some(moved) = moved {
                let ids = moved.ids();
                *lock(&self.choice) = Some(moved);
                self.settings.set(&VOICE_CHOICE, &stored_ids(&ids), None).map_err(|error| error.message)?;
                tracing::info!("tts: the choice follows the new Silero model to {}", ids.voice_id);
            }
        }
        Ok(())
    }

    /// The voice server reads its folder again after a voice came or went: it speaks, or is forgotten, with no
    /// restart. What the server has loaded then; None when it cannot (an older one: its restart still applies).
    async fn reread_voices(&self) -> Option<TtsLoaded> {
        match self.servers.rescan_tts().await {
            Ok(loaded) => loaded,
            Err(error) => {
                tracing::warn!("voice server: {error}");
                None
            }
        }
    }

    /// A finished download leaves the list — that one, not a newer one of the same voice.
    fn forget_download(&self, download: &Arc<Download>) {
        lock(&self.downloads).retain(|entry| !Arc::ptr_eq(entry, download));
    }

    /// Whether a model is the one our voice speaks with now: deleting it would silence the answers.
    fn speaks(&self, record: &VoiceModelRecord) -> bool {
        if self.whose(self.yandex_allowed()) == Whose::Yandex {
            return false;
        }
        if lock(&self.choice).as_ref().is_some_and(|choice| choice.model_id == record.id) {
            return true;
        }
        let Some(pair) = self.links.voice.as_ref().and_then(|voice| voice.own_choice()) else {
            return false;
        };
        if record.engine != PIPER {
            return pair.model == record.engine;
        }
        record.voices.iter().any(|voice| voice.name == pair.voice)
    }

    /// A voice model by id, the catalog's truth for it.
    async fn voice_model(self: &Arc<Self>, id: &str) -> Result<Option<VoiceModelRecord>, ApiError> {
        Ok(self.voice_models().await?.iter().find(|record| record.id == id).cloned())
    }

    /// A choice by catalog ids; a Piper model's single voice needs no voiceId. A card's id may name the voice itself.
    async fn choice_by_id(
        self: &Arc<Self>,
        model_id: &str,
        voice_id: Option<&str>,
    ) -> Result<Option<Choice>, ApiError> {
        let (card, named) = card_of(model_id);
        let voice_id = voice_id.or(named.map(|_| model_id));
        let Some(record) = self.voice_model(card).await? else {
            return Ok(None);
        };
        Ok(choice_in(&record, |voice| voice_id == Some(format!("{}/{}", record.id, voice.name).as_str())))
    }

    /// What a stored choice resolves to. New values are catalog ids; the older pair {model, voice} — written when
    /// the choice was names, and the env's TTS_OWN_MODEL/VOICE — resolves against the catalog by file, then by the
    /// voice's full or short name, so a choice made before keeps speaking.
    async fn resolve_choice(self: &Arc<Self>, value: &Value, restoring: bool) -> Result<Option<Choice>, ApiError> {
        if !value.is_object() {
            return Ok(None);
        }
        if let Some(own) = own_id(value.get("modelId")) {
            // At start the route comes at once and the voice's server in the background: the gateway does not wait
            // for a model.
            return Ok(if restoring { self.restored_own(&own) } else { None });
        }
        let models = self.voice_models().await?;
        Ok(choice_among(&models, value))
    }

    /// An own voice the settings keep, from the voice lab: its route at once, its server in the background.
    fn restored_own(&self, own: &str) -> Option<Choice> {
        let found = self.links.own_voices.as_ref()?.restore(own)?;
        Some(Choice {
            model_id: format!("{OWN_PREFIX}{own}"),
            voice_id: format!("{OWN_PREFIX}{own}"),
            engine: found.engine,
            voice: own.to_string(),
            route: Some(found.route),
        })
    }

    /// The stored choice (`{modelId, voiceId}`, or the older `{model, voice}`) as the catalog in the database and the
    /// voice lab name it, at once: what speech's voice restores when the gateway is built (speech's VoiceCatalog,
    /// src/links), before the shop's start has read the registry. None: no such voice.
    pub fn stored_voice(&self, stored: &Map<String, Value>) -> Option<(ChosenVoice, Option<OwnRoute>)> {
        let value = Value::Object(stored.clone());
        let choice = match own_id(value.get("modelId")) {
            Some(own) => self.restored_own(&own)?,
            None => choice_among(&self.catalog.list_voice_models().ok()?, &value)?,
        };
        let chosen = ChosenVoice {
            model_id: choice.model_id,
            voice_id: choice.voice_id,
            engine: choice.engine,
            voice: choice.voice,
        };
        Some((chosen, choice.route))
    }

    /// A voice server of ours is set up here: without one no voice of ours is chosen (`choose`).
    pub fn has_own_speech(&self) -> bool {
        self.links.voice.as_ref().is_some_and(|voice| voice.has_own_speech())
    }

    fn chosen_provider(&self) -> TtsProvider {
        self.links.voice.as_ref().map_or(self.env_provider, |voice| voice.chosen_provider())
    }

    /// Whose voice speaks. Without the voice linked in nothing of ours speaks: the configured provider is all there is.
    fn whose(&self, yandex_allowed: bool) -> Whose {
        match &self.links.voice {
            Some(voice) => voice.whose(yandex_allowed),
            None if self.env_provider == TtsProvider::Yandex && yandex_allowed => Whose::Yandex,
            None => Whose::Own,
        }
    }

    /// The station's mode: the panel's last switch (the mode keeps it in the `gateway_mode` setting), or the env's.
    fn mode(&self) -> PanelMode {
        self.settings.get(&MODE, None).map_or(self.env_mode, |stored| stored.mode)
    }

    /// «Свой» is the gateway with Yandex forbidden.
    fn yandex_allowed(&self) -> bool {
        self.mode() != PanelMode::Own
    }
}

/// What a stored value names among the catalog's voices: catalog ids, or the older pair {model, voice} by file, then
/// by the voice's full or short name. An own voice is not the catalog's.
fn choice_among(models: &[VoiceModelRecord], value: &Value) -> Option<Choice> {
    if let Some(model_id) = value.get("modelId").and_then(Value::as_str) {
        let voice_id = value.get("voiceId").and_then(Value::as_str);
        let record = models.iter().find(|record| record.id == model_id)?;
        return choice_in(record, |voice| voice_id == Some(format!("{}/{}", record.id, voice.name).as_str()));
    }
    let (Some(model), Some(wanted)) =
        (value.get("model").and_then(Value::as_str), value.get("voice").and_then(Value::as_str))
    else {
        return None;
    };
    let engine = if [SILERO, POKKA, GIGAEDGE, SUPERTONIC].contains(&model) { model } else { PIPER };
    let of_engine: Vec<&VoiceModelRecord> = models.iter().filter(|record| record.engine == engine).collect();
    let file = format!("{wanted}.onnx");
    let record = of_engine
        .iter()
        .find(|record| record.file.as_deref() == Some(file.as_str()))
        .or_else(|| of_engine.iter().find(|record| record.voices.iter().any(|voice| voice.name == wanted)))
        .or_else(|| {
            of_engine.iter().find(|record| record.voices.iter().any(|voice| voice.short.as_deref() == Some(wanted)))
        })?;
    choice_in(record, |voice| voice.name == wanted || voice.short.as_deref() == Some(wanted))
}

/// A card's id and the voice named in it: `pokka-mini/ru` is the card `pokka-mini` and its voice `ru`.
fn card_of(id: &str) -> (&str, Option<&str>) {
    match id.split_once('/') {
        Some((card, voice)) if !id.starts_with(OWN_PREFIX) => (card, Some(voice)),
        _ => (id, None),
    }
}

/// A choice of a model's voice: the one `wanted` picks, or its first.
fn choice_in(record: &VoiceModelRecord, wanted: impl Fn(&VoiceEntry) -> bool) -> Option<Choice> {
    let voice = record.voices.iter().find(|voice| wanted(voice)).or(record.voices.first())?;
    Some(Choice {
        model_id: record.id.clone(),
        voice_id: format!("{}/{}", record.id, voice.name),
        engine: record.engine.clone(),
        voice: voice.name.clone(),
        route: None,
    })
}

/// The run script's file after the choice — for a server that answers and cannot load a model over HTTP. One that
/// can keeps the file itself, with models that have loaded; about one that is down nothing is guessed: a model that
/// never loaded must not become what the Mac starts with.
async fn sync_asr_file(servers: &ModelServers, model: &str) {
    let Some(status) = servers.asr_status(HEALTH).await else {
        return;
    };
    if status.can("load") {
        return;
    }
    match servers.sync_asr(model) {
        Ok(true) => tracing::info!("asr: {model} noted for the run script"),
        Ok(false) => {}
        Err(error) => tracing::warn!("asr: the chosen model is not noted for the run script: {error}"),
    }
}

/// Whether the voice server loaded a model: Silero by its file; Piper by its file's stem when the server names them
/// (`piperFiles`) — speakers repeat across qualities (amy low and medium) — by the short name otherwise.
fn is_loaded(record: &VoiceModelRecord, loaded: Option<&TtsLoaded>) -> bool {
    let Some(loaded) = loaded else {
        return false;
    };
    if record.engine == SILERO {
        return matches!((&loaded.silero_file, &record.file), (Some(loaded), Some(file)) if loaded == file);
    }
    if record.engine != PIPER {
        return loaded.others.contains(&record.engine);
    }
    let stem = record.file.as_deref().map(|file| file.strip_suffix(".onnx").unwrap_or(file));
    if let Some(files) = &loaded.piper_files {
        return stem.is_some_and(|stem| !stem.is_empty() && files.iter().any(|file| file == stem));
    }
    let short = record.voices.first().map(|voice| voice.short.as_deref().unwrap_or(&voice.name)).unwrap_or("");
    loaded.piper.iter().any(|name| name == short)
}

/// A voice of a model with several: the model's title, then the voice's name — «Pokka Mini, женский, английский (США)»,
/// «Silero v5.6, Ксения». A person's name keeps its capital.
pub(crate) fn of_several(title: &str, voice: &str) -> String {
    let title = title_alone(title);
    if SILERO_VOICES.iter().any(|(_, name, _)| shown(name) == voice) {
        return format!("{title}, {voice}");
    }
    let mut letters = voice.chars();
    let first: String = letters.next().map(|first| first.to_lowercase().collect()).unwrap_or_default();
    format!("{title}, {first}{}", letters.as_str())
}

/// A catalog title without what it adds about the model: «Silero v5 — звук лучше» is «Silero v5».
fn title_alone(title: &str) -> &str {
    title.split(" — ").next().unwrap_or(title)
}

/// A chosen voice as people name it, told to the hub of this computer (`ModelsService::voice_called`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceCalled {
    /// Its model's title; a voice made here goes by its own name.
    pub title: String,
    /// The voice's own name, where the model has several.
    pub name: Option<String>,
}

/// The voices advised for a household's language, by their cards: its default one, the ones one tap away on the first
/// phrase, the catalog's own of that language that are here or light, and two more of the open registry's.
fn advised_voices(
    language: &str,
    models: &[VoiceModelRecord],
    here: impl Fn(&VoiceModelRecord) -> bool,
) -> Vec<String> {
    let pokka = Kit::Pokka.runs_here();
    let mut ids: Vec<String> = vec![default_voice_where(language, pokka).0.to_string()];
    ids.extend(super::variants::chips_of(language, pokka).iter().map(|(id, ..)| id.to_string()));
    let speaks = |record: &&VoiceModelRecord| {
        record.locale.as_deref().and_then(|locale| locale.split('_').next()) == Some(language)
    };
    let builtin = models.iter().filter(speaks).filter(|record| record.source == "builtin");
    ids.extend(builtin.filter(|record| here(record) || record.engine == PIPER).map(|record| record.id.clone()));
    let open = |record: &&VoiceModelRecord| record.source == "registry" && record.quality.as_deref() == Some("medium");
    let more: Vec<String> = models.iter().filter(speaks).filter(open).map(|record| record.id.clone()).collect();
    ids.extend(more.into_iter().filter(|id| !ids.contains(id)).take(2).collect::<Vec<_>>());
    ids
}

/// The registry's order: our languages first, English next, the world alphabetically after.
fn rank(record: &VoiceModelRecord) -> u8 {
    match record.locale.as_deref().and_then(|locale| locale.split('_').next()) {
        Some("ru") => 0,
        Some("en") => 1,
        _ => 2,
    }
}

/// Titles in a reader's order, as localeCompare puts them: letters before case.
fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| b.cmp(a))
}

/// `6 ноября`: a date as toLocaleDateString('ru-RU', {day: 'numeric', month: 'long'}) writes it, in local time.
fn day_and_month(iso: &str) -> String {
    let months = [
        crate::tr!(services::january),
        crate::tr!(services::february),
        crate::tr!(services::march),
        crate::tr!(services::april),
        crate::tr!(services::may),
        crate::tr!(services::june),
        crate::tr!(services::july),
        crate::tr!(services::august),
        crate::tr!(services::september),
        crate::tr!(services::october),
        crate::tr!(services::november),
        crate::tr!(services::december),
    ];
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(at) => {
            let local = at.with_timezone(&chrono::Local);
            format!("{} {}", local.day(), months[local.month0() as usize])
        }
        Err(_) => "Invalid Date".into(),
    }
}

/// A file of the registry's tree listing.
#[derive(Debug, Deserialize)]
struct RegistryFile {
    path: String,
    #[serde(default)]
    size: Option<f64>,
}

/// The next page of a `Link: <…>; rel="next"` header.
fn next_page(link: &str) -> Option<String> {
    if !link.contains(r#"rel="next""#) {
        return None;
    }
    let first = link.split(';').next().unwrap_or_default();
    let mut chars = first.chars();
    chars.next();
    chars.next_back();
    Some(chars.as_str().to_string())
}

/// encodeURIComponent: everything but letters, digits and `-_.!~*'()` as %XX of its UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A registry file as a catalog row: <lang>/<lang>_<LOC>/<name>/<quality>/<lang>_<LOC>-<name>-<quality>.onnx.
fn registry_record(
    file: &RegistryFile,
    seen: &mut HashSet<String>,
    builtin_files: &HashSet<String>,
) -> Option<VoiceModelRecord> {
    if !file.path.ends_with(".onnx") {
        return None;
    }
    let parts: Vec<&str> = file.path.split('/').collect();
    let [lang, locale, name, quality, filename] = parts[..] else {
        return None;
    };
    let id = format!("piper-{locale}-{name}-{quality}");
    if !safe_name(&id) || !safe_name(filename) || name.is_empty() {
        return None;
    }
    if seen.contains(filename) || builtin_files.contains(filename) {
        return None;
    }
    seen.insert(filename.to_string());
    let mut title = String::new();
    let mut letters = name.chars();
    if let Some(first) = letters.next() {
        title.extend(first.to_uppercase());
        title.push_str(letters.as_str());
    }
    let quality_title = match quality {
        "high" => crate::tr!(services::high),
        "medium" => crate::tr!(services::medium),
        _ => crate::tr!(services::light),
    };
    Some(VoiceModelRecord {
        id,
        engine: PIPER.into(),
        title: format!("{title} · {lang}"),
        description: crate::tr!(services::quality_quality_locale, quality = quality_title, locale = locale),
        badge: None,
        // The registry lists no licences: each voice has its own (CC0, CC BY, CC BY-NC-SA, unknown) in its MODEL_CARD.
        license: Some(crate::tr!(services::license_is_in)),
        locale: Some(locale.into()),
        quality: Some(quality.into()),
        size: file
            .size
            .filter(|size| *size != 0.0)
            .map(|size| crate::tr!(services::size_mb, size = (size / 1_048_576.0).round().max(1.0))),
        url: Some(format!(
            "https://huggingface.co/rhasspy/piper-voices/resolve/main/{}",
            parts.iter().map(|part| encode_uri_component(part)).collect::<Vec<_>>().join("/")
        )),
        file: Some(filename.into()),
        source: "registry".into(),
        voices: vec![VoiceEntry {
            name: filename.strip_suffix(".onnx").unwrap_or(filename).into(),
            short: Some(name.into()),
        }],
    })
}

/// The showcase entry as catalog data: the Silero generations keep five voices, a Piper file is one voice.
fn showcase_voice_model(entry: &ShowcaseTts) -> VoiceModelRecord {
    let voices = if !entry.voices.is_empty() {
        entry.voices.iter().map(|voice| voice.entry.clone()).collect()
    } else if entry.engine == SILERO {
        let entry = |(name, short, _): &(&str, &str, Sex)| VoiceEntry {
            name: name.to_string(),
            short: Some(short.to_string()),
        };
        SILERO_VOICES.iter().map(entry).collect()
    } else {
        let file = entry.file.as_deref().unwrap_or_default();
        vec![VoiceEntry { name: file.strip_suffix(".onnx").unwrap_or(file).into(), short: entry.voice.clone() }]
    };
    VoiceModelRecord {
        id: entry.id.clone(),
        engine: entry.engine.clone(),
        title: entry.title.clone(),
        description: entry.description.clone(),
        badge: entry.badge.clone(),
        license: entry.license.clone(),
        locale: entry.locale.clone(),
        quality: entry.quality.clone(),
        size: entry.size.clone(),
        url: entry.url.clone(),
        file: entry.file.clone(),
        source: "builtin".into(),
        voices,
    }
}

/// A catalog card's words in the reader's language. The showcase writes them in Russian and their English is in
/// locales/en/models.json; a text no catalog knows (an open-registry voice's) goes out as it is.
fn shown(text: &str) -> String {
    crate::locale::text::translate_str(text)
}

/// Alice's own voice: not a catalog row — the provider flips to Yandex and the station answers itself.
fn yandex_card(active: bool) -> TtsCard {
    TtsCard {
        id: "yandex".into(),
        engine: "yandex".into(),
        group: None,
        source: None,
        own: None,
        title: crate::tr!(models::speaker_s_own),
        description: crate::tr!(models::answers_in_speaker),
        badge: Some(crate::tr!(models::as_before)),
        license: None,
        locale: None,
        quality: None,
        size: None,
        url: None,
        file: None,
        voice: None,
        voices: Vec::new(),
        installed: true,
        loaded: true,
        active,
        downloadable: false,
        recommended: false,
        state: CardState::Ready,
        progress: None,
        reason: None,
        needs: None,
    }
}

/// A catalog voice's state: its file here, downloading, or to download (Silero's by hand).
fn file_state(
    record: &VoiceModelRecord,
    installed: bool,
    downloadable: bool,
    downloads: &[DownloadState],
) -> (CardState, Option<u32>, Option<String>, Option<VoiceNeeds>) {
    if installed {
        return (CardState::Ready, None, None, None);
    }
    if let Some(download) =
        downloads.iter().find(|download| download.id == record.id && download.state == DownloadPhase::Downloading)
    {
        let percent = (download.bytes * 100).checked_div(download.total).map(|percent| percent.min(100) as u32);
        return (CardState::Installing, percent.or(Some(0)), None, Some(file_needs(record)));
    }
    let reason = (!downloadable).then(by_hand);
    (CardState::Needs, None, reason, Some(file_needs(record)))
}

/// The 409 of a voice whose model or file is not here: what it needs in the error's `errors`.
fn needed(needs: &VoiceNeeds, installing: bool) -> ApiError {
    let message = match (needs.kind, installing) {
        (_, true) => crate::tr!(services::title_is_still, title = needs.title),
        ("engine", _) => crate::tr!(services::voice_needs_title, title = needs.title),
        _ => crate::tr!(services::voice_title_is, title = needs.title),
    };
    ApiError {
        status: axum::http::StatusCode::CONFLICT,
        message,
        errors: Some(json!({ "state": if installing { "installing" } else { "needs" }, "needs": needs })),
    }
}

fn pending_view(pending: &VoicePending, progress: Option<u32>) -> PendingView {
    // Tight memory is said from its numbers, in the language of whoever reads now — not in the words of the moment it
    // was found (clean-path check 19.11).
    let memory = pending.memory.filter(|_| pending.state == "tight");
    PendingView {
        model_id: pending.model_id.clone(),
        voice_id: pending.voice_id.clone(),
        wait_for: pending.wait_for.clone(),
        state: pending.state.clone(),
        progress,
        detail: None,
        reason: memory.as_ref().map(crate::voice_lab::memory_policy::words).or_else(|| pending.reason.clone()),
        memory,
        since: pending.since.clone(),
    }
}

/// An own voice's state by its engine's: installed, installing, to install, or not here at all; another engine that
/// is here is offered as a reimprint.
fn engine_state(
    voice: &OwnVoiceCard,
    engines: &[EngineState],
    job: Option<&LabJob>,
) -> (CardState, Option<u32>, Option<String>, Option<VoiceNeeds>) {
    let Some(engine) = engines.iter().find(|engine| engine.id == voice.engine) else {
        // Nothing known of the engines (a test without them): as the card's own word.
        return if voice.ready { (CardState::Ready, None, None, None) } else { (CardState::Needs, None, None, None) };
    };
    let alternatives = || {
        engines
            .iter()
            .filter(|other| voice.reimprint && other.id != engine.id && other.status == "ready")
            .map(|other| Alternative { kind: "reimprint", engine: other.id.clone() })
            .collect()
    };
    match engine.status.as_str() {
        "ready" => (CardState::Ready, None, None, None),
        "installing" => {
            let percent = job.filter(|job| job.running && job.kind == "install").map(|job| job.percent);
            (CardState::Installing, percent, None, Some(engine_needs(engine, alternatives())))
        }
        "unsupported" => (CardState::Unsupported, None, engine.reason.clone(), None),
        _ => (CardState::Needs, None, None, Some(engine_needs(engine, alternatives()))),
    }
}

/// The own voices as their list shows them: a character's voices side by side, the advised model's first, whatever order
/// their packages laid them out in; the owner's own as they were made.
fn advised_first(voices: &[OwnVoiceCard]) -> Vec<&OwnVoiceCard> {
    let place = |voice: &OwnVoiceCard| {
        let theirs = |other: &OwnVoiceCard| other.origin == voice.origin && other.name == voice.name;
        let of_package = voice.origin.as_deref() == Some("package");
        let first = voices.iter().position(|other| if of_package { theirs(other) } else { other.id == voice.id });
        let model = EngineId::parse(&voice.engine).and_then(|id| ENGINE_IDS.iter().position(|engine| *engine == id));
        (first, model.unwrap_or(ENGINE_IDS.len()))
    };
    let mut listed: Vec<&OwnVoiceCard> = voices.iter().collect();
    listed.sort_by_key(|voice| place(voice));
    listed
}

/// Speech's `VoiceCatalog` over the shop (it was in links/voice.rs; both are the voice floor's now): a stored choice resolves against the catalog in the database and the voice
/// lab's own voices (an own voice's server starts in the background). The shop's own start resolves it again once
/// it has read the registry.
impl crate::speech::voice_service::VoiceCatalog for ModelsService {
    fn resolve_stored(
        &self,
        stored: &serde_json::Map<String, serde_json::Value>,
    ) -> Option<crate::speech::voice_service::VoiceChoice> {
        let (chosen, route) = self.stored_voice(stored)?;
        Some(crate::speech::voice_service::VoiceChoice {
            model_id: chosen.model_id,
            voice_id: chosen.voice_id,
            engine: chosen.engine,
            voice: chosen.voice,
            // An own voice's route: speech's SpeechRoute inside the shop's `OwnRoute`; anything else is no route.
            route: route.and_then(|route| route.downcast::<crate::speech::tts::own_speech::SpeechRoute>().ok()),
        })
    }
}

#[cfg(test)]
mod default_voices_tests {
    use super::{
        default_voice_card, default_voice_for, default_voice_where, of_several, DEFAULT_VOICES, FALLBACK_VOICE,
        RUSSIAN_ELSEWHERE,
    };

    /// The app's 14 languages (crates/duowave-base/src/locale): each has its default voice.
    const LANGUAGES: [&str; 14] = ["ru", "en", "uk", "de", "es", "fr", "pt", "bn", "hi", "id", "tl", "tr", "ur", "vi"];

    #[test]
    fn every_language_of_the_app_has_a_voice_and_one_without_its_own_speaks_with_alba() {
        assert_eq!(DEFAULT_VOICES.len(), LANGUAGES.len());
        for language in LANGUAGES {
            let (model_id, voice) = default_voice_for(language);
            assert!(DEFAULT_VOICES.iter().any(|(code, ..)| *code == language), "{language}");
            assert!(crate::models::model_files::safe_name(model_id), "{model_id}");
            // Russian's and English's are the showcase's Pokka, or Irina and Alba where Pokka has no build.
            if matches!(language, "ru" | "en") {
                continue;
            }
            // A registry card's id is its file's name with «piper-» before it.
            assert_eq!(model_id, format!("piper-{voice}"), "{language}");
            let quality = if language == "uk" { "-high" } else { "-medium" };
            assert!(voice.ends_with(quality), "{language}: {voice}");
        }
        assert_eq!(default_voice_where("ru", true), ("pokka-mini", "ru-f"));
        assert_eq!(default_voice_where("ru", false), RUSSIAN_ELSEWHERE);
        assert_eq!(default_voice_where("en", true), ("pokka-mini", "en-us-f"));
        assert_eq!(default_voice_where("en", false), FALLBACK_VOICE);
        assert_eq!(
            default_voice_card(default_voice_where("en", true)),
            "pokka-mini/en-us-f",
            "never its Russian voice"
        );
        assert_eq!(default_voice_card(default_voice_where("en", false)), "piper-en_GB-alba-medium");
        assert_eq!(of_several("Pokka Mini", "Женский, английский (США)"), "Pokka Mini, женский, английский (США)");
        assert_eq!(of_several("Silero v4 — пять голосов", "Ксения"), "Silero v4, Ксения", "a person's name");
        assert_eq!(default_voice_for("uk"), ("piper-uk_UA-tetiana-high", "uk_UA-tetiana-high"));
        assert_eq!(default_voice_for("tl"), FALLBACK_VOICE, "no Filipino voice: Alba");
        assert_eq!(default_voice_for("ja"), FALLBACK_VOICE);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_own_voice_offers_a_retake_for_every_other_model_here_and_says_why_when_it_cannot() {
        let voice = |id: &str, name: &str, engine: &str, reimprint: bool, origin: Option<&str>| OwnVoiceCard {
            id: id.into(),
            name: name.into(),
            engine: engine.into(),
            engine_title: engine.into(),
            engine_license: String::new(),
            created_at: "2026-11-19T10:00:00.000Z".into(),
            ref_seconds: Some(60.0),
            samples: 3,
            ready: true,
            serving: true,
            reimprint,
            origin: origin.map(str::to_string),
        };
        let engine = |id: &str, status: &str| EngineState {
            id: id.into(),
            title: id.to_uppercase(),
            status: status.into(),
            reason: None,
            download_mb: 0,
            disk_mb: 0,
        };
        let engines = [engine("f5", "ready"), engine("cosyvoice3", "ready"), engine("omnivoice", "missing")];
        let mine = voice("v1", "Мой", "f5", true, None);
        let (retake, none) = retakes(&mine, std::slice::from_ref(&mine), &engines);
        assert_eq!(
            retake.iter().map(|r| r.engine.as_str()).collect::<Vec<_>>(),
            ["cosyvoice3"],
            "only another ready model"
        );
        assert!(none.is_none());
        // A twin of the same name already made with that model: nothing more to offer.
        let twin = voice("v2", "Мой", "cosyvoice3", true, None);
        let (retake, _) = retakes(&mine, &[mine.clone(), twin], &engines);
        assert!(retake.is_empty());
        // Nothing kept to imprint from: said why.
        let bare = voice("v3", "Старый", "f5", false, None);
        let (retake, none) = retakes(&bare, std::slice::from_ref(&bare), &engines);
        assert!(retake.is_empty() && none.is_some_and(|why| why.contains("COSYVOICE3")));
        // A character's voice is the character's: no retake offered.
        let character = voice("c-p-x-f5", "Лена", "f5", true, Some("package"));
        assert_eq!(retakes(&character, std::slice::from_ref(&character), &engines), (Vec::new(), None));

        // The list: a character's voices side by side, the advised model's first; the owner's own as they were made.
        let of = |id: &str, name: &str, engine: &str| voice(id, name, engine, false, Some("package"));
        let made = [
            of("r1", "Рик", "cosyvoice3"),
            voice("m1", "Мой", "omnivoice", false, None),
            of("l1", "Лена", "omnivoice"),
            of("r2", "Рик", "omnivoice"),
            voice("m2", "Мой", "voxtream3", false, None),
            of("r3", "Рик", "voxtream3"),
        ];
        let listed: Vec<&str> = advised_first(&made).into_iter().map(|voice| voice.id.as_str()).collect();
        assert_eq!(listed, ["r3", "r2", "r1", "m1", "l1", "m2"]);
    }

    use super::*;
    use std::path::{Path, PathBuf};

    use axum::extract::State;
    use axum::http::header;
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use axum::Router;
    use tokio::sync::broadcast;

    use crate::config::Env;
    use crate::core::identity::PrincipalKind;
    use crate::models::model_files::UPLOAD_DEADLINE;
    use crate::models::model_servers::{Finished, Launcher, RunError};

    #[test]
    fn the_advised_recognition_models_are_the_ones_that_know_the_household_s_language() {
        let advised_ids = |on_computer: bool, language: Option<&str>| -> Vec<String> {
            SHOWCASE
                .asr
                .iter()
                .map(|entry| AsrModelRecord {
                    id: entry.id.clone(),
                    model: entry.model.clone(),
                    title: entry.title.clone(),
                    description: String::new(),
                    badge: None,
                    license: None,
                    source: None,
                })
                .filter(|card| advised(card, on_computer, language))
                .map(|card| card.id)
                .collect()
        };
        // A recognition server runs GigaAM v4: it takes v3's place.
        assert_eq!(advised_ids(false, None), ["gigaam-v4", "gigaam-v4-ctc", "gigaam-multilingual-v2"]);
        // This computer runs v4 RNNT (a GGUF): it takes the RNNT v3s' place. v4 CTC has no GGUF: the CTC v3s stay, and
        // a model it cannot run is never advised.
        let gigaam = ["gigaam-v4", "gigaam-v3-e2e-ctc", "gigaam-v3-ctc"];
        assert_eq!(advised_ids(true, None), gigaam);
        assert_eq!(advised_ids(true, Some("ru")), gigaam);
        // v4 knows English too: offered beside English's own model.
        assert_eq!(advised_ids(true, Some("en")), ["gigaam-v4", "parakeet-v3"]);
        assert_eq!(advised_ids(true, Some("ja")), ["whisper-large-v3-turbo"]);
    }

    /// A model of several files: each at a place of its own inside its card's folder, from a fixed commit.
    #[test]
    fn the_files_beside_a_model_are_safe_and_pinned() {
        for id in ["pokka-mini", "gigaedge", "supertonic-3"] {
            let beside = beside_of(id);
            assert!(!beside.is_empty(), "{id}");
            for (path, url) in &beside {
                assert!(path.split('/').all(safe_name), "{id}: {path}");
                let commit = url.split("/resolve/").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or_default();
                assert!(commit.len() == 40 && url.starts_with("https://huggingface.co/"), "{id}: {url}");
            }
            let mut paths: Vec<&String> = beside.iter().map(|(path, _)| path).collect();
            paths.sort();
            paths.dedup();
            assert_eq!(paths.len(), beside.len(), "{id}: every file once");
        }
        assert!(beside_of("piper-denis").is_empty());
    }

    #[test]
    fn a_successor_is_a_model_of_the_showcase() {
        for entry in &SHOWCASE.tts {
            if let Some(successor) = &entry.successor {
                assert!(SHOWCASE.tts.iter().any(|other| &other.id == successor && other.engine == entry.engine));
                assert_ne!(successor, &entry.id);
            }
        }
        for entry in &SHOWCASE.asr {
            if let Some(successor) = &entry.successor {
                assert!(SHOWCASE.asr.iter().any(|other| &other.model == successor), "{}: {successor}", entry.id);
                assert_ne!(successor, &entry.model, "{}", entry.id);
            }
        }
    }

    /// The list of voices is divided by it (duowave-home, helpers/choices): one that says nothing is found by neither word.
    #[test]
    fn every_voice_of_the_showcase_says_whose_it_sounds_like() {
        for entry in SHOWCASE.tts.iter().filter(|entry| entry.engine != "yandex") {
            let record = showcase_voice_model(entry);
            assert!(!record.voices.is_empty(), "{}", entry.id);
            for voice in &record.voices {
                assert!(voice_told(&record, &voice.name).0.is_some(), "{}/{}", entry.id, voice.name);
            }
        }
    }

    /// Every Russian word of the showcase's cards has its English (locales/en/models.json): the panel shows them as
    /// they are, in the reader's language.
    #[test]
    fn every_showcase_text_has_its_english() {
        let russian = |text: &&'static str| text.chars().any(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё'));
        let mut texts: Vec<&'static str> = Vec::new();
        for entry in &SHOWCASE.asr {
            texts.extend([entry.title.as_str(), entry.description.as_str()]);
            texts.extend([&entry.badge, &entry.license].into_iter().flatten().map(String::as_str));
        }
        for entry in &SHOWCASE.tts {
            texts.extend([entry.title.as_str(), entry.description.as_str()]);
            texts.extend([&entry.badge, &entry.license, &entry.size].into_iter().flatten().map(String::as_str));
            texts.extend(entry.voices.iter().filter_map(|voice| voice.entry.short.as_deref()));
            texts.extend(SILERO_VOICES.iter().map(|(_, name, _)| *name));
        }
        let missing: Vec<&str> = texts
            .into_iter()
            .filter(russian)
            .filter(|text| crate::locale::text::translated(text, Some("en")) == *text)
            .collect();
        assert!(missing.is_empty(), "showcase texts without English:\n{}", missing.join("\n"));
    }

    /// The voice as VoiceService decides it, without the synthesis: whose voice, which pair, what it was told.
    struct FakeVoice {
        own_speech: bool,
        state: Mutex<(TtsProvider, Option<VoicePair>)>,
        calls: Mutex<Vec<String>>,
        routes: Mutex<Vec<String>>,
    }

    impl FakeVoice {
        fn new(own_speech: bool) -> Arc<FakeVoice> {
            Arc::new(FakeVoice {
                own_speech,
                state: Mutex::new((TtsProvider::Yandex, None)),
                calls: Mutex::default(),
                routes: Mutex::default(),
            })
        }

        fn calls(&self) -> Vec<String> {
            lock(&self.calls).clone()
        }

        /// The routes it was given, as the voice lab made them (a String in these tests).
        fn take_route(&self, route: Option<OwnRoute>) {
            if let Some(route) = route.and_then(|route| route.downcast::<String>().ok()) {
                lock(&self.routes).push((*route).clone());
            }
        }
    }

    impl Voice for FakeVoice {
        fn has_own_speech(&self) -> bool {
            self.own_speech
        }

        fn chosen_provider(&self) -> TtsProvider {
            lock(&self.state).0
        }

        fn whose(&self, yandex_allowed: bool) -> Whose {
            let chosen = lock(&self.state).0;
            let provider = match chosen {
                TtsProvider::Yandex if !yandex_allowed && self.own_speech => TtsProvider::Mixed,
                TtsProvider::Yandex if !yandex_allowed => TtsProvider::None,
                other => other,
            };
            if provider == TtsProvider::Yandex {
                Whose::Yandex
            } else {
                Whose::Own
            }
        }

        fn own_choice(&self) -> Option<VoicePair> {
            lock(&self.state).1.clone()
        }

        fn use_yandex(&self) {
            lock(&self.state).0 = TtsProvider::Yandex;
            lock(&self.calls).push("yandex".into());
        }

        fn use_own(&self, own: VoicePair, ids: VoiceIds, route: Option<OwnRoute>) -> Result<(), ApiError> {
            if !self.own_speech {
                return Err(ApiError::internal("TTS_OWN_URL is not set"));
            }
            lock(&self.calls).push(format!("own {}/{} as {} {}", own.model, own.voice, ids.model_id, ids.voice_id));
            self.take_route(route);
            let mut state = lock(&self.state);
            if state.0 != TtsProvider::Own {
                state.0 = TtsProvider::Mixed;
            }
            state.1 = Some(own);
            Ok(())
        }

        fn restore(&self, provider: Option<TtsProvider>, own: Option<VoicePair>, route: Option<OwnRoute>) {
            lock(&self.calls).push(format!(
                "restore {} {}",
                provider.map_or("-", TtsProvider::as_str),
                own.as_ref().map_or("-".into(), |own| format!("{}/{}", own.model, own.voice))
            ));
            self.take_route(route);
            let mut state = lock(&self.state);
            if let Some(own) = own {
                state.1 = Some(own);
            }
            if let Some(provider) = provider {
                state.0 = provider;
            }
        }
    }

    /// The voice lab with one own voice, «Мой голос»: its server starts only with «всё равно» (memory is tight).
    /// OmniVoice is installed unless a test says otherwise; installs and imprints are noted, not run.
    #[derive(Default)]
    struct FakeLab {
        released: Mutex<usize>,
        /// OmniVoice's status; none: ready.
        omnivoice: Mutex<Option<&'static str>>,
        installs: Mutex<Vec<String>>,
        imprints: Mutex<Vec<String>>,
        /// The imprints that came out: voices from now on.
        made: Mutex<Vec<String>>,
        /// The jobs «Отменить» stopped: `kind:engine`.
        stops: Mutex<Vec<String>>,
    }

    impl FakeLab {
        fn omnivoice(&self, status: &'static str) {
            *lock(&self.omnivoice) = Some(status);
        }
    }

    impl OwnVoices for FakeLab {
        fn voices_for_cards(&self) -> BoxFuture<'_, Vec<OwnVoiceCard>> {
            Box::pin(async {
                vec![OwnVoiceCard {
                    id: "v1".into(),
                    name: "Мой голос".into(),
                    engine: "omnivoice".into(),
                    engine_title: "OmniVoice".into(),
                    engine_license: "код Apache-2.0 · веса CC BY-NC 4.0, некоммерчески".into(),
                    created_at: "2026-11-06T10:00:00.000Z".into(),
                    ref_seconds: Some(12.5),
                    samples: 1,
                    ready: lock(&self.omnivoice).is_none_or(|status| status == "ready"),
                    serving: true,
                    reimprint: true,
                    origin: None,
                }]
            })
        }

        fn prepare(&self, id: String, anyway: bool) -> BoxFuture<'_, Result<PreparedVoice, ApiError>> {
            Box::pin(async move {
                if id != "v1" && !lock(&self.made).contains(&id) {
                    return Err(ApiError::not_found("нет такого голоса"));
                }
                if !anyway {
                    return Err(ApiError::new(axum::http::StatusCode::PRECONDITION_REQUIRED, "ОЗУ впритык."));
                }
                Ok(PreparedVoice {
                    engine: "omnivoice".into(),
                    route: Arc::new("route to omnivoice".to_string()),
                    name: "Мой голос".into(),
                })
            })
        }

        fn restore(&self, id: &str) -> Option<RestoredVoice> {
            (id == "v1").then(|| RestoredVoice {
                engine: "omnivoice".into(),
                route: Arc::new("route to omnivoice".to_string()),
            })
        }

        fn release(&self) {
            *lock(&self.released) += 1;
        }

        fn engines(&self) -> BoxFuture<'_, Vec<EngineState>> {
            let engine = |id: &str, title: &str, status: &str, reason: Option<&str>| EngineState {
                id: id.into(),
                title: title.into(),
                status: status.into(),
                reason: reason.map(str::to_string),
                download_mb: 4_134,
                disk_mb: 5_600,
            };
            let omnivoice = lock(&self.omnivoice).unwrap_or("ready");
            let reason = (omnivoice == "unsupported").then_some("Мак на Intel: PyTorch новее 2.2 для него не выходит.");
            Box::pin(async move {
                vec![
                    engine("omnivoice", "OmniVoice", omnivoice, reason),
                    engine("cosyvoice3", "CosyVoice 3", "ready", None),
                ]
            })
        }

        fn install_engine(&self, engine: String, _actor: Option<Actor>) -> BoxFuture<'_, Result<(), ApiError>> {
            lock(&self.installs).push(engine);
            self.omnivoice("installing");
            Box::pin(async { Ok(()) })
        }

        fn imprint(
            &self,
            recipe: VoiceRecipe,
            _anyway: bool,
            _actor: Option<Actor>,
        ) -> BoxFuture<'_, Result<(), ApiError>> {
            lock(&self.imprints).push(recipe.voice);
            Box::pin(async { Ok(()) })
        }

        fn job(&self) -> Option<LabJob> {
            None
        }

        fn stop_job(&self, kind: &str, engine: &str) -> bool {
            lock(&self.stops).push(format!("{kind}:{engine}"));
            true
        }

        fn voice_engine(&self, id: &str) -> Option<String> {
            (id == "v1" || lock(&self.made).iter().any(|made| made == id)).then(|| "omnivoice".to_string())
        }

        fn voice_name(&self, id: &str) -> Option<String> {
            (id == "v1").then(|| "Мой голос".to_string())
        }
    }

    /// Nothing is started from these tests.
    struct NoLaunch;

    impl Launcher for NoLaunch {
        fn run(
            &self,
            _program: PathBuf,
            _args: Vec<String>,
            _timeout: Option<Duration>,
        ) -> BoxFuture<'static, Result<Finished, RunError>> {
            Box::pin(async { Err(RunError::Start("nothing starts in tests".into())) })
        }

        fn start_detached(
            &self,
            _program: PathBuf,
            _args: Vec<String>,
            _env: Vec<(String, String)>,
        ) -> Result<(), String> {
            Err("nothing starts in tests".into())
        }
    }

    /// The recognition server as the fake plays it: the model it serves, the one it loads (served after two
    /// looks at /health), and every load it was asked for.
    #[derive(Default)]
    struct Asr {
        model: Option<String>,
        loading: Option<String>,
        looks: u32,
        loads: Vec<String>,
        /// How many looks a load lasts beyond the first two: a test that needs it under way gives it time.
        slow: u32,
    }

    #[derive(Clone)]
    struct WorldState {
        asr: Arc<Mutex<Asr>>,
        models: PathBuf,
        base: String,
    }

    /// The world around the shop on one local server: the registry's two pages, a host of a voice's files, the
    /// recognition server, and a voice server that reads the models folder as tts-server does.
    struct World {
        root: tempfile::TempDir,
        base: String,
        asr: Arc<Mutex<Asr>>,
    }

    impl World {
        fn models(&self) -> PathBuf {
            self.root.path().join("models")
        }
    }

    fn page_one() -> Value {
        json!([
            {"type": "directory", "path": "ru", "size": 0},
            {"type": "file", "path": "ru/ru_RU/denis/medium/ru_RU-denis-medium.onnx", "size": 63_201_294},
            {"type": "file", "path": "ru/ru_RU/denis/medium/ru_RU-denis-medium.onnx.json", "size": 4886},
            {"type": "file", "path": "en/en_US/amy/medium/en_US-amy-medium.onnx", "size": 63_201_294},
            {"type": "file", "path": "de/de_DE/thorsten/high/de_DE-thorsten-high.onnx", "size": 113_895_201},
            {"type": "file", "path": "README.md", "size": 100},
        ])
    }

    fn page_two() -> Value {
        json!([
            {"type": "file", "path": "en/en_GB/alan/low/en_GB-alan-low.onnx", "size": 1000},
            {"type": "file", "path": "ru/ru_RU/irina/low/ru_RU-irina-low.onnx", "size": 28_130_000},
            {"type": "file", "path": "en/en_US/amy/medium/en_US-amy-medium.onnx", "size": 63_201_294},
            {"type": "file", "path": "x/y.onnx"},
        ])
    }

    /// What the voice server has loaded: what is in the folder, as its rescan reads it.
    fn loaded_from(models: &Path) -> Value {
        let mut silero = Value::Null;
        let (mut piper, mut files) = (Vec::new(), Vec::new());
        for folder in std::fs::read_dir(models).into_iter().flatten().flatten() {
            for file in std::fs::read_dir(folder.path()).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                if let Some(stem) = name.strip_suffix(".onnx") {
                    piper.push(stem.split('-').nth(1).unwrap_or(stem).to_string());
                    files.push(stem.to_string());
                } else if name.ends_with(".pt") {
                    silero = json!(name);
                }
            }
        }
        json!({"silero": silero, "piper": piper, "piperFiles": files})
    }

    async fn world() -> World {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("models")).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asr = Arc::new(Mutex::new(Asr { model: Some("v3_e2e_rnnt".into()), ..Default::default() }));
        let state = WorldState { asr: asr.clone(), models: root.path().join("models"), base: base.clone() };
        async fn tree(State(state): State<WorldState>) -> axum::response::Response {
            ([(header::LINK, format!("<{}/tree2>; rel=\"next\"", state.base))], axum::Json(page_one())).into_response()
        }
        async fn voice_file(
            State(state): State<WorldState>,
            axum::extract::Path(name): axum::extract::Path<String>,
        ) -> axum::response::Response {
            // A slow line, while the test says so.
            while state.models.with_file_name("slow").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            if name.ends_with(".onnx.json") {
                return axum::Json(json!({"audio": {"sample_rate": 22050}})).into_response();
            }
            if name.ends_with(".onnx") || name.ends_with(".pt") {
                return Bytes::from(vec![7u8; 64 * 1024]).into_response();
            }
            axum::http::StatusCode::NOT_FOUND.into_response()
        }
        async fn asr_health(State(state): State<WorldState>) -> axum::Json<Value> {
            let mut asr = lock(&state.asr);
            if asr.loading.is_some() {
                asr.looks += 1;
                if asr.looks > 2 + asr.slow {
                    asr.model = asr.loading.take();
                }
            }
            axum::Json(
                json!({"status": "ok", "model": asr.model, "loading": asr.loading, "error": null, "features": ["load"]}),
            )
        }
        async fn asr_load(
            State(state): State<WorldState>,
            axum::Json(body): axum::Json<Value>,
        ) -> axum::response::Response {
            let model = body["model"].as_str().unwrap_or_default().to_string();
            let mut asr = lock(&state.asr);
            asr.loads.push(model.clone());
            asr.loading = Some(model.clone());
            asr.looks = 0;
            (axum::http::StatusCode::ACCEPTED, axum::Json(json!({"status": "loading", "model": model}))).into_response()
        }
        async fn tts_health(State(state): State<WorldState>) -> axum::Json<Value> {
            axum::Json(json!({"status": "ok", "loaded": loaded_from(&state.models), "features": ["rescan"]}))
        }
        let router = Router::new()
            .route("/tree", get(tree))
            .route("/tree2", get(|| async { axum::Json(page_two()) }))
            .route("/voices/{name}", get(voice_file))
            .route("/asr/health", get(asr_health))
            .route("/asr/v1/models/load", post(asr_load))
            .route("/tts/health", get(tts_health))
            .route("/tts/v1/models/rescan", post(tts_health))
            .with_state(state);
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        World { root, base, asr }
    }

    struct Shop {
        shop: Arc<ModelsService>,
        events: broadcast::Receiver<Arc<GatewayEvent>>,
        db: Arc<Db>,
    }

    impl Shop {
        /// The names of the events so far.
        fn events(&mut self) -> Vec<&'static str> {
            let mut names = Vec::new();
            while let Ok(event) = self.events.try_recv() {
                names.push(event.name());
            }
            names
        }
    }

    struct Setup<'a> {
        voice: Option<Arc<FakeVoice>>,
        lab: Option<Arc<FakeLab>>,
        tts: bool,
        env: &'a [(&'a str, &'a str)],
        db: Option<Arc<Db>>,
        hearing: Option<Arc<LocalAsr>>,
    }

    impl Default for Setup<'_> {
        fn default() -> Self {
            Setup { voice: Some(FakeVoice::new(true)), lab: None, tts: false, env: &[], db: None, hearing: None }
        }
    }

    fn open_shop(world: &World, setup: Setup<'_>) -> Shop {
        let mut config = Config::for_tests(&Env::from_pairs(setup.env.iter().copied()));
        config.models.piper_registry = format!("{}/tree", world.base);
        let db = setup.db.unwrap_or_else(|| Arc::new(Db::memory()));
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let base = world.base.clone();
        let files = ModelFiles::with_check(world.models(), Arc::new(move |url: &str| url.starts_with(&base)));
        let tts = format!("{}/tts/v1", world.base);
        let servers = ModelServers::new(
            Some(&format!("{}/asr/v1", world.base)),
            setup.tts.then_some(tts.as_str()),
            Some(world.root.path().join("chosen-model")),
            ModelServersOptions {
                platform: Some("linux".into()),
                mac_deploy: Some(world.root.path().join("deploy")),
                launch_daemons: Some(world.root.path().join("LaunchDaemons")),
                asr_python: Some(world.root.path().join("no-python")),
                load_poll: Some(Duration::from_millis(10)),
                launcher: Some(Arc::new(NoLaunch)),
                ..Default::default()
            },
        );
        let links = ModelsLinks {
            voice: setup.voice.map(|voice| voice as Arc<dyn Voice>),
            own_voices: setup.lab.map(|lab| lab as Arc<dyn OwnVoices>),
            local_asr: setup.hearing,
            managed_tts: None,
        };
        let receiver = events.subscribe();
        let shop =
            ModelsService::with_parts(&config, db.clone(), events, settings, links, ModelsParts { files, servers });
        Shop { shop: Arc::new(shop), events: receiver, db }
    }

    /// A voice of the registry whose files the world hosts.
    fn hosted_voice(world: &World) -> VoiceModelRecord {
        VoiceModelRecord {
            id: "piper-xx_XX-test-low".into(),
            engine: PIPER.into(),
            title: "Test · xx".into(),
            description: "Лёгкое качество · xx_XX".into(),
            badge: None,
            license: None,
            locale: Some("xx_XX".into()),
            quality: Some("low".into()),
            size: Some("1 МБ".into()),
            url: Some(format!("{}/voices/xx_XX-test-low.onnx", world.base)),
            file: Some("xx_XX-test-low.onnx".into()),
            source: "registry".into(),
            voices: vec![VoiceEntry { name: "xx_XX-test-low".into(), short: Some("test".into()) }],
        }
    }

    /// A voice put on disk by hand, as the voice server finds it.
    fn put_on_disk(world: &World, id: &str, file: &str) {
        let folder = world.models().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(file), b"model").unwrap();
        if file.ends_with(".onnx") {
            std::fs::write(folder.join(format!("{file}.json")), b"{}").unwrap();
        }
    }

    /// Until the download of `id` is over: what it left in the list (None: done and gone).
    async fn settled(shop: &ModelsService, id: &str) -> Option<DownloadState> {
        for _ in 0..500 {
            let state =
                lock(&shop.downloads).iter().find(|download| download.id == id).map(|download| download.state());
            match state {
                Some(state) if state.state == DownloadPhase::Downloading || state.state == DownloadPhase::Done => {}
                other => return other,
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the download of {id} did not end");
    }

    fn ids(model_id: &str, voice_id: &str) -> VoiceIds {
        VoiceIds { model_id: model_id.into(), voice_id: voice_id.into() }
    }

    #[test]
    fn reads_the_built_in_showcase() {
        assert_eq!(SHOWCASE.asr.len(), 21);
        assert_eq!(SHOWCASE.asr.iter().filter(|card| card.recommended).count(), 7);
        assert_eq!(SHOWCASE.tts.iter().filter(|card| card.engine == SILERO).count(), 3);
    }

    #[tokio::test]
    async fn seeds_the_showcase_and_lays_the_world_over_the_catalog() {
        let world = world().await;
        let Shop { shop, .. } = open_shop(&world, Setup::default());
        shop.start().await.unwrap();
        shop.start().await.unwrap();
        let view = shop.view().await.unwrap();

        let cards: Vec<&str> = view.tts.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(
            cards,
            [
                "yandex",
                "silero",
                "silero-v5-6",
                "piper-denis",
                "piper-dmitri",
                "piper-irina",
                "piper-ruslan",
                // The registry: ours first, English next, the world after; the showcase's own files are not repeated.
                "piper-ru_RU-irina-low",
                "piper-en_GB-alan-low",
                "piper-en_US-amy-medium",
                "piper-de_DE-thorsten-high",
            ],
            "seeded twice, listed once"
        );
        // Pokka and GigaEdge speak only where their part is: a server that names it in its features.
        let part = TtsStatus { features: vec!["rescan".into(), POKKA.into()], ..TtsStatus::default() };
        for (id, with_the_part) in [("pokka-mini", true), ("gigaedge", false), ("silero-v5", false)] {
            let record = shop.voice_model(id).await.unwrap().unwrap();
            assert!(!shop.offered(&record, None), "{id}");
            assert_eq!(shop.offered(&record, Some(&part)), with_the_part, "{id}");
        }
        assert!(view.tts[0].active, "Alice speaks as the station came");
        let silero = &view.tts[1];
        assert_eq!(silero.voices.len(), 5);
        assert_eq!(silero.voice.as_deref(), Some("Айдар"));
        assert_eq!(silero.source.as_deref(), Some("builtin"));
        let denis = &view.tts[3];
        assert_eq!(
            denis.voices,
            vec![CardVoice {
                id: "piper-denis/ru_RU-denis-medium".into(),
                name: "denis".into(),
                sex: Some(Sex::Male),
                language: None,
            }]
        );
        assert!(!denis.installed && !denis.loaded && !denis.active);
        let amy = view.tts.iter().find(|card| card.id == "piper-en_US-amy-medium").unwrap();
        assert_eq!(amy.title, "Amy · en");
        assert_eq!(amy.description, "Среднее качество · en_US");
        assert_eq!(amy.size.as_deref(), Some("60 МБ"));
        assert_eq!(
            amy.url.as_deref(),
            Some("https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/amy/medium/en_US-amy-medium.onnx")
        );
        assert_eq!(
            amy.voices,
            vec![CardVoice {
                id: "piper-en_US-amy-medium/en_US-amy-medium".into(),
                name: "amy".into(),
                ..CardVoice::default()
            }]
        );
        let alan = view.tts.iter().find(|card| card.id == "piper-en_GB-alan-low").unwrap();
        assert_eq!(alan.size.as_deref(), Some("1 МБ"), "never 0 МБ");

        assert_eq!(view.asr.len(), 20, "Yandex's recognition is the mode, not a card");
        assert_eq!(view.asr[0].record.id, "gigaam-v4");
        assert!(view.asr[0].recommended);
        assert!(view.asr[3].active, "the server serves v3_e2e_rnnt");
        assert!(!view.asr.iter().find(|card| card.record.id == "whisper-tiny").unwrap().recommended);
        assert_eq!(view.asr_loaded.as_deref(), Some("v3_e2e_rnnt"));
        assert_eq!(view.tts_active, ids("yandex", ""));
        assert_eq!((view.voice, view.speaking, view.mode), (Whose::Yandex, Whose::Yandex, PanelMode::Relay));
        assert!(!view.tts_up, "no voice server of ours");
        assert!(view.can_restart, "the recognition server loads over HTTP");
        assert!(view.own_voice_server);
        assert_eq!(view.restarting, None);

        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["ttsActive"], json!({"modelId": "yandex", "voiceId": ""}));
        assert_eq!(json["asrLoaded"], "v3_e2e_rnnt");
        assert_eq!(json["restarting"], Value::Null);
        assert_eq!(json["mode"], "relay");
        assert_eq!(json["voice"], "yandex");
        assert_eq!(
            json["asr"][3],
            json!({
                "id": "gigaam-v3-e2e",
                "model": "v3_e2e_rnnt",
                "title": "GigaAM v3 e2e RNNT",
                "description": "Распознаёт русскую речь и сразу ставит знаки препинания и заглавные буквы.",
                "license": "MIT · Сбер",
                "source": "huggingface:salute-developers/GigaAM",
                // It serves, and a server runs GigaAM v4: v4 is the one advised.
                "recommended": false,
                "active": true,
                "pending": false,
            })
        );
        assert_eq!(json["tts"][0]["voices"], json!([]));
        assert!(json["tts"][0].get("source").is_none());
        assert!(json["tts"][3].get("badge").is_none(), "absent, not null: {}", json["tts"][3]);
    }

    #[tokio::test]
    async fn downloads_a_voice_whole_and_deletes_it_when_it_does_not_speak() {
        let world = world().await;
        let mut shop = open_shop(&world, Setup::default());
        shop.shop.start().await.unwrap();
        shop.shop.catalog.save_voice_models(&[hosted_voice(&world)]).unwrap();
        let id = "piper-xx_XX-test-low";

        let started = shop.shop.install_tts(id, None).await.unwrap();
        assert_eq!(started.state, DownloadPhase::Downloading);
        assert_eq!(settled(&shop.shop, id).await, None, "a finished download leaves the list");
        assert!(world.models().join(id).join("xx_XX-test-low.onnx").exists());
        assert!(world.models().join(id).join("xx_XX-test-low.onnx.json").exists());
        let card = shop.shop.view().await.unwrap().tts.into_iter().find(|card| card.id == id).unwrap();
        assert!(card.installed && card.downloadable);
        assert!(!card.loaded, "no voice server has it");
        assert!(shop.events().contains(&"model.installed"));

        shop.shop.uninstall_tts(id, None).await.unwrap();
        assert!(!world.models().join(id).exists());
        assert!(shop.events().contains(&"model.removed"));
        let again = shop.shop.uninstall_tts(id, None).await.unwrap_err();
        assert_eq!((again.status.as_u16(), again.message.as_str()), (404, "Этот голос не скачан."));

        let unknown = shop.shop.install_tts("nope", None).await.unwrap_err();
        assert_eq!((unknown.status.as_u16(), unknown.message.as_str()), (404, "нет скачиваемого голоса nope"));
        let elsewhere = shop.shop.install_tts("piper-denis", None).await.unwrap_err();
        assert_eq!(elsewhere.message, "Этот голос не скачивается отсюда: файл кладут вручную.");
    }

    #[tokio::test]
    async fn a_card_may_name_one_voice_of_a_model() {
        let world = world().await;
        let voice = FakeVoice::new(true);
        let shop = open_shop(&world, Setup { voice: Some(voice.clone()), ..Default::default() });
        shop.shop.start().await.unwrap();
        assert_eq!(shop.shop.voice_card("pokka-mini/ru"), None, "not here, and no server of ours to bring it");
        assert_eq!(shop.shop.voice_card("piper-denis").map(|(_, installed)| installed), Some(false));
        put_on_disk(&world, "pokka-mini", "model.safetensors");
        assert_eq!(shop.shop.voice_card("pokka-mini/ru"), Some(("Pokka Mini, мужской".into(), true)));
        assert_eq!(shop.shop.voice_card("pokka-mini/ru-f"), Some(("Pokka Mini, женский".into(), true)));
        assert_eq!(shop.shop.voice_card("pokka-mini"), Some(("Pokka Mini".into(), true)));
        assert_eq!(shop.shop.voice_card("pokka-mini/nobody"), None);
        assert_eq!(shop.shop.voice_card_mb("pokka-mini/ru"), Some(162));
        let called =
            |title: &str, name: Option<&str>| Some(VoiceCalled { title: title.into(), name: name.map(str::to_string) });
        shop.shop.choose(VoiceRequest::card("pokka-mini/ru"), None).await.unwrap();
        assert_eq!(shop.shop.chosen_voice().unwrap().voice_id, "pokka-mini/ru", "the man, though the woman is first");
        assert_eq!(shop.shop.voice_called(), called("Pokka Mini", Some("Мужской")));
        // One voice goes by its card's title, one of Silero's by its own name.
        put_on_disk(&world, "piper-denis", "ru_RU-denis-medium.onnx");
        shop.shop.choose(VoiceRequest::card("piper-denis"), None).await.unwrap();
        assert_eq!(shop.shop.voice_called(), called("Денис", None));
        put_on_disk(&world, "silero", "v4_ru.pt");
        shop.shop
            .choose(VoiceRequest::of(&json!({"modelId": "silero", "voiceId": "silero/baya"})), None)
            .await
            .unwrap();
        assert_eq!(shop.shop.voice_called(), called("Silero v4", Some("Бая")));
    }

    /// docs/plans/hub-and-devices.md, stage 5: the windows of the hub's panel show these voices before the catalog's rest.
    #[tokio::test]
    async fn the_voices_advised_are_of_the_households_language() {
        let world = world().await;
        let shop = open_shop(&world, Setup::default());
        shop.shop.start().await.unwrap();
        let advised = || async {
            let view = shop.shop.view().await.unwrap();
            view.tts.into_iter().filter(|card| card.recommended).map(|card| card.id).collect::<Vec<_>>()
        };
        shop.shop.settings.set(&LANGUAGE, &"ru".to_string(), None).unwrap();
        let russian = advised().await;
        for id in ["piper-denis", "piper-dmitri", "piper-irina", "piper-ruslan"] {
            assert!(russian.iter().any(|one| one == id), "{id}: {russian:?}");
        }
        assert!(!russian.iter().any(|id| id == "supertonic-3"), "Ukrainian: {russian:?}");
        shop.shop.settings.set(&LANGUAGE, &"uk".to_string(), None).unwrap();
        assert!(!advised().await.iter().any(|id| id == "piper-irina"), "none of another language");
    }

    #[tokio::test]
    async fn a_voice_chosen_before_its_file_is_here_is_downloaded_and_switched_on_by_itself() {
        let world = world().await;
        let voice = FakeVoice::new(true);
        let shop = open_shop(&world, Setup { voice: Some(voice.clone()), ..Default::default() });
        shop.shop.start().await.unwrap();
        shop.shop.catalog.save_voice_models(&[hosted_voice(&world)]).unwrap();
        let id = "piper-xx_XX-test-low";
        let refused = shop.shop.choose(VoiceRequest::card(id), None).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 409);
        assert_eq!(refused.errors.unwrap()["needs"]["downloadMb"], 1);
        let request = VoiceRequest::of(&json!({"modelId": id, "install": true}));
        let Chosen::Pending(waiting) = shop.shop.choose(request, None).await.unwrap() else { panic!("not pending") };
        assert_eq!(waiting.wait_for, PendingWait { kind: "file".into(), id: id.into() });
        // The download ends, the voice switches on, the pending one is forgotten.
        for _ in 0..200 {
            if pending(&shop).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(pending(&shop).is_none(), "{:?}", pending(&shop));
        assert_eq!(shop.shop.chosen_voice().unwrap().model_id, id);
        assert!(world.models().join(id).join("xx_XX-test-low.onnx").exists());
    }

    #[tokio::test]
    async fn the_cloud_speaks_until_the_voice_chosen_here_has_come() {
        let world = world().await;
        let shop = open_shop(&world, Setup::default());
        shop.shop.start().await.unwrap();
        shop.shop.catalog.save_voice_models(&[hosted_voice(&world)]).unwrap();
        let settings = shop.shop.settings.clone();
        let sides = || {
            let sides = ComputerSpeech::read(&settings);
            (sides.voice, sides.voice_comes)
        };
        let choose = || {
            let person = Actor { kind: PrincipalKind::User, id: "u-1".into(), name: "Someone".into() };
            let request = VoiceRequest::of(&json!({"modelId": "piper-xx_XX-test-low", "install": true}));
            shop.shop.choose(request, Some(person))
        };
        let slow = world.root.path().join("slow");
        std::fs::write(&slow, b"").unwrap();
        ComputerSpeech { voice: Side::Cloud, ..Default::default() }.write(&settings, None).unwrap();

        assert!(matches!(choose().await.unwrap(), Chosen::Pending(_)));
        assert_eq!(sides(), (Side::Cloud, true), "somebody has to speak meanwhile");
        shop.shop.cancel_pending(None).await;
        assert_eq!(sides(), (Side::Cloud, false), "called off, and the cloud goes on");

        assert!(matches!(choose().await.unwrap(), Chosen::Pending(_)));
        std::fs::remove_file(&slow).unwrap();
        for _ in 0..200 {
            if pending(&shop).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!((sides(), pending(&shop).is_none()), ((Side::Here, false), true), "it is here and speaks");
    }

    /// 28.12: a password set in the first steps restarts the gateway in the app's process while the voice comes. The
    /// old one finished the download, switched the voice on for itself and forgot it was awaited: the new one was mute.
    #[tokio::test]
    async fn a_voice_on_its_way_when_the_gateway_restarts_is_switched_on_by_the_next_one() {
        let world = world().await;
        let slow = world.root.path().join("slow");
        std::fs::write(&slow, b"").unwrap();
        let old = open_shop(&world, Setup::default());
        old.shop.start().await.unwrap();
        old.shop.catalog.save_voice_models(&[hosted_voice(&world)]).unwrap();
        let id = "piper-xx_XX-test-low";
        let request = VoiceRequest::of(&json!({"modelId": id, "install": true}));
        assert!(matches!(old.shop.choose(request, None).await.unwrap(), Chosen::Pending(_)));
        old.shop.shutdown().await;
        assert_eq!(pending(&old).unwrap().state, "waiting", "it is left to the next gateway");
        std::fs::remove_file(&slow).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(old.shop.chosen_voice().is_none() && pending(&old).is_some(), "the old one switches nothing on");

        let new = open_shop(&world, Setup { db: Some(old.db.clone()), ..Default::default() });
        new.shop.start().await.unwrap();
        for _ in 0..200 {
            if pending(&new).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(pending(&new).is_none(), "{:?}", pending(&new));
        assert_eq!(new.shop.chosen_voice().unwrap().model_id, id);
    }

    /// 28.12: a Russian home on an English Mac had the English hearing before its person saw the first step.
    #[tokio::test]
    async fn a_new_home_fetches_hearing_for_the_language_its_person_settled_and_follows_a_new_one() {
        let world = world().await;
        let db = Arc::new(Db::memory());
        // A computer with the settings of the shop: the hearing reads the settled language from them.
        let settings = SettingsService::new(db.clone(), EventBus::new());
        crate::locale::seed_first(&settings, true, Some("en-US")).unwrap();
        let mut options = crate::speech::asr::local::options(world.root.path().join("speech"), None, None, false);
        options.better = Arc::new(|| true);
        let household = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        options.household = Arc::new(move || crate::locale::settled(&household));
        let hearing = LocalAsr::new(options).unwrap();
        let shop = open_shop(&world, Setup { db: Some(db), hearing: Some(hearing.clone()), ..Default::default() }).shop;
        shop.start().await.unwrap();
        assert_eq!(hearing.status().model, None, "English is the system's guess: nothing is fetched for it");

        let model = |wanted: &'static str| {
            let hearing = hearing.clone();
            async move {
                for _ in 0..200 {
                    if hearing.status().model.as_deref() == Some(wanted) {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                false
            }
        };
        shop.settings.set(&LANGUAGE, &"ru".to_string(), None).unwrap();
        assert!(model("v4_rnnt").await, "{:?}", hearing.status());
        // The same language settled again changes nothing; another one, while nobody chose a model, brings its own.
        shop.settings.set(&LANGUAGE, &"en".to_string(), None).unwrap();
        shop.settings.forget(&crate::settings::definitions::LANGUAGE_GUESSED).unwrap();
        shop.settings.set(&LANGUAGE, &"en".to_string(), None).unwrap();
        assert!(model("parakeet-0.6b-v3").await, "{:?}", hearing.status());
        // A person's choice stays theirs in any language.
        shop.activate_asr("gigaam-v4", None).await.unwrap();
        shop.settings.set(&LANGUAGE, &"de".to_string(), None).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(hearing.status().model.as_deref(), Some("v4_rnnt"));
    }

    #[tokio::test]
    async fn a_failed_download_says_why_and_a_canceled_one_says_so() {
        let world = world().await;
        let shop = open_shop(&world, Setup::default());
        shop.shop.start().await.unwrap();
        let mut missing = hosted_voice(&world);
        missing.id = "piper-xx_XX-gone-low".into();
        missing.url = Some(format!("{}/voices/xx_XX-gone-low.bin", world.base));
        missing.file = Some("xx_XX-gone-low.onnx".into());
        shop.shop.catalog.save_voice_models(&[missing]).unwrap();
        shop.shop.install_tts("piper-xx_XX-gone-low", None).await.unwrap();
        let failed = settled(&shop.shop, "piper-xx_XX-gone-low").await.unwrap();
        assert_eq!(failed.state, DownloadPhase::Error);
        assert!(failed.error.unwrap().starts_with("HTTP 404 for"));
        assert!(!world.models().join("piper-xx_XX-gone-low").exists());

        shop.shop.catalog.save_voice_models(&[hosted_voice(&world)]).unwrap();
        *lock(&shop.shop.models) = None;
        shop.shop.install_tts("piper-xx_XX-test-low", None).await.unwrap();
        shop.shop.cancel_tts("piper-xx_XX-test-low");
        let canceled = settled(&shop.shop, "piper-xx_XX-test-low").await.unwrap();
        assert_eq!(canceled.state, DownloadPhase::Canceled);
        assert!(!world.models().join("piper-xx_XX-test-low").exists());
    }

    #[tokio::test]
    async fn chooses_our_voice_by_catalog_ids_only_once_it_is_downloaded() {
        let world = world().await;
        let voice = FakeVoice::new(true);
        let shop = open_shop(&world, Setup { voice: Some(voice.clone()), ..Default::default() });
        let shop = shop.shop;
        shop.start().await.unwrap();

        let refused = shop.activate_tts(&json!({"modelId": "piper-denis"}), None).await.unwrap_err();
        assert_eq!((refused.status.as_u16(), refused.message.as_str()), (409, by_hand().as_str()));
        assert_eq!(refused.errors.unwrap()["needs"]["kind"], "file", "what it needs, in the error's errors");
        put_on_disk(&world, "piper-denis", "ru_RU-denis-medium.onnx");
        let chosen = shop.activate_tts(&json!({"modelId": "piper-denis"}), None).await.unwrap();
        assert!(chosen.needs_restart, "no voice server has it yet");
        assert_eq!(
            voice.calls(),
            ["restore - -", "own piper/ru_RU-denis-medium as piper-denis piper-denis/ru_RU-denis-medium"]
        );
        let stored = shop.settings.get(&VOICE_CHOICE, None).map(Value::Object);
        assert_eq!(stored, Some(json!({"modelId": "piper-denis", "voiceId": "piper-denis/ru_RU-denis-medium"})));
        assert_eq!(shop.settings.get(&VOICE_PROVIDER, None).as_deref(), Some("mixed"));
        let view = shop.view().await.unwrap();
        assert_eq!(view.tts_active, ids("piper-denis", "piper-denis/ru_RU-denis-medium"));
        assert!(view.tts.iter().find(|card| card.id == "piper-denis").unwrap().active);
        assert_eq!(view.voice, Whose::Own);

        let speaking = shop.uninstall_tts("piper-denis", None).await.unwrap_err();
        assert_eq!(speaking.message, "Этот голос говорит сейчас — сначала выберите другой.");
        assert_eq!(
            shop.activate_tts(&json!({"modelId": "yandex"}), None).await.unwrap(),
            Activated { needs_restart: false }
        );
        assert_eq!(shop.settings.get(&VOICE_PROVIDER, None).as_deref(), Some("yandex"));
        assert_eq!(shop.view().await.unwrap().tts_active, ids("yandex", ""));

        // The older pair still resolves: by the voice's short name.
        shop.activate_tts(&json!({"model": "piper", "voice": "denis"}), None).await.unwrap();
        assert_eq!(shop.chosen_voice().map(|chosen| chosen.model_id), Some("piper-denis".into()));
        let unknown = shop.activate_tts(&json!({"modelId": "nope"}), None).await.unwrap_err();
        assert_eq!((unknown.status.as_u16(), unknown.message.as_str()), (404, "нет такого голоса"));
        shop.activate_tts(&json!({"modelId": "yandex"}), None).await.unwrap();
        shop.uninstall_tts("piper-denis", None).await.unwrap();
    }

    #[tokio::test]
    async fn a_voice_the_server_has_loaded_speaks_at_once() {
        let world = world().await;
        let shop = open_shop(&world, Setup { tts: true, ..Default::default() }).shop;
        shop.start().await.unwrap();
        put_on_disk(&world, "piper-dmitri", "ru_RU-dmitri-medium.onnx");
        let chosen = shop.activate_tts(&json!({"modelId": "piper-dmitri"}), None).await.unwrap();
        assert!(!chosen.needs_restart);
        let view = shop.view().await.unwrap();
        let card = view.tts.iter().find(|card| card.id == "piper-dmitri").unwrap();
        assert!(card.installed && card.loaded && card.active);
        assert!(view.tts_up);
    }

    #[tokio::test]
    async fn without_a_voice_server_of_ours_or_the_voice_itself_nothing_of_ours_is_chosen() {
        let world = world().await;
        let without_server = open_shop(&world, Setup { voice: Some(FakeVoice::new(false)), ..Default::default() }).shop;
        without_server.start().await.unwrap();
        let refused = without_server.activate_tts(&json!({"modelId": "piper-denis"}), None).await.unwrap_err();
        assert_eq!(refused.message, "Свой голосовой сервер не настроен (TTS_OWN_URL).");
        assert!(!without_server.view().await.unwrap().own_voice_server);

        let unlinked = open_shop(&world, Setup { voice: None, ..Default::default() }).shop;
        unlinked.start().await.unwrap();
        let refused = unlinked.activate_tts(&json!({"modelId": "yandex"}), None).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 503);
        let view = unlinked.view().await.unwrap();
        assert_eq!((view.voice, view.own_voice_server), (Whose::Yandex, false), "the env's provider: yandex");
    }

    #[tokio::test]
    async fn restores_the_stored_choices_at_start() {
        let world = world().await;
        let db = Arc::new(Db::memory());
        let settings = SettingsService::new(db.clone(), EventBus::new());
        let choice = stored_ids(&ids("silero-v5", "silero-v5/baya"));
        settings.set(&VOICE_CHOICE, &choice, None).unwrap();
        settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        settings.set(&ASR_MODEL, &"v3_ctc".to_string(), None).unwrap();

        let voice = FakeVoice::new(true);
        let shop =
            open_shop(&world, Setup { voice: Some(voice.clone()), db: Some(db.clone()), ..Default::default() }).shop;
        shop.start().await.unwrap();
        assert_eq!(voice.calls(), ["restore mixed silero/baya"]);
        assert_eq!(
            shop.chosen_voice(),
            Some(ChosenVoice {
                model_id: "silero-v5".into(),
                voice_id: "silero-v5/baya".into(),
                engine: "silero".into(),
                voice: "baya".into()
            })
        );
        assert_eq!(shop.chosen_asr().map(|card| card.id), Some("gigaam-v3-ctc".into()), "the model's name resolves");
        let pending =
            shop.view().await.unwrap().asr.into_iter().find(|card| card.record.id == "gigaam-v3-ctc").unwrap();
        assert!(pending.pending && !pending.active);

        // A stored «ours» without a voice server of ours cannot speak: the env's provider stays.
        let mute = FakeVoice::new(false);
        let shop = open_shop(&world, Setup { voice: Some(mute.clone()), db: Some(db), ..Default::default() }).shop;
        shop.start().await.unwrap();
        assert_eq!(mute.calls(), ["restore - silero/baya"]);

        // Nothing stored: the env's pair, when it is one of the catalog's.
        let env = [
            ("TTS_OWN_URL", "http://127.0.0.1:9/v1"),
            ("TTS_OWN_MODEL", "piper"),
            ("TTS_OWN_VOICE", "ru_RU-dmitri-medium"),
        ];
        let shop = open_shop(&world, Setup { env: &env, ..Default::default() }).shop;
        shop.start().await.unwrap();
        assert_eq!(shop.chosen_voice().map(|chosen| chosen.voice_id), Some("piper-dmitri/ru_RU-dmitri-medium".into()));
    }

    #[tokio::test]
    async fn chooses_an_own_voice_through_its_server_and_its_route() {
        let world = world().await;
        let voice = FakeVoice::new(true);
        let lab = Arc::new(FakeLab::default());
        let setup = Setup { voice: Some(voice.clone()), lab: Some(lab.clone()), ..Default::default() };
        let mut shop = open_shop(&world, setup);
        shop.shop.start().await.unwrap();
        let view = shop.shop.view().await.unwrap();
        let card = view.tts.iter().find(|card| card.id == "own:v1").unwrap();
        assert_eq!(view.tts.iter().position(|card| card.id == "own:v1"), Some(7), "right after the recommended ones");
        let json = serde_json::to_value(card).unwrap();
        assert_eq!(json["engine"], "omnivoice");
        assert_eq!(json["group"], "own");
        assert_eq!(json["badge"], "свой");
        assert_eq!(json["description"], "Ваш голос · OmniVoice · отпечаток от 6 ноября");
        assert_eq!(
            json["own"],
            json!({"id": "v1", "createdAt": "2026-11-06T10:00:00.000Z", "refSeconds": 12.5, "samples": 1, "engineTitle": "OmniVoice", "serving": true,
                   "about": "Ближе всех к голосу, отвечает медленнее. Говорит на видеокарте: Apple Silicon или NVIDIA.",
                   "recommended": false, "bestQuality": true,
                   "retake": [{"engine": "cosyvoice3", "title": "CosyVoice 3"}]}),
            "another model is here: a retake from its recordings is offered"
        );
        assert_eq!((card.installed, card.active), (true, false));

        let tight = shop.shop.activate_tts(&json!({"modelId": "own:v1"}), None).await.unwrap_err();
        assert_eq!(tight.status.as_u16(), 428, "memory is tight: the owner says «всё равно» first");
        let chosen = shop.shop.activate_tts(&json!({"modelId": "own:v1", "anyway": true}), None).await.unwrap();
        assert!(!chosen.needs_restart);
        assert_eq!(voice.calls(), ["restore - -", "own omnivoice/v1 as own:v1 own:v1"]);
        assert_eq!(lock(&voice.routes).clone(), ["route to omnivoice"], "the lab's route reaches the voice");
        let view = shop.shop.view().await.unwrap();
        assert_eq!(view.tts_active, ids("own:v1", "own:v1"));
        assert!(view.tts_up, "its own server answers");
        assert!(view.tts.iter().find(|card| card.id == "own:v1").unwrap().active);
        assert!(shop.events().contains(&"settings.changed"));

        // Choosing a catalog voice gives the own voice's memory back.
        put_on_disk(&world, "piper-denis", "ru_RU-denis-medium.onnx");
        shop.shop.activate_tts(&json!({"modelId": "piper-denis"}), None).await.unwrap();
        assert_eq!(*lock(&lab.released), 1);

        // At start the own voice comes back with its route.
        shop.shop.activate_tts(&json!({"modelId": "own:v1", "anyway": true}), None).await.unwrap();
        let restored = FakeVoice::new(true);
        let setup =
            Setup { voice: Some(restored.clone()), lab: Some(lab), db: Some(shop.db.clone()), ..Default::default() };
        open_shop(&world, setup).shop.start().await.unwrap();
        assert_eq!(restored.calls(), ["restore mixed omnivoice/v1"]);
        assert_eq!(lock(&restored.routes).clone(), ["route to omnivoice"]);
    }

    fn pending(shop: &Shop) -> Option<VoicePending> {
        SettingsService::new(shop.db.clone(), EventBus::new()).get(&VOICE_PENDING, None)
    }

    #[tokio::test]
    async fn an_own_voice_without_its_engine_says_what_it_needs_and_switches_on_once_it_is_installed() {
        let world = world().await;
        let voice = FakeVoice::new(true);
        let lab = Arc::new(FakeLab::default());
        lab.omnivoice("missing");
        let setup = Setup { voice: Some(voice.clone()), lab: Some(lab.clone()), ..Default::default() };
        let shop = open_shop(&world, setup);
        shop.shop.start().await.unwrap();
        let card = shop.shop.view().await.unwrap().tts.into_iter().find(|card| card.id == "own:v1").unwrap();
        assert_eq!(card.state, CardState::Needs);
        let needs = serde_json::to_value(card.needs.unwrap()).unwrap();
        assert_eq!(
            needs,
            json!({"kind": "engine", "id": "omnivoice", "title": "OmniVoice", "downloadMb": 4134, "diskMb": 5600,
                   "minutes": 2, "alternatives": [{"kind": "reimprint", "engine": "cosyvoice3"}]})
        );

        // Without the engine: 409 with what it needs, nothing installed.
        let refused = shop.shop.choose(VoiceRequest::of(&json!({"modelId": "own:v1"})), None).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 409);
        assert_eq!(refused.errors.as_ref().unwrap()["needs"]["kind"], "engine");
        assert_eq!(refused.errors.unwrap()["state"], "needs");
        assert!(lock(&lab.installs).is_empty() && pending(&shop).is_none());

        // «Скачать и включить»: the install starts, the choice waits.
        let request = VoiceRequest::of(&json!({"modelId": "own:v1", "install": true}));
        let Chosen::Pending(waiting) = shop.shop.choose(request, None).await.unwrap() else { panic!("not pending") };
        assert_eq!(waiting.wait_for, PendingWait { kind: "engine".into(), id: "omnivoice".into() });
        assert_eq!(lock(&lab.installs).clone(), ["omnivoice"]);
        let view = shop.shop.view().await.unwrap();
        assert_eq!(view.tts_pending.as_ref().map(|pending| pending.state.as_str()), Some("waiting"));
        assert_eq!(view.tts.iter().find(|card| card.id == "own:v1").unwrap().state, CardState::Installing);
        // Still installing: nothing yet.
        shop.shop.try_pending().await;
        assert_eq!(pending(&shop).unwrap().state, "waiting");

        // Installed: memory is tight, so it waits for «всё равно»; the owner's answer switches it on and forgets it.
        lab.omnivoice("ready");
        shop.shop.try_pending().await;
        let tight = pending(&shop).unwrap();
        assert_eq!((tight.state.as_str(), tight.reason.as_deref()), ("tight", Some("ОЗУ впритык.")));
        shop.shop.activate_tts(&json!({"modelId": "own:v1", "anyway": true}), None).await.unwrap();
        assert!(pending(&shop).is_none(), "a choice that succeeds forgets the pending one");
        assert!(shop.shop.view().await.unwrap().tts_pending.is_none());

        // Pending again, then switched on by itself once the engine is there (the owner said «всё равно» already).
        lab.omnivoice("missing");
        let request = VoiceRequest::of(&json!({"modelId": "own:v1", "install": true, "anyway": true}));
        assert!(matches!(shop.shop.choose(request, None).await.unwrap(), Chosen::Pending(_)));
        lab.omnivoice("ready");
        shop.shop.try_pending().await;
        assert!(pending(&shop).is_none());
        assert_eq!(shop.shop.chosen_voice().unwrap().model_id, "own:v1");
    }

    #[tokio::test]
    async fn another_choice_or_the_owner_forgets_a_pending_voice_and_a_failed_install_says_so() {
        let world = world().await;
        let lab = Arc::new(FakeLab::default());
        lab.omnivoice("missing");
        let shop = open_shop(&world, Setup { lab: Some(lab.clone()), ..Default::default() });
        shop.shop.start().await.unwrap();
        let wait = || VoiceRequest::of(&json!({"modelId": "own:v1", "install": true}));
        shop.shop.choose(wait(), None).await.unwrap();
        assert!(pending(&shop).is_some());
        shop.shop.activate_tts(&json!({"modelId": "yandex"}), None).await.unwrap();
        assert!(pending(&shop).is_none(), "another voice chosen");
        lab.omnivoice("missing");
        shop.shop.choose(wait(), None).await.unwrap();
        // «Отменить» (п. 68): the install the voice waits for is stopped too, not left downloading.
        assert!(shop.shop.cancel_pending(None).await);
        assert!(pending(&shop).is_none(), "the owner's «не надо»");
        assert_eq!(lock(&lab.stops).clone(), ["install:omnivoice"]);
        // The install ended without the engine: the pending voice says it failed.
        lab.omnivoice("missing");
        shop.shop.choose(wait(), None).await.unwrap();
        lab.omnivoice("missing");
        shop.shop.try_pending().await;
        let failed = pending(&shop).unwrap();
        assert_eq!((failed.state.as_str(), failed.reason.as_deref()), ("failed", Some("установка модели прервалась")));
    }

    #[tokio::test]
    async fn a_voice_whose_engine_cannot_run_here_offers_no_download_and_a_missing_file_says_what_it_needs() {
        let world = world().await;
        let lab = Arc::new(FakeLab::default());
        lab.omnivoice("unsupported");
        let shop = open_shop(&world, Setup { lab: Some(lab.clone()), ..Default::default() });
        shop.shop.start().await.unwrap();
        let card = shop.shop.view().await.unwrap().tts.into_iter().find(|card| card.id == "own:v1").unwrap();
        assert_eq!((card.state, card.needs.is_none()), (CardState::Unsupported, true));
        let request = VoiceRequest::of(&json!({"modelId": "own:v1", "install": true}));
        let refused = shop.shop.choose(request, None).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 409);
        assert!(refused.message.starts_with("Мак на Intel"));
        assert_eq!(refused.errors.unwrap()["state"], "unsupported");
        assert!(lock(&lab.installs).is_empty(), "nothing is offered to download");

        // A catalog voice not downloaded: 409 with the file it needs.
        let refused = shop.shop.choose(VoiceRequest::card("piper-denis"), None).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 409);
        let needs = &refused.errors.unwrap()["needs"];
        assert_eq!(
            (needs["kind"].as_str(), needs["id"].as_str(), needs["downloadMb"].as_u64()),
            (Some("file"), Some("piper-denis"), Some(60))
        );
        let card = shop.shop.view().await.unwrap().tts.into_iter().find(|card| card.id == "piper-denis").unwrap();
        assert_eq!(card.state, CardState::Needs);
    }

    #[tokio::test]
    async fn a_characters_voice_without_a_snapshot_is_imprinted_from_its_reference_then_switched_on() {
        let world = world().await;
        let lab = Arc::new(FakeLab::default());
        let shop = open_shop(&world, Setup { lab: Some(lab.clone()), ..Default::default() });
        shop.shop.start().await.unwrap();
        let recipe = VoiceRecipe {
            voice: "c-arthur-arthur-omnivoice".into(),
            engine: "omnivoice".into(),
            reference: "/packages/arthur/1.2.0/assets/voices/ref.wav".into(),
            text: "Чай подан, сэр.".into(),
            name: "Артур".into(),
            package: "arthur".into(),
            version: "1.2.0".into(),
            character: "arthur".into(),
        };
        // Without its recipe the voice is unknown.
        let unknown = shop.shop.choose(VoiceRequest::card("own:c-arthur-arthur-omnivoice"), None).await.unwrap_err();
        assert_eq!(unknown.status.as_u16(), 404);
        let request =
            VoiceRequest { recipe: Some(recipe), anyway: true, ..VoiceRequest::card("own:c-arthur-arthur-omnivoice") };
        let Chosen::Pending(waiting) = shop.shop.choose(request, None).await.unwrap() else { panic!("not pending") };
        assert_eq!(waiting.wait_for.kind, "imprint");
        assert_eq!(lock(&lab.imprints).clone(), ["c-arthur-arthur-omnivoice"]);
        // Not there yet and no job running: the imprint did not come out.
        lock(&lab.made).push("c-arthur-arthur-omnivoice".into());
        shop.shop.try_pending().await;
        assert!(pending(&shop).is_none());
        assert_eq!(shop.shop.chosen_voice().unwrap().model_id, "own:c-arthur-arthur-omnivoice");
    }

    #[tokio::test]
    async fn a_new_silero_generation_replaces_the_other_and_the_choice_follows_it() {
        let world = world().await;
        let mut shop = open_shop(&world, Setup::default());
        let body = || futures::stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(b"torch"))]);
        shop.shop.start().await.unwrap();
        shop.shop.place_silero(Some("v4_ru.pt"), body(), None).await.unwrap();
        assert!(world.models().join("silero/v4_ru.pt").exists());
        assert!(shop.events().contains(&"model.installed"));
        shop.shop.activate_tts(&json!({"modelId": "silero", "voiceId": "silero/xenia"}), None).await.unwrap();

        shop.shop.place_silero(Some("v5_ru.pt"), body(), None).await.unwrap();
        assert!(!world.models().join("silero").exists(), "one generation on disk");
        assert!(world.models().join("silero-v5/v5_ru.pt").exists());
        assert_eq!(shop.shop.chosen_voice().map(|chosen| chosen.voice_id), Some("silero-v5/xenia".into()));
        let stored = shop.shop.settings.get(&VOICE_CHOICE, None).map(Value::Object);
        assert_eq!(stored, Some(json!({"modelId": "silero-v5", "voiceId": "silero-v5/xenia"})));

        let unknown = shop.shop.place_silero(Some("evil.pt"), body(), None).await.unwrap_err();
        assert_eq!(unknown.message, "Ожидается файл Silero из каталога: v4_ru.pt, v5_ru.pt, v5_6_ru.pt.");
        *lock(&shop.shop.silero_install) = Some("silero".into());
        let busy = shop.shop.place_silero(Some("v4_ru.pt"), body(), None).await.unwrap_err();
        assert_eq!(
            (busy.status.as_u16(), busy.message.as_str()),
            (409, "Модель Silero уже скачивается — дождитесь её.")
        );
        *lock(&shop.shop.silero_install) = None;
        let broken = futures::stream::iter([Err::<Bytes, _>(std::io::Error::other("the connection dropped"))]);
        let rejected = shop.shop.place_silero(Some("v4_ru.pt"), broken, None).await.unwrap_err();
        assert_eq!(rejected.message, "Файл не принят: the connection dropped");
        assert_eq!(*lock(&shop.shop.silero_install), None, "the slot is free again");
    }

    /// The folder's permissions back however the test ends, so the temporary folder can go.
    #[cfg(unix)]
    struct Writable(PathBuf);

    #[cfg(unix)]
    impl Drop for Writable {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    // Unix only: the refusal is made with Unix rights (a folder 0o555); Windows refuses by a file another program
    // holds, which is marked to go later instead (model_files: a_model_file_another_program_holds_…).
    #[cfg(unix)]
    #[tokio::test]
    async fn a_silero_install_that_cannot_clear_the_other_generation_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let world = world().await;
        let shop = open_shop(&world, Setup::default());
        let body = || futures::stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(b"torch"))]);
        shop.shop.start().await.unwrap();
        shop.shop.place_silero(Some("v4_ru.pt"), body(), None).await.unwrap();
        // v4's folder takes no changes: its file cannot go (EACCES).
        let v4 = world.models().join("silero");
        std::fs::set_permissions(&v4, std::fs::Permissions::from_mode(0o555)).unwrap();
        let _writable = Writable(v4.clone());
        if std::fs::write(v4.join("probe"), b"").is_ok() {
            return; // root: nothing is locked for it
        }
        let cause = format!("{}: Permission denied (os error 13)", v4.join("v4_ru.pt").display());

        let rejected = shop.shop.place_silero(Some("v5_ru.pt"), body(), None).await.unwrap_err();
        assert_eq!((rejected.status.as_u16(), rejected.message), (400, format!("Файл не принят: {cause}")));
        assert_eq!(*lock(&shop.shop.silero_install), None, "the slot is free again");

        // A download says the same on its card.
        let mut v5 = shop.shop.voice_model("silero-v5").await.unwrap().unwrap();
        v5.url = Some(format!("{}/voices/v5_ru.pt", world.base));
        shop.shop.catalog.save_voice_models(&[v5]).unwrap();
        *lock(&shop.shop.models) = None;
        shop.shop.install_tts("silero-v5", None).await.unwrap();
        let failed = settled(&shop.shop, "silero-v5").await.unwrap();
        assert_eq!((failed.state, failed.error), (DownloadPhase::Error, Some(cause)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_silero_upload_that_stalls_frees_its_slot_and_its_half_file_by_the_deadline() {
        let world = world().await;
        let shop = open_shop(&world, Setup::default());
        let started = tokio::time::Instant::now();
        // A sender that went silent mid-file: no more bytes, no end.
        let stalled = tokio::spawn({
            let shop = shop.shop.clone();
            async move {
                let silent = futures::stream::pending::<Result<Bytes, std::io::Error>>();
                shop.place_silero(Some("v5_ru.pt"), silent, None).await
            }
        });
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert_eq!(lock(&shop.shop.silero_install).as_deref(), Some("silero-v5"));
        let body = futures::stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(b"torch"))]);
        let busy = shop.shop.place_silero(Some("v4_ru.pt"), body, None).await.unwrap_err();
        assert_eq!(busy.status.as_u16(), 409);

        let rejected = stalled.await.unwrap().unwrap_err();
        assert_eq!(
            (rejected.status.as_u16(), rejected.message.as_str()),
            (400, "Файл не принят: не пришёл целиком за 300 с")
        );
        assert!(started.elapsed() >= UPLOAD_DEADLINE);
        assert_eq!(*lock(&shop.shop.silero_install), None, "the slot is free again");
        assert!(!world.models().join("silero-v5").exists(), "no half file stays");
    }

    #[tokio::test]
    async fn notes_the_recognition_model_and_puts_it_to_work_one_restart_at_a_time() {
        let world = world().await;
        lock(&world.asr).slow = 30;
        let mut shop = open_shop(&world, Setup::default());
        shop.shop.start().await.unwrap();
        let noted = shop.shop.activate_asr("gigaam-v3-ctc", None).await.unwrap();
        assert!(noted.needs_restart);
        assert_eq!(shop.shop.settings.get(&ASR_MODEL, None).as_deref(), Some("gigaam-v3-ctc"));
        let unknown = shop.shop.activate_asr("nope", None).await.unwrap_err();
        assert_eq!((unknown.status.as_u16(), unknown.message.as_str()), (404, "no model nope"));

        let first = tokio::spawn({
            let shop = shop.shop.clone();
            async move { shop.restart_server(ServerName::Asr, None).await }
        });
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert_eq!(shop.shop.view().await.unwrap().restarting, Some(ServerName::Asr));
        let other = shop.shop.restart_server(ServerName::Tts, None).await.unwrap_err();
        assert_eq!(other.message, "Перезапускается другой сервер — дождитесь его.");
        shop.shop.restart_server(ServerName::Asr, None).await.unwrap();
        first.await.unwrap().unwrap();
        assert_eq!(lock(&world.asr).loads, ["v3_ctc"], "the second click joined the first");
        assert!(shop.events().contains(&"model.server.restarted"));
        let view = shop.shop.view().await.unwrap();
        let card = view.asr.iter().find(|card| card.record.id == "gigaam-v3-ctc").unwrap();
        assert!(card.active && !card.pending);
        assert_eq!(view.restarting, None);
        assert_eq!(shop.shop.activate_asr("v3_ctc", None).await.unwrap(), Activated { needs_restart: false });
    }

    #[test]
    fn reads_the_registrys_names_and_pages() {
        let builtin = HashSet::from(["ru_RU-denis-medium.onnx".to_string()]);
        let mut seen = HashSet::new();
        let file = |path: &str| RegistryFile { path: path.into(), size: Some(0.0) };
        let voice =
            registry_record(&file("ar/ar_JO/kareem/x_low/ar_JO-kareem-x_low.onnx"), &mut seen, &builtin).unwrap();
        assert_eq!(voice.id, "piper-ar_JO-kareem-x_low");
        assert_eq!(voice.title, "Kareem · ar");
        assert_eq!(voice.description, "Лёгкое качество · ar_JO");
        assert_eq!(voice.size, None, "a size of 0 is no size");
        assert!(registry_record(&file("ar/ar_JO/kareem/x_low/ar_JO-kareem-x_low.onnx"), &mut seen, &builtin).is_none());
        assert!(registry_record(&file("ru/ru_RU/denis/medium/ru_RU-denis-medium.onnx"), &mut seen, &builtin).is_none());
        assert!(registry_record(&file("ru/ru_RU/x y/low/ru_RU-x y-low.onnx"), &mut seen, &builtin).is_none());
        assert_eq!(encode_uri_component("ru_RU-x y-ё.onnx"), "ru_RU-x%20y-%D1%91.onnx");
        assert_eq!(
            next_page(r#"<https://huggingface.co/api/next>; rel="next""#).as_deref(),
            Some("https://huggingface.co/api/next")
        );
        assert_eq!(next_page(""), None);
        assert_eq!(day_and_month("not a date"), "Invalid Date");
    }
}

/// Whether this computer's recognition model rests out of memory: talk hears through the internet, and dictation is
/// off or hears through the internet too («Как в разговоре» does then). Never while the cloud's hearing is DuoWave's
/// and closed by its budget or its plan (`cloud_closed`): the model here hears until the cloud serves again.
fn rests(talk: Side, dictation: &Dictation, cloud_closed: bool) -> bool {
    let dictation_here = crate::dictation::hearing::resolve(dictation.hearing, talk) == DictationHearing::Home;
    talk == Side::Cloud && !cloud_closed && !(dictation.on && dictation_here)
}

#[cfg(test)]
mod rest_tests {
    use super::*;

    #[test]
    fn the_model_rests_only_when_neither_talk_nor_dictation_hears_on_this_computer() {
        let dictation = |on, hearing| Dictation { on, hearing, ..Dictation::default() };
        assert!(rests(Side::Cloud, &dictation(false, DictationHearing::Home), false));
        assert!(rests(Side::Cloud, &dictation(true, DictationHearing::Cloud), false));
        assert!(!rests(Side::Cloud, &dictation(true, DictationHearing::Home), false), "dictation here keeps it in");
        assert!(!rests(Side::Here, &dictation(false, DictationHearing::Cloud), false));
        assert!(
            rests(Side::Cloud, &dictation(true, DictationHearing::Talk), false),
            "as in talk hears in the cloud too"
        );
        // DuoWave's hearing closed by its budget or its plan: the model here hears until the cloud serves again.
        assert!(!rests(Side::Cloud, &dictation(false, DictationHearing::Home), true));
        assert!(!rests(Side::Cloud, &dictation(true, DictationHearing::Cloud), true));
    }
}
