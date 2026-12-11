//! The panel's sleep: `/api/v1/sleep/…` — its hour, «Запустить сон сейчас», the nights and «Откатить ночь». Its first
//! part is the memory's reflection, so looking takes `memory.view`, and setting the hour, starting a night and
//! rolling one back take `memory.manage`.
//!
//! «Настройки → Чутьё» (stage 7 of docs/plans/agent-first-decisions.md), what the night's «Чутьё учится» found, with
//! the rights of the agent-first view beside it: looking takes `journal.view`, the rest `settings.edit`.
//!
//! - `GET /api/v1/sense/lessons` → the switches (`on`, `apply`), the examples and the threshold moves waiting and in
//!   use, each threshold with the code's value, the tuned one and its bounds, the last week's numbers.
//! - `PUT /api/v1/sense/lessons {on?, apply?}` — the night's part, and «Применять самой».
//! - `POST /api/v1/sense/lessons/accept {ids?}`, `…/reject {ids?}` — «Принять», «Отклонить» what waits: the ones
//!   named, all with none. `POST …/remove {ids}` — «Убрать» what is in use. `POST …/reset` — «Вернуть как было»: all
//!   that is in use goes. Each answers the page as it is now. A night's findings go with «Откатить ночь».

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::sense_lessons::{LessonsView, Review, SenseLessons};
use super::{Run, RunDetail, SleepView};
use crate::core::identity::permissions::{JOURNAL_VIEW, MEMORY_MANAGE, MEMORY_VIEW, SETTINGS_EDIT};
use crate::platform::http::{ok, ApiResult, Body, Caller, Uses};
use crate::settings::SettingsService;
use crate::sleep::SleepService;
use crate::storage::Db;

pub fn routes<S: crate::sleep::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/sleep", get(view).put(set))
        .route("/api/v1/sleep/run", post(run_now))
        .route("/api/v1/sleep/runs", get(runs))
        .route("/api/v1/sleep/runs/{id}", get(run))
        .route("/api/v1/sleep/runs/{id}/rollback", post(roll_back))
        .route("/api/v1/sense/lessons", get(lessons).put(set_lessons))
        .route("/api/v1/sense/lessons/accept", post(accept_lessons))
        .route("/api/v1/sense/lessons/reject", post(reject_lessons))
        .route("/api/v1/sense/lessons/remove", post(remove_lessons))
        .route("/api/v1/sense/lessons/reset", post(reset_lessons))
}

async fn view(Uses(sleep): Uses<Arc<SleepService>>, caller: Caller) -> ApiResult<SleepView> {
    caller.permitted(MEMORY_VIEW)?;
    Ok(ok(sleep.view()))
}

#[derive(Debug, Default, Deserialize)]
struct SetBody {
    /// "HH:MM" on the station's clock.
    time: Option<String>,
    /// Parts' own switches by their ids: `{"work_lessons": true}`.
    #[serde(default)]
    parts: BTreeMap<String, bool>,
}

async fn set(Uses(sleep): Uses<Arc<SleepService>>, caller: Caller, Body(body): Body<SetBody>) -> ApiResult<SleepView> {
    caller.permitted(MEMORY_MANAGE)?;
    if let Some(time) = body.time {
        sleep.set_time(&time, caller.actor())?;
    }
    for (part, on) in body.parts {
        sleep.switch(&part, on, caller.actor())?;
    }
    Ok(ok(sleep.view()))
}

#[derive(Debug, Serialize)]
struct Started {
    id: String,
}

async fn run_now(Uses(sleep): Uses<Arc<SleepService>>, caller: Caller) -> ApiResult<Started> {
    let principal = caller.permitted(MEMORY_MANAGE)?;
    Ok(ok(Started { id: sleep.run_now(principal)? }))
}

#[derive(Debug, Default, Deserialize)]
struct RunsQuery {
    limit: Option<i64>,
}

async fn runs(
    Uses(sleep): Uses<Arc<SleepService>>,
    caller: Caller,
    Query(query): Query<RunsQuery>,
) -> ApiResult<Vec<Run>> {
    caller.permitted(MEMORY_VIEW)?;
    Ok(ok(sleep.runs(query.limit.unwrap_or(30))?))
}

async fn run(Uses(sleep): Uses<Arc<SleepService>>, caller: Caller, Path(id): Path<String>) -> ApiResult<RunDetail> {
    caller.permitted(MEMORY_VIEW)?;
    Ok(ok(sleep.run(&id)?))
}

async fn roll_back(Uses(sleep): Uses<Arc<SleepService>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Run> {
    let principal = caller.permitted(MEMORY_MANAGE)?;
    Ok(ok(sleep.roll_back(&id, principal)?))
}

// ───────── «Настройки → Чутьё» ─────────

async fn lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
) -> ApiResult<LessonsView> {
    caller.permitted(JOURNAL_VIEW)?;
    Ok(ok(SenseLessons::new(settings, db).view()))
}

#[derive(Debug, Default, Deserialize)]
struct LessonsSwitches {
    on: Option<bool>,
    apply: Option<bool>,
}

async fn set_lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
    Body(body): Body<LessonsSwitches>,
) -> ApiResult<LessonsView> {
    let principal = caller.permitted(SETTINGS_EDIT)?;
    let lessons = SenseLessons::new(settings, db);
    lessons.set(body.on, body.apply, principal)?;
    Ok(ok(lessons.view()))
}

/// The findings named; none — all of them (not for «Убрать»).
#[derive(Debug, Default, Deserialize)]
struct Named {
    #[serde(default)]
    ids: Vec<String>,
}

async fn reviewed(
    settings: Arc<SettingsService>,
    db: Arc<Db>,
    caller: Caller,
    ids: Vec<String>,
    review: Review,
) -> ApiResult<LessonsView> {
    let principal = caller.permitted(SETTINGS_EDIT)?;
    let lessons = SenseLessons::new(settings, db);
    lessons.review(&ids, review, principal)?;
    Ok(ok(lessons.view()))
}

async fn accept_lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
    Body(body): Body<Named>,
) -> ApiResult<LessonsView> {
    reviewed(settings, db, caller, body.ids, Review::Accepted).await
}

async fn reject_lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
    Body(body): Body<Named>,
) -> ApiResult<LessonsView> {
    reviewed(settings, db, caller, body.ids, Review::Rejected).await
}

async fn remove_lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
    Body(body): Body<Named>,
) -> ApiResult<LessonsView> {
    reviewed(settings, db, caller, body.ids, Review::Removed).await
}

async fn reset_lessons(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
) -> ApiResult<LessonsView> {
    let principal = caller.permitted(SETTINGS_EDIT)?;
    let lessons = SenseLessons::new(settings, db);
    lessons.reset(principal)?;
    Ok(ok(lessons.view()))
}
