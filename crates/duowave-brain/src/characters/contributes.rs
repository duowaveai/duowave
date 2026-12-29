//! A character package's `contributes.characters` (docs/plans/characters.md, section 1), read and checked here — the
//! plugin host keeps it as it is. A character that does not check out is not offered: its package stays installed,
//! and the reason is told with it. Every file it names is inside the package's `assets/`.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::look;
use crate::utils::ids::valid_package_id as valid_id;

/// The engines a character's voice may be given for (voice_lab's ENGINE_IDS): others are skipped.
pub const KNOWN_ENGINES: &[&str] = &["voxtream3", "omnivoice", "cosyvoice3", "voxcpm"];

const MAX_CHARACTERS: usize = 10;
pub const MAX_PROMPT: usize = 4000;
const MAX_TONES: usize = 8;
const MAX_OPTIONS: usize = 5;
const MAX_LINE: usize = 300;
const MAX_SAMPLES: usize = 3;
const MAX_AVATAR: u64 = 256 * 1024;
const MAX_SAMPLE: u64 = 64 * 1024;
const MAX_SNAPSHOT: u64 = 4 * 1024 * 1024;
const MAX_REFERENCE: u64 = 4 * 1024 * 1024;
/// A wake word as people say it, in letters.
const MAX_WORD: usize = 40;
const MAX_WORD_MODEL: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gender {
    Male,
    Female,
    /// Neither (a cat): the fallback voice is its own `fallbackVoice` only.
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToneOption {
    pub label: String,
    #[serde(skip)]
    pub line: String,
}

/// A regulator: each position puts one line into the prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tone {
    pub id: String,
    pub title: String,
    /// The position chosen when nothing else is.
    pub default: usize,
    pub options: Vec<ToneOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub text: String,
    /// A path in assets/.
    pub file: String,
}

/// A voice snapshot for one engine: a file in assets/ and the weights' revision it was taken with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub file: String,
    pub model: Option<String>,
}

/// The recording a snapshot is taken from again, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub file: String,
    pub text: String,
}

/// The word that wakes the home for a character (`word`): the home's word app hears it in place of its own while the
/// character answers (src/plugins/words.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// As people say it.
    pub title: String,
    /// As recognition may write it: the command's text loses those words.
    pub heard: Vec<String>,
    /// The model that hears it, a path in assets/.
    pub model: String,
}

/// A character in another language of its package (`locales.<code>.characters.<id>` with a `prompt`): what the model
/// reads and how it sounds in that language. What a kit leaves out is the source's, but not the voice it speaks with
/// where its own cannot be (`Character::fallbacks`) nor its word (`Character::word_in`): the source's are of another
/// language.
#[derive(Debug, Clone, PartialEq)]
pub struct Kit {
    pub prompt: String,
    /// The character's tones with this language's lines, in the same order and positions.
    pub tones: Vec<Tone>,
    pub samples: Vec<Sample>,
    pub fallback_voice: Option<String>,
    /// By engine id, the known engines only.
    pub voices: BTreeMap<String, Snapshot>,
    pub reference: Option<Reference>,
    pub word: Option<Word>,
}

/// A character of a package, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    /// `<package>:<character>`.
    pub id: String,
    pub local: String,
    pub package: String,
    pub version: String,
    pub license: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub gender: Option<Gender>,
    pub color: Option<String>,
    pub avatar: Option<String>,
    /// Its pictures by mood (look.rs).
    pub look: look::Look,
    pub prompt: String,
    pub tones: Vec<Tone>,
    pub samples: Vec<Sample>,
    pub fallback_voice: Option<String>,
    /// By engine id, the known engines only.
    pub voices: BTreeMap<String, Snapshot>,
    /// Engines this gateway does not know, skipped.
    pub skipped: Vec<String>,
    pub reference: Option<Reference>,
    pub word: Option<Word>,
    pub voice_origin: Option<String>,
    /// The package's assets/.
    pub assets: PathBuf,
    /// The language of its own texts (the package's first of `languages`).
    pub source: String,
    /// Its texts in other languages, by code (`locales.<code>.characters.<id>` of the package).
    pub texts: BTreeMap<String, Value>,
    /// The languages it speaks as itself besides its source, by code.
    pub kits: BTreeMap<String, Kit>,
}

impl Character {
    /// A file of its package's assets.
    pub fn asset(&self, path: &str) -> PathBuf {
        self.assets.join(path)
    }

    /// The tones' positions by id: the chosen ones that fit, the defaults for the rest.
    pub fn positions(&self, chosen: Option<&BTreeMap<String, usize>>) -> BTreeMap<String, usize> {
        self.tones
            .iter()
            .map(|tone| {
                let position = chosen
                    .and_then(|chosen| chosen.get(&tone.id))
                    .copied()
                    .filter(|position| *position < tone.options.len())
                    .unwrap_or(tone.default);
                (tone.id.clone(), position)
            })
            .collect()
    }

    /// The voices to say its phrases with in a home of this language where its own cannot be, the best first: the one
    /// its package names for the language, then in a Russian home those like it by its gender (they speak Russian).
    /// None of them — the language's own voice, whoever knows it.
    pub fn fallbacks(&self, home: &str) -> Vec<&str> {
        let named = match self.kits.get(home) {
            _ if home == self.source => self.fallback_voice.as_deref(),
            Some(kit) => kit.fallback_voice.as_deref(),
            None => None,
        };
        let like = if home == crate::locale::SOURCE { super::fallback_cards(self.gender) } else { &[] };
        named.into_iter().chain(like.iter().copied()).collect()
    }

    /// The word it is called by in a home of this language: that language's, else the English one, else its source's —
    /// a name said in another language is still its name. None — the home's own word calls it.
    pub fn word_in(&self, home: &str) -> Option<&Word> {
        let in_language = |code: &str| match self.kits.get(code) {
            _ if code == self.source => self.word.as_ref(),
            kit => kit?.word.as_ref(),
        };
        in_language(home).or_else(|| in_language("en")).or(self.word.as_ref())
    }

    /// Its text with these tones: the prompt, then a line for each tone's position.
    pub fn text(&self, chosen: Option<&BTreeMap<String, usize>>) -> String {
        compose(&self.prompt, &self.tones, &self.positions(chosen))
    }

    /// The same text in each of its other languages, by code; None — it speaks its source only.
    pub fn kit_texts(&self, chosen: Option<&BTreeMap<String, usize>>) -> Option<BTreeMap<String, String>> {
        let positions = self.positions(chosen);
        let texts: BTreeMap<String, String> =
            self.kits.iter().map(|(code, kit)| (code.clone(), compose(&kit.prompt, &kit.tones, &positions))).collect();
        (!texts.is_empty()).then_some(texts)
    }

    /// Its prompt for a phrase in `language`: the kit's in it, else its own.
    pub fn prompt_in(&self, language: Option<&str>) -> &str {
        let kit = language.and_then(crate::locale::normalize).and_then(|code| self.kits.get(&code));
        kit.map_or(self.prompt.as_str(), |kit| kit.prompt.as_str())
    }

    /// As it is shown in the first language of `preferences` it has texts in: its title, description, tones' titles
    /// and options' labels. Its prompt and the tones' lines stay its own — the model reads them, not the person —
    /// unless it has a kit in that language: then the prompt, the lines and the samples are the kit's.
    pub fn shown(&self, preferences: &[String]) -> Character {
        let mut shown = self.clone();
        let mut wanted = preferences.iter().take_while(|code| **code != self.source);
        let Some((code, texts)) = wanted.find_map(|code| Some((code, self.texts.get(code)?))) else { return shown };
        if let Some(kit) = self.kits.get(code) {
            shown.prompt = kit.prompt.clone();
            shown.tones = kit.tones.clone();
            shown.samples = kit.samples.clone();
        }
        let line = |value: Option<&Value>, limit: usize| {
            value
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(|text| text.chars().take(limit).collect::<String>())
        };
        if let Some(title) = line(texts.get("title"), 80) {
            shown.title = title;
        }
        if let Some(description) = line(texts.get("description"), 500) {
            shown.description = Some(description);
        }
        for tone in &mut shown.tones {
            let Some(given) = texts.get("tones").and_then(|tones| tones.get(&tone.id)) else { continue };
            if let Some(title) = line(given.get("title"), 40) {
                tone.title = title;
            }
            let labels = given.get("options").and_then(Value::as_array);
            for (option, label) in tone.options.iter_mut().zip(labels.into_iter().flatten()) {
                if let Some(label) = line(Some(label), 30) {
                    option.label = label;
                }
            }
        }
        shown
    }

    /// Whether it has a voice of its own: a snapshot for an engine this gateway knows, or a reference to take one.
    pub fn speaks(&self) -> bool {
        !self.voices.is_empty() || self.reference.is_some()
    }
}

/// A character that did not check out: shown with its reason, never offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub id: String,
    pub package: String,
    pub version: String,
    pub title: String,
    pub problem: String,
}

/// The prompt and a line for each tone's position (positions out of range take the tone's default).
pub fn compose(prompt: &str, tones: &[Tone], positions: &BTreeMap<String, usize>) -> String {
    let mut text = prompt.trim().to_string();
    for tone in tones {
        let position = positions.get(&tone.id).copied().filter(|position| *position < tone.options.len());
        let Some(option) = tone.options.get(position.unwrap_or(tone.default)) else { continue };
        let line = option.line.trim();
        if !line.is_empty() {
            text.push('\n');
            text.push_str(line);
        }
    }
    text
}

/// A path in the package's assets/: relative, no `..`, no hidden part; the file there, of one of the kinds and no
/// bigger than `max`.
pub(super) fn asset(
    assets: &Path,
    value: Option<&Value>,
    what: &str,
    kinds: &[&str],
    max: u64,
) -> Result<String, String> {
    let path = value.and_then(Value::as_str).map(str::trim).filter(|path| !path.is_empty());
    let path = path.ok_or_else(|| crate::tr!(services::what_path_to, what = what))?;
    let parts: Vec<Component> = Path::new(path).components().collect();
    let inside =
        parts.iter().all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
    if !inside || path.contains('\\') {
        return Err(crate::tr!(services::what_path_path, what = what, path = path));
    }
    let extension = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !kinds.contains(&extension.as_str()) {
        return Err(crate::tr!(services::what_path_kinds, what = what, path = path, kinds = kinds.join(", ")));
    }
    let file = assets.join(path);
    let meta =
        std::fs::symlink_metadata(&file).map_err(|_| crate::tr!(services::what_there_is, what = what, path = path))?;
    if !meta.is_file() {
        return Err(crate::tr!(services::what_path_is, what = what, path = path));
    }
    if meta.len() > max {
        return Err(crate::tr!(services::what_path_is_over, what = what, path = path, size = max / 1024));
    }
    Ok(path.to_string())
}

/// `#rgb` or `#rrggbb`.
pub(super) fn hex_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|digits| matches!(digits.len(), 3 | 6) && digits.chars().all(|digit| digit.is_ascii_hexdigit()))
}

pub(super) fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

/// A tone's id: as a character's.
fn tone_id(id: &str) -> bool {
    valid_id(id)
}

fn tones(value: Option<&Value>, problems: &mut Vec<String>) -> Vec<Tone> {
    let Some(value) = value else { return Vec::new() };
    let Some(items) = value.as_array() else {
        problems.push(crate::tr!(services::tones_list_of));
        return Vec::new();
    };
    if items.len() > MAX_TONES {
        problems.push(crate::tr!(services::tones_no_more, max = MAX_TONES));
    }
    let mut found: Vec<Tone> = Vec::new();
    for (index, item) in items.iter().enumerate().take(MAX_TONES) {
        let at = format!("tones[{index}]");
        let id = text(item, "id").unwrap_or_default();
        if !tone_id(&id) {
            problems.push(crate::tr!(services::at_id_lowercase, at = at));
            continue;
        }
        if found.iter().any(|tone| tone.id == id) {
            problems.push(crate::tr!(plugins::at_id_id, at = at, id = id));
            continue;
        }
        let title: String = text(item, "title").unwrap_or_else(|| id.clone()).chars().take(40).collect();
        let options: Vec<ToneOption> = match item.get("options").and_then(Value::as_array) {
            Some(options) if (2..=MAX_OPTIONS).contains(&options.len()) => options
                .iter()
                .map(|option| ToneOption {
                    label: text(option, "label").unwrap_or_default().chars().take(30).collect(),
                    line: option.get("line").and_then(Value::as_str).unwrap_or("").trim().to_string(),
                })
                .collect(),
            _ => {
                problems.push(crate::tr!(services::at_options_from, at = at, max = MAX_OPTIONS));
                continue;
            }
        };
        if options.iter().any(|option| option.label.is_empty()) {
            problems.push(crate::tr!(services::at_every_position, at = at));
            continue;
        }
        if options.iter().any(|option| option.line.chars().count() > MAX_LINE) {
            problems.push(crate::tr!(services::at_position_s, at = at, max = MAX_LINE));
            continue;
        }
        let default = match item.get("default") {
            None => 0,
            Some(position) => match position.as_u64().map(|position| position as usize) {
                Some(position) if position < options.len() => position,
                _ => {
                    problems.push(crate::tr!(services::at_default_position, at = at, last = options.len() - 1));
                    continue;
                }
            },
        };
        found.push(Tone { id, title, default, options });
    }
    found
}

/// What the model reads: whole, of at most `MAX_PROMPT` letters.
fn prompt(value: &Value, problems: &mut Vec<String>) -> String {
    let prompt = text(value, "prompt").unwrap_or_default();
    if prompt.is_empty() {
        problems.push(crate::tr!(services::no_prompt));
    } else if prompt.chars().count() > MAX_PROMPT {
        problems.push(crate::tr!(services::prompt_up_to, max = MAX_PROMPT));
    }
    prompt
}

/// Its phrases to listen to before it is chosen.
fn samples(assets: &Path, value: &Value, problems: &mut Vec<String>) -> Vec<Sample> {
    let mut samples = Vec::new();
    match value.get("samples") {
        None => {}
        Some(Value::Array(items)) if items.len() <= MAX_SAMPLES => {
            for (index, item) in items.iter().enumerate() {
                let what = format!("samples[{index}]");
                match asset(assets, item.get("file"), &what, &["opus", "ogg"], MAX_SAMPLE) {
                    Ok(file) => samples.push(Sample {
                        text: text(item, "text").unwrap_or_default().chars().take(200).collect(),
                        file,
                    }),
                    Err(problem) => problems.push(problem),
                }
            }
        }
        Some(_) => problems.push(crate::tr!(services::samples_no_more, max = MAX_SAMPLES)),
    }
    samples
}

/// The voice card that speaks where its own voice cannot.
fn fallback_voice(value: &Value, problems: &mut Vec<String>) -> Option<String> {
    let fallback_voice = text(value, "fallbackVoice");
    if fallback_voice.as_deref().is_some_and(|voice| {
        voice.len() > 100 || !voice.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c))
    }) {
        problems.push(crate::tr!(services::fallbackvoice_voice_card));
    }
    fallback_voice
}

/// Its voice's snapshots by engine; the engines this gateway does not know go to `skipped`.
fn voices(
    assets: &Path,
    value: &Value,
    skipped: &mut Vec<String>,
    problems: &mut Vec<String>,
) -> BTreeMap<String, Snapshot> {
    let mut voices = BTreeMap::new();
    match value.get("voices") {
        None => {}
        Some(Value::Object(by_engine)) => {
            for (engine, snapshot) in by_engine {
                if !KNOWN_ENGINES.contains(&engine.as_str()) {
                    skipped.push(engine.clone());
                    continue;
                }
                match asset(assets, snapshot.get("file"), &format!("voices.{engine}"), &["pt"], MAX_SNAPSHOT) {
                    Ok(file) => {
                        voices.insert(engine.clone(), Snapshot { file, model: text(snapshot, "model") });
                    }
                    Err(problem) => problems.push(problem),
                }
            }
        }
        Some(_) => problems.push(crate::tr!(services::voices_snapshots_by)),
    }
    voices
}

/// The recording its voice is taken from again, and its words.
fn reference(assets: &Path, value: &Value, problems: &mut Vec<String>) -> Option<Reference> {
    let reference = value.get("ref")?;
    let file = asset(assets, reference.get("file"), "ref", &["wav"], MAX_REFERENCE);
    match (file, text(reference, "text")) {
        (Ok(file), Some(words)) => Some(Reference { file, text: words.chars().take(500).collect() }),
        (Err(problem), _) => {
            problems.push(problem);
            None
        }
        (Ok(_), None) => {
            problems.push(crate::tr!(services::ref_text_is));
            None
        }
    }
}

/// The word that wakes the home for it.
fn word(assets: &Path, value: &Value, problems: &mut Vec<String>) -> Option<Word> {
    let word = value.get("word")?;
    let title = text(word, "title").filter(|title| title.chars().count() <= MAX_WORD);
    if title.is_none() {
        problems.push(crate::tr!(services::at_title_word, at = "word"));
    }
    let heard = crate::ear::word::heard(word.get("heard"));
    if heard.is_none() {
        problems.push(crate::tr!(services::at_heard_list, at = "word"));
    }
    let model = asset(assets, word.get("model"), "word.model", &["bin"], MAX_WORD_MODEL);
    let model = model.map_err(|problem| problems.push(problem)).ok();
    Some(Word { title: title?, heard: heard?, model: model? })
}

/// The character in another language: `source` with what this language gives in its place. A tone that puts lines
/// into the prompt needs them all in this language: a Russian line in an English prompt would mix the two.
fn kit(assets: &Path, value: &Value, source: Kit, problems: &mut Vec<String>) -> Kit {
    let mut kit = Kit { prompt: prompt(value, problems), ..source };
    for tone in &mut kit.tones {
        if tone.options.iter().all(|option| option.line.is_empty()) {
            continue;
        }
        let lines = value.get("tones").and_then(|tones| tones.get(&tone.id)).and_then(|tone| tone.get("lines"));
        let lines: Option<Vec<&str>> = lines
            .and_then(Value::as_array)
            .map(|lines| lines.iter().filter_map(Value::as_str).map(str::trim).collect());
        let Some(lines) = lines.filter(|lines| lines.len() == tone.options.len()) else {
            problems.push(crate::tr!(services::kit_tone_lines, id = tone.id, count = tone.options.len()));
            continue;
        };
        if lines.iter().any(|line| line.chars().count() > MAX_LINE) {
            problems.push(crate::tr!(services::at_position_s, at = format!("tones.{}", tone.id), max = MAX_LINE));
            continue;
        }
        for (option, line) in tone.options.iter_mut().zip(lines) {
            option.line = line.to_string();
        }
    }
    if value.get("samples").is_some() {
        kit.samples = samples(assets, value, problems);
    }
    kit.fallback_voice = fallback_voice(value, problems);
    kit.voices = voices(assets, value, &mut Vec::new(), problems);
    kit.reference = reference(assets, value, problems);
    kit.word = word(assets, value, problems);
    kit
}

/// One character of a package, or why it is not one.
fn character(package: &CharacterPackage, value: &Value, index: usize) -> Result<Character, Rejected> {
    let manifest = package;
    let assets = package.assets.clone();
    let local = text(value, "id").filter(|id| valid_id(id));
    let id = format!("{}:{}", manifest.id, local.clone().unwrap_or_else(|| index.to_string()));
    let title: String = text(value, "title").unwrap_or_else(|| manifest.title.clone()).chars().take(80).collect();
    let rejected = |problems: Vec<String>| Rejected {
        id: id.clone(),
        package: manifest.id.clone(),
        version: manifest.version.to_string(),
        title: title.clone(),
        problem: problems.join("; "),
    };
    let mut problems = Vec::new();
    if local.is_none() {
        problems.push(crate::tr!(services::id_lowercase_latin));
    }
    let description = text(value, "description")
        .or_else(|| manifest.description.clone())
        .map(|description| description.chars().take(500).collect());
    let prompt = prompt(value, &mut problems);
    let gender = match text(value, "gender").as_deref() {
        None => None,
        Some("male") => Some(Gender::Male),
        Some("female") => Some(Gender::Female),
        Some("any" | "neutral") => Some(Gender::Any),
        Some(other) => {
            problems.push(crate::tr!(services::gender_other_male, other = other));
            None
        }
    };
    let color = text(value, "color");
    if color.as_deref().is_some_and(|color| !hex_color(color)) {
        problems.push(crate::tr!(services::color_color_like));
    }
    let avatar = match value.get("avatar") {
        None => None,
        // No SVG: a picture that runs script on the panel's origin.
        avatar => match asset(&assets, avatar, "avatar", &["webp", "png"], MAX_AVATAR) {
            Ok(path) => Some(path),
            Err(problem) => {
                problems.push(problem);
                None
            }
        },
    };
    // A picture that does not check out is left out, the character is not.
    let mut left_out = Vec::new();
    let look = look::read(&assets, value.get("look"), &mut left_out);
    for problem in left_out {
        tracing::warn!(target: "characters", "{id} {}: a picture left out — {problem}", manifest.version);
    }
    let tones = tones(value.get("tones"), &mut problems);
    let samples = samples(&assets, value, &mut problems);
    let fallback_voice = fallback_voice(value, &mut problems);
    let mut skipped = Vec::new();
    let voices = voices(&assets, value, &mut skipped, &mut problems);
    let reference = reference(&assets, value, &mut problems);
    let word = word(&assets, value, &mut problems);
    let local_id = local.unwrap_or_default();
    let texts: BTreeMap<String, Value> = package
        .locales
        .iter()
        .filter_map(|(code, characters)| Some((code.clone(), characters.get(&local_id)?.clone())))
        .collect();
    let mut kits = BTreeMap::new();
    for (code, value) in texts.iter().filter(|(_, value)| value.get("prompt").is_some()) {
        let source = Kit {
            prompt: prompt.clone(),
            tones: tones.clone(),
            samples: samples.clone(),
            fallback_voice: None,
            voices: BTreeMap::new(),
            reference: None,
            word: None,
        };
        let mut wrong = Vec::new();
        let kit = kit(&assets, value, source, &mut wrong);
        problems.extend(wrong.into_iter().map(|problem| format!("locales.{code}: {problem}")));
        kits.insert(code.clone(), kit);
    }
    let voice_origin = text(value, "voiceOrigin");
    let brings = |value: &Value| value.get("voices").is_some() || value.get("ref").is_some();
    let speaks = brings(value) || texts.values().any(brings);
    match voice_origin.as_deref() {
        // `unknown`: no one checked whose it is — only from an own source or by hand (docs/plans/custom-feeds.md); the
        // panel says so beside the character.
        Some("synthetic" | "consent" | "unknown") => {}
        Some(other) => problems.push(crate::tr!(services::voiceorigin_other_synthetic, other = other)),
        // A voice of someone who never agreed is not taken: whose it is must be said.
        None if speaks => problems.push(crate::tr!(services::voiceorigin_synthetic_voice)),
        None => {}
    }
    if !problems.is_empty() {
        return Err(rejected(problems));
    }
    Ok(Character {
        id,
        local: local_id,
        package: manifest.id.clone(),
        version: manifest.version.to_string(),
        license: manifest.license.clone(),
        title,
        description,
        gender,
        color,
        avatar,
        look,
        prompt,
        tones,
        samples,
        fallback_voice,
        voices,
        skipped,
        reference,
        word,
        voice_origin,
        assets,
        source: package.source.clone(),
        texts,
        kits,
    })
}

/// A package of the kind `character` as the characters read it: its manifest's words and its assets' folder
/// (src/plugins gives it — the installed packages are a floor above).
#[derive(Debug, Clone)]
pub struct CharacterPackage {
    pub id: String,
    pub version: String,
    pub title: String,
    pub description: Option<String>,
    pub license: Option<String>,
    /// `contributes.characters`, as the manifest has it.
    pub characters: Option<Value>,
    /// The package's `assets/`.
    pub assets: std::path::PathBuf,
    /// The language of its own texts.
    pub source: String,
    /// Its characters' texts in other languages: by code, by character id (`locales.<code>.characters`).
    pub locales: BTreeMap<String, BTreeMap<String, Value>>,
}

/// The installed packages, as the characters service reads its characters from them (src/plugins: the host).
pub trait CharacterPackages: Send + Sync {
    /// The packages read again from disk.
    fn rescan(&self);
    /// The character packages visible now.
    fn visible(&self) -> Vec<CharacterPackage>;
    /// The character packages their feeds hide.
    fn hidden(&self) -> Vec<CharacterPackage>;
    /// Whether a package came signed from its feed.
    fn verified(&self, package: &str) -> bool;
    /// The languages to show the characters' texts in, best first (`locale::preferences`).
    fn preferences(&self) -> Vec<String> {
        Vec::new()
    }
    /// `character` (`<package>:<character>`, or a built-in one) answers from now on, and the word that wakes the home
    /// follows it: its own one, else the home's (src/plugins/words.rs). A word the person switched off stays off. The
    /// word it is called by now, if one of ours listens for it.
    fn word_follows<'a>(&'a self, _character: &'a str) -> futures::future::BoxFuture<'a, Option<String>> {
        Box::pin(std::future::ready(None))
    }
}

/// The characters of a package of the kind `character`: each checked, or why not.
pub fn read(package: &CharacterPackage) -> Vec<Result<Character, Rejected>> {
    let manifest = package;
    let whole = |problem: String| {
        vec![Err(Rejected {
            id: manifest.id.clone(),
            package: manifest.id.clone(),
            version: manifest.version.to_string(),
            title: manifest.title.clone(),
            problem: problem.to_string(),
        })]
    };
    let Some(list) = manifest.characters.as_ref() else {
        return whole(crate::tr!(services::no_contributes_characters));
    };
    let Some(items) = list.as_array().filter(|items| !items.is_empty()) else {
        return whole(crate::tr!(services::contributes_characters_non));
    };
    let mut found: Vec<Result<Character, Rejected>> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let mut checked = if index >= MAX_CHARACTERS {
            let id = format!("{}:{index}", manifest.id);
            Err(Rejected {
                id,
                package: manifest.id.clone(),
                version: manifest.version.to_string(),
                title: manifest.title.clone(),
                problem: crate::tr!(services::no_more_than_max_characters, max = MAX_CHARACTERS),
            })
        } else {
            character(package, item, index)
        };
        let id = match &checked {
            Ok(character) => character.id.clone(),
            Err(rejected) => rejected.id.clone(),
        };
        let twice = found.iter().any(|known| match known {
            Ok(known) => known.id == id,
            Err(known) => known.id == id,
        });
        if twice {
            checked = Err(Rejected {
                id: format!("{id}#{index}"),
                package: manifest.id.clone(),
                version: manifest.version.to_string(),
                title: manifest.title.clone(),
                problem: crate::tr!(services::character_id_twice, id = id),
            });
        }
        found.push(checked);
    }
    found
}
