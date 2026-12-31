//! Which model answers, per profile: the panel's choice of providers (BrainService) or, while the panel has none,
//! the one .env describes. The dialog takes one profile's model per answer and keeps it to the end of that answer:
//! a swap in the panel applies from the next question, never in the middle of one (Claude's thinking blocks are
//! valid only for the model that wrote them). The panel's backup comes with a slot: it answers when the slot's model
//! gave no answer at all, and keeps the rest of that answer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Serialize, Serializer};

use super::llm_client::{create_llm, LlmClient, LlmSettings};
use super::openai_chat::OPENAI_BASE_URL;
use crate::config::{DialogProvider, ModelProfile};
use crate::core::account::Use;
use crate::operations::networks::is_local_url;

/// The provider id of the model .env describes.
pub const ENV_PROVIDER: &str = "env";
/// The provider id of the honest words (docs/plans/home-and-helpers.md, stage 4): no model may be asked, and the words
/// say why at once — as a profile's slot, or behind a model as its backup while its helper is not judged away yet.
pub const WORDS_PROVIDER: &str = "words";

/// The kind of a provider as the panel names it: anthropic, openai, echo, none.
pub fn serialize_kind<S: Serializer>(kind: &DialogProvider, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(kind.as_str())
}

/// One profile's model, fixed for one answer.
#[derive(Clone)]
pub struct ModelSlot {
    pub client: Arc<dyn LlmClient>,
    pub model: String,
    /// The provider's id: `env` for .env, the panel's id otherwise.
    pub provider: String,
    pub kind: DialogProvider,
    /// For people: «Claude», «OpenRouter», «Ollama».
    pub title: String,
    /// The question leaves the house.
    pub cloud: bool,
    /// The model that answers when this one gives no answer (the panel's «Запасная»), shared by the answer's rounds.
    pub backup: Option<Arc<Backup>>,
    /// How long a round waits for this model's first phrase: its provider's own wait (the panel's «Ждать первого
    /// слова»); None — LLM_TIMEOUT_MS. An agent behind an address (Hermes) answers whole, after it has worked.
    pub first_word_ms: Option<u64>,
    /// The model sees pictures (sight.rs): a message's pictures go to it, not only their names.
    pub pictures: bool,
}

/// A provider's decision model, fixed for one question (decisions.rs; docs/plans/sense-decision-models.md, stage
/// А1): asked apart from the profiles, with the provider's own key and limits.
#[derive(Clone)]
pub struct Decider {
    pub client: Arc<dyn super::decisions::DecisionClient>,
    pub model: String,
    /// The provider's id in «Мозг».
    pub provider: String,
    /// For people: «TypeSafe», «Ollama».
    pub title: String,
    /// The question leaves the house.
    pub cloud: bool,
}

/// A backup for one answer: once it took over, the answer's later rounds go to it straight away — they do not wait
/// for the first model again.
pub struct Backup {
    pub slot: ModelSlot,
    taken: AtomicBool,
}

impl Backup {
    pub fn new(slot: ModelSlot) -> Backup {
        Backup { slot, taken: AtomicBool::new(false) }
    }

    pub fn taken(&self) -> bool {
        self.taken.load(Ordering::SeqCst)
    }

    pub fn take(&self) {
        self.taken.store(true, Ordering::SeqCst);
    }
}

impl ModelSlot {
    pub fn profile(&self) -> BrainProfile {
        BrainProfile {
            provider: self.provider.clone(),
            kind: self.kind,
            title: self.title.clone(),
            model: self.model.clone(),
            cloud: self.cloud,
        }
    }
}

/// A profile as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrainProfile {
    pub provider: String,
    #[serde(serialize_with = "serialize_kind")]
    pub kind: DialogProvider,
    pub title: String,
    pub model: String,
    pub cloud: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrainModels {
    pub fast: String,
    pub smart: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrainProfiles {
    pub fast: Option<BrainProfile>,
    pub smart: Option<BrainProfile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BrainOrigin {
    Env,
    Panel,
}

/// The conversation model as the panel shows it: which one, its two profiles, how deep it thinks, where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrainStatus {
    /// The fast profile's kind: anthropic, openai (any OpenAI-compatible service), echo for checks, none.
    #[serde(serialize_with = "serialize_kind")]
    pub provider: DialogProvider,
    /// The router picks the profile per request; one model when both are the same.
    pub models: BrainModels,
    /// Claude only: how long it thinks before the first word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The fast profile's question leaves the house: Anthropic, or a service that is not on this network.
    pub cloud: bool,
    /// Each profile's provider and model; null when the profile has no model.
    pub profiles: BrainProfiles,
    /// Where the choice comes from: the panel, or .env while the panel has chosen nothing.
    pub source: BrainOrigin,
}

/// Who answers a profile now (docs/plans/home-and-helpers.md, stage 4), for «Где сейчас» and «Спросить мозг»: the
/// chosen model, another in its place (the backup at once, the next helper), or nobody — then the words say why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainNow {
    /// ready — the chosen model answers; fallback — another one does; off — none may be asked: words.
    pub state: crate::core::availability::State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How far its questions go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reach: Option<crate::core::helpers::Reach>,
    /// The helper whose model answers: its entry id, or `self` for a model server of this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helper: Option<String>,
    /// Why not the chosen model, for people: «Компьютер дома не на связи», «облака закрыты регулятором»; off — the
    /// words themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

pub trait BrainSource: Send + Sync {
    /// The model of a profile now; None when there is none (the dialog is off).
    fn slot(&self, profile: ModelProfile) -> Option<ModelSlot>;
    /// The profile's model for an answer a person who has just asked hears: as `slot`, and it may speak of a provider's
    /// limit (docs/plans/provider-limits.md). Anything else — an app's text, a background round — takes `slot`.
    fn spoken_slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
        self.slot(profile)
    }
    /// A given provider's model, apart from the profiles (the workshop agent's own choice); None when there is no such
    /// provider — the caller falls back to a profile.
    fn slot_of(&self, _provider: &str, _model: &str) -> Option<ModelSlot> {
        None
    }
    /// The profile's model for a call counted as one use of a plan (`Seat::usage`): as `slot`, with a provider that
    /// holds one use judged by this use (docs/plans/cloud-subscription.md, stage 1). `slot` is the conversation's.
    fn slot_as(&self, profile: ModelProfile, _usage: Use) -> Option<ModelSlot> {
        self.slot(profile)
    }
    /// The same for a given provider's model.
    fn slot_of_as(&self, provider: &str, model: &str, _usage: Use) -> Option<ModelSlot> {
        self.slot_of(provider, model)
    }
    /// Whether a call of this use to this provider now would be refused by a budget the person is asked about first
    /// (limits.rs, `asks_first`): until they answer, no other model takes the call in its place.
    fn asks_first(&self, _provider: &str, _usage: Use) -> bool {
        false
    }
    /// Whether this model of this provider is one of its decision models: asked with closed questions, never as a
    /// chat (docs/plans/sense-decision-models.md, stage А1).
    fn decides(&self, _provider: &str, _model: &str) -> bool {
        false
    }
    /// A provider's decision model, to ask now; None when it is not one, or may not be asked now (its computer away,
    /// the regulator, a limit).
    fn decider_of(&self, _provider: &str, _model: &str) -> Option<Decider> {
        None
    }
    /// Whether a model of this profile may be asked now: false when its slot would only say why none may.
    fn reachable(&self, _profile: ModelProfile) -> bool {
        true
    }
    /// Who answers this profile now; None for a source that cannot tell.
    fn now(&self, _profile: ModelProfile) -> Option<BrainNow> {
        None
    }
    /// The limits of the provider whose limit leaves this profile with nobody to ask now — only the words, which say
    /// when it renews (docs/plans/provider-limits.md); None while a model of it may be asked.
    fn limit(&self, _profile: ModelProfile) -> Option<super::limits::ProviderCell> {
        None
    }
    /// «Когда кончился лимит, а запасной нет»: ask once, Alice, or the words.
    fn on_limit(&self) -> crate::settings::definitions::OnLimit {
        crate::settings::definitions::OnLimit::Ask
    }
    /// The person's answer to «Пока передавать вопросы Алисе?», kept as the setting.
    fn set_on_limit(&self, _on_limit: crate::settings::definitions::OnLimit) {}
    /// Whether what a model reads may leave the house now: a model that may take a round of either profile — the one
    /// that answers, or one standing behind it, which takes a round its model fails with all the earlier rounds read
    /// — is not at home. None for a source that cannot tell.
    fn in_cloud(&self) -> Option<bool> {
        None
    }
    /// Model and provider, for logs and /health.
    fn description(&self) -> String;
    fn status(&self) -> BrainStatus;
}

/// Whether a provider's questions leave the house: Claude always, others unless their address is at home.
pub fn cloud_of(provider: DialogProvider, base_url: Option<&str>) -> bool {
    match provider {
        DialogProvider::Anthropic => true,
        DialogProvider::OpenAi => !is_local_url(Some(base_url.unwrap_or(OPENAI_BASE_URL))),
        DialogProvider::Echo | DialogProvider::None => false,
    }
}

/// The host and port of an address, as a URL's `host` gave them; the address itself when it is not a URL.
pub fn host_of(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(parsed) => match (parsed.host_str(), parsed.port()) {
            (Some(host), Some(port)) => format!("{host}:{port}"),
            (Some(host), None) => host.to_string(),
            (None, _) => String::new(),
        },
        Err(_) => url.to_string(),
    }
}

/// The model .env describes (DIALOG_PROVIDER, LLM_*), for both profiles.
pub struct EnvBrain {
    settings: LlmSettings,
    client: Option<Arc<dyn LlmClient>>,
    title: String,
}

impl EnvBrain {
    pub fn new(settings: LlmSettings) -> EnvBrain {
        let client = create_llm(&settings);
        let title = match settings.provider {
            DialogProvider::Anthropic => "Claude".to_string(),
            DialogProvider::OpenAi => host_of(settings.base_url.as_deref().unwrap_or(OPENAI_BASE_URL)),
            DialogProvider::Echo => "Эхо".to_string(),
            DialogProvider::None => "нет".to_string(),
        };
        EnvBrain { settings, client, title }
    }

    fn cloud(&self) -> bool {
        cloud_of(self.settings.provider, self.settings.base_url.as_deref())
    }
}

impl BrainSource for EnvBrain {
    fn slot(&self, profile: ModelProfile) -> Option<ModelSlot> {
        let client = self.client.clone()?;
        let model = match profile {
            ModelProfile::Fast => &self.settings.models.fast,
            ModelProfile::Smart => &self.settings.models.smart,
        };
        let model = if model.is_empty() { self.settings.model.clone() } else { model.clone() };
        Some(ModelSlot {
            client,
            pictures: super::sight::sees_by_name(self.settings.provider, &model),
            model,
            provider: ENV_PROVIDER.into(),
            kind: self.settings.provider,
            title: self.title.clone(),
            cloud: self.cloud(),
            backup: None,
            first_word_ms: None,
        })
    }

    fn description(&self) -> String {
        match &self.client {
            Some(client) => client.description(),
            None => "off (DIALOG_PROVIDER=none)".into(),
        }
    }

    fn status(&self) -> BrainStatus {
        let settings = &self.settings;
        BrainStatus {
            provider: settings.provider,
            models: BrainModels { fast: settings.models.fast.clone(), smart: settings.models.smart.clone() },
            effort: (settings.provider == DialogProvider::Anthropic).then(|| settings.effort.clone()),
            cloud: self.cloud(),
            profiles: BrainProfiles {
                fast: self.slot(ModelProfile::Fast).map(|slot| slot.profile()),
                smart: self.slot(ModelProfile::Smart).map(|slot| slot.profile()),
            },
            source: BrainOrigin::Env,
        }
    }
}
