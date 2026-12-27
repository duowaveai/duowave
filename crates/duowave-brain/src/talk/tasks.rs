//! A task as its row and its page show it (docs/plans/task-threads.md, sections 1, 10 and 14): the chain of its runs
//! read as one thing, with its results and its talk counted. And what is done with a whole task: once more, another
//! name, another chat, gone for good.
//!
//! Nothing runs in the background for it: a row is counted from the works when it is asked for.
//!
//! **Who sees a task**: those who see the chat it came from. An admin sees the row of any task, as the home's works are
//! theirs to stop, and not the talk and the results of another person's own chat.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::address::More;
use super::board::{self, Leader, Reader};
use super::board_routes::{may_lead, reader_of};
use super::chat::{owner_of, Chat};
use super::handover::Why;
use super::layer::TalkLayer;
use super::origin::Origin;
use super::plans::{EntryState, PlanFrom};
use super::result_view::{Named, ResultView, Views};
use super::results::{Kept, Results};
use super::threads::{self, Thread, ThreadKind};
use super::work_tools::Refusal;
use super::works::{brief_of_person, Of, Work, WorkState, APP, FOLDER, SYSTEM};
use crate::core::identity::Principal;
use crate::course::{self, kinds, Event, Filter, How};
use crate::storage::Db;

/// The results a row carries: the newest ones.
const ROW_RESULTS: usize = 4;
/// Ended works read at a time for a page, and how many times at most: a person who sees few of them gets a short page
/// and «more», never a long wait.
const BATCH: usize = 60;
const BATCHES: usize = 12;
/// The most rows of a page.
pub const PAGE_MOST: usize = 100;
/// The tasks that wait for «Выполнено» shown before the ended ones, at most: the rest stand by their day.
const TO_CHECK_MOST: usize = 100;
/// The changes of one run's plan that are read.
const PLAN_EVENTS: usize = 5_000;

/// How a task stands: as the run that stands for it does, in the words of the cards (`ClientCard.state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    /// Its question waits for the person.
    Asking,
    Going,
    Queued,
    Paused,
    Done,
    Failed,
    Stopped,
    /// Left before its end: not finished, or cut off.
    Unfinished,
}

impl TaskState {
    pub(super) fn of(work: &Work, asking: &[String]) -> TaskState {
        if asking.contains(&work.id) {
            return TaskState::Asking;
        }
        match work.state {
            WorkState::Working => TaskState::Going,
            WorkState::Queued => TaskState::Queued,
            WorkState::Paused => TaskState::Paused,
            WorkState::Ready | WorkState::Done => TaskState::Done,
            WorkState::Failed => TaskState::Failed,
            WorkState::Stopped => TaskState::Stopped,
            WorkState::Unfinished | WorkState::Interrupted => TaskState::Unfinished,
        }
    }

    /// It ended.
    pub fn over(self) -> bool {
        matches!(self, TaskState::Done | TaskState::Failed | TaskState::Stopped | TaskState::Unfinished)
    }
}

/// What its person has to say of what a done task made (section 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Check {
    /// «Готово к проверке».
    Waits,
    /// «Выполнено»: somebody said so.
    Passed,
}

/// How far its plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    pub done: usize,
    pub total: usize,
}

/// What this person may do with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct TaskCan {
    pub pause: bool,
    pub resume: bool,
    pub stop: bool,
    /// «Ещё раз»: it failed, was stopped or left unfinished.
    pub again: bool,
    /// «Выполнено», and back: what it made waits for that, or somebody said it.
    pub check: bool,
}

/// A task's row.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRow {
    /// Its first work's id.
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Named>,
    pub state: TaskState,
    /// Of a done one: what it made waits to be looked over, or was. None: it made nothing that has to be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// What it asks, is at or ended with, in words; the state's own word is the screen's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// What it does at this moment, while it goes (doing.rs): the row's one line in the screen's own words, in place of
    /// `line`. None: its agent does not tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doing: Option<crate::door::Doing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Steps>,
    /// How many of its marks something was said of (marks.rs), while its run has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marks: Option<super::marks::Count>,
    /// What the order goes by: the start of its run while it is open, its end after.
    pub at: u64,
    /// When the task began.
    pub started_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// The run that stands for it.
    pub work: String,
    /// Who leads that run.
    pub agent: Leader,
    /// The timer that began it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timer: Option<String>,
    /// Its newest results, and how many there are.
    pub results: Vec<ResultView>,
    pub made: usize,
    /// New to this person: it ended, or made a thing, and they have not looked at it since (section 11).
    pub fresh: bool,
    /// The lines of its talk.
    pub said: u64,
    /// This person may read its talk.
    pub talk: bool,
    pub can: TaskCan,
}

/// One run of a task.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub work: String,
    pub at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    pub state: TaskState,
    pub agent: String,
    /// As `Leader::place`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<&'static str>,
    /// What was asked of it.
    pub words: String,
}

/// A step done on the way: an entry of a run's plan that became done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub work: String,
    pub at: u64,
    pub text: String,
    /// How long it took, ms: since the step before it, or since its run began, without the time the run stood. 0: not
    /// known, it was ticked off together with others.
    pub took: u64,
}

/// The time a run was worked at. It stands while a question waits for its answer and while the run is paused, by the
/// hub's own stop too. The panel's story of a task counts the same way (`panel/src/chat/story.ts`).
pub(super) struct Clock {
    /// Since when it goes; none while it stands.
    since: Option<u64>,
    ran: u64,
}

impl Clock {
    pub(super) fn from(at: u64) -> Self {
        Self { since: Some(at), ran: 0 }
    }

    pub(super) fn hear(&mut self, event: &Event) {
        let goes = match (event.kind.as_str(), event.field("change")) {
            (kinds::WORK_QUESTION, _) | (kinds::WORK_STATE, Some("paused")) => false,
            (kinds::WORK_ANSWER, Some("answered" | "declined")) | (kinds::WORK_STATE, Some("resumed" | "working")) => {
                true
            }
            _ => return,
        };
        if goes {
            self.since.get_or_insert(event.at);
        } else if let Some(since) = self.since.take() {
            self.ran += event.at.saturating_sub(since);
        }
    }

    /// How long it went by this moment, since the last lap.
    pub(super) fn worked(&self, at: u64) -> u64 {
        self.ran + self.since.map_or(0, |since| at.saturating_sub(since))
    }

    /// How long it went since the last lap, and a new lap begins.
    fn lap(&mut self, at: u64) -> u64 {
        let worked = self.worked(at);
        self.since = self.since.map(|_| at);
        self.ran = 0;
        worked
    }
}

/// The steps these runs did from `from` until `until` (ms), in time order. They are read from the event log, not kept:
/// the plan's events say when each entry was done, the questions and the pauses when the run stood.
pub fn steps_of(db: &Db, runs: &[Work], from: u64, until: Option<u64>) -> Vec<Step> {
    let mut steps = Vec::new();
    for run in runs {
        // The entries done before are known from the run's earlier events, so all of them are read.
        let filter = Filter {
            work: Some(run.id.clone()),
            kinds: [kinds::WORK_PLAN, kinds::WORK_STATE, kinds::WORK_QUESTION, kinds::WORK_ANSWER]
                .map(Into::into)
                .into(),
            since: Some(run.started_at),
            until,
            limit: PLAN_EVENTS,
            ..Filter::default()
        };
        let (mut met, mut clock) = (HashSet::new(), Clock::from(run.started_at));
        for event in course::read(db, &filter).unwrap_or_default().into_iter().map(|stored| stored.event) {
            if event.kind != kinds::WORK_PLAN {
                clock.hear(&event);
                continue;
            }
            let Some(data) = event.data else { continue };
            // A plan taken over from the run before comes with that run's entries done.
            let carried = data.get("from").and_then(serde_json::Value::as_str) == Some(PlanFrom::Carried.as_str());
            let mut done = Vec::new();
            for entry in data.get("entries").and_then(serde_json::Value::as_array).into_iter().flatten() {
                let word = |name: &str| entry.get(name).and_then(serde_json::Value::as_str).unwrap_or_default();
                let (text, state) = (word("text").to_string(), word("state"));
                if state == EntryState::Done.as_str() && !text.is_empty() && met.insert(text.clone()) && !carried {
                    done.push(text);
                }
            }
            if done.is_empty() {
                continue;
            }
            let lap = clock.lap(event.at);
            // Of several ticked off at once nobody knows how long each of them took.
            let took = if done.len() == 1 { lap } else { 0 };
            if event.at >= from {
                steps.extend(done.into_iter().map(|text| Step { work: run.id.clone(), at: event.at, text, took }));
            }
        }
    }
    steps.sort_by_key(|step| step.at);
    steps
}

/// Which tasks a page is of.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    /// Of this chat.
    pub project: Option<String>,
    /// Begun by this timer.
    pub timer: Option<String>,
    /// Only those that ended before this moment, ms since the epoch: the next page. None: the first page, the open
    /// ones before all.
    pub before: Option<u64>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub tasks: Vec<TaskRow>,
    /// The `before` of the next page. None: this is the last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
}

/// A task with its runs, the oldest first.
pub struct Whole {
    pub row: TaskRow,
    pub runs: Vec<Work>,
    pub current: Work,
}

/// Whether this person may give a result another name, take it out and bring an old version back: whoever may do so
/// with a task of its chat, and whoever kept it there. To see it is not enough: everyone loses what one takes out, and
/// an old version goes into the file's own place, in the folder of whoever owns it.
pub fn may_change(talk: &TalkLayer, principal: &Principal, kept: &Kept) -> bool {
    let who = owner_of(principal);
    if kept.owner == who || kept.made_by.as_deref() == Some(course::person(&who).as_str()) {
        return true;
    }
    let thread = kept.thread.as_deref().and_then(|id| talk.chat()?.known(Some(id)));
    let project = thread.filter(|thread| thread.kind == ThreadKind::Project);
    let runs = kept.task.as_deref().map(|task| talk.works().in_task(task)).unwrap_or_default();
    may_lead(&reader_of(principal), project.as_ref(), board::current(&runs, &[]))
}

/// When the runs of a task left the last thing that has to be looked over (section 16). None: they left none. Nor is it
/// asked of a regular task, which would leave one more at each of its times, nor of a work begun by hand in its own
/// program: looking closes these.
fn left_to_check(runs: &[Work], kept: &[Kept]) -> Option<u64> {
    if runs.iter().any(|run| run.origin.timer.is_some() || run.quiet()) {
        return None;
    }
    let left = |kept: &Kept| {
        let run = runs.iter().find(|run| kept.work.as_deref() == Some(run.id.as_str()))?;
        super::results::is_to_check(&kept.kind).then(|| run.ended_at.unwrap_or(run.updated_at))
    };
    kept.iter().filter_map(left).max()
}

/// The tasks as one person sees them. What many rows share is read once.
pub struct Tasks<'a> {
    talk: &'a TalkLayer,
    chat: Arc<Chat>,
    results: Option<Arc<Results>>,
    principal: &'a Principal,
    reader: Reader,
    who: String,
    asking: Vec<String>,
    threads: HashMap<String, Option<Thread>>,
}

impl<'a> Tasks<'a> {
    /// None: the home has no chat.
    pub fn new(talk: &'a TalkLayer, principal: &'a Principal) -> Option<Tasks<'a>> {
        // A run whose end never reached its record is settled before it is shown.
        talk.settle();
        Some(Tasks {
            chat: talk.chat()?,
            results: talk.results().cloned(),
            reader: reader_of(principal),
            who: owner_of(principal),
            asking: talk.waiting().into_iter().map(|work| work.id).collect(),
            threads: HashMap::new(),
            talk,
            principal,
        })
    }

    /// A page of the list: every open task first, then those that wait for «Выполнено», then the ended ones, the newest
    /// end first.
    pub fn page(&mut self, asked: &Asked) -> Page {
        let limit = asked.limit.clamp(1, PAGE_MOST);
        let of = match (&asked.project, &asked.timer) {
            (_, Some(timer)) => Of::Timer(timer),
            (Some(thread), None) => Of::Thread(thread),
            (None, None) => Of::Any,
        };
        let fits = |runs: &[Work]| {
            let first = runs.first();
            asked.project.as_deref().is_none_or(|thread| first.is_some_and(|run| Of::Thread(thread).has(run)))
                && asked.timer.as_deref().is_none_or(|timer| runs.iter().any(|run| Of::Timer(timer).has(run)))
        };
        let mut open: HashMap<String, Vec<Work>> = HashMap::new();
        for work in self.talk.works().all(None, None) {
            if board::under_way(&work, &self.asking) {
                open.entry(work.task.clone()).or_default();
            }
        }
        for (task, runs) in &mut open {
            *runs = self.talk.works().in_task(task);
        }
        let mut tasks = Vec::new();
        if asked.before.is_none() {
            let mut rows: Vec<TaskRow> =
                open.iter().filter(|(_, runs)| fits(runs)).filter_map(|(task, runs)| self.row(task, runs)).collect();
            rows.sort_by_key(|row| (std::cmp::Reverse(row.at), std::cmp::Reverse(row.started_at)));
            tasks = rows;
        }
        let mut met: HashSet<String> = open.into_keys().collect();
        // However long ago they ended, they stand on the first page, and on no other.
        for task in self.results.as_ref().map(|results| results.tasks_to_check(TO_CHECK_MOST)).unwrap_or_default() {
            if met.contains(&task) {
                continue;
            }
            let runs = self.talk.works().in_task(&task);
            let row = if fits(&runs) { self.row(&task, &runs) } else { None };
            if let Some(row) = row.filter(|row| row.check == Some(Check::Waits)) {
                met.insert(task);
                if asked.before.is_none() {
                    tasks.push(row);
                }
            }
        }
        let (mut before, mut read, mut ended) = (asked.before.unwrap_or(u64::MAX >> 1), String::new(), 0);
        for _ in 0..BATCHES {
            let batch = self.talk.works().ended_before((before, &read), BATCH, of);
            let last = batch.len() < BATCH;
            for work in batch {
                let end = work.ended_at.unwrap_or(work.updated_at);
                // Tasks that ended in one moment stand on one page: the next one is asked for by that moment.
                if ended >= limit && end < before {
                    return Page { tasks, next: Some(before) };
                }
                (before, read) = (end, work.id.clone());
                if !met.insert(work.task.clone()) {
                    continue;
                }
                let runs = self.talk.works().in_task(&work.task);
                let newest = runs.iter().filter_map(|run| run.ended_at).max();
                // Its newest run stands on an earlier page.
                let shown = asked.before.is_some_and(|asked| newest.is_some_and(|newest| newest >= asked));
                if shown || !fits(&runs) {
                    continue;
                }
                if let Some(row) = self.row(&work.task, &runs) {
                    tasks.push(row);
                    ended += 1;
                }
            }
            if last {
                return Page { tasks, next: None };
            }
        }
        Page { tasks, next: Some(before) }
    }

    /// One task's row, for its line in the chat.
    pub fn of(&mut self, task: &str) -> Option<TaskRow> {
        let runs = self.talk.works().in_task(task);
        self.row(task, &runs)
    }

    /// One task whole. None: there is no such task, or this person does not see it.
    pub fn one(&mut self, task: &str) -> Option<Whole> {
        let runs = self.talk.works().in_task(task);
        let current = board::current(&runs, &self.asking)?.clone();
        Some(Whole { row: self.row(task, &runs)?, runs, current })
    }

    /// The runs of a task as its page lists them, the oldest first.
    pub fn runs(&self, runs: &[Work]) -> Vec<Run> {
        runs.iter()
            .map(|run| {
                let leader = board::leader_of_work(self.talk, run);
                Run {
                    work: run.id.clone(),
                    at: run.started_at,
                    ended_at: run.ended_at,
                    state: TaskState::of(run, &self.asking),
                    agent: leader.title,
                    place: leader.place,
                    words: run.said.as_deref().unwrap_or_else(|| brief_of_person(&run.brief)).trim().to_string(),
                }
            })
            .collect()
    }

    /// The chat a task came from.
    fn thread(&mut self, runs: &[Work]) -> Option<Thread> {
        let id = runs.first().and_then(|run| run.origin.thread.clone()).unwrap_or_default();
        let chat = &self.chat;
        let known = self.threads.entry(id).or_insert_with_key(|id| {
            chat.known(Some(id.as_str()).filter(|id| !id.is_empty())).or_else(|| chat.household().ok())
        });
        known.clone()
    }

    /// The results of a task this person may see, the newest change first.
    pub fn results(&self, task: &str) -> Vec<Kept> {
        let mut kept = self.results.as_ref().map(|results| results.of_task(task)).unwrap_or_default();
        kept.retain(|kept| kept.shown_to(&self.who));
        kept
    }

    /// What each of these runs made or changed and this person may see, by the run's id: at the version it left, or
    /// (`newest`) as the thing is now.
    pub fn made_by(&self, runs: &[String], newest: bool) -> HashMap<String, Vec<ResultView>> {
        let mut made: HashMap<String, Vec<ResultView>> = HashMap::new();
        let Some(results) = &self.results else { return made };
        let mut views = Views::new(self.talk, results, &self.who);
        for version in results.of_works(runs) {
            let Some(run) = version.work.clone() else { continue };
            let Some(kept) = results.get(&version.result).filter(|kept| kept.shown_to(&self.who)) else { continue };
            let view = if newest { views.newest(&kept) } else { views.at(&kept, Some(&version)) };
            made.entry(run).or_default().push(view);
        }
        made
    }

    /// Results as the screen shows them.
    pub fn drawn(&self, kept: &[Kept]) -> Vec<ResultView> {
        let Some(results) = &self.results else { return Vec::new() };
        Views::new(self.talk, results, &self.who).all(kept)
    }

    /// This person looked at a task: its end and what it made are no news for them. The row as it is then.
    pub fn seen(&mut self, task: &str) -> Option<TaskRow> {
        let row = self.of(task)?;
        if !row.fresh {
            return Some(row);
        }
        if let Some(results) = &self.results {
            for kept in self.results(task).iter().filter(|kept| !kept.seen_by(&self.who)) {
                results.seen(&kept.id, &self.who);
            }
        }
        self.chat.task_seen(task, &self.who);
        self.of(task)
    }

    /// Whether a task this person may read has something new for them (section 11). Its end is news until they look at
    /// it, whatever it left; a stopped one is none, for a person stopped it, nor is one begun by hand in its own program.
    fn news(&self, current: &Work, state: TaskState, ended_at: Option<u64>, kept: &[Kept]) -> bool {
        let told = state != TaskState::Stopped && !current.quiet();
        let seen_at = || threads::task_seen_at(self.chat.db(), &current.task, &self.who).unwrap_or(u64::MAX);
        let ended = ended_at.filter(|_| told).is_some_and(|at| at > seen_at());
        ended || kept.iter().any(|kept| !kept.seen_by(&self.who))
    }

    /// Whether what a done task made waits for its person (section 16).
    fn check(&self, current: &Work, state: TaskState, runs: &[Work], kept: &[Kept]) -> Option<Check> {
        let last = left_to_check(runs, kept).filter(|_| state == TaskState::Done)?;
        match threads::task_checked(self.chat.db(), &current.task).unwrap_or_default() {
            Some((who, at)) if last <= at => (who != threads::EVERYONE).then_some(Check::Passed),
            _ => Some(Check::Waits),
        }
    }

    fn row(&mut self, task: &str, runs: &[Work]) -> Option<TaskRow> {
        let first = runs.first()?;
        let current = board::current(runs, &self.asking)?;
        let thread = self.thread(runs)?;
        let talk = self.chat.sees(self.principal, &thread);
        if !talk && !self.reader.admin {
            return None;
        }
        let project = (thread.kind == ThreadKind::Project).then_some(&thread);
        let state = TaskState::of(current, &self.asking);
        let kept = if talk { self.results(task) } else { Vec::new() };
        let said = match talk {
            true => threads::sizes_of_tasks(self.chat.db(), &[task.to_string()]).unwrap_or_default(),
            false => HashMap::new(),
        };
        let ended_at = state.over().then(|| current.ended_at.unwrap_or(current.updated_at));
        let check = self.check(current, state, runs, &kept);
        Some(TaskRow {
            id: task.to_string(),
            title: first.title.clone(),
            project: project.map(|thread| Named { id: thread.id.clone(), title: thread.title.clone() }),
            state,
            check,
            line: self.line(current, state),
            doing: self.talk.doing_of(current).filter(|_| talk && state == TaskState::Going),
            plan: current
                .plan
                .as_ref()
                .filter(|plan| plan.total > 0)
                .map(|plan| Steps { done: plan.done, total: plan.total }),
            marks: self.talk.marks().filter(|_| talk).and_then(|marks| marks.count(current)),
            at: ended_at.unwrap_or(current.started_at),
            started_at: first.started_at,
            ended_at,
            work: current.id.clone(),
            agent: board::leader_of_work(self.talk, current),
            timer: runs.iter().rev().find_map(|run| run.origin.timer.clone()),
            made: kept.len(),
            fresh: talk && self.news(current, state, ended_at, &kept),
            results: self.drawn(&kept[..kept.len().min(ROW_RESULTS)]),
            said: said.get(task).copied().unwrap_or_default(),
            talk,
            can: self.can(current, project, state, check),
        })
    }

    fn can(&self, current: &Work, project: Option<&Thread>, state: TaskState, check: Option<Check>) -> TaskCan {
        if !may_lead(&self.reader, project, Some(current)) {
            return TaskCan::default();
        }
        // A tool's call and a work at the screen are asked for anew where they were asked: they have nothing to go on with.
        let goes_on = matches!(current.kind.as_str(), SYSTEM | APP | FOLDER) && !current.outside;
        TaskCan {
            pause: self.talk.can_pause(current),
            // One that waits for a yes goes on by the answer alone.
            resume: current.state.paused() && !TalkLayer::keeps_a_gate(current),
            stop: self.talk.can_stop(current),
            again: goes_on && matches!(state, TaskState::Failed | TaskState::Stopped | TaskState::Unfinished),
            check: check.is_some(),
        }
    }

    /// The one line under a task's name.
    fn line(&self, work: &Work, state: TaskState) -> Option<String> {
        let entry = || work.plan.as_ref().and_then(|plan| plan.current()).map(|(_, entry)| entry.text.clone());
        let line = match state {
            TaskState::Asking => work.question.as_ref().map(super::works::Question::line),
            TaskState::Going => entry().or_else(|| self.talk.work_notes(work).step),
            TaskState::Queued => board::waits_of(work),
            TaskState::Paused => super::pause::stands_line(work).or_else(entry),
            _ => self.talk.came_to(work).map(|told| super::recent::first_phrase(&told)),
        };
        // A run stopped by an earlier version kept the state's own word as its result.
        let state_again = |line: &str| state == TaskState::Stopped && line == crate::tr!(services::stopped);
        line.map(|line| line.trim().to_string()).filter(|line| !line.is_empty() && !state_again(line))
    }
}

impl TalkLayer {
    /// Whether an agent may be changing a result now: a run of a task that made one of its versions is at it, or stands
    /// paused in the middle.
    pub fn changes_now(&self, kept: &Kept) -> bool {
        let Some(results) = self.results() else { return false };
        let made_by = results.versions(&kept.id).into_iter().filter_map(|version| version.task);
        let tasks: HashSet<String> = made_by.chain(kept.task.clone()).collect();
        tasks.iter().any(|task| self.all_live_of_task(task).iter().any(|run| !run.state.queued()))
    }

    /// «Ещё раз» (section 10): a task that failed, was stopped or left unfinished is worked on again, with the words its
    /// last run was asked. The words for the person, and the run.
    pub async fn task_again(&self, origin: Origin, task: &str) -> Result<(String, String), Refusal> {
        if !self.all_live_of_task(task).is_empty() {
            return Err(Refusal::Said(crate::tr!(works::task_goes_already)));
        }
        let last = self.works().in_task(task).pop().ok_or(Refusal::NoThing)?;
        let origin = origin.in_thread(last.origin.thread.clone()).in_task(Some(task.to_string()));
        // A work in a folder goes on in its agent's own session, from where it was cut.
        if last.kind == FOLDER {
            let said = self.act_by_button(&origin, "continue", &last.id).await?;
            let run = self.live_of_task(task).unwrap_or(last);
            return Ok((said, run.id));
        }
        let words = last.said.clone().unwrap_or_else(|| brief_of_person(&last.brief).to_string());
        let named = last.system.as_deref().filter(|system| self.agent_at_home(system).is_some());
        let more = More { named, asked: last.asked.clone(), ..More::by(Why::Tap) };
        let handed = self.go_on_in(origin.clone(), task, &words, more).await?;
        if let Some(chat) = self.chat() {
            chat.given_line(&origin, &handed.work, &handed.said, handed.began.then_some(&handed.work));
        }
        Ok((handed.said, handed.work.id))
    }

    /// «Выполнено» (section 16): what the task made is fine, whoever sees it is not asked again; or back (`passed` false):
    /// it waits again. `who`: the person's id, `by`: as the log names them. False: it made nothing that has to be
    /// looked over, or its run is not over.
    pub fn check_task(&self, task: &str, passed: bool, who: &str, by: &str) -> bool {
        let runs = self.works().in_task(task);
        let (Some(chat), Some(first)) = (self.chat(), runs.first()) else { return false };
        let made = self.results().map(|results| results.of_task(task)).unwrap_or_default();
        if runs.iter().any(|run| !run.ended()) || left_to_check(&runs, &made).is_none() {
            return false;
        }
        let kept = match passed {
            true => threads::check_task(chat.db(), task, who, crate::utils::time::now_ms()),
            false => threads::uncheck_task(chat.db(), task),
        };
        if let Err(error) = kept {
            tracing::warn!(target: "talk", "the check of task {task} is not kept: {error}");
            return false;
        }
        if passed {
            // Whoever says so has looked.
            chat.task_seen(task, who);
            if let Some(results) = self.results() {
                for kept in made.iter().filter(|kept| kept.shown_to(who) && !kept.seen_by(who)) {
                    results.seen(&kept.id, who);
                }
            }
        }
        let change = if passed { "checked" } else { "unchecked" };
        self.task_said(first, by, serde_json::json!({ "to": change, "change": change }));
        self.redrawn(first, change);
        if let Some(thread) = chat.thread_of_task(task) {
            chat.changed(&thread.id);
        }
        true
    }

    /// A task's name is its person's from now on: no card and no agent names it again.
    pub fn rename_task(&self, task: &str, title: &str) -> Option<Work> {
        let title = super::folder::cut_between_words(title, super::folder::TITLE_MAX);
        if title.is_empty() {
            return None;
        }
        let first = self.works().update(task, |work| work.title = title)?;
        self.redrawn(&first, "renamed");
        Some(first)
    }

    /// A task goes to another chat with its runs, its talk and its results. The files stay where they lie.
    pub fn move_task(&self, task: &str, to: &Thread, who: &str) -> bool {
        let runs = self.works().in_task(task);
        let Some(chat) = self.chat().filter(|_| !runs.is_empty()) else { return false };
        let from = chat.thread_of_task(task);
        for run in &runs {
            let moved = self.works().update(&run.id, |run| run.origin.thread = Some(to.id.clone()));
            if let Some(moved) = moved {
                // From now on it may write into the project's folder, and what is there already is not its own.
                if moved.under_way() {
                    chat.comes_to_folder(&moved, crate::utils::time::now_ms());
                }
                self.redrawn(&moved, "moved");
            }
        }
        if let Err(error) = threads::move_task(chat.db(), task, &to.id) {
            tracing::warn!(target: "talk", "the talk of task {task} is not moved: {error}");
        }
        if let Some(results) = self.results() {
            results.move_task(task, to);
        }
        self.task_said(&runs[0], who, serde_json::json!({ "to": "moved", "change": "moved", "thread": to.id }));
        for thread in from.iter().map(|thread| &thread.id).chain([&to.id]) {
            chat.changed(thread);
        }
        true
    }

    /// «Удалить» (section 2): what goes of a task is stopped, then its runs, its talk and its results go; the chat keeps
    /// the lines it had, and the files a person's folders hold stay. How many results went.
    pub async fn delete_task(&self, origin: &Origin, task: &str, who: &str) -> Result<usize, Refusal> {
        for run in self.all_live_of_task(task) {
            self.act_by_button(origin, "stop", &run.id).await?;
        }
        // A system that did not let go of its work still writes into it.
        if !self.all_live_of_task(task).is_empty() {
            return Err(Refusal::Said(crate::tr!(works::task_is_not_stopped)));
        }
        let first = self.works().in_task(task).into_iter().next().ok_or(Refusal::NoThing)?;
        self.task_said(&first, who, serde_json::json!({ "to": "deleted", "change": "deleted" }));
        Ok(self.forget_task(task))
    }

    /// Nothing of an ended task is kept here any more. How many results went.
    fn forget_task(&self, task: &str) -> usize {
        let chat = self.chat();
        let thread = chat.as_ref().and_then(|chat| chat.thread_of_task(task));
        self.works().forget_task(task);
        let gone = self.results().map(|results| results.forget_task(task)).unwrap_or_default();
        if let Some(chat) = chat {
            if let Err(error) = threads::forget_task(chat.db(), task) {
                tracing::warn!(target: "talk", "the talk of task {task} is not deleted: {error}");
            }
            if let Some(thread) = thread {
                chat.changed(&thread.id);
            }
        }
        self.reread(task);
        gone
    }

    /// A person did something with a whole task: `work.state` of its first run.
    fn task_said(&self, first: &Work, who: &str, data: serde_json::Value) {
        let Some(db) = self.works().db() else { return };
        let course = first.course.clone().unwrap_or_else(|| course::NONE.into());
        let event = Event::new(course, kinds::WORK_STATE, who, How::Said).work(first.id.clone());
        db.course().write(event.text(first.title.clone()).data(data));
    }
}
