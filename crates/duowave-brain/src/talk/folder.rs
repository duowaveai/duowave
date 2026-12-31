//! The executor «папка» (docs/plans/router-and-works.md, block A, 10): a work in a work folder — an agent in its own
//! copy of the folder, on its own branch — is a work of the kind `folder`, the fourth after the workshop's apps, the
//! background tools and the apps' tasks. Both builds have it; the heavy part — copies, agents, journals — is the
//! helper's (src/works, the computer's build only), and this executor speaks to it only through the port
//! `WorksPort`: begin, add on the way, how it goes, stop, and the helper's messages. No helper with works — «Для работы
//! в папках нужен компьютер».
//!
//! Stage 3 begins a work from the panel («Новая работа»), says how it goes («правит `form.ts`», from its journal,
//! without a model), adds on the way (a note waits for the run's end and goes to the agent in the same session), stops
//! it, and ends it by the road of the background works: «Готово» with the branch, the folder's checks and the dollars
//! (`told`). A plan's limit is the work's open question «подождать или остановить?»: silence waits too. Voice is stage
//! 5. Each run of the agent is a deal of the router, by the key `work:folder:<id>`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde::{Deserialize, Serialize};

use super::asked::Kind;
use super::executor::{ByVoice, Closed, Doing, Executor, Facts, Put, Report, Reporter, Started, Told};
use super::layer::{AgentReach, TalkLayer};
use super::origin::Origin;
use super::pack::{self, fill, FolderWords};
use super::work_tools::Refusal;
use super::works::{End, NewWork, Offer, Question, Work, WorkResult, WorkState, FOLDER};
use crate::router::budgets::{Budget, Measure, Spending};
use crate::router::{Spent, WorkerAsk, WorkerDeal};
use crate::utils::time::now_ms;

/// Its name in the records.
pub const FOLDER_EXECUTOR: &str = "folder";
/// A limit's question is taken without the wake word this long; unanswered, the work simply waits.
const ASK_FOR_MS: u64 = 60_000;

/// A work to begin in a folder: the folder's id, the task as the person gave it, its title, the agent and the model
/// asked (none — the folder's), and the words that make an agent go on in its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderStart {
    pub folder: String,
    pub task: String,
    pub title: String,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub resume: String,
    /// The set chosen for this work (router/sets.rs): said in the phrase or picked in the panel.
    pub set: Option<String>,
    /// How our system does it (stage 6): `review`, `plan`; none — at once, one run.
    pub way: Option<String>,
}

/// What a work in a folder is at, from its journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", content = "what", rename_all = "camelCase")]
pub enum FolderDoing {
    Begins,
    Prepares,
    Reads(String),
    Edits(String),
    Runs(String),
    Searches(String),
    Fetches(String),
    Thinks,
    Writes,
    Checks(String),
    Hands,
    /// A plan's limit holds it: until when, if known.
    Waits(Option<u64>),
    /// Its budget is used up: it waits for «добавить» or «остановить».
    WaitsBudget,
    /// «С планом»: the plan waits for «да».
    WaitsPlan,
    /// Its agent is not signed in: it goes on by itself once the person signed in.
    WaitsSignin,
}

/// A check of the folder after the agent: the command, whether it passed, its code, how long, the end of its output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderCheck {
    pub command: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    pub ms: u64,
    pub tail: String,
}

/// Why a work in a folder ended as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FolderWhy {
    Auth,
    Billing,
    Budget,
    Turns,
    Refused,
    Limit,
    NoAgent,
    Folder,
    Git,
    Failed,
    /// The regulator «Что может уходить из дома» keeps the agent's model in.
    Closed,
    /// «С проверкой»: the review's blocking remarks were not fixed in its rounds.
    Review,
}

impl FolderWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            FolderWhy::Auth => "auth",
            FolderWhy::Billing => "billing",
            FolderWhy::Budget => "budget",
            FolderWhy::Turns => "turns",
            FolderWhy::Refused => "refused",
            FolderWhy::Limit => "limit",
            FolderWhy::NoAgent => "no-agent",
            FolderWhy::Folder => "folder",
            FolderWhy::Git => "git",
            FolderWhy::Failed => "failed",
            FolderWhy::Closed => "closed",
            FolderWhy::Review => "review",
        }
    }

    pub fn parse(text: &str) -> Option<FolderWhy> {
        [
            FolderWhy::Auth,
            FolderWhy::Billing,
            FolderWhy::Budget,
            FolderWhy::Turns,
            FolderWhy::Refused,
            FolderWhy::Limit,
            FolderWhy::NoAgent,
            FolderWhy::Folder,
            FolderWhy::Git,
            FolderWhy::Failed,
            FolderWhy::Closed,
            FolderWhy::Review,
        ]
        .into_iter()
        .find(|why| why.as_str() == text)
    }
}

/// What a work in a folder came to: the folder and the agent by name, the branch and whether it reached the folder,
/// the checks, the dollars (by a plan — what a key would have cost; none — unknown), the agent's last message, why it
/// ended so and the error in the agent's or git's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderTold {
    pub folder: String,
    pub agent: String,
    pub branch: String,
    pub fetched: bool,
    pub changed: bool,
    pub checks: Vec<FolderCheck>,
    pub checks_skipped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usd_micro: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<FolderWhy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// «С проверкой»: `clean`, `fixed:<n>`, or the remarks left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
}

/// How a work in a folder ended, for the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderEnd {
    Ready,
    Unfinished,
    Failed,
    Stopped,
}

/// What the helper tells the executor.
#[derive(Debug, Clone, PartialEq)]
pub enum PortEvent {
    /// The notes said on the way went to the agent.
    Taken { id: String },
    /// Who answers it now: the agent's way and model.
    Model { id: String, provider: String, model: String },
    /// A plan's limit holds it: until when, if known, and the agent's name.
    Waits { id: String, until: Option<u64>, agent: String },
    /// The wait is over: it goes on.
    Goes { id: String },
    /// Its budget is used up before the next run: the person is asked to add as much again or stop; the work waits.
    Budget { id: String, deal: Box<WorkerDeal> },
    /// «С планом» (stage 6 of docs/plans/work-systems.md): the plan is ready; the work waits for «да».
    Plan { id: String, plan: String },
    /// Its agent, by name, is not signed in: the work waits for the person's sign-in (docs/plans/agent-sessions.md,
    /// stage 2).
    Signin { id: String, agent: String },
    /// The agent's own plan, as its harness keeps it (Claude Code's `TodoWrite`, an ACP agent's plan): its entries
    /// whole (docs/plans/projects-board.md, §2).
    Planned { id: String, entries: Vec<super::plans::PlanEntry> },
    /// A run ended: its spending, a deal to close.
    Ran { id: String, n: u32, spent: Spent },
    /// The work ended.
    Ended { id: String, end: FolderEnd },
}

pub type PortListener = Arc<dyn Fn(PortEvent) + Send + Sync>;

/// The helper's works in folders, as the rest of the gateway sees them (docs/plans/router-and-works.md, 6–9). Behind it
/// stands the built-in helper's ability `works` (src/works, helpers/builtin.rs) — in the computer's build the same
/// program.
pub trait WorksPort: Send + Sync {
    /// A folder's name by its id; None — no such folder.
    fn folder_name(&self, folder: &str) -> Option<String>;
    /// The work folders, by id and name, in their order: a folder said by voice is found among them.
    fn folders(&self) -> Vec<(String, String)>;
    /// The agents there are, by id and name: Claude Code first, then the cards'. Whether one is ready is its run's to
    /// say.
    fn agents(&self) -> Vec<(String, String)>;
    /// The agents a person turned off, by id and name: `agents` leaves them out.
    fn turned_off(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// Begins a work: its id at the helper, or why not.
    fn start(&self, start: FolderStart) -> Result<String, String>;
    /// Words added while it runs: they wait for the run's end. False — nothing runs.
    fn add(&self, id: &str, text: &str) -> bool;
    /// Whether a work that ended can go on (its folder is there): its title.
    fn can_again(&self, id: &str) -> Result<String, String>;
    /// A work that ended goes on in its session: the words to the agent (to go on after a cut, `resume`).
    fn again(&self, id: &str, text: &str, resume: &str) -> Result<(), String>;
    /// What it is at now; None — nothing goes on.
    fn doing(&self, id: &str) -> Option<FolderDoing>;
    fn stop(&self, id: &str) -> bool;
    /// A work waiting on its budget's question: its budget grew, it asks the door again. False — it does not wait.
    fn nudge(&self, id: &str) -> bool;
    /// Opens the own sign-in of the agent a work waits for, in a terminal of the computer the work is at. False — it has
    /// none, or the terminal did not open.
    fn open_signin(&self, _id: &str) -> bool {
        false
    }
    fn told(&self, id: &str) -> Option<FolderTold>;
    /// A run's deal, once the router wrote it.
    fn dealt(&self, id: &str, n: u32, deal: i64);
    fn listen(&self, listener: PortListener);
    /// The cheaper set a work's agent goes on with after a limit (stage 5 of docs/plans/work-systems.md): its id, when
    /// that set gives the agent another model.
    fn cheaper(&self, _id: &str) -> Option<String> {
        None
    }
    /// The work goes on with that set, now: its model is the set's for its agent.
    fn switch_set(&self, _id: &str, _set: &str) -> Result<(), String> {
        Err("no sets here".into())
    }
    /// The work folder a work is in, by its id.
    fn folder_of(&self, _id: &str) -> Option<String> {
        None
    }
    /// The coding agent that does a work, by its id and name, as `agents` lists them.
    fn agent_of(&self, _id: &str) -> Option<(String, String)> {
        None
    }
    /// The files a work changed with their lines added and taken away, for the hub's card of a folder work
    /// (docs/plans/projects-board.md, §8). Blocking: it runs git. Empty when nothing is known.
    fn changed_counts(&self, _id: &str) -> Vec<(String, u32, u32)> {
        Vec::new()
    }
    /// Whether a work's folder has a remote to send its branch to (docs/plans/projects-board.md, §5).
    fn has_remote(&self, _id: &str) -> bool {
        false
    }
    /// The yes to the gate `publish`: the same session runs once more with the words, and this one run may push.
    fn again_pushing(&self, _id: &str, _text: &str) -> Result<(), String> {
        Err("sending a branch is not here".into())
    }
    /// The files a work changed, for a handoff's brief (docs/plans/course-and-lessons.md, section 3). `id` is a work's
    /// id at the helper (its copy's commits and changes), or a work folder's id (what is changed there now). Blocking:
    /// it runs git. Empty when nothing is known.
    fn changed_files(&self, _id: &str) -> Vec<String> {
        Vec::new()
    }
    /// The project cards' other names (step 2 of docs/plans/works-context.md), by the folder's id: «лендинг».
    fn other_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// A card found by itself and not yet confirmed: its first work asks «Работать в папке …?».
    fn is_found(&self, _folder: &str) -> bool {
        false
    }
    /// The answer to that question: `true` confirms the card, `false` hides it. False — no such card.
    fn confirm(&self, _folder: &str, _yes: bool) -> bool {
        false
    }
    /// The folders work systems' sessions run in, seen in two sessions or more: they may become found cards.
    fn seen_places(&self, _places: Vec<String>) {}
    /// Who does a folder's works by the setup of the computer it is on — a Турбо's (helpers/remote_works.rs):
    /// `duowave`, or a system's id there. None — the hub's own setup decides.
    fn system_of(&self, _folder: &str) -> Option<String> {
        None
    }
    /// A Турбо's folder as the hub routes it (talk/folder_route.rs); none — the hub's own.
    fn remote_of(&self, _folder: &str) -> Option<super::folder_route::RemoteOf> {
        None
    }
}

/// Where the runs' deals go (app.rs): closed into the router's journal by `work:folder:<id>` — the deal's id — and
/// who answers a work going on.
#[derive(Clone)]
pub struct FolderDeals {
    pub close: DealCloser,
    pub heard: ModelHeard,
    /// A work's own budget given: by the work's id and when it began. False — not kept.
    pub raise: BudgetGiver,
}

/// A work's own budget given (the router's `work_budgets`): the work, when it began, the budget.
pub type BudgetGiver = Arc<dyn Fn(&str, u64, &Budget) -> bool + Send + Sync>;

/// The router's door for a run of a work in a folder (app.rs): by the work's deal key `work:folder:<id>`, the ask with
/// its agent, model and folder's budget; the door adds what the work spent and its own budget.
pub type WorkerDoor = Arc<dyn Fn(&str, WorkerAsk) -> WorkerDeal + Send + Sync>;

/// A run's spending closed into a deal: its id, none when it was not written.
pub type DealCloser = Arc<dyn Fn(&Spent) -> Option<i64> + Send + Sync>;
/// Who answers a work going on: its deal key, the agent's way, the model.
pub type ModelHeard = Arc<dyn Fn(&str, &str, &str) + Send + Sync>;

/// Who gives `works` now (app.rs: the helper the helpers pick — this computer's built-in one): its port, none — no
/// helper does works in folders here.
pub type WorksGiver = Arc<dyn Fn() -> Option<Arc<dyn WorksPort>> + Send + Sync>;

/// How much of the agent's last message is read aloud for «подробнее»: the rest is in the panel.
const MORE_CHARS: usize = 700;

/// The key a work's deals go by.
pub fn deal_key(id: &str) -> String {
    format!("work:{FOLDER_EXECUTOR}:{id}")
}

pub struct FolderExecutor {
    layer: Weak<TalkLayer>,
    port: RwLock<Option<Arc<dyn WorksPort>>>,
    reporter: OnceLock<Reporter>,
    deals: OnceLock<FolderDeals>,
    /// What a work the layer created begins with, until it starts: by the work's id.
    staged: Mutex<HashMap<String, FolderStart>>,
    /// The budget that held when a work asked «добавить ещё или остановить?»: by the work's id at the helper.
    asked_budgets: Mutex<HashMap<String, Budget>>,
    /// Who gives `works` now; unset — the port attached (a test's).
    giver: OnceLock<WorksGiver>,
    /// The Турбо whose folders the hub serves (docs/plans/self-host.md, stage 2, 2.2): their works by `<work>@<entry>`.
    remote: OnceLock<Arc<dyn super::folder_route::RemotePorts>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl FolderExecutor {
    /// The executor joins the layer; the helper comes with `attach` (none on the station).
    pub fn new(layer: &Arc<TalkLayer>) -> Arc<FolderExecutor> {
        let executor = Arc::new(FolderExecutor {
            layer: Arc::downgrade(layer),
            port: RwLock::new(None),
            reporter: OnceLock::new(),
            deals: OnceLock::new(),
            staged: Mutex::new(HashMap::new()),
            asked_budgets: Mutex::new(HashMap::new()),
            giver: OnceLock::new(),
            remote: OnceLock::new(),
        });
        layer.add_executor(executor.clone());
        layer.set_folders(&executor);
        executor
    }

    /// The helper's works: from now on the executor begins works there and hears its messages.
    pub fn attach(self: &Arc<Self>, port: Arc<dyn WorksPort>) {
        let me = Arc::downgrade(self);
        port.listen(Arc::new(move |event| {
            if let Some(executor) = me.upgrade() {
                executor.heard(event);
            }
        }));
        *self.port.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(port);
    }

    pub fn attach_deals(&self, deals: FolderDeals) {
        let _ = self.deals.set(deals);
    }

    /// The Турбо's works (helpers/remote_works.rs): from now on their folders join the hub's own, and their events
    /// come here as the hub's own do.
    pub fn attach_remote(self: &Arc<Self>, remote: Arc<dyn super::folder_route::RemotePorts>) {
        let me = Arc::downgrade(self);
        remote.listen(Arc::new(move |event| {
            if let Some(executor) = me.upgrade() {
                executor.heard(event);
            }
        }));
        let _ = self.remote.set(remote);
    }

    /// The Турбо's works, when the hub leads any.
    pub fn remote(&self) -> Option<Arc<dyn super::folder_route::RemotePorts>> {
        self.remote.get().cloned()
    }

    /// The works going on, wherever they began: the helper's attached, and the Турбо's by their targets.
    pub fn port(&self) -> Option<Arc<dyn WorksPort>> {
        self.routed(self.own(), true)
    }

    fn own(&self) -> Option<Arc<dyn WorksPort>> {
        self.port.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The hub's own port with the Турбо's behind it; with no Турбо known, the hub's own as it is. `all` — the Турбо
    /// away now too: their works are followed still, their folders not offered.
    fn routed(&self, own: Option<Arc<dyn WorksPort>>, all: bool) -> Option<Arc<dyn WorksPort>> {
        let Some(remote) = self.remote.get() else { return own };
        let giving = remote.ports(false);
        let known = if all { remote.ports(true) } else { giving.clone() };
        if known.is_empty() {
            return own;
        }
        Some(Arc::new(super::folder_route::Routed { own, known, giving }))
    }

    /// Who gives `works`: asked before each new work.
    pub fn set_giver(&self, giver: WorksGiver) {
        let _ = self.giver.set(giver);
    }

    /// Where a new work begins: the helper that gives `works` now. The works going on are followed through the port
    /// attached, whoever gives the next.
    pub fn giving(&self) -> Option<Arc<dyn WorksPort>> {
        let own = match self.giver.get() {
            Some(giver) => giver(),
            None => self.own(),
        };
        self.routed(own, false)
    }

    fn report(&self, report: Report) {
        if let Some(reporter) = self.reporter.get() {
            reporter(FOLDER_EXECUTOR, report);
        }
    }

    pub(super) fn stage(&self, work: &str, start: FolderStart) {
        locked(&self.staged).insert(work.to_string(), start);
    }

    fn heard(&self, event: PortEvent) {
        let Some(layer) = self.layer.upgrade() else { return };
        match event {
            PortEvent::Taken { id } => self.report(Report::Read { target: id }),
            PortEvent::Model { id, provider, model } => {
                if let Some(deals) = self.deals.get() {
                    (deals.heard)(&deal_key(&id), &provider, &model);
                }
            }
            PortEvent::Waits { id, until, agent } => layer.folder_waits(&id, until, &agent),
            PortEvent::Goes { id } => layer.folder_goes(&id),
            PortEvent::Budget { id, deal } => {
                locked(&self.asked_budgets).insert(id.clone(), deal.budget.clone());
                layer.folder_budget_asks(&id, &deal);
            }
            PortEvent::Plan { id, plan } => layer.folder_plan_asks(&id, &plan),
            PortEvent::Signin { id, agent } => layer.folder_signin_asks(&id, &agent),
            PortEvent::Planned { id, entries } => {
                if let Some(work) = layer.works.of_target(FOLDER_EXECUTOR, &id) {
                    layer.plan_set(&work.id, entries, None, super::plans::PlanFrom::Native);
                }
            }
            PortEvent::Ran { id, n, spent } => {
                let usage = crate::dialog::llm::LlmUsage {
                    input: spent.tokens.input,
                    output: spent.tokens.output,
                    cache_read: Some(spent.tokens.cache_read),
                    cache_write: Some(spent.tokens.cache_write),
                    charged: None,
                };
                layer.spent(FOLDER_EXECUTOR, &id, &usage);
                let deal = self.deals.get().and_then(|deals| (deals.close)(&spent));
                if let (Some(deal), Some(port)) = (deal, self.port()) {
                    port.dealt(&id, n, deal);
                }
            }
            PortEvent::Ended { id, end } => {
                locked(&self.asked_budgets).remove(&id);
                let state = match end {
                    FolderEnd::Ready => WorkState::Ready,
                    FolderEnd::Unfinished => WorkState::Unfinished,
                    FolderEnd::Failed => WorkState::Failed,
                    FolderEnd::Stopped => WorkState::Stopped,
                };
                self.report(Report::Ended { target: id, state, line: None, title: None });
            }
        }
    }

    /// «Добавить» to a work's budget question: its own budget is the one that held, as much again on top; the work
    /// asks the door again. The budget added, or None — nothing asked, or not kept.
    pub(super) fn raise(&self, work: &Work) -> Option<Budget> {
        let target = work.target.as_deref()?;
        let held = locked(&self.asked_budgets).get(target).cloned()?;
        let raised = held.raised(&held);
        let given = self.deals.get().is_some_and(|deals| (deals.raise)(&work.id, work.started_at, &raised));
        if !given {
            return None;
        }
        locked(&self.asked_budgets).remove(target);
        if let Some(port) = self.port() {
            port.nudge(target);
        }
        Some(held)
    }

    fn words(&self, work: &Work) -> &'static FolderWords {
        let lang = self.layer.upgrade().map(|layer| layer.lang_of_work(work)).unwrap_or("ru");
        &pack::of(lang).work.folder
    }
}

/// A work's line of how it goes, in the pack's words: «правит form.ts», «ждёт лимита до 18:00».
pub fn doing_line(words: &FolderWords, doing: &FolderDoing) -> String {
    let what = |text: &str, what: &str| fill(text, &[("what", &short_what(what))]);
    match doing {
        FolderDoing::Begins => words.begins.to_string(),
        FolderDoing::Prepares => words.prepares.to_string(),
        FolderDoing::Reads(file) => what(words.reads, file),
        FolderDoing::Edits(file) => what(words.edits, file),
        FolderDoing::Runs(command) => ran(words, command),
        FolderDoing::Searches(pattern) => what(words.searches, pattern),
        FolderDoing::Fetches(address) => fill(words.fetches, &[("what", &site_of(address))]),
        FolderDoing::Thinks => words.thinks.to_string(),
        FolderDoing::Writes => words.writes.to_string(),
        FolderDoing::Checks(command) => fill(words.checks, &[("what", &command_said(command))]),
        FolderDoing::Hands => words.hands.to_string(),
        FolderDoing::Waits(Some(until)) => fill(words.waits_until, &[("until", &clock(*until))]),
        FolderDoing::Waits(None) => words.waits.to_string(),
        FolderDoing::WaitsBudget => words.waits_budget.to_string(),
        FolderDoing::WaitsPlan => words.waits_plan.to_string(),
        FolderDoing::WaitsSignin => words.waits_signin.to_string(),
    }
}

/// A command as a line of how it goes says it — read aloud, so in words, never the command itself or a path (the live
/// check of 05.12: «запускает cd "<folder>/a…"»): tests, a build, dependencies, git; else the program's name.
fn ran(words: &FolderWords, command: &str) -> String {
    let said = command_said(command);
    let mut parts = said.split(' ');
    let (program, sub) = (parts.next().unwrap_or_default(), parts.next());
    let tests = ["pytest", "jest", "vitest", "mocha", "rspec", "phpunit"];
    if tests.contains(&program) || matches!(sub, Some("test" | "tests" | "nextest")) {
        return words.runs_tests.to_string();
    }
    if matches!(program, "make" | "tsc" | "webpack" | "gradle" | "mvn" | "xcodebuild") || sub == Some("build") {
        return words.runs_build.to_string();
    }
    if matches!(sub, Some("install" | "i" | "add" | "ci" | "sync")) || matches!(program, "pip" | "pip3" | "brew") {
        return words.runs_install.to_string();
    }
    if program == "git" {
        return words.runs_git.to_string();
    }
    if program.is_empty() {
        return words.thinks.to_string();
    }
    fill(words.runs, &[("what", program)])
}

/// A command's program and its first word, as people say it: «npm test», «cargo build». The steps before it that only
/// set things up — `cd <folder> &&`, `VAR=value`, `sudo`, `npx` — and every path, flag or quoted text are left out.
fn command_said(command: &str) -> String {
    let steps: Vec<&str> = command.split("&&").flat_map(|step| step.split(';')).map(str::trim).collect();
    let step = steps
        .iter()
        .rev()
        .find(|step| {
            let first = step.split_whitespace().next().unwrap_or_default();
            !step.is_empty() && !matches!(first, "cd" | "export" | "source" | ".")
        })
        .or(steps.first())
        .copied()
        .unwrap_or_default();
    // Only the first command of a pipe is what is done.
    let step = step.split('|').next().unwrap_or_default();
    let mut words = step
        .split_whitespace()
        .map(|word| word.trim_matches(|c| c == '"' || c == '\''))
        .skip_while(|word| word.contains('=') || matches!(*word, "sudo" | "npx" | "env" | "time" | "exec"));
    let Some(program) = words.next() else { return String::new() };
    let program = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let plain = |word: &&str| {
        !word.is_empty()
            && !word.starts_with('-')
            && word.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == ':')
    };
    // `npm run test`, `pnpm --filter panel test`: the word that says what, past `run`, the flags and their values.
    let mut sub = None;
    let mut value = false;
    for word in words {
        if word.starts_with('-') {
            value = !word.contains('=') && word.starts_with("--");
            continue;
        }
        if std::mem::take(&mut value) || !plain(&word) || matches!(word, "run" | "exec") {
            continue;
        }
        sub = Some(word);
        break;
    }
    match sub {
        Some(sub) => format!("{program} {sub}"),
        None => program.to_string(),
    }
}

/// An address as a line of how it goes says it: its site, never its path or query.
fn site_of(address: &str) -> String {
    let rest = address.split_once("://").map(|(_, rest)| rest).unwrap_or(address);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    short_what(host.trim_start_matches("www."))
}

/// A file by its name, a command by its first words: what a line of how it goes can say.
fn short_what(what: &str) -> String {
    let what = what.trim();
    let name = if what.contains('/') && !what.contains(' ') { what.rsplit('/').next().unwrap_or(what) } else { what };
    let words: Vec<&str> = name.split_whitespace().take(4).collect();
    let mut text = words.join(" ");
    if text.chars().count() > 48 {
        text = text.chars().take(47).collect::<String>() + "…";
    }
    text
}

/// A time of the day on the home's clock: «18:00».
pub fn clock(ms: u64) -> String {
    super::chat::at_home(ms).map(|at| at.format("%H:%M").to_string()).unwrap_or_default()
}

/// Dollars as people read them: «$1.20», «$0.04».
pub fn dollars(usd_micro: u64) -> String {
    let usd = usd_micro as f64 / 1_000_000.0;
    if usd > 0.0 && usd < 0.01 {
        return "<$0.01".into();
    }
    format!("${usd:.2}")
}

/// An amount of a budget's measure as people read it: «$5.00», «200000 токенов».
pub fn amount(words: &FolderWords, measure: Measure, value: f64) -> String {
    match measure {
        Measure::Usd => dollars((value.max(0.0) * 1_000_000.0).round() as u64),
        Measure::Tokens => fill(words.tokens, &[("n", &format!("{}", value.max(0.0).round() as u64))]),
    }
}

/// What a work spent, in a budget's measure.
fn spent_amount(words: &FolderWords, budget: &Budget, spent: &Spending) -> String {
    amount(words, budget.measure, budget.used(spent))
}

/// The result's words: the branch, the checks, the dollars.
pub fn summary_of(words: &FolderWords, told: &FolderTold) -> String {
    let mut parts = Vec::new();
    if told.changed {
        parts.push(fill(words.branch, &[("branch", &told.branch)]));
    } else {
        parts.push(words.no_changes.to_string());
    }
    if told.checks_skipped {
        parts.push(words.checks_skipped.to_string());
    } else if let Some(failed) = told.checks.iter().find(|check| !check.ok) {
        parts.push(fill(words.checks_failed, &[("command", &failed.command)]));
    } else if !told.checks.is_empty() {
        parts.push(words.checks_passed.to_string());
    }
    // «С проверкой» (stage 6): what the review came to.
    match told.review.as_deref() {
        Some("clean") => parts.push(words.review_clean.to_string()),
        Some(fixed) => {
            if let Some(n) = fixed.strip_prefix("fixed:") {
                parts.push(fill(words.review_fixed, &[("n", n)]));
            }
        }
        None => {}
    }
    match (told.usd_micro, told.billing.as_deref()) {
        (Some(usd), Some("plan")) => parts.push(fill(words.usd_plan, &[("usd", &dollars(usd))])),
        (Some(usd), _) => parts.push(fill(words.usd, &[("usd", &dollars(usd))])),
        (None, _) => parts.push(words.price_unknown.to_string()),
    }
    if told.changed && !told.fetched {
        if let Some(error) = &told.error {
            parts.push(fill(words.not_fetched, &[("why", error)]));
        }
    }
    let mut line = parts.join(", ");
    if let Some(first) = line.chars().next() {
        line = first.to_uppercase().chain(line.chars().skip(1)).collect();
    }
    format!("{line}.")
}

/// The whole of what a run answered, in words: a system's answer as it came. A work in a folder keeps the helper's record
/// there ([`FolderTold`]): its words are the agent's last message.
pub fn answer_of(work: &Work) -> Option<String> {
    let data = work.result.as_ref()?.data.as_deref()?;
    let words = match work.executor == FOLDER_EXECUTOR {
        true => last_of(&serde_json::from_str(data).ok()?)?,
        false => data.to_string(),
    };
    Some(words.trim().to_string()).filter(|words| !words.is_empty())
}

/// The agent's last message as the person hears it. DuoWave commits the change on the work's branch after the agent,
/// and the «готово» line names the branch: what the agent said of commits — «Изменение не закоммичено» — is not said
/// again (the live check of 05.12).
fn last_of(told: &FolderTold) -> Option<String> {
    let last = told.last.as_deref()?;
    if !told.changed {
        return Some(last.to_string());
    }
    let words = pack::words_of_all(|pack| pack.work.folder.commits);
    let commits = |text: &str| {
        let text = text.to_lowercase();
        words.iter().any(|word| text.contains(word))
    };
    let lines: Vec<String> = last
        .lines()
        .filter_map(|line| {
            if !commits(line) {
                return Some(line.to_string());
            }
            let kept: Vec<&str> = line.split_inclusive(['.', '!']).filter(|sentence| !commits(sentence)).collect();
            let kept = kept.concat().trim().to_string();
            (!kept.is_empty()).then_some(kept)
        })
        .collect();
    let kept = lines.join("\n").trim().to_string();
    (!kept.is_empty()).then_some(kept)
}

/// A work that left the folder as it was says why in the agent's own first words (31.12: a page was asked for, the folder
/// had no site, and the talk said «готово, изменений нет» with a tick). None: something changed, or it wrote nothing.
fn unchanged_says(told: &FolderTold) -> Option<String> {
    let last = told.last.as_deref().filter(|_| !told.changed)?;
    super::task_work::split_summary(&spoken(last)).0
}

/// Why it ended so, in words.
pub fn why_of(words: &FolderWords, told: &FolderTold) -> String {
    let agent = told.agent.as_str();
    let why = told.error.as_deref().unwrap_or_default();
    match told.why {
        Some(FolderWhy::Auth) => fill(words.why_auth, &[("agent", agent)]),
        Some(FolderWhy::Billing) => words.why_billing.to_string(),
        Some(FolderWhy::Budget) => words.why_budget.to_string(),
        Some(FolderWhy::Closed) => fill(words.why_closed, &[("agent", agent)]),
        Some(FolderWhy::Turns) => words.why_turns.to_string(),
        Some(FolderWhy::Refused) => words.why_refused.to_string(),
        Some(FolderWhy::Limit) => fill(words.why_limit, &[("agent", agent)]),
        Some(FolderWhy::NoAgent) => fill(words.why_agent, &[("why", why)]),
        Some(FolderWhy::Folder) => words.why_folder.to_string(),
        Some(FolderWhy::Git) => fill(words.why_git, &[("why", why)]),
        Some(FolderWhy::Review) => fill(words.why_review, &[("why", why)]),
        Some(FolderWhy::Failed) | None => words.why_failed.to_string(),
    }
}

/// A set said in a phrase (stage 5): its id, and the task without its words. None — no set said.
pub(super) fn set_said(pack: &super::pack::Pack, task: &str) -> (Option<String>, String) {
    let words = &pack.work.folder;
    let found = [(crate::router::sets::ECONOMY, words.set_economy), (crate::router::sets::QUALITY, words.set_quality)];
    for (id, patterns) in found {
        for pattern in patterns {
            let Ok(rule) = regex::Regex::new(&format!("(?i){pattern}")) else { continue };
            if !rule.is_match(task) {
                continue;
            }
            let left = rule.replace_all(task, " ");
            let left = left.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
            let left = left.trim_matches(|c: char| c == ',' || c.is_whitespace()).to_string();
            return (Some(id.to_string()), if left.is_empty() { task.to_string() } else { left });
        }
    }
    (None, task.to_string())
}

/// A way said in a phrase (stage 6): «с проверкой» — `review`, «сначала план» — `plan`; the task without its words.
pub(super) fn way_said(pack: &super::pack::Pack, task: &str) -> (Option<String>, String) {
    let words = &pack.work.folder;
    for (id, patterns) in [("plan", words.way_plan), ("review", words.way_review)] {
        for pattern in patterns {
            let Ok(rule) = regex::Regex::new(&format!("(?i){pattern}")) else { continue };
            if !rule.is_match(task) {
                continue;
            }
            let left = rule.replace_all(task, " ");
            let left = left.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
            let left = left.trim_matches(|c: char| c == ',' || c.is_whitespace()).to_string();
            return (Some(id.to_string()), if left.is_empty() { task.to_string() } else { left });
        }
    }
    (None, task.to_string())
}

/// The answers of a question in a row: «Подождать, остановить или передать bb».
pub(super) fn choices(words: &FolderWords, all: Vec<String>) -> String {
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}{}{last}", rest.join(", "), words.choice_or),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// A set's title as said: the bundled ones in the language's words, one's own by its id.
fn set_title<'a>(words: &'a FolderWords, set: &'a str) -> &'a str {
    match set {
        crate::router::sets::ECONOMY => words.set_titles[0],
        crate::router::sets::USUAL => words.set_titles[1],
        crate::router::sets::QUALITY => words.set_titles[2],
        own => own,
    }
}

/// The longest a title made from a task's words is, in characters, before its «…».
pub const TITLE_MAX: usize = 60;

/// A work's title from its task, when nobody named it: the words of its first paragraph whole — every sentence of
/// it, the last stop dropped («Сделай гиджет. Цитата дня.» kept its subject only after the first stop, the hand check
/// of 11.12, V3) —, and a long one cut between words with «…», never inside one. A name the face or the maker gives
/// goes before it (`work_start`'s `title`, an agent's card); this is the fallback.
pub fn title_of(task: &str) -> String {
    // Its first paragraph: what goes after a blank line is a note beside the task (the files attached, the
    // Workshop's note), not its words.
    let paragraph = task.trim().split("\n\n").next().unwrap_or_default();
    let words = without_marks(&paragraph.split_whitespace().collect::<Vec<_>>().join(" "));
    let whole = words.trim().trim_end_matches(['.', '!', '?', '…', ',', ';', ':']).trim_end();
    let title = cut_between_words(whole, TITLE_MAX);
    let mut chars = title.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => pack::of(crate::locale::of_phrase(None, None, task).as_str()).work.folder.untitled.into(),
    }
}

/// Words at most `max` characters long, «…» counted: whole, or cut at the last space that fits, its trailing marks
/// dropped, with «…». A first word longer than all of it is cut where it ends — there is no space to cut at.
pub fn cut_between_words(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let room = max.saturating_sub(1).max(1);
    let head: String = text.chars().take(room).collect();
    // The next character after the head ends a word when it is a space: the head is whole words.
    let ends_word = text.chars().nth(room).is_some_and(char::is_whitespace);
    let kept = match (ends_word, head.rfind(char::is_whitespace)) {
        (true, _) => head.as_str(),
        (false, Some(space)) => &head[..space],
        (false, None) => head.as_str(),
    };
    // A mark left hanging at the cut (a comma, a dash, an opening quote) goes; a closing one stays with its word.
    let kept = kept.trim_end_matches(|c: char| !c.is_alphanumeric() && !matches!(c, ')' | ']' | '»' | '"' | '\''));
    format!("{}…", kept.trim_end())
}

/// Whether a work's title is only its task's own words — made by `title_of` from its brief or from the phrase it came
/// from —, not a name the face, the maker or an agent's card gave it.
pub fn titled_by_words(work: &Work) -> bool {
    let title = work.title.trim();
    title == title_of(&work.brief) || work.said.as_deref().is_some_and(|said| title == title_of(said))
}

/// A task's words without the marks an agent leaves for itself: «(задача DuoWave dw-18c3…)», «[dw-18c3]» (the hand
/// check of 05.12: an agent's timer task «Проверь курс биткоина (задача DuoWave …» stood in «Какую» and the journal).
pub fn without_marks(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') { ')' } else { ']' };
        let end = rest[open..].find(close).map_or(rest.len(), |at| open + at + 1);
        let inside = &rest[open..end];
        kept.push_str(&rest[..open]);
        if !(inside.contains("dw-") || inside.contains("DuoWave")) {
            kept.push_str(inside);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words as a phrase compares them: lower case, «ё» as «е», letters and digits only.
fn plain(text: &str) -> String {
    let text = text.to_lowercase().replace('ё', "е");
    let words: Vec<String> = text
        .split(|c: char| !crate::locale::word_char(c))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();
    words.join(" ")
}

/// A name said is the name there: the same words, one inside the other, or alike by their stems («в сайте» —
/// «Сайт»).
fn names_the(said: &str, id: &str, name: &str) -> bool {
    let (said, name_plain) = (plain(said), plain(name));
    if said.is_empty() {
        return false;
    }
    if said == name_plain || said == plain(id) {
        return true;
    }
    let padded = |text: &str| format!(" {text} ");
    if !name_plain.is_empty()
        && (padded(&said).contains(&padded(&name_plain)) || padded(&name_plain).contains(&padded(&said)))
    {
        return true;
    }
    let (wanted, there) = (super::work_tools::stems(&said), super::work_tools::stems(&name_plain));
    !wanted.is_empty() && !there.is_empty() && super::work_tools::alike(&there, &wanted)
}

/// Names as a list said aloud: «„Сайт“, „Бот“ или „Блог“».
fn listed(names: &[String], pack: &pack::Pack) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("«{name}»")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}{}{last}", rest.join(", "), pack.work.say.or),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The folder a phrase means: by its name; no name — the only one there is, else «в какой папке?».
fn find_folder(
    folders: &[(String, String)],
    others: &[(String, String)],
    said: Option<&str>,
    pack: &pack::Pack,
) -> Result<String, Refusal> {
    let words = &pack.work.folder;
    if folders.is_empty() {
        return Err(Refusal::Said(words.no_folders.to_string()));
    }
    let names: Vec<String> = folders.iter().map(|(_, name)| name.clone()).collect();
    let said = said.map(str::trim).filter(|said| !said.is_empty());
    let Some(said) = said else {
        return match folders {
            [(id, _)] => Ok(id.clone()),
            _ => Err(Refusal::Said(fill(words.which_folder, &[("folders", &listed(&names, pack))]))),
        };
    };
    let mut found: Vec<&(String, String)> = Vec::new();
    for named in folders.iter().chain(others).filter(|(id, name)| names_the(said, id, name)) {
        // A card named by its name and by another name is one folder.
        if !found.iter().any(|(id, _)| id == &named.0) {
            found.push(named);
        }
    }
    match found.as_slice() {
        [(id, _)] => Ok(id.clone()),
        // Two alike: the one named exactly, else the question.
        [_, ..] => found
            .iter()
            .find(|(id, name)| plain(name) == plain(said) || plain(id) == plain(said))
            .map(|(id, _)| id.clone())
            .ok_or_else(|| {
                let alike: Vec<String> = found.iter().map(|(_, name)| name.clone()).collect();
                Refusal::Said(fill(words.which_folder, &[("folders", &listed(&alike, pack))]))
            }),
        [] => Err(Refusal::Said(fill(words.no_folder, &[("name", said), ("folders", &listed(&names, pack))]))),
    }
}

impl TalkLayer {
    /// A work folder's own name by a name said («сайт» → «Сайт»): the folder a task given to an agent names
    /// (docs/plans/agent-first-decisions.md, stage 2). None when no folder here is that one.
    pub(super) fn folder_named(&self, said: &str) -> Option<String> {
        let port = self.folders()?.giving()?;
        let pack = pack::of(crate::locale::FALLBACK);
        let id = find_folder(&port.folders(), &port.other_names(), Some(said), pack).ok()?;
        port.folder_name(&id)
    }
}

/// The agent a phrase asks for, by its name («клод», «дроид» — a word of it is enough).
fn find_agent(agents: &[(String, String)], said: &str, pack: &pack::Pack) -> Result<String, Refusal> {
    let wanted = plain(said);
    let found = agents.iter().find(|(id, title)| {
        let (id, title) = (plain(id), plain(title));
        wanted == id
            || wanted == title
            || title.split(' ').any(|word| word.len() > 2 && wanted.split(' ').any(|said| said == word))
    });
    match found {
        Some((id, _)) => Ok(id.clone()),
        None => {
            let names: Vec<String> = agents.iter().map(|(_, title)| title.clone()).collect();
            Err(Refusal::Said(fill(pack.work.folder.no_agent, &[("name", said), ("agents", &listed(&names, pack))])))
        }
    }
}

/// An agent's message as it reads aloud: no marks of formatting, no code, the first `MORE_CHARS` at a sentence's end.
fn spoken(text: &str) -> String {
    let mut lines = Vec::new();
    let mut code = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            code = !code;
            continue;
        }
        if code || trimmed.is_empty() {
            continue;
        }
        let line = trimmed.trim_start_matches(['#', '-', '*', '>', ' ']).trim();
        let line: String = line.chars().filter(|c| !matches!(c, '*' | '`' | '_' | '#')).collect();
        if !line.is_empty() {
            lines.push(line);
        }
    }
    // A heading or a list's line without its own end is a sentence of its own aloud.
    let sentences: Vec<String> = lines
        .into_iter()
        .map(|line| if line.ends_with(['.', '!', '?', ':', ';', '…']) { line } else { format!("{line}.") })
        .collect();
    let text = sentences.join(" ");
    if text.chars().count() <= MORE_CHARS {
        return text;
    }
    let cut: String = text.chars().take(MORE_CHARS).collect();
    match cut.rfind(['.', '!', '?']) {
        Some(end) if end > MORE_CHARS / 3 => cut[..=end].to_string(),
        _ => format!("{}…", cut.trim_end()),
    }
}

impl Executor for FolderExecutor {
    fn name(&self) -> &'static str {
        FOLDER_EXECUTOR
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reporter.set(reports);
    }

    fn start(&self, work: &Work) -> Result<Started, String> {
        let words = self.words(work);
        let port = self.port().ok_or_else(|| words.no_computer.to_string())?;
        if let (true, Some(target)) = (work.again, work.target.as_deref()) {
            port.again(target, &work.brief_to_begin(), words.resume_prompt)?;
            return Ok(Started { target: target.to_string(), title: work.title.clone(), note: None });
        }
        let mut start =
            locked(&self.staged).remove(&work.id).ok_or_else(|| "nothing to begin: the work was lost".to_string())?;
        start.task = work.to_begin(&start.task);
        let target = port.start(start)?;
        Ok(Started { target, title: work.title.clone(), note: None })
    }

    fn add(&self, work: &Work, text: &str) -> bool {
        let (Some(target), Some(port)) = (work.target.as_deref(), self.port()) else { return false };
        port.add(target, text)
    }

    fn thing(&self, _name: &str) -> Option<Started> {
        None
    }

    /// A work a stop cut goes on in the agent's session (`--resume`) while its folder is there.
    fn resumes(&self, work: &Work) -> bool {
        let (Some(target), Some(port)) = (work.target.as_deref(), self.port()) else { return false };
        port.can_again(target).is_ok()
    }

    /// Our runner's work pauses while its folder is there: the run is cut, the copy and the session kept.
    fn pausable(&self, work: &Work) -> bool {
        self.resumes(work)
    }

    fn pause(&self, work: &Work) -> bool {
        self.pausable(work) && self.stop(work)
    }

    /// A paused work goes on in its session (`--resume`), as the same work.
    fn go_on(&self, work: &Work) -> Result<(), String> {
        self.go_on_saying(work, self.words(work).resume_prompt)
    }

    fn go_on_saying(&self, work: &Work, text: &str) -> Result<(), String> {
        let words = self.words(work);
        let target = work.target.as_deref().ok_or_else(|| words.no_again.to_string())?;
        let port = self.port().ok_or_else(|| words.no_computer.to_string())?;
        port.again(target, text, words.resume_prompt)
    }

    /// A work that ended goes on in its session: a new record of the same work.
    fn open<'a>(&'a self, target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        let port = self.port();
        let lang = self
            .layer
            .upgrade()
            .and_then(|layer| layer.works.of_target(FOLDER_EXECUTOR, target).map(|work| layer.lang_of_work(&work)))
            .unwrap_or("ru");
        async move {
            let words = &pack::of(lang).work.folder;
            let port = port.ok_or_else(|| Closed::Failed(words.no_computer.to_string()))?;
            let title = port.can_again(target).map_err(|_| Closed::Failed(words.no_again.to_string()))?;
            Ok(Started { target: target.to_string(), title, note: None })
        }
        .boxed()
    }

    fn status(&self, _work: &Work) -> Option<Doing> {
        Some(Doing::Thinking)
    }

    /// Going — what it is at, from its journal; ended — the result's words.
    fn details(&self, work: &Work) -> Option<String> {
        let target = work.target.as_deref()?;
        let port = self.port()?;
        let words = self.words(work);
        if work.going() {
            return port.doing(target).map(|doing| doing_line(words, &doing));
        }
        let told = port.told(target)?;
        Some(last_of(&told).unwrap_or_else(|| summary_of(words, &told)))
    }

    fn does(&self, work: &Work) -> Option<crate::door::Doing> {
        super::doing::of_folder(&self.port()?.doing(work.target.as_deref()?)?)
    }

    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        async { Facts::default() }.boxed()
    }

    fn put<'a>(&'a self, _work: &'a Work, _end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        async { Ok(Put::Shown { open: false }) }.boxed()
    }

    fn stop(&self, work: &Work) -> bool {
        let (Some(target), Some(port)) = (work.target.as_deref(), self.port()) else { return false };
        port.stop(target)
    }

    /// The result for «Готово» and the page: the branch, the checks and the dollars; «подробнее» — the agent's last
    /// message; the data — all of it for the panel.
    fn told(&self, work: &Work) -> Option<Told> {
        let target = work.target.as_deref()?;
        let told = self.port()?.told(target)?;
        let words = self.words(work);
        let error = match work.state {
            WorkState::Failed | WorkState::Unfinished => Some(why_of(words, &told)),
            _ => None,
        };
        let facts = summary_of(words, &told);
        let summary = match unchanged_says(&told) {
            Some(says) => format!("{says} {facts}"),
            None => facts,
        };
        Some(Told {
            summary: Some(summary),
            more: last_of(&told),
            data: serde_json::to_string(&told).ok(),
            error,
            how_far: None,
        })
    }
}

/// A task to begin: its words, and the name it got from whoever gives it (31.12: a work an agent began was called by the
/// first words of its task, «Поправь заголовок в файле README этого проекта. Посмотри…»). Words alone name themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedTask<'a> {
    pub words: &'a str,
    pub title: Option<&'a str>,
}

impl NamedTask<'_> {
    /// The work's title: the name given, else the task's own words.
    pub(super) fn name(&self) -> String {
        title_of(self.title.map(str::trim).filter(|title| !title.is_empty()).unwrap_or(self.words))
    }
}

impl<'a> From<&'a str> for NamedTask<'a> {
    fn from(words: &'a str) -> Self {
        Self { words, title: None }
    }
}

impl<'a> From<&'a String> for NamedTask<'a> {
    fn from(words: &'a String) -> Self {
        Self::from(words.as_str())
    }
}

/// A work to begin in a folder, as the panel asks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderAsk {
    pub folder: String,
    pub task: String,
    /// The name it got; none: the task's own words (`title_of`).
    pub title: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    /// The set chosen for this work: said in the phrase, or the panel's switch.
    pub set: Option<String>,
    /// How our system does it: `review`, `plan`; none — at once.
    pub way: Option<String>,
}

impl TalkLayer {
    /// «Новая работа» in a folder (stage 3, from the panel): a work of the kind `folder`, at once or in the queue — one
    /// work in folders at a time. The words said, and the work.
    pub fn start_folder(&self, origin: Origin, ask: FolderAsk) -> Result<(String, Work), Refusal> {
        self.start_folder_with(origin, ask, None)
    }

    /// The same, for a work that continues another one handed over (`carry`, docs/plans/course-and-lessons.md, section
    /// 3): it takes that work's course and `from_work`, and the agent gets the brief. Without one, the folder's
    /// lessons go before the task (section 4). The record keeps the task as the person gave it.
    pub(super) fn start_folder_with(
        &self,
        origin: Origin,
        ask: FolderAsk,
        carry: Option<&super::handoff::Carry>,
    ) -> Result<(String, Work), Refusal> {
        let lang = self.lang_of_origin(&origin);
        let words = &pack::of(lang).work.folder;
        let executor = self.folders().ok_or_else(|| Refusal::Said(words.no_computer.to_string()))?;
        let port = executor.giving().ok_or_else(|| Refusal::Said(words.no_computer.to_string()))?;
        let task = ask.task.trim();
        if task.is_empty() {
            return Err(Refusal::NoText);
        }
        let folder_name = port.folder_name(&ask.folder).ok_or_else(|| Refusal::Failed(words.why_folder.to_string()))?;
        let title = NamedTask { words: task, title: ask.title.as_deref() }.name();
        // A phrase heard by ear: the agent is told its words may be misheard (the hand check of 11.12, V2); a work
        // handed over goes on with its carried text.
        let heard = carry.is_none().then(|| self.heard_from(&origin)).flatten();
        // A work handed over is no new wish: the day's limit of new works by voice does not count it.
        let wait = self.works.may_start_kind(FOLDER, &origin, carry.is_some(), now_ms());
        if wait == Err(super::works::Refused::Enough) {
            return Err(Refusal::Enough);
        }
        let work = self.works.create(NewWork {
            kind: FOLDER,
            face: None,
            executor: FOLDER_EXECUTOR.into(),
            target: None,
            title: title.clone(),
            brief: task.to_string(),
            origin,
            again: false,
        });
        let work = match carry {
            Some(carry) => {
                self.works.link(&work.id, carry.course.clone(), Some(carry.from.clone()), true).unwrap_or(work)
            }
            None => work,
        };
        let whole = match carry {
            Some(carry) => carry.text(self, &work, &ask.folder),
            None => self.with_lessons(&work, &ask.folder, task),
        };
        let whole = Self::with_heard(whole, heard.as_deref());
        executor.stage(
            &work.id,
            FolderStart {
                folder: ask.folder,
                task: whole,
                title: title.clone(),
                agent: ask.agent,
                model: ask.model,
                resume: words.resume_prompt.to_string(),
                set: ask.set,
                way: ask.way,
            },
        );
        if let Err(refused) = wait {
            // Another work in folders goes on — or, by voice, a new work began on this device a minute ago.
            let wait = match refused {
                super::works::Refused::TooSoon(wait) => Some(wait),
                _ => None,
            };
            self.enqueue(&work, wait);
            let work = self.works.get(&work.id).unwrap_or(work);
            return Ok((self.said_waiting(&work, wait, lang), work));
        }
        let work = self.launch(work)?;
        let said = fill(words.started, &[("title", &work.title), ("folder", &folder_name)]);
        Ok((said, work))
    }

    /// A work in a folder begun by a phrase (stage 5): `work_start` with a folder, the reader's or the rules'. The
    /// folder and the agent are found by the names said; no folder said — the only one, or «в какой папке?». Only the
    /// home's admin begins one, and only while a helper gives `works`. Then as from the panel: at once or in the queue,
    /// the day's new works by voice counted with the things'.
    pub fn start_folder_said(
        &self,
        origin: Origin,
        task: &str,
        folder: Option<&str>,
        agent: Option<&str>,
    ) -> Result<String, Refusal> {
        self.start_folder_by(origin, task, folder, agent, None)
    }

    /// `start_folder_said`, asked by an agent: `asker` is its own system (`agent-<key id>`). A work it would give
    /// itself only loops: named, it is refused; as the home's agent, the task takes the folder's way.
    pub fn start_folder_by<'a>(
        &self,
        origin: Origin,
        task: impl Into<NamedTask<'a>>,
        folder: Option<&str>,
        agent: Option<&str>,
        asker: Option<&str>,
    ) -> Result<String, Refusal> {
        let NamedTask { words: task, title } = task.into();
        let itself = |system: &str| asker == Some(system);
        let pack = pack::of(self.lang_of_origin(&origin));
        let words = &pack.work.folder;
        let task = task.trim();
        if task.is_empty() {
            return Err(Refusal::NoBrief);
        }
        // A program turned off in «Программы с ИИ», named for this work: said so, and no other takes it in silence.
        let off = self.systems().and_then(|systems| match agent.filter(|agent| !agent.trim().is_empty()) {
            Some(agent) => systems.off_named(agent),
            None => systems.off_asked(task).map(|asked| asked.off),
        });
        if let Some(off) = off {
            return Err(self.off_told(&origin, &off));
        }
        // An agent of its own (docs/plans/own-agent/first-version.md): a task with no folder goes to it, on a hub with
        // folders or without — «попроси Гермеса сравнить три ноутбука».
        if folder.is_none() {
            if let Some((system, task)) = self.anywhere_said(&origin.device, task, agent) {
                // An agent naming itself, or heard last: a work it gives itself would only loop.
                if itself(&system) {
                    return Err(Refusal::Failed("a work for yourself is your own task: do it".into()));
                }
                return self.start_anywhere(origin, &system, NamedTask { words: &task, title });
            }
            // No folder and no agent named (docs/plans/agent-first.md, §4): the home's agent takes it, the first ready
            // one of «Кто берёт задачи». One with no computer (the simple agent) cannot open a folder: with folders
            // here the task goes the folder's way, to an agent that works in it.
            if agent.is_none_or(|agent| agent.trim().is_empty()) {
                if let Some(home) = self.systems().and_then(|executor| executor.home_agent().agent) {
                    let folders_here = self
                        .folders()
                        .and_then(|executor| executor.giving())
                        .is_some_and(|port| !port.folders().is_empty());
                    if (home.computer || !folders_here) && !itself(&home.id) {
                        return self.start_anywhere(origin, &home.id, NamedTask { words: task, title });
                    }
                }
            }
        }
        let Some(port) = self.folders().and_then(|executor| executor.giving()) else {
            // A station as the hub (stage 9): the folders are a Турбо's, its works led by its own systems over the
            // home link.
            return self.start_on_turbo(origin, NamedTask { words: task, title }, folder, agent);
        };
        if let Some(refused) = self.agent_refused(&origin, AgentReach::Folder, words.only_admin) {
            return Err(Refusal::Said(refused));
        }
        let folder = find_folder(&port.folders(), &port.other_names(), folder, pack)?;
        // A card found by itself (step 2 of docs/plans/works-context.md): its first work asks once.
        if port.is_found(&folder) {
            let name = port.folder_name(&folder).unwrap_or_else(|| folder.clone());
            let question = fill(words.ask_found, &[("folder", &name)]);
            let pending = super::asked::Pending {
                text: task.to_string(),
                title: title.map(str::to_string),
                thing: Some(folder.clone()),
                act: agent.map(str::to_string),
                question: Some(question.clone()),
                ..Default::default()
            };
            self.asked.ask_from(&origin, "", Kind::Project, pending);
            return Ok(question);
        }
        // A set said in the phrase («сделай подешевле …», stage 5 of docs/plans/work-systems.md): the work's own, and
        // its words leave the task.
        let (set, task) = set_said(pack, task);
        let (way, task) = way_said(pack, &task);
        // The model may drop these words from the task (the hand check of 27.11: «сделай подешевле» began on opus):
        // the person's phrase itself says them too.
        let phrase =
            self.last_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&origin.device).cloned();
        let set = set.or_else(|| phrase.as_deref().and_then(|phrase| set_said(pack, phrase).0));
        let way = way.or_else(|| phrase.as_deref().and_then(|phrase| way_said(pack, phrase).0));
        // «Сначала план, потом поправь …»: the model may keep «потом» in the task (the hand check of 27.11).
        let task = match way.as_deref() {
            Some("plan") => {
                let lowered = task.to_lowercase();
                pack::words_of_all(|pack| pack.work.folder.then)
                    .iter()
                    .map(|word| format!("{word} "))
                    .find_map(|word| lowered.starts_with(&word).then(|| task[word.len()..].trim().to_string()))
                    .filter(|rest| !rest.is_empty())
                    .unwrap_or(task)
            }
            _ => task,
        };
        let task = task.as_str();
        // Who gets it (docs/plans/work-systems.md, owner decision 8): a system named for this one work, the folder's
        // own, the home's default; ours when none of them, or when the name said is one of our agents.
        let mut task = task.to_string();
        if let Some(systems) = self.systems() {
            let said = agent.map(str::trim).filter(|agent| !agent.is_empty());
            // The model may leave the system in the task — «T3 Code: допиши …», «дай T3 Code: …» (the hand check of
            // 27.11): a system named at its head is the one named, and leaves the task.
            let in_task = match said {
                None => system_in_task(&systems, &task).or_else(|| {
                    // Nor in the task: one named in the person's phrase itself.
                    let heard = self.last_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    let phrase = heard.get(&origin.device)?;
                    systems.named_in(phrase).map(|id| (id, task.clone()))
                }),
                Some(_) => None,
            };
            let named = match in_task {
                Some((id, rest)) => {
                    task = rest;
                    Some(id)
                }
                None => said.and_then(|said| systems.named(said)),
            };
            let our_agent = said.is_some() && named.is_none();
            // A Турбо's folder (docs/plans/self-host.md, stage 2, 2.2): that computer's setup says who, and a system
            // named counts only when it is one of that computer's.
            let remote = port.remote_of(&folder);
            let who = match &remote {
                Some(remote) => named
                    .clone()
                    .filter(|id| id.ends_with(&format!("@{}", remote.entry)))
                    .unwrap_or_else(|| remote.system.clone()),
                None => systems.who_gets(named.as_deref(), &folder),
            };
            if !our_agent && who != super::system::DUOWAVE {
                let folder_name = port.folder_name(&folder).unwrap_or_default();
                let folder = remote.map(|remote| remote.folder).unwrap_or(folder);
                let task = NamedTask { words: &task, title };
                return self.start_in_system(origin, &who, &folder, &folder_name, task, false);
            }
        }
        let task = task.as_str();
        let agent = match agent.map(str::trim).filter(|agent| !agent.is_empty()) {
            Some(said) => Some(find_agent(&port.agents(), said, pack)?),
            None => None,
        };
        let title = title.map(str::to_string);
        let ask = FolderAsk { folder, task: task.to_string(), title, agent, model: None, set, way };
        self.start_folder(origin, ask).map(|(said, _)| said)
    }

    /// A work said to a hub with no folders of its own (stage 9 of docs/plans/work-systems.md): the Турбо's folder by
    /// its name, its system by that computer's setup (a system named in the phrase over it), begun there over the home
    /// link. No Турбо gives works — «нужен компьютер».
    fn start_on_turbo(
        &self,
        origin: Origin,
        task: NamedTask<'_>,
        folder: Option<&str>,
        agent: Option<&str>,
    ) -> Result<String, Refusal> {
        let NamedTask { words: task, title } = task;
        let pack = pack::of(self.lang_of_origin(&origin));
        let words = &pack.work.folder;
        let systems = self.systems().ok_or_else(|| Refusal::Said(words.no_computer.to_string()))?;
        let remote = systems.remote_folders();
        if remote.is_empty() {
            return Err(Refusal::Said(words.no_computer.to_string()));
        }
        if let Some(refused) = self.agent_refused(&origin, AgentReach::Folder, words.only_admin) {
            return Err(Refusal::Said(refused));
        }
        let named: Vec<(String, String)> = remote.iter().map(|kept| (kept.folder.clone(), kept.name.clone())).collect();
        let folder = find_folder(&named, &[], folder, pack)?;
        let kept = remote.iter().find(|kept| kept.folder == folder).cloned().unwrap_or_default();
        let (set, task) = set_said(pack, task);
        let _ = set;
        let said = agent.map(str::trim).filter(|agent| !agent.is_empty());
        // A system named in the phrase, of the same Турбо: «а это дай T3» — `t3code@<entry>`.
        let named = said.and_then(|said| systems.named(said)).filter(|id| id.ends_with(&format!("@{}", kept.entry)));
        let who = named.unwrap_or(kept.system.clone());
        self.start_in_system(origin, &who, &folder, &kept.name, NamedTask { words: &task, title }, false)
    }

    /// The answer to «Папку … я нашла сама. Работать в ней?»: «да» confirms the card and begins the work that waited,
    /// «нет» hides the card.
    pub(super) fn project_answer(
        &self,
        origin: Origin,
        waited: &super::asked::Pending,
        yes: bool,
    ) -> Result<String, Refusal> {
        let words = &pack::of(self.lang_of_origin(&origin)).work.folder;
        let port = self
            .folders()
            .and_then(|executor| executor.giving())
            .ok_or_else(|| Refusal::Said(words.no_computer.to_string()))?;
        let folder = waited.thing.clone().unwrap_or_default();
        let name = port.folder_name(&folder).unwrap_or_else(|| folder.clone());
        if let Some(refused) = self.agent_refused(&origin, AgentReach::Folder, words.only_admin) {
            return Err(Refusal::Said(refused));
        }
        port.confirm(&folder, yes);
        if !yes {
            return Ok(fill(words.found_hidden, &[("folder", &name)]));
        }
        let task = NamedTask { words: &waited.text, title: waited.title.as_deref() };
        self.start_folder_by(origin, task, Some(&folder), waited.act.as_deref(), None)
    }

    /// «Подробнее» to a work's «Готово»: a work in a folder — the agent's last message, its beginning, as it reads
    /// aloud; a background work — the rest of its retelling.
    pub(super) fn more_of(&self, work: &Work) -> Option<String> {
        if matches!(work.kind.as_str(), FOLDER | super::works::SYSTEM) {
            let told = self.executor(&work.executor)?.told(work)?;
            return told.more.as_deref().map(spoken).filter(|more| !more.is_empty());
        }
        self.background().and_then(|executor| executor.more(work))
    }

    /// A plan's limit holds a work: its open question «подождать или остановить?» — silence waits too.
    pub(super) fn folder_waits(&self, target: &str, until: Option<u64>, agent: &str) {
        let Some(work) = self.works.of_target(FOLDER_EXECUTOR, target).filter(Work::going) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let (more, offers): (Vec<String>, Vec<Offer>) = self.more_choices(&work, target, true).into_iter().unzip();
        let text = match until {
            _ if !more.is_empty() => {
                let until = until.map(|until| fill(words.limit_until, &[("until", &clock(until))])).unwrap_or_default();
                let all = [vec![words.choice_wait.to_string(), words.choice_stop.to_string()], more].concat();
                fill(words.limit_q_choices, &[("agent", agent), ("until", &until), ("choices", &choices(words, all))])
            }
            Some(until) => fill(words.limit_q_until, &[("agent", agent), ("until", &clock(until))]),
            None => fill(words.limit_q, &[("agent", agent)]),
        };
        let changed = self.works.update(&work.id, |work| {
            let mut question = Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Wait);
            question.offers = offers.clone();
            super::gates::hold(&mut question, work.plan.as_ref(), super::gates::LIMIT, None);
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// A work's budget is used up before its next run: its open question «добавить ещё или остановить?». Silence
    /// leaves it waiting — nothing is spent while nobody answers.
    pub(super) fn folder_budget_asks(&self, target: &str, deal: &WorkerDeal) {
        let Some(work) = self.works.of_target(FOLDER_EXECUTOR, target).filter(Work::going) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let limit = amount(words, deal.budget.measure, deal.budget.limit);
        let spent = spent_amount(words, &deal.budget, &deal.spent);
        // A cheaper set does not help a budget used up: only another system is offered.
        let (more, offers): (Vec<String>, Vec<Offer>) = self.more_choices(&work, target, false).into_iter().unzip();
        let text = if more.is_empty() {
            fill(words.budget_q, &[("title", &work.title), ("limit", &limit), ("spent", &spent)])
        } else {
            let first = vec![fill(words.choice_raise, &[("limit", &limit)]), words.choice_stop.to_string()];
            let all = choices(words, [first, more].concat());
            fill(
                words.budget_q_choices,
                &[("title", &work.title), ("limit", &limit), ("spent", &spent), ("choices", &all)],
            )
        };
        let changed = self.works.update(&work.id, |work| {
            // As much again is money, whatever the budget counts in.
            let mut question = Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Budget)
                .risky(Some(crate::core::danger::Danger::Money));
            question.offers = offers.clone();
            super::gates::hold(&mut question, work.plan.as_ref(), super::gates::LIMIT, None);
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// What a limit's question offers beyond its first two answers (stage 5): the cheaper set when it gives the work's
    /// agent another model (`switch`), and the first other system that can take the work now. Nothing more — none.
    fn more_choices(&self, work: &Work, target: &str, switch: bool) -> Vec<(String, Offer)> {
        let words = &pack::of(self.lang_of_work(work)).work.folder;
        let mut more = Vec::new();
        let port = self.folders().and_then(|executor| executor.port()).filter(|_| switch);
        if let Some(set) = port.as_ref().and_then(|port| port.cheaper(target)) {
            let title = set_title(words, &set).to_string();
            let offer = Offer { kind: "switch".into(), id: set.clone(), title: title.clone() };
            more.push((fill(words.choice_switch, &[("set", &title)]), offer));
        }
        if let Some((id, title)) = self.systems().and_then(|systems| systems.takers().into_iter().next()) {
            let said = fill(words.choice_hand, &[("system", &title)]);
            more.push((said, Offer { kind: "hand".into(), id, title }));
        }
        more
    }

    /// «Перейти на «Экономно»» to a limit's question: the work goes on now with the cheaper set. The words said; none —
    /// nothing cheaper.
    pub(super) fn folder_switch(&self, id: &str) -> Option<String> {
        let work = self.works.get(id).filter(Work::going)?;
        let target = work.target.clone()?;
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let port = self.folders()?.port()?;
        let set = port.cheaper(&target)?;
        port.switch_set(&target, &set).ok()?;
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        Some(fill(words.switched, &[("set", set_title(words, &set))]))
    }

    /// «С планом»: the plan is said with «Делаю?»; the work waits for the answer (silence waits too).
    pub(super) fn folder_plan_asks(&self, target: &str, plan: &str) {
        let Some(work) = self.works.of_target(FOLDER_EXECUTOR, target).filter(Work::going) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let plan = spoken(plan);
        let plan: String = plan.chars().take(400).collect();
        let text = fill(words.plan_q, &[("title", &work.title), ("plan", plan.trim())]);
        let changed = self.works.update(&work.id, |work| {
            let mut question = Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Plan);
            super::gates::hold(&mut question, work.plan.as_ref(), super::gates::PLAN, None);
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// The work's agent is not signed in: «Открыть вход?». Silence leaves it waiting.
    pub(super) fn folder_signin_asks(&self, target: &str, agent: &str) {
        let Some(work) = self.works.of_target(FOLDER_EXECUTOR, target).filter(Work::going) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let text = fill(words.signin_q, &[("agent", agent), ("title", &work.title)]);
        let changed = self.works.update(&work.id, |work| {
            let mut question = Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Signin);
            super::gates::hold(&mut question, work.plan.as_ref(), super::gates::LIMIT, None);
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// «Да» to it: the agent's own sign-in opens on the computer the work is at. The question goes; the work goes on by
    /// itself once the person signed in. The words said.
    pub(super) fn folder_open_signin(&self, id: &str) -> Option<String> {
        let work = self.works.get(id).filter(Work::going)?;
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let port = self.folders().and_then(|executor| executor.port());
        let opened = port.zip(work.target.as_deref()).is_some_and(|(port, target)| port.open_signin(target));
        if !opened {
            return Some(words.signin_failed.to_string());
        }
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        Some(words.signin_open.to_string())
    }

    /// «Да» to the plan: the question goes, the work goes on by the plan. The words said.
    pub(super) fn folder_plan_go(&self, id: &str) -> Option<String> {
        let work = self.works.get(id).filter(Work::going)?;
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let target = work.target.clone()?;
        self.folders()?.port()?.nudge(&target).then_some(())?;
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        Some(words.plan_go.to_string())
    }

    /// «Добавить» to a work's budget question: the question goes, the work goes on. The words said.
    pub(super) fn folder_raise(&self, id: &str) -> Option<String> {
        let work = self.works.get(id).filter(Work::going)?;
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let held = self.folders()?.raise(&work)?;
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        Some(fill(words.budget_added, &[("limit", &amount(words, held.measure, held.limit))]))
    }

    /// A work's own budget was set from the panel: one waiting on its budget's question asks the door again — it
    /// goes on if the new budget lets it, or asks again.
    pub fn budget_changed(&self, id: &str) {
        let Some(work) = self.works.get(id).filter(Work::going) else { return };
        if work.question.as_ref().and_then(|question| question.kind) != Some(Kind::Budget) {
            return;
        }
        let (Some(target), Some(executor)) = (work.target.as_deref(), self.folders()) else { return };
        locked(&executor.asked_budgets).remove(target);
        if let Some(work) = self.works.update(id, |work| work.question = None) {
            self.told(&work, "answered");
        }
        if let Some(port) = executor.port() {
            port.nudge(target);
        }
    }

    /// The wait for a limit or for a sign-in is over: the question goes.
    pub(super) fn folder_goes(&self, target: &str) {
        let Some(work) = self.works.of_target(FOLDER_EXECUTOR, target).filter(Work::going) else { return };
        let kind = work.question.as_ref().and_then(|question| question.kind);
        if !matches!(kind, Some(Kind::Wait | Kind::Signin)) {
            return;
        }
        if let Some(work) = self.works.update(&work.id, |work| work.question = None) {
            self.told(&work, "working");
        }
    }

    /// «Готово» of a work in a folder: the frame is the pack's, the result in it the branch, the checks and the
    /// dollars — the helper's facts, no model's retelling. Nothing to put anywhere.
    pub(super) fn finish_folder(self: &Arc<Self>, work: Work, executor: Arc<dyn Executor>) {
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let told = executor.told(&work).unwrap_or_default();
        let title = work.title.clone();
        let summary = told.summary.clone().unwrap_or_default();
        let why = told.error.clone().unwrap_or_else(|| words.why_failed.to_string());
        // Its end with the agent's last message asks whether to read it: «подробнее» reads it (stage 5).
        let more = told.more.as_deref().is_some_and(|more| !spoken(more).is_empty());
        // A failed or unfinished end offers another system that can take the work (docs/plans/course-and-lessons.md,
        // section 3): asked, never done by itself.
        let offer =
            matches!(work.state, WorkState::Failed | WorkState::Unfinished).then(|| self.offer_of(&work)).flatten();
        let offered = |line: String, offer: &Offer| {
            let ask = fill(pack::of(self.lang_of_work(&work)).work.handoff.offer, &[("system", &offer.title)]);
            (format!("{line} {ask}"), Some(Kind::Hand))
        };
        let folder: Option<FolderTold> = told.data.as_deref().and_then(|data| serde_json::from_str(data).ok());
        let unchanged = folder
            .as_ref()
            .filter(|_| !matches!(work.state, WorkState::Failed | WorkState::Unfinished))
            .and_then(unchanged_says);
        let (line, kind) = match work.state {
            WorkState::Failed => {
                let line = fill(words.failed, &[("title", &title), ("why", &why)]);
                match &offer {
                    Some(offer) => offered(line, offer),
                    None => (line, None),
                }
            }
            WorkState::Unfinished => {
                let line = fill(words.unfinished, &[("title", &title), ("why", &why), ("summary", &summary)]);
                if let Some(offer) = &offer {
                    offered(line, offer)
                } else if more {
                    (format!("{line} {}", words.more_q), Some(Kind::More))
                } else {
                    (format!("{line} {}", words.in_panel), None)
                }
            }
            _ => {
                let line = match &unchanged {
                    Some(says) => fill(words.unchanged, &[("title", &title), ("says", says)]),
                    None => fill(words.ready, &[("title", &title), ("summary", &summary)]),
                };
                if more {
                    (format!("{line} {}", words.more_q), Some(Kind::More))
                } else {
                    (format!("{line} {}", words.in_panel), None)
                }
            }
        };
        let until = now_ms() + super::asked::ANSWER_FOR.as_millis() as u64;
        let question = kind.map(|kind| {
            let mut question = Question::new(line.clone(), until, kind);
            question.offers = offer.iter().cloned().collect();
            question
        });
        let state = work.state;
        let Some(work) = self.works.update(&work.id, |work| {
            work.result = Some(WorkResult {
                line: line.clone(),
                summary: told.summary.clone(),
                data: told.data.clone(),
                unchanged: unchanged.is_some(),
                ..WorkResult::default()
            });
            work.question = question.clone();
            work.said_at = None;
            if state == WorkState::Ready {
                work.state = WorkState::Done;
            }
            work.ended_at.get_or_insert(now_ms());
        }) else {
            return;
        };
        // What it made so far: the hub's card of rows, and its branch (docs/plans/projects-board.md, §8).
        let work = self.folder_made(&work).unwrap_or(work);
        self.told(&work, state.as_str());
        // Through the outbox, as every work's «Готово»: quiet hours keep it off the speaker.
        self.ready_aloud(&work);
        // The branch waits to be sent: the gate `publish` (docs/plans/projects-board.md, §5).
        self.publish_asks(&work);
    }
}

/// A system named at the head of a task — «T3 Code: допиши …», «дай bb, …» —: its id and the task without it.
fn system_in_task(systems: &super::systems::SystemExecutor, task: &str) -> Option<(String, String)> {
    let (head, rest) = task.split_once([':', ','])?;
    let head = head.trim();
    let lowered = head.to_lowercase();
    let name = pack::words_of_all(|pack| pack.work.folder.give)
        .iter()
        .map(|verb| format!("{verb} "))
        .find_map(|verb| lowered.strip_prefix(&verb).map(|_| head[verb.len()..].trim()))
        .unwrap_or(head);
    let id = systems.named(name)?;
    let rest = rest.trim();
    (!rest.is_empty()).then(|| (id, rest.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::text::Lang;

    /// A helper's works as a test sees them: two folders, two agents; what it was asked to begin; its result.
    #[derive(Default)]
    struct Port {
        signins: Mutex<Vec<String>>,
        has_signin: std::sync::atomic::AtomicBool,
        started: Mutex<Vec<FolderStart>>,
        told: Mutex<Option<FolderTold>>,
        listener: Mutex<Option<PortListener>>,
        /// The cheaper set a limit may offer (stage 5), and the switches asked.
        cheaper: Mutex<Option<String>>,
        switched: Mutex<Vec<(String, String)>>,
        /// Whether an ended work can go on in its session, and the works asked to (their ids and words).
        resumable: std::sync::atomic::AtomicBool,
        again: Mutex<Vec<(String, String)>>,
        /// A card found by itself, not yet confirmed (step 2 of docs/plans/works-context.md), and the answers given.
        found: Mutex<Option<String>>,
        confirmed: Mutex<Vec<(String, bool)>>,
        /// The files a work changed, as git sees them (the same for every work).
        changed: Mutex<Vec<String>>,
        /// An agent of a card with Codex, and whether it is turned off.
        codex: Mutex<Option<bool>>,
    }

    impl WorksPort for Port {
        fn folder_name(&self, folder: &str) -> Option<String> {
            self.folders().into_iter().find(|(id, _)| id == folder).map(|(_, name)| name)
        }
        fn folders(&self) -> Vec<(String, String)> {
            vec![("sayt".into(), "Сайт".into()), ("bot".into(), "Телеграм-бот".into())]
        }
        fn agents(&self) -> Vec<(String, String)> {
            let mut all = vec![("claude-code".into(), "Claude Code".into()), ("droid".into(), "Factory Droid".into())];
            all.extend((*locked(&self.codex) == Some(false)).then(|| ("p-0000000000c0".into(), "Codex CLI".into())));
            all
        }
        fn turned_off(&self) -> Vec<(String, String)> {
            let off = *locked(&self.codex) == Some(true);
            off.then(|| ("p-0000000000c0".into(), "Codex CLI".into())).into_iter().collect()
        }
        fn start(&self, start: FolderStart) -> Result<String, String> {
            let mut started = locked(&self.started);
            started.push(start);
            Ok(format!("w{}", started.len()))
        }
        fn add(&self, _id: &str, _text: &str) -> bool {
            true
        }
        fn can_again(&self, _id: &str) -> Result<String, String> {
            if self.resumable.load(std::sync::atomic::Ordering::Relaxed) {
                return Ok("Опечатка в README".into());
            }
            Err("no".into())
        }
        fn again(&self, id: &str, text: &str, _resume: &str) -> Result<(), String> {
            locked(&self.again).push((id.to_string(), text.to_string()));
            Ok(())
        }
        fn doing(&self, _id: &str) -> Option<FolderDoing> {
            Some(FolderDoing::Waits(None))
        }
        fn stop(&self, _id: &str) -> bool {
            true
        }
        fn nudge(&self, _id: &str) -> bool {
            true
        }
        fn open_signin(&self, id: &str) -> bool {
            locked(&self.signins).push(id.to_string());
            self.has_signin.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn told(&self, _id: &str) -> Option<FolderTold> {
            locked(&self.told).clone()
        }
        fn dealt(&self, _id: &str, _n: u32, _deal: i64) {}
        fn listen(&self, listener: PortListener) {
            *locked(&self.listener) = Some(listener);
        }
        fn cheaper(&self, _id: &str) -> Option<String> {
            locked(&self.cheaper).clone()
        }
        fn switch_set(&self, id: &str, set: &str) -> Result<(), String> {
            locked(&self.switched).push((id.to_string(), set.to_string()));
            Ok(())
        }
        fn folder_of(&self, id: &str) -> Option<String> {
            let at: usize = id.trim_start_matches('w').parse().ok()?;
            locked(&self.started).get(at.checked_sub(1)?).map(|start| start.folder.clone())
        }
        fn other_names(&self) -> Vec<(String, String)> {
            vec![("sayt".into(), "лендинг".into())]
        }
        fn is_found(&self, folder: &str) -> bool {
            locked(&self.found).as_deref() == Some(folder)
        }
        fn confirm(&self, folder: &str, yes: bool) -> bool {
            locked(&self.found).take();
            locked(&self.confirmed).push((folder.to_string(), yes));
            true
        }
        fn changed_files(&self, _id: &str) -> Vec<String> {
            locked(&self.changed).clone()
        }
    }

    /// Ours, as the contract sees it: the two work folders as places.
    struct Ours;

    #[async_trait::async_trait]
    impl crate::talk::system::WorkSystem for Ours {
        fn id(&self) -> String {
            crate::talk::system::DUOWAVE.into()
        }
        fn about(&self) -> crate::talk::system::About {
            crate::talk::system::About {
                id: crate::talk::system::DUOWAVE.into(),
                title: "DuoWave".into(),
                names: Vec::new(),
                to: None,
                plug: "ours".into(),
                protocol: None,
                version: None,
                cloud: false,
            }
        }
        async fn ready(&self) -> crate::talk::system::SystemReady {
            crate::talk::system::SystemReady::yes()
        }
        fn can(&self) -> crate::talk::system::Can {
            crate::talk::system::Can { places: true, ..crate::talk::system::Can::default() }
        }
        async fn places(&self) -> Vec<crate::talk::system::Place> {
            use crate::talk::system::Place;
            vec![
                Place { id: "sayt".into(), title: "Сайт".into(), path: Some("/work/site".into()) },
                Place { id: "bot".into(), title: "Телеграм-бот".into(), path: Some("/work/bot".into()) },
            ]
        }
    }

    async fn works_of(system: &crate::talk::system::stand_in::StandIn, n: usize) -> Vec<crate::talk::system::Seen> {
        use crate::talk::system::WorkSystem;
        for _ in 0..200 {
            let seen = system.list().await;
            if seen.len() >= n {
                return seen;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("never {n} works in {}", system.id);
    }

    fn said_by(role: Option<crate::core::identity::Role>) -> Origin {
        let mut origin = Origin::computer(super::super::origin::Activator::Button);
        origin.role = role;
        origin
    }

    fn admin() -> Origin {
        said_by(Some(crate::core::identity::Role::Admin))
    }

    /// Fault 4 of docs/plans/dangerous-yes.md: a said «да» to the gate `publish` went to the executor, which holds no
    /// such question, and was lost. It is the hub's own question: the yes sends the branch, the no leaves it, and from
    /// a speaker of a home as it comes only the no is taken.
    #[tokio::test]
    async fn a_said_answer_to_the_gate_publish_reaches_it() {
        use crate::core::danger::{Danger, Place};
        use crate::talk::ready::Answer;
        use crate::talk::works::{NewWork, Question, SYSTEM};
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        executor.attach(Arc::new(Port::default()));
        let asking = || {
            let work = layer.works().create(NewWork {
                kind: SYSTEM,
                face: None,
                executor: FOLDER_EXECUTOR.into(),
                target: Some("w1".into()),
                title: "Сайт".into(),
                brief: "поправь".into(),
                origin: admin(),
                again: false,
            });
            let mut question = Question::new("…".into(), u64::MAX, Kind::Permission).risky(Some(Danger::Outside));
            super::super::gates::hold(&mut question, None, super::super::gates::PUBLISH, None);
            layer.works().update(&work.id, |work| {
                work.state = super::super::works::WorkState::Done;
                work.question = Some(question);
            });
            let work = layer.works().get(&work.id).unwrap();
            assert!(TalkLayer::asks_publish(&work));
            work.id
        };
        let by_voice = |place| Origin { via: crate::talk::Via::Voice, ..admin() }.from_place(place);
        let asks = |id: &str| layer.works().get(id).unwrap().question;

        let id = asking();
        layer.asks_shown("panel", Some((&asks(&id).unwrap().id, true)));
        let said = layer.answer(by_voice(Place::COMPUTER_VOICE), &id, Kind::Permission, false, Answer::Yes).await;
        assert!(
            said.starts_with("Не вышло отправить ветку"),
            "it came to the sending, which this port has not: {said}"
        );
        let said = layer.answer(by_voice(Place::SpeakerVoice), &id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Ответьте на экране.");
        assert!(asks(&id).is_some());
        let said = layer.answer(by_voice(Place::SpeakerVoice), &id, Kind::Permission, false, Answer::No).await;
        assert_eq!(said, "Хорошо, ветка остаётся у вас в папке.");
        assert!(asks(&id).is_none());
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        for _ in 0..200 {
            if check() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("never: {what}");
    }

    /// Step 2 of docs/plans/works-context.md: a project is found by another name; a card found by itself asks once
    /// before its first work — «да» confirms it and begins the work, «нет» hides it and begins nothing.
    #[tokio::test]
    async fn a_found_card_asks_once_and_another_name_finds_the_project() {
        use super::super::asked::Kind;
        use super::super::ready::Answer;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let giver = port.clone();
        executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
        let device = crate::talk::COMPUTER;

        let ru = pack::of(Lang::Ru);
        let find = |said: &str| find_folder(&port.folders(), &port.other_names(), Some(said), ru).ok();
        assert_eq!(find("в лендинге").as_deref(), Some("sayt"), "by another name");
        assert_eq!(find("сайт").as_deref(), Some("sayt"), "one folder, named by both names");

        *locked(&port.found) = Some("bot".into());
        let said = layer.start_folder_said(admin(), "обнови зависимости", Some("телеграм бот"), None).unwrap();
        assert_eq!(said, "Папку «Телеграм-бот» я нашла сама. Работать в ней?");
        assert!(locked(&port.started).is_empty(), "nothing begun before the answer");
        assert_eq!(layer.asked.open(device).map(|question| question.kind), Some(Kind::Project));
        let said = layer.answer(admin(), "", Kind::Project, false, Answer::Yes).await;
        assert!(said.contains("Телеграм-бот"), "{said}");
        assert_eq!(*locked(&port.confirmed), [("bot".to_string(), true)]);
        let begun = locked(&port.started).last().cloned().expect("begun");
        assert_eq!((begun.folder.as_str(), begun.task.as_str()), ("bot", "обнови зависимости"));

        *locked(&port.found) = Some("sayt".into());
        layer.start_folder_said(admin(), "проверь ссылки", Some("сайт"), None).unwrap();
        let said = layer.answer(admin(), "", Kind::Project, false, Answer::No).await;
        assert_eq!(said, "Хорошо, папку «Сайт» больше не предлагаю.");
        assert_eq!(locked(&port.confirmed).last(), Some(&("sayt".to_string(), false)));
        assert_eq!(locked(&port.started).len(), 1, "«нет» begins nothing");
    }

    /// The same card, asked for by an agent (29.12): its question stays with the agent's call, where it is seen through
    /// (docs/plans/home-questions.md), and its yes begins the work as the agent asked.
    #[tokio::test]
    async fn an_agents_first_work_in_a_found_folder_asks_on_its_call() {
        use super::super::ready::Answer;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let giver = port.clone();
        executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
        *locked(&port.found) = Some("bot".into());
        let call = layer.asked.begin_call();
        let origin = Origin { call: Some(call.clone()), ..admin() };
        let task = NamedTask {
            words: "обнови зависимости", title: Some("Свежие зависимости")
        };
        layer.start_folder_by(origin, task, Some("телеграм бот"), None, None).unwrap();
        assert!(layer.asked.open(crate::talk::COMPUTER).is_none(), "nobody spoke at the computer");
        let asks = layer.asks_of_call(&call).unwrap();
        assert_eq!(asks.text, "Папку «Телеграм-бот» я нашла сама. Работать в ней?");
        // Whoever reads the person's words knows the folder by all its names, and its neighbours by theirs: «в лендинге»
        // is said of another one.
        assert_eq!(asks.known.about, ["Телеграм-бот"]);
        assert_eq!(asks.known.others, ["Сайт (лендинг)"]);
        let read = asks.read_in("Обнови зависимости в лендинге.", "ru");
        let asked = crate::dialog::sense_models::prompt(&read);
        assert!(asked.contains("Сайт (лендинг)") && !asked.contains("обнови зависимости"), "{asked}");
        let said = layer.answer_call(&call, Answer::Yes).await.unwrap();
        assert!(said.contains("Телеграм-бот"), "{said}");
        let begun = locked(&port.started).last().cloned().expect("begun");
        assert_eq!((begun.folder.as_str(), begun.task.as_str()), ("bot", "обнови зависимости"));
        assert_eq!(begun.title, "Свежие зависимости", "the name the agent gave it, past the question");
        assert!(layer.asks_of_call(&call).is_none(), "nothing more to ask");
    }

    /// 29.12: «Проекты: a, b, c», and a work could begin in two of the three. The picture tells
    /// the folders of works from the places of the programs' own sessions.
    #[tokio::test]
    async fn the_picture_tells_where_a_work_can_begin_from_where_only_sessions_were() {
        use super::super::system::stand_in::StandIn;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        executor.set_giver(Arc::new(move || Some(port.clone() as Arc<dyn WorksPort>)));
        let systems = super::super::systems::Systems::new();
        let system = Arc::new(StandIn::full("claude-code"));
        systems.add(system.clone());
        let executor_of_systems = super::super::systems::SystemExecutor::new(&layer, &systems, false);
        system.begin_outside("Анализ видео");
        let now = || layer.now(crate::talk::COMPUTER, crate::memory::text::Lang::Ru);
        until("the session shows", || now().contains("Анализ видео")).await;
        let now = now();
        let line = |start: &str| now.lines().find(|line| line.contains(start)).map(str::to_string).unwrap_or_default();
        assert!(line("Проекты: ").contains("Сайт") && line("Проекты: ").contains("Телеграм-бот"), "{now}");
        assert!(!line("Проекты: ").contains("p1"), "{now}");
        assert!(line("Работу тут не начать").contains("p1"), "{now}");
        assert!(!line("Работу тут не начать").contains("Телеграм"), "{now}");
        // A folder is one place by any of its names, however written: it is never told as a neighbour of itself.
        let beside = |names: &[&str]| {
            let names = names.iter().map(|name| name.to_string()).collect();
            super::super::layer::places_beside(&executor_of_systems, &[("own".to_string(), names)])
        };
        assert_eq!(beside(&["Сайт"]), ["p1"]);
        assert!(beside(&["P1"]).is_empty() && beside(&["Сайт", "p1"]).is_empty());
    }

    /// Section 10 of docs/plans/always-on.md: a work in a folder a stop cut goes on by itself in its agent's session
    /// (`--resume`), as «продолжай» goes on with it. Where it cannot go on (no folder there) it stays interrupted.
    #[tokio::test]
    async fn a_work_in_a_folder_a_stop_cut_goes_on_in_its_session_by_itself() {
        let db = Arc::new(crate::storage::Db::memory());
        let begin = |db: &Arc<crate::storage::Db>, resumable: bool| {
            let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
            let executor = FolderExecutor::new(&layer);
            let port = Arc::new(Port::default());
            port.resumable.store(resumable, std::sync::atomic::Ordering::Relaxed);
            executor.attach(port.clone());
            let giver = port.clone();
            executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
            (layer, executor, port)
        };
        let (layer, executor, _) = begin(&db, false);
        layer.start_folder_said(admin(), "поправь опечатку в README", Some("сайт"), None).expect("begun");
        let work = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        assert!(work.going());
        drop((layer, executor));

        // The gateway stopped in the middle and started again.
        let (layer, _executor, port) = begin(&db, true);
        assert_eq!(layer.works.get(&work.id).map(|work| work.state), Some(WorkState::Interrupted));
        layer.restarted().await;
        let words = pack::of(Lang::Ru).work.folder.resume_prompt;
        assert_eq!(*locked(&port.again), [("w1".to_string(), words.to_string())], "on in its session");
        let next = layer.works.going_on(FOLDER_EXECUTOR, "w1").expect("goes on");
        assert_eq!((next.id, layer.works.all(None, None).len()), (work.id, 1), "the same work, not another beside it");
        layer.restarted().await;
        assert_eq!(locked(&port.again).len(), 1, "once");

        // A folder that is not there: the work stays interrupted, nothing asked.
        let db = Arc::new(crate::storage::Db::memory());
        let (layer, executor, _) = begin(&db, false);
        layer.start_folder_said(admin(), "поправь опечатку в README", Some("сайт"), None).expect("begun");
        drop((layer, executor));
        let (layer, _executor, port) = begin(&db, false);
        layer.restarted().await;
        assert!(locked(&port.again).is_empty());
        let cut = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        assert_eq!((cut.state, cut.question.is_none()), (WorkState::Interrupted, true));
    }

    /// Stage 5: a phrase begins a work in a folder found by its name — only the admin's, only while a helper gives
    /// `works`; no folder named — the only one, or «в какой папке?»; an agent by its name.
    #[tokio::test]
    async fn a_phrase_begins_a_work_in_the_folder_it_names_only_the_admins_and_only_with_a_helper() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let pack = pack::of(Lang::Ru);
        let words = &pack.work.folder;
        let said = |origin: Origin, folder: Option<&str>, agent: Option<&str>| {
            layer
                .start_folder_said(origin, "поправь опечатку в README", folder, agent)
                .unwrap_or_else(|refusal| refusal.for_person(pack))
        };
        assert_eq!(said(admin(), Some("сайт"), None), words.no_computer, "no helper with works here");
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let gives = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let (gives, port) = (gives.clone(), port.clone());
            executor.set_giver(Arc::new(move || {
                gives.load(std::sync::atomic::Ordering::Relaxed).then(|| port.clone() as Arc<dyn WorksPort>)
            }));
        }
        assert_eq!(said(admin(), Some("сайт"), None), words.no_computer, "the helpers do not pick one for works");
        gives.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(said(said_by(Some(crate::core::identity::Role::Guest)), Some("сайт"), None), words.only_admin);
        assert_eq!(said(said_by(Some(crate::core::identity::Role::Member)), Some("сайт"), None), words.only_admin);
        assert_eq!(said(said_by(None), Some("сайт"), None), words.only_admin, "nobody known");
        assert_eq!(said(admin(), None, None), "В какой папке: «Сайт» или «Телеграм-бот»?");
        assert_eq!(said(admin(), Some("блог"), None), "Папки «блог» нет. Есть: «Сайт» или «Телеграм-бот».");
        assert_eq!(
            said(admin(), Some("сайт"), Some("codex")),
            "Агента «codex» нет. Есть: «Claude Code» или «Factory Droid»."
        );
        assert!(locked(&port.started).is_empty(), "nothing began");

        let begun = said(admin(), Some("Телеграм бот"), Some("droid"));
        assert_eq!(
            begun,
            "Взяла в работу в папке «Телеграм-бот»: «Поправь опечатку в README». Скажу, когда будет готово."
        );
        let started = locked(&port.started)[0].clone();
        assert_eq!((started.folder.as_str(), started.agent.as_deref()), ("bot", Some("droid")));
        let work = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        assert_eq!((work.kind.as_str(), work.origin.via), (FOLDER, super::super::origin::Via::Voice));
        // One work in folders at a time: the next waits for its turn.
        let next = said(admin(), Some("сайт"), None);
        assert!(super::super::taken::tests::waits(&next, "Поправь опечатку в README"), "{next}");
        assert_eq!(locked(&port.started).len(), 1);
    }

    /// The voice at a speaker and a work in a folder (docs/plans/improvements.md, item 1): only at the admin's
    /// «Любые»; «Только безопасные» (the default) and «Нельзя» refuse it with their own words.
    #[tokio::test]
    async fn the_voice_at_a_speaker_begins_a_work_in_a_folder_only_as_the_admin() {
        use crate::core::identity::principal::household_principal;
        use crate::core::identity::Role;
        use crate::settings::definitions::{AgentByVoice, Household, HOUSEHOLD};
        let speaker = || Origin::station("kitchen", true).of(&household_principal(Role::Member, None));
        let pack = pack::of(Lang::Ru);
        for (agent, expected) in [
            (
                AgentByVoice::No,
                Some("Агенту голосом поручать нельзя. Разрешить можно в пульте, в разделе «Люди и доступ»."),
            ),
            (
                AgentByVoice::Safe,
                Some("Голосом агенту можно дать только задачу без папки. Работу в папке разрешают в пульте."),
            ),
            (AgentByVoice::All, None),
        ] {
            let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
            let settings = Arc::new(crate::settings::SettingsService::new(
                Arc::new(crate::storage::Db::memory()),
                crate::core::events::EventBus::new(),
            ));
            let household = Household { role: Role::Member, restrictions: Default::default(), agent };
            settings.set(&HOUSEHOLD, &household, None).unwrap();
            layer.keep_words_in(settings);
            let executor = FolderExecutor::new(&layer);
            let port = Arc::new(Port::default());
            executor.attach(port.clone());
            let said = layer
                .start_folder_said(speaker(), "поправь опечатку в README", Some("сайт"), None)
                .unwrap_or_else(|refusal| refusal.for_person(pack));
            match expected {
                Some(refused) => {
                    assert_eq!(said, refused, "{agent:?}");
                    assert!(locked(&port.started).is_empty(), "{agent:?}: nothing began");
                }
                None => {
                    assert_eq!(
                        said,
                        "Взяла в работу в папке «Сайт»: «Поправь опечатку в README». Скажу, когда будет готово."
                    );
                    assert_eq!(locked(&port.started).len(), 1);
                }
            }
        }
    }

    /// Who gets a work (docs/plans/work-systems.md, stage 4, owner decision 8): ours out of the box; a folder whose
    /// system is bb gives a plain task to bb, in bb's project at the folder's path; a system named in the phrase takes
    /// one work, an agent of ours named keeps it ours; a work of the system going on in the folder asks «Добавить туда
    /// или начать новую?», and both answers do what they say.
    /// The hand check of 11.12, V2: a folder's work begun by a phrase heard by ear goes with the note that its words
    /// may be misheard, to our agent and to a system's — as a work with no folder does (first_tests.rs, with a typed
    /// start that has none).
    #[tokio::test]
    async fn a_folders_work_of_words_heard_by_ear_goes_with_the_note() {
        use crate::talk::system::stand_in::StandIn;

        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let bb = Arc::new(StandIn::full("bb"));
        systems.add(bb.clone());
        let system_executor = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let settings = Arc::new(crate::settings::SettingsService::new(
            Arc::new(crate::storage::Db::memory()),
            crate::core::events::EventBus::new(),
        ));
        system_executor.set_settings(settings.clone());
        let device = admin().device;
        let ear = "speech recognition on this home's computer, gigaam-v3";
        let heard = |text: &str| {
            layer.works.phrase_on(&device, text);
            layer.works.heard_by(&device, text, Some(ear.into()));
        };
        let note = format!("heard by ear ({ear})");

        heard("поправь опечатку");
        layer.start_folder_said(admin(), "поправь опечатку", Some("сайт"), None).unwrap();
        let task = locked(&port.started)[0].task.clone();
        assert!(task.starts_with("поправь опечатку") && task.contains(&note), "{task}");

        let mut setup = crate::router::who::WorkSystemsSetup::default();
        crate::router::who::assign(&mut setup, "bb", &crate::router::who::Assign::Places(vec!["sayt".into()]));
        settings.set(&crate::router::who::WORK_SYSTEMS, &setup, None).unwrap();
        heard("сделай тёмную тему");
        layer.start_folder_said(admin(), "сделай тёмную тему", Some("сайт"), None).unwrap();
        until("bb's start", || !bb.tasks().is_empty()).await;
        let task = bb.tasks()[0].clone();
        assert!(task.starts_with("сделай тёмную тему") && task.contains(&note), "{task}");
    }

    /// Codex of a catalog card is an agent of our runner and no system of its own: turned off, it is known by its name
    /// all the same (turned_off.rs), as speech writes it down too.
    #[tokio::test]
    async fn a_card_s_agent_turned_off_is_told_of_and_gets_no_work() {
        use crate::router::who::{assign, Assign, WorkSystemsSetup, WORK_SYSTEMS};

        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let system_executor = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let settings = Arc::new(crate::settings::SettingsService::new(
            Arc::new(crate::storage::Db::memory()),
            crate::core::events::EventBus::new(),
        ));
        system_executor.set_settings(settings.clone());
        let turn = |off: bool| {
            let mut setup = WorkSystemsSetup::default();
            assign(&mut setup, "p-0000000000c0", if off { &Assign::Off } else { &Assign::Named });
            settings.set(&WORK_SYSTEMS, &setup, None).unwrap();
            *locked(&port.codex) = Some(off);
        };
        turn(true);
        let told = "Codex CLI выключен. Включить его можно в настройках.";
        for phrase in ["Пусть Codex починит сайт", "попроси Кодекс починить сайт", "скажи кодексу, пусть починит сайт"]
        {
            assert_eq!(layer.asks_without(&admin(), phrase).as_deref(), Some(told), "{phrase}");
        }
        assert_eq!(system_executor.off_of("p-0000000000c0").map(|off| off.title).as_deref(), Some("Codex CLI"));
        // Its switch in the settings takes it, though it is no system; an id of nobody is refused.
        let runs = |id: &str| crate::talk::systems::runs(&layer, id);
        assert!(runs("p-0000000000c0") && runs("droid") && !runs("p-ffffffffffff"));
        let refused = layer.start_folder_said(admin(), "починить сайт", Some("сайт"), Some("Codex"));
        assert!(matches!(refused, Err(Refusal::Said(said)) if said == told));
        assert!(locked(&port.started).is_empty());

        turn(false);
        assert_eq!(layer.asks_without(&admin(), "Пусть Codex починит сайт"), None);
        assert_eq!(system_executor.off_of("p-0000000000c0"), None);
        layer.start_folder_said(admin(), "починить сайт", Some("сайт"), Some("Codex")).unwrap();
        assert_eq!(locked(&port.started)[0].agent.as_deref(), Some("p-0000000000c0"));
    }

    #[tokio::test]
    async fn a_plain_task_goes_to_the_folders_system_and_a_name_gives_one_work_to_another() {
        use crate::talk::system::stand_in::StandIn;
        use crate::talk::system::WorkSystem;

        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let (bb, t3) = (Arc::new(StandIn::full("bb")), Arc::new(StandIn::full("t3")));
        systems.add(bb.clone());
        systems.add(t3.clone());
        let system_executor = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let settings = Arc::new(crate::settings::SettingsService::new(
            Arc::new(crate::storage::Db::memory()),
            crate::core::events::EventBus::new(),
        ));
        system_executor.set_settings(settings.clone());

        layer.start_folder_said(admin(), "поправь опечатку", Some("сайт"), None).unwrap();
        assert_eq!(locked(&port.started).len(), 1, "ours out of the box, as before");

        // «Работы в его проектах»: the folder at bb's project's path is bb's.
        let mut setup = crate::router::who::WorkSystemsSetup::default();
        crate::router::who::assign(&mut setup, "bb", &crate::router::who::Assign::Places(vec!["sayt".into()]));
        settings.set(&crate::router::who::WORK_SYSTEMS, &setup, None).unwrap();
        let said = layer.start_folder_said(admin(), "сделай тёмную тему", Some("сайт"), None).unwrap();
        assert_eq!(
            said,
            "Взяла в работу в папке «Сайт», у Stand-in bb: «Сделай тёмную тему». Скажу, когда будет готово."
        );
        let begun = works_of(&bb, 1).await;
        assert_eq!(begun[0].place.as_deref(), Some("p1"), "bb's project at the folder's path");
        assert_eq!(locked(&port.started).len(), 1, "nothing more for ours");

        // Another folder is still ours (in our queue: one work in folders at a time); a name gives one work to another
        // system; our agent's name keeps it ours.
        let said = layer.start_folder_said(admin(), "обнови зависимости", Some("телеграм бот"), None).unwrap();
        assert!(super::super::taken::tests::waits(&said, "Обнови зависимости"), "{said}");
        let said = layer.start_folder_said(admin(), "проверь ссылки", Some("сайт"), Some("t3")).unwrap();
        assert!(said.contains("у Stand-in t3"), "{said}");
        works_of(&t3, 1).await;
        // The model left the system in the task: it is the one named (the hand check of 27.11) — here asked as t3's
        // work going on in the folder.
        let said = layer.start_folder_said(admin(), "дай t3: проверь картинки", Some("сайт"), None).unwrap();
        assert_eq!(said, "Добавить в «Проверь ссылки» или начать новую?");
        // Nor in the task: the system named in the person's phrase (the model dropped it, the hand check of 27.11).
        let device = admin().device.clone();
        layer.last_heard.lock().unwrap().insert(device, "в папке сайт дай t3 проверь шрифты".into());
        let said = layer.start_folder_said(admin(), "проверь шрифты", Some("сайт"), None).unwrap();
        assert_eq!(said, "Добавить в «Проверь ссылки» или начать новую?", "t3's work goes on there");
        layer.last_heard.lock().unwrap().clear();
        let said = layer.start_folder_said(admin(), "поправь README", Some("сайт"), Some("droid")).unwrap();
        assert!(super::super::taken::tests::waits(&said, "Поправь README"), "{said}");
        assert_eq!((bb.list().await.len(), t3.list().await.len()), (1, 1), "nothing more in the systems");

        // A work of bb goes on in «Сайт»: «Добавить туда или начать новую?»
        let asked = layer.start_folder_said(admin(), "добавь футер", Some("сайт"), None).unwrap();
        assert_eq!(asked, "Добавить в «Сделай тёмную тему» или начать новую?");
        let computer = super::super::origin::COMPUTER;
        let question = layer.asked.open(computer).expect("the question");
        assert_eq!(question.kind, Kind::Similar);
        let rules = super::super::rules::TalkRules::new(&layer);
        let answer = |text: &str| match rules.answer_on(text, computer) {
            Some(super::super::rules::Heard::Answer { answer, .. }) => Some(answer),
            _ => None,
        };
        assert_eq!(answer("добавь туда"), Some(super::super::ready::Answer::Edit));
        assert_eq!(answer("начни новую"), Some(super::super::ready::Answer::New));
        let said = layer.answer(admin(), &question.work, Kind::Similar, false, super::super::ready::Answer::Edit).await;
        assert!(!said.is_empty());
        let first = begun[0].id.clone();
        until("the words reach bb's work", || bb.told(&first) == ["добавь футер"]).await;

        layer.start_folder_said(admin(), "сделай страницу «О нас»", Some("сайт"), None).unwrap();
        let question = layer.asked.open(computer).expect("asked again");
        let said = layer.answer(admin(), &question.work, Kind::Similar, false, super::super::ready::Answer::New).await;
        assert!(said.starts_with("Взяла в работу в папке «Сайт», у Stand-in bb"), "{said}");
        works_of(&bb, 2).await;
    }

    /// Stage 5 of docs/plans/work-systems.md: a set said in the phrase is the work's, and its words leave the task; a
    /// limit's question offers only what is possible — a cheaper set when there is one, another system when one can
    /// take the work; «перейди на экономно» switches, «передай bb» gives the work to bb with what is done and stops it
    /// here.
    /// The model dropped «подешевле» and «сначала план» from the task: the person's phrase says them (the hand check
    /// of 27.11).
    #[tokio::test]
    async fn a_set_and_a_way_the_model_dropped_are_read_from_the_phrase() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let phrase = "в папке сайт сначала план сделай подешевле футер";
        layer.last_heard.lock().unwrap().insert(admin().device.clone(), phrase.into());
        layer.start_folder_said(admin(), "потом сделай футер", Some("сайт"), None).unwrap();
        let started = locked(&port.started)[0].clone();
        assert_eq!((started.set.as_deref(), started.way.as_deref()), (Some("economy"), Some("plan")));
        assert_eq!(started.task, "сделай футер", "«потом» left with the plan");
    }

    #[tokio::test]
    async fn a_set_said_is_the_works_and_a_limit_offers_only_what_is_possible() {
        use crate::talk::system::stand_in::StandIn;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let said = layer.start_folder_said(admin(), "сделай подешевле тёмную тему", Some("сайт"), None).unwrap();
        let started = locked(&port.started)[0].clone();
        assert_eq!((started.set.as_deref(), started.task.as_str()), (Some("economy"), "сделай тёмную тему"));
        assert!(said.contains("«Сделай тёмную тему»"), "{said}");
        let quality = set_said(pack::of(Lang::Ru), "по максимуму проверь ссылки, и почини");
        assert_eq!(quality, (Some("quality".to_string()), "проверь ссылки, и почини".to_string()));
        assert_eq!(set_said(pack::of(Lang::Ru), "проверь ссылки").0, None);

        // Nothing more is possible: the question as before.
        layer.folder_waits("w1", None, "Claude Code");
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        let question = |layer: &TalkLayer| {
            layer.works.get(&id).and_then(|work| work.question).map(|question| question.text).unwrap_or_default()
        };
        assert_eq!(question(&layer), "Лимит Claude Code кончился: подождать или остановить?");

        // A cheaper set for its agent, and a system that can take the work.
        *locked(&port.cheaper) = Some(crate::router::sets::ECONOMY.into());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let bb = Arc::new(StandIn::full("bb"));
        systems.add(bb.clone());
        let mut off = StandIn::full("t3");
        off.ready = false;
        systems.add(Arc::new(off));
        crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        layer.folder_waits("w1", None, "Claude Code");
        assert_eq!(
            question(&layer),
            "Лимит Claude Code кончился. Подождать, остановить, перейти на «Экономно» или передать Stand-in bb?",
            "t3 is not there: not offered"
        );
        let computer = super::super::origin::COMPUTER;
        layer.act(&admin(), "status", None).await.unwrap();
        let rules = super::super::rules::TalkRules::new(&layer);
        let answer = |text: &str| match rules.answer_on(text, computer) {
            Some(super::super::rules::Heard::Answer { answer, .. }) => Some(answer),
            _ => None,
        };
        assert_eq!(answer("перейди на экономно"), Some(super::super::ready::Answer::Switch));
        assert_eq!(answer("давай подешевле"), Some(super::super::ready::Answer::Switch));
        assert_eq!(answer("передай bb"), Some(super::super::ready::Answer::HandTo { to: "bb".into() }));
        assert_eq!(answer("подожди"), Some(super::super::ready::Answer::Wait));

        let said = layer.answer(admin(), &id, Kind::Wait, false, super::super::ready::Answer::Switch).await;
        assert_eq!(said, "Перешла на «Экономно», продолжаю.");
        assert_eq!(locked(&port.switched).as_slice(), [("w1".to_string(), "economy".to_string())]);

        // «Передай bb»: a guest may not; the admin's starts bb's work with what is done, and this one stops.
        layer.folder_waits("w1", None, "Claude Code");
        *locked(&port.told) = Some(FolderTold {
            last: Some("Тёмная тема готова наполовину.".into()),
            ..FolderTold::default()
        });
        let guest = said_by(Some(crate::core::identity::Role::Guest));
        let hand = || super::super::ready::Answer::HandTo { to: "bb".into() };
        let said = layer.answer(guest, &id, Kind::Wait, false, hand()).await;
        assert_eq!(said, pack::of(Lang::Ru).work.folder.only_admin);
        let said = layer.answer(admin(), &id, Kind::Wait, false, hand()).await;
        assert_eq!(said, "Передала Stand-in bb: «Сделай тёмную тему». Здесь работу остановила.");
        let begun = works_of(&bb, 1).await;
        assert_eq!(begun[0].place.as_deref(), Some("p1"));
        // The record keeps the task as the person gave it; bb gets the brief (docs/plans/course-and-lessons.md).
        let given = layer.works.all(None, None).into_iter().find(|work| work.kind == super::super::works::SYSTEM);
        let given = given.expect("bb's work");
        assert_eq!((given.brief.as_str(), given.from_work.as_deref()), ("сделай тёмную тему", Some(id.as_str())));
        let task = bb.tasks().pop().unwrap_or_default();
        assert!(task.starts_with(&format!("[duowave-handoff work={id} from=duowave course=")), "{task}");
        assert!(task.contains("Задача, как её дал человек:\nсделай тёмную тему"), "{task}");
        assert!(task.contains("Последний результат: (со слов системы)\nТёмная тема готова наполовину."), "{task}");
        let said = layer
            .answer(admin(), &id, Kind::Wait, false, super::super::ready::Answer::HandTo { to: "t9".into() })
            .await;
        assert_eq!(said, "Системы «t9» нет.");
    }

    /// Step 4 of docs/plans/continuous-talk-b9.md: the person's words placed in a folder work's plan — by a doer's
    /// place (`work.placed`, how=told), and by the harness's next plan after its run took the words (how=seen) — and
    /// what became of them at the end (`work.end`'s `yours`).
    #[tokio::test]
    async fn a_persons_words_are_placed_in_the_plan_and_counted_at_the_end() {
        use crate::course::{self, kinds, Filter, How};
        use crate::talk::plans::{EntryState, Place, PlanEntry};
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let giver = port.clone();
        executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
        let events = |work: &str, kind: &str| {
            let filter = Filter { work: Some(work.to_string()), kinds: vec![kind.to_string()], ..Filter::default() };
            course::read(&db, &filter).unwrap_or_default().into_iter().map(|stored| stored.event).collect::<Vec<_>>()
        };
        layer.start_folder_said(admin(), "сделай тёмную тему", Some("сайт"), None).unwrap();
        let work = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        let listener = locked(&port.listener).clone().expect("listened");
        let planned = |texts: &[(&str, EntryState)]| PortEvent::Planned {
            id: "w1".into(),
            entries: texts.iter().map(|(text, state)| PlanEntry::new(*text, *state)).collect(),
        };
        listener(planned(&[("Цвета", EntryState::Working), ("Тесты", EntryState::Pending)]));

        let place = Place { request: "Кнопка в шапке".into(), after: Some(1), ..Place::default() };
        let (placed, n) = layer.plan_place(&work.id, &place).unwrap();
        assert_eq!(n, 3);
        let texts = |work: &super::super::works::Work| -> Vec<String> {
            work.plan.iter().flat_map(|plan| plan.entries.iter()).map(|entry| entry.text.clone()).collect()
        };
        assert_eq!(texts(&placed), ["Цвета", "Кнопка в шапке", "Тесты"]);
        let told = events(&work.id, kinds::WORK_PLACED);
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].how, told[0].text.as_deref()), (How::Told, Some("Кнопка в шапке")));
        assert_eq!(told[0].data.as_ref().unwrap()["way"], "after");
        assert!(layer.plan_place(&work.id, &Place { remove: Some(7), ..Place::default() }).is_err());

        // Words the run takes as its next: what the harness's next plan adds is theirs.
        let note = super::super::works::note_of("и тёмный логотип", admin(), now_ms());
        layer.works.update(&work.id, |work| work.notes.push(note));
        listener(PortEvent::Taken { id: "w1".into() });
        assert!(layer.works.get(&work.id).unwrap().plan.unwrap().taking);
        listener(planned(&[
            ("Цвета", EntryState::Done),
            ("Тесты", EntryState::Working),
            ("Тёмный логотип", EntryState::Pending),
        ]));
        let after = layer.works.get(&work.id).unwrap();
        let plan = after.plan.clone().unwrap();
        assert!(!plan.taking);
        let theirs: Vec<(&str, bool)> = plan.entries.iter().map(|entry| (entry.text.as_str(), entry.yours)).collect();
        assert_eq!(theirs, [("Цвета", false), ("Кнопка в шапке", true), ("Тесты", false), ("Тёмный логотип", true)]);
        let seen = events(&work.id, kinds::WORK_PLACED);
        assert_eq!(seen.len(), 2);
        assert_eq!((seen[1].how, seen[1].text.as_deref()), (How::Seen, Some("Тёмный логотип")));

        listener(PortEvent::Ended { id: "w1".into(), end: FolderEnd::Stopped });
        let ended = events(&work.id, kinds::WORK_END);
        let yours = &ended.last().expect("its end").data.as_ref().unwrap()["yours"];
        assert_eq!(*yours, serde_json::json!({ "added": 1, "placed": 2, "done": 0, "skipped": 0, "open": 2 }));
    }

    /// Section 3 of docs/plans/course-and-lessons.md: a work goes from our runner to bb and back to our runner's Claude
    /// Code. Each next one gets a brief that keeps the task as the person gave it, the words added on the way and the
    /// files changed; bb's steps are events of the course; the three works are one course, each continuing the one
    /// before, and each handoff is an event.
    #[tokio::test]
    async fn a_work_handed_from_ours_to_a_system_and_back_keeps_its_task_its_words_and_its_files() {
        use crate::course::{self, kinds, Filter};
        use crate::talk::system::stand_in::StandIn;
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let giver = port.clone();
        executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let bb = Arc::new(StandIn::full("bb"));
        systems.add(bb.clone());
        let _systems = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        *locked(&port.changed) = vec!["src/theme.css".into(), "src/app.tsx".into()];
        let events = |work: &str, kind: &str| {
            let filter = Filter { work: Some(work.to_string()), kinds: vec![kind.to_string()], ..Filter::default() };
            course::read(&db, &filter).unwrap_or_default().into_iter().map(|stored| stored.event).collect::<Vec<_>>()
        };

        layer.start_folder_said(admin(), "сделай тёмную тему", Some("сайт"), None).unwrap();
        let first = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        let note = super::super::works::note_of("и кнопку в шапке", admin(), now_ms());
        layer.works.update(&first.id, |work| work.notes.push(note));

        // Ours → bb: this one stops, bb begins with the brief.
        let said = layer.hand(admin(), &first.id, Some("bb"), false).await.unwrap();
        assert_eq!(said, "Передала Stand-in bb: «Сделай тёмную тему». Здесь работу остановила.");
        let listener = locked(&port.listener).clone().expect("listened");
        listener(PortEvent::Ended { id: "w1".into(), end: FolderEnd::Stopped });
        let second = layer.works.all(None, None).into_iter().find(|work| work.kind == super::super::works::SYSTEM);
        let second = second.expect("bb's work");
        assert_eq!(
            (second.brief.as_str(), second.from_work.as_deref()),
            ("сделай тёмную тему", Some(first.id.as_str()))
        );
        assert_eq!(second.course, first.course, "one course");
        let theirs = works_of(&bb, 1).await[0].id.clone();
        let given = bb.tasks().pop().unwrap_or_default();
        let course = first.course.clone().unwrap_or_default();
        assert!(
            given.starts_with(&format!("[duowave-handoff work={} from=duowave course={course}]", first.id)),
            "{given}"
        );
        assert!(given.contains("Задача, как её дал человек:\nсделай тёмную тему"), "{given}");
        assert!(given.contains("Что человек добавил по ходу:\n- ") && given.contains(": и кнопку в шапке"), "{given}");
        assert!(given.contains("Изменённые файлы (2): src/theme.css, src/app.tsx"), "{given}");
        assert!(given.ends_with("Сначала проверь состояние файлов."), "{given}");
        let left = layer.works.get(&first.id).and_then(|work| work.result).map(|result| result.line);
        assert_eq!(left.as_deref(), Some(format!("Передана Stand-in bb, работа {}.", second.id).as_str()));
        let handed = events(&first.id, kinds::HANDOFF);
        assert_eq!(handed.len(), 1);
        let data = handed[0].data.clone().unwrap_or_default();
        assert_eq!((data["to_work"].as_str(), data["to_system"].as_str()), (Some(second.id.as_str()), Some("bb")));
        assert_eq!(data["way"].as_str(), Some("brief"));
        assert_eq!(data["bytes"].as_u64(), Some(given.len() as u64));
        assert_eq!(handed[0].folder.as_deref(), Some("sayt"));

        // bb's steps are events of the course, as told; the person adds words.
        bb.step(&theirs, "Поменяла цвета в теме");
        bb.limit(&theirs, None);
        let says = events(&second.id, kinds::STEP_SAYS);
        assert_eq!(says.iter().map(|event| event.text.as_deref()).collect::<Vec<_>>(), [Some("Поменяла цвета в теме")]);
        assert_eq!(
            (says[0].how, says[0].course.as_str(), says[0].system.as_deref()),
            (course::How::Told, course.as_str(), Some("bb"))
        );
        assert_eq!(events(&second.id, kinds::STEP_LIMIT).len(), 1);
        let note = super::super::works::note_of("и проверь на телефоне", admin(), now_ms());
        layer.works.update(&second.id, |work| work.notes.push(note));

        // bb → our runner's Claude Code, said by its title: bb's work stops, ours begins with the brief of both.
        let said = layer.hand(admin(), &second.id, Some("claude"), false).await.unwrap();
        assert_eq!(said, "Передала Claude Code: «Сделай тёмную тему». Здесь работу остановила.");
        let started = locked(&port.started).get(1).cloned().expect("ours began again");
        assert_eq!((started.folder.as_str(), started.agent.as_deref()), ("sayt", Some("claude-code")));
        let task = started.task;
        assert!(task.starts_with(&format!("[duowave-handoff work={} from=bb course={course}]", second.id)), "{task}");
        assert!(task.contains("Задача, как её дал человек:\nсделай тёмную тему"), "{task}");
        assert!(task.contains(": и кнопку в шапке\n- ") && task.contains(": и проверь на телефоне"), "{task}");
        assert!(task.contains("Изменённые файлы (2): src/theme.css, src/app.tsx"), "{task}");
        assert!(task.contains("- Поменяла цвета в теме (со слов системы)"), "{task}");
        let third = layer.works.of_target(FOLDER_EXECUTOR, "w2").expect("ours again");
        assert_eq!(
            (third.brief.as_str(), third.from_work.as_deref()),
            ("сделай тёмную тему", Some(second.id.as_str()))
        );
        assert_eq!(third.course, first.course, "still one course");
        let handed = events(&second.id, kinds::HANDOFF);
        assert_eq!(handed.len(), 1);
        let data = handed[0].data.clone().unwrap_or_default();
        assert_eq!((data["to_work"].as_str(), data["to_system"].as_str()), (Some(third.id.as_str()), Some("duowave")));
        assert_eq!((data["way"].as_str(), data["agent"].as_str()), (Some("brief"), Some("claude-code")));
    }

    /// Claude Code run by hand, as the contract sees it: it lists its works and cannot begin one.
    struct ByHand;

    #[async_trait::async_trait]
    impl crate::talk::system::WorkSystem for ByHand {
        fn id(&self) -> String {
            "claude-code".into()
        }
        fn about(&self) -> crate::talk::system::About {
            crate::talk::system::About {
                id: "claude-code".into(),
                title: "Claude Code".into(),
                names: vec!["клод код".into(), "клод".into()],
                to: None,
                plug: "claude-code".into(),
                protocol: None,
                version: None,
                cloud: false,
            }
        }
        async fn ready(&self) -> crate::talk::system::SystemReady {
            crate::talk::system::SystemReady::yes()
        }
        fn can(&self) -> crate::talk::system::Can {
            crate::talk::system::Can { list: true, ..crate::talk::system::Can::default() }
        }
    }

    /// Section 3 of docs/plans/course-and-lessons.md: the phrases that hand a work over any time. A system that takes a
    /// brief is named by its name; Claude Code by hand cannot begin a work, so «клод» is our runner's agent of its
    /// title; a name that is nobody's is not ours, and the phrase goes on. In English by the pack's patterns.
    #[tokio::test]
    async fn a_taker_is_found_by_its_name_and_a_name_of_nobody_is_not_ours() {
        use super::super::handoff::Taker;
        use crate::talk::system::stand_in::StandIn;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        systems.add(Arc::new(StandIn::full("bb")));
        systems.add(Arc::new(ByHand));
        let _systems = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        assert_eq!(layer.taker_named("bb"), Some(Taker::System("bb".into())));
        assert_eq!(layer.taker_named("клод"), Some(Taker::Ours(Some("claude-code".into()))));
        assert_eq!(layer.taker_named("claude"), Some(Taker::Ours(Some("claude-code".into()))));
        assert_eq!(layer.taker_named("дроид"), None, "no such name");
        assert_eq!(layer.taker_named("Factory Droid"), Some(Taker::Ours(Some("droid".into()))));
        assert_eq!(layer.taker_named("дуовейв"), None, "Ours here has no names but its own");
        assert_eq!(layer.taker_named("DuoWave"), Some(Taker::Ours(None)));
    }

    /// A work that ended goes on in its own session (a native resume), as a new record of it tied to the one before,
    /// with what happened since; the handoff is an event, the way `resume`.
    #[tokio::test]
    async fn a_work_that_ended_goes_on_in_its_own_session() {
        use crate::course::{self, kinds, Filter};
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        port.resumable.store(true, std::sync::atomic::Ordering::Relaxed);
        executor.attach(port.clone());
        let giver = port.clone();
        executor.set_giver(Arc::new(move || Some(giver.clone() as Arc<dyn WorksPort>)));
        layer.start_folder_said(admin(), "сделай тёмную тему", Some("сайт"), None).unwrap();
        let first = layer.works.of_target(FOLDER_EXECUTOR, "w1").expect("the work");
        let listener = locked(&port.listener).clone().expect("listened");
        listener(PortEvent::Ended { id: "w1".into(), end: FolderEnd::Unfinished });
        until("it ended", || layer.works.get(&first.id).is_some_and(|work| !work.going())).await;
        let note = super::super::works::note_of("и кнопку в шапке", admin(), now_ms());
        layer.works.update(&first.id, |work| work.notes.push(note));

        let said = layer.hand(admin(), &first.id, None, false).await.unwrap();
        assert_eq!(said, "Продолжаю «Сделай тёмную тему» у DuoWave. Скажу, когда будет готово.");
        let again = locked(&port.again).clone();
        let resume = pack::of(Lang::Ru).work.folder.resume_prompt;
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].0, "w1", "in its own session");
        assert!(
            again[0].1.starts_with(resume) && again[0].1.ends_with("Человек добавил: и кнопку в шапке"),
            "{again:?}"
        );
        let next = layer.works.going_on(FOLDER_EXECUTOR, "w1").expect("goes on");
        assert_eq!(
            (next.again, next.from_work.as_deref(), next.course.clone()),
            (true, Some(first.id.as_str()), first.course)
        );
        let filter = Filter { work: Some(first.id.clone()), kinds: vec![kinds::HANDOFF.into()], ..Filter::default() };
        let handed = course::read(&db, &filter).unwrap_or_default();
        let data = handed.first().and_then(|stored| stored.event.data.clone()).unwrap_or_default();
        assert_eq!((data["way"].as_str(), data["to_work"].as_str()), (Some("resume"), Some(next.id.as_str())));
        let line =
            layer.works.get(&first.id).and_then(|work| work.result).map(|result| result.line).unwrap_or_default();
        assert!(!line.contains("Передана"), "a resume is the same work going on: {line}");
    }

    /// Stage 6 of docs/plans/work-systems.md: «сначала план» and «с проверкой» in a phrase choose the way and leave the
    /// task; the plan comes back as «План для «…»: … Делаю?», and «да» lets the work go on by it.
    #[tokio::test]
    async fn a_way_said_is_the_works_and_its_plan_is_asked_with_do_it() {
        let pack = pack::of(Lang::Ru);
        assert_eq!(way_said(pack, "сначала план, поправь опечатку"), (Some("plan".into()), "поправь опечатку".into()));
        assert_eq!(way_said(pack, "поправь опечатку с проверкой"), (Some("review".into()), "поправь опечатку".into()));
        assert_eq!(way_said(pack, "поправь опечатку").0, None);
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        layer.start_folder_said(admin(), "сначала план, поправь опечатку", Some("сайт"), None).unwrap();
        let started = locked(&port.started)[0].clone();
        assert_eq!((started.way.as_deref(), started.task.as_str()), (Some("plan"), "поправь опечатку"));
        layer.folder_plan_asks("w1", "1. Найти опечатку.\n2. Поправить её.");
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        let question = layer.works.get(&id).unwrap().question.unwrap();
        assert_eq!(question.kind, Some(Kind::Plan));
        assert_eq!(question.text, "План для «Поправь опечатку»: 1. Найти опечатку. 2. Поправить её. Делаю?");
        let said = layer.answer(admin(), &id, Kind::Plan, false, super::super::ready::Answer::Yes).await;
        assert_eq!(said, "Делаю по плану.");
        assert!(layer.works.get(&id).unwrap().question.is_none());
    }

    /// «Как там …» while a plan's limit holds it asks «подождать или остановить?» aloud: «подожди» and «стоп» answer
    /// that question and no other.
    #[tokio::test]
    async fn how_it_goes_under_a_limit_asks_and_wait_and_stop_answer_only_that() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        layer.start_folder_said(admin(), "поправь опечатку", Some("сайт"), None).unwrap();
        let rules = super::super::rules::TalkRules::new(&layer);
        let computer = super::super::origin::COMPUTER;
        assert_eq!(rules.answer_on("подожди", computer), None, "nothing is asked");
        layer.folder_waits("w1", None, "Claude Code");
        let line = layer.act(&admin(), "status", None).await.unwrap();
        assert!(line.ends_with(": ждёт лимита. Подождать или остановить?"), "{line}");
        assert_eq!(layer.asked.open(computer).map(|question| question.kind), Some(Kind::Wait));
        let answer = |text: &str| match rules.answer_on(text, computer) {
            Some(super::super::rules::Heard::Answer { answer, .. }) => Some(answer),
            _ => None,
        };
        assert_eq!(answer("подожди"), Some(super::super::ready::Answer::Wait));
        assert_eq!(answer("пусть ждёт"), Some(super::super::ready::Answer::Wait));
        assert_eq!(answer("остановить"), Some(super::super::ready::Answer::Stop));
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        let said = layer.answer(admin(), &id, Kind::Wait, false, super::super::ready::Answer::Wait).await;
        assert_eq!(said, pack::of(Lang::Ru).work.folder.waiting);
        // Another question open: «подожди» and «стоп» are not its answers.
        layer.asked.ask(computer, &id, Kind::Ready, false);
        assert_eq!((answer("подожди"), answer("стоп")), (None, None));
        assert_eq!(answer("да"), Some(super::super::ready::Answer::Yes));
        assert_eq!(answer("добавь"), None, "«добавь» is the budget's answer");
        // The budget's question: «добавь» and «стоп» answer it, «подожди» does not.
        layer.asked.ask(computer, &id, Kind::Budget, false);
        assert_eq!(answer("добавь ещё"), Some(super::super::ready::Answer::Raise));
        assert_eq!(answer("стоп"), Some(super::super::ready::Answer::Stop));
        assert_eq!(answer("подожди"), None);
    }

    /// An agent signed out (docs/plans/agent-sessions.md, stage 2): the work asks, «да» opens the agent's own sign-in,
    /// «стоп» stops the work, and once the person signed in the question is gone.
    #[tokio::test]
    async fn an_agent_signed_out_asks_to_open_its_sign_in() {
        use super::super::ready::Answer;
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        layer.start_folder_said(admin(), "поправь опечатку", Some("сайт"), None).unwrap();
        let words = &pack::of(Lang::Ru).work.folder;
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        let asks = |layer: &TalkLayer| layer.works.get(&id).unwrap().question.and_then(|question| question.kind);
        layer.folder_signin_asks("w1", "Claude Code");
        assert_eq!(asks(&layer), Some(Kind::Signin));
        // Nothing to open here: said so, and the question stays.
        let said = layer.answer(admin(), &id, Kind::Signin, false, Answer::Yes).await;
        assert_eq!((said.as_str(), asks(&layer)), (words.signin_failed, Some(Kind::Signin)));
        port.has_signin.store(true, std::sync::atomic::Ordering::Relaxed);
        let said = layer.answer(admin(), &id, Kind::Signin, false, Answer::Yes).await;
        assert_eq!((said.as_str(), asks(&layer)), (words.signin_open, None));
        assert_eq!(*locked(&port.signins), ["w1", "w1"]);
        // Signed in by the person's own hand: the question goes with the wait.
        layer.folder_signin_asks("w1", "Claude Code");
        layer.folder_goes("w1");
        assert_eq!(asks(&layer), None);
    }

    /// «Готово» says the result and asks whether to read what the agent wrote; «подробнее» reads its last message
    /// aloud — no marks, no code.
    #[tokio::test]
    async fn ready_asks_to_read_the_agents_message_and_more_reads_it_aloud() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        layer.start_folder_said(admin(), "поправь опечатку", Some("сайт"), None).unwrap();
        *locked(&port.told) = Some(FolderTold {
            folder: "Сайт".into(),
            agent: "Claude Code".into(),
            branch: "duowave/opechatka".into(),
            fetched: true,
            changed: true,
            usd_micro: Some(400_000),
            billing: Some("plan".into()),
            last: Some("## Сделано\n- Поправила `README.md`\n```sh\ngit diff\n```\nТесты прошли.".into()),
            ..FolderTold::default()
        });
        let listener = locked(&port.listener).clone().expect("the executor listens");
        listener(PortEvent::Ended { id: "w1".into(), end: FolderEnd::Ready });
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        until("its «Готово»", || layer.works.get(&id).is_some_and(|work| work.result.is_some())).await;
        let work = layer.works.get(&id).unwrap();
        assert_eq!(
            work.result.as_ref().unwrap().line,
            "Поправь опечатку: готово. Ветка duowave/opechatka, ≈ $0.40 по подписке. Рассказать, что написал агент?"
        );
        assert_eq!(work.question.as_ref().and_then(|question| question.kind), Some(Kind::More));
        let more = layer.answer(admin(), &id, Kind::More, false, super::super::ready::Answer::Details).await;
        assert_eq!(more, "Сделано. Поправила README.md. Тесты прошли.");
        // Without a message of the agent: the details are in the panel, nothing asked.
        assert_eq!(spoken("```\nonly code\n```"), "");
    }

    /// 31.12: a page was asked for, the folder had no site, the agent said so, and the talk told «готово, изменений нет».
    /// What it wrote is the news then: aloud, and on the card.
    #[tokio::test]
    async fn an_end_that_changed_nothing_says_what_the_agent_wrote() {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let executor = FolderExecutor::new(&layer);
        let port = Arc::new(Port::default());
        executor.attach(port.clone());
        layer.start_folder_said(admin(), "сделай страницу контактов", Some("сайт"), None).unwrap();
        *locked(&port.told) = Some(FolderTold {
            folder: "Сайт".into(),
            agent: "Claude Code".into(),
            branch: "duowave/kontakty".into(),
            fetched: true,
            usd_micro: Some(300_000),
            billing: Some("plan".into()),
            last: Some("Страницу я не сделал: самого сайта в папке нет.\n\n**Что я проверил**\n- Файл один.".into()),
            ..FolderTold::default()
        });
        let listener = locked(&port.listener).clone().expect("the executor listens");
        listener(PortEvent::Ended { id: "w1".into(), end: FolderEnd::Ready });
        let id = layer.works.of_target(FOLDER_EXECUTOR, "w1").unwrap().id;
        until("its end", || layer.works.get(&id).is_some_and(|work| work.result.is_some())).await;
        let result = layer.works.get(&id).unwrap().result.unwrap();
        assert!(
            result.line.starts_with(
                "Сделай страницу контактов: агент закончил, в папке ничего не изменилось. Он пишет: Страницу я не \
                 сделал: самого сайта в папке нет."
            ),
            "{}",
            result.line
        );
        assert!(!result.line.contains("готово"), "{}", result.line);
        assert!(result.unchanged, "no tick on its card");
        let summary = result.summary.unwrap();
        assert!(summary.starts_with("Страницу я не сделал"), "{summary}");
        assert!(summary.ends_with("Изменений нет, ≈ $0.30 по подписке."), "{summary}");
    }

    #[test]
    fn a_line_of_how_it_goes_names_the_file_and_the_command_shortly() {
        let words = &pack::of(Lang::Ru).work.folder;
        assert_eq!(doing_line(words, &FolderDoing::Edits("src/app/form.ts".into())), "правит form.ts");
        let ran = |command: &str| doing_line(words, &FolderDoing::Runs(command.into()));
        // In words, never the command or a path (the live check of 05.12).
        assert_eq!(ran("npm test -- --watch=false --ci"), "гоняет тесты");
        assert_eq!(ran("cd \"/tmp/some folder/app\" && cargo test -p core"), "гоняет тесты");
        assert_eq!(ran("pnpm --filter panel build"), "собирает проект");
        assert_eq!(ran("npm install"), "ставит зависимости");
        assert_eq!(ran("git add -A && git commit -m 'x'"), "работает с git");
        assert_eq!(ran("cd /tmp/app && ls -la src"), "запускает ls");
        assert_eq!(ran("FOO=1 /usr/local/bin/python3 scripts/run.py"), "запускает python3");
        assert_eq!(ran("cat README.md | head -20"), "запускает cat");
        assert_eq!(
            doing_line(words, &FolderDoing::Checks("cd /tmp/app && npm run lint".into())),
            "проверяет: npm lint"
        );
        assert_eq!(
            doing_line(words, &FolderDoing::Fetches("https://www.example.com/docs/page?x=1".into())),
            "смотрит example.com"
        );
        assert!(doing_line(words, &FolderDoing::Waits(Some(0))).starts_with("ждёт лимита до "));
        // Every sentence stays: the subject after the first stop is the task too (the hand check of 11.12, V3).
        assert_eq!(
            title_of("страница контактов с формой. И ещё валидация."),
            "Страница контактов с формой. И ещё валидация"
        );
        assert_eq!(title_of("Сделай гиджет. Цитата дня."), "Сделай гиджет. Цитата дня");
        assert_eq!(title_of("сделай виджет\nцитата дня"), "Сделай виджет цитата дня");
        assert_eq!(title_of("цитата дня\n\nNote: make it in the Workshop."), "Цитата дня");
        // A long one is cut between words, never inside one, and its «…» counts in the length.
        let long = title_of("Пусть агент составит три варианта ужина и спросит меня, какой из них взять.");
        assert_eq!(long, "Пусть агент составит три варианта ужина и спросит меня…");
        assert!(long.chars().count() <= TITLE_MAX);
        assert_eq!(cut_between_words("один два три", 8), "один…");
        assert_eq!(cut_between_words("один, два три", 9), "один…");
        assert_eq!(cut_between_words("одинединственный", 6), "одине…");
        assert_eq!(cut_between_words("«Цитата» дня и ещё", 10), "«Цитата»…");
        assert_eq!(title_of("напиши в файл poems2.md пять стихов"), "Напиши в файл poems2.md пять стихов");
        // The marks an agent leaves for itself are not the task's words (the hand check of 05.12).
        assert_eq!(
            title_of("Проверь курс биткоина и сообщи его человеку (задача DuoWave dw-18c3a2f0)"),
            "Проверь курс биткоина и сообщи его человеку"
        );
        assert_eq!(title_of("[dw-1a2b] сравни (дешёвые) отели"), "Сравни (дешёвые) отели");
    }

    #[test]
    fn the_result_says_the_branch_the_checks_and_the_dollars() {
        let words = &pack::of(Lang::Ru).work.folder;
        let mut told = FolderTold {
            folder: "Сайт".into(),
            agent: "Claude Code".into(),
            branch: "duowave/kontakty".into(),
            fetched: true,
            changed: true,
            checks: vec![FolderCheck {
                command: "npm test".into(),
                ok: true,
                code: Some(0),
                ms: 10,
                tail: String::new(),
            }],
            usd_micro: Some(1_200_000),
            billing: Some("key".into()),
            ..FolderTold::default()
        };
        assert_eq!(summary_of(words, &told), "Ветка duowave/kontakty, проверки прошли, $1.20 (оценка).");
        told.billing = Some("plan".into());
        told.checks[0].ok = false;
        assert_eq!(
            summary_of(words, &told),
            "Ветка duowave/kontakty, проверка «npm test» не прошла, ≈ $1.20 по подписке."
        );
        told.usd_micro = None;
        told.checks.clear();
        told.checks_skipped = true;
        assert!(summary_of(words, &told).contains("цена неизвестна"));
        told.why = Some(FolderWhy::Auth);
        assert_eq!(why_of(words, &told), "Claude Code не вошёл");

        // The agent's word of commits is not said again: DuoWave committed on the branch (the live check of 05.12).
        told.last = Some("Добавила строку в README. Изменение не закоммичено.\n- Uncommitted changes in README".into());
        assert_eq!(last_of(&told).as_deref(), Some("Добавила строку в README."));
        told.changed = false;
        assert!(last_of(&told).unwrap().contains("не закоммичено"), "nothing was committed: the agent's words stay");
    }
}
