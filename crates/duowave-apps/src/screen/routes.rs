//! `/api/v1/screen`: the windows of the computer's screen for their own pages (panel/src/screen). A window's page reads
//! what it shows, and its buttons — «Оставить», pause, the cross — and the end of its video come back here. Only from
//! this computer: the windows are its own.
use std::sync::Arc;

use axum::extract::Path as UrlPath;
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::identity::permissions::STATION_VIEW;
use crate::core::identity::principal::PrincipalKind;
use crate::course;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::plugins::manifest::TileSize;
use crate::screen::floats::{FloatChange, Layer};
use crate::screen::Screen;

pub fn routes<S: crate::screen::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/screen", get(view))
        .route("/api/v1/screen/floats", get(floats).post(float_act))
        .route("/api/v1/screen/{id}", post(act))
}

/// Desk widgets on the screen (floats.rs): whether this panel can put one there, and which are there. Only a panel on
/// this computer can: a browser elsewhere and the phone's «Пульт» see `available: false`, and the desk offers no «На
/// экран» there. A server or a station without the DuoWave app has no screen at all.
async fn floats(Uses(screen): Uses<Arc<Screen>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    let here = caller.zone_at_least(Zone::Local).is_ok();
    let widgets = if here { screen.floats() } else { Vec::new() };
    Ok(ok(json!({ "available": here && screen.available(), "widgets": widgets })))
}

#[derive(Deserialize)]
struct FloatBody {
    /// pin, unpin, set, menu, go.
    action: String,
    /// pin, unpin: the desk widget's key.
    #[serde(default)]
    widget: String,
    #[serde(default)]
    title: String,
    /// pin: the home's centre the panel reads the widget through (its `?via=`).
    #[serde(default)]
    via: Option<String>,
    /// set, menu, unpin: the window's number.
    #[serde(default)]
    id: String,
    /// set: `top` or `desktop`.
    #[serde(default)]
    layer: Option<String>,
    /// set: «Закрепить место».
    #[serde(default)]
    locked: Option<bool>,
    /// go: the panel's place to open in the main window, `#/<section>/…`.
    #[serde(default)]
    place: String,
    /// pin: the widget's size on the desk, `small`, `wide`, `tall` or `large`; its window takes that size's box. A word
    /// this gateway does not know is no size, as from a panel that does not say.
    #[serde(default)]
    size: Option<String>,
}

/// «На экран» on the desk, the menu of a widget's window and its cross: only from this computer, as the windows are its
/// own.
async fn float_act(Uses(screen): Uses<Arc<Screen>>, caller: Caller, Body(body): Body<FloatBody>) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    caller.zone_at_least(Zone::Local)?;
    let who = || match caller.principal() {
        Some(principal) if principal.kind == PrincipalKind::User => course::person(&principal.id),
        Some(principal) if principal.kind == PrincipalKind::Household => course::HOUSEHOLD.to_string(),
        _ => course::DUOWAVE.to_string(),
    };
    match body.action.as_str() {
        "pin" => {
            let size = body.size.as_deref().and_then(TileSize::parse);
            let before = screen.floats();
            let float =
                screen.pin(&body.widget, &body.title, body.via.as_deref(), size).map_err(ApiError::bad_request)?;
            if !before.iter().any(|there| there.id == float.id) {
                screen.note(who(), "screen", &float);
            }
        }
        "unpin" => {
            for float in screen.unpin(if body.id.is_empty() { &body.widget } else { &body.id }) {
                screen.note(who(), "off_screen", &float);
            }
        }
        "set" => {
            let layer = match body.layer.as_deref() {
                None => None,
                Some(word) => Some(
                    Layer::parse(word)
                        .ok_or_else(|| ApiError::bad_request(crate::tr!(placement::widget_cant_do, other = word)))?,
                ),
            };
            let float = screen
                .set_float(&body.id, FloatChange { layer, locked: body.locked })
                .map_err(ApiError::bad_request)?;
            screen.note(who(), if layer.is_some() { "layer" } else { "lock" }, &float);
        }
        "menu" => screen.ask_menu(&body.id).map_err(ApiError::bad_request)?,
        "go" => screen.go(&body.place).map_err(ApiError::bad_request)?,
        other => return Err(ApiError::bad_request(crate::tr!(placement::widget_cant_do, other = other))),
    }
    Ok(ok(json!({ "available": screen.available(), "widgets": screen.floats() })))
}

async fn view(Uses(screen): Uses<Arc<Screen>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(json!({ "available": screen.available(), "windows": screen.windows() })))
}

#[derive(Deserialize)]
struct ActBody {
    /// keep, temporary, close, pause, resume, ended.
    action: String,
}

async fn act(
    Uses(screen_service): Uses<Arc<Screen>>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<ActBody>,
) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    caller.zone_at_least(Zone::Local)?;
    let screen = &screen_service;
    if !screen.windows().iter().any(|window| window.id == id) {
        return Err(ApiError::not_found(crate::tr!(placement::window_is_already)));
    }
    let done = match body.action.as_str() {
        "keep" => screen.keep(&id, true).map(|_| ()),
        "temporary" => screen.keep(&id, false).map(|_| ()),
        "close" => screen.close(&id).map(|_| ()),
        "pause" => screen.pause(Some(&id)).map(|_| ()),
        "resume" => screen.resume(Some(&id)).map(|_| ()),
        "ended" => {
            screen.ended(&id);
            Ok(())
        }
        other => return Err(ApiError::bad_request(crate::tr!(placement::window_can_t, other = other))),
    };
    done.map_err(ApiError::bad_request)?;
    Ok(ok(json!({ "windows": screen.windows() })))
}
