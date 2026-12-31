//! The talk's routes.
//!
//! - `GET /api/v1/talk/input` → `{input, before?}`, `PUT … {input}` — «Как говорить с DuoWave». Anyone who sees the
//!   station reads the choice; whoever may switch the mode makes it — the choice switches the mode.
//! - `POST /api/v1/talk {text, via?, heard?, voice?, fresh?}` — a phrase into the talk. With
//!   `Accept: text/event-stream` the answer is a stream of events (`start`, `phrase`, `tool`, `done`, `error`;
//!   `private {instead, home?}` before phrases that are only said: the screen shows `instead`), and
//!   closing it cancels the answer; without it — `{said, by}` once the answer is whole. `via` is what opened the
//!   phrase (`button`, `answer`, `text`, or `call`: a call in the panel); `heard` says where it was recognized (`home`,
//!   `cloud`, or `{by, ms?, what?}`); `voice` — the computer will say the answer aloud; `fresh` — the talk starts
//!   over. The right is the one a conversation by voice needs (`use:chat`).
//! - `POST /api/v1/talk/aside {text, said, via?, heard?}`: what a person said to a live model at a Турбо of this home and
//!   what the model answered by itself (`Told::Aside`). Nobody is asked anything: the chat and the talk's memory keep it.
//! - `POST /api/v1/talk/speech {text, voice?, private?}` → `audio/wav`, 16-bit mono: one phrase of the answer in the
//!   household's own voice, for the computer's speakers. Alice's voice cannot speak here — 409 in words; so does a voice
//!   server that is not up yet. A phrase of up to 600 characters; the same right. `voice` asks another voice for it
//!   («Послушать», docs/plans/one-interface.md, stage 10): `{modelId, voiceId?}` of the computer's catalog, or
//!   `{cloud}` — one of the cloud's voices; the household's choice stays. `private: true` — a phrase that is only
//!   said: a voice of the home first, and no word of it in an error; `"home"` — no other voice, 409 when it is not
//!   ready.
//! - `GET /api/v1/talk/now?device=` → `{device, text}`: what the brain knows now on a device (the computer without
//!   one) — the block «Сейчас» as the model gets it; empty when nothing goes on. The right to talk (`use:chat`).
//! - `GET /api/v1/works?device=&state=&group=` → the works, the newest first; `GET /api/v1/works/{id}` → one;
//!   `GET /api/v1/works?waiting=1` → «Ждёт вас»: the works whose question waits for the person
//!   (docs/plans/audio-interface-2.md, «К3»). The right to use the apps (`use:plugins`). For the page «Работы»
//!   (docs/plans/router-and-works.md, decision 17) each work says its `group` — `going`, `queued`, `asking`, `paused`, `recent`
//!   (`?group=going,asking` picks groups; the recent ones go by their end, the newest first) — why it waits in the
//!   queue (`wait`), what its executor is at (`doing`, `step`), and for the admin the model that answers it (`model`)
//!   and what its deals spent (`spent`).
//!   `?thread=` keeps a chat's works (a project's desk, docs/plans/widgets-apps.md, stage 2): 404 for a chat the
//!   caller does not see.
//! - `GET /api/v1/works/{id}/deals` → `{deals}`: the router's deals of the work, the newest first; `?whole=1`: of
//!   every run of its task. The admin's (`settings.edit`), as the router's own list.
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
//! - `POST /api/v1/talk {…, why?}`: a phrase with `via: answer` is the closed window's — `why` the microphone opened
//!   by itself (`question`, `work`, `ready`; docs/plans/audio-interface-2.md, «К2»); what the window does not take
//!   answers `dropped`, and nothing keeps it.
//! - `POST /api/v1/talk {…, thread?, task?, about?}`: where it is said (docs/plans/task-threads.md, sections 4 and 9):
//!   the chat, the task whose talk is open, and the result it points at, `{result, version, place?: {text, path}}`.
//!   `about` with neither of the others is said where the result was made. `timer`: said on the page of that regular
//!   task (section 10), so the words are about it.
//! - `POST /api/v1/talk {…, marks: [{result, version, place?, words, shot?, answer?}]}`: marks on things
//!   (docs/plans/file-marks.md; talk/marks.rs), with words of their own or none. All or nothing: one that cannot be
//!   taken refuses the message. With no place named, they are said in the task all the things are of, else in the chat
//!   of the first.
//! - `POST /api/v1/talk {…, once?}`: a key the screen makes for its message (talk/once.rs). A second message of the same
//!   person with the same key makes no line and begins no work: it is answered with the first one's `start` and `done`,
//!   once the first is over. One that was refused or stopped with nothing left of it frees its key.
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
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_util::sync::CancellationToken;

use super::executor::Doing;
use super::once::{Slot, Taking};
use super::origin::About;
use super::ready::Answer;
use super::works::{Refused, Work, WorkState, APP};
use super::OnStation;
use super::{input, Activator, Heard, Origin, Parts, Talk, TalkEvent, Turn, Why, COMPUTER, MAX_TEXT};
use crate::core::danger::Place as From;
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT, STATION_MODE, STATION_VIEW};
use crate::core::identity::Principal;
use crate::core::private::Private;
use crate::core::requests::Place;
use crate::ear::mode::ModeService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::router::deals::DealsQuery;
use crate::settings::definitions::VoiceInput;
use crate::settings::SettingsService;
use crate::skills::capabilities::CapabilityName;
use crate::speech::tts::own_speech::OwnSpeech;
use crate::speech::voice_service::{AskedVoice, NotHere, Sampler};
use crate::speech::VoiceService;
use crate::talk::TalkLayer;
use crate::utils::time::now_ms;

pub fn routes<S: super::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/talk/input", get(voice_input).put(set_voice_input))
        .route("/api/v1/talk", post(talk))
        .route("/api/v1/talk/aside", post(aside))
        .route("/api/v1/talk/speech", post(speech))
        .route("/api/v1/talk/now", get(now))
        .route("/api/v1/talk/asks", post(asks_shown))
        .route("/api/v1/works", get(works))
        .route("/api/v1/works/{id}", get(work))
        .route("/api/v1/works/{id}/said", post(work_said))
        .route("/api/v1/works/{id}/notes", post(work_notes))
        .route("/api/v1/works/{id}/do", post(work_do))
        .route("/api/v1/works/{id}/hand", get(work_takers).post(work_hand))
        .route("/api/v1/works/{id}/deals", get(work_deals))
        .route("/api/v1/agents", get(agents_list))
        .route("/api/v1/agents/order", axum::routing::put(agents_order))
        .route("/api/v1/agent-first", get(agent_first))
        .route("/api/v1/agent-first/check", post(agent_first_check))
        .route("/api/v1/agent-first/small", axum::routing::put(set_agent_first_small))
        .route("/api/v1/agent-first/aim", axum::routing::put(set_agent_first_aim))
        .route("/api/v1/agent-first/decider", get(decider).put(set_decider))
        .route("/api/v1/agent-first/decider/check", post(decider_check))
        .route("/api/v1/agent-first/candidates", axum::routing::put(set_candidates))
}

/// `GET /api/v1/agents` → `{agents}`: «Кто берёт задачи» (docs/plans/agent-first.md, §4), first first.
async fn agents_list(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    Ok(ok(serde_json::json!({ "agents": talk.listed_agents() })))
}

/// `PUT /api/v1/agents/order {order}` → `{agents}`: the person's order of «Кто берёт задачи».
async fn agents_order(Uses(talk): Uses<Arc<TalkLayer>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let order: Vec<String> = body
        .get("order")
        .and_then(|order| serde_json::from_value(order.clone()).ok())
        .ok_or_else(|| ApiError::bad_request("order: the agents' ids"))?;
    let agents = talk.set_agents_order(&order, caller.actor()).map_err(ApiError::bad_request)?;
    Ok(ok(serde_json::json!({ "agents": agents })))
}

/// `GET /api/v1/agent-first` → `{numbers, small, models}`: «Сам или агенту» on the developer page
/// (docs/plans/agent-first.md, §10): the journal's numbers of the question `agent` (last 30 days), the small model and
/// its check, and each model's own numbers over every kind the journal keeps (`outbox::numbers::by_model`, stage 0 of
/// docs/plans/sense-decision-models.md).
async fn agent_first(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<Value> {
    caller.permitted(crate::core::identity::permissions::JOURNAL_VIEW)?;
    Ok(ok(agent_first_view(&settings, &talk.sense())))
}

fn agent_first_view(settings: &SettingsService, sense: &crate::sense::Sense) -> Value {
    use std::collections::BTreeMap;
    let since = now_ms().saturating_sub(30 * 24 * 3_600_000);
    let rows: Vec<_> = sense
        .journal()
        .map(|journal| journal.rows(crate::sense::Kind::Agent, 2_000))
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.at >= since && !row.shadow)
        .collect();
    let mut picks: BTreeMap<String, u64> = BTreeMap::new();
    let mut acted: BTreeMap<String, u64> = BTreeMap::new();
    let mut outcomes: BTreeMap<String, u64> = BTreeMap::new();
    let mut times: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for row in &rows {
        *picks.entry(row.pick.clone().unwrap_or_else(|| "none".into())).or_default() += 1;
        if let Some(what) = &row.acted {
            *acted.entry(what.clone()).or_default() += 1;
        }
        if let Some(what) = &row.outcome {
            *outcomes.entry(what.clone()).or_default() += 1;
        }
        if let (Some(by), Some(ms)) = (&row.by, row.ms) {
            times.entry(by.clone()).or_default().push(ms);
        }
    }
    let medians: BTreeMap<String, u64> = times
        .into_iter()
        .map(|(by, mut ms)| {
            ms.sort_unstable();
            (by, ms[ms.len() / 2])
        })
        .collect();
    let models = crate::dialog::sense_models::SenseModels::of(settings);
    // `act` of the small model (docs/plans/continuous-talk-b9.md, step 2; `aim` of Б5 before it): its mode now, and its
    // own check. The panel reads it as `aim`, the switch «Фразы при задачах».
    let aim = models.mode(crate::sense::By::Small, crate::sense::Kind::Act);
    let decider = decider_view(&models);
    let candidates = models.candidates.clone();
    let small = models.small.map(|small| {
        let check = small.check.clone().filter(|check| check.of(&small));
        let aim_check = small.act_check.clone().filter(|check| check.of(&small));
        serde_json::json!({
            "provider": small.provider,
            "model": small.model,
            "decides": small.decides,
            "check": check,
            "aim": { "mode": aim, "check": aim_check },
        })
    });
    let by_model = sense.journal().map(|journal| crate::outbox::numbers::by_model(journal, since)).unwrap_or_default();
    serde_json::json!({
        "numbers": { "asked": rows.len(), "picks": picks, "acted": acted, "outcomes": outcomes, "ms": medians },
        "small": small,
        "decider": decider,
        "candidates": candidates,
        "models": by_model,
    })
}

/// The decision model of «Чутьё» as «Мозг» shows it (docs/plans/sense-decision-models.md, stage А8): the model, or
/// none; whether its checks run now; and each kind it takes — its mode now and its last check of this model. A chat
/// model on the small step is no decision model: `model` is null.
///
/// A kind is the decision model's when it decides it either way (stage Б6): asked alone (`alone`), or in one reading
/// with the phrase's other questions (`reading`), each by its own check. `mode` says whether it decides at all;
/// `check` and `waitMs` are those of the way in use — the reading's once the kind is taken from readings.
fn decider_view(models: &crate::dialog::sense_models::SenseModels) -> Value {
    use crate::dialog::sense_models::{home_lang, named};
    use crate::sense::Mode;
    let home = home_lang();
    let Some(small) = models.decider() else {
        return serde_json::json!({ "model": null, "checking": false, "lang": home, "kinds": [] });
    };
    let kinds: Vec<Value> = crate::dialog::sense_decisions::CHECKED
        .into_iter()
        .map(|kind| {
            let alone = small.decision_mode(kind, Some(&home));
            let alone_check = small.check_of(kind).filter(|_| small.checked_for(kind, &home));
            let reading = small.reading_mode(kind, Some(&home));
            let reading_check = small.reading_of(kind).filter(|_| small.reading_checked_for(kind, &home));
            let read = reading == Mode::On;
            let decides = read || alone == Mode::On;
            serde_json::json!({
                "kind": kind.as_str(),
                "mode": if decides { Mode::On } else { Mode::Shadow },
                "check": if read { reading_check } else { alone_check },
                "waitMs": if read { small.reading_wait(kind) } else { small.decision_wait(kind) },
                "alone": { "mode": alone, "check": alone_check, "waitMs": small.decision_wait(kind) },
                // `allow` is asked alone only: it has no other way to tell of.
                "reading": crate::dialog::sense_decisions::KINDS.contains(&kind).then(|| {
                    serde_json::json!({ "mode": reading, "check": reading_check, "waitMs": small.reading_wait(kind) })
                }),
            })
        })
        .collect();
    serde_json::json!({
        "model": { "provider": small.provider, "model": small.model },
        "checking": crate::first::checking(&named(&small.pick())),
        "lang": home,
        "kinds": kinds,
    })
}

/// `GET /api/v1/agent-first/decider` → `{model, checking, lang, kinds}`: the row «Модель решений» of «Мозг».
async fn decider(Uses(settings): Uses<Arc<SettingsService>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(crate::core::identity::permissions::CONNECTORS_VIEW)?;
    Ok(ok(decider_view(&crate::dialog::sense_models::SenseModels::of(&settings))))
}

/// `PUT /api/v1/agent-first/decider {provider, model}` or `{}`: the decision model of «Чутьё», or none. Only a
/// decision model of a connected provider is taken. It is checked at once in the background, kind by kind; a kind
/// decides nothing until its check passed. `{}` takes the decision model away and leaves a chat model the developer
/// page put on the small step as it is.
async fn set_decider(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    use crate::dialog::sense_models::SenseModels;
    use crate::settings::definitions::BrainPick;
    caller.permitted(crate::core::identity::permissions::MODELS_MANAGE)?;
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let pick = match (text("provider"), text("model")) {
        (Some(provider), Some(model)) => Some(BrainPick { provider: provider.to_string(), model: model.to_string() }),
        _ => None,
    };
    let models = match pick {
        Some(pick) if !parts.dialog.sense_decides(&pick) => {
            return Err(ApiError::bad_request(crate::tr!(always_on::not_a_decision_model, model = pick.model)));
        }
        None if SenseModels::of(&settings).decider().is_none() => SenseModels::of(&settings),
        pick => crate::first::set_small(&parts.dialog, &settings, pick, caller.actor())?,
    };
    crate::first::check_when_new(&parts.dialog, &settings, talk.works().db().cloned());
    Ok(ok(decider_view(&models)))
}

/// `POST /api/v1/agent-first/decider/check`: the decision model's checks again, every kind it takes, one after
/// another, alone and then in a reading (about a minute for Jev).
async fn decider_check(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<Value> {
    use crate::dialog::sense_models::SenseModels;
    caller.permitted(crate::core::identity::permissions::MODELS_MANAGE)?;
    if SenseModels::of(&settings).decider().is_none() {
        return Err(ApiError::not_found(crate::tr!(always_on::no_decision_model)));
    }
    let kinds = crate::dialog::sense_decisions::CHECKED;
    crate::first::check_decider_and_write(&parts.dialog, &settings, talk.works().db(), &kinds).await;
    Ok(ok(decider_view(&SenseModels::of(&settings))))
}

/// `PUT /api/v1/agent-first/candidates {models: [{provider, model}]}`: the decision models tried beside the one in use
/// (stage А5), three at most. They are asked the same questions in shadow, and the developer page compares them by
/// what the journal wrote of each.
async fn set_candidates(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    let picks: Vec<crate::settings::definitions::BrainPick> = body
        .get("models")
        .and_then(|models| serde_json::from_value(models.clone()).ok())
        .ok_or_else(|| ApiError::bad_request("models: [{provider, model}]"))?;
    crate::first::set_candidates(&parts.dialog, &settings, picks, caller.actor())?;
    Ok(ok(agent_first_view(&settings, &talk.sense())))
}

/// `POST /api/v1/agent-first/check`: the small model's check again (decision 14), at most a minute.
async fn agent_first_check(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
) -> ApiResult<Value> {
    caller.permitted(SETTINGS_EDIT)?;
    // A decision model has a check for every kind it takes.
    if crate::dialog::sense_models::SenseModels::of(&settings).decider().is_some() {
        let kinds = crate::dialog::sense_decisions::CHECKED;
        crate::first::check_decider_and_write(&parts.dialog, &settings, talk.works().db(), &kinds).await;
        return Ok(ok(agent_first_view(&settings, &talk.sense())));
    }
    crate::first::check_and_write(&parts.dialog, &settings, talk.works().db())
        .await
        .ok_or_else(|| ApiError::not_found(crate::tr!(always_on::no_small_model)))?;
    Ok(ok(agent_first_view(&settings, &talk.sense())))
}

/// `PUT /api/v1/agent-first/small {provider, model}` or `{}`: the small model of «Чутьё», or none. A new model is
/// checked at once in the background (decision 14): until it passes, it decides nothing. Its other kinds' modes stay.
async fn set_agent_first_small(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    use crate::settings::definitions::BrainPick;
    caller.permitted(SETTINGS_EDIT)?;
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let pick = match (text("provider"), text("model")) {
        (Some(provider), Some(model)) => Some(BrainPick { provider: provider.to_string(), model: model.to_string() }),
        _ => None,
    };
    crate::first::set_small(&parts.dialog, &settings, pick, caller.actor())?;
    crate::first::check_when_new(&parts.dialog, &settings, talk.works().db().cloned());
    Ok(ok(agent_first_view(&settings, &talk.sense())))
}

/// `PUT /api/v1/agent-first/aim {mode}`: the small model on `act` (docs/plans/continuous-talk-b9.md, step 2; the switch
/// «Фразы при задачах», `aim` of Б5 before it) — `off`, `shadow` or `on`. On only once its check for `act` passed for
/// this model: with none, the check runs now (at most a minute), and a model that does not pass stays as it was, the
/// check's numbers in the refusal's words. A home language with no check phrases of its own is refused too: there
/// `act` stays in shadow.
async fn set_agent_first_aim(
    Uses(parts): Uses<Parts>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    use crate::dialog::sense_models::{SenseModels, SENSE_MODELS};
    use crate::sense::Mode;
    caller.permitted(SETTINGS_EDIT)?;
    let mode: Mode = body
        .get("mode")
        .and_then(|mode| serde_json::from_value(mode.clone()).ok())
        .ok_or_else(|| ApiError::bad_request("mode: off, shadow or on"))?;
    let small =
        SenseModels::of(&settings).small.ok_or_else(|| ApiError::not_found(crate::tr!(always_on::no_small_model)))?;
    // A decision model's kinds go on by their own checks (docs/plans/sense-decision-models.md, stage А4).
    if small.decides {
        return Err(ApiError::conflict(crate::tr!(always_on::decider_has_no_switch)));
    }
    if mode == Mode::On && !small.act_passed() {
        let checked = crate::first::check_act_and_write(&parts.dialog, &settings, talk.works().db())
            .await
            .ok_or_else(|| ApiError::not_found(crate::tr!(always_on::no_small_model)))?;
        if checked.total == 0 {
            return Err(ApiError::conflict(crate::tr!(always_on::aim_no_phrases)));
        }
        if !checked.passed {
            return Err(ApiError::conflict(crate::tr!(
                always_on::aim_not_passed,
                right = checked.right.to_string(),
                total = checked.total.to_string()
            )));
        }
    }
    let mut models = SenseModels::of(&settings);
    let now = models.small.as_mut().ok_or_else(|| ApiError::not_found(crate::tr!(always_on::no_small_model)))?;
    now.kinds.remove(crate::sense::Kind::Aim.as_str());
    now.kinds.insert(crate::sense::Kind::Act.as_str().to_string(), mode);
    settings.set(&SENSE_MODELS, &models, caller.actor()).map_err(|error| ApiError::internal(error.to_string()))?;
    tracing::info!(target: "first", "the small model on `act` is now {mode:?}");
    Ok(ok(agent_first_view(&settings, &talk.sense())))
}

/// What a work's action says.
#[derive(Debug, Serialize)]
struct WorkSaid {
    said: String,
    /// «Сохранить в Документы» (`keep-file`): where the copy is.
    #[serde(skip_serializing_if = "Option::is_none")]
    saved: Option<String>,
    /// The copy's own name («sun (2).png»): the panel says «Сохранено в «Документы» как «…»», as a card's file does.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

async fn work_said(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<WorkItem> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work =
        parts.talk.said_on(&id, COMPUTER).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    Ok(ok(Shelf::new(&parts, &caller).item(work)))
}

async fn work_notes(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkSaid> {
    caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let text = body.get("text").and_then(Value::as_str).unwrap_or_default();
    let pack = super::pack::of(talk.lang(COMPUTER));
    // Typed at the task's own page: a line of its talk (docs/plans/task-threads.md, section 3).
    let origin = caller.typed().in_thread(work.origin.thread.clone()).in_task(Some(work.task.clone()));
    let said = talk.add_written(origin, &work, text).await.unwrap_or_else(|refusal| refusal.for_person(pack));
    Ok(ok(WorkSaid { said, saved: None, name: None }))
}

async fn work_do(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkSaid> {
    let principal = caller.permitted(&use_of(CapabilityName::Plugins))?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default();
    let pack = super::pack::of(talk.lang(COMPUTER));
    if matches!(action, "answer" | "keep-file") && body.get("answer").and_then(Value::as_str) != Some("details") {
        may_answer(&talk, principal, &work)?;
    }
    // «Сохранить в Документы» on a sheet of a file the work made (docs/plans/landing-chat-tasks.md §8).
    if action == "keep-file" {
        let file = body.get("file").and_then(Value::as_str).map(str::trim).filter(|file| !file.is_empty());
        let file = file.ok_or_else(|| ApiError::field("file", crate::tr!(works::file_is_address)))?;
        let chat = talk.chat().ok_or_else(|| ApiError::conflict(crate::tr!(works::chat_is_not)))?;
        let remote = caller.zone == crate::platform::http::Zone::Remote;
        let saved = chat.keep_file(principal, &id, file, remote)?;
        let name = saved.rsplit('/').next().unwrap_or(&saved).to_string();
        let said = super::sheet::saved_as(&name);
        return Ok(ok(WorkSaid { said, saved: Some(saved), name: Some(name) }));
    }
    if action == "answer" {
        // «Не сейчас» to a gate (docs/plans/projects-board.md, §4): the question stays, the work pauses where it can.
        let who = crate::course::person(&super::chat::owner_of(principal));
        if body.get("answer").and_then(Value::as_str) == Some("later") {
            let said =
                talk.put_off(&id, &who).ok_or_else(|| ApiError::conflict(crate::tr!(works::this_question_can)))?;
            return Ok(ok(WorkSaid { said, saved: None, name: None }));
        }
        // A system's question that expects a choice or words (docs/plans/onboarding-computer.md, part I).
        let reply = match body.get("answer").and_then(Value::as_str).unwrap_or_default() {
            "choice" => {
                let index = body
                    .get("choice")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ApiError::field("choice", crate::tr!(works::choice_is_option)))?;
                Some(super::system::Reply::Choice(index as usize))
            }
            "free" => {
                let text = body.get("text").and_then(Value::as_str).map(str::trim).unwrap_or_default();
                if text.is_empty() {
                    return Err(ApiError::field("text", crate::tr!(works::text_is_answer)));
                }
                Some(super::system::Reply::Free(text.chars().take(2000).collect()))
            }
            _ => None,
        };
        // A button names the question it stands under; whether its yes counts from here is the one rule's.
        let origin = caller.typed().to_question(body.get("q").and_then(Value::as_str));
        if let Some(reply) = reply {
            talk.reply_counts(&origin, &work, &reply)?;
            let said = talk
                .reply_work(origin, &id, reply)
                .await
                .ok_or_else(|| ApiError::conflict(crate::tr!(services::work_asks_nothing)))?;
            return Ok(ok(WorkSaid { said, saved: None, name: None }));
        }
        // A limit's question (stage 5 of docs/plans/work-systems.md) also takes a cheaper set and another system (`to`).
        let word = body.get("answer").and_then(Value::as_str).unwrap_or_default();
        let Some(answer) = Answer::of_word(word, body.get("to").and_then(Value::as_str)) else {
            return Err(ApiError::field("answer", crate::tr!(works::answer_is_yes)));
        };
        let yes = matches!(answer, Answer::Yes);
        talk.answer_counts(&origin, &work, &answer)?;
        let said = match talk.answer_work(origin, &id, answer).await {
            Some(said) => said,
            // «Открыть» on a sheet of a thing the work made: the chat's own yes, not a question of the work.
            None if yes && talk.chat().is_some_and(|chat| chat.opened(&id)) => crate::tr!(works::opened),
            None => return Err(ApiError::conflict(crate::tr!(services::work_asks_nothing))),
        };
        return Ok(ok(WorkSaid { said, saved: None, name: None }));
    }
    let origin = caller.typed();
    // «Стоп» of the panel ends the work: its act is a cancel by the button (docs/plans/continuous-talk-b9.md, rule 4).
    // One that did not stop it is an error with the words why: the button is all the person sees of it.
    let said = match talk.act_by_button(&origin, action, &id).await {
        Ok(said) => said,
        Err(refusal) if action == "stop" => return Err(ApiError::conflict(refusal.for_person(pack))),
        Err(refusal) => refusal.for_person(pack),
    };
    Ok(ok(WorkSaid { said, saved: None, name: None }))
}

/// Whether this person may answer a work's question («да» and the rest; «подробнее» is anyone's): a work of a
/// project's chat is answered by the leader when a person, else by who began it, or by an admin (docs/plans/
/// projects-board.md, §10; widgets-apps.md, stage 2). A work begun with no person (a station's voice, a timer) and any
/// work outside a project is anyone's who may use the apps.
fn may_answer(talk: &TalkLayer, principal: &Principal, work: &Work) -> Result<(), ApiError> {
    talk.may_answer(Some(principal), work).map_err(ApiError::forbidden)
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
    let chat = talk.chat().ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_chat)))?;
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
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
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
    talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let to = body.get("to").and_then(Value::as_str).map(str::trim).filter(|to| !to.is_empty());
    let to = to.ok_or_else(|| ApiError::field("to", crate::tr!(works::say_who_to)))?;
    let cloud = body.get("cloud").and_then(Value::as_bool).unwrap_or(false);
    // A new choice answers the cloud question asked before about this work: only the one this call asks is reported.
    let cloud_asked =
        |question: &super::asked::Question| question.kind == super::asked::Kind::Cloud && question.work == id;
    if talk.asked.open(COMPUTER).is_some_and(|question| cloud_asked(&question)) {
        talk.asked.take_of(COMPUTER, &id);
    }
    let pack = super::pack::of(talk.lang(COMPUTER));
    let said = talk.hand(caller.typed(), &id, Some(to), cloud).await.unwrap_or_else(|refusal| refusal.for_person(pack));
    let asks = talk.asked.open(COMPUTER).filter(|question| cloud_asked(question)).map(|_| "cloud");
    Ok(ok(WorkHanded { said, asks }))
}

/// The router's deals of a work or of its whole task, the newest first: those since each run began, for an older work
/// with the same id is not it.
#[derive(Debug, Serialize)]
struct WorkDealList {
    deals: Vec<crate::router::Deal>,
}

async fn work_deals(
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(router): Uses<Arc<crate::router::Router>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<WorkDealList> {
    caller.permitted(SETTINGS_EDIT)?;
    let work = talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
    let runs = if query.contains_key("whole") { talk.works().in_task(&work.task) } else { vec![work] };
    let mut deals = Vec::new();
    // The runs of a task begin one after another, so the newest run's deals come first.
    for run in runs.iter().rev() {
        let asked = DealsQuery {
            work: Some(run.id.clone()),
            from: Some(run.started_at.saturating_sub(SINCE_SLACK_MS)),
            limit: Some(crate::router::deals::LIST_MAX),
            ..DealsQuery::default()
        };
        deals.extend(router.deals.list(&asked)?);
    }
    deals.truncate(crate::router::deals::LIST_MAX);
    Ok(ok(WorkDealList { deals }))
}

/// Which question a screen of this computer shows now, and whether the whole of it (docs/plans/dangerous-yes.md, «When it
/// counts»): a yes by voice to the most dangerous counts only while it is seen. Said again every few seconds.
#[derive(Debug, serde::Deserialize)]
struct AsksShown {
    /// The screen's own name: the strip, or a window.
    screen: String,
    /// The question's id; none — it shows none any more.
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    whole: bool,
}

/// Where a yes in a phrase comes from (docs/plans/dangerous-yes.md). A voice is taken for one at this computer alone:
/// only here is it known what its screen shows. Words nobody typed (`ready`: a button of a card, a connection's window)
/// and words about files or marks are never a yes to anything dangerous.
fn said_from(body: &Value, via: super::origin::Via, place: From, zone: crate::platform::http::Zone) -> From {
    let about_things = |field: &str| body.get(field).and_then(Value::as_array).is_some_and(|list| !list.is_empty());
    if body.get("ready").and_then(Value::as_bool) == Some(true) || about_things("files") || about_things("marks") {
        return From::Nobody;
    }
    match (via, place, zone) {
        (super::origin::Via::Voice, From::Window, crate::platform::http::Zone::Local) => From::COMPUTER_VOICE,
        (super::origin::Via::Voice, ..) => From::Nobody,
        (_, place, _) => place,
    }
}

/// The longest name of a screen and of a question.
const SHOWN_NAME_MAX: usize = 120;

async fn asks_shown(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(shown): Body<AsksShown>,
) -> ApiResult<Value> {
    caller.zone_at_least(crate::platform::http::Zone::Local)?;
    if caller.place() != From::Window {
        return Err(ApiError::forbidden(crate::tr!(works::not_allowed_from_here)));
    }
    let q = shown.q.as_deref().filter(|q| !q.is_empty());
    if shown.screen.is_empty()
        || [shown.screen.as_str(), q.unwrap_or_default()].iter().any(|name| name.len() > SHOWN_NAME_MAX)
    {
        return Err(ApiError::bad_request("screen: a short name of this screen"));
    }
    talk.asks_shown(&shown.screen, q.map(|q| (q, shown.whole)));
    Ok(ok(serde_json::json!({})))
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
        Some(state) => {
            Some(WorkState::parse(state).ok_or_else(|| ApiError::field("state", crate::tr!(services::no_such_state)))?)
        }
        None => None,
    };
    let mut groups = Vec::new();
    for name in query.get("group").map(String::as_str).unwrap_or_default().split(',').map(str::trim) {
        if name.is_empty() {
            continue;
        }
        let group = Group::parse(name).ok_or_else(|| ApiError::field("group", crate::tr!(works::work_groups_are)))?;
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
    let work =
        parts.talk.works().get(&id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))?;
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
    /// Held by a person (docs/plans/projects-board.md, §6): «На паузе». One whose question waits is asking.
    Paused,
    /// Ended: ready and decided, done, failed, stopped, interrupted — kept a month.
    Recent,
}

impl Group {
    fn parse(text: &str) -> Option<Group> {
        match text {
            "going" => Some(Group::Going),
            "queued" => Some(Group::Queued),
            "asking" => Some(Group::Asking),
            "paused" => Some(Group::Paused),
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
pub(super) struct WorkItem {
    #[serde(flatten)]
    work: Work,
    group: Group,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait: Option<Wait>,
    /// Its question holds it while it waits: asked now, and of a kind that holds its work (`Kind::answers`: while it
    /// goes — a system's permission, a plan, a limit, a budget — or open past its turn — an agent's own question). The
    /// strip asks it at once with its buttons, whatever the kind (the hand check of 11.12, finding 24).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    holds: bool,
    /// Whether this screen gives the yes to its dangerous question (`allow::gives`); none: it has no such question.
    #[serde(skip_serializing_if = "Option::is_none")]
    gives: Option<super::allow::Gives>,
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

/// Whether a work's question is of a kind that holds its work while it waits, as its kind's answers say.
fn holds(work: &Work) -> bool {
    use super::asked::{Answers, Held};
    work.question
        .as_ref()
        .and_then(|question| question.kind)
        .is_some_and(|kind| matches!(kind.answers(work.face), Answers::Taps { when: Held::Going | Held::Open, .. }))
}

/// What the works are matched with for the page: the questions waiting, the queue, the router for the admin.
pub(super) struct Shelf<'a> {
    parts: &'a Parts,
    asking: std::collections::HashSet<String>,
    queued: Vec<Work>,
    admin: bool,
    /// Where the page stands, and what the home lets such a place allow.
    allows: (From, crate::core::danger::YesFrom),
}

impl<'a> Shelf<'a> {
    pub(super) fn new(parts: &'a Parts, caller: &Caller) -> Shelf<'a> {
        let asking = parts.talk.waiting().into_iter().map(|work| work.id).collect();
        let mut queued = parts.talk.works().all(None, Some(WorkState::Queued));
        queued.sort_by_key(|work| (work.started_at, work.id.parse::<u64>().unwrap_or(0)));
        let allows = (caller.place(), parts.talk.yes_from());
        Shelf { parts, asking, queued, admin: caller.permitted(SETTINGS_EDIT).is_ok(), allows }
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
        } else if work.state.paused() {
            Group::Paused
        } else {
            Group::Recent
        }
    }

    pub(super) fn item(&self, work: Work) -> WorkItem {
        let group = self.group(&work);
        let wait = (group == Group::Queued).then(|| self.wait(&work));
        let executor = self.parts.talk.executor(&work.executor);
        let (doing, step) = match (&executor, group) {
            (Some(executor), Group::Going) if work.kind == APP => (executor.status(&work).map(doing_name), None),
            (Some(executor), Group::Going | Group::Asking) if work.going() => (None, executor.details(&work)),
            _ => (None, None),
        };
        let (model, spent) = if self.admin { self.spending(&work) } else { (None, None) };
        let holds = group == Group::Asking && holds(&work);
        let (place, allows) = &self.allows;
        let asks = work.question.as_ref().filter(|question| question.dangerous);
        let gives = asks.map(|question| super::allow::gives(question, *place, allows));
        WorkItem { work, group, wait, doing, step, model, spent, holds, gives }
    }

    /// Why a work waits: what the limits say of it now, as the queue asks them (layer.rs, `run_queue`).
    fn wait(&self, work: &Work) -> Wait {
        // A work with a time waits for it, not for the limits (due.rs).
        if let Some(due_at) = work.due_at {
            return Wait { why: "due", until: Some(due_at), ahead: 0 };
        }
        let ahead =
            self.queued.iter().take_while(|other| other.id != work.id).filter(|other| other.kind == work.kind).count();
        let (why, until) = match self.parts.talk.works().may_start_kind(&work.kind, &work.origin, work.again, now_ms())
        {
            // A build waits for its builder's place (builds.rs).
            Ok(()) if work.kind == APP && !self.parts.talk.build_could_start() => ("busy", None),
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
        Doing::Starting => "starting",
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

/// The voice a phrase is asked in (`voice` of `POST /api/v1/talk/speech`, «Послушать»): none — the household's own;
/// `{modelId, voiceId?}` — a card of the computer's catalog, as the panel lists it; `{cloud, service?}` — a voice of the
/// cloud, of the service set up or of the one named.
fn asked_voice(value: Option<&Value>) -> Result<Option<AskedVoice>, ApiError> {
    let wrong = || ApiError::field("voice", crate::tr!(services::voice_object_with));
    let text = |value: &Value, field: &str| {
        value.get(field).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
    };
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value @ Value::Object(_)) => {
            if let Some(model_id) = text(value, "modelId") {
                return Ok(Some(AskedVoice::Catalog { model_id, voice_id: text(value, "voiceId") }));
            }
            let service = value.get("service").cloned().and_then(|service| serde_json::from_value(service).ok());
            text(value, "cloud").map(|voice| Some(AskedVoice::Cloud { voice, service })).ok_or_else(wrong)
        }
        Some(_) => Err(wrong()),
    }
}

/// The words of a phrase to say: some, and no more than the panel asks for at once.
pub fn phrase_of(text: Option<&str>) -> Result<&str, ApiError> {
    let text = text.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return Err(ApiError::bad_request(crate::tr!(services::no_text)));
    }
    if text.chars().count() > MAX_PHRASE {
        return Err(ApiError::bad_request(crate::tr!(services::phrase_is_longer_than, max = MAX_PHRASE)));
    }
    Ok(text)
}

/// A phrase as the panel plays it.
pub fn sound(wav: bytes::Bytes) -> Response {
    let mut response = (StatusCode::OK, wav).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The phrase said by `sampler`, as a WAV; why it was not, in words.
pub async fn say(
    voices: &VoiceService,
    secrets: &crate::secrets::SecretsService,
    sampler: &Sampler,
    text: &str,
    cancel: &CancellationToken,
) -> Result<bytes::Bytes, ApiError> {
    sampler.wav(text, cancel).await.map_err(|error| {
        if crate::speech::tts::own_speech::is_unreachable(&error) {
            return ApiError::conflict(crate::tr!(services::voice_is_starting));
        }
        // DuoWave's voice closed by its budget or its plan: its own words, no failure of a voice.
        if let Some(held) = crate::core::account::held_of(&error) {
            return ApiError::conflict(voices.duowave_closed().unwrap_or_else(|| held.to_string()));
        }
        let why: String = secrets.redact(&format!("{error:#}")).chars().take(200).collect();
        ApiError::bad_gateway(crate::tr!(services::voice_did_not_answer, why = why))
    })
}

/// Why the asked voice says nothing here, in words.
pub fn not_here(why: NotHere) -> ApiError {
    match why {
        NotHere::Alice => ApiError::conflict(crate::tr!(services::speaker_s_own)),
        NotHere::Unknown => ApiError::not_found(crate::tr!(services::there_is_no_such_voice)),
        NotHere::OwnNotChosen => ApiError::conflict(crate::tr!(services::own_voice_speaks)),
        NotHere::NoServer => ApiError::conflict(crate::tr!(services::this_computer_has)),
        NotHere::NoCloud => ApiError::conflict(crate::tr!(services::no_voice_in)),
        NotHere::Shut => ApiError::conflict(crate::tr!(services::clouds_are_closed_by)),
    }
}

/// A phrase that is only said (core/private.rs): by a voice of the home, else, unless only the home may say it, by the
/// voice as set. No error of it has a word of what was asked for: a voice's own complaint may repeat it.
async fn private_wav(
    voices: &VoiceService,
    text: &str,
    only_home: bool,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<bytes::Bytes, ApiError> {
    let at_home = voices.at_home();
    let same = |voice: &Arc<OwnSpeech>| at_home.as_ref().is_some_and(|home| Arc::ptr_eq(home, voice));
    let as_set = voices.for_computer().filter(|voice| !only_home && !same(voice));
    for voice in at_home.iter().chain(&as_set) {
        if let Ok(wav) = voice.synthesize_wav(text, cancel).await {
            return Ok(wav);
        }
    }
    Err(if only_home {
        ApiError::conflict(crate::tr!(services::private_needs_home_voice))
    } else {
        ApiError::conflict(crate::tr!(services::no_voice_chosen))
    })
}

/// A phrase said by the household's own voice, as a WAV the panel plays; with `voice`, by that voice
/// (docs/plans/one-interface.md, stage 10: «Послушать» at a voice without a sample).
async fn speech(Uses(parts): Uses<Parts>, caller: Caller, Body(body): Body<Value>) -> Result<Response, ApiError> {
    caller.permitted(&use_of(CapabilityName::Chat))?;
    let text = phrase_of(body.get("text").and_then(Value::as_str))?;
    // The panel going away (a new «Сказать», the × of the strip) drops the request, and that stops the synthesis.
    let cancel = tokio_util::sync::CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    let private = Private::of(body.get("private"), String::new);
    let wav = match private {
        Some(private) => private_wav(&parts.voice, text, private.home, &cancel).await?,
        None => {
            let voice = match asked_voice(body.get("voice"))? {
                Some(asked) => parts.voice.sampler(&asked).map_err(not_here)?,
                None => Sampler::Chosen(
                    parts
                        .voice
                        .for_computer()
                        .ok_or_else(|| ApiError::conflict(crate::tr!(services::no_voice_chosen)))?,
                ),
            };
            say(&parts.voice, &parts.secrets, &voice, text, &cancel).await?
        }
    };
    Ok(sound(wav))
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
    /// The answer as written, the text a screen shows, when it is not just `said` (dialog/voice_part.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    written: Option<String>,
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
    super::attach::few_enough(&files)?;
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
    let with_marks = body.get("marks").and_then(Value::as_array).is_some_and(|marks| !marks.is_empty());
    if text.is_empty() && !with_files && !with_marks {
        return Err(ApiError::bad_request(crate::tr!(services::say_or_write)));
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
        // The panel shows its answer: its voice says the first part.
        screen: true,
        fresh: body.get("fresh").and_then(Value::as_bool) == Some(true),
        named: false,
        tools: crate::skills::tools::ToolsKind::Conversation,
        files: Vec::new(),
    })
}

/// `about` of a phrase (docs/plans/task-threads.md, section 9): the result it points at and the place in it. A result
/// that is gone, or not this person's to see, is refused: the words would be about nothing.
fn pointed_at(parts: &Parts, principal: &Principal, body: &Value) -> Result<Option<About>, ApiError> {
    let Some(about) = body.get("about").filter(|about| !about.is_null()) else { return Ok(None) };
    let about = serde_json::from_value(about.clone()).ok().and_then(|about| parts.talk.pointing(principal, about));
    about.map(Some).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))
}

async fn talk(
    Uses(parts): Uses<Parts>,
    Uses(thinking): Uses<Arc<crate::thinking::OurThinking>>,
    Uses(own): Uses<Arc<crate::thinking::OwnParts>>,
    Uses(chat): Uses<Arc<super::chat::Chat>>,
    caller: Caller,
    headers: HeaderMap,
    Body(body): Body<Value>,
) -> Result<Response, ApiError> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let mut turn = turn_of(&body)?;
    let stream = headers
        .get(header::ACCEPT)
        .and_then(|accept| accept.to_str().ok())
        .is_some_and(|accept| accept.contains("text/event-stream"));
    // Before anything of it is read or placed: a message taken already has spent its files and its small pictures.
    let slot = match once_of(&body)? {
        None => None,
        Some(key) => match chat.once.take(&principal.id, key).await {
            Taking::New(slot) => Some(slot),
            Taking::Same(request, ended) => {
                return answered(taken_before(request, ended.unwrap_or_default()), stream, |_| {}).await
            }
            Taking::Busy => return Err(ApiError::conflict(crate::tr!(works::chat_did_not))),
        },
    };
    // Said at home, or from outside: a new app's rights are agreed to at home only (docs/plans/self-host.md).
    turn.origin.home = caller.zone != crate::platform::http::Zone::Remote;
    turn.origin.place = said_from(&body, turn.origin.via, caller.place(), caller.zone);
    // The chat signs what is said on a phone «Телефон»: the panel's page there says so itself, a phone's own line is known.
    let from_phone = caller.phone() || body.get("from").and_then(Value::as_str) == Some(super::chat::PHONE);
    turn.origin.phone = from_phone;
    // Where it is said (docs/plans/own-agent/home-agent.md; talk/place.rs): the task or the project the panel has open,
    // else the project its words name, else the person's general chat. The works it begins report there.
    let named = |field: &str| body.get(field).and_then(Value::as_str).map(str::to_string);
    let marks = super::marks::given_of(&body)?;
    let marked = parts.talk.marked(&principal, &marks)?;
    let about = if marks.is_empty() { pointed_at(&parts, &principal, &body)? } else { None };
    // Words about a result with no place of their own are said where it was made: in its task, else its chat. So are
    // marks, when all the things are of one task.
    let of = || match &about {
        Some(about) => parts.talk.results()?.get(&about.result).map(|kept| (kept.task, kept.thread)),
        None => {
            let first = marked.first()?;
            let one = marked.iter().all(|kept| kept.task == first.task);
            Some((first.task.clone().filter(|_| one), first.thread.clone()))
        }
    };
    let placed = named("task").is_some() || named("thread").is_some();
    let (of_task, of_thread) = (!placed).then(of).flatten().unwrap_or_default();
    let thread = chat.thread_for(&principal, named("thread").or(of_thread).as_deref())?;
    if let Some(task) = named("task").or(of_task) {
        let known = chat.in_task(&principal, &task);
        turn.origin.task = known.ok_or_else(|| ApiError::not_found(crate::tr!(works::there_is_no_such_chat)))?.task;
    }
    turn.origin.thread = Some(thread.id.clone());
    turn.origin.about = about;
    turn.origin.timed = named("timer").and_then(|timer| parts.talk.timed_of(&timer, &principal));
    super::place::settle_turn(&chat, &principal, &mut turn);
    let thread = chat.known(turn.origin.thread.as_deref()).unwrap_or(thread);
    // The files held for this message go to the chat's folder now and are read for the model
    // (docs/plans/chat-attach.md, 3.2): a guest may not attach, a station takes no files.
    let (ids, given) = files_of(&body)?;
    if !ids.is_empty() {
        if principal.role == Some(crate::core::identity::Role::Guest) {
            return Err(ApiError::forbidden(crate::tr!(plugins::guest_cannot_add)));
        }
        let files = chat.files().ok_or_else(|| ApiError::conflict(crate::tr!(plugins::files_cannot_be)))?;
        turn.files = files.take(&principal, &thread, &ids, &given)?;
    }
    if !marks.is_empty() {
        let said =
            marks.iter().map(|mark| mark.words.as_str()).chain([turn.text.as_str()]).collect::<Vec<_>>().join("\n");
        turn.origin.language = Some(crate::locale::of_phrase(None, None, &said).to_string());
        let (layer, by, origin, words) =
            (parts.talk.clone(), principal.clone(), turn.origin.clone(), turn.text.clone());
        let taken = tokio::task::spawn_blocking(move || layer.mark(&by, &origin, &words, marks, &marked)).await;
        let taken = taken.ok().flatten().ok_or_else(|| ApiError::internal(crate::tr!(works::chat_did_not)))?;
        turn.origin.marks = Some(taken);
    }
    // The line's card: the files it carries, without their text.
    let card = (!turn.files.is_empty()).then(|| super::attach::card(&turn.files));
    // Through the door to ours when the setting says so for the panel's computer (docs/plans/thinking.md, M4). A
    // message with files goes to the talk's own chain: the door's phrase carries words only, and both keep one history
    // (`panel:<person>`), so a follow-up through the door still sees the files' text.
    let place = crate::thinking::settings::Where::of(crate::door::Kind::Computer, turn.voice);
    let carries = card.is_some() || turn.origin.marks.is_some();
    let ours = !carries && thinking.settings().implementation(place) == crate::thinking::settings::Implementation::Ours;
    let ours = ours && parts.dialog.enabled();
    // «На компьютере …» typed on this computer (docs/plans/touch-voice.md): its own part takes it, as by voice. The
    // screen is this computer's: from elsewhere (a phone) the phrase is the chat's like any other.
    let part = (!carries && caller.zone == crate::platform::http::Zone::Local)
        .then(|| own.called(&turn.text))
        .flatten()
        .and_then(|name| own.thinking(&name).map(|thinking| (name, thinking)));
    let talk = if let Some((name, part)) = part {
        crate::thinking::panel::to_part(&name, part, &principal, &turn, &parts.journal)
    } else if ours {
        crate::thinking::panel::talk(&thinking, &principal, &turn)
    } else {
        super::begin(&parts, &principal, turn)?
    };
    let talk = match slot {
        Some(slot) => known_by(slot, talk),
        None => talk,
    };
    answered(talk, stream, move |request| chat.note_start(request, from_phone, card.clone())).await
}

async fn aside(
    Uses(parts): Uses<Parts>,
    Uses(chat): Uses<Arc<super::chat::Chat>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Value> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let mut turn = turn_of(&body)?;
    let said = body.get("said").and_then(Value::as_str).unwrap_or_default().trim();
    if said.is_empty() {
        return Err(ApiError::bad_request("said: what the person was answered"));
    }
    let said: String = said.chars().take(MAX_TEXT).collect();
    turn.origin.home = caller.zone != crate::platform::http::Zone::Remote;
    turn.origin.place = From::Nobody;
    turn.origin.thread = Some(chat.thread_for(&principal, None)?.id);
    super::place::settle_turn(&chat, &principal, &mut turn);
    let key = parts.talk.key_of(&turn, &principal);
    super::keep_aside(&parts, &principal, &turn, key, &said);
    Ok(ok(serde_json::json!({})))
}

/// The key of a message (talk/once.rs).
fn once_of(body: &Value) -> Result<Option<&str>, ApiError> {
    match body.get("once") {
        None | Some(Value::Null) => Ok(None),
        Some(key) => {
            let key = key.as_str().filter(|key| super::once::valid(key));
            key.map(Some).ok_or_else(|| ApiError::bad_request("`once` is 8 to 64 letters, digits, `-` or `_`"))
        }
    }
}

/// Tells the key which request its message became, whether or not the screen is still there to hear it.
fn known_by(mut slot: Slot, talk: Talk) -> Talk {
    let Talk { mut events, cancel } = talk;
    let (sender, receiver) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let TalkEvent::Start { request, .. } = &event {
                slot.began(request);
            }
            let _ = sender.send(event);
        }
    });
    Talk { events: receiver, cancel }
}

/// The answer to a message that came twice: what the first one was answered.
fn taken_before(request: String, ended: super::once::Ended) -> Talk {
    let (events, receiver) = mpsc::unbounded_channel();
    let _ = events.send(TalkEvent::Start { request, by: "home" });
    let _ = events.send(TalkEvent::Done {
        said: ended.said,
        written: ended.written,
        by: "home",
        ms: 0,
        work: ended.work,
        asks: false,
        remind: None,
        dropped: false,
    });
    Talk { events: receiver, cancel: CancellationToken::new() }
}

/// The talk's events as the caller asked for them: a stream, or the answer once it is whole. `begun` hears its request.
async fn answered(mut talk: Talk, stream: bool, begun: impl Fn(&str) + Send + 'static) -> Result<Response, ApiError> {
    if !stream {
        // The caller going away drops the guard, and that stops the answer.
        let _guard = talk.cancel.clone().drop_guard();
        let mut action = None;
        while let Some(event) = talk.events.recv().await {
            if let TalkEvent::Start { request, .. } = &event {
                begun(request);
            }
            match event {
                TalkEvent::Action { id } => action = Some(id),
                TalkEvent::Done { said, written, by, work, asks, remind, dropped, .. } => {
                    let written = written.filter(|written| *written != said);
                    return Ok(ok(Said { said, written, by, action, work, asks, remind, dropped }).into_response());
                }
                TalkEvent::Error { message, .. } => return Err(ApiError::bad_gateway(message)),
                _ => {}
            }
        }
        return Err(ApiError::bad_gateway(crate::tr!(services::answer_was_cut)));
    }
    let guard = talk.cancel.drop_guard();
    let body = UnboundedReceiverStream::new(talk.events).map(move |event| {
        let _ = &guard;
        if let TalkEvent::Start { request, .. } = &event {
            begun(request);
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

        // A phrase of a call in the panel (docs/plans/simpler-hub.md, stage 1): its own activator, by voice.
        let called = turn_of(&json!({ "text": "А завтра?", "via": "call", "heard": "cloud" })).unwrap();
        assert_eq!((called.origin.activator, called.origin.via), (Activator::Call, Via::Voice));
        assert_eq!(called.origin.why, None);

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
        let cloud = |service: Option<&str>| {
            let service = service.map(|id| serde_json::from_value(json!(id)).unwrap());
            Some(AskedVoice::Cloud { voice: "coral".into(), service })
        };
        assert_eq!(asked_voice(Some(&json!({ "cloud": "coral" }))).unwrap(), cloud(None));
        assert_eq!(
            asked_voice(Some(&json!({ "cloud": "coral", "service": "openai" }))).unwrap(),
            cloud(Some("openai"))
        );
        for wrong in [json!("denis"), json!({}), json!({ "modelId": "" }), json!({ "cloud": 1 })] {
            assert_eq!(asked_voice(Some(&wrong)).unwrap_err().status.as_u16(), 400, "{wrong}");
        }
        assert_eq!(not_here(NotHere::Unknown).status.as_u16(), 404);
        assert_eq!(not_here(NotHere::Alice).status.as_u16(), 409);
    }

    /// The gateway around a handler, as a test sees it: nobody signs in by a key.
    pub(crate) struct Gateless;

    impl crate::platform::http::Gate for Gateless {
        fn home_networks(&self) -> std::sync::Arc<Vec<String>> {
            Default::default()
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
    /// Words nobody typed are nobody's yes, and a voice is one only where its screen is known.
    #[test]
    fn a_phrase_says_where_its_yes_comes_from() {
        use crate::platform::http::Zone;
        use crate::talk::origin::Via;
        let phone = From::Phone { unlocked: false };
        let typed = |body: Value, place| said_from(&body, Via::Text, place, Zone::Local);
        for place in [From::Window, phone, From::PhonePage, From::Outside, From::Nobody] {
            assert_eq!(typed(json!({ "files": [], "marks": [], "ready": false }), place), place, "typed there");
            for not_theirs in [
                json!({ "ready": true }),
                json!({ "files": ["f1"] }),
                json!({ "marks": [{ "result": "r1", "note": "да" }] }),
            ] {
                assert_eq!(typed(not_theirs.clone(), place), From::Nobody, "{not_theirs}");
            }
        }
        let said = |place, zone| said_from(&json!({}), Via::Voice, place, zone);
        assert_eq!(said(From::Window, Zone::Local), From::COMPUTER_VOICE);
        assert_eq!(
            said(From::Window, Zone::Home),
            From::Nobody,
            "a window of another computer: its screen is not known"
        );
        for place in [phone, From::PhonePage, From::Outside, From::Nobody] {
            assert_eq!(said(place, Zone::Local), From::Nobody);
        }
    }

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
    /// The hand check of 11.12, finding 24: the strip knew the kinds that hold a work by a list of its own, and an
    /// agent's own question got no strip. What holds a work comes from its question's kind, as its answers say.
    #[test]
    fn a_question_holds_its_work_as_its_kinds_answers_say() {
        use crate::talk::asked::Kind;
        let (layer, _, _, _) = home_with_projects();
        let mut work = begun(&layer, &principal(), None);
        let of = |work: &mut Work, kind: Kind| {
            work.question = Some(crate::talk::works::Question::new("?".into(), u64::MAX, kind));
            holds(work)
        };
        let kinds =
            [Kind::Permission, Kind::Plan, Kind::Wait, Kind::Budget, Kind::Question, Kind::Signin, Kind::Account];
        for kind in kinds {
            assert!(of(&mut work, kind), "{kind:?} holds its work");
        }
        for kind in [Kind::Ready, Kind::Unfinished, Kind::Apply, Kind::More, Kind::Hand] {
            assert!(!of(&mut work, kind), "{kind:?} is said when the work ends, not held");
        }
        work.question = None;
        assert!(!holds(&work));
    }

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
            (403, "Ответить может тот, кто начал работу, или владелец дома.")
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
