//! The panel's routes of the built-in agent (docs/plans/own-agent/home-agent.md, stage 1): its state and progress,
//! «Включить агента на этом компьютере», «Выключить», «Повторить», «Удалить». Reading takes the right to set up connections;
//! changing it, also the right to manage people (as connecting an agent does).
//!
//! What the computer lacks for it (setup.rs) comes with the state, `setup`; a step that the system has an installer for
//! is begun by `POST /api/v1/own-agent/setup {"step": id}`.
//!
//! Its page «Агент» (docs/plans/one-interface.md, stage 10) reads, with the same right: its machine's memory and disk
//! (`GET /api/v1/own-agent/machine`), the end of its logs (`GET /api/v1/own-agent/log?kind=net|console&lines=N`) and
//! what it may do (`GET /api/v1/own-agent/rights`); changing that (`PUT`) takes the right to change the agent.
//!
//! Its box (docs/plans/own-agent/light-box-build.md, stage 3): `PUT /api/v1/own-agent/box {"box": "light"}` changes the
//! machine, `DELETE /api/v1/own-agent?box=<id>` removes one box's files (without `box`, the whole agent).

use std::sync::Arc;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::{LogKind, MachineView, OwnAgent, OwnAgentStatus, RightsView};
use crate::core::identity::permissions::{CONNECTORS_MANAGE, USERS_MANAGE};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};

/// Lines of a log when the panel names no number, and the most it gets.
const LOG_LINES: usize = 200;
const LOG_LINES_MAX: usize = 1000;

pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<OwnAgent>>,
{
    Router::new()
        .route("/api/v1/own-agent", get(status).delete(remove))
        .route("/api/v1/own-agent/box", put(choose))
        .route("/api/v1/own-agent/on", post(turn_on))
        .route("/api/v1/own-agent/off", post(turn_off))
        .route("/api/v1/own-agent/retry", post(retry))
        .route("/api/v1/own-agent/setup", post(set_up))
        .route("/api/v1/own-agent/machine", get(machine))
        .route("/api/v1/own-agent/log", get(log))
        .route("/api/v1/own-agent/rights", get(rights).put(set_rights))
}

/// «Что ему можно» (rights.rs): `{sites, commands, purchases, homeNetwork, hosts, asked}`.
async fn rights(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<RightsView> {
    caller.permitted(CONNECTORS_MANAGE)?;
    Ok(ok(agent.rights()))
}

/// A part of the rights — any of `sites`, `commands`, `purchases`, `homeNetwork` (`allow`, `ask`, `never`) and `hosts`
/// (the whole list) —; the answer is the whole.
async fn set_rights(
    Uses(agent): Uses<Arc<OwnAgent>>,
    caller: Caller,
    Body(body): Body<serde_json::Value>,
) -> ApiResult<RightsView> {
    may_change(&caller)?;
    // What the agent may do without asking is given only from home (docs/plans/self-host.md, stage 1): a session
    // taken outside could not hand itself the dangerous yes it may not give.
    caller.zone_at_least(crate::platform::http::Zone::Home)?;
    Ok(ok(agent.set_rights(&body, caller.actor())?))
}

async fn machine(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<MachineView> {
    caller.permitted(CONNECTORS_MANAGE)?;
    Ok(ok(agent.machine().await))
}

#[derive(Debug, Deserialize)]
struct LogQuery {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    lines: Option<String>,
}

#[derive(Debug, Serialize)]
struct LogLines {
    lines: Vec<String>,
}

/// How many lines: the panel's number within the bounds, or the default.
fn lines_of(given: Option<&str>) -> Result<usize, ApiError> {
    match given.map(str::trim).filter(|given| !given.is_empty()) {
        None => Ok(LOG_LINES),
        Some(given) => given
            .parse::<usize>()
            .map(|lines| lines.clamp(1, LOG_LINES_MAX))
            .map_err(|_| ApiError::bad_request(crate::tr!(own_agent::lines_how_many))),
    }
}

async fn log(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller, Query(query): Query<LogQuery>) -> ApiResult<LogLines> {
    caller.permitted(CONNECTORS_MANAGE)?;
    let kind = query
        .kind
        .as_deref()
        .and_then(LogKind::parse)
        .ok_or_else(|| ApiError::bad_request(crate::tr!(own_agent::kind_net_or)))?;
    let lines = lines_of(query.lines.as_deref())?;
    let lines = tokio::task::spawn_blocking(move || agent.log_tail(kind, lines))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(ok(LogLines { lines }))
}

async fn status(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<OwnAgentStatus> {
    caller.permitted(CONNECTORS_MANAGE)?;
    agent.looked().await;
    Ok(ok(agent.status()))
}

fn may_change(caller: &Caller) -> Result<(), ApiError> {
    caller.permitted(CONNECTORS_MANAGE)?;
    caller.permitted(USERS_MANAGE)?;
    Ok(())
}

async fn turn_on(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    agent.looked().await;
    agent.turn_on().map_err(|why| ApiError::new(StatusCode::CONFLICT, why))?;
    Ok(ok(agent.status()))
}

async fn turn_off(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    agent.turn_off();
    Ok(ok(agent.status()))
}

async fn retry(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    agent.retry();
    Ok(ok(agent.status()))
}

#[derive(Debug, Deserialize)]
struct Step {
    step: String,
}

/// A set-up step's installer begins (`OwnAgent::set_up`): it is the system's own, with the administrator's prompt.
async fn set_up(Uses(agent): Uses<Arc<OwnAgent>>, caller: Caller, Body(body): Body<Step>) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    // It puts a part of the system in: only from home, as the agent's rights.
    caller.zone_at_least(crate::platform::http::Zone::Home)?;
    agent.set_up(body.step.trim(), caller.actor())?;
    Ok(ok(agent.status()))
}

#[derive(Debug, Deserialize)]
struct Chosen {
    #[serde(rename = "box")]
    id: String,
}

/// «Какая машина»: the chosen box runs from now on (`OwnAgent::choose`).
async fn choose(
    Uses(agent): Uses<Arc<OwnAgent>>,
    caller: Caller,
    Body(chosen): Body<Chosen>,
) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    agent.choose(chosen.id.trim(), caller.actor())?;
    Ok(ok(agent.status()))
}

#[derive(Debug, Deserialize)]
struct Removal {
    /// `keep`: the agent's notes, skills and sessions stay for the next time.
    #[serde(default)]
    notes: Option<String>,
    /// One box only (boxes.rs); none — the whole agent.
    #[serde(default, rename = "box")]
    one: Option<String>,
}

async fn remove(
    Uses(agent): Uses<Arc<OwnAgent>>,
    caller: Caller,
    Query(removal): Query<Removal>,
) -> ApiResult<OwnAgentStatus> {
    may_change(&caller)?;
    let keep = removal.notes.as_deref() == Some("keep");
    let failed = |why| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, why);
    match removal.one.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => {
            let kind = super::boxes::by_id(id)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(own_agent::there_is_no_such_machine)))?;
            agent.remove_box(kind, keep).await.map_err(failed)?;
        }
        None => agent.remove(keep).await.map_err(failed)?,
    }
    Ok(ok(agent.status()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logs_lines_are_the_panels_number_within_bounds() {
        assert_eq!(lines_of(None).unwrap(), LOG_LINES);
        assert_eq!(lines_of(Some(" ")).unwrap(), LOG_LINES);
        assert_eq!(lines_of(Some("50")).unwrap(), 50);
        assert_eq!(lines_of(Some("0")).unwrap(), 1);
        assert_eq!(lines_of(Some("100000")).unwrap(), LOG_LINES_MAX);
        assert_eq!(lines_of(Some("many")).unwrap_err().status, StatusCode::BAD_REQUEST);
        assert_eq!((LogKind::parse("net"), LogKind::parse("console")), (Some(LogKind::Net), Some(LogKind::Console)));
        assert_eq!(LogKind::parse("../secrets"), None);
    }
}
