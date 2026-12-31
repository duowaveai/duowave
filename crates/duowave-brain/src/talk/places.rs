//! The face's and the agents' way to open a place on a screen (docs/plans/agent-first.md, §1 and §7): `open_place`
//! opens a place of the panel (the chat, the projects, the desk, «Работы», «Мастерская», a settings page), and
//! `open_project` a project's chat or its desk. Both send `talk.place`, as the talk rules «открой проекты» do
//! (chat.rs, `show_place`): the open panels go there, and the app's window comes up when it was asked on the computer.
//!
//! On the home line both go by `agent.screen`, marked `change`: a place opened can be left again.

use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use crate::core::capabilities::CapabilityName;
use crate::core::identity::permissions::{use_of, AGENT_SCREEN};
use crate::core::origin::COMPUTER;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorState, ConnectorStatus, LineUse, Mark, ToolContext,
    ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;

use super::chat::Chat;

/// The places `open_place` knows, as the panel names them.
pub const PLACES: &[&str] = &["chat", "projects", "desk", "works", "workshop", "settings"];

/// What `open_place` sends the panels: the place, and a settings page after a colon.
pub fn place_of(place: &str, page: Option<&str>) -> Result<String, String> {
    let place = place.trim();
    if !PLACES.contains(&place) {
        return Err(format!("no place «{place}»; the places: {}", PLACES.join(", ")));
    }
    let page = page.map(str::trim).filter(|page| !page.is_empty());
    match page {
        Some(page) if place == "settings" => {
            let plain = page.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_');
            if !plain || page.len() > 40 {
                return Err(format!("«{page}» is no settings page"));
            }
            Ok(format!("settings:{page}"))
        }
        _ => Ok(place.to_string()),
    }
}

pub struct PlacesConnector {
    chat: Weak<Chat>,
}

impl PlacesConnector {
    pub fn new(chat: &Arc<Chat>) -> PlacesConnector {
        PlacesConnector { chat: Arc::downgrade(chat) }
    }
}

/// The device the call is for: the phrase's, else the computer.
fn device_of(context: &ToolContext) -> String {
    context.origin.as_ref().map(|origin| origin.device.clone()).unwrap_or_else(|| COMPUTER.to_string())
}

fn shown(opened: bool, what: &str) -> String {
    if opened {
        format!("opened {what}")
    } else {
        format!("not shown: no panel or window is open to show {what}")
    }
}

fn run_place(chat: &Weak<Chat>) -> ToolRun {
    let chat = chat.clone();
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let chat = chat.clone();
        Box::pin(async move {
            let chat = chat.upgrade().ok_or_else(|| anyhow::anyhow!("the gateway is stopping"))?;
            let place = input.get("place").and_then(Value::as_str).unwrap_or_default();
            let asked = place_of(place, input.get("page").and_then(Value::as_str)).map_err(anyhow::Error::msg)?;
            Ok(shown(chat.show_place(&device_of(&context), &asked), &asked))
        })
    })
}

fn run_project(chat: &Weak<Chat>) -> ToolRun {
    let chat = chat.clone();
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let chat = chat.clone();
        Box::pin(async move {
            let chat = chat.upgrade().ok_or_else(|| anyhow::anyhow!("the gateway is stopping"))?;
            let name = input.get("project").and_then(Value::as_str).map(str::trim).unwrap_or_default();
            if name.is_empty() {
                anyhow::bail!("the field project is needed");
            }
            // A person's own projects first; an agent reads the home's.
            let owner = context.origin.as_ref().and_then(|origin| origin.who.clone());
            // Only a project the caller sees: their own or the household's, never another person's.
            let project = chat
                .project_said(owner.as_deref(), name)
                .or_else(|| chat.project_said(None, name))
                .filter(|project| chat.sees(&context.principal, project))
                .ok_or_else(|| anyhow::anyhow!("no project «{name}»"))?;
            let desk = input.get("what").and_then(Value::as_str) == Some("desk");
            let place = if desk { format!("desk:{}", project.id) } else { format!("project:{}", project.id) };
            let what =
                if desk { format!("the desk of «{}»", project.title) } else { format!("«{}»", project.title) };
            Ok(shown(chat.show_place(&device_of(&context), &place), &what))
        })
    })
}

fn contribution(tool: LlmTool, run: ToolRun) -> ToolContribution {
    ToolContribution {
        tool,
        app: None,
        permission: use_of(CapabilityName::Chat),
        run,
        read_only: false,
        plays: false,
        outside: false,
        spoken: false,
        kept: None,
        line: Some(LineUse { grant: AGENT_SCREEN, mark: Mark::Change }),
    }
}

impl Connector for PlacesConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "places".into(),
            // Not listed: nothing to set up; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::places_on_screen),
            description: crate::tr!(services::open_place_of),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Chat]),
            setup: None,
        }
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async { ConnectorStatus::new(ConnectorState::Ready, None) })
    }

    fn listed(&self) -> bool {
        false
    }

    fn tools(&self) -> Vec<ToolContribution> {
        if self.chat.upgrade().is_none() {
            return Vec::new();
        }
        let place = LlmTool {
            name: "open_place".into(),
            description: "Open a place of DuoWave's panel on the screen of the device the person spoke at: the chat, \
                          the projects, the desk, the works («Работы»), the workshop («Мастерская») or a settings \
                          page."
                .into(),
            parameters: json!({ "type": "object", "required": ["place"], "additionalProperties": false, "properties": {
                "place": { "type": "string", "enum": PLACES },
                "page": { "type": "string", "description": "For settings only: the page's id, as `connections`, \
                    `agent`, `updates`." }
            } }),
        };
        let project = LlmTool {
            name: "open_project".into(),
            description: "Open a project's chat, or its desk, on the screen of the device the person spoke at.".into(),
            parameters: json!({ "type": "object", "required": ["project"], "additionalProperties": false, "properties": {
                "project": { "type": "string", "description": "The project's title, as the person said it." },
                "what": { "type": "string", "enum": ["chat", "desk"], "description": "Its chat (the default) or its desk." }
            } }),
        };
        vec![contribution(place, run_place(&self.chat)), contribution(project, run_project(&self.chat))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_one_of_the_panels_and_a_settings_page_is_a_plain_id() {
        assert_eq!(place_of("desk", None).as_deref(), Ok("desk"));
        assert_eq!(place_of("settings", Some("connections")).as_deref(), Ok("settings:connections"));
        assert_eq!(place_of("works", Some("connections")).as_deref(), Ok("works"), "a page only for settings");
        assert!(place_of("settings", Some("../x")).is_err());
        assert!(place_of("kitchen", None).unwrap_err().contains("chat, projects, desk"));
    }
}
