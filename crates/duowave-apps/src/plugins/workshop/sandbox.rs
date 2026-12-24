//! The workshop's sandbox: a draft's code in QuickJS with a stand-in `host` — its store in memory, its speech written
//! down, its network only to the manifest's hosts (checked as for a plugin that is on), its log collected. What the
//! station is known not to play is said as a warning (docs/plans/plugins.md, «Проверка вживую»): streams over http,
//! AAC.
//!
//! **The example** (docs/plans/voice-creation.md, «Пример вместо своих данных»): before the person's «да» a draft
//! never reaches the network. Its agent writes `examples.json` — stand-in answers of the network — and a run in the
//! example's mode takes each `fetch` from there by the start of its address; one the example lacks fails with «нет
//! примера для …», and nothing goes out. The desk's tile and «Примерка» run so; the plain settings a person gave
//! («Показывать: 3») go with it, the private ones never.
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::plugins::controller::{theme_form, JournalLine};
use crate::plugins::host_api::fetch_checked;
use crate::plugins::manifest::{self, Manifest, PackageKind, Runtime};
use crate::plugins::media::{kind_for, media_items};
use crate::plugins::phrases::REQUEST;
use crate::plugins::quickjs::QuickJs;
use crate::plugins::registry::MAX_CODE;
use crate::plugins::runtime::{CallKind, HostApi, PluginCode, PluginInstance, PluginRuntime};
use crate::utils::time::now_iso;

/// What the sandbox shows of a link: where the media goes in the sandbox (no real station).
const SANDBOX_MEDIA: &str = "http://<шлюз>/media";

/// The draft's example: stand-in answers of the network, at its root.
pub const EXAMPLES: &str = "examples.json";
/// An example's file at most this big: it is read for every run of the tile.
const MAX_EXAMPLES: u64 = 512 * 1024;

/// How a run reads the world: the real network to the manifest's hosts (the workshop's «Запустить»), or the draft's
/// example and never the network; with the plain settings given over the defaults.
#[derive(Debug, Clone, Default)]
pub struct Trying {
    pub example: bool,
    /// Plain settings only, checked against the manifest (`Workshop::plain_settings`).
    pub settings: Map<String, Value>,
}

impl Trying {
    pub fn example() -> Trying {
        Trying { example: true, settings: Map::new() }
    }
}

/// `examples.json`: `{ "fetch": [ { "url": "https://…", "status": 200, "json": … } ],
/// "bus": [ { "to": "system/smart-home", "handle": "devices", "result": … } ] }` — the network's answers, and the
/// answers of other participants of the bus, which the sandbox has none of.
#[derive(Debug, Clone, Default, serde::Deserialize)]
struct Examples {
    #[serde(default)]
    fetch: Vec<FetchExample>,
    #[serde(default)]
    bus: Vec<BusExample>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct BusExample {
    to: String,
    handle: String,
    #[serde(default)]
    result: Value,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct FetchExample {
    /// The start of the addresses it answers; the longest that fits wins.
    url: String,
    /// GET, POST…; none — any.
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    status: Option<u16>,
    #[serde(default)]
    headers: Option<Map<String, Value>>,
    /// The answer as JSON, or as text.
    #[serde(default)]
    json: Option<Value>,
    #[serde(default)]
    text: Option<String>,
}

impl Examples {
    /// The example of a draft; none when there is no file, an error when it does not read.
    fn read(folder: &Path) -> Result<Option<Examples>, String> {
        let file = folder.join(EXAMPLES);
        match std::fs::metadata(&file) {
            Err(_) => return Ok(None),
            Ok(meta) if meta.len() > MAX_EXAMPLES => {
                return Err(crate::tr!(
                    plugins::examples_is_larger,
                    EXAMPLES = EXAMPLES,
                    max_examples = MAX_EXAMPLES / 1024
                ));
            }
            Ok(_) => {}
        }
        let text = std::fs::read_to_string(&file)
            .map_err(|error| crate::tr!(plugins::examples_cannot_be, EXAMPLES = EXAMPLES, error = error))?;
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| crate::tr!(plugins::examples_cannot_be, EXAMPLES = EXAMPLES, error = error))
    }

    /// The network's answer from the example, as `fetch_checked` gives it: the address checked against the rights
    /// first, then the longest start that fits. Nothing goes out.
    fn answer(&self, hosts: &[String], request: &Value) -> Result<Value, String> {
        let text = request.get("url").and_then(Value::as_str).unwrap_or_default();
        let url = crate::plugins::host_api::checked_url(hosts, text)?;
        let method = request.get("method").and_then(Value::as_str).unwrap_or("GET").to_ascii_uppercase();
        let found = self
            .fetch
            .iter()
            .filter(|example| url.as_str().starts_with(example.url.as_str()) || text.starts_with(example.url.as_str()))
            .filter(|example| example.method.as_deref().is_none_or(|wanted| wanted.eq_ignore_ascii_case(&method)))
            .max_by_key(|example| example.url.len())
            .ok_or_else(|| {
                crate::tr!(
                    plugins::no_example_for,
                    list = text.chars().take(200).collect::<String>(),
                    EXAMPLES = EXAMPLES
                )
            })?;
        let body = match (&found.json, &found.text) {
            (Some(json), _) => json.to_string(),
            (None, Some(text)) => text.clone(),
            (None, None) => String::new(),
        };
        let mut headers = found.headers.clone().unwrap_or_default();
        if found.json.is_some() && !headers.keys().any(|name| name.eq_ignore_ascii_case("content-type")) {
            headers.insert("content-type".into(), json!("application/json"));
        }
        Ok(json!({ "status": found.status.unwrap_or(200), "url": url.as_str(), "headers": headers, "body": body }))
    }
}

/// A stand-in `host` for a draft.
struct SandboxHost {
    manifest: Arc<Manifest>,
    kv: Arc<Mutex<Map<String, Value>>>,
    log: Arc<Mutex<Vec<JournalLine>>>,
    said: Arc<Mutex<Vec<String>>>,
    handle: Option<tokio::runtime::Handle>,
    /// Its settings: the defaults, the plain ones given over them.
    settings: Map<String, Value>,
    /// The example's mode: the network's answers from here, never from the network.
    examples: Option<Arc<Examples>>,
    /// The bus's answers from the example in any mode: the sandbox has no bus.
    bus: Vec<BusExample>,
}

/// The draft's own folder in the sandbox: kept in its `kv` under this mark, as long as the draft's `kv` lives.
const FOLDER: &str = "\u{1}folder:";

impl SandboxHost {
    /// Its own store: always its own (Host API 2).
    fn kv_allowed(&self) -> Result<(), String> {
        Ok(())
    }

    /// Whether the draft asked to reach `to` in its manifest: the sandbox's whole bus is what it asked for.
    fn reaches(&self, to: &str) -> Result<(), String> {
        if self.manifest.asks(to) > crate::bus::Level::None {
            Ok(())
        } else {
            Err(crate::tr!(plugins::no_such_thing, to = to))
        }
    }

    /// A path in the draft's own folder: `tmp/a.txt`, or `files/app/<id>/…`; the household's folders are not here.
    fn own_path(&self, at: &str) -> Result<String, String> {
        let own = format!("files/app/{}/", self.manifest.id);
        let path = match at.strip_prefix(&own) {
            Some(rest) => rest.to_string(),
            None if at.starts_with("files/") => return Err(crate::tr!(plugins::sandbox_has_only, at = at)),
            None => at.trim_matches('/').to_string(),
        };
        if path.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
            return Err(crate::tr!(plugins::path_at_cannot, at = at));
        }
        Ok(path)
    }

    fn folder(&self, name: &str, input: &Value) -> Result<Value, String> {
        let at = input.get("at").and_then(Value::as_str).unwrap_or_default();
        // A folder of the home folder (docs/plans/shared-folders.md): the sandbox has none — it answers from the
        // example (`examples.json`, «bus»: `{to: "files/home/Photos", handle: "list", result}`), for what the draft asked.
        let own = format!("files/app/{}", self.manifest.id);
        if at.starts_with("files/") && at != own && !at.starts_with(&format!("{own}/")) {
            let handle = name.trim_start_matches("folders.");
            if self.manifest.asks(at) == crate::bus::Level::None {
                return Err(crate::tr!(plugins::no_such_thing_at, at = at));
            }
            return self
                .bus
                .iter()
                .find(|example| example.to == at && example.handle == handle)
                .map(|example| {
                    self.note("files", crate::tr!(plugins::at_handle_from, at = at, handle = handle));
                    example.result.clone()
                })
                .ok_or_else(|| crate::tr!(plugins::fitting_has_no, at = at, handle = handle, EXAMPLES = EXAMPLES));
        }
        let mut kv = self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if name == "folders.list" {
            let base = if at.is_empty() { String::new() } else { format!("{}/", self.own_path(at)?) };
            let mut items: Vec<Value> = Vec::new();
            for (key, value) in kv.iter() {
                let Some(rest) = key.strip_prefix(FOLDER).and_then(|path| path.strip_prefix(&base)) else { continue };
                let (first, deeper) = rest.split_once('/').map_or((rest, false), |(first, _)| (first, true));
                if items.iter().any(|item| item["name"] == first) {
                    continue;
                }
                let size = value.get("size").and_then(Value::as_u64).unwrap_or(0);
                items.push(json!({ "name": first, "folder": deeper, "size": if deeper { 0 } else { size } }));
            }
            return Ok(json!({ "items": items }));
        }
        let path = self.own_path(at)?;
        let key = format!("{FOLDER}{path}");
        match name {
            "folders.write" => {
                let (text, base64) =
                    (input.get("text").and_then(Value::as_str), input.get("base64").and_then(Value::as_str));
                let size = text.map(str::len).or_else(|| base64.map(|b| b.len() * 3 / 4)).unwrap_or(0);
                kv.insert(key, json!({ "text": text, "base64": base64, "size": size }));
                Ok(json!({ "at": format!("files/app/{}/{path}", self.manifest.id), "size": size }))
            }
            "folders.read" => {
                let file = kv.get(&key).ok_or_else(|| crate::tr!(plugins::no_such_thing_at_2, at = at))?;
                Ok(json!({ "text": file.get("text"), "base64": file.get("base64"), "size": file.get("size") }))
            }
            "folders.stat" => match kv.get(&key) {
                Some(file) => Ok(json!({ "size": file.get("size"), "folder": false })),
                None if kv.keys().any(|known| known.starts_with(&format!("{key}/"))) => Ok(json!({ "folder": true })),
                None => Err(crate::tr!(plugins::no_such_thing_at_2, at = at)),
            },
            "folders.remove" => {
                let inside = format!("{key}/");
                let before = kv.len();
                kv.retain(|known, _| *known != key && !known.starts_with(&inside));
                Ok(json!({ "removed": kv.len() < before, "bin": false }))
            }
            "folders.move" => {
                let to = input.get("to").and_then(Value::as_str).unwrap_or_default();
                let target = format!("{FOLDER}{}", self.own_path(to)?);
                let file = kv.remove(&key).ok_or_else(|| crate::tr!(plugins::no_such_thing_at_2, at = at))?;
                kv.insert(target, file);
                Ok(json!({ "moved": true }))
            }
            "folders.mkdir" => Ok(json!({ "made": true })),
            other => Err(crate::tr!(plugins::no_function_other, other = other)),
        }
    }

    fn note(&self, level: &str, message: String) {
        let mut log = self.log.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if log.len() < 200 {
            log.push(JournalLine {
                at: now_iso(),
                level: level.to_string(),
                message: message.chars().take(1000).collect(),
            });
        }
    }
}

impl HostApi for SandboxHost {
    fn fetch(&self, request: Value) -> BoxFuture<'static, Result<Value, String>> {
        let url = request.get("url").and_then(Value::as_str).unwrap_or_default().to_string();
        if let Some(examples) = &self.examples {
            self.note("net", crate::tr!(plugins::fetch_list_from, list = url.chars().take(200).collect::<String>()));
            let answer = examples.answer(&self.manifest.hosts(), &request);
            return Box::pin(async move { answer });
        }
        self.note("net", format!("fetch {}", url.chars().take(200).collect::<String>()));
        fetch_checked(self.manifest.hosts(), &request, self.handle.clone())
    }

    fn kv_get(&self, key: &str) -> Result<Option<Value>, String> {
        self.kv_allowed()?;
        Ok(self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(key).cloned())
    }

    fn kv_set(&self, key: &str, value: Value) -> Result<(), String> {
        self.kv_allowed()?;
        if key.is_empty() || key.len() > 200 {
            return Err(crate::tr!(plugins::key_from_1_to));
        }
        if value.to_string().len() > 64 * 1024 {
            return Err(crate::tr!(plugins::value_is_larger_than));
        }
        self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key.to_string(), value);
        Ok(())
    }

    fn kv_delete(&self, key: &str) -> Result<(), String> {
        self.kv_allowed()?;
        self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(key);
        Ok(())
    }

    fn kv_keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        self.kv_allowed()?;
        let kv = self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(kv.keys().filter(|key| key.starts_with(prefix) && !key.starts_with(FOLDER)).cloned().collect())
    }

    /// The count its row would carry goes to the report; whether such a person is at home the sandbox does not know.
    fn badge(&self, count: Value, person: Option<Value>) -> Result<(), String> {
        let (count, person) = crate::plugins::badges::read(&count, person.as_ref())?;
        self.note(
            "badge",
            match person {
                None => crate::tr!(plugins::badge_would, count = count),
                Some(person) => crate::tr!(plugins::badge_would_person, count = count, person = person),
            },
        );
        Ok(())
    }

    /// Speech without a request is a letter to `system/voice`: what was said goes to the report.
    fn say(&self, text: String, _device: Option<String>) -> BoxFuture<'static, Result<bool, String>> {
        let allowed = self.reaches("system/voice");
        let said = self.said.clone();
        Box::pin(async move {
            allowed?;
            said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(text);
            Ok(true)
        })
    }

    fn settings(&self) -> Map<String, Value> {
        self.settings.clone()
    }

    fn log(&self, level: &str, message: &str) {
        self.note(level, message.to_string());
    }

    /// Host API 2: letters on the bus and the own folder. The sandbox has no bus: what the draft asked for answers from
    /// the example (`examples.json`, «bus»), the gateway's own services say in the journal what they would do, the
    /// schedule is checked as the gateway checks it and set nowhere; the own folder lives in the draft's `kv`.
    fn call(&self, name: &str, input: Value) -> BoxFuture<'static, Result<Value, String>> {
        use crate::plugins::schedule;
        let field = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        // The device's state is this machine's own reading and harmless to read: the fitting shows the real numbers
        // and a graph that grows (an example in examples.json, «bus», answers in its stead).
        if name == "bus.call" && field("to") == crate::operations::device_state::ADDRESS {
            const DEVICE: &str = crate::operations::device_state::ADDRESS;
            let handle = field("handle");
            let example =
                self.bus.iter().find(|example| example.to == DEVICE && example.handle == handle).map(|example| {
                    self.note("bus", crate::tr!(plugins::to_handle_from, to = DEVICE, handle = handle));
                    example.result.clone()
                });
            let allowed = self.reaches(DEVICE);
            let letter = input.get("input").cloned().unwrap_or(Value::Null);
            return Box::pin(async move {
                allowed?;
                match example {
                    Some(result) => Ok(result),
                    None => crate::operations::device_state::shared().answer(&handle, &letter).await,
                }
            });
        }
        let answer = match name {
            "bus.call" => {
                let (to, handle) = (field("to"), field("handle"));
                let letter = input.get("input").cloned().unwrap_or(Value::Null);
                self.reaches(&to).and_then(|()| match (to.as_str(), handle.as_str()) {
                    ("system/voice", "say") => {
                        let text = letter.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
                        self.said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(text);
                        Ok(Value::Bool(true))
                    }
                    ("system/notify", "send") => {
                        let text = letter.get("text").and_then(Value::as_str).unwrap_or_default();
                        self.note("notify", crate::tr!(plugins::would_send_to, text = text));
                        Ok(Value::Bool(true))
                    }
                    ("system/schedule", "set") => {
                        schedule::try_task(&letter, &self.manifest.permissions).inspect(|set| {
                            self.note("schedule", crate::tr!(plugins::would_be_set, set = set, letter = letter))
                        })
                    }
                    ("system/schedule", "list") => Ok(Value::Array(Vec::new())),
                    ("system/schedule", "cancel") => Ok(Value::Bool(false)),
                    ("system/schedule", "parse") => {
                        Ok(schedule::parse_now(letter.get("text").and_then(Value::as_str).unwrap_or_default()))
                    }
                    _ => self
                        .bus
                        .iter()
                        .find(|example| example.to == to && example.handle == handle)
                        .map(|example| {
                            self.note("bus", crate::tr!(plugins::to_handle_from, to = to, handle = handle));
                            example.result.clone()
                        })
                        .ok_or_else(|| {
                            crate::tr!(plugins::sandbox_has_no, to = to, handle = handle, EXAMPLES = EXAMPLES)
                        }),
                })
            }
            "bus.ask" => {
                let to = field("to");
                self.reaches(&to).and_then(|()| {
                    self.bus
                        .iter()
                        .find(|example| example.to == to && example.handle == "ask")
                        .map(|example| example.result.clone())
                        .ok_or_else(|| crate::tr!(plugins::sandbox_has_no_bus, to = to, EXAMPLES = EXAMPLES))
                })
            }
            "bus.tell" => {
                let event = field("event");
                if self.manifest.contributes.bus.emits.contains(&event) {
                    self.note("bus", crate::tr!(plugins::would_tell_news, event = event));
                    Ok(Value::Bool(true))
                } else {
                    Err(crate::tr!(plugins::news_event_is, event = event))
                }
            }
            "bus.list" => Ok(Value::Array(
                self.manifest
                    .permissions
                    .iter()
                    .filter_map(|permission| match permission {
                        crate::plugins::manifest::Permission::Bus { pattern, .. } => {
                            Some(json!({ "address": pattern.as_str(), "title": pattern.as_str(), "handles": [] }))
                        }
                        _ => None,
                    })
                    .collect(),
            )),
            "folders.download" => {
                let url = field("url");
                let host =
                    url::Url::parse(&url).ok().and_then(|url| url.host_str().map(str::to_string)).unwrap_or_default();
                if !crate::plugins::manifest::host_allowed(&self.manifest.hosts(), &host) {
                    Err(crate::tr!(plugins::host_host_is_not, host = host))
                } else {
                    self.note("files", crate::tr!(plugins::would_download_picture, url = url));
                    Ok(json!({ "name": input.get("name").cloned().unwrap_or(Value::Null), "size": 0, "type": "?" }))
                }
            }
            folder if folder.starts_with("folders.") => self.folder(folder, &input),
            other => Err(crate::tr!(plugins::no_function_other_with, other = other)),
        };
        Box::pin(async move { answer })
    }
}

/// «Проверить».
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    /// Installable: the manifest reads, the code loads, every handler is there.
    pub ok: bool,
    pub kind: Option<PackageKind>,
    pub version: Option<String>,
    /// The manifest's problems.
    pub manifest: Vec<String>,
    /// Why the code did not load.
    pub code: Option<String>,
    pub exports: Vec<String>,
    /// Handlers the manifest names and the code does not export.
    pub missing: Vec<String>,
    /// What the station is known to do with it, and other advice.
    pub warnings: Vec<String>,
    /// Languages (docs/plans/i18n.md): what is not translated yet — advice to the author, not a fault.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// The parts the draft's cards name and the kit does not have (docs/plans/widgets-apps.md, §1): the Workshop
    /// writes each as `kit.missing`, and the warnings tell the builder to make a window instead.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kit_missing: Vec<KitMissing>,
    /// The look each card wore on the example (its `look`, or none — in the theme): the Workshop keeps it as
    /// `look.made`, so a later build reads what the home's things look like (workshop/home.rs).
    #[serde(skip)]
    pub looks: Vec<CardLook>,
    pub ms: u64,
}

/// A card's look as the check saw it on the example.
#[derive(Debug, Clone, PartialEq)]
pub struct CardLook {
    /// The card's id in `contributes.panel.cards`.
    pub card: String,
    /// Its `look`; None — drawn in the theme.
    pub look: Option<Value>,
}

/// A part a draft's card named and the kit does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KitMissing {
    /// The card's id in `contributes.panel.cards`.
    pub card: String,
    /// The field the card named.
    pub part: String,
}

/// «Запустить».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    /// It ran on the draft's example: nothing went to the network.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub example: bool,
    pub ok: bool,
    pub result: Value,
    pub error: Option<String>,
    pub log: Vec<JournalLine>,
    /// What it would have said aloud (`host.voice.say`).
    pub said: Vec<String>,
    pub kv: Map<String, Value>,
    pub ms: u64,
}

/// What the station would get: speech, what plays, whether it listens on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayView {
    pub title: String,
    pub url: String,
    pub format: String,
    pub r#type: String,
}

/// «Прогнать фразу».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhraseReport {
    /// It ran on the draft's example: nothing went to the network.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub example: bool,
    pub text: String,
    /// The words as the router matches them.
    pub normalized: String,
    /// The phrase of the manifest that took them; none: the plugin does not hear them.
    pub matched: Option<String>,
    pub handler: Option<String>,
    pub capability: Option<String>,
    pub slots: Map<String, Value>,
    pub answer: Value,
    pub speech: Option<String>,
    pub play: Vec<PlayView>,
    pub listen: bool,
    /// It let the words go (null): the built-in skill of the same capability answers, if there is one.
    pub let_go: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub log: Vec<JournalLine>,
    pub said: Vec<String>,
    pub ms: u64,
}

/// What the station is known not to play, and what plugins cannot do, as warnings on the code.
/// Languages (docs/plans/i18n.md): an app speaks the household's languages from the start — Russian and English at
/// least, the household's own when it is another. What is said: a language missing from `languages`, a language with
/// no translation of the manifest's texts, a setting or schedule left untranslated, people's words in the code with
/// no dictionary.
pub fn language_warnings(manifest: &Manifest, source: Option<&str>, household: Option<&str>) -> Vec<String> {
    let mut warnings = Vec::new();
    if manifest.kind == PackageKind::Theme {
        return warnings;
    }
    let speaks = |code: &str| manifest.languages.iter().any(|language| language == code);
    for code in ["ru", "en"].into_iter().chain(household) {
        if !speaks(code) {
            warnings.push(crate::tr!(plugins::languages_app_does, code = code));
        }
    }
    for code in manifest.languages.iter().skip(1) {
        let Some(texts) = manifest.locales.get(code) else {
            warnings.push(crate::tr!(plugins::languages_code_is, code = code));
            continue;
        };
        let mut missing: Vec<String> = Vec::new();
        if texts.title.is_none() {
            missing.push("title".into());
        }
        if manifest.description.is_some() && texts.description.is_none() {
            missing.push("description".into());
        }
        for setting in &manifest.settings {
            if texts.settings.get(&setting.key).is_none_or(|texts| texts.title.is_none()) {
                missing.push(format!("settings.{}", setting.key));
            }
        }
        for card in manifest.cards_in(&[]) {
            let id = card.get("id").and_then(Value::as_str).unwrap_or_default();
            if !texts.cards.contains_key(id) {
                missing.push(format!("cards.{id}"));
            }
        }
        for schedule in &manifest.contributes.schedules {
            if !texts.schedules.contains_key(&schedule.id) {
                missing.push(format!("schedules.{}", schedule.id));
            }
        }
        if !missing.is_empty() {
            warnings.push(crate::tr!(plugins::languages_locales_code, code = code, missing = missing.join(", ")));
        }
    }
    // People's words straight in the code: a string literal with letters of another alphabet than the ASCII one, and
    // no `host.i18n` to pick it by the language.
    if let Some(source) = source {
        let worded = source.lines().any(|line| {
            let code = line.trim_start();
            !code.starts_with("//")
                && !code.starts_with('*')
                && code.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
        });
        if worded && !source.contains("host.i18n") {
            warnings.push(crate::tr!(plugins::languages_backend_js));
        }
    }
    warnings
}

/// Keys (docs/plans/app-key-rights.md): a secret of an app that reaches the network names its rights as the service
/// does, and the code says the hub's words on a refusal (`r.refused.text`) instead of its own guess.
pub fn key_warnings(manifest: &Manifest, source: Option<&str>) -> Vec<String> {
    let mut warnings = Vec::new();
    if manifest.hosts().is_empty() {
        return warnings;
    }
    for setting in manifest.settings.iter().filter(|setting| setting.secret && setting.needs.is_none()) {
        warnings.push(crate::tr!(plugins::key_title_no, title = setting.title));
    }
    let has_secret = manifest.settings.iter().any(|setting| setting.secret);
    if let Some(source) = source.filter(|_| has_secret) {
        if (source.contains("401") || source.contains("403")) && !source.contains("refused") {
            warnings.push(crate::tr!(plugins::key_refusal_code));
        }
    }
    warnings
}

pub fn code_warnings(source: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    if source.contains("\"http://") || source.contains("'http://") || source.contains("`http://") {
        warnings.push(crate::tr!(plugins::http_link_speaker));
    }
    let lower = source.to_ascii_lowercase();
    if lower.contains(".aac") || lower.contains("aacp") {
        warnings.push(crate::tr!(plugins::speaker_does_not));
    }
    if source.contains("setTimeout") || source.contains("setInterval") {
        warnings.push(crate::tr!(plugins::there_is_no_settimeout));
    }
    if source.lines().any(|line| line.trim_start().starts_with("import ")) {
        warnings.push(crate::tr!(plugins::import_is_not));
    }
    let mut unawaited: Vec<(String, Vec<usize>)> = Vec::new();
    for (name, line) in unawaited_calls(source) {
        match unawaited.iter_mut().find(|(known, _)| *known == name) {
            Some((_, lines)) => lines.push(line),
            None => unawaited.push((name, vec![line])),
        }
    }
    if !unawaited.is_empty() {
        let calls: Vec<String> = unawaited
            .iter()
            .map(|(name, lines)| {
                let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
                crate::tr!(plugins::name_line_lines, name = name, lines = lines.join(", "))
            })
            .collect();
        warnings.push(crate::tr!(plugins::gateway_call_without, calls = calls.join("; ")));
    }
    warnings
}

/// A wait for the network longer than a quick call has (a phrase, a tool, a card: 2 s, the network included —
/// `CallKind::limit`) in an app with no background to do it in: the call is cut before the answer, and whatever it
/// meant to keep in `kv` is never kept — every next call fails the same. A slow service goes in a rhythm
/// (`contributes.schedules`, 30 s), and the quick functions read what it kept.
fn slow_network_warning(manifest: &Manifest, source: &str) -> Option<String> {
    let quick = CallKind::Tool.limit().as_millis() as u64;
    let contributes = &manifest.contributes;
    let has_quick = !contributes.intents.is_empty()
        || !contributes.tools.is_empty()
        || !crate::bus::providers::apps::panel_calls(manifest).is_empty();
    let has_background = !contributes.schedules.is_empty() || source.contains("system/schedule");
    if !has_quick || has_background || !source.contains("host.http.fetch") {
        return None;
    }
    let pattern = regex::Regex::new(r"timeoutMs\s*:\s*(\d+)").expect("the pattern compiles");
    let lines: Vec<String> = source
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//"))
        .filter(|(_, line)| pattern.captures_iter(line).any(|found| found[1].parse::<u64>().is_ok_and(|ms| ms > quick)))
        .map(|(index, _)| (index + 1).to_string())
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(crate::tr!(plugins::network_waits_longer, lines = lines.join(", ")))
}

/// Host calls that answer with a promise (`host.http.fetch`, `host.bus.*`, `host.files.*`) left as a statement or a
/// value without `await`, with their lines: the function answers before they end. Read by what stands before each
/// call on its line; a call handed on (`return`, `=>`, an argument, an element of `Promise.all`'s array) is awaited
/// where it goes.
fn unawaited_calls(source: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for (number, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") || trimmed.ends_with(',')
        {
            continue;
        }
        for (at, _) in line.match_indices("host.") {
            if line[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.'))
            {
                continue;
            }
            let rest = &line[at + "host.".len()..];
            let name = if rest.starts_with("http.fetch") {
                "http.fetch".to_string()
            } else if let Some(part) = ["bus.", "files."].into_iter().find(|part| rest.starts_with(part)) {
                let method: String =
                    rest[part.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if method.is_empty() {
                    continue;
                }
                format!("{part}{method}")
            } else {
                continue;
            };
            if !rest[name.len()..].trim_start().starts_with('(') {
                continue;
            }
            let before = line[..at].trim_end();
            let assigned = before.ends_with('=') && !["==", "!=", "<=", ">="].iter().any(|op| before.ends_with(op));
            let statement = before.is_empty() || [";", "{", "}", ")", "else"].iter().any(|end| before.ends_with(end));
            if statement || assigned {
                found.push((format!("host.{name}"), number + 1));
            }
        }
    }
    found
}

/// What the workshop says of a draft with pictures while the gateway runs on the station (the owner, 12.11.2026:
/// «предупреждать об этом в мастерской, когда мы понимаем, что мы на колонке»).
pub fn station_warnings(folder: &Path) -> Vec<String> {
    let Ok((manifest, source)) = read_draft(folder) else { return Vec::new() };
    let pictures =
        source.as_ref().is_some_and(|source| source.contains("host.files.") || source.contains("files.download"));
    if !pictures || manifest.prefer_home {
        return Vec::new();
    }
    vec![crate::tr!(plugins::hub_is_on)]
}

/// What a link of an item says about the station.
fn link_warnings(play: &[PlayView]) -> Vec<String> {
    let mut warnings = Vec::new();
    for item in play {
        if item.url.starts_with("http://") && !item.url.starts_with(SANDBOX_MEDIA) {
            warnings.push(crate::tr!(plugins::item_http_link, item = item.title));
        }
        let path = item.url.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        if path.ends_with(".aac") || path.ends_with(".aacp") {
            warnings.push(crate::tr!(plugins::item_aac_speaker, item = item.title));
        }
    }
    warnings
}

/// The draft's manifest and code, read.
pub(super) fn read_draft(folder: &Path) -> Result<(Manifest, Option<String>), Vec<String>> {
    let text = std::fs::read_to_string(folder.join("manifest.json"))
        .map_err(|_| vec![crate::tr!(plugins::no_manifest_json)])?;
    let manifest = manifest::parse(&text).map_err(|error| error.problems)?;
    let code = folder.join("backend.js");
    let source = match std::fs::metadata(&code) {
        Ok(meta) if meta.len() > MAX_CODE => {
            return Err(vec![crate::tr!(plugins::backend_js_is_larger, max_code = MAX_CODE / 1024)])
        }
        Ok(_) => Some(
            std::fs::read_to_string(&code)
                .map_err(|error| vec![crate::tr!(plugins::backend_js_cannot, error = error)])?,
        ),
        Err(_) => None,
    };
    Ok((manifest, source))
}

fn handlers(manifest: &Manifest) -> Vec<String> {
    let contributes = &manifest.contributes;
    let mut names: Vec<String> = contributes
        .intents
        .iter()
        .map(|intent| intent.handler.clone())
        .chain(contributes.tools.iter().map(|tool| tool.handler.clone()))
        .chain(contributes.media.iter().map(|media| media.handler.clone()))
        .chain(contributes.events.iter().map(|event| event.handler.clone()))
        .chain(contributes.schedules.iter().filter_map(|rhythm| rhythm.then.handler.clone()))
        .collect();
    if let Some(calls) = contributes.panel.as_ref().and_then(|panel| panel.get("calls")).and_then(Value::as_array) {
        names.extend(calls.iter().filter_map(Value::as_str).map(str::to_string));
    }
    names.sort();
    names.dedup();
    names
}

struct Started {
    instance: Arc<dyn PluginInstance>,
    log: Arc<Mutex<Vec<JournalLine>>>,
    said: Arc<Mutex<Vec<String>>>,
}

/// The draft's engine and its code: QuickJS for backend.js, wasmi for backend.wasm, an MCP server by its address.
fn engine(
    folder: &Path,
    id: &str,
    manifest: &Manifest,
    source: Option<String>,
) -> Result<(Arc<dyn PluginRuntime>, PluginCode), String> {
    let mut code = PluginCode {
        id: id.to_string(),
        version: manifest.version.to_string(),
        memory_mb: manifest.budget.memory_mb,
        hosts: manifest.hosts(),
        endpoint: manifest.mcp_url.clone(),
        ..PluginCode::default()
    };
    match manifest.runtime {
        Runtime::Js => {
            code.source = source.ok_or_else(|| crate::tr!(plugins::no_backend_js))?;
            Ok((Arc::new(QuickJs), code))
        }
        #[cfg(feature = "wasm")]
        Runtime::Wasm => {
            code.bytes =
                std::fs::read(folder.join("backend.wasm")).map_err(|_| crate::tr!(plugins::no_backend_wasm))?;
            Ok((Arc::new(crate::plugins::wasm::Wasm), code))
        }
        #[cfg(not(feature = "wasm"))]
        Runtime::Wasm => {
            let _ = folder;
            Err(crate::tr!(plugins::this_duowave_build_has))
        }
        Runtime::Mcp => Ok((Arc::new(crate::plugins::mcp_runtime::McpRuntime), code)),
        Runtime::Process | Runtime::Node => Err(crate::tr!(plugins::app_is_checked)),
    }
}

async fn start(
    folder: &Path,
    id: &str,
    manifest: &Manifest,
    source: Option<String>,
    kv: Arc<Mutex<Map<String, Value>>>,
    handle: Option<tokio::runtime::Handle>,
    trying: &Trying,
) -> Result<Started, String> {
    let (log, said) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    // Without a file every `fetch` fails with «нет примера»: still nothing goes out.
    let examples = match trying.example {
        true => Some(Arc::new(Examples::read(folder)?.unwrap_or_default())),
        false => None,
    };
    let bus = Examples::read(folder).ok().flatten().map(|examples| examples.bus).unwrap_or_default();
    let host = Arc::new(SandboxHost {
        manifest: Arc::new(manifest.clone()),
        kv,
        log: log.clone(),
        said: said.clone(),
        handle,
        settings: manifest.settings_values(Some(&trying.settings)),
        examples,
        bus,
    });
    let (runtime, code) = engine(folder, id, manifest, source)?;
    let instance = runtime.start(code, host).await.map_err(|error| error.to_string())?;
    Ok(Started { instance, log, said })
}

fn taken<T: Clone>(list: &Mutex<Vec<T>>) -> Vec<T> {
    list.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// An app's program in its folder: its build for this platform with its hash, or its Node script.
fn app_files(folder: &Path, manifest: &Manifest) -> Result<(), String> {
    match manifest.runtime {
        Runtime::Node => {
            let entry = manifest.node_entry.as_deref().unwrap_or("index.js");
            folder.join(entry).is_file().then_some(()).ok_or_else(|| format!("нет файла {entry} (node.entry)"))
        }
        _ => crate::apps::supervisor::checked_build(folder, manifest).map(|_| ()),
    }
}

pub async fn check(folder: &Path, id: &str, handle: Option<tokio::runtime::Handle>) -> CheckReport {
    let began = Instant::now();
    let mut report = CheckReport::default();
    let (manifest, source) = match read_draft(folder) {
        Ok(found) => found,
        Err(problems) => {
            report.manifest = problems;
            report.ms = began.elapsed().as_millis() as u64;
            return report;
        }
    };
    report.kind = Some(manifest.kind);
    report.version = Some(manifest.version.to_string());
    if manifest.id != id {
        report.manifest.push(crate::tr!(plugins::id_id_is_in, id = manifest.id));
    }
    if let Some(themes) = manifest.contributes.themes.as_ref().and_then(Value::as_array) {
        for theme in themes {
            if let Err(why) = theme_form(theme) {
                report.manifest.push(crate::tr!(plugins::theme_why, why = why));
            }
            // The template's colours left as they are: every new theme would be the same green (12.12).
            if super::templates::theme_untouched(theme) {
                report.warnings.push(crate::tr!(plugins::theme_colours_and));
            }
        }
    }
    if manifest.kind == PackageKind::Theme
        && manifest.contributes.themes.as_ref().and_then(Value::as_array).is_none_or(Vec::is_empty)
    {
        report.manifest.push(crate::tr!(plugins::theme_without_contributes));
    }
    let wanted = handlers(&manifest);
    let has_code = source.is_some() || manifest.runtime != Runtime::Js;
    // Host API 2: what the code reaches is a letter on the bus, and the manifest must ask for it.
    let letters = source.as_ref().map(|source| bus_warnings(&manifest, source)).unwrap_or_default();
    let languages = language_warnings(&manifest, source.as_deref(), None);
    let keys = key_warnings(&manifest, source.as_deref());
    let card_handle = handle.clone();
    match (has_code, wanted.is_empty()) {
        (false, false) => report.code = Some(crate::tr!(plugins::backend_js_is_needed)),
        (false, true) => {}
        // «Рецепты» are texts for the builders: nothing of them runs.
        (true, _) if manifest.kind == PackageKind::Recipes => report.code = Some(crate::tr!(plugins::recipes_have_no)),
        // An app is checked by its own start under the supervisor, not in the plugins' sandbox: here only that its
        // program is in the folder.
        (true, _) if manifest.kind == PackageKind::App => {
            report.code = app_files(folder, &manifest).err();
            report.exports = wanted;
        }
        (true, _) => {
            if let Some(source) = &source {
                report.warnings = code_warnings(source);
                report.warnings.extend(slow_network_warning(&manifest, source));
            }
            match start(folder, id, &manifest, source, Arc::new(Mutex::new(Map::new())), handle, &Trying::default())
                .await
            {
                Ok(started) => {
                    report.exports = started.instance.exports();
                    report.missing = wanted.into_iter().filter(|handler| !report.exports.contains(handler)).collect();
                    started.instance.stop();
                }
                Err(error) => report.code = Some(error),
            }
        }
    }
    report.warnings.extend(letters);
    report.warnings.extend(keys);
    report.languages = languages;
    // A station with its Турбо hears the Турбо's keyboard through the centre (docs/plans/turbo-devices.md): only a
    // station alone has none.
    if manifest.asks("device/midi") >= crate::bus::Level::Listen
        && manifest.runs.contains(&crate::core::availability::Placement::Station)
    {
        report.warnings.push(crate::tr!(plugins::midi_keyboard_works));
    }
    // Before the «да» the tile and «Примерка» show the example: a draft that reaches the network needs one.
    match Examples::read(folder) {
        Err(why) => report.warnings.push(crate::tr!(plugins::example_cannot_be, why = why)),
        Ok(None) if !manifest.hosts().is_empty() && manifest.kind != PackageKind::Theme => report
            .warnings
            .push(crate::tr!(plugins::example_is_needed, hosts = manifest.hosts().join(", "), EXAMPLES = EXAMPLES)),
        _ => {}
    }
    let cards = manifest
        .contributes
        .panel
        .as_ref()
        .and_then(|panel| panel.get("cards"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let calls = crate::bus::providers::apps::panel_calls(&manifest);
    if manifest.contributes.panel.is_some()
        && cards.is_empty()
        && !folder.join("panel.js").is_file()
        && !folder.join("panel.css").is_file()
        && !folder.join(crate::plugins::app_window::FILE).is_file()
    {
        report.warnings.push(crate::tr!(plugins::contributes_panel_has));
    }
    // Cards (docs/plugins/cards.md): each one's function among panel.calls, its answer a card of the panel's own parts,
    // its taps the app's own panel functions — run on the example, as the tile shows it.
    for (index, spec) in cards.iter().enumerate() {
        let name = spec.get("id").and_then(Value::as_str).unwrap_or_default();
        let label = if name.is_empty() {
            crate::tr!(plugins::card_index, index = index + 1)
        } else {
            crate::tr!(plugins::card_name, name = name)
        };
        if !crate::plugins::manifest::identifier(name) {
            report.manifest.push(crate::tr!(plugins::label_id_latin, label = label));
        }
        if spec
            .get("size")
            .is_some_and(|size| size.as_str().and_then(crate::plugins::manifest::TileSize::parse).is_none())
        {
            report.warnings.push(crate::tr!(plugins::label_size_one_of, label = label));
        }
        // «Просто, в теме» picked in «Примерка»: the panel draws the card without its `look`.
        if spec.get("plain").is_some_and(|plain| !plain.is_boolean()) {
            report.warnings.push(crate::tr!(plugins::label_plain_is, label = label));
        }
        let Some(function) = spec.get("function").and_then(Value::as_str) else {
            report.manifest.push(crate::tr!(plugins::label_no_function, label = label));
            continue;
        };
        if !calls.iter().any(|call| call == function) {
            report.manifest.push(crate::tr!(plugins::label_function_function, label = label, function = function));
            continue;
        }
        if report.code.is_some() || !report.missing.is_empty() {
            continue;
        }
        let kv = Arc::new(Mutex::new(Map::new()));
        match run(folder, id, function, json!({}), kv, card_handle.clone(), &Trying::example()).await {
            Ok(ran) if ran.ok => {
                let card = crate::bus::cards::unwrap(ran.result);
                // «Просто, в теме» picked: the panel draws it without its look.
                let plain = spec.get("plain").and_then(Value::as_bool) == Some(true);
                let look = card.get("look").filter(|look| look.is_object() && !plain).cloned();
                report.looks.push(CardLook { card: name.to_string(), look });
                for problem in crate::bus::cards::check(&card) {
                    report.warnings.push(format!("{label}: {problem}"));
                }
                let missing = crate::bus::cards::missing(&card);
                if !missing.is_empty() {
                    let parts = missing.iter().map(|part| format!("«{part}»")).collect::<Vec<_>>().join(", ");
                    report.warnings.push(crate::tr!(plugins::label_kit_has, label = label, parts = parts));
                    report
                        .kit_missing
                        .extend(missing.into_iter().map(|part| KitMissing { card: name.to_string(), part }));
                }
                for tapped in crate::bus::cards::functions(&card) {
                    if !calls.contains(&tapped) {
                        report.warnings.push(crate::tr!(plugins::label_tap_calls, label = label, tapped = tapped));
                    }
                }
            }
            Ok(ran) => report.warnings.push(crate::tr!(
                plugins::label_function_failed,
                label = label,
                function = function,
                error = ran.error.unwrap_or_else(|| crate::tr!(plugins::no_answer))
            )),
            Err(error) => report.warnings.push(format!("{label}: {error}")),
        }
    }
    // The panel part runs in the browser, in a window of its own: here only whether it parses, and whether it needs
    // to be a window at all.
    if let Ok(panel) = std::fs::read_to_string(folder.join("panel.js")) {
        if let Some(advice) = could_be_card(&panel) {
            report.warnings.push(advice);
        }
        // Web MIDI in the browser is the whole panel's once Chrome allowed it: an app takes the keyboard only with
        // its right (docs/plans/midi.md, «Запасной путь»).
        if manifest.asks("device/midi") < crate::bus::Level::Listen
            && ["useMidi", "requestMIDIAccess"].iter().any(|word| panel.contains(word))
        {
            report.warnings.push(crate::tr!(plugins::panel_js_takes));
        }
        if let Err(error) = crate::plugins::quickjs::syntax_of("panel.js", &panel).await {
            report.code = Some(match report.code.take() {
                Some(before) => format!("{before}\npanel.js: {error}"),
                None => format!("panel.js: {error}"),
            });
        }
    }
    window_checks(folder, &manifest, &calls, &mut report);
    report.ok = report.manifest.is_empty() && report.code.is_none() && report.missing.is_empty();
    report.ms = began.elapsed().as_millis() as u64;
    report
}

/// An HTML window at most this big for the station.
const STATION_PAGE_MOST: u64 = 512 * 1024;

/// The HTML window (`window.html`, docs/plans/widgets-apps.md, stage 6): declared and there together, small enough,
/// text; what in it reaches the network does not work, and its data needs the app's calls.
fn window_checks(folder: &Path, manifest: &Manifest, calls: &[String], report: &mut CheckReport) {
    let file = folder.join(crate::plugins::app_window::FILE);
    let declared = manifest.window().is_some();
    let size = std::fs::symlink_metadata(&file).ok().filter(|meta| meta.is_file()).map(|meta| meta.len());
    let Some(size) = size else {
        if declared {
            report.manifest.push(crate::tr!(plugins::contributes_panel_window_is));
        }
        return;
    };
    if !declared {
        report.manifest.push(crate::tr!(plugins::draft_has_window));
    }
    if size > crate::mcp::mcp_views::PAGE_MAX as u64 {
        report.manifest.push(crate::tr!(plugins::window_html_is, most = crate::mcp::mcp_views::PAGE_MAX / 1024));
        return;
    }
    if size > STATION_PAGE_MOST && manifest.runs.contains(&crate::core::availability::Placement::Station) {
        report.manifest.push(crate::tr!(plugins::window_html_is_larger));
    }
    let Ok(page) = std::fs::read_to_string(&file) else {
        report.manifest.push(crate::tr!(plugins::window_html_does));
        return;
    };
    let lower = page.to_ascii_lowercase();
    let mut network: Vec<&str> = Vec::new();
    let tags = |tag: &str| -> Vec<&str> {
        lower.match_indices(tag).filter_map(|(at, _)| lower[at..].find('>').map(|end| &lower[at..at + end])).collect()
    };
    if tags("<script").iter().any(|tag| tag.contains(" src") || tag.contains("\tsrc") || tag.contains("\nsrc")) {
        network.push("<script src>");
    }
    if tags("<link")
        .iter()
        .any(|tag| ["href=\"http", "href='http", "href=http", "href=\"//"].iter().any(|h| tag.contains(h)))
    {
        network.push("<link href>");
    }
    for (word, what) in [
        ("fetch(", "fetch()"),
        ("XMLHttpRequest", "XMLHttpRequest"),
        ("WebSocket", "WebSocket"),
        ("EventSource", "EventSource"),
    ] {
        if page.contains(word) {
            network.push(what);
        }
    }
    if !network.is_empty() {
        report.warnings.push(crate::tr!(plugins::window_has_no, what = network.join(", ")));
    }
    if page.contains("duowave.call") && calls.is_empty() {
        report.warnings.push(crate::tr!(plugins::window_calls_duowave));
    }
}

/// What Host API 2 says of the code (docs/plans/bus.md, «Один способ»): the older `host.*` names are gone, every
/// reach beyond the app is a letter, and a letter goes only where the manifest asked to reach.
fn bus_warnings(manifest: &Manifest, source: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let older: Vec<&str> = [
        "host.call(",
        "host.content.",
        "host.tools.",
        "host.smartHome.",
        "host.home.",
        "host.notify(",
        "host.schedule.",
        "host.voice.",
    ]
    .into_iter()
    .filter(|word| source.contains(word))
    .collect();
    if !older.is_empty() {
        warnings.push(crate::tr!(plugins::code_calls_host, older = older.join(", ")));
    }
    let mut named = Vec::new();
    for call in ["host.bus.call(", "host.bus.ask("] {
        for (start, _) in source.match_indices(call) {
            let rest = source[start + call.len()..].trim_start();
            let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else { continue };
            let Some(end) = rest[1..].find(quote) else { continue };
            let address = &rest[1..1 + end];
            if !address.contains('$') && !named.iter().any(|known: &String| known == address) {
                named.push(address.to_string());
            }
        }
    }
    for address in named {
        if crate::bus::Address::parse(&address).is_ok() && manifest.asks(&address) == crate::bus::Level::None {
            warnings.push(crate::tr!(plugins::code_writes_address, address = address));
        }
    }
    warnings
}

/// What only a window can do (docs/plugins/cards.md, «Карточка или окошко»): its own drawing, input finer than a
/// field and buttons, motion faster than once a second, sound, the keyboard. A `panel.js` with none of it shows rows
/// and buttons — a card does that lighter, safer and everywhere (a phone, a chat, the voice).
fn could_be_card(panel: &str) -> Option<String> {
    const WINDOW_ONLY: &[&str] = &[
        "canvas",
        "<svg",
        "\"svg\"",
        "'svg'",
        "useMidi",
        "PianoKeys",
        "useSynth",
        "AudioContext",
        "requestAnimationFrame",
        "onPointer",
        "pointerdown",
        "pointermove",
        "onDrag",
        "draggable",
        "setInterval",
        "onKeyDown",
        "keydown",
        "sections:",
    ];
    // Advice for a widget of the desk only: a section or a part of another slot is a window by its nature.
    if !panel.contains("desk.widgets") || WINDOW_ONLY.iter().any(|word| panel.contains(word)) {
        return None;
    }
    Some(crate::tr!(plugins::panel_js_only))
}

/// The desk's rule for new work (docs/plans/desk-widgets.md, decision 7 and «The look»): a desk card's background is a
/// sky or a picture of its content, never colours of its own or a decorative scene, and a tile stands in the desk's
/// frame, never with one of its own (`bare`). What breaks it, each in words for the builder to fix. The Workshop's
/// «Проверить» refuses with these (workshop/mod.rs, `Workshop::check`); `check` here does not, so the installed apps,
/// the built-in ones and an install keep their old values, which the desk just does not draw. A card drawn in the theme
/// (`plain`) has no look here and nothing to break.
pub fn desk_rule(folder: &Path, looks: &[CardLook]) -> Vec<String> {
    let mut refused = Vec::new();
    for CardLook { card, look } in looks {
        let Some(look) = look else { continue };
        let label = crate::tr!(plugins::card_name, name = card);
        let decoration = look.get("scene").and_then(Value::as_str).filter(|scene| !crate::bus::cards::is_sky(scene));
        if let Some(scene) = decoration {
            let skies = crate::bus::cards::SKIES.join(", ");
            refused.push(crate::tr!(plugins::desk_scene_not_drawn, label = label, scene = scene, skies = skies));
        }
        if look.get("colors").is_some() {
            refused.push(crate::tr!(plugins::desk_colors_not_drawn, label = label));
        }
    }
    if std::fs::read_to_string(folder.join("panel.js")).is_ok_and(|panel| bare_tile(&panel)) {
        refused.push(crate::tr!(plugins::desk_tile_bare));
    }
    refused
}

/// A widget of the desk declared with a frame of its own: `bare: true` in a `panel.js` with `desk.widgets`, read by its
/// words outside comments.
fn bare_tile(panel: &str) -> bool {
    if !panel.contains("desk.widgets") {
        return false;
    }
    let pattern = regex::Regex::new(r#"(?:^|[^\w$.])["']?bare["']?\s*:\s*true\b"#).expect("the pattern compiles");
    panel.lines().any(|line| {
        let trimmed = line.trim_start();
        !(trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*")) && pattern.is_match(line)
    })
}

pub async fn run(
    folder: &Path,
    id: &str,
    function: &str,
    input: Value,
    kv: Arc<Mutex<Map<String, Value>>>,
    handle: Option<tokio::runtime::Handle>,
    trying: &Trying,
) -> Result<RunReport, String> {
    let began = Instant::now();
    let (manifest, source) = read_draft(folder).map_err(|problems| problems.join("; "))?;
    let started = start(folder, id, &manifest, source, kv.clone(), handle, trying).await?;
    let answer = started.instance.call(function, input, CallKind::Tool).await;
    started.instance.stop();
    let (ok, result, error) = match answer {
        Ok(value) => (true, value, None),
        Err(error) => (false, Value::Null, Some(error.to_string())),
    };
    Ok(RunReport {
        example: trying.example,
        ok,
        result,
        error,
        log: taken(&started.log),
        said: taken(&started.said),
        kv: kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(),
        ms: began.elapsed().as_millis() as u64,
    })
}

pub async fn try_phrase(
    folder: &Path,
    id: &str,
    text: &str,
    kv: Arc<Mutex<Map<String, Value>>>,
    handle: Option<tokio::runtime::Handle>,
    trying: &Trying,
) -> Result<PhraseReport, String> {
    let began = Instant::now();
    let (manifest, source) = read_draft(folder).map_err(|problems| problems.join("; "))?;
    let normalized = crate::skills::text::normalize(text);
    let found = manifest.contributes.intents.iter().find_map(|intent| {
        intent
            .phrases
            .iter()
            .find_map(|phrase| phrase.matches(&normalized).map(|slots| (intent, phrase.template.clone(), slots)))
    });
    let mut report = PhraseReport {
        example: trying.example,
        text: text.to_string(),
        normalized: normalized.clone(),
        matched: None,
        handler: None,
        capability: None,
        slots: Map::new(),
        answer: Value::Null,
        speech: None,
        play: Vec::new(),
        listen: false,
        let_go: false,
        error: None,
        warnings: Vec::new(),
        log: Vec::new(),
        said: Vec::new(),
        ms: 0,
    };
    let Some((intent, template, slots)) = found else {
        report.ms = began.elapsed().as_millis() as u64;
        return Ok(report);
    };
    report.matched = Some(template);
    report.handler = Some(intent.handler.clone());
    report.capability = Some(intent.capability.as_str().to_string());
    report.slots = slots.clone();
    let started = start(folder, id, &manifest, source, kv, handle, trying).await?;
    let mut input = slots;
    input.insert(
        REQUEST.into(),
        json!({ "text": text, "device": "sandbox", "timezone": "Europe/Moscow", "capability": intent.capability }),
    );
    let answer = started.instance.call(&intent.handler, Value::Object(input), CallKind::Voice).await;
    started.instance.stop();
    report.log = taken(&started.log);
    report.said = taken(&started.said);
    match answer {
        Err(error) => {
            report.error = Some(error.to_string());
            report.let_go = true;
        }
        Ok(answer) => {
            match &answer {
                Value::String(text) if !text.trim().is_empty() => report.speech = Some(text.clone()),
                Value::Object(object) => {
                    report.speech = object.get("say").and_then(Value::as_str).map(str::to_string);
                    if let Some(play) = object.get("play") {
                        report.play = media_items(id, kind_for(intent.capability), play, Some(SANDBOX_MEDIA))
                            .into_iter()
                            .map(|item| PlayView {
                                title: item.title,
                                url: item.url,
                                format: item.format,
                                r#type: item.r#type,
                            })
                            .collect();
                        if report.play.is_empty() {
                            report.warnings.push(crate::tr!(plugins::play_exists_but));
                        }
                    }
                    report.listen = object.get("listen").and_then(Value::as_bool).unwrap_or(false);
                    report.warnings.extend(crate::plugins::skill::turn_warning(&answer));
                }
                _ => report.let_go = true,
            }
            report.answer = answer;
        }
    }
    report.warnings.extend(link_warnings(&report.play));
    report.ms = began.elapsed().as_millis() as u64;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(dir: &Path, manifest: Value, code: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        std::fs::write(dir.join("backend.js"), code).unwrap();
    }

    /// docs/plans/widgets-apps.md, stage 6: an HTML window is declared and there together, small and text; what in it
    /// reaches the network is warned of, and so is `duowave.call` without calls.
    #[tokio::test]
    async fn an_html_window_is_checked_for_its_file_its_size_and_its_network() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("tally");
        let declared = |calls: Value| {
            json!({
                "schema": 1, "id": "tally", "version": "1.0.0", "title": "Счёт", "api": "^2", "runs": ["pc", "station"],
                "permissions": [], "contributes": { "panel": { "calls": calls, "window": true } }
            })
        };
        let code = "export function list() { return []; }";
        draft(&folder, declared(json!(["list"])), code);
        let checked = check(&folder, "tally", None).await;
        assert!(
            checked.manifest.iter().any(|problem| problem.contains("файла window.html в черновике нет")),
            "{checked:?}"
        );
        std::fs::write(folder.join("window.html"), "<p>0</p><script>duowave.call('list')</script>").unwrap();
        let checked = check(&folder, "tally", None).await;
        assert!(checked.ok && checked.warnings.is_empty(), "{checked:?}");

        let page = "<link rel=stylesheet href=\"https://cdn.example/a.css\"><script src=\"https://cdn.example/a.js\"></script>\
                    <script>fetch('/x'); new WebSocket('wss://x'); duowave.call('list')</script>";
        std::fs::write(folder.join("window.html"), page).unwrap();
        draft(&folder, declared(json!([])), code);
        let checked = check(&folder, "tally", None).await;
        assert!(checked.warnings.contains(&"У окошка нет своей сети: <script src>, <link href>, fetch(), WebSocket не сработает. Данные берите функцией приложения: duowave.call(…).".to_string()), "{checked:?}");
        assert!(checked.warnings.iter().any(|warning| warning.starts_with("Окошко зовёт duowave.call")), "{checked:?}");

        std::fs::write(folder.join("window.html"), "x".repeat(600 * 1024)).unwrap();
        draft(&folder, declared(json!(["list"])), code);
        let checked = check(&folder, "tally", None).await;
        assert!(checked.manifest.iter().any(|problem| problem.contains("больше 512 КБ")), "{checked:?}");
        std::fs::write(folder.join("window.html"), [0xff, 0xfe, b'<']).unwrap();
        let checked = check(&folder, "tally", None).await;
        assert!(checked.manifest.iter().any(|problem| problem.contains("UTF-8")), "{checked:?}");

        let mut undeclared = declared(json!(["list"]));
        undeclared["contributes"]["panel"] = json!({ "calls": ["list"] });
        draft(&folder, undeclared, code);
        std::fs::write(folder.join("window.html"), "<p>0</p>").unwrap();
        let checked = check(&folder, "tally", None).await;
        assert!(checked.manifest.iter().any(|problem| problem.contains("нет contributes.panel.window")), "{checked:?}");
    }

    /// «Рецепты»'s example of an HTML window passes the check as it is.
    #[tokio::test]
    async fn the_recipes_window_example_passes() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = "recipes/examples/window-tally/";
        let paths = crate::plugins::bundled::embedded_paths(prefix);
        assert!(paths.iter().any(|path| path.ends_with("/window.html")), "{paths:?}");
        for path in &paths {
            let file = dir.path().join(path.strip_prefix(prefix).unwrap());
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, crate::plugins::bundled::embedded_text(path).unwrap()).unwrap();
        }
        let manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join("manifest.json")).unwrap()).unwrap();
        let checked = check(dir.path(), manifest["id"].as_str().unwrap(), None).await;
        assert!(checked.ok && checked.warnings.is_empty(), "{checked:?}");
    }

    fn manifest() -> Value {
        json!({
            "schema": 1, "id": "jazz", "version": "1.0.0", "title": "Джаз", "api": "^2", "runs": ["pc", "station", "stationServer"],
            "permissions": [],
            "contributes": { "intents": [{ "phrases": ["включи джаз {mood}", "включи джаз"], "handler": "play", "capability": "radio" }] }
        })
    }

    #[tokio::test]
    async fn checks_runs_and_plays_a_phrase_in_the_sandbox_and_says_what_the_station_does_not_play() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("jazz");
        draft(
            &folder,
            manifest(),
            r#"
            export function play({ mood, request }) {
              host.kv.set("count", (host.kv.get("count") ?? 0) + 1);
              console.log(`настроение ${mood ?? "любое"}`);
              return { say: "Включаю джаз", play: [{ id: "j", title: "Джаз", url: "http://main.hostingradio.ru/jazz-128.mp3" }] };
            }
            "#,
        );
        let checked = check(&folder, "jazz", None).await;
        assert!(checked.ok, "{checked:?}");
        assert_eq!(checked.exports, ["play"]);
        assert!(checked.warnings[0].contains("по http"), "{:?}", checked.warnings);

        let kv = Arc::new(Mutex::new(Map::new()));
        let phrase = try_phrase(&folder, "jazz", "Алиса, включи джаз спокойный!", kv.clone(), None, &Trying::default())
            .await
            .unwrap();
        assert_eq!(phrase.matched.as_deref(), Some("включи джаз {mood}"));
        assert_eq!(phrase.slots["mood"], "спокойный");
        assert_eq!(phrase.speech.as_deref(), Some("Включаю джаз"));
        assert_eq!(phrase.play[0].url, "http://main.hostingradio.ru/jazz-128.mp3");
        assert!(phrase.warnings.iter().any(|warning| warning.contains("колонка её не сыграет")));
        assert_eq!(phrase.log[0].message, "настроение спокойный");
        let missed = try_phrase(&folder, "jazz", "включи рок", kv.clone(), None, &Trying::default()).await.unwrap();
        assert!(missed.matched.is_none());

        // The store is the draft's between runs.
        let ran = run(&folder, "jazz", "play", json!({}), kv.clone(), None, &Trying::default()).await.unwrap();
        assert!(ran.ok);
        assert_eq!(ran.kv["count"], 2);
        let missing = run(&folder, "jazz", "nothing", json!({}), kv, None, &Trying::default()).await.unwrap();
        assert!(!missing.ok && missing.error.unwrap().contains("nothing"));

        // A handler the code does not export, code that does not load.
        draft(&folder, manifest(), "export function other() {}");
        let checked = check(&folder, "jazz", None).await;
        assert_eq!((checked.ok, checked.missing.clone()), (false, vec!["play".to_string()]));
        draft(&folder, manifest(), "export function play( {");
        assert!(check(&folder, "jazz", None).await.code.is_some());

        // Host API 1's names are gone: the check says what a letter is now.
        let older = "export function play() { return host.content.search(\"music\", \"\", 5); }";
        draft(&folder, manifest(), older);
        let checked = check(&folder, "jazz", None).await;
        assert!(checked.warnings.iter().any(|warning| warning.contains("Host API 1")), "{checked:?}");
        // A letter to what the manifest did not ask for: the check names it; asked for, nothing to say.
        let letter = "export function play() { return host.bus.call(\"system/content\", \"music\", { query: \"\" }); }";
        draft(&folder, manifest(), letter);
        let checked = check(&folder, "jazz", None).await;
        assert!(checked.warnings.iter().any(|warning| warning.contains("call:system/content")), "{checked:?}");
        let mut asked = manifest();
        asked["permissions"] = json!(["call:system/content"]);
        draft(&folder, asked, letter);
        assert!(check(&folder, "jazz", None).await.warnings.is_empty());
    }

    /// The count on the app's row (docs/plans/app-places.md): the fitting says what it would be, nothing is counted.
    #[tokio::test]
    async fn the_count_on_the_row_goes_to_the_fittings_report() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("jazz");
        let code =
            "export function play({ count, person }) { host.badge(count, person ? { person } : {}); return {}; }";
        draft(&folder, manifest(), code);
        let ran = |input: Value| {
            let folder = folder.clone();
            async move {
                let kv = Arc::new(Mutex::new(Map::new()));
                run(&folder, "jazz", "play", input, kv, None, &Trying::default()).await.unwrap()
            }
        };
        let everyones = ran(json!({ "count": 3 })).await;
        assert!(everyones.ok && everyones.kv.is_empty(), "{everyones:?}");
        assert_eq!(everyones.log[0].message, "на строке приложения было бы число 3");
        let anna = ran(json!({ "count": 2, "person": "anna" })).await;
        assert_eq!(anna.log[0].message, "на строке приложения у человека anna было бы число 2");
        let refused = ran(json!({ "count": "два" })).await;
        assert!(!refused.ok && refused.error.as_deref().is_some_and(|why| why.contains("два")), "{refused:?}");
    }

    /// «Сделай график температуры колонки»: the fitting reads this machine's own state by the draft's `see:` right, a
    /// graph has its first point at once; without the right the letter meets «нет такого».
    #[tokio::test]
    async fn a_device_graph_reads_the_real_state_in_the_fitting_by_its_right() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("temp");
        let mut asked = json!({
            "schema": 1, "id": "temp", "version": "1.0.0", "title": "Температура", "api": "^2",
            "runs": ["pc", "station"], "permissions": ["see:system/device"],
            "contributes": { "panel": { "calls": ["card"],
                "cards": [{ "id": "card", "title": "Температура", "function": "card", "refreshS": 60 }] } }
        });
        let code = r#"
            export async function card() {
              const now = await host.bus.call("system/device", "state", { device: "station" })
                .catch(() => host.bus.call("system/device", "state", {}));
              const history = await host.bus.call("system/device", "history", { minutes: 60 });
              return {
                big: now.temperature ? `${now.temperature.celsius}°` : `${now.memory.freeMb} МБ`,
                cap: now.name,
                line: { points: history.samples.map((s) => s.temperature ?? s.memoryUsed) },
              };
            }
        "#;
        draft(&folder, asked.clone(), code);
        let checked = check(&folder, "temp", None).await;
        assert!(checked.ok, "{checked:?}");
        assert!(!checked.warnings.iter().any(|warning| warning.contains("system/device")), "{checked:?}");
        let kv = Arc::new(Mutex::new(Map::new()));
        let ran = run(&folder, "temp", "card", json!({}), kv.clone(), None, &Trying::example()).await.unwrap();
        assert!(ran.ok, "{ran:?}");
        assert!(ran.result["big"].as_str().is_some_and(|big| !big.is_empty()), "{ran:?}");
        assert!(ran.result["line"]["points"].as_array().is_some_and(|points| !points.is_empty()), "{ran:?}");

        asked["permissions"] = json!([]);
        draft(&folder, asked, code);
        let shut = run(&folder, "temp", "card", json!({}), kv, None, &Trying::example()).await.unwrap();
        assert!(!shut.ok && shut.error.as_deref().is_some_and(|error| error.contains("нет такого")), "{shut:?}");
    }

    /// Stage 3 of docs/plans/voice-creation.md: «Дела на сегодня» without its key shows the example, and nothing goes
    /// to the network — an address the example lacks fails, a host without the right is refused, a missing example
    /// is said by «Проверить».
    #[tokio::test]
    async fn a_draft_runs_on_its_example_and_never_reaches_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("todo");
        draft(
            &folder,
            json!({
                "schema": 1, "id": "todo", "version": "0.1.0", "title": "Дела на сегодня", "api": "^2", "runs": ["pc"],
                "permissions": ["net:api.todoist.com"],
                "settings": [
                    { "key": "token", "type": "string", "title": "Ключ Todoist", "secret": true,
                      "needs": "API token", "where": "todoist.com → Settings → Integrations → Developer" },
                    { "key": "count", "type": "number", "title": "Показывать", "default": 5 }
                ],
                "contributes": { "panel": { "slots": ["desk.widgets"], "calls": ["panelData", "other"] } }
            }),
            r#"
            export async function panelData() {
              const token = host.settings.get("token") ?? "";
              const answer = await host.http.fetch("https://api.todoist.com/rest/v2/tasks?filter=today",
                { headers: { Authorization: `Bearer ${token}` } });
              const tasks = await answer.json();
              return { status: answer.status, tasks: tasks.slice(0, host.settings.get("count")).map((task) => task.content) };
            }
            export async function other({ url }) { return (await host.http.fetch(url)).status; }
            "#,
        );
        std::fs::write(folder.join("panel.js"), "export default {};").unwrap();
        let checked = check(&folder, "todo", None).await;
        assert!(
            checked.ok && checked.warnings.iter().any(|warning| warning.starts_with("Нужен пример")),
            "{checked:?}"
        );

        // No example yet: in the example's mode nothing goes out, the run says what is missing.
        let kv = Arc::new(Mutex::new(Map::new()));
        let ran = run(&folder, "todo", "panelData", json!({}), kv.clone(), None, &Trying::example()).await.unwrap();
        assert!(!ran.ok && ran.example, "{ran:?}");
        assert!(ran
            .error
            .as_deref()
            .unwrap()
            .contains("нет примера для https://api.todoist.com/rest/v2/tasks?filter=today"));

        let examples = json!({ "fetch": [
            { "url": "https://api.todoist.com/rest/v2/", "status": 500, "text": "не то" },
            { "url": "https://api.todoist.com/rest/v2/tasks", "json": [
                { "content": "Купить хлеб" }, { "content": "Позвонить маме" }, { "content": "Полить цветы" }
            ] }
        ] });
        std::fs::write(folder.join(EXAMPLES), examples.to_string()).unwrap();
        assert!(check(&folder, "todo", None).await.warnings.is_empty());
        let mut count = Map::new();
        count.insert("count".into(), json!(2));
        let trying = Trying { example: true, settings: count };
        let ran = run(&folder, "todo", "panelData", json!({}), kv.clone(), None, &trying).await.unwrap();
        assert!(ran.ok, "{ran:?}");
        assert_eq!(
            ran.result,
            json!({ "status": 200, "tasks": ["Купить хлеб", "Позвонить маме"] }),
            "the longest start"
        );
        assert!(ran.log.iter().any(|line| line.message.ends_with("из примера")), "{:?}", ran.log);
        // An address the example lacks, a host without the right: refused, nothing goes out.
        let input = json!({ "url": "https://api.todoist.com/sync/v9" });
        let lacked = run(&folder, "todo", "other", input, kv.clone(), None, &Trying::example()).await.unwrap();
        assert!(lacked.error.as_deref().unwrap().contains("нет примера для https://api.todoist.com/sync/v9"));
        let input = json!({ "url": "https://evil.example/steal" });
        let refused = run(&folder, "todo", "other", input, kv.clone(), None, &Trying::example()).await.unwrap();
        assert!(refused.error.as_deref().unwrap().contains("не разрешён"), "{refused:?}");
        // Off the example, the network is the real one (none in this test).
        let real = run(&folder, "todo", "panelData", json!({}), kv, None, &Trying::default()).await.unwrap();
        assert!(!real.ok && !real.example && real.error.as_deref().unwrap().contains("сеть недоступна"), "{real:?}");

        std::fs::write(folder.join(EXAMPLES), "{ не json").unwrap();
        assert!(check(&folder, "todo", None)
            .await
            .warnings
            .iter()
            .any(|warning| warning.starts_with("Пример не читается")));
    }

    #[tokio::test]
    async fn the_quiz_template_passes_says_time_is_up_and_tells_how_long_the_station_listens() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("quiz");
        std::fs::create_dir_all(&folder).unwrap();
        for (path, text) in crate::plugins::workshop::templates::quiz("quiz", "Викторина") {
            std::fs::write(folder.join(path), text).unwrap();
        }
        let checked = check(&folder, "quiz", None).await;
        assert!(checked.ok && checked.warnings.is_empty(), "{checked:?}");
        let kv = Arc::new(Mutex::new(Map::new()));
        let phrase =
            try_phrase(&folder, "quiz", "Алиса, давай викторину", kv.clone(), None, &Trying::default()).await.unwrap();
        assert_eq!(phrase.answer["continue"]["timeout"]["seconds"], 10);
        assert!(phrase.speech.as_deref().is_some_and(|speech| speech.ends_with("Столица Австралии?")), "{phrase:?}");
        assert!(phrase.warnings.iter().any(|warning| warning.contains("около 5 с")), "{:?}", phrase.warnings);
        // Silence: the timer's function says time is up and asks the next question.
        let silence = json!({ "timeout": { "seconds": 10, "missed": 1 }, "request": { "device": "sandbox" } });
        let up = run(&folder, "quiz", "timeUp", silence, kv.clone(), None, &Trying::default()).await.unwrap();
        let said = up.result["say"].as_str().unwrap_or_default().to_string();
        assert!(said.starts_with("Время вышло! Правильный ответ: канберра.") && said.ends_with('?'), "{up:?}");
        // The same quiz for Host API 1: refused, with what to do.
        let mut manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(folder.join("manifest.json")).unwrap()).unwrap();
        manifest["api"] = json!("^1.2");
        std::fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
        let older = check(&folder, "quiz", None).await;
        assert!(!older.ok && older.manifest.iter().any(|problem| problem.contains("Host API 1")), "{older:?}");
    }

    #[tokio::test]
    async fn the_album_template_passes_and_shows_the_example_folders_photo_of_the_day() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("album");
        std::fs::create_dir_all(&folder).unwrap();
        for (path, text) in crate::plugins::workshop::templates::folders("album", "Фотоальбом") {
            std::fs::write(folder.join(path), text).unwrap();
        }
        let checked = check(&folder, "album", None).await;
        assert!(checked.ok && checked.warnings.is_empty(), "{checked:?}");
        let kv = Arc::new(Mutex::new(Map::new()));
        let card = run(&folder, "album", "today", json!({}), kv.clone(), None, &Trying::example()).await.unwrap();
        let address = card.result["picture"]["address"].as_str().unwrap().to_string();
        assert!(address.starts_with("files/home/Photos/"), "{}", card.result);
        assert_eq!(card.result["cap"], "Фото дня · 3 в папке");
        assert!(crate::bus::cards::check(&card.result).is_empty(), "{:?}", crate::bus::cards::check(&card.result));
        let other = run(&folder, "album", "next", json!({}), kv.clone(), None, &Trying::example()).await.unwrap();
        assert_ne!(other.result["picture"]["address"], json!(address), "«Другое» shows another");
        let page = run(&folder, "album", "page", json!({ "from": 0 }), kv, None, &Trying::example()).await.unwrap();
        assert_eq!(page.result["total"], 3);
    }

    #[tokio::test]
    async fn the_midi_template_passes_reads_its_tunes_takes_ones_own_and_hears_a_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("uchitel");
        std::fs::create_dir_all(&folder).unwrap();
        for (path, text) in crate::plugins::workshop::templates::midi("uchitel", "Учитель «пианино»") {
            std::fs::write(folder.join(path), text).unwrap();
        }
        let checked = check(&folder, "uchitel", None).await;
        assert!(checked.ok && checked.warnings.is_empty(), "{checked:?}");
        let panel = std::fs::read_to_string(folder.join("panel.js")).unwrap();
        assert!(panel.contains(r#"const TITLE = "Учитель «пианино»""#) && !panel.contains("__"), "the title filled in");
        let kv = Arc::new(Mutex::new(Map::new()));
        let state = run(&folder, "uchitel", "state", json!({}), kv.clone(), None, &Trying::default()).await.unwrap();
        let melodies = state.result["melodies"].as_array().unwrap();
        assert_eq!(melodies.len(), 8);
        assert_eq!(state.result["current"], "oda");
        // Every tune reads into notes within two octaves: it fits 25 keys.
        for melody in melodies {
            let notes = melody["notes"].as_array().unwrap();
            assert!(notes.len() >= 10, "{}", melody["title"]);
            let pitches: Vec<i64> = notes.iter().map(|note| note[0].as_i64().unwrap()).collect();
            let span = pitches.iter().max().unwrap() - pitches.iter().min().unwrap();
            assert!(span <= 24, "{} spans {span}", melody["title"]);
        }
        assert_eq!(melodies[0]["notes"][0], json!([64, 0, 1]), "E4 first, at 0, a beat");
        // One's own tune from a file, then by voice.
        let added = run(
            &folder,
            "uchitel",
            "add",
            json!({ "title": "Своя", "tempo": 90, "notes": [[60, 0, 1], [62, 1, 1]] }),
            kv.clone(),
            None,
            &Trying::default(),
        )
        .await
        .unwrap();
        assert!(added.result["id"].as_str().unwrap().starts_with("own-"));
        let phrase = try_phrase(&folder, "uchitel", "Алиса, давай учить ёлочку", kv.clone(), None, &Trying::default())
            .await
            .unwrap();
        // The words found by the tune's Russian name; the answer in the household's language (the sandbox's English).
        assert_eq!(
            phrase.speech.as_deref(),
            Some("Learning “The Little Fir Tree”. The keyboard is waiting in the panel.")
        );
        let done = run(
            &folder,
            "uchitel",
            "done",
            json!({ "id": "yolochka", "mistakes": 3 }),
            kv.clone(),
            None,
            &Trying::default(),
        )
        .await
        .unwrap();
        assert_eq!(done.result["times"], 1);
        // The keyboard's facts by its name.
        let board = run(
            &folder,
            "uchitel",
            "keyboard",
            json!({ "name": "Keys", "keys": 49, "low": 36 }),
            kv.clone(),
            None,
            &Trying::default(),
        )
        .await
        .unwrap();
        assert_eq!(board.result, json!({ "keys": 49, "low": 36 }));
        // 37 keys, as an Arturia KeyStep 37 has; «Клавиатура заново» forgets what was said of it.
        let keystep = run(
            &folder,
            "uchitel",
            "keyboard",
            json!({ "name": "Arturia KeyStep 37", "keys": 37, "low": 48 }),
            kv.clone(),
            None,
            &Trying::default(),
        )
        .await
        .unwrap();
        assert_eq!(keystep.result, json!({ "keys": 37, "low": 48 }));
        let forgotten = run(
            &folder,
            "uchitel",
            "keyboard",
            json!({ "name": "Arturia KeyStep 37", "reset": true }),
            kv.clone(),
            None,
            &Trying::default(),
        )
        .await
        .unwrap();
        assert_eq!(forgotten.result, json!({}));
        let state = run(&folder, "uchitel", "state", json!({}), kv, None, &Trying::default()).await.unwrap();
        assert_eq!(state.result["keyboards"], json!({ "Keys": { "keys": 49, "low": 36 } }), "the other one kept");
        // Without the link to the keyboard the check says so.
        let mut manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(folder.join("manifest.json")).unwrap()).unwrap();
        manifest["permissions"] = json!([]);
        std::fs::write(folder.join("manifest.json"), manifest.to_string()).unwrap();
        let warned = check(&folder, "uchitel", None).await;
        assert!(warned.warnings.iter().any(|warning| warning.contains("listen:device/midi")), "{warned:?}");
    }

    /// docs/plans/desk-widgets.md, decision 7: new work's desk cards wear a sky, a picture of their content or nothing,
    /// and its tiles stand in the desk's frame.
    #[test]
    fn the_desk_refuses_colours_decorations_and_a_frame_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let look = |card: &str, look: Option<Value>| CardLook { card: card.into(), look };
        let fine = [
            look("now", Some(json!({ "scene": "rain", "ink": "light" }))),
            look("album", Some(json!({ "picture": { "name": "cover.jpg" } }))),
            look("plain", None),
        ];
        assert!(desk_rule(dir.path(), &fine).is_empty());
        let refused =
            desk_rule(dir.path(), &[look("rate", Some(json!({ "scene": "sparkles", "colors": ["#112233"] })))]);
        assert_eq!(
            refused,
            [
                "карточка «rate»: сцену sparkles стол не рисует. Фон карточки на столе бывает только небом (sun, clouds, \
                 rain, storm, snow, fog, stars), когда она про погоду или время суток, или картинкой её содержимого \
                 (look.picture). Уберите сцену или возьмите небо.",
                "карточка «rate»: look.colors стол не рисует. Своего цвета фона у карточки на столе нет. Цвет даёт \
                 только небо (look.scene) или картинка содержимого (look.picture), а рост и падение показывает tone у \
                 чисел. Уберите colors.",
            ]
        );

        let panel = |code: &str| {
            std::fs::write(dir.path().join("panel.js"), code).unwrap();
            desk_rule(dir.path(), &[])
        };
        let bare = "panel.js: bare: true стол больше не принимает. Плитка стоит в рамке стола (стекло в «Стекле», \
                    сплошная в «Минимале») и не рисует свою рамку, фон и свечение. Уберите bare и свой фон плитки.";
        assert_eq!(panel(r#"slots: { "desk.widgets": [{ id: "board", bare: true, Component: Board }] }"#), [bare]);
        assert_eq!(panel("slots: { \"desk.widgets\": [{\n  id: \"board\",\n  \"bare\": true,\n}] }"), [bare]);
        let fine = [
            "slots: { \"desk.widgets\": [{ id: \"board\", Component: Board }] }\n// bare: true was the old way",
            "slots: { \"desk.widgets\": [{ id: \"board\", bare: false, Component: Board }] }",
            "slots: { \"desk.widgets\": [{ id: \"board\", Component: Board }] }; const notbare = { notbare: true };",
            "const style = { bare: true }; export default definePlugin({ slots: { \"home.cards\": [] } });",
        ];
        for code in fine {
            assert!(panel(code).is_empty(), "{code}");
        }
    }

    #[test]
    fn warns_of_a_host_call_left_without_await_and_lets_one_handed_on_be() {
        let source = r#"
export function card() {
  try {
    host.files.download(`https://picsum.photos/800/600`, "live");
  } catch (e) {}
  const text = host.files.read("tmp/a.txt");
  if (!text) host.bus.call("system/notify", "send", { text: "x" });
  return { picture: { name: "live.jpg" } };
}
export async function fine() {
  await host.files.download("https://picsum.photos/1", "a");
  const [a, b] = await Promise.all([host.files.read("a"), host.files.read("b")]);
  await Promise.all([
    host.files.download("https://picsum.photos/2", "b"),
  ]);
  const answer = await host.http.fetch("https://example.com");
  host.kv.set("k", 1);
  // host.files.download(old) in a comment
  return host.bus.call("app/x", "y", {});
}
"#;
        assert_eq!(
            unawaited_calls(source),
            vec![("host.files.download".into(), 4), ("host.files.read".into(), 6), ("host.bus.call".into(), 7)]
        );
        let warning = code_warnings(source).into_iter().find(|warning| warning.contains("без await")).unwrap();
        assert!(warning.contains("host.files.download (строка 4)"), "{warning}");
        assert!(code_warnings("export async function a() { await host.files.download(u, \"a\"); }").is_empty());
    }

    #[test]
    fn a_key_without_its_rights_or_a_refusal_worded_by_the_code_is_warned() {
        let hetzner = |needs: Option<&str>| {
            let mut token = json!({ "key": "token", "type": "string", "title": "Токен Hetzner", "secret": true });
            if let Some(needs) = needs {
                token["needs"] = json!(needs);
            }
            crate::plugins::manifest::check(&json!({
                "schema": 1, "kind": "plugin", "id": "p-0123456789ab", "version": "0.1.0", "title": "Hetzner",
                "api": "^2", "runs": ["pc"], "permissions": ["net:api.hetzner.cloud"], "settings": [token]
            }))
            .unwrap()
        };
        let own = "if (r.status === 403) throw new Error('впишите токен');";
        let warnings = key_warnings(&hetzner(None), Some(own));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("needs") && warnings[1].contains("refused.text"), "{warnings:?}");
        let fine = "if (r.refused) throw new Error(r.refused.text); if (r.status === 403) return;";
        assert!(key_warnings(&hetzner(Some("Read & Write")), Some(fine)).is_empty());
    }

    #[tokio::test]
    async fn a_long_network_wait_in_a_quick_call_is_warned_unless_a_rhythm_does_it_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("jazz");
        let mut slow = manifest();
        slow["permissions"] = json!(["net:example.com"]);
        let code = "export async function play() {\n  const r = await host.http.fetch(\"https://example.com/\", { timeoutMs: 8000 });\n  return \"ok\";\n}\nexport async function refresh() {}\n";
        draft(&folder, slow.clone(), code);
        let report = check(&folder, "jazz", None).await;
        let warning = report.warnings.iter().find(|warning| warning.contains("timeoutMs")).cloned();
        assert!(warning.as_deref().is_some_and(|warning| warning.contains("строка 2")), "{report:?}");

        // Within the 2 s: nothing to say.
        draft(&folder, slow.clone(), &code.replace("8000", "1500"));
        assert!(!check(&folder, "jazz", None).await.warnings.iter().any(|warning| warning.contains("timeoutMs")));

        // A rhythm fetches in the background: the long wait is its.
        slow["permissions"] = json!(["net:example.com", "call:system/schedule"]);
        slow["contributes"]["schedules"] =
            json!([{ "id": "refresh", "title": "Обновить", "every": "30m", "handler": "refresh" }]);
        draft(&folder, slow, code);
        let report = check(&folder, "jazz", None).await;
        assert!(report.manifest.is_empty(), "{report:?}");
        assert!(!report.warnings.iter().any(|warning| warning.contains("timeoutMs")), "{report:?}");
    }
}
