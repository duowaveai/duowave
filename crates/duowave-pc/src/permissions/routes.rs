//! `GET /api/v1/permissions` — this computer's items now (`?fresh=1` — Windows' network looked at anew, not taken from
//! the last half a minute); `POST …/{item}/ask` — the system's own question (macOS);
//! `POST …/{item}/open` — its settings page, on a Mac with the guide window beside it; `POST …/{item}/guide` — the
//! guide window shown or closed (its own page closes it once the switch is on); `POST …/firewall/allow` — the firewall
//! let this gateway in: Windows' UAC window, Linux' password window.
//!
//! The buttons act on this computer's screen, so they answer only a caller on this computer (loopback): from a phone
//! the system's windows would come up where nobody looks.

use axum::extract::{Path, Query};
use axum::routing::{get, post};
use axum::Router;
use serde::Deserialize;

use super::{Item, State, View};
use crate::core::identity::permissions::{SETTINGS_EDIT, STATION_VIEW};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, RouteState};

pub fn routes<S: RouteState>() -> Router<S> {
    Router::new()
        .route("/api/v1/permissions", get(read))
        .route("/api/v1/permissions/{item}/ask", post(ask))
        .route("/api/v1/permissions/{item}/open", post(open))
        .route("/api/v1/permissions/{item}/guide", post(guide))
        .route("/api/v1/permissions/{item}/allow", post(allow))
}

/// The desktop app runs this gateway (`DUOWAVE_MANAGED=desktop`, set by the app before the engine starts).
pub fn desktop() -> bool {
    std::env::var("DUOWAVE_MANAGED").is_ok_and(|managed| managed == "desktop")
}

fn here(caller: &Caller) -> bool {
    caller.peer.is_some_and(|peer| peer.ip().is_loopback())
}

async fn view(caller: &Caller, fresh: bool) -> View {
    let items = super::rows(desktop(), fresh).await;
    // An item allowed meanwhile: its guide window has nothing more to say.
    if let Some(port) = super::port() {
        for row in items.iter().filter(|row| row.state == State::Granted) {
            port.guide(row.item, false);
        }
    }
    View { os: super::os(), app: desktop(), here: here(caller), items }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ReadQuery {
    /// The window has just come back to the front: maybe from the system's settings.
    fresh: Option<String>,
}

async fn read(caller: Caller, Query(query): Query<ReadQuery>) -> ApiResult<View> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(view(&caller, query.fresh.as_deref() == Some("1")).await))
}

fn item_of(name: &str) -> Result<Item, ApiError> {
    Item::parse(name).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such_permission)))
}

/// The system's question opens System Settings from its own button (owner, 19.12: no guide came up there).
fn guide_after_ask(item: Item) {
    if let Some(port) = super::port() {
        port.guide_after_ask(item);
    }
}

/// Only the person at this computer, in its desktop app.
fn at_this_computer(caller: &Caller) -> Result<(), ApiError> {
    if !desktop() {
        return Err(ApiError::conflict(crate::tr!(services::permissions_are_only)));
    }
    if !here(caller) {
        return Err(ApiError::conflict(crate::tr!(services::open_duowave_on)));
    }
    Ok(())
}

/// The system's own question: the home network (one send brings macOS' window, and the waiting announcer goes on), the
/// microphone or the notifications (the app asks; the answer comes later, the panel sees it in the list), the
/// dictation's trust or screen control's recording (macOS' prompts, once).
async fn ask(caller: Caller, Path(name): Path<String>) -> ApiResult<View> {
    caller.permitted(SETTINGS_EDIT)?;
    at_this_computer(&caller)?;
    match item_of(&name)? {
        Item::LocalNetwork => {
            super::network_asked();
            let _ = super::local_network().await;
        }
        Item::Microphone => {
            let port = super::port().ok_or_else(|| ApiError::conflict(crate::tr!(services::app_cannot_ask)))?;
            tokio::spawn(port.ask_microphone());
        }
        Item::Notifications if cfg!(target_os = "macos") => {
            let port = super::port().ok_or_else(|| ApiError::conflict(crate::tr!(services::app_cannot_ask)))?;
            tokio::spawn(port.ask_notifications());
        }
        Item::Accessibility if cfg!(target_os = "macos") => {
            let port = crate::dictation::port::port()
                .ok_or_else(|| ApiError::conflict(crate::tr!(services::app_cannot_ask)))?;
            port.ask_trust();
            guide_after_ask(Item::Accessibility);
        }
        Item::ScreenRecording if cfg!(target_os = "macos") => {
            let port =
                crate::touch::port::port().ok_or_else(|| ApiError::conflict(crate::tr!(services::app_cannot_ask)))?;
            port.ask_screen_recording();
            guide_after_ask(Item::ScreenRecording);
        }
        Item::Firewall | Item::NetworkProfile | Item::Notifications | Item::Accessibility | Item::ScreenRecording => {
            return Err(ApiError::bad_request(crate::tr!(services::this_permission_is)));
        }
    }
    Ok(ok(view(&caller, false).await))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct OpenInput {
    /// On a Mac: the guide window beside System Settings.
    guide: bool,
}

async fn open(caller: Caller, Path(name): Path<String>, Body(input): Body<OpenInput>) -> ApiResult<View> {
    caller.permitted(SETTINGS_EDIT)?;
    at_this_computer(&caller)?;
    let item = item_of(&name)?;
    super::open_settings(item).map_err(ApiError::conflict)?;
    if input.guide && cfg!(target_os = "macos") {
        if let Some(port) = super::port() {
            port.guide(item, true);
        }
    }
    Ok(ok(view(&caller, false).await))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct GuideInput {
    show: bool,
}

async fn guide(
    caller: Caller,
    Path(name): Path<String>,
    Body(input): Body<GuideInput>,
) -> ApiResult<serde_json::Value> {
    caller.permitted(SETTINGS_EDIT)?;
    at_this_computer(&caller)?;
    let item = item_of(&name)?;
    if let Some(port) = super::port() {
        port.guide(item, input.show);
    }
    Ok(ok(serde_json::json!({ "shown": input.show })))
}

/// The firewall let this gateway in, by the system's own window: UAC on Windows, the password (pkexec) on Linux.
async fn allow(caller: Caller, Path(name): Path<String>) -> ApiResult<View> {
    caller.permitted(SETTINGS_EDIT)?;
    at_this_computer(&caller)?;
    if item_of(&name)? != Item::Firewall {
        return Err(ApiError::bad_request(crate::tr!(services::this_permission_is)));
    }
    if cfg!(windows) {
        crate::platform::windows_net::allow_inbound().await.map_err(ApiError::conflict)?;
        let _ = crate::platform::windows_net::refresh().await;
    } else {
        crate::platform::linux_net::allow().await.map_err(ApiError::conflict)?;
    }
    Ok(ok(view(&caller, false).await))
}
