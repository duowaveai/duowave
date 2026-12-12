//! The workshop (docs/plans/plugins.md, «Мастерская», stage 6): a plugin or a theme is written in a draft, checked in a
//! sandbox and installed as a new version beside the old one — by the agent in the panel, by Claude Code through the
//! gateway's MCP server, or by hand with `duowave plugin`.
//!
//! - **Drafts** live in `DATA_DIR/packages-dev/<id>/` (PLUGINS_CONFIG `dev_dir`): the same files as a package, only
//!   plain paths inside it, nothing a browser would run in `assets/`. A built-in or a catalog's package is not edited:
//!   its copy of one's own is («Сделать свою копию»).
//! - **The sandbox** runs the draft's code in QuickJS as the host would, with a stand-in `host`: `kv` in memory (kept
//!   per draft between runs), speech written down instead of said, the network only to the manifest's hosts (the same
//!   checks as a plugin that is on). «Проверить» reads the manifest and loads the code; «Запустить» calls a function;
//!   «Прогнать фразу» matches a phrase the way the router does and shows what the station would get.
//! - **Installing** checks the draft first, puts it into PACKAGES_DIR as a new version (one taken already — the next
//!   patch) and reloads the plugin: the new version starts beside the old one, and if it does not, the old one stays.
//!   The first install and new rights or hosts wait for the admin's «ок» in the panel (`approve`): the agent and voice
//!   cannot give it.

pub mod activity;
pub mod agent;
/// An agent's calls at the bench for a DuoWave task: the draft tied to the work (stage 3 of
/// docs/plans/agent-first-decisions.md).
pub mod bench;
/// The computer's agents that can build at the bench (`BenchSource`).
pub mod builders;
pub mod cli;
/// What the builder is told of the home: the theme, the neighbours on the desk, the taste (docs/plans/widgets-apps.md).
pub mod home;
pub mod make;
pub mod meta;
pub mod openapi;
pub mod routes;
pub mod sandbox;
/// The workshop's drafts as works of the talk (was talk/workshop.rs): the talk runs them through its `Executor`.
pub mod talk_work;
pub mod templates;
pub mod welcome;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use serde_json::{Map, Value};

use super::controller::{PackageView, PluginHost};
use super::history::{Author, History, RecordKind, StepMeta, Who};
use super::manifest::{self, Budget, PackageKind, Permission};
use super::registry::{self, Origin};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::platform::http::ApiError;

pub use home::HomeLook;
pub use make::{request_of, Made, Request};
pub use meta::{DraftMeta, Face, Need, Stage};
pub use sandbox::{CheckReport, PhraseReport, RunReport, Trying};

/// The fence of the apps with a program of their own (docs/plans/feed.md, stage 2): there is no sandbox for their
/// processes, so they come only from the signed catalog or from the terminal; a draft by voice stays a plugin on JS.
const APP_NOT_A_DRAFT: &str = "Приложение со своей программой (process, node) из мастерской не ставится: только из \
     подписанного каталога или из терминала (duowave plugin install). Черновик — плагин на JS.";

/// Who hears a draft's card change (its stage): the station that asked says «Готово» (voice.rs).
pub type CardFollower = Arc<dyn Fn(&str, &DraftMeta) + Send + Sync>;

/// Who hears the agent's work on a draft move: a run began, it took in the notes, it ended.
pub type WorkFollower = Arc<dyn Fn(&str, &activity::Moment) + Send + Sync>;

/// A file of a draft at most this big; the whole draft at most this.
const MAX_FILE: u64 = 1024 * 1024;
const MAX_DRAFT: u64 = 8 * 1024 * 1024;
/// How many versions of a package of one's own stay on disk after an install: the new one and the one before — the
/// older ones are in the history (docs/plans/package-history.md, decision 15) and come back from there.
const KEPT_VERSIONS: usize = 2;
/// The longest trial on the gateway, minutes.
const MAX_TRIAL_MINUTES: u32 = 60;
/// Files of a draft at its root; anything else lives under `assets/`.
const ROOT_FILES: &[&str] = &[
    "manifest.json",
    "backend.js",
    "panel.js",
    "panel.css",
    crate::plugins::app_window::FILE,
    "README.md",
    "SKILL.md",
    sandbox::EXAMPLES,
];
/// What `assets/` may not hold: anything a browser runs on the panel's origin.
const REFUSED: &[&str] = &["svg", "svgz", "html", "htm", "xhtml", "xml", "js", "mjs"];

/// A draft's windows to preview: the addresses of its panel part and of its HTML window, whichever it has.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Preview {
    pub module: Option<String>,
    pub styles: Option<String>,
    pub window: Option<String>,
}

/// A path inside a draft, checked: plain names, a root file or one under `assets/`.
pub fn draft_path(path: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = path.trim().trim_start_matches("./").split('/').collect();
    let plain = |part: &&str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.len() <= 80
            && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if parts.is_empty() || parts.len() > 4 || !parts.iter().all(plain) {
        return Err(crate::tr!(
            "«{path}»: путь из латинских букв, цифр, «.», «_», «-», до четырёх частей",
            path = path
        ));
    }
    match parts.as_slice() {
        [file] if ROOT_FILES.contains(file) => Ok(PathBuf::from(file)),
        [file] => Err(crate::tr!(
            "«{file}»: в корне черновика только {root_files}; остальное — в assets/",
            file = file,
            root_files = ROOT_FILES.join(", ")
        )),
        ["assets", rest @ ..] => {
            let extension = rest.last().and_then(|name| name.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
            if extension.as_deref().is_some_and(|extension| REFUSED.contains(&extension)) {
                return Err(crate::tr!(
                    "«{path}»: в assets/ нельзя то, что браузер запустит (SVG, HTML, скрипты)",
                    path = path
                ));
            }
            Ok(parts.iter().collect())
        }
        _ => Err(crate::tr!("«{path}»: вне assets/ папок нет", path = path)),
    }
}

/// A file of a draft, for the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileView {
    pub path: String,
    pub size: u64,
}

/// A draft as the panel and the agent see it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    pub id: String,
    pub kind: Option<PackageKind>,
    pub title: Option<String>,
    pub version: Option<String>,
    pub files: Vec<FileView>,
    /// The manifest's problems, if it does not read.
    pub problems: Vec<String>,
    /// The version installed now, if any; and where the installed package came from.
    pub installed: Option<String>,
    pub origin: Option<Origin>,
    /// A trial of the draft running on the gateway now («Проба на колонке»), if any.
    pub trial: Option<Trial>,
    /// Who asked, its face, where it is (docs/plans/voice-creation.md).
    pub meta: DraftMeta,
    /// The settings it needs, plain and private, without values; none while the manifest does not read.
    pub needs: Vec<Need>,
    /// «Готово: виджет «…». Ему нужен ключ Todoist. Примерите — или сразу на стол?» — from its manifest.
    pub ready_line: Option<String>,
    /// The project whose chat asked for it (its talk's work names it): it lands on that project's desk
    /// (docs/plans/widgets-apps.md, stage 2). None — the person's own desk.
    pub project: Option<String>,
}

/// A trial: the draft installed for a while in place of the installed version (or of nothing), then taken back unless
/// the admin keeps it. Kept in `<dev_dir>/.trials/<id>.json`, so a restart still takes it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    /// The version the trial put on the gateway.
    pub version: String,
    /// The version it stands in for; None — the package was not installed and goes after the trial.
    pub previous: Option<String>,
    /// Whether the plugin was on before: a trial switches it on and back off.
    pub was_enabled: bool,
    /// When it ends, RFC 3339.
    pub until: String,
}

/// What «Поставить» would do, shown before it does: versions, rights and hosts that change, what the draft gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    pub kind: PackageKind,
    pub title: String,
    /// The version installed now; None — the first install.
    pub from: Option<String>,
    /// The version the draft will get: its own, or the next patch when that one is taken.
    pub to: String,
    pub first: bool,
    /// Rights it asks for that the installed version did not; and those it no longer asks for. Hosts apart.
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub hosts_added: Vec<String>,
    pub hosts_removed: Vec<String>,
    /// Rights and hosts it keeps from the installed version.
    pub kept: Vec<String>,
    pub budget: Budget,
    /// Phrase templates and tool names the draft gives.
    pub phrases: Vec<String>,
    pub tools: Vec<String>,
    /// Whether the installed plugin is on: a new version of one that is off stays off.
    pub enabled: bool,
    /// Older versions that stay on the gateway for a rollback; how many are kept in all.
    pub kept_versions: usize,
}

/// What the admin is asked before an install: the first one, or one with new rights or hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub first: bool,
    /// The rights it asks for that the installed version did not (all of them, the first time).
    pub permissions: Vec<String>,
    pub hosts: Vec<String>,
    pub budget: Budget,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub installed: bool,
    pub version: Option<String>,
    /// Set when it waits for the admin's «ок» in the panel.
    pub needs_approval: Option<Approval>,
    pub message: String,
    pub package: Option<PackageView>,
    /// Put in, but it did not turn on: why, in the gateway's words (another app gives one of its tools…). The chat
    /// says so and never calls it on the desk (the hand check of 13.12: «✓ On the desk» of an app that was off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
}

/// A draft's store in the sandbox.
type DraftStore = Arc<Mutex<Map<String, Value>>>;

pub struct Workshop {
    dir: PathBuf,
    host: Arc<PluginHost>,
    handle: Option<tokio::runtime::Handle>,
    /// The sandbox's `kv` per draft, kept between runs (gone at a restart).
    kv: Mutex<HashMap<String, DraftStore>>,
    /// One install at a time.
    installing: tokio::sync::Mutex<()>,
    /// Previews of drafts' panel parts (docs/plans/desk.md, stage 5): a token → the draft, until when. A module is
    /// imported without the session's key, so the token in its address is what lets it through.
    previews: Mutex<HashMap<String, (String, std::time::Instant)>>,
    /// What the agent does on each draft, whoever started it (docs/plans/desk.md, «Делаю виджет»).
    activity: Arc<activity::Activity>,
    /// The apps' history (docs/plans/package-history.md): each finished piece of work on a draft is a step of it.
    history: std::sync::OnceLock<Arc<History>>,
    /// The bus: a draft's card that changes is told the panel (`workshop.changed` with the draft and its change).
    events: OnceLock<EventBus>,
    /// Who hears a card change besides the panel.
    card_followers: Mutex<Vec<CardFollower>>,
    /// Who hears the agent's work move besides the cards.
    work_followers: Mutex<Vec<WorkFollower>>,
    /// Itself, for the check after a run (it runs on its own task).
    me: OnceLock<std::sync::Weak<Workshop>>,
    /// «Мозг», for the agent's work in the background (make.rs).
    dialog: OnceLock<Arc<crate::dialog::DialogService>>,
    /// This gateway hears MIDI keyboards (src/midi): a teacher for one is made only where it can work (make.rs).
    midi: std::sync::atomic::AtomicBool,
    /// Whether the home folder is this computer's (not the station's own gateway): an album of its photos is made here.
    folders: std::sync::atomic::AtomicBool,
    /// The home's devices (src/home/turbo_devices.rs): a keyboard or a folder at a Турбо is the home's too
    /// (docs/plans/turbo-devices.md) — a teacher is made for it, a sleeping one said so.
    house: OnceLock<std::sync::Weak<dyn crate::bus::providers::devices::House>>,
    /// The parts of the kit a draft's card named and the kit lacks, written once a draft (`kit.missing`).
    kit_told: Mutex<HashSet<(String, String)>>,
    /// The look each draft's card was last written with (`look.made`): written again only when it changes.
    looks_told: Mutex<HashMap<(String, String), Option<Value>>>,
    /// The home as its builder is told of it: the theme and the desk of whoever asked (home.rs; read by the gateway).
    home_look: OnceLock<Arc<dyn HomeLook>>,
    /// The builds' own keys (docs/plans/widgets-apps.md, §10): a key's id → the draft it may build. Such a key reaches
    /// the bench for that draft only.
    build_keys: Mutex<HashMap<String, String>>,
    /// The bench's address as builders reach it (`/mcp/workshop` on the address the server listens on).
    bench_url: Mutex<Option<String>>,
    /// Drafts whose new version the full mode put on the desk just now: their end is told as done (talk_work.rs).
    updated_at_once: Mutex<HashSet<String>>,
    /// The home's MCP connections as builders are told of them (`docs` «connections», the check's `net:` line).
    connections: OnceLock<Connections>,
    /// The home's skills (docs/plans/agent-first.md, §8): listed in the builder's prompt, read with `docs` «skill».
    skills: OnceLock<Arc<crate::agent_skills::SkillStore>>,
    /// The talk, whose works an agent's bench calls belong to (bench.rs).
    talk: OnceLock<std::sync::Weak<crate::talk::TalkLayer>>,
    /// Which work an agent's bench call is for, by its task (bench.rs).
    tasks: OnceLock<Arc<dyn bench::BenchTasks>>,
    /// The runs of agents' works on drafts at the bench, by the draft (bench.rs): the tile and the plaque follow them.
    agent_runs: Mutex<HashMap<String, bench::AgentRun>>,
}

/// The home's MCP connections as builders are told of them, read when asked (the gateway's MCP service).
pub type Connections = Arc<dyn Fn() -> Vec<crate::mcp::mcp_service::BuilderConnection> + Send + Sync>;

/// How long a preview's address works.
const PREVIEW_FOR: std::time::Duration = std::time::Duration::from_secs(15 * 60);

fn walk(root: &Path, at: &Path, files: &mut Vec<FileView>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(root, &path, files),
            Ok(kind) if kind.is_file() => {
                let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                files.push(FileView { path: relative, size: entry.metadata().map(|meta| meta.len()).unwrap_or(0) });
            }
            _ => {}
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

impl Workshop {
    pub fn new(dir: PathBuf, host: Arc<PluginHost>) -> Arc<Workshop> {
        let workshop = Arc::new(Workshop {
            dir,
            host,
            handle: tokio::runtime::Handle::try_current().ok(),
            kv: Mutex::new(HashMap::new()),
            installing: tokio::sync::Mutex::new(()),
            previews: Mutex::new(HashMap::new()),
            activity: Arc::new(activity::Activity::default()),
            history: std::sync::OnceLock::new(),
            events: OnceLock::new(),
            card_followers: Mutex::new(Vec::new()),
            work_followers: Mutex::new(Vec::new()),
            me: OnceLock::new(),
            dialog: OnceLock::new(),
            midi: std::sync::atomic::AtomicBool::new(false),
            folders: std::sync::atomic::AtomicBool::new(true),
            house: OnceLock::new(),
            kit_told: Mutex::new(HashSet::new()),
            looks_told: Mutex::new(HashMap::new()),
            home_look: OnceLock::new(),
            build_keys: Mutex::new(HashMap::new()),
            bench_url: Mutex::new(None),
            updated_at_once: Mutex::new(HashSet::new()),
            connections: OnceLock::new(),
            skills: OnceLock::new(),
            talk: OnceLock::new(),
            tasks: OnceLock::new(),
            agent_runs: Mutex::new(HashMap::new()),
        });
        let _ = workshop.me.set(Arc::downgrade(&workshop));
        // A draft's card follows the agent's work on it: working while it goes on, then ready, failed or stopped.
        let me = Arc::downgrade(&workshop);
        workshop.activity.follow(Arc::new(move |draft: &str, moment: &activity::Moment| {
            if let Some(workshop) = me.upgrade() {
                workshop.work_moved(draft, moment);
            }
        }));
        workshop
    }

    /// The history joins: the agent's work on a draft becomes a step when it ends, with what was asked.
    pub fn set_history(&self, history: Arc<History>) {
        self.activity.set_listener(Arc::new(RunSteps(history.clone())));
        let _ = self.history.set(history);
    }

    pub fn history(&self) -> Option<&Arc<History>> {
        self.history.get()
    }

    /// A build's own key: it reaches the bench for this draft only, until it is forgotten.
    pub fn note_build_key(&self, key_id: &str, draft: &str) {
        self.build_keys.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key_id.into(), draft.into());
    }

    /// The build's key is revoked: no draft is bound to it any more.
    pub fn forget_build_key(&self, key_id: &str) {
        self.build_keys.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(key_id);
    }

    /// The draft a build's key is bound to; None for any other key.
    pub fn build_of_key(&self, key_id: &str) -> Option<String> {
        self.build_keys.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(key_id).cloned()
    }

    /// Where builders reach the bench, once the server listens.
    pub fn set_bench_url(&self, url: String) {
        *self.bench_url.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(url);
    }

    pub fn bench_url(&self) -> Option<String> {
        self.bench_url.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Whether the full mode put this draft's new version on the desk just now; asked once.
    pub fn take_updated_at_once(&self, id: &str) -> bool {
        self.updated_at_once.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(id)
    }

    /// A save by hand (the panel's editor, Claude Code through MCP): a step; saves by the same hand within two minutes
    /// are one.
    pub fn hand_edited(&self, id: &str, by: Author) {
        if let Some(history) = self.history() {
            history.step(id, StepMeta { coalesce: true, ..StepMeta::new(RecordKind::Step, by) });
        }
    }

    /// A new draft's first step: where it came from. A draft of the installed version goes on from that version.
    fn first_step(&self, id: &str, note: String, from_installed: bool) {
        let Some(history) = self.history() else { return };
        let mut meta = StepMeta::new(RecordKind::Step, Author::new(Who::System));
        meta.note = Some(note);
        if from_installed {
            meta.other = history.store().ref_get(id, super::history::INSTALLED);
        }
        history.step(id, meta);
    }

    /// The draft back to a step of its history: a new step with its files.
    pub fn restore_step(&self, id: &str, record: &str, by: Author) -> Result<DraftView, ApiError> {
        let folder = self.folder(id)?;
        let history = self.history().ok_or_else(|| ApiError::conflict(crate::tr!("Истории здесь нет.")))?;
        let record = history.resolve(id, record).ok_or_else(|| ApiError::not_found(crate::tr!("Такого шага нет.")))?;
        // The agent steps back within its own work; anyone else waits for it.
        if by.who != Who::Agent && self.activity.jobs().iter().any(|job| job.draft == id && job.busy) {
            return Err(ApiError::conflict(crate::tr!(
                "Агент сейчас работает над черновиком: дождитесь или остановите его."
            )));
        }
        history.restore_draft(id, &record, by).map_err(ApiError::conflict)?;
        Ok(self.view_of(id, &folder))
    }

    /// What the agent does on each draft: the panel's plaque and the workshop's log.
    pub fn activity(&self) -> &Arc<activity::Activity> {
        &self.activity
    }

    /// The bus for the agent's steps (`workshop.changed`, change `agent`) and the drafts' cards.
    pub fn attach_events(&self, events: EventBus) {
        self.activity.attach_events(events.clone());
        let _ = self.events.set(events);
    }

    /// Who hears every card change, after the panel: the voice's «Готово».
    pub fn follow_cards(&self, follower: CardFollower) {
        self.card_followers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(follower);
    }

    /// Who hears every move of the agent's work besides the cards: the talk's works (the notes the agent read).
    pub fn follow_work(&self, follower: WorkFollower) {
        self.work_followers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(follower);
    }

    /// Words added to the agent's work going on on a draft («и ещё кнопку…»): it takes them in between its steps,
    /// nothing is cancelled. False when the agent does not work on it now.
    pub fn note(&self, id: &str, words: &str) -> bool {
        self.activity.note(id, words)
    }

    /// A draft changed: the panel hears which one and how (`made`, `ready`, `parked`, `open:fitting`…).
    pub fn tell(&self, id: &str, change: &str) {
        if let Some(events) = self.events.get() {
            events.emit(GatewayEvent::WorkshopChanged { draft: id.to_string(), change: change.to_string() });
        }
    }

    fn cards_dir(&self) -> PathBuf {
        self.dir.join(".meta")
    }

    /// The card the gateway keeps for a draft, if any.
    /// A card kept as installed whose app is no longer on the desk reads as parked: the desk says where it is (07.12: a
    /// removed «Hetzner» stayed «установлен» in the workshop and its chat card).
    pub fn kept_card(&self, id: &str) -> Option<DraftMeta> {
        let text = std::fs::read_to_string(self.cards_dir().join(format!("{id}.json"))).ok()?;
        let card: DraftMeta = serde_json::from_str(&text).ok()?;
        if card.stage == Stage::Installed && self.host.installed(id).is_none() {
            return Some(DraftMeta { stage: Stage::Parked, ..card });
        }
        Some(card)
    }

    /// A draft's card: the one kept, or one read from what is known.
    pub fn card(&self, id: &str) -> DraftMeta {
        self.kept_card(id).unwrap_or_else(|| self.known_card(id, None))
    }

    fn known_card(&self, id: &str, manifest: Option<&manifest::Manifest>) -> DraftMeta {
        let folder = self.dir.join(id);
        let updated = std::fs::metadata(&folder)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|at| at.as_millis() as u64)
            .unwrap_or(0);
        let job = self.activity.log(id, u64::MAX).map(|(job, _)| job);
        let read =
            || std::fs::read_to_string(folder.join("manifest.json")).ok().and_then(|text| manifest::parse(&text).ok());
        match manifest {
            Some(manifest) => DraftMeta::known(Some(manifest), job.as_ref(), updated),
            None => DraftMeta::known(read().as_ref(), job.as_ref(), updated),
        }
    }

    /// Keeps a draft's card and tells it: the panel (with `change`, when there is one) and the followers.
    pub fn keep_card(&self, id: &str, mut card: DraftMeta, change: Option<&str>) -> Result<DraftMeta, ApiError> {
        card.updated = crate::utils::time::now_ms();
        card.kept = true;
        std::fs::create_dir_all(self.cards_dir()).map_err(ApiError::internal)?;
        let json = serde_json::to_string_pretty(&card).map_err(ApiError::internal)?;
        std::fs::write(self.cards_dir().join(format!("{id}.json")), json).map_err(ApiError::internal)?;
        if let Some(change) = change {
            self.tell(id, change);
        }
        let followers: Vec<CardFollower> =
            self.card_followers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for follower in followers {
            follower(id, &card);
        }
        Ok(card)
    }

    /// The agent's work moved on a draft with a card: it works, then it is ready (with the agent's last words),
    /// failed or stopped. A draft without a card keeps none: its stage is read from the work.
    fn work_moved(&self, id: &str, moment: &activity::Moment) {
        let followers: Vec<WorkFollower> =
            self.work_followers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for follower in followers {
            follower(id, moment);
        }
        let Some(mut card) = self.kept_card(id) else { return };
        let change = match moment {
            // The card stays as it is: the tile reads the notes from the activity.
            activity::Moment::NotesRead { .. } => return,
            activity::Moment::Began => {
                if card.stage == Stage::Working {
                    return;
                }
                card.stage = Stage::Working;
                card.note = None;
                card.unchanged = false;
                card.overthought = false;
                // The activity told the panel already (change `agent`).
                None
            }
            activity::Moment::Ended { kind, said, limited, changed, thought } => {
                card.note = said.clone();
                card.unchanged = false;
                card.overthought = *thought;
                let stage = Stage::after(*kind);
                if stage == Stage::Ready {
                    // The gateway checks what the agent made before it says «готово» (docs/plans/audio-interface.md,
                    // «Честное «Готово»»): a check that fails, or a run its limits cut, is «не доделано»; a run that
                    // changed nothing is «ничего не поменялось».
                    if let Some(handle) = self.handle.clone().or_else(|| tokio::runtime::Handle::try_current().ok()) {
                        if let Some(me) = self.me.get().and_then(std::sync::Weak::upgrade) {
                            let (id, limited, changed) = (id.to_string(), *limited, *changed);
                            handle.spawn(async move { me.checked_after_run(&id, card, limited, changed).await });
                            return;
                        }
                    }
                }
                card.stage = stage;
                Some(card.stage.as_str())
            }
        };
        if let Err(error) = self.keep_card(id, card, change) {
            tracing::warn!(target: "plugins", "workshop: the card of {id} is not kept: {}", error.message);
        }
    }

    /// At the gateway's start: a card that says the agent works says so of a run the restart cut (the activity is in
    /// memory only). It becomes `interrupted` — nothing restarts by itself; «продолжай» is new work on the draft.
    pub fn after_restart(&self) {
        let Ok(entries) = std::fs::read_dir(self.cards_dir()) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".json") else { continue };
            let Some(card) = self.kept_card(id).filter(|card| card.stage == Stage::Working) else { continue };
            tracing::info!(target: "plugins", "workshop: the agent worked on {id} when the gateway stopped: interrupted");
            if let Err(error) = self.keep_card(id, DraftMeta { stage: Stage::Interrupted, ..card }, None) {
                tracing::warn!(target: "plugins", "workshop: the card of {id} is not kept: {}", error.message);
            }
        }
    }

    /// After a run that ended well: the check decides between ready and «не доделано» (the run's limits cut it, or
    /// what it made does not pass); a run that changed nothing is not ready either, whatever the check says of the
    /// draft as it was. The card is kept with the stage, as a run's end is.
    pub async fn checked_after_run(&self, id: &str, mut card: DraftMeta, limited: bool, changed: bool) {
        let passed = match self.check(id).await {
            Ok(report) => report.ok,
            Err(_) => false,
        };
        // The card was kept again while the check went (a new run began on the draft, it was parked, stopped): that
        // decides, not this check — written over, the new run's «работает» became «готово» of the old one, and the
        // new run's work never ended (19.11).
        if self.kept_card(id).map(|kept| kept.updated) != Some(card.updated) {
            tracing::info!(target: "plugins", "workshop: {id} changed while its last run was checked: the check is not kept");
            return;
        }
        card.stage = if passed && !limited && changed { Stage::Ready } else { Stage::Unfinished };
        // A run its limits cut is «не доделано», whatever it wrote: «ничего не поменялось» is for an agent that ended
        // on its own and left the draft as it was (27.11: the thinking took the answer four times, and the card said
        // the agent finished without touching the draft).
        card.unchanged = !changed && !limited;
        if !passed || limited || !changed {
            tracing::info!(
                target: "plugins",
                "workshop: {id} is not finished (check passed: {passed}, cut by its limits: {limited}, the thinking took the answer: {}, changed: {changed})",
                card.overthought
            );
        }
        // The full mode (docs/plans/widgets-apps.md, «Updates»): a build's new version of an app made at home goes on
        // the desk at once when it asks for no new rights or hosts; anything to approve waits in «Примерка».
        if card.stage == Stage::Ready && self.updates_at_once(id, &card).await {
            match self.install_draft(id, false, &Map::new(), None, false).await {
                Ok(report) if report.installed => {
                    self.forget_trial(id);
                    self.updated_at_once.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(id.to_string());
                    card.stage = Stage::Installed;
                    tracing::info!(target: "plugins", "workshop: {id} is updated at once (the full mode)");
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::info!(target: "plugins", "workshop: {id} waits in «Примерка»: {}", error.message)
                }
            }
        }
        let change = card.stage.as_str();
        if let Err(error) = self.keep_card(id, card, Some(change)) {
            tracing::warn!(target: "plugins", "workshop: the card of {id} is not kept: {}", error.message);
        }
    }

    /// Whether a build's ready version goes on the desk with no question (docs/plans/agent-first.md, decision 11): a
    /// person asked for the change (the draft is their work, with their words), its app is installed and made at home,
    /// and the version adds no rights or hosts. A change nobody asked for waits in «Примерка» with «Обновить?».
    async fn updates_at_once(&self, id: &str, card: &DraftMeta) -> bool {
        let asked = card.who.is_some() && !card.asked.trim().is_empty();
        if !asked || card.work.is_none() || self.host.installed(id).is_none() || !self.host.origin_of(id).editable() {
            return false;
        }
        match self.plan(id).await {
            Ok(plan) => plan.added.is_empty() && plan.hosts_added.is_empty(),
            Err(_) => false,
        }
    }

    /// «Остановить»: the agent's run on the draft stops; a card that still says the agent works with no run going (its
    /// end was lost, its check never came back) says «остановлено» now. False when nothing went on.
    pub fn stop(&self, id: &str) -> bool {
        if self.activity.stop(id) {
            return true;
        }
        let Some(card) = self.kept_card(id).filter(|card| card.stage == Stage::Working) else { return false };
        tracing::info!(target: "plugins", "workshop: {id} said «работает» with no run going: stopped");
        self.keep_card(id, DraftMeta { stage: Stage::Stopped, ..card }, Some("stopped")).is_ok()
    }

    /// Whether the agent is at the draft: its run goes on, or the run ended and the gateway still checks what it made.
    pub fn working(&self, id: &str) -> bool {
        self.activity.log(id, u64::MAX).is_some_and(|(job, _)| job.busy)
            || self.kept_card(id).is_some_and(|card| card.stage == Stage::Working)
    }

    /// «В черновики»: the draft waits in the workshop, off the desk; the agent's work on it, if any, stops.
    pub fn park(&self, id: &str) -> Result<DraftView, ApiError> {
        let folder = self.existing(id)?;
        self.activity.stop(id);
        let card = DraftMeta { stage: Stage::Parked, ..self.card(id) };
        self.keep_card(id, card, Some("parked"))?;
        Ok(self.view_of(id, &folder))
    }

    /// Addresses for the draft's windows, for the panel to show before anything is installed: its panel part
    /// (`panel.js`, `panel.css`) and its HTML window (`window.html`), whichever it has.
    pub fn preview(&self, id: &str) -> Result<Preview, ApiError> {
        let folder = self.existing(id)?;
        let window_file = crate::plugins::app_window::FILE;
        let (module, window) = (folder.join("panel.js").is_file(), folder.join(window_file).is_file());
        if !module && !window {
            return Err(ApiError::conflict(crate::tr!(
                "В черновике нет ни panel.js, ни window.html. Показывать нечего."
            )));
        }
        let token = hex::encode(crate::utils::ids::random_bytes(16));
        let mut previews = self.previews.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        previews.retain(|_, (_, until)| *until > std::time::Instant::now());
        previews.insert(token.clone(), (id.to_string(), std::time::Instant::now() + PREVIEW_FOR));
        let at = |file: &str| format!("/panel-preview/{token}/{file}");
        Ok(Preview {
            module: module.then(|| at("panel.js")),
            styles: (module && folder.join("panel.css").is_file()).then(|| at("panel.css")),
            window: window.then(|| at(window_file)),
        })
    }

    /// A previewed draft's panel.js, panel.css or window.html by its token, with the draft's id; none for anything
    /// else or a token gone.
    pub fn preview_file(&self, token: &str, file: &str) -> Option<(String, String)> {
        if !matches!(file, "panel.js" | "panel.css") && file != crate::plugins::app_window::FILE {
            return None;
        }
        let id = {
            let previews = self.previews.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            previews.get(token).filter(|(_, until)| *until > std::time::Instant::now()).map(|(id, _)| id.clone())?
        };
        self.read(&id, file).ok().map(|text| (id, text))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn host(&self) -> &Arc<PluginHost> {
        &self.host
    }

    /// The gateway tells builders of the home's MCP connections through this (`docs` «connections»).
    pub fn set_connections(&self, connections: Connections) {
        let _ = self.connections.set(connections);
    }

    /// The home's MCP connections now; none where the gateway told none.
    pub fn connections(&self) -> Vec<crate::mcp::mcp_service::BuilderConnection> {
        self.connections.get().map(|connections| connections()).unwrap_or_default()
    }

    /// The gateway gives the home's skills through this.
    pub fn set_skills(&self, skills: &Arc<crate::agent_skills::SkillStore>) {
        let _ = self.skills.set(skills.clone());
    }

    pub fn skills(&self) -> Option<&Arc<crate::agent_skills::SkillStore>> {
        self.skills.get()
    }

    /// The gateway tells the builder of the home through this: the theme and the desk of whoever asked (home.rs).
    pub fn set_home_look(&self, look: Arc<dyn HomeLook>) {
        let _ = self.home_look.set(look);
    }

    pub fn home_look(&self) -> Option<Arc<dyn HomeLook>> {
        self.home_look.get().cloned()
    }

    /// The course a draft's event belongs to: this task's, else its work's, else none.
    fn course_of(&self, work: Option<&str>) -> String {
        crate::course::current()
            .or_else(|| {
                work.and_then(|work| crate::course::course_of(self.host.db(), crate::course::Owner::Work, work))
            })
            .unwrap_or_else(|| crate::course::NONE.to_string())
    }

    fn folder(&self, id: &str) -> Result<PathBuf, ApiError> {
        if !manifest::valid_id(id) {
            return Err(ApiError::field(
                "id",
                crate::tr!("строчные латинские буквы, цифры и «-», с буквы, до 32 знаков"),
            ));
        }
        Ok(self.dir.join(id))
    }

    fn existing(&self, id: &str) -> Result<PathBuf, ApiError> {
        let folder = self.folder(id)?;
        if !folder.is_dir() {
            return Err(ApiError::not_found(crate::tr!("Черновика {id} нет.", id = id)));
        }
        Ok(folder)
    }

    fn view_of(&self, id: &str, folder: &Path) -> DraftView {
        let mut files = Vec::new();
        walk(folder, folder, &mut files);
        let text = std::fs::read_to_string(folder.join("manifest.json")).ok();
        let parsed = text.as_deref().map(manifest::parse);
        let read = parsed.as_ref().and_then(|parsed| parsed.as_ref().ok());
        let card = self.kept_card(id).unwrap_or_else(|| self.known_card(id, read));
        let mut needs = read.map(meta::needs_of).unwrap_or_default();
        // A key or a field filled in already (the chat's form, docs/plans/own-agent/home-agent.md) is not awaited any
        // more; a key its service refused is awaited again.
        for need in needs.iter_mut() {
            let Some(spec) = read.and_then(|manifest| manifest.settings.iter().find(|spec| spec.key == need.key))
            else {
                continue;
            };
            if need.required || spec.r#type == manifest::SettingType::List {
                need.required = spec.waited(self.host.setting_done(id, spec));
            }
            // A list's items as they are now, its keys shown as «••••••»: the chat's form edits them, never anew.
            if spec.r#type == manifest::SettingType::List {
                need.value = read.and_then(|manifest| self.host.shown_settings(id, manifest).remove(&need.key));
            }
        }
        let ready_line = read.map(|manifest| meta::ready_line(card.kind, &manifest.title, &needs));
        let (kind, title, version, problems) = match parsed {
            Some(Ok(manifest)) => {
                (Some(manifest.kind), Some(manifest.title), Some(manifest.version.to_string()), Vec::new())
            }
            Some(Err(error)) => {
                let value: Option<Value> = text.as_deref().and_then(|text| serde_json::from_str(text).ok());
                let field = |key: &str| {
                    value.as_ref().and_then(|value| value.get(key)).and_then(Value::as_str).map(str::to_string)
                };
                (
                    field("kind").and_then(|kind| PackageKind::parse(&kind)),
                    field("title"),
                    field("version"),
                    error.problems,
                )
            }
            None => (None, None, None, vec![crate::tr!("нет manifest.json")]),
        };
        let installed = self.host.installed(id);
        let project = card.work.as_deref().and_then(|work| crate::talk::threads::project_of_work(self.host.db(), work));
        DraftView {
            id: id.to_string(),
            kind,
            title,
            version,
            files,
            problems,
            installed: installed.as_ref().map(|package| package.version()),
            origin: installed.map(|_| self.host.origin_of(id)),
            trial: self.trial(id),
            meta: card,
            needs,
            ready_line,
            project,
        }
    }

    /// Every draft, by id.
    pub fn drafts(&self) -> Vec<DraftView> {
        let mut ids: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| manifest::valid_id(id))
            .collect();
        ids.sort();
        ids.iter().map(|id| self.view_of(id, &self.dir.join(id))).collect()
    }

    pub fn draft(&self, id: &str) -> Result<DraftView, ApiError> {
        let folder = self.existing(id)?;
        Ok(self.view_of(id, &folder))
    }

    /// The id of a new draft from a template or an API: the workshop gives a random one (`new_id`); one given must be
    /// random too. A new package's id says nothing of it — its name is the title (owner 20.11.2026).
    pub fn new_draft_id(&self, given: Option<&str>) -> Result<String, ApiError> {
        match given.map(str::trim).filter(|id| !id.is_empty()) {
            None => Ok(self.new_id()),
            Some(id) if manifest::random_id(id) => Ok(id.to_string()),
            Some(id) => Err(ApiError::field(
                "id",
                crate::tr!(
                    "«{id}»: id нового черновика случайный — «p-» и 12 знаков 0–9 a–f, его выдаёт мастерская. Не называйте id, имя — в названии.",
                    id = id
                ),
            )),
        }
    }

    /// A new draft: from a template (`plugin` or `theme`), from an OpenAPI description, or from an installed package
    /// of one's own (its newest version) — a built-in's or a catalog's is copied under an id of one's own instead. A
    /// new one's id comes from `new_draft_id`.
    pub fn create(
        &self,
        id: &str,
        kind: Option<&str>,
        title: Option<&str>,
        openapi: Option<&str>,
    ) -> Result<DraftView, ApiError> {
        let folder = self.folder(id)?;
        if folder.exists() {
            return Err(ApiError::conflict(crate::tr!("Черновик {id} уже есть.", id = id)));
        }
        // A new plugin or theme under an id a package already has would become that package's next version.
        if let Some(taken) = self.host.installed(id).filter(|_| kind.is_some() || openapi.is_some()) {
            let origin = self.host.origin_of(id);
            let way = if origin.editable() {
                crate::tr!(" Или откройте его самого: «Открыть в мастерской» в «Приложения».")
            } else {
                String::new()
            };
            return Err(ApiError::conflict(crate::tr!(
                "id «{id}» уже занят: так зовётся {origin} пакет «{manifest}». Выберите другой id.{way}",
                id = id,
                origin = origin.title(),
                manifest = taken.manifest.title,
                way = way
            )));
        }
        let files: Vec<(String, String)> = if let Some(spec) = openapi {
            openapi::draft_from(id, title, spec).map_err(|why| ApiError::bad_request(format!("OpenAPI: {why}")))?
        } else if let Some(installed) = self.host.installed(id).filter(|_| kind.is_none()) {
            let origin = self.host.origin_of(id);
            if !origin.editable() {
                return Err(ApiError::conflict(crate::tr!(
                    "«{id}» — {origin} пакет: его не правят, а делают свою копию («Сделать свою копию»).",
                    id = id,
                    origin = origin.title()
                )));
            }
            copy_dir(&installed.dir, &folder).map_err(ApiError::internal)?;
            self.first_step(
                id,
                crate::tr!("черновик из установленной версии {version}", version = installed.version()),
                true,
            );
            return Ok(self.view_of(id, &folder));
        } else {
            match kind.unwrap_or("plugin") {
                "plugin" => templates::plugin(id, title.unwrap_or(id)),
                "theme" => templates::theme(id, title.unwrap_or(id)),
                "widget" => templates::widget(id, title.unwrap_or(id)),
                "quiz" => templates::quiz(id, title.unwrap_or(id)),
                "game" => templates::game(id, title.unwrap_or(id)),
                "midi" => templates::midi(id, title.unwrap_or(templates::MIDI_TITLE)),
                "folders" => templates::folders(id, title.unwrap_or("Фотоальбом")),
                other => {
                    return Err(ApiError::field(
                        "kind",
                        crate::tr!(
                            "«{other}»: черновик — plugin, widget, game, quiz, midi, folders или theme",
                            other = other
                        ),
                    ))
                }
            }
        };
        std::fs::create_dir_all(&folder).map_err(ApiError::internal)?;
        for (path, text) in files {
            let path = draft_path(&path).map_err(ApiError::bad_request)?;
            if let Some(parent) = folder.join(&path).parent() {
                std::fs::create_dir_all(parent).map_err(ApiError::internal)?;
            }
            std::fs::write(folder.join(path), text).map_err(ApiError::internal)?;
        }
        tracing::info!(target: "plugins", "workshop: draft {id} made");
        let from = match (openapi, kind) {
            (Some(_), _) => crate::tr!("черновик из описания API"),
            (None, kind) => crate::tr!("черновик из заготовки «{plugin}»", plugin = kind.unwrap_or("plugin")),
        };
        self.first_step(id, from, false);
        Ok(self.view_of(id, &folder))
    }

    /// A draft of an installed package of one's own that has none yet: «Открыть в мастерской».
    pub fn open(&self, id: &str) -> Result<DraftView, ApiError> {
        match self.existing(id) {
            Ok(folder) => Ok(self.view_of(id, &folder)),
            Err(_) => self.create(id, None, None, None),
        }
    }

    pub fn read(&self, id: &str, path: &str) -> Result<String, ApiError> {
        let folder = self.existing(id)?;
        let path = draft_path(path).map_err(ApiError::bad_request)?;
        let file = folder.join(&path);
        let size = std::fs::metadata(&file)
            .map_err(|_| ApiError::not_found(crate::tr!("Нет файла {path}.", path = path.display())))?
            .len();
        if size > MAX_FILE {
            return Err(ApiError::bad_request(crate::tr!("Файл больше 1 МБ.")));
        }
        let bytes = std::fs::read(&file).map_err(ApiError::internal)?;
        String::from_utf8(bytes).map_err(|_| ApiError::bad_request(crate::tr!("Файл не текстовый.")))
    }

    pub fn write(&self, id: &str, path: &str, content: &str) -> Result<DraftView, ApiError> {
        let folder = self.existing(id)?;
        let path = draft_path(path).map_err(ApiError::bad_request)?;
        if content.len() as u64 > MAX_FILE {
            return Err(ApiError::bad_request(crate::tr!("Файл больше 1 МБ.")));
        }
        let mut files = Vec::new();
        walk(&folder, &folder, &mut files);
        let others: u64 = files.iter().filter(|file| Path::new(&file.path) != path).map(|file| file.size).sum();
        if others + content.len() as u64 > MAX_DRAFT {
            return Err(ApiError::bad_request(crate::tr!("Черновик больше 8 МБ.")));
        }
        let file = folder.join(&path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(ApiError::internal)?;
        }
        std::fs::write(&file, content).map_err(ApiError::internal)?;
        Ok(self.view_of(id, &folder))
    }

    pub fn delete_file(&self, id: &str, path: &str) -> Result<DraftView, ApiError> {
        let folder = self.existing(id)?;
        let path = draft_path(path).map_err(ApiError::bad_request)?;
        std::fs::remove_file(folder.join(&path))
            .map_err(|_| ApiError::not_found(crate::tr!("Нет файла {path}.", path = path.display())))?;
        Ok(self.view_of(id, &folder))
    }

    /// The draft goes, its card too; the installed package stays as it is.
    pub fn delete(&self, id: &str) -> Result<(), ApiError> {
        let folder = self.existing(id)?;
        self.activity.stop(id);
        std::fs::remove_dir_all(folder).map_err(ApiError::internal)?;
        let _ = std::fs::remove_file(self.cards_dir().join(format!("{id}.json")));
        self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(id);
        self.tell(id, "deleted");
        Ok(())
    }

    fn sandbox_kv(&self, id: &str) -> Arc<Mutex<Map<String, Value>>> {
        self.kv.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).entry(id.to_string()).or_default().clone()
    }

    /// «Проверить»: the manifest, the code loaded in the sandbox, every handler exported, what the station is known
    /// not to play.
    pub async fn check(&self, id: &str) -> Result<CheckReport, ApiError> {
        let folder = self.existing(id)?;
        let mut report = sandbox::check(&folder, id, self.handle.clone()).await;
        // The household's own language, when it is neither Russian nor English: the app should speak it too.
        let household = crate::locale::household(self.host.settings()).filter(|code| code != "ru" && code != "en");
        if let (Some(code), Ok((manifest, _))) = (household, sandbox::read_draft(&folder)) {
            if !manifest.languages.contains(&code) {
                report.languages.push(crate::tr!("Языки: язык дома — «{code}», а приложение на нём не говорит: добавьте его в languages и locales.{code}.", code = code));
            }
        }
        if self.host.on_station() {
            report.warnings.extend(sandbox::station_warnings(&folder));
        }
        if let Ok((manifest, _)) = sandbox::read_draft(&folder) {
            report.warnings.extend(agent::connection_warnings(&manifest.hosts(), &self.connections()));
            let (taken, named) = self.taken_by_others(id, &manifest);
            if !taken.is_empty() {
                report.ok = false;
            }
            report.manifest.extend(taken);
            report.warnings.extend(named);
        }
        self.note_kit_missing(id, &folder, &report.kit_missing);
        self.note_looks(id, &folder, &report.looks);
        Ok(report)
    }

    /// What another installed app of the home has already (the hand check of 13.12: a new Hetzner app could not turn
    /// on beside the old one that gave `hetzner_servers`, and both were «Hetzner: серверы»): a tool's name — the new app
    /// would never turn on beside it, so the check fails; a title — people could not tell them apart, a warning. The
    /// builder is told which app it is: a new one takes names of its own, a change of that app is made on its draft.
    fn taken_by_others(&self, id: &str, draft: &manifest::Manifest) -> (Vec<String>, Vec<String>) {
        let (mut taken, mut named) = (Vec::new(), Vec::new());
        let title = draft.title.trim().to_lowercase();
        for other in self.host.installed_all().into_iter().filter(|package| package.manifest.id != id) {
            let theirs = &other.manifest;
            // One that is on keeps the new one off; one that is off only cannot be on together with it.
            let on = self.host.package(&theirs.id).is_some();
            for tool in draft
                .contributes
                .tools
                .iter()
                .filter(|tool| theirs.contributes.tools.iter().any(|their| their.name == tool.name))
            {
                let said = crate::tr!(
                    "инструмент {name} уже есть у приложения «{title}» ({other}): рядом с ним новое не включится. Новому — свои имена инструментов; если это доработка того приложения — правьте его ({other}), а не делайте второе",
                    name = tool.name,
                    title = theirs.title,
                    other = theirs.id
                );
                if on {
                    taken.push(said);
                } else {
                    named.push(said);
                }
            }
            if !title.is_empty() && theirs.title.trim().to_lowercase() == title {
                named.push(crate::tr!(
                    "название «{title}» уже у приложения {other}: людям их не различить — дайте своё",
                    title = draft.title,
                    other = theirs.id
                ));
            }
        }
        (taken, named)
    }

    /// The look each card of a draft wore at its check, into the event log when it changed (rule 4, `look.made`): a
    /// later build reads what the home's things look like, so a new one is chosen by its task, not as a copy of the
    /// last (the owner's word of 12.12: «почему бекграунд постоянно одинаковый»).
    fn note_looks(&self, id: &str, folder: &Path, looks: &[sandbox::CardLook]) {
        let fresh: Vec<&sandbox::CardLook> = {
            let mut told = self.looks_told.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            looks
                .iter()
                .filter(|look| {
                    told.insert((id.to_string(), look.card.clone()), look.look.clone()).as_ref() != Some(&look.look)
                })
                .collect()
        };
        if fresh.is_empty() {
            return;
        }
        let title = sandbox::read_draft(folder).map(|(manifest, _)| manifest.title).unwrap_or_else(|_| id.to_string());
        let work = self.kept_card(id).and_then(|card| card.work);
        let course = self.course_of(work.as_deref());
        for look in fresh {
            let words = super::workshop::home::look_words(look.look.as_ref());
            let mut event = crate::course::Event::new(
                &course,
                crate::course::kinds::LOOK_MADE,
                crate::course::DUOWAVE,
                crate::course::How::Seen,
            )
            .text(format!("{title}: {words}"))
            .data(serde_json::json!({ "draft": id, "app": title, "card": look.card, "look": look.look }));
            if let Some(work) = &work {
                event = event.work(work.clone());
            }
            self.host.db().course().write(event);
        }
    }

    /// Each part a draft's card named and the kit lacks, into the event log once a draft (rule 4, `kit.missing`): what
    /// the kit grows next is read from there.
    fn note_kit_missing(&self, id: &str, folder: &Path, missing: &[sandbox::KitMissing]) {
        /// The most parts written at one check, and the most remembered as written.
        const AT_ONCE: usize = 8;
        const REMEMBERED: usize = 4096;
        let fresh: Vec<&sandbox::KitMissing> = {
            let mut told = self.kit_told.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if told.len() > REMEMBERED {
                told.clear();
            }
            missing.iter().filter(|missing| told.insert((id.to_string(), missing.part.clone()))).take(AT_ONCE).collect()
        };
        if fresh.is_empty() {
            return;
        }
        let title = sandbox::read_draft(folder).map(|(manifest, _)| manifest.title).unwrap_or_else(|_| id.to_string());
        let work = self.kept_card(id).and_then(|card| card.work);
        let course = self.course_of(work.as_deref());
        for missing in fresh {
            let mut event = crate::course::Event::new(
                &course,
                crate::course::kinds::KIT_MISSING,
                crate::course::DUOWAVE,
                crate::course::How::Seen,
            )
            .text(format!("{}: {title}", missing.part))
            .data(serde_json::json!({ "part": missing.part, "app": title, "draft": id, "card": missing.card }));
            if let Some(work) = &work {
                event = event.work(work.clone());
            }
            self.host.db().course().write(event);
        }
    }

    /// «Примерка»'s pick of a draft's two looks (docs/plans/widgets-apps.md, §2): «Просто, в теме» (`plain`) sets
    /// `"plain": true` on every card of its manifest, «Нарядно» takes it off. The pick goes into the event log
    /// (`look.picked`): the home's taste is read from there (home.rs).
    pub fn pick_look(&self, id: &str, plain: bool, by: Option<&Actor>) -> Result<DraftView, ApiError> {
        let folder = self.existing(id)?;
        if self.working(id) {
            return Err(ApiError::conflict(crate::tr!(
                "Агент сейчас работает над черновиком: дождитесь или остановите его."
            )));
        }
        let text = std::fs::read_to_string(folder.join("manifest.json"))
            .map_err(|_| ApiError::bad_request(crate::tr!("В черновике нет manifest.json.")))?;
        let mut root: Value = serde_json::from_str(&text)
            .map_err(|_| ApiError::conflict(crate::tr!("manifest.json черновика не читается: вид не выбрать.")))?;
        let cards = root
            .pointer_mut("/contributes/panel/cards")
            .and_then(Value::as_array_mut)
            .filter(|cards| cards.iter().any(Value::is_object))
            .ok_or_else(|| ApiError::conflict(crate::tr!("У черновика нет карточки: вид выбирают у карточки.")))?;
        for card in cards.iter_mut().filter_map(Value::as_object_mut) {
            if plain {
                card.insert("plain".into(), Value::Bool(true));
            } else {
                card.remove("plain");
            }
        }
        let title = root.get("title").and_then(Value::as_str).unwrap_or(id).to_string();
        let pretty = format!("{}\n", serde_json::to_string_pretty(&root).map_err(ApiError::internal)?);
        let view = if pretty == text {
            self.view_of(id, &folder)
        } else {
            let view = self.write(id, "manifest.json", &pretty)?;
            self.hand_edited(id, Author::of(by, Who::Hand));
            self.tell(id, "edited");
            view
        };
        let work = view.meta.work.clone();
        let pick = if plain { home::PLAIN } else { home::DRESSY };
        let used = match &work {
            Some(work) if crate::talk::threads::work_in_project(self.host.db(), work) => home::AT_WORK,
            _ => home::AT_HOME,
        };
        let who = by.map(|actor| crate::course::person(&actor.id)).unwrap_or_else(|| crate::course::HOUSEHOLD.into());
        let mut event = crate::course::Event::new(
            self.course_of(work.as_deref()),
            crate::course::kinds::LOOK_PICKED,
            who,
            crate::course::How::Said,
        )
        .text(format!("{pick}: {title}"))
        .data(serde_json::json!({ "app": title, "draft": id, "pick": pick, "use": used }));
        if let Some(work) = work {
            event = event.work(work);
        }
        self.host.db().course().write(event);
        Ok(view)
    }

    /// «Запустить»: one function of the draft with its input, in the sandbox — on the network, or on its example.
    pub async fn run(&self, id: &str, function: &str, input: Value, trying: &Trying) -> Result<RunReport, ApiError> {
        let folder = self.existing(id)?;
        sandbox::run(&folder, id, function, input, self.sandbox_kv(id), self.handle.clone(), trying)
            .await
            .map_err(ApiError::bad_request)
    }

    /// «Прогнать фразу»: the phrase as the router would match it against the draft's phrases, and what the station
    /// would get.
    pub async fn try_phrase(&self, id: &str, text: &str, trying: &Trying) -> Result<PhraseReport, ApiError> {
        let folder = self.existing(id)?;
        sandbox::try_phrase(&folder, id, text, self.sandbox_kv(id), self.handle.clone(), trying)
            .await
            .map_err(ApiError::bad_request)
    }

    /// The settings a person gave for a run of the draft («Показывать: 3» in «Примерка»): each one its manifest
    /// declares, of its type, and plain — a private one (a key) never reaches the sandbox, its agent or the cloud.
    pub fn plain_settings(&self, id: &str, given: &Map<String, Value>) -> Result<Map<String, Value>, ApiError> {
        if given.is_empty() {
            return Ok(Map::new());
        }
        let folder = self.existing(id)?;
        let text = std::fs::read_to_string(folder.join("manifest.json"))
            .map_err(|_| ApiError::bad_request(crate::tr!("В черновике нет manifest.json.")))?;
        let draft = manifest::parse(&text).map_err(|error| ApiError::bad_request(error.to_string()))?;
        let mut plain = Map::new();
        for (key, value) in given {
            let spec = draft
                .settings
                .iter()
                .find(|spec| &spec.key == key)
                .ok_or_else(|| ApiError::field(key, crate::tr!("нет такой настройки")))?;
            // A list's item keys are private too: only its plain fields come this way.
            let item_keys = spec.r#type == manifest::SettingType::List
                && value.as_array().into_iter().flatten().any(|item| {
                    spec.fields
                        .iter()
                        .filter(|field| field.secret)
                        .any(|field| item.get(&field.key).is_some_and(|value| !value.is_null()))
                });
            if spec.secret || item_keys {
                return Err(ApiError::field(key, crate::tr!("личное сюда не передают: его вписывают при установке")));
            }
            if value.is_null() {
                continue;
            }
            if !spec.accepts(value) {
                return Err(ApiError::field(key, crate::tr!("значение не подходит к настройке")));
            }
            plain.insert(key.clone(), value.clone());
        }
        Ok(plain)
    }

    /// The installed plugin's own journal: its console, its calls, what the station said of its items.
    pub fn journal(&self, id: &str) -> Vec<super::controller::JournalLine> {
        self.host.journal(id)
    }

    /// «Поставить»: the draft checked, put in as a new version beside the old one, the plugin reloaded (or switched on
    /// the first time). The first install and new rights or hosts wait for the admin's `approve`.
    /// «Поставить»: a real install keeps a running trial's version (it is no longer taken back).
    pub async fn install(
        &self,
        id: &str,
        approve: bool,
        settings: &Map<String, Value>,
        actor: Option<Actor>,
    ) -> Result<InstallReport, ApiError> {
        let report = self.install_draft(id, approve, settings, actor, false).await?;
        if report.installed {
            self.forget_trial(id);
            // On the desk now: the draft's tile gives way to the app.
            if let Some(card) = self.kept_card(id) {
                self.keep_card(id, DraftMeta { stage: Stage::Installed, ..card }, Some("installed"))?;
            }
        }
        Ok(report)
    }

    /// What «Поставить» would do now: the draft checked, its version, its rights against the installed version's.
    pub async fn plan(&self, id: &str) -> Result<InstallPlan, ApiError> {
        let folder = self.existing(id)?;
        let report = sandbox::check(&folder, id, self.handle.clone()).await;
        if !report.ok {
            return Err(ApiError::bad_request(crate::tr!(
                "Черновик не ставится: {report}.",
                report = problems_of(&report).join("; ")
            )));
        }
        if report.kind == Some(crate::plugins::manifest::PackageKind::App) {
            return Err(ApiError::bad_request(APP_NOT_A_DRAFT));
        }
        let text = std::fs::read_to_string(folder.join("manifest.json")).map_err(ApiError::internal)?;
        let draft = manifest::parse(&text).map_err(|error| ApiError::bad_request(error.to_string()))?;
        let installed = self.host.installed(id);
        let before: BTreeSet<String> = installed
            .as_ref()
            .map(|package| package.manifest.permissions.iter().map(Permission::name).collect())
            .unwrap_or_default();
        let after: BTreeSet<String> = draft.permissions.iter().map(Permission::name).collect();
        let host = |name: &String| name.strip_prefix("net:").map(str::to_string);
        let right = |name: &&String| !name.starts_with("net:");
        let enabled = match installed {
            Some(_) => self.host.view_one(id).await.map(|view| view.enabled).unwrap_or(false),
            None => false,
        };
        Ok(InstallPlan {
            kind: draft.kind,
            title: draft.title.clone(),
            from: installed.as_ref().map(|package| package.version()),
            to: next_version(self.host.packages_dir(), id, &draft.version).to_string(),
            first: installed.is_none(),
            added: after.difference(&before).filter(right).cloned().collect(),
            removed: before.difference(&after).filter(right).cloned().collect(),
            hosts_added: after.difference(&before).filter_map(host).collect(),
            hosts_removed: before.difference(&after).filter_map(host).collect(),
            kept: after.intersection(&before).cloned().collect(),
            budget: draft.budget,
            phrases: draft
                .contributes
                .intents
                .iter()
                .flat_map(|intent| intent.phrases.iter().map(|phrase| phrase.template.clone()))
                .collect(),
            tools: draft.contributes.tools.iter().map(|tool| tool.name.clone()).collect(),
            enabled,
            kept_versions: KEPT_VERSIONS,
        })
    }

    fn trials_dir(&self) -> PathBuf {
        self.dir.join(".trials")
    }

    /// The trial of a draft running now, if any.
    pub fn trial(&self, id: &str) -> Option<Trial> {
        let text = std::fs::read_to_string(self.trials_dir().join(format!("{id}.json"))).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn forget_trial(&self, id: &str) {
        let _ = std::fs::remove_file(self.trials_dir().join(format!("{id}.json")));
    }

    /// «Проба на колонке»: the draft installed and switched on for `minutes`, then taken back by itself — the version
    /// before comes back (and goes off again if it was off), or the package goes if there was none. The same
    /// approval as an install; a restart in between still takes it back.
    pub async fn start_trial(
        self: &Arc<Self>,
        id: &str,
        minutes: u32,
        approve: bool,
        actor: Option<Actor>,
    ) -> Result<InstallReport, ApiError> {
        if self.trial(id).is_some() {
            return Err(ApiError::conflict(crate::tr!("Проба уже идёт: закончите её или оставьте версию.")));
        }
        let folder = self.existing(id)?;
        let text = std::fs::read_to_string(folder.join("manifest.json")).map_err(ApiError::internal)?;
        if manifest::parse(&text).map(|draft| draft.kind).ok() != Some(PackageKind::Plugin) {
            return Err(ApiError::bad_request(crate::tr!("На колонке пробуют плагин; тему примеряют в пульте.")));
        }
        let previous = self.host.installed(id).map(|package| package.version());
        let was_enabled = match previous {
            Some(_) => self.host.view_one(id).await.map(|view| view.enabled).unwrap_or(false),
            None => false,
        };
        let mut report = self.install_draft(id, approve, &Map::new(), actor.clone(), true).await?;
        let Some(version) = report.version.clone().filter(|_| report.installed) else { return Ok(report) };
        if previous.is_some() && !was_enabled {
            if let Err(error) = self.host.enable(id, actor.clone()).await {
                report.message = crate::tr!(
                    "{message} Но не включилась: {message2}",
                    message = report.message,
                    message2 = error.message
                );
            }
        }
        let minutes = minutes.clamp(1, MAX_TRIAL_MINUTES);
        let until = chrono::Utc::now() + chrono::Duration::minutes(minutes as i64);
        let trial =
            Trial { version: version.clone(), previous: previous.clone(), was_enabled, until: until.to_rfc3339() };
        std::fs::create_dir_all(self.trials_dir()).map_err(ApiError::internal)?;
        let json = serde_json::to_string_pretty(&trial).map_err(ApiError::internal)?;
        std::fs::write(self.trials_dir().join(format!("{id}.json")), json).map_err(ApiError::internal)?;
        self.host.note_line(
            id,
            "load",
            &crate::tr!("проба: версия {version} на {minutes} мин", version = version, minutes = minutes),
        );
        self.watch_trial(id, trial);
        report.message = match previous {
            Some(previous) => crate::tr!("Проба: версия {version} работает {minutes} мин, потом вернётся {previous}. Говорите колонке как обычно.", version = version, minutes = minutes, previous = previous),
            None => crate::tr!("Проба: плагин работает {minutes} мин, потом уйдёт. Говорите колонке как обычно.", minutes = minutes),
        };
        Ok(report)
    }

    /// The trial's end on its time: unless it was kept or ended before.
    fn watch_trial(self: &Arc<Self>, id: &str, trial: Trial) {
        let Some(handle) = self.handle.clone() else { return };
        let (workshop, id) = (self.clone(), id.to_string());
        handle.spawn(async move {
            let left = chrono::DateTime::parse_from_rfc3339(&trial.until)
                .map(|until| (until.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_milliseconds().max(0))
                .unwrap_or(0);
            tokio::time::sleep(std::time::Duration::from_millis(left as u64)).await;
            if workshop.trial(&id).as_ref() != Some(&trial) {
                return;
            }
            if let Err(error) = workshop.end_trial(&id, false, None).await {
                tracing::warn!(target: "plugins", "workshop: trial of {id} not taken back: {}", error.message);
            }
        });
    }

    /// Trials left from before a restart: each ends on its time (at once, if that has passed).
    pub fn resume_trials(self: &Arc<Self>) {
        let ids: Vec<String> = std::fs::read_dir(self.trials_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
            .filter(|id| manifest::valid_id(id))
            .collect();
        for id in ids {
            if let Some(trial) = self.trial(&id) {
                self.watch_trial(&id, trial);
            }
        }
    }

    /// The trial's end: `keep` — its version stays as an install; otherwise the version before comes back (switched
    /// off again if it was off), or the package goes if there was none.
    pub async fn end_trial(&self, id: &str, keep: bool, actor: Option<Actor>) -> Result<String, ApiError> {
        let _turn = self.installing.lock().await;
        let Some(trial) = self.trial(id) else {
            return Err(ApiError::conflict(crate::tr!("Пробы сейчас нет.")));
        };
        self.forget_trial(id);
        if keep {
            self.host.note_line(id, "load", &crate::tr!("проба: версия {version} оставлена", version = trial.version));
            return Ok(crate::tr!("Версия {version} остаётся.", version = trial.version));
        }
        let now = self.host.installed(id).map(|package| package.version());
        if now.as_deref() != Some(trial.version.as_str()) {
            // Something else was installed or removed since: nothing of the trial's to take back.
            return Ok(crate::tr!("Проба закончилась; с тех пор пакет меняли — оставляю как есть."));
        }
        let message = match &trial.previous {
            Some(previous) => {
                self.host.rollback(id, actor.clone()).await?;
                if !trial.was_enabled {
                    self.host.disable(id, actor.clone()).await?;
                }
                crate::tr!("Проба закончилась: вернулась версия {previous}.", previous = previous)
            }
            None => {
                let root = self.host.packages_dir().to_path_buf();
                self.host.forget(id).await?;
                super::install::remove_package(&root, id).map_err(ApiError::internal)?;
                self.host.rescan();
                self.host.announce(id, "removed", None, actor.clone());
                crate::tr!("Проба закончилась: плагин убран.")
            }
        };
        self.host.note_line(id, "load", &crate::tr!("проба версии {version} закончилась", version = trial.version));
        tracing::info!(target: "plugins", "workshop: trial of {id} {} taken back", trial.version);
        Ok(message)
    }

    /// The install: `settings` — the values the person gave in «Примерка» (plain and private), checked against the
    /// draft's manifest and written before the plugin first starts, so it starts with its key.
    async fn install_draft(
        &self,
        id: &str,
        approve: bool,
        settings: &Map<String, Value>,
        actor: Option<Actor>,
        trial: bool,
    ) -> Result<InstallReport, ApiError> {
        let _turn = self.installing.lock().await;
        let folder = self.existing(id)?;
        let report = sandbox::check(&folder, id, self.handle.clone()).await;
        if !report.ok {
            return Err(ApiError::bad_request(crate::tr!(
                "Черновик не ставится: {report}.",
                report = problems_of(&report).join("; ")
            )));
        }
        if report.kind == Some(crate::plugins::manifest::PackageKind::App) {
            return Err(ApiError::bad_request(APP_NOT_A_DRAFT));
        }
        let text = std::fs::read_to_string(folder.join("manifest.json")).map_err(ApiError::internal)?;
        let draft = manifest::parse(&text).map_err(|error| ApiError::bad_request(error.to_string()))?;
        let installed = self.host.installed(id);
        if installed.is_some() {
            let origin = self.host.origin_of(id);
            if !origin.editable() {
                return Err(ApiError::conflict(crate::tr!(
                    "«{id}» — {origin} пакет: его не меняют, а делают свою копию.",
                    id = id,
                    origin = origin.title()
                )));
            }
        }
        // What the admin is asked about: the first install, new rights, new hosts.
        let before: BTreeSet<String> = installed
            .as_ref()
            .map(|package| package.manifest.permissions.iter().map(Permission::name).collect())
            .unwrap_or_default();
        let added: Vec<String> =
            draft.permissions.iter().map(Permission::name).filter(|name| !before.contains(name)).collect();
        let needs = installed.is_none() || !added.is_empty();
        if needs && !approve {
            let approval = Approval {
                first: installed.is_none(),
                permissions: added.iter().filter(|name| !name.starts_with("net:")).cloned().collect(),
                hosts: added.iter().filter_map(|name| name.strip_prefix("net:")).map(str::to_string).collect(),
                budget: draft.budget,
            };
            let message = if approval.first {
                crate::tr!("Первую установку одобряет администратор в пульте: права, хосты и бюджет на экране.")
            } else {
                crate::tr!("Новые права ({added}) одобряет администратор в пульте.", added = added.join(", "))
            };
            return Ok(InstallReport {
                installed: false,
                version: None,
                needs_approval: Some(approval),
                message,
                package: None,
                off: None,
            });
        }
        // The values are checked before anything changes: a wrong one installs nothing.
        let settings = super::controller::check_settings(&draft.settings, settings)?;
        if draft.kind == PackageKind::Plugin {
            self.host
                .room_for(crate::operations::system_memory::folder_mb(&folder))
                .map_err(|why| ApiError::conflict(crate::tr!("Не установить: {why}.", why = why)))?;
        }
        // The version: the draft's, or the next patch when it is taken.
        let root = self.host.packages_dir().to_path_buf();
        let version = next_version(&root, id, &draft.version);
        if version != draft.version {
            let mut value: Value = serde_json::from_str(&text).map_err(ApiError::internal)?;
            value["version"] = Value::String(version.to_string());
            let pretty = serde_json::to_string_pretty(&value).map_err(ApiError::internal)?;
            std::fs::write(folder.join("manifest.json"), format!("{pretty}\n")).map_err(ApiError::internal)?;
        }
        let partial = root.join(format!(".partial-{id}-{version}"));
        let _ = std::fs::remove_dir_all(&partial);
        copy_dir(&folder, &partial).map_err(ApiError::internal)?;
        std::fs::create_dir_all(root.join(id)).map_err(ApiError::internal)?;
        if let Err(error) = std::fs::rename(&partial, root.join(id).join(version.to_string())) {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(ApiError::internal(error));
        }
        // Its settings before it first starts: the plain ones among the settings, a key into the gateway's safe.
        self.host.keep_settings(id, &settings, actor.clone())?;
        self.host.note_installed(id, registry::SOURCE_LOCAL, actor.clone())?;
        if let Some(history) = self.history() {
            history.note_install(
                id,
                &root.join(id).join(version.to_string()),
                &version.to_string(),
                RecordKind::Install,
                Author::of(actor.as_ref(), Who::Agent),
                true,
                trial,
                None,
            );
        }
        prune(&root, id, KEPT_VERSIONS, self.history().map(Arc::as_ref));
        let version = version.to_string();
        self.host.note_line(id, "load", &crate::tr!("мастерская установила версию {version}", version = version));
        self.host.announce(
            id,
            if installed.is_some() { "updated" } else { "installed" },
            Some(version.clone()),
            actor.clone(),
        );
        // Into the event log: who brought the version, and the build that made it.
        let card = self.kept_card(id);
        let work = card.as_ref().and_then(|card| card.work.clone());
        let system = work.as_ref().map(|_| {
            card.as_ref()
                .and_then(|card| card.builder.clone())
                .unwrap_or_else(|| crate::talk::works::WORKSHOP.to_string())
        });
        self.host.note_update(
            id,
            installed.as_ref().map(|package| package.manifest.version.to_string()),
            &version,
            if actor.is_some() { "person" } else { "builder" },
            actor.as_ref(),
            system.as_deref(),
            work.as_deref(),
        );
        let mut message = crate::tr!("Версия {version} установлена.", version = version);
        let mut off = None;
        if draft.kind == PackageKind::Plugin {
            // A new version is put in to work: an app that is off is switched on with it (the hand check of 13.12:
            // «Применить» put in a version of an app that stayed off, and the desk lost it).
            let enabled = self.host.view_one(id).await.map(|view| view.enabled).unwrap_or(false);
            let started = if enabled {
                self.host.reload(id, actor.clone()).await.map(|_| crate::tr!("работает она"))
            } else {
                self.host.enable(id, actor.clone()).await.map(|_| crate::tr!("плагин включён"))
            };
            match started {
                Ok(how) => message = format!("{message} {}.", capitalized(&how)),
                Err(error) => {
                    message = crate::tr!("{message} Но не поднялась: {why}", message = message, why = error.message);
                    off = Some(self.host.tool_taken_by_other(id).unwrap_or(error.message));
                }
            }
        }
        Ok(InstallReport {
            installed: true,
            version: Some(version),
            needs_approval: None,
            message,
            package: self.host.view_one(id).await.ok(),
            off,
        })
    }
}

/// The agent's work on a draft as steps of the app's history: what was changed by hand before it, a step of its own;
/// the work's end, a step with what was asked and the agent's last words.
struct RunSteps(Arc<History>);

impl activity::RunListener for RunSteps {
    fn began(&self, draft: &str) {
        self.0.before_work(draft);
    }

    fn ended(&self, draft: &str, by: activity::By, asked: &str, said: &str) {
        let via = match by {
            activity::By::Voice => "voice",
            activity::By::Panel => "panel",
        };
        let mut meta = StepMeta::new(RecordKind::Step, Author { who: Who::Agent, name: None, via: Some(via.into()) });
        meta.asked = Some(asked.to_string());
        meta.note = Some(said.to_string());
        self.0.step(draft, meta);
    }
}

/// Why a checked draft does not install, each in words.
fn problems_of(report: &CheckReport) -> Vec<String> {
    let mut problems = report.manifest.clone();
    problems.extend(report.code.iter().cloned());
    problems.extend(
        report.missing.iter().map(|handler| crate::tr!("нет функции {handler} в backend.js", handler = handler)),
    );
    problems
}

/// The version an install gets: the draft's own, or the next patch while that one is taken.
fn next_version(root: &Path, id: &str, version: &semver::Version) -> semver::Version {
    let mut version = version.clone();
    while root.join(id).join(version.to_string()).exists() {
        version.patch += 1;
    }
    version
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Versions of a package of one's own beyond the newest `kept` go — into the history first.
fn prune(root: &Path, id: &str, kept: usize, history: Option<&History>) {
    let mut versions: Vec<semver::Version> = std::fs::read_dir(root.join(id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| semver::Version::parse(&name).ok())
        .collect();
    versions.sort_by(|a, b| b.cmp(a));
    for old in versions.into_iter().skip(kept) {
        let dir = root.join(id).join(old.to_string());
        if let Some(history) = history {
            history.ensure_recorded(id, &dir, &old.to_string());
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The keys outside builds were given («Стройка «…»», «Кто строит», gone in docs/plans/agent-first.md, stage 5): none
/// is made now, and one left from before a restart is revoked, so it never reaches the bench unbound.
pub fn revoke_build_keys(keys: &crate::access::ApiKeysService) -> usize {
    let Ok(all) = keys.list() else { return 0 };
    let mut revoked = 0;
    for key in all.iter().filter(|key| !key.revoked && key.name.starts_with("Стройка «")) {
        match keys.revoke(&key.id, None) {
            Ok(_) => revoked += 1,
            Err(error) => {
                tracing::warn!(target: "plugins", "workshop: a build's key is not revoked: {}", error.message)
            }
        }
    }
    revoked
}
