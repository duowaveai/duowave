//! The contract «Система работ» (docs/plans/work-systems.md, «The contract»): what DuoWave asks of a system that leads
//! works by its own rules — our own runner (`duowave`), Claude Code run by hand, bb, T3 Code, an agent behind ACP.
//! Voice, the panel, the router and «Расход» know this contract only; each system stands behind it by a plug (ACP, a
//! command, MCP, events in) and its card.
//!
//! The rules (docs/plans/work-systems.md, «Rules for fitting in and for updates»): a system says what it can after
//! the handshake (`Can`), and every verb it cannot answers «cannot» by default, so a plug writes only what its system
//! does; the contract grows only by adding (a new verb is optional and has a flag); an unknown event arrives as
//! `Unknown` with its raw text; the messages are plain data, so they can travel as JSON over the home link.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::danger::Danger;

/// The contract's number: a card names the one it was written for.
pub const CONTRACT: u32 = 1;

/// Our own system's id: the works runner of the work folders.
pub const DUOWAVE: &str = "duowave";

/// The states of a work, one list for every system: each plug or card turns its system's words into these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemState {
    Queued,
    Working,
    /// A question waits for the person.
    WaitsPerson,
    /// A limit holds it (a plan's, a budget's, a provider's).
    WaitsLimit,
    Ready,
    Unfinished,
    Failed,
    Stopped,
    Interrupted,
}

impl SystemState {
    /// It goes on: queued, working, or waiting.
    pub fn going(self) -> bool {
        matches!(self, SystemState::Queued | SystemState::Working | SystemState::WaitsPerson | SystemState::WaitsLimit)
    }

    /// A system's own word for a state, as its card maps it; an unknown word is the nearest of the nine: working.
    pub fn parse(word: &str) -> SystemState {
        match word {
            "queued" => SystemState::Queued,
            "working" => SystemState::Working,
            "waits_person" => SystemState::WaitsPerson,
            "waits_limit" => SystemState::WaitsLimit,
            "ready" => SystemState::Ready,
            "unfinished" => SystemState::Unfinished,
            "failed" => SystemState::Failed,
            "stopped" => SystemState::Stopped,
            "interrupted" => SystemState::Interrupted,
            _ => SystemState::Working,
        }
    }
}

/// How exact a system's spend is: through our router or a key we keep (a deal), told by the system, or not at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spend {
    Exact,
    Told,
    #[default]
    None,
}

/// What a system can, after the handshake. Voice and the panel follow these: no `tell_now` — «Эта система вдогонку не
/// принимает», no `steps` — «как там» answers with the state and the time, no `stop` — «откройте её саму».
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Can {
    pub start: bool,
    pub list: bool,
    pub steps: bool,
    pub tell_now: bool,
    pub tell_after: bool,
    pub stop: bool,
    pub questions: bool,
    pub result: bool,
    pub artifacts: bool,
    pub spend: Spend,
    pub limit: bool,
    pub places: bool,
    pub setups: bool,
    pub ceiling: bool,
    pub open: bool,
    pub actions: bool,
    /// It takes a work with no work folder: an agent of its own, by its address (docs/plans/own-agent/first-version.md),
    /// not a coding agent in a folder. «Попроси Гермеса …» goes to it with no folder asked. A peer that does not know
    /// the flag sends none: no.
    #[serde(default)]
    pub anywhere: bool,
    /// It builds at the Workshop's bench (`/mcp/workshop`, docs/plans/widgets-apps.md, §10): a draft is its work.
    #[serde(default)]
    pub build: bool,
    /// It is built into the hub and has no computer of its own: the simple agent (docs/plans/agent-first.md, §5). It
    /// takes the tasks the home's order gives it, never a phrase «Распределитель» weighs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hub: bool,
    /// It is in «Кто берёт задачи» (docs/plans/agent-first.md, §4): the home's order may give it a task no one named.
    /// The built-in box and the simple agent always are; an agent linked by its address when the person turned on
    /// «Брать задачи»; a box on a Турбо is (its id has `@`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes: bool,
    /// Words to a work of it whose turn is over go on in the work's own session: the system finds the way itself, or
    /// says why there is none (docs/plans/agent-sessions.md). An agent of its own (`anywhere`) goes on by a new start
    /// after the ended work instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goes_on: bool,
    /// «Стоп» is taken at the work's next step: what runs now goes to its end (a session begun by hand hears it by a
    /// hook). The answer says so, and never «Остановлено» of a work that still goes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stops_next: bool,
    /// How «стоп» holds a work of it (docs/plans/continuous-talk-b9-fixes.md, layer 1), said by the system, never
    /// guessed from the rest. A peer that does not know the field sends none: it cannot hold.
    #[serde(default, skip_serializing_if = "Hold::cannot")]
    pub hold: Hold,
}

/// How a system's work is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hold {
    /// It cannot be held: «стоп» ends it.
    #[default]
    None,
    /// Its run is cut, and «продолжай» begins a new turn of the same work in the same talk, from the step it stood
    /// at: an agent that keeps its talk.
    Cut,
}

impl Hold {
    pub fn cannot(&self) -> bool {
        *self == Hold::None
    }
}

/// A system as people and the journal know it: its title, the names it is said by, its plug and the protocol agreed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub id: String,
    pub title: String,
    /// The names a person says it by, in the household's languages («бэбэ», «bb»).
    #[serde(default)]
    pub names: Vec<String>,
    /// Its title after «Передала …» when the title declines: «агенту». None — the title as it is («Claude Code»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// `runner` (ours), `acp`, `command`, `mcp`, `hooks`.
    pub plug: String,
    /// The protocol and its version agreed, when it has one: `ACP 2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    /// The system's own version, as it said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Its works run in the cloud, not in the home: a handoff to it asks first, the first time a folder's task and
    /// changes would leave the home (docs/plans/course-and-lessons.md, section 3).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cloud: bool,
}

/// Whether a system can take works now, and why not in words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemReady {
    pub ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl SystemReady {
    pub fn yes() -> SystemReady {
        SystemReady { ready: true, why: None }
    }

    pub fn no(why: impl Into<String>) -> SystemReady {
        SystemReady { ready: false, why: Some(why.into()) }
    }
}

/// Where a system can work: a bb project, a work folder, a session's folder. `path` matches it to a work folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// What a system can think with: an agent, a model, a preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub id: String,
    pub title: String,
}

/// A work asked of a system: the task in the person's words, where, on what, its title, a ceiling in dollars.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    pub task: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// The model of the work's set for this system, in its own words (stage 5): T3 Code's begins no work without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling_usd: Option<f64>,
    /// Who asked: the home's admin may, a guest may not (the layer checks it before).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    /// The work it follows: the system's id of an ended work whose talk this one goes on («вдогонку» after the end,
    /// for a system that can `tell_after` and works `anywhere`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The work's id in DuoWave (stage 2 of docs/plans/agent-first-decisions.md): the agent's tools name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    /// The language to answer and write what people see in, a code (`ru`, `en`): the work's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// When the person wanted it done, ms since the epoch: DuoWave holds the work until then, so it is due or near.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<u64>,
    /// Where to show the result: `chat`, `desk` or `speaker`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<String>,
    /// The folder the person named, by its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The plan of the work it goes on, for the agent's note (docs/plans/projects-board.md, §2), in English.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// The project the work is in: «the project» and «its folder» in the person's words mean this one (the hand check
    /// of 11.12, finding 29).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<StartProject>,
    /// The task's own folder by its name in the home folder's `Agent`, for one in no project. Not made yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_folder: Option<String>,
    /// What was said before the work: in the chat it was asked for in, and in its task.
    #[serde(default, skip_serializing_if = "Memory::is_empty")]
    pub memory: Memory,
    /// A build's way to the Workshop's bench: its address and the build's key. Never serialized, so never sent over
    /// the home link.
    #[serde(skip)]
    pub bench: Option<BenchLink>,
}

/// What a work's doer is told of what was said before it (talk/task_memory.rs): texts with their frames in English,
/// the words as they were said. A doer takes the parts it lacks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    /// The last words of the talk it was asked for in: what its own words may point at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// The task's whole talk, for a doer that holds nothing of the work this one goes on from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<String>,
    /// What was said in the task since that work, for a doer that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

impl Memory {
    pub fn is_empty(&self) -> bool {
        *self == Memory::default()
    }
}

/// A work's project as its system is told it: its title, and its folder's name in the home folder's `Projects`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartProject {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// How things are made in it, when the person chose (docs/plans/agent-first.md, §11): `desk` or `program`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<String>,
    /// What its other tasks made, the newest first, a line each (docs/plans/task-threads.md, section 4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made: Vec<String>,
    /// The folder the task had of its own in `Agent`: the task became this project, and its files are in the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// The Workshop's bench as a builder reaches it: the MCP server's address and the key it sends as `Bearer`.
#[derive(Clone, PartialEq, Eq)]
pub struct BenchLink {
    pub url: String,
    pub bearer: String,
}

impl std::fmt::Debug for BenchLink {
    /// The key stays out of logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BenchLink").field("url", &self.url).finish_non_exhaustive()
    }
}

/// A work as a system shows it: its id there, title, place, state and one line, when it last changed, and whether it
/// was begun outside DuoWave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    pub state: SystemState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// When it last changed, ms since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    #[serde(default)]
    pub outside: bool,
}

/// A work's state now: the state, one line, and how old the knowledge is (`at`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: SystemState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
}

/// What a work did, in order, from a cursor: plain lines, and the cursor to go on from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Steps {
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// When added words go in: into the going turn, or after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Now,
    After,
}

/// Why a system did not do what it was asked, in words people hear; `cannot` — it does not do this at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub why: String,
    #[serde(default)]
    pub cannot: bool,
    /// The system is not there now (an agent whose door does not answer): a task handed to the home's agent goes on
    /// to the next one of «Кто берёт задачи».
    #[serde(default)]
    pub away: bool,
}

impl Refusal {
    /// The system does not do this verb. The verb names it for the code's reader: the person reads only that this
    /// system does not do it, in their language (the English «the system has no «open»» showed in a Russian panel,
    /// 19.12).
    pub fn cannot(_verb: &str) -> Refusal {
        Refusal { why: crate::tr!(works::system_cannot), cannot: true, away: false }
    }

    pub fn because(why: impl Into<String>) -> Refusal {
        Refusal { why: why.into(), cannot: false, away: false }
    }

    /// Not there now: its door did not answer.
    pub fn away(why: impl Into<String>) -> Refusal {
        Refusal { why: why.into(), cannot: false, away: true }
    }
}

/// What a question of a system waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Expects {
    YesNo,
    Choice { options: Vec<String> },
    Free,
}

/// A question of a system to the person: a permission, a choice, free words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub text: String,
    pub expects: Expects,
    /// Marked dangerous: its yes counts by the one rule (`core::danger`), whoever asks.
    #[serde(default)]
    pub dangerous: bool,
    /// What kind of dangerous. None beside the mark: a computer of an earlier version sent it, held as the worst.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub danger: Option<Danger>,
    /// The sheet before the action (docs/plans/landing-chat-tasks.md §5): what is about to be done, its peek, its sum
    /// and the hub's facts, as the hub built it (`mcp/sheet.rs`). None: today's question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<serde_json::Value>,
    /// The system's own question about its task — a choice, words, a plain yes or no (an agent's `ask_choice`,
    /// `ask_yes_no` with no sheet) — not a request of rights: the work keeps it as `asked::Kind::Question` (the hand
    /// check of 11.12, finding 24). False: a permission, as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// The home's own question about what the system asked it to do (docs/plans/home-questions.md), put into the system's
    /// work: said as it is, never as the system's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
    /// How long the system itself waits for the answer, in ms: the person can give it this long. After it the system
    /// asks in a place of its own (Claude Code, in its terminal), goes on without them, or the hub keeps the question
    /// (`TalkLayer::hold_unanswered`). None: it did not say (`systems::ASK_FOR`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    /// The step it asks to let through, whole and word for word: a yes given after the wait lets the work's next try of
    /// this very step through, and no other (`TalkLayer::let_through`). None: such a yes is told in words only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// The system shows the question in a place of its own, where the person may sit: it is said aloud only when no
    /// answer came for this long, in ms (docs/plans/agent-sessions.md, decision 1). The panel and the phones show it at
    /// once. None: said at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aloud_after_ms: Option<u64>,
    /// The step it asks to allow, by its parts: the voice says what it does, not `text` (said_step.rs). None: `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<StepAsked>,
}

/// A step a program asks to run, as its hook tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepAsked {
    /// In the steps' words: `execute`, `edit`, `read`, `fetch`, …
    pub kind: String,
    /// The program's own name of the tool.
    pub tool: String,
    /// The whole command, the file's path or the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// The folder the program works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// What the program says the step is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl Question {
    /// What a yes to it would do, when that is dangerous.
    pub fn danger_of(&self) -> Option<Danger> {
        self.dangerous.then(|| self.danger.unwrap_or(Danger::Computer))
    }
}

/// The person's answer to a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Reply {
    Yes,
    No,
    Choice(usize),
    Free(String),
}

/// What a work left: a branch, a pull request, a file, a link, a text. Links, not copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Branch,
    PullRequest,
    File,
    Link,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub kind: ArtifactKind,
    pub title: String,
    /// Where it is: a branch's name, a URL, a path.
    pub at: String,
}

/// How far a task came, by the word of whoever did it (docs/plans/home-questions.md): the end of a run says only that
/// nothing more is done, not that what was asked is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HowFar {
    Done,
    Part,
    Not,
}

/// What came of a work: a summary, more of it for «подробнее», what it left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// How far it came. None: its doer did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_far: Option<HowFar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
}

/// How to show a work in the system itself: a command for a terminal, or an address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenIn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A tool a run used, in the words of the steps' journal (crates/duowave-pc/src/works/events.rs, `tool_name`): read,
/// edit, search, execute, fetch, think, other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolUse {
    pub tool: String,
    /// Its own name where the agent works: `web_search`.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// What it was used for when that is no file and no command: the words looked for, an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl ToolUse {
    /// The step in a line, as the steps of a folder's work are written: `execute npm test`.
    pub fn line(&self) -> String {
        match self.command.as_ref().or(self.path.as_ref()).or(self.title.as_ref()) {
            Some(what) => format!("{} {what}", self.tool),
            None => self.tool.clone(),
        }
    }
}

/// What a system tells by itself about one of its works.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SystemEvent {
    /// A work began, here or outside.
    Began { seen: Seen },
    /// Its state changed.
    State { work: String, state: SystemState, line: Option<String> },
    /// A step of it, in a line.
    Step { work: String, line: String },
    /// It asks the person.
    Asks { work: String, question: Question },
    /// Its question was answered in the system itself, or is no more: nobody waits for an answer here.
    Answered { work: String, ask: String },
    /// What it spent so far, in millionths of a dollar, and how exact that is.
    Spent { work: String, usd_micro: u64, mark: Spend },
    /// A limit holds it: until when, if said. `account`: the limit is the home's account at DuoWave, whose use it is
    /// (docs/plans/cloud-subscription.md, stage 3). The work then asks what to do.
    Limit {
        work: String,
        until: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<crate::core::account::Use>,
    },
    /// It left something.
    Left { work: String, artifact: Artifact },
    /// It ended: how, and what came of it.
    Ended { work: String, state: SystemState, outcome: Outcome },
    /// A question with a sheet ended (docs/plans/landing-chat-tasks.md §7): its outcome's first word, the hub's
    /// (`talk::sheet::Word`), and the error's line when the step failed.
    Settled {
        work: String,
        ask: String,
        word: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// The agent's tail of its last answered sheet («ряд 7, места 8 и 9»), at most 80 characters.
    Tail { work: String, text: String },
    /// The agent's plan of the work, whole (docs/plans/projects-board.md, §2): `task_plan`.
    Plan {
        work: String,
        entries: Vec<super::plans::PlanEntry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sub: Option<String>,
        /// The harness's own plan (our runner's agent), not the agent's tool.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        own: bool,
    },
    /// It took in the person's words added on the way: every one said so far was read (an agent's turn read them as
    /// its next message; docs/plans/continuous-talk-b9-fixes.md, layer 3). The work's plan then places them.
    Read { work: String },
    /// Its run used a tool, or was not let to: a step for those who read how the work went. It says nothing of how
    /// the work stands. `line`: what the work is at now, when the tool has a name for people.
    Used {
        work: String,
        used: ToolUse,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        refused: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<String>,
    },
    /// What it does at this moment, for the one line of its row (docs/plans/chat-flow.md, section 1). State, not
    /// history: it is written nowhere. None: nothing is known of it any more.
    Doing { work: String, doing: Option<crate::door::Doing> },
    /// Anything else, as it came: counted, never acted on.
    Unknown { work: Option<String>, raw: String },
}

impl SystemEvent {
    /// Whether it tells the work goes on — a step, its plan, a question, a limit, the tail of a sheet, a state of going
    /// on — rather than its start, its end, or what it came to (spent, left, a question settled). A work whose record
    /// ended takes none of these (`SystemExecutor::heard`): its run may not have heard the stop yet.
    pub fn goes_on(&self) -> bool {
        match self {
            SystemEvent::Step { .. }
            | SystemEvent::Plan { .. }
            | SystemEvent::Asks { .. }
            | SystemEvent::Limit { .. }
            | SystemEvent::Tail { .. } => true,
            SystemEvent::State { state, .. } => state.going(),
            SystemEvent::Began { .. }
            | SystemEvent::Spent { .. }
            | SystemEvent::Left { .. }
            | SystemEvent::Ended { .. }
            | SystemEvent::Settled { .. }
            | SystemEvent::Answered { .. }
            | SystemEvent::Read { .. }
            | SystemEvent::Used { .. }
            | SystemEvent::Doing { .. }
            | SystemEvent::Unknown { .. } => false,
        }
    }

    /// Its name in the events' stream (`event`), for the log.
    pub fn name(&self) -> &'static str {
        match self {
            SystemEvent::Began { .. } => "began",
            SystemEvent::State { .. } => "state",
            SystemEvent::Step { .. } => "step",
            SystemEvent::Asks { .. } => "asks",
            SystemEvent::Answered { .. } => "answered",
            SystemEvent::Spent { .. } => "spent",
            SystemEvent::Limit { .. } => "limit",
            SystemEvent::Left { .. } => "left",
            SystemEvent::Ended { .. } => "ended",
            SystemEvent::Settled { .. } => "settled",
            SystemEvent::Tail { .. } => "tail",
            SystemEvent::Plan { .. } => "plan",
            SystemEvent::Read { .. } => "read",
            SystemEvent::Used { .. } => "used",
            SystemEvent::Doing { .. } => "doing",
            SystemEvent::Unknown { .. } => "unknown",
        }
    }

    /// The work it is about.
    pub fn work(&self) -> Option<&str> {
        match self {
            SystemEvent::Began { seen } => Some(&seen.id),
            SystemEvent::State { work, .. }
            | SystemEvent::Step { work, .. }
            | SystemEvent::Asks { work, .. }
            | SystemEvent::Answered { work, .. }
            | SystemEvent::Spent { work, .. }
            | SystemEvent::Limit { work, .. }
            | SystemEvent::Left { work, .. }
            | SystemEvent::Ended { work, .. }
            | SystemEvent::Settled { work, .. }
            | SystemEvent::Tail { work, .. }
            | SystemEvent::Plan { work, .. }
            | SystemEvent::Used { work, .. }
            | SystemEvent::Doing { work, .. }
            | SystemEvent::Read { work } => Some(work),
            SystemEvent::Unknown { work, .. } => work.as_deref(),
        }
    }
}

/// Where a system's events go: its id and the event.
pub type SystemListener = Arc<dyn Fn(&str, SystemEvent) + Send + Sync>;

/// A system that leads works by its own rules. Every verb but `ready` answers «cannot» unless the system has it;
/// `can` says which it has.
#[async_trait]
pub trait WorkSystem: Send + Sync {
    /// The card's id; `duowave` is ours.
    fn id(&self) -> String;
    fn about(&self) -> About;
    async fn ready(&self) -> SystemReady;
    /// A quick look, with nothing run, whether it can be asked now (its program is there): what a question offers
    /// only possible answers by. `ready` is the full answer.
    fn present(&self) -> bool {
        true
    }
    fn can(&self) -> Can;
    async fn places(&self) -> Vec<Place> {
        Vec::new()
    }
    async fn setups(&self) -> Vec<Setup> {
        Vec::new()
    }
    async fn start(&self, _start: Start) -> Result<Seen, Refusal> {
        Err(Refusal::cannot("start"))
    }
    async fn list(&self) -> Vec<Seen> {
        Vec::new()
    }
    async fn status(&self, _work: &str) -> Option<Status> {
        None
    }
    async fn steps(&self, _work: &str, _after: Option<&str>) -> Steps {
        Steps::default()
    }
    async fn tell(&self, _work: &str, _text: &str, _when: When) -> Result<(), Refusal> {
        Err(Refusal::cannot("tell"))
    }
    /// Whether this work takes words now, asked with nothing run: what `can` says of the system, unless the system
    /// knows better of one work (a session it only watches, the re-check of 11.12, N44: «Этой сессии Claude Code
    /// DuoWave не слышит.»). A work that takes none is no place for words: the phrase goes where it would go without
    /// it.
    fn takes_words(&self, _work: &str) -> bool {
        let can = self.can();
        can.tell_now || can.tell_after
    }
    /// Why this work takes no words, for the person who said them in its own talk; none — the system has no words for it.
    fn why_no_words(&self, _work: &str) -> Option<String> {
        None
    }
    /// Whether words told to this going work now reach its doer at its next step (`When::Now`), rather than after
    /// its turn ends (`When::After`): what `can` says of the system, unless the system knows better of one work (an
    /// agent that thinks through DuoWave's model door reads them with its next model call, М3 of
    /// docs/plans/continuous-talk-b9-fixes.md). The person's receipt says which.
    fn tells_now(&self, _work: &str) -> bool {
        self.can().tell_now
    }
    async fn stop(&self, _work: &str) -> Result<(), Refusal> {
        Err(Refusal::cannot("stop"))
    }
    async fn questions(&self, _work: &str) -> Vec<Question> {
        Vec::new()
    }
    async fn answer(&self, _work: &str, _question: &str, _reply: Reply) -> Result<(), Refusal> {
        Err(Refusal::cannot("answer"))
    }
    async fn result(&self, _work: &str) -> Option<Outcome> {
        None
    }
    fn open(&self, _work: &str) -> Option<OpenIn> {
        None
    }
    /// «Открой»: show the work in the system itself, by its `open` command run where the system lives.
    async fn show(&self, _work: &str) -> Result<(), Refusal> {
        Err(Refusal::cannot("open"))
    }
    async fn act(&self, _work: &str, _action: &str, _args: Value) -> Result<Value, Refusal> {
        Err(Refusal::cannot("act"))
    }
    /// Its events from now on; once, when it joins the registry.
    fn listen(&self, _events: SystemListener) {}
}

/// The tools of MCP servers, for a plug that leads a system through MCP (docs/plans/work-systems.md, «Plugs», 3): a
/// server as a card names it, by its id or its title.
#[async_trait]
pub trait McpCaller: Send + Sync {
    /// The server is on and connected now.
    fn on_line(&self, server: &str) -> bool;
    /// A tool's answer as JSON: its structured content, else its text read as JSON, else the text; an error in words.
    async fn call(&self, server: &str, tool: &str, args: serde_json::Map<String, Value>) -> Result<Value, String>;
}

/// The conformance kit (rule 7): what a system must do to stand behind the contract. A task is started only when the
/// system can start and `task` is given; a work started is stopped again when it can stop. The problems found, in
/// words; none — it passes.
pub async fn check(system: &dyn WorkSystem, task: Option<&str>) -> Vec<String> {
    let mut problems = Vec::new();
    let id = system.id();
    if id.trim().is_empty() {
        problems.push("no id".to_string());
    }
    let about = system.about();
    if about.id != id {
        problems.push(format!("about.id «{}» is not the id «{id}»", about.id));
    }
    if about.title.trim().is_empty() {
        problems.push("no title".into());
    }
    if about.plug.trim().is_empty() {
        problems.push("no plug".into());
    }
    let can = system.can();
    if !can.start && !can.list {
        problems.push("neither start nor list".into());
    }
    let ready = system.ready().await;
    if !ready.ready && ready.why.as_deref().is_none_or(|why| why.trim().is_empty()) {
        problems.push("not ready, and no words why".into());
    }
    // A verb it says it has not answers «cannot».
    let unknown = "no-such-work";
    if !can.tell_now && !can.tell_after {
        if let Err(refusal) = system.tell(unknown, "x", When::Now).await {
            if !refusal.cannot {
                problems.push("tell: no flag, yet not «cannot»".into());
            }
        } else {
            problems.push("tell: no flag, yet it took words".into());
        }
    }
    if !can.stop && system.stop(unknown).await.is_ok() {
        problems.push("stop: no flag, yet it stopped".into());
    }
    if can.stop && system.stop(unknown).await.is_ok() {
        problems.push("stop: an unknown work «stopped»".into());
    }
    if !can.places && !system.places().await.is_empty() {
        problems.push("places: no flag, yet places".into());
    }
    if can.list {
        for seen in system.list().await {
            if seen.id.trim().is_empty() {
                problems.push("list: a work without an id".into());
            }
        }
    }
    if let (true, Some(task), true) = (can.start, task, ready.ready) {
        let place = system.places().await.into_iter().next().map(|place| place.id);
        match system.start(Start { task: task.into(), place, ..Start::default() }).await {
            Ok(seen) => {
                if seen.id.trim().is_empty() {
                    problems.push("start: no id".into());
                }
                if seen.outside {
                    problems.push("start: a work begun here is marked outside".into());
                }
                if system.status(&seen.id).await.is_none() {
                    problems.push("status: no state of the work just started".into());
                }
                if can.stop {
                    if let Err(refusal) = system.stop(&seen.id).await {
                        problems.push(format!("stop: {}", refusal.why));
                    }
                }
            }
            Err(refusal) => problems.push(format!("start: {}", refusal.why)),
        }
    }
    problems
}

/// A system for tests (feature `testing`): in memory, its flags as given; a work started goes on until stopped or
/// ended by `end`.
#[cfg(any(test, feature = "testing"))]
pub mod stand_in {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    pub struct StandIn {
        pub id: String,
        /// Its name for people; none: `Stand-in <id>`.
        pub title: Option<String>,
        pub can: Can,
        pub ready: bool,
        /// Away for a while: not present, as a box whose machine stopped.
        pub away: std::sync::atomic::AtomicBool,
        /// Its door does not answer a start, though it was seen there a moment ago.
        pub shut: std::sync::atomic::AtomicBool,
        /// Its title after «Передала …» (About::to).
        pub to: Option<String>,
        /// Its works run in the cloud (About::cloud).
        pub cloud: bool,
        works: Mutex<HashMap<String, (Seen, Vec<String>)>>,
        /// The works it only watches: begun by hand where it does not hear them, they take no words.
        watched: Mutex<std::collections::HashSet<String>>,
        listeners: Mutex<Vec<SystemListener>>,
        next: Mutex<u32>,
        replies: Mutex<Vec<(String, Reply)>>,
        /// The tasks its works began with, in their order.
        tasks: Mutex<Vec<String>>,
        /// The whole starts, in their order.
        starts: Mutex<Vec<Start>>,
        /// How long it takes to answer a start.
        answers_in: Mutex<std::time::Duration>,
        /// Its next runs are over, with these words, before their starts are answered.
        over_with: Mutex<Option<String>>,
    }

    impl StandIn {
        pub fn new(id: &str, can: Can) -> StandIn {
            StandIn {
                id: id.into(),
                title: None,
                can,
                ready: true,
                away: std::sync::atomic::AtomicBool::new(false),
                shut: std::sync::atomic::AtomicBool::new(false),
                to: None,
                cloud: false,
                works: Mutex::new(HashMap::new()),
                watched: Mutex::new(std::collections::HashSet::new()),
                listeners: Mutex::new(Vec::new()),
                next: Mutex::new(0),
                replies: Mutex::new(Vec::new()),
                tasks: Mutex::new(Vec::new()),
                starts: Mutex::new(Vec::new()),
                answers_in: Mutex::new(std::time::Duration::ZERO),
                over_with: Mutex::new(None),
            }
        }

        /// It answers a start only after this long.
        pub fn start_after(&self, wait: std::time::Duration) {
            *self.answers_in.lock().unwrap() = wait;
        }

        /// A run from now on is over with these words before its start is answered.
        pub fn end_at_once(&self, words: &str) {
            *self.over_with.lock().unwrap() = Some(words.to_string());
        }

        /// Everything it can.
        pub fn full(id: &str) -> StandIn {
            let can = Can {
                start: true,
                list: true,
                steps: true,
                tell_now: true,
                tell_after: true,
                stop: true,
                questions: true,
                result: true,
                places: true,
                open: true,
                ..Can::default()
            };
            StandIn::new(id, can)
        }

        pub fn tell_all(&self, event: SystemEvent) {
            let listeners: Vec<SystemListener> = self.listeners.lock().unwrap().clone();
            for listener in listeners {
                listener(&self.id, event.clone());
            }
        }

        /// A work begun in the system by hand: told as begun outside.
        pub fn begin_outside(&self, title: &str) -> String {
            let id = self.next_id();
            let seen = Seen {
                id: id.clone(),
                title: title.into(),
                place: Some("p1".into()),
                state: SystemState::Working,
                line: None,
                at: None,
                outside: true,
            };
            self.works.lock().unwrap().insert(id.clone(), (seen.clone(), Vec::new()));
            self.tell_all(SystemEvent::Began { seen });
            id
        }

        /// The same, a work it only watches: it takes no words (a Claude Code session its hooks do not hear).
        pub fn begin_watched(&self, title: &str) -> String {
            let id = self.begin_outside(title);
            self.watched.lock().unwrap().insert(id.clone());
            id
        }

        /// How its list shows it from now on, told to nobody.
        pub fn lists(&self, work: &str, state: SystemState, line: Option<&str>) {
            if let Some((seen, _)) = self.works.lock().unwrap().get_mut(work) {
                (seen.state, seen.line) = (state, line.map(str::to_string));
            }
        }

        /// A session run by hand works again, its next turn, and tells nobody: only a list shows it.
        pub fn busy_again(&self, work: &str) {
            if let Some((seen, _)) = self.works.lock().unwrap().get_mut(work) {
                seen.state = SystemState::Working;
            }
        }

        /// The work ends: told, with a summary.
        pub fn end(&self, work: &str, state: SystemState, summary: &str) {
            if let Some((seen, _)) = self.works.lock().unwrap().get_mut(work) {
                seen.state = state;
                seen.line = Some(summary.into());
            }
            let outcome = Outcome { summary: Some(summary.into()), ..Outcome::default() };
            self.tell_all(SystemEvent::Ended { work: work.into(), state, outcome });
        }

        /// A step of a work, in a line, as the system tells it.
        pub fn step(&self, work: &str, line: &str) {
            self.tell_all(SystemEvent::Step { work: work.into(), line: line.into() });
        }

        /// A limit holds a work.
        pub fn limit(&self, work: &str, until: Option<u64>) {
            self.tell_all(SystemEvent::Limit { work: work.into(), until, account: None });
        }

        /// The system asks the person about a work.
        pub fn asks(&self, work: &str, question: Question) {
            self.tell_all(SystemEvent::Asks { work: work.into(), question });
        }

        /// The same, a question of rights, dangerous or not. Its id.
        pub fn ask(&self, work: &str, text: &str, dangerous: bool) -> String {
            let id = format!("q-{}", self.next_id());
            let question = Question {
                id: id.clone(),
                text: text.into(),
                expects: Expects::YesNo,
                dangerous,
                danger: dangerous.then_some(Danger::Outside),
                sheet: None,
                own: false,
                wait_ms: None,
                step: None,
                aloud_after_ms: None,
                home: false,
                about: None,
            };
            self.asks(work, question);
            id
        }

        /// The system asks to let a step through and waits this long for the answer: a gate with the hub's sheet. Its
        /// id.
        pub fn ask_step(&self, work: &str, step: &str, wait: std::time::Duration) -> String {
            let id = format!("q-{}", self.next_id());
            let question = Question {
                id: id.clone(),
                text: step.into(),
                expects: Expects::YesNo,
                dangerous: true,
                danger: Some(Danger::Command),
                sheet: Some(serde_json::json!({ "head": step, "code": step })),
                own: false,
                wait_ms: Some(wait.as_millis() as u64),
                step: Some(step.into()),
                aloud_after_ms: None,
                home: false,
                about: None,
            };
            self.asks(work, question);
            id
        }

        /// The system asks its own question about its task: a choice or words (an agent's `ask_choice`). Its id.
        pub fn ask_own(&self, work: &str, text: &str, expects: Expects) -> String {
            let id = format!("q-{}", self.next_id());
            let question = Question {
                id: id.clone(),
                text: text.into(),
                expects,
                dangerous: false,
                danger: None,
                sheet: None,
                own: true,
                wait_ms: None,
                step: None,
                aloud_after_ms: None,
                home: false,
                about: None,
            };
            self.asks(work, question);
            id
        }

        /// A question's sheet ended in the system, with the word of how (`talk/sheet.rs`, `Word`).
        pub fn settled(&self, work: &str, ask: &str, word: &str) {
            let (work, ask, word) = (work.to_string(), ask.to_string(), word.to_string());
            self.tell_all(SystemEvent::Settled { work, ask, word, error: None });
        }

        /// What came of the step its last answered sheet let through, in the agent's words.
        pub fn tail(&self, work: &str, text: &str) {
            self.tell_all(SystemEvent::Tail { work: work.into(), text: text.into() });
        }

        /// The answers it got, by question.
        pub fn replies(&self) -> Vec<(String, Reply)> {
            self.replies.lock().unwrap().clone()
        }

        /// The tasks its works began with, in their order.
        pub fn tasks(&self) -> Vec<String> {
            self.tasks.lock().unwrap().clone()
        }

        /// The starts its works began with, every field, in their order.
        pub fn starts(&self) -> Vec<Start> {
            self.starts.lock().unwrap().clone()
        }

        /// How a work of it stands.
        pub fn state_of(&self, work: &str) -> Option<SystemState> {
            self.works.lock().unwrap().get(work).map(|(seen, _)| seen.state)
        }

        /// What was told to a work.
        pub fn told(&self, work: &str) -> Vec<String> {
            self.works.lock().unwrap().get(work).map(|(_, told)| told.clone()).unwrap_or_default()
        }

        fn next_id(&self) -> String {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            format!("w{}", *next)
        }
    }

    #[async_trait]
    impl WorkSystem for StandIn {
        fn id(&self) -> String {
            self.id.clone()
        }

        fn about(&self) -> About {
            About {
                id: self.id.clone(),
                title: self.title.clone().unwrap_or_else(|| format!("Stand-in {}", self.id)),
                names: vec![self.id.clone()],
                to: self.to.clone(),
                plug: "stand-in".into(),
                protocol: None,
                version: Some("1.0.0".into()),
                cloud: self.cloud,
            }
        }

        async fn ready(&self) -> SystemReady {
            if self.ready {
                SystemReady::yes()
            } else {
                SystemReady::no("the stand-in is off")
            }
        }

        fn present(&self) -> bool {
            self.ready && !self.away.load(std::sync::atomic::Ordering::Relaxed)
        }

        fn can(&self) -> Can {
            self.can.clone()
        }

        async fn places(&self) -> Vec<Place> {
            if !self.can.places {
                return Vec::new();
            }
            vec![Place { id: "p1".into(), title: "Сайт".into(), path: Some("/work/site".into()) }]
        }

        async fn start(&self, start: Start) -> Result<Seen, Refusal> {
            if !self.can.start {
                return Err(Refusal::cannot("start"));
            }
            let wait = *self.answers_in.lock().unwrap();
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
            if self.shut.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(Refusal::away("the stand-in does not answer"));
            }
            let id = self.next_id();
            self.tasks.lock().unwrap().push(start.task.clone());
            self.starts.lock().unwrap().push(start.clone());
            let seen = Seen {
                id: id.clone(),
                title: start.title.unwrap_or_else(|| start.task.clone()),
                place: start.place,
                state: SystemState::Working,
                line: None,
                at: None,
                outside: false,
            };
            self.works.lock().unwrap().insert(id, (seen.clone(), Vec::new()));
            self.tell_all(SystemEvent::Began { seen: seen.clone() });
            let over = self.over_with.lock().unwrap().clone();
            if let Some(words) = over {
                self.end(&seen.id, SystemState::Ready, &words);
            }
            Ok(seen)
        }

        async fn list(&self) -> Vec<Seen> {
            if !self.can.list {
                return Vec::new();
            }
            self.works.lock().unwrap().values().map(|(seen, _)| seen.clone()).collect()
        }

        async fn status(&self, work: &str) -> Option<Status> {
            let works = self.works.lock().unwrap();
            let (seen, _) = works.get(work)?;
            Some(Status { state: seen.state, line: seen.line.clone(), at: seen.at })
        }

        async fn tell(&self, work: &str, text: &str, when: When) -> Result<(), Refusal> {
            let able = match when {
                When::Now => self.can.tell_now,
                When::After => self.can.tell_after,
            };
            if !able {
                return Err(Refusal::cannot("tell"));
            }
            if self.watched.lock().unwrap().contains(work) {
                return Err(Refusal::because("this session is not heard"));
            }
            let mut works = self.works.lock().unwrap();
            let Some((_, told)) = works.get_mut(work) else { return Err(Refusal::because("no such work")) };
            told.push(text.into());
            Ok(())
        }

        fn why_no_words(&self, work: &str) -> Option<String> {
            self.watched.lock().unwrap().contains(work).then(|| "Этот сеанс не слышит DuoWave.".to_string())
        }

        fn takes_words(&self, work: &str) -> bool {
            (self.can.tell_now || self.can.tell_after) && !self.watched.lock().unwrap().contains(work)
        }

        async fn stop(&self, work: &str) -> Result<(), Refusal> {
            if !self.can.stop {
                return Err(Refusal::cannot("stop"));
            }
            let known = self.works.lock().unwrap().contains_key(work);
            if !known {
                return Err(Refusal::because("no such work"));
            }
            self.end(work, SystemState::Stopped, "stopped");
            Ok(())
        }

        async fn answer(&self, _work: &str, question: &str, reply: Reply) -> Result<(), Refusal> {
            if !self.can.questions {
                return Err(Refusal::cannot("answer"));
            }
            self.replies.lock().unwrap().push((question.into(), reply));
            Ok(())
        }

        async fn result(&self, work: &str) -> Option<Outcome> {
            let works = self.works.lock().unwrap();
            let (seen, _) = works.get(work)?;
            Some(Outcome { summary: seen.line.clone(), ..Outcome::default() })
        }

        fn open(&self, work: &str) -> Option<OpenIn> {
            self.can.open.then(|| OpenIn { command: Some(format!("stand-in open {work}")), url: None })
        }

        async fn show(&self, work: &str) -> Result<(), Refusal> {
            if !self.can.open || !self.works.lock().unwrap().contains_key(work) {
                return Err(Refusal::cannot("open"));
            }
            Ok(())
        }

        fn listen(&self, events: SystemListener) {
            self.listeners.lock().unwrap().push(events);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stand_in::StandIn;
    use super::*;

    #[tokio::test]
    async fn the_stand_in_passes_the_contract_full_or_bare() {
        assert_eq!(check(&StandIn::full("bb"), Some("поправь опечатку")).await, Vec::<String>::new());
        // A system that only lists its works (Claude Code by hand): nothing it cannot is asked of it.
        let lists = StandIn::new("claude-code", Can { list: true, ..Can::default() });
        assert_eq!(check(&lists, Some("поправь опечатку")).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_kit_finds_what_a_system_gets_wrong() {
        let mut off = StandIn::new("off", Can::default());
        off.ready = false;
        let problems = check(&off, None).await;
        assert!(problems.iter().any(|problem| problem.contains("neither start nor list")), "{problems:?}");
    }

    #[test]
    fn states_are_plain_data_and_unknown_words_are_working() {
        assert_eq!(serde_json::to_value(SystemState::WaitsPerson).unwrap(), "waits_person");
        assert_eq!(SystemState::parse("active"), SystemState::Working);
        assert!(SystemState::WaitsLimit.going() && !SystemState::Ready.going());
        let event = SystemEvent::Ended {
            work: "w1".into(),
            state: SystemState::Ready,
            outcome: Outcome { summary: Some("готово".into()), ..Outcome::default() },
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["event"], "ended");
        assert_eq!(serde_json::from_value::<SystemEvent>(json).unwrap(), event);
        assert_eq!(serde_json::to_value(Reply::Choice(2)).unwrap(), serde_json::json!({"kind": "choice", "value": 2}));
    }
}
