//! The workshop as an executor of works (docs/plans/audio-interface.md, «Исполнитель»): over `Workshop::make`, the
//! agent's activity and the drafts' cards. Every run of the agent on a draft with a card is a work — whoever started
//! it: a conversation, the panel's workshop, its «+» — so the brain knows what goes on. The card says how the draft
//! stands, the activity what the agent does this minute.
//!
//! A build may go to another builder (docs/plans/widgets-apps.md, §10): «Агент», a harness of the computer, a system
//! that builds. Then the draft and its card are written as the Workshop's own run writes them, the Workshop's agent
//! is not started, and the builder works at the bench under the build's own key (`agent.build`, one day, this draft
//! only). Its events are followed here: steps, questions, a limit, the end. At the end the key is revoked and the
//! draft's files are compared with the start; a ready run is checked as the Workshop's own is.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde_json::json;

use super::activity::Moment;
use super::activity::{By, StepKind};
use super::builders::{BenchSource, Builders};
use super::meta::{DraftMeta, Face as DraftFace, Stage};
use super::Workshop;
use crate::access::ApiKeysService;
use crate::plugins::history::{Author, RecordKind, StepMeta, Who};
use crate::router::who::{BuilderKind, BuildersNow, WORKSHOP_BUILDER};
use crate::talk::executor::{
    Began, ByVoice, Closed, Doing, Executor, Facts, NotAnswered, Presence, Put, Report, Reporter, Started,
};
use crate::talk::origin::{Activator, Origin, COMPUTER};
use crate::talk::system::{BenchLink, Reply, Start, SystemEvent, SystemState, When, WorkSystem};
use crate::talk::systems::Systems;
use crate::talk::works::{End, Face, Work, WorkState};
use crate::talk::TalkLayer;

/// The name every build's key starts with: such keys left from before a restart are revoked.
const KEY_NAME: &str = "Стройка «";
/// How long the end of a run passed to another builder is not told.
const PASSING_FOR: Duration = Duration::from_secs(60);
/// How much of a builder's last words a card keeps.
const NOTE_MAX: usize = 300;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A build by a builder outside the Workshop, while it goes on.
struct OutsideRun {
    builder: String,
    /// The builder's title, as people hear it.
    title: String,
    kind: BuilderKind,
    system: Arc<dyn WorkSystem>,
    /// The system's id of the run, once it began.
    run: Option<String>,
    /// The build's own key, revoked at the end.
    key: Option<String>,
    work: Option<String>,
    /// The draft's files at the start: path, size, when changed.
    files: Vec<(String, u64, u64)>,
    /// Its last step, for «как там».
    last: Option<String>,
    /// The question it asks now.
    asked: Option<String>,
}

/// The draft's files as they are: path, size and when each changed, in order.
fn files_of(folder: &Path) -> Vec<(String, u64, u64)> {
    fn walk(root: &Path, at: &Path, files: &mut Vec<(String, u64, u64)>) {
        let Ok(entries) = std::fs::read_dir(at) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                walk(root, &path, files);
            } else if meta.is_file() {
                let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                let changed = meta
                    .modified()
                    .ok()
                    .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|at| at.as_nanos() as u64)
                    .unwrap_or(0);
                files.push((relative, meta.len(), changed));
            }
        }
    }
    let mut files = Vec::new();
    walk(folder, folder, &mut files);
    files.sort();
    files
}

/// What a builder outside the Workshop is asked (English; the person's words quoted).
fn task_of(draft: &str, title: &str, brief: &str, handed: bool, folder: bool) -> String {
    let mut task = format!(
        "Build the DuoWave draft \"{draft}\" (\"{title}\") at the Workshop's bench. The person asked: \"{}\".",
        brief.trim()
    );
    if handed {
        task.push_str(" Another builder worked on it; go on from what is there.");
    }
    task.push_str(
        " Work in this order: read `docs` (the recipes), look at the draft with `draft_files` and `read_file`, make \
         your edits, run `check`, then try `run_function` and `try_phrase` on examples.",
    );
    if folder {
        task.push_str(" The working folder is the draft.");
    } else {
        task.push_str(" Write only through the bench's tools.");
    }
    task.push_str(
        " You cannot install: when `check` passes, stop and say in one or two sentences, in the person's language, \
         what you made.",
    );
    task
}

/// Whether any of these rights reaches a handle only the panel approves.
pub type Dangers = Arc<dyn Fn(&[String]) -> bool + Send + Sync>;

pub struct WorkshopExecutor {
    workshop: Arc<Workshop>,
    reports: OnceLock<Reporter>,
    /// Whether a panel is open now: «Открыто в пульте» or «Плитка ждёт на столе».
    panels: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Whether any of these rights reaches a handle only the panel approves (src/bus/danger.rs).
    dangers: OnceLock<Dangers>,
    /// The builders outside the Workshop (docs/plans/widgets-apps.md, §10).
    builders: Builders,
    /// The talk layer: a builder's question, its limit.
    layer: OnceLock<Weak<TalkLayer>>,
    /// The home's keys: each build's own.
    keys: OnceLock<Arc<ApiKeysService>>,
    /// The builds by builders outside the Workshop, by draft.
    runs: Mutex<HashMap<String, OutsideRun>>,
    /// Drafts whose Workshop run was passed to another builder: the old run's end is not told (the builder that
    /// passed it, since when).
    passing: Mutex<HashMap<String, (String, Instant)>>,
    /// Drafts a builder takes over from another: its task says so.
    handed: Mutex<HashSet<String>>,
    me: Weak<WorkshopExecutor>,
}

/// A draft's face as a work's.
pub fn face_of(face: DraftFace) -> Face {
    match face {
        DraftFace::Widget => Face::Widget,
        DraftFace::Skill => Face::Skill,
        DraftFace::Game => Face::Game,
        DraftFace::Theme => Face::Theme,
    }
}

/// Where the card says the work was asked: a station by its wake word, or the panel by a person signed in; in the chat
/// it was asked in.
fn origin_of(card: &DraftMeta) -> Origin {
    let origin = match card.by {
        By::Voice => Origin::station(card.who.as_deref().unwrap_or_default(), true),
        By::Panel => Origin::computer(Activator::Text).by(card.who.clone()),
    };
    origin.in_thread(card.thread.clone())
}

/// A work's face as a draft's.
fn draft_face(face: Face) -> DraftFace {
    match face {
        Face::Widget => DraftFace::Widget,
        Face::Skill => DraftFace::Skill,
        Face::Game => DraftFace::Game,
        Face::Theme => DraftFace::Theme,
    }
}

/// What a step of the agent is about.
fn doing_of(tool: Option<&str>) -> Doing {
    match tool.unwrap_or_default() {
        "write_file" | "append_file" | "edit_file" | "delete_file" => Doing::Writing,
        "read_file" | "draft_files" => Doing::Reading,
        "check" => Doing::Checking,
        "run_function" => Doing::Trying,
        "try_phrase" => Doing::Phrase,
        "docs" => Doing::Docs,
        "plugin_journal" => Doing::Journal,
        _ => Doing::Thinking,
    }
}

impl WorkshopExecutor {
    pub fn new(workshop: Arc<Workshop>) -> Arc<WorkshopExecutor> {
        let executor = Arc::new_cyclic(|me| WorkshopExecutor {
            workshop: workshop.clone(),
            reports: OnceLock::new(),
            panels: OnceLock::new(),
            dangers: OnceLock::new(),
            builders: Builders::default(),
            layer: OnceLock::new(),
            keys: OnceLock::new(),
            runs: Mutex::new(HashMap::new()),
            passing: Mutex::new(HashMap::new()),
            handed: Mutex::new(HashSet::new()),
            me: me.clone(),
        });
        let me = Arc::downgrade(&executor);
        workshop.follow_cards(Arc::new(move |draft: &str, card: &DraftMeta| {
            if let Some(executor) = me.upgrade() {
                executor.card_changed(draft, card);
            }
        }));
        // The agent took in what was added on the way: the work's notes are read.
        let me = Arc::downgrade(&executor);
        workshop.follow_work(Arc::new(move |draft: &str, moment: &Moment| {
            if let (Some(executor), Moment::NotesRead { .. }) = (me.upgrade(), moment) {
                executor.report(Report::Read { target: draft.to_string() });
            }
        }));
        executor
    }

    /// Whether a panel is open now (the live channel's listeners).
    pub fn set_panels(&self, panels: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.panels.set(panels);
    }

    /// Which rights are dangerous: the bus knows its handles, once it stands.
    pub fn set_dangers(&self, dangers: Dangers) {
        let _ = self.dangers.set(dangers);
    }

    /// The builders outside the Workshop, once the computer's floor stands: their events are followed here.
    pub fn set_bench(&self, bench: Arc<dyn BenchSource>) {
        bench.listen(self.listener());
        self.builders.set_bench(bench);
    }

    /// The builders outside the Workshop, when there are any.
    pub fn bench(&self) -> Option<&Arc<dyn BenchSource>> {
        self.builders.bench()
    }

    /// The talk layer, before the executor joins it.
    pub fn set_layer(&self, layer: &Arc<TalkLayer>) {
        let _ = self.layer.set(Arc::downgrade(layer));
    }

    /// The work systems: those that build are builders; their events are followed here.
    pub fn set_systems(&self, systems: &Arc<Systems>) {
        systems.listen(self.listener());
        self.builders.set_systems(systems.clone());
    }

    /// The home's keys: a build's own is made here. Keys of builds a restart cut are revoked now.
    pub fn set_keys(&self, keys: Arc<ApiKeysService>) {
        if let Ok(all) = keys.list() {
            for key in all.iter().filter(|key| !key.revoked && key.name.starts_with(KEY_NAME)) {
                if let Err(error) = keys.revoke(&key.id, None) {
                    tracing::warn!(target: "plugins", "workshop: a build's key is not revoked: {}", error.message);
                }
            }
        }
        let _ = self.keys.set(keys);
    }

    /// Where builders reach the bench (`/mcp/workshop` on the server's address).
    pub fn set_bench_url(&self, url: String) {
        self.workshop.set_bench_url(url);
    }

    fn listener(&self) -> crate::talk::system::SystemListener {
        let me = self.me.clone();
        Arc::new(move |system: &str, event: SystemEvent| {
            if let Some(executor) = me.upgrade() {
                executor.heard(system, event);
            }
        })
    }

    fn layer(&self) -> Option<Arc<TalkLayer>> {
        self.layer.get().and_then(Weak::upgrade)
    }

    /// The draft of a system's run, when it is a build followed here.
    fn draft_of(&self, system: &str, run: &str) -> Option<String> {
        locked(&self.runs)
            .iter()
            .find(|(_, outside)| outside.system.id() == system && outside.run.as_deref() == Some(run))
            .map(|(draft, _)| draft.clone())
    }

    /// A builder's event about one of its runs.
    fn heard(self: Arc<Self>, system: &str, event: SystemEvent) {
        let Some(run) = event.work() else { return };
        let Some(draft) = self.draft_of(system, run) else { return };
        match event {
            SystemEvent::Step { line, .. } => self.stepped(&draft, line),
            SystemEvent::Asks { question, .. } => {
                let title = {
                    let mut runs = locked(&self.runs);
                    let Some(outside) = runs.get_mut(&draft) else { return };
                    outside.asked = Some(question.id.clone());
                    outside.title.clone()
                };
                if let Some(layer) = self.layer() {
                    let workshop = crate::talk::works::WORKSHOP;
                    layer.ask_on(workshop, &draft, &title, &question.text, Some(question.expects), question.dangerous);
                }
            }
            SystemEvent::Limit { until, .. } => {
                let Some((builder, title)) =
                    locked(&self.runs).get(&draft).map(|outside| (outside.builder.clone(), outside.title.clone()))
                else {
                    return;
                };
                self.builders.limited(&builder, until);
                if let Some(layer) = self.layer() {
                    layer.build_waits(&draft, until, &title);
                }
            }
            SystemEvent::State { state, line, .. } if !state.going() => self.finish(&draft, state, line),
            SystemEvent::Ended { state, outcome, .. } => self.finish(&draft, state, outcome.summary),
            _ => {}
        }
    }

    /// A builder's step: kept for «как там», written into the event log (`step.says`).
    fn stepped(&self, draft: &str, line: String) {
        let (builder, work) = {
            let mut runs = locked(&self.runs);
            let Some(outside) = runs.get_mut(draft) else { return };
            outside.last = Some(line.clone());
            (outside.builder.clone(), outside.work.clone())
        };
        let Some(work) = work else { return };
        let db = self.workshop.host().db();
        let course = crate::course::course_of(db, crate::course::Owner::Work, &work)
            .unwrap_or_else(|| crate::course::NONE.to_string());
        let event = crate::course::Event::new(
            course,
            crate::course::kinds::STEP_SAYS,
            crate::course::system(&builder),
            crate::course::How::Told,
        )
        .work(work)
        .system(builder)
        .text(line);
        db.course().write(event);
    }

    /// The build's key is revoked and the draft no longer bound to it.
    fn revoke(&self, key: Option<String>) {
        let Some(key) = key else { return };
        self.workshop.forget_build_key(&key);
        if let Some(keys) = self.keys.get() {
            if let Err(error) = keys.revoke(&key, None) {
                tracing::warn!(target: "plugins", "workshop: a build's key is not revoked: {}", error.message);
            }
        }
    }

    /// A build by an outside builder ended: its key goes, the draft's files are compared with the start; a ready run
    /// is checked as the Workshop's own is, any other end is the card's stage with the builder's words.
    fn finish(&self, draft: &str, state: SystemState, summary: Option<String>) {
        let Some(outside) = locked(&self.runs).remove(draft) else { return };
        self.revoke(outside.key.clone());
        self.builders.freed(&outside.builder);
        let changed = files_of(&self.workshop.dir().join(draft)) != outside.files;
        let Some(mut card) = self.workshop.kept_card(draft) else { return };
        let note = summary
            .map(|summary| summary.trim().chars().take(NOTE_MAX).collect::<String>())
            .filter(|note| !note.is_empty());
        tracing::info!(target: "plugins", "workshop: {} ended the build of {draft}: {state:?}", outside.builder);
        if state == SystemState::Ready {
            if let Some(history) = self.workshop.history() {
                let by = Author { who: Who::Agent, name: Some(outside.title.clone()), via: Some("bench".into()) };
                let mut meta = StepMeta::new(RecordKind::Step, by);
                meta.asked = Some(card.asked.clone());
                meta.note = note.clone();
                history.step(draft, meta);
            }
            card.note = note;
            card.unchanged = false;
            let (workshop, draft) = (self.workshop.clone(), draft.to_string());
            match tokio::runtime::Handle::try_current() {
                Ok(handle) => {
                    handle.spawn(async move { workshop.checked_after_run(&draft, card, false, changed).await });
                }
                Err(_) => tracing::warn!(target: "plugins", "workshop: no runtime to check {draft}"),
            }
            return;
        }
        card.stage = match state {
            SystemState::Failed => Stage::Failed,
            SystemState::Stopped => Stage::Stopped,
            SystemState::Interrupted => Stage::Interrupted,
            _ => Stage::Unfinished,
        };
        card.note = note;
        let change = card.stage.as_str();
        if let Err(error) = self.workshop.keep_card(draft, card, Some(change)) {
            tracing::warn!(target: "plugins", "workshop: the card of {draft} is not kept: {}", error.message);
        }
    }

    /// A build that never began: failed with «{builder} не начал: {why}», the builder not ready for a while.
    fn not_begun(&self, draft: &str, why: &str) {
        let Some(outside) = locked(&self.runs).remove(draft) else { return };
        self.revoke(outside.key.clone());
        self.builders.failed_start(&outside.builder, why);
        tracing::info!(target: "plugins", "workshop: {} did not begin {draft}: {why}", outside.builder);
        let Some(card) = self.workshop.kept_card(draft) else { return };
        let note = crate::tr!("{builder} не начал: {why}", builder = outside.title, why = why.trim_end_matches('.'));
        let card = DraftMeta { stage: Stage::Failed, note: Some(note), ..card };
        if let Err(error) = self.workshop.keep_card(draft, card, Some(Stage::Failed.as_str())) {
            tracing::warn!(target: "plugins", "workshop: the card of {draft} is not kept: {}", error.message);
        }
    }

    /// A build by an outside builder: the draft and its card as the Workshop's own run writes them, then the builder
    /// is started on its own task.
    fn start_outside(&self, work: &Work, builder: &str, by: By, who: Option<String>) -> Result<Started, String> {
        let found = self.builders.get(builder).ok_or_else(|| crate::tr!("Такого строителя нет."))?;
        let handle = tokio::runtime::Handle::try_current().map_err(|error| error.to_string())?;
        let (brief, shaped) = crate::talk::shape::note_of(&work.brief);
        let face = draft_face(work.face.unwrap_or(Face::Widget));
        let title = Some(work.title.as_str()).filter(|title| !title.trim().is_empty());
        let shape = super::make::DraftShape::of(shaped, work.origin.thread.clone());
        let made = self
            .workshop
            .begin_outside(face, title, &brief, work.target.as_deref(), by, who, Some(&work.id), shape, builder)
            .map_err(|error| error.message)?;
        let handed = locked(&self.handed).remove(&made.draft);
        if let Some(history) = self.workshop.history() {
            history.before_work(&made.draft);
        }
        let outside = OutsideRun {
            builder: builder.to_string(),
            title: found.system.about().title,
            kind: found.kind,
            system: found.system,
            run: None,
            key: None,
            work: Some(work.id.clone()),
            files: files_of(&self.workshop.dir().join(&made.draft)),
            last: None,
            asked: None,
        };
        locked(&self.runs).insert(made.draft.clone(), outside);
        let me = self.me.upgrade().ok_or_else(|| "closing".to_string())?;
        let (draft, title, asked, person) =
            (made.draft.clone(), made.title.clone(), brief.clone(), work.origin.who.clone());
        handle.spawn(async move { me.launch_outside(draft, title, asked, person, handed).await });
        Ok(Started { target: made.draft, title: made.title, note: made.note })
    }

    /// The builder begins: the build's key and the bench (a folder builder works in the draft), then its start.
    async fn launch_outside(
        self: Arc<Self>,
        draft: String,
        title: String,
        brief: String,
        who: Option<String>,
        handed: bool,
    ) {
        let Some((system, kind)) = locked(&self.runs).get(&draft).map(|outside| (outside.system.clone(), outside.kind))
        else {
            return;
        };
        let folder = kind != BuilderKind::Agent;
        let mut start = Start {
            task: task_of(&draft, &title, &brief, handed, folder),
            title: Some(title.clone()),
            who,
            ..Start::default()
        };
        // «Агент» reaches the bench through its own door; the others get the build's key.
        if folder {
            let Some(url) = self.workshop.bench_url() else {
                return self.not_begun(&draft, &crate::tr!("Мастерская ещё не готова принять строителя"));
            };
            let Some(keys) = self.keys.get() else {
                return self.not_begun(&draft, &crate::tr!("Мастерская ещё не готова принять строителя"));
            };
            let name: String = format!("{KEY_NAME}{}»", title.chars().take(48).collect::<String>());
            let input = json!({ "name": name, "grants": [crate::core::identity::permissions::AGENT_BUILD], "expiresInDays": 1 });
            let made = match keys.create(input.as_object().expect("an object"), None) {
                Ok(made) => made,
                Err(error) => return self.not_begun(&draft, &error.message),
            };
            self.workshop.note_build_key(&made.key.id, &draft);
            match locked(&self.runs).get_mut(&draft) {
                Some(outside) => outside.key = Some(made.key.id.clone()),
                None => return self.revoke(Some(made.key.id)),
            }
            start.place = Some(self.workshop.dir().join(&draft).to_string_lossy().into_owned());
            start.bench = Some(BenchLink { url, bearer: made.secret });
        }
        match system.start(start).await {
            Ok(seen) => {
                let known = match locked(&self.runs).get_mut(&draft) {
                    Some(outside) => {
                        outside.run = Some(seen.id.clone());
                        true
                    }
                    None => false,
                };
                if !known {
                    // Stopped or passed while it began.
                    let _ = system.stop(&seen.id).await;
                    return;
                }
                // An end that came before its id was kept.
                if let Some(status) = system.status(&seen.id).await.filter(|status| !status.state.going()) {
                    let summary = system.result(&seen.id).await.and_then(|outcome| outcome.summary);
                    self.finish(&draft, status.state, summary.or(status.line));
                }
            }
            Err(refusal) => self.not_begun(&draft, &refusal.why),
        }
    }

    /// The outside build of a work, when there is one: its system and run.
    fn outside_of(&self, work: &Work) -> Option<(Arc<dyn WorkSystem>, Option<String>)> {
        let draft = work.target.as_deref()?;
        locked(&self.runs).get(draft).map(|outside| (outside.system.clone(), outside.run.clone()))
    }

    /// Whether a card's end belongs to a run passed to another builder.
    fn passed_end(&self, draft: &str, card: &DraftMeta) -> bool {
        let mut passing = locked(&self.passing);
        passing.retain(|_, (_, since)| since.elapsed() < PASSING_FOR);
        let builder = card.builder.as_deref().unwrap_or(WORKSHOP_BUILDER);
        passing.get(draft).is_some_and(|(from, _)| from == builder)
    }

    /// Whether a «да» said to a station puts a thing on the desk (`talk.desk_by_voice`, on by default).
    fn desk_by_voice(&self) -> bool {
        self.workshop.host().settings().get(&crate::settings::definitions::TALK_DESK_BY_VOICE, None).unwrap_or(true)
    }

    fn panel_open(&self) -> bool {
        self.panels.get().is_some_and(|open| open())
    }

    fn report(&self, report: Report) {
        if let Some(reports) = self.reports.get() {
            reports(crate::talk::works::WORKSHOP, report);
        }
    }

    /// The draft's title as people see it: its manifest's, or the card's words.
    fn title_of(&self, draft: &str, card: &DraftMeta) -> String {
        self.workshop
            .draft(draft)
            .ok()
            .and_then(|view| view.title)
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| card.asked.chars().take(40).collect())
    }

    /// A card changed: a run began or ended, the person put the thing on the desk or into the drafts.
    fn card_changed(&self, draft: &str, card: &DraftMeta) {
        let target = draft.to_string();
        // The name the agent gave it in its manifest: «Сделай часы секундами» once stayed a clock's name (live 14.11).
        let named =
            self.workshop.draft(draft).ok().and_then(|view| view.title).filter(|title| !title.trim().is_empty());
        // The run passed to another builder ends quietly.
        if card.stage != Stage::Working && card.stage != Stage::Installed && self.passed_end(draft, card) {
            return;
        }
        // An outside builder's failure is said in its words.
        let line = card.builder.as_ref().filter(|_| card.stage == Stage::Failed).and(card.note.clone());
        let ended = |state: WorkState| Report::Ended {
            target: target.clone(),
            state,
            line: line.clone(),
            title: named.clone(),
        };
        if card.stage == Stage::Installed && self.workshop.take_updated_at_once(draft) {
            // The full mode put the new version on the desk: the build is done, said in one line.
            self.report(ended(WorkState::Done));
        }
        let report = match card.stage {
            Stage::Working => Report::Working(Began {
                target: target.clone(),
                work: card.work.clone(),
                face: Some(face_of(card.kind)),
                title: self.title_of(draft, card),
                brief: card.asked.clone(),
                origin: origin_of(card),
            }),
            Stage::Ready => ended(WorkState::Ready),
            Stage::Failed => ended(WorkState::Failed),
            Stage::Stopped => ended(WorkState::Stopped),
            Stage::Interrupted => ended(WorkState::Interrupted),
            Stage::Unfinished => ended(WorkState::Unfinished),
            Stage::Installed => Report::Decided { target, end: End::Desk },
            Stage::Parked => Report::Decided { target, end: End::Parked },
        };
        self.report(report);
    }
}

impl Executor for WorkshopExecutor {
    fn name(&self) -> &'static str {
        crate::talk::works::WORKSHOP
    }

    fn listen(&self, reports: Reporter) {
        let _ = self.reports.set(reports);
    }

    /// A new draft of the work's face from its wish — or, with a target, new work on that draft: the station that
    /// asked hears «Готово» (its card is the voice's); the computer's talk is the panel's person's.
    fn start(&self, work: &Work) -> Result<Started, String> {
        let (by, who) = if work.device() == COMPUTER {
            (By::Panel, work.origin.who.clone())
        } else {
            (By::Voice, Some(work.device().to_string()))
        };
        // What «Чутьё» `shape` decided rides under the brief (docs/plans/widgets-apps.md, stage 3): the builder gets
        // the person's words, the card the shape.
        // Another builder's build (docs/plans/widgets-apps.md, §10).
        if let Some(builder) = work.system.as_deref().filter(|builder| *builder != WORKSHOP_BUILDER) {
            return self.start_outside(work, builder, by, who);
        }
        let (brief, shaped) = crate::talk::shape::note_of(&work.brief);
        if let Some(draft) = work.target.as_deref() {
            let made =
                self.workshop.make_for(&brief, Some(draft), by, who, Some(&work.id)).map_err(|error| error.message)?;
            return Ok(Started { target: made.draft, title: made.title, note: made.note });
        }
        let face = draft_face(work.face.unwrap_or(Face::Widget));
        let title = Some(work.title.as_str()).filter(|title| !title.trim().is_empty());
        let shape = super::make::DraftShape::of(shaped, work.origin.thread.clone());
        let made = self
            .workshop
            .begin_shaped(face, title, &brief, by, who, Some(&work.id), shape)
            .map_err(|error| error.message)?;
        Ok(Started { target: made.draft, title: made.title, note: made.note })
    }

    fn add(&self, work: &Work, text: &str) -> bool {
        // An outside builder takes words on the way when it can.
        if let Some((system, run)) = self.outside_of(work) {
            let Some(run) = run.filter(|_| system.can().tell_now) else { return false };
            let text = text.to_string();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move { system.tell(&run, &text, When::Now).await });
                return true;
            }
            return false;
        }
        work.target.as_deref().is_some_and(|draft| self.workshop.note(draft, text))
    }

    /// An app on the desk or a draft — by its id first («[weather]», as «Сейчас» lists the desk), else by its name;
    /// only when one is sure.
    fn thing(&self, name: &str) -> Option<Started> {
        let host = self.workshop.host();
        let id = name.trim().trim_start_matches('[').trim_end_matches(']');
        if let Some(package) = host.visible_all().into_iter().find(|package| package.manifest.id == id) {
            return Some(Started { target: id.to_string(), title: package.manifest.title.clone(), note: None });
        }
        if let Ok(view) = self.workshop.draft(id) {
            return Some(Started {
                target: id.to_string(),
                title: view.title.unwrap_or_else(|| id.to_string()),
                note: None,
            });
        }
        let wanted = crate::talk::work_tools::stems(name);
        let drafts = self.workshop.drafts().into_iter().filter_map(|view| Some((view.id, view.title?)));
        let installed =
            host.visible_all().into_iter().map(|package| (package.manifest.id.clone(), package.manifest.title.clone()));
        let mut found: Vec<(String, String)> = Vec::new();
        for (id, title) in drafts.chain(installed) {
            let fits = crate::talk::work_tools::alike(&crate::talk::work_tools::stems(&title), &wanted);
            if fits && !found.iter().any(|(known, _)| *known == id) {
                found.push((id, title));
            }
        }
        (found.len() == 1).then(|| {
            let (target, title) = found.remove(0);
            Started { target, title, note: None }
        })
    }

    fn open<'a>(&'a self, target: &'a str, copy: bool) -> BoxFuture<'a, Result<Started, Closed>> {
        Box::pin(async move {
            let workshop = &self.workshop;
            if let Ok(view) = workshop.draft(target) {
                let title = view.title.unwrap_or_else(|| target.to_string());
                return Ok(Started { target: target.to_string(), title, note: None });
            }
            let host = workshop.host();
            let package = host.installed(target).ok_or_else(|| Closed::Failed(crate::tr!("Такого приложения нет.")))?;
            let title = package.manifest.title.clone();
            if host.origin_of(target).editable() {
                let view = workshop.open(target).map_err(|error| Closed::Failed(error.message))?;
                return Ok(Started { target: target.to_string(), title: view.title.unwrap_or(title), note: None });
            }
            if !copy {
                return Err(Closed::BuiltIn(title));
            }
            let copied = host.fork(target, None, None).await.map_err(|error| Closed::Failed(error.message))?;
            let view = workshop.open(&copied.id).map_err(|error| Closed::Failed(error.message))?;
            Ok(Started { target: copied.id.clone(), title: view.title.unwrap_or(title), note: None })
        })
    }

    fn details(&self, work: &Work) -> Option<String> {
        let draft = work.target.as_deref()?;
        if let Some(last) = locked(&self.runs).get(draft).map(|outside| outside.last.clone()) {
            return last;
        }
        self.workshop.card(draft).note.filter(|note| !note.trim().is_empty())
    }

    fn facts<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Facts> {
        Box::pin(async move {
            let Some(draft) = work.target.as_deref() else { return Facts::default() };
            let card = self.workshop.card(draft);
            let (unchanged, overthought) = (card.unchanged, card.overthought);
            let failure = self.workshop.activity().failure(draft);
            let host = self.workshop.host();
            let installed = host.installed(draft).is_some();
            // What is filled in already: the installed app's settings (a key shows as «••••••»).
            let filled: Vec<String> = match installed {
                true => host
                    .view_one(draft)
                    .await
                    .map(|view| {
                        view.settings
                            .into_iter()
                            .filter(|setting| setting.value.is_some())
                            .map(|setting| setting.spec.key)
                            .collect()
                    })
                    .unwrap_or_default(),
                false => Vec::new(),
            };
            let needs = self
                .workshop
                .draft(draft)
                .map(|view| {
                    view.needs
                        .into_iter()
                        .filter(|need| need.required && !filled.contains(&need.key))
                        .map(|need| need.title)
                        .collect()
                })
                .unwrap_or_default();
            match self.workshop.plan(draft).await {
                Ok(plan) => {
                    let added: Vec<String> = plan
                        .added
                        .iter()
                        .cloned()
                        .chain(plan.hosts_added.iter().map(|host| format!("net:{host}")))
                        .collect();
                    let dangerous = self.dangers.get().is_some_and(|dangers| dangers(&added));
                    let rights = plan.added;
                    Facts {
                        needs,
                        hosts: plan.hosts_added,
                        rights,
                        dangerous,
                        installed,
                        ready: true,
                        unchanged,
                        overthought,
                        failure,
                    }
                }
                Err(_) => Facts { needs, installed, unchanged, overthought, failure, ..Facts::default() },
            }
        })
    }

    fn put<'a>(&'a self, work: &'a Work, end: End, by: ByVoice) -> BoxFuture<'a, Result<Put, String>> {
        Box::pin(async move {
            let draft = work.target.as_deref().ok_or_else(|| crate::tr!("Черновика ещё нет."))?;
            let open = self.panel_open();
            match end {
                End::Fitting => {
                    self.workshop.tell(draft, "open:fitting");
                    Ok(Put::Shown { open })
                }
                End::Parked => {
                    self.workshop.park(draft).map_err(|error| error.message)?;
                    Ok(Put::Parked)
                }
                End::Declined => {
                    self.workshop.delete(draft).map_err(|error| error.message)?;
                    Ok(Put::Deleted)
                }
                End::Removed => Err(crate::tr!("Этой вещи больше нет.")),
                End::Desk => {
                    // Only the panel puts it there: the owner keeps the desk by voice off, or a right is dangerous.
                    if !self.desk_by_voice() {
                        self.workshop.tell(draft, "open:consent");
                        return Ok(Put::Approve { open });
                    }
                    let facts = self.facts(work).await;
                    if facts.dangerous {
                        self.workshop.tell(draft, "open:consent");
                        return Ok(Put::Dangerous { open });
                    }
                    // The «да» after the question that named the new rights and hosts is the consent; the audit
                    // says it was by voice, on which device.
                    let actor = crate::core::events::Actor {
                        kind: crate::core::identity::principal::PrincipalKind::Household,
                        id: format!("voice:{}", by.device),
                        name: crate::tr!("голосом, {device}", device = by.device),
                    };
                    let report = self
                        .workshop
                        .install(draft, true, &serde_json::Map::new(), Some(actor))
                        .await
                        .map_err(|error| error.message)?;
                    if !report.installed {
                        return Err(report.message);
                    }
                    // A key nobody filled in: it is on the desk all the same, the panel opens its fields.
                    if !facts.needs.is_empty() {
                        self.workshop.tell(draft, "open:needs");
                    }
                    Ok(Put::OnDesk { needs: facts.needs, open })
                }
            }
        })
    }

    fn status(&self, work: &Work) -> Option<Doing> {
        let draft = work.target.as_deref()?;
        if locked(&self.runs).contains_key(draft) {
            return Some(Doing::Thinking);
        }
        let (job, _) = self.workshop.activity().log(draft, u64::MAX)?;
        if !job.busy {
            return None;
        }
        Some(match &job.last {
            Some(step) if step.kind == StepKind::Tool => doing_of(step.tool.as_deref()),
            Some(step) if step.kind == StepKind::Result => Doing::Checking,
            _ => Doing::Thinking,
        })
    }

    /// By the id: on the desk (installed), only a draft, or gone.
    fn presence(&self, target: &str) -> Presence {
        if self.workshop.host().installed(target).is_some() {
            Presence::OnDesk
        } else if self.workshop.draft(target).is_ok() {
            Presence::Draft
        } else {
            Presence::Gone
        }
    }

    fn stop(&self, work: &Work) -> bool {
        let Some(draft) = work.target.as_deref() else { return false };
        // An outside build: its builder is told to stop, the card says «остановлено» now.
        if let Some((system, run)) = self.outside_of(work) {
            if let (Some(run), Ok(handle)) = (run, tokio::runtime::Handle::try_current()) {
                handle.spawn(async move {
                    let _ = system.stop(&run).await;
                });
            }
            self.finish(draft, SystemState::Stopped, None);
            return true;
        }
        self.workshop.stop(draft)
    }

    fn running(&self, work: &Work) -> Option<bool> {
        let draft = work.target.as_deref()?;
        if locked(&self.runs).contains_key(draft) {
            return Some(true);
        }
        Some(self.workshop.working(draft))
    }

    fn answer_reply(&self, work: &Work, reply: Reply, _by_voice: bool) -> Result<(), NotAnswered> {
        let draft = work.target.as_deref().ok_or(NotAnswered::Gone)?;
        let (system, run, question) = {
            let mut runs = locked(&self.runs);
            let outside = runs.get_mut(draft).ok_or(NotAnswered::Gone)?;
            let question = outside.asked.take().ok_or(NotAnswered::Gone)?;
            (outside.system.clone(), outside.run.clone().ok_or(NotAnswered::Gone)?, question)
        };
        let handle = tokio::runtime::Handle::try_current().map_err(|_| NotAnswered::Gone)?;
        handle.spawn(async move { system.answer(&run, &question, reply).await });
        Ok(())
    }

    fn who(&self, work: &Work) -> Option<String> {
        let builder = work.system.as_deref().filter(|builder| *builder != WORKSHOP_BUILDER)?;
        self.builders.get(builder).map(|builder| builder.system.about().title)
    }

    fn builders(&self) -> BuildersNow {
        self.builders.now()
    }

    fn pass<'a>(&'a self, work: &'a Work) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let Some(draft) = work.target.as_deref() else { return Ok(()) };
            locked(&self.handed).insert(draft.to_string());
            // An outside build: followed no more, its key revoked, its builder told to stop.
            let outside = locked(&self.runs).remove(draft);
            if let Some(outside) = outside {
                self.revoke(outside.key.clone());
                self.builders.freed(&outside.builder);
                if let Some(run) = &outside.run {
                    let _ = outside.system.stop(run).await;
                }
                tracing::info!(target: "plugins", "workshop: {} passed the build of {draft}", outside.builder);
                return Ok(());
            }
            locked(&self.passing).insert(draft.to_string(), (WORKSHOP_BUILDER.to_string(), Instant::now()));
            self.workshop.pass(draft).await;
            Ok(())
        })
    }
}
