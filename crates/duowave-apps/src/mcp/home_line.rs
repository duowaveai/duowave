//! `/mcp/home` (docs/plans/own-agent.md, stage 1; docs/plans/work-systems.md, «Plugs», 4: the second entry of events
//! in): DuoWave's own MCP server for an agent or a work system on this computer. JSON-RPC over HTTP, one answer to one
//! message, as `/mcp/plugins`. Tools: `say`, `ask_yes_no`, `ask_choice`, `notify`, `desk_card`, `task_step`,
//! `show_card`, each by a grant of the caller's `vgw_` key (`agent.say`, `agent.ask`, `agent.notify`, `agent.desk`),
//! checked in the gateway on every call; a refusal comes back in words.
//!
//! The clock's tools (docs/plans/always-on.md, section 4): `follow_up`, `watch`, `timers`, `cancel_timer` by
//! `agent.timers`, for an agent that takes tasks (connected by its address): a timer that comes is its task
//! (talk/agent_events.rs). It sees and cancels only its own timers.
//!
//! A card a person pinned to a desk (docs/plans/widgets-apps.md, §9) is the agent's to update with `card_update`, by
//! `agent.desk`: only its own pinned cards, offered only while it has one; it never pins a card by itself.
//!
//! An agent's results come as cards (docs/plans/own-agent/result-cards.md): `show_card` takes what it found in a fixed
//! format (agent_cards.rs), its pictures and file are taken into the work's folder (agent_media.rs), and the card is
//! kept with the work. `ask_choice` is the work's question with options. The format is in the tools' descriptions,
//! so every agent's model sees it; `instructions` repeat it for an agent that reads them.
//!
//! An agent's own tasks and its questions are works of a system of its own (`agent-<key>`), so «Работы», «как там» and
//! a question by voice are the works' own: `desk_card` begins a work begun outside (quiet at its end, D1),
//! `task_step` is its step or its end, and `ask_yes_no` is the work's question, answered by the home's admin. While
//! «Не беспокоить» is on, nothing is said aloud: a question goes to the phone and waits for its answer in «Работы».
//!
//! An agent connected by its address (agent_link.rs, docs/plans/own-agent/first-version.md) gets DuoWave's tasks too:
//! its key's line stands behind a system of its own in the registry, and the works of those tasks are ids `dw-<id>` in
//! the same list. A `dw-` work is DuoWave's: the agent's `task_step` adds a step to it and never ends it, its
//! `desk_card` changes only its line, and an id the line does not know is no new work.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use futures::future::BoxFuture;
use serde_json::{json, Map, Value};
use tokio::sync::oneshot;

use crate::clock::tools::Asker;
use crate::clock::Clock;
use crate::core::identity::permissions::{
    title_of, AGENT_ASK, AGENT_DESK, AGENT_MEMORY, AGENT_NOTIFY, AGENT_SAY, AGENT_SERVERS, AGENT_TIMERS,
};
use crate::core::identity::Principal;
use crate::door::Urgency;
use crate::outbox::{sources, Channel, NewItem, Outbox, Why};
use crate::platform::http::{ApiError, Body, Caller, Provides, RouteState, Uses};
use crate::talk::system::{
    About, Can, Expects, Outcome, Question, Refusal, Reply, Seen, Status, SystemEvent, SystemListener, SystemReady,
    SystemState, WorkSystem,
};
use crate::talk::systems::Systems;
use crate::talk::TalkLayer;

use super::agent_cards::{self, Media, Source, REFUSALS_MAX};
use super::agent_servers::{Passed, Servers};

pub const PATH: &str = "/mcp/home";
/// How long a question waits for its answer when the agent does not say, and at most.
const ASK_WAIT: Duration = Duration::from_secs(60);
const ASK_MAX: Duration = Duration::from_secs(300);
/// How long a call to an outside server waits for the person's «Разрешить», as Hermes waits for its approvals.
const ALLOW_WAIT: Duration = Duration::from_secs(300);
/// The most of a line said or written.
const TEXT_MAX: usize = 500;
/// How long `say` and `notify` wait for the outbox: a busy device keeps the line longer, and the call answers sooner.
const SAY_WAIT: Duration = Duration::from_secs(20);
/// The options of `ask_choice`: how many, and the most of one.
const OPTIONS: std::ops::RangeInclusive<usize> = 2..=6;
const OPTION_MAX: usize = 60;

/// What the line says of itself at `initialize`, for an agent that reads it. Hermes never gives these words to its
/// model (checked 30.11 in 0.23.5): the tools' descriptions and the task line carry the same rules.
const INSTRUCTIONS: &str = "DuoWave is the voice hub of this home. Begin a final answer with its result in one or two \
short sentences: DuoWave says them aloud. When a task's result is things (films, goods, tickets, news), numbers, a \
trend or a file, show it with show_card for that task before the final answer. When the person must choose before \
you go on, ask with ask_choice and wait for the answer. Report steps with task_step.";

/// Says a line on a device (`*`: wherever a station is): whether it was said.
pub type Speak = Arc<dyn Fn(String, String) -> BoxFuture<'static, bool> + Send + Sync>;
/// A message to the owner's phone.
pub type Notify = Arc<dyn Fn(String) -> BoxFuture<'static, Result<(), String>> + Send + Sync>;
/// «Не беспокоить» is on: nothing is said aloud.
pub type Quiet = Arc<dyn Fn() -> bool + Send + Sync>;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The home line: the tools, and the system of each key that calls it.
pub struct HomeLine {
    systems: Arc<Systems>,
    speak: Speak,
    notify: Notify,
    quiet: Quiet,
    lines: Mutex<HashMap<String, Arc<AgentLine>>>,
    /// The talk the works live in: an agent's card is kept with its work.
    talk: OnceLock<Weak<TalkLayer>>,
    /// Takes a card's pictures and files into the work's folder. None: they are left out.
    media: OnceLock<Arc<dyn Media>>,
    /// The outside servers agents may use (agent_servers.rs). None: none are passed.
    servers: OnceLock<Arc<dyn Servers>>,
    /// The one clock (docs/plans/always-on.md, section 4): an agent's own timers and watches by `agent.timers`.
    clock: OnceLock<Weak<Clock>>,
    /// The outbox (docs/plans/always-on.md, section 5): `say`, `notify` and the questions' phone notes go through
    /// rules A. None: straight to the speaker and the phone, as before.
    outbox: OnceLock<Weak<Outbox>>,
    /// The home's memory (docs/plans/always-on.md, section 9): `recall`, `remember`, `forget` by `agent.memory`, with
    /// the key's own viewer, so other people's private records never reach the agent.
    memory: OnceLock<Weak<crate::memory::MemoryService>>,
    /// The database and the events of the cards pinned to desks (talk/pinned.rs): `card_update`. None: not offered.
    desk: OnceLock<(Arc<crate::storage::Db>, crate::core::events::EventBus)>,
}

/// A tool's grant.
fn grant_of(tool: &str) -> Option<&'static str> {
    match tool {
        "say" => Some(AGENT_SAY),
        "ask_yes_no" | "ask_choice" => Some(AGENT_ASK),
        "notify" => Some(AGENT_NOTIFY),
        // A card is a desk card's kin: the agents connected before get it without connecting again.
        "desk_card" | "task_step" | "show_card" | "card_update" => Some(AGENT_DESK),
        "follow_up" | "watch" | "every" | "timers" | "cancel_timer" => Some(AGENT_TIMERS),
        "recall" | "remember" | "forget" | "folder_lessons" | "propose_lesson" => Some(AGENT_MEMORY),
        _ => None,
    }
}

/// The clock's tools: a timer that comes wakes the agent with its task.
fn timed(tool: &str) -> bool {
    crate::clock::tools::NAMES.contains(&tool)
}

impl HomeLine {
    pub fn new(systems: Arc<Systems>, speak: Speak, notify: Notify, quiet: Quiet) -> Arc<HomeLine> {
        Arc::new(HomeLine {
            systems,
            speak,
            notify,
            quiet,
            lines: Mutex::new(HashMap::new()),
            talk: OnceLock::new(),
            media: OnceLock::new(),
            servers: OnceLock::new(),
            clock: OnceLock::new(),
            outbox: OnceLock::new(),
            memory: OnceLock::new(),
            desk: OnceLock::new(),
        })
    }

    /// The cards pinned to desks: an agent updates its own with `card_update`.
    pub fn set_desk(&self, db: &Arc<crate::storage::Db>, events: &crate::core::events::EventBus) {
        let _ = self.desk.set((db.clone(), events.clone()));
    }

    /// The cards this caller's agent has pinned (`agent-<key id>`, a work's `system`), the newest first, at most 8.
    fn pinned_of(&self, principal: &Principal) -> Vec<crate::talk::pinned::Pinned> {
        let Some((db, _)) = self.desk.get() else { return Vec::new() };
        crate::talk::pinned::of_agent(db, &crate::talk::pinned::agent_id(&principal.id), 8).unwrap_or_default()
    }

    /// The memory the agents' `recall`, `remember` and `forget` use.
    pub fn set_memory(&self, memory: &Arc<crate::memory::MemoryService>) {
        let _ = self.memory.set(Arc::downgrade(memory));
    }

    /// The memory's own tools (memory/tools.rs), as they are offered now: none while it is off, no `remember` while it
    /// is paused.
    fn memory_tools(&self) -> Vec<crate::dialog::connectors::ToolContribution> {
        use crate::dialog::connectors::Connector;
        let Some(memory) = self.memory.get().and_then(Weak::upgrade) else { return Vec::new() };
        crate::memory::tools::MemoryConnector::new(&memory).tools()
    }

    /// The lessons of the work folders (docs/plans/course-and-lessons.md, section 4): offered while the memory is on
    /// and this computer has work folders.
    fn lessons_memory(&self) -> Option<Arc<crate::memory::MemoryService>> {
        let memory = self.memory.get().and_then(Weak::upgrade)?;
        let folders = memory.lesson_folders();
        (memory.enabled() && folders.iter().any(|folder| !folder.hidden)).then_some(memory)
    }

    /// `folder_lessons`, `propose_lesson`: a folder by a path in it.
    fn lessons_call(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        use crate::memory::lessons::{self, Proposal, Proposed, Used};
        use crate::memory::model::{LessonKind, Source};
        let memory = self.lessons_memory().ok_or_else(|| crate::tr!("Память сейчас выключена или на паузе."))?;
        let path = args.get("path").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        if path.is_empty() {
            return Err(crate::tr!("Нужно поле {field}.", field = "path"));
        }
        let course = crate::course::current().unwrap_or_default();
        if tool == "folder_lessons" {
            let used = Used { course: &course, work: None, place: "mcp" };
            let Some((folder, lessons)) = memory.lessons_of_path(path, used) else {
                return Ok("This path is not in a work folder of this home: no lessons.".into());
            };
            if lessons.is_empty() {
                return Ok(format!("The work folder «{}» has no approved lessons yet.", folder.name));
            }
            let lines: Vec<String> = lessons.iter().map(|lesson| format!("- {}", lesson.text)).collect();
            return Ok(format!(
                "What we know about the work folder «{}» ({}):\n{}",
                folder.name,
                folder.path,
                lines.join("\n")
            ));
        }
        let folders = memory.lesson_folders();
        let folder = lessons::folder_of_path(&folders, path).ok_or_else(|| crate::tr!("Такой рабочей папки нет."))?;
        let said = args.get("text").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let kind = match args.get("kind").and_then(Value::as_str).map(str::trim).filter(|kind| !kind.is_empty()) {
            Some(kind) => LessonKind::parse(kind).ok_or_else(|| crate::tr!("Такого вида урока нет."))?,
            None => lessons::kind_of_words(&said),
        };
        let proposal = Proposal {
            folder: folder.id.clone(),
            text: said,
            kind,
            source: Source::Model,
            who: crate::course::agent(&principal.id),
        };
        match memory.propose_lesson(proposal).map_err(|error| error.to_string())? {
            Proposed::Added(_) => Ok("Proposed: it waits for the owner's review and is used once approved.".into()),
            Proposed::Known(_) => Ok("The folder has this lesson already.".into()),
            Proposed::Refused(_) => Ok("The owner rejected this lesson before: it is not proposed again.".into()),
        }
    }

    /// The outbox the agents' lines go through.
    pub fn set_outbox(&self, outbox: &Arc<Outbox>) {
        let _ = self.outbox.set(Arc::downgrade(outbox));
    }

    fn outbox(&self) -> Option<Arc<Outbox>> {
        self.outbox.get().and_then(Weak::upgrade)
    }

    /// Nothing goes aloud now: the quiet hours or «Не беспокоить» by the outbox, else «Не беспокоить».
    fn hushed(&self) -> bool {
        match self.outbox() {
            Some(outbox) => outbox.hushed(),
            None => (self.quiet)(),
        }
    }

    /// The key and the `why` of what an agent says, from the path, never from its words: during a task a person gave
    /// it through DuoWave it is that work's answer (`asked`); anything it begins by itself, its own timers' tasks too,
    /// is `news`.
    fn path_of(&self, principal: &Principal, task: Option<&str>) -> (String, Why) {
        let line = self.line_of(principal);
        let task = task.filter(|task| line.knows(task)).map(str::to_string).or_else(|| line.only_going());
        let work = task
            .filter(|task| ours(task))
            .and_then(|task| {
                let talk = self.talk()?;
                let id = talk.work_of(crate::talk::systems::SYSTEM_EXECUTOR, &task)?;
                talk.works().get(&id)
            })
            .filter(|work| work.origin.name.as_deref() != Some(crate::talk::agent_events::TIMER));
        match work {
            Some(work) => (crate::inbox::keys::work(&work.id), Why::Asked),
            None => (crate::inbox::keys::agent(&principal.id), Why::News),
        }
    }

    /// The clock the agents' timers are kept on.
    pub fn set_clock(&self, clock: &Arc<Clock>) {
        let _ = self.clock.set(Arc::downgrade(clock));
    }

    /// The clock, when this caller's timers can wake it: its agent takes tasks (connected by its address), so a timer
    /// that comes becomes its task (talk/agent_events.rs). An agent that only calls the line has nothing to wake.
    fn clock_for(&self, principal: &Principal) -> Option<Arc<Clock>> {
        let clock = self.clock.get().and_then(Weak::upgrade)?;
        let system = self.systems.get(&crate::inbox::keys::agent(&principal.id))?;
        system.can().anywhere.then_some(clock)
    }

    /// Who asks the clock: the agent, under its own name, waking itself.
    fn asker_of(principal: &Principal) -> Asker {
        let own = crate::inbox::keys::agent(&principal.id);
        Asker { owner: own.clone(), key: own.clone(), root: own.clone(), executor: Some(own), keys: Vec::new() }
    }

    /// The talk whose works keep the agents' cards.
    pub fn set_talk(&self, talk: &Arc<TalkLayer>) {
        let _ = self.talk.set(Arc::downgrade(talk));
    }

    /// The way a card's pictures and files are taken.
    pub fn set_media(&self, media: Arc<dyn Media>) {
        let _ = self.media.set(media);
    }

    /// The outside servers passed to agents with the grant `agent.servers`.
    pub fn set_servers(&self, servers: Arc<dyn Servers>) {
        let _ = self.servers.set(servers);
    }

    fn talk(&self) -> Option<Arc<TalkLayer>> {
        self.talk.get().and_then(Weak::upgrade)
    }

    /// The outside servers' tools this caller may use: none without the grant.
    fn passed(&self, principal: &Principal) -> Vec<Passed> {
        if !crate::core::identity::can(Some(principal), AGENT_SERVERS) {
            return Vec::new();
        }
        let Some(servers) = self.servers.get() else { return Vec::new() };
        let may = |passed: &Passed| {
            passed.needs.as_deref().is_none_or(|grant| crate::core::identity::can(Some(principal), grant))
        };
        // A name of the line's own never goes to a server.
        servers.passed().into_iter().filter(|passed| grant_of(&passed.name).is_none() && may(passed)).collect()
    }

    /// The outside servers' tools as an agent reads them at its start, in one line (agent_servers.rs, `signature`).
    pub fn servers_signature(&self) -> String {
        self.servers.get().map(|servers| super::agent_servers::signature(&servers.passed())).unwrap_or_default()
    }

    /// The line of a key whose agent is connected by its address (agent_link.rs): made now if it has none, and kept
    /// out of the registry — the agent's own system stands there in front of it (`front`).
    pub fn line_for(&self, key_id: &str, title: &str) -> Arc<AgentLine> {
        let mut lines = locked(&self.lines);
        let line = lines
            .entry(key_id.to_string())
            .or_insert_with(|| Arc::new(AgentLine::new(&format!("agent-{key_id}"), title)));
        line.clone()
    }

    /// The system that stands for a key's line in the registry, in place of the line itself.
    pub fn front(&self, system: Arc<dyn WorkSystem>) {
        self.systems.add(system);
    }

    /// A key's agent is gone (disconnected): its line and its system leave.
    pub fn unbind(&self, key_id: &str) {
        locked(&self.lines).remove(key_id);
        self.systems.remove(&format!("agent-{key_id}"));
    }

    /// The owner's phone, as the home line writes to it.
    pub fn phone(&self) -> Notify {
        self.notify.clone()
    }

    /// The system of this caller's key: made at its first call, in the registry from then on.
    fn line_of(&self, principal: &Principal) -> Arc<AgentLine> {
        let mut lines = locked(&self.lines);
        if let Some(line) = lines.get(&principal.id) {
            return line.clone();
        }
        let title = Some(principal.name.trim()).filter(|name| !name.is_empty()).unwrap_or("Агент");
        let line = Arc::new(AgentLine::new(&format!("agent-{}", principal.id), title));
        self.systems.add(line.clone());
        lines.insert(principal.id.clone(), line.clone());
        line
    }

    /// The tools this caller may use, as `tools/list` gives them.
    pub fn tools(&self, principal: &Principal) -> Vec<Value> {
        let text = |description: &str| json!({ "type": "string", "description": description });
        let all = [
            json!({ "name": "say", "description": "Say a line aloud in the home.",
                "inputSchema": { "type": "object", "required": ["text"], "properties": {
                    "text": text("What to say, one or two sentences."),
                    "room": text("A device or room; none: wherever a station is.") } } }),
            json!({ "name": "ask_yes_no", "description": "Ask the person a yes or no question by voice; the answer is yes, no or silence.",
                "inputSchema": { "type": "object", "required": ["question"], "properties": {
                    "question": text("The question, one sentence."),
                    "task": text("The task it is about, as in desk_card."),
                    "room": text("A device or room."),
                    "wait": { "type": "integer", "description": "Seconds to wait for the answer, 5 to 300." } } } }),
            json!({ "name": "notify", "description": "Send a message to the owner's phone.",
                "inputSchema": { "type": "object", "required": ["text"], "properties": { "text": text("The message.") } } }),
            json!({ "name": "desk_card", "description": "Show a task you began yourself in DuoWave's works, or change its line.",
                "inputSchema": { "type": "object", "required": ["task", "title"], "properties": {
                    "task": text("Your id of the task."),
                    "title": text("Its title, a few words."),
                    "line": text("What it is at now.") } } }),
            json!({ "name": "task_step", "description": "A step of a task shown by desk_card; a state other than working ends it.",
                "inputSchema": { "type": "object", "required": ["task", "line"], "properties": {
                    "task": text("Your id of the task."),
                    "line": text("The step, or the result at its end."),
                    "state": { "type": "string", "enum": ["working", "ready", "unfinished", "failed", "stopped"] } } } }),
            show_card_tool(),
            ask_choice_tool(),
        ];
        // Only while a person has pinned one of its cards.
        let pinned = self.pinned_of(principal);
        let update = (!pinned.is_empty()).then(|| card_update_tool(&pinned));
        let clock = self.clock_for(principal).is_some();
        let timers = crate::clock::tools::specs().into_iter().filter(|_| clock);
        let memory = self.memory_tools().into_iter().map(|contribution| {
            let tool = contribution.tool;
            json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.parameters })
        });
        let lessons = [
            json!({ "name": "folder_lessons", "description": "The approved lessons of the home's work folder that holds a path: how its tests run, traps, conventions. Read them before working there.",
                "inputSchema": { "type": "object", "required": ["path"], "properties": {
                    "path": text("An absolute path: the folder or anything in it.") } } }),
            json!({ "name": "propose_lesson", "description": "Propose a lesson for the home's work folder that holds a path. It waits for the owner's review.",
                "inputSchema": { "type": "object", "required": ["path", "text"], "properties": {
                    "path": text("An absolute path: the folder or anything in it."),
                    "text": text("One or two short sentences that will hold next time, at most 300 characters."),
                    "kind": { "type": "string", "enum": ["workflow", "correction", "gotcha", "convention", "debugging"] } } } }),
        ]
        .into_iter()
        .filter(|_| self.lessons_memory().is_some());
        let own = all.into_iter().chain(update).chain(timers).chain(memory).chain(lessons).filter(|tool| {
            let name = tool["name"].as_str().unwrap_or_default();
            grant_of(name).is_some_and(|grant| crate::core::identity::can(Some(principal), grant))
        });
        own.chain(self.passed(principal).iter().map(Passed::listed)).collect()
    }

    /// A tool called by this caller: its answer, or why not in words.
    pub async fn call(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        if grant_of(tool).is_none() {
            if let Some(passed) = self.passed(principal).into_iter().find(|passed| passed.name == tool) {
                return self.call_passed(principal, passed, args).await;
            }
        }
        let grant = grant_of(tool).ok_or_else(|| crate::tr!("Такого инструмента нет: {tool}.", tool = tool))?;
        if !crate::core::identity::can(Some(principal), grant) {
            return Err(crate::tr!("У этого ключа нет права «{right}».", right = title_of(grant)));
        }
        if matches!(tool, "folder_lessons" | "propose_lesson") {
            return self.lessons_call(principal, tool, args);
        }
        if grant == AGENT_MEMORY {
            let offered = self.memory_tools().into_iter().find(|contribution| contribution.tool.name == tool);
            let contribution = offered.ok_or_else(|| crate::tr!("Память сейчас выключена или на паузе."))?;
            let context = crate::dialog::connectors::ToolContext {
                principal: principal.clone(),
                cancel: tokio_util::sync::CancellationToken::new(),
                ear: None,
                origin: None,
            };
            return (contribution.run)(args.clone(), context).await.map_err(|error| error.to_string());
        }
        if timed(tool) {
            let clock = self
                .clock_for(principal)
                .ok_or_else(|| crate::tr!("Таймеры есть только у агента, которого DuoWave может разбудить задачей."))?;
            let input = Value::Object(args.clone());
            let answer = crate::clock::tools::call(&clock, &Self::asker_of(principal), tool, &input)?;
            return Ok(answer.to_string());
        }
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .map(|text| text.trim().chars().take(TEXT_MAX).collect::<String>())
                .filter(|text| !text.is_empty())
        };
        let needed = |key: &str| text(key).ok_or_else(|| crate::tr!("Нужно поле {field}.", field = key));
        let room = text("room").unwrap_or_else(|| "*".into());
        match tool {
            "say" => {
                let line = needed("text")?;
                if let Some(outbox) = self.outbox() {
                    let (key, why) = self.path_of(principal, text("task").as_deref());
                    let device = Some(room.as_str()).filter(|room| *room != "*");
                    let item =
                        NewItem::new(&key, &sources::agent(&principal.id), why, Urgency::Now, &line).device(device);
                    return Ok(outcome_words(&outbox.send_within(item, SAY_WAIT).await));
                }
                if (self.quiet)() {
                    return Ok("not said: do not disturb is on".into());
                }
                let said = (self.speak)(room, line).await;
                Ok(if said { "said" } else { "not said: no station is on the line" }.into())
            }
            "notify" => {
                let message = needed("text")?;
                let message = format!("{}: {message}", principal.name);
                if let Some(outbox) = self.outbox() {
                    let (key, why) = self.path_of(principal, text("task").as_deref());
                    let item = NewItem::new(&key, &sources::agent(&principal.id), why, Urgency::Now, &message)
                        .channel(Channel::Phone);
                    return Ok(outcome_words(&outbox.send_within(item, SAY_WAIT).await));
                }
                (self.notify)(message).await.map(|()| "sent".into())
            }
            "desk_card" => {
                self.line_of(principal).card(&needed("task")?, &needed("title")?, text("line"));
                Ok("shown".into())
            }
            "task_step" => {
                let state = match text("state").as_deref() {
                    None | Some("working") => SystemState::Working,
                    Some(word) => SystemState::parse(word),
                };
                let task = needed("task")?;
                self.line_of(principal).step(&task, &needed("line")?, state);
                // DuoWave's own work only takes the step: it ends when its answer does.
                Ok(if state.going() || ours(&task) { "noted" } else { "ended" }.into())
            }
            "ask_yes_no" | "ask_choice" => {
                let question = needed("question")?;
                let wait = args
                    .get("wait")
                    .and_then(Value::as_u64)
                    .map(|seconds| Duration::from_secs(seconds.clamp(5, ASK_MAX.as_secs())))
                    .unwrap_or(ASK_WAIT);
                let options = if tool == "ask_choice" { Some(options_of(args)?) } else { None };
                let asked = match &options {
                    Some(options) => format!("{question} ({})", options.join(" / ")),
                    None => question.clone(),
                };
                let (key, _) = self.path_of(principal, text("task").as_deref());
                let source = sources::agent(&principal.id);
                let until = crate::utils::time::now_ms() + wait.as_millis() as u64;
                // Quiet: the question goes to the phone too, and waits for its answer in «Работы».
                if self.hushed() {
                    let line = crate::tr!(
                        "{name} спрашивает: {question} Ответьте в «Работах».",
                        name = &principal.name,
                        question = &asked
                    );
                    match self.outbox() {
                        Some(outbox) => {
                            let item = NewItem::new(&key, &source, Why::Question, Urgency::Now, &line)
                                .channel(Channel::Phone)
                                .until(until)
                                .no_chat();
                            let _ = outbox.send_within(item, SAY_WAIT).await;
                        }
                        None => {
                            let _ = (self.notify)(line).await;
                        }
                    }
                } else if let Some(outbox) = self.outbox() {
                    // Asked by voice as the work's question: «Журнал» still shows it.
                    let item = NewItem::new(&key, &source, Why::Question, Urgency::Now, &asked).until(until).no_chat();
                    let _ = outbox.record(item, "voice");
                }
                let line = self.line_of(principal);
                let task = text("task");
                Ok(match options {
                    Some(options) => line.choose(&question, options, task.as_deref(), wait).await,
                    None => line.ask(&question, task.as_deref(), wait).await.into(),
                })
            }
            "show_card" => self.show_card(principal, args).await,
            "card_update" => self.card_update(principal, args),
            _ => Err(crate::tr!("Такого инструмента нет: {tool}.", tool = tool)),
        }
    }
}

/// What became of an agent's line, in words for its model (docs/plans/always-on.md, section 5).
fn outcome_words(outcome: &crate::outbox::Outcome) -> String {
    use crate::outbox::{Outcome, Reason};
    let at = |until: u64| {
        chrono::DateTime::from_timestamp_millis(until as i64)
            .map(|at| at.with_timezone(&crate::talk::chat::home_zone()).format("%H:%M").to_string())
            .unwrap_or_default()
    };
    let why = |reason: &Reason| match reason {
        Reason::Freedom => "the person asked to hear from you only when they ask",
        Reason::Offers => "the person asked to hear from you only when it matters, with no offers",
        Reason::DayLimit => "your news for today reached its limit",
        Reason::QuietHours => "quiet hours",
        Reason::Dnd => "do not disturb is on",
        Reason::Fuse => "too many lines from you lately",
        Reason::Same => "it was said already",
        Reason::Skipped => "the person skipped your last lines",
        Reason::Late => "too late",
        Reason::At => "waits for its time",
        Reason::Judge => "kept for later",
    };
    match outcome {
        Outcome::Sent(via) if via.starts_with("speaker") => "said".into(),
        Outcome::Sent(via) if via == "phone" => "sent".into(),
        Outcome::Sent(_) => "written to the chat".into(),
        Outcome::NextTalk => "written to the chat; said at the person's next talk".into(),
        Outcome::Going => "on its way: the device near the person is busy".into(),
        Outcome::Quiet => "kept quiet: written to the chat with no sound".into(),
        Outcome::Held { until, reason } => format!("held till {}: {}", at(*until), why(reason)),
        Outcome::Dropped(reason) => format!("not said: {}", why(reason)),
        Outcome::Same(_) => "not said again: it was said already".into(),
        Outcome::Gone => "not said: nothing can deliver it now".into(),
    }
}

impl HomeLine {
    /// A tool of an outside server (agent_servers.rs): the task it names, or the agent's only going one; the person's
    /// «Разрешить» first when it may change something or is paid; then DuoWave's own call, a step of the work, and
    /// the tool's window at the work.
    async fn call_passed(
        &self,
        principal: &Principal,
        passed: Passed,
        args: &Map<String, Value>,
    ) -> Result<String, String> {
        let Some(servers) = self.servers.get().cloned() else {
            return Err(crate::tr!("Такого инструмента нет: {tool}.", tool = &passed.name));
        };
        let line = self.line_of(principal);
        let mut arguments = args.clone();
        let task = passed.take_task(&mut arguments).filter(|task| line.knows(task)).or_else(|| line.only_going());
        if passed.asks {
            let request = passed.request(&arguments);
            if self.hushed() {
                let note = crate::tr!(
                    "{name} спрашивает: {question}. Разрешить? Ответьте в «Работах».",
                    name = &principal.name,
                    question = &request
                );
                let _ = (self.notify)(note).await;
            }
            if !line.allow(&request, task.as_deref(), ALLOW_WAIT).await {
                return Err("not called: the person did not allow it".into());
            }
        }
        if let Some(task) = &task {
            line.step(task, &passed.step(), SystemState::Working);
        }
        let called = servers.call(&passed, arguments, principal).await?;
        if let Some(view) = &called.view {
            self.show_view(&line, task.as_deref(), &passed, view, &called.text);
        }
        if called.failed {
            Err(called.text)
        } else {
            Ok(called.text)
        }
    }

    /// A tool's window at the agent's work: the work's card is the window. A call of no task shows it in a work of its
    /// own, ended at once, so it waits in «Работы».
    fn show_view(&self, line: &AgentLine, task: Option<&str>, passed: &Passed, view: &str, text: &str) {
        let Some(talk) = self.talk() else { return };
        let title = passed.step();
        let (task, own) = match task {
            Some(task) => (task.to_string(), false),
            None => (line.begin_view(&title), true),
        };
        let card = agent_cards::of_view(&title, view, text, crate::utils::time::now_ms());
        match talk.system_work(&format!("{}/{task}", line.id)) {
            Some(work) => {
                talk.show_card(&work.id, card);
                if let Some(servers) = self.servers.get() {
                    servers.view_at(view, &work.id);
                }
            }
            None => tracing::warn!(target: "mcp", "agent {}: a window for no work ({task})", line.title),
        }
        if own {
            line.end_view(&task, &title);
        }
    }

    /// `show_card` (docs/plans/own-agent/result-cards.md, «The format»): the agent's card of a task its line knows,
    /// checked, its pictures and file taken, kept with the work (each new one replaces the last). A wrong card goes
    /// back with its problems; after three, the line takes no more cards for the task.
    async fn show_card(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        let line = self.line_of(principal);
        let task = args
            .get("task")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|task| !task.is_empty())
            .ok_or_else(|| crate::tr!("Нужно поле {field}.", field = "task"))?;
        if !line.knows(task) {
            return Err(crate::tr!(
                "Такой задачи нет: {task}. Возьмите id из строки задачи (dw-…) или покажите свою задачу через desk_card.",
                task = task
            ));
        }
        if line.refusals(task) >= REFUSALS_MAX {
            return Err(crate::tr!("Карточек для этой задачи больше не будет: закончите её текстом."));
        }
        let size = serde_json::to_string(args).map_or(usize::MAX, |text| text.len());
        let shaped = if size > agent_cards::CALL_MAX {
            Err(vec![crate::tr!("Карточка больше 32 КБ: сократите её.")])
        } else {
            agent_cards::shape(args, line.own())
        };
        let mut shaped = match shaped {
            Ok(shaped) => shaped,
            Err(problems) => {
                let mut said = problems.join("\n");
                if line.refuse(task) >= REFUSALS_MAX {
                    said.push('\n');
                    said.push_str(&crate::tr!(
                        "Это третья неверная карточка: карточек для этой задачи больше не будет, закончите её текстом."
                    ));
                }
                return Err(said);
            }
        };
        let talk = self.talk().ok_or_else(|| crate::tr!("DuoWave ещё не готов показывать карточки."))?;
        let work = talk
            .system_work(&format!("{}/{task}", line.id))
            .ok_or_else(|| crate::tr!("Такой задачи нет: {task}.", task = task))?;
        self.take(&work.id, &mut shaped, line.own()).await;
        let card = shaped.kept(&work.title, crate::utils::time::now_ms());
        let problems = crate::bus::cards::check(&card.parts);
        if !problems.is_empty() {
            // The format passed and its parts did not: ours to mend, not the agent's.
            tracing::warn!(target: "mcp", "agent card of work {} has parts the panel does not draw: {problems:?}", work.id);
            return Err(problems.join("\n"));
        }
        talk.show_card(&work.id, card);
        Ok("shown".into())
    }

    /// `card_update` (docs/plans/widgets-apps.md, §9): a new look of a card a person pinned to a desk, in show_card's
    /// format; only the agent's own card. Its pictures and file are left out: a desk card has no work's folder. The
    /// panels showing it read it again (`desk.card`), and the log gets `card.updated`, never the card.
    fn card_update(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        use crate::talk::pinned;
        let (db, events) = self.desk.get().ok_or_else(|| crate::tr!("DuoWave ещё не готов показывать карточки."))?;
        let id = args.get("id").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        if id.is_empty() {
            return Err(crate::tr!("Нужно поле {field}.", field = "id"));
        }
        let agent = pinned::agent_id(&principal.id);
        let found = pinned::pinned(db, id).ok().flatten().filter(|card| card.agent == agent);
        let Some(card) = found else {
            let yours: Vec<String> = self.pinned_of(principal).iter().map(|card| card.id.clone()).collect();
            let yours = if yours.is_empty() { crate::tr!("нет ни одной") } else { yours.join(", ") };
            return Err(crate::tr!(
                "Такой вашей карточки на столе нет: {id}. Обновлять можно только свою карточку, которую человек поставил на стол. Ваши: {yours}.",
                id = id,
                yours = yours
            ));
        };
        let Some(given) = args.get("card").and_then(Value::as_object) else {
            return Err(crate::tr!("Нужно поле {field}.", field = "card"));
        };
        if serde_json::to_string(given).map_or(usize::MAX, |text| text.len()) > agent_cards::CALL_MAX {
            return Err(crate::tr!("Карточка больше 32 КБ: сократите её."));
        }
        let mut shaped = agent_cards::shape(given, false).map_err(|problems| problems.join("\n"))?;
        let left_out = !shaped.pictures.is_empty() || shaped.file.is_some();
        shaped.pictures.clear();
        shaped.file = None;
        let title = args
            .get("title")
            .and_then(Value::as_str)
            .map(|title| title.trim().chars().take(pinned::TITLE_MAX).collect::<String>())
            .filter(|title| !title.is_empty())
            .or_else(|| shaped.title.clone());
        let parts = Value::Object(shaped.parts);
        let problems = crate::bus::cards::check(&parts);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let at = pinned::update(db, &card.id, &parts, title.as_deref())
            .map_err(|error| {
                tracing::warn!(target: "mcp", "a pinned card {} was not updated: {error}", card.id);
                crate::tr!("Карточка не сохранилась.")
            })?
            .ok_or_else(|| crate::tr!("Такой карточки на столе уже нет."))?;
        events.emit(crate::core::events::GatewayEvent::DeskCard { card: card.id.clone(), at });
        {
            use crate::course::{self, kinds, Event, How};
            let event = Event::new(course::current().unwrap_or_default(), kinds::CARD_UPDATED, agent, How::Told)
                .data(json!({ "card": card.id, "desk": card.desk }));
            db.course().write(event);
        }
        Ok(if left_out { "updated; pictures and files are left out of a desk card".into() } else { "updated".into() })
    }

    /// A card's pictures and file taken into its work's folder; what could not be taken is left out, and the log says
    /// why.
    async fn take(&self, work: &str, shaped: &mut agent_cards::Shaped, own: bool) {
        let media = self.media.get().cloned();
        let pictures = std::mem::take(&mut shaped.pictures);
        for (item, source) in pictures {
            let taken = match &media {
                Some(media) => media.picture(work, &source, own).await,
                None => Err("no way to take pictures here".into()),
            };
            match taken {
                Ok(taken) => shaped.put_picture(item, &taken),
                Err(why) => tracing::info!(target: "mcp", "work {work}: picture {} left out: {why}", source.as_str()),
            }
        }
        let Some((source, title)) = shaped.file.take() else { return };
        // A far agent's own path has no address yet: the card names the file.
        if !own && matches!(source, Source::Path(_)) {
            shaped.file_stays(&title.clone().unwrap_or_else(|| source.name()));
            return;
        }
        let taken = match &media {
            Some(media) => media.file(work, &source, own).await,
            None => Err("no way to take files here".into()),
        };
        match taken {
            Ok(taken) => shaped.put_file(&taken, title.as_deref()),
            Err(why) => {
                tracing::info!(target: "mcp", "work {work}: file {} left out: {why}", source.as_str());
                if !shaped.shows() {
                    shaped.file_stays(&title.unwrap_or_else(|| source.name()));
                }
            }
        }
    }
}

/// The options of `ask_choice`: 2 to 6 short strings.
fn options_of(args: &Map<String, Value>) -> Result<Vec<String>, String> {
    let options: Vec<String> = args
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|option| match option {
            Value::String(text) => Some(text.trim().to_string()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
        .filter(|option| !option.is_empty())
        .collect();
    let given = args.get("options").and_then(Value::as_array).map_or(0, Vec::len);
    if !OPTIONS.contains(&options.len()) || options.len() != given {
        return Err(crate::tr!("options: от 2 до 6 коротких строк"));
    }
    if options.iter().any(|option| option.chars().count() > OPTION_MAX) {
        return Err(crate::tr!("options: каждый вариант до {max} знаков", max = OPTION_MAX));
    }
    Ok(options)
}

/// `show_card` as `tools/list` gives it: the format («format 1») with one example. Every agent's model reads this.
fn show_card_tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({ "name": "show_card",
        "description": "Show the person what you found as a card in DuoWave's chat (format 1), for a task. Use it \
when the result is things (films, goods, tickets, news), numbers, a trend or a file, before your final answer. It \
shows and does not wait: to make the person choose, use ask_choice. Each call replaces the task's card, so a card \
sent while you work can show progress. A button sends you its own words when tapped. Pictures and links: https only. \
Example: {\"task\": \"dw-1a2b3c4d\", \"say\": \"Нашёл три фильма.\", \"items\": [{\"title\": \"Тихий берег\", \
\"sub\": \"драма, 1 ч 52 мин\", \"value\": \"8,1\", \"picture\": \"https://…/poster.jpg\", \"link\": \
\"https://…\", \"button\": \"Сеансы\"}]}",
        "inputSchema": { "type": "object", "required": ["task"], "properties": {
            "task": text("The task: DuoWave's id from the task line (dw-…), or your own shown by desk_card."),
            "say": text("The card's words for the voice, one or two sentences."),
            "title": text("The card's title, up to 120 characters; none: the task's."),
            "items": { "type": "array", "maxItems": 10, "description": "The things found, up to 10.",
                "items": { "type": "object", "required": ["title"], "properties": {
                    "title": text("Up to 120 characters."),
                    "sub": text("A line under the title, up to 200 characters."),
                    "value": text("A price or a rating, up to 40 characters."),
                    "picture": text("An https:// address of a JPEG, PNG, WebP or GIF picture, up to 2 MB; the built-in \
agent may give a path in /opt/data/DuoWave/."),
                    "link": text("An https:// address the person opens."),
                    "button": text("The words of one button, up to 40 characters.") } } },
            "numbers": { "type": "array", "maxItems": 4, "description": "Up to 4 numbers.",
                "items": { "type": "object", "required": ["label", "value"], "properties": {
                    "label": text("What it is: «Потрачено»."),
                    "value": text("The number as shown: «12 400 ₽»."),
                    "change": { "type": "object", "properties": {
                        "text": text("«−8% к прошлому месяцу»."),
                        "tone": { "type": "string", "enum": ["up", "down", "flat"] } } } } } },
            "trend": { "type": "object", "description": "Up to 60 points, labels optional.", "properties": {
                "points": { "type": "array", "items": { "type": "number" } },
                "labels": { "type": "array", "items": { "type": "string" } } } },
            "file": { "type": "object", "description": "A document, a table or a picture you made: PDF, pictures, CSV, \
XLSX, DOCX, TXT or MD.", "properties": {
                "url": text("Its https:// address."),
                "path": text("The built-in agent only: its path in /opt/data/DuoWave/."),
                "title": text("Its title.") } },
            "buttons": { "type": "array", "maxItems": 3, "description": "Up to 3 replies; each sends you its words.",
                "items": { "type": "object", "required": ["text"], "properties": { "text": text("Up to 40 characters.") } } } } } })
}

/// `card_update` as `tools/list` gives it: the agent's pinned cards by id, their titles in the description.
fn card_update_tool(pinned: &[crate::talk::pinned::Pinned]) -> Value {
    let ids: Vec<&str> = pinned.iter().map(|card| card.id.as_str()).collect();
    let named: Vec<String> = pinned
        .iter()
        .map(|card| match &card.title {
            Some(title) => format!("{} «{title}»", card.id),
            None => card.id.clone(),
        })
        .collect();
    json!({ "name": "card_update",
        "description": "Change your card a person pinned to their desk. You never pin one yourself.",
        "inputSchema": { "type": "object", "required": ["id", "card"], "properties": {
            "id": { "type": "string", "enum": ids, "description": format!("Your pinned card: {}.", named.join(", ")) },
            "card": { "type": "object", "description": "The card as show_card takes it, without task." },
            "title": { "type": "string", "description": "A new title." } } } })
}

/// `ask_choice` as `tools/list` gives it.
fn ask_choice_tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({ "name": "ask_choice",
        "description": "Ask the person to choose one of a few options, and wait: the answer is the option's words, or \
silence. Use it when the person must choose before you go on; to show results, use show_card. Example: {\"task\": \
\"dw-1a2b3c4d\", \"question\": \"Какой сеанс?\", \"options\": [\"16:30\", \"19:30\", \"21:45\"]}",
        "inputSchema": { "type": "object", "required": ["question", "options"], "properties": {
            "question": text("The question, one sentence."),
            "options": { "type": "array", "minItems": 2, "maxItems": 6, "items": { "type": "string" },
                "description": "2 to 6 short options, up to 60 characters each." },
            "task": text("The task it is about, as in show_card."),
            "room": text("A device or room."),
            "wait": { "type": "integer", "description": "Seconds to wait for the answer, 5 to 300." } } } })
}

/// An agent's line as a work system: its tasks are works begun outside, its questions the works' questions.
pub struct AgentLine {
    id: String,
    title: String,
    works: Mutex<HashMap<String, Seen>>,
    waiting: Mutex<HashMap<String, oneshot::Sender<Reply>>>,
    listeners: Mutex<Vec<SystemListener>>,
    next: AtomicU64,
    /// DuoWave's own agent, the built-in one (agent_link.rs, `own`): its paths in the shared folders are taken.
    own: AtomicBool,
    /// The cards refused, by task.
    refused: Mutex<HashMap<String, u32>>,
}

impl AgentLine {
    fn new(id: &str, title: &str) -> AgentLine {
        AgentLine {
            id: id.into(),
            title: title.into(),
            works: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            listeners: Mutex::new(Vec::new()),
            next: AtomicU64::new(1),
            own: AtomicBool::new(false),
            refused: Mutex::new(HashMap::new()),
        }
    }

    /// The line of DuoWave's own agent, or of one connected by hand.
    pub fn set_own(&self, own: bool) {
        self.own.store(own, Ordering::Relaxed);
    }

    fn own(&self) -> bool {
        self.own.load(Ordering::Relaxed)
    }

    /// Whether a task is the line's now: DuoWave's own going, or one the agent showed.
    fn knows(&self, task: &str) -> bool {
        locked(&self.works).contains_key(task)
    }

    /// Whether the line has a work going: a task, or a question waiting.
    pub(super) fn going(&self) -> bool {
        !locked(&self.works).is_empty()
    }

    /// The line's only going task, if it has just one (a question's own work is not a task).
    fn only_going(&self) -> Option<String> {
        let works = locked(&self.works);
        let mut tasks = works.keys().filter(|task| !task.starts_with(ASKED) && !task.starts_with(VIEWED));
        let task = tasks.next()?;
        tasks.next().is_none().then(|| task.clone())
    }

    fn refusals(&self, task: &str) -> u32 {
        locked(&self.refused).get(task).copied().unwrap_or(0)
    }

    /// One more card of a task refused: how many now.
    fn refuse(&self, task: &str) -> u32 {
        let mut refused = locked(&self.refused);
        let count = refused.entry(task.to_string()).or_insert(0);
        *count += 1;
        *count
    }

    pub(super) fn emit(&self, event: SystemEvent) {
        let listeners: Vec<SystemListener> = locked(&self.listeners).clone();
        for listener in listeners {
            listener(&self.id, event.clone());
        }
    }

    /// A task shown: begun the first time, its line changed after. DuoWave's own `dw-` work keeps its title, and one
    /// the line does not know is not begun: its agent does not make a twin of a task it was given.
    fn card(&self, task: &str, title: &str, line: Option<String>) {
        if ours(task) {
            let known = match locked(&self.works).get_mut(task) {
                Some(seen) => {
                    seen.line = line.clone();
                    true
                }
                None => false,
            };
            if known {
                self.emit(SystemEvent::State { work: task.to_string(), state: SystemState::Working, line });
            }
            return;
        }
        let begun = {
            let mut works = locked(&self.works);
            match works.get_mut(task) {
                Some(seen) => {
                    seen.title = title.to_string();
                    seen.line = line.clone();
                    None
                }
                None => {
                    let seen = Seen {
                        id: task.to_string(),
                        title: title.to_string(),
                        place: None,
                        state: SystemState::Working,
                        line: line.clone(),
                        at: None,
                        outside: true,
                    };
                    works.insert(task.to_string(), seen.clone());
                    Some(seen)
                }
            }
        };
        match begun {
            Some(seen) => self.emit(SystemEvent::Began { seen }),
            None => self.emit(SystemEvent::State { work: task.to_string(), state: SystemState::Working, line }),
        }
    }

    /// A step of a task; a state that does not go on ends it, with the line as its result. A task never shown is
    /// shown first, by its id. DuoWave's own `dw-` work only takes the step: it ends when its answer does.
    fn step(&self, task: &str, line: &str, state: SystemState) {
        if ours(task) {
            if locked(&self.works).contains_key(task) {
                self.step_ours(task, line);
            }
            return;
        }
        if !locked(&self.works).contains_key(task) {
            self.card(task, task, None);
        }
        if state.going() {
            if let Some(seen) = locked(&self.works).get_mut(task) {
                seen.line = Some(line.to_string());
            }
            self.emit(SystemEvent::Step { work: task.to_string(), line: line.to_string() });
            return;
        }
        locked(&self.works).remove(task);
        let outcome = Outcome { summary: Some(line.to_string()), ..Outcome::default() };
        self.emit(SystemEvent::Ended { work: task.to_string(), state, outcome });
    }

    /// A window of a call that names no task: a work of its own, shown now.
    fn begin_view(&self, title: &str) -> String {
        let id = format!("{VIEWED}{}", self.next.fetch_add(1, Ordering::Relaxed));
        self.card(&id, title, None);
        id
    }

    /// That work ends at once: its window waits in «Работы».
    fn end_view(&self, work: &str, title: &str) {
        locked(&self.works).remove(work);
        let outcome = Outcome { summary: Some(title.to_string()), ..Outcome::default() };
        self.emit(SystemEvent::Ended { work: work.to_string(), state: SystemState::Ready, outcome });
    }

    /// DuoWave's own work begins: a task given to the agent (agent_link.rs).
    pub(super) fn begin_ours(&self, seen: Seen) {
        locked(&self.works).insert(seen.id.clone(), seen.clone());
        self.emit(SystemEvent::Began { seen });
    }

    /// A step of DuoWave's own work, in a line.
    pub(super) fn step_ours(&self, work: &str, line: &str) {
        if let Some(seen) = locked(&self.works).get_mut(work) {
            seen.line = Some(line.to_string());
        }
        self.emit(SystemEvent::Step { work: work.to_string(), line: line.to_string() });
    }

    /// DuoWave's own work ends: how, and what came of it.
    pub(super) fn end_ours(&self, work: &str, state: SystemState, outcome: Outcome) {
        locked(&self.works).remove(work);
        self.emit(SystemEvent::Ended { work: work.to_string(), state, outcome });
    }

    /// The person is asked yes or no; the answer, or silence when none comes in `wait`.
    async fn ask(&self, question: &str, task: Option<&str>, wait: Duration) -> &'static str {
        let reply = self.asked(question, Expects::YesNo, false, task, wait, |reply| {
            match reply {
                Some(Reply::Yes) => "yes",
                Some(Reply::No) => "no",
                _ => "silence",
            }
            .to_string()
        });
        match reply.await.as_str() {
            "yes" => "yes",
            "no" => "no",
            _ => "silence",
        }
    }

    /// The person chooses (`ask_choice`): the option's words, their own words when they said others, or silence.
    async fn choose(&self, question: &str, options: Vec<String>, task: Option<&str>, wait: Duration) -> String {
        let expects = Expects::Choice { options: options.clone() };
        self.asked(question, expects, false, task, wait, move |reply| match reply {
            Some(Reply::Choice(at)) => options.get(*at).cloned().unwrap_or_else(|| "silence".into()),
            Some(Reply::Free(words)) => words.clone(),
            Some(Reply::Yes) => "yes".into(),
            Some(Reply::No) => "no".into(),
            None => "silence".into(),
        })
        .await
    }

    /// «Разрешить?» before a request that may change something: allowed only by a tap (`dangerous`), never by voice.
    async fn allow(&self, request: &str, task: Option<&str>, wait: Duration) -> bool {
        let reply = self.asked(request, Expects::YesNo, true, task, wait, |reply| {
            if matches!(reply, Some(Reply::Yes)) { "yes" } else { "no" }.to_string()
        });
        reply.await == "yes"
    }

    /// A question of the line: the answer in words (`words`), none when it does not come in `wait`. A question about
    /// no task is a work of its own while it waits. A dangerous one is answered only by a tap.
    async fn asked(
        &self,
        question: &str,
        expects: Expects,
        dangerous: bool,
        task: Option<&str>,
        wait: Duration,
        words: impl Fn(Option<&Reply>) -> String,
    ) -> String {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let known = task.filter(|task| locked(&self.works).contains_key(*task)).map(str::to_string);
        let (work, own) = match known {
            Some(task) => (task, false),
            None => {
                let id = format!("{ASKED}{n}");
                self.card(&id, question, None);
                (id, true)
            }
        };
        let id = format!("q-{n}");
        let (answer, answered) = oneshot::channel();
        locked(&self.waiting).insert(id.clone(), answer);
        let asked = Question { id: id.clone(), text: question.to_string(), expects, dangerous };
        self.emit(SystemEvent::Asks { work: work.clone(), question: asked });
        let reply = tokio::time::timeout(wait, answered).await.ok().and_then(Result::ok);
        locked(&self.waiting).remove(&id);
        let said = words(reply.as_ref());
        if own {
            locked(&self.works).remove(&work);
            let outcome = Outcome { summary: Some(said.clone()), ..Outcome::default() };
            self.emit(SystemEvent::Ended { work, state: SystemState::Ready, outcome });
        }
        said
    }
}

#[async_trait]
impl WorkSystem for AgentLine {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn about(&self) -> About {
        About {
            id: self.id.clone(),
            title: self.title.clone(),
            names: vec![self.title.clone()],
            to: None,
            plug: "home-line".into(),
            protocol: Some("MCP".into()),
            version: None,
            cloud: false,
        }
    }

    async fn ready(&self) -> SystemReady {
        SystemReady::yes()
    }

    fn can(&self) -> Can {
        Can { list: true, questions: true, result: true, ..Can::default() }
    }

    async fn list(&self) -> Vec<Seen> {
        locked(&self.works).values().cloned().collect()
    }

    async fn status(&self, work: &str) -> Option<Status> {
        let works = locked(&self.works);
        let seen = works.get(work)?;
        Some(Status { state: seen.state, line: seen.line.clone(), at: seen.at })
    }

    async fn answer(&self, _work: &str, question: &str, reply: Reply) -> Result<(), Refusal> {
        let waiting = locked(&self.waiting).remove(question);
        let waiting = waiting.ok_or_else(|| Refusal::because("the question no longer waits"))?;
        waiting.send(reply).map_err(|_| Refusal::because("the question no longer waits"))
    }

    fn listen(&self, events: SystemListener) {
        locked(&self.listeners).push(events);
    }
}

/// DuoWave's own work, a task given to an agent connected by its address: `dw-<id>`.
pub fn ours(task: &str) -> bool {
    task.starts_with(OURS)
}

/// The prefix of DuoWave's own works in an agent's line.
pub const OURS: &str = "dw-";

/// The prefix of a question's own work: asked about no task.
const ASKED: &str = "ask-";
/// The prefix of a window's own work: a call of no task.
const VIEWED: &str = "view-";

/// `POST /mcp/home`: one JSON-RPC message, one answer; a notification is taken with 202.
pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<HomeLine>>,
{
    Router::new().route(PATH, post(home))
}

async fn home(
    Uses(line): Uses<Arc<HomeLine>>,
    caller: Caller,
    Body(request): Body<Value>,
) -> Result<Response, ApiError> {
    let principal =
        caller.principal().cloned().ok_or_else(|| ApiError::unauthorized(crate::tr!("Нужен ключ доступа.")))?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    if request.get("id").is_none() {
        return Ok(axum::http::StatusCode::ACCEPTED.into_response());
    }
    let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "duowave-home", "version": crate::VERSION },
            "instructions": INSTRUCTIONS,
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": line.tools(&principal) })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let arguments = params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            let (text, failed) = match line.call(&principal, name, &arguments).await {
                Ok(text) => (text, false),
                Err(why) => (why, true),
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
        }
        other => Err((-32601, format!("method {other} is not here"))),
    };
    let answer = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    };
    Ok(axum::Json(answer).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::{PrincipalKind, Role};
    use crate::talk::asked::Kind;
    use crate::talk::TalkLayer;

    fn key(grants: &[&str]) -> Principal {
        Principal {
            kind: PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: grants.iter().map(|grant| grant.to_string()).collect(),
            denies: Vec::new(),
        }
    }

    fn admin() -> crate::talk::origin::Origin {
        let mut origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Button);
        origin.role = Some(Role::Admin);
        origin
    }

    struct Bench {
        layer: Arc<TalkLayer>,
        line: Arc<HomeLine>,
        said: Arc<Mutex<Vec<(String, String)>>>,
        sent: Arc<Mutex<Vec<String>>>,
        quiet: Arc<std::sync::atomic::AtomicBool>,
        db: Arc<crate::storage::Db>,
        events: EventBus,
    }

    fn bench() -> Bench {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let (said, sent) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let quiet = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (into_said, into_sent, is_quiet) = (said.clone(), sent.clone(), quiet.clone());
        let line = HomeLine::new(
            systems,
            Arc::new(move |device, text| {
                into_said.lock().unwrap().push((device, text));
                Box::pin(async { true })
            }),
            Arc::new(move |text| {
                into_sent.lock().unwrap().push(text);
                Box::pin(async { Ok(()) })
            }),
            Arc::new(move || is_quiet.load(Ordering::Relaxed)),
        );
        let (db, events) = (Arc::new(crate::storage::Db::memory()), EventBus::new());
        line.set_desk(&db, &events);
        Bench { layer, line, said, sent, quiet, db, events }
    }

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        for _ in 0..300 {
            if check() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never: {what}");
    }

    /// Memory for agents (docs/plans/always-on.md, section 9): a fact said in a voice talk is found by `recall` with
    /// `agent.memory`, never without it, and once forgotten it is no longer found.
    #[tokio::test]
    async fn an_agent_recalls_by_agent_memory_and_a_forgotten_fact_is_gone() {
        use crate::memory::model::{Origin as Said, Source};
        use crate::memory::{MemoryService, Remember};
        let config = crate::config::Config::for_tests(&crate::config::Env::default()).dialog;
        let db = Arc::new(crate::storage::Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), events.clone()));
        let personas = Arc::new(
            crate::dialog::PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap(),
        );
        let memory = Arc::new(MemoryService::new(db, settings, events, personas));
        let bench = bench();
        bench.line.set_memory(&memory);
        let voice = Said::station_voice(Some("kitchen"), Some("alice"));
        let fact = Remember { fact: "У Маши аллергия на орехи".into(), ..Remember::default() };
        memory.remember(fact, voice, Source::Voice, None).unwrap();
        let without = key(&[AGENT_SAY]);
        let listed = |principal: &Principal| -> Vec<String> {
            bench.line.tools(principal).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
        };
        assert!(!listed(&without).contains(&"recall".to_string()));
        assert!(bench.line.call(&without, "recall", &args(json!({"query": "Маша"}))).await.is_err());
        let agent = key(&[AGENT_MEMORY]);
        assert!(["recall", "remember", "forget"].iter().all(|name| listed(&agent).contains(&name.to_string())));
        let found = bench.line.call(&agent, "recall", &args(json!({"query": "Маша орехи"}))).await.unwrap();
        assert!(found.contains("аллергия на орехи"), "{found}");
        let wrote = bench.line.call(&agent, "remember", &args(json!({"fact": "Маша любит груши"}))).await.unwrap();
        assert!(wrote.starts_with("Remembered"), "{wrote}");
        // «Забудь про орехи» by voice.
        memory.forget("орехи", &memory.viewer(), None).unwrap();
        let after = bench.line.call(&agent, "recall", &args(json!({"query": "Маша орехи"}))).await.unwrap();
        assert!(!after.contains("орехи"), "{after}");
    }

    /// Lessons of work folders (docs/plans/course-and-lessons.md, section 4): an agent with `agent.memory` reads the
    /// approved lessons of the folder its path is in, and proposes one that waits for the owner.
    #[tokio::test]
    async fn an_agent_reads_and_proposes_a_folders_lessons() {
        use crate::memory::model::{LessonKind, Origin as Said, Review, Source};
        use crate::memory::MemoryService;
        let config = crate::config::Config::for_tests(&crate::config::Env::default()).dialog;
        let db = Arc::new(crate::storage::Db::memory());
        let events = EventBus::new();
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), events.clone()));
        let personas = Arc::new(
            crate::dialog::PersonaService::new(&config, db.clone(), settings.clone(), events.clone()).unwrap(),
        );
        let memory = Arc::new(MemoryService::new(db.clone(), settings, events, personas));
        let bench = bench();
        bench.line.set_memory(&memory);
        let agent = key(&[AGENT_MEMORY]);
        let listed = |principal: &Principal| -> Vec<String> {
            bench.line.tools(principal).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
        };
        assert!(!listed(&agent).contains(&"folder_lessons".to_string()), "no work folders yet");
        let folders = json!([{ "id": "f-site", "name": "Лендинг", "path": "/home/user/site" }]);
        db.with(|c| {
            c.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES ('work_folders', ?1, '2026-12-07T00:00:00.000Z')",
                [folders.to_string()],
            )
        })
        .unwrap();
        assert!(["folder_lessons", "propose_lesson"].iter().all(|name| listed(&agent).contains(&name.to_string())));
        assert!(!listed(&key(&[AGENT_SAY])).contains(&"folder_lessons".to_string()));
        let origin = Said::panel_user("u1");
        memory
            .add_lesson("f-site", "Заголовки без точек", LessonKind::Convention, Source::Panel, origin, None)
            .unwrap();
        let read = bench
            .line
            .call(&agent, "folder_lessons", &args(json!({"path": "/home/user/site/src/index.html"})))
            .await
            .unwrap();
        assert!(read.contains("- Заголовки без точек"), "{read}");
        let elsewhere = bench.line.call(&agent, "folder_lessons", &args(json!({"path": "/tmp/x"}))).await.unwrap();
        assert!(elsewhere.starts_with("This path is not"), "{elsewhere}");
        let proposed = bench
            .line
            .call(
                &agent,
                "propose_lesson",
                &args(json!({"path": "/home/user/site", "text": "Картинки только в webp", "kind": "convention"})),
            )
            .await
            .unwrap();
        assert!(proposed.starts_with("Proposed"), "{proposed}");
        let waiting = memory.lessons(Some("f-site"), Some(Review::Proposed)).unwrap();
        assert_eq!(waiting.len(), 1);
        let again = bench.line.call(&agent, "folder_lessons", &args(json!({"path": "/home/user/site"}))).await.unwrap();
        assert!(!again.contains("webp"), "a proposal is not used: {again}");
        let bad = bench
            .line
            .call(&agent, "propose_lesson", &args(json!({"path": "/home/user/site", "text": "x", "kind": "mood"})))
            .await;
        assert!(bad.is_err());
    }

    /// The outbox (docs/plans/always-on.md, section 5): an agent's `say` goes by rules A, and with «Только когда
    /// прошу» its own news is refused in words and written down; `notify` goes to the phone.
    #[tokio::test]
    async fn an_agents_lines_go_by_rules_a_and_only_when_asked_refuses_its_own_news() {
        use crate::outbox::{states, Freedom, AGENT_FREEDOM};
        use crate::settings::definitions::{QuietHours, QUIET_HOURS};
        struct Seen(Mutex<Vec<String>>);
        #[async_trait]
        impl crate::outbox::Channels for Seen {
            async fn aloud(&self, item: &crate::outbox::Item) -> Option<String> {
                self.0.lock().unwrap().push(format!("aloud:{}", item.text));
                Some("speaker:*".into())
            }
            async fn chat(&self, _item: &crate::outbox::Item, _quiet: bool) -> bool {
                true
            }
            async fn phone(&self, item: &crate::outbox::Item) -> bool {
                self.0.lock().unwrap().push(format!("phone:{}", item.text));
                true
            }
        }
        let bench = bench();
        let db = Arc::new(crate::storage::Db::memory());
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), EventBus::new()));
        settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
        let zone = Arc::new(|| -> chrono_tz::Tz { "Europe/Moscow".parse().unwrap() });
        let outbox = Outbox::new(db, settings.clone(), false, zone, Arc::new(|| None));
        let seen = Arc::new(Seen(Mutex::new(Vec::new())));
        outbox.set_channels(seen.clone());
        bench.line.set_outbox(&outbox);
        let agent = key(&[AGENT_SAY, AGENT_NOTIFY]);
        let said = bench.line.call(&agent, "say", &args(json!({"text": "Билет подешевел"}))).await.unwrap();
        assert_eq!(said, "said");
        let sent = bench.line.call(&agent, "notify", &args(json!({"text": "Отчёт готов"}))).await.unwrap();
        assert_eq!(sent, "sent");
        assert_eq!(*seen.0.lock().unwrap(), ["aloud:Билет подешевел", "phone:Hermes: Отчёт готов"]);
        assert!(bench.said.lock().unwrap().is_empty(), "nothing straight to the speaker");
        // «Только когда прошу»: the agent's own news is refused in words and written down.
        let freedom = std::collections::BTreeMap::from([("a1b2c3d4e5f6".to_string(), Freedom::Asked)]);
        settings.set(&AGENT_FREEDOM, &freedom, None).unwrap();
        let refused = bench.line.call(&agent, "say", &args(json!({"text": "Я тут подумал"}))).await.unwrap();
        assert!(refused.starts_with("not said: the person asked"), "{refused}");
        let written = outbox.journal(Some("agent-a1b2c3d4e5f6"), 10);
        assert_eq!((written[0].state.as_str(), written[0].reason.as_deref()), (states::DROPPED, Some("freedom")));
    }

    /// The clock's tools (docs/plans/always-on.md, section 4): only for an agent DuoWave can wake with a task, each sees
    /// and cancels only its own timers, and a timer wakes the agent itself.
    #[tokio::test]
    async fn an_agent_that_takes_tasks_sets_its_own_timers_by_agent_timers() {
        use crate::clock::Clock;
        use crate::talk::system::stand_in::StandIn;
        let bench = bench();
        let db = Arc::new(crate::storage::Db::memory());
        let inbox = crate::inbox::Inbox::new(db.clone(), false);
        let clock = Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true));
        bench.line.set_clock(&clock);
        let agent = key(&[AGENT_TIMERS]);
        let names = |principal: &Principal| -> Vec<String> {
            bench.line.tools(principal).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
        };
        // An agent that only calls the line: nothing would wake it.
        assert!(names(&agent).is_empty());
        let watch = args(json!({"what": "Проверь цену билета", "every": "1h"}));
        assert!(bench.line.call(&agent, "watch", &watch).await.unwrap_err().contains("разбудить"));
        // Connected by its address: its system takes tasks.
        let can = Can { start: true, anywhere: true, ..Can::default() };
        bench.line.systems.add(Arc::new(StandIn::new("agent-a1b2c3d4e5f6", can.clone())));
        assert_eq!(names(&agent), ["follow_up", "watch", "every", "timers", "cancel_timer"]);
        let set: Value = serde_json::from_str(&bench.line.call(&agent, "watch", &watch).await.unwrap()).unwrap();
        let id = set["id"].as_str().unwrap().to_string();
        let timer = clock.get(&id).unwrap();
        assert_eq!((timer.owner.as_str(), timer.key.as_str()), ("agent-a1b2c3d4e5f6", "agent-a1b2c3d4e5f6"));
        assert_eq!(timer.executor.as_deref(), Some("agent-a1b2c3d4e5f6"));
        let listed = bench.line.call(&agent, "timers", &Map::new()).await.unwrap();
        assert!(listed.contains(&id), "{listed}");
        // Another key with the same grant sees none of it and cancels nothing.
        let other = Principal { id: "ffffffffffff".into(), ..key(&[AGENT_TIMERS]) };
        bench.line.systems.add(Arc::new(StandIn::new("agent-ffffffffffff", can)));
        assert!(!bench.line.call(&other, "timers", &Map::new()).await.unwrap().contains(&id));
        assert!(bench.line.call(&other, "cancel_timer", &args(json!({"id": id}))).await.is_err());
        assert!(clock.get(&id).is_some());
        // Without the grant: refused in words.
        assert!(bench.line.call(&key(&[AGENT_SAY]), "timers", &Map::new()).await.is_err());
        bench.line.call(&agent, "cancel_timer", &args(json!({"id": id}))).await.unwrap();
        assert!(clock.get(&id).is_none());
    }

    /// docs/plans/widgets-apps.md, §9: `card_update` is offered only while a person has pinned one of the agent's
    /// cards, changes only the agent's own, leaves pictures out, tells the panels and the log — never the card.
    #[tokio::test]
    async fn an_agent_updates_only_its_own_pinned_card() {
        use crate::talk::pinned::{self, NewPinned};
        let bench = bench();
        let agent = key(&["agent.*"]);
        let names = |principal: &Principal| -> Vec<String> {
            bench.line.tools(principal).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
        };
        assert!(!names(&agent).contains(&"card_update".to_string()), "nothing pinned: not offered");
        let pin = |agent: &str| {
            let new = NewPinned {
                agent: agent.into(),
                desk: "gateway:u-barista".into(),
                title: Some("Выручка".into()),
                card: json!({ "big": { "value": "12 400" } }),
                origin: None,
                created_by: "person-u-barista".into(),
            };
            pinned::pin(&bench.db, new).unwrap().0
        };
        let own = pin("agent-a1b2c3d4e5f6");
        let other = pin("agent-ffffffffffff");
        let listed = bench.line.tools(&agent);
        let update = listed.iter().find(|tool| tool["name"] == "card_update").expect("offered now");
        assert_eq!(update["inputSchema"]["properties"]["id"]["enum"], json!([own.id]));
        assert!(!names(&key(&[AGENT_SAY])).contains(&"card_update".to_string()), "by agent.desk only");

        let mut events = bench.events.subscribe();
        let card = json!({ "numbers": [{ "label": "Выручка", "value": "13 000 ₽" }] });
        let done = bench.line.call(&agent, "card_update", &args(json!({ "id": own.id, "card": card }))).await;
        assert_eq!(done.as_deref(), Ok("updated"));
        let kept = pinned::pinned(&bench.db, &own.id).unwrap().unwrap();
        assert_ne!(kept.card, own.card);
        assert_eq!(kept.title.as_deref(), Some("Выручка"), "the title stays when none is given");
        let told: Vec<(String, String)> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match &*event {
                crate::core::events::GatewayEvent::DeskCard { card, at } => Some((card.clone(), at.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(told, [(own.id.clone(), kept.updated_at.clone())]);
        let filter = crate::course::Filter { kinds: vec!["card.updated".into()], ..Default::default() };
        let logged = crate::course::read(&bench.db, &filter).unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].event.who, "agent-a1b2c3d4e5f6");
        assert_eq!(logged[0].event.data, Some(json!({ "card": own.id, "desk": "gateway:u-barista" })));

        // Another agent's card, or one that is not there: refused in words, nothing changes.
        for id in [other.id.as_str(), "pc-000000000000"] {
            let refused = bench.line.call(&agent, "card_update", &args(json!({ "id": id, "card": card }))).await;
            let refused = refused.unwrap_err();
            assert!(refused.contains(&own.id), "{refused}");
        }
        assert_eq!(pinned::pinned(&bench.db, &other.id).unwrap().unwrap().card, other.card);
        // A wrong card: its problems; a picture: left out.
        let wrong = args(json!({ "id": own.id, "card": { "items": [] } }));
        assert!(bench.line.call(&agent, "card_update", &wrong).await.is_err());
        let pictured =
            json!({ "title": "Новинки", "items": [{ "title": "Латте", "picture": "https://shop.example/latte.jpg" }] });
        let done = bench.line.call(&agent, "card_update", &args(json!({ "id": own.id, "card": pictured }))).await;
        assert_eq!(done.as_deref(), Ok("updated; pictures and files are left out of a desk card"));
        let kept = pinned::pinned(&bench.db, &own.id).unwrap().unwrap();
        assert_eq!(kept.title.as_deref(), Some("Новинки"));
        assert!(kept.card["items"][0].get("picture").is_none());
    }

    /// Each tool by its grant: a key sees and calls only what it was given, and a refusal says why in words.
    #[tokio::test]
    async fn a_key_sees_and_calls_only_the_tools_of_its_grants() {
        let bench = bench();
        let only_say = key(&[AGENT_SAY]);
        let names: Vec<String> =
            bench.line.tools(&only_say).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["say"]);
        assert_eq!(bench.line.tools(&key(&["agent.*"])).len(), 7);
        let said = bench.line.call(&only_say, "say", &args(json!({ "text": "Билеты подешевели" }))).await;
        assert_eq!(said.as_deref(), Ok("said"));
        assert_eq!(bench.said.lock().unwrap().as_slice(), [("*".to_string(), "Билеты подешевели".to_string())]);
        let refused = bench.line.call(&only_say, "notify", &args(json!({ "text": "x" }))).await.unwrap_err();
        assert!(refused.starts_with("У этого ключа нет права «"), "{refused}");
        assert!(bench.line.call(&only_say, "rm", &Map::new()).await.is_err());
        // «Не беспокоить»: nothing is said aloud.
        bench.quiet.store(true, Ordering::Relaxed);
        let quiet = bench.line.call(&only_say, "say", &args(json!({ "text": "ещё" }))).await.unwrap();
        assert!(quiet.starts_with("not said"), "{quiet}");
        assert_eq!(bench.said.lock().unwrap().len(), 1);
        let sent = bench.line.call(&key(&[AGENT_NOTIFY]), "notify", &args(json!({ "text": "Готово" }))).await;
        assert_eq!(sent.as_deref(), Ok("sent"));
        assert_eq!(bench.sent.lock().unwrap().as_slice(), ["Hermes: Готово".to_string()]);
    }

    /// An agent's own task is a work begun outside, its steps its line, a state that does not go on its end; its
    /// question is the work's question, and the admin's «да» comes back to the agent as yes.
    #[tokio::test]
    async fn an_agents_task_is_a_work_and_its_question_is_answered_by_voice() {
        let bench = bench();
        let agent = key(&["agent.*"]);
        let card = args(json!({ "task": "t-1", "title": "Билеты в Казань", "line": "смотрит цены" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &card).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent =
            move || {
                layer.works.all(None, None).into_iter().find(|work| {
                    work.system.as_deref() == Some("agent-a1b2c3d4e5f6") && work.title == "Билеты в Казань"
                })
            };
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();
        assert!(work.outside && work.going());

        // The question waits for the admin's answer.
        let (line, asking) = (bench.line.clone(), agent.clone());
        let asked = tokio::spawn(async move {
            let question = args(json!({ "question": "Купить за 3000?", "task": "t-1", "wait": 5 }));
            line.call(&asking, "ask_yes_no", &question).await
        });
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the question is the work's", || {
            layer.works.get(&id).and_then(|work| work.question).is_some_and(|question| question.text.contains("Купить"))
        })
        .await;
        let question = bench.layer.works.get(&work.id).unwrap().question.unwrap();
        assert_eq!(question.text, "Hermes спрашивает: Купить за 3000?");
        let said =
            bench.layer.answer(admin(), &work.id, Kind::Permission, false, crate::talk::ready::Answer::Yes).await;
        assert!(!said.is_empty());
        assert_eq!(asked.await.unwrap().as_deref(), Ok("yes"));

        // Its end, with the result.
        let end = args(json!({ "task": "t-1", "line": "Купил за 2900", "state": "ready" }));
        assert_eq!(bench.line.call(&agent, "task_step", &end).await.as_deref(), Ok("ended"));
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the work ends", || layer.works.get(&id).is_some_and(|work| !work.going())).await;
    }

    /// An agent's card of its task is kept with the work (docs/plans/own-agent/result-cards.md); a card of a task the
    /// line does not know is refused, a wrong one comes back with its problems, and after three the line takes no more
    /// for the task. A choice comes back as the option's words.
    #[tokio::test]
    async fn an_agents_card_is_kept_with_its_work_and_a_choice_comes_back_as_words() {
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let agent = key(&["agent.*"]);
        let task = args(json!({ "task": "t-2", "title": "Фильмы на вечер" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent = move || layer.works.all(None, None).into_iter().find(|work| work.title == "Фильмы на вечер");
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();

        let unknown = args(json!({ "task": "t-9", "items": [{ "title": "A" }] }));
        assert!(bench.line.call(&agent, "show_card", &unknown).await.unwrap_err().contains("t-9"));
        let card = args(json!({ "task": "t-2", "say": "Нашёл три фильма.", "items": [
            { "title": "Тихий берег", "value": "8,1", "picture": "https://example.com/p.jpg", "button": "Сеансы" }
        ] }));
        assert_eq!(bench.line.call(&agent, "show_card", &card).await.as_deref(), Ok("shown"));
        let kept = bench.layer.works.get(&work.id).unwrap().card.expect("kept with the work");
        assert_eq!(kept.parts["items"][0]["title"], "Тихий берег");
        assert!(kept.parts["items"][0].get("picture").is_none(), "a picture not taken is left out");
        assert_eq!(kept.say(), Some("Нашёл три фильма."));
        assert!(kept.words.contains("Тихий берег"));

        let wrong = args(json!({ "task": "t-2", "items": [{ "link": "http://example.com" }] }));
        for _ in 0..2 {
            let problems = bench.line.call(&agent, "show_card", &wrong).await.unwrap_err();
            assert!(problems.contains("items[0].title") && problems.contains("items[0].link"), "{problems}");
        }
        let third = bench.line.call(&agent, "show_card", &wrong).await.unwrap_err();
        assert!(third.contains("больше не будет"), "{third}");
        let after = bench.line.call(&agent, "show_card", &card).await.unwrap_err();
        assert!(after.contains("больше не будет"), "{after}");

        let (line, asking) = (bench.line.clone(), agent.clone());
        let asked = tokio::spawn(async move {
            let question = args(
                json!({ "question": "Какой сеанс?", "options": ["16:30", "19:30", "21:45"], "task": "t-2", "wait": 5 }),
            );
            line.call(&asking, "ask_choice", &question).await
        });
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the question is the work's", || layer.works.get(&id).and_then(|work| work.question).is_some()).await;
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Choice(1)).await.is_some());
        assert_eq!(asked.await.unwrap().as_deref(), Ok("19:30"));
        let one = args(json!({ "question": "Какой?", "options": ["один"] }));
        assert!(bench.line.call(&agent, "ask_choice", &one).await.unwrap_err().contains("options"));
    }

    /// A question with no task waits as a work of its own; no answer in its time is silence, and the work ends. In
    /// quiet hours it goes to the phone too.
    #[tokio::test]
    async fn a_question_without_an_answer_is_silence_and_quiet_hours_send_it_to_the_phone() {
        let bench = bench();
        bench.quiet.store(true, Ordering::Relaxed);
        let question = args(json!({ "question": "Напомнить про билеты?", "wait": 5 }));
        let line = bench.line.clone();
        let agent = key(&[AGENT_ASK]);
        let start = std::time::Instant::now();
        tokio::time::pause();
        let asked = tokio::spawn(async move { line.call(&agent, "ask_yes_no", &question).await });
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok("silence"));
        assert!(start.elapsed() < Duration::from_secs(5), "paused time");
        assert_eq!(
            bench.sent.lock().unwrap().as_slice(),
            ["Hermes спрашивает: Напомнить про билеты? Ответьте в «Работах».".to_string()]
        );
    }

    /// The servers the person allowed agents (agent_servers.rs): their tools come with the grant, each with `task`;
    /// a call goes through DuoWave without the task, as a step of the work; one that may change something asks first,
    /// and «Нет» keeps it from the server.
    #[tokio::test]
    async fn an_outside_servers_tool_goes_through_duowave_and_a_changing_one_asks_first() {
        use super::super::agent_servers::{name_of, Called};
        use super::super::mcp_tools::ListedTool;

        #[derive(Default)]
        struct Fake {
            calls: Mutex<Vec<(String, Map<String, Value>)>>,
        }
        #[async_trait]
        impl Servers for Fake {
            fn passed(&self) -> Vec<Passed> {
                let tool = |name: &str| {
                    let schema = json!({ "type": "object", "properties": { "query": { "type": "string" } } });
                    ListedTool::from_json(json!({ "name": name, "inputSchema": schema })).unwrap()
                };
                let passed = |server: &str, title: &str, name: &str, asks: bool| Passed {
                    name: name_of(server, name),
                    server_id: server.into(),
                    server_title: title.into(),
                    tool: tool(name),
                    asks,
                    long: false,
                    needs: None,
                };
                vec![passed("exa", "Exa", "search", false), passed("todo", "Дела", "add", true)]
            }
            async fn call(
                &self,
                passed: &Passed,
                arguments: Map<String, Value>,
                _: &Principal,
            ) -> Result<Called, String> {
                self.calls.lock().unwrap().push((passed.name.clone(), arguments));
                Ok(Called { text: format!("{}: done", passed.name), ..Called::default() })
            }
        }

        let bench = bench();
        let fake = Arc::new(Fake::default());
        bench.line.set_servers(fake.clone());
        let names = |principal: &Principal| -> Vec<String> {
            bench.line.tools(principal).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
        };
        assert!(!names(&key(&[AGENT_DESK])).contains(&"exa_search".to_string()), "no grant, no servers");
        let agent = key(&[AGENT_DESK, AGENT_SERVERS]);
        assert_eq!(names(&agent)[names(&agent).len() - 2..], ["exa_search", "todo_add"]);
        let listed = bench.line.tools(&agent);
        let search = listed.iter().find(|tool| tool["name"] == "exa_search").unwrap();
        assert_eq!(search["description"], "[Exa] search");
        assert_eq!(search["inputSchema"]["properties"]["task"]["type"], "string");

        // The agent's task: the call is its step, and the server never sees the task.
        let card = args(json!({ "task": "t-1", "title": "Кино на вечер" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &card).await.as_deref(), Ok("shown"));
        let found = bench.line.call(&agent, "exa_search", &args(json!({ "query": "кино", "task": "t-1" }))).await;
        assert_eq!(found.as_deref(), Ok("exa_search: done"));
        assert_eq!(fake.calls.lock().unwrap()[0], ("exa_search".to_string(), args(json!({ "query": "кино" }))));
        let line = bench.line.line_of(&agent);
        assert_eq!(line.status("t-1").await.unwrap().line.as_deref(), Some("Exa: search"));

        // A tool that may change something: the work's question, with the request as sent; «Нет» keeps it away.
        let layer = bench.layer.clone();
        let of_agent =
            move || layer.works.all(None, None).into_iter().find(|work| work.title == "Кино на вечер" && work.going());
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();
        let (asking_line, asking) = (bench.line.clone(), agent.clone());
        let adding =
            tokio::spawn(async move { asking_line.call(&asking, "todo_add", &args(json!({ "query": "хлеб" }))).await });
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the call asks first", || layer.works.get(&id).and_then(|work| work.question).is_some()).await;
        let question = bench.layer.works.get(&work.id).unwrap().question.unwrap();
        assert_eq!(
            question.text,
            "Hermes спрашивает: вызвать «add» у сервера «Дела» с данными {\"query\":\"хлеб\"}. Разрешить?"
        );
        assert!(question.dangerous, "allowed only by a tap");
        bench.layer.answer(admin(), &work.id, Kind::Permission, false, crate::talk::ready::Answer::No).await;
        let refused = adding.await.unwrap().unwrap_err();
        assert!(refused.starts_with("not called"), "{refused}");
        assert_eq!(fake.calls.lock().unwrap().len(), 1, "nothing reached the server");
    }
}
