//! Call notes' routes (docs/plans/hearing-core-and-apps.md, stage 3), for the page «Встречи» — only for a caller on
//! this computer (`Local` zone) with the settings right: the microphone, the computer's sound and the meetings' words
//! are this machine's.
//!
//! - `GET /api/v1/meetings` — whether the app gave its ears, the settings, what hears, the meeting being recorded, the
//!   list, what writes the notes;
//! - `PUT /api/v1/meetings` — the settings; `on: false` switches «Заметки встреч» off (docs/plans/simpler-hub.md, H8):
//!   a meeting being recorded ends and is kept, nothing more is recorded, the notes already made stay;
//! - `POST /api/v1/meetings/start`, `POST /api/v1/meetings/stop` — «Записать встречу», «Остановить»;
//! - `GET /api/v1/meetings/events` — the live transcript and the notes' progress, as server-sent events;
//! - `GET /api/v1/meetings/{id}`, `DELETE /api/v1/meetings/{id}` — a meeting whole, its removal;
//! - `POST /api/v1/meetings/{id}/notes` — «Сделать заметки» after a template;
//! - `POST /api/v1/meetings/{id}/reveal` — its folder in the system's file manager.

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::Path;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use super::port::Microphone;
use super::{Line, MeetingsService, Problem, Recorder, RouteNeeds};
use crate::core::identity::permissions::SETTINGS_EDIT;
use crate::core::identity::principal::PrincipalKind;
use crate::dictation::hearing::Deaf;
use crate::dictation::routes::HearingState;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::settings::definitions::{DictationHearing, Meetings};

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/meetings", get(read).put(write))
        .route("/api/v1/meetings/start", post(start))
        .route("/api/v1/meetings/stop", post(stop))
        .route("/api/v1/meetings/events", get(events))
        .route("/api/v1/meetings/{id}", get(one).delete(remove))
        .route("/api/v1/meetings/{id}/notes", post(notes))
        .route("/api/v1/meetings/{id}/reveal", post(reveal))
}

/// Whether this computer records what it plays.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSound {
    pub supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// What writes the notes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriterView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub in_cloud: bool,
}

/// A meeting in the list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    /// RFC 3339, in the person's time zone.
    pub started: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    pub length_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// `recording`, `finished`, `cut`.
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The notes' template, when there are notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The notes are being written now.
    pub writing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The desktop app gave its ears: without them there are no meetings on this gateway.
    pub app: bool,
    /// `mac`, `windows`, `linux`.
    pub os: &'static str,
    pub settings: Meetings,
    pub system_sound: SystemSound,
    pub home: HearingState,
    pub cloud: HearingState,
    pub microphones: Vec<Microphone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<Recorder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writer: Option<WriterView>,
    /// The notes' templates by id, the page words them.
    pub templates: Vec<&'static str>,
    pub meetings: Vec<Listed>,
}

/// The templates the page offers: the hearing core's, but the session with a psychiatrist, which waits for the
/// owner's word (docs/plans/hearing-core-and-apps.md, open questions).
pub fn templates() -> Vec<&'static str> {
    duowave_meetings::summaries::BUILT_IN.iter().map(|(id, _)| *id).filter(|id| *id != "psychiatric_session").collect()
}

fn listed(meeting: duowave_meetings::meeting_index::Listed, writing: bool) -> Listed {
    Listed {
        id: meeting.id,
        started: meeting.started.to_rfc3339(),
        ended: meeting.ended.map(|ended| ended.to_rfc3339()),
        length_ms: meeting.length_ms,
        language: meeting.language,
        state: meeting.state.as_str(),
        title: meeting.title,
        notes: meeting.summary_template,
        writing,
    }
}

fn view(service: &MeetingsService) -> View {
    let port = service.port();
    let hearings = service.hearings();
    let writing = service.writing();
    let meetings = service
        .library()
        .map(|library| library.list())
        .unwrap_or_default()
        .into_iter()
        .map(|meeting| {
            let busy = writing.contains(&meeting.id);
            listed(meeting, busy)
        })
        .collect();
    let system_sound = match port.as_ref().map(|port| port.system_sound()) {
        Some(Ok(())) => SystemSound { supported: true, why: None },
        Some(Err(why)) => SystemSound { supported: false, why: Some(why) },
        None => SystemSound { supported: false, why: None },
    };
    View {
        app: port.is_some(),
        os: crate::permissions::os(),
        settings: service.settings(),
        system_sound,
        home: HearingState::of(hearings.state(DictationHearing::Home)),
        cloud: HearingState::cloud(&hearings),
        microphones: port.map(|port| port.microphones()).unwrap_or_default(),
        recording: service.recorder(),
        writer: service.writer().map(|writer| {
            let writer = writer.writer();
            WriterView { model: writer.model, in_cloud: writer.in_cloud }
        }),
        templates: templates(),
        meetings,
    }
}

/// Only the person at this computer, with the settings right.
fn here(caller: &Caller) -> Result<(), ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    caller.zone_at_least(Zone::Local)
}

/// Whose a meeting is: the person signed in at the page, or the home's.
fn owner(caller: &Caller) -> Option<String> {
    caller.principal().filter(|principal| principal.kind == PrincipalKind::User).map(|principal| principal.id.clone())
}

fn deaf(deaf: Deaf) -> ApiError {
    ApiError::conflict(match deaf {
        Deaf::NoHome => crate::tr!(services::this_computer_does),
        Deaf::NotReady => crate::tr!(services::recognition_model_is),
        Deaf::NoCloud => crate::tr!(services::recognition_in_cloud),
        Deaf::CloudClosed => crate::tr!(services::duowave_does_not_hear),
    })
}

/// A problem as the page reads it.
fn said(problem: Problem) -> ApiError {
    match problem {
        Problem::Off => ApiError::conflict(crate::tr!(services::meeting_notes_are_off)),
        Problem::NoApp => ApiError::conflict(crate::tr!(services::meetings_are_recorded)),
        Problem::NoFolder => ApiError::conflict(crate::tr!(services::gateway_has_nowhere)),
        Problem::Deaf(why) => deaf(why),
        Problem::Already => ApiError::conflict(crate::tr!(services::meeting_is_being)),
        Problem::NotRecording => ApiError::conflict(crate::tr!(services::no_meeting_is)),
        Problem::Microphone(why) => ApiError::conflict(crate::tr!(services::microphone_did_not, problem = why)),
        Problem::NotFound => ApiError::not_found(crate::tr!(services::there_is_no_such_meeting)),
        Problem::Recording => ApiError::conflict(crate::tr!(services::this_meeting_is)),
        Problem::Empty => ApiError::conflict(crate::tr!(services::there_were_no)),
        Problem::NoTemplate => ApiError::bad_request(crate::tr!(services::there_is_no_such_kind_of)),
        Problem::NoWriter => ApiError::conflict(crate::tr!(services::thinking_writes_notes)),
        Problem::Writing => ApiError::conflict(crate::tr!(services::notes_of_this)),
        Problem::Notes(why) => ApiError::conflict(crate::tr!(services::notes_did_not, problem = why)),
        problem @ (Problem::Meeting(_) | Problem::Library(_)) => {
            ApiError::internal(crate::tr!(services::meeting_was_not, problem = problem.to_string()))
        }
    }
}

async fn read(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>) -> ApiResult<View> {
    here(&caller)?;
    Ok(ok(view(&service)))
}

async fn write(
    caller: Caller,
    Uses(service): Uses<Arc<MeetingsService>>,
    Body(mut settings): Body<Meetings>,
) -> ApiResult<View> {
    here(&caller)?;
    settings.language = match settings.language.as_deref().map(str::trim).filter(|language| !language.is_empty()) {
        Some(language) => Some(
            duowave_hearing::language::normalize(language)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(services::there_is_no_such_language)))?,
        ),
        None => None,
    };
    settings.microphone = settings.microphone.filter(|microphone| !microphone.trim().is_empty());
    if duowave_meetings::summaries::template(&settings.template).is_none() {
        return Err(ApiError::bad_request(crate::tr!(services::there_is_no_such_kind_of)));
    }
    service.save(&settings, caller.actor())?;
    // Switched off while a meeting is recorded: it ends and is kept, as by «Остановить».
    if !settings.on && service.recording() {
        service.end().await.map_err(said)?;
    }
    Ok(ok(view(&service)))
}

async fn start(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>) -> ApiResult<View> {
    here(&caller)?;
    service.begin(owner(&caller).as_deref()).map_err(|problem| match problem {
        // DuoWave's hearing closed by its budget or its plan says so in its own words.
        Problem::Deaf(Deaf::CloudClosed) => ApiError::conflict(
            service.hearings().cloud_problem().unwrap_or_else(|| crate::tr!(services::duowave_does_not_hear)),
        ),
        other => said(other),
    })?;
    Ok(ok(view(&service)))
}

/// The saved meeting.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stopped {
    id: String,
    length_ms: u64,
    lines: usize,
}

async fn stop(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>) -> ApiResult<Stopped> {
    here(&caller)?;
    let recorded = service.end().await.map_err(said)?;
    Ok(ok(Stopped { id: recorded.info.id, length_ms: recorded.info.length_ms, lines: recorded.transcript.len() }))
}

/// A meeting whole.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Whole {
    #[serde(flatten)]
    meeting: Listed,
    lines: Vec<Line>,
    /// The notes in Markdown, the title first.
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

async fn one(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>, Path(id): Path<String>) -> ApiResult<Whole> {
    here(&caller)?;
    let recorded = service.meeting(&id).ok_or_else(|| said(Problem::NotFound))?;
    let writing = service.writing().contains(&id);
    let lines = recorded.transcript.segments.iter().map(Line::from).collect();
    let meeting = Listed {
        id: recorded.info.id.clone(),
        started: recorded.info.started.to_rfc3339(),
        ended: recorded.info.ended.map(|ended| ended.to_rfc3339()),
        length_ms: recorded.info.length_ms,
        language: recorded.info.language.clone(),
        state: recorded.info.state.as_str(),
        title: recorded.summary.as_ref().and_then(|summary| summary.title().map(str::to_string)),
        notes: recorded.summary.as_ref().map(|summary| summary.template.clone()),
        writing,
    };
    Ok(ok(Whole { meeting, lines, text: recorded.summary.map(|summary| summary.text) }))
}

async fn remove(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>, Path(id): Path<String>) -> ApiResult<View> {
    here(&caller)?;
    service.delete(&id).map_err(said)?;
    Ok(ok(view(&service)))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct NotesInput {
    /// The template's id; none — the one in the settings.
    template: Option<String>,
}

/// The written notes.
#[derive(Debug, Serialize)]
struct Written {
    template: String,
    text: String,
}

async fn notes(
    caller: Caller,
    Uses(service): Uses<Arc<MeetingsService>>,
    Path(id): Path<String>,
    Body(input): Body<NotesInput>,
) -> ApiResult<Written> {
    here(&caller)?;
    let summary = service.write_notes(&id, input.template.as_deref()).await.map_err(said)?;
    Ok(ok(Written { template: summary.template, text: summary.text }))
}

async fn reveal(
    caller: Caller,
    Uses(service): Uses<Arc<MeetingsService>>,
    Path(id): Path<String>,
) -> ApiResult<serde_json::Value> {
    here(&caller)?;
    let port = service.port().ok_or_else(|| said(Problem::NoApp))?;
    let recorded = service.meeting(&id).ok_or_else(|| said(Problem::NotFound))?;
    // The system's file manager is asked off the gateway's threads: on Linux it waits on D-Bus.
    let folder = recorded.folder;
    tokio::task::spawn_blocking(move || port.reveal(&folder))
        .await
        .unwrap_or_else(|error| Err(error.to_string()))
        .map_err(|problem| ApiError::conflict(crate::tr!(services::folder_did_not, problem = problem)))?;
    Ok(ok(serde_json::json!({ "shown": true })))
}

/// The live transcript and the notes' progress, as they happen.
async fn events(caller: Caller, Uses(service): Uses<Arc<MeetingsService>>) -> Result<Response, ApiError> {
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
