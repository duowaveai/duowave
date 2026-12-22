//! The Dexter MCP (docs/plans/touch.md, «Клиент экрана», stage 1): Steelman Labs' own screen client, run from its
//! environment as this gateway's MCP program over stdio (mcp/programs.rs). It captures the screen, sends frames to the
//! server, plays the mouse and keys Dexter-1 predicts, and stops when the person moves the mouse.
//!
//! The planner gets its `act` as it is, with three changes: no `type` action (text goes through Dictation's typing,
//! which refuses password fields), and three fields of DuoWave's own that never reach the MCP: `effect` (what the
//! actions do: a send, a payment, a post, a deletion is asked first), `ask` (the question for such an act) and `line`
//! (what the pill and «как там?» say).
//!
//! The MCP starts through a launcher of DuoWave's (mcp_launcher.py) that leaves DuoWave's own process out of Dexter's
//! frames (docs/plans/touch-ux.md, «A»): the pill, the border and the layer never reach the planner. When ScreenCaptureKit
//! does not list DuoWave (no window of it on screen), Dexter refuses to start its capture; the session then starts
//! again without hiding, rather than not at all.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::install;
use crate::dialog::llm::LlmTool;
use crate::mcp::mcp_connection::{
    open_connection, CallError, ConnectionAuth, ConnectionEvent, ConnectionSpec, McpConnection,
};
use crate::mcp::mcp_presets::TransportKind;
use crate::mcp::mcp_tools::ToolCallResult;

/// How long the person's mouse must move before Dexter's client gives it back (`DEXTER_TAKEOVER_S`, read by
/// dexter_setup/settings.py at the pinned commit; its own default is 1 s): DuoWave lets go sooner.
const TAKEOVER_S: &str = "0.4";
/// The program starts and lists its tools within this.
const OPEN_WITHIN: Duration = Duration::from_secs(60);
/// An `act` returns after its `wait_s`, at most 20 s; a call that takes longer than this is lost.
const ACT_WITHIN: Duration = Duration::from_secs(60);
/// What Dexter's MCP says when the person took the mouse (the start of `TOOK_CONTROL_TEXT` in dexter_mcp/config.py at
/// the pinned commit): the session is over, and the work with it.
const TOOK_CONTROL: &str = "the user took control of the mouse";
/// What Dexter's MCP adds to every line that ends its session for the person's mouse (`LOST_MOUSE_SUFFIX` in
/// dexter_mcp/config.py at the pinned commit): the person took it, or Dexter lost sight of it (`TakeoverLost`).
const MOUSE_ENDED: &str = "Ask the user before you go on";
/// What Dexter's MCP says to an act after its session ended (`refuse_ended` in dexter_mcp/tools.py at the pinned
/// commit): the session is over, whatever ended it.
const SESSION_ENDED: &str = "the session ended (";
/// The kind of action DuoWave takes out of `act`.
const TYPE_ACTION: &str = "type";
/// The MCP's launcher (mcp_launcher.py): DuoWave's process out of the frames, then `python -m dexter_mcp`.
const LAUNCHER: &str = include_str!("mcp_launcher.py");
/// Where the launcher reads the process to hide.
const HIDDEN_PID: &str = "DUOWAVE_HIDDEN_PID";
/// What Dexter's capture says when ScreenCaptureKit lists no application of the hidden process (`find_application`
/// in dexter_adapter_mac/capture.py at the pinned commit).
const NOT_HIDDEN: &str = "so its windows cannot be hidden";

/// What an `act` brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Dexter's report: what played, what is queued, the news, the frame's place.
    pub text: String,
    /// The newest frame of the screen.
    pub jpeg: Option<Vec<u8>>,
    pub failed: bool,
}

/// A JPEG's width and height, from its frame header; None for anything else.
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    while at + 9 < bytes.len() {
        if bytes[at] != 0xFF {
            return None;
        }
        let marker = bytes[at + 1];
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        // Start of frame: baseline, progressive and the rest, not the tables between them (C4, C8, CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some((u32::from(width), u32::from(height)));
        }
        at += 2 + length;
    }
    None
}

impl Frame {
    /// The person took the mouse, or Dexter lost sight of it: Dexter let go and the session ended.
    pub fn took_control(&self) -> bool {
        self.text.contains(TOOK_CONTROL) || self.text.contains(MOUSE_ENDED)
    }

    /// Dexter refused the act: its session had ended (fix 24 of docs/plans/continuous-talk-b9-fixes.md).
    pub fn session_ended(&self) -> bool {
        self.text.contains(SESSION_ENDED)
    }

    /// Dexter could not leave DuoWave out of its capture: its process has no window ScreenCaptureKit lists.
    pub fn not_hidden(&self) -> bool {
        self.failed && self.text.contains(NOT_HIDDEN)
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
    /// The connection's news: `Closed` when Dexter's program ended by itself.
    events: Mutex<tokio::sync::mpsc::UnboundedReceiver<ConnectionEvent>>,
    /// Dexter's program ended, or its connection closed, by itself: the session is over.
    closed: AtomicBool,
    /// The MCP's own instructions, for the planner's prompt.
    pub instructions: String,
    /// `act` as the planner sees it.
    pub act: LlmTool,
}

impl Session {
    /// Starts the MCP with DuoWave left out of its frames, and its first frame; when Dexter cannot leave DuoWave out,
    /// once more without that. Why not: `open`'s or `begin`'s words.
    pub async fn start(dir: &Path, server: &str, cancel: &CancellationToken) -> Result<(Session, Frame), NoSession> {
        let (session, first) = Session::started(dir, server, Some(std::process::id()), cancel).await?;
        if !first.not_hidden() {
            return Ok((session, first));
        }
        tracing::warn!(target: "touch", "Dexter cannot leave DuoWave out of its frames: {}", first.text);
        session.finish().await;
        Session::started(dir, server, None, cancel).await
    }

    /// The MCP opened and its first frame; a session whose first `act` failed is closed.
    async fn started(
        dir: &Path,
        server: &str,
        hidden: Option<u32>,
        cancel: &CancellationToken,
    ) -> Result<(Session, Frame), NoSession> {
        let session = Session::open(dir, server, hidden).await.map_err(NoSession::Open)?;
        match session.begin(cancel).await {
            Ok(first) => Ok((session, first)),
            Err(why) => {
                session.finish().await;
                Err(NoSession::Begin(why))
            }
        }
    }

    /// Starts the MCP for the server at `server` and reads its `act`; `hidden` — the process its frames leave out. Why
    /// not: its own words, said by the work (`ScreenWords::client_failed`).
    pub async fn open(dir: &Path, server: &str, hidden: Option<u32>) -> Result<Session, String> {
        let spec = spec_of(dir, server, hidden);
        let log = Arc::new(|line: String| tracing::debug!(target: "touch", "dexter mcp: {line}"));
        let (connection, events) = tokio::time::timeout(OPEN_WITHIN, open_connection(&spec, log))
            .await
            .map_err(|_| "timeout".to_string())?
            .map_err(|error| error.to_string())?;
        let listed = match connection.tools().await {
            Ok(listed) => listed,
            Err(error) => {
                connection.close().await;
                return Err(error.to_string());
            }
        };
        let Some(act) = listed.iter().find(|tool| tool.name == "act") else {
            connection.close().await;
            return Err("no act tool".into());
        };
        let parameters = match planner_schema(&act.input_schema) {
            Ok(parameters) => parameters,
            Err(why) => {
                connection.close().await;
                return Err(why);
            }
        };
        let description = format!(
            "{}\n\nHere: no `type` action (call type_text after a batch that focused the field). Every call says \
             `effect` and `line`; an effect other than \"none\" goes alone, with `ask`.",
            act.description.trim()
        );
        let instructions = connection.instructions().unwrap_or_default();
        Ok(Session {
            connection,
            events: Mutex::new(events),
            closed: AtomicBool::new(false),
            instructions,
            act: LlmTool { name: "act".into(), description, parameters },
        })
    }

    /// One `act` with the planner's arguments: DuoWave's own fields taken out. Why not: the error's own words.
    pub async fn act(&self, input: &Map<String, Value>, cancel: &CancellationToken) -> Result<Frame, String> {
        let result = self.connection.call("act", forwarded(input), cancel, ACT_WITHIN).await.map_err(|error| {
            if error == CallError::Closed {
                self.closed.store(true, Ordering::Relaxed);
            }
            error.to_string()
        })?;
        Ok(frame_of(&result))
    }

    /// Whether Dexter's program ended, or its connection closed, by itself: its session is over (fix 24 of
    /// docs/plans/continuous-talk-b9-fixes.md). Our own `finish` does not count.
    pub fn over(&self) -> bool {
        let mut events = self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        while let Ok(event) = events.try_recv() {
            if matches!(event, ConnectionEvent::Closed) {
                self.closed.store(true, Ordering::Relaxed);
            }
        }
        self.closed.load(Ordering::Relaxed)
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

/// Why a session did not start: the MCP did not open, or its first `act` got no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoSession {
    Open(String),
    Begin(String),
}

/// How the MCP is started: the launcher on Python's command line, Dexter's settings and the process to hide in its
/// environment.
fn spec_of(dir: &Path, server: &str, hidden: Option<u32>) -> ConnectionSpec {
    let python = install::python_of(&install::mcp_env(dir));
    let mut env = BTreeMap::new();
    env.insert("DEXTER_SERVER_URL".to_string(), server.to_string());
    env.insert("DEXTER_TAKEOVER_S".to_string(), TAKEOVER_S.to_string());
    env.insert("PYTHONUNBUFFERED".to_string(), "1".to_string());
    env.insert("PYTHONPYCACHEPREFIX".to_string(), dir.join("pycache").display().to_string());
    if let Some(pid) = hidden {
        env.insert(HIDDEN_PID.to_string(), pid.to_string());
    }
    ConnectionSpec {
        id: "touch-dexter".into(),
        transport: TransportKind::Stdio,
        command: Some(python.display().to_string()),
        args: vec!["-c".into(), LAUNCHER.into()],
        env,
        cwd: Some(dir.join("mcp-home")),
        url: None,
        headers: Vec::new(),
        auth: ConnectionAuth::None,
        elicit: None,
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

    /// The pinned MCP's own `act` schema, as its `tools/list` gave it (Dexter v0.1.2, `DEXTER_SERVER_URL` set): a new
    /// pin brings a new copy.
    #[test]
    fn the_pinned_mcps_own_act_loses_typing_and_gains_duowaves_fields() {
        let mcp: Value = serde_json::from_str(include_str!("dexter_act_schema.json")).unwrap();
        let schema = planner_schema(&mcp).unwrap();
        assert!(!schema.to_string().contains("TypeSpec"));
        let kinds = schema.pointer("/properties/actions/items/discriminator/mapping").unwrap().as_object().unwrap();
        let mut kinds: Vec<&str> = kinds.keys().map(String::as_str).collect();
        kinds.sort_unstable();
        assert_eq!(kinds, ["click", "drag", "key", "move", "pointer", "scroll", "wait"]);
        assert_eq!(schema.pointer("/properties/actions/items/oneOf").unwrap().as_array().unwrap().len(), 7);
        for kept in ["actions", "remove", "stop", "wait_s", "watch", "effect", "ask", "line"] {
            assert!(schema["properties"].get(kept).is_some(), "{kept}");
        }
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

    /// DuoWave's process goes to the launcher, which runs Dexter's MCP; without a process to hide, nothing is hidden.
    #[test]
    fn the_mcp_starts_through_the_launcher_with_duowave_hidden() {
        let dir = Path::new("/tmp/touch");
        let spec = spec_of(dir, "ws://127.0.0.1:8765", Some(4242));
        assert_eq!(spec.args, vec!["-c".to_string(), LAUNCHER.to_string()]);
        assert_eq!(spec.env.get(HIDDEN_PID).map(String::as_str), Some("4242"));
        assert_eq!(spec.env.get("DEXTER_SERVER_URL").map(String::as_str), Some("ws://127.0.0.1:8765"));
        assert!(!spec_of(dir, "ws://127.0.0.1:8765", None).env.contains_key(HIDDEN_PID));
        assert!(LAUNCHER.contains(&format!("os.environ.get(\"{HIDDEN_PID}\"")));
        assert!(LAUNCHER.contains("dexter_adapter_mac.MacAdapter.__init__ = _hiding"));
        assert!(LAUNCHER.contains("runpy.run_module(\"dexter_mcp\", run_name=\"__main__\""));
    }

    /// The launcher reaches `-c` with its indentation, and Python compiles it where this machine has Python.
    #[test]
    fn the_mcp_launcher_is_python_as_written() {
        assert!(LAUNCHER.contains("\n    def _hiding(self, hidden_app_pid=None):\n        _init(self, "));
        let checked = std::process::Command::new("python3")
            .args(["-c", "import sys; compile(sys.argv[1], '<launcher>', 'exec')", LAUNCHER])
            .output();
        match checked {
            Ok(output) => assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("no python3 here, the launcher is not compiled: {error}"),
        }
    }

    /// Dexter's words when it cannot hide DuoWave start the session again without hiding; other failures do not.
    #[test]
    fn only_dexters_own_refusal_to_hide_is_taken_as_not_hidden() {
        let refused = Frame {
            text: "ScreenCaptureKit lists no application with pid 4242, so its windows cannot be hidden".into(),
            jpeg: None,
            failed: true,
        };
        assert!(refused.not_hidden());
        assert!(!Frame { failed: false, ..refused.clone() }.not_hidden());
        assert!(!Frame { text: "the screen recording permission is missing".into(), ..refused }.not_hidden());
    }

    #[test]
    fn effects_read_both_ways() {
        for name in Effect::ALL {
            assert_eq!(Effect::parse(name).unwrap().as_str(), name);
        }
        assert_eq!(Effect::parse("buy"), None);
    }

    #[test]
    fn a_frames_size_is_read() {
        // SOI, an APP0 of 2 bytes, then SOF0: precision, height 900, width 1440.
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x03, 0x84, 0x05, 0xA0, 0x03];
        assert_eq!(jpeg_size(&jpeg), Some((1440, 900)));
        assert_eq!(jpeg_size(b"not a jpeg"), None);
    }
}
