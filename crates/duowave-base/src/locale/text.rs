//! The gateway's own words in the language of whoever reads them (docs/plans/i18n.md, «Тексты шлюза»;
//! docs/plans/panel-languages.md, stage 0).
//!
//! A text is named by a key in the code and written once per language:
//!
//! ```ignore
//! ApiError::bad_request(tr!(services::no_text))
//! ApiError::bad_request(tr!(services::phrase_is_longer_than, max = MAX_PHRASE))
//! ```
//!
//! `gateway/locales/ru/<area>.json` holds the Russian (the source) by key, `en/<area>.json` the English, every other
//! language comes as a language pack; the same `{names}` in all. build.rs writes a constant for every Russian key
//! (`locale::keys`), so a key that does not exist does not build. The language is the request's (`Accept-Language`),
//! else the household's; a language without the text — English; a request with no language on a gateway with no
//! household language (a script without the header) — Russian.
//!
//! Russian words that live in the code's tables (`translate(spec.about)`, `translate_str`) are not keyed: their
//! translations are by the Russian text, in `<code>/tables.json`. A Russian text that has a key is found by it too, so
//! `tr!("Русский текст")` written the old way still reads until `scripts/i18n/keys-from-texts.mjs` moves it.
//!
//! A new text: its key in the code, its Russian in `ru/<area>.json`, its English in `en/<area>.json`.
//!
//! A sentence about this computer reads by its own system (docs/plans/hub-and-devices.md, «Words»): a key may have a
//! sibling `<key>__mac`, «на этом Маке» beside «на этом компьютере», and a gateway on a Mac takes it. The code calls
//! the key alone. A language without the sibling keeps its common words, never another language's Mac ones.
//!
//! Every other language is a pack of kind `texts` from our server (docs/plans/panel-languages.md, stage 1), held as the
//! speech packs are: `{language, version, format, status, texts: {"area.key": "…"}, tables: {"Русский": "…"}}`. A line
//! of a key this build does not have, or whose `{names}` are not the Russian's, is left out: English shows there.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

/// A key of the gateway's words: `area.key` and its Russian. build.rs writes one constant per key of
/// `gateway/locales/ru`, so the Russian costs no catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub id: &'static str,
    pub source: &'static str,
    /// The Russian on a Mac, the key's sibling, where it has one.
    pub mac: Option<&'static str>,
}

/// The end of a sibling's name: `<key>__mac` (build.rs knows it too).
const ON_A_MAC: &str = "__mac";

/// One language's words: by key, those that read otherwise on a Mac by the same key, and the tables' by their Russian.
#[derive(Default)]
struct Catalog {
    by_key: HashMap<String, String>,
    on_a_mac: HashMap<String, String>,
    by_text: HashMap<String, String>,
}

impl Catalog {
    /// `area.key` and its text; a sibling goes beside its key.
    fn take(&mut self, id: String, text: String) {
        match id.strip_suffix(ON_A_MAC) {
            Some(common) => self.on_a_mac.insert(common.to_string(), text),
            None => self.by_key.insert(id, text),
        };
    }

    fn text(&self, id: &str, mac: bool) -> Option<&str> {
        let own = if mac { self.on_a_mac.get(id) } else { None };
        own.or_else(|| self.by_key.get(id)).map(String::as_str)
    }
}

static MAC: AtomicBool = AtomicBool::new(false);

/// The words speak of a Mac from now on: the program says so at its start (main.rs), before it says anything. A test
/// says nothing, so its words are the same on every system.
pub fn speak_of_a_mac(mac: bool) {
    MAC.store(mac, Ordering::Relaxed);
}

static HOUSEHOLD: RwLock<Option<String>> = RwLock::new(None);

/// The household's language as the texts read it: told at the start and on every change (`locale::routes`).
pub fn remember_household(language: Option<String>) {
    *HOUSEHOLD.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = language;
}

/// The household's language as last told; none set — none.
pub fn household_now() -> Option<String> {
    HOUSEHOLD.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// The built-in catalogs but the Russian, parsed once, when a text is first read in another language.
fn catalogs() -> &'static HashMap<&'static str, Catalog> {
    static PARSED: OnceLock<HashMap<&'static str, Catalog>> = OnceLock::new();
    PARSED.get_or_init(|| {
        let mut all: HashMap<&'static str, Catalog> = HashMap::new();
        for (code, area, file) in super::keys::BUILT_IN {
            let texts = match serde_json::from_str::<HashMap<String, String>>(file) {
                Ok(texts) => texts,
                Err(error) => {
                    tracing::error!(target: "locale", "the {code} catalog {area} does not read: {error}");
                    continue;
                }
            };
            let catalog = all.entry(code).or_default();
            if *area == "tables" {
                catalog.by_text.extend(texts);
            } else {
                texts.into_iter().for_each(|(key, text)| catalog.take(format!("{area}.{key}"), text));
            }
        }
        all
    })
}

/// A Russian text → its key, for the texts that have one; a text said on a Mac is found too.
fn keys_of_sources() -> &'static HashMap<&'static str, &'static str> {
    static KEYS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let on_a_mac = super::keys::ALL.iter().filter_map(|key| key.mac.map(|text| (text, key.id)));
        on_a_mac.chain(super::keys::ALL.iter().map(|key| (key.source, key.id))).collect()
    })
}

/// The highest `texts` pack format this build reads.
pub const FORMAT: u32 = 1;

/// The `texts` kind's reader, in the process's packs; the gateway registers it at the start.
pub fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        super::packs::register(super::packs::Spec {
            kind: super::packs::Kind::Texts,
            format: FORMAT,
            parse: parse_pack,
            check: None,
            built_in: &[],
        })
    });
}

#[derive(serde::Deserialize)]
struct PackFile {
    #[serde(default)]
    texts: HashMap<String, String>,
    #[serde(default)]
    tables: HashMap<String, String>,
}

/// A `texts` pack: the lines of known keys with the Russian's `{names}`, and the tables' lines with their source's.
fn parse_pack(text: &str) -> Result<super::packs::Parsed, String> {
    let file: PackFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let sources = sources_of_keys();
    let fits = |source: &str, line: &str| names_of(source) == names_of(line);
    let mut catalog = Catalog::default();
    for (id, line) in file.texts {
        let key = id.strip_suffix(ON_A_MAC).unwrap_or(&id);
        if sources.get(key).is_some_and(|source| fits(source, &line)) {
            catalog.take(id, line);
        }
    }
    catalog.by_text = file.tables.into_iter().filter(|(source, line)| fits(source, line)).collect();
    Ok(super::packs::leak(catalog))
}

/// The `{names}` of a text.
fn names_of(text: &str) -> Vec<&str> {
    let mut names: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && name.chars().all(|char| char.is_ascii_alphanumeric() || char == '_'))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// A key → its Russian.
fn sources_of_keys() -> &'static HashMap<&'static str, &'static str> {
    static SOURCES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    SOURCES.get_or_init(|| super::keys::ALL.iter().map(|key| (key.id, key.source)).collect())
}

/// A language's words: built in (en), else its `texts` pack in use.
fn catalog_of(code: &str) -> Option<&'static Catalog> {
    catalogs().get(code).or_else(|| super::packs::current_static::<Catalog>(super::packs::Kind::Texts, code))
}

/// The language the gateway's words go out in now: the request's, else the household's; none known — the source.
pub fn language_now() -> Option<String> {
    super::of_request().or_else(household_now)
}

/// A key's text in `language`: its own, else the English, else the Russian.
pub fn text_of(key: Key, language: Option<&str>) -> &'static str {
    text_on(key, language, MAC.load(Ordering::Relaxed))
}

fn text_on(key: Key, language: Option<&str>, mac: bool) -> &'static str {
    let source = key.mac.filter(|_| mac).unwrap_or(key.source);
    let Some(language) = language.filter(|code| *code != super::SOURCE) else { return source };
    [language, super::FALLBACK]
        .iter()
        .find_map(|code| catalog_of(code).and_then(|catalog| catalog.text(key.id, mac)))
        .unwrap_or(source)
}

/// What `tr!(area::key)` does: the key's text in the language of now, its `{names}` filled.
pub fn translate_key(key: Key, params: &[(&str, String)]) -> String {
    fill(text_of(key, language_now().as_deref()), params)
}

/// A Russian text in `language`: a table's word by its text, a keyed text through its key; else English; else itself.
fn by_source(source: &str, language: &str) -> Option<&'static str> {
    let key = keys_of_sources().get(source);
    let mac = MAC.load(Ordering::Relaxed);
    [language, super::FALLBACK].iter().find_map(|code| {
        let catalog = catalog_of(code)?;
        catalog.by_text.get(source).map(String::as_str).or_else(|| key.and_then(|key| catalog.text(key, mac)))
    })
}

/// The text in `language`: the source for Russian, its translation, else the English one, else the source.
pub fn translated(source: &'static str, language: Option<&str>) -> &'static str {
    let Some(language) = language.filter(|code| *code != super::SOURCE) else { return source };
    by_source(source, language).unwrap_or(source)
}

/// A text that is not a literal (a field of a table): its translation in the language of now, else itself. Nothing is
/// kept: a text the catalogs do not know costs one lookup.
pub fn translate_str(text: &str) -> String {
    let Some(language) = language_now().filter(|code| code != super::SOURCE) else { return text.to_string() };
    by_source(text, &language).map_or_else(|| text.to_string(), str::to_string)
}

/// `{name}` in `text` given its value.
pub fn fill(text: &str, params: &[(&str, String)]) -> String {
    let mut out = text.to_string();
    for (name, value) in params {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// A Russian text of a table in the language of now, its `{names}` filled (and `tr!("…")` written the old way).
pub fn translate(source: &'static str, params: &[(&str, String)]) -> String {
    fill(translated(source, language_now().as_deref()), params)
}

/// The gateway's words in the reader's language: `tr!(services::phrase_is_longer_than, max = MAX_PHRASE)`.
#[macro_export]
macro_rules! tr {
    ($area:ident :: $key:ident $(,)?) => {
        $crate::locale::text::translate_key($crate::locale::keys::$area::$key, &[])
    };
    ($area:ident :: $key:ident, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::locale::text::translate_key(
            $crate::locale::keys::$area::$key,
            &[$((stringify!($name), ($value).to_string())),+],
        )
    };
    ($text:literal $(,)?) => {
        $crate::locale::text::translate($text, &[])
    };
    ($text:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::locale::text::translate($text, &[$((stringify!($name), ($value).to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn names(text: &str) -> BTreeSet<String> {
        regex::Regex::new(r"\{(\w+)\}").unwrap().captures_iter(text).map(|c| c[1].to_string()).collect()
    }

    /// Every Rust file of the workspace's crates and the gateway, but this one.
    fn sources() -> Vec<(std::path::PathBuf, String)> {
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut stack = vec![workspace.join("gateway/src")];
        stack.extend(
            std::fs::read_dir(workspace.join("crates")).unwrap().flatten().map(|entry| entry.path().join("src")),
        );
        let mut out = Vec::new();
        while let Some(path) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&path) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("locale/text.rs") {
                    let code = std::fs::read_to_string(&path).unwrap();
                    out.push((path, code));
                }
            }
        }
        out
    }

    /// The arguments of the call whose `(` is at `open`: split at its top-level commas, strings and brackets skipped.
    fn arguments(code: &str, open: usize) -> Vec<String> {
        let (mut depth, mut out, mut current, mut in_string, mut escaped) =
            (0usize, Vec::new(), String::new(), false, false);
        for char in code[open + 1..].chars() {
            if in_string {
                current.push(char);
                if escaped {
                    escaped = false;
                } else if char == '\\' {
                    escaped = true;
                } else if char == '"' {
                    in_string = false;
                }
                continue;
            }
            match char {
                '"' => {
                    in_string = true;
                    current.push(char);
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    current.push(char);
                }
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => {
                    depth -= 1;
                    current.push(char);
                }
                ',' if depth == 0 => out.push(std::mem::take(&mut current)),
                _ => current.push(char),
            }
        }
        out.push(current);
        out.into_iter().map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect()
    }

    /// Every sibling for a Mac says what its key says, in both built-in languages: only the computer's word differs
    /// («на этом компьютере», «на этом Маке»), so a key changed without its sibling is seen here.
    #[test]
    fn a_mac_s_words_differ_from_the_common_ones_in_the_computer_s_word_alone() {
        let word = |text: &str, computer: &str, mac: &str| {
            let whole = |name: &str| regex::Regex::new(&format!(r"(?i)\b{name}(а|у|ом|е|’s|'s)?\b")).unwrap();
            let common = whole(computer).replace_all(text, "#$1").to_string();
            whole(mac).replace_all(&common, "#$1").to_string()
        };
        let mut faults = Vec::new();
        for key in super::super::keys::ALL.iter() {
            let Some(mac) = key.mac else {
                if catalogs()["en"].on_a_mac.contains_key(key.id) {
                    faults.push(format!("{}: a Mac's English without its Russian", key.id));
                }
                continue;
            };
            if word(key.source, "компьютер", "Мак") != word(mac, "компьютер", "Мак") || key.source == mac
            {
                faults.push(format!("{}: {} → {mac}", key.id, key.source));
            }
            match (catalogs()["en"].by_key.get(key.id), catalogs()["en"].on_a_mac.get(key.id)) {
                (Some(common), Some(mac)) if word(common, "computer", "Mac") == word(mac, "computer", "Mac") => {}
                (common, mac) => faults.push(format!("{}: {common:?} → {mac:?}", key.id)),
            }
        }
        assert!(faults.is_empty(), "the words of a Mac:\n{}", faults.join("\n"));
    }

    /// «Этот Мак» on a Mac alone, and a language that has no such words keeps its own, not the English ones.
    #[test]
    fn a_key_reads_by_the_system_it_runs_on() {
        let key = super::super::keys::services::this_computer_has;
        assert!(
            text_on(key, None, false).contains("этом компьютере") && text_on(key, None, true).contains("этом Маке")
        );
        assert!(
            text_on(key, Some("en"), true).contains("This Mac") && !text_on(key, Some("en"), false).contains("Mac")
        );
        let mut other = Catalog::default();
        other.take("services.this_computer_has".into(), "Nichts auf diesem Computer.".into());
        assert_eq!(other.text("services.this_computer_has", true), Some("Nichts auf diesem Computer."));
        other.take("services.this_computer_has__mac".into(), "Nichts auf diesem Mac.".into());
        assert_eq!(other.text("services.this_computer_has", true), Some("Nichts auf diesem Mac."));
        assert_eq!(other.text("services.this_computer_has", false), Some("Nichts auf diesem Computer."));
    }

    /// A key written twice in a file keeps only its last text, and the first one's caller says the other's words.
    #[test]
    fn no_key_is_written_twice_in_a_file() {
        let key = regex::Regex::new(r#"(?m)^  ("(?:[^"\\]|\\.)*"):"#).unwrap();
        let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gateway/locales");
        let mut faults = Vec::new();
        for language in std::fs::read_dir(locales).unwrap().flatten().filter(|entry| entry.path().is_dir()) {
            for file in std::fs::read_dir(language.path()).unwrap().flatten() {
                let text = std::fs::read_to_string(file.path()).unwrap();
                let mut seen = BTreeSet::new();
                for found in key.captures_iter(&text).filter(|found| !seen.insert(found[1].to_string())) {
                    faults.push(format!("{}: {}", file.path().display(), &found[1]));
                }
            }
        }
        assert!(faults.is_empty(), "written twice:\n{}", faults.join("\n"));
    }

    /// Every key has its English, with the same `{names}`; the tables' lines are keyed by a Russian text.
    #[test]
    fn every_key_has_its_english_with_the_same_names() {
        let english = &catalogs()["en"];
        let russian: HashMap<&str, &str> = super::super::keys::ALL.iter().map(|key| (key.id, key.source)).collect();
        let mut faults = Vec::new();
        for (key, text) in &russian {
            match english.by_key.get(*key) {
                None => faults.push(format!("{key}: no English")),
                Some(line) if names(line) != names(text) => {
                    faults.push(format!("{key}: names differ: {text} → {line}"))
                }
                Some(_) => {}
            }
        }
        for key in
            english.by_key.keys().chain(english.on_a_mac.keys()).filter(|key| !russian.contains_key(key.as_str()))
        {
            faults.push(format!("{key}: English without Russian"));
        }
        for (source, line) in &english.by_text {
            if names(line) != names(source) {
                faults.push(format!("tables: names differ: {source} → {line}"));
            }
        }
        faults.sort();
        assert!(faults.is_empty(), "the catalogs:\n{}", faults.join("\n"));
    }

    /// Texts that show braces as they are (a manifest's syntax): their `{…}` not given are not names.
    const LITERAL_BRACES: &[&str] = &[
        "plugins.at_at_time",
        "plugins.model3d_name_glb",
        "plugins.write_text_or",
        "plugins.at_schedules_object",
        "plugins.at_cards_object",
    ];

    /// Every `tr!` names a key and passes exactly its `{names}`; none is written the old way.
    #[test]
    fn every_call_passes_its_key_names() {
        let call = regex::Regex::new(r"(?:^|[^A-Za-z0-9_])tr!\(").unwrap();
        let mut faults = Vec::new();
        for (path, code) in sources() {
            for found in call.find_iter(&code) {
                let line_start = code[..found.start()].rfind('\n').map_or(0, |at| at + 1);
                if code[line_start..found.start()].trim_start().starts_with("//") {
                    continue;
                }
                let open = found.end() - 1;
                let parts = arguments(&code, open);
                let Some(first) = parts.first() else { continue };
                let where_ = format!("{}:{}", path.display(), code[..open].lines().count());
                if first.starts_with('"') {
                    faults.push(format!("{where_}: tr!(\"…\") the old way: run node scripts/i18n/keys-from-texts.mjs"));
                    continue;
                }
                let Some((area, key)) = first.split_once("::") else { continue };
                let key = format!("{}.{}", area.trim(), key.trim());
                let given: BTreeSet<String> = parts[1..]
                    .iter()
                    .filter_map(|part| part.split_once('='))
                    .map(|(name, _)| name.trim().to_string())
                    .collect();
                let Some(text) = super::super::keys::ALL.iter().find(|known| known.id == key).map(|known| known.source)
                else {
                    continue;
                };
                let missing: BTreeSet<_> = names(text).difference(&given).cloned().collect();
                if !given.is_subset(&names(text)) || (!missing.is_empty() && !LITERAL_BRACES.contains(&key.as_str())) {
                    faults.push(format!("{where_}: {key} takes {:?}, the call gives {given:?}", names(text)));
                }
            }
        }
        assert!(faults.is_empty(), "the calls:\n{}", faults.join("\n"));
    }

    #[test]
    fn russian_is_the_source_other_languages_fall_back_to_english() {
        assert_eq!(translated("нет такого текста", Some("en")), "нет такого текста");
        assert_eq!(translated("нет такого текста", None), "нет такого текста");
        assert_eq!(
            fill("Не больше {n} — {what}.", &[("n", "3".into()), ("what", "фраз".into())]),
            "Не больше 3 — фраз."
        );
        let key = super::super::keys::works::reads_secret;
        assert_eq!(text_of(key, None), "Читает секрет");
        assert_eq!(text_of(key, Some("en")), "Reads a secret");
        assert_eq!(text_of(key, Some("xx")), "Reads a secret", "a language without the text: English");
        assert_eq!(translated("Читает секрет", Some("en")), "Reads a secret", "the old way finds the key");
    }

    /// A `texts` pack: a known key with the Russian's names is taken, an unknown key or other names are left out.
    #[test]
    fn a_texts_pack_takes_only_known_keys_with_their_names() {
        let pack = r#"{"language": "de", "version": 1, "format": 1, "status": "draft",
            "texts": {"works.reads_secret": "Liest ein Geheimnis", "works.no_such_key": "x",
                      "services.phrase_is_longer_than": "Länger als {mehr} Zeichen."},
            "tables": {"Читает секрет": "Liest"}}"#;
        let parsed = parse_pack(pack).expect("a pack");
        let catalog = parsed.downcast_ref::<&'static Catalog>().expect("a catalog");
        assert_eq!(catalog.by_key.get("works.reads_secret").map(String::as_str), Some("Liest ein Geheimnis"));
        assert!(!catalog.by_key.contains_key("works.no_such_key"));
        assert!(!catalog.by_key.contains_key("services.phrase_is_longer_than"), "{{mehr}} is not {{max}}");
        assert_eq!(catalog.by_text.len(), 1);
    }
}
