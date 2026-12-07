//! «Распределитель»'s API (docs/plans/always-on.md, section 6 and stage 10).
//!
//! - `POST /api/v1/dispatch/asks/{id}` with `{answer}`, `yes`, `no` or `always`: the answer to the question «Это
//!   надолго. Поручить агенту?». Whoever is signed in answers what they were asked; the home's admin, any.
//! - `GET /api/v1/dispatch/numbers?from=` → the numbers of «Чутьё»'s journal (numbers.rs) and `kinds`, the kinds of
//!   pick the full mode is for, with their modes. `from` is ms since the epoch, the last 30 days by default. For
//!   whoever may read the journal.
//! - `PUT /api/v1/dispatch/mode` with `{kind, mode}`, `careful` or `full`: the owner's switch of a kind of pick (`agent`)
//!   or of a shape the Workshop makes (`shape.desk`, `shape.app`, `shape.service`). The answer is the kind with its
//!   mode. For whoever may change the gateway's settings.
//! - The answer to a shape's question «…Делать?» says what was begun (`said`).

use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::cards::CardKind;
use super::numbers::Numbers;
use super::policy::{KindMode, Mode};
use super::Dispatch;
use crate::core::identity::permissions::{JOURNAL_VIEW, SETTINGS_EDIT};
use crate::platform::http::{ok, ApiResult, Body, Caller, Uses};
use crate::utils::time::now_ms;

/// The days the numbers count by default.
const NUMBERS_DAYS: u64 = 30;
const DAY_MS: u64 = 86_400_000;

crate::route_needs!(Arc<Dispatch>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/dispatch/asks/{id}", post(answer))
        .route("/api/v1/dispatch/numbers", get(numbers))
        .route("/api/v1/dispatch/mode", put(set_mode))
}

#[derive(Debug, Deserialize)]
struct AnswerBody {
    answer: String,
}

#[derive(Debug, Serialize)]
struct Answered {
    answer: String,
    /// A shape's question: what was begun, or why not.
    #[serde(skip_serializing_if = "Option::is_none")]
    said: Option<String>,
}

async fn answer(
    Uses(dispatch): Uses<Arc<Dispatch>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<AnswerBody>,
) -> ApiResult<Answered> {
    let principal = caller.signed_in()?;
    let answer = body.answer.trim().to_lowercase();
    let said = dispatch.answer_with(&id, &answer, principal, "")?;
    Ok(ok(Answered { answer, said }))
}

#[derive(Debug, Serialize)]
struct NumbersView {
    #[serde(flatten)]
    numbers: Numbers,
    kinds: Vec<KindMode>,
}

#[derive(Debug, Default, Deserialize)]
struct NumbersQuery {
    from: Option<u64>,
}

async fn numbers(
    Uses(dispatch): Uses<Arc<Dispatch>>,
    caller: Caller,
    Query(query): Query<NumbersQuery>,
) -> ApiResult<NumbersView> {
    caller.permitted(JOURNAL_VIEW)?;
    let from = query.from.unwrap_or_else(|| now_ms().saturating_sub(NUMBERS_DAYS * DAY_MS));
    let numbers = dispatch.numbers(from);
    let picked: Vec<CardKind> = numbers.route.iter().map(|picks| picks.kind).collect();
    Ok(ok(NumbersView { kinds: dispatch.modes(&picked), numbers }))
}

#[derive(Debug, Deserialize)]
struct ModeChange {
    kind: String,
    mode: Mode,
}

async fn set_mode(
    Uses(dispatch): Uses<Arc<Dispatch>>,
    caller: Caller,
    Body(change): Body<ModeChange>,
) -> ApiResult<KindMode> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(dispatch.set_mode(change.kind.trim(), change.mode, caller.actor())?))
}
