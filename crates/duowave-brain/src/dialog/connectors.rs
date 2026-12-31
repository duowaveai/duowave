//! A connector is anything the gateway talks to beyond the station: a model (LLM, recognition, voice), the smart home,
//! a messenger, calls, a lookup service, a catalog — and, next, MCP servers and agents (OpenClaw, Hermes). Each one
//! declares itself with a manifest (what it is, whether data leaves the house, what it gives) and reports its state;
//! one that gives the model tools contributes them with the right each tool needs. The registry is how the panel
//! lists them and how a new connector joins without changes to the core (ROADMAP: «участник сообщества добавляет
//! своё подключение, не меняя ядро шлюза»).

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::core::capabilities::CapabilityName;
use crate::core::identity::{can, Principal};
use crate::core::private::{Private, Thing};
use crate::dialog::llm::{LlmPicture, LlmTool, ToolCall};
use crate::dialog::ToolOutcome;
use crate::talk::given::Piece;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorKind {
    /// The voice link to Yandex.
    Station,
    Llm,
    Stt,
    Tts,
    SmartHome,
    Messenger,
    Calls,
    Lookup,
    Catalog,
    Mcp,
    Agent,
    /// Plugins: skills, tools and sources from packages (src/plugins).
    Plugins,
}

/// Every kind with its title for people, in the panel's order.
pub const CONNECTOR_KINDS: &[(ConnectorKind, &str)] = &[
    (ConnectorKind::Station, "Связь с Яндексом"),
    (ConnectorKind::Llm, "Модель для разговора"),
    (ConnectorKind::Stt, "Распознавание речи"),
    (ConnectorKind::Tts, "Голос"),
    (ConnectorKind::SmartHome, "Умный дом"),
    (ConnectorKind::Messenger, "Мессенджеры"),
    (ConnectorKind::Calls, "Звонки"),
    (ConnectorKind::Lookup, "Справки: погода, новости"),
    (ConnectorKind::Catalog, "Каталоги моделей"),
    (ConnectorKind::Mcp, "MCP-серверы: инструменты для модели"),
    (ConnectorKind::Agent, "Помощники-агенты"),
    (ConnectorKind::Plugins, "Приложения: навыки, инструменты и источники"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorManifest {
    /// Stable id: `telegram`, `home-assistant`, `mcp:filesystem`.
    pub id: String,
    pub kind: ConnectorKind,
    pub title: String,
    pub description: String,
    /// Data leaves the house through it (DESIGN.md: whatever goes outside is amber).
    pub cloud: bool,
    /// The env variables it still reads; the ones set up in the panel read none.
    pub env: Vec<String>,
    /// The capabilities it serves when the routes send them its way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<CapabilityName>>,
    /// Where people set it up; none: nowhere (a catalog, an MCP server has its own sheet).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<ConnectorSetup>,
}

/// Where a connector is set up in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectorSetup {
    /// Its own sheet in «Дом» → «Коннекторы» (src/connectors/settings.rs).
    Panel,
    /// «Мозг» → «Модели».
    Brain,
    /// «Голос».
    Voice,
    /// The station's mode on the dashboard.
    Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectorState {
    /// Configured and answering.
    Ready,
    /// Configured; its state is not checked (or not checkable).
    Configured,
    /// Not set up: what it needs is missing. The gateway works without it.
    Unset,
    /// Switched off (its settings kept), or not part of this build.
    Off,
    /// Not in this build, but on the way: people are told it is coming, not asked to configure it.
    Soon,
    /// Configured and failing now.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectorStatus {
    pub state: ConnectorState,
    /// For people: what it uses or why it fails, never a secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl ConnectorStatus {
    pub fn new(state: ConnectorState, detail: Option<String>) -> ConnectorStatus {
        ConnectorStatus { state, detail }
    }

    pub fn ready(detail: impl Into<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Ready, Some(detail.into()))
    }

    pub fn configured(detail: Option<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Configured, detail)
    }

    pub fn unset(detail: impl Into<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Unset, Some(detail.into()))
    }

    pub fn off(detail: impl Into<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Off, Some(detail.into()))
    }

    pub fn soon(detail: impl Into<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Soon, Some(detail.into()))
    }

    pub fn error(detail: impl Into<String>) -> ConnectorStatus {
        ConnectorStatus::new(ConnectorState::Error, Some(detail.into()))
    }
}

/// What a tool runs with: who asked, the signal to stop, and — inside an ear's answer — where its commands for the ear
/// go.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub principal: Principal,
    pub cancel: CancellationToken,
    pub ear: Option<EarAct>,
    /// Where the phrase came from (src/talk): what opened it, on which device. None where nobody said one (a check).
    pub origin: Option<crate::core::origin::Origin>,
    /// What a run leaves beside its text: its act's own line (`ToolOutcome::told`); in a talk of ours, also whose
    /// private words it gave and the question it asks.
    pub told: Told,
}

/// What a run leaves beside its text, read once after it.
#[derive(Debug, Clone, Default)]
pub struct Told {
    left: Arc<std::sync::Mutex<Left>>,
    /// A talk of ours runs the tool: it keeps private words out of all it writes down, and it can hear the answer to
    /// an app's question. Anybody else's run (an agent's, a check) has neither, and the app is told so.
    talk: bool,
    /// The agent's call it runs in (`Origin::call`): a question the home has goes back to it. None — no agent's.
    call: Option<String>,
}

#[derive(Debug, Default)]
struct Left {
    line: Option<String>,
    private: Option<Private>,
    /// The private words are for the person alone (`for_the_person`).
    own: bool,
    asks: Option<Asks>,
    given: Vec<Piece>,
    pictures: Vec<LlmPicture>,
    long: bool,
}

/// An app asked the person something by its tool («Отправить Анне: …?») and waits: a yes or a no on this device is its
/// answer, not the model's. Any other phrase lets the question go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asks {
    /// Whose dialog it is, as the skills' router names it.
    pub capability: CapabilityName,
    pub ttl_ms: u64,
    /// The words that are a yes to this question beside the usual ones («отправляй»), as the app names them.
    pub yes: Vec<String>,
}

impl Told {
    /// Inside a talk of ours (`talk`).
    pub fn in_talk() -> Told {
        Told { talk: true, ..Told::default() }
    }

    pub fn is_talk(&self) -> bool {
        self.talk
    }

    /// Inside an agent's call.
    pub fn in_call(call: &str) -> Told {
        Told { call: Some(call.to_string()), ..Told::default() }
    }

    /// The agent's call it runs in.
    pub fn call(&self) -> Option<&str> {
        self.call.as_deref()
    }

    fn left(&self) -> std::sync::MutexGuard<'_, Left> {
        self.left.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A run's line of what it did, in the person's language (fix 4 of docs/plans/continuous-talk-b9-fixes.md): the
    /// answer says it as it came, and the model never tells the act in its own words. The last one left stands; an
    /// empty line is none.
    pub fn say(&self, line: impl Into<String>) {
        let line = line.into();
        self.left().line = Some(line.trim().to_string()).filter(|line| !line.is_empty());
    }

    /// The line left, taken.
    pub fn take(&self) -> Option<String> {
        self.left().line.take()
    }

    /// What the run gave beside its text (docs/plans/show-in-chat.md): pieces the text names, and its pictures made
    /// small for a model that sees.
    pub fn gave(&self, pieces: Vec<Piece>, pictures: Vec<LlmPicture>) {
        let mut left = self.left();
        left.given.extend(pieces);
        left.pictures.extend(pictures);
    }

    /// The pictures that came with the run's private words; without such words, nobody's.
    pub fn beside(&self, things: Vec<Thing>) {
        if let Some(private) = &mut self.left().private {
            private.things = things;
        }
    }

    /// The run's text is private words the model may read for this answer (core/private.rs, `model_may_read`).
    pub fn private(&self, private: Private) {
        self.left().private = Some(private);
    }

    /// The run's text is private words the app says to the person itself: said as they are, and no model reads them.
    pub fn for_the_person(&self, private: Private) {
        let mut left = self.left();
        left.private = Some(private);
        left.own = true;
    }

    /// The answer after this run may be long and is said whole (`ToolOutcome::long`).
    pub fn at_length(&self) {
        self.left().long = true;
    }

    /// The run's text is the app's question, and its dialog goes on with the person's answer.
    pub fn asks(&self, asks: Asks) {
        self.left().asks = Some(asks);
    }
}

/// The ear a tool's call answers for (src/ear): a tool that acts adds its commands to that answer.
pub use crate::ear::EarAct;

pub type ToolRun =
    Arc<dyn Fn(Map<String, Value>, ToolContext) -> BoxFuture<'static, anyhow::Result<String>> + Send + Sync>;

/// A tool a connector gives the model, with the right its use needs (checked per principal).
#[derive(Clone)]
pub struct ToolContribution {
    pub tool: LlmTool,
    /// The app whose tool it is (a plugin's); None for the core's own. The journal names it on the tool's step.
    pub app: Option<String>,
    pub permission: String,
    pub run: ToolRun,
    /// It changes nothing: it stays offered after a text from outside the house.
    pub read_only: bool,
    /// An app's tool that plays, a station or a track, and asks for nothing dangerous: what it does is heard at once and
    /// undone with a word, so it stays offered after such a text too, as our own `control_playback` does. The radio's
    /// search goes outside, and its «включи» must not go with it.
    pub plays: bool,
    /// Its answer comes from outside the house (a service on the internet): what follows it is tainted.
    pub outside: bool,
    /// Its answer is a ready phrase (the talk's works: «Делаю: …», and their refusals too): said as it is, and the
    /// answer ends there — no second round of the model to retell it. What the model should put into words itself
    /// the tool returns as `ModelWords`.
    pub spoken: bool,
    /// What the history keeps of a spoken answer instead of the phrase (the talk's works: the work's line), asked after
    /// the run with when it began; None keeps the phrase.
    pub kept: Option<ToolKept>,
    /// The home line gives it to agents too (docs/plans/agent-first.md, §7): the grant their key needs and its mark.
    /// None: the face's only.
    pub line: Option<LineUse>,
}

impl ToolContribution {
    /// The same tool, given to agents on the home line by `grant`, with its `mark`.
    pub fn for_line(mut self, grant: &'static str, mark: Mark) -> ToolContribution {
        self.line = Some(LineUse { grant, mark });
        self
    }
}

/// The permission of a tool given to agents on the home line only (`home_brief`, the projects' and works' tools): the
/// face never gets it.
pub const LINE_ONLY: &str = "line-only";

/// What a tool does to the home, for the one control at the home line's door (docs/plans/agent-first.md, §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    /// It only reads.
    Read,
    /// It acts, and the act can be undone: a widget placed, a window opened, a work started.
    Change,
    /// It sends something outside the home, spends money, or writes what other people share: it asks «Разрешить?»
    /// unless the person allowed this agent this tool.
    Outward,
}

impl Mark {
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::Read => "read",
            Mark::Change => "change",
            Mark::Outward => "outward",
        }
    }
}

/// A tool on the home line: the grant an agent's key needs, and what the tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineUse {
    pub grant: &'static str,
    pub mark: Mark,
}

/// What the history keeps of a spoken tool's answer: asked with the call's context and when it began (ms).
pub type ToolKept = Arc<dyn Fn(&ToolContext, u64) -> Option<String> + Send + Sync>;

/// The answer of a spoken tool the model puts into words itself (a question which of two things, a refusal): not a
/// failure, not a ready phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelWords(pub String);

impl std::fmt::Display for ModelWords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ModelWords {}

/// The answer of a spoken tool that did nothing (a refusal the person hears as it is: «Не получилось: …»): said as a
/// ready phrase, and the turn's receipt of the call is `err` (stage 6 of docs/plans/agent-first-decisions.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonWords(pub String);

impl std::fmt::Display for PersonWords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PersonWords {}

/// The tools the connectors give, as the dialog asks for them per speaker (the station's conversations, the
/// panel's check chat).
pub trait ContributedTools: Send + Sync {
    fn tools(&self, principal: &Principal) -> Vec<ToolContribution>;
}

impl ContributedTools for ConnectorRegistry {
    fn tools(&self, principal: &Principal) -> Vec<ToolContribution> {
        ConnectorRegistry::tools(self, principal)
    }
}

/// The connectors' tools offered in one answer: what the model sees, and how to run a call of one.
pub struct ContributedOffer {
    pub tools: Vec<LlmTool>,
    /// Those a turn offers only once it has something for them (`ToolBox::held_back`).
    pub held_back: Vec<LlmTool>,
    index: HashMap<String, ToolContribution>,
}

impl ContributedOffer {
    /// None when there is nothing to offer. A name offered already (the station's tools, an MCP server's) keeps
    /// its owner: the contribution of that name is left out.
    pub fn new(contributions: Vec<ToolContribution>, taken: &[LlmTool]) -> Option<ContributedOffer> {
        let mut index = HashMap::new();
        let mut tools = Vec::new();
        let mut held_back = Vec::new();
        for contribution in contributions {
            let name = contribution.tool.name.clone();
            if taken.iter().any(|tool| tool.name == name) || index.contains_key(&name) {
                continue;
            }
            let waits = [crate::talk::given::SHOW, crate::talk::subject::LOOK].contains(&name.as_str());
            let to = if waits { &mut held_back } else { &mut tools };
            to.push(contribution.tool.clone());
            index.insert(name, contribution);
        }
        (!index.is_empty()).then_some(ContributedOffer { tools, held_back, index })
    }

    pub fn owns(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    /// The app whose tool this is, if an app's (the journal names it on the tool's step).
    pub fn app_of(&self, name: &str) -> Option<&str> {
        self.index.get(name).and_then(|contribution| contribution.app.as_deref())
    }

    /// Whether a tool is still offered after a text from outside the house: it changes nothing, or only what plays.
    pub fn safe(&self, name: &str) -> bool {
        self.index.get(name).is_some_and(|contribution| contribution.read_only || contribution.plays)
    }

    /// Runs the model's call; a failure is an answer the model reads.
    pub async fn run(&self, call: &ToolCall, principal: &Principal, cancel: CancellationToken) -> ToolOutcome {
        self.run_told(call, principal, cancel, None, None, Told::default()).await
    }

    /// The same inside a talk of ours — a station's answer, where a tool that acts adds its commands to it, or the
    /// face's: the caller keeps the outcome's private words out of all it writes down (`ToolOutcome::private`) and
    /// goes on with an app's question (`ToolOutcome::asks`). `origin`: where the phrase came from, for the tools that
    /// keep it (the talk's works).
    pub async fn run_for(
        &self,
        call: &ToolCall,
        principal: &Principal,
        cancel: CancellationToken,
        ear: Option<EarAct>,
        origin: Option<crate::core::origin::Origin>,
    ) -> ToolOutcome {
        self.run_told(call, principal, cancel, ear, origin, Told::in_talk()).await
    }

    async fn run_told(
        &self,
        call: &ToolCall,
        principal: &Principal,
        cancel: CancellationToken,
        ear: Option<EarAct>,
        origin: Option<crate::core::origin::Origin>,
        told: Told,
    ) -> ToolOutcome {
        let Some(contribution) = self.index.get(&call.name) else {
            return ToolOutcome::error(format!("error: {} is not available now", call.name));
        };
        if let Some(error) = &call.error {
            return ToolOutcome::error(format!("error: {error}"));
        }
        let context = ToolContext { principal: principal.clone(), cancel, ear, origin, told: told.clone() };
        let since = crate::utils::time::now_ms();
        let kept_of = context.clone();
        let ran = (contribution.run)(call.input.clone(), context).await;
        let (private, own, asks, given, pictures, long) = {
            let mut left = told.left();
            let gave = (std::mem::take(&mut left.given), std::mem::take(&mut left.pictures));
            (left.private.take(), left.own, left.asks.take(), gave.0, gave.1, left.long)
        };
        let outcome = match ran {
            // An app's question is said as it is, and the answer ends there: the person's reply is the app's. So are
            // private words it says itself.
            Ok(text) if own || asks.is_some() => ToolOutcome { asks, private, ..ToolOutcome::spoken(text) },
            // What somebody wrote to a person of the home is other people's text, whatever the app says of itself.
            Ok(text) if private.is_some() => ToolOutcome { private, ..ToolOutcome::tainted(text) },
            Ok(text) if contribution.outside => ToolOutcome::tainted(text).telling(told.take().unwrap_or_default()),
            Ok(text) if contribution.spoken => ToolOutcome {
                kept: contribution.kept.as_ref().and_then(|kept| kept(&kept_of, since)),
                ..ToolOutcome::spoken(text)
            },
            Ok(text) => ToolOutcome::from(text).telling(told.take().unwrap_or_default()),
            // A refusal: the same words as before, and nothing done.
            Err(error) => match (error.downcast_ref::<ModelWords>(), error.downcast_ref::<PersonWords>()) {
                (Some(words), _) => ToolOutcome::refused(words.0.clone()),
                (None, Some(words)) if contribution.spoken => ToolOutcome {
                    refused: true,
                    kept: contribution.kept.as_ref().and_then(|kept| kept(&kept_of, since)),
                    ..ToolOutcome::spoken(words.0.clone())
                },
                (None, Some(words)) => ToolOutcome::refused(words.0.clone()),
                (None, None) => ToolOutcome::error(format!("error: {error}")),
            },
        };
        ToolOutcome { given, pictures, long, ..outcome }
    }
}

pub trait Connector: Send + Sync {
    /// What it is; read on every look (the panel may move the model between home and the cloud).
    fn manifest(&self) -> ConnectorManifest;
    /// How it is doing now. A failure is a status (`error` with its reason), not a panic.
    fn status(&self) -> BoxFuture<'_, ConnectorStatus>;
    /// Tools for the model: MCP servers and agents give them; most connectors give none.
    fn tools(&self) -> Vec<ToolContribution> {
        Vec::new()
    }
    /// Whether the panel's list of connectors shows it. A built-in source of tools with a section of its own (the
    /// memory) is not a connection to set up.
    fn listed(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConnectorView {
    pub manifest: ConnectorManifest,
    pub status: ConnectorStatus,
}

/// A status check that hangs is an error, not a hung panel.
const STATUS_TIMEOUT: Duration = Duration::from_millis(2000);

/// The connectors the gateway knows, by id. Built-in ones register at start (src/connectors); a plug-in would
/// register the same way. Ids are unique: a second registration of an id is a mistake, not an override.
#[derive(Default)]
pub struct ConnectorRegistry {
    connectors: RwLock<Vec<Arc<dyn Connector>>>,
}

impl ConnectorRegistry {
    pub fn new() -> ConnectorRegistry {
        ConnectorRegistry::default()
    }

    pub fn register(&self, connector: Arc<dyn Connector>) -> anyhow::Result<()> {
        let id = connector.manifest().id;
        let mut connectors = self.connectors.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if connectors.iter().any(|known| known.manifest().id == id) {
            anyhow::bail!("connector {id} is registered twice");
        }
        connectors.push(connector);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Connector>> {
        self.list().into_iter().find(|connector| connector.manifest().id == id)
    }

    /// In the order they registered.
    pub fn list(&self) -> Vec<Arc<dyn Connector>> {
        self.connectors.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Every connector with its state, checked at once; a slow check reads as an error.
    pub async fn views(&self) -> Vec<ConnectorView> {
        let connectors: Vec<Arc<dyn Connector>> =
            self.list().into_iter().filter(|connector| connector.listed()).collect();
        let checks = connectors.iter().map(|connector| async move {
            ConnectorView { manifest: connector.manifest(), status: checked(connector.as_ref()).await }
        });
        futures::future::join_all(checks).await
    }

    /// The tools the connectors give agents on the home line, of those the key's grants open.
    pub fn line_tools(&self, principal: &Principal) -> Vec<ToolContribution> {
        self.list()
            .iter()
            .flat_map(|connector| connector.tools())
            .filter(|contribution| contribution.line.is_some_and(|line| can(Some(principal), line.grant)))
            .collect()
    }

    /// The tools the connectors give, of those the principal may use. A tool of the agents' line only is never the
    /// face's, not even for an admin's «*».
    pub fn tools(&self, principal: &Principal) -> Vec<ToolContribution> {
        self.list()
            .iter()
            .flat_map(|connector| connector.tools())
            .filter(|contribution| contribution.permission != LINE_ONLY)
            .filter(|contribution| can(Some(principal), &contribution.permission))
            .collect()
    }
}

async fn checked(connector: &dyn Connector) -> ConnectorStatus {
    match tokio::time::timeout(STATUS_TIMEOUT, connector.status()).await {
        Ok(status) => status,
        Err(_) => ConnectorStatus::error(crate::tr!(services::did_not_answer_in)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::{api_key_principal, system};
    use futures::FutureExt;

    struct Fake {
        id: &'static str,
        delay: Duration,
        tool_permission: Option<&'static str>,
    }

    impl Connector for Fake {
        fn manifest(&self) -> ConnectorManifest {
            ConnectorManifest {
                id: self.id.into(),
                kind: ConnectorKind::Mcp,
                title: self.id.into(),
                description: String::new(),
                cloud: false,
                env: Vec::new(),
                capabilities: None,
                setup: None,
            }
        }

        fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
            let delay = self.delay;
            async move {
                tokio::time::sleep(delay).await;
                ConnectorStatus::configured(None)
            }
            .boxed()
        }

        fn tools(&self) -> Vec<ToolContribution> {
            self.tool_permission
                .map(|permission| ToolContribution {
                    line: None,
                    app: None,
                    tool: LlmTool {
                        name: format!("{}_tool", self.id),
                        description: String::new(),
                        parameters: Value::Null,
                    },
                    permission: permission.into(),
                    run: Arc::new(|_, _| async { Ok(String::new()) }.boxed()),
                    read_only: false,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                })
                .into_iter()
                .collect()
        }
    }

    fn fake(id: &'static str) -> Arc<Fake> {
        Arc::new(Fake { id, delay: Duration::ZERO, tool_permission: None })
    }

    #[test]
    fn refuses_a_second_connector_with_the_same_id() {
        let registry = ConnectorRegistry::new();
        registry.register(fake("telegram")).unwrap();
        assert!(registry.register(fake("telegram")).is_err());
        assert!(registry.get("telegram").is_some());
        assert_eq!(registry.list().len(), 1);
    }

    #[tokio::test]
    async fn reads_a_check_that_hangs_as_an_error() {
        let registry = ConnectorRegistry::new();
        registry.register(fake("quick")).unwrap();
        registry
            .register(Arc::new(Fake { id: "slow", delay: Duration::from_secs(10), tool_permission: None }))
            .unwrap();
        let views = registry.views().await;
        assert_eq!(views[0].status, ConnectorStatus::configured(None));
        assert_eq!(views[1].status, ConnectorStatus::error("не ответил вовремя"));
    }

    #[test]
    fn gives_each_principal_the_tools_it_may_use() {
        let registry = ConnectorRegistry::new();
        registry
            .register(Arc::new(Fake { id: "home", delay: Duration::ZERO, tool_permission: Some("use:smart_home") }))
            .unwrap();
        registry
            .register(Arc::new(Fake { id: "files", delay: Duration::ZERO, tool_permission: Some("mcp.use") }))
            .unwrap();
        let key = api_key_principal("k", "script", &["mcp.use".into()]);
        let names = |principal: &Principal| -> Vec<String> {
            registry.tools(principal).into_iter().map(|contribution| contribution.tool.name).collect()
        };
        assert_eq!(names(&key), ["files_tool"]);
        assert_eq!(names(&system()), ["home_tool", "files_tool"]);
    }

    #[test]
    fn names_kinds_as_the_panel_reads_them() {
        assert_eq!(serde_json::to_value(ConnectorKind::SmartHome).unwrap(), "smart_home");
        assert_eq!(serde_json::to_value(ConnectorState::Configured).unwrap(), "configured");
        assert_eq!(CONNECTOR_KINDS.len(), 12);
    }

    fn contribution(
        name: &str,
        read_only: bool,
        outside: bool,
        answer: Result<&'static str, &'static str>,
    ) -> ToolContribution {
        ToolContribution {
            line: None,
            app: None,
            tool: LlmTool { name: name.into(), description: String::new(), parameters: Value::Null },
            permission: "use:plugins".into(),
            run: Arc::new(move |_, _| {
                async move { answer.map(str::to_string).map_err(|error| anyhow::anyhow!(error)) }.boxed()
            }),
            read_only,
            plays: false,
            outside,
            spoken: false,
            kept: None,
        }
    }

    fn call(name: &str) -> ToolCall {
        ToolCall { id: "1".into(), name: name.into(), input: Map::new(), error: None, written: None }
    }

    #[tokio::test]
    async fn offers_the_contributed_tools_whose_names_are_free_and_marks_what_came_from_outside() {
        let taken = vec![LlmTool { name: "set_timer".into(), description: String::new(), parameters: Value::Null }];
        assert!(ContributedOffer::new(Vec::new(), &taken).is_none());
        let offer = ContributedOffer::new(
            vec![
                contribution("set_timer", true, false, Ok("чужой")),
                contribution("radio_search", true, true, Ok("[\"Джаз\"]")),
                contribution("radio_search", false, false, Ok("второй")),
                contribution("broken", false, false, Err("упал")),
                ToolContribution { plays: true, ..contribution("radio_play", false, true, Ok("играет")) },
            ],
            &taken,
        )
        .unwrap();
        let names: Vec<&str> = offer.tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["radio_search", "broken", "radio_play"]);
        assert!(!offer.owns("set_timer"), "a station's tool keeps its owner");
        assert!(offer.safe("radio_search") && !offer.safe("broken"));
        // A search of the radio's own took its own play away till 31.12: the station it found could not be turned on.
        assert!(offer.safe("radio_play"), "all it changes is what plays");
        let found = offer.run(&call("radio_search"), &system(), CancellationToken::new()).await;
        assert_eq!(found, ToolOutcome::tainted("[\"Джаз\"]"));
        let failed = offer.run(&call("broken"), &system(), CancellationToken::new()).await;
        assert_eq!(failed, ToolOutcome::error("error: упал"));
        let missing = offer.run(&call("nothing"), &system(), CancellationToken::new()).await;
        assert!(missing.is_error);
    }

    /// Stage 6 of docs/plans/agent-first-decisions.md: a refusal in words is read as before, and marked as nothing
    /// done; a spoken tool's refusal for the person is still said as it is.
    #[tokio::test]
    async fn a_refusal_in_words_is_marked_as_nothing_done() {
        let refusing = |name: &str, spoken: bool, error: fn() -> anyhow::Error| ToolContribution {
            run: Arc::new(move |_, _| async move { Err(error()) }.boxed()),
            spoken,
            ..contribution(name, false, false, Ok(""))
        };
        let offer = ContributedOffer::new(
            vec![
                refusing("ask_back", false, || ModelWords("Which work?".into()).into()),
                refusing("say_no", true, || PersonWords("Не получилось: нечего добавить.".into()).into()),
                refusing("say_no_quietly", false, || PersonWords("Нечего добавить.".into()).into()),
            ],
            &[],
        )
        .unwrap();
        let asked = offer.run(&call("ask_back"), &system(), CancellationToken::new()).await;
        assert_eq!(asked, ToolOutcome::refused("Which work?"));
        assert!(!asked.is_error && !asked.spoken);
        let said = offer.run(&call("say_no"), &system(), CancellationToken::new()).await;
        assert!(said.refused && said.spoken && !said.is_error, "{said:?}");
        assert_eq!(said.content, "Не получилось: нечего добавить.");
        let quiet = offer.run(&call("say_no_quietly"), &system(), CancellationToken::new()).await;
        assert_eq!(quiet, ToolOutcome::refused("Нечего добавить."));
    }
}
