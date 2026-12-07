//! A command pack as read (docs/plans/multilingual-speech.md, «Command packs»): `gateway/locales/commands/<code>.json`.
//!
//! - `commands`: per command id (`table.rs`), the patterns that say it. A pattern is a regular expression over the
//!   normalized phrase, anchored on the whole of it; `{slot}` is a free part read by the command's slot reader, and a
//!   named group `(?P<slot>…)` is a part said in this language's own way. The table's order decides which command
//!   takes a phrase two of them could, the same in every language.
//! - `need`: per command, expressions the whole phrase must match too; `not`: per command, per slot, an expression
//!   the slot must not match (`phrase` for the whole phrase).
//! - `examples`: per command, phrases it must take, the check of every pack from the server.
//! - `words`: what the slots are read with (`slots.rs`); `model`: the words that decide a command and a hard
//!   question on the model's path; `say`: the replies by id.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use super::slots::{Words, WordsFile};
use super::table;

/// The highest pack format this build reads.
pub const FORMAT: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    language: String,
    #[allow(dead_code)]
    version: u64,
    #[allow(dead_code)]
    format: u32,
    #[allow(dead_code)]
    status: Value,
    #[serde(default)]
    commands: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    need: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    not: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    examples: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    words: WordsFile,
    #[serde(default)]
    model: Option<ModelFile>,
    #[serde(default)]
    say: serde_json::Map<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ModelFile {
    /// What a command starts with: «включи», «turn on».
    command: Vec<String>,
    /// A wish to hear or to have something done, from the start: «хочу послушать», «can you play».
    wants: Vec<String>,
    /// Words of the station's capabilities, anywhere: «таймер», «volume»; outside a question, a command.
    action: Vec<String>,
    /// What a question starts with.
    question: Vec<String>,
    /// What a hard question starts with: the smart profile.
    hard: Vec<String>,
}

/// A command's patterns in a pack.
#[derive(Debug)]
pub(super) struct Compiled {
    pub patterns: Vec<Regex>,
    pub need: Vec<Regex>,
    /// Slot name (`phrase` for the whole phrase), and what it must not match.
    pub not: Vec<(String, Regex)>,
}

/// The words that decide, for a language, a command and a hard question on the model's path.
#[derive(Debug)]
pub struct Model {
    command: Option<Regex>,
    wants: Option<Regex>,
    action: Option<Regex>,
    question: Option<Regex>,
    hard: Option<Regex>,
}

/// Phrases with a word count at least this are hard questions in any language.
const HARD_WORDS: usize = 14;

impl Model {
    /// Whether a command for the station is likely (an imperative, a wish to hear something, words of the
    /// station's capabilities outside a question).
    pub fn looks_like_command(&self, normalized: &str) -> bool {
        let matches = |regex: &Option<Regex>| regex.as_ref().is_some_and(|regex| regex.is_match(normalized));
        if matches(&self.command) || matches(&self.wants) {
            return true;
        }
        matches(&self.action) && !matches(&self.question)
    }

    /// A hard question: one of its words, or a phrase of 14 words and more.
    pub fn hard(&self, normalized: &str) -> bool {
        self.hard.as_ref().is_some_and(|regex| regex.is_match(normalized))
            || normalized.split(' ').count() >= HARD_WORDS
    }
}

/// The replies by id: plain lines, plural forms by CLDR category, lists (weekdays, months). Nested objects give ids
/// with dots: `units.minute`.
#[derive(Debug, Default)]
pub struct Say {
    pub(super) lines: HashMap<String, String>,
    pub(super) plurals: HashMap<String, HashMap<String, String>>,
    pub(super) lists: HashMap<String, Vec<String>>,
}

const CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The CLDR plural category of a whole number in a language: `one`, `few`, `many`, `other` and the rest.
pub fn category(language: &str, n: u64) -> &'static str {
    let (ten, hundred) = (n % 10, n % 100);
    match language {
        "ru" | "uk" | "be" => match (ten, hundred) {
            (1, h) if h != 11 => "one",
            (2..=4, h) if !(12..=14).contains(&h) => "few",
            _ => "many",
        },
        "pl" => match (n, ten, hundred) {
            (1, _, _) => "one",
            (_, 2..=4, h) if !(12..=14).contains(&h) => "few",
            _ => "many",
        },
        "cs" | "sk" => match n {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "fr" | "pt" | "hi" => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "ja" | "zh" | "ko" | "th" | "vi" | "id" | "ms" | "lo" | "my" | "km" => "other",
        "ar" => match (n, hundred) {
            (0, _) => "zero",
            (1, _) => "one",
            (2, _) => "two",
            (_, 3..=10) => "few",
            (_, 11..=99) => "many",
            _ => "other",
        },
        "he" => match n {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

impl Say {
    /// A line by id.
    pub fn line(&self, id: &str) -> Option<&str> {
        self.lines.get(id).map(String::as_str)
    }

    /// A list by id: weekdays, months.
    pub fn list(&self, id: &str) -> Option<&[String]> {
        self.lists.get(id).map(Vec::as_slice)
    }

    /// The form of `n` by id in a language, `{n}` filled: the category's, else `other`, else any.
    pub fn plural(&self, id: &str, language: &str, n: u64) -> Option<String> {
        let forms = self.plurals.get(id)?;
        let form = forms
            .get(category(language, n))
            .or_else(|| forms.get("other"))
            .or_else(|| forms.get("many"))
            .or_else(|| forms.values().next())?;
        Some(form.replace("{n}", &n.to_string()))
    }

    fn read(map: &serde_json::Map<String, Value>) -> Result<Say, String> {
        let mut say = Say::default();
        say.walk("", map)?;
        Ok(say)
    }

    fn walk(&mut self, prefix: &str, map: &serde_json::Map<String, Value>) -> Result<(), String> {
        for (key, value) in map {
            let id = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
            match value {
                Value::String(line) => {
                    self.lines.insert(id, line.clone());
                }
                Value::Array(items) => {
                    let list: Option<Vec<String>> =
                        items.iter().map(|item| item.as_str().map(str::to_string)).collect();
                    self.lists.insert(id.clone(), list.ok_or_else(|| format!("say.{id}: a list of lines only"))?);
                }
                Value::Object(inner)
                    if !inner.is_empty() && inner.keys().all(|key| CATEGORIES.contains(&key.as_str())) =>
                {
                    let forms: Option<HashMap<String, String>> = inner
                        .iter()
                        .map(|(key, form)| form.as_str().map(|form| (key.clone(), form.to_string())))
                        .collect();
                    self.plurals.insert(id.clone(), forms.ok_or_else(|| format!("say.{id}: plural forms are lines"))?);
                }
                Value::Object(inner) => self.walk(&id, inner)?,
                _ => return Err(format!("say.{id}: a line, a list or plural forms")),
            }
        }
        Ok(())
    }
}

/// One language's command pack, compiled.
#[derive(Debug)]
pub struct Pack {
    pub language: &'static str,
    pub(super) commands: HashMap<&'static str, Compiled>,
    pub(super) examples: BTreeMap<String, Vec<String>>,
    pub words: Words,
    pub model: Option<Model>,
    pub say: Say,
}

static SLOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([a-z][A-Za-z_]*)\}").expect("a valid pattern"));

/// A pattern of a pack compiled: `{slot}` a lazy named group, the whole phrase anchored.
pub(super) fn compile(pattern: &str) -> Result<Regex, String> {
    let expanded = SLOT.replace_all(pattern, "(?P<$1>.+?)");
    Regex::new(&format!("^(?:{expanded})$")).map_err(|error| format!("«{pattern}»: {error}"))
}

/// Entries joined into one expression: `^(?:a|b)( |$)` when `start`, else `(?:a|b)` anywhere.
fn joined(entries: &[String], start: bool, word_end: bool) -> Result<Option<Regex>, String> {
    if entries.is_empty() {
        return Ok(None);
    }
    let body = entries.join("|");
    let pattern = format!("{}(?:{body}){}", if start { "^" } else { "" }, if word_end { "( |$)" } else { "" });
    Regex::new(&pattern).map(Some).map_err(|error| format!("model: «{body}»: {error}"))
}

impl Pack {
    /// A pack's text read and compiled: every pattern compiles and names only the slots its command reads; an id this
    /// build does not know is skipped. The examples are checked apart (`check`).
    pub fn read(text: &str) -> Result<Pack, String> {
        let file: File = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let language = duowave_base::locale::packs::intern(&file.language.to_lowercase());
        let mut commands = HashMap::new();
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (id, patterns) in &file.commands {
            let Some(known) = table::spec(id) else {
                tracing::warn!(target: "packs", "commands pack {language}: «{id}» is no command of this build, skipped");
                continue;
            };
            let mut compiled = Compiled { patterns: Vec::new(), need: Vec::new(), not: Vec::new() };
            for pattern in patterns {
                if let Some(other) = seen.insert(pattern.clone(), id.clone()) {
                    return Err(format!("«{pattern}» says both {other} and {id}"));
                }
                let regex = compile(pattern).map_err(|error| format!("{id}: {error}"))?;
                if let Some(name) = regex.capture_names().flatten().find(|name| !known.slots.contains(name)) {
                    return Err(format!("{id}: «{pattern}» names the slot {{{name}}}, which {id} does not read"));
                }
                compiled.patterns.push(regex);
            }
            for need in file.need.get(id).into_iter().flatten() {
                compiled.need.push(Regex::new(need).map_err(|error| format!("{id}: need «{need}»: {error}"))?);
            }
            for (slot, not) in file.not.get(id).into_iter().flatten() {
                if slot != "phrase" && !known.slots.contains(&slot.as_str()) {
                    return Err(format!("{id}: not on {{{slot}}}, which {id} does not read"));
                }
                let regex = Regex::new(not).map_err(|error| format!("{id}: not «{not}»: {error}"))?;
                compiled.not.push((slot.clone(), regex));
            }
            commands.insert(known.id, compiled);
        }
        let model = match &file.model {
            Some(model) => Some(Model {
                command: joined(&model.command, true, true)?,
                wants: joined(&model.wants, true, false)?,
                action: joined(&model.action, false, false)?,
                question: joined(&model.question, true, true)?,
                hard: joined(&model.hard, true, true)?,
            }),
            None => None,
        };
        Ok(Pack {
            language,
            commands,
            examples: file.examples,
            words: Words::read(file.words),
            model,
            say: Say::read(&file.say)?,
        })
    }

    /// The ids this pack says.
    pub fn ids(&self) -> BTreeSet<&'static str> {
        self.commands.keys().copied().collect()
    }

    /// The check of a pack: every example is taken by its own command, before any other.
    pub fn check(&'static self) -> Result<(), String> {
        for (id, examples) in &self.examples {
            if table::spec(id).is_none() {
                continue;
            }
            if !self.commands.contains_key(id.as_str()) {
                return Err(format!("examples of {id}, which the pack does not say"));
            }
            for example in examples {
                let taken = super::engine::taken_by(self, id, example);
                if taken != Some(id.as_str()) {
                    let by = taken.map_or("nothing".to_string(), |other| other.to_string());
                    return Err(format!("«{example}» is an example of {id}, taken by {by}"));
                }
            }
        }
        Ok(())
    }
}
