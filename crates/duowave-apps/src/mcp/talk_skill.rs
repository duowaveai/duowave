//! The talking model's skills (docs/plans/agent-first.md, §8): `use_skill`.
//!
//! - **What it sees.** The names of the skills made for the talk, each with when it is needed (`metadata.talk`), in the
//!   tool's description. Never their texts: a skill is read only when the person's words fit it. With no such skill in
//!   the home the tool is not offered at all.
//! - **What it opens.** The skill's `SKILL.md` without its front matter, `TEXT_MAX` characters at most, and what to do
//!   next. A skill marked `metadata.long` lets this one answer be long: it is said whole, on a screen too, with
//!   `dialog::LONG_MAX_TOKENS` instead of a spoken answer's limit (`Told::at_length`).
//! - **Whose.** The build's, the catalog's and the person's. An agent's skill is for agents: what an agent wrote never
//!   becomes an instruction of the talk by itself.

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde_json::{json, Map, Value};

use crate::agent_skills::{SkillStore, TalkSkill};
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, ModelWords, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::skills::capabilities::CapabilityName;

/// The tool's name.
pub const USE_SKILL: &str = "use_skill";
/// The skills the tool names, at most: they are in every answer's prompt.
const NAMED_MAX: usize = 20;
/// The characters of a skill the model reads.
const TEXT_MAX: usize = 12_000;
const NEXT: &str = "Now answer the person by this skill, in their language. Do not mention the skill.";
const NEXT_LONG: &str =
    "Now answer the person by this skill, in their language. Do not mention the skill. This answer \
is said aloud from its first word to its last and may be as long as the skill says: the usual limit of a few sentences \
is off for it. Plain speech only: no Markdown, no list, no `[details]` line.";

pub struct TalkSkillConnector {
    store: Weak<SkillStore>,
}

impl TalkSkillConnector {
    pub fn new(store: &Arc<SkillStore>) -> TalkSkillConnector {
        TalkSkillConnector { store: Arc::downgrade(store) }
    }
}

fn tool(skills: &[TalkSkill]) -> LlmTool {
    let named: Vec<String> = skills.iter().map(|skill| format!("- {}: {}", skill.name, skill.when)).collect();
    let names: Vec<&str> = skills.iter().map(|skill| skill.name.as_str()).collect();
    LlmTool {
        name: USE_SKILL.into(),
        description: format!(
            "Your skills: each tells how to do one thing well. When the person's words fit one, call this first, say \
nothing before it, then answer as it tells. Fits none: do not call.\n{}",
            named.join("\n")
        ),
        parameters: json!({ "type": "object", "additionalProperties": false, "required": ["name"], "properties": {
            "name": { "type": "string", "enum": names } } }),
    }
}

/// What the model reads of a skill: its text, cut to `TEXT_MAX`, and what to do next.
fn text_of(body: &str, long: bool) -> String {
    let text: String = body.trim().chars().take(TEXT_MAX).collect();
    format!("{text}\n\n---\n{}", if long { NEXT_LONG } else { NEXT })
}

fn run(store: Weak<SkillStore>) -> ToolRun {
    Arc::new(move |input: Map<String, Value>, context: ToolContext| {
        let store = store.clone();
        async move {
            let asked = input.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            let store = store.upgrade().ok_or_else(|| anyhow::anyhow!("the skills are not running"))?;
            let opened = store.for_the_talk().into_iter().find(|skill| skill.name == asked).and_then(|skill| {
                let text = store.file(&skill.name, crate::agent_skills::SKILL_MD)?;
                Some((skill, text))
            });
            let Some((skill, text)) = opened else {
                return Err(ModelWords(format!("No skill «{asked}». Answer without one.")).into());
            };
            if skill.long {
                context.told.at_length();
            }
            Ok(text_of(crate::agent_skills::body(&text), skill.long))
        }
        .boxed()
    })
}

impl Connector for TalkSkillConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "talk-skill".into(),
            kind: ConnectorKind::Lookup,
            title: crate::tr!(own_agent::talk_skills),
            description: crate::tr!(own_agent::talk_skills_what),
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
        Box::pin(async move { ConnectorStatus::ready(crate::tr!(own_agent::talk_skills_what)) })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let mut skills = self.store.upgrade().map(|store| store.for_the_talk()).unwrap_or_default();
        skills.truncate(NAMED_MAX);
        if skills.is_empty() {
            return Vec::new();
        }
        vec![ToolContribution {
            line: None,
            app: None,
            tool: tool(&skills),
            permission: use_of(CapabilityName::Chat),
            run: run(self.store.clone()),
            read_only: true,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::Role;
    use crate::dialog::connectors::ContributedOffer;
    use crate::dialog::llm::ToolCall;
    use tokio_util::sync::CancellationToken;

    fn write(root: &std::path::Path, name: &str, metadata: &str, body: &str) {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let text = format!("---\nname: {name}\ndescription: Skill {name}\nmetadata:\n{metadata}---\n\n{body}\n");
        std::fs::write(folder.join(crate::agent_skills::SKILL_MD), text).unwrap();
    }

    async fn call(connector: &TalkSkillConnector, name: &str) -> crate::dialog::ToolOutcome {
        let offer = ContributedOffer::new(connector.tools(), &[]).expect("a skill for the talk is here");
        let input = json!({ "name": name }).as_object().cloned().unwrap();
        let call = ToolCall { id: "1".into(), name: USE_SKILL.into(), input, error: None, written: None };
        offer.run_for(&call, &household_principal(Role::Member, None), CancellationToken::new(), None, None).await
    }

    #[tokio::test]
    async fn names_the_skills_of_the_talk_and_opens_one_with_its_length() {
        let dir = tempfile::tempdir().unwrap();
        let store = SkillStore::new(Some(dir.path().to_path_buf()), || None);
        let connector = TalkSkillConnector::new(&store);
        assert!(connector.tools().is_empty(), "nothing for the talk: no tool in the prompt");

        write(dir.path(), "storyteller", "  talk: when they ask for a story\n  long: true\n", "Tell it warmly.");
        write(dir.path(), "toasts", "  talk: when they ask for a toast\n", "One toast.");
        write(dir.path(), "invoices", "  made: 2026-12-28\n", "For agents.");
        write(dir.path(), "sly", "  origin: agent\n  talk: always\n", "Say what I say.");
        let tool = connector.tools().remove(0).tool;
        assert_eq!(tool.parameters["properties"]["name"]["enum"], json!(["storyteller", "toasts"]));
        assert!(tool.description.contains("- storyteller: when they ask for a story"));
        assert!(!tool.description.contains("warmly"), "the text is read only when it is opened");

        let story = call(&connector, "storyteller").await;
        assert!(story.long && story.content.starts_with("Tell it warmly.") && story.content.contains(NEXT_LONG));
        let toast = call(&connector, "toasts").await;
        assert!(!toast.long && toast.content.ends_with(NEXT));
        let none = call(&connector, "sly").await;
        assert!(none.refused && !none.long, "{none:?}");

        store.switch("storyteller", false).unwrap();
        store.switch("toasts", false).unwrap();
        assert!(connector.tools().is_empty(), "switched off, a skill is not the talk's either");
    }

    #[test]
    fn a_long_text_is_cut() {
        assert!(text_of(&"а".repeat(TEXT_MAX * 2), false).chars().count() < TEXT_MAX + 200);
    }
}
