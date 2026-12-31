//! Dictation's routes (docs/plans/dictation.md, «API»), for the settings page and the pill — only for a caller on this
//! computer (`Local` zone) with the settings right: the key, the microphone and the words are this machine's.
//!
//! - `GET /api/v1/dictation` — whether the app gave its hands, the settings, the key, what hears, the microphones;
//! - `PUT /api/v1/dictation` — the settings;
//! - `POST /api/v1/dictation/try` — «Попробовать»: the next dictation is shown, not inserted (`now`: it starts at once);
//! - `POST /api/v1/dictation/finish` — the pill's stop button (`cancel`: drop it, and a test still waiting);
//! - `POST /api/v1/dictation/pause` — the key rests while the panel records a new one (`paused`), a minute at most;
//! - `POST /api/v1/dictation/trust` — the system's question about Accessibility (`open`: its list too, as the strip's
//!   «Разрешить» does);
//! - `GET /api/v1/dictation/last`, `POST /api/v1/dictation/last/copy` — the last dictation, in memory only;
//! - `POST /api/v1/dictation/kept/{id}/recognize` — «Распознать ещё раз»: a dictation that was not recognised, its text
//!   goes to the clipboard; `DELETE /api/v1/dictation/kept/{id}` — its sound is deleted. The list is in the view;
//! - `GET /api/v1/dictation/events` — what the pill shows, as server-sent events.

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::Path;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use super::hearing::Deaf;
use super::kept::KeptView;
use super::port::{self, KeyKind, Microphone, Output};
use super::{DictationService, Ending, Last, RouteNeeds};
use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::permissions::{self, Item};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::settings::definitions::{Dictation, DictationHearing};

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/dictation", get(read).put(write))
        .route("/api/v1/dictation/try", post(try_it))
        .route("/api/v1/dictation/finish", post(finish))
        .route("/api/v1/dictation/pause", post(pause))
        .route("/api/v1/dictation/trust", post(trust))
        .route("/api/v1/dictation/last", get(last))
        .route("/api/v1/dictation/last/copy", post(copy_last))
        .route("/api/v1/dictation/kept/{id}", delete(delete_kept))
        .route("/api/v1/dictation/kept/{id}/recognize", post(recognize_kept))
        .route("/api/v1/dictation/events", get(events))
}

/// Can a choice hear now, and with what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HearingState {
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Why not: `noHome`, `notReady`, `noCloud`, `cloudClosed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<&'static str>,
    /// DuoWave's hearing closed by its budget or its plan: why, in a person's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl HearingState {
    pub fn of(state: Result<String, Deaf>) -> HearingState {
        match state {
            Ok(model) => HearingState { ready: true, model: Some(model), why: None, problem: None },
            Err(deaf) => HearingState { ready: false, model: None, why: Some(deaf.name()), problem: None },
        }
    }

    /// The cloud's: a closed DuoWave says why in its own words.
    pub fn cloud(hearings: &super::hearing::Hearings) -> HearingState {
        let state = hearings.state(DictationHearing::Cloud);
        let problem = matches!(state, Err(Deaf::CloudClosed)).then(|| hearings.cloud_problem()).flatten();
        HearingState { problem, ..HearingState::of(state) }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The desktop app gave its hands: without them there is no dictation on this gateway.
    pub app: bool,
    /// `mac`, `windows`, `linux`.
    pub os: &'static str,
    pub settings: Dictation,
    /// The key's kind as the app reads it: `modifier` (held; two taps — hands-free) or `combination`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_kind: Option<&'static str>,
    /// Why the key is not watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_problem: Option<String>,
    /// The app may see the field and paste (Accessibility on a Mac).
    pub trusted: bool,
    pub dictating: bool,
    pub home: HearingState,
    pub cloud: HearingState,
    /// What «Как в разговоре» hears with now: `home` or `cloud`.
    pub talk: DictationHearing,
    pub microphones: Vec<Microphone>,
    /// The speakers and headphones the sounds may play on.
    pub outputs: Vec<Output>,
    /// The dictations that were not recognised: their sounds, a day at most.
    pub kept: Vec<KeptView>,
}

fn kind_name(kind: KeyKind) -> &'static str {
    match kind {
        KeyKind::Modifier => "modifier",
        KeyKind::Combination => "combination",
    }
}

fn view(service: &DictationService) -> View {
    let port = service.port();
    let hearings = service.hearings();
    View {
        app: port.is_some(),
        os: crate::permissions::os(),
        settings: service.settings(),
        key_kind: service.key_kind().map(kind_name),
        key_problem: service.key_problem(),
        trusted: port.as_ref().is_some_and(|port| port.trusted()),
        dictating: service.dictating(),
        home: HearingState::of(hearings.state(DictationHearing::Home)),
        cloud: HearingState::cloud(&hearings),
        talk: service.talk_hears(),
        microphones: port.as_ref().map(|port| port.microphones()).unwrap_or_default(),
        outputs: port.map(|port| port.outputs()).unwrap_or_default(),
        kept: service.kept(),
    }
}

/// Only the person at this computer, with the settings right.
fn here(caller: &Caller) -> Result<(), ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    caller.zone_at_least(Zone::Local)
}

fn with_port(service: &DictationService) -> Result<Arc<dyn port::DictationPort>, ApiError> {
    service.port().ok_or_else(|| ApiError::conflict(crate::tr!(services::dictation_works_in)))
}

async fn read(caller: Caller, Uses(service): Uses<Arc<DictationService>>) -> ApiResult<View> {
    here(&caller)?;
    Ok(ok(view(&service)))
}

async fn write(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Body(mut settings): Body<Dictation>,
) -> ApiResult<View> {
    here(&caller)?;
    let port = with_port(&service)?;
    settings.key = settings.key.trim().to_string();
    if settings.key.is_empty() {
        settings.key = crate::settings::definitions::default_dictation_key().to_string();
    }
    port.key_kind(&settings.key)
        .map_err(|problem| ApiError::bad_request(crate::tr!(services::this_key_cannot, problem = problem)))?;
    settings.language = match settings.language.as_deref().map(str::trim).filter(|language| !language.is_empty()) {
        Some(language) => Some(
            duowave_hearing::language::normalize(language)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(services::there_is_no_such_language)))?,
        ),
        None => None,
    };
    settings.microphone = settings.microphone.filter(|microphone| !microphone.trim().is_empty());
    settings.sound_output = settings.sound_output.filter(|output| !output.trim().is_empty());
    settings.sound_volume = settings.sound_volume.min(100);
    service.save(&settings, caller.actor())?;
    Ok(ok(view(&service)))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TryInput {
    /// Start a hands-free test dictation at once, without the key.
    now: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Waiting {
    waiting: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    ending: Option<Ending>,
}

async fn try_it(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Body(input): Body<TryInput>,
) -> ApiResult<Waiting> {
    here(&caller)?;
    with_port(&service)?;
    match service.try_next(input.now) {
        Ok(()) => Ok(ok(Waiting { waiting: true, ending: None })),
        Err(ending) => Ok(ok(Waiting { waiting: false, ending: Some(ending) })),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FinishInput {
    cancel: bool,
}

async fn finish(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Body(input): Body<FinishInput>,
) -> ApiResult<View> {
    here(&caller)?;
    service.finish(input.cancel);
    Ok(ok(view(&service)))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PauseInput {
    paused: bool,
}

/// The key window records a new key: the one set now must not start a dictation meanwhile.
async fn pause(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Body(input): Body<PauseInput>,
) -> ApiResult<View> {
    here(&caller)?;
    with_port(&service)?;
    service.pause(input.paused);
    Ok(ok(view(&service)))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TrustInput {
    /// The system's Accessibility list too (a Mac): after a refusal, or a permission macOS forgot after an update, no
    /// question may come.
    open: bool,
}

/// The system's question about Accessibility, with its list in System Settings or without, and the guide window that
/// shows the switch.
async fn trust(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Body(input): Body<TrustInput>,
) -> ApiResult<View> {
    here(&caller)?;
    let port = with_port(&service)?;
    if input.open && cfg!(target_os = "macos") {
        permissions::ask_and_open(Item::Accessibility).map_err(ApiError::conflict)?;
    } else {
        port.ask_trust();
        permissions::guide_after_ask(Item::Accessibility);
    }
    Ok(ok(view(&service)))
}

async fn last(caller: Caller, Uses(service): Uses<Arc<DictationService>>) -> ApiResult<Option<Last>> {
    here(&caller)?;
    Ok(ok(service.last()))
}

async fn copy_last(caller: Caller, Uses(service): Uses<Arc<DictationService>>) -> ApiResult<serde_json::Value> {
    here(&caller)?;
    let port = with_port(&service)?;
    let last = service.last().ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_last)))?;
    port.copy(&last.text)
        .map_err(|problem| ApiError::conflict(crate::tr!(services::text_was_not, problem = problem)))?;
    Ok(ok(serde_json::json!({ "copied": true })))
}

fn no_kept() -> ApiError {
    ApiError::not_found(crate::tr!(services::dictation_sound_is_gone))
}

async fn recognize_kept(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Path(id): Path<String>,
) -> ApiResult<Waiting> {
    here(&caller)?;
    with_port(&service)?;
    match service.recognize_kept(&id).ok_or_else(no_kept)? {
        Ok(()) => Ok(ok(Waiting { waiting: true, ending: None })),
        Err(ending) => Ok(ok(Waiting { waiting: false, ending: Some(ending) })),
    }
}

async fn delete_kept(
    caller: Caller,
    Uses(service): Uses<Arc<DictationService>>,
    Path(id): Path<String>,
) -> ApiResult<View> {
    here(&caller)?;
    if !service.delete_kept(&id) {
        return Err(no_kept());
    }
    Ok(ok(view(&service)))
}

/// What the pill shows, as it happens.
async fn events(caller: Caller, Uses(service): Uses<Arc<DictationService>>) -> Result<Response, ApiError> {
    here(&caller)?;
    let shown = tokio_stream::wrappers::BroadcastStream::new(service.subscribe()).filter_map(|shown| async move {
        let shown = shown.ok()?;
        let data = serde_json::to_string(&shown).ok()?;
        Some(Ok::<_, Infallible>(format!("data: {data}\n\n")))
    });
    // A comment first, so the page knows the stream is open.
    let stream = futures::stream::once(async { Ok::<_, Infallible>(": open\n\n".to_string()) }).chain(shown);
    let mut response = (StatusCode::OK, axum::body::Body::from_stream(stream)).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    Ok(response)
}
