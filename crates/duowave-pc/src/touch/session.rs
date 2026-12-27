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
//!
//! On Windows and Linux the same launcher makes Dexter ask DuoWave before each press (door.rs): the door is the
//! session's and closes with it.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::catalog::CLIENT;
use super::door::{AtApp, Door};
use super::install;
use crate::core::danger::Danger;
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
/// On Wayland the first `act` waits for the person too: the desktop asks them about the screen, and Dexter waits for the
/// answer 120 s (`CONSENT_WAIT_S` in dexter_adapter_linux/wayland/config.py at the pinned commit).
const ANSWER_WITHIN: Duration = Duration::from_secs(150);
/// What Dexter's MCP says when the person took the mouse (the start of `TOOK_CONTROL_TEXT` in dexter_mcp/config.py at
/// the pinned commit): the session is over, and the work with it.
const TOOK_CONTROL: &str = "the user took control of the mouse";
/// What Dexter's MCP adds to every line that ends its session for the person's mouse (`LOST_MOUSE_SUFFIX` in
/// dexter_mcp/config.py at the pinned commit): the person took it, or Dexter lost sight of it (`TakeoverLost`).
const MOUSE_ENDED: &str = "Ask the user before you go on";
/// What Dexter's MCP says to an act after its session ended (`refuse_ended` in dexter_mcp/tools.py at the pinned
/// commit): the session is over, whatever ended it.
const SESSION_ENDED: &str = "the session ended (";
/// The longest an `act` may wait for its first news (`MAX_WAIT_S` in dexter_client/actions.py at the pinned commit).
const WAIT_MOST: Duration = Duration::from_secs(20);
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// The kind of action DuoWave takes out of `act`.
const TYPE_ACTION: &str = "type";
/// The MCP's launcher (mcp_launcher.py): DuoWave's process out of the frames, then `python -m dexter_mcp`.
const LAUNCHER: &str = include_str!("mcp_launcher.py");
/// Where the launcher reads the process to hide.
const HIDDEN_PID: &str = "DUOWAVE_HIDDEN_PID";
/// How the launcher says that the door let nobody in.
const NO_DOOR: &str = "DuoWave's door is closed";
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

    /// Whether some of the queue plays or waits; None — the answer is no report of Dexter's (`build_content` in
    /// dexter_mcp/render.py at the pinned commit).
    fn queue_plays(&self) -> Option<bool> {
        let playing = self.text.lines().find(|line| line.starts_with("playing: "))?;
        let waits = |line: &str| line.starts_with("queued: ") || line.starts_with("held: ");
        Some(playing != "playing: nothing" || self.text.lines().any(waits))
    }

    /// A step failed, and Dexter would begin the next act with it again.
    fn queue_held(&self) -> bool {
        self.text.lines().any(|line| line.starts_with("held: "))
    }
}

/// What of the planner's may play now: a batch plays on after its act returned.
#[derive(Debug, Default)]
struct Queue {
    plays: bool,
    /// What it does, in the planner's words.
    words: Vec<String>,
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

    /// What the person's yes to a step with this effect allows.
    pub fn danger(self) -> Option<Danger> {
        match self {
            Effect::None => None,
            Effect::Send | Effect::Publish => Some(Danger::Outside),
            Effect::Pay => Some(Danger::Money),
            Effect::Delete => Some(Danger::Delete),
        }
    }
}

/// What Dexter's client needs of this computer's session to see its screen and move its mouse, beside what every
/// program gets (mcp/programs.rs): X11's and Wayland's own variables, and the session's bus.
#[cfg(target_os = "linux")]
const OF_THE_SCREEN: &[&str] = &[
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_CURRENT_DESKTOP",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
];
#[cfg(not(target_os = "linux"))]
const OF_THE_SCREEN: &[&str] = &[];

/// What Dexter's client said last on its stderr: Python's own reason why it did not start, or ended by itself.
#[derive(Default)]
struct LastWords(Mutex<VecDeque<String>>);

impl LastWords {
    const KEPT: usize = 40;

    fn lines(&self) -> std::sync::MutexGuard<'_, VecDeque<String>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn hear(&self, line: String) {
        let mut lines = self.lines();
        if lines.len() == LastWords::KEPT {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// What happened, with these words, into the log.
    fn tell(&self, what: &str) {
        let lines: Vec<String> = self.lines().iter().cloned().collect();
        tracing::warn!(target: "touch", "{what}\n{}", lines.join("\n"));
    }

    /// Why the client did not start: its own last line, or `error`. A client that ends at once is started once more
    /// (mcp/programs.rs), and the door lets in one program: that the second found it closed is no reason.
    fn reason(&self, error: &str) -> String {
        self.tell(&format!("Dexter's client did not start: {error}"));
        let lines = self.lines();
        let own = lines.iter().rev().find(|line| !line.starts_with(NO_DOOR)).or(lines.back());
        own.cloned().unwrap_or_else(|| error.to_string())
    }
}

/// An open Dexter MCP.
pub struct Session {
    connection: McpConnection,
    /// Where Dexter's client asks before a press; None on a Mac, whose event tap sees every press.
    door: Option<Door>,
    /// The connection's news: `Closed` when Dexter's program ended by itself.
    events: Mutex<tokio::sync::mpsc::UnboundedReceiver<ConnectionEvent>>,
    /// Dexter's program ended, or its connection closed, by itself: the session is over.
    closed: AtomicBool,
    said: Arc<LastWords>,
    queue: Mutex<Queue>,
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
        let door = match cfg!(target_os = "macos") {
            true => None,
            false => Some(Door::open(Arc::new(AtApp)).await.map_err(|error| error.to_string())?),
        };
        let spec = spec_of(dir, server, hidden, door.as_ref());
        let said = Arc::new(LastWords::default());
        let log = {
            let said = said.clone();
            Arc::new(move |line: String| {
                tracing::debug!(target: "touch", "dexter mcp: {line}");
                said.hear(line);
            })
        };
        let (connection, events) = tokio::time::timeout(OPEN_WITHIN, open_connection(&spec, log))
            .await
            .map_err(|_| said.reason("timeout"))?
            .map_err(|error| said.reason(&error.to_string()))?;
        let listed = match connection.tools().await {
            Ok(listed) => listed,
            Err(error) => {
                connection.close().await;
                return Err(said.reason(&error.to_string()));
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
            door,
            events: Mutex::new(events),
            closed: AtomicBool::new(false),
            said,
            queue: Mutex::default(),
            instructions,
            act: LlmTool { name: "act".into(), description, parameters },
        })
    }

    /// One `act` with the planner's arguments: DuoWave's own fields taken out. Why not: the error's own words.
    pub async fn act(&self, input: &Map<String, Value>, cancel: &CancellationToken) -> Result<Frame, String> {
        self.act_within(input, cancel, ACT_WITHIN).await
    }

    async fn act_within(
        &self,
        input: &Map<String, Value>,
        cancel: &CancellationToken,
        within: Duration,
    ) -> Result<Frame, String> {
        let (played, words) = {
            let mut queue = self.queue();
            let played = queue.plays;
            if !played {
                queue.words.clear();
            }
            queue.words.extend(words_in(input));
            queue.plays |= actions_in(input) > 0;
            (played, queue.words.clone())
        };
        if let Some(port) = super::port::port() {
            port.planned(words);
        }
        let result = self.connection.call("act", forwarded(input), cancel, within).await.map_err(|error| {
            if error == CallError::Closed {
                self.ended();
            }
            error.to_string()
        })?;
        let frame = frame_of(&result);
        // An act that Dexter refused added nothing, and its answer is no report.
        self.queue().plays = frame.queue_plays().unwrap_or(played);
        Ok(frame)
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether something of the acts before may still play.
    pub fn plays(&self) -> bool {
        self.queue().plays
    }

    /// The screen now, at the first news or after `wait`; nothing of the planner's is added.
    pub async fn look(&self, wait: Duration, cancel: &CancellationToken) -> Result<Frame, String> {
        self.act(&bare_act(false, wait), cancel).await
    }

    /// Lets what still plays end, `WAIT_MOST` in all: the newest frame, with all the news on the way. A queue Dexter holds
    /// at a failed step is emptied.
    pub async fn play_out(&self, cancel: &CancellationToken) -> Result<Frame, String> {
        let until = tokio::time::Instant::now() + WAIT_MOST;
        let mut news = String::new();
        loop {
            let left = until.saturating_duration_since(tokio::time::Instant::now());
            let mut frame = self.look(left, cancel).await?;
            if frame.queue_plays() == Some(true) && !frame.queue_held() && !left.is_zero() {
                news.extend(frame.text.lines().filter(|line| line.starts_with("news: ")).flat_map(|line| [line, "\n"]));
                // Dexter answers at once while its model is not ready to go on.
                tokio::time::sleep(LOOK_EVERY).await;
                continue;
            }
            if frame.queue_held() {
                news.extend([frame.text.as_str(), "\nThe queue was emptied:\n"]);
                frame = self.act(&bare_act(true, Duration::ZERO), cancel).await?;
            }
            frame.text.insert_str(0, &news);
            return Ok(frame);
        }
    }

    /// Whether Dexter's program ended, or its connection closed, by itself: its session is over (fix 24 of
    /// docs/plans/continuous-talk-b9-fixes.md). Our own `finish` does not count.
    pub fn over(&self) -> bool {
        let mut events = self.events.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        while let Ok(event) = events.try_recv() {
            if matches!(event, ConnectionEvent::Closed) {
                self.ended();
            }
        }
        self.closed.load(Ordering::Relaxed)
    }

    fn ended(&self) {
        if !self.closed.swap(true, Ordering::Relaxed) {
            self.said.tell("Dexter's client ended by itself");
        }
    }

    /// After a press the door held: Dexter keeps the refused step at the head of its queue and would play it again with
    /// the next act, so the queue is emptied. Its newest frame; None where there is no door: a Mac's tap drops the one
    /// press, and Dexter goes on by itself.
    pub async fn drop_queue(&self, cancel: &CancellationToken) -> Option<Frame> {
        self.door.as_ref()?;
        self.act(&bare_act(true, Duration::ZERO), cancel).await.ok()
    }

    /// Opens Dexter's session: the first `act` takes no actions and brings the first frame.
    pub async fn begin(&self, cancel: &CancellationToken) -> Result<Frame, String> {
        let within = if super::port::wayland() { ANSWER_WITHIN } else { ACT_WITHIN };
        self.act_within(&Map::new(), cancel, within).await
    }

    /// The mouse goes back to the person: what plays stops, the queue empties, the session closes, the program ends.
    pub async fn finish(self) {
        let cancel = CancellationToken::new();
        let stop = bare_act(true, Duration::ZERO);
        let _ = self.connection.call("act", stop, &cancel, Duration::from_secs(15)).await;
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

/// How the MCP is started: the launcher on Python's command line, Dexter's settings, the process to hide and the door in
/// its environment.
fn spec_of(dir: &Path, server: &str, hidden: Option<u32>, door: Option<&Door>) -> ConnectionSpec {
    let python = install::python_of(&install::client_env(dir, &CLIENT));
    let mut env = BTreeMap::new();
    env.insert("DEXTER_SERVER_URL".to_string(), server.to_string());
    env.insert("DEXTER_TAKEOVER_S".to_string(), TAKEOVER_S.to_string());
    env.insert("PYTHONUNBUFFERED".to_string(), "1".to_string());
    env.insert("PYTHONPYCACHEPREFIX".to_string(), dir.join("pycache").display().to_string());
    if let Some(pid) = hidden {
        env.insert(HIDDEN_PID.to_string(), pid.to_string());
    }
    env.extend(door.into_iter().flat_map(Door::env).map(|(name, value)| (name.to_string(), value)));
    env.extend(OF_THE_SCREEN.iter().filter_map(|name| {
        let value = std::env::var(name).ok()?;
        // Dexter takes no other session, and without it looks at the two above, as DuoWave does (duowave-screen).
        let known = *name != "XDG_SESSION_TYPE" || matches!(value.as_str(), "x11" | "wayland");
        known.then(|| (name.to_string(), value))
    }));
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
    for own in ["effect", "ask", "line", "step"] {
        input.remove(own);
    }
    input
}

/// An act of DuoWave's own, as the planner would send it: these keys together, once. Its action is new each time: Dexter
/// plays no id twice.
pub fn keys_act(keys: &[&str], line: &str) -> Map<String, Value> {
    static SENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = format!("duowave-keys-{}", SENT.fetch_add(1, Ordering::Relaxed));
    let action = json!({"id": id, "tool": "key", "keys": keys});
    let fields = [("actions", json!([action])), ("effect", json!(Effect::None.as_str())), ("line", json!(line))];
    fields.map(|(name, value)| (name.to_string(), value)).into_iter().collect()
}

/// An act with no actions: it waits for the first news, `wait` at most; `stop` — the queue is emptied first.
fn bare_act(stop: bool, wait: Duration) -> Map<String, Value> {
    let fields = [("stop", json!(stop)), ("wait_s", json!(wait.as_secs_f64()))];
    fields.map(|(name, value)| (name.to_string(), value)).into_iter().collect()
}

/// An act the person said yes to returns when its one action is over: the guard is open until then.
pub fn to_the_end(input: &Map<String, Value>) -> Map<String, Value> {
    let mut input = input.clone();
    input.insert("wait_s".into(), json!(WAIT_MOST.as_secs()));
    input
}

/// How many actions an `act` adds.
pub fn actions_in(input: &Map<String, Value>) -> usize {
    input.get("actions").and_then(Value::as_array).map(Vec::len).unwrap_or(0)
}

/// What an `act` does, action by action, in the planner's words: what it asks of Dexter-1, and for a press on a pixel the
/// act's own line.
fn words_in(input: &Map<String, Value>) -> impl Iterator<Item = String> + '_ {
    let actions = input.get("actions").and_then(Value::as_array).into_iter().flatten();
    let words = actions.filter_map(|action| match action.get("tool").and_then(Value::as_str) {
        Some("click" | "drag") => input.get("line")?.as_str(),
        _ => action.get("instruction")?.as_str(),
    });
    words.map(str::to_string)
}

/// The field of every call that acts on the screen: the step of its plan the planner is at. The plan goes on by it
/// (`TalkLayer::plan_at`): asked only to send the plan again when a step ends, no planner ever did (24.12: all five
/// planned runs sent it once, and ended «Готово» with one step ticked).
pub fn step_field() -> Value {
    json!({
        "type": "integer",
        "minimum": 0,
        "description": "The number of your plan's step this is for, as the answer to plan gave it; 0 with no plan. A \
            new number here says that the step before it is done."
    })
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
                this computer; \"send\" for the click or key that sends a message, a mail or a form; \"pay\" for one that \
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
    properties.insert("step".into(), step_field());
    let required = schema.as_object_mut().ok_or_else(wrong)?.entry("required").or_insert_with(|| json!([]));
    if let Some(required) = required.as_array_mut() {
        for own in ["effect", "line", "step"] {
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

    /// A client that ends at once is started again, and on Windows and Linux finds the door closed: the reason told is
    /// the first one's.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_client_that_does_not_start_says_why() {
        use std::os::unix::fs::PermissionsExt as _;
        crate::mcp::mcp_connection::set_programs(Arc::new(crate::mcp::programs::OnThisComputer));
        let dir = tempfile::tempdir().unwrap();
        let python = install::python_of(&install::client_env(dir.path(), &CLIENT));
        std::fs::create_dir_all(python.parent().unwrap()).unwrap();
        let program = format!(
            "#!/bin/sh\n\
             if [ -e started ]; then echo \"{NO_DOOR}: refused\" >&2; exit 1; fi\n\
             touch started\n\
             echo 'Traceback (most recent call last):' >&2\n\
             echo 'ImportError: no such library' >&2\n\
             exit 1\n"
        );
        std::fs::write(&python, program).unwrap();
        std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755)).unwrap();
        let why = Session::open(dir.path(), "ws://127.0.0.1:1/ws", None).await.err().expect("it did not start");
        assert_eq!(why, "ImportError: no such library");
        assert!(LAUNCHER.contains(&format!("sys.exit(f\"{NO_DOOR}: ")), "the launcher says it in these words");
    }

    #[test]
    fn the_planner_gets_act_without_typing_and_with_effect_and_line() {
        let schema = planner_schema(&mcp_schema()).unwrap();
        let text = schema.to_string();
        assert!(!text.contains("TypeSpec"));
        assert!(schema.pointer("/properties/actions/items/discriminator/mapping/type").is_none());
        assert_eq!(schema.pointer("/properties/actions/items/oneOf").unwrap().as_array().unwrap().len(), 3);
        assert!(schema.pointer("/properties/effect/enum").is_some());
        assert_eq!(schema["required"], json!(["effect", "line", "step"]));
    }

    /// The pinned MCP's own `act` schema, as its `tools/list` gave it (Dexter v0.1.4, `DEXTER_SERVER_URL` set): a new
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
        for kept in ["actions", "remove", "stop", "wait_s", "watch", "effect", "ask", "line", "step"] {
            assert!(schema["properties"].get(kept).is_some(), "{kept}");
        }
        // New in v0.1.4: a hover says it never presses, and a wait may end once the screen is still.
        for (kind, new) in [("pointer", "needs_input"), ("wait", "still_s")] {
            let named = schema.pointer(&format!("/properties/actions/items/discriminator/mapping/{kind}"));
            let spec = named.and_then(Value::as_str).and_then(|name| schema.pointer(name.trim_start_matches('#')));
            assert!(spec.is_some_and(|spec| spec["properties"].get(new).is_some()), "{kind} has no {new}");
        }
        assert_eq!(schema["required"], json!(["effect", "line", "step"]));
    }

    #[test]
    fn a_schema_of_another_shape_is_refused() {
        assert!(planner_schema(&json!({"type": "object", "properties": {}})).is_err());
    }

    #[test]
    fn duowaves_fields_never_reach_the_mcp() {
        let input = json!({"actions": [{"id": "a", "tool": "click", "x": 1, "y": 2}], "effect": "send", "ask": "?",
            "line": "Жму", "step": 2});
        let Value::Object(input) = input else { unreachable!() };
        let sent = forwarded(&input);
        assert_eq!(sent.keys().collect::<Vec<_>>(), ["actions"]);
        assert_eq!(actions_in(&input), 1);
        assert_eq!(words_in(&input).collect::<Vec<_>>(), ["Жму"], "a press on a pixel has the act's words alone");
    }

    #[test]
    fn dexter_plays_no_id_twice() {
        let id = || keys_act(&["ctrl", "v"], "").get("actions").unwrap()[0]["id"].clone();
        assert_ne!(id(), id());
    }

    /// Reports as `build_content` of the pinned Dexter writes them.
    #[test]
    fn a_report_says_whether_something_still_plays() {
        let of = |text: &str| Frame { text: text.into(), jpeg: None, failed: false };
        let over = of("session ready, model dexter-1\nnews: a click left at screen point (1, 2): clicked\n\
            playing: nothing\nframe: 1440x900 pixels showing 1440x900 at (0, 0) in screen points.");
        assert_eq!((over.queue_plays(), over.queue_held()), (Some(false), false));
        let plays = of("session ready\nplaying: b key keys=['a'] for 0.2 s\nqueued: c scroll 1 notches");
        assert_eq!((plays.queue_plays(), plays.queue_held()), (Some(true), false));
        assert_eq!(of("session ready\nplaying: nothing\nqueued: c key keys=['a']").queue_plays(), Some(true));
        let held = of("session ready\nplaying: nothing\nqueued: a click left\nheld: a failed: DuoWave held this \
            press: Send. The next act with actions or remove plays on from the head of the queue.");
        assert_eq!((held.queue_plays(), held.queue_held()), (Some(true), true));
        assert_eq!(of("refused: no frame yet").queue_plays(), None);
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
        let spec = spec_of(dir, "ws://127.0.0.1:8765", Some(4242), None);
        assert_eq!(spec.args, vec!["-c".to_string(), LAUNCHER.to_string()]);
        assert_eq!(spec.env.get(HIDDEN_PID).map(String::as_str), Some("4242"));
        assert_eq!(spec.env.get("DEXTER_SERVER_URL").map(String::as_str), Some("ws://127.0.0.1:8765"));
        assert!(!spec_of(dir, "ws://127.0.0.1:8765", None, None).env.contains_key(HIDDEN_PID));
        assert!(LAUNCHER.contains(&format!("os.environ.get(\"{HIDDEN_PID}\"")));
        assert!(LAUNCHER.contains("dexter_adapter_mac.MacAdapter.__init__ = _hiding"));
        assert!(LAUNCHER.contains("runpy.run_module(\"dexter_mcp\", run_name=\"__main__\""));
    }

    /// The launcher reaches `-c` with its indentation, and Python compiles it where this machine has Python.
    #[test]
    fn the_mcp_launcher_is_python_as_written() {
        assert!(LAUNCHER.contains("\n        def _hiding(self, hidden_app_pid=None):\n            _init(self, "));
        let checked = std::process::Command::new("python3")
            .args(["-c", "import sys; compile(sys.argv[1], '<launcher>', 'exec')", LAUNCHER])
            .output();
        match checked {
            Ok(output) => assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("no python3 here, the launcher is not compiled: {error}"),
        }
    }

    /// Every name of Dexter's that the launcher takes hold of, in the sources of the pin.
    const NAMES: &str = r#"
import ast, pathlib, sys

src = pathlib.Path(sys.argv[1]) / "src"
trees = {path: ast.parse(path.read_text()) for part in ("adapters", "client", "interfaces", "mcp")
         for path in (src / part).rglob("*.py")}

def found(kind, name):
    nodes = [node for tree in trees.values() for node in ast.walk(tree) if isinstance(node, kind) and node.name == name]
    assert len(nodes) == 1, f"{len(nodes)} of {name}"
    return nodes[0]

def arguments(function):
    return [arg.arg for arg in function.args.posonlyargs + function.args.args]

def methods(name):
    return {node.name: arguments(node) for node in found(ast.ClassDef, name).body if isinstance(node, ast.FunctionDef)}

for adapter in ("MacAdapter", "WindowsAdapter", "X11Adapter", "WaylandAdapter"):
    assert methods(adapter)["desktop"] == ["self"], adapter
assert methods("MacAdapter")["__init__"] == ["self", "hidden_app_pid"]
assert arguments(found(ast.FunctionDef, "make_adapter")) == ["kind", "importer", "tokens"]
assert "X11 = 'x11'" in ast.unparse(found(ast.ClassDef, "SessionKind"))
calls = [node.func.id for node in ast.walk(found(ast.FunctionDef, "select_system"))
         if isinstance(node, ast.Call) and isinstance(node.func, ast.Name)]
assert "make_adapter" in calls, "select_system does not build the adapter by its name"
assert methods("Desktop") == {
    "display_rects": ["self"], "list_windows": ["self"], "position": ["self"], "release_all": ["self"],
    "apply": ["self", "command"], "move": ["self", "to", "stopped"], "require_keys": ["self", "keys"],
    "click": ["self", "at", "button", "count", "stopped"], "drag": ["self", "start", "end", "stopped"],
    "type_text": ["self", "text", "stopped"], "press_keys": ["self", "keys", "stopped"],
}, methods("Desktop")
command = found(ast.ClassDef, "MouseCommand")
assert "dataclass" in ast.unparse(command.decorator_list[0])
assert [field.target.id for field in command.body] == ["position", "left_down", "right_down", "scroll_ticks"]
assert "self.layout = layout" in ast.unparse(found(ast.ClassDef, "WindowsDesktop"))
assert methods("Layout")["to_physical"] == ["self", "point"]
main = [ast.unparse(node) for tree in trees.values() for node in ast.walk(tree)
        if isinstance(node, ast.FunctionDef) and node.name == "main_display"]
assert any("self.desktop.display_rects()" in body for body in main), "the main screen is not asked of the desktop"
for desktop in ("X11Desktop", "WaylandDesktop"):
    assert ".layout" not in ast.unparse(found(ast.ClassDef, desktop)), desktop
strings = [node.value for tree in trees.values() for node in ast.walk(tree)
           if isinstance(node, ast.Constant) and isinstance(node.value, str)]
for words in sys.argv[2:]:
    assert any(words in string for string in strings), f"Dexter does not say: {words}"
"#;

    /// Run after a new pin with the folder of its unpacked sources: `DEXTER_SRC=… cargo test -p duowave-pc --features pc
    /// --lib the_launcher_fits -- --ignored`.
    #[test]
    #[ignore = "reads Dexter's sources, their folder in DEXTER_SRC"]
    fn the_launcher_fits_the_pinned_dexter() {
        let sources = std::env::var("DEXTER_SRC").expect("DEXTER_SRC is the folder of Dexter's sources");
        let checked = std::process::Command::new("python3")
            .args(["-I", "-c", NAMES, &sources, NOT_HIDDEN, TOOK_CONTROL, MOUSE_ENDED, SESSION_ENDED])
            .output()
            .expect("python3");
        assert!(checked.status.success(), "{}", String::from_utf8_lossy(&checked.stderr));
    }

    /// The app's answers at the door, by the test's word, and what was asked.
    #[cfg(target_os = "linux")]
    #[derive(Default)]
    struct TestApp {
        asked: Mutex<Vec<crate::touch::door::Asked>>,
        holds: AtomicBool,
        /// Thinks longer than the launcher waits.
        slow: AtomicBool,
        keys_done: std::sync::atomic::AtomicUsize,
    }

    #[cfg(target_os = "linux")]
    impl crate::touch::port::TouchPort for TestApp {
        fn screen_recording(&self) -> bool {
            true
        }
        fn ask_screen_recording(&self) {}
        fn acting(&self, _acting: Option<crate::touch::port::Acting>) {}
        fn watch_key(&self, _key: Option<&str>) {}
        fn key_problem(&self) -> Option<&'static str> {
            None
        }
        fn press(&self, press: &crate::touch::door::Asked) -> Result<(), String> {
            self.asked.lock().unwrap().push(press.clone());
            if self.slow.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(800));
            }
            if self.holds.load(Ordering::SeqCst) {
                return Err("the test holds this press".into());
            }
            Ok(())
        }
        fn pressed(&self) {
            self.keys_done.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// The door with Dexter's real client on a Linux desktop: `scripts/dev/touch-linux/run.sh dexter`. `TOUCH_DIR` is a
    /// folder with the client installed (`env-mcp-…`), `TOUCH_SERVER` a stand-in for the model's server that answers every
    /// instruction with a press in the middle. The mouse moves for real, so on a desktop of its own.
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "moves the mouse of a Linux desktop: scripts/dev/touch-linux/run.sh dexter"]
    async fn dexters_client_presses_nothing_the_door_holds() {
        use crate::touch::door::Asked;
        let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
        let (dir, server) = (variable("TOUCH_DIR"), variable("TOUCH_SERVER"));
        crate::mcp::mcp_connection::set_programs(Arc::new(crate::mcp::programs::OnThisComputer));
        let app = Arc::new(TestApp::default());
        crate::touch::port::set_port(app.clone());
        let cancel = CancellationToken::new();
        let (session, first) = Session::start(Path::new(&dir), &server, &cancel).await.expect("a session");
        println!("{}", first.text);
        assert!(!first.failed, "{}", first.text);
        let (width, height) = first.jpeg.as_deref().and_then(jpeg_size).expect("a frame");
        let (x, y) = (width / 2, height / 2);
        // Plays a batch to its end: every act returns at its first news.
        let play = async |actions: Value, last: &str| -> String {
            let mut said = String::new();
            let mut input = json!({"actions": actions, "wait_s": 2});
            for _ in 0..20 {
                let frame = session.act(input.as_object().unwrap(), &cancel).await.expect("an answer");
                println!("{}\n", frame.text);
                said.push_str(&frame.text);
                if said.contains(last) {
                    break;
                }
                input = json!({"wait_s": 2});
            }
            said
        };
        let asked = || std::mem::take(&mut *app.asked.lock().unwrap());

        // A move and the wheel ask nothing; a click, the model's own press, a drag and keys ask once each.
        let batch = json!([
            {"id": "move", "tool": "move", "x": x - 50, "y": y},
            {"id": "click", "tool": "click", "x": x, "y": y},
            {"id": "wheel", "tool": "scroll", "x": x, "y": y, "notches": -1},
            {"id": "model", "tool": "pointer", "instruction": "Click the middle"},
            {"id": "drag", "tool": "drag", "x": x, "y": y, "to_x": x + 40, "to_y": y},
            {"id": "keys", "tool": "key", "keys": ["ctrl", "a"]}
        ]);
        play(batch, "pressed ctrl+a").await;
        let all = asked();
        assert!(
            matches!(&all[..], [
            Asked::Mouse { .. },
            Asked::Mouse { .. },
            Asked::Mouse { .. },
            Asked::Keys { keys }
        ] if *keys == ["ctrl", "a"]),
            "{all:?}"
        );
        assert_eq!(app.keys_done.load(Ordering::SeqCst), 1, "the keys went down and up");

        // Held: Dexter's report says why, and what stood after it is not played.
        app.holds.store(true, Ordering::SeqCst);
        let batch = json!([
            {"id": "held", "tool": "click", "x": x, "y": y},
            {"id": "after", "tool": "key", "keys": ["ctrl", "a"]}
        ]);
        let said = play(batch, "the test holds this press").await;
        assert!(said.contains("the test holds this press"), "{said}");
        assert!(matches!(&asked()[..], [Asked::Mouse { .. }]), "nothing after a held press is asked about");
        let dropped = session.drop_queue(&cancel).await.expect("a door has a queue to drop");
        println!("{}\n", dropped.text);

        // No answer in time is a no as well, and it is not taken for the next question's.
        app.holds.store(false, Ordering::SeqCst);
        app.slow.store(true, Ordering::SeqCst);
        let said = play(json!([{"id": "late", "tool": "click", "x": x, "y": y}]), "nothing was pressed").await;
        assert!(said.contains("DuoWave did not answer, so nothing was pressed"), "{said}");
        session.drop_queue(&cancel).await.expect("a door has a queue to drop");
        asked();

        // The session goes on, and the held presses do not come back.
        app.slow.store(false, Ordering::SeqCst);
        play(json!([{"id": "next", "tool": "key", "keys": ["esc"]}]), "pressed esc").await;
        let all = asked();
        assert!(matches!(&all[..], [Asked::Keys { keys }] if *keys == ["esc"]), "{all:?}");
        assert_eq!(app.keys_done.load(Ordering::SeqCst), 2);
        assert!(!session.plays());

        // DuoWave's own keys play each time. What still plays is known, and is let end before an act that plays alone; a
        // queue held at a step is emptied for it.
        for _ in 0..2 {
            let pasted = session.act(&keys_act(&["ctrl", "v"], ""), &cancel).await.expect("an answer");
            assert!(pasted.text.contains("pressed ctrl+v") && !session.plays(), "{}", pasted.text);
        }
        let at_once = async |actions: Value| {
            let input = json!({"actions": actions, "wait_s": 0});
            session.act(input.as_object().unwrap(), &cancel).await.expect("an answer");
            assert!(session.plays());
            let over = session.play_out(&cancel).await.expect("the screen after it");
            println!("{}\n", over.text);
            assert!(!session.plays() && over.jpeg.is_some());
            over.text
        };
        let said = at_once(json!([
            {"id": "pause", "tool": "wait", "seconds": 1},
            {"id": "last", "tool": "key", "keys": ["ctrl", "a"]}
        ]));
        let said = said.await;
        assert!(said.contains("waited 1 s") && said.contains("pressed ctrl+a"), "{said}");
        app.holds.store(true, Ordering::SeqCst);
        let said = at_once(json!([{"id": "held-again", "tool": "click", "x": x, "y": y}])).await;
        assert!(said.contains("the test holds this press") && said.contains("The queue was emptied"), "{said}");
        session.finish().await;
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
