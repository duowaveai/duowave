//! The clock's tools for our Thinking (docs/plans/always-on.md, section 4): `follow_up`, `watch`, `every`, `timers`,
//! `change_timer` and `cancel_timer`, given the way a connector gives its tools, so the live lane and the background
//! lane have the same.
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
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT};
use crate::core::identity::policy::can;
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

/// Whose timers the face reaches as this person speaks in this chat: as the page «По расписанию» shows them
/// (clock/routes.rs).
fn reach_of(principal: &Principal, chat: String) -> tools::Reach {
    let admin = can(Some(principal), SETTINGS_EDIT);
    match principal.kind {
        PrincipalKind::User if !admin => tools::Reach::Person { chat },
        _ => tools::Reach::Home { chat, admin },
    }
}

impl Connector for ClockConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "clock".into(),
            // Not listed: «Расписание» is its own page; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(always_on::schedule),
            description: crate::tr!(always_on::come_back_to),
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
                Some(_) => ConnectorStatus::ready(crate::tr!(always_on::on)),
                None => ConnectorStatus::off(crate::tr!(services::not_running)),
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
                    line: None,
                    app: None,
                    tool,
                    // Whoever may talk to Thinking may ask it to come back later.
                    permission: use_of(CapabilityName::Chat),
                    run,
                    read_only,
                    plays: false,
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
            let sets = matches!(name.as_str(), tools::FOLLOW_UP | tools::WATCH | tools::EVERY | tools::CHANGE_TIMER);
            let talk = talk.and_then(|talk| talk.upgrade());
            // A watch on a page only the agent's browser opens: its runs go to the agent, the clock stays ours.
            let by_agent = name == tools::WATCH && input.get("by").and_then(Value::as_str) == Some(tools::BY_AGENT);
            let executor = match by_agent {
                true => Some(agent_for(talk.as_deref(), context.origin.as_ref()).map_err(ModelWords)?),
                false => None,
            };
            if let (Some(talk), Some(origin)) = (talk.filter(|_| sets), context.origin.as_ref()) {
                match talk.beside(origin).await {
                    crate::talk::Beside::Handed { .. } => {
                        return Err(ModelWords(
                            "Not set: the home's agent took this task as a work and keeps its own time. Say nothing \
                             more."
                                .to_string(),
                        )
                        .into())
                    }
                    // `think`: the turn's own gate stops the fast round, and on the smart one the tool runs.
                    crate::talk::Beside::Think | crate::talk::Beside::Free => {}
                }
            }
            let thread = context
                .origin
                .as_ref()
                .and_then(|origin| origin.thread.clone())
                .or_else(|| thread_of(&context.principal));
            let Some(thread) = thread else {
                return Err(ModelWords(crate::tr!(always_on::no_chat_was)).into());
            };
            let asker = Asker {
                owner: "thinking".to_string(),
                key: crate::inbox::keys::thread(&thread),
                root: root_of(&context.principal),
                executor,
                keys: Vec::new(),
                reach: reach_of(&context.principal, thread),
                data: Value::Null,
            };
            let answer = tools::call(&clock, &asker, &name, &Value::Object(input)).map_err(ModelWords)?;
            if let Some(line) = told_of(&clock, &name, &answer, &context) {
                context.told.say(line);
            }
            Ok(answer.to_string())
        })
    })
}

/// The act's own line of a call that set, changed or took away a timer, in the phrase's language (fix 4 of
/// docs/plans/continuous-talk-b9-fixes.md): when it comes back first, as the home's clock says it. None: the call reads
/// only (`timers`), the timer changed is off and comes at no time, or the pack has no line for it.
fn told_of(clock: &Clock, name: &str, answer: &Value, context: &ToolContext) -> Option<String> {
    let lang = context.origin.as_ref().and_then(|origin| origin.language.as_deref());
    let words = &crate::thinking::words::of_phrase(lang, "").told;
    let line = match name {
        tools::FOLLOW_UP => &words.come_back,
        tools::WATCH => &words.watching,
        tools::EVERY => &words.every,
        tools::CHANGE_TIMER if answer.get("on").is_none() => &words.changed,
        tools::CANCEL_TIMER => return Some(words.cancelled.clone()).filter(|line| !line.is_empty()),
        _ => return None,
    };
    let id = answer.get("id").and_then(Value::as_str)?;
    let at = clock.get(id)?.next_at?;
    let lang = crate::locale::of_phrase(None, lang, "");
    let when = crate::talk::due::when_words(&lang, at, crate::utils::time::now_ms(), clock.zone());
    Some(crate::talk::pack::fill(line, &[("when", &when)])).filter(|line| !line.is_empty() && !when.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::origin::Origin;
    use crate::talk::Activator;

    fn clock() -> Arc<Clock> {
        let db = Arc::new(crate::storage::Db::memory());
        let inbox = crate::inbox::Inbox::new(db.clone(), false);
        Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true))
    }

    fn context(language: &str) -> ToolContext {
        let principal =
            crate::core::identity::principal::user_principal("u1", "Админ", crate::core::identity::Role::Admin, None);
        let origin = Origin { language: Some(language.into()), ..Origin::computer(Activator::Text) };
        ToolContext {
            principal,
            cancel: tokio_util::sync::CancellationToken::new(),
            ear: None,
            origin: Some(origin),
            told: Default::default(),
        }
    }

    /// Fix 4 of docs/plans/continuous-talk-b9-fixes.md: a call that sets or takes away a timer leaves its own line in
    /// the phrase's language, with when it comes back first; a call that only reads leaves none.
    #[test]
    fn a_timer_set_or_cancelled_leaves_its_own_line_and_a_read_none() {
        let clock = clock();
        let asker = Asker {
            owner: "thinking".into(),
            key: "thread-t1".into(),
            root: "person-u1".into(),
            executor: None,
            keys: Vec::new(),
            reach: tools::Reach::Own,
            data: Value::Null,
        };
        let input = serde_json::json!({ "task": "Напомнить про чай", "when": "30m" });
        let set = tools::call(&clock, &asker, tools::FOLLOW_UP, &input).unwrap();
        let ru = told_of(&clock, tools::FOLLOW_UP, &set, &context("ru")).expect("a line");
        assert!(ru.starts_with("Вернусь к этому ") && ru.len() > "Вернусь к этому .".len(), "{ru}");
        let en = told_of(&clock, tools::FOLLOW_UP, &set, &context("en")).expect("a line");
        assert!(en.starts_with("I'll come back to it "), "{en}");

        let listed = tools::call(&clock, &asker, tools::TIMERS, &Value::Null).unwrap();
        assert_eq!(told_of(&clock, tools::TIMERS, &listed, &context("ru")), None, "a read is no act");

        let id = set["id"].as_str().unwrap();
        let later = serde_json::json!({ "id": id, "when": "2h" });
        let changed = tools::call(&clock, &asker, tools::CHANGE_TIMER, &later).unwrap();
        let ru = told_of(&clock, tools::CHANGE_TIMER, &changed, &context("ru")).expect("a line");
        assert!(ru.starts_with("Изменено. Следующий раз ") && ru.len() > "Изменено. Следующий раз .".len(), "{ru}");
        clock.switch(id, false).unwrap();
        let off = tools::call(&clock, &asker, tools::CHANGE_TIMER, &later).unwrap();
        assert_eq!(
            told_of(&clock, tools::CHANGE_TIMER, &off, &context("ru")),
            None,
            "one that is off comes at no time"
        );

        let cancelled = tools::call(&clock, &asker, tools::CANCEL_TIMER, &serde_json::json!({ "id": id })).unwrap();
        assert_eq!(told_of(&clock, tools::CANCEL_TIMER, &cancelled, &context("ru")).as_deref(), Some("Отменено."));
    }
}
