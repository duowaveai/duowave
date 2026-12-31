//! Cloud hearing and voice set up in the panel (docs/plans/speaker-alone.md, stage 1): the station's gateway hears
//! and speaks through a cloud, without the computer and without Yandex.
//!
//! - The choice lives in the setting `cloud_speech` (each gateway its own, placement/transfer.rs): for each part a
//!   service that has a card (speech/services/cards.rs), an address of one's own in the common form, or off. All that
//!   differs between the services is on the card: nothing here names one.
//! - The third part is the live talk: a model that hears and speaks by itself, while DuoWave thinks. Only a service
//!   with a card has one, and it is off until a person turns it on.
//! - The keys live in the safe. A service that thinks too has one key for all of it (the owner's decision 1, 16.11).
//!   An address of one's own keeps its own.
//! - Nothing set in the panel: the .env's cloud as before (a non-local ASR_BASE_URL or TTS_OWN_URL).
//! - Read on every use: a change in the panel or a new key speaks from the next request, without a restart. The
//!   recognizer and the voice are built again only when what they are built from changed.
//!
//! DuoWave by subscription is one more service (docs/plans/cloud-subscription.md, stage 2): no key, address or model
//! of its own — the key is the one «Мозг» signed in with, the address and the model's name come from the account,
//! the voices from the cloud hub's list. Its calls are counted on the account's board, and a refusal by budget or by
//! plan closes the part until the account says otherwise: the next way the home has takes the phrase.
//!
//! The station's gateway goes to the cloud after its helpers. A computer (docs/plans/onboarding-computer.md, parts D
//! and E) hears and speaks with its own models unless the person chose the cloud for a part (`ComputerSpeech`, the
//! setting `computer_speech`): then the cloud goes first, and the computer's model is not kept in memory.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{AsrConfig, OwnSpeechConfig};
use crate::core::account::{AccountBoard, Counted, Hold, HoldWhy, Speech, Use};
use crate::core::events::Actor;
use crate::core::identity::permissions::{CONNECTORS_VIEW, MODELS_MANAGE};
use crate::course::{self, kinds, Event, How};
use crate::operations::networks::is_local_url;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::secrets::SecretsService;
use crate::settings::definitions::{CLOUD_SPEECH, COMPUTER_SPEECH, DUOWAVE_VOICES};
use crate::settings::SettingsService;
use crate::speech::asr::openai_transcriber::OpenAiTranscriber;
use crate::speech::asr::speech_recognizer::{create_recognizer, SpeechRecognizer};
use crate::speech::services;
use crate::speech::services::cards::{self, model_on, today, Card, Stops, CARDS};
use crate::speech::services::live::{LiveConfig, Talks};
use crate::speech::tts::own_speech::OwnSpeech;
use crate::speech::tts::phrase_cache::PhraseCache;

/// What an address of one's own is asked for while nobody named a model or a voice: most servers in OpenAI's form take
/// these names.
const COMMON_VOICE_MODEL: &str = "tts-1";
const COMMON_VOICE: &str = "alloy";
const CHECK_FOR: Duration = Duration::from_secs(8);
/// DuoWave answers a phrase within this (the contract's section 7).
const DUOWAVE_HEARING_TIMEOUT_MS: u64 = 8_000;
/// Never more of DuoWave's phrases asked at once (section 8).
const DUOWAVE_VOICES_AT_ONCE: usize = 6;
/// The list of DuoWave's voices may be kept this long (section 8)…
const VOICES_KEPT: Duration = Duration::from_secs(60 * 60);
/// …and a read that failed is tried again no sooner than this.
const VOICES_RETRY: Duration = Duration::from_secs(60);
/// A list longer than this is cut: no plan has so many voices.
const VOICES_MOST: usize = 200;

pub use crate::speech::services::cards::{NamedVoice, Service, Sex};

/// What a service does for the home: hears, speaks, or talks with a person by itself while DuoWave thinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Hearing,
    Voice,
    Live,
}

impl Part {
    const ALL: [Part; 3] = [Part::Hearing, Part::Voice, Part::Live];
    /// Those DuoWave by subscription may serve.
    const DUOWAVES: [Part; 2] = [Part::Hearing, Part::Voice];

    fn as_str(self) -> &'static str {
        match self {
            Part::Hearing => "hearing",
            Part::Voice => "voice",
            Part::Live => "live",
        }
    }

    /// The use of the subscription that pays the part. None: no subscription has it.
    fn usage(self) -> Option<Use> {
        match self {
            Part::Hearing => Some(Use::Hearing),
            Part::Voice => Some(Use::Voice),
            Part::Live => None,
        }
    }
}

/// One part as the panel set it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub service: Service,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// The voice's name for people, where the service keeps its voices by an id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Choice {
    fn of(service: Service) -> Choice {
        Choice { service, model: None, voice: None, voice_title: None, url: None }
    }
}

/// The setting `cloud_speech`: a part left out goes by the .env.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<Choice>,
    /// The live talk. Left out it is off: no .env sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<Choice>,
}

impl Stored {
    pub fn read(settings: &SettingsService) -> Stored {
        settings.get(&CLOUD_SPEECH, None).and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default()
    }

    pub fn part(&self, part: Part) -> Option<&Choice> {
        match part {
            Part::Hearing => self.hearing.as_ref(),
            Part::Voice => self.voice.as_ref(),
            Part::Live => self.live.as_ref(),
        }
    }

    fn put(&mut self, part: Part, choice: Option<Choice>) {
        match part {
            Part::Hearing => self.hearing = choice,
            Part::Voice => self.voice = choice,
            Part::Live => self.live = choice,
        }
    }

    /// DuoWave serves the part by this setting.
    pub fn duowave(&self, part: Part) -> bool {
        self.part(part).is_some_and(|choice| choice.service == Service::DUOWAVE)
    }

    /// A part goes by the key kept under this name in the safe.
    pub fn goes_by(&self, key: &str) -> bool {
        Part::ALL.iter().any(|part| {
            self.part(*part).is_some_and(|choice| key_id(&choice.service, *part).is_some_and(|at| at == key))
        })
    }
}

/// A cloud set up for a part, for people (`CloudSpeech::named`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudNamed {
    /// The service's name; None — an address of one's own, or the `.env`'s: it goes by its host.
    pub title: Option<String>,
    /// Where it is asked; None while DuoWave's is not known yet.
    pub url: Option<String>,
}

/// Where a part runs on a computer: its own models, or the cloud set up above.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Here,
    Cloud,
}

/// The setting `computer_speech`: where a computer hears and speaks, and the variant that set it
/// (docs/plans/onboarding-computer.md, part F). Thinking is the brain's own setting. The station never reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerSpeech {
    #[serde(default)]
    pub hearing: Side,
    #[serde(default)]
    pub voice: Side,
    /// «Слушать через интернет, пока скачивается»: the cloud hears while the computer's model is not ready yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bridge: bool,
    /// A voice of this computer was chosen and is on its way: the cloud speaks till it is here, and it takes the work then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voice_comes: bool,
    /// The variant that made these choices (`advised`, `local`, `cloud`); None — set part by part («Свой»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// The household language whose default voice the gateway installed by itself: nobody chose it, so a new
    /// language brings its own default. None — a person chose the voice, or none was installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_voice: Option<String>,
    /// The household language whose hearing the gateway fetched by itself, as [`Self::default_voice`]: a new language
    /// brings its own. None — a person chose the model, or it was here before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_hearing: Option<String>,
}

impl ComputerSpeech {
    pub fn read(settings: &SettingsService) -> ComputerSpeech {
        settings.get(&COMPUTER_SPEECH, None).and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default()
    }

    pub fn write(&self, settings: &SettingsService, actor: Option<crate::core::events::Actor>) -> Result<(), ApiError> {
        let value = serde_json::to_value(self).map_err(ApiError::internal)?;
        settings.set(&COMPUTER_SPEECH, &value, actor)
    }

    /// The voice on its way here was called off, or another was chosen: the cloud goes on speaking.
    pub fn no_voice_comes(settings: &SettingsService) -> Result<(), ApiError> {
        let mut sides = ComputerSpeech::read(settings);
        match std::mem::take(&mut sides.voice_comes) {
            true => sides.write(settings, None),
            false => Ok(()),
        }
    }

    /// The cloud hears first: chosen for the hearing.
    pub fn cloud_hears_first(&self) -> bool {
        self.hearing == Side::Cloud
    }

    /// The cloud may hear at all: chosen, or as the bridge while the model downloads.
    pub fn cloud_may_hear(&self) -> bool {
        self.hearing == Side::Cloud || self.bridge
    }
}

/// Where a service's key lives in the safe. DuoWave's is under the id of the provider that signed in (the account's
/// board knows it), so none is named here.
fn key_id(service: &Service, part: Part) -> Option<String> {
    match service.card() {
        Some(card) => Some(card.key.at.into()),
        None => (*service == Service::CUSTOM).then(|| format!("speech:cloud:{}:key", part.as_str())),
    }
}

/// The address a choice names by itself; DuoWave's comes from the account. None: the service does not have this part.
fn base_of(choice: &Choice, part: Part) -> Option<String> {
    if let Some(card) = choice.service.card() {
        return address_on(card, part).map(str::to_string);
    }
    let own = non_empty(&choice.url).filter(|_| choice.service == Service::CUSTOM)?;
    Some(own.trim_end_matches('/').to_string())
}

fn address_on(card: &Card, part: Part) -> Option<&'static str> {
    match part {
        Part::Hearing => card.hearing.as_ref().map(|hearing| hearing.url),
        Part::Voice => card.voice.as_ref().map(|voice| voice.url),
        Part::Live => card.live.as_ref().map(|live| live.url),
    }
}

fn non_empty(value: &Option<String>) -> Option<String> {
    value.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(str::to_string)
}

/// Where the clouds the panel set up are asked, for «Выход в интернет» (src/egress): `(id, title, url)`, the same id
/// for each address of a service. DuoWave's is the one its key goes to (`https://api.duowave.dev/v1`, or the
/// developer's cloud hub in its place).
pub fn panel_hosts(settings: &SettingsService) -> Vec<(String, String, String)> {
    let stored = Stored::read(settings);
    let parts = [
        (Part::Hearing, "hearing:cloud", crate::tr!(services::hearing_cloud_recognition)),
        (Part::Voice, "voice:cloud", crate::tr!(services::voice_cloud_synthesis)),
        (Part::Live, "live:cloud", crate::tr!(services::live_cloud_model)),
    ];
    let mut hosts = Vec::new();
    for (part, id, title) in parts {
        let Some(choice) = stored.part(part) else { continue };
        let base = match choice.service == Service::DUOWAVE {
            true => Some(crate::core::account::own_address(DUOWAVE_URL)),
            false => base_of(choice, part),
        };
        let Some(base) = base else { continue };
        let urls = choice.service.card().map_or_else(|| vec![base.clone()], |card| card.addresses(&base));
        hosts.extend(urls.into_iter().map(|url| (id.to_string(), title.clone(), url)));
    }
    hosts
}

/// A voice's sample is a few seconds of sound: never more than this.
const SAMPLE_MOST: u64 = 2 * 1024 * 1024;

/// Where DuoWave's key goes when the account names no other address for a service.
pub const DUOWAVE_URL: &str = "https://api.duowave.dev/v1";

/// The words of a hold for a person («Бюджет DuoWave закончился. Он обновится 24 января.»): the wording of limits
/// lives above this floor, in «Мозг», and comes in with the account's board.
pub type HoldWords = Box<dyn Fn(&Hold) -> String + Send + Sync>;

/// What the subscription gives the cloud's parts.
struct AccountLink {
    board: Arc<AccountBoard>,
    words: HoldWords,
}

/// One part as DuoWave serves it now: where, with which key, and what the plan says of it.
struct Duowave {
    base_url: String,
    key: String,
    speech: Speech,
    /// The plan's own word (`plus`, `plus_agent`, …): another plan holds other voices.
    tier: Option<String>,
}

impl Duowave {
    fn list_of(&self) -> ListOf {
        ListOf { base: self.base_url.clone(), key: self.key.clone(), tier: self.tier.clone() }
    }
}

/// Whose list of voices it is: the address, the key and the plan. Another of any reads it again.
#[derive(Clone, PartialEq, Eq)]
struct ListOf {
    base: String,
    key: String,
    tier: Option<String>,
}

/// A voice of DuoWave's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudVoice {
    pub id: String,
    pub title: String,
    /// The languages it speaks; empty — any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// The plan holds it. A voice of another plan is shown with the way to «Тарифы».
    pub included: bool,
    /// A short sample to listen to, when the cloud hub gives one at an address of its own (rule 9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_url: Option<String>,
}

/// The live model a home turned on, and how it is asked.
pub struct LiveModel {
    /// Its service's id and name.
    pub service: &'static str,
    pub title: &'static str,
    pub model: String,
    pub talks: Arc<dyn Talks>,
}

/// The list as it was read, and whose it is.
struct VoicesRead {
    from: ListOf,
    /// When the cloud hub gave it. None: kept from before this start, good to speak by and read again at the first
    /// chance.
    at: Option<Instant>,
    list: Vec<CloudVoice>,
    /// The voice a language gets when none is chosen: `ru`, `en`, …, `*` for the rest.
    defaults: BTreeMap<String, String>,
}

impl VoicesRead {
    /// How long it is still good for (section 8: an hour). None: it is due.
    fn good_for(&self) -> Option<Duration> {
        VOICES_KEPT.checked_sub(self.at?.elapsed()).filter(|left| !left.is_zero())
    }
}

/// DuoWave's voices, read from the cloud hub and kept.
#[derive(Default)]
struct VoiceList {
    read: Mutex<Option<VoicesRead>>,
    /// Voices the cloud hub refused since the list was read: the plan does not hold them, whatever the list said.
    refused: Mutex<BTreeSet<String>>,
    /// When and for whom the list was last asked for.
    tried: Mutex<Option<(ListOf, Instant)>>,
}

fn no_live_talk(service: &Service) -> String {
    crate::tr!(services::service_no_live, service = service.title())
}

/// A service's list of voices as it was read, with which key: an account may have voices of its own.
struct ListRead {
    key: String,
    at: Instant,
    voices: Vec<NamedVoice>,
}

/// The list in the shape the cloud hub gave it (section 8), with whose it is: what `voices_of` reads back. No key.
fn kept_voices(from: &ListOf, list: &[CloudVoice], defaults: &BTreeMap<String, String>) -> Value {
    let voices: Vec<Value> = list
        .iter()
        .map(|voice| {
            serde_json::json!({
                "id": voice.id,
                "title": voice.title,
                "languages": voice.languages,
                "included": voice.included,
                "sample_url": voice.sample_url,
            })
        })
        .collect();
    serde_json::json!({ "base": from.base, "tier": from.tier, "voices": voices, "defaults": defaults })
}

fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A voice's id as the gateway sends it: short, plain characters.
fn voice_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// `GET /audio/voices` as the contract's section 8 gives it. What does not fit is left out, not an error.
fn voices_of(answer: &Value) -> (Vec<CloudVoice>, BTreeMap<String, String>) {
    let text = |value: &Value, most: usize| -> Option<String> {
        let text: String = value.as_str()?.trim().chars().take(most).collect();
        (!text.is_empty()).then_some(text)
    };
    let list: Vec<CloudVoice> = answer
        .get("voices")
        .and_then(Value::as_array)
        .map(|voices| {
            voices
                .iter()
                .take(VOICES_MOST)
                .filter_map(|voice| {
                    let id = text(voice.get("id")?, 64).filter(|id| voice_id(id))?;
                    Some(CloudVoice {
                        title: voice.get("title").and_then(|title| text(title, 80)).unwrap_or_else(|| id.clone()),
                        languages: voice
                            .get("languages")
                            .and_then(Value::as_array)
                            .map(|languages| languages.iter().take(64).filter_map(|code| text(code, 16)).collect())
                            .unwrap_or_default(),
                        included: voice.get("included").and_then(Value::as_bool).unwrap_or(true),
                        sample_url: voice
                            .get("sample_url")
                            .and_then(Value::as_str)
                            .and_then(crate::core::account::trusted),
                        id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let defaults = answer
        .get("defaults")
        .and_then(Value::as_object)
        .map(|defaults| {
            defaults
                .iter()
                .take(64)
                .filter_map(|(language, voice)| {
                    let voice = text(voice, 64).filter(|id| voice_id(id))?;
                    Some((language.trim().to_ascii_lowercase(), voice))
                })
                .collect()
        })
        .unwrap_or_default();
    (list, defaults)
}

/// The language's own part of a code: `pt-BR` → `pt`.
fn language_of(code: &str) -> String {
    code.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()
}

impl VoiceList {
    /// The voice that speaks: the chosen one while the plan holds it, else the language's default, else the default
    /// for the rest, else the first the plan holds. None — the list is not read yet, or the plan holds no voice.
    fn pick(&self, chosen: Option<&str>, language: Option<&str>) -> Option<String> {
        let read = lock(&self.read);
        let read = read.as_ref()?;
        let refused = lock(&self.refused);
        let held = |id: &str| read.list.iter().any(|voice| voice.id == id && voice.included) && !refused.contains(id);
        if let Some(chosen) = chosen.filter(|id| held(id)) {
            return Some(chosen.to_string());
        }
        // No language chosen: English, as everywhere else.
        let language = language.map(language_of).filter(|code| !code.is_empty()).unwrap_or_else(|| "en".into());
        [language.as_str(), "*"]
            .iter()
            .filter_map(|key| read.defaults.get(*key))
            .find(|id| held(id))
            .cloned()
            .or_else(|| read.list.iter().find(|voice| held(&voice.id)).map(|voice| voice.id.clone()))
    }

    /// The list for the panel: a voice the cloud hub refused is one of another plan.
    fn shown(&self) -> Vec<CloudVoice> {
        let refused = lock(&self.refused);
        lock(&self.read)
            .as_ref()
            .map(|read| {
                read.list
                    .iter()
                    .cloned()
                    .map(|voice| CloudVoice { included: voice.included && !refused.contains(&voice.id), ..voice })
                    .collect()
            })
            .unwrap_or_default()
    }
}

pub struct CloudSpeech {
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    /// The .env's recognition and voice: the way when the panel set nothing, and what a cloud's config starts from.
    env_asr: AsrConfig,
    env_voice: Option<OwnSpeechConfig>,
    /// It may hear and speak here: every gateway now (a computer only as its person chose, `ComputerSpeech`).
    active: bool,
    hearing: Mutex<Option<(AsrKey, Arc<dyn SpeechRecognizer>)>>,
    voice: Mutex<Option<(VoiceKey, Arc<OwnSpeech>)>>,
    /// The subscription: set once the account's board exists (it is built after this service).
    account: OnceLock<AccountLink>,
    voices: Arc<VoiceList>,
    /// The lists of the services that keep one, by the service and the model.
    lists: Mutex<HashMap<(String, String), ListRead>>,
    /// Ready phrases on disk: the words of a budget's end are kept ahead in DuoWave's voice.
    phrases: OnceLock<Arc<PhraseCache>>,
    refusals: Arc<Refusals>,
}

/// The services that did not take a part's last phrase, and why. The home hears and speaks by its next way then, and
/// nothing else tells a person that the service they chose, and pay for, is silent.
#[derive(Default)]
struct Refusals(Mutex<Vec<(Part, Service, String)>>);

impl Refusals {
    /// `error`: None, the service took the phrase.
    fn went(&self, part: Part, service: &Service, error: Option<&anyhow::Error>) {
        let mut kept = lock(&self.0);
        kept.retain(|(of, _, _)| *of != part);
        kept.extend(error.map(|error| (part, service.clone(), refusal(part, service, error))));
    }

    fn of(&self, part: Part, service: &Service) -> Option<String> {
        let kept = lock(&self.0);
        kept.iter().find(|(of, by, _)| *of == part && by == service).map(|(_, _, why)| why.clone())
    }
}

/// Why a service did not take a phrase or a talk, for a person. The error's own words are the log's: they may hold an
/// address.
fn refusal(part: Part, service: &Service, error: &anyhow::Error) -> String {
    let told = format!("{error:#}").to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| told.contains(word));
    let status = told.split("http ").nth(1).and_then(|rest| rest.get(..3)?.parse::<u16>().ok());
    match status {
        Some(402) => crate::tr!(services::service_no_money),
        _ if says(&["insufficient_quota"]) => crate::tr!(services::service_no_money),
        Some(429) => crate::tr!(services::service_limit_over),
        _ if says(&["quota", "resource_exhausted"]) => crate::tr!(services::service_limit_over),
        Some(status @ (401 | 403)) => crate::tr!(services::service_did_not_accept, status = status),
        Some(status) => crate::tr!(services::service_answered_status, status = status),
        // A line has no status: OpenAI tells of a wrong key by an event, Gemini hangs up with these words.
        None if says(&["invalid_api_key", "api key not valid"]) => {
            crate::tr!(services::service_did_not_accept, status = 401)
        }
        None if part == Part::Live => crate::tr!(works::title_does_not, title = service.title()),
        None => crate::tr!(services::service_did_not_answer),
    }
}

/// What a recognizer was built from: a change builds it again. The last: DuoWave's, with the most one call carries.
type AsrKey = (String, Option<String>, String, Option<Option<u64>>);
/// The last: DuoWave's.
type VoiceKey = (String, Option<String>, String, String, bool);

impl CloudSpeech {
    pub fn new(
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        env_asr: AsrConfig,
        env_voice: Option<OwnSpeechConfig>,
        active: bool,
    ) -> CloudSpeech {
        super::program::word_the_notes();
        CloudSpeech {
            settings,
            secrets,
            env_asr,
            env_voice,
            active,
            hearing: Mutex::new(None),
            voice: Mutex::new(None),
            account: OnceLock::new(),
            voices: Arc::new(VoiceList::default()),
            lists: Mutex::new(HashMap::new()),
            phrases: OnceLock::new(),
            refusals: Arc::default(),
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    fn stored(&self) -> Stored {
        Stored::read(&self.settings)
    }

    /// The store of ready phrases, once the gateway knows where it lives.
    pub fn set_phrases(&self, phrases: Arc<PhraseCache>) {
        let _ = self.phrases.set(phrases);
    }

    /// The subscription's account, once «Мозг» built its board, with the words of a hold. From here on DuoWave can
    /// serve a part. The gateway looks after the rest when the account changes (src/links/subscription.rs): the
    /// voices read, the parts that come by themselves, the last words kept.
    pub fn set_account(&self, board: Arc<AccountBoard>, words: HoldWords) {
        let _ = self.account.set(AccountLink { board, words });
        self.recall_voices();
    }

    /// The voices kept from before this start, while the account is the one they were read for: a speaker speaks at
    /// once, before its network is up. They are read again at the first look.
    fn recall_voices(&self) {
        let Some(from) = self.duowave(Part::Voice).map(|duowave| duowave.list_of()) else { return };
        let Some(kept) = self.settings.get(&DUOWAVE_VOICES, None) else { return };
        let same = kept.get("base").and_then(Value::as_str) == Some(from.base.as_str())
            && kept.get("tier").and_then(Value::as_str) == from.tier.as_deref();
        let (list, defaults) = voices_of(&kept);
        let mut read = lock(&self.voices.read);
        if same && !list.is_empty() && read.is_none() {
            *read = Some(VoicesRead { from, at: None, list, defaults });
        }
    }

    /// When the gateway looks again with nothing changed on the account: when the list of voices is an hour old, and
    /// much sooner while the plan holds a voice and its list is not read in this run (a start before the network
    /// is up).
    pub fn looked_again(&self) -> Duration {
        let Some(from) = self.duowave(Part::Voice).map(|duowave| duowave.list_of()) else { return VOICES_KEPT };
        let read = lock(&self.voices.read);
        read.as_ref().filter(|read| read.from == from).and_then(VoicesRead::good_for).unwrap_or(VOICES_RETRY)
    }

    /// DuoWave's part as the account gives it now. None: not signed in, no key, or no plan that has the part.
    fn duowave(&self, part: Part) -> Option<Duowave> {
        let link = self.account.get()?;
        let (reach, speech) = link.board.speech(part.usage()?)?;
        let key = self.secrets.get(&reach.key_id).filter(|key| !key.trim().is_empty())?;
        if speech.model.trim().is_empty() {
            return None;
        }
        let base_url = speech.base_url.clone().unwrap_or(reach.base_url).trim_end_matches('/').to_string();
        let tier = link.board.account().and_then(|account| account.plan.tier.clone());
        Some(Duowave { base_url, key, speech, tier })
    }

    /// The plan holds the part and the key is here: DuoWave can be chosen for it.
    pub fn duowave_offered(&self, part: Part) -> bool {
        self.duowave(part).is_some()
    }

    /// The part goes out now. Only DuoWave's can be closed (a spent budget, the plan, the key): any other service
    /// answers for itself, call by call.
    fn open(&self, stored: &Stored, part: Part) -> bool {
        !stored.duowave(part)
            || part.usage().zip(self.account.get()).is_some_and(|(usage, link)| link.board.open_now(usage))
    }

    /// Why DuoWave's part does not work now though it is chosen, in a person's words. None: it works.
    fn duowave_problem(&self, part: Part) -> Option<String> {
        let link = self.account.get().filter(|link| link.board.reach().is_some());
        let Some(link) = link else { return Some(crate::tr!(services::duowave_not_connected)) };
        if link.board.account().is_none() {
            return Some(crate::tr!(services::duowave_no_answer));
        }
        if let Some(hold) = part.usage().and_then(|usage| link.board.closed_now(usage)) {
            return Some((link.words)(&hold));
        }
        if self.duowave(part).is_none() {
            // Signed in, and the account lists no such service: the plan does not hold it.
            return Some((link.words)(&AccountBoard::hold_now(HoldWhy::Absent)));
        }
        (part == Part::Voice && self.voice_config().is_none()).then(|| crate::tr!(services::duowave_no_voices))
    }

    /// A voice's short sample from the cloud hub, for the panel to play: its page plays sound only from the hub
    /// itself. The address is the cloud hub's own (rule 9, checked when the list was read). The call is free, and no
    /// key goes with it.
    pub async fn sample(&self, id: &str) -> Result<(String, bytes::Bytes), ApiError> {
        let url = lock(&self.voices.read)
            .as_ref()
            .and_then(|read| read.list.iter().find(|voice| voice.id == id))
            .and_then(|voice| voice.sample_url.clone())
            .ok_or_else(|| ApiError::not_found(crate::tr!(services::duowave_no_such_voice)))?;
        let failed = |error: String| ApiError::bad_gateway(crate::tr!(services::service_does_not, error = error));
        let answer = crate::utils::http::client()
            .get(&url)
            .timeout(CHECK_FOR)
            .send()
            .await
            .map_err(|error| failed(error.to_string()))?;
        if !answer.status().is_success() {
            let status = answer.status().as_u16();
            return Err(ApiError::bad_gateway(crate::tr!(services::service_answered_status, status = status)));
        }
        if answer.content_length().is_some_and(|length| length > SAMPLE_MOST) {
            return Err(failed("the sample is too large".into()));
        }
        let kind = answer
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .filter(|kind| kind.starts_with("audio/"))
            .unwrap_or("audio/ogg")
            .to_string();
        let sound = answer.bytes().await.map_err(|error| failed(error.to_string()))?;
        if sound.len() as u64 > SAMPLE_MOST {
            return Err(failed("the sample is too large".into()));
        }
        Ok((kind, sound))
    }

    /// Why a part the home set up as DuoWave's does not serve now, as the reason of a mode's switch (the static words
    /// of core/helpers). None: both serve, or neither is DuoWave's.
    pub fn closed_reason(&self) -> Option<&'static str> {
        let stored = self.stored();
        Part::DUOWAVES.into_iter().find_map(|part| self.closed_as(&stored, part))
    }

    /// DuoWave's part, set up for the home, is known not to serve now: nobody is signed in, its budget is spent, the
    /// plan is over or does not hold it. The home's next way takes over meanwhile (a computer's own model wakes).
    /// Before the account's first answer nothing is known, and the part does not count as closed.
    pub fn closed(&self, part: Part) -> bool {
        self.closed_as(&self.stored(), part).is_some()
    }

    fn closed_as(&self, stored: &Stored, part: Part) -> Option<&'static str> {
        use crate::core::helpers::{DUOWAVE_ENDED, DUOWAVE_LACKS, DUOWAVE_OFF, DUOWAVE_SPENT};
        if !stored.duowave(part) {
            return None;
        }
        let Some(link) = self.account.get().filter(|link| link.board.reach().is_some()) else {
            return Some(DUOWAVE_OFF);
        };
        // No answer of the account yet (the start): nothing is known to be closed.
        link.board.account()?;
        match link.board.closed_now(part.usage()?).map(|hold| hold.why) {
            Some(HoldWhy::Budget) => Some(DUOWAVE_SPENT),
            Some(HoldWhy::Ended) => Some(DUOWAVE_ENDED),
            Some(HoldWhy::Absent) => Some(DUOWAVE_LACKS),
            Some(HoldWhy::Revoked) => Some(DUOWAVE_OFF),
            None => self.duowave(part).is_none().then_some(DUOWAVE_LACKS),
        }
    }

    /// Why DuoWave's part the home set up does not serve now, in a person's words; None while it serves, or the part
    /// is another service's.
    pub fn closed_why(&self, part: Part) -> Option<String> {
        self.stored().duowave(part).then(|| self.duowave_problem(part)).flatten()
    }

    /// DuoWave's voices from the cloud hub, when the list is not read in this run, is an hour old (the contract's
    /// section 8), or was another key's or plan's. A read that fails keeps the list there was.
    pub async fn refresh_voices(&self) {
        let Some(duowave) = self.duowave(Part::Voice) else { return };
        let from = duowave.list_of();
        if lock(&self.voices.read).as_ref().is_some_and(|read| read.from == from && read.good_for().is_some()) {
            return;
        }
        {
            let mut tried = lock(&self.voices.tried);
            if tried.as_ref().is_some_and(|(whose, at)| *whose == from && at.elapsed() < VOICES_RETRY) {
                return;
            }
            *tried = Some((from.clone(), Instant::now()));
        }
        match read_voices(&duowave.base_url, &duowave.key).await {
            Ok((list, defaults)) => {
                tracing::info!(target: "speech", "DuoWave's voices: {} listed", list.len());
                lock(&self.voices.refused).clear();
                // Kept for the next start, written only when it changed: a speaker's storage is small and slow.
                let kept = kept_voices(&from, &list, &defaults);
                if self.settings.get(&DUOWAVE_VOICES, None).as_ref() != Some(&kept) {
                    if let Err(error) = self.settings.set(&DUOWAVE_VOICES, &kept, None) {
                        tracing::warn!(target: "speech", "DuoWave's voices are not kept: {}", error.message);
                    }
                }
                *lock(&self.voices.read) = Some(VoicesRead { from, at: Some(Instant::now()), list, defaults });
            }
            Err(error) => tracing::warn!(target: "speech", "DuoWave's voices are not read: {error}"),
        }
    }

    /// The words a person hears when the budget that pays the voice ends, kept ahead in DuoWave's own voice while it
    /// still speaks: by then nothing can be synthesized (docs/plans/cloud-subscription.md, stage 2, item 5). Recorded
    /// as the speaker's phrase for no internet is: at run time, into the state's store, never shipped as a file.
    pub async fn keep_last_words(&self) {
        let Some(link) = self.account.get() else { return };
        if self.phrases.get().is_none() || !self.stored().duowave(Part::Voice) {
            return;
        }
        let Some(end) = link.board.near_end_now(Use::Voice) else { return };
        let Some(speech) = self.speech() else { return };
        // An answer is said sentence by sentence, so each is kept beside the whole.
        let whole = (link.words)(&end);
        let mut words: Vec<String> = whole.split_inclusive(". ").map(|said| said.trim().to_string()).collect();
        if words.len() > 1 {
            words.push(whole);
        }
        speech.warm(&words, &tokio_util::sync::CancellationToken::new()).await;
    }

    /// The last word: a phrase kept ahead in DuoWave's voice, as a WAV. The voice itself may be closed.
    pub fn kept_word(&self, text: &str) -> Option<bytes::Bytes> {
        let stored = self.stored();
        if !self.active || !stored.duowave(Part::Voice) {
            return None;
        }
        self.built_voice(&stored)?.kept_wav(text)
    }

    fn key(&self, service: &Service, part: Part) -> Option<String> {
        key_id(service, part).and_then(|id| self.secrets.get(&id)).filter(|key| !key.trim().is_empty())
    }

    /// The recognition in the cloud as it stands: the panel's, else the .env's when it is not at home. None: none.
    pub fn hearing_config(&self) -> Option<AsrConfig> {
        self.hearing_config_in(&self.stored()).map(|(config, _)| config)
    }

    /// With DuoWave's limit of one call when it is DuoWave's: `Some(limit)`.
    fn hearing_config_in(&self, stored: &Stored) -> Option<(AsrConfig, Option<Option<u64>>)> {
        let Some(choice) = stored.hearing.clone() else {
            let mut env = self.env_asr.clone();
            if !env.enabled || env.local.is_some() || is_local_url(Some(&env.base_url)) {
                return None;
            }
            if let Some(hearing) = cards::at(&env.base_url).and_then(|card| card.hearing.as_ref()) {
                env.model = model_on(Some(&env.model), hearing.models, hearing.stops, &today()).0;
            }
            return Some((env, None));
        };
        if choice.service == Service::DUOWAVE {
            let duowave = self.duowave(Part::Hearing)?;
            let config = AsrConfig {
                enabled: true,
                base_url: duowave.base_url,
                api_key: Some(duowave.key),
                model: duowave.speech.model,
                local: None,
                timeout_ms: DUOWAVE_HEARING_TIMEOUT_MS,
                ..self.env_asr.clone()
            };
            return Some((config, Some(duowave.speech.max_upload_bytes)));
        }
        let base_url = base_of(&choice, Part::Hearing)?;
        let api_key = self.key(&choice.service, Part::Hearing);
        let named = non_empty(&choice.model);
        let model = match choice.service.card().and_then(|card| card.hearing.as_ref()) {
            // A service wants its key. An address of one's own may need none.
            Some(_) if api_key.is_none() => return None,
            Some(hearing) => model_on(named.as_deref(), hearing.models, hearing.stops, &today()).0,
            None => named.unwrap_or_else(|| self.env_asr.model.clone()),
        };
        Some((AsrConfig { enabled: true, base_url, api_key, model, local: None, ..self.env_asr.clone() }, None))
    }

    /// The voice in the cloud as it stands: the panel's, else the .env's when it is not at home. None: none.
    pub fn voice_config(&self) -> Option<OwnSpeechConfig> {
        self.voice_config_in(&self.stored())
    }

    fn voice_config_in(&self, stored: &Stored) -> Option<OwnSpeechConfig> {
        let Some(choice) = stored.voice.clone() else {
            let mut env = self.env_voice.clone().filter(|own| !is_local_url(Some(&own.base_url)))?;
            if let Some(voice) = cards::at(&env.base_url).and_then(|card| card.voice.as_ref()) {
                env.model = model_on(Some(&env.model), voice.models, voice.stops, &today()).0;
            }
            return Some(env);
        };
        if choice.service == Service::DUOWAVE {
            let duowave = self.duowave(Part::Voice)?;
            let language = crate::locale::text::household_now();
            let voice = self.voices.pick(non_empty(&choice.voice).as_deref(), language.as_deref())?;
            // Opus goes to the station as it came. A plan that names its formats without it gives a WAV.
            let formats = &duowave.speech.formats;
            let format =
                if formats.is_empty() || formats.iter().any(|format| format == "opus") { "opus" } else { "wav" };
            return Some(OwnSpeechConfig {
                base_url: duowave.base_url,
                api_key: Some(duowave.key),
                model: duowave.speech.model,
                voice,
                format: format.into(),
                timeout_ms: cards::VOICE_TIMEOUT_MS,
            });
        }
        let base_url = base_of(&choice, Part::Voice)?;
        let api_key = self.key(&choice.service, Part::Voice);
        let (named, chosen) = (non_empty(&choice.model), non_empty(&choice.voice));
        if let Some(voice) = choice.service.card().and_then(|card| card.voice.as_ref()) {
            return Some(by_card(voice, api_key?, named.as_deref(), chosen));
        }
        let env = self.env_voice.as_ref();
        let model = named.or_else(|| env.map(|own| own.model.clone())).unwrap_or_else(|| COMMON_VOICE_MODEL.into());
        let voice = chosen.or_else(|| env.map(|own| own.voice.clone())).unwrap_or_else(|| COMMON_VOICE.into());
        let timeout_ms = services::timeout_ms(&model);
        // Opus goes to the station as it came: its weak processor encodes nothing.
        Some(OwnSpeechConfig { base_url, api_key, model, voice, format: "opus".into(), timeout_ms })
    }

    /// The recognizer in the cloud now; built again when its settings or key changed. DuoWave's while its hearing is
    /// closed is none: the next way the home has hears. Asked many times a phrase (home_server/chain.rs), so it only
    /// reads: nothing here tries the cloud hub.
    pub fn recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>> {
        if !self.active {
            return None;
        }
        let stored = self.stored();
        let config = self.hearing_config_in(&stored);
        let mut kept = lock(&self.hearing);
        let Some((config, counted)) = config else {
            *kept = None;
            return None;
        };
        if !self.open(&stored, Part::Hearing) {
            return None;
        }
        let key: AsrKey = (config.base_url.clone(), config.api_key.clone(), config.model.clone(), counted);
        if let Some((built, recognizer)) = kept.as_ref() {
            if *built == key {
                return Some(recognizer.clone());
            }
        }
        let recognizer: Arc<dyn SpeechRecognizer> = match (counted, self.account.get()) {
            (Some(limit), Some(link)) => {
                let counted = Counted::new(link.board.clone(), Use::Hearing);
                Arc::new(OpenAiTranscriber::counted(config, counted, limit))
            }
            _ => create_recognizer(&config)?,
        };
        tracing::info!(target: "speech", "cloud hearing: {}", recognizer.description());
        *kept = Some((key, recognizer.clone()));
        Some(recognizer)
    }

    /// Our voice in the cloud now; built again when its settings or key changed. DuoWave's while its voice is closed
    /// is none: the next voice the home has speaks.
    pub fn speech(&self) -> Option<Arc<OwnSpeech>> {
        if !self.active {
            return None;
        }
        let stored = self.stored();
        let speech = self.built_voice(&stored)?;
        self.open(&stored, Part::Voice).then_some(speech)
    }

    /// The cloud's voice as it is set up, open or not; built again when its settings or key changed.
    fn built_voice(&self, stored: &Stored) -> Option<Arc<OwnSpeech>> {
        let config = self.voice_config_in(stored);
        let mut kept = lock(&self.voice);
        let Some(config) = config else {
            // DuoWave's list of voices may be late (a start with no way out): the voice built before stays.
            if !stored.duowave(Part::Voice) {
                *kept = None;
            }
            return None;
        };
        let duowave = stored.duowave(Part::Voice);
        let key: VoiceKey =
            (config.base_url.clone(), config.api_key.clone(), config.model.clone(), config.voice.clone(), duowave);
        if let Some((built, speech)) = kept.as_ref() {
            if *built == key {
                return Some(speech.clone());
            }
        }
        let speech = Arc::new(self.voice_of(config, duowave));
        if let Some(service) = stored.voice.as_ref().map(|choice| choice.service.clone()).filter(|_| !duowave) {
            let refusals = self.refusals.clone();
            speech.on_went(Box::new(move |error| refusals.went(Part::Voice, &service, error)));
        }
        tracing::info!(target: "speech", "cloud voice: {}", speech.description());
        *kept = Some((key, speech.clone()));
        Some(speech)
    }

    /// A voice over this config: DuoWave's is counted on the account's board, asks six phrases at once at most and
    /// keeps its ready phrases; any other as before.
    fn voice_of(&self, config: OwnSpeechConfig, duowave: bool) -> OwnSpeech {
        let Some(link) = self.account.get().filter(|_| duowave) else { return OwnSpeech::new(config) };
        let voices = self.voices.clone();
        let speech = OwnSpeech::counted(
            config,
            Counted::new(link.board.clone(), Use::Voice),
            DUOWAVE_VOICES_AT_ONCE,
            // A voice the plan does not hold: the language's default speaks from the next phrase on.
            Box::new(move |voice| {
                lock(&voices.refused).insert(voice.to_string());
            }),
        );
        if let Some(phrases) = self.phrases.get() {
            speech.set_cache(phrases.clone());
        }
        speech
    }

    /// The cloud's voice in another of its voices, for one phrase («Послушать», docs/plans/one-interface.md, stage 10):
    /// built for it, the kept one stays. None: no voice in the cloud is set up, or the name is no voice's name.
    pub fn speech_in(&self, voice: &str, service: Option<&Service>) -> Option<OwnSpeech> {
        if !self.active || !voice_id(voice) {
            return None;
        }
        let stored = self.stored();
        if let Some(service) = service.filter(|service| service.card().is_some()) {
            return Some(OwnSpeech::new(self.voice_by_key(service, voice)?));
        }
        let mut config = self.voice_config_in(&stored)?;
        if !self.open(&stored, Part::Voice) {
            return None;
        }
        config.voice = voice.to_string();
        Some(self.voice_of(config, stored.duowave(Part::Voice)))
    }

    /// The live model as it stands: only a service with a card and its key in the safe talks by itself.
    fn live_config_in(&self, stored: &Stored) -> Option<(&'static Card, &'static cards::Live, LiveConfig)> {
        let choice = stored.live.as_ref()?;
        let card = choice.service.card()?;
        let live = card.live.as_ref()?;
        let config = LiveConfig {
            base_url: cards::asked_at(live.url),
            api_key: self.key(&choice.service, Part::Live)?,
            model: model_on(non_empty(&choice.model).as_deref(), live.models, live.stops, &today()).0,
            voice: live_voice(stored, choice, live),
        };
        Some((card, live, config))
    }

    /// The live model that talks with a person while DuoWave thinks. None: nobody turned it on, or it has no key.
    pub fn live(&self) -> Option<LiveModel> {
        if !self.active {
            return None;
        }
        let (card, live, config) = self.live_config_in(&self.stored())?;
        Some(LiveModel { service: card.id, title: card.title, talks: (live.own)(&config), model: config.model })
    }

    /// How a talk with a live model of `service` went: why it is over, in a person's words. None: its line is open.
    pub fn live_went(&self, service: &str, why: Option<&str>) -> Option<String> {
        let service = CARDS.iter().find(|card| card.id == service)?.service();
        let error = why.map(|why| anyhow::anyhow!(why.to_string()));
        self.refusals.went(Part::Live, &service, error.as_ref());
        self.refusals.of(Part::Live, &service)
    }

    /// Whether a part is set up by these choices, by the .env where it may set the part.
    fn set_up_in(&self, stored: &Stored, part: Part) -> bool {
        match part {
            Part::Hearing => self.hearing_config_in(stored).is_some(),
            Part::Voice => self.voice_config_in(stored).is_some(),
            Part::Live => self.live_config_in(stored).is_some(),
        }
    }

    /// The cloud hears now: set up, and DuoWave's not closed.
    pub fn hears(&self) -> bool {
        let stored = self.stored();
        self.active && self.hearing_config_in(&stored).is_some() && self.open(&stored, Part::Hearing)
    }

    /// The cloud speaks now: set up, and DuoWave's not closed.
    pub fn speaks(&self) -> bool {
        let stored = self.stored();
        self.active && self.voice_config_in(&stored).is_some() && self.open(&stored, Part::Voice)
    }

    /// The part's service is DuoWave by the setting, whether it works now or not.
    pub fn by_duowave(&self, part: Part) -> bool {
        self.stored().duowave(part)
    }

    /// The service a part is set up with, as people know it: its card's name, DuoWave's, or the address of one's own.
    /// None: nothing is set up. It says who hears or speaks in «Кто распознаёт речь» and «Голос».
    pub fn named(&self, part: Part) -> Option<CloudNamed> {
        let stored = self.stored();
        let url = match part {
            Part::Hearing if self.hearing_set_up() => {
                self.hearing_config_in(&stored).map(|(config, _)| config.base_url)
            }
            Part::Voice if self.voice_set_up() => self.voice_config_in(&stored).map(|config| config.base_url),
            _ => return None,
        };
        let service = stored.part(part).map(|choice| &choice.service).filter(|service| **service != Service::CUSTOM);
        let card = || url.as_deref().and_then(cards::at).map(|card| card.title.to_string());
        let title = service.map(|service| service.title().to_string()).or_else(card);
        Some(CloudNamed { title, url })
    }

    /// A hearing in the cloud is set up, whether it hears now or not: DuoWave's while its budget is spent, or before
    /// the account answered at a start. Whether «Свой» has a way on a station at all asks this, not the moment.
    pub fn hearing_set_up(&self) -> bool {
        let stored = self.stored();
        self.active && (stored.duowave(Part::Hearing) || self.hearing_config_in(&stored).is_some())
    }

    /// A voice in the cloud is set up, whether it speaks now or not: DuoWave's stays the home's choice while its
    /// budget is spent, and the windows that offer «Облачный голос» go on showing it.
    pub fn voice_set_up(&self) -> bool {
        let stored = self.stored();
        self.active && (stored.duowave(Part::Voice) || self.voice_config_in(&stored).is_some())
    }

    /// DuoWave's hearing and voice come by themselves, once (the owner's decision 4, 24.12.2026): a part nobody ever
    /// set up, in the panel or in the .env, becomes DuoWave's when the account first shows the service. A part a
    /// person set, to «Выключено» too, stays as it is. The parts taken now; where each is then used (a station after
    /// its helpers, a computer only without engines of its own) is the caller's.
    pub fn take_duowave(&self) -> Vec<Part> {
        if !self.active {
            return Vec::new();
        }
        let mut stored = self.stored();
        let mut taken = Vec::new();
        for part in Part::DUOWAVES {
            if stored.part(part).is_some() || self.set_up_in(&stored, part) || self.duowave(part).is_none() {
                continue;
            }
            stored.put(part, Some(Choice::of(Service::DUOWAVE)));
            taken.push(part);
        }
        if taken.is_empty() {
            return taken;
        }
        match self.keep(&stored, None) {
            Ok(()) => {
                let parts: Vec<&str> = taken.iter().map(|part| part.as_str()).collect();
                tracing::info!(target: "speech", "DuoWave serves by itself: {}", parts.join(", "));
                taken
            }
            Err(error) => {
                tracing::warn!(target: "speech", "DuoWave's parts are not remembered: {}", error.message);
                Vec::new()
            }
        }
    }

    /// The setting as it is from now on, and an event for each part that changed: what hears and what speaks is looked
    /// up later, when an answer sounded wrong (docs/architecture/course.md, `speech.change`).
    fn keep(&self, stored: &Stored, actor: Option<Actor>) -> Result<(), ApiError> {
        let before = self.stored();
        // Set up anew, perhaps with another key: the service is to be heard again.
        lock(&self.refusals.0).clear();
        match *stored == Stored::default() {
            true => self.settings.forget(&CLOUD_SPEECH)?,
            false => {
                let value = serde_json::to_value(stored).map_err(ApiError::internal)?;
                self.settings.set(&CLOUD_SPEECH, &value, actor.clone())?;
            }
        }
        let (who, how) = match &actor {
            Some(actor) => (course::person(&actor.id), How::Said),
            None => (course::DUOWAVE.to_string(), How::Seen),
        };
        for part in Part::ALL {
            let (was, is) = (before.part(part), stored.part(part));
            if was == is {
                continue;
            }
            let id = |choice: Option<&Choice>| choice.map(|choice| choice.service.id().to_string());
            let mut data = serde_json::json!({ "part": part.as_str(), "from": id(was), "to": id(is) });
            for (name, value) in
                [("model", is.and_then(|one| one.model.clone())), ("voice", is.and_then(|one| one.voice.clone()))]
            {
                if let Some(value) = value {
                    data[name] = value.into();
                }
            }
            let event = Event::new(course::NONE, kinds::SPEECH_CHANGE, who.clone(), how).data(data);
            self.settings.course().write(event);
        }
        Ok(())
    }

    /// The subscription was turned off in this home (`AccountBoard::on`): the parts DuoWave serves are given back and
    /// stand as nobody ever set them up, so the .env's or none serve again, and its voices are forgotten. The parts
    /// given back; where each was used is the caller's, as at `take_duowave`.
    pub fn give_back_duowave(&self) -> Vec<Part> {
        let mut stored = self.stored();
        let given: Vec<Part> = Part::DUOWAVES.into_iter().filter(|part| stored.duowave(*part)).collect();
        for part in &given {
            stored.put(*part, None);
        }
        if !given.is_empty() {
            match self.keep(&stored, None) {
                Ok(()) => {
                    let parts: Vec<&str> = given.iter().map(|part| part.as_str()).collect();
                    tracing::info!(target: "speech", "DuoWave serves no more: {}", parts.join(", "));
                }
                Err(error) => {
                    tracing::warn!(target: "speech", "DuoWave's parts are not given back: {}", error.message);
                    return Vec::new();
                }
            }
        }
        if self.settings.get(&DUOWAVE_VOICES, None).is_some() {
            if let Err(error) = self.settings.forget(&DUOWAVE_VOICES) {
                tracing::warn!(target: "speech", "DuoWave's voices are not forgotten: {}", error.message);
            }
        }
        *lock(&self.voices.read) = None;
        *lock(&self.voices.tried) = None;
        lock(&self.voices.refused).clear();
        given
    }

    fn part_view(&self, part: Part) -> PartView {
        let stored = self.stored();
        let (choice, from_env) = match stored.part(part) {
            Some(choice) => (choice.clone(), false),
            None => {
                let env = match part {
                    Part::Hearing => self.hearing_config().map(|asr| (asr.base_url, asr.model, None)),
                    Part::Voice => self.voice_config().map(|own| (own.base_url, own.model, Some(own.voice))),
                    Part::Live => None,
                };
                match env {
                    Some((url, model, voice)) => {
                        let model = Some(model);
                        (Choice { model, voice, url: Some(url), ..Choice::of(Service::CUSTOM) }, true)
                    }
                    None => (Choice::of(Service::OFF), false),
                }
            }
        };
        let duowave = choice.service == Service::DUOWAVE;
        let card = choice.service.card();
        let key_set = match duowave {
            true => self.duowave(part).is_some(),
            false => !from_env && self.key(&choice.service, part).is_some(),
        };
        let ready = self.set_up_in(&stored, part) && self.open(&stored, part);
        let voice = match card.and_then(|card| card.live.as_ref()).filter(|_| part == Part::Live) {
            Some(live) => Some(live_voice(&stored, &choice, live)),
            None => non_empty(&choice.voice),
        };
        PartView {
            stops: card.and_then(|card| stopping(card, part, &non_empty(&choice.model)?)),
            // DuoWave names its model itself: the panel shows none.
            model: non_empty(&choice.model).filter(|_| !duowave),
            voice,
            voice_title: choice.voice_title,
            url: non_empty(&choice.url),
            ready,
            key_set,
            key_shared: duowave || card.is_some_and(|card| card.key.shared),
            from_env,
            problem: match duowave {
                true => self.duowave_problem(part),
                false => self.refusals.of(part, &choice.service),
            },
            service: choice.service,
        }
    }

    /// The services that have a card, for the panel: what each does and whether its key is here.
    fn services_view(&self) -> Vec<ServiceView> {
        let view = |card: &'static Card| ServiceView {
            id: card.id,
            title: card.title,
            key_page: card.key.page,
            key_begins: card.key.begins,
            // One key for every part, wherever it was pasted.
            key_set: self.key(&card.service(), Part::Hearing).is_some(),
            key_shared: card.key.shared,
            hearing: card.hearing.as_ref().map(|hearing| ServicePart {
                models: hearing.models,
                hour: hearing.hour,
                live: hearing.live,
                voice: None,
            }),
            voice: card.voice.as_ref().map(|voice| ServicePart {
                models: voice.models,
                hour: voice.hour,
                live: false,
                voice: Some(voice.voice),
            }),
            live: card.live.as_ref().map(|live| ServicePart {
                models: live.models,
                hour: live.hour,
                live: false,
                voice: Some(live.voice),
            }),
            note: card.note.map(|note| note()),
        };
        CARDS.iter().map(view).collect()
    }

    /// A service's voice whatever speaks for the home, for a line of an app or a sample: by its key in the safe, with
    /// the model the home chose for the same service. None: no such service here, or no key.
    pub fn voice_by_key(&self, service: &Service, voice: &str) -> Option<OwnSpeechConfig> {
        let card = service.card()?.voice.as_ref()?;
        let key = self.key(service, Part::Voice)?;
        let chosen = self.stored().voice.filter(|choice| choice.service == *service).and_then(|choice| choice.model);
        Some(by_card(card, key, non_empty(&chosen).as_deref(), Some(voice.to_string())))
    }

    /// The voices a service's live model has.
    pub fn live_voices_of(&self, service: &Service) -> Result<Vec<NamedVoice>, ApiError> {
        let live = service.card().and_then(|card| card.live.as_ref());
        let live = live.ok_or_else(|| ApiError::not_found(no_live_talk(service)))?;
        Ok(live.voices.iter().map(|voice| NamedVoice::of(voice)).collect())
    }

    /// A service's voices to choose from: its own list where it has one, read with its key and kept for an hour, else
    /// the ones we know. Asked only when a person opens the choice, so no service hears of a home that does not use it.
    pub async fn voices_of(&self, service: &Service, model: Option<&str>) -> Result<Vec<NamedVoice>, ApiError> {
        let card = service.card();
        let known = card.and_then(|card| Some((card, card.voice.as_ref()?)));
        let Some((card, voice)) = known else {
            return Err(ApiError::not_found(crate::tr!(services::service_no_voice, service = service.title())));
        };
        // A woman's voice or a man's: by the service's papers where its list does not say.
        let told = |named: NamedVoice| NamedVoice { sex: named.sex.or_else(|| (voice.sex)(&named.id)), ..named };
        let ours: Vec<NamedVoice> = voice.voices.iter().map(|voice| told(NamedVoice::of(voice))).collect();
        let Some(list) = &voice.list else { return Ok(ours) };
        let Some(key) = self.key(service, Part::Voice) else {
            return match ours.is_empty() {
                true => Err(ApiError::conflict(crate::tr!(services::voices_need_key, service = card.title))),
                false => Ok(ours),
            };
        };
        let model = model_on(model, voice.models, voice.stops, &today()).0;
        let place = (card.id.to_string(), model.clone());
        if let Some(read) = lock(&self.lists).get(&place) {
            if read.key == key && read.at.elapsed() < VOICES_KEPT {
                return Ok(read.voices.clone());
            }
        }
        let request = crate::utils::http::client().get(cards::asked_at(&(list.url)(&model))).timeout(CHECK_FOR);
        let answer = match card.key.signs(request, &key).send().await {
            Ok(answer) if answer.status().is_success() => answer.json::<Value>().await.map_err(|why| why.to_string()),
            Ok(answer) => Err(format!("HTTP {}", answer.status().as_u16())),
            Err(why) => Err(why.to_string()),
        };
        let voices = answer.map(|answer| {
            let named = (list.read)(&answer, &model).into_iter().filter(|voice| voice_id(&voice.id));
            named.take(VOICES_MOST).map(told).collect::<Vec<_>>()
        });
        match voices {
            Ok(voices) if !voices.is_empty() => {
                let read = ListRead { key, at: Instant::now(), voices: voices.clone() };
                lock(&self.lists).insert(place, read);
                Ok(voices)
            }
            Ok(_) => Ok(ours),
            Err(why) if ours.is_empty() => {
                Err(ApiError::bad_gateway(crate::tr!(services::service_does_not, error = why)))
            }
            Err(why) => {
                tracing::warn!(target: "speech", "the voices of {} are not read: {why}", card.title);
                Ok(ours)
            }
        }
    }

    /// A voice's name for people, when its service's list was read.
    fn voice_title(&self, service: &Service, voice: &str) -> Option<String> {
        let lists = lock(&self.lists);
        let mut read = lists.iter().filter(|((of, _), _)| of == service.id()).flat_map(|(_, read)| &read.voices);
        read.find(|one| one.id == voice && one.title != one.id).map(|one| one.title.clone())
    }

    /// DuoWave for the panel: None while nobody signed in.
    fn duowave_view(&self) -> Option<DuowaveView> {
        let link = self.account.get().filter(|link| link.board.reach().is_some())?;
        let part = |part: Part| {
            let offered = self.duowave(part).is_some();
            let closed = part.usage().and_then(|usage| link.board.closed_now(usage)).filter(|_| offered);
            DuowavePart { offered, open: offered && closed.is_none(), problem: closed.map(|hold| (link.words)(&hold)) }
        };
        let language = crate::locale::text::household_now();
        Some(DuowaveView {
            hearing: part(Part::Hearing),
            voice: part(Part::Voice),
            voices: self.voices.shown(),
            default_voice: self.voices.pick(None, language.as_deref()),
        })
    }

    pub fn view(&self) -> CloudSpeechView {
        CloudSpeechView {
            active: self.active,
            hearing: self.part_view(Part::Hearing),
            voice: self.part_view(Part::Voice),
            live: self.part_view(Part::Live),
            duowave: self.duowave_view(),
            services: self.services_view(),
            defaults: Defaults::of_cards(),
        }
    }

    /// Whether a change can stand at all; nothing is kept or sent yet.
    fn may(&self, change: &Change) -> Result<(), ApiError> {
        let (service, part) = (&change.service, change.part);
        let refused = |why: String| Err(ApiError::bad_request(why));
        if let Some(card) = service.card() {
            if address_on(card, part).is_none() {
                return refused(match part {
                    Part::Hearing => crate::tr!(services::service_no_hearing, service = card.title),
                    Part::Voice => crate::tr!(services::service_no_voice, service = card.title),
                    Part::Live => no_live_talk(service),
                });
            }
            if let Some(why) = non_empty(&change.key).and_then(|key| of_another(card, &key)) {
                return refused(why);
            }
        } else if ![Service::DUOWAVE, Service::CUSTOM, Service::OFF].contains(service) {
            return refused(crate::tr!(services::service_unknown, service = service.id()));
        } else if part == Part::Live && *service != Service::OFF {
            return refused(crate::tr!(services::live_by_service));
        }
        if *service == Service::DUOWAVE {
            // Only what the plan holds can be chosen; why it cannot is said in a person's words.
            if self.duowave(part).is_none() {
                let why = self.duowave_problem(part).unwrap_or_else(|| crate::tr!(services::not_set_up_2));
                return Err(ApiError::conflict(why));
            }
            if non_empty(&change.voice).is_some_and(|voice| !voice_id(&voice)) {
                return refused(crate::tr!(services::duowave_no_such_voice));
            }
        }
        if *service == Service::CUSTOM {
            let url = non_empty(&change.url)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(services::service_needs_address)))?;
            if url::Url::parse(&url).is_err() {
                return refused(crate::tr!(services::address_cannot_be, url = url));
            }
        }
        Ok(())
    }

    /// The panel's change of one part; a key given goes to the safe where that service keeps it.
    pub fn set(&self, change: &Change, actor: Option<Actor>) -> Result<(), ApiError> {
        self.may(change)?;
        let (service, part) = (&change.service, change.part);
        if let (Some(key), Some(id)) = (non_empty(&change.key), key_id(service, part)) {
            self.secrets.set(&id, Some(&key))?;
        }
        let mut stored = self.stored();
        let voice = non_empty(&change.voice);
        let choice = Choice {
            service: service.clone(),
            // DuoWave names its model itself.
            model: non_empty(&change.model).filter(|_| *service != Service::DUOWAVE),
            voice_title: voice.as_deref().and_then(|voice| self.voice_title(service, voice)),
            voice,
            url: non_empty(&change.url).filter(|_| *service == Service::CUSTOM),
        };
        stored.put(part, Some(choice));
        self.keep(&stored, actor)
    }

    /// A change that holds only if the service answers with its key, the one given or the one in the safe. Refused, the
    /// key is kept nowhere and the choice before it stays: for most services it is «Мышление»'s key too.
    pub async fn connect(&self, change: &Change, actor: Option<Actor>) -> Result<(), ApiError> {
        self.may(change)?;
        let key = non_empty(&change.key).or_else(|| self.key(&change.service, change.part));
        let problem = match (change.service.card(), non_empty(&change.url)) {
            (Some(card), _) => match key {
                Some(key) => takes(card, &key).await,
                None => Some(crate::tr!(services::no_service_key, service = card.title)),
            },
            (None, Some(url)) if change.service == Service::CUSTOM => check_models(&url, key.as_deref()).await,
            (None, _) => None,
        };
        match problem {
            Some(problem) => Err(ApiError::bad_request(problem)),
            None => self.set(change, actor),
        }
    }

    /// A service's key, kept once the service took it: from then on the service can be chosen. Nobody's work changes.
    pub async fn keep_key(&self, service: &Service, key: &str) -> Result<(), ApiError> {
        let unknown = || ApiError::not_found(crate::tr!(services::service_unknown, service = service.id()));
        let card = service.card().ok_or_else(unknown)?;
        let key = key.trim();
        let problem = match key.is_empty() {
            true => Some(crate::tr!(services::no_service_key, service = card.title)),
            false => match of_another(card, key) {
                Some(why) => Some(why),
                None => takes(card, key).await,
            },
        };
        if let Some(problem) = problem {
            return Err(ApiError::bad_request(problem));
        }
        self.secrets.set(card.key.at, Some(key))?;
        // What it refused with the key before is no word of this one.
        lock(&self.refusals.0).retain(|(_, by, _)| by != service);
        Ok(())
    }

    /// Takes a service's key out of the safe, and gives back every part the service did: they stand as if nobody had ever
    /// set them up. The parts given back; who does them now is the caller's, as at `give_back_duowave`.
    pub fn forget_service(&self, service: &Service, actor: Option<Actor>) -> Result<Vec<Part>, ApiError> {
        let unknown = || ApiError::not_found(crate::tr!(services::service_unknown, service = service.id()));
        let key = service.card().ok_or_else(unknown)?.key.at;
        let mut stored = self.stored();
        let by_it = |part: &Part| stored.part(*part).is_some_and(|choice| choice.service == *service);
        let given: Vec<Part> = Part::ALL.into_iter().filter(by_it).collect();
        for part in &given {
            stored.put(*part, None);
        }
        if !given.is_empty() {
            self.keep(&stored, actor)?;
        }
        lock(&self.lists).retain(|(of, _), _| of != service.id());
        self.secrets.delete(key)?;
        Ok(given)
    }

    /// Whether the service answers with this key: at its card's address for that, at one's own by `GET /models`. None —
    /// it does; Some — why not, in words.
    pub async fn check(&self, part: Part) -> Option<String> {
        if self.stored().duowave(part) {
            if part == Part::Voice {
                self.refresh_voices().await;
            }
            if let Some(problem) = self.duowave_problem(part) {
                return Some(problem);
            }
        }
        if let Some(card) = self.stored().part(part).and_then(|choice| choice.service.card()) {
            let Some(key) = self.key(&card.service(), part) else { return Some(self.why_not(part)) };
            return takes(card, &key).await;
        }
        let (base, key) = match part {
            Part::Hearing => match self.hearing_config() {
                Some(asr) => (asr.base_url, asr.api_key),
                None => return Some(self.why_not(part)),
            },
            Part::Voice => match self.voice_config() {
                Some(own) => (own.base_url, own.api_key),
                None => return Some(self.why_not(part)),
            },
            Part::Live => return Some(self.why_not(part)),
        };
        check_models(&base, key.as_deref()).await
    }

    fn why_not(&self, part: Part) -> String {
        let not_set_up = || crate::tr!(services::not_set_up_2);
        match self.stored().part(part).map(|choice| &choice.service) {
            Some(service) if *service == Service::DUOWAVE => self.duowave_problem(part).unwrap_or_else(not_set_up),
            Some(service) if *service == Service::CUSTOM => crate::tr!(services::service_has_no),
            Some(service) => match service.card() {
                Some(card) => crate::tr!(services::no_service_key, service = card.title),
                None if *service == Service::OFF => not_set_up(),
                None => crate::tr!(services::service_unknown, service = service.id()),
            },
            None => not_set_up(),
        }
    }
}

/// The voice a live model speaks with: the one the home has at the same service for everything else, when the model knows
/// it, so that one choice holds for both. Else the one named for the talk, else the service's first.
fn live_voice(stored: &Stored, choice: &Choice, live: &cards::Live) -> String {
    let usual = stored.voice.as_ref().filter(|usual| usual.service == choice.service).and_then(|usual| {
        non_empty(&usual.voice).or_else(|| Some(usual.service.card()?.voice.as_ref()?.voice.to_string()))
    });
    usual
        .filter(|voice| live.voices.contains(&voice.as_str()))
        .or_else(|| non_empty(&choice.voice))
        .unwrap_or_else(|| live.voice.into())
}

/// How a service's voice is asked for by its card.
fn by_card(card: &cards::Voice, key: String, named: Option<&str>, chosen: Option<String>) -> OwnSpeechConfig {
    OwnSpeechConfig {
        base_url: card.url.into(),
        api_key: Some(key),
        model: model_on(named, card.models, card.stops, &today()).0,
        voice: chosen.unwrap_or_else(|| card.voice.into()),
        format: card.format.into(),
        timeout_ms: card.timeout_ms,
    }
}

/// The model a person named, when its service turns it off: until which day, and what serves after it.
fn stopping(card: &'static Card, part: Part, named: &str) -> Option<Stopping> {
    let (models, stops): (_, &'static [Stops]) = match part {
        Part::Hearing => card.hearing.as_ref().map(|hearing| (hearing.models, hearing.stops))?,
        Part::Voice => card.voice.as_ref().map(|voice| (voice.models, voice.stops))?,
        Part::Live => card.live.as_ref().map(|live| (live.models, live.stops))?,
    };
    let stops = model_on(Some(named), models, stops, &today()).1?;
    Some(Stopping { on: stops.on, over: today().as_str() >= stops.on, next: models.first()? })
}

/// `GET <base>/audio/voices` with the key: DuoWave's voices and the default one of each language.
async fn read_voices(base: &str, key: &str) -> anyhow::Result<(Vec<CloudVoice>, BTreeMap<String, String>)> {
    let request = crate::utils::http::client().get(format!("{base}/audio/voices")).bearer_auth(key).timeout(CHECK_FOR);
    let answer = crate::core::account::marked(request).send().await?;
    anyhow::ensure!(answer.status().is_success(), "HTTP {}", answer.status().as_u16());
    let body: Value = answer.json().await?;
    Ok(voices_of(&body))
}

/// A key pasted in the wrong place is not sent to a service it does not belong to. None: it may be this one's.
fn of_another(card: &Card, key: &str) -> Option<String> {
    let other = cards::whose_key(key).filter(|other| *other != card.title)?;
    Some(crate::tr!(services::key_of_another, other = other, service = card.title))
}

/// Whether a service takes the key, asked where its card says: only the key can be wrong there, and Gemini tells of a wrong
/// one with a 400. None — it does.
async fn takes(card: &Card, key: &str) -> Option<String> {
    let asked = crate::utils::http::client().get(cards::asked_at(card.key.check));
    answers(card.key.signs(asked, key), &[400, 401, 403]).await
}

/// `GET <base>/models` with the key: whether a cloud answers it. None — it does.
pub async fn check_models(base: &str, key: Option<&str>) -> Option<String> {
    let request = crate::utils::http::client().get(format!("{}/models", base.trim_end_matches('/')));
    let signed = match key {
        Some(key) => request.bearer_auth(key),
        None => request,
    };
    answers(signed, &[401, 403]).await
}

/// Whether a service answers a request with success; `refuses`: the codes that speak of the key. None — it does.
async fn answers(request: reqwest::RequestBuilder, refuses: &[u16]) -> Option<String> {
    let status = match request.timeout(CHECK_FOR).send().await {
        Ok(answer) if answer.status().is_success() => return None,
        Ok(answer) => answer.status().as_u16(),
        Err(error) => return Some(crate::tr!(services::service_does_not, error = error)),
    };
    Some(match refuses.contains(&status) {
        true => crate::tr!(services::service_did_not_accept, status = status),
        false => crate::tr!(services::service_answered_status, status = status),
    })
}

/// The station's recognition chain asks the cloud through it (src/home_server/chain.rs).
pub trait CloudHearing: Send + Sync {
    fn recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>>;

    /// How a phrase it was given ended. None: it was heard.
    fn went(&self, _error: Option<&anyhow::Error>) {}
}

impl CloudHearing for CloudSpeech {
    fn recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>> {
        CloudSpeech::recognizer(self)
    }

    fn went(&self, error: Option<&anyhow::Error>) {
        if let Some(choice) = self.stored().hearing.filter(|choice| choice.service != Service::DUOWAVE) {
            self.refusals.went(Part::Hearing, &choice.service, error);
        }
    }
}

/// One recognizer, set once (tests, a chain without the panel).
impl CloudHearing for Option<Arc<dyn SpeechRecognizer>> {
    fn recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>> {
        self.clone()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartView {
    pub service: Service,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// The voice's name for people, where the service keeps its voices by an id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_title: Option<String>,
    /// The model named here is being turned off by its service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stops: Option<Stopping>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// It hears (speaks) now: set up, with its key.
    pub ready: bool,
    /// Its key is in the safe.
    pub key_set: bool,
    /// The key is the brain's too.
    pub key_shared: bool,
    /// Set up in the .env, not in the panel.
    pub from_env: bool,
    /// DuoWave's part that does not work now: why, in a person's words («Бюджет DuoWave закончился. Он обновится 24
    /// января.»). Of another service: why it did not take the last phrase.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// One part as DuoWave offers it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuowavePart {
    /// The plan holds it: it can be chosen, with no key, address or download.
    pub offered: bool,
    /// It serves now: nothing of the budget or the plan closes it.
    pub open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// DuoWave by subscription, for «Слух» and «Голос».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuowaveView {
    pub hearing: DuowavePart,
    pub voice: DuowavePart,
    /// The voices of the cloud hub's list, those of other plans marked.
    pub voices: Vec<CloudVoice>,
    /// The voice that speaks when none is chosen: the default of the home's language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_voice: Option<String>,
}

/// A model that its service turns off.
#[derive(Debug, Clone, Serialize)]
pub struct Stopping {
    /// The first day it does not work, `2027-02-26`.
    pub on: &'static str,
    /// That day has come: the next one serves already.
    pub over: bool,
    /// The model that serves from that day.
    pub next: &'static str,
}

/// A service that has a card (speech/services/cards.rs), as the panel offers it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub id: &'static str,
    pub title: &'static str,
    /// Where a person gets a key.
    pub key_page: &'static str,
    /// How its keys begin, where that tells them from another service's.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub key_begins: &'static [&'static str],
    pub key_set: bool,
    /// The key is the brain's too.
    pub key_shared: bool,
    /// It hears; absent: it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearing: Option<ServicePart>,
    /// It speaks; absent: it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<ServicePart>,
    /// A model of its talks with a person by itself; absent: it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<ServicePart>,
    /// What to know before a key is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What a service hears, speaks or talks with.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicePart {
    /// The first serves while nobody named one.
    pub models: &'static [&'static str],
    /// Dollars for an hour of sound, where the service names a price for it. Of a live talk: the most it can be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// It hears a phrase while it is said: the sound goes out as it comes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// The voice that speaks while nobody chose one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSpeechView {
    /// This gateway may hear and speak through it: the station after its helpers, a computer as its person chose.
    pub active: bool,
    pub hearing: PartView,
    pub voice: PartView,
    /// The live talk (docs/plans/audio-providers.md, stage 4): a computer's only so far.
    pub live: PartView,
    /// DuoWave by subscription; absent while nobody signed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duowave: Option<DuowaveView>,
    /// Those a person connects with a key of their own.
    pub services: Vec<ServiceView>,
    pub defaults: Defaults,
}

/// What a panel before 0.47 reads in place of `services`: a computer's panel opens a speaker's setting, and one of the
/// two may be older. Without it that panel shows an empty window.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Defaults {
    pub openai_hearing_model: &'static str,
    pub groq_hearing_model: &'static str,
    pub openai_voice_model: &'static str,
    pub openai_voice: &'static str,
    pub openai_voices: &'static [&'static str],
}

impl Defaults {
    fn of_cards() -> Defaults {
        let card = |id: &str| CARDS.iter().find(|card| card.id == id);
        let hears = |id: &str| card(id).and_then(|card| card.hearing.as_ref()?.models.first().copied());
        let voice = card("openai").and_then(|card| card.voice.as_ref());
        Defaults {
            openai_hearing_model: hears("openai").unwrap_or_default(),
            groq_hearing_model: hears("groq").unwrap_or_default(),
            openai_voice_model: voice.and_then(|voice| voice.models.first().copied()).unwrap_or_default(),
            openai_voice: voice.map(|voice| voice.voice).unwrap_or_default(),
            openai_voices: voice.map(|voice| voice.voices).unwrap_or_default(),
        }
    }
}

/// `PUT /api/v1/speech/cloud`: one part.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub part: Part,
    pub service: Service,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    /// The service is asked first, and a change it refuses is not kept.
    #[serde(default)]
    pub check: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct CheckBody {
    part: Part,
}

#[derive(Debug, Clone, Serialize)]
struct CheckView {
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

pub fn routes<S: crate::speech::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/speech/cloud", get(view).put(change))
        .route("/api/v1/speech/cloud/check", post(check))
        .route("/api/v1/speech/cloud/voices", get(voices))
        .route("/api/v1/speech/cloud/voices/{id}/sample", get(sample))
}

/// `GET /api/v1/speech/cloud/voices/{id}/sample`: the sound of a DuoWave voice, to hear it before choosing.
async fn sample(
    Uses(cloud_speech): Uses<Arc<CloudSpeech>>,
    caller: Caller,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;
    caller.permitted(CONNECTORS_VIEW)?;
    let (kind, sound) = cloud_speech.sample(&id).await?;
    let headers = [
        (axum::http::header::CONTENT_TYPE, kind),
        (axum::http::header::CACHE_CONTROL, "private, max-age=3600".to_string()),
    ];
    Ok((headers, sound).into_response())
}

#[derive(Debug, Clone, Deserialize)]
struct VoicesQuery {
    service: Service,
    #[serde(default)]
    model: Option<String>,
    /// `live`: the voices of its live model.
    #[serde(default)]
    part: Option<Part>,
}

#[derive(Debug, Clone, Serialize)]
struct VoicesView {
    voices: Vec<NamedVoice>,
}

/// `GET /api/v1/speech/cloud/voices?service=&model=&part=`: a service's voices to choose from.
async fn voices(
    Uses(cloud_speech): Uses<Arc<CloudSpeech>>,
    caller: Caller,
    axum::extract::Query(asked): axum::extract::Query<VoicesQuery>,
) -> ApiResult<VoicesView> {
    caller.permitted(CONNECTORS_VIEW)?;
    let voices = match asked.part {
        Some(Part::Live) => cloud_speech.live_voices_of(&asked.service)?,
        _ => cloud_speech.voices_of(&asked.service, asked.model.as_deref()).await?,
    };
    Ok(ok(VoicesView { voices }))
}

async fn view(Uses(cloud_speech): Uses<Arc<CloudSpeech>>, caller: Caller) -> ApiResult<CloudSpeechView> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(cloud_speech.view()))
}

async fn change(
    Uses(cloud_speech): Uses<Arc<CloudSpeech>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<CloudSpeechView> {
    caller.permitted(MODELS_MANAGE)?;
    if !cloud_speech.active() {
        return Err(ApiError::conflict(crate::tr!(services::cloud_hearing_and)));
    }
    let change: Change = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    match change.check {
        true => cloud_speech.connect(&change, caller.actor()).await?,
        false => cloud_speech.set(&change, caller.actor())?,
    }
    tracing::info!(target: "speech", "cloud {}: {}", change.part.as_str(), change.service.title());
    Ok(ok(cloud_speech.view()))
}

async fn check(
    Uses(cloud_speech): Uses<Arc<CloudSpeech>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<CheckView> {
    caller.permitted(CONNECTORS_VIEW)?;
    let body: CheckBody = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    Ok(ok(CheckView { problem: cloud_speech.check(body.part).await }))
}

#[cfg(test)]
mod tests {
    use axum::http::{header::AUTHORIZATION, HeaderMap, StatusCode};

    use super::*;
    use crate::config::{Config, Env};
    use crate::core::events::EventBus;
    use crate::speech::services::cards::Key;
    use crate::storage::Db;

    fn cloud(pairs: &[(&str, &str)], active: bool) -> CloudSpeech {
        let config = Config::for_tests(&Env::from_pairs(pairs.iter().copied()));
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let secrets = Arc::new(SecretsService::new(db, None).unwrap());
        CloudSpeech::new(settings, secrets, config.speech.asr, config.gateway.tts.own, active)
    }

    fn change(part: Part, service: Service) -> Change {
        Change { part, service, model: None, voice: None, url: None, key: None, check: false }
    }

    /// A service that has a card, by its id.
    fn by(id: &str) -> Service {
        CARDS.iter().find(|card| card.id == id).unwrap().service()
    }

    #[test]
    fn without_the_panel_the_envs_cloud_is_the_way_and_a_local_server_is_none() {
        let local = cloud(&[("ASR_BASE_URL", "http://127.0.0.1:8090/v1")], true);
        assert!(!local.hears() && !local.speaks());
        let env = cloud(
            &[
                ("ASR_BASE_URL", "https://api.groq.com/openai/v1"),
                ("TTS_PROVIDER", "mixed"),
                ("TTS_OWN_URL", "https://api.openai.com/v1"),
            ],
            true,
        );
        assert!(env.hears() && env.speaks());
        assert!(env.view().hearing.from_env);
    }

    #[test]
    fn one_openai_key_gives_hearing_and_voice_and_it_is_the_brains() {
        let cloud = cloud(&[], true);
        cloud.set(&change(Part::Hearing, by("openai")), None).unwrap();
        assert!(!cloud.hears(), "no key yet");
        cloud.set(&Change { key: Some("sk-test".into()), ..change(Part::Voice, by("openai")) }, None).unwrap();
        assert_eq!(cloud.secrets.get("llm:openai:key").as_deref(), Some("sk-test"), "the brain's key");
        assert!(cloud.hears() && cloud.speaks(), "the same key hears and speaks");
        let hearing = cloud.hearing_config().unwrap();
        assert_eq!((hearing.base_url.as_str(), hearing.model.as_str()), (OPENAI, "gpt-transcribe"));
        assert_eq!(cloud.speech().unwrap().description(), "gpt-realtime-2.1-mini/marin via https://api.openai.com/v1");
        // A model of the common form, typed by a person, is asked for as before.
        let typed = Change { model: Some("tts-of-tomorrow".into()), ..change(Part::Voice, by("openai")) };
        cloud.set(&typed, None).unwrap();
        let common = "tts-of-tomorrow/marin via https://api.openai.com/v1/audio/speech";
        assert_eq!(cloud.speech().unwrap().description(), common);
    }

    const OPENAI: &str = "https://api.openai.com/v1";

    #[test]
    fn every_service_is_set_up_by_its_card_with_nothing_but_a_key() {
        for card in CARDS {
            let cloud = cloud(&[], true);
            cloud.secrets.set(card.key.at, Some("a-key")).unwrap();
            assert!(cloud.view().services.iter().any(|one| one.id == card.id && one.key_set), "{}", card.id);
            match &card.hearing {
                Some(hearing) => {
                    cloud.set(&change(Part::Hearing, card.service()), None).unwrap();
                    let set = cloud.hearing_config().unwrap();
                    assert_eq!((set.base_url.as_str(), set.model.as_str()), (hearing.url, hearing.models[0]));
                    assert_eq!(set.api_key.as_deref(), Some("a-key"));
                    let recognizer = cloud.recognizer().unwrap();
                    assert!(recognizer.description().contains(hearing.models[0]), "{}", card.id);
                }
                None => assert!(cloud.set(&change(Part::Hearing, card.service()), None).is_err(), "{}", card.id),
            }
            match &card.voice {
                Some(voice) => {
                    cloud.set(&change(Part::Voice, card.service()), None).unwrap();
                    let set = cloud.voice_config().unwrap();
                    assert_eq!((set.base_url.as_str(), set.model.as_str()), (voice.url, voice.models[0]));
                    assert_eq!((set.voice.as_str(), set.format.as_str()), (voice.voice, voice.format));
                    assert_eq!(set.timeout_ms, voice.timeout_ms);
                    assert!(cloud.speaks() && cloud.speech().is_some(), "{}", card.id);
                }
                None => assert!(cloud.set(&change(Part::Voice, card.service()), None).is_err(), "{}", card.id),
            }
            match &card.live {
                Some(live) => {
                    assert!(cloud.live().is_none(), "{}: the key alone turns no live talk on", card.id);
                    cloud.set(&change(Part::Live, card.service()), None).unwrap();
                    let set = cloud.live().unwrap();
                    assert_eq!((set.service, set.model.as_str()), (card.id, live.models[0]));
                    assert!(cloud.view().live.ready, "{}", card.id);
                }
                None => assert!(cloud.set(&change(Part::Live, card.service()), None).is_err(), "{}", card.id),
            }
            // «Выход в интернет» knows every address the key goes to.
            let hosts = panel_hosts(&cloud.settings);
            assert!(hosts.iter().any(|(_, _, url)| url == card.key.check), "{}", card.id);
        }
    }

    #[test]
    fn a_live_talk_is_off_until_a_person_turns_it_on_with_a_service_of_the_list() {
        let cloud = cloud(&[("ASR_BASE_URL", OPENAI), ("TTS_PROVIDER", "own"), ("TTS_OWN_URL", OPENAI)], true);
        let off = cloud.view().live;
        assert_eq!((off.service, off.ready, off.from_env), (Service::OFF, false, false), "no .env sets it");
        for service in [Service::DUOWAVE, Service::CUSTOM] {
            let own = Some("https://live.example.com/v1".to_string());
            assert!(cloud.set(&Change { url: own, ..change(Part::Live, service) }, None).is_err());
        }
        // Chosen before its key is here: nothing talks yet, and the panel sees why.
        cloud.set(&change(Part::Live, by("openai")), None).unwrap();
        assert!(cloud.live().is_none() && !cloud.view().live.ready);
        assert!(cloud.why_not(Part::Live).contains("OpenAI"));
        let voice =
            Change { voice: Some("cedar".into()), key: Some("sk-1".into()), ..change(Part::Live, by("openai")) };
        cloud.set(&voice, None).unwrap();
        let (_, _, config) = cloud.live_config_in(&cloud.stored()).unwrap();
        assert_eq!((config.voice.as_str(), config.api_key.as_str()), ("cedar", "sk-1"));
        assert!(cloud.live().is_some() && !cloud.view().hearing.key_set, "the .env's hearing stays as it was");
        assert!(panel_hosts(&cloud.settings).iter().any(|(id, _, url)| id == "live:cloud" && url == OPENAI));
        let voices = cloud.live_voices_of(&by("openai")).unwrap();
        assert!(voices.iter().any(|one| one.id == "cedar") && cloud.live_voices_of(&by("groq")).is_err());
        cloud.set(&change(Part::Live, Service::OFF), None).unwrap();
        assert!(cloud.live().is_none());
    }

    #[test]
    fn the_live_talk_speaks_in_the_voice_the_home_has_at_the_same_service() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:openai:key", Some("sk-1")).unwrap();
        cloud.secrets.set("llm:gemini:key", Some("AIza1")).unwrap();
        let named = |part, id: &str, voice: &str| {
            let voice = Some(voice.to_string()).filter(|voice| !voice.is_empty());
            cloud.set(&Change { voice, ..change(part, by(id)) }, None).unwrap();
        };
        let speaks = || {
            let (_, _, config) = cloud.live_config_in(&cloud.stored()).unwrap();
            assert_eq!(cloud.view().live.voice.as_deref(), Some(config.voice.as_str()), "the screens say the same");
            config.voice
        };
        // Its own first voice, then the one named for the talk, while the home speaks by another.
        named(Part::Live, "openai", "");
        assert_eq!(speaks(), "marin");
        named(Part::Live, "openai", "sage");
        named(Part::Voice, "gemini", "Puck");
        assert_eq!(speaks(), "sage");
        // One choice for both from here on.
        named(Part::Voice, "openai", "cedar");
        assert_eq!(speaks(), "cedar");
        named(Part::Voice, "openai", "");
        assert_eq!(speaks(), "marin", "nobody named one: the service's own, as in every answer");
        // A voice the live model does not know.
        named(Part::Voice, "openai", "fable");
        assert_eq!(speaks(), "sage");
    }

    #[test]
    fn a_service_taken_away_leaves_no_key_and_no_part() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:openai:key", Some("sk-1")).unwrap();
        cloud.secrets.set("llm:groq:key", Some("gsk_1")).unwrap();
        cloud.set(&change(Part::Hearing, by("groq")), None).unwrap();
        cloud.set(&change(Part::Voice, by("openai")), None).unwrap();
        cloud.set(&change(Part::Live, by("openai")), None).unwrap();
        assert_eq!(cloud.forget_service(&by("openai"), None).unwrap(), [Part::Voice, Part::Live]);
        assert!(cloud.secrets.get("llm:openai:key").is_none() && cloud.live().is_none() && !cloud.speaks());
        assert!(cloud.hears(), "another service goes on");
        assert!(cloud.forget_service(&by("openai"), None).unwrap().is_empty(), "nothing left to take");
        assert!(cloud.forget_service(&Service::CUSTOM, None).is_err());
    }

    #[test]
    fn a_key_of_another_service_is_refused_and_kept_nowhere() {
        let cloud = cloud(&[], true);
        for (id, key) in [("openai", "sk-or-v1-1"), ("openai", "sk-ant-api03-1"), ("groq", "sk-proj-1")] {
            let given = Change { key: Some(key.into()), ..change(Part::Hearing, by(id)) };
            assert!(cloud.set(&given, None).is_err(), "{key} is not {id}'s");
        }
        assert!(cloud.secrets.get("llm:openai:key").is_none() && cloud.secrets.get("llm:groq:key").is_none());
        assert!(!cloud.view().hearing.key_set);
        // A key whose beginning tells nothing goes where the person put it.
        let given = Change { key: Some("0123456789abcdef".into()), ..change(Part::Hearing, by("mistral")) };
        cloud.set(&given, None).unwrap();
        assert!(cloud.hears());
    }

    /// A pretend service that answers a request for its models by the request's headers; its address.
    async fn service(answer: fn(&HeaderMap) -> StatusCode) -> String {
        let models = get(move |headers: HeaderMap| async move { answer(&headers) });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, Router::new().route("/v1/models", models)).await });
        url
    }

    #[tokio::test]
    async fn a_key_the_service_refuses_is_kept_nowhere_and_the_choice_before_it_stays() {
        let url = service(|headers| match headers.get(AUTHORIZATION).is_some_and(|key| key == "Bearer good") {
            true => StatusCode::OK,
            false => StatusCode::UNAUTHORIZED,
        })
        .await;
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:groq:key", Some("gsk_1")).unwrap();
        cloud.set(&change(Part::Hearing, by("groq")), None).unwrap();
        let given = |key: &str| Change {
            url: Some(url.clone()),
            key: Some(key.into()),
            ..change(Part::Hearing, Service::CUSTOM)
        };
        let kept = || (cloud.view().hearing.service, cloud.secrets.get("speech:cloud:hearing:key"));
        let refused = cloud.connect(&given("bad"), None).await.unwrap_err();
        assert!(refused.message.contains("401"), "{}", refused.message);
        assert_eq!(kept(), (by("groq"), None));
        cloud.connect(&given("good"), None).await.unwrap();
        assert_eq!(kept(), (Service::CUSTOM, Some("good".into())));

        // Nothing to ask a service with, and a key of another's: neither goes anywhere.
        assert!(cloud.connect(&change(Part::Voice, by("openai")), None).await.is_err());
        let anothers = Change { key: Some("sk-or-v1-1".into()), ..change(Part::Voice, by("openai")) };
        assert!(cloud.connect(&anothers, None).await.is_err());
        assert!(cloud.secrets.get("llm:openai:key").is_none() && !cloud.view().voice.key_set);
        // The same of a key given with no part of the home's.
        for (service, key) in [(by("openai"), "sk-or-v1-1"), (by("openai"), "  "), (Service::CUSTOM, "sk-1")] {
            assert!(cloud.keep_key(&service, key).await.is_err(), "{key}");
        }
        assert!(cloud.secrets.get("llm:openai:key").is_none() && cloud.secrets.get("speech:cloud:voice:key").is_none());
    }

    #[tokio::test]
    async fn a_400_where_a_card_checks_its_key_is_a_refused_key() {
        let url = service(|headers| match headers.get("x-goog-api-key").is_some_and(|key| key == "good") {
            true => StatusCode::OK,
            false => StatusCode::BAD_REQUEST,
        })
        .await;
        let check: &'static str = format!("{url}/models").leak();
        let key = Key { at: "", shared: false, page: "", begins: &[], header: Some("x-goog-api-key"), check };
        let card = Card { id: "", title: "", key, hearing: None, voice: None, live: None, note: None };
        assert_eq!(takes(&card, "good").await, None);
        let refused = crate::tr!(services::service_did_not_accept, status = 400);
        assert_eq!(takes(&card, "bad").await, Some(refused));
        // At an address of one's own it may speak of anything.
        let answered = crate::tr!(services::service_answered_status, status = 400);
        assert_eq!(check_models(&url, Some("bad")).await, Some(answered));
    }

    #[test]
    fn a_service_that_did_not_take_the_last_phrase_is_shown_with_why_until_it_takes_one() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:groq:key", Some("gsk_1")).unwrap();
        cloud.set(&change(Part::Hearing, by("groq")), None).unwrap();
        let problem = || cloud.view().hearing.problem;
        let went = |error: &str| CloudHearing::went(&cloud, Some(&anyhow::anyhow!(error.to_string())));
        assert_eq!(problem(), None);
        for (error, why) in [
            ("OpenRouter: HTTP 402 Insufficient credits", crate::tr!(services::service_no_money)),
            ("HTTP 429: insufficient_quota You exceeded your quota", crate::tr!(services::service_no_money)),
            ("Gemini: HTTP 429 RESOURCE_EXHAUSTED", crate::tr!(services::service_limit_over)),
            ("Gemini hung up: 1011 You exceeded your current quota", crate::tr!(services::service_limit_over)),
            ("HTTP 401: no such key", crate::tr!(services::service_did_not_accept, status = 401)),
            ("OpenAI: invalid_api_key Incorrect API key", crate::tr!(services::service_did_not_accept, status = 401)),
            ("Gemini hung up: 1008 API key not valid.", crate::tr!(services::service_did_not_accept, status = 401)),
            ("HTTP 500: ", crate::tr!(services::service_answered_status, status = 500)),
            ("Groq: no answer in 20 s", crate::tr!(services::service_did_not_answer)),
        ] {
            went(error);
            assert_eq!(problem(), Some(why), "{error}");
            assert!(cloud.view().hearing.ready, "it is asked again");
        }
        CloudHearing::went(&cloud, None);
        assert_eq!(problem(), None);
        // Another service, or the same one with another key, begins anew.
        went("HTTP 402");
        cloud.set(&change(Part::Hearing, by("groq")), None).unwrap();
        assert_eq!(problem(), None);
    }

    #[test]
    fn a_live_talk_that_is_over_by_itself_tells_why_until_one_opens() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:gemini:key", Some("AIza-1")).unwrap();
        cloud.set(&change(Part::Live, by("gemini")), None).unwrap();
        let problem = || cloud.view().live.problem;
        assert_eq!(problem(), None);
        let quiet = crate::tr!(works::title_does_not, title = by("gemini").title());
        for (error, why) in [
            ("Gemini hung up: 1011 You exceeded your current quota", crate::tr!(services::service_limit_over)),
            ("it did not open in time", quiet.clone()),
            ("Gemini: the line broke", quiet),
        ] {
            assert_eq!(cloud.live_went("gemini", Some(error)), Some(why.clone()), "{error}");
            assert_eq!(problem(), Some(why), "{error}");
        }
        assert_eq!((cloud.live_went("gemini", None), problem()), (None, None));
        assert_eq!(cloud.view().hearing.problem, None, "only of the live talk");
    }

    #[tokio::test]
    async fn the_voice_tells_how_each_phrase_ended() {
        use axum::routing::post;
        let speech = post(|| async { (StatusCode::PAYMENT_REQUIRED, "no credits") });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, Router::new().route("/v1/audio/speech", speech)).await });
        let cloud = cloud(&[], true);
        cloud.set(&Change { url: Some(url), ..change(Part::Voice, Service::CUSTOM) }, None).unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        assert!(cloud.speech().unwrap().synthesize("Привет", &cancel).await.is_err());
        assert_eq!(cloud.view().voice.problem, Some(crate::tr!(services::service_no_money)));
    }

    #[test]
    fn an_id_of_a_newer_version_is_shown_serves_nothing_and_does_not_lose_the_other_part() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:groq:key", Some("gsk_1")).unwrap();
        let newer = serde_json::json!({ "hearing": { "service": "groq" }, "voice": { "service": "newer" } });
        cloud.settings.set(&CLOUD_SPEECH, &newer, None).unwrap();
        assert!(cloud.hears() && !cloud.speaks() && cloud.speech().is_none());
        let view = cloud.view();
        assert_eq!((view.voice.service.id(), view.voice.ready), ("newer", false));
        // It cannot be chosen from here, and choosing the hearing leaves it as it was.
        let of_newer: Service = serde_json::from_value(serde_json::json!("newer")).unwrap();
        assert!(cloud.set(&change(Part::Voice, of_newer.clone()), None).is_err());
        cloud.set(&change(Part::Hearing, Service::OFF), None).unwrap();
        assert_eq!(cloud.view().voice.service, of_newer);
    }

    #[test]
    fn a_model_that_stops_is_told_with_its_day_and_what_serves_after_it() {
        let cloud = cloud(&[("ASR_BASE_URL", OPENAI), ("ASR_MODEL", "whisper-1")], true);
        let given = Change { key: Some("sk-1".into()), ..change(Part::Hearing, by("openai")) };
        cloud.set(&Change { model: Some("gpt-4o-mini-transcribe".into()), ..given.clone() }, None).unwrap();
        let stops = cloud.view().hearing.stops.expect("OpenAI turns it off");
        assert_eq!((stops.on, stops.next), ("2027-02-26", "gpt-transcribe"));
        // Whatever the day is, the model asked for is one that works on it.
        let works = |model: &str| if stops.over { model == "gpt-transcribe" } else { model != "gpt-transcribe" };
        assert!(works(&cloud.hearing_config().unwrap().model));
        cloud.settings.forget(&CLOUD_SPEECH).unwrap();
        assert!(works(&cloud.hearing_config().unwrap().model), "the .env's too");
        cloud.set(&given, None).unwrap();
        assert!(cloud.view().hearing.stops.is_none(), "nobody named a model: the service's own serves");
    }

    #[tokio::test]
    async fn the_voices_to_choose_from_are_ours_until_the_services_list_can_be_read() {
        let cloud = cloud(&[], true);
        let ids = |voices: Vec<NamedVoice>| voices.into_iter().map(|voice| voice.id).collect::<Vec<_>>();
        let openai = CARDS[0].voice.as_ref().unwrap();
        assert_eq!(ids(cloud.voices_of(&by("openai"), None).await.unwrap()), openai.voices);
        assert!(
            !cloud.voices_of(&by("openrouter"), None).await.unwrap().is_empty(),
            "with no key yet: the ones we know"
        );
        // A voice is an id at ElevenLabs, and only the account's list tells them.
        assert!(cloud.voices_of(&by("elevenlabs"), None).await.is_err());
        assert!(
            cloud.voices_of(&by("groq"), None).await.is_err() && cloud.voices_of(&Service::OFF, None).await.is_err()
        );

        // A list that was read answers without asking again, and names the voice that is chosen.
        cloud.secrets.set("voice:elevenlabs:key", Some("a-key")).unwrap();
        let model = CARDS.iter().find(|card| card.id == "elevenlabs").unwrap().voice.as_ref().unwrap().models[0];
        let voices = vec![NamedVoice { title: "George".into(), ..NamedVoice::of("JBF1") }];
        let read = ListRead { key: "a-key".into(), at: Instant::now(), voices };
        lock(&cloud.lists).insert(("elevenlabs".into(), model.into()), read);
        assert_eq!(ids(cloud.voices_of(&by("elevenlabs"), None).await.unwrap()), ["JBF1"]);
        cloud.set(&Change { voice: Some("JBF1".into()), ..change(Part::Voice, by("elevenlabs")) }, None).unwrap();
        let voice = cloud.view().voice;
        assert_eq!((voice.voice.as_deref(), voice.voice_title.as_deref()), (Some("JBF1"), Some("George")));
    }

    #[test]
    fn who_changed_the_hearing_or_the_voice_is_in_the_event_log() {
        let config = Config::for_tests(&Env::from_pairs([("", ""); 0]));
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let cloud = CloudSpeech::new(settings, secrets, config.speech.asr, config.gateway.tts.own, true);
        let actor =
            Actor { kind: crate::core::identity::principal::PrincipalKind::User, id: "7".into(), name: "A".into() };
        let given = Change { key: Some("gsk_secret".into()), ..change(Part::Hearing, by("groq")) };
        cloud.set(&given, Some(actor.clone())).unwrap();
        cloud.set(&given, Some(actor.clone())).unwrap();
        cloud.set(&change(Part::Hearing, Service::OFF), Some(actor)).unwrap();
        let events = course::read(&db, &course::Filter::default()).unwrap();
        let told: Vec<_> = events.iter().map(|one| (&one.event.kind, &one.event.who, one.event.data.clone())).collect();
        assert_eq!(told.len(), 2, "the same choice again is no change: {told:?}");
        assert_eq!(told[0].0, kinds::SPEECH_CHANGE);
        assert_eq!(told[0].1, "person-7");
        assert_eq!(told[0].2, Some(serde_json::json!({ "part": "hearing", "from": null, "to": "groq" })));
        assert_eq!(told[1].2, Some(serde_json::json!({ "part": "hearing", "from": "groq", "to": "off" })));
    }

    #[test]
    fn a_change_builds_the_recognizer_again_and_off_is_none() {
        let cloud = cloud(&[], true);
        cloud.secrets.set("llm:groq:key", Some("gsk")).unwrap();
        cloud.set(&change(Part::Hearing, by("groq")), None).unwrap();
        let first = cloud.recognizer().unwrap();
        assert!(Arc::ptr_eq(&first, &cloud.recognizer().unwrap()), "kept while nothing changed");
        assert!(first.description().contains("whisper-large-v3-turbo"));
        cloud
            .set(&Change { model: Some("whisper-large-v3".into()), ..change(Part::Hearing, by("groq")) }, None)
            .unwrap();
        assert!(cloud.recognizer().unwrap().description().starts_with("whisper-large-v3 "));
        cloud.set(&change(Part::Hearing, Service::OFF), None).unwrap();
        assert!(cloud.recognizer().is_none() && !cloud.hears());
    }

    #[test]
    fn an_own_address_needs_an_address_and_no_key() {
        let cloud = cloud(&[], true);
        assert!(cloud.set(&change(Part::Hearing, Service::CUSTOM), None).is_err());
        cloud
            .set(
                &Change { url: Some("https://speech.example.com/v1/".into()), ..change(Part::Voice, Service::CUSTOM) },
                None,
            )
            .unwrap();
        let voice = cloud.voice_config().unwrap();
        assert_eq!(voice.base_url, "https://speech.example.com/v1", "no key needed");
        assert_eq!(
            (voice.model.as_str(), voice.voice.as_str()),
            ("tts-1", "alloy"),
            "OpenAI's own voice is not theirs"
        );
    }

    #[test]
    fn a_computers_gateway_does_not_use_it() {
        let cloud = cloud(&[("ASR_BASE_URL", "https://api.openai.com/v1")], false);
        assert!(cloud.recognizer().is_none() && !cloud.hears());
    }

    // ───── DuoWave by subscription (docs/plans/cloud-subscription.md, stage 2) ─────

    use crate::core::account::testing::{example, hold, signed_in};

    const DUOWAVE_KEY: &str = "llm:duowave:key";

    fn voices_answer() -> Value {
        serde_json::json!({
            "voices": [
                { "id": "vera", "title": "Вера", "languages": ["ru", "en"], "included": true,
                  "sample_url": "https://api.duowave.dev/v1/audio/voices/vera/sample" },
                { "id": "mark", "title": "Марк", "languages": ["ru"], "included": false,
                  "sample_url": "https://voices.example.com/mark.ogg" },
                { "id": "amy", "title": "Amy", "languages": ["en"], "included": true },
                { "id": "no such id!", "title": "Broken" }
            ],
            "defaults": { "ru": "vera", "en": "amy", "*": "vera" }
        })
    }

    /// A gateway signed in to DuoWave with this account, the cloud hub's voices read.
    fn subscribed_with(pairs: &[(&str, &str)], account: &Value) -> (Arc<CloudSpeech>, Arc<AccountBoard>) {
        let cloud = Arc::new(cloud(pairs, true));
        cloud.secrets.set(DUOWAVE_KEY, Some("dw-test")).unwrap();
        let board = signed_in(DUOWAVE_KEY, DUOWAVE_URL, account);
        cloud.set_account(board.clone(), Box::new(|hold| format!("held: {:?}", hold.why)));
        let (list, defaults) = voices_of(&voices_answer());
        let from = cloud.duowave(Part::Voice).unwrap().list_of();
        *lock(&cloud.voices.read) = Some(VoicesRead { from, at: Some(Instant::now()), list, defaults });
        (cloud, board)
    }

    fn subscribed() -> (Arc<CloudSpeech>, Arc<AccountBoard>) {
        subscribed_with(&[], &example())
    }

    #[test]
    fn duowave_serves_with_the_key_of_the_brain_and_the_names_of_the_account() {
        let (cloud, _) = subscribed();
        assert!(cloud.duowave_offered(Part::Hearing) && cloud.duowave_offered(Part::Voice));
        assert!(!cloud.hears(), "offered is not chosen");
        cloud.set(&change(Part::Hearing, Service::DUOWAVE), None).unwrap();
        cloud.set(&change(Part::Voice, Service::DUOWAVE), None).unwrap();
        assert!(cloud.hears() && cloud.speaks());

        let hearing = cloud.hearing_config().unwrap();
        assert_eq!((hearing.base_url.as_str(), hearing.model.as_str()), (DUOWAVE_URL, "duowave-hearing"));
        assert_eq!((hearing.api_key.as_deref(), hearing.timeout_ms), (Some("dw-test"), 8_000));
        let voice = cloud.voice_config().unwrap();
        assert_eq!((voice.model.as_str(), voice.format.as_str()), ("duowave-voice", "opus"));
        assert!(["vera", "amy"].contains(&voice.voice.as_str()), "a voice the plan holds, by the home's language");
        assert!(cloud.recognizer().unwrap().description().contains("duowave-hearing"));
        assert!(cloud.speech().unwrap().description().contains("duowave-voice"));

        let view = cloud.view();
        assert_eq!((view.hearing.service, view.hearing.ready, view.hearing.key_shared), (Service::DUOWAVE, true, true));
        assert_eq!((view.hearing.model, view.hearing.problem), (None, None), "no model to show, nothing wrong");
        let duowave = view.duowave.unwrap();
        assert!(duowave.hearing.offered && duowave.hearing.open && duowave.voice.open);
        let shown: Vec<(&str, bool, bool)> = duowave
            .voices
            .iter()
            .map(|voice| (voice.id.as_str(), voice.included, voice.sample_url.is_some()))
            .collect();
        // A broken id is left out, and a sample at somebody else's address is not passed on (rule 9).
        assert_eq!(shown, [("vera", true, true), ("mark", false, false), ("amy", true, false)]);
        let hosts = panel_hosts(&cloud.settings);
        assert!(hosts.iter().all(|(_, _, url)| url == DUOWAVE_URL) && hosts.len() == 2);
    }

    #[test]
    fn the_voices_are_kept_for_the_next_start_and_only_for_the_plan_they_were_read_for() {
        let (first, board) = subscribed();
        first.set(&change(Part::Voice, Service::DUOWAVE), None).unwrap();
        assert!(first.looked_again() > VOICES_RETRY, "a list read in this run is good for its hour");
        let from = first.duowave(Part::Voice).unwrap().list_of();
        let (list, defaults) = voices_of(&voices_answer());
        let kept = kept_voices(&from, &list, &defaults);
        assert!(!kept.to_string().contains("dw-test"), "no key is kept with the list");
        first.settings.set(&DUOWAVE_VOICES, &kept, None).unwrap();

        // The next start on the same state: nothing is read from the cloud hub yet.
        let start = |settings: &Arc<SettingsService>| {
            let none: [(&str, &str); 0] = [];
            let config = Config::for_tests(&Env::from_pairs(none));
            let cloud = CloudSpeech::new(
                settings.clone(),
                first.secrets.clone(),
                config.speech.asr,
                config.gateway.tts.own,
                true,
            );
            cloud.set_account(board.clone(), Box::new(|hold| format!("held: {:?}", hold.why)));
            cloud
        };
        let again = start(&first.settings);
        assert!(again.speaks(), "by the kept list, before the cloud hub is asked");
        assert_eq!(again.voice_config().unwrap().voice, first.voice_config().unwrap().voice);
        assert_eq!(again.looked_again(), VOICES_RETRY, "and it is read again within a minute");

        // A list read for another plan is not this plan's.
        let mut others = kept.clone();
        others["tier"] = serde_json::json!("some-other-plan");
        first.settings.set(&DUOWAVE_VOICES, &others, None).unwrap();
        let other = start(&first.settings);
        assert!(!other.speaks() && other.voice_set_up(), "set up, and silent until its own list is read");
    }

    #[test]
    fn a_spent_budget_closes_duowaves_part_says_why_and_the_part_returns_by_itself() {
        let (cloud, board) = subscribed();
        cloud.set(&change(Part::Hearing, Service::DUOWAVE), None).unwrap();
        cloud.set(&change(Part::Voice, Service::DUOWAVE), None).unwrap();
        let first = cloud.recognizer().unwrap();

        board.refused(Use::Hearing, hold(HoldWhy::Budget, Some("plan"), Some(30)));
        assert!(!cloud.hears() && cloud.recognizer().is_none(), "the next way the home has hears");
        assert!(cloud.speaks(), "the voice was not refused");
        let view = cloud.view();
        assert_eq!((view.hearing.ready, view.hearing.problem.as_deref()), (false, Some("held: Budget")));
        let duowave = view.duowave.unwrap();
        assert!(duowave.hearing.offered && !duowave.hearing.open, "still the plan's, closed for now");
        assert_eq!(duowave.hearing.problem.as_deref(), Some("held: Budget"));

        board.served(Use::Hearing);
        assert!(cloud.hears());
        assert!(Arc::ptr_eq(&first, &cloud.recognizer().unwrap()), "the same recognizer, kept through the pause");
    }

    #[test]
    fn the_voice_is_the_chosen_one_while_the_plan_holds_it_else_the_default_of_the_language() {
        let (cloud, _) = subscribed();
        let voices = &cloud.voices;
        assert_eq!(voices.pick(Some("vera"), Some("en")).as_deref(), Some("vera"), "chosen and in the plan");
        assert_eq!(voices.pick(Some("mark"), Some("ru")).as_deref(), Some("vera"), "another plan's: the default");
        assert_eq!(voices.pick(None, Some("en-US")).as_deref(), Some("amy"));
        assert_eq!(voices.pick(None, Some("de")).as_deref(), Some("vera"), "a language without its own default");
        assert_eq!(voices.pick(None, None).as_deref(), Some("amy"), "no language chosen is English");

        // The cloud hub refused a voice the list called the plan's: the next one speaks, and the panel shows it so.
        lock(&voices.refused).insert("amy".into());
        assert_eq!(voices.pick(Some("amy"), Some("en")).as_deref(), Some("vera"));
        assert!(voices.shown().iter().any(|voice| voice.id == "amy" && !voice.included));

        // A chosen voice is kept in the setting and speaks.
        cloud.set(&Change { voice: Some("vera".into()), ..change(Part::Voice, Service::DUOWAVE) }, None).unwrap();
        assert_eq!(cloud.voice_config().unwrap().voice, "vera");
        assert!(cloud
            .set(&Change { voice: Some("no such id!".into()), ..change(Part::Voice, Service::DUOWAVE) }, None)
            .is_err());
    }

    #[test]
    fn duowave_comes_by_itself_once_and_never_over_what_a_person_or_the_env_set() {
        let (cloud, _) = subscribed();
        assert_eq!(cloud.take_duowave(), [Part::Hearing, Part::Voice]);
        assert!(cloud.by_duowave(Part::Hearing) && cloud.by_duowave(Part::Voice) && cloud.hears());
        assert!(cloud.take_duowave().is_empty(), "once");

        // «Выключено» is a person's choice as any other.
        let (cloud, _) = subscribed();
        cloud.set(&change(Part::Voice, Service::OFF), None).unwrap();
        assert_eq!(cloud.take_duowave(), [Part::Hearing]);
        assert!(!cloud.speaks());

        // The .env's cloud hears already: it stays.
        let (cloud, _) = subscribed_with(&[("ASR_BASE_URL", "https://api.groq.com/openai/v1")], &example());
        assert_eq!(cloud.take_duowave(), [Part::Voice]);
        assert_eq!(cloud.hearing_config().unwrap().base_url, "https://api.groq.com/openai/v1");

        // A computer's gateway that does not use the cloud's parts takes nothing.
        let unused = Arc::new(super::tests::cloud(&[], false));
        assert!(unused.take_duowave().is_empty());
    }

    /// The subscription turned off in the home: nothing goes to DuoWave from that moment, the parts it served are given
    /// back as nobody ever set them up, and a part of the person's own service stays.
    #[test]
    fn duowaves_parts_are_given_back_when_the_subscription_is_turned_off() {
        let (cloud, board) = subscribed();
        cloud.take_duowave();
        board.turn(false);
        assert!(!cloud.hears() && !cloud.speaks());
        assert!(cloud.recognizer().is_none() && cloud.speech().is_none());
        cloud.settings.set(&DUOWAVE_VOICES, &serde_json::json!({ "voices": [] }), None).unwrap();
        assert_eq!(cloud.give_back_duowave(), [Part::Hearing, Part::Voice]);
        assert!(cloud.settings.get(&CLOUD_SPEECH, None).is_none());
        assert!(cloud.settings.get(&DUOWAVE_VOICES, None).is_none() && cloud.voices.shown().is_empty());
        let view = cloud.view();
        assert_eq!((view.hearing.service, view.voice.service), (Service::OFF, Service::OFF));
        assert!(view.duowave.is_none() && view.hearing.problem.is_none() && view.voice.problem.is_none());
        assert!(cloud.give_back_duowave().is_empty(), "once");
        assert!(cloud.take_duowave().is_empty(), "nor does it come back by itself");
        assert!(cloud.set(&change(Part::Voice, Service::DUOWAVE), None).is_err(), "nor by hand");

        let (cloud, board) = subscribed();
        cloud.set(&Change { key: Some("sk-test".into()), ..change(Part::Voice, by("openai")) }, None).unwrap();
        assert_eq!(cloud.take_duowave(), [Part::Hearing]);
        board.turn(false);
        assert_eq!(cloud.give_back_duowave(), [Part::Hearing]);
        assert!(cloud.speaks() && !cloud.hears());
        assert_eq!(cloud.view().voice.service, by("openai"));
    }

    #[test]
    fn what_the_plan_does_not_hold_cannot_be_chosen_and_the_reason_is_said() {
        // Nobody signed in.
        let alone = cloud(&[], true);
        assert!(alone.set(&change(Part::Hearing, Service::DUOWAVE), None).is_err());
        assert!(alone.view().duowave.is_none());

        // A plan without the hearing.
        let mut account = example();
        account["services"]["hearing"] = serde_json::json!({ "included": false });
        let (cloud, _) = subscribed_with(&[], &account);
        assert!(!cloud.duowave_offered(Part::Hearing) && cloud.duowave_offered(Part::Voice));
        let refused = cloud.set(&change(Part::Hearing, Service::DUOWAVE), None).unwrap_err();
        assert!(!refused.message.is_empty());
        assert!(cloud.take_duowave() == [Part::Voice], "only what the plan holds comes by itself");

        // A plan that lost the hearing after it was chosen: the part is shown with its reason, and nothing hears.
        let (cloud, board) = subscribed();
        cloud.set(&change(Part::Hearing, Service::DUOWAVE), None).unwrap();
        crate::core::account::testing::answered(&board, &account);
        assert!(!cloud.hears() && cloud.recognizer().is_none());
        assert!(cloud.view().hearing.problem.is_some());
    }
}
