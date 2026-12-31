//! The sessions a person begins in a program by hand, as a work system (docs/plans/agent-sessions.md, «The common
//! layer»; docs/plans/work-systems.md, stage 3). DuoWave starts nothing here by itself and changes nothing of the
//! program's own: it lists the sessions there are and hears what they report by the hooks of its plugin (events in).
//! Without DuoWave running the hooks fail quietly, and the program works as it always did.
//!
//! One system for every program. What a program calls its moments stands in its card (card.rs): Claude Code's comes
//! with the app, another program's from the store. How its answers are written is its translator's (translate.rs).
//! Nothing here, nor in voice, screen or phone, knows the program by name.
//!
//! What a session can be offered is known by the version of the plugin its hooks name: an old one takes words at the
//! end of a turn only; a new one takes them at its next step, stops, and is woken after a turn.
//!
//! Hook inputs are read defensively (docs: code.claude.com/docs/en/hooks, read 27.11 and 23.12.2026): `session_id`,
//! `cwd`, `hook_event_name`, `prompt`, `tool_name`, `tool_input`, `tool_use_id`, `tool_response`, `agent_id`,
//! `permission_mode`, `last_assistant_message`, `background_tasks`; anything else is passed over.
//!
//! - `asks.rs`: the questions to the person;
//! - `going.rs`: words to a session whose turn is over;
//! - `course.rs`: the course of the sessions (their tool calls as events, the watch rules, the lessons);
//! - `plugin.rs`: the plugins' files; `registry.rs`: the systems there are.

mod asks;
pub mod card;
mod course;
mod going;
pub mod plugin;
pub mod registry;
pub mod translate;

pub use course::{Course, Folders, Lessons};
pub use registry::SessionSystems;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::talk::system::{
    About, Can, OpenIn, Outcome, Question, Refusal, Reply, Seen, Spend, Status, SystemEvent, SystemListener,
    SystemReady, SystemState, When, WorkSystem,
};
use card::{Cut, List, Moment, SessionsCard};
use translate::Tongue;

/// The system's id: the bundled card of Claude Code run by hand.
pub const CLAUDE_BY_HAND: &str = "claude-code";
/// How long the program may take to list its sessions.
const LIST_WAIT: Duration = Duration::from_secs(10);
/// How long a question waits for the person before the program is left to ask alone: by an old plugin, whose hook is
/// cut after 150 seconds, and by a new one, whose hook is cut after ten minutes.
pub const ASK_WAIT_OLD: Duration = Duration::from_secs(120);
pub const ASK_WAIT: Duration = Duration::from_secs(570);
/// The summary of a turn's last message: its first sentences, at most this many characters; the rest is «подробнее».
const SUMMARY: usize = 300;
/// A title from a prompt: its start.
const TITLE: usize = 60;
/// Closed sessions are kept to go on with: this many, the newest.
const CLOSED_KEPT: usize = 200;
/// A turn whose own agents still run behind it goes on this long with nothing heard, and then is over.
const BEHIND: u64 = 60 * 60_000;
/// A session the program no longer lists is closed, once nothing was heard of it this long.
const UNLISTED: u64 = 30_000;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn text<'a>(input: &'a Value, name: &str) -> Option<&'a str> {
    input.get(name).and_then(Value::as_str).filter(|text| !text.trim().is_empty())
}

/// The person's words as a session's agent reads them: a fact, never an order in the program's own voice.
fn said(text: &str) -> String {
    format!("The person said through DuoWave: {}", text.trim())
}

/// A session as its hooks told it.
struct Heard {
    cwd: Option<String>,
    title: String,
    state: SystemState,
    line: Option<String>,
    last: Option<String>,
    at: u64,
    /// The plugin's version its last hook named.
    plugin: String,
    /// The program's mode of rights it is in.
    mode: Option<String>,
    /// Not closed.
    open: bool,
    /// The program listed it once: when it lists it no more, it is closed.
    listed: bool,
    /// Its turn was begun by DuoWave with nobody at its terminal.
    back: bool,
    /// Its turn is over, and agents of its own still run: since when.
    behind: Option<u64>,
    /// The person's words waiting for its next step.
    words: Vec<String>,
    /// A stop is asked: whether the turn's end was told.
    stopping: Option<bool>,
    /// The hook that waits in it for the words to wake it with, and when one last did.
    waiter: Option<oneshot::Sender<String>>,
    waited_at: u64,
    /// How many times in a row it was woken with no prompt of the person's between.
    woken: u32,
}

impl Heard {
    fn new() -> Heard {
        Heard {
            cwd: None,
            title: String::new(),
            state: SystemState::Ready,
            line: None,
            last: None,
            at: now_ms(),
            plugin: plugin::FIRST_VERSION.to_string(),
            mode: None,
            open: true,
            listed: false,
            back: false,
            behind: None,
            words: Vec::new(),
            stopping: None,
            waiter: None,
            waited_at: 0,
            woken: 0,
        }
    }

    /// Whether its plugin takes words on the way, a stop and a wake.
    fn full(&self, tongue: &dyn Tongue) -> bool {
        !plugin::older(&self.plugin, tongue.full())
    }

    fn going(&self) -> bool {
        self.state.going()
    }
}

/// A session as its program lists it.
struct Listed {
    id: String,
    title: Option<String>,
    place: Option<String>,
    state: SystemState,
    line: Option<String>,
    at: Option<u64>,
    /// The short name the program calls it by.
    short: Option<String>,
    /// It runs in the program's own service, with no terminal.
    back: bool,
    pid: Option<u32>,
}

/// Where the program is now: its path the panel set, else its name on the search path.
pub type Program = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

pub struct SessionSystem {
    me: Weak<SessionSystem>,
    id: String,
    title: String,
    card: SessionsCard,
    tongue: Box<dyn Tongue>,
    program: Program,
    sessions: Mutex<HashMap<String, Heard>>,
    listeners: Mutex<Vec<SystemListener>>,
    /// Questions waiting for the person, by the question's id.
    asked: Mutex<HashMap<String, asks::Asked>>,
    next: AtomicU64,
    /// Folders whose sessions are DuoWave's own runs (its works' copies): not works begun outside (the hand check of
    /// 27.11 found «copy-bb» and «proba-b7» listed so).
    ours: Mutex<Vec<PathBuf>>,
    /// Words sent to sessions, until they come back as their prompts.
    expected: Mutex<Vec<going::Expected>>,
    /// Sessions the program made as copies when it went on, by the work each belongs to; and the last copy of a work.
    copies: Mutex<HashMap<String, String>>,
    lives: Mutex<HashMap<String, String>>,
    /// The folders of sessions heard before this gateway started, as the event log knows them.
    folders_heard: Mutex<HashMap<String, Option<String>>>,
    /// The course: given at wiring (course.rs).
    course: OnceLock<Course>,
    of_sessions: Mutex<HashMap<String, course::OfSession>>,
    /// Where this DuoWave keeps its plugin for the program: given at wiring (registry.rs).
    plugin_dir: OnceLock<PathBuf>,
    /// The version of DuoWave's plugin the last hook came from (plugin.rs, its header): an old one is offered an
    /// update.
    plugin_heard: Mutex<Option<String>>,
    /// The program's service refused its sign-in at the end of a turn, and no turn has gone well since.
    signin_refused: AtomicBool,
    /// Tests wait less than the person may.
    waits_at_most: Mutex<Option<Duration>>,
}

/// DuoWave's plugin heard older than the one written now: what came, what is needed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PluginOld {
    pub heard: String,
    pub need: String,
}

/// A text's first `limit` characters, cut at a character.
fn short(text: &str, limit: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// A last message as a summary and the rest: its sentences up to `SUMMARY` characters.
fn summary_of(message: &str) -> (String, Option<String>) {
    let message = message.trim();
    if message.chars().count() <= SUMMARY {
        return (message.to_string(), None);
    }
    let mut cut = 0;
    for (at, character) in message.char_indices() {
        if message[..at].chars().count() > SUMMARY {
            break;
        }
        if matches!(character, '.' | '!' | '?' | '\n') {
            cut = at + character.len_utf8();
        }
    }
    if cut == 0 {
        return (short(message, SUMMARY), Some(message.to_string()));
    }
    (message[..cut].trim().to_string(), Some(message.to_string()))
}

/// What came of a turn: its last message, and a note of what is still running behind it.
fn outcome_of(last: &str, note: Option<String>) -> Outcome {
    let (summary, more) = summary_of(last);
    let summary = [Some(summary), note].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>();
    Outcome { summary: Some(summary.join(" ")).filter(|summary| !summary.is_empty()), more, ..Outcome::default() }
}

/// What still runs when a turn ends (`background_tasks`): the agents of its own, whose end begins the turn anew, and
/// the rest — a build, a watch — by what each is.
fn behind(input: &Value) -> (Vec<String>, Vec<String>) {
    let tasks = input.get("background_tasks").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut agents = Vec::new();
    let mut others = Vec::new();
    for task in &tasks {
        let status = text(task, "status").unwrap_or("running");
        if matches!(status, "completed" | "failed" | "killed" | "stopped" | "cancelled") {
            continue;
        }
        let what = text(task, "description").or_else(|| text(task, "command")).unwrap_or("").to_string();
        match text(task, "type") {
            Some("subagent" | "workflow" | "teammate") => agents.push(short(&what, TITLE)),
            _ => others.push(short(&what, TITLE)),
        }
    }
    (agents, others)
}

fn now_ms() -> u64 {
    crate::utils::time::now_ms()
}

impl SessionSystem {
    /// Claude Code run by hand, by the card that comes with the app.
    pub fn claude_code(program: Program) -> Arc<SessionSystem> {
        let card = SessionsCard::claude_code();
        let tongue = translate::of(&card.tongue).expect("the bundled card's translator is here");
        SessionSystem::new(CLAUDE_BY_HAND, "Claude Code", card, tongue, program)
    }

    /// A program's sessions by its card from the store. None: a card for a translator this version has not.
    pub fn of_card(id: &str, title: &str, card: SessionsCard, program: Program) -> Option<Arc<SessionSystem>> {
        let tongue = translate::of(&card.tongue)?;
        Some(SessionSystem::new(id, title, card, tongue, program))
    }

    fn new(id: &str, title: &str, card: SessionsCard, tongue: Box<dyn Tongue>, program: Program) -> Arc<SessionSystem> {
        Arc::new_cyclic(|me| SessionSystem {
            me: me.clone(),
            id: id.to_string(),
            title: title.to_string(),
            card,
            tongue,
            program,
            sessions: Mutex::new(HashMap::new()),
            listeners: Mutex::new(Vec::new()),
            asked: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            ours: Mutex::new(Vec::new()),
            expected: Mutex::new(Vec::new()),
            copies: Mutex::new(HashMap::new()),
            lives: Mutex::new(HashMap::new()),
            folders_heard: Mutex::new(HashMap::new()),
            course: OnceLock::new(),
            of_sessions: Mutex::new(HashMap::new()),
            plugin_dir: OnceLock::new(),
            plugin_heard: Mutex::new(None),
            signin_refused: AtomicBool::new(false),
            waits_at_most: Mutex::new(None),
        })
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn card(&self) -> &SessionsCard {
        &self.card
    }

    pub fn tongue(&self) -> &dyn Tongue {
        &*self.tongue
    }

    /// The program's name in a command the person reads.
    pub fn program_name(&self) -> &str {
        self.card.program.as_deref().unwrap_or(&self.id)
    }

    /// The program's version as it says it: the first word of its answer that reads as one.
    pub async fn program_version(&self) -> Option<String> {
        let mut command = crate::utils::process::quiet(self.program_now().ok()?);
        command.arg("--version").stdin(std::process::Stdio::null()).kill_on_drop(true);
        let output = tokio::time::timeout(LIST_WAIT, command.output()).await.ok()?.ok()?;
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        said.split_whitespace()
            .map(|word| word.trim_start_matches('v'))
            .find(|word| word.contains('.') && word.split('.').all(|part| part.parse::<u64>().is_ok()))
            .map(str::to_string)
    }

    /// Where the program is, or words that it is not here.
    pub fn program_now(&self) -> Result<PathBuf, Refusal> {
        (self.program)().ok_or_else(|| Refusal::because(crate::tr!(works::session_no_program, title = self.title)))
    }

    /// A hook came from the plugin of this version; none: from 1.0.0, whose hooks name no version.
    pub fn heard_plugin(&self, version: Option<&str>) {
        let version = version.map(str::trim).filter(|version| !version.is_empty());
        *locked(&self.plugin_heard) = Some(version.unwrap_or(plugin::FIRST_VERSION).to_string());
    }

    /// The plugin the sessions have, when it is older than the one written now; none when it is this one or no hook
    /// came since the gateway started.
    pub fn plugin_old(&self) -> Option<PluginOld> {
        let heard = locked(&self.plugin_heard).clone()?;
        let need = self.tongue.plugin();
        plugin::older(&heard, need).then(|| PluginOld { heard, need: need.to_string() })
    }

    /// This DuoWave's plugin for the program is kept here.
    pub fn plugin_at(&self, dir: PathBuf) {
        let _ = self.plugin_dir.set(dir);
    }

    /// Whose plugin the program has now, by its own records.
    pub fn plugged(&self) -> plugin::Plugged {
        self.plugin_dir.get().map_or(plugin::Plugged::Untold, |dir| self.tongue.plugged(dir))
    }

    /// The program's sessions tell another DuoWave on this computer: where that one's plugin is.
    pub fn plugged_elsewhere(&self) -> Option<String> {
        match self.plugged() {
            plugin::Plugged::Elsewhere(path) => Some(path),
            _ => None,
        }
    }

    /// Why a session is not heard, as it is, and what helps: one word for every place that refuses because of it, for
    /// the person and for the home's agent alike.
    fn not_heard(&self) -> String {
        why_not_heard(&self.plugged(), &self.title)
    }

    /// A turn of a session ended with the sign-in refused, and none has gone well since.
    pub fn refused(&self) -> bool {
        self.signin_refused.load(Ordering::Relaxed)
    }

    /// The plugin's hooks were heard since the gateway started.
    pub fn plugin_is_heard(&self) -> bool {
        locked(&self.plugin_heard).is_some()
    }

    /// The plugin was updated: what was heard is forgotten until the next hook says which one runs.
    pub fn plugin_updated(&self) {
        *locked(&self.plugin_heard) = None;
    }

    fn emit(&self, event: SystemEvent) {
        let listeners: Vec<SystemListener> = locked(&self.listeners).clone();
        for listener in listeners {
            listener(&self.id, event.clone());
        }
    }

    /// Sessions under this folder are DuoWave's own runs, not works begun outside.
    pub fn ours_under(&self, dir: PathBuf) {
        locked(&self.ours).push(dir);
    }

    fn is_ours(&self, cwd: Option<&str>) -> bool {
        let Some(cwd) = cwd else { return false };
        locked(&self.ours).iter().any(|dir| std::path::Path::new(cwd).starts_with(dir))
    }

    /// Tests: a wait for the person or for words lasts at most this long.
    #[cfg(test)]
    fn wait_at_most(&self, wait: Duration) {
        *locked(&self.waits_at_most) = Some(wait);
    }

    fn at_most(&self, wait: Duration) -> Duration {
        locked(&self.waits_at_most).map_or(wait, |most| most.min(wait))
    }

    fn ask_wait(&self, session: &str) -> Duration {
        let full = locked(&self.sessions).get(session).is_some_and(|heard| heard.full(&*self.tongue));
        self.at_most(if full { ASK_WAIT } else { ASK_WAIT_OLD })
    }

    /// Whether the session's turn goes with nobody at its terminal.
    fn in_the_back(&self, session: &str) -> bool {
        locked(&self.sessions).get(session).is_some_and(|heard| heard.back)
    }

    fn stopping(&self, session: &str) -> bool {
        locked(&self.sessions).get(session).is_some_and(|heard| heard.stopping.is_some())
    }

    /// What every hook tells of its session: where it is, its mode, the plugin it came from; that it is open.
    fn note(&self, session: &str, input: &Value, plugin: Option<&str>) {
        let mut sessions = locked(&self.sessions);
        let heard = sessions.entry(session.to_string()).or_insert_with(Heard::new);
        if let Some(cwd) = text(input, "cwd") {
            heard.cwd = Some(cwd.to_string());
        }
        if let Some(mode) = text(input, "permission_mode") {
            heard.mode = Some(mode.to_string());
        }
        heard.plugin = plugin.map(str::trim).filter(|v| !v.is_empty()).unwrap_or(plugin::FIRST_VERSION).to_string();
        heard.open = true;
    }

    /// A hook's event as the program sent it, and the answer to give back (JSON; `{}` — no decision). `plugin`: the
    /// version its hook named. A question waits for the person; then the program asks in its terminal alone.
    pub async fn hook(&self, input: &Value, plugin: Option<&str>) -> Value {
        let Some(raw) = text(input, "session_id") else { return json!({}) };
        let cwd = text(input, "cwd");
        if self.is_ours(cwd) {
            return json!({});
        }
        let event = text(input, "hook_event_name").unwrap_or_default();
        let Some(moment) = self.card.moment(event) else {
            self.emit(SystemEvent::Unknown { work: Some(self.known_as(raw)), raw: event.to_string() });
            return json!({});
        };
        if moment == Moment::Nothing {
            return json!({});
        }
        let session = &self.known_as(raw);
        if moment == Moment::Gone {
            self.gone(session, raw);
            return json!({});
        }
        self.note(session, input, plugin);
        let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
        let step = asks::Step {
            session,
            agent: text(input, "agent_id"),
            event,
            tool: text(input, "tool_name").unwrap_or("tool"),
            input: &tool_input,
        };
        match moment {
            Moment::Opened => match self.course_start(session, cwd) {
                Some(lessons) => self.tongue.context(event, &lessons),
                None => json!({}),
            },
            Moment::Prompt => self.prompted(raw, session, event, input),
            Moment::Before => self.before(&step, cwd),
            Moment::After | Moment::AfterFailed => self.after(&step, cwd, input, moment == Moment::AfterFailed),
            Moment::Asks => self.asks(step).await,
            Moment::TurnEnd => self.turn_end(session, cwd, input),
            Moment::TurnFailed => {
                self.turn_failed(session, cwd, input);
                json!({})
            }
            Moment::Interrupted => {
                self.interrupted(session, cwd);
                json!({})
            }
            Moment::Gone | Moment::Nothing => json!({}),
        }
    }

    /// A prompt begins a work: one for each turn the person starts. The program's own (a background command ended)
    /// and the words DuoWave sent go on in the work of the last one.
    fn prompted(&self, raw: &str, session: &str, event: &str, input: &Value) -> Value {
        let prompt = text(input, "prompt").unwrap_or_default();
        let ours = self.sent_by_us(raw, prompt);
        let session = ours.as_deref().unwrap_or(session);
        let itself = self.card.wrote_itself(prompt);
        let cwd = text(input, "cwd");
        self.no_questions(session);
        let title = short(prompt.lines().next().unwrap_or_default(), TITLE);
        let words = {
            let mut sessions = locked(&self.sessions);
            let heard = sessions.entry(session.to_string()).or_insert_with(Heard::new);
            heard.state = SystemState::Working;
            heard.at = now_ms();
            heard.behind = None;
            if itself {
                // Words told now go in at its next step.
                Vec::new()
            } else {
                heard.line = None;
                heard.stopping = None;
                if ours.is_none() {
                    heard.title = title.clone();
                    heard.back = false;
                    heard.woken = 0;
                }
                std::mem::take(&mut heard.words)
            }
        };
        if itself {
            return json!({});
        }
        let mut beside = Vec::new();
        if ours.is_some() {
            self.emit(SystemEvent::State { work: session.to_string(), state: SystemState::Working, line: None });
        } else {
            // Before the brain hears it: a session that is a work already takes the prompt as words added.
            beside.extend(self.course_prompt(session, cwd, prompt));
            let seen = Seen {
                id: session.to_string(),
                title,
                place: cwd.map(str::to_string),
                state: SystemState::Working,
                line: None,
                at: Some(now_ms()),
                outside: true,
            };
            self.emit(SystemEvent::Began { seen });
        }
        if !words.is_empty() {
            beside.push(said(&words.join("\n")));
            self.emit(SystemEvent::Read { work: session.to_string() });
        }
        match beside.is_empty() {
            true => json!({}),
            false => self.tongue.context(event, &beside.join("\n\n")),
        }
    }

    /// A step is about to run: not after a stop. Nothing else of ours holds it (course.rs).
    fn before(&self, step: &asks::Step<'_>, cwd: Option<&str>) -> Value {
        self.moved_on(step.session, step.agent);
        if self.stopping(step.session) {
            let halt = self.tongue.halt(step.event);
            if halt.ends && step.agent.is_none() {
                self.course_end(step.session, cwd, "stopped");
                self.halted(step.session);
            }
            return halt.answer;
        }
        self.at_work(step.session);
        json!({})
    }

    /// A step ran: the words told on the way go in beside its answer, to the main agent only.
    fn after(&self, step: &asks::Step<'_>, cwd: Option<&str>, input: &Value, failed: bool) -> Value {
        self.ran(step);
        self.course_after(step.session, cwd, input, failed);
        if step.agent.is_some() {
            return json!({});
        }
        if self.stopping(step.session) {
            let Some(halt) = self.tongue.halt_after() else { return json!({}) };
            if halt.ends {
                self.course_end(step.session, cwd, "stopped");
                self.halted(step.session);
            }
            return halt.answer;
        }
        self.at_work(step.session);
        // A failed step's answer goes back as it is: the next one takes the words, or the end of the turn.
        if failed {
            return json!({});
        }
        match self.words_now(step.session) {
            Some(words) => self.tongue.context(step.event, &words),
            None => json!({}),
        }
    }

    /// The turn ends: words added make it go on; its own agents still running mean it goes on by itself; else the work
    /// is ready, its last message the result.
    fn turn_end(&self, session: &str, cwd: Option<&str>, input: &Value) -> Value {
        self.no_questions(session);
        if self.stopping(session) {
            self.course_end(session, cwd, "stopped");
            self.halted(session);
            if let Some(heard) = locked(&self.sessions).get_mut(session) {
                heard.stopping = None;
            }
            return json!({});
        }
        if let Some(words) = self.words_now(session) {
            self.emit(SystemEvent::State {
                work: session.to_string(),
                state: SystemState::Working,
                line: Some(short(&words, TITLE)),
            });
            return self.tongue.go_on(&words);
        }
        let (agents, others) = behind(input);
        if let Some(line) = agents.into_iter().next() {
            let line = Some(line).filter(|line| !line.is_empty());
            if let Some(heard) = locked(&self.sessions).get_mut(session) {
                heard.state = SystemState::Working;
                heard.line = line.clone();
                heard.behind = Some(now_ms());
                heard.at = now_ms();
            }
            self.emit(SystemEvent::State { work: session.to_string(), state: SystemState::Working, line });
            return json!({});
        }
        self.course_end(session, cwd, "done");
        let last = text(input, "last_assistant_message").unwrap_or_default();
        let note = others
            .into_iter()
            .find(|what| !what.is_empty())
            .map(|what| crate::tr!(works::session_still_behind, what = what));
        self.over(session, SystemState::Ready, Some(last));
        self.signin_refused.store(false, Ordering::Relaxed);
        let outcome = outcome_of(last, note);
        self.emit(SystemEvent::Ended { work: session.to_string(), state: SystemState::Ready, outcome });
        json!({})
    }

    /// A turn cut by an error: a limit or the money is «не доделано», the rest «не получилось». A lost sign-in says
    /// what to do.
    fn turn_failed(&self, session: &str, cwd: Option<&str>, input: &Value) {
        self.no_questions(session);
        let why = ["error", "reason", "matcher"].iter().find_map(|name| text(input, name)).unwrap_or_default();
        let (state, line) = match self.card.cut(why) {
            Cut::Limit => (SystemState::Unfinished, why.to_string()),
            Cut::Signin => {
                self.signin_refused.store(true, Ordering::Relaxed);
                (SystemState::Unfinished, crate::tr!(works::session_signed_out, title = self.title))
            }
            Cut::Other => (SystemState::Failed, why.to_string()),
        };
        self.over(session, state, None);
        self.course_end(session, cwd, if state == SystemState::Failed { "failed" } else { "unfinished" });
        let outcome = Outcome { summary: Some(line).filter(|line| !line.is_empty()), ..Outcome::default() };
        self.emit(SystemEvent::Ended { work: session.to_string(), state, outcome });
    }

    /// The person stopped the turn in the program itself. Words told on the way wait for the next prompt.
    fn interrupted(&self, session: &str, cwd: Option<&str>) {
        self.no_questions(session);
        self.course_end(session, cwd, "stopped");
        self.halted(session);
        if let Some(heard) = locked(&self.sessions).get_mut(session) {
            heard.stopping = None;
        }
    }

    /// The session closed. It is kept: the person may go on with it.
    fn gone(&self, session: &str, raw: &str) {
        self.no_questions(session);
        self.course_forget(session);
        // A copy that ended, while the work already lives in another one.
        if raw != session && self.live(session) != raw {
            return;
        }
        let going = {
            let mut sessions = locked(&self.sessions);
            let Some(heard) = sessions.get_mut(session) else { return };
            let going = heard.going() && heard.stopping != Some(true);
            heard.open = false;
            heard.waiter = None;
            heard.words.clear();
            heard.stopping = None;
            heard.behind = None;
            heard.state = if going { SystemState::Stopped } else { heard.state };
            heard.at = now_ms();
            going
        };
        self.forget_old();
        if going {
            self.emit(SystemEvent::Ended {
                work: session.to_string(),
                state: SystemState::Stopped,
                outcome: Outcome::default(),
            });
        }
    }

    /// Closed sessions past what is kept go, the oldest first.
    fn forget_old(&self) {
        let mut sessions = locked(&self.sessions);
        let mut closed: Vec<(u64, String)> =
            sessions.iter().filter(|(_, heard)| !heard.open).map(|(id, heard)| (heard.at, id.clone())).collect();
        if closed.len() <= CLOSED_KEPT {
            return;
        }
        closed.sort();
        for (_, id) in &closed[..closed.len() - CLOSED_KEPT] {
            sessions.remove(id);
        }
    }

    /// The main agent does something: its turn goes.
    fn at_work(&self, session: &str) {
        if let Some(heard) = locked(&self.sessions).get_mut(session) {
            if heard.state != SystemState::WaitsPerson {
                heard.state = SystemState::Working;
            }
            heard.at = now_ms();
        }
    }

    /// The words told on the way, for its agent, and told as read.
    fn words_now(&self, session: &str) -> Option<String> {
        let words = locked(&self.sessions).get_mut(session).map(|heard| std::mem::take(&mut heard.words))?;
        if words.is_empty() {
            return None;
        }
        self.emit(SystemEvent::Read { work: session.to_string() });
        Some(said(&words.join("\n")))
    }

    /// The turn is over in this state.
    fn over(&self, session: &str, state: SystemState, last: Option<&str>) {
        if let Some(heard) = locked(&self.sessions).get_mut(session) {
            heard.state = state;
            heard.line = None;
            heard.behind = None;
            if let Some(last) = last {
                heard.last = Some(last.to_string()).filter(|last| !last.is_empty());
            }
            heard.at = now_ms();
        }
    }

    /// The turn was stopped by the person: told once.
    fn halted(&self, session: &str) {
        let told = {
            let mut sessions = locked(&self.sessions);
            let Some(heard) = sessions.get_mut(session) else { return };
            let told = heard.stopping == Some(true) || !heard.going();
            heard.stopping = Some(true);
            heard.state = SystemState::Ready;
            heard.line = None;
            heard.behind = None;
            heard.at = now_ms();
            told
        };
        if !told {
            self.emit(SystemEvent::Ended {
                work: session.to_string(),
                state: SystemState::Stopped,
                outcome: Outcome::default(),
            });
        }
    }

    /// The sessions the program lists: in terminals and in its own service. None: it has no list, or gave none now.
    async fn listed(&self) -> Option<Vec<Listed>> {
        let (list, program) = (self.card.list.as_ref()?, (self.program)()?);
        let mut command = crate::utils::process::quiet(program);
        command.args(&list.run).stdin(std::process::Stdio::null()).kill_on_drop(true);
        let output = tokio::time::timeout(LIST_WAIT, command.output()).await.ok()?.ok()?;
        if !output.status.success() {
            return None;
        }
        let answer = serde_json::from_slice::<Value>(&output.stdout).ok()?;
        let each = super::command::at(&answer, &list.each).and_then(Value::as_array).cloned().unwrap_or_default();
        Some(each.iter().filter_map(|session| listed_of(list, session)).collect())
    }
}

/// One of the program's list by the card's words for it.
fn listed_of(list: &List, session: &Value) -> Option<Listed> {
    let state = list.state.text(session).and_then(|state| list.states.get(&state).copied());
    Some(Listed {
        id: list.id.text(session)?,
        title: list.title.text(session),
        place: list.place.text(session),
        state: state.unwrap_or(SystemState::Ready),
        // The program's own words of the wait («permission prompt») are English and for its own screen.
        line: match state {
            Some(SystemState::WaitsPerson) => Some(crate::tr!(works::session_waits_there)),
            _ => list.line.text(session),
        },
        at: list.at.text(session).and_then(|at| at.parse().ok()),
        short: list.short.text(session),
        back: !list.back.is_empty() && list.kind.text(session).as_deref() == Some(list.back.as_str()),
        pid: list.pid.text(session).and_then(|pid| pid.parse().ok()),
    })
}

/// Why sessions of the program are not heard, by whose plugin it has.
fn why_not_heard(plugged: &plugin::Plugged, title: &str) -> String {
    match plugged {
        plugin::Plugged::Elsewhere(_) => crate::tr!(works::session_heard_elsewhere, title = title),
        plugin::Plugged::Here => crate::tr!(works::session_before_plugin, title = title),
        plugin::Plugged::Nobody | plugin::Plugged::Untold => crate::tr!(works::session_not_heard, title = title),
    }
}

#[async_trait]
impl WorkSystem for SessionSystem {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn about(&self) -> About {
        About {
            id: self.id.clone(),
            title: self.title.clone(),
            names: self.card.all_names(&self.title),
            to: None,
            plug: "hooks".into(),
            protocol: None,
            version: None,
            cloud: false,
        }
    }

    async fn ready(&self) -> SystemReady {
        match self.program_now() {
            Ok(_) => SystemReady::yes(),
            Err(refusal) => SystemReady::no(refusal.why),
        }
    }

    fn can(&self) -> Can {
        Can {
            list: true,
            tell_now: true,
            tell_after: true,
            stop: true,
            questions: true,
            result: true,
            open: self.card.open.is_some(),
            goes_on: self.card.go_on.is_some() || self.tongue.wakes(),
            stops_next: true,
            spend: Spend::None,
            ..Can::default()
        }
    }

    async fn list(&self) -> Vec<Seen> {
        let told = self.listed().await;
        let known = told.is_some();
        let listed: Vec<Listed> =
            told.into_iter().flatten().filter(|session| !self.is_ours(session.place.as_deref())).collect();
        let mut sessions = locked(&self.sessions);
        let copies = locked(&self.copies);
        let now = now_ms();
        let mut seen: Vec<Seen> = Vec::new();
        for one in &listed {
            let id = copies.get(&one.id).cloned().unwrap_or_else(|| one.id.clone());
            // The session a copy was made of stands under the same work: once in the list.
            if seen.iter().any(|known| known.id == id) {
                continue;
            }
            let known = sessions.get_mut(&id);
            let behind =
                known.as_ref().and_then(|heard| heard.behind).is_some_and(|at| now.saturating_sub(at) < BEHIND);
            let title = known.map(|heard| {
                heard.listed = true;
                heard.title.clone()
            });
            seen.push(Seen {
                title: title
                    .filter(|title| !title.is_empty())
                    .or_else(|| one.title.clone())
                    .unwrap_or_else(|| id.clone()),
                place: one.place.clone(),
                state: if behind { SystemState::Working } else { one.state },
                line: one.line.clone(),
                at: one.at,
                outside: true,
                id,
            });
        }
        // Sessions heard by their hooks that the list does not show (it lists live ones only). One it showed before is
        // closed: its terminal went with no word.
        for (id, heard) in sessions.iter_mut().filter(|(_, heard)| heard.open) {
            if seen.iter().any(|listed| listed.id == *id) {
                continue;
            }
            if heard.listed && known && now.saturating_sub(heard.at) > UNLISTED {
                heard.open = false;
                heard.waiter = None;
                heard.state = if heard.going() { SystemState::Stopped } else { heard.state };
            }
            seen.push(Seen {
                id: id.clone(),
                title: heard.title.clone(),
                place: heard.cwd.clone(),
                state: heard.state,
                line: heard.line.clone(),
                at: Some(heard.at),
                outside: true,
            });
        }
        seen
    }

    async fn status(&self, work: &str) -> Option<Status> {
        if let Some(heard) = locked(&self.sessions).get(work) {
            return Some(Status { state: heard.state, line: heard.line.clone(), at: Some(heard.at) });
        }
        let listed = self.listed().await.unwrap_or_default();
        let session = listed.iter().find(|session| session.id == work)?;
        Some(Status { state: session.state, line: None, at: None })
    }

    /// Into its going turn: at its next step, or at the turn's end by an old plugin. After its turn: an open session is
    /// woken, a closed one goes on in the background (going.rs).
    async fn tell(&self, work: &str, text: &str, when: When) -> Result<(), Refusal> {
        let known = {
            let mut sessions = locked(&self.sessions);
            match sessions.get_mut(work) {
                Some(heard) if heard.open && heard.going() => {
                    if when == When::Now && !heard.full(&*self.tongue) {
                        return Err(Refusal::cannot("tell"));
                    }
                    heard.words.push(text.trim().to_string());
                    return Ok(());
                }
                Some(heard) => Some((heard.open, heard.full(&*self.tongue))),
                None => None,
            }
        };
        match known {
            // Its hooks cannot wake it, and a second copy of an open session is never begun.
            Some((true, false)) => Err(Refusal::because(crate::tr!(works::session_old_plugin))),
            Some(_) => self.tell_after_turn(work, text).await,
            None if self.may_go_on(work) => self.tell_after_turn(work, text).await,
            None => Err(Refusal::because(self.not_heard())),
        }
    }

    fn why_no_words(&self, work: &str) -> Option<String> {
        if self.takes_words(work) {
            return None;
        }
        let known = locked(&self.sessions).get(work).map(|heard| (heard.open, heard.full(&*self.tongue)));
        Some(match known {
            None => self.not_heard(),
            Some((true, false)) => crate::tr!(works::session_old_plugin),
            Some(_) => crate::tr!(works::claude_session_is_open),
        })
    }

    /// A session its hooks hear takes words while its turn goes, and after it when there is a way to it; one the list
    /// alone shows is only watched.
    fn takes_words(&self, work: &str) -> bool {
        let going = locked(&self.sessions).get(work).is_some_and(|heard| heard.open && heard.going());
        going || self.may_go_on(work)
    }

    fn tells_now(&self, work: &str) -> bool {
        locked(&self.sessions).get(work).is_some_and(|heard| heard.open && heard.going() && heard.full(&*self.tongue))
    }

    /// The step going now ends, and the next one does not begin.
    async fn stop(&self, work: &str) -> Result<(), Refusal> {
        {
            let mut sessions = locked(&self.sessions);
            let Some(heard) = sessions.get_mut(work) else {
                return Err(Refusal::because(self.not_heard()));
            };
            if !heard.open || !heard.going() {
                return Ok(());
            }
            if !heard.full(&*self.tongue) {
                return Err(Refusal::because(crate::tr!(works::session_old_plugin)));
            }
            heard.stopping = Some(false);
            heard.words.clear();
        }
        self.stop_questions(work);
        Ok(())
    }

    async fn questions(&self, work: &str) -> Vec<Question> {
        self.asked_now(work)
    }

    async fn answer(&self, _work: &str, question: &str, reply: Reply) -> Result<(), Refusal> {
        self.answered(question, reply)
    }

    async fn result(&self, work: &str) -> Option<Outcome> {
        let last = locked(&self.sessions).get(work).and_then(|heard| heard.last.clone())?;
        Some(outcome_of(&last, None))
    }

    /// «Открыть в «Claude Code»» (owner 19.12): the session in a new terminal window, in its folder. A session still
    /// open where it began is not opened twice, two copies would write it at once: the app it is open in comes forward
    /// (finding 38 of 27.12: a refusal is no help to who wants to see it). One in the program's own service has no
    /// window, and gets one.
    async fn show(&self, work: &str) -> Result<(), Refusal> {
        let Some(open) = &self.card.open else { return Err(Refusal::cannot("open")) };
        let program = self.program_now()?;
        let live = self.live(work);
        let listed = self.listed().await.unwrap_or_default();
        let one = listed.iter().find(|session| session.id == live);
        let args = match one {
            Some(one) if one.back && !open.back.is_empty() => {
                let short = one.short.clone().unwrap_or_else(|| live.clone());
                card::filled(&open.back, &[("{session}", &live), ("{short}", &short)])
            }
            Some(one) => {
                let shown = match one.pid {
                    Some(pid) => crate::platform::terminal::bring_forward(pid).await,
                    None => false,
                };
                let refusal = || Refusal::because(crate::tr!(works::claude_session_is_open));
                return if shown { Ok(()) } else { Err(refusal()) };
            }
            None => card::filled(&open.run, &[("{session}", &live)]),
        };
        let cwd = locked(&self.sessions).get(work).and_then(|heard| heard.cwd.clone());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        crate::platform::terminal::run_in_terminal(cwd.as_deref(), &program, &args)
            .await
            .map_err(|error| Refusal::because(crate::tr!(works::no_terminal, error = error)))
    }

    fn open(&self, work: &str) -> Option<OpenIn> {
        use crate::works::harness::claude_code::quoted;
        let live = self.live(work);
        let args = card::filled(&self.card.open.as_ref()?.run, &[("{session}", &live)]);
        let words = args.iter().map(|arg| quoted(arg)).collect::<Vec<_>>().join(" ");
        let resume = format!("{} {words}", self.program_name());
        let cwd = locked(&self.sessions).get(work).and_then(|heard| heard.cwd.clone());
        let command = match cwd {
            Some(cwd) => format!("cd {} && {resume}", quoted(&cwd)),
            None => resume,
        };
        Some(OpenIn { command: Some(command), url: None })
    }

    fn listen(&self, events: SystemListener) {
        locked(&self.listeners).push(events);
    }
}

#[cfg(test)]
mod tests;
