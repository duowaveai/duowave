//! The recognition models a program runs on the computer itself, and each language's first and better model: data,
//! not code (`catalog/models.json`). The models are GigaAM v4 and v3, Parakeet TDT v3 and Whisper as GGUF for
//! transcribe.cpp: the files Handy publishes (`handy-computer/*-gguf` on Hugging Face) at pinned revisions, each with
//! its size and SHA-256, in the quantization Handy picks (Q8_0). They are keyed by the names asr-server and DuoWave's
//! panel already use (`v4_rnnt`, `v3_e2e_rnnt`, `parakeet-0.6b-v3`, …), so a choice made for the Python server means
//! the same model here. GigaAM v4 CTC, GigaAM's older generations and the multilingual GigaAM have no GGUF here: they
//! stay with a recognition server.
//!
//! The catalog in use is the built-in one until a newer one comes, signed by the program's keys ([`take`]): from the
//! program's server, or from the copy kept since ([`crate::signed`]). A new model or language needs no code, only a
//! line in the file.
//!
//! Each model lists the languages it knows (BCP 47 primary tags: `crate::language::normalize`); the list is in the
//! order we advise the models. A language's first model ([`first_for`]) is fetched at once on a fresh computer; its
//! better model ([`default_for`]) is offered, never fetched by itself. A program's edition may name others
//! ([`crate::edition`]). [`pick`] chooses what serves among the models that are here.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, RwLock};

use serde::Deserialize;

/// The catalog built into the core: what a program starts with, and its fallback.
pub const BUILT_IN: &str = include_str!("../../catalog/models.json");

/// The transcribe.cpp line the core runs (Cargo.toml): a model whose file needs a newer one is left out.
pub const ENGINE: (u32, u32) = (0, 6);

/// One model file: where it comes from and how to know it arrived whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GgufModel {
    /// Our name for it: the catalog's `model` (DuoWave's showcase.json) and asr-server's.
    pub model: &'static str,
    /// Hugging Face repository and the revision the hash belongs to.
    pub repo: &'static str,
    pub revision: &'static str,
    pub file: &'static str,
    /// Bytes.
    pub size: u64,
    pub sha256: &'static str,
    /// The languages it knows. One: the model is always told it; more: the wanted one, when it is among them.
    pub languages: &'static [&'static str],
    /// It writes in the language it is told (Whisper), not in the one it guesses from the sound (Parakeet).
    pub writes_told_language: bool,
}

/// A language's two models (the catalog's names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// Fetched at once on a fresh computer: small, so that the first phrase comes soon.
    pub first: &'static str,
    /// Offered beside it, never fetched by itself. None: nothing better than the first.
    pub better: Option<&'static str>,
}

/// The models and the languages' choices, as one catalog file says them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    /// Grows with every change of the file: a copy is taken only when it is newer.
    pub version: u64,
    models: Vec<GgufModel>,
    languages: HashMap<&'static str, Choice>,
    /// Any language the table does not list.
    other: Choice,
}

/// Why a catalog file is not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    #[error("not a catalog: {0}")]
    Unreadable(String),
    #[error("a wrong catalog: {0}")]
    Wrong(String),
}

#[derive(Deserialize)]
struct RawCatalog {
    version: u64,
    language_sets: HashMap<String, Vec<String>>,
    models: Vec<RawModel>,
    languages: HashMap<String, RawChoice>,
}

#[derive(Deserialize)]
struct RawModel {
    model: String,
    repo: String,
    revision: String,
    file: String,
    size: u64,
    sha256: String,
    languages: String,
    #[serde(default)]
    writes_told_language: bool,
    /// The transcribe.cpp version its file needs at least, `major.minor`.
    #[serde(default)]
    engine: Option<String>,
}

/// A language's choice as a file writes it: an edition's too.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawChoice {
    pub first: String,
    #[serde(default)]
    pub better: Option<String>,
}

impl Catalog {
    /// Reads a catalog file and checks it whole: a catalog with a fault is never taken. A model whose file needs a
    /// newer engine than [`ENGINE`] is left out, and a language that names it gets the catalog's own fallback.
    pub fn parse(text: &str) -> Result<Catalog, CatalogError> {
        let raw: RawCatalog =
            serde_json::from_str(text).map_err(|error| CatalogError::Unreadable(error.to_string()))?;
        let wrong = |what: String| CatalogError::Wrong(what);
        if raw.version == 0 {
            return Err(wrong("version 0".into()));
        }
        let mut sets: HashMap<&str, &'static [&'static str]> = HashMap::new();
        for (name, languages) in &raw.language_sets {
            if languages.is_empty() {
                return Err(wrong(format!("the language set {name} is empty")));
            }
            for language in languages {
                if crate::language::normalize(language).as_deref() != Some(language.as_str()) {
                    return Err(wrong(format!("the language set {name}: «{language}» is not a primary tag")));
                }
            }
            sets.insert(name.as_str(), intern_list(languages));
        }
        let mut models: Vec<GgufModel> = Vec::new();
        let mut names = HashSet::new();
        for entry in &raw.models {
            let name = entry.model.as_str();
            if !names.insert(name) {
                return Err(wrong(format!("{name} twice")));
            }
            if !plain(name) || !plain(&entry.file) || !entry.file.ends_with(".gguf") {
                return Err(wrong(format!("{name}: a name or a file that is not a plain file name")));
            }
            if entry.sha256.len() != 64 || !entry.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(wrong(format!("{name}: no SHA-256")));
            }
            if entry.revision.len() != 40 || !entry.revision.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(wrong(format!("{name}: no revision")));
            }
            if entry.size == 0 || entry.repo.split('/').filter(|part| !part.is_empty()).count() != 2 {
                return Err(wrong(format!("{name}: no size or no repository")));
            }
            let Some(languages) = sets.get(entry.languages.as_str()) else {
                return Err(wrong(format!("{name}: no language set {}", entry.languages)));
            };
            if let Some(engine) = &entry.engine {
                let Some(needs) = engine_version(engine) else {
                    return Err(wrong(format!("{name}: the engine «{engine}» is not a version")));
                };
                if needs > ENGINE {
                    tracing::info!(target: "speech", "the catalog's {name} needs transcribe.cpp {engine}: left out");
                    continue;
                }
            }
            models.push(GgufModel {
                model: intern(name),
                repo: intern(&entry.repo),
                revision: intern(&entry.revision),
                file: intern(&entry.file),
                size: entry.size,
                sha256: intern(&entry.sha256.to_ascii_lowercase()),
                languages,
                writes_told_language: entry.writes_told_language,
            });
        }
        // A model the table names: in the file, and kept (None: left out for a newer engine); a language's own models
        // must know it.
        let resolve = |language: &str, model: &str| -> Result<Option<&'static str>, CatalogError> {
            if !names.contains(model) {
                return Err(wrong(format!("{language}: no model {model}")));
            }
            match models.iter().find(|entry| entry.model == model) {
                None => Ok(None),
                Some(entry) if language == "*" || entry.knows(language) => Ok(Some(entry.model)),
                Some(_) => Err(wrong(format!("{language}: {model} does not know it"))),
            }
        };
        let Some(other) = raw.languages.get("*") else {
            return Err(wrong("no choice for any other language («*»)".into()));
        };
        let Some(other_first) = resolve("*", &other.first)? else {
            return Err(wrong(format!("«*»: {} is left out", other.first)));
        };
        let other_better = other.better.as_deref().map(|model| resolve("*", model)).transpose()?.flatten();
        let other = Choice { first: other_first, better: other_better };
        let mut languages = HashMap::new();
        for (language, choice) in &raw.languages {
            if language == "*" {
                continue;
            }
            if crate::language::normalize(language).as_deref() != Some(language.as_str()) {
                return Err(wrong(format!("the table: «{language}» is not a primary tag")));
            }
            let first = resolve(language, &choice.first)?.unwrap_or(other.first);
            let better = choice.better.as_deref().map(|model| resolve(language, model)).transpose()?.flatten();
            languages.insert(intern(language), Choice { first, better });
        }
        Ok(Catalog { version: raw.version, models, languages, other })
    }

    /// The built-in catalog.
    pub fn built_in() -> Catalog {
        Catalog::parse(BUILT_IN).expect("the built-in catalog reads (its tests say so)")
    }

    /// The models in the order we advise them.
    pub fn models(&self) -> &[GgufModel] {
        &self.models
    }

    /// The model by our name; None: it has no GGUF (an external server's model).
    pub fn find(&self, model: &str) -> Option<&GgufModel> {
        self.models.iter().find(|entry| entry.model == model)
    }

    /// The languages the table lists.
    pub fn languages(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.languages.keys().copied()
    }

    /// A language's two models: the edition's when it names models of this catalog, else the table's, else the
    /// fallback's.
    pub fn choice(&self, language: &str, edition: Option<&crate::edition::Edition>) -> Choice {
        let table = self.languages.get(language).copied().unwrap_or(self.other);
        let Some(own) = edition.and_then(|edition| edition.models.get(language)) else { return table };
        let first =
            self.find(&own.first).filter(|entry| entry.knows(language)).map_or(table.first, |entry| entry.model);
        let better = match &own.better {
            Some(model) => self.find(model).filter(|entry| entry.knows(language)).map(|entry| entry.model),
            None => table.better,
        };
        Choice { first, better }
    }

    /// The language's first model: fetched at once on a fresh computer.
    pub fn first_for(&self, language: &str, edition: Option<&crate::edition::Edition>) -> &GgufModel {
        let choice = self.choice(language, edition);
        self.find(choice.first).expect("a choice names a model of its catalog")
    }

    /// The language's better model, offered and never fetched by itself; None: nothing better than the first, or no
    /// model knows the language.
    pub fn better_for(&self, language: &str, edition: Option<&crate::edition::Edition>) -> Option<&GgufModel> {
        self.choice(language, edition).better.and_then(|model| self.find(model))
    }

    /// The model to serve for a choice and a language; None: nothing to serve yet.
    ///
    /// - The person's choice (`asked`) serves when it knows the language, or when no language is wanted. It is
    ///   fetched if it is not here: the person chose it.
    /// - No choice (none, or not a model of ours): the model that is here serves, in the catalog's order. Nothing is
    ///   here: a fresh computer. It fetches nothing until the language is known, then the language's first model.
    /// - The model does not know the language: a model that is here and knows it serves instead: the language's
    ///   first model, then a Whisper (it writes in the language it is told), then any. Nothing is fetched for that.
    ///   Parakeet picks the language by itself and wrote an English «Turn on» with a Russian accent as «Терн он»
    ///   (owner's hand check 01.12).
    /// - None here knows it: the model serves still, and `needs` names the language's first model to fetch.
    pub fn pick(
        &self,
        asked: Option<&str>,
        language: Option<&str>,
        edition: Option<&crate::edition::Edition>,
        here: impl Fn(&GgufModel) -> bool,
    ) -> Option<Pick> {
        self.pick_with(asked, language, edition, false, here)
    }

    /// [`Catalog::pick`] for a computer that can carry more: `better` — a fresh computer that is not weak fetches the
    /// language's better model in place of its first (the first when the language has nothing better). Everything
    /// else is as [`Catalog::pick`] has it: a person's choice and a model that is here serve first.
    pub fn pick_with(
        &self,
        asked: Option<&str>,
        language: Option<&str>,
        edition: Option<&crate::edition::Edition>,
        better: bool,
        here: impl Fn(&GgufModel) -> bool,
    ) -> Option<Pick> {
        let chosen = match asked.and_then(|asked| self.find(asked)) {
            Some(asked) => asked,
            None => match self.models.iter().find(|entry| here(entry)) {
                Some(present) => present,
                None => {
                    return language.map(|language| {
                        let first = self.first_for(language, edition);
                        let model = if better {
                            self.better_for(language, edition).filter(|entry| entry.knows(language)).unwrap_or(first)
                        } else {
                            first
                        };
                        Pick { model: model.model, needs: None }
                    })
                }
            },
        };
        let Some(language) = language.filter(|language| !chosen.knows(language)) else {
            return Some(Pick { model: chosen.model, needs: None });
        };
        let own = Some(self.first_for(language, edition)).filter(|first| first.knows(language));
        let present = own
            .filter(|own| here(own))
            .or_else(|| {
                self.models.iter().find(|entry| entry.knows(language) && entry.writes_told_language && here(entry))
            })
            .or_else(|| self.models.iter().find(|entry| entry.knows(language) && here(entry)));
        Some(match present {
            Some(entry) => Pick { model: entry.model, needs: None },
            None => Pick { model: chosen.model, needs: own.map(|own| own.model) },
        })
    }
}

/// What serves, and what is missing for the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    /// The model to serve (the catalog's name).
    pub model: &'static str,
    /// The language's first model, when nothing here knows the language: the person fetches it (nothing is fetched
    /// for them). None: the language is heard, or no model knows it.
    pub needs: Option<&'static str>,
}

/// The catalog in use: the built-in one until a newer one is taken.
static CURRENT: RwLock<Option<&'static Catalog>> = RwLock::new(None);

/// The catalog in use.
pub fn current() -> &'static Catalog {
    if let Some(catalog) = *CURRENT.read().unwrap_or_else(|poisoned| poisoned.into_inner()) {
        return catalog;
    }
    let mut slot = CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    slot.get_or_insert_with(|| Box::leak(Box::new(Catalog::built_in())))
}

/// Takes a catalog in place of the one in use when it is newer; whether it did. What was handed out of the old one
/// stays valid: a catalog in use is never freed (a few kilobytes, replaced a few times in a program's life).
pub fn take(catalog: Catalog) -> bool {
    let now = current();
    if catalog.version <= now.version {
        return false;
    }
    let mut slot = CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if slot.is_some_and(|in_use| catalog.version <= in_use.version) {
        return false;
    }
    tracing::info!(target: "speech", "recognition models: catalog {} in place of {}", catalog.version, now.version);
    *slot = Some(Box::leak(Box::new(catalog)));
    true
}

/// The model by our name in the catalog in use; None: it has no GGUF (an external server's model).
pub fn find(model: &str) -> Option<&'static GgufModel> {
    current().find(model)
}

/// The models of the catalog in use, in the order we advise them.
pub fn models() -> &'static [GgufModel] {
    current().models()
}

/// The language's better model, the one we advise: offered, never fetched by itself; None: no model knows the language
/// better than its first.
pub fn default_for(language: &str) -> Option<&'static GgufModel> {
    current().better_for(language, crate::edition::current())
}

/// The model a fresh computer fetches first, once the language is known: GigaAM v4 for Russian and Whisper small for
/// every other language in the built-in catalog (Whisper hears a language no model lists by itself, too).
pub fn first_for(language: &str) -> &'static GgufModel {
    current().first_for(language, crate::edition::current())
}

/// [`Catalog::pick`] in the catalog in use, with the program's edition.
pub fn pick(asked: Option<&str>, language: Option<&str>, here: impl Fn(&GgufModel) -> bool) -> Option<Pick> {
    current().pick(asked, language, crate::edition::current(), here)
}

/// [`Catalog::pick_with`] in the catalog in use, with the program's edition.
pub fn pick_with(
    asked: Option<&str>,
    language: Option<&str>,
    better: bool,
    here: impl Fn(&GgufModel) -> bool,
) -> Option<Pick> {
    current().pick_with(asked, language, crate::edition::current(), better, here)
}

impl GgufModel {
    pub fn knows(&self, language: &str) -> bool {
        self.languages.contains(&language)
    }

    /// The language to tell it: its own when it knows only one; else the wanted one when it knows it; else none —
    /// the model hears which for itself.
    pub fn hint(&self, wanted: Option<&str>) -> Option<&'static str> {
        match self.languages {
            [only] => Some(only),
            languages => wanted.and_then(|wanted| languages.iter().copied().find(|known| *known == wanted)),
        }
    }

    /// Where to fetch it, in order: the mirror first when one is set (a folder with the files by name), then Hugging
    /// Face at the pinned revision.
    pub fn urls(&self, mirror: Option<&str>) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(mirror) = mirror.map(str::trim).filter(|mirror| !mirror.is_empty()) {
            urls.push(format!("{}/{}", mirror.trim_end_matches('/'), self.file));
        }
        urls.push(format!("https://huggingface.co/{}/resolve/{}/{}", self.repo, self.revision, self.file));
        urls
    }
}

/// A file name with no folder in it: the catalog's names become paths on the disk.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// `major.minor` (a patch is allowed and ignored).
fn engine_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |minor| minor.parse().ok())?;
    Some((major, minor))
}

/// The catalogs' texts live as long as the program: each distinct one is kept once, however many catalogs come.
fn intern(text: &str) -> &'static str {
    static TEXTS: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut texts = TEXTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let texts = texts.get_or_insert_with(HashSet::new);
    if let Some(kept) = texts.get(text) {
        return kept;
    }
    let kept: &'static str = text.to_string().leak();
    texts.insert(kept);
    kept
}

fn intern_list(languages: &[String]) -> &'static [&'static str] {
    static LISTS: Mutex<Option<HashMap<Vec<&'static str>, &'static [&'static str]>>> = Mutex::new(None);
    let list: Vec<&'static str> = languages.iter().map(|language| intern(language)).collect();
    let mut lists = LISTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let lists = lists.get_or_insert_with(HashMap::new);
    if let Some(kept) = lists.get(&list) {
        return kept;
    }
    let kept: &'static [&'static str] = list.clone().leak();
    lists.insert(list, kept);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in() -> Catalog {
        Catalog::built_in()
    }

    #[test]
    fn the_built_in_catalog_reads_and_every_model_is_one_file_with_a_hash_and_a_size() {
        let catalog = built_in();
        assert_eq!(catalog.models().len(), 12);
        for entry in catalog.models() {
            assert_eq!(entry.sha256.len(), 64, "{}", entry.model);
            assert_eq!(entry.revision.len(), 40, "{}", entry.model);
            assert!(entry.size > 10_000_000, "{}", entry.model);
            assert!(entry.file.ends_with(".gguf"), "{}", entry.model);
            assert!(!entry.languages.is_empty(), "{}", entry.model);
            for language in entry.languages {
                assert_eq!(crate::language::normalize(language).as_deref(), Some(*language), "{}", entry.model);
            }
        }
        // Every language a model knows has its line in the table: the first and the better model are data.
        let listed: HashSet<&str> = catalog.languages().collect();
        for entry in catalog.models() {
            for language in entry.languages {
                assert!(listed.contains(language), "{language} has no line in the table");
            }
        }
        assert_eq!(listed.len(), 99);
    }

    /// The starting values are DuoWave's of 04.12 (docs/plans/hearing-core-and-apps.md, «Default per language»).
    #[test]
    fn the_first_and_the_better_model_of_a_language_are_the_table_s() {
        let catalog = built_in();
        let choice = |language| catalog.choice(language, None);
        // GigaAM v4 for Russian (owner 21.12); every other language as before.
        assert_eq!(choice("ru"), Choice { first: "v4_rnnt", better: Some("v4_rnnt") });
        assert_eq!(choice("en"), Choice { first: "whisper-small", better: Some("parakeet-0.6b-v3") });
        assert_eq!(choice("de"), Choice { first: "whisper-small", better: Some("parakeet-0.6b-v3") });
        assert_eq!(choice("ja"), Choice { first: "whisper-small", better: Some("whisper-large-v3-turbo") });
        assert_eq!(choice("xx"), Choice { first: "whisper-small", better: None });
        assert_eq!(catalog.first_for("en", None).size, 269_751_136, "the first model of English is the small one");
        assert_eq!(catalog.better_for("xx", None), None);
    }

    #[test]
    fn gigaam_is_told_russian_and_the_multilingual_ones_the_wanted_language_and_old_gigaam_has_no_gguf() {
        let catalog = built_in();
        let gigaam = catalog.find("v3_e2e_rnnt").unwrap();
        assert_eq!(gigaam.hint(None), Some("ru"));
        assert_eq!(gigaam.hint(Some("en")), Some("ru"));
        // GigaAM v4 knows Russian and English, as its file says (`general.languages`): told the wanted one of them.
        let v4 = catalog.find("v4_rnnt").unwrap();
        assert_eq!(v4.languages, ["ru", "en"]);
        assert_eq!(v4.hint(Some("ru")), Some("ru"));
        assert_eq!(v4.hint(Some("en")), Some("en"));
        assert_eq!(v4.hint(Some("de")), None);
        assert_eq!(catalog.find("v4_ctc"), None, "v4 CTC has no GGUF");
        let parakeet = catalog.find("parakeet-0.6b-v3").unwrap();
        assert!(!parakeet.writes_told_language);
        assert_eq!(parakeet.hint(None), None);
        assert_eq!(parakeet.hint(Some("en")), Some("en"));
        assert_eq!(parakeet.hint(Some("ru")), Some("ru"));
        // A language it does not know is not told: it would only mislead the model.
        assert_eq!(parakeet.hint(Some("ja")), None);
        let whisper = catalog.find("whisper-small").unwrap();
        assert!(whisper.writes_told_language);
        assert_eq!(whisper.hint(Some("ja")), Some("ja"));
        assert_eq!(catalog.find("v2_rnnt"), None);
        assert_eq!(catalog.find("multilingual_ctc"), None);
        assert_eq!(catalog.find("yandex"), None);
    }

    #[test]
    fn the_choice_serves_when_it_knows_the_language() {
        let catalog = built_in();
        let pick = |asked, language| catalog.pick(asked, language, None, |_: &GgufModel| false);
        assert_eq!(pick(None, Some("ru")), Some(Pick { model: "v4_rnnt", needs: None }));
        assert_eq!(pick(Some("v3_ctc"), Some("ru")), Some(Pick { model: "v3_ctc", needs: None }));
        // Chosen and not here yet: fetched, the person chose it.
        assert_eq!(pick(Some("whisper-small"), Some("en")), Some(Pick { model: "whisper-small", needs: None }));
        // A server's model is not ours: the language's first model serves.
        assert_eq!(pick(Some("multilingual_ctc"), Some("ru")), Some(Pick { model: "v4_rnnt", needs: None }));
    }

    #[test]
    fn a_fresh_computer_fetches_nothing_before_the_language_and_then_a_small_first_model() {
        let catalog = built_in();
        let nothing = |_: &GgufModel| false;
        let pick = |language| catalog.pick(None, language, None, nothing);
        assert_eq!(pick(None), None, "no language yet: nothing is fetched");
        assert_eq!(pick(Some("ru")), Some(Pick { model: "v4_rnnt", needs: None }));
        assert_eq!(pick(Some("en")), Some(Pick { model: "whisper-small", needs: None }));
        assert_eq!(pick(Some("de")), Some(Pick { model: "whisper-small", needs: None }));
        assert_eq!(pick(Some("ja")), Some(Pick { model: "whisper-small", needs: None }));
        // A language no model lists: Whisper hears which it is by itself.
        assert_eq!(pick(Some("xx")), Some(Pick { model: "whisper-small", needs: None }));
        // What came first stays: no GigaAM is fetched behind a small Whisper, with or without a language.
        let small = |entry: &GgufModel| entry.model == "whisper-small";
        assert_eq!(catalog.pick(None, None, None, small), Some(Pick { model: "whisper-small", needs: None }));
        assert_eq!(catalog.pick(None, Some("en"), None, small), Some(Pick { model: "whisper-small", needs: None }));
    }

    #[test]
    fn a_computer_that_is_not_weak_fetches_the_better_model_first_and_nothing_else_changes() {
        let catalog = built_in();
        let nothing = |_: &GgufModel| false;
        let fresh = |language, better| catalog.pick_with(None, language, None, better, nothing).map(|pick| pick.model);
        assert_eq!(fresh(None, true), None, "no language yet: nothing is fetched");
        assert_eq!(fresh(Some("en"), true), Some("parakeet-0.6b-v3"));
        assert_eq!(fresh(Some("en"), false), Some("whisper-small"));
        assert_eq!(fresh(Some("hi"), true), Some("whisper-large-v3-turbo"));
        assert_eq!(fresh(Some("ru"), true), Some("v4_rnnt"));
        assert_eq!(fresh(Some("ru"), false), Some("v4_rnnt"));
        // A language with nothing better than its first: the first.
        assert_eq!(fresh(Some("xx"), true), Some("whisper-small"));
        // What is here serves, and a person's choice stays theirs.
        let small = |entry: &GgufModel| entry.model == "whisper-small";
        assert_eq!(catalog.pick_with(None, Some("en"), None, true, small).unwrap().model, "whisper-small");
        assert_eq!(
            catalog.pick_with(Some("whisper-small"), Some("en"), None, true, nothing).unwrap().model,
            "whisper-small"
        );
        assert_eq!(
            catalog.pick(None, Some("en"), None, nothing),
            catalog.pick_with(None, Some("en"), None, false, nothing)
        );
    }

    #[test]
    fn a_one_language_choice_gives_way_to_a_model_here_that_knows_the_language() {
        let catalog = built_in();
        let here = |models: &'static [&'static str]| move |entry: &GgufModel| models.contains(&entry.model);
        // English at home, GigaAM chosen: a Whisper that is here hears instead.
        assert_eq!(
            catalog.pick(Some("v3_e2e_rnnt"), Some("en"), None, here(&["v3_e2e_rnnt", "whisper-small"])),
            Some(Pick { model: "whisper-small", needs: None })
        );
        // Parakeet and Whisper both here: Whisper, which writes in the language it is told.
        assert_eq!(
            catalog.pick(
                Some("v3_e2e_rnnt"),
                Some("en"),
                None,
                here(&["v3_e2e_rnnt", "parakeet-0.6b-v3", "whisper-small"])
            ),
            Some(Pick { model: "whisper-small", needs: None })
        );
        // Nothing chosen: the first of the catalog's order that is here.
        assert_eq!(
            catalog.pick(None, Some("en"), None, here(&["whisper-tiny", "parakeet-0.6b-v3"])),
            Some(Pick { model: "parakeet-0.6b-v3", needs: None })
        );
        // GigaAM v4 knows English: chosen, it serves an English home itself.
        assert_eq!(
            catalog.pick(Some("v4_rnnt"), Some("en"), None, here(&["v4_rnnt", "whisper-small"])),
            Some(Pick { model: "v4_rnnt", needs: None })
        );
        // A computer that has v3 keeps it: nothing fetches v4 by itself.
        assert_eq!(
            catalog.pick(None, Some("ru"), None, here(&["v3_e2e_rnnt"])),
            Some(Pick { model: "v3_e2e_rnnt", needs: None })
        );
        // Russian again: GigaAM, chosen, comes back.
        assert_eq!(
            catalog.pick(Some("v3_e2e_rnnt"), Some("ru"), None, here(&["v3_e2e_rnnt", "parakeet-0.6b-v3"])),
            Some(Pick { model: "v3_e2e_rnnt", needs: None })
        );
    }

    #[test]
    fn no_model_here_knows_the_language_the_model_serves_and_the_needed_one_is_named_not_fetched() {
        let catalog = built_in();
        // An install that already has its model keeps it: nothing is fetched for a new language by itself.
        let gigaam_only = |entry: &GgufModel| entry.model == "v3_e2e_rnnt";
        assert_eq!(
            catalog.pick(None, Some("en"), None, gigaam_only),
            Some(Pick { model: "v3_e2e_rnnt", needs: Some("whisper-small") })
        );
        assert_eq!(
            catalog.pick(Some("v3_ctc"), Some("de"), None, gigaam_only),
            Some(Pick { model: "v3_ctc", needs: Some("whisper-small") })
        );
        // A language no model knows: nothing to name.
        assert_eq!(catalog.pick(None, Some("xx"), None, gigaam_only), Some(Pick { model: "v3_e2e_rnnt", needs: None }));
    }

    #[test]
    fn an_edition_names_its_own_models_for_a_language_and_one_that_does_not_know_it_is_ignored() {
        let catalog = built_in();
        let edition = crate::edition::Edition::parse(
            r#"{"languages": "all", "models": {"en": {"first": "whisper-base", "better": "whisper-large-v3"},
                "de": {"first": "v3_e2e_rnnt"}}}"#,
        )
        .unwrap();
        assert_eq!(
            catalog.choice("en", Some(&edition)),
            Choice { first: "whisper-base", better: Some("whisper-large-v3") }
        );
        // GigaAM does not know German: the table's first stays, and the table's better with it.
        assert_eq!(
            catalog.choice("de", Some(&edition)),
            Choice { first: "whisper-small", better: Some("parakeet-0.6b-v3") }
        );
        assert_eq!(catalog.pick(None, Some("en"), Some(&edition), |_| false).unwrap().model, "whisper-base");
    }

    #[test]
    fn a_wrong_catalog_is_refused_whole_and_a_model_for_a_newer_engine_is_left_out() {
        let good: serde_json::Value = serde_json::from_str(BUILT_IN).unwrap();
        let with = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut copy = good.clone();
            change(&mut copy);
            Catalog::parse(&copy.to_string())
        };
        assert!(matches!(Catalog::parse("{"), Err(CatalogError::Unreadable(_))));
        assert!(with(&|c| c["models"][0]["sha256"] = "00".into()).is_err());
        assert!(with(&|c| c["models"][0]["file"] = "../../etc/passwd".into()).is_err());
        assert!(with(&|c| c["models"][2]["model"] = "v3_e2e_rnnt".into()).is_err(), "a name twice");
        assert!(with(&|c| c["languages"]["en"]["first"] = "no-such-model".into()).is_err());
        assert!(with(&|c| c["languages"]["en"]["first"] = "v3_e2e_rnnt".into()).is_err(), "GigaAM v3 knows no English");
        assert!(with(&|c| {
            c["languages"].as_object_mut().unwrap().remove("*");
        })
        .is_err());
        // Whisper small for a newer engine: left out, and the languages whose first it was get the fallback's —
        // which is whisper-small too, so this catalog cannot stand.
        assert!(with(&|c| c["models"][9]["engine"] = "9.0".into()).is_err());
        // Whisper turbo for a newer engine: left out, and the better model of Japanese with it.
        let newer = with(&|c| c["models"][6]["engine"] = "9.1".into()).unwrap();
        assert_eq!(newer.find("whisper-large-v3-turbo"), None);
        assert_eq!(newer.choice("ja", None), Choice { first: "whisper-small", better: None });
        let same = with(&|c| c["models"][6]["engine"] = "0.6".into()).unwrap();
        assert!(same.find("whisper-large-v3-turbo").is_some());
        // GigaAM v4 needs transcribe.cpp 0.6: the engine runs it. An engine older than its file leaves it out, and
        // Russian gets the fallback's first (what an older program makes of this catalog).
        assert_eq!(built_in().find("v4_rnnt").map(|entry| entry.model), Some("v4_rnnt"));
        let older = with(&|c| c["models"][0]["engine"] = "9.0".into()).unwrap();
        assert_eq!(older.find("v4_rnnt"), None);
        assert_eq!(older.choice("ru", None), Choice { first: "whisper-small", better: None });
    }

    #[test]
    fn a_newer_catalog_is_taken_and_an_older_or_equal_one_is_not() {
        let now = current().version;
        let mut older = built_in();
        older.version = now;
        assert!(!take(older), "the same version is not taken");
        let mut newer = built_in();
        newer.version = now + 1;
        let held = find("whisper-small").unwrap();
        assert!(take(newer));
        assert_eq!(current().version, now + 1);
        // What was handed out of the old one stays valid.
        assert_eq!(held.model, "whisper-small");
    }

    #[test]
    fn a_mirror_comes_before_hugging_face_and_a_blank_one_is_no_mirror() {
        let catalog = built_in();
        let model = catalog.find("v3_e2e_rnnt").unwrap();
        assert_eq!(
            model.urls(Some("https://updates.example.org/asr/")),
            vec![
                "https://updates.example.org/asr/gigaam-v3-e2e-rnnt-Q8_0.gguf".to_string(),
                "https://huggingface.co/handy-computer/gigaam-v3-e2e-rnnt-gguf/resolve/\
                 f719d70812344f4d0fb8c11c0887b190501a7465/gigaam-v3-e2e-rnnt-Q8_0.gguf"
                    .to_string(),
            ]
        );
        assert_eq!(model.urls(Some("  ")).len(), 1);
        assert_eq!(model.urls(None).len(), 1);
    }
}
