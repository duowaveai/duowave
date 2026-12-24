//! `/api/v1/characters`: the characters for the panel — whoever sees the station sees them; choosing one is
//! `persona.edit`, and its voice besides `models.manage`. Installing and removing a character is its package's
//! (`/api/v1/packages`).

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path};
use axum::routing::{get, post};
use axum::Router;

use super::{CharactersView, ChooseAnswer, ChooseBody};
use crate::characters::CharactersService;
use crate::core::identity::permissions::{MODELS_MANAGE, PERSONA_EDIT, STATION_VIEW};
use crate::platform::http::{ok, ApiResult, Body, Caller, Uses};

pub fn routes<S: crate::characters::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/characters", get(view))
        .route("/api/v1/characters/{id}/choose", post(choose))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

async fn view(Uses(characters): Uses<Arc<CharactersService>>, caller: Caller) -> ApiResult<CharactersView> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(characters.view().await?))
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
