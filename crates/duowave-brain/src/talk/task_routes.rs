//! The routes of «Задачи» (docs/plans/task-threads.md, section 14): the rows, a task's page, and what is done with a
//! whole task. Its talk, drawn as the chat draws its lines, is `crates/duowave-apps/src/client/tasks.rs`; pause, stop and
//! the answer to its question keep the routes they have (`/board/w-<work>/do`, `/works/<work>/do`).
//!
//! - `GET /api/v1/talk/tasks?project=&timer=&before=&limit=` → `{tasks, next?}`; `next` is the next page's `before`.
//! - `POST /api/v1/talk/tasks {text, thread?, agent?, files?, given?}`, or `{line}` of a chat → `{said, work}`: a new task.
//! - `GET /api/v1/talk/tasks/{task}` → `{row, runs, results, card, opens?}`; `card` is the board's of its last run,
//!   `opens` `{work, title}` — the run «Открыть в …» shows, by `/works/<work>/do {action: show}`.
//! - `POST …/{task}/give {line}`, `POST …/{task}/again` → `{said, work}`.
//! - `POST …/{task}/move {thread}`, `POST …/{task}/seen`, `POST …/{task}/check {passed}` («Выполнено», or back),
//!   `PATCH …/{task} {title}` → the row again.
//! - `DELETE …/{task}` → `{deleted, results}`.
//! - `GET /api/v1/talk/works/{work}/row` → the row of a run's task: read at `work.doing` (doing.rs), nothing else.
//! - `GET /api/v1/talk/works/{work}/path` → the path of a screen run, whole (`path.rs`, docs/plans/screen-path.md).
//!
//! **Rights**: a task a person does not see reads as not there. Saying something to it needs what saying it in its chat
//! does; its name, its chat and its end are whoever's may lead it (`board_routes::may_lead`).

use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::board_routes::{self, may_lead, reader_of, signed_in};
use super::chat::{owner_of, who_did, Chat};
use super::result_view::ResultView;
use super::routes::typed;
use super::tasks::{Asked, Page, Run, TaskRow, Tasks, Whole};
use super::threads::ThreadKind;
use super::work_tools::Refusal;
use super::works::Work;
use super::{Parts, TalkLayer};
use crate::core::identity::permissions::use_of;
use crate::core::identity::Principal;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::skills::capabilities::CapabilityName;

crate::route_needs!(Parts, Arc<TalkLayer>, Arc<Chat>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/tasks", get(list).post(begin))
        .route("/api/v1/talk/tasks/{task}", get(one).patch(rename).delete(remove))
        .route("/api/v1/talk/tasks/{task}/give", post(give))
        .route("/api/v1/talk/tasks/{task}/again", post(again))
        .route("/api/v1/talk/tasks/{task}/move", post(move_to))
        .route("/api/v1/talk/tasks/{task}/seen", post(seen))
        .route("/api/v1/talk/tasks/{task}/check", post(check))
        .route("/api/v1/talk/works/{work}/row", get(row))
        .route("/api/v1/talk/works/{work}/path", get(path))
}

/// The rows of a page when none are asked for.
const PAGE: usize = 40;

#[derive(Debug, Default, Deserialize)]
struct Wanted {
    project: Option<String>,
    timer: Option<String>,
    before: Option<u64>,
    limit: Option<usize>,
}

/// A task's page.
#[derive(Serialize)]
struct Task {
    row: TaskRow,
    runs: Vec<Run>,
    results: Vec<ResultView>,
    card: board_routes::Card,
    /// «Открыть в …» in its head, for whoever may press it.
    #[serde(skip_serializing_if = "Option::is_none")]
    opens: Option<Opens>,
}

/// The run of a task its program shows in its own window, and the program's name.
#[derive(Debug, Serialize)]
pub(super) struct Opens {
    pub work: String,
    pub title: String,
}

/// The task's session by hand, whatever ran in the task after it; none — its newest run a program opens.
pub(super) fn opens_of(talk: &TalkLayer, runs: &[Work]) -> Option<Opens> {
    let of = |run: &Work| {
        let title = talk.executor(&run.executor)?.opens(run)?;
        Some(Opens { work: run.id.clone(), title })
    };
    let shown = || runs.iter().rev().filter(|run| !run.removed());
    shown().filter(|run| run.outside).find_map(of).or_else(|| shown().find_map(of))
}

/// What an act said, and the run it is about.
#[derive(Debug, Serialize)]
struct Said {
    said: String,
    work: String,
}

fn no_such_task() -> ApiError {
    ApiError::not_found(crate::tr!(services::there_is_no_such))
}

fn tasks_of<'a>(talk: &'a TalkLayer, principal: &'a Principal) -> Result<Tasks<'a>, ApiError> {
    Tasks::new(talk, principal).ok_or_else(|| ApiError::conflict(crate::tr!(works::chat_is_not)))
}

fn whole(talk: &TalkLayer, principal: &Principal, task: &str) -> Result<Whole, ApiError> {
    tasks_of(talk, principal)?.one(task).ok_or_else(no_such_task)
}

/// A task this person may rename, move and delete.
fn led(talk: &TalkLayer, principal: &Principal, task: &str) -> Result<Whole, ApiError> {
    let whole = whole(talk, principal, task)?;
    let thread = talk.chat().and_then(|chat| chat.thread_of_task(task));
    let project = thread.filter(|thread| thread.kind == ThreadKind::Project);
    if !may_lead(&reader_of(principal), project.as_ref(), Some(&whole.current)) {
        return Err(ApiError::forbidden(crate::tr!(works::only_one_who)));
    }
    Ok(whole)
}

/// A refusal in the words the person reads.
fn refused(talk: &TalkLayer, refusal: &Refusal) -> ApiError {
    ApiError::conflict(refusal.for_person(super::pack::of(talk.lang(crate::core::origin::COMPUTER))))
}

async fn list(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Query(wanted): Query<Wanted>,
) -> ApiResult<Page> {
    let principal = signed_in(&caller)?;
    let given = |text: Option<String>| text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
    let project = match given(wanted.project) {
        Some(project) => Some(chat.own_project(&principal, &project)?.id),
        None => None,
    };
    let asked =
        Asked { project, timer: given(wanted.timer), before: wanted.before, limit: wanted.limit.unwrap_or(PAGE) };
    Ok(ok(tasks_of(&talk, &principal)?.page(&asked)))
}

/// The row of a run's task, as the list has it.
async fn row(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(work): Path<String>) -> ApiResult<TaskRow> {
    let principal = signed_in(&caller)?;
    let run = talk.works().get(&work).ok_or_else(no_such_task)?;
    Ok(ok(whole(&talk, &principal, &run.task)?.row))
}

/// Whoever reads its task's talk sees a run's path.
async fn path(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(work): Path<String>,
) -> ApiResult<super::path::Path> {
    let principal = signed_in(&caller)?;
    let run = talk.works().get(&work).ok_or_else(no_such_task)?;
    whole(&talk, &principal, &run.task).ok().filter(|whole| whole.row.talk).ok_or_else(no_such_task)?;
    let path = super::path::whole(&talk, chat.db(), &run).ok_or_else(no_such_task)?;
    Ok(ok(chat.framed(&principal.id, path)))
}

async fn one(
    Uses(parts): Uses<Parts>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(task): Path<String>,
) -> ApiResult<Task> {
    let principal = signed_in(&caller)?;
    let mut tasks = tasks_of(&parts.talk, &principal)?;
    let Whole { row, runs, current } = tasks.one(&task).ok_or_else(no_such_task)?;
    let results = if row.talk { tasks.drawn(&tasks.results(&task)) } else { Vec::new() };
    // As `POST /works/{id}/do` lets them (routes.rs).
    let may_open = row.talk && caller.permitted(&use_of(CapabilityName::Plugins)).is_ok();
    let opens = may_open.then(|| opens_of(&parts.talk, &runs)).flatten();
    let runs = tasks.runs(&runs);
    let card = board_routes::card_of_run(&parts, &chat, &caller, &principal, current);
    Ok(ok(Task { row, runs, results, card, opens }))
}

/// A new task: the words with the chat, the agent and the files chosen for them («Поручить задачу»), or a line of a chat
/// whose phrase it is («Сделать задачей»).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Begin {
    line: Option<i64>,
    text: String,
    thread: Option<String>,
    agent: Option<String>,
    files: Vec<String>,
    /// The files of a closed home folder given to the model in the cloud, as in a message.
    given: Vec<String>,
}

/// A task's words at most.
const TASK_CHARS: usize = 4_000;

async fn begin(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Body(body): Body<Begin>,
) -> ApiResult<Said> {
    let principal = signed_in(&caller)?;
    if let Some(line) = body.line {
        let begun = talk.task_of_line(typed(&caller), &principal, line);
        let (said, work) = begun.map_err(|refusal| refused(&talk, &refusal))?;
        return Ok(ok(Said { said, work }));
    }
    let text: String = body.text.trim().chars().take(TASK_CHARS).collect();
    if text.is_empty() {
        return Err(ApiError::field("text", crate::tr!(works::write_what_to)));
    }
    let thread = chat.thread_for(&principal, body.thread.as_deref())?;
    let origin = typed(&caller).in_thread(Some(thread.id.clone()));
    // Before a file goes to the chat's folder: whoever may not give a task leaves nothing there.
    if let Some(words) = talk.may_not_give(&origin) {
        return Err(ApiError::forbidden(words));
    }
    let named = body.agent.as_deref().map(str::trim).filter(|agent| !agent.is_empty());
    if named.is_some_and(|named| talk.listed_agents().iter().all(|agent| agent.id != named)) {
        return Err(ApiError::field("agent", crate::tr!(works::there_is_no)));
    }
    let files = match body.files.is_empty() {
        true => Vec::new(),
        false => {
            super::attach::few_enough(&body.files)?;
            let floor = chat.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::files_cannot_be)))?;
            floor.take(&principal, &thread, &body.files, &body.given)?
        }
    };
    let begun = talk.new_task(origin, &text, named, &files);
    let (said, work) = begun.map_err(|refusal| refused(&talk, &refusal))?;
    Ok(ok(Said { said, work }))
}

#[derive(Debug, Deserialize)]
struct Line {
    line: i64,
}

async fn give(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(task): Path<String>,
    Body(body): Body<Line>,
) -> ApiResult<Said> {
    let principal = signed_in(&caller)?;
    if !whole(&talk, &principal, &task)?.row.talk {
        return Err(no_such_task());
    }
    let given = talk.give_answered(typed(&caller), &task, body.line).await;
    let (said, work) = given.map_err(|refusal| refused(&talk, &refusal))?;
    Ok(ok(Said { said, work }))
}

async fn again(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(task): Path<String>) -> ApiResult<Said> {
    let principal = signed_in(&caller)?;
    led(&talk, &principal, &task)?;
    let begun = talk.task_again(typed(&caller), &task).await;
    let (said, work) = begun.map_err(|refusal| refused(&talk, &refusal))?;
    Ok(ok(Said { said, work }))
}

async fn move_to(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(task): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<TaskRow> {
    let principal = signed_in(&caller)?;
    led(&talk, &principal, &task)?;
    // To a project they see, or to their general chat.
    let to = chat.thread_for(&principal, body.get("thread").and_then(Value::as_str))?;
    if chat.thread_of_task(&task).is_some_and(|from| from.id != to.id) {
        talk.move_task(&task, &to, &who_did(&principal));
    }
    Ok(ok(whole(&talk, &principal, &task)?.row))
}

async fn seen(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(task): Path<String>) -> ApiResult<TaskRow> {
    let principal = signed_in(&caller)?;
    Ok(ok(tasks_of(&talk, &principal)?.seen(&task).ok_or_else(no_such_task)?))
}

#[derive(Debug, Deserialize)]
struct Checked {
    passed: bool,
}

/// Pressed of a task that has nothing to look over (it went on meanwhile), it changes nothing: the row says how it is.
async fn check(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(task): Path<String>,
    Body(body): Body<Checked>,
) -> ApiResult<TaskRow> {
    let principal = signed_in(&caller)?;
    if !led(&talk, &principal, &task)?.row.talk {
        return Err(no_such_task());
    }
    talk.check_task(&task, body.passed, &owner_of(&principal), &who_did(&principal));
    Ok(ok(whole(&talk, &principal, &task)?.row))
}

async fn rename(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(task): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<TaskRow> {
    let principal = signed_in(&caller)?;
    led(&talk, &principal, &task)?;
    let title = body.get("title").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    talk.rename_task(&task, title).ok_or_else(|| ApiError::field("title", crate::tr!(works::name_the_task)))?;
    Ok(ok(whole(&talk, &principal, &task)?.row))
}

async fn remove(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Path(task): Path<String>) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    led(&talk, &principal, &task)?;
    let gone = talk.delete_task(&typed(&caller), &task, &who_did(&principal)).await;
    let results = gone.map_err(|refusal| refused(&talk, &refusal))?;
    Ok(ok(json!({ "deleted": true, "results": results })))
}
