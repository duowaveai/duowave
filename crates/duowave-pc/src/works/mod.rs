//! The works in folders, the helper's heavy part (docs/plans/router-and-works.md, block A, 6–9): the work folders, the
//! socket of agents (Claude Code built in), the work copies, the run of a work and its journal. Only in the
//! computer's build. The rest of the gateway sees it through the port `WorksPort` (talk/folder.rs): since stage 5 it is
//! the ability `works` of the built-in helper (helpers/builtin.rs) — in the same program, the link does not carry it.
//!
//! A work: a copy of the folder on its own branch → the folder's preparation → the agent's run with the task → a
//! commit if the agent left changes → the branch into the folder → the folder's checks → its end. Notes said on the
//! way wait for the run's end and go to the agent in the same session, a new run; so does a continuation after a
//! restart. A plan's limit is waited out (the person may stop it). One work in folders at a time — the talk layer's
//! queue (decision 16). The gateway itself merges nothing into the person's branches and pushes nothing; the agent
//! pushes only when the folder's allowed commands list `git push` (decision 21).

pub mod agents;
/// Builds by the computer's agents at the Workshop's bench (docs/plans/widgets-apps.md, §10).
pub mod bench;
pub mod events;
pub mod export;
pub mod folders;
pub mod git;
pub mod harness;
/// The works a hub began here: their numbered logs for the hub (docs/plans/self-host.md, stage 2, 2.2).
pub mod hub;
pub mod plugs;
pub mod routes;
mod runner;
pub mod runs;
pub mod signin;
pub mod system;
pub mod watch;
pub mod ways;
pub mod workspace;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;

use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::core::events::{EventBus, GatewayEvent};
use crate::router::settings::ROUTER_SEATS;
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::talk::folder::{
    FolderCheck, FolderDoing, FolderStart, FolderTold, FolderWhy, PortEvent, PortListener, WorkerDoor, WorksPort,
};
use crate::utils::time::now_ms;
use harness::claude_code::{ClaudeCode, CLAUDE_CODE};
use harness::Harness;
use runs::What;
use workspace::{GitWorkspace, Workspace};

crate::route_needs!(
    Arc<crate::settings::SettingsService>,
    Option<Arc<FolderWorks>>,
    Arc<crate::talk::TalkLayer>,
    Arc<crate::talk::chat::Chat>,
    Arc<crate::secrets::SecretsService>,
    Option<Arc<plugs::sessions::SessionSystems>>,
    Arc<crate::config::Config>,
    Arc<crate::access::AccessService>
);

/// A work's record and its journals are kept this long after its end, as the talk's record.
pub const KEPT_MS: u64 = 30 * 24 * 60 * 60_000;
/// A work copy is kept this long after the work's last run: «вдогонку» and «продолжай» go on in it; later the copy is
/// made again from the work's branch in the folder.
pub const COPY_KEPT_MS: u64 = 7 * 24 * 60 * 60_000;
/// How often the old works, journals and copies are cleaned.
const CLEAN_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Where a work in a folder is, as the helper keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Working,
    Waiting,
    Ready,
    Unfinished,
    Failed,
    Stopped,
    Interrupted,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Working => "working",
            State::Waiting => "waiting",
            State::Ready => "ready",
            State::Unfinished => "unfinished",
            State::Failed => "failed",
            State::Stopped => "stopped",
            State::Interrupted => "interrupted",
        }
    }

    fn parse(text: &str) -> State {
        match text {
            "working" | "queued" => State::Working,
            "waiting" => State::Waiting,
            "ready" => State::Ready,
            "unfinished" => State::Unfinished,
            "failed" => State::Failed,
            "stopped" => State::Stopped,
            _ => State::Interrupted,
        }
    }
}

/// A row of `folder_works`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub folder: String,
    pub folder_name: String,
    pub agent: String,
    pub model: Option<String>,
    pub title: String,
    pub task: String,
    pub branch: String,
    pub base: Option<String>,
    pub base_commit: Option<String>,
    pub copy: Option<String>,
    pub billing: Option<String>,
    pub session: Option<String>,
    pub state: State,
    pub why: Option<String>,
    pub wait_until: Option<u64>,
    pub last: Option<String>,
    pub checks: Option<Vec<FolderCheck>>,
    pub checks_skipped: bool,
    pub committed: bool,
    pub fetched: bool,
    pub changed: bool,
    pub error: Option<String>,
    pub usd_micro: Option<u64>,
    pub runs: u32,
    pub created_at: u64,
    pub updated_at: u64,
    pub ended_at: Option<u64>,
    /// The model the agent's session was opened with: `""` — the agent's own; none — not known (a work of an older
    /// gateway: its `model`). Another model is another session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_model: Option<String>,
    /// The set its model came from (router/sets.rs, stage 5 of docs/plans/work-systems.md); none — no set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_set: Option<String>,
    /// How our system does it (works/ways.rs, stage 6): `review`, `plan`; none — at once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<String>,
    /// «С планом»: the plan the person agreed to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// «С проверкой»: `clean`, `fixed:<n>`, or the remarks left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// A hub began it (docs/plans/self-host.md, stage 2, 2.2): its face is the hub's, what it tells goes to its log.
    #[serde(skip)]
    pub hub: Option<hub::HubMark>,
}

impl Record {
    /// The model its session is on: none — the agent's own.
    pub fn session_model(&self) -> Option<String> {
        match &self.session_model {
            Some(model) => Some(model.clone()).filter(|model| !model.is_empty()),
            None => self.model.clone(),
        }
    }
}

/// What `checks` keeps as JSON: the checks, whether they were skipped, the changes and the error of handing over.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    #[serde(default)]
    checks: Option<Vec<KeptCheck>>,
    /// The work's set: kept with the rest, as it needs no column of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    set: Option<String>,
    /// Its way, its plan, what its review came to (stage 6): kept so too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    way: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review: Option<String>,
    #[serde(default)]
    skipped: bool,
    #[serde(default)]
    changed: bool,
    #[serde(default)]
    error: Option<String>,
    /// The hub that began it, and its door's word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hub: Option<hub::HubMark>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptCheck {
    command: String,
    ok: bool,
    code: Option<i32>,
    ms: u64,
    tail: String,
}

const COLUMNS: &str = "id, folder, folder_name, agent, model, title, task, branch, base, base_commit, copy, billing, \
     session, state, why, wait_until, last, checks, committed, fetched, usd_micro, runs, created_at, updated_at, ended_at, \
     session_model";

fn record_of(row: &Row<'_>) -> rusqlite::Result<Record> {
    let kept: Kept =
        row.get::<_, Option<String>>(17)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let maybe = |value: Option<i64>| value.map(|value| value.max(0) as u64);
    let model_set = kept.set.clone();
    let (way, plan, review, hub) = (kept.way.clone(), kept.plan.clone(), kept.review.clone(), kept.hub.clone());
    Ok(Record {
        id: row.get(0)?,
        folder: row.get(1)?,
        folder_name: row.get(2)?,
        agent: row.get(3)?,
        model: row.get(4)?,
        title: row.get(5)?,
        task: row.get(6)?,
        branch: row.get(7)?,
        base: row.get(8)?,
        base_commit: row.get(9)?,
        copy: row.get(10)?,
        billing: row.get(11)?,
        session: row.get(12)?,
        state: State::parse(&row.get::<_, String>(13)?),
        why: row.get(14)?,
        wait_until: maybe(row.get(15)?),
        last: row.get(16)?,
        checks: kept.checks.map(|checks| {
            checks
                .into_iter()
                .map(|check| FolderCheck {
                    command: check.command,
                    ok: check.ok,
                    code: check.code,
                    ms: check.ms,
                    tail: check.tail,
                })
                .collect()
        }),
        checks_skipped: kept.skipped,
        committed: row.get(18)?,
        fetched: row.get(19)?,
        changed: kept.changed,
        error: kept.error,
        usd_micro: maybe(row.get(20)?),
        runs: row.get(21)?,
        created_at: row.get::<_, i64>(22)?.max(0) as u64,
        updated_at: row.get::<_, i64>(23)?.max(0) as u64,
        ended_at: maybe(row.get(24)?),
        session_model: row.get(25)?,
        model_set,
        way,
        plan,
        review,
        hub,
    })
}

fn save(db: &Db, record: &Record) {
    let kept = Kept {
        checks: record.checks.as_ref().map(|checks| {
            checks
                .iter()
                .map(|check| KeptCheck {
                    command: check.command.clone(),
                    ok: check.ok,
                    code: check.code,
                    ms: check.ms,
                    tail: check.tail.clone(),
                })
                .collect()
        }),
        skipped: record.checks_skipped,
        changed: record.changed,
        error: record.error.clone(),
        set: record.model_set.clone(),
        way: record.way.clone(),
        plan: record.plan.clone(),
        review: record.review.clone(),
        hub: record.hub.clone(),
    };
    let done = db.with(|c| {
        c.execute(
            &format!(
                "INSERT INTO folder_works ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                     ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)
                 ON CONFLICT (id) DO UPDATE SET folder_name = excluded.folder_name, model = excluded.model,
                     branch = excluded.branch, base = excluded.base, base_commit = excluded.base_commit,
                     copy = excluded.copy, billing = excluded.billing, session = excluded.session, state = excluded.state,
                     why = excluded.why, wait_until = excluded.wait_until, last = excluded.last, checks = excluded.checks,
                     committed = excluded.committed, fetched = excluded.fetched, usd_micro = excluded.usd_micro,
                     runs = excluded.runs, updated_at = excluded.updated_at, ended_at = excluded.ended_at,
                     session_model = excluded.session_model"
            ),
            params![
                record.id,
                record.folder,
                record.folder_name,
                record.agent,
                record.model,
                record.title,
                record.task,
                record.branch,
                record.base,
                record.base_commit,
                record.copy,
                record.billing,
                record.session,
                record.state.as_str(),
                record.why,
                record.wait_until.map(|at| at as i64),
                record.last,
                serde_json::to_string(&kept).ok(),
                record.committed,
                record.fetched,
                record.usd_micro.map(|usd| usd as i64),
                record.runs,
                record.created_at as i64,
                record.updated_at as i64,
                record.ended_at.map(|at| at as i64),
                record.session_model,
            ],
        )
    });
    if let Err(error) = done {
        tracing::warn!(target: "works", "the work {} is not kept: {error}", record.id);
    }
}

/// A work with a job going: its stop, the notes waiting for the run's end, what it is at.
pub(crate) struct Going {
    pub(crate) stop: CancellationToken,
    pub(crate) notes: Mutex<Vec<String>>,
    pub(crate) doing: Mutex<Option<FolderDoing>>,
    /// Its budget grew while it waited on the budget's question: ask the door again.
    pub(crate) nudge: tokio::sync::Notify,
    /// When the panel last heard a step of it: at most once a second.
    told_at: AtomicU64,
    /// This run may push its branch (docs/plans/projects-board.md, §5): the person said yes to the gate `publish`.
    /// For this run only, never kept: a restart forgets it.
    pub(crate) push: std::sync::atomic::AtomicBool,
}

impl Going {
    fn new() -> Arc<Going> {
        Arc::new(Going {
            stop: CancellationToken::new(),
            notes: Mutex::new(Vec::new()),
            doing: Mutex::new(Some(FolderDoing::Begins)),
            nudge: tokio::sync::Notify::new(),
            told_at: AtomicU64::new(0),
            push: std::sync::atomic::AtomicBool::new(false),
        })
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The work an event is of.
fn event_work(event: &PortEvent) -> &str {
    match event {
        PortEvent::Taken { id }
        | PortEvent::Goes { id }
        | PortEvent::Model { id, .. }
        | PortEvent::Waits { id, .. }
        | PortEvent::Budget { id, .. }
        | PortEvent::Plan { id, .. }
        | PortEvent::Signin { id, .. }
        | PortEvent::Planned { id, .. }
        | PortEvent::Ran { id, .. }
        | PortEvent::Ended { id, .. } => id,
    }
}

pub struct FolderWorks {
    me: Weak<FolderWorks>,
    pub(crate) db: Arc<Db>,
    /// `<data>/works`: a folder per work — its copy and its runs' journals.
    pub(crate) dir: PathBuf,
    pub(crate) settings: Arc<SettingsService>,
    pub(crate) claude: Arc<ClaudeCode>,
    /// The agents of the cards from MagicPlace (stage 3б).
    pub agents: agents::Agents,
    pub(crate) workspace: Arc<dyn Workspace>,
    /// Where the gateway keeps its own things: never a work folder.
    pub(crate) guarded: Vec<PathBuf>,
    events: EventBus,
    going: Mutex<HashMap<String, Arc<Going>>>,
    /// Who hears its works: the folder executor, and the system `duowave` (works/system.rs).
    listeners: RwLock<Vec<PortListener>>,
    cancel: CancellationToken,
    /// The gateway is closing: what its stop cuts is interrupted, not stopped — «Продолжить» goes on in the session.
    closing: std::sync::atomic::AtomicBool,
    /// The router's door before each run: the model and the step of the budget (app.rs). None — the folder's model
    /// and stage 3's ceiling, as before the door (tests).
    pub(crate) door: std::sync::OnceLock<WorkerDoor>,
    /// The sessions' folders already looked at for a project card: each once while the gateway runs.
    places_tried: Mutex<std::collections::HashSet<String>>,
    /// The watch rules over the events of works (works/watch): live from `start_course`.
    pub watch: Arc<watch::Watcher>,
    /// The event log's export (works/export.rs): its loop from `start_course`.
    pub export: Arc<export::Export>,
    /// The numbered logs of the works a hub began here (works/hub.rs).
    pub hubs: hub::HubLogs,
    /// When an agent's own sign-in was last opened here (ms), and what opens it in place of a terminal, in tests.
    signin_at: AtomicU64,
    /// What an agent said of its sign-in when its service refused it, by agent: the same words later are no sign-in.
    signin_refused: Mutex<HashMap<String, signin::Said>>,
    pub(crate) opens_signin: std::sync::OnceLock<signin::OpensSignin>,
}

impl FolderWorks {
    /// The works kept in the table: what went on when the gateway stopped is interrupted now — «продолжай» goes on
    /// in the same session.
    pub fn new(
        db: Arc<Db>,
        dir: PathBuf,
        guarded: Vec<PathBuf>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
    ) -> Arc<FolderWorks> {
        // The hub's works going on when the gateway stopped: their logs say so, and the hub goes on with them.
        let hubs_cut: Vec<String> = db
            .with(|c| {
                let mut statement =
                    c.prepare("SELECT id, checks FROM folder_works WHERE state IN ('working', 'waiting', 'queued')")?;
                let rows =
                    statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, kept)| {
                kept.as_deref()
                    .and_then(|text| serde_json::from_str::<Kept>(text).ok())
                    .is_some_and(|kept| kept.hub.is_some())
            })
            .map(|(id, _)| id)
            .collect();
        let cut = db
            .with(|c| {
                c.execute(
                    "UPDATE folder_works SET state = 'interrupted', ended_at = ?1, updated_at = ?1
                     WHERE state IN ('working', 'waiting', 'queued')",
                    params![now_ms() as i64],
                )
            })
            .unwrap_or(0);
        let runs = runs::interrupt_all(&db);
        if cut + runs > 0 {
            tracing::info!(target: "works", "{cut} work(s) in folders and {runs} run(s) were going on when the gateway stopped: interrupted");
        }
        let claude = Arc::new(ClaudeCode::new(settings.clone(), secrets));
        let agents = agents::Agents::new(settings.clone());
        let watch = watch::Watcher::new(&db, Some(settings.clone()));
        let export = export::Export::new(&db, settings.clone(), dir.with_file_name("course-export.json"));
        let hubs = hub::HubLogs::new(dir.clone());
        for id in &hubs_cut {
            hubs.add(id, hub::LinkEvent::Cut);
        }
        Arc::new_cyclic(|me| FolderWorks {
            me: me.clone(),
            db,
            dir,
            settings,
            claude,
            agents,
            workspace: Arc::new(GitWorkspace),
            guarded,
            events,
            going: Mutex::new(HashMap::new()),
            listeners: RwLock::new(Vec::new()),
            cancel: CancellationToken::new(),
            closing: std::sync::atomic::AtomicBool::new(false),
            door: std::sync::OnceLock::new(),
            places_tried: Mutex::new(std::collections::HashSet::new()),
            watch,
            export,
            hubs,
            signin_at: AtomicU64::new(0),
            signin_refused: Mutex::new(HashMap::new()),
            opens_signin: std::sync::OnceLock::new(),
        })
    }

    /// The course's parts of the computer: the watch rules see every event from now on and follow their settings,
    /// and the export's loop runs until the gateway closes. Once, at the computer floor's start.
    pub fn start_course(self: &Arc<Self>) {
        self.watch.follow(&self.events);
        self.db.course().watch(self.watch.clone());
        self.export.start(self.cancel.clone());
    }

    /// The router's door, from now on asked before each run.
    pub fn attach_door(&self, door: WorkerDoor) {
        let _ = self.door.set(door);
    }

    /// The cleaning: now, then every six hours — works older than a month with their journals; copies a week after
    /// their last run.
    pub fn start_cleaning(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let cancel = self.cancel.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(CLEAN_EVERY);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => match me.upgrade() {
                        Some(works) => works.clean(now_ms()).await,
                        None => break,
                    },
                }
            }
        });
    }

    /// Stops every job: its agent ends its turn and what it did is handed over (the gateway is closing). The works are
    /// interrupted, as a restart leaves them; the talk's records learn it at the next start.
    pub fn stop_all(&self) {
        self.closing.store(true, Ordering::Relaxed);
        self.cancel.cancel();
        for going in locked(&self.going).values() {
            going.stop.cancel();
        }
    }

    pub(crate) fn closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    pub(crate) fn tell(&self, event: PortEvent) {
        // A work a hub began: its log, for the hub; nobody here hears it — no deal, no question, no course event.
        let record = self.record(event_work(&event)).filter(|record| record.hub.is_some());
        if let Some(record) = record {
            let event = self.link_event(&record, event);
            self.hubs.add(&record.id, event);
            return;
        }
        let listeners = self.listeners.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for listener in listeners {
            listener(event.clone());
        }
    }

    /// The panel hears a run change: begun, a step (at most once a second), ended.
    pub(crate) fn told(&self, id: &str, run: u32, change: &str) {
        if change == "step" {
            let Some(going) = locked(&self.going).get(id).cloned() else { return };
            let now = now_ms();
            let last = going.told_at.load(Ordering::Relaxed);
            if now.saturating_sub(last) < 1000 {
                return;
            }
            going.told_at.store(now, Ordering::Relaxed);
        }
        self.events.emit(GatewayEvent::WorksRun { work: id.to_string(), run, change: change.to_string() });
    }

    /// Where Claude Code's program is now: the path the panel set, else `claude` on the search path.
    pub fn claude_program(&self) -> Option<std::path::PathBuf> {
        self.claude.program()
    }

    /// A work system's program (works/plugs/command.rs): the path set in the panel for its id, else its name on the
    /// search path — as an agent's is. `search` off (tests): only the path set.
    pub fn program_of(&self, id: &str, name: &str, search: bool) -> Option<PathBuf> {
        let paths = self.settings.get(&crate::settings::definitions::HARNESS_PATHS, None).unwrap_or_default();
        let set = paths.get(id).map(String::as_str).filter(|path| !path.trim().is_empty());
        match set {
            Some(path) => harness::find_program(path),
            None if search => harness::find_program(name),
            None => None,
        }
    }

    /// The work folders' paths now.
    pub fn folder_paths(&self) -> Vec<String> {
        folders::list(&self.settings).into_iter().map(|folder| folder.path).collect()
    }

    /// An agent by its id: Claude Code, built in, or one of a card from MagicPlace.
    pub fn harness(&self, agent: &str) -> Option<Arc<dyn Harness>> {
        match agent {
            CLAUDE_CODE => Some(self.claude.clone() as Arc<dyn Harness>),
            other => self.agents.get(other).map(|agent| agent as Arc<dyn Harness>),
        }
    }

    /// Every agent there is: Claude Code first, then the cards.
    pub fn harnesses(&self) -> Vec<Arc<dyn Harness>> {
        let mut all = vec![self.claude.clone() as Arc<dyn Harness>];
        all.extend(self.agents.list().into_iter().map(|agent| agent as Arc<dyn Harness>));
        all
    }

    /// The programs a person turned off in «Программы с ИИ» (router/who.rs).
    fn turned_off(&self) -> std::collections::BTreeSet<String> {
        self.settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default().off
    }

    /// The newest works, at most `limit`.
    pub fn records(&self, limit: usize) -> Vec<Record> {
        self.db
            .with(|c| {
                let mut statement =
                    c.prepare(&format!("SELECT {COLUMNS} FROM folder_works ORDER BY created_at DESC LIMIT ?1"))?;
                let rows = statement.query_map(params![limit as i64], record_of)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default()
    }

    pub fn record(&self, id: &str) -> Option<Record> {
        self.db
            .with(|c| {
                c.query_row(&format!("SELECT {COLUMNS} FROM folder_works WHERE id = ?1"), params![id], record_of)
                    .optional()
            })
            .ok()
            .flatten()
    }

    pub(crate) fn keep(&self, record: &mut Record) {
        record.updated_at = now_ms();
        // A hub's mark changes only by its letters (`set_word`): a copy the runner held while it waited keeps the new.
        if record.hub.is_some() {
            if let Some(mark) = self.record(&record.id).and_then(|kept| kept.hub) {
                record.hub = Some(mark);
            }
        }
        save(&self.db, record);
    }

    /// The hub's door said again of its work (with «добавить»): asked before its next run.
    pub fn set_word(&self, id: &str, word: hub::Word) {
        let Some(mut record) = self.record(id) else { return };
        let Some(mark) = record.hub.as_mut() else { return };
        mark.word = Some(word);
        record.updated_at = now_ms();
        save(&self.db, &record);
    }

    /// The branches the other works of a folder took.
    async fn taken_branches(&self, folder: &str, but: &str) -> Vec<String> {
        self.db
            .with(|c| {
                let mut statement = c.prepare("SELECT branch FROM folder_works WHERE folder = ?1 AND id != ?2")?;
                let rows = statement.query_map(params![folder, but], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default()
    }

    /// Where the works' folders are: `<data>/works`.
    pub fn root(&self) -> &std::path::Path {
        &self.dir
    }

    /// The work's folder: `<data>/works/<id>`.
    pub fn folder_of(&self, id: &str) -> PathBuf {
        runs::folder_of(&self.dir, id)
    }

    pub fn copy_of(&self, id: &str) -> PathBuf {
        self.folder_of(id).join("copy")
    }

    pub(crate) fn going_of(&self, id: &str) -> Option<Arc<Going>> {
        locked(&self.going).get(id).cloned()
    }

    /// A job for a work: its first prompt and what it is; the job goes on its own task.
    fn spawn(&self, id: &str, first: String, what: What, resume: String) -> Result<(), String> {
        self.spawn_with(id, first, what, resume, false)
    }

    /// The same; `push` — this run may push its branch (the yes to the gate `publish`).
    fn spawn_with(&self, id: &str, first: String, what: What, resume: String, push: bool) -> Result<(), String> {
        let me = self.me.upgrade().ok_or("the helper is closing")?;
        let handle = tokio::runtime::Handle::try_current().map_err(|_| "no runtime for a work")?;
        let going = Going::new();
        going.push.store(push, Ordering::Relaxed);
        {
            let mut all = locked(&self.going);
            if all.contains_key(id) {
                return Err("the work goes on already".into());
            }
            all.insert(id.to_string(), going.clone());
        }
        let id = id.to_string();
        handle.spawn(async move {
            me.clone().job(&id, first, what, resume, going).await;
            locked(&me.going).remove(&id);
        });
        Ok(())
    }

    /// Old works with their journals; copies a week after their last run.
    async fn clean(&self, now: u64) {
        let old: Vec<(String, Option<i64>, Option<String>)> = self
            .db
            .with(|c| {
                let mut statement = c.prepare(
                    "SELECT id, ended_at, copy FROM folder_works WHERE ended_at IS NOT NULL AND state NOT IN ('working', 'waiting')",
                )?;
                let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default();
        for (id, ended, copy) in old {
            if self.going_of(&id).is_some() {
                continue;
            }
            let ended = ended.unwrap_or(0).max(0) as u64;
            if now.saturating_sub(ended) > KEPT_MS {
                let _ = tokio::fs::remove_dir_all(self.folder_of(&id)).await;
                self.hubs.forget(&id);
                let _ = self.db.with(|c| {
                    c.execute("DELETE FROM work_runs WHERE work = ?1", params![id])?;
                    c.execute("DELETE FROM folder_works WHERE id = ?1", params![id])
                });
            } else if copy.is_some() && now.saturating_sub(ended) > COPY_KEPT_MS {
                let _ = tokio::fs::remove_dir_all(self.copy_of(&id)).await;
                if let Some(mut record) = self.record(&id) {
                    record.copy = None;
                    self.keep(&mut record);
                }
            }
        }
    }

    /// A fresh id: `w` and eight hex digits.
    fn new_id(&self) -> String {
        loop {
            let id = format!("w{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
            if self.record(&id).is_none() {
                return id;
            }
        }
    }

    /// An event of a hub's work as its log keeps it.
    fn link_event(&self, record: &Record, event: PortEvent) -> hub::LinkEvent {
        use crate::helpers::remote_works::{end_word, RunSpent};
        match event {
            PortEvent::Taken { .. } => hub::LinkEvent::Taken,
            PortEvent::Model { provider, model, .. } => hub::LinkEvent::Model { provider, model },
            PortEvent::Waits { until, agent, .. } => hub::LinkEvent::Waits { until, agent, signin: false },
            PortEvent::Goes { .. } => hub::LinkEvent::Goes,
            PortEvent::Budget { deal, .. } => {
                hub::LinkEvent::Budget { budget: deal.budget, scope: deal.scope, spent: deal.spent, step: deal.step }
            }
            PortEvent::Plan { plan, .. } => hub::LinkEvent::Plan { plan },
            // As a wait: a hub of an older version knows no other word for it.
            PortEvent::Signin { agent, .. } => hub::LinkEvent::Waits { until: None, agent, signin: true },
            PortEvent::Planned { entries, .. } => hub::LinkEvent::Planned { entries },
            PortEvent::Ran { n, spent, .. } => hub::LinkEvent::Ran { run: n, spent: RunSpent::of(&spent) },
            PortEvent::Ended { end, .. } => hub::LinkEvent::Ended {
                end: end_word(end).to_string(),
                told: self.told_of(record),
                changes: self.changes_of(&record.id),
            },
        }
    }

    /// What a hub's work changed, for its end: the files with their lines, and whether its folder has a remote.
    pub fn changes_of(&self, id: &str) -> crate::helpers::remote_works::Changes {
        crate::helpers::remote_works::Changes {
            counts: WorksPort::changed_counts(self, id),
            files: WorksPort::changed_files(self, id),
            remote: WorksPort::has_remote(self, id),
        }
    }

    /// The hub's work by its id: none when it is not one, or another hub's.
    pub fn hub_record(&self, hub: &str, id: &str) -> Option<Record> {
        self.record(id).filter(|record| record.hub.as_ref().is_some_and(|mark| mark.hub == hub))
    }

    /// A work a hub begins here, by the id the hub chose and with its door's word. A start sent again (the hub did not
    /// hear the answer) begins nothing new; an id taken by another work is refused.
    pub fn start_for_hub(
        &self,
        hub: &str,
        start: crate::helpers::remote_works::StartLetter,
        word: Option<hub::Word>,
    ) -> Result<(), String> {
        let valid = start.id.len() <= 40
            && !start.id.is_empty()
            && start.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid {
            return Err("a work's id is letters and digits".into());
        }
        if let Some(known) = self.record(&start.id) {
            return match known.hub {
                Some(mark) if mark.hub == hub => Ok(()),
                _ => Err("the id is taken".into()),
            };
        }
        let mark = hub::HubMark { hub: hub.to_string(), word, resume: start.resume.clone() };
        let id = start.id.clone();
        self.begin(id, start.start(), Some(mark)).map(|_| ())
    }

    /// A new work: its record, then its job. `hub` — a hub began it, with this id.
    fn begin(&self, id: String, start: FolderStart, hub: Option<hub::HubMark>) -> Result<String, String> {
        let folder = folders::get(&self.settings, &start.folder).ok_or("no such work folder")?;
        // The work's ask, else its folder's, else the seat «Исполнитель» (router_seats), else Claude Code.
        let seat = self.settings.get(&ROUTER_SEATS, None).unwrap_or_default().worker;
        let off = self.turned_off();
        let (agent, model) = crate::router::seats::worker_of(
            (start.agent.as_deref(), start.model.as_deref()),
            (folder.agent.as_deref(), folder.model.as_deref()),
            &seat,
            |agent| self.harness(agent).is_some() && !off.contains(agent),
        );
        if self.harness(&agent).is_none() || off.contains(&agent) {
            return Err(format!("no agent {agent}"));
        }
        // The set (router/sets.rs, stage 5 of docs/plans/work-systems.md): one chosen for this work gives the model
        // unless the work names one; the folder's set and the home's only give a model nobody named.
        let sets = self.settings.get(&crate::router::sets::WORK_SETS, None).unwrap_or_default();
        let set_id =
            crate::router::sets::chosen(start.set.as_deref(), folder.set.as_deref(), &sets).map(str::to_string);
        let by_set = set_id
            .as_deref()
            .and_then(|id| crate::router::sets::find(&sets, id))
            .and_then(|set| crate::router::sets::model_of(&set, &agent, crate::router::sets::Tier::Mid));
        let chosen_here = start.set.is_some() && start.model.is_none();
        let (model, model_set) = match by_set {
            Some(by_set) if chosen_here || model.is_none() => (Some(by_set), set_id),
            _ => (model, None),
        };
        let now = now_ms();
        let mut record = Record {
            id,
            folder: folder.id.clone(),
            folder_name: folder.name.clone(),
            agent,
            model,
            title: start.title.clone(),
            task: start.task.clone(),
            branch: format!("duowave/{}", git::slug(&start.title)),
            base: None,
            base_commit: None,
            copy: None,
            billing: None,
            session: None,
            state: State::Working,
            why: None,
            wait_until: None,
            last: None,
            checks: None,
            checks_skipped: false,
            committed: false,
            fetched: false,
            changed: false,
            error: None,
            usd_micro: None,
            runs: 0,
            created_at: now,
            updated_at: now,
            ended_at: None,
            session_model: None,
            model_set,
            way: ways::parse(start.way.as_deref()).map(str::to_string),
            plan: None,
            review: None,
            hub,
        };
        self.keep(&mut record);
        folders::used(&self.settings, &folder.id, now);
        self.spawn(&record.id, start.task, What::Work, start.resume)?;
        tracing::info!(target: "works", "work {} began in the folder {} with {}", record.id, folder.id, record.agent);
        Ok(record.id)
    }

    /// What the record tells of its end.
    /// An agent's name; its id when it is gone.
    fn title_of(&self, agent: &str) -> String {
        self.harness(agent).map(|harness| harness.title()).unwrap_or_else(|| agent.to_string())
    }

    pub(crate) fn told_of(&self, record: &Record) -> FolderTold {
        FolderTold {
            folder: record.folder_name.clone(),
            agent: self.title_of(&record.agent),
            branch: record.branch.clone(),
            fetched: record.fetched,
            changed: record.changed,
            checks: record.checks.clone().unwrap_or_default(),
            checks_skipped: record.checks_skipped,
            usd_micro: record.usd_micro,
            billing: record.billing.clone(),
            last: record.last.clone(),
            why: record.why.as_deref().and_then(FolderWhy::parse),
            error: record.error.clone(),
            review: record.review.clone(),
        }
    }
}

impl WorksPort for FolderWorks {
    fn folder_name(&self, folder: &str) -> Option<String> {
        folders::tied(&self.settings, home().as_deref(), folder).map(|folder| folder.name)
    }

    fn folders(&self) -> Vec<(String, String)> {
        folders::offered(&self.settings).into_iter().map(|folder| (folder.id, folder.name)).collect()
    }

    fn agents(&self) -> Vec<(String, String)> {
        // One turned off in «Программы с ИИ» is offered to nobody.
        let off = self.turned_off();
        self.harnesses()
            .into_iter()
            .map(|agent| (agent.id(), agent.title()))
            .filter(|(id, _)| !off.contains(id))
            .collect()
    }

    fn turned_off(&self) -> Vec<(String, String)> {
        let off = FolderWorks::turned_off(self);
        self.harnesses()
            .into_iter()
            .map(|agent| (agent.id(), agent.title()))
            .filter(|(id, _)| off.contains(id))
            .collect()
    }

    fn start(&self, start: FolderStart) -> Result<String, String> {
        self.begin(self.new_id(), start, None)
    }

    fn add(&self, id: &str, text: &str) -> bool {
        let Some(going) = self.going_of(id) else { return false };
        locked(&going.notes).push(text.trim().to_string());
        true
    }

    fn can_again(&self, id: &str) -> Result<String, String> {
        let record = self.record(id).ok_or("no such work")?;
        folders::get(&self.settings, &record.folder).ok_or("its folder is gone")?;
        Ok(record.title)
    }

    fn again(&self, id: &str, text: &str, resume: &str) -> Result<(), String> {
        if self.add(id, text) {
            return Ok(());
        }
        let mut record = self.record(id).ok_or("no such work")?;
        folders::get(&self.settings, &record.folder).ok_or("its folder is gone")?;
        // After a cut — a restart, a stop, a limit — it is a continuation; otherwise words added after the end.
        let cut = matches!(record.state, State::Interrupted | State::Stopped | State::Waiting) || text == resume;
        let what = if cut { What::Resume } else { What::Note };
        record.state = State::Working;
        record.why = None;
        record.error = None;
        record.wait_until = None;
        record.ended_at = None;
        self.keep(&mut record);
        self.spawn(id, text.to_string(), what, resume.to_string())
    }

    fn doing(&self, id: &str) -> Option<FolderDoing> {
        self.going_of(id).and_then(|going| locked(&going.doing).clone())
    }

    fn stop(&self, id: &str) -> bool {
        match self.going_of(id) {
            Some(going) => {
                going.stop.cancel();
                true
            }
            None => false,
        }
    }

    fn nudge(&self, id: &str) -> bool {
        match self.going_of(id) {
            Some(going) => {
                going.nudge.notify_one();
                true
            }
            None => false,
        }
    }

    fn open_signin(&self, id: &str) -> bool {
        let Some((record, me)) = self.record(id).zip(self.me.upgrade()) else { return false };
        // Whether there is a sign-in to open is known at once; the terminal opens on its own.
        if self.harness(&record.agent).and_then(|harness| harness.signin()).is_none() {
            return false;
        }
        let id = id.to_string();
        tokio::spawn(async move {
            let Err(why) = me.open_signin_of(&record.agent).await else { return };
            tracing::warn!(target: "works", "{}: its sign-in did not open: {why}", record.agent);
            // The work still waits for it: the person is asked again.
            let waits = me.going_of(&id).is_some_and(|going| *locked(&going.doing) == Some(FolderDoing::WaitsSignin));
            if let Some(harness) = me.harness(&record.agent).filter(|_| waits) {
                me.tell(PortEvent::Signin { id, agent: harness.title() });
            }
        });
        true
    }

    fn told(&self, id: &str) -> Option<FolderTold> {
        self.record(id).map(|record| self.told_of(&record))
    }

    fn dealt(&self, id: &str, n: u32, deal: i64) {
        runs::dealt(&self.db, id, n, deal);
    }

    fn listen(&self, listener: PortListener) {
        self.listeners.write().unwrap_or_else(|poisoned| poisoned.into_inner()).push(listener);
    }

    fn cheaper(&self, id: &str) -> Option<String> {
        use crate::router::sets;
        let record = self.record(id)?;
        let all = self.settings.get(&sets::WORK_SETS, None).unwrap_or_default();
        let next = sets::cheaper(record.model_set.as_deref().unwrap_or(sets::USUAL))?;
        let model = sets::model_of(&sets::find(&all, next)?, &record.agent, sets::Tier::Mid)?;
        (record.model.as_deref() != Some(model.as_str())).then(|| next.to_string())
    }

    fn switch_set(&self, id: &str, set: &str) -> Result<(), String> {
        use crate::router::sets;
        let mut record = self.record(id).ok_or("no such work")?;
        let all = self.settings.get(&sets::WORK_SETS, None).unwrap_or_default();
        let found = sets::find(&all, set).ok_or("no such set")?;
        let model = sets::model_of(&found, &record.agent, sets::Tier::Mid).ok_or("the set does not reach its agent")?;
        record.model = Some(model);
        record.model_set = Some(set.to_string());
        self.keep(&mut record);
        tracing::info!(target: "works", "work {id}: the set {set}, the model {:?}", record.model);
        // A work held by a limit goes on now, on the set's model, in a new session.
        WorksPort::nudge(self, id);
        Ok(())
    }

    fn folder_of(&self, id: &str) -> Option<String> {
        self.record(id).map(|record| record.folder)
    }

    fn agent_of(&self, id: &str) -> Option<(String, String)> {
        let agent = self.record(id)?.agent;
        Some((agent.clone(), self.title_of(&agent)))
    }

    /// A work's changed files: in its copy, the commits since its base and what is changed now; with the copy gone,
    /// its branch in the folder against the base. A work folder's id: what `git status` shows there now.
    fn changed_counts(&self, id: &str) -> Vec<(String, u32, u32)> {
        let Some(record) = self.record(id) else { return Vec::new() };
        let Some(base) = record.base_commit.as_deref().filter(|base| !base.is_empty()) else { return Vec::new() };
        if let Some(copy) = record.copy.as_deref().map(std::path::Path::new).filter(|copy| copy.exists()) {
            return git::changed_counts(copy, base, "HEAD");
        }
        let Some(folder) = folders::get(&self.settings, &record.folder) else { return Vec::new() };
        git::changed_counts(std::path::Path::new(&folder.path), base, &record.branch)
    }

    fn has_remote(&self, id: &str) -> bool {
        let Some(record) = self.record(id) else { return false };
        folders::get(&self.settings, &record.folder)
            .is_some_and(|folder| git::has_remote(std::path::Path::new(&folder.path)))
    }

    fn again_pushing(&self, id: &str, text: &str) -> Result<(), String> {
        if self.going_of(id).is_some() {
            return Err("the work goes on".into());
        }
        let mut record = self.record(id).ok_or("no such work")?;
        folders::get(&self.settings, &record.folder).ok_or("its folder is gone")?;
        record.state = State::Working;
        record.why = None;
        record.error = None;
        record.wait_until = None;
        record.ended_at = None;
        self.keep(&mut record);
        self.spawn_with(id, text.to_string(), What::Note, String::new(), true)
    }

    fn changed_files(&self, id: &str) -> Vec<String> {
        if let Some(record) = self.record(id) {
            let base = record.base_commit.as_deref();
            if let Some(copy) = record.copy.as_deref().map(std::path::Path::new).filter(|copy| copy.exists()) {
                return git::changed_files(copy, base, "HEAD", true);
            }
            let Some(folder) = folders::get(&self.settings, &record.folder) else { return Vec::new() };
            return git::changed_files(std::path::Path::new(&folder.path), base, &record.branch, false);
        }
        match folders::get(&self.settings, id) {
            Some(folder) => git::changed_files(std::path::Path::new(&folder.path), None, "HEAD", true),
            None => Vec::new(),
        }
    }

    fn other_names(&self) -> Vec<(String, String)> {
        folders::offered(&self.settings)
            .into_iter()
            .flat_map(|folder| folder.names.into_iter().map(move |name| (folder.id.clone(), name)))
            .collect()
    }

    fn is_found(&self, folder: &str) -> bool {
        folders::get(&self.settings, folder).is_some_and(|folder| folder.found && !folder.hidden)
    }

    fn confirm(&self, folder: &str, yes: bool) -> bool {
        folders::confirm(&self.settings, folder, yes).is_ok()
    }

    /// Project cards of the folders sessions run in (step 2 of docs/plans/works-context.md): checked on disk beside
    /// the poll, never in its way.
    fn seen_places(&self, places: Vec<String>) {
        let known = folders::list(&self.settings);
        let mut tried = locked(&self.places_tried);
        let new: Vec<String> = places
            .into_iter()
            .filter(|place| {
                !known.iter().any(|folder| std::path::Path::new(&folder.path) == std::path::Path::new(place))
            })
            .filter(|place| tried.insert(place.clone()))
            .collect();
        drop(tried);
        if new.is_empty() {
            return;
        }
        let settings = self.settings.clone();
        let guarded = folders::Guarded { data: self.guarded.clone(), home: home() };
        tokio::spawn(async move {
            folders::find(&settings, &guarded, &new).await;
        });
    }
}

/// The home folder of this computer, for the folders' checks.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

#[cfg(test)]
mod tests;
