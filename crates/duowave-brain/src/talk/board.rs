//! The board of «Проекты» (docs/plans/projects-board.md, §3, §7, §10, §12): every piece of work under way, a row each —
//! a project, or a task begun outside any project — with who leads it, which step it is at of how many, and what waits
//! for a yes. The routes (`crates/duowave-apps/src/client/board.rs`) draw it; this file reads it from the works and the
//! threads, counted when asked: nothing runs in the background for it.
//!
//! - **A row of a project** is a thread of kind `project`. Its current work is the first of: one that asks, one that
//!   goes, one in the queue, one paused, the last one ended (§3).
//! - **A row of a task** is its works with no project thread, of any kind but a tool's call, and not a work begun outside
//!   DuoWave nobody watches: one row for the task, however many runs it had (docs/plans/task-threads.md, section 1),
//!   and its current work is chosen as a project's. It stays while it waits in the queue, goes, asks or is paused, and
//!   after its end until the end of the next day.
//! - **The order never follows the state:** projects as the chat's list has them (by their last line), then tasks by
//!   their start. A row never moves because its work changed its state.
//! - **Seeing a row:** a project as its thread is seen; a task by who began it, or an admin; a task with no person (a
//!   station's voice, a timer) by anyone who may use the talk.

use std::collections::HashMap;

use serde::Serialize;

use super::folder::FOLDER_EXECUTOR;
use super::layer::TalkLayer;
use super::system::DUOWAVE;
use super::threads::{Thread, ThreadKind};
use super::works::{Work, WorkState, TOOL};

/// A task's row id: `w-` and the task's, its first work's id. A project's is its thread's.
pub const TASK: &str = "w-";

/// The kind of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    Project,
    Task,
}

/// The state of a row, from its current work (§3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowState {
    /// The current work's question waits.
    Asking,
    Working,
    /// It waits its turn, the computer, or its time.
    Queued,
    Paused,
    /// It ended well.
    Done,
    /// It failed, was left unfinished or was cut off.
    Failed,
    /// A person stopped it.
    Stopped,
    /// A project with no work.
    Quiet,
}

/// Who leads a row's works (§7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leader {
    /// `agent:<id>`, `system:<id>`, `person:<id>`.
    pub id: String,
    /// `agent`, `system`, `person`.
    pub kind: &'static str,
    pub title: String,
    /// The system's id, for its mark (`claude-code`, `duowave`); a person's initial for a person.
    pub mark: String,
    /// Where one of the home's agents stands (`ListedAgent::kind`): a screen names the home's own in its own language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<&'static str>,
}

/// One row of the board.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub kind: RowKind,
    pub title: String,
    /// The line under the title: the plan's `sub`, else the project's own, else a timer's rhythm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    pub state: RowState,
    /// The current work's plan counted: done of total. None — no plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
    /// The current work, by id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    /// Why it waits, in words: in the queue «Начнётся в 18:52», «Ждёт компьютер»; a ready thing «Ждёт ключа».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waits: Option<String>,
    /// Who answers its question, by name, when that is not the one who reads (§10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<String>,
    /// The one who reads may answer the question.
    pub may_answer: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<Leader>,
    /// The last line of a project's talk, for a quiet one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// Works under way besides the current one (C8).
    pub more: usize,
    /// A project of the whole home.
    pub shared: bool,
    pub archived: bool,
    /// The project is paused (its works and timers held).
    pub paused: bool,
    /// The project's thread; a task's general chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// What the order goes by: a project's last line, a task's start.
    pub at: u64,
}

/// Who reads the board: their name as works record it, whether they are an admin, whether they may use the talk.
#[derive(Debug, Clone)]
pub struct Reader {
    /// The person's id (`chat::owner_of`): a project's `made_by`, a leader `person:<id>`.
    pub id: String,
    /// The name works record as `origin.who`.
    pub name: String,
    pub admin: bool,
}

/// The works of a project, the newest first (not tools' calls).
pub fn works_of_thread(layer: &TalkLayer, thread: &str) -> Vec<Work> {
    layer
        .works
        .all(None, None)
        .into_iter()
        .filter(|work| work.kind != TOOL && work.origin.thread.as_deref() == Some(thread))
        .collect()
}

/// The work that stands for a row: one that asks, one that goes, one in the queue, one paused, the last one ended.
pub fn current<'a>(works: impl IntoIterator<Item = &'a Work> + Clone, asking: &[String]) -> Option<&'a Work> {
    let first = |wanted: fn(&Work) -> bool| works.clone().into_iter().find(|work| wanted(work));
    let asks = works.clone().into_iter().find(|work| asking.contains(&work.id));
    asks.or_else(|| first(Work::going))
        .or_else(|| first(|work| work.state.queued()))
        .or_else(|| first(|work| work.state == WorkState::Paused))
        .or_else(|| {
            works.clone().into_iter().max_by_key(|work| (work.ended_at.unwrap_or(work.updated_at), work.started_at))
        })
}

/// Under way: it goes, waits in the queue, asks or is paused.
pub fn under_way(work: &Work, asking: &[String]) -> bool {
    work.going() || work.state.queued() || work.state == WorkState::Paused || asking.contains(&work.id)
}

/// A row's state from its current work.
pub fn state_of(work: Option<&Work>, asking: &[String]) -> RowState {
    let Some(work) = work else { return RowState::Quiet };
    if asking.contains(&work.id) {
        return RowState::Asking;
    }
    match work.state {
        WorkState::Working => RowState::Working,
        WorkState::Queued => RowState::Queued,
        WorkState::Paused => RowState::Paused,
        WorkState::Ready | WorkState::Done => RowState::Done,
        WorkState::Stopped => RowState::Stopped,
        WorkState::Failed | WorkState::Unfinished | WorkState::Interrupted => RowState::Failed,
    }
}

/// The end of the day after the one `at` is in, on the home's clock: a task's row stays until then.
fn end_of_next_day(at: u64) -> u64 {
    use chrono::{Duration, TimeZone};
    let zone = super::due::zone();
    let Some(when) = zone.timestamp_millis_opt(at as i64).single() else { return at + 2 * 24 * 60 * 60_000 };
    let next = when.date_naive() + Duration::days(2);
    let midnight = next.and_hms_opt(0, 0, 0).and_then(|start| zone.from_local_datetime(&start).earliest());
    midnight.map(|at| at.timestamp_millis().max(0) as u64).unwrap_or(at + 2 * 24 * 60 * 60_000)
}

/// A work that is a task of the board: no project thread, not a tool's call, not a work begun outside that nobody
/// watches; under way, ended no earlier than the day before, or with its own timer on (`watched`, §9).
pub fn is_task(work: &Work, projects: &[String], asking: &[String], watched: &[String], now: u64) -> bool {
    if work.kind == TOOL || work.quiet() {
        return false;
    }
    if work.origin.thread.as_deref().is_some_and(|thread| projects.iter().any(|project| project == thread)) {
        return false;
    }
    if under_way(work, asking) || watched.contains(&work.id) {
        return true;
    }
    work.ended_at.is_some_and(|ended| now < end_of_next_day(ended))
}

/// Who may see a task: who began it, an admin, anyone for a task with no person.
pub fn sees_task(work: &Work, reader: &Reader) -> bool {
    reader.admin || work.origin.who.as_deref().is_none_or(|who| who == reader.name || who == reader.id)
}

/// The words of a work waiting in the queue: its time, else the computer or its turn; of one paused by no person, when
/// it goes on.
pub fn waits_of(work: &Work) -> Option<String> {
    // A ready thing whose keys or fields come before its yes (talk/ready.rs, `ready_ask`).
    if let Some(fill) = work.question.as_ref().and_then(|question| question.fill.as_ref()) {
        return Some(if fill.keys { crate::tr!(works::waits_for_key) } else { crate::tr!(works::waits_for_settings) });
    }
    if !work.state.queued() {
        return super::pause::stands_line(work);
    }
    super::due::waits_line(work).or_else(|| Some(crate::tr!(works::in_queue)))
}

/// A leader as the row and the chips show it. `agent:<id>` and `system:<id>` are a system's; `person:<id>` a person's.
pub fn leader_of(layer: &TalkLayer, id: &str, people: &dyn Fn(&str) -> Option<String>) -> Option<Leader> {
    let (kind, key) = id.split_once(':')?;
    match kind {
        "person" => {
            let title = people(key)?;
            let mark = title.chars().next().map(|letter| letter.to_uppercase().collect()).unwrap_or_default();
            Some(Leader { id: id.to_string(), kind: "person", title, mark, place: None })
        }
        "agent" | "system" => {
            let title = layer.systems().map(|systems| systems.title_of(key)).unwrap_or_else(|| key.to_string());
            Some(Leader {
                id: id.to_string(),
                kind: if kind == "agent" { "agent" } else { "system" },
                title,
                mark: key.to_string(),
                place: layer.agent_at_home(key).map(|agent| agent.kind),
            })
        }
        _ => None,
    }
}

/// The leader of a work: its system (an agent or a work system); of a work our own system does in a folder, the coding
/// agent at it, else our system; else the executor's own.
pub fn leader_of_work(layer: &TalkLayer, work: &Work) -> Leader {
    if work.system.is_none() && work.executor == FOLDER_EXECUTOR {
        let at_it = || layer.folders()?.port()?.agent_of(work.target.as_deref()?);
        let (mark, title) = at_it().unwrap_or_else(|| (DUOWAVE.into(), "DuoWave".into()));
        return Leader { id: format!("system:{mark}"), kind: "system", title, mark, place: None };
    }
    let system = work.system.clone().unwrap_or_else(|| work.executor.clone());
    let title = layer.systems().map(|systems| systems.title_of(&system)).unwrap_or_else(|| system.clone());
    let agent = layer.agent_at_home(&system);
    let kind = if agent.is_some() { "agent" } else { "system" };
    Leader { id: format!("{kind}:{system}"), kind, title, mark: system, place: agent.map(|agent| agent.kind) }
}

/// The rows a person sees: their projects and the home's, then their tasks; archived projects last, marked.
pub fn rows(
    layer: &TalkLayer,
    reader: &Reader,
    threads: Vec<Thread>,
    people: &dyn Fn(&str) -> Option<String>,
) -> Vec<Row> {
    layer.settle();
    let asking: Vec<String> = layer.waiting().into_iter().map(|work| work.id).collect();
    let now = crate::utils::time::now_ms();
    let projects: Vec<Thread> = threads.into_iter().filter(|thread| thread.kind == ThreadKind::Project).collect();
    let project_ids: Vec<String> = projects.iter().map(|thread| thread.id.clone()).collect();
    let all = layer.works.all(None, None);
    let mut rows: Vec<Row> = projects
        .iter()
        .map(|thread| {
            let works: Vec<Work> = all
                .iter()
                .filter(|work| work.kind != TOOL && work.origin.thread.as_deref() == Some(thread.id.as_str()))
                .cloned()
                .collect();
            project_row(layer, reader, thread, &works, &asking, people)
        })
        .collect();
    rows.sort_by_key(|row| (row.archived, std::cmp::Reverse(row.at)));
    let watched = layer.watched_tasks();
    let mut runs: HashMap<&str, Vec<Work>> = HashMap::new();
    for work in all.iter().filter(|work| work.kind != TOOL && sees_task(work, reader)) {
        runs.entry(&work.task).or_default().push(work.clone());
    }
    let mut tasks: Vec<Row> = runs
        .into_values()
        .filter(|runs| runs.iter().any(|work| is_task(work, &project_ids, &asking, &watched, now)))
        .filter_map(|runs| Some(task_row(layer, reader, current(&runs, &asking)?, &asking)))
        .collect();
    tasks.sort_by_key(|row| std::cmp::Reverse(row.at));
    rows.extend(tasks);
    rows
}

/// A project's row.
pub fn project_row(
    layer: &TalkLayer,
    reader: &Reader,
    thread: &Thread,
    works: &[Work],
    asking: &[String],
    people: &dyn Fn(&str) -> Option<String>,
) -> Row {
    let current = current(works, asking);
    let state = state_of(current, asking);
    let plan = current.and_then(|work| work.plan.as_ref());
    let more = works.iter().filter(|work| under_way(work, asking)).count().saturating_sub(1);
    let leader = thread
        .leader
        .as_deref()
        .and_then(|leader| leader_of(layer, leader, people))
        .or_else(|| current.map(|work| leader_of_work(layer, work)));
    let (answers, may_answer) = answering(layer, reader, thread, current, people);
    let last = (state == RowState::Quiet)
        .then(|| layer.chat().and_then(|chat| super::threads::last_line(chat.db(), &thread.id).ok().flatten()))
        .flatten()
        .map(|line| line.text.chars().take(80).collect::<String>())
        .filter(|text| !text.is_empty());
    Row {
        id: thread.id.clone(),
        kind: RowKind::Project,
        title: thread.title.clone(),
        sub: plan.and_then(|plan| plan.sub.clone()).or_else(|| thread.sub.clone()).or_else(|| rhythm_of(layer, thread)),
        state: if thread.paused_at.is_some() && state != RowState::Asking { RowState::Paused } else { state },
        done: plan.map(|plan| plan.done),
        total: plan.map(|plan| plan.total),
        work: current.map(|work| work.id.clone()),
        waits: current.and_then(waits_of),
        answers,
        may_answer,
        leader,
        last,
        more,
        shared: thread.shared(),
        archived: thread.archived,
        paused: thread.paused_at.is_some(),
        thread: Some(thread.id.clone()),
        at: thread.updated_at,
    }
}

/// The row of a task by its current work.
pub fn task_row(layer: &TalkLayer, reader: &Reader, work: &Work, asking: &[String]) -> Row {
    let plan = work.plan.as_ref();
    let state = state_of(Some(work), asking);
    let may_answer = state == RowState::Asking && (reader.admin || sees_task(work, reader));
    Row {
        id: format!("{TASK}{}", work.task),
        kind: RowKind::Task,
        title: layer.works.name_of_task(work),
        sub: plan.and_then(|plan| plan.sub.clone()),
        state,
        done: plan.map(|plan| plan.done),
        total: plan.map(|plan| plan.total),
        work: Some(work.id.clone()),
        waits: waits_of(work),
        answers: None,
        may_answer,
        leader: Some(leader_of_work(layer, work)),
        last: None,
        more: 0,
        shared: false,
        archived: false,
        paused: false,
        thread: work.origin.thread.clone(),
        at: work.started_at,
    }
}

/// Who answers the current work's question (§10): the leader when a person, else the one who began the work; an admin
/// always may. The name to show to the rest, and whether the reader may answer.
pub fn answering(
    layer: &TalkLayer,
    reader: &Reader,
    thread: &Thread,
    current: Option<&Work>,
    people: &dyn Fn(&str) -> Option<String>,
) -> (Option<String>, bool) {
    let Some(work) = current else { return (None, false) };
    let _ = layer;
    let leader = thread.leader.as_deref().and_then(|leader| leader.strip_prefix("person:"));
    if let Some(person) = leader {
        let mine = person == reader.id;
        let name = people(person).unwrap_or_else(|| person.to_string());
        return ((!mine).then_some(name), mine || reader.admin);
    }
    let starter = work.origin.who.as_deref();
    let mine = starter.is_none_or(|who| who == reader.name || who == reader.id);
    let shown =
        (!mine && thread.shared()).then(|| starter.unwrap_or_default().to_string()).filter(|name| !name.is_empty());
    (shown, mine || reader.admin)
}

/// The rhythm of a project's `every` timer, as its title says it: «Каждый день в 8:00» (§9). None — no such timer.
pub fn rhythm_of(layer: &TalkLayer, thread: &Thread) -> Option<String> {
    layer.thread_rhythm(&thread.id)
}

/// The work a task's row id names; none: it is a project's.
pub fn task_work(row: &str) -> Option<&str> {
    row.strip_prefix(TASK).filter(|id| !id.is_empty())
}

/// The work a row's id stands for: a task's id for its current work, a later run's for that run.
pub fn work_of_row(layer: &TalkLayer, id: &str, asking: &[String]) -> Option<Work> {
    let work = layer.works.get(id)?;
    if work.task != work.id {
        return Some(work);
    }
    current(&layer.works.in_task(&work.task), asking).cloned()
}

impl TalkLayer {
    /// The project folder a work keeps what it makes in (decision 10): the name of `Projects/<name>`, whose `output`
    /// takes its cards' files. None — a task, or a project with no folder.
    pub fn output_of(&self, work: &str) -> Option<String> {
        let work = self.works.get(work)?;
        let thread = work.origin.thread.as_deref()?;
        let chat = self.chat()?;
        let thread = super::threads::thread(chat.db(), thread).ok().flatten()?;
        if thread.kind != ThreadKind::Project {
            return None;
        }
        thread.folder_name()
    }

    /// The folder a work's task has for itself in the home folder's `Agent`; none — it is in a project, whose folder it
    /// writes to.
    pub(super) fn own_folder_of(&self, work: &Work) -> Option<String> {
        if self.project_of(work).is_some() {
            return None;
        }
        let name = super::folder_names::of_task(&self.works.name_of_task(work), &work.task);
        super::threads::folder_of_task(self.works.db()?, &work.task, &name).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_days_end_is_after_a_day_and_within_two() {
        let at = 1_765_360_000_000;
        let end = end_of_next_day(at);
        assert!(end > at + 24 * 60 * 60_000 && end <= at + 2 * 24 * 60 * 60_000, "{at} → {end}");
    }

    #[test]
    fn a_task_row_id_is_its_works() {
        assert_eq!(task_work("w-42"), Some("42"));
        assert_eq!(task_work("t-abc"), None);
        assert_eq!(task_work("w-"), None);
    }
}
