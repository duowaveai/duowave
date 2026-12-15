//! The Dexter MCP (docs/plans/touch.md, «Клиент экрана», stage 1): Steelman Labs' own screen client, run from its
//! environment as this gateway's MCP program over stdio (mcp/programs.rs). It captures the screen, sends frames to the
//! server, plays the mouse and keys Dexter-1 predicts, and stops when the person moves the mouse.
//!
//! The planner gets its `act` as it is, with three changes: no `type` action (text goes through Dictation's typing,
//! which refuses password fields), and three fields of DuoWave's own that never reach the MCP: `effect` (what the
//! actions do: a send, a payment, a post, a deletion is asked first), `ask` (the question for such an act) and `line`
//! (what the pill and «как там?» say).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::install;
use crate::dialog::llm::LlmTool;
use crate::mcp::mcp_connection::{open_connection, ConnectionAuth, ConnectionSpec, McpConnection};
use crate::mcp::mcp_presets::TransportKind;
use crate::mcp::mcp_tools::ToolCallResult;

/// How long the person's mouse must move before Dexter's client gives it back (`DEXTER_TAKEOVER_S`; its own default
/// is 1 s): DuoWave lets go sooner.
const TAKEOVER_S: &str = "0.4";
/// The program starts and lists its tools within this.
const OPEN_WITHIN: Duration = Duration::from_secs(60);
/// An `act` returns after its `wait_s`, at most 20 s; a call that takes longer than this is lost.
const ACT_WITHIN: Duration = Duration::from_secs(60);
/// What Dexter's client says when the person took the mouse (`TOOK_CONTROL` in dexter_client/config.py at the pinned
/// commit): the session is over, and the work with it.
const TOOK_CONTROL: &str = "the user took control of the mouse";
/// The kind of action DuoWave takes out of `act`.
const TYPE_ACTION: &str = "type";

/// What an `act` brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Dexter's report: what played, what is queued, the news, the frame's place.
    pub text: String,
    /// The newest frame of the screen.
    pub jpeg: Option<Vec<u8>>,
    pub failed: bool,
}

impl Frame {
    /// The person took the mouse: Dexter let go and the session ended.
    pub fn took_control(&self) -> bool {
        self.text.contains(TOOK_CONTROL)
    }
}

/// What an `act` of the planner does, as DuoWave counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Send,
    Pay,
    Publish,
    Delete,
}

impl Effect {
    pub const ALL: [&'static str; 5] = ["none", "send", "pay", "publish", "delete"];

    pub fn parse(text: &str) -> Option<Effect> {
        match text {
            "none" => Some(Effect::None),
            "send" => Some(Effect::Send),
            "pay" => Some(Effect::Pay),
            "publish" => Some(Effect::Publish),
            "delete" => Some(Effect::Delete),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        Effect::ALL[self as usize]
    }
}

/// An open Dexter MCP.
pub struct Session {
    connection: McpConnection,
    /// The MCP's own instructions, for the planner's prompt.
    pub instructions: String,
    /// `act` as the planner sees it.
    pub act: LlmTool,
}

impl Session {
    /// Starts the MCP for the server at `server` and reads its `act`.
    pub async fn open(dir: &Path, server: &str) -> Result<Session, String> {
        let python = install::python_of(&install::mcp_env(dir));
        let mut env = BTreeMap::new();
        env.insert("DEXTER_SERVER_URL".to_string(), server.to_string());
        env.insert("DEXTER_TAKEOVER_S".to_string(), TAKEOVER_S.to_string());
        env.insert("PYTHONUNBUFFERED".to_string(), "1".to_string());
        env.insert("PYTHONPYCACHEPREFIX".to_string(), dir.join("pycache").display().to_string());
        let spec = ConnectionSpec {
            id: "touch-dexter".into(),
            transport: TransportKind::Stdio,
            command: Some(python.display().to_string()),
            args: vec!["-m".into(), "dexter_mcp".into()],
            env,
            cwd: Some(dir.join("mcp-home")),
            url: None,
            headers: Vec::new(),
            auth: ConnectionAuth::None,
            elicit: None,
        };
        let log = Arc::new(|line: String| tracing::debug!(target: "touch", "dexter mcp: {line}"));
        let failed = |why: &dyn std::fmt::Display| crate::tr!("Клиент экрана Dexter не запустился: {why}", why = why);
        let (connection, _events) = tokio::time::timeout(OPEN_WITHIN, open_connection(&spec, log))
            .await
            .map_err(|_| failed(&"timeout"))?
            .map_err(|error| failed(&error))?;
        let listed = match connection.tools().await {
            Ok(listed) => listed,
            Err(error) => {
                connection.close().await;
                return Err(failed(&error));
            }
        };
        let Some(act) = listed.iter().find(|tool| tool.name == "act") else {
            connection.close().await;
            return Err(failed(&"no act tool"));
        };
        let parameters = match planner_schema(&act.input_schema) {
            Ok(parameters) => parameters,
            Err(why) => {
                connection.close().await;
                return Err(failed(&why));
            }
        };
        let description = format!(
            "{}\n\nHere: no `type` action (call type_text after a batch that focused the field). Every call says \
             `effect` and `line`; an effect other than \"none\" goes alone, with `ask`.",
            act.description.trim()
        );
        let instructions = connection.instructions().unwrap_or_default();
        Ok(Session { connection, instructions, act: LlmTool { name: "act".into(), description, parameters } })
    }

    /// One `act` with the planner's arguments: DuoWave's own fields taken out.
    pub async fn act(&self, input: &Map<String, Value>, cancel: &CancellationToken) -> Result<Frame, String> {
        let result = self
            .connection
            .call("act", forwarded(input), cancel, ACT_WITHIN)
            .await
            .map_err(|error| crate::tr!("Dexter не ответил: {error}", error = error))?;
        Ok(frame_of(&result))
    }

    /// Opens Dexter's session: the first `act` takes no actions and brings the first frame.
    pub async fn begin(&self, cancel: &CancellationToken) -> Result<Frame, String> {
        self.act(&Map::new(), cancel).await
    }

    /// The mouse goes back to the person: what plays stops, the queue empties, the session closes, the program ends.
    pub async fn finish(self) {
        let cancel = CancellationToken::new();
        let stop = json!({"stop": true, "wait_s": 0});
        if let Value::Object(stop) = stop {
            let _ = self.connection.call("act", stop, &cancel, Duration::from_secs(15)).await;
        }
        let _ = self.connection.call("close", Map::new(), &cancel, Duration::from_secs(15)).await;
        self.connection.close().await;
    }
}

/// The arguments the MCP gets: the planner's without DuoWave's own fields.
pub fn forwarded(input: &Map<String, Value>) -> Map<String, Value> {
    let mut input = input.clone();
    for own in ["effect", "ask", "line"] {
        input.remove(own);
    }
    input
}

/// How many actions an `act` adds.
pub fn actions_in(input: &Map<String, Value>) -> usize {
    input.get("actions").and_then(Value::as_array).map(Vec::len).unwrap_or(0)
}

/// The MCP's `act` schema as the planner gets it: the `type` action left out, DuoWave's fields added. A schema of
/// another shape than the pinned MCP's is refused rather than guessed at.
pub fn planner_schema(mcp: &Value) -> Result<Value, String> {
    let mut schema = mcp.clone();
    let wrong = || "the act schema is not the pinned Dexter MCP's".to_string();
    let items = schema.pointer_mut("/properties/actions/items").ok_or_else(wrong)?;
    let typed_ref =
        items.pointer("/discriminator/mapping/type").and_then(Value::as_str).map(str::to_string).ok_or_else(wrong)?;
    if let Some(mapping) = items.pointer_mut("/discriminator/mapping").and_then(Value::as_object_mut) {
        mapping.remove(TYPE_ACTION);
    }
    let one_of = items.get_mut("oneOf").and_then(Value::as_array_mut).ok_or_else(wrong)?;
    one_of.retain(|choice| choice.get("$ref").and_then(Value::as_str) != Some(typed_ref.as_str()));
    if let Some(name) = typed_ref.strip_prefix("#/$defs/") {
        if let Some(defs) = schema.get_mut("$defs").and_then(Value::as_object_mut) {
            defs.remove(name);
        }
    }
    let properties = schema.get_mut("properties").and_then(Value::as_object_mut).ok_or_else(wrong)?;
    properties.insert(
        "effect".into(),
        json!({
            "type": "string",
            "enum": Effect::ALL,
            "description": "What the actions do: \"none\" for clicks, keys and scrolling that change nothing outside \
                this Mac; \"send\" for the click or key that sends a message, a mail or a form; \"pay\" for one that \
                buys or pays; \"publish\" for one that posts or shares; \"delete\" for one that deletes or empties. \
                An effect other than \"none\" goes alone: exactly one action in this call."
        }),
    );
    properties.insert(
        "ask".into(),
        json!({
            "type": "string",
            "description": "For an effect other than \"none\": the question the person answers by a tap, in their \
                language, naming what and to whom, such as «Отправить ответ Ане?»."
        }),
    );
    properties.insert(
        "line".into(),
        json!({
            "type": "string",
            "description": "What you do now, for the person, in their language, 2 to 6 words: «Открываю письмо Ани»."
        }),
    );
    let required = schema.as_object_mut().ok_or_else(wrong)?.entry("required").or_insert_with(|| json!([]));
    if let Some(required) = required.as_array_mut() {
        for own in ["effect", "line"] {
            if !required.iter().any(|name| name == own) {
                required.push(json!(own));
            }
        }
    }
    if schema.to_string().contains(&typed_ref) {
        return Err(wrong());
    }
    Ok(schema)
}

/// Dexter's answer: its text and its newest frame.
pub fn frame_of(result: &ToolCallResult) -> Frame {
    let mut text = Vec::new();
    let mut jpeg = None;
    for item in &result.content {
        match item.get("type").and_then(Value::as_str) {
            Some("text") => text.extend(item.get("text").and_then(Value::as_str).map(str::to_string)),
            Some("image") => {
                let data = item.get("data").and_then(Value::as_str).unwrap_or_default();
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                    jpeg = Some(bytes);
                }
            }
            _ => {}
        }
    }
    Frame { text: text.join("\n"), jpeg, failed: result.is_error }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pinned MCP's `act` schema, cut to what the change touches.
    fn mcp_schema() -> Value {
        json!({
            "title": "ActArgs",
            "type": "object",
            "properties": {
                "actions": {"type": "array", "items": {
                    "discriminator": {"propertyName": "tool", "mapping": {
                        "click": "#/$defs/ClickSpec", "key": "#/$defs/KeySpec",
                        "pointer": "#/$defs/PointerSpec", "type": "#/$defs/TypeSpec"
                    }},
                    "oneOf": [
                        {"$ref": "#/$defs/PointerSpec"}, {"$ref": "#/$defs/ClickSpec"},
                        {"$ref": "#/$defs/TypeSpec"}, {"$ref": "#/$defs/KeySpec"}
                    ]
                }},
                "stop": {"type": "boolean", "default": false},
                "wait_s": {"type": "number", "default": 10.0}
            },
            "$defs": {
                "PointerSpec": {"type": "object"}, "ClickSpec": {"type": "object"},
                "TypeSpec": {"type": "object", "properties": {"text": {"type": "string"}}},
                "KeySpec": {"type": "object"}
            }
        })
    }

    #[test]
    fn the_planner_gets_act_without_typing_and_with_effect_and_line() {
        let schema = planner_schema(&mcp_schema()).unwrap();
        let text = schema.to_string();
        assert!(!text.contains("TypeSpec"));
        assert!(schema.pointer("/properties/actions/items/discriminator/mapping/type").is_none());
        assert_eq!(schema.pointer("/properties/actions/items/oneOf").unwrap().as_array().unwrap().len(), 3);
        assert!(schema.pointer("/properties/effect/enum").is_some());
        assert_eq!(schema["required"], json!(["effect", "line"]));
    }

    #[test]
    fn a_schema_of_another_shape_is_refused() {
        assert!(planner_schema(&json!({"type": "object", "properties": {}})).is_err());
    }

    #[test]
    fn duowaves_fields_never_reach_the_mcp() {
        let input = json!({"actions": [{"id": "a", "tool": "click", "x": 1, "y": 2}], "effect": "send", "ask": "?",
            "line": "Жму"});
        let Value::Object(input) = input else { unreachable!() };
        let sent = forwarded(&input);
        assert_eq!(sent.keys().collect::<Vec<_>>(), ["actions"]);
        assert_eq!(actions_in(&input), 1);
    }

    #[test]
    fn a_frame_is_dexters_text_and_its_newest_picture() {
        let picture = base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff]);
        let result = ToolCallResult::from_json(&json!({
            "content": [
                {"type": "text", "text": "state: playing"},
                {"type": "image", "data": picture, "mimeType": "image/jpeg"}
            ]
        }));
        let frame = frame_of(&result);
        assert_eq!(frame.text, "state: playing");
        assert_eq!(frame.jpeg, Some(vec![0xff, 0xd8, 0xff]));
        assert!(!frame.failed && !frame.took_control());
        let taken = Frame {
            text: "the session ended (the user took control of the mouse. Ask the user…)".into(),
            jpeg: None,
            failed: true,
        };
        assert!(taken.took_control());
    }

    #[test]
    fn effects_read_both_ways() {
        for name in Effect::ALL {
            assert_eq!(Effect::parse(name).unwrap().as_str(), name);
        }
        assert_eq!(Effect::parse("buy"), None);
    }
}
