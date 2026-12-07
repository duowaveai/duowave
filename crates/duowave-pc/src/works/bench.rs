//! Builds by the computer's agents at the Workshop's bench (docs/plans/widgets-apps.md, §10): an agent of an ACP card
//! (Codex…) opened in the draft's folder with the bench as its one MCP server, under the build's own key. Each agent is
//! a work system that builds (`BenchBuilder`); `BenchRuns` keeps one per card and gives them to the Workshop
//! (`BenchSource`). A run's steps become `SystemEvent::Step`, its end `Ended`. It runs no commands: only the bench's
//! tools and the files of its draft's folder.
//!
//! How a run ends: done is ready; a service's short limit is tried again after 1, 5 and 15 minutes; a plan's limit is
//! told (`Limit`), waited out and the run goes on from what is in the draft; money, sign-in, a refusal, turns and any
//! failure end it failed, with words; a stop ends it stopped.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use super::harness::acp::AcpAgent;
use super::harness::{cut_to, Ended, Harness, NotOpened, NotReady, Open, Out, Step, ToolState};
use super::runner::{BUSY_WAITS, LIMIT_RETRY, LIMIT_TIMES};
use super::FolderWorks;
use crate::plugins::workshop::builders::BenchSource;
use crate::talk::system::{
    About, Can, Outcome, Refusal, Seen, Start, Status, Steps, SystemEvent, SystemListener, SystemReady, SystemState,
    WorkSystem,
};
use crate::utils::time::now_ms;

/// What a run is told after a plan's limit was waited out.
const GO_ON: &str = "Go on from what is already in the draft.";
/// The most lines of a run kept for «как там».
const LINES_KEPT: usize = 200;
/// How long a step's line is.
const LINE: usize = 300;
/// How long an ended run is kept.
const ENDED_KEPT_MS: u64 = 24 * 60 * 60_000;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

type Listeners = Arc<Mutex<Vec<SystemListener>>>;

/// The computer's agents as builders: one `BenchBuilder` per ACP card, made once and kept.
pub struct BenchRuns {
    works: Weak<FolderWorks>,
    builders: Mutex<BTreeMap<String, Arc<BenchBuilder>>>,
    listeners: Listeners,
}

impl BenchRuns {
    pub fn new(works: &Arc<FolderWorks>) -> Arc<BenchRuns> {
        Arc::new(BenchRuns {
            works: Arc::downgrade(works),
            builders: Mutex::new(BTreeMap::new()),
            listeners: Arc::new(Mutex::new(Vec::new())),
        })
    }
}

impl BenchSource for BenchRuns {
    fn builders(&self) -> Vec<Arc<dyn WorkSystem>> {
        let Some(works) = self.works.upgrade() else { return Vec::new() };
        let mut kept = locked(&self.builders);
        works
            .agents
            .list()
            .into_iter()
            .map(|agent| {
                let id = Harness::id(agent.as_ref());
                let builder = kept
                    .entry(id.clone())
                    .or_insert_with(|| BenchBuilder::new(id, self.works.clone(), self.listeners.clone()))
                    .clone();
                builder as Arc<dyn WorkSystem>
            })
            .collect()
    }

    fn listen(&self, listener: SystemListener) {
        locked(&self.listeners).push(listener);
    }
}

/// A build going on or ended: its state and line, its steps, its stop, what came of it.
struct Run {
    title: String,
    place: String,
    state: SystemState,
    lines: Vec<String>,
    /// How many lines were dropped from the front (the steps' cursor counts from the run's start).
    dropped: usize,
    at: u64,
    stop: CancellationToken,
    outcome: Option<Outcome>,
}

/// An agent of a card as a builder at the bench.
pub struct BenchBuilder {
    id: String,
    me: Weak<BenchBuilder>,
    works: Weak<FolderWorks>,
    /// Who hears every builder (`BenchRuns::listen`).
    shared: Listeners,
    /// Who hears this one (`WorkSystem::listen`).
    own: Mutex<Vec<SystemListener>>,
    runs: Mutex<HashMap<String, Run>>,
}

impl BenchBuilder {
    fn new(id: String, works: Weak<FolderWorks>, shared: Listeners) -> Arc<BenchBuilder> {
        Arc::new_cyclic(|me| BenchBuilder {
            id,
            me: me.clone(),
            works,
            shared,
            own: Mutex::new(Vec::new()),
            runs: Mutex::new(HashMap::new()),
        })
    }

    fn agent(&self) -> Option<Arc<AcpAgent>> {
        self.works.upgrade()?.agents.get(&self.id)
    }

    fn emit(&self, event: SystemEvent) {
        let mut listeners: Vec<SystemListener> = locked(&self.shared).clone();
        listeners.extend(locked(&self.own).iter().cloned());
        for listener in listeners {
            listener(&self.id, event.clone());
        }
    }

    /// A step's line kept and told.
    fn step(&self, work: &str, line: String) {
        if let Some(run) = locked(&self.runs).get_mut(work) {
            run.lines.push(line.clone());
            if run.lines.len() > LINES_KEPT {
                run.lines.remove(0);
                run.dropped += 1;
            }
            run.at = now_ms();
        }
        self.emit(SystemEvent::Step { work: work.to_string(), line });
    }

    fn set_state(&self, work: &str, state: SystemState) {
        if let Some(run) = locked(&self.runs).get_mut(work) {
            run.state = state;
            run.at = now_ms();
        }
    }

    /// The run ended: its state and words kept, told.
    fn end(&self, work: &str, state: SystemState, summary: Option<String>) {
        let outcome = Outcome { summary, ..Outcome::default() };
        if let Some(run) = locked(&self.runs).get_mut(work) {
            run.state = state;
            run.outcome = Some(outcome.clone());
            run.at = now_ms();
        }
        self.emit(SystemEvent::Ended { work: work.to_string(), state, outcome });
    }

    /// The regulator «Что может уходить из дома» lets this agent's cloud model have the draft: the same check a work
    /// in a folder makes before its run. No door (a test) lets it.
    fn may_leave(&self, harness: &dyn Harness) -> bool {
        let Some(works) = self.works.upgrade() else { return false };
        let Some(door) = works.door.get() else { return true };
        let ask = crate::router::WorkerAsk {
            agent: harness.id(),
            cloud: harness.cloud(),
            ..crate::router::WorkerAsk::default()
        };
        !door(&format!("bench:{}", self.id), ask).closed
    }

    /// The run: the agent opened in the draft's folder with the bench, the task, then on to its end.
    async fn run(self: Arc<Self>, work: String, task: String, place: PathBuf, bench: crate::talk::system::BenchLink) {
        let stop = match locked(&self.runs).get(&work) {
            Some(run) => run.stop.clone(),
            None => return,
        };
        let Some(harness) = self.works.upgrade().and_then(|works| works.harness(&self.id)) else {
            self.end(&work, SystemState::Failed, Some(crate::tr!("агента больше нет")));
            return;
        };
        let open = Open {
            copy: place,
            model: None,
            max_usd: None,
            allow: Vec::new(),
            session: None,
            recap: None,
            read_only: false,
            bench: Some(bench),
        };
        let mut session = match harness.open(open).await {
            Ok(session) => session,
            Err(not) => {
                let words = match not {
                    NotOpened::Auth(words) | NotOpened::Protocol(words) | NotOpened::Failed(words) => words,
                };
                self.end(&work, SystemState::Failed, Some(words));
                return;
            }
        };
        let out: Arc<dyn Out> = Arc::new(BenchOut { builder: self.me.clone(), work: work.clone() });
        let (mut text, mut busy, mut limits) = (task, 0usize, 0u32);
        let (state, summary) = loop {
            self.set_state(&work, SystemState::Working);
            let end = session.prompt(&text, out.clone(), stop.clone()).await;
            let failed = |words: String| (SystemState::Failed, Some(end.error.clone().unwrap_or(words)));
            let wait = match &end.ended {
                Ended::Ok => break (SystemState::Ready, end.text.clone()),
                Ended::Stopped => break (SystemState::Stopped, None),
                Ended::Busy => match BUSY_WAITS.get(busy).copied() {
                    Some(wait) => {
                        busy += 1;
                        wait
                    }
                    None => break failed(crate::tr!("сервис агента занят, попытки кончились")),
                },
                Ended::Limit { until } => {
                    limits += 1;
                    if limits > LIMIT_TIMES {
                        break failed(crate::tr!("лимит плана агента не кончился"));
                    }
                    let until = until.filter(|until| *until > now_ms());
                    self.emit(SystemEvent::Limit { work: work.clone(), until });
                    until
                        .map(|until| Duration::from_millis(until.saturating_sub(now_ms()) + 5_000))
                        .unwrap_or(LIMIT_RETRY)
                }
                Ended::Billing => break failed(crate::tr!("у ключа агента кончились деньги")),
                Ended::Auth => break failed(crate::tr!("агент не вошёл: войдите в него в терминале")),
                Ended::Refused => break failed(crate::tr!("модель агента отказалась")),
                Ended::Turns => break failed(crate::tr!("у агента кончились ходы")),
                Ended::Failed | Ended::Budget => break failed(crate::tr!("агент не доделал")),
            };
            self.set_state(&work, SystemState::WaitsLimit);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = stop.cancelled() => break (SystemState::Stopped, None),
            }
            text = GO_ON.to_string();
        };
        session.close().await;
        self.end(&work, state, summary.map(|summary| cut_to(summary.trim(), 2000)));
    }
}

/// A run's steps as the builder's events: what the agent writes, each tool call it finished.
struct BenchOut {
    builder: Weak<BenchBuilder>,
    work: String,
}

impl Out for BenchOut {
    fn raw(&self, _line: &str) {}

    fn step(&self, _parent: Option<&str>, step: Step) {
        let line = match step {
            Step::Says { text, .. } => text,
            Step::Tool { title, state: ToolState::Completed | ToolState::Failed, .. } => title,
            _ => return,
        };
        let line = cut_to(line.trim(), LINE);
        if let (Some(builder), false) = (self.builder.upgrade(), line.is_empty()) {
            builder.step(&self.work, line);
        }
    }
}

/// Words of an agent that is not ready.
fn not_ready(not: &NotReady) -> String {
    match not {
        NotReady::Missing { .. } => crate::tr!("программа агента не найдена"),
        NotReady::Old { version, need } => {
            crate::tr!("версия {version} старше нужной {need}", version = version, need = need)
        }
        NotReady::Unknown { .. } => crate::tr!("версия агента неизвестна"),
        NotReady::SignedOut { .. } => crate::tr!("агент не вошёл: войдите в него в терминале"),
        NotReady::NoKey => crate::tr!("нет ключа API"),
        NotReady::Gone => crate::tr!("агента больше нет"),
    }
}

#[async_trait]
impl WorkSystem for BenchBuilder {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn about(&self) -> About {
        let agent = self.agent();
        About {
            id: self.id.clone(),
            title: agent.as_ref().map(|agent| Harness::title(agent.as_ref())).unwrap_or_else(|| self.id.clone()),
            plug: "bench".into(),
            protocol: Some("ACP".into()),
            cloud: agent.as_ref().is_none_or(|agent| agent.cloud()),
            ..About::default()
        }
    }

    async fn ready(&self) -> SystemReady {
        let Some(agent) = self.agent() else { return SystemReady::no(crate::tr!("агента больше нет")) };
        if agent.http_mcp() == Some(false) {
            return SystemReady::no(crate::tr!("агент не подключает MCP по HTTP: строить в Мастерской он не может"));
        }
        let ready = agent.ready().await;
        if let Some(not) = &ready.not {
            return SystemReady::no(not_ready(not));
        }
        if !self.may_leave(agent.as_ref()) {
            return SystemReady::no(crate::tr!("«Что может уходить из дома» не пускает черновик к этому агенту"));
        }
        SystemReady::yes()
    }

    /// Its program is found, and it did not say it cannot take MCP over HTTP.
    fn present(&self) -> bool {
        self.agent().is_some_and(|agent| agent.program().is_some() && agent.http_mcp() != Some(false))
    }

    fn can(&self) -> Can {
        Can { start: true, stop: true, steps: true, result: true, limit: true, build: true, ..Can::default() }
    }

    /// A build: needs the bench and the draft's folder. The run goes on in the background.
    async fn start(&self, start: Start) -> Result<Seen, Refusal> {
        let (Some(bench), Some(place)) = (start.bench.clone(), start.place.clone().filter(|place| !place.is_empty()))
        else {
            return Err(Refusal::because(crate::tr!("Стройке нужны черновик и путь к Мастерской.")));
        };
        let agent = self.agent().ok_or_else(|| Refusal::because(crate::tr!("агента больше нет")))?;
        if !self.may_leave(agent.as_ref()) {
            return Err(Refusal::because(crate::tr!("«Что может уходить из дома» не пускает черновик к этому агенту")));
        }
        let me = self.me.upgrade().ok_or_else(|| Refusal::because("closing"))?;
        let work = format!("bench-{}", crate::utils::ids::random_hex(4));
        let title = start.title.clone().unwrap_or_else(|| start.task.chars().take(60).collect());
        let mut runs = locked(&self.runs);
        // Ended runs are kept a day, for «подробнее».
        let day_ago = now_ms().saturating_sub(ENDED_KEPT_MS);
        runs.retain(|_, run| run.state.going() || run.at > day_ago);
        runs.insert(
            work.clone(),
            Run {
                title: title.clone(),
                place: place.clone(),
                state: SystemState::Working,
                lines: Vec::new(),
                dropped: 0,
                at: now_ms(),
                stop: CancellationToken::new(),
                outcome: None,
            },
        );
        drop(runs);
        tokio::spawn(me.run(work.clone(), start.task, PathBuf::from(&place), bench));
        Ok(Seen {
            id: work,
            title,
            place: Some(place),
            state: SystemState::Working,
            line: None,
            at: Some(now_ms()),
            outside: false,
        })
    }

    async fn list(&self) -> Vec<Seen> {
        locked(&self.runs)
            .iter()
            .filter(|(_, run)| run.state.going())
            .map(|(id, run)| Seen {
                id: id.clone(),
                title: run.title.clone(),
                place: Some(run.place.clone()),
                state: run.state,
                line: run.lines.last().cloned(),
                at: Some(run.at),
                outside: false,
            })
            .collect()
    }

    async fn status(&self, work: &str) -> Option<Status> {
        let runs = locked(&self.runs);
        let run = runs.get(work)?;
        Some(Status { state: run.state, line: run.lines.last().cloned(), at: Some(run.at) })
    }

    async fn steps(&self, work: &str, after: Option<&str>) -> Steps {
        let runs = locked(&self.runs);
        let Some(run) = runs.get(work) else { return Steps::default() };
        let from = after.and_then(|after| after.parse::<usize>().ok()).unwrap_or(0);
        let skip = from.saturating_sub(run.dropped);
        let total = run.dropped + run.lines.len();
        Steps { lines: run.lines.iter().skip(skip).cloned().collect(), after: Some(total.to_string()) }
    }

    async fn stop(&self, work: &str) -> Result<(), Refusal> {
        let runs = locked(&self.runs);
        let run = runs.get(work).ok_or_else(|| Refusal::because(crate::tr!("Такой стройки нет.")))?;
        run.stop.cancel();
        Ok(())
    }

    async fn result(&self, work: &str) -> Option<Outcome> {
        locked(&self.runs).get(work)?.outcome.clone()
    }

    fn listen(&self, events: SystemListener) {
        locked(&self.own).push(events);
    }
}
