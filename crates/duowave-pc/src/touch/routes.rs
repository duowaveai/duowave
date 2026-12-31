//! «Управление экраном»'s routes (docs/plans/touch.md, «API страницы»), for its settings page — only for a caller on
//! this computer (`Local` zone) with the settings right: the screen, the model and the rights are its own.
//!
//! - `GET /api/v1/touch` — the flag, the machine, the install's phase and step, the permissions, the thinking model, the
//!   work that acts;
//! - `PUT /api/v1/touch` — `{on?, key?, tightOk?, stations?, phones?, sleepMinutes?, listenOn?, aloud?}` (0 — the model never
//!   sleeps; `listenOn` and `aloud`: docs/plans/continuous-talk.md, А2 and А5);
//! - `POST /api/v1/touch/check` — «Проверить снова»: the machine is read again;
//! - `POST /api/v1/touch/install`, `/cancel`, `/retry` — «Скачать», «Отменить», «Повторить»;
//! - `DELETE /api/v1/touch/model` — «Удалить модель»;
//! - `POST /api/v1/touch/permission` — `{screen}`: the system's question, and System Settings' pane with the guide
//!   window beside it (the panel asks by `/api/v1/permissions`, an older one by this);
//! - `GET|PUT /api/v1/touch/rights` — «Что можно на экране»;
//! - `GET|PUT /api/v1/touch/notes` — the person's notes for apps (docs/plans/touch-ux.md, item 10);
//! - `POST /api/v1/touch/command` — `{text}`: a command typed on the page, as the key's;
//! - `POST /api/v1/touch/try` — `{text}`: the same planned once and drawn on the screen, nothing pressed;
//! - `POST /api/v1/touch/stop` — the work that acts stops;
//! - `POST /api/v1/touch/listen` — «Управлять голосом» (docs/plans/touch-voice.md): the computer's microphone opens, and
//!   every phrase goes to the screen until a minute of quiet, «хватит» or `DELETE /api/v1/touch/listen`.

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::{notes, rights, RouteNeeds, TouchService, TouchView};
use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::permissions::{self, Item};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/touch", get(read).put(write))
        .route("/api/v1/touch/check", post(check))
        .route("/api/v1/touch/install", post(install))
        .route("/api/v1/touch/cancel", post(cancel))
        .route("/api/v1/touch/retry", post(retry))
        .route("/api/v1/touch/model", axum::routing::delete(remove))
        .route("/api/v1/touch/permission", post(permission))
        .route("/api/v1/touch/rights", get(read_rights).put(write_rights))
        .route("/api/v1/touch/notes", get(read_notes).put(write_notes))
        .route("/api/v1/touch/command", post(command))
        .route("/api/v1/touch/try", post(try_command))
        .route("/api/v1/touch/stop", post(stop))
        .route("/api/v1/touch/listen", post(listen).delete(listen_end))
}

/// Only the person at this computer, with the settings right.
fn here(caller: &Caller) -> Result<(), ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    caller.zone_at_least(Zone::Local)
}

async fn read(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    Ok(ok(service.view().await))
}

async fn write(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(body): Body<serde_json::Value>,
) -> ApiResult<TouchView> {
    here(&caller)?;
    service.set_settings(&body, caller.actor())?;
    Ok(ok(service.view().await))
}

async fn check(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    service.machine(true).await;
    Ok(ok(service.view().await))
}

async fn install(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    if !service.settings().on {
        return Err(ApiError::conflict(crate::tr!(touch::screen_control_is_off)));
    }
    service.install().await.map_err(ApiError::conflict)?;
    Ok(ok(service.view().await))
}

async fn cancel(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    service.cancel_install();
    Ok(ok(service.view().await))
}

async fn retry(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    service.retry();
    Ok(ok(service.view().await))
}

async fn remove(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    service.remove().await.map_err(ApiError::conflict)?;
    Ok(ok(service.view().await))
}

#[derive(Debug, Deserialize)]
struct PermissionInput {
    /// «Запись экрана»; else «Универсальный доступ».
    #[serde(default)]
    screen: bool,
}

async fn permission(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(input): Body<PermissionInput>,
) -> ApiResult<TouchView> {
    here(&caller)?;
    let item = if input.screen { Item::ScreenRecording } else { Item::Accessibility };
    permissions::ask_and_open(item).map_err(ApiError::conflict)?;
    Ok(ok(service.view().await))
}

async fn read_rights(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<rights::RightsView> {
    here(&caller)?;
    Ok(ok(rights::view(service.rights())))
}

async fn write_rights(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(body): Body<serde_json::Value>,
) -> ApiResult<rights::RightsView> {
    here(&caller)?;
    Ok(ok(service.set_rights(&body, caller.actor())?))
}

async fn read_notes(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<notes::TouchNotes> {
    here(&caller)?;
    Ok(ok(service.notes()))
}

async fn write_notes(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(body): Body<serde_json::Value>,
) -> ApiResult<notes::TouchNotes> {
    here(&caller)?;
    Ok(ok(service.set_notes(&body, caller.actor())?))
}

#[derive(Debug, Deserialize)]
struct CommandInput {
    text: String,
    /// The window of first steps' try: an instant command made on the app behind DuoWave, which steps aside for it.
    #[serde(default)]
    aside: bool,
}

/// A command's start: what DuoWave says, and the work.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Begun {
    said: String,
    work: String,
}

async fn command(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(input): Body<CommandInput>,
) -> ApiResult<Begun> {
    here(&caller)?;
    let person = caller.principal().map(|principal| principal.id.clone());
    let mut origin = crate::talk::Origin::computer(crate::talk::Activator::Text).by(person);
    // Typed, it is answered in its own language, as the chat answers a typed phrase.
    origin.language = Some(crate::locale::of_phrase(None, None, &input.text));
    if input.aside {
        service.setup_try(origin, &input.text).await.map_err(ApiError::conflict)?;
        return Ok(ok(Begun { said: String::new(), work: String::new() }));
    }
    let (said, work) = service.command(origin, &input.text).await.map_err(ApiError::conflict)?;
    Ok(ok(Begun { said, work }))
}

/// «Попробовать без нажатий»: a command planned once and drawn, nothing pressed.
async fn try_command(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Body(input): Body<CommandInput>,
) -> ApiResult<Begun> {
    here(&caller)?;
    let person = caller.principal().map(|principal| principal.id.clone());
    let mut origin = crate::talk::Origin::computer(crate::talk::Activator::Text).by(person);
    origin.language = Some(crate::locale::of_phrase(None, None, &input.text));
    let (said, work) = service.try_command(origin, &input.text).map_err(ApiError::conflict)?;
    Ok(ok(Begun { said, work }))
}

async fn stop(caller: Caller, Uses(service): Uses<Arc<TouchService>>) -> ApiResult<TouchView> {
    here(&caller)?;
    // The island's «Стоп» and the page's: a button (fix 27).
    service.stop_acting(crate::talk::acts::ActBy::Button);
    Ok(ok(service.view().await))
}

/// «Управлять голосом»: the voice channel's session for this part. Refused while the screen cannot be acted on, or
/// without the computer's own ear.
async fn listen(
    caller: Caller,
    Uses(service): Uses<Arc<TouchService>>,
    Uses(voice): Uses<duowave_ears::channel::routes::VoiceHandle>,
) -> ApiResult<serde_json::Value> {
    here(&caller)?;
    service.ready_to_act(&super::page_lang()).map_err(ApiError::conflict)?;
    let voice = voice.0.ok_or_else(|| ApiError::conflict(crate::tr!(touch::this_computer_s)))?;
    voice.session(crate::talk::touch::PART);
    Ok(ok(serde_json::json!({ "listening": true })))
}

/// «Хватит»: the session ends; a command already said goes on.
async fn listen_end(
    caller: Caller,
    Uses(voice): Uses<duowave_ears::channel::routes::VoiceHandle>,
) -> ApiResult<serde_json::Value> {
    here(&caller)?;
    if let Some(voice) = voice.0 {
        voice.end_session();
    }
    Ok(ok(serde_json::json!({ "listening": false })))
}
