//! The memory's tools for the model (docs/plans/memory.md, «Голос»): `remember`, `forget` and `recall`, given the
//! way a connector gives its tools, so they reach the station's answers and the panel's check chat with the speaker
//! known. `recall` changes nothing and stays offered after a text from outside the house; `remember` and `forget` do
//! not: a page from the internet must not write the household's memory. Off, the memory offers nothing; paused, it
//! offers no `remember`.

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use super::model::{EntityKind, Source};
use super::service::{origin_of, MemoryError, MemoryService, Remember, Remembered};
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;

/// How many records `recall` returns.
const RECALL_LIMIT: usize = 7;

pub struct MemoryConnector {
    memory: Weak<MemoryService>,
}

impl MemoryConnector {
    pub fn new(memory: &Arc<MemoryService>) -> MemoryConnector {
        MemoryConnector { memory: Arc::downgrade(memory) }
    }
}

impl Connector for MemoryConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "memory".into(),
            // Not listed: the memory has its own section in the panel; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::memory),
            description: crate::tr!(services::what_characters_remember),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Memory]),
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move {
            match self.memory.upgrade() {
                Some(memory) if memory.enabled() => ConnectorStatus::ready(crate::tr!(services::on_2)),
                Some(_) => ConnectorStatus::off(crate::tr!(services::off_2)),
                None => ConnectorStatus::off(crate::tr!(services::not_running_2)),
            }
        })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(memory) = self.memory.upgrade() else { return Vec::new() };
        if !memory.enabled() {
            return Vec::new();
        }
        let mut tools = Vec::new();
        if memory.writing().is_ok() {
            tools.push(contribution(remember_tool(), false, run_remember(&memory)));
        }
        tools.push(contribution(forget_tool(), false, run_forget(&memory)));
        tools.push(contribution(recall_tool(), true, run_recall(&memory)));
        tools
    }
}

fn contribution(tool: LlmTool, read_only: bool, run: ToolRun) -> ToolContribution {
    ToolContribution {
        line: None,
        app: None,
        tool,
        permission: use_of(CapabilityName::Memory),
        run,
        read_only,
        plays: false,
        outside: false,
        spoken: false,
        kept: None,
    }
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

pub fn remember_tool() -> LlmTool {
    LlmTool {
        name: "remember".into(),
        // When to remember is the memory block's rule in the prompt (memory/context.rs): here only what it takes —
        // every word of a tool goes with every question (docs/plans/fast-tools.md).
        description: "Keep a fact about the home or its people, one short sentence in the talk's language.".into(),
        parameters: object(
            json!({
                "fact": { "type": "string", "description": "«У Маши аллергия на орехи»." },
                "about": { "type": "string", "description": "Whom or what it is about, by name; none for the home." },
                "about_kind": { "type": "string", "enum": ["person", "pet", "room", "thing", "place", "org"] },
                "relation": { "type": "string", "description": "A short label: «сестра», «аллергия»." },
                "other": { "type": "string", "description": "Whom it links to: «Петя» for «сестра Пети»." },
                "other_kind": { "type": "string", "enum": ["person", "pet", "room", "thing", "place", "org"] },
                "replaces": { "type": "string", "description": "The old fact it replaces." },
                "wish": { "type": "boolean" }
            }),
            &["fact"],
        ),
    }
}

pub fn forget_tool() -> LlmTool {
    LlmTool {
        name: "forget".into(),
        description: "Close a remembered fact that is to be forgotten or is no longer true.".into(),
        parameters: object(
            json!({ "what": { "type": "string", "description": "A few words: «Петя плавание»." } }),
            &["what"],
        ),
    }
}

pub fn recall_tool() -> LlmTool {
    LlmTool {
        name: "recall".into(),
        description: "Look up more of what is remembered about someone or something of this home.".into(),
        parameters: object(
            json!({ "query": { "type": "string", "description": "A name or a few words." } }),
            &["query"],
        ),
    }
}

fn text_of(input: &Map<String, Value>, key: &str) -> Option<String> {
    input.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).map(str::to_string)
}

fn kind_of(input: &Map<String, Value>, key: &str) -> Option<EntityKind> {
    input.get(key).and_then(Value::as_str).and_then(EntityKind::parse).filter(|kind| *kind != EntityKind::Household)
}

/// The acts' own lines in the phrase's language.
fn told_words(context: &ToolContext) -> &'static crate::thinking::words::ToldWords {
    let lang = context.origin.as_ref().and_then(|origin| origin.language.as_deref());
    &crate::thinking::words::of_phrase(lang, "").told
}

fn run_remember(memory: &Arc<MemoryService>) -> ToolRun {
    let memory = Arc::downgrade(memory);
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let memory = memory.clone();
        Box::pin(async move {
            let memory = memory.upgrade().ok_or_else(|| anyhow::anyhow!("memory is not running"))?;
            let character = memory.answering().id;
            let station = context.ear.as_ref().map(|station| station.device.as_str());
            let origin = origin_of(&context.principal, station, &character);
            let wanted = Remember {
                fact: text_of(&input, "fact").unwrap_or_default(),
                about: text_of(&input, "about"),
                about_kind: kind_of(&input, "about_kind"),
                relation: text_of(&input, "relation"),
                other: text_of(&input, "other"),
                other_kind: kind_of(&input, "other_kind"),
                replaces: text_of(&input, "replaces"),
                pinned: false,
                // A wish (docs/plans/always-on.md, section 9): the model says so, or the fact keeps the person's words
                // «я хочу, чтобы…». It goes to «Пожелания», which the background wakes read.
                wish: input.get("wish").and_then(Value::as_bool).unwrap_or(false)
                    || super::commands::is_wish(&text_of(&input, "fact").unwrap_or_default()),
            };
            let remembered = memory.remember(wanted, origin, Source::Model, Some(&context.principal));
            // A fact kept is an act: its own line is said as it is (fix 4 of docs/plans/continuous-talk-b9-fixes.md).
            if matches!(remembered, Ok(Remembered::Added { .. })) {
                context.told.say(&told_words(&context).remembered);
            }
            Ok(match remembered {
                Ok(Remembered::Added { fact, closed: Some(old) }) => {
                    format!("Remembered: {}. Closed the old fact: {}.", fact.text, old.text)
                }
                Ok(Remembered::Added { fact, closed: None }) => format!("Remembered: {}.", fact.text),
                Ok(Remembered::Known(fact)) => format!("Already known: {}.", fact.text),
                Err(error @ (MemoryError::Paused | MemoryError::Off | MemoryError::Full)) => {
                    format!("Not remembered: {error}")
                }
                Err(error) => anyhow::bail!("{error}"),
            })
        })
    })
}

fn run_forget(memory: &Arc<MemoryService>) -> ToolRun {
    let memory = Arc::downgrade(memory);
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let memory = memory.clone();
        Box::pin(async move {
            let memory = memory.upgrade().ok_or_else(|| anyhow::anyhow!("memory is not running"))?;
            let what = text_of(&input, "what").ok_or_else(|| anyhow::anyhow!("what is empty"))?;
            let viewer = memory.viewer_for(&context.principal);
            Ok(match memory.forget(&what, &viewer, Some(&context.principal))? {
                Some(fact) => {
                    context.told.say(&told_words(&context).forgotten);
                    format!("Closed: {}.", fact.text)
                }
                None => "Nothing like that is remembered.".to_string(),
            })
        })
    })
}

fn run_recall(memory: &Arc<MemoryService>) -> ToolRun {
    let memory = Arc::downgrade(memory);
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let memory = memory.clone();
        Box::pin(async move {
            let memory = memory.upgrade().ok_or_else(|| anyhow::anyhow!("memory is not running"))?;
            let query = text_of(&input, "query").ok_or_else(|| anyhow::anyhow!("query is empty"))?;
            let viewer = memory.viewer_for(&context.principal);
            let found = memory.recall(&query, &viewer, RECALL_LIMIT)?;
            if found.is_empty() {
                return Ok("Nothing remembered about that.".to_string());
            }
            // A guess nobody confirmed is said as one (docs/plans/course-and-lessons.md, stage 2).
            let line = |view: &super::service::FactView| match view.how {
                crate::course::How::Guessed => format!("- {} (a guess, not confirmed)", view.fact.text),
                _ => format!("- {}", view.fact.text),
            };
            Ok(found.iter().map(line).collect::<Vec<_>>().join("\n"))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::core::events::EventBus;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::roles::Role;
    use crate::dialog::PersonaService;
    use crate::settings::SettingsService;
    use crate::storage::Db;
    use tokio_util::sync::CancellationToken;

    fn memory() -> Arc<MemoryService> {
        let config = Config::for_tests(&Env::default()).dialog;
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let personas = Arc::new(PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap());
        Arc::new(MemoryService::new(db, settings, events, personas))
    }

    fn context() -> ToolContext {
        ToolContext {
            principal: household_principal(Role::Member, None),
            cancel: CancellationToken::new(),
            ear: None,
            origin: None,
            told: Default::default(),
        }
    }

    fn call(tools: &[ToolContribution], name: &str, input: Value) -> BoxFuture<'static, anyhow::Result<String>> {
        let tool = tools.iter().find(|t| t.tool.name == name).expect("offered");
        (tool.run)(input.as_object().unwrap().clone(), context())
    }

    #[tokio::test]
    async fn remembers_recalls_and_forgets_through_the_tools() {
        let memory = memory();
        let connector = MemoryConnector::new(&memory);
        assert!(!connector.listed());
        let tools = connector.tools();
        let names: Vec<&str> = tools.iter().map(|t| t.tool.name.as_str()).collect();
        assert_eq!(names, vec!["remember", "forget", "recall"]);
        assert!(tools.iter().all(|t| t.permission == "use:memory"));
        assert!(tools.iter().find(|t| t.tool.name == "recall").unwrap().read_only);
        assert!(!tools.iter().find(|t| t.tool.name == "remember").unwrap().read_only);

        let said = call(
            &tools,
            "remember",
            json!({"fact": "Маша — сестра Пети", "about": "Маша", "relation": "сестра", "other": "Петя"}),
        )
        .await
        .unwrap();
        assert_eq!(said, "Remembered: Маша — сестра Пети.");
        let found = call(&tools, "recall", json!({"query": "Петя"})).await.unwrap();
        assert!(found.contains("Маша — сестра Пети"), "linked facts are found from either side: {found}");
        assert_eq!(
            call(&tools, "forget", json!({"what": "сестра Пети"})).await.unwrap(),
            "Closed: Маша — сестра Пети."
        );
        assert_eq!(call(&tools, "recall", json!({"query": "Маша"})).await.unwrap(), "Nothing remembered about that.");
    }

    /// Fix 4 of docs/plans/continuous-talk-b9-fixes.md: a fact kept or closed leaves its act's own line in the
    /// phrase's language, said as it is; a fact known already, or nothing to close, leaves none.
    #[tokio::test]
    async fn a_fact_kept_or_closed_leaves_its_own_line_in_the_phrase_s_language() {
        let memory = memory();
        let tools = MemoryConnector::new(&memory).tools();
        let run = |name: &str, input: Value, lang: &str| {
            let tool = tools.iter().find(|tool| tool.tool.name == name).expect("offered");
            let mut origin = crate::core::origin::Origin::computer(crate::talk::Activator::Text);
            origin.language = Some(lang.to_string());
            let context = ToolContext { origin: Some(origin), ..context() };
            let told = context.told.clone();
            let run = (tool.run)(input.as_object().unwrap().clone(), context);
            async move {
                run.await.unwrap();
                told.take()
            }
        };
        assert_eq!(run("remember", json!({"fact": "Любимый сыр — бри"}), "ru").await.as_deref(), Some("Запомнено."));
        assert_eq!(run("remember", json!({"fact": "Любимый сыр — бри"}), "ru").await, None, "known already");
        assert_eq!(run("forget", json!({"what": "сыр бри"}), "en").await.as_deref(), Some("Forgotten."));
        assert_eq!(run("forget", json!({"what": "сыр бри"}), "en").await, None, "nothing to close");
    }

    /// Hand check 05.12: «Запомни, что я хочу…» was kept as a plain fact. A wish is kept as a wish, told by the model
    /// or by the words themselves.
    #[tokio::test]
    async fn remembers_a_wish_as_a_wish() {
        let memory = memory();
        let tools = MemoryConnector::new(&memory).tools();
        call(&tools, "remember", json!({"fact": "Утром коротко про погоду", "wish": true})).await.unwrap();
        call(&tools, "remember", json!({"fact": "Я хочу, чтобы ты будил меня в семь"})).await.unwrap();
        call(&tools, "remember", json!({"fact": "Любимый сыр — бри"})).await.unwrap();
        let mut wishes: Vec<String> =
            memory.wishes(&crate::memory::model::Viewer::default()).into_iter().map(|wish| wish.fact.text).collect();
        wishes.sort();
        assert_eq!(
            wishes,
            vec!["Утром коротко про погоду".to_string(), "Я хочу, чтобы ты будил меня в семь".to_string()]
        );
    }

    #[tokio::test]
    async fn offers_less_when_paused_and_nothing_when_off() {
        let memory = memory();
        let connector = MemoryConnector::new(&memory);
        memory.pause(crate::memory::commands::PauseSpan::UntilResumed, None, None).unwrap();
        let names: Vec<String> = connector.tools().into_iter().map(|t| t.tool.name).collect();
        assert_eq!(names, vec!["forget", "recall"]);
        memory.set_enabled(false, None).unwrap();
        assert!(connector.tools().is_empty());
    }
}
