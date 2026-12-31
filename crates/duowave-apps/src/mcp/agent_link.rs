//! «Свой агент», the first version (docs/plans/own-agent/first-version.md): an agent connected by its address and key —
//! Hermes, OpenClaw or any other with an OpenAI-compatible door — takes DuoWave's tasks the way a model takes a chat,
//! `POST <address>/v1/chat/completions`, streamed. A connection is one `vgw_` key of the home line plus the agent's
//! address and key: the tasks DuoWave gives the agent and the tasks it shows by itself are works of one system,
//! `agent-<key id>`, which voice and «Работы» know by one name.
//!
//! - The connections are a setting (`agent_links`); each agent's own key is a secret, `agent:<key id>:key`. No
//!   migration. At the start every connection is bound, so the agent is in «Работы» before it first calls home.
//! - The check reads `/v1/models`. With no list there, a chat with no messages (no turn runs) tells the door, the key and
//!   a door that is off apart.
//! - A task is a work `dw-<id>` of the agent's line (home_line.rs). Its stream is read in the background; the work's
//!   line is the agent's own words, its newest whole sentence, one in 15 s at most. The tool Hermes says is at work
//!   (its label is often the command line, «bash: python3 -c …») goes into the work's steps alone, never on its line
//!   (the hand check of 11.12, finding 20). Its end is the answer: a summary said aloud by the works, the whole of it
//!   in «Работы», and a line on the phone.
//! - Words on the way wait for the end of the turn; words after the end are a new work with the earlier talk
//!   (`Start::after`). «Стоп» closes the stream: both agents stop a run whose client left.
//! - Hermes's `approval.request` is the work's question, allowed only by a tap. The person has `APPROVAL_WAIT` for it,
//!   a little less than Hermes waits itself: with no answer the question is kept and the work pauses, and a yes given
//!   later lets that very command through when the work goes on (docs/plans/projects-board.md, §4, «The wait»).
//! - Hermes keeps its stream alive, so 15 minutes with not a byte end its work; OpenClaw is silent while its tools
//!   work, so only the 3 hours end its own.
//! - Works stay in memory, as the home line's own do: a restart loses a going work's answer.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::extract::{DefaultBodyLimit, Path};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::Router;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::home_line::{
    AgentLine, Harness, HomeLine, Notify, AGENT_CALL, CALL_SLACK, ON_PERSON, OURS, PATH as HOME_PATH,
};
use crate::access::AccessService;
use crate::agent_skills::SkillInfo;
use crate::core::account::{AccountBoard, HoldWhy, Use};
use crate::core::events::Actor;
use crate::core::identity::permissions::{
    AGENT_APPS, AGENT_ASK, AGENT_BUILD, AGENT_DESK, AGENT_HOME, AGENT_MEMORY, AGENT_MODEL, AGENT_NOTIFY, AGENT_SAY,
    AGENT_SCREEN, AGENT_SEARCH, AGENT_SERVERS, AGENT_SKILLS, AGENT_THREADS, AGENT_TIMERS, AGENT_WORKS,
    CONNECTORS_MANAGE, USERS_MANAGE,
};
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::dialog::llm::{LlmMessage, LlmRequest};
use crate::door::{Doing, DoingKind};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::talk::card_check::{self, Came};
use crate::talk::layer::CARD;
use crate::talk::plans::{added_words, ADDED};
use crate::talk::system::{
    About, Can, Expects, HowFar, Outcome, Question, Refusal, Reply, Seen, Start, Status, Steps, SystemEvent,
    SystemListener, SystemReady, SystemState, ToolUse, When, WorkSystem,
};
use crate::talk::TalkLayer;
use crate::utils::time::{now_iso, now_ms};

/// The connections kept: one per agent.
pub const AGENT_LINKS: SettingDefinition<Vec<AgentLink>> = SettingDefinition {
    key: "agent_links",
    scope: SettingScope::Global,
    description: "Подключённые агенты",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The built-in agent's rights as DuoWave applies them to Hermes (docs/plans/one-interface.md, stage 10, item 3; kept by
/// crates/duowave-pc/src/own_agent/rights.rs): its approvals answered without the person, and its task's note. Read at
/// each question and each task, so a change applies at once. Only the built-in agent's connection (`own`) follows
/// them: an agent the person connected keeps its own rules.
pub trait OwnRules: Send + Sync {
    /// Hermes asks to allow a command: allowed (`Some(true)`) or refused (`Some(false)`) without the person; None — the
    /// person is asked, as before the rights.
    fn approval(&self) -> Option<bool>;
    /// A step that sends, books, orders, pays or publishes, by the person's right for it alone: allowed without asking
    /// (`Some(true)`), closed (`Some(false)`: no question lifts it), or asked first (None). The task line says it
    /// (`ask_first`); a command's approval is `approval`'s. As the approvals by default.
    fn sending(&self) -> Option<bool> {
        self.approval()
    }
    /// Words the task's note adds for the agent: what it may not do. None — the note as before.
    fn note(&self) -> Option<String>;
    /// The task as the agent's machine reads it: the places of the chat's files where the machine sees them
    /// (docs/plans/chat-attach.md, 3.4). As it is by default.
    fn task(&self, task: &str) -> String {
        task.to_string()
    }
    /// The home folder as the person names it (`~/DuoWave`), whose `Agent` and `Projects` the machine sees under
    /// `agent_media::MACHINE_HOME` (fix 17 of docs/plans/continuous-talk-b9-fixes.md: the agent named a file by its
    /// own machine's path): the task's note gives both paths, and the agent's words are shown with the person's. None:
    /// as the machine names them.
    fn home(&self) -> Option<String> {
        None
    }
}

/// Where the built-in agent's rules are once its service is made: shared by every connection, read by the own one.
pub type OwnRulesCell = Arc<OnceLock<Arc<dyn OwnRules>>>;

/// The home's account at DuoWave, for the tasks its budget stops: set once «Мозг» stands.
pub type AccountCell = Arc<OnceLock<Arc<AccountBoard>>>;

/// How long a check waits for the agent.
const CHECK_TIME: Duration = Duration::from_secs(10);
/// How long the last check of the agent's door says whether it is there (`present`): older, it is checked again in the
/// background, and the last word holds meanwhile.
const PRESENT_FOR: Duration = Duration::from_secs(60);
/// A check this fresh stands for a task's start; an older one is asked again first.
const CHECKED_NOW: Duration = Duration::from_secs(5);
/// A step at most this often.
const STEP_EVERY: Duration = Duration::from_secs(15);
/// The most of a step, in characters.
const STEP_MAX: usize = 120;
/// The most of a refused command the log keeps, in characters.
const USED_MAX: usize = 300;
/// The most of a summary said aloud, in characters.
const SUMMARY_MAX: usize = 300;
/// A turn's time in all.
const ALL_TIME: Duration = Duration::from_secs(3 * 3600);
/// Hermes writes `: keepalive` after 10 s with nothing else to send (checked 28.11 in its source): this long with not a
/// byte, it is gone. OpenClaw sends nothing while its tools work, so it has no such limit.
const SILENCE: Duration = Duration::from_secs(15 * 60);
/// How long an approval of an agent's waits for the person: their time (`ON_PERSON`) less the slack. Hermes counts the
/// same time by itself (`approvals.timeout`, 5 minutes unless set otherwise) and then denies and goes on without the
/// step; the hub is first, so the question is kept and the work pauses instead (docs/plans/projects-board.md, §4).
const APPROVAL_WAIT: Duration = Duration::from_secs(ON_PERSON.as_secs() - CALL_SLACK.as_secs());
/// How much of the end of a text a step is looked for in.
const TAIL: usize = 4096;
/// The most of an answer, in bytes.
const TEXT_MAX: usize = 1 << 20;
/// Ended works kept for «подробнее» and a follow-up.
const ENDED_KEPT: usize = 50;
/// A task held by DuoWave's budget looks at the account this often too: a date that came is no change of its own.
const LOOK_AGAIN: Duration = Duration::from_secs(20);
/// A refusal of the account while the account has room: the task goes on at once this many times in a row, no more.
const AT_ONCE_MAX: u32 = 2;
/// The word to go on, after a wait for DuoWave's budget.
const HELD_GO_ON: &str =
    "The model was not available for a while: its budget was used up. It is available again. Go on \
with the task from where you stopped. What you already did stays done: do not begin again.";
/// The grants of an agent's key: the home line's tools, the model door (agent_model.rs) and the servers the person
/// allowed it (agent_servers.rs), nothing else.
const GRANTS: [&str; 8] =
    [AGENT_SAY, AGENT_ASK, AGENT_NOTIFY, AGENT_DESK, AGENT_MODEL, AGENT_SERVERS, AGENT_TIMERS, AGENT_MEMORY];
/// DuoWave's own agent's: the same and the Workshop's bench (docs/plans/widgets-apps.md, §10), where it builds and
/// checks drafts; the install stays the owner's.
const OWN_GRANTS: [&str; 9] = [
    AGENT_SAY,
    AGENT_ASK,
    AGENT_NOTIFY,
    AGENT_DESK,
    AGENT_MODEL,
    AGENT_SERVERS,
    AGENT_TIMERS,
    AGENT_MEMORY,
    AGENT_BUILD,
];

/// The simple agent's (docs/plans/agent-first.md, §5): every agent grant, the bench's too.
const SIMPLE_GRANTS: [&str; 16] = [
    AGENT_SAY,
    AGENT_ASK,
    AGENT_NOTIFY,
    AGENT_DESK,
    AGENT_MODEL,
    AGENT_SERVERS,
    AGENT_TIMERS,
    AGENT_MEMORY,
    AGENT_BUILD,
    AGENT_HOME,
    AGENT_APPS,
    AGENT_SCREEN,
    AGENT_WORKS,
    AGENT_THREADS,
    AGENT_SEARCH,
    AGENT_SKILLS,
];

/// What an agent in «Кто берёт задачи» gets on top (docs/plans/agent-first.md, §4): it starts apps, puts widgets,
/// opens places and works. Keys and passwords stay in the home.
const TAKING_GRANTS: [&str; 7] =
    [AGENT_HOME, AGENT_APPS, AGENT_SCREEN, AGENT_WORKS, AGENT_THREADS, AGENT_SEARCH, AGENT_SKILLS];

/// The grants a connection's key gets: the built-in agent's take tasks from the start.
fn grants_of(own: bool) -> Vec<&'static str> {
    if own {
        OWN_GRANTS.iter().chain(&TAKING_GRANTS).copied().collect()
    } else {
        GRANTS.to_vec()
    }
}

/// The grants a kept connection's key should have.
fn grants_for(link: &AgentLink) -> Vec<&'static str> {
    if link.kind == AgentKind::Simple {
        SIMPLE_GRANTS.to_vec()
    } else if link.takes && !link.own {
        GRANTS.iter().chain(&TAKING_GRANTS).copied().collect()
    } else {
        grants_of(link.own)
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Who answers at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Hermes,
    Openclaw,
    Other,
    /// The simple agent, built into the hub (src/agents/simple.rs).
    Simple,
}

impl AgentKind {
    /// Its title as people see it.
    pub fn title(self) -> String {
        match self {
            AgentKind::Hermes => "Hermes".into(),
            AgentKind::Openclaw => "OpenClaw".into(),
            AgentKind::Other => crate::tr!(works::another_agent),
            AgentKind::Simple => crate::tr!(own_agent::simple_agent),
        }
    }

    /// The names a person says it by, besides its title: «попроси Гермеса».
    pub fn names(self) -> Vec<String> {
        let names: &[&str] = match self {
            AgentKind::Hermes => &["Гермес", "Хермес"],
            AgentKind::Openclaw => &["Опен клоу", "Опенклоу", "Open Claw"],
            AgentKind::Other => &["агент"],
            AgentKind::Simple => &["простой агент", "simple agent"],
        };
        names.iter().map(|name| name.to_string()).collect()
    }
}

/// A connection as kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentLink {
    /// The id of the home line's key made for the agent: its system is `agent-<id>`.
    pub id: String,
    pub address: String,
    pub model: String,
    pub kind: AgentKind,
    pub title: String,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    /// DuoWave's own agent, the built-in one in its machine (crates/duowave-pc/src/own_agent): people know it as
    /// «Агент» («Agent»), whatever answers inside (the owner, 30.11). One connected by hand keeps its own name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// «Брать задачи» (docs/plans/agent-first.md, §4): an agent linked by its address is in «Кто берёт задачи», with
    /// every agent grant. The built-in agent and the simple agent always are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes: bool,
    /// It thinks through DuoWave's model door (agent_model.rs), so the person's words reach it at its next step, not
    /// after its whole run (М3 of docs/plans/continuous-talk-b9-fixes.md). The built-in agent and the simple agent
    /// are known to (`thinks_at_door`); one connected by hand is marked at its key's first call there, and kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub door: bool,
}

impl AgentLink {
    /// In «Кто берёт задачи».
    pub fn takes_tasks(&self) -> bool {
        self.own || self.takes || self.kind == AgentKind::Simple
    }

    /// It reads the person's words at its next step from the start of a task: the built-in agent, whose model is
    /// DuoWave's door; the simple agent, which asks for them between its rounds; one connected by hand that thinks
    /// through the door (`door`). Else they wait for the end of its turn, and the receipt says so.
    pub fn thinks_at_door(&self) -> bool {
        self.own || self.kind == AgentKind::Simple || self.door
    }

    /// How long its harness lets one call of the home line run: the built-in agent's harness is DuoWave's to set, and it
    /// sets `AGENT_CALL` there (crates/duowave-pc/src/own_agent/config.rs); the simple agent calls the line inside the
    /// hub; an agent connected by hand says nothing of its own, and DuoWave does not guess it.
    pub fn harness(&self) -> Harness {
        if self.own {
            Harness::Known(AGENT_CALL)
        } else if self.kind == AgentKind::Simple {
            Harness::Hub
        } else {
            Harness::Unknown
        }
    }

    /// Its system's id.
    pub fn system(&self) -> String {
        format!("agent-{}", self.id)
    }

    /// As people know it: DuoWave's own agent by the name of its kind in the interface's language, said «агент» or
    /// «agent» in either; another as it was connected.
    fn shown(mut self) -> AgentLink {
        if self.kind == AgentKind::Simple {
            self.title = crate::tr!(own_agent::simple_agent);
            self.names = AgentKind::Simple.names();
        }
        if self.own {
            self.title = crate::tr!(works::agent);
            self.names = ["агент", "agent"].iter().map(|name| name.to_string()).collect();
        }
        self
    }
}

/// A connection as the panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    pub id: String,
    pub system: String,
    pub title: String,
    pub kind: AgentKind,
    pub address: String,
    pub model: String,
    pub names: Vec<String>,
    /// The address is on this computer or in the home network: the agent can call home.
    pub home: bool,
    pub created_at: String,
    /// DuoWave's own agent: «Поручить агенту…», no address to show.
    pub own: bool,
    /// The tools it calls with no «Разрешить?»: «Всегда можно» (docs/plans/agent-first.md, §7), by their kept keys.
    pub always: Vec<String>,
    /// The same as the window shows them: the action and whose it is, in the maker's words.
    pub always_shown: Vec<super::home_line::AlwaysShown>,
    /// In «Кто берёт задачи» (docs/plans/agent-first.md, §4).
    pub takes: bool,
}

impl From<&AgentLink> for LinkView {
    fn from(link: &AgentLink) -> LinkView {
        LinkView {
            id: link.id.clone(),
            system: link.system(),
            title: link.title.clone(),
            kind: link.kind,
            address: link.address.clone(),
            model: link.model.clone(),
            names: link.names.clone(),
            home: in_home(&link.address),
            created_at: link.created_at.clone(),
            own: link.own,
            takes: link.takes_tasks(),
            always: Vec::new(),
            always_shown: Vec::new(),
        }
    }
}

/// What a check says: whether the agent answers, in words, and who it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub ok: bool,
    pub line: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<AgentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub models: Vec<String>,
}

/// The lines for the agent's own settings: so it can call home (an agent in the home only).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snippet {
    pub url: String,
    pub token: String,
    pub hermes: String,
    pub openclaw: String,
    /// For an agent on this computer that runs in a box: the home line's address as the box reaches it. There
    /// 127.0.0.1 is the box itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<BoxUrl>,
}

/// The home line's address from a box on this computer: `docker` (Docker Desktop's `host.docker.internal`),
/// `docker-linux` (Docker's bridge on Linux), `wsl` (Windows as WSL's network sees it).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoxUrl {
    pub place: String,
    pub url: String,
}

/// This computer's addresses toward its boxes, as (place, address): the computer's floor gives them
/// (src/computer, `box_hosts`).
pub type BoxHosts = Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>;

/// A connection made: the snippet is in this answer only, with its key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Connected {
    pub link: LinkView,
    pub line: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<Snippet>,
}

/// Who answered a check, and with which model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: AgentKind,
    pub model: String,
    pub models: Vec<String>,
}

impl Found {
    /// The words of a check that passed.
    pub fn line(&self) -> String {
        match self.kind {
            AgentKind::Other if !self.model.is_empty() => {
                crate::tr!(works::agent_answers_model, model = &self.model)
            }
            AgentKind::Other => crate::tr!(works::agent_answers),
            kind => crate::tr!(works::agent_answers_2, agent = kind.title()),
        }
    }
}

/// The secret of an agent's own key.
pub fn secret_id(link: &str) -> String {
    format!("agent:{link}:key")
}

/// The address as kept: trimmed, with no slash, `/v1` or `/v1/chat/completions` at its end; why not, in words. An agent
/// outside the home is reached by https only: its key must not cross the internet in the open.
pub fn address_of(said: &str) -> Result<String, String> {
    let mut address = said.trim().trim_end_matches('/').to_string();
    for tail in ["/chat/completions", "/v1"] {
        if let Some(rest) = address.strip_suffix(tail) {
            address = rest.trim_end_matches('/').to_string();
        }
    }
    let wrong = || crate::tr!(works::address_starts_with);
    let url = url::Url::parse(&address).map_err(|_| wrong())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(wrong());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(crate::tr!(works::key_goes_into));
    }
    if url.scheme() == "http" && !in_home(&address) {
        return Err(crate::tr!(works::agent_outside_home));
    }
    Ok(address)
}

/// The host of an address, without brackets.
fn host_of(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    Some(url.host_str()?.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase())
}

/// The address is on this computer or in the home network.
pub fn in_home(address: &str) -> bool {
    host_of(address).is_some_and(|host| crate::utils::net::is_local(&host))
}

/// The address is this computer itself.
fn on_this_computer(address: &str) -> bool {
    host_of(address).is_some_and(|host| host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()))
}

/// The models of a `/v1/models` answer: each one's id and whose it is (`owned_by`).
fn models_of(value: &Value) -> Vec<(String, String)> {
    let list = value.get("data").or_else(|| value.get("models")).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model.get("id").or_else(|| model.get("name")).and_then(Value::as_str)?.trim();
            let owner = model.get("owned_by").and_then(Value::as_str).unwrap_or_default();
            (!id.is_empty()).then(|| (id.to_string(), owner.to_ascii_lowercase()))
        })
        .collect()
}

/// Who answers, by the models it names (checked 28.11 in both agents' sources): OpenClaw lists `openclaw`,
/// `openclaw/default` and `openclaw/<agent>`, owned by `openclaw`; Hermes lists its profile's name, owned by `hermes`.
/// Anything else is another agent, with its first model.
pub fn found_of(models: &[(String, String)]) -> Found {
    let ids: Vec<String> = models.iter().map(|(id, _)| id.clone()).collect();
    let lower = |id: &str| id.to_ascii_lowercase();
    let openclaw = |(id, owner): &(String, String)| owner == "openclaw" || lower(id).starts_with("openclaw");
    if models.iter().any(openclaw) {
        let model = ["openclaw", "openclaw/default", "openclaw/main"]
            .iter()
            .find_map(|wanted| ids.iter().find(|id| lower(id) == *wanted))
            .or_else(|| models.iter().find(|model| openclaw(model)).map(|(id, _)| id))
            .cloned()
            .unwrap_or_default();
        return Found { kind: AgentKind::Openclaw, model, models: ids };
    }
    let hermes = |(id, owner): &&(String, String)| owner == "hermes" || lower(id).contains("hermes");
    if let Some((model, _)) = models.iter().find(hermes) {
        return Found { kind: AgentKind::Hermes, model: model.clone(), models: ids };
    }
    let model = ids.first().cloned().unwrap_or_default();
    Found { kind: AgentKind::Other, model, models: ids }
}

/// Whether an agent answers at the address with the key, and who it is; why not, in words.
pub async fn check(client: &reqwest::Client, address: &str, key: &str) -> Result<Found, String> {
    let nobody = || crate::tr!(works::nobody_answers_at);
    let wrong_key = || crate::tr!(works::key_does_not);
    let listed = client.get(format!("{address}/v1/models")).bearer_auth(key).timeout(CHECK_TIME).send().await;
    let listed = listed.map_err(|error| {
        tracing::info!(target: "mcp", "agent check at {address}: {}", crate::utils::http::why_failed(&error));
        nobody()
    })?;
    match listed.status().as_u16() {
        401 | 403 => return Err(wrong_key()),
        200..=299 => {
            let models = listed.json::<Value>().await.map(|value| models_of(&value)).unwrap_or_default();
            if !models.is_empty() {
                return Ok(found_of(&models));
            }
        }
        _ => {}
    }
    // No list of models: a chat with no messages runs no turn, and its answer tells the door apart.
    let asked = client
        .post(format!("{address}/v1/chat/completions"))
        .bearer_auth(key)
        .timeout(CHECK_TIME)
        .json(&json!({ "model": "", "messages": [] }))
        .send()
        .await
        .map_err(|_| nobody())?;
    match asked.status().as_u16() {
        401 | 403 => Err(wrong_key()),
        404 | 405 => Err(crate::tr!(works::door_for_tasks)),
        200..=299 | 400 | 422 => Ok(Found { kind: AgentKind::Other, model: String::new(), models: Vec::new() }),
        429 | 503 => Err(crate::tr!(works::agent_is_busy)),
        code => Err(crate::tr!(works::agent_gave_answer, code = code)),
    }
}

/// What the work tells the agent beside its words (stage 2 of docs/plans/agent-first-decisions.md): the language to
/// answer in, the time it was asked for, where to show the result, the folder named.
#[derive(Debug, Clone, Default, PartialEq)]
struct Asked {
    language: Option<String>,
    due_at: Option<u64>,
    show: Option<String>,
    folder: Option<String>,
    /// The plan of the work it goes on (docs/plans/projects-board.md, §2).
    plan: Option<String>,
    /// The project the work is in: its title, and its folder where the agent's machine sees it — None when the machine
    /// does not share the home's projects (the hand check of 11.12, finding 29).
    project: Option<ProjectNote>,
    /// The task's own folder where the agent's machine sees it, for a task in no project; None — not on its machine.
    own_folder: Option<String>,
    /// The ended task whose talk this one goes on (`Start::after`): this is a task of its own, with its own id.
    after: Option<String>,
    /// Where the person has the folders the agent's machine shares (`OwnRules::home`): the note gives both paths.
    home: Option<String>,
    /// The chat's words just before the task (docs/plans/task-threads.md, section 4), for an agent that may read the
    /// home's chats.
    before: Option<String>,
}

/// A work's project as its agent is told it.
#[derive(Debug, Clone, Default, PartialEq)]
struct ProjectNote {
    title: String,
    /// Its folder where the agent's machine sees it; None — not on its machine.
    place: Option<String>,
    /// How things are made in it, when the person chose (docs/plans/agent-first.md, §11): `desk` or `program`.
    way: Option<String>,
    /// What its other tasks made, a line each, for an agent that may read the home's chats.
    made: Vec<String>,
    /// The folder the task had before it became this project, on the agent's machine: its files are in `place` now.
    before: Option<String>,
}

impl Asked {
    fn of(start: &Start) -> Asked {
        Asked {
            language: start.language.clone(),
            due_at: start.due_at,
            show: start.show.clone(),
            folder: start.folder.clone(),
            plan: start.plan.clone(),
            project: None,
            own_folder: None,
            after: start.after.clone(),
            home: None,
            before: start.memory.before.clone(),
        }
    }

    /// The same, with the project at the agent's own place: the built-in agent's machine shares the home folder's
    /// `Projects` (`agent_media::SHARED_FOLDERS`), so a project's folder is there by its name; `home`, where the person
    /// has those folders.
    fn of_on(start: &Start, shares_projects: bool, home: Option<String>) -> Asked {
        let own = |folder: &str| {
            format!("{}/{}/{folder}", super::agent_media::MACHINE_HOME, super::agent_media::AGENT_FOLDER)
        };
        let project = start.project.as_ref().map(|project| {
            let before = project.before.as_deref().filter(|_| shares_projects).map(own);
            let place = project.folder.as_deref().filter(|_| shares_projects).map(|folder| {
                format!("{}/{}/{folder}", super::agent_media::MACHINE_HOME, crate::bus::providers::files::PROJECTS)
            });
            let (title, way, made) = (project.title.clone(), project.way.clone(), project.made.clone());
            ProjectNote { title, place, way, made, before }
        });
        let own_folder = start.own_folder.as_deref().filter(|_| shares_projects && project.is_none()).map(own);
        Asked { project, own_folder, home: home.filter(|_| shares_projects), ..Asked::of(start) }
    }
}

/// Where a thing is made (docs/plans/agent-first.md, §11, the owner's two ways of 12.12). The Workshop only by its clear
/// signs: a widget, an app on the desk or a window, the Workshop named. Everything else is the agent's own, its files
/// in a project's folder. One question, only for a thing to keep using with none of those signs that is not plainly a
/// program. Read by its sense, in any language: no word of the task decides it. (The hand check of 12.12: «сделай
/// приложение, которым я буду управлять hetzner» became a Python server in the agent's own machine, which the person
/// could not open; the first fix, «a thing to keep using goes to the Workshop», pulled sites and scripts there too.)
/// What an agent reads after the person's words said while its task goes (layer 3 of
/// docs/plans/continuous-talk-b9-fixes.md): where they go, as the home line's rules say (`task_place`).
fn place_them(task: &str) -> String {
    format!("Put each request into the plan of task {task} with task_place, then go on with it.")
}

/// Over the chat's words said just before a task (`Asked::before`).
const SAID_BEFORE: &str =
    "Said in the chat just before this task was given. It is no part of the task and asks nothing \
of you: read it only to understand what the task's words point at («it», «this», «there»).";

/// The words of the task's note that name it: a model call of the agent whose talk holds them is a step of that task
/// (М3 of docs/plans/continuous-talk-b9-fixes.md, `LinkedAgent::at_step`).
fn named_task(work: &str) -> String {
    format!("Its id in DuoWave is {work}.")
}

/// The person's words said while a task goes, as its agent reads them: `ADDED`, the words, where to put them.
fn added_for(work: &str, later: &[String]) -> Option<String> {
    added_words(later).map(|words| format!("{ADDED} {words}\n{}", place_them(work)))
}

pub const MAKE_TO_USE: &str = "Where to make things: build at DuoWave's Workshop, when you have its tools, only \
when the person asks for a widget, an app on their desk or a window, or names the Workshop — by its sense, in any \
language. There it is checked, tried on and put on their desk, and its keys go into its settings, never into the code \
or its store. Before a new thing there, read the Workshop's docs «home»: it names the home's own apps; when one already \
does what is asked or is close, ask once with ask_choice whether to change it or make a new one beside it, and never \
turn an app off or replace it yourself. \
Everything else is yours to do: a site, a bot, a script, a program, a report, a one-off task. A question or a one-off \
task: do it and answer. A task that \
leaves files (code, a site, a program): write them to the folder DuoWave names for this task, below. Start a project \
with DuoWave's project_start only when the person asks for one, in any words of any language: a task in no project is \
as good without. It takes the task's files along and gives their new folder. DuoWave shows the person what you made there, with a \
way to open it: at the end name what you made, not where it lies or how to open it, and only for a program they must \
start say how to start it. Ask only when the person wants a thing to keep using, none of the Workshop's signs is \
there, and it is not plainly a program of its own: ask once with ask_choice — on their DuoWave desk, or a separate \
program — and when the task is in a project, keep the answer with project_way.";

/// What an answer is with no kind of answers switched on, and one that is said aloud.
pub const IN_WORDS: &str =
    "A list, ideas, a plan or a comparison asked for in passing is an answer, not a file: give it \
in your answer, and write no file for it unless the person asks for a file, in a project too.";

/// How the question about a card that was not shown begins (`card_after`): DuoWave's word, not the person's.
const CARD_ASKED: &str = "[DuoWave, not the person] The person has your answer already, in words.";
/// The time an agent has for that card.
const CARD_TIME: Duration = Duration::from_secs(60);

/// Whether a turn's last words are that question.
pub(crate) fn asks_for_card(words: &str) -> bool {
    words.starts_with(CARD_ASKED)
}

/// Whether a task's answer is for a look in the chat: not one said aloud, made for the desk, or made in a folder.
fn looked_at_in_chat(asked: &Asked) -> bool {
    !matches!(asked.show.as_deref(), Some("speaker" | "desk")) && asked.project.is_none() && asked.folder.is_none()
}

/// The question about the card of a task's answer.
fn card_wanted(work: &str) -> String {
    format!(
        "{CARD_ASKED} It has things found or numbers, and those are easier to look at on a card. If a card shows them \
         better, call show_card once now for the task \"{work}\", with what your answer already says: each thing with \
         its picture and its own link where you have them, nothing new, no file. Call no other tool and look nothing \
         up. If words are better here (steps, advice, an explanation, a text, or the person asked for plain words), \
         call nothing. Then reply with one word, done: nobody reads this reply."
    )
}

/// The kinds of answers an agent makes with a computer alone: the simple agent is not told of them.
const NEEDS_A_COMPUTER: [&str; 2] = ["table", "pdf"];

/// Which kind of answer a task gets (docs/plans/task-threads.md, section 16): the one the person named, else the one its
/// skill says the answer is, else words. One rule names them all, so no two skills claim the same answer. `answers`:
/// the kinds of the home, those switched off too.
fn kind_of_answer(answers: &[SkillInfo]) -> String {
    let named = |on: bool| {
        answers.iter().filter(move |skill| skill.on == on).filter_map(|skill| Some((skill, skill.answer.as_ref()?)))
    };
    let on: Vec<String> = named(true)
        .map(|(skill, answer)| format!("{} (skill {}), when {}", answer.kind, skill.name, answer.when))
        .collect();
    if on.is_empty() {
        return IN_WORDS.to_string();
    }
    let mut rule = format!(
        "What kind of answer: one kind for a task. The person named one (a card, a page, a table, a PDF, a file of \
         another kind, just words), in any words of any language: that one. Named none: go by what the answer is for. \
         {}. Everything else, and any short answer, is words, and leaves no file; so is every answer that would be a \
         file when you have nothing to write files with. Read the skill first (skill_open, or your copy of it). Then \
         the chat gets only the total in one to three sentences, and the thing itself is shown by show_card, a file as \
         its file: never tell in the chat what stands in it. Asked to change a file, change the same one.",
        on.join("; ")
    );
    let off: Vec<&str> = named(false).map(|(_, answer)| answer.kind.as_str()).collect();
    if !off.is_empty() {
        rule.push_str(&format!(
            " The person switched these off, so make one only when they ask for it by name: {}.",
            off.join(", ")
        ));
    }
    rule
}

/// The line for the agent with each task, in English: the work's id, that DuoWave says the answer itself, and how the
/// agent's own steps, questions and cards about it reach the same work (docs/plans/own-agent/result-cards.md,
/// «Teaching the agent»: Hermes never shows its model an MCP server's `instructions`, so the rules ride here). Then the
/// work's own lines: its language named in English, its time, where to show it, its folder (finding 29 of the hand
/// check of 09.12: no line said which language to answer in, and the agent took Russian from its rules). Last, its web
/// tools (finding 21: an answer from memory passed for fresh facts): those DuoWave gives it, named, or none — it says it
/// answers from memory; an agent whose own tools DuoWave does not see (`web` None) is told to look things up with
/// whatever it has, and to say it answers from memory only when nothing it has reaches the web.
///
/// `answers`: the kinds of answers of the home (`kind_of_answer`). What is said aloud has none.
fn note_for(work: &str, asked: &Asked, now: u64, web: Option<&[String]>, answers: &[SkillInfo]) -> String {
    let desk = asked.show.as_deref() == Some("desk");
    let aloud = asked.show.as_deref() == Some("speaker");
    // Cards switched off («Виды ответов»): nothing here may tell it to show one by itself.
    let cards = !answers.iter().any(|skill| !skill.on && skill.answer.as_ref().is_some_and(|kind| kind.kind == CARD));
    let answers = if aloud { IN_WORDS.to_string() } else { kind_of_answer(answers) };
    let no_desk = if desk { "" } else { ", and do not call desk_card for this task" };
    let shown = if cards {
        "When the result is things, numbers or a file, show it with DuoWave's show_card for this task before your final \
         answer."
    } else {
        "A file you made is shown with DuoWave's show_card for this task before your final answer."
    };
    let mut note = format!(
        "DuoWave, the voice hub of this home, gives you this task. {named} DuoWave shows your \
         answer and says a short result aloud by itself, so answer as you would in a chat, and begin your final answer \
         with its result in one or two short sentences: those are said aloud. If you have DuoWave's tools: report \
         steps with task_step and ask the person with ask_yes_no, both with task \"{work}\"{no_desk}. {shown} When \
         the person must choose before you go on, use DuoWave's ask_choice. Before your final answer call task_step \
         with how far the task came as its state: ready only when all that was asked is done, unfinished when a part of \
         it is, failed when none is. DuoWave's first word aloud follows it: a call that was refused, or that only waits \
         for something, did nothing yet. After a step that sends, pays or books, tell \
         what came of it with task_step's outcome. A task of two steps or more: call task_plan first with its steps, \
         and again when a step ends. {MAKE_TO_USE} {answers}",
        named = named_task(work),
    );
    // A follow-up goes on with the talk of a task that ended, whose id the agent saw there (and a harness that keeps
    // its session saw its calls): that id takes no more calls (the re-check of 11.12, N41: the agent showed its card
    // for the ended task, was refused, and answered «the card is no longer shown» in place of the answer).
    if let Some(after) = asked.after.as_deref().filter(|after| *after != work) {
        note.push_str(&format!(
            " This task goes on with the talk of the task {after}, which has ended: it is a new task of its own. Call \
             DuoWave's tools with {work}, never {after}; a card the person wants now is shown again for {work}."
        ));
    }
    if let Some(plan) = asked.plan.as_deref().filter(|plan| !plan.trim().is_empty()) {
        note.push(' ');
        note.push_str(plan);
    }
    if let Some(language) = asked.language.as_deref().filter(|language| !language.trim().is_empty()) {
        let name = crate::locale::english_name(language);
        // The words it writes while it works are seen too: its newest sentence is the work's line (finding 20), and
        // an agent that took them for its own thinking wrote them in English (the re-check of 11.12, N39).
        note.push_str(&format!(
            " Answer, and write everything people see (cards, widgets, files, messages), in {name} — your steps and \
             plan too, and the words you write while you work: DuoWave shows your newest sentence as the task's line."
        ));
    }
    if let Some(due_at) = asked.due_at {
        let zone = crate::talk::due::zone();
        let at = crate::talk::due::clock_of(due_at, zone);
        if due_at > now + crate::talk::due::SLACK_MS {
            let now = crate::talk::due::clock_of(now, zone);
            note.push_str(&format!(
                " The person asked for this at {at} ({zone}); it is {now} now. Set follow_up for {at} and do the task \
                 then, not now.",
                zone = zone.name()
            ));
        } else {
            note.push_str(&format!(
                " The person asked for this at {at} ({zone}); that time has come: do it now, and set no timer for it.",
                zone = zone.name()
            ));
        }
    }
    match asked.show.as_deref() {
        Some("chat") => note.push_str(" Show the result in the chat, with show_card."),
        Some("desk") => note.push_str(" The person wants the result on the desk: put it there with desk_card."),
        Some("speaker") => note.push_str(
            " The result is said aloud on the speaker: make the first sentences of your answer the whole result, \
             plain, with no tables or links.",
        ),
        _ => {}
    }
    // The folders the machine shares, by both their paths (fix 17 of docs/plans/continuous-talk-b9-fixes.md): the
    // agent named a file by its machine's path, which the person has not.
    if let Some(home) = asked.home.as_deref() {
        let (machine, shared) = (super::agent_media::MACHINE_HOME, super::agent_media::SHARED_FOLDERS);
        let (theirs, ours): (Vec<String>, Vec<String>) =
            shared.iter().map(|folder| (format!("{home}/{folder}"), format!("{machine}/{folder}"))).unzip();
        note.push_str(&format!(
            " The folders {} of your machine are the person's {}, the same files: when you name a file there to the \
             person, give the path they have.",
            ours.join(" and "),
            theirs.join(" and ")
        ));
    }
    match &asked.project {
        Some(ProjectNote { title, place: Some(place), before, .. }) => {
            let theirs = asked.home.as_deref().map(|home| super::agent_media::person_paths(place, home));
            let theirs = theirs.map(|theirs| format!(" (the person's {theirs})")).unwrap_or_default();
            note.push_str(&format!(
                " This task is in the project «{title}»: «the project» and «its folder» mean this one, no other. Its \
                 folder is {place}{theirs}: write the files the task makes there, not in a folder of your own."
            ));
            if let Some(before) = before {
                note.push_str(&format!(
                    " The task became this project: what it made before is in the project's folder, and {before}, where \
                     it was, is no more."
                ));
            }
        }
        Some(ProjectNote { title, place: None, .. }) => note.push_str(&format!(
            " This task is in the project «{title}»: «the project» means this one, no other. Its folder is not on your \
             machine: give a file the task makes with show_card, and DuoWave keeps it in the project's folder."
        )),
        None => {
            if let Some(own) = &asked.own_folder {
                let theirs = asked.home.as_deref().map(|home| super::agent_media::person_paths(own, home));
                let theirs = theirs.map(|theirs| format!(" (the person's {theirs})")).unwrap_or_default();
                note.push_str(&format!(
                    " This task is in no project and has a folder of its own for its files: {own}{theirs}. Make it when \
                     the first such file comes, and put none beside it: that place is every task's."
                ));
            }
        }
    }
    // What the project has already (docs/plans/task-threads.md, section 4): «this table», «the plan» may mean it.
    let made = asked.project.as_ref().map(|project| project.made.join("; ")).filter(|made| !made.is_empty());
    if let Some(made) = made {
        note.push_str(&format!(
            " Made in this project before this task, the newest first: {made}. The task's words may mean one of these: \
             read it before you use or change it, and DuoWave's open_found gives one whole by its ref in brackets, when \
             you have that tool."
        ));
    }
    // The person's answer to «where to make it», kept on the project (§11): no question again.
    match asked.project.as_ref().and_then(|project| project.way.as_deref()) {
        Some("desk") => note.push_str(
            " In this project the person chose to have things made on their DuoWave desk, at the Workshop: do not ask \
             where to make them.",
        ),
        Some("program") => note.push_str(
            " In this project the person chose to have things made as programs of their own, in its folder: do not \
             ask where to make them.",
        ),
        _ => {}
    }
    if let Some(folder) = asked.folder.as_deref() {
        note.push_str(&format!(" The person named the folder «{folder}»: do the task in it."));
    }
    match web {
        // DuoWave does not see what this agent has (its own machine, terminal, browser): nothing here may say it has no
        // web (the re-check of 11.12, N37: «if you have no web search tool, say so» read as «you have none», and the
        // built-in agent, whose terminal reaches the web, gave up a booking without one search).
        None => note.push_str(
            " Look up what the task needs from the internet with whatever you have — a search tool, your terminal \
             (curl, a script), a browser — before you say it cannot be done. Only when nothing you have reaches the \
             web, say in your answer that you answer from memory and the facts may be out of date.",
        ),
        Some([]) => note.push_str(
            " You have no web search tool: when the task needs facts from the internet, say in your answer that you \
             answer from memory and the facts may be out of date.",
        ),
        Some(tools) => {
            note.push_str(&format!(" Your web tools: {}; use them for fresh facts.", tools.join(", ")));
        }
    }
    note
}

/// What the task line says of a step that sends, books, orders, pays or publishes (the hand check of 11.12, finding
/// 25): the rule holds the act, not the tool, so the agent's own terminal and web requests ask the gate first too. The
/// decision is `sending_for`: the task's rule line, or the built-in agent's right to send and buy. Where it lets such
/// steps go, the line says they need no question; where it is asked, `ASK_FIRST`; where the person closed it, that no
/// question lifts it — and, as for every rule of the act, that the task is still done up to that step (the re-check of
/// 11.12, N37: «never buy anything» beside «ask first» read as «this task cannot be done», and the agent searched
/// nothing).
fn ask_first(sending: Option<bool>) -> String {
    match sending {
        Some(true) => "The person lets you send, book, order and pay in this task without asking first: such a step \
                       needs no question."
            .to_string(),
        Some(false) => "The person closed to you every step that sends, books, orders, pays or publishes anything \
                        anywhere — with DuoWave's tools, your own terminal, a script or a web request alike —, and no \
                        question lifts it: take no such step. Do the task up to it — look things up, compare, prepare \
                        —, then give the person what they need to take that step themselves, and say it is closed in \
                        DuoWave's rights for the agent. Reading, searching and looking things up are free."
            .to_string(),
        None => super::home_line::ASK_FIRST.to_string(),
    }
}

/// The whole sentences of a text, cleaned of marks, with where each ends: a heading, a table's row and a list's number
/// are no sentences. A stop ends a sentence only before a space or the end: «Ubuntu 26.04», «v1.2» and an address go
/// on (hand check 30.11: «Ubuntu 26. 04 LTS … и Ubuntu 26.»).
fn sentences(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let ends = match letter {
            '\n' => true,
            '.' | '!' | '?' | '…' => next.is_none_or(char::is_whitespace),
            _ => false,
        };
        if ends {
            let end = at + letter.len_utf8();
            if let Some(sentence) = cleaned(&text[start..end]) {
                found.push((end, sentence));
            }
            start = end;
        }
    }
    found
}

/// A piece of text as a sentence: marks taken off, spaces made one; none when it is no sentence.
fn cleaned(piece: &str) -> Option<String> {
    let line = piece.trim();
    if line.starts_with('#') || line.starts_with('|') || line.starts_with("```") {
        return None;
    }
    let cleaned = line.trim_start_matches(['-', '*', '>', '•', ' ']).replace("**", "").replace('`', "");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = cleaned.split_whitespace().filter(|word| word.chars().any(char::is_alphabetic)).count();
    (words >= 2).then_some(cleaned)
}

/// A sentence without «Готово» («Done») at its head, the next word with a capital letter; none when nothing else is in
/// it. «Готовое…» is another word and stays.
fn without_done(sentence: &str) -> Option<String> {
    for done in ["готово", "done"] {
        let count = done.chars().count();
        let head: String = sentence.chars().take(count).collect();
        let rest: String = sentence.chars().skip(count).collect();
        if head.to_lowercase() != done || rest.chars().next().is_some_and(char::is_alphanumeric) {
            continue;
        }
        let rest = rest.trim_start_matches(|letter: char| {
            letter.is_whitespace() || matches!(letter, ':' | '.' | ',' | '!' | '—' | '–' | '-')
        });
        if rest.chars().filter(|letter| letter.is_alphabetic()).count() < 2 {
            return None;
        }
        let mut letters = rest.chars();
        let first = letters.next()?;
        return Some(first.to_uppercase().chain(letters).collect());
    }
    Some(sentence.to_string())
}

/// A text cut to `most` characters, with «…» when cut.
fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// A step: the last whole sentence of what came so far.
fn last_sentence(text: &str) -> Option<String> {
    sentences(text).pop().map(|(_, sentence)| cut(&sentence, STEP_MAX))
}

/// The newest line of a turn: the last whole sentence of its text's end, the agent's own words. A tool at work is
/// never the line: its label is the harness's, often a command (the hand check of 11.12, finding 20).
fn newest(text: &str) -> Option<String> {
    let from = text.len().saturating_sub(TAIL);
    let from = (from..text.len()).find(|at| text.is_char_boundary(*at)).unwrap_or(text.len());
    sentences(&text[from..]).pop().map(|(_, sentence)| cut(&sentence, STEP_MAX))
}

/// What is said aloud of an answer: its first sentence, and the second when the first is short.
fn summary_of(text: &str) -> Option<String> {
    let mut all: Vec<String> =
        sentences(&format!("{}\n", text.trim_end())).into_iter().map(|(_, sentence)| sentence).collect();
    if all.is_empty() {
        let rest = text.split_whitespace().collect::<Vec<_>>().join(" ");
        return (!rest.is_empty()).then(|| cut(&rest, SUMMARY_MAX));
    }
    // The line around the summary says «…: готово.» already: the agent's own «Готово:» goes.
    match without_done(&all[0]) {
        Some(first) => all[0] = first,
        None if all.len() > 1 => {
            all.remove(0);
        }
        None => {}
    }
    let first = all.remove(0);
    let said = match all.first() {
        Some(second) if first.chars().count() < 80 => format!("{first} {second}"),
        _ => first,
    };
    // The line above a list that is no sentence itself: its colon leads to nothing here.
    Some(cut(said.trim_end_matches(':'), SUMMARY_MAX))
}

/// A stream's events, line by line: the `event:` name before a `data:` line, and its data. An OpenAI stream sends one
/// `data:` line in each event; Hermes names its own (`hermes.tool.progress`, `approval.request`).
#[derive(Default)]
struct Sse {
    buffer: Vec<u8>,
    event: Option<String>,
}

impl Sse {
    /// The events this chunk completes: each one's name, when it has one, and its data.
    fn feed(&mut self, chunk: &[u8]) -> Vec<(Option<String>, String)> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            events.extend(self.line(&line));
        }
        events
    }

    /// The last line, when the stream closed with no line end.
    fn rest(&mut self) -> Option<(Option<String>, String)> {
        let line = std::mem::take(&mut self.buffer);
        self.line(&line)
    }

    fn line(&mut self, line: &[u8]) -> Option<(Option<String>, String)> {
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end_matches(['\n', '\r']);
        if line.is_empty() {
            self.event = None;
            return None;
        }
        if let Some(name) = line.strip_prefix("event:") {
            self.event = Some(name.trim().to_string());
            return None;
        }
        let data = line.strip_prefix("data:")?;
        Some((self.event.clone(), data.strip_prefix(' ').unwrap_or(data).to_string()))
    }
}

/// Hermes asks to allow one of its commands (`approval.request` in its stream, checked 28.11): the run waits for
/// `POST /v1/runs/<run>/approval`, and denies by itself after its own time (5 minutes unless set otherwise).
#[derive(Debug, Clone)]
struct Approval {
    run: String,
    request: Option<String>,
    choices: Vec<String>,
    /// The run's execution generation, when the event names it: Hermes with its session authority takes an answer
    /// only with it (`execution_generation`, the hand check of 05.12: 400 `invalid_params` without it).
    generation: Option<i64>,
}

/// An approval asked of the person now.
#[derive(Debug, Clone)]
struct Pending {
    work: String,
    approval: Approval,
    wanted: Wanted,
    /// The agent wrote on since it asked: its own time for the answer was shorter, and nothing waits for it any more.
    passed: bool,
}

/// Why the agent took no answer to an approval.
#[derive(Debug, Clone)]
struct NotTaken {
    status: Option<u16>,
    why: String,
    /// It waits for this answer no longer: it denied by itself, or its run ended.
    over: bool,
}

/// What an approval is about, as the agent says it: the command, and why it asks before this one. Outside text.
#[derive(Debug, Clone, Default, PartialEq)]
struct Wanted {
    command: Option<String>,
    why: Option<String>,
}

impl Wanted {
    /// In a few words, for the work's line and the log: why it asks, else the command.
    fn line(&self) -> String {
        let said = self.why.as_deref().or(self.command.as_deref());
        said.map(|said| cut(said, 200)).unwrap_or_else(|| crate::tr!(works::run_command))
    }

    /// The step itself, word for word: a yes given after the wait is for this one only.
    fn step(&self) -> &str {
        self.command.as_deref().or(self.why.as_deref()).unwrap_or_default()
    }

    /// It was not allowed: the step as the log keeps it.
    fn refused(&self, work: &str) -> SystemEvent {
        let command = Some(cut(self.step(), USED_MAX)).filter(|command| !command.is_empty());
        let used = ToolUse { tool: "execute".into(), command, ..ToolUse::default() };
        SystemEvent::Used { work: work.to_string(), used, refused: true, line: None }
    }
}

/// The approval an event asks for, and what it is about.
fn approval_of(event: Option<&str>, value: &Value) -> Option<(Approval, Wanted)> {
    let named = event == Some("approval.request");
    if !named && (value.get("run_id").is_none() || value.get("request_id").is_none()) {
        return None;
    }
    let run = value.get("run_id").and_then(Value::as_str)?.to_string();
    // The run is a part of the address the answer goes to: an id, never a path.
    if run.is_empty() || !run.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_.".contains(letter)) {
        return None;
    }
    let request = value.get("request_id").and_then(Value::as_str).map(str::to_string);
    let choices = value.get("choices").and_then(Value::as_array).into_iter().flatten();
    let choices = choices.filter_map(Value::as_str).map(str::to_string).collect();
    let said = |key: &str| {
        value.get(key).and_then(Value::as_str).map(str::trim).filter(|said| !said.is_empty()).map(str::to_string)
    };
    let wanted = Wanted { command: said("command"), why: said("description") };
    let generation = value.get("execution_generation").and_then(Value::as_i64);
    Some((Approval { run, request, choices, generation }, wanted))
}

/// Whether the agent's refusal of an answer says that nothing waits for it: Hermes's `approval_not_pending` (it denied
/// by itself) and `approval_not_active` (the run ended), read in its code on 23.12.
fn is_over(refusal: &str) -> bool {
    let code = serde_json::from_str::<Value>(refusal).ok();
    let code = code.as_ref().and_then(|value| value.pointer("/error/code")).and_then(Value::as_str);
    matches!(code, Some("approval_not_pending" | "approval_not_active"))
}

/// An event of Hermes's tools (`hermes.tool.progress`), at work or done.
fn is_tool(event: Option<&str>, value: &Value) -> bool {
    event == Some("hermes.tool.progress") || value.get("toolCallId").is_some()
}

/// A tool at work, in Hermes's stream (`hermes.tool.progress`, `running`): its label is a step.
fn tool_of(event: Option<&str>, value: &Value) -> Option<String> {
    if !is_tool(event, value) {
        return None;
    }
    if value.get("status").and_then(Value::as_str) != Some("running") {
        return None;
    }
    let label = ["label", "tool"].iter().find_map(|key| value.get(*key).and_then(Value::as_str))?.trim();
    (!label.is_empty()).then(|| cut(label, STEP_MAX))
}

/// What a tool of the agent's run is to a person who reads how the work went, by its name in the agent's harness.
fn step_kind(name: &str) -> &'static str {
    match name {
        "read_file" | "read" | "vision_analyze" => "read",
        "write_file" | "patch" | "write" | "edit" => "edit",
        "search_files" | "grep" | "find" | "ls" => "search",
        "terminal" | "execute_code" | "process_manage" | "bash" => "execute",
        "web_search" | "web_extract" => "fetch",
        // Its plan has events of its own; the rest is how it finds its way, not what it did for the task.
        "todo_list" | "memory" | "session_search" | "skill_view" | "skills_list" | "skill_manage" | "tool_search"
        | "tool_describe" | "clarify" => "think",
        name if name.starts_with("browser_") => "fetch",
        _ => "other",
    }
}

/// The names of DuoWave's own doors where an agent's harness has them (crates/duowave-pc/src/own_agent/config.rs and
/// the connection's snippet): what is called there, the home writes down itself.
const OWN_DOORS: [&str; 2] = ["duowave", "workshop"];

/// A tool at work in the agent's stream as a step for the log. None: not a tool's start, or a call at DuoWave's own
/// door.
fn used_of(event: Option<&str>, value: &Value) -> Option<ToolUse> {
    let label = tool_of(event, value)?;
    // The light box names the tool in the label alone: `bash: ls`.
    let (name, what) = match value.get("tool").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => (name.to_string(), Some(label).filter(|label| label != name)),
        None => match label.split_once(": ") {
            Some((name, what)) => (name.to_string(), Some(what.to_string())),
            None => (label, None),
        },
    };
    // A tool of a server: `mcp__duowave__show_card`, or called through the harness's own `tool_call`, whose label
    // begins with the server's title: «Duowave · show card».
    let server = match name.strip_prefix("mcp__") {
        Some(rest) => rest.split_once("__").map(|(server, _)| server.to_lowercase()),
        None if name == "tool_call" => {
            what.as_deref().and_then(|what| what.split_once(" · ")).map(|(server, _)| server.to_lowercase())
        }
        None => None,
    };
    if server.is_some_and(|server| OWN_DOORS.contains(&server.as_str())) {
        return None;
    }
    let tool = step_kind(&name);
    let mut used = ToolUse { tool: tool.to_string(), name, ..ToolUse::default() };
    match tool {
        "read" | "edit" => used.path = what,
        "execute" => used.command = what,
        _ => used.title = what,
    }
    Some(used)
}

/// What a tool of the agent's run does, for the one line of its task (docs/plans/chat-flow.md, section 1): the meaning
/// alone, and of a page its site. `step_kind` is the log's: a search of the web is `fetch` there and one of the files
/// `search`, while a person reads them apart. The simple agent's own names are the Workshop's bench.
fn doing_of(used: &ToolUse) -> Doing {
    let address = || used.title.as_deref().and_then(|title| title.split_whitespace().find(|word| word.contains("://")));
    match used.name.as_str() {
        "web_search" => Doing::of(DoingKind::Search),
        "todo_list" => Doing::of(DoingKind::Plan),
        "append_file" | "edit_file" | "delete_file" | "new_draft" | "merge" | "finish_merge" => {
            Doing::of(DoingKind::Edit)
        }
        "draft_files" | "docs" | "compare" | "history" | "plugin_journal" => Doing::of(DoingKind::Read),
        "check" | "run_function" | "try_phrase" => Doing::of(DoingKind::Execute),
        // A tool of a server the agent has by itself, called by the server's title: «Notion · search».
        "tool_call" => {
            Doing::at(used.title.as_deref().and_then(|title| title.split_once(" · ")).map(|(server, _)| server))
        }
        _ => match used.tool.as_str() {
            "fetch" => address().map(Doing::page).unwrap_or(Doing::of(DoingKind::Fetch)),
            "read" | "search" => Doing::of(DoingKind::Read),
            "edit" => Doing::of(DoingKind::Edit),
            "execute" => Doing::of(DoingKind::Execute),
            "think" => Doing::of(DoingKind::Think),
            _ => Doing::of(DoingKind::Other),
        },
    }
}

/// So much text after the last tool is the answer being written, not a word on the way.
const ANSWER_BEGINS: usize = 240;

/// A turn's answer: the whole text, and what is said aloud of it.
#[derive(Debug)]
struct Answered {
    text: String,
    summary: Option<String>,
}

/// How a turn ended when it did not answer: the state, why in words, and what came before.
#[derive(Debug)]
struct Unanswered {
    state: SystemState,
    /// None: it was stopped, and there is nothing more to say of it.
    why: Option<String>,
    text: String,
}

impl Unanswered {
    fn failed(why: String, text: String) -> Unanswered {
        Unanswered { state: SystemState::Failed, why: Some(why), text }
    }
}

/// The person's words given at a step of the agent, and the message of its talk they stand after (`known_by`).
#[derive(Debug, Clone)]
struct Given {
    text: String,
    after: Option<(&'static str, String)>,
}

/// What a message of an agent's talk is known by at its later steps: results by the calls they answer, because an agent
/// shortens old results on the way, any other by its words. Never by its number: the agent folds its talk, and words
/// put back by a number stood between its call and the call's result, which Claude refuses (25.12, two tasks failed).
fn known_by(message: &LlmMessage) -> (&'static str, String) {
    match message {
        LlmMessage::User(text) | LlmMessage::UserPictures { text, .. } => ("person", text.clone()),
        LlmMessage::Assistant(turn) => ("agent", turn.content.clone()),
        LlmMessage::Tool(results) => {
            ("results", results.iter().map(|result| result.id.as_str()).collect::<Vec<_>>().join(" "))
        }
    }
}

/// Puts the words given at the earlier steps of a turn back into the agent's talk, each right after the message it
/// stood after. The agent folded that message away: its summary has no such words, they were never in its own talk, so
/// they go after the person's last message there, and stay after it from then on. The words keep their order, and none
/// stands between the agent's calls and their results.
fn put_back(given: &mut [Given], messages: &mut Vec<LlmMessage>) {
    let mut least = 0;
    for words in given {
        let stood = messages.iter().rposition(|message| Some(known_by(message)) == words.after);
        let place = stood.or_else(|| messages.iter().rposition(|message| message.user_text().is_some()));
        let mut at = place.map_or(0, |before| before + 1).max(least);
        while matches!(messages.get(at), Some(LlmMessage::Tool(_))) {
            at += 1;
        }
        words.after = messages[..at].last().map(known_by);
        messages.insert(at, LlmMessage::User(words.text.clone()));
        least = at + 1;
    }
}

/// A work given to the agent: its title, the talk so far, its steps, and what came of it.
#[derive(Debug, Clone)]
struct Turn {
    title: String,
    /// The messages so far, the person's and the agent's: what the agent gets again on a follow-up.
    talk: Vec<(&'static str, String)>,
    lines: Vec<String>,
    going: bool,
    state: SystemState,
    outcome: Option<Outcome>,
    /// Words told on the way: the agent's next step takes them (`at_step`), else the next turn.
    later: Vec<String>,
    /// Words given at the agent's steps in this turn: its own talk does not keep them, so every later step of the turn
    /// gets them again where they were (`put_back`).
    given: Vec<Given>,
    /// «Стоп»: the stream is closed, and both agents stop a run whose client left (checked 28.11).
    stop: CancellationToken,
    /// Why it was stopped, when not by the person («Стоп») or a disconnection: the built-in agent's machine changed.
    stopped: Option<String>,
    /// What the work tells the agent beside its words: its note's own lines.
    asked: Asked,
    /// The budget of the home's account at DuoWave refused the last model call of this turn (`refused_at_step`): the
    /// agent could not go on, whatever it answered. The next call that goes out takes it back.
    refused: bool,
}

/// What became of a task after a turn the account at DuoWave refused (`LinkedAgent::held`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// The account does not hold it: the turn's own end stands.
    Not,
    /// It waited, and goes on with one more turn.
    GoesOn,
    /// It was stopped while it waited.
    Stopped,
}

/// How long the hub waits in an agent's work.
#[derive(Debug, Clone, Copy)]
struct Waits {
    /// This long with not a byte from the agent, the work ends (Hermes only).
    silence: Option<Duration>,
    /// This long for the person's answer to an approval of the agent's (`APPROVAL_WAIT`).
    approval: Duration,
}

/// An agent connected by its address: its system in the registry, in front of its key's line.
pub struct LinkedAgent {
    link: AgentLink,
    key: String,
    line: Arc<AgentLine>,
    client: reqwest::Client,
    phone: Notify,
    turns: Mutex<HashMap<String, Turn>>,
    ended: Mutex<VecDeque<String>>,
    /// The approvals asked of the person now, by the question's id.
    approvals: Mutex<HashMap<String, Pending>>,
    waits: Waits,
    /// The built-in agent's rights, for the own connection.
    own_rules: OwnRulesCell,
    me: Weak<LinkedAgent>,
    off: CancellationToken,
    /// The hub stops (`leave`): its works here are cut, not over.
    leaving: std::sync::atomic::AtomicBool,
    /// The last check of the agent's door: when, and whether it answered. None — not checked yet.
    seen: Mutex<Option<(Instant, bool)>>,
    /// A check of the door is running.
    checking: std::sync::atomic::AtomicBool,
    /// In «Кто берёт задачи»: «Брать задачи» switches it with no new connection.
    takes: std::sync::atomic::AtomicBool,
    /// It reads the person's words at its next step (`AgentLink::thinks_at_door`, М3 of
    /// docs/plans/continuous-talk-b9-fixes.md), from the start; one connected by hand from its first call at the door.
    steps: std::sync::atomic::AtomicBool,
    /// The home line whose web tools the simple agent has (finding 21 of the hand check of 09.12): its note names
    /// them. Not set: an agent whose own tools DuoWave does not see.
    web: OnceLock<Weak<HomeLine>>,
    /// The home line whose talk keeps the projects' rule lines (docs/plans/projects-board.md, §5): an approval in a
    /// project follows its rule. Not set: the home's rights only.
    ruled: OnceLock<Weak<HomeLine>>,
    /// The home's account at DuoWave: a task its budget stopped waits here and goes on (docs/plans/
    /// cloud-subscription.md, stage 3). Not set: such a task ends as any the model failed.
    account: OnceLock<AccountCell>,
    /// The answers whose card is being asked for (`card_after`).
    carding: std::sync::atomic::AtomicUsize,
}

impl LinkedAgent {
    /// A task of DuoWave's going, or one of the agent's own shown in «Работы», or a question about a card.
    fn busy(&self) -> bool {
        locked(&self.turns).values().any(|turn| turn.going)
            || self.line.going()
            || self.carding.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    pub fn new(
        link: AgentLink,
        key: String,
        line: Arc<AgentLine>,
        client: reqwest::Client,
        phone: Notify,
        own_rules: OwnRulesCell,
    ) -> Arc<LinkedAgent> {
        let silence = (link.kind == AgentKind::Hermes).then_some(SILENCE);
        let waits = Waits { silence, approval: APPROVAL_WAIT };
        LinkedAgent::made(link, key, line, client, phone, waits, own_rules)
    }

    fn made(
        link: AgentLink,
        key: String,
        line: Arc<AgentLine>,
        client: reqwest::Client,
        phone: Notify,
        waits: Waits,
        own_rules: OwnRulesCell,
    ) -> Arc<LinkedAgent> {
        let takes = std::sync::atomic::AtomicBool::new(link.takes_tasks());
        let steps = std::sync::atomic::AtomicBool::new(link.thinks_at_door());
        Arc::new_cyclic(|me| LinkedAgent {
            takes,
            steps,
            link,
            key,
            line,
            client,
            phone,
            turns: Mutex::new(HashMap::new()),
            ended: Mutex::new(VecDeque::new()),
            approvals: Mutex::new(HashMap::new()),
            waits,
            own_rules,
            me: me.clone(),
            off: CancellationToken::new(),
            leaving: std::sync::atomic::AtomicBool::new(false),
            seen: Mutex::new(None),
            checking: std::sync::atomic::AtomicBool::new(false),
            web: OnceLock::new(),
            ruled: OnceLock::new(),
            account: OnceLock::new(),
            carding: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    /// The simple agent's tools are the home line's: its note names the web ones.
    pub fn tools_of(&self, home: &Arc<HomeLine>) {
        let _ = self.web.set(Arc::downgrade(home));
    }

    /// The home line whose talk keeps the projects' rule lines.
    pub fn ruled_by(&self, home: &Arc<HomeLine>) {
        let _ = self.ruled.set(Arc::downgrade(home));
    }

    /// The home's talk, where its works stand.
    fn talk(&self) -> Option<Arc<TalkLayer>> {
        self.ruled.get().and_then(Weak::upgrade).and_then(|line| line.talk())
    }

    /// An approval of a work, decided (docs/plans/projects-board.md, §5): the home's «Никогда» wins; then the rule line
    /// of the work's project or task — on asks the person, off allows; with none stored, the home's rights. None — the
    /// person is asked.
    fn approval_for(&self, work: &str) -> Option<bool> {
        self.ruled_over(work, self.rules().and_then(|rules| rules.approval()))
    }

    /// A step of a work that sends, books, orders, pays or publishes, decided the same way from the home's right to
    /// send and buy (`OwnRules::sending`): what the task line says of such steps (`ask_first`).
    fn sending_for(&self, work: &str) -> Option<bool> {
        self.ruled_over(work, self.rules().and_then(|rules| rules.sending()))
    }

    /// The home's decision with the work's rule line over it: the home's «Никогда» wins; then the rule line.
    fn ruled_over(&self, work: &str, home: Option<bool>) -> Option<bool> {
        let ruled = self
            .talk()
            .and_then(|talk| talk.rules_of_system_task(&self.link.system(), work))
            .and_then(|(rules, _)| rules.ask_send);
        match (home, ruled) {
            (Some(false), _) => Some(false),
            (_, Some(true)) => None,
            (_, Some(false)) => Some(true),
            (home, None) => home,
        }
    }

    /// Disconnected: its going works end now.
    pub fn off(&self) {
        self.off.cancel();
    }

    /// The hub stops: the agent's runs are closed now, before the doors it works through close under it, or it would
    /// take their refusals for its answer. The works go on at the next start (`TalkLayer::close`).
    fn leave(&self) {
        self.leaving.store(true, std::sync::atomic::Ordering::Relaxed);
        self.off.cancel();
    }

    /// Its going works end now, each with `why` in «Работы»; the connection stays. How many ended.
    pub fn interrupt(&self, why: &str) -> usize {
        let mut turns = locked(&self.turns);
        let mut ended = 0;
        for turn in turns.values_mut().filter(|turn| turn.going && !turn.stop.is_cancelled()) {
            turn.stopped = Some(why.to_string());
            turn.stop.cancel();
            ended += 1;
        }
        ended
    }

    /// Whether it may read the home's chats (`agent.threads`), as its key's grants say.
    fn reads_chats(&self) -> bool {
        let takes = self.takes.load(std::sync::atomic::Ordering::Relaxed);
        grants_for(&AgentLink { takes, ..self.link.clone() }).contains(&AGENT_THREADS)
    }

    /// The built-in agent's rights, on its own connection only.
    fn rules(&self) -> Option<Arc<dyn OwnRules>> {
        self.link.own.then(|| self.own_rules.get().cloned()).flatten()
    }

    /// The messages of a work's next turn: the line for the agent, then the talk. The built-in agent's line also says
    /// what its rights do not let it do.
    fn messages(&self, work: &str) -> Vec<Value> {
        let asked = locked(&self.turns).get(work).map(|turn| turn.asked.clone()).unwrap_or_default();
        let web = self.web.get().map(|home| home.upgrade().map(|home| home.web_tools()).unwrap_or_default());
        let simple = self.link.kind == AgentKind::Simple;
        let mut answers = self.line.answers();
        if simple {
            answers
                .retain(|skill| skill.answer.as_ref().is_none_or(|answer| !NEEDS_A_COMPUTER.contains(&&*answer.kind)));
        }
        let mut note = note_for(work, &asked, now_ms(), web.as_deref(), &answers);
        if simple {
            note.push(' ');
            note.push_str(super::agent_pages::PAGES_ALONE);
        }
        note.push(' ');
        note.push_str(&ask_first(self.sending_for(work)));
        if let Some(more) = self.rules().and_then(|rules| rules.note()) {
            note.push(' ');
            note.push_str(&more);
        }
        // The home's passport (docs/plans/agent-first.md, §9): the same short picture for every agent.
        if let Some(passport) = self.line.passport() {
            note.push_str("\n\n");
            note.push_str(&passport);
        }
        if let Some(before) = &asked.before {
            note.push_str(&format!("\n\n{SAID_BEFORE}\n{before}"));
        }
        let turns = locked(&self.turns);
        let mut messages = vec![json!({ "role": "system", "content": note })];
        if let Some(turn) = turns.get(work) {
            messages.extend(turn.talk.iter().map(|(role, text)| json!({ "role": role, "content": text })));
        }
        messages
    }

    /// The agent's words as the person reads them: paths of the folders its machine shares named where the person has
    /// them (fix 17 of docs/plans/continuous-talk-b9-fixes.md). Its talk keeps its own words: those are its machine's.
    fn shown(&self, text: &str) -> String {
        match self.rules().and_then(|rules| rules.home()) {
            Some(home) => super::agent_media::person_paths(text, &home),
            None => text.to_string(),
        }
    }

    /// A step of a work: kept for `steps`, and on its line.
    fn note(&self, work: &str, line: &str) {
        let line = &self.shown(line);
        if let Some(turn) = locked(&self.turns).get_mut(work) {
            turn.lines.push(line.to_string());
        }
        self.line.step_ours(work, line);
    }

    /// A tool at work: kept for `steps` alone, as the harness labels it (a command stays in «Шаги»). The work's line
    /// says the agent's own words (`note`).
    fn note_tool(&self, work: &str, label: &str) {
        let label = &self.shown(label);
        if let Some(turn) = locked(&self.turns).get_mut(work) {
            if turn.lines.last().map(String::as_str) != Some(label) {
                turn.lines.push(label.to_string());
            }
        }
    }

    /// A tool its run used, for the log. The simple agent has DuoWave's own tools alone: they are written down where
    /// they are called.
    fn used(&self, work: &str, used: Option<ToolUse>) {
        let Some(mut used) = used.filter(|_| self.link.kind != AgentKind::Simple) else { return };
        for words in [&mut used.path, &mut used.command, &mut used.title].into_iter().flatten() {
            *words = self.shown(words);
        }
        self.line.emit(SystemEvent::Used { work: work.to_string(), used, refused: false, line: None });
    }

    /// What the run does now, on its task's line.
    fn does(&self, work: &str, doing: Doing) {
        self.line.does(work, doing);
    }

    /// The person's words that wait for a going work, taken by its agent's step now (М3 of
    /// docs/plans/continuous-talk-b9-fixes.md): framed as the agent reads them, kept in the work's talk for its next
    /// turns, and the work's notes read (`SystemEvent::Read`, once). None: nothing waits, or the work does not go.
    fn take_now(&self, work: &str) -> Option<String> {
        let added = {
            let mut turns = locked(&self.turns);
            let turn = turns.get_mut(work).filter(|turn| turn.going)?;
            let later = std::mem::take(&mut turn.later);
            let added = added_for(work, &later)?;
            turn.talk.push(("user", added.clone()));
            added
        };
        tracing::info!(target: "mcp", "agent {}: {work} takes the person's words at its step", self.link.title);
        self.line.emit(SystemEvent::Read { work: work.to_string() });
        Some(added)
    }

    /// A model call of this agent at DuoWave's door (agent_model.rs; М3 of docs/plans/continuous-talk-b9-fixes.md: a
    /// correction said right after the hand-over waited for the agent's whole run, and the plan went on without it).
    /// A step of a going task's loop — it offers tools, and its talk holds the task's note (`named_task`) — gets the
    /// person's words given at the earlier steps of this turn again, where they were, and the words that wait now
    /// after its talk, as the person's message. Any other call (a title, a summary) is no step: the words wait.
    /// True: the first call of an agent not known to think there (`AgentLink::door`, to be kept).
    pub fn at_step(&self, request: &mut LlmRequest) -> bool {
        let first = !self.steps.swap(true, std::sync::atomic::Ordering::Relaxed);
        let Some(work) = self.work_of_step(request) else { return first };
        if let Some(turn) = locked(&self.turns).get_mut(&work) {
            turn.refused = false;
            put_back(&mut turn.given, &mut request.messages);
        }
        let Some(text) = self.take_now(&work) else { return first };
        let after = request.messages.last().map(known_by);
        request.messages.push(LlmMessage::User(text.clone()));
        if let Some(turn) = locked(&self.turns).get_mut(&work) {
            turn.given.push(Given { text, after });
        }
        first
    }

    /// The going task whose step this model call is: it offers tools, and its talk holds the task's note
    /// (`named_task`). None: any other call, or a talk that names two tasks.
    pub fn work_of_step(&self, request: &LlmRequest) -> Option<String> {
        if request.tools.is_empty() {
            return None;
        }
        let named = |work: &str| {
            let words = named_task(work);
            request.system.contains(&words)
                || request.messages.iter().any(|message| message.user_text().is_some_and(|text| text.contains(&words)))
        };
        let turns = locked(&self.turns);
        let mut going = turns.iter().filter(|(work, turn)| turn.going && named(work)).map(|(work, _)| work);
        match (going.next(), going.next()) {
            (Some(one), None) => Some(one.clone()),
            _ => None,
        }
    }

    /// The home's account at DuoWave refused a step of a task: its run cannot go on, and the task is held once the
    /// agent's turn is over (`held`).
    pub fn refused_at_step(&self, work: &str) {
        if let Some(turn) = locked(&self.turns).get_mut(work) {
            turn.refused = true;
        }
    }

    /// A turn whose last step the account at DuoWave refused: the task does not end. It asks the person what to do
    /// (`SystemEvent::Limit` with the account's use) and stays here until the account lets it go on: tokens came, the
    /// person's own key takes over, or the budget is full again.
    async fn held(&self, work: &str, stop: &CancellationToken, at_once: &mut u32) -> Held {
        let refused = locked(&self.turns).get_mut(work).is_some_and(|turn| std::mem::take(&mut turn.refused));
        let Some(board) = self.account.get().and_then(|cell| cell.get()).filter(|_| refused) else { return Held::Not };
        let mut changes = board.changes();
        let now = chrono::Utc::now();
        if board.lets(Use::Agent, now) {
            // The tokens came while the agent was ending its turn. A refusal the account knows nothing of is no
            // reason to ask the same again and again.
            *at_once += 1;
            return if *at_once <= AT_ONCE_MAX { Held::GoesOn } else { Held::Not };
        }
        let Some(hold) = board.closed(Use::Agent, now).filter(|hold| hold.why != HoldWhy::Revoked) else {
            return Held::Not;
        };
        let until = hold.until.and_then(|until| u64::try_from(until.timestamp_millis()).ok());
        tracing::info!(target: "mcp", "agent {}: work {work} waits for DuoWave's budget", self.link.title);
        self.line.emit(SystemEvent::Limit { work: work.to_string(), until, account: Some(Use::Agent) });
        loop {
            tokio::select! {
                () = stop.cancelled() => return Held::Stopped,
                changed = changes.changed() => if changed.is_err() {
                    return Held::Not;
                },
                // A date that came changes nothing on the board by itself.
                () = tokio::time::sleep(LOOK_AGAIN) => {}
            }
            if board.lets(Use::Agent, chrono::Utc::now()) {
                break;
            }
        }
        *at_once = 0;
        tracing::info!(target: "mcp", "agent {}: work {work} goes on", self.link.title);
        self.line.emit(SystemEvent::State { work: work.to_string(), state: SystemState::Working, line: None });
        Held::GoesOn
    }

    /// Why a stopped work ended, as its turn's end.
    fn cut_short(&self, work: &str) -> Unanswered {
        Unanswered {
            state: if self.leaving.load(std::sync::atomic::Ordering::Relaxed) {
                SystemState::Interrupted
            } else {
                SystemState::Stopped
            },
            why: locked(&self.turns)
                .get(work)
                .and_then(|turn| turn.stopped.clone())
                .or_else(|| self.off.is_cancelled().then(|| crate::tr!(works::agent_was_disconnected))),
            text: String::new(),
        }
    }

    /// An approval answered with nobody asked: by the rights, or by the person's yes given after its wait. An answer
    /// the agent did not take is the turn's end: the run would wait for an answer that never comes, and the person
    /// would see nothing (the hand check of 05.12).
    async fn answer_now(&self, work: &str, approval: &Approval, allowed: bool, what: &str) -> Result<(), Unanswered> {
        let Err(not) = self.send_approval(approval, allowed).await else { return Ok(()) };
        self.not_answered(work, &not);
        Err(Unanswered::failed(crate::tr!(works::agent_asked_to, what = what, why = not.why), String::new()))
    }

    /// An approval's answer did not reach the agent: written down.
    fn not_answered(&self, work: &str, not: &NotTaken) {
        let title = &self.link.title;
        tracing::warn!(target: "mcp", "agent {title}: work {work}: the approval was not answered: {}", not.why);
    }

    /// Hermes asks to allow a command that the built-in agent's rights decide (docs/plans/one-interface.md, stage 10):
    /// answered at once, and the work's line says so.
    async fn answer_by_rights(
        &self,
        work: &str,
        approval: &Approval,
        allowed: bool,
        what: &str,
    ) -> Result<(), Unanswered> {
        self.answer_now(work, approval, allowed, what).await?;
        // The agent's own words for the call are outside text: in the work's language through layer 6's gate (fix 5
        // of docs/plans/continuous-talk-b9-fixes.md), the line without them when they cannot be said in it.
        let line = match (allowed, self.in_work_language(work, what).await) {
            (true, Some(what)) => crate::tr!(works::allowed_without_asking, what = what),
            (false, Some(what)) => crate::tr!(works::not_allowed_by, what = what),
            (true, None) => crate::tr!(works::allowed_without_asking_plain),
            (false, None) => crate::tr!(works::not_allowed_by_plain),
        };
        self.note(work, &line);
        Ok(())
    }

    /// Words of the agent's own for a work's line, in the work's language (`TalkLayer::system_words`); as they came
    /// with no talk.
    async fn in_work_language(&self, work: &str, text: &str) -> Option<String> {
        match self.talk() {
            Some(talk) => talk.system_words(&self.link.system(), work, text).await,
            None => Some(text.to_string()),
        }
    }

    /// An approval's answer to Hermes: allowed — a person's yes or the rights' — the narrowest way its choices offer
    /// («once» first), else denied.
    async fn send_approval(&self, approval: &Approval, allowed: bool) -> Result<(), NotTaken> {
        let choice = if allowed {
            ["once", "session", "always"]
                .into_iter()
                .find(|choice| approval.choices.iter().any(|given| given == choice))
                .unwrap_or("once")
        } else {
            "deny"
        };
        match self.post_approval(approval, choice, approval.generation).await {
            Ok(()) => Ok(()),
            // Hermes with its session authority wants the run's execution generation: asked of the run, then once
            // more.
            Err(not) if !not.over && matches!(not.status, Some(400 | 409)) && approval.generation.is_none() => {
                match self.generation_of(&approval.run).await {
                    Some(generation) => self.post_approval(approval, choice, Some(generation)).await,
                    None => Err(not),
                }
            }
            Err(not) => Err(not),
        }
    }

    /// One answer to the run's approval: the status and the agent's words when it did not take it.
    async fn post_approval(&self, approval: &Approval, choice: &str, generation: Option<i64>) -> Result<(), NotTaken> {
        let mut body = json!({ "choice": choice });
        if let Some(request) = &approval.request {
            body["request_id"] = json!(request);
        }
        if let Some(generation) = generation {
            body["execution_generation"] = json!(generation);
        }
        let sent = self
            .client
            .post(format!("{}/v1/runs/{}/approval", self.link.address, approval.run))
            .bearer_auth(&self.key)
            .timeout(CHECK_TIME)
            .json(&body)
            .send()
            .await;
        match sent {
            Ok(answered) if answered.status().is_success() => Ok(()),
            Ok(answered) => {
                let status = answered.status();
                let words = answered.text().await.unwrap_or_default();
                let over = is_over(&words);
                let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
                let why = format!("the agent took no answer: {status} {words}").trim().to_string();
                Err(NotTaken { status: Some(status.as_u16()), why, over })
            }
            Err(error) => Err(NotTaken { status: None, why: crate::utils::http::why_failed(&error), over: false }),
        }
    }

    /// The run's execution generation, as the agent tells it (`GET /v1/runs/<run>`).
    async fn generation_of(&self, run: &str) -> Option<i64> {
        let answered = self
            .client
            .get(format!("{}/v1/runs/{run}", self.link.address))
            .bearer_auth(&self.key)
            .timeout(CHECK_TIME)
            .send()
            .await
            .ok()
            .filter(|answered| answered.status().is_success())?;
        let value: Value = answered.json().await.ok()?;
        value.get("execution_generation").and_then(Value::as_i64)
    }

    /// The person said yes to this very command after its wait (docs/plans/projects-board.md, §4): taken once.
    fn let_through(&self, work: &str, wanted: &Wanted) -> bool {
        self.talk().is_some_and(|talk| talk.let_through(&self.link.system(), work, wanted.step()).is_some())
    }

    /// Hermes asks to allow a command in its own machine: the work's question, a dangerous one.
    fn ask_approval(&self, work: &str, approval: Approval, wanted: &Wanted) {
        let id = format!("ap-{}", approval.request.clone().unwrap_or_else(|| approval.run.clone()));
        locked(&self.approvals)
            .insert(id.clone(), Pending { work: work.to_string(), approval, wanted: wanted.clone(), passed: false });
        // The sheet before the command (docs/plans/landing-chat-tasks.md §5). Asked with no command, its reason stands in
        // the command's place.
        let what = wanted.line();
        let (command, why) = match wanted.command.clone() {
            Some(command) => (command, wanted.why.clone()),
            None => (what.clone(), None),
        };
        let hub = super::sheet::Hub::command(self.line.who(), Some(self.link.title.clone()), command, why);
        let sheet = Some(super::sheet::build(None, hub));
        let wait = self.waits.approval;
        let question = Question {
            id: id.clone(),
            text: what,
            expects: Expects::YesNo,
            dangerous: true,
            danger: Some(crate::core::danger::Danger::Command),
            sheet,
            own: false,
            wait_ms: Some(wait.as_millis() as u64),
            step: Some(wanted.step().to_string()),
            aloud_after_ms: None,
            home: false,
            about: None,
        };
        self.line.emit(SystemEvent::Asks { work: work.to_string(), question });
        let (me, work) = (self.me.clone(), work.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(me) = me.upgrade() {
                me.unanswered(&work, &id).await;
            }
        });
    }

    /// An approval got no answer in the person's time: the question is kept and the work pauses, which closes the run
    /// before the agent goes on without the step (docs/plans/projects-board.md, §4, «The wait»). One the agent waits
    /// for no more, or of a work that cannot pause, ends with no answer, and the agent hears a no.
    async fn unanswered(&self, work: &str, question: &str) {
        // Taken first: an answer given from now on is the kept question's.
        let Some(pending) = locked(&self.approvals).remove(question) else { return };
        let held = || self.talk().is_some_and(|talk| talk.hold_unanswered(&self.link.system(), work));
        if !pending.passed && held() {
            return;
        }
        if let Err(not) = self.send_approval(&pending.approval, false).await {
            tracing::info!(target: "mcp", "agent {}: work {work}: {}", self.link.title, not.why);
        }
        self.line.settle_ask(work, question, crate::talk::sheet::Word::None, None);
    }

    /// The agent wrote on: what it asked before this waits for no answer.
    fn wrote_on(&self, work: &str) {
        for pending in locked(&self.approvals).values_mut().filter(|pending| pending.work == work) {
            pending.passed = true;
        }
    }

    /// A run ended: nobody takes an answer to what it asked.
    fn asks_no_more(&self, work: &str) {
        let mut gone = Vec::new();
        locked(&self.approvals).retain(|question, pending| {
            let of_this = pending.work == work;
            if of_this {
                gone.push(question.clone());
            }
            !of_this
        });
        for question in gone {
            self.line.settle_ask(work, &question, crate::talk::sheet::Word::None, None);
        }
    }

    /// A work's turns until its answer: words told on the way that no step of the agent took make one more.
    async fn run(self: Arc<LinkedAgent>, work: String) {
        let Some(stop) = locked(&self.turns).get(&work).map(|turn| turn.stop.clone()) else { return };
        let mut at_once = 0;
        loop {
            // A new turn carries the words given at the steps of the last one in its talk.
            if let Some(turn) = locked(&self.turns).get_mut(&work) {
                turn.given.clear();
            }
            let messages = self.messages(&work);
            let answered = tokio::select! {
                () = stop.cancelled() => Err(self.cut_short(&work)),
                answered = tokio::time::timeout(ALL_TIME, self.turn(&work, messages)) => answered.unwrap_or_else(|_| {
                    Err(Unanswered::failed(crate::tr!(works::agent_took_more), String::new()))
                }),
            };
            self.asks_no_more(&work);
            let held = match stop.is_cancelled() {
                true => Held::Not,
                false => self.held(&work, &stop, &mut at_once).await,
            };
            if held == Held::Stopped {
                return self.end(&work, Err(self.cut_short(&work)));
            }
            if held == Held::GoesOn {
                let said = match &answered {
                    Ok(answer) => answer.text.clone(),
                    Err(unanswered) => unanswered.text.clone(),
                };
                let mut turns = locked(&self.turns);
                let Some(turn) = turns.get_mut(&work) else { return };
                // What it said so far stays in its talk, then the word to go on, with what the person added meanwhile.
                if !said.trim().is_empty() {
                    turn.talk.push(("assistant", said));
                }
                let later = std::mem::take(&mut turn.later);
                let more = added_for(&work, &later).map(|added| format!("\n\n{added}")).unwrap_or_default();
                turn.talk.push(("user", format!("{HELD_GO_ON}{more}")));
                continue;
            }
            let answer = match answered {
                Ok(answer) => answer,
                Err(unanswered) => return self.end(&work, Err(unanswered)),
            };
            let later = {
                let mut turns = locked(&self.turns);
                let Some(turn) = turns.get_mut(&work) else { return };
                turn.talk.push(("assistant", answer.text.clone()));
                let later = std::mem::take(&mut turn.later);
                if let Some(added) = added_for(&work, &later) {
                    turn.talk.push(("user", added));
                }
                later
            };
            if later.is_empty() {
                let text = answer.text.clone();
                self.end(&work, Ok(answer));
                return self.card_after(&work, &text).await;
            }
            // Read as its next message: the work's next plan places them (layer 3 of
            // docs/plans/continuous-talk-b9-fixes.md).
            self.line.emit(SystemEvent::Read { work: work.clone() });
            if let Some(step) = last_sentence(&answer.text) {
                self.note(&work, &step);
            }
        }
    }

    /// The card of an answer that came as a list, a table or numbers with none (docs/plans/chat-flow.md, section 2):
    /// the words are with the person already, and the card is asked for once. Nothing comes: the words stay.
    async fn card_after(&self, work: &str, text: &str) {
        use std::sync::atomic::Ordering;
        let Some(form) = card_check::form(text) else { return };
        let Some(home) = self.ruled.get().and_then(Weak::upgrade) else { return };
        let Some(talk) = home.talk().filter(|talk| talk.cards_on()) else { return };
        let Some(asked) = locked(&self.turns).get(work).map(|turn| turn.asked.clone()) else { return };
        if !looked_at_in_chat(&asked) {
            return;
        }
        let Some(record) = talk.system_work(&format!("{}/{work}", self.line.id())) else { return };
        // An answer to marks goes by their numbers: that list is no card.
        let marked = !crate::talk::marks::sets_of(&record).is_empty();
        if record.card.is_some() || !record.made.is_empty() || marked {
            return;
        }
        self.carding.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let has_tools = self.link.kind == AgentKind::Simple || self.link.own || self.line.has_come();
        let came = if has_tools {
            self.ask_for_card(work).await
        } else {
            self.lay_card(&home, &talk, work, &record.brief, text).await
        };
        self.carding.fetch_sub(1, Ordering::Relaxed);
        card_check::note(
            &talk,
            &card_check::Checked {
                form,
                by: &format!("agent:{}", self.line.id()),
                model: Some(&self.link.model),
                words: &record.brief,
                work: Some(&record.id),
                course: record.course.as_deref(),
                device: record.device(),
                came,
                ms: started.elapsed().as_millis() as u64,
            },
        );
    }

    /// The agent asked once more, in the same talk: nothing of its reply is shown or kept, only its card is taken.
    async fn ask_for_card(&self, work: &str) -> Came {
        let mut messages = self.messages(work);
        messages.push(json!({ "role": "user", "content": card_wanted(work) }));
        let here = self.line.wait_for_card(work, CARD_TIME);
        let asked = tokio::select! {
            () = self.off.cancelled() => Err("gone"),
            // The card stands: what the agent would say after it is read by nobody.
            () = here.notified() => Ok(()),
            asked = tokio::time::timeout(CARD_TIME, self.quiet(messages)) => asked.unwrap_or(Err("slow")),
        };
        if self.line.waits_no_more(work) {
            return Came::Shown;
        }
        Came::Left(asked.err().unwrap_or("declined"))
    }

    /// A turn nobody sees: read to its end, and cut at the first thing it asks leave for.
    async fn quiet(&self, messages: Vec<Value>) -> Result<(), &'static str> {
        let body = json!({ "model": self.link.model, "stream": true, "messages": messages });
        let address = format!("{}/v1/chat/completions", self.link.address);
        let sent = self.client.post(address).bearer_auth(&self.key).json(&body).send().await.map_err(|_| "gone")?;
        if !sent.status().is_success() {
            return Err("failed");
        }
        let (mut stream, mut reader, mut read) = (sent.bytes_stream(), Sse::default(), 0);
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| "gone")?;
            read += chunk.len();
            for (event, data) in reader.feed(&chunk) {
                if data.trim() == "[DONE]" {
                    return Ok(());
                }
                let Ok(value) = serde_json::from_str::<Value>(&data) else { continue };
                if approval_of(event.as_deref(), &value).is_some() {
                    return Err("asked leave");
                }
            }
            if read > TEXT_MAX {
                return Err("failed");
            }
        }
        Ok(())
    }

    /// The answer's own words laid out by the fast model, for an agent that has none of DuoWave's tools.
    async fn lay_card(&self, home: &HomeLine, talk: &TalkLayer, work: &str, phrase: &str, text: &str) -> Came {
        let Some(cards) = talk.cards() else { return Came::Left("off") };
        let answer = card_check::Answer { phrase, text, heard: "" };
        let laid = tokio::select! {
            () = self.off.cancelled() => Err("gone"),
            laid = cards.lay_out(&answer, &self.off) => laid,
        };
        match laid {
            Ok(card) => match home.show_laid(&self.line, work, &card).await {
                Ok(()) => Came::Made,
                Err(why) => {
                    tracing::info!(target: "mcp", "work {work}: the card laid out for it does not stand: {why}");
                    Came::Left("failed")
                }
            },
            Err(why) => Came::Left(why),
        }
    }

    /// Whether the agent answered at its door, as last seen.
    fn saw(&self, here: bool) {
        *locked(&self.seen) = Some((Instant::now(), here));
    }

    /// The last check forgotten: the next `present` asks the door again (its machine has just come up).
    fn look_again(&self) {
        *locked(&self.seen) = None;
    }

    /// The agent's door checked again in the background, when the last check is old and none runs.
    fn check_again(&self) {
        let fresh = locked(&self.seen).is_some_and(|(at, _)| at.elapsed() < PRESENT_FOR);
        if fresh || self.checking.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let (Some(me), Ok(runtime)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            self.checking.store(false, std::sync::atomic::Ordering::SeqCst);
            return;
        };
        runtime.spawn(async move {
            let here = check(&me.client, &me.link.address, &me.key).await;
            if let Err(why) = &here {
                tracing::info!(target: "mcp", "agent {} is not there: {why}", me.link.title);
            }
            me.saw(here.is_ok());
            me.checking.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// One turn: the agent's answer, read from its stream; why not, in words.
    async fn turn(&self, work: &str, messages: Vec<Value>) -> Result<Answered, Unanswered> {
        let body = json!({ "model": self.link.model, "stream": true, "messages": messages });
        let sent = self
            .client
            .post(format!("{}/v1/chat/completions", self.link.address))
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await
            .map_err(|error| {
                tracing::info!(target: "mcp", "agent {}: {}", self.link.title, crate::utils::http::why_failed(&error));
                self.saw(false);
                Unanswered::failed(crate::tr!(works::agent_does_not), String::new())
            })?;
        let status = sent.status();
        if !status.is_success() {
            let why = match status.as_u16() {
                401 | 403 => crate::tr!(works::agent_did_not),
                404 => crate::tr!(works::agent_s_door),
                code => {
                    let body = sent.text().await.unwrap_or_default();
                    let said = serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|value| error_of(&value))
                        .unwrap_or_else(|| cut(body.trim(), 200));
                    crate::tr!(works::agent_answered_with, code = code, said = said)
                }
            };
            return Err(Unanswered::failed(why, String::new()));
        }
        let streamed = sent
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .is_some_and(|kind| kind.contains("text/event-stream"));
        if !streamed {
            let value: Value = sent
                .json()
                .await
                .map_err(|_| Unanswered::failed(crate::tr!(works::agent_did_not_answer), String::new()))?;
            let text = value.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or_default();
            return answer_of(cut(text, TEXT_MAX), 0);
        }
        let mut stream = sent.bytes_stream();
        let (mut reader, mut text) = (Sse::default(), String::new());
        // The newest line is a whole sentence of the text; a tool at work goes into the steps. What comes after the
        // tools' last work is the answer itself: the summary is taken from there.
        let (mut said_at, mut said) = (Instant::now(), None::<String>);
        let mut answer_from = 0;
        // Its first line is «Думаю» only for an agent known to tell of its tools: another may be silent to its end.
        if matches!(self.link.kind, AgentKind::Hermes | AgentKind::Simple) {
            self.does(work, Doing::of(DoingKind::Think));
        }
        let mut writes = false;
        loop {
            let next = match self.waits.silence {
                Some(silence) => match tokio::time::timeout(silence, stream.next()).await {
                    Ok(next) => next,
                    Err(_) => return Err(Unanswered::failed(crate::tr!(works::agent_has_been), text)),
                },
                None => stream.next().await,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|_| Unanswered::failed(crate::tr!(works::connection_to_agent), text.clone()))?;
            for (event, data) in reader.feed(&chunk) {
                if data.trim() == "[DONE]" {
                    return answer_of(text, answer_from);
                }
                let Ok(value) = serde_json::from_str::<Value>(&data) else { continue };
                if let Some((approval, wanted)) = approval_of(event.as_deref(), &value) {
                    let what = wanted.line();
                    let answered = match self.approval_for(work) {
                        Some(allowed) => {
                            if !allowed {
                                self.line.emit(wanted.refused(work));
                            }
                            self.answer_by_rights(work, &approval, allowed, &what).await
                        }
                        None if self.let_through(work, &wanted) => self.answer_now(work, &approval, true, &what).await,
                        None => {
                            self.ask_approval(work, approval, &wanted);
                            Ok(())
                        }
                    };
                    if let Err(unanswered) = answered {
                        return Err(Unanswered { text, ..unanswered });
                    }
                } else if is_tool(event.as_deref(), &value) {
                    (answer_from, writes) = (text.len(), false);
                    let used = used_of(event.as_deref(), &value);
                    if let Some(label) = tool_of(event.as_deref(), &value) {
                        self.note_tool(work, &label);
                        // The simple agent's other tools are DuoWave's: the line says what they do as they are called.
                        let known = used
                            .as_ref()
                            .map(doing_of)
                            .filter(|doing| self.link.kind != AgentKind::Simple || doing.kind != DoingKind::Other);
                        if let Some(doing) = known {
                            self.does(work, doing);
                        }
                    } else {
                        self.does(work, Doing::of(DoingKind::Think));
                    }
                    self.used(work, used);
                } else {
                    let before = text.len();
                    read_piece(&value, &mut text)?;
                    if text.len() > before {
                        self.wrote_on(work);
                    }
                    if !writes && text.len() >= answer_from + ANSWER_BEGINS {
                        writes = true;
                        self.does(work, Doing::of(DoingKind::Write));
                    }
                }
            }
            if text.len() > TEXT_MAX || reader.buffer.len() > TEXT_MAX {
                let why = Some(crate::tr!(works::agent_s_answer));
                return Err(Unanswered { state: SystemState::Unfinished, why, text: cut(&text, TEXT_MAX / 4) });
            }
            if said_at.elapsed() >= STEP_EVERY {
                if let Some(step) = newest(&text).filter(|step| said.as_ref() != Some(step)) {
                    self.note(work, &step);
                    said = Some(step);
                }
                said_at = Instant::now();
            }
        }
        // The stream closed with no «[DONE]»: what came is the answer.
        if let Some((_, data)) = reader.rest().filter(|(_, data)| data.trim() != "[DONE]") {
            if let Ok(value) = serde_json::from_str::<Value>(&data) {
                read_piece(&value, &mut text)?;
            }
        }
        answer_of(text, answer_from)
    }

    /// A work ends: kept for its result and a follow-up, told to the line, and written to the phone.
    fn end(&self, work: &str, answered: Result<Answered, Unanswered>) {
        let shown = |text: Option<String>| text.map(|text| self.shown(&text));
        let how_far = self.line.take_how_far(work);
        let (state, outcome) = match answered {
            Ok(answer) => {
                let (summary, more) = (shown(answer.summary), shown(Some(answer.text)));
                (SystemState::Ready, Outcome { how_far, summary, more, ..Outcome::default() })
            }
            Err(unanswered) => {
                let more = shown(Some(unanswered.text).filter(|text| !text.trim().is_empty()));
                (unanswered.state, Outcome { summary: unanswered.why, more, ..Outcome::default() })
            }
        };
        let title = {
            let mut turns = locked(&self.turns);
            let title = turns.get_mut(work).map(|turn| {
                turn.going = false;
                turn.state = state;
                turn.outcome = Some(outcome.clone());
                turn.title.clone()
            });
            let mut ended = locked(&self.ended);
            ended.push_back(work.to_string());
            while ended.len() > ENDED_KEPT {
                if let Some(old) = ended.pop_front() {
                    turns.remove(&old);
                }
            }
            title.unwrap_or_default()
        };
        let why = outcome.summary.clone().unwrap_or_default();
        self.line.end_ours(work, state, outcome);
        let fell_short = matches!(how_far, Some(HowFar::Part | HowFar::Not));
        let words = match state {
            SystemState::Ready if !fell_short => {
                crate::tr!(works::agent_finished_title, agent = &self.link.title, title = &title)
            }
            // A stop the person asked for is no news for the phone, nor is the hub's own.
            SystemState::Stopped | SystemState::Interrupted => return,
            _ => {
                crate::tr!(works::agent_did_not_finish, agent = &self.link.title, title = &title, why = &why)
            }
        };
        let phone = self.phone.clone();
        tokio::spawn(async move {
            if let Err(why) = phone(words).await {
                tracing::info!(target: "mcp", "an agent's end was not written to the phone: {why}");
            }
        });
    }
}

/// The error's words in an answer: `{"error": {"message": …}}` or `{"error": "…"}`.
fn error_of(value: &Value) -> Option<String> {
    let error = value.get("error")?;
    let said = error.get("message").and_then(Value::as_str).or_else(|| error.as_str())?;
    tracing::info!(target: "mcp", "an agent's turn ended with an error: {}", cut(said.trim(), 2000));
    Some(cut(&innermost(said), 200))
}

/// The words of an error wrapped in others' errors («HTTP 400: {"error":{"message":"HTTP 400: {…The model refused…}"}}»):
/// the innermost message, without the request's id — the person reads one line, the console keeps it whole (the hand
/// check of 09.12, finding 23).
fn innermost(said: &str) -> String {
    let mut text = said.trim().to_string();
    for _ in 0..4 {
        let unescaped = text.replace("\\\"", "\"");
        let found = [("\"message\":\"", '"'), ("\"message\": \"", '"'), ("'message': '", '\''), ("'message': \"", '"')]
            .iter()
            .filter_map(|(mark, quote)| unescaped.rfind(mark).map(|at| (at + mark.len(), *quote)))
            .max_by_key(|(at, _)| *at);
        let Some((at, quote)) = found else { break };
        let rest = &unescaped[at..];
        let inner = rest[..rest.find(quote).unwrap_or(rest.len())].trim();
        if inner.is_empty() || inner == text {
            break;
        }
        text = inner.to_string();
    }
    if let Some(at) = text.find("(request_id") {
        text.truncate(at);
    }
    let mut text = text.trim();
    // «HTTP 400: …» in front, once or more.
    while let Some(rest) = text.strip_prefix("HTTP ") {
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        text = rest.strip_prefix(':').unwrap_or(rest).trim_start();
    }
    text.to_string()
}

/// One event of the stream: its piece of text added; an error in it ends the turn.
fn read_piece(value: &Value, text: &mut String) -> Result<(), Unanswered> {
    if let Some(said) = error_of(value) {
        return Err(Unanswered::failed(crate::tr!(works::agent_reported_error, said = said), text.clone()));
    }
    if let Some(piece) = value.pointer("/choices/0/delta/content").and_then(Value::as_str) {
        text.push_str(piece);
    }
    Ok(())
}

/// The answer of a turn: none is a failure in words. What is said aloud comes from what the agent wrote after its
/// tools' last work (`from`): an agent writes as it goes («Смотрю цены…»), and the result is at the end.
fn answer_of(text: String, from: usize) -> Result<Answered, Unanswered> {
    let whole = text.trim();
    if whole.is_empty() {
        return Err(Unanswered::failed(crate::tr!(works::agent_answered_nothing), String::new()));
    }
    let summary = text.get(from..).and_then(summary_of).or_else(|| summary_of(whole));
    Ok(Answered { text: whole.to_string(), summary })
}

#[async_trait]
impl WorkSystem for LinkedAgent {
    fn id(&self) -> String {
        self.link.system()
    }

    fn about(&self) -> About {
        About {
            id: self.link.system(),
            title: self.link.title.clone(),
            names: self.link.names.clone(),
            to: (self.link.own || self.link.kind == AgentKind::Simple).then(|| crate::tr!(works::agent_2)),
            plug: "agent-link".into(),
            protocol: Some("OpenAI chat".into()),
            version: None,
            cloud: false,
        }
    }

    async fn ready(&self) -> SystemReady {
        SystemReady::yes()
    }

    /// As the last check of its door saw it, kept for a minute (`PRESENT_FOR`); not checked yet — there, while the
    /// first check runs. The simple agent is the hub itself, so it is there whenever it is on: its door, asked a moment
    /// before the hub opened it, was «not there» for the first minute of every start (26.12: «Не получилось: no agent»).
    fn present(&self) -> bool {
        if self.link.kind == AgentKind::Simple {
            return true;
        }
        self.check_again();
        locked(&self.seen).is_none_or(|(_, here)| here)
    }

    fn can(&self) -> Can {
        Can {
            start: true,
            list: true,
            steps: true,
            tell_after: true,
            stop: true,
            questions: true,
            result: true,
            anywhere: true,
            // DuoWave's own agent builds at the Workshop's bench, through its door.
            build: self.link.own,
            hub: self.link.kind == AgentKind::Simple,
            takes: self.takes.load(std::sync::atomic::Ordering::Relaxed),
            // Its run is cut and goes on as a new turn of its talk (layer 1 of Б9's fixes).
            hold: crate::talk::system::Hold::Cut,
            ..Can::default()
        }
    }

    /// A task: a work `dw-<id>`, its turn read in the background.
    async fn start(&self, start: Start) -> Result<Seen, Refusal> {
        let mut asked = Asked::of_on(&start, self.link.own, self.rules().and_then(|rules| rules.home()));
        if !self.reads_chats() {
            asked.before = None;
            asked.project.iter_mut().for_each(|project| project.made.clear());
        }
        let task = start.task.trim().to_string();
        if task.is_empty() {
            return Err(Refusal::because("no task"));
        }
        // Its door asked now unless it answered a moment ago: a box switched off or gone since the last check is seen
        // here, before the task is taken (the hand check of 09.12, finding 15), and the task goes to the next agent.
        let recent = locked(&self.seen).is_some_and(|(at, here)| here && at.elapsed() < CHECKED_NOW);
        if !recent {
            let here = check(&self.client, &self.link.address, &self.key).await;
            self.saw(here.is_ok());
        }
        if !self.present() {
            return Err(Refusal::away(crate::tr!(works::title_does_not, title = self.link.title)));
        }
        // The built-in agent sees the chat's files at its machine's places (its rules know them).
        let task = match self.rules() {
            Some(rules) => rules.task(&task),
            None => task,
        };
        let me = self.me.upgrade().ok_or_else(|| Refusal::because("the agent is gone"))?;
        let id = format!("{OURS}{}", &crate::utils::ids::uuid().replace('-', "")[..8]);
        let title = start.title.filter(|title| !title.trim().is_empty()).unwrap_or_else(|| cut(&task, 60));
        let held: Option<Vec<(&'static str, String)>> = start.after.as_deref().and_then(|after| {
            locked(&self.turns).get(after).map(|turn| turn.talk.clone()).or_else(|| {
                // The hub stopped since: the simple agent's run kept the talk and the steps (migration 0028).
                let kept = crate::agents::runs::get()?.talk_to_go_on(after)?;
                tracing::info!(target: "agents", "{}: goes on with {after} from its kept run", self.link.title);
                Some(
                    kept.into_iter()
                        .map(|(role, text)| (if role == "assistant" { "assistant" } else { "user" }, text))
                        .collect(),
                )
            })
        });
        // Its own talk of the task's last run and what came since; holding none (the hub stopped, another agent began
        // it), the task's talk as the home keeps it (docs/plans/task-threads.md, section 4).
        let memory = start.memory;
        let mut talk = match held {
            Some(mut talk) => {
                talk.extend(memory.since.map(|since| ("user", since)));
                talk
            }
            None => {
                asked.after = None;
                memory.talk.map(|talk| ("user", talk)).into_iter().collect()
            }
        };
        talk.push(("user", task));
        let turn = Turn {
            title: title.clone(),
            talk,
            lines: Vec::new(),
            going: true,
            state: SystemState::Working,
            outcome: None,
            later: Vec::new(),
            given: Vec::new(),
            stop: self.off.child_token(),
            stopped: None,
            asked,
            refused: false,
        };
        locked(&self.turns).insert(id.clone(), turn);
        let seen = Seen {
            id: id.clone(),
            title,
            place: None,
            state: SystemState::Working,
            line: None,
            at: Some(now_ms()),
            outside: false,
        };
        self.line.begin_ours(seen.clone());
        tokio::spawn(me.run(id));
        Ok(seen)
    }

    async fn list(&self) -> Vec<Seen> {
        self.line.list().await
    }

    async fn status(&self, work: &str) -> Option<Status> {
        if let Some(status) = self.line.status(work).await {
            return Some(status);
        }
        let turns = locked(&self.turns);
        let turn = turns.get(work)?;
        let line = turn.outcome.as_ref().and_then(|outcome| outcome.summary.clone());
        Some(Status { state: turn.state, line, at: None })
    }

    async fn steps(&self, work: &str, after: Option<&str>) -> Steps {
        let turns = locked(&self.turns);
        let Some(turn) = turns.get(work) else { return Steps::default() };
        let from = after.and_then(|after| after.parse::<usize>().ok()).unwrap_or(0).min(turn.lines.len());
        Steps { lines: turn.lines[from..].to_vec(), after: Some(turn.lines.len().to_string()) }
    }

    /// Words on the way go to the agent's next step when it reads them there (`at_step`, `take_now`), else they wait
    /// for the end of its turn; after the end they are a new work (`Start::after`).
    async fn tell(&self, work: &str, text: &str, when: When) -> Result<(), Refusal> {
        if when == When::Now && !self.tells_now(work) {
            return Err(Refusal::cannot("tell"));
        }
        let mut turns = locked(&self.turns);
        let turn = turns.get_mut(work).ok_or_else(|| Refusal::because("no such work"))?;
        if !turn.going {
            return Err(Refusal::because("the work has ended: words after it begin a new one"));
        }
        turn.later.push(text.trim().to_string());
        Ok(())
    }

    /// A going work of an agent that reads words at its next step (`steps`).
    fn tells_now(&self, work: &str) -> bool {
        self.steps.load(std::sync::atomic::Ordering::Relaxed)
            && locked(&self.turns).get(work).is_some_and(|turn| turn.going)
    }

    async fn questions(&self, work: &str) -> Vec<Question> {
        self.line.questions(work).await
    }

    /// «Стоп»: the work's stream closes, and the agent stops its run.
    async fn stop(&self, work: &str) -> Result<(), Refusal> {
        let turns = locked(&self.turns);
        let turn = turns.get(work).filter(|turn| turn.going).ok_or_else(|| Refusal::because("no such work going"))?;
        turn.stop.cancel();
        Ok(())
    }

    /// The person's answer: to an approval of Hermes, its `approval` call; else the line's own question.
    async fn answer(&self, work: &str, question: &str, reply: Reply) -> Result<(), Refusal> {
        use crate::talk::sheet::Word;
        let pending = locked(&self.approvals).remove(question);
        let Some(Pending { approval, wanted, .. }) = pending else {
            return self.line.answer(work, question, reply).await;
        };
        let yes = matches!(reply, Reply::Yes);
        let sent = self.send_approval(&approval, yes).await;
        let word = match (&sent, yes) {
            // It denied by itself a moment before and goes on: the same as a no, and a yes allowed nothing.
            (Err(not), false) if not.over => Word::Declined,
            (Err(_), _) => Word::Failed,
            (Ok(()), true) => Word::Allowed,
            (Ok(()), false) => Word::Declined,
        };
        let error = sent.as_ref().err().map(|not| not.why.as_str());
        self.line.settle_ask(work, question, word, error);
        if word == Word::Declined {
            self.line.emit(wanted.refused(work));
        }
        // An answer the agent did not take: the run would wait for it to its own end, so the work ends now. One that
        // waits no more is left to go on.
        if let Some(not) = sent.as_ref().err().filter(|not| !not.over) {
            self.not_answered(work, not);
            if let Some(turn) = locked(&self.turns).get(work) {
                turn.stop.cancel();
            }
        }
        sent.map_err(|not| Refusal::because(not.why))
    }

    async fn result(&self, work: &str) -> Option<Outcome> {
        locked(&self.turns).get(work).and_then(|turn| turn.outcome.clone())
    }

    fn listen(&self, events: SystemListener) {
        self.line.listen(events);
    }
}

/// The connections: kept, bound to the home line, checked and made from the panel.
pub struct AgentLinks {
    home: Arc<HomeLine>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    client: reqwest::Client,
    /// The gateway's port, as an agent in the home reaches it: the home line's address in the snippet.
    port: u16,
    linked: Mutex<HashMap<String, Arc<LinkedAgent>>>,
    box_hosts: Mutex<Option<BoxHosts>>,
    /// The built-in agent's rights, once its service is made (crates/duowave-pc/src/own_agent).
    own_rules: OwnRulesCell,
    account: AccountCell,
}

impl AgentLinks {
    pub fn new(
        home: Arc<HomeLine>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        port: u16,
    ) -> Arc<AgentLinks> {
        // An agent's door is never a redirect: its key goes to its address only.
        let client = crate::utils::http::client_builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("the HTTP client builds");
        Arc::new(AgentLinks {
            home,
            settings,
            secrets,
            client,
            port,
            linked: Mutex::new(HashMap::new()),
            box_hosts: Mutex::new(None),
            own_rules: OwnRulesCell::default(),
            account: AccountCell::default(),
        })
    }

    /// The home's account at DuoWave: the tasks its budget stops wait for it (`LinkedAgent::held`).
    pub fn set_account(&self, board: Arc<AccountBoard>) {
        let _ = self.account.set(board);
    }

    /// The budget of the account at DuoWave refused this model call: the task whose step it was is held.
    pub fn refused_at_step(&self, key: &str, work: &str) {
        if let Some(agent) = locked(&self.linked).get(key) {
            agent.refused_at_step(work);
        }
    }

    /// The going task of the agent of this key whose step a model call is.
    pub fn work_of_step(&self, key: &str, request: &LlmRequest) -> Option<String> {
        let agent = locked(&self.linked).get(key).cloned()?;
        agent.work_of_step(request)
    }

    /// The built-in agent's rights: its own connection answers Hermes's approvals and writes its task's note by them.
    pub fn set_own_rules(&self, rules: Arc<dyn OwnRules>) {
        // Its steps and cards at the home line name its files where the person has them (fix 17).
        if let Some(home) = rules.home() {
            self.home.set_shared_home(home);
        }
        let _ = self.own_rules.set(rules);
    }

    /// Where boxes on this computer reach it (WSL, Docker on Linux): for the snippet.
    pub fn set_box_hosts(&self, hosts: BoxHosts) {
        *locked(&self.box_hosts) = Some(hosts);
    }

    /// The connections kept.
    pub fn links(&self) -> Vec<AgentLink> {
        let links: Vec<AgentLink> = self.settings.get(&AGENT_LINKS, None).unwrap_or_default();
        links.into_iter().map(AgentLink::shown).collect()
    }

    /// At the start: every connection kept is bound. One whose key is gone from the secrets is skipped.
    pub fn bind_all(&self) {
        for link in self.links() {
            match self.secrets.get(&secret_id(&link.id)) {
                Some(key) => self.bind(&link, key),
                None => tracing::warn!(target: "mcp", "agent {}: its key is not in the secrets", link.title),
            }
        }
    }

    /// An agent's system in the registry, in front of its key's line.
    fn bind(&self, link: &AgentLink, key: String) {
        let line = self.home.line_for(&link.id, &link.title);
        // The built-in agent's paths in its shared folders are taken for its cards (agent_cards.rs).
        line.set_own(link.own);
        // A sheet's head names the character for the simple agent and a box (landing-chat-tasks.md §5).
        line.set_character(link.own || link.kind == AgentKind::Simple);
        line.set_harness(link.harness());
        let agent =
            LinkedAgent::new(link.clone(), key, line, self.client.clone(), self.home.phone(), self.own_rules.clone());
        let _ = agent.account.set(self.account.clone());
        if link.kind == AgentKind::Simple {
            agent.tools_of(&self.home);
        }
        agent.ruled_by(&self.home);
        if let Some(old) = locked(&self.linked).insert(link.id.clone(), agent.clone()) {
            old.off();
        }
        self.home.front(agent);
    }

    pub fn views(&self) -> Vec<LinkView> {
        self.links()
            .iter()
            .map(|link| LinkView {
                always: self.home.always_of(&link.id),
                always_shown: self.home.always_shown_of(&link.id),
                ..LinkView::from(link)
            })
            .collect()
    }

    /// The hub stops: the agents leave first (`LinkedAgent::leave`).
    pub fn leave(&self) {
        locked(&self.linked).values().for_each(|agent| agent.leave());
    }

    /// A model call of the agent of this key at DuoWave's door: a step of its going task takes the person's words
    /// there (`LinkedAgent::at_step`, М3 of docs/plans/continuous-talk-b9-fixes.md). An agent not connected here asks
    /// as it is. An agent connected by hand is marked at its first call as one that thinks there (`AgentLink::door`),
    /// and kept: from then on, after a restart too, its receipts say its next step reads the words.
    pub fn at_step(&self, key: &str, request: &mut LlmRequest) {
        let agent = locked(&self.linked).get(key).cloned();
        if agent.is_some_and(|agent| agent.at_step(request)) {
            self.mark_door(key);
        }
    }

    /// The connection of this key thinks through DuoWave's model door (`AgentLink::door`), kept in its setting.
    fn mark_door(&self, key: &str) {
        let mut links = self.links();
        let Some(link) = links.iter_mut().find(|link| link.id == key && !link.thinks_at_door()) else { return };
        link.door = true;
        let title = link.title.clone();
        match self.settings.set(&AGENT_LINKS, &links, None) {
            Ok(_) => tracing::info!(target: "mcp", "agent {title}: thinks through DuoWave's model door"),
            Err(error) => tracing::warn!(target: "mcp", "agent {title}: its door mark is not kept: {error:?}"),
        }
    }

    /// The person's words for a going work of the agent of this key, taken at its step now: the simple agent asks
    /// for them between its rounds (agents/simple.rs). None: nothing waits.
    pub fn words_now(&self, key: &str, work: &str) -> Option<String> {
        let agent = locked(&self.linked).get(key).cloned()?;
        agent.take_now(work)
    }

    /// A connection's going works end, each with `why` (the built-in agent's machine changed); the connection stays.
    pub fn interrupt(&self, id: &str, why: &str) -> usize {
        let agent = locked(&self.linked).get(id).cloned();
        agent.map(|agent| agent.interrupt(why)).unwrap_or(0)
    }

    /// A connection's agent seen away at once, with no wait for its door's next check: its machine was switched off
    /// or changed (the hand check of 09.12, finding 15 — a task went to a box switched off seconds before).
    pub fn seen_away(&self, id: &str) {
        if let Some(agent) = locked(&self.linked).get(id).cloned() {
            agent.saw(false);
        }
    }

    /// A connection's agent looked at again on the next question: its machine has just come up.
    pub fn look_again(&self, id: &str) {
        if let Some(agent) = locked(&self.linked).get(id).cloned() {
            agent.look_again();
        }
    }

    /// Whether a connection's agent has a task going now (a restart would cut it).
    pub fn busy(&self, id: &str) -> bool {
        let agent = locked(&self.linked).get(id).cloned();
        agent.is_some_and(|agent| agent.busy())
    }

    /// The outside servers' tools as an agent reads them at its start (agent_servers.rs): another line, another list.
    pub fn servers_signature(&self) -> String {
        self.home.servers_signature()
    }

    /// A check from the panel: whether an agent answers, in words.
    pub async fn check(&self, address: &str, key: &str) -> Checked {
        let failed =
            |line: String| Checked { ok: false, line, kind: None, title: None, model: None, models: Vec::new() };
        let address = match address_of(address) {
            Ok(address) => address,
            Err(why) => return failed(why),
        };
        if key.trim().is_empty() {
            return failed(crate::tr!(works::agent_s_key));
        }
        match check(&self.client, &address, key.trim()).await {
            Ok(found) => Checked {
                ok: true,
                line: found.line(),
                kind: Some(found.kind),
                title: Some(found.kind.title()),
                model: Some(found.model.clone()).filter(|model| !model.is_empty()),
                models: found.models,
            },
            Err(why) => failed(why),
        }
    }

    /// A connection: checked first, then its key of the home line (the `agent.*` grants only), its secret and its
    /// place in the setting; one of the same address before it goes. The snippet, for an agent in the home, is in
    /// this answer only.
    pub async fn connect(
        &self,
        keys: &crate::access::ApiKeysService,
        actor: Option<Actor>,
        address: &str,
        key: &str,
        model: Option<&str>,
    ) -> Result<Connected, ApiError> {
        self.connect_as(keys, actor, address, key, model, false).await
    }

    /// The connection of DuoWave's own agent (crates/duowave-pc/src/own_agent): as `connect`, known as «Агент».
    pub async fn connect_own(
        &self,
        keys: &crate::access::ApiKeysService,
        address: &str,
        key: &str,
    ) -> Result<Connected, ApiError> {
        self.connect_as(keys, None, address, key, None, true).await
    }

    /// Whether a connection's key has every grant a new key of its kind gets (the own agent's has `agent.build`
    /// too). The built-in agent connects anew when it has not, so a grant added later (`agent.servers`) reaches it with
    /// no step of the person. Unknown — yes.
    pub fn has_all_grants(&self, keys: &crate::access::ApiKeysService, id: &str) -> bool {
        let Ok(all) = keys.list() else { return true };
        let Some(link) = self.links().into_iter().find(|link| link.id == id) else { return true };
        all.iter()
            .find(|key| key.id == id && !key.revoked)
            .is_some_and(|key| grants_for(&link).iter().all(|grant| key.grants.iter().any(|given| given == grant)))
    }

    /// Whether the key kept for a connection is this one: the built-in agent's own key, as its settings have it.
    pub fn keeps_key(&self, id: &str, key: &str) -> bool {
        self.secrets.get(&secret_id(id)).as_deref() == Some(key)
    }

    /// A kept key brought to its grants of now in place: no new connection, no restart. Whether it has them.
    pub fn refresh_grants(&self, keys: &crate::access::ApiKeysService, id: &str) -> bool {
        let Some(link) = self.links().into_iter().find(|link| link.id == id) else { return false };
        match keys.set_grants(id, &grants_for(&link)) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(target: "mcp", "agent {}: its grants stay: {}", link.title, error.message);
                false
            }
        }
    }

    /// «Брать задачи» (docs/plans/agent-first.md, §4): an agent linked by its address put in «Кто берёт задачи» or out
    /// of it. Its key's grants follow, and the change is written down (rule 4). The built-in agent and the simple
    /// agent always take tasks.
    pub fn set_takes(
        &self,
        keys: &crate::access::ApiKeysService,
        actor: Option<Actor>,
        id: &str,
        on: bool,
    ) -> Result<LinkView, ApiError> {
        let mut links = self.links();
        let Some(link) = links.iter_mut().find(|link| link.id == id) else {
            return Err(ApiError::not_found(crate::tr!(works::there_is_no)));
        };
        if link.own || link.kind == AgentKind::Simple {
            return Err(ApiError::bad_request(crate::tr!(own_agent::this_agent_always)));
        }
        let before = link.takes;
        link.takes = on;
        let link = link.clone();
        keys.set_grants(id, &grants_for(&link))?;
        if let Err(error) = self.settings.set(&AGENT_LINKS, &links, actor) {
            let undo = AgentLink { takes: before, ..link.clone() };
            let _ = keys.set_grants(id, &grants_for(&undo));
            return Err(error);
        }
        if let Some(agent) = locked(&self.linked).get(id) {
            agent.takes.store(on, std::sync::atomic::Ordering::Relaxed);
        }
        self.home.write_course(crate::course::kinds::AGENT_STATE, json!({ "agent": link.system(), "takes": on }));
        Ok(LinkView {
            always: self.home.always_of(&link.id),
            always_shown: self.home.always_shown_of(&link.id),
            ..LinkView::from(&link)
        })
    }

    /// The simple agent's connection, when it is on.
    pub fn simple(&self) -> Option<AgentLink> {
        self.links().into_iter().find(|link| link.kind == AgentKind::Simple)
    }

    /// The simple agent's connection as `on` says (docs/plans/agent-first.md, §5): made with its key of every agent
    /// grant and its door in this hub when on and missing, its address kept to this hub's port, gone when off. A key
    /// that lacks a grant added later is made again.
    pub fn ensure_simple(&self, keys: &crate::access::ApiKeysService, on: bool) -> Result<(), ApiError> {
        let address = format!("http://127.0.0.1:{}{}", self.port, crate::agents::simple::PATH);
        let kept = self.simple();
        let stale = kept.as_ref().is_some_and(|link| {
            !self.has_all_grants(keys, &link.id) || self.secrets.get(&secret_id(&link.id)).is_none()
        });
        if let Some(link) = kept.as_ref().filter(|_| !on || stale) {
            let mut links = self.links();
            links.retain(|other| other.id != link.id);
            self.settings.set(&AGENT_LINKS, &links, None)?;
            self.forget(keys, None, link);
            tracing::info!(target: "mcp", "the simple agent's connection is gone ({})", if on { "remade" } else { "off" });
        }
        if !on {
            return Ok(());
        }
        if let Some(link) = kept.filter(|_| !stale) {
            if link.address != address {
                let links: Vec<AgentLink> = self
                    .links()
                    .into_iter()
                    .map(
                        |other| {
                            if other.id == link.id {
                                AgentLink { address: address.clone(), ..other }
                            } else {
                                other
                            }
                        },
                    )
                    .collect();
                self.settings.set(&AGENT_LINKS, &links, None)?;
            }
            let link = AgentLink { address, ..link };
            if !locked(&self.linked).contains_key(&link.id) {
                if let Some(key) = self.secrets.get(&secret_id(&link.id)) {
                    self.bind(&link, key);
                }
            }
            return Ok(());
        }
        let title = crate::tr!(own_agent::simple_agent);
        let made =
            keys.create(json!({ "name": title, "grants": SIMPLE_GRANTS }).as_object().expect("an object"), None)?;
        let id = made.key.id.clone();
        self.secrets.set(&secret_id(&id), Some(&made.secret))?;
        let link = AgentLink {
            id: id.clone(),
            address,
            model: crate::agents::simple::MODEL.into(),
            kind: AgentKind::Simple,
            title,
            names: AgentKind::Simple.names(),
            created_at: now_iso(),
            own: false,
            takes: false,
            door: false,
        }
        .shown();
        let mut links = self.links();
        links.push(link.clone());
        self.settings.set(&AGENT_LINKS, &links, None)?;
        self.bind(&link, made.secret);
        tracing::info!(target: "mcp", "the simple agent is connected");
        Ok(())
    }

    /// A connection made before as DuoWave's own agent's: known as «Агент» from now on (the built-in agent's first
    /// connections were made as any agent's).
    pub fn make_own(&self, id: &str) -> Result<(), ApiError> {
        let mut links = self.links();
        let Some(link) = links.iter_mut().find(|link| link.id == id) else {
            return Err(ApiError::not_found(crate::tr!(works::there_is_no)));
        };
        if link.own {
            return Ok(());
        }
        link.own = true;
        let link = link.clone().shown();
        let links: Vec<AgentLink> =
            links.into_iter().map(|kept| if kept.id == id { link.clone() } else { kept }).collect();
        self.settings.set(&AGENT_LINKS, &links, None)?;
        match self.secrets.get(&secret_id(&link.id)) {
            Some(key) => self.bind(&link, key),
            None => tracing::warn!(target: "mcp", "agent {}: its key is not in the secrets", link.title),
        }
        Ok(())
    }

    async fn connect_as(
        &self,
        keys: &crate::access::ApiKeysService,
        actor: Option<Actor>,
        address: &str,
        key: &str,
        model: Option<&str>,
        own: bool,
    ) -> Result<Connected, ApiError> {
        let address = address_of(address).map_err(ApiError::bad_request)?;
        let key = key.trim();
        if key.is_empty() {
            return Err(ApiError::bad_request(crate::tr!(works::agent_s_key)));
        }
        let found = check(&self.client, &address, key)
            .await
            .map_err(|why| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, why))?;
        let model = model.map(str::trim).filter(|model| !model.is_empty()).map(str::to_string);
        let model = model.unwrap_or_else(|| found.model.clone());
        let title = if own { crate::tr!(works::agent) } else { found.kind.title() };
        let made = keys.create(
            json!({ "name": title, "grants": grants_of(own) }).as_object().expect("an object"),
            actor.clone(),
        )?;
        let id = made.key.id.clone();
        // A key made for a connection that was not kept is revoked again, with its secret.
        let undo = |error: ApiError| {
            if let Err(revoked) = keys.revoke(&id, actor.clone()) {
                tracing::warn!(target: "mcp", "a key of a connection not kept stays: {}", revoked.message);
            }
            let _ = self.secrets.delete(&secret_id(&id));
            error
        };
        self.secrets.set(&secret_id(&id), Some(key)).map_err(undo)?;
        let link = AgentLink {
            id: id.clone(),
            address: address.clone(),
            model,
            kind: found.kind,
            title,
            names: found.kind.names(),
            created_at: now_iso(),
            own,
            takes: false,
            door: false,
        }
        .shown();
        let mut links = self.links();
        let before: Vec<AgentLink> = links.iter().filter(|kept| kept.address == address).cloned().collect();
        links.retain(|kept| kept.address != address);
        links.push(link.clone());
        self.settings.set(&AGENT_LINKS, &links, actor.clone()).map_err(undo)?;
        for old in before {
            self.forget(keys, actor.clone(), &old);
        }
        self.bind(&link, key.to_string());
        let snippet = in_home(&address).then(|| self.snippet(&address, &made.secret));
        tracing::info!(target: "mcp", "agent {} connected at {address}", link.title);
        Ok(Connected { link: LinkView::from(&link), line: found.line(), snippet })
    }

    /// A connection ends: its key is revoked, its secret and its line are gone, its going works end.
    pub fn disconnect(
        &self,
        keys: &crate::access::ApiKeysService,
        actor: Option<Actor>,
        id: &str,
    ) -> Result<(), ApiError> {
        let mut links = self.links();
        let link = links.iter().find(|link| link.id == id).cloned();
        let link = link.ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no)))?;
        if link.kind == AgentKind::Simple {
            return Err(ApiError::bad_request(crate::tr!(own_agent::simple_agent_is)));
        }
        links.retain(|kept| kept.id != id);
        self.settings.set(&AGENT_LINKS, &links, actor.clone())?;
        self.forget(keys, actor, &link);
        tracing::info!(target: "mcp", "agent {} disconnected", link.title);
        Ok(())
    }

    /// What a connection leaves: its key, its secret, its line.
    fn forget(&self, keys: &crate::access::ApiKeysService, actor: Option<Actor>, link: &AgentLink) {
        if let Err(error) = keys.revoke(&link.id, actor) {
            tracing::info!(target: "mcp", "agent {}: its key was not revoked: {}", link.title, error.message);
        }
        if let Err(error) = self.secrets.delete(&secret_id(&link.id)) {
            tracing::warn!(target: "mcp", "agent {}: its secret stays: {}", link.title, error.message);
        }
        if let Some(agent) = locked(&self.linked).remove(&link.id) {
            agent.off();
        }
        self.home.unbind(&link.id);
    }

    /// The home line's address as the agent reaches it: this computer's loopback for an agent here, this computer's
    /// address toward the agent for one in the home network.
    fn home_url(&self, address: &str) -> String {
        let here = format!("http://127.0.0.1:{}{HOME_PATH}", self.port);
        if on_this_computer(address) {
            return here;
        }
        let Some(host) = host_of(address) else { return here };
        let Some(ip) = toward(&host) else { return here };
        match ip {
            IpAddr::V4(ip) => format!("http://{ip}:{}{HOME_PATH}", self.port),
            IpAddr::V6(ip) => format!("http://[{ip}]:{}{HOME_PATH}", self.port),
        }
    }

    /// The lines for the agent's own settings: the home line's address and its key.
    fn snippet(&self, address: &str, token: &str) -> Snippet {
        let url = self.home_url(address);
        let mut boxes = Vec::new();
        if on_this_computer(address) {
            boxes.push(BoxUrl {
                place: "docker".into(),
                url: format!("http://host.docker.internal:{}{HOME_PATH}", self.port),
            });
            let hosts = locked(&self.box_hosts).clone();
            for (place, host) in hosts.map(|hosts| hosts()).unwrap_or_default() {
                boxes.push(BoxUrl { place, url: format!("http://{host}:{}{HOME_PATH}", self.port) });
            }
        }
        let hermes = format!(
            "mcp_servers:\n  duowave:\n    url: \"{url}\"\n    headers:\n      Authorization: \"Bearer {token}\"\n"
        );
        let openclaw = format!(
            "{{\n  \"mcp\": {{\n    \"servers\": {{\n      \"duowave\": {{\n        \"transport\": \"streamable-http\",\n        \
             \"url\": \"{url}\",\n        \"headers\": {{ \"Authorization\": \"Bearer {token}\" }}\n      }}\n    }}\n  }}\n}}\n"
        );
        Snippet { url, token: token.to_string(), hermes, openclaw, boxes }
    }
}

/// This computer's address toward a host of the home network: the one its packets would leave from (nothing is sent).
fn toward(host: &str) -> Option<IpAddr> {
    use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
    let to: SocketAddr = match host.parse::<IpAddr>() {
        Ok(ip) => SocketAddr::new(ip, 9),
        Err(_) => (host, 9).to_socket_addrs().ok()?.next()?,
    };
    let from: SocketAddr = if to.is_ipv4() { "0.0.0.0:0".parse().ok()? } else { "[::]:0".parse().ok()? };
    let socket = UdpSocket::bind(from).ok()?;
    socket.connect(to).ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

/// What a body field holds as text.
fn field<'a>(body: &'a Map<String, Value>, key: &str) -> &'a str {
    body.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The connections' routes, for the home's admin:
///
/// - `GET /api/v1/agent-links` → `{links: [LinkView]}`;
/// - `POST /api/v1/agent-links/check` `{address, key}` → `Checked` (a check that ran answers 200, its words in `line`);
/// - `POST /api/v1/agent-links` `{address, key, model?}` → `Connected` (201); a failed check is 422 with its words;
/// - `DELETE /api/v1/agent-links/{id}` → 204;
/// - `POST /api/v1/agent-links/{id}/task` `{task}` → `{said}`: a task from «Работы», as by voice;
/// - `PUT /api/v1/agent-links/simple` `{on}` → `{links}`: the simple agent on or off;
/// - `PUT /api/v1/agent-links/{id}/takes` `{on}` → `LinkView`: «Брать задачи», its key's grants follow;
/// - `DELETE /api/v1/agent-links/{id}/always/{tool}` → 204: «Всегда можно» taken back, the tool asks again.
pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<AgentLinks>> + Provides<Arc<AccessService>> + Provides<Arc<TalkLayer>>,
{
    Router::new()
        .route("/api/v1/agent-links", get(list).post(connect))
        .route("/api/v1/agent-links/check", post(check_route))
        .route("/api/v1/agent-links/simple", put(simple_on))
        .route("/api/v1/agent-links/{id}", delete(disconnect))
        .route("/api/v1/agent-links/{id}/task", post(task))
        .route("/api/v1/agent-links/{id}/takes", put(takes))
        .route("/api/v1/agent-links/{id}/always/{tool}", delete(forget_always))
        .layer(DefaultBodyLimit::max(super::BODY_LIMIT))
}

async fn list(Uses(links): Uses<Arc<AgentLinks>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(CONNECTORS_MANAGE)?;
    Ok(ok(json!({ "links": links.views() })))
}

async fn check_route(
    Uses(links): Uses<Arc<AgentLinks>>,
    caller: Caller,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<Checked> {
    caller.permitted(CONNECTORS_MANAGE)?;
    Ok(ok(links.check(field(&body, "address"), field(&body, "key")).await))
}

async fn connect(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<Connected> {
    caller.permitted(CONNECTORS_MANAGE)?;
    caller.permitted(USERS_MANAGE)?;
    let model = body.get("model").and_then(Value::as_str);
    let connected =
        links.connect(&access.keys, caller.actor(), field(&body, "address"), field(&body, "key"), model).await?;
    Ok(created(connected))
}

async fn disconnect(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(CONNECTORS_MANAGE)?;
    caller.permitted(USERS_MANAGE)?;
    links.disconnect(&access.keys, caller.actor(), &id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forget_always(
    Uses(links): Uses<Arc<AgentLinks>>,
    caller: Caller,
    Path((id, tool)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(CONNECTORS_MANAGE)?;
    if !links.home.forget_always(&id, &tool) {
        return Err(ApiError::not_found(crate::tr!(works::this_asks_for)));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The simple agent on or off (`simple_agent.on`, docs/plans/agent-first.md, §5): its connection follows at once,
/// and the change is written down (rule 4). `{on}` → `{links}`.
async fn simple_on(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<Value> {
    caller.permitted(CONNECTORS_MANAGE)?;
    caller.permitted(USERS_MANAGE)?;
    let on = body.get("on").and_then(Value::as_bool).ok_or_else(|| ApiError::bad_request("on: true or false"))?;
    links.settings.set(&crate::agents::simple::SIMPLE_AGENT_ON, &on, caller.actor())?;
    links.ensure_simple(&access.keys, on)?;
    links.home.write_course(crate::course::kinds::AGENT_STATE, json!({ "agent": "simple", "on": on }));
    Ok(ok(json!({ "links": links.views() })))
}

/// «Брать задачи»: `{on}` → the link's view.
async fn takes(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<LinkView> {
    caller.permitted(CONNECTORS_MANAGE)?;
    caller.permitted(USERS_MANAGE)?;
    let on = body.get("on").and_then(Value::as_bool).ok_or_else(|| ApiError::bad_request("on: true or false"))?;
    Ok(ok(links.set_takes(&access.keys, caller.actor(), &id, on)?))
}

/// A task from «Работы»: the same road as «попроси Гермеса …» by voice. `{said, work}`: the words and the work begun,
/// as `work-folders/{id}/start` answers.
async fn task(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<Value> {
    let principal = caller.permitted(CONNECTORS_MANAGE)?;
    let link = links.links().into_iter().find(|link| link.id == id);
    let link = link.ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no)))?;
    let task = field(&body, "task").trim();
    if task.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(works::write_what_to)));
    }
    let origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Text).of(principal);
    let pack = crate::talk::pack::of(talk.lang(&origin.device));
    let (said, work) = talk
        .start_anywhere_work(origin, &link.system(), task)
        .map_err(|refusal| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, refusal.for_person(pack)))?;
    Ok(ok(json!({ "said": said, "work": work })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::systems::{SystemExecutor, Systems};
    use axum::response::IntoResponse;
    use futures::FutureExt;

    /// The error Hermes passed on at the hand check of 09.12 (finding 23): one line of the model's own words.
    #[test]
    fn an_error_wrapped_in_errors_is_read_to_its_innermost_words() {
        let said = r#"Error code: 400 - {'error': {'code': 'invalid_request', 'message': 'HTTP 400: {"error":{"message":"The model refused the request: The `content[].thinking` in the thinking mode must be passed back to the API. (request_id: 33b36dd4)","type":"invalid_request_error"}}', 'type': 'invalid_request_error'}}"#;
        assert_eq!(
            innermost(said),
            "The model refused the request: The `content[].thinking` in the thinking mode must be passed back to the API."
        );
        assert_eq!(innermost("HTTP 400: HTTP 502: bad gateway"), "bad gateway");
        assert_eq!(innermost("Агент не ответил."), "Агент не ответил.");
    }

    /// A pretend agent at a port of this computer: what it was asked, and how it answers.
    #[derive(Clone, Default)]
    struct Pretend {
        asked: Arc<Mutex<Vec<Value>>>,
        /// The stream's pieces of text, then `[DONE]`.
        pieces: Arc<Mutex<Vec<String>>>,
        /// `/v1/models`: none — 404.
        models: Arc<Mutex<Option<Value>>>,
        /// The stream waits for this before its first event.
        first: Arc<Mutex<Option<Arc<tokio::sync::Notify>>>>,
        /// The stream waits for this before its `[DONE]`.
        hold: Arc<Mutex<Option<Arc<tokio::sync::Notify>>>>,
        /// Raw events sent before the pieces.
        before: Arc<Mutex<Vec<String>>>,
        /// The approvals answered: the run and the body.
        approved: Arc<Mutex<Vec<(String, Value)>>>,
        /// Like Hermes with its session authority: an answer is taken only with this execution generation, which
        /// `GET /v1/runs/<run>` tells.
        generation: Arc<Mutex<Option<i64>>>,
        /// Every answer is refused with 400.
        refuse: Arc<Mutex<bool>>,
        /// Nothing waits for an answer any more: 409, as Hermes says it once it denied by itself.
        over: Arc<Mutex<bool>>,
        key: String,
    }

    async fn serve(pretend: Pretend) -> String {
        let models = {
            let pretend = pretend.clone();
            move |headers: axum::http::HeaderMap| {
                let pretend = pretend.clone();
                async move {
                    if !authorized(&headers, &pretend.key) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    match locked(&pretend.models).clone() {
                        Some(models) => axum::Json(models).into_response(),
                        None => StatusCode::NOT_FOUND.into_response(),
                    }
                }
            }
        };
        let chat = {
            let pretend = pretend.clone();
            move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
                let pretend = pretend.clone();
                async move {
                    if !authorized(&headers, &pretend.key) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    if body["messages"].as_array().is_none_or(Vec::is_empty) {
                        return (StatusCode::BAD_REQUEST, "messages: at least one").into_response();
                    }
                    locked(&pretend.asked).push(body);
                    let pieces = locked(&pretend.pieces).clone();
                    let hold = locked(&pretend.hold).clone();
                    let first = locked(&pretend.first).clone();
                    let before = locked(&pretend.before).clone();
                    let (send, sent) = tokio::sync::mpsc::channel::<Result<String, std::convert::Infallible>>(16);
                    tokio::spawn(async move {
                        let _ = send.send(Ok(": keep-alive\n\n".into())).await;
                        if let Some(first) = first {
                            first.notified().await;
                        }
                        for event in before {
                            let _ = send.send(Ok(event)).await;
                        }
                        for piece in pieces {
                            let event = json!({ "choices": [{ "delta": { "content": piece } }] });
                            let _ = send.send(Ok(format!("data: {event}\n\n"))).await;
                        }
                        if let Some(hold) = hold {
                            hold.notified().await;
                        }
                        let _ = send.send(Ok("data: [DONE]\n\n".into())).await;
                    });
                    let body = axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(sent));
                    ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], body).into_response()
                }
            }
        };
        let approval = {
            let pretend = pretend.clone();
            move |Path(run): Path<String>, axum::Json(body): axum::Json<Value>| {
                let pretend = pretend.clone();
                async move {
                    let generation = *locked(&pretend.generation);
                    let refused = *locked(&pretend.refuse)
                        || generation.is_some_and(|generation| body["execution_generation"] != json!(generation));
                    if refused {
                        let error = json!({ "error": { "message": "invalid_params", "code": "invalid_params" } });
                        return (StatusCode::BAD_REQUEST, axum::Json(error)).into_response();
                    }
                    if *locked(&pretend.over) {
                        let message = format!("Run has no pending approval: {run}");
                        let error = json!({ "error": { "message": message, "code": "approval_not_pending" } });
                        return (StatusCode::CONFLICT, axum::Json(error)).into_response();
                    }
                    locked(&pretend.approved).push((run, body));
                    axum::Json(json!({ "ok": true })).into_response()
                }
            }
        };
        let run = {
            let pretend = pretend.clone();
            move |Path(run): Path<String>| {
                let pretend = pretend.clone();
                async move {
                    match *locked(&pretend.generation) {
                        Some(generation) => {
                            axum::Json(json!({ "run_id": run, "execution_generation": generation })).into_response()
                        }
                        None => StatusCode::NOT_FOUND.into_response(),
                    }
                }
            }
        };
        let app = Router::new()
            .route("/v1/models", get(models))
            .route("/v1/chat/completions", post(chat))
            .route("/v1/runs/{run}/approval", post(approval))
            .route("/v1/runs/{run}", get(run));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        address
    }

    fn authorized(headers: &axum::http::HeaderMap, key: &str) -> bool {
        headers.get("authorization").and_then(|value| value.to_str().ok()) == Some(&format!("Bearer {key}"))
    }

    fn client() -> reqwest::Client {
        crate::utils::http::client_builder().no_proxy().build().unwrap()
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        for _ in 0..500 {
            if check() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never: {what}");
    }

    #[test]
    fn an_address_is_kept_bare_and_the_internet_takes_https_only() {
        assert_eq!(address_of(" http://127.0.0.1:8642/v1/ ").as_deref(), Ok("http://127.0.0.1:8642"));
        assert_eq!(address_of("http://localhost:8642/v1/chat/completions").as_deref(), Ok("http://localhost:8642"));
        assert_eq!(address_of("https://agent.example.com").as_deref(), Ok("https://agent.example.com"));
        assert!(address_of("127.0.0.1:8642").is_err());
        assert!(address_of("http://agent.example.com").unwrap_err().contains("https://"));
        assert!(address_of("http://user:pass@127.0.0.1:8642").is_err());
        assert!(in_home("http://192.168.1.20:8642") && in_home("http://127.0.0.1:8642"));
        assert!(!in_home("https://agent.example.com"));
    }

    #[test]
    fn the_models_say_who_answers() {
        let model = |id: &str, owner: &str| (id.to_string(), owner.to_string());
        let found = found_of(&[model("openclaw/coder", "openclaw"), model("openclaw/default", "openclaw")]);
        assert_eq!((found.kind, found.model.as_str()), (AgentKind::Openclaw, "openclaw/default"));
        let found = found_of(&[model("openclaw/main", "openclaw"), model("openclaw", "openclaw")]);
        assert_eq!(found.model, "openclaw", "the default agent");
        // Hermes names its profile: the owner tells it.
        let found = found_of(&[model("work", "hermes"), model("fast", "hermes")]);
        assert_eq!((found.kind, found.model.as_str()), (AgentKind::Hermes, "work"));
        assert_eq!(found_of(&[model("hermes-agent", "")]).kind, AgentKind::Hermes);
        let other = found_of(&[model("qwen3", "library")]);
        assert_eq!((other.kind, other.model.as_str()), (AgentKind::Other, "qwen3"));
        let listed =
            json!({ "object": "list", "data": [{ "id": "hermes-agent", "object": "model", "owned_by": "hermes" }] });
        assert_eq!(models_of(&listed), [model("hermes-agent", "hermes")]);
    }

    #[test]
    fn duowaves_own_agent_is_known_as_the_agent() {
        let hermes = |own: bool| AgentLink {
            id: "a1b2c3d4e5f6".into(),
            address: "http://127.0.0.1:64874".into(),
            model: "hermes-agent".into(),
            kind: AgentKind::Hermes,
            title: "Hermes".into(),
            names: AgentKind::Hermes.names(),
            created_at: String::new(),
            own,
            takes: false,
            door: false,
        };
        let own = hermes(true).shown();
        assert_eq!((own.title.as_str(), own.names.clone()), ("Агент", vec!["агент".to_string(), "agent".to_string()]));
        assert!(LinkView::from(&own).own);
        let by_hand = hermes(false).shown();
        assert_eq!(by_hand.title, "Hermes", "one connected by hand keeps its name");
        assert!(serde_json::to_value(&by_hand).unwrap().get("own").is_none(), "kept as before");
        assert_eq!(serde_json::to_value(&own).unwrap()["own"], json!(true));
        let read: AgentLink = serde_json::from_value(json!({
            "id": "x", "address": "http://127.0.0.1:1", "model": "m", "kind": "hermes", "title": "Hermes"
        }))
        .unwrap();
        assert!(!read.own, "a connection kept before the flag");
        // The time a call of the home line may run (the re-check of 11.12, N38): DuoWave's own for the agent it runs,
        // the hub's for the simple agent, unknown for one connected by hand — never a guess.
        assert_eq!(hermes(true).harness(), Harness::Known(AGENT_CALL));
        assert_eq!(hermes(false).harness(), Harness::Unknown);
        assert_eq!(AgentLink { kind: AgentKind::Simple, ..hermes(false) }.harness(), Harness::Hub);
    }

    #[test]
    fn a_step_is_the_last_whole_sentence_and_the_summary_the_first() {
        let text = "# Ноутбуки\n\nСмотрю цены в трёх магазинах. Сравниваю экраны и батарею. Дальше";
        assert_eq!(last_sentence(text).as_deref(), Some("Сравниваю экраны и батарею."));
        assert_eq!(summary_of(text).as_deref(), Some("Смотрю цены в трёх магазинах. Сравниваю экраны и батарею."));
        assert_eq!(summary_of("Готово").as_deref(), Some("Готово"));
        let list = "Расходы на год:\n\n1. Реклама, 6000 €\n2. Люди, 3600 €";
        assert_eq!(summary_of(list).as_deref(), Some("Расходы на год"), "no colon with nothing after it");
        // A version's stop is no sentence's end, and the agent's own «Готово:» goes (hand check 30.11).
        let ubuntu = "Готово: сейчас актуальны Ubuntu 26.04 LTS «Resolute Raccoon» (апрель 2026) и Ubuntu 26.10 \
                      «Stonking Stingray» (октябрь 2026). Ниже главные нововведения.";
        assert_eq!(
            summary_of(ubuntu).as_deref(),
            Some(
                "Сейчас актуальны Ubuntu 26.04 LTS «Resolute Raccoon» (апрель 2026) и Ubuntu 26.10 «Stonking Stingray» \
                 (октябрь 2026)."
            )
        );
        assert_eq!(
            summary_of("Готово. Нашёл два магазина. Второй дешевле.").as_deref(),
            Some("Нашёл два магазина. Второй дешевле.")
        );
        assert_eq!(
            summary_of("Готовое решение нашлось сразу. Оно простое.").as_deref(),
            Some("Готовое решение нашлось сразу. Оно простое.")
        );
        assert_eq!(last_sentence("Смотрю версию 6.18.65 ядра").as_deref(), None, "no sentence has ended yet");
        // What is said aloud comes from after the tools' last work.
        let answer = "Смотрю цены. Ищу.\nЛучше второй: он лёгкий. Первый дешевле.".to_string();
        let from = answer.find('\n').unwrap();
        let answered = answer_of(answer, from).unwrap();
        assert_eq!(answered.summary.as_deref(), Some("Лучше второй: он лёгкий. Первый дешевле."));
        assert!(answered.text.starts_with("Смотрю цены."), "the whole answer is kept");
        assert_eq!(cut(&"а".repeat(200), 120).chars().count(), 120);
        let mut sse = Sse::default();
        assert_eq!(sse.feed(b"data: {\"a\"").len(), 0);
        assert_eq!(sse.feed(b":1}\n\n: keepalive\n"), [(None, "{\"a\":1}".to_string())]);
        let named = sse.feed(b"event: hermes.tool.progress\ndata: {}\n\ndata: {}\n");
        assert_eq!(named, [(Some("hermes.tool.progress".to_string()), "{}".to_string()), (None, "{}".to_string())]);
        sse.feed(b"data: [DONE]");
        assert_eq!(sse.rest(), Some((None, "[DONE]".to_string())));
        // The line is the agent's own last sentence; a tool at work is never it (the hand check of 11.12, finding 20).
        assert_eq!(newest("Смотрю цены. Потом").as_deref(), Some("Смотрю цены."));
        assert_eq!(newest("Потом"), None, "no whole sentence yet: no line");
        let progress = json!({ "tool": "web_search", "label": "Ищу цены", "toolCallId": "c1", "status": "running" });
        assert_eq!(tool_of(Some("hermes.tool.progress"), &progress).as_deref(), Some("Ищу цены"));
        let done = json!({ "tool": "web_search", "toolCallId": "c1", "status": "completed" });
        assert_eq!(tool_of(Some("hermes.tool.progress"), &done), None);
        let asked = json!({ "run_id": "chatcmpl-1", "request_id": "r1", "command": "rm -rf build", "choices": ["once", "deny"] });
        let (approval, wanted) = approval_of(Some("approval.request"), &asked).unwrap();
        assert_eq!((approval.run.as_str(), wanted.line().as_str()), ("chatcmpl-1", "rm -rf build"));
        let sneaky = json!({ "run_id": "../../v1/x", "request_id": "r1" });
        assert!(approval_of(Some("approval.request"), &sneaky).is_none(), "an id, never a path");
        let chunk = json!({ "id": "chatcmpl-1", "choices": [{ "delta": { "content": "Да" } }] });
        assert!(approval_of(None, &chunk).is_none() && tool_of(None, &chunk).is_none());
    }

    /// The hand check of 23.12: «Подробности» of a task told nothing of what the agent did. A tool of its run is a step
    /// in the words of every other system's steps; what it called at DuoWave's own doors is written down there.
    #[test]
    fn a_tool_of_the_agents_run_is_a_step_in_the_logs_own_words() {
        let used = |tool: &str, label: &str| {
            let said = json!({ "tool": tool, "label": label, "toolCallId": "c1", "status": "running" });
            used_of(Some("hermes.tool.progress"), &said).map(|used| used.line())
        };
        assert_eq!(used("web_search", "музеи Лиссабона").as_deref(), Some("fetch музеи Лиссабона"));
        assert_eq!(
            used("web_extract", "https://example.com/museums").as_deref(),
            Some("fetch https://example.com/museums")
        );
        assert_eq!(used("terminal", "ls -la").as_deref(), Some("execute ls -la"));
        assert_eq!(used("write_file", "/work/plan.md").as_deref(), Some("edit /work/plan.md"));
        assert_eq!(used("read_file", "/work/plan.md").as_deref(), Some("read /work/plan.md"));
        assert_eq!(used("memory", "remember").as_deref(), Some("think remember"));
        assert_eq!(used("image_generate", "a boat").as_deref(), Some("other a boat"));
        // A server the person connected to the agent themselves is a step, DuoWave's own doors are not.
        assert_eq!(used("tool_call", "Notion · search").as_deref(), Some("other Notion · search"));
        assert_eq!(used("tool_call", "Duowave · show card"), None);
        assert_eq!(used("mcp__workshop__new_draft", "Лодка"), None);
        let light = json!({ "label": "bash: npm test", "toolCallId": "c1", "status": "running" });
        assert_eq!(used_of(None, &light).map(|used| used.line()).as_deref(), Some("execute npm test"));
        let done = json!({ "tool": "terminal", "toolCallId": "c1", "status": "completed" });
        assert_eq!(used_of(Some("hermes.tool.progress"), &done), None);
    }

    /// docs/plans/chat-flow.md, section 1: the same tool on its task's one line, by what it does for the person. No
    /// name of a tool, a file or a command goes there, of a page only its site.
    #[test]
    fn a_tool_of_the_agents_run_is_a_kind_on_the_tasks_line() {
        let does = |tool: &str, label: &str| {
            let said = json!({ "tool": tool, "label": label, "toolCallId": "c1", "status": "running" });
            used_of(Some("hermes.tool.progress"), &said).map(|used| serde_json::to_value(doing_of(&used)).unwrap())
        };
        let kind = |kind: &str| Some(json!({ "kind": kind }));
        assert_eq!(does("web_search", "музеи Лиссабона"), kind("search"));
        let page = Some(json!({ "kind": "fetch", "site": "example.com" }));
        assert_eq!(does("web_extract", "https://www.example.com/museums"), page);
        assert_eq!(does("browser_click", "Show more"), kind("fetch"));
        assert_eq!(does("terminal", "curl https://example.com -H 'Authorization: x'"), kind("execute"));
        assert_eq!(does("write_file", "/work/plan.md"), kind("edit"));
        assert_eq!(does("search_files", "password"), kind("read"));
        assert_eq!(does("todo_list", "3 items"), kind("plan"));
        assert_eq!(does("memory", "remember"), kind("think"));
        assert_eq!(does("image_generate", "a boat"), kind("other"));
        assert_eq!(does("tool_call", "Notion · search"), Some(json!({ "kind": "connection", "name": "Notion" })));
        assert_eq!(does("tool_call", "Duowave · show card"), None, "its own doors tell at the home's line");
        let bench = |name: &str| {
            used_of(None, &json!({ "label": name, "toolCallId": "c1", "status": "running" }))
                .map(|used| doing_of(&used).kind)
        };
        assert_eq!(bench("edit_file"), Some(DoingKind::Edit));
        assert_eq!(bench("draft_files"), Some(DoingKind::Read));
        assert_eq!(bench("run_function"), Some(DoingKind::Execute));
        assert_eq!(bench("exa_search"), Some(DoingKind::Other), "told as DuoWave's own call");
    }

    /// The line of a going task: «Думаю» at once, then what the agent's tool does; nothing once it ended.
    #[tokio::test]
    async fn the_tasks_line_says_what_its_agent_does_now() {
        let bench = bench_on(false, None, Some(Arc::new(crate::storage::Db::memory()))).await;
        let tool = json!({ "tool": "web_search", "label": "музеи Лиссабона", "toolCallId": "c1", "status": "running" });
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        let layer = bench.layer.clone();
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "собери страницу").unwrap();
        let work = || layer.works.all(None, None).into_iter().next().unwrap();
        let doing = || layer.doing_of(&work()).map(|doing| doing.kind);
        until("it thinks", || doing() == Some(DoingKind::Think)).await;
        hold.notify_one();
        until("it ends", || !work().going()).await;
        assert_eq!(doing(), None);

        *locked(&bench.pretend.before) = vec![format!("event: hermes.tool.progress\ndata: {tool}\n\n")];
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let second = bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "и ещё одну").unwrap();
        let _ = second;
        let going = || layer.works.all(None, None).into_iter().find(|work| work.going());
        until("it searches", || {
            going().and_then(|work| layer.doing_of(&work)).map(|doing| doing.kind) == Some(DoingKind::Search)
        })
        .await;
    }

    /// The check: the list of models names the agent; a wrong key and a door that is off give words.
    #[tokio::test]
    async fn the_check_names_the_agent_and_says_why_not_in_words() {
        let pretend = Pretend { key: "k-1".into(), ..Pretend::default() };
        *locked(&pretend.models) = Some(json!({ "data": [{ "id": "hermes-agent", "owned_by": "hermes" }] }));
        let address = serve(pretend.clone()).await;
        let found = check(&client(), &address, "k-1").await.unwrap();
        assert_eq!(found.kind, AgentKind::Hermes);
        assert_eq!(found.line(), "Hermes отвечает.");
        assert_eq!(check(&client(), &address, "nope").await.unwrap_err(), "Ключ не подходит.");
        // No list of models: an empty chat runs no turn, its 400 says the door is there.
        *locked(&pretend.models) = None;
        assert_eq!(check(&client(), &address, "k-1").await.unwrap().kind, AgentKind::Other);
        assert!(locked(&pretend.asked).is_empty(), "no turn ran");
        assert_eq!(
            check(&client(), "http://127.0.0.1:9", "k-1").await.unwrap_err(),
            "По этому адресу никто не отвечает."
        );
    }

    struct Bench {
        layer: Arc<TalkLayer>,
        agent: Arc<LinkedAgent>,
        home: Arc<HomeLine>,
        sent: Arc<Mutex<Vec<String>>>,
        pretend: Pretend,
    }

    async fn bench() -> Bench {
        bench_with(false, None).await
    }

    /// The bench with the built-in agent's connection (`own`) and its rights.
    async fn bench_with(own: bool, rules: Option<Arc<dyn OwnRules>>) -> Bench {
        bench_on(own, rules, None).await
    }

    /// The bench whose works are kept in `db`: a chat on it has projects.
    async fn bench_on(own: bool, rules: Option<Arc<dyn OwnRules>>, db: Option<Arc<crate::storage::Db>>) -> Bench {
        bench_of(own, rules, db, APPROVAL_WAIT).await
    }

    /// The bench whose person has this long for an approval; its works' talk is the home's.
    async fn bench_in_a_hurry(approval: Duration) -> Bench {
        let bench = bench_of(false, None, None, approval).await;
        bench.home.set_talk(&bench.layer);
        bench.agent.ruled_by(&bench.home);
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench
    }

    /// What Hermes sends when it asks to allow a command.
    fn asks_to_run(request: &str, command: &str) -> String {
        let asked = json!({ "run_id": format!("chatcmpl-{request}"), "request_id": request, "command": command,
            "choices": ["once", "deny"] });
        format!("event: approval.request\ndata: {asked}\n\n")
    }

    async fn bench_of(
        own: bool,
        rules: Option<Arc<dyn OwnRules>>,
        db: Option<Arc<crate::storage::Db>>,
        approval: Duration,
    ) -> Bench {
        let pretend = Pretend { key: "k-1".into(), ..Pretend::default() };
        *locked(&pretend.pieces) = ["Смотрю цены. ", "Лучший — второй: ", "лёгкий и с долгой батареей."]
            .iter()
            .map(|piece| piece.to_string())
            .collect();
        let address = serve(pretend.clone()).await;
        let layer = TalkLayer::new(db, EventBus::new());
        let systems = Systems::new();
        SystemExecutor::new(&layer, &systems, false);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let into_sent = sent.clone();
        let home = HomeLine::new(
            systems,
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(move |text| {
                into_sent.lock().unwrap().push(text);
                Box::pin(async { Ok(()) })
            }),
            Arc::new(|| false),
        );
        let link = AgentLink {
            id: "a1b2c3d4e5f6".into(),
            address,
            model: "hermes-agent".into(),
            kind: AgentKind::Hermes,
            title: "Hermes".into(),
            names: AgentKind::Hermes.names(),
            created_at: now_iso(),
            own,
            takes: false,
            door: false,
        };
        let line = home.line_for(&link.id, &link.title);
        let cell = OwnRulesCell::default();
        if let Some(rules) = rules {
            let _ = cell.set(rules);
        }
        let waits = Waits { silence: Some(SILENCE), approval };
        let agent = LinkedAgent::made(link, "k-1".into(), line, client(), home.phone(), waits, cell);
        home.front(agent.clone());
        Bench { layer, agent, home, sent, pretend }
    }

    /// The bench with the home's account at DuoWave, its budget of tasks spent, and a task whose turn is under way.
    async fn bench_of_an_account() -> (Bench, Arc<AccountBoard>, String) {
        let bench = bench().await;
        let mut spent = crate::core::account::testing::example();
        spent["budget"][1]["used"] = json!(12_500_000);
        spent["budget"].as_array_mut().unwrap().pop();
        let board = crate::core::account::testing::signed_in("brain:d1:key", "https://api.duowave.dev/v1", &spent);
        let cell = AccountCell::default();
        let _ = cell.set(board.clone());
        let _ = bench.agent.account.set(cell);
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "сравни три ноутбука").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let task = locked(&bench.agent.turns).keys().next().unwrap().clone();
        (bench, board, task)
    }

    /// Ends the turn that waits; the next ones end by themselves.
    fn end_turn(bench: &Bench) {
        let hold = locked(&bench.pretend.hold).take().unwrap();
        hold.notify_one();
    }

    fn going(bench: &Bench) -> bool {
        bench.layer.works.all(None, None).iter().any(|work| work.system.is_some() && work.going())
    }

    /// The budget of tasks ended in the middle of a task (docs/plans/cloud-subscription.md, stage 3): the task waits,
    /// and goes on in the same talk once the person's own key takes it over.
    #[tokio::test]
    async fn a_task_the_budget_stopped_waits_and_goes_on_in_its_own_talk() {
        let (bench, board, task) = bench_of_an_account().await;
        bench.agent.refused_at_step(&task);
        end_turn(&bench);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(going(&bench), "it did not end");
        assert_eq!(locked(&bench.pretend.asked).len(), 1, "and asks nothing of the model meanwhile");
        board.choose(Use::Agent, crate::core::account::Choice::Own, chrono::Utc::now());
        until("the agent is asked to go on", || locked(&bench.pretend.asked).len() == 2).await;
        let messages = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let roles: Vec<&str> = messages.iter().map(|message| message["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"], "what it said is kept");
        assert!(messages[3]["content"].as_str().unwrap().starts_with(HELD_GO_ON));
        until("the task ends", || !going(&bench)).await;
    }

    /// A task that waits is stopped as any other; and a refusal the account knows nothing of asks again only a few
    /// times, then the task ends as it would.
    #[tokio::test]
    async fn a_waiting_task_is_stopped_and_an_unknown_refusal_is_not_asked_for_ever() {
        let (bench, _board, task) = bench_of_an_account().await;
        bench.agent.refused_at_step(&task);
        end_turn(&bench);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(going(&bench));
        locked(&bench.agent.turns).get(&task).unwrap().stop.cancel();
        until("the task ends", || !going(&bench)).await;
        assert_eq!(locked(&bench.pretend.asked).len(), 1);

        let (bench, board, task) = bench_of_an_account().await;
        board.choose(Use::Agent, crate::core::account::Choice::Own, chrono::Utc::now());
        let stop = CancellationToken::new();
        let mut at_once = 0;
        for expected in [Held::GoesOn, Held::GoesOn, Held::Not] {
            bench.agent.refused_at_step(&task);
            assert!(bench.agent.held(&task, &stop, &mut at_once).await == expected, "{at_once}");
        }
        // A turn nobody refused is no business of the account's.
        assert!(bench.agent.held(&task, &stop, &mut at_once).await == Held::Not);
    }

    fn admin() -> crate::talk::origin::Origin {
        let mut origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Text)
            .from_place(crate::core::danger::Place::Window);
        origin.role = Some(crate::core::identity::Role::Admin);
        origin
    }

    /// A task from «Работы»: a work of the agent's system; the agent gets the task and the line with the work's id;
    /// the end is the answer, its summary said, the whole in the work, and a line on the phone.
    #[tokio::test]
    async fn a_task_is_a_work_of_the_agent_and_its_answer_ends_it() {
        let bench = bench().await;
        let said = bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "сравни три ноутбука").unwrap();
        assert_eq!(said, "Передала Hermes: «Сравни три ноутбука». Скажу, когда закончит.");
        let layer = bench.layer.clone();
        let ended = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the work ends", || ended().is_some_and(|work| !work.going())).await;
        let work = ended().unwrap();
        let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
        // Its title is only the task's words: the line does not say them back (R2 of the hand check of 11.12).
        // Nor «Готово»: the agent did not say how far it came (docs/plans/home-questions.md).
        assert!(line.starts_with("Смотрю цены. Лучший — второй"), "{work:?}");
        let asked = locked(&bench.pretend.asked).clone();
        let messages = asked[0]["messages"].as_array().unwrap();
        let id = work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
        assert!(id.starts_with("dw-"), "{id}");
        assert!(messages[0]["content"].as_str().unwrap().contains(&id), "the agent knows the work's id");
        assert_eq!(messages[1], json!({ "role": "user", "content": "сравни три ноутбука" }));
        assert_eq!(asked[0]["model"], "hermes-agent");
        assert_eq!(asked[0]["stream"], true);
        let outcome = bench.agent.result(&id).await.unwrap();
        assert_eq!(outcome.more.as_deref(), Some("Смотрю цены. Лучший — второй: лёгкий и с долгой батареей."));
        assert_eq!(outcome.summary.as_deref(), Some("Смотрю цены. Лучший — второй: лёгкий и с долгой батареей."));
        until("the phone hears", || !bench.sent.lock().unwrap().is_empty()).await;
        assert_eq!(bench.sent.lock().unwrap()[0], "Hermes закончил: Сравни три ноутбука");

        // A follow-up after the end: a new work with the earlier talk.
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        let told = bench.layer.add(admin(), "а по цене?", Some(&work.title), false).await.unwrap();
        assert_eq!(told, "Передала Hermes дополнение к «Сравни три ноутбука». Скажу, когда ответит.");
        until("the agent is asked again", || locked(&bench.pretend.asked).len() == 2).await;
        let again = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let roles: Vec<&str> = again.iter().map(|message| message["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(again[3]["content"], "а по цене?");

        // The re-check of 11.12, N41: the follow-up is a task of its own. Its note names its own id and the ended
        // one's, and a call for the ended task is refused with words that name the task going on with its talk.
        let next =
            bench.layer.works.all(None, None).into_iter().find(|next| next.from_work.as_deref() == Some(&work.id));
        let next =
            next.expect("the follow-up names the work before").target.unwrap().split_once('/').unwrap().1.to_string();
        assert_ne!(next, id);
        let note = again[0]["content"].as_str().unwrap();
        assert!(
            note.contains(&format!("Its id in DuoWave is {next}"))
                && note.contains(&format!("Call DuoWave's tools with {next}, never {id}")),
            "{note}"
        );
        bench.home.set_talk(&bench.layer);
        let hermes = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let card = json!({ "task": id, "title": "Ноутбуки", "text": "Второй дешевле." });
        let refused = bench.home.call(&hermes, "show_card", card.as_object().unwrap()).await.unwrap_err();
        assert!(refused.contains(&format!("task «{next}»")), "{refused}");
        let card = json!({ "task": next, "say": "Второй дешевле.", "items": [{ "title": "Второй" }] });
        // A thing with nothing to show it by: shown, and the agent told once (home_line.rs, show_card).
        assert!(bench.home.call(&hermes, "show_card", card.as_object().unwrap()).await.is_ok());
        drop(hold);
    }

    const FILMS: &str = "Нашла три фильма:\n1. Тихий берег, 8,1\n2. Звёздный почтальон, 7,6\n3. Последний рейс, 7,2";

    /// A bench whose agent answers with a list, has DuoWave's tools, and whose home has cards on.
    async fn bench_of_films() -> (Bench, crate::core::identity::Principal) {
        let bench = bench_on(false, None, Some(Arc::new(crate::storage::Db::memory()))).await;
        bench.home.set_talk(&bench.layer);
        bench.agent.ruled_by(&bench.home);
        bench.layer.set_quick_answers(Arc::new(|| {
            vec![crate::talk::layer::QuickAnswer { kind: CARD.into(), words: "when better seen".into(), on: true }]
        }));
        *locked(&bench.pretend.pieces) = vec![FILMS.into()];
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        (bench, key)
    }

    fn checks(bench: &Bench) -> Vec<Value> {
        let filter = crate::course::Filter { kinds: vec!["card.check".into()], ..Default::default() };
        let events = crate::course::read(bench.layer.works().db().unwrap(), &filter).unwrap();
        events.into_iter().filter_map(|stored| stored.event.data).collect()
    }

    fn the_work(bench: &Bench) -> crate::talk::works::Work {
        bench.layer.works.all(None, None).into_iter().find(|work| work.system.is_some()).expect("the agent's work")
    }

    /// docs/plans/chat-flow.md, section 2: an answer that came as a list ends its task at once, then the agent is asked
    /// for its card, once; the card lands on the ended work, and nothing else is taken for it.
    #[tokio::test]
    async fn an_answer_without_its_card_is_asked_for_it_once_after_the_words() {
        let (bench, key) = bench_of_films().await;
        // The agent has DuoWave's tools: it called one before.
        let _ = bench.home.call(&key, "home_help", &Map::new()).await;
        let hold = Arc::new(tokio::sync::Notify::new());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "что в кино").unwrap();
        until("the task ends", || !the_work(&bench).going()).await;
        until("the card is asked for", || locked(&bench.pretend.asked).len() == 2).await;
        let work = the_work(&bench);
        let id = work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
        let again = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let last = again.last().unwrap()["content"].as_str().unwrap();
        assert!(asks_for_card(last) && last.contains(&id), "{last}");
        assert_eq!(again[again.len() - 2]["content"], FILMS, "in the same talk");
        until("the check is noted", || !checks(&bench).is_empty()).await;
        let noted = checks(&bench);
        assert_eq!(noted.len(), 1);
        assert_eq!((&noted[0]["came"], &noted[0]["why"]), (&json!("left"), &json!("declined")), "it showed nothing");
        assert_eq!((&noted[0]["form"], &noted[0]["by"]), (&json!("list"), &json!("agent:agent-a1b2c3d4e5f6")));
        let after = the_work(&bench);
        assert!(after.card.is_none() && after.result == work.result, "the words stay as they were");
        assert_eq!(bench.agent.result(&id).await.unwrap().more.as_deref(), Some(FILMS), "its reply is not kept");

        // Once more, and now it shows the card while it is asked.
        *locked(&bench.pretend.hold) = Some(hold.clone());
        let (_, second) =
            bench.layer.start_anywhere_work(admin(), "agent-a1b2c3d4e5f6", "какие сериалы посмотреть").unwrap();
        until("the second task is asked", || locked(&bench.pretend.asked).len() == 3).await;
        hold.notify_one();
        until("its card is asked for", || locked(&bench.pretend.asked).len() == 4).await;
        let of_second = || bench.layer.works.get(&second).unwrap();
        let second_id = of_second().target.unwrap().split_once('/').unwrap().1.to_string();
        let card = json!({ "task": second_id, "title": "Кино", "items": [{ "title": "Тихий берег", "value": "8,1" },
            { "title": "Последний рейс", "value": "7,2" }], "file": { "path": "/tmp/a.pdf" } });
        let card = card.as_object().unwrap();
        // Only a card, and only while it is waited for.
        let step = json!({ "task": second_id, "line": "смотрю ещё" });
        assert!(bench.home.call(&key, "task_step", step.as_object().unwrap()).await.is_err(), "the task is over");
        assert!(bench.home.call(&key, "show_card", card).await.is_ok());
        assert!(bench.home.call(&key, "show_card", card).await.is_err(), "one card");
        assert_eq!(of_second().card.as_ref().and_then(|card| card.title.as_deref()), Some("Кино"));
        assert!(!of_second().going(), "the work stays ended");
        assert!(
            of_second().made.iter().all(|made| made.kind != crate::talk::works::made::FILE),
            "no file after the end"
        );
        // The card ends the asking: the agent's turn is still held, and it is cut.
        until("the second check is noted", || checks(&bench).len() == 2).await;
        assert!(checks(&bench).iter().any(|check| check["came"] == "shown"));
        assert!(!bench.agent.busy());
        assert!(bench.home.call(&key, "show_card", card).await.is_err(), "no longer waited for");
    }

    /// Not every answer is asked about: words, a speaker's, a project's; and an agent that asks leave is cut.
    #[tokio::test]
    async fn an_answer_is_not_asked_for_a_card_where_none_is_wanted() {
        let (bench, key) = bench_of_films().await;
        let _ = bench.home.call(&key, "home_help", &Map::new()).await;
        assert!(looked_at_in_chat(&Asked::default()));
        assert!(looked_at_in_chat(&Asked { show: Some("chat".into()), ..Asked::default() }));
        for show in ["speaker", "desk"] {
            assert!(!looked_at_in_chat(&Asked { show: Some(show.into()), ..Asked::default() }), "{show}");
        }
        assert!(!looked_at_in_chat(&Asked { folder: Some("Сайт".into()), ..Asked::default() }));

        let asked = || locked(&bench.pretend.asked).len();
        *locked(&bench.pretend.pieces) = vec!["Сходите на «Тихий берег», он лучше.".into()];
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "что в кино").unwrap();
        until("the task ends", || !the_work(&bench).going()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(asked() == 1 && checks(&bench).is_empty(), "words are words");

        // The agent wants to run something instead: its turn is cut, nobody is asked.
        *locked(&bench.pretend.pieces) = vec![FILMS.into()];
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "какие сериалы посмотреть").unwrap();
        until("the task is asked", || asked() == 2).await;
        *locked(&bench.pretend.before) = vec![asks_to_run("r-9", "rm -rf /tmp/x")];
        hold.notify_one();
        until("the check is noted", || !checks(&bench).is_empty()).await;
        assert_eq!(checks(&bench)[0]["why"], "asked leave");
        assert!(locked(&bench.agent.approvals).is_empty(), "nobody is asked");
    }

    /// An agent with none of DuoWave's tools is not asked: its words are laid out by the fast model, and with no model
    /// the words stay.
    #[tokio::test]
    async fn an_agent_with_no_tools_of_duowave_is_not_asked_for_a_card() {
        let (bench, _) = bench_of_films().await;
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "что в кино").unwrap();
        until("the check is noted", || !checks(&bench).is_empty()).await;
        assert_eq!(checks(&bench)[0]["why"], "off");
        assert_eq!(locked(&bench.pretend.asked).len(), 1);
    }

    /// The agent's own `task_step` on DuoWave's work adds a step to it and never ends it; its `desk_card` makes no
    /// twin; an id of DuoWave's that no work has is refused as ended (layer 3 of docs/plans/continuous-talk-b9-fixes.md).
    /// Words on the way go to the next turn.
    #[tokio::test]
    async fn the_agents_steps_go_into_duowaves_work_not_beside_it() {
        let bench = bench().await;
        // The agent answers slowly: its stream waits until the test lets it go.
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        let seen = bench.agent.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let step = json!({ "task": seen.id, "line": "смотрю цены", "state": "ready" });
        assert_eq!(bench.home.call(&key, "task_step", step.as_object().unwrap()).await.as_deref(), Ok("noted"));
        let card = json!({ "task": "dw-nothere", "title": "Билеты" });
        let refused = bench.home.call(&key, "desk_card", card.as_object().unwrap()).await.unwrap_err();
        assert!(refused.contains("dw-nothere") && refused.contains("больше не идёт"), "{refused}");
        let listed = bench.agent.list().await;
        assert_eq!(listed.len(), 1, "one work, no twin: {listed:?}");
        assert_eq!((listed[0].id.as_str(), listed[0].line.as_deref()), (seen.id.as_str(), Some("смотрю цены")));
        // Words on the way: the next turn takes them, framed as the person's with where they go (layer 3 of
        // docs/plans/continuous-talk-b9-fixes.md), and the work ends after it.
        bench.agent.tell(&seen.id, "только поезда", When::After).await.unwrap();
        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
        until("the second turn", || locked(&bench.pretend.asked).len() == 2).await;
        let second = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let framed = format!(
            "The person adds, while you work: только поезда\nPut each request into the plan of task {} with \
             task_place, then go on with it.",
            seen.id
        );
        assert_eq!(second.last().unwrap()["content"], framed.as_str());
        until("the work ends", || bench.agent.result(&seen.id).now_or_never().flatten().is_some()).await;
        assert!(bench.agent.list().await.is_empty());
        assert!(bench.agent.tell(&seen.id, "ещё", When::After).await.is_err(), "after the end, a new work");
    }

    /// Stage 2 of docs/plans/agent-first-decisions.md: the task's line names the work's language in English, its time,
    /// where to show the result and the folder named; with none of them it is as before (findings 25, 27, 29).
    #[tokio::test]
    async fn the_tasks_line_names_its_language_time_place_and_folder() {
        let bench = bench().await;
        let now = now_ms();
        let start = Start {
            task: "find three dinner recipes".into(),
            work: Some("342".into()),
            language: Some("en".into()),
            due_at: Some(now + 120_000),
            show: Some("desk".into()),
            folder: Some("Сайт".into()),
            ..Start::default()
        };
        bench.agent.start(start).await.unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let note = locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap_or_default().to_string();
        assert!(note.contains("write everything people see (cards, widgets, files, messages), in English"), "{note}");
        // The re-check of 11.12, N39: the words it writes while it works are the work's line, in the task's language.
        assert!(
            note.contains("in English — your steps and plan too, and the words you write while you work"),
            "{note}"
        );
        assert!(note.contains("Set follow_up for ") && note.contains(" and do the task then, not now."), "{note}");
        assert!(note.contains("put it there with desk_card") && !note.contains("do not call desk_card"), "{note}");
        assert!(note.contains("The person named the folder «Сайт»: do the task in it."), "{note}");
        let user = locked(&bench.pretend.asked)[0]["messages"][1]["content"].clone();
        assert_eq!(user, "find three dinner recipes", "the person's words as they are");

        // The re-check of 11.12, N37: an agent whose own tools DuoWave does not see is never told it has no web; it
        // looks things up with whatever it has, and says it answers from memory only when nothing reaches the web.
        assert!(note.contains("Look up what the task needs from the internet with whatever you have"), "{note}");
        assert!(!note.contains("no web search tool") && !note.contains("You have no"), "an agent's own tools: {note}");

        let due = note_for(
            "dw-1",
            &Asked { due_at: Some(now - 1000), language: Some("ru".into()), ..Asked::default() },
            now,
            None,
            &[],
        );
        assert!(
            due.contains("that time has come: do it now, and set no timer for it.")
                && due.contains("in Russian — your steps")
        );
        let plain = note_for("dw-1", &Asked::default(), now, None, &[]);
        // §11: the Workshop by its clear signs, the rest the agent's own in the task's folder, one question when unclear.
        assert!(
            plain.contains(MAKE_TO_USE)
                && plain.contains("only when the person asks for a widget")
                && plain.contains("project_start only when the person asks for one")
                && plain.contains("project_way")
                && plain.contains("name what you made, not where it lies"),
            "{plain}"
        );
        assert!(plain.contains(IN_WORDS) && !plain.contains("What kind of answer"), "no kinds of answers: {plain}");
        assert!(!plain.contains("In this project the person chose"), "no project, no way: {plain}");
        let project = |way: Option<&str>| Asked {
            project: Some(ProjectNote {
                title: "Hetzner".into(),
                way: way.map(str::to_string),
                ..ProjectNote::default()
            }),
            ..Asked::default()
        };
        let chosen = note_for("dw-1", &project(Some("program")), now, None, &[]);
        assert!(chosen.contains("made as programs of their own, in its folder: do not ask"), "{chosen}");
        let desk = note_for("dw-1", &project(Some("desk")), now, None, &[]);
        assert!(desk.contains("on their DuoWave desk, at the Workshop: do not ask"), "{desk}");
        assert!(!note_for("dw-1", &project(None), now, None, &[]).contains("the person chose"));
        assert!(plain.contains("do not call desk_card for this task") && !plain.contains(" in English"), "{plain}");
        assert!(!plain.contains("goes on with the talk"), "a task that follows none: {plain}");
        // The re-check of 11.12, N41: a follow-up is a task of its own, and the agent is told the ended one's id takes
        // no calls.
        let follows = note_for("dw-2", &Asked { after: Some("dw-1".into()), ..Asked::default() }, now, None, &[]);
        assert!(
            follows.contains("goes on with the talk of the task dw-1, which has ended")
                && follows.contains("Call DuoWave's tools with dw-2, never dw-1"),
            "{follows}"
        );
        assert!(note_for("dw-1", &Asked { show: Some("speaker".into()), ..Asked::default() }, now, None, &[])
            .contains("said aloud on the speaker"));
        // Finding 21: the simple agent's web tools are DuoWave's, named; with none it answers from memory, and says so.
        let none = note_for("dw-1", &Asked::default(), now, Some(&[]), &[]);
        assert!(none.contains("You have no web search tool") && none.contains("answer from memory"), "{none}");
        let some = note_for("dw-1", &Asked::default(), now, Some(&["tavily_tavily-search".to_string()]), &[]);
        assert!(some.ends_with("Your web tools: tavily_tavily-search; use them for fresh facts."), "{some}");
    }

    /// Section 16 of docs/plans/task-threads.md: one rule by the kinds of answers that are switched on, in every mix of
    /// them. It names each once, tells which ones are off, and leaves no word of the rule without them.
    #[test]
    fn a_task_is_told_one_rule_for_the_kind_of_its_answer() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::agent_skills::SkillStore::new(Some(dir.path().join("skills")), || None);
        let note = |asked: &Asked| note_for("dw-1", asked, 0, None, &store.answers());
        let kinds = ["card", "page", "table", "pdf", "widget", "window", "media"];
        let names = [
            "duowave-cards",
            "duowave-pages",
            "duowave-tables",
            "duowave-pdf",
            "duowave-widgets",
            "duowave-windows",
            "duowave-show",
        ];
        assert_eq!(store.answers().iter().map(|skill| skill.name.as_str()).collect::<Vec<_>>(), names);
        for mix in 0..128_usize {
            let on = |at: usize| mix & (1 << at) != 0;
            for (at, name) in names.iter().enumerate() {
                store.switch(name, on(at)).unwrap();
            }
            let note = note(&Asked::default());
            for (at, name) in names.iter().enumerate() {
                assert_eq!(note.matches(&format!("(skill {name})")).count(), usize::from(on(at)), "{mix}: {name}");
            }
            assert_eq!(note.contains(IN_WORDS), mix == 0, "{mix}: with none, as it was");
            let off: Vec<&str> = (0..7).filter(|at| !on(*at)).map(|at| kinds[at]).collect();
            let said =
                note.split("only when they ask for it by name: ").nth(1).map(|rest| rest.split('.').next().unwrap());
            assert_eq!(said, (mix != 0 && !off.is_empty()).then(|| off.join(", ")).as_deref(), "{mix}");
            // Cards switched off: no other line of the note asks for one.
            assert_eq!(note.contains("When the result is things, numbers or a file"), on(0), "{mix}");
        }
        let aloud = note(&Asked { show: Some("speaker".into()), ..Asked::default() });
        assert!(aloud.contains(IN_WORDS) && !aloud.contains("What kind of answer"), "it is said aloud: {aloud}");
    }

    /// A task's memory (docs/plans/task-threads.md, section 4): the chat's words before it go into the note of an agent
    /// that may read the home's chats, and of no other; an agent that holds nothing of the task gets its talk, one that
    /// holds its last run gets what came since.
    #[tokio::test]
    async fn a_task_comes_with_what_was_said_of_it() {
        use crate::talk::system::Memory;
        let memory = Memory {
            before: Some("Person: какие музеи есть\nDuoWave: Музей плитки.".into()),
            talk: Some("[This task began earlier] Person: сделай страницу".into()),
            since: Some("[Said in this task after your last answer] Person: сколько разделов".into()),
        };
        let texts = |asked: &Value| -> Vec<(String, String)> {
            let messages = asked["messages"].as_array().unwrap();
            let of = |message: &Value, key: &str| message[key].as_str().unwrap_or_default().to_string();
            messages.iter().map(|message| (of(message, "role"), of(message, "content"))).collect()
        };
        for own in [true, false] {
            let bench = bench_with(own, None).await;
            let project = crate::talk::system::StartProject {
                title: "Поездка".into(),
                made: vec!["«hotels», file, version 1 [results:r-1]".into()],
                ..Default::default()
            };
            let start = |after: Option<String>| Start {
                task: "крупнее заголовок".into(),
                memory: memory.clone(),
                project: Some(project.clone()),
                after,
                ..Start::default()
            };
            // A run it does not hold: the hub stopped since.
            let seen = bench.agent.start(start(Some("dw-gone".into()))).await.unwrap();
            until("asked", || locked(&bench.pretend.asked).len() == 1).await;
            let first = texts(&locked(&bench.pretend.asked)[0]);
            assert_eq!(first[0].1.contains("Person: какие музеи есть"), own, "the right to read the chats");
            assert!(first[0].1.contains("in the project «Поездка»"), "{}", first[0].1);
            let made =
                "Made in this project before this task, the newest first: «hotels», file, version 1 [results:r-1].";
            assert_eq!(first[0].1.contains(made), own, "the same right: {}", first[0].1);
            assert!(!first[0].1.contains("dw-gone"), "it holds no such talk: {}", first[0].1);
            let said: Vec<&str> = first[1..].iter().map(|(_, text)| text.as_str()).collect();
            assert_eq!(said, [memory.talk.as_deref().unwrap(), "крупнее заголовок"]);

            until("ended", || bench.agent.result(&seen.id).now_or_never().flatten().is_some()).await;
            bench.agent.start(start(Some(seen.id.clone()))).await.unwrap();
            until("asked again", || locked(&bench.pretend.asked).len() == 2).await;
            let next = texts(&locked(&bench.pretend.asked)[1]);
            assert!(next[0].1.contains(&seen.id), "it goes on with that talk");
            let roles: Vec<&str> = next.iter().map(|(role, _)| role.as_str()).collect();
            assert_eq!(roles, ["system", "user", "user", "assistant", "user", "user"]);
            assert_eq!(
                (next[4].1.as_str(), next[5].1.as_str()),
                (memory.since.as_deref().unwrap(), "крупнее заголовок")
            );
        }
    }

    /// «Стоп» closes the stream: the work ends as stopped, and no line goes to the phone for it.
    #[tokio::test]
    async fn a_stop_ends_the_work_and_the_phone_hears_nothing() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let seen = bench.agent.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        bench.agent.stop(&seen.id).await.unwrap();
        until("stopped", || bench.agent.result(&seen.id).now_or_never().flatten().is_some()).await;
        let status = bench.agent.status(&seen.id).await.unwrap();
        assert_eq!((status.state, status.line), (SystemState::Stopped, None), "nothing more to say of it");
        assert!(bench.agent.stop(&seen.id).await.is_err(), "an ended work does not stop again");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(bench.sent.lock().unwrap().is_empty(), "no news for the phone");
    }

    /// The hub's own stop closes the runs at once: the talk has closed before it, so the work is not over, and no line
    /// about a lost agent goes to the phone.
    #[tokio::test]
    async fn the_hubs_stop_cuts_a_run_and_ends_no_work() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let task = locked(&bench.agent.turns).keys().next().cloned().unwrap();
        bench.layer.close();
        bench.agent.leave();
        until("the run is closed", || bench.agent.result(&task).now_or_never().flatten().is_some()).await;
        assert_eq!(bench.agent.status(&task).await.unwrap().state, SystemState::Interrupted);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(bench.sent.lock().unwrap().is_empty(), "no news for the phone");
        assert!(bench.layer.works.all(None, None).iter().all(|work| work.going()));
    }

    /// «Пауза» stops the agent's turn; «Продолжить» gives the same work a new turn after it, with the talk so far and
    /// «go on» — the work is going with something on it, and its answer ends it once (the hand check of 11.12,
    /// finding 27: the resumed work stood with nothing on it until it was settled «прервана»).
    #[tokio::test]
    async fn a_paused_agent_work_goes_on_in_a_new_turn_of_the_same_work() {
        let bench = bench().await;
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the turn is the work's thing", || {
            work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let paused = bench.layer.pause_work(&work().unwrap().id, "person:admin", false).unwrap();
        let first = paused.target.clone().unwrap().split_once('/').unwrap().1.to_string();
        until("the turn stopped", || bench.agent.result(&first).now_or_never().flatten().is_some()).await;
        assert!(work().unwrap().state.paused(), "the stopped turn does not end the paused work");

        *locked(&bench.pretend.hold) = None;
        let resumed = bench.layer.resume_work(&paused.id, "person:admin").unwrap();
        assert_eq!((resumed.id.as_str(), resumed.going()), (paused.id.as_str(), true));
        until("the agent is asked again", || locked(&bench.pretend.asked).len() == 2).await;
        let again = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let said: Vec<&str> = again.iter().skip(1).map(|message| message["content"].as_str().unwrap()).collect();
        assert_eq!(said[0], "найди билеты", "the talk so far");
        assert!(said.last().unwrap().starts_with("Продолжай работу с того места"), "{said:?}");
        // Its tools were refused while it stood: the note says they work again (fix 16 of the recheck of 21.12).
        assert!(said.last().unwrap().contains("Инструменты DuoWave для этой задачи снова работают"), "{said:?}");
        until("the work ends", || work().is_some_and(|work| !work.going())).await;
        let ended = work().unwrap();
        assert_eq!(ended.id, paused.id, "the same work");
        let line = ended.result.as_ref().map(|result| result.line.as_str()).unwrap_or_default();
        assert!(line.starts_with("Смотрю цены."), "its answer, not «прервана»: {ended:?}");
        assert_ne!(ended.target, paused.target, "its thing is the new turn");
        assert_eq!(bench.layer.works.all(None, None).len(), 1, "no new record beside it");
        drop(hold);
    }

    /// While a work is held, its agent's calls for it are refused with words that tell it to stop and wait for a new
    /// turn, and the work takes none of them (layer 1 of docs/plans/continuous-talk-b9-fixes.md; 20.12: works 592 and
    /// 610 went on planning and asking after «стоп»).
    #[tokio::test]
    async fn a_held_agent_work_refuses_its_agents_calls() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the turn is the work's thing", || {
            work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let held = bench.layer.pause_work(&work().unwrap().id, "person:admin", false).unwrap();
        let task = held.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        bench.home.set_talk(&bench.layer);
        let hermes = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let late = [
            ("task_plan", json!({ "task": task, "entries": ["Найти билеты", "Показать карточку"] })),
            ("task_step", json!({ "task": task, "line": "смотрю цены" })),
            ("ask_yes_no", json!({ "task": task, "question": "Брать поезд?" })),
            ("task_place", json!({ "task": task, "request": "Добавить часы работы" })),
        ];
        for (tool, args) in late {
            let refused = bench.home.call(&hermes, tool, args.as_object().unwrap()).await.unwrap_err();
            assert!(refused.contains("на паузу") && refused.contains(&task), "{tool}: {refused}");
        }
        // Over MCP the refusal is the tool's words, not its error (fix 16 of the recheck of 21.12: three refusals of
        // a held task made Hermes pause the whole line, «rejected the last 3 calls… Paused for ~59s», and the resumed
        // task found every tool closed with no words). A call that fails stays an error.
        let plan = json!({ "name": "task_plan", "arguments": { "task": task, "entries": ["Найти билеты"] } });
        let answered = super::super::home_line::tool_call(&bench.home, &hermes, &plan).await;
        let words = answered["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(answered["isError"], json!(false), "{answered}");
        assert!(words.contains("на паузу") && words.contains(&task), "{words}");
        let unknown = json!({ "name": "no_such_tool", "arguments": {} });
        let failed = super::super::home_line::tool_call(&bench.home, &hermes, &unknown).await;
        assert_eq!(failed["isError"], json!(true), "{failed}");
        let held = bench.layer.works.get(&held.id).unwrap();
        assert!(held.state.paused(), "still held");
        assert_eq!((held.plan.as_ref(), held.question.as_ref()), (None, None), "the held work takes none of it");

        // The mark of words the person gave before the hold is taken, once, and its agent told to stop all the same
        // (finding 55 of the same plan: «Учтено» came 2 s after «стоп» and was lost).
        bench.layer.works.update(&held.id, |work| {
            work.notes.push(crate::talk::works::Note {
                text: "добавь часы работы".into(),
                at: 1,
                origin: admin(),
                read_at: Some(1),
                request: None,
                n: None,
            })
        });
        let place = json!({ "task": task, "request": "Добавить часы работы" });
        let placed = bench.home.call(&hermes, "task_place", place.as_object().unwrap()).await.unwrap();
        assert!(placed.starts_with("placed as step 1") && placed.contains("на паузу"), "{placed}");
        let held = bench.layer.works.get(&held.id).unwrap();
        assert!(held.state.paused() && held.plan.is_some_and(|plan| plan.entries.len() == 1));
        let again = bench.home.call(&hermes, "task_place", place.as_object().unwrap()).await.unwrap_err();
        assert!(again.contains("на паузу"), "nothing waits for a mark now: {again}");
    }

    /// Two works on one agent (layer 3 of docs/plans/continuous-talk-b9-fixes.md; 20.12: works 591 and 592, 612 and
    /// 613): every call is found by its own task, never by the agent. With one of them held, none of its calls reaches
    /// the other: a question with its task is refused, the bench refuses the call that would make a thing for it, and a
    /// question that names no task is asked to name it, as the held agent may be the caller. A line said for the going
    /// task is that work's answer, not the agent's news; an id no work has is refused as ended.
    #[tokio::test]
    async fn two_works_on_one_agent_each_call_finds_its_own_work() {
        use crate::plugins::workshop::bench::BenchTasks;
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "сделай виджет").unwrap();
        until("the agent is asked again", || locked(&bench.pretend.asked).len() == 2).await;
        let layer = bench.layer.clone();
        let of =
            move |words: &str| {
                layer.works.all(None, None).into_iter().find(|work| {
                    work.brief.contains(words) && work.target.as_deref().is_some_and(|at| at.contains("/dw-"))
                })
            };
        until("both turns are their works' things", || of("билеты").is_some() && of("виджет").is_some()).await;
        let (tickets, widget) = (of("билеты").unwrap(), of("виджет").unwrap());
        let task =
            |work: &crate::talk::works::Work| work.target.as_deref().unwrap().split_once('/').unwrap().1.to_string();
        let (tickets_task, widget_task) = (task(&tickets), task(&widget));
        bench.home.set_talk(&bench.layer);
        let hermes = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };

        // Both going: each task finds its own work; a line said for one is its answer.
        assert_eq!(bench.home.work_of(&hermes, Some(&widget_task)), Ok(Some(widget.id.clone())));
        let (key, why) = bench.home.path_of(&hermes, Some(&tickets_task));
        assert_eq!((key, why), (crate::inbox::keys::work(&tickets.id), crate::outbox::Why::Asked));

        // The widget held: its calls are refused, and the tickets work takes none of them.
        bench.layer.pause_work(&widget.id, "person:admin", false).unwrap();
        let refused = bench.home.work_of(&hermes, Some(&widget_task)).unwrap_err();
        assert!(refused.contains("на паузу") && refused.contains(&widget_task), "{refused}");
        let asked = json!({ "task": widget_task, "question": "Какой цвет взять?" });
        let refused = bench.home.call(&hermes, "ask_yes_no", asked.as_object().unwrap()).await.unwrap_err();
        assert!(refused.contains("на паузу"), "{refused}");
        let unnamed = json!({ "question": "Какой цвет взять?" });
        let refused = bench.home.call(&hermes, "ask_yes_no", unnamed.as_object().unwrap()).await.unwrap_err();
        assert!(refused.starts_with("Назовите задачу"), "the held agent may be the caller: {refused}");
        assert_eq!(bench.home.work_of(&hermes, None), Ok(None), "nothing made is tied to the going work");
        let (key, _) = bench.home.path_of(&hermes, None);
        assert_eq!(key, crate::inbox::keys::agent("a1b2c3d4e5f6"), "a line with no task is the agent's own");
        let tickets = bench.layer.works.get(&tickets.id).unwrap();
        assert!(tickets.going() && tickets.question.is_none() && tickets.made.is_empty(), "{tickets:?}");

        // An id no work has, as an earlier turn's after «продолжай»: refused as ended.
        let gone = json!({ "task": "dw-00000000", "line": "смотрю" });
        let refused = bench.home.call(&hermes, "task_step", gone.as_object().unwrap()).await.unwrap_err();
        assert!(refused.contains("больше не идёт") && refused.contains("dw-00000000"), "{refused}");
    }

    /// The simple agent has no computer: its note names the kinds it can make and the page's tool, not a table file nor
    /// a PDF (docs/plans/task-threads.md, section 18). Another agent's note is as it was.
    #[tokio::test]
    async fn the_simple_agents_note_names_a_page_and_no_other_file() {
        let bench = bench().await;
        let dir = tempfile::tempdir().unwrap();
        let store = crate::agent_skills::SkillStore::new(Some(dir.path().join("skills")), || None);
        bench.home.set_skills(&store);
        let note = |agent: &LinkedAgent| agent.messages("dw-1")[0]["content"].as_str().unwrap().to_string();
        let link = AgentLink { id: "f00dfeedbeef".into(), kind: AgentKind::Simple, ..bench.agent.link.clone() };
        let line = bench.home.line_for(&link.id, &link.title);
        let simple = LinkedAgent::new(link, "k-1".into(), line, client(), bench.home.phone(), OwnRulesCell::default());
        let told = note(&simple);
        assert!(told.contains("(skill duowave-pages)") && told.contains("page_save"), "{told}");
        assert!(!told.contains("duowave-tables") && !told.contains("duowave-pdf"), "{told}");
        let told = note(&bench.agent);
        assert!(told.contains("duowave-tables") && !told.contains("page_save"), "{told}");
    }

    /// «Кто ведёт» and the hand-over read one list (the hand check of 11.12, finding 28): a work with no folder goes to
    /// another agent of «Кто берёт задачи» — the hub's simple agent among them — as a new work with the brief, in the
    /// same course; a taker it cannot reach is refused by its title, never a bare id.
    #[tokio::test]
    async fn a_work_with_no_folder_is_handed_to_another_agent_of_the_list() {
        let bench = bench().await;
        bench.agent.takes.store(true, std::sync::atomic::Ordering::Relaxed);
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let simple = AgentLink {
            id: "f00dfeedbeef".into(),
            address: bench.agent.link.address.clone(),
            model: "hermes-agent".into(),
            kind: AgentKind::Simple,
            title: "Простой агент".into(),
            names: Vec::new(),
            created_at: now_iso(),
            own: false,
            takes: false,
            door: false,
        };
        let line = bench.home.line_for(&simple.id, &simple.title);
        let other = LinkedAgent::new(simple, "k-1".into(), line, client(), bench.home.phone(), OwnRulesCell::default());
        bench.home.front(other.clone());

        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let left = bench.layer.works.all(None, None).into_iter().next().unwrap();
        let takers: Vec<(String, String)> =
            bench.layer.takers_of(&left).into_iter().map(|taker| (taker.id, taker.title)).collect();
        assert_eq!(
            takers,
            [("agent-f00dfeedbeef".to_string(), "Простой агент".to_string())],
            "not itself while it goes"
        );

        let said = bench.layer.hand(admin(), &left.id, Some("agent-f00dfeedbeef"), false).await.unwrap();
        assert_eq!(said, "Передала Простой агент: «Найди билеты». Здесь работу остановила.");
        let works = bench.layer.works.all(None, None);
        let next = works.iter().find(|work| work.system.as_deref() == Some("agent-f00dfeedbeef")).unwrap();
        assert_eq!((next.from_work.as_deref(), &next.course), (Some(left.id.as_str()), &left.course), "after it");
        until("the left work stops", || bench.layer.works.get(&left.id).is_some_and(|work| !work.going())).await;
        until("the other agent is asked", || locked(&bench.pretend.asked).len() == 2).await;
        let brief = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().last().unwrap()["content"].clone();
        assert!(brief.as_str().unwrap().contains("найди билеты"), "the brief carries the task: {brief}");

        // The left agent had not heard the stop between two of its steps (the hand check of 11.12, N35: a plan of
        // work 377 five seconds after its handoff): whatever it calls for its task is refused with words that tell
        // it to stop, and the left work takes none of it.
        bench.home.set_talk(&bench.layer);
        let left = bench.layer.works.get(&left.id).unwrap();
        let task = left.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        assert!(task.starts_with("dw-"), "{task}");
        let hermes = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let late = [
            ("task_plan", json!({ "task": task, "entries": ["Найти билеты", "Показать карточку"] })),
            ("task_step", json!({ "task": task, "line": "смотрю цены" })),
            ("show_card", json!({ "task": task, "title": "Билеты", "text": "Два поезда." })),
        ];
        for (tool, args) in late {
            let refused = bench.home.call(&hermes, tool, args.as_object().unwrap()).await.unwrap_err();
            assert!(refused.contains("больше не идёт") && refused.contains(&task), "{tool}: {refused}");
        }
        let left = bench.layer.works.get(&left.id).unwrap();
        assert_eq!((left.plan.as_ref(), left.card.as_ref()), (None, None), "the left work takes none of it");
        assert_eq!(left.state, crate::talk::works::WorkState::Stopped);

        // One that cannot take it now is named by its title.
        bench.agent.takes.store(false, std::sync::atomic::Ordering::Relaxed);
        let refused = bench.layer.hand(admin(), &next.id, Some("agent-a1b2c3d4e5f6"), false).await.unwrap_err();
        let said = refused.for_person(crate::talk::pack::of("ru"));
        assert_eq!(said, "Системы «Hermes» нет.");
    }

    /// A project's work tells the agent its project and its folder (the hand check of 11.12, finding 29: the agent
    /// wrote «план-переезда.md» into a folder of its own, named for another project). The built-in agent's machine
    /// shares the projects: the folder named is where it sees it, and a file written there is in the project's
    /// folder. An agent elsewhere is told the project and to give its file by show_card.
    #[tokio::test]
    async fn a_projects_work_names_its_project_and_its_folder_to_the_agent() {
        for own in [true, false] {
            let db = Arc::new(crate::storage::Db::memory());
            let bench = bench_on(own, None, Some(db.clone())).await;
            let chat = crate::talk::chat::Chat::new(db, EventBus::new(), bench.layer.clone(), None);
            let folder = Some("Projects/Проверка доски");
            let project =
                crate::talk::threads::create_project(chat.db(), "u-1", "Проверка доски", folder, now_ms()).unwrap();
            let origin = admin().in_thread(Some(project.id.clone()));
            bench
                .layer
                .start_anywhere(origin, "agent-a1b2c3d4e5f6", "напиши в папку проекта файл план-переезда.md")
                .unwrap();
            until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
            let note =
                locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap_or_default().to_string();
            assert!(note.contains("This task is in the project «Проверка доски»"), "{note}");
            let place = "/opt/data/DuoWave/Projects/Проверка доски";
            if own {
                assert!(note.contains(&format!("Its folder is {place}: write the files")), "{note}");
                let written = super::super::agent_media::machine_address(&format!("{place}/план-переезда.md"));
                assert_eq!(
                    written.map(|address| address.as_str().to_string()).as_deref(),
                    Some("files/project/Проверка доски/план-переезда.md"),
                    "a file written there is in the project's folder"
                );
            } else {
                assert!(!note.contains(place) && note.contains("give a file the task makes with show_card"), "{note}");
            }
        }
    }

    /// The built-in agent's machine changed mid-task: the work ends as stopped with that line, the connection stays.
    #[tokio::test]
    async fn an_interrupted_work_ends_with_its_reason() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let seen = bench.agent.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        assert_eq!(bench.agent.interrupt("Машину агента сменили во время задачи."), 1);
        until("stopped", || bench.agent.result(&seen.id).now_or_never().flatten().is_some()).await;
        let status = bench.agent.status(&seen.id).await.unwrap();
        assert_eq!(
            (status.state, status.line.as_deref()),
            (SystemState::Stopped, Some("Машину агента сменили во время задачи."))
        );
        assert_eq!(bench.agent.interrupt("again"), 0, "nothing going");
        assert!(!bench.agent.off.is_cancelled(), "still connected");
    }

    /// An agent whose door does not answer is not offered after its check, and a task given to it is refused in
    /// words at once; one that answers stays offered.
    #[tokio::test]
    async fn an_agent_that_does_not_answer_is_not_there_and_says_so() {
        let bench = bench().await;
        assert!(bench.agent.present(), "not checked yet: there");
        until("its check done", || locked(&bench.agent.seen).is_some()).await;
        assert!(bench.agent.present(), "it answered");
        let mut link = bench.agent.link.clone();
        link.address = "http://127.0.0.1:9".into();
        let line = bench.home.line_for(&link.id, &link.title);
        let waits = Waits { silence: None, approval: APPROVAL_WAIT };
        let gone =
            LinkedAgent::made(link, "k-1".into(), line, client(), bench.home.phone(), waits, OwnRulesCell::default());
        assert!(gone.present(), "not checked yet: there");
        until("its check done", || locked(&gone.seen).is_some()).await;
        assert!(!gone.present());
        let refused = gone.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap_err();
        assert_eq!(refused.why, "Hermes сейчас не отвечает.");
    }

    /// The hub's own simple agent does not wait for the hub's door to open.
    #[tokio::test]
    async fn the_simple_agent_is_there_from_the_start() {
        let bench = bench().await;
        let mut link = bench.agent.link.clone();
        (link.kind, link.address) = (AgentKind::Simple, "http://127.0.0.1:9".into());
        let line = bench.home.line_for(&link.id, &link.title);
        let waits = Waits { silence: None, approval: APPROVAL_WAIT };
        let simple =
            LinkedAgent::made(link, "k-1".into(), line, client(), bench.home.phone(), waits, OwnRulesCell::default());
        simple.saw(false);
        assert!(simple.present());
    }

    /// Hermes keeps its stream alive: this long with not a byte, it is gone, and the work ends in words.
    #[tokio::test]
    async fn a_silent_hermes_ends_its_work_in_words() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let link = bench.agent.link.clone();
        let line = bench.home.line_for(&link.id, &link.title);
        let quick = LinkedAgent::made(
            link,
            "k-1".into(),
            line,
            client(),
            bench.home.phone(),
            Waits { silence: Some(Duration::from_millis(300)), approval: APPROVAL_WAIT },
            OwnRulesCell::default(),
        );
        let seen = quick.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap();
        until("it ends", || quick.result(&seen.id).now_or_never().flatten().is_some()).await;
        let status = quick.status(&seen.id).await.unwrap();
        assert_eq!((status.state, status.line.as_deref()), (SystemState::Failed, Some("Агент молчит 15 минут.")));
        let outcome = quick.result(&seen.id).await.unwrap();
        assert!(outcome.more.is_some_and(|more| more.contains("Смотрю цены")), "what came is kept");
    }

    /// A connection: a key with the agent's grants only, its agent's key in the secrets, its place in the setting, its
    /// system in the registry, the snippet with the home line's address once. The same address again takes the old
    /// one's place; «Отключить» revokes the key and leaves nothing; the start binds what is kept.
    #[tokio::test]
    async fn a_connection_keeps_a_key_a_secret_and_a_place_and_leaves_nothing_when_gone() {
        let pretend = Pretend { key: "k-1".into(), ..Pretend::default() };
        *locked(&pretend.models) = Some(json!({ "data": [{ "id": "hermes-agent", "owned_by": "hermes" }] }));
        let address = serve(pretend).await;
        let db = Arc::new(crate::storage::Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let keys = crate::access::ApiKeysService::new(db, events);
        let systems = Systems::new();
        let home = HomeLine::new(
            systems.clone(),
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        let links = AgentLinks::new(home.clone(), settings.clone(), secrets.clone(), 7780);
        links.set_box_hosts(Arc::new(|| vec![("wsl".to_string(), "172.27.240.1".to_string())]));

        let wrong = links.connect(&keys, None, &address, "nope", None).await.unwrap_err();
        assert_eq!((wrong.status, wrong.message.as_str()), (StatusCode::UNPROCESSABLE_ENTITY, "Ключ не подходит."));
        assert!(keys.list().unwrap().is_empty(), "no key for a check that failed");

        let connected = links.connect(&keys, None, &format!("{address}/v1/"), "k-1", None).await.unwrap();
        assert_eq!(connected.line, "Hermes отвечает.");
        assert_eq!(connected.link.address, address, "kept bare");
        let id = connected.link.id.clone();
        let made = keys.list().unwrap().into_iter().find(|key| key.id == id).unwrap();
        assert_eq!(
            made.grants,
            [
                "agent.say",
                "agent.ask",
                "agent.notify",
                "agent.desk",
                "agent.model",
                "agent.servers",
                "agent.timers",
                "agent.memory"
            ]
        );
        assert_eq!(secrets.get(&secret_id(&id)).as_deref(), Some("k-1"));
        assert_eq!(links.links().len(), 1);
        assert!(systems.get(&format!("agent-{id}")).is_some_and(|system| system.can().anywhere && !system.can().build));
        let snippet = connected.snippet.unwrap();
        assert_eq!(snippet.url, "http://127.0.0.1:7780/mcp/home");
        assert!(keys.verify(&snippet.token).is_some_and(|principal| principal.id == id), "the token is the key");
        assert!(snippet.hermes.contains(&format!("Authorization: \"Bearer {}\"", snippet.token)));
        assert!(snippet.openclaw.contains("\"transport\": \"streamable-http\""));
        let boxes: Vec<(&str, &str)> = snippet.boxes.iter().map(|b| (b.place.as_str(), b.url.as_str())).collect();
        assert_eq!(
            boxes,
            [("docker", "http://host.docker.internal:7780/mcp/home"), ("wsl", "http://172.27.240.1:7780/mcp/home"),],
            "an agent here may run in Docker or WSL, where 127.0.0.1 is the box itself"
        );

        // The same address again: the new connection takes the old one's place.
        let again = links.connect(&keys, None, &address, "k-1", None).await.unwrap();
        assert_ne!(again.link.id, id);
        assert!(keys.verify(&snippet.token).is_none(), "the old key is revoked");
        assert!(secrets.get(&secret_id(&id)).is_none());
        assert!(systems.get(&format!("agent-{id}")).is_none());
        assert_eq!(links.links().len(), 1);

        // After a restart, what is kept is bound again.
        let restarted = Systems::new();
        let home_again = HomeLine::new(
            restarted.clone(),
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        AgentLinks::new(home_again, settings.clone(), secrets.clone(), 7780).bind_all();
        assert!(restarted.get(&again.link.system).is_some());

        // «Брать задачи» (docs/plans/agent-first.md, §4): the key's grants follow, with no new connection.
        let grants = |id: &str| keys.list().unwrap().into_iter().find(|key| key.id == id).unwrap().grants;
        let system = || systems.get(&again.link.system).unwrap();
        assert!(!system().can().takes && !grants(&again.link.id).iter().any(|grant| grant == "agent.works"));
        let view = links.set_takes(&keys, None, &again.link.id, true).unwrap();
        assert!(view.takes && system().can().takes);
        let given = grants(&again.link.id);
        assert!(given.iter().any(|grant| grant == "agent.works") && !given.iter().any(|grant| grant == "agent.build"));
        assert!(links.has_all_grants(&keys, &again.link.id));
        links.set_takes(&keys, None, &again.link.id, false).unwrap();
        assert!(!system().can().takes && grants(&again.link.id).len() == GRANTS.len());

        links.disconnect(&keys, None, &again.link.id).unwrap();
        assert!(links.links().is_empty() && secrets.get(&secret_id(&again.link.id)).is_none());
        assert!(systems.get(&again.link.system).is_none());
        assert!(keys.list().unwrap().iter().all(|key| key.revoked));
        let gone = links.disconnect(&keys, None, &again.link.id).unwrap_err();
        assert_eq!(gone.status, StatusCode::NOT_FOUND);

        // DuoWave's own agent builds at the Workshop's bench too (docs/plans/widgets-apps.md, §10): its key has the
        // right, and a key of it made before lacks a grant, so it connects anew.
        let own = links.connect_own(&keys, &address, "k-1").await.unwrap();
        let made = keys.list().unwrap().into_iter().find(|key| key.id == own.link.id).unwrap();
        assert!(made.grants.iter().any(|grant| grant == "agent.build"), "{:?}", made.grants);
        assert!(links.has_all_grants(&keys, &own.link.id));
        assert!(systems.get(&own.link.system).is_some_and(|system| system.can().build && system.can().takes));
        assert!(made.grants.iter().any(|grant| grant == "agent.works"), "the built-in agent takes tasks");
        assert!(links.set_takes(&keys, None, &own.link.id, false).is_err(), "always");
        let older =
            keys.create(json!({ "name": "Агент", "grants": GRANTS }).as_object().expect("an object"), None).unwrap();
        let mut kept = links.links();
        kept[0].id = older.key.id.clone();
        settings.set(&AGENT_LINKS, &kept, None).unwrap();
        assert!(!links.has_all_grants(&keys, &older.key.id), "an own agent's key without agent.build");
    }

    /// Hermes asks to allow a command: the work's question with a sheet that shows the command. A «да» by voice does not
    /// allow what is not on the screen, a tap does, and the answer goes to the run's approval.
    #[tokio::test]
    async fn hermes_asks_to_allow_a_command_and_a_voice_allows_only_what_is_seen() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let asked = json!({ "run_id": "chatcmpl-9", "request_id": "r9", "command": "rm -rf build",
            "description": "recursive delete", "choices": ["once", "session", "deny"] });
        locked(&bench.pretend.before).push(format!("event: approval.request\ndata: {asked}\n\n"));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "почисти сборку").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the question", || work().and_then(|work| work.question).is_some()).await;
        let question = work().unwrap().question.unwrap();
        assert_eq!(question.text, "Hermes хочет выполнить команду. Разрешить?");
        assert_eq!(question.danger, Some(crate::core::danger::Danger::Command));
        let sheet = question.sheet.expect("the command's sheet");
        assert_eq!(
            (sheet["head"].as_str(), sheet["icon"].as_str()),
            (Some("Hermes хочет выполнить команду"), Some("command"))
        );
        assert_eq!(sheet["code"], "rm -rf build", "the command itself, not the words about it: {sheet}");
        assert_eq!(sheet["facts"], json!([["Агент", "Hermes"], ["Почему спрашивает", "recursive delete"]]));
        let id = work().unwrap().id;
        let mut by_voice = admin().from_place(crate::core::danger::Place::COMPUTER_VOICE);
        by_voice.via = crate::talk::Via::Voice;
        let kind = crate::talk::asked::Kind::Permission;
        let said = bench.layer.answer(by_voice, &id, kind, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(said, "Вот вопрос. Скажите ещё раз.");
        assert!(locked(&bench.pretend.approved).is_empty());
        // A tap in the panel: the same answer, not by voice.
        let said = bench.layer.answer(admin(), &id, kind, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(said, "Разрешаю.");
        until("the approval", || !locked(&bench.pretend.approved).is_empty()).await;
        let approved = locked(&bench.pretend.approved)[0].clone();
        assert_eq!(approved, ("chatcmpl-9".to_string(), json!({ "choice": "once", "request_id": "r9" })));
    }

    /// What the agent did on the way is in the work's course: the tools of its run, the command it asked about in the
    /// question itself, and the refusal of it.
    #[tokio::test]
    async fn the_agents_steps_are_in_the_works_course_with_what_was_not_allowed() {
        use crate::course::{self, kinds, Filter};
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(false, None, Some(db.clone())).await;
        let tool = json!({ "tool": "web_search", "label": "музеи Лиссабона", "toolCallId": "c1", "status": "running" });
        *locked(&bench.pretend.before) =
            vec![format!("event: hermes.tool.progress\ndata: {tool}\n\n"), asks_to_run("r1", "rm -rf build")];
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "собери страницу").unwrap();
        let layer = bench.layer.clone();
        let work = move || layer.works.all(None, None).into_iter().next();
        until("the question", || work().and_then(|work| work.question).is_some()).await;
        let id = work().unwrap().id;
        let kind = crate::talk::asked::Kind::Permission;
        bench.layer.answer(admin(), &id, kind, false, crate::talk::ready::Answer::No).await;
        let steps = || {
            course::flush(&db);
            let filter = Filter { work: Some(id.clone()), ..Filter::default() };
            course::read(&db, &filter).unwrap().into_iter().map(|stored| stored.event).collect::<Vec<_>>()
        };
        until("the refusal", || steps().iter().any(|event| event.kind == kinds::STEP_DENIED)).await;
        let steps = steps();
        let of = |kind: &str| steps.iter().find(|event| event.kind == kind).unwrap();
        assert_eq!(of(kinds::STEP_TOOL).text.as_deref(), Some("fetch музеи Лиссабона"));
        assert_eq!(of(kinds::STEP_TOOL).field("name"), Some("web_search"));
        assert_eq!(of(kinds::WORK_QUESTION).field("code"), Some("rm -rf build"));
        assert_eq!(of(kinds::STEP_DENIED).field("command"), Some("rm -rf build"));
    }

    /// The hand check of 23.12: nobody answered the agent's question about its command, and after five minutes of its
    /// own it went on without the step and ended «Готово». With no answer in the person's time the run is closed, the
    /// question is kept and the work waits for them; a yes given later lets that very command through with no second
    /// question, and another command asks.
    #[tokio::test]
    async fn an_approval_nobody_answered_waits_for_the_person_and_a_late_yes_allows_that_command() {
        let bench = bench_in_a_hurry(Duration::from_millis(300)).await;
        locked(&bench.pretend.pieces).clear();
        *locked(&bench.pretend.before) = vec![asks_to_run("r1", "make deploy")];
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "выложи сайт").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the question", || work().and_then(|work| work.question).is_some()).await;
        until("the work waits", || work().is_some_and(|work| work.state.paused())).await;
        let held = work().unwrap();
        assert!(held.question.as_ref().is_some_and(crate::talk::works::Question::kept), "{:?}", held.question);
        assert!(locked(&bench.pretend.approved).is_empty(), "its run was closed, not refused");
        until("the run's end", || locked(&bench.agent.turns).values().all(|turn| !turn.going)).await;
        assert!(work().unwrap().question.is_some(), "the end of the run that asked is not the question's");

        // The next run asks once the hub knows it as this work's: a real agent thinks before its first command.
        let first = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.first) = Some(first.clone());
        *locked(&bench.pretend.before) = vec![asks_to_run("r2", "make deploy"), asks_to_run("r3", "make clean")];
        let answered = bench.layer.answer_work(admin(), &held.id, crate::talk::ready::Answer::Yes).await;
        assert!(answered.is_some());
        until("the next run", || {
            work().and_then(|work| work.target).is_some_and(|target| Some(&target) != held.target.as_ref())
        })
        .await;
        first.notify_one();
        until("the command goes through", || !locked(&bench.pretend.approved).is_empty()).await;
        let once = json!({ "choice": "once", "request_id": "r2" });
        assert_eq!(locked(&bench.pretend.approved)[0], ("chatcmpl-r2".to_string(), once));
        let command = || work()?.question?.sheet?["code"].as_str().map(str::to_string);
        until("another command asks", || command().as_deref() == Some("make clean")).await;
        assert_eq!(locked(&bench.pretend.approved).len(), 1);
    }

    /// The bench with an agent whose run waits for the word to end, and its key.
    async fn bench_that_waits() -> (Bench, Arc<tokio::sync::Notify>, crate::core::identity::Principal) {
        let bench = bench_in_a_hurry(APPROVAL_WAIT).await;
        let hold = locked(&bench.pretend.hold).clone().unwrap();
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        (bench, hold, key)
    }

    fn work_of(bench: &Bench) -> Option<crate::talk::works::Work> {
        let all = bench.layer.works.all(None, None).into_iter();
        all.filter(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6")).max_by_key(|work| work.started_at)
    }

    fn run_of(bench: &Bench) -> Option<String> {
        let target = work_of(bench)?.target?;
        target.split_once('/').map(|(_, run)| run.to_string()).filter(|run| run.starts_with(OURS))
    }

    /// How far a task came is the agent's to say, with its last `task_step`: the work's state and the first word aloud
    /// follow it. One that says nothing is quoted without «Готово», and a step after the report takes it back.
    #[tokio::test]
    async fn the_end_of_a_task_is_what_the_agent_said_of_it() {
        use crate::talk::works::WorkState;
        let cases: [(&[Option<&str>], &str, WorkState); 5] = [
            (&[Some("ready")], "Готово. Смотрю цены.", WorkState::Done),
            (&[Some("unfinished")], "Сделано не всё. Смотрю цены.", WorkState::Unfinished),
            (&[Some("failed")], "Не получилось. Смотрю цены.", WorkState::Failed),
            (&[], "Смотрю цены.", WorkState::Done),
            (&[Some("failed"), None], "Смотрю цены.", WorkState::Done),
        ];
        for (reports, first, state) in cases {
            let (bench, hold, key) = bench_that_waits().await;
            bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "сравни три ноутбука").unwrap();
            until("its run", || run_of(&bench).is_some()).await;
            let run = run_of(&bench).unwrap();
            for report in reports {
                let mut step = json!({ "task": run, "line": "Смотрю дальше" });
                if let Some(report) = report {
                    step["state"] = json!(report);
                }
                let step = step.as_object().unwrap().clone();
                assert_eq!(bench.home.call(&key, "task_step", &step).await.as_deref(), Ok("noted"));
            }
            let ended = || work_of(&bench).is_some_and(|work| !work.going() && work.result.is_some());
            for _ in 0..300 {
                hold.notify_one();
                if ended() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let work = work_of(&bench).unwrap();
            let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
            assert!(line.starts_with(first), "{reports:?}: {line}");
            assert_eq!(work.state, state, "{reports:?}");
            let fell_short = matches!(state, WorkState::Unfinished | WorkState::Failed);
            until("the phone's line", || !locked(&bench.sent).is_empty()).await;
            assert_eq!(locked(&bench.sent)[0].contains("не закончил"), fell_short, "{:?}", locked(&bench.sent));
        }
    }

    /// The agent's turn ended while the person still thinks over the home's question about its call: their answer is the
    /// home's to hear, which does what waited for it, and the agent goes on in the same task with what came of it.
    #[tokio::test]
    async fn the_homes_question_outlives_the_agents_turn() {
        use crate::dialog::connectors::{LineUse, Mark, ToolContext, ToolContribution};
        use crate::talk::asked::{Kind, Pending};
        struct Asks(Arc<TalkLayer>);
        impl super::super::home_line::SharedTools for Asks {
            fn shared(&self) -> Vec<ToolContribution> {
                let talk = self.0.clone();
                vec![ToolContribution {
                    tool: crate::dialog::llm::LlmTool {
                        name: "home_thing".into(),
                        description: "d".into(),
                        parameters: json!({}),
                    },
                    app: None,
                    permission: String::new(),
                    run: Arc::new(move |_, context: ToolContext| {
                        let mut origin = admin();
                        origin.call = context.told.call().map(str::to_string);
                        let question = Some("Работать в ней?".to_string());
                        talk.asked.ask_from(&origin, "", Kind::Project, Pending { question, ..Pending::default() });
                        Box::pin(async { Ok("asked".to_string()) })
                    }),
                    read_only: false,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                    line: Some(LineUse { grant: crate::core::identity::permissions::AGENT_SCREEN, mark: Mark::Change }),
                }]
            }
        }
        let (bench, hold, key) = bench_that_waits().await;
        let tools = Arc::new(Asks(bench.layer.clone()));
        bench.home.set_connectors(&tools);
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "подготовь среду").unwrap();
        until("its run", || run_of(&bench).is_some()).await;
        let step = json!({ "task": run_of(&bench).unwrap() }).as_object().unwrap().clone();
        let home = bench.home.clone();
        let call = tokio::spawn(async move { home.call(&key, "home_thing", &step).await });
        let asks = || {
            let question = work_of(&bench).and_then(|work| work.question);
            question.is_some_and(|question| question.waits() && question.text == "Работать в ней?")
        };
        until("the person is asked", asks).await;
        // Its harness gave up on the call, and the agent ended its turn with the question open.
        call.abort();
        for _ in 0..300 {
            hold.notify_one();
            if work_of(&bench).is_some_and(|work| !work.going()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let work = work_of(&bench).unwrap();
        assert!(!work.going() && asks(), "the question stays with the task: {work:?}");
        let line = work.result.as_ref().map(|result| result.line.clone()).unwrap_or_default();
        assert!(!line.contains("Готово") && line.contains("Работать в ней?"), "{line}");
        let before = locked(&bench.pretend.asked).len();
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::No).await.is_some());
        until("the agent goes on", || locked(&bench.pretend.asked).len() > before).await;
        let asked = locked(&bench.pretend.asked).last().unwrap()["messages"].to_string();
        assert!(asked.contains("The home, about your earlier call of home_thing"), "{asked}");
        assert!(asked.contains("the person, asked by the home"), "{asked}");
        assert_eq!(work_of(&bench).unwrap().id, work.id, "the same task");
        hold.notify_one();
    }

    /// An agent set to a shorter time of its own denies by itself and goes on: its work is not paused over a question
    /// nobody waits for, and a tap that comes too late ends nothing.
    #[tokio::test]
    async fn an_agent_that_went_on_without_the_answer_is_left_to_its_work() {
        for tapped in [false, true] {
            let wait = if tapped { APPROVAL_WAIT } else { Duration::from_millis(300) };
            let bench = bench_in_a_hurry(wait).await;
            *locked(&bench.pretend.over) = true;
            *locked(&bench.pretend.before) = vec![asks_to_run("r1", "make deploy")];
            let ends = Arc::new(Mutex::new(Vec::new()));
            let into_ends = ends.clone();
            bench.agent.listen(Arc::new(move |_, event| {
                if let SystemEvent::Settled { word, .. } = event {
                    locked(&into_ends).push(word);
                }
            }));
            bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "выложи сайт").unwrap();
            let layer = bench.layer.clone();
            let work = move || {
                layer
                    .works
                    .all(None, None)
                    .into_iter()
                    .find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
            };
            until("the question", || work().and_then(|work| work.question).is_some()).await;
            if tapped {
                let id = work().unwrap().id;
                assert!(bench.layer.answer_work(admin(), &id, crate::talk::ready::Answer::Yes).await.is_some());
            }
            until("the question ends", || !locked(&ends).is_empty()).await;
            let end = if tapped { "failed" } else { "none" };
            assert_eq!(*locked(&ends), [end], "its sheet says that nothing was allowed");
            tokio::time::sleep(Duration::from_millis(50)).await;
            let left = work().unwrap();
            assert!(left.going() && left.question.is_none(), "{left:?}");
        }
    }

    /// A gate of the home line kept past its wait lets the same step through in the work's next run: the yes is the
    /// work's, not the run's that asked, as a hold cuts the run and the work goes on in a new one.
    #[tokio::test]
    async fn a_late_yes_to_a_gate_of_the_line_is_heard_in_the_works_next_run() {
        let bench = bench_in_a_hurry(APPROVAL_WAIT).await;
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "забронируй столик").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        let run = || {
            let target = work()?.target?;
            target.split_once('/').map(|(_, run)| run.to_string()).filter(|run| run.starts_with(OURS))
        };
        until("its run", || run().is_some()).await;
        let first = run().unwrap();
        let ask = |run: &str| {
            let (home, key) = (bench.home.clone(), key.clone());
            let arguments = json!({ "question": "Бронирую столик на семь?", "task": run, "wait": 5,
                "sheet": { "title": "Столик на двоих", "facts": [["Когда", "Суббота, 19:00"]] } });
            let arguments = arguments.as_object().unwrap().clone();
            tokio::spawn(async move { home.call(&key, "ask_yes_no", &arguments).await })
        };
        let asked = ask(&first);
        until("the gate", || work().and_then(|work| work.question).is_some()).await;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(6)).await;
        tokio::time::resume();
        assert_ne!(asked.await.unwrap().as_deref(), Ok("yes"), "nobody answered");
        let held = work().unwrap();
        assert!(held.state.paused() && held.question.as_ref().is_some_and(crate::talk::works::Question::kept));

        assert!(bench.layer.answer_work(admin(), &held.id, crate::talk::ready::Answer::Yes).await.is_some());
        until("its next run", || run().is_some_and(|run| run != first)).await;
        let heard = tokio::time::timeout(Duration::from_secs(4), ask(&run().unwrap())).await.expect("answered at once");
        assert_eq!(heard.unwrap().as_deref(), Ok("yes"));
        assert!(work().unwrap().question.is_none(), "with no second question");
    }

    /// The hand check of 11.12, finding 25: the rule «Спрашивать перед отправкой и оплатой» holds the act, not the
    /// tool. A scripted agent given a book-and-pay task does what its task line says: it reads freely, and its own
    /// booking request (its shell, not a DuoWave tool) waits for the gate when the line says to ask first. With the
    /// task's rule on, the pay gate stands on the work before any outward step, and the step comes only after the yes;
    /// with the rule off, the line lets it go, and no question is asked.
    #[tokio::test]
    async fn a_booking_asks_the_gate_before_its_own_outward_step_and_the_rule_off_lets_it_go() {
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        for rule_on in [true, false] {
            let bench = bench().await;
            bench.home.set_talk(&bench.layer);
            bench.agent.ruled_by(&bench.home);
            *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
            let task = "найди и забронируй столик в ресторане на субботу на 19:00 на двоих, с оплатой депозита";
            bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", task).unwrap();
            let layer = bench.layer.clone();
            let work = move || {
                layer
                    .works
                    .all(None, None)
                    .into_iter()
                    .find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
            };
            until("the agent is asked", || locked(&bench.pretend.asked).len() == 1 && work().is_some()).await;
            let id = work().unwrap().id;
            let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
            bench.layer.set_work_rules(&id, json!({ "ask.send": rule_on }));
            let note = bench.agent.messages(&dw)[0]["content"].as_str().unwrap_or_default().to_string();

            // The scripted agent: it reads freely, then books with its own request, asking first when told to.
            let steps = Arc::new(Mutex::new(Vec::<&str>::new()));
            let (home, agent_key, booked, dw_id) = (bench.home.clone(), key.clone(), steps.clone(), dw.clone());
            let scripted = tokio::spawn(async move {
                let step = json!({ "task": dw_id, "line": "Ищу столик на субботу" });
                home.call(&agent_key, "task_step", step.as_object().unwrap()).await.unwrap();
                locked(&booked).push("read");
                if note.contains(super::super::home_line::ASK_FIRST) {
                    let gate = json!({ "task": dw_id, "question": "Забронировать столик и оплатить депозит?",
                        "sheet": { "wants": "забронировать столик и оплатить депозит", "icon": "ticket",
                            "total": { "label": "Депозит, суббота 19:00", "sum": "2 000 ₽" } } });
                    let answer = home.call(&agent_key, "ask_yes_no", gate.as_object().unwrap()).await.unwrap();
                    if answer != "yes" {
                        return;
                    }
                }
                locked(&booked).push("outward");
            });
            if rule_on {
                let layer = bench.layer.clone();
                let asked_id = id.clone();
                until("the gate", || layer.works.get(&asked_id).and_then(|work| work.question).is_some()).await;
                let question = bench.layer.works.get(&id).unwrap().question.unwrap();
                assert_eq!(question.kind, Some(crate::talk::asked::Kind::Permission), "{question:?}");
                assert_eq!(question.gate.as_deref(), Some("pay"), "{question:?}");
                assert_eq!(*locked(&steps), ["read"], "no outward step before the gate is answered");
                let kind = crate::talk::asked::Kind::Permission;
                bench.layer.answer(admin(), &id, kind, false, crate::talk::ready::Answer::Yes).await;
            }
            scripted.await.unwrap();
            assert_eq!(*locked(&steps), ["read", "outward"], "rule on: {rule_on}");
            if !rule_on {
                assert!(bench.layer.works.get(&id).unwrap().question.is_none(), "the rule off asks nothing");
            }
        }
    }

    /// The hand check of 11.12, finding 24: the agent's own question outlives its call, and the person's answer given
    /// after it comes into DuoWave's work as their words, which the agent reads in its next turn. N40: the course
    /// keeps that answer once, as the person gave it — not twice bare, not in the hub's words for the agent.
    #[tokio::test]
    async fn an_answer_after_the_questions_call_comes_into_the_work() {
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(false, None, Some(db.clone())).await;
        bench.home.set_talk(&bench.layer);
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "составь меню на неделю").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1 && work().is_some()).await;
        let id = work().unwrap().id;
        let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let choice = json!({ "task": dw, "question": "Какой вариант меню оставляем?", "wait": 5,
            "options": ["Первый", "Второй"] });
        let said = bench.home.call(&key, "ask_choice", choice.as_object().unwrap()).await.unwrap();
        assert_eq!(said, super::super::home_line::STILL_OPEN);
        let question = bench.layer.works.get(&id).unwrap().question.expect("the work keeps it");
        assert_eq!(question.kind, Some(crate::talk::asked::Kind::Question));

        assert!(bench.layer.reply_work(admin(), &id, Reply::Choice(1)).await.is_some());
        until("the words wait for the next turn", || {
            locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty())
        })
        .await;
        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
        until("the next turn", || locked(&bench.pretend.asked).len() == 2).await;
        let next = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let words = next.last().unwrap()["content"].as_str().unwrap_or_default().to_string();
        assert!(words.contains("Какой вариант меню оставляем?") && words.contains("Второй"), "{words}");
        crate::course::flush(&db);
        let filter = crate::course::Filter {
            work: Some(id.clone()),
            kinds: vec![crate::course::kinds::WORK_ANSWER.into()],
            ..crate::course::Filter::default()
        };
        let answers = crate::course::read(&db, &filter).unwrap();
        let said: Vec<(Option<&str>, Option<&serde_json::Value>)> = answers
            .iter()
            .map(|stored| (stored.event.text.as_deref(), stored.event.data.as_ref().and_then(|data| data.get("reply"))))
            .collect();
        assert_eq!(said, [(Some("Второй"), Some(&json!("choice")))], "one answer, the person's");
    }

    /// Layer 3 of docs/plans/continuous-talk-b9-fixes.md (618's wishes went as plain answers, never «от вас»): the
    /// person's words said while an agent's turn goes reach it framed as theirs, with where they go; once read, a plan
    /// of the agent that leaves them out gets them at its end from the home, theirs, and the course says the home did.
    #[tokio::test]
    async fn an_agents_wish_left_out_of_its_plan_is_placed_by_the_home() {
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(false, None, Some(db.clone())).await;
        bench.home.set_talk(&bench.layer);
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди билеты и отель").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1 && work().is_some()).await;
        let id = work().unwrap().id;
        let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
        let key = crate::core::identity::Principal {
            kind: crate::core::identity::PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: vec!["agent.*".into()],
            denies: Vec::new(),
        };
        let plan = |first: &str| {
            json!({ "task": dw, "entries": [
                { "text": "Найти перелёты", "state": first },
                { "text": "Подобрать отель", "state": "pending" },
            ] })
        };
        bench.home.call(&key, "task_plan", plan("working").as_object().unwrap()).await.unwrap();
        until("the plan is kept", || bench.layer.works.get(&id).is_some_and(|work| work.plan.is_some())).await;

        let typed = admin();
        let going = bench.layer.works.get(&id).unwrap();
        assert!(bench
            .layer
            .words_into(&going, &typed, "и чтоб отель с завтраком был", "и чтоб отель с завтраком был")
            .is_some());
        until("the words wait for the next turn", || {
            locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty())
        })
        .await;
        hold.notify_one();
        until("the next turn", || locked(&bench.pretend.asked).len() == 2).await;
        let next = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let words = next.last().unwrap()["content"].as_str().unwrap_or_default().to_string();
        assert!(words.starts_with("The person adds, while you work: и чтоб отель с завтраком был"), "{words}");
        assert!(words.contains(&format!("task {dw} with task_place")), "{words}");
        until("the words are read", || {
            bench.layer.works.get(&id).is_some_and(|work| work.notes.iter().all(|note| note.read_at.is_some()))
        })
        .await;

        // Its next plan only moves on: the home puts the wish at the end, theirs.
        bench.home.call(&key, "task_plan", plan("done").as_object().unwrap()).await.unwrap();
        until("the wish is placed", || {
            bench.layer.works.get(&id).and_then(|work| work.plan).is_some_and(|plan| plan.entries.len() == 3)
        })
        .await;
        let kept = bench.layer.works.get(&id).unwrap();
        let last = kept.plan.as_ref().unwrap().entries.last().unwrap().clone();
        assert_eq!((last.text.as_str(), last.yours), ("и чтоб отель с завтраком был", true));
        assert_eq!(kept.notes[0].n, last.n, "the person's line is marked «учтено»");
        crate::course::flush(&db);
        let filter = crate::course::Filter {
            work: Some(id.clone()),
            kinds: vec![crate::course::kinds::WORK_PLACED.into()],
            ..crate::course::Filter::default()
        };
        let placed = crate::course::read(&db, &filter).unwrap();
        let by: Vec<(&str, Option<&Value>)> = placed
            .iter()
            .map(|stored| (stored.event.who.as_str(), stored.event.data.as_ref().and_then(|data| data.get("by"))))
            .collect();
        assert_eq!(by, [("duowave", Some(&json!("home")))]);
        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
    }

    /// The built-in agent's rights (docs/plans/one-interface.md, stage 10), as its service would give them.
    /// М3 of docs/plans/continuous-talk-b9-fixes.md, fix 1 of the recheck of 21.12 («А, нет, на пукете» right after
    /// «Передаю агенту» waited for the agent's whole run, and its plan went on with Sochi): an agent that thinks
    /// through DuoWave's model door gets the person's words at its next step there, once, as their message after its
    /// talk; its later steps get them again where they were, and the work reads them at that step. The built-in agent
    /// thinks there from the start: a correction said before its first call there gets the usual word, not «after its
    /// answer» (recheck 65's case). A call with no tools, or one whose talk names no going task of this agent, takes
    /// nothing. The turn's end makes no second turn: its talk keeps the words before the answer.
    #[tokio::test]
    async fn words_said_while_an_agent_thinks_at_the_door_reach_its_next_step() {
        use crate::dialog::llm::{AssistantTurn, LlmTool, ToolResult};
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(true, None, Some(db)).await;
        bench.home.set_talk(&bench.layer);
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "спланируй поездку в Сочи").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the agent is asked", || {
            locked(&bench.pretend.asked).len() == 1
                && work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let id = work().unwrap().id;
        let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
        let note = locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap().to_string();
        assert!(note.contains(&named_task(&dw)), "{note}");

        // No call of it at the door yet: the receipt is the usual word all the same, and the words wait for its step.
        let said = bench.layer.add(admin(), "А, нет, на Пхукете", Some(&id), false).await.unwrap();
        assert!(!said.is_empty() && !said.contains("после своего ответа"), "{said}");
        until("the words wait", || locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty()))
            .await;

        let tools = vec![LlmTool { name: "task_place".into(), description: String::new(), parameters: json!({}) }];
        let step = |system: &str, messages: Vec<LlmMessage>, tools: Vec<LlmTool>| LlmRequest {
            system: system.to_string(),
            messages,
            tools,
            ..LlmRequest::default()
        };
        let task = LlmMessage::User("спланируй поездку в Сочи".into());
        let looked = LlmMessage::Assistant(AssistantTurn {
            content: "Ищу отели в Сочи.".into(),
            ..AssistantTurn::default()
        });
        let found = LlmMessage::Tool(vec![ToolResult {
            id: "c1".into(),
            content: "отели".into(),
            is_error: false,
            ..ToolResult::default()
        }]);
        let talk = vec![task.clone(), looked.clone(), found.clone()];

        // A title asked with no tools, and a step of no task of this agent: no step of the task, the words wait.
        let mut title = step(&note, talk.clone(), Vec::new());
        bench.agent.at_step(&mut title);
        let mut other = step("Its id in DuoWave is dw-00000000.", talk.clone(), tools.clone());
        bench.agent.at_step(&mut other);
        assert_eq!((title.messages.len(), other.messages.len()), (3, 3));
        assert!(locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty()), "they still wait");

        // Its step: the words come after its talk, framed as the person's, and the work reads them.
        let mut first = step(&note, talk.clone(), tools.clone());
        bench.agent.at_step(&mut first);
        assert_eq!(first.messages.len(), 4);
        let given = first.messages[3].user_text().unwrap_or_default().to_string();
        assert!(
            given.starts_with(ADDED) && given.contains("на Пхукете") && given.contains(&place_them(&dw)),
            "{given}"
        );
        assert!(locked(&bench.agent.turns).get(&dw).is_some_and(|turn| turn.later.is_empty()), "taken once");
        until("the work reads them", || {
            bench.layer.works.get(&id).is_some_and(|work| work.notes.iter().all(|note| note.read_at.is_some()))
        })
        .await;

        // Its next step: its own talk has no such message; it is put back where it was, not given twice.
        let placed = LlmMessage::Assistant(AssistantTurn {
            content: "Меняю на Пхукет.".into(),
            ..AssistantTurn::default()
        });
        let ok = LlmMessage::Tool(vec![ToolResult {
            id: "c2".into(),
            content: "placed".into(),
            is_error: false,
            ..ToolResult::default()
        }]);
        let longer = vec![task.clone(), looked.clone(), found.clone(), placed.clone(), ok.clone()];
        let mut second = step(&note, longer.clone(), tools.clone());
        bench.agent.at_step(&mut second);
        assert_eq!(second.messages.len(), 6);
        assert_eq!(second.messages[3].user_text(), Some(given.as_str()), "where it was");
        assert_eq!(second.messages.iter().filter(|message| message.user_text() == Some(given.as_str())).count(), 1);

        // More words: the next step has them after the first.
        let said = bench.layer.add(admin(), "и с завтраком", Some(&id), false).await.unwrap();
        assert!(!said.contains("после своего ответа"), "{said}");
        until("the words wait", || locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty()))
            .await;
        let mut third = step(&note, longer, tools);
        bench.agent.at_step(&mut third);
        assert_eq!(third.messages.len(), 7);
        assert_eq!(third.messages[3].user_text(), Some(given.as_str()));
        assert!(
            third.messages[6].user_text().is_some_and(|text| text.contains("и с завтраком")),
            "{:?}",
            third.messages
        );

        // The turn ends with its answer: no second turn, the talk keeps the words before the answer.
        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
        until("the work ends", || work().is_some_and(|work| !work.going())).await;
        assert_eq!(locked(&bench.pretend.asked).len(), 1, "no second turn for words already read");
        let talk = locked(&bench.agent.turns).get(&dw).unwrap().talk.clone();
        let roles: Vec<&str> = talk.iter().map(|(role, _)| *role).collect();
        assert_eq!(roles, ["user", "user", "user", "assistant"], "{talk:?}");
        assert!(talk[1].1.contains("на Пхукете") && talk[2].1.contains("и с завтраком"), "{talk:?}");
    }

    /// Two tasks failed so in the hand check of 25.12: the agent folded its talk after it took the person's words, and
    /// the words, put back by their number, were first left out, then stood between its call and the call's result,
    /// which Claude refuses. They stand in the talk of every step, once: right after the message they followed, or
    /// after the person's last one when that message was folded away, and never between a call and its result.
    #[tokio::test]
    async fn words_given_at_a_step_stay_when_the_agent_folds_its_talk() {
        use crate::dialog::llm::{AssistantTurn, LlmTool, ToolCall, ToolResult};
        let bench = bench_on(true, None, Some(Arc::new(crate::storage::Db::memory()))).await;
        bench.home.set_talk(&bench.layer);
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди концерты на вечер").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the agent is asked", || {
            locked(&bench.pretend.asked).len() == 1
                && work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let id = work().unwrap().id;
        let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
        let note = locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap().to_string();

        let said = |text: &str| LlmMessage::User(text.into());
        // A call and its result, as an agent's talk holds them.
        let looked = |call: &str, found: &str| {
            let (id, name) = (call.to_string(), "web_search".to_string());
            let tool_calls = vec![ToolCall { id: id.clone(), name, input: Map::new(), error: None, written: None }];
            let results = vec![ToolResult { id, content: found.into(), ..ToolResult::default() }];
            [LlmMessage::Assistant(AssistantTurn { tool_calls, ..AssistantTurn::default() }), LlmMessage::Tool(results)]
        };
        let step = |messages: &[LlmMessage]| {
            let tools = vec![LlmTool { name: "web_search".into(), description: String::new(), parameters: json!({}) }];
            let mut request =
                LlmRequest { system: note.clone(), messages: messages.to_vec(), tools, ..LlmRequest::default() };
            bench.agent.at_step(&mut request);
            request.messages
        };
        // Where the words stand in a step's talk.
        let place = |messages: &[LlmMessage], words: &str| {
            let holds = |text: &str| text.starts_with(ADDED) && text.contains(words);
            let places: Vec<usize> =
                (0..messages.len()).filter(|at| messages[*at].user_text().is_some_and(holds)).collect();
            assert_eq!(places.len(), 1, "«{words}» once: {messages:?}");
            let next = messages.get(places[0] + 1);
            assert!(!matches!(next, Some(LlmMessage::Tool(_))), "between a call and its result: {messages:?}");
            places[0]
        };
        let add = async |words: &str| {
            bench.layer.add(admin(), words, Some(&id), false).await.unwrap();
            until("the words wait", || locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty()))
                .await;
        };

        // The words come after three searches, and stay there when the agent shortens an old result.
        let task = said("найди концерты на вечер");
        let mut talk = vec![task.clone()];
        talk.extend(["c1", "c2", "c3"].iter().flat_map(|call| looked(call, "десять страниц")));
        add("и где поужинать").await;
        assert_eq!(place(&step(&talk), "поужинать"), 7);
        talk[6] = looked("c3", "[убрано]")[1].clone();
        talk.extend(looked("c4", "две страницы"));
        assert_eq!(place(&step(&talk), "поужинать"), 7);

        // A fold that keeps the message they followed: still right after it.
        let mut kept = vec![said("Сводка: просмотрены две площадки.")];
        kept.extend(talk[5..].iter().cloned());
        assert_eq!(place(&step(&kept), "поужинать"), 3);

        // A fold that has it no more, the person's task put last: after the task, and there at every step since.
        let mut folded = vec![said("Сводка: просмотрены четыре площадки."), task.clone()];
        assert_eq!(place(&step(&folded), "поужинать"), 2);
        for call in ["c5", "c6", "c7"] {
            folded.extend(looked(call, "страница"));
            assert_eq!(place(&step(&folded), "поужинать"), 2, "after {call}");
        }

        // More words after it, and one more fold: both are there, in the order they were said.
        add("и как доехать").await;
        let both = step(&folded);
        assert_eq!((place(&both, "поужинать"), place(&both, "доехать")), (2, 9));
        let mut again = vec![said("Сводка: просмотрено семь площадок."), task.clone()];
        for call in ["c8", "c9"] {
            again.extend(looked(call, "страница"));
            let both = step(&again);
            assert_eq!((place(&both, "поужинать"), place(&both, "доехать")), (2, 3), "after {call}");
        }

        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
        until("the work ends", || work().is_some_and(|work| !work.going())).await;
    }

    /// An agent connected by hand is not known to think at DuoWave's door: words for its task wait for its answer,
    /// and the receipt says so. Its key's first call there — any, a title too — marks it (`AgentLink::door`), kept:
    /// the receipts are the usual word from then on, and after a restart it is known from the start.
    #[tokio::test]
    async fn an_agent_connected_by_hand_thinks_at_the_door_from_its_first_call_there() {
        let pretend = Pretend { key: "k-1".into(), ..Pretend::default() };
        *locked(&pretend.models) = Some(json!({ "data": [{ "id": "hermes-agent", "owned_by": "hermes" }] }));
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&pretend.hold) = Some(hold.clone());
        let address = serve(pretend.clone()).await;
        let db = Arc::new(crate::storage::Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let keys = crate::access::ApiKeysService::new(db.clone(), events.clone());
        let layer = TalkLayer::new(Some(db), events);
        let systems = Systems::new();
        SystemExecutor::new(&layer, &systems, false);
        let home = HomeLine::new(
            systems,
            Arc::new(|_, _| Box::pin(async { true })),
            Arc::new(|_| Box::pin(async { Ok(()) })),
            Arc::new(|| false),
        );
        let links = AgentLinks::new(home.clone(), settings.clone(), secrets.clone(), 7780);
        let id = links.connect(&keys, None, &address, "k-1", None).await.unwrap().link.id;
        let system = format!("agent-{id}");
        layer.start_anywhere(admin(), &system, "спланируй поездку в Сочи").unwrap();
        let work = || layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some(&system));
        until("the agent is asked", || {
            locked(&pretend.asked).len() == 1
                && work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let task = work().unwrap().id;
        let said = layer.add(admin(), "А, нет, на Пхукете", Some(&task), false).await.unwrap();
        assert!(said.contains("после своего ответа"), "{said}");
        assert!(!links.links()[0].door);

        // Its first call at the door, a title with no tools: no step of the task, but it thinks there.
        let mut title = LlmRequest {
            system: "Name this talk.".into(),
            messages: vec![LlmMessage::User("спланируй поездку в Сочи".into())],
            ..LlmRequest::default()
        };
        links.at_step(&id, &mut title);
        assert_eq!(title.messages.len(), 1, "no step: nothing given");
        assert!(links.links()[0].door, "kept");
        let said = layer.add(admin(), "и с завтраком", Some(&task), false).await.unwrap();
        assert!(!said.is_empty() && !said.contains("после своего ответа"), "{said}");

        // A restart: known from the start.
        let again = AgentLinks::new(home, settings, secrets, 7780);
        again.bind_all();
        let agent = locked(&again.linked).get(&id).cloned().expect("bound");
        assert!(agent.steps.load(std::sync::atomic::Ordering::Relaxed));
        hold.notify_one();
    }

    /// The simple agent asks for the words between its rounds (agents/simple.rs): they are taken once, framed as the
    /// person's, the work reads them; nothing waits — nothing comes.
    #[tokio::test]
    async fn the_simple_agent_takes_the_words_between_its_rounds() {
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(false, None, Some(db)).await;
        let hold = Arc::new(tokio::sync::Notify::new());
        *locked(&bench.pretend.hold) = Some(hold.clone());
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "найди рецепт").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the agent is asked", || {
            locked(&bench.pretend.asked).len() == 1
                && work().is_some_and(|work| work.target.is_some_and(|at| at.contains("/dw-")))
        })
        .await;
        let id = work().unwrap().id;
        let dw = work().unwrap().target.unwrap().split_once('/').unwrap().1.to_string();
        assert_eq!(bench.agent.take_now(&dw), None, "nothing waits");
        let going = bench.layer.works.get(&id).unwrap();
        assert!(bench.layer.words_into(&going, &admin(), "без мяса", "без мяса").is_some());
        until("the words wait", || locked(&bench.agent.turns).get(&dw).is_some_and(|turn| !turn.later.is_empty()))
            .await;
        let taken = bench.agent.take_now(&dw).unwrap();
        assert!(taken.starts_with(ADDED) && taken.contains("без мяса"), "{taken}");
        assert_eq!(bench.agent.take_now(&dw), None, "taken once");
        until("the work reads them", || {
            bench.layer.works.get(&id).is_some_and(|work| work.notes.iter().all(|note| note.read_at.is_some()))
        })
        .await;
        hold.notify_one();
    }

    /// Fix 17 of the recheck of 21.12 (the agent named «/opt/data/DuoWave/Projects/подарки/…», its machine's place):
    /// the built-in agent's note gives the shared folders by both paths, the project's folder too, and what the
    /// person sees of its answer and steps names the person's path; its own talk keeps its machine's.
    #[tokio::test]
    async fn the_built_in_agents_files_are_named_where_the_person_has_them() {
        struct Home;
        impl OwnRules for Home {
            fn approval(&self) -> Option<bool> {
                None
            }
            fn note(&self) -> Option<String> {
                None
            }
            fn home(&self) -> Option<String> {
                Some("~/DuoWave".into())
            }
        }
        let db = Arc::new(crate::storage::Db::memory());
        let bench = bench_on(true, Some(Arc::new(Home)), Some(db.clone())).await;
        *locked(&bench.pretend.pieces) =
            vec!["Готово: пять идей. ".into(), "Файл: /opt/data/DuoWave/Projects/подарки/идеи.md".into()];
        let chat = crate::talk::chat::Chat::new(db, EventBus::new(), bench.layer.clone(), None);
        let project =
            crate::talk::threads::create_project(chat.db(), "u-1", "подарки", Some("Projects/подарки"), now_ms())
                .unwrap();
        let origin = admin().in_thread(Some(project.id.clone()));
        bench.layer.start_anywhere(origin, "agent-a1b2c3d4e5f6", "пять идей подарка").unwrap();
        until("the agent is asked", || locked(&bench.pretend.asked).len() == 1).await;
        let note = locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap_or_default().to_string();
        assert!(
            note.contains(
                "The folders /opt/data/DuoWave/Agent and /opt/data/DuoWave/Projects of your machine are the person's \
                 ~/DuoWave/Agent and ~/DuoWave/Projects"
            ),
            "{note}"
        );
        assert!(
            note.contains("Its folder is /opt/data/DuoWave/Projects/подарки (the person's ~/DuoWave/Projects/подарки)"),
            "{note}"
        );
        assert!(note.contains("is an answer, not a file"), "a list asked in passing: {note}");
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the work ends", || work().is_some_and(|work| !work.going())).await;
        let ended = work().unwrap();
        let shown = format!("{:?}", ended.result);
        assert!(shown.contains("~/DuoWave/Projects/подарки/идеи.md") && !shown.contains("/opt/data"), "{shown}");
        let dw = ended.target.unwrap().split_once('/').unwrap().1.to_string();
        let talk = locked(&bench.agent.turns).get(&dw).unwrap().talk.clone();
        assert!(
            talk.last().unwrap().1.contains("/opt/data/DuoWave/Projects/подарки/идеи.md"),
            "its own words: {talk:?}"
        );
    }

    /// A task in no project keeps its files in a folder of its own, not loose in every task's `Agent`; an agent whose
    /// machine does not share the home's folders is told of none.
    #[test]
    fn a_task_in_no_project_is_told_its_own_folder() {
        let start = Start { own_folder: Some("reysy_v_portu_w29".into()), ..Start::default() };
        let note = |shares: bool, start: &Start| {
            note_for("dw-1", &Asked::of_on(start, shares, Some("~/DuoWave".into())), now_ms(), None, &[])
        };
        let told = note(true, &start);
        assert!(
            told.contains(
                "for its files: /opt/data/DuoWave/Agent/reysy_v_portu_w29 (the person's \
                 ~/DuoWave/Agent/reysy_v_portu_w29)"
            ),
            "{told}"
        );
        assert!(!note(false, &start).contains("reysy_v_portu"));
        let project = crate::talk::system::StartProject { title: "Отпуск".into(), ..Default::default() };
        assert!(!note(true, &Start { project: Some(project.clone()), ..start.clone() }).contains("reysy_v_portu"));
        // The task became the project: its agent may remember the folder it had.
        let (folder, before) = (Some("otpusk_a1b2c3".into()), Some("reysy_v_portu_w29".into()));
        let project = crate::talk::system::StartProject { folder, before, ..project };
        let told = note(true, &Start { project: Some(project), ..start });
        assert!(told.contains("/opt/data/DuoWave/Agent/reysy_v_portu_w29, where it was, is no more"), "{told}");
    }

    struct Rules {
        approval: Option<bool>,
        note: Option<&'static str>,
    }

    impl OwnRules for Rules {
        fn approval(&self) -> Option<bool> {
            self.approval
        }

        fn note(&self) -> Option<String> {
            self.note.map(str::to_string)
        }
    }

    /// The built-in agent's rights answer Hermes's approval by themselves — nobody is asked —, the work's line says so,
    /// and its task's note carries what it may not do. An agent the person connected keeps asking.
    #[tokio::test]
    async fn the_built_in_agents_rights_answer_its_approvals_and_shape_its_note() {
        let refusing = Arc::new(Rules { approval: Some(false), note: Some("Do not run commands in your terminal.") });
        for (own, refused) in [(true, true), (false, false)] {
            let bench = bench_with(own, Some(refusing.clone())).await;
            let asked = json!({ "run_id": "chatcmpl-7", "request_id": "r7", "command": "rm -rf build", "choices": ["once", "deny"] });
            locked(&bench.pretend.before).push(format!("event: approval.request\ndata: {asked}\n\n"));
            if !own {
                *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
            }
            bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "почисти сборку").unwrap();
            let layer = bench.layer.clone();
            let work = move || {
                layer
                    .works
                    .all(None, None)
                    .into_iter()
                    .find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
            };
            if refused {
                until("the refusal", || !locked(&bench.pretend.approved).is_empty()).await;
                let approved = locked(&bench.pretend.approved)[0].clone();
                assert_eq!(approved, ("chatcmpl-7".to_string(), json!({ "choice": "deny", "request_id": "r7" })));
                // Its end may ask «Рассказать подробнее?»; never «Разрешить?».
                let question = work().and_then(|work| work.question);
                assert!(question.as_ref().is_none_or(|question| !question.dangerous), "nobody is asked: {question:?}");
                let note =
                    locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap_or_default().to_string();
                assert!(note.ends_with(" Do not run commands in your terminal."), "{note}");
                // The re-check of 11.12, N37: a closed right to send is one sentence — no question lifts it, and the
                // task is still done up to that step —, never «ask first» beside «never».
                assert!(note.contains("no question lifts it") && note.contains("Do the task up to it"), "{note}");
                assert!(!note.contains(super::super::home_line::ASK_FIRST), "{note}");
            } else {
                until("the question", || work().and_then(|work| work.question).is_some()).await;
                assert!(locked(&bench.pretend.approved).is_empty());
                let note =
                    locked(&bench.pretend.asked)[0]["messages"][0]["content"].as_str().unwrap_or_default().to_string();
                assert!(!note.contains("Do not run commands"), "another agent's note is as before: {note}");
            }
        }
    }

    /// Hermes with its session authority takes an approval only with the run's execution generation (the hand check
    /// of 05.12: 400 without it, and the work hung): it is asked of the run and the answer goes once more.
    #[tokio::test]
    async fn an_approval_hermes_refused_goes_again_with_the_runs_generation() {
        let allowing = Arc::new(Rules { approval: Some(true), note: None });
        let bench = bench_with(true, Some(allowing)).await;
        *locked(&bench.pretend.generation) = Some(3);
        let asked =
            json!({ "run_id": "chatcmpl-5", "request_id": "r5", "command": "curl price", "choices": ["once", "deny"] });
        locked(&bench.pretend.before).push(format!("event: approval.request\ndata: {asked}\n\n"));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "проверь курс").unwrap();
        until("the approval", || !locked(&bench.pretend.approved).is_empty()).await;
        let approved = locked(&bench.pretend.approved)[0].clone();
        let body = json!({ "choice": "once", "request_id": "r5", "execution_generation": 3 });
        assert_eq!(approved, ("chatcmpl-5".to_string(), body));
    }

    /// An approval the agent does not take at all ends the work with the reason, instead of a run that waits.
    #[tokio::test]
    async fn an_approval_the_agent_never_takes_ends_the_work_with_its_reason() {
        let allowing = Arc::new(Rules { approval: Some(true), note: None });
        let bench = bench_with(true, Some(allowing)).await;
        *locked(&bench.pretend.refuse) = true;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let asked =
            json!({ "run_id": "chatcmpl-6", "request_id": "r6", "command": "curl price", "choices": ["once", "deny"] });
        locked(&bench.pretend.before).push(format!("event: approval.request\ndata: {asked}\n\n"));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "проверь курс").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the work's end", || work().is_some_and(|work| !work.going())).await;
        let ended = work().unwrap();
        let said = format!("{:?}", ended);
        assert!(said.contains("не принял ответ"), "{said}");
    }
}
