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
//! - A task is a work `dw-<id>` of the agent's line (home_line.rs). Its stream is read in the background; a step is
//!   the newest of its last whole sentence and the tool Hermes says is at work, one in 15 s at most. Its end is the
//!   answer: a summary said aloud by the works, the whole of it in «Работы», and a line on the phone.
//! - Words on the way wait for the end of the turn; words after the end are a new work with the earlier talk
//!   (`Start::after`). «Стоп» closes the stream: both agents stop a run whose client left.
//! - Hermes's `approval.request` is the work's question, allowed only by a tap. Hermes keeps its stream alive, so 15
//!   minutes with not a byte end its work; OpenClaw is silent while its tools work, so only the 3 hours end its own.
//! - Works stay in memory, as the home line's own do: a restart loses a going work's answer.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::extract::{DefaultBodyLimit, Path};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::Router;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::home_line::{AgentLine, HomeLine, Notify, OURS, PATH as HOME_PATH};
use crate::access::AccessService;
use crate::core::events::Actor;
use crate::core::identity::permissions::{
    AGENT_ASK, AGENT_BUILD, AGENT_DESK, AGENT_MEMORY, AGENT_MODEL, AGENT_NOTIFY, AGENT_SAY, AGENT_SERVERS,
    AGENT_TIMERS, CONNECTORS_MANAGE, USERS_MANAGE,
};
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::talk::system::{
    About, Can, Expects, Outcome, Question, Refusal, Reply, Seen, Start, Status, Steps, SystemEvent, SystemListener,
    SystemReady, SystemState, When, WorkSystem,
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
    /// Words the task's note adds for the agent: what it may not do. None — the note as before.
    fn note(&self) -> Option<String>;
    /// The task as the agent's machine reads it: the places of the chat's files where the machine sees them
    /// (docs/plans/chat-attach.md, 3.4). As it is by default.
    fn task(&self, task: &str) -> String {
        task.to_string()
    }
}

/// Where the built-in agent's rules are once its service is made: shared by every connection, read by the own one.
pub type OwnRulesCell = Arc<OnceLock<Arc<dyn OwnRules>>>;

/// How long a check waits for the agent.
const CHECK_TIME: Duration = Duration::from_secs(10);
/// How long the last check of the agent's door says whether it is there (`present`): older, it is checked again in the
/// background, and the last word holds meanwhile.
const PRESENT_FOR: Duration = Duration::from_secs(60);
/// A step at most this often.
const STEP_EVERY: Duration = Duration::from_secs(15);
/// The most of a step, in characters.
const STEP_MAX: usize = 120;
/// The most of a summary said aloud, in characters.
const SUMMARY_MAX: usize = 300;
/// A turn's time in all.
const ALL_TIME: Duration = Duration::from_secs(3 * 3600);
/// Hermes writes `: keepalive` after 10 s with nothing else to send (checked 28.11 in its source): this long with not a
/// byte, it is gone. OpenClaw sends nothing while its tools work, so it has no such limit.
const SILENCE: Duration = Duration::from_secs(15 * 60);
/// How much of the end of a text a step is looked for in.
const TAIL: usize = 4096;
/// The most of an answer, in bytes.
const TEXT_MAX: usize = 1 << 20;
/// Ended works kept for «подробнее» and a follow-up.
const ENDED_KEPT: usize = 50;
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

/// The grants a connection's key gets.
fn grants_of(own: bool) -> &'static [&'static str] {
    if own {
        &OWN_GRANTS
    } else {
        &GRANTS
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
}

impl AgentKind {
    /// Its title as people see it.
    pub fn title(self) -> String {
        match self {
            AgentKind::Hermes => "Hermes".into(),
            AgentKind::Openclaw => "OpenClaw".into(),
            AgentKind::Other => crate::tr!("Другой агент"),
        }
    }

    /// The names a person says it by, besides its title: «попроси Гермеса».
    pub fn names(self) -> Vec<String> {
        let names: &[&str] = match self {
            AgentKind::Hermes => &["Гермес", "Хермес"],
            AgentKind::Openclaw => &["Опен клоу", "Опенклоу", "Open Claw"],
            AgentKind::Other => &["агент"],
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
}

impl AgentLink {
    /// Its system's id.
    pub fn system(&self) -> String {
        format!("agent-{}", self.id)
    }

    /// As people know it: DuoWave's own agent by the name of its kind in the interface's language, said «агент» or
    /// «agent» in either; another as it was connected.
    fn shown(mut self) -> AgentLink {
        if self.own {
            self.title = crate::tr!("Агент");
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
                crate::tr!("Агент отвечает. Модель: {model}.", model = &self.model)
            }
            AgentKind::Other => crate::tr!("Агент отвечает."),
            kind => crate::tr!("{agent} отвечает.", agent = kind.title()),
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
    let wrong = || crate::tr!("Адрес начинается с http:// или https://, например http://127.0.0.1:8642.");
    let url = url::Url::parse(&address).map_err(|_| wrong())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(wrong());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(crate::tr!("Ключ вписывают в поле «Ключ», а не в адрес."));
    }
    if url.scheme() == "http" && !in_home(&address) {
        return Err(crate::tr!(
            "Агента вне дома подключают только по https://. Так ключ не уходит в сеть открытым текстом."
        ));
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
    let nobody = || crate::tr!("По этому адресу никто не отвечает.");
    let wrong_key = || crate::tr!("Ключ не подходит.");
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
        404 | 405 => Err(crate::tr!("Вход для заданий выключен. В OpenClaw его включает настройка chatCompletions.")),
        200..=299 | 400 | 422 => Ok(Found { kind: AgentKind::Other, model: String::new(), models: Vec::new() }),
        429 | 503 => Err(crate::tr!("Агент сейчас занят или ещё запускается. Попробуйте через минуту.")),
        code => Err(crate::tr!("Агент ответил непонятно: код {code}.", code = code)),
    }
}

/// The line for the agent with each task, in English: the work's id, that DuoWave says the answer itself, and how the
/// agent's own steps, questions and cards about it reach the same work (docs/plans/own-agent/result-cards.md,
/// «Teaching the agent»: Hermes never shows its model an MCP server's `instructions`, so the rules ride here).
fn note_for(work: &str) -> String {
    format!(
        "DuoWave, the voice hub of this home, gives you this task. Its id in DuoWave is {work}. DuoWave shows your \
         answer and says a short result aloud by itself, so answer as you would in a chat, and begin your final answer \
         with its result in one or two short sentences: those are said aloud. If you have DuoWave's tools: report \
         steps with task_step and ask the person with ask_yes_no, both with task \"{work}\", and do not call \
         desk_card for this task. When the result is things, numbers or a file, show it with DuoWave's show_card for \
         this task before your final answer. When the person must choose before you go on, use DuoWave's ask_choice."
    )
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

/// The newest step of a turn: the last whole sentence of its text's end, or the tool at work when it came after that
/// sentence (`tool`: where the text was then, and its label).
fn newest(text: &str, tool: Option<&(usize, String)>) -> Option<String> {
    let from = text.len().saturating_sub(TAIL);
    let from = (from..text.len()).find(|at| text.is_char_boundary(*at)).unwrap_or(text.len());
    let sentence = sentences(&text[from..]).pop().map(|(end, sentence)| (from + end, cut(&sentence, STEP_MAX)));
    match (sentence, tool) {
        (Some((end, sentence)), Some((at, label))) => Some(if end > *at { sentence } else { label.clone() }),
        (Some((_, sentence)), None) => Some(sentence),
        (None, Some((_, label))) => Some(label.clone()),
        (None, None) => None,
    }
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
    Some(cut(&said, SUMMARY_MAX))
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

/// The approval an event asks for, and what it is about in words.
fn approval_of(event: Option<&str>, value: &Value) -> Option<(Approval, String)> {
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
    let what = ["description", "command"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str).map(str::trim).filter(|what| !what.is_empty()))
        .map(|what| cut(what, 200))
        .unwrap_or_else(|| crate::tr!("выполнить команду"));
    let generation = value.get("execution_generation").and_then(Value::as_i64);
    Some((Approval { run, request, choices, generation }, what))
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
    why: String,
    text: String,
}

impl Unanswered {
    fn failed(why: String, text: String) -> Unanswered {
        Unanswered { state: SystemState::Failed, why, text }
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
    /// Words told on the way: the next turn takes them.
    later: Vec<String>,
    /// «Стоп»: the stream is closed, and both agents stop a run whose client left (checked 28.11).
    stop: CancellationToken,
    /// Why it was stopped, when not by the person («Стоп») or a disconnection: the built-in agent's machine changed.
    stopped: Option<String>,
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
    approvals: Mutex<HashMap<String, Approval>>,
    /// This long with not a byte from the agent, the work ends (Hermes only).
    silence: Option<Duration>,
    /// The built-in agent's rights, for the own connection.
    own_rules: OwnRulesCell,
    me: Weak<LinkedAgent>,
    off: CancellationToken,
    /// The last check of the agent's door: when, and whether it answered. None — not checked yet.
    seen: Mutex<Option<(Instant, bool)>>,
    /// A check of the door is running.
    checking: std::sync::atomic::AtomicBool,
}

impl LinkedAgent {
    /// A task of DuoWave's going, or one of the agent's own shown in «Работы».
    fn busy(&self) -> bool {
        locked(&self.turns).values().any(|turn| turn.going) || self.line.going()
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
        LinkedAgent::made(link, key, line, client, phone, silence, own_rules)
    }

    fn made(
        link: AgentLink,
        key: String,
        line: Arc<AgentLine>,
        client: reqwest::Client,
        phone: Notify,
        silence: Option<Duration>,
        own_rules: OwnRulesCell,
    ) -> Arc<LinkedAgent> {
        Arc::new_cyclic(|me| LinkedAgent {
            link,
            key,
            line,
            client,
            phone,
            turns: Mutex::new(HashMap::new()),
            ended: Mutex::new(VecDeque::new()),
            approvals: Mutex::new(HashMap::new()),
            silence,
            own_rules,
            me: me.clone(),
            off: CancellationToken::new(),
            seen: Mutex::new(None),
            checking: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Disconnected: its going works end now.
    pub fn off(&self) {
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

    /// The built-in agent's rights, on its own connection only.
    fn rules(&self) -> Option<Arc<dyn OwnRules>> {
        self.link.own.then(|| self.own_rules.get().cloned()).flatten()
    }

    /// The messages of a work's next turn: the line for the agent, then the talk. The built-in agent's line also says
    /// what its rights do not let it do.
    fn messages(&self, work: &str) -> Vec<Value> {
        let mut note = note_for(work);
        if let Some(more) = self.rules().and_then(|rules| rules.note()) {
            note.push(' ');
            note.push_str(&more);
        }
        let turns = locked(&self.turns);
        let mut messages = vec![json!({ "role": "system", "content": note })];
        if let Some(turn) = turns.get(work) {
            messages.extend(turn.talk.iter().map(|(role, text)| json!({ "role": role, "content": text })));
        }
        messages
    }

    /// A step of a work: kept for `steps`, and on its line.
    fn note(&self, work: &str, line: &str) {
        if let Some(turn) = locked(&self.turns).get_mut(work) {
            turn.lines.push(line.to_string());
        }
        self.line.step_ours(work, line);
    }

    /// Hermes asks to allow a command that the built-in agent's rights decide (docs/plans/one-interface.md, stage 10):
    /// answered at once, nobody asked, and the work's line says so.
    /// The rights answer an approval by themselves. An answer the agent did not take is the turn's end: the run would
    /// wait for an answer that never comes, and the person would see nothing (the hand check of 05.12).
    async fn answer_by_rights(&self, work: &str, approval: &Approval, allowed: bool, what: &str) -> Result<(), String> {
        let line = if allowed {
            crate::tr!("Разрешено без вопроса: {what}", what = what)
        } else {
            crate::tr!("Не разрешено настройкой «Что ему можно»: {what}", what = what)
        };
        if let Err(refusal) = self.send_approval(approval, allowed).await {
            tracing::warn!(
                target: "mcp",
                "agent {}: work {work}: the approval was not answered: {}",
                self.link.title,
                refusal.why
            );
            return Err(refusal.why);
        }
        self.note(work, &line);
        Ok(())
    }

    /// An approval's answer to Hermes: allowed — a person's yes or the rights' — the narrowest way its choices offer
    /// («once» first), else denied.
    async fn send_approval(&self, approval: &Approval, allowed: bool) -> Result<(), Refusal> {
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
            Err((Some(400 | 409), why)) if approval.generation.is_none() => {
                match self.generation_of(&approval.run).await {
                    Some(generation) => self
                        .post_approval(approval, choice, Some(generation))
                        .await
                        .map_err(|(_, why)| Refusal::because(why)),
                    None => Err(Refusal::because(why)),
                }
            }
            Err((_, why)) => Err(Refusal::because(why)),
        }
    }

    /// One answer to the run's approval: the status and the agent's words when it did not take it.
    async fn post_approval(
        &self,
        approval: &Approval,
        choice: &str,
        generation: Option<i64>,
    ) -> Result<(), (Option<u16>, String)> {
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
                let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
                Err((Some(status.as_u16()), format!("the agent took no answer: {status} {words}").trim().to_string()))
            }
            Err(error) => Err((None, crate::utils::http::why_failed(&error))),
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

    /// Hermes asks to allow a command: the work's question, allowed only by a tap (a command to allow, D3).
    fn ask_approval(&self, work: &str, approval: Approval, what: &str) {
        let id = format!("ap-{}", approval.request.clone().unwrap_or_else(|| approval.run.clone()));
        locked(&self.approvals).insert(id.clone(), approval);
        let question = Question { id, text: what.to_string(), expects: Expects::YesNo, dangerous: true };
        self.line.emit(SystemEvent::Asks { work: work.to_string(), question });
    }

    /// A work's turns until its answer: words told on the way make one more.
    async fn run(self: Arc<LinkedAgent>, work: String) {
        let Some(stop) = locked(&self.turns).get(&work).map(|turn| turn.stop.clone()) else { return };
        loop {
            let messages = self.messages(&work);
            let answered = tokio::select! {
                () = stop.cancelled() => Err(Unanswered {
                    state: SystemState::Stopped,
                    why: match locked(&self.turns).get(&work).and_then(|turn| turn.stopped.clone()) {
                        Some(why) => why,
                        None if self.off.is_cancelled() => crate::tr!("Агента отключили."),
                        None => crate::tr!("Остановлено."),
                    },
                    text: String::new(),
                }),
                answered = tokio::time::timeout(ALL_TIME, self.turn(&work, messages)) => answered.unwrap_or_else(|_| {
                    Err(Unanswered::failed(crate::tr!("Агент отвечал дольше трёх часов."), String::new()))
                }),
            };
            let answer = match answered {
                Ok(answer) => answer,
                Err(unanswered) => return self.end(&work, Err(unanswered)),
            };
            let later = {
                let mut turns = locked(&self.turns);
                let Some(turn) = turns.get_mut(&work) else { return };
                turn.talk.push(("assistant", answer.text.clone()));
                let later = std::mem::take(&mut turn.later);
                if !later.is_empty() {
                    turn.talk.push(("user", later.join("\n")));
                }
                later
            };
            if later.is_empty() {
                return self.end(&work, Ok(answer));
            }
            if let Some(step) = last_sentence(&answer.text) {
                self.note(&work, &step);
            }
        }
    }

    /// Whether the agent answered at its door, as last seen.
    fn saw(&self, here: bool) {
        *locked(&self.seen) = Some((Instant::now(), here));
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
                Unanswered::failed(crate::tr!("Агент не отвечает по своему адресу."), String::new())
            })?;
        let status = sent.status();
        if !status.is_success() {
            let why = match status.as_u16() {
                401 | 403 => crate::tr!("Агент не принял ключ. Подключите его заново."),
                404 => crate::tr!("Вход для заданий у агента выключен."),
                code => {
                    let body = sent.text().await.unwrap_or_default();
                    let said = serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|value| error_of(&value))
                        .unwrap_or_else(|| cut(body.trim(), 200));
                    crate::tr!("Агент ответил ошибкой {code}: {said}", code = code, said = said)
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
            let value: Value = sent.json().await.map_err(|_| {
                Unanswered::failed(crate::tr!("Агент ответил не так, как отвечают на задания."), String::new())
            })?;
            let text = value.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or_default();
            return answer_of(cut(text, TEXT_MAX), 0);
        }
        let mut stream = sent.bytes_stream();
        let (mut reader, mut text) = (Sse::default(), String::new());
        // The newest step is a whole sentence of the text, or the tool at work with where the text was then. What
        // comes after the tools' last work is the answer itself: the summary is taken from there.
        let (mut said_at, mut said, mut tool) = (Instant::now(), None::<String>, None::<(usize, String)>);
        let mut answer_from = 0;
        loop {
            let next = match self.silence {
                Some(silence) => match tokio::time::timeout(silence, stream.next()).await {
                    Ok(next) => next,
                    Err(_) => return Err(Unanswered::failed(crate::tr!("Агент молчит 15 минут."), text)),
                },
                None => stream.next().await,
            };
            let Some(chunk) = next else { break };
            let chunk =
                chunk.map_err(|_| Unanswered::failed(crate::tr!("Связь с агентом оборвалась."), text.clone()))?;
            for (event, data) in reader.feed(&chunk) {
                if data.trim() == "[DONE]" {
                    return answer_of(text, answer_from);
                }
                let Ok(value) = serde_json::from_str::<Value>(&data) else { continue };
                if let Some((approval, what)) = approval_of(event.as_deref(), &value) {
                    match self.rules().and_then(|rules| rules.approval()) {
                        Some(allowed) => {
                            if let Err(why) = self.answer_by_rights(work, &approval, allowed, &what).await {
                                let why = crate::tr!(
                                    "Агент спросил разрешение «{what}» и не принял ответ: {why}",
                                    what = what,
                                    why = why
                                );
                                return Err(Unanswered::failed(why, text));
                            }
                        }
                        None => self.ask_approval(work, approval, &what),
                    }
                } else if is_tool(event.as_deref(), &value) {
                    answer_from = text.len();
                    if let Some(label) = tool_of(event.as_deref(), &value) {
                        tool = Some((text.len(), label));
                    }
                } else {
                    read_piece(&value, &mut text)?;
                }
            }
            if text.len() > TEXT_MAX || reader.buffer.len() > TEXT_MAX {
                let why = crate::tr!("Ответ агента длиннее мегабайта, дальше его не читаю.");
                return Err(Unanswered { state: SystemState::Unfinished, why, text: cut(&text, TEXT_MAX / 4) });
            }
            if said_at.elapsed() >= STEP_EVERY {
                if let Some(step) = newest(&text, tool.as_ref()).filter(|step| said.as_ref() != Some(step)) {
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
        let (state, outcome) = match answered {
            Ok(answer) => {
                (SystemState::Ready, Outcome { summary: answer.summary, more: Some(answer.text), ..Outcome::default() })
            }
            Err(unanswered) => {
                let more = Some(unanswered.text).filter(|text| !text.trim().is_empty());
                (unanswered.state, Outcome { summary: Some(unanswered.why), more, ..Outcome::default() })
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
        let words = match state {
            SystemState::Ready => crate::tr!("{agent} закончил: {title}", agent = &self.link.title, title = &title),
            // A stop the person asked for is no news for the phone.
            SystemState::Stopped => return,
            _ => {
                crate::tr!("{agent} не закончил «{title}»: {why}", agent = &self.link.title, title = &title, why = &why)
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
    Some(cut(said.trim(), 200))
}

/// One event of the stream: its piece of text added; an error in it ends the turn.
fn read_piece(value: &Value, text: &mut String) -> Result<(), Unanswered> {
    if let Some(said) = error_of(value) {
        return Err(Unanswered::failed(crate::tr!("Агент сообщил об ошибке: {said}", said = said), text.clone()));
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
        return Err(Unanswered::failed(crate::tr!("Агент ничего не ответил."), String::new()));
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
            to: self.link.own.then(|| crate::tr!("агенту")),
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
    /// first check runs.
    fn present(&self) -> bool {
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
            ..Can::default()
        }
    }

    /// A task: a work `dw-<id>`, its turn read in the background.
    async fn start(&self, start: Start) -> Result<Seen, Refusal> {
        let task = start.task.trim().to_string();
        if task.is_empty() {
            return Err(Refusal::because("no task"));
        }
        // An agent whose door did not answer the last check: the person hears it now, not after a while.
        if !self.present() {
            return Err(Refusal::because(crate::tr!("{title} сейчас не отвечает.", title = self.link.title)));
        }
        // The built-in agent sees the chat's files at its machine's places (its rules know them).
        let task = match self.rules() {
            Some(rules) => rules.task(&task),
            None => task,
        };
        let me = self.me.upgrade().ok_or_else(|| Refusal::because("the agent is gone"))?;
        let id = format!("{OURS}{}", &crate::utils::ids::uuid().replace('-', "")[..8]);
        let title = start.title.filter(|title| !title.trim().is_empty()).unwrap_or_else(|| cut(&task, 60));
        let mut talk = start
            .after
            .as_deref()
            .and_then(|after| locked(&self.turns).get(after).map(|turn| turn.talk.clone()))
            .unwrap_or_default();
        talk.push(("user", task));
        let turn = Turn {
            title: title.clone(),
            talk,
            lines: Vec::new(),
            going: true,
            state: SystemState::Working,
            outcome: None,
            later: Vec::new(),
            stop: self.off.child_token(),
            stopped: None,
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

    /// Words on the way wait for the end of the turn; after the end they are a new work (`Start::after`).
    async fn tell(&self, work: &str, text: &str, when: When) -> Result<(), Refusal> {
        if when == When::Now {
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
        let approval = locked(&self.approvals).remove(question);
        let Some(approval) = approval else { return self.line.answer(work, question, reply).await };
        let sent = self.send_approval(&approval, matches!(reply, Reply::Yes)).await;
        // An answer the agent did not take: the run would wait for it to its own end, so the work ends now.
        if let Err(refusal) = &sent {
            tracing::warn!(target: "mcp", "agent {}: work {work}: the approval was not answered: {}", self.link.title, refusal.why);
            if let Some(turn) = locked(&self.turns).get(work) {
                turn.stop.cancel();
            }
        }
        sent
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
        })
    }

    /// The built-in agent's rights: its own connection answers Hermes's approvals and writes its task's note by them.
    pub fn set_own_rules(&self, rules: Arc<dyn OwnRules>) {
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
        let agent =
            LinkedAgent::new(link.clone(), key, line, self.client.clone(), self.home.phone(), self.own_rules.clone());
        if let Some(old) = locked(&self.linked).insert(link.id.clone(), agent.clone()) {
            old.off();
        }
        self.home.front(agent);
    }

    pub fn views(&self) -> Vec<LinkView> {
        self.links().iter().map(LinkView::from).collect()
    }

    /// A connection's going works end, each with `why` (the built-in agent's machine changed); the connection stays.
    pub fn interrupt(&self, id: &str, why: &str) -> usize {
        let agent = locked(&self.linked).get(id).cloned();
        agent.map(|agent| agent.interrupt(why)).unwrap_or(0)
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
            return failed(crate::tr!("Нужен ключ агента."));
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
        let own = self.links().iter().any(|link| link.id == id && link.own);
        all.iter()
            .find(|key| key.id == id && !key.revoked)
            .is_some_and(|key| grants_of(own).iter().all(|grant| key.grants.iter().any(|given| given == grant)))
    }

    /// A connection made before as DuoWave's own agent's: known as «Агент» from now on (the built-in agent's first
    /// connections were made as any agent's).
    pub fn make_own(&self, id: &str) -> Result<(), ApiError> {
        let mut links = self.links();
        let Some(link) = links.iter_mut().find(|link| link.id == id) else {
            return Err(ApiError::not_found(crate::tr!("Такого агента нет.")));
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
            return Err(ApiError::bad_request(crate::tr!("Нужен ключ агента.")));
        }
        let found = check(&self.client, &address, key)
            .await
            .map_err(|why| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, why))?;
        let model = model.map(str::trim).filter(|model| !model.is_empty()).map(str::to_string);
        let model = model.unwrap_or_else(|| found.model.clone());
        let title = if own { crate::tr!("Агент") } else { found.kind.title() };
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
        let link = link.ok_or_else(|| ApiError::not_found(crate::tr!("Такого агента нет.")))?;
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
/// - `POST /api/v1/agent-links/{id}/task` `{task}` → `{said}`: a task from «Работы», as by voice.
pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<AgentLinks>> + Provides<Arc<AccessService>> + Provides<Arc<TalkLayer>>,
{
    Router::new()
        .route("/api/v1/agent-links", get(list).post(connect))
        .route("/api/v1/agent-links/check", post(check_route))
        .route("/api/v1/agent-links/{id}", delete(disconnect))
        .route("/api/v1/agent-links/{id}/task", post(task))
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

/// A task from «Работы»: the same road as «попроси Гермеса …» by voice.
async fn task(
    Uses(links): Uses<Arc<AgentLinks>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<Value> {
    let principal = caller.permitted(CONNECTORS_MANAGE)?;
    let link = links.links().into_iter().find(|link| link.id == id);
    let link = link.ok_or_else(|| ApiError::not_found(crate::tr!("Такого агента нет.")))?;
    let task = field(&body, "task").trim();
    if task.is_empty() {
        return Err(ApiError::bad_request(crate::tr!("Напишите, что поручить.")));
    }
    let origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Text).of(principal);
    let pack = crate::talk::pack::of(talk.lang(&origin.device));
    let said = talk
        .start_anywhere(origin, &link.system(), task)
        .map_err(|refusal| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, refusal.for_person(pack)))?;
    Ok(ok(json!({ "said": said })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::systems::{SystemExecutor, Systems};
    use axum::response::IntoResponse;
    use futures::FutureExt;

    /// A pretend agent at a port of this computer: what it was asked, and how it answers.
    #[derive(Clone, Default)]
    struct Pretend {
        asked: Arc<Mutex<Vec<Value>>>,
        /// The stream's pieces of text, then `[DONE]`.
        pieces: Arc<Mutex<Vec<String>>>,
        /// `/v1/models`: none — 404.
        models: Arc<Mutex<Option<Value>>>,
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
                    let before = locked(&pretend.before).clone();
                    let (send, sent) = tokio::sync::mpsc::channel::<Result<String, std::convert::Infallible>>(16);
                    tokio::spawn(async move {
                        let _ = send.send(Ok(": keep-alive\n\n".into())).await;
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
    }

    #[test]
    fn a_step_is_the_last_whole_sentence_and_the_summary_the_first() {
        let text = "# Ноутбуки\n\nСмотрю цены в трёх магазинах. Сравниваю экраны и батарею. Дальше";
        assert_eq!(last_sentence(text).as_deref(), Some("Сравниваю экраны и батарею."));
        assert_eq!(summary_of(text).as_deref(), Some("Смотрю цены в трёх магазинах. Сравниваю экраны и батарею."));
        assert_eq!(summary_of("Готово").as_deref(), Some("Готово"));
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
        // The tool at work is the step until a sentence comes after it.
        let said = "Смотрю цены.";
        let early = (0, "web_search".to_string());
        assert_eq!(
            newest("Смотрю цены. Потом", Some(&early)).as_deref(),
            Some("Смотрю цены."),
            "the sentence came after"
        );
        let late = (said.len(), "web_search".to_string());
        assert_eq!(newest(said, Some(&late)).as_deref(), Some("web_search"), "the tool came after");
        let progress = json!({ "tool": "web_search", "label": "Ищу цены", "toolCallId": "c1", "status": "running" });
        assert_eq!(tool_of(Some("hermes.tool.progress"), &progress).as_deref(), Some("Ищу цены"));
        let done = json!({ "tool": "web_search", "toolCallId": "c1", "status": "completed" });
        assert_eq!(tool_of(Some("hermes.tool.progress"), &done), None);
        let asked = json!({ "run_id": "chatcmpl-1", "request_id": "r1", "command": "rm -rf build", "choices": ["once", "deny"] });
        let (approval, what) = approval_of(Some("approval.request"), &asked).unwrap();
        assert_eq!((approval.run.as_str(), what.as_str()), ("chatcmpl-1", "rm -rf build"));
        let sneaky = json!({ "run_id": "../../v1/x", "request_id": "r1" });
        assert!(approval_of(Some("approval.request"), &sneaky).is_none(), "an id, never a path");
        let chunk = json!({ "id": "chatcmpl-1", "choices": [{ "delta": { "content": "Да" } }] });
        assert!(approval_of(None, &chunk).is_none() && tool_of(None, &chunk).is_none());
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
        let pretend = Pretend { key: "k-1".into(), ..Pretend::default() };
        *locked(&pretend.pieces) = ["Смотрю цены. ", "Лучший — второй: ", "лёгкий и с долгой батареей."]
            .iter()
            .map(|piece| piece.to_string())
            .collect();
        let address = serve(pretend.clone()).await;
        let layer = TalkLayer::new(None, EventBus::new());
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
        };
        let line = home.line_for(&link.id, &link.title);
        let cell = OwnRulesCell::default();
        if let Some(rules) = rules {
            let _ = cell.set(rules);
        }
        let agent = LinkedAgent::new(link, "k-1".into(), line, client(), home.phone(), cell);
        home.front(agent.clone());
        Bench { layer, agent, home, sent, pretend }
    }

    fn admin() -> crate::talk::origin::Origin {
        let mut origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Text);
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
        assert!(line.contains("готово. Смотрю цены. Лучший — второй"), "{work:?}");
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
        let told = bench.layer.add(admin(), "а по цене?", Some(&work.title), false).await.unwrap();
        assert_eq!(told, "Передала Hermes дополнение к «Сравни три ноутбука». Скажу, когда ответит.");
        until("the agent is asked again", || locked(&bench.pretend.asked).len() == 2).await;
        let again = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        let roles: Vec<&str> = again.iter().map(|message| message["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(again[3]["content"], "а по цене?");
    }

    /// The agent's own `task_step` on DuoWave's work adds a step to it and never ends it; its `desk_card` makes no
    /// twin; an id the line does not know is no work. Words on the way go to the next turn.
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
        assert_eq!(bench.home.call(&key, "desk_card", card.as_object().unwrap()).await.as_deref(), Ok("shown"));
        let listed = bench.agent.list().await;
        assert_eq!(listed.len(), 1, "one work, no twin: {listed:?}");
        assert_eq!((listed[0].id.as_str(), listed[0].line.as_deref()), (seen.id.as_str(), Some("смотрю цены")));
        // Words on the way: the next turn takes them, and the work ends after it.
        bench.agent.tell(&seen.id, "только поезда", When::After).await.unwrap();
        *locked(&bench.pretend.hold) = None;
        hold.notify_one();
        until("the second turn", || locked(&bench.pretend.asked).len() == 2).await;
        let second = locked(&bench.pretend.asked)[1]["messages"].as_array().unwrap().clone();
        assert_eq!(second.last().unwrap()["content"], "только поезда");
        until("the work ends", || bench.agent.result(&seen.id).now_or_never().flatten().is_some()).await;
        assert!(bench.agent.list().await.is_empty());
        assert!(bench.agent.tell(&seen.id, "ещё", When::After).await.is_err(), "after the end, a new work");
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
        assert_eq!((status.state, status.line.as_deref()), (SystemState::Stopped, Some("Остановлено.")));
        assert!(bench.agent.stop(&seen.id).await.is_err(), "an ended work does not stop again");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(bench.sent.lock().unwrap().is_empty(), "no news for the phone");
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
        let gone =
            LinkedAgent::made(link, "k-1".into(), line, client(), bench.home.phone(), None, OwnRulesCell::default());
        assert!(gone.present(), "not checked yet: there");
        until("its check done", || locked(&gone.seen).is_some()).await;
        assert!(!gone.present());
        let refused = gone.start(Start { task: "найди билеты".into(), ..Start::default() }).await.unwrap_err();
        assert_eq!(refused.why, "Hermes сейчас не отвечает.");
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
            Some(Duration::from_millis(300)),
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
        assert!(systems.get(&own.link.system).is_some_and(|system| system.can().build));
        let older =
            keys.create(json!({ "name": "Агент", "grants": GRANTS }).as_object().expect("an object"), None).unwrap();
        let mut kept = links.links();
        kept[0].id = older.key.id.clone();
        settings.set(&AGENT_LINKS, &kept, None).unwrap();
        assert!(!links.has_all_grants(&keys, &older.key.id), "an own agent's key without agent.build");
    }

    /// Hermes asks to allow a command: the work's question, said with «Разрешить?»; a «да» by voice does not allow it,
    /// a tap does, and the answer goes to the run's approval.
    #[tokio::test]
    async fn hermes_asks_to_allow_a_command_and_only_a_tap_allows_it() {
        let bench = bench().await;
        *locked(&bench.pretend.hold) = Some(Arc::new(tokio::sync::Notify::new()));
        let asked = json!({ "run_id": "chatcmpl-9", "request_id": "r9", "command": "rm -rf build", "choices": ["once", "session", "deny"] });
        locked(&bench.pretend.before).push(format!("event: approval.request\ndata: {asked}\n\n"));
        bench.layer.start_anywhere(admin(), "agent-a1b2c3d4e5f6", "почисти сборку").unwrap();
        let layer = bench.layer.clone();
        let work = move || {
            layer.works.all(None, None).into_iter().find(|work| work.system.as_deref() == Some("agent-a1b2c3d4e5f6"))
        };
        until("the question", || work().and_then(|work| work.question).is_some()).await;
        let question = work().unwrap().question.unwrap();
        assert_eq!(question.text, "Hermes спрашивает: rm -rf build. Разрешить?");
        let id = work().unwrap().id;
        let mut by_voice = admin();
        by_voice.via = crate::talk::Via::Voice;
        let kind = crate::talk::asked::Kind::Permission;
        let said = bench.layer.answer(by_voice, &id, kind, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(said, "Это разрешают только кнопкой в пульте.");
        assert!(locked(&bench.pretend.approved).is_empty());
        // A tap in the panel: the same answer, not by voice.
        let said = bench.layer.answer(admin(), &id, kind, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(said, "Разрешаю.");
        until("the approval", || !locked(&bench.pretend.approved).is_empty()).await;
        let approved = locked(&bench.pretend.approved)[0].clone();
        assert_eq!(approved, ("chatcmpl-9".to_string(), json!({ "choice": "once", "request_id": "r9" })));
    }

    /// The built-in agent's rights (docs/plans/one-interface.md, stage 10), as its service would give them.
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
