//! The workshop over HTTP: `/api/v1/workshop/…` for the panel's «Мастерская», and `/mcp/workshop` — the same tools as
//! an MCP server (streamable HTTP, JSON answers) for Claude Code. All of it is the admin's at home: a draft is code that
//! runs in the gateway once installed. The MCP server is a builder's bench too: a key with `agent.build` writes and
//! checks drafts, never installs. The agent's chat streams as server-sent events, like «Спросить мозг».
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::activity::{Job, Step};
use super::agent;
use super::{CheckReport, DraftView, InstallPlan, InstallReport, PhraseReport, RunReport, Trying};
use crate::characters::CharactersService;
use crate::core::identity::permissions::AGENT_BUILD;
use crate::core::identity::PrincipalKind;
use crate::dialog::brain::BrainService;
use crate::dialog::DialogService;
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::plugins::history::{Author, Who};
use crate::plugins::routes::{admin, admin_anywhere};
use crate::plugins::workshop::Workshop;
use crate::secrets::SecretsService;
use crate::settings::definitions::{BrainPick, WORKSHOP_AGENT};
use crate::settings::SettingsService;
use crate::talk::handover::Why as HandWhy;
use crate::talk::result_shots::looks_at;
use crate::talk::{Activator, Origin, TalkLayer};
use crate::utils::time::now_ms;

/// A file of a draft is up to 1 MB, sent as JSON.
const BODY_LIMIT: usize = 2 * 1024 * 1024;

pub fn routes<S: crate::plugins::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/workshop", get(list))
        .route("/api/v1/workshop/drafts", post(create))
        .route("/api/v1/workshop/drafts/{id}", get(one).delete(remove))
        .route("/api/v1/workshop/drafts/{id}/open", post(open))
        .route("/api/v1/workshop/drafts/{id}/files/{*path}", get(read).put(write).delete(delete_file))
        .route("/api/v1/workshop/drafts/{id}/check", post(check))
        .route("/api/v1/workshop/drafts/{id}/run", post(run))
        .route("/api/v1/workshop/drafts/{id}/phrase", post(phrase))
        .route("/api/v1/workshop/drafts/{id}/journal", get(journal))
        .route("/api/v1/workshop/drafts/{id}/install", get(plan).post(install))
        .route("/api/v1/workshop/drafts/{id}/trial", post(trial).delete(end_trial))
        .route("/api/v1/workshop/agent", get(agent_model).put(set_agent_model))
        .route("/api/v1/workshop/drafts/{id}/chat", post(chat))
        .route("/api/v1/workshop/activity", get(activity))
        .route("/api/v1/workshop/drafts/{id}/activity", get(activity_log))
        .route("/api/v1/workshop/drafts/{id}/stop", post(stop))
        .route("/api/v1/workshop/drafts/{id}/park", post(park))
        .route("/api/v1/workshop/make", post(make))
        .route("/api/v1/workshop/drafts/{id}/preview", post(preview))
        .route("/api/v1/workshop/drafts/{id}/look", post(look))
        .route("/panel-preview/{token}/{file}", get(preview_file))
        .route("/mcp/workshop", post(mcp).get(mcp_get))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
}

#[derive(Debug, Serialize)]
pub struct WorkshopView {
    dir: String,
    drafts: Vec<DraftView>,
}

pub async fn list(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller) -> ApiResult<WorkshopView> {
    admin_anywhere(&caller)?;
    Ok(ok(WorkshopView { dir: workshop.dir().display().to_string(), drafts: workshop.drafts() }))
}

#[derive(Debug, Default, Deserialize)]
pub struct CreateBody {
    /// None: the workshop gives a random one.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// An OpenAPI document in JSON: a tool per operation.
    #[serde(default)]
    pub openapi: Option<String>,
}

pub async fn create(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Body(body): Body<CreateBody>,
) -> ApiResult<DraftView> {
    admin_anywhere(&caller)?;
    let kind = body.kind.as_deref().or(Some("plugin")).filter(|_| body.openapi.is_none());
    let id = workshop.new_draft_id(body.id.as_deref())?;
    Ok(created(workshop.create(&id, kind, body.title.as_deref(), body.openapi.as_deref())?))
}

/// «Открыть в мастерской»: the draft, or one from the installed package of one's own.
async fn open(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<DraftView> {
    admin_anywhere(&caller)?;
    Ok(ok(workshop.open(&id)?))
}

/// Who may look at a draft's example: the administrator, and the app's window that takes a small picture of this very
/// draft (talk/result_shots.rs), on this computer. True: it is that window.
fn may_look(caller: &Caller, id: &str) -> Result<bool, ApiError> {
    let window = caller.zone == Zone::Local && caller.principal().is_some_and(|who| who.grants == [looks_at(id)]);
    if !window {
        admin_anywhere(caller)?;
    }
    Ok(window)
}

pub async fn one(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<DraftView> {
    may_look(&caller, &id)?;
    Ok(ok(workshop.draft(&id)?))
}

async fn remove(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    workshop.delete(&id)?;
    Ok(ok(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
pub struct LookBody {
    /// «Просто, в теме» (`plain`) or «Нарядно» (`dressy`).
    pub pick: String,
}

/// «Примерка»'s pick of a draft's two looks (docs/plans/widgets-apps.md, §2): its cards in the theme or with their own
/// look. The draft as `GET …/drafts/{id}` gives it.
pub async fn look(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<LookBody>,
) -> ApiResult<DraftView> {
    let actor = admin_anywhere(&caller)?;
    let plain = match body.pick.as_str() {
        "plain" => true,
        "dressy" => false,
        _ => return Err(ApiError::field("pick", crate::tr!(plugins::plain_or_dressy))),
    };
    Ok(ok(workshop.pick_look(&id, plain, actor.as_ref())?))
}

/// The draft's panel part to look at before installing (docs/plans/desk.md, stage 5): an address with a token.
async fn preview(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    may_look(&caller, &id)?;
    let preview = workshop.preview(&id)?;
    Ok(ok(json!({ "module": preview.module, "styles": preview.styles, "window": preview.window })))
}

/// The previewed file: JavaScript or CSS, only from this gateway's own panel (the panel's content policy).
pub async fn preview_file(
    Uses(workshop): Uses<Arc<Workshop>>,
    Path((token, file)): Path<(String, String)>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;
    let (id, text) = workshop.preview_file(&token, &file).ok_or_else(|| ApiError::not_found("Not Found"))?;
    use axum::http::header;
    // A draft's HTML window: served as an installed app's (plugins/routes.rs, `app_window_page`), its fence of no
    // network on it, never across origins.
    if file == crate::plugins::app_window::FILE {
        let (page, fence) = crate::plugins::app_window::served(&text, &id, "draft");
        return Ok(fence.page(page));
    }
    let kind = if file.ends_with(".css") { "text/css; charset=utf-8" } else { "text/javascript; charset=utf-8" };
    // An app's window is a sandboxed frame of no origin (docs/plans/bus.md, «Окошки»): it imports the draft's part
    // across origins, like an installed app's (plugins/routes.rs, `panel_file`). The address carries a short-lived
    // random token; the file is the draft's panel code, no secret in it.
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        text,
    )
        .into_response())
}

async fn read(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path((id, path)): Path<(String, String)>,
) -> ApiResult<Value> {
    may_look(&caller, &id)?;
    let content = workshop.read(&id, &path)?;
    Ok(ok(json!({ "path": path, "content": content })))
}

#[derive(Debug, Deserialize)]
pub struct FileBody {
    content: String,
}

async fn write(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path((id, path)): Path<(String, String)>,
    Body(body): Body<FileBody>,
) -> ApiResult<DraftView> {
    let actor = admin_anywhere(&caller)?;
    let view = workshop.write(&id, &path, &body.content)?;
    workshop.hand_edited(&id, Author::of(actor.as_ref(), Who::Hand));
    Ok(ok(view))
}

async fn delete_file(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path((id, path)): Path<(String, String)>,
) -> ApiResult<DraftView> {
    let actor = admin_anywhere(&caller)?;
    let view = workshop.delete_file(&id, &path)?;
    workshop.hand_edited(&id, Author::of(actor.as_ref(), Who::Hand));
    Ok(ok(view))
}

pub async fn check(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<CheckReport> {
    admin_anywhere(&caller)?;
    Ok(ok(workshop.check(&id).await?))
}

#[derive(Debug, Deserialize)]
pub struct RunBody {
    pub function: String,
    #[serde(default)]
    pub input: Option<Value>,
    /// On the draft's example (`examples.json`), never the network: the desk's tile and «Примерка».
    #[serde(default)]
    pub example: bool,
    /// Plain settings over the defaults; a private one is refused.
    #[serde(default)]
    pub settings: Map<String, Value>,
}

pub async fn run(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<RunBody>,
) -> ApiResult<RunReport> {
    if may_look(&caller, &id)? && !(body.example && body.settings.is_empty()) {
        return Err(ApiError::forbidden("example only"));
    }
    let trying = Trying { example: body.example, settings: workshop.plain_settings(&id, &body.settings)? };
    Ok(ok(workshop.run(&id, &body.function, body.input.unwrap_or_else(|| json!({})), &trying).await?))
}

#[derive(Debug, Deserialize)]
pub struct PhraseBody {
    pub text: String,
    #[serde(default)]
    pub example: bool,
    #[serde(default)]
    pub settings: Map<String, Value>,
}

pub async fn phrase(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<PhraseBody>,
) -> ApiResult<PhraseReport> {
    admin_anywhere(&caller)?;
    let trying = Trying { example: body.example, settings: workshop.plain_settings(&id, &body.settings)? };
    Ok(ok(workshop.try_phrase(&id, &body.text, &trying).await?))
}

async fn journal(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    Ok(ok(json!({ "lines": workshop.journal(&id) })))
}

/// A step as the panel gets it: what a key or a token may have put into its text is hidden.
fn shown(secrets: &SecretsService, mut step: Step) -> Step {
    step.text = secrets.redact(&step.text);
    step
}

/// A draft's work with its title, for the plaque «Делаю виджет «…»».
fn job_view(secrets: &SecretsService, workshop: &Workshop, mut job: Job) -> Value {
    job.asked = secrets.redact(&job.asked);
    job.last = job.last.map(|step| shown(secrets, step));
    let title = workshop.draft(&job.draft).ok().and_then(|draft| draft.title);
    let mut view = serde_json::to_value(&job).unwrap_or_default();
    view["title"] = json!(title);
    view
}

/// What the agent does now (docs/plans/desk.md, «Делаю виджет»): the drafts it works on, whoever started it, and the
/// ones it finished in the last minute and a half.
/// `now` is this gateway's clock (ms since the epoch): the helper's panel reads a station's work through its pass and
/// counts how long a step goes on by the station's own clock, not the computer's.
pub async fn activity(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    caller: Caller,
) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    let jobs: Vec<Value> =
        workshop.activity().jobs().into_iter().map(|job| job_view(&secrets, &workshop, job)).collect();
    Ok(ok(json!({ "jobs": jobs, "now": now_ms() })))
}

#[derive(Debug, Default, Deserialize)]
pub struct AfterQuery {
    /// Only the steps after this one (`seq`); none — all that is kept.
    #[serde(default)]
    pub after: u64,
}

/// A draft's work and its steps: what was asked, the calls and their results (each naming its call), what the agent
/// said, how it ended; `now` as in `activity`.
pub async fn activity_log(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    caller: Caller,
    Path(id): Path<String>,
    axum::extract::Query(query): axum::extract::Query<AfterQuery>,
) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    let Some((job, steps)) = workshop.activity().log(&id, query.after) else {
        return Ok(ok(json!({ "job": null, "steps": [], "now": now_ms() })));
    };
    let steps: Vec<Step> = steps.into_iter().map(|step| shown(&secrets, step)).collect();
    Ok(ok(json!({ "job": job_view(&secrets, &workshop, job), "steps": steps, "now": now_ms() })))
}

/// «Остановить»: the agent's work on the draft ends now, by voice or from the panel alike.
pub async fn stop(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    let mut stopped = workshop.stop(&id);
    // The agent's work on the draft (the one hand-over, or the work its card names) stops too.
    let named = workshop.kept_card(&id).and_then(|card| card.work).filter(|work| {
        talk.works().get(work).is_some_and(|work| work.going() && work.kind == crate::talk::works::SYSTEM)
    });
    if let Some(work) = named.or_else(|| agent_work_on(&talk, &id)) {
        stopped |= talk.act(&origin_of(&caller), "stop", Some(&work)).await.is_ok();
    }
    Ok(ok(json!({ "stopped": stopped })))
}

/// The going work of the home's agent on a draft, given by «Сделать», «Доделать» or the draft's chat.
fn agent_work_on(talk: &TalkLayer, draft: &str) -> Option<String> {
    let mark = draft_mark(draft);
    talk.works().all(None, None).into_iter().find(|work| work.going() && work.brief.contains(&mark)).map(|work| work.id)
}

/// How a task given to the agent names its draft.
fn draft_mark(draft: &str) -> String {
    format!("Draft `{draft}` of the Workshop")
}

/// The panel's caller as the origin of what it gives the agent.
fn origin_of(caller: &Caller) -> Origin {
    let origin = Origin::computer(Activator::Text).on_phone(caller.phone());
    match caller.principal() {
        Some(principal) => origin.of(principal),
        None => origin,
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct MakeBody {
    /// «Сделай виджет: мои дела на сегодня»; with `draft` — new work on it («переделай: крупнее»).
    pub words: String,
    #[serde(default)]
    pub draft: Option<String>,
}

/// «Сделай…» from the panel (docs/plans/voice-creation.md): the words go to the home's agent through the one
/// hand-over (docs/plans/agent-first.md), which makes the thing at the Workshop's bench. No agent ready: the Workshop
/// makes it itself, as before the hand-over. Empty words are 422, a draft that is not there 404.
pub async fn make(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(body): Body<MakeBody>,
) -> ApiResult<super::Made> {
    let actor = admin_anywhere(&caller)?;
    let words = words_of(&body.words)
        .ok_or_else(|| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, crate::tr!(plugins::write_what_to)))?;
    let draft = body.draft.as_deref().map(str::trim).filter(|draft| !draft.is_empty());
    if let Some(draft) = draft {
        workshop.draft(draft)?;
    }
    let Some(said) = to_agent(&workshop, &talk, &caller, &words, draft).await? else {
        let who = actor.map(|actor| actor.name);
        return Ok(created(workshop.make(&words, draft, super::activity::By::Panel, who)?));
    };
    let face = super::make::request_of(&words).map(|request| request.face).unwrap_or(super::meta::Face::Widget);
    Ok(created(super::Made {
        draft: draft.unwrap_or_default().to_string(),
        kind: face,
        title: String::new(),
        noted: false,
        note: None,
        handed: Some(said),
    }))
}

/// The words of «Сделать» and of a draft's chat: trimmed, at most 4000 characters; none when empty.
fn words_of(words: &str) -> Option<String> {
    let words: String = words.trim().chars().take(4000).collect();
    (!words.is_empty()).then_some(words)
}

/// «Сделать», «Доделать» and a draft's chat go to the home's agent through the one hand-over
/// (docs/plans/agent-first.md), and the Workshop is the agent's bench at `/mcp/workshop`. The line to show
/// («Работаю над этим.»), or why not; none when no agent is ready to take it — the Workshop makes it itself then.
async fn to_agent(
    workshop: &Workshop,
    talk: &TalkLayer,
    caller: &Caller,
    words: &str,
    draft: Option<&str>,
) -> Result<Option<String>, ApiError> {
    let origin = origin_of(caller);
    let lang = talk.lang_of_origin(&origin);
    // The agent works on this draft already: the words go to that work, not to a second one beside it.
    if let Some(work) = draft.and_then(|draft| agent_work_on(talk, draft)).and_then(|id| talk.works().get(&id)) {
        return talk
            .add_written(origin.in_thread(work.origin.thread.clone()).in_task(Some(work.task.clone())), &work, words)
            .await
            .map(Some)
            .map_err(|refusal| ApiError::conflict(refusal.for_person(crate::talk::pack::of(lang))));
    }
    if talk.systems().and_then(|systems| systems.home_agent().agent).is_none() {
        return Ok(None);
    }
    let task = match draft {
        Some(draft) => format!(
            "{}\n\n{NOTES_MARK} {}: work on it at the Workshop's bench (MCP `/mcp/workshop`).",
            words.trim(),
            draft_mark(draft)
        ),
        None => format!(
            "{}\n\n{NOTES_MARK} Make it in the Workshop: a new draft at its bench (MCP `/mcp/workshop`).",
            words.trim()
        ),
    };
    let handed = talk
        .give_to_agent(origin, &task, None, None, HandWhy::Face, None, Default::default())
        .map_err(|refusal| ApiError::conflict(refusal.for_person(crate::talk::pack::of(lang))))?;
    // The draft named is the work's at once, whether or not the agent names the task at the bench (bench.rs).
    if let Some(draft) = draft {
        workshop.link_work(draft, &handed.work.id, None);
    }
    Ok(Some(handed.said))
}

/// The note under a task the Workshop gives the agent.
const NOTES_MARK: &str = "Note:";

/// «В черновики»: the draft waits in the workshop, off the desk (docs/plans/voice-creation.md).
pub async fn park(Uses(workshop): Uses<Arc<Workshop>>, caller: Caller, Path(id): Path<String>) -> ApiResult<DraftView> {
    admin_anywhere(&caller)?;
    Ok(ok(workshop.park(&id)?))
}

#[derive(Debug, Default, Deserialize)]
pub struct InstallBody {
    /// The admin's «ок» to the first install or new rights, given in the panel with them on the screen.
    #[serde(default)]
    pub approve: bool,
    /// The values given in «Примерка», plain and private: written before the plugin first starts.
    #[serde(default)]
    pub settings: Map<String, Value>,
}

pub async fn install(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(characters): Uses<Arc<CharactersService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<InstallBody>,
) -> ApiResult<InstallReport> {
    let actor = admin_anywhere(&caller)?;
    rights_at_home(&workshop, &caller, &id, body.approve).await?;
    let report = workshop.install(&id, body.approve, &body.settings, actor).await?;
    if report.installed {
        characters.sync();
    }
    Ok(ok(report))
}

/// The admin's «да» from outside the home (`approve`, by «Поставить» or «Проба»): new sites of a draft are given
/// (owner 17.12), new rights only at home (docs/plans/self-host.md, stage 1), as the agent's rights are.
async fn rights_at_home(workshop: &Workshop, caller: &Caller, id: &str, approve: bool) -> Result<(), ApiError> {
    if !approve || caller.zone != Zone::Remote {
        return Ok(());
    }
    if !workshop.plan(id).await?.added.is_empty() {
        return Err(ApiError::forbidden(crate::tr!(plugins::new_rights_are)));
    }
    Ok(())
}

/// What «Поставить» would do: shown before the admin says «да», whether or not it asks for new rights.
pub async fn plan(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<InstallPlan> {
    admin_anywhere(&caller)?;
    Ok(ok(workshop.plan(&id).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct TrialBody {
    #[serde(default)]
    pub approve: bool,
    /// How long, minutes: 10 unless given, at most an hour.
    #[serde(default)]
    pub minutes: Option<u32>,
}

/// «Проба на колонке»: the draft runs on the gateway for a while, then the version before comes back by itself.
pub async fn trial(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<TrialBody>,
) -> ApiResult<InstallReport> {
    let actor = admin_anywhere(&caller)?;
    rights_at_home(&workshop, &caller, &id, body.approve).await?;
    Ok(ok(workshop.start_trial(&id, body.minutes.unwrap_or(10), body.approve, actor).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct EndTrialQuery {
    /// Keep the trial's version as an install instead of taking it back.
    #[serde(default)]
    pub keep: bool,
}

pub async fn end_trial(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Path(id): Path<String>,
    axum::extract::Query(query): axum::extract::Query<EndTrialQuery>,
) -> ApiResult<Value> {
    let actor = admin_anywhere(&caller)?;
    let message = workshop.end_trial(&id, query.keep, actor).await?;
    Ok(ok(json!({ "message": message, "draft": workshop.draft(&id).ok() })))
}

/// The agent's model: its own choice (null — the smart profile of «Мозг») and the model that answers now.
fn agent_view(settings: &SettingsService, workshop: &Workshop, dialog: &DialogService) -> Value {
    let choice = settings.get(&WORKSHOP_AGENT, None);
    let context = agent::context(workshop, "", choice.clone());
    json!({ "choice": choice, "answers": dialog.profile_for(&context), "smart": dialog.brain().profiles.smart })
}

async fn agent_model(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(dialog): Uses<Arc<DialogService>>,
    caller: Caller,
) -> ApiResult<Value> {
    admin_anywhere(&caller)?;
    Ok(ok(agent_view(&settings, &workshop, &dialog)))
}

#[derive(Debug, Default, Deserialize)]
pub struct AgentBody {
    /// A provider of «Мозг» and its model; null — back to the smart profile.
    #[serde(default)]
    pub choice: Option<BrainPick>,
}

/// The agent's own model; «Мозг» itself does not change.
pub async fn set_agent_model(
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(brain): Uses<Arc<BrainService>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(dialog): Uses<Arc<DialogService>>,
    caller: Caller,
    Body(body): Body<AgentBody>,
) -> ApiResult<Value> {
    let actor = admin_anywhere(&caller)?;
    match body.choice {
        None => settings.forget(&WORKSHOP_AGENT)?,
        Some(pick) => {
            let pick = BrainPick { provider: pick.provider.trim().to_string(), model: pick.model.trim().to_string() };
            if pick.model.is_empty() {
                return Err(ApiError::field("model", crate::tr!(plugins::choose_model)));
            }
            if !brain.view().providers.iter().any(|provider| provider.id == pick.provider) {
                return Err(ApiError::field("provider", crate::tr!(plugins::there_is_no_such_provider)));
            }
            settings.set(&WORKSHOP_AGENT, &pick, actor)?;
        }
    }
    Ok(ok(agent_view(&settings, &workshop, &dialog)))
}

/// One event of the agent's chat.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum WorkshopEvent {
    Start { model: String, provider: String },
    Text { text: String, ms: u64 },
    Tool { name: String, input: Map<String, Value> },
    Result { name: String, content: String, is_error: bool, ms: u64 },
    Done { ms: u64 },
    Error { message: String },
}

#[derive(Debug, Default, Deserialize)]
pub struct ChatBody {
    message: String,
}

/// A draft's chat (docs/plans/agent-first.md): the words go to the home's agent, which works on the draft at the
/// Workshop's bench; the stream says the hand-over's line. No agent ready: the Workshop works on the draft itself.
async fn chat(
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ChatBody>,
) -> Result<Response, ApiError> {
    let actor = admin_anywhere(&caller)?;
    let message = words_of(&body.message).ok_or_else(|| ApiError::bad_request(crate::tr!(plugins::write_what_to)))?;
    workshop.draft(&id)?;
    let said = match to_agent(&workshop, &talk, &caller, &message, Some(&id)).await? {
        Some(said) => said,
        None => {
            workshop.make(&message, Some(&id), super::activity::By::Panel, actor.map(|actor| actor.name))?;
            crate::tr!(services::starting)
        }
    };
    Ok(handed_stream(said))
}

/// A draft's chat on the agent-first way: one line, «Работаю над этим.», and the end. The agent's work goes on in the
/// chat with its card.
fn handed_stream(said: String) -> Response {
    let events = [WorkshopEvent::Text { text: said, ms: 0 }, WorkshopEvent::Done { ms: 0 }];
    let body: String = events
        .iter()
        .map(|event| format!("data: {}\n\n", serde_json::to_string(event).unwrap_or_else(|_| "{}".into())))
        .collect();
    let mut response = (StatusCode::OK, body).into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream; charset=utf-8"));
    response
}

/// MCP over streamable HTTP without a stream: the server answers each POST with JSON.
async fn mcp_get() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, "MCP мастерской: только POST (JSON-RPC)").into_response()
}

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// What an agent at the bench is told of its tasks (stage 3 of docs/plans/agent-first-decisions.md).
const BENCH_TASKS: &str = "## Tasks\n\nWhen you build for a task DuoWave gave you, pass its id (dw-…) in `task` with \
every call: `new_draft` and each save. The draft becomes that task's result: when you end the task, DuoWave checks it, \
shows the person its try-on and asks to put it on the desk (a theme: to apply it; an app: to switch it on). Do not \
install it yourself.";

/// Who calls the bench: the admin with every tool, or a builder (docs/plans/widgets-apps.md, §10).
enum Bench {
    Admin,
    /// A key with `agent.build`: its name, and the draft it is bound to when it is a build's own key.
    Builder {
        principal: Box<crate::core::identity::Principal>,
        scope: Option<String>,
    },
}

/// The admin first (the full set, as before); else a key with the right to build, from the home network. Anyone else
/// hears 401 or 403.
fn bench_caller(caller: &Caller, workshop: &Workshop) -> Result<Bench, ApiError> {
    let admin_refused = match admin(caller) {
        Ok(_) => return Ok(Bench::Admin),
        Err(refused) => refused,
    };
    caller.zone_at_least(Zone::Home)?;
    let principal = caller.permitted(AGENT_BUILD)?;
    if principal.kind != PrincipalKind::ApiKey {
        return Err(admin_refused);
    }
    Ok(Bench::Builder { principal: Box::new(principal.clone()), scope: workshop.build_of_key(&principal.id) })
}

/// The workshop as an MCP server: `initialize`, `tools/list`, `tools/call`, `ping`. The admin's key (a panel key with
/// the right to plugins) goes in `Authorization: Bearer` and gets every tool; a builder's key (`agent.build`) gets the
/// bench without the install, and a build's own key only its draft.
pub async fn mcp(
    Uses(workshop): Uses<Arc<Workshop>>,
    caller: Caller,
    Body(request): Body<Value>,
) -> Result<Response, ApiError> {
    let bench = bench_caller(&caller, &workshop)?;
    let scope = match &bench {
        Bench::Builder { scope, .. } => scope.clone(),
        Bench::Admin => None,
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
    // A notification has no id and gets no answer.
    if request.get("id").is_none() {
        return Ok(StatusCode::ACCEPTED.into_response());
    }
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let answer = match method {
        "initialize" => {
            let asked = crate::mcp::protocol_answer(params.get("protocolVersion").and_then(Value::as_str));
            // An agent's key builds for its tasks: the instructions say how a draft becomes a task's result.
            let instructions = match &bench {
                Bench::Builder { .. } if scope.is_none() => format!("{}\n\n{BENCH_TASKS}", agent::skill_text()),
                _ => agent::skill_text().to_string(),
            };
            rpc_result(
                &id,
                json!({
                    "protocolVersion": asked,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "duowave-workshop", "version": crate::VERSION },
                    "instructions": instructions,
                }),
            )
        }
        "ping" => rpc_result(&id, json!({})),
        "tools/list" => {
            let tools = match bench {
                Bench::Admin => agent::tools(true),
                // An agent's key builds for its tasks: each tool takes the task (bench.rs); a build's own key has
                // its one draft.
                Bench::Builder { .. } if scope.is_none() => super::bench::with_task(agent::builder_tools(true)),
                Bench::Builder { .. } => agent::builder_tools(false),
            };
            let tools: Vec<Value> = tools
                .into_iter()
                .map(|tool| json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.parameters }))
                .collect();
            rpc_result(&id, json!({ "tools": tools }))
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let arguments = params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            // A build's own key names no draft: its tools take none.
            let draft = arguments
                .get("draft")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| scope.clone())
                .unwrap_or_default();
            let (text, failed) = match &bench {
                Bench::Admin => {
                    let (text, failed) = agent::run_tool(&workshop, &draft, name, &arguments).await;
                    // Claude Code's saves are steps of the draft's history, as the panel's by hand.
                    if !failed && matches!(name, "write_file" | "append_file" | "edit_file" | "delete_file") {
                        workshop.hand_edited(&draft, Author { who: Who::Mcp, name: None, via: Some("mcp".into()) });
                    }
                    (text, failed)
                }
                // A builder's: with its task the draft is that work's (bench.rs), its saves steps of the history.
                Bench::Builder { principal, scope } => {
                    workshop.bench_call(principal, &draft, name, &arguments, scope.as_deref()).await
                }
            };
            rpc_result(&id, json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
        }
        other => rpc_error(&id, -32601, &format!("method {other} is not here")),
    };
    let mut response = axum::Json(answer).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PluginsConfig;
    use crate::core::availability::Placement;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::{api_key_principal, user_principal, Principal, Restrictions};
    use crate::core::identity::Role;
    use crate::plugins::controller::PluginsDeps;
    use crate::plugins::quickjs::QuickJs;
    use crate::plugins::PluginHost;
    use crate::skills::media::sources::MediaSources;
    use crate::storage::Db;

    /// The gateway around the handler: the caller is given, never read from a key. PANEL_REMOTE is on: a person outside
    /// comes in with their own sign-in, one of the ways in for the admin away from home.
    struct Gateless;

    impl crate::platform::http::Gate for Gateless {
        fn home_networks(&self) -> std::sync::Arc<Vec<String>> {
            Default::default()
        }
        fn panel_remote(&self) -> bool {
            true
        }
        fn peer_key(&self) -> Option<&str> {
            None
        }
        fn knows_person(&self, _id: &str) -> bool {
            false
        }
        fn authenticate(&self, _authorization: Option<&str>) -> Result<Option<Principal>, ApiError> {
            Ok(None)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn workshop(dir: &std::path::Path) -> Arc<Workshop> {
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let host = PluginHost::new(PluginsDeps {
            config: PluginsConfig {
                packages_dir: dir.join("packages"),
                disabled: false,
                idle_unload_s: 600,
                feed_url: None,
                catalog_dir: dir.join("packages-catalog"),
                dev_dir: dir.join("packages-dev"),
                catalog_key: None,
                reserve_mb: Some(40),
                storage_reserve_mb: Some(15),
                pressure_action: crate::plugins::budget::PressureAction::Sleep,
                bundled: false,
                schedules: true,
                node_dir: std::path::PathBuf::from("node"),
                own_node: None,
                node_mirror: None,
                mirrors: None,
            },
            db: db.clone(),
            settings: Arc::new(SettingsService::new(db, events.clone())),
            events,
            media: MediaSources::new(Vec::new()),
            placement: Arc::new(|| Placement::Pc),
            runtime: Arc::new(QuickJs),
            memory: crate::plugins::budget::fake::plenty(),
            gauge: Default::default(),
            bundled: Vec::new(),
            player: None,
            watch: None,
            home: None,
            gateway_url: "http://127.0.0.1:9".into(),
            services: None,
            secrets: Arc::new(SecretsService::new(Arc::new(Db::memory()), None).unwrap()),
        });
        Workshop::new(dir.join("packages-dev"), host)
    }

    /// A JSON-RPC call to the bench as this principal: the answer's result, or the refusal's status.
    async fn call(
        workshop: &Arc<Workshop>,
        who: Option<&Principal>,
        method: &str,
        params: Value,
    ) -> Result<Value, u16> {
        let caller = Caller::local(Arc::new(Gateless), who.cloned());
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let response =
            mcp(Uses(workshop.clone()), caller, Body(request)).await.map_err(|error| error.status.as_u16())?;
        let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let answer: Value = serde_json::from_slice(&body).unwrap();
        Ok(answer["result"].clone())
    }

    /// docs/plans/widgets-apps.md, stage 6: a draft with only `window.html` is previewed as a window; its page comes
    /// by the token with the policy of no network and without leave to be read across origins.
    #[tokio::test]
    async fn a_drafts_html_window_is_previewed_under_its_policy() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let id = workshop.new_draft_id(None).unwrap();
        workshop.create(&id, Some("plugin"), Some("Список"), None).unwrap();
        assert_eq!(
            workshop.preview(&id).unwrap_err().message,
            "В черновике нет ни panel.js, ни window.html. Показывать нечего."
        );
        assert!(super::super::draft_path("window.html").is_ok());
        std::fs::write(workshop.dir().join(&id).join("window.html"), "<p>Список</p>").unwrap();
        let preview = workshop.preview(&id).unwrap();
        assert_eq!((preview.module.as_deref(), preview.styles.as_deref()), (None, None));
        let window = preview.window.unwrap();
        let token = window.trim_start_matches("/panel-preview/").trim_end_matches("/window.html").to_string();
        assert_eq!(window, format!("/panel-preview/{token}/window.html"));
        let response =
            preview_file(Uses(workshop.clone()), Path((token.clone(), "window.html".to_string()))).await.unwrap();
        let headers = response.headers();
        let policy = headers[axum::http::header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(policy.contains("connect-src 'none'") && policy.contains("default-src 'none'"), "{policy}");
        assert_eq!(headers[axum::http::header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert!(headers.get(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let page = String::from_utf8(body.to_vec()).unwrap();
        assert!(page.ends_with("<p>Список</p>") && page.contains("window.duowave"), "{page}");
        assert!(preview_file(Uses(workshop), Path((token, "backend.js".into()))).await.is_err());
    }

    /// The owner's word of 12.12 («почему бекграунд постоянно одинаковый»): a check writes the look a draft's card
    /// wears (`look.made`), once while it stays the same, and the next build reads it in «home».
    #[tokio::test]
    async fn a_check_writes_the_look_a_card_wears_and_the_home_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let id = workshop.new_draft_id(None).unwrap();
        workshop.create(&id, Some("plugin"), Some("Погода"), None).unwrap();
        let manifest = json!({
            "schema": 1, "id": id, "version": "0.1.0", "title": "Погода", "api": "^2", "runs": ["pc", "station"],
            "contributes": { "panel": { "calls": ["card"],
                "cards": [{ "id": "card", "title": "Погода", "function": "card" }] } }
        });
        workshop.write(&id, "manifest.json", &manifest.to_string()).unwrap();
        let code = |scene: &str| {
            format!("export function card() {{ return {{ big: \"+3°\", look: {{ scene: \"{scene}\" }} }}; }}")
        };
        workshop.write(&id, "backend.js", &code("rain")).unwrap();
        let made = |workshop: &Workshop| {
            let filter = crate::course::Filter {
                kinds: vec![crate::course::kinds::LOOK_MADE.into()],
                limit: 10,
                ..Default::default()
            };
            crate::course::read(workshop.host().db(), &filter).unwrap()
        };
        let report = workshop.check(&id).await.unwrap();
        assert!(report.ok, "{report:?}");
        workshop.check(&id).await.unwrap();
        let events = made(&workshop);
        assert_eq!(events.len(), 1, "the same look is written once");
        assert_eq!(events[0].event.data.as_ref().unwrap()["look"], json!({ "scene": "rain" }));
        workshop.write(&id, "backend.js", &code("snow")).unwrap();
        workshop.check(&id).await.unwrap();
        assert_eq!(made(&workshop).len(), 2, "a new look is written");
        let home = super::super::home::looks_made(workshop.host().db());
        assert_eq!(home[0].1, Some(json!({ "scene": "snow" })), "{home:?}");
    }

    /// docs/plans/desk-widgets.md, decision 7: the Workshop's check holds new work to the desk's rule (a sky or a
    /// picture, never colours of its own or a decoration); the sandbox's own check, which an install runs, does not.
    #[tokio::test]
    async fn the_workshop_refuses_a_desk_card_in_colours_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let id = workshop.new_draft_id(None).unwrap();
        workshop.create(&id, Some("plugin"), Some("Курс"), None).unwrap();
        let manifest = json!({
            "schema": 1, "id": id, "version": "0.1.0", "title": "Курс", "api": "^2", "runs": ["pc", "station"],
            "contributes": { "panel": { "calls": ["card"],
                "cards": [{ "id": "card", "title": "Курс", "function": "card" }] } }
        });
        workshop.write(&id, "manifest.json", &manifest.to_string()).unwrap();
        let code = |look: &str| format!("export function card() {{ return {{ big: \"92\", look: {look} }}; }}");
        workshop.write(&id, "backend.js", &code("{ scene: \"aurora\", colors: [\"#203040\"] }")).unwrap();
        let report = workshop.check(&id).await.unwrap();
        assert!(!report.ok, "{report:?}");
        assert!(report.manifest.iter().any(|problem| problem.contains("сцену aurora стол не рисует")), "{report:?}");
        assert!(report.manifest.iter().any(|problem| problem.contains("look.colors стол не рисует")), "{report:?}");
        let folder = workshop.existing(&id).unwrap();
        assert!(super::super::sandbox::check(&folder, &id, None).await.ok, "an install is not held to it");
        workshop.write(&id, "backend.js", &code("{ scene: \"clouds\" }")).unwrap();
        let report = workshop.check(&id).await.unwrap();
        assert!(report.ok && report.manifest.is_empty(), "{report:?}");
    }

    /// The hand check of 13.12: a new app built beside an old one that gives the same tool was put in, never turned
    /// on, and the chat called it «on the desk». Now the check names the other app by its title and id (the tool keeps
    /// the new one off: a fault; the same title: a warning), and an install says it is off and why.
    #[tokio::test]
    async fn an_app_beside_one_that_gives_its_tool_is_told_and_put_in_off() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let manifest = |id: &str, tool: &str| {
            json!({
                "schema": 1, "id": id, "version": "0.1.0", "title": "Серверы", "api": "^2", "runs": ["pc", "station"],
                "contributes": { "tools": [{ "name": tool, "description": "Servers", "handler": "servers",
                    "input": { "type": "object", "properties": {} } }] }
            })
        };
        let code = "export function servers() { return { text: \"ok\" }; }";
        let old = workshop.new_draft_id(None).unwrap();
        workshop.create(&old, Some("plugin"), Some("Серверы"), None).unwrap();
        workshop.write(&old, "manifest.json", &manifest(&old, "servers_list").to_string()).unwrap();
        workshop.write(&old, "backend.js", code).unwrap();
        let first = workshop.install(&old, true, &Map::new(), None).await.unwrap();
        assert!(first.installed && first.off.is_none(), "{first:?}");

        let new = workshop.new_draft_id(None).unwrap();
        workshop.create(&new, Some("plugin"), Some("Серверы"), None).unwrap();
        workshop.write(&new, "manifest.json", &manifest(&new, "servers_list").to_string()).unwrap();
        workshop.write(&new, "backend.js", code).unwrap();
        let report = workshop.check(&new).await.unwrap();
        assert!(!report.ok, "{report:?}");
        assert!(
            report.manifest.iter().any(|problem| problem.contains("servers_list")
                && problem.contains(&old)
                && problem.contains("«Серверы»")),
            "{report:?}"
        );
        assert!(report.warnings.iter().any(|warning| warning.contains("название «Серверы»")), "{report:?}");
        let put = workshop.install(&new, true, &Map::new(), None).await.unwrap();
        assert!(put.installed, "{put:?}");
        let off = put.off.unwrap();
        assert!(off.contains("servers_list") && off.contains("«Серверы»"), "{off}");
        assert!(workshop.host().package(&new).is_none(), "it stays off");

        // Renamed, its next version turns on with «Применить»: an app that is off is put in to work.
        workshop
            .write(&new, "manifest.json", &{
                let mut next = manifest(&new, "servers_mine");
                next["version"] = json!("0.1.1");
                next["title"] = json!("Серверы: окно");
                next.to_string()
            })
            .unwrap();
        assert!(workshop.check(&new).await.unwrap().ok);
        let again = workshop.install(&new, true, &Map::new(), None).await.unwrap();
        assert!(again.off.is_none(), "{again:?}");
        assert!(workshop.host().package(&new).is_some(), "on now");

        // The builder is told of the home's own apps, the old one among them, before it makes a new one.
        let apps = super::super::home::apps_line(&workshop, "p-000000000000").unwrap();
        assert!(apps.contains(&format!("«Серверы» ({old}, on; tools servers_list)")), "{apps}");
        assert!(apps.contains("ask") && apps.contains("Never turn an app off"), "{apps}");
    }

    /// Owner 17.12 (docs/plans/security-later.md): outside the home the admin installs and tries a draft with new
    /// sites; a new bus right is agreed to at home only; anyone else is refused outside, as before.
    #[tokio::test]
    async fn the_admin_outside_gives_a_draft_new_sites_and_not_new_rights() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let away = |who: &Principal| {
            let mut caller = Caller::local(Arc::new(Gateless), Some(who.clone()));
            caller.zone = Zone::Remote;
            caller
        };
        let draft = |title: &str, permissions: Value| {
            let id = workshop.new_draft_id(None).unwrap();
            workshop.create(&id, Some("plugin"), Some(title), None).unwrap();
            let manifest = json!({
                "schema": 1, "id": id, "version": "0.1.0", "title": title, "api": "^2", "runs": ["pc", "station"],
                "permissions": permissions,
                "contributes": { "panel": { "calls": ["card"],
                    "cards": [{ "id": "card", "title": title, "function": "card" }] } }
            });
            workshop.write(&id, "manifest.json", &manifest.to_string()).unwrap();
            workshop.write(&id, "backend.js", "export function card() { return { big: \"+3°\" }; }").unwrap();
            id
        };
        let sites = draft("Курс", json!(["net:api.example.com"]));
        let rights = draft("Температура", json!(["see:system/device"]));

        let owner = user_principal("u1", "Администратор", Role::Admin, None);
        let outside = away(&owner);
        assert!(admin_anywhere(&outside).is_ok());
        assert_eq!(admin(&outside).unwrap_err().status.as_u16(), 403, "the bench for keys stays at home");
        assert!(rights_at_home(&workshop, &outside, &sites, true).await.is_ok(), "new sites from outside");
        let refused = rights_at_home(&workshop, &outside, &rights, true).await.unwrap_err();
        assert_eq!(refused.status.as_u16(), 403);
        assert_eq!(refused.message, "Новые права приложению даются только из дома.");
        assert!(rights_at_home(&workshop, &outside, &rights, false).await.is_ok(), "no «да», nothing given");
        let home = Caller::local(Arc::new(Gateless), Some(owner.clone()));
        assert!(rights_at_home(&workshop, &home, &rights, true).await.is_ok(), "at home both");

        let member = user_principal("u2", "Повар", Role::Member, None);
        assert_eq!(admin_anywhere(&away(&member)).unwrap_err().status.as_u16(), 403);
    }

    fn names(listed: &Value) -> Vec<String> {
        listed["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
    }

    /// docs/plans/widgets-apps.md, §10: a key with `agent.build` writes and checks drafts and never installs; the admin
    /// keeps every tool; a key without the right is refused; a build's own key works only on its draft.
    #[tokio::test]
    async fn a_builder_s_key_builds_and_never_installs() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        let cafe = workshop.new_draft_id(None).unwrap();
        workshop.create(&cafe, Some("plugin"), Some("Кофейня"), None).unwrap();
        let bar = workshop.new_draft_id(None).unwrap();
        workshop.create(&bar, Some("plugin"), Some("Бар"), None).unwrap();

        let admin = user_principal("u1", "Администратор", Role::Admin, None);
        let all = names(&call(&workshop, Some(&admin), "tools/list", json!({})).await.unwrap());
        for tool in agent::OWNER_ONLY {
            assert!(all.iter().any(|name| name == tool), "the admin has {tool}");
        }

        let cook = api_key_principal("k1", "Повар", &[AGENT_BUILD.to_string()]);
        let listed = call(&workshop, Some(&cook), "tools/list", json!({})).await.unwrap();
        let building = names(&listed);
        assert_eq!(building.len(), all.len() - agent::OWNER_ONLY.len(), "{building:?}");
        for tool in agent::OWNER_ONLY {
            assert!(!building.iter().any(|name| name == tool), "no {tool} for a builder");
            let called =
                call(&workshop, Some(&cook), "tools/call", json!({ "name": tool, "arguments": { "draft": cafe } }))
                    .await
                    .unwrap();
            assert_eq!(called["isError"], true, "{tool}");
            assert!(called["content"][0]["text"].as_str().unwrap().contains("только хозяин"), "{called}");
        }
        let write =
            json!({ "name": "write_file", "arguments": { "draft": bar, "path": "README.md", "content": "Бар" } });
        let written = call(&workshop, Some(&cook), "tools/call", write).await.unwrap();
        assert_eq!(written["isError"], false, "{written}");
        assert_eq!(workshop.read(&bar, "README.md").unwrap(), "Бар");

        let cashier = api_key_principal("k2", "Кассир", &["station.view".to_string()]);
        assert_eq!(call(&workshop, Some(&cashier), "tools/list", json!({})).await, Err(403));
        assert_eq!(call(&workshop, None, "tools/list", json!({})).await, Err(401));
        let allowed = Restrictions { allow: Some(vec![AGENT_BUILD.to_string()]), deny: None };
        let barista = user_principal("u2", "Бариста", Role::Member, Some(&allowed));
        assert_eq!(call(&workshop, Some(&barista), "tools/list", json!({})).await, Err(403), "a person, not a key");

        // A build's own key: its draft only, its tools take none.
        workshop.note_build_key("k3", &cafe);
        let build = api_key_principal("k3", "Стройка «Кофейня»", &[AGENT_BUILD.to_string()]);
        let listed = call(&workshop, Some(&build), "tools/list", json!({})).await.unwrap();
        let own = names(&listed);
        assert!(!own.iter().any(|name| name == "list_drafts" || name == "new_draft"), "{own:?}");
        assert!(listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|tool| tool["inputSchema"]["properties"]["draft"].is_null()));
        let here = json!({ "name": "write_file", "arguments": { "path": "README.md", "content": "Кофе" } });
        assert_eq!(call(&workshop, Some(&build), "tools/call", here).await.unwrap()["isError"], false);
        assert_eq!(workshop.read(&cafe, "README.md").unwrap(), "Кофе");
        let there = json!({ "name": "read_file", "arguments": { "draft": bar, "path": "README.md" } });
        let refused = call(&workshop, Some(&build), "tools/call", there).await.unwrap();
        assert_eq!(refused["isError"], true);
        assert!(refused["content"][0]["text"].as_str().unwrap().contains(&cafe), "{refused}");
        let listing = json!({ "name": "list_drafts", "arguments": {} });
        assert_eq!(call(&workshop, Some(&build), "tools/call", listing).await.unwrap()["isError"], true);
        workshop.forget_build_key("k3");
        assert_eq!(workshop.build_of_key("k3"), None);
        assert_eq!(names(&call(&workshop, Some(&build), "tools/list", json!({})).await.unwrap()), building);
    }

    /// The builder is told the home's skills, not its own text or «Рецепты», and reads one with `docs` «skill», a file
    /// of it too; a skill switched off is neither told nor read.
    #[test]
    fn a_builder_is_told_the_home_s_skills_and_reads_them() {
        let dir = tempfile::tempdir().unwrap();
        let workshop = workshop(dir.path());
        assert_eq!(agent::skills_line(&workshop), "");
        let store = crate::agent_skills::SkillStore::new(Some(dir.path().join("skills")), || None);
        let refs = vec![("refs/beds.md".to_string(), "Raised beds.".to_string())];
        store.save("garden-care", "Look after the garden", "Water at dawn.", &refs, None).unwrap();
        workshop.set_skills(&store);

        let line = agent::skills_line(&workshop);
        assert!(line.contains("`garden-care` (Look after the garden)") && line.contains("`duowave-desks`"), "{line}");
        assert!(!line.contains("duowave-cards"), "a kind of an agent's answers, as the others are: {line}");
        assert!(!line.contains("duowave-plugin-authoring") && !line.contains("duowave-recipes"), "{line}");
        let doc = agent::docs(&workshop, "skill", "garden-care");
        assert!(doc.contains("Water at dawn.") && doc.contains("name «garden-care/<file>»"), "{doc}");
        assert_eq!(agent::docs(&workshop, "skill", "garden-care/refs/beds.md"), "Raised beds.");
        assert!(agent::docs(&workshop, "skill", "no-such").contains("no skill «no-such»"));

        store.switch("garden-care", false).unwrap();
        assert!(!agent::skills_line(&workshop).contains("garden-care"));
        assert!(agent::docs(&workshop, "skill", "garden-care").contains("no skill"));
    }
}
