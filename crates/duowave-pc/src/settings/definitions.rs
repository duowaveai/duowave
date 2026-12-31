//! The settings only a computer has — added to «Основание»'s `settings::definitions` under its name: the work folders
//! and the agents' programs (src/works), the model a Турбо's centre named for a character's voice.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use duowave_base::settings::definitions::*;

use crate::core::settings::{as_one_of, as_string, as_string_record, SettingDefinition, SettingScope};

/// A work folder (docs/plans/router-and-works.md, block A, 6; src/works): a folder on this computer the owner added in
/// the panel for the helper to work in. `kind` — how it is kept: only `git` in the first version (decision 9).
/// `agent` and `model` — its agent and the model for it; empty — the seat «Исполнитель» (Claude Code and its own
/// choice). `budget` — the folder's budget (router stage 2; stage 3's `maxUsd`, the ceiling of one run, is read as a
/// budget in dollars). `prepare` — commands for a fresh work copy; `checks` — the folder's own checks after a run;
/// `allow` — what the agent may run without a question, as Claude Code writes its rules (`Bash(npm test *)`; `git push`
/// too only when listed, decision 21).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkFolder {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default = "git_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Stage 3's ceiling of one run. From stage 2 a folder without `budget` reads it as its budget in dollars
    /// (works/folders.rs, `budget_of`), and it is kept equal to the budget's dollars for the panel that shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_usd: Option<f64>,
    /// The folder's budget: it holds over the general one, a work's own over it (router/budgets.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<crate::router::budgets::Budget>,
    /// The folder's set of models (router/sets.rs): over the home's, under one chosen for a work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(default)]
    pub prepare: Vec<String>,
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub allow: Vec<String>,
    /// The project card (step 2 of docs/plans/works-context.md): other names a person calls it by («лендинг»).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// A few short lines of the project's own `CLAUDE.md` or `AGENTS.md`, read when the card was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// Found by itself (from the folders of work systems' sessions), not yet confirmed: its first work asks once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
    /// The person said «нет» to it: not offered, not found again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// When a work last began in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at: Option<u64>,
}

fn git_kind() -> String {
    "git".into()
}

/// Whether this Mac app went to the home network once (src/permissions, docs/plans/permissions.md): true once the home
/// had a device or the person began connecting one. A record only: the announcer decides by the home's devices.
/// Local: each computer asks its own person.
pub const LOCAL_NETWORK_ASKED: SettingDefinition<bool> = SettingDefinition {
    key: "local_network_asked",
    scope: SettingScope::Global,
    description: "Компьютер спросил про локальную сеть",
    sensitive: false,
    parse: serde_json::Value::as_bool,
};

/// The work folders: each computer's own — its paths stay here (placement/transfer.rs, `LOCAL_SETTINGS`).
pub const WORK_FOLDERS: SettingDefinition<Vec<WorkFolder>> = SettingDefinition {
    key: "work_folders",
    scope: SettingScope::Global,
    description: "Рабочие папки",
    sensitive: false,
    parse: |value| {
        let list = value.as_array()?;
        Some(list.iter().filter_map(|item| serde_json::from_value(item.clone()).ok()).collect())
    },
};

/// The watch rules switched off, by their ids (src/works/watch, docs/plans/course-and-lessons.md, section 5): every
/// built-in rule is on until the admin switches it off. The computer's own: works run here.
pub const WORKS_WATCH_OFF: SettingDefinition<Vec<String>> = SettingDefinition {
    key: "works_watch_off",
    scope: SettingScope::Global,
    description: "Выключенные правила присмотра за работами",
    sensitive: false,
    parse: crate::core::settings::as_string_list,
};

/// How much of an event the export sends (src/works/export.rs): `course` — kinds, times, systems, models, tokens and
/// outcomes, no texts and no commands; `texts` — the events' lines and the commands too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportLevel {
    #[default]
    Course,
    Texts,
}

/// The event log's export as OpenTelemetry logs (src/works/export.rs, docs/plans/course-and-lessons.md, section 6):
/// off by default; the address the admin entered (an OTLP/HTTP collector, `/v1/logs` added when missing) and the
/// level. The computer's own: the export runs only on a computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorksExport {
    pub on: bool,
    pub url: String,
    pub level: ExportLevel,
}

pub const WORKS_EXPORT: SettingDefinition<WorksExport> = SettingDefinition {
    key: "works_export",
    scope: SettingScope::Global,
    description: "Выгрузка событий в OpenTelemetry",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// Where Claude Code's program is, when not on the search path (src/works/harness/claude_code.rs). Local.
pub const HARNESS_CLAUDE_PATH: SettingDefinition<String> = SettingDefinition {
    key: "harness_claude_path",
    scope: SettingScope::Global,
    description: "Где программа Claude Code",
    sensitive: false,
    parse: as_string,
};

/// How Claude Code pays for a run: `terminal` — its own sign-in, `key` — the gateway's key. Not set — «как в
/// терминале», and the panel asks to choose while it is not signed in. Local.
pub const HARNESS_CLAUDE_AUTH: SettingDefinition<String> = SettingDefinition {
    key: "harness_claude_auth",
    scope: SettingScope::Global,
    description: "Как платит Claude Code",
    sensitive: false,
    parse: |value| as_one_of(value, &["terminal", "key"]),
};

/// Where the programs of the agents' cards are, by the card's id, when not on the search path (stage 3б). Local.
pub const HARNESS_PATHS: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "harness_paths",
    scope: SettingScope::Global,
    description: "Где программы агентов",
    sensitive: false,
    parse: as_string_record,
};

/// When a person last chose this computer's hearing model and its voice, by `hearing` and `voice`: a choice the hub
/// kept while this computer was away gives way to a later one made here. This computer's own
/// (`transfer::LOCAL_SETTINGS`).
pub const COMPUTER_CHOICES: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "computer_choices",
    scope: SettingScope::Global,
    description: "Когда на этом компьютере выбрали модель и голос",
    sensitive: false,
    parse: as_string_record,
};

/// On a Турбо: the model its centre named for a character's voice, by the character's id — the voice goes with it
/// instead of the one this computer would pick. The Турбо's own.
pub const TURBO_VOICE_ENGINES: SettingDefinition<BTreeMap<String, String>> = SettingDefinition {
    key: "turbo_voice_engines",
    scope: SettingScope::Global,
    description: "Модель голоса персонажа, названная хабом",
    sensitive: false,
    parse: as_string_record,
};

/// Dictation in any program (docs/plans/dictation.md; src/dictation): this computer's own (placement/transfer.rs,
/// `LOCAL_SETTINGS`) — its key, its microphone and what hears it stay with the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dictation {
    /// «Диктовка в любой программе».
    pub on: bool,
    /// The key, as the app reads it: a combination (`Alt+Shift+Space`) or a modifier alone (`AltRight`, which handy-keys also reads as `OptRight`; `Fn`).
    pub key: String,
    /// The sounds at the start and the end (Handy's marimba), at the near ceiling and at a miss. Off unless chosen.
    pub sounds: bool,
    /// How loud they are, in percent of the sound as made.
    pub sound_volume: u8,
    /// The speakers or headphones they play on, by id; none — the system's own choice.
    pub sound_output: Option<String>,
    /// The computer's own sound muted while the person dictates, given back after.
    pub mute_while_dictating: bool,
    /// The language dictated in; none — the home's.
    pub language: Option<String>,
    /// What hears: this computer, or the cloud the person set up for hearing.
    pub hearing: DictationHearing,
    /// The microphone by its id; none — «Автоматически» (the built-in one instead of a Bluetooth headset).
    pub microphone: Option<String>,
    /// Typed letter by letter instead of pasted: for a program that takes no paste.
    pub typing: bool,
    /// Spoken commands («новая строка», «точка» said alone) act instead of being written.
    pub commands: bool,
    /// The pill on screen while dictating.
    pub pill: bool,
}

/// What hears a dictation: never the cloud unless chosen (docs/plans/dictation.md, principle 2). `Talk`, the default
/// (owner 19.12, variant Б): as talk hears (`computer_speech`), so one choice is enough; the cloud only when the person
/// chose it there. Call notes keep `Home` or `Cloud`: their panel offers no `Talk`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DictationHearing {
    #[default]
    Talk,
    Home,
    Cloud,
}

/// The dictation key when none was chosen: a combination needs no permission to be heard (owner's decision 3). On a Mac
/// ⌥Space, beside the talk's right ⌥ (the owner, 28.12).
pub fn default_dictation_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "Alt+Space"
    } else {
        "Control+Shift+Space"
    }
}

impl Default for Dictation {
    fn default() -> Dictation {
        Dictation {
            on: false,
            key: default_dictation_key().to_string(),
            sounds: false,
            sound_volume: 100,
            sound_output: None,
            mute_while_dictating: false,
            language: None,
            hearing: DictationHearing::Talk,
            microphone: None,
            typing: false,
            commands: true,
            pill: true,
        }
    }
}

pub const DICTATION: SettingDefinition<Dictation> = SettingDefinition {
    key: "dictation",
    scope: SettingScope::Global,
    description: "Диктовка в любой программе",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// Call notes («Встречи», docs/plans/hearing-core-and-apps.md, stage 3; src/meetings): this computer's own
/// (placement/transfer.rs, `LOCAL_SETTINGS`) — its microphone, its sound and what hears stay with the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meetings {
    /// «Заметки встреч» is on (docs/plans/simpler-hub.md, H8). Off: nothing is recorded, and the feature offers no key
    /// or button of its own; the notes already made stay. On by default, so a home that had it keeps it.
    pub on: bool,
    /// What the computer plays is recorded too, as «Собеседники»: the other side of a call.
    pub system_sound: bool,
    /// The microphone by its id; none — «Автоматически».
    pub microphone: Option<String>,
    /// What hears: this computer, or the cloud the person set up for hearing — as dictation's, never the other one
    /// by itself.
    pub hearing: DictationHearing,
    /// The language spoken; none — the language most of the meeting is in.
    pub language: Option<String>,
    /// How the notes are laid out: one of the hearing core's templates (`standard_meeting`, `client_call`, …).
    pub template: String,
    /// «Мышление» writes the notes as soon as a meeting ends; otherwise when the person asks («Сделать заметки»). The
    /// transcript goes to «Мышление»'s model either way, so it is off until the person turns it on.
    pub notes_at_end: bool,
}

/// The notes' layout when none was chosen.
pub const DEFAULT_MEETING_TEMPLATE: &str = "standard_meeting";

impl Default for Meetings {
    fn default() -> Meetings {
        Meetings {
            on: true,
            system_sound: true,
            microphone: None,
            hearing: DictationHearing::Home,
            language: None,
            template: DEFAULT_MEETING_TEMPLATE.to_string(),
            notes_at_end: false,
        }
    }
}

pub const MEETINGS: SettingDefinition<Meetings> = SettingDefinition {
    key: "meetings",
    scope: SettingScope::Global,
    description: "Записи встреч",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};
