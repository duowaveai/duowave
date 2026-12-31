//! `/home/v1/computer`: this computer led from the hub of its home (docs/plans/hub-and-devices.md, stage 4). `GET` says
//! its models and voices — which are here, which work now, what is coming down — and what it knows of a new version for
//! itself and for the speakers it updates; `PUT …/hearing`, `PUT …/voice` and `POST …/update` do what the same buttons
//! do on this computer, and `POST …/speech` says a phrase in one of its voices («Послушать»). The hub never sends a
//! version: this computer takes its own feed's and checks it itself. `PUT …/speaker` is «Обновлять колонку
//! автоматически» of a speaker it updates.
//!
//! Whom it lets in (`hub_of`): its own home, by the link or by the key made here for the home's gateway, and the hub it
//! joined by an address or a code while it helps it. A home it only lends its strength to is refused.
//!
//! A choice kept at the hub while this computer was away comes with how long ago it was made (`ago`, seconds): a later
//! one a person made here stays, and the answer is `{taken: false, why: "later"}` (models/choices.rs).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};

use super::serve::{allowed, speaks_for_own_home, Door, Needs};
use crate::core::identity::home::Identity;
use crate::helpers::clients::Clients;
use crate::helpers::contract::HubTake;
use crate::models::models_service::{Chosen, VoiceRequest, OWN_PREFIX};
use crate::models::{choices, ModelsService, ServerName};
use crate::placement::watch::{StationGateway, StationGateways};
use crate::platform::http::{ApiError, Body, Caller, Uses};
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::speech::cloud_speech::{ComputerSpeech, Side};
use crate::speech::voice_service::AskedVoice;
use crate::speech::VoiceService;
use crate::talk::routes::{not_here, phrase_of, say, sound};
use crate::updates::feed::is_newer;
use crate::updates::UpdatesService;
use crate::voice_lab::VoiceLabService;

/// What this computer knows of releases counts as fresh this long: an update asked of it looks at the feed again after.
const RELEASE_FRESH: Duration = Duration::from_secs(600);

pub fn router<S: super::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/home/v1/computer", get(view))
        .route("/home/v1/computer/hearing", put(hearing))
        .route("/home/v1/computer/voice", put(voice).delete(call_off_voice))
        .route("/home/v1/computer/speech", post(speech))
        .route("/home/v1/computer/update", post(update))
        .route("/home/v1/computer/speaker", put(speaker))
}

/// The hub that leads this computer: its own home's, or the one it joined and helps now.
fn hub_of(door: &Door, clients: &Clients, identity: &Identity, caller: &Caller) -> Result<(), ApiError> {
    allowed(door, caller, Needs::Status)?;
    if speaks_for_own_home(caller) {
        return Ok(());
    }
    // The words are read at the hub: they name this computer.
    let name = identity.gateway().map(|me| me.name).unwrap_or_default();
    match caller.link().map(|link| clients.hub_take(&link.client, link.own_home)) {
        Some(HubTake::Yes) => Ok(()),
        Some(HubTake::HelpOff) => Err(ApiError::forbidden(crate::tr!(hub::name_helps_no_hub, name = name))),
        _ => Err(ApiError::forbidden(crate::tr!(hub::name_has_another_hub, name = name))),
    }
}

fn answer(body: Value) -> Response {
    axum::Json(body).into_response()
}

/// A person chose here after the hub's choice was made: theirs stays.
fn later() -> Response {
    answer(json!({ "taken": false, "why": "later" }))
}

#[derive(Debug, Default, Deserialize)]
struct Ask {
    /// Without the open registry's voices that are not here: the hub keeps this answer for when the computer sleeps.
    #[serde(default)]
    brief: Option<String>,
    /// `update`: only the versions, for the hub's «Обновления».
    #[serde(default)]
    only: Option<String>,
    /// «Проверить сейчас» there: the feed is read before the answer.
    #[serde(default)]
    check: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn view(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(models): Uses<Arc<ModelsService>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    Uses(stations): Uses<Arc<StationGateways>>,
    caller: Caller,
    Query(ask): Query<Ask>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    if ask.check.is_some() {
        updates.check().await?;
    }
    let mut told = json!({
        "os": crate::core::build::own_os(),
        "version": crate::VERSION,
        "update": updates.status(),
        "speakers": speakers(&stations),
    });
    if ask.only.as_deref() != Some("update") {
        let sides = ComputerSpeech::read(&settings);
        told["hearing"] = json!(sides.hearing);
        told["voice"] = json!(sides.voice);
        let mut shop = serde_json::to_value(models.view().await?).map_err(ApiError::internal)?;
        if ask.brief.is_some() {
            only_near(&mut shop);
        }
        told["models"] = shop;
    }
    Ok(answer(told))
}

/// Leaves out the open registry's voices that are neither here, nor chosen, nor advised for the home's language: a
/// hundred and fifty cards nobody reads.
fn only_near(shop: &mut Value) {
    let waiting = shop["ttsPending"]["modelId"].as_str().map(str::to_string);
    let Some(cards) = shop.get_mut("tts").and_then(Value::as_array_mut) else { return };
    cards.retain(|card| {
        card["source"] != "registry"
            || card["installed"] == true
            || card["active"] == true
            || card["recommended"] == true
            || (waiting.is_some() && card["id"].as_str() == waiting.as_deref())
    });
}

/// The speakers whose hub this computer updates: their versions, what it gives them now, and how that goes.
fn speakers(stations: &StationGateways) -> Vec<Value> {
    let views = stations.views().into_iter();
    views
        .map(|view| {
            json!({
                "key": view.key,
                "device": view.record.as_ref().and_then(|record| record.device.clone()),
                "version": view.version,
                "update": view.update,
                "plan": view.plan,
                "after": view.after_computer,
                "updating": view.live.updating,
                "sent": view.live.sent,
                "error": view.live.update_error,
                "note": view.live.update_note,
                "reachable": view.live.reachable,
                "auto": view.record.as_ref().map(|record| record.auto_update),
            })
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct Hearing {
    /// The card of the recognition model.
    model: String,
    #[serde(default)]
    ago: Option<u64>,
}

/// «Сменить модель»: a model that is not here comes down, the former one works till then. The cloud that heard for this
/// computer gives way to it.
#[allow(clippy::too_many_arguments)]
async fn hearing(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(models): Uses<Arc<ModelsService>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(asked): Body<Hearing>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    let at = choices::made(Duration::from_secs(asked.ago.unwrap_or_default()));
    if asked.ago.is_some() && choices::later(&settings, choices::HEARING, at) {
        return Ok(later());
    }
    let actor = caller.actor();
    let activated = models.activate_asr(&asked.model, actor.clone()).await?;
    let mut sides = ComputerSpeech::read(&settings);
    if sides.hearing == Side::Cloud {
        sides.hearing = Side::Here;
        sides.bridge = false;
        sides.variant = None;
        sides.write(&settings, actor.clone())?;
    }
    choices::note(&settings, choices::HEARING, at);
    put_to_work(&models, activated.needs_restart, ServerName::Asr, actor);
    Ok(answer(json!({ "taken": true })))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Voice {
    model_id: String,
    #[serde(default)]
    voice_id: Option<String>,
    /// Download what it needs, and switch it on once it is here.
    #[serde(default)]
    install: bool,
    /// Start it on tight memory.
    #[serde(default)]
    anyway: bool,
    #[serde(default)]
    ago: Option<u64>,
}

/// «Сменить голос»: a voice that is not here waits for its files (202, `pending`) with `install`, and says what it needs
/// without it (409, `errors.needs`); tight memory is 428, as on this computer.
#[allow(clippy::too_many_arguments)]
async fn voice(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(models): Uses<Arc<ModelsService>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(asked): Body<Voice>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    let at = choices::made(Duration::from_secs(asked.ago.unwrap_or_default()));
    if asked.ago.is_some() && choices::later(&settings, choices::VOICE, at) {
        return Ok(later());
    }
    // Alice's own voice is a speaker's: a computer has none of it to give.
    if asked.model_id == "yandex" {
        return Err(ApiError::not_found(crate::tr!(services::no_such_voice)));
    }
    let mut body = json!({ "modelId": asked.model_id });
    if let Some(voice) = &asked.voice_id {
        body["voiceId"] = json!(voice);
    }
    let request = VoiceRequest { install: asked.install, anyway: asked.anyway, ..VoiceRequest::of(&body) };
    let actor = caller.actor();
    // Not while the hub names its character here: whichever came first would lose its voice to the other.
    let _turn = models.voice_turn.lock().await;
    let chosen = models.choose(request, actor.clone()).await?;
    choices::note(&settings, choices::VOICE, at);
    match chosen {
        Chosen::Active(activated) => {
            put_to_work(&models, activated.needs_restart, ServerName::Tts, actor);
            Ok(answer(json!({ "taken": true })))
        }
        Chosen::Pending(pending) => {
            Ok((StatusCode::ACCEPTED, axum::Json(json!({ "taken": true, "pending": pending }))).into_response())
        }
    }
}

/// A server of one's own that takes a model only with its restart: whoever chose it from afar has no button for it.
pub(crate) fn put_to_work(
    models: &Arc<ModelsService>,
    needs_restart: bool,
    which: ServerName,
    actor: Option<crate::core::events::Actor>,
) {
    if !needs_restart {
        return;
    }
    let models = models.clone();
    tokio::spawn(async move {
        if let Err(error) = models.restart_server(which, actor).await {
            tracing::warn!("models: what the hub chose is not at work yet: {}", error.message);
        }
    });
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    #[serde(default)]
    text: Option<String>,
    model_id: String,
    #[serde(default)]
    voice_id: Option<String>,
}

/// «Послушать» at a voice of this computer before it is chosen: the phrase said by it, as a WAV. A voice made here gives
/// its own first sample: its server would start for one phrase.
#[allow(clippy::too_many_arguments)]
async fn speech(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(voices): Uses<Arc<VoiceService>>,
    Uses(voice_lab): Uses<Arc<VoiceLabService>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    caller: Caller,
    Body(asked): Body<Sample>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    if let Some(own) = asked.model_id.strip_prefix(OWN_PREFIX) {
        return Ok(sound(own_sample(&voice_lab, own).await?));
    }
    let text = phrase_of(asked.text.as_deref())?;
    let voice = AskedVoice::Catalog { model_id: asked.model_id.clone(), voice_id: asked.voice_id.clone() };
    let sampler = voices.sampler(&voice).map_err(not_here)?;
    // The hub going away (its panel closed) drops the request, and that stops the synthesis.
    let cancel = tokio_util::sync::CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    Ok(sound(say(&voices, &secrets, &sampler, text, &cancel).await?))
}

/// The first sample of a voice made here.
pub(crate) async fn own_sample(voice_lab: &VoiceLabService, voice: &str) -> Result<bytes::Bytes, ApiError> {
    let sample = voice_lab.sample_path(voice, Some(1))?;
    let wav = tokio::fs::read(&sample).await;
    Ok(wav.map_err(|_| ApiError::not_found(crate::tr!(services::no_such_sample)))?.into())
}

/// The voice on its way called off: the former one goes on.
async fn call_off_voice(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(models): Uses<Arc<ModelsService>>,
    caller: Caller,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    models.cancel_pending(caller.actor()).await;
    Ok(answer(json!({ "taken": true })))
}

#[derive(Debug, Default, Deserialize)]
struct Update {
    /// `self` (the default): this computer alone; `all`: this computer, then the speaker it gives its version to.
    #[serde(default)]
    what: Option<String>,
    /// The speaker, by its device or by its key here; else the only one this computer updates.
    #[serde(default)]
    speaker: Option<String>,
    /// The version the hub saw offered: a feed read before that release is read again.
    #[serde(default)]
    version: Option<String>,
}

/// «Обновить»: this computer's own feed is looked at, and its own update started; with `all` the speaker follows
/// (placement/watch.rs, `computerFirst`). Nothing newer: `{taken: false, why: "latest"}`.
#[allow(clippy::too_many_arguments)]
async fn update(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    Uses(stations): Uses<Arc<StationGateways>>,
    caller: Caller,
    Body(asked): Body<Update>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    if asked.what.as_deref() == Some("all") {
        let station = station_of(&stations, asked.speaker.as_deref())?;
        let started = station.start_update(asked.version.as_deref(), caller.actor()).await?;
        return Ok(answer(json!({ "taken": true, "way": started.way, "version": started.version })));
    }
    let own = updates.own_release();
    if own.installing {
        return Ok(answer(json!({ "taken": true, "way": "self", "version": own.offer })));
    }
    let known = own.offer.as_ref().unwrap_or(&own.current);
    let newer = asked.version.as_deref().is_some_and(|wanted| is_newer(wanted, known));
    if newer || own.checked_at.as_deref().is_none_or(|at| crate::utils::time::older_than(at, RELEASE_FRESH)) {
        updates.check().await?;
    }
    let own = updates.own_release();
    let Some(version) = own.offer else {
        // The feed did not answer: that is why, not «nothing newer».
        return match own.error {
            Some(error) => Err(ApiError::bad_gateway(error)),
            None => Ok(answer(json!({ "taken": false, "why": "latest", "version": own.current }))),
        };
    };
    updates.install()?;
    tracing::info!("updates: the hub asked this computer for {version}");
    Ok(answer(json!({ "taken": true, "way": "self", "version": version })))
}

fn station_of(stations: &StationGateways, named: Option<&str>) -> Result<Arc<StationGateway>, ApiError> {
    let station = named.and_then(|named| stations.find(named)).or_else(|| stations.pick(None));
    station.ok_or_else(|| ApiError::conflict(crate::tr!(placement::hub_is_not)))
}

#[derive(Debug, Deserialize)]
struct Speaker {
    #[serde(default)]
    speaker: Option<String>,
    auto: bool,
}

/// «Обновлять колонку автоматически»: this computer sends the speaker every new version it gets itself.
async fn speaker(
    Uses(door): Uses<Door>,
    Uses(clients): Uses<Arc<Clients>>,
    Uses(identity): Uses<Arc<Identity>>,
    Uses(stations): Uses<Arc<StationGateways>>,
    caller: Caller,
    Body(asked): Body<Speaker>,
) -> Result<Response, ApiError> {
    hub_of(&door, &clients, &identity, &caller)?;
    station_of(&stations, asked.speaker.as_deref())?.set_auto_update(asked.auto, caller.actor())?;
    Ok(answer(json!({ "taken": true })))
}
