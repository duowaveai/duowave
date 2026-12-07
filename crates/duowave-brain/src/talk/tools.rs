//! The brain's tools in a talk without a station: what the station's conversation offers, without its commands. The
//! gateway's own lookups (the weather, the news, the smart home) go the road the station's do — the tool's intent,
//! the router, the skill — only Yandex is never there; the MCP servers are the ones open to the voice (the
//! microphone hears the room); the connectors give the apps' and the memory's tools. «Сейчас посмотрю.» after a
//! second of waiting, three rounds, and after a text from outside the house only the tools that change nothing.

use std::sync::Arc;

use futures::future::BoxFuture;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::origin::COMPUTER;
use super::{Brain, Parts, TalkEvent};
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestHandle, RequestPhase};
use crate::dialog::connectors::ContributedOffer;
use crate::dialog::llm::{LlmTool, ToolCall};
use crate::dialog::{ToolBox, ToolOutcome, LOOKUP_FILLER};
use crate::skills::capabilities::{is_capability, CapabilityName};
use crate::skills::router::{Resolution, RESTRICTED};
use crate::skills::skill::ExecutionContext;
use crate::skills::tools::{tools_for, without_doubles, ToolsKind, SAFE_AFTER_OUTSIDE};

/// What the model reads when a lookup has no way here: the station is not there, and Yandex is never asked.
const NOT_HERE: &str =
    "Not available on this computer yet: tell the user in one short sentence that you cannot do this here yet.";
const NOT_ALLOWED: &str =
    "Not allowed for this person: tell the user in one short sentence that this is not permitted.";

/// What one talk's tools need: the talk's parts, who speaks, the phrase, the request's trip and the talk's events.
pub(crate) struct Deps {
    pub parts: Parts,
    pub principal: Principal,
    pub text: String,
    /// Where the phrase came from: the tools that keep it (the works) record it.
    pub origin: super::Origin,
    pub trip: Arc<RequestHandle>,
    pub events: mpsc::UnboundedSender<TalkEvent>,
    pub brain: Brain,
    /// The tools of the place: a device with hands gets its commands too.
    pub kind: ToolsKind,
}

/// Whether a capability's route lets our side serve it: a server or an app bound to one is offered only then.
fn ours(parts: &Parts) -> impl Fn(CapabilityName) -> bool {
    let routes = parts.skills.router.routes().describe();
    move |capability| routes.get(&capability).is_some_and(|route| route.split(',').any(|step| step == "own"))
}

/// The MCP servers' tools for one answer of the talk (src/mcp gives them, a floor above).
pub trait ServerTools: Send + Sync {
    fn tools(&self) -> &[LlmTool];
    /// «Подключения» for the stable part of the prompt.
    fn instructions(&self) -> &str;
    fn owns(&self, name: &str) -> bool;
    /// It changes nothing: still offered after a text from outside the house.
    fn safe(&self, name: &str) -> bool;
    /// The server of a tool: its title, and whether it is outside the house.
    fn server_of(&self, name: &str) -> Option<(String, bool)>;
    /// Runs a call; an error when the one who asked cancelled it.
    fn run<'a>(
        &'a self,
        call: &'a ToolCall,
        cancel: &'a CancellationToken,
        origin: Option<crate::core::origin::Origin>,
    ) -> BoxFuture<'a, Result<ToolOutcome, String>>;
}

/// Where the talk takes the MCP servers' tools from (src/mcp: the MCP service).
pub trait McpTools: Send + Sync {
    /// The servers' tools open to the voice for this person, with the capabilities our side may serve.
    fn offer_by_voice(
        &self,
        principal: &Principal,
        capability_allowed: &dyn Fn(CapabilityName) -> bool,
    ) -> Option<Arc<dyn ServerTools>>;
}

/// Where a toolbox's tools come from: the MCP servers open to the voice, the connectors' (the apps', the memory's,
/// the works'); the rest are ours (`TOOLS`). Thinking's catalog groups them by it (thinking/catalog.rs).
#[derive(Clone, Default)]
pub struct Sources {
    pub mcp: Option<Arc<dyn ServerTools>>,
    pub contributed: Option<Arc<ContributedOffer>>,
}

/// The talk's toolbox; None when the model takes no tools or there is nothing to offer.
pub(crate) fn toolbox(deps: Deps) -> Option<ToolBox> {
    toolbox_with(deps).map(|(toolbox, _)| toolbox)
}

/// The talk's toolbox and where its tools come from.
pub(crate) fn toolbox_with(deps: Deps) -> Option<(ToolBox, Sources)> {
    let parts = &deps.parts;
    if !parts.dialog.tools_enabled() {
        return None;
    }
    let allowed = ours(parts);
    let mcp = parts.mcp.offer_by_voice(&deps.principal, &allowed);
    let mut tools = tools_for(deps.kind, Some(&deps.principal));
    if let Some(mcp) = &mcp {
        tools.extend(mcp.tools().iter().cloned());
    }
    let contributions = (parts.connector_tools)(&deps.principal)
        .into_iter()
        .filter(|contribution| {
            contribution.permission.strip_prefix("use:").and_then(is_capability).is_none_or(&allowed)
        })
        .collect();
    let contributed = ContributedOffer::new(contributions, &tools).map(Arc::new);
    if let Some(contributed) = &contributed {
        tools.extend(contributed.tools.iter().cloned());
    }
    without_doubles(&mut tools);
    if tools.is_empty() {
        return None;
    }
    let deps = Arc::new(deps);
    let (run_mcp, run_contributed) = (mcp.clone(), contributed.clone());
    let mut toolbox = ToolBox::new(tools, move |call: ToolCall, cancel: CancellationToken| {
        let (deps, mcp, contributed) = (deps.clone(), run_mcp.clone(), run_contributed.clone());
        async move { run(&deps, mcp, contributed, call, cancel).await }
    });
    toolbox.filler = Some(LOOKUP_FILLER);
    // A call cut by the spoken answer's limit (a long wish): the model tries again, shorter.
    toolbox.cut_note = Some(crate::dialog::speech_cut_note);
    if let Some(mcp) = &mcp {
        toolbox.rounds = Some(3);
        toolbox.instructions = Some(mcp.instructions().to_string());
    } else if contributed.is_some() {
        toolbox.rounds = Some(3);
    }
    let sources = Sources { mcp: mcp.clone(), contributed: contributed.clone() };
    toolbox.safe_after_taint = Some(Arc::new(move |offered: &[LlmTool]| {
        offered
            .iter()
            .filter(|tool| {
                SAFE_AFTER_OUTSIDE.contains(&tool.name.as_str())
                    || mcp.as_ref().is_some_and(|mcp| mcp.owns(&tool.name) && mcp.safe(&tool.name))
                    || contributed.as_ref().is_some_and(|offer| offer.owns(&tool.name) && offer.safe(&tool.name))
            })
            .cloned()
            .collect()
    }));
    Some((toolbox, sources))
}

/// One call of the model's: the trip and the talk's events show which tool works — never its arguments — and the
/// brain thinks again once it returned.
async fn run(
    deps: &Deps,
    mcp: Option<Arc<dyn ServerTools>>,
    contributed: Option<Arc<ContributedOffer>>,
    call: ToolCall,
    cancel: CancellationToken,
) -> anyhow::Result<ToolOutcome> {
    let working = |by: Place, name: &str| {
        deps.trip.step(RequestPhase::Tool, Some(by), Some(name));
        let _ = deps.events.send(TalkEvent::Tool { name: name.to_string() });
    };
    let thinking = || deps.trip.step(RequestPhase::Think, Some(deps.brain.by), Some(&deps.brain.what));
    if let Some(offer) = contributed.filter(|offer| offer.owns(&call.name)) {
        working(Place::Own, &call.name);
        // An app's tool: the journal names the app on the step (docs/plans/start-desk.md, «Поставить на стол?»).
        if let Some(app) = offer.app_of(&call.name) {
            deps.trip.app_step(RequestPhase::Tool, Some(Place::Own), None, app);
        }
        // No station answers here: a tool that plays or speaks through one has nowhere to send its commands.
        let origin = Some(deps.origin.clone());
        let outcome = offer.run_for(&call, &deps.principal, cancel, None, origin).await;
        thinking();
        return Ok(outcome);
    }
    if let Some(mcp) = mcp.filter(|mcp| mcp.owns(&call.name)) {
        let server = mcp.server_of(&call.name);
        let by = if server.as_ref().is_some_and(|(_, cloud)| *cloud) { Place::Cloud } else { Place::Own };
        working(by, server.as_ref().map_or(call.name.as_str(), |(title, _)| title.as_str()));
        let outcome = mcp
            .run(&call, &cancel, Some(deps.origin.clone()))
            .await
            .map_err(|cancelled| anyhow::anyhow!("{cancelled}"))?;
        thinking();
        return Ok(outcome);
    }
    let intent = match deps.parts.skills.intent_of(&call) {
        Ok(intent) => intent,
        Err(error) => return Ok(ToolOutcome::error(format!("error: {error}"))),
    };
    let info = intent.capability.info();
    if info.station {
        return Ok(ToolOutcome::from(NOT_HERE));
    }
    // Yandex is never there for a talk without a station: its route says «not here yet».
    let skill = match deps.parts.skills.router.resolve(&intent, false, Some(&deps.principal)) {
        Resolution::Own(skill) => skill,
        Resolution::Unsupported { reason } if reason == RESTRICTED => return Ok(ToolOutcome::from(NOT_ALLOWED)),
        Resolution::Unsupported { .. } | Resolution::Yandex => return Ok(ToolOutcome::from(NOT_HERE)),
    };
    working(Place::Own, info.title);
    let context = ExecutionContext {
        text: deps.text.clone(),
        cancel,
        speaker: Some(deps.principal.clone()),
        language: crate::locale::of_phrase(None, None, &deps.text),
        ..ExecutionContext::new(COMPUTER, chrono::Utc::now())
    };
    let outcome = skill.execute(&intent, &context).await?;
    thinking();
    // The skill's commands for a station (the weather on its display) have nowhere to go here: its words do.
    let content = outcome.data.or(outcome.speech).unwrap_or_else(|| "done".into());
    // Headlines are other people's text: after them the model is offered nothing that acts.
    Ok(if intent.capability == CapabilityName::News {
        ToolOutcome::tainted(content)
    } else {
        ToolOutcome::from(content)
    })
}
