//! Language packs of every kind (docs/plans/multilingual-speech.md, «The foundation»): the station's commands, the talk
//! layer's rules and phrases, «Чутьё»'s words and Thinking's words. One module loads, checks, keeps and refreshes them.
//!
//! - A kind is registered by the crate that reads it ([`register`]): the highest `format` it reads, its parser (the
//!   pack's own shape, checked: every pattern compiles, every example is taken by its own rule) and its packs built in,
//!   `ru` and `en` from `gateway/locales/<kind>/<code>.json`.
//! - Readers ask for the pack in use, [`current`]; a pack taken later replaces it at once, with no restart. Readers keep
//!   what they get as long as they like: a pack taken stays in memory to the end of the process (a few kilobytes a
//!   version, a new version at most once a day).
//! - Every other language comes from our server (`refresh.rs`), and only the languages this home holds ([`held`]): the
//!   household's, and every one the recognizer has reported here. `ru` and `en` are held always: English is every
//!   language's fallback, and a newer `ru` or `en` from the server fixes words without a release.
//!
//! Every pack file starts with the same header: `{"language": "de", "version": 3, "format": 1, "status": "draft"}`.
//! `status` is `draft` until a person who speaks the language has gone through it, then `checked`; a draft works too.
//!
//! What a pack cannot do: add an action. A kind's parser knows the ids its build serves and skips the others.

pub mod refresh;
#[cfg(test)]
mod tests;

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock, RwLock};

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

/// The kinds of packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The station's commands, the words their slots read, the skills' replies (the brain's skills).
    Commands,
    /// The works', the chat's and MagicPlace's rules and phrases, the built-in assistant (the brain's talk layer).
    Talk,
    /// «Чутьё»'s words: short answers, hanging words, «wait», the window's closing words (duowave-sense).
    Sense,
    /// Thinking's words: «not that», yes and no, what the hands say (the brain's thinking).
    Thinking,
    /// The gateway's own words in a language not built in (locale/text.rs; docs/plans/panel-languages.md).
    Texts,
    /// The panel's words in a language not built in: a module the panel imports (locale/panel.rs).
    Panel,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Commands, Kind::Talk, Kind::Sense, Kind::Thinking, Kind::Texts, Kind::Panel];

    /// The speech kinds: their pack files are `gateway/locales/<kind>/<code>.json`, `ru` and `en` built in. The words'
    /// kinds (texts, panel) are bundled from the gateway's and the panel's own catalogs, and have no built-in pack.
    pub const SPEECH: [Kind; 4] = [Kind::Commands, Kind::Talk, Kind::Sense, Kind::Thinking];

    /// The kind's name: its folder in `gateway/locales/` and on the server.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Commands => "commands",
            Kind::Talk => "talk",
            Kind::Sense => "sense",
            Kind::Thinking => "thinking",
            Kind::Texts => "texts",
            Kind::Panel => "panel",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a person who speaks the language has gone through the pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Draft,
    Checked,
}

/// The header every pack starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub language: String,
    pub version: u64,
    pub format: u32,
    #[serde(default)]
    pub status: Status,
}

impl Header {
    /// The header of a pack's text, the rest of the pack aside.
    pub fn of(text: &str) -> Result<Header, String> {
        serde_json::from_str(text).map_err(|error| format!("the header does not read: {error}"))
    }
}

/// A pack as its reader parsed it.
pub type Parsed = Arc<dyn Any + Send + Sync>;

/// A kind's parser: the pack's text into its own shape; an error says why it is refused. It reads and compiles only:
/// it may run while the packs register, so it asks nothing of the packs in use.
pub type Parse = fn(&str) -> Result<Parsed, String>;

/// A kind's check of a parsed pack from the server (every example taken by its own rule, and the like); the built-in
/// packs pass it in the tests. An error says why the pack is refused.
pub type Check = fn(&Parsed) -> Result<(), String>;

/// What a crate registers for a kind it reads.
#[derive(Clone, Copy)]
pub struct Spec {
    pub kind: Kind,
    /// The highest `format` this build reads.
    pub format: u32,
    pub parse: Parse,
    /// Run on a pack from the server once it parsed: none — parsing is the whole check.
    pub check: Option<Check>,
    /// The packs built in: language code, text.
    pub built_in: &'static [(&'static str, &'static str)],
}

/// Why a pack is refused: the one in use stays.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("{0}: no reader of this kind in this build")]
    Unknown(Kind),
    #[error("{0}")]
    Header(String),
    #[error("the pack says it is «{found}», not «{expected}»")]
    Language { expected: String, found: String },
    #[error("format {found}: this build reads up to {reads}")]
    Format { found: u32, reads: u32 },
    #[error("version {found} is not newer than the one in use, {current}")]
    NotNewer { found: u64, current: u64 },
    #[error("{0}")]
    Check(String),
}

struct InUse {
    header: Header,
    /// From the server (kept or fetched), not built in.
    fetched: bool,
    pack: Parsed,
}

struct KindPacks {
    format: u32,
    parse: Parse,
    check: Option<Check>,
    packs: BTreeMap<String, InUse>,
}

/// The packs of every kind in use, and the languages held. The process has one ([`global`]); tests make their own.
#[derive(Default)]
pub struct Packs {
    kinds: RwLock<BTreeMap<Kind, KindPacks>>,
    /// Languages held beside the household's, `ru` and `en`: the ones the recognizer reported here.
    heard: RwLock<BTreeSet<String>>,
    /// The languages our server's signed index has packs of, with their status: a draft while any kind of it is.
    offered: RwLock<BTreeMap<String, Status>>,
    /// Every kind's languages in the signed index, with the status of each pack.
    indexed: RwLock<BTreeMap<Kind, BTreeMap<String, Status>>>,
    /// A language newly held: the refresh fetches it now, not tomorrow.
    pub(crate) wake: Notify,
}

/// A language a home may speak: it has the commands' pack in use here, or our server has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spoken {
    pub code: String,
    /// A draft until a person who speaks it has gone through its packs.
    pub status: Status,
}

/// A language of one kind: its status and whether its pack is in use here or only on our server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offered {
    pub code: String,
    pub status: Status,
    pub here: bool,
    /// The version of the pack in use here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
}

impl Packs {
    pub fn new() -> Packs {
        Packs::default()
    }

    /// A kind's reader and its packs built in; a kind registered already is left as it is.
    pub fn register(&self, spec: Spec) {
        if self.registered(spec.kind) {
            return;
        }
        // Read with no lock held: a reader may ask for the packs of another kind as it builds its own.
        let mut packs = BTreeMap::new();
        for (code, text) in spec.built_in {
            match read(&spec, code, text) {
                Ok((header, pack)) => {
                    packs.insert(code.to_string(), InUse { header, fetched: false, pack });
                }
                // A test of every kind fails on this: a pack built in always reads.
                Err(refusal) => {
                    tracing::error!(target: "packs", "the built-in {} pack of {code}: {refusal}", spec.kind)
                }
            }
        }
        let mut kinds = self.kinds.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        kinds.entry(spec.kind).or_insert(KindPacks {
            format: spec.format,
            parse: spec.parse,
            check: spec.check,
            packs,
        });
    }

    /// Whether a kind has a reader here.
    pub fn registered(&self, kind: Kind) -> bool {
        self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner()).contains_key(&kind)
    }

    /// The kinds with a reader here.
    pub fn kinds(&self) -> Vec<Kind> {
        self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner()).keys().copied().collect()
    }

    /// The pack in use of a kind and language, as its reader parsed it; none — no pack of this language.
    pub fn current<T: Any + Send + Sync>(&self, kind: Kind, code: &str) -> Option<Arc<T>> {
        let code = super::normalize(code)?;
        let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        let pack = kinds.get(&kind)?.packs.get(&code)?.pack.clone();
        pack.downcast::<T>().ok()
    }

    /// The header of the pack in use.
    pub fn header(&self, kind: Kind, code: &str) -> Option<Header> {
        let code = super::normalize(code)?;
        let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        kinds.get(&kind)?.packs.get(&code).map(|used| used.header.clone())
    }

    /// Whether the pack in use came from the server.
    pub fn fetched(&self, kind: Kind, code: &str) -> bool {
        let Some(code) = super::normalize(code) else { return false };
        let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        kinds.get(&kind).and_then(|packs| packs.packs.get(&code)).is_some_and(|used| used.fetched)
    }

    /// The languages with a pack of the kind in use.
    pub fn languages(&self, kind: Kind) -> Vec<String> {
        let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        kinds.get(&kind).map(|packs| packs.packs.keys().cloned().collect()).unwrap_or_default()
    }

    /// The highest format a kind reads here.
    pub fn format(&self, kind: Kind) -> Option<u32> {
        self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&kind).map(|packs| packs.format)
    }

    /// A pack from the server: taken when it is newer than the one in use, of a format this build reads, and its
    /// kind's check passes; then it is in use at once. A refused pack changes nothing.
    pub fn offer(&self, kind: Kind, code: &str, text: &str) -> Result<Header, Refusal> {
        let code = super::normalize(code).ok_or_else(|| Refusal::Header(format!("«{code}» is not a language code")))?;
        let spec = {
            let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            let packs = kinds.get(&kind).ok_or(Refusal::Unknown(kind))?;
            let header = Header::of(text).map_err(Refusal::Header)?;
            if let Some(used) = packs.packs.get(&code) {
                if header.version <= used.header.version {
                    return Err(Refusal::NotNewer { found: header.version, current: used.header.version });
                }
            }
            Spec { kind, format: packs.format, parse: packs.parse, check: packs.check, built_in: &[] }
        };
        let (header, pack) = read(&spec, &code, text)?;
        if let Some(check) = spec.check {
            check(&pack).map_err(Refusal::Check)?;
        }
        let mut kinds = self.kinds.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        let packs = kinds.get_mut(&kind).ok_or(Refusal::Unknown(kind))?;
        // Another offer may have come between the read and now: the newer stays.
        if packs.packs.get(&code).is_some_and(|used| used.header.version >= header.version) {
            let current = packs.packs[&code].header.version;
            return Err(Refusal::NotNewer { found: header.version, current });
        }
        packs.packs.insert(code, InUse { header: header.clone(), fetched: true, pack });
        Ok(header)
    }

    /// A pack's whole check, as `offer` makes it, without taking it and whatever its version: the test over every
    /// pack file and the drafting script's check of each draft (docs/plans/multilingual-speech.md, «Checks»).
    pub fn check(&self, kind: Kind, code: &str, text: &str) -> Result<Header, Refusal> {
        let code = super::normalize(code).ok_or_else(|| Refusal::Header(format!("«{code}» is not a language code")))?;
        let spec = {
            let kinds = self.kinds.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            let packs = kinds.get(&kind).ok_or(Refusal::Unknown(kind))?;
            Spec { kind, format: packs.format, parse: packs.parse, check: packs.check, built_in: &[] }
        };
        let (header, pack) = read(&spec, &code, text)?;
        if let Some(check) = spec.check {
            check(&pack).map_err(Refusal::Check)?;
        }
        Ok(header)
    }

    /// The languages this home holds packs of, `ru` and `en` first: they are built in, then the household's and
    /// every one the recognizer reported here.
    pub fn held(&self) -> Vec<String> {
        let mut out = vec![super::SOURCE.to_string(), super::FALLBACK.to_string()];
        let household = super::text::household_now().and_then(|code| super::normalize(&code));
        let heard = self.heard.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for code in household.into_iter().chain(heard) {
            if !out.contains(&code) {
                out.push(code);
            }
        }
        out
    }

    /// A language heard in this home: held from now on. A new one wakes the refresh, so its packs come for next time.
    pub fn hold(&self, code: &str) -> bool {
        let Some(code) = super::normalize(code) else { return false };
        if self.held().contains(&code) {
            return false;
        }
        self.heard.write().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(code);
        self.wake.notify_one();
        true
    }

    /// The languages a home may speak, `ru` and `en` first, then by code: every one with the commands' pack in use and
    /// every one our server's index has packs of. Its status: checked only when its packs here and on the server are.
    pub fn spoken(&self) -> Vec<Spoken> {
        let mut found: BTreeMap<String, Status> = BTreeMap::new();
        for code in self.languages(Kind::Commands) {
            let status = self.header(Kind::Commands, &code).map(|header| header.status).unwrap_or_default();
            found.insert(code, status);
        }
        for (code, status) in self.offered.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter() {
            let worst = match found.get(code) {
                Some(Status::Checked) | None => *status,
                Some(Status::Draft) => Status::Draft,
            };
            found.insert(code.clone(), worst);
        }
        let first = [super::SOURCE, super::FALLBACK];
        let mut out: Vec<Spoken> = first
            .iter()
            .filter_map(|code| found.get(*code).map(|status| Spoken { code: code.to_string(), status: *status }))
            .collect();
        out.extend(
            found
                .into_iter()
                .filter(|(code, _)| !first.contains(&code.as_str()))
                .map(|(code, status)| Spoken { code, status }),
        );
        out
    }

    /// The languages the signed index has packs of, as the refresh read it.
    pub(crate) fn set_offered(&self, offered: BTreeMap<String, Status>) {
        *self.offered.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = offered;
    }

    /// Every kind's languages in the signed index, as the refresh read it.
    pub(crate) fn set_indexed(&self, indexed: BTreeMap<Kind, BTreeMap<String, Status>>) {
        *self.indexed.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = indexed;
    }

    /// A kind's languages, by code: the ones with a pack in use here (`here`) and the ones our server's index has.
    /// Its status: checked only when its pack here and on the server are.
    pub fn of_kind(&self, kind: Kind) -> Vec<Offered> {
        let mut found: BTreeMap<String, Offered> = BTreeMap::new();
        for code in self.languages(kind) {
            let header = self.header(kind, &code);
            let status = header.as_ref().map(|header| header.status).unwrap_or_default();
            let version = header.map(|header| header.version);
            found.insert(code.clone(), Offered { code, status, here: true, version });
        }
        let indexed = self.indexed.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        for (code, status) in indexed.get(&kind).into_iter().flatten() {
            let entry = found.entry(code.clone()).or_insert(Offered {
                code: code.clone(),
                status: *status,
                here: false,
                version: None,
            });
            if *status == Status::Draft {
                entry.status = Status::Draft;
            }
        }
        found.into_values().collect()
    }

    /// The household's language changed: the refresh fetches its packs now.
    pub fn wake_refresh(&self) {
        self.wake.notify_one();
    }

    /// The languages heard here, as the refresh keeps them.
    pub(crate) fn heard(&self) -> Vec<String> {
        self.heard.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().cloned().collect()
    }

    /// The languages heard here, as the refresh kept them before.
    pub(crate) fn set_heard(&self, codes: impl IntoIterator<Item = String>) {
        let codes: BTreeSet<String> = codes.into_iter().filter_map(|code| super::normalize(&code)).collect();
        self.heard.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(codes);
    }
}

/// A pack read: its header (its language the file's, a format this build reads) and its kind's own shape.
fn read(spec: &Spec, code: &str, text: &str) -> Result<(Header, Parsed), Refusal> {
    let header = Header::of(text).map_err(Refusal::Header)?;
    let language = super::normalize(&header.language).unwrap_or_default();
    if language != code {
        return Err(Refusal::Language { expected: code.to_string(), found: header.language.clone() });
    }
    if header.format > spec.format {
        return Err(Refusal::Format { found: header.format, reads: spec.format });
    }
    let pack = (spec.parse)(text).map_err(Refusal::Check)?;
    Ok((header, pack))
}

static GLOBAL: LazyLock<Arc<Packs>> = LazyLock::new(|| Arc::new(Packs::new()));

/// The process's packs.
pub fn global() -> &'static Arc<Packs> {
    &GLOBAL
}

/// A kind's reader and its built-in packs, in the process's packs.
pub fn register(spec: Spec) {
    GLOBAL.register(spec);
}

/// The pack in use of a kind and language, in the process's packs.
pub fn current<T: Any + Send + Sync>(kind: Kind, code: &str) -> Option<Arc<T>> {
    GLOBAL.current(kind, code)
}

/// The languages with a pack of the kind in use, in the process's packs.
pub fn languages(kind: Kind) -> Vec<String> {
    GLOBAL.languages(kind)
}

/// A language heard in this home: its packs are held from now on (and fetched, when the server has them).
pub fn hold(code: &str) -> bool {
    GLOBAL.hold(code)
}

/// A parsed pack kept for good, for readers that hand out `&'static` references: a taken pack is never freed.
pub fn leak<T: Send + Sync + 'static>(pack: T) -> Parsed {
    let kept: &'static T = Box::leak(Box::new(pack));
    Arc::new(kept)
}

/// A language code kept for good, for readers that hand codes out as `&'static str`: each code once.
pub fn intern(code: &str) -> &'static str {
    static CODES: LazyLock<RwLock<BTreeSet<&'static str>>> = LazyLock::new(Default::default);
    if let Some(kept) = CODES.read().unwrap_or_else(|poisoned| poisoned.into_inner()).get(code) {
        return kept;
    }
    let mut codes = CODES.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(kept) = codes.get(code) {
        return kept;
    }
    let kept: &'static str = Box::leak(code.to_string().into_boxed_str());
    codes.insert(kept);
    kept
}

/// The pack in use as a `&'static` reference ([`leak`]).
pub fn current_static<T: Send + Sync + 'static>(kind: Kind, code: &str) -> Option<&'static T> {
    GLOBAL.current::<&'static T>(kind, code).map(|kept| *kept)
}
