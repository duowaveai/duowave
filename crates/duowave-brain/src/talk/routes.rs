//! The talk's routes.
//!
//! - `GET /api/v1/talk/input` → `{input, before?}`, `PUT … {input}` — «Как говорить с DuoWave». Anyone who sees the
//!   station reads the choice; whoever may switch the mode makes it — the choice switches the mode.
//! - `POST /api/v1/talk {text, via?, heard?, voice?, fresh?}` — a phrase into the talk. With
//!   `Accept: text/event-stream` the answer is a stream of events (`start`, `phrase`, `tool`, `done`, `error`), and
//!   closing it cancels the answer; without it — `{said, by}` once the answer is whole. `via` is what opened the
//!   phrase (`button`, `answer`, `text`); `heard` says where it was recognized (`home`, `cloud`, or
//!   `{by, ms?, what?}`); `voice` — the computer will say the answer aloud; `fresh` — the talk starts over. The right
//!   is the one a conversation by voice needs (`use:chat`).
//! - `POST /api/v1/talk/speech {text, voice?}` → `audio/wav`, 16-bit mono: one phrase of the answer in the household's
//!   own voice, for the computer's speakers. Alice's voice cannot speak here — 409 in words; so does a voice server
//!   that is not up yet. A phrase of up to 600 characters; the same right. `voice` asks another voice for the phrase
//!   («Послушать», docs/plans/one-interface.md, stage 10): `{modelId, voiceId?}` of the computer's catalog, or
//!   `{cloud}` — one of the cloud's voices; the household's choice stays.
//! - `GET /api/v1/talk/now?device=` → `{device, text}`: what the brain knows now on a device (the computer without
//!   one) — the block «Сейчас» as the model gets it; empty when nothing goes on. The right to talk (`use:chat`).
//! - `GET /api/v1/works?device=&state=&group=` → the works, the newest first; `GET /api/v1/works/{id}` → one;
//!   `GET /api/v1/works?waiting=1` → «Ждёт вас»: the works whose question waits for the person
//!   (docs/plans/audio-interface-2.md, «К3»). The right to use the apps (`use:plugins`). For the page «Работы»
//!   (docs/plans/router-and-works.md, decision 17) each work says its `group` — `going`, `queued`, `asking`, `recent`
//!   (`?group=going,asking` picks groups; the recent ones go by their end, the newest first) — why it waits in the
//!   queue (`wait`), what its executor is at (`doing`, `step`), and for the admin the model that answers it (`model`)
//!   and what its deals spent (`spent`).
//!   `?thread=` keeps a chat's works (a project's desk, docs/plans/widgets-apps.md, stage 2): 404 for a chat the
//!   caller does not see.
//! - `GET /api/v1/works/{id}/deals` → `{deals}`: the router's deals of the work, the newest first. The admin's
//!   (`settings.edit`), as the router's own list.
//! - `POST /api/v1/works/{id}/said` — the computer said the work's line to its end (the panel's voice): its question
//!   opens for the answer the panel listens for. `POST /api/v1/works/{id}/notes {text}` — words added to it («вдогонку»,
//!   or its new version); `POST /api/v1/works/{id}/do {action}` — `status`, `details`, `show`, `desk`, `park`, `stop`,
//!   `continue` (a work in a folder that ended goes on in the agent's session), and `answer` with `{answer}` — `yes`,
//!   `fit`, `no`, `park`, `details`: the work's question answered by a button, as if said aloud (a work in a folder
//!   held by a plan's limit: `yes` waits, `no` stops). Each answers `{said}`, the phrase to say or show. The same
//!   right; a work of a project's chat is answered (but `details`) only by who began it or an admin, else 403.
//! - `GET /api/v1/works/{id}/hand` → `{takers: [{id, title}]}`: who the work can be handed to now (its own system too,
//!   once it ended: it goes on). `POST /api/v1/works/{id}/hand {to, cloud?}` → `{said, asks?}`: the work goes to `to` (a
//!   taker's id, or a system's or an agent's name) as a native resume or with a brief (docs/plans/course-and-lessons.md,
//!   section 3). A system in the cloud asks first when the folder was only ever worked on at home: `asks: "cloud"`
//!   and the question in `said`; the same call with `cloud: true` agrees. The same right, and only the home's admin
//!   hands a work over, as by voice.
//! - `GET /api/v1/builders` → `{builds, gone, loaded, builders: [{id, title, kind, mode, places, going, ready, why?,
//!   fixed?}]}`: «Кто строит» and the builders in the automatic order, the Workshop last (docs/plans/widgets-apps.md,
//!   §10); a picked builder that is gone is let go first. `use:plugins`. `PUT /api/v1/builders {builds}` picks one
//!   (null: «Автоматически»), only the home's admin; `PUT /api/v1/builders/{id} {mode?, places?}` its answer to «Что
//!   поручать …?» (`all`, `big`, `named`) and its places (1–4), `settings.edit`; not for the Workshop. For a build
//!   `GET /api/v1/works/{id}/hand` lists the other builders.
//! - `POST /api/v1/talk {…, why?}`: a phrase with `via: answer` is the closed window's — `why` the microphone opened
//!   by itself (`question`, `work`, `ready`; docs/plans/audio-interface-2.md, «К2»); what the window does not take
//!   answers `dropped`, and nothing keeps it.
//! - `POST /api/v1/talk` answers `{said, by, work?, asks?, remind?, dropped?}`: the work the phrase began or added to; whether
//!   the answer asks (the device's question is open); a work's question nobody answered, asked once more.

use std::convert::Infallible;
use std::sync::Arc;

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use futures::StreamExt;
use serde::Serialize;
use serde_json::Value;
use tokio_stream::wrappers::UnboundedReceiverStream;

use super::executor::Doing;
use super::ready::Answer;
use super::works::{Refused, Work, WorkState, APP};
use super::OnStation;
use super::{input, Activator, Heard, Origin, Parts, TalkEvent, Turn, Why, COMPUTER, MAX_TEXT};
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT, STATION_MODE, STATION_VIEW};
use crate::core::identity::{can, Principal};
use crate::core::requests::Place;
use crate::ear::mode::ModeService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::router::deals::DealsQuery;
use crate::settings::definitions::VoiceInput;
use crate::settings::SettingsService;
use crate::skills::capabilities::CapabilityName;
use crate::speech::voice_service::{AskedVoice, NotHere, Sampler};
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

pub fn routes<S: super::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/input", get(voice_input).put(set_voice_input))
        .route("/api/v1/talk", post(talk))
        .route("/api/v1/talk/speech", post(speech))
        .route("/api/v1/talk/now", get(now))
        .route("/api/v1/works", get(works))
        .route("/api/v1/works/{id}", get(work))
        .route("/api/v1/works/{id}/said", post(work_said))
        .route("/api/v1/works/{id}/notes", post(work_notes))
        .route("/api/v1/works/{id}/do", post(work_do))
        .route("/api/v1/works/{id}/hand", get(work_takers).post(work_hand))
        .route("/api/v1/works/{id}/deals", get(work_deals))
        .route("/api/v1/builders", get(builders).put(set_builds))
        .route("/api/v1/builders/{id}", axum::routing::put(set_builder))
}

/// «Кто строит» and the builders (docs/plans/widgets-apps.md, §10): whoever may use the apps reads them.
async fn builders(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller) -> ApiResult<super::builds::BuildersView> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    Ok(ok(talk.builders_view()))
}

fn not_set(why: super::builds::NotSet) -> ApiError {
    use super::builds::NotSet;
    match why {
        NotSet::Unknown => ApiError::not_found(crate::tr!("Такого строителя нет.")),
        NotSet::Bad(why) => ApiError::bad_request(why),
        NotSet::Failed(why) => ApiError::internal(why),
    }
}

/// `PUT /api/v1/builders {builds}`: «Кто строит», only the home's admin (a user, in the home).
async fn set_builds(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<super::builds::BuildersView> {
    use crate::core::identity::PrincipalKind;
    let only_admin = || ApiError::forbidden(crate::tr!("Кто строит меняет только администратор."));
    caller.zone_at_least(crate::platform::http::Zone::Home).map_err(|_| only_admin())?;
    let principal = caller.permitted(SETTINGS_EDIT).map_err(|_| only_admin())?;
    if principal.kind != PrincipalKind::User || principal.role != Some(crate::core::identity::Role::Admin) {
        return Err(only_admin());
    }
    let builds = match body.get("builds") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id.as_str()),
        Some(_) => return Err(ApiError::field("builds", crate::tr!("Такого строителя нет."))),
    };
    talk.set_builds(builds, caller.actor()).map_err(|why| match why {
        super::builds::NotSet::Unknown => ApiError::bad_request(crate::tr!("Такого строителя нет.")),
        other => not_set(other),
    })?;
    Ok(ok(talk.builders_view()))
}

/// `PUT /api/v1/builders/{id} {mode?, places?}`: «Что поручать …?» and «Сколько строек сразу».
async fn set_builder(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<super::builds::BuildersView> {
    caller.permitted(SETTINGS_EDIT)?;
    let mode = match body.get("mode") {
        None | Some(Value::Null) => None,
        Some(Value::String(mode)) => Some(mode.as_str()),
        Some(_) => return Err(ApiError::bad_request(crate::tr!("Что поручать: all, big или named."))),
    };
    let places = match body.get("places") {
        None | Some(Value::Null) => None,
        Some(places) => {
            Some(places.as_u64().ok_or_else(|| ApiError::bad_request(crate::tr!("Строек сразу: от 1 до 4.")))?)
        }
    };
    talk.set_builder(&id, mode, places, caller.actor()).map_err(not_set)?;
    Ok(ok(talk.builders_view()))
}

/// What a work's action says.
#[derive(Debug, Serialize)]
struct WorkSaid {
    said: String,
}

async fn work_said(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<WorkItem> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work = parts.talk.said_on(&id, COMPUTER).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    Ok(ok(Shelf::new(&parts, &caller).item(work)))
}

/// The panel's person on the computer, typing.
/// A text typed or a button pressed in the panel: who, and their role (a system's question takes only the admin's
/// answer, docs/plans/work-systems.md, D3).
fn typed(caller: &Caller) -> Origin {
    let origin = Origin::computer(Activator::Text);
    match caller.principal() {
        Some(principal) => origin.of(principal),
        None => origin,
    }
}

async fn work_notes(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkSaid> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let text = body.get("text").and_then(Value::as_str).unwrap_or_default();
    let pack = super::pack::of(talk.lang(COMPUTER));
    let said =
        talk.add(typed(&caller), text, Some(&id), false).await.unwrap_or_else(|refusal| refusal.for_person(pack));
    Ok(ok(WorkSaid { said }))
}

async fn work_do(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkSaid> {
    let principal = caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default();
    let pack = super::pack::of(talk.lang(COMPUTER));
    if action == "answer" && body.get("answer").and_then(Value::as_str) != Some("details") {
        may_answer(&talk, principal, &work)?;
    }
    if action == "answer" {
        // A system's question that expects a choice or words (docs/plans/onboarding-computer.md, part I).
        let reply = match body.get("answer").and_then(Value::as_str).unwrap_or_default() {
            "choice" => {
                let index = body
                    .get("choice")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ApiError::field("choice", crate::tr!("choice — номер варианта, с нуля")))?;
                Some(super::system::Reply::Choice(index as usize))
            }
            "free" => {
                let text = body.get("text").and_then(Value::as_str).map(str::trim).unwrap_or_default();
                if text.is_empty() {
                    return Err(ApiError::field("text", crate::tr!("text — слова ответа")));
                }
                Some(super::system::Reply::Free(text.chars().take(2000).collect()))
            }
            _ => None,
        };
        if let Some(reply) = reply {
            let said = talk
                .reply_work(typed(&caller), &id, reply)
                .await
                .ok_or_else(|| ApiError::conflict(crate::tr!("Работа ничего не спрашивает.")))?;
            return Ok(ok(WorkSaid { said }));
        }
        let answer = match body.get("answer").and_then(Value::as_str).unwrap_or_default() {
            "yes" => Answer::Yes,
            "fit" => Answer::Fit,
            "no" => Answer::No,
            "park" => Answer::Park,
            "details" => Answer::Details,
            // A limit's question (stage 5 of docs/plans/work-systems.md): a cheaper set, another system (`to`).
            "switch" => Answer::Switch,
            "hand" => Answer::HandTo { to: body.get("to").and_then(Value::as_str).unwrap_or_default().to_string() },
            _ => {
                return Err(ApiError::field(
                    "answer",
                    crate::tr!("ответ — yes, fit, no, park, details, switch, hand, choice или free"),
                ))
            }
        };
        let said = talk
            .answer_work(typed(&caller), &id, answer)
            .await
            .ok_or_else(|| ApiError::conflict(crate::tr!("Работа ничего не спрашивает.")))?;
        return Ok(ok(WorkSaid { said }));
    }
    let said = talk.act(&typed(&caller), action, Some(&id)).await.unwrap_or_else(|refusal| refusal.for_person(pack));
    Ok(ok(WorkSaid { said }))
}

/// Whether this person may answer a work's question («да» and the rest; «подробнее» is anyone's): a work of a
/// project's chat is answered by who began it or by an admin (docs/plans/widgets-apps.md, stage 2). A work begun with
/// no person (a station's voice, a timer) and any work outside a project is anyone's who may use the apps.
fn may_answer(talk: &TalkLayer, principal: &Principal, work: &Work) -> Result<(), ApiError> {
    let Some(thread) = work.origin.thread.as_deref() else { return Ok(()) };
    let project = talk
        .chat()
        .and_then(|chat| super::threads::thread(chat.db(), thread).ok().flatten())
        .is_some_and(|thread| thread.kind == super::threads::ThreadKind::Project);
    let starter = work.origin.who.as_deref();
    if !project || can(Some(principal), SETTINGS_EDIT) || starter.is_none_or(|who| who == principal.name) {
        return Ok(());
    }
    Err(ApiError::forbidden(crate::tr!("Ответить может тот, кто начал работу, или администратор.")))
}

/// The chat `?thread=` names, when the caller sees it (none asked: none). Not seen: 404, as for any chat.
fn thread_asked(
    talk: &TalkLayer,
    caller: &Caller,
    query: &HashMap<String, String>,
) -> Result<Option<String>, ApiError> {
    let Some(wanted) = query.get("thread").map(|thread| thread.trim()).filter(|thread| !thread.is_empty()) else {
        return Ok(None);
    };
    let principal = caller.signed_in()?;
    let chat = talk.chat().ok_or_else(|| ApiError::not_found(crate::tr!("Такого чата нет.")))?;
    Ok(Some(chat.thread_for(principal, Some(wanted))?.id))
}

/// Whether a work was asked for in this chat (none: any work).
fn in_thread(work: &Work, thread: Option<&str>) -> bool {
    thread.is_none_or(|thread| work.origin.thread.as_deref() == Some(thread))
}

/// Who a work can be handed to.
#[derive(Debug, Serialize)]
struct WorkTakers {
    takers: Vec<super::handoff::TakerItem>,
}

async fn work_takers(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<WorkTakers> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    Ok(ok(WorkTakers { takers: talk.takers_of(&work) }))
}

/// What a handoff said, and the question it asks first, if any (`cloud`).
#[derive(Debug, Serialize)]
struct WorkHanded {
    said: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    asks: Option<&'static str>,
}

async fn work_hand(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkHanded> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let to = body.get("to").and_then(Value::as_str).map(str::trim).filter(|to| !to.is_empty());
    let to = to.ok_or_else(|| ApiError::field("to", crate::tr!("Скажите, кому передать работу.")))?;
    let cloud = body.get("cloud").and_then(Value::as_bool).unwrap_or(false);
    // A new choice answers the cloud question asked before about this work: only the one this call asks is reported.
    let cloud_asked =
        |question: &super::asked::Question| question.kind == super::asked::Kind::Cloud && question.work == id;
    if talk.asked.open(COMPUTER).is_some_and(|question| cloud_asked(&question)) {
        talk.asked.take_of(COMPUTER, &id);
    }
    let pack = super::pack::of(talk.lang(COMPUTER));
    let said = talk.hand(typed(&caller), &id, Some(to), cloud).await.unwrap_or_else(|refusal| refusal.for_person(pack));
    let asks = talk.asked.open(COMPUTER).filter(|question| cloud_asked(question)).map(|_| "cloud");
    Ok(ok(WorkHanded { said, asks }))
}

/// The router's deals of a work, the newest first: those since it began — an older work with the same id is not it.
#[derive(Debug, Serialize)]
struct WorkDealList {
    deals: Vec<crate::router::Deal>,
}

async fn work_deals(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(router): Uses<Arc<crate::router::Router>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<WorkDealList> {
    caller.permitted(SETTINGS_EDIT)?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let asked = DealsQuery {
        work: Some(work.id.clone()),
        from: Some(work.started_at.saturating_sub(SINCE_SLACK_MS)),
        limit: Some(crate::router::deals::LIST_MAX),
        ..DealsQuery::default()
    };
    Ok(ok(WorkDealList { deals: router.deals.list(&asked)? }))
}

/// The block «Сейчас» as a device's brain gets it.
#[derive(Debug, Serialize)]
struct Now {
    device: String,
    text: String,
}

async fn now(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Now> {
    caller.permitted(&use_of(CapabilityName::Chat))?;
    let device =
        query.get("device").map(|device| device.trim()).filter(|device| !device.is_empty()).unwrap_or(COMPUTER);
    // In the language the talk speaks on the device: its latest phrase's, else its character's.
    Ok(ok(Now { device: device.to_string(), text: talk.now(device, talk.lang(device)) }))
}

async fn works(
    Uses(parts): Uses<Parts>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Vec<WorkItem>> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    // A work whose run ended without its end reaching the record is settled before it is shown.
    parts.talk.settle();
    // A project's works (`?thread=`): its desk's cards (docs/plans/widgets-apps.md, stage 2).
    let thread = thread_asked(&parts.talk, &caller, &query)?;
    let thread = thread.as_deref();
    let shelf = Shelf::new(&parts, &caller);
    if query.get("waiting").is_some_and(|waiting| waiting == "1" || waiting == "true") {
        let waiting = parts.talk.waiting().into_iter().filter(|work| in_thread(work, thread));
        return Ok(ok(waiting.map(|work| shelf.item(work)).collect()));
    }
    let device = query.get("device").map(String::as_str).filter(|device| !device.is_empty());
    let state = match query.get("state").map(String::as_str).filter(|state| !state.is_empty()) {
        Some(state) => Some(
            WorkState::parse(state)
                .ok_or_else(|| ApiError::field("state", crate::tr!("нет такого состояния работы")))?,
        ),
        None => None,
    };
    let mut groups = Vec::new();
    for name in query.get("group").map(String::as_str).unwrap_or_default().split(',').map(str::trim) {
        if name.is_empty() {
            continue;
        }
        let group = Group::parse(name)
            .ok_or_else(|| ApiError::field("group", crate::tr!("группы работ — going, queued, asking, recent")))?;
        groups.push(group);
    }
    // The groups are picked before the rest is looked up: the deals are read only for the works shown.
    let mut items: Vec<WorkItem> = parts
        .talk
        .works()
        .all(device, state)
        .into_iter()
        .filter(|work| in_thread(work, thread))
        .filter(|work| groups.is_empty() || groups.contains(&shelf.group(work)))
        .map(|work| shelf.item(work))
        .collect();
    // The recent ones by their end: a work begun long ago may have ended a minute ago.
    if !groups.is_empty() && groups.iter().all(|group| *group == Group::Recent) {
        items.sort_by_key(|item| std::cmp::Reverse(item.work.ended_at.unwrap_or(item.work.updated_at)));
    }
    Ok(ok(items))
}

async fn work(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<WorkItem> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    parts.talk.settle();
    let work = parts.talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    Ok(ok(Shelf::new(&parts, &caller).item(work)))
}

/// A deal's `at` is when its answer ended: never before its work began. A second of slack for the clock's step.
const SINCE_SLACK_MS: u64 = 1000;

/// Where a work stands on the page «Работы» (docs/plans/router-and-works.md, decision 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Group {
    /// Its executor is at it.
    Going,
    /// It waits in the queue (`wait` says why); later also a plan's limit or a budget.
    Queued,
    /// Its question waits for the person: «Ждёт вас».
    Asking,
    /// Ended: ready and decided, done, failed, stopped, interrupted — kept a month.
    Recent,
}

impl Group {
    fn parse(text: &str) -> Option<Group> {
        match text {
            "going" => Some(Group::Going),
            "queued" => Some(Group::Queued),
            "asking" => Some(Group::Asking),
            "recent" => Some(Group::Recent),
            _ => None,
        }
    }
}

/// Why a work waits in the queue: `busy` — as many of its kind go on as may at once; `soon` — a new one by voice
/// came from its device less than two minutes ago, `until` then; `day` — ten new ones by voice today; `next` — its
/// turn is now. `ahead` — how many of its kind wait before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Wait {
    why: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    until: Option<u64>,
    ahead: usize,
}

/// What a work's deals spent: their number, tokens and dollars (`usdMicro` of the priced ones; `unpriced` — how many
/// had no price).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Spending {
    deals: u64,
    tokens: crate::router::Tokens,
    usd_micro: u64,
    unpriced: u64,
}

/// A work as the page «Работы» shows it: the record, and what goes with it now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkItem {
    #[serde(flatten)]
    work: Work,
    group: Group,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait: Option<Wait>,
    /// What an app's agent is at: `thinking`, `writing`, `reading`, `checking`, `trying`, `phrase`, `docs`, `journal`.
    #[serde(skip_serializing_if = "Option::is_none")]
    doing: Option<&'static str>,
    /// The executor's own words of where a background work is: the tool's step, the task's percent and words.
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<String>,
    /// Who answers it: the last round heard while it goes on, else its newest deal. The admin's only.
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<crate::router::Answered>,
    /// What its deals spent. The admin's only.
    #[serde(skip_serializing_if = "Option::is_none")]
    spent: Option<Spending>,
}

/// What the works are matched with for the page: the questions waiting, the queue, the router for the admin.
struct Shelf<'a> {
    parts: &'a Parts,
    asking: std::collections::HashSet<String>,
    queued: Vec<Work>,
    admin: bool,
}

impl<'a> Shelf<'a> {
    fn new(parts: &'a Parts, caller: &Caller) -> Shelf<'a> {
        let asking = parts.talk.waiting().into_iter().map(|work| work.id).collect();
        let mut queued = parts.talk.works().all(None, Some(WorkState::Queued));
        queued.sort_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)));
        Shelf { parts, asking, queued, admin: caller.permitted(SETTINGS_EDIT).is_ok() }
    }

    /// Where a work stands: going, in the queue, asking — as «Ждёт вас» counts it — or recent.
    fn group(&self, work: &Work) -> Group {
        // A work in a folder going on may ask too: a plan's limit, «подождать или остановить?».
        if self.asking.contains(&work.id) {
            Group::Asking
        } else if work.going() {
            Group::Going
        } else if work.state.queued() {
            Group::Queued
        } else {
            Group::Recent
        }
    }

    fn item(&self, work: Work) -> WorkItem {
        let group = self.group(&work);
        let wait = (group == Group::Queued).then(|| self.wait(&work));
        let executor = self.parts.talk.executor(&work.executor);
        let (doing, step) = match (&executor, group) {
            (Some(executor), Group::Going) if work.kind == APP => (executor.status(&work).map(doing_name), None),
            (Some(executor), Group::Going | Group::Asking) if work.going() => (None, executor.details(&work)),
            _ => (None, None),
        };
        let (model, spent) = if self.admin { self.spending(&work) } else { (None, None) };
        WorkItem { work, group, wait, doing, step, model, spent }
    }

    /// Why a work waits: what the limits say of it now, as the queue asks them (layer.rs, `run_queue`).
    fn wait(&self, work: &Work) -> Wait {
        let ahead =
            self.queued.iter().take_while(|other| other.id != work.id).filter(|other| other.kind == work.kind).count();
        let (why, until) = match self.parts.talk.works().may_start_kind(&work.kind, &work.origin, work.again, now_ms())
        {
            // A build waits for its builder's place (builds.rs).
            Ok(()) if work.kind == APP && !self.parts.talk.build_could_start(work) => ("busy", None),
            Ok(()) => ("next", None),
            Err(Refused::Busy) => ("busy", None),
            Err(Refused::TooSoon(ms)) => ("soon", Some(now_ms() + ms)),
            Err(Refused::Enough) => ("day", None),
        };
        Wait { why, until, ahead }
    }

    /// Who answers a work and what its deals spent: the router's journal since the work began.
    fn spending(&self, work: &Work) -> (Option<crate::router::Answered>, Option<Spending>) {
        let deals = match self.parts.router.deals.of_work(&work.id, work.started_at.saturating_sub(SINCE_SLACK_MS)) {
            Ok(deals) => deals,
            Err(error) => {
                tracing::warn!(target: "talk", "the deals of work {} are not read: {error}", work.id);
                return (None, None);
            }
        };
        let heard = work.going().then(|| self.parts.router.last_heard(&work.id)).flatten();
        let model = heard.or(deals.last);
        let sums = deals.sums;
        let spent = (sums.deals > 0).then_some(Spending {
            deals: sums.deals,
            tokens: sums.tokens,
            usd_micro: sums.usd_micro,
            unpriced: sums.unpriced,
        });
        (model, spent)
    }
}

/// What an app's agent is at, by name for the panel's words.
fn doing_name(doing: Doing) -> &'static str {
    match doing {
        Doing::Thinking => "thinking",
        Doing::Writing => "writing",
        Doing::Reading => "reading",
        Doing::Checking => "checking",
        Doing::Trying => "trying",
        Doing::Phrase => "phrase",
        Doing::Docs => "docs",
        Doing::Journal => "journal",
    }
}

/// One phrase at most this long: the panel asks for an answer phrase by phrase.
pub const MAX_PHRASE: usize = 600;

pub const NO_VOICE: &str = "Голос не выбран: выберите его в «Настройки» → «Голос и слух».";
pub const VOICE_STARTING: &str = "Голос запускается: попробуйте через несколько секунд.";

/// The voice a phrase is asked in (`voice` of `POST /api/v1/talk/speech`, «Послушать»): none — the household's own;
/// `{modelId, voiceId?}` — a card of the computer's catalog, as the panel lists it; `{cloud}` — a voice of the cloud.
fn asked_voice(value: Option<&Value>) -> Result<Option<AskedVoice>, ApiError> {
    let wrong = || ApiError::field("voice", crate::tr!("voice — объект с modelId и voiceId или с cloud"));
    let text = |value: &Value, field: &str| {
        value.get(field).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
    };
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value @ Value::Object(_)) => {
            if let Some(model_id) = text(value, "modelId") {
                return Ok(Some(AskedVoice::Catalog { model_id, voice_id: text(value, "voiceId") }));
            }
            text(value, "cloud").map(|voice| Some(AskedVoice::Cloud(voice))).ok_or_else(wrong)
        }
        Some(_) => Err(wrong()),
    }
}

/// Why the asked voice says nothing here, in words.
fn not_here(why: NotHere) -> ApiError {
    match why {
        NotHere::Alice => ApiError::conflict(crate::tr!("Голос Алисы звучит только на колонке.")),
        NotHere::Unknown => ApiError::not_found(crate::tr!("Такого голоса нет.")),
        NotHere::OwnNotChosen => {
            ApiError::conflict(crate::tr!("Свой голос звучит здесь, когда он выбран. Послушайте его образец."))
        }
        NotHere::NoServer => ApiError::conflict(crate::tr!("На этом компьютере нет сервера голосов.")),
        NotHere::NoCloud => ApiError::conflict(crate::tr!("Голос в облаке не настроен.")),
        NotHere::Shut => ApiError::conflict(crate::tr!(
            "Облака закрыты регулятором «Что может уходить из дома»: этот голос сейчас не звучит."
        )),
    }
}

/// A phrase said by the household's own voice, as a WAV the panel plays; with `voice`, by that voice
/// (docs/plans/one-interface.md, stage 10: «Послушать» at a voice without a sample).
async fn speech(Uses(parts): Uses<Parts>, caller: Caller, Body(body): Body<Value>) -> Result<Response, ApiError> {
    caller.permitted(&use_of(CapabilityName::Chat))?;
    let text = body.get("text").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return Err(ApiError::bad_request(crate::tr!("Нет текста.")));
    }
    if text.chars().count() > MAX_PHRASE {
        return Err(ApiError::bad_request(crate::tr!("Фраза длиннее {max} знаков.", max = MAX_PHRASE)));
    }
    let voice = match asked_voice(body.get("voice"))? {
        Some(asked) => parts.voice.sampler(&asked).map_err(not_here)?,
        None => Sampler::Chosen(parts.voice.for_computer().ok_or_else(|| ApiError::conflict(NO_VOICE))?),
    };
    // The panel going away (a new «Сказать», the × of the strip) drops the request, and that stops the synthesis.
    let cancel = tokio_util::sync::CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    let wav = voice.wav(text, &cancel).await.map_err(|error| {
        if crate::speech::tts::own_speech::is_unreachable(&error) {
            return ApiError::conflict(VOICE_STARTING);
        }
        let why: String = parts.secrets.redact(&format!("{error:#}")).chars().take(200).collect();
        ApiError::bad_gateway(crate::tr!("Голос не ответил: {why}", why = why))
    })?;
    let mut response = (StatusCode::OK, wav).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn voice_input(Uses(settings): Uses<Arc<SettingsService>>, caller: Caller) -> ApiResult<VoiceInput> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(input::current(&settings)))
}

async fn set_voice_input(
    Uses(OnStation(station)): Uses<OnStation>,
    Uses(modes): Uses<Arc<ModeService>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<VoiceInput> {
    caller.permitted(STATION_MODE)?;
    Ok(ok(input::choose(&modes, &settings, station, body.get("input"), caller.actor())?))
}

/// The whole answer, for a caller that does not read a stream.
#[derive(Debug, Serialize)]
struct Said {
    said: String,
    by: &'static str,
    /// The panel's action «Чутьё» `command` picked among the phrases on its screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    asks: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    remind: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dropped: bool,
}

/// The ids of the held files a message carries (`files`), and those of a closed folder given to the model in the
/// cloud (`given`): docs/plans/chat-attach.md, 3.3.
fn files_of(body: &Value) -> Result<(Vec<String>, Vec<String>), ApiError> {
    let ids = |key: &str| -> Vec<String> {
        body.get(key)
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    };
    let files = ids("files");
    if files.len() > super::attach::MOST_FILES {
        return Err(ApiError::field(
            "files",
            crate::tr!("Не больше {most} файлов за раз.", most = super::attach::MOST_FILES),
        ));
    }
    Ok((files, ids("given")))
}

/// The phrase as the body gave it: what cannot be read is left out, never guessed. A message with files may have no
/// words.
fn turn_of(body: &Value) -> Result<Turn, ApiError> {
    let text: String = body
        .get("text")
        .and_then(Value::as_str)
        .map(|text| text.trim().chars().take(MAX_TEXT).collect())
        .unwrap_or_default();
    let with_files = body.get("files").and_then(Value::as_array).is_some_and(|files| !files.is_empty());
    if text.is_empty() && !with_files {
        return Err(ApiError::bad_request(crate::tr!("Скажите или напишите что-нибудь.")));
    }
    let place = |value: &str| match value {
        "home" => Some(Place::Own),
        "cloud" => Some(Place::Cloud),
        _ => None,
    };
    let heard = body.get("heard").and_then(|heard| match heard {
        Value::String(by) => place(by).map(|by| Heard { by, ms: None, what: None }),
        Value::Object(heard) => Some(Heard {
            by: heard.get("by").and_then(Value::as_str).and_then(place)?,
            ms: heard.get("ms").and_then(Value::as_u64),
            what: heard.get("what").and_then(Value::as_str).map(str::to_string),
        }),
        _ => None,
    });
    // A phrase somebody heard was said: after the button unless the body says it answers a question.
    let fallback = if heard.is_some() { Activator::Button } else { Activator::Text };
    let activator = body.get("via").and_then(Value::as_str).and_then(Activator::parse).unwrap_or(fallback);
    let mut origin = Origin::computer(activator);
    // Why the microphone opened by itself: the closed window's reason (an old panel says none — its question's).
    if activator == Activator::Answer {
        origin.why = Some(body.get("why").and_then(Value::as_str).and_then(Why::parse).unwrap_or(Why::Question));
    }
    Ok(Turn {
        text,
        origin,
        heard,
        voice: body.get("voice").and_then(Value::as_bool) == Some(true),
        fresh: body.get("fresh").and_then(Value::as_bool) == Some(true),
        tools: crate::skills::tools::ToolsKind::Conversation,
        files: Vec::new(),
    })
}

async fn talk(
    Uses(parts): Uses<Parts>,
    Uses(thinking): Uses<Arc<crate::thinking::OurThinking>>,
    Uses(chat): Uses<Arc<super::chat::Chat>>,
    Uses(dispatch): Uses<Arc<crate::dispatch::Dispatch>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Body<Value>,
) -> Result<Response, ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let mut turn = turn_of(&body)?;
    // The chat it is said in (docs/plans/own-agent/home-agent.md): the project the panel has open, else the person's
    // general chat. The works it begins report there.
    let thread = chat.thread_for(&principal, body.get("thread").and_then(Value::as_str))?;
    // The files held for this message go to the chat's folder now and are read for the model
    // (docs/plans/chat-attach.md, 3.2): a guest may not attach, a station takes no files.
    let (ids, given) = files_of(&body)?;
    if !ids.is_empty() {
        if principal.role == Some(crate::core::identity::Role::Guest) {
            return Err(ApiError::forbidden(crate::tr!("Гость не может добавлять файлы в чат.")));
        }
        let files =
            chat.files().ok_or_else(|| ApiError::conflict(crate::tr!("На колонке файлы в чат не добавить.")))?;
        turn.files = files.take(&principal, &thread, &ids, &given)?;
    }
    turn.origin.thread = Some(thread.id);
    // The panel on a phone says so: the chat signs the phrase «Телефон».
    let from_phone = body.get("from").and_then(Value::as_str) == Some(super::chat::PHONE);
    // The line's card: the files it carries, without their text.
    let card = (!turn.files.is_empty()).then(|| super::attach::card(&turn.files));
    // Through the door to ours when the setting says so for the panel's computer (docs/plans/thinking.md, M4). A
    // message with files goes to the talk's own chain: the door's phrase carries words only, and both keep one history
    // (`panel:<person>`), so a follow-up through the door still sees the files' text.
    let place = crate::thinking::settings::Where::of(crate::door::Kind::Computer, turn.voice);
    let ours =
        card.is_none() && thinking.settings().implementation(place) == crate::thinking::settings::Implementation::Ours;
    let ours = ours && parts.dialog.enabled();
    // The panel's phrases on screen (docs/plans/widgets-apps.md, stage 3): «Чутьё» `command` beside Thinking may pick
    // one, and its action comes back before the answer's end.
    let screen = crate::dispatch::command::screen_of(body.get("screen"));
    let device = turn.origin.device.clone();
    let watch = (ours && !screen.is_empty()).then(|| dispatch.screen(&device, screen));
    let talk = if ours {
        crate::thinking::panel::talk(&thinking, &principal, &turn)
    } else {
        super::begin(&parts, &principal, turn)?
    };
    let mut talk = match watch {
        Some((token, actions)) => with_actions(talk, actions, dispatch.clone(), device, token),
        None => talk,
    };
    let stream = headers
        .get(header::ACCEPT)
        .and_then(|accept| accept.to_str().ok())
        .is_some_and(|accept| accept.contains("text/event-stream"));
    if !stream {
        // The caller going away drops the guard, and that stops the answer.
        let _guard = talk.cancel.clone().drop_guard();
        let mut action = None;
        while let Some(event) = talk.events.recv().await {
            if let TalkEvent::Start { request, .. } = &event {
                chat.note_start(request, from_phone, card.clone());
            }
            match event {
                TalkEvent::Action { id } => action = Some(id),
                TalkEvent::Done { said, by, work, asks, remind, dropped, .. } => {
                    return Ok(ok(Said { said, by, action, work, asks, remind, dropped }).into_response())
                }
                TalkEvent::Error { message, .. } => return Err(ApiError::bad_gateway(message)),
                _ => {}
            }
        }
        return Err(ApiError::bad_gateway(crate::tr!("Ответ оборвался.")));
    }
    let guard = talk.cancel.drop_guard();
    let body = UnboundedReceiverStream::new(talk.events).map(move |event| {
        let _ = &guard;
        if let TalkEvent::Start { request, .. } = &event {
            chat.note_start(request, from_phone, card.clone());
        }
        let data = serde_json::to_string(&event).unwrap_or_else(|_| "{}".into());
        Ok::<_, Infallible>(format!("data: {data}\n\n"))
    });
    let mut response = (StatusCode::OK, axum::body::Body::from_stream(body)).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    Ok(response)
}

/// How long the answer's end waits for «Чутьё» `command` past the talk's start.
const ACTION_WAIT: std::time::Duration = std::time::Duration::from_millis(crate::dispatch::command::COMMAND_MS + 500);

/// The talk's events with the panel's actions among them: an action as soon as it is picked, and the answer's end held
/// until the command settled (its receiver closed), at most `ACTION_WAIT` from the start.
fn with_actions(
    mut talk: super::Talk,
    mut actions: tokio::sync::mpsc::UnboundedReceiver<String>,
    dispatch: Arc<crate::dispatch::Dispatch>,
    device: String,
    token: String,
) -> super::Talk {
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    let until = tokio::time::Instant::now() + ACTION_WAIT;
    let mut inner = std::mem::replace(&mut talk.events, events);
    tokio::spawn(async move {
        let mut open = true;
        loop {
            tokio::select! {
                event = inner.recv() => {
                    let Some(event) = event else { break };
                    if matches!(event, TalkEvent::Done { .. } | TalkEvent::Error { .. }) {
                        // Nothing took the screen (no phrase was decided on): it goes, and its receiver closes.
                        dispatch.unscreen(&device, &token);
                        while open {
                            match tokio::time::timeout_at(until, actions.recv()).await {
                                Ok(Some(id)) => {
                                    let _ = sender.send(TalkEvent::Action { id });
                                }
                                _ => open = false,
                            }
                        }
                    }
                    if sender.send(event).is_err() {
                        break;
                    }
                }
                action = actions.recv(), if open => match action {
                    Some(id) => {
                        let _ = sender.send(TalkEvent::Action { id });
                    }
                    None => open = false,
                },
            }
        }
    });
    talk
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;
    use crate::talk::system::stand_in::StandIn;
    use crate::talk::Via;

    #[test]
    fn reads_the_phrase_and_where_it_came_from() {
        let typed = turn_of(&json!({ "text": "  Который час?  " })).unwrap();
        assert_eq!(
            (typed.text.as_str(), typed.origin.activator, typed.origin.via),
            ("Который час?", Activator::Text, Via::Text)
        );
        assert_eq!((typed.heard, typed.voice, typed.fresh), (None, false, false));

        let said = turn_of(&json!({ "text": "Привет", "heard": "cloud", "voice": true, "fresh": true })).unwrap();
        assert_eq!(said.origin.activator, Activator::Button, "a phrase somebody heard was said after the button");
        assert_eq!(said.heard, Some(Heard { by: Place::Cloud, ms: None, what: None }));
        assert!(said.voice && said.fresh);

        let answer = turn_of(&json!({
            "text": "Да", "via": "answer", "heard": { "by": "home", "ms": 420, "what": "gigaam-v3" }
        }))
        .unwrap();
        assert_eq!((answer.origin.activator, answer.origin.device.as_str()), (Activator::Answer, "computer"));
        assert_eq!(answer.heard, Some(Heard { by: Place::Own, ms: Some(420), what: Some("gigaam-v3".into()) }));

        assert_eq!(turn_of(&json!({ "text": "Да", "heard": "the moon", "via": "word" })).unwrap().heard, None);
        assert_eq!(turn_of(&json!({ "text": "я".repeat(1500) })).unwrap().text.chars().count(), MAX_TEXT);
        for empty in [json!({}), json!({ "text": "  " }), json!({ "text": 5 })] {
            let refused = turn_of(&empty).unwrap_err();
            assert_eq!((refused.status.as_u16(), refused.message.as_str()), (400, "Скажите или напишите что-нибудь."));
        }
    }

    /// «Послушать» (docs/plans/one-interface.md, stage 10): the voice a phrase is asked in, by the ids the panel lists.
    #[test]
    fn reads_the_voice_a_phrase_is_asked_in() {
        assert_eq!(asked_voice(None).unwrap(), None);
        assert_eq!(asked_voice(Some(&Value::Null)).unwrap(), None);
        let catalog = json!({ "modelId": "piper-ru_RU-denis-medium", "voiceId": "piper-ru_RU-denis-medium/denis" });
        assert_eq!(
            asked_voice(Some(&catalog)).unwrap(),
            Some(AskedVoice::Catalog {
                model_id: "piper-ru_RU-denis-medium".into(),
                voice_id: Some("piper-ru_RU-denis-medium/denis".into())
            })
        );
        assert_eq!(
            asked_voice(Some(&json!({ "modelId": "silero-v5-ru", "voiceId": " " }))).unwrap(),
            Some(AskedVoice::Catalog { model_id: "silero-v5-ru".into(), voice_id: None })
        );
        assert_eq!(asked_voice(Some(&json!({ "cloud": "coral" }))).unwrap(), Some(AskedVoice::Cloud("coral".into())));
        for wrong in [json!("denis"), json!({}), json!({ "modelId": "" }), json!({ "cloud": 1 })] {
            assert_eq!(asked_voice(Some(&wrong)).unwrap_err().status.as_u16(), 400, "{wrong}");
        }
        assert_eq!(not_here(NotHere::Unknown).status.as_u16(), 404);
        assert_eq!(not_here(NotHere::Alice).status.as_u16(), 409);
    }

    /// The gateway around a handler, as a test sees it: nobody signs in by a key.
    pub(crate) struct Gateless;

    impl crate::platform::http::Gate for Gateless {
        fn home_networks(&self) -> &[String] {
            &[]
        }
        fn panel_remote(&self) -> bool {
            false
        }
        fn peer_key(&self) -> Option<&str> {
            None
        }
        fn knows_person(&self, _id: &str) -> bool {
            false
        }
        fn authenticate(
            &self,
            _authorization: Option<&str>,
        ) -> Result<Option<crate::core::identity::Principal>, ApiError> {
            Ok(None)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// Ours, as the contract sees it: the work folder «Сайт» as a place.
    struct Ours;

    #[async_trait::async_trait]
    impl crate::talk::system::WorkSystem for Ours {
        fn id(&self) -> String {
            crate::talk::system::DUOWAVE.into()
        }
        fn about(&self) -> crate::talk::system::About {
            crate::talk::system::About {
                id: crate::talk::system::DUOWAVE.into(),
                title: "DuoWave".into(),
                names: Vec::new(),
                to: None,
                plug: "ours".into(),
                protocol: None,
                version: None,
                cloud: false,
            }
        }
        async fn ready(&self) -> crate::talk::system::SystemReady {
            crate::talk::system::SystemReady::yes()
        }
        fn can(&self) -> crate::talk::system::Can {
            crate::talk::system::Can { places: true, ..crate::talk::system::Can::default() }
        }
        async fn places(&self) -> Vec<crate::talk::system::Place> {
            let site =
                crate::talk::system::Place {
                    id: "sayt".into(), title: "Сайт".into(), path: Some("/work/site".into())
                };
            vec![site]
        }
    }

    /// A home with bb at home and t3 in the cloud, and a work of bb in «Сайт»: its id, and the two systems.
    async fn home_with_a_work() -> (Arc<TalkLayer>, String, Arc<StandIn>, Arc<StandIn>) {
        let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(Ours));
        let bb = Arc::new(StandIn::full("bb"));
        let mut t3 = StandIn::full("t3");
        t3.cloud = true;
        let t3 = Arc::new(t3);
        systems.add(bb.clone());
        systems.add(t3.clone());
        crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let (_, work) = layer.begin_in_system(admin(), "bb", "sayt", "Сайт", "сделай тёмную тему", None).unwrap();
        for _ in 0..200 {
            if !bb.tasks().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(bb.tasks(), ["сделай тёмную тему"], "no lessons with no database");
        (layer, work.id, bb, t3)
    }

    fn admin() -> Origin {
        Origin::computer(Activator::Text).of(&principal())
    }

    fn principal() -> crate::core::identity::Principal {
        crate::core::identity::principal::user_principal("u1", "Админ", crate::core::identity::Role::Admin, None)
    }

    /// A home with a database and its chat: a project of the household's (made at a station) and one person's own,
    /// and works begun in them by people.
    fn home_with_projects() -> (Arc<TalkLayer>, Arc<crate::talk::chat::Chat>, String, String) {
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let layer = TalkLayer::new(Some(db.clone()), events.clone());
        let chat = crate::talk::chat::Chat::new(db, events, layer.clone(), None);
        let household = crate::core::identity::principal::household_principal(crate::core::identity::Role::Admin, None);
        let cafe = chat.create_project(&household, "Кофейня").unwrap().id;
        let own = chat.create_project(&person("u-barista", "Бариста"), "Своё").unwrap().id;
        (layer, chat, cafe, own)
    }

    fn person(id: &str, name: &str) -> crate::core::identity::Principal {
        crate::core::identity::principal::user_principal(id, name, crate::core::identity::Role::Member, None)
    }

    fn begun(layer: &TalkLayer, by: &crate::core::identity::Principal, thread: Option<&str>) -> Work {
        layer.works().create(crate::talk::works::NewWork {
            kind: "app",
            face: None,
            executor: "workshop".into(),
            target: None,
            title: "Выручка".into(),
            brief: "Выручка за день".into(),
            origin: Origin::computer(Activator::Text).of(by).in_thread(thread.map(str::to_string)),
            again: false,
        })
    }

    /// docs/plans/widgets-apps.md, stage 2: a project's desk reads its works by `?thread=`, only by who sees it.
    #[test]
    fn works_of_a_thread_only_for_who_sees_it() {
        let (layer, _chat, cafe, own) = home_with_projects();
        let barista = person("u-barista", "Бариста");
        let cook = person("u-cook", "Повар");
        let at_cafe = begun(&layer, &barista, Some(&cafe));
        let at_own = begun(&layer, &barista, Some(&own));
        let anywhere = begun(&layer, &cook, None);
        let caller = |who: &crate::core::identity::Principal| Caller::local(Arc::new(Gateless), Some(who.clone()));
        let asked = |thread: &str| HashMap::from([("thread".to_string(), thread.to_string())]);
        let shown = |who: &crate::core::identity::Principal, thread: &str| -> Result<Vec<String>, u16> {
            let thread =
                thread_asked(&layer, &caller(who), &asked(thread)).map_err(|refused| refused.status.as_u16())?;
            Ok(layer
                .works()
                .all(None, None)
                .into_iter()
                .filter(|work| in_thread(work, thread.as_deref()))
                .map(|work| work.id)
                .collect())
        };
        assert_eq!(shown(&cook, &cafe), Ok(vec![at_cafe.id.clone()]), "the home's project: everyone's");
        assert_eq!(shown(&barista, &own), Ok(vec![at_own.id.clone()]));
        assert_eq!(shown(&cook, &own), Err(404), "another person's project");
        assert_eq!(shown(&cook, "t-000000000000"), Err(404));
        assert_eq!(thread_asked(&layer, &caller(&cook), &HashMap::new()).unwrap(), None, "no thread: every work");
        assert!(in_thread(&anywhere, None) && !in_thread(&anywhere, Some(&cafe)));
        let nobody = thread_asked(&layer, &Caller::local(Arc::new(Gateless), None), &asked(&cafe));
        assert_eq!(nobody.err().map(|refused| refused.status.as_u16()), Some(401));
    }

    /// docs/plans/widgets-apps.md, stage 2: a project's work is answered by who began it or by an admin; «подробнее»
    /// by anyone; a work outside a project, or begun by nobody, by anyone who may use the apps.
    #[tokio::test]
    async fn only_the_starter_or_an_admin_answers_a_project_work() {
        let (layer, _chat, cafe, _) = home_with_projects();
        let barista = person("u-barista", "Бариста");
        let cashier = person("u-cashier", "Кассир");
        let admin = principal();
        let at_cafe = begun(&layer, &barista, Some(&cafe));
        let at_home = begun(&layer, &barista, None);
        let by_station = layer.works().create(crate::talk::works::NewWork {
            origin: Origin::station("kitchen", true).in_thread(Some(cafe.clone())),
            ..crate::talk::works::NewWork {
                kind: "app",
                face: None,
                executor: "workshop".into(),
                target: None,
                title: "Остатки".into(),
                brief: "Остатки".into(),
                origin: Origin::computer(Activator::Text),
                again: false,
            }
        });
        let answer = |who: &crate::core::identity::Principal, work: &str, answer: &str| {
            let caller = Caller::local(Arc::new(Gateless), Some(who.clone()));
            work_do(
                Uses(layer.clone()),
                caller,
                Path(work.to_string()),
                Body(json!({ "action": "answer", "answer": answer })),
            )
        };
        let status = |result: ApiResult<WorkSaid>| result.err().map_or(200, |refused| refused.status.as_u16());
        // Nothing is asked here: 409 says the rule let the answer through.
        assert_eq!(status(answer(&barista, &at_cafe.id, "yes").await), 409, "who began it");
        assert_eq!(status(answer(&admin, &at_cafe.id, "no").await), 409, "an admin");
        let refused = answer(&cashier, &at_cafe.id, "yes").await.err().unwrap();
        assert_eq!(
            (refused.status.as_u16(), refused.message.as_str()),
            (403, "Ответить может тот, кто начал работу, или администратор.")
        );
        assert_eq!(status(answer(&cashier, &at_cafe.id, "choice").await), 403, "a choice is an answer too");
        assert_ne!(status(answer(&cashier, &at_cafe.id, "details").await), 403, "«подробнее» is anyone's");
        assert_eq!(status(answer(&cashier, &at_home.id, "yes").await), 409, "outside a project: anyone's");
        assert_eq!(status(answer(&cashier, &by_station.id, "yes").await), 409, "begun by nobody: anyone's");
    }

    /// «Передать…» on the work page (docs/plans/course-and-lessons.md, section 3): the takers listed; a system in the
    /// cloud asks first when the folder was only ever worked on at home — `asks: cloud` with the question; `cloud:
    /// true` (the person agreed) hands it over. By voice: «нет» keeps it home, «да» hands it over.
    #[tokio::test]
    async fn a_work_is_handed_by_the_page_and_the_cloud_asks_first() {
        let caller = || Caller::local(Arc::new(Gateless), Some(principal()));
        let hand = |layer: &Arc<TalkLayer>, id: &str, body: Value| {
            work_hand(Uses(layer.clone()), caller(), Path(id.to_string()), Body(body))
        };
        let (layer, id, bb, t3) = home_with_a_work().await;
        let listed = work_takers(Uses(layer.clone()), caller(), Path(id.clone())).await.unwrap().1;
        let takers: Vec<(&str, &str)> =
            listed.takers.iter().map(|taker| (taker.id.as_str(), taker.title.as_str())).collect();
        assert_eq!(takers, [("t3", "Stand-in t3")], "bb goes on with it: not offered");
        let none = work_takers(Uses(layer.clone()), caller(), Path("404".into())).await;
        assert_eq!(none.err().map(|refused| refused.status.as_u16()), Some(404));
        let nobody = hand(&layer, &id, json!({})).await;
        assert_eq!(nobody.err().map(|refused| refused.status.as_u16()), Some(400));

        let asked = hand(&layer, &id, json!({ "to": "t3" })).await.unwrap().1;
        assert_eq!(asked.said, "В облако уйдут задача и изменения. Отдать работу Stand-in t3?");
        assert_eq!(asked.asks, Some("cloud"));
        assert!(t3.tasks().is_empty(), "nothing given before the answer");
        let said = layer.answer(admin(), &id, super::super::asked::Kind::Cloud, false, Answer::No).await;
        assert_eq!(said, "Хорошо, работа остаётся дома.");
        assert!(layer.works().get(&id).is_some_and(|work| work.going()), "bb goes on");

        let handed = hand(&layer, &id, json!({ "to": "t3", "cloud": true })).await.unwrap().1;
        assert_eq!(handed.said, "Передала Stand-in t3: «Сделай тёмную тему». Здесь работу остановила.");
        assert_eq!(handed.asks, None);
        for _ in 0..200 {
            if !t3.tasks().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let given = t3.tasks().pop().unwrap_or_default();
        assert!(given.starts_with(&format!("[duowave-handoff work={id} from=bb course=")), "{given}");
        assert!(layer.works().get(&id).is_some_and(|work| !work.going()), "bb's work stopped");
        assert_eq!(bb.tasks().len(), 1);

        // By voice: «да» to the question hands it over.
        let (layer, id, _bb, t3) = home_with_a_work().await;
        let asked = hand(&layer, &id, json!({ "to": "Stand-in t3" })).await.unwrap().1;
        assert_eq!(asked.asks, Some("cloud"));
        let said = layer.answer(admin(), &id, super::super::asked::Kind::Cloud, false, Answer::Yes).await;
        assert_eq!(said, "Передала Stand-in t3: «Сделай тёмную тему». Здесь работу остановила.");
        for _ in 0..200 {
            if !t3.tasks().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(t3.tasks().len(), 1);
        // The folder has known the cloud since: the next work goes there with no question.
        let (_, other) = layer.begin_in_system(admin(), "bb", "sayt", "Сайт", "добавь футер", None).unwrap();
        let handed = hand(&layer, &other.id, json!({ "to": "t3" })).await.unwrap().1;
        assert_eq!(handed.said, "Передала Stand-in t3: «Добавь футер». Здесь работу остановила.");
        assert_eq!(handed.asks, None);
    }

    /// A failed end offers another system (docs/plans/course-and-lessons.md, section 3), never hands it by itself:
    /// «да» hands it to the one offered (here in the cloud: asked first), «нет» leaves it.
    #[tokio::test]
    async fn a_failed_work_offers_another_system_and_hands_only_on_yes() {
        use super::super::asked::Kind;
        use crate::talk::system::{SystemState, WorkSystem};
        let (layer, id, bb, t3) = home_with_a_work().await;
        let theirs = bb.list().await[0].id.clone();
        bb.end(&theirs, SystemState::Failed, "сборка упала");
        let mut question = None;
        for _ in 0..200 {
            question = layer.works().get(&id).and_then(|work| work.question);
            if question.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let question = question.expect("asked");
        assert!(question.text.ends_with("Передать Stand-in t3?"), "{}", question.text);
        assert_eq!((question.kind, question.offers.len()), (Some(Kind::Hand), 1));
        assert!(t3.tasks().is_empty(), "never by itself");
        let said = layer.answer(admin(), &id, Kind::Hand, false, Answer::Yes).await;
        assert_eq!(said, "В облако уйдут задача и изменения. Отдать работу Stand-in t3?");
        let said = layer.answer(admin(), &id, Kind::Cloud, false, Answer::Yes).await;
        assert_eq!(said, "Передала Stand-in t3: «Сделай тёмную тему». Здесь работу остановила.");
        let line = layer.works().get(&id).and_then(|work| work.result).map(|result| result.line).unwrap_or_default();
        assert!(line.contains("Передана Stand-in t3, работа") && !line.contains("Передать"), "{line}");
        for _ in 0..200 {
            if !t3.tasks().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let given = t3.tasks().pop().unwrap_or_default();
        assert!(given.contains("Почему остановилась: ошибка ("), "{given}");

        let (layer, id, bb, t3) = home_with_a_work().await;
        let theirs = bb.list().await[0].id.clone();
        bb.end(&theirs, SystemState::Failed, "сборка упала");
        for _ in 0..200 {
            if layer.works().get(&id).is_some_and(|work| work.question.is_some()) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let said = layer.answer(admin(), &id, Kind::Hand, false, Answer::No).await;
        assert_eq!(said, "Хорошо, оставляю как есть.");
        assert!(layer.works().get(&id).is_some_and(|work| work.question.is_none()));
        assert!(t3.tasks().is_empty());
    }
}
