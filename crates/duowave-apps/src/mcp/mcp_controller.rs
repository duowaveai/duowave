//! MCP-серверы для пульта. Видит всякий, кто видит подключения (секреты — только «задан · …a1b2»); добавляет,
//! меняет, включает инструменты и пробует их человек с правом подключений и только из дома: сервер — это
//! программа на этом компьютере или доступ к чужим данным.

use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::mcp_import::{present, Json};
use super::mcp_service::{
    ImportDone, LoginDone, LoginStart, McpServerInput, McpServerView, McpView, ToolChange, TryResult, ViewCall,
    ViewInfo, ViewMessage,
};
use crate::core::identity::permissions::{CONNECTORS_MANAGE, CONNECTORS_VIEW, MCP_USE};
use crate::core::identity::{Principal, PrincipalKind};
use crate::mcp::McpService;
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses, Zone};

pub fn routes<S: crate::mcp::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/mcp", get(view))
        .route("/api/v1/mcp/servers", post(add))
        .route("/api/v1/mcp/import", post(import))
        .route("/api/v1/mcp/registry", get(registry_search))
        .route("/api/v1/mcp/registry/probe", post(registry_probe))
        .route("/api/v1/mcp/servers/{id}", patch(update).delete(remove))
        .route("/api/v1/mcp/servers/{id}/tools/{name}", put(set_tool))
        .route("/api/v1/mcp/servers/{id}/instructions", post(approve))
        .route("/api/v1/mcp/servers/{id}/reconnect", post(reconnect))
        .route("/api/v1/mcp/servers/{id}/tools/{name}/try", post(try_tool))
        .route("/api/v1/mcp/servers/{id}/login", post(login))
        .route("/api/v1/mcp/servers/{id}/own-key", put(set_own_key).delete(remove_own_key))
        .route("/api/v1/mcp/oauth/callback", get(callback))
        .route("/api/v1/mcp/oauth/complete", post(complete))
        .route("/api/v1/mcp/windows", get(windows).put(set_windows))
        .route("/mcp-view/{id}", get(view_page))
        .route("/api/v1/mcp/views/{id}", get(view_info).delete(close_view))
        .route("/api/v1/mcp/views/{id}/call", post(view_call))
        .route("/api/v1/mcp/views/{id}/read", post(view_read))
        .route("/api/v1/mcp/views/{id}/message", post(view_message))
        .route("/api/v1/mcp/views/{id}/context", post(view_context))
        .route("/api/v1/mcp/views/{id}/log", post(view_log))
}

/// Servers are added by people, never by a script's key: a program on this computer is someone's decision.
fn person(principal: &Principal) -> Result<(), ApiError> {
    if principal.kind != PrincipalKind::User {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_for)));
    }
    Ok(())
}

/// From home, with the right of connectors, a person.
fn manager(caller: &Caller) -> Result<(), ApiError> {
    caller.zone_at_least(Zone::Home)?;
    person(caller.permitted(CONNECTORS_MANAGE)?)
}

pub async fn view(Uses(mcp): Uses<Arc<McpService>>, caller: Caller) -> ApiResult<McpView> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(mcp.view_for(crate::client::in_phone_app(&caller))))
}

pub async fn add(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Body(input): Body<McpServerInput>,
) -> ApiResult<McpServerView> {
    manager(&caller)?;
    // A card the feed keeps out of the phone app is not connected from there (docs/plans/mobile-app.md).
    if crate::client::in_phone_app(&caller) {
        if let Some(super::mcp_import::Json::String(id)) = &input.preset {
            if mcp.cards().find(Some(id)).is_some_and(|card| card.hide_in_app) {
                return Err(ApiError::forbidden(crate::tr!(plugins::not_from_the_phone_app)));
            }
        }
    }
    Ok(created(mcp.add(&input, caller.actor())?))
}

#[derive(Debug, Default, Deserialize)]
pub struct ImportBody {
    #[serde(default, deserialize_with = "present")]
    json: Option<Json>,
}

async fn import(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Body(body): Body<ImportBody>,
) -> ApiResult<ImportDone> {
    manager(&caller)?;
    Ok(created(mcp.import_json(body.json.as_ref(), caller.actor())?))
}

async fn update(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(input): Body<McpServerInput>,
) -> ApiResult<McpServerView> {
    manager(&caller)?;
    Ok(ok(mcp.update(&id, &input, caller.actor())?))
}

async fn remove(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    manager(&caller)?;
    mcp.remove(&id, caller.actor()).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn set_tool(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path((id, name)): Path<(String, String)>,
    Body(change): Body<ToolChange>,
) -> ApiResult<McpServerView> {
    manager(&caller)?;
    Ok(ok(mcp.set_tool(&id, &name, &change, caller.actor())?))
}

async fn approve(Uses(mcp): Uses<Arc<McpService>>, caller: Caller, Path(id): Path<String>) -> ApiResult<McpServerView> {
    manager(&caller)?;
    Ok(ok(mcp.approve_instructions(&id, caller.actor())?))
}

async fn reconnect(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<McpServerView> {
    caller.permitted(CONNECTORS_MANAGE)?;
    Ok(ok(mcp.reconnect(&id).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct TryBody {
    #[serde(default)]
    arguments: Option<Value>,
}

pub async fn try_tool(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path((id, name)): Path<(String, String)>,
    Body(body): Body<TryBody>,
) -> ApiResult<TryResult> {
    manager(&caller)?;
    Ok(ok(mcp.try_tool(&id, &name, body.arguments.as_ref()).await?))
}

/// «Найти ещё» (docs/plans/connections.md, §3): `?search=<words>&cursor=<next>` → `{finds, next?}`. Only the words go
/// to the registry.
async fn registry_search(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<super::mcp_registry::Page> {
    manager(&caller)?;
    let words = query.get("search").map(String::as_str).unwrap_or_default();
    Ok(ok(mcp.registry_search(words, query.get("cursor").map(String::as_str)).await?))
}

/// How a find's server lets clients in: `{url}` → `{auth: none | token | oauth}`.
async fn registry_probe(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Body(body): Body<serde_json::Value>,
) -> ApiResult<serde_json::Value> {
    manager(&caller)?;
    let url = body.get("url").and_then(serde_json::Value::as_str).unwrap_or_default();
    let auth = mcp.registry_probe(url).await?;
    Ok(ok(serde_json::json!({ "auth": auth })))
}

/// «Свой ключ» (docs/plans/connections.md, §1): the client id and secret of the person's own app at the service,
/// `{clientId, clientSecret}`. The secret is sealed and never shown again.
async fn set_own_key(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Json>,
) -> ApiResult<McpServerView> {
    manager(&caller)?;
    Ok(ok(mcp.own_key(&id, Some(&body), caller.actor())?))
}

/// «Свой ключ» taken away: the server signs in again the way its card says.
async fn remove_own_key(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<McpServerView> {
    manager(&caller)?;
    Ok(ok(mcp.own_key(&id, None, caller.actor())?))
}

/// «Войти» on a server in the cloud: the page of the service for the owner's browser.
/// `?again=1`: «Войти заново», the service's page even where a sign-in is kept.
async fn login(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<Vec<(String, String)>>,
) -> ApiResult<LoginStart> {
    manager(&caller)?;
    let again = query.iter().any(|(name, value)| name == "again" && value == "1");
    Ok(ok(mcp.login_as(&id, again).await?))
}

/// The service sends the browser back here after the sign-in (to localhost: on this computer it lands by itself).
/// No sign-in to the panel is asked — the state of a sign-in begun from the panel is the check; a page in words
/// answers, never the service's own error text.
async fn callback(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Query(query): Query<Vec<(String, String)>>,
) -> Result<Response, ApiError> {
    caller.zone_at_least(Zone::Home)?;
    let (status, text) = match mcp.complete_login(&query, None).await {
        Ok(done) => (StatusCode::OK, crate::tr!(services::signed_in_to, title = done.title)),
        Err(error) => (StatusCode::BAD_REQUEST, error.message),
    };
    Ok(crate::oauth::page::page(status, &text))
}

#[derive(Debug, Default, Deserialize)]
pub struct CompleteBody {
    #[serde(default, deserialize_with = "present")]
    url: Option<Json>,
}

/// From a phone: the address the browser could not open after the sign-in, pasted into the panel.
async fn complete(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Body(body): Body<CompleteBody>,
) -> ApiResult<LoginDone> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    let text = body.url.as_ref().and_then(Json::as_str).map(str::trim).unwrap_or_default();
    let url = url::Url::parse(text).map_err(|_| ApiError::bad_request(crate::tr!(services::this_is_not)))?;
    let query: Vec<(String, String)> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    Ok(ok(mcp.complete_login(&query, caller.actor()).await?))
}

// The windows of the servers' tools (MCP Apps, docs/plans/mcp-apps.md).

/// «Окна MCP-серверов»: on or off for all servers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Windows {
    pub on: bool,
}

/// `GET /api/v1/mcp/windows` → `{on}`: for whoever sees the connectors.
pub async fn windows(Uses(mcp): Uses<Arc<McpService>>, caller: Caller) -> ApiResult<Windows> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(Windows { on: mcp.windows_on() }))
}

/// `PUT /api/v1/mcp/windows` `{on}` → `{on}`: from home, with the right of connectors. The servers that are on connect
/// again, so their handshake says it; off, every window closes.
pub async fn set_windows(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Body(body): Body<Windows>,
) -> ApiResult<Windows> {
    manager(&caller)?;
    Ok(ok(Windows { on: mcp.set_windows(body.on, caller.actor())? }))
}

/// A person who may use the servers' tools, for the windows' routes.
fn viewer(caller: &Caller) -> Result<&Principal, ApiError> {
    let principal = caller.permitted(MCP_USE)?;
    person(principal)?;
    Ok(principal)
}

/// `GET /mcp-view/{id}`: a window's page for the panel's frame, its content policy in the header. The frame cannot
/// send the panel's key, so the view's random id is all it shows: the page is the server's own, its data comes to
/// the frame through the panel. From outside the home only for whoever the panel answers there (`Caller::outside_door`:
/// a paired phone over its line, the relay while «Внешний пульт» is on, anyone while PANEL_REMOTE is).
pub async fn view_page(Uses(mcp): Uses<Arc<McpService>>, caller: Caller, Path(id): Path<String>) -> Response {
    let served = if caller.outside_door().is_err() { None } else { mcp.view_page(&id) };
    let Some((page, policy)) = served else {
        let mut gone = (StatusCode::NOT_FOUND, crate::tr!(services::window_is_already)).into_response();
        gone.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
        return gone;
    };
    let mut response = page.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    match HeaderValue::from_str(&policy) {
        Ok(policy) => {
            headers.insert(header::CONTENT_SECURITY_POLICY, policy);
        }
        // A policy that cannot be a header is no page at all.
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
    response
}

/// `GET /api/v1/mcp/views/{id}` → the view: `{id, alive, server, serverId, tool, toolTitle, toolInfo, arguments,
/// result, text, domains: {allowed, asked}, prefersBorder?, stopped, said, device}`; a gone one is `{id, alive:
/// false}`.
pub async fn view_info(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<ViewInfo> {
    Ok(ok(mcp.view_info(&id, viewer(&caller)?)?))
}

/// `DELETE /api/v1/mcp/views/{id}`: the window closed.
pub async fn close_view(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    mcp.close_view(&id, viewer(&caller)?)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize)]
pub struct ViewCallBody {
    name: String,
    #[serde(default)]
    arguments: Option<Map<String, Value>>,
    /// The person agreed on the confirm sheet.
    #[serde(default)]
    confirmed: bool,
}

/// `POST /api/v1/mcp/views/{id}/call` `{name, arguments?, confirmed?}` → `{result}` as the server gave it, or
/// `{confirm: {tool, text, destructive, paid}}`: ask the person, then call again with `confirmed: true`.
pub async fn view_call(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ViewCallBody>,
) -> ApiResult<ViewCall> {
    let principal = viewer(&caller)?;
    let arguments = body.arguments.unwrap_or_default();
    Ok(ok(mcp.view_call(&id, principal, &body.name, arguments, body.confirmed).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct ViewReadBody {
    uri: String,
}

/// `POST /api/v1/mcp/views/{id}/read` `{uri}` → the server's answer to `resources/read` (`{contents}`).
pub async fn view_read(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ViewReadBody>,
) -> ApiResult<Value> {
    Ok(ok(mcp.view_read(&id, viewer(&caller)?, &body.uri).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct ViewMessageBody {
    text: String,
    /// The panel saw the focus move into the window's frame within the last 3 seconds.
    #[serde(default)]
    touched: bool,
    /// When that touch was, the panel's milliseconds: one message per touch.
    #[serde(default)]
    touch: Option<u64>,
    /// The person agreed to a message the window sent by itself.
    #[serde(default)]
    asked: bool,
}

/// `POST /api/v1/mcp/views/{id}/message` `{text, touched?, touch?, asked?}` → `{phrase}`: the panel says it into the
/// talk now (`POST /api/v1/talk`, on the computer); or `{ask}`: the question for the person, then the same again with
/// `asked: true`. Past the limits — 429, the window is stopped.
pub async fn view_message(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ViewMessageBody>,
) -> ApiResult<ViewMessage> {
    let principal = viewer(&caller)?;
    Ok(ok(mcp.view_message(&id, principal, &body.text, body.touched, body.touch, body.asked)?))
}

#[derive(Debug, Default, Deserialize)]
pub struct ViewContextBody {
    #[serde(default)]
    text: String,
}

/// `POST /api/v1/mcp/views/{id}/context` `{text}` → `{ok: true}`: kept for the person's next answer, the latest only;
/// empty forgets it.
pub async fn view_context(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ViewContextBody>,
) -> ApiResult<Value> {
    mcp.view_context(&id, viewer(&caller)?, &body.text)?;
    Ok(ok(json!({ "ok": true })))
}

#[derive(Debug, Default, Deserialize)]
pub struct ViewLogBody {
    #[serde(default)]
    level: String,
    #[serde(default)]
    logger: Option<String>,
    #[serde(default)]
    data: Value,
}

/// `POST /api/v1/mcp/views/{id}/log` `{level, logger?, data}` → `{ok: true}`: a window's `notifications/message`,
/// into the gateway's log.
pub async fn view_log(
    Uses(mcp): Uses<Arc<McpService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ViewLogBody>,
) -> ApiResult<Value> {
    mcp.view_log(&id, viewer(&caller)?, &body.level, body.logger.as_deref(), &body.data)?;
    Ok(ok(json!({ "ok": true })))
}
