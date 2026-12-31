//! Where a computer hears, thinks and speaks, chosen at once (docs/plans/onboarding-computer.md, part F): a variant is
//! a preset over the three choices — hearing and voice in `computer_speech`, thinking in the brain's `brain`.
//!
//! - «Как советуем» (`advised`): hearing and voice on this computer, thinking as the person chose it.
//! - «На этом компьютере» (`local`): all three here; it needs Ollama or LM Studio answering on this computer.
//! - «Через интернет» (`cloud`): all three in the cloud; it needs keys for the cloud's hearing and voice.
//! - «Свой» (`own`): each part set by itself.
//!
//! One read gives the three parts as they work now, with where each runs, and for every variant whether it can be
//! chosen or what it lacks, in plain words. One write applies a variant as a whole and puts the brain back when a
//! part fails. Nothing sends sound to a cloud unless the person chose that cloud.

use std::sync::Arc;

use axum::routing::get;
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::choices;
use super::models_service::{ModelsService, ModelsView};
use crate::core::events::Actor;
use crate::core::identity::permissions::{MODELS_MANAGE, STATION_VIEW};
use crate::dialog::brain::local::{probe, LocalBrain};
use crate::dialog::brain::{BrainService, BrainView, ProviderInput};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::settings::definitions::COMPUTER_SPEECH;
use crate::settings::SettingsService;
use crate::speech::asr::local::catalog as local_catalog;
use crate::speech::asr::local::supervisor::Phase;
use crate::speech::cloud_speech::{CloudSpeech, CloudSpeechView, ComputerSpeech, Part, Service, Side};

crate::route_needs!(Arc<ModelsService>, Arc<BrainService>, Arc<CloudSpeech>, Arc<SettingsService>);

pub fn router<S: RouteNeeds>() -> Router<S> {
    Router::new().route("/api/v1/speech/variants", get(view).put(change))
}

pub const ADVISED: &str = "advised";
pub const LOCAL: &str = "local";
pub const CLOUD: &str = "cloud";
pub const OWN: &str = "own";

/// The voices one tap away on the first phrase and in «Голос», by the household's language (stage 0 of the plan:
/// the owner picks by listening). Pokka's and the Russian ones are the showcase's, the English Piper ones the open
/// registry's: their licences as their cards say.
/// A chip: the card's id, the voice's name on the server, the licence when the card has none.
type Chip = (&'static str, &'static str, &'static str);

const VOICE_CHIPS: &[(&str, &[Chip])] = &[
    (
        "ru",
        &[
            ("pokka-mini", "ru-f", ""),
            ("pokka-mini", "ru", ""),
            ("piper-denis", "ru_RU-denis-medium", ""),
            ("piper-dmitri", "ru_RU-dmitri-medium", ""),
        ],
    ),
    (
        "en",
        &[
            ("pokka-mini", "en-us-f", ""),
            ("pokka-mini", "en-us-m2", ""),
            ("pokka-mini", "en-gb-m3", ""),
            ("piper-en_GB-alba-medium", "en_GB-alba-medium", ""),
        ],
    ),
];

/// The Russian ones where Pokka has no build.
const RUSSIAN_CHIPS_ELSEWHERE: &[Chip] = &[
    ("piper-irina", "ru_RU-irina-medium", ""),
    ("piper-denis", "ru_RU-denis-medium", ""),
    ("piper-dmitri", "ru_RU-dmitri-medium", ""),
    ("piper-ruslan", "ru_RU-ruslan-medium", ""),
];

/// The English ones where Pokka has no build.
const ENGLISH_CHIPS_ELSEWHERE: &[Chip] = &[
    ("piper-en_GB-alba-medium", "en_GB-alba-medium", ""),
    ("piper-en_US-mike-medium", "en_US-mike-medium", "CC0"),
    ("piper-en_US-kathleen-medium", "en_US-kathleen-medium", "CC0"),
    ("piper-en_GB-cori-medium", "en_GB-cori-medium", "CC BY 4.0"),
];

/// The chips of a language: its own list, with the voices this computer can have.
pub(super) fn chips_of(language: &str, pokka: bool) -> &'static [Chip] {
    match (language, pokka) {
        ("ru", false) => return RUSSIAN_CHIPS_ELSEWHERE,
        ("en", false) => return ENGLISH_CHIPS_ELSEWHERE,
        _ => {}
    }
    VOICE_CHIPS.iter().find(|(code, _)| *code == language).map_or(&[], |(_, chips)| chips)
}

/// A part as it works now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartNow {
    /// `here` — on this computer, `cloud` — through the internet, `none` — nothing yet.
    pub side: &'static str,
    pub title: String,
    /// `ready`, `preparing` (a download, an install), `failed`, `missing`.
    pub state: &'static str,
    /// Percent while it prepares, when it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u32>,
    /// Why it does not work, in plain words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// What fixes it: `retry`, `brain`, `key`, `voice`, `windows`, `cloud`, `service` (the chosen service's window),
    /// `duowave` (the account's card).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<&'static str>,
    /// The cloud's service while it runs there: `duowave`, `openai`, `groq`, `custom`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<Service>,
}

impl PartNow {
    fn new(side: &'static str, title: impl Into<String>, state: &'static str) -> PartNow {
        PartNow { side, title: title.into(), state, progress: None, problem: None, fix: None, service: None }
    }

    fn problem(mut self, problem: String, fix: &'static str) -> PartNow {
        self.problem = Some(problem);
        self.fix = Some(fix);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariantView {
    pub id: &'static str,
    pub available: bool,
    /// What it lacks, one sentence each.
    pub lacks: Vec<String>,
}

/// «Слушать через интернет, пока скачивается»: on now, or possible now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Bridge {
    pub on: bool,
    pub possible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChip {
    pub model_id: String,
    pub voice_id: String,
    pub title: String,
    pub installed: bool,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

/// A hearing model worth a row in «Свой»: what serves, the language's first model and its better one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HearingRow {
    /// The card's id, for `/api/v1/models/asr/activate`.
    pub id: String,
    pub model: String,
    pub title: String,
    pub size_mb: u64,
    pub installed: bool,
    pub serving: bool,
    /// The language's first model («первая для вашего языка»).
    pub first: bool,
    /// The more accurate model for the language («точнее для вашего языка»).
    pub better: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantsView {
    pub hearing: PartNow,
    pub thinking: PartNow,
    pub voice: PartNow,
    /// The variant the three choices make now; `own` when none.
    pub variant: &'static str,
    pub variants: Vec<VariantView>,
    /// What leaves this computer, in one or two sentences.
    pub privacy: String,
    pub bridge: Bridge,
    pub voices: Vec<VoiceChip>,
    pub hearings: Vec<HearingRow>,
    /// Ollama or LM Studio answering on this computer, with their models.
    pub local_brains: Vec<LocalBrain>,
    pub language: Option<String>,
    /// DuoWave by subscription is what «В облаке» of a part would turn on; absent while it would be none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duowave: Option<DuowaveOffer>,
}

/// DuoWave by subscription for this computer (docs/plans/cloud-subscription.md, the owner's decision 4): «В облаке»
/// of the part is DuoWave's and serves, so one tap turns it on with no key, no address and no download. The page
/// says where the sound goes before that tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DuowaveOffer {
    pub hearing: bool,
    pub voice: bool,
}

/// What the three choices are, as stored: the sides of hearing and voice and where thinking runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sides {
    hearing: Side,
    thinking: Side,
    voice: Side,
}

/// Which variant three sides make: the stored one while it still fits (advised and local share hearing and voice),
/// else the first that fits, else «Свой».
fn variant_of(sides: Sides, stored: Option<&str>) -> &'static str {
    let fits = |id: &str| match id {
        ADVISED => sides.hearing == Side::Here && sides.voice == Side::Here,
        LOCAL => sides.hearing == Side::Here && sides.voice == Side::Here && sides.thinking == Side::Here,
        CLOUD => sides.hearing == Side::Cloud && sides.voice == Side::Cloud && sides.thinking == Side::Cloud,
        _ => false,
    };
    if let Some(stored) = [ADVISED, LOCAL, CLOUD].into_iter().find(|id| stored == Some(*id) && fits(id)) {
        return stored;
    }
    if fits(CLOUD) {
        CLOUD
    } else if fits(LOCAL) {
        LOCAL
    } else if fits(ADVISED) {
        ADVISED
    } else {
        OWN
    }
}

/// A service's name as people know it.
fn service_title(service: &Service) -> String {
    match *service == Service::CUSTOM {
        true => crate::tr!(services::own_address_title),
        false => service.title().to_string(),
    }
}

/// What leaves this computer: the sound, the question's text, the answer's text — in plain sentences.
fn privacy(hearing: Option<&Service>, thinking_cloud: bool, voice: Option<&Service>) -> String {
    if hearing.is_none() && !thinking_cloud && voice.is_none() {
        return crate::tr!(services::everything_runs_on);
    }
    let mut lines = Vec::new();
    match hearing {
        None => lines.push(crate::tr!(services::sound_of_your)),
        Some(service) => lines.push(crate::tr!(services::sound_of_your_voice, service = service_title(service))),
    }
    if thinking_cloud {
        lines.push(crate::tr!(services::text_of_your));
    }
    if let Some(service) = voice {
        lines.push(crate::tr!(services::text_of_answer, service = service_title(service)));
    }
    lines.join(" ")
}

/// The own voice cannot install on this computer: torch and onnxruntime of today's pins have no Intel Mac wheels
/// (stage 0 of the plan).
fn local_voice_impossible() -> bool {
    cfg!(all(target_os = "macos", target_arch = "x86_64"))
}

/// Where thinking runs: the fast pick's provider (a local preset is here), else the .env model, else nothing.
fn thinking_now(brain: &BrainView) -> PartNow {
    if let Some(pick) = &brain.choice.fast {
        if let Some(row) = brain.providers.iter().find(|row| row.id == pick.provider) {
            let side = if row.local { "here" } else { "cloud" };
            return PartNow::new(side, format!("{} · {}", pick.model, row.title), "ready");
        }
    }
    if brain.env.usable {
        let side = if brain.env.cloud { "cloud" } else { "here" };
        return PartNow::new(side, brain.env.title.clone(), "ready");
    }
    PartNow::new("none", crate::tr!(services::nobody_thinks_yet), "missing")
        .problem(crate::tr!(services::choose_who_thinks), "brain")
}

/// The cloud's part as a part that works now (or does not, without its key).
fn cloud_part(part: &crate::speech::cloud_speech::PartView, missing: String) -> PartNow {
    if part.ready {
        let mut now = PartNow::new("cloud", service_title(&part.service), "ready");
        if let Some((why, fix)) = silent(part) {
            now = now.problem(why.to_string(), fix);
        }
        now.service = Some(part.service.clone());
        now
    } else if part.service == Service::DUOWAVE {
        // DuoWave's part closed by its budget or its plan: the reason in its own words, the way to the account.
        let mut now = PartNow::new("cloud", service_title(&part.service), "failed")
            .problem(part.problem.clone().unwrap_or(missing), "duowave");
        now.service = Some(part.service.clone());
        now
    } else {
        PartNow::new("cloud", crate::tr!(services::through_internet), "failed").problem(missing, "key")
    }
}

/// Why the cloud's part does not serve now, and what helps: DuoWave's is closed by its budget or its plan, another
/// service did not take the last phrase. None: it serves.
fn silent(part: &crate::speech::cloud_speech::PartView) -> Option<(&str, &'static str)> {
    let why = part.problem.as_deref()?;
    match part.service == Service::DUOWAVE {
        true => (!part.ready).then_some((why, "duowave")),
        false => Some((why, "service")),
    }
}

/// The cloud's part is silent while this computer has its own that works or is on its way: the computer's own serves
/// meanwhile, and says why with the way to what helps (docs/plans/cloud-subscription.md, stage 2). None: nothing of this
/// computer's takes over, and the cloud's part says what is wrong.
fn meanwhile(silent: Option<(&str, &'static str)>, here: Option<PartNow>, serves: String) -> Option<PartNow> {
    let (why, fix) = silent?;
    let here = here.filter(|here| here.side == "here" && here.problem.is_none())?;
    matches!(here.state, "ready" | "preparing").then(|| here.problem(format!("{why} {serves}"), fix))
}

fn hearing_missing() -> String {
    crate::tr!(services::hearing_through_internet)
}

fn voice_missing() -> String {
    crate::tr!(services::voice_through_internet)
}

/// The hearing as it works now: the cloud as chosen, or the model here with its download.
fn hearing_now(shop: &ModelsView, sides: &ComputerSpeech, cloud: &CloudSpeechView) -> PartNow {
    if sides.hearing == Side::Cloud {
        // The model of this computer, kept in while DuoWave's hearing is closed, hears meanwhile.
        let here = shop.local_asr.as_ref().filter(|local| !local.resting).map(|_| hearing_here(shop));
        return meanwhile(silent(&cloud.hearing), here, crate::tr!(services::this_computer_hears_meanwhile))
            .unwrap_or_else(|| cloud_part(&cloud.hearing, hearing_missing()));
    }
    let mut now = hearing_here(shop);
    // The bridge: the cloud hears while the model is not ready yet.
    if shop.local_asr.is_some() && sides.bridge && now.state != "ready" && cloud.hearing.ready {
        let service = service_title(&cloud.hearing.service);
        let mut bridged = PartNow::new(
            "cloud",
            crate::tr!(services::service_while_model, service = service, model = now.title.clone()),
            "ready",
        );
        bridged.service = Some(cloud.hearing.service.clone());
        bridged.progress = now.progress;
        now = bridged;
    }
    now
}

/// The hearing of this computer itself: its model with its download, or its recognition server.
fn hearing_here(shop: &ModelsView) -> PartNow {
    let Some(local) = &shop.local_asr else {
        return PartNow::new("here", crate::tr!(services::recognition_server), "ready");
    };
    let model = local.serving.clone().or_else(|| local.model.clone());
    let title = model
        .as_deref()
        .and_then(|model| shop.asr.iter().find(|card| card.record.model == model))
        .map(|card| card.record.title.clone())
        .or(model.clone())
        .unwrap_or_else(|| crate::tr!(services::hearing_on_this));
    match local.phase {
        Phase::Ready => PartNow::new("here", title.clone(), "ready"),
        Phase::Downloading => {
            let mut now = PartNow::new("here", title.clone(), "preparing");
            now.progress = (local.total > 0).then(|| (local.bytes.saturating_mul(100) / local.total) as u32);
            now
        }
        Phase::Loading => PartNow::new("here", title.clone(), "preparing"),
        Phase::Failed => PartNow::new("here", title.clone(), "failed")
            .problem(local.error.clone().unwrap_or_else(|| crate::tr!(services::recognition_on_this)), "retry"),
        Phase::Idle if local.model.is_none() => PartNow::new("here", title.clone(), "missing")
            .problem(crate::tr!(services::hearing_model_downloads), "language"),
        Phase::Idle => PartNow::new("here", title.clone(), "preparing"),
    }
}

/// A reason in words means Windows' Smart App Control blocked the voice of an unsigned build.
fn blocked(reason: Option<&str>) -> bool {
    reason.is_some_and(crate::home::status::blocked_by_windows)
}

/// What fails, said plainly: Smart App Control in its own words (the voice through the internet is the way round,
/// docs/plans/onboarding-computer.md, part E), anything else as it came.
fn voice_failure(title: String, reason: String) -> PartNow {
    if blocked(Some(&reason)) {
        return PartNow::new("here", title, "failed").problem(crate::tr!(services::this_computer_s), "windows");
    }
    PartNow::new("here", title, "failed").problem(reason, "retry")
}

/// The voice as it works now: the cloud as chosen, or ours with its install.
fn voice_now(shop: &ModelsView, sides: &ComputerSpeech, cloud: &CloudSpeechView) -> PartNow {
    if sides.voice == Side::Cloud {
        // The voice of this computer answers while DuoWave's is closed, when it has one. Nobody speaks for another
        // service that did not say a phrase: it is asked for the next one too.
        let serves = crate::tr!(services::this_computer_speaks_meanwhile);
        let closed = silent(&cloud.voice).filter(|(_, fix)| *fix == "duowave");
        return meanwhile(closed, Some(voice_here(shop)), serves)
            .unwrap_or_else(|| cloud_part(&cloud.voice, voice_missing()));
    }
    voice_here(shop)
}

/// The voice of this computer itself, with its install.
fn voice_here(shop: &ModelsView) -> PartNow {
    if let Some(pending) = &shop.tts_pending {
        let title = shop
            .tts
            .iter()
            .find(|card| card.id == pending.model_id)
            .map(|card| card.title.clone())
            .unwrap_or_else(|| pending.model_id.clone());
        if pending.state == "failed" {
            return voice_failure(
                title,
                pending.reason.clone().unwrap_or_else(|| crate::tr!(services::voice_did_not_install)),
            );
        }
        let mut now = PartNow::new("here", title, "preparing");
        now.progress = pending.progress;
        return now;
    }
    let active = shop.tts.iter().find(|card| card.active && card.id != "yandex");
    let Some(card) = active else {
        let now = PartNow::new("none", crate::tr!(services::no_voice), "missing");
        return if local_voice_impossible() {
            now.problem(crate::tr!(services::voice_of_its), "cloud")
        } else {
            now.problem(crate::tr!(services::no_voice_is), "voice")
        };
    };
    let managed = shop.tts_managed.as_ref();
    let error = managed.and_then(|status| status.error.clone());
    match managed.map(|status| status.phase) {
        Some(crate::speech::tts::managed::TtsPhase::Installing | crate::speech::tts::managed::TtsPhase::Starting) => {
            let mut now = PartNow::new("here", card.title.clone(), "preparing");
            now.progress = managed.map(|status| status.percent).filter(|percent| *percent > 0);
            now
        }
        Some(crate::speech::tts::managed::TtsPhase::Failed) => {
            voice_failure(card.title.clone(), error.unwrap_or_else(|| crate::tr!(services::voice_server_did_not)))
        }
        _ => PartNow::new("here", card.title.clone(), "ready"),
    }
}

/// The side a part's now stands on, for the variants: what is chosen, not how it goes this minute.
fn side_of(now: &PartNow) -> Side {
    if now.side == "cloud" {
        Side::Cloud
    } else {
        Side::Here
    }
}

/// The voices of the language, as their cards say.
fn voices(shop: &ModelsView, language: Option<&str>) -> Vec<VoiceChip> {
    // The shop shows Pokka's card only where this gateway can have it: not in Docker, not on a Mac with Intel.
    let pokka = shop.tts.iter().any(|card| card.engine == "pokka");
    chips_of(language.unwrap_or_default(), pokka)
        .iter()
        .map(|(model_id, voice, license)| {
            let card = shop.tts.iter().find(|card| card.id == *model_id);
            let voice_id = format!("{model_id}/{voice}");
            // A model of several voices: the voice's own name goes after the model's.
            let several = card.filter(|card| card.voices.len() > 1);
            let named = several.and_then(|card| {
                let voice = card.voices.iter().find(|one| one.id == voice_id)?;
                Some(super::models_service::of_several(&card.title, &voice.name))
            });
            let title = named.or_else(|| card.map(|card| card.title.clone())).unwrap_or_else(|| {
                let short = voice.split('-').nth(1).unwrap_or(voice);
                let mut letters = short.chars();
                letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
            });
            VoiceChip {
                model_id: model_id.to_string(),
                voice_id: voice_id.clone(),
                title,
                installed: card.is_some_and(|card| card.installed),
                active: card.is_some_and(|card| card.active)
                    && (several.is_none() || shop.tts_active.voice_id == voice_id),
                license: card
                    .and_then(|card| card.license.clone())
                    .or_else(|| (!license.is_empty()).then(|| license.to_string())),
            }
        })
        .collect()
}

/// The hearing rows of «Свой»: what serves, the language's first model, the better one.
fn hearings(shop: &ModelsView, language: Option<&str>) -> Vec<HearingRow> {
    let Some(local) = &shop.local_asr else { return Vec::new() };
    let serving = local.serving.clone().or_else(|| local.model.clone());
    let better = language.and_then(local_catalog::default_for).map(|entry| entry.model);
    let first = language.map(|code| local_catalog::first_for(code).model);
    let mut models: Vec<String> = Vec::new();
    for model in [serving.clone(), first.map(str::to_string)].into_iter().flatten().chain(better.map(str::to_string)) {
        if !models.contains(&model) {
            models.push(model);
        }
    }
    models
        .into_iter()
        .filter_map(|model| {
            let card = shop.asr.iter().find(|card| card.record.model == model)?;
            let entry = local_catalog::find(&model)?;
            Some(HearingRow {
                id: card.record.id.clone(),
                title: card.record.title.clone(),
                size_mb: entry.size.div_ceil(1_000_000),
                installed: local.installed.contains(&model),
                serving: serving.as_deref() == Some(model.as_str()),
                first: first == Some(model.as_str()),
                better: better == Some(model.as_str()),
                model,
            })
        })
        .collect()
}

/// The variants, read.
pub async fn read(
    models: &Arc<ModelsService>,
    brain: &BrainService,
    cloud: &CloudSpeech,
    settings: &SettingsService,
) -> Result<VariantsView, ApiError> {
    let shop = models.view().await?;
    let mut stored = ComputerSpeech::read(settings);
    let speech = cloud.view();
    let brain_view = brain.view();
    let local_brains = probe().await;
    let language = crate::locale::household(settings);
    // The bridge ends once the model hears here: the person chose the cloud only while it downloaded.
    let local_ready = shop.local_asr.as_ref().is_some_and(|local| local.phase == Phase::Ready);
    if stored.bridge && local_ready {
        stored.bridge = false;
        stored.write(settings, None)?;
    }
    let hearing = hearing_now(&shop, &stored, &speech);
    let thinking = thinking_now(&brain_view);
    let voice = voice_now(&shop, &stored, &speech);
    let sides = Sides { hearing: stored.hearing, thinking: side_of(&thinking), voice: stored.voice };
    let local_voice = shop.tts_managed.is_some() && !local_voice_impossible();
    let local_hearing = shop.local_asr.is_some();
    let thinking_cloud_possible = sides.thinking == Side::Cloud || cloud_backup(&brain_view).is_some();
    let mut variants = Vec::new();
    let mut lacks = Vec::new();
    if !local_hearing {
        lacks.push(crate::tr!(services::this_computer_does_not));
    }
    variants.push(VariantView { id: ADVISED, available: lacks.is_empty(), lacks: lacks.clone() });
    if !local_voice {
        lacks.push(crate::tr!(services::voice_of_its_own));
    }
    if sides.thinking != Side::Here && local_brains.is_empty() {
        lacks.push(crate::tr!(services::ollama_or_lm));
    }
    variants.push(VariantView { id: LOCAL, available: lacks.is_empty(), lacks });
    let mut lacks = Vec::new();
    if !speech.hearing.ready {
        lacks.push(hearing_missing());
    }
    if !speech.voice.ready {
        lacks.push(voice_missing());
    }
    if !thinking_cloud_possible {
        lacks.push(crate::tr!(services::first_connect_ai));
    }
    variants.push(VariantView { id: CLOUD, available: lacks.is_empty(), lacks });
    variants.push(VariantView { id: OWN, available: true, lacks: Vec::new() });
    let privacy = privacy(
        (hearing.side == "cloud").then(|| hearing.service.as_ref().unwrap_or(&Service::CUSTOM)),
        thinking.side == "cloud",
        (voice.side == "cloud").then(|| voice.service.as_ref().unwrap_or(&Service::CUSTOM)),
    );
    let local_not_ready = shop.local_asr.as_ref().is_some_and(|local| local.phase != Phase::Ready);
    let by_duowave = |part: &crate::speech::cloud_speech::PartView| part.ready && part.service == Service::DUOWAVE;
    let duowave = DuowaveOffer { hearing: by_duowave(&speech.hearing), voice: by_duowave(&speech.voice) };
    Ok(VariantsView {
        duowave: (duowave.hearing || duowave.voice).then_some(duowave),
        variant: variant_of(sides, stored.variant.as_deref()),
        variants,
        privacy,
        bridge: Bridge {
            on: stored.bridge,
            possible: stored.hearing == Side::Here && speech.hearing.ready && local_not_ready,
        },
        voices: voices(&shop, language.as_deref()),
        hearings: hearings(&shop, language.as_deref()),
        local_brains,
        hearing,
        thinking,
        voice,
        language,
    })
}

/// A cloud model the brain may switch to: its backup, when that is a cloud provider's.
fn cloud_backup(brain: &BrainView) -> Option<(String, String)> {
    let backup = brain.choice.backup.as_ref()?;
    let row = brain.providers.iter().find(|row| row.id == backup.provider)?;
    row.cloud.then(|| (backup.provider.clone(), backup.model.clone()))
}

/// The brain's fast pick as `choose` takes it back.
fn fast_of(brain: &BrainView) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("fast".into(), brain.choice.fast.as_ref().map_or(Value::Null, |pick| json!(pick)));
    map
}

/// The write: a variant, or «Свой» part by part, and the bridge.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub variant: Option<String>,
    pub hearing: Option<Side>,
    pub voice: Option<Side>,
    pub bridge: Option<bool>,
}

fn conflict(lacks: Vec<String>) -> ApiError {
    ApiError::conflict(lacks.join(" "))
}

/// Puts thinking on this computer: the brain's own local pick, else the first local server found, added as a
/// provider when it has none yet.
fn think_here(brain: &BrainService, found: &[LocalBrain], actor: &Option<Actor>) -> Result<(), ApiError> {
    let view = brain.view();
    if thinking_now(&view).side == "here" {
        return Ok(());
    }
    let Some(local) = found.first() else {
        return Err(conflict(vec![crate::tr!(services::ollama_or_lm)]));
    };
    let provider = match view.providers.iter().find(|row| row.preset == local.preset) {
        Some(row) => row.id.clone(),
        None => {
            let input = ProviderInput::from_value(json!({ "preset": local.preset }));
            brain.add(&input, actor.clone())?.id
        }
    };
    let model = local.models.first().cloned().unwrap_or_default();
    let mut choice = Map::new();
    choice.insert("fast".into(), json!({ "provider": provider, "model": model }));
    brain.choose(&choice, actor.clone()).map(|_| ())
}

/// Puts thinking in the cloud: it is there already, or the brain's cloud backup becomes its main model.
fn think_in_cloud(brain: &BrainService, actor: &Option<Actor>) -> Result<(), ApiError> {
    let view = brain.view();
    if thinking_now(&view).side == "cloud" {
        return Ok(());
    }
    let Some((provider, model)) = cloud_backup(&view) else {
        return Err(conflict(vec![crate::tr!(services::first_connect_ai)]));
    };
    let mut choice = Map::new();
    choice.insert("fast".into(), json!({ "provider": provider, "model": model }));
    brain.choose(&choice, actor.clone()).map(|_| ())
}

/// Applies a change as a whole: the brain first, then where the computer hears and speaks; a failure puts the brain
/// back as it was.
pub async fn apply(
    models: &Arc<ModelsService>,
    brain: &BrainService,
    cloud: &CloudSpeech,
    settings: &SettingsService,
    change: Change,
    actor: Option<Actor>,
) -> Result<(), ApiError> {
    let before = brain.view();
    let speech = cloud.view();
    let mut next = ComputerSpeech::read(settings);
    let shop = models.view().await?;
    let local_voice = shop.tts_managed.is_some() && !local_voice_impossible();
    let whole = change.variant.as_deref().is_some_and(|variant| variant != OWN);
    if whole || change.voice.is_some() {
        // The later choice wins: a voice still on its way takes nothing from the cloud any more.
        next.voice_comes = false;
    }
    match change.variant.as_deref() {
        Some(ADVISED) => {
            next.hearing = Side::Here;
            next.voice = if !local_voice && speech.voice.ready { Side::Cloud } else { Side::Here };
            next.bridge = false;
            next.variant = Some(ADVISED.into());
        }
        Some(LOCAL) => {
            if !local_voice {
                return Err(conflict(vec![crate::tr!(services::voice_of_its_own)]));
            }
            think_here(brain, &probe().await, &actor)?;
            next.hearing = Side::Here;
            next.voice = Side::Here;
            next.bridge = false;
            next.variant = Some(LOCAL.into());
        }
        Some(CLOUD) => {
            let mut lacks = Vec::new();
            if !speech.hearing.ready {
                lacks.push(hearing_missing());
            }
            if !speech.voice.ready {
                lacks.push(voice_missing());
            }
            if !lacks.is_empty() {
                return Err(conflict(lacks));
            }
            think_in_cloud(brain, &actor)?;
            next.hearing = Side::Cloud;
            next.voice = Side::Cloud;
            next.bridge = false;
            next.variant = Some(CLOUD.into());
        }
        Some(OWN) | None => {
            if let Some(hearing) = change.hearing {
                if hearing == Side::Cloud && !speech.hearing.ready {
                    return Err(conflict(vec![hearing_missing()]));
                }
                next.hearing = hearing;
                next.bridge = false;
            }
            if let Some(voice) = change.voice {
                if voice == Side::Cloud && !speech.voice.ready {
                    return Err(conflict(vec![voice_missing()]));
                }
                next.voice = voice;
            }
            if let Some(bridge) = change.bridge {
                if bridge && !speech.hearing.ready {
                    return Err(conflict(vec![hearing_missing()]));
                }
                next.bridge = bridge;
            }
            if change.hearing.is_some() || change.voice.is_some() {
                next.variant = None;
            }
        }
        Some(other) => return Err(ApiError::bad_request(crate::tr!(services::no_such_variant, variant = other))),
    }
    if let Err(error) = next.write(settings, actor.clone()) {
        // Where it hears and speaks did not change: the brain goes back as it was.
        let _ = brain.choose(&fast_of(&before), actor);
        return Err(error);
    }
    // A person said where this computer hears and speaks: what the hub kept for it from before gives way.
    if actor.is_some() {
        for (part, chosen) in [(choices::HEARING, change.hearing.is_some()), (choices::VOICE, change.voice.is_some())] {
            if whole || chosen {
                choices::note(settings, part, chrono::Utc::now());
            }
        }
    }
    // A voice of this computer chosen and none installed yet: the language's default comes by itself.
    if next.voice == Side::Here {
        let models = models.clone();
        tokio::spawn(async move { models.default_voice().await });
    }
    Ok(())
}

/// DuoWave's hearing and voice came with the subscription (docs/plans/cloud-subscription.md, the owner's decision 4):
/// this computer takes them only where it has none of its own that work. The cloud hears while the model here is not
/// ready (the bridge, which ends by itself once it is), and speaks when this computer has no voice of its own and
/// none on the way. Never over a person's choice: only while nobody set where the computer hears and speaks, or the
/// person took «как советуем». true — something changed.
pub async fn subscription(
    models: &Arc<ModelsService>,
    cloud: &CloudSpeech,
    settings: &SettingsService,
) -> Result<bool, ApiError> {
    let chosen = settings.get(&COMPUTER_SPEECH, None).is_some();
    let before = ComputerSpeech::read(settings);
    if chosen && before.variant.as_deref() != Some(ADVISED) {
        return Ok(false);
    }
    let shop = models.view().await?;
    let speech = cloud.view();
    let duowave = |part: &crate::speech::cloud_speech::PartView| part.ready && part.service == Service::DUOWAVE;
    let stands = Stands {
        cloud_hears: duowave(&speech.hearing),
        cloud_speaks: duowave(&speech.voice),
        model_ready: shop.local_asr.as_ref().is_none_or(|local| local.phase == Phase::Ready),
        voice_here: voice_now(&shop, &ComputerSpeech { voice: Side::Here, ..before.clone() }, &speech).state,
    };
    let next = with_subscription(stands, before.clone());
    if next == before {
        return Ok(false);
    }
    next.write(settings, None)?;
    tracing::info!(
        target: "speech",
        "DuoWave came with the plan: the cloud hears while the model here is not ready: {}, the cloud speaks: {}",
        next.bridge && !before.bridge,
        next.voice != before.voice,
    );
    Ok(true)
}

/// The subscription was turned off in this home: a part of this computer that DuoWave's hearing or voice served is this
/// computer's own again. Called while the parts still stand as DuoWave's (`CloudSpeech::by_duowave`); a cloud of the
/// person's own is not touched. true — something changed.
pub fn subscription_over(cloud: &CloudSpeech, settings: &SettingsService) -> Result<bool, ApiError> {
    let before = ComputerSpeech::read(settings);
    let next = without_subscription(cloud.by_duowave(Part::Hearing), cloud.by_duowave(Part::Voice), before.clone());
    if next == before {
        return Ok(false);
    }
    // Nothing else was chosen: the setting goes, and the subscription may take the parts again another time.
    match next == ComputerSpeech::default() {
        true => settings.forget(&COMPUTER_SPEECH)?,
        false => next.write(settings, None)?,
    }
    Ok(true)
}

/// Where the computer hears and speaks once DuoWave serves the parts it heard and spoke by no more.
fn without_subscription(heard: bool, spoke: bool, mut sides: ComputerSpeech) -> ComputerSpeech {
    if heard {
        sides.hearing = Side::Here;
        sides.bridge = false;
    }
    if spoke {
        sides.voice = Side::Here;
    }
    if (heard || spoke) && sides.variant.as_deref() == Some(CLOUD) {
        sides.variant = None;
    }
    sides
}

/// What DuoWave offers this computer and what the computer has of its own, as `subscription` weighs them.
struct Stands {
    /// DuoWave's hearing (voice) is the cloud's part and serves now.
    cloud_hears: bool,
    cloud_speaks: bool,
    /// The recognition model of this computer hears now; true too where a server recognises (nothing to wait for).
    model_ready: bool,
    /// The voice of this computer as `voice_now` says it: `ready`, `preparing`, `failed`, `missing`.
    voice_here: &'static str,
}

/// Where the computer hears and speaks once DuoWave serves the cloud's parts.
fn with_subscription(stands: Stands, mut sides: ComputerSpeech) -> ComputerSpeech {
    if sides.hearing == Side::Here && !stands.model_ready && stands.cloud_hears {
        sides.bridge = true;
    }
    // A voice of this computer that speaks or is being installed stays the voice: the cloud's is one tap away.
    if sides.voice == Side::Here && matches!(stands.voice_here, "missing" | "failed") && stands.cloud_speaks {
        sides.voice = Side::Cloud;
    }
    sides
}

pub async fn view(
    Uses(models): Uses<Arc<ModelsService>>,
    Uses(brain): Uses<Arc<BrainService>>,
    Uses(cloud): Uses<Arc<CloudSpeech>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<VariantsView> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(read(&models, &brain, &cloud, &settings).await?))
}

pub async fn change(
    Uses(models): Uses<Arc<ModelsService>>,
    Uses(brain): Uses<Arc<BrainService>>,
    Uses(cloud): Uses<Arc<CloudSpeech>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<VariantsView> {
    caller.permitted(MODELS_MANAGE)?;
    let change: Change = serde_json::from_value(body).map_err(|error| ApiError::bad_request(error.to_string()))?;
    apply(&models, &brain, &cloud, &settings, change, caller.actor()).await?;
    Ok(ok(read(&models, &brain, &cloud, &settings).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(hearing: Side, thinking: Side, voice: Side) -> Sides {
        Sides { hearing, thinking, voice }
    }

    #[test]
    fn the_variant_is_what_the_three_choices_make() {
        use Side::{Cloud, Here};
        assert_eq!(variant_of(sides(Here, Cloud, Here), None), ADVISED);
        assert_eq!(variant_of(sides(Here, Here, Here), None), LOCAL);
        assert_eq!(variant_of(sides(Here, Here, Here), Some(ADVISED)), ADVISED, "the stored one while it fits");
        assert_eq!(variant_of(sides(Cloud, Cloud, Cloud), None), CLOUD);
        assert_eq!(variant_of(sides(Cloud, Cloud, Cloud), Some(LOCAL)), CLOUD, "a stored one that no longer fits");
        assert_eq!(variant_of(sides(Cloud, Here, Here), None), OWN);
        assert_eq!(variant_of(sides(Here, Cloud, Cloud), Some(ADVISED)), OWN);
    }

    #[test]
    fn the_privacy_line_says_what_leaves_the_computer() {
        assert_eq!(privacy(None, false, None), "Всё работает на этом компьютере. Звук и текст никуда не уходят.");
        assert_eq!(
            privacy(None, true, None),
            "Звук вашего голоса остаётся на этом компьютере. Текст вопроса уходит модели в интернете."
        );
        let openai: Service = serde_json::from_value(json!("openai")).unwrap();
        let all = privacy(Some(&openai), true, Some(&openai));
        assert!(all.starts_with("Звук вашего голоса уходит в OpenAI"), "{all}");
        assert!(all.ends_with("Текст ответа уходит в OpenAI, чтобы его озвучить."), "{all}");
    }

    /// A refusal by budget or by plan moves on to what the computer has of its own, and the page says both: what
    /// serves meanwhile and why DuoWave does not.
    #[test]
    fn a_closed_duowave_part_gives_way_to_the_computers_own_and_says_why() {
        let why = Some(("Бюджет DuoWave закончился. Он обновится 20 января.", "duowave"));
        let serves = || "Пока слышит этот компьютер.".to_string();
        let here = |state| PartNow::new("here", "GigaAM", state);
        let now = meanwhile(why, Some(here("ready")), serves()).expect("the model hears meanwhile");
        assert_eq!((now.side, now.state, now.fix), ("here", "ready", Some("duowave")));
        assert_eq!(
            now.problem.as_deref(),
            Some("Бюджет DuoWave закончился. Он обновится 20 января. Пока слышит этот компьютер.")
        );
        // A model that is still loading is on its way: it is named too.
        assert_eq!(meanwhile(why, Some(here("preparing")), serves()).map(|now| now.state), Some("preparing"));
        // Nothing of this computer's works: DuoWave's part says what is wrong, as before.
        let failed = here("failed").problem("Не запустилось.".into(), "retry");
        assert_eq!(meanwhile(why, Some(failed), serves()), None);
        assert_eq!(meanwhile(why, Some(PartNow::new("none", "Голоса нет", "missing")), serves()), None);
        assert_eq!(meanwhile(why, None, serves()), None, "the model rests, or there is none");
        // DuoWave serves, or the cloud is another service's: nothing to say.
        assert_eq!(meanwhile(None, Some(here("ready")), serves()), None);
    }

    /// A service that did not take the last phrase is asked for the next one all the same: its part works, and the page
    /// says what went wrong and opens its window.
    #[test]
    fn a_service_that_did_not_take_the_last_phrase_works_on_and_says_why() {
        let part = |service: &str, ready, problem: Option<&str>| crate::speech::cloud_speech::PartView {
            service: serde_json::from_value(json!(service)).unwrap(),
            model: None,
            voice: None,
            voice_title: None,
            stops: None,
            url: None,
            ready,
            key_set: true,
            key_shared: true,
            from_env: false,
            problem: problem.map(str::to_string),
        };
        let why = "У вас на счёте в сервисе нет денег.";
        let now = cloud_part(&part("openai", true, Some(why)), voice_missing());
        assert_eq!(
            (now.side, now.state, now.problem.as_deref(), now.fix),
            ("cloud", "ready", Some(why), Some("service"))
        );
        let now = cloud_part(&part("openai", true, None), voice_missing());
        assert_eq!((now.state, now.problem, now.fix), ("ready", None, None));
        // DuoWave's part tells of its budget only while it is closed.
        assert_eq!(silent(&part("duowave", false, Some(why))), Some((why, "duowave")));
        assert_eq!(silent(&part("duowave", true, Some(why))), None);
    }

    /// The owner's decision 4 (docs/plans/cloud-subscription.md): DuoWave's hearing and voice come by themselves
    /// only where the computer has none of its own that work.
    #[test]
    fn duowave_comes_to_a_computer_only_where_it_has_no_hearing_or_voice_of_its_own() {
        let stands =
            |model_ready, voice_here| Stands { cloud_hears: true, cloud_speaks: true, model_ready, voice_here };
        // A Mac that hears and speaks by itself goes on doing so.
        let own = with_subscription(stands(true, "ready"), ComputerSpeech::default());
        assert_eq!(own, ComputerSpeech::default());
        // Before the model is downloaded the cloud hears, as the bridge that ends by itself. The hearing stays here.
        let fresh = with_subscription(stands(false, "missing"), ComputerSpeech::default());
        assert_eq!((fresh.hearing, fresh.bridge, fresh.voice), (Side::Here, true, Side::Cloud));
        // A voice that is being installed stays the voice.
        let installing = with_subscription(stands(true, "preparing"), ComputerSpeech::default());
        assert_eq!((installing.voice, installing.bridge), (Side::Here, false));
        // A plan without the voice, or a voice whose budget is spent, brings none.
        let silent = Stands { cloud_speaks: false, ..stands(false, "missing") };
        assert_eq!(with_subscription(silent, ComputerSpeech::default()).voice, Side::Here);
    }

    /// The subscription turned off: only the parts DuoWave served come back to this computer. The hearing and voice of
    /// the person's own cloud, and what they chose besides, stay.
    #[test]
    fn the_parts_duowave_served_are_the_computers_own_again_without_the_subscription() {
        let taken = ComputerSpeech { bridge: true, voice: Side::Cloud, ..ComputerSpeech::default() };
        assert_eq!(without_subscription(true, true, taken.clone()), ComputerSpeech::default());
        assert_eq!(without_subscription(false, false, taken.clone()), taken, "another service's cloud serves");
        let all = ComputerSpeech {
            hearing: Side::Cloud,
            voice: Side::Cloud,
            variant: Some(CLOUD.into()),
            ..ComputerSpeech::default()
        };
        let voice_stays = without_subscription(true, false, all);
        assert_eq!((voice_stays.hearing, voice_stays.voice, voice_stays.variant), (Side::Here, Side::Cloud, None));
        let advised = ComputerSpeech { variant: Some(ADVISED.into()), ..taken };
        assert_eq!(without_subscription(true, true, advised).variant.as_deref(), Some(ADVISED), "their choice stays");
    }

    #[test]
    fn the_voice_chips_are_four_per_language_and_the_defaults_are_among_them() {
        for (language, pokka) in [("ru", true), ("ru", false), ("en", true), ("en", false)] {
            let chips = chips_of(language, pokka);
            assert_eq!(chips.len(), 4, "{language}");
            let default = super::super::models_service::default_voice_where(language, pokka);
            assert_eq!((chips[0].0, chips[0].1), default, "the default is the first chip of {language}");
            for (model_id, voice, _) in chips.iter().filter(|(model_id, ..)| *model_id != "pokka-mini") {
                assert!(model_id.starts_with("piper-"), "{model_id}");
                assert!(voice.contains("-medium"), "{voice}");
            }
        }
    }
}
