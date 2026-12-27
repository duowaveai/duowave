//! The home's skills for agents (docs/plans/agent-first.md, §8): folders in the Agent Skills format, a `SKILL.md`
//! with front matter `name` and `description` and files beside it. Hermes and FreeHand read this format already.
//!
//! - **Where.** The built-in skills are in the build (`skills/` at the repo's root, and the Workshop's references);
//!   «Рецепты» is a skill made of this home's installed «Рецепты», so a catalog update of it lands here too. The
//!   person's and the agents' skills are folders under `skills/` in the hub's state folder. There is no table: the
//!   marks are in the front matter's `metadata` (`origin`, `by`, `made`), the skills switched off are listed in
//!   `skills/.off.json`, and a removed skill waits in `skills/.removed/` to be put back.
//! - **Who changes what.** An agent writes and removes only skills agents wrote. The person removes their own and the
//!   agents', and switches the built-in and catalog skills off and on; those are never removed.
//! - **Who reads.** Every agent by `skills_list` and `skill_open` on the home line, an agent that speaks MCP's Skills
//!   extension by `skills/list`, `skills/get` and `resources/read` of `skill://`, and the boxes by their files
//!   (`write_into`). The talking model gets the skills made for it: `metadata.talk` says when one is needed,
//!   `metadata.long: true` lets the answer be long (mcp/talk_skill.rs). An agent's skill is never one of them.
//! - **The log.** Each change is a `skill.change` (rule 4).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{json, Value};

use crate::plugins::recipes::Recipes;
use crate::talk::layer::QuickAnswer;

/// The skill's entry file.
pub const SKILL_MD: &str = "SKILL.md";
/// Hermes's model sees this many characters of a description; the list is read by it.
pub const DESCRIPTION_MAX: usize = 60;
/// The mark of a skill for the talk: when it is needed.
const TALK: &str = "metadata.talk";
/// What the talking model is told of when it needs a skill, in characters.
const TALK_WHEN_MAX: usize = 300;
/// A skill's files at most, and its bytes in all.
pub const FILES_MAX: usize = 40;
pub const BYTES_MAX: usize = 512 * 1024;
/// «Рецепты» as a skill.
pub const RECIPES: &str = "duowave-recipes";
/// Where the switched-off names and the removed skills are kept under the store's folder.
const OFF_FILE: &str = ".off.json";
const REMOVED: &str = ".removed";

/// Where a skill comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Bundled,
    Catalog,
    Person,
    Agent,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Bundled => "bundled",
            Origin::Catalog => "catalog",
            Origin::Person => "person",
            Origin::Agent => "agent",
        }
    }

    fn parse(word: &str) -> Option<Origin> {
        match word.trim() {
            "person" => Some(Origin::Person),
            "agent" => Some(Origin::Agent),
            _ => None,
        }
    }

    /// The build's and the catalog's are switched off, never removed.
    pub fn removable(self) -> bool {
        matches!(self, Origin::Person | Origin::Agent)
    }
}

/// What a skill makes of an answer (docs/plans/task-threads.md, section 16): a card, a page, a table, a PDF, a widget, a
/// window, a thing to see or hear.
/// Only the build's skills are one: their line goes into the note of every task.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Answer {
    /// `metadata.answer`: the screens name it in the person's language by this word.
    pub kind: String,
    /// `metadata.when`: what makes it the right one, for the agent.
    #[serde(skip)]
    pub when: String,
}

/// A skill as the lists show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub origin: Origin,
    /// The agent that wrote it (`agent-<key id>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When it was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made: Option<String>,
    pub on: bool,
    /// The set that brought it (docs/plans/connections.md, §4): it goes with the set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    /// It is a kind of answer: on, the agent takes it by itself; off, only when it is asked for by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// The talking model uses it too (`metadata.talk`, `for_the_talk`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub talk: bool,
}

/// A skill the talking model may use (`metadata.talk`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkSkill {
    pub name: String,
    /// When it is needed, a line for the model.
    pub when: String,
    /// `metadata.long: true`: the answer by it may be long.
    pub long: bool,
}

/// A connection of the home, by its category (docs/plans/connections.md, §4 «~~»): a skill of a set that says
/// `~~project tracker` is told which one this home has, when agents may use it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub category: String,
    pub title: String,
    /// The connection's id: its tools reach agents as `<server>_<tool>`.
    pub server: String,
    /// «Агенту можно» is on: only then does the `~~` block name it.
    pub agents: bool,
}

/// A built-in skill: its files as the build has them, `SKILL.md` first.
struct Builtin {
    name: &'static str,
    /// In place of the front matter's, when that is longer than a list shows.
    description: Option<&'static str>,
    files: &'static [(&'static str, &'static str)],
}

const BUILTIN: &[Builtin] = &[
    Builtin {
        name: "duowave-home",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-home/SKILL.md"))],
    },
    Builtin {
        name: "duowave-desks",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-desks/SKILL.md"))],
    },
    Builtin {
        name: "duowave-screens",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-screens/SKILL.md"))],
    },
    Builtin {
        name: "duowave-works",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-works/SKILL.md"))],
    },
    Builtin {
        name: "duowave-memory",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-memory/SKILL.md"))],
    },
    // The kinds of answers (`Answer`), in the order the task's note and the screens name them.
    Builtin {
        name: "duowave-cards",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-cards/SKILL.md"))],
    },
    Builtin {
        name: "duowave-pages",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-pages/SKILL.md"))],
    },
    Builtin {
        name: "duowave-tables",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-tables/SKILL.md"))],
    },
    Builtin {
        name: "duowave-pdf",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-pdf/SKILL.md"))],
    },
    Builtin {
        name: "duowave-widgets",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-widgets/SKILL.md"))],
    },
    Builtin {
        name: "duowave-windows",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-windows/SKILL.md"))],
    },
    Builtin {
        name: "duowave-show",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-show/SKILL.md"))],
    },
    // What the agent's machine does with films and sound: not a kind of answer, its result is shown by `duowave-show`.
    Builtin {
        name: "duowave-media",
        description: None,
        files: &[(SKILL_MD, include_str!("../../../skills/duowave-media/SKILL.md"))],
    },
    // The Workshop's skill and its references, as files of it (docs/plugins/).
    Builtin {
        name: "duowave-plugin-authoring",
        description: Some("Build DuoWave apps, widgets and themes"),
        files: &[
            (SKILL_MD, crate::plugins::workshop::agent::SKILL),
            ("AUTHORING.md", crate::plugins::workshop::agent::AUTHORING),
            ("station.md", crate::plugins::workshop::agent::STATION),
            ("cards.md", crate::plugins::workshop::agent::CARDS),
            ("panel-sdk.d.ts", crate::plugins::workshop::agent::PANEL_SDK),
            ("THEMES.md", crate::plugins::workshop::agent::THEMES),
        ],
    },
];

/// The front matter of a `SKILL.md`: its fields, the `metadata` block's as `metadata.<key>`. A value is one line here
/// however its author wrote it: after `>` or `|`, wrapped, in quotes.
pub fn front_matter(text: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let Some(rest) = opened(text) else { return fields };
    let mut lines =
        rest.lines().take_while(|line| line.trim_end() != "---").filter(|line| !line.trim().is_empty()).peekable();
    let mut block: Option<String> = None;
    while let Some(line) = lines.next() {
        let depth = indent(line);
        let Some((key, value)) = line.trim().split_once(':') else { continue };
        let (key, value) = (key.trim(), value.trim());
        let marked = marks_text(value);
        let mut text = if marked { String::new() } else { value.to_string() };
        // Nothing after `key:` opens a block of fields, unless words stand under it.
        if !value.is_empty() || lines.peek().is_some_and(|next| !is_field(next)) {
            while let Some(more) = lines.next_if(|next| indent(next) > depth) {
                text.push(' ');
                text.push_str(more);
            }
        }
        // The quotes in a text after `>` are its own.
        let text = if marked { text } else { unquoted(text.trim()) };
        let value = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if depth > 0 {
            if let Some(block) = &block {
                fields.insert(format!("{block}.{key}"), value);
            }
        } else if value.is_empty() {
            block = Some(key.to_string());
        } else {
            block = None;
            fields.insert(key.to_string(), value);
        }
    }
    fields
}

/// What follows the `---` a front matter opens with.
fn opened(text: &str) -> Option<&str> {
    text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Whether a value only says that its text stands under it, as YAML writes a long one: `>`, `|`, `>-`, `|2+`.
fn marks_text(value: &str) -> bool {
    value.strip_prefix(['>', '|']).is_some_and(|signs| signs.chars().all(|sign| matches!(sign, '+' | '-' | '1'..='9')))
}

/// Whether a line under `key:` is a field or an item of a list, not words.
fn is_field(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("- ")
        || line.split_once(':').is_some_and(|(key, value)| {
            !key.contains(char::is_whitespace) && (value.is_empty() || value.starts_with(char::is_whitespace))
        })
}

/// A value without the quotes around it. Double ones are read as JSON's, and a text JSON does not take only loses them.
fn unquoted(value: &str) -> String {
    if value.starts_with('"') {
        return serde_json::from_str(value).unwrap_or_else(|_| value.trim_matches('"').to_string());
    }
    match value.strip_prefix('\'').and_then(|text| text.strip_suffix('\'')) {
        Some(text) => text.replace("''", "'"),
        None => value.to_string(),
    }
}

/// The body of a `SKILL.md`, after its front matter.
fn body_of(text: &str) -> &str {
    let Some(rest) = opened(text) else { return text };
    match rest.find("\n---") {
        Some(end) => rest[end + 4..].trim_start_matches(['\r', '\n']),
        None => text,
    }
}

/// A skill's name as Agent Skills allows it: lowercase letters, digits and hyphens, at most 64.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
}

/// A file's path inside a skill: plain parts, no way out.
pub fn plain_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 200
        && !path.starts_with('/')
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.starts_with('.')
                && part.chars().all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter))
        })
}

/// What a store change was: for `skill.change` and the boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Saved,
    Removed,
    Restored,
    On,
    Off,
}

impl Change {
    pub fn as_str(self) -> &'static str {
        match self {
            Change::Saved => "saved",
            Change::Removed => "removed",
            Change::Restored => "restored",
            Change::On => "on",
            Change::Off => "off",
        }
    }
}

type Listener = Box<dyn Fn(&str, Change, &str) + Send + Sync>;

/// The home's skills.
type CatalogFn = Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>;
type ConnectedFn = Box<dyn Fn() -> Vec<Connected> + Send + Sync>;

pub struct SkillStore {
    /// `skills/` in the state folder; none: the build's skills only (a hub with no state folder, the tests).
    root: Option<PathBuf>,
    /// This home's «Рецепты» now.
    recipes: Box<dyn Fn() -> Option<Recipes> + Send + Sync>,
    /// The folders of the skill packages installed from the catalog (kind `skill`), and of the sets' skills.
    catalog: Mutex<Option<CatalogFn>>,
    /// The home's connections agents can use, by category: the `~~` block of a set's skill.
    connected: Mutex<Option<ConnectedFn>>,
    listeners: Mutex<Vec<Listener>>,
    lock: Mutex<()>,
}

impl SkillStore {
    pub fn new(
        root: Option<PathBuf>,
        recipes: impl Fn() -> Option<Recipes> + Send + Sync + 'static,
    ) -> Arc<SkillStore> {
        Arc::new(SkillStore {
            root,
            recipes: Box::new(recipes),
            catalog: Mutex::new(None),
            connected: Mutex::new(None),
            listeners: Mutex::new(Vec::new()),
            lock: Mutex::new(()),
        })
    }

    /// Told of each change: the skill, what, who (`person`, `agent-<id>`). The boxes write their files again, the log
    /// writes `skill.change`.
    pub fn on_change(&self, listener: impl Fn(&str, Change, &str) + Send + Sync + 'static) {
        self.listeners.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Box::new(listener));
    }

    /// The catalog's skill packages changed (installed, updated, removed): its listeners hear it as `catalog`.
    pub fn catalog_changed(&self) {
        self.changed("catalog", Change::Saved, "catalog");
    }

    fn changed(&self, name: &str, change: Change, who: &str) {
        for listener in self.listeners.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter() {
            listener(name, change, who);
        }
    }

    /// Where the skill packages of the catalog are: the plugin host's folders of the packages of kind `skill`.
    pub fn set_catalog(&self, folders: impl Fn() -> Vec<PathBuf> + Send + Sync + 'static) {
        *self.catalog.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(folders));
    }

    /// Where the home's connections are read for the `~~` block (mcp_service.rs, `connected`).
    pub fn set_connected(&self, connected: impl Fn() -> Vec<Connected> + Send + Sync + 'static) {
        *self.connected.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(connected));
    }

    /// A connection was added, removed or changed: the boxes write the sets' skills again, with the new block.
    pub fn connections_changed(&self) {
        self.changed("connections", Change::Saved, "catalog");
    }

    /// The catalog's skills by name, each a package's folder that passes `check_package`; a name the build has is
    /// left out.
    fn catalog_skills(&self) -> Vec<(String, PathBuf)> {
        let folders = match self.catalog.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
            Some(folders) => folders(),
            None => return Vec::new(),
        };
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for folder in folders {
            let Ok(name) = check_package(&folder) else { continue };
            if BUILTIN.iter().any(|builtin| builtin.name == name) || name == RECIPES {
                continue;
            }
            if !found.iter().any(|(known, _)| *known == name) {
                found.push((name, folder));
            }
        }
        found.sort();
        found
    }

    fn off(&self) -> Vec<String> {
        let Some(root) = &self.root else { return Vec::new() };
        std::fs::read_to_string(root.join(OFF_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn keep_off(&self, off: &[String]) -> Result<(), String> {
        let root = self.root.as_ref().ok_or("no state folder")?;
        std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
        let text = serde_json::to_string_pretty(off).unwrap_or_else(|_| "[]".into());
        std::fs::write(root.join(OFF_FILE), text).map_err(|error| error.to_string())
    }

    /// «Рецепты» as a skill's files: its SKILL.md, the principles, the recipes and the examples. None without
    /// principles.
    fn recipes_files(&self) -> Option<Vec<(String, String)>> {
        let recipes = (self.recipes)()?;
        let principles = recipes.principles()?;
        let (ids, examples) = (recipes.ids(), recipes.examples());
        let list = |names: &[String]| names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        let skill = format!(
            "---\nname: {RECIPES}\ndescription: How DuoWave widgets, desks and apps should look\n---\n\n\
             # How DuoWave widgets, desks and apps look\n\n\
             Read this before you build a widget, a desk or an app for DuoWave, a card for `show_card` too. It holds \
             principles, not looks to choose from: a look starts from the task and from the home it goes to.\n\n\
             - `principles.md`: how a look starts from the task and the home. Read it first.\n\
             - `recipes/<id>.md`: a recipe for a kind of thing: {}.\n\
             - `examples/<name>/`: an app's files with the cards it returns: {}.\n\n\
             The words on a card come out in the home's language.\n",
            list(&ids),
            list(&examples)
        );
        let mut files = vec![(SKILL_MD.to_string(), skill), ("principles.md".to_string(), principles)];
        for id in &ids {
            if let Some(text) = recipes.recipe(id) {
                files.push((format!("recipes/{id}.md"), text));
            }
        }
        for name in &examples {
            for (path, text) in recipes.example_files(name) {
                files.push((format!("examples/{name}/{path}"), text));
            }
        }
        Some(files)
    }

    /// The folders of the person's and agents' skills, by name.
    fn on_disk(&self) -> Vec<(String, PathBuf)> {
        let Some(root) = &self.root else { return Vec::new() };
        let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_string();
                (plain_name(&name) && entry.path().join(SKILL_MD).is_file()).then(|| (name, entry.path()))
            })
            .collect();
        found.sort();
        found
    }

    /// The build's, «Рецепты» and the catalog's: nobody writes over them.
    fn built(&self, name: &str) -> bool {
        BUILTIN.iter().any(|builtin| builtin.name == name)
            || name == RECIPES
            || self.catalog_skills().iter().any(|(known, _)| known == name)
    }

    /// Every skill, the ones switched off too: the build's, «Рецепты», then the person's and the agents'.
    pub fn all(&self) -> Vec<SkillInfo> {
        let off = self.off();
        let mut all = Vec::new();
        for builtin in BUILTIN {
            let fields = front_matter(builtin.files[0].1);
            let description = builtin.description.map(str::to_string).or_else(|| fields.get("description").cloned());
            let answer = fields.get("metadata.answer").zip(fields.get("metadata.when"));
            all.push(SkillInfo {
                name: builtin.name.to_string(),
                description: description.unwrap_or_default(),
                origin: Origin::Bundled,
                by: None,
                made: None,
                on: !off.iter().any(|name| name == builtin.name),
                set: None,
                answer: answer.map(|(kind, when)| Answer { kind: kind.clone(), when: when.clone() }),
                talk: fields.contains_key(TALK),
            });
        }
        if let Some(files) = self.recipes_files() {
            let fields = front_matter(&files[0].1);
            all.push(SkillInfo {
                name: RECIPES.to_string(),
                description: fields.get("description").cloned().unwrap_or_default(),
                origin: Origin::Catalog,
                by: None,
                made: None,
                on: !off.iter().any(|name| name == RECIPES),
                set: None,
                answer: None,
                talk: false,
            });
        }
        let catalog = self.catalog_skills();
        for (name, folder) in &catalog {
            let text = std::fs::read_to_string(folder.join(SKILL_MD)).unwrap_or_default();
            all.push(SkillInfo {
                name: name.clone(),
                description: front_matter(&text).get("description").cloned().unwrap_or_default(),
                origin: Origin::Catalog,
                by: None,
                made: None,
                on: !off.contains(name),
                set: set_of(folder),
                answer: None,
                talk: front_matter(&text).contains_key(TALK),
            });
        }
        for (name, folder) in self.on_disk() {
            if BUILTIN.iter().any(|builtin| builtin.name == name)
                || name == RECIPES
                || catalog.iter().any(|(known, _)| *known == name)
            {
                continue;
            }
            let text = std::fs::read_to_string(folder.join(SKILL_MD)).unwrap_or_default();
            let fields = front_matter(&text);
            let origin =
                fields.get("metadata.origin").and_then(|origin| Origin::parse(origin)).unwrap_or(Origin::Person);
            all.push(SkillInfo {
                description: fields.get("description").cloned().unwrap_or_default(),
                origin,
                by: fields.get("metadata.by").cloned(),
                made: fields.get("metadata.made").cloned(),
                on: !off.contains(&name),
                set: None,
                answer: None,
                talk: origin != Origin::Agent && fields.contains_key(TALK),
                name,
            });
        }
        all
    }

    /// The kinds of answers, the switched off ones too: what the note of a task is written by.
    pub fn answers(&self) -> Vec<SkillInfo> {
        let mut all = self.all();
        all.retain(|skill| skill.answer.is_some());
        all
    }

    /// The same for the quick model, a few words each (`metadata.quick`): it reads no skills
    /// (docs/plans/show-in-chat.md, section 7).
    pub fn quick(&self) -> Vec<QuickAnswer> {
        let off = self.off();
        let quick = |builtin: &Builtin| {
            let mut fields = front_matter(builtin.files[0].1);
            Some(QuickAnswer {
                kind: fields.remove("metadata.answer")?,
                words: fields.remove("metadata.quick")?,
                on: !off.iter().any(|name| name == builtin.name),
            })
        };
        BUILTIN.iter().filter_map(quick).collect()
    }

    /// The skills switched on that are made for the talk. An agent's never is: what it wrote is no instruction of the
    /// talking model.
    pub fn for_the_talk(&self) -> Vec<TalkSkill> {
        let marked = |skill: SkillInfo| {
            let mut fields = front_matter(&self.file(&skill.name, SKILL_MD)?);
            let when = fields.remove(TALK).filter(|when| !when.is_empty())?;
            let long = fields.get("metadata.long").is_some_and(|long| long == "true");
            Some(TalkSkill { name: skill.name, when: when.chars().take(TALK_WHEN_MAX).collect(), long })
        };
        self.on().into_iter().filter(|skill| skill.talk).filter_map(marked).collect()
    }

    /// The skills switched on: what agents get.
    pub fn on(&self) -> Vec<SkillInfo> {
        self.all().into_iter().filter(|skill| skill.on).collect()
    }

    /// The removed skills, to put back.
    pub fn removed(&self) -> Vec<SkillInfo> {
        let Some(root) = &self.root else { return Vec::new() };
        let shelf = root.join(REMOVED);
        let mut removed: Vec<SkillInfo> = std::fs::read_dir(&shelf)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_string();
                let text = std::fs::read_to_string(entry.path().join(SKILL_MD)).ok()?;
                let fields = front_matter(&text);
                Some(SkillInfo {
                    description: fields.get("description").cloned().unwrap_or_default(),
                    origin: fields
                        .get("metadata.origin")
                        .and_then(|origin| Origin::parse(origin))
                        .unwrap_or(Origin::Person),
                    by: fields.get("metadata.by").cloned(),
                    made: fields.get("metadata.made").cloned(),
                    on: false,
                    set: None,
                    answer: None,
                    talk: false,
                    name,
                })
            })
            .collect();
        removed.sort_by(|a, b| a.name.cmp(&b.name));
        removed
    }

    pub fn info(&self, name: &str) -> Option<SkillInfo> {
        self.all().into_iter().find(|skill| skill.name == name)
    }

    /// A skill's files, `SKILL.md` first, as text. None: no such skill.
    pub fn files(&self, name: &str) -> Option<Vec<(String, String)>> {
        if let Some(builtin) = BUILTIN.iter().find(|builtin| builtin.name == name) {
            return Some(builtin.files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect());
        }
        if name == RECIPES {
            return self.recipes_files();
        }
        let catalog = self.catalog_skills().into_iter().find(|(known, _)| known == name);
        let (_, folder) = catalog.or_else(|| self.on_disk().into_iter().find(|(known, _)| known == name))?;
        let mut files = Vec::new();
        collect(&folder, &folder, &mut files);
        // A package's manifest is the catalog's, not the skill's.
        if self.catalog_skills().iter().any(|(known, _)| known == name) {
            files.retain(|(path, _)| path != "manifest.json");
        }
        files.sort_by(|a: &(String, String), b| (a.0 != SKILL_MD, &a.0).cmp(&(b.0 != SKILL_MD, &b.0)));
        // A set's skill that names kinds of services by `~~`: what this home connected for each, after its text.
        if let Some(block) = set_dir(&folder).and_then(|set| self.block(&set, &files)) {
            if let Some((_, text)) = files.iter_mut().find(|(path, _)| path == SKILL_MD) {
                text.push_str(&block);
            }
        }
        Some(files)
    }

    /// The `~~` block of a set's skill (docs/plans/connections.md, §4): each word of the set's `connectors` the skill
    /// uses, with the connections agents can use in its category, or a line that there is none yet. The skill's own
    /// text stays as it is; the block is added where an agent reads it.
    fn block(&self, set: &Path, files: &[(String, String)]) -> Option<String> {
        let list = crate::sets::list_of(set)?;
        let used: Vec<&crate::sets::Connector> = list
            .connectors
            .iter()
            .filter(|connector| files.iter().any(|(_, text)| text.contains(&connector.placeholder)))
            .collect();
        if used.is_empty() {
            return None;
        }
        let connected = match self.connected.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
            Some(connected) => connected(),
            None => Vec::new(),
        };
        let mut block = String::from(
            "\n\n---\n\n## Connected in this home\n\nThis skill names kinds of services with `~~`. In this home:\n\n",
        );
        for connector in used {
            let here: Vec<String> = connected
                .iter()
                .filter(|one| one.agents && one.category == connector.category)
                .map(|one| format!("{} (tools `{}_*`)", one.title, one.server))
                .collect();
            let line = if here.is_empty() {
                "nothing connected yet. Ask the person to connect one in DuoWave, «Подключения».".to_string()
            } else {
                here.join(", ")
            };
            block.push_str(&format!("- `{}`: {line}\n", connector.placeholder));
        }
        Some(block)
    }

    /// One file of a skill.
    pub fn file(&self, name: &str, path: &str) -> Option<String> {
        self.files(name)?.into_iter().find(|(known, _)| known == path).map(|(_, text)| text)
    }

    /// A skill written: by a person (`by` none) or an agent (`agent-<id>`). An agent changes only a skill agents
    /// wrote; nobody writes over the build's or the catalog's.
    pub fn save(
        &self,
        name: &str,
        description: &str,
        body: &str,
        files: &[(String, String)],
        by: Option<&str>,
    ) -> Result<SkillInfo, String> {
        let _held = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = self.root.clone().ok_or("skills are kept only on a hub with a state folder")?;
        if !plain_name(name) {
            return Err(format!("«{name}» is no skill name: lowercase letters, digits and hyphens, at most 64"));
        }
        if self.built(name) {
            return Err(format!("«{name}» is DuoWave's own skill: name yours otherwise"));
        }
        let description = description.trim().replace(['\n', '\r'], " ");
        if description.is_empty() || description.chars().count() > DESCRIPTION_MAX {
            return Err(format!("the description is needed, at most {DESCRIPTION_MAX} characters"));
        }
        if body.trim().is_empty() {
            return Err("the skill's text is needed".into());
        }
        if files.len() > FILES_MAX {
            return Err(format!("at most {FILES_MAX} files"));
        }
        let size = body.len() + files.iter().map(|(_, text)| text.len()).sum::<usize>();
        if size > BYTES_MAX {
            return Err("a skill is at most 512 KB".into());
        }
        // Any case: on a Mac's disk «skill.md» is SKILL.md itself.
        if let Some((path, _)) = files.iter().find(|(path, _)| !plain_path(path) || path.eq_ignore_ascii_case(SKILL_MD))
        {
            return Err(format!("«{path}» is no file of a skill: plain names in folders, not SKILL.md"));
        }
        let folder = root.join(name);
        if let (Some(by), Some(known)) = (by, self.info(name)) {
            if known.origin != Origin::Agent {
                return Err(format!(
                    "«{name}» is the person's skill: an agent changes only skills agents wrote ({by})"
                ));
            }
        }
        let origin = if by.is_some() { Origin::Agent } else { Origin::Person };
        let made = crate::utils::time::now_iso();
        let mut text =
            format!("---\nname: {name}\ndescription: {description}\nmetadata:\n  origin: {}\n", origin.as_str());
        if let Some(by) = by {
            text.push_str(&format!("  by: {by}\n"));
        }
        text.push_str(&format!("  made: {made}\n---\n\n{}\n", body.trim()));
        // Written beside, then put in place: a reader never sees half a skill.
        let fresh = root.join(format!(".writing-{name}"));
        let _ = std::fs::remove_dir_all(&fresh);
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&fresh)?;
            std::fs::write(fresh.join(SKILL_MD), &text)?;
            for (path, content) in files {
                let file = fresh.join(path);
                if let Some(parent) = file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(file, content)?;
            }
            if folder.exists() {
                std::fs::remove_dir_all(&folder)?;
            }
            std::fs::rename(&fresh, &folder)
        };
        write().map_err(|error| format!("not written: {error}"))?;
        drop(_held);
        self.changed(name, Change::Saved, by.unwrap_or("person"));
        self.info(name).ok_or_else(|| "not written".to_string())
    }

    /// A skill to `.removed/`: an agent's by an agent, the person's and agents' by the person. The build's and the
    /// catalog's are switched off instead.
    pub fn remove(&self, name: &str, by: Option<&str>) -> Result<(), String> {
        let _held = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let known = self.info(name).ok_or_else(|| format!("no skill «{name}»; skills_list names them"))?;
        if !known.origin.removable() {
            return Err(format!("«{name}» is DuoWave's own skill: the person switches it off in «Скиллы»"));
        }
        if by.is_some() && known.origin != Origin::Agent {
            return Err(format!("«{name}» is the person's skill: an agent removes only skills agents wrote"));
        }
        let root = self.root.clone().ok_or("no state folder")?;
        let shelf = root.join(REMOVED);
        std::fs::create_dir_all(&shelf).map_err(|error| error.to_string())?;
        let _ = std::fs::remove_dir_all(shelf.join(name));
        std::fs::rename(root.join(name), shelf.join(name)).map_err(|error| error.to_string())?;
        drop(_held);
        self.changed(name, Change::Removed, by.unwrap_or("person"));
        Ok(())
    }

    /// A removed skill put back, by the person.
    pub fn restore(&self, name: &str) -> Result<(), String> {
        let _held = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = self.root.clone().ok_or("no state folder")?;
        if !plain_name(name) || !root.join(REMOVED).join(name).is_dir() {
            return Err(format!("no removed skill «{name}»"));
        }
        if root.join(name).exists() {
            return Err(format!("a skill «{name}» is there already"));
        }
        std::fs::rename(root.join(REMOVED).join(name), root.join(name)).map_err(|error| error.to_string())?;
        drop(_held);
        self.changed(name, Change::Restored, "person");
        Ok(())
    }

    /// A skill switched on or off, by the person.
    pub fn switch(&self, name: &str, on: bool) -> Result<(), String> {
        let _held = self.lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.info(name).ok_or_else(|| format!("no skill «{name}»"))?;
        let mut off = self.off();
        off.retain(|known| known != name);
        if !on {
            off.push(name.to_string());
        }
        self.keep_off(&off)?;
        drop(_held);
        self.changed(name, if on { Change::On } else { Change::Off }, "person");
        Ok(())
    }

    /// Every skill switched on, written into an agent's skills folder: the ones written there last time go first, so
    /// a skill switched off or removed is gone from it; the agent's own skills beside them stay.
    pub fn write_into(&self, folder: &Path) -> std::io::Result<()> {
        const WRITTEN: &str = ".duowave-skills.json";
        std::fs::create_dir_all(folder)?;
        let before: Vec<String> = std::fs::read_to_string(folder.join(WRITTEN))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        for name in before.iter().filter(|name| plain_name(name)) {
            let _ = std::fs::remove_dir_all(folder.join(name));
        }
        let mut written = Vec::new();
        for skill in self.on() {
            let Some(files) = self.files(&skill.name) else { continue };
            let place = folder.join(&skill.name);
            let _ = std::fs::remove_dir_all(&place);
            for (path, text) in files {
                let file = place.join(&path);
                if let Some(parent) = file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(file, text)?;
            }
            written.push(skill.name);
        }
        std::fs::write(folder.join(WRITTEN), serde_json::to_string(&written).unwrap_or_else(|_| "[]".into()))
    }

    /// The list for an agent: each switched-on skill's name, origin and description.
    pub fn listed(&self) -> Value {
        let skills: Vec<Value> = self
            .on()
            .into_iter()
            .map(|skill| json!({ "name": skill.name, "description": skill.description, "origin": skill.origin }))
            .collect();
        json!({ "skills": skills })
    }

    /// `skill_open`: a skill's SKILL.md, or one of its files; the files are named at its end.
    pub fn opened(&self, name: &str, path: Option<&str>) -> Result<String, String> {
        let skill = self
            .info(name)
            .filter(|skill| skill.on)
            .ok_or_else(|| format!("no skill «{name}»; skills_list names them"))?;
        let files = self.files(&skill.name).unwrap_or_default();
        let path = path.map(str::trim).filter(|path| !path.is_empty()).unwrap_or(SKILL_MD);
        let text = files.iter().find(|(known, _)| known == path).map(|(_, text)| text.clone());
        let text = text.ok_or_else(|| format!("no file «{path}» in «{name}»"))?;
        let others: Vec<&str> = files.iter().map(|(known, _)| known.as_str()).filter(|known| *known != path).collect();
        Ok(if others.is_empty() || path != SKILL_MD {
            text
        } else {
            format!("{text}\n\nFiles of this skill (skill_open with file): {}", others.join(", "))
        })
    }

    /// MCP's Skills extension (SEP-2640): one skill's entry, its files with their digests.
    pub fn mcp_skill(&self, skill: &SkillInfo) -> Option<Value> {
        let files = self.files(&skill.name)?;
        let uri = |path: &str| format!("skill://{}/{path}", skill.name);
        let resources: Vec<Value> = files
            .iter()
            .map(|(path, text)| {
                json!({ "uri": uri(path), "digest": rmcp::model::sha256_digest(text.as_bytes()), "size": text.len() })
            })
            .collect();
        let mut frontmatter = json!({ "name": skill.name, "description": skill.description });
        frontmatter["metadata"] = json!({ "origin": skill.origin, "by": skill.by, "made": skill.made });
        Some(json!({ "uri": uri(SKILL_MD), "frontmatter": frontmatter, "resources": resources }))
    }

    /// `resources/read` of a `skill://<name>/<path>`.
    pub fn read_uri(&self, uri: &str) -> Option<(String, String)> {
        let rest = uri.strip_prefix("skill://")?;
        let (name, path) = rest.split_once('/')?;
        self.info(name).filter(|skill| skill.on)?;
        let text = self.file(name, path)?;
        let mime = if path.ends_with(".md") { "text/markdown" } else { "text/plain" };
        Some((text, mime.to_string()))
    }
}

/// The section «Скиллы» (panel, «Настройки» → «Агент»), for whoever may change the settings:
///
/// - `GET /api/v1/skills` → `{skills: [SkillInfo], removed: [SkillInfo]}`;
/// - `GET /api/v1/skills/{name}` → `{skill, files: [{path, text}]}`;
/// - `PUT /api/v1/skills/{name}` `{on}` → 204: switched on or off;
/// - `DELETE /api/v1/skills/{name}` → 204: the person's or an agent's to `.removed/`;
/// - `POST /api/v1/skills/{name}/restore` → 204: put back.
pub fn routes<S>() -> axum::Router<S>
where
    S: crate::platform::http::RouteState + crate::platform::http::Provides<Arc<SkillStore>>,
{
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/v1/skills", get(list_route))
        .route("/api/v1/skills/{name}", get(read_route).put(switch_route).delete(remove_route))
        .route("/api/v1/skills/{name}/restore", post(restore_route))
}

use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;

async fn list_route(Uses(store): Uses<Arc<SkillStore>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(json!({ "skills": store.all(), "removed": store.removed() })))
}

async fn read_route(
    Uses(store): Uses<Arc<SkillStore>>,
    caller: Caller,
    UrlPath(name): UrlPath<String>,
) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let skill = store.info(&name).ok_or_else(|| ApiError::not_found(crate::tr!(plugins::no_such_skill)))?;
    let files: Vec<Value> = store
        .files(&name)
        .unwrap_or_default()
        .into_iter()
        .map(|(path, text)| json!({ "path": path, "text": text }))
        .collect();
    Ok(ok(json!({ "skill": skill, "files": files })))
}

async fn switch_route(
    Uses(store): Uses<Arc<SkillStore>>,
    caller: Caller,
    UrlPath(name): UrlPath<String>,
    Body(body): Body<Value>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    let on = body
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| ApiError::field("on", crate::tr!(plugins::on_true_or)))?;
    store.switch(&name, on).map_err(ApiError::bad_request)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_route(
    Uses(store): Uses<Arc<SkillStore>>,
    caller: Caller,
    UrlPath(name): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    store.remove(&name, None).map_err(ApiError::bad_request)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restore_route(
    Uses(store): Uses<Arc<SkillStore>>,
    caller: Caller,
    UrlPath(name): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    store.restore(&name).map_err(ApiError::bad_request)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The files under a skill's folder, as text, by their paths in it. Hidden ones and unreadable ones are left out.
fn collect(root: &Path, folder: &Path, files: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_name().to_str().is_none_or(|name| name.starts_with('.')) || files.len() >= FILES_MAX * 2 {
            continue;
        }
        if path.is_dir() {
            collect(root, &path, files);
        } else if let (Ok(relative), Ok(text)) = (path.strip_prefix(root), std::fs::read_to_string(&path)) {
            files.push((relative.to_string_lossy().replace('\\', "/"), text));
        }
    }
}

/// The folder of the set a skill's folder is in (`<set>/skills/<name>`): none for a skill package's.
fn set_dir(folder: &Path) -> Option<PathBuf> {
    let skills = folder.parent()?;
    if skills.file_name()? != crate::sets::SKILLS {
        return None;
    }
    let set = skills.parent()?;
    crate::sets::list_of(set).map(|_| set.to_path_buf())
}

/// The id of the set a skill's folder is in.
fn set_of(folder: &Path) -> Option<String> {
    let set = set_dir(folder)?;
    let text = std::fs::read_to_string(set.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_str(&text).ok()?;
    manifest.get("id").and_then(Value::as_str).map(str::to_string)
}

/// Whether a package folder of kind `skill` is a whole skill: a `SKILL.md` with a plain name and a description of at
/// most `DESCRIPTION_MAX` characters, files of plain names, at most `FILES_MAX` of them and `BYTES_MAX` in all. Its
/// skill's name.
pub fn check_package(folder: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(folder.join(SKILL_MD)).map_err(|_| format!("no {SKILL_MD}"))?;
    let fields = front_matter(&text);
    let name = fields.get("name").cloned().unwrap_or_default();
    if !plain_name(&name) {
        return Err(format!("{SKILL_MD} names «{name}»: lowercase letters, digits and hyphens, at most 64"));
    }
    let description = fields.get("description").map(|text| text.trim().chars().count()).unwrap_or_default();
    if description == 0 || description > DESCRIPTION_MAX {
        return Err(format!("{SKILL_MD} needs a description of at most {DESCRIPTION_MAX} characters"));
    }
    if body_of(&text).trim().is_empty() {
        return Err(format!("{SKILL_MD} has no text"));
    }
    let mut files = Vec::new();
    collect(folder, folder, &mut files);
    files.retain(|(path, _)| path != "manifest.json");
    if files.len() > FILES_MAX {
        return Err(format!("more than {FILES_MAX} files"));
    }
    if let Some((path, _)) = files.iter().find(|(path, _)| !plain_path(path)) {
        return Err(format!("«{path}» is no file of a skill"));
    }
    if files.iter().map(|(_, text)| text.len()).sum::<usize>() > BYTES_MAX {
        return Err("more than 512 KB".into());
    }
    Ok(name)
}

/// A body without its front matter, for the Workshop's prompt.
pub fn body(text: &str) -> &str {
    body_of(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Arc<SkillStore>) {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillStore::new(Some(dir.path().join("skills")), || Some(Recipes::built_in()));
        (dir, store)
    }

    #[test]
    fn the_build_s_skills_are_there_each_with_a_short_description() {
        let (_dir, store) = store();
        let all = store.all();
        for name in ["duowave-home", "duowave-desks", "duowave-cards", "duowave-plugin-authoring"] {
            assert!(
                all.iter().any(|skill| skill.name == name && skill.origin == Origin::Bundled && skill.on),
                "{name}"
            );
        }
        for skill in &all {
            assert!(!skill.description.is_empty(), "{}", skill.name);
            assert!(skill.description.chars().count() <= DESCRIPTION_MAX, "{}: {}", skill.name, skill.description);
            assert!(plain_name(&skill.name), "{}", skill.name);
        }
        let authoring = store.files("duowave-plugin-authoring").unwrap();
        assert_eq!(authoring[0].0, SKILL_MD);
        assert!(authoring.iter().any(|(path, _)| path == "AUTHORING.md"));
        assert!(store.opened("duowave-home", None).unwrap().contains("home_brief"));
    }

    #[test]
    fn an_agent_writes_its_skill_and_changes_and_removes_only_agents_skills() {
        let (_dir, store) = store();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = seen.clone();
        store
            .on_change(move |name, change, who| into.lock().unwrap().push(format!("{name} {} {who}", change.as_str())));
        let files = vec![("notes/how.md".to_string(), "steps".to_string())];
        let saved = store
            .save("garden-widgets", "Widgets for the garden", "Put the weather first.", &files, Some("agent-k1"))
            .unwrap();
        assert_eq!((saved.origin, saved.by.as_deref(), saved.on), (Origin::Agent, Some("agent-k1"), true));
        assert_eq!(store.file("garden-widgets", "notes/how.md").as_deref(), Some("steps"));
        let text = store.file("garden-widgets", SKILL_MD).unwrap();
        assert!(
            text.starts_with(
                "---\nname: garden-widgets\ndescription: Widgets for the garden\nmetadata:\n  origin: agent\n"
            ),
            "{text}"
        );

        store.save("my-way", "How I like things", "Short answers.", &[], None).unwrap();
        assert!(store.save("my-way", "x", "y", &[], Some("agent-k1")).unwrap_err().contains("person's skill"));
        assert!(store.remove("my-way", Some("agent-k1")).unwrap_err().contains("person's skill"));
        assert!(store.save("duowave-home", "x", "y", &[], None).is_err(), "the build's name");
        assert!(store.save("Bad Name", "x", "y", &[], None).is_err());
        assert!(store.save("long", &"x".repeat(61), "y", &[], None).is_err());
        let escape = vec![("../out.md".to_string(), "x".to_string())];
        assert!(store.save("escape", "x", "y", &escape, None).is_err());
        assert!(store.remove("duowave-home", None).unwrap_err().contains("switches it off"));

        store.remove("garden-widgets", Some("agent-k1")).unwrap();
        assert!(store.info("garden-widgets").is_none());
        assert_eq!(store.removed().iter().map(|skill| skill.name.as_str()).collect::<Vec<_>>(), ["garden-widgets"]);
        store.restore("garden-widgets").unwrap();
        assert!(store.info("garden-widgets").is_some() && store.removed().is_empty());

        store.switch("duowave-cards", false).unwrap();
        assert!(!store.info("duowave-cards").unwrap().on && store.opened("duowave-cards", None).is_err());
        store.switch("duowave-cards", true).unwrap();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [
                "garden-widgets saved agent-k1",
                "my-way saved person",
                "garden-widgets removed agent-k1",
                "garden-widgets restored person",
                "duowave-cards off person",
                "duowave-cards on person",
            ]
        );
    }

    #[test]
    fn a_skill_from_the_catalog_is_listed_read_and_kept_from_writes() {
        let (dir, store) = store();
        let package = dir.path().join("packages/p-0a1b2c3d4e5f");
        std::fs::create_dir_all(package.join("refs")).unwrap();
        std::fs::write(package.join("manifest.json"), "{}").unwrap();
        std::fs::write(
            package.join(SKILL_MD),
            "---\nname: garden-care\ndescription: Look after the garden\n---\n\nWater at dawn.\n",
        )
        .unwrap();
        std::fs::write(package.join("refs/plants.md"), "Tomatoes.").unwrap();
        // Broken ones are left out: a long description, a name the build has.
        let long = dir.path().join("packages/p-111111111111");
        std::fs::create_dir_all(&long).unwrap();
        std::fs::write(long.join(SKILL_MD), format!("---\nname: long\ndescription: {}\n---\n\nx\n", "x".repeat(61)))
            .unwrap();
        let clash = dir.path().join("packages/p-222222222222");
        std::fs::create_dir_all(&clash).unwrap();
        std::fs::write(clash.join(SKILL_MD), "---\nname: duowave-home\ndescription: Mine\n---\n\nx\n").unwrap();
        assert!(check_package(&long).is_err());
        let folders = vec![package.clone(), long, clash];
        store.set_catalog(move || folders.clone());

        let skill = store.info("garden-care").unwrap();
        assert_eq!(
            (skill.origin, skill.on, skill.description.as_str()),
            (Origin::Catalog, true, "Look after the garden")
        );
        assert!(store.info("long").is_none());
        assert_eq!(store.info("duowave-home").unwrap().origin, Origin::Bundled);
        let paths: Vec<String> = store.files("garden-care").unwrap().into_iter().map(|(path, _)| path).collect();
        assert_eq!(paths, [SKILL_MD, "refs/plants.md"], "no manifest.json");
        assert!(store.save("garden-care", "x", "y", &[], None).unwrap_err().contains("DuoWave's own"));
        assert!(store.remove("garden-care", None).is_err(), "switched off, not removed");
        store.switch("garden-care", false).unwrap();
        assert!(!store.info("garden-care").unwrap().on);
    }

    #[test]
    fn a_description_is_one_line_however_its_author_wrote_it() {
        for (written, read) in [
            (">\n  Gets payroll ready\n  to run.\n\n  Nobody waits.", "Gets payroll ready to run. Nobody waits."),
            ("|-\n  Use when:\n    - it is payday\n    - tax is due", "Use when: - it is payday - tax is due"),
            (">2+\n   \"Run payroll\" or \"pay the team\"", "\"Run payroll\" or \"pay the team\""),
            ("Gets payroll ready\n  to run. Use when: payday", "Gets payroll ready to run. Use when: payday"),
            ("\n  Gets payroll ready\n  to run", "Gets payroll ready to run"),
            ("\"Gets \\\"payroll\\\" ready\n  to run\"", "Gets \"payroll\" ready to run"),
            ("\"Gets payroll ready\"", "Gets payroll ready"),
            ("'The owner''s payroll'", "The owner's payroll"),
            ("Use when asked to \"pay the team\"", "Use when asked to \"pay the team\""),
            ("> 5 people on the payroll", "> 5 people on the payroll"),
        ] {
            let fields = front_matter(&format!("---\nname: payroll\ndescription: {written}\nlicense: MIT\n---\n\nx\n"));
            assert_eq!(fields.get("description").map(String::as_str), Some(read), "{written}");
            assert_eq!((fields["name"].as_str(), fields["license"].as_str()), ("payroll", "MIT"), "{written}");
        }
    }

    #[test]
    fn a_block_of_the_front_matter_keeps_its_fields_and_a_windows_file_reads_the_same() {
        let text =
            "---\nname: payroll\nmetadata:\n  origin: agent\n  note: >\n    Over two\n    lines\n  made: 2026-12-23\n\
                    triggers:\n  - pay the team\ndescription: Payroll\n---\n\nText.\n";
        let windows = text.replace('\n', "\r\n");
        for text in [text, windows.as_str()] {
            let fields = front_matter(text);
            let read = |key: &str| fields.get(key).map(String::as_str);
            assert_eq!((read("metadata.origin"), read("metadata.made")), (Some("agent"), Some("2026-12-23")));
            assert_eq!(read("metadata.note"), Some("Over two lines"));
            assert_eq!((read("description"), read("triggers")), (Some("Payroll"), None));
            assert_eq!(body(text).trim(), "Text.");
        }
    }

    #[test]
    fn the_boxes_get_every_skill_switched_on_and_lose_one_switched_off() {
        let (dir, store) = store();
        let folder = dir.path().join("box/skills/duowave");
        std::fs::create_dir_all(folder.join("its-own")).unwrap();
        std::fs::write(folder.join("its-own/SKILL.md"), "the agent's").unwrap();
        store.write_into(&folder).unwrap();
        assert!(folder.join("duowave-home/SKILL.md").is_file() && folder.join("duowave-cards/SKILL.md").is_file());
        assert!(folder.join("duowave-plugin-authoring/AUTHORING.md").is_file());
        if Recipes::built_in().principles().is_some() {
            assert!(folder.join("duowave-recipes/principles.md").is_file());
        }
        store.switch("duowave-desks", false).unwrap();
        store.write_into(&folder).unwrap();
        assert!(!folder.join("duowave-desks").exists(), "switched off: gone from the box");
        assert!(folder.join("its-own/SKILL.md").is_file(), "the agent's own stays");
    }

    #[test]
    fn the_extension_gives_each_file_with_its_digest_and_reads_it_by_its_uri() {
        let (_dir, store) = store();
        let home = store.info("duowave-home").unwrap();
        let skill = store.mcp_skill(&home).unwrap();
        assert_eq!(skill["uri"], "skill://duowave-home/SKILL.md");
        let text = store.read_uri("skill://duowave-home/SKILL.md").unwrap().0;
        assert_eq!(skill["resources"][0]["digest"], rmcp::model::sha256_digest(text.as_bytes()));
        assert!(store.read_uri("skill://duowave-home/../../etc").is_none());
        assert_eq!(front_matter(&text).get("name").map(String::as_str), Some("duowave-home"));
    }
}
