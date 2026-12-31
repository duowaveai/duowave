//! The brain's tools in a talk without a station: what the station's conversation offers, without its commands. The
//! gateway's own lookups (the weather, the news, the smart home) go the road the station's do — the tool's intent,
//! the router, the skill — only Yandex is never there; the MCP servers are the ones open to the voice (the
//! microphone hears the room); the connectors give the apps' and the memory's tools. «Сейчас посмотрю.» after a
//! second of waiting, three rounds, and after a text from outside the house only the tools that change nothing.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::origin::COMPUTER;
use super::{Brain, Parts, TalkEvent};
use crate::core::identity::Principal;
use crate::core::requests::{Place, RequestHandle, RequestPhase};
use crate::dialog::connectors::ContributedOffer;
use crate::dialog::llm::{LlmTool, ToolCall};
use crate::dialog::{ToolBox, ToolOutcome, LOOKUP_FILLER};
use crate::door::{Doing, DoingKind};
use crate::skills::capabilities::{is_capability, CapabilityName};
use crate::skills::router::{Resolution, RESTRICTED};
use crate::skills::skill::ExecutionContext;
use crate::skills::tools::{tools_with, without_doubles, ToolsKind, SAFE_AFTER_OUTSIDE};

/// What the model reads when a lookup has no way here: the station is not there, and Yandex is never asked. Nothing
/// was done, and the model says so plainly (stage 6 of docs/plans/agent-first-decisions.md).
const NOT_HERE: &str = "Not done: this device cannot do this. Tell the person plainly in one short sentence that you \
                        cannot do it here; never say it is done.";
const NOT_ALLOWED: &str =
    "Not allowed for this person: tell the user in one short sentence that this is not permitted.";

/// The words for a call this device has no way for: where in the home it can be done, when a speaker can («здесь не
/// могу, могу на колонке»).
fn not_here(capability: CapabilityName, speakers: &[crate::door::Device], device: &str) -> String {
    match super::recent::speaker_of(speakers, device, Some(capability.as_str())) {
        None => NOT_HERE.to_string(),
        Some(there) => format!(
            "Not done: this device cannot do this, but {there} can. Tell the person plainly in one short sentence \
             that you cannot do it here, and that they can ask you on {there}; never say it is done."
        ),
    }
}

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
    /// The home's devices, as Thinking knows them: a call this device has no way for says where it can be done, and
    /// what of a speaker's own this device declares among its hands (the computer's timers) it does here.
    pub speakers: Vec<crate::door::Device>,
    /// An app's name for people, by its id: an app's tool at work is named by it (the hand check of 11.12, finding
    /// 20). None where nobody gives the apps' names: the tool goes unnamed.
    pub titles: Option<crate::thinking::catalog::AppTitles>,
}

impl Deps {
    /// The language of the talk: its origin's, else the phrase's letters.
    fn lang(&self) -> String {
        self.origin.language.clone().unwrap_or_else(|| crate::locale::of_phrase(None, None, &self.text))
    }

    /// The hands' groups this device declares (the computer's `timers`): those of a speaker's capabilities it serves.
    fn own(&self) -> Vec<String> {
        super::recent::own_of(&self.speakers, &self.origin.device)
    }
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
    /// The tool searches the web or reads its pages.
    fn reaches_web(&self, name: &str) -> bool {
        let _ = name;
        false
    }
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
    let mut tools = tools_with(deps.kind, &deps.own(), Some(&deps.principal));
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
    // The files the person sent to this chat: the prompt names them, so they can be shown from the first round.
    let has_files = !parts.talk.chat_files(&deps.origin.device).is_empty();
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
    toolbox.held_back = contributed.as_ref().map(|offer| offer.held_back.clone()).unwrap_or_default();
    toolbox.has_to_show = has_files;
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

/// A tool's short name for people (the hand check of 11.12, finding 20): an app's tool by its app's name, a
/// connection's by the connection's title, ours by the language pack's word for it (thinking/words.rs), in `lang`.
/// None: the tool has none, and the screen says a plain «Смотрю…» — never the tool's id. The one source for every
/// door: the computer's turn here, the station's session (duowave-yandex-station) too.
pub fn name_for_people(
    titles: Option<&crate::thinking::catalog::AppTitles>,
    lang: &str,
    mcp: Option<&dyn ServerTools>,
    contributed: Option<&ContributedOffer>,
    name: &str,
) -> Option<String> {
    if let Some(offer) = contributed.filter(|offer| offer.owns(name)) {
        if let Some(app) = offer.app_of(name) {
            return titles.and_then(|titles| titles(app)).filter(|title| !title.trim().is_empty());
        }
    } else if let Some((title, _)) = mcp.filter(|mcp| mcp.owns(name)).and_then(|mcp| mcp.server_of(name)) {
        return Some(title).filter(|title| !title.trim().is_empty());
    }
    crate::thinking::words::of(lang).tool(name).map(str::to_string)
}

/// What a call does, for the screen's one line (docs/plans/chat-flow.md, section 1). `web`: the tool reaches the web;
/// `named`: its name for people (`name_for_people`). A tool of the works acts for the person, it asks nobody: no word.
pub fn doing_of(call: &ToolCall, web: bool, named: Option<&str>) -> Doing {
    if web {
        return web_doing(&call.input);
    }
    match crate::thinking::catalog::builtin_group_of(&call.name) {
        Some("works") => Doing::of(DoingKind::Other),
        _ => Doing::at(named),
    }
}

/// What a tool of the web does, by its arguments: an address is a page to read, anything else is looked for.
pub fn web_doing(arguments: &Map<String, Value>) -> Doing {
    let address = ["url", "urls", "uri", "link"].iter().find_map(|name| match arguments.get(*name)? {
        Value::Array(many) => many.first()?.as_str(),
        one => one.as_str(),
    });
    match address.filter(|address| !address.trim().is_empty()) {
        Some(address) => Doing::page(address),
        None => Doing::of(DoingKind::Search),
    }
}

/// One call of the model's: the trip and the talk's events show which tool works, by its name for people — never its
/// id or its arguments — and the brain thinks again once it returned.
async fn run(
    deps: &Deps,
    mcp: Option<Arc<dyn ServerTools>>,
    contributed: Option<Arc<ContributedOffer>>,
    call: ToolCall,
    cancel: CancellationToken,
) -> anyhow::Result<ToolOutcome> {
    let named = name_for_people(deps.titles.as_ref(), &deps.lang(), mcp.as_deref(), contributed.as_deref(), &call.name);
    let working = |by: Place| {
        deps.trip.step(RequestPhase::Tool, Some(by), named.as_deref());
        let _ = deps.events.send(TalkEvent::Tool { name: named.clone() });
        let web = mcp.as_ref().is_some_and(|mcp| mcp.owns(&call.name) && mcp.reaches_web(&call.name));
        let _ = deps.events.send(TalkEvent::Doing(doing_of(&call, web, named.as_deref())));
    };
    let thinking = || {
        deps.trip.step(RequestPhase::Think, Some(deps.brain.by), Some(&deps.brain.what));
        let _ = deps.events.send(TalkEvent::Doing(Doing::of(DoingKind::Think)));
    };
    if let Some(offer) = contributed.as_ref().filter(|offer| offer.owns(&call.name)) {
        working(Place::Own);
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
    if let Some(mcp) = mcp.as_ref().filter(|mcp| mcp.owns(&call.name)) {
        let server = mcp.server_of(&call.name);
        let by = if server.as_ref().is_some_and(|(_, cloud)| *cloud) { Place::Cloud } else { Place::Own };
        working(by);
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
    let not_here = || ToolOutcome::refused(not_here(intent.capability, &deps.speakers, &deps.origin.device));
    // A speaker's own is done here only when this device declares it among its hands (the computer's timers, which
    // the gateway keeps and rings: stage 6 of docs/plans/agent-first-decisions.md).
    if info.station && !deps.own().iter().any(|group| group == intent.capability.as_str()) {
        return Ok(not_here());
    }
    // Yandex is never there for a talk without a station: its route says «not here yet».
    let skill = match deps.parts.skills.router.resolve(&intent, false, Some(&deps.principal)) {
        Resolution::Own(skill) => skill,
        Resolution::Unsupported { reason } if reason == RESTRICTED => return Ok(ToolOutcome::refused(NOT_ALLOWED)),
        Resolution::Unsupported { .. } | Resolution::Yandex => return Ok(not_here()),
    };
    working(Place::Own);
    let context = ExecutionContext {
        text: deps.text.clone(),
        // The home's clock, not the skills' default (26.12: «напомни в 23:30» in the chat was set by Moscow's).
        timezone: crate::dialog::llm::limits::home_timezone(),
        cancel,
        speaker: Some(deps.principal.clone()),
        language: crate::locale::of_phrase(None, None, &deps.text),
        asked: Some(deps.origin.clone()),
        ..ExecutionContext::new(COMPUTER, chrono::Utc::now())
    };
    let outcome = skill.execute(&intent, &context).await?.whole().await?;
    thinking();
    // Any skill's card stands under the answer, as on the quick path (docs/plans/landing-chat-tasks.md §4.3): a
    // reminder's, the weather's. A tool kept the words and dropped the card (the hand check of 11.12, finding 2).
    deps.parts.talk.skill_card(&deps.origin.device, deps.origin.thread.as_deref(), outcome.card.clone());
    // The skill's commands for a station (the weather on its display) have nowhere to go here: its words do — a
    // lookup's to the model, an act's said as its own line.
    Ok(outcome.into_tool(intent.capability))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::door::{hands::HandSpec, Device, Kind};

    fn station(device: &str, room: Option<&str>, groups: &[&str]) -> Device {
        Device {
            device: device.into(),
            room: room.map(str::to_string),
            kind: Kind::Station,
            screen: false,
            speaker: true,
            hands: groups.iter().map(|group| HandSpec::group(group, group)).collect(),
            busy: false,
            plays: None,
            volume: None,
        }
    }

    /// docs/plans/chat-flow.md, section 1: a tool of the web is a search or a page's site, any other what is looked at.
    #[test]
    fn a_call_is_told_by_what_it_does_for_the_person() {
        let call = |name: &str, input: Value| ToolCall {
            id: "c1".into(),
            name: name.into(),
            input: input.as_object().unwrap().clone(),
            error: None,
            written: None,
        };
        let search = call("exa_search", serde_json::json!({ "query": "синтезаторы" }));
        assert_eq!(doing_of(&search, true, Some("Exa")), Doing::of(DoingKind::Search));
        let page = call("exa_fetch", serde_json::json!({ "urls": ["https://www.thomann.example/x?a=1"] }));
        assert_eq!(doing_of(&page, true, Some("Exa")).site.as_deref(), Some("thomann.example"));
        let weather = call("weather_now", serde_json::json!({}));
        assert_eq!(doing_of(&weather, false, Some("Погода")).name.as_deref(), Some("Погода"));
        assert_eq!(doing_of(&weather, false, None), Doing::of(DoingKind::Other), "never the tool's id");
        let give = call("work_start", serde_json::json!({ "brief": "x" }));
        assert_eq!(doing_of(&give, false, Some("Работы")), Doing::of(DoingKind::Other));
    }

    /// The hand check of 11.12, finding 20: the one source of a tool's name for people, for the computer's turn and
    /// the station's session alike — an app's tool by its app's title, ours by the pack's word in the phrase's
    /// language, never the tool's id.
    #[test]
    fn a_tool_is_named_for_people_by_its_app_or_by_the_packs_word() {
        use crate::dialog::connectors::ToolContribution;
        use futures::FutureExt;
        let app_tool = ToolContribution {
            line: None,
            app: Some("p-currency".into()),
            tool: LlmTool {
                name: "currency_rate".into(),
                description: String::new(),
                parameters: serde_json::Value::Null,
            },
            permission: "use:plugins".into(),
            run: Arc::new(|_, _| async { Ok(String::new()) }.boxed()),
            read_only: true,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
        };
        let offer = ContributedOffer::new(vec![app_tool], &[]).unwrap();
        let titles: crate::thinking::catalog::AppTitles =
            Arc::new(|id: &str| (id == "p-currency").then(|| "Курсы валют".to_string()));
        let named = |titles: Option<&crate::thinking::catalog::AppTitles>, lang: &str, name: &str| {
            name_for_people(titles, lang, None, Some(&offer), name)
        };
        assert_eq!(named(Some(&titles), "ru", "currency_rate").as_deref(), Some("Курсы валют"));
        assert_eq!(named(None, "ru", "currency_rate"), None, "no titles: no name, never the id");
        assert_eq!(named(Some(&titles), "ru", "get_weather").as_deref(), Some("погода"));
        assert_eq!(named(Some(&titles), "en", "get_weather").as_deref(), Some("weather"));
    }

    #[test]
    fn a_thing_this_device_cannot_do_says_where_in_the_home_it_can() {
        let alarms = CapabilityName::Alarms;
        // No speaker with alarms: just «not here», never «done».
        assert_eq!(not_here(alarms, &[], COMPUTER), NOT_HERE);
        assert_eq!(not_here(alarms, &[station("kitchen", Some("Кухня"), &["volume"])], COMPUTER), NOT_HERE);
        // The device itself does not count.
        assert_eq!(not_here(alarms, &[station("kitchen", Some("Кухня"), &["alarms"])], "kitchen"), NOT_HERE);
        let one = not_here(alarms, &[station("kitchen", Some("Кухня"), &["alarms", "volume"])], COMPUTER);
        assert!(one.contains("but the speaker (Кухня) can") && one.contains("never say it is done"), "{one}");
        let two = not_here(
            alarms,
            &[station("kitchen", Some("Кухня"), &["alarms"]), station("hall", Some("Зал"), &["alarms"])],
            COMPUTER,
        );
        assert!(two.contains("the speaker (Кухня, Зал)"), "{two}");
        let unnamed = not_here(alarms, &[station("kitchen", None, &["alarms"])], COMPUTER);
        assert!(unnamed.contains("but the speaker can"), "{unnamed}");
        // A computer with a speaker is no «колонка».
        let computer = Device { kind: Kind::Computer, ..station("pc", None, &["alarms"]) };
        assert_eq!(not_here(alarms, &[computer], "kitchen"), NOT_HERE);
    }

    /// Stage 6: the computer that declares its timers is offered their tools in a conversation, and nothing else of
    /// a speaker's.
    #[test]
    fn the_computer_with_its_timers_is_offered_their_tools_and_no_other_speakers_own() {
        let computer = Device { kind: Kind::Computer, ..station(COMPUTER, None, &["timers"]) };
        let own = crate::talk::recent::own_of(std::slice::from_ref(&computer), COMPUTER);
        assert_eq!(own, ["timers"]);
        let names = |tools: Vec<LlmTool>| tools.into_iter().map(|tool| tool.name).collect::<Vec<_>>();
        let offered = names(tools_with(ToolsKind::Conversation, &own, None));
        assert!(offered.iter().any(|name| name == "set_timer") && offered.iter().any(|name| name == "manage_timer"));
        for theirs in ["set_alarm", "set_volume", "control_playback", "play_music"] {
            assert!(!offered.iter().any(|name| name == theirs), "{theirs} in {offered:?}");
        }
        let without = names(tools_with(ToolsKind::Conversation, &[], None));
        assert!(!without.iter().any(|name| name == "set_timer"), "no timers without the hand: {without:?}");
    }

    /// The owner's rule of 11.12 for finding 1: what the computer may do follows from the hands it declares, for any
    /// capability of a speaker's own, not only its timers. Declaring one, it is offered every tool of that one, every
    /// tool of what needs no speaker, and no tool of another speaker's.
    #[test]
    fn a_computer_is_offered_the_tools_of_whatever_it_declares_and_no_other_speakers_own() {
        use crate::core::capabilities::CAPABILITY_NAMES;
        use crate::skills::tools::TOOLS;
        let speakers = CAPABILITY_NAMES.iter().filter(|name| name.info().station);
        for declared in std::iter::once(None).chain(speakers.map(|name| Some(name.as_str()))) {
            let hands: Vec<&str> = declared.into_iter().collect();
            let computer = Device { kind: Kind::Computer, ..station(COMPUTER, None, &hands) };
            let own = crate::talk::recent::own_of(std::slice::from_ref(&computer), COMPUTER);
            assert_eq!(own, hands);
            let offered: Vec<String> =
                tools_with(ToolsKind::Conversation, &own, None).into_iter().map(|tool| tool.name).collect();
            for spec in TOOLS.iter() {
                let ours = !spec.capability.info().station || hands.contains(&spec.capability.as_str());
                assert_eq!(offered.contains(&spec.tool.name), ours, "{} with {hands:?}", spec.tool.name);
            }
        }
    }
}
