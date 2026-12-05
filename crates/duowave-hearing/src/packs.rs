//! Language packs: the worded rest of a language that the models do not give. That is dictation's spoken commands
//! (new line, new paragraph, delete that, undo, punctuation words for a model that does not punctuate) and the filler
//! words. One file per language of the catalog (`packs/<language>.json`), built in and refreshed from the program's
//! server, signed: all packs in one file ([`Packs::parse_bundle`], [`take`]).
//!
//! A pack is a draft until a person who speaks the language has gone through it ([`Status::Checked`]); a draft works
//! too. A language without a pack, or a pack without a part, still works: the text as the model gives it, without
//! commands or filler removal. Punctuation, capitals, numbers and summaries are the models' own, in every language:
//! they are not in packs.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::Deserialize;

/// What a spoken command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    NewLine,
    NewParagraph,
    /// Deletes what was just dictated.
    DeleteLast,
    Undo,
    Period,
    Comma,
    QuestionMark,
    ExclamationMark,
}

impl Command {
    pub const ALL: [Command; 8] = [
        Command::NewLine,
        Command::NewParagraph,
        Command::DeleteLast,
        Command::Undo,
        Command::Period,
        Command::Comma,
        Command::QuestionMark,
        Command::ExclamationMark,
    ];

    /// Its id in a pack's file.
    pub fn id(self) -> &'static str {
        match self {
            Command::NewLine => "new_line",
            Command::NewParagraph => "new_paragraph",
            Command::DeleteLast => "delete_last",
            Command::Undo => "undo",
            Command::Period => "period",
            Command::Comma => "comma",
            Command::QuestionMark => "question_mark",
            Command::ExclamationMark => "exclamation_mark",
        }
    }

    fn of(id: &str) -> Option<Command> {
        Command::ALL.into_iter().find(|command| command.id() == id)
    }

    /// The mark a punctuation command puts in where the language's pack names none of its own ([`Pack::mark`]);
    /// None: an action.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            Command::Period => Some("."),
            Command::Comma => Some(","),
            Command::QuestionMark => Some("?"),
            Command::ExclamationMark => Some("!"),
            _ => None,
        }
    }
}

/// Whether a person who speaks the language has gone through the pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    Checked,
}

/// One language's pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub language: String,
    pub status: Status,
    /// The phrases of each command, the most common first (a command no phrase says is left out).
    pub commands: Vec<(Command, Vec<String>)>,
    pub fillers: Vec<String>,
    /// The marks the language writes in place of the Latin ones, by punctuation command: «။» for a Burmese full
    /// stop, «،» for an Arabic comma. A command not here puts in [`Command::mark`].
    pub marks: Vec<(Command, String)>,
    /// Command ids this core does not know (a newer pack's): left out.
    pub unknown: Vec<String>,
}

/// A pack's file. A field this core does not know (a newer pack's) is left out, so a refreshed bundle still reads in an
/// older program; the built-in files are held to these fields by their test.
#[derive(Deserialize)]
struct RawPack {
    language: String,
    status: Status,
    #[serde(default)]
    commands: HashMap<String, Vec<String>>,
    #[serde(default)]
    fillers: Vec<String>,
    #[serde(default)]
    marks: HashMap<String, String>,
}

/// Why a pack is not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("language pack {language}: {why}")]
pub struct PackError {
    pub language: String,
    pub why: String,
}

/// A phrase as packs keep it and as heard text is compared with it: lower case, the marks at the edges of each word
/// gone (an apostrophe or a hyphen inside a word stays), single spaces.
pub fn normalize(text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> =
        lower.split_whitespace().map(|word| word.trim_matches(is_mark)).filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// The punctuation recognizers write in the catalog's scripts. Only these are trimmed: a script's own combining
/// marks (a virama at the end of a Sanskrit word) are part of the word.
fn is_mark(c: char) -> bool {
    c.is_ascii_punctuation()
        || "«»„“”‘’‚‹›¡¿…–—·•。、，．！？：；「」『』（）《》〈〉【】〔〕،؛؟۔।॥။၊።፣፤፥፦፧፨៕។៖།༎჻".contains(c)
}

impl Pack {
    /// Reads a pack and checks it: its language, its phrases as [`normalize`] keeps them, no phrase under two commands,
    /// no filler that is a command's phrase.
    pub fn parse(text: &str) -> Result<Pack, PackError> {
        let raw: RawPack =
            serde_json::from_str(text).map_err(|error| PackError { language: "?".into(), why: error.to_string() })?;
        Pack::from_raw(raw)
    }

    fn from_raw(raw: RawPack) -> Result<Pack, PackError> {
        let language = raw.language;
        let fail = |why: String| PackError { language: language.clone(), why };
        if crate::language::normalize(&language).as_deref() != Some(language.as_str()) {
            return Err(fail("not a primary language tag".into()));
        }
        let mut owner: HashMap<String, Command> = HashMap::new();
        let mut commands = Vec::new();
        let mut unknown = Vec::new();
        for command in Command::ALL {
            let Some(phrases) = raw.commands.get(command.id()) else { continue };
            for phrase in phrases {
                if phrase.is_empty() || normalize(phrase) != *phrase {
                    return Err(fail(format!("{}: «{phrase}» is not kept as a phrase", command.id())));
                }
                if let Some(other) = owner.insert(phrase.clone(), command) {
                    return Err(fail(format!("«{phrase}» under {} and {}", other.id(), command.id())));
                }
            }
            if !phrases.is_empty() {
                commands.push((command, phrases.clone()));
            }
        }
        for id in raw.commands.keys() {
            if Command::of(id).is_none() {
                unknown.push(id.clone());
            }
        }
        unknown.sort();
        for filler in &raw.fillers {
            if filler.is_empty() || normalize(filler) != *filler {
                return Err(fail(format!("the filler «{filler}» is not kept as a phrase")));
            }
            if owner.contains_key(filler) {
                return Err(fail(format!("the filler «{filler}» is a command's phrase")));
            }
        }
        let mut marks = Vec::new();
        for (id, mark) in &raw.marks {
            match Command::of(id) {
                Some(command) if command.mark().is_some() => {
                    if mark.is_empty() || mark.chars().count() > 2 || mark.chars().any(char::is_whitespace) {
                        return Err(fail(format!("marks: «{mark}» for {id} is not a mark")));
                    }
                    marks.push((command, mark.clone()));
                }
                Some(_) => return Err(fail(format!("marks: {id} puts in no mark"))),
                None => unknown.push(id.clone()),
            }
        }
        marks.sort_by_key(|(command, _)| Command::ALL.iter().position(|known| known == command));
        unknown.sort();
        unknown.dedup();
        Ok(Pack { language, status: raw.status, commands, fillers: raw.fillers, marks, unknown })
    }

    /// The mark a punctuation command puts in, in this language; None: an action.
    pub fn mark(&self, command: Command) -> Option<&str> {
        self.marks.iter().find(|(said, _)| *said == command).map(|(_, mark)| mark.as_str()).or(command.mark())
    }

    /// The command a heard phrase says, as a whole; None: it is text.
    pub fn command(&self, heard: &str) -> Option<Command> {
        let heard = normalize(heard);
        self.commands.iter().find(|(_, phrases)| phrases.contains(&heard)).map(|(command, _)| *command)
    }

    /// Whether a heard word is a filler.
    pub fn is_filler(&self, word: &str) -> bool {
        let word = normalize(word);
        !word.is_empty() && self.fillers.contains(&word)
    }
}

/// The packs in use: one per language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packs {
    /// The built-in packs' is [`BUILT_IN_VERSION`]; a refreshed bundle's grows past it.
    pub version: u64,
    by_language: HashMap<String, Arc<Pack>>,
}

/// The built-in packs' version, the date of their last change (`YYYYMMDD`). A bundle from the server is taken only
/// when its version is greater: a change to a pack here moves this date too, and the bundle published from it says
/// the same date (scripts/packs/bundle.mjs).
pub const BUILT_IN_VERSION: u64 = 20261204;

#[derive(Deserialize)]
struct RawBundle {
    version: u64,
    packs: HashMap<String, serde_json::Value>,
}

impl Packs {
    /// The packs built into the core.
    pub fn built_in() -> Packs {
        let by_language = BUILT_IN
            .iter()
            .map(|(language, text)| {
                let pack =
                    Pack::parse(text).unwrap_or_else(|error| panic!("the built-in packs read (their test): {error}"));
                assert_eq!(pack.language, *language, "a pack under another language's name");
                (language.to_string(), Arc::new(pack))
            })
            .collect();
        Packs { version: BUILT_IN_VERSION, by_language }
    }

    /// A bundle from the program's server (`{"version": …, "packs": {"en": {…}, …}}`): every pack in it must read, or
    /// none is taken. A language it does not have keeps the built-in pack.
    pub fn parse_bundle(text: &str) -> Result<Packs, PackError> {
        let raw: RawBundle =
            serde_json::from_str(text).map_err(|error| PackError { language: "*".into(), why: error.to_string() })?;
        let mut by_language = Packs::built_in().by_language;
        for (language, value) in raw.packs {
            let pack: RawPack = serde_json::from_value(value)
                .map_err(|error| PackError { language: language.clone(), why: error.to_string() })?;
            let pack = Pack::from_raw(pack)?;
            if pack.language != language {
                return Err(PackError { language, why: format!("holds the pack of {}", pack.language) });
            }
            by_language.insert(language, Arc::new(pack));
        }
        Ok(Packs { version: raw.version, by_language })
    }

    /// The language's pack; None: the language has none (its text works as the model gives it).
    pub fn get(&self, language: &str) -> Option<Arc<Pack>> {
        self.by_language.get(language).cloned()
    }

    /// The languages that have a pack.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.by_language.keys().map(String::as_str)
    }
}

static CURRENT: RwLock<Option<Arc<Packs>>> = RwLock::new(None);

/// The packs in use: the built-in ones until a newer bundle is taken.
pub fn current() -> Arc<Packs> {
    if let Some(packs) = CURRENT.read().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
        return packs.clone();
    }
    let mut slot = CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    slot.get_or_insert_with(|| Arc::new(Packs::built_in())).clone()
}

/// The language's pack in use.
pub fn for_language(language: &str) -> Option<Arc<Pack>> {
    current().get(language)
}

/// Takes a bundle in place of the packs in use when it is newer; whether it did.
pub fn take(packs: Packs) -> bool {
    let mut slot = CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    let in_use = slot.get_or_insert_with(|| Arc::new(Packs::built_in())).version;
    if packs.version <= in_use {
        return false;
    }
    tracing::info!(target: "speech", "language packs: {} in place of {in_use}", packs.version);
    *slot = Some(Arc::new(packs));
    true
}

/// The packs built into the core: every language of the catalog.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("af", include_str!("../packs/af.json")),
    ("am", include_str!("../packs/am.json")),
    ("ar", include_str!("../packs/ar.json")),
    ("as", include_str!("../packs/as.json")),
    ("az", include_str!("../packs/az.json")),
    ("ba", include_str!("../packs/ba.json")),
    ("be", include_str!("../packs/be.json")),
    ("bg", include_str!("../packs/bg.json")),
    ("bn", include_str!("../packs/bn.json")),
    ("bo", include_str!("../packs/bo.json")),
    ("br", include_str!("../packs/br.json")),
    ("bs", include_str!("../packs/bs.json")),
    ("ca", include_str!("../packs/ca.json")),
    ("cs", include_str!("../packs/cs.json")),
    ("cy", include_str!("../packs/cy.json")),
    ("da", include_str!("../packs/da.json")),
    ("de", include_str!("../packs/de.json")),
    ("el", include_str!("../packs/el.json")),
    ("en", include_str!("../packs/en.json")),
    ("es", include_str!("../packs/es.json")),
    ("et", include_str!("../packs/et.json")),
    ("eu", include_str!("../packs/eu.json")),
    ("fa", include_str!("../packs/fa.json")),
    ("fi", include_str!("../packs/fi.json")),
    ("fo", include_str!("../packs/fo.json")),
    ("fr", include_str!("../packs/fr.json")),
    ("gl", include_str!("../packs/gl.json")),
    ("gu", include_str!("../packs/gu.json")),
    ("ha", include_str!("../packs/ha.json")),
    ("haw", include_str!("../packs/haw.json")),
    ("he", include_str!("../packs/he.json")),
    ("hi", include_str!("../packs/hi.json")),
    ("hr", include_str!("../packs/hr.json")),
    ("ht", include_str!("../packs/ht.json")),
    ("hu", include_str!("../packs/hu.json")),
    ("hy", include_str!("../packs/hy.json")),
    ("id", include_str!("../packs/id.json")),
    ("is", include_str!("../packs/is.json")),
    ("it", include_str!("../packs/it.json")),
    ("ja", include_str!("../packs/ja.json")),
    ("jv", include_str!("../packs/jv.json")),
    ("ka", include_str!("../packs/ka.json")),
    ("kk", include_str!("../packs/kk.json")),
    ("km", include_str!("../packs/km.json")),
    ("kn", include_str!("../packs/kn.json")),
    ("ko", include_str!("../packs/ko.json")),
    ("la", include_str!("../packs/la.json")),
    ("lb", include_str!("../packs/lb.json")),
    ("ln", include_str!("../packs/ln.json")),
    ("lo", include_str!("../packs/lo.json")),
    ("lt", include_str!("../packs/lt.json")),
    ("lv", include_str!("../packs/lv.json")),
    ("mg", include_str!("../packs/mg.json")),
    ("mi", include_str!("../packs/mi.json")),
    ("mk", include_str!("../packs/mk.json")),
    ("ml", include_str!("../packs/ml.json")),
    ("mn", include_str!("../packs/mn.json")),
    ("mr", include_str!("../packs/mr.json")),
    ("ms", include_str!("../packs/ms.json")),
    ("mt", include_str!("../packs/mt.json")),
    ("my", include_str!("../packs/my.json")),
    ("ne", include_str!("../packs/ne.json")),
    ("nl", include_str!("../packs/nl.json")),
    ("nn", include_str!("../packs/nn.json")),
    ("no", include_str!("../packs/no.json")),
    ("oc", include_str!("../packs/oc.json")),
    ("pa", include_str!("../packs/pa.json")),
    ("pl", include_str!("../packs/pl.json")),
    ("ps", include_str!("../packs/ps.json")),
    ("pt", include_str!("../packs/pt.json")),
    ("ro", include_str!("../packs/ro.json")),
    ("ru", include_str!("../packs/ru.json")),
    ("sa", include_str!("../packs/sa.json")),
    ("sd", include_str!("../packs/sd.json")),
    ("si", include_str!("../packs/si.json")),
    ("sk", include_str!("../packs/sk.json")),
    ("sl", include_str!("../packs/sl.json")),
    ("sn", include_str!("../packs/sn.json")),
    ("so", include_str!("../packs/so.json")),
    ("sq", include_str!("../packs/sq.json")),
    ("sr", include_str!("../packs/sr.json")),
    ("su", include_str!("../packs/su.json")),
    ("sv", include_str!("../packs/sv.json")),
    ("sw", include_str!("../packs/sw.json")),
    ("ta", include_str!("../packs/ta.json")),
    ("te", include_str!("../packs/te.json")),
    ("tg", include_str!("../packs/tg.json")),
    ("th", include_str!("../packs/th.json")),
    ("tk", include_str!("../packs/tk.json")),
    ("tl", include_str!("../packs/tl.json")),
    ("tr", include_str!("../packs/tr.json")),
    ("tt", include_str!("../packs/tt.json")),
    ("uk", include_str!("../packs/uk.json")),
    ("ur", include_str!("../packs/ur.json")),
    ("uz", include_str!("../packs/uz.json")),
    ("vi", include_str!("../packs/vi.json")),
    ("yi", include_str!("../packs/yi.json")),
    ("yo", include_str!("../packs/yo.json")),
    ("zh", include_str!("../packs/zh.json")),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pack reads, every language of the catalog has one, every file in packs/ is built in, and only known
    /// command ids are used (docs/plans/hearing-core-and-apps.md, «A test over all packs»).
    #[test]
    fn every_catalog_language_has_a_pack_that_reads_and_uses_only_known_commands() {
        let packs = Packs::built_in();
        let catalog = crate::local::catalog::Catalog::built_in();
        let mut missing: Vec<&str> = catalog.languages().filter(|language| packs.get(language).is_none()).collect();
        missing.sort_unstable();
        assert!(missing.is_empty(), "no pack: {missing:?}");
        for (language, text) in BUILT_IN {
            let pack = packs.get(language).unwrap();
            assert!(pack.unknown.is_empty(), "{language}: unknown commands {:?}", pack.unknown);
            let file: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).unwrap();
            let fields: Vec<&str> = file.keys().map(String::as_str).collect();
            assert!(
                fields.iter().all(|field| ["language", "status", "commands", "fillers", "marks"].contains(field)),
                "{language}: fields {fields:?}"
            );
        }
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packs");
        let mut files: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
            .collect();
        files.sort();
        let mut built: Vec<String> = BUILT_IN.iter().map(|(language, _)| language.to_string()).collect();
        built.sort();
        assert_eq!(files, built, "packs/ and the built-in list differ");
    }

    #[test]
    fn russian_and_english_say_every_command() {
        for language in ["ru", "en"] {
            let pack = for_language(language).unwrap();
            for command in Command::ALL {
                assert!(pack.commands.iter().any(|(said, _)| *said == command), "{language}: {}", command.id());
            }
        }
    }

    #[test]
    fn a_heard_phrase_is_a_command_as_a_whole_whatever_its_case_and_marks() {
        let en = for_language("en").unwrap();
        assert_eq!(en.command("New line."), Some(Command::NewLine));
        assert_eq!(en.command("  scratch   that! "), Some(Command::DeleteLast));
        assert_eq!(en.command("a new line here"), None);
        assert!(en.is_filler("Um,"));
        assert!(!en.is_filler("umbrella"));
        let ru = for_language("ru").unwrap();
        assert_eq!(ru.command("Новая строка."), Some(Command::NewLine));
        assert_eq!(ru.command("запятая"), Some(Command::Comma));
        assert_eq!(Command::Comma.mark(), Some(","));
        assert_eq!(Command::Undo.mark(), None);
        assert_eq!(normalize("«Точка»"), "точка");
        assert_eq!(normalize("point d'exclamation"), "point d'exclamation");
    }

    #[test]
    fn a_pack_with_a_phrase_under_two_commands_or_a_filler_that_commands_is_refused() {
        let twice = r#"{"language": "en", "status": "draft", "commands": {"undo": ["undo"], "delete_last": ["undo"]}}"#;
        assert!(Pack::parse(twice).is_err());
        let filler = r#"{"language": "en", "status": "draft", "commands": {"comma": ["comma"]}, "fillers": ["comma"]}"#;
        assert!(Pack::parse(filler).is_err());
        let upper = r#"{"language": "en", "status": "draft", "commands": {"comma": ["Comma"]}}"#;
        assert!(Pack::parse(upper).is_err());
        let newer = r#"{"language": "en", "status": "checked", "commands": {"select_all": ["select all"]}}"#;
        assert_eq!(Pack::parse(newer).unwrap().unknown, vec!["select_all".to_string()]);
        let no_tag = r#"{"language": "English", "status": "draft"}"#;
        assert!(Pack::parse(no_tag).is_err());
        let newer_field = r#"{"language": "en", "status": "draft", "replacements": {"teh": "the"}}"#;
        assert!(Pack::parse(newer_field).is_ok(), "a field of a newer pack is left out");
    }

    #[test]
    fn a_language_with_marks_of_its_own_puts_them_in() {
        let my = r#"{"language": "my", "status": "draft", "commands": {"period": ["ပုဒ်မ"]}, "marks": {"period": "။"}}"#;
        let pack = Pack::parse(my).unwrap();
        assert_eq!(pack.mark(Command::Period), Some("။"));
        assert_eq!(pack.mark(Command::Comma), Some(","), "a mark not named is the Latin one");
        assert_eq!(pack.mark(Command::NewLine), None);
        let action = r#"{"language": "my", "status": "draft", "marks": {"new_line": "¶"}}"#;
        assert!(Pack::parse(action).is_err(), "an action puts in no mark");
        let long = r#"{"language": "my", "status": "draft", "marks": {"period": "full stop"}}"#;
        assert!(Pack::parse(long).is_err());
        for language in ["hi", "ur", "zh", "ja", "my", "am"] {
            let pack = for_language(language).unwrap();
            assert_ne!(pack.mark(Command::Period), Some("."), "{language} writes its own full stop");
        }
        assert_eq!(for_language("ar").unwrap().mark(Command::Comma), Some("،"));
    }

    #[test]
    fn a_bundle_replaces_the_packs_it_has_and_keeps_the_rest_and_a_bad_one_is_refused_whole() {
        let bundle = Packs::parse_bundle(
            r#"{"version": 20991231, "packs": {"en": {"language": "en", "status": "checked",
                "commands": {"undo": ["undo it"]}, "fillers": []}}}"#,
        )
        .unwrap();
        assert_eq!(bundle.get("en").unwrap().command("undo it"), Some(Command::Undo));
        assert_eq!(bundle.get("ru").unwrap().command("точка"), Some(Command::Period), "the built-in Russian stays");
        let bad = r#"{"version": 20991231, "packs": {"en": {"language": "de", "status": "draft"}}}"#;
        assert!(Packs::parse_bundle(bad).is_err());
        let older = Packs { version: BUILT_IN_VERSION - 1, ..Packs::built_in() };
        assert!(!take(older));
    }
}
