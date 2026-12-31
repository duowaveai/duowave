//! The work systems the home knows (docs/plans/work-systems.md, «The contract»), and the executor that leads their
//! works in the talk layer: `system`. Our own runner stays behind its folder executor (talk/folder.rs), with its
//! budgets, limits and questions; it is here as the system `duowave` for what the contract asks of every system (its
//! places, its agents, the kit). A work of any other system goes through this executor, by the contract's verbs and
//! events only.
//!
//! A work's target is `<system>/<its id there>`. A work the layer starts has a target of its own until the system
//! answers (`<system>/~<the work's id>`); then the system's id, which the layer takes by the work's id.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::FutureExt;
use serde::Serialize;

use super::asked::Kind;
use super::executor::{
    Began, ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Put, Report, Reporter, Started, Told,
};
use super::folder::NamedTask;
use super::layer::AgentReach;
use super::origin::{Activator, Origin};
use super::pack::{self, fill};
use super::system::{
    About, Can, Expects, Outcome, Question, Reply, Start, SystemEvent, SystemReady, SystemState, When, WorkSystem,
    DUOWAVE,
};
use super::works::{End, Work, WorkState};
use crate::core::danger::Danger;
use crate::course;
use crate::utils::time::now_ms;

/// How often the systems that list their works are asked for those begun by hand.
const POLL_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// How long a question of a work stands when its asker did not say how long it waits for the answer.
pub const ASK_FOR: std::time::Duration = std::time::Duration::from_secs(120);
/// The most of an agent's whole answer kept in its work, in bytes.
const DATA_MAX: usize = 64 * 1024;

/// The executor's name in the records.
pub const SYSTEM_EXECUTOR: &str = "system";

/// How often the agents of «Кто берёт задачи» are looked at for ready and away (docs/plans/agent-first.md, §4).
const AGENTS_EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// The order of «Кто берёт задачи» (docs/plans/agent-first.md, §4): the agents' system ids, first first. An agent not
/// in it goes after those that are, by the order out of the box; the simple agent is always last.
pub const AGENTS_ORDER: crate::core::settings::SettingDefinition<Vec<String>> =
    crate::core::settings::SettingDefinition {
        key: "agents.order",
        scope: crate::core::settings::SettingScope::Global,
        description: "Порядок агентов, которые берут задачи",
        sensitive: false,
        parse: |value| serde_json::from_value(value.clone()).ok(),
    };

/// The words a person says any agent by: «Агент, …» is the home's agent, not one of them by its name.
const ANY_AGENT: &[&str] = &["агент", "agent"];

/// An agent of «Кто берёт задачи» as the list and the hand-over see it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedAgent {
    pub id: String,
    pub title: String,
    /// `box` (the built-in one), `turbo` (a box on a Турбо), `linked` (by its address), `simple`.
    pub kind: &'static str,
    /// Ready now: switched on, there and answering. Not checked yet counts as ready.
    pub ready: bool,
    /// It has a computer: a terminal, files, packages. The simple agent has none.
    pub computer: bool,
}

/// The agents' names as «Кто берёт задачи» names them (their own titles: «Агент», «Простой агент», a linked one by its
/// name), two of one name told apart by where they are (the hand check of 11.12, finding 26). «Кто ведёт» and «Шаги»
/// name them so.
pub fn agent_titles(listed: &[ListedAgent]) -> Vec<String> {
    listed
        .iter()
        .map(|agent| match listed.iter().filter(|other| other.title == agent.title).count() {
            1 => agent.title.clone(),
            _ => format!("{} · {}", agent.title, place_of_agent(agent.kind)),
        })
        .collect()
}

/// How an agent's id among the systems begins: `agent-<the key's id>`.
const AGENT_ID: &str = "agent-";

/// What people call one who led a work and is not among the home's systems: our own parts by their names, an agent the
/// home let go of by the word for one. None: its id is all there is to say.
pub fn called_aside(id: &str) -> Option<String> {
    match id {
        super::works::WORKSHOP => Some(crate::tr!(works::workshop)),
        super::works::TOUCH => Some(super::touch::NAME.to_string()),
        _ if id.starts_with(AGENT_ID) => Some(crate::tr!(works::agent)),
        _ => None,
    }
}

/// Where a home's own agent is, as the line under an answer says it.
fn place_of_agent(kind: &str) -> String {
    match kind {
        "turbo" => crate::tr!(placement::turbo),
        "simple" => crate::tr!(works::hub),
        _ => crate::tr!(devices::this_computer),
    }
}

/// The home's agent now: the first ready one of the order, and those skipped before it as away.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HomeAgent {
    pub agent: Option<ListedAgent>,
    pub skipped: Vec<ListedAgent>,
}

/// Where an agent stands in the order out of the box: the built-in box, boxes on a Турбо, agents by their address,
/// the simple agent.
fn kind_of(id: &str, can: &Can) -> &'static str {
    if can.hub {
        "simple"
    } else if id.contains('@') {
        "turbo"
    } else if can.build {
        "box"
    } else {
        "linked"
    }
}

fn rank_of(kind: &str) -> u8 {
    match kind {
        "box" => 0,
        "turbo" => 1,
        "linked" => 2,
        _ => 3,
    }
}

/// The system of a target: what comes before its first `/`.
pub fn system_of(target: &str) -> Option<&str> {
    target.split_once('/').map(|(system, _)| system).filter(|system| !system.is_empty())
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A place as a person names it: the folder's last name («projects/site» → «site»); a name stays itself.
pub fn folder_name(place: &str) -> String {
    let trimmed = place.trim().trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).to_string()
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The systems of this gateway: ours and those whose cards are installed. One of an id at a time.
#[derive(Default)]
pub struct Systems {
    list: RwLock<Vec<Arc<dyn WorkSystem>>>,
    /// Who hears every system's events: told to each system as it joins.
    listeners: RwLock<Vec<super::system::SystemListener>>,
    /// The systems of cards installed later (a card's block `system`) are looked for anew before a look at the list,
    /// at most once in `REFRESH_EVERY`.
    refresh: OnceLock<Arc<dyn Fn() + Send + Sync>>,
    refreshed: Mutex<Option<std::time::Instant>>,
    /// The last events of every system, numbered (stage 9): what a hub asks this computer for over the home link.
    journal: Arc<Mutex<std::collections::VecDeque<Journaled>>>,
    next_event: Arc<AtomicU64>,
}

/// An event as the journal keeps it: its number, its system, the event.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Journaled {
    pub n: u64,
    pub system: String,
    pub event: super::system::SystemEvent,
}

/// How many events the journal keeps.
const JOURNAL: usize = 300;

/// A work folder of a Турбо as the hub sees it (stage 9): its helper's entry, the folder, and who does its works by
/// that computer's own setup.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, serde::Deserialize)]
pub struct RemoteFolder {
    pub entry: String,
    pub folder: String,
    pub name: String,
    pub path: String,
    /// The system that gets its works there, as this hub calls it: `<system>@<entry>`.
    pub system: String,
}

/// The Турбо's folders now, as the home floor keeps them.
pub type RemoteFolders = Arc<dyn Fn() -> Vec<RemoteFolder> + Send + Sync>;

/// How often the cards' systems are looked for anew.
const REFRESH_EVERY: Duration = Duration::from_secs(3);
/// How long a stop waits for a system to name the work it was just given.
const NAMED_WITHIN: Duration = Duration::from_secs(20);

/// A system as the panel shows it: who it is, what it can, whether it is ready.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemView {
    #[serde(flatten)]
    pub about: About,
    pub can: Can,
    pub ready: SystemReady,
}

impl Systems {
    pub fn new() -> Arc<Systems> {
        let systems = Arc::new(Systems::default());
        // Every system's events into the journal, numbered.
        let (journal, next) = (systems.journal.clone(), systems.next_event.clone());
        systems.listen(Arc::new(move |system: &str, event: super::system::SystemEvent| {
            let n = next.fetch_add(1, Ordering::Relaxed) + 1;
            let mut journal = locked(&journal);
            journal.push_back(Journaled { n, system: system.to_string(), event });
            while journal.len() > JOURNAL {
                journal.pop_front();
            }
        }));
        systems
    }

    /// The events after number `since`, and the last number (stage 9).
    pub fn journal_since(&self, since: u64) -> (Vec<Journaled>, u64) {
        let journal = locked(&self.journal);
        let events = journal.iter().filter(|kept| kept.n > since).cloned().collect();
        (events, self.next_event.load(Ordering::Relaxed))
    }

    /// A system joins, in place of one of its id.
    pub fn add(&self, system: Arc<dyn WorkSystem>) {
        for listener in read(&self.listeners).iter() {
            system.listen(listener.clone());
        }
        let mut list = write(&self.list);
        list.retain(|known| known.id() != system.id());
        list.push(system);
    }

    /// A system leaves (its card was removed).
    pub fn remove(&self, id: &str) {
        write(&self.list).retain(|known| known.id() != id);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn WorkSystem>> {
        self.fresh();
        read(&self.list).iter().find(|system| system.id() == id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn WorkSystem>> {
        self.fresh();
        read(&self.list).clone()
    }

    /// Every system's names as people say them: its title and its names (for «Чутьё»'s options, stage 7).
    pub fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for system in self.all() {
            let about = system.about();
            for name in std::iter::once(about.title).chain(about.names) {
                if !name.trim().is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// What looks for the cards' systems anew (it adds and removes them here).
    pub fn set_refresh(&self, refresh: Arc<dyn Fn() + Send + Sync>) {
        let _ = self.refresh.set(refresh);
    }

    fn fresh(&self) {
        let Some(refresh) = self.refresh.get() else { return };
        {
            let mut at = locked(&self.refreshed);
            if at.is_some_and(|at| at.elapsed() < REFRESH_EVERY) {
                return;
            }
            *at = Some(std::time::Instant::now());
        }
        refresh();
    }

    /// Every system's events go here from now on, those of systems that join later too.
    pub fn listen(&self, listener: super::system::SystemListener) {
        for system in read(&self.list).iter() {
            system.listen(listener.clone());
        }
        write(&self.listeners).push(listener);
    }

    /// What the panel shows of each.
    pub async fn views(&self) -> Vec<SystemView> {
        let mut views = Vec::new();
        for system in self.all() {
            views.push(SystemView { about: system.about(), can: system.can(), ready: system.ready().await });
        }
        views
    }
}

/// What is known of a work of a system: told by its events, or by its start.
#[derive(Debug, Clone)]
struct Known {
    state: SystemState,
    line: Option<String>,
    /// What it does now, while it goes (docs/plans/chat-flow.md, section 1).
    doing: Option<crate::door::Doing>,
    outcome: Option<Outcome>,
    usd_micro: Option<u64>,
    /// Where it works, as the system said: a folder (docs/plans/works-context.md, the index).
    place: Option<String>,
}

/// The executor of the works of every system but ours.
/// A system that takes works with no folder, as «Распределитель»'s card of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCard {
    pub id: String,
    pub title: String,
    pub names: Vec<String>,
    /// There now: a system on a Турбо that sleeps is not.
    pub present: bool,
}

pub struct SystemExecutor {
    systems: Arc<Systems>,
    me: Weak<SystemExecutor>,
    layer: Weak<super::TalkLayer>,
    /// The question each work's system waits on, by the layer's target.
    questions: Mutex<HashMap<String, Question>>,
    /// Where «who gets a work» is kept (router/who.rs); none — ours for every work.
    settings: OnceLock<Arc<crate::settings::SettingsService>>,
    /// The work folder of a work given to a system, by the work's id, until its start finds the system's place.
    staged: Mutex<HashMap<String, String>>,
    /// The work folder of each work given to a system from here, by the work's id: «добавить туда».
    in_folder: Mutex<HashMap<String, String>>,
    /// The ended work a work goes on, by the work's id: the system's id of it («вдогонку» after the end).
    after: Mutex<HashMap<String, String>>,
    /// The whole task a work begins with when it is more than its record keeps (a handoff's brief, lessons before the
    /// task), by the work's id, until its start.
    tasks: Mutex<HashMap<String, String>>,
    /// The words said before a task in the talk it was asked for in (task_memory.rs), by the work's id, until its
    /// start. In memory, as those words were: after a restart they are forgotten.
    before: Mutex<HashMap<String, String>>,
    /// The person's own words a work goes on with, by the work's id, until its start: kept if its agent is away.
    words: Mutex<HashMap<String, String>>,
    /// A station as the hub (stage 9): the Турбо's folders, from the home floor.
    remote_folders: OnceLock<RemoteFolders>,
    reports: OnceLock<Reporter>,
    known: Mutex<HashMap<String, Known>>,
    /// The targets of works the layer started → their id in the system, once it answered.
    ids: Mutex<HashMap<String, String>>,
    /// The runs over while a start was being answered, for each such start by its work: a run that short ends before
    /// its work is told where it is, and its end finds no work then.
    over_early: Mutex<HashMap<String, Vec<Over>>>,
    /// Events of kinds the contract has no use for yet.
    unknown: AtomicU64,
    /// Whether each agent of «Кто берёт задачи» was ready at the last look: a change writes `agent.state`.
    seen_agents: Mutex<HashMap<String, bool>>,
    /// The works handed to the home's agent, not to one named, until their start answers: one whose agent turns out
    /// away goes on to the next of «Кто берёт задачи» (the hand check of 09.12, finding 15).
    home_handed: Mutex<std::collections::HashSet<String>>,
}

/// A run that is over, by the layer's target of it.
#[derive(Debug, Clone)]
struct Over {
    at: String,
    state: SystemState,
    line: Option<String>,
}

/// A system's state as the layer's record keeps it.
fn work_state(state: SystemState) -> WorkState {
    match state {
        SystemState::Queued => WorkState::Queued,
        SystemState::Working | SystemState::WaitsPerson | SystemState::WaitsLimit => WorkState::Working,
        SystemState::Ready => WorkState::Ready,
        SystemState::Unfinished => WorkState::Unfinished,
        SystemState::Failed => WorkState::Failed,
        SystemState::Stopped => WorkState::Stopped,
        SystemState::Interrupted => WorkState::Interrupted,
    }
}

/// Whether a system can begin a work from a brief: it begins works, and it is not an agent of its own linked by its
/// address (Hermes cannot start from a brief, Beacon's notes; docs/plans/course-and-lessons.md, section 3).
fn takes_brief(system: &dyn WorkSystem) -> bool {
    system.can().start && system.about().plug != "agent-link"
}

#[cfg(test)]
tokio::task_local! {
    /// Within it a system answers before the one that asked it goes on (`beside`).
    static ANSWERS_FIRST: ();
}

/// A future run beside the caller: the executor's verbs are not async, the systems' are. Another thread may take it, and
/// it may come to its end before the caller's next line.
fn beside(future: impl std::future::Future<Output = ()> + Send + 'static) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
    #[cfg(test)]
    if ANSWERS_FIRST.try_with(|_| ()).is_ok() {
        std::thread::scope(|scope| {
            scope.spawn(|| handle.block_on(ANSWERS_FIRST.scope((), future)));
        });
        return;
    }
    handle.spawn(future);
}

impl SystemExecutor {
    /// A task's words with the files they name where its agent may change them (`Results::with_copies`).
    fn with_copies(&self, work: &Work, text: String) -> String {
        let Some(layer) = self.layer.upgrade() else { return text };
        let Some(results) = layer.results() else { return text };
        results.with_copies(work, &text, pack::of(layer.lang_of_work(work)).files.brief)
    }

    /// Who a work is given to after «Передала», in the line's language: DuoWave's own agent by the pack's word
    /// («агенту», «the agent»), another system by its form (`who_to`).
    pub fn to_in(&self, work: &Work, pack: &pack::Pack) -> Option<String> {
        let system = work.target.as_deref().and_then(system_of).or(work.system.as_deref())?;
        let about = self.systems.get(system)?.about();
        Some(match about.to {
            Some(_) if about.plug == "agent-link" => pack.work.system.agent_to.to_string(),
            Some(to) => to,
            None => about.title,
        })
    }

    /// The executor joins the layer and hears every system of the registry; with `poll`, the systems that list their
    /// works are asked every minute for those begun by hand (none in tests: they would list this computer's own).
    pub fn new(layer: &Arc<super::TalkLayer>, systems: &Arc<Systems>, poll: bool) -> Arc<SystemExecutor> {
        let executor = Arc::new_cyclic(|me| SystemExecutor {
            systems: systems.clone(),
            me: me.clone(),
            layer: Arc::downgrade(layer),
            questions: Mutex::new(HashMap::new()),
            settings: OnceLock::new(),
            staged: Mutex::new(HashMap::new()),
            in_folder: Mutex::new(HashMap::new()),
            after: Mutex::new(HashMap::new()),
            tasks: Mutex::new(HashMap::new()),
            before: Mutex::new(HashMap::new()),
            words: Mutex::new(HashMap::new()),
            remote_folders: OnceLock::new(),
            reports: OnceLock::new(),
            known: Mutex::new(HashMap::new()),
            ids: Mutex::new(HashMap::new()),
            over_early: Mutex::new(HashMap::new()),
            unknown: AtomicU64::new(0),
            seen_agents: Mutex::new(HashMap::new()),
            home_handed: Mutex::new(std::collections::HashSet::new()),
        });
        layer.add_executor(executor.clone());
        layer.set_systems(&executor);
        let me = Arc::downgrade(&executor);
        systems.listen(Arc::new(move |system: &str, event: SystemEvent| {
            if let Some(executor) = me.upgrade() {
                executor.heard(system, event);
            }
        }));
        // The agents of «Кто берёт задачи», looked at for ready and away: a change writes `agent.state` and starts the
        // works that wait for that agent.
        let me = Arc::downgrade(&executor);
        beside(async move {
            if !poll {
                return;
            }
            let mut ticker = tokio::time::interval(AGENTS_EVERY);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let Some(executor) = me.upgrade() else { break };
                if !executor.held() {
                    executor.agents_seen();
                }
            }
        });
        // Works begun by hand in the systems that list them: found on a slow poll (and when the system reports them
        // by itself, at once).
        let me = Arc::downgrade(&executor);
        beside(async move {
            if !poll {
                return;
            }
            // The first look a minute after the start, not at it.
            let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + POLL_EVERY, POLL_EVERY);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let Some(executor) = me.upgrade() else { break };
                if !executor.held() {
                    executor.poll().await;
                }
            }
        });
        executor
    }

    /// A move of the hub holds the home: the systems are looked at after it.
    fn held(&self) -> bool {
        self.layer.upgrade().is_some_and(|layer| layer.held())
    }

    /// The works the systems list now: one begun outside and going is new to the layer; a known one that the system
    /// shows ended has ended.
    pub async fn poll(&self) {
        for system in self.systems.all() {
            let id = system.id();
            if id == DUOWAVE || !system.can().list || !system.ready().await.ready {
                continue;
            }
            for seen in system.list().await {
                let target = format!("{id}/{}", seen.id);
                let known = locked(&self.known).get(&target).map(|known| known.state);
                // Whether it waits for its person or goes on, as the list says: a session no hook tells of would keep
                // the words of its last wait (finding 25 of the hand checks of 26.12). One whose question is known here
                // is told by its question.
                let waits = |state: SystemState| state == SystemState::WaitsPerson;
                if let Some(was) = known.filter(|was| was.going() && seen.outside && seen.state.going()) {
                    if waits(was) != waits(seen.state) && !locked(&self.questions).contains_key(&target) {
                        self.keep(&target, |known| {
                            known.state = seen.state;
                            known.line = seen.line.clone();
                        });
                        if let Some(layer) = self.layer.upgrade() {
                            if let Some(work) = layer.work_of(SYSTEM_EXECUTOR, &target) {
                                layer.doing_moved(&work);
                            }
                        }
                    }
                    continue;
                }
                match known {
                    None if seen.outside && seen.state.going() => self.heard(&id, SystemEvent::Began { seen }),
                    // A session run by hand that ended and works again — its next turn — is a work again: the layer
                    // makes it one more run of the same thing (the live check of 05.12: busy sessions stayed out of
                    // «Работы» until a restart).
                    Some(state) if !state.going() && seen.outside && seen.state.going() => {
                        self.heard(&id, SystemEvent::Began { seen })
                    }
                    Some(state) if state.going() && !seen.state.going() => {
                        self.heard(&id, SystemEvent::State { work: seen.id, state: seen.state, line: seen.line })
                    }
                    _ => {}
                }
            }
        }
        // The folders sessions run in: the helper makes project cards of those seen twice.
        let places = self.places_seen_twice();
        if places.is_empty() {
            return;
        }
        if let Some(port) = self.layer.upgrade().and_then(|layer| layer.folders()).and_then(|folders| folders.giving())
        {
            port.seen_places(places);
        }
    }

    /// How many events of kinds not known came so far.
    pub fn unknown(&self) -> u64 {
        self.unknown.load(Ordering::Relaxed)
    }

    /// Where «who gets a work» is kept.
    pub fn set_settings(&self, settings: Arc<crate::settings::SettingsService>) {
        let _ = self.settings.set(settings);
    }

    /// Who gets the works now: the home's default and the folders' own.
    pub fn setup(&self) -> crate::router::who::WorkSystemsSetup {
        self.settings
            .get()
            .and_then(|settings| settings.get(&crate::router::who::WORK_SYSTEMS, None))
            .unwrap_or_default()
    }

    /// The talk layer this leads works for; none once it is gone.
    pub(super) fn layer(&self) -> Option<Arc<super::TalkLayer>> {
        self.layer.upgrade()
    }

    /// Not turned off in «Программы с ИИ»: works may go to it.
    pub fn given(&self, id: &str) -> bool {
        !self.setup().off.contains(id)
    }

    /// A system said by its name, title or id that can begin works: «попроси bb», «а это дай T3».
    pub fn named(&self, said: &str) -> Option<String> {
        let said = said.trim().to_lowercase();
        let off = self.setup().off;
        self.systems.all().into_iter().find_map(|system| {
            let about = system.about();
            let fits = about.id.to_lowercase() == said
                || about.title.to_lowercase() == said
                || about.names.iter().any(|name| name.to_lowercase() == said);
            (fits && system.can().start && about.id != DUOWAVE && !off.contains(&about.id)).then_some(about.id)
        })
    }

    /// A system named anywhere in a phrase, as a whole word or words: «в папке сайт дай т3 код …».
    pub fn named_in(&self, phrase: &str) -> Option<String> {
        let phrase = format!(" {} ", phrase.to_lowercase());
        let off = self.setup().off;
        self.systems.all().into_iter().find_map(|system| {
            let about = system.about();
            let names = std::iter::once(about.title.clone()).chain(about.names.iter().cloned());
            let said = names
                .map(|name| name.to_lowercase())
                .filter(|name| name.chars().count() > 1)
                .any(|name| phrase.contains(&format!(" {name} ")));
            (said && system.can().start && about.id != DUOWAVE && !off.contains(&about.id)).then_some(about.id)
        })
    }

    /// The system for a work in this folder: the one named, the folder's own, the home's default, ours.
    pub fn who_gets(&self, named: Option<&str>, folder: &str) -> String {
        let setup = self.setup();
        let who = crate::router::who::who_gets(&setup, named, Some(folder)).to_string();
        // A system no longer there gives the work back to ours.
        if who != DUOWAVE && self.systems.get(&who).is_none() {
            return DUOWAVE.to_string();
        }
        who
    }

    /// The work folder a work given to a system begins in.
    pub fn stage(&self, work: &str, folder: &str) {
        locked(&self.staged).insert(work.to_string(), folder.to_string());
        locked(&self.in_folder).insert(work.to_string(), folder.to_string());
    }

    /// A new turn of a work that goes on, after its last one, with `text` for its agent.
    fn new_turn(&self, work: &Work, text: &str) -> Result<(), String> {
        let (_, id) = work
            .target
            .as_deref()
            .and_then(|target| self.resolve(target))
            .ok_or_else(|| "no such work there".to_string())?;
        self.follow(&work.id, &id);
        self.stage_task(&work.id, text);
        Executor::start(self, work).inspect_err(|_| {
            locked(&self.after).remove(&work.id);
            locked(&self.tasks).remove(&work.id);
        })?;
        Ok(())
    }

    /// The ended work `after` (its id in the system) that the work `work` goes on.
    pub fn follow(&self, work: &str, after: &str) {
        locked(&self.after).insert(work.to_string(), after.to_string());
    }

    /// The whole task the work `work` begins with, in place of its record's brief.
    pub fn stage_task(&self, work: &str, task: &str) {
        locked(&self.tasks).insert(work.to_string(), task.to_string());
    }

    /// What was said in its talk just before the task: its doer reads what the task's words point at.
    pub fn stage_before(&self, work: &str, words: &str) {
        locked(&self.before).insert(work.to_string(), words.to_string());
    }

    /// The last run of a work's task that this system made and holds the talk of: the next one goes on from it.
    fn own_run_before(&self, work: &Work, system: &str) -> Option<(Work, String)> {
        let runs = self.layer.upgrade()?.works().in_task(&work.task);
        let own = |run: &Work| run.id != work.id && run.ended() && run.system.as_deref() == Some(system);
        runs.into_iter().rev().filter(own).find_map(|run| {
            let (_, id) = run.target.as_deref().and_then(|target| self.resolve(target))?;
            Some((run, id))
        })
    }

    /// Whether the system of an ended work takes its task on after the end: it is there, and goes on so.
    pub fn takes_on(&self, work: &Work) -> bool {
        let system = work.system.as_deref().and_then(|system| self.systems.get(system));
        system.is_some_and(|system| system.present() && system.can().anywhere && system.can().start)
    }

    /// The work is handed to the home's agent, not to one named: if that agent turns out away at the start, the work
    /// goes on to the next.
    pub fn handed_home(&self, work: &str) {
        locked(&self.home_handed).insert(work.to_string());
    }

    /// A work handed to the home's agent whose start found it away (`from`): it begins again at the next ready agent of
    /// «Кто берёт задачи», with `route` «away» written. False when there is none, and the work ends failed as before.
    /// `began`: what it was to begin with; the next agent gets the same.
    fn fall_through(&self, work: &str, from: &str, began: Begun) -> bool {
        let Some(next) = self.home_agent().agent.filter(|agent| agent.id != from) else { return false };
        let Some(layer) = self.layer.upgrade() else { return false };
        let Some(work) = layer.works.update(work, |work| work.system = Some(next.id.clone())) else { return false };
        tracing::info!(target: "talk", "{}: {from} is away at the start, the work goes to {}", work.id, next.id);
        self.record_skipped(&work);
        let task = match self.away_note(&next.id) {
            Some(note) => format!("{}\n\n{note}", began.task),
            None => began.task,
        };
        self.stage_task(&work.id, &task);
        if let Some(before) = &began.before {
            self.stage_before(&work.id, before);
        }
        match Executor::start(self, &work) {
            Ok(_) => true,
            Err(why) => {
                tracing::warn!(target: "talk", "{}: the next agent did not start it: {why}", work.id);
                false
            }
        }
    }

    /// The systems that take works with no folder, as «Распределитель» offers them (docs/plans/always-on.md, section
    /// 6): their ids, titles, names, and whether they are there now.
    pub fn agents(&self) -> Vec<AgentCard> {
        self.systems
            .all()
            .into_iter()
            // The simple agent is the home's last in its order, not a card to weigh (until «Чутьё» decides, stage 4).
            .filter(|system| system.id() != DUOWAVE && system.can().anywhere && system.can().start && !system.can().hub)
            .map(|system| {
                let about = system.about();
                AgentCard { id: about.id, title: about.title, names: about.names, present: system.present() }
            })
            .collect()
    }

    /// «Кто берёт задачи» (docs/plans/agent-first.md, §4): the agents the home's order gives a task no one named, in
    /// that order. The order out of the box: the built-in box, boxes on a Турбо, agents by their address that take
    /// tasks; `agents.order` puts them otherwise; the simple agent is always last.
    pub fn listed_agents(&self) -> Vec<ListedAgent> {
        let order: Vec<String> =
            self.settings.get().and_then(|settings| settings.get(&AGENTS_ORDER, None)).unwrap_or_default();
        let mut listed: Vec<(usize, u8, ListedAgent)> = self
            .systems
            .all()
            .into_iter()
            .filter_map(|system| {
                let (id, can) = (system.id(), system.can());
                // A Турбо's agent too only with «Брать задачи» there: its built-in one always, one by address when
                // switched on at the Турбо. A Турбо gives the hub no simple agent of its own.
                if id == DUOWAVE || !can.anywhere || !can.start || !(can.takes || can.hub) {
                    return None;
                }
                let kind = kind_of(&id, &can);
                let at = if kind == "simple" {
                    usize::MAX
                } else {
                    order.iter().position(|kept| *kept == id).unwrap_or(usize::MAX - 1)
                };
                let agent = ListedAgent {
                    title: system.about().title,
                    kind,
                    ready: system.present(),
                    computer: kind != "simple",
                    id,
                };
                Some((at, rank_of(kind), agent))
            })
            .collect();
        listed.sort_by(|a, b| (a.0, a.1, &a.2.id).cmp(&(b.0, b.1, &b.2.id)));
        listed.into_iter().map(|(_, _, agent)| agent).collect()
    }

    /// The home's agent now (docs/plans/agent-first.md, §4): the first of «Кто берёт задачи» that is ready, with the
    /// ones skipped before it. None ready: no agent.
    pub fn home_agent(&self) -> HomeAgent {
        let mut home = HomeAgent::default();
        for agent in self.listed_agents() {
            if agent.ready {
                home.agent = Some(agent);
                break;
            }
            home.skipped.push(agent);
        }
        home
    }

    /// A task that went past agents away (docs/plans/agent-first.md, §6), written down as `route` on the work's course
    /// and shown in its «Что было»: who took it, who was passed over and why. Nothing when `work`'s agent is not the
    /// home's agent now, or none was passed over.
    pub fn record_skipped(&self, work: &Work) {
        let Some(system) = work.system.as_deref() else { return };
        let home = self.home_agent();
        let Some(taker) = home.agent.filter(|agent| agent.id == system) else { return };
        if home.skipped.is_empty() {
            return;
        }
        let Some(db) = self.layer.upgrade().and_then(|layer| layer.works.db().cloned()) else { return };
        let away = home.skipped.iter().map(|agent| agent.title.as_str()).collect::<Vec<_>>().join(", ");
        let skipped = home.skipped.iter().map(|agent| agent.id.as_str()).collect::<Vec<_>>();
        tracing::info!(target: "talk", "{} takes {} while {away} is away", taker.id, work.id);
        let event = course::Event::new(
            work.course.clone().unwrap_or_else(|| course::NONE.into()),
            course::kinds::ROUTE,
            course::DUOWAVE.to_string(),
            course::How::Seen,
        )
        .work(work.id.clone())
        .system(taker.id.clone())
        .text(crate::tr!(own_agent::taker_because_away, taker = taker.title, away = away))
        .data(serde_json::json!({ "executor": taker.id, "why": "away", "skipped": skipped, "kind": "agent" }));
        db.course().write(event);
    }

    /// «Кто берёт задачи» put in a new order by the person (`agents.order`): only agents of the list, each once; the
    /// simple agent stays last whatever was sent. Written down as `agent.state` (rule 4).
    pub fn set_order(
        &self,
        order: &[String],
        actor: Option<crate::core::events::Actor>,
    ) -> Result<Vec<ListedAgent>, String> {
        let listed = self.listed_agents();
        let mut kept: Vec<String> = Vec::new();
        for id in order {
            if !listed.iter().any(|agent| &agent.id == id) {
                return Err(format!("no agent «{id}» in the list"));
            }
            if !kept.contains(id) {
                kept.push(id.clone());
            }
        }
        let settings = self.settings.get().ok_or("the settings are not ready")?;
        settings.set(&AGENTS_ORDER, &kept, actor).map_err(|error| error.message)?;
        let layer = self.layer.upgrade();
        if let Some(db) = layer.as_ref().and_then(|layer| layer.works.db()) {
            let event = course::Event::new(
                course::course_or_new(None),
                course::kinds::AGENT_STATE,
                course::DUOWAVE.to_string(),
                course::How::Said,
            )
            .data(serde_json::json!({ "order": kept }));
            db.course().write(event);
        }
        Ok(self.listed_agents())
    }

    /// The agents looked at: each change of ready or away writes `agent.state`, and each agent ready now starts the
    /// works that wait for it — on every look, not only on a change: an agent away and back between two looks, or a
    /// work queued while its agent was seen ready, must not wait for ever.
    pub fn agents_seen(&self) {
        let listed = self.listed_agents();
        let mut changed = Vec::new();
        {
            let mut seen = locked(&self.seen_agents);
            for agent in &listed {
                if seen.insert(agent.id.clone(), agent.ready) != Some(agent.ready) {
                    changed.push(agent.clone());
                }
            }
        }
        let Some(layer) = self.layer.upgrade() else { return };
        for agent in changed {
            tracing::info!(target: "talk", "agent {} is {}", agent.id, if agent.ready { "ready" } else { "away" });
            if let Some(db) = layer.works.db() {
                let why = (!agent.ready).then_some("away");
                let event = course::Event::new(
                    course::course_or_new(None),
                    course::kinds::AGENT_STATE,
                    course::DUOWAVE.to_string(),
                    course::How::Seen,
                )
                .system(agent.id.clone())
                .data(serde_json::json!({ "agent": agent.id, "ready": agent.ready, "why": why }));
                db.course().write(event);
            }
        }
        for agent in listed.iter().filter(|agent| agent.ready) {
            layer.agent_ready(&agent.id);
        }
        layer.go_on_waiting();
    }

    /// `wait_for_computer` (docs/plans/agent-first.md, §6): a part of a task that needs a computer, given to the first
    /// agent of «Кто берёт задачи» that has one. It starts now when that agent is ready, else it waits in the queue
    /// until it is. `from`: the work that asked; the new one goes on its course, and `handoff` (`way: wait`) says so.
    pub fn wait_for_computer(&self, origin: Origin, task: &str, from: Option<&str>) -> Result<Work, String> {
        let layer = self.layer.upgrade().ok_or("the hub is stopping")?;
        let task = task.trim();
        if task.is_empty() {
            return Err("the field task is needed".into());
        }
        let agent = self
            .listed_agents()
            .into_iter()
            .find(|agent| agent.computer)
            .ok_or("no agent of this home has a computer: say what you could not do")?;
        // The work that asked: by its id, or by the id the agent knows it by (`dw-…`, its note's).
        let left = from.map(str::trim).filter(|id| !id.is_empty()).and_then(|id| {
            layer.works.get(id).or_else(|| {
                let tail = format!("/{id}");
                layer
                    .works
                    .all(None, None)
                    .into_iter()
                    .find(|work| work.target.as_deref().is_some_and(|at| at.ends_with(&tail)))
            })
        });
        // It is a part of what the person asked: its result comes where they asked, not only into the task's page
        // (26.12: the film was cut, and the chat still said «начнётся, когда вернётся Агент»). The rights stay the asker's.
        let mut origin = origin;
        if let Some(asked) = left.as_ref().map(|left| left.origin.clone()) {
            (origin.who, origin.device, origin.thread) = (asked.who, asked.device, asked.thread);
            (origin.task, origin.character, origin.language) = (asked.task, asked.character, asked.language);
        }
        let work = layer.works.create(super::works::NewWork {
            kind: super::works::SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title: super::folder::title_of(task),
            brief: task.to_string(),
            origin,
            again: false,
        });
        let mut work = layer.works.update(&work.id, |work| work.system = Some(agent.id.clone())).unwrap_or(work);
        if let Some(left) = left {
            work = layer.works.link(&work.id, left.course.clone(), Some(left.id.clone()), true).unwrap_or(work);
            if let Some(db) = layer.works.db() {
                let course = left.course.clone().unwrap_or_else(|| course::NONE.to_string());
                let data = serde_json::json!({ "to_work": work.id, "to_system": agent.id, "way": "wait" });
                let mut event = course::Event::new(course, course::kinds::HANDOFF, course::DUOWAVE, course::How::Seen)
                    .work(left.id.clone())
                    .data(data);
                if let Some(system) = left.system.clone() {
                    event = event.system(system);
                }
                db.course().write(event);
            }
        }
        if agent.ready {
            return layer.launch(work).map_err(|refusal| format!("{refusal:?}"));
        }
        tracing::info!(target: "talk", "work {} waits for {}", work.id, agent.id);
        layer.wait_for_agent(&work, &agent.id);
        Ok(layer.works.get(&work.id).unwrap_or(work))
    }

    /// The note for an agent that takes a task while the home's first agent is away (docs/plans/agent-first.md, §6):
    /// none when `system` is the first, or has a computer itself.
    pub fn away_note(&self, system: &str) -> Option<String> {
        let listed = self.listed_agents();
        let first = listed.first()?;
        let taker = listed.iter().find(|agent| agent.id == system)?;
        if first.id == system || first.ready || taker.computer {
            return None;
        }
        Some(format!(
            "The home's first agent, {}, is away. If a part of this task needs a computer (a terminal, files, \
             packages, building or running code), finish what you can and call wait_for_computer with that part.",
            first.title
        ))
    }

    /// The agent a task goes to when the person said «Агент, …» and named none of them: the home's agent. `system` is
    /// the one the words found; it stays when it was named by a name of its own («попроси Гермеса»).
    pub fn home_agent_for(&self, system: &str, said: &str) -> String {
        let named = self.systems.get(system).is_some_and(|known| {
            let about = known.about();
            let words = format!(" {} ", crate::memory::text::normalize(said));
            std::iter::once(about.title).chain(about.names).any(|name| {
                let name = crate::memory::text::normalize(&name);
                !ANY_AGENT.contains(&name.as_str()) && name.chars().count() > 1 && words.contains(&format!(" {name}"))
            })
        });
        if named {
            return system.to_string();
        }
        self.home_agent().agent.map(|agent| agent.id).unwrap_or_else(|| system.to_string())
    }

    /// The agent a phrase names at its start (docs/plans/agent-first.md, §2, «The words step»): «агент, …» names the
    /// home's agent, a card's title or name names that agent. `Some(None)`: the home's agent; `Some(Some(id))`: that
    /// one; None: no agent is named.
    pub fn named_agent(&self, said: &str) -> Option<Option<String>> {
        let words = crate::memory::text::normalize(said);
        let first = words.split_whitespace().next()?;
        if ANY_AGENT.contains(&first) {
            return Some(None);
        }
        let words = format!("{words} ");
        self.listed_agents().into_iter().find_map(|agent| {
            let about = self.systems.get(&agent.id)?.about();
            std::iter::once(about.title).chain(about.names).find_map(|name| {
                let name = crate::memory::text::normalize(&name);
                (name.chars().count() > 1
                    && !ANY_AGENT.contains(&name.as_str())
                    && words.starts_with(&format!("{name} ")))
                .then(|| Some(agent.id.clone()))
            })
        })
    }

    /// The systems that take works with no folder (agents of their own, docs/plans/own-agent/first-version.md): their
    /// titles and names.
    pub fn anywhere(&self) -> Vec<(String, Vec<String>)> {
        self.systems
            .all()
            .into_iter()
            .filter(|system| system.id() != DUOWAVE && system.can().anywhere && system.can().start)
            .map(|system| {
                let about = system.about();
                (about.title, about.names)
            })
            .collect()
    }

    /// A system that takes works with no folder, said in a phrase: its title or a name, as whole words or by the stems
    /// of its words («попроси Гермеса» — «Гермес»).
    pub fn anywhere_in(&self, phrase: &str) -> Option<String> {
        self.named_by(phrase, |can| can.anywhere && can.start)
    }

    /// Any system of the registry said in a phrase, by its title or a name — whatever it can: Claude Code run by
    /// hand, bb, T3 Code, an agent, the systems of cards to come («как там клод код», «что у бэбэ»). Ours is not one:
    /// «DuoWave» is the home itself. None with no system connected.
    pub fn said_in(&self, phrase: &str) -> Option<String> {
        self.named_by(phrase, |_| true)
    }

    fn named_by(&self, phrase: &str, fits: impl Fn(&super::system::Can) -> bool) -> Option<String> {
        let said = super::work_tools::stems(phrase);
        let words = format!(" {} ", crate::memory::text::normalize(phrase));
        self.systems.all().into_iter().find_map(|system| {
            let (about, can) = (system.about(), system.can());
            if about.id == DUOWAVE || !fits(&can) {
                return None;
            }
            let mut names = std::iter::once(about.title.clone()).chain(about.names.iter().cloned());
            let named = names.any(|name| {
                let name = crate::memory::text::normalize(&name);
                if name.chars().count() < 2 {
                    return false;
                }
                let stems = super::work_tools::stems(&name);
                words.contains(&format!(" {name} ")) || (!stems.is_empty() && stems.is_subset(&said))
            });
            named.then_some(about.id)
        })
    }

    /// Who does a work and where, for the block «Сейчас» (docs/plans/works-context.md, the index): the system's title
    /// and the folder's name — the work folder it was given in, or the place the system named. None: not a system's
    /// work, or a system no longer there.
    pub fn about_work(&self, work: &super::works::Work) -> Option<(String, Option<String>)> {
        let target = work.target.as_deref()?;
        let system = self.systems.get(system_of(target)?)?;
        let folder = locked(&self.in_folder).get(&work.id).cloned().or_else(|| {
            let known = locked(&self.known);
            let real =
                locked(&self.ids).get(target).map(|id| format!("{}/{id}", system_of(target).unwrap_or_default()));
            known.get(target).or_else(|| real.and_then(|real| known.get(&real))).and_then(|known| known.place.clone())
        });
        Some((system.about().title, folder.map(|place| folder_name(&place))))
    }

    /// The places the systems' works were in since the start: the projects a person names («в лендинге», «в
    /// дуовейве»), by name, each once. Empty with no system connected.
    pub fn places(&self) -> Vec<String> {
        let mut places: Vec<String> = Vec::new();
        for name in locked(&self.known).values().filter_map(|known| known.place.as_deref()).map(folder_name) {
            if !places.contains(&name) {
                places.push(name);
            }
        }
        places.sort();
        places
    }

    /// The folders (whole paths) that two sessions or more ran in: they may become project cards (step 2 of
    /// docs/plans/works-context.md). A folder seen once is not a project yet.
    pub fn places_seen_twice(&self) -> Vec<String> {
        let mut counted: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for place in locked(&self.known).values().filter_map(|known| known.place.clone()) {
            *counted.entry(place).or_default() += 1;
        }
        counted.into_iter().filter(|(_, seen)| *seen >= 2).map(|(place, _)| place).collect()
    }

    /// The registry this executor leads the works of.
    pub fn registry(&self) -> &Arc<Systems> {
        &self.systems
    }

    /// The Турбо's folders, for a hub with no folders of its own (stage 9).
    pub fn set_remote_folders(&self, folders: RemoteFolders) {
        let _ = self.remote_folders.set(folders);
    }

    pub fn remote_folders(&self) -> Vec<RemoteFolder> {
        self.remote_folders.get().map(|folders| folders()).unwrap_or_default()
    }

    /// The work folder a work given to a system from here began in.
    pub fn folder_of(&self, work: &str) -> Option<String> {
        locked(&self.in_folder).get(work).cloned()
    }

    /// The systems a work can be handed to now, but ours: they begin works from a brief and are there, by id and
    /// title.
    pub fn takers(&self) -> Vec<(String, String)> {
        let off = self.setup().off;
        self.systems
            .all()
            .into_iter()
            .filter(|system| system.id() != DUOWAVE && system.present() && takes_brief(system.as_ref()))
            .filter(|system| !off.contains(&system.id()))
            .map(|system| (system.id(), system.about().title))
            .collect()
    }

    /// Whether a system is one of «Кто берёт задачи»: an agent that works anywhere, a work with no folder its to take.
    pub fn listed(&self, id: &str) -> bool {
        self.listed_agents().iter().any(|agent| agent.id == id)
    }

    /// Whether a system takes a handoff's brief as a new work's task now (docs/plans/course-and-lessons.md, section 3).
    pub fn takes_brief(&self, id: &str) -> bool {
        self.systems.get(id).is_some_and(|system| system.present() && takes_brief(system.as_ref()))
    }

    /// Whether a system's works run in the cloud.
    pub fn in_cloud(&self, id: &str) -> bool {
        self.systems.get(id).is_some_and(|system| system.about().cloud)
    }

    /// The names people read for the systems and agents by their ids: an agent of «Кто берёт задачи» as its chip on
    /// «Кто ведёт» names it (`agent_titles`), any other system by its title. A system the home no longer has is not
    /// here (`called_aside`): its id is no name.
    pub fn names(&self) -> std::collections::HashMap<String, String> {
        let mut names: std::collections::HashMap<String, String> =
            self.systems.all().into_iter().map(|system| (system.id(), system.about().title)).collect();
        let listed = self.listed_agents();
        names.extend(listed.iter().map(|agent| agent.id.clone()).zip(agent_titles(&listed)));
        names
    }

    /// A system's title by its id; of one that is not among them the word for it (`called_aside`), else the id.
    pub fn title_of(&self, id: &str) -> String {
        let title = self.systems.get(id).map(|system| system.about().title);
        title.or_else(|| called_aside(id)).unwrap_or_else(|| id.to_string())
    }

    /// The system takes words into a work: now or after its turn.
    pub fn takes_words(&self, system: &str) -> bool {
        self.systems.get(system).is_some_and(|system| {
            let can = system.can();
            can.tell_now || can.tell_after
        })
    }

    /// The system and the work's id there, by its target in the layer; a target of the layer's own before the system
    /// answered has none yet.
    pub(super) fn resolve(&self, target: &str) -> Option<(Arc<dyn WorkSystem>, String)> {
        let (system, id) = target.split_once('/')?;
        let id = match id.strip_prefix('~') {
            Some(_) => locked(&self.ids).get(target).cloned()?,
            None => id.to_string(),
        };
        Some((self.systems.get(system)?, id))
    }

    /// The same once the system has answered: a work given to it a moment ago has no id there yet, and a stop pressed at
    /// once waits for it. None: no such system, or the work ended before it had one.
    async fn resolved(&self, work: &Work) -> Option<(Arc<dyn WorkSystem>, String)> {
        let target = work.target.as_deref()?;
        let given = std::time::Instant::now();
        loop {
            if let Some(found) = self.resolve(target) {
                return Some(found);
            }
            let goes =
                || self.layer.upgrade().and_then(|layer| layer.works().get(&work.id)).is_some_and(|work| work.going());
            let system = system_of(target).and_then(|system| self.systems.get(system));
            if system.is_none() || given.elapsed() > NAMED_WITHIN || !goes() {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// What is known of a work by the layer's target of it (its own or the system's).
    fn known(&self, work: &Work) -> Option<Known> {
        let target = work.target.as_deref()?;
        let known = locked(&self.known);
        if let Some(known) = known.get(target) {
            return Some(known.clone());
        }
        let real = locked(&self.ids).get(target).map(|id| format!("{}/{id}", system_of(target).unwrap_or_default()))?;
        known.get(&real).cloned()
    }

    fn keep(&self, target: &str, change: impl FnOnce(&mut Known)) {
        let mut known = locked(&self.known);
        let entry = known.entry(target.to_string()).or_insert(Known {
            state: SystemState::Working,
            line: None,
            doing: None,
            outcome: None,
            usd_micro: None,
            place: None,
        });
        change(entry);
    }

    fn report(&self, report: Report) {
        if let Some(reports) = self.reports.get() {
            reports(SYSTEM_EXECUTOR, report);
        }
    }

    /// A run is over, and its work with it; kept as well for the starts being answered now (`over_early`).
    fn over(&self, over: Over) {
        for early in locked(&self.over_early).values_mut() {
            early.push(over.clone());
        }
        self.ended(over);
    }

    fn ended(&self, over: Over) {
        self.report(Report::Ended { target: over.at, state: work_state(over.state), line: over.line, title: None });
    }

    pub(super) fn heard(&self, system: &str, event: SystemEvent) {
        let target = |work: &str| format!("{system}/{work}");
        // A work whose record ended — stopped, handed to another agent, answered — or that a person holds takes no
        // news of going on: its run may not have heard the stop yet (a stream closed between two of its steps), and a
        // late plan or step would show it working again (the hand check of 11.12, N35: a plan of work 377 five
        // seconds after its handoff; 20.12: a held agent went on and finished every step).
        if event.goes_on() {
            let late =
                event.work().and_then(|work| self.work_at(&target(work))).filter(|work| !work.state.takes_news());
            if let Some(work) = late {
                tracing::info!(target: "talk", "work {}: {} by {system} while {}, not taken", work.id, event.name(), work.state.as_str());
                if let Some(layer) = self.layer.upgrade() {
                    layer.late(&work, event.name());
                }
                return;
            }
        }
        match event {
            SystemEvent::Began { seen } => {
                let at = target(&seen.id);
                self.keep(&at, |known| {
                    known.state = seen.state;
                    known.line = seen.line.clone();
                    if seen.place.is_some() {
                        known.place = seen.place.clone();
                    }
                });
                // A work begun here is reported by its start; one begun outside is new to the layer.
                if seen.outside {
                    self.report(Report::Working(Began {
                        target: at,
                        work: None,
                        face: None,
                        title: seen.title,
                        brief: String::new(),
                        origin: Origin::computer(Activator::Text),
                    }));
                }
            }
            SystemEvent::State { work, state, line } => {
                let at = target(&work);
                if let Some(line) = line.as_deref().filter(|line| !line.trim().is_empty()) {
                    self.step_event(&at, course::kinds::STEP_SAYS, Some(line), None);
                }
                self.keep(&at, |known| {
                    // The words of a wait are no word of its end.
                    if known.state == SystemState::WaitsPerson && !state.going() {
                        known.line = None;
                    }
                    known.state = state;
                    known.doing = known.doing.take().filter(|_| state == SystemState::Working);
                    if line.is_some() {
                        known.line = line.clone();
                    }
                });
                if state == SystemState::Working {
                    if let Some(layer) = self.layer.upgrade() {
                        layer.account_goes(&at);
                    }
                }
                if !state.going() {
                    self.over(Over { at, state, line });
                }
            }
            SystemEvent::Step { work, line } => {
                let at = target(&work);
                self.step_event(&at, course::kinds::STEP_SAYS, Some(&line), None);
                self.is_at(&at, line);
            }
            SystemEvent::Spent { work, usd_micro, .. } => {
                self.keep(&target(&work), |known| known.usd_micro = Some(usd_micro))
            }
            SystemEvent::Ended { work, state, outcome } => {
                let at = target(&work);
                // A system's summary is a sentence of the line «…: готово. {summary} Подробности в чате.»: it ends with
                // its stop (live check 27.11: «…за 2900 Подробности в чате.»).
                let line = outcome.summary.as_deref().map(sentence).filter(|line| !line.is_empty());
                self.keep(&at, |known| {
                    if known.state == SystemState::WaitsPerson {
                        known.line = None;
                    }
                    known.state = state;
                    known.doing = None;
                    known.outcome = Some(outcome);
                });
                // Its run is over: nobody there takes an answer any more. The home's own question about what it asked for
                // is the home's to hear, whenever the answer comes (docs/plans/home-questions.md).
                let mut questions = locked(&self.questions);
                if questions.get(&at).is_some_and(|question| !question.home) {
                    questions.remove(&at);
                }
                drop(questions);
                self.over(Over { at, state, line });
            }
            SystemEvent::Asks { work, question } => {
                let at = target(&work);
                self.keep(&at, |known| known.state = SystemState::WaitsPerson);
                locked(&self.questions).insert(at.clone(), question.clone());
                if let Some(layer) = self.layer.upgrade() {
                    // Named in the work's language, as the rest of the question: «Simple agent спрашивает» stood in a
                    // Russian home (finding 68 of the hand checks of 28.12).
                    let title = || self.systems.get(system).map(|system| system.about().title).unwrap_or_default();
                    let title = match layer.works().of_target(SYSTEM_EXECUTOR, &at) {
                        Some(work) => crate::locale::in_language(layer.lang_of_work(&work), title),
                        None => title(),
                    };
                    layer.system_asks(&at, &title, &question);
                }
            }
            SystemEvent::Answered { work, ask } => {
                let at = target(&work);
                if locked(&self.questions).get(&at).is_none_or(|question| question.id != ask) {
                    return;
                }
                locked(&self.questions).remove(&at);
                self.keep(&at, |known| {
                    if known.state == SystemState::WaitsPerson {
                        known.state = SystemState::Working;
                    }
                });
                if let Some(layer) = self.layer.upgrade() {
                    layer.answered_elsewhere(SYSTEM_EXECUTOR, &at);
                }
            }
            SystemEvent::Limit { work, until, account } => {
                let at = target(&work);
                let limit = if account.is_some() { "account" } else { "system" };
                self.step_event(
                    &at,
                    course::kinds::STEP_LIMIT,
                    None,
                    Some(serde_json::json!({ "limit": limit, "until": until })),
                );
                self.keep(&at, |known| known.state = SystemState::WaitsLimit);
                if let (Some(usage), Some(layer)) = (account, self.layer.upgrade()) {
                    layer.account_waits(&at, usage);
                }
            }
            SystemEvent::Left { .. } => {}
            SystemEvent::Settled { work, ask, word, error } => {
                let at = target(&work);
                let (Some(layer), Some(word)) = (self.layer.upgrade(), super::sheet::Word::parse(&word)) else {
                    return;
                };
                if let Some(id) = layer.work_of(SYSTEM_EXECUTOR, &at) {
                    if word == super::sheet::Word::None && !layer.unanswered(&id, &ask) {
                        return;
                    }
                    layer.sheet_ended(&id, &ask, word, error.as_deref());
                }
            }
            SystemEvent::Tail { work, text } => {
                let at = target(&work);
                let Some(layer) = self.layer.upgrade() else { return };
                if let Some(id) = layer.work_of(SYSTEM_EXECUTOR, &at) {
                    layer.sheet_tail(&id, &text);
                }
            }
            SystemEvent::Plan { work, entries, sub, own } => {
                let at = target(&work);
                let Some(layer) = self.layer.upgrade() else { return };
                let from = if own { super::plans::PlanFrom::Native } else { super::plans::PlanFrom::Tool };
                if let Some(id) = layer.work_of(SYSTEM_EXECUTOR, &at) {
                    layer.plan_set(&id, entries, sub.as_deref(), from);
                }
            }
            // The person's words were read: the layer marks them so, and the work's next plan places them.
            SystemEvent::Read { work } => self.report(Report::Read { target: target(&work) }),
            SystemEvent::Used { work, used, refused, line } => {
                let at = target(&work);
                let kind = if refused { course::kinds::STEP_DENIED } else { course::kinds::STEP_TOOL };
                self.write_step(&at, kind, course::How::Seen, Some(&used.line()), serde_json::to_value(&used).ok());
                if let Some(line) = line {
                    self.is_at(&at, line);
                }
            }
            SystemEvent::Doing { work, doing } => {
                let at = target(&work);
                let mut moved = false;
                self.keep(&at, |known| {
                    moved = known.doing != doing;
                    known.doing = doing;
                });
                let going = self.work_at(&at).filter(|work| moved && work.going());
                if let (Some(layer), Some(work)) = (self.layer.upgrade(), going) {
                    layer.doing_moved(&work.id);
                }
            }
            SystemEvent::Unknown { .. } => {
                self.unknown.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl SystemExecutor {
    /// What a work is at now, in people's words.
    fn is_at(&self, at: &str, line: String) {
        // News of a step done, read in the line of a work that keeps no plan (layer 4 of
        // docs/plans/continuous-talk-b9-fixes.md).
        if let Some(layer) = self.layer.upgrade() {
            if let Some(id) = layer.work_of(SYSTEM_EXECUTOR, at) {
                layer.line_news(&id, &line);
            }
        }
        self.keep(at, |known| known.line = Some(line))
    }

    /// A step a system told of itself (`how` = told): its words, its limit.
    fn step_event(&self, at: &str, kind: &str, text: Option<&str>, data: Option<serde_json::Value>) {
        self.write_step(at, kind, course::How::Told, text, data);
    }

    /// A system's step of a work as an event of the work's course (stage 3 of docs/plans/course-and-lessons.md). A work
    /// the layer does not know has no course: nothing is written.
    fn write_step(&self, at: &str, kind: &str, how: course::How, text: Option<&str>, data: Option<serde_json::Value>) {
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let Some(work) = self.work_at(at) else { return };
        let system = system_of(at).unwrap_or_default();
        let course = work.course.clone().unwrap_or_else(|| course::NONE.to_string());
        let mut event = course::Event::new(course, kind, course::system(system), how)
            .work(work.id.clone())
            .system(system.to_string());
        if let Some(folder) = self.folder_of(&work.id) {
            event = event.folder(folder);
        }
        if let Some(text) = text {
            // A plug that writes its own lines (the command plug's status line, crates/duowave-pc/src/works/plugs/
            // command.rs) also reports the same line with a changed state: the work's last line is not written twice.
            if kind == course::kinds::STEP_SAYS && last_says(db, &work.id).as_deref() == Some(text.trim()) {
                return;
            }
            event = event.text(text.to_string());
        }
        if let Some(data) = data {
            event = event.data(data);
        }
        db.course().write(event);
    }

    /// The layer's newest record of a system's work, by its target (`<system>/<id>`). A work begun here keeps the
    /// target the layer gave it until the system's id came: found by that id too.
    fn work_at(&self, at: &str) -> Option<Work> {
        let layer = self.layer.upgrade()?;
        layer.works.of_target(SYSTEM_EXECUTOR, at).or_else(|| {
            let (system, id) = at.split_once('/')?;
            let provisional = locked(&self.ids)
                .iter()
                .find(|(provisional, real)| real.as_str() == id && system_of(provisional) == Some(system))
                .map(|(provisional, _)| provisional.clone())?;
            layer.works.of_target(SYSTEM_EXECUTOR, &provisional)
        })
    }

    /// The model a system begins a work on: the home's set, else «Обычно», at the run's tier, in the system's words;
    /// none when the set does not reach the system (stage 5 of docs/plans/work-systems.md).
    fn model_for(&self, system: &str) -> Option<String> {
        use crate::router::sets;
        let kept = self.settings.get().and_then(|settings| settings.get(&sets::WORK_SETS, None)).unwrap_or_default();
        let id = sets::chosen(None, None, &kept).unwrap_or(sets::USUAL).to_string();
        let set = sets::find(&kept, &id).or_else(|| sets::find(&kept, sets::USUAL))?;
        sets::model_of(&set, system.split('@').next().unwrap_or(system), sets::Tier::Mid)
    }
}

impl Executor for SystemExecutor {
    fn name(&self) -> &'static str {
        SYSTEM_EXECUTOR
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reports.set(reports);
    }

    /// A work a stop cut goes on by itself where its system is an agent of its own that takes words after a work
    /// ended: the same work in the same session (`go_on`). A work its system never answered for has no id there to go
    /// on with.
    fn resumes(&self, work: &Work) -> bool {
        let Some((system, _)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        let can = system.can();
        can.anywhere && can.tell_after
    }

    /// A system that says it holds its works (`Can.hold`) pauses: an agent that keeps its talk has its turn stopped,
    /// and words after go on in the same talk.
    fn pausable(&self, work: &Work) -> bool {
        let Some((system, _)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        let can = system.can();
        can.stop && can.hold == super::system::Hold::Cut
    }

    /// A work whose run ended goes on as a new turn of itself, in its talk (layer 1's waiting): a system that takes
    /// words after the end and keeps the talk of an agent of its own.
    fn goes_on_after(&self, work: &Work) -> bool {
        let Some((system, _)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        let can = system.can();
        can.tell_after && can.anywhere
    }

    fn pause(&self, work: &Work) -> bool {
        self.pausable(work) && self.stop(work)
    }

    /// A paused work goes on: «go on», the time it stood and the words added while it stood (`resume_note`, as a
    /// hand-over to the same agent resumes).
    fn go_on(&self, work: &Work) -> Result<(), String> {
        let note = match self.layer.upgrade() {
            Some(layer) => layer.resume_note(work),
            None => pack::of("ru").work.folder.resume_prompt.to_string(),
        };
        self.new_turn(work, &note)
    }

    fn here(&self, work: &Work) -> bool {
        match work.target.as_deref().and_then(|target| self.resolve(target)) {
            Some((system, _)) => system.present(),
            None => true,
        }
    }

    /// The same with the words given: the answer to a question kept while it was paused. The pause stopped the work's
    /// turn (`pause`), so its words to it now would find no turn to go to (the hand check of 11.12, finding 27: the
    /// work stood «идёт» with nothing on it until it was settled «прервана»). It goes on as a new turn of the same
    /// work, after the stopped one (`Start::after`): the agent gets its talk so far and these words; the record keeps
    /// its id and takes the new turn as its thing.
    fn go_on_saying(&self, work: &Work, text: &str) -> Result<(), String> {
        locked(&self.words).insert(work.id.clone(), text.to_string());
        self.new_turn(work, text).inspect_err(|_| {
            locked(&self.words).remove(&work.id);
        })
    }

    /// Asks the work's system to begin it: the record's system, its brief and title.
    fn start(&self, work: &Work) -> Result<Started, String> {
        let id = work.system.clone().ok_or_else(|| "no system for the work".to_string())?;
        let system = self.systems.get(&id).ok_or_else(|| format!("no system «{id}»"))?;
        let provisional = format!("{id}/~{}", work.id);
        let begun = Begun {
            task: locked(&self.tasks).remove(&work.id).unwrap_or_else(|| work.brief.clone()),
            before: locked(&self.before).remove(&work.id),
        };
        let after = locked(&self.after).remove(&work.id);
        let words = locked(&self.words).remove(&work.id);
        // The same work going on after its turn (held, or answered after its end) takes its plan as it stood: the
        // agent goes on from the first entry not done (layer 1 of docs/plans/continuous-talk-b9-fixes.md).
        let goes_on = after.is_some() && work.target.is_some();
        // The run whose talk its system holds, and what it is told of the task besides (task_memory.rs). A new run
        // goes on from this system's last one in the task.
        let own = if goes_on { None } else { self.own_run_before(work, &id) };
        let run = if goes_on { Some(work) } else { own.as_ref().map(|(run, _)| run) };
        let told = self.layer.upgrade().map(|layer| layer.memory_of(work, run)).unwrap_or_default();
        let after = after.or_else(|| own.as_ref().map(|(_, id)| id.clone()));
        // Words added while it waited for its turn; a held one's are in its resume note (`go_on`).
        let task = if goes_on { begun.task.clone() } else { work.to_begin(&begun.task) };
        let task = self.with_copies(work, task);
        let mut start = Start {
            task,
            memory: super::system::Memory { before: begun.before.clone(), ..told },
            title: Some(work.title.clone()).filter(|title| !title.trim().is_empty()),
            who: work.origin.who.clone(),
            model: self.model_for(&id),
            after,
            work: Some(work.id.clone()),
            language: self.layer.upgrade().map(|layer| layer.lang_of_work(work).to_string()),
            due_at: work.due_at,
            show: work.asked.show.clone(),
            folder: work.asked.folder.clone(),
            plan: work
                .plan
                .as_ref()
                .filter(|plan| plan.from == super::plans::PlanFrom::Carried || (goes_on && plan.total > 0))
                .map(|plan| plan.for_agent()),
            project: self.layer.upgrade().and_then(|layer| {
                let thread = layer.project_of(work)?;
                // Its task became the project, and nothing writes the task's files now: they are there first.
                let before = layer.chat().and_then(|chat| chat.files_before(work, &thread));
                Some(super::system::StartProject {
                    before,
                    folder: thread.folder_name(),
                    way: super::chat::way_of(&thread).map(str::to_string),
                    made: layer.made_beside(work, &thread),
                    title: thread.title,
                })
            }),
            own_folder: self.layer.upgrade().and_then(|layer| layer.own_folder_of(work)),
            ..Start::default()
        };
        let folder = locked(&self.staged).remove(&work.id);
        let (me, at, work_id, origin) = (self.me.clone(), provisional.clone(), work.id.clone(), work.origin.clone());
        let stood = goes_on.then(|| work.clone());
        let systems = self.systems.clone();
        let remote = self.remote_folders();
        // The work's address until the system answers, written before it is asked and by nobody after: the answer comes
        // on its own thread (`beside`), at times before the caller's next line, and an address written over the run's
        // own leaves its end with no work to end.
        if let Some(layer) = self.layer.upgrade() {
            layer.works.update(&work.id, |now| now.target = Some(provisional.clone()));
        }
        beside(async move {
            // The system's place of the work folder: its project at the folder's path, or the path itself for a
            // system that names its projects by a path.
            if let Some(folder) = folder {
                match place_of(&systems, &system, &folder, &remote).await {
                    Ok(place) => start.place = Some(place),
                    Err(why) => {
                        if let Some(me) = me.upgrade() {
                            me.report(Report::Ended {
                                target: at,
                                state: WorkState::Failed,
                                line: Some(why),
                                title: None,
                            });
                        }
                        return;
                    }
                }
            }
            if let Some(me) = me.upgrade() {
                locked(&me.over_early).insert(work_id.clone(), Vec::new());
            }
            let started = system.start(start).await;
            let Some(me) = me.upgrade() else { return };
            let to_home = locked(&me.home_handed).remove(&work_id);
            if started.is_err() {
                locked(&me.over_early).remove(&work_id);
            }
            match started {
                Err(refusal) if refusal.away && to_home && me.fall_through(&work_id, &id, begun) => {}
                // Its agent is not there after all: a work going on waits for it, where it was.
                Err(refusal) if refusal.away && stood.is_some() => {
                    if let (Some(layer), Some(stood)) = (me.layer.upgrade(), stood) {
                        layer.wait_for_its_agent(&stood, course::DUOWAVE, words.as_deref());
                    }
                }
                Ok(seen) => {
                    let real = format!("{id}/{}", seen.id);
                    locked(&me.ids).insert(at, seen.id.clone());
                    me.keep(&real, |known| {
                        known.state = seen.state;
                        known.line = seen.line.clone();
                    });
                    me.report(Report::Working(Began {
                        target: real.clone(),
                        work: Some(work_id.clone()),
                        face: None,
                        title: seen.title,
                        brief: String::new(),
                        origin,
                    }));
                    // The work knows its run now, so an end from here on finds it, and one that came before is told again.
                    let early = locked(&me.over_early).remove(&work_id).unwrap_or_default();
                    if let Some(over) = early.into_iter().find(|over| over.at == real) {
                        me.keep(&real, |known| {
                            known.state = over.state;
                            known.line = over.line.clone();
                        });
                        me.ended(over);
                    }
                }
                Err(refusal) => me.report(Report::Ended {
                    target: at,
                    state: WorkState::Failed,
                    line: Some(refusal.why),
                    title: None,
                }),
            }
        });
        Ok(Started { target: provisional, title: work.title.clone(), note: None })
    }

    /// Words into the work: into the going turn when the system takes them so, else after it.
    fn add(&self, work: &Work, text: &str) -> bool {
        let Some((system, id)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        // A work its system only watches is not told: «Добавлю» would be said of words it refuses (N44).
        if !system.takes_words(&id) {
            return false;
        }
        let can = system.can();
        // Into its going turn when its doer reads them at its next step (М3 of docs/plans/continuous-talk-b9-fixes.md:
        // an agent at DuoWave's model door, whatever its flags say of the system), else after the turn.
        let when = if system.tells_now(&id) {
            When::Now
        } else if can.tell_after {
            When::After
        } else {
            return false;
        };
        let text = self.with_copies(work, text.to_string());
        beside(async move {
            if let Err(refusal) = system.tell(&id, &text, when).await {
                tracing::info!(target: "talk", "work systems: words not taken by {}: {}", system.id(), refusal.why);
            }
        });
        true
    }

    /// As its system says of the work: its doer reads words at its next step, or after its turn ends.
    fn reads_now(&self, work: &Work) -> bool {
        match work.target.as_deref().and_then(|target| self.resolve(target)) {
            Some((system, id)) => system.tells_now(&id),
            None => true,
        }
    }

    /// As its system says of the work: a session it only watches takes none. A work its system has not named yet takes
    /// what the system takes.
    fn takes_words(&self, work: &Work) -> bool {
        if let Some((system, id)) = work.target.as_deref().and_then(|target| self.resolve(target)) {
            return system.takes_words(&id);
        }
        let named = work.target.as_deref().and_then(system_of).or(work.system.as_deref());
        named.and_then(|system| self.systems.get(system)).is_some_and(|system| {
            let can = system.can();
            can.tell_now || can.tell_after
        })
    }

    fn why_no_words(&self, work: &Work) -> Option<String> {
        let (system, id) = work.target.as_deref().and_then(|target| self.resolve(target))?;
        system.why_no_words(&id)
    }

    fn thing(&self, _name: &str) -> Option<Started> {
        None
    }

    fn open<'a>(&'a self, _target: &'a str, _copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        async { Err(Closed::Failed("a work system's work has no thing to change".into())) }.boxed()
    }

    fn status(&self, work: &Work) -> Option<Doing> {
        self.known(work).filter(|known| known.state.going()).map(|_| Doing::Writing)
    }

    fn details(&self, work: &Work) -> Option<String> {
        self.known(work).and_then(|known| known.line)
    }

    fn does(&self, work: &Work) -> Option<crate::door::Doing> {
        self.known(work).filter(|known| known.state == SystemState::Working)?.doing
    }

    fn facts<'a>(&'a self, _work: &'a Work) -> BoxFuture<'a, Facts> {
        async { Facts::default() }.boxed()
    }

    /// «Открой» (End::Fitting): the work in the system itself, by its `open` command where the system lives; a
    /// system that cannot is said so. Nothing else is put anywhere: a system's work has no draft.
    fn put<'a>(&'a self, work: &'a Work, end: End, _by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        async move {
            let Some((system, id)) = work.target.as_deref().and_then(|target| self.resolve(target)) else {
                return Ok(Put::Shown { open: false });
            };
            let title = system.about().title;
            if end != End::Fitting {
                return Ok(Put::Shown { open: false });
            }
            if !system.can().open {
                return Ok(Put::NoOpen { system: title });
            }
            system.show(&id).await.map_err(|refusal| refusal.why)?;
            Ok(Put::InSystem { system: title })
        }
        .boxed()
    }

    fn stop(&self, work: &Work) -> bool {
        let Some((system, id)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        if !system.can().stop {
            return false;
        }
        beside(async move {
            if let Err(refusal) = system.stop(&id).await {
                tracing::info!(target: "talk", "work systems: {} did not stop {id}: {}", system.id(), refusal.why);
            }
        });
        true
    }

    /// As its system says of itself; what one that is not here now can do is not known.
    fn stoppable(&self, work: &Work) -> bool {
        let named = work.target.as_deref().and_then(system_of).or(work.system.as_deref());
        named.and_then(|system| self.systems.get(system)).is_none_or(|system| system.can().stop)
    }

    fn stops_next(&self, work: &Work) -> bool {
        let named = work.target.as_deref().and_then(system_of).or(work.system.as_deref());
        named.and_then(|system| self.systems.get(system)).is_some_and(|system| system.can().stops_next)
    }

    fn stop_waiting<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move {
            let Some((system, id)) = self.resolved(work).await else { return Ok(false) };
            if !system.can().stop {
                return Ok(false);
            }
            system.stop(&id).await.map(|()| true).map_err(|refusal| {
                tracing::info!(target: "talk", "work systems: {} did not stop {id}: {}", system.id(), refusal.why);
                refusal.why
            })
        })
    }

    fn running(&self, work: &Work) -> Option<bool> {
        self.known(work).map(|known| known.state.going())
    }

    /// The answer to the question the work's system waits on. Whether a dangerous yes counts was asked before
    /// (talk/allow.rs).
    fn answer_question(&self, work: &Work, yes: bool) -> Result<(), NotAnswered> {
        self.answer_reply(work, if yes { Reply::Yes } else { Reply::No })
    }

    /// Any reply to the system's question as it is: yes or no, an option of its choice, its words. A choice out of
    /// its options or words to a yes-or-no question is no answer to it; the person's own words to a choice are (the
    /// re-check of 11.12, N49: «из Москвы» typed to «Из какого города?»): the agent reads them.
    fn answer_reply(&self, work: &Work, reply: Reply) -> Result<(), NotAnswered> {
        let target = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let question = locked(&self.questions).get(target).cloned().ok_or(NotAnswered::Gone)?;
        let fits = match (&question.expects, &reply) {
            (_, Reply::Yes | Reply::No) => true,
            (Expects::Choice { options }, Reply::Choice(index)) => *index < options.len(),
            (Expects::Choice { .. } | Expects::Free, Reply::Free(text)) => !text.trim().is_empty(),
            _ => false,
        };
        if !fits {
            return Err(NotAnswered::Gone);
        }
        let (system, id) = self.resolve(target).ok_or(NotAnswered::Gone)?;
        locked(&self.questions).remove(target);
        beside(async move {
            if let Err(refusal) = system.answer(&id, &question.id, reply).await {
                tracing::info!(target: "talk", "work systems: {} took no answer for {id}: {}", system.id(), refusal.why);
            }
        });
        Ok(())
    }

    fn who(&self, work: &Work) -> Option<String> {
        let system = work.target.as_deref().and_then(system_of).or(work.system.as_deref())?;
        self.systems.get(system).map(|system| system.about().title)
    }

    fn who_to(&self, work: &Work) -> Option<String> {
        let system = work.target.as_deref().and_then(system_of).or(work.system.as_deref())?;
        self.systems.get(system).map(|system| {
            let about = system.about();
            about.to.unwrap_or(about.title)
        })
    }

    fn opens(&self, work: &Work) -> Option<String> {
        let system = work.target.as_deref().and_then(system_of).or(work.system.as_deref())?;
        self.systems.get(system).filter(|system| system.can().open).map(|system| system.about().title)
    }

    /// What came of it, as the system said.
    fn told(&self, work: &Work) -> Option<Told> {
        let known = self.known(work)?;
        let outcome = known.outcome.unwrap_or_default();
        let failed = known.state == SystemState::Failed;
        // The summary is a sentence of the spoken end («Готово. {summary}», ready.rs). An agent's card says its own
        // words instead (docs/plans/own-agent/result-cards.md, «Where the card shows») while it is the work's latest
        // word: a card replied at, or shown before the person answered the work, is of an earlier moment, and the
        // agent's words after it are the end (the hand check of 11.12, work 408).
        let card = work.card.as_ref().filter(|_| known.state != SystemState::Failed);
        let said = card
            .filter(|card| card.current())
            .and_then(|card| card.say())
            .map(str::to_string)
            .or(outcome.summary.clone())
            .or(known.line.clone())
            .map(|said| sentence(&said))
            .filter(|said| !said.is_empty());
        // Many marks, each told of by its number: how many are done is what is said of them (talk/marks.rs).
        let marked = self.layer.upgrade().filter(|_| !failed).and_then(|layer| layer.marks_line(work));
        let said = marked.or(said);
        // An agent of its own answers in text (docs/plans/own-agent/first-version.md): the whole answer is what came,
        // shown in the work as a background work's data is, at most 64 KB.
        let anywhere = work.target.as_deref().and_then(system_of).and_then(|system| self.systems.get(system));
        let data = outcome.more.clone().filter(|_| anywhere.is_some_and(|system| system.can().anywhere)).map(|more| {
            let mut end = more.len().min(DATA_MAX);
            while !more.is_char_boundary(end) {
                end -= 1;
            }
            more[..end].to_string()
        });
        // «Подробнее» reads the card before the whole answer — a part the end says already is no more (the hand check
        // of 11.12, R2: the agent's whole answer was its summary, and «Рассказать подробнее?» offered it again).
        // Decided by identity only, never by what the words say: the same part, as a sentence.
        let told_already = |part: &str| said.as_deref().is_some_and(|said| covers(said, part));
        let spoken = card.map(|card| card.spoken.trim()).filter(|spoken| !spoken.is_empty() && !told_already(spoken));
        let rest = outcome.more.filter(|more| !told_already(more));
        let more = match (spoken, rest) {
            (Some(spoken), Some(more)) => Some(format!("{}\n\n{more}", sentence(spoken))),
            (Some(spoken), None) => Some(sentence(spoken)),
            (None, more) => more,
        };
        let error = said.clone().filter(|_| failed);
        Some(Told { summary: said.filter(|_| !failed), more, data, error, how_far: outcome.how_far })
    }
}

/// What an agent is told of a task that comes of a phrase heard by ear (the hand check of 11.12, V2): its words may be
/// misheard, to be read by their sense; what it names and makes is named by what was meant.
pub fn heard_note(ear: &str) -> String {
    format!(
        "The task above comes of the person's phrase heard by ear ({ear}): some words may be misheard. Read it by what \
         it means, against the names of the home's things, and name what you make or find by what was meant, in clean \
         words."
    )
}

/// Whether `said` is `part` itself: the same words, as a sentence. Identity only — what the words mean is never
/// compared, so it holds in every language.
fn covers(said: &str, part: &str) -> bool {
    sentence(said) == sentence(part)
}

/// Words as a sentence: trimmed, and ended with a stop when they have none.
fn sentence(words: &str) -> String {
    let words = words.trim();
    match words.chars().last() {
        None => String::new(),
        Some('.' | '!' | '?' | '…' | '»' | '"' | ')') => words.to_string(),
        Some(_) => format!("{words}."),
    }
}

/// A path as compared: no trailing separator.
fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches(['/', '\\']) == b.trim_end_matches(['/', '\\'])
}

/// The place in `system` of our work folder `folder`: the system's project at its path, or the path itself when the
/// system lists no places; why not, in words.
async fn place_of(
    systems: &Systems,
    system: &Arc<dyn WorkSystem>,
    folder: &str,
    remote: &[RemoteFolder],
) -> Result<String, String> {
    let mut ours = match systems.get(DUOWAVE) {
        Some(ours) => ours.places().await,
        None => Vec::new(),
    };
    // A Турбо's folder (stage 9): its path as that computer has it.
    ours.extend(remote.iter().filter(|kept| kept.folder == folder).map(|kept| super::system::Place {
        id: kept.folder.clone(),
        title: kept.name.clone(),
        path: Some(kept.path.clone()),
    }));
    let found = ours.iter().find(|place| place.id == folder);
    let path = found.and_then(|place| place.path.clone()).ok_or_else(|| format!("no work folder «{folder}»"))?;
    if !system.can().places {
        return Ok(path);
    }
    let theirs = system.places().await;
    match theirs.iter().find(|place| place.path.as_deref().is_some_and(|their| same_path(their, &path))) {
        Some(place) => Ok(place.id.clone()),
        None => {
            let title = found.map(|place| place.title.clone()).unwrap_or_default();
            let words = &pack::of(crate::memory::text::Lang::Ru).work.system;
            Err(fill(words.no_place, &[("system", &system.about().title), ("folder", &title)]))
        }
    }
}

/// What a work was to begin with, for the next agent when the first is away (`fall_through`).
struct Begun {
    task: String,
    before: Option<String>,
}

/// How a work of an agent with no folder begins (`begin_anywhere`).
#[derive(Default)]
pub struct Begin<'a> {
    /// Its title in place of the task's first sentence (a timer's own title).
    pub title: Option<&'a str>,
    /// Handed to the home's agent, not to one named: an agent away at the start passes it on.
    pub to_home: bool,
    /// The person's own phrase it came from, as said: the work keeps it beside the brief.
    pub said: Option<&'a str>,
    /// What the face gave beside the brief (stage 2 of docs/plans/agent-first-decisions.md).
    pub asked: super::works::Asked,
    /// Its time, when later than now, and where it was read (`face`, `phrase`): it waits until then (due.rs).
    pub due: Option<(u64, &'static str)>,
    /// A hand-over's brief (handoff.rs): the agent gets it in place of the task, and the work goes on the left one's
    /// course, after it.
    pub carry: Option<&'a super::handoff::Carry>,
    /// The task is the person's words heard by ear, by this recognition: the agent hears they may hold misheard words
    /// (the hand check of 11.12, V2).
    pub heard: Option<&'a str>,
    /// What was said just before it in the talk it was asked for in (task_memory.rs).
    pub before: Option<String>,
}

impl super::TalkLayer {
    /// The recognition that heard the phrase a work is begun by, for its agent's note (`heard_note`, the hand check of
    /// 11.12, V2): a work begun by voice on a device whose latest phrase was heard by ear. One rule for every agent
    /// work — handed over, in a folder or with none; a typed one, the panel's form and an agent's own start have none.
    pub(super) fn heard_from(&self, origin: &Origin) -> Option<String> {
        (origin.via == super::Via::Voice).then(|| self.works.ear_now(&origin.device)).flatten()
    }

    /// A task and, when it comes of a phrase heard by ear, the note for it (`heard_note`).
    pub(super) fn with_heard(task: String, heard: Option<&str>) -> String {
        match heard {
            Some(ear) => format!("{task}\n\n{}", heard_note(ear)),
            None => task,
        }
    }

    /// A work in a folder given to a work system (owner decision 8): of the kind `system`, its system leads it by its
    /// own rules. The words said. `new` — a new one even while another of the system goes on in the folder.
    pub(super) fn start_in_system<'a>(
        &self,
        origin: Origin,
        system: &str,
        folder: &str,
        folder_name: &str,
        task: impl Into<NamedTask<'a>>,
        new: bool,
    ) -> Result<String, super::work_tools::Refusal> {
        let task = task.into();
        let executor = self.systems().ok_or_else(|| super::work_tools::Refusal::Failed("no work systems".into()))?;
        // A work of this system goes on in the folder: «Добавить туда или начать новую?» — the answer «новую» comes back
        // here through the question (ready.rs) with the wish as it was.
        let going = self
            .works
            .all(None, None)
            .into_iter()
            .filter(|work| work.going() && work.system.as_deref() == Some(system))
            .filter(|work| executor.folder_of(&work.id).as_deref() == Some(folder))
            .max_by_key(|work| work.updated_at);
        if let Some(work) = going.filter(|_| !new && executor.takes_words(system)) {
            let words = &pack::of(self.lang_of_origin(&origin)).work.system;
            let question = fill(words.add_or_new, &[("title", &work.title)]);
            let wish = super::asked::Pending {
                text: task.words.to_string(),
                title: task.title.map(str::to_string),
                question: Some(question.clone()),
                in_system: Some(super::asked::InSystem {
                    system: system.to_string(),
                    folder: folder.to_string(),
                    folder_name: folder_name.to_string(),
                }),
                ..super::asked::Pending::default()
            };
            self.asked.ask_from(&origin, &work.id, Kind::Similar, wish);
            return Ok(question);
        }
        self.begin_in_system(origin, system, folder, folder_name, task, None).map(|(said, _)| said)
    }

    /// A new work of a system in a folder, begun at once: the words said and the work. With `carry` it continues a
    /// work handed over (docs/plans/course-and-lessons.md, section 3): its course and `from_work`, and the brief as its
    /// task. Without, the folder's lessons go before the task (section 4). The record keeps the task as the person
    /// gave it; the system gets the whole.
    pub(super) fn begin_in_system<'a>(
        &self,
        origin: Origin,
        system: &str,
        folder: &str,
        folder_name: &str,
        task: impl Into<NamedTask<'a>>,
        carry: Option<&super::handoff::Carry>,
    ) -> Result<(String, Work), super::work_tools::Refusal> {
        let task = task.into();
        let (title, task) = (task.name(), task.words);
        let executor = self.systems().ok_or_else(|| super::work_tools::Refusal::Failed("no work systems".into()))?;
        // A work handed over goes on with its carried text, no phrase of the person's.
        let heard = carry.is_none().then(|| self.heard_from(&origin)).flatten();
        let work = self.works.create(super::works::NewWork {
            kind: super::works::SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title,
            brief: task.to_string(),
            origin,
            again: false,
        });
        let work = self.works.update(&work.id, |work| work.system = Some(system.to_string())).unwrap_or(work);
        let work = match carry {
            Some(carry) => {
                self.works.link(&work.id, carry.course.clone(), Some(carry.from.clone()), true).unwrap_or(work)
            }
            None => work,
        };
        let whole = match carry {
            Some(carry) => carry.text(self, &work, folder),
            None => self.with_lessons(&work, folder, task),
        };
        let whole = Self::with_heard(whole, heard.as_deref());
        if whole != task {
            executor.stage_task(&work.id, &whole);
        }
        executor.stage(&work.id, folder);
        Executor::start(executor.as_ref(), &work).map_err(super::work_tools::Refusal::Failed)?;
        let work = self.works.get(&work.id).unwrap_or(work);
        self.told(&work, "started");
        let who = executor.who(&work).unwrap_or_else(|| system.to_string());
        let words = &pack::of(self.lang_of_work(&work)).work.system;
        Ok((fill(words.started, &[("folder", folder_name), ("system", &who), ("title", &work.title)]), work))
    }

    /// The system a task with no folder goes to (docs/plans/own-agent/first-version.md): an agent of its own named as
    /// `agent`, at the head of the task («Гермес: сравни …»), or in the person's phrase; and the task without the name.
    /// None: not such a task. An agent named that is not of its own (a coding agent) is the folder's business.
    pub(super) fn anywhere_said(&self, device: &str, task: &str, agent: Option<&str>) -> Option<(String, String)> {
        let executor = self.systems()?;
        // «Агент, …» names no agent of them: the home's agent takes it (docs/plans/agent-first.md, §4).
        let home = |id: String, said: &str| executor.home_agent_for(&id, said);
        if let Some(said) = agent.map(str::trim).filter(|said| !said.is_empty()) {
            return executor.anywhere_in(said).map(|id| (home(id, said), task.to_string()));
        }
        if let Some((head, rest)) = task.split_once([':', ',']) {
            let rest = rest.trim();
            if let (Some(id), false) = (executor.anywhere_in(head), rest.is_empty()) {
                return Some((home(id, head), rest.to_string()));
            }
        }
        let heard = self.last_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).cloned()?;
        executor.anywhere_in(&heard).map(|id| (home(id, &heard), task.to_string()))
    }

    /// A task for an agent of its own (docs/plans/own-agent/first-version.md): a work of that system with no folder,
    /// begun at once. Only the home's admin gives one. The words said.
    pub fn start_anywhere<'a>(
        &self,
        origin: Origin,
        system: &str,
        task: impl Into<NamedTask<'a>>,
    ) -> Result<String, super::work_tools::Refusal> {
        self.start_anywhere_work(origin, system, task).map(|(said, _)| said)
    }

    /// The same, with the work begun: the words said and its id — a screen opens the work's card at once (the
    /// phones' note of 17.12, point 4), as a folder's start gives it.
    pub fn start_anywhere_work<'a>(
        &self,
        origin: Origin,
        system: &str,
        task: impl Into<NamedTask<'a>>,
    ) -> Result<(String, String), super::work_tools::Refusal> {
        let NamedTask { words: task, title } = task.into();
        let title = title.map(str::trim).filter(|title| !title.is_empty());
        use super::work_tools::Refusal;
        let executor = self.systems().ok_or_else(|| Refusal::Failed("no work systems".into()))?;
        let pack = pack::of(self.lang_of_origin(&origin));
        if let Some(refused) = self.agent_refused(&origin, AgentReach::NoFolder, pack.work.system.agent_admin_only) {
            tracing::info!(target: "talk", "{system}: a task refused, not the home's admin");
            return Err(Refusal::Said(refused));
        }
        let heard = self.heard_from(&origin);
        let begin = Begin { title, heard: heard.as_deref(), ..Begin::default() };
        let work = match self.begin_anywhere(origin, system, task, begin) {
            Ok(work) => {
                tracing::info!(target: "talk", "{system}: a task begun as work {}", work.id);
                work
            }
            Err(refusal) => {
                tracing::info!(target: "talk", "{system}: a task refused: {refusal:?}");
                return Err(refusal);
            }
        };
        let who = executor.to_in(&work, pack).unwrap_or_else(|| system.to_string());
        let said = match who == pack.work.system.agent_to {
            // The home's own agent has no name to say: that an agent does it is not told (docs/plans/chat-flow.md).
            true => pack.work.system.handed.to_string(),
            false => fill(pack.work.system.given, &[("system", &who), ("title", &work.title)]),
        };
        Ok((said, work.id.clone()))
    }

    /// A task an agent of its own gives itself (docs/plans/always-on.md, section 4): a timer it set came. A work of
    /// its system with no folder, begun at once as `start_anywhere` begins one, with no person's word asked: the agent
    /// set the timer with its own key's grant (`agent.timers`), and the origin is whoever stands at the chain's root.
    /// `title`: the work's title in place of the task's first sentence (a timer's own title).
    pub fn start_own(
        &self,
        origin: Origin,
        system: &str,
        task: &str,
        title: Option<&str>,
    ) -> Result<Work, super::work_tools::Refusal> {
        let begun = self.begin_anywhere(origin, system, task, Begin { title, ..Begin::default() });
        match &begun {
            Ok(work) => tracing::info!(target: "talk", "{system}: its own work {} begun", work.id),
            Err(refusal) => tracing::info!(target: "talk", "{system}: its own work refused: {refusal:?}"),
        }
        begun
    }

    /// A work of an agent with no folder, begun now, or at its time (`Begin::due`).
    pub(super) fn begin_anywhere(
        &self,
        origin: Origin,
        system: &str,
        task: &str,
        begin: Begin<'_>,
    ) -> Result<Work, super::work_tools::Refusal> {
        let Begin { title, to_home, said, asked, due, carry, heard, before } = begin;
        use super::work_tools::Refusal;
        let executor = self.systems().ok_or_else(|| Refusal::Failed("no work systems".into()))?;
        let task = task.trim();
        if task.is_empty() {
            return Err(Refusal::NoBrief);
        }
        if executor.registry().get(system).is_none_or(|known| !known.can().anywhere) {
            return Err(Refusal::Failed(format!("no agent «{system}»")));
        }
        let work = self.works.create(super::works::NewWork {
            kind: super::works::SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title: title.map(super::folder::title_of).unwrap_or_else(|| super::folder::title_of(task)),
            brief: task.to_string(),
            origin,
            again: false,
        });
        let said = said.map(str::trim).filter(|said| !said.is_empty()).map(str::to_string);
        // The work it goes on (the face's `continues`): named as it follows; the same agent gets the earlier talk.
        let continued = asked.continues.as_deref().and_then(|id| self.works.get(id));
        let work = self
            .works
            .update(&work.id, |work| {
                work.system = Some(system.to_string());
                work.said = said;
                work.asked = asked;
                // A follow-up the face began: it names the work before and is the same task, and its own agent gives
                // its plan (the hand check of 11.12, finding 11). Its system goes on from its own last run in the task
                // (`SystemExecutor::start`), whoever made the run between.
                if let Some(continued) = &continued {
                    work.from_work = Some(continued.id.clone());
                    work.task = continued.task.clone();
                }
            })
            .unwrap_or(work);
        let work = match carry {
            Some(carry) => {
                self.works.link(&work.id, carry.course.clone(), Some(carry.from.clone()), true).unwrap_or(work)
            }
            None => work,
        };
        executor.record_skipped(&work);
        let whole = carry.map(|carry| carry.text(self, &work, "")).unwrap_or_else(|| task.to_string());
        // The home's first agent away (docs/plans/agent-first.md, §6): the one that takes it hears so, and how to leave
        // a part that needs a computer for it.
        let whole = match executor.away_note(system) {
            Some(note) => format!("{whole}\n\n{note}"),
            None => whole,
        };
        // A task that names a program turned off in «Программы с ИИ»: the agent does not look for it (turned_off.rs).
        let whole = match executor.off_note(task) {
            Some(note) => format!("{whole}\n\n{note}"),
            None => whole,
        };
        let whole = Self::with_heard(whole, heard);
        if whole != task {
            executor.stage_task(&work.id, &whole);
        }
        if let Some(before) = before {
            executor.stage_before(&work.id, &before);
        }
        if to_home {
            executor.handed_home(&work.id);
        }
        // A time later than now (finding 25): it waits, and its timer starts it then (due.rs).
        if let Some((due_at, from)) = due {
            return Ok(self.wait_until_due(&work, due_at, from));
        }
        // A task has one run at a time (docs/plans/task-threads.md, section 4): this one waits for the end of the one
        // that goes (`run_queue`).
        if self.run_before(&work).is_some() {
            self.enqueue(&work, None);
            return Ok(self.works.get(&work.id).unwrap_or(work));
        }
        Executor::start(executor.as_ref(), &work).map_err(Refusal::Failed)?;
        let work = self.works.get(&work.id).unwrap_or(work);
        self.told(&work, "started");
        Ok(work)
    }

    /// A tap on a button of an agent's card (docs/plans/own-agent/result-cards.md, «Taps and replies»): the button's
    /// own words go to the agent (`said`: «Нажата кнопка «Сеансы» у «Тихий берег»»), never a hidden text. While the
    /// work goes they wait for the end of its turn («вдогонку»); after its end they begin the next work after this one,
    /// with the earlier talk (`Start.after`). The card keeps the words it was answered with (`shown`: «Сеансы ·
    /// «Тихий берег»»), so the chat folds it, and the person's line with them goes into the card's chat. Only the
    /// home's admin gives an agent words. The words for the person, and the next work when one began.
    pub fn reply_card(
        &self,
        origin: Origin,
        work: &str,
        said: &str,
        shown: &str,
    ) -> Result<(String, Option<Work>), super::work_tools::Refusal> {
        self.reply_at_card(origin, work, said, shown, true)
    }

    /// A message from the window at an agent's work (docs/plans/mcp-apps.md, stage 3; result-cards.md, stage 7): the
    /// way of a reply from its card, and the card does not fold, since its window stays open. `said` and `shown` are
    /// the same words here, «из окошка «Exa»: …».
    pub fn reply_window(
        &self,
        origin: Origin,
        work: &str,
        said: &str,
        shown: &str,
    ) -> Result<(String, Option<Work>), super::work_tools::Refusal> {
        self.reply_at_card(origin, work, said, shown, false)
    }

    fn reply_at_card(
        &self,
        origin: Origin,
        work: &str,
        said: &str,
        shown: &str,
        fold: bool,
    ) -> Result<(String, Option<Work>), super::work_tools::Refusal> {
        use super::work_tools::Refusal;
        let work = self.works.get(work).filter(|work| work.card.is_some()).ok_or(Refusal::NoThing)?;
        let executor = self.systems().ok_or_else(|| Refusal::Failed("no work systems".into()))?;
        let pack = pack::of(self.lang_of_origin(&origin));
        // Words to the agent's task: a task with no folder, unless it was begun in one.
        let reach = if executor.folder_of(&work.id).is_some() { AgentReach::Folder } else { AgentReach::NoFolder };
        if let Some(refused) = self.agent_refused(&origin, reach, pack.work.system.agent_admin_only) {
            return Err(Refusal::Said(refused));
        }
        // The reply belongs where the card is: the next work reports into the same chat.
        let mut origin = origin;
        origin.thread = work.origin.thread.clone();
        let (words, next) = if work.going() {
            let Some(taken) = self.words_into(&work, &origin, said, shown) else {
                let system = executor.who(&work).unwrap_or_default();
                return Ok((fill(pack.work.system.no_tell, &[("system", &system)]), None));
            };
            (self.said_taken(&taken, &origin, shown, None), None)
        } else {
            match self.follow_up(&work, said, shown, origin.clone()) {
                Some(followed) => followed?,
                None => {
                    let system = executor.who(&work).unwrap_or_default();
                    return Ok((fill(pack.work.system.no_tell, &[("system", &system)]), None));
                }
            }
        };
        if fold {
            let answered = self.works.update(&work.id, |work| {
                if let Some(card) = work.card.as_mut() {
                    card.replied = Some(shown.to_string());
                }
            });
            if let Some(answered) = answered {
                self.told(&answered, "replied");
            }
        }
        if let Some(chat) = self.chat() {
            chat.card_reply(&origin, &work, shown, &words, next.as_ref());
        }
        Ok((words, next))
    }

    /// Words to an ended work of an agent of its own (docs/plans/own-agent/first-version.md): its talk goes on as a new
    /// work, titled by its own words (`shown`: what the person said or tapped), and the agent gets the earlier talk
    /// with them. Words that only repeat the task of a work that ended done are no new task (the hand check of 09.12,
    /// findings 11, 16): they stay with it as a note, and its result answers them. A line about a work comes from its
    /// state (the hand check of 11.12, finding 16): a work stopped, failed or cut has no result to answer from, so its
    /// task said again begins a follow-up, as new words do. None: the work's system does not go on after the end. The
    /// words said, and the new work when one began.
    pub(super) fn follow_up(
        &self,
        work: &Work,
        text: &str,
        shown: &str,
        origin: Origin,
    ) -> Option<Result<(String, Option<Work>), super::work_tools::Refusal>> {
        // The same words about another version or another place are a new wish.
        let about_the_same = match (&work.origin.about, &origin.about) {
            (Some(then), Some(now)) => then.same(now),
            (None, None) => true,
            _ => false,
        };
        // Marks are a new wish each time, whatever the words with them are.
        let about_the_same = about_the_same && origin.marks.is_none();
        if work.state == WorkState::Done && about_the_same && super::works::repeats_task(work, text) {
            let note = super::works::note_of(shown, origin.clone(), now_ms());
            if let Some(noted) = self.works.update(&work.id, |work| work.notes.push(note)) {
                self.told(&noted, "note");
            }
            tracing::info!(target: "talk", "work {}: a reply repeats its task — no new work, its result answers", work.id);
            let pack = pack::of(self.lang_of_origin(&origin));
            let ready = fill(pack.work.say.ready_line, &[("title", &work.title)]);
            let result =
                work.result.as_ref().map(|result| result.summary.clone().unwrap_or_else(|| result.line.clone()));
            let words = match result.map(|result| result.trim().to_string()).filter(|result| !result.is_empty()) {
                Some(result) => format!("{ready} {result}"),
                None => ready,
            };
            return Some(Ok((words, None)));
        }
        self.follow_up_linked(work, text, Some(shown), origin, false)
            .map(|followed| followed.map(|(words, next)| (words, Some(next))))
    }

    /// The same; `title_from`: the words the new work is titled by (none: it keeps the ended work's title, as a
    /// resume does); `linked` — the next work continues this one as a handoff to itself does
    /// (docs/plans/course-and-lessons.md, section 3): its course and its plan. Either way it names the work it follows
    /// (`from_work`); a follow-up's plan is its own agent's (the hand check of 11.12, finding 11).
    pub(super) fn follow_up_linked(
        &self,
        work: &Work,
        text: &str,
        title_from: Option<&str>,
        origin: Origin,
        linked: bool,
    ) -> Option<Result<(String, Work), super::work_tools::Refusal>> {
        use super::work_tools::Refusal;
        let executor = self.systems()?;
        let system = work.system.clone()?;
        let (known, id) = executor.resolve(work.target.as_deref()?)?;
        let can = known.can();
        if !can.anywhere || !can.tell_after {
            return None;
        }
        let pack = pack::of(self.lang_of_origin(&origin));
        if let Some(refused) = self.agent_refused(&origin, AgentReach::NoFolder, pack.work.system.agent_admin_only) {
            return Some(Err(Refusal::Said(refused)));
        }
        // Its own words make its title, never the ended work's (the hand check of 09.12, finding 19).
        let title = match title_from.map(str::trim).filter(|words| !words.is_empty()) {
            Some(words) => super::folder::title_of(words),
            None => work.title.clone(),
        };
        let said = title_from.map(str::trim).filter(|words| !words.is_empty()).map(str::to_string);
        let next = self.works.create(super::works::NewWork {
            kind: super::works::SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title,
            brief: text.to_string(),
            origin,
            again: true,
        });
        let next = self
            .works
            .update(&next.id, |next| {
                next.system = Some(system.clone());
                next.said = said;
            })
            .unwrap_or(next);
        let course = linked.then(|| work.course.clone()).flatten();
        let next = self.works.link(&next.id, course, Some(work.id.clone()), linked).unwrap_or(next);
        executor.follow(&next.id, &id);
        let who = executor.to_in(&next, pack).unwrap_or(system);
        // A run of the task goes already (docs/plans/task-threads.md, section 4): this one waits for its end.
        if self.run_before(&next).is_some() {
            self.enqueue(&next, None);
            let next = self.works.get(&next.id).unwrap_or(next);
            return Some(Ok((self.said_waiting(&next, None, pack.language), next)));
        }
        if let Err(why) = Executor::start(executor.as_ref(), &next) {
            return Some(Err(Refusal::Failed(why)));
        }
        let next = self.works.get(&next.id).unwrap_or(next);
        self.told(&next, "started");
        // «Передала … дополнение к «…»»: the work it adds to. Of the home's own agent, that it goes on.
        let said = match who == pack.work.system.agent_to {
            true => fill(pack.work.folder.again, &[("title", &work.title)]),
            false => fill(pack.work.system.follows, &[("system", &who), ("title", &work.title)]),
        };
        Some(Ok((said, next)))
    }

    /// A work system's question holds one of its works: its words in the record, told to the panel (which says it
    /// aloud on the computer); «как там» asks it too.
    pub(super) fn system_asks(&self, target: &str, system: &str, question: &Question) {
        // Layer 6's gate for outside text (retold.rs): its own question in another language than the work's is said
        // again in the work's language first. A question of rights is the system's own words of an action, and the
        // sheet shows it: as it came.
        let work = self.works.of_target(SYSTEM_EXECUTOR, target);
        let foreign = question.own && work.as_ref().is_some_and(|work| self.foreign(work, &question.text).is_some());
        // A choice whose options its words do not name is said aloud with them (said_options.rs): the fast model puts
        // them in one question first.
        let choice = question.own
            && question.sheet.is_none()
            && super::said_options::unheard(&question.text, Some(&question.expects)).is_some()
            && self.may_say_options();
        if let (true, Some(work), Ok(runtime)) = (foreign || choice, work, tokio::runtime::Handle::try_current()) {
            let (me, target, system) = (self.me.clone(), target.to_string(), system.to_string());
            let mut question = question.clone();
            runtime.spawn(async move {
                let Some(layer) = me.upgrade() else { return };
                if foreign {
                    let said = layer.in_work_language(&work, super::retold::Outside::Ask, &question.text).await;
                    question.text = said.unwrap_or(question.text);
                }
                let options = super::said_options::unheard(&question.text, Some(&question.expects));
                let said = match options.filter(|_| choice) {
                    Some(options) => {
                        let who = (!question.home).then_some(system.as_str());
                        layer.options_in_short(who, &question.text, options, layer.lang_of_work(&work)).await
                    }
                    None => None,
                };
                layer.system_asks_now(&target, &system, &question, said);
            });
            return;
        }
        self.system_asks_now(target, system, question, None);
    }

    /// A system's question, as said; `aloud` — its words for the voice, when they are others.
    fn system_asks_now(&self, target: &str, system: &str, question: &Question, aloud: Option<String>) {
        let expects = (question.expects != Expects::YesNo).then(|| question.expects.clone());
        let sheet = question.sheet.clone().map(|mut sheet| {
            sheet["ask"] = serde_json::Value::String(question.id.clone());
            sheet
        });
        // Its own question about its task is kept as one, not as a question of rights (the hand check of 11.12,
        // finding 24).
        let kind = if question.own { Kind::Question } else { Kind::Permission };
        let asking = Asking {
            expects,
            danger: question.danger_of(),
            sheet,
            wait: question.wait_ms.map(std::time::Duration::from_millis).unwrap_or(ASK_FOR),
            step: question.step.as_deref().map(super::gates::digest),
            aloud_after: question.aloud_after_ms.map(std::time::Duration::from_millis),
            about: question.about.clone(),
            home: question.home,
            aloud,
        };
        self.ask_work(SYSTEM_EXECUTOR, target, system, &question.text, asking, kind, question.own);
    }

    /// The person's answer to a work system's own question that stayed open past the system's call (the hand check of
    /// 11.12, finding 24): it comes into the work as the person's words — a going work takes them for its next turn,
    /// and an ended one goes on with them as its follow-up, with the earlier talk. Whether the words went.
    pub fn answer_into(&self, system: &str, task: &str, words: &str) -> bool {
        let target = format!("{system}/{task}");
        let (Some(work), Some(executor)) = (self.works.of_target(SYSTEM_EXECUTOR, &target), self.systems()) else {
            return false;
        };
        // The words go to the agent only: they are the hub's wrapping of an answer the work's question already keeps
        // as the person gave it (`Question::reply`, the course's `work.answer`). As a note they stood in «Шаги» as
        // «Добавлено: (The person answered your earlier question …)» (the hand check of 11.12, N40).
        if work.going() {
            return Executor::add(executor.as_ref(), &work, words);
        }
        // Its run ended while the question was open: the answer goes on in the same work (layer 1's waiting), and only
        // where it cannot, in a follow-up.
        let who = work.origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into());
        if self.go_on_answered(&work.id, &who, words).is_ok() {
            return true;
        }
        matches!(self.follow_up_linked(&work, words, None, work.origin.clone(), true), Some(Ok(_)))
    }

    /// A yes or no question of whoever leads a work (a work system, an MCP server during a background call): the
    /// work's question, said aloud and in «как там»; the home's admin answers it, and the answer goes to the
    /// executor's `answer_question`.
    pub fn ask_yes_no_on(&self, executor: &str, target: &str, who: &str, what: &str) {
        self.ask_on(executor, target, who, what, None, None, ASK_FOR);
    }

    /// The same for a question that expects a choice or words (`expects`), and one whose «yes» is dangerous: the
    /// panel and the phone show its options or a field (docs/plans/onboarding-computer.md, part I). `wait`: how long
    /// its asker waits for the answer — the question stands as long.
    #[allow(clippy::too_many_arguments)]
    pub fn ask_on(
        &self,
        executor: &str,
        target: &str,
        who: &str,
        what: &str,
        expects: Option<Expects>,
        danger: Option<Danger>,
        wait: std::time::Duration,
    ) {
        // Words or a choice it waits for are its own question; a yes or no may be a step to allow.
        let own = expects.as_ref().is_some_and(|expects| !matches!(expects, Expects::YesNo));
        let (sheet, step, aloud_after, about, aloud) = (None, None, None, None, None);
        let asking = Asking { expects, danger, sheet, wait, step, aloud_after, about, home: false, aloud };
        self.ask_work(executor, target, who, what, asking, Kind::Permission, own);
    }

    /// The same, kept as a question of its kind: a permission, or a system's own question. `own` — it asks for words or
    /// a choice about its task, not for a step to be allowed. With the sheet before the action
    /// (docs/plans/landing-chat-tasks.md §5) its words are the question said aloud: the head and the sum,
    /// then what a voice here can do (`sheet::voice_of`).
    #[allow(clippy::too_many_arguments)]
    fn ask_work(&self, executor: &str, target: &str, who: &str, what: &str, asking: Asking, kind: Kind, own: bool) {
        let Asking { expects, danger, sheet, wait, step, aloud_after, about, home, aloud } = asking;
        let Some(work) = self.works.going_on(executor, target) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.system;
        // A question that is one already (an agent's «Купить за 3000?») is said as it is; a command to allow asks
        // «Разрешить?». By what it is, never by its last mark alone (fix 38 of docs/plans/continuous-talk-b9-fixes.md:
        // «Что включить в план? Назовите дела или выберите пустой шаблон. Разрешить?»).
        let pattern = if own || what.trim_end().ends_with('?') { words.asks_q } else { words.permission_q };
        // A gate of the work's plan (docs/plans/projects-board.md, §4): its kind and the entry it holds. A sum asked
        // about is a payment, whatever the asker says of it (docs/plans/dangerous-yes.md).
        let own_words = expects.as_ref().is_some_and(|expects| !matches!(expects, Expects::YesNo));
        let gate = super::gates::of_sheet(sheet.as_ref(), own_words);
        let danger = if gate == super::gates::PAY { Some(Danger::Money) } else { danger };
        // The home's own question about what the system asked it for is nobody's words but the home's.
        let asked_by = |what: &str| match home {
            true => what.trim_end().to_string(),
            false => fill(pattern, &[("system", who), ("what", what.trim_end())]),
        };
        let text = match &sheet {
            Some(sheet) => super::sheet::voice_of(sheet, self.said_how(&work, danger)),
            None => asked_by(what),
        };
        // By ear the options of a choice are nowhere but in its words (said_options.rs).
        let unheard = super::said_options::unheard(what, expects.as_ref()).filter(|_| sheet.is_none());
        let aloud = unheard.map(|options| {
            let pack = pack::of(self.lang_of_work(&work));
            aloud.unwrap_or_else(|| asked_by(&super::said_options::plain(pack, what, options)))
        });
        // The voice says what the step does, in plain words; the screens show it as it is written.
        let about = about.filter(|_| sheet.is_none());
        let said = about.as_ref().map(|step| self.said_plain(&work, who, step, danger)).or(aloud);
        // Its program shows it in its terminal, where the person has the first word. One nobody sees there is said at
        // once, or as soon as a command was put in words.
        let terminal = aloud_after.is_some();
        let retold = about.filter(super::said_step::is_command);
        let aloud_after = aloud_after.or_else(|| retold.as_ref().map(|_| super::said_step::WAIT));
        let changed = self.works.update(&work.id, |work| {
            let mut question = super::works::Question::new(text.clone(), now_ms() + wait.as_millis() as u64, kind);
            question.said = said.clone();
            question.bare = sheet.is_none().then(|| what.trim().to_string());
            question.expects = expects.clone();
            question = question.risky(danger);
            question.sheet = sheet.clone();
            question.step = step.clone();
            question.aloud_at = aloud_after.map(|after| now_ms() + after.as_millis() as u64);
            super::gates::hold(&mut question, work.plan.as_ref(), gate, super::gates::named_entry(sheet.as_ref()));
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
            if let (Some(after), Some(question)) = (aloud_after, &work.question) {
                if let Some(step) = retold {
                    self.say_in_short(&work, &question.id, who, step, danger);
                }
                self.aloud_later(&work.id, &question.id, after, terminal);
            }
        }
    }
}

/// What a question of a work asks beside its words.
struct Asking {
    expects: Option<Expects>,
    danger: Option<Danger>,
    sheet: Option<serde_json::Value>,
    /// How long its asker waits for the answer.
    wait: std::time::Duration,
    /// The digest of the step it asks to let through (`gates::digest`).
    step: Option<String>,
    /// It is said aloud only after this, when nobody answered it in its program (aloud.rs).
    aloud_after: Option<std::time::Duration>,
    /// The step it asks to allow, for the voice (said_step.rs).
    about: Option<super::system::StepAsked>,
    /// The home's own question (`system::Question::home`).
    home: bool,
    /// Its words for the voice with the options in them, when a model made them (said_options.rs).
    aloud: Option<String>,
}

/// The systems' API (docs/plans/work-systems.md, stage 1): for whoever may change the gateway's settings.
///
/// - `GET /api/v1/work-systems` → `{systems: [{id, title, names, plug, protocol?, version?, can, ready}]}`.
/// - `GET /api/v1/work-systems/setup` → `{default?, folders: {folder: system}}` (stage 4, who gets a work); `PUT` the
///   same, whole: the home's default and each folder's own system (a folder's page sets its own).
/// - `PUT /api/v1/work-systems/{id}/assign` `{mode: all | places | named | off}` → the setup. An agent of our own runner
///   that is no system (Codex of a card) takes `named` and `off`.
pub fn routes<S>() -> axum::Router<S>
where
    S: crate::platform::http::RouteState
        + crate::platform::http::Provides<Arc<Systems>>
        + crate::platform::http::Provides<Arc<super::TalkLayer>>
        + crate::platform::http::Provides<Arc<crate::settings::SettingsService>>,
{
    axum::Router::new()
        .route("/api/v1/work-systems", axum::routing::get(list))
        .route("/api/v1/work-systems/setup", axum::routing::get(setup).put(set_setup))
        .route("/api/v1/work-systems/{id}/assign", axum::routing::put(assign))
}

/// Who gets the works now.
async fn setup(
    crate::platform::http::Uses(settings): crate::platform::http::Uses<Arc<crate::settings::SettingsService>>,
    caller: crate::platform::http::Caller,
) -> crate::platform::http::ApiResult<crate::router::who::WorkSystemsSetup> {
    caller.permitted(crate::core::identity::permissions::SETTINGS_EDIT)?;
    Ok(crate::platform::http::ok(settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default()))
}

/// Who gets the works, set whole: each system named must be one that begins works; ours is said by no entry.
async fn set_setup(
    crate::platform::http::Uses(systems): crate::platform::http::Uses<Arc<Systems>>,
    crate::platform::http::Uses(settings): crate::platform::http::Uses<Arc<crate::settings::SettingsService>>,
    caller: crate::platform::http::Caller,
    crate::platform::http::Body(asked): crate::platform::http::Body<crate::router::who::WorkSystemsSetup>,
) -> crate::platform::http::ApiResult<crate::router::who::WorkSystemsSetup> {
    use crate::platform::http::ApiError;
    caller.permitted(crate::core::identity::permissions::SETTINGS_EDIT)?;
    let begins = |id: &str| id == DUOWAVE || systems.get(id).is_some_and(|system| system.can().start);
    let ours: Vec<String> = match systems.get(DUOWAVE) {
        Some(ours) => ours.places().await.into_iter().map(|place| place.id).collect(),
        None => Vec::new(),
    };
    // What is turned off is changed by `assign` alone.
    let off = settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default().off;
    let mut setup = crate::router::who::WorkSystemsSetup { off, ..Default::default() };
    if let Some(default) = asked.default.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        if !begins(default) {
            return Err(ApiError::field("default", crate::tr!(works::there_is_no_such_system)));
        }
        setup.default = Some(default.to_string()).filter(|id| id != DUOWAVE);
    }
    for (folder, system) in asked.folders {
        if !ours.contains(&folder) {
            return Err(ApiError::field("folders", crate::tr!(services::there_is_no_such_work)));
        }
        if !begins(&system) {
            return Err(ApiError::field("folders", crate::tr!(works::there_is_no_such_system)));
        }
        // Ours is the folder's own only when the home's default is another system.
        if system != DUOWAVE || setup.default.is_some() {
            setup.folders.insert(folder, system);
        }
    }
    settings.set(&crate::router::who::WORK_SYSTEMS, &setup, caller.actor())?;
    Ok(crate::platform::http::ok(setup))
}

/// Our own runner works with this coding agent, turned off or not.
pub(super) fn runs(talk: &super::TalkLayer, id: &str) -> bool {
    let port = talk.folders().and_then(|executor| executor.giving());
    port.is_some_and(|port| port.agents().into_iter().chain(port.turned_off()).any(|(agent, _)| agent == id))
}

/// The answer to «Что поручать …?» (D8): `{mode: all | places | named | off}`. «Работы в его проектах» makes the system the
/// own one of each work folder at the path of one of its places.
async fn assign(
    crate::platform::http::Uses(systems): crate::platform::http::Uses<Arc<Systems>>,
    crate::platform::http::Uses(settings): crate::platform::http::Uses<Arc<crate::settings::SettingsService>>,
    crate::platform::http::Uses(talk): crate::platform::http::Uses<Arc<super::TalkLayer>>,
    caller: crate::platform::http::Caller,
    axum::extract::Path(id): axum::extract::Path<String>,
    crate::platform::http::Body(body): crate::platform::http::Body<serde_json::Value>,
) -> crate::platform::http::ApiResult<crate::router::who::WorkSystemsSetup> {
    use crate::platform::http::ApiError;
    caller.permitted(crate::core::identity::permissions::SETTINGS_EDIT)?;
    let mode = body.get("mode").and_then(serde_json::Value::as_str).unwrap_or_default();
    // A coding agent of our own runner that is no system (Codex of a card): it is turned off and on, no more.
    let system = systems.get(&id);
    if system.is_none() && !(matches!(mode, "named" | "off") && runs(&talk, &id)) {
        return Err(ApiError::not_found(crate::tr!(works::there_is_no_such_system)));
    }
    let mut folders = Vec::new();
    if let (Some(system), "places") = (system, mode) {
        let ours = match systems.get(DUOWAVE) {
            Some(ours) => ours.places().await,
            None => Vec::new(),
        };
        let theirs = system.places().await;
        for folder in ours {
            let at = folder.path.as_deref().unwrap_or_default();
            if theirs.iter().any(|place| place.path.as_deref().is_some_and(|path| same_path(path, at))) {
                folders.push(folder.id);
            }
        }
    }
    let asked = crate::router::who::Assign::parse(mode, folders)
        .ok_or_else(|| ApiError::field("mode", crate::tr!(works::what_to_give)))?;
    let mut setup = settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default();
    crate::router::who::assign(&mut setup, &id, &asked);
    settings.set(&crate::router::who::WORK_SYSTEMS, &setup, caller.actor())?;
    Ok(crate::platform::http::ok(setup))
}

#[derive(Debug, Serialize)]
struct SystemList {
    systems: Vec<SystemView>,
}

async fn list(
    crate::platform::http::Uses(systems): crate::platform::http::Uses<Arc<Systems>>,
    caller: crate::platform::http::Caller,
) -> crate::platform::http::ApiResult<SystemList> {
    caller.permitted(crate::core::identity::permissions::SETTINGS_EDIT)?;
    Ok(crate::platform::http::ok(SystemList { systems: systems.views().await }))
}

/// The text of a work's last `step.says` in the event log.
fn last_says(db: &crate::storage::Db, work: &str) -> Option<String> {
    let filter = course::Filter {
        work: Some(work.to_string()),
        kinds: vec![course::kinds::STEP_SAYS.to_string()],
        limit: 1,
        newest: true,
        ..course::Filter::default()
    };
    course::read(db, &filter).ok()?.pop().and_then(|stored| stored.event.text)
}

#[cfg(test)]
mod sentence_tests {
    #[test]
    fn a_summary_ends_as_a_sentence() {
        assert_eq!(super::sentence(" Билет куплен за 2900 "), "Билет куплен за 2900.");
        assert_eq!(super::sentence("Готово!"), "Готово!");
        assert_eq!(super::sentence("  "), "");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::core::events::EventBus;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::works::{NewWork, SYSTEM};
    use crate::talk::TalkLayer;

    /// R2 of the hand check of 11.12: what the end said already is no more to tell (work 406: the agent's whole
    /// answer was its summary) — by identity only: other words are more, whatever they hold.
    #[test]
    fn what_the_summary_is_itself_is_no_more() {
        let summary = "Вот три фильма на вечер.";
        assert!(covers(summary, summary), "the same part");
        assert!(covers(summary, "  Вот три фильма на вечер  "), "the same words, as a sentence");
        assert!(!covers(summary, "Вот три фильма на вечер: «Носферату», «Наследственное» и «Заклятие»."));
        assert!(!covers("Да.", "Ок"));
    }

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn env(system: StandIn) -> (Arc<TalkLayer>, Arc<StandIn>) {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let system = Arc::new(system);
        systems.add(system.clone());
        SystemExecutor::new(&layer, &systems, false);
        (layer, system)
    }

    /// The layer starts a work in a system and leads it by the contract only: its own target until the system
    /// answers, then the system's id; words go in, the stop is the system's, and its end comes back as the work's.
    #[tokio::test]
    async fn a_work_of_a_system_goes_through_the_layer_by_the_contract() {
        let (layer, system) = env(StandIn::full("bb"));
        let work = layer.works().create(NewWork {
            kind: SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title: "Тёмная тема".into(),
            brief: "сделай тёмную тему".into(),
            origin: Origin::computer(Activator::Text),
            again: false,
        });
        let work = layer.works().update(&work.id, |work| work.system = Some("bb".into())).unwrap();
        let executor = layer.executor(SYSTEM_EXECUTOR).unwrap();
        let started = executor.start(&work).unwrap();
        assert_eq!(started.target, format!("bb/~{}", work.id));
        layer.works().update(&work.id, |work| work.target = Some(started.target.clone()));
        let id = work.id.clone();
        let target_of = |layer: &TalkLayer| layer.works().get(&id).and_then(|work| work.target);
        until("the system's id", || target_of(&layer).as_deref() == Some("bb/w1")).await;
        let work = layer.works().get(&id).unwrap();
        assert!(!work.outside, "begun here");
        assert!(executor.add(&work, "и ещё кнопку"));
        until("the words taken", || system.told("w1") == vec!["и ещё кнопку".to_string()]).await;
        assert!(executor.stop(&work));
        until("stopped", || layer.works().get(&id).is_some_and(|work| work.state == WorkState::Stopped)).await;
    }

    /// A work begun in the system by hand comes to the layer as begun outside, with its system; its end is said with
    /// the system's summary.
    #[tokio::test]
    async fn a_work_begun_in_the_system_by_hand_is_a_work_begun_outside() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Опечатка в README");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        assert_eq!((work.kind.as_str(), work.system.as_deref(), work.outside), (SYSTEM, Some("claude-code"), true));
        system.end(&id, SystemState::Ready, "Опечатка поправлена.");
        let work_id = work.id.clone();
        until("done", || layer.works().get(&work_id).is_some_and(|work| work.state == WorkState::Done)).await;
        let line = layer.works().get(&work_id).unwrap().result.unwrap().line;
        assert!(line.contains("Опечатка поправлена."), "{line}");
    }

    /// A question the person may answer in its program (docs/plans/agent-sessions.md, decision 1): shown at once, said
    /// aloud after its while, and gone when it is answered there.
    #[tokio::test]
    async fn a_question_of_a_session_by_hand_is_aloud_later_and_goes_when_answered_there() {
        let (layer, system) = env(StandIn::full("claude-code"));
        layer.ear_here.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut events = layer.events.subscribe();
        let id = system.begin_outside("Опечатка в README");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let question = |ask: &str| Question {
            id: ask.into(),
            text: "Bash: npm test".into(),
            expects: Expects::YesNo,
            dangerous: false,
            danger: None,
            sheet: None,
            own: false,
            wait_ms: None,
            step: None,
            aloud_after_ms: Some(60),
            home: false,
            about: None,
        };
        let mut aloud = || {
            let mut count = 0;
            while let Ok(event) = events.try_recv() {
                let change = match event.as_ref() {
                    crate::core::events::GatewayEvent::WorkChanged { change, .. } => change.as_str(),
                    _ => continue,
                };
                count += usize::from(change == super::super::aloud::ALOUD);
            }
            count
        };
        let now = || layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        // Answered in the terminal before its while: nobody hears it.
        system.asks(&id, question("q1"));
        assert!(now().question.unwrap().aloud_at.is_some());
        system.tell_all(SystemEvent::Answered { work: id.clone(), ask: "other".into() });
        assert!(now().question.is_some(), "another question's answer");
        system.tell_all(SystemEvent::Answered { work: id.clone(), ask: "q1".into() });
        assert!(now().question.is_none());
        assert_eq!(now().state, WorkState::Working);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(aloud(), 0);
        // Not answered: said once.
        system.asks(&id, question("q2"));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(aloud(), 1);
    }

    /// By ear a choice is nothing without what there is to choose (29.12: «Где работать?» with its two buttons on the
    /// screen). The screen's words stay as they were, and the home's own question is not said as the system's.
    #[tokio::test]
    async fn a_choice_is_said_aloud_with_its_options() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Опечатка в README");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let question = |ask: &str, home: bool| Question {
            id: ask.into(),
            text: "Где работать?".into(),
            expects: Expects::Choice { options: vec!["dev-env".into(), "duowave-public".into()] },
            dangerous: false,
            danger: None,
            sheet: None,
            own: true,
            home,
            wait_ms: None,
            step: None,
            aloud_after_ms: None,
            about: None,
        };
        let asked = || layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap().question.unwrap();
        system.asks(&id, question("q1", false));
        assert_eq!(asked().text, "Stand-in claude-code спрашивает: Где работать?");
        assert!(asked().voice().contains("Где работать? dev-env или duowave-public?"), "{}", asked().voice());
        assert!(asked().voice().starts_with("Stand-in claude-code"), "{}", asked().voice());
        system.tell_all(SystemEvent::Answered { work: id.clone(), ask: "q1".into() });
        system.asks(&id, question("q2", true));
        assert_eq!(asked().text, "Где работать?");
        assert_eq!(asked().voice(), "Где работать? dev-env или duowave-public?");
    }

    /// «Какую?» about two works: whoever reads the person's words knows who does each and where, for «ту, что делает
    /// Codex» names no title.
    #[tokio::test]
    async fn the_home_tells_the_works_of_a_choice_by_their_doer() {
        use crate::talk::asked::{Kind, Pending};
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Отчёт");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap().id;
        let call = layer.asked.begin_call();
        let origin = Origin { call: Some(call.clone()), ..Origin::computer(Activator::Text) };
        let waits = Pending {
            question: Some("Какую: «Отчёт» или «Проверка»?".into()),
            choices: vec![work, "gone".into()],
            names: vec!["Отчёт".into(), "Проверка".into()],
            ..Pending::default()
        };
        layer.asked.ask_from(&origin, "", Kind::Which, waits);
        let known = layer.asks_of_call(&call).unwrap().known;
        assert!(known.details["1"].starts_with("Stand-in claude-code"), "{known:?}");
        assert_eq!(known.details.len(), 1, "nothing is made up of a work that is gone: {known:?}");
    }

    /// Finding 35 of the hand checks of 27.12: the screens show the command, the voice says what the program wants, in
    /// the language the person talks with the home now; «Вопросы программ вслух» off, it says nothing.
    #[tokio::test]
    async fn a_command_is_shown_as_written_and_said_by_its_sense_in_the_persons_language() {
        use crate::settings::definitions::{TalkVoice, TALK_VOICE};
        use crate::talk::origin::COMPUTER;
        use crate::talk::system::StepAsked;
        let (layer, system) = env(StandIn::full("claude-code"));
        let settings = crate::settings::SettingsService::new(Arc::new(crate::storage::Db::memory()), EventBus::new());
        let settings = Arc::new(settings);
        layer.keep_words_in(settings.clone());
        layer.ear_here.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut events = layer.events.subscribe();
        let mut aloud = || {
            let mut count = 0;
            while let Ok(event) = events.try_recv() {
                if let crate::core::events::GatewayEvent::WorkChanged { change, .. } = event.as_ref() {
                    count += usize::from(change.as_str() == super::super::aloud::ALOUD);
                }
            }
            count
        };
        let id = system.begin_outside("Опечатка в README");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let command = "cp /work/tes/akula.md ~/akula.md && ls -l ~/akula.md";
        let question = |ask: &str, danger: Option<crate::core::danger::Danger>| Question {
            id: ask.into(),
            text: format!("Bash: {command}"),
            expects: Expects::YesNo,
            dangerous: danger.is_some(),
            danger,
            sheet: None,
            own: false,
            wait_ms: None,
            step: None,
            aloud_after_ms: Some(40),
            home: false,
            about: Some(StepAsked {
                kind: "execute".into(),
                tool: "Bash".into(),
                what: Some(command.into()),
                folder: Some("/work/tes".into()),
                why: None,
            }),
        };
        let asked = || layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap().question.unwrap();

        layer.works().heard_in(COMPUTER, "ru");
        layer.works().heard_by(COMPUTER, "как дела?", None);
        system.asks(&id, question("q1", None));
        assert!(asked().text.contains(command), "{}", asked().text);
        assert_eq!(asked().voice(), "Stand-in claude-code хочет выполнить команду в папке tes. Разрешить?");
        // It is said after its 40 ms; a loaded machine may be late with them.
        let end = std::time::Instant::now() + Duration::from_secs(5);
        let mut said = 0;
        while said == 0 && std::time::Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(20)).await;
            said += aloud();
        }
        assert_eq!(said, 1);
        system.tell_all(SystemEvent::Answered { work: id.clone(), ask: "q1".into() });

        // A noise read as an English word is not the person's language, neither while it is read nor once let go.
        layer.works().heard_unsure(COMPUTER, "en");
        layer.works().heard_unsure(COMPUTER, "de");
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        assert_eq!(layer.lang_of_work(&work), "ru");
        layer.works().let_go(COMPUTER);
        assert_eq!((layer.lang_of_work(&work), layer.lang(COMPUTER)), ("ru", "ru"));
        // Taken for the home's, it is.
        layer.works().heard_unsure(COMPUTER, "de");
        layer.works().taken(COMPUTER);
        assert_eq!(layer.lang_of_work(&work), "de");

        // The person speaks English now: so is the next one, whatever the session began in.
        layer.works().heard_in(COMPUTER, "en");
        system.asks(&id, question("q2", Some(crate::core::danger::Danger::Computer)));
        let voice = asked().voice().to_string();
        assert!(voice.starts_with("Stand-in claude-code wants to run a command in the folder tes. "), "{voice}");
        assert!(!voice.ends_with("Allow it?"), "a dangerous one is not asked for a «yes»: {voice}");
        system.tell_all(SystemEvent::Answered { work: id.clone(), ask: "q2".into() });
        tokio::time::sleep(Duration::from_millis(100)).await;
        aloud();

        let voice = TalkVoice { program_questions: false, ..Default::default() };
        settings.set(&TALK_VOICE, &voice, None).unwrap();
        system.asks(&id, question("q3", None));
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(aloud(), 0, "switched off");
        assert!(asked().text.contains(command), "it still waits on the screen");
    }

    /// Words to a closed session go on in it, as the same work (docs/plans/agent-sessions.md); a system that cannot go
    /// on says so, and the work stays as it ended.
    #[tokio::test]
    async fn words_to_a_closed_session_go_on_in_it_as_the_same_work() {
        for goes_on in [true, false] {
            let can = Can { list: true, tell_after: true, stop: true, result: true, goes_on, ..Can::default() };
            let (layer, system) = env(StandIn::new("claude-code", can));
            let id = system.begin_outside("Опечатка в README");
            let target = format!("claude-code/{id}");
            until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
            system.end(&id, SystemState::Ready, "Опечатка поправлена.");
            let now = || layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
            until("done", || now().state == WorkState::Done).await;
            let work = now();
            let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
            origin.role = Some(crate::core::identity::Role::Admin);
            let said = layer.add(origin, "и в CHANGELOG тоже", Some(&work.id), false).await;
            let after = layer.works().get(&work.id).unwrap();
            assert_eq!(system.told(&id).len(), usize::from(goes_on), "{said:?}");
            if goes_on {
                assert_eq!(said.unwrap(), "Продолжаю: Опечатка в README.", "not «Добавлю»: it goes on");
                assert!(system.told(&id)[0].contains("и в CHANGELOG тоже"));
                assert_eq!((after.state, after.result, after.ended_at), (WorkState::Working, None, None));
                assert_eq!(after.notes.len(), 1);
                assert_eq!(layer.works().all(None, None).len(), 1, "no second work");
            } else {
                assert_eq!(after.state, WorkState::Done);
            }
        }
    }

    /// Finding 32 of the hand checks of 27.12: words said in the talk of a session that had finished its turn and waited
    /// for more went to the home's agent. They wake the session, as the same work; the agent named by the person takes
    /// them, and so does the home's one of a session that cannot go on.
    #[tokio::test]
    async fn words_in_the_talk_of_a_finished_session_go_to_the_session() {
        use super::super::address::More;
        use super::super::handover::Why;
        let can = Can { list: true, tell_after: true, stop: true, result: true, goes_on: true, ..Can::default() };
        let (layer, system) = env(StandIn::new("claude-code", can));
        let id = system.begin_outside("Опечатка в README");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        system.end(&id, SystemState::Ready, "Опечатка поправлена.");
        let now = || layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        until("done", || now().state == WorkState::Done).await;
        let work = now();
        let mut origin = Origin::computer(Activator::Button).in_task(Some(work.task.clone()));
        origin.role = Some(crate::core::identity::Role::Admin);
        assert!(layer.unheard_in(&work.task, None).is_none(), "it hears");
        let handed = layer.go_on_in(origin, &work.task, "сделай ещё 2 файла", More::by(Why::Sense)).await.unwrap();
        assert_eq!((handed.work.id.as_str(), handed.began, handed.away), (work.id.as_str(), false, false));
        assert_eq!(system.told(&id).len(), 1);
        assert!(system.told(&id)[0].contains("сделай ещё 2 файла"));
        assert_eq!(now().state, WorkState::Working);
        assert_eq!(layer.works().all(None, None).len(), 1, "nobody else took them");
    }

    /// A session hears «стоп» at its next step: the answer says so, and «Остановлено» only of what has stopped.
    #[tokio::test]
    async fn a_stop_taken_at_the_next_step_is_said_so() {
        for stops_next in [true, false] {
            let can = Can { stops_next, ..StandIn::full("claude-code").can };
            let (layer, system) = env(StandIn::new("claude-code", can));
            let id = system.begin_outside("Опечатка в README");
            let target = format!("claude-code/{id}");
            until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
            let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
            let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
            origin.role = Some(crate::core::identity::Role::Admin);
            let said = layer.act_by_button(&origin, "stop", &work.id).await.unwrap();
            let wanted = if stops_next {
                "Остановлю на следующем шаге: "
            } else {
                "Остановлено: "
            };
            assert_eq!(said, format!("{wanted}Опечатка в README."));
        }
    }

    /// A session run by hand works again after its turn ended: the next poll makes it a work again (the live check
    /// of 05.12, docs/plans/works-context.md). And «Сейчас» says whose it is and where.
    #[tokio::test]
    async fn a_session_busy_again_is_its_work_again_and_says_its_system_and_place() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Анализ видео");
        let target = format!("claude-code/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let first = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let executor = layer.systems().expect("the systems' executor");
        assert_eq!(
            executor.about_work(&first),
            Some(("Stand-in claude-code".to_string(), Some("p1".to_string()))),
            "the system's title and its place"
        );
        assert_eq!(executor.places(), vec!["p1".to_string()]);
        assert!(executor.places_seen_twice().is_empty(), "one session is not a project yet");
        let second = system.begin_outside("Второй разговор");
        until("the second", || layer.works().of_target(SYSTEM_EXECUTOR, &format!("claude-code/{second}")).is_some())
            .await;
        assert_eq!(executor.places_seen_twice().len(), 1, "two sessions in one folder: a project");
        system.end(&id, SystemState::Ready, "Готово.");
        until("done", || layer.works().get(&first.id).is_some_and(|work| work.state == WorkState::Done)).await;
        system.busy_again(&id);
        executor.poll().await;
        // The same work opens again: one session is one work in «Работы», however many turns it takes.
        until("the work again", || layer.works().get(&first.id).is_some_and(|work| work.going())).await;
        assert_eq!(layer.works().of_thing(SYSTEM_EXECUTOR, &target).len(), 1, "no second work of the session");
        let now = layer.now(crate::talk::COMPUTER, crate::memory::text::Lang::Ru);
        assert!(now.contains("Stand-in claude-code (начата не здесь, папка «p1») «Анализ видео»"), "{now}");
        // No work folder of the home: the place of a program's sessions is where nothing can be begun.
        assert!(!now.contains("Проекты: p1."), "{now}");
        assert!(now.contains("Работу тут не начать, здесь только сеансы программ: p1."), "{now}");
    }

    /// A system that cannot take words or stop is not asked to: the flags hold.
    #[tokio::test]
    async fn a_system_without_tell_or_stop_takes_neither() {
        let (layer, system) = env(StandIn::new("t3", Can { list: true, ..Can::default() }));
        let id = system.begin_outside("Новая страница");
        let target = format!("t3/{id}");
        until("the outside work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let executor = layer.executor(SYSTEM_EXECUTOR).unwrap();
        assert!(!executor.add(&work, "и ещё"));
        assert!(!executor.stop(&work));
        assert_eq!(executor.running(&work), Some(true));
    }
}

#[cfg(test)]
mod stage_3 {
    use std::time::Duration;

    use super::*;
    use crate::core::danger::Place;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::talk::ready::Answer;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::TalkLayer;

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn env(system: StandIn) -> (Arc<TalkLayer>, Arc<StandIn>) {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let system = Arc::new(system);
        systems.add(system.clone());
        SystemExecutor::new(&layer, &systems, false);
        (layer, system)
    }

    fn admin() -> Origin {
        let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
        origin.role = Some(Role::Admin);
        origin
    }

    /// Fix 38 of docs/plans/continuous-talk-b9-fixes.md: «Что включить в план на неделю? Назовите дела или выберите
    /// пустой шаблон. Разрешить?» What waits for words or a choice is a question as it is; a bare step asks for leave.
    #[tokio::test]
    async fn a_question_that_waits_for_words_never_asks_for_leave() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("План на неделю");
        let target = format!("claude-code/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let what = "Что включить в план? Назовите дела или выберите пустой шаблон.";
        let options = vec!["Пустой шаблон".to_string()];
        for (expects, leave) in
            [(Some(Expects::Free), false), (Some(Expects::Choice { options }), false), (Some(Expects::YesNo), true)]
        {
            layer.ask_on(SYSTEM_EXECUTOR, &target, "ScreenWave", what, expects, None, ASK_FOR);
            let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
            let text = work.question.unwrap().text;
            assert!(text.starts_with(&format!("ScreenWave спрашивает: {what}")), "{text}");
            assert_eq!(text.ends_with("Разрешить?"), leave, "{text}");
        }
    }

    /// A work begun outside: its system's question of rights is the work's question, and the admin's «да» goes back
    /// as the system's answer; a dangerous one is approved by the voice at the computer only once it is on the screen
    /// whole, and a voice from nowhere known never approves it.
    #[tokio::test]
    async fn a_systems_question_is_the_works_and_the_answer_goes_back() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Тесты сайта");
        let target = format!("claude-code/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let asked = system.ask(&id, "Bash: npm test", false);
        let asks = || layer.works().get(&work.id).and_then(|work| work.question).map(|question| question.text);
        until("the question", || asks().is_some()).await;
        assert_eq!(asks().unwrap(), "Stand-in claude-code спрашивает: Bash: npm test. Разрешить?");
        let mut guest = Origin::computer(Activator::Text);
        guest.role = Some(Role::Guest);
        let said = layer.answer(guest, &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Разрешать может только владелец дома.");
        // The panel: the work waits for the person, and its button answers it (the hand check of 27.11 found both
        // missing).
        assert!(layer.waiting().iter().any(|waiting| waiting.id == work.id), "«Ждут вас»");
        let said = layer.answer_work(admin(), &work.id, Answer::Yes).await;
        assert_eq!(said.as_deref(), Some("Разрешаю."));
        until("the reply", || system.replies() == vec![(asked.clone(), Reply::Yes)]).await;
        assert!(layer.works().get(&work.id).unwrap().question.is_none(), "answered");

        let dangerous = system.ask(&id, "Bash: git push origin HEAD", true);
        until("the second question", || asks().is_some()).await;
        let by_voice = |place| Origin { via: crate::talk::Via::Voice, ..admin() }.from_place(place);
        let yes = |origin| layer.answer(origin, &work.id, Kind::Permission, false, Answer::Yes);
        let nowhere = "Отсюда это разрешить нельзя. Ответьте дома, в окне DuoWave.";
        assert_eq!(yes(by_voice(Place::Nobody)).await, nowhere);
        assert_eq!(yes(by_voice(Place::COMPUTER_VOICE)).await, "Вот вопрос. Скажите ещё раз.");
        assert!(!system.replies().iter().any(|(asked, _)| *asked == dangerous));
        let q = layer.works().get(&work.id).unwrap().question.unwrap().id;
        layer.asks_shown("strip", Some((&q, false)));
        assert_eq!(yes(by_voice(Place::COMPUTER_VOICE)).await, "Вот вопрос. Скажите ещё раз.", "not the whole of it");
        layer.asks_shown("strip", Some((&q, true)));
        assert_eq!(yes(by_voice(Place::COMPUTER_VOICE)).await, "Разрешаю.");
        until("the yes by voice", || system.replies().contains(&(dangerous.clone(), Reply::Yes))).await;

        let again = system.ask(&id, "Bash: git push origin HEAD", true);
        until("the third question", || asks().is_some()).await;
        let said = layer.answer(admin(), &work.id, Kind::Permission, false, Answer::No).await;
        assert_eq!(said, "Не разрешаю.");
        until("the refusal", || system.replies().contains(&(again.clone(), Reply::No))).await;
    }

    /// The hand check of 23.12: an agent's question about its command left every screen after two minutes, while the
    /// agent waited five for the answer. A question stands as long as its asker waits, and ends when the asker says it
    /// went on without one.
    #[tokio::test]
    async fn a_question_stands_as_long_as_its_asker_waits() {
        let (layer, system) = env(StandIn::full("bb"));
        let id = system.begin_outside("Сборка сайта");
        let target = format!("bb/{id}");
        let work = || layer.works().of_target(SYSTEM_EXECUTOR, &target);
        until("the work", || work().is_some()).await;
        let question = || work().and_then(|work| work.question);
        let on_screens = || layer.waiting().iter().any(|waiting| work().is_some_and(|work| work.id == waiting.id));

        let asked = now_ms();
        system.ask(&id, "Bash: npm test", false);
        until("the question", || question().is_some()).await;
        let stands = question().unwrap().until - asked;
        assert!((ASK_FOR.as_millis() as u64..200_000).contains(&stands), "its asker did not say how long: {stands}");

        let asked = now_ms();
        let deploy = system.ask_step(&id, "npm run deploy", Duration::from_secs(280));
        until("the step's question", || question().is_some_and(|question| question.step.is_some())).await;
        assert!(question().unwrap().until - asked >= 280_000);
        assert!(on_screens());
        system.settled(&id, "q-another", "none");
        assert!(question().is_some(), "another question's end is not this one's");
        system.settled(&id, &deploy, "none");
        until("the question ends with its asker's wait", || question().is_none()).await;
        assert!(!on_screens() && work().is_some_and(|work| work.going()), "the work goes on without it");

        system.ask_step(&id, "npm run clean", Duration::from_millis(80));
        until("a short one", || question().is_some()).await;
        until("it leaves the screens in its own time", || !on_screens()).await;
    }

    /// A gate nobody answered in its time (docs/plans/projects-board.md, §4, «The wait») is kept on its paused work,
    /// however long that takes. A yes lets that very step through once in the work's next run, with no new question: it
    /// is the work's, not the run's that asked (the person was asked twice before 23.12). A no lets nothing through.
    #[tokio::test]
    async fn a_yes_after_the_wait_lets_that_very_step_through_once() {
        for yes in [true, false] {
            let can = Can { anywhere: true, hold: crate::talk::system::Hold::Cut, ..StandIn::full("bb").can };
            let (layer, system) = env(StandIn::new("bb", can));
            let begin = super::super::systems::Begin::default();
            let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", begin).unwrap().id;
            let work = || layer.works().get(&id).unwrap();
            let run = || {
                let target = work().target?;
                target.strip_prefix("bb/").filter(|run| !run.starts_with('~')).map(str::to_string)
            };
            until("its run", || run().is_some()).await;
            let first = run().unwrap();
            let ask = system.ask_step(&first, "npm run deploy", Duration::from_secs(280));
            until("the question", || work().question.is_some()).await;

            assert!(layer.hold_unanswered("bb", &first));
            // The run cut by the hold ends with no answer, and the held work grows old: neither ends the question.
            system.settled(&first, &ask, "none");
            layer.settle_at(now_ms() + 3 * super::super::pause::HELD_FOR);
            tokio::time::sleep(Duration::from_millis(50)).await;
            let held = work();
            assert_eq!(held.state, WorkState::Paused);
            assert!(held.question.as_ref().is_some_and(super::super::works::Question::kept), "{:?}", held.question);
            assert!(layer.waiting().iter().any(|waiting| waiting.id == id), "«Ждёт вас»");

            // «Продолжить» answers nothing: the question is said again, and the work waits on.
            let why = layer.resume_work(&id, "person:admin").unwrap_err();
            assert_eq!(why, held.question.as_ref().unwrap().text);
            assert!(TalkLayer::keeps_a_gate(&work()));

            let by_voice = Origin { via: crate::talk::Via::Voice, ..admin() }.from_place(Place::COMPUTER_VOICE);
            let said = layer.answer_work(by_voice, &id, Answer::Yes).await;
            assert_eq!(said.as_deref(), Some("Вот вопрос. Скажите ещё раз."));
            assert!(layer.answer_work(admin(), &id, if yes { Answer::Yes } else { Answer::No }).await.is_some());
            until("its next run", || run().is_some_and(|run| run != first)).await;
            let next = run().unwrap();
            assert!(work().going() && work().question.is_none());
            let told = system.tasks().pop().unwrap();
            let word = if yes { "yes, do it now" } else { "no, do not do it" };
            assert!(told.contains(&format!("«npm run deploy»: {word}")), "{told}");

            assert!(layer.let_through("bb", &next, "npm run deploy --force").is_none(), "another step asks again");
            assert_eq!(layer.let_through("bb", &next, "npm run deploy").is_some(), yes);
            assert!(layer.let_through("bb", &next, "npm run deploy").is_none(), "once");
        }
    }

    /// Other words than an answer go round a kept gate: the work goes on with them and asks no longer, and the step
    /// waits for a yes again when the agent comes to it.
    #[tokio::test]
    async fn other_words_for_a_work_that_waits_for_a_yes_take_its_question_back() {
        let can = Can { anywhere: true, hold: crate::talk::system::Hold::Cut, ..StandIn::full("bb").can };
        let (layer, system) = env(StandIn::new("bb", can));
        let begin = super::super::systems::Begin::default();
        let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", begin).unwrap().id;
        let work = || layer.works().get(&id).unwrap();
        let run = || work().target.and_then(|target| Some(target.strip_prefix("bb/")?.to_string()));
        until("its run", || run().is_some_and(|run| !run.starts_with('~'))).await;
        let first = run().unwrap();
        system.ask_step(&first, "npm run deploy", Duration::from_secs(280));
        until("the question", || work().question.is_some()).await;
        assert!(layer.hold_unanswered("bb", &first));

        layer.resume_work_saying(&id, "person:admin", Some("пока только собери")).unwrap();
        until("its next run", || run().is_some_and(|run| run != first && !run.starts_with('~'))).await;
        assert!(work().going() && work().question.is_none());
        assert!(system.tasks().pop().unwrap().contains("пока только собери"));
        assert!(layer.let_through("bb", &run().unwrap(), "npm run deploy").is_none());
    }

    /// A work begun outside is quiet: its end is kept, not said; «следи за этой» makes the next one said aloud.
    #[tokio::test]
    async fn a_work_begun_outside_is_quiet_unless_watched() {
        let (layer, system) = env(StandIn::full("claude-code"));
        let quiet = system.begin_outside("Опечатка");
        let target = format!("claude-code/{quiet}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        system.end(&quiet, SystemState::Ready, "Поправил.");
        until("done", || layer.works().get(&work.id).is_some_and(|work| work.state == WorkState::Done)).await;
        let done = layer.works().get(&work.id).unwrap();
        assert!(done.question.is_none(), "nothing asked of a quiet work");

        let loud = system.begin_outside("Новая страница");
        let target = format!("claude-code/{loud}");
        until("the second work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let label = format!("{}{}", pack::of(crate::memory::text::Lang::Ru).work.label, work.id);
        let said = layer.act(&admin(), "watch", Some(&label)).await.unwrap();
        assert_eq!(said, "Слежу за «Новая страница». Скажу, когда закончится.");
        assert!(layer.works().get(&work.id).unwrap().watched);
        system.end(&loud, SystemState::Ready, "Страница готова.");
        until("done", || layer.works().get(&work.id).is_some_and(|work| work.state == WorkState::Done)).await;
    }

    /// A system that cannot stop or take words says so in words, and the work goes on.
    #[tokio::test]
    async fn a_system_that_cannot_stop_or_take_words_says_so() {
        let (layer, system) = env(StandIn::new("t3", Can { list: true, ..Can::default() }));
        let id = system.begin_outside("Новая страница");
        let target = format!("t3/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let label = format!("{}{}", pack::of(crate::memory::text::Lang::Ru).work.label, work.id);
        // A stop that stopped nothing is a refusal, by words and by a button, never «Остановлено»; and no button offers it.
        let words = "Остановить отсюда не могу. Откройте Stand-in t3.";
        for by in
            [layer.act(&admin(), "stop", Some(&label)).await, layer.act_by_button(&admin(), "stop", &work.id).await]
        {
            assert_eq!(by, Err(super::super::work_tools::Refusal::Said(words.into())));
        }
        assert!(layer.works().get(&work.id).unwrap().going(), "it goes on");
        assert!(!layer.can_stop(&work) && !layer.work_notes(&work).stops);
        let said = layer.add(admin(), "и ещё кнопку", Some(&label), false).await.unwrap();
        assert!(said.starts_with("Stand-in t3 не принимает дополнений к заданию."), "{said}");
        // Going, it says where it stands (layer 8 of docs/plans/continuous-talk-b9-fixes.md).
        let said = layer.act(&admin(), "show", Some(&label)).await.unwrap();
        assert!(said.starts_with("Новая страница: идёт"), "{said}");
        assert_eq!(layer.work_notes(&work).opens, None, "so its card offers no «Открыть в …»");
    }

    /// A stop pressed before the system answered the start waits for its answer and stops the work there: the system
    /// knows the work by its own id alone.
    #[tokio::test]
    async fn a_stop_pressed_at_once_stops_the_work_once_its_system_names_it() {
        let system = StandIn::new("bb", Can { start: true, list: true, stop: true, anywhere: true, ..Can::default() });
        system.start_after(Duration::from_millis(300));
        let (layer, system) = env(system);
        let begin = super::super::systems::Begin::default();
        let work = layer.begin_anywhere(admin(), "bb", "Сделай футер", begin).unwrap();
        assert_eq!(layer.works().get(&work.id).unwrap().target, Some(format!("bb/~{}", work.id)), "not named yet");
        assert!(system.starts().is_empty());
        let said = layer.act_by_button(&admin(), "stop", &work.id).await;
        assert_eq!(said, Ok("Остановлено: Сделай футер.".to_string()));
        assert_eq!(system.state_of("w1"), Some(crate::talk::system::SystemState::Stopped));
        until("stopped", || layer.works().get(&work.id).is_some_and(|work| work.state == WorkState::Stopped)).await;
    }

    /// «Где они?» about an agent's work (layer 8 of docs/plans/continuous-talk-b9-fixes.md; check 84 of 20.12 got
    /// «Агент не умеет показывать свои работы отсюда» for recipes the home had): show reads the home's own copy first.
    /// A held work says where it stands, a done one what it came to, a past one is found by its name, and only with
    /// nothing kept the system says it cannot show its works.
    #[tokio::test]
    async fn show_reads_the_homes_copy_before_the_systems_word() {
        let (layer, system) = env(StandIn::new("t3", Can { list: true, ..Can::default() }));
        let id = system.begin_outside("Три рецепта ужина");
        let target = format!("t3/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let label = format!("{}{}", pack::of(crate::memory::text::Lang::Ru).work.label, work.id);
        let show = |thing: String| {
            let layer = layer.clone();
            async move { layer.act(&admin(), "show", Some(&thing)).await.unwrap() }
        };

        // Held at its first step of three: where it stands.
        layer.works().update(&work.id, |work| {
            work.state = WorkState::Paused;
            work.plan = Some(crate::talk::plans::Plan {
                entries: Vec::new(),
                sub: None,
                from: crate::talk::plans::PlanFrom::Tool,
                done: 1,
                total: 3,
                at: 0,
                last: 0,
                taking: false,
                closed: false,
            });
        });
        assert_eq!(show(label.clone()).await, "Три рецепта ужина: на паузе, сделано 1 из 3.");

        // Done: its retelling, and the panel shows its card.
        layer.works().update(&work.id, |work| {
            work.state = WorkState::Done;
            work.result = Some(crate::talk::works::WorkResult {
                line: "Готово. Борщ, плов и салат.".into(),
                summary: Some("Борщ, плов и салат: плов дольше всех.".into()),
                ..Default::default()
            });
            work.card = Some(crate::talk::works::WorkCard {
                spoken: "Борщ. Плов. Салат.".into(),
                ..Default::default()
            });
        });
        let shown = "Три рецепта ужина: Борщ, плов и салат: плов дольше всех. Подробности в чате.";
        assert_eq!(show(label.clone()).await, shown);
        // A past one, by its name: «покажи вчерашние рецепты».
        assert_eq!(show("рецепты".into()).await, shown);

        // No retelling: its card's spoken words.
        layer.works().update(&work.id, |work| work.result = None);
        assert_eq!(show(label.clone()).await, "Три рецепта ужина: Борщ. Плов. Салат. Подробности в чате.");

        // Nothing kept: the system's own word.
        layer.works().update(&work.id, |work| work.card = None);
        assert_eq!(show(label).await, "Stand-in t3 не умеет показывать свои работы отсюда. Откройте его сами.");
    }

    /// «Открой» on a system's work opens it in the system itself (the hand check of 27.11: «Плитка ждёт на столе»).
    #[tokio::test]
    async fn open_shows_a_systems_work_in_the_system() {
        let (layer, system) = env(StandIn::full("bb"));
        let id = system.begin_outside("Новая страница");
        let target = format!("bb/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let label = format!("{}{}", pack::of(crate::memory::text::Lang::Ru).work.label, work.id);
        let said = layer.act(&admin(), "show", Some(&label)).await.unwrap();
        assert_eq!(said, "Открыла в Stand-in bb.");
        assert_eq!(
            layer.work_notes(&work).opens.as_deref(),
            Some("Stand-in bb"),
            "its card offers «Открыть в Stand-in bb»"
        );
    }

    /// The head of a task opens its session by hand, also after another agent's run in the same task (finding 34 of the
    /// hand checks of 27.12: the button was gone then).
    #[tokio::test]
    async fn the_head_of_a_task_opens_its_session_whatever_ran_after_it() {
        use super::super::task_routes::opens_of;
        let can = Can { start: true, list: true, open: true, anywhere: true, ..Can::default() };
        let (layer, system) = env(StandIn::new("bb", can));
        let id = system.begin_outside("Новая страница");
        let target = format!("bb/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let session = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let begin = super::super::systems::Begin::default();
        let later = layer.begin_anywhere(admin(), "bb", "Сделай футер", begin).unwrap();
        layer.works().update(&later.id, |work| work.task = session.task.clone()).unwrap();
        let runs = layer.works().in_task(&session.task);
        assert_eq!(runs.last().map(|run| run.id.as_str()), Some(later.id.as_str()));
        let opens = opens_of(&layer, &runs).unwrap();
        assert_eq!((opens.work.as_str(), opens.title.as_str()), (session.id.as_str(), "Stand-in bb"));
        assert_eq!(opens_of(&layer, &runs[1..]).unwrap().work, later.id, "no session: the newest run it opens");

        let (layer, system) = env(StandIn::new("t3", Can { list: true, ..Can::default() }));
        let target = format!("t3/{}", system.begin_outside("Новая страница"));
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        assert!(opens_of(&layer, &[work]).is_none(), "a system that opens nothing");
    }
}

/// «Свой агент» by its address (docs/plans/own-agent/first-version.md): a system that takes works with no folder.
#[cfg(test)]
mod own_agent {
    use std::time::Duration;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::TalkLayer;

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn admin() -> Origin {
        let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
        origin.role = Some(Role::Admin);
        origin
    }

    /// «Кто берёт задачи» (docs/plans/agent-first.md, §4 and §6): the built-in box first, the simple agent last, an
    /// agent that does not take tasks out of it. «Агент, …» goes to the first ready one, a name of its own to that
    /// agent. With the box away the simple agent takes the task and hears so, and a part left for a computer waits for
    /// the box and starts once it is back.
    #[tokio::test]
    async fn the_home_agent_is_the_first_ready_one_and_a_part_waits_for_the_computer() {
        use std::sync::atomic::Ordering;
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let systems = Systems::new();
        let agent = |id: &str, build: bool, hub: bool, takes: bool| {
            let can = Can { start: true, list: true, anywhere: true, build, hub, takes, ..Can::default() };
            Arc::new(StandIn::new(id, can))
        };
        let simple = agent("agent-simple", false, true, true);
        let hermes = agent("гермес", false, false, false);
        let boxed = agent("agent-box", true, false, true);
        let any = agent("агент", false, false, false);
        let turbo_linked = agent("agent-x@t1", false, false, false);
        let turbo_box = agent("agent-y@t1", false, false, true);
        for system in
            [simple.clone(), hermes.clone(), boxed.clone(), any.clone(), turbo_linked.clone(), turbo_box.clone()]
        {
            systems.add(system);
        }
        let executor = SystemExecutor::new(&layer, &systems, false);
        let ids = |listed: Vec<ListedAgent>| listed.into_iter().map(|agent| agent.id).collect::<Vec<_>>();
        assert_eq!(
            ids(executor.listed_agents()),
            ["agent-box", "agent-y@t1", "agent-simple"],
            "a Турбо's agent after the hub's box, none without «Брать задачи»"
        );
        assert_eq!(executor.home_agent().agent.map(|agent| agent.id).as_deref(), Some("agent-box"));
        assert_eq!(executor.home_agent_for("гермес", "попроси гермес найти билеты"), "гермес", "named");
        assert_eq!(executor.home_agent_for("агент", "агент, найди билеты"), "agent-box", "the home's");
        assert_eq!(executor.away_note("agent-simple"), None, "the first is there");
        executor.agents_seen();

        // The box away: the Турбо's agent takes it; both away: the simple agent.
        boxed.away.store(true, Ordering::Relaxed);
        assert_eq!(executor.home_agent().agent.map(|agent| agent.id).as_deref(), Some("agent-y@t1"));
        turbo_box.away.store(true, Ordering::Relaxed);
        let home = executor.home_agent();
        assert_eq!(home.agent.map(|agent| agent.id).as_deref(), Some("agent-simple"));
        assert_eq!(ids(home.skipped), ["agent-box", "agent-y@t1"]);
        let note = executor.away_note("agent-simple").unwrap();
        assert!(note.contains("Stand-in agent-box") && note.contains("wait_for_computer"), "{note}");
        layer.start_anywhere(admin(), "agent-simple", "собери отчёт и сборку").unwrap();
        until("the simple agent's task", || simple.tasks().len() == 1).await;
        let filter = course::Filter { kinds: vec![course::kinds::ROUTE.into()], ..course::Filter::default() };
        let routes = course::read(&db, &filter).unwrap();
        assert_eq!(routes.len(), 1, "the agent passed over is written down");
        let route = &routes[0].event;
        assert_eq!(route.system.as_deref(), Some("agent-simple"));
        assert!(route.work.is_some() && route.text.as_deref().is_some_and(|text| text.contains("Stand-in agent-box")));
        assert_eq!(route.data.as_ref().unwrap()["skipped"], serde_json::json!(["agent-box", "agent-y@t1"]));
        assert!(
            simple.tasks()[0].starts_with("собери отчёт и сборку\n\nThe home's first agent"),
            "{:?}",
            simple.tasks()
        );

        let work = executor.wait_for_computer(admin(), "собрать проект", None).unwrap();
        assert_eq!(work.state, WorkState::Queued);
        assert_eq!(layer.waits_for(&work.id).as_deref(), Some("agent-box"));
        layer.run_queue();
        assert!(boxed.tasks().is_empty(), "the queue does not start it while the box is away");
        executor.agents_seen();
        boxed.away.store(false, Ordering::Relaxed);
        executor.agents_seen();
        until("the box's task", || boxed.tasks() == ["собрать проект"]).await;
        executor.agents_seen();
        assert_eq!(boxed.tasks().len(), 1, "started once");
        assert_eq!(layer.waits_for(&work.id), None);

        // Away and back between two looks: no change is seen, and the work queued meanwhile still starts.
        boxed.away.store(true, Ordering::Relaxed);
        let second = executor.wait_for_computer(admin(), "собрать второй", None).unwrap();
        assert_eq!(second.state, WorkState::Queued);
        boxed.away.store(false, Ordering::Relaxed);
        executor.agents_seen();
        until("the second task", || boxed.tasks() == ["собрать проект", "собрать второй"]).await;

        // A part of a task asked in a project's chat belongs to that chat, whoever passed it on.
        let asked = Origin { thread: Some("t-film".into()), who: Some("Анна".into()), ..admin() };
        let (_, whole) = layer.start_anywhere_work(asked, "agent-simple", "обрежь ролик").unwrap();
        let by_agent = admin().by(Some("Simple agent".into()));
        let part = executor.wait_for_computer(by_agent, "вырезать конец", Some(&whole)).unwrap();
        assert_eq!((part.origin.thread.as_deref(), part.origin.who.as_deref()), (Some("t-film"), Some("Анна")));
    }

    /// «Попроси Гермеса сравнить три ноутбука»: the agent is named in another form of its name, with no folder, on a
    /// hub that has no folders at all; a guest gives it nothing; a system that needs a folder is not taken so.
    /// DuoWave's own agent is «Агент» to people, and a task goes «агенту» (the owner, 30.11).
    #[tokio::test]
    async fn a_task_goes_to_an_agent_with_a_name_in_its_own_form_and_to_the_homes_own_with_none() {
        // The agent, the word it is asked by, what the person hears (docs/plans/chat-flow.md, decision 1).
        for (id, to, named, said) in [
            ("гермес", "Гермесу", "Гермесу", "Передала Гермесу: «Найти новости про Linux». Скажу, когда закончит."),
            ("агент", "агенту", "агенту", "Работаю над этим."),
        ] {
            let layer = TalkLayer::new(None, EventBus::new());
            let systems = Systems::new();
            let mut own = StandIn::new(id, Can { start: true, list: true, anywhere: true, ..Can::default() });
            own.to = Some(to.into());
            systems.add(Arc::new(own));
            let _executor = SystemExecutor::new(&layer, &systems, false);
            assert_eq!(layer.start_folder_said(admin(), "найти новости про Linux", None, Some(named)).unwrap(), said);
        }
    }

    #[tokio::test]
    async fn an_agent_of_its_own_takes_a_task_with_no_folder() {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let agent = Arc::new(StandIn::new("гермес", Can { start: true, list: true, anywhere: true, ..Can::default() }));
        systems.add(agent.clone());
        systems.add(Arc::new(StandIn::full("bb")));
        let executor = SystemExecutor::new(&layer, &systems, false);
        assert_eq!(executor.anywhere_in("попроси Гермеса сравнить три ноутбука").as_deref(), Some("гермес"));
        assert_eq!(executor.anywhere_in("дай бэбэ задачу"), None);
        assert_eq!(executor.anywhere_in("bb поправь опечатку"), None, "bb needs a folder");

        let said = layer.start_folder_said(admin(), "сравнить три ноутбука", None, Some("Гермеса")).unwrap();
        assert_eq!(said, "Передала Stand-in гермес: «Сравнить три ноутбука». Скажу, когда закончит.");
        let work = || layer.works().all(None, None).into_iter().find(|work| work.system.as_deref() == Some("гермес"));
        until("the agent's work", || {
            work().is_some_and(|work| work.target.as_deref().is_some_and(|t| !t.contains('~')))
        })
        .await;
        // Named at the head of the task, the name leaves it.
        let said = layer.start_folder_said(admin(), "Гермес: найди билеты", None, None).unwrap();
        assert!(said.contains("«Найди билеты»"), "{said}");

        let mut guest = Origin::computer(Activator::Text);
        guest.role = Some(Role::Guest);
        let refused = layer.start_folder_said(guest, "сравни цены", None, Some("гермес")).unwrap_err();
        assert_eq!(
            refused.for_person(pack::of(crate::memory::text::Lang::Ru)),
            "Поручить агенту может только владелец дома."
        );
        assert_eq!(executor.anywhere().len(), 1);
    }

    /// A tap on an agent's card (docs/plans/own-agent/result-cards.md, «Taps and replies»): while the work goes its
    /// words wait for the end of the agent's turn; the end says the card's own words; after the end a reply begins the
    /// next work with the earlier talk, and the card keeps the words it was answered with. Only the home's admin
    /// replies, and a work with no card takes no reply.
    #[tokio::test]
    async fn a_reply_from_an_agents_card_goes_on_with_the_agent() {
        use crate::talk::system::SystemState;
        use crate::talk::works::WorkCard;
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let can = Can { start: true, list: true, anywhere: true, tell_after: true, result: true, ..Can::default() };
        let agent = Arc::new(StandIn::new("гермес", can));
        systems.add(agent.clone());
        let _executor = SystemExecutor::new(&layer, &systems, false);
        layer.start_anywhere(admin(), "гермес", "найти фильмы на вечер").unwrap();
        let of_agent =
            || layer.works().all(None, None).into_iter().find(|work| work.system.as_deref() == Some("гермес"));
        until("the agent's work", || {
            of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
        })
        .await;
        let first = of_agent().unwrap();
        let inside = first.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        assert!(layer.reply_card(admin(), &first.id, "x", "x").is_err(), "no card, no reply");
        let card = WorkCard {
            parts: serde_json::json!({ "say": "Нашёл три фильма.", "items": [{ "title": "Тихий берег" }] }),
            spoken: "Найти фильмы на вечер. Тихий берег".into(),
            words: "Тихий берег".into(),
            ..WorkCard::default()
        };
        let shown = layer.show_card(&first.id, card).expect("the work is there");
        let made: Vec<(&str, &str)> = shown.made.iter().map(|made| (made.kind.as_str(), made.id.as_str())).collect();
        assert_eq!(made, [("card", first.id.as_str())], "the card is a thing the work made");

        let said = "Нажата кнопка «Сеансы» у «Тихий берег».";
        let (words, next) = layer.reply_card(admin(), &first.id, said, "Сеансы · «Тихий берег»").unwrap();
        assert!(next.is_none(), "while it goes the words wait: {words}");
        until("the words reach the agent", || agent.told(&inside) == [said]).await;
        let mut guest = Origin::computer(Activator::Text);
        guest.role = Some(Role::Guest);
        assert!(layer.reply_card(guest.clone(), &first.id, said, "Сеансы").is_err(), "a guest gives the agent nothing");

        agent.end(&inside, SystemState::Ready, "Вот что нашёл: три фильма, подробности ниже.");
        until("it ends and is told", || layer.works().get(&first.id).is_some_and(|work| work.state == WorkState::Done))
            .await;
        let ended = layer.works().get(&first.id).unwrap();
        let summary = ended.result.as_ref().and_then(|result| result.summary.clone());
        // The card was replied at before the end: the agent's words after the reply are the end (the hand check of
        // 11.12, work 408), never the card's of before it.
        assert_eq!(summary.as_deref(), Some("Вот что нашёл: три фильма, подробности ниже."), "the agent's last words");

        // Words that only repeat the task are no new task (the hand check of 09.12, findings 11, 16): the ended work
        // keeps them, and its result answers.
        let before = layer.works().all(None, None).len();
        let again = "Найти фильмы на вечер";
        let (words, none) = layer.reply_window(admin(), &first.id, again, again).unwrap();
        assert!(none.is_none(), "no new work: {words}");
        assert_eq!(words, "Найти фильмы на вечер: готово. Вот что нашёл: три фильма, подробности ниже.");
        assert_eq!(layer.works().all(None, None).len(), before);
        assert_eq!(layer.works().get(&first.id).unwrap().notes.last().map(|note| note.text.as_str()), Some(again));

        let (words, next) = layer.reply_card(admin(), &first.id, said, "Сеансы · «Тихий берег»").unwrap();
        let next = next.expect("after the end a reply begins the next work");
        // Its own words make its title, never the ended work's (finding 19); it names the work it follows.
        assert_eq!((next.title.as_str(), next.brief.as_str()), ("Сеансы · «Тихий берег»", said), "{words}");
        assert_eq!(
            (next.from_work.as_deref(), next.said.as_deref()),
            (Some(first.id.as_str()), Some("Сеансы · «Тихий берег»"))
        );
        assert!(words.contains(&format!("«{}»", first.title)), "the words name the work it adds to: {words}");
        let replied = layer.works().get(&first.id).and_then(|work| work.card).and_then(|card| card.replied);
        assert_eq!(replied.as_deref(), Some("Сеансы · «Тихий берег»"));

        // A window's message at the next work: its words reach the agent, and its card does not fold.
        let target_of = || layer.works().get(&next.id).and_then(|work| work.target);
        until("the next work begins in the agent", || target_of().is_some_and(|target| !target.contains('~'))).await;
        let next_inside = target_of().and_then(|target| target.split_once('/').map(|(_, id)| id.to_string())).unwrap();
        let window = WorkCard { view: Some("v1".into()), words: "Exa".into(), ..WorkCard::default() };
        layer.show_card(&next.id, window).expect("the next work is there");
        let from_window = "из окошка «Exa»: возьми второй";
        assert!(layer.reply_window(guest, &next.id, from_window, from_window).is_err(), "a guest gives nothing");
        layer.reply_window(admin(), &next.id, from_window, from_window).unwrap();
        until("the window's words reach the agent", || agent.told(&next_inside).iter().any(|told| told == from_window))
            .await;
        let card = layer.works().get(&next.id).and_then(|work| work.card).unwrap();
        assert_eq!(card.replied, None, "the window stays open");
    }

    /// An agent's card is its work's end only while it is the work's latest word (the hand check of 11.12, work 408):
    /// the agent showed three dinners, each with «Взять этот», asked which, got the person's words and ended with its
    /// own words on the choice — the end said the card's «Вот три варианта ужина», the card still offering all three.
    /// The answer to the work's own question answers the card that asks: it folds into the person's words; the end
    /// says the agent's last words. A card left unanswered still says its own words at the end.
    #[tokio::test]
    async fn an_answer_after_an_agents_card_is_the_cards_and_the_end_is_the_agents_last_words() {
        use crate::talk::system::{Expects, SystemState};
        use crate::talk::works::WorkCard;
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let can = Can {
            start: true,
            list: true,
            anywhere: true,
            tell_after: true,
            result: true,
            questions: true,
            ..Can::default()
        };
        let agent = Arc::new(StandIn::new("гермес", can));
        systems.add(agent.clone());
        let _executor = SystemExecutor::new(&layer, &systems, false);
        let button =
            |item: usize| serde_json::json!({ "text": "Взять этот", "tap": "reply", "with": { "item": item } });
        let dinners = || WorkCard {
            parts: serde_json::json!({
                "say": "Вот три варианта ужина.",
                "items": [
                    { "title": "Паста", "button": button(0) },
                    { "title": "Куриная грудка", "button": button(1) },
                    { "title": "Карри", "button": button(2) },
                ],
            }),
            ..WorkCard::default()
        };
        for answer in [true, false] {
            let task = if answer {
                "три варианта ужина и спроси"
            } else {
                "три варианта ужина"
            };
            layer.start_anywhere(admin(), "гермес", task).unwrap();
            let of_agent = || layer.works().all(None, None).into_iter().find(|work| work.brief.contains(task));
            until("the agent's work", || {
                of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
            })
            .await;
            let work = of_agent().unwrap();
            let inside = work.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
            layer.show_card(&work.id, dinners()).expect("the work is there");
            let card = || layer.works().get(&work.id).and_then(|work| work.card).unwrap();
            if answer {
                let options = vec!["Паста".into(), "Куриная грудка".into(), "Карри".into()];
                let asked = agent.ask_own(&inside, "Какой вариант ужина взять?", Expects::Choice { options });
                let asks = || layer.works().get(&work.id).and_then(|work| work.question);
                until("the question", || asks().is_some()).await;
                let waiting = layer.works().get(&work.id).unwrap();
                let said = layer.words_answer(&admin(), &waiting, "Давай куриную грудку на гриле");
                assert_eq!(said.as_deref(), Some("Передал ответ."));
                let reply = (asked, Reply::Free("Давай куриную грудку на гриле".into()));
                until("the answer reaches the agent", || agent.replies().contains(&reply)).await;
                assert_eq!(card().replied.as_deref(), Some("Давай куриную грудку на гриле"), "the card folds");
                assert!(card().answered && !card().current());
            }
            agent.end(&inside, SystemState::Ready, "Вы выбрали куриную грудку: полчаса, и ужин готов.");
            until("it ends", || layer.works().get(&work.id).is_some_and(|work| work.state == WorkState::Done)).await;
            let ended = layer.works().get(&work.id).unwrap();
            let summary = ended.result.as_ref().and_then(|result| result.summary.clone());
            let end = if answer {
                "Вы выбрали куриную грудку: полчаса, и ужин готов."
            } else {
                "Вот три варианта ужина."
            };
            assert_eq!(summary.as_deref(), Some(end), "answered: {answer}");
            if !answer {
                assert!(card().current() && card().replied.is_none(), "an unanswered card stays as it was");
            }
        }

        // A card that asks nothing (no button sending words) is not folded by an answer, yet it is of an earlier moment.
        let mut plain = WorkCard {
            parts: serde_json::json!({ "say": "Нашёл.", "items": [{ "title": "А" }] }),
            ..WorkCard::default()
        };
        assert!(!plain.asks() && dinners().asks());
        let mut work = layer.works().all(None, None).into_iter().next().unwrap();
        let mut question = crate::talk::works::Question::new("Сохранить?".into(), u64::MAX, Kind::Question);
        question.expects = Some(Expects::Free);
        work.question = Some(question.clone());
        work.card = Some(plain.clone());
        work.answered(Some(&Reply::Free("да, в заметки".into())));
        plain.answered = true;
        assert_eq!((work.question.as_ref(), work.card.as_ref()), (None, Some(&plain)));
        // A question of rights answered is no answer to a card.
        question.kind = Some(Kind::Permission);
        work.question = Some(question);
        work.card = Some(dinners());
        work.answered(Some(&Reply::Yes));
        assert_eq!(work.card, Some(dinners()));
    }

    /// An agent's work of recipes with a plan of three that ended as `end` says: the layer, its executor (kept for the
    /// test's length) and the work.
    async fn recipes_with_a_plan(end: crate::talk::system::SystemState) -> (Arc<TalkLayer>, Arc<SystemExecutor>, Work) {
        use crate::talk::plans::{EntryState, PlanEntry, PlanFrom};
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let can = Can { start: true, list: true, anywhere: true, tell_after: true, result: true, ..Can::default() };
        let agent = Arc::new(StandIn::new("гермес", can));
        systems.add(agent.clone());
        let executor = SystemExecutor::new(&layer, &systems, false);
        layer.start_anywhere(admin(), "гермес", "найди три рецепта ужина").unwrap();
        let of_agent = || layer.works().all(None, None).into_iter().find(|work| work.system.is_some());
        until("the agent's work", || {
            of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
        })
        .await;
        let first = of_agent().unwrap();
        let inside = first.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        let entries =
            ["Найти рецепты", "Сверить время", "Собрать карточку"].map(|text| PlanEntry::new(text, EntryState::Done));
        layer.plan_set(&first.id, entries.to_vec(), None, PlanFrom::Tool).expect("the plan");
        agent.end(&inside, end, "Три рецепта: паста, курица с рисом, суп.");
        // A ready agent's work is done once it is told.
        let ended = |work: Work| !work.going() && work.state != WorkState::Ready;
        until("it ended", || layer.works().get(&first.id).is_some_and(ended)).await;
        let first = layer.works().get(&first.id).unwrap();
        (layer, executor, first)
    }

    /// The hand check of 11.12, N35: work 377, handed to another agent, ended stopped — and five seconds later its
    /// first agent's plan came, «done 2 of 3», as if it worked on. A work whose record ended takes no news of going on
    /// — a plan, a step, a question, a limit, a state of working —, however it ended; a work going takes them all.
    #[tokio::test]
    async fn an_ended_work_takes_no_late_plan_step_or_question() {
        use crate::talk::plans::{EntryState, PlanEntry};
        let (layer, executor, first) = recipes_with_a_plan(crate::talk::system::SystemState::Stopped).await;
        assert_eq!(first.state, WorkState::Stopped);
        let inside_of =
            |work: &Work| work.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        let late = |work: String| {
            let entries = vec![
                PlanEntry::new("Найти рецепты", EntryState::Done),
                PlanEntry::new("Показать карточку", EntryState::Working),
            ];
            let question = Question {
                id: "q-late".into(),
                text: "Показать карточку?".into(),
                expects: Expects::YesNo,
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
            [
                SystemEvent::Plan { work: work.clone(), entries, sub: None, own: false },
                SystemEvent::Step { work: work.clone(), line: "Пишу карточку".into() },
                SystemEvent::Limit { work: work.clone(), until: None, account: None },
                SystemEvent::State {
                    work: work.clone(), state: SystemState::Working, line: Some("Работаю".into())
                },
                SystemEvent::Asks { work, question },
            ]
        };
        for event in late(inside_of(&first)) {
            executor.heard("гермес", event);
        }
        let after = layer.works().get(&first.id).unwrap();
        assert_eq!(after.state, WorkState::Stopped);
        assert_eq!(after.plan, first.plan, "the plan as it ended");
        assert!(after.question.is_none(), "no question of an ended work");
        assert_ne!(executor.details(&after).as_deref(), Some("Пишу карточку"));

        // A work going takes the same news.
        layer.start_anywhere(admin(), "гермес", "найди два рецепта завтрака").unwrap();
        let going = || {
            layer.works().all(None, None).into_iter().find(|work| {
                work.id != first.id
                    && work.going()
                    && work.target.as_deref().is_some_and(|target| !target.contains('~'))
            })
        };
        until("the second work", || going().is_some()).await;
        let second = going().unwrap();
        for event in late(inside_of(&second)) {
            executor.heard("гермес", event);
        }
        let second = layer.works().get(&second.id).unwrap();
        assert_eq!(second.plan.map(|plan| (plan.done, plan.total)), Some((1, 2)));
        assert!(second.question.is_some());
    }

    /// The hand check of 11.12, finding 11: a shopping list built from the recipes' result took their plan, and its
    /// agent was told to go on from the recipes' first entry not done. A follow-up — words after the end, or the face's
    /// `work_start` with `continues` — names the work before and begins with no plan: its own agent sends one.
    #[tokio::test]
    async fn a_follow_up_in_new_words_begins_with_no_plan() {
        let (layer, _executor, first) = recipes_with_a_plan(crate::talk::system::SystemState::Ready).await;
        assert_eq!(first.state, WorkState::Done);
        let label = format!("р{}", first.id);
        layer.add(admin(), "составь список покупок по этим рецептам", Some(&label), false).await.unwrap();
        let next = layer.works().all(None, None).into_iter().find(|work| work.id != first.id).expect("a follow-up");
        assert_eq!(next.from_work.as_deref(), Some(first.id.as_str()), "it names the work before");
        assert_eq!(next.plan, None, "its plan is its own agent's: {:?}", next.plan);

        let asked = super::super::works::Asked { continues: Some(first.id.clone()), ..Default::default() };
        let task = "напиши письмо со списком покупок";
        let begun = layer.begin_anywhere(admin(), "гермес", task, Begin { asked, ..Begin::default() }).unwrap();
        assert_eq!((begun.from_work.as_deref(), begun.plan.as_ref()), (Some(first.id.as_str()), None));
    }

    /// The same matter going on keeps its plan: a hand-over to the work's own agent (a resume) carries it, given as
    /// carried, for the agent to go on from the first entry not done.
    #[tokio::test]
    async fn a_hand_over_carries_the_plan() {
        use crate::talk::plans::PlanFrom;
        let (layer, _executor, first) = recipes_with_a_plan(crate::talk::system::SystemState::Ready).await;
        layer.hand(admin(), &first.id, None, false).await.unwrap();
        let next = layer.works().all(None, None).into_iter().find(|work| work.id != first.id).expect("it goes on");
        assert_eq!(next.from_work.as_deref(), Some(first.id.as_str()));
        let plan = next.plan.expect("the plan goes on with the matter");
        assert_eq!((plan.from, plan.done, plan.total), (PlanFrom::Carried, 3, 3));
        let words: Vec<&str> = plan.entries.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(words, ["Найти рецепты", "Сверить время", "Собрать карточку"]);
    }

    /// The hand check of 09.12, #8 (finding 16 of 11.12): the same task typed again after a stop got «…: готово.
    /// Остановлено.». A line about a work comes from its state: only a work that ended done answers its own task again
    /// from its result; a stopped one begins a follow-up — a new work that names it — and nothing says «готово».
    #[tokio::test]
    async fn the_task_repeated_after_a_stop_begins_a_new_work_and_says_no_ready() {
        let (layer, _executor, first) = recipes_with_a_plan(crate::talk::system::SystemState::Stopped).await;
        assert_eq!(first.state, WorkState::Stopped);
        let label = format!("р{}", first.id);
        let said = layer.add(admin(), "найди три рецепта ужина", Some(&label), false).await.unwrap();
        assert!(!said.contains("готово"), "{said}");
        let next = layer.works().all(None, None).into_iter().find(|work| work.id != first.id).expect("a new work");
        assert_eq!(next.from_work.as_deref(), Some(first.id.as_str()), "it names the stopped one");
        assert!(layer.works().get(&first.id).unwrap().notes.is_empty(), "no note on the stopped work");

        // Ended done, the same words are answered from its result, with no new work.
        let (layer, _executor, done) = recipes_with_a_plan(crate::talk::system::SystemState::Ready).await;
        let label = format!("р{}", done.id);
        let said = layer.add(admin(), "найди три рецепта ужина", Some(&label), false).await.unwrap();
        assert!(said.contains("готово") && said.contains("паста"), "{said}");
        assert_eq!(layer.works().all(None, None).len(), 1, "no new work");
    }

    /// A phrase with the agent's name is read first: «как там Гермес» is about its work.
    #[tokio::test]
    async fn a_phrase_with_the_agents_name_is_read_first() {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        systems.add(Arc::new(StandIn::new("гермес", Can { start: true, anywhere: true, ..Can::default() })));
        SystemExecutor::new(&layer, &systems, false);
        let device = crate::talk::origin::COMPUTER;
        assert!(layer.wants_reading(device, "попроси Гермеса сравнить три ноутбука"));
        assert!(!layer.wants_reading(device, "какая сегодня погода"));
    }
}

/// The voice at a speaker and an agent (docs/plans/improvements.md, item 1): the admin's «Поручать агенту» says what
/// the household's voice may give an agent — nothing, tasks with no folder (the default), or what the admin may. An
/// agent's dangerous permission is never given by voice.
#[cfg(test)]
mod speaker_voice {
    use std::time::Duration;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::Role;
    use crate::settings::definitions::{AgentByVoice, Household, HOUSEHOLD};
    use crate::settings::SettingsService;
    use crate::talk::ready::Answer;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::TalkLayer;

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A layer with the gateway's settings, the admin's choice for the household's voice in them; none — never set.
    fn layer_with(agent: Option<AgentByVoice>) -> Arc<TalkLayer> {
        let layer = TalkLayer::new(None, EventBus::new());
        let settings = Arc::new(SettingsService::new(Arc::new(crate::storage::Db::memory()), EventBus::new()));
        if let Some(agent) = agent {
            let household = Household { role: Role::Member, restrictions: Default::default(), agent };
            settings.set(&HOUSEHOLD, &household, None).unwrap();
        }
        layer.keep_words_in(settings);
        layer
    }

    /// The household's voice at a speaker, as the station's session makes it.
    fn speaker() -> Origin {
        Origin::station("kitchen", true).of(&household_principal(Role::Member, None))
    }

    fn admin() -> Origin {
        let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
        origin.role = Some(Role::Admin);
        origin
    }

    fn with_agent(layer: &Arc<TalkLayer>) -> (Arc<StandIn>, Arc<SystemExecutor>) {
        let systems = Systems::new();
        let can = Can { start: true, list: true, anywhere: true, tell_after: true, result: true, ..Can::default() };
        let agent = Arc::new(StandIn::new("гермес", can));
        systems.add(agent.clone());
        (agent, SystemExecutor::new(layer, &systems, false))
    }

    fn give(layer: &TalkLayer, origin: Origin) -> String {
        layer
            .start_folder_said(origin, "дай ссылки на платы с Лазады", None, Some("гермес"))
            .unwrap_or_else(|refusal| refusal.for_person(pack::of(crate::memory::text::Lang::Ru)))
    }

    #[test]
    fn the_household_is_marked_and_a_person_is_not() {
        assert!(speaker().household);
        assert!(!speaker().admin());
        let member = crate::core::identity::principal::user_principal("p-1", "Аня", Role::Member, None);
        assert!(!Origin::computer(Activator::Text).of(&member).household);
    }

    /// «Нельзя»: as before, the voice at a speaker gives an agent nothing; «Безопасное» (the default, set or never
    /// set) and «Любые»: a task with no folder goes. A member signed in at the panel is not the
    /// household's voice: only the admin's, as before.
    #[tokio::test]
    async fn a_task_with_no_folder_goes_as_the_admin_set_it() {
        let layer = layer_with(Some(AgentByVoice::No));
        let _agent = with_agent(&layer);
        assert_eq!(
            give(&layer, speaker()),
            "Агенту голосом поручать нельзя. Разрешить можно в пульте, в разделе «Люди и доступ»."
        );
        assert!(layer.works().all(None, None).is_empty(), "nothing began");

        for agent in [None, Some(AgentByVoice::Safe), Some(AgentByVoice::All)] {
            let layer = layer_with(agent);
            let _agent = with_agent(&layer);
            assert_eq!(
                give(&layer, speaker()),
                "Передала Stand-in гермес: «Дай ссылки на платы с Лазады». Скажу, когда закончит.",
                "{agent:?}"
            );
        }

        let layer = layer_with(Some(AgentByVoice::All));
        let _agent = with_agent(&layer);
        let mut member = Origin::computer(Activator::Text);
        member.role = Some(Role::Member);
        assert_eq!(give(&layer, member), "Поручить агенту может только владелец дома.");
    }

    /// No settings to read: the voice at a speaker gives nothing, a failing store must not widen anyone's rights.
    #[tokio::test]
    async fn no_settings_give_nothing() {
        let layer = TalkLayer::new(None, EventBus::new());
        let _agent = with_agent(&layer);
        assert_eq!(
            give(&layer, speaker()),
            "Агенту голосом поручать нельзя. Разрешить можно в пульте, в разделе «Люди и доступ»."
        );
    }

    /// Words to the agent's task from its card follow the same setting: «Безопасное» takes them, «Нельзя» does not.
    #[tokio::test]
    async fn a_reply_at_an_agents_card_follows_the_setting() {
        use crate::talk::works::WorkCard;
        for (agent, goes) in [(AgentByVoice::Safe, true), (AgentByVoice::No, false)] {
            let layer = layer_with(Some(agent));
            let (stand_in, _executor) = with_agent(&layer);
            layer.start_anywhere(admin(), "гермес", "найти фильмы на вечер").unwrap();
            let of_agent = || layer.works().all(None, None).into_iter().next();
            until("the agent's work", || {
                of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
            })
            .await;
            let work = of_agent().unwrap();
            let inside = work.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
            let card = WorkCard { words: "Тихий берег".into(), ..WorkCard::default() };
            layer.show_card(&work.id, card).expect("the work is there");
            let said = "возьми второй";
            let replied = layer.reply_card(speaker(), &work.id, said, said);
            assert_eq!(replied.is_ok(), goes, "{agent:?}");
            if goes {
                until("the words reach the agent", || stand_in.told(&inside) == [said]).await;
            }
        }
    }

    /// An agent's own question about its task — a choice, not a question of rights — is answered by the voice at a
    /// speaker as far as the admin's «Поручать агенту» lets that voice reach the work, the way a task by voice does
    /// (the hand check of 11.12, R1: «Составь ещё три варианта и спроси меня» to «Какой вариант ужина взять?» got
    /// «Голосом такое агенту не разрешить»). A dangerous permission stays a tap's; a person who is neither the admin
    /// nor the household answers nothing.
    #[tokio::test]
    async fn the_voice_at_a_speaker_answers_an_agents_own_question_as_far_as_a_task_by_voice_goes() {
        use crate::talk::system::Expects;
        let options = || Expects::Choice {
            options: vec!["Паста".into(), "Куриная грудка".into(), "Карри".into()]
        };
        let cases = [
            (None, false, Some("Составь ещё три варианта")),
            (Some(AgentByVoice::Safe), false, Some("Составь ещё три варианта")),
            (Some(AgentByVoice::All), false, Some("Составь ещё три варианта")),
            (Some(AgentByVoice::No), false, None),
            (Some(AgentByVoice::Safe), true, None),
            (Some(AgentByVoice::All), true, Some("Составь ещё три варианта")),
        ];
        for (agent, in_folder, reaches) in cases {
            let layer = layer_with(agent);
            let systems = Systems::new();
            let system = Arc::new(StandIn::full("claude-code"));
            systems.add(system.clone());
            let executor = SystemExecutor::new(&layer, &systems, false);
            let id = system.begin_outside("Ужин на пятницу");
            let target = format!("claude-code/{id}");
            until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
            let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
            if in_folder {
                executor.stage(&work.id, "/home/dinner");
            }
            let asks = || layer.works().get(&work.id).and_then(|work| work.question);
            let asked = system.ask_own(&id, "Какой вариант ужина взять?", options());
            until("the question", || asks().is_some()).await;
            let work = layer.works().get(&work.id).unwrap();
            let said = layer.words_answer(&speaker(), &work, "Составь ещё три варианта");
            let case = format!("{agent:?}, in a folder: {in_folder}");
            match reaches {
                Some(words) => {
                    assert_eq!(said.as_deref(), Some("Передал ответ."), "{case}");
                    let reply = (asked.clone(), Reply::Free(words.into()));
                    until("the reply", || system.replies().contains(&reply)).await;
                    assert!(asks().is_none(), "{case}: answered");
                }
                None => {
                    let refused = match (agent, in_folder) {
                        (Some(AgentByVoice::No), _) => {
                            "Агенту голосом поручать нельзя. Разрешить можно в пульте, в разделе «Люди и доступ»."
                        }
                        _ => "Голосом агенту можно дать только задачу без папки. Работу в папке разрешают в пульте.",
                    };
                    assert_eq!(said.as_deref(), Some(refused), "{case}");
                    assert!(system.replies().is_empty(), "{case}: nothing reached the agent");
                    assert!(asks().is_some(), "{case}: the question still waits");
                }
            }
            // A plain yes-or-no question of its own, said «да» to aloud, goes the same way.
            if reaches.is_some() {
                let plain = system.ask_own(&id, "Добавить десерт?", Expects::YesNo);
                until("the plain question", || asks().is_some()).await;
                let said = layer.answer(speaker(), &work.id, Kind::Question, false, Answer::Yes).await;
                assert_eq!(said, "Передал ответ.", "{case}");
                until("the yes", || system.replies().contains(&(plain.clone(), Reply::Yes))).await;
            }
        }

        // At «Безопасное» a dangerous permission of a task with no folder is still not the voice's; nor is a member
        // signed in at the panel the household's voice: only the admin answers for them.
        let layer = layer_with(Some(AgentByVoice::Safe));
        let systems = Systems::new();
        let system = Arc::new(StandIn::full("claude-code"));
        systems.add(system.clone());
        SystemExecutor::new(&layer, &systems, false);
        let id = system.begin_outside("Ужин на пятницу");
        let target = format!("claude-code/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let asks = || layer.works().get(&work.id).and_then(|work| work.question);
        system.ask(&id, "Bash: git push origin HEAD", true);
        until("the dangerous question", || asks().is_some()).await;
        let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Ответьте на экране.");
        assert!(system.replies().is_empty(), "never by voice");
        layer.answer(admin(), &work.id, Kind::Permission, false, Answer::No).await;
        until("the refusal", || system.replies().len() == 1).await;

        system.ask_own(&id, "Какой вариант ужина взять?", options());
        until("the own question", || asks().is_some()).await;
        let work = layer.works().get(&work.id).unwrap();
        let mut member = Origin::computer(Activator::Text);
        member.role = Some(Role::Member);
        let said = layer.words_answer(&member, &work, "Паста");
        assert_eq!(said.as_deref(), Some("Разрешать может только владелец дома."));
        assert_eq!(system.replies().len(), 1, "the member's words reached nothing");
        assert!(asks().is_some(), "the question still waits");
    }

    /// An agent's question of rights: a voice at a speaker allows what is not dangerous only at «Любые»,
    /// and a dangerous one never in a home as it comes. Its «нет» is taken from anybody (fault 8 of
    /// docs/plans/dangerous-yes.md): what it stops harms nobody.
    #[tokio::test]
    async fn the_voice_at_a_speaker_allows_as_the_settings_say_and_refuses_always() {
        for agent in [AgentByVoice::No, AgentByVoice::Safe, AgentByVoice::All] {
            let layer = layer_with(Some(agent));
            let systems = Systems::new();
            let system = Arc::new(StandIn::full("claude-code"));
            systems.add(system.clone());
            SystemExecutor::new(&layer, &systems, false);
            let id = system.begin_outside("Тесты сайта");
            let target = format!("claude-code/{id}");
            until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
            let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
            let asks = || layer.works().get(&work.id).and_then(|work| work.question);

            let dangerous = system.ask(&id, "Bash: git push origin HEAD", true);
            until("the dangerous question", || asks().is_some()).await;
            let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::Yes).await;
            assert_eq!(said, "Ответьте на экране.", "{agent:?}");
            assert!(!system.replies().iter().any(|(asked, _)| *asked == dangerous), "{agent:?}: never by voice");
            let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::No).await;
            assert_eq!(said, "Не разрешаю.", "{agent:?}: a no counts from everywhere");
            until("the refusal", || system.replies().contains(&(dangerous.clone(), Reply::No))).await;

            let plain = system.ask(&id, "Bash: npm test", false);
            until("the plain question", || asks().is_some()).await;
            let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::Yes).await;
            if agent == AgentByVoice::All {
                assert_eq!(said, "Разрешаю.");
                until("the reply", || system.replies().contains(&(plain.clone(), Reply::Yes))).await;
            } else {
                let refused = "Голосом такое агенту не разрешить. Это делают кнопкой в пульте.";
                assert_eq!(said, refused, "{agent:?}");
                assert!(!system.replies().iter().any(|(asked, _)| *asked == plain), "{agent:?}");
            }
        }
    }

    /// A run that ends asking the person waits for them, and their answer goes on in the same work as a new turn of
    /// its talk, never a new work beside it (layer 1 of docs/plans/continuous-talk-b9-fixes.md; work 617 ended
    /// «Готово. Жду город вылета…»). Its line is the agent's own words, with no «Готово».
    #[tokio::test]
    async fn a_run_that_ends_asking_waits_and_the_answer_goes_on_in_the_same_work() {
        use crate::talk::system::SystemState;
        let layer = layer_with(Some(AgentByVoice::All));
        let (stand_in, _executor) = with_agent(&layer);
        layer.start_anywhere(admin(), "гермес", "найди отель у моря").unwrap();
        let of_agent = || layer.works().all(None, None).into_iter().next();
        until("the agent's work", || {
            of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
        })
        .await;
        let work = of_agent().unwrap();
        let inside = work.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        stand_in.end(&inside, SystemState::Ready, "Нашла три отеля у моря. Какой забронировать?");
        until("it waits", || layer.works().get(&work.id).is_some_and(|work| work.question.is_some())).await;
        let waiting = layer.works().get(&work.id).unwrap();
        assert_eq!(waiting.state, WorkState::Ready, "it waits, it is not done");
        let question = waiting.question.clone().unwrap();
        assert_eq!(question.kind, Some(crate::talk::asked::Kind::Question));
        assert_eq!(question.text, "Какой забронировать?");
        assert_eq!(waiting.result.as_ref().unwrap().line, "Нашла три отеля у моря. Какой забронировать?");
        assert!(layer.waiting().iter().any(|work| work.id == waiting.id), "it waits for the person");

        let said = layer.words_answer(&admin(), &waiting, "Второй, с бассейном");
        assert_eq!(said.as_deref(), Some("Передал ответ."));
        let going = layer.works().get(&work.id).unwrap();
        assert_eq!(going.state, WorkState::Working, "the same work goes on");
        assert!(going.question.is_none(), "answered");
        assert_eq!(layer.works().all(None, None).len(), 1, "no new work beside it");
        until("its new turn", || stand_in.starts().len() == 2).await;
        let next = stand_in.starts().pop().unwrap();
        assert_eq!(next.after.as_deref(), Some(inside.as_str()), "after its first turn, in its talk");
        assert!(next.task.contains("Второй, с бассейном"), "{}", next.task);
        assert_eq!(next.work.as_deref(), Some(work.id.as_str()));
    }

    /// A run that ends with a plain result is done, as before: no sign of a question, nothing waits.
    #[tokio::test]
    async fn a_run_that_ends_with_a_result_is_done() {
        use crate::talk::system::SystemState;
        let layer = layer_with(Some(AgentByVoice::All));
        let (stand_in, _executor) = with_agent(&layer);
        layer.start_anywhere(admin(), "гермес", "найди отель у моря").unwrap();
        let of_agent = || layer.works().all(None, None).into_iter().next();
        until("the agent's work", || {
            of_agent().is_some_and(|work| work.target.as_deref().is_some_and(|target| !target.contains('~')))
        })
        .await;
        let work = of_agent().unwrap();
        let inside = work.target.as_deref().and_then(|target| target.split_once('/')).unwrap().1.to_string();
        stand_in.end(&inside, SystemState::Ready, "Нашла три отеля у моря, лучший — «Тихий берег».");
        until("it ends", || layer.works().get(&work.id).is_some_and(|work| work.state == WorkState::Done)).await;
        assert!(!layer.waiting().iter().any(|waiting| waiting.id == work.id));
    }
}

/// Where words to a work go, by what the work takes (the re-check of 11.12): a session its system only watches takes
/// none, so a phrase about it goes where it would without it (N44); words to a work that waits on its own question are
/// that question's answer, as its button's (N49).
#[cfg(test)]
mod words_taken {
    use std::time::Duration;

    use super::*;
    use crate::core::danger::Place;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::course::{self, kinds, Filter};
    use crate::talk::rules::Heard;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::work_tools::Refusal;
    use crate::talk::TalkLayer;

    async fn until(what: &str, check: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(std::time::Instant::now() < end, "timed out waiting: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn env(system: StandIn) -> (Arc<TalkLayer>, Arc<StandIn>, Arc<crate::storage::Db>) {
        let db = Arc::new(crate::storage::Db::memory());
        let (layer, system) = start(&db, system);
        (layer, system, db)
    }

    /// A start of the hub on a base.
    fn start(db: &Arc<crate::storage::Db>, system: StandIn) -> (Arc<TalkLayer>, Arc<StandIn>) {
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let systems = Systems::new();
        let system = Arc::new(system);
        systems.add(system.clone());
        SystemExecutor::new(&layer, &systems, false);
        (layer, system)
    }

    fn admin() -> Origin {
        let mut origin = Origin::computer(Activator::Text).from_place(crate::core::danger::Place::Window);
        origin.role = Some(Role::Admin);
        origin
    }

    /// The page of a task told «Ответ получен» of a question kept past its wait: the course had no yes nor no of it.
    #[tokio::test]
    async fn an_answer_to_a_kept_question_is_in_the_course_once_with_what_it_was() {
        let can = Can { anywhere: true, hold: crate::talk::system::Hold::Cut, ..StandIn::full("bb").can };
        let (layer, system, db) = env(StandIn::new("bb", can));
        let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", Default::default()).unwrap().id;
        let run = || {
            let target = layer.works().get(&id)?.target?;
            target.strip_prefix("bb/").filter(|run| !run.starts_with('~')).map(str::to_string)
        };
        until("its run", || run().is_some()).await;
        let first = run().unwrap();
        system.ask_step(&first, "npm run deploy", std::time::Duration::from_secs(280));
        until("the question", || layer.works().get(&id).unwrap().question.is_some()).await;
        assert!(layer.hold_unanswered("bb", &first));
        layer.answer_work(admin(), &id, crate::talk::ready::Answer::No).await;
        course::flush(&db);
        let filter = Filter { work: Some(id), kinds: vec![kinds::WORK_ANSWER.into()], ..Filter::default() };
        let answers = course::read(&db, &filter).unwrap();
        assert_eq!(answers.iter().map(|stored| stored.event.field("reply")).collect::<Vec<_>>(), [Some("no")]);
    }

    /// The hand check of 23.12: the hub was started again while a task waited for a yes, and the task ended «не
    /// получилось» over a lost connection. What the hub's own stop cuts is no end: at the next start the work that
    /// waited stands in «Ждёт вас» with its question, and the one that went goes on, with nobody asked. What came to
    /// its result as the hub closed is done.
    #[tokio::test]
    async fn what_the_hubs_own_stop_cuts_goes_on_at_the_next_start() {
        let agent = || {
            let can = Can { anywhere: true, hold: crate::talk::system::Hold::Cut, ..StandIn::full("bb").can };
            StandIn::new("bb", can)
        };
        let (layer, system, db) = env(agent());
        layer.works().set_at_once(3);
        let begin = |task: &str| layer.begin_anywhere(admin(), "bb", task, Default::default()).unwrap().id;
        let (asks, goes, done) = (begin("Собери сайт"), begin("Проверь ссылки"), begin("Почини меню"));
        let run = |id: &str| {
            let target = layer.works().get(id)?.target?;
            target.strip_prefix("bb/").filter(|run| !run.starts_with('~')).map(str::to_string)
        };
        until("their runs", || [&asks, &goes, &done].iter().all(|id| run(id).is_some())).await;
        let ask = system.ask_step(&run(&asks).unwrap(), "npm run deploy", std::time::Duration::from_secs(280));
        until("the question", || layer.works().get(&asks).unwrap().question.is_some()).await;

        layer.close();
        system.settled(&run(&asks).unwrap(), &ask, "none");
        system.end(&run(&asks).unwrap(), SystemState::Failed, "The connection to the agent broke off.");
        system.end(&run(&goes).unwrap(), SystemState::Interrupted, "");
        system.end(&run(&done).unwrap(), SystemState::Ready, "Меню починено.");
        until("the result is taken", || !layer.works().get(&done).unwrap().going()).await;
        assert!([&asks, &goes].iter().all(|id| layer.works().get(id).unwrap().going()));
        drop(layer);

        let (layer, system) = start(&db, agent());
        layer.hold_cut();
        let held = layer.works().get(&asks).unwrap();
        assert!(TalkLayer::keeps_a_gate(&held), "{held:?}");
        assert!(layer.waiting().iter().any(|work| work.id == asks), "«Ждёт вас»");
        assert_eq!(layer.works().get(&goes).unwrap().state, WorkState::Paused, "nothing of it is lost");
        layer.restarted().await;
        until("the one that went goes on", || system.tasks().len() == 1).await;
        assert!(
            layer.works().get(&goes).unwrap().going() && layer.works().all(None, None).len() == 3,
            "as the same work"
        );
        let words = pack::of(crate::memory::text::Lang::Ru).work.folder.resume_prompt;
        assert!(system.tasks()[0].starts_with(words), "{:?}", system.tasks());

        layer.answer_work(admin(), &asks, crate::talk::ready::Answer::Yes).await;
        until("the one that waited goes on with the yes", || system.tasks().len() == 2).await;
        assert!(system.tasks()[1].contains("«npm run deploy»: yes, do it now"), "{:?}", system.tasks());
        assert!(layer.works().get(&asks).unwrap().going());
    }

    /// A task that waits for the budget of the home's account when the hub stops (docs/plans/cloud-subscription.md,
    /// stage 3): its question goes with the run that asked it, the task goes on by itself at the next start, and with
    /// the budget still spent it asks again.
    #[tokio::test]
    async fn a_task_held_by_the_budget_goes_on_after_a_restart_and_asks_again() {
        use crate::core::account::{Choice, HoldWhy, Use};
        use crate::dialog::brain::AccountAsk;
        use crate::talk::account::AccountDesk;
        use crate::talk::asked::Kind;
        struct Spent;
        impl AccountDesk for Spent {
            fn asks(&self, _usage: Use) -> Option<AccountAsk> {
                Some(AccountAsk {
                    words: "Бюджет задач закончился.".into(),
                    question: "Бюджет задач закончился. Что делать?".into(),
                    why: HoldWhy::Budget,
                    page: Some("topup"),
                    own: None,
                    waits: true,
                    until: None,
                })
            }

            fn choose(&self, _usage: Use, _choice: Choice, _who: Option<&str>) -> Result<String, String> {
                Ok(String::new())
            }
        }
        let desk: Arc<dyn AccountDesk> = Arc::new(Spent);
        let run = |layer: &TalkLayer, id: &str| {
            let target = layer.works().get(id)?.target?;
            target.strip_prefix("bb/").filter(|run| !run.starts_with('~')).map(str::to_string)
        };
        let limit = |system: &StandIn, run: String| {
            system.tell_all(SystemEvent::Limit { work: run, until: None, account: Some(Use::Agent) });
        };
        let asks = |layer: &TalkLayer, id: &str| {
            layer.works().get(id).unwrap().question.and_then(|question| question.kind) == Some(Kind::Account)
        };

        let (layer, system, db) = env(keeps_its_talk());
        layer.set_account(&desk);
        let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", Default::default()).unwrap().id;
        until("its run", || run(&layer, &id).is_some()).await;
        limit(&system, run(&layer, &id).unwrap());
        until("the question", || asks(&layer, &id)).await;
        layer.close();
        system.end(&run(&layer, &id).unwrap(), SystemState::Interrupted, "");
        drop(layer);

        let (layer, system) = start(&db, keeps_its_talk());
        layer.set_account(&desk);
        layer.hold_cut();
        let held = layer.works().get(&id).unwrap();
        assert!(held.state.paused() && held.question.is_none(), "{held:?}");
        layer.restarted().await;
        until("it goes on", || system.tasks().len() == 1 && run(&layer, &id).is_some()).await;
        limit(&system, run(&layer, &id).unwrap());
        until("it asks again", || asks(&layer, &id)).await;
        assert!(layer.works().get(&id).unwrap().going() && layer.works().all(None, None).len() == 1);
    }

    /// A system answers on a thread of its own, at times before the one that gave it the work goes on. However the work
    /// begins, it is where its run is then, and the run's end is its end. On 30.12 an address written after the answer
    /// took the place of the run's own: the end found no work, and now and then a task of an agent went on for ever.
    #[tokio::test]
    async fn a_work_whose_system_answers_first_is_where_its_run_is() {
        let all_ways = async {
            let (layer, system, _db) = env(keeps_its_talk());
            let work = |id: &str| layer.works().get(id).unwrap();
            let at = |id: &str| work(id).target.unwrap();
            let begin = |begin: Begin<'_>| layer.begin_anywhere(admin(), "bb", "Собери сайт", begin).unwrap().id;
            let task = begin(Begin::default());
            assert_eq!(at(&task), "bb/w1", "a task given");
            layer.pause_work(&task, "person:admin", false).unwrap();
            layer.resume_work(&task, "person:admin").unwrap();
            assert_eq!(at(&task), "bb/w2", "held, and told to go on");
            let asked = crate::talk::works::Asked { continues: Some(task.clone()), ..Default::default() };
            let next = begin(Begin { asked, ..Begin::default() });
            assert_eq!(work(&next).state, WorkState::Queued);
            system.end("w2", SystemState::Ready, "Сайт собран.");
            assert!(!work(&task).going(), "its end is heard");
            assert_eq!(at(&next), "bb/w3", "out of the queue");
            system.end("w3", SystemState::Ready, "Меню добавлено.");
            let followed = layer.follow_up_linked(&work(&next), "Теперь карту", None, admin(), false);
            assert_eq!(at(&followed.unwrap().unwrap().1.id), "bb/w4", "words after its end");
            let site = || crate::talk::systems::RemoteFolder {
                entry: String::new(),
                folder: "sayt".into(),
                name: "Сайт".into(),
                path: "/work/site".into(),
                system: "bb".into(),
            };
            layer.systems().unwrap().set_remote_folders(Arc::new(move || vec![site()]));
            let placed = layer.begin_in_system(admin(), "bb", "sayt", "Сайт", "Почини меню", None);
            assert_eq!(at(&placed.unwrap().1.id), "bb/w5", "in a folder");
        };
        ANSWERS_FIRST.scope((), all_ways).await;
    }

    /// A run shorter than the answer to its start is over before its work is told where it is: the work ends with it.
    #[tokio::test]
    async fn a_run_over_before_its_start_is_answered_ends_its_work() {
        let (layer, system, _db) = env(keeps_its_talk());
        system.end_at_once("Собирать нечего.");
        let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", Default::default()).unwrap().id;
        until("its end", || layer.works().get(&id).unwrap().state == WorkState::Done).await;
        let work = layer.works().get(&id).unwrap();
        assert_eq!(work.target.as_deref(), Some("bb/w1"));
        assert!(work.result.unwrap().line.contains("Собирать нечего."));
    }

    /// The same when the home's agent turns out away, and the next one takes the work.
    #[tokio::test]
    async fn a_work_that_goes_on_to_the_next_agent_is_where_its_run_is() {
        let to_the_next = async {
            let layer = TalkLayer::new(Some(Arc::new(crate::storage::Db::memory())), EventBus::new());
            let systems = Systems::new();
            let agent = |id: &str| {
                let agent = Arc::new(StandIn::new(id, Can { takes: true, ..keeps_its_talk().can }));
                systems.add(agent.clone());
                agent
            };
            let (first, _next) = (agent("aa"), agent("bb"));
            SystemExecutor::new(&layer, &systems, false);
            first.away.store(true, Ordering::Relaxed);
            first.shut.store(true, Ordering::Relaxed);
            let begin = Begin { to_home: true, ..Begin::default() };
            let id = layer.begin_anywhere(admin(), "aa", "Собери сайт", begin).unwrap().id;
            assert_eq!(layer.works().get(&id).unwrap().target.as_deref(), Some("bb/w1"));
        };
        ANSWERS_FIRST.scope((), to_the_next).await;
    }

    fn keeps_its_talk() -> StandIn {
        let can = Can { anywhere: true, hold: crate::talk::system::Hold::Cut, ..StandIn::full("bb").can };
        StandIn::new("bb", can)
    }

    /// A task with its run at the agent, the hub's stop in the middle of it, and the next start with `agent`.
    async fn cut_in_the_middle(agent: StandIn) -> (Arc<TalkLayer>, Arc<StandIn>, Arc<crate::storage::Db>, String) {
        let (layer, _system, db) = env(keeps_its_talk());
        let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", Default::default()).unwrap().id;
        let begun = |work: Work| work.target.is_some_and(|target| !target.contains('~'));
        until("its run", || layer.works().get(&id).is_some_and(begun)).await;
        layer.close();
        drop(layer);
        course::flush(&db);
        let (layer, system) = start(&db, agent);
        layer.hold_cut();
        (layer, system, db, id)
    }

    /// The owner's check of 24.12: a task cut by the hub's stop stood a whole minute, and one whose agent needed longer
    /// than that ended «не получилось». It waits for its agent, however long, and goes on when the agent is there.
    #[tokio::test]
    async fn a_cut_work_goes_on_when_its_agent_is_there_and_not_before() {
        let (layer, system, _db, id) = cut_in_the_middle(keeps_its_talk()).await;
        let work = || layer.works().get(&id).unwrap();
        let line = || crate::talk::pause::stands_line(&work());
        layer.systems().unwrap().agents_seen();
        assert!(work().state.paused() && system.tasks().is_empty(), "not before the hub has settled");
        system.away.store(true, Ordering::Relaxed);
        layer.restarted().await;
        assert!(work().state.paused() && system.tasks().is_empty(), "its agent is away");
        assert_eq!(line().as_deref(), Some("Продолжится, когда агент будет готов"));
        layer.expire_held(crate::utils::time::now_ms() + 2 * crate::talk::pause::HELD_FOR);
        assert!(work().state.paused(), "waited for however long");
        system.away.store(false, Ordering::Relaxed);
        layer.systems().unwrap().agents_seen();
        until("it goes on", || system.tasks().len() == 1).await;
        assert!(work().going() && line().is_none());
        layer.systems().unwrap().agents_seen();
        assert_eq!((system.tasks().len(), layer.works().all(None, None).len()), (1, 1), "once, as the same work");
    }

    /// «Агент не на связи, начнёт, когда вернётся», then DuoWave closed and opened (26.12): the task stayed interrupted
    /// and never began. It waits on over the start, and begins once, when its agent is there.
    #[tokio::test]
    async fn a_task_that_waits_for_its_agent_waits_on_over_a_start() {
        let agent = || {
            let system = keeps_its_talk();
            let can = Can { takes: true, ..system.can };
            StandIn::new("bb", can)
        };
        let (layer, system, db) = env(agent());
        system.away.store(true, Ordering::Relaxed);
        let id = layer.systems().unwrap().wait_for_computer(admin(), "Вырежи начало", None).unwrap().id;
        layer.close();
        drop(layer);
        course::flush(&db);
        let (layer, system) = start(&db, agent());
        system.away.store(true, Ordering::Relaxed);
        layer.hold_cut();
        layer.restarted().await;
        layer.systems().unwrap().agents_seen();
        assert_eq!(layer.works().get(&id).unwrap().state, WorkState::Queued);
        assert!(system.tasks().is_empty(), "its agent is away");
        system.away.store(false, Ordering::Relaxed);
        layer.systems().unwrap().agents_seen();
        until("it begins", || system.tasks() == ["Вырежи начало"]).await;
        layer.systems().unwrap().agents_seen();
        assert_eq!((system.tasks().len(), layer.works().all(None, None).len()), (1, 1), "once, as the same work");
    }

    /// After a start the hub looks often: the work goes on seconds after its agent is there, not at the next minute.
    #[tokio::test(start_paused = true)]
    async fn after_a_start_a_cut_work_goes_on_seconds_after_its_agent_is_there() {
        let (layer, system, _db, _id) = cut_in_the_middle(keeps_its_talk()).await;
        system.away.store(true, Ordering::Relaxed);
        tokio::spawn(layer.clone().go_on_as_they_come());
        let wait = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));
        wait(25).await;
        assert!(system.tasks().is_empty(), "its agent is away");
        system.away.store(false, Ordering::Relaxed);
        wait(3).await;
        assert_eq!(system.tasks().len(), 1);
    }

    /// «Продолжить» while the agent is away ended the work «не получилось» (24.12): it is kept, with the person's
    /// words, whether the agent is known to be away or its door just does not answer.
    #[tokio::test]
    async fn told_to_go_on_while_its_agent_is_away_a_work_waits_for_it_with_the_words() {
        for known_away in [true, false] {
            let (layer, system, db) = env(keeps_its_talk());
            let id = layer.begin_anywhere(admin(), "bb", "Собери сайт", Default::default()).unwrap().id;
            let work = || layer.works().get(&id).unwrap();
            until("its run", || work().target.is_some_and(|target| !target.contains('~'))).await;
            let run = work().target;
            layer.pause_work(&id, "person:admin", false).unwrap();
            let gone = if known_away { &system.away } else { &system.shut };
            gone.store(true, Ordering::Relaxed);
            layer.resume_work_saying(&id, "person:admin", Some("только без картинок")).unwrap();
            let waits = || crate::talk::pause::waits_by_itself(&work());
            until("it waits", waits).await;
            assert_eq!((work().target, system.tasks().len()), (run, 1), "where it was");
            layer.restarted().await;
            until("it waits still", waits).await;
            assert_eq!(system.tasks().len(), 1);
            gone.store(false, Ordering::Relaxed);
            layer.systems().unwrap().agents_seen();
            until("it goes on", || system.tasks().len() == 2).await;
            assert!(system.tasks()[1].contains("только без картинок"), "{:?}", system.tasks());
            until("it is going", || work().going()).await;
            course::flush(&db);
            let filter = Filter { work: Some(id.clone()), kinds: vec![kinds::WORK_STATE.into()], ..Filter::default() };
            let said = course::read(&db, &filter).unwrap();
            assert!(said.iter().any(|stored| stored.event.field("change") == Some("waits")), "{said:?}");
        }
    }

    /// A stop said while a work waits for its agent stands: nothing brings it back.
    #[tokio::test]
    async fn a_work_that_waits_for_its_agent_can_be_stopped() {
        let (layer, system, _db, id) = cut_in_the_middle(keeps_its_talk()).await;
        system.away.store(true, Ordering::Relaxed);
        layer.restarted().await;
        layer.act(&admin(), "stop", Some(&id)).await.unwrap();
        system.away.store(false, Ordering::Relaxed);
        layer.systems().unwrap().agents_seen();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(system.tasks().is_empty() && layer.works().get(&id).unwrap().state == WorkState::Stopped);
    }

    /// Its agent was taken away while the work waited for it: it is left to the person, not tried without end.
    #[tokio::test]
    async fn a_work_whose_agent_was_taken_away_is_left_to_the_person() {
        let (layer, system, _db, id) = cut_in_the_middle(keeps_its_talk()).await;
        system.away.store(true, Ordering::Relaxed);
        layer.restarted().await;
        assert!(crate::talk::pause::waits_by_itself(&layer.works().get(&id).unwrap()));
        let systems = layer.systems().unwrap();
        systems.systems.remove("bb");
        systems.agents_seen();
        let work = layer.works().get(&id).unwrap();
        assert!(work.state.paused() && !crate::talk::pause::waits_by_itself(&work));
        assert!(crate::talk::pause::stands_line(&work).is_none());
    }

    /// A work going on at two stops of the hub in a row may be what brings it down: it asks, and goes on when told.
    #[tokio::test]
    async fn a_work_cut_twice_in_a_row_waits_for_the_person() {
        let (layer, system, db, id) = cut_in_the_middle(keeps_its_talk()).await;
        layer.restarted().await;
        until("it goes on the first time", || system.tasks().len() == 1).await;
        let begun = |work: Work| work.going() && work.target.is_some_and(|target| !target.contains('~'));
        until("its run", || layer.works().get(&id).is_some_and(begun)).await;
        layer.close();
        drop(layer);
        course::flush(&db);
        let (layer, system) = start(&db, keeps_its_talk());
        layer.hold_cut();
        layer.restarted().await;
        layer.systems().unwrap().agents_seen();
        layer.expire_held(crate::utils::time::now_ms() + 2 * crate::talk::pause::HELD_FOR);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let work = layer.works().get(&id).unwrap();
        assert!(work.state.paused() && system.tasks().is_empty());
        assert_eq!(crate::talk::pause::stands_line(&work).as_deref(), Some("Прервалась два раза подряд. Продолжить?"));
        layer.resume_work(&id, "person:admin").unwrap();
        until("it goes on when told", || system.tasks().len() == 1).await;
    }

    /// A tool with a name for people is what the work is at now, and in its course a tool, not words of the agent.
    #[tokio::test]
    async fn a_tool_with_a_name_is_the_works_line_and_a_step_of_its_course() {
        let (layer, system, db) = env(StandIn::full("bb"));
        let id = system.begin_outside("Кино на вечер");
        let (work, _) = outside(&layer, "bb", &id).await;
        let used = crate::talk::system::ToolUse {
            tool: "other".into(),
            name: "todo_add".into(),
            title: Some("Дела: Добавить дело".into()),
            ..Default::default()
        };
        let line = Some("Дела: Добавить дело".to_string());
        layer.systems().unwrap().heard("bb", SystemEvent::Used { work: id, used, refused: false, line: line.clone() });
        assert_eq!(layer.systems().unwrap().details(&work), line);
        course::flush(&db);
        let filter = Filter { work: Some(work.id), kinds: vec!["step.".into()], ..Filter::default() };
        let steps = course::read(&db, &filter).unwrap();
        assert_eq!(steps.iter().map(|stored| stored.event.kind.as_str()).collect::<Vec<_>>(), [kinds::STEP_TOOL]);
    }

    /// docs/plans/chat-flow.md, section 1: what a system does now is its work's while it goes, a screen is told that it
    /// moved, and a question or the end leaves nothing of it. The course is told nothing: its steps are there already.
    #[tokio::test]
    async fn what_a_system_does_now_is_its_works_only_while_it_goes() {
        use crate::door::{Doing, DoingKind};
        let (layer, system, _db) = env(StandIn::full("bb"));
        let id = system.begin_outside("Кино на вечер");
        let (work, _) = outside(&layer, "bb", &id).await;
        let systems = layer.systems().unwrap();
        let does = |kind: Doing| systems.heard("bb", SystemEvent::Doing { work: id.clone(), doing: Some(kind) });
        let stands = |state: SystemState| {
            systems.heard("bb", SystemEvent::State { work: id.clone(), state, line: None });
        };
        let mut told = layer.events.subscribe();
        stands(SystemState::Working);
        assert_eq!(layer.doing_of(&work), None, "a system that does not tell has no word");
        does(Doing::of(DoingKind::Search));
        does(Doing::of(DoingKind::Search));
        assert_eq!(layer.doing_of(&work), Some(Doing::of(DoingKind::Search)));
        let mut moved = 0;
        while let Ok(event) = told.try_recv() {
            moved += usize::from(
                matches!(event.as_ref(), crate::core::events::GatewayEvent::WorkDoing { work: of } if *of == work.id),
            );
        }
        assert_eq!(moved, 1, "the same again is no news");
        stands(SystemState::WaitsPerson);
        assert_eq!(layer.doing_of(&layer.works().get(&work.id).unwrap()), None, "it asks: nothing is done");
        stands(SystemState::Working);
        does(Doing::page("https://www.kino.example/afisha?city=1"));
        let doing = layer.doing_of(&layer.works().get(&work.id).unwrap()).unwrap();
        assert_eq!((doing.kind, doing.site.as_deref()), (DoingKind::Fetch, Some("kino.example")));
    }

    /// The work begun outside under `id`, once the layer has it, and its label.
    async fn outside(layer: &TalkLayer, system: &str, id: &str) -> (Work, String) {
        let target = format!("{system}/{id}");
        until("the work", || layer.works().of_target(SYSTEM_EXECUTOR, &target).is_some()).await;
        let work = layer.works().of_target(SYSTEM_EXECUTOR, &target).unwrap();
        let label = format!("{}{}", pack::of(crate::memory::text::Lang::Ru).work.label, work.id);
        (work, label)
    }

    fn answers(db: &crate::storage::Db, work: &str) -> Vec<course::Event> {
        course::flush(db);
        let filter = Filter { kinds: vec![kinds::WORK_ANSWER.to_string()], ..Filter::default() };
        course::read(db, &filter)
            .unwrap()
            .into_iter()
            .map(|stored| stored.event)
            .filter(|event| event.work.as_deref() == Some(work))
            .collect()
    }

    /// An answer refused by who gives it or how leaves the work's question waiting, and the course says nothing of it:
    /// `answer` kept the reply and wrote `work.answer` before the rights were checked, so a refused «да» or «нет»
    /// read as answered and a «нет» ended the question. Here the household's «да» with no «Поручать агенту» set,
    /// the admin's voice to a dangerous one, a member's words to the agent's own question; the admin's answers after
    /// them are kept, each once. The «да» that did not count is an event of its own.
    #[tokio::test]
    async fn a_refused_answer_leaves_the_question_waiting_and_the_course_quiet() {
        use crate::core::identity::principal::household_principal;
        use crate::talk::ready::Answer;
        use crate::talk::system::Expects;
        let (layer, system, db) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Ужин на пятницу");
        let (work, _) = outside(&layer, "claude-code", &id).await;
        let question = || layer.works().get(&work.id).and_then(|work| work.question);
        let waits = |what: &str| {
            let question = question().unwrap_or_else(|| panic!("{what}: the question is there"));
            assert!(question.outcome.is_none() && question.reply.is_none(), "{what}: nothing of the answer is kept");
            assert!(layer.waiting().iter().any(|waiting| waiting.id == work.id), "{what}: it waits for the person");
        };
        let speaker = || Origin::station("kitchen", true).of(&household_principal(Role::Member, None));
        let by_voice = Origin { via: crate::talk::Via::Voice, ..admin() }.from_place(Place::COMPUTER_VOICE);

        let plain = system.ask(&id, "Bash: npm test", false);
        until("the question", || question().is_some()).await;
        let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Голосом такое агенту не разрешить. Это делают кнопкой в пульте.");
        waits("the household's yes");
        assert!(answers(&db, &work.id).is_empty(), "no answer in the course");
        assert!(system.replies().is_empty(), "nothing reached the system");
        assert_eq!(layer.answer(admin(), &work.id, Kind::Permission, false, Answer::Yes).await, "Разрешаю.");
        until("the yes", || system.replies().contains(&(plain.clone(), Reply::Yes))).await;
        assert_eq!(answers(&db, &work.id).len(), 1, "the admin's answer, once");

        system.ask(&id, "Bash: git push origin HEAD", true);
        until("the dangerous question", || question().is_some()).await;
        let said = layer.answer(by_voice, &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Вот вопрос. Скажите ещё раз.");
        waits("the admin's voice to a dangerous one");
        assert_eq!(answers(&db, &work.id).len(), 1, "no second answer in the course");
        let refused =
            course::read(&db, &Filter { kinds: vec![kinds::WORK_ANSWER_REFUSED.to_string()], ..Filter::default() })
                .unwrap();
        assert_eq!(refused.len(), 1);
        let told = &refused[0].event;
        assert_eq!(told.work.as_deref(), Some(work.id.as_str()));
        assert_eq!(
            told.data.as_ref().unwrap(),
            &serde_json::json!({ "danger": "outside", "place": "computer_voice", "way": "voice", "why": "not_seen" })
        );
        assert_eq!(layer.answer(admin(), &work.id, Kind::Permission, false, Answer::No).await, "Не разрешаю.");
        until("the no", || system.replies().len() == 2).await;
        assert_eq!(answers(&db, &work.id).len(), 2);

        let options = vec!["Паста".into(), "Карри".into()];
        system.ask_own(&id, "Какой вариант взять?", Expects::Choice { options });
        until("the own question", || question().is_some()).await;
        let mut member = Origin::computer(Activator::Text);
        member.role = Some(Role::Member);
        let waiting = layer.works().get(&work.id).unwrap();
        assert_eq!(
            layer.words_answer(&member, &waiting, "Паста").as_deref(),
            Some("Разрешать может только владелец дома.")
        );
        let said = layer.answer(member, &work.id, Kind::Question, false, Answer::No).await;
        assert_eq!(said, "Разрешать может только владелец дома.");
        waits("a member's words and «нет»");
        assert_eq!(answers(&db, &work.id).len(), 2, "nothing more in the course");
    }

    /// An answer to a question asked of the device about a work («Удалить черновик?», «Сделать свою копию?») is no
    /// answer to a question the work holds itself: that one keeps waiting, nothing of the device's answer is kept on
    /// it, and the course has no `work.answer` for it. The work's own question is still answered by its own kind.
    #[tokio::test]
    async fn a_devices_question_about_a_work_leaves_the_works_own_question_waiting() {
        use crate::talk::ready::Answer;
        let (layer, system, db) = env(StandIn::full("claude-code"));
        let id = system.begin_outside("Ужин на пятницу");
        let (work, _) = outside(&layer, "claude-code", &id).await;
        let question = || layer.works().get(&work.id).and_then(|work| work.question);
        let plain = system.ask(&id, "Bash: npm test", false);
        until("the question", || question().is_some()).await;
        for (kind, answer) in [(Kind::Delete, Answer::No), (Kind::Copy, Answer::No), (Kind::Delete, Answer::Yes)] {
            layer.answer(admin(), &work.id, kind, false, answer.clone()).await;
            let waiting = question().unwrap_or_else(|| panic!("{kind:?} {answer:?}: the work's question is there"));
            assert_eq!((waiting.outcome, waiting.reply), (None, None), "{kind:?} {answer:?}: nothing kept on it");
            assert!(layer.waiting().iter().any(|waiting| waiting.id == work.id), "{kind:?} {answer:?}: it waits");
        }
        assert!(answers(&db, &work.id).is_empty(), "no answer in the course");
        assert_eq!(layer.answer(admin(), &work.id, Kind::Permission, false, Answer::Yes).await, "Разрешаю.");
        until("the yes", || system.replies().contains(&(plain.clone(), Reply::Yes))).await;
        assert_eq!(answers(&db, &work.id).len(), 1, "its own answer, once");
    }

    /// N44: a Claude Code session the hooks do not hear, going as a work, while the person types a new task. The
    /// reader's `add` for it is the conversation's, «Чутьё»'s `to` it is a new task, the face's `work_add` is told the
    /// work takes no words; added by its label, no «Добавлю», no note, no `work.answer`, nothing sent to the system. A
    /// session it hears takes the same words.
    #[tokio::test]
    async fn words_for_a_work_its_system_only_watches_go_where_they_would_without_it() {
        let can = Can { list: true, tell_after: true, questions: true, result: true, ..Can::default() };
        let (layer, system, db) = env(StandIn::new("claude-code", can));
        let watched = system.begin_watched("widget flow update");
        let (work, label) = outside(&layer, "claude-code", &watched).await;
        let text = "составь список из восьми идей для пикника и покажи карточкой";
        let device = crate::talk::COMPUTER;

        let heard = Heard::Add { text: text.into(), thing: Some(label.clone()) };
        assert!(layer.misses_its_work(device, &heard), "the reader leaves it to the conversation");
        assert!(layer.go_on_with(admin(), text, &label, None).await.is_none(), "«Чутьё»'s `to`: a new task");
        let named = layer.add_named(admin(), text, Some(&label), false).await;
        assert!(matches!(&named, Err(Refusal::ForModel(why)) if why == super::super::address::NO_WORDS), "{named:?}");
        let said = layer.add(admin(), text, Some(&label), false).await.unwrap();
        assert!(!said.starts_with("Добавлю"), "{said}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(system.told(&watched).is_empty(), "nothing sent to a session it does not hear");
        assert!(layer.works().get(&work.id).unwrap().notes.is_empty(), "no note");
        assert!(answers(&db, &work.id).is_empty(), "no `work.answer` for words not taken");

        let heard_session = system.begin_outside("тесты сайта");
        let (work, label) = outside(&layer, "claude-code", &heard_session).await;
        let heard = Heard::Add { text: "и ещё README".into(), thing: Some(label.clone()) };
        assert!(!layer.misses_its_work(device, &heard), "a session it hears takes words");
        let said = layer.add(admin(), "и ещё README", Some(&label), false).await.unwrap();
        // It reads words only after its turn (`tell_after` alone): the receipt says they wait for its answer (М3 of
        // docs/plans/continuous-talk-b9-fixes.md).
        assert!(said.starts_with("Добавлю в «тесты сайта»") && said.contains("после своего ответа"), "{said}");
        until("told", || system.told(&heard_session) == vec!["и ещё README".to_string()]).await;
        assert_eq!(answers(&db, &work.id).len(), 1, "the words added");
    }

    /// Stage 0 of docs/plans/sense-decision-models.md: a session its system only watches takes no words and no stop,
    /// so while it goes it does not make every phrase of its device read. Named by its title or by its system, a
    /// phrase is read as before. A session the system hears keeps every phrase read.
    #[tokio::test]
    async fn a_session_that_takes_no_words_does_not_make_every_phrase_read() {
        let can = Can { list: true, tell_after: true, questions: true, result: true, ..Can::default() };
        let (layer, system, _db) = env(StandIn::new("claude-code", can));
        let watched = system.begin_watched("widget flow update");
        let (work, _) = outside(&layer, "claude-code", &watched).await;
        let device = crate::talk::COMPUTER;
        assert!(work.going() && work.device() == device && !layer.takes_words(&work), "{work:?}");
        assert!(!layer.wants_reading(device, "какая сегодня погода"), "nothing said can reach it: the face answers");
        assert!(!layer.wants_reading(device, "стоп"), "a stop cannot stop it");
        assert!(layer.wants_reading(device, "как там widget flow update"), "named by its title");
        assert!(layer.wants_reading(device, "как там claude-code"), "named by its system");

        let heard = system.begin_outside("тесты сайта");
        let (work, _) = outside(&layer, "claude-code", &heard).await;
        assert!(layer.takes_words(&work));
        assert!(layer.wants_reading(device, "какая сегодня погода"), "a session it hears: every phrase is read");
    }

    /// N49: an agent's question with choices waits; the person types «из Москвы». Whatever way the words come —
    /// «Чутьё»'s `to`, the layer's `add` —, they go the way of the button: the system gets them as the answer, the
    /// question is closed, the person hears the answer passed on, and the course has one `work.answer` with the reply.
    /// Words that are an option's own are that option; words to a yes-or-no question are added as before.
    #[tokio::test]
    async fn words_to_a_work_waiting_on_its_question_are_its_answer() {
        let (layer, system, db) = env(StandIn::full("agent"));
        let id = system.begin_outside("Поезд до Казани");
        let (work, label) = outside(&layer, "agent", &id).await;
        let options = vec!["Москва".to_string(), "Петербург".to_string()];
        let asked =
            system.ask_own(&id, "Из какого города искать поезд до Казани на субботу?", Expects::Choice { options });
        let asks = || layer.works().get(&work.id).and_then(|work| work.question);
        until("the question", || asks().is_some()).await;

        let went = layer.go_on_with(admin(), "из Москвы", &label, None).await.unwrap().unwrap();
        assert_eq!(went, ("Передал ответ.".to_string(), work.id.clone()));
        until("the reply", || system.replies() == vec![(asked.clone(), Reply::Free("из Москвы".into()))]).await;
        assert!(asks().is_none(), "the question is closed");
        assert!(system.told(&id).is_empty(), "not added as words");
        assert!(layer.works().get(&work.id).unwrap().notes.is_empty());
        let answered = answers(&db, &work.id);
        assert_eq!(answered.len(), 1, "{answered:?}");
        assert_eq!(answered[0].text.as_deref(), Some("из Москвы"));
        assert_eq!((answered[0].field("change"), answered[0].field("reply")), (Some("answered"), Some("words")));

        let options = vec!["Москва".to_string(), "Петербург".to_string()];
        let again = system.ask_own(&id, "А обратно откуда?", Expects::Choice { options });
        until("the second question", || asks().is_some()).await;
        assert_eq!(layer.add(admin(), "Петербург.", Some(&label), false).await.unwrap(), "Передал ответ.");
        until("the option", || system.replies().contains(&(again.clone(), Reply::Choice(1)))).await;

        system.ask(&id, "Bash: npm test", false);
        until("a yes-or-no question", || asks().is_some()).await;
        let said = layer.add(admin(), "и ещё проверь цены", Some(&label), false).await.unwrap();
        let acked = super::super::taken::tests::agrees(&said);
        assert!(acked, "words to a yes-or-no question are no answer to it: {said}");
        assert!(asks().is_some(), "it still waits");
    }
}
