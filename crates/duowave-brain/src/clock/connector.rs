//! The clock's tools for our Thinking (docs/plans/always-on.md, section 4): `follow_up`, `watch`, `every`, `timers` and
//! `cancel_timer`, given the way a connector gives its tools, so the live lane and the background lane have the same.
//! In Thinking's catalog they are a group of their own (`wake`, groups.json), not among the steady tools. An agent gets
//! the same tools on `/mcp/home` by the grant `agent.timers`.
//!
//! Thinking's timers wake the conversation they were set in: the chat the phrase came from, else the person's general
//! chat. A watch the person asked for runs with the person's rights and budget (section 11): its root is the person.

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use super::tools::{self, Asker};
use super::Clock;
use crate::core::identity::permissions::use_of;
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;

/// A person's general chat, for a phrase that came from no chat.
pub type ThreadOf = Arc<dyn Fn(&Principal) -> Option<String> + Send + Sync>;

pub struct ClockConnector {
    clock: Weak<Clock>,
    thread_of: ThreadOf,
    /// The talk layer, for «Распределитель»'s decision on the phrase a timer is set on.
    talk: Option<Weak<crate::talk::TalkLayer>>,
}

impl ClockConnector {
    pub fn new(clock: &Arc<Clock>, thread_of: ThreadOf) -> ClockConnector {
        ClockConnector { clock: Arc::downgrade(clock), thread_of, talk: None }
    }

    /// A timer is set only for a phrase «Распределитель» left to Thinking: one it gave to an agent is the agent's, its
    /// time too, and one it asks about waits for the person (the hand check of 05.12: «агент, поставь себе таймер…»
    /// went to the agent, and Thinking set a timer of its own beside it).
    pub fn with_talk(mut self, talk: &Arc<crate::talk::TalkLayer>) -> ClockConnector {
        self.talk = Some(Arc::downgrade(talk));
        self
    }
}

/// The tools as the model sees them.
pub fn llm_tools() -> Vec<LlmTool> {
    tools::specs()
        .into_iter()
        .filter_map(|spec| {
            Some(LlmTool {
                name: spec.get("name")?.as_str()?.to_string(),
                description: spec.get("description")?.as_str()?.to_string(),
                parameters: spec.get("inputSchema")?.clone(),
            })
        })
        .collect()
}

/// The agent a watch's runs go to: one connected that answers now (or sleeps on a Турбо, woken for each run), given
/// tasks by this person. Why not, for the model.
fn agent_for(talk: Option<&crate::talk::TalkLayer>, origin: Option<&crate::talk::Origin>) -> Result<String, String> {
    let none = "Not set: no connected agent answers now. Tell the person the page cannot be watched without one.";
    let talk = talk.ok_or(none)?;
    if origin.is_some_and(|origin| !talk.may_give_anywhere(origin)) {
        return Err(
            "Not set: this person may not give the agent tasks. Tell them the page cannot be watched here.".to_string()
        );
    }
    talk.agents()
        .into_iter()
        .find(|agent| agent.id.starts_with("agent-") && (agent.present || agent.id.contains('@')))
        .map(|agent| agent.id)
        .ok_or_else(|| none.to_string())
}

/// Who started the chain: the person who said it, or the home.
pub fn root_of(principal: &Principal) -> String {
    match principal.kind {
        PrincipalKind::User => format!("person-{}", principal.id),
        _ => "home".to_string(),
    }
}

impl Connector for ClockConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "clock".into(),
            // Not listed: «Расписание» is its own page; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!("Расписание"),
            description: crate::tr!("Вернуться к делу позже и следить за чем-то"),
            cloud: false,
            env: Vec::new(),
            capabilities: None,
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move {
            match self.clock.upgrade() {
                Some(_) => ConnectorStatus::ready(crate::tr!("включено")),
                None => ConnectorStatus::off(crate::tr!("не запущено")),
            }
        })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        if self.clock.upgrade().is_none() {
            return Vec::new();
        }
        llm_tools()
            .into_iter()
            .map(|tool| {
                let read_only = tool.name == tools::TIMERS;
                let run = run_of(self.clock.clone(), self.thread_of.clone(), self.talk.clone(), tool.name.clone());
                ToolContribution {
                    app: None,
                    tool,
                    // Whoever may talk to Thinking may ask it to come back later.
                    permission: use_of(CapabilityName::Chat),
                    run,
                    read_only,
                    outside: false,
                    spoken: false,
                    kept: None,
                }
            })
            .collect()
    }
}

fn run_of(
    clock: Weak<Clock>,
    thread_of: ThreadOf,
    talk: Option<Weak<crate::talk::TalkLayer>>,
    name: String,
) -> ToolRun {
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let (clock, thread_of, talk, name) = (clock.clone(), thread_of.clone(), talk.clone(), name.clone());
        Box::pin(async move {
            let clock = clock.upgrade().ok_or_else(|| anyhow::anyhow!("the clock is not running"))?;
            let sets = matches!(name.as_str(), tools::FOLLOW_UP | tools::WATCH | tools::EVERY);
            let talk = talk.and_then(|talk| talk.upgrade());
            // A watch on a page only the agent's browser opens: its runs go to the agent, the clock stays ours.
            let by_agent = name == tools::WATCH && input.get("by").and_then(Value::as_str) == Some(tools::BY_AGENT);
            let executor = match by_agent {
                true => Some(agent_for(talk.as_deref(), context.origin.as_ref()).map_err(ModelWords)?),
                false => None,
            };
            if let (Some(talk), Some(origin)) = (talk.filter(|_| sets), context.origin.as_ref()) {
                match talk.beside(&origin.device, crate::talk::Gate::Tool).await {
                    crate::talk::Beside::Begun(_) => {
                        return Err(ModelWords(
                            "Not set: an agent took this task as a work and keeps its own time. Tell the person in \
                             a few words that the agent took it."
                                .to_string(),
                        )
                        .into())
                    }
                    crate::talk::Beside::Asked(_) => {
                        return Err(ModelWords(crate::talk::NOT_STARTED.to_string()).into())
                    }
                    crate::talk::Beside::Took(_) => {
                        return Err(
                            ModelWords("Not set: the phrase was a command and is done already.".to_string()).into()
                        )
                    }
                    crate::talk::Beside::Free => {}
                }
            }
            let thread = context
                .origin
                .as_ref()
                .and_then(|origin| origin.thread.clone())
                .or_else(|| thread_of(&context.principal));
            let Some(thread) = thread else {
                return Err(ModelWords(crate::tr!("Не нашлось чата для этого.")).into());
            };
            let asker = Asker {
                owner: "thinking".to_string(),
                key: crate::inbox::keys::thread(&thread),
                root: root_of(&context.principal),
                executor,
                keys: Vec::new(),
            };
            tools::call(&clock, &asker, &name, &Value::Object(input))
                .map(|answer| answer.to_string())
                .map_err(|error| ModelWords(error).into())
        })
    })
}
