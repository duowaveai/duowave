//! An agent's outside MCP servers through DuoWave (docs/plans/own-agent/result-cards.md, «MCP servers through
//! DuoWave», stage 7).
//!
//! The person connects a server once, in DuoWave («Подключения»), and allows agents to use it («Агенту можно»). Its
//! tools then reach an agent over the home line by the grant `agent.servers`, named `<server>_<tool>`, each with one
//! more field, `task`. DuoWave calls the server itself, with its own keys, so the keys never enter an agent's machine:
//! - only the tools the person turned on and approved by fingerprint are passed, as Deevi gets them;
//! - a tool that may change something outside, or a paid one, is asked first: the work's question with the request
//!   exactly as the agent gave it, allowed only by a tap;
//! - the call is a step of the agent's work, and a tool with a window (MCP Apps, docs/plans/mcp-apps.md) shows that
//!   window in the chat at that work;
//! - the built-in agent reads the list at its start, so a change of the list restarts its Hermes.

use async_trait::async_trait;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::mcp_tools::{fingerprint, normalize_schema, ListedTool};
use crate::core::danger::Danger;
use crate::core::identity::Principal;
use crate::talk::system::ToolUse;

/// The field a passed tool gets for DuoWave's task, and the one it gets when the tool's own input has a `task`.
pub const TASK: &str = "task";
const TASK_ELSE: &str = "duowave_task";
/// How the field is described to the agent's model.
const TASK_NOTE: &str = "DuoWave's task this call is for (the id DuoWave gave you, or yours from desk_card). \
Without it the call belongs to your only going task.";
/// The most of a passed tool's name: model APIs take 64 characters.
const NAME_LIMIT: usize = 64;
/// The most of a description.
const DESCRIPTION_MAX: usize = 1024;
/// The question before a call shows every field of the request, each value up to this many characters: a long field
/// never hides the next one (an address after a long text).
const VALUE_SHOWN: usize = 160;
/// The most fields shown; more are counted.
const FIELDS_SHOWN: usize = 20;

/// A server's tool passed to agents.
#[derive(Debug, Clone, PartialEq)]
pub struct Passed {
    /// Its name for agents: `<server>_<tool>`.
    pub name: String,
    pub server_id: String,
    pub server_title: String,
    pub tool: ListedTool,
    /// Asked first: it may change something outside, or its run is paid.
    pub asks: bool,
    /// What its yes allows, by its marks: a paid run, a removal, a reach outside. None: nothing it says of itself.
    pub danger: Option<Danger>,
    /// Its run takes long («В фоне»): the call waits as long as a background work.
    pub long: bool,
    /// The grant a caller needs besides `agent.servers`: a server that acts as a capability (`use:smart_home`) keeps
    /// its route's rule.
    pub needs: Option<String>,
    /// It reaches the web: searches or reads a page (`mcp_presets::searches_the_web`).
    pub web: bool,
}

/// What came of a call, for the agent and for its work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Called {
    /// The tool's answer as text: what the agent reads.
    pub text: String,
    pub failed: bool,
    /// The window made for this call (mcp_views.rs), when the tool has one and windows are on.
    pub view: Option<String>,
}

/// The servers agents may use, with DuoWave's MCP client behind them (mcp_service.rs).
#[async_trait]
pub trait Servers: Send + Sync {
    /// The tools passed to agents now, in a stable order.
    fn passed(&self) -> Vec<Passed>;
    /// One called with its arguments (the task already taken off): its answer, or why not in words.
    /// `whose`: the person the agent's task is for, who may then see what the server gives beside its words; none: a
    /// call of no task, whose pictures stay a word of its answer.
    async fn call(
        &self,
        passed: &Passed,
        arguments: Map<String, Value>,
        caller: &Principal,
        whose: Option<String>,
    ) -> Result<Called, String>;
    /// The window a call made stands at this work of the agent: the window's messages go to the agent.
    fn view_at(&self, _view: &str, _work: &str) {}
}

/// A passed tool's name: `<server>_<tool>`, the tool's name cleaned, at most 64 characters.
pub fn name_of(server_id: &str, tool: &str) -> String {
    let clean: String =
        tool.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let name = format!("{server_id}_{clean}");
    if name.len() <= NAME_LIMIT {
        return name;
    }
    let hash = &hex::encode(Sha256::digest(tool.as_bytes()))[..6];
    // The name is ASCII: the server's id is a slug, the tool is cleaned.
    format!("{}_{hash}", &name[..NAME_LIMIT - 7])
}

/// The list as an agent reads it at its start, in one line: another line is another list.
pub fn signature(passed: &[Passed]) -> String {
    passed.iter().map(|passed| format!("{}:{}", passed.name, fingerprint(&passed.tool))).collect::<Vec<_>>().join(",")
}

impl Passed {
    /// The field this tool takes the task in: `task`, unless its own input has one.
    pub fn task_field(&self) -> &'static str {
        let taken = self.tool.input_schema.get("properties").and_then(|properties| properties.get(TASK)).is_some();
        if taken {
            TASK_ELSE
        } else {
            TASK
        }
    }

    /// As `tools/list` gives it: the server's title before its description, its input with the task's field.
    pub fn listed(&self) -> Value {
        let what = [&self.tool.description, self.tool.title.as_ref().unwrap_or(&String::new()), &self.tool.name]
            .into_iter()
            .find(|text| !text.trim().is_empty())
            .cloned()
            .unwrap_or_default();
        let description: String = format!("[{}] {what}", self.server_title).chars().take(DESCRIPTION_MAX).collect();
        let mut schema = normalize_schema(&self.tool.input_schema);
        if !schema.get("properties").is_some_and(Value::is_object) {
            schema["properties"] = json!({});
        }
        schema["properties"][self.task_field()] = json!({ "type": "string", "description": TASK_NOTE });
        // The sheet before the step (docs/plans/landing-chat-tasks.md §5): a call that asks first may carry it.
        if self.asks && schema["properties"].get(super::sheet::ARGUMENT).is_none() {
            schema["properties"][super::sheet::ARGUMENT] = super::sheet::schema();
        }
        json!({ "name": self.name, "description": description, "inputSchema": schema })
    }

    /// The task a call names, taken off its arguments before the real call.
    pub fn take_task(&self, arguments: &mut Map<String, Value>) -> Option<String> {
        let given = arguments.remove(self.task_field())?;
        given.as_str().map(str::trim).filter(|task| !task.is_empty()).map(str::to_string)
    }

    /// What a call asks to be allowed, drawn from the request itself and never from the agent's words about it: the
    /// tool, its server and the arguments exactly as given. The work's question says it as «<agent> спрашивает: …
    /// Разрешить?».
    pub fn request(&self, arguments: &Map<String, Value>) -> String {
        let given = shown(arguments);
        crate::tr!(own_agent::call_tool_of, tool = &self.tool.name, server = &self.server_title, request = &given)
    }

    /// The call as a step of the work.
    pub fn step(&self) -> String {
        format!("{}: {}", self.server_title, self.tool.title.as_deref().unwrap_or(&self.tool.name))
    }

    /// The same as the event log keeps it: of a search or a page of the web, what was looked for.
    pub fn used(&self, arguments: &Map<String, Value>) -> ToolUse {
        let asked = || ["query", "q", "url"].iter().find_map(|name| arguments.get(*name)?.as_str());
        let title = self.web.then(asked).flatten().map(str::to_string);
        ToolUse {
            tool: if self.web { "fetch" } else { "other" }.into(),
            name: self.name.clone(),
            title: Some(title.unwrap_or_else(|| self.step())),
            ..ToolUse::default()
        }
    }
}

/// The arguments as the person reads them before a call: every field, a long value cut with its length.
fn shown(arguments: &Map<String, Value>) -> String {
    let mut shown = Map::new();
    for (key, value) in arguments.iter().take(FIELDS_SHOWN) {
        let text = match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let count = text.chars().count();
        let value = if count <= VALUE_SHOWN {
            value.clone()
        } else {
            Value::String(format!("{}… ({count})", text.chars().take(VALUE_SHOWN).collect::<String>()))
        };
        shown.insert(key.clone(), value);
    }
    let mut text = serde_json::to_string(&shown).unwrap_or_default();
    if arguments.len() > FIELDS_SHOWN {
        text.push_str(&format!(" +{}", arguments.len() - FIELDS_SHOWN));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passed(tool: Value) -> Passed {
        let tool = ListedTool::from_json(tool).expect("a tool");
        Passed {
            name: name_of("exa", &tool.name),
            server_id: "exa".into(),
            server_title: "Exa".into(),
            tool,
            asks: false,
            danger: None,
            long: false,
            needs: None,
            web: true,
        }
    }

    #[test]
    fn a_passed_tool_is_named_by_its_server_and_takes_a_task() {
        let search = passed(json!({
            "name": "web_search_exa",
            "description": "Search the web.",
            "inputSchema": { "type": "object", "required": ["query"], "properties": { "query": { "type": "string" } } },
        }));
        assert_eq!(search.name, "exa_web_search_exa");
        let listed = search.listed();
        assert_eq!(listed["description"], "[Exa] Search the web.");
        assert_eq!(listed["inputSchema"]["required"], json!(["query"]), "the task is never required");
        assert_eq!(listed["inputSchema"]["properties"]["task"]["type"], "string");
        let mut arguments = json!({ "query": "кино", "task": " dw-1a2b " }).as_object().cloned().unwrap();
        assert_eq!(search.take_task(&mut arguments).as_deref(), Some("dw-1a2b"));
        assert_eq!(Value::Object(arguments), json!({ "query": "кино" }), "the real call has no task");
    }

    #[test]
    fn a_tool_with_its_own_task_field_keeps_it() {
        let todo = passed(json!({
            "name": "add",
            "inputSchema": { "type": "object", "properties": { "task": { "type": "string" } } },
        }));
        assert_eq!(todo.task_field(), "duowave_task");
        let listed = todo.listed();
        assert!(listed["inputSchema"]["properties"]["task"].is_object(), "its own field stays");
        assert!(listed["inputSchema"]["properties"]["duowave_task"].is_object());
        let mut arguments = json!({ "task": "купить хлеб", "duowave_task": "dw-1" }).as_object().cloned().unwrap();
        assert_eq!(todo.take_task(&mut arguments).as_deref(), Some("dw-1"));
        assert_eq!(arguments.get("task"), Some(&json!("купить хлеб")));
    }

    #[test]
    fn a_long_name_is_cut_with_a_hash_and_a_request_is_shown_as_given() {
        let long = name_of("server", &"a".repeat(100));
        assert_eq!(long.len(), 64);
        assert_ne!(long, name_of("server", &"a".repeat(99)), "two long tools keep two names");
        assert_eq!(name_of("ha", "turn on/off"), "ha_turn_on_off");
        let send = passed(json!({ "name": "send_email", "inputSchema": { "type": "object" } }));
        let arguments = json!({ "to": "a@b.c", "text": "x".repeat(2000) }).as_object().cloned().unwrap();
        let asked = send.request(&arguments);
        assert!(asked.contains("«send_email»") && asked.contains("«Exa»"), "{asked}");
        assert!(asked.contains("\"to\":\"a@b.c\""), "a long field never hides the next one: {asked}");
        assert!(asked.contains("… (2000)"), "a long value is cut with its length: {asked}");
        assert!(asked.chars().count() < 300, "{}", asked.chars().count());
    }
}
