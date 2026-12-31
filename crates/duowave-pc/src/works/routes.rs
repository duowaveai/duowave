//! The works in folders' routes (docs/plans/router-and-works.md, «API»). Everything is the admin's (`settings.edit`):
//! the journals hold the content of files.
//!
//! - `GET /api/v1/work-folders` → `{folders}`: each with its current branch and whether git is there. `POST` — a new
//!   folder `{name?, path, agent?, model?, maxUsd?, prepare?, checks?, allow?}` (a folder with git, none of the
//!   gateway's); `PUT /api/v1/work-folders/{id}` — the same without the path; `DELETE` — the folder goes (its works'
//!   branches stay in it).
//! - `POST /api/v1/work-folders/{id}/start {task, thread?, agent?, model?, set?, way?}` → `{said, work}`: «Поручить
//!   задачу» with the folder chosen — a work of the kind `folder`, at once or in the queue. Its words stand in the
//!   chat named, the person's general one with none.
//! - `GET /api/v1/harnesses` → `{harnesses}`: the agents — Claude Code built in — found, version, signed in, how it
//!   pays and why not; a card's agent with its card (what to install, how to sign in, its terms, whether it asks before
//!   commands). `PUT /api/v1/harnesses/claude-code {path?, auth?, key?, keyFrom?}` — where its program is, how it pays
//!   (`terminal`, `key`), the gateway's key for «по ключу API» (or a provider's of «Мозг», `keyFrom`);
//!   `PUT /api/v1/harnesses/{id} {path}` — where a card's agent's program is (empty — by its name).
//!   `POST /api/v1/harnesses/{id}/signin` → `{opened}`: the agent's own sign-in in a terminal of this computer;
//!   `GET` → `{signedIn, signedUntil?, needed}`: what the program says of it.
//! - `GET /api/v1/works/{id}/runs` → `{work, runs}`: a work in a folder as the helper leads it — folder, agent, branch,
//!   copy, session and the command that opens it in a terminal — and its runs. `GET …/runs/{n}/log?after=&limit=&
//!   trouble=1&find=` → `{steps, next, going}`: the run's common steps from the place `after`, read on while it goes;
//!   `GET …/runs/{n}/raw` — the raw file of the run, as the agent printed it.
//! - `GET /api/v1/works/watch-rules` → `{rules}`: the watch rules (works/watch), each on or off;
//!   `PUT /api/v1/works/watch-rules/{id} {on}` → the rule. `POST /api/v1/works/{id}/watch` → `{hits, events}`:
//!   «Проверить ход», the rules over the work's events so far, nothing written.
//! - `GET /api/v1/works/export` → `{on, url, level, sentAt?, error?}`: the event log's export (works/export.rs);
//!   `PUT {on, url, level}` changes it.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query, RawQuery};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::folders::{self, Asked, Guarded};
use super::harness::claude_code::{Auth, CLAUDE_CODE, KEY_SECRET};
use super::harness::Ready;
use super::plugs::sessions::plugin::{
    dir_of, key_secret, PluginTo, PluginView, BENCH_ID_SECRET, BENCH_SECRET, VERSION_HEADER,
};
use super::plugs::sessions::{SessionSystem, SessionSystems, CLAUDE_BY_HAND};
use super::runs;
use super::{FolderWorks, Record};
use crate::access::{AccessService, ApiKeysService};
use crate::core::identity::permissions::{AGENT_BUILD, SETTINGS_EDIT};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::secrets::SecretsService;
use crate::settings::definitions::{WorkFolder, HARNESS_CLAUDE_AUTH, HARNESS_CLAUDE_PATH, HARNESS_PATHS};
use crate::settings::SettingsService;
use crate::talk::chat::Chat;
use crate::talk::folder::{FolderAsk, FOLDER_EXECUTOR};
use crate::talk::system::BenchLink;
use crate::talk::{Activator, Origin, TalkLayer};

pub fn routes<S: crate::works::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/work-folders", get(list_folders).post(add_folder))
        .route("/api/v1/work-folders/{id}", put(update_folder).delete(remove_folder))
        .route("/api/v1/work-folders/{id}/start", post(start))
        .route("/api/v1/harnesses", get(harnesses))
        .route("/api/v1/harnesses/claude-code", put(set_claude_code))
        .route("/api/v1/harnesses/{id}", put(set_agent_path))
        .route("/api/v1/harnesses/{id}/signin", get(signin_now).post(open_signin))
        .route("/api/v1/works/{id}/runs", get(runs_of))
        .route("/api/v1/works/{id}/runs/{n}/log", get(log))
        .route("/api/v1/works/{id}/runs/{n}/raw", get(raw))
        .route("/api/v1/work-systems/{id}/hooks", post(hooks))
        .route("/api/v1/work-systems/{id}/wait", post(waits))
        .route("/api/v1/work-systems/{id}/plugin", get(plugin))
        .route("/api/v1/work-systems/{id}/plugin/{action}", post(plugin_run))
        .route("/api/v1/works/watch-rules", get(watch_rules))
        .route("/api/v1/works/watch-rules/{id}", put(switch_rule))
        .route("/api/v1/works/{id}/watch", post(watch_work))
        .route("/api/v1/works/export", get(export_view).put(set_export))
}

/// Two keys alike, compared in a time that does not tell how much of them matched.
fn same(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given.bytes().zip(expected.bytes()).fold(0u8, |differ, (a, b)| differ | (a ^ b)) == 0
}

/// Whether a program's hook showed this system's key: it stands for a sign-in.
fn shows_key(secrets: &SecretsService, system: &str, headers: &axum::http::HeaderMap) -> bool {
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    let expected = secrets.get(&key_secret(system)).unwrap_or_default();
    !expected.is_empty() && same(given, &expected)
}

/// A program's hooks post here (works/plugs/sessions/plugin.rs, docs/plans/agent-sessions.md): a session's event, and
/// the answer is the hook's decision. A wrong key is refused.
async fn hooks(
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Body(input): Body<serde_json::Value>,
) -> Response {
    let system = sessions.and_then(|sessions| sessions.get(&id));
    let Some(system) = system else { return axum::http::StatusCode::NOT_FOUND.into_response() };
    if !shows_key(&secrets, &id, &headers) {
        return axum::http::StatusCode::UNAUTHORIZED.into_response();
    }
    // Which plugin posted: its hooks name its version; an old one is offered an update.
    let version = headers.get(VERSION_HEADER).and_then(|value| value.to_str().ok());
    system.heard_plugin(version);
    axum::Json(system.hook(&input, version).await).into_response()
}

/// The hook that waits inside a session for the person's words asks here: the words as plain text, `again` when it is
/// time to ask anew, nothing when it need not wait any more.
async fn waits(
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Body(input): Body<serde_json::Value>,
) -> Response {
    let system = sessions.and_then(|sessions| sessions.get(&id));
    let Some(system) = system else { return axum::http::StatusCode::NOT_FOUND.into_response() };
    if !shows_key(&secrets, &id, &headers) {
        return axum::http::StatusCode::UNAUTHORIZED.into_response();
    }
    let version = headers.get(VERSION_HEADER).and_then(|value| value.to_str().ok());
    system.waits(&input, version).await.into_response()
}

/// The plugin's key to the Workshop's bench (`agent.build`, docs/plans/widgets-apps.md, §10): the one made before
/// while it is still a key of the home, else a new one.
fn bench_key(secrets: &SecretsService, keys: &ApiKeysService) -> Result<String, ApiError> {
    let kept = secrets.get(BENCH_SECRET).filter(|key| !key.is_empty());
    let id = secrets.get(BENCH_ID_SECRET);
    let alive = |id: &str| keys.list().is_ok_and(|all| all.iter().any(|key| key.id == id && !key.revoked));
    if let (Some(key), Some(id)) = (kept, id.as_deref()) {
        if alive(id) {
            return Ok(key);
        }
    }
    let made = keys.create(
        serde_json::json!({ "name": crate::tr!(works::claude_code_workshop), "grants": [AGENT_BUILD] })
            .as_object()
            .expect("an object"),
        None,
    )?;
    secrets.set(BENCH_SECRET, Some(&made.secret))?;
    secrets.set(BENCH_ID_SECRET, Some(&made.key.id))?;
    Ok(made.secret)
}

/// The plugin's bench key revoked with the plugin, and forgotten.
fn drop_bench_key(secrets: &SecretsService, keys: &ApiKeysService) {
    if let Some(id) = secrets.get(BENCH_ID_SECRET) {
        if let Err(error) = keys.revoke(&id, None) {
            tracing::info!(target: "works", "the plugin's bench key was not revoked: {}", error.message);
        }
    }
    let _ = secrets.delete(BENCH_SECRET);
    let _ = secrets.delete(BENCH_ID_SECRET);
}

/// The plugin's files written now with this system's key and this gateway's port: where it lies and its commands.
/// `whole`: with the Workshop's bench and its key, and by the program's own version (not for the plugin's removal).
async fn plugin_files(
    works: &FolderWorks,
    system: &SessionSystem,
    secrets: &SecretsService,
    keys: &ApiKeysService,
    port: u16,
    whole: bool,
) -> Result<PluginView, ApiError> {
    let id = crate::talk::system::WorkSystem::id(system);
    let secret = key_secret(&id);
    let key = match secrets.get(&secret).filter(|key| !key.is_empty()) {
        Some(key) => key,
        None => {
            use base64::Engine;
            let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::utils::ids::random_bytes(32));
            secrets.set(&secret, Some(&key))?;
            key
        }
    };
    let bench = match whole && id == CLAUDE_BY_HAND {
        true => {
            Some(BenchLink { url: format!("http://127.0.0.1:{port}/mcp/workshop"), bearer: bench_key(secrets, keys)? })
        }
        false => None,
    };
    let version = if whole { system.program_version().await } else { None };
    let dir = dir_of(&works.dir, &id);
    let to = PluginTo {
        dir: &dir,
        port,
        system: &id,
        key: &key,
        bench: bench.as_ref(),
        version: version.as_deref(),
        since: &system.card().since,
    };
    let mut view = system.tongue().write(&to).map_err(ApiError::internal)?;
    view.elsewhere = system.plugged_elsewhere();
    Ok(view)
}

/// The system of a program whose sessions a person begins by hand.
fn session_system(sessions: &Option<Arc<SessionSystems>>, id: &str) -> Result<Arc<SessionSystem>, ApiError> {
    let found = sessions.as_ref().and_then(|sessions| sessions.get(id));
    found.ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))
}

/// DuoWave's plugin for a program, written now with this system's key and this gateway's port, and the commands that
/// install and remove it. The person runs them, or asks DuoWave to (`plugin_run`); DuoWave edits nothing of the
/// program's settings itself.
async fn plugin(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Uses(config): Uses<Arc<crate::config::Config>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<PluginView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    let system = session_system(&sessions, &id)?;
    Ok(ok(plugin_files(&works, &system, &secrets, &access.keys, config.app.port, true).await?))
}

/// How long one of Claude Code's commands may take.
const PLUGIN_COMMAND_FOR: std::time::Duration = std::time::Duration::from_secs(90);

/// A command's answer that means its work was done before: the marketplace or the plugin is there already.
fn done_before(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("already")
}

/// «Поставить плагин» / «Убрать плагин» (docs/plans/onboarding-computer.md, part H, owner decision 12): the two commands
/// the panel showed, run by the gateway with the program as the panel set it, one after the other. One that fails answers
/// `done: false` with its last line, and the panel leaves the commands to be run by hand. `move` («Подключить сюда»):
/// another DuoWave's plugin goes first. What of it is gone already stops nothing: whether this one stands in its place
/// is read from the program's records at the end.
async fn plugin_run(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Uses(config): Uses<Arc<crate::config::Config>>,
    Uses(access): Uses<Arc<AccessService>>,
    caller: Caller,
    Path((id, action)): Path<(String, String)>,
) -> ApiResult<serde_json::Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    let system = session_system(&sessions, &id)?;
    let view = plugin_files(&works, &system, &secrets, &access.keys, config.app.port, action != "remove").await?;
    let program = system.program_now().map_err(|refusal| ApiError::conflict(refusal.why))?;
    if !matches!(action.as_str(), "install" | "update" | "remove" | "move") {
        return Err(ApiError::bad_request(crate::tr!(works::install_update_or)));
    }
    let Some(commands) = system.tongue().commands(&action, &view.dir) else {
        return Err(ApiError::conflict(crate::tr!(works::session_plugin_by_hand, title = system.title())));
    };
    let moves = action == "move";
    for args in commands {
        let mut command = crate::utils::process::quiet(&program);
        command.args(&args).stdin(std::process::Stdio::null()).kill_on_drop(true);
        let output = match tokio::time::timeout(PLUGIN_COMMAND_FOR, command.output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => {
                return Ok(ok(serde_json::json!({ "done": false, "output": error.to_string() })));
            }
            Err(_) => {
                return Ok(ok(serde_json::json!({
                    "done": false,
                    "output": crate::tr!(
                        works::session_did_not_answer,
                        title = system.title(),
                        seconds = PLUGIN_COMMAND_FOR.as_secs()
                    )
                })));
            }
        };
        let text = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        let takes_out = args.iter().any(|word| matches!(word.as_str(), "uninstall" | "remove"));
        if !output.status.success() && !done_before(&text) && !(moves && takes_out) {
            let last = text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or_default();
            tracing::warn!(target: "works", "{} {}: {last}", system.program_name(), args.join(" "));
            return Ok(ok(serde_json::json!({ "done": false, "output": last.chars().take(300).collect::<String>() })));
        }
        tracing::info!(target: "works", "{} {}: done", system.program_name(), args.join(" "));
    }
    if moves && system.plugged_elsewhere().is_some() {
        return Ok(ok(serde_json::json!({ "done": false })));
    }
    if moves || action == "update" {
        system.plugin_updated();
    }
    // The plugin is gone: its key to the bench goes with it.
    if action == "remove" && id == CLAUDE_BY_HAND {
        drop_bench_key(&secrets, &access.keys);
    }
    Ok(ok(serde_json::json!({ "done": true })))
}

/// A folder as the panel shows it: the setting, its branch now and whether git answers there.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderView {
    #[serde(flatten)]
    folder: WorkFolder,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    git: bool,
}

async fn view(folder: WorkFolder) -> FolderView {
    let path = std::path::PathBuf::from(&folder.path);
    let git = super::git::toplevel(&path).await.is_some();
    let branch = if git { super::git::current_branch(&path).await } else { None };
    FolderView { folder, branch, git }
}

#[derive(Debug, Serialize)]
struct Folders {
    folders: Vec<FolderView>,
}

fn helper(works: &Option<Arc<crate::works::FolderWorks>>) -> Result<Arc<FolderWorks>, ApiError> {
    works.clone().ok_or_else(|| ApiError::unavailable(crate::tr!(works::works_in_folders)))
}

async fn list_folders(Uses(settings): Uses<Arc<SettingsService>>, caller: Caller) -> ApiResult<Folders> {
    caller.permitted(SETTINGS_EDIT)?;
    let mut views = Vec::new();
    for folder in folders::list(&settings) {
        views.push(view(folder).await);
    }
    Ok(ok(Folders { folders: views }))
}

async fn add_folder(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(asked): Body<Asked>,
) -> ApiResult<FolderView> {
    caller.permitted(SETTINGS_EDIT)?;
    caller.at_home_window()?;
    let works = helper(&works_service)?;
    let guarded = Guarded { data: works.guarded.clone(), home: super::home() };
    check_agent(&works, asked.agent.as_deref())?;
    let folder = folders::add(&settings, &guarded, asked, caller.actor()).await?;
    Ok(ok(view(folder).await))
}

async fn update_folder(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<Asked>,
) -> ApiResult<FolderView> {
    caller.permitted(SETTINGS_EDIT)?;
    // What an agent may do in it, and what of it goes to the cloud (docs/plans/dangerous-yes.md).
    caller.at_home_window()?;
    let works = helper(&works_service)?;
    check_agent(&works, asked.agent.as_deref())?;
    let folder = folders::update(&settings, &id, asked, caller.actor())?;
    Ok(ok(view(folder).await))
}

/// An agent named for a folder must be one there is.
fn check_agent(works: &FolderWorks, agent: Option<&str>) -> Result<(), ApiError> {
    match agent.map(str::trim).filter(|agent| !agent.is_empty()) {
        Some(agent) if works.harness(agent).is_none() => {
            Err(ApiError::field("agent", crate::tr!(works::there_is_no_such_agent)))
        }
        _ => Ok(()),
    }
}

#[derive(Debug, Serialize)]
struct Done {
    ok: bool,
}

async fn remove_folder(
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Done> {
    caller.permitted(SETTINGS_EDIT)?;
    folders::remove(&settings, &id, caller.actor())?;
    Ok(ok(Done { ok: true }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartAsked {
    task: String,
    /// The chat it belongs to: a project's; none — the general chat of whoever gives it.
    #[serde(default)]
    thread: Option<String>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    model: Option<String>,
    /// The panel's switch of the set (stage 5 of docs/plans/work-systems.md).
    #[serde(default)]
    set: Option<String>,
    /// How our system does it (stage 6): `review`, `plan`; none — at once.
    #[serde(default)]
    way: Option<String>,
}

#[derive(Debug, Serialize)]
struct Begun {
    said: String,
    work: crate::talk::works::Work,
}

async fn start(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<StartAsked>,
) -> ApiResult<Begun> {
    let principal = caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    folders::get(&settings, &id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such_work)))?;
    if asked.task.trim().is_empty() {
        return Err(ApiError::field("task", crate::tr!(plugins::write_what_to)));
    }
    check_agent(&works, asked.agent.as_deref())?;
    let thread = chat.thread_for(principal, asked.thread.as_deref())?;
    // Typed in the panel: no limit of the works by voice holds it.
    let origin = Origin::computer(Activator::Text).of(principal).in_thread(Some(thread.id));
    let lang = talk.lang(crate::talk::COMPUTER);
    let set = asked.set.map(|set| set.trim().to_string()).filter(|set| !set.is_empty());
    if let Some(set) = &set {
        let sets = settings.get(&crate::router::sets::WORK_SETS, None).unwrap_or_default();
        crate::router::sets::find(&sets, set)
            .ok_or_else(|| ApiError::field("set", crate::tr!(works::there_is_no_such_set)))?;
    }
    let way = super::ways::parse(asked.way.as_deref()).map(str::to_string);
    let ask = FolderAsk { folder: id, task: asked.task, title: None, agent: asked.agent, model: asked.model, set, way };
    let (said, work) = talk
        .new_task_in_folder(origin, ask)
        .map_err(|refusal| ApiError::conflict(refusal.for_person(crate::talk::pack::of(lang))))?;
    Ok(ok(Begun { said, work }))
}

/// An agent as the panel shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HarnessView {
    id: String,
    title: String,
    builtin: bool,
    ready: Ready,
    /// It has a sign-in of its own that DuoWave can open here.
    own_signin: bool,
    /// Claude Code: how it pays as chosen (none — not chosen yet), whether the gateway has a key, the program set.
    #[serde(skip_serializing_if = "Option::is_none")]
    auth: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_set: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path_set: Option<String>,
    /// A card's agent: its card, and its description.
    #[serde(skip_serializing_if = "Option::is_none")]
    card: Option<crate::plugins::manifest::AgentCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    /// Claude Code: DuoWave's plugin in its sessions is older than the one written now (plugs/plugin.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    plugin_old: Option<super::plugs::sessions::PluginOld>,
    /// Its sessions tell another DuoWave on this computer: that one's folder of the plugin.
    #[serde(skip_serializing_if = "Option::is_none")]
    plugin_elsewhere: Option<String>,
}

#[derive(Debug, Serialize)]
struct Harnesses {
    harnesses: Vec<HarnessView>,
}

async fn claude_view(
    secrets: &Arc<SecretsService>,
    settings: &Arc<SettingsService>,
    works: &FolderWorks,
    sessions: Option<&SessionSystems>,
) -> HarnessView {
    use super::harness::Harness;
    HarnessView {
        id: CLAUDE_CODE.into(),
        title: works.claude.title(),
        builtin: true,
        ready: works.claude.ready().await,
        own_signin: works.claude.signin().is_some(),
        auth: works.claude.auth_chosen().map(Auth::as_str),
        key_set: Some(secrets.has(KEY_SECRET)),
        path_set: settings.get(&HARNESS_CLAUDE_PATH, None).filter(|path| !path.is_empty()),
        card: None,
        description: None,
        plugin_old: sessions.and_then(|sessions| sessions.claude().plugin_old()),
        plugin_elsewhere: sessions.and_then(|sessions| sessions.claude().plugged_elsewhere()),
    }
}

async fn agent_view(
    settings: &Arc<SettingsService>,
    works: &FolderWorks,
    sessions: Option<&SessionSystems>,
    card: super::agents::Card,
) -> HarnessView {
    use super::harness::Harness;
    let paths = settings.get(&HARNESS_PATHS, None).unwrap_or_default();
    let (ready, own_signin) = match works.agents.get(&card.id) {
        Some(agent) => (agent.ready().await, agent.signin().is_some()),
        None => (Ready::not(super::harness::NotReady::Gone), false),
    };
    let session_system = sessions.and_then(|sessions| sessions.get(&card.id));
    HarnessView {
        path_set: paths.get(&card.id).cloned(),
        id: card.id,
        title: card.title,
        builtin: false,
        ready,
        own_signin,
        auth: None,
        key_set: None,
        card: Some(card.card),
        description: card.description,
        plugin_old: session_system.as_ref().and_then(|system| system.plugin_old()),
        plugin_elsewhere: session_system.and_then(|system| system.plugged_elsewhere()),
    }
}

async fn harnesses(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<Harnesses> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    let mut views = vec![claude_view(&secrets, &settings, &works, sessions.as_deref()).await];
    for card in works.agents.cards() {
        views.push(agent_view(&settings, &works, sessions.as_deref(), card).await);
    }
    Ok(ok(Harnesses { harnesses: views }))
}

#[derive(Debug, Default, Deserialize)]
struct PathAsked {
    #[serde(default)]
    path: Option<String>,
}

/// Where a card's agent's program is: a path the panel sets, or by its name on the search path.
async fn set_agent_path(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<PathAsked>,
) -> ApiResult<HarnessView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    let card = works
        .agents
        .cards()
        .into_iter()
        .find(|card| card.id == id)
        .ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_agent)))?;
    let mut paths = settings.get(&HARNESS_PATHS, None).unwrap_or_default();
    match asked.path.as_deref().map(str::trim).filter(|path| !path.is_empty()) {
        Some(path) if super::harness::find_program(path).is_none() => {
            return Err(ApiError::field("path", crate::tr!(works::there_is_no_program)));
        }
        Some(path) => {
            paths.insert(id.clone(), path.to_string());
        }
        None => {
            paths.remove(&id);
        }
    }
    settings.set(&HARNESS_PATHS, &paths, caller.actor())?;
    works.agents.forget(&id);
    Ok(ok(agent_view(&settings, &works, sessions.as_deref(), card).await))
}

/// How an agent's own sign-in is now; 404 when it has none that DuoWave can open.
async fn signin_now(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<super::signin::SigninNow> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    let refused = sessions.and_then(|sessions| sessions.get(&id)).is_some_and(|system| system.refused());
    let now = works.signin_now(&id, refused).await;
    Ok(ok(now.ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?))
}

/// «Открыть вход»: the agent's own sign-in in a terminal of this computer (works/signin.rs). The person signs in there.
async fn open_signin(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<serde_json::Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    works.open_signin_of(&id).await.map_err(ApiError::conflict)?;
    Ok(ok(serde_json::json!({ "opened": true })))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeAsked {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    auth: Option<String>,
    #[serde(default)]
    key: Option<String>,
    /// A provider of «Мозг» whose key to take.
    #[serde(default)]
    key_from: Option<String>,
}

async fn set_claude_code(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(sessions): Uses<Option<Arc<SessionSystems>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    caller: Caller,
    Body(asked): Body<ClaudeAsked>,
) -> ApiResult<HarnessView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    if let Some(path) = asked.path {
        let path = path.trim().to_string();
        if path.is_empty() {
            settings.forget(&HARNESS_CLAUDE_PATH)?;
        } else if super::harness::find_program(&path).is_none() {
            return Err(ApiError::field("path", crate::tr!(works::there_is_no_program_here)));
        } else {
            settings.set(&HARNESS_CLAUDE_PATH, &path, caller.actor())?;
        }
    }
    if let Some(auth) = asked.auth {
        let auth = Auth::parse(&auth).ok_or_else(|| ApiError::field("auth", crate::tr!(works::sign_in_is)))?;
        settings.set(&HARNESS_CLAUDE_AUTH, &auth.as_str().to_string(), caller.actor())?;
    }
    if let Some(provider) = asked.key_from {
        let key = secrets
            .get(&format!("llm:{}:key", provider.trim()))
            .ok_or_else(|| ApiError::field("keyFrom", crate::tr!(works::this_provider_has)))?;
        secrets.set(KEY_SECRET, Some(&key))?;
    }
    if let Some(key) = asked.key {
        let key = key.trim();
        secrets.set(KEY_SECRET, (!key.is_empty()).then_some(key))?;
    }
    Ok(ok(claude_view(&secrets, &settings, &works, sessions.as_deref()).await))
}

/// A work in a folder for the panel: the record, the agent's name and the command that opens its session.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkView {
    #[serde(flatten)]
    record: Record,
    agent_title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    resume_command: Option<String>,
    going: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Runs {
    work: WorkView,
    runs: Vec<runs::Run>,
}

/// A work with its runs, as the panel reads it here and a hub's panel over the link (home_server/works.rs).
pub(crate) fn runs_view(works: &FolderWorks, record: Record) -> Result<Runs, ApiError> {
    let harness = works.harness(&record.agent);
    let agent_title = harness.as_ref().map(|harness| harness.title()).unwrap_or_else(|| record.agent.clone());
    let resume_command = match (&harness, &record.session) {
        (Some(harness), Some(session)) => harness.resume_command(session, &works.copy_of(&record.id)),
        _ => None,
    };
    let runs = runs::list(&works.db, &record.id)?;
    let going = works.going_of(&record.id).is_some();
    Ok(Runs { work: WorkView { record, agent_title, resume_command, going }, runs })
}

/// A page of a run's journal: `after`, `limit`, `trouble`, `find` as the query says them.
pub(crate) fn log_view(
    works: &FolderWorks,
    record: &Record,
    n: u32,
    query: &HashMap<String, String>,
) -> Result<Log, ApiError> {
    let after = query.get("after").and_then(|after| after.parse().ok()).unwrap_or(0);
    let limit = query.get("limit").and_then(|limit| limit.parse().ok()).unwrap_or(runs::READ_MAX);
    let trouble = query.get("trouble").is_some_and(|trouble| trouble == "1" || trouble == "true");
    let find = query.get("find").map(String::as_str);
    let run = runs::list(&works.db, &record.id)?.into_iter().find(|run| run.n == n);
    let run = run.ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_run)))?;
    let read = runs::read(&works.dir, &record.id, n, after, limit, trouble, find);
    Ok(Log { read, going: run.ended_at.is_none() })
}

/// A run's raw file, as the agent printed it.
pub(crate) async fn raw_file(works: &FolderWorks, record: &Record, n: u32) -> Result<Response, ApiError> {
    let path = runs::raw_path(&works.dir, &record.id, n);
    let bytes =
        tokio::fs::read(&path).await.map_err(|_| ApiError::not_found(crate::tr!(works::there_is_no_such_run)))?;
    let name = format!("attachment; filename=\"duowave-{}-run-{n}.jsonl\"", record.id);
    Ok(([(header::CONTENT_TYPE, "application/x-ndjson".to_string()), (header::CONTENT_DISPOSITION, name)], bytes)
        .into_response())
}

/// The helper's work of a talk's work, by the talk's id.
fn record_of(talk: &Arc<TalkLayer>, works: &FolderWorks, id: &str) -> Result<Record, ApiError> {
    let work = talk.works().get(id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let target = work
        .target
        .filter(|_| work.executor == FOLDER_EXECUTOR)
        .ok_or_else(|| ApiError::not_found(crate::tr!(works::this_is_not_work)))?;
    works.record(&target).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))
}

/// A Турбо's work (docs/plans/self-host.md, stage 2, 2.2): its journal is there, a page of it read only when someone
/// opens it here; the page as the Турбо gave it. None — the work is this computer's own.
async fn on_turbo(
    talk: &Arc<TalkLayer>,
    id: &str,
    path: impl FnOnce(&str) -> String,
) -> Option<Result<Response, ApiError>> {
    let work = talk.works().get(id)?;
    let target = work.target.clone().filter(|_| work.executor == FOLDER_EXECUTOR)?;
    let (inner, Some(entry)) = crate::talk::folder_route::split(&target) else { return None };
    let Some(remote) = talk.folders().and_then(|folders| folders.remote()) else {
        return Some(Err(ApiError::not_found(crate::tr!(services::there_is_no_such))));
    };
    Some(match remote.journal(entry, path(inner)).await {
        Ok(page) => Ok(page_response(page)),
        Err(words) => Err(ApiError::unavailable(words)),
    })
}

fn page_response(page: crate::talk::folder_route::Page) -> Response {
    let status = axum::http::StatusCode::from_u16(page.status).unwrap_or(axum::http::StatusCode::BAD_GATEWAY);
    let mut response = (status, page.bytes).into_response();
    if let Ok(kind) = header::HeaderValue::from_str(&page.kind) {
        response.headers_mut().insert(header::CONTENT_TYPE, kind);
    }
    if let Some(Ok(disposition)) = page.disposition.as_deref().map(header::HeaderValue::from_str) {
        response.headers_mut().insert(header::CONTENT_DISPOSITION, disposition);
    }
    response
}

async fn runs_of(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    if let Some(answer) = on_turbo(&talk, &id, str::to_string).await {
        return answer;
    }
    let works = helper(&works_service)?;
    let record = record_of(&talk, &works, &id)?;
    Ok(ok(runs_view(&works, record)?).into_response())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Log {
    #[serde(flatten)]
    read: runs::Read,
    /// The run goes on: read on from `next`.
    going: bool,
}

async fn log(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path((id, n)): Path<(String, u32)>,
    Query(query): Query<HashMap<String, String>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    let asked = raw.map(|raw| format!("?{raw}")).unwrap_or_default();
    if let Some(answer) = on_turbo(&talk, &id, |work| format!("{work}/{n}/log{asked}")).await {
        return answer;
    }
    let works = helper(&works_service)?;
    let record = record_of(&talk, &works, &id)?;
    Ok(ok(log_view(&works, &record, n, &query)?).into_response())
}

async fn raw(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path((id, n)): Path<(String, u32)>,
) -> Result<Response, ApiError> {
    caller.permitted(SETTINGS_EDIT)?;
    if let Some(answer) = on_turbo(&talk, &id, |work| format!("{work}/{n}/raw")).await {
        return answer;
    }
    let works = helper(&works_service)?;
    let record = record_of(&talk, &works, &id)?;
    raw_file(&works, &record, n).await
}

#[derive(Debug, Serialize)]
struct WatchRules {
    rules: Vec<super::watch::RuleView>,
}

async fn watch_rules(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    caller: Caller,
) -> ApiResult<WatchRules> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    Ok(ok(WatchRules { rules: works.watch.views() }))
}

#[derive(Debug, Deserialize)]
struct Switch {
    on: bool,
}

async fn switch_rule(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(switch): Body<Switch>,
) -> ApiResult<super::watch::RuleView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    Ok(ok(works.watch.switch(&id, switch.on, caller.actor())?))
}

/// At most this many events of a work are looked at by «Проверить ход».
const WATCH_EVENTS: usize = 20_000;

#[derive(Debug, Serialize)]
struct Watched {
    hits: Vec<super::watch::PastHit>,
    /// How many events were looked at.
    events: usize,
}

/// «Проверить ход»: the rules over a work's events so far, oldest first. Nothing is written.
async fn watch_work(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Watched> {
    use crate::course::{self, Filter};
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let mut events = Vec::new();
    let mut after = None;
    while events.len() < WATCH_EVENTS {
        let page = course::read(&works.db, &Filter { work: Some(id.clone()), after, limit: 5000, ..Filter::default() })
            .map_err(ApiError::internal)?;
        let Some(last) = page.last().map(|stored| stored.id) else { break };
        let full = page.len() == 5000;
        events.extend(page);
        after = Some(last);
        if !full {
            break;
        }
    }
    Ok(ok(Watched { hits: works.watch.over(&events), events: events.len() }))
}

async fn export_view(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    caller: Caller,
) -> ApiResult<super::export::ExportView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    Ok(ok(works.export.view()))
}

async fn set_export(
    Uses(works_service): Uses<Option<Arc<crate::works::FolderWorks>>>,
    caller: Caller,
    Body(setting): Body<crate::settings::definitions::WorksExport>,
) -> ApiResult<super::export::ExportView> {
    caller.permitted(SETTINGS_EDIT)?;
    let works = helper(&works_service)?;
    Ok(ok(works.export.set(setting, caller.actor())?))
}
