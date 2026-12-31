//! The home's DuoWave account, as the cloud hub tells it (docs/plans/cloud-subscription-contract.md, contract 2): the
//! plan, the services it holds, the pockets of budget and the pages of the cabinet. Here are the types every floor
//! reads and the board they share. «Мозг» asks the cloud hub and writes the answer on the board
//! (dialog/brain/account.rs), hearing and voice read their part of it (speech/cloud_speech.rs), the agent's machine
//! reads its own (own_agent).
//!
//! The cloud hub knows the money, the gateway knows the home (the contract's rule 3): nothing here holds a price, only
//! shares and dates. A value this build does not know is skipped, never an error (rule 6).

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, RwLock};

use chrono::{DateTime, Duration, Utc};
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The newest contract this build speaks: `x-duowave-contract`.
pub const CONTRACT: u32 = 2;
/// A use held by a refusal is tried again this often, as a paused provider is (dialog/llm/limits.rs).
const PROBE_EVERY_MINUTES: i64 = 15;
/// A pocket is near its end from this share on: the card turns yellow.
pub const NEAR_PERCENT: u8 = 80;
/// The home says once that a pocket is almost spent.
pub const LAST_PERCENT: u8 = 95;

/// What a counted call is for (the contract's section 4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Use {
    /// Models for the conversation and the home's own running.
    #[default]
    Talk,
    /// Models for works: an agent's tasks, the Workshop's builds, screen control.
    Agent,
    Hearing,
    Voice,
    /// The running time of the agent's machine in the cloud.
    Machine,
}

impl Use {
    pub const ALL: [Use; 5] = [Use::Talk, Use::Agent, Use::Hearing, Use::Voice, Use::Machine];

    pub fn as_str(self) -> &'static str {
        match self {
            Use::Talk => "talk",
            Use::Agent => "agent",
            Use::Hearing => "hearing",
            Use::Voice => "voice",
            Use::Machine => "machine",
        }
    }

    pub fn parse(text: &str) -> Option<Use> {
        Use::ALL.into_iter().find(|usage| usage.as_str() == text)
    }
}

/// Where a plan stands: none and none before, served, served until the period's end though the payment did not pass,
/// or over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanState {
    #[default]
    None,
    Active,
    Grace,
    Ended,
}

impl PlanState {
    fn parse(text: &str) -> Option<PlanState> {
        match text {
            "none" => Some(PlanState::None),
            "active" => Some(PlanState::Active),
            "grace" => Some(PlanState::Grace),
            "ended" => Some(PlanState::Ended),
            _ => None,
        }
    }

    /// Calls are served now.
    pub fn served(self) -> bool {
        matches!(self, PlanState::Active | PlanState::Grace)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The cloud hub's own word for the plan (`trial`, `plus`, `plus_agent`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// The plan's name for a person, in the language the gateway asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub state: PlanState,
    /// It pays itself again at the period's end.
    #[serde(default)]
    pub renews: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<DateTime<Utc>>,
}

/// Hearing or voice as the plan holds it: the name the gateway sends and the limits of one call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Speech {
    pub model: String,
    /// Another address than the key's own, when the service stands elsewhere (rule 9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_upload_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_input_chars: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<String>,
    /// The languages it takes; None — any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub languages: Option<Vec<String>>,
}

/// The agent's machine as the plan holds it: the releases of each box the cloud hub can run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineService {
    #[serde(default)]
    pub boxes: BTreeMap<String, Vec<u32>>,
}

/// Decision models as the plan holds them (the contract's 6.1): the name the gateway would send. Nothing here calls
/// them yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decisions {
    pub model: String,
}

/// What the plan holds. A service that is absent is not included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Services {
    #[serde(default)]
    pub thinking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hearing: Option<Speech>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<Speech>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<MachineService>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decisions: Option<Decisions>,
}

/// A day's limit inside a pocket, as the trial has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PocketDay {
    pub used: u64,
    pub limit: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
}

/// A share of budget with its own limit, in our tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pocket {
    /// `plan`, `agent`, `machine`, `topup` are known here; another id comes with a title.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub covers: Vec<Use>,
    pub used: u64,
    pub limit: u64,
    /// When it is full again if the plan renews; None — it never refills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
    /// When it goes away with what is left in it (bought tokens); None — never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<PocketDay>,
}

/// The pockets this build has its own words for.
pub const POCKET_PLAN: &str = "plan";
pub const POCKET_AGENT: &str = "agent";
pub const POCKET_MACHINE: &str = "machine";
pub const POCKET_TOPUP: &str = "topup";

/// Where a pocket stands by its share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Fine,
    /// From `NEAR_PERCENT` on.
    Near,
    /// From `LAST_PERCENT` on: said once.
    Last,
    Out,
}

impl Pocket {
    /// The share spent, 0–100: what is spent may pass the limit by the last call let through.
    pub fn percent(&self) -> u8 {
        if self.limit == 0 {
            return 100;
        }
        (self.used.saturating_mul(100) / self.limit).min(100) as u8
    }

    /// It has room now: something is left of it and of its day, and it has not gone away. A pocket whose reset has
    /// come is full again, whatever the last answer counted.
    pub fn room(&self, now: DateTime<Utc>) -> bool {
        let refilled = self.resets_at.is_some_and(|at| at <= now);
        let day_spent =
            self.day.as_ref().is_some_and(|day| day.used >= day.limit && day.resets_at.is_none_or(|at| at > now));
        (self.used < self.limit || refilled) && !day_spent && self.expires_at.is_none_or(|at| at > now)
    }

    /// When it has room again, as far as its own dates tell: the day's reset when only the day is spent, else the
    /// pocket's own. None — it has room now, or it never refills.
    pub fn back_at(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if self.room(now) {
            return None;
        }
        let spent = self.used >= self.limit;
        match &self.day {
            Some(day) if !spent => day.resets_at,
            _ => self.resets_at,
        }
    }

    pub fn level(&self, now: DateTime<Utc>) -> Level {
        match self.percent() {
            _ if !self.room(now) => Level::Out,
            share if share >= LAST_PERCENT => Level::Last,
            share if share >= NEAR_PERCENT => Level::Near,
            _ => Level::Fine,
        }
    }

    /// One the gateway has its own words for; any other is shown by its title.
    pub fn known(&self) -> bool {
        matches!(self.id.as_str(), POCKET_PLAN | POCKET_AGENT | POCKET_MACHINE | POCKET_TOPUP)
    }
}

/// The pages of the cabinet. A link that is absent is an offer that is not made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plans: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<String>,
}

impl Links {
    pub fn of(&self, name: &str) -> Option<&str> {
        match name {
            "plans" => self.plans.as_deref(),
            "topup" => self.topup.as_deref(),
            "manage" => self.manage.as_deref(),
            "usage" => self.usage.as_deref(),
            _ => None,
        }
    }
}

/// One pocket's numbers as an answer's headers named them (`x-budget-*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PocketSeen {
    pub id: String,
    pub used: u64,
    pub limit: u64,
    pub resets_at: Option<DateTime<Utc>>,
}

impl PocketSeen {
    /// The pocket an answer's headers name (contract 2, section 2): the one that paid the call, or the one that
    /// refused it. None — the answer names none (a cloud hub of contract 1, or a call that is not counted).
    pub fn of_headers(headers: &HeaderMap) -> Option<PocketSeen> {
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::trim);
        let id = text("x-budget-pocket").filter(|id| {
            (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })?;
        Some(PocketSeen {
            id: id.to_string(),
            used: text("x-budget-used")?.parse().ok()?,
            limit: text("x-budget-limit")?.parse().ok()?,
            resets_at: text("x-budget-resets").and_then(header_time),
        })
    }
}

fn header_time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text.trim()).ok().map(|at| at.with_timezone(&Utc))
}

/// The account as the cloud hub answered `GET /v1/account`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub contract: u32,
    /// The cloud hub's clock when it answered: the truth for its dates (rule 8).
    pub now: DateTime<Utc>,
    /// This gateway's clock when the answer came.
    pub at: DateTime<Utc>,
    #[serde(default)]
    pub plan: Plan,
    #[serde(default)]
    pub services: Services,
    /// The pockets, in the order they are spent.
    #[serde(default)]
    pub budget: Vec<Pocket>,
    #[serde(default)]
    pub links: Links,
}

fn text(value: Option<&Value>, max: usize) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(max).collect())
}

fn time(value: Option<&Value>) -> Option<DateTime<Utc>> {
    let text = value.and_then(Value::as_str)?;
    DateTime::parse_from_rfc3339(text.trim()).ok().map(|at| at.with_timezone(&Utc))
}

/// An id as the contract writes them: a short word of `a-z0-9_-`.
fn word(value: Option<&Value>, max: usize) -> Option<String> {
    text(value, max).filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.'))
}

fn speech(value: Option<&Value>, dev: Option<&DevCloud>) -> Option<Speech> {
    let service = value.filter(|service| service.get("included").and_then(Value::as_bool) == Some(true))?;
    Some(Speech {
        model: word(service.get("model"), 120)?,
        base_url: text(service.get("base_url"), 512).and_then(|url| trusted_in(&url, dev)),
        max_upload_bytes: service.get("max_upload_bytes").and_then(Value::as_u64),
        max_input_chars: service.get("max_input_chars").and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32),
        formats: service
            .get("formats")
            .and_then(Value::as_array)
            .map(|formats| formats.iter().filter_map(|format| word(Some(format), 16)).take(16).collect())
            .unwrap_or_default(),
        languages: service
            .get("languages")
            .and_then(Value::as_array)
            .map(|languages| languages.iter().filter_map(|tag| word(Some(tag), 35)).take(200).collect()),
    })
}

fn pocket(value: &Value) -> Option<Pocket> {
    let id = word(value.get("id"), 40)?;
    let covers = value
        .get("covers")
        .and_then(Value::as_array)
        .map(|covers| covers.iter().filter_map(Value::as_str).filter_map(Use::parse).collect())
        .unwrap_or_default();
    let day = value.get("day").filter(|day| day.is_object()).and_then(|day| {
        Some(PocketDay {
            used: day.get("used").and_then(Value::as_u64)?,
            limit: day.get("limit").and_then(Value::as_u64)?,
            resets_at: time(day.get("resets_at")),
        })
    });
    Some(Pocket {
        title: text(value.get("title"), 80),
        covers,
        used: value.get("used").and_then(Value::as_u64)?,
        limit: value.get("limit").and_then(Value::as_u64)?,
        resets_at: time(value.get("resets_at")),
        expires_at: time(value.get("expires_at")),
        day,
        id,
    })
}

impl Account {
    /// The cloud hub's answer; None when it is no account of contract 2 (no `contract`, no clock).
    pub fn of(body: &Value, at: DateTime<Utc>) -> Option<Account> {
        Account::of_in(body, at, dev_cloud())
    }

    /// As `of`, with the developer's address given (tests).
    pub fn of_in(body: &Value, at: DateTime<Utc>, dev: Option<&DevCloud>) -> Option<Account> {
        let contract = body.get("contract").and_then(Value::as_u64).filter(|contract| *contract >= 2)? as u32;
        let now = time(body.get("now"))?;
        let plan = body.get("plan").filter(|plan| plan.is_object());
        let period = plan.and_then(|plan| plan.get("period"));
        let services = body.get("services");
        let included = |name: &str| {
            services
                .and_then(|services| services.get(name))
                .filter(|service| service.get("included").and_then(Value::as_bool) == Some(true))
        };
        let links = body.get("links");
        let link =
            |name: &str| text(links.and_then(|links| links.get(name)), 512).and_then(|url| trusted_in(&url, dev));
        Some(Account {
            contract,
            now,
            at,
            plan: Plan {
                tier: plan.and_then(|plan| word(plan.get("tier"), 40)),
                title: plan.and_then(|plan| text(plan.get("title"), 80)),
                state: plan
                    .and_then(|plan| plan.get("state"))
                    .and_then(Value::as_str)
                    .and_then(PlanState::parse)
                    .unwrap_or_default(),
                renews: plan.and_then(|plan| plan.get("renews")).and_then(Value::as_bool).unwrap_or(false),
                started_at: time(period.and_then(|period| period.get("started_at"))),
                ends_at: time(period.and_then(|period| period.get("ends_at"))),
            },
            services: Services {
                thinking: included("thinking").is_some(),
                hearing: speech(services.and_then(|services| services.get("hearing")), dev),
                voice: speech(services.and_then(|services| services.get("voice")), dev),
                machine: included("machine").map(|machine| MachineService {
                    boxes: machine
                        .get("boxes")
                        .and_then(Value::as_object)
                        .map(|boxes| {
                            boxes
                                .iter()
                                .filter(|(name, _)| word(Some(&Value::String((*name).clone())), 40).is_some())
                                .map(|(name, releases)| {
                                    let releases = releases
                                        .as_array()
                                        .map(|list| {
                                            list.iter()
                                                .filter_map(Value::as_u64)
                                                .map(|n| n.min(u32::MAX as u64) as u32)
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    (name.clone(), releases)
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                }),
                decisions: included("decisions")
                    .and_then(|decisions| word(decisions.get("model"), 120))
                    .map(|model| Decisions { model }),
            },
            budget: body
                .get("budget")
                .and_then(Value::as_array)
                .map(|pockets| pockets.iter().take(32).filter_map(pocket).collect())
                .unwrap_or_default(),
            links: Links { plans: link("plans"), topup: link("topup"), manage: link("manage"), usage: link("usage") },
        })
    }

    /// The moment `now` here is on the cloud hub's clock: its dates are compared with it, not with this computer's.
    pub fn clock(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.now + (now - self.at)
    }

    pub fn pocket(&self, id: &str) -> Option<&Pocket> {
        self.budget.iter().find(|pocket| pocket.id == id)
    }

    /// The pockets that pay for a use, in the order they are spent.
    pub fn covering(&self, usage: Use) -> impl Iterator<Item = &Pocket> {
        self.budget.iter().filter(move |pocket| pocket.covers.contains(&usage))
    }

    /// The use is in the account at all: a pocket covers it, a bought one too. One that no pocket covers is not in the
    /// plan, and its calls would be refused with `service_not_in_plan` (the contract's section 4, point 3).
    pub fn covers(&self, usage: Use) -> bool {
        self.covering(usage).next().is_some()
    }

    /// Whether a use has budget now: None — no pocket covers it.
    pub fn room(&self, usage: Use, now: DateTime<Utc>) -> Option<bool> {
        let clock = self.clock(now);
        let mut covering = self.covering(usage).peekable();
        covering.peek()?;
        Some(covering.any(|pocket| pocket.room(clock)))
    }

    /// The pocket a call of this use is paid from now: the first that covers it and has room. With none left, the one
    /// a refusal would name: the plan's own for the use (the one with a reset), else the first that covers it.
    pub fn paying(&self, usage: Use, now: DateTime<Utc>) -> Option<&Pocket> {
        let clock = self.clock(now);
        self.covering(usage)
            .find(|pocket| pocket.room(clock))
            .or_else(|| self.covering(usage).find(|pocket| pocket.resets_at.is_some()))
            .or_else(|| self.covering(usage).next())
    }

    /// What an answer's headers said of one pocket: its numbers now. A pocket the account did not list is added at the
    /// end, covering nothing known.
    pub fn seen(&mut self, seen: &PocketSeen) {
        match self.budget.iter_mut().find(|pocket| pocket.id == seen.id) {
            Some(pocket) => {
                pocket.used = seen.used;
                pocket.limit = seen.limit;
                if seen.resets_at.is_some() {
                    pocket.resets_at = seen.resets_at;
                }
            }
            None => self.budget.push(Pocket {
                id: seen.id.clone(),
                title: None,
                covers: Vec::new(),
                used: seen.used,
                limit: seen.limit,
                resets_at: seen.resets_at,
                expires_at: None,
                day: None,
            }),
        }
    }
}

// ───────── The addresses the gateway will call (rule 9) ─────────

/// DuoWave's own domains: an address the cloud hub names is called only under one of them.
const OWN_DOMAINS: [&str; 2] = ["duowave.dev", "duowave.app"];
/// DuoWave's API and cabinet, as the presets name them.
const API_ORIGIN: &str = "https://api.duowave.dev";
const CABINET_ORIGIN: &str = "https://my.duowave.app";
/// A developer's cloud hub in place of DuoWave's API (`scripts/dev/cloud-hub.mjs`, or the cloud's own stack run on
/// this computer): its origin, as `http://127.0.0.1:8787`. Read once at the start, and only from the environment of the
/// person who starts the gateway. With it set, rule 9 also lets through `http` and `ws` on this computer itself.
pub const DEV_CLOUD_ENV: &str = "DUOWAVE_DEV_CLOUD";
/// The developer's cabinet in place of `my.duowave.app`, when it stands at another origin than the API.
pub const DEV_CABINET_ENV: &str = "DUOWAVE_DEV_CABINET";

/// A developer's cloud hub: where its API and its cabinet stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevCloud {
    pub api: String,
    pub cabinet: String,
}

impl DevCloud {
    /// From the two addresses as given; None without a usable address of the API.
    pub fn of(api: &str, cabinet: Option<&str>) -> Option<DevCloud> {
        let api = dev_origin(api)?;
        let cabinet = cabinet.and_then(dev_origin).unwrap_or_else(|| api.clone());
        Some(DevCloud { api, cabinet })
    }
}

/// The developer's cloud hub, when the environment names one: origins on this computer only.
pub fn dev_cloud() -> Option<&'static DevCloud> {
    static DEV: OnceLock<Option<DevCloud>> = OnceLock::new();
    DEV.get_or_init(|| {
        let api = std::env::var(DEV_CLOUD_ENV).ok()?;
        DevCloud::of(&api, std::env::var(DEV_CABINET_ENV).ok().as_deref())
    })
    .as_ref()
}

/// Whether a host is this computer itself.
fn here(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// A developer's address as it may be used: http on this computer itself, nothing else.
fn dev_origin(given: &str) -> Option<String> {
    let url = url::Url::parse(given.trim()).ok()?;
    let host = url.host_str()?;
    (url.scheme() == "http" && here(host) && url.username().is_empty() && url.password().is_none())
        .then(|| url.origin().ascii_serialization())
}

/// An address of DuoWave's own as this gateway calls it: the developer's cloud hub in its place when one is set.
pub fn own_address(address: &str) -> String {
    own_address_in(address, dev_cloud())
}

pub fn own_address_in(address: &str, dev: Option<&DevCloud>) -> String {
    let Some(dev) = dev else { return address.to_string() };
    for (origin, instead) in [(API_ORIGIN, &dev.api), (CABINET_ORIGIN, &dev.cabinet)] {
        if let Some(rest) = address.strip_prefix(origin).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
            return format!("{instead}{rest}");
        }
    }
    address.to_string()
}

/// An address the cloud hub gave, as the gateway may call it (rule 9): `https` or `wss`, the host `duowave.dev` or
/// `duowave.app` or a name under one of them, no login in it. None — dropped, and the gateway goes on without it.
pub fn trusted(address: &str) -> Option<String> {
    trusted_in(address, dev_cloud())
}

pub fn trusted_in(address: &str, dev: Option<&DevCloud>) -> Option<String> {
    let url = url::Url::parse(address.trim()).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let own = OWN_DOMAINS.iter().any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    let ours = matches!(url.scheme(), "https" | "wss") && own;
    // A developer's cloud hub names addresses on this computer, `ws` for the line: its parts stand at several ports.
    let devs = dev.is_some() && matches!(url.scheme(), "http" | "ws") && here(&host);
    (ours || devs).then(|| url.as_str().trim_end_matches('/').to_string())
}

// ───────── The board ─────────

/// Why a use is held back: every pocket for it is full, the plan is over, or the plan does not hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoldWhy {
    /// 402 `quota_exhausted`.
    Budget,
    /// 402 `no_access`.
    Ended,
    /// 403 `service_not_in_plan`.
    Absent,
    /// 401 `unauthorized`.
    Revoked,
}

/// A use the cloud hub refused: nothing of it is sent until its pocket has room again, the date came, or a probe is
/// due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hold {
    pub why: HoldWhy,
    /// The pocket the refusal named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pocket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    pub since: DateTime<Utc>,
    #[serde(skip)]
    next_probe: DateTime<Utc>,
    /// The person was told once.
    #[serde(skip)]
    told: bool,
}

impl Hold {
    pub fn new(why: HoldWhy, pocket: Option<String>, until: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Hold {
        Hold { why, pocket, until, since: now, next_probe: now + Duration::minutes(PROBE_EVERY_MINUTES), told: false }
    }

    /// The same refusal as another: the same reason about the same pocket.
    fn same(&self, other: &Hold) -> bool {
        self.why == other.why && self.pocket == other.pocket
    }
}

/// What a person chose when a use's budget ended (docs/plans/cloud-subscription.md, stage 3): go on with a key of
/// their own, or wait until the budget is full again. Buying tokens is no state: the hold ends when they are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Own,
    Wait,
}

impl Choice {
    pub fn as_str(self) -> &'static str {
        match self {
            Choice::Own => "own",
            Choice::Wait => "wait",
        }
    }

    pub fn parse(text: &str) -> Option<Choice> {
        match text {
            "own" => Some(Choice::Own),
            "wait" => Some(Choice::Wait),
            _ => None,
        }
    }
}

/// A person's answer for one use: it holds until that budget is full again, so the question is asked once per budget
/// and period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chosen {
    pub choice: Choice,
    /// The pocket the question was about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pocket: Option<String>,
    /// When that pocket is full again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    pub at: DateTime<Utc>,
}

/// Where a use stands for a person (stage 3): fine, near its end, out, going on with the person's own key, waiting,
/// or not in the plan at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UseState {
    Fine,
    Near,
    Out,
    Own,
    Waiting,
    Absent,
    /// The plan is over.
    Ended,
}

/// Where DuoWave's calls go and which secret holds the key: the provider «Мозг» signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The provider's id in «Мозг».
    pub provider: String,
    /// The key's base, `https://api.duowave.dev/v1`.
    pub base_url: String,
    /// The secret's id in the safe.
    pub key_id: String,
}

#[derive(Default)]
struct Board {
    /// The home turned the subscription on (`AccountBoard::turn`); off, nothing below is ever kept.
    on: bool,
    reach: Option<Reach>,
    account: Option<Account>,
    holds: BTreeMap<Use, Hold>,
    choices: BTreeMap<Use, Chosen>,
}

/// The account as the floors share it. One per gateway, made at its start.
///
/// It is turned off until «Мозг» turns it on by the home's setting (`DUOWAVE_SUBSCRIPTION`, a hidden developer's option
/// until the subscription is checked). Off, it keeps nothing it is told: nobody reaches DuoWave through it, no use is
/// held and nobody is asked, so every floor that asks the board goes on as if there were no subscription.
pub struct AccountBoard {
    board: RwLock<Board>,
    /// Bumped with every change, so who shows the account reads it again.
    changed: tokio::sync::watch::Sender<u64>,
    /// Somebody wants the account asked again now: a refusal came, a link was followed.
    asked: tokio::sync::Notify,
}

impl std::fmt::Debug for AccountBoard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AccountBoard(…)")
    }
}

impl Default for AccountBoard {
    fn default() -> Self {
        AccountBoard {
            board: RwLock::new(Board::default()),
            changed: tokio::sync::watch::channel(0).0,
            asked: tokio::sync::Notify::new(),
        }
    }
}

impl AccountBoard {
    pub fn new() -> Arc<AccountBoard> {
        Arc::new(AccountBoard::default())
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Board> {
        self.board.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Board> {
        self.board.write().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn bump(&self) {
        self.changed.send_modify(|version| *version = version.wrapping_add(1));
    }

    /// Whether the home has the subscription turned on.
    pub fn on(&self) -> bool {
        self.read().on
    }

    /// Turns the subscription on or off for every floor at once. What the board held goes either way: turned on, it is
    /// told anew who reaches DuoWave and what the account says.
    pub fn turn(&self, on: bool) {
        let mut board = self.write();
        if board.on == on {
            return;
        }
        *board = Board { on, ..Board::default() };
        drop(board);
        self.bump();
    }

    /// Every change of the board, for who shows it.
    pub fn changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Ask the cloud hub again now (the account's client waits for it).
    pub fn ask(&self) {
        self.asked.notify_one();
    }

    /// Resolves when somebody asked for a fresh account.
    pub async fn wanted(&self) {
        self.asked.notified().await;
    }

    pub fn reach(&self) -> Option<Reach> {
        self.read().reach.clone()
    }

    /// The provider that reaches DuoWave now, or none (signed out, removed): with none the account goes too.
    pub fn set_reach(&self, reach: Option<Reach>) {
        let mut board = self.write();
        let reach = reach.filter(|_| board.on);
        if board.reach == reach {
            return;
        }
        let same_provider = match (&board.reach, &reach) {
            (Some(old), Some(new)) => old.provider == new.provider && old.key_id == new.key_id,
            _ => false,
        };
        board.reach = reach;
        if !same_provider {
            board.account = None;
            board.holds.clear();
            board.choices.clear();
        }
        drop(board);
        self.bump();
    }

    pub fn account(&self) -> Option<Account> {
        self.read().account.clone()
    }

    /// A fresh answer of the cloud hub (None — it has no contract 2, or the key is gone). A hold whose use has room
    /// again ends at once: a purchase works without waiting for the next probe.
    pub fn set_account(&self, account: Option<Account>, now: DateTime<Utc>) {
        let mut board = self.write();
        let account = account.filter(|_| board.on);
        let mut changed = false;
        if let Some(account) = &account {
            let before = (board.holds.len(), board.choices.len());
            // A hold stays only while the account still gives its reason. A plan that ended while a budget was spent,
            // or changed to one without the use, leaves nothing that covers the use: the spent budget is no reason
            // then, and what the account says now is shown (`state`). An account that lists no pockets says nothing
            // about what covers a use.
            let over = !account.plan.state.served();
            board.holds.retain(|usage, hold| {
                let room = account.room(*usage, now);
                let uncovered = room.is_none() && (over || !account.budget.is_empty());
                match hold.why {
                    HoldWhy::Budget => room != Some(true) && !uncovered,
                    HoldWhy::Ended => over && room != Some(true),
                    HoldWhy::Absent => !account.covers(*usage) && !over,
                    // The cloud hub has just answered this very key: it is not refused. «Мозг» tries a model's key
                    // again by itself (its cell's probe), so the models' holds are its own to end.
                    HoldWhy::Revoked => matches!(usage, Use::Talk | Use::Agent),
                }
            });
            // A person's answer held until the budget is full again: it is, so the use returns by itself.
            board.choices.retain(|usage, _| account.room(*usage, now) != Some(true));
            changed = before != (board.holds.len(), board.choices.len());
        }
        if board.account == account && !changed {
            return;
        }
        board.account = account;
        drop(board);
        self.bump();
    }

    /// What an answer's headers said of one pocket.
    pub fn pocket_seen(&self, seen: &PocketSeen) {
        let mut board = self.write();
        let Some(account) = board.account.as_mut() else { return };
        let before = account.pocket(&seen.id).map(|pocket| (pocket.used, pocket.limit, pocket.resets_at));
        account.seen(seen);
        let after = account.pocket(&seen.id).map(|pocket| (pocket.used, pocket.limit, pocket.resets_at));
        drop(board);
        if before != after {
            self.bump();
        }
    }

    /// Hearing, voice or the machine as the plan holds it now, with where to call it: None without a plan that has
    /// it, without a key, or while the plan is over.
    pub fn speech(&self, usage: Use) -> Option<(Reach, Speech)> {
        let board = self.read();
        let account = board.account.as_ref()?;
        let service = match usage {
            Use::Hearing => account.services.hearing.clone(),
            Use::Voice => account.services.voice.clone(),
            _ => None,
        }?;
        Some((board.reach.clone()?, service))
    }

    /// The cloud hub refused a use: held from now, and the account is asked again. The same refusal once more keeps
    /// when it began and what the person was told of it.
    pub fn refused(&self, usage: Use, hold: Hold) {
        {
            let mut board = self.write();
            if !board.on {
                return;
            }
            let hold = match board.holds.get(&usage) {
                Some(before) if before.same(&hold) => Hold { since: before.since, told: before.told, ..hold },
                _ => hold,
            };
            board.holds.insert(usage, hold);
        }
        self.bump();
        self.ask();
    }

    /// A call of the use went through: nothing holds it, and a person's answer about its budget is over.
    pub fn served(&self, usage: Use) {
        let mut board = self.write();
        let held = board.holds.remove(&usage).is_some();
        let chosen = board.choices.remove(&usage).is_some();
        drop(board);
        if held || chosen {
            self.bump();
        }
    }

    /// A person's answer for a use whose budget ended.
    pub fn choose(&self, usage: Use, choice: Choice, now: DateTime<Utc>) -> Chosen {
        // What holds the use: a refusal's hold, else the account's own word of it (`closed`).
        let (pocket, until) = match self.closed(usage, now) {
            Some(hold) => (hold.pocket, hold.until),
            None => (None, None),
        };
        let mut board = self.write();
        let chosen = Chosen { choice, pocket, until, at: now };
        if board.on {
            board.choices.insert(usage, chosen.clone());
            drop(board);
            self.bump();
        }
        chosen
    }

    /// The answer that holds for a use now: one whose date came is over.
    pub fn chosen(&self, usage: Use, now: DateTime<Utc>) -> Option<Chosen> {
        let over = {
            let board = self.read();
            let chosen = board.choices.get(&usage)?;
            if chosen.until.is_none_or(|until| until > now) {
                return Some(chosen.clone());
            }
            true
        };
        if over && self.write().choices.remove(&usage).is_some() {
            self.bump();
        }
        None
    }

    /// The person said yes to their own key for this use, and that answer still holds.
    pub fn own_key(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.chosen(usage, now).is_some_and(|chosen| chosen.choice == Choice::Own)
    }

    /// The question that stands for a use (stage 3): its calls do not go out for the account's own reason (a spent
    /// budget, the plan over, a use the plan lacks) and the person has not answered yet. None once they chose their
    /// own key or to wait, and while the calls go out.
    pub fn asks(&self, usage: Use, now: DateTime<Utc>) -> Option<Hold> {
        if self.chosen(usage, now).is_some() {
            return None;
        }
        self.closed(usage, now).filter(|hold| hold.why != HoldWhy::Revoked)
    }

    /// Whether DuoWave takes calls of a use now, or the person's own key does in its place: false only while the
    /// account holds the use back and nobody said «на своём ключе». A work whose budget ended waits on this.
    pub fn lets(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.closed(usage, now).is_none() || self.own_key(usage, now)
    }

    /// The answers as they stand, to keep across a restart.
    pub fn choices(&self) -> BTreeMap<Use, Chosen> {
        self.read().choices.clone()
    }

    /// The answers kept from before the restart.
    pub fn restore_choices(&self, choices: BTreeMap<Use, Chosen>, now: DateTime<Utc>) {
        let mut board = self.write();
        let on = board.on;
        let kept = choices.into_iter().filter(|(_, chosen)| on && chosen.until.is_none_or(|at| at > now));
        board.choices = kept.collect();
    }

    /// Where a use stands for a person now.
    pub fn state(&self, usage: Use, now: DateTime<Utc>) -> UseState {
        let chosen = self.chosen(usage, now);
        let hold = self.hold(usage, now);
        let board = self.read();
        let account = board.account.as_ref();
        if let Some(chosen) = chosen {
            return match chosen.choice {
                Choice::Own => UseState::Own,
                Choice::Wait => UseState::Waiting,
            };
        }
        match hold.map(|hold| hold.why) {
            Some(HoldWhy::Absent) => return UseState::Absent,
            Some(HoldWhy::Ended | HoldWhy::Revoked) => return UseState::Ended,
            Some(HoldWhy::Budget) => return UseState::Out,
            None => {}
        }
        let Some(account) = account else { return UseState::Fine };
        match account.room(usage, now) {
            // Nothing covers the use: the plan is over, or it never held this use.
            None if account.plan.state == PlanState::Ended => UseState::Ended,
            None => UseState::Absent,
            Some(false) => UseState::Out,
            Some(true) => match account.paying(usage, now).map(|pocket| pocket.level(account.clock(now))) {
                Some(Level::Near | Level::Last) => UseState::Near,
                _ => UseState::Fine,
            },
        }
    }

    /// The hold of a use now, if any: one whose date came is over.
    pub fn hold(&self, usage: Use, now: DateTime<Utc>) -> Option<Hold> {
        let over = {
            let board = self.read();
            let hold = board.holds.get(&usage)?;
            if hold.until.is_none_or(|until| until > now) {
                return Some(hold.clone());
            }
            true
        };
        if over && self.write().holds.remove(&usage).is_some() {
            self.bump();
        }
        None
    }

    /// Why calls of a use do not go out now, for the uses nobody probes (hearing, voice, the machine): the hold a
    /// refusal left, else what the account says beforehand (no pocket for the use, or none with room), written as a
    /// hold so both have the same words. None — they go out. An account that lists no pockets says nothing of that,
    /// and neither does a cloud hub that gave no account yet.
    pub fn closed(&self, usage: Use, now: DateTime<Utc>) -> Option<Hold> {
        if let Some(hold) = self.hold(usage, now) {
            return Some(hold);
        }
        let board = self.read();
        let account = board.account.as_ref().filter(|account| !account.budget.is_empty())?;
        match account.room(usage, now) {
            Some(true) => None,
            Some(false) => {
                let pocket = account.paying(usage, now);
                let back = pocket.and_then(|pocket| pocket.back_at(account.clock(now)));
                Some(Hold::new(HoldWhy::Budget, pocket.map(|pocket| pocket.id.clone()), back, now))
            }
            None if account.plan.state == PlanState::Ended => Some(Hold::new(HoldWhy::Ended, None, None, now)),
            None => Some(Hold::new(HoldWhy::Absent, None, None, now)),
        }
    }

    /// Whether calls of a use go out now (`closed`).
    pub fn open(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.closed(usage, now).is_none()
    }

    /// `closed` by this computer's clock, for the floors that keep no dates of their own.
    pub fn closed_now(&self, usage: Use) -> Option<Hold> {
        self.closed(usage, Utc::now())
    }

    /// `open` by this computer's clock.
    pub fn open_now(&self, usage: Use) -> bool {
        self.open(usage, Utc::now())
    }

    /// The end that is near for a use: one pocket alone still pays for it, and that one is almost spent. Written as
    /// the hold the end will bring (the pocket a refusal would name, with its date), so its words can be kept ahead
    /// in a voice that will not speak by then.
    pub fn near_end(&self, usage: Use, now: DateTime<Utc>) -> Option<Hold> {
        let board = self.read();
        let account = board.account.as_ref()?;
        let clock = account.clock(now);
        let mut paying = account.covering(usage).filter(|pocket| pocket.room(clock));
        let last = paying.next()?;
        if paying.next().is_some() || last.level(clock) < Level::Near {
            return None;
        }
        let named = account.covering(usage).find(|pocket| pocket.resets_at.is_some()).unwrap_or(last);
        Some(Hold::new(HoldWhy::Budget, Some(named.id.clone()), named.resets_at, now))
    }

    /// `near_end` by this computer's clock.
    pub fn near_end_now(&self, usage: Use) -> Option<Hold> {
        self.near_end(usage, Utc::now())
    }

    /// A hold of this kind as of now, for the words of a state no refusal brought (a service the account stopped
    /// listing).
    pub fn hold_now(why: HoldWhy) -> Hold {
        Hold::new(why, None, None, Utc::now())
    }

    /// Right before a call of a use: true — it may go (nothing holds it, or its probe is due: one call in a while
    /// tries the cloud hub again).
    pub fn may(&self, usage: Use, now: DateTime<Utc>) -> bool {
        if self.hold(usage, now).is_none() {
            return true;
        }
        let mut board = self.write();
        match board.holds.get_mut(&usage) {
            Some(hold) if hold.next_probe <= now => {
                hold.next_probe = now + Duration::minutes(PROBE_EVERY_MINUTES);
                true
            }
            Some(_) => false,
            None => true,
        }
    }

    /// Whether the person is to be told of a use's hold now: once per hold.
    pub fn take_telling(&self, usage: Use) -> Option<Hold> {
        let mut board = self.write();
        let hold = board.holds.get_mut(&usage).filter(|hold| !hold.told)?;
        hold.told = true;
        Some(hold.clone())
    }
}

// ───────── Hearing and voice: the calls that are no model's ─────────

/// What a refusal of hearing or voice means for what comes next (the contract's section 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The use is held from now on: its budget is spent, the plan is over or lacks it, or the key is refused. The
    /// next way the home has takes the phrase, and nothing more is sent until the hold ends.
    Held(HoldWhy),
    /// The plan does not hold the asked voice (403 `voice_not_in_plan`): the default one is taken.
    Voice,
    /// The sound is over the limit of one call (413 `too_large`): it is cut into parts.
    TooLarge,
    /// The cloud hub is busy or failed: this call alone is lost.
    Passing,
}

/// A call the cloud hub refused in a way that holds its use: an error the callers tell from an engine that broke.
/// The next way the home has takes the phrase, and nothing says that a voice or a hearing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub usage: Use,
    pub why: HoldWhy,
}

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DuoWave's {} is held ({:?})", self.usage.as_str(), self.why)
    }
}

impl std::error::Error for Held {}

/// Whether an error is a hold of DuoWave's, not a failure.
pub fn held_of(error: &anyhow::Error) -> Option<Held> {
    error.downcast_ref::<Held>().copied()
}

/// A call to the cloud hub with the mark of the contract this build speaks (section 2).
pub fn marked(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request.header("x-duowave-contract", CONTRACT.to_string())
}

/// The calls of one use that is no model's (hearing, voice): how contract 2 marks them and what their answers tell
/// the board. A model's calls are counted by «Мозг» (dialog/llm/limits.rs), which knows its own limits besides.
#[derive(Clone, Debug)]
pub struct Counted {
    board: Arc<AccountBoard>,
    usage: Use,
}

impl Counted {
    pub fn new(board: Arc<AccountBoard>, usage: Use) -> Counted {
        Counted { board, usage }
    }

    pub fn usage(&self) -> Use {
        self.usage
    }

    /// The mark every call to the cloud hub carries (the contract's section 2). The use is the address's own.
    pub fn mark(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        marked(request)
    }

    /// `answered` by this computer's clock.
    pub fn answered_now(&self, status: u16, headers: &HeaderMap) -> Option<Refusal> {
        self.answered(status, headers, Utc::now())
    }

    /// Whether calls of the use go out now (`AccountBoard::open`).
    pub fn open(&self) -> bool {
        self.board.open(self.usage, Utc::now())
    }

    /// The error of a refusal that holds the use, for the caller to pass on.
    pub fn held(&self, why: HoldWhy) -> anyhow::Error {
        anyhow::Error::new(Held { usage: self.usage, why })
    }

    /// An answer came. The pocket it names goes to the board. A call that went through ends the use's hold. A
    /// refusal is read for what follows, and holds the use where the contract says so: None — the call went through.
    pub fn answered(&self, status: u16, headers: &HeaderMap, now: DateTime<Utc>) -> Option<Refusal> {
        let seen = PocketSeen::of_headers(headers);
        if let Some(seen) = &seen {
            self.board.pocket_seen(seen);
        }
        if (200..300).contains(&status) {
            self.board.served(self.usage);
            return None;
        }
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::trim);
        let code = text("x-duowave-code").unwrap_or_default().to_ascii_lowercase();
        let after = text("retry-after")
            .and_then(|seconds| seconds.parse::<i64>().ok())
            .filter(|seconds| (1..=366 * 86_400).contains(seconds))
            .map(|seconds| now + Duration::seconds(seconds));
        let pocket = seen.as_ref().map(|seen| seen.id.clone());
        let hold = |why: HoldWhy, until: Option<DateTime<Utc>>| {
            self.board.refused(self.usage, Hold::new(why, pocket.clone(), until, now));
            Some(Refusal::Held(why))
        };
        match (status, code.as_str()) {
            (401, _) => hold(HoldWhy::Revoked, None),
            (402, "quota_exhausted") => hold(HoldWhy::Budget, after.or(seen.as_ref().and_then(|seen| seen.resets_at))),
            (402, _) => hold(HoldWhy::Ended, None),
            (403, "service_not_in_plan") => hold(HoldWhy::Absent, None),
            (403, "voice_not_in_plan") => Some(Refusal::Voice),
            (413, _) => Some(Refusal::TooLarge),
            // The day's limit inside a pocket: until the day's own reset.
            (429, "day_limit") => {
                hold(HoldWhy::Budget, after.or_else(|| text("x-quota-day-reset").and_then(header_time)))
            }
            _ => Some(Refusal::Passing),
        }
    }
}

/// The board counts for the speech core's voice and hearing (crates/duowave-speech): a hold goes to them as DuoWave's
/// own error, which `held_of` tells from a failure.
impl duowave_speech::program::Counter for Counted {
    fn mark(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        Counted::mark(self, request)
    }

    fn answered(&self, status: u16, headers: &HeaderMap) -> Option<duowave_speech::program::Refusal> {
        use duowave_speech::program::Refusal as Told;
        Some(match self.answered_now(status, headers)? {
            Refusal::Held(why) => Told::Held(self.held(why)),
            Refusal::Voice => Told::Voice,
            Refusal::TooLarge => Told::TooLarge,
            Refusal::Passing => Told::Passing,
        })
    }
}

/// For the tests here and of the floors above: the contract's example account and a board that holds it.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::*;
    use serde_json::json;

    /// The contract's own example (section 3).
    pub fn example() -> Value {
        json!({
            "contract": 2,
            "now": "2026-12-24T10:15:00.000Z",
            "plan": {
                "tier": "plus_agent", "title": "Плюс с агентом", "state": "active", "renews": true,
                "period": { "started_at": "2026-12-24T09:00:00.000Z", "ends_at": "2027-01-24T09:00:00.000Z" }
            },
            "services": {
                "thinking": { "included": true },
                "hearing": { "included": true, "model": "duowave-hearing", "max_upload_bytes": 26214400,
                             "languages": null },
                "voice": { "included": true, "model": "duowave-voice", "max_input_chars": 2000,
                           "formats": ["opus", "wav"] },
                "machine": { "included": true, "boxes": { "hermes": [3], "light": [2] } },
                "decisions": { "included": true, "model": "duowave-decisions" }
            },
            "budget": [
                { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 2140000, "limit": 6000000,
                  "resets_at": "2027-01-24T09:00:00.000Z" },
                { "id": "agent", "covers": ["agent"], "used": 11260000, "limit": 12000000,
                  "resets_at": "2027-01-24T09:00:00.000Z" },
                { "id": "machine", "covers": ["machine"], "used": 310000, "limit": 1500000,
                  "resets_at": "2027-01-24T09:00:00.000Z" },
                { "id": "topup", "covers": ["talk", "hearing", "voice", "agent", "machine"], "used": 0,
                  "limit": 8000000, "expires_at": null }
            ],
            "links": {
                "plans": "https://my.duowave.app/plans", "topup": "https://my.duowave.app/topup",
                "manage": "https://my.duowave.app/billing", "usage": "https://my.duowave.app/usage"
            }
        })
    }

    /// A board with the subscription turned on, as «Мозг» does it by the home's setting.
    pub fn turned_on() -> Arc<AccountBoard> {
        let board = AccountBoard::new();
        board.turn(true);
        board
    }

    /// A board signed in as «Мозг» does it (the provider `duowave`, its key under `key_id`) that holds this account
    /// as the cloud hub's answer of this moment.
    pub fn signed_in(key_id: &str, base_url: &str, account: &Value) -> Arc<AccountBoard> {
        let board = turned_on();
        board.set_reach(Some(Reach { provider: "duowave".into(), base_url: base_url.into(), key_id: key_id.into() }));
        answered(&board, account);
        board
    }

    /// The cloud hub answers the board with this account at this moment.
    pub fn answered(board: &AccountBoard, account: &Value) {
        let now = Utc::now();
        let mut account = account.clone();
        account["now"] = json!(now.to_rfc3339());
        board.set_account(Account::of_in(&account, now, None), now);
    }

    /// A hold of this kind from now on, until this many days from now when given.
    pub fn hold(why: HoldWhy, pocket: Option<&str>, days: Option<i64>) -> Hold {
        let now = Utc::now();
        Hold::new(why, pocket.map(str::to_string), days.map(|days| now + chrono::Duration::days(days)), now)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::example;
    use super::*;
    use serde_json::json;

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn reads_the_contracts_example_whole() {
        let now = at("2026-12-24T10:15:02Z");
        let account = Account::of_in(&example(), now, None).unwrap();
        assert_eq!((account.contract, account.plan.state, account.plan.renews), (2, PlanState::Active, true));
        assert_eq!(account.plan.tier.as_deref(), Some("plus_agent"));
        assert_eq!(account.plan.ends_at, Some(at("2027-01-24T09:00:00Z")));
        assert!(account.services.thinking);
        let hearing = account.services.hearing.as_ref().unwrap();
        assert_eq!(
            (hearing.model.as_str(), hearing.max_upload_bytes, &hearing.languages),
            ("duowave-hearing", Some(26_214_400), &None)
        );
        let voice = account.services.voice.as_ref().unwrap();
        assert_eq!(
            (voice.max_input_chars, voice.formats.as_slice()),
            (Some(2000), &["opus".to_string(), "wav".to_string()][..])
        );
        assert_eq!(account.services.machine.as_ref().unwrap().boxes["hermes"], vec![3]);
        assert_eq!(account.services.decisions.as_ref().unwrap().model, "duowave-decisions");
        let ids: Vec<&str> = account.budget.iter().map(|pocket| pocket.id.as_str()).collect();
        assert_eq!(ids, ["plan", "agent", "machine", "topup"]);
        assert_eq!(account.pocket("agent").unwrap().percent(), 93);
        assert_eq!(account.pocket("agent").unwrap().level(now), Level::Near);
        assert_eq!(account.links.topup.as_deref(), Some("https://my.duowave.app/topup"));
        // Kept and read back as it is (the provider's options keep it across a restart).
        let kept = serde_json::to_string(&account).unwrap();
        assert_eq!(serde_json::from_str::<Account>(&kept).unwrap(), account);
    }

    #[test]
    fn a_use_has_budget_while_one_pocket_that_covers_it_has_room() {
        let now = at("2026-12-24T10:15:00Z");
        let mut body = example();
        body["budget"][1]["used"] = json!(12_003_400);
        let account = Account::of_in(&body, now, None).unwrap();
        // The agent's own pocket is full, the bought one pays.
        assert_eq!(account.room(Use::Agent, now), Some(true));
        assert_eq!(account.paying(Use::Agent, now).unwrap().id, "topup");
        assert_eq!(account.paying(Use::Talk, now).unwrap().id, "plan");
        // Without bought tokens the agent is out, and the refusal names the plan's own pocket for it.
        body["budget"].as_array_mut().unwrap().pop();
        let account = Account::of_in(&body, now, None).unwrap();
        assert_eq!(account.room(Use::Agent, now), Some(false));
        assert_eq!(account.paying(Use::Agent, now).unwrap().id, "agent");
        // A full pocket stops only the uses it covers.
        assert_eq!(account.room(Use::Voice, now), Some(true));
    }

    #[test]
    fn a_use_no_pocket_covers_is_not_in_the_plan() {
        let now = at("2026-12-24T10:15:00Z");
        let plus = json!({
            "contract": 2, "now": "2026-12-24T10:15:00.000Z",
            "plan": { "tier": "plus", "state": "active" },
            "services": { "thinking": { "included": true }, "machine": { "included": false } },
            "budget": [ { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 1, "limit": 10 } ]
        });
        let account = Account::of_in(&plus, now, None).unwrap();
        assert!(!account.covers(Use::Agent));
        assert_eq!(account.room(Use::Agent, now), None);
        assert!(account.services.machine.is_none() && account.services.hearing.is_none());
        // Bought tokens bring it in (the owner's decision of 24.12.2026).
        let mut bought = plus.clone();
        bought["budget"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "topup", "covers": ["talk", "agent"], "used": 0, "limit": 5 }));
        let account = Account::of_in(&bought, now, None).unwrap();
        assert_eq!(account.room(Use::Agent, now), Some(true));
        // A bought pocket that went away pays nothing.
        bought["budget"][1]["expires_at"] = json!("2026-12-24T10:00:00.000Z");
        let account = Account::of_in(&bought, now, None).unwrap();
        assert_eq!(account.room(Use::Agent, now), Some(false));
    }

    #[test]
    fn unknown_values_are_skipped_and_a_body_of_another_kind_is_no_account() {
        let now = at("2026-12-24T10:15:00Z");
        let body = json!({
            "contract": 3, "now": "2026-12-24T10:15:00.000Z", "new_field": [1, 2],
            "plan": { "tier": "family", "state": "paused", "renews": "yes" },
            "budget": [
                { "id": "gift", "title": "Подарок", "covers": ["talk", "pictures"], "used": 5, "limit": 10 },
                { "id": "broken", "used": "many" },
                "nonsense"
            ],
            "links": { "plans": "https://my.duowave.app/plans", "topup": "https://evil.example/topup" }
        });
        let account = Account::of_in(&body, now, None).unwrap();
        assert_eq!((account.contract, account.plan.state, account.plan.renews), (3, PlanState::None, false));
        assert_eq!(account.budget.len(), 1);
        assert_eq!((account.budget[0].covers.as_slice(), account.budget[0].known()), (&[Use::Talk][..], false));
        assert_eq!((account.links.plans.is_some(), account.links.topup.is_some()), (true, false));
        for none in [
            json!({}),
            json!({ "contract": 1, "now": "2026-12-24T10:15:00.000Z" }),
            json!({ "contract": 2 }),
            json!([]),
        ] {
            assert!(Account::of_in(&none, now, None).is_none(), "{none}");
        }
    }

    #[test]
    fn an_address_is_called_only_under_duowaves_own_domains() {
        for good in [
            "https://my.duowave.app/topup",
            "https://api.duowave.dev/v1",
            "wss://agent.duowave.dev/line/m-1",
            "https://duowave.app",
        ] {
            assert!(trusted_in(good, None).is_some(), "{good}");
        }
        for bad in [
            "http://my.duowave.app/topup",
            "ws://agent.duowave.dev/line",
            "https://duowave.app.evil.example/x",
            "https://evilduowave.app",
            "https://user:pw@my.duowave.app",
            "https://127.0.0.1:8787/x",
            "ftp://duowave.dev",
            "duowave.dev",
            "",
        ] {
            assert!(trusted_in(bad, None).is_none(), "{bad}");
        }
        // The developer's cloud hub: this computer only, its parts at any port.
        let dev = DevCloud::of("http://127.0.0.1:8787/", None).unwrap();
        assert_eq!((dev.api.as_str(), dev.cabinet.as_str()), ("http://127.0.0.1:8787", "http://127.0.0.1:8787"));
        assert!(trusted_in("http://127.0.0.1:8787/cabinet/topup", Some(&dev)).is_some());
        assert!(trusted_in("ws://127.0.0.1:8787/line/m-1", Some(&dev)).is_some());
        assert!(trusted_in("http://localhost:3000/plans", Some(&dev)).is_some());
        assert!(trusted_in("http://192.168.1.5:8787/x", Some(&dev)).is_none());
        assert!(trusted_in("http://evil.example/x", Some(&dev)).is_none());
        for refused in
            ["http://192.168.1.5:8787", "https://127.0.0.1:8787", "http://evil.example", "http://user@127.0.0.1:1"]
        {
            assert!(DevCloud::of(refused, None).is_none(), "{refused}");
        }
        assert_eq!(
            own_address_in("https://api.duowave.dev/v1/auth/keys", Some(&dev)),
            "http://127.0.0.1:8787/v1/auth/keys"
        );
        assert_eq!(own_address_in("https://my.duowave.app/connect", Some(&dev)), "http://127.0.0.1:8787/connect");
        assert_eq!(
            own_address_in("https://my.duowave.app.evil.example/x", Some(&dev)),
            "https://my.duowave.app.evil.example/x"
        );
        assert_eq!(own_address_in("https://api.duowave.dev/v1", None), "https://api.duowave.dev/v1");
        // A cabinet at its own port; one that is not on this computer is not taken.
        let two = DevCloud::of("http://127.0.0.1:3126", Some("http://localhost:3000")).unwrap();
        assert_eq!(own_address_in("https://my.duowave.app/connect", Some(&two)), "http://localhost:3000/connect");
        assert_eq!(own_address_in("https://api.duowave.dev/v1", Some(&two)), "http://127.0.0.1:3126/v1");
        let far = DevCloud::of("http://127.0.0.1:3126", Some("https://my.duowave.app")).unwrap();
        assert_eq!(far.cabinet, "http://127.0.0.1:3126");
    }

    /// What the cloud side's own stand answered on 24.12.2026 (its account «Плюс с агентом», the cabinet and the API
    /// on the developer's computer): read as it is, and its pages are pages only for a gateway told of that stand.
    #[test]
    fn the_cloud_sides_own_answer_is_read_as_it_is() {
        let body = json!({
            "contract": 2,
            "now": "2026-12-24T00:51:25.980Z",
            "plan": {
                "tier": "plus_agent", "title": "Плюс с агентом", "state": "active", "renews": false,
                "period": { "started_at": "2026-12-24T00:33:53.000Z", "ends_at": "2027-01-23T00:33:53.000Z" }
            },
            "services": {
                "thinking": { "included": true },
                "hearing": { "included": true, "model": "duowave-hearing", "max_upload_bytes": 26214400,
                             "languages": null },
                "voice": { "included": true, "model": "duowave-voice", "max_input_chars": 2000,
                           "formats": ["opus", "wav"] },
                "decisions": { "included": true, "model": "duowave-decide" },
                "machine": { "included": true, "boxes": { "hermes": [1, 2], "light": [1] } }
            },
            "budget": [
                { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 3520, "limit": 6000000,
                  "resets_at": "2027-01-23T00:33:53.000Z" },
                { "id": "agent", "covers": ["agent"], "used": 1700, "limit": 12000000,
                  "resets_at": "2027-01-23T00:33:53.000Z" },
                { "id": "machine", "covers": ["machine"], "used": 1477, "limit": 1500000,
                  "resets_at": "2027-01-23T00:33:53.000Z" }
            ],
            "links": {
                "plans": "http://localhost:3110/plans", "topup": "http://localhost:3110/topup",
                "manage": "http://localhost:3110/billing", "usage": "http://localhost:3110/usage"
            }
        });
        let now = at("2026-12-24T00:51:26Z");
        let stand = DevCloud::of("http://127.0.0.1:3126", Some("http://localhost:3110"));
        let account = Account::of_in(&body, now, stand.as_ref()).expect("an account of contract 2");
        assert_eq!((account.plan.tier.as_deref(), account.plan.state), (Some("plus_agent"), PlanState::Active));
        assert!(!account.plan.renews);
        assert_eq!(account.plan.ends_at, Some(at("2027-01-23T00:33:53Z")));
        assert_eq!(account.services.hearing.as_ref().map(|hearing| hearing.model.as_str()), Some("duowave-hearing"));
        assert_eq!(account.services.hearing.as_ref().and_then(|hearing| hearing.languages.clone()), None);
        assert_eq!(
            account.services.voice.as_ref().map(|voice| voice.formats.clone()),
            Some(vec!["opus".into(), "wav".into()])
        );
        assert_eq!(
            account.services.decisions.as_ref().map(|decisions| decisions.model.as_str()),
            Some("duowave-decide")
        );
        let boxes = &account.services.machine.as_ref().expect("the machine is in the plan").boxes;
        assert_eq!((boxes.get("hermes"), boxes.get("light")), (Some(&vec![1, 2]), Some(&vec![1])));
        for usage in Use::ALL {
            assert_eq!(account.room(usage, now), Some(true), "{usage:?}");
        }
        assert_eq!(account.paying(Use::Agent, now).map(|pocket| pocket.id.as_str()), Some("agent"));
        assert_eq!(account.links.of("manage"), Some("http://localhost:3110/billing"));
        // A gateway that was not told of the stand takes none of its pages, and the rest as it is.
        let plain = Account::of_in(&body, now, None).expect("an account of contract 2");
        assert_eq!(plain.links, Links::default());
        assert_eq!(plain.budget, account.budget);
    }

    #[test]
    fn a_day_inside_a_pocket_and_a_reset_that_came_count_too() {
        let now = at("2026-12-24T10:15:00Z");
        // The trial week: a budget given once, with a day's limit inside (the cloud hub's addition of 24.12.2026).
        let trial = json!({
            "contract": 2, "now": "2026-12-24T10:15:00.000Z",
            "plan": { "tier": "trial", "state": "active", "renews": false },
            "budget": [ { "id": "plan", "covers": ["talk", "agent"], "used": 400, "limit": 7000,
                          "day": { "used": 1000, "limit": 1000, "resets_at": "2026-12-25T00:00:00.000Z" } } ]
        });
        let account = Account::of_in(&trial, now, None).unwrap();
        let pocket = account.pocket("plan").unwrap();
        assert!(!pocket.room(now), "the day is spent");
        assert_eq!(pocket.back_at(now), Some(at("2026-12-25T00:00:00Z")));
        assert!(pocket.room(at("2026-12-25T00:00:01Z")), "the next day it has room again");
        assert_eq!(account.room(Use::Agent, now), Some(false));
        // A pocket whose own reset came is full again, whatever was counted last.
        let mut spent = example();
        spent["budget"][1]["used"] = json!(12_000_000);
        spent["budget"].as_array_mut().unwrap().pop();
        let account = Account::of_in(&spent, now, None).unwrap();
        let agent = account.pocket("agent").unwrap();
        assert!(!agent.room(now));
        assert_eq!(agent.back_at(now), Some(at("2027-01-24T09:00:00Z")));
        assert!(agent.room(at("2027-01-24T09:00:00Z")));
        // A pocket that never refills and is spent has no date.
        let mut once = trial.clone();
        once["budget"][0]["used"] = json!(7000);
        let account = Account::of_in(&once, now, None).unwrap();
        assert_eq!(account.pocket("plan").unwrap().back_at(now), None);
        assert!(!account.pocket("plan").unwrap().room(at("2026-12-25T00:00:01Z")));
    }

    #[test]
    fn a_persons_answer_holds_until_the_budget_is_full_again() {
        let now = at("2026-12-24T10:15:00Z");
        let board = testing::turned_on();
        let mut body = example();
        body["budget"][1]["used"] = json!(12_003_400);
        body["budget"].as_array_mut().unwrap().pop();
        board.set_account(Account::of_in(&body, now, None), now);
        assert_eq!(board.state(Use::Agent, now), UseState::Out);
        assert_eq!(board.state(Use::Talk, now), UseState::Fine);
        board.refused(
            Use::Agent,
            Hold::new(HoldWhy::Budget, Some("agent".into()), Some(at("2027-01-24T09:00:00Z")), now),
        );
        assert!(!board.own_key(Use::Agent, now), "nobody said yes yet");
        assert_eq!(board.asks(Use::Agent, now).map(|hold| hold.why), Some(HoldWhy::Budget), "the question stands");
        assert!(!board.lets(Use::Agent, now), "and a work waits on it");
        assert!(board.lets(Use::Talk, now) && board.asks(Use::Talk, now).is_none(), "the conversation goes on");
        let chosen = board.choose(Use::Agent, Choice::Own, now);
        assert!(board.asks(Use::Agent, now).is_none() && board.lets(Use::Agent, now), "answered: their key takes it");
        assert_eq!((chosen.pocket.as_deref(), chosen.until), (Some("agent"), Some(at("2027-01-24T09:00:00Z"))));
        assert!(board.own_key(Use::Agent, now) && !board.own_key(Use::Talk, now));
        assert_eq!(board.state(Use::Agent, now), UseState::Own);
        // The same refusal again keeps what the person was told and chose.
        assert!(board.take_telling(Use::Agent).is_some());
        board.refused(
            Use::Agent,
            Hold::new(HoldWhy::Budget, Some("agent".into()), Some(at("2027-01-24T09:00:00Z")), now),
        );
        assert!(board.take_telling(Use::Agent).is_none() && board.own_key(Use::Agent, now));
        // Kept across a restart.
        let kept = serde_json::to_string(&board.choices()).unwrap();
        let again = testing::turned_on();
        again.restore_choices(serde_json::from_str(&kept).unwrap(), now);
        assert!(again.own_key(Use::Agent, now));
        again.restore_choices(serde_json::from_str(&kept).unwrap(), at("2027-01-24T09:00:01Z"));
        assert!(!again.own_key(Use::Agent, at("2027-01-24T09:00:01Z")), "an answer whose date came is not kept");
        // Waiting is an answer too.
        board.choose(Use::Agent, Choice::Wait, now);
        assert_eq!(board.state(Use::Agent, now), UseState::Waiting);
        assert!(board.asks(Use::Agent, now).is_none() && !board.lets(Use::Agent, now), "waiting asks no more");
        // The budget is full again: the answer is over and the use returns by itself.
        let later = now + Duration::minutes(5);
        board.set_account(Account::of_in(&example(), later, None), later);
        assert!(board.chosen(Use::Agent, later).is_none() && board.hold(Use::Agent, later).is_none());
        assert_eq!(board.state(Use::Agent, later), UseState::Near, "93% of the agent's pocket");
        assert!(board.lets(Use::Agent, later) && board.asks(Use::Agent, later).is_none());
        // On «Плюс» the agent is not in the plan at all.
        let plus = json!({
            "contract": 2, "now": "2026-12-24T10:20:00.000Z", "plan": { "tier": "plus", "state": "active" },
            "budget": [ { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 1, "limit": 10 } ]
        });
        board.set_account(Account::of_in(&plus, later, None), later);
        assert_eq!(board.state(Use::Agent, later), UseState::Absent);
        assert_eq!(board.asks(Use::Agent, later).map(|hold| hold.why), Some(HoldWhy::Absent), "asked about the plan");
    }

    /// The subscription turned off, as every home has it until a developer turns it on: the board keeps nothing it is
    /// told, so nothing is offered, held or asked. Turned off again, what it held goes at once.
    #[test]
    fn a_board_that_is_turned_off_keeps_nothing_it_is_told() {
        let now = at("2026-12-24T10:00:00Z");
        let mut spent = example();
        spent["budget"][1]["used"] = json!(12_500_000);
        spent["budget"].as_array_mut().unwrap().pop();
        let told = |board: &AccountBoard| {
            board.set_reach(Some(Reach {
                provider: "duowave".into(),
                base_url: "https://api.duowave.dev/v1".into(),
                key_id: "llm:duowave:key".into(),
            }));
            board.set_account(Account::of(&spent, now), now);
            board.refused(Use::Voice, Hold::new(HoldWhy::Revoked, None, None, now));
            let waits = Chosen { choice: Choice::Wait, pocket: None, until: None, at: now };
            board.restore_choices(BTreeMap::from([(Use::Machine, waits)]), now);
            board.choose(Use::Agent, Choice::Wait, now);
        };
        let empty = |board: &AccountBoard| {
            board.reach().is_none()
                && board.account().is_none()
                && board.choices().is_empty()
                && [Use::Hearing, Use::Voice].into_iter().all(|usage| board.speech(usage).is_none())
                && Use::ALL.into_iter().all(|usage| {
                    board.open(usage, now)
                        && board.lets(usage, now)
                        && board.asks(usage, now).is_none()
                        && board.state(usage, now) == UseState::Fine
                })
        };
        let board = AccountBoard::new();
        assert!(!board.on(), "nobody turned it on yet");
        told(&board);
        assert!(empty(&board));

        board.turn(true);
        assert!(board.on() && empty(&board), "what it was told before is not remembered");
        told(&board);
        assert!(board.reach().is_some() && board.speech(Use::Hearing).is_some());
        assert!(!board.open(Use::Voice, now) && !board.lets(Use::Agent, now) && board.choices().len() == 2);

        let mut changes = board.changes();
        changes.borrow_and_update();
        board.turn(false);
        assert!(changes.has_changed().unwrap(), "whoever shows the account looks again");
        assert!(!board.on() && empty(&board));
    }

    #[test]
    fn the_board_holds_a_use_until_its_pocket_has_room_again() {
        let now = at("2026-12-24T10:15:00Z");
        let board = testing::turned_on();
        board.set_reach(Some(Reach {
            provider: "duowave".into(),
            base_url: "https://api.duowave.dev/v1".into(),
            key_id: "llm:duowave:key".into(),
        }));
        let mut body = example();
        body["budget"][0]["used"] = json!(6_000_100);
        body["budget"].as_array_mut().unwrap().pop();
        board.set_account(Account::of_in(&body, now, None), now);
        assert!(board.may(Use::Voice, now));
        board.refused(
            Use::Voice,
            Hold::new(HoldWhy::Budget, Some("plan".into()), Some(at("2027-01-24T09:00:00Z")), now),
        );
        assert!(!board.may(Use::Voice, now) && board.may(Use::Hearing, now), "only the use refused is held");
        assert_eq!(board.take_telling(Use::Voice).map(|hold| hold.why), Some(HoldWhy::Budget));
        assert!(board.take_telling(Use::Voice).is_none(), "told once");
        // One probe in a while.
        let later = now + Duration::minutes(16);
        assert!(board.may(Use::Voice, later) && !board.may(Use::Voice, later));
        // Bought tokens: the account shows room, the hold ends at once.
        board.set_account(Account::of_in(&example(), later, None), later);
        assert!(board.may(Use::Voice, later) && board.hold(Use::Voice, later).is_none());
        // A hold with a date ends on its date.
        board.refused(Use::Hearing, Hold::new(HoldWhy::Budget, None, Some(now + Duration::hours(1)), now));
        assert!(board.hold(Use::Hearing, now + Duration::minutes(59)).is_some());
        assert!(board.hold(Use::Hearing, now + Duration::minutes(61)).is_none());
        // Another provider's key: the account and its holds go.
        board.refused(Use::Voice, Hold::new(HoldWhy::Ended, None, None, later));
        board.set_reach(Some(Reach {
            provider: "duowave-2".into(),
            base_url: "https://api.duowave.dev/v1".into(),
            key_id: "llm:duowave-2:key".into(),
        }));
        assert!(board.account().is_none() && board.may(Use::Voice, later));
    }

    #[test]
    fn headers_move_one_pocket_and_add_one_the_account_did_not_list() {
        let now = at("2026-12-24T10:15:00Z");
        let board = testing::turned_on();
        board.set_account(Account::of_in(&example(), now, None), now);
        let mut changes = board.changes();
        changes.borrow_and_update();
        board.pocket_seen(&PocketSeen { id: "plan".into(), used: 2_200_000, limit: 6_000_000, resets_at: None });
        assert!(changes.has_changed().unwrap());
        let account = board.account().unwrap();
        assert_eq!(account.pocket("plan").unwrap().used, 2_200_000);
        assert_eq!(
            account.pocket("plan").unwrap().resets_at,
            Some(at("2027-01-24T09:00:00Z")),
            "a header without a date keeps it"
        );
        board.pocket_seen(&PocketSeen { id: "gift".into(), used: 1, limit: 2, resets_at: None });
        assert_eq!(board.account().unwrap().budget.last().unwrap().id, "gift");
    }

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes()).expect("a header's name");
            map.insert(name, value.parse().expect("a header's value"));
        }
        map
    }

    /// Hearing and voice: a refusal by budget, by plan or by key holds the use, a refusal of one voice or of one
    /// file does not, and a call that went through lets the use go.
    #[test]
    fn a_refusal_of_hearing_or_voice_is_read_as_the_contract_says() {
        let now = at("2026-12-24T10:00:00Z");
        let board = testing::turned_on();
        board.set_account(Account::of(&example(), now), now);
        let (hearing, voice) = (Counted::new(board.clone(), Use::Hearing), Counted::new(board.clone(), Use::Voice));

        // A call that went through: the pocket's numbers follow the headers.
        let paid = headers(&[("x-budget-pocket", "plan"), ("x-budget-used", "2500000"), ("x-budget-limit", "6000000")]);
        assert_eq!(hearing.answered(200, &paid, now), None);
        assert_eq!(board.account().unwrap().pocket("plan").map(|pocket| pocket.used), Some(2_500_000));

        // The budget is spent: held until the pocket's own date, and the voice is not touched by the hearing's hold.
        let spent = headers(&[
            ("x-duowave-code", "quota_exhausted"),
            ("x-budget-pocket", "plan"),
            ("x-budget-used", "6000000"),
            ("x-budget-limit", "6000000"),
            ("x-budget-resets", "2027-01-24T00:00:00Z"),
        ]);
        assert_eq!(hearing.answered(402, &spent, now), Some(Refusal::Held(HoldWhy::Budget)));
        let hold = board.hold(Use::Hearing, now).expect("the hearing is held");
        assert_eq!((hold.why, hold.pocket.as_deref()), (HoldWhy::Budget, Some("plan")));
        assert_eq!(hold.until, Some(at("2027-01-24T00:00:00Z")));
        assert!(board.hold(Use::Voice, now).is_none());

        // One voice of another plan and one file too large hold nothing.
        assert_eq!(
            voice.answered(403, &headers(&[("x-duowave-code", "voice_not_in_plan")]), now),
            Some(Refusal::Voice)
        );
        assert_eq!(hearing.answered(413, &headers(&[("x-duowave-code", "too_large")]), now), Some(Refusal::TooLarge));
        assert_eq!(voice.answered(503, &headers(&[("x-duowave-code", "service_busy")]), now), Some(Refusal::Passing));
        assert!(board.hold(Use::Voice, now).is_none());

        // The plan lacks it, the plan is over, the key is refused: each holds the use.
        let code = |code: &str| headers(&[("x-duowave-code", code)]);
        assert_eq!(voice.answered(403, &code("service_not_in_plan"), now), Some(Refusal::Held(HoldWhy::Absent)));
        assert_eq!(voice.answered(402, &code("no_access"), now), Some(Refusal::Held(HoldWhy::Ended)));
        assert_eq!(voice.answered(401, &code("unauthorized"), now), Some(Refusal::Held(HoldWhy::Revoked)));
        assert_eq!(board.hold(Use::Voice, now).map(|hold| hold.why), Some(HoldWhy::Revoked));

        // A call that goes through again ends the hold at once.
        assert_eq!(hearing.answered(200, &HeaderMap::new(), now), None);
        assert!(board.hold(Use::Hearing, now).is_none());

        // The key the voice was refused with is answered by the account: the voice is tried again. A model's refused
        // key stays for «Мозг» to try.
        board.refused(Use::Talk, Hold::new(HoldWhy::Revoked, None, None, now));
        assert!(!voice.open());
        board.set_account(Account::of(&example(), now), now);
        assert!(voice.open(), "the account's own answer ends the voice's hold");
        assert_eq!(board.hold(Use::Talk, now).map(|hold| hold.why), Some(HoldWhy::Revoked));
        assert_eq!(held_of(&voice.held(HoldWhy::Budget)), Some(Held { usage: Use::Voice, why: HoldWhy::Budget }));
    }

    /// Hearing and voice go out while nothing holds them and the account shows room: a spent budget read at the
    /// start stops them before the first refusal, and the pocket's own date lets them go again.
    #[test]
    fn hearing_and_voice_go_out_only_while_the_account_shows_room() {
        let now = at("2026-12-24T10:00:00Z");
        let board = testing::turned_on();
        assert!(board.open(Use::Hearing, now), "no account yet says nothing");
        // The plan's own pocket and the bought tokens, both spent.
        let mut spent = example();
        for pocket in [0, 3] {
            spent["budget"][pocket]["used"] = spent["budget"][pocket]["limit"].clone();
        }
        board.set_account(Account::of(&spent, now), now);
        assert!(!board.open(Use::Hearing, now) && !board.open(Use::Voice, now), "the plan's budget is spent");
        let closed = board.closed(Use::Voice, now).expect("the account says why");
        assert_eq!((closed.why, closed.pocket.as_deref()), (HoldWhy::Budget, Some("plan")));
        assert_eq!(closed.until, Some(at("2027-01-24T09:00:00Z")), "the plan's pocket is the one with a date");
        assert!(board.open(Use::Hearing, at("2027-02-01T00:00:00Z")), "past the pocket's date it is full again");
        let mut none = example();
        none["budget"] = json!([]);
        board.set_account(Account::of(&none, now), now);
        assert!(board.open(Use::Voice, now), "an account without pockets says nothing of what covers a use");
    }

    /// The words of a budget's end are kept ahead only when the end is near: one pocket alone still pays for the
    /// voice and it is almost spent. The hold names the pocket a refusal would name, with its date.
    #[test]
    fn the_end_of_a_budget_is_seen_coming_when_one_pocket_alone_still_pays() {
        let now = at("2026-12-24T10:00:00Z");
        let board = testing::turned_on();
        board.set_account(Account::of(&example(), now), now);
        assert!(board.near_end(Use::Voice, now).is_none(), "a third spent, and bought tokens beside");
        let mut near = example();
        near["budget"][0]["used"] = json!(5_100_000);
        board.set_account(Account::of(&near, now), now);
        assert!(board.near_end(Use::Voice, now).is_none(), "the bought tokens would go on paying");
        near["budget"][3]["used"] = near["budget"][3]["limit"].clone();
        board.set_account(Account::of(&near, now), now);
        let end = board.near_end(Use::Voice, now).expect("85% of the last pocket");
        assert_eq!((end.why, end.pocket.as_deref()), (HoldWhy::Budget, Some("plan")));
        assert_eq!(end.until, Some(at("2027-01-24T09:00:00Z")));
    }
}
