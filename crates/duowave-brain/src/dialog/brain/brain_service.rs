//! Model providers from the panel and the choice of models (src/dialog/llm/brain.rs): the brain the dialog asks per
//! answer. Rows and the choice are read at construction (the dialog says which model it uses at start) and after
//! every change; clients are built per provider when first needed and rebuilt when it or the key changes.
//!
//! The helpers' models (docs/plans/home-and-helpers.md, block 1, stage 4): each helper with a model has a row of its
//! own, «Модель: <helper>», made and changed with the helper. Who answers is decided per answer, knowing the helpers:
//! a chosen model whose helper is away gives way to the backup at once — no request goes to the helper —, else to the
//! next helper with a model, else to honest words in place of ten seconds of silence; the regulator «Что может
//! уходить из дома» keeps the clouds' models in. Where the main model is a helper's, the gateway sets a fast cloud
//! model as the backup by itself, when one is named exactly (default 6).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use futures::StreamExt;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::helper_models::{HelperKind, HelperState, ModelHelper, ModelHelpers, Reach};
use super::presets::{
    headers_for, model_for, no_address, preset_of, suggested_of, Decides, ProviderKind, ProviderPreset,
    HELPER_NO_ADDRESS, HELPER_PRESET, PROVIDER_PRESETS,
};
use crate::config::{DialogConfig, DialogProvider, ModelPair, ModelProfile, LLM_EFFORTS};
use crate::core::account::{AccountBoard, Use};
use crate::core::availability::{State as Answering, CLOUDS_SHUT};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::dialog::llm::brain::{
    serialize_kind, Backup, BrainModels, BrainNow, BrainOrigin, BrainProfile, BrainProfiles, BrainSource, BrainStatus,
    Decider, EnvBrain, ModelSlot, ENV_PROVIDER, WORDS_PROVIDER,
};
use crate::dialog::llm::decisions::{self, Asked, Decision, DecisionApi, DecisionClient};
use crate::dialog::llm::limits::{LimitView, Quota};
use crate::dialog::llm::openai_chat::{tokens_field_for, OPENAI_BASE_URL};
use crate::dialog::llm::sight;
use crate::dialog::llm::unreachable::Unreachable;
use crate::dialog::llm::{
    bearer_of, create_llm, describe_http_error as describe, Access, AccessProblem, ErrorWords, LlmClient, LlmEvent,
    LlmMessage, LlmRequest, LlmSettings, LlmStream, LlmTool, ProviderCell, SpokenFailure,
};
use crate::oauth::{
    client_name, record_id, tokens, AccountView, Credential, Delivered, Extra, Flow, KeyGrant, OAuthService,
    SignInStart, Target, TokenAccess, TokenRecord,
};
use crate::operations::networks::is_local_url;
use crate::platform::http::ApiError;
use crate::secrets::{SecretMask, SecretsService};
use crate::settings::definitions::{BackupBy, Brain, BrainPick, OnLimit, BRAIN, DUOWAVE_INVITE};
use crate::settings::SettingsService;
use crate::speech::cloud_speech::Stored;
use crate::speech::services::cards;
use crate::storage::Db;
use crate::utils::http::client;
use crate::utils::time::now_iso;

/// A check's request may not wait longer: a spoken answer could not either.
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// A local server's own list of models (`own_list`) waits at most this long: it has just answered with the other one.
const OWN_LIST_TIMEOUT: Duration = Duration::from_secs(5);

/// A service's list of models is good for this long (`refresh_lists`).
const LIST_FRESH: chrono::Duration = chrono::Duration::hours(24);

/// Models of an OpenAI-compatible list that do not chat.
static NOT_CHAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(embed|whisper|tts|dall-e|moderation|transcri|image|audio|realtime|search|rerank)").unwrap()
});

pub mod account;

use account::ACCOUNT_PREFIX;

fn key_of(id: &str) -> String {
    format!("llm:{id}:key")
}

/// What a key's service said of its access, kept in the row's `options` beside the preset's fields: the service's,
/// never the panel's to change (`update` keeps them).
const ACCESS_PREFIX: &str = "access.";
const ACCESS_ACTIVE: &str = "access.active";
const ACCESS_TIER: &str = "access.tier";
const ACCESS_PLAN: &str = "access.plan";
const ACCESS_ENDS: &str = "access.endsAt";
/// The models a key's service names for the profiles at its sign-in (DuoWave's `defaults`), kept on its row beside its
/// word on the access: what «Выбирать самому» takes from that account (docs/plans/one-interface.md, stage 10).
const DEFAULTS_PREFIX: &str = "defaults.";
const DEFAULTS_FAST: &str = "defaults.fast";
const DEFAULTS_SMART: &str = "defaults.smart";
/// The plan's models its service says see pictures (DuoWave's `capabilities.vision`), as a JSON list: replaced at each
/// sign-in with the rest of the service's word.
const DEFAULTS_SEEING: &str = "defaults.seeing";
/// The models that see pictures by their service's own list (dialog/llm/sight.rs, `told`), as a JSON list, replaced
/// with each list of models. Not there: the service does not say, and the names decide. For the gateway alone.
const MODELS_SEEING: &str = "models.seeing";
/// A provider's decision models (docs/plans/sense-decision-models.md, stage А1), kept in its row's `options` beside
/// the service's other words, each a JSON list: those its service lists itself, and those a person added by their
/// names. Never the card's form to change (`update` keeps them).
const DECISIONS_PREFIX: &str = "decisions.";
const DECISIONS_LISTED: &str = "decisions.listed";
const DECISIONS_ADDED: &str = "decisions.added";
/// Decision models added by name to one provider, at most.
const DECISIONS_ADDED_MAX: usize = 20;
/// The provider's own wait for the first phrase, whole seconds, kept in its `options` (the panel's «Ждать первого
/// слова»): unset — its preset's (`first_word_ms`), else LLM_TIMEOUT_MS.
const FIRST_WORD: &str = "firstWordS";
const FIRST_WORD_MAX_S: u64 = 600;

/// A provider's access as its service told it (DuoWave's): active or not, its kind, the plan, until when, and what its
/// last refusal asks of the owner. The panel words it by the kind and shows no date (the owner, 22.11): «Пробная
/// неделя», «Доступа пока нет · Кабинет», «Подключить заново».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceAccess {
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<AccessProblem>,
}

/// This device's name for a service that names its key after it: the host's name without `.local`; none when the
/// host has no name of its own.
#[cfg(unix)]
fn device_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is ours and its length is given; the name ends with a NUL or fills the buffer.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
    let name = String::from_utf8_lossy(&buffer[..end]).to_string();
    let name = name.strip_suffix(".local").unwrap_or(&name).replace('-', " ");
    client_name(&name).filter(|name| !name.eq_ignore_ascii_case("localhost"))
}

#[cfg(not(unix))]
fn device_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok().and_then(|name| client_name(&name))
}

/// A helper's row's stored title before the helper's name: «Модель: Компьютер дома» (the source language, what an
/// older panel shows; the panel's own is `tr!`'s).
const HELPER_TITLE: &str = "Модель: ";
/// Why another model answers, or none (`BrainNow.reason`; static, their English is in services.json): this computer's
/// model server away; the regulator's clouds shut is the registry's own word (`CLOUDS_SHUT`, core/availability.rs).
pub const BUILTIN_AWAY: &str = "модель на этом компьютере не отвечает";

/// The last «Проверить» of a provider, kept on its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCheck {
    pub at: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// From the request to the first word, ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_word_ms: Option<u64>,
    /// The model called a test tool when asked: it can use MCP and the station's commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<bool>,
    /// Why it failed, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A row of `llm_providers`.
#[derive(Debug, Clone, PartialEq)]
struct ProviderRow {
    id: String,
    preset: String,
    kind: ProviderKind,
    title: String,
    base_url: Option<String>,
    options: BTreeMap<String, String>,
    models: Vec<String>,
    last_check: Option<ProviderCheck>,
    /// Tells this provider from a later one that took its id.
    created_at: String,
    updated_at: String,
}

impl ProviderRow {
    /// The helper whose model this row is (the hidden preset `helper`).
    fn helper(&self) -> Option<&str> {
        (self.preset == HELPER_PRESET).then(|| self.options.get("helper").map(String::as_str)).flatten()
    }

    /// A helper's row's name of its helper as stored: kept while the helper is gone.
    fn helper_name(&self) -> &str {
        self.title.strip_prefix(HELPER_TITLE).unwrap_or(&self.title)
    }

    /// How far a helper's row's questions go as stored: home, or mine.
    fn stored_reach(&self) -> Reach {
        if self.options.get("reach").map(String::as_str) == Some("home") {
            Reach::Home
        } else {
            Reach::Mine
        }
    }

    /// How its decision models are asked and found; none: the provider has none.
    fn decides(&self) -> Option<Decides> {
        preset_of(&self.preset).and_then(|preset| preset.decides)
    }

    /// A list kept in its `options` as JSON; none kept: empty.
    fn kept_list(&self, name: &str) -> Vec<String> {
        self.options.get(name).and_then(|list| serde_json::from_str(list).ok()).unwrap_or_default()
    }

    /// Its decision models, each once: its preset's own names first (the versioned ones), then those its service
    /// lists, then those added by name. Empty for a provider that has none.
    fn decision_models(&self) -> Vec<String> {
        let Some(decides) = self.decides() else { return Vec::new() };
        let mut models: Vec<String> = Vec::new();
        let named = decides.suggested.iter().map(|name| name.to_string());
        for model in named.chain(self.kept_list(DECISIONS_LISTED)).chain(self.kept_list(DECISIONS_ADDED)) {
            if !model.is_empty() && !models.contains(&model) {
                models.push(model);
            }
        }
        models
    }
}

/// A provider as the panel shows it: never its key, only whether one is set.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    pub id: String,
    pub preset: String,
    pub kind: ProviderKind,
    pub title: String,
    pub base_url: Option<String>,
    pub options: BTreeMap<String, String>,
    pub key: SecretMask,
    /// The hearing, the voice or the live talk goes by this key: it stays when the provider is removed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub key_stays: bool,
    pub needs_key: bool,
    pub editable_url: bool,
    pub models: Vec<String>,
    /// The models advised of what it lists now (`named_model`): the panel marks them and takes them for a new key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested: Option<AdvisedModels>,
    /// Its decision models (docs/plans/sense-decision-models.md): asked with closed questions apart from its chat,
    /// never offered as the fast, the smart or the backup one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decision_models: Vec<String>,
    /// Those of them a person added by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decision_added: Vec<String>,
    pub check: Option<ProviderCheck>,
    /// Its questions leave the house.
    pub cloud: bool,
    pub local: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<&'static str>,
    /// A provider whose access is an account's (ChatGPT's plan): signed in or not, whose, what stands in the way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountView>,
    /// A provider whose service tells its access (DuoWave): what it said, and what its last refusal asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<ServiceAccess>,
    /// Its limit held now (docs/plans/provider-limits.md): why, until when, the station's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<LimitView>,
    /// What its service says is spent (DuoWave's `x-quota-*`, `GET /v1/quota`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<Quota>,
    /// The home's account at DuoWave, on the provider that reaches it (docs/plans/cloud-subscription.md, stage 1): the
    /// plan, the budgets as shares, where each use stands, the pages of the cabinet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription: Option<account::SubscriptionView>,
    /// The uses held on their own now (a spent budget of tasks while the conversation goes on), with the words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub use_limits: Vec<crate::dialog::llm::limits::UseLimit>,
    /// The helper whose model this is: a helper's row, or a model server of this computer (stage 6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helper: Option<ProviderHelper>,
    /// How long it is waited for when its card sets nothing (`options.firstWordS`), in seconds.
    pub first_word_default_s: u64,
}

/// The fast and the smart model advised of one account's.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdvisedModels {
    pub fast: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smart: Option<String>,
}

/// The helper behind a provider, for its mark in «Мозг».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderHelper {
    pub id: String,
    pub name: String,
    pub kind: HelperKind,
    /// `off` — no longer given: switched off, kept from the model, gone from the list.
    pub state: HelperState,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChoiceView {
    pub fast: Option<BrainPick>,
    pub smart: Option<BrainPick>,
    pub effort: String,
    /// Answers when the chosen model gives no answer; `env` as the provider: the .env model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<BrainPick>,
    /// `gateway` — the gateway chose the backup by itself; `declined` — a person said «не нужна»; absent — a person's
    /// backup, or «пусть выберет шлюз» when there is none.
    #[serde(rename = "backupBy", skip_serializing_if = "Option::is_none")]
    pub backup_by: Option<BackupBy>,
    /// This gateway sets the backup by itself while nobody declined one, and takes `backup: "auto"` to hand the choice
    /// back to it («пусть выберет шлюз», owner's decision 18). A gateway without block «Дом» (0.13.0, 0.14.0) has
    /// neither: the panel then offers only «не нужна».
    #[serde(rename = "autoBackup")]
    pub auto_backup: bool,
    /// «Когда кончился лимит, а запасной нет»: ask once, Alice, or the words (docs/plans/provider-limits.md).
    #[serde(rename = "onLimit")]
    pub on_limit: OnLimit,
    /// «Выбирать самому» (docs/plans/one-interface.md, stage 10): the gateway keeps the fast model, and `fast` is what it
    /// took; it takes `fast: "auto"` (and so says this gateway, which a gateway without it never does).
    #[serde(rename = "autoFast")]
    pub auto_fast: bool,
    /// The same for the smart model.
    #[serde(rename = "autoSmart")]
    pub auto_smart: bool,
}

/// `backup: "auto"` in a choice: «пусть выберет шлюз» — no backup of a person's and no «не нужна»: the gateway sets
/// one by itself when it may (default 6). The same word for the fast and the smart model: «Выбирать самому».
pub const AUTO_BACKUP: &str = "auto";

/// The model .env describes: it answers while the panel has chosen nothing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnvView {
    #[serde(serialize_with = "serialize_kind")]
    pub provider: DialogProvider,
    pub title: String,
    pub models: BrainModels,
    pub usable: bool,
    pub cloud: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BrainView {
    pub presets: Vec<&'static ProviderPreset>,
    pub providers: Vec<ProviderView>,
    pub choice: ChoiceView,
    pub status: BrainStatus,
    pub env: EnvView,
    /// One line about the backup while the main model is a helper's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<BrainNote>,
    /// An invitation's code waits for DuoWave's next sign-in (the code itself stays here).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub invite: bool,
    /// DuoWave's subscription is turned on in this home (`DUOWAVE_SUBSCRIPTION`). Off, no provider has an account to
    /// show and the panel offers none.
    #[serde(rename = "subscriptionOn", skip_serializing_if = "std::ops::Not::not")]
    pub subscription_on: bool,
}

/// «Мозг»'s line about the backup: `backupAuto` (the gateway chose it, and it may cost money), `backupNeeded` (none
/// can be chosen by itself: choose one), `backupClosed` (the regulator keeps the clouds in: words instead).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrainNote {
    pub kind: &'static str,
    pub text: String,
}

/// A provider's fields from the panel, as JSON: absent is unchanged; for the key '' removes it.
#[derive(Debug, Clone, Default)]
pub struct ProviderInput(pub Map<String, Value>);

impl ProviderInput {
    pub fn from_value(value: Value) -> ProviderInput {
        match value {
            Value::Object(map) => ProviderInput(map),
            _ => ProviderInput::default(),
        }
    }

    fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }
}

#[derive(Default)]
struct State {
    rows: Vec<ProviderRow>,
    choice: Brain,
}

/// Whether «Выход в интернет» refuses a provider's calls now, by the provider's id (`BrainService::set_refusals`).
pub type Refusals = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// The title of the computer's model among «Мозг»'s providers on a station before the helpers: the row becomes the
/// computer's own helper row at the first start (dialog/brain/brain_service.rs, `keep_helper_models`).
pub const BRAIN_TITLE: &str = "Модель на компьютере";

/// A provider's client and the stamp it was built for (the row's change, the key's hint, the depth).
struct Built {
    stamp: String,
    client: Arc<dyn LlmClient>,
}

/// A provider's decision client and the stamp it was built for, as `Built`.
struct BuiltDecider {
    stamp: String,
    client: Arc<dyn DecisionClient>,
}

pub struct BrainService {
    config: DialogConfig,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    env: EnvBrain,
    state: RwLock<State>,
    /// The panel's changes one at a time: each reads the stored rows, writes a row and its key, and reloads as one
    /// step (the Node gateway could not interleave them). Who pairs a row with its key — a client, a check — holds
    /// it too, so a key never meets another provider's address.
    mutation: Mutex<()>,
    clients: Mutex<HashMap<String, Built>>,
    /// The decision clients of the providers that have decision models, built as `clients` are.
    deciders: Mutex<HashMap<String, BuiltDecider>>,
    /// The access of each provider signed in with tokens, by id with its `created_at`: one per provider, so its
    /// clients and checks share one renewal at a time.
    accesses: Mutex<HashMap<String, (String, Arc<TokenAccess>)>>,
    /// The limits of each provider (docs/plans/provider-limits.md), by id with its `created_at`: its clients set them,
    /// «Мозг» passes a paused one by, its card shows them.
    limits: Mutex<HashMap<String, (String, ProviderCell)>>,
    /// The helpers that give a model (helper_models.rs). Unset — no helper is known and every road is open: the rows
    /// are asked as they are stored, as before the helpers.
    helpers: OnceLock<Arc<dyn ModelHelpers>>,
    /// Whether this gateway keeps its own settings: only then it sets the backup by itself (a station whose settings
    /// the computer keeps takes the computer's choice). Unset — it does.
    owner: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Whether «Выход в интернет» (src/egress) refuses a provider's calls now, by its id: its server of the person's
    /// does not answer, or it waits for a connection in a country its service works from. Such a model stands in for
    /// nobody — not in an away helper's place, not as the gateway's own backup —: it would only say «VPN не отвечает».
    /// Unset — none is refused, as before the routes.
    refusals: OnceLock<Refusals>,
    /// The rows whose model list this start asked for by itself (by id and `created_at`), listed or being asked: once
    /// each; one whose request failed is let go of, to be asked again.
    listed: Mutex<HashSet<(String, String)>>,
    /// When each service's list came last, by the row's id and `created_at` (`refresh_lists`); this start's only.
    list_came: Mutex<HashMap<(String, String), chrono::DateTime<chrono::Utc>>>,
    /// The account at DuoWave, shared with the other floors (docs/plans/cloud-subscription.md, stage 1).
    board: Arc<AccountBoard>,
    /// What the account's client remembers between two questions to the cloud hub (account.rs).
    account: account::Watch,
}

/// The helpers as «Мозг» read them for one decision — before its own lock (helper_models.rs).
#[derive(Default)]
struct Seen {
    /// The helpers are known (`set_helpers`): without them every road is open and no helper is known.
    known: bool,
    helpers: Vec<ModelHelper>,
    /// The regulator: home, mine, foreign.
    lets: [bool; 3],
    /// The providers paused by a limit now, by id (docs/plans/provider-limits.md).
    limited: HashSet<String>,
    /// The use of a plan the decision is made for: the conversation's, or a work's (docs/plans/cloud-subscription.md).
    usage: Use,
    /// The device chosen for thinking («Где работает»): an entry's id, or `self`.
    chosen: Option<String>,
}

impl Seen {
    fn lets(&self, reach: Reach) -> bool {
        !self.known
            || self.lets[match reach {
                Reach::Home => 0,
                Reach::Mine => 1,
                Reach::Foreign => 2,
            }]
    }

    /// The helper of a helper's row.
    fn helper(&self, id: &str) -> Option<&ModelHelper> {
        self.helpers.iter().find(|helper| helper.id == id && helper.provider.is_none())
    }

    /// The model helper a row already is: a model server of this computer (stage 6).
    fn named(&self, row: &str) -> Option<&ModelHelper> {
        self.helpers.iter().find(|helper| helper.provider.as_deref() == Some(row))
    }
}

/// A string field as the panel sent it, trimmed and cut to `max` characters; '' for anything else.
fn text(value: Option<&Value>, max: usize) -> String {
    let Some(text) = value.and_then(Value::as_str) else { return String::new() };
    let mut out = String::new();
    let mut units = 0;
    for c in text.trim().chars() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        out.push(c);
    }
    out
}

/// The first `max` characters.
fn head(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// About how `localeCompare` ordered model ids: punctuation, then digits, then letters in any case, lower case first
/// between equals.
fn locale_cmp(a: &str, b: &str) -> Ordering {
    const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    fn primary(c: char) -> (u8, u32) {
        if let Some(rank) = PUNCTUATION.find(c) {
            (0, rank as u32)
        } else if c.is_ascii_digit() {
            (1, c as u32)
        } else if c.is_alphabetic() {
            (2, c.to_lowercase().next().unwrap_or(c) as u32)
        } else {
            (3, c as u32)
        }
    }
    let primaries = |text: &str| text.chars().map(primary).collect::<Vec<_>>();
    primaries(a).cmp(&primaries(b)).then_with(|| {
        let cases = |text: &str| text.chars().map(|c| c.is_uppercase()).collect::<Vec<_>>();
        cases(a).cmp(&cases(b)).then_with(|| a.cmp(b))
    })
}

static NO_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)no API key").unwrap());
static KEY_REFUSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(401|403)\b|rejected the API key|unauthori[sz]ed|invalid.*key|permission").unwrap()
});
/// The key itself was refused, and nothing else: a request's own fault with a «key» in its text, or a model the key may
/// not use (403), is not told as the key's.
static KEY_ITSELF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^HTTP 401\b|rejected the API key|(invalid|incorrect)[ _](x-)?api[ _-]?key|api key not valid")
        .unwrap()
});
static NOT_FOUND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b404\b|does not know the model|model.*not.*(found|exist)").unwrap());
static REFUSED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(402|429)\b|rate limit|quota|insufficient|billing|credit").unwrap());
static UNREACHABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)ECONNREFUSED|ENOTFOUND|EAI_AGAIN|fetch failed|cannot reach|ECONNRESET|connection refused|dns error|error sending request|нет связи с",
    )
    .unwrap()
});
static TIMED_OUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)timeout|timed out|aborted|TimeoutError|did not answer in time|не ответил вовремя").unwrap()
});

/// Reads a stream to its end, cancelling it after the check's time.
async fn drain(
    mut stream: LlmStream,
    cancel: CancellationToken,
    mut on_event: impl FnMut(&LlmEvent),
) -> anyhow::Result<()> {
    let timer = tokio::time::sleep(CHECK_TIMEOUT);
    tokio::pin!(timer);
    loop {
        tokio::select! {
            _ = &mut timer, if !cancel.is_cancelled() => cancel.cancel(),
            item = stream.next() => match item {
                None => return Ok(()),
                Some(Ok(event)) => on_event(&event),
                Some(Err(error)) => return Err(error),
            },
        }
    }
}

impl BrainService {
    /// The service with the stored providers and choice; a database that cannot give them stops the start, as the
    /// Node gateway's constructor threw.
    pub fn new(
        config: DialogConfig,
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
    ) -> Result<BrainService, ApiError> {
        let env = EnvBrain::new(LlmSettings::from_dialog(&config));
        let service = BrainService {
            config,
            db,
            settings,
            secrets,
            events,
            env,
            state: RwLock::new(State::default()),
            mutation: Mutex::new(()),
            clients: Mutex::new(HashMap::new()),
            deciders: Mutex::new(HashMap::new()),
            accesses: Mutex::new(HashMap::new()),
            limits: Mutex::new(HashMap::new()),
            helpers: OnceLock::new(),
            owner: OnceLock::new(),
            refusals: OnceLock::new(),
            listed: Mutex::new(HashSet::new()),
            list_came: Mutex::new(HashMap::new()),
            board: AccountBoard::new(),
            account: account::Watch::default(),
        };
        service.fill_no_address()?;
        service.reload()?;
        service.read_subscription();
        Ok(service)
    }

    /// The helpers that give a model: from now on each has its row, and who answers knows whether they are on the
    /// line.
    pub fn set_helpers(&self, helpers: Arc<dyn ModelHelpers>) {
        let _ = self.helpers.set(helpers);
    }

    /// Whether this gateway keeps its own settings now (placement's `owns_settings`).
    pub fn set_owner(&self, owns: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.owner.set(owns);
    }

    fn owns(&self) -> bool {
        self.owner.get().is_none_or(|owns| owns())
    }

    /// What «Выход в интернет» refuses now (app.rs: its published decisions, `egress::refused_row`).
    pub fn set_refusals(&self, refused: Refusals) {
        let _ = self.refusals.set(refused);
    }

    /// The .env model as a key of the person's own, when «Запасная» names it (account.rs).
    fn env_key(&self, pick: &BrainPick) -> Option<account::OwnKeyView> {
        let slot = (pick.provider == ENV_PROVIDER).then(|| self.env.slot(ModelProfile::Smart)).flatten()?;
        Some(account::OwnKeyView { provider: ENV_PROVIDER.into(), title: slot.title, model: slot.model })
    }

    /// Whether a provider's calls are refused now: its model stands in for nobody.
    fn refused(&self, provider: &str) -> bool {
        self.refusals.get().is_some_and(|refused| refused(provider))
    }

    /// The helpers now, read before `mutation` is taken: for the conversation.
    fn seen(&self) -> Seen {
        self.seen_for(Use::Talk)
    }

    /// The same for a call counted as one use of a plan: a provider that holds only another use is not passed by.
    fn seen_for(&self, usage: Use) -> Seen {
        let limited = self.paused_providers(usage);
        let Some(helpers) = self.helpers.get() else { return Seen { limited, usage, ..Seen::default() } };
        let lets = [Reach::Home, Reach::Mine, Reach::Foreign].map(|reach| helpers.lets(reach));
        Seen { known: true, helpers: helpers.model_helpers(), lets, limited, usage, chosen: helpers.chosen_device() }
    }

    /// The providers «Мозг» passes by for a call of this use now, until their probe is due (`ProviderCell::
    /// passed_by`): a limit holds them, and nobody is to be asked before the backup answers.
    fn paused_providers(&self, usage: Use) -> HashSet<String> {
        let now = chrono::Utc::now();
        let limits = self.limits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        limits.iter().filter(|(_, (_, cell))| cell.passed_by(usage, now)).map(|(id, _)| id.clone()).collect()
    }

    /// The account at DuoWave as the floors share it (`core::account`): the DuoWave provider's limits write the
    /// pockets and the held uses there, the account's client the plan.
    pub fn board(&self) -> Arc<AccountBoard> {
        self.board.clone()
    }

    // The panel.

    pub fn view(&self) -> BrainView {
        let seen = self.seen();
        let (rows, choice) = self.snapshot();
        self.refresh_quotas(&rows);
        self.account_looked(chrono::Utc::now());
        // A helper's model is the gateway's own row: never offered.
        let mut presets: Vec<&'static ProviderPreset> =
            PROVIDER_PRESETS.iter().filter(|preset| preset.id != HELPER_PRESET).collect();
        presets.sort_by_key(|preset| preset.order);
        let env_status = self.env.status();
        BrainView {
            presets,
            providers: rows.iter().map(|row| self.provider_view(row, &seen)).collect(),
            choice: ChoiceView {
                fast: choice.fast.clone(),
                smart: choice.smart.clone(),
                effort: self.effort_of(&choice),
                backup: choice.backup.clone(),
                backup_by: choice.backup_by,
                auto_backup: true,
                on_limit: choice.on_limit.unwrap_or_default(),
                auto_fast: choice.auto_fast,
                auto_smart: choice.auto_smart,
            },
            note: self.note(&rows, &choice, &seen),
            invite: self.has_invite(),
            subscription_on: self.board.on(),
            status: self.status_of(&rows, &choice),
            env: EnvView {
                provider: self.config.provider,
                title: env_status
                    .profiles
                    .fast
                    .as_ref()
                    .map(|profile| profile.title.clone())
                    .unwrap_or_else(|| crate::tr!(services::no)),
                models: BrainModels { fast: self.config.models.fast.clone(), smart: self.config.models.smart.clone() },
                usable: self.env.slot(ModelProfile::Fast).is_some(),
                cloud: env_status.cloud,
            },
        }
    }

    pub fn add(&self, input: &ProviderInput, actor: Option<Actor>) -> Result<ProviderView, ApiError> {
        let preset = input
            .get("preset")
            .and_then(Value::as_str)
            .and_then(preset_of)
            .ok_or_else(|| ApiError::bad_request(crate::tr!(services::unknown_provider)))?;
        if preset.id == HELPER_PRESET {
            return Err(ApiError::bad_request(crate::tr!(services::turbo_s_model)));
        }
        let base_url = address(preset, input.get("baseUrl"))?;
        let title = Some(text(input.get("title"), 60)).filter(|title| !title.is_empty()).unwrap_or(preset.title.into());
        let mut options = fields(preset, input.get("options"));
        if let Some(Some(seconds)) = first_word(input.get("options"))? {
            options.insert(FIRST_WORD.into(), seconds);
        }
        let seen = self.seen();
        let (id, view) = {
            let _mutation = self.lock();
            let id = new_id(&self.ids()?, preset.id);
            // A key or a sign-in left under this id by an earlier provider (a removal that failed half-way) never
            // reaches this one. One that the same service hears or speaks by is its key too.
            let shared = Some(key_of(&id)).filter(|key| cards::shares(key));
            self.secrets.delete_all_but(&format!("llm:{id}:"), shared.as_deref())?;
            self.secrets.delete(&record_id(&id))?;
            let now = now_iso();
            self.db.with(|c| {
                c.execute(
                    "INSERT INTO llm_providers (id, preset, kind, title, base_url, options, models, last_check,
                     created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', NULL, ?7, ?7)",
                    params![id, preset.id, preset.kind.as_str(), title, base_url, json!(options).to_string(), now],
                )
            })?;
            if let Some(key) = input.get("key").and_then(Value::as_str) {
                self.secrets.set(&key_of(&id), Some(key.trim()))?;
            }
            self.reload()?;
            let view = self.provider_view(&self.row(&id)?, &seen);
            (id, view)
        };
        if preset.id == super::presets::DUOWAVE_PRESET {
            self.account_key_changed(&id);
        }
        self.events.emit(GatewayEvent::BrainChanged { change: "provider.added".into(), provider_id: Some(id), actor });
        Ok(view)
    }

    /// Changes what the input names, nothing else; the key only of a provider that is still there.
    pub fn update(&self, id: &str, input: &ProviderInput, actor: Option<Actor>) -> Result<ProviderView, ApiError> {
        let seen = self.seen();
        let view = {
            let _mutation = self.lock();
            let row = self.stored_row(id)?.ok_or_else(missing)?;
            if row.helper().is_some() {
                return Err(helpers_own());
            }
            let preset = preset_of(&row.preset);
            let title = input.get("title").map(|value| {
                Some(text(Some(value), 60))
                    .filter(|title| !title.is_empty())
                    .or_else(|| preset.map(|preset| preset.title.to_string()))
                    .unwrap_or_else(|| row.title.clone())
            });
            let base_url = match (preset, input.get("baseUrl")) {
                (Some(preset), Some(value)) => Some(address(preset, Some(value))?),
                _ => None,
            };
            let options = match (preset, input.get("options")) {
                (Some(preset), Some(value)) => {
                    // The service's word on the access and on its models is not the panel's to change.
                    let mut given = fields(preset, Some(value));
                    let kept = |name: &str| {
                        name == MODELS_SEEING
                            || [ACCESS_PREFIX, DEFAULTS_PREFIX, DECISIONS_PREFIX, ACCOUNT_PREFIX]
                                .iter()
                                .any(|prefix| name.starts_with(prefix))
                    };
                    given.extend(
                        row.options
                            .iter()
                            .filter(|(name, _)| kept(name))
                            .map(|(name, value)| (name.clone(), value.clone())),
                    );
                    // Not named: the wait stays as it was; named empty: back to the default.
                    let wait = match first_word(Some(value))? {
                        None => row.options.get(FIRST_WORD).cloned(),
                        Some(wait) => wait,
                    };
                    if let Some(seconds) = wait {
                        given.insert(FIRST_WORD.into(), seconds);
                    }
                    Some(json!(given).to_string())
                }
                _ => None,
            };
            let changed = self.db.with(|c| {
                c.execute(
                    "UPDATE llm_providers SET title = COALESCE(?2, title),
                     base_url = CASE WHEN ?3 THEN ?4 ELSE base_url END, options = COALESCE(?5, options),
                     updated_at = ?6 WHERE id = ?1",
                    params![id, title, base_url.is_some(), base_url.flatten(), options, now_iso()],
                )
            })?;
            // Gone meanwhile: no key is written, so none waits under an id the next provider may get.
            if changed == 0 {
                return Err(missing());
            }
            if let Some(key) = input.get("key").and_then(Value::as_str) {
                self.secrets.set(&key_of(id), Some(key.trim()))?;
            }
            self.reload()?;
            self.provider_view(&self.row(id)?, &seen)
        };
        if input.get("key").is_some_and(Value::is_string) {
            self.account_key_changed(id);
        }
        self.events.emit(GatewayEvent::BrainChanged {
            change: "provider.updated".into(),
            provider_id: Some(id.to_string()),
            actor,
        });
        Ok(view)
    }

    /// The provider that thinks by the key kept under this name in the safe: its id and its name.
    pub fn thinks_by(&self, key: &str) -> Option<(String, String)> {
        let (rows, _) = self.snapshot();
        let row = rows.into_iter().find(|row| key_of(&row.id) == key).filter(|_| self.secrets.has(key))?;
        Some((row.id, row.title))
    }

    /// The hearing, the voice or the live talk goes by the provider's key: it stays when the provider goes.
    fn key_stays(&self, id: &str) -> bool {
        Stored::read(&self.settings).goes_by(&key_of(id))
    }

    /// A provider gone, with its key and its sign-in. A helper's row goes with its helper; once its helper is no longer
    /// listed, a row a choice kept is the person's to remove like any other.
    pub fn remove(&self, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        let seen = self.seen();
        {
            let _mutation = self.lock();
            if !self.ids()?.iter().any(|known| known == id) {
                return Err(missing());
            }
            let listed = |helper: &str| !seen.known || seen.helper(helper).is_some();
            if self.stored_row(id)?.is_some_and(|row| row.helper().is_some_and(listed)) {
                return Err(helpers_own());
            }
            let choice = self.settings.peek(&BRAIN)?.unwrap_or_default();
            let answering = |pick: &Option<BrainPick>| pick.as_ref().is_some_and(|pick| pick.provider == id);
            // A model the gateway keeps by itself («Выбирать самому») holds nothing back: it is taken anew after.
            if (answering(&choice.fast) && !choice.auto_fast) || (answering(&choice.smart) && !choice.auto_smart) {
                return Err(ApiError::conflict(crate::tr!(services::this_provider_is)));
            }
            let auto_pick =
                (answering(&choice.fast) && choice.auto_fast) || (answering(&choice.smart) && choice.auto_smart);
            // The gateway's own pick is no person's choice to keep: it goes with its provider, and after the removal's
            // news the gateway looks again among the clouds left (keep_backup). A person's backup stays theirs to change.
            let gateways_pick = answering(&choice.backup) && choice.backup_by == Some(BackupBy::Gateway);
            if answering(&choice.backup) && !gateways_pick {
                return Err(ApiError::conflict(crate::tr!(services::this_provider_is_backup)));
            }
            let flow = self.stored_row(id)?.and_then(|row| token_flow(&row.preset));
            if self.db.with(|c| c.execute("DELETE FROM llm_providers WHERE id = ?1", params![id]))? == 0 {
                return Err(missing());
            }
            if gateways_pick || auto_pick {
                let mut next = choice;
                if gateways_pick {
                    next.backup = None;
                    next.backup_by = None;
                }
                if auto_pick {
                    let rows = self.load_rows()?;
                    self.apply_auto(&rows, &mut next);
                }
                self.settings.set(&BRAIN, &next, actor.clone())?;
            }
            let stays = self.key_stays(id).then(|| key_of(id));
            self.secrets.delete_all_but(&format!("llm:{id}:"), stays.as_deref())?;
            let signed: Option<TokenRecord> =
                self.secrets.get(&record_id(id)).and_then(|text| serde_json::from_str(&text).ok());
            self.secrets.delete(&record_id(id))?;
            self.accesses.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(id);
            // The sign-in ends at the service too; unconfirmed, the owner disconnects DuoWave in the service's settings.
            if let (Some(flow), Some(record), Ok(runtime)) = (flow, signed, tokio::runtime::Handle::try_current()) {
                let provider = id.to_string();
                runtime.spawn(async move {
                    if !tokens::revoke(flow, &record).await {
                        tracing::warn!(target: "brain", "{provider}: the sign-in was not revoked at the service");
                    }
                });
            }
            self.reload()?;
        }
        self.account_key_changed(id);
        self.events.emit(GatewayEvent::BrainChanged {
            change: "provider.removed".into(),
            provider_id: Some(id.to_string()),
            actor,
        });
        Ok(())
    }

    /// «Войти через …»: the sign-in of a provider whose service has one (src/oauth). What it brings lands on this
    /// provider as it is now — not on a later one that takes its id meanwhile. `here`: the panel is open on this
    /// computer, so the browser's return reaches the gateway.
    ///
    /// A service of ours (`extras`) also gets the invitation's code — the one given now is kept, else the kept one
    /// goes, until a sign-in brings a key — and this device's name, the given one or the host's.
    pub fn sign_in(&self, id: &str, engine: &OAuthService, here: bool, extra: Extra) -> Result<SignInStart, ApiError> {
        let row = {
            let _mutation = self.lock();
            self.stored_row(id)?.ok_or_else(missing)?
        };
        let sign_in = preset_of(&row.preset)
            .and_then(|preset| preset.sign_in.as_ref())
            .ok_or_else(|| ApiError::bad_request(crate::tr!(services::this_provider_connects)))?;
        let extra = match sign_in.flow {
            Flow::KeyExchange { extras: true, .. } => {
                if let Some(code) = &extra.invite {
                    self.settings.set(&DUOWAVE_INVITE, code, None)?;
                }
                Extra {
                    invite: extra.invite.or_else(|| self.settings.get(&DUOWAVE_INVITE, None)),
                    client: extra.client.or_else(device_name),
                }
            }
            _ => Extra::default(),
        };
        engine.start(sign_in, target_of(&row), here, &extra)
    }

    /// The invitation's code DuoWave's next sign-in takes: kept until a sign-in brings a key; None forgets it.
    pub fn set_invite(&self, code: Option<&str>, actor: Option<Actor>) -> Result<(), ApiError> {
        match code {
            Some(code) => self.settings.set(&DUOWAVE_INVITE, &code.to_string(), actor),
            None => self.settings.forget(&DUOWAVE_INVITE),
        }
    }

    /// Whether an invitation's code waits for DuoWave's next sign-in: the panel shows its big button.
    pub fn has_invite(&self) -> bool {
        self.settings.get(&DUOWAVE_INVITE, None).is_some()
    }

    /// What a sign-in brought, on the provider that began it — still there and not replaced by another under its id:
    /// a key kept as a pasted one would be, or tokens kept on this gateway. The provider's title for the panel.
    pub fn signed_in(
        &self,
        id: &str,
        created_at: &str,
        credential: Credential,
        actor: Option<Actor>,
    ) -> Result<Delivered, ApiError> {
        let mut grant = None;
        let (title, first, preset) = {
            let _mutation = self.lock();
            let row = self.stored_row(id)?.filter(|row| row.created_at == created_at).ok_or_else(missing)?;
            let first = !self.secrets.has(&key_of(id));
            match credential {
                Credential::Key(given) => {
                    self.secrets.set(&key_of(id), Some(&given.key))?;
                    self.apply_grant(&row, &given)?;
                    grant = Some(given);
                }
                // A relay's key is the helpers', never a provider's (oauth/controller.rs routes it there).
                Credential::Relay(_) => return Err(crate::oauth::stale()),
                Credential::Tokens(record) => {
                    let text = serde_json::to_string(&record).map_err(ApiError::internal)?;
                    self.secrets.set(&record_id(id), Some(&text))?;
                    if let Some(access) = self.access_of(&row) {
                        access.reset();
                    }
                }
            }
            self.db.with(|c| {
                c.execute(
                    "UPDATE llm_providers SET updated_at = ?3 WHERE id = ?1 AND created_at = ?2",
                    params![id, created_at, now_iso()],
                )
            })?;
            self.reload()?;
            (row.title, first, row.preset)
        };
        if grant.is_some() {
            self.account_key_changed(id);
        }
        self.events.emit(GatewayEvent::BrainChanged {
            change: "provider.login".into(),
            provider_id: Some(id.to_string()),
            actor: actor.clone(),
        });
        let Some(grant) = grant else { return Ok(Delivered { title, note: None }) };
        // The invitation went with a sign-in that brought a key: spent.
        let ours = preset_of(&preset).and_then(|preset| preset.sign_in.as_ref()).map(|sign_in| sign_in.flow);
        if matches!(ours, Some(Flow::KeyExchange { extras: true, .. })) {
            self.settings.forget(&DUOWAVE_INVITE)?;
        }
        let open = grant.access.as_ref().is_none_or(|access| access.active || !grant.models.is_empty());
        if !open {
            let note = crate::tr!(services::with_is_connected, with = title);
            return Ok(Delivered { title, note: Some(note.to_string()) });
        }
        self.choose_granted(id, &grant, first, actor)?;
        Ok(Delivered { title, note: None })
    }

    /// What a key's service gave beyond the key, on its row: the address, the plan's models, its word on the access;
    /// the last refusal is let go. The caller holds `mutation`.
    fn apply_grant(&self, row: &ProviderRow, grant: &KeyGrant) -> Result<(), ApiError> {
        let mut options: BTreeMap<String, String> = row
            .options
            .iter()
            .filter(|(name, _)| {
                !name.starts_with(ACCESS_PREFIX)
                    && !name.starts_with(DEFAULTS_PREFIX)
                    && !name.starts_with(ACCOUNT_PREFIX)
            })
            .map(|(n, v)| (n.clone(), v.clone()))
            .collect();
        if let Some(seeing) = &grant.seeing {
            options.insert(DEFAULTS_SEEING.into(), json!(seeing).to_string());
        }
        for (name, model) in [(DEFAULTS_FAST, &grant.fast), (DEFAULTS_SMART, &grant.smart)] {
            if let Some(model) = model.as_ref().filter(|model| !model.is_empty()) {
                options.insert(name.into(), model.clone());
            }
        }
        if let Some(access) = &grant.access {
            options.insert(ACCESS_ACTIVE.into(), access.active.to_string());
            if let Some(tier) = &access.tier {
                options.insert(ACCESS_TIER.into(), tier.clone());
            }
            if let Some(plan) = &access.plan {
                options.insert(ACCESS_PLAN.into(), plan.clone());
            }
            if let Some(ends_at) = &access.ends_at {
                options.insert(ACCESS_ENDS.into(), ends_at.clone());
            }
        }
        let models = (!grant.models.is_empty()).then(|| json!(grant.models).to_string());
        self.db.with(|c| {
            c.execute(
                "UPDATE llm_providers SET base_url = COALESCE(?3, base_url), models = COALESCE(?4, models),
                 options = ?5 WHERE id = ?1 AND created_at = ?2",
                params![row.id, row.created_at, grant.base_url, models, json!(options).to_string()],
            )
        })?;
        if let Some(cell) = self.limit_cell(row) {
            cell.reset();
        }
        Ok(())
    }

    /// The profiles a key's service names (`defaults`), softly: at the first sign-in «быстрый» and «сильный» go to it;
    /// at a later one (the key was there: revoked, a model left the plan) only the profiles already on this provider
    /// change — a model the person chose elsewhere stays. A profile the service does not name stays as it is.
    fn choose_granted(&self, id: &str, grant: &KeyGrant, first: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        let choice = self.settings.peek(&BRAIN)?.unwrap_or_default();
        let ours = |pick: &Option<BrainPick>| pick.as_ref().is_some_and(|pick| pick.provider == id);
        let mut input = Map::new();
        // A profile the gateway keeps by itself («Выбирать самому») is left to it: it takes the service's word from the
        // row (`apply_grant`) at its next look.
        for (profile, model, chosen, auto) in [
            ("fast", &grant.fast, &choice.fast, choice.auto_fast),
            ("smart", &grant.smart, &choice.smart, choice.auto_smart),
        ] {
            if let Some(model) = model.as_ref().filter(|_| !auto && (first || ours(chosen))) {
                input.insert(profile.into(), json!({ "provider": id, "model": model }));
            }
        }
        if input.is_empty() {
            self.keep_auto();
            return Ok(());
        }
        // A smart left out follows the fast one (`choose`): kept as it was when the service names only «быстрый».
        if !input.contains_key("smart") && !choice.auto_smart {
            if let Some(smart) = &choice.smart {
                input.insert("smart".into(), json!({ "provider": smart.provider, "model": smart.model }));
            }
        }
        self.choose(&input, actor).map(|_| ())
    }

    /// Who gets what a provider's sign-in brings: for tests that sign in with a service of their own.
    #[cfg(any(test, feature = "testing"))]
    pub fn sign_in_target(&self, id: &str) -> Result<Target, ApiError> {
        let _mutation = self.lock();
        self.stored_row(id)?.map(|row| target_of(&row)).ok_or_else(missing)
    }

    /// The models: fast and smart (null: back to .env; a smart left out follows the fast one), the backup (null: none,
    /// «не нужна» — the gateway sets none by itself; `"auto"`: the gateway's to choose; `env` as the provider: the .env
    /// model) and Claude's depth.
    pub fn choose(&self, input: &Map<String, Value>, actor: Option<Actor>) -> Result<BrainView, ApiError> {
        let mutation = self.lock();
        let rows = self.load_rows()?;
        let mut next = self.settings.peek(&BRAIN)?.unwrap_or_default();
        for profile in ["fast", "smart", "backup"] {
            let Some(value) = input.get(profile) else { continue };
            // «Пусть выберет шлюз» (owner's decision 18): a person's backup, a «не нужна» and the gateway's own pick
            // all go. After this choice's news the gateway looks again (keep_backup) and takes what qualifies now: the
            // same model while it still does, another when its key went or VPN refuses it, none beside a cloud main.
            if profile == "backup" && value.as_str() == Some(AUTO_BACKUP) {
                next.backup = None;
                next.backup_by = None;
                continue;
            }
            // «Выбирать самому» (docs/plans/one-interface.md, stage 10): the gateway takes the model below
            // (`apply_auto`) and keeps it after every change of the accounts (`keep_auto`).
            if value.as_str() == Some(AUTO_BACKUP) {
                match profile {
                    "fast" => next.auto_fast = true,
                    _ => next.auto_smart = true,
                }
                continue;
            }
            let pick = if value.is_null() {
                None
            } else {
                let provider = value.get("provider").and_then(Value::as_str);
                // The .env model may be the backup when it can answer.
                let env = profile == "backup" && self.env.slot(ModelProfile::Fast).is_some();
                let known =
                    |provider: &&str| rows.iter().any(|row| row.id == *provider) || (env && *provider == ENV_PROVIDER);
                let Some(provider) = provider.filter(known) else {
                    return Err(ApiError::bad_request(crate::tr!(services::there_is_no_such_provider)));
                };
                let model = text(value.get("model"), 200);
                if model.is_empty() {
                    return Err(ApiError::bad_request(crate::tr!(services::choose_model)));
                }
                // A decision model writes no words: it answers no profile (it has a row of its own in «Мозг»).
                let decides = rows
                    .iter()
                    .filter(|row| row.id == provider)
                    .any(|row| row.decision_models().contains(&model) || row.decides().is_some_and(|d| d.only));
                if decides {
                    return Err(ApiError::bad_request(crate::tr!(services::decision_model_writes_no_words)));
                }
                Some(BrainPick { provider: provider.to_string(), model })
            };
            match profile {
                // A person's own pick, or «по умолчанию» (null): the gateway no longer keeps it.
                "fast" => (next.fast, next.auto_fast) = (pick, false),
                "smart" => (next.smart, next.auto_smart) = (pick, false),
                _ => {
                    // A person's choice is theirs; their «не нужна» is remembered: the gateway sets none by itself.
                    next.backup_by = if pick.is_some() { None } else { Some(BackupBy::Declined) };
                    next.backup = pick;
                }
            }
        }
        if let Some(on_limit) = input.get("onLimit") {
            match on_limit.as_str().and_then(OnLimit::parse) {
                Some(on_limit) => next.on_limit = Some(on_limit),
                None => return Err(ApiError::bad_request(crate::tr!(services::when_limit_runs))),
            }
        }
        if let Some(effort) = input.get("effort") {
            match effort.as_str().filter(|effort| LLM_EFFORTS.contains(effort)) {
                Some(effort) => next.effort = Some(effort.to_string()),
                None => return Err(ApiError::bad_request(crate::tr!(services::thinking_depth_low))),
            }
        }
        if next.auto_fast || next.auto_smart {
            self.apply_auto(&rows, &mut next);
        }
        if next.fast.is_none() {
            next.smart = None;
        }
        self.settings.set(&BRAIN, &next, actor.clone())?;
        self.reload()?;
        drop(mutation);
        self.events.emit(GatewayEvent::BrainChanged { change: "choice".into(), provider_id: None, actor });
        tracing::info!(target: "brain", "dialog: {}", self.description());
        Ok(self.view())
    }

    /// The service's models, asked now (the panel's «Обновить»); also kept for the card. An unknown provider is an
    /// ApiError inside; a service that fails is a plain error (the route answers 500, as Nest did).
    pub async fn models(&self, id: &str) -> anyhow::Result<Vec<String>> {
        let (row, settings) = self.paired(id)?;
        // Its decision models first: a service that lists both kinds in one list must not offer one as a chat model.
        let deciding = self.list_deciders(&row, &settings).await;
        let Listed { mut models, seeing } = match self.list_models(&row, &settings).await {
            Ok(listed) => listed,
            // Ollama or LM Studio not running or not installed: an everyday state the first steps look for, not a
            // fault — said in words, the reason in the log at info.
            Err(error) if preset_of(&row.preset).is_some_and(|preset| preset.local) => {
                tracing::info!(target: "brain", "models of {id}: {}", self.secrets.redact(&format!("{error:#}")));
                return Err(ApiError::bad_gateway(self.problem_of(&error)).into());
            }
            Err(error) => return Err(error),
        };
        if let Some(deciding) = &deciding {
            models.retain(|model| !deciding.contains(model));
        }
        let _mutation = self.lock();
        // Kept only on the provider that was asked: one that took its id since keeps its own list.
        self.db
            .with(|c| {
                c.execute(
                    "UPDATE llm_providers SET models = ?3 WHERE id = ?1 AND created_at = ?2",
                    params![id, row.created_at, json!(models).to_string()],
                )
            })
            .map_err(ApiError::from)?;
        self.keep_option(&row, MODELS_SEEING, seeing.map(|seeing| json!(seeing).to_string()))?;
        if let Some(deciding) = deciding {
            self.keep_option(&row, DECISIONS_LISTED, Some(json!(deciding).to_string()))?;
        }
        self.reload()?;
        Ok(models)
    }

    /// The decision models a provider's service lists itself, asked now. None: its preset has none or does not list
    /// them (they are added by name), or the list did not come: what was kept stays.
    async fn list_deciders(&self, row: &ProviderRow, settings: &LlmSettings) -> Option<Vec<String>> {
        self.list_deciders_as(row, settings, row.decides()?).await
    }

    /// The same, asked the way `decides` says.
    async fn list_deciders_as(
        &self,
        row: &ProviderRow,
        settings: &LlmSettings,
        decides: Decides,
    ) -> Option<Vec<String>> {
        if !decides.lists {
            return None;
        }
        match decisions::listed(settings, decides.dialect).await {
            Ok(listed) => Some(listed),
            Err(error) => {
                let error = self.secrets.redact(&format!("{error:#}"));
                tracing::info!(target: "brain", "{}: its decision models are not listed: {error}", row.id);
                None
            }
        }
    }

    /// One of the gateway's own keys of a row's `options` set, or taken away: on the provider that was read, as it is
    /// stored now, so a change of its card made meanwhile stays. The caller holds `mutation`.
    fn keep_option(&self, row: &ProviderRow, name: &str, value: Option<String>) -> Result<(), ApiError> {
        let Some(stored) = self.stored_row(&row.id)?.filter(|stored| stored.created_at == row.created_at) else {
            return Ok(());
        };
        let mut options = stored.options;
        match value {
            Some(value) => options.insert(name.to_string(), value),
            None => options.remove(name),
        };
        self.db.with(|c| {
            c.execute(
                "UPDATE llm_providers SET options = ?3 WHERE id = ?1 AND created_at = ?2",
                params![row.id, row.created_at, json!(options).to_string()],
            )
        })?;
        Ok(())
    }

    /// The decision models a person added to a provider by their names (docs/plans/sense-decision-models.md, stage
    /// А1): where its service's list does not show them, or tells them from no other (Ollama). The whole list, as it
    /// is to be from now on. Only a provider that can be asked to decide takes them.
    pub fn set_decision_models(
        &self,
        id: &str,
        names: &[String],
        actor: Option<Actor>,
    ) -> Result<ProviderView, ApiError> {
        let seen = self.seen();
        let view = {
            let _mutation = self.lock();
            let row = self.stored_row(id)?.ok_or_else(missing)?;
            if row.decides().is_none() {
                return Err(ApiError::bad_request(crate::tr!(services::no_decision_models_here)));
            }
            let mut added: Vec<String> = Vec::new();
            for name in names {
                let name: String = name.trim().chars().take(200).collect();
                if !name.is_empty() && !added.contains(&name) {
                    added.push(name);
                }
            }
            if added.len() > DECISIONS_ADDED_MAX {
                return Err(ApiError::bad_request(crate::tr!(
                    services::too_many_decision_models,
                    max = DECISIONS_ADDED_MAX
                )));
            }
            self.keep_option(&row, DECISIONS_ADDED, (!added.is_empty()).then(|| json!(added).to_string()))?;
            self.reload()?;
            self.provider_view(&self.row(id)?, &seen)
        };
        self.events.emit(GatewayEvent::BrainChanged {
            change: "provider.updated".into(),
            provider_id: Some(id.to_string()),
            actor,
        });
        Ok(view)
    }

    /// Whether this model of this provider is one of its decision models.
    pub fn decides(&self, provider: &str, model: &str) -> bool {
        let (rows, _) = self.snapshot();
        rows.iter().any(|row| row.id == provider && row.decision_models().iter().any(|name| name == model))
    }

    /// A provider's decision model, to ask now, with the provider's own key, headers and limits. None: no such
    /// provider, the model is not one of its decision models, or it may not be asked now: its computer away, the
    /// regulator, a limit that runs.
    pub fn decider(&self, provider: &str, model: &str) -> Option<Decider> {
        let seen = self.seen();
        let _mutation = self.lock();
        let (rows, _) = self.snapshot();
        let row = rows.iter().find(|row| row.id == provider)?;
        let decides = row.decides()?;
        if !row.decision_models().iter().any(|name| name == model) {
            return None;
        }
        if !matches!(judge_row(row, model, &seen).judged, Judged::Open) {
            return None;
        }
        let stamp = self.stamp_of(row, &seen);
        let mut deciders = self.deciders.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let client = match deciders.get(&row.id).filter(|built| built.stamp == stamp) {
            Some(built) => built.client.clone(),
            None => {
                let client: Arc<dyn DecisionClient> =
                    Arc::new(DecisionApi::new(self.settings_of(row, &seen), decides.dialect));
                deciders.insert(row.id.clone(), BuiltDecider { stamp, client: client.clone() });
                client
            }
        };
        Some(Decider {
            client,
            model: model.to_string(),
            provider: row.id.clone(),
            title: title_of(row, &seen),
            cloud: cloud_now(row, &seen),
        })
    }

    /// «Проверить» of a provider that has decision models only: its list, and one small question with the time of its
    /// answer. Such a provider has no chat to ask a word of, and no tools.
    async fn check_decider(
        &self,
        row: &ProviderRow,
        settings: &LlmSettings,
        decides: Decides,
        model: Option<&Value>,
    ) -> Result<ProviderCheck, ApiError> {
        let at = now_iso();
        let listed = self.list_deciders_as(row, settings, decides).await;
        {
            let _mutation = self.lock();
            if let Some(listed) = listed {
                self.keep_option(row, DECISIONS_LISTED, Some(json!(listed).to_string()))?;
            }
        }
        let given = text(model, 200);
        let known = self.stored_row(&row.id)?.map(|stored| stored.decision_models()).unwrap_or_default();
        let target = Some(given).filter(|model| !model.is_empty()).or_else(|| known.first().cloned());
        let Some(target) = target else {
            let problem = Some(crate::tr!(services::service_did_not_name));
            return self.save_check(
                row,
                &[],
                ProviderCheck { at, ok: false, model: None, first_word_ms: None, tools: None, problem },
            );
        };
        let request = Decision {
            model: target.clone(),
            state: vec![("phrase".into(), json!("yes"))],
            questions: vec![Asked::named("check", "Is the phrase a yes or a no?", &["yes".into(), "no".into()])],
        };
        let api = DecisionApi::new(settings.clone(), decides.dialect);
        let result = match api.decide(request, CancellationToken::new()).await {
            Ok(decided) if decided.of("check").is_some() => ProviderCheck {
                at,
                ok: true,
                model: Some(target),
                first_word_ms: Some(decided.ms),
                tools: None,
                problem: None,
            },
            Ok(_) => {
                let problem = Some(crate::tr!(services::decision_did_not_read));
                ProviderCheck { at, ok: false, model: Some(target), first_word_ms: None, tools: None, problem }
            }
            Err(error) => {
                let detail = self.secrets.redact(&check_detail(&error));
                tracing::warn!(target: "brain", "{}: the check of {target} failed: {detail}", row.title);
                let problem = Some(self.problem_of(&error));
                ProviderCheck { at, ok: false, model: Some(target), first_word_ms: None, tools: None, problem }
            }
        };
        self.save_check(row, &[], result)
    }

    /// «Проверить»: the list of models, a short answer with the time to the first word, and whether the model calls a
    /// tool when asked. The result stays on the card.
    pub async fn check(&self, id: &str, model: Option<&Value>) -> Result<ProviderCheck, ApiError> {
        // The row and its key as they are now, together: a provider that takes the id during the check gets
        // neither this check nor its key sent to this address.
        let (row, settings) = self.paired(id)?;
        if let Some(decides) = row.decides().filter(|decides| decides.only) {
            return self.check_decider(&row, &settings, decides, model).await;
        }
        let at = now_iso();
        let mut models = row.models.clone();
        let mut list_problem = None;
        // Its decision models are found with its list, and are no chat models of it.
        let deciding = self.list_deciders(&row, &settings).await;
        match self.list_models(&row, &settings).await {
            Ok(listed) => {
                models = listed.models;
                let _mutation = self.lock();
                self.keep_option(&row, MODELS_SEEING, listed.seeing.map(|seeing| json!(seeing).to_string()))?;
            }
            Err(error) => list_problem = Some(self.problem_of(&error)),
        }
        if let Some(deciding) = deciding {
            models.retain(|model| !deciding.contains(model));
            let _mutation = self.lock();
            self.keep_option(&row, DECISIONS_LISTED, Some(json!(deciding).to_string()))?;
        }
        let (_, choice) = self.snapshot();
        let given = text(model, 200);
        let chosen = [&choice.fast, &choice.smart].into_iter().flatten().find(|pick| pick.provider == id);
        let target = Some(given)
            .filter(|model| !model.is_empty())
            .or_else(|| chosen.map(|pick| pick.model.clone()).filter(|model| !model.is_empty()))
            .or_else(|| named_model(&ProviderRow { models: models.clone(), ..row.clone() }, ModelProfile::Fast))
            .or_else(|| models.first().cloned().filter(|model| !model.is_empty()));
        let Some(target) = target else {
            let problem = list_problem.unwrap_or_else(|| crate::tr!(services::service_did_not_name));
            return self.save_check(
                &row,
                &models,
                ProviderCheck { at, ok: false, model: None, first_word_ms: None, tools: None, problem: Some(problem) },
            );
        };
        let client = build(&settings);
        let full = model_for(&row.preset, &row.options, &target);
        let mut first_word_ms = None;
        let mut answered = Ok(());
        // A «too many requests» right at the check is asked again once, a moment later: a fresh key's first minute
        // may allow only a few requests. A refusal for money or a wrong key is not (it would only repeat).
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(CHECK_BUSY_PAUSE).await;
            }
            let started = Instant::now();
            let words = LlmRequest {
                system: "Отвечай одним словом.".into(),
                messages: vec![LlmMessage::User("Скажи «да».".into())],
                model: Some(full.clone()),
                ..LlmRequest::default()
            };
            let cancel = CancellationToken::new();
            answered = drain(client.stream(words, cancel.clone()), cancel, |event| {
                if matches!(event, LlmEvent::Text(_)) && first_word_ms.is_none() {
                    first_word_ms = Some(started.elapsed().as_millis() as u64);
                }
            })
            .await;
            match &answered {
                Err(error) if attempt == 0 && refused_as_busy(error) => continue,
                _ => break,
            }
        }
        if let Err(error) = answered {
            // What the service said, for the log: the person sees only the phrase.
            let detail = self.secrets.redact(&check_detail(&error));
            tracing::warn!(target: "brain", "{}: the check of {target} failed: {detail}", row.title);
            let problem = Some(self.problem_of(&error));
            return self.save_check(
                &row,
                &models,
                ProviderCheck { at, ok: false, model: Some(target), first_word_ms: None, tools: None, problem },
            );
        }
        let mut tools = false;
        let probe = LlmRequest {
            system: "Ты проверяешь, работают ли инструменты.".into(),
            messages: vec![LlmMessage::User("Вызови инструмент check_tools.".into())],
            model: Some(full),
            tools: vec![LlmTool {
                name: "check_tools".into(),
                description: "Call this tool to confirm that tools work.".into(),
                parameters: json!({"type": "object", "properties": {}, "additionalProperties": false}),
            }],
            ..LlmRequest::default()
        };
        let cancel = CancellationToken::new();
        if let Err(error) = drain(client.stream(probe, cancel.clone()), cancel, |event| {
            if matches!(event, LlmEvent::Tool(_)) {
                tools = true;
            }
        })
        .await
        {
            tracing::debug!(target: "brain", "{}: no tools: {}", row.title, self.secrets.redact(&error.to_string()));
        }
        self.save_check(
            &row,
            &models,
            ProviderCheck { at, ok: true, model: Some(target), first_word_ms, tools: Some(tools), problem: None },
        )
    }

    // Inside.

    /// The panel's changes one at a time (see `mutation`).
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.mutation.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A helper's row stored without an address (by a build of the helpers before `HELPER_NO_ADDRESS`, or a package
    /// from one) takes the stand-in at the start: a version from before the helpers, taken back to, reads none as
    /// OpenAI's.
    fn fill_no_address(&self) -> Result<(), ApiError> {
        self.db.with(|c| {
            c.execute(
                "UPDATE llm_providers SET base_url = ?2 WHERE preset = ?1 AND (base_url IS NULL OR trim(base_url) = '')",
                params![HELPER_PRESET, HELPER_NO_ADDRESS],
            )
        })?;
        Ok(())
    }

    /// The stored rows and choice, in place of the ones held. One that cannot be read leaves the held ones as they
    /// are and is the caller's error (a 500), never an empty list: the dialog would quietly fall back to .env.
    /// Callers hold `mutation` (the constructor need not), so reloads never overtake one another.
    fn reload(&self) -> Result<(), ApiError> {
        let rows = self.load_rows()?;
        let choice = self.settings.peek(&BRAIN)?.unwrap_or_default();
        let mut state = self.state.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        *state = State { rows, choice };
        Ok(())
    }

    fn load_rows(&self) -> rusqlite::Result<Vec<ProviderRow>> {
        type Raw = (String, String, String, String, Option<String>, String, String, Option<String>, String, String);
        let raw: Vec<Raw> = self.db.with(|c| {
            let mut statement = c.prepare(
                "SELECT id, preset, kind, title, base_url, options, models, last_check, created_at, updated_at
                 FROM llm_providers ORDER BY rowid",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                ))
            })?;
            rows.collect()
        })?;
        Ok(raw
            .into_iter()
            .filter_map(|(id, preset, kind, title, base_url, options, models, last_check, created_at, updated_at)| {
                let Some(kind) = ProviderKind::parse(&kind) else {
                    tracing::warn!(target: "brain", "provider {id}: unknown kind {kind}, skipped");
                    return None;
                };
                // The stand-in for no address (`HELPER_NO_ADDRESS`) is none here.
                let base_url = base_url.filter(|url| !(preset == HELPER_PRESET && no_address(url)));
                Some(ProviderRow {
                    id,
                    preset,
                    kind,
                    title,
                    base_url,
                    options: serde_json::from_str(&options).unwrap_or_default(),
                    models: serde_json::from_str(&models).unwrap_or_default(),
                    last_check: last_check.and_then(|check| serde_json::from_str(&check).ok()),
                    created_at,
                    updated_at,
                })
            })
            .collect())
    }

    /// Every id the table holds, a row of a kind this version does not know too: what a new provider must not take.
    fn ids(&self) -> rusqlite::Result<Vec<String>> {
        self.db.with(|c| {
            let mut statement = c.prepare("SELECT id FROM llm_providers")?;
            let ids = statement.query_map([], |row| row.get(0))?;
            ids.collect()
        })
    }

    /// The row as stored now (not as held).
    fn stored_row(&self, id: &str) -> rusqlite::Result<Option<ProviderRow>> {
        Ok(self.load_rows()?.into_iter().find(|row| row.id == id))
    }

    /// A provider's row and its settings with its key, read together under `mutation`: they belong to one provider. A
    /// helper's row is asked only as its helper may be: not once it is gone, nor past the regulator.
    fn paired(&self, id: &str) -> Result<(ProviderRow, LlmSettings), ApiError> {
        let seen = self.seen();
        let _mutation = self.lock();
        let row = self.stored_row(id)?.ok_or_else(missing)?;
        if let Some(helper) = row.helper().filter(|_| seen.known) {
            match seen.helper(helper) {
                None => {
                    return Err(ApiError::conflict(crate::tr!(placement::name_is_offline, name = row.helper_name())));
                }
                Some(helper) if !seen.lets(helper.reach) => {
                    return Err(ApiError::conflict(crate::tr!(placement::what_may_leave)));
                }
                Some(_) => {}
            }
        }
        let settings = self.settings_of(&row, &seen);
        Ok((row, settings))
    }

    fn snapshot(&self) -> (Vec<ProviderRow>, Brain) {
        let state = self.state.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        (state.rows.clone(), state.choice.clone())
    }

    fn effort_of(&self, choice: &Brain) -> String {
        choice.effort.clone().unwrap_or_else(|| self.config.effort.clone())
    }

    fn effort(&self) -> String {
        self.effort_of(&self.snapshot().1)
    }

    fn picked<'a>(
        rows: &'a [ProviderRow],
        choice: &'a Brain,
        profile: ModelProfile,
    ) -> Option<(&'a ProviderRow, &'a BrainPick)> {
        let fast = choice.fast.as_ref()?;
        let pick = match profile {
            ModelProfile::Smart => choice.smart.as_ref().unwrap_or(fast),
            ModelProfile::Fast => fast,
        };
        rows.iter().find(|row| row.id == pick.provider).map(|row| (row, pick))
    }

    fn row(&self, id: &str) -> Result<ProviderRow, ApiError> {
        let (rows, _) = self.snapshot();
        rows.into_iter().find(|row| row.id == id).ok_or_else(missing)
    }

    fn provider_view(&self, row: &ProviderRow, seen: &Seen) -> ProviderView {
        let preset = preset_of(&row.preset);
        let cloud = cloud_now(row, seen);
        let helper = match row.helper() {
            Some(id) => Some(match seen.helper(id) {
                Some(helper) => ProviderHelper {
                    id: id.to_string(),
                    name: helper.name.clone(),
                    kind: helper.kind,
                    state: helper.state,
                    builtin: false,
                },
                None => ProviderHelper {
                    id: id.to_string(),
                    name: row.helper_name().to_string(),
                    kind: if row.stored_reach() == Reach::Home { HelperKind::Home } else { HelperKind::Own },
                    state: HelperState::Off,
                    builtin: false,
                },
            }),
            None => seen.named(&row.id).map(|helper| ProviderHelper {
                id: helper.id.clone(),
                name: helper.name.clone(),
                kind: helper.kind,
                state: helper.state,
                builtin: helper.builtin,
            }),
        };
        ProviderView {
            id: row.id.clone(),
            preset: row.preset.clone(),
            kind: row.kind,
            title: title_of(row, seen),
            base_url: row.base_url.clone(),
            // The cloud hub's last answer is shown as shares (`subscription`), never as it is kept; which models see is
            // told of each model.
            options: row
                .options
                .iter()
                .filter(|(name, _)| name.as_str() != MODELS_SEEING && !name.starts_with(ACCOUNT_PREFIX))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            key: self.secrets.mask(&key_of(&row.id)),
            key_stays: self.key_stays(&row.id),
            needs_key: preset.is_some_and(|preset| preset.needs_key),
            editable_url: preset.is_none_or(|preset| preset.editable_url),
            models: row.models.clone(),
            suggested: named_model(row, ModelProfile::Fast)
                .map(|fast| AdvisedModels { fast, smart: named_model(row, ModelProfile::Smart) }),
            decision_models: row.decision_models(),
            decision_added: row.kept_list(DECISIONS_ADDED),
            check: row.last_check.clone(),
            cloud,
            local: !cloud,
            brand: preset.and_then(|preset| preset.brand),
            account: self.access_of(row).map(|access| access.account()),
            access: self.service_access(row),
            limit: self.limit_cell(row).and_then(|cell| cell.view()),
            quota: self.limit_cell(row).and_then(|cell| cell.quota()),
            subscription: self.subscription_of(&row.id, chrono::Utc::now()),
            use_limits: self.limit_cell(row).map(|cell| cell.use_limits()).unwrap_or_default(),
            helper,
            first_word_default_s: self.first_word_default_ms(row).div_ceil(1000),
        }
    }

    /// The limits of a provider (docs/plans/provider-limits.md): one per provider, made when first needed. A helper's
    /// row and a model server of this computer have none: no service counts what they spend.
    fn limit_cell(&self, row: &ProviderRow) -> Option<ProviderCell> {
        let preset = preset_of(&row.preset);
        if row.preset == HELPER_PRESET || preset.is_some_and(|preset| preset.local) {
            return None;
        }
        let mut limits = self.limits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, cell)) = limits.get(&row.id).filter(|(created_at, _)| *created_at == row.created_at) {
            return Some(cell.clone());
        }
        // The service's own name in the words («Дневной лимит DuoWave»); a custom one's as the person named it.
        let title = match preset {
            Some(preset) if !preset.id.starts_with("custom") && !preset.title.is_empty() => preset.title,
            _ => row.title.as_str(),
        };
        let cell = ProviderCell::new(title, preset.map(|preset| preset.errors).unwrap_or_default());
        // DuoWave's answers tell the pockets of the account, and its refusals hold a use: both go to the board.
        if cell.words() == ErrorWords::DuoWave {
            cell.set_board(Some(self.board.clone()));
        }
        limits.insert(row.id.clone(), (row.created_at.clone(), cell.clone()));
        Some(cell)
    }

    /// What DuoWave's gateway says is spent, asked while the panel looks (`GET /v1/quota`, docs: quota-headers.md):
    /// not more than once a minute, and not while the answers' headers are fresh. In the background: the card shows
    /// it on its next read. Without a runtime (a check) nothing is asked.
    fn refresh_quotas(&self, rows: &[ProviderRow]) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let now = chrono::Utc::now();
        let duowave =
            |row: &&ProviderRow| preset_of(&row.preset).is_some_and(|preset| preset.errors == ErrorWords::DuoWave);
        for row in rows.iter().filter(duowave) {
            let Some(cell) = self.limit_cell(row).filter(|cell| cell.take_quota_turn(now)) else { continue };
            let Ok((_, settings)) = self.paired(&row.id) else { continue };
            handle.spawn(async move { read_quota(&settings, &cell).await });
        }
    }

    /// A pick's limits: a row's; the .env model has none.
    fn cell_of_pick(&self, pick: &Pick) -> Option<ProviderCell> {
        match &pick.at {
            Where::Row(row) => self.limit_cell(row),
            Where::Env(_) => None,
        }
    }

    /// The access its service told, with its last refusal; None while it told nothing and refused nothing.
    fn service_access(&self, row: &ProviderRow) -> Option<ServiceAccess> {
        let problem =
            self.limit_cell(row).filter(|cell| cell.words() == ErrorWords::DuoWave).and_then(|cell| cell.problem());
        // The account says the plan as it is now: a change of plan shows without signing in again.
        if let Some(account) = self.account_of(&row.id) {
            let open = account.plan.state.served() || account.covers(crate::core::account::Use::Talk);
            let over = account.plan.state == crate::core::account::PlanState::Ended && !open;
            return Some(ServiceAccess {
                active: open,
                tier: account.plan.tier.clone(),
                plan: account.plan.title.clone(),
                ends_at: account.plan.ends_at.map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
                problem: problem.or(over.then_some(AccessProblem::Ended)),
            });
        }
        let active = row.options.get(ACCESS_ACTIVE).map(|active| active == "true");
        if active.is_none() && problem.is_none() {
            return None;
        }
        Some(ServiceAccess {
            active: active.unwrap_or(true),
            tier: row.options.get(ACCESS_TIER).cloned(),
            plan: row.options.get(ACCESS_PLAN).cloned(),
            ends_at: row.options.get(ACCESS_ENDS).cloned(),
            problem,
        })
    }

    /// The access of a provider signed in with tokens (ChatGPT's plan): one per provider, made when first needed.
    fn access_of(&self, row: &ProviderRow) -> Option<Arc<TokenAccess>> {
        let preset = preset_of(&row.preset)?;
        let sign_in = preset.sign_in.as_ref()?;
        let Flow::Tokens(flow) = sign_in.flow else { return None };
        let mut accesses = self.accesses.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, access)) = accesses.get(&row.id).filter(|(created_at, _)| *created_at == row.created_at) {
            return Some(access.clone());
        }
        let access = Arc::new(TokenAccess::new(self.secrets.clone(), &record_id(&row.id), flow, sign_in.with));
        accesses.insert(row.id.clone(), (row.created_at.clone(), access.clone()));
        Some(access)
    }

    /// A helper's row asks where its helper's model is now, with what its helper takes now (a plain entry's key, a
    /// linked entry's bridge token); a helper no longer listed is asked nowhere. Other rows: as stored.
    fn settings_of(&self, row: &ProviderRow, seen: &Seen) -> LlmSettings {
        let preset = preset_of(&row.preset);
        let (base_url, api_key) = match row.helper().filter(|_| seen.known) {
            Some(id) => match seen.helper(id) {
                Some(helper) => (Some(helper.base_url.clone()), helper.key.clone()),
                None => (None, None),
            },
            None => (
                row.base_url
                    .clone()
                    .or_else(|| preset.and_then(|preset| preset.base_url).map(str::to_string))
                    // A developer's cloud hub stands in DuoWave's place (core/account.rs); any other address stays.
                    .map(|base| crate::core::account::own_address(&base)),
                self.secrets.get(&key_of(&row.id)),
            ),
        };
        // A helper's row with no address now is asked nowhere: at the stand-in, a closed port here — never at OpenAI's,
        // where an empty address sends a question.
        let base_url = base_url.or_else(|| (row.preset == HELPER_PRESET).then(|| HELPER_NO_ADDRESS.to_string()));
        LlmSettings {
            provider: row.kind.provider(),
            model: String::new(),
            models: ModelPair { fast: String::new(), smart: String::new() },
            tokens_field: tokens_field_for(base_url.as_deref().unwrap_or(OPENAI_BASE_URL)),
            reasoning_effort: preset.is_some_and(|preset| preset.reasoning_effort),
            base_url,
            api_key,
            max_tokens: self.config.max_tokens,
            effort: self.effort(),
            explicit: true,
            headers: headers_for(&row.preset, &row.options),
            access: self.access_of(row).map(|access| Access(access)),
            api: preset.map(|preset| preset.api).unwrap_or_default(),
            limits: self.limit_cell(row),
        }
    }

    /// A provider's model as one answer's slot, without a backup. The caller holds `mutation`.
    fn slot_of_row(&self, row: &ProviderRow, model: &str, seen: &Seen) -> ModelSlot {
        ModelSlot {
            client: self.client_of(row, seen),
            model: model_for(&row.preset, &row.options, model),
            provider: row.id.clone(),
            kind: row.kind.provider(),
            title: title_of(row, seen),
            cloud: cloud_now(row, seen),
            backup: None,
            first_word_ms: Some(self.first_word_ms(row)),
            pictures: sees_on_row(row, model),
        }
    }

    /// How long a round waits for this provider's first phrase: its card's wait, else its default.
    fn first_word_ms(&self, row: &ProviderRow) -> u64 {
        row.options
            .get(FIRST_WORD)
            .and_then(|seconds| seconds.parse::<u64>().ok())
            .filter(|seconds| (1..=FIRST_WORD_MAX_S).contains(seconds))
            .map(|seconds| seconds * 1000)
            .unwrap_or_else(|| self.first_word_default_ms(row))
    }

    /// The wait of a provider whose card sets none: its preset's (never shorter than LLM_TIMEOUT_MS), else
    /// LLM_TIMEOUT_MS.
    fn first_word_default_ms(&self, row: &ProviderRow) -> u64 {
        let general = self.config.timeout_ms;
        preset_of(&row.preset).and_then(|preset| preset.first_word_ms).map_or(general, |ms| ms.max(general))
    }

    /// The provider's client, rebuilt when the row (or the provider under its id), its key or the thinking depth
    /// changed — a helper's row's also when its helper's address or key did. The caller holds `mutation`: the row and
    /// the key it reads belong to one provider.
    fn client_of(&self, row: &ProviderRow, seen: &Seen) -> Arc<dyn LlmClient> {
        let stamp = self.stamp_of(row, seen);
        let mut clients = self.clients.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(built) = clients.get(&row.id).filter(|built| built.stamp == stamp) {
            return built.client.clone();
        }
        let client = build(&self.settings_of(row, seen));
        clients.insert(row.id.clone(), Built { stamp, client: client.clone() });
        client
    }

    /// What a provider's client was built for: the row (or the provider under its id), its key, the thinking depth,
    /// and for a helper's row its helper's address and key. A client is rebuilt when it changes.
    fn stamp_of(&self, row: &ProviderRow, seen: &Seen) -> String {
        let reached = match row.helper().and_then(|id| seen.helper(id)) {
            Some(helper) => format!("|{}|{}", helper.base_url, helper.key.as_deref().unwrap_or_default()),
            None => String::new(),
        };
        format!(
            "{}|{}|{}|{}{reached}",
            row.created_at,
            row.updated_at,
            self.secrets.mask(&key_of(&row.id)).hint.unwrap_or_default(),
            self.effort()
        )
    }

    fn status_of(&self, rows: &[ProviderRow], choice: &Brain) -> BrainStatus {
        let Some(fast) = Self::picked(rows, choice, ModelProfile::Fast) else { return self.env.status() };
        let smart = Self::picked(rows, choice, ModelProfile::Smart).unwrap_or(fast);
        let profile = |(row, pick): (&ProviderRow, &BrainPick)| BrainProfile {
            provider: row.id.clone(),
            kind: row.kind.provider(),
            title: title_of(row, &Seen::default()),
            model: pick.model.clone(),
            cloud: cloud_of_row(row),
        };
        let claude = fast.0.kind == ProviderKind::Anthropic || smart.0.kind == ProviderKind::Anthropic;
        BrainStatus {
            provider: fast.0.kind.provider(),
            models: BrainModels { fast: fast.1.model.clone(), smart: smart.1.model.clone() },
            effort: claude.then(|| self.effort_of(choice)),
            cloud: cloud_of_row(fast.0),
            profiles: BrainProfiles { fast: Some(profile(fast)), smart: Some(profile(smart)) },
            source: BrainOrigin::Panel,
        }
    }

    /// The service's chat models, asked with the settings `paired` read for this row, and which of them see.
    async fn list_models(&self, row: &ProviderRow, settings: &LlmSettings) -> anyhow::Result<Listed> {
        let preset = preset_of(&row.preset);
        // A provider of decision models only has no chat model to list.
        if row.decides().is_some_and(|decides| decides.only) {
            return Ok(Listed::default());
        }
        let base = settings.base_url.as_deref().unwrap_or("").trim_end_matches('/').to_string();
        let mut headers = HeaderMap::new();
        // The key, or the fresh token of a sign-in (renewed first when it is about to run out).
        let bearer = bearer_of(settings).await?;
        let url = if row.kind == ProviderKind::Anthropic {
            let Some(key) = bearer.as_deref() else { bail!("no API key") };
            let mut value = HeaderValue::from_str(key).map_err(|_| anyhow!("the API key is not a header value"))?;
            value.set_sensitive(true);
            headers.insert("x-api-key", value);
            headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
            format!("{base}/v1/models?limit=100")
        } else {
            if let Some(key) = bearer.as_deref() {
                let mut value = HeaderValue::from_str(&format!("Bearer {key}"))
                    .map_err(|_| anyhow!("the API key is not a header value"))?;
                value.set_sensitive(true);
                headers.insert(AUTHORIZATION, value);
            }
            format!("{base}/models")
        };
        for (name, value) in &settings.headers {
            let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| anyhow!("not a header name: {name}"))?;
            headers.insert(name, HeaderValue::from_str(value).map_err(|_| anyhow!("not a header value: {value}"))?);
        }
        let failed = |error: reqwest::Error| {
            if error.is_timeout() {
                anyhow!("timeout: {url} did not answer in {} s", CHECK_TIMEOUT.as_secs())
            } else {
                anyhow!("cannot reach {url}: {}", describe(&error))
            }
        };
        let response = client().get(&url).headers(headers).timeout(CHECK_TIMEOUT).send().await.map_err(failed)?;
        let status = response.status();
        if !status.is_success() {
            // A service without a list (YandexGPT) still has its suggested models.
            if let (404, Some(preset)) = (status.as_u16(), preset.filter(|preset| preset.suggested.is_some())) {
                return Ok(Listed { models: suggested_of(preset), seeing: None });
            }
            let body = response.text().await.unwrap_or_default();
            bail!("HTTP {}: {}", status.as_u16(), head(&body, 200));
        }
        let body = response.bytes().await.map_err(failed)?;
        let body: Value =
            serde_json::from_slice(&body).map_err(|error| anyhow!("the list of models is not JSON: {error}"))?;
        // DuoWave's list also says how long an answer each model gives (its plan's ceiling): requests ask no more.
        if let Some(cell) = settings.limits.as_ref().filter(|cell| cell.words() == ErrorWords::DuoWave) {
            cell.caps_read(crate::dialog::llm::limits::output_caps_of(&body), chrono::Utc::now());
        }
        let listed: Vec<String> = match (body.get("data"), body.get("models")) {
            (Some(Value::Array(models)), _) => {
                models.iter().filter_map(|model| model.get("id").and_then(Value::as_str).map(str::to_string)).collect()
            }
            // ChatGPT's plan lists `models` by `slug`, the ones to show with `visibility: "list"`.
            (_, Some(Value::Array(models))) => models
                .iter()
                .filter(|model| model.get("visibility").and_then(Value::as_str).is_none_or(|seen| seen == "list"))
                .filter_map(|model| model.get("slug").or_else(|| model.get("id")).and_then(Value::as_str))
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        let mut chat: Vec<String> = if row.kind == ProviderKind::Anthropic {
            listed
        } else {
            listed.into_iter().filter(|id| !NOT_CHAT.is_match(id)).collect()
        };
        if chat.is_empty() {
            let models = preset.filter(|preset| preset.suggested.is_some()).map(suggested_of).unwrap_or_default();
            return Ok(Listed { models, seeing: None });
        }
        chat.sort_by(|a, b| locale_cmp(a, b));
        chat.dedup();
        let entries = [body.get("data"), body.get("models")].into_iter().flatten().find_map(Value::as_array);
        let seeing = match own_list_of(&row.preset, &base) {
            // Ollama and LM Studio say it in a list of their own, beside the one in OpenAI's format.
            Some(url) => sight::seeing_in(row.kind.provider(), &chat, &own_list(&url, bearer.as_deref()).await),
            None => sight::seeing_in(row.kind.provider(), &chat, entries.map_or(&[], Vec::as_slice)),
        };
        Ok(Listed { models: chat, seeing })
    }

    /// The check on the card of the provider that was checked; one that took its id since keeps its own card.
    fn save_check(
        &self,
        row: &ProviderRow,
        models: &[String],
        result: ProviderCheck,
    ) -> Result<ProviderCheck, ApiError> {
        let _mutation = self.lock();
        self.db.with(|c| {
            c.execute(
                "UPDATE llm_providers SET models = ?3, last_check = ?4 WHERE id = ?1 AND created_at = ?2",
                params![
                    row.id,
                    row.created_at,
                    json!(models).to_string(),
                    serde_json::to_string(&result).unwrap_or_default()
                ],
            )
        })?;
        self.reload()?;
        Ok(result)
    }

    /// A failure as the owner reads it on the card.
    fn problem_of(&self, error: &anyhow::Error) -> String {
        // The plan's limit, a sign-in to renew: the same words the station says.
        if let Some(failure) = error.downcast_ref::<SpokenFailure>() {
            return failure.phrase.clone();
        }
        let message = self.secrets.redact(&error.to_string());
        if let Some(words) = known_problem(&message) {
            return words;
        }
        if TIMED_OUT.is_match(&message) {
            return crate::tr!(services::no_answer_in_seconds_seconds, seconds = CHECK_TIMEOUT.as_secs());
        }
        crate::tr!(services::error_message, message = head(&message, 200))
    }
}

/// A model's failure of a known kind in words for people, read from its message: on the provider's card and in the
/// chat, under the phrase it left without an answer. None: the message itself says the most.
pub fn known_problem(message: &str) -> Option<String> {
    if NO_KEY.is_match(message) {
        return Some(crate::tr!(services::no_key));
    }
    if KEY_REFUSED.is_match(message) {
        return Some(crate::tr!(services::key_was_not));
    }
    if NOT_FOUND.is_match(message) {
        return Some(crate::tr!(services::model_or_address));
    }
    if REFUSED.is_match(message) {
        return Some(crate::tr!(services::service_refused_limit));
    }
    UNREACHABLE.is_match(message).then(|| crate::tr!(services::address_does_not_respond))
}

/// A model's failure over its key, told with whose key it is: in the chat and aloud nothing else says it, and «Ключ не
/// принят» under a request to an app read as the app's own (28.12). Any other failure, and one that has its words
/// already, stays as it is. The error itself is kept for the journal.
pub fn whose_key(error: anyhow::Error, name: &str) -> anyhow::Error {
    if error.downcast_ref::<SpokenFailure>().is_some() {
        return error;
    }
    let detail = format!("{error:#}");
    let phrase = if NO_KEY.is_match(&detail) {
        crate::tr!(services::name_has_no_key, name = name)
    } else if KEY_ITSELF.is_match(&detail) {
        crate::tr!(services::name_refused_key, name = name)
    } else {
        return error;
    };
    anyhow::Error::new(SpokenFailure { phrase, detail, held: None })
}

fn missing() -> ApiError {
    ApiError::not_found(crate::tr!(services::there_is_no_such_provider))
}

/// A helper's row is the gateway's own: it changes with the helper.
fn helpers_own() -> ApiError {
    ApiError::conflict(crate::tr!(services::turbo_s_model_changes))
}

/// A provider as the one a sign-in's key is for.
fn target_of(row: &ProviderRow) -> Target {
    Target::Provider { id: row.id.clone(), created_at: row.created_at.clone() }
}

/// The token sign-in of a preset (ChatGPT's plan), if its access is one.
fn token_flow(preset: &str) -> Option<&'static tokens::TokenFlow> {
    match preset_of(preset)?.sign_in.as_ref()?.flow {
        Flow::Tokens(flow) => Some(flow),
        Flow::KeyExchange { .. } | Flow::RelayKey { .. } => None,
    }
}

/// A provider's client; a panel provider is anthropic or openai, so there always is one.
fn build(settings: &LlmSettings) -> Arc<dyn LlmClient> {
    create_llm(settings).unwrap_or_else(|| Arc::new(crate::dialog::llm::echo::EchoLlm))
}

/// The preset's id, or with the first free number: `ollama`, `ollama-2`, …
fn new_id(taken: &[String], base: &str) -> String {
    let taken = |id: &str| taken.iter().any(|known| known == id);
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).unwrap_or_else(|| base.to_string())
}

/// A row's questions leave the house: Claude always, a helper's model when its helper is not at home (the link's local
/// bridge would look like home), others unless their address is at home.
fn cloud_of_row(row: &ProviderRow) -> bool {
    if row.kind == ProviderKind::Anthropic {
        return true;
    }
    if row.helper().is_some() {
        return row.stored_reach() != Reach::Home;
    }
    row.base_url.as_deref().is_none_or(|url| !is_local_url(Some(url)))
}

/// A row's questions leave the house now: a helper's row by the road its helper is asked by now (a computer at home
/// reached through its tunnel for a while goes out), any other as stored (`cloud_of_row`).
fn cloud_now(row: &ProviderRow, seen: &Seen) -> bool {
    match row.helper().and_then(|id| seen.helper(id)) {
        Some(helper) => helper.reach != Reach::Home,
        None => cloud_of_row(row),
    }
}

/// A row's title for people: a helper's row's names its helper as it is called now — or as it was, once gone.
fn title_of(row: &ProviderRow, seen: &Seen) -> String {
    match row.helper() {
        Some(id) => {
            let name = seen.helper(id).map(|helper| helper.name.as_str()).unwrap_or(row.helper_name());
            crate::tr!(services::model_name, name = name)
        }
        None => row.title.clone(),
    }
}

/// The address: the preset's own, or the given one when the preset lets it change.
fn address(preset: &ProviderPreset, value: Option<&Value>) -> Result<Option<String>, ApiError> {
    if !preset.editable_url {
        return Ok(preset.base_url.map(str::to_string));
    }
    let given = text(value, 300);
    let url = if given.is_empty() { preset.base_url.unwrap_or("").to_string() } else { given };
    if url.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(services::enter_service_address)));
    }
    match url::Url::parse(&url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => Ok(Some(url.trim_end_matches('/').to_string())),
        _ => Err(ApiError::bad_request(crate::tr!(services::address_must_start))),
    }
}

/// The card's wait for the first phrase (`options.firstWordS`): not named — None (unchanged); empty — Some(None) (the
/// default); whole seconds from 1 to FIRST_WORD_MAX_S, as a number or as text.
fn first_word(options: Option<&Value>) -> Result<Option<Option<String>>, ApiError> {
    let Some(value) = options.and_then(Value::as_object).and_then(|options| options.get(FIRST_WORD)) else {
        return Ok(None);
    };
    let given = match value {
        Value::Null => String::new(),
        Value::Number(number) => number.to_string(),
        other => text(Some(other), 10),
    };
    if given.is_empty() {
        return Ok(Some(None));
    }
    match given.parse::<u64>() {
        Ok(seconds) if (1..=FIRST_WORD_MAX_S).contains(&seconds) => Ok(Some(Some(seconds.to_string()))),
        _ => Err(ApiError::bad_request(crate::tr!(services::wait_for_first, max = FIRST_WORD_MAX_S))),
    }
}

fn fields(preset: &ProviderPreset, value: Option<&Value>) -> BTreeMap<String, String> {
    let given = value.and_then(Value::as_object);
    preset
        .fields
        .iter()
        .filter_map(|field| {
            let entry = text(given.and_then(|given| given.get(field.id)), 200);
            (!entry.is_empty()).then(|| (field.id.to_string(), entry))
        })
        .collect()
}

// Who answers (docs/plans/home-and-helpers.md, block 1, stage 4).

/// Where a pick's model is.
#[derive(Clone)]
enum Where<'a> {
    Row(&'a ProviderRow),
    /// The .env model: its slot for the profile.
    Env(Box<ModelSlot>),
}

/// The helper whose model a pick is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Whose {
    /// Its entry's id; `self` for a model server of this computer (stage 6).
    id: String,
    name: String,
    builtin: bool,
    /// On the line, its model not ready (its model server closed there): the model is silent, not the helper away.
    silent: bool,
}

impl Whose {
    fn of(helper: &ModelHelper) -> Whose {
        let silent = !helper.builtin && !helper.up && helper.state == HelperState::Up;
        Whose { id: helper.id.clone(), name: helper.name.clone(), builtin: helper.builtin, silent }
    }
}

/// A pick as it may be asked now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judged {
    /// The regulator lets its reach out, and it is no helper's model or its helper is on the line.
    Open,
    /// A helper's model whose helper is not on the line, or no longer gives it.
    Away,
    /// The regulator «Что может уходить из дома» keeps its reach in.
    Shut,
    /// Its provider's limit ran out: paused until its probe is due (docs/plans/provider-limits.md).
    Limited,
}

/// One pick — the profile's chosen model, the backup, the next helper's model — as the resolver judges it.
#[derive(Clone)]
struct Pick<'a> {
    at: Where<'a>,
    /// The row's id, or `env`.
    provider: String,
    model: String,
    reach: Reach,
    whose: Option<Whose>,
    judged: Judged,
}

/// What answers when the chosen model, which may be asked, gives no answer.
enum Behind<'a> {
    Nothing,
    Model(Pick<'a>),
    /// The words: nothing else may be asked.
    Words(String),
}

/// Why the chosen model does not answer.
enum Why {
    Away(Whose),
    Shut,
    /// Its provider's limit, with the words for it: the limit of the use the call is counted as.
    Limited(ProviderCell, Use),
}

impl Why {
    /// For «Где сейчас».
    fn text(&self) -> String {
        match self {
            Why::Away(whose) if whose.builtin => crate::core::tx(BUILTIN_AWAY),
            Why::Away(whose) if whose.silent => crate::tr!(services::name_model_is, name = whose.name),
            Why::Away(whose) => crate::tr!(placement::name_is_offline, name = whose.name),
            Why::Shut => crate::core::tx(CLOUDS_SHUT),
            Why::Limited(cell, usage) => cell.phrase_for(*usage).unwrap_or_default(),
        }
    }
}

/// Who answers a profile now.
enum Answer<'a> {
    /// The chosen model, and what stands behind it.
    Chosen(Pick<'a>, Behind<'a>),
    /// Another model in its place, at once: the backup, or the next helper with a model.
    Instead(Pick<'a>, Why),
    /// None may be asked: the words say why.
    Words(String),
}

fn judged(seen: &Seen, reach: Reach, up: bool) -> Judged {
    if !seen.lets(reach) {
        Judged::Shut
    } else if !up {
        Judged::Away
    } else {
        Judged::Open
    }
}

/// A row's model as a pick: a helper's row by its helper (gone from the list — away, under its stored name and reach),
/// a model server of this computer by its model helper (stage 6), any other by its address. Without the helpers known
/// every row is open, as before them.
fn judge_row<'a>(row: &'a ProviderRow, model: &str, seen: &Seen) -> Pick<'a> {
    let by_address = || (None, true, if cloud_of_row(row) { Reach::Foreign } else { Reach::Home });
    let (whose, up, reach) = match (seen.known, row.helper()) {
        (false, _) => by_address(),
        (true, Some(id)) => match seen.helper(id) {
            Some(helper) => (Some(Whose::of(helper)), helper.up, helper.reach),
            None => {
                let gone =
                    Whose { id: id.to_string(), name: row.helper_name().to_string(), builtin: false, silent: false };
                (Some(gone), false, row.stored_reach())
            }
        },
        (true, None) => match seen.named(&row.id) {
            Some(helper) => (Some(Whose::of(helper)), helper.up, helper.reach),
            None => by_address(),
        },
    };
    Pick {
        at: Where::Row(row),
        provider: row.id.clone(),
        model: model.to_string(),
        reach,
        whose,
        judged: match judged(seen, reach, up) {
            Judged::Open if seen.limited.contains(&row.id) => Judged::Limited,
            judged => judged,
        },
    }
}

/// The .env model as a pick: by its address, never a helper's.
fn judge_env<'a>(slot: ModelSlot, seen: &Seen) -> Pick<'a> {
    let reach = if slot.cloud { Reach::Foreign } else { Reach::Home };
    Pick {
        provider: ENV_PROVIDER.into(),
        model: slot.model.clone(),
        reach,
        whose: None,
        judged: judged(seen, reach, true),
        at: Where::Env(Box::new(slot)),
    }
}

/// «The next helper»: a helper with a model, in the household's order (this computer's model servers first, stage 6),
/// on the line and let out, other than the chosen model's own row, whose model is known — the chosen model when its
/// row's list holds it, else the first of its list. One without a known model is passed by, and so is one whose road
/// «Выход в интернет» refuses now (`refused`, by the row's id).
fn next_helper<'a>(
    rows: &'a [ProviderRow],
    seen: &Seen,
    chosen: &Pick,
    refused: &dyn Fn(&str) -> bool,
) -> Option<Pick<'a>> {
    seen.helpers.iter().filter(|helper| helper.up && seen.lets(helper.reach)).find_map(|helper| {
        let row = match &helper.provider {
            Some(id) => rows.iter().find(|row| row.id == *id),
            None => rows.iter().find(|row| row.helper() == Some(helper.id.as_str())),
        }?;
        if row.id == chosen.provider || refused(&row.id) {
            return None;
        }
        let model = row.models.iter().find(|model| **model == chosen.model).or(row.models.first())?;
        Some(judge_row(row, model, seen))
    })
}

/// `GET /v1/quota` of DuoWave's gateway, kept on the provider's cell. A gateway without it (`404`) or any failure
/// leaves the last snapshot as it was.
async fn read_quota(settings: &LlmSettings, cell: &ProviderCell) {
    let base = settings.base_url.as_deref().unwrap_or_default().trim_end_matches('/');
    if base.is_empty() {
        return;
    }
    let url = format!("{base}/quota");
    if crate::dialog::llm::egress_refusal(&url).is_some() {
        return;
    }
    let Ok(Some(key)) = bearer_of(settings).await else { return };
    let sent = client().get(&url).bearer_auth(key).timeout(Duration::from_secs(10)).send().await;
    let response = match sent {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            tracing::debug!(target: "brain", "quota of {}: HTTP {}", cell.title(), response.status().as_u16());
            return;
        }
        Err(error) => {
            tracing::debug!(target: "brain", "quota of {}: {}", cell.title(), describe(&error));
            return;
        }
    };
    let Ok(body) = response.json::<Value>().await else { return };
    if let Some(quota) = crate::dialog::llm::limits::quota_of_body(&body, chrono::Utc::now()) {
        cell.quota_read(quota);
    }
}

/// A slot whose model speaks of a limit (limits.rs `Spoken`): the backup taking over from `cell`'s limit says it once;
/// the chosen model tells the day's 90 %.
fn speaking(slot: ModelSlot, cell: &ProviderCell, backup: bool) -> ModelSlot {
    let backup_title = backup.then(|| slot.title.clone());
    let client: Arc<dyn LlmClient> =
        Arc::new(crate::dialog::llm::limits::Spoken::new(slot.client.clone(), cell.clone(), backup_title));
    ModelSlot { client, ..slot }
}

/// What a service's list of models gave: the chat models, and those of them that see pictures, when it says that.
#[derive(Debug, Default)]
struct Listed {
    models: Vec<String>,
    seeing: Option<Vec<String>>,
}

/// The address of a local server's own list of models, which says what each can: Ollama's `/api/tags`, LM Studio's
/// `/api/v0/models`. `base` is its address in OpenAI's format, `…/v1`.
fn own_list_of(preset: &str, base: &str) -> Option<String> {
    let path = match preset {
        "ollama" => "/api/tags",
        "lmstudio" => "/api/v0/models",
        _ => return None,
    };
    Some(format!("{}{path}", base.trim_end_matches("/v1").trim_end_matches('/')))
}

/// That list, asked now, with the server's key when it has one. A server that does not have it, an older one, says nothing: the names decide.
async fn own_list(url: &str, bearer: Option<&str>) -> Vec<Value> {
    let asked = async {
        let request = client().get(url).timeout(OWN_LIST_TIMEOUT);
        let request = match bearer {
            Some(key) => request.bearer_auth(key),
            None => request,
        };
        let response = request.send().await?.error_for_status()?;
        response.json::<Value>().await
    };
    match asked.await {
        Ok(body) => {
            let entries = [body.get("models"), body.get("data")].into_iter().flatten().find_map(Value::as_array);
            entries.cloned().unwrap_or_default()
        }
        Err(error) => {
            tracing::debug!(target: "brain", "{url}: which models see is not known: {}", describe(&error));
            Vec::new()
        }
    }
}

/// Whether a provider's model sees pictures (dialog/llm/sight.rs): what its service said of its models (DuoWave's
/// `capabilities.vision` at the sign-in, another's list of models), else the model's name. DuoWave's models before it
/// said so are taken as blind.
fn sees_on_row(row: &ProviderRow, model: &str) -> bool {
    if let Some(seeing) = row.options.get(DEFAULTS_SEEING) {
        let seeing: Vec<String> = serde_json::from_str(seeing).unwrap_or_default();
        return seeing.iter().any(|seeing| seeing == model);
    }
    if row.options.contains_key(MODELS_SEEING) && row.models.iter().any(|listed| listed == model) {
        return row.kept_list(MODELS_SEEING).iter().any(|seeing| seeing == model);
    }
    row.preset != super::presets::DUOWAVE_PRESET && sight::sees_by_name(row.kind.provider(), model)
}

/// The words as a model: none may be asked, and they say why at once.
fn words_slot(phrase: String) -> ModelSlot {
    ModelSlot {
        client: Arc::new(Unreachable::new(phrase)),
        model: String::new(),
        provider: WORDS_PROVIDER.into(),
        kind: DialogProvider::None,
        title: crate::tr!(services::no_model_online),
        cloud: false,
        backup: None,
        first_word_ms: None,
        pictures: false,
    }
}

/// W1 — the chosen helper's model is away and there is no backup.
fn away_without_backup(whose: &Whose) -> String {
    if whose.builtin {
        return crate::tr!(services::model_on_this);
    }
    if whose.silent {
        return crate::tr!(services::name_model_is_not, name = whose.name);
    }
    crate::tr!(services::name_is_offline, name = whose.name)
}

/// W2 — the chosen helper's model is away and the regulator keeps the backup in.
fn away_with_backup_shut(whose: &Whose) -> String {
    if whose.builtin {
        return crate::tr!(services::model_on_this_computer);
    }
    if whose.silent {
        return crate::tr!(services::name_model_is_not_answering, name = whose.name);
    }
    crate::tr!(services::name_is_offline_and, name = whose.name)
}

/// W2 of «Выход в интернет» — the chosen helper's model is away, and the backup goes through a VPN that does not
/// answer now (src/egress), or waits for one: it would only say so.
fn away_with_backup_refused(whose: &Whose) -> String {
    if whose.builtin {
        return crate::tr!(services::model_on_this_computer_is);
    }
    if whose.silent {
        return crate::tr!(services::name_model_is_not_answering_now, name = whose.name);
    }
    crate::tr!(services::name_is_offline_and_backup, name = whose.name)
}

/// W3 — the chosen helper's model and the backup's helper are both away. Two model servers of this computer (stage 6)
/// are said together; a helper on the line whose model is silent is no helper away.
fn both_away(whose: &Whose, backup: Option<&Whose>) -> String {
    if whose.builtin && backup.is_some_and(|backup| backup.builtin) {
        return crate::tr!(services::neither_main_nor);
    }
    if whose.silent || backup.is_some_and(|backup| backup.silent) {
        return crate::tr!(services::neither_main_nor_backup);
    }
    let named = |whose: &Whose| {
        if whose.builtin {
            crate::tr!(services::model_on_this_computer_2)
        } else {
            whose.name.clone()
        }
    };
    let backup = backup.map(named).unwrap_or_default();
    crate::tr!(services::neither_name_nor, name = named(whose), backup = backup)
}

/// A pick on the same helper as another: a backup there is away whenever that one is. Two model servers of this
/// computer (stage 6) are two: each is looked at by itself, and one stands in for the other.
fn beside(pick: &Pick, other: &Pick) -> bool {
    pick.whose.as_ref().is_some_and(|whose| {
        other.whose.as_ref().is_some_and(|theirs| {
            theirs.id == whose.id && !(whose.builtin && theirs.builtin && pick.provider != other.provider)
        })
    })
}

/// Whether the main model — fast or smart — is a helper's: a helper's row, or a model server of this computer.
fn main_is_helpers(rows: &[ProviderRow], choice: &Brain, seen: &Seen) -> bool {
    [&choice.fast, &choice.smart].into_iter().flatten().any(|pick| {
        rows.iter().any(|row| row.id == pick.provider && (row.helper().is_some() || seen.named(&row.id).is_some()))
    })
}

/// Whether the gateway would set the backup by itself now (default 6): the main model is a helper's, there is no
/// backup, a person did not say «не нужна», and the regulator lets the clouds out.
fn wants_backup(rows: &[ProviderRow], choice: &Brain, seen: &Seen) -> bool {
    seen.known
        && main_is_helpers(rows, choice, seen)
        && choice.backup.is_none()
        && choice.backup_by != Some(BackupBy::Declined)
        && seen.lets(Reach::Foreign)
}

/// The backup the gateway may take: the first cloud by keys in the panel's order, with its key or its sign-in, whose
/// service names a fast model — with its list known, the newest of the first hint's line the list holds
/// (`newest_of_line`); without one, the preset's suggested fast model. Also the clouds with hints whose
/// list is not known yet: theirs is asked for. A cloud «Выход в интернет» refuses now (`refused`, by the row's id) is
/// passed by, its list not asked: it would not answer in the computer's place.
fn candidate<'a>(
    rows: &'a [ProviderRow],
    secrets: &SecretsService,
    refused: &dyn Fn(&str) -> bool,
) -> (Option<(String, String)>, Vec<&'a ProviderRow>) {
    let mut unlisted = Vec::new();
    for row in rows.iter().filter(|row| row.helper().is_none() && cloud_of_row(row) && !refused(&row.id)) {
        let Some(preset) = preset_of(&row.preset).filter(|preset| !preset.fast.is_empty()) else { continue };
        if !secrets.has(&key_of(&row.id)) && !secrets.has(&record_id(&row.id)) {
            continue;
        }
        if row.models.is_empty() {
            if let Some(fast) =
                preset.suggested.as_ref().map(|suggested| suggested.fast).filter(|fast| !fast.is_empty())
            {
                return (Some((row.id.clone(), fast.to_string())), unlisted);
            }
            unlisted.push(row);
            continue;
        }
        let listed = preset.fast.iter().find_map(|hint| newest_of_line(hint, &row.models));
        if let Some(model) = listed {
            return (Some((row.id.clone(), model)), unlisted);
        }
    }
    (None, unlisted)
}

/// A row's model for a profile as its service names it: its own word kept at its sign-in (DuoWave's `defaults`), then
/// the preset's suggestion, the newest of its line its list holds (as it stands while the list is not known yet); for the
/// fast profile also a fast model of the preset, found the same way. None — it names none.
fn named_model(row: &ProviderRow, profile: ModelProfile) -> Option<String> {
    let own_word = match profile {
        ModelProfile::Fast => DEFAULTS_FAST,
        ModelProfile::Smart => DEFAULTS_SMART,
    };
    if let Some(model) = row.options.get(own_word).filter(|model| !model.is_empty()) {
        return Some(model.clone());
    }
    let preset = preset_of(&row.preset)?;
    let listed = |model: &str| match row.models.is_empty() {
        true => Some(model.to_string()),
        false => newest_of_line(model, &row.models),
    };
    let suggested = preset.suggested.as_ref().map(|suggested| match profile {
        ModelProfile::Fast => suggested.fast,
        ModelProfile::Smart => suggested.smart,
    });
    if let Some(model) = suggested.filter(|model| !model.is_empty()).and_then(listed) {
        return Some(model);
    }
    if profile == ModelProfile::Fast {
        return preset.fast.iter().find_map(|hint| newest_of_line(hint, &row.models));
    }
    None
}

/// A model's line and its version in it: `claude-sonnet-5-6` is 5.6 of `claude-sonnet-#`, `gpt-6.1-terra` 6.1 of
/// `gpt-#-terra`. A version is a part of one or two digits (`5`, `6.1`, `v4`): a size (`20b`) and a date (`2512`,
/// `20260401`) belong to the name, so a dated copy or a preview is a line of its own.
fn line_of(model: &str) -> (String, Vec<u32>) {
    let mut line: Vec<&str> = Vec::new();
    let mut version = Vec::new();
    for part in model.strip_prefix("models/").unwrap_or(model).split('-') {
        let numbers: Option<Vec<u32>> = part
            .strip_prefix('v')
            .unwrap_or(part)
            .split('.')
            .map(|number| Some(number).filter(|number| number.len() <= 2).and_then(|number| number.parse().ok()))
            .collect();
        match numbers {
            Some(numbers) => {
                version.extend(numbers);
                if line.last() != Some(&"#") {
                    line.push("#");
                }
            }
            None => line.push(part),
        }
    }
    (line.join("-"), version)
}

/// The newest model of `model`'s line among the ones a service lists, by the id it lists: an advice written here is
/// overtaken by the service's next version of the same line, and an account not given it yet gets the one before.
fn newest_of_line(model: &str, listed: &[String]) -> Option<String> {
    let (line, _) = line_of(model);
    listed
        .iter()
        .map(|known| (known, line_of(known)))
        .filter(|(_, (known_line, _))| *known_line == line)
        .max_by(|(_, (_, one)), (_, (_, other))| one.cmp(other))
        .map(|(known, _)| known.clone())
}

/// An account «Выбирать самому» may take: a provider of the panel with its key or its sign-in — not a helper's model,
/// not a server at home without a key —, and not refused by «Выход в интернет» now.
fn usable_for_auto(row: &ProviderRow, secrets: &SecretsService, refused: &dyn Fn(&str) -> bool) -> bool {
    row.helper().is_none() && (secrets.has(&key_of(&row.id)) || secrets.has(&record_id(&row.id))) && !refused(&row.id)
}

/// What «Выбирать самому» takes (docs/plans/one-interface.md, stage 10, item 5), over the rows in the panel's order.
/// The fast model: on the account that answers now while it may — the model its service names, else the one it has —,
/// else on the first account whose service names one, else the pick as it is while its provider is there. The smart
/// model: on the fast one's account when its service names one, else on the first account that names one, else the
/// fast one.
fn auto_choice(
    rows: &[ProviderRow],
    choice: &Brain,
    usable: &dyn Fn(&ProviderRow) -> bool,
) -> (Option<BrainPick>, Option<BrainPick>) {
    let account = |id: &str| rows.iter().find(|row| row.id == id && usable(row));
    let pick = |row: &ProviderRow, model: String| BrainPick { provider: row.id.clone(), model };
    let first_naming = |profile: ModelProfile| {
        rows.iter().filter(|row| usable(row)).find_map(|row| named_model(row, profile).map(|model| pick(row, model)))
    };
    let fast = choice
        .fast
        .as_ref()
        .and_then(|now| {
            account(&now.provider)
                .map(|row| pick(row, named_model(row, ModelProfile::Fast).unwrap_or_else(|| now.model.clone())))
        })
        .or_else(|| first_naming(ModelProfile::Fast))
        .or_else(|| choice.fast.clone().filter(|now| rows.iter().any(|row| row.id == now.provider)));
    let smart = fast
        .as_ref()
        .and_then(|fast| account(&fast.provider))
        .and_then(|row| named_model(row, ModelProfile::Smart).map(|model| pick(row, model)))
        .or_else(|| first_naming(ModelProfile::Smart))
        .or_else(|| fast.clone());
    (fast, smart)
}

/// How far a helper's row reaches, as its options say it.
fn reach_word(reach: Reach) -> &'static str {
    if reach == Reach::Home {
        "home"
    } else {
        "mine"
    }
}

/// A helper's row's options: whose and how far.
fn helper_options(helper: &ModelHelper) -> BTreeMap<String, String> {
    BTreeMap::from([("helper".to_string(), helper.id.clone()), ("reach".to_string(), reach_word(helper.reach).into())])
}

/// What a helper's row stores: a plain entry's model route and key, today's form (a station rolled back to 0.11
/// still reaches the computer); nothing for a linked entry — its bridge and token are this start's —, which the table
/// keeps as the stand-in `HELPER_NO_ADDRESS`.
fn stored_of(helper: &ModelHelper) -> (Option<String>, Option<String>) {
    match helper.linked {
        true => (None, None),
        false => (Some(helper.base_url.clone()), helper.key.clone()),
    }
}

/// The station's old row for its computer's model — «Модель на компьютере» at a helper's model route — or a custom row
/// at a helper's: becomes its helper's row in place.
fn old_row(row: &ProviderRow, helpers: &[ModelHelper]) -> bool {
    let at_route = |url: &str| url.trim_end_matches('/').ends_with("/home/v1/llm");
    let own_road = |helper: &&ModelHelper| helper.via.is_none() && !helper.linked;
    row.preset != HELPER_PRESET
        && ((row.title == BRAIN_TITLE && row.base_url.as_deref().is_some_and(at_route))
            || (row.preset == "custom-openai"
                && helpers.iter().filter(own_road).any(|helper| row.base_url.as_deref() == Some(&helper.base_url))))
}

impl BrainService {
    /// Who answers a profile now: the table of the plan's stage 4, over the rows, the choice and the helpers as seen.
    /// None — no model at all: nothing chosen and none in .env.
    fn resolve<'a>(
        &self,
        rows: &'a [ProviderRow],
        choice: &'a Brain,
        seen: &Seen,
        profile: ModelProfile,
    ) -> Option<Answer<'a>> {
        let chosen = match Self::picked(rows, choice, profile) {
            Some((row, pick)) => judge_row(row, &pick.model, seen),
            None => judge_env(self.env.slot(profile)?, seen),
        };
        let chosen = self.on_chosen_device(rows, seen, chosen);
        let backup = choice
            .backup
            .as_ref()
            .and_then(|pick| match rows.iter().find(|row| row.id == pick.provider) {
                Some(row) => Some(judge_row(row, &pick.model, seen)),
                None if pick.provider == ENV_PROVIDER => self.env.slot(profile).map(|slot| judge_env(slot, seen)),
                None => None,
            })
            // The chosen model itself is no backup.
            .filter(|backup| (&backup.provider, &backup.model) != (&chosen.provider, &chosen.model));
        let refused = |provider: &str| self.refused(provider);
        if chosen.judged == Judged::Open {
            // A model server of this computer on the line says its own failure, as before the helpers; once its look
            // finds it closed, another answers in its place at once (stage 6). A chosen model whose VPN does not answer
            // is judged as before the helpers: the station gives its question to Alice (`brain_refused`), else it says
            // «VPN не отвечает» and the backup behind it takes the round.
            let helpers_model = chosen.whose.as_ref().is_some_and(|whose| !whose.builtin);
            let behind = match backup {
                Some(backup) if backup.judged == Judged::Open => Behind::Model(backup),
                // A backup out of its own limit stands for nobody: the chosen model's failure says itself.
                Some(backup) if backup.judged == Judged::Limited => Behind::Nothing,
                None if helpers_model => match next_helper(rows, seen, &chosen, &refused) {
                    Some(next) => Behind::Model(next),
                    None => Behind::Words(crate::tr!(
                        services::name_model_did,
                        name = chosen.whose.as_ref().map(|whose| whose.name.as_str()).unwrap_or_default()
                    )),
                },
                // A cloud's own failure says itself (the plan's limit), or the error phrase does: no words behind it.
                _ if chosen.reach == Reach::Foreign => Behind::Nothing,
                None => Behind::Nothing,
                Some(backup) if backup.judged == Judged::Shut => Behind::Words(crate::tr!(services::model_did_not)),
                Some(backup) => Behind::Words(match &backup.whose {
                    // A backup on a closed server of this computer, or at a helper on the line whose model is silent.
                    Some(whose) if whose.builtin || whose.silent => {
                        crate::tr!(services::model_did_not_answer)
                    }
                    whose => crate::tr!(
                        services::model_did_not_answer_and,
                        backup = whose.as_ref().map(|whose| whose.name.as_str()).unwrap_or_default()
                    ),
                }),
            };
            return Some(Answer::Chosen(chosen, behind));
        }
        let why = match (&chosen.judged, &chosen.whose, self.cell_of_pick(&chosen)) {
            (Judged::Limited, _, Some(cell)) => Why::Limited(cell, seen.usage),
            (Judged::Away, Some(whose), _) => Why::Away(whose.clone()),
            _ => Why::Shut,
        };
        // A backup on the chosen model's own helper stands in for a model that fails there, never for its helper away:
        // it is no backup now.
        let backup = backup.filter(|backup| !beside(backup, &chosen));
        // No request goes to the helper that is away: the backup at once, else the next helper with a model — never one
        // whose VPN does not answer now (src/egress): it would only say so, and the station in «Вместе» gives a
        // question nobody may answer to Alice (the owner, 15.11), as `brain_refused` does for a chosen model.
        if let Some(backup) =
            backup.clone().filter(|backup| backup.judged == Judged::Open && !refused(&backup.provider))
        {
            return Some(Answer::Instead(backup, why));
        }
        if let Some(next) = next_helper(rows, seen, &chosen, &refused) {
            return Some(Answer::Instead(next, why));
        }
        let words = match (&why, &backup) {
            // Out of its limit, and nothing stands in for it: when it renews, or what to do.
            (Why::Limited(cell, usage), _) => cell.phrase_for(*usage).unwrap_or_default(),
            (Why::Shut, _) => crate::tr!(services::model_is_in),
            (Why::Away(whose), None) => away_without_backup(whose),
            (Why::Away(whose), Some(backup)) if backup.judged == Judged::Shut => away_with_backup_shut(whose),
            // Let out and on the line, and passed by all the same: its VPN does not answer.
            (Why::Away(whose), Some(backup)) if backup.judged == Judged::Open => away_with_backup_refused(whose),
            (Why::Away(whose), Some(backup)) => both_away(whose, backup.whose.as_ref()),
        };
        Some(Answer::Words(words))
    }

    /// «Где работает» (docs/plans/one-interface.md, stage 10, item 6): a model of the home — a helper's or a model
    /// server of this computer — goes to the device chosen for thinking while that device gives a model now and the
    /// regulator lets it out: the same model when that device's list holds it, else the first of its list. A cloud, the
    /// .env model, or a device away: as chosen.
    fn on_chosen_device<'a>(&self, rows: &'a [ProviderRow], seen: &Seen, chosen: Pick<'a>) -> Pick<'a> {
        let (Some(device), Some(whose)) = (seen.chosen.as_deref(), chosen.whose.as_ref()) else { return chosen };
        if whose.id == device {
            return chosen;
        }
        let row =
            seen.helpers.iter().filter(|helper| helper.id == device && helper.up).find_map(|helper| {
                match &helper.provider {
                    Some(id) => rows.iter().find(|row| row.id == *id),
                    None => rows.iter().find(|row| row.helper() == Some(helper.id.as_str())),
                }
            });
        let Some(row) = row.filter(|row| !self.refused(&row.id)) else { return chosen };
        let Some(model) = row.models.iter().find(|model| **model == chosen.model).or(row.models.first()) else {
            return chosen;
        };
        let there = judge_row(row, model, seen);
        if there.judged == Judged::Open {
            there
        } else {
            chosen
        }
    }

    /// A pick's slot, without a backup. The caller holds `mutation`.
    fn slot_of_pick(&self, pick: &Pick, seen: &Seen) -> ModelSlot {
        match &pick.at {
            Where::Row(row) => self.slot_of_row(row, &pick.model, seen),
            Where::Env(slot) => (**slot).clone(),
        }
    }

    /// The slot that answers, with what stands behind it; the words — answering, or behind — only with `words`; the
    /// limit's sentences only with `spoken` — an answer a person who has just asked hears. The caller holds `mutation`.
    fn slot_of_answer(&self, answer: Answer, seen: &Seen, words: bool, spoken: bool) -> Option<ModelSlot> {
        match answer {
            Answer::Chosen(chosen, behind) => {
                let mut slot = self.slot_of_pick(&chosen, seen);
                let cell = self.cell_of_pick(&chosen).filter(|_| spoken);
                slot.backup = match behind {
                    Behind::Nothing => None,
                    // Spoken: the backup that takes over from a limit says so once (limits.rs `Spoken`).
                    Behind::Model(backup) => {
                        let backup = self.slot_of_pick(&backup, seen);
                        Some(match &cell {
                            Some(cell) => speaking(backup, cell, true),
                            None => backup,
                        })
                    }
                    Behind::Words(phrase) => words.then(|| words_slot(phrase)),
                }
                .map(|backup| Arc::new(Backup::new(backup)));
                // Spoken: the chosen model's own answer tells the day's 90 % once.
                Some(match &cell {
                    Some(cell) => speaking(slot, cell, false),
                    None => slot,
                })
            }
            Answer::Instead(pick, Why::Limited(cell, _)) if spoken => {
                Some(speaking(self.slot_of_pick(&pick, seen), &cell, true))
            }
            Answer::Instead(pick, _) => Some(self.slot_of_pick(&pick, seen)),
            Answer::Words(phrase) => words.then(|| words_slot(phrase)),
        }
    }

    /// The slot of a profile that may be asked: None when only the words would answer; words behind it left out. The
    /// night's reflection and the router read it.
    pub fn reachable_slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
        let seen = self.seen();
        let _mutation = self.lock();
        let (rows, choice) = self.snapshot();
        let answer = self.resolve(&rows, &choice, &seen, profile)?;
        self.slot_of_answer(answer, &seen, false, false)
    }

    /// One model of a row, picked apart from the profiles (the memory's model, the workshop's agent, an app's): its
    /// slot, without a backup — or why not now: Err(None) — no such row; Err(Some(why)) — the row is there and waits,
    /// its helper away or gone («Компьютер дома не на связи»), or kept in by the regulator.
    pub fn pick_of(&self, provider: &str, model: &str) -> Result<ModelSlot, Option<String>> {
        self.pick_of_as(provider, model, Use::Talk)
    }

    /// The same for a call counted as one use of a plan.
    pub fn pick_of_as(&self, provider: &str, model: &str, usage: Use) -> Result<ModelSlot, Option<String>> {
        let seen = self.seen_for(usage);
        let _mutation = self.lock();
        let (rows, _) = self.snapshot();
        let row = rows.iter().find(|row| row.id == provider).ok_or(None)?;
        let pick = judge_row(row, model, &seen);
        match (pick.judged, pick.whose) {
            (Judged::Open, _) => Ok(self.slot_of_row(row, model, &seen)),
            (Judged::Away, Some(whose)) => Err(Some(Why::Away(whose).text())),
            (Judged::Limited, _) => Err(self.limit_cell(row).and_then(|cell| cell.phrase_for(usage))),
            _ => Err(Some(Why::Shut.text())),
        }
    }

    /// Who answers a profile now — the same decision as the slot's, no client built: for «Где сейчас» and «Спросить
    /// мозг».
    pub fn now(&self, profile: ModelProfile) -> BrainNow {
        let seen = self.seen();
        let (rows, choice) = self.snapshot();
        let off = BrainNow {
            state: Answering::Off,
            provider: None,
            title: None,
            model: None,
            reach: None,
            helper: None,
            reason: None,
        };
        let Some(answer) = self.resolve(&rows, &choice, &seen, profile) else { return off };
        let of = |pick: &Pick, state: Answering, reason: Option<String>| BrainNow {
            state,
            provider: Some(pick.provider.clone()),
            title: Some(match &pick.at {
                Where::Row(row) => title_of(row, &seen),
                Where::Env(slot) => slot.title.clone(),
            }),
            model: Some(pick.model.clone()),
            reach: Some(pick.reach),
            helper: pick.whose.as_ref().map(|whose| whose.id.clone()),
            reason,
        };
        match answer {
            Answer::Chosen(chosen, _) => of(&chosen, Answering::Ready, None),
            Answer::Instead(pick, why) => of(&pick, Answering::Fallback, Some(why.text())),
            Answer::Words(phrase) => BrainNow { reason: Some(phrase), ..off },
        }
    }

    /// The limits of the chosen provider of a profile that only the words answer now, because its limit ran out
    /// (docs/plans/provider-limits.md): the station asks about Alice with them, or says them.
    pub fn limit(&self, profile: ModelProfile) -> Option<ProviderCell> {
        let seen = self.seen();
        let (rows, choice) = self.snapshot();
        if !matches!(self.resolve(&rows, &choice, &seen, profile)?, Answer::Words(_)) {
            return None;
        }
        let (row, _) = Self::picked(&rows, &choice, profile)?;
        self.limit_cell(row).filter(|cell| seen.limited.contains(&row.id) && cell.limit().is_some())
    }

    // The helpers' rows and the default backup (docs/plans/home-and-helpers.md, stage 4).

    /// Whether a choice answers with this helper's model: its row is the fast, the smart or the backup pick.
    pub fn answers_with_helper(&self, helper: &str) -> bool {
        let (rows, choice) = self.snapshot();
        let answers = [&choice.fast, &choice.smart, &choice.backup]
            .into_iter()
            .flatten()
            .any(|pick| rows.iter().any(|row| row.id == pick.provider && row.helper() == Some(helper)));
        answers
    }

    /// The helpers' models among the rows: one row per helper with a model — «Модель: <helper>», the hidden preset
    /// `helper`, options `{helper, reach}`, its id `helper-<entry>` —, made once a look says the helper has one (a
    /// start, which has read nobody yet, makes and drops nothing); changed with its name, reach, address and key;
    /// removed when the helper leaves the list, is switched off or loses the model — unless a choice answers with it:
    /// then it stays, taken as away and never asked, and keeps neither the gone helper's address nor its key. The
    /// station's old row «Модель на компьютере» becomes its helper's in place, under its id, so every pick of it
    /// (`brain`, `workshop.agent`, the memory's, the apps') still points at it. A helper asked through its later entry
    /// for now (`via`) keeps its row as stored but for the name. A model server of this computer (stage 6) is the
    /// person's own row: never touched. One `brain.changed` «helper.model» for it all.
    pub fn keep_helper_models(self: &Arc<Self>) -> Result<(), ApiError> {
        let Some(source) = self.helpers.get().cloned() else { return Ok(()) };
        let helpers: Vec<ModelHelper> =
            source.model_helpers().into_iter().filter(|helper| helper.provider.is_none() && !helper.builtin).collect();
        let mut changed: Vec<String> = Vec::new();
        {
            let _mutation = self.lock();
            let rows = self.load_rows()?;
            let olds: Vec<&ProviderRow> = rows.iter().filter(|row| old_row(row, &helpers)).collect();
            let mut taken: Vec<&str> = rows.iter().filter_map(ProviderRow::helper).collect();
            for old in &olds {
                let at = |helper: &&ModelHelper| {
                    helper.via.is_none() && !helper.linked && old.base_url.as_deref() == Some(&helper.base_url)
                };
                let only = || (helpers.len() == 1 && olds.len() == 1 && helpers[0].via.is_none()).then(|| &helpers[0]);
                let Some(helper) = helpers.iter().find(at).or_else(only) else { continue };
                if taken.contains(&helper.id.as_str()) {
                    continue;
                }
                self.write_helper_row(&old.id, helper)?;
                taken.push(&helper.id);
                changed.push(old.id.clone());
            }
            let rows = if changed.is_empty() { rows } else { self.load_rows()? };
            for helper in &helpers {
                match rows.iter().find(|row| row.helper() == Some(helper.id.as_str())) {
                    Some(row) if !self.row_is(row, helper) => {
                        self.write_helper_row(&row.id, helper)?;
                        changed.push(row.id.clone());
                    }
                    Some(_) => {}
                    // Not before its first look says it has one, and from its own road only.
                    None if helper.read && helper.via.is_none() => changed.push(self.insert_helper_row(helper)?),
                    None => {}
                }
            }
            let choice = self.settings.peek(&BRAIN)?.unwrap_or_default();
            let answering = |id: &str| {
                [&choice.fast, &choice.smart, &choice.backup].into_iter().flatten().any(|pick| pick.provider == id)
            };
            let gone =
                |row: &&ProviderRow| row.helper().is_some_and(|id| !helpers.iter().any(|helper| helper.id == id));
            for row in rows.iter().filter(gone) {
                if !answering(&row.id) {
                    self.db.with(|c| c.execute("DELETE FROM llm_providers WHERE id = ?1", params![row.id]))?;
                    self.secrets.delete_all(&format!("llm:{}:", row.id))?;
                    changed.push(row.id.clone());
                } else if row.base_url.is_some() || self.secrets.has(&key_of(&row.id)) {
                    // Kept while it answers, never asked: what reached the gone helper does not travel on with it. The
                    // stand-in takes its address: a version from before the helpers would read none as OpenAI's.
                    self.db.with(|c| {
                        c.execute(
                            "UPDATE llm_providers SET base_url = ?3, updated_at = ?2 WHERE id = ?1",
                            params![row.id, now_iso(), HELPER_NO_ADDRESS],
                        )
                    })?;
                    self.secrets.delete(&key_of(&row.id))?;
                    changed.push(row.id.clone());
                }
            }
            if !changed.is_empty() {
                self.reload()?;
            }
        }
        if let Some(first) = changed.first() {
            tracing::info!(target: "brain", "the helpers' models: {}", changed.join(", "));
            self.events.emit(GatewayEvent::BrainChanged {
                change: "helper.model".into(),
                provider_id: Some(first.clone()),
                actor: None,
            });
        }
        // «The next helper» answers only with a model it knows: the lists of the helpers' rows that have none, asked
        // while their helper is on the line — never past the regulator.
        let (rows, _) = self.snapshot();
        for row in rows.iter().filter(|row| row.models.is_empty()) {
            let on_line = row
                .helper()
                .and_then(|id| helpers.iter().find(|helper| helper.id == id))
                .is_some_and(|helper| helper.up && source.lets(helper.reach));
            if on_line {
                self.list_in_background(row, false);
            }
        }
        Ok(())
    }

    /// Whether a helper's row is as its helper is now: by its name alone while it is asked through its later entry.
    fn row_is(&self, row: &ProviderRow, helper: &ModelHelper) -> bool {
        let named = row.title == format!("{HELPER_TITLE}{}", helper.name);
        if helper.via.is_some() {
            return named;
        }
        let (url, key) = stored_of(helper);
        named
            && row.options == helper_options(helper)
            && row.base_url == url
            && self.secrets.get(&key_of(&row.id)) == key
    }

    /// A row made its helper's as the helper is now; one asked through its later entry takes only the name. The
    /// caller holds `mutation`.
    fn write_helper_row(&self, id: &str, helper: &ModelHelper) -> Result<(), ApiError> {
        let title = format!("{HELPER_TITLE}{}", helper.name);
        if helper.via.is_some() {
            self.db.with(|c| {
                c.execute(
                    "UPDATE llm_providers SET title = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, title, now_iso()],
                )
            })?;
            return Ok(());
        }
        let (url, key) = stored_of(helper);
        let options = json!(helper_options(helper)).to_string();
        self.db.with(|c| {
            c.execute(
                "UPDATE llm_providers SET preset = ?2, kind = 'openai', title = ?3, base_url = ?4, options = ?5,
                 updated_at = ?6 WHERE id = ?1",
                params![id, HELPER_PRESET, title, url.as_deref().unwrap_or(HELPER_NO_ADDRESS), options, now_iso()],
            )
        })?;
        self.secrets.set(&key_of(id), key.as_deref())
    }

    /// A new row for a helper's model; its id, the helper's own (`helper-<entry>`): a pick of a row gone with its
    /// helper never passes to another helper's row, and the same helper switched on again gets its row back under it.
    /// The caller holds `mutation`.
    fn insert_helper_row(&self, helper: &ModelHelper) -> Result<String, ApiError> {
        let id = new_id(&self.ids()?, &format!("{HELPER_PRESET}-{}", helper.id));
        self.secrets.delete_all(&format!("llm:{id}:"))?;
        self.secrets.delete(&record_id(&id))?;
        let (url, key) = stored_of(helper);
        let options = json!(helper_options(helper)).to_string();
        let title = format!("{HELPER_TITLE}{}", helper.name);
        self.db.with(|c| {
            c.execute(
                "INSERT INTO llm_providers (id, preset, kind, title, base_url, options, models, last_check,
                 created_at, updated_at) VALUES (?1, ?2, 'openai', ?3, ?4, ?5, '[]', NULL, ?6, ?6)",
                params![id, HELPER_PRESET, title, url.as_deref().unwrap_or(HELPER_NO_ADDRESS), options, now_iso()],
            )
        })?;
        self.secrets.set(&key_of(&id), key.as_deref())?;
        Ok(id)
    }

    /// The connected clouds' lists of models, asked again once a day and at the start: a service's new models show by
    /// themselves (fix 33 of docs/plans/continuous-talk-b9-fixes.md). Called every hour; one that fails keeps its old
    /// list and is asked at the next call. The choice is never touched. Not a helper's or this computer's own models
    /// (theirs are asked when they come up), not a row without its key, not one the regulator or its VPN refuses.
    pub async fn refresh_lists(&self, now: chrono::DateTime<chrono::Utc>) {
        let (rows, _) = self.snapshot();
        let seen = self.seen();
        if !seen.lets(Reach::Foreign) {
            return;
        }
        let mut changed = None;
        for row in rows {
            let asked = (row.id.clone(), row.created_at.clone());
            let fresh = self
                .list_came
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&asked)
                .is_some_and(|came| now - *came < LIST_FRESH);
            let local = row.helper().is_some() || preset_of(&row.preset).is_some_and(|preset| preset.local);
            let signed = self.secrets.has(&key_of(&row.id)) || self.access_of(&row).is_some();
            if fresh || local || !signed || self.refused(&row.id) {
                continue;
            }
            match self.models(&row.id).await {
                Ok(models) => {
                    self.list_came.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(asked, now);
                    if models != row.models {
                        tracing::info!(target: "brain", "{}: its list of models changed, {} now", row.id, models.len());
                        changed.get_or_insert(row.id);
                    }
                }
                Err(error) => {
                    let error = self.secrets.redact(&format!("{error:#}"));
                    tracing::info!(target: "brain", "{}: its models are not listed, asked again later: {error}", row.id);
                }
            }
        }
        if let Some(first) = changed {
            self.events.emit(GatewayEvent::BrainChanged {
                change: "models.listed".into(),
                provider_id: Some(first),
                actor: None,
            });
        }
    }

    /// A row's model list asked in the background, the way «Обновить» asks it: once per start when it comes; one that
    /// failed is asked again at the next occasion (a helper up or away, a change of the helpers or of the choice), one
    /// being asked is not asked twice. `then_backup` — the default backup is looked at again when it comes.
    fn list_in_background(self: &Arc<Self>, row: &ProviderRow, then_backup: bool) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let asked = (row.id.clone(), row.created_at.clone());
        if !self.listed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(asked.clone()) {
            return;
        }
        let (brain, id) = (Arc::downgrade(self), row.id.clone());
        runtime.spawn(async move {
            let Some(brain) = brain.upgrade() else { return };
            match brain.models(&id).await {
                Ok(_) if then_backup => brain.keep_backup(),
                Ok(_) => {}
                Err(error) => {
                    brain.listed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&asked);
                    let error = brain.secrets.redact(&format!("{error:#}"));
                    tracing::debug!(target: "brain", "{id}: its models are not listed, asked again later: {error}");
                }
            }
        });
    }

    /// «Запасная» by the gateway itself (docs/plans/home-and-helpers.md, default 6): while the main model is a helper's
    /// — it can be away while the gateway runs —, there is no backup, a person did not say «не нужна» and the regulator
    /// lets the clouds out, the first cloud by keys with a fast model named exactly becomes the backup (`candidate`);
    /// clouds whose list is not known yet are asked for it, once per start, and this runs again when it comes. Only on
    /// a gateway that keeps its own settings. «Мозг» says it in its line: it may cost money.
    pub fn keep_backup(self: &Arc<Self>) {
        if !self.owns() {
            return;
        }
        // The fast and the smart model the gateway keeps by itself first: the backup is judged beside them.
        self.keep_auto();
        let seen = self.seen();
        let (rows, choice) = self.snapshot();
        if !wants_backup(&rows, &choice, &seen) {
            return;
        }
        let (taken, unlisted) = candidate(&rows, &self.secrets, &|provider| self.refused(provider));
        let Some((provider, model)) = taken else {
            for row in unlisted {
                self.list_in_background(row, true);
            }
            return;
        };
        let set = || -> Result<bool, ApiError> {
            let _mutation = self.lock();
            let rows = self.load_rows()?;
            let mut next = self.settings.peek(&BRAIN)?.unwrap_or_default();
            // As stored now: a person may have chosen meanwhile.
            if !wants_backup(&rows, &next, &seen) || !rows.iter().any(|row| row.id == provider) {
                return Ok(false);
            }
            next.backup = Some(BrainPick { provider: provider.clone(), model: model.clone() });
            next.backup_by = Some(BackupBy::Gateway);
            self.settings.set(&BRAIN, &next, None)?;
            self.reload()?;
            Ok(true)
        };
        match set() {
            Ok(true) => {
                tracing::info!(target: "brain", "the backup chosen by the gateway: {model} via {provider}");
                self.events.emit(GatewayEvent::BrainChanged {
                    change: "backup.auto".into(),
                    provider_id: Some(provider),
                    actor: None,
                });
            }
            Ok(false) => {}
            Err(error) => tracing::warn!(target: "brain", "the backup is not set: {}", error.message),
        }
    }

    /// The fast and the smart model the gateway keeps by itself, taken over `rows` into `next` (`auto_choice`). The caller
    /// holds `mutation`.
    fn apply_auto(&self, rows: &[ProviderRow], next: &mut Brain) {
        let usable = |row: &ProviderRow| usable_for_auto(row, &self.secrets, &|provider| self.refused(provider));
        let (fast, smart) = auto_choice(rows, next, &usable);
        if next.auto_fast {
            next.fast = fast;
        }
        if next.auto_smart {
            next.smart = smart;
        }
        if next.fast.is_none() {
            next.smart = None;
        }
    }

    /// «Выбирать самому» (docs/plans/one-interface.md, stage 10, item 5): while it is on for a profile, the gateway keeps
    /// that profile's model after every change — a provider came, went, signed in, listed its models, or VPN refuses
    /// it —; «Мозг» says what it took. Only on a gateway that keeps its own settings, as its own backup.
    pub fn keep_auto(&self) {
        if !self.owns() {
            return;
        }
        let set = || -> Result<Option<Brain>, ApiError> {
            let _mutation = self.lock();
            let mut next = self.settings.peek(&BRAIN)?.unwrap_or_default();
            if !next.auto_fast && !next.auto_smart {
                return Ok(None);
            }
            let before = next.clone();
            self.apply_auto(&self.load_rows()?, &mut next);
            if next == before {
                return Ok(None);
            }
            self.settings.set(&BRAIN, &next, None)?;
            self.reload()?;
            Ok(Some(next))
        };
        match set() {
            Ok(Some(next)) => {
                let named = |pick: &Option<BrainPick>| {
                    pick.as_ref().map(|pick| format!("{} via {}", pick.model, pick.provider)).unwrap_or("none".into())
                };
                tracing::info!(
                    target: "brain",
                    "the models chosen by the gateway: fast {}, smart {}",
                    named(&next.fast),
                    named(&next.smart)
                );
                self.events.emit(GatewayEvent::BrainChanged {
                    change: "choice.auto".into(),
                    provider_id: None,
                    actor: None,
                });
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(target: "brain", "the models are not chosen by the gateway: {}", error.message)
            }
        }
    }

    /// «Мозг»'s line about the backup while the main model is a helper's. A backup on the main model's own helper is
    /// away with it: «Мозг» asks for another, as with none (the gateway never puts its own in place of a person's).
    fn note(&self, rows: &[ProviderRow], choice: &Brain, seen: &Seen) -> Option<BrainNote> {
        let main = seen.known && main_is_helpers(rows, choice, seen);
        let declined = choice.backup_by == Some(BackupBy::Declined);
        let judge = |pick: &BrainPick| match rows.iter().find(|row| row.id == pick.provider) {
            Some(row) => Some(judge_row(row, &pick.model, seen)),
            None if pick.provider == ENV_PROVIDER => {
                self.env.slot(ModelProfile::Fast).map(|slot| judge_env(slot, seen))
            }
            None => None,
        };
        let backup = choice.backup.as_ref().and_then(judge);
        let mains: Vec<Pick> = [&choice.fast, &choice.smart].into_iter().flatten().filter_map(judge).collect();
        let beside_main = backup.as_ref().is_some_and(|backup| mains.iter().any(|main| beside(backup, main)));
        let usable = backup.as_ref().is_some_and(|backup| backup.judged != Judged::Shut) && !beside_main;
        if main && !usable && !declined && !seen.lets(Reach::Foreign) {
            let text = crate::tr!(services::clouds_are_closed);
            return Some(BrainNote { kind: "backupClosed", text });
        }
        if let (Some(pick), Some(BackupBy::Gateway)) = (&choice.backup, choice.backup_by) {
            let provider = rows
                .iter()
                .find(|row| row.id == pick.provider)
                .map(|row| title_of(row, seen))
                .unwrap_or_else(|| pick.provider.clone());
            let text = crate::tr!(services::hub_chose_backup, model = pick.model, provider = provider);
            return Some(BrainNote { kind: "backupAuto", text });
        }
        if main
            && (backup.is_none() || beside_main)
            && !declined
            && seen.lets(Reach::Foreign)
            && (beside_main || candidate(rows, &self.secrets, &|provider| self.refused(provider)).0.is_none())
        {
            let text =
                if beside_main { crate::tr!(services::backup_is_on) } else { crate::tr!(services::main_model_can) };
            return Some(BrainNote { kind: "backupNeeded", text });
        }
        None
    }
}

impl BrainSource for BrainService {
    /// The profile's model, with the backup when one is chosen and it is another model — judged with the helpers: a
    /// chosen model whose helper is away gives way at once to the backup, the next helper with a model, or the words.
    fn slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
        self.slot_as(profile, Use::Talk)
    }

    fn slot_as(&self, profile: ModelProfile, usage: Use) -> Option<ModelSlot> {
        // The helpers first; then the row and the key its client is built with, from between the panel's changes,
        // never across one.
        let seen = self.seen_for(usage);
        let _mutation = self.lock();
        let (rows, choice) = self.snapshot();
        let answer = self.resolve(&rows, &choice, &seen, profile)?;
        self.slot_of_answer(answer, &seen, true, false)
    }

    fn slot_of_as(&self, provider: &str, model: &str, usage: Use) -> Option<ModelSlot> {
        self.pick_of_as(provider, model, usage).ok()
    }

    /// The same for an answer a person who has just asked hears: its backup says the limit once, the chosen model the
    /// day's 90 % (docs/plans/provider-limits.md).
    fn spoken_slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
        let seen = self.seen();
        let _mutation = self.lock();
        let (rows, choice) = self.snapshot();
        let answer = self.resolve(&rows, &choice, &seen, profile)?;
        self.slot_of_answer(answer, &seen, true, true)
    }

    /// None also for a helper's model whose helper is away, and for any the regulator keeps in: the caller's profile
    /// answers, with its own way down.
    fn slot_of(&self, provider: &str, model: &str) -> Option<ModelSlot> {
        self.pick_of(provider, model).ok()
    }

    fn asks_first(&self, provider: &str, usage: Use) -> bool {
        let now = chrono::Utc::now();
        let limits = self.limits.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        limits.get(provider).is_some_and(|(_, cell)| cell.asks_now(usage, now))
    }

    fn decides(&self, provider: &str, model: &str) -> bool {
        BrainService::decides(self, provider, model)
    }

    fn decider_of(&self, provider: &str, model: &str) -> Option<Decider> {
        self.decider(provider, model)
    }

    fn reachable(&self, profile: ModelProfile) -> bool {
        self.reachable_slot(profile).is_some()
    }

    fn now(&self, profile: ModelProfile) -> Option<BrainNow> {
        Some(BrainService::now(self, profile))
    }

    fn limit(&self, profile: ModelProfile) -> Option<ProviderCell> {
        BrainService::limit(self, profile)
    }

    fn on_limit(&self) -> OnLimit {
        self.settings.entry(&BRAIN).and_then(|entry| entry.value.on_limit).unwrap_or_default()
    }

    fn set_on_limit(&self, on_limit: OnLimit) {
        let value = match on_limit {
            OnLimit::Ask => "ask",
            OnLimit::Alice => "alice",
            OnLimit::Say => "say",
        };
        let mut input = Map::new();
        input.insert("onLimit".into(), json!(value));
        if let Err(error) = self.choose(&input, None) {
            tracing::warn!(target: "brain", "«когда кончился лимит» not kept: {}", error.message);
        }
    }

    /// Every model that may take a round now, of the fast profile and of the smart one (the commands with tools): the
    /// one that answers, and the one behind it — a cloud backup behind a model at home takes the round that model
    /// fails, with what the earlier rounds read. The words leave nothing.
    fn in_cloud(&self) -> Option<bool> {
        let seen = self.seen();
        let (rows, choice) = self.snapshot();
        let out = |pick: &Pick| pick.reach != Reach::Home;
        let leaves = |profile| match self.resolve(&rows, &choice, &seen, profile) {
            Some(Answer::Chosen(chosen, Behind::Model(backup))) => out(&chosen) || out(&backup),
            Some(Answer::Chosen(answering, _) | Answer::Instead(answering, _)) => out(&answering),
            Some(Answer::Words(_)) | None => false,
        };
        Some(leaves(ModelProfile::Fast) || leaves(ModelProfile::Smart))
    }

    fn description(&self) -> String {
        let (rows, choice) = self.snapshot();
        let Some((fast_row, fast)) = Self::picked(&rows, &choice, ModelProfile::Fast) else {
            return self.env.description();
        };
        let second = match Self::picked(&rows, &choice, ModelProfile::Smart) {
            Some((row, pick)) if row.id != fast_row.id || pick.model != fast.model => {
                let via = if row.id == fast_row.id { String::new() } else { format!(" via {}", row.title) };
                format!(", smart {}{via}", pick.model)
            }
            _ => String::new(),
        };
        let effort = if fast_row.kind == ProviderKind::Anthropic {
            format!(", effort {}", self.effort_of(&choice))
        } else {
            String::new()
        };
        format!("{}{second} via {} (panel){effort}", fast.model, fast_row.title)
    }

    fn status(&self) -> BrainStatus {
        let (rows, choice) = self.snapshot();
        self.status_of(&rows, &choice)
    }
}

/// The tests, and the stand-ins the tests of the crates above take too (feature `testing`): without `test`
/// only the stand-ins are built.
/// The pause before a check asks again after «too many requests».
const CHECK_BUSY_PAUSE: Duration = Duration::from_secs(3);

/// A refusal read as «too many requests, a moment» (limits.rs `LimitReason::Busy`), not money or access.
fn refused_as_busy(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<crate::dialog::llm::llm_client::SpokenFailure>()
        .is_some_and(|failure| failure.detail.contains("(Busy"))
}

/// A failed check's detail for the log: the service's status and code when it said them, else the error.
fn check_detail(error: &anyhow::Error) -> String {
    match error.downcast_ref::<crate::dialog::llm::llm_client::SpokenFailure>() {
        Some(failure) => failure.detail.clone(),
        None => format!("{error:#}"),
    }
}

#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use axum::extract::State as AxumState;
    use axum::http::{HeaderMap as Headers, Method, Uri};
    use axum::response::IntoResponse;

    /// What the fake service saw: the chats with their headers.
    #[derive(Clone, Default)]
    pub struct Service {
        pub chats: Arc<Mutex<Vec<(Value, Headers)>>>,
    }

    /// An OpenAI-compatible service: a model list (with the right key), words, and a tool call whenever tools are
    /// offered.
    async fn answer(
        AxumState(service): AxumState<Service>,
        method: Method,
        uri: Uri,
        headers: Headers,
        body: String,
    ) -> axum::response::Response {
        if method == Method::GET && uri.path().ends_with("/models") {
            if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer sk-test-key-1234") {
                return (axum::http::StatusCode::UNAUTHORIZED, r#"{"error":"bad key"}"#).into_response();
            }
            let list = json!({"data": [{"id": "small-model"}, {"id": "text-embedding-3"}, {"id": "big-model"}]});
            return ([("content-type", "application/json")], list.to_string()).into_response();
        }
        let request: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        service.chats.lock().unwrap().push((request.clone(), headers));
        let delta = match request["tools"].as_array().filter(|tools| !tools.is_empty()) {
            Some(tools) => {
                json!({"tool_calls": [{"index": 0, "id": "c1", "function": {"name": tools[0]["function"]["name"], "arguments": "{}"}}]})
            }
            None => json!({"content": "Да."}),
        };
        let stream = format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices": [{"delta": delta}]}));
        ([("content-type", "text/event-stream")], stream).into_response()
    }

    pub async fn service() -> (Service, String) {
        let service = Service::default();
        let app = axum::Router::new().fallback(answer).with_state(service.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (service, url)
    }

    fn dialog_config(extra: &[(&str, &str)]) -> DialogConfig {
        let mut pairs = vec![("DIALOG_PROVIDER", "none"), ("LLM_MAX_TOKENS", "300"), ("LLM_TIMEOUT_MS", "2000")];
        pairs.extend_from_slice(extra);
        Config::for_tests(&Env::from_pairs(pairs)).dialog
    }

    fn brain_with(config: DialogConfig) -> (BrainService, Arc<SecretsService>) {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        (BrainService::new(config, db, settings, secrets.clone(), events).unwrap(), secrets)
    }

    fn brain() -> (BrainService, Arc<SecretsService>) {
        brain_with(dialog_config(&[]))
    }

    fn input(value: Value) -> ProviderInput {
        ProviderInput::from_value(value)
    }

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[tokio::test]
    async fn a_backup_comes_with_the_chosen_model_and_the_env_model_may_be_it() {
        let (_service, url) = service().await;
        let (brain, _) = brain_with(dialog_config(&[
            ("DIALOG_PROVIDER", "openai"),
            ("LLM_MODEL", "env-model"),
            ("LLM_BASE_URL", url.as_str()),
        ]));
        let first = brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        let second =
            brain.add(&input(json!({"preset": "custom-openai", "title": "Запас", "baseUrl": url})), None).unwrap();
        let choice = json!({
            "fast": {"provider": first.id, "model": "small-model"},
            "backup": {"provider": second.id, "model": "big-model"},
        });
        brain.choose(&object(choice), None).unwrap();
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        let backup = slot.backup.as_ref().expect("the backup comes with the chosen model");
        assert_eq!(
            (backup.slot.provider.as_str(), backup.slot.model.as_str(), backup.slot.title.as_str()),
            (second.id.as_str(), "big-model", "Запас")
        );
        assert!(backup.slot.backup.is_none() && !backup.taken());
        assert_eq!(
            brain.view().choice.backup,
            Some(BrainPick { provider: second.id.clone(), model: "big-model".into() })
        );
        assert!(brain.remove(&second.id, None).unwrap_err().message.contains("запасная"));

        // The chosen model itself is no backup.
        brain.choose(&object(json!({"backup": {"provider": first.id, "model": "small-model"}})), None).unwrap();
        assert!(brain.slot(ModelProfile::Fast).unwrap().backup.is_none());
        // The .env model may be the backup.
        brain.choose(&object(json!({"backup": {"provider": "env", "model": "env-model"}})), None).unwrap();
        assert_eq!(brain.slot(ModelProfile::Smart).unwrap().backup.unwrap().slot.provider, "env");
        assert!(brain.choose(&object(json!({"backup": {"provider": "nobody", "model": "m"}})), None).is_err());
        brain.choose(&object(json!({"backup": null})), None).unwrap();
        assert!(brain.slot(ModelProfile::Fast).unwrap().backup.is_none());
        assert_eq!(serde_json::to_value(brain.view().choice).unwrap().get("backup"), None);
        brain.remove(&second.id, None).unwrap();
    }

    /// Who sees pictures is the service's word where its list has it (OpenRouter's `input_modalities`; Ollama's own
    /// list beside the one in OpenAI's format), over what the name says; the names decide where it has none.
    #[tokio::test]
    async fn the_services_list_says_which_models_see() {
        let word = |id: &str, takes: &[&str]| json!({"id": id, "architecture": {"input_modalities": takes}});
        let told = json!({"data": [word("new/eyes", &["text", "image"]), word("gpt-4o-words", &["text"])]});
        let bare = json!({"data": [{"id": "mine:7b"}, {"id": "gemma3:4b"}]});
        let tags = json!({"models": [{"name": "mine:7b", "capabilities": ["completion", "vision"]},
            {"name": "gemma3:4b", "capabilities": ["completion"]}]});
        let give = |list: Value| axum::routing::get(move || std::future::ready(axum::Json(list.clone())));
        let app = axum::Router::new()
            .route("/told/v1/models", give(told))
            .route("/own/v1/models", give(bare.clone()))
            .route("/own/api/tags", give(tags))
            .route("/bare/v1/models", give(bare));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let (brain, _) = brain();
        let add = |preset: &str, path: &str| {
            brain.add(&input(json!({"preset": preset, "baseUrl": format!("{url}/{path}/v1")})), None).unwrap().id
        };
        let sees = |id: &str, model: &str| brain.pick_of(id, model).unwrap().pictures;

        let cloud = add("custom-openai", "told");
        assert_eq!((sees(&cloud, "new/eyes"), sees(&cloud, "gpt-4o-words")), (false, true), "by the names so far");
        brain.models(&cloud).await.unwrap();
        assert_eq!((sees(&cloud, "new/eyes"), sees(&cloud, "gpt-4o-words")), (true, false));
        assert!(sees(&cloud, "gpt-4o"), "a model the list does not have: by its name");
        // The gateway's own word: the panel neither gets it nor takes it away with the card's form.
        let view = brain.update(&cloud, &input(json!({"title": "Облако", "options": {}})), None).unwrap();
        assert!(!view.options.contains_key(MODELS_SEEING), "{:?}", view.options);
        assert!(sees(&cloud, "new/eyes"));

        let home = add("ollama", "own");
        brain.models(&home).await.unwrap();
        assert_eq!((sees(&home, "mine:7b"), sees(&home, "gemma3:4b")), (true, false));
        // An older Ollama without that word, and any server that says nothing: the names.
        let old = add("ollama", "bare");
        brain.models(&old).await.unwrap();
        assert_eq!((sees(&old, "mine:7b"), sees(&old, "gemma3:4b")), (false, true));
    }

    #[tokio::test]
    async fn reads_the_models_the_chatgpt_plan_lists_by_slug() {
        let list = json!({"models": [
            {"slug": "gpt-plan", "visibility": "list", "display_name": "GPT"},
            {"slug": "gpt-hidden", "visibility": "hide"},
            {"slug": "gpt-old"},
        ]});
        let app = axum::Router::new()
            .route("/v1/models", axum::routing::get(move || std::future::ready(axum::Json(list.clone()))));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let (brain, _) = brain();
        let provider = brain.add(&input(json!({"preset": "custom-openai", "baseUrl": url})), None).unwrap();
        assert_eq!(brain.models(&provider.id).await.unwrap(), vec!["gpt-old", "gpt-plan"]);
    }

    #[tokio::test]
    async fn a_chatgpt_provider_shows_its_sign_in_and_takes_its_tokens_away_when_removed() {
        let (brain, secrets) = brain();
        let added = brain.add(&input(json!({"preset": "chatgpt"})), None).unwrap();
        assert_eq!(serde_json::to_value(&added.account).unwrap(), json!({"signedIn": false, "problem": "signin"}));
        assert!(!added.needs_key && !added.local);
        // Signed in once (no refresh token here: nothing to revoke at the service in a test).
        let record = TokenRecord {
            client_id: "oaiapp_1".into(),
            access_token: "access-1".into(),
            expires_at: crate::utils::time::now_ms() as i64 + 3_600_000,
            email: Some("owner@example.com".into()),
            ..TokenRecord::default()
        };
        let target = brain.sign_in_target("chatgpt").unwrap();
        let Target::Provider { id, created_at } = target else { unreachable!("a provider's sign-in") };
        brain.signed_in(&id, &created_at, Credential::Tokens(record), None).unwrap();
        let view = serde_json::to_value(brain.view()).unwrap();
        let card = &view["providers"][0];
        assert_eq!(card["account"], json!({"signedIn": true, "who": "o…@example.com"}));
        assert_eq!(card["key"], json!({"set": false}));
        assert!(!view.to_string().contains("access-1"));
        // The client answers with the plan's API and the sign-in's token.
        let slot = brain.slot_of("chatgpt", "gpt-plan").unwrap();
        assert!(slot.client.description().ends_with("api.openai.com/v1/responses"), "{}", slot.client.description());
        brain.remove("chatgpt", None).unwrap();
        assert!(secrets.get("oauth:llm:chatgpt").is_none() && secrets.ids("llm:").is_empty());
    }

    /// The wait for the first word is the provider's (duowaveai/duowave#7): a custom one, where agents are plugged, a
    /// minute by default; its card's when set; kept by an edit that does not name it; the default again when emptied.
    #[tokio::test]
    async fn waits_for_the_first_word_as_the_provider_says() {
        let (_service, url) = service().await;
        let (brain, _) = brain();
        let general = brain.config.timeout_ms;
        let custom = brain.add(&input(json!({"preset": "custom-openai", "baseUrl": url})), None).unwrap();
        assert_eq!(custom.first_word_default_s, 60);
        brain.choose(&object(json!({"fast": {"provider": custom.id, "model": "agent"}})), None).unwrap();
        let wait = || brain.slot(ModelProfile::Fast).unwrap().first_word_ms;
        assert_eq!(wait(), Some(60_000));
        brain.update(&custom.id, &input(json!({"options": {"firstWordS": "90"}})), None).unwrap();
        assert_eq!(wait(), Some(90_000));
        let renamed = brain.update(&custom.id, &input(json!({"title": "Агент", "options": {}})), None).unwrap();
        assert_eq!(renamed.options.get("firstWordS").map(String::as_str), Some("90"));
        brain.update(&custom.id, &input(json!({"options": {"firstWordS": 120}})), None).unwrap();
        assert_eq!(wait(), Some(120_000));
        brain.update(&custom.id, &input(json!({"options": {"firstWordS": ""}})), None).unwrap();
        assert_eq!(wait(), Some(60_000));
        for wrong in [json!(0), json!("601"), json!("долго"), json!(1.5)] {
            assert!(
                brain.update(&custom.id, &input(json!({"options": {"firstWordS": wrong}})), None).is_err(),
                "{wrong}"
            );
        }
        assert!(brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": url, "options": {"firstWordS": -1}})), None)
            .is_err());
        // A service in the cloud waits LLM_TIMEOUT_MS: a backup takes over soon.
        let cloud = brain.add(&input(json!({"preset": "mistral", "key": "k-test-1234"})), None).unwrap();
        assert_eq!(cloud.first_word_default_s, general.div_ceil(1000));
        assert_eq!(brain.slot_of(&cloud.id, "mistral-small-latest").unwrap().first_word_ms, Some(general));
    }

    #[tokio::test]
    async fn answers_with_env_until_the_panel_chooses_then_with_the_chosen_provider_from_the_next_question() {
        let (service, url) = service().await;
        let (brain, _) = brain();
        assert!(brain.slot(ModelProfile::Fast).is_none(), "DIALOG_PROVIDER=none");
        assert_eq!(brain.status().source, BrainOrigin::Env);
        let provider = brain
            .add(
                &input(json!({"preset": "custom-openai", "baseUrl": format!("{url}/"), "key": "sk-test-key-1234"})),
                None,
            )
            .unwrap();
        assert_eq!(provider.id, "custom-openai");
        assert_eq!(provider.base_url.as_deref(), Some(url.as_str()));
        assert_eq!(provider.key, SecretMask { set: true, hint: Some("…1234".into()) });
        assert!(!provider.cloud);
        assert!(!serde_json::to_string(&brain.view()).unwrap().contains("sk-test-key"));
        brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "small-model"}})), None).unwrap();
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.model.as_str(), slot.provider.as_str(), slot.cloud), ("small-model", "custom-openai", false));
        assert_eq!(
            brain.slot(ModelProfile::Smart).unwrap().model,
            "small-model",
            "the smart profile follows the fast one"
        );
        // A model of its own apart from the profiles (the workshop agent's): that provider's, that model.
        let own = brain.slot_of(&provider.id, "big-model").unwrap();
        assert_eq!((own.model.as_str(), own.provider.as_str()), ("big-model", "custom-openai"));
        assert!(brain.slot_of("gone", "big-model").is_none(), "a provider that is gone: the caller's profile answers");
        let status = brain.status();
        assert_eq!(status.source, BrainOrigin::Panel);
        assert_eq!(status.models, BrainModels { fast: "small-model".into(), smart: "small-model".into() });
        assert_eq!(brain.description(), "small-model via Свой, OpenAI-совместимый (panel)");
        let request = LlmRequest {
            system: "s".into(),
            messages: vec![LlmMessage::User("q".into())],
            model: Some(slot.model.clone()),
            ..LlmRequest::default()
        };
        let _: Vec<_> = slot.client.stream(request, CancellationToken::new()).collect().await;
        let (_, headers) = service.chats.lock().unwrap().last().cloned().unwrap();
        assert_eq!(headers["authorization"], "Bearer sk-test-key-1234");
    }

    /// Fix 33 of docs/plans/continuous-talk-b9-fixes.md: a service's list is asked again by itself, once a day; the
    /// news goes out only when it changed, and a failure keeps the old list for the next try.
    #[tokio::test]
    async fn the_lists_of_models_are_asked_again_once_a_day() {
        let (_service, url) = service().await;
        let (brain, _) = brain();
        let key = |key: &str| input(json!({"preset": "custom-openai", "baseUrl": url, "key": key}));
        let id = brain.add(&key("sk-wrong-key-0000"), None).unwrap().id;
        let models = || brain.view().providers[0].models.clone();
        let start = chrono::Utc::now();
        brain.refresh_lists(start).await;
        assert!(models().is_empty(), "refused: nothing kept");
        brain.update(&id, &input(json!({"key": "sk-test-key-1234"})), None).unwrap();
        brain.refresh_lists(start + chrono::Duration::hours(1)).await;
        assert_eq!(models(), ["big-model", "small-model"], "asked again at the next hour");

        let forget = || {
            brain.db.with(|c| c.execute("UPDATE llm_providers SET models = '[\"old\"]'", [])).unwrap();
            brain.reload().unwrap();
        };
        forget();
        brain.refresh_lists(start + chrono::Duration::hours(20)).await;
        assert_eq!(models(), ["old"], "not twice a day");
        brain.refresh_lists(start + chrono::Duration::hours(26)).await;
        assert_eq!(models(), ["big-model", "small-model"]);
    }

    #[tokio::test]
    async fn checks_a_provider_its_chat_models_the_time_to_the_first_word_whether_it_calls_tools() {
        let (_service, url) = service().await;
        let (brain, _) = brain();
        let provider = brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        let check = brain.check(&provider.id, Some(&json!("big-model"))).await.unwrap();
        assert!(check.ok, "{check:?}");
        assert_eq!(check.model.as_deref(), Some("big-model"));
        assert_eq!(check.tools, Some(true));
        assert!(check.first_word_ms.is_some());
        assert_eq!(brain.view().providers[0].models, vec!["big-model", "small-model"]);
        assert_eq!(brain.view().providers[0].check.as_ref(), Some(&check));
        brain.update(&provider.id, &input(json!({"key": "sk-wrong-key-0000"})), None).unwrap();
        let refused = brain.models(&provider.id).await.unwrap_err();
        assert!(refused.to_string().contains("401"), "{refused}");
    }

    #[tokio::test]
    async fn a_provider_of_decision_models_offers_them_apart_and_never_as_a_chat_model() {
        let (brain, _) = brain();
        let provider = brain.add(&input(json!({"preset": "typesafe", "key": "ts-test-key-1234"})), None).unwrap();
        assert_eq!(provider.base_url.as_deref(), Some("https://api.typesafe.ai/v1"));
        assert!(provider.models.is_empty() && provider.cloud && provider.needs_key);
        // The versioned names are offered before its service was ever asked: an alias can move.
        assert_eq!(provider.decision_models, ["jev-1.16.0", "jev-1.14.0"]);
        assert!(provider.decision_added.is_empty());
        assert!(brain.decides(&provider.id, "jev-1.16.0") && !brain.decides(&provider.id, "gpt-5"));
        assert!(!brain.decides("nobody", "jev-1.16.0"));

        // It answers no profile: not the fast, the smart or the backup one, whatever the name.
        for profile in ["fast", "smart", "backup"] {
            let pick = object(json!({profile: {"provider": provider.id, "model": "jev-1.16.0"}}));
            let refused = brain.choose(&pick, None).unwrap_err();
            assert!(refused.message.contains("модель решений"), "{refused}");
        }
        assert!(brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "x"}})), None).is_err());
        assert!(brain.view().choice.fast.is_none());

        // Asked as a decision model with the provider's own key; a name that is not one of its models is nobody.
        let decider = brain.decider(&provider.id, "jev-1.16.0").expect("its decision model");
        assert_eq!((decider.provider.as_str(), decider.model.as_str()), (provider.id.as_str(), "jev-1.16.0"));
        assert!(decider.cloud && decider.title == "TypeSafe");
        assert!(brain.decider(&provider.id, "jev-0").is_none() && brain.decider("nobody", "jev-1.16.0").is_none());

        // A name added by hand stands beside them, once, and stays through a change of the card.
        let named = [" jev-1.13.0 ".to_string(), "jev-1.13.0".to_string(), String::new(), "jev-1.16.0".to_string()];
        let view = brain.set_decision_models(&provider.id, &named, None).unwrap();
        assert_eq!(view.decision_added, ["jev-1.13.0", "jev-1.16.0"]);
        assert_eq!(view.decision_models, ["jev-1.16.0", "jev-1.14.0", "jev-1.13.0"]);
        let renamed = brain.update(&provider.id, &input(json!({"title": "Решения", "options": {}})), None).unwrap();
        assert_eq!(renamed.decision_models, ["jev-1.16.0", "jev-1.14.0", "jev-1.13.0"]);
        assert!(brain.decides(&provider.id, "jev-1.13.0"));
        let none = brain.set_decision_models(&provider.id, &[], None).unwrap();
        assert!(none.decision_added.is_empty() && !brain.decides(&provider.id, "jev-1.13.0"));
        let many: Vec<String> = (0..=DECISIONS_ADDED_MAX).map(|n| format!("m{n}")).collect();
        assert!(brain.set_decision_models(&provider.id, &many, None).is_err());

        // A provider with no decision models takes none.
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0000"})), None).unwrap();
        assert!(claude.decision_models.is_empty());
        let refused = brain.set_decision_models(&claude.id, &["jev-1.16.0".to_string()], None).unwrap_err();
        assert!(refused.message.contains("нет моделей решений"), "{refused}");
        assert!(brain.set_decision_models("nobody", &[], None).is_err());
        assert!(serde_json::to_value(brain.view().providers.last().unwrap()).unwrap().get("decisionModels").is_none());
    }

    #[tokio::test]
    async fn a_model_server_decides_with_the_models_named_by_hand_and_a_probe_asks_one_question() {
        use crate::dialog::llm::decisions::tests::stub;
        let (stub, url) = stub().await;
        let (brain, _) = brain();
        let provider = brain.add(&input(json!({"preset": "custom-openai", "baseUrl": url})), None).unwrap();
        // A server at an address of one's own tells a decision model from no other: none until one is named.
        assert!(provider.decision_models.is_empty() && brain.decider(&provider.id, "tev1").is_none());
        brain.set_decision_models(&provider.id, &["tev1".to_string()], None).unwrap();
        assert!(brain.decides(&provider.id, "tev1"));
        // Its chat models may still be chosen: only the named one is a decision model.
        brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "chat-model"}})), None).unwrap();
        assert!(brain.choose(&object(json!({"smart": {"provider": provider.id, "model": "tev1"}})), None).is_err());

        *stub.answer.lock().unwrap() = (
            200,
            json!({
                "model": "tev1",
                "answers": {"check": {"type": "choice", "choice": "yes", "probabilities": {"yes": 0.9, "no": 0.1}}},
                "usage": {"input_tokens": 40, "output_tokens": 1}
            }),
        );
        let decider = brain.decider(&provider.id, "tev1").expect("the named model decides");
        assert!(!decider.cloud);
        let request = Decision {
            model: decider.model.clone(),
            state: vec![("phrase".into(), json!("да"))],
            questions: vec![Asked::named("check", "Yes or no?", &["yes".into(), "no".into()])],
        };
        let decided = decider.client.decide(request, CancellationToken::new()).await.unwrap();
        assert_eq!(decided.of("check").unwrap(), &vec![("yes".to_string(), 0.9), ("no".to_string(), 0.1)]);
        assert_eq!(stub.asked.lock().unwrap()[0].0, "/v1/systemone");
        // The same client until the card or the key changes.
        let again = brain.decider(&provider.id, "tev1").unwrap();
        assert!(Arc::ptr_eq(&decider.client, &again.client));
        brain.update(&provider.id, &input(json!({"key": "another-key-0000"})), None).unwrap();
        assert!(!Arc::ptr_eq(&decider.client, &brain.decider(&provider.id, "tev1").unwrap().client));

        // «Проверить» of a provider that has decision models only: its list, one small question, the time it took.
        let (row, settings) = brain.paired(&provider.id).unwrap();
        let only = Decides { dialect: decisions::Dialect::Systemone, only: true, lists: true, suggested: &[] };
        let check = brain.check_decider(&row, &settings, only, Some(&json!("tev1"))).await.unwrap();
        assert!(check.ok && check.first_word_ms.is_some() && check.tools.is_none(), "{check:?}");
        assert_eq!(check.model.as_deref(), Some("tev1"));
        assert_eq!(brain.view().providers[0].decision_models, ["jev-latest", "jev-preview", "tev1"]);
        // An answer that is not a decision model's is said so, and a refusal in the service's words.
        *stub.answer.lock().unwrap() = (200, json!({"answers": {}}));
        let unread = brain.check_decider(&row, &settings, only, Some(&json!("tev1"))).await.unwrap();
        assert!(!unread.ok && unread.problem.as_deref().is_some_and(|problem| problem.contains("модели решений")));
        *stub.answer.lock().unwrap() = (404, json!({"error": "model 'tev1' not found"}));
        let missing = brain.check_decider(&row, &settings, only, Some(&json!("tev1"))).await.unwrap();
        assert!(!missing.ok && missing.problem.is_some(), "{missing:?}");
    }

    #[tokio::test]
    async fn keeps_a_provider_that_answers_now_and_takes_its_key_with_it_when_it_goes() {
        let (_service, url) = service().await;
        let (brain, secrets) = brain();
        let provider = brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "small-model"}})), None).unwrap();
        let busy = brain.remove(&provider.id, None).unwrap_err();
        assert!(busy.message.contains("сейчас отвечает"), "{busy}");
        brain.choose(&object(json!({"fast": null})), None).unwrap();
        assert_eq!(brain.status().source, BrainOrigin::Env);
        brain.remove(&provider.id, None).unwrap();
        assert!(secrets.ids("llm:").is_empty());
        assert!(brain.view().providers.is_empty());
    }

    #[tokio::test]
    async fn addresses_yandexgpt_models_through_the_folder_and_shows_them_short() {
        let (brain, _) = brain();
        let provider = brain
            .add(&input(json!({"preset": "yandexgpt", "key": "AQVN-test-key-5678", "options": {"folder": "b1gfolder", "extra": "x"}})), None)
            .unwrap();
        assert_eq!(provider.options, BTreeMap::from([("folder".to_string(), "b1gfolder".to_string())]));
        assert_eq!(provider.base_url.as_deref(), Some("https://llm.api.cloud.yandex.net/v1"));
        brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "yandexgpt/latest"}})), None).unwrap();
        assert_eq!(brain.slot(ModelProfile::Fast).unwrap().model, "gpt://b1gfolder/yandexgpt/latest");
        assert_eq!(brain.status().models.fast, "yandexgpt/latest");
    }

    #[tokio::test]
    async fn refuses_what_it_cannot_use() {
        let (brain, _) = brain();
        assert!(brain.add(&input(json!({"preset": "nope"})), None).unwrap_err().message.contains("Неизвестный"));
        assert!(brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": "ftp://x"})), None)
            .unwrap_err()
            .message
            .contains("http"));
        assert!(brain
            .add(&input(json!({"preset": "custom-openai"})), None)
            .unwrap_err()
            .message
            .contains("Укажите адрес"));
        let missing = brain.choose(&object(json!({"fast": {"provider": "missing", "model": "m"}})), None).unwrap_err();
        assert!(missing.message.contains("нет"), "{missing}");
        assert!(brain.choose(&object(json!({"effort": "extreme"})), None).unwrap_err().message.contains("Глубина"));
        assert_eq!(
            brain.update("missing", &input(json!({})), None).unwrap_err().status,
            axum::http::StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn a_claude_provider_without_its_own_key_sends_nothing_though_the_environment_has_one() {
        let (brain, _) = brain_with(dialog_config(&[("ANTHROPIC_API_KEY", "environment-key")]));
        let hits = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = hits.clone();
        let app = axum::Router::new().fallback(move |headers: Headers| {
            let seen = seen.clone();
            async move {
                seen.lock().unwrap().push(format!("{headers:?}"));
                axum::http::StatusCode::NOT_FOUND
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let provider = brain.add(&input(json!({"preset": "custom-anthropic", "baseUrl": url})), None).unwrap();
        let check = brain.check(&provider.id, Some(&json!("claude-haiku-5-5"))).await.unwrap();
        assert_eq!(check.problem.as_deref(), Some("Нет ключа."), "{check:?}");
        assert!(hits.lock().unwrap().is_empty(), "nothing went out");
    }

    #[test]
    fn says_what_went_wrong_in_the_owners_words_and_orders_models_as_people_read_them() {
        let (brain, secrets) = brain();
        secrets.set("llm:x:key", Some("sk-secret-value-1")).unwrap();
        let problem = |text: &str| brain.problem_of(&anyhow!("{text}"));
        assert_eq!(problem("no API key: add it to the provider in the panel"), "Нет ключа.");
        assert_eq!(problem("Anthropic rejected the API key"), "Ключ не принят.");
        assert_eq!(problem("HTTP 401: nope"), "Ключ не принят.");
        assert_eq!(problem("Anthropic does not know the model: 404 {}"), "Модель или адрес не найдены.");
        assert_eq!(problem("HTTP 429: slow down"), "Сервис отказал: лимит или пустой счёт.");
        assert_eq!(problem("cannot reach http://x/v1/models: connection refused"), "Адрес не отвечает.");
        assert_eq!(problem("Claude сейчас недоступен: нет связи с Anthropic."), "Адрес не отвечает.");
        assert_eq!(problem("Claude is unavailable now: cannot reach Anthropic."), "Адрес не отвечает.");
        assert_eq!(problem("Claude сейчас недоступен: Anthropic не ответил вовремя."), "Не ответил за 20 секунд.");
        assert_eq!(problem("Claude is unavailable now: Anthropic did not answer in time."), "Не ответил за 20 секунд.");
        assert_eq!(problem("Request was aborted."), "Не ответил за 20 секунд.");
        assert_eq!(problem("odd sk-secret-value-1"), "Ошибка: odd •••");
        let mut models =
            vec!["b-model".to_string(), "Qwen/Qwen3".into(), "meta/llama".into(), "a_model".into(), "a-model".into()];
        models.sort_by(|a, b| locale_cmp(a, b));
        assert_eq!(models, vec!["a_model", "a-model", "b-model", "meta/llama", "Qwen/Qwen3"]);
    }

    #[test]
    fn a_failure_over_a_key_names_the_provider_whose_key_it_is() {
        let words = |text: &str, name: &str| {
            let error = whose_key(anyhow!("{text}"), name);
            assert_eq!(error.to_string(), text, "the journal keeps the error itself");
            error.downcast_ref::<SpokenFailure>().map(|failure| failure.phrase.clone())
        };
        let refused = |name: &str| Some(format!("Сервис {name} не принял ключ. Проверьте его в настройках модели."));
        assert_eq!(words("Anthropic rejected the API key", "Claude"), refused("Claude"));
        assert_eq!(words("HTTP 401: nope", "OpenRouter"), refused("OpenRouter"));
        assert_eq!(
            words("no API key: add it to the provider in the panel", "Gemini").as_deref(),
            Some("Для сервиса Gemini нет ключа. Добавьте его в настройках модели.")
        );
        assert_eq!(words("HTTP 400: API key not valid. Please pass a valid API key.", "Gemini"), refused("Gemini"));
        assert_eq!(words("HTTP 429: slow down", "OpenAI"), None);
        assert_eq!(words("HTTP 400: invalid schema: unknown key «parts»", "OpenAI"), None);
        assert_eq!(words("HTTP 403: the model is not open to this project", "OpenAI"), None);
        let limit = SpokenFailure { phrase: "Лимит.".into(), detail: "HTTP 403: limit".into(), held: None };
        let kept = whose_key(anyhow::Error::new(limit), "ChatGPT");
        assert_eq!(kept.downcast_ref::<SpokenFailure>().unwrap().phrase, "Лимит.");
    }

    #[test]
    fn a_key_never_outlives_its_provider_to_reach_the_next_one_under_its_id() {
        let (brain, secrets) = brain();
        let home = json!({"preset": "custom-openai", "baseUrl": "http://10.0.0.5:8080/v1", "key": "sk-first-key-1111"});
        let first = brain.add(&input(home), None).unwrap();
        // Gone between what this service holds and the table (another request, a removal that failed half-way):
        // the row is not there, its key and the held row are.
        brain.db.with(|c| c.execute("DELETE FROM llm_providers WHERE id = ?1", params![first.id])).unwrap();
        let gone = brain.update(&first.id, &input(json!({"key": "sk-moved-key-2222"})), None).unwrap_err();
        assert_eq!(gone.status, axum::http::StatusCode::NOT_FOUND);
        assert_eq!(
            secrets.get("llm:custom-openai:key").as_deref(),
            Some("sk-first-key-1111"),
            "an update of nothing writes no key"
        );
        // The next provider takes the id back, never the key left under it.
        let next =
            brain.add(&input(json!({"preset": "custom-openai", "baseUrl": "http://10.0.0.6:8080/v1"})), None).unwrap();
        assert_eq!(next.id, first.id);
        assert_eq!(next.key, SecretMask { set: false, hint: None });
        assert!(secrets.ids("llm:").is_empty());
    }

    /// One key serves a service's voice and its chat (docs/plans/audio-providers.md): the safe has it once.
    #[test]
    fn the_key_the_voice_goes_by_is_the_providers_too_and_stays_when_it_goes() {
        let (brain, secrets) = brain();
        let speaks = |service: &str| {
            let voice = json!({ "voice": { "service": service } });
            brain.settings.set(&crate::settings::definitions::CLOUD_SPEECH, &voice, None).unwrap();
        };
        secrets.set("llm:openai:key", Some("sk-voice-key-4444")).unwrap();
        speaks("openai");
        let openai = brain.add(&input(json!({"preset": "openai"})), None).unwrap();
        assert_eq!((openai.key.hint.as_deref(), openai.key_stays), (Some("…4444"), true));
        brain.remove(&openai.id, None).unwrap();
        assert_eq!(secrets.get("llm:openai:key").as_deref(), Some("sk-voice-key-4444"));
        // Another service speaks now: the key is the provider's alone, and goes with it.
        speaks("gemini");
        let openai = brain.add(&input(json!({"preset": "openai"})), None).unwrap();
        assert!(openai.key.set && !openai.key_stays);
        brain.remove(&openai.id, None).unwrap();
        assert!(secrets.get("llm:openai:key").is_none());
    }

    #[test]
    fn an_update_writes_only_what_it_names() {
        let (brain, _) = brain();
        let home = json!({"preset": "custom-openai", "title": "Дома", "baseUrl": "http://10.0.0.5:8080/v1"});
        let provider = brain.add(&input(home), None).unwrap();
        // Another change landed after the held rows were read.
        brain
            .db
            .with(|c| {
                c.execute(
                    "UPDATE llm_providers SET title = 'Дача', base_url = 'http://10.0.0.9:8080/v1' WHERE id = ?1",
                    params![provider.id],
                )
            })
            .unwrap();
        let keyed = brain.update(&provider.id, &input(json!({"key": "sk-home-key-3333"})), None).unwrap();
        assert_eq!(
            (keyed.title.as_str(), keyed.base_url.as_deref()),
            ("Дача", Some("http://10.0.0.9:8080/v1")),
            "a key changes neither the title nor the address"
        );
        assert_eq!(keyed.key.hint.as_deref(), Some("…3333"));
        let moved = brain.update(&provider.id, &input(json!({"baseUrl": "http://10.0.0.7:8080/v1"})), None).unwrap();
        assert_eq!((moved.title.as_str(), moved.base_url.as_deref()), ("Дача", Some("http://10.0.0.7:8080/v1")));
        let renamed = brain.update(&provider.id, &input(json!({"title": null})), None).unwrap();
        assert_eq!(renamed.title, "Свой, OpenAI-совместимый", "a title given empty is the preset's");
        assert_eq!(renamed.base_url.as_deref(), Some("http://10.0.0.7:8080/v1"));
    }

    #[test]
    fn concurrent_changes_leave_no_key_without_its_provider() {
        let (brain, secrets) = brain();
        let brain = Arc::new(brain);
        let workers: Vec<_> = (0..4)
            .map(|worker| {
                let brain = brain.clone();
                std::thread::spawn(move || {
                    for round in 0..25 {
                        if worker % 2 == 0 {
                            let _ = brain.remove("custom-openai", None);
                            let url = format!("http://10.0.{worker}.{round}:8080/v1");
                            let key = format!("sk-added-{worker}-{round}");
                            let _ =
                                brain.add(&input(json!({"preset": "custom-openai", "baseUrl": url, "key": key})), None);
                        } else {
                            let key = format!("sk-updated-{worker}-{round}");
                            let _ = brain.update("custom-openai", &input(json!({"key": key})), None);
                        }
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        let mut ids = brain.ids().unwrap();
        for secret in secrets.ids("llm:") {
            let owner = secret.trim_start_matches("llm:").trim_end_matches(":key");
            assert!(ids.iter().any(|id| id == owner), "{secret} outlived its provider: {ids:?}");
        }
        let mut held: Vec<String> = brain.view().providers.into_iter().map(|provider| provider.id).collect();
        held.sort();
        ids.sort();
        assert_eq!(held, ids, "what is held is what is stored");
    }

    #[test]
    fn keeps_the_providers_it_holds_when_they_cannot_be_read_and_says_so() {
        use axum::http::StatusCode;
        let (brain, _) = brain();
        let home = json!({"preset": "custom-openai", "baseUrl": "http://10.0.0.5:8080/v1", "key": "sk-home-key-1234"});
        let provider = brain.add(&input(home), None).unwrap();
        brain.choose(&object(json!({"fast": {"provider": provider.id, "model": "home-model"}})), None).unwrap();
        let rename = |from: &str, to: &str| {
            brain.db.with(|c| c.execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))).unwrap();
        };
        rename("llm_providers", "llm_providers_away");
        assert_eq!(brain.reload().unwrap_err().status, StatusCode::INTERNAL_SERVER_ERROR);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), ("custom-openai", "home-model"), "not .env");
        assert_eq!(brain.status().source, BrainOrigin::Panel);
        let update = brain.update(&provider.id, &input(json!({"title": "Дача"})), None).unwrap_err();
        assert_eq!(update.status, StatusCode::INTERNAL_SERVER_ERROR);
        let add = brain.add(&input(json!({"preset": "ollama"})), None).unwrap_err();
        assert_eq!(add.status, StatusCode::INTERNAL_SERVER_ERROR);
        rename("llm_providers_away", "llm_providers");
        // A choice that cannot be read is an error too, never «nothing chosen».
        rename("settings", "settings_away");
        assert!(brain.reload().is_err());
        assert_eq!(brain.status().source, BrainOrigin::Panel);
        rename("settings_away", "settings");
        brain.reload().unwrap();
        assert_eq!(brain.slot(ModelProfile::Fast).unwrap().provider, "custom-openai");
    }

    #[test]
    fn does_not_start_on_providers_it_cannot_read() {
        let db = Arc::new(Db::memory());
        db.with(|c| c.execute_batch("ALTER TABLE llm_providers RENAME TO llm_providers_away")).unwrap();
        let events = EventBus::new();
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        assert!(BrainService::new(dialog_config(&[]), db, settings, secrets, events).is_err());
    }

    // The helpers' models (docs/plans/home-and-helpers.md, stage 4).

    /// The helpers as a test sets them: what «Мозг» reads of them, and the reaches the regulator keeps in.
    #[derive(Default)]
    pub struct FakeHelpers {
        pub list: Mutex<Vec<ModelHelper>>,
        pub shut: Mutex<Vec<Reach>>,
        /// The device chosen for thinking («Где работает»).
        pub chosen: Mutex<Option<String>>,
    }

    impl FakeHelpers {
        pub(crate) fn set(&self, list: Vec<ModelHelper>) {
            *self.list.lock().unwrap() = list;
        }

        pub(crate) fn up(&self, id: &str, up: bool) {
            for helper in self.list.lock().unwrap().iter_mut().filter(|helper| helper.id == id) {
                helper.up = up;
                helper.state = if up { HelperState::Up } else { HelperState::Down };
            }
        }

        pub(crate) fn shut(&self, reaches: &[Reach]) {
            *self.shut.lock().unwrap() = reaches.to_vec();
        }

        pub(crate) fn choose(&self, device: Option<&str>) {
            *self.chosen.lock().unwrap() = device.map(str::to_string);
        }
    }

    impl ModelHelpers for FakeHelpers {
        fn model_helpers(&self) -> Vec<ModelHelper> {
            self.list.lock().unwrap().clone()
        }

        fn lets(&self, reach: Reach) -> bool {
            !self.shut.lock().unwrap().contains(&reach)
        }

        fn chosen_device(&self) -> Option<String> {
            self.chosen.lock().unwrap().clone()
        }
    }

    /// A plain helper at home whose model is asked at `url` with the fake service's key; read, on the line or not. A
    /// helper on the line has its list asked in the background: only a stand-in on 127.0.0.1 is ever on the line.
    pub fn model_helper(id: &str, name: &str, url: &str, up: bool) -> ModelHelper {
        ModelHelper {
            id: id.into(),
            name: name.into(),
            kind: HelperKind::Home,
            base_url: url.into(),
            key: Some("sk-test-key-1234".into()),
            reach: Reach::Home,
            up,
            state: if up { HelperState::Up } else { HelperState::Down },
            via: None,
            read: true,
            linked: false,
            provider: None,
            builtin: false,
        }
    }

    /// «Мозг» knowing the test's helpers.
    pub fn with_helpers() -> (Arc<BrainService>, Arc<FakeHelpers>, Arc<SecretsService>) {
        let (brain, secrets) = brain();
        let helpers = Arc::new(FakeHelpers::default());
        brain.set_helpers(helpers.clone());
        (Arc::new(brain), helpers, secrets)
    }

    /// The row of a helper's model.
    fn row_of(brain: &BrainService, helper: &str) -> Option<ProviderView> {
        brain.view().providers.into_iter().find(|row| row.helper.as_ref().is_some_and(|whose| whose.id == helper))
    }

    fn choose(brain: &BrainService, choice: Value) {
        brain.choose(&object(choice), None).unwrap();
    }

    /// A provider's address as the table stores it: what an earlier version reads.
    fn stored_url(brain: &BrainService, id: &str) -> Option<String> {
        brain
            .db
            .with(|c| c.query_row("SELECT base_url FROM llm_providers WHERE id = ?1", [id], |row| row.get(0)))
            .unwrap()
    }

    /// A model's list as «Обновить» would leave it.
    fn listed(brain: &BrainService, id: &str, models: &[&str]) {
        brain
            .db
            .with(|c| {
                c.execute("UPDATE llm_providers SET models = ?2 WHERE id = ?1", params![id, json!(models).to_string()])
            })
            .unwrap();
        brain.reload().unwrap();
    }

    fn question() -> LlmRequest {
        LlmRequest { system: "s".into(), messages: vec![LlmMessage::User("q".into())], ..LlmRequest::default() }
    }

    /// What a slot's client says: its words when it fails with them.
    async fn said(slot: &ModelSlot) -> Result<String, String> {
        let request = LlmRequest { model: Some(slot.model.clone()), ..question() };
        let mut text = String::new();
        let mut events = slot.client.stream(request, CancellationToken::new());
        while let Some(event) = events.next().await {
            match event {
                Ok(LlmEvent::Text(piece)) => text.push_str(&piece),
                Ok(_) => {}
                Err(error) => {
                    return Err(error.downcast_ref::<SpokenFailure>().map(|f| f.phrase.clone()).unwrap_or_default())
                }
            }
        }
        Ok(text)
    }

    /// The `brain.changed` events of these kinds seen so far.
    fn changes(events: &mut tokio::sync::broadcast::Receiver<Arc<GatewayEvent>>, change: &str) -> usize {
        let mut count = 0;
        while let Ok(event) = events.try_recv() {
            if matches!(&*event, GatewayEvent::BrainChanged { change: seen, .. } if seen == change) {
                count += 1;
            }
        }
        count
    }

    #[tokio::test]
    async fn each_helper_with_a_model_has_its_provider_and_the_old_one_takes_its_name() {
        let (brain, helpers, secrets) = with_helpers();
        let route = "http://192.168.1.20:7780/home/v1/llm";
        let old = brain
            .add(
                &input(json!({"preset": "custom-openai", "title": "Модель на компьютере", "baseUrl": route, "key": "vgw_old"})),
                None,
            )
            .unwrap();
        choose(&brain, json!({"fast": {"provider": old.id, "model": "home"}}));
        let mut events = brain.events.subscribe();
        // At home, not on the line: nothing is asked of it here.
        helpers.set(vec![ModelHelper {
            key: Some("vgw_home".into()),
            ..model_helper("home-computer", "Компьютер дома", route, false)
        }]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").expect("the old row is the computer's now");
        assert_eq!((row.id.as_str(), row.preset.as_str()), (old.id.as_str(), "helper"), "the same row, its id kept");
        assert_eq!(row.title, "Модель: Компьютер дома");
        assert_eq!(row.base_url.as_deref(), Some(route), "today's address: a station rolled back still reaches it");
        assert_eq!(secrets.get(&format!("llm:{}:key", old.id)).as_deref(), Some("vgw_home"), "the helper's key now");
        assert_eq!(
            row.options,
            BTreeMap::from([("helper".into(), "home-computer".into()), ("reach".into(), "home".into())])
        );
        assert_eq!(brain.view().choice.fast.unwrap().provider, old.id, "the choice points at it still");
        assert_eq!(changes(&mut events, "helper.model"), 1);

        // A linked helper beside it: a row of its own, with neither its bridge nor its token stored.
        let bridge = ModelHelper {
            kind: HelperKind::Own,
            reach: Reach::Mine,
            linked: true,
            key: Some("bridge-token".into()),
            ..model_helper("own-1", "Мой сервер", "http://127.0.0.1:7800/via/own-1/home/v1/llm", false)
        };
        helpers.set(vec![helpers.model_helpers()[0].clone(), bridge]);
        brain.keep_helper_models().unwrap();
        let linked = row_of(&brain, "own-1").expect("its own row");
        assert_eq!((linked.title.as_str(), linked.base_url.as_deref()), ("Модель: Мой сервер", None));
        assert_eq!(stored_url(&brain, &linked.id).as_deref(), Some(HELPER_NO_ADDRESS), "the stand-in in the table");
        assert!(!linked.key.set && secrets.get(&format!("llm:{}:key", linked.id)).is_none());
        assert!(linked.cloud, "one's own server is out of the house");
        assert_eq!(linked.helper.as_ref().unwrap().kind, HelperKind::Own);
        // Nothing changed: nothing written, no event.
        brain.keep_helper_models().unwrap();
        assert_eq!(changes(&mut events, "helper.model"), 1);
    }

    /// The rollback risk of the helpers' rows (docs/plans/home-and-helpers.md, stage 4): a version from before the
    /// helpers (0.14.0, 83b585db: `settings_of` asks the row's address, else its preset's, else OpenAI's) knows no
    /// preset `helper`, so a row without an address would send a chosen question to api.openai.com. A row an earlier
    /// build of the helpers stored so takes the stand-in at the start; this version reads it as none and asks a helper's
    /// row without an address nowhere — at the stand-in, a closed port on the device itself.
    #[test]
    fn a_helpers_row_without_an_address_takes_the_stand_in_never_openais() {
        let (brain, _) = brain();
        let options = json!({"helper": "own-1", "reach": "mine"}).to_string();
        brain
            .db
            .with(|c| {
                c.execute(
                    "INSERT INTO llm_providers (id, preset, kind, title, base_url, options, created_at, updated_at)
                     VALUES ('helper-own-1', 'helper', 'openai', 'Модель: Мой сервер', NULL, ?1, 'now', 'now')",
                    params![options],
                )
            })
            .unwrap();
        let again = BrainService::new(
            brain.config.clone(),
            brain.db.clone(),
            brain.settings.clone(),
            brain.secrets.clone(),
            brain.events.clone(),
        )
        .unwrap();
        assert_eq!(stored_url(&again, "helper-own-1").as_deref(), Some(HELPER_NO_ADDRESS), "what 0.14.0 would ask");
        let url = url::Url::parse(HELPER_NO_ADDRESS).unwrap();
        assert_eq!((url.host_str(), url.port()), (Some("127.0.0.1"), Some(9)), "a closed port on the device itself");
        let (rows, _) = again.snapshot();
        let row = rows.iter().find(|row| row.id == "helper-own-1").unwrap();
        assert_eq!(row.base_url, None, "here the stand-in is no address");
        // Asked before the helpers are known, or with its helper gone: at the stand-in, never at OpenAI's.
        for seen in [Seen::default(), Seen { known: true, ..Seen::default() }] {
            assert_eq!(again.settings_of(row, &seen).base_url.as_deref(), Some(HELPER_NO_ADDRESS));
        }
    }

    #[tokio::test]
    async fn a_helper_renamed_moved_or_gone_takes_its_provider_along_unless_it_answers() {
        let (brain, helpers, secrets) = with_helpers();
        helpers.set(vec![model_helper("home-a", "Кабинет", "http://192.168.1.20:7780/home/v1/llm", false)]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-a").unwrap();
        assert_eq!(row.title, "Модель: Кабинет");

        helpers.set(vec![ModelHelper {
            key: Some("vgw_new_key".into()),
            ..model_helper("home-a", "Мастерская", "http://192.168.1.21:7780/home/v1/llm", false)
        }]);
        brain.keep_helper_models().unwrap();
        let moved = row_of(&brain, "home-a").unwrap();
        assert_eq!(moved.id, row.id);
        assert_eq!(moved.title, "Модель: Мастерская");
        assert_eq!(moved.base_url.as_deref(), Some("http://192.168.1.21:7780/home/v1/llm"));
        assert_eq!(secrets.get(&format!("llm:{}:key", row.id)).as_deref(), Some("vgw_new_key"));

        // Gone while a choice answers with it: kept, said off, its name as it was — without the gone helper's address
        // and key, which would travel on in every package.
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        helpers.set(Vec::new());
        brain.keep_helper_models().unwrap();
        let kept = row_of(&brain, "home-a").expect("kept while it answers");
        assert_eq!((kept.title.as_str(), kept.helper.unwrap().state), ("Модель: Мастерская", HelperState::Off));
        assert_eq!((kept.base_url, kept.key.set), (None, false));
        assert_eq!(stored_url(&brain, &row.id).as_deref(), Some(HELPER_NO_ADDRESS), "the gone helper's address goes");
        assert!(secrets.ids("llm:").is_empty());
        // Its helper gone, it is the person's to remove like any other: not while it answers.
        let refused = brain.remove(&row.id, None).unwrap_err();
        assert_eq!(refused.message, "Этот провайдер сейчас отвечает. Сначала выберите другую модель.");
        // Another model answers: it goes.
        choose(&brain, json!({"fast": null}));
        brain.keep_helper_models().unwrap();
        assert!(row_of(&brain, "home-a").is_none());
        // Back in the list: its row comes back under its id, with its address and key.
        helpers.set(vec![ModelHelper {
            key: Some("vgw_new_key".into()),
            ..model_helper("home-a", "Мастерская", "http://192.168.1.21:7780/home/v1/llm", false)
        }]);
        brain.keep_helper_models().unwrap();
        let back = row_of(&brain, "home-a").unwrap();
        assert_eq!((back.id.as_str(), back.key.set), (row.id.as_str(), true));
        // Gone again and kept by nothing but the person's «Удалить»: it goes.
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        helpers.set(Vec::new());
        brain.keep_helper_models().unwrap();
        choose(&brain, json!({"fast": null}));
        brain.remove(&row.id, None).unwrap();
        assert!(row_of(&brain, "home-a").is_none());
        assert!(secrets.ids("llm:").is_empty());
        // A helper not read yet gets no row, and keeps the one it has.
        helpers.set(vec![ModelHelper {
            read: false,
            ..model_helper("home-b", "Б", "http://192.168.1.22:7780/home/v1/llm", false)
        }]);
        brain.keep_helper_models().unwrap();
        assert!(row_of(&brain, "home-b").is_none(), "not before its first look says it has one");
    }

    /// A service out of its limit: every chat gets `429` with a long `Retry-After` (until a time). Counts them.
    async fn out_of_limit() -> (Arc<std::sync::atomic::AtomicUsize>, String) {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = asked.clone();
        let app = axum::Router::new().fallback(move || {
            let counted = counted.clone();
            async move {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let error = r#"{"error":{"code":"rate_limit_exceeded","message":"x"}}"#;
                (axum::http::StatusCode::TOO_MANY_REQUESTS, [("retry-after", "22080")], error).into_response()
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (asked, url)
    }

    /// docs/plans/provider-limits.md: the chosen model's limit runs out — the backup takes over and says so once; from
    /// then on the backup answers at once, no request goes to the paused provider; without a backup the words say when
    /// to try again, and the station learns it is a limit.
    #[tokio::test]
    async fn a_provider_out_of_its_limit_gives_way_to_the_backup_at_once_said_once() {
        use std::sync::atomic::Ordering as Atomic;
        let (asked, limited_url) = out_of_limit().await;
        let (at_spare, spare_url) = service().await;
        let (brain, _) = brain();
        let limited = brain
            .add(&input(json!({"preset": "custom-openai", "title": "Облако", "baseUrl": limited_url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        let spare = brain
            .add(&input(json!({"preset": "custom-openai", "title": "Запас", "baseUrl": spare_url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        choose(
            &brain,
            json!({"fast": {"provider": limited.id, "model": "big-model"}, "backup": {"provider": spare.id, "model": "small-model"}}),
        );
        // An app's text (not a spoken answer): the chosen model refuses, the backup writes — no word of the limit.
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(slot.provider, limited.id);
        let refused = said(&slot).await.unwrap_err();
        assert!(refused.starts_with("Слишком много запросов к Облако. Попробуйте "), "{refused}");
        assert_eq!(said(&slot.backup.as_ref().unwrap().slot).await.as_deref(), Ok("Да."));
        assert_eq!(asked.load(Atomic::SeqCst), 1);

        // Paused. The next question a person asked: the backup at once, and it says why first — once.
        let slot = BrainSource::spoken_slot(&brain, ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.backup.is_none()), (spare.id.as_str(), true));
        let first = said(&slot).await.unwrap();
        assert!(first.starts_with("Слишком много запросов к Облако. "), "{first}");
        assert!(first.contains("отвечает Запас.") && first.ends_with("Да."), "{first}");
        let slot = BrainSource::spoken_slot(&brain, ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await.as_deref(), Ok("Да."), "said once a pause");
        assert_eq!(said(&brain.slot(ModelProfile::Fast).unwrap()).await.as_deref(), Ok("Да."));
        assert_eq!(
            (asked.load(Atomic::SeqCst), at_spare.chats.lock().unwrap().len()),
            (1, 4),
            "none to the paused one"
        );
        let now = brain.now(ModelProfile::Fast);
        assert_eq!(now.state, Answering::Fallback);
        assert!(now.reason.as_deref().is_some_and(|reason| reason.starts_with("Слишком много запросов к Облако.")));
        assert!(
            BrainService::limit(&brain, ModelProfile::Fast).is_none(),
            "the backup answers: no limit for the station"
        );
        let view = brain.view();
        let card = view.providers.iter().find(|provider| provider.id == limited.id).unwrap();
        assert_eq!(card.limit.as_ref().map(|limit| limit.reason), Some(crate::dialog::llm::limits::LimitReason::Later));

        // No backup: the words, at once, and the station knows it is a limit.
        choose(&brain, json!({"backup": null}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(slot.provider, WORDS_PROVIDER);
        let words = said(&slot).await.unwrap_err();
        assert!(words.starts_with("Слишком много запросов к Облако. Попробуйте "), "{words}");
        assert_eq!(asked.load(Atomic::SeqCst), 1);
        assert!(!BrainSource::reachable(&brain, ModelProfile::Fast));
        assert!(BrainService::limit(&brain, ModelProfile::Fast).is_some());
        // The person's answer about Alice is kept with the choice.
        assert_eq!(BrainSource::on_limit(&brain), OnLimit::Ask);
        BrainSource::set_on_limit(&brain, OnLimit::Alice);
        assert_eq!(BrainSource::on_limit(&brain), OnLimit::Alice);
        assert_eq!(brain.view().choice.on_limit, OnLimit::Alice);
    }

    #[tokio::test]
    async fn a_chosen_model_at_a_helper_that_is_away_gives_way_to_the_backup_at_once() {
        let (at_helper, helper_url) = service().await;
        let (at_spare, spare_url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper("home-computer", "Компьютер дома", &helper_url, true)]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        let spare = brain
            .add(&input(json!({"preset": "custom-openai", "title": "Запас", "baseUrl": spare_url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        choose(
            &brain,
            json!({"fast": {"provider": row.id, "model": "small-model"}, "backup": {"provider": spare.id, "model": "big-model"}}),
        );
        // On the line: its model answers, the backup behind it.
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.title.as_str()), (row.id.as_str(), "Модель: Компьютер дома"));
        assert_eq!(slot.backup.as_ref().unwrap().slot.provider, spare.id);
        assert_eq!(brain.now(ModelProfile::Fast).state, Answering::Ready);

        // Away: the backup answers at once, nothing behind it; not a request goes to the helper.
        helpers.up("home-computer", false);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), (spare.id.as_str(), "big-model"));
        assert!(slot.backup.is_none());
        assert_eq!(said(&slot).await.as_deref(), Ok("Да."));
        assert_eq!((at_helper.chats.lock().unwrap().len(), at_spare.chats.lock().unwrap().len()), (0, 1));
        let now = brain.now(ModelProfile::Fast);
        assert_eq!(
            (now.state, now.provider.as_deref(), now.title.as_deref(), now.reason.as_deref()),
            (Answering::Fallback, Some(spare.id.as_str()), Some("Запас"), Some("Компьютер дома не на связи"))
        );
        assert!(BrainSource::reachable(&*brain, ModelProfile::Fast));
    }

    #[tokio::test]
    async fn without_a_backup_the_next_helper_with_a_model_answers() {
        let (at_b, b_url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![
            model_helper("home-a", "А", "http://192.168.1.20:7780/home/v1/llm", false),
            // On the line, but no model known for it: passed by.
            model_helper("home-c", "В", "http://127.0.0.1:9/v1", false),
            model_helper("home-b", "Б", &b_url, true),
        ]);
        brain.keep_helper_models().unwrap();
        helpers.up("home-c", true);
        let (a, b) = (row_of(&brain, "home-a").unwrap().id, row_of(&brain, "home-b").unwrap().id);
        listed(&brain, &b, &["big-model", "small-model"]);
        choose(&brain, json!({"fast": {"provider": a, "model": "small-model"}}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(
            (slot.provider.as_str(), slot.model.as_str()),
            (b.as_str(), "small-model"),
            "the chosen model, it has it"
        );
        assert!(slot.backup.is_none());
        assert_eq!(said(&slot).await.as_deref(), Ok("Да."));
        assert_eq!(at_b.chats.lock().unwrap().len(), 1);
        choose(&brain, json!({"fast": {"provider": a, "model": "home"}}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), (b.as_str(), "big-model"), "else the first it lists");
        let now = brain.now(ModelProfile::Fast);
        assert_eq!(
            (now.state, now.helper.as_deref(), now.reason.as_deref()),
            (Answering::Fallback, Some("home-b"), Some("А не на связи"))
        );
    }

    /// «Где работает» (docs/plans/one-interface.md, stage 10): a model of the home goes to the device chosen for
    /// thinking while it gives a model — the same model when it has it —, and back to the chosen row when it is away.
    /// A cloud model is not moved.
    #[tokio::test]
    async fn a_home_model_goes_to_the_device_chosen_for_thinking_while_it_is_up() {
        let (_at_b, b_url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![
            model_helper("home-a", "А", "http://127.0.0.1:9/v1", true),
            model_helper("home-b", "Б", &b_url, true),
        ]);
        brain.keep_helper_models().unwrap();
        let (a, b) = (row_of(&brain, "home-a").unwrap().id, row_of(&brain, "home-b").unwrap().id);
        listed(&brain, &a, &["small-model"]);
        listed(&brain, &b, &["big-model", "small-model"]);
        choose(&brain, json!({"fast": {"provider": a, "model": "small-model"}}));
        assert_eq!(brain.now(ModelProfile::Fast).helper.as_deref(), Some("home-a"), "none chosen: as picked");
        helpers.choose(Some("home-b"));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), (b.as_str(), "small-model"), "the same model there");
        let now = brain.now(ModelProfile::Fast);
        assert_eq!((now.state, now.helper.as_deref()), (Answering::Ready, Some("home-b")));
        // Away: the chosen row answers as before the choice.
        helpers.up("home-b", false);
        assert_eq!(brain.now(ModelProfile::Fast).helper.as_deref(), Some("home-a"));
        helpers.up("home-b", true);
        // A device not giving a model at all, or one the regulator keeps in, changes nothing either.
        helpers.choose(Some("home-z"));
        assert_eq!(brain.now(ModelProfile::Fast).helper.as_deref(), Some("home-a"));
        // A cloud model is no model of the home: it stays where it is.
        helpers.choose(Some("home-b"));
        let cloud = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap().id;
        choose(&brain, json!({"fast": {"provider": cloud, "model": "claude-haiku-5-5"}}));
        let now = brain.now(ModelProfile::Fast);
        assert_eq!((now.provider.as_deref(), now.helper.as_deref()), (Some(cloud.as_str()), None));
    }

    #[tokio::test]
    async fn without_a_backup_or_a_helper_the_words_come_at_once() {
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper(
            "home-computer",
            "Компьютер дома",
            "http://192.168.1.20:7780/home/v1/llm",
            false,
        )]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.title.as_str(), slot.cloud), ("words", "нет модели на связи", false));
        assert!(slot.backup.is_none());
        let words = "Компьютер дома не на связи, а запасной модели нет.";
        let events: Vec<_> = tokio::time::timeout(
            Duration::from_secs(1),
            slot.client.stream(question(), CancellationToken::new()).collect::<Vec<_>>(),
        )
        .await
        .expect("at once, not after a connection's ten seconds");
        assert_eq!(events.len(), 1);
        let failure = events.into_iter().next().unwrap().unwrap_err();
        assert_eq!(failure.downcast_ref::<SpokenFailure>().unwrap().phrase, words);
        assert!(
            !BrainSource::reachable(&*brain, ModelProfile::Fast)
                && !BrainSource::reachable(&*brain, ModelProfile::Smart)
        );
        assert!(brain.reachable_slot(ModelProfile::Fast).is_none());
        let now = brain.now(ModelProfile::Fast);
        assert_eq!((now.state, now.provider, now.reason.as_deref()), (Answering::Off, None, Some(words)));
        assert!(BrainSource::slot_of(&*brain, &row.id, "home").is_none(), "the workshop's own pick falls back too");
    }

    /// «Выход в интернет» (src/egress) refuses a cloud now — its VPN does not answer, or no connection fits —: it stands
    /// in for nobody (the merge with main, review of 16.11). The gateway does not take it as its own backup; a backup
    /// the person chose does not answer in the away helper's place: the next helper with a model does, else the words
    /// at once — and no model may be asked, so the station in «Вместе» gives the question to Alice rather than say
    /// «VPN не отвечает». Its VPN up again, it stands in again.
    #[tokio::test]
    async fn a_cloud_whose_vpn_does_not_answer_stands_in_for_nobody() {
        use std::sync::atomic::{AtomicBool, Ordering as Atomic};
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![
            model_helper("home-computer", "Компьютер дома", "http://192.0.2.20:7780/home/v1/llm", false),
            model_helper("home-b", "Кабинет", "http://192.0.2.21:7780/home/v1/llm", false),
        ]);
        brain.keep_helper_models().unwrap();
        let (row, other) = (row_of(&brain, "home-computer").unwrap(), row_of(&brain, "home-b").unwrap());
        listed(&brain, &other.id, &["home"]);
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        let down = Arc::new(AtomicBool::new(true));
        {
            let (down, claude) = (down.clone(), claude.id.clone());
            brain.set_refusals(Arc::new(move |provider| provider == claude && down.load(Atomic::SeqCst)));
        }
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.note.unwrap().kind), (None, "backupNeeded"), "not the refused cloud");
        down.store(false, Atomic::SeqCst);
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup.map(|pick| pick.provider), Some(claude.id.clone()), "its VPN answers");

        // The computer away, the backup's VPN silent: the words at once, no model to ask.
        down.store(true, Atomic::SeqCst);
        let words = "Компьютер дома не на связи, а запасная модель недоступна: VPN не отвечает.";
        let now = brain.now(ModelProfile::Fast);
        assert_eq!((now.state, now.provider, now.reason.as_deref()), (Answering::Off, None, Some(words)));
        assert!(!BrainSource::reachable(&*brain, ModelProfile::Fast), "the station gives the question to Alice");
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err(words.to_string()));
        assert!(!BrainSource::in_cloud(&*brain).unwrap(), "the words leave nothing");

        // Another helper with a model on the line: it answers in the computer's place.
        helpers.up("home-b", true);
        let now = brain.now(ModelProfile::Fast);
        assert_eq!((now.state, now.helper.as_deref()), (Answering::Fallback, Some("home-b")));
        helpers.up("home-b", false);

        // The VPN answers again: the backup at once.
        down.store(false, Atomic::SeqCst);
        let now = brain.now(ModelProfile::Fast);
        assert_eq!(
            (now.state, now.provider.as_deref(), now.reason.as_deref()),
            (Answering::Fallback, Some(claude.id.as_str()), Some("Компьютер дома не на связи"))
        );
        assert!(BrainSource::reachable(&*brain, ModelProfile::Fast));
    }

    #[tokio::test]
    async fn the_regulator_shuts_a_cloud_backup_and_the_words_say_so() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper(
            "home-computer",
            "Компьютер дома",
            "http://192.168.1.20:7780/home/v1/llm",
            false,
        )]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        let local = brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": url, "key": "sk-test-key-1234"})), None)
            .unwrap();
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        helpers.shut(&[Reach::Mine, Reach::Foreign]);
        let words_of = |slot: &ModelSlot| (slot.provider == "words").then(|| slot.client.clone());
        // The main model at home and on the line: words behind it, not the cloud.
        choose(
            &brain,
            json!({"fast": {"provider": local.id, "model": "small-model"}, "backup": {"provider": claude.id, "model": "claude-haiku-5-5"}}),
        );
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(slot.provider, local.id);
        let behind = slot.backup.as_ref().map(|backup| backup.slot.clone()).unwrap();
        assert!(words_of(&behind).is_some());
        assert_eq!(
            said(&behind).await,
            Err("Модель не ответила, а облака сейчас закрыты — запасная модель не ответит.".into())
        );
        // The main model's helper away: the words at once.
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(
            said(&slot).await,
            Err("Компьютер дома не на связи, а облака сейчас закрыты — запасная модель не ответит.".into())
        );
        // The main model a cloud: never asked.
        choose(&brain, json!({"fast": {"provider": claude.id, "model": "claude-haiku-5-5"}, "backup": null}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err("Модель в облаке, а облака сейчас закрыты.".into()));
        assert_eq!(brain.now(ModelProfile::Fast).state, Answering::Off);
        // The clouds let out again: Claude answers, nothing behind it.
        helpers.shut(&[]);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.backup.is_none()), (claude.id.as_str(), true));
    }

    #[tokio::test]
    async fn a_model_at_a_helper_on_the_line_carries_words_when_nothing_else_could_answer() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper("home-computer", "Компьютер дома", &url, true)]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        choose(&brain, json!({"fast": {"provider": row.id, "model": "small-model"}}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(slot.provider, row.id);
        let behind = slot.backup.as_ref().unwrap().slot.clone();
        assert_eq!(said(&behind).await, Err("Компьютер дома: модель не ответила, а запасной нет.".into()));
        assert!(BrainSource::reachable(&*brain, ModelProfile::Fast));
        assert!(brain.reachable_slot(ModelProfile::Fast).unwrap().backup.is_none(), "words are no model to reach");
        assert_eq!(brain.now(ModelProfile::Fast).helper.as_deref(), Some("home-computer"));
    }

    /// W6 and W3: a model at home on the line carries words behind it while its backup's helper is away; with both
    /// helpers away the words name them both.
    #[tokio::test]
    async fn the_words_name_the_backups_helper_away_behind_or_beside_the_chosen_one() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![
            model_helper("home-a", "Кабинет", &url, true),
            model_helper("home-b", "Мастерская", "http://192.168.1.21:7780/home/v1/llm", false),
        ]);
        brain.keep_helper_models().unwrap();
        let (a, b) = (row_of(&brain, "home-a").unwrap().id, row_of(&brain, "home-b").unwrap().id);
        choose(
            &brain,
            json!({"fast": {"provider": a, "model": "small-model"}, "backup": {"provider": b, "model": "big-model"}}),
        );
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(slot.provider, a);
        let behind = slot.backup.as_ref().unwrap().slot.clone();
        assert_eq!(said(&behind).await, Err("Модель не ответила, а Мастерская с запасной моделью не на связи.".into()));

        helpers.up("home-a", false);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err("Ни Кабинет, ни Мастерская сейчас не на связи.".into()));
        assert_eq!(brain.now(ModelProfile::Fast).state, Answering::Off);
    }

    /// A backup on the chosen model's own helper — a small model there for a big one that fails to load — stands
    /// behind it while the helper is on the line, and is no backup while the helper is away: W1, not «neither A nor A»;
    /// «Мозг» asks for another, and the gateway never puts its own in place of the person's.
    #[tokio::test]
    async fn a_backup_on_the_chosen_models_own_helper_is_away_with_it() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper("home-computer", "Компьютер дома", &url, true)]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap().id;
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        choose(
            &brain,
            json!({"fast": {"provider": row, "model": "qwen3:8b"}, "backup": {"provider": row, "model": "qwen3:1.7b"}}),
        );
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        let behind = &slot.backup.as_ref().unwrap().slot;
        assert_eq!((behind.provider.as_str(), behind.model.as_str()), (row.as_str(), "qwen3:1.7b"));
        assert_eq!(brain.view().note.map(|note| note.kind), Some("backupNeeded"), "it is away with the main one");

        helpers.up("home-computer", false);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err("Компьютер дома не на связи, а запасной модели нет.".into()));
        assert_eq!(
            brain.now(ModelProfile::Fast).reason.as_deref(),
            Some("Компьютер дома не на связи, а запасной модели нет.")
        );
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup.unwrap().model, "qwen3:1.7b", "the person's backup stays");
    }

    /// A helper's row has its helper's id (`helper-<entry>`): a pick that outlives its row — the memory's, the
    /// workshop's, an app's — never passes to another helper's model whose row came later, and finds its own helper's
    /// row again when that helper comes back.
    #[tokio::test]
    async fn a_helpers_row_has_its_helpers_id_and_never_passes_to_another_helper() {
        let (brain, helpers, _) = with_helpers();
        let a = model_helper("home-a", "Кабинет", "http://192.168.1.20:7780/home/v1/llm", false);
        helpers.set(vec![a.clone()]);
        brain.keep_helper_models().unwrap();
        assert_eq!(row_of(&brain, "home-a").unwrap().id, "helper-home-a");
        // Switched off — nothing in «Мозг» answers with it; a memory's pick does not keep it —, then another added.
        helpers.set(Vec::new());
        brain.keep_helper_models().unwrap();
        helpers.set(vec![model_helper("own-b", "Сервер", "http://192.168.1.21:7780/home/v1/llm", false)]);
        brain.keep_helper_models().unwrap();
        assert_eq!(row_of(&brain, "own-b").unwrap().id, "helper-own-b");
        assert_eq!(brain.pick_of("helper-home-a", "qwen2.5").err(), Some(None), "the old pick finds no model at all");
        // Switched on again: the old pick is its model again.
        helpers.set(vec![model_helper("own-b", "Сервер", "http://192.168.1.21:7780/home/v1/llm", false), a]);
        brain.keep_helper_models().unwrap();
        assert_eq!(row_of(&brain, "home-a").unwrap().id, "helper-home-a");
        assert_eq!(brain.pick_of("helper-home-a", "qwen2.5").err(), Some(Some("Кабинет не на связи".into())));
    }

    /// A list asked in the background that fails — the helper's model server not up yet, a key not taken — is asked
    /// again at the next occasion, so «the next helper» does not pass that helper by for the rest of the start.
    #[tokio::test]
    async fn a_list_that_could_not_be_had_is_asked_again_at_the_next_occasion() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![ModelHelper { key: Some("not-taken".into()), ..model_helper("home-b", "Б", &url, true) }]);
        brain.keep_helper_models().unwrap();
        let row = brain.snapshot().0.into_iter().find(|row| row.helper() == Some("home-b")).unwrap();
        let asked = (row.id.clone(), row.created_at.clone());
        let mut waited = 0;
        while brain.listed.lock().unwrap().contains(&asked) {
            assert!(waited < 500, "the failed request lets the row go");
            tokio::time::sleep(Duration::from_millis(10)).await;
            waited += 1;
        }
        assert!(row_of(&brain, "home-b").unwrap().models.is_empty());

        helpers.set(vec![model_helper("home-b", "Б", &url, true)]);
        brain.keep_helper_models().unwrap();
        let mut waited = 0;
        while row_of(&brain, "home-b").unwrap().models.is_empty() {
            assert!(waited < 500, "asked again, and listed");
            tokio::time::sleep(Duration::from_millis(10)).await;
            waited += 1;
        }
        assert_eq!(row_of(&brain, "home-b").unwrap().models, ["big-model", "small-model"]);
        assert!(brain.listed.lock().unwrap().contains(&asked), "listed: not asked again this start");
    }

    /// The default backup's start: the main model on a helper, the helper's row made.
    fn on_a_helper() -> (Arc<BrainService>, Arc<FakeHelpers>, Arc<SecretsService>) {
        let (brain, helpers, secrets) = with_helpers();
        helpers.set(vec![model_helper(
            "home-computer",
            "Компьютер дома",
            "http://192.168.1.20:7780/home/v1/llm",
            false,
        )]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        choose(&brain, json!({"fast": {"provider": row.id, "model": "home"}}));
        (brain, helpers, secrets)
    }

    #[tokio::test]
    async fn the_gateway_sets_a_fast_cloud_backup_when_the_main_model_is_a_helpers_and_says_so() {
        let (brain, _helpers, _) = on_a_helper();
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        assert_eq!(brain.view().note, None, "one can be taken: nothing to ask of the person");
        let mut events = brain.events.subscribe();
        brain.keep_backup();
        let view = brain.view();
        assert_eq!(
            view.choice.backup,
            Some(BrainPick { provider: claude.id.clone(), model: "claude-sonnet-5-6".into() })
        );
        assert_eq!(view.choice.backup_by, Some(BackupBy::Gateway));
        let note = view.note.unwrap();
        assert_eq!(note.kind, "backupAuto");
        assert!(
            note.text.contains("claude-sonnet-5-6 (Claude)") && note.text.contains("могут стоить денег"),
            "{}",
            note.text
        );
        assert_eq!(serde_json::to_value(&view.choice).unwrap()["backupBy"], "gateway");
        assert_eq!(changes(&mut events, "backup.auto"), 1);
        brain.keep_backup();
        assert_eq!(changes(&mut events, "backup.auto"), 0, "set once");
        // A gateway whose settings the computer keeps takes the computer's choice.
        let (brain, _helpers, _) = on_a_helper();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        brain.set_owner(Arc::new(|| false));
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup, None);
    }

    #[tokio::test]
    async fn a_main_model_elsewhere_in_the_home_gets_no_default_backup() {
        let (brain, _helpers, _) = with_helpers();
        let nas = brain
            .add(&input(json!({"preset": "custom-openai", "baseUrl": "http://192.168.1.50:11434/v1"})), None)
            .unwrap();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        choose(&brain, json!({"fast": {"provider": nas.id, "model": "llama"}}));
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.note), (None, None));
    }

    #[tokio::test]
    async fn a_hint_counts_only_by_its_exact_name() {
        let (brain, _helpers, _) = on_a_helper();
        let openai = brain.add(&input(json!({"preset": "openai", "key": "sk-openai-test-0001"})), None).unwrap();
        listed(&brain, &openai.id, &["codex-mini-latest", "gpt-5.4-mini-2026-03", "gpt-5.5-pro"]);
        brain.keep_backup();
        let view = brain.view();
        assert_eq!(view.choice.backup, None, "no part of a name is guessed");
        assert_eq!(view.note.unwrap().kind, "backupNeeded");
        listed(&brain, &openai.id, &["gpt-5.4-mini", "gpt-5.4-mini-2026-03"]);
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup.unwrap().model, "gpt-5.4-mini");

        let (brain, _helpers, _) = on_a_helper();
        let gemini = brain.add(&input(json!({"preset": "gemini", "key": "gemini-test-key-0001"})), None).unwrap();
        listed(&brain, &gemini.id, &["models/gemini-2.5-flash", "models/gemini-2.5-pro"]);
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup.unwrap().model, "models/gemini-2.5-flash", "the listed id is stored");
    }

    #[tokio::test]
    async fn openrouter_without_hints_asks_for_a_backup() {
        let (brain, _helpers, _) = on_a_helper();
        let router = brain.add(&input(json!({"preset": "openrouter", "key": "sk-or-test-0001"})), None).unwrap();
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup, None);
        listed(&brain, &router.id, &["anthropic/claude-haiku-5-5", "openai/gpt-5-mini"]);
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.note.unwrap().kind), (None, "backupNeeded"));
    }

    #[tokio::test]
    async fn a_backup_the_person_took_away_is_not_set_again() {
        let (brain, _helpers, _) = on_a_helper();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        brain.keep_backup();
        assert!(brain.view().choice.backup.is_some());
        choose(&brain, json!({"backup": null}));
        assert_eq!(brain.view().choice.backup_by, Some(BackupBy::Declined));
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.note), (None, None), "the person decided");
        // A backup the person picks is theirs.
        let claude = view.providers.iter().find(|row| row.preset == "claude").unwrap().id.clone();
        choose(&brain, json!({"backup": {"provider": claude, "model": "claude-sonnet-5-5"}}));
        assert_eq!(brain.view().choice.backup_by, None);
    }

    #[tokio::test]
    async fn let_the_gateway_choose_hands_the_backup_back_to_it() {
        let (brain, _helpers, _) = on_a_helper();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        // «не нужна», then «пусть выберет шлюз» (owner's decision 18): the refusal goes, the gateway chooses again.
        choose(&brain, json!({"backup": null}));
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.choice.backup_by), (None, Some(BackupBy::Declined)));
        choose(&brain, json!({"backup": "auto"}));
        assert_eq!(brain.view().choice.backup_by, None, "nobody declines any more");
        brain.keep_backup();
        let view = brain.view();
        assert_eq!(view.choice.backup_by, Some(BackupBy::Gateway));
        let taken = view.choice.backup.clone().expect("the gateway chose a backup");
        // «Пусть выберет шлюз» again: its own pick goes too, and it chooses anew — the same model while it qualifies.
        choose(&brain, json!({"backup": "auto"}));
        assert_eq!(brain.view().choice.backup, None);
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup.as_ref(), view.choice.backup_by), (Some(&taken), Some(BackupBy::Gateway)));
        // A person's backup goes back to the gateway too.
        let claude = view.providers.iter().find(|row| row.preset == "claude").unwrap().id.clone();
        choose(&brain, json!({"backup": {"provider": claude, "model": "claude-sonnet-5-5"}}));
        assert_eq!(brain.view().choice.backup_by, None);
        choose(&brain, json!({"backup": "auto"}));
        assert_eq!(brain.view().choice.backup, None);
        brain.keep_backup();
        assert_eq!(brain.view().choice.backup, Some(taken));
        // The view says that this gateway takes "auto": for the backup, and for the fast and the smart model, off here.
        let choice = serde_json::to_value(brain.view().choice).unwrap();
        assert_eq!(
            (&choice["autoBackup"], &choice["autoFast"], &choice["autoSmart"]),
            (&json!(true), &json!(false), &json!(false))
        );
    }

    /// «Выбирать самому» (docs/plans/one-interface.md, stage 10): the gateway takes the fast and the smart model of the
    /// first account whose service names them, keeps them while that account answers, takes another when it goes; a
    /// person's own pick turns it off for that model.
    #[tokio::test]
    async fn choosing_by_itself_takes_the_models_an_account_names_and_keeps_them() {
        let (brain, _) = brain();
        // Nothing by keys yet: «auto» is kept with nothing to take, and the .env model answers.
        let view = brain.choose(&object(json!({"fast": "auto", "smart": "auto"})), None).unwrap();
        assert!(view.choice.auto_fast && view.choice.auto_smart);
        assert_eq!((view.choice.fast, view.choice.smart), (None, None));
        // A server at home without a key is no account to take.
        brain.add(&input(json!({"preset": "ollama"})), None).unwrap();
        // An account whose service names its models: taken.
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap().id;
        brain.keep_auto();
        let view = brain.view();
        assert_eq!(view.choice.fast, Some(BrainPick { provider: claude.clone(), model: "claude-sonnet-5-6".into() }));
        assert_eq!(view.choice.smart, Some(BrainPick { provider: claude.clone(), model: "claude-opus-5-6".into() }));
        let shown = serde_json::to_value(&view.choice).unwrap();
        assert_eq!((&shown["autoFast"], &shown["autoSmart"]), (&json!(true), &json!(true)));
        assert_eq!(brain.status().profiles.fast.unwrap().model, "claude-sonnet-5-6", "it answers");
        // An account later in the panel's order takes nothing while the first answers.
        let openai = brain.add(&input(json!({"preset": "openai", "key": "sk-test-key-1234"})), None).unwrap().id;
        listed(&brain, &openai, &["gpt-5", "gpt-5.4-mini"]);
        brain.keep_auto();
        assert_eq!(brain.view().choice.fast.unwrap().provider, claude);
        // The account goes: the gateway's own pick holds nothing back, and the next account that names a model is
        // taken; it names no smart one, so the smart follows the fast.
        brain.remove(&claude, None).unwrap();
        let view = brain.view();
        let mini = BrainPick { provider: openai.clone(), model: "gpt-5.4-mini".into() };
        assert_eq!((view.choice.fast.as_ref(), view.choice.smart.as_ref()), (Some(&mini), Some(&mini)));
        // A person's own pick is theirs: the gateway no longer keeps that model, and it holds its provider back.
        let view = brain.choose(&object(json!({"smart": {"provider": openai, "model": "gpt-5"}})), None).unwrap();
        assert!(view.choice.auto_fast && !view.choice.auto_smart);
        assert_eq!(view.choice.smart.unwrap().model, "gpt-5");
        assert_eq!(brain.remove(&openai, None).unwrap_err().status, axum::http::StatusCode::CONFLICT);
        // Stored and read again as it was.
        let stored = brain.settings.peek(&BRAIN).unwrap().unwrap();
        assert!(stored.auto_fast && !stored.auto_smart);
    }

    /// The models a service names for «Выбирать самому»: its own word from its sign-in, the preset's suggestion while its
    /// list holds it, a fast model of the preset by its exact id.
    #[test]
    fn a_service_names_its_models_by_its_own_word_then_the_presets() {
        let row = |preset: &str, options: &[(&str, &str)], models: &[&str]| ProviderRow {
            id: preset.into(),
            preset: preset.into(),
            kind: ProviderKind::OpenAi,
            title: preset.into(),
            base_url: None,
            options: options.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
            models: models.iter().map(|model| model.to_string()).collect(),
            last_check: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let duowave =
            row("duowave", &[(DEFAULTS_FAST, "dw-fast"), (DEFAULTS_SMART, "dw-smart")], &["dw-fast", "dw-smart"]);
        assert_eq!(named_model(&duowave, ModelProfile::Fast).as_deref(), Some("dw-fast"));
        assert_eq!(named_model(&duowave, ModelProfile::Smart).as_deref(), Some("dw-smart"));
        assert_eq!(named_model(&row("duowave", &[], &["dw-fast"]), ModelProfile::Fast), None, "no word: none");
        assert_eq!(named_model(&row("claude", &[], &[]), ModelProfile::Smart).as_deref(), Some("claude-opus-5-6"));
        let listed = |models: &[&str]| named_model(&row("claude", &[], models), ModelProfile::Smart);
        assert_eq!(listed(&["claude-haiku-5-5"]), None, "no Opus in the list");
        // The newest of the advised line, by its number and not by its letters; a dated copy is no newer version.
        assert_eq!(listed(&["claude-opus-5-5", "claude-opus-4-8"]).as_deref(), Some("claude-opus-5-5"));
        let ahead = ["claude-opus-5-6", "claude-opus-5-10", "claude-opus-5-6-20261101", "claude-sonnet-6"];
        assert_eq!(listed(&ahead).as_deref(), Some("claude-opus-5-10"));
        assert_eq!(line_of("gpt-6.1-terra"), ("gpt-#-terra".into(), vec![6, 1]));
        assert_eq!(line_of("openai/gpt-oss-20b"), ("openai/gpt-oss-20b".into(), vec![]));
        let gemini = row("gemini", &[], &["models/gemini-2.5-pro", "models/gemini-2.5-flash"]);
        assert_eq!(named_model(&gemini, ModelProfile::Fast).as_deref(), Some("models/gemini-2.5-flash"));
        assert_eq!(named_model(&gemini, ModelProfile::Smart), None);
        assert_eq!(named_model(&row("openrouter", &[], &["any/model"]), ModelProfile::Fast), None);
    }

    #[tokio::test]
    async fn the_gateways_own_backup_goes_with_its_provider_and_a_persons_stays_theirs() {
        let (brain, _helpers, _) = on_a_helper();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        let openai = brain.add(&input(json!({"preset": "openai", "key": "sk-test-openai-0001"})), None).unwrap();
        listed(&brain, &openai.id, &["gpt-5.4-mini", "gpt-5"]);
        brain.keep_backup();
        let first = brain.view().choice.backup.expect("the gateway chose a backup");
        // Removing the provider of the gateway's own pick is not refused: the pick goes with it, and the gateway
        // chooses again among the clouds left.
        brain.remove(&first.provider, None).unwrap();
        assert_eq!(brain.view().choice.backup, None);
        brain.keep_backup();
        let view = brain.view();
        let next = view.choice.backup.expect("another cloud stands in");
        assert_ne!(next.provider, first.provider);
        assert_eq!(view.choice.backup_by, Some(BackupBy::Gateway));
        // A person's backup stays theirs: its provider is not removed until they change it.
        choose(&brain, json!({"backup": {"provider": next.provider, "model": next.model}}));
        let refused = brain.remove(&next.provider, None).unwrap_err();
        assert_eq!(refused.status, axum::http::StatusCode::CONFLICT);
        assert!(refused.message.contains("«пусть выберет хаб»"), "{}", refused.message);
        assert!(brain.view().choice.backup.is_some());
    }

    #[tokio::test]
    async fn no_default_backup_while_the_regulator_keeps_clouds_shut() {
        let (brain, helpers, _) = on_a_helper();
        brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        helpers.shut(&[Reach::Foreign]);
        brain.keep_backup();
        let view = brain.view();
        assert_eq!(view.choice.backup, None);
        assert_eq!(view.note.unwrap().kind, "backupClosed");
    }

    #[tokio::test]
    async fn a_cloud_main_model_gets_no_default_backup() {
        let (brain, _helpers, _) = with_helpers();
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        brain.add(&input(json!({"preset": "openai", "key": "sk-openai-test-0001"})), None).unwrap();
        choose(&brain, json!({"fast": {"provider": claude.id, "model": "claude-sonnet-5-5"}}));
        brain.keep_backup();
        let view = brain.view();
        assert_eq!((view.choice.backup, view.note), (None, None));
    }

    #[tokio::test]
    async fn slot_of_a_helper_away_falls_back_to_the_profile() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper("home-computer", "Компьютер дома", &url, true)]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap();
        assert_eq!(BrainSource::slot_of(&*brain, &row.id, "small-model").unwrap().provider, row.id);
        helpers.up("home-computer", false);
        assert!(BrainSource::slot_of(&*brain, &row.id, "small-model").is_none());
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        assert!(BrainSource::slot_of(&*brain, &claude.id, "claude-haiku-5-5").is_some());
        helpers.shut(&[Reach::Foreign]);
        assert!(BrainSource::slot_of(&*brain, &claude.id, "claude-haiku-5-5").is_none(), "kept in by the regulator");
    }

    /// The stage-3 follow-up: a row a choice answers with stays when its helper is switched off, removed or kept out by
    /// the regulator — and is never asked then, while «Где сейчас» says nobody gives the model.
    #[tokio::test]
    async fn a_chosen_row_whose_helper_is_switched_off_removed_or_kept_out_is_never_asked() {
        let (at_helper, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        let own = ModelHelper {
            kind: HelperKind::Own,
            reach: Reach::Mine,
            ..model_helper("own-1", "Мой сервер", &url, true)
        };
        helpers.set(vec![own.clone()]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "own-1").unwrap();
        choose(&brain, json!({"fast": {"provider": row.id, "model": "small-model"}}));
        assert_eq!(said(&brain.slot(ModelProfile::Fast).unwrap()).await.as_deref(), Ok("Да."));
        assert_eq!(at_helper.chats.lock().unwrap().len(), 1);

        // Kept out by «Только дома».
        helpers.shut(&[Reach::Mine, Reach::Foreign]);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err("Модель в облаке, а облака сейчас закрыты.".into()));
        // Switched off, or removed: gone from the helpers, the row kept while it answers.
        helpers.shut(&[]);
        helpers.set(Vec::new());
        brain.keep_helper_models().unwrap();
        assert!(row_of(&brain, "own-1").is_some());
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(said(&slot).await, Err("Мой сервер не на связи, а запасной модели нет.".into()));
        assert_eq!(at_helper.chats.lock().unwrap().len(), 1, "never asked again");
        assert_eq!(brain.now(ModelProfile::Fast).state, Answering::Off);
    }

    /// Two model servers of this computer (stage 6) are two, each looked at by itself: the one a choice points at
    /// closed, the other stands in as the backup; both closed, one sentence says so.
    #[tokio::test]
    async fn two_model_servers_of_this_computer_stand_in_for_each_other() {
        let (brain, helpers, _) = with_helpers();
        let ollama =
            brain.add(&input(json!({"preset": "ollama", "baseUrl": "http://127.0.0.1:11434/v1"})), None).unwrap();
        let lmstudio =
            brain.add(&input(json!({"preset": "lmstudio", "baseUrl": "http://127.0.0.1:1234/v1"})), None).unwrap();
        let server = |row: &ProviderView, up: bool| ModelHelper {
            provider: Some(row.id.clone()),
            builtin: true,
            key: None,
            ..model_helper("self", "Этот компьютер", row.base_url.as_deref().unwrap(), up)
        };
        helpers.set(vec![server(&ollama, false), server(&lmstudio, true)]);
        let pick = |row: &ProviderView, model: &str| json!({"provider": row.id, "model": model});
        choose(&brain, json!({"fast": pick(&ollama, "llama"), "backup": pick(&lmstudio, "qwen")}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), (lmstudio.id.as_str(), "qwen"), "no wait, no words");
        assert_eq!(brain.now(ModelProfile::Fast).reason.as_deref(), Some(BUILTIN_AWAY));
        assert_eq!(brain.view().note, None, "a backup on another server of this computer is a backup");

        helpers.set(vec![server(&ollama, false), server(&lmstudio, false)]);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!(
            said(&slot).await,
            Err("Ни основная, ни запасная модель на этом компьютере сейчас не отвечают.".into())
        );
    }

    /// A model server of this computer on the line says its own failure, as before the helpers (a model not pulled
    /// there: Ollama's own words), without a backup: neither another server's model in its place nor the helpers'
    /// words. Closed — its look — another server of this computer answers at once; a backup on a closed one is said so.
    #[tokio::test]
    async fn a_model_server_of_this_computer_on_the_line_says_its_own_failure() {
        let (brain, helpers, _) = with_helpers();
        let ollama =
            brain.add(&input(json!({"preset": "ollama", "baseUrl": "http://127.0.0.1:11434/v1"})), None).unwrap();
        let lmstudio =
            brain.add(&input(json!({"preset": "lmstudio", "baseUrl": "http://127.0.0.1:1234/v1"})), None).unwrap();
        listed(&brain, &lmstudio.id, &["qwen2.5-7b"]);
        let server = |row: &ProviderView, up: bool| ModelHelper {
            provider: Some(row.id.clone()),
            builtin: true,
            key: None,
            ..model_helper("self", "Этот компьютер", row.base_url.as_deref().unwrap(), up)
        };
        helpers.set(vec![server(&ollama, true), server(&lmstudio, true)]);
        let pick = |row: &ProviderView, model: &str| json!({"provider": row.id, "model": model});
        choose(&brain, json!({"fast": pick(&ollama, "llama3.1")}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.backup.is_none()), (ollama.id.as_str(), true), "nothing behind it");

        helpers.set(vec![server(&ollama, false), server(&lmstudio, true)]);
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        assert_eq!((slot.provider.as_str(), slot.model.as_str()), (lmstudio.id.as_str(), "qwen2.5-7b"));

        helpers.set(vec![server(&ollama, true), server(&lmstudio, false)]);
        choose(&brain, json!({"fast": pick(&ollama, "llama3.1"), "backup": pick(&lmstudio, "qwen2.5-7b")}));
        let slot = brain.slot(ModelProfile::Fast).unwrap();
        let behind = slot.backup.as_ref().unwrap().slot.clone();
        assert_eq!(said(&behind).await, Err("Модель не ответила, а запасная модель сейчас не отвечает.".into()));
    }

    /// A helper on the line whose model is not ready — its model server closed there (its contract says so, stage 6) —
    /// is not away: «Где сейчас», a pick of its model and the words say its model is silent, not the helper offline.
    #[tokio::test]
    async fn a_helper_on_the_line_whose_model_is_silent_is_not_said_to_be_offline() {
        let (_service, url) = service().await;
        let (brain, helpers, _) = with_helpers();
        let silent = ModelHelper {
            state: HelperState::Up,
            ..model_helper("home-computer", "Компьютер дома", "http://192.168.1.20:7780/home/v1/llm", false)
        };
        helpers.set(vec![silent.clone()]);
        brain.keep_helper_models().unwrap();
        let row = row_of(&brain, "home-computer").unwrap().id;
        let main = json!({"provider": row, "model": "home"});
        choose(&brain, json!({ "fast": main }));
        let w1 = "Компьютер дома: модель сейчас не отвечает, а запасной модели нет.";
        assert_eq!(said(&brain.slot(ModelProfile::Fast).unwrap()).await, Err(w1.into()));
        assert_eq!(brain.now(ModelProfile::Fast).reason.as_deref(), Some(w1));
        let why = "Компьютер дома: модель сейчас не отвечает";
        assert_eq!(brain.pick_of(&row, "home").err(), Some(Some(why.into())));

        // A backup at home answers in its place, and «Где сейчас» says why.
        let local = brain.add(&input(json!({"preset": "custom-openai", "baseUrl": url})), None).unwrap();
        choose(&brain, json!({"fast": main, "backup": {"provider": local.id, "model": "small-model"}}));
        assert_eq!(brain.slot(ModelProfile::Fast).unwrap().provider, local.id);
        assert_eq!(brain.now(ModelProfile::Fast).reason.as_deref(), Some(why));

        // W2: the cloud backup kept in.
        let claude = brain.add(&input(json!({"preset": "claude", "key": "sk-ant-test-0001"})), None).unwrap();
        choose(&brain, json!({"fast": main, "backup": {"provider": claude.id, "model": "claude-haiku-5-5"}}));
        helpers.shut(&[Reach::Mine, Reach::Foreign]);
        assert_eq!(
            said(&brain.slot(ModelProfile::Fast).unwrap()).await,
            Err("Компьютер дома: модель сейчас не отвечает, а облака сейчас закрыты — запасная модель не ответит."
                .into())
        );
        helpers.shut(&[]);

        // W3: the backup's helper away besides.
        helpers.set(vec![silent, model_helper("home-b", "Мастерская", "http://192.168.1.21:7780/home/v1/llm", false)]);
        brain.keep_helper_models().unwrap();
        let away = row_of(&brain, "home-b").unwrap().id;
        choose(&brain, json!({"fast": main, "backup": {"provider": away, "model": "big-model"}}));
        assert_eq!(
            said(&brain.slot(ModelProfile::Fast).unwrap()).await,
            Err("Ни основная, ни запасная модель сейчас не отвечают.".into())
        );
    }

    #[tokio::test]
    async fn a_helpers_row_is_the_gateways_own_never_offered_added_or_edited() {
        let (brain, helpers, _) = with_helpers();
        helpers.set(vec![model_helper(
            "home-computer",
            "Компьютер дома",
            "http://192.168.1.20:7780/home/v1/llm",
            false,
        )]);
        brain.keep_helper_models().unwrap();
        let view = brain.view();
        assert!(view.presets.iter().all(|preset| preset.id != "helper"), "never offered");
        let row = row_of(&brain, "home-computer").unwrap();
        assert_eq!(
            serde_json::to_value(&row.helper).unwrap(),
            json!({"id": "home-computer", "name": "Компьютер дома", "kind": "home", "state": "down"})
        );
        assert!(!row.cloud && row.local, "at home");
        let added = brain.add(&input(json!({"preset": "helper"})), None).unwrap_err();
        assert_eq!((added.status.as_u16(), added.message.as_str()), (400, "Модель Турбо появляется здесь сама."));
        let renamed = brain.update(&row.id, &input(json!({"title": "Моя"})), None).unwrap_err();
        assert_eq!(renamed.status.as_u16(), 409);
        assert!(renamed.message.contains("«Устройства»"), "{}", renamed.message);
        assert_eq!(brain.remove(&row.id, None).unwrap_err().status.as_u16(), 409);
        // The person's own rows stay theirs.
        let own = brain.add(&input(json!({"preset": "ollama"})), None).unwrap();
        assert!(own.helper.is_none());
        brain.update(&own.id, &input(json!({"title": "Моя"})), None).unwrap();
        brain.remove(&own.id, None).unwrap();
    }
}
