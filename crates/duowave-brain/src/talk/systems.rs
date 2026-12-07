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
use super::layer::AgentReach;
use super::origin::{Activator, Origin};
use super::pack::{self, fill};
use super::system::{
    About, Can, Expects, Outcome, Question, Reply, Start, SystemEvent, SystemReady, SystemState, When, WorkSystem,
    DUOWAVE,
};
use super::works::{End, Work, WorkState};
use crate::course;
use crate::utils::time::now_ms;

/// How often the systems that list their works are asked for those begun by hand.
const POLL_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// How long a system's question waits for the person in the layer.
const ASK_FOR_MS: u64 = 120_000;
/// The most of an agent's whole answer kept in its work, in bytes.
const DATA_MAX: usize = 64 * 1024;

/// The executor's name in the records.
pub const SYSTEM_EXECUTOR: &str = "system";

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
    /// A station as the hub (stage 9): the Турбо's folders, from the home floor.
    remote_folders: OnceLock<RemoteFolders>,
    reports: OnceLock<Reporter>,
    known: Mutex<HashMap<String, Known>>,
    /// The targets of works the layer started → their id in the system, once it answered.
    ids: Mutex<HashMap<String, String>>,
    /// Events of kinds the contract has no use for yet.
    unknown: AtomicU64,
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

/// A future run beside the caller: the executor's verbs are not async, the systems' are.
fn beside(future: impl std::future::Future<Output = ()> + Send + 'static) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(future);
    }
}

impl SystemExecutor {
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
            remote_folders: OnceLock::new(),
            reports: OnceLock::new(),
            known: Mutex::new(HashMap::new()),
            ids: Mutex::new(HashMap::new()),
            unknown: AtomicU64::new(0),
        });
        layer.add_executor(executor.clone());
        layer.set_systems(&executor);
        let me = Arc::downgrade(&executor);
        systems.listen(Arc::new(move |system: &str, event: SystemEvent| {
            if let Some(executor) = me.upgrade() {
                executor.heard(system, event);
            }
        }));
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
                executor.poll().await;
            }
        });
        executor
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

    /// A system said by its name, title or id that can begin works: «попроси bb», «а это дай T3».
    pub fn named(&self, said: &str) -> Option<String> {
        let said = said.trim().to_lowercase();
        self.systems.all().into_iter().find_map(|system| {
            let about = system.about();
            let fits = about.id.to_lowercase() == said
                || about.title.to_lowercase() == said
                || about.names.iter().any(|name| name.to_lowercase() == said);
            (fits && system.can().start && about.id != DUOWAVE).then_some(about.id)
        })
    }

    /// A system named anywhere in a phrase, as a whole word or words: «в папке сайт дай т3 код …».
    pub fn named_in(&self, phrase: &str) -> Option<String> {
        let phrase = format!(" {} ", phrase.to_lowercase());
        self.systems.all().into_iter().find_map(|system| {
            let about = system.about();
            let names = std::iter::once(about.title.clone()).chain(about.names.iter().cloned());
            let said = names
                .map(|name| name.to_lowercase())
                .filter(|name| name.chars().count() > 1)
                .any(|name| phrase.contains(&format!(" {name} ")));
            (said && system.can().start && about.id != DUOWAVE).then_some(about.id)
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

    /// The ended work `after` (its id in the system) that the work `work` goes on.
    pub fn follow(&self, work: &str, after: &str) {
        locked(&self.after).insert(work.to_string(), after.to_string());
    }

    /// The whole task the work `work` begins with, in place of its record's brief.
    pub fn stage_task(&self, work: &str, task: &str) {
        locked(&self.tasks).insert(work.to_string(), task.to_string());
    }

    /// The systems that take works with no folder, as «Распределитель» offers them (docs/plans/always-on.md, section
    /// 6): their ids, titles, names, and whether they are there now.
    pub fn agents(&self) -> Vec<AgentCard> {
        self.systems
            .all()
            .into_iter()
            .filter(|system| system.id() != DUOWAVE && system.can().anywhere && system.can().start)
            .map(|system| {
                let about = system.about();
                AgentCard { id: about.id, title: about.title, names: about.names, present: system.present() }
            })
            .collect()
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
        self.systems
            .all()
            .into_iter()
            .filter(|system| system.id() != DUOWAVE && system.present() && takes_brief(system.as_ref()))
            .map(|system| (system.id(), system.about().title))
            .collect()
    }

    /// Whether a system takes a handoff's brief as a new work's task now (docs/plans/course-and-lessons.md, section 3).
    pub fn takes_brief(&self, id: &str) -> bool {
        self.systems.get(id).is_some_and(|system| system.present() && takes_brief(system.as_ref()))
    }

    /// Whether a system's works run in the cloud.
    pub fn in_cloud(&self, id: &str) -> bool {
        self.systems.get(id).is_some_and(|system| system.about().cloud)
    }

    /// A system's title by its id; the id when it is gone.
    pub fn title_of(&self, id: &str) -> String {
        self.systems.get(id).map(|system| system.about().title).unwrap_or_else(|| id.to_string())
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
    fn resolve(&self, target: &str) -> Option<(Arc<dyn WorkSystem>, String)> {
        let (system, id) = target.split_once('/')?;
        let id = match id.strip_prefix('~') {
            Some(_) => locked(&self.ids).get(target).cloned()?,
            None => id.to_string(),
        };
        Some((self.systems.get(system)?, id))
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

    fn heard(&self, system: &str, event: SystemEvent) {
        let target = |work: &str| format!("{system}/{work}");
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
                    known.state = state;
                    if line.is_some() {
                        known.line = line.clone();
                    }
                });
                if !state.going() {
                    self.report(Report::Ended { target: at, state: work_state(state), line, title: None });
                }
            }
            SystemEvent::Step { work, line } => {
                let at = target(&work);
                self.step_event(&at, course::kinds::STEP_SAYS, Some(&line), None);
                self.keep(&at, |known| known.line = Some(line))
            }
            SystemEvent::Spent { work, usd_micro, .. } => {
                self.keep(&target(&work), |known| known.usd_micro = Some(usd_micro))
            }
            SystemEvent::Ended { work, state, outcome } => {
                let at = target(&work);
                // A system's summary is a sentence of the line «…: готово. {summary} Подробности в пульте.»: it ends with
                // its stop (live check 27.11: «…за 2900 Подробности в пульте.»).
                let line = outcome.summary.as_deref().map(sentence).filter(|line| !line.is_empty());
                self.keep(&at, |known| {
                    known.state = state;
                    known.outcome = Some(outcome);
                });
                self.report(Report::Ended { target: at, state: work_state(state), line, title: None });
            }
            SystemEvent::Asks { work, question } => {
                let at = target(&work);
                self.keep(&at, |known| known.state = SystemState::WaitsPerson);
                locked(&self.questions).insert(at.clone(), question.clone());
                let title = self.systems.get(system).map(|system| system.about().title).unwrap_or_default();
                if let Some(layer) = self.layer.upgrade() {
                    layer.system_asks(&at, &title, &question);
                }
            }
            SystemEvent::Limit { work, until } => {
                let at = target(&work);
                self.step_event(
                    &at,
                    course::kinds::STEP_LIMIT,
                    None,
                    Some(serde_json::json!({ "limit": "system", "until": until })),
                );
                self.keep(&at, |known| known.state = SystemState::WaitsLimit)
            }
            SystemEvent::Left { .. } => {}
            SystemEvent::Unknown { .. } => {
                self.unknown.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl SystemExecutor {
    /// A system's step of a work as an event of the work's course (stage 3 of docs/plans/course-and-lessons.md): what
    /// the system told of itself, `how` = told. A work the layer does not know has no course: nothing is written.
    fn step_event(&self, at: &str, kind: &str, text: Option<&str>, data: Option<serde_json::Value>) {
        let Some(layer) = self.layer.upgrade() else { return };
        let Some(db) = layer.works.db() else { return };
        let work = layer.works.of_target(SYSTEM_EXECUTOR, at).or_else(|| {
            // A work begun here keeps the target the layer gave it until the system's id came: found by that id.
            let (system, id) = at.split_once('/')?;
            let provisional = locked(&self.ids)
                .iter()
                .find(|(provisional, real)| real.as_str() == id && system_of(provisional) == Some(system))
                .map(|(provisional, _)| provisional.clone())?;
            layer.works.of_target(SYSTEM_EXECUTOR, &provisional)
        });
        let Some(work) = work else { return };
        let system = system_of(at).unwrap_or_default();
        let course = work.course.clone().unwrap_or_else(|| course::NONE.to_string());
        let mut event = course::Event::new(course, kind, course::system(system), course::How::Told)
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
    /// ended: in the same session (`follow_up`). A work its system never answered for has no id there to go on with.
    fn resumes(&self, work: &Work) -> bool {
        let Some((system, _)) = work.target.as_deref().and_then(|target| self.resolve(target)) else { return false };
        let can = system.can();
        can.anywhere && can.tell_after
    }

    /// Asks the work's system to begin it: the record's system, its brief and title.
    fn start(&self, work: &Work) -> Result<Started, String> {
        let id = work.system.clone().ok_or_else(|| "no system for the work".to_string())?;
        let system = self.systems.get(&id).ok_or_else(|| format!("no system «{id}»"))?;
        let provisional = format!("{id}/~{}", work.id);
        let task = locked(&self.tasks).remove(&work.id).unwrap_or_else(|| work.brief.clone());
        let mut start = Start {
            task,
            title: Some(work.title.clone()).filter(|title| !title.trim().is_empty()),
            who: work.origin.who.clone(),
            model: self.model_for(&id),
            after: locked(&self.after).remove(&work.id),
            ..Start::default()
        };
        let folder = locked(&self.staged).remove(&work.id);
        let (me, at, work_id, origin) = (self.me.clone(), provisional.clone(), work.id.clone(), work.origin.clone());
        let systems = self.systems.clone();
        let remote = self.remote_folders();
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
            let started = system.start(start).await;
            let Some(me) = me.upgrade() else { return };
            match started {
                Ok(seen) => {
                    let real = format!("{id}/{}", seen.id);
                    locked(&me.ids).insert(at, seen.id.clone());
                    me.keep(&real, |known| {
                        known.state = seen.state;
                        known.line = seen.line.clone();
                    });
                    me.report(Report::Working(Began {
                        target: real,
                        work: Some(work_id),
                        face: None,
                        title: seen.title,
                        brief: String::new(),
                        origin,
                    }));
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
        let can = system.can();
        let when = match (can.tell_now, can.tell_after) {
            (true, _) => When::Now,
            (false, true) => When::After,
            (false, false) => return false,
        };
        let text = text.to_string();
        beside(async move {
            if let Err(refusal) = system.tell(&id, &text, when).await {
                tracing::info!(target: "talk", "work systems: words not taken by {}: {}", system.id(), refusal.why);
            }
        });
        true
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

    fn stop_waiting<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Result<bool, String>> {
        let resolved = work.target.as_deref().and_then(|target| self.resolve(target));
        Box::pin(async move {
            let Some((system, id)) = resolved else { return Ok(false) };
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

    /// The answer to the question the work's system waits on: a dangerous one only by a tap (D3).
    fn answer_question(&self, work: &Work, yes: bool, by_voice: bool) -> Result<(), NotAnswered> {
        self.answer_reply(work, if yes { Reply::Yes } else { Reply::No }, by_voice)
    }

    /// Any reply to the system's question as it is: yes or no, an option of its choice, its words. A choice out of
    /// its options or words to a yes-or-no question is no answer to it.
    fn answer_reply(&self, work: &Work, reply: Reply, by_voice: bool) -> Result<(), NotAnswered> {
        let target = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let question = locked(&self.questions).get(target).cloned().ok_or(NotAnswered::Gone)?;
        if question.dangerous && reply == Reply::Yes && by_voice {
            return Err(NotAnswered::Dangerous);
        }
        let fits = match (&question.expects, &reply) {
            (_, Reply::Yes | Reply::No) => true,
            (Expects::Choice { options }, Reply::Choice(index)) => *index < options.len(),
            (Expects::Free, Reply::Free(text)) => !text.trim().is_empty(),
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
        // The summary is a sentence of «…: готово. {summary} Подробности в пульте.». An agent's card says its own
        // words instead (docs/plans/own-agent/result-cards.md, «Where the card shows»).
        let card = work.card.as_ref().filter(|_| known.state != SystemState::Failed);
        let said = card
            .and_then(|card| card.say())
            .map(str::to_string)
            .or(outcome.summary.clone())
            .or(known.line.clone())
            .map(|said| sentence(&said))
            .filter(|said| !said.is_empty());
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
        // «Подробнее» reads the card before the whole answer.
        let spoken = card.map(|card| card.spoken.trim()).filter(|spoken| !spoken.is_empty());
        let more = match (spoken, outcome.more) {
            (Some(spoken), Some(more)) => Some(format!("{}\n\n{more}", sentence(spoken))),
            (Some(spoken), None) => Some(sentence(spoken)),
            (None, more) => more,
        };
        Some(Told { summary: said.clone().filter(|_| !failed), more, data, error: if failed { said } else { None } })
    }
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

impl super::TalkLayer {
    /// A work in a folder given to a work system (owner decision 8): of the kind `system`, its system leads it by its
    /// own rules. The words said. `new` — a new one even while another of the system goes on in the folder.
    pub(super) fn start_in_system(
        &self,
        origin: Origin,
        system: &str,
        folder: &str,
        folder_name: &str,
        task: &str,
        new: bool,
    ) -> Result<String, super::work_tools::Refusal> {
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
            let words = &pack::of(self.lang(&origin.device)).work.system;
            let question = fill(words.add_or_new, &[("title", &work.title)]);
            let wish = super::asked::Pending {
                text: task.to_string(),
                question: Some(question.clone()),
                in_system: Some(super::asked::InSystem {
                    system: system.to_string(),
                    folder: folder.to_string(),
                    folder_name: folder_name.to_string(),
                }),
                ..super::asked::Pending::default()
            };
            self.asked.ask_with(&origin.device, &work.id, Kind::Similar, wish);
            return Ok(question);
        }
        self.begin_in_system(origin, system, folder, folder_name, task, None).map(|(said, _)| said)
    }

    /// A new work of a system in a folder, begun at once: the words said and the work. With `carry` it continues a
    /// work handed over (docs/plans/course-and-lessons.md, section 3): its course and `from_work`, and the brief as its
    /// task. Without, the folder's lessons go before the task (section 4). The record keeps the task as the person
    /// gave it; the system gets the whole.
    pub(super) fn begin_in_system(
        &self,
        origin: Origin,
        system: &str,
        folder: &str,
        folder_name: &str,
        task: &str,
        carry: Option<&super::handoff::Carry>,
    ) -> Result<(String, Work), super::work_tools::Refusal> {
        let executor = self.systems().ok_or_else(|| super::work_tools::Refusal::Failed("no work systems".into()))?;
        let title = super::folder::title_of(task);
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
            Some(carry) => self.works.link(&work.id, carry.course.clone(), Some(carry.from.clone())).unwrap_or(work),
            None => work,
        };
        let whole = match carry {
            Some(carry) => carry.text(self, &work, folder),
            None => self.with_lessons(&work, folder, task),
        };
        if whole != task {
            executor.stage_task(&work.id, &whole);
        }
        executor.stage(&work.id, folder);
        let started = Executor::start(executor.as_ref(), &work).map_err(super::work_tools::Refusal::Failed)?;
        let work = self.works.update(&work.id, |work| work.target = Some(started.target.clone())).unwrap_or(work);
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
        if let Some(said) = agent.map(str::trim).filter(|said| !said.is_empty()) {
            return executor.anywhere_in(said).map(|id| (id, task.to_string()));
        }
        if let Some((head, rest)) = task.split_once([':', ',']) {
            let rest = rest.trim();
            if let (Some(id), false) = (executor.anywhere_in(head), rest.is_empty()) {
                return Some((id, rest.to_string()));
            }
        }
        let heard = self.last_heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).cloned()?;
        executor.anywhere_in(&heard).map(|id| (id, task.to_string()))
    }

    /// A task for an agent of its own (docs/plans/own-agent/first-version.md): a work of that system with no folder,
    /// begun at once. Only the home's admin gives one. The words said.
    pub fn start_anywhere(
        &self,
        origin: Origin,
        system: &str,
        task: &str,
    ) -> Result<String, super::work_tools::Refusal> {
        use super::work_tools::Refusal;
        let executor = self.systems().ok_or_else(|| Refusal::Failed("no work systems".into()))?;
        let pack = pack::of(self.lang(&origin.device));
        if let Some(refused) = self.agent_refused(&origin, AgentReach::NoFolder, pack.work.system.agent_admin_only) {
            tracing::info!(target: "talk", "{system}: a task refused, not the home's admin");
            return Err(Refusal::Said(refused));
        }
        let work = match self.begin_anywhere(origin, system, task, None) {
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
        Ok(fill(pack.work.system.given, &[("system", &who), ("title", &work.title)]))
    }

    /// The words for a work «Распределитель» began beside the phrase (R1): Thinking's `work_start` says it was given,
    /// and begins no second one. None: the work is gone.
    pub(super) fn begun_said(&self, origin: &Origin, work: &str) -> Option<String> {
        self.given_said(&origin.device, work)
    }

    /// «Передала агенту: «…». Скажу, когда закончит.» for a work begun beside a phrase on `device`: what Thinking's
    /// turn says in place of its own answer. None: the work is gone.
    pub fn given_said(&self, device: &str, work: &str) -> Option<String> {
        let work = self.works.get(work)?;
        // A thing «Распределитель» gave to the Workshop: «Делаю: …», as a new thing is said (shape.rs).
        if work.executor == super::works::WORKSHOP {
            return Some(self.workshop_said(device, &work));
        }
        let system = work.system.clone().unwrap_or_default();
        let pack = pack::of(self.lang(device));
        let who = self.systems().and_then(|executor| executor.to_in(&work, pack)).unwrap_or(system);
        Some(fill(pack.work.system.given, &[("system", &who), ("title", &work.title)]))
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
        let begun = self.begin_anywhere(origin, system, task, title);
        match &begun {
            Ok(work) => tracing::info!(target: "talk", "{system}: its own work {} begun", work.id),
            Err(refusal) => tracing::info!(target: "talk", "{system}: its own work refused: {refusal:?}"),
        }
        begun
    }

    fn begin_anywhere(
        &self,
        origin: Origin,
        system: &str,
        task: &str,
        title: Option<&str>,
    ) -> Result<Work, super::work_tools::Refusal> {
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
        let work = self.works.update(&work.id, |work| work.system = Some(system.to_string())).unwrap_or(work);
        let started = Executor::start(executor.as_ref(), &work).map_err(Refusal::Failed)?;
        let work = self.works.update(&work.id, |work| work.target = Some(started.target.clone())).unwrap_or(work);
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
        let pack = pack::of(self.lang(&origin.device));
        // Words to the agent's task: a task with no folder, unless it was begun in one.
        let reach = if executor.folder_of(&work.id).is_some() { AgentReach::Folder } else { AgentReach::NoFolder };
        if let Some(refused) = self.agent_refused(&origin, reach, pack.work.system.agent_admin_only) {
            return Err(Refusal::Said(refused));
        }
        // The reply belongs where the card is: the next work reports into the same chat.
        let mut origin = origin;
        origin.thread = work.origin.thread.clone();
        let (words, next) = if work.going() {
            if !Executor::add(executor.as_ref(), &work, said) {
                let system = executor.who(&work).unwrap_or_default();
                return Ok((fill(pack.work.system.no_tell, &[("system", &system)]), None));
            }
            let note = super::works::note_of(shown, origin.clone(), now_ms());
            if let Some(going) = self.works.update(&work.id, |going| going.notes.push(note)) {
                self.told(&going, "note");
            }
            (fill(pack.work.say.noted, &[("text", shown)]), None)
        } else {
            match self.follow_up(&work, said, origin.clone()) {
                Some(followed) => {
                    let (words, next) = followed?;
                    (words, Some(next))
                }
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
    /// work of the same title, and the agent gets the earlier talk with them. None: the work's system does not go on
    /// after the end. The words said and the new work.
    pub(super) fn follow_up(
        &self,
        work: &Work,
        text: &str,
        origin: Origin,
    ) -> Option<Result<(String, Work), super::work_tools::Refusal>> {
        self.follow_up_linked(work, text, origin, false)
    }

    /// The same; `linked` — the next work continues this one as a handoff to itself does (docs/plans/course-and-lessons.md,
    /// section 3): its course and `from_work`.
    pub(super) fn follow_up_linked(
        &self,
        work: &Work,
        text: &str,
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
        let pack = pack::of(self.lang(&origin.device));
        if let Some(refused) = self.agent_refused(&origin, AgentReach::NoFolder, pack.work.system.agent_admin_only) {
            return Some(Err(Refusal::Said(refused)));
        }
        let next = self.works.create(super::works::NewWork {
            kind: super::works::SYSTEM,
            face: None,
            executor: SYSTEM_EXECUTOR.into(),
            target: None,
            title: work.title.clone(),
            brief: text.to_string(),
            origin,
            again: true,
        });
        let next = self.works.update(&next.id, |next| next.system = Some(system.clone())).unwrap_or(next);
        let next = match linked {
            true => self.works.link(&next.id, work.course.clone(), Some(work.id.clone())).unwrap_or(next),
            false => next,
        };
        executor.follow(&next.id, &id);
        let started = match Executor::start(executor.as_ref(), &next) {
            Ok(started) => started,
            Err(why) => return Some(Err(Refusal::Failed(why))),
        };
        let next = self.works.update(&next.id, |next| next.target = Some(started.target.clone())).unwrap_or(next);
        self.told(&next, "started");
        let who = executor.to_in(&next, pack).unwrap_or(system);
        Some(Ok((fill(pack.work.system.follows, &[("system", &who), ("title", &next.title)]), next)))
    }

    /// A work system's question holds one of its works: its words in the record, told to the panel (which says it
    /// aloud on the computer); «как там» asks it too.
    pub(super) fn system_asks(&self, target: &str, system: &str, question: &Question) {
        let expects = (question.expects != Expects::YesNo).then(|| question.expects.clone());
        self.ask_on(SYSTEM_EXECUTOR, target, system, &question.text, expects, question.dangerous);
    }

    /// A yes or no question of whoever leads a work (a work system, an MCP server during a background call): the
    /// work's question, said aloud and in «как там»; the home's admin answers it, and the answer goes to the
    /// executor's `answer_question`.
    pub fn ask_yes_no_on(&self, executor: &str, target: &str, who: &str, what: &str) {
        self.ask_on(executor, target, who, what, None, false);
    }

    /// The same for a question that expects a choice or words (`expects`), and one whose «yes» is dangerous: the
    /// panel and the phone show its options or a field (docs/plans/onboarding-computer.md, part I).
    pub fn ask_on(
        &self,
        executor: &str,
        target: &str,
        who: &str,
        what: &str,
        expects: Option<Expects>,
        dangerous: bool,
    ) {
        let Some(work) = self.works.going_on(executor, target) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.system;
        // A question that is one already (an agent's «Купить за 3000?») is said as it is; a command to allow asks
        // «Разрешить?».
        let pattern = if what.trim_end().ends_with('?') { words.asks_q } else { words.permission_q };
        let text = fill(pattern, &[("system", who), ("what", what.trim_end())]);
        let changed = self.works.update(&work.id, |work| {
            let mut question = super::works::Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Permission);
            question.expects = expects.clone();
            question.dangerous = dangerous;
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }
}

/// The systems' API (docs/plans/work-systems.md, stage 1): for whoever may change the gateway's settings.
///
/// - `GET /api/v1/work-systems` → `{systems: [{id, title, names, plug, protocol?, version?, can, ready}]}`.
/// - `GET /api/v1/work-systems/setup` → `{default?, folders: {folder: system}}` (stage 4, who gets a work); `PUT` the
///   same, whole: the home's default and each folder's own system (a folder's page sets its own).
/// - `PUT /api/v1/work-systems/{id}/assign` `{mode: all | places | named}` → the setup.
pub fn routes<S>() -> axum::Router<S>
where
    S: crate::platform::http::RouteState
        + crate::platform::http::Provides<Arc<Systems>>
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
    // «Кто строит» and the builders' answers are set by their own routes (talk/builds.rs): kept as they are.
    let kept: crate::router::who::WorkSystemsSetup =
        settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default();
    let mut setup = crate::router::who::WorkSystemsSetup {
        builds: kept.builds,
        build_modes: kept.build_modes,
        build_places: kept.build_places,
        builds_gone: kept.builds_gone,
        ..Default::default()
    };
    if let Some(default) = asked.default.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        if !begins(default) {
            return Err(ApiError::field("default", crate::tr!("Такой системы нет.")));
        }
        setup.default = Some(default.to_string()).filter(|id| id != DUOWAVE);
    }
    for (folder, system) in asked.folders {
        if !ours.contains(&folder) {
            return Err(ApiError::field("folders", crate::tr!("Такой рабочей папки нет.")));
        }
        if !begins(&system) {
            return Err(ApiError::field("folders", crate::tr!("Такой системы нет.")));
        }
        // Ours is the folder's own only when the home's default is another system.
        if system != DUOWAVE || setup.default.is_some() {
            setup.folders.insert(folder, system);
        }
    }
    settings.set(&crate::router::who::WORK_SYSTEMS, &setup, caller.actor())?;
    Ok(crate::platform::http::ok(setup))
}

/// The answer to «Что поручать …?» (D8): `{mode: all | places | named}`. «Работы в его проектах» makes the system the
/// own one of each work folder at the path of one of its places.
async fn assign(
    crate::platform::http::Uses(systems): crate::platform::http::Uses<Arc<Systems>>,
    crate::platform::http::Uses(settings): crate::platform::http::Uses<Arc<crate::settings::SettingsService>>,
    caller: crate::platform::http::Caller,
    axum::extract::Path(id): axum::extract::Path<String>,
    crate::platform::http::Body(body): crate::platform::http::Body<serde_json::Value>,
) -> crate::platform::http::ApiResult<crate::router::who::WorkSystemsSetup> {
    use crate::platform::http::ApiError;
    caller.permitted(crate::core::identity::permissions::SETTINGS_EDIT)?;
    let system = systems.get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой системы нет.")))?;
    let mode = body.get("mode").and_then(serde_json::Value::as_str).unwrap_or_default();
    let mut folders = Vec::new();
    if mode == "places" {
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
        .ok_or_else(|| ApiError::field("mode", crate::tr!("Что поручать: all, places или named.")))?;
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
        assert!(now.contains("Проекты: p1."), "{now}");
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
        let mut origin = Origin::computer(Activator::Text);
        origin.role = Some(Role::Admin);
        origin
    }

    /// A work begun outside: its system's question of rights is the work's question, and the admin's «да» goes back
    /// as the system's answer; a dangerous one is not approved by voice (D3).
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
        assert_eq!(said, "Разрешать может только администратор дома.");
        // The panel: the work waits for the person, and its button answers it (the hand check of 27.11 found both
        // missing).
        assert!(layer.waiting().iter().any(|waiting| waiting.id == work.id), "«Ждут вас»");
        let said = layer.answer_work(admin(), &work.id, Answer::Yes).await;
        assert_eq!(said.as_deref(), Some("Разрешаю."));
        until("the reply", || system.replies() == vec![(asked.clone(), Reply::Yes)]).await;
        assert!(layer.works().get(&work.id).unwrap().question.is_none(), "answered");

        let dangerous = system.ask(&id, "Bash: git push origin HEAD", true);
        until("the second question", || asks().is_some()).await;
        let mut by_voice = admin();
        by_voice.via = crate::talk::Via::Voice;
        let said = layer.answer(by_voice, &work.id, Kind::Permission, false, Answer::Yes).await;
        assert_eq!(said, "Это разрешают только кнопкой в пульте.");
        let said = layer.answer(admin(), &work.id, Kind::Permission, false, Answer::No).await;
        assert_eq!(said, "Не разрешаю.");
        until("the refusal", || system.replies().contains(&(dangerous.clone(), Reply::No))).await;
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
        let said = layer.act(&admin(), "stop", Some(&label)).await.unwrap();
        assert_eq!(said, "Остановить отсюда не могу. Откройте Stand-in t3.");
        assert!(layer.works().get(&work.id).unwrap().going(), "it goes on");
        let said = layer.add(admin(), "и ещё кнопку", Some(&label), false).await.unwrap();
        assert!(said.starts_with("Stand-in t3 не принимает дополнений к заданию."), "{said}");
        let said = layer.act(&admin(), "show", Some(&label)).await.unwrap();
        assert_eq!(said, "Stand-in t3 не умеет показывать свои работы отсюда. Откройте его сами.");
        assert_eq!(layer.work_notes(&work).1, None, "so its card offers no «Открыть в …»");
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
            layer.work_notes(&work).1.as_deref(),
            Some("Stand-in bb"),
            "its card offers «Открыть в Stand-in bb»"
        );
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
        let mut origin = Origin::computer(Activator::Text);
        origin.role = Some(Role::Admin);
        origin
    }

    /// «Попроси Гермеса сравнить три ноутбука»: the agent is named in another form of its name, with no folder, on a
    /// hub that has no folders at all; a guest gives it nothing; a system that needs a folder is not taken so.
    /// DuoWave's own agent is «Агент» to people, and a task goes «агенту» (the owner, 30.11).
    #[tokio::test]
    async fn a_task_goes_to_the_agent_in_its_own_form() {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        let mut own = StandIn::new("агент", Can { start: true, list: true, anywhere: true, ..Can::default() });
        own.to = Some("агенту".into());
        systems.add(Arc::new(own));
        let _executor = SystemExecutor::new(&layer, &systems, false);
        let said = layer.start_folder_said(admin(), "найти новости про Linux", None, Some("агенту")).unwrap();
        assert_eq!(said, "Передала агенту: «Найти новости про Linux». Скажу, когда закончит.");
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
            "Поручить агенту может только администратор дома."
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
        layer.show_card(&first.id, card).expect("the work is there");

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
        assert_eq!(summary.as_deref(), Some("Нашёл три фильма."), "the end says the card's own words");

        let (words, next) = layer.reply_card(admin(), &first.id, said, "Сеансы · «Тихий берег»").unwrap();
        let next = next.expect("after the end a reply begins the next work");
        assert_eq!((next.title.as_str(), next.brief.as_str()), (first.title.as_str(), said), "{words}");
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

    /// The reader takes «agent» as a task with no folder, and a phrase with the agent's name is read first.
    #[tokio::test]
    async fn the_reader_reads_a_task_for_the_agent() {
        let layer = TalkLayer::new(None, EventBus::new());
        let systems = Systems::new();
        systems.add(Arc::new(StandIn::new("гермес", Can { start: true, anywhere: true, ..Can::default() })));
        SystemExecutor::new(&layer, &systems, false);
        let device = crate::talk::origin::COMPUTER;
        assert!(layer.wants_reading(device, "попроси Гермеса сравнить три ноутбука"));
        assert!(!layer.wants_reading(device, "какая сегодня погода"));
        let reading = crate::talk::reader::Reading {
            act: crate::talk::reader::Act::Agent,
            thing: None,
            text: Some("сравнить три ноутбука".into()),
            title: None,
            face: None,
            answer: None,
            folder: None,
            agent: Some("Гермеса".into()),
        };
        let heard = layer.heard_of(device, "попроси Гермеса сравнить три ноутбука", reading);
        assert_eq!(
            heard,
            Some(crate::talk::rules::Heard::Folder {
                ask: "сравнить три ноутбука".into(),
                folder: None,
                agent: Some("Гермеса".into())
            })
        );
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
        let mut origin = Origin::computer(Activator::Text);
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
    /// set) and «Всё, как администратору»: a task with no folder goes. A member signed in at the panel is not the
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
        assert_eq!(give(&layer, member), "Поручить агенту может только администратор дома.");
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

    /// An agent's question of rights: by the voice at a speaker only at «Всё, как администратору», and even then a
    /// dangerous one only by a tap in the panel.
    #[tokio::test]
    async fn the_voice_at_a_speaker_answers_a_permission_only_as_the_admin_and_never_a_dangerous_one() {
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
            let refused = if agent == AgentByVoice::All {
                "Это разрешают только кнопкой в пульте."
            } else {
                "Голосом такое агенту не разрешить. Это делают кнопкой в пульте."
            };
            assert_eq!(said, refused, "{agent:?}");
            assert!(!system.replies().iter().any(|(asked, _)| *asked == dangerous), "{agent:?}: never by voice");
            layer.answer(admin(), &work.id, Kind::Permission, false, Answer::No).await;
            until("the refusal", || system.replies().contains(&(dangerous.clone(), Reply::No))).await;

            let plain = system.ask(&id, "Bash: npm test", false);
            until("the plain question", || asks().is_some()).await;
            let said = layer.answer(speaker(), &work.id, Kind::Permission, false, Answer::Yes).await;
            if agent == AgentByVoice::All {
                assert_eq!(said, "Разрешаю.");
                until("the reply", || system.replies().contains(&(plain.clone(), Reply::Yes))).await;
            } else {
                assert_eq!(said, refused, "{agent:?}");
                assert!(!system.replies().iter().any(|(asked, _)| *asked == plain), "{agent:?}");
            }
        }
    }
}
