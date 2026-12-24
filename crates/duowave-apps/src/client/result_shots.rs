//! What the app's hidden window asks while it takes a small picture of a result (docs/plans/task-threads.md, section 17;
//! `talk/result_shots.rs`; the page: panel/src/results/shot.tsx). On this computer only, and with no sign-in: the window
//! is nobody of the home.
//!
//! - `POST /api/v1/talk/shot {ticket, at}` → `{key, result, page?}`: the ticket is changed for a key once. `page`: the
//!   address of a page or a connection's window, as a person's panel gets it.
//! - `GET /api/v1/talk/shot/{key}/bytes`: the file, when the result is one.
//! - `POST /api/v1/talk/shot/{key} {height?, nothing?, why?}`: it is drawn, so many CSS px high; there is nothing to look
//!   at; neither, it could not be drawn, and `why` goes to the journal.

use std::sync::Arc;

use axum::extract::{Path, Request};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use super::result_pages::{plain_at, ResultPages};
use super::results::{address_of, aside, PageOf, RouteNeeds};
use crate::gateway::media::engine;
use crate::mcp::McpService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::talk::result_shots::Word;
use crate::talk::result_view::Views;
use crate::talk::results::{is_file, Results, PAGE, WINDOW};
use crate::talk::TalkLayer;

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/shot", post(open))
        .route("/api/v1/talk/shot/{key}", post(said))
        .route("/api/v1/talk/shot/{key}/bytes", get(bytes))
}

fn closed() -> ApiError {
    ApiError::not_found("Not Found")
}

fn store(talk: &TalkLayer, caller: &Caller) -> Result<Arc<Results>, ApiError> {
    caller.zone_at_least(Zone::Local)?;
    talk.results().cloned().ok_or_else(closed)
}

#[derive(Debug, Deserialize)]
struct Ticket {
    ticket: String,
    /// How the page reaches this gateway: its own origin.
    #[serde(default)]
    at: String,
}

async fn open(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(mcp): Uses<Arc<McpService>>,
    Uses(pages): Uses<Arc<ResultPages>>,
    caller: Caller,
    Body(body): Body<Ticket>,
) -> ApiResult<Value> {
    let results = store(&talk, &caller)?;
    let (kept, version, key) = results.shot_opened(&body.ticket).ok_or_else(closed)?;
    let view = Views::new(&talk, &results, "").at(&kept, Some(&version));
    let mut answer = json!({ "key": key, "result": view });
    if matches!(kept.kind.as_str(), PAGE | WINDOW) {
        // It is opened on this computer, wherever its folder may be opened from.
        let asked = PageOf { at: plain_at(&body.at), browser: false, home_only: true };
        answer["page"] = address_of(results, &mcp, &pages, kept, version, asked).await?;
    }
    Ok(ok(answer))
}

async fn bytes(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(key): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let results = store(&talk, &caller)?;
    let (kept, version) = results.shot_of(&key).filter(|(kept, _)| is_file(&kept.kind)).ok_or_else(closed)?;
    let place = aside(move || results.file_of(&kept, &version)).await?.ok_or_else(closed)?;
    let mut response = engine::serve_whole(&place, request).await?;
    engine::safe(response.headers_mut(), "no-store");
    Ok(response)
}

#[derive(Debug, Default, Deserialize)]
struct Said {
    height: Option<u32>,
    #[serde(default)]
    nothing: bool,
    why: Option<String>,
}

async fn said(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(key): Path<String>,
    Body(body): Body<Said>,
) -> ApiResult<Value> {
    let results = store(&talk, &caller)?;
    let word = match body.height {
        _ if body.nothing => Word::Nothing,
        Some(height) => Word::Drawn(height),
        None => Word::Failed,
    };
    if let (Word::Failed, Some((kept, _)), Some(why)) = (word, results.shot_of(&key), &body.why) {
        let why: String = why.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
        tracing::info!(target: "results", "{}: not drawn for its small picture: {why}", kept.id);
    }
    if !results.shot_said(&key, word) {
        return Err(closed());
    }
    Ok(ok(json!({ "heard": true })))
}
