//! The providers the panel offers ready-made, and the two custom ones. A preset knows the address, whether a key is
//! needed and where to get one, the fields beyond the key, how its model ids are written, and — when the service has
//! one — how the owner signs in instead of pasting a key (src/oauth). Addresses are each service's documented
//! OpenAI-compatible (or Anthropic) endpoint; «Проверить» in the panel confirms them live.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::DialogProvider;
use crate::dialog::llm::decisions::Dialect;
use crate::dialog::llm::{ErrorWords, LlmApi};
use crate::oauth::{Flow, SignIn, TokenFlow};

/// OpenRouter's sign-in: a key of the owner's, created in their account by OpenRouter's PKCE
/// (https://openrouter.ai/docs/use-cases/oauth-pkce).
const OPENROUTER_SIGN_IN: SignIn = SignIn {
    with: "OpenRouter",
    label: None,
    flow: Flow::KeyExchange {
        authorize: "https://openrouter.ai/auth",
        exchange: "https://openrouter.ai/api/v1/auth/keys",
        extras: false,
    },
};

/// DuoWave's own access to models: OpenRouter's PKCE one to one, and the exchange answers more than the key — the
/// address, the plan's models, the models for the profiles, the access (src/oauth `KeyGrant`). The page takes an
/// invitation's code (`start`) and this device's name (`client`). The interface —
/// docs/plans/duowave-connect.md.
const DUOWAVE_SIGN_IN: SignIn = SignIn {
    with: "DuoWave",
    label: None,
    flow: Flow::KeyExchange {
        authorize: "https://my.duowave.app/connect",
        exchange: "https://api.duowave.dev/v1/auth/keys",
        extras: true,
    },
};

/// The preset of DuoWave's own models.
pub const DUOWAVE_PRESET: &str = "duowave";

/// The preset of TypeSafe's decision models.
pub const TYPESAFE_PRESET: &str = "typesafe";

/// ChatGPT's plan through «Sign in with ChatGPT» for open-source and locally hosted apps
/// (https://developers.openai.com/siwc/token-sharing-open-source): a client registered on the fly at the first sign-in,
/// the return to 127.0.0.1 only, this gateway's stable id, the plan's scope required. The answers go through
/// /responses (src/dialog/llm/openai_responses.rs); the button's words are OpenAI's.
const CHATGPT_FLOW: TokenFlow = TokenFlow {
    authorize: "https://auth.openai.com/api/accounts/authorize",
    token: "https://auth.openai.com/api/accounts/oauth/token",
    revoke: Some("https://auth.openai.com/api/accounts/oauth/revoke"),
    issuer: "https://auth.openai.com",
    client: "dynamic_agent_client",
    registers: true,
    scope: "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
    resource: Some("https://api.openai.com/v1"),
    required_scope: Some("chatgpt.tokens.use.direct"),
    loopback: Some("/auth/callback"),
    host_id: true,
};

const CHATGPT_SIGN_IN: SignIn =
    SignIn { with: "ChatGPT", label: Some("Continue with ChatGPT"), flow: Flow::Tokens(&CHATGPT_FLOW) };

/// What a panel provider speaks: Claude's Messages API or OpenAI's /chat/completions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
}

impl ProviderKind {
    pub fn parse(value: &str) -> Option<ProviderKind> {
        match value {
            "anthropic" => Some(ProviderKind::Anthropic),
            "openai" => Some(ProviderKind::OpenAi),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::OpenAi => "openai",
        }
    }

    pub fn provider(self) -> DialogProvider {
        match self {
            ProviderKind::Anthropic => DialogProvider::Anthropic,
            ProviderKind::OpenAi => DialogProvider::OpenAi,
        }
    }
}

/// A card's words go out in the reader's language: the source text is the catalog's key (locales/en/services.json).
fn translated<S: serde::Serializer>(text: &&'static str, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&crate::locale::text::translate(text, &[]))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PresetField {
    pub id: &'static str,
    #[serde(serialize_with = "translated")]
    pub title: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
}

/// Models to offer when the service does not list them, and to start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggested {
    pub fast: &'static str,
    pub smart: &'static str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub more: &'static [&'static str],
}

/// A provider's decision models (docs/plans/sense-decision-models.md, stage А1): models that take a state and closed
/// questions and give a probability for each answer, asked apart from its chat (dialog/llm/decisions.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decides {
    /// The way it is asked, and so the path after its address.
    pub dialect: Dialect,
    /// It has nothing but decision models: none of its models answers in words, and none is offered as the fast, the
    /// smart or the backup one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
    /// Its service lists its decision models itself. Else they are added by their names: Ollama's lists tell a
    /// decision model from no other (read 24.12.2026).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lists: bool,
    /// Names to offer beside its list. TypeSafe's list gives the aliases only, and an alias can move to another
    /// version: a home keeps the versioned name.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub suggested: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: &'static str,
    #[serde(serialize_with = "translated")]
    pub title: &'static str,
    /// One line for people: what it is and why one would pick it.
    #[serde(serialize_with = "translated")]
    pub description: &'static str,
    pub kind: ProviderKind,
    /// The address; the custom ones have none and ask for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<&'static str>,
    /// The address may be changed (custom providers, servers on this Mac with another port).
    pub editable_url: bool,
    /// A key is needed to answer (the services in the cloud); the ones at home answer without.
    pub needs_key: bool,
    /// Where the owner gets a key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_url: Option<&'static str>,
    /// The owner signs in at the service and the gateway gets the access itself: «Войти через …».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignIn>,
    /// /chat/completions, or /responses for the ChatGPT plan.
    #[serde(skip)]
    pub api: LlmApi,
    /// How the service's refusals are said: DuoWave's own codes in words, the rest as they come.
    #[serde(skip)]
    pub errors: ErrorWords,
    /// Its chat takes `reasoning_effort` (DuoWave's): a turn its thinking took whole is asked again thinking less.
    #[serde(skip)]
    pub reasoning_effort: bool,
    /// Where the owner sees and sets how much of a plan DuoWave may spend (ChatGPT's «Usage»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_url: Option<&'static str>,
    /// Fields beyond the key (YandexGPT's folder).
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub fields: &'static [PresetField],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested: Option<Suggested>,
    /// The service's fast models, by their exact ids as its list names them: what the gateway may take as the backup
    /// by itself (docs/plans/home-and-helpers.md, default 6). None — it takes none from this service.
    #[serde(skip)]
    pub fast: &'static [&'static str],
    /// Runs on this Mac: nothing leaves the house.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
    /// Its decision models, when it has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decides: Option<Decides>,
    /// The panel's brand mark (panel/src/brand-icons.ts); none: a generic icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<&'static str>,
    /// The order on the panel: the owner's providers first (06.11: Claude, OpenAI/OpenRouter, local, Russian, custom).
    pub order: u32,
    /// How long a round waits for the first phrase by default, when the provider's card sets nothing; None —
    /// LLM_TIMEOUT_MS. The custom ones wait longer: an agent behind such an address (Hermes's API server) sends its
    /// answer whole once it has worked — live 03.12 (duowaveai/duowave#7): 14.4 s, cut at 10 s.
    #[serde(skip)]
    pub first_word_ms: Option<u64>,
}

const BLANK: ProviderPreset = ProviderPreset {
    id: "",
    title: "",
    description: "",
    kind: ProviderKind::OpenAi,
    base_url: None,
    editable_url: false,
    needs_key: true,
    key_url: None,
    sign_in: None,
    api: LlmApi::Chat,
    errors: ErrorWords::Plain,
    reasoning_effort: false,
    usage_url: None,
    fields: &[],
    suggested: None,
    fast: &[],
    local: false,
    decides: None,
    brand: None,
    order: 0,
    first_word_ms: None,
};

/// Decision models asked at `{base}/systemone` and added by their names: a model server at home, an address of one's
/// own.
const BY_NAME: Decides = Decides { dialect: Dialect::Systemone, only: false, lists: false, suggested: &[] };

/// The first phrase's wait of the custom providers (`first_word_ms`): a minute. The station is kept waiting meanwhile
/// (an early response at 10 s, then ANSWER_WAIT_MAX_MS before the answer is deferred).
pub const CUSTOM_FIRST_WORD_MS: u64 = 60_000;

/// The preset of a helper's model (docs/plans/home-and-helpers.md, stage 4): its row is the gateway's own, made and
/// changed with the helper — never offered, added or edited in the panel.
pub const HELPER_PRESET: &str = "helper";

/// What a helper's row stores in place of an address it does not keep — a linked helper's, asked only through this
/// start's bridge to its link, or one kept while a choice answers with it after its helper went: a closed port on the
/// device itself. This version reads it as no address (brain_service.rs `load_rows`) and asks a helper's row only where
/// its helper is now. A version from before the helpers (0.14 and earlier) knows no preset `helper` and takes an empty
/// address for OpenAI's: a station or a computer taken back to it would send a question chosen for the row to
/// api.openai.com, without a key. At this address the question goes nowhere — the device refuses the connection.
pub const HELPER_NO_ADDRESS: &str = "http://127.0.0.1:9/helper-no-address/v1";

/// Whether a stored address is the stand-in for none (`HELPER_NO_ADDRESS`).
pub fn no_address(url: &str) -> bool {
    url.trim().trim_end_matches('/') == HELPER_NO_ADDRESS
}

pub const PROVIDER_PRESETS: &[ProviderPreset] = &[
    // Ours, first: the names of the models come from the service, never from here.
    ProviderPreset {
        id: DUOWAVE_PRESET,
        title: "DuoWave",
        description: "Модели DuoWave. По приглашению вас ждёт подарок. Всё настроится само.",
        base_url: Some("https://api.duowave.dev/v1"),
        key_url: Some("https://my.duowave.app"),
        sign_in: Some(DUOWAVE_SIGN_IN),
        usage_url: Some("https://my.duowave.app"),
        errors: ErrorWords::DuoWave,
        reasoning_effort: true,
        brand: Some("duowave"),
        order: 0,
        ..BLANK
    },
    ProviderPreset {
        id: "claude",
        title: "Claude",
        description:
            "Модели Anthropic: Sonnet быстрая, Opus умнее, Haiku дешевле. Лучше всех работают с инструментами.",
        kind: ProviderKind::Anthropic,
        base_url: Some("https://api.anthropic.com"),
        key_url: Some("https://console.anthropic.com/settings/keys"),
        // The owner, 28.12.2026: Sonnet answers and reads the phrases, Opus is the smart one, Haiku the cheaper way.
        suggested: Some(Suggested { fast: "claude-sonnet-5-6", smart: "claude-opus-5-6", more: &["claude-haiku-5-5"] }),
        fast: &["claude-sonnet-5-6", "claude-sonnet-5-5", "claude-haiku-5-5"],
        brand: Some("claude"),
        order: 1,
        usage_url: Some("https://console.anthropic.com/settings/billing"),
        ..BLANK
    },
    ProviderPreset {
        id: "openai",
        title: "OpenAI",
        description: "Модели GPT напрямую у OpenAI.",
        base_url: Some("https://api.openai.com/v1"),
        key_url: Some("https://platform.openai.com/api-keys"),
        api: LlmApi::ByModel,
        suggested: Some(Suggested {
            fast: "gpt-6.1-terra",
            smart: "gpt-6.2-sol",
            more: &["gpt-6-luna", "gpt-6.3-astra"],
        }),
        // gpt-5-mini and gpt-5-nano are retired (404 «deprecated», 12.2026).
        fast: &["gpt-6.1-terra", "gpt-6-luna", "gpt-5.4-mini", "gpt-5.4-nano", "gpt-4.1-mini", "gpt-4o-mini"],
        brand: Some("openai"),
        order: 2,
        usage_url: Some("https://platform.openai.com/usage"),
        ..BLANK
    },
    ProviderPreset {
        id: "chatgpt",
        title: "ChatGPT",
        description: "Модели OpenAI из вашей подписки ChatGPT Plus или Pro, без ключа API: вход через аккаунт.",
        base_url: Some("https://api.openai.com/v1"),
        needs_key: false,
        sign_in: Some(CHATGPT_SIGN_IN),
        api: LlmApi::Responses,
        usage_url: Some("https://chatgpt.com/settings/usage"),
        brand: Some("openai"),
        order: 3,
        ..BLANK
    },
    ProviderPreset {
        id: "openrouter",
        title: "OpenRouter",
        description: "Сотни моделей разных компаний и оплата в одном месте. Вместо ключа можно войти в аккаунт.",
        base_url: Some("https://openrouter.ai/api/v1"),
        key_url: Some("https://openrouter.ai/keys"),
        sign_in: Some(OPENROUTER_SIGN_IN),
        decides: Some(Decides { dialect: Dialect::Decisions, only: false, lists: true, suggested: &[] }),
        brand: Some("openrouter"),
        order: 4,
        usage_url: Some("https://openrouter.ai/settings/credits"),
        ..BLANK
    },
    ProviderPreset {
        id: "ollama",
        title: "Ollama",
        description:
            "Открытые модели на этом компьютере: бесплатно и без интернета. С инструментами справляются хуже облачных.",
        base_url: Some("http://localhost:11434/v1"),
        editable_url: true,
        needs_key: false,
        local: true,
        decides: Some(BY_NAME),
        brand: Some("ollama"),
        order: 5,
        ..BLANK
    },
    ProviderPreset {
        id: "lmstudio",
        title: "LM Studio",
        description: "Открытые модели на этом компьютере через сервер LM Studio.",
        base_url: Some("http://localhost:1234/v1"),
        editable_url: true,
        needs_key: false,
        local: true,
        brand: Some("lmstudio"),
        order: 6,
        ..BLANK
    },
    ProviderPreset {
        id: "yandexgpt",
        title: "YandexGPT",
        description: "Модели Яндекса через Yandex AI Studio: работает из России. Нужны API-ключ и ID каталога.",
        base_url: Some("https://llm.api.cloud.yandex.net/v1"),
        key_url: Some("https://yandex.cloud/ru/docs/ai-studio/quickstart/"),
        fields: &[PresetField { id: "folder", title: "ID каталога", placeholder: Some("b1g…") }],
        suggested: Some(Suggested { fast: "yandexgpt-lite/latest", smart: "yandexgpt/latest", more: &[] }),
        fast: &["yandexgpt-lite/latest"],
        order: 7,
        ..BLANK
    },
    ProviderPreset {
        id: "gemini",
        title: "Gemini",
        description: "Модели Google через совместимый с OpenAI адрес.",
        base_url: Some("https://generativelanguage.googleapis.com/v1beta/openai"),
        key_url: Some("https://aistudio.google.com/apikey"),
        suggested: Some(Suggested {
            fast: "gemini-3.8-flash",
            smart: "gemini-4-carbon",
            more: &["gemini-3.5-flash-lite"],
        }),
        fast: &["gemini-3.8-flash", "gemini-3.5-flash-lite", "gemini-2.5-flash", "gemini-2.5-flash-lite"],
        brand: Some("gemini"),
        order: 8,
        ..BLANK
    },
    ProviderPreset {
        id: "deepseek",
        title: "DeepSeek",
        description: "Недорогие модели DeepSeek.",
        base_url: Some("https://api.deepseek.com/v1"),
        key_url: Some("https://platform.deepseek.com/api_keys"),
        // deepseek-chat was put out on 24.07.2026.
        suggested: Some(Suggested { fast: "deepseek-flash", smart: "deepseek-v4-pro", more: &[] }),
        fast: &["deepseek-flash"],
        brand: Some("deepseek"),
        order: 9,
        ..BLANK
    },
    ProviderPreset {
        id: "groq",
        title: "Groq",
        description: "Открытые модели на очень быстром железе: первое слово почти сразу.",
        base_url: Some("https://api.groq.com/openai/v1"),
        key_url: Some("https://console.groq.com/keys"),
        // The Llama models were put out on 16.08.2026.
        suggested: Some(Suggested { fast: "openai/gpt-oss-20b", smart: "openai/gpt-oss-120b", more: &[] }),
        fast: &["openai/gpt-oss-20b"],
        brand: Some("groq"),
        order: 10,
        ..BLANK
    },
    ProviderPreset {
        id: "mistral",
        title: "Mistral",
        description: "Модели Mistral AI.",
        base_url: Some("https://api.mistral.ai/v1"),
        key_url: Some("https://console.mistral.ai/api-keys"),
        suggested: Some(Suggested { fast: "mistral-small-latest", smart: "mistral-large-4-0", more: &[] }),
        fast: &["mistral-small-latest"],
        brand: Some("mistral"),
        order: 11,
        ..BLANK
    },
    // Decision models only (docs/plans/sense-decision-models.md): asked at `/systemone`, never as a chat. The
    // versioned names are the ones measured on 24.12.2026.
    ProviderPreset {
        id: TYPESAFE_PRESET,
        title: "TypeSafe",
        description: "Модели решений Jev. Быстро отвечают на короткий вопрос о фразе, текст не пишут.",
        base_url: Some("https://api.typesafe.ai/v1"),
        decides: Some(Decides {
            dialect: Dialect::Systemone,
            only: true,
            lists: true,
            suggested: &["jev-1.16.0", "jev-1.14.0"],
        }),
        order: 12,
        ..BLANK
    },
    ProviderPreset {
        id: "custom-openai",
        title: "Свой, OpenAI-совместимый",
        description: "Любой сервис или сервер с /chat/completions: vLLM, llama.cpp, прокси.",
        editable_url: true,
        needs_key: false,
        decides: Some(BY_NAME),
        order: 13,
        first_word_ms: Some(CUSTOM_FIRST_WORD_MS),
        ..BLANK
    },
    ProviderPreset {
        id: "custom-anthropic",
        title: "Свой, Anthropic-совместимый",
        description: "Прокси или свой сервер с API Anthropic.",
        kind: ProviderKind::Anthropic,
        editable_url: true,
        order: 14,
        first_word_ms: Some(CUSTOM_FIRST_WORD_MS),
        ..BLANK
    },
    // Hidden: a helper's model, at its `/home/v1/llm` (`BrainView.presets` leaves it out).
    ProviderPreset {
        id: HELPER_PRESET,
        title: "Модель Турбо",
        description: "Модель, которую даёт Турбо: она появляется здесь сама.",
        needs_key: false,
        brand: Some("helper"),
        order: 99,
        ..BLANK
    },
];

pub fn preset_of(id: &str) -> Option<&'static ProviderPreset> {
    PROVIDER_PRESETS.iter().find(|preset| preset.id == id)
}

/// What goes to the service as the model: YandexGPT addresses its models through the folder.
pub fn model_for(preset: &str, options: &BTreeMap<String, String>, model: &str) -> String {
    match options.get("folder") {
        Some(folder) if preset == "yandexgpt" && !folder.is_empty() && !model.starts_with("gpt://") => {
            format!("gpt://{folder}/{model}")
        }
        _ => model.to_string(),
    }
}

/// Request headers a preset needs beyond the key.
pub fn headers_for(preset: &str, options: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    match options.get("folder") {
        Some(folder) if preset == "yandexgpt" && !folder.is_empty() => {
            BTreeMap::from([("OpenAI-Project".to_string(), folder.clone())])
        }
        _ => BTreeMap::new(),
    }
}

/// The suggested models, each once: what a service without a list still offers.
pub fn suggested_of(preset: &ProviderPreset) -> Vec<String> {
    let Some(suggested) = &preset.suggested else { return Vec::new() };
    let mut models: Vec<String> = Vec::new();
    for model in [suggested.fast, suggested.smart].into_iter().chain(suggested.more.iter().copied()) {
        if !model.is_empty() && !models.iter().any(|known| known == model) {
            models.push(model.to_string());
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn describes_the_presets_as_the_panel_reads_them() {
        let ids: Vec<&str> = PROVIDER_PRESETS.iter().map(|preset| preset.id).collect();
        assert_eq!(&ids[..5], &["duowave", "claude", "openai", "chatgpt", "openrouter"]);
        assert!(PROVIDER_PRESETS.windows(2).all(|pair| pair[0].order < pair[1].order));
        assert_eq!(
            serde_json::to_value(preset_of("yandexgpt").unwrap()).unwrap(),
            json!({
                "id": "yandexgpt",
                "title": "YandexGPT",
                "description": "Модели Яндекса через Yandex AI Studio: работает из России. Нужны API-ключ и ID каталога.",
                "kind": "openai",
                "baseUrl": "https://llm.api.cloud.yandex.net/v1",
                "editableUrl": false,
                "needsKey": true,
                "keyUrl": "https://yandex.cloud/ru/docs/ai-studio/quickstart/",
                "fields": [{"id": "folder", "title": "ID каталога", "placeholder": "b1g…"}],
                "suggested": {"fast": "yandexgpt-lite/latest", "smart": "yandexgpt/latest"},
                "order": 7,
            })
        );
        let ollama = serde_json::to_value(preset_of("ollama").unwrap()).unwrap();
        assert_eq!(ollama["local"], json!(true));
        assert_eq!(ollama["needsKey"], json!(false));
        // A sign-in shows only its name and words: the flow and its addresses stay in the gateway.
        let openrouter = serde_json::to_value(preset_of("openrouter").unwrap()).unwrap();
        assert_eq!(openrouter["signIn"], json!({"with": "OpenRouter"}));
        let chatgpt = serde_json::to_value(preset_of("chatgpt").unwrap()).unwrap();
        assert_eq!(chatgpt["signIn"], json!({"with": "ChatGPT", "label": "Continue with ChatGPT", "keyless": true}));
        assert_eq!((chatgpt["needsKey"].clone(), chatgpt.get("keyUrl")), (json!(false), None));
        assert_eq!(chatgpt["usageUrl"], json!("https://chatgpt.com/settings/usage"));
        assert!(chatgpt.get("api").is_none());
        assert_eq!(preset_of("chatgpt").unwrap().api, LlmApi::Responses);
        let signing_in: Vec<&str> =
            PROVIDER_PRESETS.iter().filter(|preset| preset.sign_in.is_some()).map(|preset| preset.id).collect();
        assert_eq!(signing_in, ["duowave", "chatgpt", "openrouter"]);
        let duowave = serde_json::to_value(preset_of("duowave").unwrap()).unwrap();
        assert_eq!(duowave["signIn"], json!({"with": "DuoWave"}));
        assert_eq!((duowave["order"].clone(), duowave["needsKey"].clone()), (json!(0), json!(true)));
        assert_eq!(duowave["baseUrl"], json!("https://api.duowave.dev/v1"));
        assert!(duowave.get("suggested").is_none() && duowave.get("errors").is_none(), "no model names here");
        assert_eq!(preset_of("duowave").unwrap().errors, ErrorWords::DuoWave);
        assert_eq!(preset_of("openrouter").unwrap().errors, ErrorWords::Plain);
        assert!(serde_json::to_value(preset_of("custom-anthropic").unwrap()).unwrap().get("baseUrl").is_none());
        assert_eq!(
            suggested_of(preset_of("claude").unwrap()),
            vec!["claude-sonnet-5-6", "claude-opus-5-6", "claude-haiku-5-5"]
        );
    }

    #[test]
    fn a_helpers_model_has_a_hidden_preset_and_the_fast_models_are_named_exactly() {
        let helper = preset_of(HELPER_PRESET).unwrap();
        assert_eq!(
            (helper.kind, helper.base_url, helper.editable_url, helper.needs_key, helper.order),
            (ProviderKind::OpenAi, None, false, false, 99)
        );
        assert!(helper.suggested.is_none() && helper.fields.is_empty() && helper.sign_in.is_none());
        // The suggested fast model, where a preset has one, is its first hint.
        for preset in PROVIDER_PRESETS {
            if let Some(suggested) = &preset.suggested {
                assert_eq!(preset.fast.first(), Some(&suggested.fast), "{}", preset.id);
            }
        }
        let without: Vec<&str> =
            PROVIDER_PRESETS.iter().filter(|preset| preset.fast.is_empty()).map(|p| p.id).collect();
        assert_eq!(
            without,
            [
                "duowave",
                "chatgpt",
                "openrouter",
                "ollama",
                "lmstudio",
                "typesafe",
                "custom-openai",
                "custom-anthropic",
                "helper"
            ]
        );
        assert!(serde_json::to_value(preset_of("openai").unwrap()).unwrap().get("fast").is_none(), "not the panel's");
    }

    #[test]
    fn a_preset_says_how_its_decision_models_are_asked_and_found() {
        let deciding: Vec<(&str, Dialect, bool, bool)> = PROVIDER_PRESETS
            .iter()
            .filter_map(|preset| {
                preset.decides.map(|decides| (preset.id, decides.dialect, decides.only, decides.lists))
            })
            .collect();
        assert_eq!(
            deciding,
            [
                ("openrouter", Dialect::Decisions, false, true),
                ("ollama", Dialect::Systemone, false, false),
                ("typesafe", Dialect::Systemone, true, true),
                ("custom-openai", Dialect::Systemone, false, false),
            ]
        );
        // TypeSafe has no chat models: nothing to suggest as the fast or the smart one, and a key is needed.
        let typesafe = preset_of(TYPESAFE_PRESET).unwrap();
        assert!(typesafe.suggested.is_none() && typesafe.fast.is_empty() && typesafe.needs_key);
        assert_eq!(
            serde_json::to_value(typesafe).unwrap()["decides"],
            json!({"dialect": "systemone", "only": true, "lists": true, "suggested": ["jev-1.16.0", "jev-1.14.0"]})
        );
        assert_eq!(
            serde_json::to_value(preset_of("ollama").unwrap()).unwrap()["decides"],
            json!({"dialect": "systemone"})
        );
        assert!(serde_json::to_value(preset_of("claude").unwrap()).unwrap().get("decides").is_none());
    }

    #[test]
    fn addresses_yandexgpt_through_its_folder() {
        let options = BTreeMap::from([("folder".to_string(), "b1g".to_string())]);
        assert_eq!(model_for("yandexgpt", &options, "yandexgpt/latest"), "gpt://b1g/yandexgpt/latest");
        assert_eq!(model_for("yandexgpt", &options, "gpt://x/y"), "gpt://x/y");
        assert_eq!(model_for("openai", &options, "gpt-5"), "gpt-5");
        assert_eq!(headers_for("yandexgpt", &options).get("OpenAI-Project").map(String::as_str), Some("b1g"));
        assert!(headers_for("yandexgpt", &BTreeMap::new()).is_empty());
    }
}
