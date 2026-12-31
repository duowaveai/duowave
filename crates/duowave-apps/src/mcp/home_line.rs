//! `/mcp/home` (docs/plans/own-agent.md, stage 1; docs/plans/work-systems.md, «Plugs», 4: the second entry of events
//! in): DuoWave's own MCP server for an agent or a work system on this computer. JSON-RPC over HTTP, one answer to one
//! message, as `/mcp/plugins`. Tools: `say`, `ask_yes_no`, `ask_choice`, `notify`, `desk_card`, `task_step`,
//! `task_plan` (the task's plan, docs/plans/projects-board.md §2), `show_card`, each by a grant of the caller's `vgw_`
//! key (`agent.say`, `agent.ask`, `agent.notify`, `agent.desk`), checked in the gateway on every call; a refusal comes
//! back in words.
//!
//! The clock's tools (docs/plans/always-on.md, section 4): `follow_up`, `watch`, `every`, `timers`, `change_timer`,
//! `cancel_timer` by `agent.timers`, for an agent that takes tasks (connected by its address): a timer that comes is its
//! task (talk/agent_events.rs). It sees, changes and cancels only its own timers.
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

use std::collections::{HashMap, HashSet};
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
use crate::core::danger::Danger;
use crate::core::identity::permissions::{
    title_of, AGENT_APPS, AGENT_ASK, AGENT_DESK, AGENT_MEMORY, AGENT_NOTIFY, AGENT_SAY, AGENT_SERVERS, AGENT_SKILLS,
    AGENT_TIMERS,
};
use crate::core::identity::Principal;
use crate::door::{Doing, DoingKind, Urgency};
use crate::outbox::{sources, Channel, NewItem, Outbox, Why};
use crate::platform::http::{ApiError, Body, Caller, Provides, RouteState, Uses};
use crate::talk::system::{
    About, Can, Expects, HowFar, Outcome, Question, Refusal, Reply, Seen, Status, SystemEvent, SystemListener,
    SystemReady, SystemState, ToolUse, WorkSystem,
};
use crate::talk::systems::Systems;
use crate::talk::TalkLayer;

use super::agent_cards::{self, Media, Source, REFUSALS_MAX};
use super::agent_servers::{Passed, Servers};
use super::{agent_files, agent_hears, agent_marks, agent_pages};

pub const PATH: &str = "/mcp/home";
/// How long one call of the line waits on the person at most: a question's call when the agent does not say, and a
/// gate's «Разрешить?» before it counts as refused (the hand check of 11.12, finding 24: a minute was short for a typed
/// chat). The hub's own choice; the time it gives a harness for a call follows from it (`AGENT_CALL`).
pub(super) const ON_PERSON: Duration = Duration::from_secs(300);
/// What a harness spends on one call beside the line's wait: starting its client (`freehand mcp call` is a process of
/// its own), the MCP handshake, the answer's way back through the machine's door.
pub(super) const CALL_SLACK: Duration = Duration::from_secs(20);
/// The time DuoWave gives one call of its line in the harness of an agent it runs, the built-in agent's boxes: the
/// longest wait on the person and the slack. DuoWave writes it into that harness's settings — FreeHand's
/// `bash_timeout_s` (agent-box/light/door.py, from `DUOWAVE_CALL_S` in the box's managed .env) and Hermes's `timeout`
/// of the line's server (own_agent/config.rs) — so such a harness gives up on a call only after the line has answered
/// it, and every wait of a call here follows from the same number (`Harness`). The line once copied FreeHand's own
/// default instead: a harness with another one cut the call, and its agent asked again (the re-check of 11.12, N38).
pub const AGENT_CALL: Duration = Duration::from_secs(ON_PERSON.as_secs() + CALL_SLACK.as_secs());
/// How long the call of a question that stays open waits when its agent's harness is one DuoWave does not know (an
/// agent connected by hand): short, so it ends inside whatever limit that harness has. A person who answers at once is
/// heard in the call; a later answer comes into the task as their words (finding 24), so a short call loses nothing.
const OPEN_SHORT: Duration = Duration::from_secs(30);
/// While a call waits, a comment line this often on its stream (`answer_of`): a harness's client that gives up on a
/// silent connection (FreeHand's `freehand mcp call`) keeps it, so the only limit of a call is the one in `Harness`.
/// As often as the model door writes its own (agent_model.rs).
const KEEPALIVE: Duration = super::agent_model::KEEPALIVE;

/// How long the harness of a line's agent lets one call of the line run, as DuoWave knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harness {
    /// The hub calls the line itself (the simple agent): nothing cuts a call.
    Hub,
    /// Known: DuoWave set it, for the agents it runs (`AGENT_CALL`).
    Known(Duration),
    /// An agent connected by hand, or a key with no agent: its harness's limit is not DuoWave's to guess.
    Unknown,
}

impl Harness {
    /// The longest a call of a question that stays open with the person waits: it answers inside its harness's limit,
    /// so the harness never gives up on it and asks again.
    fn open_wait(self) -> Duration {
        match self {
            Harness::Hub => ON_PERSON,
            Harness::Known(call) => call.saturating_sub(CALL_SLACK).clamp(Duration::from_secs(5), ON_PERSON),
            Harness::Unknown => OPEN_SHORT,
        }
    }
}

/// What the call says when the person has not answered yet a question that stays open — never «no answer». It tells
/// how the answer comes, so the agent does not ask again to learn it (the re-check of 11.12, N38).
pub const STILL_OPEN: &str = "not answered yet: the question stays open with the person, who has it in front of them \
— do not ask it again. Their answer comes to you in this task as their words, «(The person answered your earlier \
question …)», even after your turn ends. Do not guess the answer and do not ask it in other words: go on with what \
does not need it, or end your turn saying that you wait for their answer. The same question asked again with the same \
words reaches nobody anew: it only waits for that answer.";
/// How long a call to an outside server waits for the person's «Разрешить»: the person's time (`ON_PERSON`), shorter in
/// the tests. An agent DuoWave runs gets it whole (`AGENT_CALL`).
const ALLOW_WAIT: Duration = if cfg!(test) { Duration::from_secs(20) } else { ON_PERSON };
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
trend or a file, show it with show_card for that task before the final answer. Show, not only tell: lay a result out \
by its shape — things as items, a comparison as a table, figures as numbers, a change over time as a trend — and give \
each thing that has a look of its own (a cover, a product, a place, a person) its picture from the pages you read, and \
the link to its own page, not to a list of many; words alone only when the result is words. When the person must choose before \
you go on, ask with ask_choice and wait for the answer. Report steps with task_step. For a task of two steps or \
more, send its plan with task_plan first, and again when a step ends. When the person adds words while a task with a \
plan goes, put each request into the plan with task_place, then go on with it. Write everything the person sees — answers, \
steps, plans, cards, questions and the words you write while you work — in the language DuoWave's note names for the \
task (none named: the language of the task).";

/// What a tool's field says of words the person reads (the re-check of 11.12, N39: a step in English, «The ask ran
/// past my command timeout…», stood on a Russian task's card): the language is the task's, as DuoWave's note names it
/// — the same words the simple agent's rules use (agents/simple.rs) —, so no tool needs a language of its own.
pub const PEOPLE_READ: &str =
    "The person reads it: write it in the language DuoWave's note names for the task (none named: the language of the task).";

/// The rule that holds the act, not the tool (the hand check of 11.12, finding 25: the agent booked through its own
/// shell, around «Спрашивать перед отправкой и оплатой»): a step that reaches out asks the gate first, whatever does
/// it. The same words close the line's instructions and `ask_yes_no`'s description, and stand in the task line of an
/// agent connected by its address unless the task's rule line lets it go without asking (agent_link.rs).
pub const ASK_FIRST: &str = "Before any step that sends, books, orders, pays or publishes anything anywhere — with \
DuoWave's tools, your own terminal, a script or a web request alike — ask the person first with ask_yes_no for that \
task, with a sheet (what you want to do, a peek, the total), and wait for the answer: do the step only after a yes. \
Reading, searching and looking things up need no question.";

/// Says a line on a device (`*`: wherever a station is): whether it was said.
pub type Speak = Arc<dyn Fn(String, String) -> BoxFuture<'static, bool> + Send + Sync>;
/// A message to the owner's phone.
pub type Notify = Arc<dyn Fn(String) -> BoxFuture<'static, Result<(), String>> + Send + Sync>;
/// «Не беспокоить» is on: nothing is said aloud.
pub type Quiet = Arc<dyn Fn() -> bool + Send + Sync>;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where the shared tools come from (docs/plans/agent-first.md, §7): the connectors' registry.
pub trait SharedTools: Send + Sync {
    /// Every tool the connectors give now, the face's only ones too.
    fn shared(&self) -> Vec<crate::dialog::connectors::ToolContribution>;
}

impl SharedTools for crate::connectors::ConnectorsService {
    fn shared(&self) -> Vec<crate::dialog::connectors::ToolContribution> {
        self.registry().list().iter().flat_map(|connector| connector.tools()).collect()
    }
}

/// How an app names itself and its tools to people, as its manifest says in the household's language
/// (plugins/controller.rs, `locales`): a sheet before its tool and «Без вопроса» speak these words, never its ids nor
/// its tools' descriptions, which are the model's (the hand check of 11.12, S1).
pub trait AppWords: Send + Sync {
    /// An installed app's tool: None when the app or the tool is not there.
    fn tool_words(&self, app: &str, tool: &str) -> Option<ToolWords>;
}

/// An app's tool in words for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolWords {
    /// The app's title.
    pub app: String,
    /// The tool's title, when the app gave one.
    pub title: Option<String>,
    /// Its input's fields' titles, by key, where the app gave them.
    pub labels: std::collections::BTreeMap<String, String>,
}

/// A step of the home line in words for people, owned: what `sheet::Named` reads.
struct Spoken {
    owner: String,
    app: bool,
    action: Option<String>,
    labels: std::collections::BTreeMap<String, String>,
}

impl Spoken {
    fn named(&self) -> super::sheet::Named<'_> {
        super::sheet::Named { owner: &self.owner, app: self.app, action: self.action.as_deref(), labels: &self.labels }
    }
}

/// «Всегда можно» as the agent's window shows it: the stored key, the action and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AlwaysShown {
    pub key: String,
    pub title: String,
    pub sub: String,
}

/// The home line: the tools, and the system of each key that calls it.
pub struct HomeLine {
    systems: Arc<Systems>,
    speak: Speak,
    notify: Notify,
    quiet: Quiet,
    lines: Mutex<HashMap<String, Arc<AgentLine>>>,
    /// The talk the works live in: an agent's card is kept with its work.
    talk: Arc<OnceLock<Weak<TalkLayer>>>,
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
    memory: Arc<OnceLock<Weak<crate::memory::MemoryService>>>,
    /// The database and the events of the cards pinned to desks (talk/pinned.rs): `card_update`. None: not offered.
    desk: OnceLock<(Arc<crate::storage::Db>, crate::core::events::EventBus)>,
    /// The connectors whose tools the face and the agents share (docs/plans/agent-first.md, §7): a tool marked
    /// `for_line` is offered by its grant and goes through the one control (`call_shared`). None: none are shared.
    connectors: OnceLock<Weak<dyn SharedTools>>,
    /// The home's skills (docs/plans/agent-first.md, §8).
    skills: Arc<OnceLock<Weak<crate::agent_skills::SkillStore>>>,
    /// The home's passport (docs/plans/agent-first.md, §9): its parts join at start; every line reads it.
    passport: Arc<crate::talk::passport::Passport>,
    /// The apps' own words for their tools. None: a sheet names an app by its id.
    app_words: OnceLock<Weak<dyn AppWords>>,
    /// Where the person has the folders the built-in agent's machine shares (`~/DuoWave`, fix 17 of
    /// docs/plans/continuous-talk-b9-fixes.md): its steps and cards name its files there. None: as it wrote them.
    shared_home: OnceLock<String>,
    /// The home's folders (agent_files.rs). None: there are none, as on a speaker.
    files: OnceLock<agent_files::Folders>,
    /// The folders a person let a task's agent read though its model is in the cloud: the work and the folder.
    folders_allowed: Mutex<std::collections::HashSet<(String, String)>>,
    /// The home's hearing: what is said in a recording (agent_hears.rs). None: `hear_file` is not offered.
    speech: OnceLock<Weak<crate::speech::SpeechService>>,
    /// The files agents of other computers sent for it.
    pub(super) sounds: Arc<agent_hears::Sounds>,
    /// The address each key reaches the hub at, as its last call named it (`http://192.168.1.5:7780`).
    reached: Mutex<HashMap<String, String>>,
}

/// A tool's grant.
fn grant_of(tool: &str) -> Option<&'static str> {
    match tool {
        "say" => Some(AGENT_SAY),
        "ask_yes_no" | "ask_choice" => Some(AGENT_ASK),
        "notify" => Some(AGENT_NOTIFY),
        // A card is a desk card's kin: the agents connected before get it without connecting again.
        "desk_card" | "task_step" | "task_plan" | "task_place" | "show_card" | "card_update" => Some(AGENT_DESK),
        // A task's own project (docs/plans/agent-first.md, §11): the same grant as its steps and plan.
        "project_start" | "project_way" => Some(AGENT_DESK),
        // A page of an agent inside the hub (agent_pages.rs): one with a computer writes its files itself.
        agent_pages::SAVE | agent_pages::OPEN => Some(AGENT_DESK),
        // Copies of a person's files for the agent of the home's own machine (agent_files.rs).
        agent_files::TAKE => Some(AGENT_DESK),
        // The words of a film or a recording (agent_hears.rs): the same as reading a file of the task.
        agent_hears::HEAR => Some(AGENT_DESK),
        // What became of a person's marks on files (agent_marks.rs): the same as a step of the task.
        agent_marks::DONE => Some(AGENT_DESK),
        "follow_up" | "watch" | "every" | "timers" | "change_timer" | "cancel_timer" => Some(AGENT_TIMERS),
        "recall" | "remember" | "forget" | "wishes" | "folder_lessons" | "propose_lesson" => Some(AGENT_MEMORY),
        "apps_list" | "app_call" => Some(AGENT_APPS),
        "skills_list" | "skill_open" | "skill_save" | "skill_remove" => Some(AGENT_SKILLS),
        _ => None,
    }
}

/// The clock's tools: a timer that comes wakes the agent with its task.
fn timed(tool: &str) -> bool {
    crate::clock::tools::NAMES.contains(&tool)
}

/// The agent's own tools that are no work gone on with: they only look, or take a timer off.
const QUIET: [&str; 8] =
    ["timers", "cancel_timer", "recall", "wishes", "folder_lessons", "apps_list", "skills_list", "skill_open"];
/// An agent told to stop may finish the step it is in: this long after the stop its calls that name no task are taken as
/// that step's.
const AFTER_STOP_MS: u64 = 60_000;

/// The way a question goes out beside the work that keeps it: to the phone while nothing goes aloud, else a line of
/// «Журнал».
pub(super) struct Out {
    /// Where the journal of events is.
    pub(super) db: Option<Arc<crate::storage::Db>>,
    outbox: Option<Arc<Outbox>>,
    notify: Notify,
    quiet: Quiet,
}

impl Out {
    /// Nothing goes aloud now: the quiet hours or «Не беспокоить» by the outbox, else «Не беспокоить».
    pub(super) fn hushed(&self) -> bool {
        match &self.outbox {
            Some(outbox) => outbox.hushed(),
            None => (self.quiet)(),
        }
    }

    /// `line`: the question as it is written there. `key`: the work's or the agent's.
    pub(super) async fn question(&self, principal: &str, key: &str, line: &str, until: u64) {
        let source = sources::agent(principal);
        let item = NewItem::new(key, &source, Why::Question, Urgency::Now, line).until(until).no_chat();
        match (self.hushed(), &self.outbox) {
            // Quiet: the question goes to the phone too, and waits for its answer in «Работы».
            (true, Some(outbox)) => {
                let _ = outbox.send_within(item.channel(Channel::Phone), SAY_WAIT).await;
            }
            (true, None) => {
                let _ = (self.notify)(line.to_string()).await;
            }
            // Asked by voice as the work's question: «Журнал» still shows it.
            (false, Some(outbox)) => {
                let _ = outbox.record(item, "voice");
            }
            (false, None) => {}
        }
    }
}

impl HomeLine {
    pub fn new(systems: Arc<Systems>, speak: Speak, notify: Notify, quiet: Quiet) -> Arc<HomeLine> {
        Arc::new(HomeLine {
            systems,
            speak,
            notify,
            quiet,
            lines: Mutex::new(HashMap::new()),
            talk: Arc::new(OnceLock::new()),
            media: OnceLock::new(),
            servers: OnceLock::new(),
            clock: OnceLock::new(),
            outbox: OnceLock::new(),
            memory: Arc::new(OnceLock::new()),
            desk: OnceLock::new(),
            connectors: OnceLock::new(),
            skills: Arc::new(OnceLock::new()),
            passport: crate::talk::passport::Passport::new(),
            app_words: OnceLock::new(),
            shared_home: OnceLock::new(),
            files: OnceLock::new(),
            folders_allowed: Mutex::default(),
            speech: OnceLock::new(),
            sounds: Arc::default(),
            reached: Mutex::default(),
        })
    }

    /// The home's hearing, for `hear_file`.
    pub fn set_speech(&self, speech: &Arc<crate::speech::SpeechService>) {
        let _ = self.speech.set(Arc::downgrade(speech));
    }

    pub(super) fn speech(&self) -> Option<Arc<crate::speech::SpeechService>> {
        self.speech.get().and_then(Weak::upgrade)
    }

    /// The hub's address as this key reaches it.
    pub(super) fn reached_at(&self, principal: &Principal) -> Option<String> {
        locked(&self.reached).get(&principal.id).cloned()
    }

    pub(super) fn note_reached(&self, principal: &Principal, headers: &axum::http::HeaderMap) {
        let named = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let Some(host) = named("host").filter(|host| !host.is_empty()) else { return };
        let scheme = named("x-forwarded-proto").filter(|scheme| *scheme == "https").unwrap_or("http");
        locked(&self.reached).insert(principal.id.clone(), format!("{scheme}://{host}"));
    }

    /// How long a call of this key may work, for its harness not to give it up.
    pub(super) fn call_time(&self, principal: &Principal) -> Duration {
        let line = locked(&self.lines).get(&principal.id).cloned();
        let harness = line.map_or(Harness::Unknown, |line| *locked(&line.harness));
        harness.open_wait().saturating_sub(Duration::from_secs(5))
    }

    /// Into the event log, when the line has one.
    pub(super) fn log_course(&self, event: crate::course::Event) {
        if let Some((db, _)) = self.desk.get() {
            db.course().write(event);
        }
    }

    /// Where the person has the folders the built-in agent's machine shares (`OwnRules::home`).
    pub fn set_files(&self, files: agent_files::Folders) {
        self.sounds.set_dir(&files);
        let _ = self.files.set(files);
    }

    pub(super) fn files(&self) -> Option<agent_files::Folders> {
        self.files.get().cloned()
    }

    /// Whether this key is the agent's in the home's own machine, which sees the copies in the shared folders.
    pub(super) fn in_own_machine(&self, principal: &Principal) -> bool {
        self.shared_home.get().is_some() && locked(&self.lines).get(&principal.id).is_some_and(|line| line.own())
    }

    /// A folder closed to a model in the cloud: the person lets this task read it by a tap, once.
    pub(super) async fn folder_allowed(
        &self,
        principal: &Principal,
        task: &str,
        work: &crate::talk::works::Work,
        folder: &str,
        tool: &str,
    ) -> Result<(), String> {
        let known = (work.task.clone(), folder.to_string());
        if locked(&self.folders_allowed).contains(&known) {
            return Ok(());
        }
        let line = self.line_of(principal);
        let wants = crate::tr!(works::take_folder, folder = folder);
        let hub = super::sheet::Hub {
            who: line.who(),
            wants: wants.clone(),
            peek: None,
            code: None,
            icon: None,
            facts: vec![(crate::tr!(own_agent::why_it_asks), crate::tr!(works::folder_closed_to_cloud))],
            yes: super::sheet::Yes::Allow,
            always: false,
        };
        let built = super::sheet::build(None, hub);
        let step = format!("{tool} {folder}");
        let request = format!("{} {wants}?", line.who());
        let heard = line.allow(&request, &step, Danger::Access, Some(task), ALLOW_WAIT, Some(built)).await;
        if heard.said != "yes" {
            line.settle(&heard, word_of(&heard.said), None);
            return Err("not taken: the person did not allow this folder".into());
        }
        line.settle(&heard, crate::talk::sheet::Word::Done, None);
        locked(&self.folders_allowed).insert(known);
        Ok(())
    }

    pub fn set_shared_home(&self, home: String) {
        let _ = self.shared_home.set(home);
    }

    /// An agent's words as the person reads them: the built-in agent's paths in the folders its machine shares named
    /// where the person has them (fix 17 of docs/plans/continuous-talk-b9-fixes.md).
    fn shown(&self, line: &AgentLine, text: &str) -> String {
        match self.shared_home.get().filter(|_| line.own()) {
            Some(home) => super::agent_media::person_paths(text, home),
            None => text.to_string(),
        }
    }

    /// The apps' own words for their tools (the plugins).
    pub fn set_app_words<T: AppWords + 'static>(&self, words: &Arc<T>) {
        let weak: Weak<T> = Arc::downgrade(words);
        let _ = self.app_words.set(weak);
    }

    /// A shared tool in words for people: an app's from its manifest (`AppWords`); DuoWave's own by DuoWave's name
    /// and its schema's titles. An app the words cannot be had for is «Приложение», never its id.
    fn spoken(&self, app: Option<&str>, tool: &str, schema: &Value) -> Spoken {
        let Some(app) = app else {
            let labels = super::sheet::schema_labels(schema);
            return Spoken { owner: "DuoWave".into(), app: false, action: None, labels };
        };
        match self.app_words.get().and_then(Weak::upgrade).and_then(|words| words.tool_words(app, tool)) {
            Some(words) => Spoken { owner: words.app, app: true, action: words.title, labels: words.labels },
            None => Spoken { owner: crate::tr!(own_agent::app), app: true, action: None, labels: Default::default() },
        }
    }

    /// The cards pinned to desks: an agent updates its own with `card_update`.
    pub fn set_desk(&self, db: &Arc<crate::storage::Db>, events: &crate::core::events::EventBus) {
        let _ = self.desk.set((db.clone(), events.clone()));
    }

    /// The home's passport, for the floors to add their parts and for `home_brief`.
    pub fn passport(&self) -> Arc<crate::talk::passport::Passport> {
        self.passport.clone()
    }

    /// The home's skills: the line's skills tools and MCP's Skills extension.
    pub fn set_skills(&self, skills: &Arc<crate::agent_skills::SkillStore>) {
        let _ = self.skills.set(Arc::downgrade(skills));
    }

    pub fn skills(&self) -> Option<Arc<crate::agent_skills::SkillStore>> {
        self.skills.get().and_then(Weak::upgrade)
    }

    /// `skills_list`, `skill_open`, `skill_save`, `skill_remove` (docs/plans/agent-first.md, §8): an agent writes and
    /// removes only skills agents wrote; its own are marked with its system.
    fn skills_call(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        let store = self.skills().ok_or_else(|| "skills are not ready yet".to_string())?;
        let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default();
        let by = crate::talk::pinned::agent_id(&principal.id);
        match tool {
            "skills_list" => Ok(store.listed().to_string()),
            "skill_open" => store.opened(text("name"), Some(text("file"))),
            "skill_save" => {
                let files: Vec<(String, String)> = args
                    .get("files")
                    .and_then(Value::as_object)
                    .map(|files| {
                        files
                            .iter()
                            .filter_map(|(path, text)| Some((path.clone(), text.as_str()?.to_string())))
                            .collect()
                    })
                    .unwrap_or_default();
                // Written for a person's task, it waits off for their «да» at the task's end (stage 3 of
                // docs/plans/agent-first-decisions.md): «…Умеет: …. Включить?».
                let task = args.get("task").and_then(Value::as_str).map(str::trim).filter(|task| !task.is_empty());
                let work = task.and_then(|task| {
                    let line = self.line_of(principal);
                    line.knows(task).then_some(())?;
                    self.talk()?.system_work(&format!("{}/{task}", line.id)).map(|work| work.id)
                });
                let saved = store.save(text("name"), text("description"), text("text"), &files, Some(&by))?;
                let (Some(work), Some(talk)) = (work, self.talk()) else {
                    return Ok(format!("saved «{}»: it works from your next step", saved.name));
                };
                store.switch(&saved.name, false)?;
                let thing = crate::talk::works::Made {
                    kind: crate::talk::works::made::SKILL.into(),
                    id: saved.name.clone(),
                    title: saved.description.clone(),
                    at: crate::utils::time::now_ms(),
                };
                talk.made(&work, thing);
                Ok(format!(
                    "saved «{}» for this task: it is off until the person switches it on; DuoWave asks them when the task ends",
                    saved.name
                ))
            }
            "skill_remove" => store.remove(text("name"), Some(&by)).map(|()| format!("removed «{}»", text("name"))),
            _ => Err(crate::tr!(works::there_is_no_such, tool = tool)),
        }
    }

    /// The connectors whose shared tools the line offers.
    pub fn set_connectors<T: SharedTools + 'static>(&self, connectors: &Arc<T>) {
        let weak: Weak<T> = Arc::downgrade(connectors);
        let _ = self.connectors.set(weak);
    }

    /// Every shared tool, whatever the caller's grants: to tell «no right» from «no such tool». A name of the line's
    /// own stays the line's.
    fn shared_all(&self) -> Vec<crate::dialog::connectors::ToolContribution> {
        let Some(connectors) = self.connectors.get().and_then(Weak::upgrade) else { return Vec::new() };
        connectors
            .shared()
            .into_iter()
            .filter(|tool| tool.line.is_some() && tool.app.is_none() && grant_of(&tool.tool.name).is_none())
            .collect()
    }

    /// The apps' tools on the line: not listed one by one, they go through `apps_list` and `app_call`.
    fn app_tools(&self) -> Vec<crate::dialog::connectors::ToolContribution> {
        let Some(connectors) = self.connectors.get().and_then(Weak::upgrade) else { return Vec::new() };
        connectors.shared().into_iter().filter(|tool| tool.line.is_some() && tool.app.is_some()).collect()
    }

    /// `apps_list` and `app_call` (docs/plans/agent-first.md, §7): an app's tool runs with the agent's own rights in
    /// «Связи», through the one control.
    async fn apps_call(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        let tools = self.app_tools();
        if tool == "apps_list" {
            let mut apps: Vec<(String, Vec<Value>)> = Vec::new();
            for contribution in &tools {
                let app = contribution.app.clone().unwrap_or_default();
                let mark = contribution.line.map(|line| line.mark.as_str()).unwrap_or_default();
                let listed = json!({ "tool": contribution.tool.name, "description": contribution.tool.description,
                    "mark": mark, "input": contribution.tool.parameters });
                match apps.iter_mut().find(|(known, _)| *known == app) {
                    Some((_, list)) => list.push(listed),
                    None => apps.push((app, vec![listed])),
                }
            }
            let apps: Vec<Value> = apps.into_iter().map(|(app, tools)| json!({ "app": app, "tools": tools })).collect();
            return Ok(json!({ "apps": apps }).to_string());
        }
        let name = args.get("tool").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        let app = args.get("app").and_then(Value::as_str).map(str::trim).filter(|app| !app.is_empty());
        let found = tools.into_iter().find(|contribution| {
            contribution.tool.name == name && app.is_none_or(|app| contribution.app.as_deref() == Some(app))
        });
        let Some(contribution) = found else {
            return Err(format!("no app tool «{name}»; apps_list names them"));
        };
        let input = match args.get("input") {
            Some(Value::Object(input)) => input.clone(),
            None | Some(Value::Null) => Map::new(),
            Some(_) => return Err("the field input is an object of the tool's fields".into()),
        };
        // The line's task is the call's own field; the app tool's `task`, if it has one, stays its own. So is the sheet.
        let named = args.get("task").and_then(Value::as_str).map(str::to_string);
        let sheet = args.get(super::sheet::ARGUMENT).filter(|sheet| sheet.is_object()).cloned();
        self.call_shared(principal, contribution, input, named, sheet).await
    }

    /// The shared tools this caller's grants open.
    fn shared(&self, principal: &Principal) -> Vec<crate::dialog::connectors::ToolContribution> {
        let may = |tool: &crate::dialog::connectors::ToolContribution| {
            tool.line.is_some_and(|line| crate::core::identity::can(Some(principal), line.grant))
        };
        self.shared_all().into_iter().filter(may).collect()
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

    /// `wishes` (docs/plans/agent-first.md, §7): the person's standing wishes the key may see, «виджеты делай через
    /// Claude Code» and the like, to keep to them in any task.
    fn wishes_of(&self, principal: &Principal) -> Result<String, String> {
        let memory = self.memory.get().and_then(Weak::upgrade).filter(|memory| memory.enabled());
        let memory = memory.ok_or_else(|| crate::tr!(always_on::memory_is_off))?;
        let viewer = memory.viewer_for(principal);
        let wishes: Vec<String> =
            memory.wishes(&viewer).into_iter().map(|view| format!("- {}", view.fact.text.trim())).collect();
        Ok(if wishes.is_empty() { "No wishes kept.".into() } else { wishes.join("\n") })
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
        let memory = self.lessons_memory().ok_or_else(|| crate::tr!(always_on::memory_is_off))?;
        let path = args.get("path").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        if path.is_empty() {
            return Err(crate::tr!(works::field_field_is, field = "path"));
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
        let folder =
            lessons::folder_of_path(&folders, path).ok_or_else(|| crate::tr!(services::there_is_no_such_work))?;
        let said = args.get("text").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let kind = match args.get("kind").and_then(Value::as_str).map(str::trim).filter(|kind| !kind.is_empty()) {
            Some(kind) => LessonKind::parse(kind).ok_or_else(|| crate::tr!(services::there_is_no_such_kind))?,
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

    /// How a question goes out beside its work, for whoever asks it.
    fn out(&self) -> Out {
        let db = self.desk.get().map(|(db, _)| db.clone());
        Out { db, outbox: self.outbox(), notify: self.notify.clone(), quiet: self.quiet.clone() }
    }

    /// Nothing goes aloud now: the quiet hours or «Не беспокоить» by the outbox, else «Не беспокоить».
    fn hushed(&self) -> bool {
        self.out().hushed()
    }

    /// The key and the `why` of what an agent says, from the path, never from its words: during a task a person gave
    /// it through DuoWave it is that work's answer (`asked`); anything it begins by itself, its own timers' tasks too,
    /// is `news`.
    pub(super) fn path_of(&self, principal: &Principal, task: Option<&str>) -> (String, Why) {
        let line = self.line_of(principal);
        // The work by its full target (`agent-<key>/dw-…`, as the layer keeps it): the bare id never matched, and every
        // line of an agent went out as its news (layer 3 of docs/plans/continuous-talk-b9-fixes.md).
        let work = self
            .task_of_call(&line, task)
            .filter(|task| ours(task))
            .and_then(|task| self.talk()?.system_work(&format!("{}/{task}", line.id)))
            .filter(|work| work.origin.name.as_deref() != Some(crate::talk::agent_events::TIMER));
        match work {
            Some(work) => (crate::inbox::keys::work(&work.id), Why::Asked),
            None => (crate::inbox::keys::agent(&principal.id), Why::News),
        }
    }

    /// What the task a call names comes to: found by its id, never guessed (layer 3 of
    /// docs/plans/continuous-talk-b9-fixes.md; 20.12: a held work's question came as another work's, and the widget
    /// one work made was written to the other, because a task the line no longer knew was taken for the line's only
    /// going one). DuoWave's own task (`dw-…`) is found by its full target: one whose work takes no calls now — held,
    /// stopped, handed over, answered — is refused with words that tell its agent to stop, and `work.late` is written
    /// (the hand check of 11.12, N35: a plan of work 377 five seconds after its handoff); one no work has and the line
    /// does not know (an earlier turn of a work, after «продолжай») is refused as ended. A task the agent showed itself
    /// is the line's while it knows it.
    fn named(&self, principal: &Principal, task: Option<&str>, tool: &str) -> Named {
        let Some(task) = task.map(str::trim).filter(|task| !task.is_empty()) else { return Named::None };
        let line = self.line_of(principal);
        if !ours(task) {
            return if line.knows(task) { Named::Task(task.to_string()) } else { Named::None };
        }
        let work = self.talk().and_then(|talk| talk.system_work(&format!("{}/{task}", line.id)));
        // The mark of words given before the hold: its agent read them in the turn the hold cut (finding 55 of
        // docs/plans/continuous-talk-b9-fixes.md: «Учтено» came 2 s after «стоп» and was lost).
        let marks = tool == "task_place" && work.as_ref().is_some_and(|work| work.awaits_mark());
        // The card the hub asked for after the answer.
        let late = tool == "show_card" && line.awaits_card(task);
        if let Some(work) = work.as_ref().filter(|work| !work.state.takes_news() && !marks && !late) {
            tracing::info!(target: "mcp", "agent {}: {tool} for {task}, work {} {}: refused", principal.name, work.id, work.state.as_str());
            if let Some(talk) = self.talk() {
                talk.late(work, tool);
            }
            // A held work (20.12: the agent went on, asked and finished every step of a work stopped by «стоп»): its
            // agent stops now, and the person's «продолжай» gives it a new turn.
            if work.state.paused() {
                return Named::Refused(crate::tr!(own_agent::task_task_held, task = task));
            }
            // Its talk goes on in a follow-up of this agent's: the agent took the ended task's id from that talk, and
            // the answer names the task it is in now (the re-check of 11.12, N41).
            if let Some(next) = self.talk().and_then(|talk| follow_up_of(&talk, &line.id, &work.id)) {
                return Named::Refused(crate::tr!(own_agent::task_task_has, task = task, next = next));
            }
            return Named::Refused(crate::tr!(own_agent::task_task_no, task = task));
        }
        // A turn the line has begun is the line's before the layer has its id (the work keeps the target it was given
        // until the start answers).
        if work.is_some() || line.knows(task) {
            return Named::Task(task.to_string());
        }
        tracing::info!(target: "mcp", "agent {}: {tool} for {task}, no work has it: refused", principal.name);
        Named::Refused(crate::tr!(own_agent::task_task_no, task = task))
    }

    /// Why a call that names no task is not made: the person has just stopped the agent's work, and no other of its
    /// works goes. Its turn may not have ended yet, and the call is that turn's (31.12: the talk was stopped, and two
    /// seconds later its reminder was set all the same).
    fn after_stop(&self, principal: &Principal, tool: &str) -> Option<String> {
        use crate::talk::works::WorkState;
        let talk = self.talk()?;
        let prefix = format!("{}/", crate::inbox::keys::agent(&principal.id));
        let works = talk.works().all(None, None);
        let mine = works.iter().filter(|work| {
            work.executor == crate::talk::systems::SYSTEM_EXECUTOR
                && work.target.as_deref().is_some_and(|target| target.starts_with(&prefix))
        });
        let since = crate::utils::time::now_ms().saturating_sub(AFTER_STOP_MS);
        let mut stopped = None;
        for work in mine {
            if work.state.takes_news() {
                return None;
            }
            if work.state == WorkState::Stopped && work.ended_at.is_some_and(|at| at >= since) {
                stopped = Some(work);
            }
        }
        let work = stopped?;
        let task = work.target.as_deref()?.strip_prefix(&prefix)?;
        tracing::info!(target: "mcp", "agent {}: {tool} after work {} was stopped: refused", principal.name, work.id);
        talk.late(work, tool);
        Some(crate::tr!(own_agent::task_task_no, task = task))
    }

    /// Why a timer is not set for the work its call names (`work`: its own `task` is what to do then): the person holds
    /// that work or has stopped it. Read from the talk alone, as `timers_work` is; a task no work has sets the timer
    /// without one, as before.
    fn no_timer(&self, principal: &Principal, task: &str, tool: &str) -> Option<String> {
        let work = self.timers_work(principal, Some(task))?;
        let why = match work.state {
            state if state.paused() => crate::tr!(own_agent::task_task_held, task = task),
            crate::talk::works::WorkState::Stopped => crate::tr!(own_agent::task_task_no, task = task),
            _ => return None,
        };
        tracing::info!(target: "mcp", "agent {}: {tool} for work {}, {}: refused", principal.name, work.id, work.state.as_str());
        if let Some(talk) = self.talk() {
            talk.late(&work, tool);
        }
        Some(why)
    }

    /// A tool that goes on with no work: the agent's own of that kind, or a shared one marked as a look.
    fn quiet(&self, tool: &str) -> bool {
        use crate::dialog::connectors::Mark;
        let read = |shared: &crate::dialog::connectors::ToolContribution| {
            shared.tool.name == tool && shared.line.is_some_and(|line| line.mark == Mark::Read)
        };
        QUIET.contains(&tool) || self.shared_all().iter().any(read)
    }

    /// How many of the agent's works are held: a held agent may not have stopped (20.12, works 592 and 613 went on), so
    /// a call that names no task may be one of theirs.
    fn held_of(&self, line: &AgentLine) -> usize {
        let Some(talk) = self.talk() else { return 0 };
        let prefix = format!("{}/", line.id);
        talk.works()
            .all(None, Some(crate::talk::works::WorkState::Paused))
            .iter()
            .filter(|work| work.executor == crate::talk::systems::SYSTEM_EXECUTOR)
            .filter(|work| work.target.as_deref().is_some_and(|target| target.starts_with(&prefix)))
            .count()
    }

    /// The task a call is about (layer 3 of docs/plans/continuous-talk-b9-fixes.md): the one it names when the line
    /// has it, none for one it does not know; with none named, the line's only going task, unless a held work of the
    /// agent's may be the caller. Never a guess among several.
    fn task_of_call(&self, line: &AgentLine, task: Option<&str>) -> Option<String> {
        match task.map(str::trim).filter(|task| !task.is_empty()) {
            Some(task) => line.task_of(Some(task)),
            None if self.held_of(line) > 0 => None,
            None => line.only_going(),
        }
    }

    /// The words that ask the agent to name its task, when a call that needs one names none and the agent has several
    /// works it may be calling for, going or held. They name no task: an agent of a held work must not take another's
    /// id (the hand check of 09.12, finding 3, hung such a question on the latest task; 20.12 showed it is not always
    /// the one meant).
    fn name_the_task(&self, line: &AgentLine) -> Option<String> {
        (line.going_count() + self.held_of(line) > 1).then(|| crate::tr!(own_agent::name_the_task))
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
        Asker {
            owner: own.clone(),
            key: own.clone(),
            root: own.clone(),
            executor: Some(own),
            keys: Vec::new(),
            reach: crate::clock::tools::Reach::Own,
            data: Value::Null,
        }
    }

    /// The agent asking inside a task (docs/plans/projects-board.md, §9): its timers keep the task and its project, so
    /// their runs write there and the task's rule line is the timer. The person who gave the task asked for what is set
    /// in it: they are the chain's root, so the timer is theirs to see, change and delete (the hand check of 23.12).
    fn asker_in(&self, principal: &Principal, task: Option<&str>) -> Asker {
        let mut asker = Self::asker_of(principal);
        let Some(work) = self.timers_work(principal, task) else { return asker };
        if let Some(person) = self.talk().and_then(|talk| talk.asked_by(&work)) {
            asker.root = format!("person-{person}");
        }
        asker.data = match work.origin.thread {
            Some(thread) => json!({ "work": work.id, "thread": thread }),
            None => json!({ "work": work.id }),
        };
        asker
    }

    /// The task an agent's timer is set in: the one it names, or its only one going.
    ///
    /// Only this agent's own works, by its system's target (`agent-<key>/<task>`), and read from the talk alone: the
    /// agent's line is not made here, since an agent that takes tasks is its own system and the line would take its
    /// place in the registry.
    fn timers_work(&self, principal: &Principal, task: Option<&str>) -> Option<crate::talk::works::Work> {
        use crate::talk::systems::SYSTEM_EXECUTOR;
        let talk = self.talk()?;
        let system = crate::inbox::keys::agent(&principal.id);
        match task.map(str::trim).filter(|task| !task.is_empty()) {
            Some(task) => talk.system_work(&format!("{system}/{task}")),
            None => {
                let mine = format!("{system}/");
                let mut going = talk.works().all(None, None).into_iter().filter(|work| {
                    work.going()
                        && work.executor == SYSTEM_EXECUTOR
                        && work.target.as_deref().is_some_and(|target| target.starts_with(&mine))
                });
                going.next().filter(|_| going.next().is_none())
            }
        }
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

    /// The way files are kept, once it is given.
    pub(super) fn media(&self) -> Option<Arc<dyn Media>> {
        self.media.get().cloned()
    }

    pub(crate) fn talk(&self) -> Option<Arc<TalkLayer>> {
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

    /// The outside servers' tools that reach the web, as an agent with every grant gets them (finding 21 of the hand
    /// check of 09.12): the simple agent's note names them, or says it answers from memory.
    pub fn web_tools(&self) -> Vec<String> {
        let Some(servers) = self.servers.get() else { return Vec::new() };
        servers
            .passed()
            .into_iter()
            .filter(|passed| passed.web && passed.needs.is_none() && grant_of(&passed.name).is_none())
            .map(|passed| passed.name)
            .collect()
    }

    /// The outside servers' tools as an agent reads them at its start, in one line (agent_servers.rs, `signature`).
    pub fn servers_signature(&self) -> String {
        self.servers.get().map(|servers| super::agent_servers::signature(&servers.passed())).unwrap_or_default()
    }

    /// The line of a key whose agent is connected by its address (agent_link.rs): made now if it has none, and kept
    /// out of the registry — the agent's own system stands there in front of it (`front`).
    pub fn line_for(&self, key_id: &str, title: &str) -> Arc<AgentLine> {
        let mut lines = locked(&self.lines);
        let line = lines.entry(key_id.to_string()).or_insert_with(|| {
            Arc::new(AgentLine::new(
                &format!("agent-{key_id}"),
                title,
                &self.passport,
                &self.memory,
                &self.skills,
                &self.talk,
            ))
        });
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
        let line = Arc::new(AgentLine::new(
            &format!("agent-{}", principal.id),
            title,
            &self.passport,
            &self.memory,
            &self.skills,
            &self.talk,
        ));
        self.systems.add(line.clone());
        lines.insert(principal.id.clone(), line.clone());
        line
    }

    /// The tools this caller may use, as `tools/list` gives them.
    pub fn tools(&self, principal: &Principal) -> Vec<Value> {
        let text = |description: &str| json!({ "type": "string", "description": description });
        // Its line, when it has one already: listing the tools makes none.
        let line = locked(&self.lines).get(&principal.id).cloned();
        let harness = line.map_or(Harness::Unknown, |line| *locked(&line.harness));
        let all = [
            json!({ "name": "say", "description": "Say a line aloud in the home.",
                "inputSchema": { "type": "object", "required": ["text"], "properties": {
                    "text": text("What to say, one or two sentences."),
                    "room": text("A device or room; none: wherever a station is.") } } }),
            json!({ "name": "ask_yes_no", "description": format!("Ask the person a yes or no question, and wait: the \
answer is yes or no. A question about a task stays open with the person until they answer: when the call ends first, \
it says so, and the answer comes to you in the task later. {ASK_FIRST}"),
                "inputSchema": { "type": "object", "required": ["question"], "properties": {
                    "question": text("The question, one sentence."),
                    "task": text("The task it is about, as in desk_card."),
                    "room": text("A device or room."),
                    "wait": wait_field(harness),
                    "sheet": super::sheet::schema() } } }),
            json!({ "name": "notify", "description": "Send a message to the owner's phone.",
                "inputSchema": { "type": "object", "required": ["text"], "properties": { "text": text("The message.") } } }),
            json!({ "name": "desk_card", "description": "Show a task you began yourself in DuoWave's works, or change its line.",
                "inputSchema": { "type": "object", "required": ["task", "title"], "properties": {
                    "task": text("Your id of the task."),
                    "title": text("Its title, a few words."),
                    "line": text("What it is at now.") } } }),
            json!({ "name": "task_step", "description": format!("A step of a task. A task shown by desk_card ends with a state other than working. A task DuoWave gave you (dw-…) ends with your answer: before it, say here how far the task came, as the state. {PEOPLE_READ}"),
                "inputSchema": { "type": "object", "required": ["task", "line"], "properties": {
                    "task": text("Your id of the task."),
                    "line": text(&format!("The step, or the result at its end. {PEOPLE_READ}")),
                    "state": { "type": "string", "enum": ["working", "ready", "unfinished", "failed", "stopped"], "description":
                        "ready: all that was asked is done. unfinished: a part of it. failed: none of it came out." },
                    "outcome": text("After a step the person allowed: what came of it, at most 80 characters, as «ряд 7, места 8 и 9».") } } }),
            json!({ "name": "task_plan", "description": format!("The plan of a task, whole each time: its steps in order with their states. Call it first for a task of two steps or more, and again when a step ends. Keep the words of the steps. The answer gives each step its number, for task_place. {PEOPLE_READ}"),
                "inputSchema": { "type": "object", "required": ["task", "entries"], "properties": {
                    "task": text("Your id of the task, as for task_step."),
                    "entries": { "type": "array", "maxItems": 12, "description": "The steps, in order, each a few words.",
                        "items": { "type": "object", "required": ["text"], "properties": {
                            "text": text("The step, as «Найти прямые рейсы», at most 120 characters."),
                            "state": { "type": "string", "enum": ["pending", "working", "done", "skipped"] } } } },
                    "sub": text("A line under the task's title, at most 80 characters, as «14–18 мая · двое».") } } }),
            agent_marks::tool(),
            json!({ "name": "task_place", "description": format!("Put the person's words, added while a task with a plan goes, into its plan as a step of theirs: after the step numbered after (0: first), in place of step change (their words change it), the removal of step remove (they no longer want it), or, none of these, at the end. The answer gives the plan with each step's number. {PEOPLE_READ}"),
                "inputSchema": { "type": "object", "required": ["task", "request"], "properties": {
                    "task": text("Your id of the task, as for task_plan."),
                    "request": text("The step, in a few words, as «Сравнить цены на завтрак», at most 120 characters."),
                    "after": { "type": "integer", "minimum": 0 },
                    "change": { "type": "integer", "minimum": 1 },
                    "remove": { "type": "integer", "minimum": 1 } } } }),
            json!({ "name": "project_start", "description": "The person asked for a project: the DuoWave task you do becomes a new one of theirs, with its talk, its results and its files. The answer gives the folder the files are in from now on. Not asked for one: do not call it, the task has a folder of its own. A task already in a project gets that project.",
                "inputSchema": { "type": "object", "required": ["task", "title"], "properties": {
                    "task": text("The task's id in DuoWave (dw-…)."),
                    "title": text(&format!("The project's title, a few words, as «Панель Hetzner». {PEOPLE_READ}")) } } }),
            json!({ "name": "project_way", "description": "Keep how things are made in a task's project, once the person chose: desk — at DuoWave's Workshop, on their desk; program — a program of its own in the project's folder. The next tasks there are told it and do not ask.",
                "inputSchema": { "type": "object", "required": ["task", "way"], "properties": {
                    "task": text("The task's id in DuoWave (dw-…), in a project."),
                    "way": { "type": "string", "enum": ["desk", "program"] } } } }),
            show_card_tool(),
            ask_choice_tool(harness),
            json!({ "name": "skills_list", "description": "The home's skills: how to do things in this home. Each with its name and description; skill_open reads one.",
                "inputSchema": { "type": "object", "properties": {} } }),
            json!({ "name": "skill_open", "description": "Read a skill: its SKILL.md, or one of its files.",
                "inputSchema": { "type": "object", "required": ["name"], "properties": {
                    "name": text("The skill's name, from skills_list."),
                    "file": text("A file of the skill; none: SKILL.md.") } } }),
            json!({ "name": "skill_save", "description": "Write a skill for next time: how to do a thing in this home. You may change only skills agents wrote.",
                "inputSchema": { "type": "object", "required": ["name", "description", "text"], "properties": {
                    "name": text("lowercase-with-hyphens, at most 64."),
                    "description": text("When to read it, at most 60 characters."),
                    "text": text("The skill's text in Markdown: steps, rules, examples."),
                    "files": { "type": "object", "description": "More files: path → text, as \"examples/one.md\"." },
                    "task": text("DuoWave's task the skill is written for (dw-…): it is switched on when the person agrees at the task's end. None: on at once.") } } }),
            json!({ "name": "skill_remove", "description": "Remove a skill agents wrote. The person can put it back.",
                "inputSchema": { "type": "object", "required": ["name"], "properties": { "name": text("The skill's name.") } } }),
            json!({ "name": "apps_list", "description": "The home's apps that are on, each with its tools: name, what it does, its mark (read, change, outward) and its input.",
                "inputSchema": { "type": "object", "properties": {} } }),
            json!({ "name": "app_call", "description": "Run an app's tool with your own rights in the home. An outward one asks the person first: give \
it `sheet` with `wants`, what you want to do in the person's language.",
                "inputSchema": { "type": "object", "required": ["tool"], "properties": {
                    "tool": text("The tool's name, from apps_list."),
                    "app": text("The app's id, when two apps have a tool of that name."),
                    "input": { "type": "object", "description": "The tool's fields, as apps_list gives its input." },
                    "task": text("The task it is about, as in desk_card."),
                    "sheet": super::sheet::schema() } } }),
        ];
        let pages = (harness == Harness::Hub).then(agent_pages::tools).into_iter().flatten();
        let takes = (self.files().is_some() && self.in_own_machine(principal)).then(agent_files::tool);
        let hears = self
            .speech()
            .map(|speech| agent_hears::tool(self.in_own_machine(principal), speech.recognizes() && !speech.at_home()));
        // Only while a person has pinned one of its cards.
        let pinned = self.pinned_of(principal);
        let update = (!pinned.is_empty()).then(|| card_update_tool(&pinned));
        let clock = self.clock_for(principal).is_some();
        // The task a timer belongs to (§9 of docs/plans/projects-board.md): its runs go to that task's project.
        let timers = crate::clock::tools::specs().into_iter().filter(|_| clock).map(|mut spec| {
            if let Some(properties) = spec.pointer_mut("/inputSchema/properties").and_then(Value::as_object_mut) {
                properties.insert(
                    "work".into(),
                    json!({ "type": "string", "description": "The DuoWave task (dw-…) \
this timer belongs to: its runs go on in that task's project. None: your only task going." }),
                );
            }
            spec
        });
        let memory = self.memory_tools().into_iter().map(|contribution| {
            let tool = contribution.tool;
            json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.parameters })
        });
        let wishes = self.memory.get().and_then(Weak::upgrade).filter(|memory| memory.enabled()).map(|_| {
            json!({ "name": "wishes", "description": "The person's standing wishes: how they want things done. Keep to them.",
                "inputSchema": { "type": "object", "properties": {} } })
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
        let own = all
            .into_iter()
            .chain(pages)
            .chain(takes)
            .chain(hears)
            .chain(update)
            .chain(timers)
            .chain(memory)
            .chain(wishes)
            .chain(lessons)
            .filter(|tool| {
                let name = tool["name"].as_str().unwrap_or_default();
                grant_of(name).is_some_and(|grant| crate::core::identity::can(Some(principal), grant))
            });
        let shared = self.shared(principal).into_iter().map(|contribution| {
            let outward = contribution.line.is_some_and(|line| line.mark == crate::dialog::connectors::Mark::Outward);
            let tool = contribution.tool;
            let schema = if outward { with_sheet(tool.parameters) } else { tool.parameters };
            json!({ "name": tool.name, "description": tool.description, "inputSchema": schema })
        });
        let own: Vec<Value> = own.chain(shared).collect();
        let taken = |name: &str| own.iter().any(|tool| tool["name"] == name);
        let passed: Vec<Value> =
            self.passed(principal).iter().filter(|passed| !taken(&passed.name)).map(Passed::listed).collect();
        own.into_iter().chain(passed).collect()
    }

    /// A tool called by this caller: its answer, or why not in words.
    pub async fn call(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        match self.called(principal, tool, args).await {
            Called::Done(answer) => Ok(answer),
            Called::Failed(why) | Called::Closed(why) => Err(why),
        }
    }

    /// The same, with a task that takes no calls now told apart from a call that failed (fix 16 of
    /// docs/plans/continuous-talk-b9-fixes.md): MCP gives the first as the tool's words, not as its error.
    async fn called(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Called {
        if let Some(line) = locked(&self.lines).get(&principal.id) {
            line.came.store(true, Ordering::Relaxed);
        }
        // The task the call names, as the one resolver finds it: a task of DuoWave's that takes no calls now is
        // refused here, whatever the tool (layer 3 of docs/plans/continuous-talk-b9-fixes.md).
        let given =
            |field: &str| args.get(field).and_then(Value::as_str).map(str::trim).filter(|task| !task.is_empty());
        let task = if timed(tool) { given("work") } else { given("task") };
        if !timed(tool) {
            if let Named::Refused(words) = self.named(principal, task, tool) {
                return Called::Closed(words);
            }
        }
        if !self.quiet(tool) {
            let why = match task {
                Some(task) if timed(tool) => self.no_timer(principal, task, tool),
                Some(_) => None,
                None => self.after_stop(principal, tool),
            };
            if let Some(words) = why {
                return Called::Closed(words);
            }
        }
        // What the call does, on the task's line while it is made; the agent thinks again after it.
        let shows = self.doing_of_call(principal, tool, args);
        if let Some((line, task, doing)) = &shows {
            line.does(task, doing.clone());
        }
        let called = self.call_named(principal, tool, args).await;
        if let Some((line, task, _)) = &shows {
            line.does(task, Doing::of(DoingKind::Think));
        }
        match called {
            Ok(answer) => Called::Done(answer),
            Err(why) => Called::Failed(why),
        }
    }

    /// What a call does for the person, and the work it is made for (docs/plans/chat-flow.md, section 1). None: the
    /// call is nothing to read on a line (a step told, a card shown), or no one work makes it.
    fn doing_of_call(
        &self,
        principal: &Principal,
        tool: &str,
        args: &Map<String, Value>,
    ) -> Option<(Arc<AgentLine>, String, Doing)> {
        // Its line, when it has one already: a look at a call makes none.
        let line = locked(&self.lines).get(&principal.id).cloned()?;
        let task = self.task_of_call(&line, args.get("task").and_then(Value::as_str))?;
        let app = |id: Option<&str>, tool: &str| -> Option<String> {
            Some(self.app_words.get()?.upgrade()?.tool_words(id?, tool)?.app)
        };
        let own = |tool: &str| -> Option<String> {
            let talk = self.talk()?;
            let work = talk.system_work(&format!("{}/{task}", line.id))?;
            duowave_brain::thinking::words::of(talk.lang_of_work(&work)).tool(tool).map(str::to_string)
        };
        let doing = match tool {
            "task_plan" => Doing::of(DoingKind::Plan),
            agent_pages::SAVE => Doing::of(DoingKind::Edit),
            agent_pages::OPEN | agent_files::TAKE | agent_hears::HEAR => Doing::of(DoingKind::Read),
            "app_call" => {
                let field = |name: &str| args.get(name).and_then(Value::as_str);
                Doing::at(app(field("app"), field("tool").unwrap_or_default()).as_deref())
            }
            "recall" => Doing::at(own(tool).as_deref()),
            _ if grant_of(tool).is_some() => return None,
            _ => match self.passed(principal).into_iter().find(|passed| passed.name == tool) {
                Some(passed) if passed.web => crate::talk::tools::web_doing(args),
                Some(passed) => Doing::at(Some(&passed.server_title)),
                None => {
                    let shared = self.shared_all().into_iter().find(|shared| shared.tool.name == tool)?;
                    Doing::at(
                        match shared.app.as_deref() {
                            Some(id) => app(Some(id), tool),
                            None => own(tool),
                        }
                        .as_deref(),
                    )
                }
            },
        };
        Some((line, task, doing))
    }

    /// A tool called for a task that takes calls (or none named): its answer, or why not in words.
    async fn call_named(&self, principal: &Principal, tool: &str, args: &Map<String, Value>) -> Result<String, String> {
        if grant_of(tool).is_none() {
            if let Some(contribution) = self.shared_all().into_iter().find(|shared| shared.tool.name == tool) {
                let (arguments, named) = task_taken(&contribution, args);
                let (arguments, sheet) = sheet_taken(&contribution.tool.parameters, arguments);
                return self.call_shared(principal, contribution, arguments, named, sheet).await;
            }
            if let Some(passed) = self.passed(principal).into_iter().find(|passed| passed.name == tool) {
                return self.call_passed(principal, passed, args).await;
            }
        }
        let grant = grant_of(tool).ok_or_else(|| crate::tr!(works::there_is_no_such, tool = tool))?;
        if !crate::core::identity::can(Some(principal), grant) {
            return Err(crate::tr!(works::this_key_has, right = title_of(grant)));
        }
        if matches!(tool, "folder_lessons" | "propose_lesson") {
            return self.lessons_call(principal, tool, args);
        }
        if grant == AGENT_APPS {
            return self.apps_call(principal, tool, args).await;
        }
        if grant == AGENT_SKILLS {
            return self.skills_call(principal, tool, args);
        }
        if agent_pages::is_pages(tool) {
            let inside = locked(&self.lines).get(&principal.id).is_some_and(|l| *locked(&l.harness) == Harness::Hub);
            if !inside {
                return Err(crate::tr!(works::there_is_no_such, tool = tool));
            }
            return self.pages_call(principal, tool, args).await;
        }
        if tool == agent_files::TAKE {
            if !self.in_own_machine(principal) {
                return Err(crate::tr!(works::there_is_no_such, tool = tool));
            }
            return self.files_take(principal, args).await;
        }
        if tool == agent_hears::HEAR {
            return self.hear_file(principal, args).await;
        }
        if tool == agent_marks::DONE {
            return self.marks_done(principal, args);
        }
        if tool == "wishes" {
            return self.wishes_of(principal);
        }
        if grant == AGENT_MEMORY {
            let offered = self.memory_tools().into_iter().find(|contribution| contribution.tool.name == tool);
            let contribution = offered.ok_or_else(|| crate::tr!(always_on::memory_is_off))?;
            let context = crate::dialog::connectors::ToolContext {
                principal: principal.clone(),
                cancel: tokio_util::sync::CancellationToken::new(),
                ear: None,
                origin: None,
                told: Default::default(),
            };
            return (contribution.run)(args.clone(), context).await.map_err(|error| error.to_string());
        }
        if timed(tool) {
            let clock = self.clock_for(principal).ok_or_else(|| crate::tr!(always_on::only_agent_duowave))?;
            let input = Value::Object(args.clone());
            let asker = self.asker_in(principal, args.get("work").and_then(Value::as_str));
            let answer = crate::clock::tools::call(&clock, &asker, tool, &input)?;
            return Ok(answer.to_string());
        }
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .map(|text| text.trim().chars().take(TEXT_MAX).collect::<String>())
                .filter(|text| !text.is_empty())
        };
        let needed = |key: &str| text(key).ok_or_else(|| crate::tr!(works::field_field_is, field = key));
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
                let line = self.line_of(principal);
                line.step(&task, &self.shown(&line, &needed("line")?), state);
                // The tail of the task's last answered sheet (docs/plans/landing-chat-tasks.md §7).
                if let Some(outcome) = text("outcome").filter(|outcome| !outcome.trim().is_empty()) {
                    line.emit(SystemEvent::Tail { work: task.clone(), text: self.shown(&line, &outcome) });
                }
                // DuoWave's own work only takes the step: it ends when its answer does.
                Ok(if state.going() || ours(&task) { "noted" } else { "ended" }.into())
            }
            "task_plan" => {
                let task = needed("task")?;
                let entries = crate::talk::plans::entries_of(args.get("entries").unwrap_or(&Value::Null));
                if entries.iter().all(|entry| entry.text.trim().is_empty()) {
                    return Err(crate::tr!(works::field_field_is, field = "entries"));
                }
                let line = self.line_of(principal);
                if !ours(&task) && !locked(&line.works).contains_key(&task) {
                    line.card(&task, &task, None);
                }
                // The numbers it gets, for task_place (docs/plans/continuous-talk-b9.md, step 4): as the layer will
                // make it from the plan the work has now.
                let numbered = self.talk().and_then(|talk| {
                    let id = talk.work_of(crate::talk::systems::SYSTEM_EXECUTOR, &format!("{}/{task}", line.id));
                    let before = id.and_then(|id| talk.works.get(&id)).and_then(|work| work.plan);
                    let from = crate::talk::plans::PlanFrom::Tool;
                    crate::talk::plans::Plan::made(entries.clone(), None, from, before.as_ref(), None, 0)
                });
                line.emit(SystemEvent::Plan { work: task, entries, sub: text("sub"), own: false });
                Ok(match numbered {
                    Some(plan) => format!("noted; the plan:\n{}", plan.lines()),
                    None => "noted".into(),
                })
            }
            // The person's words into the task's plan (docs/plans/continuous-talk-b9.md, step 4): the doer places them.
            "task_place" => {
                let task = needed("task")?;
                let place = crate::talk::plans::Place::of(&Value::Object(args.clone()));
                let line = self.line_of(principal);
                let talk = self.talk().ok_or_else(|| crate::tr!(works::there_is_no_such_duowave))?;
                let work = talk
                    .work_of(crate::talk::systems::SYSTEM_EXECUTOR, &format!("{}/{task}", line.id))
                    .ok_or_else(|| crate::tr!(works::there_is_no_such_duowave))?;
                let (work, n) = talk.plan_place(&work, &place)?;
                let plan = work.plan.as_ref().map(|plan| plan.lines()).unwrap_or_default();
                let placed = format!("placed as step {n}; the plan:\n{plan}");
                Ok(match work.state.paused() {
                    true => format!("{placed}\n{}", crate::tr!(own_agent::task_task_held, task = task)),
                    false => placed,
                })
            }
            "project_start" | "project_way" => {
                let task = needed("task")?;
                let work = crate::plugins::workshop::bench::BenchTasks::work_of(self, principal, Some(&task))?
                    .ok_or_else(|| crate::tr!(works::there_is_no_such_duowave))?;
                let chat =
                    self.talk().and_then(|talk| talk.chat()).ok_or_else(|| crate::tr!(works::projects_are_not))?;
                if tool == "project_way" {
                    let way = needed("way")?;
                    let project = chat.set_way_for_agent(principal, &work, &way).map_err(|error| error.message)?;
                    return Ok(format!("kept: things in «{}» are made as {way}", project.title));
                }
                let (project, made) = chat
                    .start_project_for_agent(&principal.id, &work, &needed("title")?)
                    .map_err(|error| error.message)?;
                Ok(project_words(&project, made))
            }
            "ask_yes_no" | "ask_choice" => {
                let question = needed("question")?;
                if text("task").is_none() {
                    if let Some(words) = self.name_the_task(&self.line_of(principal)) {
                        return Err(words);
                    }
                }
                // A question with a sheet is a gate, never the agent's own.
                let gate = args.get(super::sheet::ARGUMENT).is_some_and(Value::is_object);
                let home = self.line_of(principal).home_waits(text("task").as_deref()).filter(|_| !gate);
                if let Some(home) = home {
                    return Err(super::home_asks::first(&home));
                }
                let most = self.line_of(principal).ask_wait(gate, text("task").as_deref());
                let wait = args
                    .get("wait")
                    .and_then(Value::as_u64)
                    .map(|seconds| Duration::from_secs(seconds.clamp(5, most.as_secs())))
                    .unwrap_or(most);
                let options = if tool == "ask_choice" { Some(options_of(args)?) } else { None };
                let asked = match &options {
                    Some(options) => format!("{question} ({})", options.join(" / ")),
                    None => question.clone(),
                };
                let (key, _) = self.path_of(principal, text("task").as_deref());
                let until = crate::utils::time::now_ms() + wait.as_millis() as u64;
                // The agent's own question asked again while it is open (its harness gave up on the call that asked
                // it): it waits on the same answer, and goes out to nobody anew (the re-check of 11.12, N38: the same
                // ask_choice said aloud twice, two minutes apart).
                let expects = match &options {
                    Some(options) => Expects::Choice { options: options.clone() },
                    None => Expects::YesNo,
                };
                let again = !gate && self.line_of(principal).still_asks(text("task").as_deref(), &question, &expects);
                if again {
                    tracing::info!(target: "mcp", "agent {}: {tool} asked again while open: not sent anew", principal.name);
                } else if self.hushed() {
                    let line = crate::tr!(works::name_asks_question, name = &principal.name, question = &asked);
                    self.out().question(&principal.id, &key, &line, until).await;
                } else {
                    self.out().question(&principal.id, &key, &asked, until).await;
                }
                let line = self.line_of(principal);
                let task = text("task");
                // The sheet before the action (docs/plans/landing-chat-tasks.md §5): the agent's part, the hub's facts.
                let sheet = args.get(super::sheet::ARGUMENT).filter(|sheet| sheet.is_object()).map(|given| {
                    let mut facts = vec![(crate::tr!(works::agent), principal.name.clone())];
                    if let Some(task) = &task {
                        facts.push((crate::tr!(own_agent::task), task.clone()));
                    }
                    let hub = super::sheet::Hub {
                        who: line.who(),
                        wants: question.trim_end_matches('?').to_string(),
                        peek: None,
                        code: None,
                        icon: None,
                        facts,
                        yes: super::sheet::Yes::Allow,
                        always: false,
                    };
                    super::sheet::build(Some(given), hub)
                });
                Ok(match options {
                    Some(options) => line.choose(&question, options, task.as_deref(), wait, sheet).await,
                    None => line.ask(&question, task.as_deref(), wait, sheet).await.into(),
                })
            }
            "show_card" => self.show_card(principal, args).await,
            "card_update" => self.card_update(principal, args),
            _ => Err(crate::tr!(works::there_is_no_such, tool = tool)),
        }
    }
}

/// The person's answer to an outward shared tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Allowed {
    No,
    Once,
    Always,
}

/// The `state` rows of «Всегда можно»: one an agent's key, the tools it may call with no question.
const ALWAYS_KIND: &str = "agent-always";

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
        Reason::Unsaid => "it did not sound to its end",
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

/// A shared tool's arguments and the line's task they name. `task` names the line's task, unless the tool has a field
/// `task` of its own (`work_start`, `wait_for_computer`): then it is the tool's, and the task is the only going one.
fn task_taken(
    contribution: &crate::dialog::connectors::ToolContribution,
    args: &Map<String, Value>,
) -> (Map<String, Value>, Option<String>) {
    let own = contribution.tool.parameters.get("properties").and_then(|fields| fields.get("task")).is_some();
    let mut arguments = args.clone();
    // The tools for works name it by a field of its own: their `task` and `work` are other works'.
    if let Some(named) = args.get(crate::talk::home_tools::FROM).and_then(Value::as_str) {
        return (arguments, Some(named.to_string()));
    }
    if own {
        return (arguments, None);
    }
    let named = arguments.remove("task").and_then(|task| task.as_str().map(str::to_string));
    (arguments, named)
}

impl HomeLine {
    /// A shared tool (docs/plans/agent-first.md, §7) through the one control: the grant, then the mark (`outward`
    /// asks «Разрешить?» with a tap), then the tool with the key's own principal. Each call is written down: a step of
    /// the task it names or the agent's only going one, else `home.call`.
    async fn call_shared(
        &self,
        principal: &Principal,
        contribution: crate::dialog::connectors::ToolContribution,
        arguments: Map<String, Value>,
        named: Option<String>,
        sheet: Option<Value>,
    ) -> Result<String, String> {
        use crate::dialog::connectors::Mark;
        use crate::talk::sheet::Word;
        let name = contribution.tool.name.clone();
        let Some(using) = contribution.line else {
            return Err(crate::tr!(works::there_is_no_such, tool = &name));
        };
        // «Всегда можно» of an app's tool is the app's: another app's tool of the same name asks again.
        let kept_as = match &contribution.app {
            Some(app) => format!("{app}:{name}"),
            None => name.clone(),
        };
        let line = self.line_of(principal);
        let task = self.task_of_call(&line, named.as_deref());
        let sheeted = sheet.is_some();
        if !crate::core::identity::can(Some(principal), using.grant) {
            let why = crate::tr!(works::this_key_has, right = title_of(using.grant));
            self.written(principal, task.as_deref(), &name, using.mark, Err(&why), sheeted);
            return Err(why);
        }
        // The rule line of the work's project, or of the task (docs/plans/projects-board.md, §5): on — asked here even
        // after the home's «Всегда можно»; off — not asked here; none — the home's rights. In a project the sheet
        // offers no «Всегда можно»: the rule line is its one switch.
        let ruled =
            task.as_deref().and_then(|task| self.talk().and_then(|talk| talk.rules_of_system_task(&line.id, task)));
        let in_project = ruled.as_ref().is_some_and(|(_, project)| *project);
        let always = using.mark == Mark::Outward
            && match ruled.as_ref().and_then(|(rules, _)| rules.ask_send) {
                Some(asks) => !asks,
                None => self.always(principal).contains(&kept_as),
            };
        let mut heard = None;
        if using.mark == Mark::Outward && !always {
            let spoken = self.spoken(contribution.app.as_deref(), &name, &contribution.tool.parameters);
            let named = spoken.named();
            let request = named.request(&arguments);
            if self.hushed() {
                let note = crate::tr!(own_agent::name_asks_question, name = &principal.name, question = &request);
                let _ = (self.notify)(note).await;
            }
            let mut hub = self.tool_hub(&line, &named, &arguments, !in_project);
            if ruled.as_ref().is_some_and(|(rules, _)| rules.ask_send == Some(true)) || in_project {
                hub.facts.push((crate::tr!(works::rule), crate::tr!(works::ask_in_this)));
            }
            let built = super::sheet::build(sheet.as_ref(), hub);
            let step = step_of(&name, &arguments);
            let (allowed, answer) =
                line.allow_tool(&request, &step, task.as_deref(), ALLOW_WAIT, Some(built), !in_project).await;
            match allowed {
                Allowed::No => {
                    line.settle(&answer, word_of(&answer.said), None);
                    let why = "not called: the person did not allow it".to_string();
                    self.written(principal, task.as_deref(), &name, using.mark, Err(&why), sheeted);
                    return Err(why);
                }
                Allowed::Once => {}
                Allowed::Always => self.allow_always(principal, &kept_as),
            }
            heard = Some(answer);
        }
        // The work's origin: a tool that acts on a station acts on the one the work was asked from, when it was one.
        let origin = task
            .as_deref()
            .and_then(|task| self.talk().and_then(|talk| talk.system_work(&format!("{}/{task}", line.id))))
            .map(|work| work.origin);
        let call = self
            .talk()
            .map(|talk| super::home_asks::Call::begin(talk, line.clone(), &name, task.clone(), principal, self.out()));
        let context = crate::dialog::connectors::ToolContext {
            principal: principal.clone(),
            cancel: tokio_util::sync::CancellationToken::new(),
            ear: None,
            origin,
            told: call.as_ref().map(|call| crate::dialog::connectors::Told::in_call(call.id())).unwrap_or_default(),
        };
        let answer = (contribution.run)(arguments, context).await.map_err(|error| error.to_string());
        // A question the home has about it is seen through: by the person's own words, or by asking them.
        let answer = match call {
            Some(call) => call.settled(answer).await,
            None => answer,
        };
        if let Some(heard) = &heard {
            match &answer {
                Ok(_) => line.settle(heard, Word::Done, None),
                // «Не вышло» in the hub's words only: the reason is the model's, and the agent tells it in its own.
                Err(_) => line.settle(heard, Word::Failed, None),
            }
        }
        self.written(
            principal,
            task.as_deref(),
            &name,
            using.mark,
            answer.as_ref().map(|_| ()).map_err(String::as_str),
            sheeted,
        );
        answer
    }

    /// The hub's part of a tool's sheet (docs/plans/landing-chat-tasks.md §5): whose the step is, the action, the
    /// call's arguments, all in the maker's words (`sheet::Named`); with nothing from the agent, the head «… хочет
    /// воспользоваться «Радио»: …» and the arguments as rows.
    fn tool_hub(
        &self,
        line: &AgentLine,
        named: &super::sheet::Named,
        arguments: &Map<String, Value>,
        always: bool,
    ) -> super::sheet::Hub {
        let mut facts = named.facts();
        facts.extend(named.arguments(arguments));
        super::sheet::Hub {
            who: line.who(),
            wants: named.wants(),
            peek: named.rows(arguments),
            code: None,
            icon: None,
            facts,
            yes: super::sheet::Yes::Allow,
            always,
        }
    }

    /// The outward tools this agent's key may call with no question: «Всегда можно».
    fn always(&self, principal: &Principal) -> Vec<String> {
        self.always_of(&principal.id)
    }

    /// The same by the key's id: the agent's window in «Подключения» shows them.
    pub fn always_of(&self, key: &str) -> Vec<String> {
        let Some((db, _)) = self.desk.get() else { return Vec::new() };
        let items: Option<String> = db
            .with(|c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT items FROM state WHERE kind = ?1 AND device = ?2",
                    rusqlite::params![ALWAYS_KIND, key],
                    |row| row.get(0),
                )
                .optional()
            })
            .ok()
            .flatten();
        items.and_then(|items| serde_json::from_str(&items).ok()).unwrap_or_default()
    }

    /// An event of the home's agents in the one journal (rule 4), from DuoWave itself.
    pub fn write_course(&self, kind: &str, data: Value) {
        use crate::course::{self, Event, How};
        let Some((db, _)) = self.desk.get() else { return };
        let event = Event::new(course::course_or_new(None), kind, course::DUOWAVE.to_string(), How::Said).data(data);
        db.course().write(event);
    }

    /// «Всегда можно» of a key as its window shows it, in the same words for people as the sheet: each kept key with
    /// the action's title and whose it is, or whose it is alone when the action has no title.
    pub fn always_shown_of(&self, key: &str) -> Vec<AlwaysShown> {
        self.always_of(key)
            .into_iter()
            .map(|kept| {
                let (app, tool) = match kept.split_once(':') {
                    Some((app, tool)) => (Some(app), tool),
                    None => (None, kept.as_str()),
                };
                let spoken = self.spoken(app, tool, &Value::Null);
                let (title, sub) = match spoken.named().action() {
                    Some(action) => (action, spoken.owner.clone()),
                    None => (spoken.owner.clone(), String::new()),
                };
                AlwaysShown { key: kept.clone(), title, sub }
            })
            .collect()
    }

    /// «Всегда можно» taken back: the tool asks this agent again. Written down (rule 4). Whether it was there.
    pub fn forget_always(&self, key: &str, tool: &str) -> bool {
        use crate::course::{self, kinds, Event, How};
        let Some((db, _)) = self.desk.get() else { return false };
        let mut tools = self.always_of(key);
        let before = tools.len();
        tools.retain(|known| known != tool);
        if tools.len() == before {
            return false;
        }
        let items = serde_json::to_string(&tools).unwrap_or_else(|_| "[]".into());
        let kept = db.with(|c| {
            c.execute(
                "UPDATE state SET items = ?3, updated_at = ?4 WHERE kind = ?1 AND device = ?2",
                rusqlite::params![ALWAYS_KIND, key, items, crate::utils::time::now_iso()],
            )
        });
        if kept.is_err() {
            return false;
        }
        let event = Event::new(
            course::course_or_new(course::current().as_deref()),
            kinds::HOME_CALL,
            course::agent(key),
            How::Said,
        )
        .data(json!({ "tool": tool, "always": false }));
        db.course().write(event);
        true
    }

    /// «Всегда можно» kept for this key and this tool, and written down (rule 4): the person may want to see it later.
    fn allow_always(&self, principal: &Principal, tool: &str) {
        use crate::course::{self, kinds, Event, How};
        let Some((db, _)) = self.desk.get() else { return };
        let mut tools = self.always(principal);
        if !tools.iter().any(|known| known == tool) {
            tools.push(tool.to_string());
        }
        let items = serde_json::to_string(&tools).unwrap_or_else(|_| "[]".into());
        let kept = db.with(|c| {
            c.execute(
                "INSERT INTO state (kind, device, items, updated_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (kind, device) DO UPDATE SET items = excluded.items, updated_at = excluded.updated_at",
                rusqlite::params![ALWAYS_KIND, principal.id, items, crate::utils::time::now_iso()],
            )
        });
        if let Err(error) = kept {
            tracing::warn!(target: "mcp", "«Всегда можно» for {} not kept: {error}", principal.id);
            return;
        }
        let event = Event::new(
            course::course_or_new(course::current().as_deref()),
            kinds::HOME_CALL,
            course::agent(&principal.id),
            How::Said,
        )
        .data(json!({ "tool": tool, "always": true }));
        db.course().write(event);
    }

    /// A shared tool's call in the one journal (rule 4): a step of a DuoWave task's work, else `home.call`.
    fn written(
        &self,
        principal: &Principal,
        task: Option<&str>,
        tool: &str,
        mark: crate::dialog::connectors::Mark,
        outcome: Result<(), &str>,
        sheeted: bool,
    ) {
        use crate::course::{self, kinds, Event, How, Owner};
        let Some((db, _)) = self.desk.get() else { return };
        let who = course::agent(&principal.id);
        let work = task.filter(|task| ours(task)).and_then(|task| {
            let talk = self.talk()?;
            talk.work_of(crate::talk::systems::SYSTEM_EXECUTOR, task)
        });
        // A call that carried a sheet says so: the sheet was taken out before the tool got it.
        let marked = |mut data: Value| {
            if sheeted {
                data["sheet"] = json!(true);
            }
            data
        };
        let event = match (&work, outcome) {
            (Some(work), Ok(())) => {
                let course = course::course_of(db, Owner::Work, work).unwrap_or_default();
                Event::new(course, kinds::STEP_TOOL, who, How::Seen)
                    .work(work.clone())
                    .text(tool.to_string())
                    .data(marked(json!({ "tool": tool, "mark": mark.as_str(), "ok": true })))
            }
            (Some(work), Err(why)) => {
                let course = course::course_of(db, Owner::Work, work).unwrap_or_default();
                Event::new(course, kinds::STEP_DENIED, who, How::Seen)
                    .work(work.clone())
                    .text(format!("{tool}: {why}"))
                    .data(marked(json!({ "tool": tool, "mark": mark.as_str(), "why": why })))
            }
            (None, outcome) => {
                let mut data = json!({ "tool": tool, "mark": mark.as_str(), "ok": outcome.is_ok() });
                if let Err(why) = outcome {
                    data["why"] = json!(why);
                }
                Event::new(course::course_or_new(course::current().as_deref()), kinds::HOME_CALL, who, How::Seen)
                    .data(marked(data))
            }
        };
        db.course().write(event);
    }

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
            return Err(crate::tr!(works::there_is_no_such, tool = &passed.name));
        };
        let line = self.line_of(principal);
        let mut arguments = args.clone();
        let task = self.task_of_call(&line, passed.take_task(&mut arguments).as_deref());
        let (arguments, sheet) =
            if passed.asks { sheet_taken(&passed.tool.input_schema, arguments) } else { (arguments, None) };
        let used = passed.used(&arguments);
        let mut heard = None;
        if passed.asks {
            // A server's words for people: its title, its tool's `title` (MCP's, or the annotations'), its fields' titles.
            let labels = super::sheet::schema_labels(&passed.tool.input_schema);
            let action =
                passed.tool.title.as_deref().or(passed.tool.annotations.as_ref().and_then(|a| a.title.as_deref()));
            let named = super::sheet::Named { owner: &passed.server_title, app: false, action, labels: &labels };
            let request = named.request(&arguments);
            if self.hushed() {
                let note = crate::tr!(own_agent::name_asks_question, name = &principal.name, question = &request);
                let _ = (self.notify)(note).await;
            }
            let hub = self.tool_hub(&line, &named, &arguments, false);
            let built = super::sheet::build(sheet.as_ref(), hub);
            let step = step_of(&passed.name, &arguments);
            let danger = passed.danger.unwrap_or(Danger::Outside);
            let answer = line.allow(&request, &step, danger, task.as_deref(), ALLOW_WAIT, Some(built)).await;
            if answer.said != "yes" {
                line.settle(&answer, word_of(&answer.said), None);
                if let Some(task) = &task {
                    line.used(task, used, None);
                }
                return Err("not called: the person did not allow it".into());
            }
            heard = Some(answer);
        }
        if let Some(task) = &task {
            line.used(task, used, Some(passed.step()));
        }
        let whose = task.as_deref().and_then(|task| {
            let talk = self.talk()?;
            let work = talk.system_work(&format!("{}/{task}", line.id))?;
            Some(talk.chat()?.owner_of_work(&work))
        });
        let called = servers.call(&passed, arguments, principal, whose).await;
        if let Some(heard) = &heard {
            match &called {
                Ok(called) if !called.failed => line.settle(heard, crate::talk::sheet::Word::Done, None),
                // «Не вышло» in the hub's words only: the reason is the model's, and the agent tells it in its own.
                Ok(_) | Err(_) => line.settle(heard, crate::talk::sheet::Word::Failed, None),
            }
        }
        let called = called?;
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
            .ok_or_else(|| crate::tr!(works::field_field_is, field = "task"))?;
        let late = !line.knows(task) && line.awaits_card(task);
        if !line.knows(task) && !late {
            return Err(crate::tr!(own_agent::there_is_no, task = task));
        }
        if line.refusals(task) >= REFUSALS_MAX {
            return Err(crate::tr!(own_agent::no_more_cards));
        }
        // After the answer a card shows what the answer said: a file would be a new thing of a task that is over.
        let mut args = args.clone();
        if late {
            args.remove("file");
        }
        let args = &args;
        let size = serde_json::to_string(args).map_or(usize::MAX, |text| text.len());
        let shaped = if size > agent_cards::CALL_MAX {
            Err(vec![crate::tr!(own_agent::card_is_over)])
        } else {
            // Its words name the person's paths; a file or a picture keeps the machine's, which the card takes.
            let shown = match self.shared_home.get().filter(|_| line.own()) {
                Some(home) => agent_cards::words_with_paths(args, home),
                None => args.clone(),
            };
            agent_cards::shape(&shown, line.own())
        };
        let mut shaped = match shaped {
            Ok(shaped) => shaped,
            Err(problems) => {
                if let Some((db, _)) = self.desk.get() {
                    let work = self.talk().and_then(|talk| talk.system_work(&format!("{}/{task}", line.id)));
                    let from = format!("agent:{}", line.id);
                    agent_cards::note_missing(
                        db,
                        &agent_cards::missing_parts(args),
                        &from,
                        work.map(|work| work.id).as_deref(),
                    );
                }
                let mut said = problems.join("\n");
                if line.refuse(task) >= REFUSALS_MAX {
                    said.push('\n');
                    said.push_str(&crate::tr!(own_agent::this_is_third));
                }
                return Err(said);
            }
        };
        let talk = self.talk().ok_or_else(|| crate::tr!(own_agent::duowave_is_not))?;
        let work = talk
            .system_work(&format!("{}/{task}", line.id))
            .ok_or_else(|| crate::tr!(own_agent::there_is_no_such, task = task))?;
        if late {
            line.card_came(task);
        }
        let count = shaped.parts.get("items").and_then(Value::as_array).map_or(0, Vec::len);
        self.take(&work.id, &mut shaped, line.own()).await;
        // A file the card carries is a thing the work made (docs/plans/landing-chat-tasks.md §8): at the work's end
        // the chat shows it on a sheet «Открыть».
        if let Some(address) = shaped.parts.get("file").and_then(|file| file.get("address")).and_then(Value::as_str) {
            let known = work.made.iter().any(|thing| thing.id == address);
            if !known {
                let title = shaped.parts["file"].get("title").and_then(Value::as_str).map(str::to_string);
                let name = address.rsplit('/').next().unwrap_or(address).to_string();
                let thing = crate::talk::works::Made {
                    kind: crate::talk::works::made::FILE.into(),
                    id: address.to_string(),
                    title: title.unwrap_or(name),
                    at: crate::utils::time::now_ms(),
                };
                talk.made(&work.id, thing);
            }
        }
        let missing = shaped.unpictured();
        keep_card(&talk, &work, shaped)?;
        if late {
            // One card is asked for: nothing more to say of it.
            line.card_kept(task);
            return Ok("shown".into());
        }
        // Things left without a picture of their own (the hand checks of 12.12: the films of a cinema came without their
        // pages, then with pages the site would not give DuoWave, though the agent had read them and their posters):
        // said once a task, after the pages were looked at, the agent's to judge.
        if missing > 0 && line.remind(task) {
            return Ok(crate::tr!(own_agent::shown_missing_of, missing = missing, count = count));
        }
        Ok("shown".into())
    }

    /// The card DuoWave laid out of a task's answer for an agent that has none of its tools (talk/card_check.rs): the
    /// same way as the agent's own, its pictures from the links' own pages.
    pub(super) async fn show_laid(
        &self,
        line: &AgentLine,
        task: &str,
        card: &Map<String, Value>,
    ) -> Result<(), String> {
        let mut card = card.clone();
        for item in card.get_mut("items").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(item) = item.as_object_mut() {
                item.remove(crate::talk::given::PAGE);
            }
        }
        let mut shaped = agent_cards::shape(&card, false).map_err(|problems| problems.join("\n"))?;
        let talk = self.talk().ok_or("DuoWave is not running")?;
        let work = talk.system_work(&format!("{}/{task}", line.id)).ok_or_else(|| format!("no work {task}"))?;
        self.take(&work.id, &mut shaped, false).await;
        keep_card(&talk, &work, shaped)
    }

    /// `card_update` (docs/plans/widgets-apps.md, §9): a new look of a card a person pinned to a desk, in show_card's
    /// format; only the agent's own card. Its pictures and file are left out: a desk card has no work's folder. The
    /// panels showing it read it again (`desk.card`), and the log gets `card.updated`, never the card.
    fn card_update(&self, principal: &Principal, args: &Map<String, Value>) -> Result<String, String> {
        use crate::talk::pinned;
        let (db, events) = self.desk.get().ok_or_else(|| crate::tr!(own_agent::duowave_is_not))?;
        let id = args.get("id").and_then(Value::as_str).map(str::trim).unwrap_or_default();
        if id.is_empty() {
            return Err(crate::tr!(works::field_field_is, field = "id"));
        }
        let agent = pinned::agent_id(&principal.id);
        let found = pinned::pinned(db, id).ok().flatten().filter(|card| card.agent == agent);
        let Some(card) = found else {
            let yours: Vec<String> = self.pinned_of(principal).iter().map(|card| card.id.clone()).collect();
            let yours = if yours.is_empty() { crate::tr!(services::none) } else { yours.join(", ") };
            return Err(crate::tr!(services::no_card_of, id = id, yours = yours));
        };
        let Some(given) = args.get("card").and_then(Value::as_object) else {
            return Err(crate::tr!(works::field_field_is, field = "card"));
        };
        if serde_json::to_string(given).map_or(usize::MAX, |text| text.len()) > agent_cards::CALL_MAX {
            return Err(crate::tr!(own_agent::card_is_over));
        }
        let mut shaped = agent_cards::shape(given, false).map_err(|problems| problems.join("\n"))?;
        // Left out: what the agent gave, not a page DuoWave would have looked at for an item's picture.
        let given = |source: &Source| !matches!(source, Source::Page(page) if page.given.is_none());
        let left_out = shaped.pictures.iter().any(|(_, source)| given(source)) || shaped.file.is_some();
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
                crate::tr!(services::card_was_not)
            })?
            .ok_or_else(|| crate::tr!(services::that_card_is))?;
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
                    let name = title.unwrap_or_else(|| source.name());
                    // A film or another kind a card does not carry, in the home's own folders: it is among the work's
                    // results beside the card, not left with the agent (26.12).
                    let theirs =
                        own && matches!(source, Source::Path(_)) && why == super::agent_media::not_taken_kind();
                    match theirs {
                        true => shaped.file_named(&name),
                        false => shaped.file_stays(&name),
                    }
                }
            }
        }
    }
}

/// The card, its pictures taken, kept with its work and shown there.
fn keep_card(talk: &TalkLayer, work: &crate::talk::works::Work, shaped: agent_cards::Shaped) -> Result<(), String> {
    let card = shaped.kept(&work.title, crate::utils::time::now_ms());
    let problems = crate::bus::cards::check(&card.parts);
    if !problems.is_empty() {
        // The format passed and its parts did not: ours to mend, not the agent's.
        tracing::warn!(target: "mcp", "the card of work {} has parts the panel does not draw: {problems:?}", work.id);
        return Err(problems.join("\n"));
    }
    talk.show_card(&work.id, card);
    Ok(())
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
        return Err(crate::tr!(own_agent::options_2_to));
    }
    if options.iter().any(|option| option.chars().count() > OPTION_MAX) {
        return Err(crate::tr!(own_agent::options_each_option, max = OPTION_MAX));
    }
    Ok(options)
}

/// The going task of this line that goes on with the ended work `work` (`from_work`): its id at the line (`dw-…`).
fn follow_up_of(talk: &TalkLayer, line: &str, work: &str) -> Option<String> {
    let prefix = format!("{line}/");
    talk.works()
        .all(None, None)
        .into_iter()
        .filter(|next| next.from_work.as_deref() == Some(work) && !next.ended())
        .find_map(|next| next.target.as_deref().and_then(|target| target.strip_prefix(&prefix)).map(str::to_string))
}

/// `show_card` as `tools/list` gives it: the format («format 1») with one example, and the kit's parts (format 2)
/// named with their words from `PARTS`. Every agent's model reads this.
fn show_card_tool() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let description = format!(
        "Show the person what you found as a card in DuoWave's chat (format 1), for a task. Use it when the result is \
things (films, goods, tickets, news), numbers, a trend or a file, before your final answer. It shows and does not \
wait: to make the person choose, use ask_choice. Each call replaces the task's card, so a card sent while you work can \
show progress. A button sends you its own words when tapped. Give each thing that has a look of its own its picture \
and the link to its own page: with no picture, DuoWave takes the preview picture of that page (not of a page many \
things share). Pictures and links: https only. \
Example: {{\"task\": \
\"dw-1a2b3c4d\", \"say\": \"Нашёл три фильма.\", \"items\": [{{\"title\": \"Тихий берег\", \"sub\": \"драма, 1 ч 52 \
мин\", \"value\": \"8,1\", \"picture\": \"https://…/poster.jpg\", \"link\": \"https://…\", \"button\": \"Сеансы\"}}]}}. \
Or give DuoWave's own parts in `parts` (format 2): {{\"task\": \"dw-1a2b3c4d\", \"parts\": {{\"big\": \"+7°\", \"cap\": \
\"Москва, ясно\"}}}}. The parts: {}.",
        super::thinking_card::parts_named()
    );
    json!({ "name": "show_card",
        "description": description,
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
agent may give a path in /opt/data/DuoWave/, and any agent the name g-… of a picture a tool gave."),
                    "link": text("An https:// address the person opens."),
                    "button": text("The words of one button, up to 40 characters."),
                    "picked": { "type": "boolean", "description": "The one thing taken of the list, as one of three \
flights: ringed, «выбрано». At most one." } } } },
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
XLSX, DOCX, TXT or MD; by its path also a page (HTML) with all it needs beside it, nothing from the network.", "properties": {
                "url": text("Its https:// address."),
                "path": text("The name g-… of a thing a tool of DuoWave gave you; the built-in agent also a path in \
/opt/data/DuoWave/."),
                "title": text("Its title.") } },
            "buttons": { "type": "array", "maxItems": 3, "description": "Up to 3 replies; each sends you its words.",
                "items": { "type": "object", "required": ["text"], "properties": { "text": text("Up to 40 characters.") } } },
            "parts": { "type": "object", "description": "DuoWave's own parts (format 2), as the description names \
them; pictures, files and replies come by format 1." } } } })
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

/// The `wait` of a question's call, by its agent's harness (`AgentLine::ask_wait`): the numbers the agent reads are the
/// ones the call keeps.
fn wait_field(harness: Harness) -> Value {
    let open = harness.open_wait().as_secs();
    let gate = ON_PERSON.as_secs();
    let sheet = if open == gate { String::new() } else { format!(" With a sheet: 5 to {gate}; none: {gate}.") };
    json!({ "type": "integer", "description": format!("Seconds this call waits, 5 to {open}; none: {open}.{sheet} The \
question stays open after it, and its answer comes to you in the task.") })
}

/// `ask_choice` as `tools/list` gives it.
fn ask_choice_tool(harness: Harness) -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    json!({ "name": "ask_choice",
        "description": "Ask the person to choose one of a few options, and wait: the answer is the option's words, or \
their own. A question about a task stays open with the person until they answer: when the call ends first, it says \
so, and the answer comes to you in the task later. Use it when the person must choose before you go on; to show \
results, use show_card. Example: {\"task\": \"dw-1a2b3c4d\", \"question\": \"Какой сеанс?\", \"options\": \
[\"16:30\", \"19:30\", \"21:45\"]}",
        "inputSchema": { "type": "object", "required": ["question", "options"], "properties": {
            "question": text("The question, one sentence."),
            "options": { "type": "array", "minItems": 2, "maxItems": 6, "items": { "type": "string" },
                "description": "2 to 6 short options, up to 60 characters each." },
            "task": text("The task it is about, as in show_card."),
            "room": text("A device or room."),
            "wait": wait_field(harness),
            "sheet": super::sheet::schema() } } })
}

/// An agent's line as a work system: its tasks are works begun outside, its questions the works' questions.
pub struct AgentLine {
    id: String,
    title: String,
    works: Mutex<HashMap<String, Seen>>,
    /// The calls waiting for a question's answer, by the question's id: each with its own mark, as the same question
    /// asked again while an earlier call still waits on it waits beside it (the re-check of 11.12, N38).
    waiting: Mutex<HashMap<String, Vec<Waiting>>>,
    listeners: Mutex<Vec<SystemListener>>,
    next: AtomicU64,
    /// DuoWave's own agent, the built-in one (agent_link.rs, `own`): its paths in the shared folders are taken.
    own: AtomicBool,
    /// The cards refused, by task.
    refused: Mutex<HashMap<String, u32>>,
    /// How far each of DuoWave's tasks came, as the agent said with its last `task_step` (docs/plans/home-questions.md).
    how_far: Mutex<HashMap<String, HowFar>>,
    /// The tasks told of their cards' bare things, once a task.
    reminded: Mutex<HashSet<String>>,
    /// The home's passport, read into every task's note.
    passport: Weak<crate::talk::passport::Passport>,
    /// A sheet's head names the character, not the agent: the simple agent and a box (docs/plans/landing-chat-tasks.md
    /// §5, «Code builds the head»).
    character: AtomicBool,
    /// The home's memory, as the home line holds it: the character's name now.
    memory: Arc<OnceLock<Weak<crate::memory::MemoryService>>>,
    /// The home's skills, as the home line holds them: the kinds of answers a task's note names.
    skills: Arc<OnceLock<Weak<crate::agent_skills::SkillStore>>>,
    /// The talk, as the home line holds it: a gate whose wait runs out is kept there (docs/plans/projects-board.md, §4).
    talk: Arc<OnceLock<Weak<TalkLayer>>>,
    /// The agent's own questions about a task, open with the person from their asking until answered or replaced (the
    /// hand check of 11.12, finding 24: past their call; the re-check N38: and while a call still waits, as a harness
    /// may give up on that call and ask again), by id.
    open: Mutex<HashMap<String, Open>>,
    /// An answer to an open question that could not come into its work (a task the agent shows itself takes no words):
    /// the agent's next asking of the same question in the same task gets it at once.
    answered: Mutex<HashMap<(String, String), Reply>>,
    /// How long its agent's harness lets one call run: what a question's call waits follows from it.
    harness: Mutex<Harness>,
    /// Its agent has called a tool here since the hub's start: it has DuoWave's tools.
    came: AtomicBool,
    /// The ended tasks whose card was asked for (docs/plans/chat-flow.md, section 2): `show_card` alone is let through
    /// for them, once, for a short time.
    late: Mutex<HashMap<String, LateCard>>,
}

/// An ended task's card may still come.
struct LateCard {
    until: std::time::Instant,
    /// A good one is being kept: no other is taken.
    taken: bool,
    /// It stands with the task.
    kept: bool,
    /// Tells of `kept`.
    here: Arc<tokio::sync::Notify>,
}

/// A call waiting for a question's answer: its mark, and where the answer goes.
type Waiting = (u64, oneshot::Sender<Reply>);

/// An agent's own question that stays open with the person: its task, its words and what it expects.
struct Open {
    work: String,
    text: String,
    expects: Expects,
    /// It is the home's, about what the agent asked it for (home_asks.rs): the agent's own never takes its place.
    home: bool,
}

/// The person's answer to a question, in the words the agent gets: an option's own words, a yes or a no, their words.
fn reply_words(reply: &Reply, expects: &Expects) -> String {
    match (reply, expects) {
        (Reply::Choice(at), Expects::Choice { options }) => options.get(*at).cloned().unwrap_or_default(),
        (Reply::Choice(at), _) => at.to_string(),
        (Reply::Free(words), _) => words.clone(),
        (Reply::Yes, _) => "yes".into(),
        (Reply::No, _) => "no".into(),
    }
}

/// A question of a line, heard: the words of the answer, the line's task it hung on and the question's id.
pub struct Heard {
    pub said: String,
    pub work: String,
    pub ask: String,
    /// It carried a sheet: its outcome is told (`AgentLine::settle`).
    pub sheet: bool,
    /// No answer came in the call's time, and the question stays open with the person (`STILL_OPEN`).
    pub open: bool,
}

impl AgentLine {
    fn new(
        id: &str,
        title: &str,
        passport: &Arc<crate::talk::passport::Passport>,
        memory: &Arc<OnceLock<Weak<crate::memory::MemoryService>>>,
        skills: &Arc<OnceLock<Weak<crate::agent_skills::SkillStore>>>,
        talk: &Arc<OnceLock<Weak<TalkLayer>>>,
    ) -> AgentLine {
        AgentLine {
            id: id.into(),
            title: title.into(),
            works: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            listeners: Mutex::new(Vec::new()),
            next: AtomicU64::new(1),
            own: AtomicBool::new(false),
            refused: Mutex::new(HashMap::new()),
            how_far: Mutex::default(),
            reminded: Mutex::new(HashSet::new()),
            passport: Arc::downgrade(passport),
            character: AtomicBool::new(false),
            memory: memory.clone(),
            skills: skills.clone(),
            talk: talk.clone(),
            open: Mutex::new(HashMap::new()),
            answered: Mutex::new(HashMap::new()),
            harness: Mutex::new(Harness::Unknown),
            came: AtomicBool::new(false),
            late: Mutex::new(HashMap::new()),
        }
    }

    /// Whether its agent has called a tool here.
    pub(super) fn has_come(&self) -> bool {
        self.came.load(Ordering::Relaxed)
    }

    /// The card of an ended task may come for this long; what is given back tells that it stands with the task.
    pub(super) fn wait_for_card(&self, task: &str, long: Duration) -> Arc<tokio::sync::Notify> {
        let here = Arc::new(tokio::sync::Notify::new());
        let until = std::time::Instant::now() + long;
        let late = LateCard { until, taken: false, kept: false, here: here.clone() };
        locked(&self.late).insert(task.to_string(), late);
        here
    }

    fn awaits_card(&self, task: &str) -> bool {
        locked(&self.late).get(task).is_some_and(|late| !late.taken && late.until > std::time::Instant::now())
    }

    /// A good card came for the ended task: no other is taken.
    fn card_came(&self, task: &str) {
        if let Some(late) = locked(&self.late).get_mut(task) {
            late.taken = true;
        }
    }

    /// It stands with the task.
    fn card_kept(&self, task: &str) {
        if let Some(late) = locked(&self.late).get_mut(task) {
            late.kept = true;
            late.here.notify_one();
        }
    }

    /// The ended task's card is waited for no more: whether it came.
    pub(super) fn waits_no_more(&self, task: &str) -> bool {
        locked(&self.late).remove(task).is_some_and(|late| late.kept)
    }

    /// How long its agent's harness lets one call run (agent_link.rs sets it for a connection).
    pub fn set_harness(&self, harness: Harness) {
        *locked(&self.harness) = harness;
    }

    /// The longest and the default wait of a question's call: one that stays open with the person — the agent's own
    /// about a task it has — answers within its harness's limit (`Harness`); a gate, or a question about no task,
    /// ends with its call, so it waits the person's time.
    fn ask_wait(&self, gate: bool, task: Option<&str>) -> Duration {
        if !gate && self.task_of(task).is_some() {
            locked(&self.harness).open_wait()
        } else {
            ON_PERSON
        }
    }

    /// How long a call may wait for the home's question on it (home_asks.rs): it stays open with the person past the
    /// call whatever its task, so the call answers within its harness's limit.
    pub(super) fn home_wait(&self) -> Duration {
        locked(&self.harness).open_wait()
    }

    /// The head of this line's sheets names the character (the simple agent, a box).
    pub fn set_character(&self, on: bool) {
        self.character.store(on, Ordering::Relaxed);
    }

    /// «Кто» of a sheet's head: the character's name for the simple agent and a box, else the agent's own.
    pub fn who(&self) -> String {
        if self.character.load(Ordering::Relaxed) || self.own() {
            if let Some(memory) = self.memory.get().and_then(Weak::upgrade) {
                return memory.answering().title;
            }
        }
        self.title.clone()
    }

    /// A sheet's question ended: the hub's first word of its outcome, and the error's line when the step failed.
    pub fn settle(&self, heard: &Heard, word: crate::talk::sheet::Word, error: Option<&str>) {
        if !heard.sheet {
            return;
        }
        self.settle_ask(&heard.work, &heard.ask, word, error);
    }

    /// The same by the task and the question's id: a question the line did not ask itself (a box's approval).
    pub fn settle_ask(&self, work: &str, ask: &str, word: crate::talk::sheet::Word, error: Option<&str>) {
        self.emit(SystemEvent::Settled {
            work: work.to_string(),
            ask: ask.to_string(),
            word: word.as_str().to_string(),
            error: error.map(str::to_string),
        });
    }

    /// The home's passport as a task's note gives it: the same for every agent, read as the household.
    pub fn passport(&self) -> Option<String> {
        let passport = self.passport.upgrade()?;
        let household = crate::core::identity::principal::household_principal(crate::core::identity::Role::Admin, None);
        Some(passport.text(&household)).filter(|text| !text.trim().is_empty())
    }

    /// The kinds of answers of this home, those switched off too (docs/plans/task-threads.md, section 16).
    pub fn answers(&self) -> Vec<crate::agent_skills::SkillInfo> {
        self.skills.get().and_then(Weak::upgrade).map(|skills| skills.answers()).unwrap_or_default()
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

    /// How many tasks the line has going (a question's or a window's own work is not a task).
    fn going_count(&self) -> usize {
        locked(&self.works).keys().filter(|task| !task.starts_with(ASKED) && !task.starts_with(VIEWED)).count()
    }

    /// The task a call is about: the one it names when the line has it, none for a task the line does not know; with
    /// none named, the line's only going task. Never a guess among several.
    fn task_of(&self, task: Option<&str>) -> Option<String> {
        match task.map(str::trim).filter(|task| !task.is_empty()) {
            Some(task) => self.knows(task).then(|| task.to_string()),
            None => self.only_going(),
        }
    }

    /// Whether the agent's own question, in these words and expecting this, is open with the person already for the
    /// task it is about: asked again — its harness gave up on the call that asked it (the re-check of 11.12, N38) —, it
    /// waits on the same answer and goes out to nobody anew, by voice or to the phone. One answered already, whose
    /// answer waits for the agent's next asking (finding 24), goes out to nobody either: the call gets it at once.
    fn still_asks(&self, task: Option<&str>, question: &str, expects: &Expects) -> bool {
        let Some(task) = self.task_of(task) else { return false };
        locked(&self.answered).contains_key(&(task.clone(), question.to_string()))
            || locked(&self.open)
                .values()
                .any(|open| !open.home && open.work == task && open.text == question && open.expects == *expects)
    }

    fn refusals(&self, task: &str) -> u32 {
        locked(&self.refused).get(task).copied().unwrap_or(0)
    }

    /// Whether a task is yet to be told of its card's bare things: once a task.
    fn remind(&self, task: &str) -> bool {
        locked(&self.reminded).insert(task.to_string())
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
                // The task ends with its answer, not with a step: what a step says of its end is the first word then. A
                // step after it means the task went on, and it is said anew.
                let said = match state {
                    SystemState::Ready => Some(HowFar::Done),
                    SystemState::Unfinished => Some(HowFar::Part),
                    SystemState::Failed => Some(HowFar::Not),
                    _ => None,
                };
                match said {
                    Some(said) => locked(&self.how_far).insert(task.to_string(), said),
                    None => locked(&self.how_far).remove(task),
                };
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

    /// A tool of an outside server for a task: what the work is at now, in `line`. With none it was not let through.
    fn used(&self, task: &str, used: ToolUse, line: Option<String>) {
        if !locked(&self.works).contains_key(task) {
            if ours(task) {
                return;
            }
            self.card(task, task, None);
        }
        if let (Some(line), Some(seen)) = (&line, locked(&self.works).get_mut(task)) {
            seen.line = Some(line.clone());
        }
        self.emit(SystemEvent::Used { work: task.to_string(), used, refused: line.is_none(), line });
    }

    /// What a work does now, for the line of its row (talk/doing.rs). A task never shown here has none.
    pub(super) fn does(&self, task: &str, doing: Doing) {
        if locked(&self.works).contains_key(task) {
            self.emit(SystemEvent::Doing { work: task.to_string(), doing: Some(doing) });
        }
    }

    /// A step of DuoWave's own work, in a line.
    pub(super) fn step_ours(&self, work: &str, line: &str) {
        if let Some(seen) = locked(&self.works).get_mut(work) {
            seen.line = Some(line.to_string());
        }
        self.emit(SystemEvent::Step { work: work.to_string(), line: line.to_string() });
    }

    /// How far a task of DuoWave's came, by the agent's own word. None: it did not say.
    pub(super) fn take_how_far(&self, work: &str) -> Option<HowFar> {
        locked(&self.how_far).remove(work)
    }

    /// DuoWave's own work ends: how, and what came of it.
    pub(super) fn end_ours(&self, work: &str, state: SystemState, outcome: Outcome) {
        locked(&self.works).remove(work);
        self.emit(SystemEvent::Ended { work: work.to_string(), state, outcome });
    }

    /// The person is asked yes or no; the answer, or silence when none comes in `wait`.
    async fn ask(&self, question: &str, task: Option<&str>, wait: Duration, sheet: Option<Value>) -> &'static str {
        // Its own question, unless it carries the sheet before an action: that one is a gate of rights.
        let own = sheet.is_none();
        let heard = self
            .asked(question, None, Expects::YesNo, None, own, task, wait, sheet, |reply| {
                match reply {
                    Some(Reply::Yes) => "yes",
                    Some(Reply::No) => "no",
                    _ => "silence",
                }
                .to_string()
            })
            .await;
        if heard.open {
            return STILL_OPEN;
        }
        let said = match heard.said.as_str() {
            "yes" => "yes",
            "no" => "no",
            _ => "silence",
        };
        self.settle(&heard, word_of(said), None);
        said
    }

    /// The person chooses (`ask_choice`): the option's words, their own words when they said others, or silence.
    async fn choose(
        &self,
        question: &str,
        options: Vec<String>,
        task: Option<&str>,
        wait: Duration,
        sheet: Option<Value>,
    ) -> String {
        let expects = Expects::Choice { options: options.clone() };
        let own = sheet.is_none();
        let heard = self
            .asked(question, None, expects, None, own, task, wait, sheet, move |reply| match reply {
                Some(Reply::Choice(at)) => options.get(*at).cloned().unwrap_or_else(|| "silence".into()),
                Some(Reply::Free(words)) => words.clone(),
                Some(Reply::Yes) => "yes".into(),
                Some(Reply::No) => "no".into(),
                None => "silence".into(),
            })
            .await;
        if heard.open {
            return STILL_OPEN.to_string();
        }
        self.settle(&heard, word_of(&heard.said), None);
        heard.said
    }

    /// «Разрешить?» before a shared outward tool (docs/plans/agent-first.md, §7): «Да», «Всегда можно» or «Нет», a
    /// dangerous question. «Всегда можно» stops the asking for this agent and this tool. `step`: the call itself
    /// (`step_of`).
    async fn allow_tool(
        &self,
        request: &str,
        step: &str,
        task: Option<&str>,
        wait: Duration,
        sheet: Option<Value>,
        always: bool,
    ) -> (Allowed, Heard) {
        // In a project «Всегда можно» is not offered (docs/plans/projects-board.md, §4): «Да» or «Нет».
        let options = if always {
            vec![crate::tr!(works::yes), crate::tr!(works::always_allow), crate::tr!(works::no)]
        } else {
            vec![crate::tr!(works::yes), crate::tr!(works::no)]
        };
        let expects = Expects::Choice { options };
        let heard = self
            .asked(request, Some(step), expects, Some(Danger::Outside), false, task, wait, sheet, move |reply| {
                match reply {
                    Some(Reply::Yes | Reply::Choice(0)) => "yes",
                    Some(Reply::Choice(1)) if always => "always",
                    None => "silence",
                    _ => "no",
                }
                .to_string()
            })
            .await;
        let allowed = match heard.said.as_str() {
            "yes" => Allowed::Once,
            "always" => Allowed::Always,
            _ => Allowed::No,
        };
        (allowed, heard)
    }

    /// «Разрешить?» before a request that may change something: a dangerous question of this kind.
    async fn allow(
        &self,
        request: &str,
        step: &str,
        danger: Danger,
        task: Option<&str>,
        wait: Duration,
        sheet: Option<Value>,
    ) -> Heard {
        self.asked(request, Some(step), Expects::YesNo, Some(danger), false, task, wait, sheet, |reply| {
            match reply {
                Some(Reply::Yes) => "yes",
                None => "silence",
                _ => "no",
            }
            .to_string()
        })
        .await
    }

    /// A question of the line: the answer in words (`words`), none when it does not come in `wait`. A question that
    /// names no task the line knows hangs on the line's latest going task; with none going, it is a work of its own
    /// while it waits. Whose yes to a dangerous one counts is the rule's (`core::danger`). The agent's own question
    /// (`own`) about a task stays open with the person past `wait` (the hand check of 11.12, finding 24): the work keeps it, its answer comes into
    /// the work, and the same question asked again waits on it rather than asking anew; a question in other words
    /// takes its place, so the work has one. `step`: the call a gate holds, whole; the question's words may shorten it.
    #[allow(clippy::too_many_arguments)]
    async fn asked(
        &self,
        question: &str,
        step: Option<&str>,
        expects: Expects,
        danger: Option<Danger>,
        own: bool,
        task: Option<&str>,
        wait: Duration,
        sheet: Option<Value>,
        words: impl Fn(Option<&Reply>) -> String,
    ) -> Heard {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let known = self.task_of(task);
        let talk = || self.talk.get().and_then(Weak::upgrade);
        let step = step.unwrap_or(question);
        if let Some(task) = known.as_deref() {
            // The person's yes to this very step, given after its wait (docs/plans/projects-board.md, §4): it goes
            // through, and the sheet that asked takes the outcome.
            if let Some(given) = talk().and_then(|talk| talk.let_through(&self.id, task, step)) {
                return Heard {
                    said: words(Some(&given.reply)),
                    work: task.to_string(),
                    sheet: given.ask.is_some(),
                    ask: given.ask.unwrap_or_default(),
                    open: false,
                };
            }
            // The answer to the same question, open past an earlier call, that its work could not take as words.
            if own {
                let answered = locked(&self.answered).remove(&(task.to_string(), question.to_string()));
                if let Some(reply) = answered {
                    return Heard {
                        said: words(Some(&reply)),
                        work: task.to_string(),
                        ask: String::new(),
                        sheet: false,
                        open: false,
                    };
                }
            }
        }
        // The task's own question still open with the person — past its call, or with an earlier call still waiting on
        // it: the same one waits on with no new question, another takes its place.
        let again = known.as_deref().filter(|_| own).and_then(|task| {
            let mut open = locked(&self.open);
            let (id, earlier) = open.iter().find(|(_, open)| open.work == task && !open.home)?;
            if earlier.text == question && earlier.expects == expects {
                return Some(id.clone());
            }
            let id = id.clone();
            open.remove(&id);
            None
        });
        let (work, own_work) = match known {
            Some(task) => (task, false),
            None => {
                let id = format!("{ASKED}{n}");
                self.card(&id, question, None);
                (id, true)
            }
        };
        // A question about no task is a work of its own that ends with its call: nothing keeps it open.
        let own = own && !own_work;
        let id = again.clone().unwrap_or_else(|| format!("q-{n}"));
        let (answer, answered) = oneshot::channel();
        locked(&self.waiting).entry(id.clone()).or_default().push((n, answer));
        let sheeted = sheet.is_some();
        if again.is_none() {
            if own {
                let open =
                    Open { work: work.clone(), text: question.to_string(), expects: expects.clone(), home: false };
                locked(&self.open).insert(id.clone(), open);
            }
            let asked = Question {
                id: id.clone(),
                text: question.to_string(),
                expects,
                dangerous: danger.is_some(),
                danger,
                sheet,
                own,
                wait_ms: Some(wait.as_millis() as u64),
                step: Some(step.to_string()),
                aloud_after_ms: None,
                home: false,
                about: None,
            };
            self.emit(SystemEvent::Asks { work: work.clone(), question: asked });
        }
        let reply = tokio::time::timeout(wait, answered).await.ok().and_then(Result::ok);
        {
            let mut waiting = locked(&self.waiting);
            if let Some(calls) = waiting.get_mut(&id) {
                calls.retain(|(mark, _)| *mark != n);
                if calls.is_empty() {
                    waiting.remove(&id);
                }
            }
        }
        // The agent's own question about a task outlives the call: the work keeps it, and the agent hears it is open.
        if reply.is_none() && own {
            return Heard { said: words(None), work, ask: id, sheet: false, open: true };
        }
        // A gate of a work that can pause outlives its wait (docs/plans/projects-board.md, §4): the hub keeps the
        // question and pauses the work; its sheet still waits, so it is not settled here.
        let gate = !own_work && sheeted;
        if reply.is_none() && gate && talk().is_some_and(|talk| talk.hold_unanswered(&self.id, &work)) {
            return Heard { said: words(None), work, ask: id, sheet: false, open: false };
        }
        let said = words(reply.as_ref());
        if own_work {
            locked(&self.works).remove(&work);
            let outcome = Outcome { summary: Some(said.clone()), ..Outcome::default() };
            self.emit(SystemEvent::Ended { work: work.clone(), state: SystemState::Ready, outcome });
        }
        Heard { said, work, ask: id, sheet: sheeted, open: false }
    }
}

/// How often a home's question that waits is looked at: it stands with the task still, or something took its place.
const LOOK: Duration = if cfg!(test) { Duration::from_millis(40) } else { Duration::from_secs(2) };

impl AgentLine {
    /// The home's own question open in this task (home_asks.rs), in its words.
    fn home_waits(&self, task: Option<&str>) -> Option<String> {
        let task = self.task_of(task)?;
        locked(&self.open).values().find(|open| open.home && open.work == task).map(|open| open.text.clone())
    }

    /// The home's question about what this agent asked it for, put to the person: in the agent's task, where its other
    /// questions stand, or as a card of its own when no task is known or the agent's own question holds it. It waits as
    /// long as the person takes, far past the agent's call and its run; a gate that took its place gives it back once
    /// answered, and a task that ended without it leaves it a card of its own. None: it can be answered no more, as the
    /// person stopped its task.
    pub(super) async fn ask_for_home(
        &self,
        text: &str,
        expects: Expects,
        danger: Option<Danger>,
        task: Option<&str>,
    ) -> Option<Reply> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let id = format!("q-{n}");
        let held = |task: &String| locked(&self.open).values().any(|open| open.work == *task);
        let known = self.task_of(task).filter(|task| !held(task));
        let mut own_work = known.is_none();
        let own_card = || {
            let id = format!("{ASKED}{n}");
            self.card(&id, text, None);
            id
        };
        let mut work = known.unwrap_or_else(own_card);
        let (answer, mut answered) = oneshot::channel();
        locked(&self.waiting).entry(id.clone()).or_default().push((n, answer));
        let asks = |work: &str| {
            let open = Open { work: work.to_string(), text: text.to_string(), expects: expects.clone(), home: true };
            locked(&self.open).insert(id.clone(), open);
            self.emit(SystemEvent::Asks {
                work: work.to_string(),
                question: Question {
                    id: id.clone(),
                    text: text.to_string(),
                    expects: expects.clone(),
                    dangerous: danger.is_some(),
                    danger,
                    sheet: None,
                    own: true,
                    home: true,
                    wait_ms: Some(ON_PERSON.as_millis() as u64),
                    step: None,
                    aloud_after_ms: None,
                    about: None,
                },
            })
        };
        asks(&work);
        let mut bare = 0;
        let reply = loop {
            tokio::select! {
                biased;
                reply = &mut answered => break reply.ok(),
                () = tokio::time::sleep(LOOK) => {}
            }
            let target = self.target_of(&work);
            let Some(kept) = self.talk.get().and_then(Weak::upgrade).and_then(|talk| talk.system_work(&target)) else {
                break None;
            };
            // Twice in a row: an answer on its way here has taken the question off the work already.
            bare = if kept.question.as_ref().is_some_and(|question| question.waits()) { 0 } else { bare + 1 };
            if bare < 2 {
                continue;
            }
            use crate::talk::works::WorkState;
            match kept.state {
                WorkState::Stopped | WorkState::Interrupted => break None,
                // The person put the task off: its question waits with it.
                WorkState::Paused | WorkState::Queued => {}
                _ if kept.going() => asks(&work),
                // The task ended and let the question go.
                _ => {
                    (work, own_work) = (own_card(), true);
                    asks(&work);
                }
            }
            bare = 0;
        };
        if reply.is_none() {
            self.emit(SystemEvent::Answered { work: work.clone(), ask: id.clone() });
        }
        locked(&self.waiting).remove(&id);
        locked(&self.open).remove(&id);
        if own_work {
            locked(&self.works).remove(&work);
            let summary = reply.as_ref().map(|reply| reply_words(reply, &expects));
            let outcome = Outcome { summary, ..Outcome::default() };
            self.emit(SystemEvent::Ended { work: work.clone(), state: SystemState::Ready, outcome });
        }
        reply
    }

    /// Words for the agent about a call of its task that is over: into the task, whatever became of it since.
    pub(super) fn told_later(&self, task: &str, words: &str) -> bool {
        let talk = self.talk.get().and_then(Weak::upgrade);
        talk.is_some_and(|talk| talk.answer_into(&self.id, task, words))
    }

    pub(super) fn target_of(&self, task: &str) -> String {
        format!("{}/{task}", self.id)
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
        let waiting = locked(&self.waiting).remove(question).unwrap_or_default();
        let open = locked(&self.open).remove(question);
        // Every call still waiting on it hears the answer: the same question asked twice is answered once.
        let heard = waiting.into_iter().map(|(_, call)| call.send(reply.clone()).is_ok()).filter(|sent| *sent).count();
        if heard > 0 {
            return Ok(());
        }
        // The agent's own question open past its call (the hand check of 11.12, finding 24): the answer comes into its
        // work as the person's words; where the work takes no words, the agent's next asking of it gets the answer.
        if let Some(open) = open {
            let said = reply_words(&reply, &open.expects);
            let words = format!("(The person answered your earlier question «{}»: {said}.)", open.text);
            let talk = self.talk.get().and_then(Weak::upgrade);
            if !talk.is_some_and(|talk| talk.answer_into(&self.id, &open.work, &words)) {
                locked(&self.answered).insert((open.work, open.text), reply);
            }
            return Ok(());
        }
        // A gate kept past its wait is answered in the talk, not here (`TalkLayer::answer_kept`).
        Err(Refusal::because("the question no longer waits"))
    }

    fn listen(&self, events: SystemListener) {
        locked(&self.listeners).push(events);
    }
}

/// A tool's call as the step a gate holds: the tool and all it is given, whole. The question's words shorten both.
fn step_of(tool: &str, arguments: &Map<String, Value>) -> String {
    format!("{tool} {}", Value::Object(arguments.clone()))
}

/// The hub's first word of a sheet's outcome from a question's answer (docs/plans/landing-chat-tasks.md §7).
fn word_of(said: &str) -> crate::talk::sheet::Word {
    use crate::talk::sheet::Word;
    match said {
        "silence" => Word::None,
        "no" => Word::Declined,
        _ => Word::Allowed,
    }
}

/// The reserved `sheet` of a call (docs/plans/landing-chat-tasks.md §5), taken out before the tool gets it — unless
/// the tool has a field of that name itself, which stays its own.
fn sheet_taken(schema: &Value, mut arguments: Map<String, Value>) -> (Map<String, Value>, Option<Value>) {
    let own = schema.get("properties").and_then(|fields| fields.get(super::sheet::ARGUMENT)).is_some();
    if own {
        return (arguments, None);
    }
    let sheet = arguments.remove(super::sheet::ARGUMENT).filter(Value::is_object);
    (arguments, sheet)
}

/// A tool's schema with the reserved `sheet` beside its fields: an outward tool's, when it has none of its own.
fn with_sheet(mut schema: Value) -> Value {
    if !schema.get("properties").is_some_and(Value::is_object) {
        schema["properties"] = json!({});
    }
    if schema["properties"].get(super::sheet::ARGUMENT).is_none() {
        schema["properties"][super::sheet::ARGUMENT] = super::sheet::schema();
    }
    schema
}

/// What `project_start` answers: the project and where its folder is, for an agent whose machine shares the home's
/// projects and for one whose does not (docs/plans/agent-first.md, §11).
fn project_words(project: &crate::talk::threads::Thread, made: bool) -> String {
    let head = if made {
        format!(
            "The project «{}» is made and this task is in it, with the files it has made: they are in the project's \
             folder now, not where they were.",
            project.title
        )
    } else {
        format!("This task is already in the project «{}».", project.title)
    };
    match project.folder_name() {
        Some(folder) => format!(
            "{head} Its folder is «{projects}/{folder}» in the home folder; on a machine that shares the home's \
             projects it is {home}/{projects}/{folder}. Write the files there. Where you do not see it, give each file \
             with show_card, and DuoWave keeps it in the project's folder.",
            projects = crate::bus::providers::files::PROJECTS,
            home = super::agent_media::MACHINE_HOME,
        ),
        None => {
            format!("{head} It has no folder: give each file with show_card, and DuoWave keeps it with the project.")
        }
    }
}

pub fn ours(task: &str) -> bool {
    task.starts_with(OURS)
}

/// The prefix of DuoWave's own works in an agent's line.
pub const OURS: &str = "dw-";

/// The prefix of a question's own work: asked about no task.
const ASKED: &str = "ask-";
/// The prefix of a window's own work: a call of no task.
const VIEWED: &str = "view-";

/// `POST /mcp/home`: one JSON-RPC message, one answer; a notification is taken with 202. A tool's call that waits (on
/// the person) answers a client that takes a stream as one (`answer_of`).
pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<HomeLine>>,
{
    // A file sent has its own limit (agent_hears.rs), read as it comes.
    let sound = axum::routing::put(sound).post(sound).layer(axum::extract::DefaultBodyLimit::disable());
    Router::new().route(PATH, post(home)).route(&format!("{}/{{token}}", agent_hears::SOUND_PATH), sound)
}

/// `PUT /mcp/sound/<token>`: a file of an agent's own computer, to the address `hear_file` gave it. The address is
/// the pass; the answer is in plain words, for `curl` shows it to the agent as it is.
async fn sound(
    Uses(line): Uses<Arc<HomeLine>>,
    axum::extract::Path(token): axum::extract::Path<String>,
    body: axum::body::Body,
) -> Response {
    match line.sounds.take(&token, body).await {
        Ok(said) => said.into_response(),
        Err((status, why)) => {
            let status = axum::http::StatusCode::from_u16(status).unwrap_or(axum::http::StatusCode::BAD_REQUEST);
            (status, format!("{why}\n")).into_response()
        }
    }
}

async fn home(
    Uses(line): Uses<Arc<HomeLine>>,
    caller: Caller,
    headers: axum::http::HeaderMap,
    Body(request): Body<Value>,
) -> Result<Response, ApiError> {
    let principal =
        caller.principal().cloned().ok_or_else(|| ApiError::unauthorized(crate::tr!(works::access_key_is)))?;
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    if request.get("id").is_none() {
        return Ok(axum::http::StatusCode::ACCEPTED.into_response());
    }
    let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    if method == "tools/call" {
        line.note_reached(&principal, &headers);
    }
    let streams = headers
        .get_all(axum::http::header::ACCEPT)
        .iter()
        .any(|accept| accept.to_str().is_ok_and(|accept| accept.contains("text/event-stream")));
    if method == "tools/call" && streams {
        let asked = id.clone();
        let answer = async move {
            json!({ "jsonrpc": "2.0", "id": asked, "result": tool_call(&line, &principal, &params).await })
        };
        return Ok(answer_of(id, answer, KEEPALIVE).await);
    }
    let result = match method {
        "initialize" => {
            let mut capabilities = json!({ "tools": { "listChanged": false } });
            // MCP's Skills extension (SEP-2640) for a key that may read skills.
            if skills_open(&line, &principal).is_some() {
                capabilities["resources"] = json!({});
                capabilities["extensions"] = json!({ rmcp::model::SKILLS_EXTENSION_ID: {} });
            }
            Ok(json!({
                "protocolVersion": crate::mcp::protocol_answer(params.get("protocolVersion").and_then(Value::as_str)),
                "capabilities": capabilities,
                "serverInfo": { "name": "duowave-home", "version": crate::VERSION },
                "instructions": format!("{INSTRUCTIONS} {ASK_FIRST}"),
            }))
        }
        "skills/list" => match skills_open(&line, &principal) {
            Some(store) => {
                let skills: Vec<Value> = store.on().iter().filter_map(|skill| store.mcp_skill(skill)).collect();
                Ok(json!({ "skills": skills }))
            }
            None => Err((-32601, "skills are not given to this key".to_string())),
        },
        "skills/get" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or_default();
            let name = uri.strip_prefix("skill://").and_then(|rest| rest.strip_suffix("/SKILL.md")).unwrap_or_default();
            let found = skills_open(&line, &principal).and_then(|store| {
                let skill = store.info(name).filter(|skill| skill.on)?;
                store.mcp_skill(&skill)
            });
            found.map(|skill| json!({ "skill": skill })).ok_or((-32002, format!("no skill at {uri}")))
        }
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or_default();
            let read = skills_open(&line, &principal).and_then(|store| store.read_uri(uri));
            read.map(|(text, mime)| json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] }))
                .ok_or((-32002, format!("no resource at {uri}")))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": line.tools(&principal) })),
        "tools/call" => Ok(tool_call(&line, &principal, &params).await),
        other => Err((-32601, format!("method {other} is not here"))),
    };
    let answer = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    };
    Ok(axum::Json(answer).into_response())
}

/// `tools/call`: the tool's words, or why it refused, in its `content`. A task that takes no calls now is told in
/// the tool's words, not as its error (`Called::Closed`): the agent reads why and stops, and its harness keeps the
/// line open for its other tasks.
pub(super) async fn tool_call(line: &HomeLine, principal: &Principal, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let arguments = params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
    let (text, failed) = match line.called(principal, name, &arguments).await {
        Called::Done(text) | Called::Closed(text) => (text, false),
        Called::Failed(why) => (why, true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
}

/// A call's answer, the whole JSON-RPC message, to a client that takes a stream: as JSON when it comes within `every`;
/// else as server-sent events, a comment line every `every` while the call waits on the person, then the message. A
/// harness's client that gives up on a silent connection (FreeHand's `freehand mcp call`, whatever its own wait) keeps
/// this one, so a call's only limit is its harness's (`Harness`), the one DuoWave sets for the agents it runs. The call
/// goes on to its end when the client leaves, as one answered with JSON does: a question stays open with the person.
async fn answer_of(
    id: Value,
    answer: impl std::future::Future<Output = Value> + Send + 'static,
    every: Duration,
) -> Response {
    let mut running = tokio::spawn(answer);
    let message = move |joined: Result<Value, tokio::task::JoinError>| {
        joined.unwrap_or_else(
            |error| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": error.to_string() } }),
        )
    };
    if let Ok(joined) = tokio::time::timeout(every, &mut running).await {
        return axum::Json(message(joined)).into_response();
    }
    let (send, receive) = tokio::sync::mpsc::channel::<String>(4);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                joined = &mut running => {
                    let _ = send.send(format!("event: message\ndata: {}\n\n", message(joined))).await;
                    return;
                }
                _ = tokio::time::sleep(every) => {
                    if send.send(": keepalive\n\n".into()).await.is_err() {
                        return;
                    }
                }
            }
        }
    });
    let body = futures::StreamExt::map(
        tokio_stream::wrappers::ReceiverStream::new(receive),
        Ok::<_, std::convert::Infallible>,
    );
    let mut response = axum::body::Body::from_stream(body).into_response();
    let headers = response.headers_mut();
    headers.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("text/event-stream"));
    headers.insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-cache, no-transform"));
    response
}

/// The skills, for a key with `agent.skills`.
fn skills_open(line: &HomeLine, principal: &Principal) -> Option<Arc<crate::agent_skills::SkillStore>> {
    crate::core::identity::can(Some(principal), AGENT_SKILLS).then(|| line.skills()).flatten()
}

/// The bench's calls for an agent's task (workshop/bench.rs): the task named, found by the one resolver, or the agent's
/// only going one when it names none. A task whose work takes no calls now refuses the call (20.12: a held work's agent
/// went on, and the widget it made was written to the other work going).
impl crate::plugins::workshop::bench::BenchTasks for HomeLine {
    fn work_of(&self, principal: &Principal, task: Option<&str>) -> Result<Option<String>, String> {
        let line = self.line_of(principal);
        let task = match self.named(principal, task, "bench") {
            Named::Refused(words) => return Err(words),
            Named::Task(task) => Some(task),
            Named::None => self.task_of_call(&line, task),
        };
        Ok(task.and_then(|task| self.talk()?.system_work(&format!("{}/{task}", line.id))).map(|work| work.id))
    }
}

/// What came of a call (`HomeLine::called`).
enum Called {
    Done(String),
    Failed(String),
    /// The task it names takes no calls now — held by the person, stopped, handed over, ended —, with the words that
    /// tell the agent so. No fault of the line: a harness that pauses a server after a few failed calls (Hermes:
    /// «rejected the last 3 calls… Paused for ~59s», the recheck of 21.12) would close every task's tools with it,
    /// the resumed one's too.
    Closed(String),
}

/// What the task a call names comes to (`HomeLine::named`).
enum Named {
    /// A task of the line's: DuoWave's own that takes calls, or one the agent showed.
    Task(String),
    /// None named, or one of the agent's own the line does not know.
    None,
    /// The call is refused, with the words for the agent.
    Refused(String),
}

#[cfg(test)]
pub(in crate::mcp) mod tests {
    use super::*;

    fn offered(name: &str, properties: Value) -> crate::dialog::connectors::ToolContribution {
        let run: crate::dialog::connectors::ToolRun =
            Arc::new(|_input, _context| Box::pin(async { Ok(String::new()) }));
        crate::dialog::connectors::ToolContribution {
            tool: crate::dialog::llm::LlmTool {
                name: name.into(),
                description: String::new(),
                parameters: json!({ "type": "object", "properties": properties }),
            },
            app: None,
            permission: String::new(),
            run,
            read_only: false,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
            line: None,
        }
    }

    /// `task` is the line's task id, unless the tool has its own field `task` (the task's text of `work_start`).
    #[test]
    fn a_tools_own_task_field_stays_its_own() {
        let said = json!({ "task": "сравнить три ноутбука" });
        let said = said.as_object().unwrap();
        let (kept, named) = task_taken(&offered("work_start", json!({ "task": { "type": "string" } })), said);
        assert_eq!((kept.get("task").and_then(Value::as_str), named), (Some("сравнить три ноутбука"), None));
        let step = json!({ "task": "dw-1", "query": "погода" });
        let (kept, named) =
            task_taken(&offered("weather", json!({ "query": { "type": "string" } })), step.as_object().unwrap());
        assert_eq!((kept.get("task"), named.as_deref()), (None, Some("dw-1")));
        // Such a tool names the agent's own task by another field.
        let both = json!({ "task": "сравнить три ноутбука", "from_task": "dw-1" });
        let work_start = offered("work_start", json!({ "task": { "type": "string" } }));
        let (kept, named) = task_taken(&work_start, both.as_object().unwrap());
        assert_eq!(kept.get("task").and_then(Value::as_str), Some("сравнить три ноутбука"));
        assert_eq!(named.as_deref(), Some("dw-1"));
    }
    use crate::core::events::EventBus;
    use crate::core::identity::{PrincipalKind, Role};
    use crate::talk::asked::Kind;
    use crate::talk::TalkLayer;

    pub(in crate::mcp) fn key(grants: &[&str]) -> Principal {
        Principal {
            kind: PrincipalKind::ApiKey,
            id: "a1b2c3d4e5f6".into(),
            name: "Hermes".into(),
            role: None,
            grants: grants.iter().map(|grant| grant.to_string()).collect(),
            denies: Vec::new(),
        }
    }

    /// The admin's voice at the computer.
    pub(in crate::mcp) fn admin() -> crate::talk::origin::Origin {
        let mut origin = crate::talk::origin::Origin::computer(crate::talk::origin::Activator::Button)
            .from_place(crate::core::danger::Place::COMPUTER_VOICE);
        origin.role = Some(Role::Admin);
        origin
    }

    /// The admin's tap in the window.
    fn tap() -> crate::talk::origin::Origin {
        crate::talk::origin::Origin { via: crate::talk::origin::Via::Text, ..admin() }
            .from_place(crate::core::danger::Place::Window)
    }

    pub(in crate::mcp) struct Bench {
        pub(in crate::mcp) layer: Arc<TalkLayer>,
        pub(in crate::mcp) line: Arc<HomeLine>,
        said: Arc<Mutex<Vec<(String, String)>>>,
        pub(in crate::mcp) sent: Arc<Mutex<Vec<String>>>,
        pub(in crate::mcp) quiet: Arc<std::sync::atomic::AtomicBool>,
        pub(in crate::mcp) db: Arc<crate::storage::Db>,
        events: EventBus,
    }

    pub(in crate::mcp) fn bench() -> Bench {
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

    pub(in crate::mcp) fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    pub(in crate::mcp) async fn until(what: &str, check: impl Fn() -> bool) {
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
        assert_eq!(names(&agent), ["follow_up", "watch", "every", "timers", "change_timer", "cancel_timer"]);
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
        assert!(bench.line.call(&other, "change_timer", &args(json!({"id": id, "every": "2h"}))).await.is_err());
        assert!(clock.get(&id).is_some());
        // Without the grant: refused in words.
        assert!(bench.line.call(&key(&[AGENT_SAY]), "timers", &Map::new()).await.is_err());
        bench.line.call(&agent, "cancel_timer", &args(json!({"id": id}))).await.unwrap();
        assert!(clock.get(&id).is_none());
    }

    /// docs/plans/projects-board.md, §9: a timer set in a task keeps the task and its project, named or the agent's only
    /// one going, and only the agent's own; the agent stays its own system, its timers still its.
    #[tokio::test]
    async fn a_timer_set_in_a_task_keeps_the_task_and_its_project() {
        use crate::clock::Clock;
        use crate::core::origin::{Activator, Origin};
        use crate::talk::system::stand_in::StandIn;
        use crate::talk::works::{NewWork, WorkState};
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let db = Arc::new(crate::storage::Db::memory());
        let inbox = crate::inbox::Inbox::new(db.clone(), false);
        let clock = Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true));
        bench.line.set_clock(&clock);
        let agent = key(&[AGENT_TIMERS]);
        let can = Can { start: true, anywhere: true, ..Can::default() };
        bench.line.systems.add(Arc::new(StandIn::new("agent-a1b2c3d4e5f6", can)));
        let work_of = |target: &str, thread: Option<&str>| {
            let mut origin = Origin::computer(Activator::Text);
            origin.thread = thread.map(str::to_string);
            let work = bench.layer.works.create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
                target: Some(target.into()),
                title: "Пианино".into(),
                brief: String::new(),
                origin,
                again: false,
            });
            bench.layer.works.update(&work.id, |work| work.state = WorkState::Working).unwrap()
        };
        let mine = work_of("agent-a1b2c3d4e5f6/dw-1", Some("p-piano"));
        let watch = |extra: Value| {
            // `also`: three watches of the same words, each a timer of its own.
            let mut given = json!({"what": "Напомни про пианино", "every": "1d", "also": true});
            given.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            args(given)
        };
        let set = |given: Map<String, Value>| {
            let line = bench.line.clone();
            let agent = agent.clone();
            async move {
                let answer: Value = serde_json::from_str(&line.call(&agent, "watch", &given).await.unwrap()).unwrap();
                answer["id"].as_str().unwrap().to_string()
            }
        };
        // Named, and the only one going: both keep the work and its project.
        let named = clock.get(&set(watch(json!({"work": "dw-1"}))).await).unwrap();
        assert_eq!(named.data, json!({ "work": mine.id, "thread": "p-piano" }));
        let only = clock.get(&set(watch(json!({}))).await).unwrap();
        assert_eq!(only.data, named.data);
        // Another agent's task is not this one's to name.
        work_of("agent-ffffffffffff/dw-2", Some("p-other"));
        let foreign = clock.get(&set(watch(json!({"work": "dw-2"}))).await).unwrap();
        assert!(foreign.data.get("work").is_none(), "{:?}", foreign.data);
        // The agent is still its own system: its timers are still its.
        assert!(bench.line.call(&agent, "timers", &Map::new()).await.is_ok());

        // In a person's task it is the person who asked for it: theirs to see, change and delete.
        assert_ne!(named.root, "person-u1");
        bench
            .db
            .with(|c| {
                c.execute("INSERT INTO users (id, name, created_at, updated_at) VALUES ('u1', 'Аня', 'now', 'now')", [])
            })
            .unwrap();
        let _chat = crate::talk::chat::Chat::new(bench.db.clone(), EventBus::new(), bench.layer.clone(), None);
        bench.layer.works.update(&mine.id, |work| work.origin.who = Some("Аня".into())).unwrap();
        let theirs = clock.get(&set(watch(json!({"work": "dw-1"}))).await).unwrap();
        assert_eq!(theirs.root, "person-u1");
    }

    /// 31.12: the person stopped the talk while the agent was setting a reminder, and it was set two seconds later. A
    /// timer's call names its task in `work`, and a call that names none comes from the turn that has just been stopped.
    #[tokio::test]
    async fn a_stopped_task_sets_no_timer_named_or_not() {
        use crate::clock::Clock;
        use crate::core::origin::{Activator, Origin};
        use crate::talk::system::stand_in::StandIn;
        use crate::talk::works::{NewWork, WorkState};
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let db = Arc::new(crate::storage::Db::memory());
        let inbox = crate::inbox::Inbox::new(db.clone(), false);
        let clock = Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true));
        bench.line.set_clock(&clock);
        let agent = key(&[AGENT_TIMERS]);
        let can = Can { start: true, anywhere: true, ..Can::default() };
        bench.line.systems.add(Arc::new(StandIn::new("agent-a1b2c3d4e5f6", can)));
        let work_of = |target: &str, state: WorkState, ended_at: Option<u64>| {
            let work = bench.layer.works.create(NewWork {
                kind: crate::talk::works::SYSTEM,
                face: None,
                executor: crate::talk::systems::SYSTEM_EXECUTOR.into(),
                target: Some(target.into()),
                title: "Звонок".into(),
                brief: String::new(),
                origin: Origin::computer(Activator::Text),
                again: false,
            });
            let set = |work: &mut crate::talk::works::Work| (work.state, work.ended_at) = (state, ended_at);
            bench.layer.works.update(&work.id, set).unwrap()
        };
        let remind = |extra: Value| {
            let mut given = json!({"when": "2h", "task": "Позвонить Джону"});
            given.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            args(given)
        };
        let now = crate::utils::time::now_ms();
        let stopped = work_of("agent-a1b2c3d4e5f6/dw-1", WorkState::Stopped, Some(now));
        for extra in [json!({"work": "dw-1"}), json!({})] {
            let refused = bench.line.call(&agent, "follow_up", &remind(extra.clone())).await.unwrap_err();
            assert!(refused.contains("dw-1"), "{extra}: {refused}");
        }
        assert!(clock.all().is_empty(), "nothing was set");
        assert!(bench.line.call(&agent, "timers", &Map::new()).await.is_ok(), "a look is only a look");
        // Held is not going on either.
        bench.layer.works.update(&stopped.id, |work| work.state = WorkState::Paused).unwrap();
        let held = bench.line.call(&agent, "follow_up", &remind(json!({"work": "dw-1"}))).await.unwrap_err();
        assert!(held.contains("dw-1") && clock.all().is_empty(), "{held}");
        bench.layer.works.update(&stopped.id, |work| work.state = WorkState::Stopped).unwrap();
        // With another of its tasks going the call may be that one's.
        let other = work_of("agent-a1b2c3d4e5f6/dw-2", WorkState::Working, None);
        assert!(bench.line.call(&agent, "follow_up", &remind(json!({}))).await.is_ok());
        assert_eq!(clock.all().len(), 1);
        // Long after the stop an agent acts by itself: its own timers are its business.
        bench.layer.works.update(&other.id, |work| work.state = WorkState::Done).unwrap();
        bench.layer.works.update(&stopped.id, |work| work.ended_at = Some(now - 2 * AFTER_STOP_MS)).unwrap();
        assert!(bench.line.call(&agent, "follow_up", &remind(json!({}))).await.is_ok());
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
        assert_eq!(
            bench.line.tools(&key(&["agent.*"])).len(),
            18,
            "with the apps' two, the skills' four, task_plan, task_place, marks_done and the project's two"
        );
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

    /// The shared tools (docs/plans/agent-first.md, §7): offered and called by their grant, never the face's only
    /// ones; an outward tool asks «Разрешить?» first; every call outside a task is a `home.call` in the journal.
    #[tokio::test]
    async fn a_shared_tool_goes_by_its_grant_and_its_mark_and_is_written_down() {
        use crate::core::identity::permissions::AGENT_SCREEN;
        use crate::dialog::connectors::{LineUse, Mark, ToolContext, ToolContribution};
        use crate::dialog::llm::LlmTool;
        struct Fake;
        impl SharedTools for Fake {
            fn shared(&self) -> Vec<ToolContribution> {
                let tool = |name: &str, line: Option<LineUse>| ToolContribution {
                    tool: LlmTool { name: name.into(), description: "d".into(), parameters: json!({}) },
                    app: None,
                    permission: "use:memory".into(),
                    run: Arc::new(|input: Map<String, Value>, context: ToolContext| {
                        Box::pin(async move { Ok(format!("{} {}", context.principal.id, Value::Object(input))) })
                    }),
                    read_only: true,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                    line,
                };
                vec![
                    tool("screens_list", Some(LineUse { grant: AGENT_SCREEN, mark: Mark::Read })),
                    tool("post_it", Some(LineUse { grant: AGENT_SCREEN, mark: Mark::Outward })),
                    tool("face_only", None),
                ]
            }
        }
        let bench = bench();
        let fake = Arc::new(Fake);
        bench.line.set_connectors(&fake);
        let screen = key(&[AGENT_SCREEN]);
        let names: Vec<String> =
            bench.line.tools(&screen).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["screens_list", "post_it"]);
        assert!(bench.line.tools(&key(&[AGENT_SAY])).iter().all(|tool| tool["name"] != "screens_list"));
        // The outward tool's schema has the reserved sheet; a tool that only reads has none.
        let listed = bench.line.tools(&screen);
        let sheet_of = |name: &str| {
            listed.iter().find(|tool| tool["name"] == name).unwrap()["inputSchema"]["properties"].get("sheet").is_some()
        };
        assert!(sheet_of("post_it") && !sheet_of("screens_list"));

        let read = bench.line.call(&screen, "screens_list", &args(json!({ "a": 1 }))).await.unwrap();
        assert_eq!(read, format!("{} {{\"a\":1}}", screen.id));
        let refused = bench.line.call(&key(&[AGENT_SAY]), "screens_list", &Map::new()).await.unwrap_err();
        assert!(refused.starts_with("У этого ключа нет права «"), "{refused}");
        assert!(bench.line.call(&screen, "face_only", &Map::new()).await.unwrap_err().starts_with("Такого"));

        // Outward: asked first with a tap, on a sheet the hub fills when the agent sent none; «нет» is no call.
        let (line, asking) = (bench.line.clone(), screen.clone());
        let asked = tokio::spawn(async move { line.call(&asking, "post_it", &args(json!({ "text": "hi" }))).await });
        let layer = bench.layer.clone();
        let waiting = move || layer.works.all(None, None).into_iter().find(|work| work.question.is_some());
        until("the person is asked", || waiting().is_some()).await;
        let work = waiting().unwrap();
        let question = work.question.clone().unwrap();
        let sheet = question.sheet.clone().expect("an outward tool's question has a sheet");
        assert_eq!(sheet["head"], "Hermes хочет воспользоваться «DuoWave»", "a tool's description is the model's");
        assert_eq!(sheet["peek"]["rows"], json!([{ "text": "hi" }]), "no title: the value alone, never the key");
        assert_eq!((sheet["yes"].as_str(), sheet["always"].as_bool()), (Some("allow"), Some(true)));
        assert!(sheet["ask"].as_str().is_some_and(|ask| ask.starts_with("q-")), "{sheet}");
        assert_eq!(question.text, "Hermes хочет воспользоваться «DuoWave». Разрешить?");
        let no = crate::talk::ready::Answer::No;
        bench.layer.answer(admin(), &work.id, Kind::Permission, false, no).await;
        let asked = asked.await.unwrap().unwrap_err();
        assert!(asked.contains("did not allow"), "{asked}");

        // «Всегда можно» by a tap: called now, and next time with no question. The agent's sheet is its part of the
        // question and never reaches the tool.
        let (line, asking) = (bench.line.clone(), screen.clone());
        let given = json!({ "text": "1", "sheet": { "wants": "повесить записку", "total": { "label": "Записка", "sum": "0 $" } } });
        let asked = tokio::spawn(async move { line.call(&asking, "post_it", &args(given)).await });
        let layer = bench.layer.clone();
        let asking = move |text: &'static str| {
            let layer = layer.clone();
            move || {
                layer.works.all(None, None).into_iter().find(|work| {
                    let sheet = work.question.as_ref().and_then(|question| question.sheet.as_ref());
                    work.going() && sheet.is_some_and(|sheet| sheet["peek"]["rows"][0]["text"] == text)
                })
            }
        };
        until("asked again", || asking("1")().is_some()).await;
        let work = asking("1")().unwrap();
        let sheet = work.question.as_ref().and_then(|question| question.sheet.clone()).unwrap();
        assert_eq!(
            (sheet["head"].as_str(), sheet["total"]["sum"].as_str()),
            (Some("Hermes хочет повесить записку"), Some("0 $"))
        );
        let always = crate::talk::system::Reply::Choice(1);
        let by_voice = bench.layer.reply_work(admin(), &work.id, always.clone()).await.unwrap_or_default();
        assert_eq!(by_voice, "Ответьте на экране.", "«всегда» is never by voice");
        let tap = tap();
        let said = bench.layer.reply_work(tap, &work.id, always).await;
        let called = asked.await.unwrap();
        assert!(called.is_ok(), "allowed always: {said:?} {called:?}");
        assert!(!called.unwrap().contains("sheet"), "the sheet is taken out before the tool");
        let again = bench.line.call(&screen, "post_it", &args(json!({ "text": "2" }))).await;
        assert!(again.is_ok() && asking("2")().is_none(), "no question the second time: {again:?}");
        // Taken back in the agent's window: it asks again.
        assert_eq!(bench.line.always_of(&screen.id), ["post_it"]);
        assert!(bench.line.forget_always(&screen.id, "post_it"));
        assert!(bench.line.always_of(&screen.id).is_empty() && !bench.line.forget_always(&screen.id, "post_it"));

        crate::course::flush(&bench.db);
        let filter = crate::course::Filter { kinds: vec!["home.call".into()], ..Default::default() };
        let logged = crate::course::read(&bench.db, &filter).unwrap();
        let data: Vec<Value> = logged.iter().filter_map(|stored| stored.event.data.clone()).collect();
        assert!(data.iter().any(|data| data["always"] == true && data["tool"] == "post_it"), "{data:?}");
        let logged: Vec<_> = logged
            .into_iter()
            .filter(|stored| stored.event.data.as_ref().is_some_and(|data| data.get("always").is_none()))
            .collect();
        let data: Vec<Value> = logged.iter().filter_map(|stored| stored.event.data.clone()).collect();
        assert_eq!(logged.len(), 5, "{data:?}");
        assert!(logged.iter().all(|stored| stored.event.who == format!("agent-{}", screen.id)));
        assert!(data.iter().any(|data| data["tool"] == "screens_list" && data["ok"] == true && data["mark"] == "read"));
        assert!(data.iter().any(|data| data["tool"] == "screens_list" && data["ok"] == false));
        assert!(data.iter().any(|data| data["tool"] == "post_it" && data["mark"] == "outward" && data["ok"] == false));
        assert!(data.iter().any(|data| data["tool"] == "post_it" && data["sheet"] == true), "a stripped call says so");
    }

    /// An app's tool on the line (docs/plans/agent-first.md, §7): not listed by itself, listed by `apps_list` and run by
    /// `app_call` with the agent's own principal, by `agent.apps`.
    #[tokio::test]
    async fn an_apps_tool_goes_through_apps_list_and_app_call() {
        use crate::core::identity::permissions::AGENT_APPS;
        use crate::dialog::connectors::{LineUse, Mark, ToolContext, ToolContribution};
        use crate::dialog::llm::LlmTool;
        struct Fake;
        impl SharedTools for Fake {
            fn shared(&self) -> Vec<ToolContribution> {
                vec![ToolContribution {
                    tool: LlmTool {
                        name: "tuner_find".into(),
                        description: "[Радио] find".into(),
                        parameters: json!({}),
                    },
                    app: Some("p-000000000001".into()),
                    permission: "use:music".into(),
                    run: Arc::new(|input: Map<String, Value>, context: ToolContext| {
                        Box::pin(async move { Ok(format!("{} {}", context.principal.id, Value::Object(input))) })
                    }),
                    read_only: true,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                    line: Some(LineUse { grant: AGENT_APPS, mark: Mark::Read }),
                }]
            }
        }
        let bench = bench();
        let fake = Arc::new(Fake);
        bench.line.set_connectors(&fake);
        let apps = key(&[AGENT_APPS]);
        let names: Vec<String> =
            bench.line.tools(&apps).iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["apps_list", "app_call"]);
        let listed = bench.line.call(&apps, "apps_list", &Map::new()).await.unwrap();
        assert!(listed.contains("p-000000000001") && listed.contains("tuner_find") && listed.contains("\"read\""));
        let called = args(json!({ "tool": "tuner_find", "input": { "q": "jazz" } }));
        let answer = bench.line.call(&apps, "app_call", &called).await.unwrap();
        assert_eq!(answer, format!("{} {{\"q\":\"jazz\"}}", apps.id));
        assert!(bench.line.call(&apps, "tuner_find", &Map::new()).await.is_err(), "only through app_call");
        let other = args(json!({ "tool": "tuner_find", "app": "p-000000000002" }));
        assert!(bench.line.call(&apps, "app_call", &other).await.unwrap_err().contains("apps_list"));
        let refused = bench.line.call(&key(&[AGENT_SAY]), "app_call", &called).await.unwrap_err();
        assert!(refused.starts_with("У этого ключа нет права «"), "{refused}");
    }

    /// An app's tool that did nothing after «Разрешить» (the hand check of 11.12, S3: «Would play … nothing played»
    /// came back as done) fails: the agent reads its words as an error, `home.call` says ok false, and the sheet's
    /// first word is «Не вышло» with the words under it — not «Сделано».
    #[tokio::test]
    async fn an_apps_tool_that_did_nothing_is_a_failed_call_on_the_sheet_and_in_the_journal() {
        use crate::core::identity::permissions::AGENT_APPS;
        use crate::dialog::connectors::{LineUse, Mark, ModelWords, ToolContext, ToolContribution};
        use crate::dialog::llm::LlmTool;
        const UNDONE: &str = "Would play «Маяк» (no station here: nothing played).";
        struct Fake;
        impl SharedTools for Fake {
            fn shared(&self) -> Vec<ToolContribution> {
                vec![ToolContribution {
                    tool: LlmTool {
                        name: "radio_play".into(),
                        description: "[Радио] play".into(),
                        parameters: json!({}),
                    },
                    app: Some("p-000000000001".into()),
                    permission: "use:radio".into(),
                    // As the plugins' `act` answers a play that played nothing.
                    run: Arc::new(|_: Map<String, Value>, _: ToolContext| {
                        Box::pin(async move { Err(ModelWords(UNDONE.into()).into()) })
                    }),
                    read_only: false,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                    line: Some(LineUse { grant: AGENT_APPS, mark: Mark::Outward }),
                }]
            }
        }
        let bench = bench();
        let fake = Arc::new(Fake);
        bench.line.set_connectors(&fake);
        let apps = key(&[AGENT_APPS]);
        let settled = Arc::new(Mutex::new(Vec::new()));
        let kept = settled.clone();
        bench.line.line_of(&apps).listen(Arc::new(move |_, event| {
            if let SystemEvent::Settled { word, error, .. } = event {
                kept.lock().unwrap().push((word, error));
            }
        }));
        let (line, asking) = (bench.line.clone(), apps.clone());
        let called = args(json!({ "tool": "radio_play", "input": { "station": "Маяк" } }));
        let asked = tokio::spawn(async move { line.call(&asking, "app_call", &called).await });
        let layer = bench.layer.clone();
        let waiting = move || layer.works.all(None, None).into_iter().find(|work| work.question.is_some());
        until("the person is asked", || waiting().is_some()).await;
        let tap = tap();
        bench.layer.reply_work(tap, &waiting().unwrap().id, crate::talk::system::Reply::Yes).await;
        let answer = asked.await.unwrap();
        assert_eq!(answer, Err(UNDONE.to_string()), "the agent reads it as not done");
        let words = settled.lock().unwrap().clone();
        assert_eq!(words, [("failed".to_string(), None)], "the sheet says «Не вышло» in the hub's words alone");

        crate::course::flush(&bench.db);
        let filter = crate::course::Filter { kinds: vec!["home.call".into()], ..Default::default() };
        let data: Vec<Value> = crate::course::read(&bench.db, &filter)
            .unwrap()
            .into_iter()
            .filter_map(|stored| stored.event.data)
            .filter(|data| data.get("always").is_none())
            .collect();
        assert_eq!(data.len(), 1, "{data:?}");
        assert_eq!(
            (&data[0]["tool"], &data[0]["ok"], &data[0]["why"]),
            (&json!("radio_play"), &json!(false), &json!(UNDONE))
        );
    }

    /// An app tool's sheet and its «Без вопроса» speak only words written for people (the hand check of 11.12, S1:
    /// «вызвать «radio_play» у «p-a2fd1d7eb8a4»», then the tool's description for the model on a Russian sheet): the
    /// app's title, its tool's title and its fields' titles as its manifest gives them in the household's language;
    /// with none, the app's name alone and the values alone; the agent's own `wants` first; the kept key stays.
    #[tokio::test]
    async fn an_apps_tool_is_asked_and_kept_only_in_words_for_people() {
        use crate::core::identity::permissions::AGENT_APPS;
        use crate::dialog::connectors::{LineUse, Mark, ToolContext, ToolContribution};
        use crate::dialog::llm::LlmTool;
        const FOR_MODEL: &str = "Play a radio station on the speaker";
        struct Fake;
        impl SharedTools for Fake {
            fn shared(&self) -> Vec<ToolContribution> {
                let tool = |name: &str| ToolContribution {
                    tool: LlmTool {
                        name: name.into(),
                        description: format!("[Радио] {FOR_MODEL}. Returns what plays."),
                        parameters: json!({ "type": "object", "properties": {
                            "station": { "type": "string", "description": "A name, genre or mood" } } }),
                    },
                    app: Some("p-a2fd1d7eb8a4".into()),
                    permission: "use:radio".into(),
                    run: Arc::new(|_: Map<String, Value>, _: ToolContext| Box::pin(async move { Ok("on".into()) })),
                    read_only: false,
                    plays: false,
                    outside: false,
                    spoken: false,
                    kept: None,
                    line: Some(LineUse { grant: AGENT_APPS, mark: Mark::Outward }),
                };
                vec![tool("radio_play"), tool("radio_next")]
            }
        }
        /// `radio_play` has a title and a field's title for people; `radio_next` has none.
        struct Words;
        impl AppWords for Words {
            fn tool_words(&self, app: &str, tool: &str) -> Option<ToolWords> {
                (app == "p-a2fd1d7eb8a4").then(|| ToolWords {
                    app: "Радио".into(),
                    title: (tool == "radio_play").then(|| "Включить станцию".into()),
                    labels: match tool {
                        "radio_play" => std::collections::BTreeMap::from([("station".into(), "Станция".into())]),
                        _ => Default::default(),
                    },
                })
            }
        }
        let bench = bench();
        let fake = Arc::new(Fake);
        bench.line.set_connectors(&fake);
        let words = Arc::new(Words);
        bench.line.set_app_words(&words);
        let apps = key(&[AGENT_APPS]);
        let asked_sheet = |given: Value| {
            let (line, asking, layer) = (bench.line.clone(), apps.clone(), bench.layer.clone());
            async move {
                let asked = tokio::spawn(async move { line.call(&asking, "app_call", &args(given)).await });
                let waiting = move || {
                    layer
                        .works
                        .all(None, None)
                        .into_iter()
                        .find(|work| work.question.as_ref().is_some_and(|q| q.waits()))
                };
                until("the person is asked", || waiting().is_some()).await;
                (asked, waiting().unwrap())
            }
        };

        // The app's words for people.
        let (asked, work) = asked_sheet(json!({ "tool": "radio_play", "input": { "station": "Маяк" } })).await;
        let question = work.question.clone().unwrap();
        let sheet = question.sheet.clone().unwrap();
        assert_eq!(sheet["head"], "Hermes хочет воспользоваться «Радио»: Включить станцию");
        assert_eq!(question.text, "Hermes хочет воспользоваться «Радио»: Включить станцию. Разрешить?");
        assert_eq!(
            sheet["facts"],
            json!([["Приложение", "Радио"], ["Действие", "Включить станцию"], ["Станция", "Маяк"]])
        );
        assert_eq!(sheet["peek"]["rows"], json!([{ "text": "Станция", "value": "Маяк" }]));
        let shown = sheet.to_string();
        for model in ["p-a2fd1d7eb8a4", "radio_play", "station", FOR_MODEL, "A name, genre or mood"] {
            assert!(!shown.contains(model), "«{model}» is not for people: {shown}");
        }
        // «Всегда можно» by a tap: kept by the app's id and the tool, shown in the same words.
        bench.layer.reply_work(tap(), &work.id, crate::talk::system::Reply::Choice(1)).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok("on"));
        assert_eq!(bench.line.always_of(&apps.id), ["p-a2fd1d7eb8a4:radio_play"]);
        let kept = AlwaysShown {
            key: "p-a2fd1d7eb8a4:radio_play".into(),
            title: "Включить станцию".into(),
            sub: "Радио".into(),
        };
        assert_eq!(bench.line.always_shown_of(&apps.id), std::slice::from_ref(&kept));

        // No title for the action nor the field: the app's name alone, the value alone.
        let (asked, work) = asked_sheet(json!({ "tool": "radio_next", "input": { "station": "Маяк" } })).await;
        let sheet = work.question.clone().unwrap().sheet.unwrap();
        assert_eq!(sheet["head"], "Hermes хочет воспользоваться «Радио»");
        assert_eq!(sheet["facts"], json!([["Приложение", "Радио"], ["Данные", "Маяк"]]));
        assert_eq!(sheet["peek"]["rows"], json!([{ "text": "Маяк" }]));
        assert!(!sheet.to_string().contains(FOR_MODEL) && !sheet.to_string().contains("station"), "{sheet}");
        bench.layer.reply_work(tap(), &work.id, crate::talk::system::Reply::Choice(1)).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok("on"));
        let bare =
            AlwaysShown { key: "p-a2fd1d7eb8a4:radio_next".into(), title: "Радио".into(), sub: String::new() };
        assert_eq!(bench.line.always_shown_of(&apps.id), [kept, bare]);

        // The agent's own words come first; its `wants` leads the head.
        bench.line.forget_always(&apps.id, "p-a2fd1d7eb8a4:radio_play");
        let given =
            json!({ "tool": "radio_play", "input": { "station": "Маяк" }, "sheet": { "wants": "включить «Маяк»" } });
        let (asked, work) = asked_sheet(given).await;
        let sheet = work.question.clone().unwrap().sheet.unwrap();
        assert_eq!(sheet["head"], "Hermes хочет включить «Маяк»");
        bench.layer.reply_work(tap(), &work.id, crate::talk::system::Reply::Yes).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok("on"));
        // The agent is asked for those words in the person's language, on the call and in the sheet's schema.
        let listed = bench.line.tools(&apps);
        let call = listed.iter().find(|tool| tool["name"] == "app_call").unwrap();
        assert!(call["description"].as_str().unwrap().contains("`wants`"), "{call}");
        let wants = call["inputSchema"]["properties"]["sheet"]["properties"]["wants"]["description"].as_str().unwrap();
        assert!(wants.contains("in their language (the household's: "), "{wants}");
    }

    /// The skills on the line (docs/plans/agent-first.md, §8): listed and read by `agent.skills`; an agent's own skill
    /// is marked with its system and works at once; the person's it neither changes nor removes.
    #[tokio::test]
    async fn an_agent_reads_the_skills_and_writes_its_own() {
        use crate::core::identity::permissions::AGENT_SKILLS;
        let bench = bench();
        let dir = tempfile::tempdir().unwrap();
        let store = crate::agent_skills::SkillStore::new(Some(dir.path().join("skills")), || None);
        bench.line.set_skills(&store);
        let agent = key(&[AGENT_SKILLS]);
        let listed = bench.line.call(&agent, "skills_list", &Map::new()).await.unwrap();
        assert!(listed.contains("duowave-home") && listed.contains("bundled"), "{listed}");
        let read = bench.line.call(&agent, "skill_open", &args(json!({ "name": "duowave-desks" }))).await.unwrap();
        assert!(read.contains("widget_place"), "{read}");
        let skill = json!({ "name": "coffee-orders", "description": "How this home orders coffee", "text": "Ask the size first." });
        let saved = bench.line.call(&agent, "skill_save", &args(skill)).await.unwrap();
        assert!(saved.starts_with("saved «coffee-orders»"), "{saved}");
        let mine = store.info("coffee-orders").unwrap();
        assert_eq!(mine.by.as_deref(), Some("agent-a1b2c3d4e5f6"));
        assert!(bench
            .line
            .call(&agent, "skill_open", &args(json!({ "name": "coffee-orders" })))
            .await
            .unwrap()
            .contains("size first"));
        store.save("house-rules", "The person's own rules", "Quiet after nine.", &[], None).unwrap();
        let refused =
            bench.line.call(&agent, "skill_remove", &args(json!({ "name": "house-rules" }))).await.unwrap_err();
        assert!(refused.contains("person's skill"), "{refused}");
        assert!(bench.line.call(&agent, "skill_remove", &args(json!({ "name": "coffee-orders" }))).await.is_ok());
        let without = bench.line.call(&key(&[AGENT_SAY]), "skills_list", &Map::new()).await.unwrap_err();
        assert!(without.starts_with("У этого ключа нет права «"), "{without}");
        assert!(skills_open(&bench.line, &key(&[AGENT_SAY])).is_none() && skills_open(&bench.line, &agent).is_some());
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
        // The agent's own question, kept with its own kind, not as a question of rights (finding 24 of 11.12).
        assert_eq!(question.kind, Some(Kind::Question));
        let said = bench.layer.answer(admin(), &work.id, Kind::Question, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(said, "Передал ответ.");
        assert_eq!(asked.await.unwrap().as_deref(), Ok("yes"));

        // Its end, with the result.
        let end = args(json!({ "task": "t-1", "line": "Купил за 2900", "state": "ready" }));
        assert_eq!(bench.line.call(&agent, "task_step", &end).await.as_deref(), Ok("ended"));
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the work ends", || layer.works.get(&id).is_some_and(|work| !work.going())).await;
    }

    /// An agent's plan of its task (docs/plans/projects-board.md, §2) is kept on the work whole; a step with the same
    /// words stays done when the plan comes again, and a plan with no words is refused.
    #[tokio::test]
    async fn an_agents_plan_is_kept_on_its_work() {
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let agent = key(&["agent.*"]);
        let task = args(json!({ "task": "t-7", "title": "Четыре дня в Лиссабоне" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent = move || layer.works.all(None, None).into_iter().find(|work| work.title.contains("Лиссабон"));
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();

        let plan = args(json!({ "task": "t-7", "sub": "14–18 мая · двое", "entries": [
            { "text": "Найти прямые рейсы", "state": "done" },
            { "text": "Тихий отель у моря", "state": "working" },
            { "text": "Забронировать и оплатить" }
        ] }));
        let noted = bench.line.call(&agent, "task_plan", &plan).await.unwrap();
        assert_eq!(
            noted,
            "noted; the plan:\n1. [done] Найти прямые рейсы\n2. [working] Тихий отель у моря\n3. [pending] Забронировать \
             и оплатить"
        );
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the plan is the work's", || layer.works.get(&id).and_then(|work| work.plan).is_some()).await;
        let kept = bench.layer.works.get(&work.id).unwrap().plan.unwrap();
        assert_eq!((kept.done, kept.total, kept.sub.as_deref()), (1, 3, Some("14–18 мая · двое")));

        let again = args(json!({ "task": "t-7", "entries": [
            { "text": "найти прямые рейсы", "state": "pending" },
            { "text": "Отель у моря", "state": "done" }
        ] }));
        let noted = bench.line.call(&agent, "task_plan", &again).await.unwrap();
        assert_eq!(
            noted, "noted; the plan:\n1. [done] найти прямые рейсы\n4. [done] Отель у моря",
            "a new step's number is new"
        );
        let layer = bench.layer.clone();
        let id = work.id.clone();
        until("the plan changes", || {
            layer.works.get(&id).and_then(|work| work.plan).is_some_and(|plan| plan.total == 2)
        })
        .await;
        let kept = bench.layer.works.get(&work.id).unwrap().plan.unwrap();
        assert_eq!(kept.done, 2, "the same words stay done: {kept:?}");

        let empty = args(json!({ "task": "t-7", "entries": [{ "text": "  " }] }));
        assert!(bench.line.call(&agent, "task_plan", &empty).await.is_err());

        // The person's words into its plan (docs/plans/continuous-talk-b9.md, step 4): the answer gives the numbers.
        let place = args(json!({ "task": "t-7", "request": "Завтрак включён", "after": 4 }));
        let placed = bench.line.call(&agent, "task_place", &place).await.unwrap();
        assert!(placed.starts_with("placed as step 5; the plan:\n"), "{placed}");
        assert!(placed.ends_with("4. [done] Отель у моря\n5. [pending] Завтрак включён (the person's)"), "{placed}");
        let kept = bench.layer.works.get(&work.id).unwrap().plan.unwrap();
        assert_eq!(
            kept.entries.last().map(|entry| (entry.text.as_str(), entry.yours)),
            Some(("Завтрак включён", true))
        );
        let nowhere = args(json!({ "task": "t-7", "request": "x", "after": 9 }));
        let refused = bench.line.call(&agent, "task_place", &nowhere).await.unwrap_err();
        assert_eq!(refused, "there is no entry 9 in the plan");
    }

    /// Where a thing is made (docs/plans/agent-first.md, §11): a task that leaves files gets a project of its own by
    /// `project_start` — the work is put in it, once — and the person's choice is kept on that project by
    /// `project_way`, for the next tasks there. A task in no project keeps no way.
    #[tokio::test]
    async fn an_agents_task_gets_a_project_and_keeps_the_way_chosen() {
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let _chat = crate::talk::chat::Chat::new(bench.db.clone(), EventBus::new(), bench.layer.clone(), None);
        let agent = key(&["agent.*"]);
        let task = args(json!({ "task": "t-5", "title": "Панель Hetzner" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent = move || layer.works.all(None, None).into_iter().find(|work| work.title == "Панель Hetzner");
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();

        let way = args(json!({ "task": "t-5", "way": "program" }));
        assert!(bench.line.call(&agent, "project_way", &way).await.is_err(), "no project yet");
        let start = args(json!({ "task": "t-5", "title": "Hetzner" }));
        let said = bench.line.call(&agent, "project_start", &start).await.unwrap();
        assert!(said.starts_with("The project «Hetzner» is made and this task is in it, with the files"), "{said}");
        let project = bench.layer.project_of(&bench.layer.works.get(&work.id).unwrap()).expect("the work is in it");
        assert_eq!(project.title, "Hetzner");
        let again = bench.line.call(&agent, "project_start", &start).await.unwrap();
        assert!(again.starts_with("This task is already in the project «Hetzner»."), "{again}");

        assert!(bench.line.call(&agent, "project_way", &args(json!({ "task": "t-5", "way": "both" }))).await.is_err());
        assert!(bench.line.call(&agent, "project_way", &way).await.unwrap().contains("made as program"));
        let kept = crate::talk::threads::thread(&bench.db, &project.id).unwrap().unwrap();
        assert_eq!(crate::talk::chat::way_of(&kept), Some("program"));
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
        // The hand checks of 12.12: a thing left without its picture (here not taken) is shown, and the agent told once
        // a task.
        let told = bench.line.call(&agent, "show_card", &card).await.unwrap();
        assert!(told != "shown" && told.contains("1") && told.contains("picture"), "{told}");
        let kept = bench.layer.works.get(&work.id).unwrap().card.expect("kept with the work");
        assert_eq!(kept.parts["items"][0]["title"], "Тихий берег");
        assert!(kept.parts["items"][0].get("picture").is_none(), "a picture not taken is left out");
        assert_eq!(kept.say(), Some("Нашёл три фильма."));
        assert!(kept.words.contains("Тихий берег"));
        assert_eq!(bench.line.call(&agent, "show_card", &card).await.as_deref(), Ok("shown"), "once a task");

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

    /// Finding 3 of the hand check of 09.12: with two tasks of the agent going, a question that names none was a work
    /// of its own each time; hung on the latest task, it went to the wrong work on 20.12. Now nothing is guessed (layer
    /// 3 of docs/plans/continuous-talk-b9-fixes.md): the call is refused with words that ask for its task, no work is
    /// made and no work gets a question; asked again with its task, it is that task's.
    #[tokio::test]
    async fn a_question_with_no_task_among_several_is_refused() {
        let bench = bench();
        let agent = key(&["agent.*"]);
        for (task, title) in [("t-1", "Рецепты обеда"), ("t-2", "Фильмы на вечер")] {
            let card = args(json!({ "task": task, "title": title }));
            assert_eq!(bench.line.call(&agent, "desk_card", &card).await.as_deref(), Ok("shown"));
        }
        let layer = bench.layer.clone();
        let titled = move |title: &str| layer.works.all(None, None).into_iter().find(|work| work.title == title);
        until("both tasks show", || titled("Фильмы на вечер").is_some() && titled("Рецепты обеда").is_some()).await;
        let before = bench.layer.works.all(None, None).len();

        let question = args(json!({ "question": "Взять с субтитрами?", "wait": 5 }));
        let refused = bench.line.call(&agent, "ask_yes_no", &question).await.unwrap_err();
        assert_eq!(
            refused,
            "Назовите задачу: передайте в task её id из строки задачи (dw-…) или тот, что вы дали ей в desk_card."
        );
        assert_eq!(bench.layer.works.all(None, None).len(), before, "no work of its own");
        assert!(bench.layer.works.all(None, None).iter().all(|work| work.question.is_none()), "no question anywhere");

        let films = titled("Фильмы на вечер").unwrap();
        let (line, asking) = (bench.line.clone(), agent.clone());
        let asked = tokio::spawn(async move {
            let question = args(json!({ "question": "Взять с субтитрами?", "task": "t-2", "wait": 5 }));
            line.call(&asking, "ask_yes_no", &question).await
        });
        let layer = bench.layer.clone();
        let id = films.id.clone();
        until("the question is the named task's", || layer.works.get(&id).and_then(|work| work.question).is_some())
            .await;
        let other = titled("Рецепты обеда").unwrap();
        assert!(bench.layer.works.get(&other.id).unwrap().question.is_none());
        bench.layer.answer(admin(), &films.id, Kind::Question, false, crate::talk::ready::Answer::Yes).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok("yes"));
    }

    /// The hand check of 11.12, finding 24: an agent's own question about its task is the work's waiting state, not a
    /// call with a short wait. With no answer in the call's time the agent hears it stays open (never «no answer»), the
    /// work keeps it with its own kind and waits for the person; the same question asked again waits on it with no new
    /// question; an answer given after the call comes back to the agent's next asking of it, here where the task takes
    /// no words.
    #[tokio::test]
    async fn an_agents_own_question_stays_open_past_its_call_and_its_answer_still_comes() {
        let bench = bench();
        bench.line.set_talk(&bench.layer);
        let agent = key(&["agent.*"]);
        let task = args(json!({ "task": "t-3", "title": "Меню на неделю" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent = move || layer.works.all(None, None).into_iter().find(|work| work.title == "Меню на неделю");
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();
        let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = asks.clone();
        bench.line.line_of(&agent).listen(Arc::new(move |_, event| {
            if matches!(event, SystemEvent::Asks { .. }) {
                counted.fetch_add(1, Ordering::Relaxed);
            }
        }));
        let choose = || {
            let (line, asking) = (bench.line.clone(), agent.clone());
            tokio::spawn(async move {
                let question = args(json!({ "question": "Какой вариант меню оставляем?", "task": "t-3", "wait": 5,
                    "options": ["Первый", "Второй", "Третий"] }));
                line.call(&asking, "ask_choice", &question).await
            })
        };

        tokio::time::pause();
        let asked = choose();
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok(STILL_OPEN), "the question stays open, never «no answer»");
        let question = bench.layer.works.get(&work.id).unwrap().question.expect("the work keeps its question");
        assert_eq!(question.kind, Some(Kind::Question));
        assert!(bench.layer.waiting().iter().any(|waiting| waiting.id == work.id), "«Ждёт вас»");

        // Asked again: it waits on the same question, and the person's choice answers it.
        let again = choose();
        let line = bench.line.line_of(&agent);
        until("it waits again", || !locked(&line.waiting).is_empty()).await;
        assert_eq!(asks.load(Ordering::Relaxed), 1, "no new question");
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Choice(1)).await.is_some());
        assert_eq!(again.await.unwrap().as_deref(), Ok("Второй"));

        // An answer after the call: the task takes no words, so the agent's next asking of it gets the answer at once.
        let late = choose();
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(late.await.unwrap().as_deref(), Ok(STILL_OPEN));
        assert_eq!(asks.load(Ordering::Relaxed), 2);
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Choice(2)).await.is_some());
        until("the answer is kept for the agent", || !locked(&line.answered).is_empty()).await;
        assert_eq!(choose().await.unwrap().as_deref(), Ok("Третий"));
        assert_eq!(asks.load(Ordering::Relaxed), 2, "answered with no new question");
    }

    /// The re-check of 11.12, N38, again: the time of a call has one source. DuoWave gives the harness of an agent it
    /// runs `AGENT_CALL` (own_agent/config.rs writes it into Hermes's and FreeHand's settings), and a question's call
    /// there waits that less the harness's own slack, the person's whole time, as a gate does; the simple agent, in the
    /// hub, waits the same. An agent connected by hand, whose harness DuoWave does not know, hears «still open» soon.
    /// The schema says each its own numbers.
    #[tokio::test]
    async fn a_questions_call_waits_by_its_agents_harness_and_duowave_gives_its_own_agents_the_time() {
        assert_eq!(Harness::Known(AGENT_CALL).open_wait() + CALL_SLACK, AGENT_CALL);
        assert_eq!(Harness::Known(AGENT_CALL).open_wait(), ON_PERSON, "the person's whole time");
        assert_eq!(Harness::Hub.open_wait(), ON_PERSON);
        assert_eq!(Harness::Unknown.open_wait(), OPEN_SHORT);
        let shorter = Duration::from_secs(60);
        assert_eq!(Harness::Known(shorter).open_wait(), shorter - CALL_SLACK, "a harness that gives less is kept");

        let bench = bench();
        let agent = key(&["agent.*"]);
        let wait_of = |agent: &Principal| {
            let listed = bench.line.tools(agent);
            let tool = listed.iter().find(|tool| tool["name"] == "ask_yes_no").cloned().unwrap();
            tool["inputSchema"]["properties"]["wait"]["description"].as_str().unwrap().to_string()
        };
        let task = args(json!({ "task": "t-7", "title": "Ужин в субботу" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let (short, whole) = (OPEN_SHORT.as_secs(), ON_PERSON.as_secs());
        assert!(
            wait_of(&agent).starts_with(&format!(
                "Seconds this call waits, 5 to {short}; none: {short}. With a sheet: 5 to {whole}; none: {whole}."
            )),
            "{}",
            wait_of(&agent)
        );
        let ask = |question: &'static str| {
            let (line, asking) = (bench.line.clone(), agent.clone());
            tokio::spawn(async move {
                line.call(&asking, "ask_yes_no", &args(json!({ "question": question, "task": "t-7" }))).await
            })
        };

        tokio::time::pause();
        let asked = ask("Бронировать на семь?");
        tokio::time::advance(OPEN_SHORT + Duration::from_secs(1)).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok(STILL_OPEN), "a harness DuoWave does not know: soon");

        // The built-in agent's line: its harness has DuoWave's time, and the call waits the person's whole time in it.
        bench.line.line_of(&agent).set_harness(Harness::Known(AGENT_CALL));
        assert!(wait_of(&agent).starts_with(&format!("Seconds this call waits, 5 to {whole}; none: {whole}. The")));
        let asked = ask("Бронировать на восемь?");
        tokio::time::advance(OPEN_SHORT + Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        assert!(!asked.is_finished(), "it still waits on the person");
        tokio::time::advance(ON_PERSON).await;
        assert_eq!(asked.await.unwrap().as_deref(), Ok(STILL_OPEN));
    }

    /// A call that waits on the person keeps its stream alive (the re-check of 11.12, N38): a comment line while it
    /// waits, so a client that gives up on a silent connection (`freehand mcp call`) keeps it, then the message. One
    /// that answers at once is plain JSON, as before.
    #[tokio::test]
    async fn a_call_that_waits_keeps_its_stream_alive_and_a_quick_one_answers_as_json() {
        let content =
            |response: &Response| response.headers()[axum::http::header::CONTENT_TYPE].to_str().unwrap().to_string();
        let body = |response: Response| async move {
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            String::from_utf8(bytes.to_vec()).unwrap()
        };
        let quick =
            answer_of(json!(1), async { json!({ "jsonrpc": "2.0", "id": 1 }) }, Duration::from_millis(200)).await;
        assert_eq!(content(&quick), "application/json");
        assert_eq!(body(quick).await, r#"{"id":1,"jsonrpc":"2.0"}"#);

        let slow = answer_of(
            json!(2),
            async {
                tokio::time::sleep(Duration::from_millis(250)).await;
                json!({ "jsonrpc": "2.0", "id": 2 })
            },
            Duration::from_millis(50),
        )
        .await;
        assert_eq!(content(&slow), "text/event-stream");
        let said = body(slow).await;
        assert!(said.starts_with(": keepalive\n\n"), "{said}");
        assert!(said.ends_with("event: message\ndata: {\"id\":2,\"jsonrpc\":\"2.0\"}\n\n"), "{said}");
    }

    /// The re-check of 11.12, N39: an agent's step in English stood on a Russian task's card. What the person reads
    /// of a task's steps and plan is in the task's language, as DuoWave's note names it, and the line's instructions
    /// say the same of everything the person sees, the words the agent writes while it works too.
    #[test]
    fn the_tools_whose_words_the_person_reads_ask_for_the_tasks_language() {
        let bench = bench();
        let listed = bench.line.tools(&key(&["agent.*"]));
        let tool = |name: &str| listed.iter().find(|tool| tool["name"] == name).unwrap().clone();
        let step = tool("task_step");
        for words in [
            &step["description"],
            &step["inputSchema"]["properties"]["line"]["description"],
            &tool("task_plan")["description"],
        ] {
            assert!(words.as_str().unwrap().ends_with(PEOPLE_READ), "{words}");
        }
        assert!(PEOPLE_READ.contains("the language DuoWave's note names for the task"));
        assert!(INSTRUCTIONS.contains("the words you write while you work — in the language DuoWave's note names"));
    }

    /// The re-check of 11.12, N38: FreeHand's command running `ask_choice` was cut at its harness's 120 s while the
    /// line still waited (300 s then), and the agent asked again: the question went out by voice twice. A question's
    /// call answers within the harness's time, its numbers are the ones the agent reads, and its «still open» says how
    /// the answer comes; the same question asked again while the first call still waits goes out to nobody anew — one
    /// question for the work, one line in the outbox — and both calls hear the one answer.
    #[tokio::test]
    async fn a_question_asked_again_while_its_first_call_waits_goes_out_once_and_both_calls_hear_the_answer() {
        let bench = bench();
        let agent = key(&["agent.*"]);
        let listed = bench.line.tools(&agent);
        for name in ["ask_yes_no", "ask_choice"] {
            let tool = listed.iter().find(|tool| tool["name"] == name).unwrap();
            let wait = tool["inputSchema"]["properties"]["wait"]["description"].as_str().unwrap();
            let most = OPEN_SHORT.as_secs();
            assert!(
                wait.starts_with(&format!("Seconds this call waits, 5 to {most}; none: {most}.")),
                "{name}: {wait}"
            );
        }
        assert!(STILL_OPEN.contains("do not ask it again") && STILL_OPEN.contains("comes to you in this task"));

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
        use crate::settings::definitions::{QuietHours, QUIET_HOURS};
        let db = Arc::new(crate::storage::Db::memory());
        let settings = Arc::new(crate::settings::SettingsService::new(db.clone(), EventBus::new()));
        settings.set(&QUIET_HOURS, &QuietHours { from: 0, to: 0 }, None).unwrap();
        let zone = Arc::new(|| -> chrono_tz::Tz { "Europe/Moscow".parse().unwrap() });
        let outbox = Outbox::new(db, settings, false, zone, Arc::new(|| None));
        outbox.set_channels(Arc::new(Seen(Mutex::new(Vec::new()))));
        bench.line.set_outbox(&outbox);
        bench.line.set_talk(&bench.layer);

        let task = args(json!({ "task": "t-5", "title": "Прогулка на воскресенье" }));
        assert_eq!(bench.line.call(&agent, "desk_card", &task).await.as_deref(), Ok("shown"));
        let layer = bench.layer.clone();
        let of_agent =
            move || layer.works.all(None, None).into_iter().find(|work| work.title == "Прогулка на воскресенье");
        until("the work shows", || of_agent().is_some()).await;
        let work = of_agent().unwrap();
        let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = asks.clone();
        let line = bench.line.line_of(&agent);
        line.listen(Arc::new(move |_, event| {
            if matches!(event, SystemEvent::Asks { .. }) {
                counted.fetch_add(1, Ordering::Relaxed);
            }
        }));
        let choose = || {
            let (home, asking) = (bench.line.clone(), agent.clone());
            tokio::spawn(async move {
                let question = args(json!({ "question": "Какой вариант прогулки взять?", "task": "t-5",
                    "options": ["Пляж", "Старый город", "Водопад"] }));
                home.call(&asking, "ask_choice", &question).await
            })
        };
        let calls = |line: &AgentLine| locked(&line.waiting).values().map(Vec::len).sum::<usize>();

        let first = choose();
        until("the first call waits", || calls(&line) == 1).await;
        let second = choose();
        until("the second call waits beside it", || calls(&line) == 2).await;
        assert_eq!(asks.load(Ordering::Relaxed), 1, "one question for the work");
        let sent: Vec<_> = outbox.journal(None, 10).into_iter().filter(|item| item.text.contains("прогулки")).collect();
        assert_eq!(sent.len(), 1, "the question goes out once: {sent:?}");

        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Choice(1)).await.is_some());
        assert_eq!(first.await.unwrap().as_deref(), Ok("Старый город"));
        assert_eq!(second.await.unwrap().as_deref(), Ok("Старый город"));
        assert!(locked(&line.open).is_empty() && locked(&line.waiting).is_empty(), "answered: nothing left open");

        // Asked once more and cut off before the answer: the answer waits for the agent's next asking, which gets it
        // at once and goes out to nobody.
        tokio::time::pause();
        let (home, asking) = (bench.line.clone(), agent.clone());
        let late = tokio::spawn(async move {
            let question = args(json!({ "question": "Какой вариант прогулки взять?", "task": "t-5", "wait": 5,
                "options": ["Пляж", "Старый город", "Водопад"] }));
            home.call(&asking, "ask_choice", &question).await
        });
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(late.await.unwrap().as_deref(), Ok(STILL_OPEN));
        assert!(bench.layer.reply_work(admin(), &work.id, Reply::Choice(2)).await.is_some());
        until("the answer is kept for the agent", || !locked(&line.answered).is_empty()).await;
        assert_eq!(choose().await.unwrap().as_deref(), Ok("Водопад"));
        let sent = outbox.journal(None, 10).into_iter().filter(|item| item.text.contains("прогулки")).count();
        assert_eq!((asks.load(Ordering::Relaxed), sent), (2, 2), "the answered one went out to nobody anew");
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
                // A server's tool names itself by its `title` and its fields by their descriptions, or not at all.
                let tool = |name: &str| {
                    let (title, field) = match name {
                        "add" => (
                            json!("Добавить дело"),
                            json!({ "type": "string", "title": "Что добавить", "description": "The task's words" }),
                        ),
                        _ => (Value::Null, json!({ "type": "string" })),
                    };
                    let schema = json!({ "type": "object", "properties": { "query": field } });
                    ListedTool::from_json(json!({ "name": name, "title": title, "inputSchema": schema })).unwrap()
                };
                let passed = |server: &str, title: &str, name: &str, asks: bool| Passed {
                    name: name_of(server, name),
                    server_id: server.into(),
                    server_title: title.into(),
                    tool: tool(name),
                    asks,
                    danger: None,
                    long: false,
                    needs: None,
                    web: server == "exa",
                };
                vec![passed("exa", "Exa", "search", false), passed("todo", "Дела", "add", true)]
            }
            async fn call(
                &self,
                passed: &Passed,
                arguments: Map<String, Value>,
                _: &Principal,
                _: Option<String>,
            ) -> Result<Called, String> {
                self.calls.lock().unwrap().push((passed.name.clone(), arguments));
                Ok(Called { text: format!("{}: done", passed.name), ..Called::default() })
            }
        }

        let bench = bench();
        assert!(bench.line.web_tools().is_empty(), "no servers passed");
        let fake = Arc::new(Fake::default());
        bench.line.set_servers(fake.clone());
        assert_eq!(bench.line.web_tools(), ["exa_search"], "the simple agent's note names its web tools");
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

        // What the line of its task says while a call goes (docs/plans/chat-flow.md, section 1): a tool of the web by
        // its meaning, any other server by its title, the agent's own words and cards not at all.
        let does = |tool: &str, input: Value| {
            let doing = bench.line.doing_of_call(&agent, tool, &args(input));
            doing.map(|(_, task, doing)| (task, serde_json::to_value(doing).unwrap()))
        };
        let of = |doing: Value| Some(("t-1".to_string(), doing));
        assert_eq!(does("exa_search", json!({ "query": "кино" })), of(json!({ "kind": "search" })));
        let page = json!({ "url": "https://www.kino.example/afisha" });
        assert_eq!(does("exa_search", page), of(json!({ "kind": "fetch", "site": "kino.example" })));
        assert_eq!(does("todo_add", json!({})), of(json!({ "kind": "connection", "name": "Дела" })));
        assert_eq!(does("task_plan", json!({ "task": "t-1" })), of(json!({ "kind": "plan" })));
        for quiet in ["say", "show_card", "desk_card", "task_step", "ask_yes_no"] {
            assert_eq!(does(quiet, json!({})), None, "{quiet}");
        }
        assert_eq!(does("no_such_tool", json!({})), None);

        // A tool that may change something: the work's question, its sheet with the request as sent; «Нет» keeps it
        // away.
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
        assert_eq!(question.text, "Hermes хочет воспользоваться «Дела»: Добавить дело. Разрешить?");
        let sheet = question.sheet.clone().expect("the call's sheet");
        assert_eq!(
            sheet["facts"],
            json!([["Сервер", "Дела"], ["Действие", "Добавить дело"], ["Что добавить", "хлеб"]]),
            "the hub's facts name the server, the action and the data in the server's words"
        );
        assert_eq!(question.danger, Some(Danger::Outside));
        bench.layer.answer(admin(), &work.id, Kind::Permission, false, crate::talk::ready::Answer::No).await;
        let refused = adding.await.unwrap().unwrap_err();
        assert!(refused.starts_with("not called"), "{refused}");
        assert_eq!(fake.calls.lock().unwrap().len(), 1, "nothing reached the server");
    }
}
