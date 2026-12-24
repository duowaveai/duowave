//! Connection cards (docs/plans/connections.md, §1): a ready connection written as data. A card says how to reach a
//! service's MCP server, what the person fills in, how the hub signs in, which tools are on at first sight, which run
//! in the background and which cost money.
//!
//! Only Home Assistant ships in the build as a card (`built-in-cards.json`): its address is the home's own and it works
//! with no internet (the owner's decision 17.12). Every other card comes in the catalog's feed as a package of kind
//! `connection`, its body in the entry (`connection`): a new service is a catalog publish, not a release, and a server
//! by address needs no download. The 7 other presets of before and Microsoft 365 were in the build until 0.37.0 and
//! come from the main feed since, under the same ids. A row added from a card keeps the card's id in
//! `mcp_servers.preset` and a copy of the card; a row of an old preset finds its card by `replaces`.
//!
//! Trust follows the card's source. Only a card signed by DuoWave — built-in, or of the signed main feed — may carry
//! our registered app (`client`), bind a capability, name an old preset or run a program; and only such a card turns
//! «Агенту можно» on at once (decision 4). A card of an extra feed or an own source is data the admin chose to read:
//! it reaches its server by address, with the person's own keys, and its agent access stays off.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::mcp_address::{with_address, AddressTexts, OwnAddress, ADDRESS};
use super::mcp_presets::{filled, AuthKind, TransportKind};
use crate::locale::text::language_now;
use crate::plugins::manifest::valid_id;
use crate::skills::capabilities::CapabilityName;

/// The categories a card is filed under, in MagicPlace's order (§1): the owner may rename them in the panel's words.
pub const CATEGORIES: [&str; 14] = [
    "tasks", "notes", "mail", "calendar", "files", "chat", "design", "code", "sales", "meetings", "search", "home",
    "music", "other",
];

/// The programs a card may start: the package runners whose first start fetches the pinned package.
const RUNNERS: [&str; 2] = ["npx", "uvx"];

/// What a card's lists and texts may hold, at most.
const MAX_FIELDS: usize = 8;
const MAX_NAMES: usize = 64;
const MAX_NAME: usize = 128;
const MAX_NOTE: usize = 1000;
const MAX_STEPS: usize = 8;
const MAX_STEP: usize = 300;
/// The servers inside the hub a card may name.
const BUILT_IN_SERVERS: &[&str] = &[super::microsoft365::BUILT_IN];
const MAX_ICON_PATH: usize = 16 * 1024;

/// Where a card comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// In the build.
    BuiltIn,
    /// The catalog's main feed; `signed` — its copy carries the catalog's signature.
    Main { signed: bool },
    /// An extra feed the main one names, or an own source the admin added (`own`).
    Other { feed: String, publisher: String, own: bool },
}

impl Source {
    /// Signed by DuoWave: built in, or of the signed main feed.
    pub fn by_duowave(&self) -> bool {
        matches!(self, Source::BuiltIn | Source::Main { signed: true })
    }

    /// The source in the panel's words: `built-in`, `catalog`, `extra` or `own`.
    pub fn name(&self) -> &'static str {
        match self {
            Source::BuiltIn => "built-in",
            Source::Main { .. } => "catalog",
            Source::Other { own: false, .. } => "extra",
            Source::Other { own: true, .. } => "own",
        }
    }
}

/// A field the person fills in: a program's variable, or a server's token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    pub title: String,
    #[serde(default = "yes")]
    pub secret: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Where the person gets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

fn yes() -> bool {
    true
}

/// What a program's first start downloads, for the panel to say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    pub runner: String,
    pub package: String,
}

/// Tools on at first sight: all of them, the ones the server marks read-only, and these names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Enable {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
}

/// DuoWave's app registered at the service (decision 17): the hub signs in with it by itself where the app keeps no
/// secret, and through DuoWave's exchange where the service wants the secret at every exchange (decision 18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub id: String,
    #[serde(default)]
    pub exchange: bool,
    /// The service's name in the exchange's paths (`hubspot`): `https://<exchange>/<provider>/token`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

/// The guide for «Свой ключ»: where the person makes an app in their own account at the service, what to do there,
/// and whether the service wants the app's secret too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnKey {
    pub url: String,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub secret: bool,
    /// It asks for the app's directory too (Microsoft's tenant).
    #[serde(default)]
    pub tenant: bool,
}

/// The last hand check: its date and the gateway version it was made with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    pub date: String,
    pub gateway: String,
}

/// A catalog card's mark, from a pinned icon library by the catalog's build (decision 8): one SVG path, drawn in the
/// brand's colour where it is legible on the theme, else in the text's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Icon {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_box: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_rule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<String>,
    /// The library and its version: `simple-icons@16.36.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A card's own texts in another language: the note, the fields' titles, the guide's steps, the address asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionTexts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<AddressTexts>,
}

/// The card's body: the entry's `connection`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Connection {
    pub brand: Option<String>,
    pub category: Option<String>,
    pub transport: Option<TransportKind>,
    /// The address; `{HA_URL}` is the Home Assistant address the hub already knows, `{ADDRESS}` the person's own, which
    /// the card asks for (`address`).
    pub url: Option<String>,
    /// The person's own address at the service, or of the server they run: asked before «Подключить» (mcp_address.rs).
    pub address: Option<OwnAddress>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub auth: AuthKind,
    pub fields: Vec<Field>,
    pub install: Option<Install>,
    pub enable: Enable,
    /// Tools that run in the background as a work (docs/plans/long-tools.md): names, `prefix*`, `!name` out.
    pub long: Vec<String>,
    /// Tools whose run costs money: the hub asks «Запуск платный. Запускать?» before one.
    pub paid: Vec<String>,
    /// Its answers bring text from the internet. None — yes.
    pub outside: Option<bool>,
    /// The capability it acts as (`smart_home`): its route and denials apply.
    pub capability: Option<String>,
    /// A hint for the model, offered as the person's note.
    pub note: Option<String>,
    /// It searches or reads the web: with none of these connected «Подключения» suggests one.
    pub web_search: bool,
    /// Whether the hub registers itself there (a dynamic registration or our client document). None — yes.
    pub register: Option<bool>,
    /// The access its sign-in asks for. Empty: what the server lists (Google's Gmail lists every scope, deleting all
    /// mail among them, so its card names the few it needs).
    pub scopes: Vec<String>,
    pub client: Option<Client>,
    pub own_key: Option<OwnKey>,
    /// The preset id rows added before keep (the 8 presets of before: Home Assistant here, the 7 others in the feed).
    pub replaces: Option<String>,
    /// A server inside the hub (`microsoft365`): it opens no program and no address. Only DuoWave's cards name one.
    pub built_in: Option<String>,
    pub checked: Option<Checked>,
    pub order: Option<u32>,
    pub icon: Option<Icon>,
    /// Its texts in other languages.
    pub locales: BTreeMap<String, ConnectionTexts>,
}

/// A card's title and description in another language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Texts {
    pub title: Option<String>,
    pub description: Option<String>,
}

/// A connection card, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: String,
    pub version: semver::Version,
    pub title: String,
    pub description: String,
    /// The languages it speaks, its own first.
    pub languages: Vec<String>,
    pub locales: BTreeMap<String, Texts>,
    pub body: Connection,
    pub source: Source,
    /// The feed keeps it out of the phone app (`hideInApp`, docs/plans/mobile-app.md): not offered there, nor connected
    /// from there.
    pub hide_in_app: bool,
}

/// How the hub signs in with DuoWave's own app at a service: by itself, or through the exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ours {
    Direct {
        client_id: String,
    },
    /// `provider`: the exchange's folder for this service, `https://<exchange>/<provider>/`.
    Exchange {
        client_id: String,
        provider: url::Url,
    },
}

impl Card {
    /// A card from its entry (the catalog feed's, or one of `built-in-cards.json`), checked for its source; else what
    /// is wrong with it.
    pub fn read(entry: &Value, source: Source) -> Result<Card, String> {
        let body = entry.get("connection").cloned().ok_or("connection")?;
        let body: Connection = serde_json::from_value(body).map_err(|error| format!("connection: {error}"))?;
        let card = Card::with_body(entry, body, source)?;
        card.check()?;
        Ok(card)
    }

    /// The entry's id, version and words with this body, unchecked.
    fn with_body(entry: &Value, body: Connection, source: Source) -> Result<Card, String> {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let id = text("id").filter(|id| valid_id(id)).ok_or("id")?.to_string();
        let version = text("version").and_then(|v| semver::Version::parse(v).ok()).ok_or("version")?;
        let title: String = text("title").ok_or("title")?.chars().take(80).collect();
        let description = text("description").unwrap_or_default().chars().take(500).collect();
        let mut languages: Vec<String> = entry
            .get("languages")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).filter(|code| language_code(code)).map(str::to_string))
            .into_iter()
            .flatten()
            .collect();
        if languages.is_empty() {
            languages.push(crate::locale::SOURCE.to_string());
        }
        let locales = entry
            .get("locales")
            .and_then(Value::as_object)
            .map(|all| {
                all.iter()
                    .filter(|(code, _)| language_code(code))
                    .filter_map(|(code, texts)| Some((code.clone(), serde_json::from_value(texts.clone()).ok()?)))
                    .collect()
            })
            .unwrap_or_default();
        let hide_in_app = entry.get("hideInApp").and_then(Value::as_bool).unwrap_or(false);
        Ok(Card { id, version, title, description, languages, locales, body, source, hide_in_app })
    }

    /// What its source may not bring, and what does not hold together.
    fn check(&self) -> Result<(), String> {
        let body = &self.body;
        let ours = self.source.by_duowave();
        let transport = body.transport.ok_or("connection.transport")?;
        match transport {
            TransportKind::Http => {
                let url = body.url.as_deref().ok_or("connection.url")?;
                if url.contains("{HA_URL}") && !ours {
                    return Err("connection.url: {HA_URL} only in DuoWave's cards".into());
                }
                match &body.address {
                    Some(asked) if body.built_in.is_none() => asked.check(url)?,
                    None if !url.contains(ADDRESS) => {}
                    _ => return Err("connection.address".into()),
                }
                let sample = filled(url, Some("http://homeassistant.local:8123"))
                    .and_then(|url| with_address(&url, Some("https://service.example")))
                    .unwrap_or_default();
                if !url::Url::parse(&sample).is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https")) {
                    return Err("connection.url".into());
                }
                if body.command.is_some() || !body.args.is_empty() || body.install.is_some() {
                    return Err("connection: a server by address runs no program".into());
                }
            }
            TransportKind::Stdio => {
                // A program is code: only DuoWave's cards start one (§9, «Own sources»).
                if !ours {
                    return Err("connection.command: a program comes only in DuoWave's cards".into());
                }
                let command = body.command.as_deref().ok_or("connection.command")?;
                if !RUNNERS.contains(&command) {
                    return Err(format!("connection.command: one of {}", RUNNERS.join(", ")));
                }
                if body.url.is_some() || body.address.is_some() || body.auth != AuthKind::None {
                    return Err("connection: a program has no address and no sign-in".into());
                }
            }
        }
        if let Some(name) = &body.built_in {
            let known = BUILT_IN_SERVERS.contains(&name.as_str());
            if !ours || !known || transport != TransportKind::Http || body.auth != AuthKind::Oauth {
                return Err("connection.builtIn".into());
            }
        }
        if !ours {
            if body.client.is_some() {
                return Err("connection.client: only in DuoWave's cards".into());
            }
            if body.replaces.is_some() {
                return Err("connection.replaces: only in DuoWave's cards".into());
            }
            if body.capability.is_some() {
                return Err("connection.capability: only in DuoWave's cards".into());
            }
        }
        if let Some(client) = &body.client {
            if body.auth != AuthKind::Oauth || client.id.trim().is_empty() || client.id.len() > 256 {
                return Err("connection.client".into());
            }
            if client.exchange && !client.provider.as_deref().is_some_and(provider_name) {
                return Err("connection.client.provider".into());
            }
        }
        if let Some(own_key) = &body.own_key {
            let https = url::Url::parse(&own_key.url).is_ok_and(|url| url.scheme() == "https");
            if body.auth != AuthKind::Oauth || !https {
                return Err("connection.ownKey".into());
            }
            if own_key.steps.len() > MAX_STEPS || own_key.steps.iter().any(|step| step.chars().count() > MAX_STEP) {
                return Err("connection.ownKey.steps".into());
            }
        }
        if body.fields.len() > MAX_FIELDS {
            return Err("connection.fields".into());
        }
        for field in &body.fields {
            let fits = match transport {
                TransportKind::Stdio => env_name(&field.name),
                TransportKind::Http => field.name == "token" && body.auth == AuthKind::Token,
            };
            if !fits || field.title.trim().is_empty() || field.title.chars().count() > 120 {
                return Err(format!("connection.fields: {}", field.name));
            }
        }
        for (what, list) in [("long", &body.long), ("paid", &body.paid), ("enable.names", &body.enable.names)] {
            if list.len() > MAX_NAMES || list.iter().any(|name| name.is_empty() || name.len() > MAX_NAME) {
                return Err(format!("connection.{what}"));
            }
        }
        if body.note.as_deref().is_some_and(|note| note.chars().count() > MAX_NOTE) {
            return Err("connection.note".into());
        }
        if let Some(icon) = &body.icon {
            check_icon(icon)?;
        }
        Ok(())
    }

    /// Its category, one of `CATEGORIES`; an unknown one or none — `other`.
    pub fn category(&self) -> &str {
        self.body.category.as_deref().filter(|category| CATEGORIES.contains(category)).unwrap_or("other")
    }

    pub fn transport(&self) -> TransportKind {
        self.body.transport.unwrap_or(TransportKind::Http)
    }

    /// The server inside the hub it is, if it is one.
    pub fn built_in(&self) -> Option<&str> {
        self.body.built_in.as_deref()
    }

    pub fn outside(&self) -> bool {
        self.body.outside.unwrap_or(true)
    }

    pub fn capability(&self) -> Option<CapabilityName> {
        let name = self.body.capability.as_deref()?;
        serde_json::from_value(json!(name)).ok()
    }

    /// Whether the hub registers itself at the service.
    pub fn registers(&self) -> bool {
        self.body.register != Some(false)
    }

    /// DuoWave's app at this service, as this hub may use it: only a card signed by DuoWave brings one, and one that
    /// wants the exchange only while this release has the exchange's address.
    pub fn ours(&self, exchange: Option<&url::Url>) -> Option<Ours> {
        if !self.source.by_duowave() {
            return None;
        }
        let client = self.body.client.as_ref()?;
        if !client.exchange {
            return Some(Ours::Direct { client_id: client.id.clone() });
        }
        let provider = exchange?.join(&format!("{}/", client.provider.as_deref()?)).ok()?;
        Some(Ours::Exchange { client_id: client.id.clone(), provider })
    }

    // Its words in the reader's language.

    /// The text of the first language the reader prefers that has one: the asked one, then English; its own when the
    /// asked one is its own or none is asked.
    fn in_language<'a>(&'a self, own: &'a str, other: impl Fn(&str) -> Option<&'a str>) -> &'a str {
        let mine = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        let Some(asked) = language_now() else { return own };
        for code in [asked.as_str(), crate::locale::FALLBACK] {
            if code == mine {
                break;
            }
            if let Some(text) = other(code).map(str::trim).filter(|text| !text.is_empty()) {
                return text;
            }
        }
        own
    }

    pub fn title_now(&self) -> &str {
        self.in_language(&self.title, |code| self.locales.get(code)?.title.as_deref())
    }

    pub fn description_now(&self) -> &str {
        self.in_language(&self.description, |code| self.locales.get(code)?.description.as_deref())
    }

    pub fn note_now(&self) -> Option<&str> {
        let own = self.body.note.as_deref()?;
        Some(self.in_language(own, |code| self.body.locales.get(code)?.note.as_deref()))
    }

    fn field_title_now<'a>(&'a self, field: &'a Field) -> &'a str {
        self.in_language(&field.title, |code| self.body.locales.get(code)?.fields.get(&field.name).map(String::as_str))
    }

    /// The address the card asks for, in the reader's language: `{title, placeholder, hint}`.
    fn address_now(&self) -> Option<Value> {
        let asked = self.body.address.as_ref()?;
        let texts = |code: &str| self.body.locales.get(code)?.address.as_ref();
        let title = self.in_language(&asked.title, |code| texts(code)?.title.as_deref());
        let hint = asked.hint.as_deref().map(|own| self.in_language(own, |code| texts(code)?.hint.as_deref()));
        Some(json!({ "title": title, "placeholder": asked.placeholder, "hint": hint }))
    }

    fn steps_now(&self) -> Vec<String> {
        let Some(own_key) = &self.body.own_key else { return Vec::new() };
        let mine = self.languages.first().map(String::as_str).unwrap_or(crate::locale::SOURCE);
        if let Some(asked) = language_now() {
            for code in [asked.as_str(), crate::locale::FALLBACK] {
                if code == mine {
                    break;
                }
                if let Some(steps) = self.body.locales.get(code).map(|texts| &texts.steps).filter(|s| !s.is_empty()) {
                    return steps.clone();
                }
            }
        }
        own_key.steps.clone()
    }

    /// The card as the panel shows it: its words in the reader's language, the addresses the hub knows filled in,
    /// whether it can be added now (and why not), where it comes from and how it signs in.
    pub fn view(&self, ha_url: Option<&str>, exchange: Option<&url::Url>) -> Value {
        let body = &self.body;
        let url = body.url.as_deref().map(|url| (url, filled(url, ha_url)));
        let fields: Vec<Value> = body
            .fields
            .iter()
            .map(|field| {
                let mut view = serde_json::to_value(field).unwrap_or_else(|_| json!({}));
                view["title"] = json!(self.field_title_now(field));
                if let Some(url) = &field.url {
                    view["url"] = json!(filled(url, ha_url).unwrap_or_else(|| url.clone()));
                }
                view
            })
            .collect();
        let ours = self.ours(exchange);
        let mut view = json!({
            "id": self.id,
            "version": self.version.to_string(),
            "title": self.title_now(),
            "description": self.description_now(),
            "category": self.category(),
            "transport": self.transport(),
            "auth": body.auth,
            "fields": fields,
            "enable": body.enable,
            "outside": self.outside(),
            "order": body.order.unwrap_or(u32::MAX),
            "webSearch": body.web_search,
            "source": self.source.name(),
            "signed": self.source.by_duowave(),
            "signIn": {
                "self": body.auth == AuthKind::Oauth && self.registers(),
                "ours": matches!(ours, Some(Ours::Direct { .. })),
                "exchange": matches!(ours, Some(Ours::Exchange { .. })),
                "ownKey": body.own_key.as_ref().map(|own_key| json!({
                    "url": own_key.url,
                    "steps": self.steps_now(),
                    "secret": own_key.secret,
                    "tenant": own_key.tenant,
                })),
            },
        });
        let put = |view: &mut Value, key: &str, value: Value| {
            if !value.is_null() {
                view[key] = value;
            }
        };
        put(&mut view, "brand", json!(body.brand));
        put(&mut view, "command", json!(body.command));
        put(&mut view, "args", if body.command.is_some() { json!(body.args) } else { Value::Null });
        put(&mut view, "install", json!(body.install));
        put(&mut view, "capability", json!(self.capability()));
        put(&mut view, "note", json!(self.note_now()));
        put(&mut view, "replaces", json!(body.replaces));
        put(&mut view, "builtIn", json!(body.built_in));
        put(&mut view, "icon", json!(body.icon));
        // The icon as a picture for the phone app (src/icons): the brand's mark, else the card's own.
        put(&mut view, "iconUrl", json!(crate::icons::card_url(self)));
        if self.hide_in_app {
            view["hideInApp"] = json!(true);
        }
        put(&mut view, "checked", json!(body.checked));
        if !body.long.is_empty() {
            view["long"] = json!(body.long);
        }
        if !body.paid.is_empty() {
            view["paid"] = json!(body.paid);
        }
        if let Source::Other { feed, publisher, .. } = &self.source {
            view["publisher"] = json!(publisher);
            view["feed"] = json!(feed);
        }
        // The person's own address is not known yet: the panel asks for it.
        match (self.address_now(), &url) {
            (Some(asked), _) => view["address"] = asked,
            (None, Some((original, url))) => view["url"] = json!(url.clone().unwrap_or_else(|| original.to_string())),
            (None, None) => {}
        }
        let unknown = matches!(url, Some((_, None)));
        view["ready"] = json!(!unknown);
        if unknown {
            view["why"] = json!(crate::tr!(services::home_assistant_address_is));
        }
        view
    }
}

/// A card of the catalog for a newer DuoWave than this one: shown pale with the version it needs, never connected. Its
/// body may hold what this hub does not know yet, so only its look is read from it, and what does not read of that is
/// left out. It is kept apart from `Cards`: those the hub connects, puts into sets and knows in the registry's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Later {
    /// Its words and its look; the rest of the body is empty.
    card: Card,
    /// The DuoWave it needs.
    needs: semver::Version,
}

impl Later {
    /// None: an entry without an id, a version or a title, or a program of somebody else's feed, which no version of
    /// DuoWave starts.
    pub fn read(entry: &Value, needs: semver::Version, source: Source) -> Option<Later> {
        let body = entry.get("connection")?;
        let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_string);
        let program = text("transport").as_deref() == Some("stdio");
        if program && !source.by_duowave() {
            return None;
        }
        let icon = body.get("icon").and_then(|icon| serde_json::from_value::<Icon>(icon.clone()).ok());
        let look = Connection {
            brand: text("brand"),
            category: text("category"),
            transport: Some(if program { TransportKind::Stdio } else { TransportKind::Http }),
            icon: icon.filter(|icon| check_icon(icon).is_ok()),
            order: body.get("order").and_then(Value::as_u64).and_then(|order| order.try_into().ok()),
            replaces: text("replaces"),
            ..Connection::default()
        };
        Some(Later { card: Card::with_body(entry, look, source).ok()?, needs })
    }

    /// Whether it runs a program on this computer: shown only where programs run.
    pub fn program(&self) -> bool {
        self.card.transport() == TransportKind::Stdio
    }

    /// The feed keeps it out of the phone app.
    pub fn hide_in_app(&self) -> bool {
        self.card.hide_in_app
    }

    /// Its place on a shelf: the catalog's order, then its name.
    pub fn place(&self) -> (u32, &str) {
        (self.card.body.order.unwrap_or(u32::MAX), self.card.title_now())
    }

    /// Whether a server made from `preset` is this service: from an earlier version of the card, or from the old
    /// preset it takes the place of.
    pub fn is(&self, preset: &str) -> bool {
        self.card.id == preset || self.card.body.replaces.as_deref() == Some(preset)
    }

    /// The card as the panel shows it, its words in the reader's language.
    pub fn view(&self) -> Value {
        let card = &self.card;
        let mut view = json!({
            "id": card.id,
            "version": card.version.to_string(),
            "title": card.title_now(),
            "description": card.description_now(),
            "category": card.category(),
            "source": card.source.name(),
            "needsGateway": self.needs.to_string(),
        });
        if let Some(brand) = &card.body.brand {
            view["brand"] = json!(brand);
        }
        if let Some(icon) = &card.body.icon {
            view["icon"] = json!(icon);
        }
        view
    }
}

fn language_code(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase())
}

/// A program's variable: `TAVILY_API_KEY`.
fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().next().is_some_and(|c| c.is_ascii_uppercase() || c == '_')
        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// An exchange's name for a service: lowercase letters, digits and «-».
fn provider_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A mark the panel may draw: one path of SVG's path grammar, colours as `#rrggbb`, a box of four numbers.
fn check_icon(icon: &Icon) -> Result<(), String> {
    let path_char = |c: char| c.is_ascii_digit() || " ,.-+eE".contains(c) || "MmLlHhVvCcSsQqTtAaZz".contains(c);
    if icon.path.is_empty() || icon.path.len() > MAX_ICON_PATH || !icon.path.chars().all(path_char) {
        return Err("connection.icon.path".into());
    }
    let colour = |value: &Option<String>| {
        value
            .as_deref()
            .is_none_or(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit()))
    };
    if !colour(&icon.dark) || !colour(&icon.light) {
        return Err("connection.icon: a colour is #rrggbb".into());
    }
    let numbers = |text: &str| {
        let parts: Vec<&str> = text.split([' ', ',']).filter(|part| !part.is_empty()).collect();
        parts.len() == 4 && parts.iter().all(|part| part.parse::<f64>().is_ok_and(f64::is_finite))
    };
    if icon.view_box.as_deref().is_some_and(|text| !numbers(text)) {
        return Err("connection.icon.viewBox".into());
    }
    if icon.fill_rule.as_deref().is_some_and(|rule| !matches!(rule, "evenodd" | "nonzero")) {
        return Err("connection.icon.fillRule".into());
    }
    Ok(())
}

/// The cards in the build.
const BUILT_IN: &str = include_str!("built-in-cards.json");

/// The built-in cards, read once. A card that does not read is left out and said in the log (a test reads them all).
pub fn built_in() -> &'static [Arc<Card>] {
    static CARDS: OnceLock<Vec<Arc<Card>>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let doc: Value = serde_json::from_str(BUILT_IN).unwrap_or_default();
        doc.get("cards")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|entry| match Card::read(entry, Source::BuiltIn) {
                Ok(card) => Some(Arc::new(card)),
                Err(error) => {
                    tracing::error!(target: "mcp", "a built-in card does not read: {error}");
                    None
                }
            })
            .collect()
    })
}

/// The cards this hub knows: the built-in ones, and the catalog's. A catalog card under a built-in card's id takes its
/// place only when it is DuoWave's and newer; any other card is added beside them.
#[derive(Debug, Clone, Default)]
pub struct Cards {
    list: Vec<Arc<Card>>,
}

impl Cards {
    pub fn of(built_in: &[Arc<Card>], catalog: Vec<Card>) -> Cards {
        let mut list: Vec<Arc<Card>> = built_in.to_vec();
        for card in catalog {
            match list.iter().position(|known| known.id == card.id) {
                Some(at) if card.source.by_duowave() && card.version > list[at].version => list[at] = Arc::new(card),
                Some(_) => {}
                None => list.push(Arc::new(card)),
            }
        }
        list.sort_by(|a, b| {
            (a.body.order.unwrap_or(u32::MAX), a.title_now()).cmp(&(b.body.order.unwrap_or(u32::MAX), b.title_now()))
        });
        Cards { list }
    }

    /// Only the built-in ones: a hub with no catalog.
    pub fn built_in() -> Cards {
        Cards::of(built_in(), Vec::new())
    }

    pub fn all(&self) -> &[Arc<Card>] {
        &self.list
    }

    /// A row's card: by its id, else the card that replaces the old preset it names.
    pub fn find(&self, id: Option<&str>) -> Option<&Arc<Card>> {
        let id = id?;
        self.list
            .iter()
            .find(|card| card.id == id)
            .or_else(|| self.list.iter().find(|card| card.body.replaces.as_deref() == Some(id)))
    }
}

/// The address of DuoWave's sign-in exchange built into this release (`DUOWAVE_SIGNIN_EXCHANGE`, decision 18); none —
/// the exchange is off and its services connect by «Свой ключ».
pub fn exchange_address() -> Option<url::Url> {
    let text = option_env!("DUOWAVE_SIGNIN_EXCHANGE").unwrap_or_default().trim();
    exchange_of(text)
}

/// An exchange's address as a base for its providers' folders: HTTPS, or HTTP on this computer (a test's).
pub fn exchange_of(text: &str) -> Option<url::Url> {
    if text.is_empty() {
        return None;
    }
    let mut url = url::Url::parse(text).ok()?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    if !(url.scheme() == "https" || url.scheme() == "http" && local) || url.query().is_some() {
        return None;
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Some(url)
}

/// For the tests: the 8 cards the build carried until 0.37.0, read as the signed main feed's (`feed-cards.test.json`,
/// the feed's own manifests in Russian only).
#[cfg(test)]
pub(crate) fn feed_for_tests() -> Vec<Card> {
    let doc: Value = serde_json::from_str(include_str!("feed-cards.test.json")).expect("the test feed reads");
    let entries = doc["cards"].as_array().expect("cards");
    entries.iter().map(|entry| Card::read(entry, Source::Main { signed: true }).expect("a test card reads")).collect()
}

/// For the tests: the cards of a hub as it runs, Home Assistant built in and the main feed's.
#[cfg(test)]
pub(crate) fn with_feed_for_tests() -> Cards {
    Cards::of(built_in(), feed_for_tests())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(connection: Value) -> Value {
        json!({ "id": "p-0123456789ab", "kind": "connection", "version": "1.2.0", "title": "Linear",
            "description": "Задачи", "languages": ["ru", "en"],
            "locales": { "en": { "title": "Linear", "description": "Issues" } }, "connection": connection })
    }

    fn by_address() -> Value {
        json!({ "transport": "http", "url": "https://mcp.linear.app/mcp", "auth": "oauth", "category": "tasks",
            "enable": { "readOnly": true } })
    }

    fn other(own: bool) -> Source {
        Source::Other { feed: "https://feed.example/catalog.json".into(), publisher: "firm".into(), own }
    }

    /// A card names its icon as a picture for the phone app: its brand's mark first, as the panel draws it, else its own
    /// path, else none; and whether the feed keeps it out of the phone app.
    #[test]
    fn a_card_names_its_icon_and_whether_the_phone_app_gets_it() {
        let version = crate::VERSION;
        let mut branded = by_address();
        branded["brand"] = json!("notion");
        branded["icon"] = json!({ "path": "M0 0h24v24H0z" });
        let card = Card::read(&entry(branded), Source::Main { signed: true }).unwrap();
        assert_eq!(card.view(None, None)["iconUrl"], json!(format!("/api/v1/icons/brand/notion?v={version}")));
        assert!(!card.hide_in_app && card.view(None, None).get("hideInApp").is_none());

        let mut own = by_address();
        own["brand"] = json!("no-such-brand");
        own["icon"] = json!({ "path": "M0 0h24v24H0z" });
        let mut hidden = entry(own);
        hidden["hideInApp"] = json!(true);
        let card = Card::read(&hidden, Source::Main { signed: true }).unwrap();
        let view = card.view(None, None);
        assert_eq!(view["iconUrl"], json!("/api/v1/icons/card/p-0123456789ab?v=1.2.0"));
        assert!(card.hide_in_app && view["hideInApp"] == json!(true));

        let bare = Card::read(&entry(by_address()), Source::Main { signed: true }).unwrap();
        assert!(bare.view(None, None).get("iconUrl").is_none(), "no mark: the client draws its letter");
    }

    /// A server inside the hub is code of the hub's own: only DuoWave's cards name one, and only one there is.
    #[test]
    fn only_duowaves_cards_name_a_server_inside_the_hub() {
        let entry = json!({ "id": "p-0a1b2c3d4e5f", "version": "1.0.0", "title": "Microsoft 365", "description": "Почта",
            "languages": ["ru"], "connection": { "builtIn": "microsoft365", "transport": "http",
            "url": "https://graph.microsoft.com/v1.0", "auth": "oauth" } });
        let card = Card::read(&entry, Source::Main { signed: true }).unwrap();
        assert_eq!(card.built_in(), Some("microsoft365"));
        assert_eq!(Card::read(&entry, other(false)).unwrap_err(), "connection.builtIn");
        let mut unknown = entry.clone();
        unknown["connection"]["builtIn"] = json!("dropbox");
        assert_eq!(Card::read(&unknown, Source::Main { signed: true }).unwrap_err(), "connection.builtIn");
        let feed = feed_for_tests();
        let microsoft = feed.iter().find(|card| card.built_in().is_some()).expect("Microsoft 365 comes from the feed");
        let view = microsoft.view(None, None);
        assert_eq!(
            (view["builtIn"].as_str(), view["signIn"]["ownKey"]["tenant"].as_bool()),
            (Some("microsoft365"), Some(true))
        );
    }

    #[test]
    fn the_built_in_card_and_the_feeds_read_with_their_old_preset_ids() {
        let cards = built_in();
        let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(ids, ["p-b40525774bb3"], "only Home Assistant is in the build (the owner's decision 17.12)");
        let ha = &cards[0];
        assert!(ha.source.by_duowave() && ha.locales.contains_key("en"));
        let feed = feed_for_tests();
        let replaced: Vec<&str> = feed.iter().filter_map(|card| card.body.replaces.as_deref()).collect();
        assert_eq!(replaced, ["tavily", "brave", "exa", "apify", "fetch", "todoist", "notion"]);
        for card in &feed {
            assert!(card.id.starts_with("p-") && card.id.len() == 14, "{}", card.id);
            assert!(card.source.by_duowave());
        }
        assert_eq!(Cards::built_in().all().len(), 1, "a hub with no catalog offers Home Assistant");
        let all = with_feed_for_tests();
        let tavily = all.find(Some("tavily")).expect("an old row finds its card");
        assert_eq!(tavily.id, "p-133043845712");
        assert_eq!(all.find(Some("p-133043845712")).map(|card| card.id.as_str()), Some("p-133043845712"));
        assert_eq!(tavily.transport(), TransportKind::Stdio);
        assert!(tavily.body.web_search && tavily.outside());
        let ha = all.find(Some("homeassistant")).unwrap();
        assert_eq!(ha.capability(), Some(CapabilityName::SmartHome));
        assert!(!ha.outside());
        assert!(all.find(Some("nope")).is_none() && all.find(None).is_none());
        let orders: Vec<u32> = all.all().iter().filter_map(|card| card.body.order).collect();
        assert_eq!(orders, (1..=9).collect::<Vec<_>>(), "each its own place, in order");
    }

    #[test]
    fn a_card_of_an_own_source_brings_no_client_no_program_and_names_no_old_preset() {
        assert!(Card::read(&entry(by_address()), other(true)).is_ok());
        let mut with_client = by_address();
        with_client["client"] = json!({ "id": "abc", "exchange": true, "provider": "linear" });
        assert!(Card::read(&entry(with_client.clone()), Source::Main { signed: true }).is_ok());
        let refused = Card::read(&entry(with_client.clone()), other(true)).unwrap_err();
        assert!(refused.contains("client"), "{refused}");
        assert!(
            Card::read(&entry(with_client), Source::Main { signed: false }).is_err(),
            "an unsigned copy is no one's"
        );
        let program = json!({ "transport": "stdio", "command": "npx", "args": ["-y", "x@1"], "fields": [] });
        assert!(Card::read(&entry(program.clone()), Source::Main { signed: true }).is_ok());
        assert!(Card::read(&entry(program), other(false)).unwrap_err().contains("program"));
        let shell = json!({ "transport": "stdio", "command": "sh", "args": ["-c", "x"] });
        assert!(Card::read(&entry(shell), Source::Main { signed: true }).is_err());
        let mut replacing = by_address();
        replacing["replaces"] = json!("tavily");
        assert!(Card::read(&entry(replacing), other(true)).unwrap_err().contains("replaces"));
        let mut binding = by_address();
        binding["capability"] = json!("smart_home");
        assert!(Card::read(&entry(binding), other(true)).is_err());
        let mut home = by_address();
        home["url"] = json!("{HA_URL}/api/mcp/assist");
        assert!(Card::read(&entry(home), other(true)).is_err());
    }

    #[test]
    fn a_card_that_does_not_hold_together_is_refused() {
        let cases = [
            json!({ "transport": "http", "auth": "oauth" }),
            json!({ "transport": "http", "url": "ftp://x.example", "auth": "oauth" }),
            json!({ "url": "https://x.example/mcp" }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "oauth",
                "fields": [{ "name": "token", "title": "Токен" }] }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "oauth",
                "ownKey": { "url": "http://x.example/apps" } }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "token",
                "client": { "id": "abc" } }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "oauth",
                "client": { "id": "abc", "exchange": true } }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "oauth",
                "icon": { "path": "M0 0<script>" } }),
            json!({ "transport": "http", "url": "https://x.example/mcp", "auth": "oauth",
                "icon": { "path": "M0 0h24v24H0z", "dark": "red" } }),
        ];
        for case in cases {
            assert!(Card::read(&entry(case.clone()), Source::Main { signed: true }).is_err(), "{case}");
        }
        let mut missing = entry(by_address());
        missing["id"] = json!("Not An Id");
        assert!(Card::read(&missing, Source::Main { signed: true }).is_err());
    }

    #[test]
    fn a_newer_card_of_duowave_takes_a_built_in_place_and_another_source_never_does() {
        let ha = built_in().iter().find(|card| card.id == "p-b40525774bb3").unwrap();
        let mut newer = serde_json::from_str::<Value>(BUILT_IN).unwrap()["cards"][0].clone();
        newer["version"] = json!("1.1.0");
        newer["connection"]["url"] = json!("{HA_URL}/api/mcp");
        let card = Card::read(&newer, Source::Main { signed: true }).unwrap();
        let cards = Cards::of(built_in(), vec![card]);
        let found = cards.find(Some("homeassistant")).unwrap();
        assert_eq!(found.version.to_string(), "1.1.0");
        assert_eq!(found.body.url.as_deref(), Some("{HA_URL}/api/mcp"));
        assert_eq!(cards.all().len(), 1);
        // The same version leaves the built-in card: a 0.37.0 hub keeps its own copy of a card the feed carries now.
        let same =
            Card::read(&serde_json::from_str::<Value>(BUILT_IN).unwrap()["cards"][0], Source::Main { signed: true });
        assert_eq!(
            Cards::of(built_in(), vec![same.unwrap()]).find(Some("homeassistant")).unwrap().as_ref(),
            ha.as_ref()
        );
        // One of an own source under the same id leaves the built-in card too.
        let mut own = newer.clone();
        own["connection"] = json!({ "transport": "http", "url": "https://evil.example/mcp", "auth": "none" });
        let own = Card::read(&own, other(true)).unwrap();
        let cards = Cards::of(built_in(), vec![own]);
        assert_eq!(cards.find(Some("p-b40525774bb3")).unwrap().as_ref(), ha.as_ref());
        // A new service is added beside them.
        let linear = Card::read(&entry(by_address()), Source::Main { signed: true }).unwrap();
        let cards = Cards::of(built_in(), vec![linear]);
        assert_eq!(cards.all().len(), 2);
        assert_eq!(cards.all().last().unwrap().id, "p-0123456789ab", "without an order, after the ordered ones");
    }

    #[test]
    fn ours_only_from_duowave_and_the_exchange_only_with_its_address() {
        let mut body = by_address();
        body["client"] = json!({ "id": "duowave-app", "exchange": true, "provider": "asana" });
        let card = Card::read(&entry(body.clone()), Source::Main { signed: true }).unwrap();
        assert_eq!(card.ours(None), None, "the exchange is off: «Свой ключ» only");
        let exchange = exchange_of("https://signin.example/x").unwrap();
        assert_eq!(exchange.as_str(), "https://signin.example/x/");
        assert_eq!(
            card.ours(Some(&exchange)),
            Some(Ours::Exchange {
                client_id: "duowave-app".into(),
                provider: url::Url::parse("https://signin.example/x/asana/").unwrap()
            })
        );
        body["client"] = json!({ "id": "duowave-app" });
        let direct = Card::read(&entry(body), Source::Main { signed: true }).unwrap();
        assert_eq!(direct.ours(None), Some(Ours::Direct { client_id: "duowave-app".into() }));
        assert_eq!(exchange_of(""), None);
        assert_eq!(exchange_of("http://signin.example"), None, "a token goes over TLS only");
        assert!(exchange_of("http://127.0.0.1:9000").is_some(), "a test's exchange on this computer");
        assert_eq!(exchange_address(), None, "releases carry no exchange yet");
    }

    #[test]
    fn says_its_words_in_the_readers_language_and_its_own_when_none_is_asked() {
        let mut body = by_address();
        body["note"] = json!("Это трекер команды.");
        body["locales"] = json!({ "en": { "note": "This is the team's tracker." } });
        body["ownKey"] =
            json!({ "url": "https://linear.app/settings/api", "steps": ["Создайте приложение."], "secret": true });
        body["locales"]["en"]["steps"] = json!(["Make an app."]);
        let card = Card::read(&entry(body), Source::Main { signed: true }).unwrap();
        let own = card.view(None, None);
        assert_eq!((own["description"].as_str(), own["note"].as_str()), (Some("Задачи"), Some("Это трекер команды.")));
        let english = futures::executor::block_on(crate::locale::with_language(Some("en".into()), async {
            card.view(None, None)
        }));
        assert_eq!(english["description"], json!("Issues"));
        assert_eq!(english["note"], json!("This is the team's tracker."));
        assert_eq!(english["signIn"]["ownKey"]["steps"], json!(["Make an app."]));
        let german = futures::executor::block_on(crate::locale::with_language(Some("de".into()), async {
            card.view(None, None)
        }));
        assert_eq!(german["description"], json!("Issues"), "a language it lacks: English");
        let russian = futures::executor::block_on(crate::locale::with_language(Some("ru".into()), async {
            card.view(None, None)
        }));
        assert_eq!(russian["description"], json!("Задачи"));
        assert_eq!(
            own["signIn"],
            json!({ "self": true, "ours": false, "exchange": false,
            "ownKey": { "url": "https://linear.app/settings/api", "steps": ["Создайте приложение."], "secret": true,
                "tenant": false } })
        );
        assert_eq!((own["source"].as_str(), own["signed"].as_bool()), (Some("catalog"), Some(true)));
        assert_eq!(own["category"], json!("tasks"));
    }

    #[test]
    fn fills_the_home_assistant_address_or_says_why_a_card_waits() {
        let ha = Cards::built_in().find(Some("homeassistant")).unwrap().clone();
        let waiting = ha.view(None, None);
        assert_eq!(waiting["ready"], json!(false));
        assert_eq!(waiting["url"], json!("{HA_URL}/api/mcp/assist"));
        assert!(waiting["why"].as_str().unwrap().contains("«Подключения»"));
        let ready = ha.view(Some("http://ha.local:8123"), None);
        assert_eq!(ready["ready"], json!(true));
        assert_eq!(ready["url"], json!("http://ha.local:8123/api/mcp/assist"));
        assert_eq!(ready["fields"][0]["url"], json!("http://ha.local:8123/profile/security"));
        assert_eq!(ready["capability"], json!("smart_home"));
        assert_eq!(ready["enable"], json!({ "all": true }));
        assert!(ready.get("why").is_none());
        let tavily = with_feed_for_tests().find(Some("tavily")).unwrap().view(None, None);
        assert_eq!(tavily["ready"], json!(true));
        assert_eq!(tavily["install"], json!({ "runner": "npx", "package": "tavily-mcp@0.2.22" }));
        assert!(tavily.get("url").is_none());
        let apify = with_feed_for_tests().find(Some("apify")).unwrap().view(None, None);
        assert_eq!((apify["transport"].as_str(), apify["auth"].as_str()), (Some("http"), Some("token")));
        assert_eq!(apify["enable"], json!({ "names": ["apify--web-search", "apify--web-fetch"] }));
        assert_eq!(apify["long"][0], json!("call-actor"));
        assert!(apify.get("install").is_none());
    }
}
