//! The access routes: signing in (the panel's first question, the wizard's one step, the login, who I am, my
//! password), and the household (people, their roles and restrictions, the voice of the house, keys; the catalog
//! the panel lists). The audit log's route is beside its service.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use serde::Serialize;
use serde_json::{json, Map, Value};

use super::api_keys_service::{ApiKeyView, CreatedKey};
use super::auth_service::{CodeResult, LoginResult, Outside, SetupRefused, SignedIn, WindowSignedIn};
use super::factors::{Begun, DeviceView, FactorView};
use super::passwords::password_problem;
use super::users_repository::PersonView;
use super::users_service::MAX_NAME;
use super::yes_from::YesRows;
use super::{audit_service, js_prefix, AccessService};
use crate::config::Config;
use crate::core::capabilities::CAPABILITY_NAMES;
use crate::core::identity::permissions::{PERMISSIONS, STATION_VIEW, USERS_MANAGE};
use crate::core::identity::policy::panel_permissions;
use crate::core::identity::principal::PrincipalKind;
use crate::core::identity::roles::{Role, ROLES};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses, Zone};
use crate::settings::definitions::Household;

/// The access routes use the access services and the configuration (PANEL_REMOTE), nothing else of the gateway.
pub fn routes<S>() -> Router<S>
where
    S: RouteState + Provides<Arc<AccessService>> + Provides<Arc<Config>>,
{
    Router::new()
        .route("/api/v1/auth/state", get(state))
        .route("/api/v1/auth/setup", post(setup))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/login/code", post(login_code))
        .route("/api/v1/auth/factor", get(factor))
        .route("/api/v1/auth/factor/begin", post(factor_begin))
        .route("/api/v1/auth/factor/confirm", post(factor_confirm))
        .route("/api/v1/auth/factor/off", post(factor_off))
        .route("/api/v1/auth/factor/recovery", post(factor_recovery))
        .route("/api/v1/auth/devices", get(devices))
        .route("/api/v1/auth/devices/{id}", delete(forget_device))
        .route("/api/v1/users/{id}/factor/reset", post(reset_factor))
        .route("/api/v1/access/outside", get(outside).put(set_outside))
        .route("/api/v1/auth/window", post(window))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/password", put(password))
        .route("/api/v1/auth/logout-everywhere", post(logout_everywhere))
        .route("/api/v1/access/catalog", get(catalog))
        .route("/api/v1/users", get(list_people).post(add_person))
        .route("/api/v1/users/{id}", patch(update_person).delete(remove_person))
        .route("/api/v1/users/{id}/logout-everywhere", post(sign_out_person))
        .route("/api/v1/household", get(household).put(set_household))
        .route("/api/v1/household/yes", get(yes_from).put(set_yes_from))
        .route("/api/v1/api-keys", get(api_keys).post(create_key))
        .route("/api/v1/api-keys/{id}", delete(revoke_key))
        .merge(audit_service::routes())
        // Express's JSON limit: nothing here needs more, and the sign-in routes are open to anyone at home.
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

/// The largest body the access routes read (Express's default for JSON).
pub const BODY_LIMIT: usize = 100 * 1024;

type Input = Body<Map<String, Value>>;

/// «Too many tries»: in minutes, as the panel shows it.
fn too_many_tries(wait_ms: u64) -> ApiError {
    let minutes = wait_ms.div_ceil(60_000).max(1);
    ApiError::too_many(crate::tr!(services::too_many_attempts, minutes = minutes))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PanelState {
    configured: bool,
    accounts: usize,
    needs_code: bool,
    /// The gateway on a speaker: the panel's hint for the first-run code says where it is there — the installer showed
    /// it at its end (test 19.11, remark 19), not «logs/duowave.log» of a Mac.
    station: bool,
    /// Only the desktop app's window gets in for now: nobody has a password yet (docs/plans/onboarding-computer.md,
    /// part K). A browser says to open the app; the password is set there, when the phone or a device comes.
    window_only: bool,
}

/// The header the desktop app's window sends its key in: a header no page of another origin may send without a
/// preflight, and the gateway answers no preflight.
pub const WINDOW_HEADER: &str = "x-duowave-window";

/// A sign-in route takes JSON only: a page of another origin can post a «simple» body (text/plain, a form) to
/// 127.0.0.1 without asking, but JSON needs a preflight the gateway never answers (the gap found in stage 0 of
/// docs/plans/onboarding-computer.md: a page could set the first admin's password, or fill the sign-in throttle).
fn json_only(headers: &HeaderMap) -> Result<(), ApiError> {
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim_start().to_ascii_lowercase().starts_with("application/json"));
    if json {
        Ok(())
    } else {
        Err(ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, crate::tr!(services::body_must_be)))
    }
}

/// An `Origin` that is this computer's own address (the panel of the app window sends one with its POST); none — not
/// a browser's cross-site request at all.
fn own_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|value| value.to_str().ok()) else { return true };
    let Some(rest) = origin.strip_prefix("http://") else { return false };
    let host = rest.rsplit_once(':').map_or(
        rest,
        |(host, port)| {
            if port.chars().all(|c| c.is_ascii_digit()) {
                host
            } else {
                rest
            }
        },
    );
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Show the wizard, the login screen, or straight in.
async fn state(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<PanelState> {
    let auth = &access.auth;
    let configured = auth.configured()?;
    Ok(ok(PanelState {
        configured,
        accounts: auth.accounts()?,
        needs_code: !configured && caller.zone != Zone::Local,
        station: cfg!(feature = "station"),
        window_only: auth.window_only()?,
    }))
}

/// The desktop app's own window signs in as this computer's owner, without a password (docs/plans/onboarding-computer.md,
/// part K; the 11.11 review in docs/plans/panel-rebuild.md): only from this computer itself (a loopback caller with no
/// forwarding header — `Zone::Local`), with no foreign origin, and with the key the app made at its start and gave
/// only its window. Without a window (a server, Docker, the speaker) there is no such route: 404.
async fn window(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    headers: HeaderMap,
) -> ApiResult<WindowSignedIn> {
    if caller.zone != Zone::Local || !own_origin(&headers) {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_only)));
    }
    let given = headers.get(WINDOW_HEADER).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if given.is_empty() {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_only)));
    }
    match access.auth.window_session(given, &caller.source).await? {
        Some(signed_in) => Ok(ok(signed_in)),
        None => Err(ApiError::forbidden(crate::tr!(services::this_is_only))),
    }
}

/// The wizard: the first password makes the admin. Only while nobody exists, only from home; from another device
/// than this computer, with the code from the gateway's log — wrong codes counted per source as passwords are.
async fn setup(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Input,
) -> ApiResult<SignedIn> {
    caller.zone_at_least(Zone::Home)?;
    json_only(&headers)?;
    let auth = &access.auth;
    if caller.zone != Zone::Local {
        match auth.check_setup_code(body.get("code"), &caller.source) {
            Ok(()) => {}
            Err(SetupRefused::Throttled { wait_ms }) => return Err(too_many_tries(wait_ms)),
            Err(SetupRefused::WrongCode) => {
                return Err(ApiError::forbidden(if cfg!(feature = "station") {
                    crate::tr!(services::setup_code_is)
                } else {
                    crate::tr!(services::setup_code_is_needed)
                }))
            }
        }
    }
    if let Some(problem) = password_problem(body.get("password")) {
        return Err(ApiError::bad_request(problem));
    }
    let name = match body.get("name").and_then(Value::as_str).map(str::trim) {
        Some(name) if super::js_len(name) >= 2 => js_prefix(name, MAX_NAME),
        _ => "admin",
    };
    let password = body.get("password").and_then(Value::as_str).unwrap_or_default();
    match auth.setup(password, name, &caller.source).await? {
        Some(signed_in) => Ok(created(signed_in)),
        None => Err(ApiError::forbidden(crate::tr!(services::administrator_is_already))),
    }
}

async fn login(
    Uses(access): Uses<Arc<AccessService>>,
    Uses(config): Uses<Arc<Config>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Input,
) -> ApiResult<Value> {
    json_only(&headers)?;
    let outside = outside_of(&caller, &config, &headers, &body)?;
    let name = body.get("name").and_then(Value::as_str);
    let password = body.get("password").and_then(Value::as_str).unwrap_or("");
    match access.auth.login_from(name, password, &caller.source, outside).await? {
        LoginResult::Ok(signed_in) => Ok(ok(json!(*signed_in))),
        LoginResult::Code { ticket } => Ok(ok(json!({ "next": "code", "ticket": ticket }))),
        LoginResult::NoCodes => Err(ApiError::forbidden(crate::tr!(services::to_sign_in))),
        LoginResult::Throttled { wait_ms } => Err(too_many_tries(wait_ms)),
        LoginResult::Wrong => Err(ApiError::unauthorized(crate::tr!(services::wrong_name_or))),
    }
}

/// A sign-in from outside the home, as the request says it (docs/plans/self-host-stage3.md, 2.5): through the relay
/// while «Внешний пульт» is on, behind PANEL_REMOTE while it is; at home none. The device's mark comes in the body
/// (`device`), its name too (`deviceName`, else the browser's own words).
fn outside_of(
    caller: &Caller,
    config: &Config,
    headers: &HeaderMap,
    body: &Map<String, Value>,
) -> Result<Option<Outside>, ApiError> {
    if caller.relay().is_some() {
        caller.outside_door()?;
    } else if caller.zone == Zone::Remote && !config.gateway.panel_remote {
        return Err(ApiError::forbidden(crate::tr!(services::signing_in_from)));
    }
    if caller.zone != Zone::Remote {
        return Ok(None);
    }
    let mark = body.get("device").and_then(Value::as_str).map(str::trim).filter(|mark| !mark.is_empty());
    Ok(Some(Outside {
        way: if caller.relay().is_some() { "relay" } else { "remote" },
        mark: mark.map(|mark| mark.chars().take(200).collect()),
        device: device_name(body, headers),
    }))
}

/// The device as the panel names it («Safari · iPhone»), else the start of the browser's own `User-Agent`.
fn device_name(body: &Map<String, Value>, headers: &HeaderMap) -> String {
    let named = body.get("deviceName").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty());
    let agent = || headers.get(header::USER_AGENT).and_then(|value| value.to_str().ok()).unwrap_or("").trim();
    named.unwrap_or_else(agent).chars().filter(|c| !c.is_control()).take(80).collect()
}

/// The code step of a sign-in from outside: the ticket of the password step and the code from the person's app (or
/// a recovery code); `remember` gives the device a mark for 30 days.
async fn login_code(
    Uses(access): Uses<Arc<AccessService>>,
    Uses(config): Uses<Arc<Config>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Input,
) -> ApiResult<Value> {
    json_only(&headers)?;
    outside_of(&caller, &config, &headers, &body)?;
    let text = |key: &str| body.get(key).and_then(Value::as_str);
    let remember = body.get("remember").and_then(Value::as_bool).unwrap_or(false);
    let device = device_name(&body, &headers);
    let result = access.auth.login_code(
        text("ticket").unwrap_or(""),
        text("code"),
        text("recovery"),
        remember,
        &device,
        &caller.source,
        crate::utils::time::now_ms(),
    )?;
    match result {
        CodeResult::Ok { signed_in, mark } => {
            let mut answer = json!(*signed_in);
            if let Some(mark) = mark {
                answer["device"] = json!(mark);
            }
            Ok(ok(answer))
        }
        CodeResult::Wrong => Err(ApiError::unauthorized(crate::tr!(services::wrong_code))),
        // Another status than a wrong code's: the panel goes back to the password.
        CodeResult::Expired => Err(ApiError::conflict(crate::tr!(services::time_for_code))),
        CodeResult::Locked { wait_ms } => Err(too_many_tries(wait_ms)),
    }
}

/// The person signed in, a person (not a key), and their record.
fn person_of(
    access: &AccessService,
    caller: &Caller,
) -> Result<(crate::core::identity::Principal, super::users_repository::UserRecord), ApiError> {
    let principal = caller.signed_in()?.clone();
    if principal.kind != PrincipalKind::User {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_for)));
    }
    let Some(user) = access.auth.person(&principal.id)? else {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_for)));
    };
    Ok((principal, user))
}

/// One's own codes: on or off, the recovery codes left.
async fn factor(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<FactorView> {
    let (principal, _) = person_of(&access, &caller)?;
    Ok(ok(access.factors.view(&principal.id)?))
}

/// The codes' setup begins, at home only: the secret and its QR address for the person's app.
async fn factor_begin(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Begun> {
    caller.zone_at_least(Zone::Home)?;
    let (principal, user) = person_of(&access, &caller)?;
    let now = crate::utils::time::now_ms();
    Ok(ok(access.factors.begin(&principal.id, &access.home_name(), &user.name, now)))
}

/// The first code from the app: the codes on, and the ten recovery codes, shown this once.
async fn factor_confirm(Uses(access): Uses<Arc<AccessService>>, caller: Caller, Body(body): Input) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Home)?;
    let (principal, _) = person_of(&access, &caller)?;
    let code = body.get("code").and_then(Value::as_str).unwrap_or("");
    let actor = format!("person-{}", principal.id);
    match access.factors.confirm(&principal.id, code, crate::utils::time::now_ms(), &actor)? {
        Some(recovery) => Ok(ok(json!({ "recovery": recovery }))),
        None => Err(ApiError::bad_request(crate::tr!(services::code_did_not))),
    }
}

/// One's own codes off, at home only: the sign-in from outside closes for this person until they turn them on again.
async fn factor_off(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> Result<StatusCode, ApiError> {
    caller.zone_at_least(Zone::Home)?;
    let (principal, _) = person_of(&access, &caller)?;
    access.factors.off(&principal.id, "off", &format!("person-{}", principal.id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// New recovery codes, at home only: the ones left stop working.
async fn factor_recovery(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Home)?;
    let (principal, _) = person_of(&access, &caller)?;
    match access.factors.new_recovery(&principal.id, &format!("person-{}", principal.id))? {
        Some(recovery) => Ok(ok(json!({ "recovery": recovery }))),
        None => Err(ApiError::conflict(crate::tr!(services::codes_are_not))),
    }
}

/// One's devices remembered for the sign-in from outside.
async fn devices(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Vec<DeviceView>> {
    let (principal, user) = person_of(&access, &caller)?;
    Ok(ok(access.factors.devices(&principal.id, user.token_version, crate::utils::time::now_ms())?))
}

/// One of one's devices forgotten: it signs in with a code again.
async fn forget_device(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (principal, _) = person_of(&access, &caller)?;
    if !access.factors.forget_device(&principal.id, &id)? {
        return Err(ApiError::not_found(crate::tr!(services::no_such_device)));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// An admin turns a person's codes off, at home only: they set them up again at home.
async fn reset_factor(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    caller.zone_at_least(Zone::Home)?;
    let principal = caller.permitted(USERS_MANAGE)?.clone();
    if access.auth.person(&id)?.is_none() {
        return Err(ApiError::not_found(crate::tr!(services::there_is_no_such_person)));
    }
    access.factors.off(&id, "reset", &format!("person-{}", principal.id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// One person as «Снаружи» lists them: whether they have codes.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutsidePerson {
    id: String,
    name: String,
    role: Role,
    codes: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutsideView {
    on: bool,
    /// The admin asking has codes: only then may they turn the switch on.
    mine: bool,
    people: Vec<OutsidePerson>,
}

/// «Внешний пульт» and who has codes, for admins.
async fn outside(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<OutsideView> {
    let principal = caller.permitted(USERS_MANAGE)?.clone();
    let codes = access.factors.with_codes()?;
    let people = access
        .users
        .list()?
        .into_iter()
        .filter(|person| person.can_sign_in)
        .map(|person| OutsidePerson {
            codes: codes.contains(&person.id),
            id: person.id,
            name: person.name,
            role: person.role,
        })
        .collect();
    Ok(ok(OutsideView { on: access.outside_on(), mine: codes.contains(&principal.id), people }))
}

/// «Внешний пульт» on or off: an admin, from home, who has codes on (to turn it on).
async fn set_outside(Uses(access): Uses<Arc<AccessService>>, caller: Caller, Body(body): Input) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Home)?;
    let principal = caller.permitted(USERS_MANAGE)?.clone();
    let Some(on) = body.get("on").and_then(Value::as_bool) else {
        return Err(ApiError::bad_request("on: true or false"));
    };
    if on && (principal.kind != PrincipalKind::User || !access.factors.has(&principal.id)?) {
        return Err(ApiError::conflict(crate::tr!(services::first_turn_your)));
    }
    access.set_outside(on, caller.actor())?;
    Ok(ok(json!({ "on": on })))
}

/// The header a fresh token comes in, for a session from outside (docs/plans/self-host-stage3.md, 2.6).
pub const TOKEN_HEADER: &str = "x-duowave-token";

/// Middleware: an answer to a request whose outside token is more than a day old carries a fresh one, so a session
/// in use from outside lasts a month from its last use (three months at most from its sign-in).
pub async fn renew_token(State(access): State<Arc<AccessService>>, request: Request, next: Next) -> Response {
    let authorization =
        request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()).map(str::to_string);
    let mut response = next.run(request).await;
    // Only a request that went through is the session's use: a refused one (the switch off, a right missing) is not.
    if !response.status().is_success() {
        return response;
    }
    if let Some(token) = authorization.as_deref().and_then(|authorization| access.auth.renewed(Some(authorization))) {
        if let Ok(value) = HeaderValue::from_str(&token) {
            response.headers_mut().insert(TOKEN_HEADER, value);
        }
    }
    response
}

#[derive(Debug, Serialize)]
struct Me {
    id: String,
    kind: PrincipalKind,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<Role>,
    permissions: Vec<String>,
}

/// Who this device is, and what it may do: the panel hides what the role cannot touch.
async fn me(caller: Caller) -> ApiResult<Me> {
    let principal = caller.signed_in()?;
    Ok(ok(Me {
        id: principal.id.clone(),
        kind: principal.kind,
        name: principal.name.clone(),
        role: principal.role,
        permissions: panel_permissions(principal),
    }))
}

/// A new password for oneself; the other sessions end, this one gets a fresh token.
async fn password(Uses(access): Uses<Arc<AccessService>>, caller: Caller, Body(body): Input) -> ApiResult<Value> {
    let principal = caller.signed_in()?.clone();
    access.users.change_own_password(&principal, body.get("current"), body.get("next")).await?;
    let outside = caller.zone == Zone::Remote;
    let token = access.auth.reissue(&principal.id, outside)?.ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;
    Ok(ok(json!({ "token": token })))
}

/// «Выйти везде»: all of one's sessions end, this one too.
async fn logout_everywhere(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> Result<StatusCode, ApiError> {
    let principal = caller.signed_in()?;
    if principal.kind != PrincipalKind::User {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_for)));
    }
    access.users.sign_out_everywhere(&principal.id, caller.actor())?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct RoleEntry {
    id: Role,
    title: String,
    description: String,
    grants: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Entry {
    id: &'static str,
    title: String,
}

#[derive(Debug, Serialize)]
struct CapabilityEntry {
    id: &'static str,
    title: String,
    permission: String,
}

#[derive(Debug, Serialize)]
struct Catalog {
    roles: Vec<RoleEntry>,
    permissions: Vec<Entry>,
    capabilities: Vec<CapabilityEntry>,
}

/// Roles, rights and capabilities: what the panel's editors choose from.
async fn catalog(caller: Caller) -> ApiResult<Catalog> {
    caller.signed_in()?;
    Ok(ok(Catalog {
        roles: ROLES
            .iter()
            .map(|role| {
                let info = role.info();
                RoleEntry {
                    id: *role,
                    title: crate::core::tx(info.title),
                    description: crate::core::tx(info.description),
                    grants: info.grants,
                }
            })
            .collect(),
        permissions: PERMISSIONS.iter().map(|(id, title)| Entry { id, title: crate::core::tx(title) }).collect(),
        capabilities: CAPABILITY_NAMES
            .iter()
            .map(|name| CapabilityEntry {
                id: name.as_str(),
                title: crate::core::tx(name.info().title),
                permission: format!("use:{}", name.as_str()),
            })
            .collect(),
    }))
}

async fn list_people(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Vec<PersonView>> {
    caller.permitted(USERS_MANAGE)?;
    Ok(ok(access.users.list()?))
}

async fn add_person(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Body(body): Input,
) -> ApiResult<PersonView> {
    caller.permitted(USERS_MANAGE)?;
    Ok(created(access.users.create(&body, caller.actor()).await?))
}

async fn update_person(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Input,
) -> ApiResult<PersonView> {
    caller.permitted(USERS_MANAGE)?;
    Ok(ok(access.users.update(&id, &body, caller.actor()).await?))
}

async fn remove_person(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(USERS_MANAGE)?;
    access.users.remove(&id, caller.actor())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sign_out_person(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(USERS_MANAGE)?;
    access.users.sign_out_everywhere(&id, caller.actor())?;
    Ok(StatusCode::NO_CONTENT)
}

/// The voice of the house while nobody is recognised: its role and restrictions.
async fn household(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Household> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(access.household.view()))
}

async fn set_household(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Body(body): Input,
) -> ApiResult<Household> {
    caller.permitted(USERS_MANAGE)?;
    // What a voice may give an agent is no less than a dangerous yes: only at one of the home's own screens.
    caller.at_home_window()?;
    Ok(ok(access.household.set(&body, caller.actor())?))
}

/// «Кто может разрешать», and whether this caller may change it.
#[derive(Debug, Serialize)]
struct YesView {
    #[serde(flatten)]
    rows: YesRows,
    change: bool,
}

/// Who may change it: an admin signed in, a person, at one of the home's own screens. A key has no such word.
fn may_change_yes(caller: &Caller) -> Result<(), ApiError> {
    let person = caller.permitted(USERS_MANAGE)?.kind == PrincipalKind::User;
    caller.at_home_window()?;
    if person {
        Ok(())
    } else {
        Err(ApiError::forbidden(crate::tr!(placement::only_in_window)))
    }
}

/// «Кто может разрешать» (docs/plans/dangerous-yes.md): the places that may allow a dangerous step.
async fn yes_from(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<YesView> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(YesView { rows: access.yes_rows(), change: may_change_yes(&caller).is_ok() }))
}

async fn set_yes_from(Uses(access): Uses<Arc<AccessService>>, caller: Caller, Body(body): Input) -> ApiResult<YesView> {
    may_change_yes(&caller)?;
    Ok(ok(YesView { rows: access.set_yes_rows(&body, caller.actor())?, change: true }))
}

async fn api_keys(Uses(access): Uses<Arc<AccessService>>, caller: Caller) -> ApiResult<Vec<ApiKeyView>> {
    caller.permitted(USERS_MANAGE)?;
    Ok(ok(access.keys.list()?))
}

/// A key for a script or an agent; its secret is in this answer only.
async fn create_key(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Body(body): Input,
) -> ApiResult<CreatedKey> {
    caller.permitted(USERS_MANAGE)?;
    Ok(created(access.keys.create(&body, caller.actor())?))
}

async fn revoke_key(
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    caller.permitted(USERS_MANAGE)?;
    access.keys.revoke(&id, caller.actor())?;
    Ok(StatusCode::NO_CONTENT)
}
