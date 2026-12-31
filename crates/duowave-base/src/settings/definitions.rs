//! Every setting the gateway stores, in one place — but for the ones whose values are a floor's own types above the
//! base, which live beside those types (src/egress/settings.rs: «Выход в интернет»). The keys are the ones the Node
//! gateway wrote. A new setting is a definition, read and written through the SettingsService — never a string key in a
//! module.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::danger::YesFrom;
use crate::core::identity::principal::Restrictions;
use crate::core::identity::roles::{normalize_role, Role};
use crate::core::settings::{
    as_object, as_one_of, as_string, as_string_list, as_string_record, SettingDefinition, SettingScope,
};

/// The panel's mode: Яндекс (as before the gateway), Шлюз, Свой (the gateway without Yandex).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelMode {
    Relay,
    Gateway,
    Own,
}

impl PanelMode {
    pub fn parse(value: &str) -> Option<PanelMode> {
        match value {
            "relay" => Some(PanelMode::Relay),
            "gateway" => Some(PanelMode::Gateway),
            "own" => Some(PanelMode::Own),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PanelMode::Relay => "relay",
            PanelMode::Gateway => "gateway",
            PanelMode::Own => "own",
        }
    }
}

pub const PANEL_MODES: &[PanelMode] = &[PanelMode::Relay, PanelMode::Gateway, PanelMode::Own];

/// Who serves each capability: `own,yandex`, `yandex`, `off` — the ROUTES syntax per capability.
pub const ROUTES: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "routes",
    scope: SettingScope::Global,
    description: "Маршруты возможностей",
    sensitive: false,
    parse: as_string_record,
};

/// The packages' own settings, by package id: the values the admin gave the fields its manifest declares
/// (src/plugins). A plugin reads them on every call, so a change applies at once; a value its next version no longer
/// takes falls back to the default.
pub const PACKAGE_SETTINGS: SettingDefinition<BTreeMap<String, serde_json::Map<String, Value>>> = SettingDefinition {
    key: "packages.settings",
    scope: SettingScope::Global,
    description: "Настройки приложений",
    sensitive: false,
    parse: |value| {
        let plugins = value.as_object()?;
        Some(plugins.iter().filter_map(|(id, values)| Some((id.clone(), values.as_object()?.clone()))).collect())
    },
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeSetting {
    pub mode: PanelMode,
}

/// The station's mode, stored as `{mode}`.
pub const MODE: SettingDefinition<ModeSetting> = SettingDefinition {
    key: "gateway_mode",
    scope: SettingScope::Global,
    description: "Режим колонки",
    sensitive: false,
    parse: |value| {
        let mode = value.get("mode").and_then(Value::as_str).and_then(PanelMode::parse)?;
        Some(ModeSetting { mode })
    },
};

/// «Слух Яндекса» (docs/plans/yandex-ear.md): in «Вместе» with no ear of our own, Yandex recognizes the question and
/// waits, and our router answers it — our brain, our skills — or lets Yandex go on. On unless the owner turns it off;
/// off, Yandex both hears and answers, as before.
pub const YANDEX_EAR: SettingDefinition<bool> = SettingDefinition {
    key: "yandex_ear",
    scope: SettingScope::Global,
    description: "Слух Яндекса для своего ИИ",
    sensitive: false,
    parse: Value::as_bool,
};

/// How the household talks to DuoWave (docs/plans/mic-mode.md): through the station with Alice, or by this computer's
/// microphone — a place is left for other devices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TalkInput {
    #[default]
    Station,
    Computer,
}

impl TalkInput {
    pub fn parse(value: &str) -> Option<TalkInput> {
        match value {
            "station" => Some(TalkInput::Station),
            "computer" => Some(TalkInput::Computer),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TalkInput::Station => "station",
            TalkInput::Computer => "computer",
        }
    }
}

/// «Как говорить с DuoWave», stored as `{input, before}`: `before` is the mode in force when the microphone was
/// chosen — the way back to the station returns it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInput {
    pub input: TalkInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<PanelMode>,
}

/// Each gateway keeps its own (placement/transfer.rs, `LOCAL_SETTINGS`): the choice is the computer's, the station's
/// gateway never gets it.
pub const VOICE_INPUT: SettingDefinition<VoiceInput> = SettingDefinition {
    key: "voice_input",
    scope: SettingScope::Global,
    description: "Как говорить с DuoWave",
    sensitive: false,
    parse: |value| {
        let input = value.get("input").and_then(Value::as_str).and_then(TalkInput::parse)?;
        let before = value.get("before").and_then(Value::as_str).and_then(PanelMode::parse);
        Some(VoiceInput { input, before })
    },
};

/// Whose voice speaks our answers: Alice's (yandex), ours (`mixed`: ours for ours, Yandex's for its own), own, none.
pub const VOICE_PROVIDER: SettingDefinition<String> = SettingDefinition {
    key: "tts_provider",
    scope: SettingScope::User,
    description: "Чей голос отвечает",
    sensitive: false,
    parse: |value| as_one_of(value, &["yandex", "mixed", "own", "none"]),
};

/// Our voice, by catalog ids (`{modelId, voiceId}`).
pub const VOICE_CHOICE: SettingDefinition<serde_json::Map<String, Value>> = SettingDefinition {
    key: "tts_own",
    scope: SettingScope::User,
    description: "Наш голос",
    sensitive: false,
    parse: as_object,
};

/// The recognition model by its card id.
pub const ASR_MODEL: SettingDefinition<String> = SettingDefinition {
    key: "asr_model",
    scope: SettingScope::Global,
    description: "Модель распознавания",
    sensitive: false,
    parse: as_string,
};

/// Alisa's character: a preset card's id and the text it applied, or one's own text. A character chosen as a whole
/// (src/characters) keeps the text it gave then (`base`) and the tones chosen: the owner's edit is `text` differing
/// from `base`, and a newer text in its package is told, never applied unasked (an update a person asks for asks for it
/// too, `CharactersService::renew`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Persona {
    pub preset_id: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The position of each tone, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tones: Option<BTreeMap<String, usize>>,
    /// The language `text` is in, when the character speaks others too (`kits`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The character's text in its other languages as the choice gave them, by code. None — one text for every
    /// language: a character of one language, a text its owner edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kits: Option<BTreeMap<String, String>>,
}

impl Persona {
    /// A card's or one's own text, with nothing of a character's.
    pub fn plain(preset_id: Option<String>, text: String) -> Persona {
        Persona { preset_id, text, ..Persona::default() }
    }

    /// Its text in the first of these languages it speaks; in none of them — its own.
    pub fn text_in(&self, languages: &[String]) -> &str {
        let Some(kits) = &self.kits else { return &self.text };
        languages
            .iter()
            .find_map(|code| if self.language.as_ref() == Some(code) { Some(&self.text) } else { kits.get(code) })
            .unwrap_or(&self.text)
    }

    /// Whether a text is one this choice gives, in any of its languages: no edit of it.
    pub fn gives(&self, text: &str) -> bool {
        self.text == text || self.kits.as_ref().is_some_and(|kits| kits.values().any(|kit| kit == text))
    }
}

pub const PERSONA: SettingDefinition<Persona> = SettingDefinition {
    key: "dialog_persona",
    scope: SettingScope::User,
    description: "Характер",
    sensitive: false,
    parse: |value| {
        let text = value.get("text").and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())?;
        Some(Persona {
            preset_id: value.get("presetId").and_then(Value::as_str).map(str::to_string),
            text: text.to_string(),
            base: value.get("base").and_then(Value::as_str).map(str::to_string),
            tones: value.get("tones").and_then(Value::as_object).map(|tones| {
                tones.iter().filter_map(|(id, position)| Some((id.clone(), position.as_u64()? as usize))).collect()
            }),
            language: value.get("language").and_then(Value::as_str).map(str::to_string),
            kits: value.get("kits").and_then(Value::as_object).map(|kits| {
                kits.iter().filter_map(|(code, text)| Some((code.clone(), text.as_str()?.to_string()))).collect()
            }),
        })
    },
};

/// The apps' history (docs/plans/package-history.md, «Где хранить историю»): `place` (`here`, `home`, `both`),
/// `budgetMb`, `days`, `steps`; a field left out goes by the device (plugins/history/gc.rs). Each gateway keeps its own:
/// a move leaves it (placement/transfer.rs, `LOCAL_SETTINGS`).
pub const PACKAGE_HISTORY: SettingDefinition<Value> = SettingDefinition {
    key: "package_history",
    scope: SettingScope::Global,
    description: "История приложений: где хранить и сколько памяти",
    sensitive: false,
    parse: |value| value.is_object().then(|| value.clone()),
};

/// The station's cloud hearing and voice (src/speech/cloud_speech.rs): `{hearing, voice}`, each `{service, model,
/// voice, url}`; the keys are in the safe. Each gateway keeps its own (placement/transfer.rs, `LOCAL_SETTINGS`).
pub const CLOUD_SPEECH: SettingDefinition<Value> = SettingDefinition {
    key: "cloud_speech",
    scope: SettingScope::Global,
    description: "Облачный слух и голос колонки",
    sensitive: false,
    parse: |value| value.is_object().then(|| value.clone()),
};

/// DuoWave's voices as the cloud hub last listed them (src/speech/cloud_speech.rs): `{base, tier, voices, defaults}`
/// in the contract's own shape. Kept so a start speaks before the list is read again: a speaker alone stands on
/// this voice. Each gateway keeps its own (placement/transfer.rs, `LOCAL_SETTINGS`). No key is in it.
pub const DUOWAVE_VOICES: SettingDefinition<Value> = SettingDefinition {
    key: "duowave_voices",
    scope: SettingScope::Global,
    description: "Голоса DuoWave",
    sensitive: false,
    parse: |value| value.is_object().then(|| value.clone()),
};

/// The person the desktop app's own window signs in as without a password (docs/plans/onboarding-computer.md,
/// part K): this computer's owner, by their id. The computer's own (`LOCAL_SETTINGS`): a move never carries it.
pub const PANEL_WINDOW_OWNER: SettingDefinition<String> = SettingDefinition {
    key: "panel_window_owner",
    scope: SettingScope::Global,
    description: "Владелец этого компьютера: его окно приложения входит без пароля",
    sensitive: false,
    parse: as_string,
};

/// Where a computer hears and speaks (src/speech/cloud_speech.rs, `ComputerSpeech`; docs/plans/onboarding-computer.md,
/// parts D–F): `{hearing, voice}` each `here` or `cloud`, the bridge while the model downloads, the variant that set
/// them. The computer's own (`LOCAL_SETTINGS`).
pub const COMPUTER_SPEECH: SettingDefinition<Value> = SettingDefinition {
    key: "computer_speech",
    scope: SettingScope::Global,
    description: "Где компьютер слышит и говорит",
    sensitive: false,
    parse: |value| value.is_object().then(|| value.clone()),
};

/// Whether the gateway reads the packages' catalog (src/plugins/catalog.rs): asking for it tells the site the
/// gateway's address, as the update checks do. On unless the owner turns it off.
pub const PACKAGES_CATALOG: SettingDefinition<bool> = SettingDefinition {
    key: "packages_catalog",
    scope: SettingScope::Global,
    description: "Загружать каталог приложений",
    sensitive: false,
    parse: Value::as_bool,
};

/// «Внешний пульт» (docs/plans/self-host-stage3.md, 2.5): the panel answers through the home's relay. Off unless an
/// admin who has codes turns it on, from home (`PUT /api/v1/access/outside`): no other route writes it.
pub const OUTSIDE_PANEL: SettingDefinition<bool> = SettingDefinition {
    key: "outside_panel",
    scope: SettingScope::Global,
    description: "Внешний пульт",
    sensitive: false,
    parse: Value::as_bool,
};

/// The hidden developer option «Показывать скрытые пакеты» (src/plugins/catalog.rs): the feeds' `unlisted` packages are
/// listed in MagicPlace, the characters' catalog and by voice too. Off unless the admin turns it on.
/// Apps the hub switched off by itself, by package id. For a connection of their kind (docs/plans/connections.md, «Apps
/// and connections of one kind»): `{"by": "<the connection's title>"}`, or `{"kept": true}` once the person switched it
/// on again (it is never switched off for that again). An app with a word of its own, while another word listens
/// (docs/plans/app-windows.md, «Characters»): `{"by": "<that word>", "word": true}`, gone once it listens again.
pub const PACKAGES_OFF_FOR: SettingDefinition<BTreeMap<String, Value>> = SettingDefinition {
    key: "packages.off_for",
    scope: SettingScope::Global,
    description: "Приложения, которые хаб выключил сам",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The character whose own word wakes the home in place of the home's one, `<package>:<character>` (src/plugins/words.rs);
/// empty — the home's.
pub const PACKAGES_WORD: SettingDefinition<String> = SettingDefinition {
    key: "packages.word",
    scope: SettingScope::Global,
    description: "Чьё слово зовёт дом",
    sensitive: false,
    parse: as_string,
};

/// The characters whose words a person switched off, `<package>:<character>`: only the switch brings such a word back, no
/// choice of its character does (src/plugins/words.rs).
pub const PACKAGES_WORDS_OFF: SettingDefinition<Vec<String>> = SettingDefinition {
    key: "packages.words_off",
    scope: SettingScope::Global,
    description: "Слова персонажей, которые выключил человек",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The texts of apps that a person holds as they are, by the texts' package (docs/plugins/AUTHORING.md, «Тексты, которые
/// обновляются сами»): the ones here stay, nothing newer comes.
pub const PACKAGES_CONTENT_HELD: SettingDefinition<Vec<String>> = SettingDefinition {
    key: "packages.content_held",
    scope: SettingScope::Global,
    description: "Тексты приложений, которые не обновляются сами",
    sensitive: false,
    parse: as_string_list,
};

pub const PACKAGES_SHOW_HIDDEN: SettingDefinition<bool> = SettingDefinition {
    key: "packages.show_hidden",
    scope: SettingScope::Global,
    description: "Показывать скрытые пакеты",
    sensitive: false,
    parse: Value::as_bool,
};

/// The characters' memory (src/memory, docs/plans/memory.md): on unless the owner turns it off. Off, nothing that
/// grew from talk — the household and the characters' personal records — goes into the prompt or is written; a
/// character's world and package knowledge are not part of this switch.
pub const MEMORY: SettingDefinition<bool> = SettingDefinition {
    key: "memory",
    scope: SettingScope::Global,
    description: "Память персонажей",
    sensitive: false,
    parse: Value::as_bool,
};

/// «Запоминать мимоходом»: the model remembers what is worth keeping without being asked (on by default, the
/// owner's decision of 12.11); off, it remembers only on «запомни».
pub const MEMORY_IN_PASSING: SettingDefinition<bool> = SettingDefinition {
    key: "memory_in_passing",
    scope: SettingScope::Global,
    description: "Запоминать мимоходом",
    sensitive: false,
    parse: Value::as_bool,
};

/// The memory's pause: until when nothing new is written (an RFC 3339 time), `manual` until someone turns it back
/// on, empty when there is none. What is known is still used.
pub const MEMORY_PAUSE: SettingDefinition<String> = SettingDefinition {
    key: "memory_pause",
    scope: SettingScope::Global,
    description: "Пауза памяти",
    sensitive: false,
    parse: as_string,
};

/// When the night's work starts (docs/plans/memory.md, «Сон»): "HH:MM" on the station's clock, 04:00 when unset.
/// The sleep runs from then till morning, and only when one of its parts that is on has work.
pub const SLEEP_TIME: SettingDefinition<String> = SettingDefinition {
    key: "sleep_time",
    scope: SettingScope::Global,
    description: "Сон: время",
    sensitive: false,
    parse: |value| {
        let text = value.as_str()?;
        let (hours, minutes) = text.split_once(':')?;
        let (hours, minutes) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?);
        (hours < 24 && minutes < 60 && text.len() == 5).then(|| text.to_string())
    },
};

/// «Рефлексия»: the sleep's part that thinks the day over. Off by default (the owner's decision of 12.11).
pub const MEMORY_REFLECTION: SettingDefinition<bool> = SettingDefinition {
    key: "memory_reflection",
    scope: SettingScope::Global,
    description: "Рефлексия",
    sensitive: false,
    parse: Value::as_bool,
};

/// The reflection's «Порядок»: repeats glued, what a newer fact contradicts closed, other names linked, «завтра»
/// turned into dates, the past put into history, importance recounted. On by default once the reflection is on.
pub const MEMORY_REFLECTION_ORDER: SettingDefinition<bool> = SettingDefinition {
    key: "memory_reflection_order",
    scope: SettingScope::Global,
    description: "Рефлексия: порядок",
    sensitive: false,
    parse: Value::as_bool,
};

/// The reflection's «Итог дня»: a short summary for the house and a diary entry for each character who talked that
/// day. On by default once the reflection is on.
pub const MEMORY_REFLECTION_DAY: SettingDefinition<bool> = SettingDefinition {
    key: "memory_reflection_day",
    scope: SettingScope::Global,
    description: "Рефлексия: итог дня",
    sensitive: false,
    parse: Value::as_bool,
};

/// «Модель памяти»: which model thinks for the memory — the reflection at night now, the разбор of a conversation
/// later — apart from «Мозг» (the owner, 12.11: «чтоб можно было память отдельно настраивать … домашний или
/// облачный, какой хочешь»). A model at home by default.
pub const MEMORY_MODEL: SettingDefinition<MemoryModel> = SettingDefinition {
    key: "memory_model",
    scope: SettingScope::Global,
    description: "Модель памяти",
    sensitive: false,
    parse: as_serde,
};

/// The memory's model as chosen: `{"mode": "home"}`, `{"mode": "brain"}` or `{"mode": "pick", "provider", "model"}`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum MemoryModel {
    /// A model at home, whichever is there: the talk stays in the house; none — the memory waits.
    #[default]
    Home,
    /// The «Мозг»'s smart model, wherever it is, the cloud too.
    Brain,
    /// One model of «Мозг»'s providers, at home or in the cloud.
    Pick { provider: String, model: String },
}

/// What a pending voice waits for: an engine's install, a voice file's download, or an imprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWait {
    /// engine, file, imprint.
    pub kind: String,
    pub id: String,
}

/// How a character's voice is made when its package has no snapshot for the installed engine: an imprint from the
/// package's reference and its known words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceRecipe {
    /// The voice's id in the voice lab: `c-<package>-<character>-<engine>`.
    pub voice: String,
    pub engine: String,
    /// The reference recording (a file of the package) and its words.
    pub reference: String,
    pub text: String,
    pub name: String,
    pub package: String,
    pub version: String,
    pub character: String,
}

/// A voice chosen before what it needs is there (src/models): it is switched on when the engine is installed, the file
/// downloaded or the imprint taken. Any other choice of a voice forgets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePending {
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_id: Option<String>,
    pub wait_for: PendingWait,
    /// The owner said «всё равно» to tight memory already.
    #[serde(default)]
    pub anyway: bool,
    /// waiting, tight (memory: it waits for «всё равно?»), failed.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Tight memory as numbers: `reason` is written again from them whenever it is read, in the reader's language
    /// (clean-path check 19.11: a reason kept in the words of the moment it was found read «ОЗУ впритык: Memory is
    /// tight: …» in a Russian panel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryTight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<VoiceRecipe>,
    pub since: String,
}

/// Why a heavy start waits on the owner's «всё равно», as numbers (MB) — its words are written when they are read
/// (voice_lab/memory_policy.rs, `words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MemoryTight {
    /// The system is short of memory already.
    Pressure,
    /// It pages in from the disk now.
    Swap,
    /// Short of video memory.
    Video { free_mb: u64, need_mb: u64 },
    /// Room for it, but not beside what is kept for the household.
    Reserve { free_mb: u64, need_mb: u64, reserve_mb: u64 },
    /// No room for it at all: the computer will page.
    Short { free_mb: u64, need_mb: u64 },
}

pub const VOICE_PENDING: SettingDefinition<VoicePending> = SettingDefinition {
    key: "voice_pending",
    scope: SettingScope::Global,
    description: "Голос, который включится, когда встанет его модель",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// DuoWave's invitation code (`s_…`): sent with every DuoWave sign-in until one brings a key — the gift comes only with
/// the person's very first sign-in at my.duowave.app, so the code must ride with it. Set by the panel; a sign-in that
/// brought a key clears it.
pub const DUOWAVE_INVITE: SettingDefinition<String> = SettingDefinition {
    key: "duowave_invite",
    scope: SettingScope::Global,
    description: "Код приглашения DuoWave",
    sensitive: false,
    parse: |value| value.as_str().filter(|code| invite_code(code)).map(str::to_string),
};

/// DuoWave's subscription (docs/plans/cloud-subscription.md, «The switch»): its hearing and voice, the account's card,
/// the budgets and their questions. A hidden developer's option, off until the subscription is checked: off, nobody
/// sees or hears of it, and a home signed in with DuoWave works as it did before it. Read in one place, by «Мозг»,
/// which turns the account's board on or off by it (`AccountBoard::turn`).
pub const DUOWAVE_SUBSCRIPTION: SettingDefinition<bool> = SettingDefinition {
    key: "duowave_subscription",
    scope: SettingScope::Global,
    description: "Подписка DuoWave: слух, голос и бюджеты",
    sensitive: false,
    parse: Value::as_bool,
};

/// What a person answered when a budget at DuoWave ended, by the use (docs/plans/cloud-subscription.md, stage 3): go
/// on with a key of their own, or wait. Kept so a restart does not ask again, and let go when that budget is full.
pub const DUOWAVE_CHOICES: SettingDefinition<BTreeMap<crate::core::account::Use, crate::core::account::Chosen>> =
    SettingDefinition {
        key: "duowave_choices",
        scope: SettingScope::Global,
        description: "Ответы на конец бюджета DuoWave",
        sensitive: false,
        parse: |value| serde_json::from_value(value.clone()).ok(),
    };

/// An invitation's code as the page takes it: letters, digits, `_` and `-`, up to 64.
pub fn invite_code(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The secret the panel's tokens are signed with: made at the first start, never shown.
pub const AUTH_SECRET: SettingDefinition<String> = SettingDefinition {
    key: "panel_secret",
    scope: SettingScope::Global,
    description: "Секрет подписи входа",
    sensitive: true,
    parse: |value| value.as_str().filter(|secret| secret.len() >= 32).map(str::to_string),
};

/// Who the station's voice is when nobody is recognised: a role and the household's own restrictions. A member by
/// default — the station answered everyone before there were people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Household {
    pub role: Role,
    #[serde(default)]
    pub restrictions: Restrictions,
    /// What the household's voice may give an agent (docs/plans/improvements.md, item 1 of 02.12): «Поручать агенту».
    #[serde(default)]
    pub agent: AgentByVoice,
}

/// What the household's voice — anyone in the room with a speaker — may give an agent: nothing, tasks with no folder
/// (the default), or what the admin may (works in folders, the agent's permissions by voice). An agent's dangerous
/// permission is given only by a tap in every case (`Question.dangerous`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentByVoice {
    No,
    #[default]
    Safe,
    All,
}

impl AgentByVoice {
    pub fn parse(value: &str) -> Option<AgentByVoice> {
        match value {
            "no" => Some(AgentByVoice::No),
            "safe" => Some(AgentByVoice::Safe),
            "all" => Some(AgentByVoice::All),
            _ => None,
        }
    }
}

pub const HOUSEHOLD: SettingDefinition<Household> = SettingDefinition {
    key: "household",
    scope: SettingScope::Global,
    description: "Что можно просить голосом, пока говорящий не узнан",
    sensitive: false,
    parse: |value| {
        let object = value.as_object()?;
        let restrictions = object.get("restrictions").and_then(Value::as_object);
        let list = |name: &str| restrictions.and_then(|r| r.get(name)).and_then(as_string_list);
        Some(Household {
            role: normalize_role(object.get("role").and_then(Value::as_str).unwrap_or("")),
            restrictions: Restrictions { allow: list("allow"), deny: list("deny") },
            agent: object.get("agent").and_then(Value::as_str).and_then(AgentByVoice::parse).unwrap_or_default(),
        })
    },
};

/// «Кто может разрешать» (docs/plans/dangerous-yes.md): which places besides the window at home may allow a dangerous
/// step. The rule that reads it is `core::danger::counts`. Changed only by an admin at home
/// (`PUT /api/v1/household/yes`).
pub const YES_FROM: SettingDefinition<YesFrom> = SettingDefinition {
    key: "yes.from",
    scope: SettingScope::Global,
    description: "Кто может разрешать опасные шаги",
    sensitive: false,
    parse: |value| value.as_object().map(|_| YesFrom::read(value)),
};

/// A station's voice server addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAddresses {
    pub url: String,
    pub quic: String,
}

/// What the gateway remembers about a station it connected from the panel, by the station's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StationLink {
    /// The station's SSH host key as first seen: a different one later stops the gateway (another station, a reflash).
    pub fingerprint: String,
    /// Its voice server addresses without a gateway: restore.sh and «Вернуть к Яндексу».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<LinkAddresses>,
    /// What it had right before the last «Подключить», another gateway included: «Вернуть как было».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<LinkAddresses>,
    /// What it was given: ws://<gateway>/uni.ws.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
    /// The station that came after the switch, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_at: Option<String>,
}

/// Stations connected from the panel, by address (src/stations/connect): their keys and their way back.
pub const STATION_LINKS: SettingDefinition<BTreeMap<String, StationLink>> = SettingDefinition {
    key: "station_links",
    scope: SettingScope::Global,
    description: "Колонки, подключённые из пульта",
    sensitive: false,
    parse: |value| {
        let object = value.as_object()?;
        Some(
            object
                .iter()
                .filter_map(|(address, entry)| {
                    serde_json::from_value::<StationLink>(entry.clone()).ok().map(|link| (address.clone(), link))
                })
                .collect(),
        )
    },
};

/// The household's language (docs/plans/i18n.md): a BCP 47 primary tag, `ru`, `en`… What runs with nobody at a
/// screen speaks it — the apps' code (`host.i18n.locale`), schedules, notices; a panel without its own pick shows it.
pub const LANGUAGE: SettingDefinition<String> = SettingDefinition {
    key: "language",
    scope: SettingScope::Global,
    description: "Язык дома",
    sensitive: false,
    parse: |value| value.as_str().and_then(crate::locale::normalize),
};

/// What a new home speaks until its language is chosen (`locale::seed_first`): English on a speaker or a server, where
/// no system names a language. Apart from LANGUAGE, so the panel still sees none chosen and sets the browser's at the
/// first setup; a home from before the languages has neither and stays Russian.
pub const FIRST_LANGUAGE: SettingDefinition<String> = SettingDefinition {
    key: "language.first",
    scope: SettingScope::Global,
    description: "Язык нового дома, пока его не выбрали",
    sensitive: false,
    parse: |value| value.as_str().and_then(crate::locale::normalize),
};

/// The language a new home took from the computer's system, while nobody has settled it (`locale::seed_first`): the home
/// speaks it, and nothing big is fetched for it (`locale::settled`). Forgotten once the panel sets the language.
pub const LANGUAGE_GUESSED: SettingDefinition<String> = SettingDefinition {
    key: "language.guessed",
    scope: SettingScope::Global,
    description: "Язык нового дома взят у системы, его ещё не подтвердили",
    sensitive: false,
    parse: |value| value.as_str().and_then(crate::locale::normalize),
};

/// The household's country as gateway 0.13.0 kept it (the panel asked): an ISO 3166-1 alpha-2 code or `none`. No longer
/// asked or written: the app «VPN» keeps the answer as its own setting, and an answer found here moves there once
/// (src/locale/country.rs).
pub const HOME_COUNTRY: SettingDefinition<String> = SettingDefinition {
    key: "home_country",
    scope: SettingScope::Global,
    description: "Страна дома",
    sensitive: false,
    parse: |value| value.as_str().and_then(crate::locale::country::normalize),
};

/// The journal of requests, in days: 0 keeps none (the dashboard still shows them live).
pub const KEEP_REQUESTS: SettingDefinition<u32> = SettingDefinition {
    key: "requests_keep_days",
    scope: SettingScope::Global,
    description: "Сколько дней хранить журнал запросов",
    sensitive: false,
    parse: |value| value.as_u64().filter(|days| *days <= 3650).map(|days| days as u32),
};

/// How much of what was shown in the chat is kept, in GB (docs/plans/show-in-chat.md, section 6): the oldest go first.
pub const SHOWN_KEEP_GB: SettingDefinition<u32> = SettingDefinition {
    key: "shown_keep_gb",
    scope: SettingScope::Global,
    description: "Сколько места занимает показанное в чате",
    sensitive: false,
    parse: |value| value.as_u64().map(|gb| gb as u32).filter(|gb| SHOWN_GB.contains(gb)),
};
/// What `SHOWN_KEEP_GB` may be, and what it is when nobody chose.
pub const SHOWN_GB: &[u32] = &[1, 2, 5, 10, 20, 50];
pub const SHOWN_GB_USUAL: u32 = 2;

/// A profile's model: the panel's provider and its model id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainPick {
    pub provider: String,
    pub model: String,
}

/// Which model answers (src/dialog/brain): the fast profile and the smart one, each from any provider added in the
/// panel, and Claude's thinking depth. Without `fast` the .env model answers; an unset smart follows the fast one.
/// `backup` answers when the chosen model gave no answer (the ChatGPT plan's limit, no connection, a refusal): a panel
/// provider's model, or `env` for the .env one; unset — no backup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<BrainPick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<BrainPick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<BrainPick>,
    /// How the backup came (docs/plans/home-and-helpers.md, default 6): unset — a person chose it, or, with no backup,
    /// «пусть выберет шлюз» (decision 18). A gateway without the block never writes it: its «не нужна» is not kept.
    #[serde(default, rename = "backupBy", skip_serializing_if = "Option::is_none")]
    pub backup_by: Option<BackupBy>,
    /// «Когда у модели кончился лимит и запасной нет» (docs/plans/provider-limits.md): unset — ask once by voice.
    #[serde(default, rename = "onLimit", skip_serializing_if = "Option::is_none")]
    pub on_limit: Option<OnLimit>,
    /// «Выбирать самому» for the fast model (docs/plans/one-interface.md, stage 10): the gateway keeps `fast` itself;
    /// a person's own pick turns it off. Unset — off, as before.
    #[serde(default, rename = "autoFast", skip_serializing_if = "std::ops::Not::not")]
    pub auto_fast: bool,
    /// The same for the smart model.
    #[serde(default, rename = "autoSmart", skip_serializing_if = "std::ops::Not::not")]
    pub auto_smart: bool,
}

/// What the station does when a profile's provider is out of its limit and nothing stands in for it, in «Вместе»:
/// ask the person once (the default), give the questions to Alice, or say when the limit renews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnLimit {
    #[default]
    Ask,
    Alice,
    Say,
}

impl OnLimit {
    pub fn parse(text: &str) -> Option<OnLimit> {
        match text {
            "ask" => Some(OnLimit::Ask),
            "alice" => Some(OnLimit::Alice),
            "say" => Some(OnLimit::Say),
            _ => None,
        }
    }
}

/// The gateway set the backup by itself, or a person said «не нужна» — then the gateway sets none again until
/// `backup: "auto"` («пусть выберет шлюз») hands the choice back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupBy {
    Gateway,
    Declined,
}

/// The workshop agent's own model (src/plugins/workshop/agent.rs): a provider of the panel and its model; unset — the
/// smart profile of «Мозг», as before. Only the agent reads it: the household's conversation keeps «Мозг».
/// «Ставить голосом» (docs/plans/audio-interface.md, the owner's decisions 2 and 8): a «да» said to a station after
/// «На стол или примерить?» installs the thing, named rights and hosts included; dangerous rights stay the panel's.
/// MagicPlace's «Поставить «Ленту»?» and «Обновить всё?» obey it too (src/talk/store.rs, docs/plans/magicplace.md).
/// On unless the owner turns it off: then «Одобрите в пульте», as before.
pub const TALK_DESK_BY_VOICE: SettingDefinition<bool> = SettingDefinition {
    key: "talk.desk_by_voice",
    scope: SettingScope::Global,
    description: "Ставить голосом",
    sensitive: false,
    parse: Value::as_bool,
};

pub const WORKSHOP_AGENT: SettingDefinition<BrainPick> = SettingDefinition {
    key: "workshop.agent",
    scope: SettingScope::Global,
    description: "Модель агента мастерской",
    sensitive: false,
    parse: |value| {
        let provider = value.get("provider")?.as_str().filter(|provider| !provider.is_empty())?;
        let model = value.get("model")?.as_str().filter(|model| !model.is_empty())?;
        Some(BrainPick { provider: provider.to_string(), model: model.to_string() })
    },
};

pub const BRAIN: SettingDefinition<Brain> = SettingDefinition {
    key: "brain",
    scope: SettingScope::Global,
    description: "Модель для разговора",
    sensitive: false,
    parse: |value| {
        let object = value.as_object()?;
        let pick = |name: &str| {
            let item = object.get(name)?.as_object()?;
            let provider = item.get("provider")?.as_str()?;
            let model = item.get("model")?.as_str().filter(|model| !model.is_empty())?;
            Some(BrainPick { provider: provider.to_string(), model: model.to_string() })
        };
        Some(Brain {
            fast: pick("fast"),
            smart: pick("smart"),
            effort: object.get("effort").and_then(|effort| as_one_of(effort, crate::config::LLM_EFFORTS)),
            backup: pick("backup"),
            backup_by: object.get("backupBy").and_then(|by| serde_json::from_value(by.clone()).ok()),
            on_limit: object.get("onLimit").and_then(Value::as_str).and_then(OnLimit::parse),
            auto_fast: object.get("autoFast").and_then(Value::as_bool).unwrap_or(false),
            auto_smart: object.get("autoSmart").and_then(Value::as_bool).unwrap_or(false),
        })
    },
};

// The connectors the panel configures (src/connectors/settings.rs): one setting each for the plain fields; tokens,
// passwords and keys are secrets (src/secrets), never here.

/// A stored value read with serde: what does not fit reads as absent.
fn as_serde<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

fn on() -> bool {
    true
}

/// A connector's contact: a name people say and where it goes — a Telegram chat, a phone number or an extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactEntry {
    pub name: String,
    pub to: String,
}

/// Home Assistant: its address at home; the token is a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeAssistantSetting {
    #[serde(default = "on")]
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
}

impl Default for HomeAssistantSetting {
    fn default() -> Self {
        HomeAssistantSetting { enabled: true, url: String::new() }
    }
}

/// The Telegram bot: whom it knows and where the station's alerts go; the token is a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramSetting {
    #[serde(default = "on")]
    pub enabled: bool,
    #[serde(default)]
    pub contacts: Vec<ContactEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_chat: Option<String>,
}

impl Default for TelegramSetting {
    fn default() -> Self {
        TelegramSetting { enabled: true, contacts: Vec::new(), alert_chat: None }
    }
}

fn home_room() -> String {
    "home".into()
}

/// LiveKit: the server for the gateway, the address phones reach from outside, the call page and the room; the API
/// key and secret are secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveKitSetting {
    #[serde(default = "on")]
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    #[serde(default = "home_room")]
    pub room: String,
}

impl Default for LiveKitSetting {
    fn default() -> Self {
        LiveKitSetting { enabled: true, url: String::new(), public_url: None, page_url: None, room: home_room() }
    }
}

fn ari_app() -> String {
    "duowave".into()
}

fn rtp_host() -> String {
    "127.0.0.1".into()
}

fn rtp_port() -> u16 {
    40_000
}

/// SIP through Asterisk ARI: where ARI answers, who we are there, our RTP and the contacts; the password is a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SipSetting {
    #[serde(default = "on")]
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub user: String,
    #[serde(default = "ari_app")]
    pub app: String,
    #[serde(default = "rtp_host")]
    pub rtp_host: String,
    #[serde(default = "rtp_port")]
    pub rtp_port: u16,
    #[serde(default)]
    pub contacts: Vec<ContactEntry>,
}

impl Default for SipSetting {
    fn default() -> Self {
        SipSetting {
            enabled: true,
            url: String::new(),
            user: String::new(),
            app: ari_app(),
            rtp_host: rtp_host(),
            rtp_port: rtp_port(),
            contacts: Vec::new(),
        }
    }
}

/// The weather's usual place; none: the city of the station's time zone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// A news feed: its address, its name for people, the catalog's topic and entry when it came from there, and
/// whether it is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsFeedEntry {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
    #[serde(default = "on")]
    pub enabled: bool,
}

/// The news: our feeds, from the catalog and one's own; none: news is not ours.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsSetting {
    #[serde(default)]
    pub feeds: Vec<NewsFeedEntry>,
}

pub const CONNECTOR_HOME_ASSISTANT: SettingDefinition<HomeAssistantSetting> = SettingDefinition {
    key: "connector_home_assistant",
    scope: SettingScope::Global,
    description: "Подключение Home Assistant",
    sensitive: false,
    parse: as_serde,
};

pub const CONNECTOR_TELEGRAM: SettingDefinition<TelegramSetting> = SettingDefinition {
    key: "connector_telegram",
    scope: SettingScope::Global,
    description: "Подключение Telegram",
    sensitive: false,
    parse: as_serde,
};

pub const CONNECTOR_LIVEKIT: SettingDefinition<LiveKitSetting> = SettingDefinition {
    key: "connector_livekit",
    scope: SettingScope::Global,
    description: "Подключение LiveKit",
    sensitive: false,
    parse: as_serde,
};

pub const CONNECTOR_SIP: SettingDefinition<SipSetting> = SettingDefinition {
    key: "connector_sip",
    scope: SettingScope::Global,
    description: "Подключение телефонии (SIP)",
    sensitive: false,
    parse: as_serde,
};

pub const CONNECTOR_WEATHER: SettingDefinition<WeatherSetting> = SettingDefinition {
    key: "connector_weather",
    scope: SettingScope::Global,
    description: "Город для погоды",
    sensitive: false,
    parse: as_serde,
};

pub const CONNECTOR_NEWS: SettingDefinition<NewsSetting> = SettingDefinition {
    key: "connector_news",
    scope: SettingScope::Global,
    description: "Ленты новостей",
    sensitive: false,
    parse: as_serde,
};

/// Who chose the mode in force: a person, or the gateway itself when its home server went (src/placement/state.rs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModeBy {
    #[default]
    Person,
    Auto,
}

/// The gateway's own switch, kept until a person decides or the reason passes: from which mode, to which, why, when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSwitch {
    pub from: PanelMode,
    pub to: PanelMode,
    pub reason: String,
    pub at: String,
}

/// Where the main settings live when the gateway is on the station: there (a copy on the computer), or on the
/// computer (the station works on the last copy it was sent).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsHome {
    #[default]
    Station,
    Pc,
}

/// The safety net's last act on the station.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyCase {
    /// previous-version, previous-address.
    pub what: String,
    pub at: String,
}

/// The gateway's state in one record (docs/plans/station-placement.md, section 8): who chose the mode and the
/// gateway's own switch, the safety net, where the main settings live. What is not in it is the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GatewayState {
    pub mode_by: ModeBy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<AutoSwitch>,
    /// The safety net of the station's service: on unless turned off.
    pub safety: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safety_last: Option<SafetyCase>,
    pub settings_home: SettingsHome,
}

impl Default for GatewayState {
    fn default() -> GatewayState {
        GatewayState {
            mode_by: ModeBy::Person,
            auto: None,
            safety: true,
            safety_last: None,
            settings_home: SettingsHome::Station,
        }
    }
}

pub const GATEWAY_STATE: SettingDefinition<GatewayState> = SettingDefinition {
    key: "gateway_state",
    scope: SettingScope::Global,
    description: "Состояние шлюза: кто выбрал режим, страховка, где главные настройки",
    sensitive: false,
    parse: as_serde,
};

/// What the computer's gateway knows of the station's (src/placement): where the gateway runs for it, how to reach
/// it, and the household's choices about it. The pair's key is a secret, kept apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StationPlacement {
    pub placement: crate::core::availability::Placement,
    /// The station's address on the home network.
    pub address: String,
    /// The port its own gateway listens on.
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default)]
    pub settings_home: SettingsHome,
    /// Update the station's gateway with this one, without asking.
    #[serde(default)]
    pub auto_update: bool,
    /// Installed from this panel: this computer updates it.
    #[serde(default)]
    pub managed: bool,
    /// The key on this computer the station's gateway reaches its home server with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_at: Option<String>,
}

/// The one placement of the computer before each station had its own: read once, moved into STATION_PLACEMENTS.
pub const STATION_PLACEMENT: SettingDefinition<StationPlacement> = SettingDefinition {
    key: "station_placement",
    scope: SettingScope::Global,
    description: "Где работает шлюз колонки (прежняя запись)",
    sensitive: false,
    parse: as_serde,
};

/// Where each station's gateway runs, by the station: its device, else «at:<address>» for a gateway linked by hand
/// (docs/plans/placement-per-station.md).
pub const STATION_PLACEMENTS: SettingDefinition<BTreeMap<String, StationPlacement>> = SettingDefinition {
    key: "station_placements",
    scope: SettingScope::Global,
    description: "Где работает шлюз каждой колонки",
    sensitive: false,
    parse: as_serde,
};

/// «Обновить компьютер и колонку до X» (owner 20.11): the computer gives a station only its own build, so a newer
/// release goes to the computer first and the station follows once the computer runs it. Kept through the computer's
/// restart into the new version (src/placement/watch.rs, `follow_up`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StationUpdateAfter {
    /// The version the station is to get.
    pub version: String,
    /// When it was asked: an old request is dropped, not acted on days later.
    pub at: String,
}

/// The stations to update once this computer runs the version asked for, by the station (its key, as in
/// STATION_PLACEMENTS).
pub const STATION_UPDATES_AFTER: SettingDefinition<BTreeMap<String, StationUpdateAfter>> = SettingDefinition {
    key: "station_updates_after",
    scope: SettingScope::Global,
    description: "Колонки, которые обновятся следом за компьютером",
    sensitive: false,
    parse: as_serde,
};

/// The station's gateway about the station it runs on, as the computer that moved it there knows it: its device and the
/// name the household gave it there («Детская»). The station's own list of stations may know it by another tag, and a
/// new tag is «Колонка» there; a move brings this (src/placement/transfer.rs, `MOVE_SETS`), /health says it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StationSelf {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

pub const STATION_SELF: SettingDefinition<StationSelf> = SettingDefinition {
    key: "station_self",
    scope: SettingScope::Global,
    description: "Колонка, на которой работает этот шлюз",
    sensitive: false,
    parse: as_serde,
};

/// The home this gateway belongs to (docs/plans/home-and-helpers.md, «Дом»): every gateway of a family is in one and
/// shares its key (the secret `home:key`, src/core/identity/home.rs). It travels with the settings package from schema 4
/// on (src/placement/transfer.rs, `SINCE`), so a station whose settings the computer keeps joins the computer's home with
/// the first package (the plan's default 8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeIdentity {
    pub id: String,
    /// What the household calls it; none — «Дом». Not shown in block 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

pub const HOME_IDENTITY: SettingDefinition<HomeIdentity> = SettingDefinition {
    key: "home_identity",
    scope: SettingScope::Global,
    description: "Дом этого шлюза",
    sensitive: false,
    parse: |value| serde_json::from_value::<HomeIdentity>(value.clone()).ok().filter(|home| !home.id.trim().is_empty()),
};

/// This gateway itself: an id of its own and the name a person gave it (src/core/identity/home.rs). Each gateway's own,
/// never in the settings package (`transfer::LOCAL_SETTINGS`): the station and the computer of one home keep their ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewaySelf {
    pub id: String,
    /// A person's name for it; none — the default (`Identity::default_name`), worked out when read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

pub const GATEWAY_SELF: SettingDefinition<GatewaySelf> = SettingDefinition {
    key: "gateway_self",
    scope: SettingScope::Global,
    description: "Этот шлюз: его номер и имя",
    sensitive: false,
    parse: |value| serde_json::from_value::<GatewaySelf>(value.clone()).ok().filter(|me| !me.id.trim().is_empty()),
};

/// The station's home server (src/home_server): the computer's address. Its key is a secret, kept apart. Read one more
/// version: the helpers' entry `home-computer` took its place, and the two are kept in step (src/helpers/legacy.rs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeServerSetting {
    pub url: String,
    /// «ПК помогает колонке»: off — the address and the key stay, the station works alone (its placement «На
    /// колонке»); on — «Колонка + ПК». A move always brings both; the switch only says whether to lean on it.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// What the station does not take from the computer while it helps (`home_server::SERVES`): "asr" (hearing),
    /// "tts" (voice), "llm" (the model), "messages" (the computer's Telegram bot) — the helper's «Что даю колонке»
    /// (docs/plans/desk.md, stage 4). Empty — it takes all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<String>,
}

fn yes() -> bool {
    true
}

fn full_volume() -> u8 {
    100
}

pub const CONNECTOR_HOME_SERVER: SettingDefinition<HomeServerSetting> = SettingDefinition {
    key: "connector_home_server",
    scope: SettingScope::Global,
    description: "Домашний сервер колонки",
    sensitive: false,
    parse: as_serde,
};

/// The helpers in the household's order (src/helpers, docs/plans/home-and-helpers.md): the computer at home, one's own
/// server, the DuoWave cloud. Shared by the home's gateways: it travels with the settings package from schema 4 on,
/// but for each gateway's own entry `home-computer` (src/placement/transfer.rs, `OWN_PARTS`). Their keys are secrets,
/// `helper:<id>:key`.
pub const HELPERS: SettingDefinition<Vec<crate::core::helpers::HelperSetting>> = SettingDefinition {
    key: "helpers",
    scope: SettingScope::Global,
    description: "Турбо",
    sensitive: false,
    parse: crate::core::helpers::parse_helpers,
};

/// «Где работает» (docs/plans/one-interface.md, stage 10, item 6): the device the person chose for one ability —
/// `hearing`, `voice`, `model` — by its entry's id in `helpers`, or `self` for this computer; `cloud` (a speaker's hub:
/// hearing, voice) and `yandex` (hearing) name who does it when it is no device (docs/plans/hub-and-devices.md, stage 5).
/// The home takes it while it gives that ability, and goes by the list's order otherwise. Unset — the order alone, as
/// before. Each gateway's own: it does not travel with the settings package.
pub const HELPERS_CHOSEN: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "helpers_chosen",
    scope: SettingScope::Global,
    description: "Где работает каждое умение",
    sensitive: false,
    parse: |value| {
        let object = value.as_object()?;
        Some(object.iter().filter_map(|(ability, id)| Some((ability.clone(), id.as_str()?.to_string()))).collect())
    },
};

/// A room of the home (docs/plans/home-and-devices.md, «Комнаты», stage 2): what may differ in one device's room —
/// Alice's mode, the volume, who answers here; none — as in the whole home. The name and the room are the device's
/// own (its record in `stations`). Kept at the centre, by device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<PanelMode>,
    /// 0–10, as the station's own scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    /// The character who answers here, by id; its words as they were when chosen (like the home's `dialog_persona`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<Persona>,
}

impl RoomSetting {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none() && self.volume.is_none() && self.character.is_none()
    }
}

pub const ROOMS: SettingDefinition<BTreeMap<String, RoomSetting>> = SettingDefinition {
    key: "device_rooms",
    scope: SettingScope::Global,
    description: "Комнаты",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// «Что может уходить из дома» (src/helpers): «Только дома», «Дом и моё облако», «Любые облака» (the default). Travels
/// with the settings package.
pub const AWAY: SettingDefinition<crate::core::helpers::Away> = SettingDefinition {
    key: "away",
    scope: SettingScope::Global,
    description: "Что может уходить из дома",
    sensitive: false,
    parse: as_serde,
};

/// Where this gateway runs as the hub (docs/plans/self-host.md, 2.4): at home, on one's own server, in DuoWave's cloud.
/// Each gateway's own (`transfer::LOCAL_SETTINGS`): unset, `HUB_PLACE` in .env says it (src/home/hub_move.rs).
pub const HUB_PLACE: SettingDefinition<crate::core::helpers::HubPlace> = SettingDefinition {
    key: "hub_place",
    scope: SettingScope::Global,
    description: "Где хаб",
    sensitive: false,
    parse: as_serde,
};

/// The home's epoch (docs/plans/self-host.md, 2.3): raised by each move of the hub. A device that knows a newer one
/// refuses a hub that comes with an older one, so a home never has two hubs. Travels with the home.
pub const HUB_EPOCH: SettingDefinition<u64> = SettingDefinition {
    key: "hub_epoch",
    scope: SettingScope::Global,
    description: "Эпоха хаба",
    sensitive: false,
    parse: as_serde,
};

/// The newest epoch of each home this computer has seen its hub's link come with, by the home's id (2.3): a hub of
/// that home with an older one is refused. Each computer's own (`transfer::LOCAL_SETTINGS`).
pub const HUB_EPOCHS: SettingDefinition<BTreeMap<String, u64>> = SettingDefinition {
    key: "hub_epochs",
    scope: SettingScope::Global,
    description: "Эпохи хабов",
    sensitive: false,
    parse: as_serde,
};

/// The certificate a linked helper showed at its first meeting (src/helpers/link.rs): its DER's SHA-256, or — a helper
/// behind a proxy with a real domain — the DNS name its public certificate is checked for. A helper whose
/// certificate later differs is refused before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelperPin {
    /// The certificate's SHA-256, 64 hex characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The DNS name of a publicly valid certificate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public: Option<String>,
    pub since: String,
}

/// The pins of the linked helpers, by entry id. They travel with the list (schema 4), but for the pair's door
/// `home-computer` (src/placement/transfer.rs, `OWN_PARTS`).
pub const HELPER_PINS: SettingDefinition<BTreeMap<String, HelperPin>> = SettingDefinition {
    key: "helper_pins",
    scope: SettingScope::Global,
    description: "Сертификаты Турбо",
    sensitive: false,
    parse: |value| {
        let pins: BTreeMap<String, Value> = serde_json::from_value(value.clone()).ok()?;
        Some(
            pins.into_iter()
                .filter_map(|(id, pin)| Some((id, serde_json::from_value::<HelperPin>(pin).ok()?)))
                .filter(|(_, pin)| pin.sha256.is_some() || pin.public.is_some())
                .collect(),
        )
    },
};

/// A gateway of a home this computer helps, as it named itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenGateway {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

/// A home this computer helps over the link (src/helpers/clients.rs): who it said it is, whether its home key proved
/// it is this computer's own home, its gateways (at most 16), what it is given. Its link key lives apart, hashed
/// (`helping:client:<id>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperClient {
    pub home: crate::core::helpers::contract::HelperIdentity,
    #[serde(default)]
    pub own_home: bool,
    #[serde(default)]
    pub gateways: BTreeMap<String, SeenGateway>,
    #[serde(default, deserialize_with = "crate::core::helpers::abilities_lenient")]
    pub gives: Vec<crate::core::helpers::contract::Ability>,
    pub since: String,
    #[serde(default)]
    pub confirmed: bool,
    /// What its pairing bound (`Binding::stored`): its later links prove over it. None for a home paired before it was
    /// kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
    /// `gives` was written knowing the abilities of contract 3 (devices, folders): before it, its own home gets them by
    /// default and another home does not (docs/plans/turbo-devices.md, owner 20.11, 9).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub v3: bool,
    /// A window only (docs/plans/self-host.md, 2.1): the hub shows its panel here and takes nothing, «Помогать хабу»
    /// off. A window's pairing sets it, the switch turns it, and it follows `gives`: a home given nothing is a window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window: bool,
    /// The hub this computer joined by its address (a window's pairing): its home now, though no home key proved it
    /// (`own_home`). «Помогать хабу» gives it what a pairing with its own home gives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined: bool,
}

/// Who this computer helps over the link, by client id (`link:<12 hex>`). Each computer's own
/// (`transfer::LOCAL_SETTINGS`).
pub const HELPER_CLIENTS: SettingDefinition<BTreeMap<String, HelperClient>> = SettingDefinition {
    key: "helper_clients",
    scope: SettingScope::Global,
    description: "Кому помогает этот компьютер",
    sensitive: false,
    parse: |value| {
        let clients: BTreeMap<String, Value> = serde_json::from_value(value.clone()).ok()?;
        Some(
            clients
                .into_iter()
                .filter_map(|(id, client)| Some((id, serde_json::from_value::<HelperClient>(client).ok()?)))
                .collect(),
        )
    },
};

/// «Адрес снаружи»: the address other homes reach this computer's link at — a domain of the owner's proxy, or a
/// forwarded port. Each computer's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelperOutside {
    pub url: String,
}

pub const HELPER_OUTSIDE: SettingDefinition<HelperOutside> = SettingDefinition {
    key: "helper_outside",
    scope: SettingScope::Global,
    description: "Адрес снаружи",
    sensitive: false,
    parse: as_serde,
};

/// A hub this computer dials from outside the home (docs/plans/self-host-stage3.md, 2.7): its outside address
/// (`https://<outside name>`) and the SHA-256 of its outside key, hex, as its QR gave them. Its link key is the
/// client's of the same id in `helper_clients`, kept only hashed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperDial {
    pub url: String,
    pub pin: String,
    pub since: String,
}

/// The hubs this computer dials from outside, by its client's id (`link:<12 hex>`). Each computer's own
/// (`transfer::LOCAL_SETTINGS`).
pub const HELPER_DIALS: SettingDefinition<BTreeMap<String, HelperDial>> = SettingDefinition {
    key: "helper_dials",
    scope: SettingScope::Global,
    description: "Хабы, которым этот компьютер звонит снаружи",
    sensitive: false,
    parse: |value| {
        let dials: BTreeMap<String, Value> = serde_json::from_value(value.clone()).ok()?;
        Some(
            dials
                .into_iter()
                .filter_map(|(id, dial)| Some((id, serde_json::from_value::<HelperDial>(dial).ok()?)))
                .collect(),
        )
    },
};

/// «Сети дома»: the networks the admin added to the ones `.env` names (DEBUG_API_ALLOW), whose devices count as home —
/// a private network's range, as 100.64.0.0/10 for Tailscale, Headscale and NetBird (docs/plans/self-host.md, decision
/// 6). Each computer's own (`transfer::LOCAL_SETTINGS`): it is about the networks this machine is in.
pub const HOME_NETWORKS: SettingDefinition<Vec<String>> = SettingDefinition {
    key: "home_networks",
    scope: SettingScope::Global,
    description: "Сети дома",
    sensitive: false,
    parse: as_string_list,
};

/// The home's character was chosen with a voice of its own (clean-path check 18.11, item 70): once that voice is up on
/// the Турбо, the centre switches its «Голос» to the computer's by itself — unless the owner chose a voice by hand
/// after. `{"character": <id>, "armed": "1"|"0"}`: armed when the home's character changes to one with a package;
/// disarmed by the switch or by the owner's own choice (src/models/home_voice.rs).
/// `joined` — a computer joined a hub where nobody chose a voice: the hub takes its voice once it is ready there.
pub const HOME_VOICE_FOLLOW: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "home_voice_follow",
    scope: SettingScope::Global,
    description: "Голос персонажа включается сам, когда встал на Турбо",
    sensitive: false,
    parse: as_string_record,
};

/// The model the home's character speaks with on its Турбо, as the owner chose it at the centre (clean-path check
/// 18.11, item 40): by the character's id, or by its package's id when chosen before the package was installed. The
/// home's: it travels with the home.
pub const HOME_VOICE_ENGINES: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "home_voice_engines",
    scope: SettingScope::Global,
    description: "Модель голоса персонажа на Турбо",
    sensitive: false,
    parse: as_string_record,
};

/// A model or a voice the home chose for a computer that was away (docs/plans/hub-and-devices.md, stage 4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingChoice {
    /// The card's id among the computer's models.
    pub model: String,
    /// One voice of a card with several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// Its name for people, as the computer's own list said it.
    pub title: String,
    /// When it was made.
    pub at: String,
    /// The person who made it, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The work goes to this computer too, once it took the model.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub take: bool,
    /// The home's character when a voice was chosen: another one chosen since comes with its own voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    /// The computer refused it, in its own words: not given again, shown until another is chosen or this is called off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// An update the home asked of a computer: one that is away gets it when it is on the line again, a day after at the
/// latest; one that took it is kept here until its new version is seen, so that a computer that starts again is
/// «Обновляется», not away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingUpdate {
    /// The computer alone, or the speaker it gives its version to after it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When the computer took it, and the version it goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// What waits for one computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerWaits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<WaitingChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<WaitingChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<WaitingUpdate>,
}

impl ComputerWaits {
    pub fn is_empty(&self) -> bool {
        self.hearing.is_none() && self.voice.is_none() && self.update.is_none()
    }
}

/// What the home chose for its computers while they were away (crates/duowave-home/src/helpers/computer.rs), by a
/// computer's own id (`HelperSetting::helper_id`): it may be reached by two entries, and a new pairing keeps the id.
/// Given once it is on the line. The home's: it travels with the hub.
pub const COMPUTERS_WAITING: SettingDefinition<BTreeMap<String, ComputerWaits>> = SettingDefinition {
    key: "computers_waiting",
    scope: SettingScope::Global,
    description: "Выбрано для компьютеров, пока они спят",
    sensitive: false,
    parse: as_serde,
};

/// A computer's models and voices as it said them last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownComputer {
    pub at: String,
    /// The answer of its `/home/v1/computer?brief`.
    pub computer: Value,
}

/// The models and voices of the home's computers as last seen, by a computer's own id: a model is chosen for one that
/// sleeps out of these. Each hub's own (`transfer::LOCAL_SETTINGS`): the next one asks anew.
pub const COMPUTERS_KNOWN: SettingDefinition<BTreeMap<String, KnownComputer>> = SettingDefinition {
    key: "computers_known",
    scope: SettingScope::Global,
    description: "Модели и голоса компьютеров дома",
    sensitive: false,
    parse: as_serde,
};

/// How the update of one device ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    Failed,
    /// The device itself found nothing newer.
    Latest,
    /// Before it began: by a person, after a day of waiting, or with the device gone from the home.
    CalledOff,
    /// A speaker whose computer did not get the version it was to give it.
    Left,
}

/// One device of «Обновить всё» (crates/duowave-home/src/updates/home).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceUpdate {
    /// Its id in the list of the home's devices.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub to: String,
    /// A speaker takes it from the feed, without its computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
    /// When it was asked, or was last seen to go on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
    #[serde(default, skip_serializing_if = "crate::settings::definitions::is_zero")]
    pub tries: u32,
    /// A computer that slept: its update waits for it (`WaitingUpdate`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// Why it did not go in, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

fn is_zero(number: &u32) -> bool {
    *number == 0
}

/// «Обновить всё» as it goes, or as it ended last: the devices in the order they are updated.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeUpdate {
    /// The newest of the versions they get.
    pub version: String,
    pub at: String,
    /// Who pressed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub devices: Vec<DeviceUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
}

/// The hub goes on with it after its own update started it again. Each hub's own (`transfer::LOCAL_SETTINGS`).
pub const HOME_UPDATE: SettingDefinition<HomeUpdate> = SettingDefinition {
    key: "home_update",
    scope: SettingScope::Global,
    description: "Обновление всех устройств дома",
    sensitive: false,
    parse: as_serde,
};

/// On a Турбо: «Что этот компьютер даёт дому» (docs/plans/turbo-devices.md) — by the kind of a device (`midi`, `screen`,
/// `storage`, `folders`, `camera`, …), whether its home gets it. A kind not named here is given unless it is sensitive
/// (owner 20.11, 3: everything but the camera, the microphone and keyboard-like things). The computer's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurboShares {
    #[serde(default)]
    pub kinds: BTreeMap<String, bool>,
}

impl TurboShares {
    /// Whether the home gets this kind: as ticked, or by its default.
    pub fn gives(&self, kind: &str, sensitive: bool) -> bool {
        self.kinds.get(kind).copied().unwrap_or(!sensitive)
    }
}

pub const TURBO_SHARES: SettingDefinition<TurboShares> = SettingDefinition {
    key: "turbo_shares",
    scope: SettingScope::Global,
    description: "Что этот компьютер даёт дому",
    sensitive: false,
    parse: as_serde,
};

/// The computer's own ear (docs/plans/audio-interface-3.md, part К; src/channel in «Уши»): its switches in
/// «Настройки» → «Микрофон», and what the echo check found. This computer's own (`LOCAL_SETTINGS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TalkVoice {
    /// The talk's sounds: the walkie-talkie's «слушаю» and «услышала» (Handy's marimba), a call's start and end
    /// (duowave-ears `channel/mouth.rs`).
    #[serde(default = "yes")]
    pub sounds: bool,
    /// How loud they play, in percent of the sounds as made (owner 06.12: «громкость» on «Голос и слух»).
    #[serde(default = "full_volume")]
    pub sound_volume: u8,
    /// «Метки в звонке» (docs/plans/call-sounds.md; owner, 26.12): in a call a soft sound tells that the person has
    /// finished and that they may speak again. Apart from `sounds`.
    #[serde(default = "yes")]
    pub marks: bool,
    /// How loud the marks play, in percent of the marks as made.
    #[serde(default = "full_volume")]
    pub marks_volume: u8,
    /// Speaking over the computer stops it, where the system takes our own sound out of the microphone (К7).
    #[serde(default = "yes")]
    pub barge_in: bool,
    /// The strip over all windows (К8): a thin line at the top of the screen, opening into the island while a talk or
    /// a work goes on (docs/plans/voice-pill.md).
    #[serde(default = "yes")]
    pub strip: bool,
    /// The word on the computer (К10): the microphone is open all the time, its sound only for the word's program.
    #[serde(default)]
    pub word: bool,
    /// What the echo check found: whether the computer does not hear itself, and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<EchoCheck>,
    /// How the key «Сказать» drives a thought.
    #[serde(default)]
    pub activation: KeyActivation,
    /// A thought the key does not hold (a tap, «два нажатия», «Сказать») ends when the person is done, as «Чутьё»
    /// judges it — and at the next press too. Off: only the key ends it, as in Handy (the owner, 27.11).
    #[serde(default = "yes")]
    pub auto_end: bool,
    /// The microphone the computer's ear listens with, by its name; none — the system's (the owner, 28.11: another
    /// microphone can be chosen on the first steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// The speakers or headphones the computer's voice plays on, by name; none — the system's (owner, 19.12: chosen on
    /// the step «Доступы» with the microphone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// «Отвечать голосом» (docs/plans/continuous-talk.md, P1): the computer says its answers and notices. Off, it
    /// says nothing: an answer is shown on the island, a notice as a notification.
    #[serde(default = "yes")]
    pub aloud: bool,
    /// «Разговор после ответа» (docs/plans/continuous-talk-b.md, Б2): after an answer the computer's «Разговор» begins,
    /// and it listens on as in a session. Off by default.
    #[serde(default)]
    pub after_answer: bool,
    /// «Новости шагов» (docs/plans/continuous-talk-b9.md, step 5): the computer says a work's news — a step done, the
    /// person's words taken into its plan — outside «Разговор» too. Off by default: in «Разговор» they are said anyway.
    #[serde(default)]
    pub step_news: bool,
    /// «Вопросы программ вслух» (docs/architecture/program-sessions.md): a question a program shows in its own terminal
    /// is said aloud too, when nobody answered it there for a while. On by default; off, the screens alone show it.
    #[serde(default = "yes")]
    pub program_questions: bool,
    /// «Различать голоса» (docs/plans/voices-apart.md): each phrase heard after the person's own is held against their
    /// voice, so that a room's talk and a TV stay out of tasks. On by default.
    #[serde(default = "yes")]
    pub voices: bool,
    /// The app's own echo canceller (docs/plans/echo-canceller.md), for the microphones where the system has none; none —
    /// as the app has it on this system: a Mac has it on, Windows and Linux off, as it is on trial there (the owner, 26.12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canceller: Option<bool>,
}

impl Default for TalkVoice {
    fn default() -> TalkVoice {
        TalkVoice {
            sounds: true,
            sound_volume: 100,
            marks: true,
            marks_volume: 100,
            barge_in: true,
            strip: true,
            word: false,
            echo: None,
            activation: KeyActivation::default(),
            auto_end: true,
            input: None,
            output: None,
            aloud: true,
            after_answer: false,
            step_news: false,
            program_questions: true,
            voices: true,
            canceller: None,
        }
    }
}

/// How the key «Сказать» drives a thought — Handy's three modes (the owner, 27.11). A held key is ended by its release,
/// never by a pause; a thought it does not hold ends by «Чутьё» too while `auto_end` is on (the default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyActivation {
    /// Held at least `HOLD_MS`: the thought ends when it is let go; a tap: it goes on until the next press.
    #[default]
    HoldOrToggle,
    /// Held: the thought ends when it is let go, however short.
    PushToTalk,
    /// A press begins, the next press ends; letting go means nothing.
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchoCheck {
    /// The computer did not hear its own words: speaking over it works.
    pub ok: bool,
    /// When, ms since the epoch.
    pub at: u64,
}

pub const TALK_VOICE: SettingDefinition<TalkVoice> = SettingDefinition {
    key: "talk_voice",
    scope: SettingScope::Global,
    description: "Голос компьютера",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The key «Сказать» from any program (К4), as the app registers it: `Alt+Space`, `Control+Alt+Space`.
pub const TALK_KEY: SettingDefinition<String> = SettingDefinition {
    key: "talk_key",
    scope: SettingScope::Global,
    description: "Клавиша «Сказать»",
    sensitive: false,
    parse: |value| value.as_str().map(str::trim).filter(|key| !key.is_empty()).map(str::to_string),
};

/// The talk key that needs no permission: the usual one off a Mac, and on a Mac the one that stands in for the right ⌥
/// until Accessibility lets it be heard. There it is dictation's usual key, which goes before it.
pub const SPARE_TALK_KEY: &str = "Alt+Space";

/// The key the app takes when none was chosen, as in the panel (the owner, 26.12): on a Mac the right ⌥ alone, elsewhere
/// ⌥Space (the right Alt types letters on many Windows and Linux keyboards).
pub fn default_talk_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "AltRight"
    } else {
        SPARE_TALK_KEY
    }
}

/// The modifiers that may be the talk key alone, as the panel and handy-keys both name them.
pub const LONE_TALK_KEYS: [&str; 3] = ["AltRight", "MetaRight", "ControlRight"];

/// The talk key now: the one chosen, else the usual one. A dictation set on the right ⌥ before it became the talk's
/// keeps it: talk and dictation never share a key.
pub fn talk_key(settings: &super::SettingsService) -> String {
    settings.get(&TALK_KEY, None).unwrap_or_else(|| {
        // Dictation's setting is defined above the base (duowave-pc): its switch and its key are read as they are stored.
        let dictation = settings.raw("dictation").unwrap_or_default();
        let on = dictation.get("on").and_then(Value::as_bool).unwrap_or_default();
        let its = dictation.get("key").and_then(Value::as_str).filter(|_| on);
        let usual = default_talk_key();
        let held = its.is_some_and(|key| key == usual || (usual == "AltRight" && key == "OptRight"));
        if held { SPARE_TALK_KEY } else { usual }.to_string()
    })
}

/// The home's quiet hours (stage 3, «К6»; one setting for everything that speaks first, own-agent.md too): from and
/// to, minutes after midnight by the device's clock. Then the computer does not speak first: a notification instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    pub from: u16,
    pub to: u16,
}

impl Default for QuietHours {
    fn default() -> QuietHours {
        QuietHours { from: 23 * 60, to: 8 * 60 }
    }
}

impl QuietHours {
    /// Whether a minute of the day falls into them (they may cross midnight).
    pub fn holds(&self, minute: u16) -> bool {
        if self.from <= self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        }
    }
}

pub const QUIET_HOURS: SettingDefinition<QuietHours> = SettingDefinition {
    key: "quiet_hours",
    scope: SettingScope::Global,
    description: "Тихие часы",
    sensitive: false,
    parse: |value| {
        let minute = |name: &str| value.get(name).and_then(Value::as_u64).filter(|m| *m < 24 * 60).map(|m| m as u16);
        Some(QuietHours { from: minute("from")?, to: minute("to")? })
    },
};

/// The home's time zone, chosen by the person («Europe/Lisbon»): the quiet hours, the schedules, the night and the time
/// in answers go by it. Empty or none: this computer's own clock, on a station hub the station's.
pub const HOME_ZONE: SettingDefinition<String> = SettingDefinition {
    key: "home_zone",
    scope: SettingScope::Global,
    description: "Часовой пояс дома",
    sensitive: false,
    parse: |value| value.as_str().map(|zone| zone.trim().to_string()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_connectors_with_their_defaults() {
        let sip = (CONNECTOR_SIP.parse)(&json!({"url": "http://127.0.0.1:8088/ari", "user": "duowave"})).unwrap();
        assert!(sip.enabled);
        assert_eq!((sip.app.as_str(), sip.rtp_host.as_str(), sip.rtp_port), ("duowave", "127.0.0.1", 40_000));
        assert_eq!((CONNECTOR_LIVEKIT.parse)(&json!({})).unwrap(), LiveKitSetting::default());
        let telegram = (CONNECTOR_TELEGRAM.parse)(
            &json!({"enabled": false, "contacts": [{"name": "мама", "to": "1"}], "alertChat": "1"}),
        )
        .unwrap();
        assert!(!telegram.enabled);
        assert_eq!(telegram.contacts, vec![ContactEntry { name: "мама".into(), to: "1".into() }]);
        assert_eq!(telegram.alert_chat.as_deref(), Some("1"));
        let news = (CONNECTOR_NEWS.parse)(&json!({"feeds": [{"url": "https://tass.ru/rss/v2.xml", "topic": "main"}]}))
            .unwrap();
        assert!(news.feeds[0].enabled);
        assert_eq!(
            serde_json::to_value(&news).unwrap(),
            json!({"feeds": [{"url": "https://tass.ru/rss/v2.xml", "topic": "main", "enabled": true}]})
        );
        assert_eq!((CONNECTOR_HOME_ASSISTANT.parse)(&json!("not an object")), None);
    }

    /// The home and the gateway are known by their ids: a record without one is none, and a name is optional.
    #[test]
    fn the_home_and_this_gateway_are_read_only_with_an_id() {
        let home = (HOME_IDENTITY.parse)(&json!({"id": "h1"})).unwrap();
        assert_eq!(home, HomeIdentity { id: "h1".into(), name: None });
        assert_eq!(serde_json::to_value(&home).unwrap(), json!({"id": "h1"}), "no name stored while nobody gave one");
        assert_eq!((HOME_IDENTITY.parse)(&json!({"id": " "})), None);
        assert_eq!((HOME_IDENTITY.parse)(&json!({"name": "Дом"})), None);
        let me = (GATEWAY_SELF.parse)(&json!({"id": "g1", "name": "Кухня"})).unwrap();
        assert_eq!(me, GatewaySelf { id: "g1".into(), name: Some("Кухня".into()) });
        assert_eq!((GATEWAY_SELF.parse)(&json!("g1")), None);
    }

    #[test]
    fn parses_what_it_stored_and_nothing_else() {
        assert_eq!((MODE.parse)(&json!({"mode": "own"})), Some(ModeSetting { mode: PanelMode::Own }));
        assert_eq!((MODE.parse)(&json!({"mode": "fly"})), None);
        assert_eq!(
            (VOICE_INPUT.parse)(&json!({"input": "computer", "before": "relay"})),
            Some(VoiceInput { input: TalkInput::Computer, before: Some(PanelMode::Relay) })
        );
        assert_eq!((VOICE_INPUT.parse)(&json!({"input": "station"})), Some(VoiceInput::default()));
        assert_eq!((VOICE_INPUT.parse)(&json!({"input": "phone"})), None);
        assert_eq!(
            serde_json::to_value(VoiceInput { input: TalkInput::Computer, before: Some(PanelMode::Gateway) }).unwrap(),
            json!({"input": "computer", "before": "gateway"})
        );
        assert_eq!((PERSONA.parse)(&json!({"presetId": null, "text": "  Ты — Алиса  "})).unwrap().text, "Ты — Алиса");
        assert_eq!((PERSONA.parse)(&json!({"text": " "})), None);
        assert_eq!((AUTH_SECRET.parse)(&json!("short")), None);
        let household =
            (HOUSEHOLD.parse)(&json!({"role": "nobody", "restrictions": {"deny": ["use:calls", 5]}})).unwrap();
        assert_eq!(household.role, Role::Guest);
        assert_eq!(household.restrictions.deny, Some(vec!["use:calls".to_string()]));
        assert_eq!(household.agent, AgentByVoice::Safe, "tasks with no folder by default");
        let household = (HOUSEHOLD.parse)(&json!({"role": "member", "agent": "all"})).unwrap();
        assert_eq!(household.agent, AgentByVoice::All);
        let household = (HOUSEHOLD.parse)(&json!({"role": "member", "agent": "everything"})).unwrap();
        assert_eq!(household.agent, AgentByVoice::Safe, "an unknown choice is the default");
        let brain = (BRAIN.parse)(
            &json!({"fast": {"provider": "p", "model": "m"}, "smart": {"provider": "p", "model": ""}, "effort": "max"}),
        )
        .unwrap();
        assert_eq!(brain.fast, Some(BrainPick { provider: "p".into(), model: "m".into() }));
        assert_eq!(brain.smart, None);
        assert_eq!(brain.effort.as_deref(), Some("max"));
        assert_eq!((KEEP_REQUESTS.parse)(&json!(3651)), None);
        assert_eq!((KEEP_REQUESTS.parse)(&json!(-1)), None);
        let links = (STATION_LINKS.parse)(&json!({"192.168.1.5": {"fingerprint": "SHA256:x", "original": {"url": "wss://y", "quic": ""}}, "bad": {"x": 1}})).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(
            serde_json::to_value(&links["192.168.1.5"]).unwrap(),
            json!({"fingerprint": "SHA256:x", "original": {"url": "wss://y", "quic": ""}})
        );
    }
}
