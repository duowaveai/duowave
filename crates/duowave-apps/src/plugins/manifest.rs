//! A plugin's manifest (`manifest.json` beside its code): who it is, which Host API and placements it needs, its
//! budget, its rights and what it gives the gateway. It is checked whole before any of the plugin's code runs, and
//! every problem is told at once, in words the panel shows (docs/plugins/AUTHORING.md).
use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{json, Map, Value};

use super::phrases::Phrase;
use crate::core::availability::Placement;
use crate::mcp::mcp_tools::normalize_schema;
use crate::skills::capabilities::{is_capability, CapabilityName};
use crate::skills::media::media_types::MediaKind;
use crate::skills::router::STATION_CONTROLS;
use crate::skills::tools::tool_spec;

/// The manifest format this gateway reads.
pub const MANIFEST_SCHEMA: u64 = 1;
/// The Host API this gateway gives: `api` in a manifest is a requirement on it (`^1`).
/// 1.1 (stage 10): `host.call` — the household's content, other plugins' tools, the smart home — and answers said by
/// the model; additive, a plugin of `^1` still runs.
/// 1.2 (docs/plans/plugin-schedules.md): the turn timer — `continue.timeout`, «время вышло» said by the station
/// itself; additive, a plugin of `^1.1` still runs.
/// 1.3 (docs/plans/midi.md): the right `midi` — a MIDI keyboard at the computer, heard and played by the app's page;
/// additive, a plugin of `^1.2` still runs.
pub const HOST_API: semver::Version = semver::Version::new(2, 0, 0);

/// What a plugin may ask for. The budget is a limit the runtime keeps, not a hint.
pub const MAX_MEMORY_MB: u64 = 64;
/// An app on Node runs only on the computer: Node itself holds 40–60 MB, an engine like «Лента»'s more.
pub const MAX_NODE_MEMORY_MB: u64 = 1024;
pub const MAX_STORAGE_MB: u64 = 64;
const DEFAULT_MEMORY_MB: u64 = 4;
const DEFAULT_STORAGE_MB: u64 = 1;
const MAX_PHRASES: usize = 50;
const MAX_TOOLS: usize = 20;
/// What people call an app in a phrase (`names`): so many words, each of so many letters. A short one would be found at
/// the start of a word that is nobody's name.
const MAX_NAMES: usize = 8;
const NAME_LETTERS: std::ops::RangeInclusive<usize> = 4..=30;
const MAX_SETTINGS: usize = 30;
/// A licence line, as the catalog's card shows it.
pub const MAX_LICENSE: usize = 200;
/// An author's name, as the catalog's card shows it.
pub const MAX_AUTHOR: usize = 80;

/// Who made a package, for people: the catalog's card shows the name and a link to the page (a package of the
/// community: PR duowaveai/duowave-packages#1). Our own packages name none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Author {
    pub name: String,
    /// Their page, https only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// `author` of a manifest or a feed entry: a name («Silikin») or `{name, url}`; none when absent, or why not.
pub fn author_of(value: Option<&Value>) -> Result<Option<Author>, String> {
    let (name, url) = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(name)) => (name.as_str(), None),
        Some(Value::Object(fields)) => (
            fields.get("name").and_then(Value::as_str).unwrap_or_default(),
            match fields.get("url") {
                None | Some(Value::Null) => None,
                Some(url) => Some(url.as_str().unwrap_or_default()),
            },
        ),
        Some(_) => return Err(crate::tr!(plugins::author_name_as)),
    };
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_AUTHOR || name.contains(['\n', '\r']) {
        return Err(crate::tr!(plugins::author_name_one, MAX_AUTHOR = MAX_AUTHOR));
    }
    let url = match url {
        None => None,
        Some(url) => match url::Url::parse(url.trim()) {
            Ok(page) if page.scheme() == "https" && page.host_str().is_some() && url.len() <= 300 => {
                Some(page.to_string())
            }
            _ => return Err(crate::tr!(plugins::author_url_https)),
        },
    };
    Ok(Some(Author { name: name.to_string(), url }))
}

/// Events a plugin may follow: the coarse ones, without anyone's words; and what the station said of the plugin's
/// own item our player plays (stage 5а) — `player.silent` and `player.failed` may be answered with what to play
/// instead.
pub const PLUGIN_EVENTS: &[&str] = &[
    "station.connected",
    "station.disconnected",
    "mode.changed",
    "homeServer.up",
    "homeServer.down",
    "player.started",
    "player.stopped",
    "player.failed",
    "player.silent",
];

/// What a package is. One format for every kind — the catalog will carry them all, by `kind`: a plugin runs its code
/// in the gateway; an app is a program of its own beside it (stage 9 of the plan); a character, a theme, an agent's
/// card and the recipes carry data and need no code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    Plugin,
    App,
    Character,
    Theme,
    /// An agent's card (docs/plans/router-and-works.md, 7б): which program to install, how to run it over the Agent
    /// Client Protocol, how to check its sign-in. Data: the host never switches it on, the socket of the works runs
    /// the program the person installed.
    Agent,
    /// «Рецепты» (docs/plans/widgets-apps.md, §3): design principles, recipes and examples every builder reads. Data:
    /// no backend, no panel, no rights; the host never runs anything of it.
    Recipes,
    /// A skill for the home's agents (docs/plans/agent-first.md, §8): an Agent Skills folder, `SKILL.md` and its
    /// files. Data: the agents read it, the host never runs anything of it.
    Skill,
    /// A connection card (docs/plans/connections.md, §1): how to reach a service's MCP server and sign in to it. Data
    /// in the feed's entry: «Подключить» adds a connection from it, nothing is downloaded or run as a package.
    Connection,
    /// A set (docs/plans/connections.md, §4): skills for the home's agents, the apps it installs and the services it
    /// works with. Text only: the agents read its skills, its apps install as packages of their own.
    Set,
    /// The texts of an app that come out apart from it (content.rs): stories, rules, words. Data: the app whose
    /// manifest names it reads them, the host never runs anything of it, and it is no app of its own to people.
    Content,
}

impl PackageKind {
    pub const ALL: [PackageKind; 10] = [
        PackageKind::Plugin,
        PackageKind::App,
        PackageKind::Character,
        PackageKind::Theme,
        PackageKind::Agent,
        PackageKind::Recipes,
        PackageKind::Skill,
        PackageKind::Connection,
        PackageKind::Set,
        PackageKind::Content,
    ];

    pub fn parse(text: &str) -> Option<PackageKind> {
        PackageKind::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PackageKind::Plugin => "plugin",
            PackageKind::App => "app",
            PackageKind::Character => "character",
            PackageKind::Theme => "theme",
            PackageKind::Agent => "agent",
            PackageKind::Recipes => "recipes",
            PackageKind::Skill => "skill",
            PackageKind::Connection => "connection",
            PackageKind::Set => "set",
            PackageKind::Content => "content",
        }
    }

    /// Data, nothing of it runs in the host: a character, a theme, an agent's card, the recipes, a skill, a connection
    /// card, a set, an app's texts.
    pub fn is_data(self) -> bool {
        matches!(
            self,
            PackageKind::Character
                | PackageKind::Theme
                | PackageKind::Agent
                | PackageKind::Recipes
                | PackageKind::Skill
                | PackageKind::Connection
                | PackageKind::Set
                | PackageKind::Content
        )
    }

    /// Why the plugin host does not switch a package of this kind on; none for a plugin and an app (its program runs
    /// under the apps' supervisor, its functions are called over HTTP — stage 9).
    pub fn not_a_plugin(self) -> Option<String> {
        match self {
            PackageKind::Plugin | PackageKind::App => None,
            PackageKind::Character => Some(crate::tr!(plugins::character_is_not)),
            PackageKind::Theme => Some(crate::tr!(plugins::theme_is_not)),
            PackageKind::Agent => Some(crate::tr!(works::agent_is_not)),
            PackageKind::Recipes => Some(crate::tr!(plugins::recipes_are_not)),
            PackageKind::Skill => Some(crate::tr!(plugins::skill_is_not)),
            PackageKind::Connection => Some(crate::tr!(plugins::connection_is_not_app)),
            PackageKind::Set => Some(crate::tr!(plugins::set_is_not)),
            PackageKind::Content => Some(crate::tr!(plugins::content_is_not)),
        }
    }
}

/// The engine a package's code runs in (`runtime`): JavaScript in QuickJS, WebAssembly in wasmi, an MCP server over
/// the network, or — an app's — a program of its own: a build per platform (`process`) or a script the gateway's own
/// Node runs (`node`, src/apps/node.rs; docs/plans/feed.md, stage 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    Js,
    Wasm,
    Mcp,
    Process,
    Node,
}

impl Runtime {
    pub fn as_str(self) -> &'static str {
        match self {
            Runtime::Js => "js",
            Runtime::Wasm => "wasm",
            Runtime::Mcp => "mcp",
            Runtime::Process => "process",
            Runtime::Node => "node",
        }
    }

    /// The file of its code beside the manifest, if it has one.
    pub fn code_file(self) -> Option<&'static str> {
        match self {
            Runtime::Js => Some("backend.js"),
            Runtime::Wasm => Some("backend.wasm"),
            Runtime::Mcp | Runtime::Process | Runtime::Node => None,
        }
    }
}

/// A right of a plugin, as the manifest names it (Host API 2, docs/plans/bus.md, «Один способ»): only two kinds —
/// where on the internet it goes, and what in the house it reaches on the bus. What it gives (phrases, tools,
/// sources, events) is said in `contributes`, its own store and folder are its own: none of these is a right.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    /// `net:<host>`: `http.fetch` to this host; `net:*.example.com` to its subdomains.
    Net(String),
    /// `see:<адрес>`, `listen:…`, `call:…`, `edit:…`: a step of the ladder towards a pattern of addresses on the bus
    /// (src/bus): `call:system/voice`, `call:app/notes`, `listen:device/midi`, `edit:files/home/Documents/*`. Asked
    /// of a person the first time it is needed, like a phone; a built-in app has its own from the start.
    Bus { level: crate::bus::Level, pattern: crate::bus::Pattern },
}

/// What a right of Host API 1 became (docs/plans/bus.md, «Один способ»): for the message that refuses the old word.
pub fn right_now(old: &str) -> Option<String> {
    Some(match old {
        "voice.intents" | "llm.tools" | "media.source" | "events" => crate::tr!(plugins::not_needed_contributes),
        "kv" | "files" => crate::tr!(plugins::not_needed_it),
        "voice.say" => "call:system/voice".to_string(),
        "llm.chat" => "call:system/brain".to_string(),
        "tools.call" => crate::tr!(plugins::call_app_id),
        "smart_home" => "call:system/smart-home".to_string(),
        "content:music" | "content:tales" => "call:system/content".to_string(),
        "notify" => "call:system/notify".to_string(),
        "schedule" => "call:system/schedule".to_string(),
        "midi" => "listen:device/midi".to_string(),
        "lan.mdns" => crate::tr!(plugins::not_needed_it_is),
        _ => return None,
    })
}

impl Permission {
    pub fn parse(text: &str) -> Option<Permission> {
        for (prefix, level) in [
            ("see:", crate::bus::Level::See),
            ("listen:", crate::bus::Level::Listen),
            ("call:", crate::bus::Level::Call),
            ("edit:", crate::bus::Level::Edit),
        ] {
            if let Some(pattern) = text.strip_prefix(prefix) {
                return crate::bus::Pattern::parse(pattern).ok().map(|pattern| Permission::Bus { level, pattern });
            }
        }
        let host = text.strip_prefix("net:")?;
        host_pattern(host).then(|| Permission::Net(host.to_string()))
    }

    pub fn name(&self) -> String {
        match self {
            Permission::Net(host) => format!("net:{host}"),
            Permission::Bus { level, pattern } => format!("{}:{pattern}", level.as_str()),
        }
    }
}

/// A host name in lower case, or `*.` and one: no scheme, no port, no path.
fn host_pattern(host: &str) -> bool {
    let name = host.strip_prefix("*.").unwrap_or(host);
    let labels: Vec<&str> = name.split('.').collect();
    !name.is_empty()
        && name.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// Whether a host is one of the permitted patterns.
pub fn host_allowed(patterns: &[String], host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    patterns.iter().any(|pattern| match pattern.strip_prefix("*.") {
        Some(domain) => host.len() > domain.len() + 1 && host.ends_with(&format!(".{domain}")),
        None => *pattern == host,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// The runtime's memory limit: the plugin's calls fail above it, the gateway stays. For an app's program: what it
    /// holds at the least — raised by `memory_for` when it says it uses something heavier.
    pub memory_mb: u64,
    /// `budget.memoryMbFor`: an app's program that names what it uses in its health answer (`uses`, e.g. the VPN's
    /// protocols) is given this much for the heaviest of them (Windows test 21.11: a Station Mini 2 with 23 MB free
    /// could not take the VPN's one 24 MB, which only WireGuard and AnyTLS need). Names compared without case.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub memory_for: std::collections::BTreeMap<String, u64>,
    /// Its `kv` store at most this big.
    pub storage_mb: u64,
    /// Its own folder on the bus (`files/app/<id>`) at most this big on a computer; the station keeps all files within
    /// its 5 MB (src/bus/providers/files.rs).
    pub files_mb: u64,
    /// Long tasks an app runs at once (src/tasks): one unless it asks for more, four at most.
    pub tasks: u32,
}

impl Budget {
    /// The memory for what an app's program says it uses: its base, raised to the heaviest declared use among them —
    /// and which use that is. Nothing declared or nothing named: the base.
    pub fn memory_for_uses(&self, uses: &[String]) -> (u64, Option<String>) {
        let mut need = (self.memory_mb, None);
        for used in uses {
            let declared = self.memory_for.iter().find(|(name, _)| name.eq_ignore_ascii_case(used.trim()));
            if let Some((name, mb)) = declared {
                if *mb > need.0 {
                    need = (*mb, Some(name.clone()));
                }
            }
        }
        need
    }

    /// The most it may ask for: the base or its heaviest declared use.
    pub fn memory_most(&self) -> u64 {
        self.memory_for.values().copied().fold(self.memory_mb, u64::max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingType {
    String,
    Number,
    Boolean,
    /// A list of items of the same fields (`fields`), each with its own values and its own keys: several projects of
    /// one service each with its token, several accounts, several services each with its address and key. The app
    /// reads an array of items, each with its `id`; a secret field of an item is kept in the safe as the item's own
    /// (`item_secret`), never among the settings (the owner's word of 13.12: «не проект-ключ, а вообще item-ключ»).
    List,
}

/// The most items of a list setting, and the most fields of its item.
pub const MAX_ITEMS: usize = 50;
const MAX_ITEM_FIELDS: usize = 12;

/// A list item's id: what the gateway gave it (`i` and 8 hex digits) or one the app kept — latin letters, digits, `_`
/// and `-`, 24 characters at most.
pub fn item_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The name of a list item's secret field in the safe, under the app's own prefix: `<list>.<item>.<field>`.
pub fn item_secret(list: &str, item: &str, field: &str) -> String {
    format!("{list}.{item}.{field}")
}

/// What the panel sees of a secret setting that is set: never the value itself. A save that brings it back keeps the
/// value stored.
pub const SECRET_SHOWN: &str = "••••••";

/// A setting the panel draws a field for; the plugin reads its value through `settings`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingSpec {
    pub key: String,
    pub r#type: SettingType,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// For a string: the values to pick from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    /// `"secret": true` (a string): a private link, a token. The plugin's backend reads it as it is; the panel — the
    /// package's view and the plugin's own part — sees only `SECRET_SHOWN`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// `"optional": true`: the app works without it (a key for an extra, a channel to publish to) — the panel says it
    /// may stay empty, and a secret one is not a key the app waits for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// `"required": true` on a plain setting: the app works only once it is filled in (a project, a server's address),
    /// as a secret one is a key it waits for. A plain setting is not waited for without it: the weather's place has
    /// its own fallbacks (docs/plugins/AUTHORING.md).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// A secret's rights, in the service's own words and as written (`Read & Write`, `repo, workflow`): the panel
    /// shows them at the field, and a refusal of the key names them. Never translated (docs/plans/app-key-rights.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
    /// A secret's «where to get it»: plain text in the app's language, `locales.<code>.settings.<key>.where` for others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<String>,
    /// A list's item: its fields, each a setting of its own (no list in a list).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SettingSpec>,
}

/// The longest rights line (`needs`) and «where to get it» line (`where`) of a secret setting.
const MAX_NEEDS: usize = 120;
const MAX_WHERE: usize = 300;

impl SettingSpec {
    /// What the app waits for: a secret that is not optional or a plain setting marked required, with no default and
    /// no value yet.
    pub fn waited(&self, set: bool) -> bool {
        if self.r#type == SettingType::List {
            // `set` of a list: it is complete (`PluginHost::setting_done`) — every item has what it needs, and a
            // required one has an item.
            return !set;
        }
        (if self.secret { !self.optional } else { self.required }) && self.default.is_none() && !set
    }

    /// Whether a value fits the setting.
    pub fn accepts(&self, value: &Value) -> bool {
        match (self.r#type, value) {
            (SettingType::List, Value::Array(items)) => {
                items.len() <= MAX_ITEMS
                    && items.iter().all(|item| {
                        item.as_object().is_some_and(|item| {
                            item.iter().all(|(key, value)| match key.as_str() {
                                "id" => value.as_str().is_some_and(item_id_ok),
                                key => self
                                    .fields
                                    .iter()
                                    .find(|field| field.key == key)
                                    .is_some_and(|field| value.is_null() || field.accepts(value)),
                            })
                        })
                    })
            }
            (SettingType::String, Value::String(text)) => {
                text.chars().count() <= 1000 && self.options.as_ref().is_none_or(|options| options.contains(text))
            }
            (SettingType::Number, Value::Number(_)) | (SettingType::Boolean, Value::Bool(_)) => true,
            _ => false,
        }
    }
}

/// Phrases the station hears that go to one of the plugin's functions.
#[derive(Debug, Clone)]
pub struct IntentSpec {
    pub phrases: Vec<Phrase>,
    pub handler: String,
    /// The capability it serves: the speaker's right to it (`use:radio`) and its route apply. Without one, the
    /// plugins' own (`plugins`).
    pub capability: CapabilityName,
}

/// A tool for «Мозг» in MCP's form: a name, a description, a JSON Schema of its input.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    /// Its title as people read it (MCP's `title`, or `annotations.title`): a sheet before it names the action so. None:
    /// the description's first sentence does.
    pub title: Option<String>,
    pub description: String,
    pub input: Value,
    pub handler: String,
    pub capability: CapabilityName,
    /// MCP's `readOnlyHint`: it changes nothing, so it stays offered after a text from outside the house.
    pub read_only: bool,
    /// MCP's `destructiveHint` (it removes) or `openWorldHint` (it reaches outside): a dangerous handle on the bus.
    pub danger: Option<crate::bus::danger::Danger>,
}

/// A source of media for our player: its function takes `{query, limit}` and gives items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSpec {
    pub id: String,
    pub kind: MediaKind,
    pub handler: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSpec {
    pub name: String,
    pub handler: String,
}

/// A rhythm of `contributes.schedules` (docs/plans/plugin-schedules.md): when, and what — the plugin's function or a
/// ready answer the gateway says itself (the owner's decision 8, 12.11.2026: it never loads the plugin, so it costs
/// the station no memory and a phone can make it a system notification).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleSpec {
    pub id: String,
    pub title: String,
    pub when: super::schedule::When,
    pub then: super::schedule::Then,
}

#[derive(Debug, Clone, Default)]
pub struct Contributes {
    pub intents: Vec<IntentSpec>,
    pub tools: Vec<ToolSpec>,
    pub media: Vec<MediaSpec>,
    pub events: Vec<EventSpec>,
    /// Rhythms: it acts by itself in time (plugins/schedule.rs).
    pub schedules: Vec<ScheduleSpec>,
    /// Its part on the bus (src/bus, Host API 1.4): personal and dangerous handles, the news it tells, the news it
    /// listens to, the function that answers in words.
    pub bus: BusSpec,
    /// The panel's part, themes and characters: kept as they are for the panel (stage 5) and the characters
    /// (docs/plans/characters.md); the plugin host does not read them.
    pub panel: Option<Value>,
    pub themes: Option<Value>,
    pub characters: Option<Value>,
    /// Words of its own that wake the station (src/activator): an app that hears them asks for it by a letter.
    pub activators: Vec<ActivatorSpec>,
    /// It is the home's word app: beside its own word it hears the ones the characters' packages bring (words.rs).
    pub character_words: bool,
}

/// An app's word that wakes the station: the ear contract's (src/ear/word.rs).
pub use crate::ear::word::ActivatorSpec;

/// An app's own words at most.
pub const MAX_ACTIVATORS: usize = 4;

/// A package that goes with this one (`companions`): its id, and why — the words of the offer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Companion {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// Packages that go with one, at most.
pub const MAX_COMPANIONS: usize = 4;

/// `companions`: `[{id, why?}]` — other packages, not itself, each once.
fn companions(root: &Map<String, Value>, id: &str, problems: &mut Vec<String>) -> Vec<Companion> {
    let items = match root.get("companions") {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(items)) => items,
        Some(_) => {
            problems.push(crate::tr!(services::companions_list_of));
            return Vec::new();
        }
    };
    if items.len() > MAX_COMPANIONS {
        problems.push(crate::tr!(services::companions_up_to, max = MAX_COMPANIONS));
    }
    let mut out: Vec<Companion> = Vec::new();
    for (index, item) in items.iter().enumerate().take(MAX_COMPANIONS) {
        let other = item.get("id").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if !valid_id(&other) || other == id || out.iter().any(|known| known.id == other) {
            problems.push(crate::tr!(services::companions_index_id, index = index));
            continue;
        }
        let why = item
            .get("why")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|why| !why.is_empty())
            .map(|why| why.chars().take(200).collect());
        out.push(Companion { id: other, why });
    }
    out
}

/// The texts of an app that come out apart from it (`content`; content.rs): the package they are in, and the versions
/// the app can read. The range's major number is the layout: texts laid out anew are a new major, and an app that does
/// not know it stays with the ones it knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentNeed {
    pub id: String,
    pub version: semver::VersionReq,
}

/// `content`: `{ "id": "p-…", "version": "^1" }`, an app's alone — its program reads the folder; never itself.
fn content_need(
    root: &Map<String, Value>,
    kind: PackageKind,
    id: &str,
    problems: &mut Vec<String>,
) -> Option<ContentNeed> {
    let given = match root.get("content") {
        None | Some(Value::Null) => return None,
        Some(given) => given,
    };
    if kind != PackageKind::App {
        problems.push(crate::tr!(plugins::content_only_app));
        return None;
    }
    let field = |key: &str| given.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let (other, version) = (field("id"), field("version"));
    let version = (!version.is_empty()).then(|| semver::VersionReq::parse(version).ok()).flatten();
    match version {
        Some(version) if valid_id(other) && other != id => Some(ContentNeed { id: other.to_string(), version }),
        _ => {
            problems.push(crate::tr!(plugins::content_id_and_version));
            None
        }
    }
}

/// `contributes.bus` (src/bus, docs/plans/bus.md).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BusSpec {
    /// Handles open only to a link made for them (its tools and panel functions by name).
    pub private: Vec<String>,
    /// Handles it marks dangerous itself: a mark may only be added, never taken away.
    pub danger: std::collections::BTreeMap<String, crate::bus::danger::Danger>,
    /// The news it tells (`host.bus.tell`).
    pub emits: Vec<String>,
    /// The news it listens to: whose (a pattern), which, and its function that takes it.
    pub on: Vec<OnSpec>,
    /// Its function that answers a question in words (`host.bus.ask`).
    pub ask: Option<String>,
}

impl BusSpec {
    /// Nothing on the bus: no personal or dangerous handle, no news told or heard, no answer in words.
    pub fn is_empty(&self) -> bool {
        self.private.is_empty()
            && self.danger.is_empty()
            && self.emits.is_empty()
            && self.on.is_empty()
            && self.ask.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OnSpec {
    pub from: crate::bus::Pattern,
    pub event: String,
    pub handler: String,
}

/// A name of news: lower case letters, digits, `.`, `-`, `_`, a letter first.
pub fn news_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
}

/// Whether a package's `runs` fit a placement: named, or a station with its Турбо for an app for the station.
pub fn fits(runs: &[Placement], placement: Placement) -> bool {
    runs.contains(&placement) || (placement == Placement::StationServer && runs.contains(&Placement::Station))
}

/// One of `names`: a single word, as a phrase has it once normalized (no punctuation left but what stands inside a
/// word). The signs inside a word are its letters' («यूट्यूब»), so it is not asked to be letters and digits alone.
fn said_name(name: &str) -> bool {
    let name = crate::skills::text::normalize(name);
    NAME_LETTERS.contains(&name.chars().count())
        && name.contains(char::is_alphabetic)
        && !name.contains([' ', '-', '\'', ':'])
}

#[derive(Debug, Clone)]
pub struct Manifest {
    /// `plugin` when the manifest does not say.
    pub kind: PackageKind,
    pub id: String,
    pub version: semver::Version,
    pub title: String,
    pub description: Option<String>,
    /// Its licence for people, one line («CC BY-NC 4.0, некоммерчески»): every kind may carry one.
    pub license: Option<String>,
    /// Who made it (`author`): shown on the catalog's card.
    pub author: Option<Author>,
    /// The Host API it needs, as written (`^1`).
    pub api: String,
    /// Its engine: `js` when the manifest does not say.
    pub runtime: Runtime,
    /// `runtime: mcp`: the MCP server's address (`mcp.url`), on a host of its `net:` rights.
    pub mcp_url: Option<String>,
    /// `runtime: node`: the script Node starts (`node.entry`, a path in the package; `index.js` when not said).
    pub node_entry: Option<String>,
    /// An app's programs by platform (`targets`), and how it is asked whether it is well (`health`).
    pub targets: std::collections::BTreeMap<String, Target>,
    pub health: HealthCheck,
    pub runs: Vec<Placement>,
    /// `"prefer": "home"`: on a station, its calls go to the helper that gives the apps while one is up (src/helpers);
    /// the station runs it only when none is and it fits there.
    pub prefer_home: bool,
    /// `"resident": true` (an app only): its program runs the whole time it is switched on — started when switched on
    /// and when the gateway starts, never unloaded for idling or to make room. A receiver (AirPlay) that a phone finds
    /// by itself is no use started at the first call.
    pub resident: bool,
    /// `"personal": true` (docs/plans/duogram-page.md, part 1): it keeps something of each person's own — their
    /// account, their messages. The hub tells such an app, and no other, who called it (`request.person`, person.rs).
    pub personal: bool,
    /// `companions`: packages that go with this one — a character and its word that wakes the station, later its voice
    /// apart. Each names the other; installing one offers the other, and its card shows it (docs/plugins/AUTHORING.md,
    /// «Пакеты-пара»).
    pub companions: Vec<Companion>,
    /// `content` (an app only): the package its texts come in, updated apart from it (content.rs).
    pub content: Option<ContentNeed>,
    pub budget: Budget,
    pub permissions: Vec<Permission>,
    pub settings: Vec<SettingSpec>,
    pub contributes: Contributes,
    /// `dataVersion`: the kind of the data it keeps, raised by its author when that changes (docs/plans/
    /// package-history.md): a step back of the code alone across a change of it is marked risky.
    pub data_version: Option<u32>,
    /// `covers`: what it does, in the words of the connection cards' sections (`calendar`, `mail`, `files`…). An app
    /// that still waits for its setting is switched off when a connection of the same kind comes up, and the hub's
    /// hint names both ways (docs/plans/connections.md, «Apps and connections of one kind»).
    pub covers: Vec<String>,
    /// `connects`: the services of «Подключения» (their ids there: `telegram`) the app signs in to with the person's own
    /// account. The service's window offers the app beside the hub's own way (docs/plans/duogram-page.md).
    pub connects: Vec<String>,
    /// `names`: what people call it in a phrase, in every language it hears («ютуб», «youtube»), normalized. A phrase of
    /// its own with such a word is the app's whatever the route of its capability says: the person named it.
    pub names: Vec<String>,
    /// `languages` (docs/plans/i18n.md): the languages it speaks, the first the one its own texts are in. Not given —
    /// `["ru"]`, the household's first language.
    pub languages: Vec<String>,
    /// `locales.<code>`: its texts in the other languages it speaks.
    pub locales: std::collections::BTreeMap<String, LocaleTexts>,
    /// An agent's card: its program, its command over ACP, its sign-in (kind `agent` only).
    pub agent: Option<AgentCard>,
}

/// An agent's card (docs/plans/router-and-works.md, 7б): only data. `program` — the program the person installs
/// themselves (`install` — the command to say to them; `check` — the arguments that print its version; `minVersion`);
/// `acp` — the arguments that start it as an Agent Client Protocol agent and the protocol's version; `signin` — the
/// arguments that answer exit 0 when the person is signed in, and what to tell them; `model` — whether a model can be
/// chosen and where the agent's model goes (`agent` — the agent's cloud, `duowave` — through our router, block Б);
/// `resume` — the command that opens a session in a terminal (`{session}`); `asks` — whether in this mode it asks
/// before its commands (false — it does everything without questions); `site`, `terms` — its pages; `system` — the
/// block of a work system (docs/plans/work-systems.md, «The system card»): which command does what, read by the
/// command plug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCard {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terms: Option<String>,
    pub program: AgentProgram,
    pub acp: AgentAcp,
    pub signin: AgentSignin,
    pub model: AgentModel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asks: Option<bool>,
    /// The block `system`, as checked (`system_block`): plain data the command plug reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<Value>,
    /// The block `sessions`, as checked (`sessions_block`): how the sessions a person begins in the program by hand are
    /// heard and gone on with (docs/plans/agent-sessions.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<Value>,
}

/// The verbs of a card's block `system` (docs/plans/work-systems.md, «The system card»).
pub const SYSTEM_VERBS: [&str; 9] = ["ready", "places", "start", "list", "status", "tell", "stop", "result", "open"];
/// What an argument of a verb may be as a whole placeholder.
const SYSTEM_PLACEHOLDERS: [&str; 3] = ["{place}", "{work}", "{when}"];
/// The contract's states a system's own words map to.
pub(super) const SYSTEM_STATES: [&str; 9] =
    ["queued", "working", "waits_person", "waits_limit", "ready", "unfinished", "failed", "stopped", "interrupted"];
/// The plugs that lead a system by its card.
const SYSTEM_PLUGS: [&str; 2] = ["command", "mcp"];
/// What a value of a verb's MCP arguments may be as a whole placeholder: there the person's words may go too, as an
/// argument of a tool is plain JSON.
const SYSTEM_MCP_PLACEHOLDERS: [&str; 5] = ["{place}", "{work}", "{when}", "{task}", "{text}"];
/// The most a block `system` may be, as JSON.
const SYSTEM_MAX: usize = 16 * 1024;

/// A card's block `system`, checked: the plug is one we have, the contract 1; each verb is a list of arguments in which
/// a placeholder is a whole argument (`{place}`, `{work}`, `{when}`) — never a part of one, so a value never becomes a
/// flag or a shell; the person's words go by stdin only (`task`, `text`); the paths into answers are plain words; the
/// states map to the nine of the contract.
pub fn system_block(value: &Value, problems: &mut Vec<String>) -> Option<Value> {
    let start = problems.len();
    let Some(block) = value.as_object() else {
        problems.push(crate::tr!(works::system_system_s));
        return None;
    };
    if serde_json::to_string(value).map(|text| text.len()).unwrap_or(usize::MAX) > SYSTEM_MAX {
        problems.push(crate::tr!(works::system_system_s_block));
        return None;
    }
    let plug = block.get("plug").and_then(Value::as_str).unwrap_or_default();
    if !SYSTEM_PLUGS.contains(&plug) {
        problems.push(crate::tr!(works::system_plug_command));
    }
    let short = |value: &Value| value.as_str().is_some_and(|text| !text.trim().is_empty() && text.len() <= 100);
    if block.get("server").is_some_and(|server| !short(server)) {
        problems.push(crate::tr!(works::system_server_mcp));
    }
    if block.get("contract").and_then(Value::as_u64).unwrap_or(1) != 1 {
        problems.push(crate::tr!(works::system_contract_1));
    }
    let word = |value: &Value| value.as_str().is_some_and(|word| word.len() <= 100 && !word.contains('\n'));
    let paths = |value: &Value| match value {
        Value::String(_) => word(value),
        Value::Array(items) => items.len() <= 8 && items.iter().all(word),
        _ => false,
    };
    for verb in SYSTEM_VERBS {
        let Some(found) = block.get(verb) else { continue };
        let Some(found) = found.as_object() else {
            problems.push(crate::tr!(works::system_verb_object, verb = verb));
            continue;
        };
        // A tool of an MCP server (stage 8): its name, its server, its arguments; a placeholder a whole value.
        if let Some(via) = found.get("via") {
            if via.as_str() != Some("mcp") {
                problems.push(crate::tr!(works::system_verb_via, verb = verb));
                continue;
            }
            let tool = found.get("tool").and_then(Value::as_str);
            if !tool.is_some_and(|tool| !tool.is_empty() && tool.len() <= 100 && !tool.contains(char::is_whitespace)) {
                problems.push(crate::tr!(works::system_verb_tool, verb = verb));
            }
            let named = found.get("server").or(block.get("server"));
            if !named.is_some_and(short) {
                problems.push(crate::tr!(works::system_verb_server, verb = verb));
            }
            let args = found.get("args").map(|args| {
                args.as_object().is_some_and(|args| {
                    args.len() <= 16
                        && args.iter().all(|(key, value)| {
                            key.len() <= 60
                                && match value {
                                    Value::String(text) => {
                                        text.len() <= 200
                                            && (!text.contains('{') || SYSTEM_MCP_PLACEHOLDERS.contains(&text.as_str()))
                                    }
                                    Value::Number(_) | Value::Bool(_) => true,
                                    _ => false,
                                }
                        })
                })
            });
            if args == Some(false) {
                problems.push(crate::tr!(works::system_verb_args, verb = verb));
            }
            continue;
        }
        if plug == "mcp" {
            problems.push(crate::tr!(works::system_verb_in, verb = verb));
            continue;
        }
        let run = found.get("run").and_then(Value::as_array);
        let whole = run.is_some_and(|run| {
            run.len() <= 16
                && run.iter().all(|arg| {
                    arg.as_str().is_some_and(|arg| {
                        !arg.is_empty()
                            && arg.len() <= 100
                            && !arg.contains('\n')
                            && (!arg.contains('{') || SYSTEM_PLACEHOLDERS.contains(&arg))
                    })
                })
        });
        if !whole {
            problems.push(crate::tr!(works::system_verb_run, verb = verb));
        }
        if let Some(stdin) = found.get("stdin") {
            if !matches!(stdin.as_str(), Some("task" | "text")) {
                problems.push(crate::tr!(works::system_verb_stdin, verb = verb));
            }
        }
        for key in ["each", "id", "title", "state", "line", "path"] {
            if found.get(key).is_some_and(|value| !paths(value)) {
                problems.push(crate::tr!(works::system_verb_key, verb = verb, key = key));
            }
        }
        if let Some(when) = found.get("when") {
            let fits = when.as_object().is_some_and(|when| {
                when.iter().all(|(key, value)| matches!(key.as_str(), "now" | "after") && word(value))
            });
            if !fits {
                problems.push(crate::tr!(works::system_verb_when, verb = verb));
            }
        }
    }
    if let Some(states) = block.get("states") {
        let fits = states.as_object().is_some_and(|states| {
            states.len() <= 40
                && states.iter().all(|(key, value)| {
                    key.len() <= 40 && value.as_str().is_some_and(|state| SYSTEM_STATES.contains(&state))
                })
        });
        if !fits {
            problems.push(crate::tr!(works::system_states_system));
        }
    }
    if let Some(names) = block.get("names") {
        let fits = names.as_object().is_some_and(|names| {
            names.values().all(|said| {
                said.as_array().is_some_and(|said| {
                    said.len() <= 10
                        && said.iter().all(|name| name.as_str().is_some_and(|name| name.chars().count() <= 40))
                })
            })
        });
        if !fits {
            problems.push(crate::tr!(works::system_names_names));
        }
    }
    (problems.len() == start).then(|| value.clone())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProgram {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAcp {
    pub command: Vec<String>,
    pub protocol: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSignin {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The program's own sign-in, opened in a terminal at the person's press (docs/plans/agent-sessions.md, stage 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnSignin>,
}

/// A program's own sign-in: DuoWave opens it and never sees a password or a token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnSignin {
    /// The program that signs in, when the card's own one does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Its arguments; none: the program alone asks to sign in.
    pub open: Vec<String>,
    /// The arguments that answer exit 0 when the person is signed in; none: there is no such command.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub choose: bool,
    pub via: String,
}

/// Programs a card may never name: shells, interpreters, launchers and tools that run what they are given. A card
/// names an agent the person installed, never a way to run anything else.
const NOT_AGENTS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "cmd",
    "cmd.exe",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "node",
    "deno",
    "bun",
    "perl",
    "ruby",
    "php",
    "osascript",
    "env",
    "sudo",
    "su",
    "doas",
    "npx",
    "bunx",
    "pnpx",
    "pnpm",
    "npm",
    "yarn",
    "uvx",
    "uv",
    "pipx",
    "pip",
    "curl",
    "wget",
    "git",
    "rm",
    "mv",
    "cp",
    "dd",
    "find",
    "xargs",
    "open",
    "launchctl",
    "systemctl",
    "ssh",
    "scp",
    "nc",
    "awk",
    "sed",
    "tee",
    "chmod",
    "chown",
];

/// Whether a card may name this program: a plain name, and none of those that run what they are given.
pub(super) fn agent_program(name: &str) -> bool {
    let plain = !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.');
    plain && !NOT_AGENTS.contains(&name.to_lowercase().as_str())
}

/// An agent's card from the manifest's top-level fields (kind `agent`), or from a feed's entry `agent`.
pub fn agent_card(root: &Map<String, Value>, problems: &mut Vec<String>) -> Option<AgentCard> {
    let object = |key: &str| root.get(key).and_then(Value::as_object);
    let text_of = |value: Option<&Value>, limit: usize| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(limit).collect::<String>())
    };
    let link = |key: &str, problems: &mut Vec<String>| {
        let link = text_of(root.get(key), 300)?;
        if !link.starts_with("https://") {
            problems.push(crate::tr!(works::key_https_link, key = key));
            return None;
        }
        Some(link)
    };
    let args = |value: Option<&Value>, field: &str, problems: &mut Vec<String>| -> Vec<String> {
        let Some(value) = value else { return Vec::new() };
        let items = value
            .as_array()
            .map(|items| items.iter().map(|item| item.as_str().map(str::to_string)).collect::<Option<Vec<_>>>());
        match items {
            Some(Some(items))
                if items.len() <= 16
                    && items.iter().all(|item| !item.is_empty() && item.len() <= 100 && !item.contains('\n')) =>
            {
                items
            }
            _ => {
                problems.push(crate::tr!(works::field_list_of, field = field));
                Vec::new()
            }
        }
    };
    let site = link("site", problems);
    let terms = link("terms", problems);
    let program = object("program");
    let name = text_of(program.and_then(|program| program.get("name")), 64).unwrap_or_default();
    let plain = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.');
    if !plain {
        problems.push(crate::tr!(works::program_name_agent));
    } else if NOT_AGENTS.contains(&name.to_lowercase().as_str()) {
        problems.push(crate::tr!(works::program_name_name, name = name));
    }
    let program = AgentProgram {
        name,
        install: text_of(program.and_then(|program| program.get("install")), 300),
        check: args(program.and_then(|program| program.get("check")), "program.check", problems),
        min_version: text_of(program.and_then(|program| program.get("minVersion")), 32),
    };
    let acp = object("acp");
    let command = args(acp.and_then(|acp| acp.get("command")), "acp.command", problems);
    let protocol = acp.and_then(|acp| acp.get("protocol")).and_then(Value::as_u64).unwrap_or(1);
    let signin = object("signin");
    let own = signin.and_then(|signin| signin.get("own")).and_then(Value::as_object).map(|own| {
        let program = text_of(own.get("program"), 64);
        if program.as_deref().is_some_and(|program| !agent_program(program)) {
            problems.push(crate::tr!(works::program_name_name, name = program.clone().unwrap_or_default()));
        }
        OwnSignin {
            program,
            open: args(own.get("open"), "signin.own.open", problems),
            check: args(own.get("check"), "signin.own.check", problems),
        }
    });
    let signin = AgentSignin {
        check: args(signin.and_then(|signin| signin.get("check")), "signin.check", problems),
        hint: text_of(signin.and_then(|signin| signin.get("hint")), 300),
        own,
    };
    let model = object("model");
    let via = text_of(model.and_then(|model| model.get("via")), 16).unwrap_or_else(|| "agent".into());
    if via != "agent" && via != "duowave" {
        problems.push(crate::tr!(works::model_via_agent));
    }
    let model = AgentModel {
        choose: model.and_then(|model| model.get("choose")).and_then(Value::as_bool).unwrap_or(false),
        via,
    };
    let resume = text_of(root.get("resume"), 200);
    if resume.as_ref().is_some_and(|resume| !resume.contains("{session}")) {
        problems.push(crate::tr!(works::resume_command_needs));
    }
    let asks = root.get("asks").and_then(Value::as_bool);
    let system = root.get("system").and_then(|system| system_block(system, problems));
    let sessions = root.get("sessions").and_then(|block| super::sessions_block::sessions_block(block, problems));
    let acp = AgentAcp { command, protocol };
    Some(AgentCard { site, terms, program, acp, signin, model, resume, asks, system, sessions })
}

/// A setting's texts in one language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingTexts {
    pub title: Option<String>,
    pub description: Option<String>,
    pub r#where: Option<String>,
}

/// A package's texts in one language (`locales.<code>` of its manifest). What is missing is said in the next language
/// of the order (`Manifest::texts`), then in its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocaleTexts {
    pub title: Option<String>,
    pub description: Option<String>,
    /// By setting key: its title, description and, for a secret, where to get it.
    pub settings: std::collections::BTreeMap<String, SettingTexts>,
    /// By schedule id: its title.
    pub schedules: std::collections::BTreeMap<String, String>,
    /// By card id (`contributes.panel.cards`): its title.
    pub cards: std::collections::BTreeMap<String, String>,
    /// Its short name for the panel's dock (`contributes.panel.menu.short`).
    pub short: Option<String>,
    /// By the id of its own word (`contributes.activators`): the word as people of this language say it.
    pub activators: std::collections::BTreeMap<String, String>,
    /// By character id (`contributes.characters`): its title, description and tones' words, as the package gives
    /// them (`{title, description, tones: {<tone id>: {title, options: [labels]}}}`); the characters read them.
    pub characters: std::collections::BTreeMap<String, Value>,
    /// By tool name (`contributes.tools`): its title and its input's fields' titles, for people — the sheet before
    /// the tool and «Без вопроса» (docs/plans/i18n.md). A tool's description is the model's and is never translated
    /// for people.
    pub tools: std::collections::BTreeMap<String, ToolTexts>,
}

/// A tool's words for people in one language (`locales.<code>.tools.<name>`): `{title, input: {<key>: <title>}}`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolTexts {
    pub title: Option<String>,
    pub input: std::collections::BTreeMap<String, String>,
}

impl Manifest {
    /// The app has the right to give the gateway its connections (`system/network`, «VPN»): «Выход в интернет» takes
    /// them from it, and its own program goes out by itself.
    pub fn gives_connections(&self) -> bool {
        self.permissions.iter().any(|permission| match permission {
            Permission::Bus { level, pattern } => {
                *level >= crate::bus::Level::Call && pattern.to_string() == crate::bus::providers::system::NETWORK
            }
            Permission::Net(_) => false,
        })
    }

    /// The language of its own texts: the first of `languages`.
    pub fn source_language(&self) -> &str {
        self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE)
    }

    /// Its texts in the first language of `preferences` it speaks; none — its own texts serve (its source language
    /// came first, or it speaks none of them).
    pub fn texts(&self, preferences: &[String]) -> Option<&LocaleTexts> {
        for code in preferences {
            if code == self.source_language() {
                return None;
            }
            if let Some(texts) = self.locales.get(code) {
                return Some(texts);
            }
        }
        None
    }

    /// Its phrases in the first of `preferences` it has phrases in, else in its own language: the panel shows what to
    /// say in the interface's language, not every language mixed (owner's hand check 01.12). The voice hears all.
    pub fn phrases_in(&self, preferences: &[String]) -> Vec<String> {
        let own = self.source_language();
        let all = || self.contributes.intents.iter().flat_map(|intent| intent.phrases.iter());
        for code in preferences.iter().map(String::as_str).chain(std::iter::once(own)) {
            let shown: Vec<String> = all()
                .filter(|phrase| phrase.language.as_deref().unwrap_or(own) == code)
                .map(|phrase| phrase.template.clone())
                .collect();
            if !shown.is_empty() {
                return shown;
            }
        }
        Vec::new()
    }

    /// Its title in the first language of `preferences` it has one in.
    pub fn title_in(&self, preferences: &[String]) -> String {
        self.texts(preferences).and_then(|texts| texts.title.clone()).unwrap_or_else(|| self.title.clone())
    }

    /// The first word of its own (`contributes.activators`) as people say it, in the first language of `preferences`
    /// it has one in; None for an app without a word.
    pub fn word_in(&self, preferences: &[String]) -> Option<String> {
        let word = self.contributes.activators.first()?;
        let told = self.texts(preferences).and_then(|texts| texts.activators.get(&word.id));
        Some(told.unwrap_or(&word.title).clone())
    }

    pub fn description_in(&self, preferences: &[String]) -> Option<String> {
        self.texts(preferences).and_then(|texts| texts.description.clone()).or_else(|| self.description.clone())
    }

    /// Its settings with their titles and descriptions in the language of `preferences`.
    pub fn settings_in(&self, preferences: &[String]) -> Vec<SettingSpec> {
        let texts = self.texts(preferences);
        // A list's item field is under `<list>.<field>` (`locales.<code>.settings.<list>.fields.<field>`).
        fn told(spec: &SettingSpec, at: &str, texts: Option<&LocaleTexts>) -> SettingSpec {
            let mut spec = spec.clone();
            if let Some(given) = texts.and_then(|texts| texts.settings.get(at)) {
                if let Some(title) = &given.title {
                    spec.title = title.clone();
                }
                if given.description.is_some() {
                    spec.description = given.description.clone();
                }
                if given.r#where.is_some() && spec.secret {
                    spec.r#where = given.r#where.clone();
                }
            }
            spec.fields = spec.fields.iter().map(|field| told(field, &format!("{at}.{}", field.key), texts)).collect();
            spec
        }
        self.settings.iter().map(|spec| told(spec, &spec.key, texts)).collect()
    }

    /// Its HTML window (`contributes.panel.window`, the page `window.html`), when it declares one.
    pub fn window(&self) -> Option<WindowSpec> {
        let panel = self.contributes.panel.as_ref()?;
        window_of(panel, &mut Vec::new())
    }

    /// It has a page of its own in the panel (`contributes.panel.sections`) and lets it stand in the menu.
    pub fn has_page(&self) -> bool {
        let panel = self.contributes.panel.as_ref();
        let sections = panel.and_then(|panel| panel.get("sections")).and_then(Value::as_array);
        sections.is_some_and(|sections| !sections.is_empty()) && !self.menu_in(&[]).never
    }

    /// What it says of its place in the panel's menu, its short name in the language of `preferences`. A language with a
    /// title of its own and no short name has none: the short name of another language would not be this title's.
    pub fn menu_in(&self, preferences: &[String]) -> MenuSpec {
        let mut menu = self.contributes.panel.as_ref().map(|panel| menu_of(panel, &mut Vec::new())).unwrap_or_default();
        if let Some(texts) = self.texts(preferences) {
            menu.short = texts.short.clone().or(menu.short.filter(|_| texts.title.is_none()));
        }
        menu
    }

    /// Its cards (`contributes.panel.cards`) with their titles in the language of `preferences`.
    pub fn cards_in(&self, preferences: &[String]) -> Vec<Value> {
        let cards = self.contributes.panel.as_ref().and_then(|panel| panel.get("cards")).and_then(Value::as_array);
        let texts = self.texts(preferences);
        cards
            .map(|cards| {
                cards
                    .iter()
                    .map(|card| {
                        let mut card = card.clone();
                        let id = card.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                        if let (Some(title), Some(card)) =
                            (texts.and_then(|texts| texts.cards.get(&id)), card.as_object_mut())
                        {
                            card.insert("title".into(), Value::String(title.clone()));
                        }
                        card
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A tool's title for people in the language of `preferences`: its `locales` one, else its own `title`. None —
    /// the app gave none (its description is the model's and never stands in).
    pub fn tool_title_in(&self, tool: &str, preferences: &[String]) -> Option<String> {
        let localized = self.texts(preferences).and_then(|texts| texts.tools.get(tool)?.title.clone());
        localized.or_else(|| self.contributes.tools.iter().find(|spec| spec.name == tool)?.title.clone())
    }

    /// A tool's input's fields' titles for people in the language of `preferences`, by key: its `locales` ones, else
    /// the input schema's own `title` of each field. A field with neither has none.
    pub fn tool_labels_in(&self, tool: &str, preferences: &[String]) -> std::collections::BTreeMap<String, String> {
        let Some(spec) = self.contributes.tools.iter().find(|spec| spec.name == tool) else {
            return Default::default();
        };
        let mut labels: std::collections::BTreeMap<String, String> = spec
            .input
            .get("properties")
            .and_then(Value::as_object)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|(key, field)| {
                        let title = field.get("title")?.as_str()?.trim();
                        (!title.is_empty()).then(|| (key.clone(), title.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(given) = self.texts(preferences).and_then(|texts| texts.tools.get(tool)) {
            labels.extend(given.input.iter().map(|(key, title)| (key.clone(), title.clone())));
        }
        labels
    }

    /// A schedule's title in the language of `preferences`.
    pub fn schedule_title_in(&self, id: &str, preferences: &[String]) -> Option<String> {
        self.texts(preferences).and_then(|texts| texts.schedules.get(id).cloned())
    }

    pub fn has(&self, permission: &Permission) -> bool {
        self.permissions.contains(permission)
    }

    /// How far it asked to reach `address` on the bus: the highest step of its rights whose pattern matches.
    pub fn asks(&self, address: &str) -> crate::bus::Level {
        let Ok(address) = crate::bus::Address::parse(address) else { return crate::bus::Level::None };
        self.permissions
            .iter()
            .filter_map(|permission| match permission {
                Permission::Bus { level, pattern } if pattern.matches(&address) => Some(*level),
                _ => None,
            })
            .max()
            .unwrap_or(crate::bus::Level::None)
    }

    /// Whether it may reach the household's files — the home folder, projects, people's folders — at any step: what
    /// it says after reading them is text from the house's private store (docs/plans/shared-folders.md).
    pub fn reads_household(&self) -> bool {
        self.permissions.iter().any(|permission| match permission {
            Permission::Bus { pattern, .. } => {
                let text = pattern.as_str();
                let base = text.strip_suffix("/*").unwrap_or(text);
                base == "*" || base == "files" || (base.starts_with("files/") && !base.starts_with("files/app/"))
            }
            _ => false,
        })
    }

    /// The hosts it may reach.
    pub fn hosts(&self) -> Vec<String> {
        self.permissions
            .iter()
            .filter_map(|permission| match permission {
                Permission::Net(host) => Some(host.clone()),
                _ => None,
            })
            .collect()
    }

    /// Whether it runs at this placement itself: `runs` names it — and a station with its Турбо (`stationServer`) is
    /// a station still, so an app for the station runs there too (AirPlay, VPN; docs/plans/home-and-devices.md, 5б).
    pub fn runs_at(&self, placement: Placement) -> bool {
        fits(&self.runs, placement)
    }

    /// Its face here, its code elsewhere (docs/plans/home-and-devices.md, stage 5б): on a station, the centre of the
    /// home, an app that runs on a computer — its phrases, tools, window, widget and schedules are the centre's, every
    /// call goes to the home's Турбо that gives the apps, and nothing of its code runs here.
    pub fn face_at(&self, placement: Placement) -> bool {
        self.kind == PackageKind::App
            && placement.on_station()
            && !self.runs_at(placement)
            && self.runs.contains(&Placement::Pc)
    }

    /// Why it cannot run here, if it cannot: the placement is not among its `runs`, and it is no face either.
    pub fn incompatible_with(&self, placement: Placement) -> Option<String> {
        (!self.runs_at(placement) && !self.face_at(placement)).then(|| {
            let runs: Vec<&str> = self.runs.iter().map(|runs| runs.as_str()).collect();
            crate::tr!(
                plugins::does_not_work_here,
                placement = placement.title_text(),
                placement2 = placement.as_str(),
                runs = runs.join(", ")
            )
        })
    }

    /// The values of its settings: the stored ones that still fit, the defaults for the rest. The plugin's own: its
    /// backend reads them so; the panel — `settings_shown`.
    pub fn settings_values(&self, stored: Option<&Map<String, Value>>) -> Map<String, Value> {
        let mut values = Map::new();
        for setting in &self.settings {
            let value = stored.and_then(|stored| stored.get(&setting.key)).filter(|value| setting.accepts(value));
            if let Some(value) = value.or(setting.default.as_ref()) {
                values.insert(setting.key.clone(), value.clone());
            }
        }
        values
    }

    /// The values as the panel sees them: a secret one that is set only as «••••••» (an empty one stays empty, so the
    /// panel can tell it is not set).
    pub fn settings_shown(&self, stored: Option<&Map<String, Value>>) -> Map<String, Value> {
        let mut values = self.settings_values(stored);
        for setting in self.settings.iter().filter(|setting| setting.secret) {
            if let Some(value) = values.get_mut(&setting.key).filter(|value| value.as_str() != Some("")) {
                *value = Value::String(SECRET_SHOWN.into());
            }
        }
        for list in self.settings.iter().filter(|setting| setting.r#type == SettingType::List) {
            let Some(items) = values.get_mut(&list.key).and_then(Value::as_array_mut) else { continue };
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                for field in list.fields.iter().filter(|field| field.secret) {
                    let set = |value: &&mut Value| value.as_str().is_some_and(|text| !text.is_empty());
                    if let Some(value) = item.get_mut(&field.key).filter(set) {
                        *value = Value::String(SECRET_SHOWN.into());
                    }
                }
            }
        }
        values
    }

    /// The stored values with the private ones (`secret`) from the gateway's safe, `plugin:<package>:<key>`: what
    /// `settings_values` and `settings_shown` read. A private value still left among the settings (one stored before
    /// the safe kept them, a package of settings from an older gateway) is read until the host moves it into the safe.
    pub fn stored_with_secrets(
        &self,
        stored: Option<&Map<String, Value>>,
        secrets: &crate::secrets::SecretsService,
    ) -> Map<String, Value> {
        let mut all = stored.cloned().unwrap_or_default();
        for setting in self.settings.iter().filter(|setting| setting.secret) {
            if let Some(value) = secrets.get(&crate::secrets::plugin_secret(&self.id, &setting.key)) {
                all.insert(setting.key.clone(), Value::String(value));
            }
        }
        // A list's items: each item's secret fields from the safe, under the item's own name.
        for list in self.settings.iter().filter(|setting| setting.r#type == SettingType::List) {
            let Some(items) = all.get_mut(&list.key).and_then(Value::as_array_mut) else { continue };
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                let Some(id) = item.get("id").and_then(Value::as_str).map(str::to_string) else { continue };
                for field in list.fields.iter().filter(|field| field.secret) {
                    let name = crate::secrets::plugin_secret(&self.id, &item_secret(&list.key, &id, &field.key));
                    if let Some(value) = secrets.get(&name) {
                        item.insert(field.key.clone(), Value::String(value));
                    }
                }
            }
        }
        all
    }

    /// The names of the app's keys in the safe, each as the setting it stands for: a secret setting's key, a list
    /// item's secret field as `item_secret` — what a request may carry (key_refusal.rs).
    pub fn secret_names(&self, secrets: &crate::secrets::SecretsService) -> Vec<String> {
        let mut names: Vec<String> =
            self.settings.iter().filter(|setting| setting.secret).map(|setting| setting.key.clone()).collect();
        let own = crate::secrets::plugin_secret(&self.id, "");
        for list in self.settings.iter().filter(|setting| setting.r#type == SettingType::List) {
            let prefix = crate::secrets::plugin_secret(&self.id, &format!("{}.", list.key));
            names.extend(secrets.ids(&prefix).into_iter().filter_map(|id| id.strip_prefix(&own).map(str::to_string)));
        }
        names
    }
}

/// An app's program for a platform: its file in the package and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub file: String,
    pub sha256: String,
}

/// How the supervisor asks an app whether it is well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheck {
    pub path: String,
    pub interval_s: u64,
}

/// This machine's platform as an app's `targets` names it: `darwin-arm64`, `linux-aarch64`, `linux-x86_64`.
pub fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = match (os, std::env::consts::ARCH) {
        ("darwin", "aarch64") => "arm64",
        (_, other) => other,
    };
    format!("{os}-{arch}")
}

/// A path inside a package: parts without dots in front, none empty, none too long.
fn package_path(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(|part| !part.is_empty() && !part.starts_with('.') && part.len() <= 80)
}

/// Every problem of a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub problems: Vec<String>,
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.problems.join("; "))
    }
}

pub(crate) fn identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// A package's id: the base floor's rule (utils::ids), the characters read it too.
pub use crate::utils::ids::valid_package_id as valid_id;

/// A new package's id: `p-` and 12 random hex digits (owner 20.11.2026). The id says nothing of the package — its name
/// is the manifest's `title` — so it neither tells what a closed feed holds nor clashes with a look-alike package. The
/// catalog's check refuses a readable id (`isRandomPackageId` in duowave-packages/tools/check.mjs); the built-ins and
/// the catalog's older packages were renamed on 20.11.2026 (docs/plans/random-package-ids.md). The gateway itself still
/// reads a readable id: a feed of others', a folder put in by hand.
pub fn new_package_id() -> String {
    format!("p-{}", crate::utils::ids::random_hex(6))
}

/// Whether an id is a random one, as `new_package_id` makes: `p-` and 12 hex digits in lower case.
pub fn random_id(id: &str) -> bool {
    id.len() == 14 && id.starts_with("p-") && id[2..].chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// A tool's name as the model sees it: a letter first, then letters, digits and `_`.
fn tool_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && name.len() <= 48
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Reads and checks a manifest's JSON.
pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| ManifestError { problems: vec![crate::tr!(plugins::manifest_json_cannot, error = error)] })?;
    check(&value)
}

/// Checks a manifest, collecting every problem.
pub fn check(value: &Value) -> Result<Manifest, ManifestError> {
    let mut problems = Vec::new();
    let Some(root) = value.as_object() else {
        return Err(ManifestError { problems: vec![crate::tr!(plugins::manifest_json_must)] });
    };
    let text = |key: &str| root.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());

    match root.get("schema").and_then(Value::as_u64) {
        Some(MANIFEST_SCHEMA) => {}
        Some(other) => {
            problems.push(crate::tr!(plugins::schema_other_this, other = other, MANIFEST_SCHEMA = MANIFEST_SCHEMA))
        }
        None => problems.push(crate::tr!(plugins::no_schema_manifest, MANIFEST_SCHEMA = MANIFEST_SCHEMA)),
    }
    let kind = match text("kind") {
        None => PackageKind::Plugin,
        Some(name) => PackageKind::parse(name).unwrap_or_else(|| {
            let kinds = PackageKind::ALL.map(PackageKind::as_str).join(", ");
            problems.push(crate::tr!(plugins::kind_name_there, name = name, kinds = kinds));
            PackageKind::Plugin
        }),
    };
    let id = text("id").unwrap_or_default().to_string();
    if !valid_id(&id) {
        problems.push(crate::tr!(plugins::id_lower_case_latin));
    }
    let version = match text("version").map(semver::Version::parse) {
        Some(Ok(version)) => version,
        Some(Err(_)) | None => {
            problems.push(crate::tr!(plugins::version_version_number));
            semver::Version::new(0, 0, 0)
        }
    };
    let title: String = text("title").map(|title| title.chars().take(80).collect()).unwrap_or_default();
    if title.is_empty() {
        problems.push(crate::tr!(plugins::no_title));
    }
    let description: Option<String> = text("description").map(|description| description.chars().take(500).collect());
    let license = text("license").map(str::to_string);
    if license.as_ref().is_some_and(|license| license.chars().count() > MAX_LICENSE) {
        problems.push(crate::tr!(plugins::license_one_string, MAX_LICENSE = MAX_LICENSE));
    }
    let author = author_of(root.get("author")).unwrap_or_else(|why| {
        problems.push(why);
        None
    });

    let api = text("api").unwrap_or_default().to_string();
    // The Host API is code's: a character or a theme is data, any version of it reads.
    let coded = matches!(kind, PackageKind::Plugin | PackageKind::App);
    match semver::VersionReq::parse(&api) {
        Ok(requirement) if requirement.matches(&HOST_API) || !coded => {}
        Ok(_) if api.starts_with("^1") || api.starts_with("1") || api.starts_with(">=1") => {
            problems.push(crate::tr!(plugins::app_is_for, api = api, HOST_API = HOST_API))
        }
        Ok(_) => problems.push(crate::tr!(plugins::host_api_api_is, api = api, host_api = HOST_API)),
        Err(_) => problems.push(crate::tr!(plugins::api_host_api)),
    }
    let runtime = match text("runtime") {
        None | Some("js") => Runtime::Js,
        Some("wasm") if kind == PackageKind::Plugin => Runtime::Wasm,
        Some("mcp") if kind == PackageKind::Plugin => Runtime::Mcp,
        // An app's program is its own (stage 9): a process beside the gateway — its build, or a script on our Node.
        Some("process") if kind == PackageKind::App => Runtime::Process,
        Some("node") if kind == PackageKind::App => Runtime::Node,
        Some(other) => {
            problems.push(crate::tr!(plugins::runtime_other_does, other = other));
            Runtime::Js
        }
    };
    let mut targets = std::collections::BTreeMap::new();
    if let Some(given) = root.get("targets").and_then(Value::as_object) {
        for (key, target) in given {
            let file = target.get("file").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            let sha256 = target.get("sha256").and_then(Value::as_str).unwrap_or_default().trim().to_ascii_lowercase();
            if !package_path(&file) {
                problems.push(crate::tr!(plugins::targets_key_file, key = key));
            } else if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                problems.push(crate::tr!(plugins::targets_key_sha256, key = key));
            } else {
                targets.insert(key.clone(), Target { file, sha256 });
            }
        }
    }
    if kind == PackageKind::App && runtime == Runtime::Process && targets.is_empty() {
        problems.push(crate::tr!(plugins::targets_app_s));
    }
    if kind == PackageKind::App && !matches!(runtime, Runtime::Process | Runtime::Node) {
        problems.push(crate::tr!(plugins::app_is_runtime));
    }
    let node_entry = (runtime == Runtime::Node).then(|| {
        let entry = value.pointer("/node/entry").and_then(Value::as_str).map(str::trim).unwrap_or("index.js");
        if !package_path(entry) || !(entry.ends_with(".js") || entry.ends_with(".mjs") || entry.ends_with(".cjs")) {
            problems.push("node.entry: скрипт в пакете, например server.mjs".into());
        }
        entry.to_string()
    });
    let health = HealthCheck {
        path: value
            .pointer("/health/path")
            .and_then(Value::as_str)
            .filter(|path| path.starts_with('/'))
            .unwrap_or("/health")
            .to_string(),
        interval_s: value.pointer("/health/intervalS").and_then(Value::as_u64).unwrap_or(15).clamp(5, 300),
    };
    let mcp_url = value.pointer("/mcp/url").and_then(Value::as_str).map(str::trim).map(str::to_string);
    if runtime == Runtime::Mcp {
        match mcp_url.as_deref().map(url::Url::parse) {
            Some(Ok(url)) if url.scheme() == "https" || url.scheme() == "http" => {}
            _ => problems.push(crate::tr!(plugins::mcp_url_mcp)),
        }
    }

    let mut runs = Vec::new();
    match root.get("runs").and_then(Value::as_array) {
        Some(names) if !names.is_empty() => {
            for name in names {
                match name.as_str().and_then(Placement::parse) {
                    Some(placement) if !runs.contains(&placement) => runs.push(placement),
                    Some(_) => {}
                    None => problems.push(crate::tr!(
                        plugins::runs_name_there,
                        name = crate::skills::js::string_of(name),
                        placement = Placement::ALL.map(|placement| placement.as_str()).join(", ")
                    )),
                }
            }
        }
        _ => problems.push(crate::tr!(plugins::runs_list_of)),
    }
    if runtime == Runtime::Node && runs.iter().any(|placement| *placement != Placement::Pc) {
        problems.push("runs: Node есть только у DuoWave на компьютере — у приложения на Node только pc".into());
    }

    let data_version = match root.get("dataVersion") {
        None | Some(Value::Null) => None,
        Some(value) => match value.as_u64().filter(|n| *n <= u32::MAX as u64) {
            Some(n) => Some(n as u32),
            None => {
                problems.push(crate::tr!(plugins::dataversion_integer_kind));
                None
            }
        },
    };
    let prefer_home = match text("prefer") {
        None | Some("here") => false,
        Some("home") => true,
        Some(other) => {
            problems.push(crate::tr!(plugins::prefer_other_home, other = other));
            false
        }
    };
    let resident = match root.get("resident") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) if kind == PackageKind::App => true,
        Some(Value::Bool(true)) => {
            problems.push(crate::tr!(plugins::resident_only_app));
            false
        }
        Some(_) => {
            problems.push(crate::tr!(plugins::resident_true_or));
            false
        }
    };
    let personal = match root.get("personal") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) if matches!(kind, PackageKind::App | PackageKind::Plugin) => true,
        Some(_) => {
            problems.push(crate::tr!(plugins::personal_true_or));
            false
        }
    };
    let companions = companions(root, &id, &mut problems);
    let content = content_need(root, kind, &id, &mut problems);
    let covers = match root.get("covers") {
        None => Vec::new(),
        Some(Value::Array(list))
            if list.len() <= 4
                && list.iter().all(|kind| {
                    kind.as_str()
                        .is_some_and(|kind| crate::mcp::mcp_cards::CATEGORIES.contains(&kind) && kind != "other")
                }) =>
        {
            list.iter().filter_map(Value::as_str).map(str::to_string).collect()
        }
        Some(_) => {
            problems
                .push(crate::tr!(plugins::covers_up_to, kinds = crate::mcp::mcp_cards::CATEGORIES[..13].join(", ")));
            Vec::new()
        }
    };
    let names = match root.get("names") {
        None => Vec::new(),
        Some(Value::Array(list))
            if matches!(kind, PackageKind::App | PackageKind::Plugin)
                && list.len() <= MAX_NAMES
                && list.iter().all(|name| name.as_str().is_some_and(said_name)) =>
        {
            list.iter().filter_map(Value::as_str).map(crate::skills::text::normalize).collect()
        }
        Some(_) => {
            problems.push(crate::tr!(plugins::app_names_up_to, max = MAX_NAMES));
            Vec::new()
        }
    };
    let connects = match root.get("connects") {
        None => Vec::new(),
        Some(Value::Array(list)) if list.len() <= 4 && list.iter().all(|id| id.as_str().is_some_and(valid_id)) => {
            list.iter().filter_map(Value::as_str).map(str::to_string).collect()
        }
        Some(_) => {
            problems.push(crate::tr!(plugins::connects_up_to));
            Vec::new()
        }
    };
    let budget = root.get("budget").and_then(Value::as_object);
    let limit = |key: &str, default: u64, max: u64, problems: &mut Vec<String>| match budget.and_then(|b| b.get(key)) {
        None => default,
        Some(value) => match value.as_u64().filter(|n| (1..=max).contains(n)) {
            Some(n) => n,
            None => {
                problems.push(crate::tr!(plugins::budget_key_integer, key = key, max = max));
                default
            }
        },
    };
    let most_memory = if runtime == Runtime::Node { MAX_NODE_MEMORY_MB } else { MAX_MEMORY_MB };
    let mut memory_for = std::collections::BTreeMap::new();
    match budget.and_then(|b| b.get("memoryMbFor")) {
        None => {}
        Some(Value::Object(uses)) => {
            for (name, value) in uses {
                match value.as_u64().filter(|n| (1..=most_memory).contains(n)) {
                    Some(n) if !name.trim().is_empty() => {
                        memory_for.insert(name.trim().to_string(), n);
                    }
                    _ => problems.push(crate::tr!(plugins::budget_memorymbfor_name, name = name, max = most_memory)),
                }
            }
        }
        Some(_) => problems.push(crate::tr!(plugins::budget_memorymbfor_object)),
    }
    let budget = Budget {
        memory_mb: limit("memoryMb", DEFAULT_MEMORY_MB, most_memory, &mut problems),
        memory_for,
        storage_mb: limit("storageMb", DEFAULT_STORAGE_MB, MAX_STORAGE_MB, &mut problems),
        files_mb: limit("filesMb", crate::bus::providers::files::APP_FOLDER_MB, 4096, &mut problems),
        tasks: limit(
            "tasks",
            u64::from(crate::tasks::DEFAULT_AT_ONCE),
            u64::from(crate::tasks::MAX_AT_ONCE),
            &mut problems,
        ) as u32,
    };

    let mut permissions = BTreeSet::new();
    match root.get("permissions") {
        None => {}
        Some(Value::Array(names)) => {
            for name in names {
                match name.as_str().and_then(Permission::parse) {
                    Some(permission) => {
                        permissions.insert(permission);
                    }
                    None => {
                        let text = crate::skills::js::string_of(name);
                        problems.push(match right_now(&text) {
                            Some(now) => crate::tr!(plugins::permissions_text_is, text = text, now = now),
                            None => crate::tr!(plugins::permissions_text_there, text = text),
                        })
                    }
                }
            }
        }
        Some(_) => problems.push(crate::tr!(plugins::permissions_list_of)),
    }
    let permissions: Vec<Permission> = permissions.into_iter().collect();

    let settings = settings(root.get("settings"), &mut problems);
    let mut contributes = contributes(root.get("contributes"), &permissions, &mut problems);
    let (languages, locales) = languages(root, &settings, &mut contributes, &mut problems);
    // `at: "{key}"` — the time a person sets in the plugin's settings: a string setting of it.
    for spec in &contributes.schedules {
        let super::schedule::When::At { at, .. } = &spec.when else { continue };
        let Some(key) = at.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else { continue };
        if !settings.iter().any(|setting| setting.key == key && setting.r#type == SettingType::String) {
            problems.push(crate::tr!(plugins::contributes_schedules_id, id = spec.id, at = at, key = key));
        }
    }
    // A keyboard is plugged into a computer (docs/plans/midi.md): an app that hears one must run there.
    let hears_midi = permissions.iter().any(|permission| {
        matches!(permission, Permission::Bus { level, pattern }
            if *level >= crate::bus::Level::Listen && crate::bus::Address::parse("device/midi").is_ok_and(|midi| pattern.matches(&midi)))
    });
    if hears_midi && !runs.contains(&Placement::Pc) {
        problems.push(crate::tr!(plugins::midi_midi_keyboard));
    }
    // A character, a theme and an agent's card are data: what needs code is a plugin's to give.
    if kind.is_data() {
        let coded = [
            ("intents", contributes.intents.len()),
            ("tools", contributes.tools.len()),
            ("media", contributes.media.len()),
            ("events", contributes.events.len()),
            ("schedules", contributes.schedules.len()),
        ];
        for (what, _) in coded.into_iter().filter(|(_, count)| *count > 0) {
            problems.push(crate::tr!(plugins::contributes_what_package, what = what, kind = kind.as_str()));
        }
    }

    // «Рецепты» are texts every builder reads: no rights, no settings, nothing on the desk or for the voice.
    if kind == PackageKind::Recipes {
        if !permissions.is_empty() {
            problems.push(crate::tr!(plugins::permissions_recipes_have));
        }
        if !settings.is_empty() {
            problems.push(crate::tr!(plugins::settings_recipes_have));
        }
        if root.get("contributes").is_some_and(|given| given.as_object().is_none_or(|given| !given.is_empty())) {
            problems.push(crate::tr!(plugins::contributes_recipes_give));
        }
    }
    // A skill is a text for the agents: no rights, no settings, nothing on the desk or for the voice.
    if kind == PackageKind::Skill
        && (!permissions.is_empty()
            || !settings.is_empty()
            || root.get("contributes").is_some_and(|given| given.as_object().is_none_or(|given| !given.is_empty())))
    {
        problems.push(crate::tr!(plugins::skill_has_no));
    }
    // A set is texts for the agents and a list, a connection card is data: neither runs, so neither has rights,
    // settings or anything on the desk or for the voice (docs/plans/connections.md, §1 and §4).
    if matches!(kind, PackageKind::Set | PackageKind::Connection)
        && (!permissions.is_empty()
            || !settings.is_empty()
            || root.get("contributes").is_some_and(|given| given.as_object().is_none_or(|given| !given.is_empty())))
    {
        problems.push(crate::tr!(plugins::set_and_connection));
    }
    // An app's texts are read by that app: no rights, no settings, nothing on the desk or for the voice.
    if kind == PackageKind::Content
        && (!permissions.is_empty()
            || !settings.is_empty()
            || root.get("contributes").is_some_and(|given| given.as_object().is_none_or(|given| !given.is_empty())))
    {
        problems.push(crate::tr!(plugins::content_has_no));
    }
    let agent = (kind == PackageKind::Agent).then(|| agent_card(root, &mut problems)).flatten();
    if !problems.is_empty() {
        return Err(ManifestError { problems });
    }
    Ok(Manifest {
        kind,
        agent,
        id,
        version,
        title,
        description,
        license,
        author,
        api,
        runtime,
        mcp_url,
        node_entry,
        targets,
        health,
        runs,
        prefer_home,
        resident,
        personal,
        companions,
        content,
        budget,
        permissions,
        settings,
        contributes,
        data_version,
        covers,
        connects,
        names,
        languages,
        locales,
    })
}

/// The most languages one package speaks.
const MAX_LANGUAGES: usize = 40;

/// `languages` and `locales` (docs/plans/i18n.md): the codes it speaks, its texts in each but the first, and its
/// phrases in them — added to the phrases of their handler, so the voice hears a phrase in any of its languages.
fn languages(
    root: &Map<String, Value>,
    settings: &[SettingSpec],
    contributes: &mut Contributes,
    problems: &mut Vec<String>,
) -> (Vec<String>, std::collections::BTreeMap<String, LocaleTexts>) {
    let mut codes: Vec<String> = Vec::new();
    match root.get("languages") {
        None | Some(Value::Null) => codes.push(crate::locale::SOURCE.to_string()),
        Some(Value::Array(items)) if !items.is_empty() => {
            for item in items.iter().take(MAX_LANGUAGES) {
                match item.as_str().and_then(crate::locale::normalize) {
                    Some(code) if item.as_str() == Some(code.as_str()) => {
                        if codes.contains(&code) {
                            problems.push(crate::tr!(plugins::languages_code_twice, code = code));
                        } else {
                            codes.push(code);
                        }
                    }
                    _ => problems.push(crate::tr!(plugins::languages_item_language, item = item)),
                }
            }
            if items.len() > MAX_LANGUAGES {
                problems.push(crate::tr!(plugins::languages_no_more, MAX_LANGUAGES = MAX_LANGUAGES));
            }
        }
        Some(_) => problems.push(crate::tr!(plugins::languages_non_empty)),
    }
    let mut locales = std::collections::BTreeMap::new();
    let Some(given) = root.get("locales") else { return (codes, locales) };
    let Some(given) = given.as_object() else {
        problems.push(crate::tr!(plugins::locales_object_translations));
        return (codes, locales);
    };
    let short = |value: Option<&Value>, limit: usize| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(limit).collect::<String>())
    };
    let mut phrases_seen: usize = contributes.intents.iter().map(|intent| intent.phrases.len()).sum();
    for (code, texts) in given {
        let at = format!("locales.{code}");
        if !codes.contains(code) {
            problems.push(crate::tr!(plugins::at_language_code, at = at, code = code));
            continue;
        }
        // The manifest's own language: its texts are the manifest's fields — nothing to look up.
        if Some(code) == codes.first() {
            continue;
        }
        let Some(texts) = texts.as_object() else {
            problems.push(crate::tr!(plugins::at_object_with, at = at));
            continue;
        };
        let mut out = LocaleTexts {
            title: short(texts.get("title"), 80),
            description: short(texts.get("description"), 500),
            ..LocaleTexts::default()
        };
        if let Some(given) = texts.get("settings") {
            match given.as_object() {
                Some(given) => {
                    for (key, text) in given {
                        if !settings.iter().any(|setting| &setting.key == key) {
                            problems.push(crate::tr!(plugins::at_settings_setting, at = at, key = key));
                            continue;
                        }
                        out.settings.insert(
                            key.clone(),
                            SettingTexts {
                                title: short(text.get("title"), 80),
                                description: short(text.get("description"), 300),
                                r#where: short(text.get("where"), MAX_WHERE),
                            },
                        );
                        // A list's item fields: `fields.<field>`, each as a setting's texts.
                        let list = settings.iter().find(|setting| &setting.key == key);
                        for (field, text) in text.get("fields").and_then(Value::as_object).into_iter().flatten() {
                            if !list.is_some_and(|list| list.fields.iter().any(|known| &known.key == field)) {
                                problems.push(crate::tr!(plugins::at_settings_key, at = at, key = key, field = field));
                                continue;
                            }
                            out.settings.insert(
                                format!("{key}.{field}"),
                                SettingTexts {
                                    title: short(text.get("title"), 80),
                                    description: short(text.get("description"), 300),
                                    r#where: short(text.get("where"), MAX_WHERE),
                                },
                            );
                        }
                    }
                }
                None => problems.push(crate::tr!(plugins::at_settings_object, at = at)),
            }
        }
        if let Some(given) = texts.get("schedules") {
            match given.as_object() {
                Some(given) => {
                    for (id, text) in given {
                        if !contributes.schedules.iter().any(|schedule| &schedule.id == id) {
                            problems.push(crate::tr!(plugins::at_schedules_schedule, at = at, id = id));
                            continue;
                        }
                        let title = short(text.get("title"), 80).or_else(|| short(Some(text), 80));
                        if let Some(title) = title {
                            out.schedules.insert(id.clone(), title);
                        }
                    }
                }
                None => problems.push(crate::tr!(plugins::at_schedules_object, at = at)),
            }
        }
        if let Some(given) = texts.get("cards") {
            let ids: Vec<&str> = contributes
                .panel
                .as_ref()
                .and_then(|panel| panel.get("cards"))
                .and_then(Value::as_array)
                .map(|cards| cards.iter().filter_map(|card| card.get("id").and_then(Value::as_str)).collect())
                .unwrap_or_default();
            match given.as_object() {
                Some(given) => {
                    for (id, text) in given {
                        if !ids.contains(&id.as_str()) {
                            problems.push(crate::tr!(plugins::at_cards_card, at = at, id = id));
                            continue;
                        }
                        if let Some(title) = short(text.get("title"), 80).or_else(|| short(Some(text), 80)) {
                            out.cards.insert(id.clone(), title);
                        }
                    }
                }
                None => problems.push(crate::tr!(plugins::at_cards_object, at = at)),
            }
        }
        // The word in this language; one for a word the app has no more is left out.
        for (id, text) in texts.get("activators").and_then(Value::as_object).into_iter().flatten() {
            if contributes.activators.iter().any(|word| &word.id == id) {
                out.activators.extend(short(text.get("title"), 40).map(|title| (id.clone(), title)));
            }
        }
        if let Some(given) = texts.get("menu") {
            match given.as_object() {
                Some(given) if given.keys().all(|key| key == "short") => {
                    out.short = given.get("short").and_then(|short| short_name(short, &format!("{at}.menu"), problems));
                }
                _ => problems.push(crate::tr!(plugins::at_menu_object, at = at)),
            }
        }
        if let Some(given) = texts.get("characters") {
            let ids: Vec<&str> = contributes
                .characters
                .as_ref()
                .and_then(Value::as_array)
                .map(|characters| characters.iter().filter_map(|one| one.get("id").and_then(Value::as_str)).collect())
                .unwrap_or_default();
            match given.as_object() {
                Some(given) => {
                    for (id, text) in given {
                        if !ids.contains(&id.as_str()) {
                            problems.push(crate::tr!(plugins::at_characters_character, at = at, id = id));
                            continue;
                        }
                        if !text.is_object() {
                            problems.push(crate::tr!(plugins::at_characters_id, at = at, id = id));
                            continue;
                        }
                        out.characters.insert(id.clone(), text.clone());
                    }
                }
                None => problems.push(crate::tr!(plugins::at_characters_object, at = at)),
            }
        }
        if let Some(given) = texts.get("tools") {
            match given.as_object() {
                Some(given) => {
                    for (name, text) in given {
                        let Some(spec) = contributes.tools.iter().find(|tool| &tool.name == name) else {
                            problems.push(crate::tr!(plugins::at_tools_tool, at = at, name = name));
                            continue;
                        };
                        let mut tool = ToolTexts { title: short(text.get("title"), 80), ..ToolTexts::default() };
                        let fields = spec.input.get("properties").and_then(Value::as_object);
                        for (key, label) in text.get("input").and_then(Value::as_object).into_iter().flatten() {
                            if !fields.is_some_and(|fields| fields.contains_key(key)) {
                                problems.push(crate::tr!(plugins::at_tools_name, at = at, name = name, key = key));
                                continue;
                            }
                            if let Some(label) = short(label.get("title"), 60).or_else(|| short(Some(label), 60)) {
                                tool.input.insert(key.clone(), label);
                            }
                        }
                        out.tools.insert(name.clone(), tool);
                    }
                }
                None => problems.push(crate::tr!(plugins::at_tools_object, at = at)),
            }
        }
        if let Some(given) = texts.get("intents") {
            match given.as_object() {
                Some(given) => {
                    for (handler, templates) in given {
                        let Some(intent) = contributes.intents.iter_mut().find(|intent| &intent.handler == handler)
                        else {
                            problems.push(crate::tr!(plugins::at_intents_handler, at = at, handler = handler));
                            continue;
                        };
                        let Some(templates) = templates.as_array() else {
                            problems.push(crate::tr!(plugins::at_intents_handler_list, at = at, handler = handler));
                            continue;
                        };
                        for template in templates {
                            phrases_seen += 1;
                            match template.as_str().map(Phrase::parse) {
                                Some(Ok(mut phrase)) => {
                                    phrase.language = Some(code.clone());
                                    intent.phrases.push(phrase)
                                }
                                Some(Err(problem)) => problems.push(format!("{at}.intents.{handler}: {problem}")),
                                None => problems.push(crate::tr!(
                                    plugins::at_intents_handler_phrase,
                                    at = at,
                                    handler = handler
                                )),
                            }
                        }
                    }
                }
                None => problems.push(crate::tr!(plugins::at_intents_object, at = at)),
            }
        }
        locales.insert(code.clone(), out);
    }
    if phrases_seen > MAX_PHRASES * codes.len().max(1) {
        problems.push(crate::tr!(plugins::intents_no_more, MAX_PHRASES = MAX_PHRASES));
    }
    (codes, locales)
}

#[cfg(test)]
fn settings_of_test(value: &Value, problems: &mut Vec<String>) -> Vec<SettingSpec> {
    settings(Some(value), problems)
}

fn settings(value: Option<&Value>, problems: &mut Vec<String>) -> Vec<SettingSpec> {
    let Some(value) = value else { return Vec::new() };
    let Some(items) = value.as_array() else {
        problems.push(crate::tr!(plugins::settings_list_of));
        return Vec::new();
    };
    if items.len() > MAX_SETTINGS {
        problems.push(crate::tr!(plugins::settings_no_more, MAX_SETTINGS = MAX_SETTINGS));
    }
    let mut specs: Vec<SettingSpec> = Vec::new();
    for item in items.iter().take(MAX_SETTINGS) {
        let field = |key: &str| item.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let key = field("key").unwrap_or_default();
        if !identifier(key) || key.contains('$') {
            problems.push(crate::tr!(plugins::settings_key_key, key = key));
            continue;
        }
        if specs.iter().any(|spec| spec.key == key) {
            problems.push(crate::tr!(plugins::settings_key_key_twice, key = key));
            continue;
        }
        let r#type = match field("type") {
            Some("string") => SettingType::String,
            Some("number") => SettingType::Number,
            Some("boolean") => SettingType::Boolean,
            Some("list") => SettingType::List,
            _ => {
                problems.push(crate::tr!(plugins::settings_key_type, key = key));
                continue;
            }
        };
        // A list's item fields: settings of their own, with no list among them and no `id` (the item's own).
        let fields = if r#type == SettingType::List {
            let fields = match item.get("fields") {
                Some(Value::Array(given)) if !given.is_empty() && given.len() <= MAX_ITEM_FIELDS => {
                    let mut inner = Vec::new();
                    let fields = settings(item.get("fields"), &mut inner);
                    problems.extend(inner.into_iter().map(|problem| format!("settings.{key}.fields: {problem}")));
                    fields
                }
                _ => {
                    problems.push(crate::tr!(plugins::settings_key_list, key = key, MAX_ITEM_FIELDS = MAX_ITEM_FIELDS));
                    continue;
                }
            };
            if fields.iter().any(|field| field.r#type == SettingType::List || field.key == "id") {
                problems.push(crate::tr!(plugins::settings_key_fields, key = key));
                continue;
            }
            fields
        } else {
            if item.get("fields").is_some() {
                problems.push(crate::tr!(plugins::settings_key_fields_only, key = key));
                continue;
            }
            Vec::new()
        };
        let options = match item.get("options") {
            None => None,
            Some(Value::Array(options)) if r#type == SettingType::String && !options.is_empty() => {
                Some(options.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())
            }
            Some(_) => {
                problems.push(crate::tr!(plugins::settings_key_options, key = key));
                None
            }
        };
        let secret = match item.get("secret") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) if r#type == SettingType::String => true,
            Some(Value::Bool(true)) => {
                problems.push(crate::tr!(plugins::settings_key_secret, key = key));
                continue;
            }
            Some(_) => {
                problems.push(crate::tr!(plugins::settings_key_secret_true, key = key));
                continue;
            }
        };
        let optional = match item.get("optional") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => {
                problems.push(crate::tr!(plugins::settings_key_optional, key = key));
                continue;
            }
        };
        let required = match item.get("required") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) if secret => {
                problems.push(crate::tr!(plugins::settings_key_required, key = key));
                continue;
            }
            Some(Value::Bool(true)) if optional => {
                problems.push(crate::tr!(plugins::settings_key_required_and, key = key));
                continue;
            }
            Some(Value::Bool(true)) => true,
            Some(_) => {
                problems.push(crate::tr!(plugins::settings_key_required_true, key = key));
                continue;
            }
        };
        // A secret's rights and where to get it (docs/plans/app-key-rights.md): only on a secret.
        let needs = field("needs").map(|text| text.chars().take(MAX_NEEDS).collect::<String>());
        let r#where = field("where").map(|text| text.chars().take(MAX_WHERE).collect::<String>());
        if (needs.is_some() || r#where.is_some()) && !secret {
            problems.push(crate::tr!(plugins::settings_key_needs, key = key));
            continue;
        }
        let spec = SettingSpec {
            key: key.to_string(),
            r#type,
            title: field("title").unwrap_or(key).chars().take(80).collect(),
            description: field("description").map(|text| text.chars().take(300).collect()),
            default: item.get("default").cloned(),
            options,
            secret,
            optional,
            required,
            needs,
            r#where,
            fields,
        };
        if let Some(default) = &spec.default {
            if !spec.accepts(default) {
                problems.push(crate::tr!(plugins::settings_key_default, key = key));
                continue;
            }
        }
        specs.push(spec);
    }
    specs
}

fn handler_of(item: &Value, fallback: &str, at: &str, problems: &mut Vec<String>) -> String {
    let handler = item.get("handler").and_then(Value::as_str).unwrap_or(fallback).trim().to_string();
    if !identifier(&handler) {
        problems.push(crate::tr!(plugins::at_handler_handler, at = at, handler = handler));
    }
    handler
}

fn capability_of(item: &Value, at: &str, problems: &mut Vec<String>) -> CapabilityName {
    match item.get("capability").and_then(Value::as_str) {
        None => CapabilityName::Plugins,
        Some(name) => match is_capability(name) {
            Some(capability) if STATION_CONTROLS.contains(&capability) => {
                problems.push(crate::tr!(plugins::at_name_speaker, at = at, name = name));
                CapabilityName::Plugins
            }
            Some(capability) => capability,
            None => {
                problems.push(crate::tr!(plugins::at_there_is, at = at, name = name));
                CapabilityName::Plugins
            }
        },
    }
}

/// Whether the rights reach `address` on the bus at least at `level`.
pub fn asks(permissions: &[Permission], address: &str, level: crate::bus::Level) -> bool {
    let Ok(address) = crate::bus::Address::parse(address) else { return false };
    permissions.iter().any(|permission| {
        matches!(permission, Permission::Bus { level: have, pattern } if *have >= level && pattern.matches(&address))
    })
}

/// A tile's size on the desk (docs/plans/desk-widgets.md, «Grid and sizes»): square cells of [`CELL`] points with
/// [`GAP`]-point gaps on a computer, small 2×2, wide 4×2, tall 2×4, large 4×4. `small` and `large` are the words from
/// before the grid: a manifest that says them reads as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TileSize {
    Small,
    Wide,
    Tall,
    Large,
}

/// A cell of the desk's grid on a computer, in points.
pub const CELL: u32 = 76;
/// The gap between two cells, in points.
pub const GAP: u32 = 16;

impl TileSize {
    pub const ALL: [TileSize; 4] = [TileSize::Small, TileSize::Wide, TileSize::Tall, TileSize::Large];

    /// The manifest's word; any other is none.
    pub fn parse(word: &str) -> Option<TileSize> {
        TileSize::ALL.into_iter().find(|size| size.as_str() == word)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TileSize::Small => "small",
            TileSize::Wide => "wide",
            TileSize::Tall => "tall",
            TileSize::Large => "large",
        }
    }

    /// The cells it takes: columns, rows.
    pub fn cells(self) -> (u32, u32) {
        match self {
            TileSize::Small => (2, 2),
            TileSize::Wide => (4, 2),
            TileSize::Tall => (2, 4),
            TileSize::Large => (4, 4),
        }
    }

    /// Its box on a computer's desk, width and height in points: small 168 × 168, wide 352 × 168, tall 168 × 352,
    /// large 352 × 352.
    pub fn points(self) -> (u32, u32) {
        let span = |cells: u32| cells * CELL + (cells - 1) * GAP;
        let (columns, rows) = self.cells();
        (span(columns), span(rows))
    }
}

/// An HTML window's tile on the desk: the size it lands in (large when the manifest does not say), the sizes it takes
/// when it says so (its size among them), and whether a new desk shows it at once. Without `sizes` the panel gives an
/// old tile small, wide and large (docs/plans/desk-widgets.md, «Grid and sizes»): the gateway passes on only what the
/// manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTile {
    pub size: TileSize,
    pub sizes: Option<Vec<TileSize>>,
    pub initial: bool,
}

/// `tile.sizes`: one or more of the four sizes, each once, kept in the grid's order (small, wide, tall, large); none
/// when it is anything else.
fn tile_sizes(value: &Value) -> Option<Vec<TileSize>> {
    let words = value.as_array().filter(|words| !words.is_empty())?;
    let mut sizes = Vec::new();
    for word in words {
        let size = word.as_str().and_then(TileSize::parse)?;
        if sizes.contains(&size) {
            return None;
        }
        sizes.push(size);
    }
    Some(TileSize::ALL.into_iter().filter(|size| sizes.contains(size)).collect())
}

/// An app's HTML window (`contributes.panel.window`, docs/plans/widgets-apps.md, stage 6): the page `window.html` at
/// the package's root, served as an MCP Apps view with no network of its own. `true` is `{}`: a screen of its own and
/// no tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSpec {
    pub icon: Option<String>,
    pub screen: bool,
    pub tile: Option<WindowTile>,
    pub prefers_border: Option<bool>,
}

/// `contributes.panel.window` read, its problems told; none without one (or `false`).
fn window_of(panel: &Value, problems: &mut Vec<String>) -> Option<WindowSpec> {
    let given = panel.get("window")?;
    let fields = match given {
        Value::Bool(false) => return None,
        Value::Bool(true) => Map::new(),
        Value::Object(fields) => fields.clone(),
        _ => {
            problems.push(crate::tr!(plugins::contributes_panel_window));
            return None;
        }
    };
    let before = problems.len();
    for key in fields.keys() {
        match key.as_str() {
            "icon" | "screen" | "tile" | "prefersBorder" => {}
            "csp" | "connectDomains" | "resourceDomains" | "frameDomains" | "baseUriDomains" | "permissions"
            | "domain" => problems.push(crate::tr!(plugins::contributes_panel_window_window)),
            other => problems.push(crate::tr!(plugins::contributes_panel_window_there, other = other)),
        }
    }
    let flag = |key: &str, problems: &mut Vec<String>, at: &str| -> Option<bool> {
        let value = fields.get(key)?;
        let flag = value.as_bool();
        if flag.is_none() {
            problems.push(crate::tr!(plugins::at_key_true, at = at, key = key));
        }
        flag
    };
    let icon = match fields.get("icon") {
        None => None,
        Some(Value::String(icon))
            if !icon.is_empty()
                && icon.len() <= 40
                && icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') =>
        {
            Some(icon.clone())
        }
        Some(_) => {
            problems.push(crate::tr!(plugins::contributes_panel_window_icon));
            None
        }
    };
    let screen = flag("screen", problems, "contributes.panel.window").unwrap_or(true);
    let prefers_border = flag("prefersBorder", problems, "contributes.panel.window");
    let tile = match fields.get("tile") {
        None => None,
        Some(Value::Object(tile)) => {
            if tile.keys().any(|key| !matches!(key.as_str(), "size" | "sizes" | "initial")) {
                problems.push(crate::tr!(plugins::contributes_panel_window_tile_fields));
            }
            let sizes = tile.get("sizes").map(|sizes| {
                tile_sizes(sizes).unwrap_or_else(|| {
                    problems.push(crate::tr!(plugins::contributes_panel_window_tile_sizes_list));
                    TileSize::ALL.to_vec()
                })
            });
            let size = match tile.get("size") {
                None => TileSize::Large,
                Some(size) => size.as_str().and_then(TileSize::parse).unwrap_or_else(|| {
                    problems.push(crate::tr!(plugins::contributes_panel_window_tile_size_word));
                    TileSize::Large
                }),
            };
            // The size it lands in is one it takes, the unsaid large too: the panel reads it the same way.
            if sizes.as_ref().is_some_and(|sizes| !sizes.contains(&size)) {
                problems.push(crate::tr!(plugins::contributes_panel_window_tile_size_among));
            }
            let initial = match tile.get("initial") {
                None => false,
                Some(value) => value.as_bool().unwrap_or_else(|| {
                    problems.push(crate::tr!(plugins::contributes_panel_window_tile_initial));
                    false
                }),
            };
            Some(WindowTile { size, sizes, initial })
        }
        Some(_) => {
            problems.push(crate::tr!(plugins::contributes_panel_window_tile_form));
            None
        }
    };
    if !screen && tile.is_none() {
        problems.push(crate::tr!(plugins::contributes_panel_window_window_needs));
    }
    let calls = panel.get("calls").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    for call in calls.filter(|call| call.starts_with("duowave_")) {
        problems.push(crate::tr!(plugins::contributes_panel_calls, call = call));
    }
    (problems.len() == before).then_some(WindowSpec { icon, screen, tile, prefers_border })
}

/// The longest short name (`contributes.panel.menu.short`): a cell of the panel's dock is so wide.
const MAX_SHORT: usize = 12;

/// What an app says of its place in the panel's menu (`contributes.panel.menu`, docs/plans/app-places.md): the list at
/// the left and the dock at the bottom. An app that says nothing stands there all the same, by its page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuSpec {
    /// `menu: false`: its page is never offered for the menu.
    pub never: bool,
    /// Its short name for the dock, in its own language (`locales.<code>.menu.short` in the others).
    pub short: Option<String>,
    /// Its page takes the whole place between the top bar and the dock and scrolls by itself.
    pub fill: bool,
    /// It asks for a cell of the dock at its install.
    pub dock: bool,
    /// The tab of its page that holds its settings.
    pub settings: Option<String>,
}

/// A short name for the dock: a word or two of at most `MAX_SHORT` characters. A longer one is told, not cut: half a
/// name in the dock is worse than none.
fn short_name(value: &Value, at: &str, problems: &mut Vec<String>) -> Option<String> {
    let name = value.as_str().map(str::trim).filter(|name| !name.is_empty() && name.chars().count() <= MAX_SHORT);
    if name.is_none() {
        problems.push(crate::tr!(plugins::at_menu_short, at = at, MAX_SHORT = MAX_SHORT));
    }
    name.map(str::to_string)
}

/// `contributes.panel.menu` read, its problems told; none said reads as `{}`.
fn menu_of(panel: &Value, problems: &mut Vec<String>) -> MenuSpec {
    let fields = match panel.get("menu") {
        None | Some(Value::Bool(true)) => return MenuSpec::default(),
        Some(Value::Bool(false)) => return MenuSpec { never: true, ..MenuSpec::default() },
        Some(Value::Object(fields)) => fields,
        Some(_) => {
            problems.push(crate::tr!(plugins::contributes_panel_menu));
            return MenuSpec::default();
        }
    };
    let mut menu = MenuSpec::default();
    for (key, value) in fields {
        match key.as_str() {
            "short" => menu.short = short_name(value, "contributes.panel.menu", problems),
            "fill" | "dock" => match value.as_bool() {
                Some(on) if key == "fill" => menu.fill = on,
                Some(on) => menu.dock = on,
                None => problems.push(crate::tr!(plugins::at_key_true, at = "contributes.panel.menu", key = key)),
            },
            "settings" => {
                // It stands in the address of the panel: `#/<page>/<tab>`.
                menu.settings = value.as_str().filter(|tab| tab_name(tab)).map(str::to_string);
                if menu.settings.is_none() {
                    problems.push(crate::tr!(plugins::contributes_panel_menu_settings));
                }
            }
            other => problems.push(crate::tr!(plugins::contributes_panel_menu_there, other = other)),
        }
    }
    menu
}

/// The name of a tab of an app's page, as it stands in the panel's address.
fn tab_name(tab: &str) -> bool {
    !tab.is_empty() && tab.len() <= 40 && tab.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn list<'a>(contributes: &'a Map<String, Value>, key: &str, problems: &mut Vec<String>) -> &'a [Value] {
    match contributes.get(key) {
        None => &[],
        Some(Value::Array(items)) => items,
        Some(_) => {
            problems.push(crate::tr!(plugins::contributes_key_list, key = key));
            &[]
        }
    }
}

fn contributes(value: Option<&Value>, permissions: &[Permission], problems: &mut Vec<String>) -> Contributes {
    let Some(value) = value else { return Contributes::default() };
    let Some(contributes) = value.as_object() else {
        problems.push(crate::tr!(plugins::contributes_object));
        return Contributes::default();
    };
    let mut out = Contributes {
        panel: contributes.get("panel").cloned(),
        themes: contributes.get("themes").cloned(),
        characters: contributes.get("characters").cloned(),
        ..Contributes::default()
    };
    if let Some(panel) = &out.panel {
        window_of(panel, problems);
        menu_of(panel, problems);
    }

    let intents = list(contributes, "intents", problems);
    let mut phrases_seen = 0;
    for (index, item) in intents.iter().enumerate() {
        let at = format!("contributes.intents[{index}]");
        let handler = handler_of(item, "", &at, problems);
        let capability = capability_of(item, &at, problems);
        let mut phrases = Vec::new();
        match item.get("phrases").and_then(Value::as_array) {
            Some(templates) if !templates.is_empty() => {
                for template in templates {
                    phrases_seen += 1;
                    match template.as_str().map(Phrase::parse) {
                        Some(Ok(phrase)) => phrases.push(phrase),
                        Some(Err(problem)) => problems.push(format!("{at}: {problem}")),
                        None => problems.push(crate::tr!(plugins::at_phrase_is, at = at)),
                    }
                }
            }
            _ => problems.push(crate::tr!(plugins::at_phrases_non, at = at)),
        }
        out.intents.push(IntentSpec { phrases, handler, capability });
    }
    if phrases_seen > MAX_PHRASES {
        problems.push(crate::tr!(plugins::contributes_intents_no, MAX_PHRASES = MAX_PHRASES));
    }

    let tools = list(contributes, "tools", problems);
    if tools.len() > MAX_TOOLS {
        problems.push(crate::tr!(plugins::contributes_tools_no, MAX_TOOLS = MAX_TOOLS));
    }
    for (index, item) in tools.iter().enumerate().take(MAX_TOOLS) {
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        let at = format!("contributes.tools[{index}]");
        if !tool_name(&name) {
            problems.push(crate::tr!(plugins::at_name_lower, at = at));
        } else if tool_spec(&name).is_some() || name.starts_with("mcp_") {
            problems.push(crate::tr!(plugins::at_name_name, at = at, name = name));
        } else if out.tools.iter().any(|tool| tool.name == name) {
            problems.push(crate::tr!(plugins::at_name_name_twice, at = at, name = name));
        }
        let description: String = item
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .chars()
            .take(1024)
            .collect();
        if description.is_empty() {
            problems.push(crate::tr!(plugins::at_description_is, at = at));
        }
        let input = match item.get("input").or_else(|| item.get("inputSchema")) {
            None => json!({ "type": "object", "properties": {} }),
            Some(schema) if schema.get("type") == Some(&json!("object")) => normalize_schema(schema),
            Some(_) => {
                problems.push(crate::tr!(plugins::at_input_json, at = at));
                json!({ "type": "object", "properties": {} })
            }
        };
        let read_only = item.pointer("/annotations/readOnlyHint").and_then(Value::as_bool).unwrap_or(false);
        let hint = |name: &str| item.pointer(&format!("/annotations/{name}")).and_then(Value::as_bool).unwrap_or(false);
        let danger = crate::bus::danger::Danger::of_annotations(hint("destructiveHint"), hint("openWorldHint"));
        let title = [item.get("title"), item.pointer("/annotations/title")]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>())
            .find(|title| !title.is_empty());
        out.tools.push(ToolSpec {
            title,
            handler: handler_of(item, &name, &at, problems),
            capability: capability_of(item, &at, problems),
            name,
            description,
            input,
            read_only,
            danger: if read_only { None } else { danger },
        });
    }

    let media = list(contributes, "media", problems);
    for (index, item) in media.iter().enumerate() {
        let at = format!("contributes.media[{index}]");
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        if !valid_id(&id.replace('_', "-")) {
            problems.push(crate::tr!(plugins::at_id_lower, at = at));
        } else if out.media.iter().any(|spec| spec.id == id) {
            problems.push(crate::tr!(plugins::at_id_id, at = at, id = id));
        }
        let Some(kind) = item.get("kind").and_then(Value::as_str).and_then(MediaKind::parse) else {
            problems.push(crate::tr!(plugins::at_kind_radio, at = at));
            continue;
        };
        let handler = handler_of(item, &id, &at, problems);
        out.media.push(MediaSpec { id, kind, handler });
    }

    let events = list(contributes, "events", problems);
    for (index, item) in events.iter().enumerate() {
        let at = format!("contributes.events[{index}]");
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        if !PLUGIN_EVENTS.contains(&name.as_str()) {
            problems.push(crate::tr!(
                plugins::at_event_name,
                at = at,
                name = name,
                plugin_events = PLUGIN_EVENTS.join(", ")
            ));
            continue;
        }
        let handler = handler_of(item, "", &at, problems);
        out.events.push(EventSpec { name, handler });
    }
    let schedules = list(contributes, "schedules", problems);
    if !schedules.is_empty() && !asks(permissions, "system/schedule", crate::bus::Level::Call) {
        problems.push(crate::tr!(plugins::contributes_schedules_link));
    }
    if schedules.len() > super::schedule::MAX_RHYTHMS {
        problems.push(crate::tr!(plugins::contributes_schedules_up, max_rhythms = super::schedule::MAX_RHYTHMS));
    }
    for (index, item) in schedules.iter().enumerate().take(super::schedule::MAX_RHYTHMS) {
        let at = format!("contributes.schedules[{index}]");
        let Some(spec) = super::schedule::rhythm(item, &at, permissions, problems) else { continue };
        if out.schedules.iter().any(|known| known.id == spec.id) {
            problems.push(crate::tr!(plugins::at_id_id_already, at = at, id = spec.id));
            continue;
        }
        out.schedules.push(spec);
    }
    out.bus = bus_spec(contributes.get("bus"), permissions, problems);
    out.activators = activators(contributes, permissions, problems);
    out.character_words =
        !out.activators.is_empty() && contributes.get("characterWords").and_then(Value::as_bool).unwrap_or(false);
    out
}

/// `contributes.activators`: an app's own words that wake the station, by the letter `system/activator` → `wake`.
fn activators(
    contributes: &Map<String, Value>,
    permissions: &[Permission],
    problems: &mut Vec<String>,
) -> Vec<ActivatorSpec> {
    let items = list(contributes, "activators", problems);
    if !items.is_empty() && !asks(permissions, crate::bus::providers::system::ACTIVATOR, crate::bus::Level::Call) {
        problems.push(crate::tr!(services::contributes_activators_needs));
    }
    if items.len() > MAX_ACTIVATORS {
        problems.push(crate::tr!(services::contributes_activators_up, max = MAX_ACTIVATORS));
    }
    let mut out: Vec<ActivatorSpec> = Vec::new();
    for (index, item) in items.iter().enumerate().take(MAX_ACTIVATORS) {
        let at = format!("contributes.activators[{index}]");
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        if !valid_id(&id) {
            problems.push(crate::tr!(services::at_id_lowercase, at = at));
            continue;
        }
        if out.iter().any(|known| known.id == id) {
            problems.push(crate::tr!(plugins::at_id_id, at = at, id = id));
            continue;
        }
        let title = item.get("title").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if title.is_empty() || title.chars().count() > 40 {
            problems.push(crate::tr!(services::at_title_word, at = at));
            continue;
        }
        let heard = crate::ear::word::heard(item.get("heard")).unwrap_or_else(|| {
            problems.push(crate::tr!(services::at_heard_list, at = at));
            Vec::new()
        });
        let character = item
            .get("character")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|character| !character.is_empty() && character.len() <= 80)
            .map(str::to_string);
        let check = item.get("check").and_then(Value::as_bool).unwrap_or(false);
        out.push(ActivatorSpec { id, title, heard, character, check });
    }
    out
}

/// `contributes.bus`: every problem named.
fn bus_spec(value: Option<&Value>, permissions: &[Permission], problems: &mut Vec<String>) -> BusSpec {
    let Some(value) = value else { return BusSpec::default() };
    let Some(bus) = value.as_object() else {
        problems.push(crate::tr!(plugins::contributes_bus_object));
        return BusSpec::default();
    };
    let mut spec = BusSpec::default();
    let names = |key: &str, problems: &mut Vec<String>| -> Vec<String> {
        match bus.get(key) {
            None => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| match item.as_str() {
                    Some(name) if identifier(name) || news_name(name) => Some(name.to_string()),
                    _ => {
                        problems.push(crate::tr!(
                            plugins::contributes_bus_key,
                            key = key,
                            item = crate::skills::js::string_of(item)
                        ));
                        None
                    }
                })
                .collect(),
            Some(_) => {
                problems.push(crate::tr!(plugins::contributes_bus_key_list, key = key));
                Vec::new()
            }
        }
    };
    spec.private = names("private", problems);
    spec.emits = names("emits", problems);
    if let Some(marks) = bus.get("danger") {
        match marks.as_object() {
            Some(marks) => {
                for (handle, mark) in marks {
                    match mark.as_str().and_then(crate::bus::danger::Danger::of_handle) {
                        Some(danger) => {
                            spec.danger.insert(handle.clone(), danger);
                        }
                        None => problems.push(crate::tr!(plugins::contributes_bus_danger, handle = handle)),
                    }
                }
            }
            None => problems.push(crate::tr!(plugins::contributes_bus_danger_object)),
        }
    }
    if let Some(ask) = bus.get("ask") {
        match ask.as_str().filter(|name| identifier(name)) {
            Some(name) => spec.ask = Some(name.to_string()),
            None => problems.push(crate::tr!(plugins::contributes_bus_ask)),
        }
    }
    let heard: Vec<&crate::bus::Pattern> = permissions
        .iter()
        .filter_map(|permission| match permission {
            Permission::Bus { level, pattern } if *level >= crate::bus::Level::Listen => Some(pattern),
            _ => None,
        })
        .collect();
    for (index, item) in bus.get("on").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let at = format!("contributes.bus.on[{index}]");
        let from = item.get("from").and_then(Value::as_str).map(crate::bus::Pattern::parse);
        let Some(Ok(from)) = from else {
            problems.push(crate::tr!(plugins::at_from_whose, at = at));
            continue;
        };
        let event = item.get("event").and_then(Value::as_str).unwrap_or_default().to_string();
        if !news_name(&event) {
            problems.push(crate::tr!(plugins::at_event_name_of, at = at));
            continue;
        }
        if !heard.iter().any(|pattern| pattern.covers(&from)) {
            problems.push(crate::tr!(plugins::at_to_listen, at = at, from = from));
        }
        let handler = handler_of(item, "", &at, problems);
        spec.on.push(OnSpec { from, event, handler });
    }
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radio() -> Value {
        json!({
            "schema": 1,
            "id": "radio",
            "version": "1.2.0",
            "title": "Радио со всего мира",
            "api": "^2",
            "runs": ["pc", "station", "stationServer"],
            "budget": { "memoryMb": 4, "storageMb": 2 },
            "permissions": ["net:*.api.radio-browser.info"],
            "settings": [{ "key": "country", "type": "string", "title": "Страна", "default": "RU" }],
            "contributes": {
                "intents": [{ "phrases": ["включи радио {station}"], "handler": "playStation", "capability": "radio" }],
                "tools": [{
                    "name": "radio_search",
                    "description": "Ищет радиостанции",
                    "input": { "type": "object", "properties": { "query": { "type": "string" } } },
                    "annotations": { "readOnlyHint": true }
                }],
                "media": [{ "id": "stations", "kind": "radio" }],
                "panel": { "sections": [{ "id": "radio", "title": "Радио", "icon": "music" }] },
                "themes": []
            }
        })
    }

    fn with(mut manifest: Value, pointer: &str, value: Value) -> Value {
        *manifest.pointer_mut(pointer).unwrap_or_else(|| panic!("{pointer}")) = value;
        manifest
    }

    fn problems(manifest: Value) -> Vec<String> {
        check(&manifest).unwrap_err().problems
    }

    /// What an app says of its place in the menu (docs/plans/app-places.md): nothing said, `true` and `{}` are the same;
    /// `false` is the only «no»; a wrong kind, a long short name and an unknown field are told.
    #[test]
    fn the_menu_field() {
        let menu = |menu: Value| with(radio(), "/contributes/panel", json!({ "menu": menu }));
        let read =
            |menu: Value| check(&with(radio(), "/contributes/panel", json!({ "menu": menu }))).unwrap().menu_in(&[]);
        let says_nothing = MenuSpec::default();
        assert_eq!(check(&radio()).unwrap().menu_in(&[]), says_nothing);
        assert_eq!((read(json!({})), read(json!(true))), (says_nothing.clone(), says_nothing.clone()));
        assert_eq!(read(json!(false)), MenuSpec { never: true, ..says_nothing.clone() });
        assert_eq!(
            read(json!({ "short": " Покупки ", "fill": true, "dock": true, "settings": "settings" })),
            MenuSpec {
                never: false,
                short: Some("Покупки".into()),
                fill: true,
                dock: true,
                settings: Some("settings".into())
            }
        );
        for wrong in [json!("left"), json!(["dock"]), json!(null), json!(1)] {
            assert_eq!(
                problems(menu(wrong)),
                ["contributes.panel.menu: false или объект {short, fill, dock, settings}"]
            );
        }
        let short = "contributes.panel.menu.short: короткое имя для кнопки внизу, до 12 знаков";
        for wrong in [json!("Список покупок"), json!(""), json!("  "), json!(7)] {
            assert_eq!(problems(menu(json!({ "short": wrong }))), [short]);
        }
        assert!(check(&menu(json!({ "short": "Двенадцать12" }))).is_ok());
        assert_eq!(problems(menu(json!({ "fill": "yes" }))), ["contributes.panel.menu.fill: true или false"]);
        assert_eq!(problems(menu(json!({ "dock": 1 }))), ["contributes.panel.menu.dock: true или false"]);
        for wrong in [json!("настройки"), json!("a/b"), json!(""), json!("x".repeat(41)), json!(true)] {
            assert_eq!(
                problems(menu(json!({ "settings": wrong }))),
                ["contributes.panel.menu.settings: имя вкладки латиницей, например settings"]
            );
        }
        assert_eq!(
            problems(menu(json!({ "side": true }))),
            ["contributes.panel.menu: поля «side» нет. Есть short, fill, dock, settings."]
        );
    }

    /// The short name follows the title's language: a translated title without a short name of its own has none.
    #[test]
    fn the_short_name_is_of_the_titles_language() {
        let mut manifest = with(radio(), "/contributes/panel", json!({ "menu": { "short": "Покупки" } }));
        manifest["languages"] = json!(["ru", "en", "de", "fr"]);
        manifest["locales"] = json!({
            "en": { "title": "Shopping list", "menu": { "short": "Shopping" } },
            "de": { "title": "Gemeinsame Einkaufsliste" },
            "fr": { "description": "La liste des courses" }
        });
        let read = check(&manifest).unwrap();
        let short = |code: &str| read.menu_in(&[code.to_string()]).short;
        assert_eq!(short("ru").as_deref(), Some("Покупки"));
        assert_eq!(short("en").as_deref(), Some("Shopping"));
        assert_eq!(short("de"), None, "«Покупки» is not the short of a German title");
        assert_eq!(short("fr").as_deref(), Some("Покупки"), "the title itself is the source's here");
        manifest["locales"]["en"]["menu"] = json!({ "short": "Shopping list" });
        assert_eq!(problems(manifest.clone()), ["locales.en.menu.short: короткое имя для кнопки внизу, до 12 знаков"]);
        manifest["locales"]["en"]["menu"] = json!({ "dock": true });
        assert_eq!(problems(manifest), ["locales.en.menu: только short"]);
    }

    /// An app's HTML window (docs/plans/widgets-apps.md, stage 6): `true`, `{}` and the whole form read; a window
    /// with a network of its own, an unknown field, no place to show it, or a call that takes the panel's names is
    /// refused.
    #[test]
    fn the_window_field() {
        let window =
            |window: Value| with(radio(), "/contributes/panel", json!({ "calls": ["list"], "window": window }));
        let plain = WindowSpec { icon: None, screen: true, tile: None, prefers_border: None };
        assert_eq!(check(&window(json!(true))).unwrap().window(), Some(plain.clone()));
        assert_eq!(check(&window(json!({}))).unwrap().window(), Some(plain));
        assert_eq!(check(&window(json!(false))).unwrap().window(), None);
        assert_eq!(check(&radio()).unwrap().window(), None);
        let full = json!({ "icon": "list", "screen": false, "tile": { "size": "small", "initial": true }, "prefersBorder": false });
        assert_eq!(
            check(&window(full)).unwrap().window(),
            Some(WindowSpec {
                icon: Some("list".into()),
                screen: false,
                tile: Some(WindowTile { size: TileSize::Small, sizes: None, initial: true }),
                prefers_border: Some(false),
            })
        );
        let tile = check(&window(json!({ "tile": {} }))).unwrap().window().unwrap().tile;
        assert_eq!(tile, Some(WindowTile { size: TileSize::Large, sizes: None, initial: false }));
        // The grid's four sizes (docs/plans/desk-widgets.md): wide and tall beside the old two; any other word is told.
        for size in TileSize::ALL {
            let tile = check(&window(json!({ "tile": { "size": size.as_str() } }))).unwrap().window().unwrap().tile;
            assert_eq!(tile, Some(WindowTile { size, sizes: None, initial: false }));
        }
        assert_eq!(
            problems(window(json!({ "tile": { "size": "huge" } }))),
            ["contributes.panel.window.tile.size: small, wide, tall или large"]
        );
        assert_eq!(
            TileSize::ALL.map(TileSize::points),
            [(168, 168), (352, 168), (168, 352), (352, 352)],
            "cells of 76 points with 16-point gaps"
        );
        // The sizes a tile takes: each once, in the grid's order; its size, said or the large unsaid, among them.
        let tile = |tile: Value| check(&window(json!({ "tile": tile }))).unwrap().window().unwrap().tile.unwrap();
        let taken = tile(json!({ "size": "wide", "sizes": ["wide", "small"] }));
        assert_eq!((taken.size, taken.sizes), (TileSize::Wide, Some(vec![TileSize::Small, TileSize::Wide])));
        assert_eq!(tile(json!({ "sizes": ["tall", "large"] })).size, TileSize::Large);
        let list = "contributes.panel.window.tile.sizes: список размеров из small, wide, tall, large, без повторов";
        for wrong in [json!([]), json!(["large", "large"]), json!(["huge"]), json!("large")] {
            assert_eq!(problems(window(json!({ "tile": { "sizes": wrong } }))), [list], "{wrong}");
        }
        let among =
            "contributes.panel.window.tile: size должен быть среди sizes. Без size плитка встаёт в размере large.";
        assert_eq!(problems(window(json!({ "tile": { "size": "large", "sizes": ["small", "wide"] } }))), [among]);
        assert_eq!(problems(window(json!({ "tile": { "sizes": ["small", "wide"] } }))), [among]);
        assert_eq!(
            problems(window(json!({ "tile": { "width": 2 } }))),
            ["contributes.panel.window.tile: только size, sizes и initial"]
        );
        let network ="contributes.panel.window: у окошка нет своей сети. Данные идут через функции приложения (contributes.panel.calls).";
        assert_eq!(problems(window(json!({ "csp": { "connectDomains": ["https://api.example.com"] } }))), [network]);
        assert_eq!(problems(window(json!({ "connectDomains": ["https://api.example.com"] }))), [network]);
        assert_eq!(
            problems(window(json!({ "title": "Список" }))),
            ["contributes.panel.window: поля «title» нет. Есть icon, screen, tile, prefersBorder."]
        );
        assert_eq!(
            problems(window(json!({ "screen": false }))),
            ["contributes.panel.window: окошку нужно место. Оставьте screen или добавьте tile."]
        );
        assert_eq!(
            problems(window(json!({ "icon": "../list" }))),
            ["contributes.panel.window.icon: имя значка латиницей, например list"]
        );
        let taken = with(radio(), "/contributes/panel", json!({ "calls": ["list", "duowave_x"], "window": true }));
        assert_eq!(
            problems(taken),
            ["contributes.panel.calls: имена на duowave_ заняты пультом для окошка (duowave_x)"]
        );
        // Without a window, a call of that name is the app's own business.
        assert!(check(&with(radio(), "/contributes/panel", json!({ "calls": ["duowave_x"] }))).is_ok());
    }

    /// Packages that go with this one: other ids, each once, with the words of the offer.
    #[test]
    fn companions_are_other_packages_each_once() {
        let mut manifest = radio();
        manifest["companions"] = json!([{ "id": "radio-word", "why": "  своё слово  " }, { "id": "news" }]);
        let read = check(&manifest).unwrap();
        assert_eq!(
            read.companions,
            [
                Companion { id: "radio-word".into(), why: Some("своё слово".into()) },
                Companion { id: "news".into(), why: None }
            ]
        );
        manifest["companions"] = json!([{ "id": "radio" }, { "id": "news" }, { "id": "news" }]);
        assert_eq!(
            problems(manifest.clone()),
            ["companions[0]: id другого пакета, один раз", "companions[2]: id другого пакета, один раз"]
        );
        manifest["companions"] = json!("news");
        assert_eq!(problems(manifest), ["companions: список пакетов-пары [{id, why}]"]);
    }

    /// An app's own words that wake the station (src/activator): read with the right to wake it, refused without.
    #[test]
    fn an_apps_words_that_wake_the_station_need_the_right_to_wake_it() {
        let words = json!([
            { "id": "otto", "title": "Отто", "heard": ["Ото", " отта "], "character": "butler:otto", "check": true },
            { "id": "otto", "title": "Отто" },
            { "id": "Bad Id", "title": "Нет" },
            { "id": "max", "title": "" }
        ]);
        let mut manifest = with(radio(), "/contributes/themes", json!([]));
        manifest["contributes"]["activators"] = words.clone();
        let found = problems(manifest.clone());
        assert!(found.iter().any(|problem| problem.contains("call:system/activator")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("дважды")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("activators[2]: id")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("activators[3]: title")), "{found:?}");

        manifest["permissions"] = json!(["net:*.api.radio-browser.info", "call:system/activator"]);
        manifest["contributes"]["activators"] = json!([words[0].clone()]);
        let read = check(&manifest).unwrap();
        assert_eq!(
            read.contributes.activators,
            [ActivatorSpec {
                id: "otto".into(),
                title: "Отто".into(),
                heard: vec!["ото".into(), "отта".into()],
                character: Some("butler:otto".into()),
                check: true,
            }]
        );
    }

    #[test]
    fn languages_translate_the_texts_and_add_phrases_in_them() {
        let mut manifest = radio();
        manifest["languages"] = json!(["ru", "en"]);
        manifest["locales"] = json!({
            "en": {
                "title": "Radio from all over the world",
                "settings": { "country": { "title": "Country" } },
                "intents": { "playStation": ["play radio {station}"] }
            }
        });
        let manifest = check(&manifest).unwrap();
        assert_eq!(manifest.source_language(), "ru");
        let en = ["en".to_string()];
        let de_then_ru = ["de".to_string(), "ru".to_string(), "en".to_string()];
        assert_eq!(manifest.title_in(&en), "Radio from all over the world");
        assert_eq!(manifest.title_in(&de_then_ru), "Радио со всего мира", "Russian comes before English in that order");
        assert_eq!(manifest.title_in(&["de".to_string()]), "Радио со всего мира", "no German: its own texts");
        assert_eq!(manifest.settings_in(&en)[0].title, "Country");
        assert_eq!(manifest.settings_in(&en)[0].description, None);
        let phrases: Vec<&str> =
            manifest.contributes.intents[0].phrases.iter().map(|phrase| phrase.template.as_str()).collect();
        assert_eq!(phrases, ["включи радио {station}", "play radio {station}"]);
        // The panel shows the phrases of its language; one it has none in gets the app's own.
        assert_eq!(manifest.phrases_in(&en), ["play radio {station}"]);
        assert_eq!(manifest.phrases_in(&["ru".to_string()]), ["включи радио {station}"]);
        assert_eq!(manifest.phrases_in(&["de".to_string()]), ["включи радио {station}"]);
        // Without `languages`: Russian.
        assert_eq!(check(&radio()).unwrap().languages, ["ru"]);
    }

    #[test]
    fn languages_and_their_translations_are_checked() {
        let found = problems(
            with(radio(), "/settings", json!([]))
                .as_object()
                .cloned()
                .map(|mut root| {
                    root.insert("languages".into(), json!(["ru", "EN", "ru"]));
                    root.insert("locales".into(), json!({ "de": {}, "ru": {} }));
                    Value::Object(root)
                })
                .unwrap(),
        );
        assert!(found.iter().any(|problem| problem.contains("EN")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("«ru» дважды")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("locales.de")), "{found:?}");
        let mut manifest = radio();
        manifest["languages"] = json!(["ru", "en"]);
        manifest["locales"] =
            json!({ "en": { "settings": { "city": { "title": "City" } }, "intents": { "nope": ["x"] } } });
        let found = problems(manifest);
        assert!(found.iter().any(|problem| problem.contains("«city»")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("«nope»")), "{found:?}");
    }

    #[test]
    fn reads_the_plans_example() {
        let manifest = check(&radio()).unwrap();
        assert_eq!((manifest.id.as_str(), manifest.version.to_string()), ("radio", "1.2.0".into()));
        assert_eq!(manifest.runs, [Placement::Pc, Placement::Station, Placement::StationServer]);
        assert_eq!(
            manifest.budget,
            Budget {
                memory_mb: 4,
                memory_for: Default::default(),
                storage_mb: 2,
                files_mb: crate::bus::providers::files::APP_FOLDER_MB,
                tasks: 1
            }
        );
        assert_eq!(manifest.hosts(), ["*.api.radio-browser.info"]);
        let intent = &manifest.contributes.intents[0];
        assert_eq!((intent.handler.as_str(), intent.capability), ("playStation", CapabilityName::Radio));
        let tool = &manifest.contributes.tools[0];
        assert_eq!((tool.name.as_str(), tool.handler.as_str(), tool.read_only), ("radio_search", "radio_search", true));
        assert_eq!(tool.capability, CapabilityName::Plugins);
        assert_eq!(
            manifest.contributes.media,
            [MediaSpec { id: "stations".into(), kind: MediaKind::Radio, handler: "stations".into() }]
        );
        assert_eq!(manifest.settings_values(None)["country"], "RU");
        let stored = json!({"country": "DE", "stale": 1});
        assert_eq!(manifest.settings_values(stored.as_object())["country"], "DE");
        let wrong = json!({"country": 5});
        assert_eq!(manifest.settings_values(wrong.as_object())["country"], "RU", "a value that no longer fits");
        assert!(manifest.incompatible_with(Placement::Station).is_none());
    }

    #[test]
    fn a_secret_setting_is_its_backends_as_it_is_and_the_panels_only_as_dots() {
        let settings = json!([
            { "key": "ics", "type": "string", "title": "Ссылка iCal", "secret": true },
            { "key": "country", "type": "string", "title": "Страна", "default": "RU", "secret": false }
        ]);
        let manifest = check(&with(radio(), "/settings", settings)).unwrap();
        assert_eq!(manifest.settings.iter().map(|setting| setting.secret).collect::<Vec<_>>(), [true, false]);
        let link = "https://calendar.example/private-0123/basic.ics";
        let stored = json!({ "ics": link });
        assert_eq!(manifest.settings_values(stored.as_object())["ics"], link);
        let shown = manifest.settings_shown(stored.as_object());
        assert_eq!((shown["ics"].as_str(), shown["country"].as_str()), (Some(SECRET_SHOWN), Some("RU")));
        assert!(!manifest.settings_shown(None).contains_key("ics"), "not set: nothing to hide");
        assert_eq!(manifest.settings_shown(json!({ "ics": "" }).as_object())["ics"], "", "empty stays empty");
        // The panel learns which one is secret; the others say nothing new.
        assert_eq!(serde_json::to_value(&manifest.settings[0]).unwrap()["secret"], true);
        assert!(serde_json::to_value(&manifest.settings[1]).unwrap().get("secret").is_none());

        let number = json!([{ "key": "pin", "type": "number", "title": "Код", "secret": true }]);
        assert_eq!(problems(with(radio(), "/settings", number)), ["settings.pin: secret — только у type string"]);
        let word = json!([{ "key": "ics", "type": "string", "title": "Ссылка", "secret": "yes" }]);
        assert_eq!(problems(with(radio(), "/settings", word)), ["settings.ics: secret — true или false"]);
    }

    #[test]
    fn an_optional_setting_may_stay_empty_and_an_optional_key_is_not_waited_for() {
        // «Лента»: a render server and its key are for an extra — without them this computer draws.
        let settings = json!([
            { "key": "ics", "type": "string", "title": "Ссылка iCal", "secret": true },
            { "key": "renderKey", "type": "string", "title": "Ключ сервера рендера", "secret": true, "optional": true },
            { "key": "channel", "type": "string", "title": "Канал", "optional": true }
        ]);
        let manifest = check(&with(radio(), "/settings", settings)).unwrap();
        let waited: Vec<bool> = manifest.settings.iter().map(|setting| setting.waited(false)).collect();
        assert_eq!(waited, [true, false, false], "only a key the app needs");
        assert!(!manifest.settings[0].waited(true), "set: nothing to wait for");
        // The panel learns which may stay empty; the others say nothing new.
        assert_eq!(serde_json::to_value(&manifest.settings[2]).unwrap()["optional"], true);
        assert!(serde_json::to_value(&manifest.settings[0]).unwrap().get("optional").is_none());

        let word = json!([{ "key": "channel", "type": "string", "title": "Канал", "optional": "yes" }]);
        assert_eq!(problems(with(radio(), "/settings", word)), ["settings.channel: optional — true или false"]);
    }

    /// The owner's word of 12.12: a form to fill, not only keys. A plain setting marked required is waited for as a
    /// key is; without the mark a plain one never is (the weather's place has fallbacks).
    #[test]
    fn a_plain_setting_marked_required_is_waited_for() {
        let settings = json!([
            { "key": "project", "type": "string", "title": "Проект", "required": true },
            { "key": "place", "type": "string", "title": "Где" },
            { "key": "count", "type": "number", "title": "Сколько", "required": true, "default": 3 }
        ]);
        let manifest = check(&with(radio(), "/settings", settings)).unwrap();
        let waited: Vec<bool> = manifest.settings.iter().map(|setting| setting.waited(false)).collect();
        assert_eq!(waited, [true, false, false], "a default fills it");
        assert!(!manifest.settings[0].waited(true));
        assert_eq!(serde_json::to_value(&manifest.settings[0]).unwrap()["required"], true);
        assert!(serde_json::to_value(&manifest.settings[1]).unwrap().get("required").is_none());

        let both = json!([{ "key": "p", "type": "string", "title": "П", "required": true, "optional": true }]);
        assert_eq!(problems(with(radio(), "/settings", both)), ["settings.p: required и optional вместе"]);
        let key = json!([{ "key": "k", "type": "string", "title": "К", "secret": true, "required": true }]);
        assert_eq!(
            problems(with(radio(), "/settings", key)),
            ["settings.k: required — у secret не нужен: ключ и так ждут"]
        );
    }

    /// A tool's words for people (the hand check of 11.12, S1): its `title` and its fields' schema titles in the
    /// app's own language, `locales.<code>.tools.<name>` in the others; never its description, the model's.
    #[test]
    fn a_tool_is_named_to_people_by_its_titles_in_the_households_language() {
        let mut manifest = radio();
        manifest["languages"] = json!(["ru", "en"]);
        manifest["contributes"]["tools"][0]["title"] = json!("Найти станцию");
        manifest["contributes"]["tools"][0]["input"]["properties"]["query"]["title"] = json!("Что искать");
        manifest["contributes"]["tools"][0]["input"]["properties"]["limit"] = json!({ "type": "integer" });
        manifest["locales"] = json!({ "en": { "tools": { "radio_search": { "title": "Find a station", "input": { "query": "Search for" } } } } });
        let manifest = check(&manifest).unwrap();
        let (ru, en) = (["ru".to_string()], ["en".to_string()]);
        assert_eq!(manifest.tool_title_in("radio_search", &ru).as_deref(), Some("Найти станцию"));
        assert_eq!(manifest.tool_title_in("radio_search", &en).as_deref(), Some("Find a station"));
        let labels = |preferences: &[String]| manifest.tool_labels_in("radio_search", preferences);
        assert_eq!(labels(&ru), std::collections::BTreeMap::from([("query".into(), "Что искать".into())]));
        assert_eq!(labels(&en), std::collections::BTreeMap::from([("query".into(), "Search for".into())]));
        // A tool with no title of its own has none: its description is the model's.
        let plain = check(&radio()).unwrap();
        assert_eq!(plain.tool_title_in("radio_search", &ru), None);
        assert!(plain.tool_labels_in("radio_search", &ru).is_empty());
        // A translation of a tool or a field that is not there is a problem.
        let mut wrong = radio();
        wrong["languages"] = json!(["ru", "en"]);
        wrong["locales"] = json!({ "en": { "tools": { "radio_play": { "title": "Play" },
            "radio_search": { "input": { "country": "Country" } } } } });
        let found = problems(wrong);
        assert!(found.iter().any(|problem| problem.contains("инструмента «radio_play» нет")), "{found:?}");
        assert!(found.iter().any(|problem| problem.contains("поля «country» нет")), "{found:?}");
    }

    #[test]
    fn a_secret_names_its_rights_as_the_service_does_and_where_to_get_it() {
        // docs/plans/app-key-rights.md: the rights stay as written, «where» is said in the app's languages.
        let settings = json!([
            { "key": "token", "type": "string", "title": "Токен Hetzner", "secret": true,
              "needs": "Read & Write", "where": "console.hetzner.cloud → Security → API Tokens" }
        ]);
        let mut manifest = with(radio(), "/settings", settings);
        manifest["languages"] = json!(["ru", "en"]);
        manifest["locales"] = json!({ "en": { "settings": { "token": { "title": "Hetzner token",
            "where": "console.hetzner.cloud → Security → API Tokens (project)" } } } });
        let manifest = check(&manifest).unwrap();
        assert_eq!(manifest.settings[0].needs.as_deref(), Some("Read & Write"));
        let english = manifest.settings_in(&["en".to_string()]);
        assert_eq!(english[0].needs.as_deref(), Some("Read & Write"), "never translated");
        assert_eq!(english[0].r#where.as_deref(), Some("console.hetzner.cloud → Security → API Tokens (project)"));
        assert_eq!(serde_json::to_value(&manifest.settings[0]).unwrap()["needs"], "Read & Write");

        let plain = json!([{ "key": "city", "type": "string", "title": "Город", "needs": "Read" }]);
        assert_eq!(problems(with(radio(), "/settings", plain)), ["settings.city: needs и where — только у secret"]);
    }

    #[test]
    fn refuses_another_host_api_or_a_placement_it_does_not_name_with_the_reason() {
        let newer = problems(with(radio(), "/api", json!("^3")));
        assert_eq!(newer, [format!("нужен Host API ^3, а у DuoWave {HOST_API}")]);
        // An app for Host API 1 is told what to do with it.
        let older = problems(with(radio(), "/api", json!("^1.1")));
        assert!(older[0].contains("Host API 1") && older[0].contains("переделайте"), "{older:?}");
        // A character or a theme is data: any Host API reads.
        let character = json!({ "schema": 1, "kind": "character", "id": "ded", "version": "1.0.0", "title": "Дед", "api": "^1",
            "runs": ["pc"], "contributes": { "characters": [] } });
        assert!(check(&character).is_ok(), "{:?}", check(&character).err());
        assert!(check(&with(radio(), "/api", json!(">=1.0.0, <3"))).is_ok());
        let unknown = problems(with(radio(), "/runs", json!(["pc", "station+home"])));
        assert_eq!(unknown, ["runs: «station+home» — нет такого размещения; есть pc, station, stationServer"]);
        let pc_only = check(&with(radio(), "/runs", json!(["pc"]))).unwrap();
        let why = pc_only.incompatible_with(Placement::Station).unwrap();
        assert!(why.contains("На колонке") && why.contains("pc"), "{why}");
        assert!(pc_only.incompatible_with(Placement::Pc).is_none());
        assert_eq!(
            problems(with(radio(), "/schema", json!(2))),
            ["schema 2: эта версия DuoWave понимает манифесты версии 1"]
        );
        let mut wasm = radio();
        wasm["runtime"] = json!("wasm");
        assert_eq!(check(&wasm).unwrap().runtime, Runtime::Wasm);
        let mut flash = radio();
        flash["runtime"] = json!("flash");
        assert!(problems(flash)[0].starts_with("runtime «flash» не подходит"));
        let mut mcp = radio();
        mcp["runtime"] = json!("mcp");
        assert_eq!(problems(mcp.clone())[0], "mcp.url: адрес MCP-сервера (https://…)");
        mcp["mcp"] = json!({ "url": "https://weather.example/mcp" });
        assert_eq!(check(&mcp).unwrap().mcp_url.as_deref(), Some("https://weather.example/mcp"));
    }

    #[test]
    fn an_app_for_the_station_runs_on_one_with_its_turbo_and_an_app_for_a_computer_is_a_face_there() {
        let station_only = check(&with(radio(), "/runs", json!(["station"]))).unwrap();
        assert!(station_only.runs_at(Placement::StationServer), "a station with its Турбо is a station still");
        assert!(station_only.incompatible_with(Placement::StationServer).is_none());
        assert!(!station_only.runs_at(Placement::Pc));
        let pc_plugin = check(&with(radio(), "/runs", json!(["pc"]))).unwrap();
        assert!(!pc_plugin.face_at(Placement::Station), "a plugin for a computer stays refused on a station");
        let mut pc_app = pc_plugin.clone();
        pc_app.kind = PackageKind::App;
        assert!(pc_app.face_at(Placement::Station) && pc_app.face_at(Placement::StationServer));
        assert!(pc_app.incompatible_with(Placement::Station).is_none(), "its face is installed on the centre");
        assert!(!pc_app.face_at(Placement::Pc) && pc_app.runs_at(Placement::Pc));
    }

    #[test]
    fn an_app_runs_one_long_task_at_once_unless_its_budget_asks_for_more() {
        assert_eq!(check(&radio()).unwrap().budget.tasks, 1);
        let mut feed = radio();
        feed["budget"] = json!({ "tasks": 3 });
        assert_eq!(check(&feed).unwrap().budget.tasks, 3);
        feed["budget"] = json!({ "tasks": 9 });
        assert_eq!(problems(feed)[0], "budget.tasks: целое от 1 до 4");
    }

    #[test]
    fn lists_every_problem_at_once() {
        let manifest = json!({
            "schema": 1,
            "id": "Radio!",
            "version": "one",
            "api": "^2",
            "runs": [],
            "budget": { "memoryMb": 500 },
            "permissions": ["camera", "net:http://x.ru", "voice.say"],
            "contributes": {
                "intents": [{ "phrases": ["{station}"], "handler": "play station" }],
                "tools": [{ "name": "set_timer", "description": "" }],
                "media": [{ "id": "stations", "kind": "video" }],
                "events": [{ "name": "request.updated", "handler": "on" }]
            }
        });
        let found = problems(manifest);
        for expected in [
            "id:",
            "version:",
            "нет title",
            "runs:",
            "budget.memoryMb",
            "«camera»",
            "«net:http://x.ru»",
            "«voice.say» — право Host API 1; теперь: call:system/voice",
            "начинаться со слова",
            "handler «play station»",
            "«set_timer» занято",
            "нужно description",
            "kind — radio, music или tales",
            "«request.updated»",
        ] {
            assert!(found.iter().any(|problem| problem.contains(expected)), "{expected} in {found:#?}");
        }
    }

    #[test]
    fn reads_every_kind_of_package_in_one_format_and_keeps_code_to_plugins() {
        assert_eq!(check(&radio()).unwrap().kind, PackageKind::Plugin, "a plugin when it does not say");
        let character = json!({
            "schema": 1, "kind": "character", "id": "ded-moroz", "version": "1.0.0", "title": "Дед Мороз", "api": "^2",
            "runs": ["pc", "station", "stationServer"],
            "contributes": { "characters": [{ "id": "ded-moroz", "prompt": "…", "voices": { "omnivoice": "…" } }] }
        });
        let manifest = check(&character).unwrap();
        assert_eq!(manifest.kind, PackageKind::Character);
        assert_eq!(manifest.license, None);
        let mut licensed = character.clone();
        licensed["license"] = json!("CC BY-NC 4.0, некоммерчески");
        assert_eq!(check(&licensed).unwrap().license.as_deref(), Some("CC BY-NC 4.0, некоммерчески"));
        licensed["license"] = json!("x".repeat(201));
        assert_eq!(problems(licensed), ["license: одна строка до 200 знаков"]);
        // The author: a name or {name, url}, the page https only; our packages name none.
        assert_eq!(manifest.author, None);
        let mut authored = character.clone();
        authored["author"] = json!({"name": "Silikin", "url": "https://github.com/Silikin"});
        assert_eq!(
            check(&authored).unwrap().author,
            Some(Author { name: "Silikin".into(), url: Some("https://github.com/Silikin".into()) })
        );
        authored["author"] = json!(" Silikin ");
        assert_eq!(check(&authored).unwrap().author, Some(Author { name: "Silikin".into(), url: None }));
        authored["author"] = json!({"name": "Silikin", "url": "http://example.com"});
        assert_eq!(problems(authored.clone()), ["author.url: адрес https"]);
        authored["author"] = json!({"url": "https://github.com/Silikin"});
        assert_eq!(problems(authored.clone()), ["author.name: одна строка до 80 знаков"]);
        authored["author"] = json!(["Silikin"]);
        assert_eq!(problems(authored), ["author: имя строкой или объект с name и url"]);
        assert_eq!(manifest.contributes.characters.unwrap()[0]["id"], "ded-moroz");
        assert!(PackageKind::Character.not_a_plugin().is_some() && PackageKind::Plugin.not_a_plugin().is_none());
        let unknown = with(character.clone(), "/kind", json!("skin"));
        assert_eq!(
            problems(unknown),
            ["kind «skin»: такого вида пакетов нет; есть plugin, app, character, theme, agent, recipes, skill, connection, set, content"]
        );
        let mut talking = character.clone();
        talking["permissions"] = json!([]);
        talking["contributes"]["intents"] = json!([{ "phrases": ["скажи хо-хо"], "handler": "ho" }]);
        assert_eq!(problems(talking), ["contributes.intents: у пакета вида character нет кода, это дело плагина"]);
        let mut app = with(character, "/kind", json!("app"));
        app["runtime"] = json!("process");
        assert_eq!(
            problems(app.clone())[0],
            "targets: сборки приложения под платформы (linux-aarch64, darwin-arm64, linux-x86_64)"
        );
        app["targets"] = json!({ "linux-aarch64": { "file": "bin/app-aarch64", "sha256": "a".repeat(64) } });
        app["health"] = json!({ "path": "/ok", "intervalS": 30 });
        let parsed = check(&app).unwrap();
        assert_eq!((parsed.kind, parsed.runtime), (PackageKind::App, Runtime::Process));
        assert_eq!(parsed.targets["linux-aarch64"].file, "bin/app-aarch64");
        assert_eq!(parsed.health, HealthCheck { path: "/ok".into(), interval_s: 30 });
        assert!(!parsed.resident, "started at its first call unless it says");
        app["resident"] = json!(true);
        assert!(check(&app).unwrap().resident);
        app["resident"] = json!("yes");
        assert_eq!(problems(app.clone()), ["resident: true или false — держать ли программу запущенной всё время"]);
        app["resident"] = json!(true);
        app["targets"]["linux-aarch64"]["file"] = json!("../../etc/passwd");
        assert!(problems(app)[0].starts_with("targets.linux-aarch64.file"));
        assert!(platform().contains('-'), "{}", platform());
        let mut resident = radio();
        resident["resident"] = json!(true);
        assert_eq!(problems(resident), ["resident: держать запущенным можно только приложение (kind: app)"]);
        let mut process = radio();
        process["runtime"] = json!("process");
        assert!(problems(process)[0].starts_with("runtime «process» не подходит"), "a plugin's code is not a program");
    }

    /// An app that keeps each person's own is told who called it; any other is not (person.rs).
    #[test]
    fn an_app_says_it_keeps_each_persons_own() {
        let mut app = radio();
        assert!(!check(&app).unwrap().personal, "told nothing unless it says");
        app["personal"] = json!(true);
        assert!(check(&app).unwrap().personal);
        app["personal"] = json!("yes");
        assert_eq!(problems(app), [crate::tr!(plugins::personal_true_or)]);
    }

    /// An app that signs in to a service of «Подключения» with the person's own account stands in that service's window.
    #[test]
    fn an_app_names_the_services_it_signs_in_to() {
        let mut app = radio();
        assert!(check(&app).unwrap().connects.is_empty());
        app["connects"] = json!(["telegram"]);
        assert_eq!(check(&app).unwrap().connects, ["telegram"]);
        for wrong in [json!("telegram"), json!([1]), json!(["../x"]), json!(["one", "two", "three", "four", "five"])] {
            app["connects"] = wrong;
            assert_eq!(problems(app.clone()), [crate::tr!(plugins::connects_up_to)]);
        }
    }

    /// The line under an answer opens an app's page: there is one, and it may stand in the menu.
    #[test]
    fn an_app_has_a_page_unless_it_keeps_it_out_of_the_menu() {
        let page = |panel: Value| check(&with(radio(), "/contributes/panel", panel)).unwrap().has_page();
        assert!(!page(json!({})), "a panel part without a page of its own");
        assert!(!page(json!({ "sections": [] })));
        assert!(page(json!({ "sections": [{ "id": "radio", "title": "Радио" }] })));
        assert!(!page(json!({ "sections": [{ "id": "radio", "title": "Радио" }], "menu": false })));
    }

    /// The VPN on a Station Mini 2 (test 21.11): 24 MB for everything did not fit 23 free, while only WireGuard and
    /// AnyTLS need that much. The base is for the rest; what the program says it uses raises it.
    #[test]
    fn an_app_declares_more_memory_for_what_it_uses() {
        let mut app = radio();
        app["budget"] = json!({ "memoryMb": 22, "memoryMbFor": { "WireGuard": 24, "AnyTLS": 24 } });
        let budget = check(&app).unwrap().budget;
        assert_eq!(budget.memory_most(), 24);
        assert_eq!(budget.memory_for_uses(&[]), (22, None));
        assert_eq!(budget.memory_for_uses(&["VLESS".into(), "Trojan".into()]), (22, None));
        assert_eq!(budget.memory_for_uses(&["VLESS".into(), "wireguard".into()]), (24, Some("WireGuard".into())));
        app["budget"] = json!({ "memoryMb": 22, "memoryMbFor": { "WireGuard": 0 } });
        assert!(problems(app.clone())[0].starts_with("budget.memoryMbFor.WireGuard"), "{:?}", problems(app.clone()));
        app["budget"] = json!({ "memoryMb": 22, "memoryMbFor": [24] });
        assert!(problems(app)[0].starts_with("budget.memoryMbFor:"));
    }

    #[test]
    fn an_app_on_node_names_its_script_and_runs_on_the_computer_only() {
        let mut app = radio();
        app["kind"] = json!("app");
        app["runtime"] = json!("node");
        app["runs"] = json!(["pc"]);
        app["budget"] = json!({ "memoryMb": 512 });
        let parsed = check(&app).unwrap();
        assert_eq!((parsed.kind, parsed.runtime), (PackageKind::App, Runtime::Node));
        assert_eq!(parsed.node_entry.as_deref(), Some("index.js"), "index.js when not said");
        assert!(parsed.targets.is_empty(), "no builds: the script is the same everywhere");
        assert_eq!(parsed.budget.memory_mb, 512, "Node holds more than a script in the gateway");
        app["node"] = json!({ "entry": "engine/server.mjs" });
        assert_eq!(check(&app).unwrap().node_entry.as_deref(), Some("engine/server.mjs"));
        app["node"] = json!({ "entry": "../server.mjs" });
        assert_eq!(problems(app.clone()), ["node.entry: скрипт в пакете, например server.mjs"]);
        app["node"] = json!({ "entry": "server.sh" });
        assert_eq!(problems(app.clone()), ["node.entry: скрипт в пакете, например server.mjs"]);
        app["node"] = json!({ "entry": "server.mjs" });
        app["runs"] = json!(["pc", "station"]);
        assert_eq!(
            problems(app.clone()),
            ["runs: Node есть только у DuoWave на компьютере — у приложения на Node только pc"]
        );
        let mut plugin = radio();
        plugin["runtime"] = json!("node");
        assert!(problems(plugin)[0].starts_with("runtime «node» не подходит"), "a plugin's code is JS in the gateway");
    }

    #[test]
    fn keeps_the_stations_controls_with_the_built_in_skills() {
        let volume = with(radio(), "/contributes/intents/0/capability", json!("volume"));
        assert!(problems(volume)[0].contains("управление колонкой"));
        let nothing = with(radio(), "/contributes/intents/0/capability", json!("teleport"));
        assert!(problems(nothing)[0].contains("нет возможности «teleport»"));
    }

    #[test]
    fn matches_hosts_exactly_or_by_their_domain() {
        let patterns = vec!["*.api.radio-browser.info".to_string(), "example.com".to_string()];
        assert!(host_allowed(&patterns, "de1.api.radio-browser.info"));
        assert!(host_allowed(&patterns, "DE1.api.radio-browser.info."));
        assert!(!host_allowed(&patterns, "api.radio-browser.info"), "the domain itself is not its subdomain");
        assert!(!host_allowed(&patterns, "evilapi.radio-browser.info"));
        assert!(host_allowed(&patterns, "example.com"));
        assert!(!host_allowed(&patterns, "www.example.com"));
        assert!(!host_allowed(&patterns, "example.com.evil.org"));
        assert!(Permission::parse("net:localhost").is_none(), "a bare name is no host on the internet");
        assert!(Permission::parse("net:*.ru").is_none(), "a whole zone is too much");
    }

    /// A card's block `system` (docs/plans/work-systems.md, «The system card»): a placeholder is a whole argument, the
    /// person's words go by stdin, the states are the contract's; anything else is refused before the card is shown.
    #[test]
    fn a_cards_system_block_is_checked_strictly() {
        let mut card = json!({
            "schema": 1, "kind": "agent", "id": "bb", "version": "1.0.0", "title": "bb", "api": "^1", "runs": ["pc"],
            "program": { "name": "bb" },
            "signin": {}, "model": {},
            "system": {
                "contract": 1, "plug": "command",
                "names": { "ru": ["бэбэ"] },
                "start": { "run": ["thread", "spawn", "--project", "{place}", "--prompt-file", "-"], "stdin": "task",
                    "id": ["thread.id", "id"] },
                "stop": { "run": ["thread", "stop", "{work}"] },
                "tell": { "run": ["thread", "tell", "{work}", "--mode", "{when}"], "stdin": "text",
                    "when": { "now": "steer", "after": "queue" } },
                "states": { "active": "working", "done": "ready" }
            }
        });
        let manifest = check(&card).unwrap();
        let system = manifest.agent.unwrap().system.expect("the block");
        assert_eq!(system["start"]["stdin"], "task");
        let refused = |card: &Value| check(card).map(|_| Vec::new()).unwrap_or_else(|error| error.problems);
        card["system"]["stop"]["run"] = json!(["thread", "stop", "--id={work}"]);
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.stop.run")), "a part of an argument");
        card["system"]["stop"]["run"] = json!(["thread", "stop", "{task}"]);
        assert!(!refused(&card).is_empty(), "the words never go into an argument");
        card["system"]["stop"]["run"] = json!(["thread", "stop", "{work}"]);
        card["system"]["start"]["stdin"] = json!("everything");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.start.stdin")));
        card["system"]["start"]["stdin"] = json!("task");
        card["system"]["states"]["done"] = json!("finished");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.states")));
        card["system"]["states"]["done"] = json!("ready");
        card["system"]["plug"] = json!("shell");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.plug")));
        // A verb through MCP: a tool and its server; the person's words may be a whole value there, nothing else.
        card["system"]["plug"] = json!("command");
        card["system"]["stop"] = json!({ "via": "mcp", "server": "T3 Code", "tool": "t3_thread_interrupt",
            "args": { "threadId": "{work}", "force": true } });
        assert!(check(&card).is_ok(), "{:?}", refused(&card));
        card["system"]["stop"]["args"]["threadId"] = json!("id-{work}");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.stop.args")));
        card["system"]["stop"]["args"]["threadId"] = json!("{work}");
        card["system"]["stop"]["tool"] = json!("rm -rf");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.stop.tool")));
        card["system"]["stop"]["tool"] = json!("t3_thread_interrupt");
        // A system wholly through MCP: every verb `via: mcp`.
        card["system"]["plug"] = json!("mcp");
        assert!(refused(&card).iter().any(|problem| problem.starts_with("system.start")), "start is a command");
    }

    /// An agent's card is data: its program by name, its command over ACP, its sign-in — never a shell, never code.
    #[test]
    fn an_agents_card_is_data_and_names_only_its_program() {
        let mut card = json!({
            "schema": 1, "kind": "agent", "id": "opencode", "version": "1.0.0", "title": "OpenCode", "api": "^1",
            "runs": ["pc"], "site": "https://opencode.ai", "terms": "https://opencode.ai/legal/terms-of-service",
            "program": { "name": "opencode", "install": "curl -fsSL https://opencode.ai/v2/install | bash" },
            "acp": { "command": ["acp"] },
            "signin": { "hint": "opencode auth login" },
            "model": { "choose": true },
            "asks": false
        });
        let manifest = check(&card).unwrap();
        assert!(manifest.kind.is_data() && manifest.kind.not_a_plugin().is_some());
        let agent = manifest.agent.unwrap();
        assert_eq!(
            (agent.program.name.as_str(), agent.acp.command.as_slice(), agent.asks),
            ("opencode", ["acp".to_string()].as_slice(), Some(false))
        );
        card["program"]["name"] = json!("python3");
        assert!(check(&card).unwrap_err().problems.iter().any(|problem| problem.contains("не агент")));
        card["program"]["name"] = json!("../bin/agent");
        assert!(check(&card).is_err(), "a name, never a path");
        card["program"]["name"] = json!("opencode");
        card["resume"] = json!("opencode -s");
        assert!(check(&card).is_err(), "resume needs the session's place");
        card["resume"] = Value::Null;
        card["contributes"] = json!({ "tools": [{ "name": "x" }] });
        assert!(check(&card).is_err(), "no code in a card");
    }

    /// The card of Junie (JetBrains) as the catalog carries it: `junie --acp true`, version 1 of the protocol, a model
    /// of the agent's own, the terminal command with the session's place.
    #[test]
    fn the_card_of_junie_is_read_as_data() {
        let card = json!({
            "schema": 1, "kind": "agent", "id": "p-b0b62ae09a9c", "version": "1.0.0", "title": "Junie", "api": "^1",
            "runs": ["pc"], "site": "https://junie.jetbrains.com", "terms": "https://jb.gg/ai-tos",
            "program": { "name": "junie", "install": "curl -fsSL https://junie.jetbrains.com/install.sh | bash",
                "check": ["--version"] },
            "acp": { "command": ["--acp", "true", "--skip-update-check"], "protocol": 1 },
            "signin": { "hint": "junie — войдите в JetBrains-аккаунт или выберите свою модель командой /model" },
            "model": { "choose": false, "via": "agent" },
            "resume": "junie --resume --session-id {session}"
        });
        let agent = check(&card).unwrap().agent.unwrap();
        assert_eq!(agent.program.name, "junie");
        assert_eq!(agent.acp.command, ["--acp", "true", "--skip-update-check"]);
        assert_eq!((agent.acp.protocol, agent.model.choose, agent.asks), (1, false, None));
        assert_eq!(agent.resume.as_deref(), Some("junie --resume --session-id {session}"));
    }

    /// A skill is data: no rights, no settings, nothing on the desk; the host never switches it on.
    #[test]
    fn a_skill_is_a_text_with_no_rights_settings_or_parts() {
        let skill = json!({ "schema": 1, "kind": "skill", "id": "p-0a1b2c3d4e5f", "version": "1.0.0",
            "title": "Garden care", "api": "^2", "runs": ["pc", "station", "stationServer"] });
        let manifest = check(&skill).unwrap();
        assert_eq!(manifest.kind, PackageKind::Skill);
        assert!(manifest.kind.is_data() && manifest.kind.not_a_plugin().is_some());
        assert_eq!(PackageKind::parse("skill"), Some(PackageKind::Skill));
        let mut rights = skill.clone();
        rights["permissions"] = json!(["net:example.com"]);
        assert!(check(&rights).is_err());
    }

    /// A set and a connection card are data: no rights, no settings, nothing on the desk or for the voice.
    #[test]
    fn a_set_and_a_card_are_data_with_no_rights_settings_or_parts() {
        for kind in ["set", "connection"] {
            let data = json!({ "schema": 1, "kind": kind, "id": "p-0a1b2c3d4e5f", "version": "1.0.0",
                "title": "Продажи", "api": "^1", "runs": ["pc", "station", "stationServer"] });
            let manifest = check(&data).unwrap();
            assert!(manifest.kind.is_data() && manifest.kind.not_a_plugin().is_some(), "{kind}");
            for (field, value) in [
                ("permissions", json!(["net:example.com"])),
                ("settings", json!([{ "key": "city", "type": "string", "title": "Город" }])),
                ("contributes", json!({ "voice": [{ "id": "hello", "phrases": ["привет"] }] })),
            ] {
                let mut given = data.clone();
                given[field] = value;
                let problems = check(&given).unwrap_err().problems;
                assert!(problems.iter().any(|problem| problem.contains("это данные")), "{kind} {field}: {problems:?}");
            }
        }
    }

    /// An app names the package its texts come in and the versions it can read; the texts themselves are data.
    #[test]
    fn an_app_names_the_package_of_its_texts_and_the_texts_are_data() {
        let app = json!({ "schema": 1, "kind": "app", "runtime": "node", "id": "p-0a1b2c3d4e5f", "version": "1.0.0",
            "title": "Feed", "api": "^2", "runs": ["pc"], "content": { "id": "p-f5e4d3c2b1a0", "version": "^1.2" } });
        let need = check(&app).unwrap().content.unwrap();
        assert_eq!(need.id, "p-f5e4d3c2b1a0");
        let fits = |version: &str| need.version.matches(&semver::Version::parse(version).unwrap());
        assert_eq!((fits("1.2.0"), fits("1.9.3"), fits("1.1.9"), fits("2.0.0")), (true, true, false, false));
        let without = json!({ "schema": 1, "kind": "app", "runtime": "node", "id": "p-0a1b2c3d4e5f",
            "version": "1.0.0", "title": "Feed", "api": "^2", "runs": ["pc"] });
        assert_eq!(check(&without).unwrap().content, None);
        for wrong in [
            json!("p-f5e4d3c2b1a0"),
            json!({ "id": "p-f5e4d3c2b1a0" }),
            json!({ "id": "p-f5e4d3c2b1a0", "version": "newest" }),
            json!({ "id": "../feed", "version": "^1" }),
            json!({ "id": "p-0a1b2c3d4e5f", "version": "^1" }),
        ] {
            let mut given = app.clone();
            given["content"] = wrong.clone();
            assert!(check(&given).is_err(), "{wrong}");
        }
        // Only a program can read a folder: a plugin and a theme name none.
        for kind in ["plugin", "theme"] {
            let mut given = without.clone();
            given["kind"] = json!(kind);
            given["runtime"] = json!("js");
            given["content"] = json!({ "id": "p-f5e4d3c2b1a0", "version": "^1" });
            assert!(check(&given).is_err(), "{kind}");
        }

        let texts = json!({ "schema": 1, "kind": "content", "id": "p-f5e4d3c2b1a0", "version": "1.2.0",
            "title": "Stories", "api": "^2", "runs": ["pc", "station", "stationServer"] });
        let manifest = check(&texts).unwrap();
        assert_eq!((manifest.kind, PackageKind::parse("content")), (PackageKind::Content, Some(PackageKind::Content)));
        assert!(manifest.kind.is_data() && manifest.kind.not_a_plugin().is_some());
        for (field, value) in [
            ("permissions", json!(["net:example.com"])),
            ("settings", json!([{ "key": "city", "type": "string", "title": "City" }])),
            ("contributes", json!({ "voice": [{ "id": "hello", "phrases": ["hello"] }] })),
        ] {
            let mut given = texts.clone();
            given[field] = value;
            assert!(check(&given).is_err(), "{field}");
        }
    }

    /// «Рецепты» as the build carries them is data: no plugin, no rights, no settings, nothing on the desk.
    #[test]
    fn the_recipes_are_texts_with_no_rights_settings_or_parts() {
        let mut recipes: Value =
            serde_json::from_str(include_str!("../../../../packages/recipes/manifest.json")).unwrap();
        let manifest = check(&recipes).unwrap();
        assert_eq!(manifest.kind, PackageKind::Recipes);
        assert!(manifest.kind.is_data() && manifest.kind.not_a_plugin().is_some());
        assert_eq!(PackageKind::parse("recipes"), Some(PackageKind::Recipes));
        recipes["contributes"] = json!({});
        assert!(check(&recipes).is_ok(), "an empty contributes is nothing");
        for (field, value) in [
            ("permissions", json!(["net:example.com"])),
            ("settings", json!([{ "key": "city", "type": "string", "title": "Город" }])),
            ("contributes", json!({ "panel": { "cards": [{ "id": "main", "title": "Рецепты", "call": "card" }] } })),
        ] {
            let mut wrong = recipes.clone();
            wrong[field] = value;
            assert!(check(&wrong).unwrap_err().problems.iter().any(|problem| problem.starts_with(field)), "{field}");
        }
    }

    #[test]
    fn a_new_package_gets_a_random_id() {
        let (one, two) = (new_package_id(), new_package_id());
        assert!(random_id(&one) && valid_id(&one), "{one}");
        assert_ne!(one, two);
        for not in ["radio", "p-0123456789a", "p-0123456789abc", "p-0123456789AB", "p-0123456789ag", "q-0123456789ab"] {
            assert!(!random_id(not), "{not}");
        }
    }
    #[test]
    fn a_list_setting_has_item_fields_and_no_list_in_a_list() {
        let parse = |settings: Value| {
            let mut problems = Vec::new();
            (settings_of_test(&settings, &mut problems), problems)
        };
        let (specs, problems) = parse(json!([{ "key": "accounts", "type": "list", "title": "Аккаунты", "fields": [
            { "key": "login", "type": "string", "title": "Логин" },
            { "key": "key", "type": "string", "title": "Ключ", "secret": true, "where": "Кабинет → API" }
        ] }]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(specs[0].fields.len(), 2);
        assert!(specs[0].fields[1].secret);
        assert!(specs[0].accepts(&json!([{ "id": "i0a1b2c3d", "login": "a", "key": "k" }])));
        assert!(!specs[0].accepts(&json!([{ "login": "a", "other": 1 }])), "a field the item has not");
        assert!(!specs[0].accepts(&json!([{ "id": "../x" }])), "an id of its own kind");
        for wrong in [
            json!([{ "key": "a", "type": "list", "title": "A" }]),
            json!([{ "key": "a", "type": "list", "title": "A", "fields": [{ "key": "b", "type": "list", "title": "B", "fields": [{ "key": "c", "type": "string", "title": "C" }] }] }]),
            json!([{ "key": "a", "type": "list", "title": "A", "fields": [{ "key": "id", "type": "string", "title": "Id" }] }]),
            json!([{ "key": "a", "type": "string", "title": "A", "fields": [{ "key": "b", "type": "string", "title": "B" }] }]),
            json!([{ "key": "a", "type": "list", "title": "A", "secret": true, "fields": [{ "key": "b", "type": "string", "title": "B" }] }]),
        ] {
            let (specs, problems) = parse(wrong.clone());
            assert!(specs.is_empty() && !problems.is_empty(), "{wrong}");
        }
    }

    #[test]
    fn an_app_says_how_people_call_it() {
        assert!(check(&radio()).unwrap().names.is_empty());
        let named = |names: Value| {
            let mut app = radio();
            app["names"] = names;
            check(&app)
        };
        assert_eq!(named(json!(["Ютуб", "YouTube"])).unwrap().names, ["ютуб", "youtube"]);
        assert_eq!(named(json!(["यूट्यूब", "یوٹیوب"])).unwrap().names, ["यूट्यूब", "یوٹیوب"], "signs are of their letters");
        for wrong in [
            json!("ютуб"),
            json!(["мой"]),
            json!(["мой ютуб"]),
            json!(["you-tube"]),
            json!(["2026"]),
            json!([7]),
            json!(vec!["радиола"; 9]),
        ] {
            assert!(
                named(wrong.clone()).unwrap_err().problems.iter().any(|problem| problem.starts_with("names:")),
                "{wrong}"
            );
        }
    }

    #[test]
    fn an_app_says_what_it_covers_in_the_cards_words() {
        assert!(check(&radio()).unwrap().covers.is_empty());
        let covering = |covers: Value| {
            let mut app = radio();
            app["covers"] = covers;
            check(&app)
        };
        assert_eq!(covering(json!(["calendar", "tasks"])).unwrap().covers, ["calendar", "tasks"]);
        for odd in [
            json!(["weather"]),
            json!(["other"]),
            json!("calendar"),
            json!(["mail", "notes", "files", "home", "music"]),
        ] {
            assert!(covering(odd.clone()).is_err(), "{odd}");
        }
    }
}
