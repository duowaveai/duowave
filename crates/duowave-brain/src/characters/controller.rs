//! `/api/v1/characters`: the characters for the panel — whoever sees the station sees them; choosing one is
//! `persona.edit`, and its voice besides `models.manage`. Installing and removing a character is its package's
//! (`/api/v1/packages`).
//!
//! `/api/v1/character/look`: how whoever answers looks (look.rs), and its pictures. They are under `/api/v1/` because a
//! phone away from home takes files from there only.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;

use super::look::Set;
use super::{CharactersView, ChooseAnswer, ChooseBody};
use crate::characters::CharactersService;
use crate::core::identity::permissions::{MODELS_MANAGE, PERSONA_EDIT, STATION_VIEW};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};

pub fn routes<S: crate::characters::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/characters", get(view))
        .route("/api/v1/characters/{id}/choose", post(choose))
        .route("/api/v1/character/look", get(look))
        .route("/api/v1/character/look/file/{name}", get(look_file))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

async fn view(Uses(characters): Uses<Arc<CharactersService>>, caller: Caller) -> ApiResult<CharactersView> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(characters.view().await?))
}

#[derive(Debug, Default, serde::Deserialize)]
struct Asked {
    /// A device: its room's character, when the room has its own.
    #[serde(default)]
    place: Option<String>,
    /// This character, chosen or not.
    #[serde(default)]
    character: Option<String>,
    #[serde(default)]
    set: Set,
    /// The `rev` the client has: 304 when it is the same still.
    #[serde(default)]
    rev: Option<String>,
}

async fn look(
    Uses(characters): Uses<Arc<CharactersService>>,
    caller: Caller,
    Query(asked): Query<Asked>,
) -> Result<Response, ApiError> {
    caller.permitted(STATION_VIEW)?;
    let look = characters.look(asked.place.as_deref(), asked.character.as_deref(), asked.set)?;
    if asked.rev.is_some_and(|rev| rev == look.rev) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    Ok(ok(look).into_response())
}

/// A picture of a look. Its name is the hash of what is in it: a client never asks for it twice.
async fn look_file(
    Uses(characters): Uses<Arc<CharactersService>>,
    caller: Caller,
    Path(name): Path<String>,
) -> Result<Response, ApiError> {
    caller.permitted(STATION_VIEW)?;
    let read = tokio::task::spawn_blocking(move || characters.look_file(&name).map(|found| found.bytes()));
    let read = read.await.map_err(|error| ApiError::internal(error.to_string()))?;
    let (bytes, mime) = read.ok_or_else(|| ApiError::not_found("Not Found"))?.map_err(ApiError::internal)?;
    let mut response = bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    Ok(response)
}

/// `{tones, install, anyway, voice, word}`: the character at once; its own word with it unless `word` is false; its
/// voice unless `voice` is false — 200 with what became of it (`needs` when its engine is not here: the panel asks and
/// repeats with `install`), 428 on tight memory as for any voice (`anyway` starts it).
async fn choose(
    Uses(characters): Uses<Arc<CharactersService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ChooseBody>,
) -> ApiResult<ChooseAnswer> {
    caller.permitted(PERSONA_EDIT)?;
    let voice_allowed = caller.permitted(MODELS_MANAGE).is_ok();
    Ok(ok(characters.choose(&id, body, voice_allowed, caller.actor()).await?))
}
