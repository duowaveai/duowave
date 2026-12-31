//! A computer of the home led from its hub (docs/plans/hub-and-devices.md, stage 4): its recognition model, its voice
//! and its update, from any panel of the home — `GET /api/v1/helpers/{id}/computer`, `PUT …/hearing`, `PUT …/voice`,
//! `POST …/update`, and `DELETE` of each; `POST …/speech` is «Послушать» at one of its voices. The hub asks the computer
//! (`/home/v1/computer`, crates/duowave-pc, home_server/computer.rs), and the computer does it as by its own buttons.
//!
//! A computer that sleeps: the choice is kept (`COMPUTERS_WAITING`) and given once it is on the line again (`watch`),
//! out of the models it said last (`COMPUTERS_KNOWN`). A model or a voice waits until it is taken or called off, an
//! update no longer than a day. A choice goes with how long ago it was made: a later one made on the computer stays.
//!
//! A computer with an older DuoWave is changed on itself only.
//!
//! «Обновления» as one list (updates/home) asks here for every computer's versions and gives it its update.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::contract::{Ability, COMPUTER_SINCE};
use super::home_voice::HomeVoice;
use super::remote::RemoteHelper;
use super::{locked, no_such_helper, reach_of, HelperSetting, Helpers, Parts, SELF};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::core::identity::permissions::{use_of, CONNECTORS_MANAGE, MODELS_MANAGE, STATION_VIEW, SYSTEM_UPDATE};
use crate::course::{kinds, person, Event, How, DUOWAVE, NONE};
use crate::platform::http::{ok, Api, ApiError, ApiResult, Body, Caller, Uses};
use crate::settings::definitions::{
    ComputerWaits, KnownComputer, WaitingChoice, WaitingUpdate, COMPUTERS_KNOWN, COMPUTERS_WAITING, PERSONA,
};
use crate::settings::SettingsService;
use crate::skills::capabilities::CapabilityName;
use crate::speech::cloud_speech::Part as CloudPart;
use crate::utils::time::{now_iso, older_than};

/// How long an update waits for a computer that is away, and how long one it took is told as going: as the speaker's
/// turn after its computer does (crates/duowave-pc, placement/watch.rs, `AFTER_COMPUTER_FOR`).
pub const UPDATE_WAITS: Duration = Duration::from_secs(24 * 3600);
/// A model or a voice is chosen at once; an update reads the computer's feed first; a phrase is said to its end.
const ASK: Duration = Duration::from_secs(30);
const ASK_UPDATE: Duration = Duration::from_secs(60);
const SAY: Duration = Duration::from_secs(60);
/// The versions alone are at hand; with them read from the feed anew they take as long as an update.
const ASK_VERSIONS: Duration = Duration::from_secs(5);
/// What still waits for a computer on the line is tried again after this, this many times.
const AGAIN: Duration = Duration::from_secs(30);
const TRIES: usize = 3;

pub fn router<S: super::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/helpers/{id}/computer", get(view))
        .route("/api/v1/helpers/{id}/computer/hearing", put(hearing).delete(call_off_hearing))
        .route("/api/v1/helpers/{id}/computer/voice", put(voice).delete(call_off_voice))
        .route("/api/v1/helpers/{id}/computer/speech", post(speech))
        .route("/api/v1/helpers/{id}/computer/update", post(update).delete(call_off_update))
}

/// The home's computers as they are led from here.
#[derive(Default)]
pub(crate) struct Led {
    /// One talk with a computer at a time, by its own id: a choice made now never crosses one that waited.
    turns: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// The computers whose waiting choices are about to be given: a burst of their events is one look.
    coming: Mutex<HashSet<String>>,
    /// Something of the list of who hears and who speaks is on its way, and its readers are about to hear of it
    /// (choices/watch.rs).
    pub(super) moves: AtomicBool,
}

impl Led {
    fn turn(&self, computer: &str) -> Arc<tokio::sync::Mutex<()>> {
        locked(&self.turns).entry(computer.to_string()).or_default().clone()
    }
}

/// What is chosen for a computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Hearing,
    Voice,
}

impl Part {
    pub(super) fn name(self) -> &'static str {
        match self {
            Part::Hearing => "hearing",
            Part::Voice => "voice",
        }
    }

    pub(super) fn ability(self) -> Ability {
        match self {
            Part::Hearing => Ability::Hearing,
            Part::Voice => Ability::Voice,
        }
    }

    /// The same work as the clouds' setting names it.
    pub(super) fn of_cloud(self) -> CloudPart {
        match self {
            Part::Hearing => CloudPart::Hearing,
            Part::Voice => CloudPart::Voice,
        }
    }

    pub(super) fn other(self) -> Part {
        match self {
            Part::Hearing => Part::Voice,
            Part::Voice => Part::Hearing,
        }
    }

    pub(super) fn of(self, waits: &mut ComputerWaits) -> &mut Option<WaitingChoice> {
        match self {
            Part::Hearing => &mut waits.hearing,
            Part::Voice => &mut waits.voice,
        }
    }
}

/// How a computer can be led now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    /// On the line: it is asked at once.
    Up,
    /// Away: what is chosen waits for it.
    Away,
    /// Its DuoWave is older than `/home/v1/computer`: changed on itself only.
    Older,
    /// Not used by the home: switched off, or kept out by «Что может уходить из дома».
    Off,
    /// On the line, and it does not let this hub lead it: «Помогать хабу» is off there, or it has a hub of its own.
    Refused,
}

/// What a computer has to hear and speak with, for the list of all who can (choices).
pub(super) struct Has {
    /// Its own id, the same by whichever entry it was reached.
    pub key: String,
    pub reach: Reach,
    /// Every model and voice of its, as it says them now. While it is away: as it said them last.
    pub models: Option<Value>,
    pub waits: ComputerWaits,
    /// Why it cannot be led from here, and what to do.
    pub why: Option<String>,
}

/// What a computer says of its versions, for «Обновления» (updates/home).
#[derive(Debug, Clone)]
pub struct Versions {
    pub reach: Reach,
    /// Its answer of now: `update`, its own word on releases (`UpdateStatus`), and `speakers`, which it updates.
    pub told: Option<Value>,
    /// What it said last (`COMPUTERS_KNOWN`).
    pub known: Option<Value>,
    /// The version its status said last.
    pub program: Option<String>,
    /// An update that waits for it, or that it took.
    pub update: Option<WaitingUpdate>,
    /// Why it cannot be updated from here, and what to do there.
    pub why: Option<String>,
}

/// What came of an update asked of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Taken,
    /// It found nothing newer.
    Latest,
    /// It did not answer.
    Away,
    Refused(String),
}

/// A computer of the home: its entry, its own id — what is kept of it goes by this —, and the road to it.
struct Computer {
    entry: HelperSetting,
    key: String,
    reach: Reach,
    /// While it is on the line.
    remote: Option<Arc<RemoteHelper>>,
}

impl Computer {
    /// Its road while it is on the line; None while it is away and what is chosen waits. One that cannot be led from here
    /// at all is refused with what to do.
    fn road(&self) -> Result<Option<&Arc<RemoteHelper>>, ApiError> {
        let name = &self.entry.name;
        match self.reach {
            Reach::Older => Err(ApiError::conflict(crate::tr!(hub::name_is_changed_there, name = name))),
            Reach::Off => Err(ApiError::conflict(crate::tr!(hub::name_is_not_used, name = name))),
            _ => Ok(self.remote.as_ref()),
        }
    }
}

/// What a computer answered; None where a call gives none: the computer is away, or its link broke on the way.
type Told = Option<(StatusCode, Value)>;

async fn told(response: reqwest::Response) -> Told {
    let status = StatusCode::from_u16(response.status().as_u16()).ok()?;
    let told: Value = response.json().await.unwrap_or_default();
    // The link's own «away» is plain words, never an answer of the computer.
    (status.is_success() || told.is_object()).then_some((status, told))
}

/// A computer's refusal, passed on as it said it: its status, its words, what it needs (`errors`).
fn refusal(status: StatusCode, told: &Value) -> ApiError {
    let message = told["message"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {status}"));
    ApiError { status, message, errors: told.get("errors").filter(|errors| !errors.is_null()).cloned() }
}

/// A card among the computer's models, by its id: its title for people, with the voice's name where a model has several.
fn title_of(computer: &Value, part: Part, model: &str, voice: Option<&str>) -> Option<String> {
    let models = &computer["models"];
    match part {
        Part::Hearing => {
            let card = models["asr"].as_array()?.iter().find(|card| card["id"] == model || card["model"] == model)?;
            card["title"].as_str().map(str::to_string)
        }
        Part::Voice => {
            let card = models["tts"].as_array()?.iter().find(|card| card["id"] == model)?;
            // «Silero v4 — пять голосов»: what the catalog adds after the dash is no part of the name.
            let title = card["title"].as_str()?.split(" — ").next()?;
            let several = card["voices"].as_array().filter(|voices| voices.len() > 1);
            let named = several.and_then(|voices| voices.iter().find(|entry| entry["id"].as_str() == voice));
            Some(
                named
                    .and_then(|entry| entry["name"].as_str())
                    .map_or_else(|| title.into(), |name| format!("{title}, {name}")),
            )
        }
    }
}

/// What works on the computer now, by the same names.
fn title_now(computer: &Value, part: Part) -> Option<String> {
    let models = &computer["models"];
    let list = if part == Part::Hearing { &models["asr"] } else { &models["tts"] };
    let card = list.as_array()?.iter().find(|card| card["active"] == true)?["id"].as_str()?;
    title_of(computer, part, card, models["ttsActive"]["voiceId"].as_str().filter(|_| part == Part::Voice))
}

/// What is kept of a computer's answer for when it sleeps: its cards and what works, without what is only of this
/// moment — a download's megabytes, a server's restart, the versions.
fn to_keep(told: &Value) -> Value {
    let mut models = serde_json::Map::new();
    for name in ["asr", "tts", "ttsActive", "voice", "speaking", "mode"] {
        models.insert(name.into(), told["models"][name].clone());
    }
    let local = &told["models"]["localAsr"];
    if local.is_object() {
        models.insert("localAsr".into(), json!({ "model": local["model"], "installed": local["installed"] }));
    }
    json!({
        "os": told["os"],
        "version": told["version"],
        "hearing": told["hearing"],
        "voice": told["voice"],
        "models": models,
        "speakers": speakers_to_keep(told),
    })
}

/// Which speakers it updates, for «Обновления» while it sleeps: nobody else knows that they run DuoWave.
fn speakers_to_keep(told: &Value) -> Value {
    let speakers = told["speakers"].as_array().into_iter().flatten();
    speakers
        .map(|speaker| {
            let kept = ["key", "device", "version", "auto"].map(|name| (name.to_string(), speaker[name].clone()));
            Value::Object(kept.into_iter().collect())
        })
        .collect()
}

impl Helpers {
    /// The computer of an entry, by any of the entries that name it: at home, or dialing in from elsewhere.
    fn computer(&self, id: &str) -> Result<Computer, ApiError> {
        let entry = self.entry(id).ok_or_else(no_such_helper)?;
        let snap = self.snap();
        let same = |other: &&HelperSetting| {
            other.id == entry.id || (entry.helper_id.is_some() && other.helper_id == entry.helper_id)
        };
        let roads: Vec<Arc<RemoteHelper>> = snap
            .list
            .iter()
            .filter(same)
            .filter(|other| other.enabled && snap.away.lets(reach_of(other)))
            .filter_map(|other| self.remote(other))
            .collect();
        let remote = roads.iter().find(|remote| remote.up()).cloned();
        let status = remote.as_ref().or(roads.first()).and_then(|remote| remote.status());
        let reach = match (roads.is_empty(), status) {
            (true, _) => Reach::Off,
            (false, Some(status)) if status.contract.version < COMPUTER_SINCE => Reach::Older,
            (false, _) if remote.is_some() => Reach::Up,
            _ => Reach::Away,
        };
        let key = entry.helper_id.clone().unwrap_or_else(|| entry.id.clone());
        Ok(Computer { entry, key, reach, remote })
    }

    /// A call to the computer in the language of whoever asked here, else the home's: its words come back in it. None: it
    /// gave no answer.
    async fn call_computer(
        &self,
        remote: &RemoteHelper,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        wait: Duration,
    ) -> Option<reqwest::Response> {
        let language = crate::locale::text::language_now().unwrap_or_else(|| crate::locale::current(&self.settings));
        let mut request = crate::utils::http::client()
            .request(method, format!("{}/home/v1/computer{path}", remote.base().trim_end_matches('/')))
            .bearer_auth(remote.credential())
            .header(reqwest::header::ACCEPT_LANGUAGE, language)
            .timeout(wait);
        if let Some(body) = body {
            request = request.json(body);
        }
        request
            .send()
            .await
            .map_err(|error| tracing::info!("helpers: «{}» did not answer its hub: {error}", remote.id()))
            .ok()
    }

    async fn ask_computer(
        &self,
        remote: &RemoteHelper,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        wait: Duration,
    ) -> Told {
        told(self.call_computer(remote, method, path, body, wait).await?).await
    }

    fn waits_of(&self, computer: &str) -> ComputerWaits {
        let all = self.settings.get(&COMPUTERS_WAITING, None).unwrap_or_default();
        all.get(computer).cloned().unwrap_or_default()
    }

    /// Changes what waits for a computer: one read and one write, only when something changes. What waited for a computer
    /// the home knows no more goes with it.
    fn change_waits(&self, computer: &str, change: impl FnOnce(&mut ComputerWaits)) -> Result<(), ApiError> {
        let _writing = locked(&self.writing);
        let before = self.settings.peek(&COMPUTERS_WAITING)?.unwrap_or_default();
        let mut all = before.clone();
        change(all.entry(computer.to_string()).or_default());
        let known = self.snap();
        all.retain(|key, waits| {
            let named = |entry: &HelperSetting| entry.helper_id.as_deref().unwrap_or(&entry.id) == key;
            !waits.is_empty() && known.list.iter().any(named)
        });
        if all != before {
            self.settings.set(&COMPUTERS_WAITING, &all, None)?;
        }
        Ok(())
    }

    fn known_of(&self, computer: &str) -> Option<KnownComputer> {
        self.settings.get(&COMPUTERS_KNOWN, None)?.remove(computer)
    }

    /// Keeps the computer's models as it said them now, written only when they changed. true — they did.
    fn keep_known(&self, computer: &str, told: &Value) -> bool {
        let kept = to_keep(told);
        self.keep(computer, |_| Some(KnownComputer { at: now_iso(), computer: kept }))
    }

    /// The speakers it updates, renewed in what is known of it.
    fn keep_speakers(&self, computer: &str, told: &Value) {
        let kept = speakers_to_keep(told);
        self.keep(computer, |known| {
            let mut known = known?;
            known.computer["speakers"] = kept;
            Some(known)
        });
    }

    fn keep(&self, computer: &str, change: impl FnOnce(Option<KnownComputer>) -> Option<KnownComputer>) -> bool {
        let _writing = locked(&self.writing);
        let mut all = self.settings.get(&COMPUTERS_KNOWN, None).unwrap_or_default();
        let before = all.get(computer).cloned();
        let changed = |known: &KnownComputer| before.as_ref().is_none_or(|before| before.computer != known.computer);
        let Some(known) = change(before.clone()).filter(changed) else { return false };
        all.insert(computer.to_string(), known);
        if let Err(error) = self.settings.set(&COMPUTERS_KNOWN, &all, None) {
            tracing::warn!("helpers: what «{computer}» said of itself is not kept: {}", error.message);
        }
        true
    }

    fn character_now(&self) -> Option<String> {
        self.settings.get(&PERSONA, None).and_then(|persona| persona.preset_id)
    }

    /// `device.changed`: a model or a voice chosen for a computer from here, and what came of it.
    fn note_change(&self, computer: &Computer, part: Part, choice: &WaitingChoice, came: Came) {
        let from = self.known_of(&computer.key).and_then(|known| title_now(&known.computer, part));
        let (who, how) = match (&came.by, choice.by.as_deref()) {
            (Some(actor), _) => (person(&actor.id), How::Said),
            (None, Some(by)) if !came.waited => (person(by), How::Said),
            _ => (DUOWAVE.to_string(), How::Seen),
        };
        self.settings.course().write(Event::new(NONE, kinds::DEVICE_CHANGED, &who, how).data(json!({
            "device": computer.entry.id,
            "what": part.name(),
            "from": from,
            "to": choice.title,
            "waits": came.waited,
            "outcome": came.outcome,
            "why": came.why,
        })));
    }

    /// The version a computer's status says now, after another one (`note_status`): an update of it, the hub's when the
    /// hub asked for one.
    pub(super) fn computer_updated(&self, id: &str, before: &str, now: &str) {
        let Some(entry) = self.entry(id) else { return };
        let key = entry.helper_id.clone().unwrap_or_else(|| entry.id.clone());
        let asked = self.waits_of(&key).update.is_some_and(|update| update.given.is_some());
        if asked {
            let _ = self.change_waits(&key, |waits| waits.update = None);
        }
        self.note_update(id, before, now, if asked { "hub" } else { "itself" }, None);
    }

    fn note_update(&self, id: &str, from: &str, to: &str, by: &str, why: Option<&str>) {
        let outcome = if why.is_some() { "failed" } else { "done" };
        self.settings.course().write(Event::new(NONE, kinds::DEVICE_UPDATED, DUOWAVE, How::Seen).data(json!({
            "device": id, "from": from, "to": to, "by": by, "outcome": outcome, "why": why,
        })));
    }

    /// One choice given to the computer. `ago` — it waited since then, and its download was agreed to with it.
    async fn give(&self, remote: &RemoteHelper, part: Part, choice: &WaitingChoice, given: Given) -> Told {
        let mut body = match part {
            Part::Hearing => json!({ "model": choice.model }),
            Part::Voice => json!({
                "modelId": choice.model,
                "voiceId": choice.voice,
                "install": given.install,
                "anyway": given.anyway,
            }),
        };
        if given.waited {
            let since = choice.at.parse::<chrono::DateTime<chrono::Utc>>().unwrap_or_else(|_| chrono::Utc::now());
            body["ago"] = json!(chrono::Utc::now().signed_duration_since(since).num_seconds().max(0));
        }
        self.ask_computer(remote, reqwest::Method::PUT, &format!("/{}", part.name()), Some(&body), ASK).await
    }

    /// What waits for a computer that is on the line again, given to it; then its models as it says them now.
    async fn caught_up(&self, parts: &Parts, home: &HomeVoice, id: &str) {
        for tried in 0..TRIES {
            if tried > 0 {
                tokio::time::sleep(AGAIN).await;
            }
            let Ok(computer) = self.computer(id) else { return };
            let (Reach::Up, Some(remote)) = (computer.reach, computer.remote.clone()) else { return };
            let turn = self.led.turn(&computer.key);
            let _turn = turn.lock().await;
            let hearing = self.give_waiting(home, &computer, &remote, Part::Hearing).await;
            let voice = self.give_waiting(home, &computer, &remote, Part::Voice).await;
            let update = self.give_waiting_update(parts, &computer, &remote).await;
            let told = self.ask_computer(&remote, reqwest::Method::GET, "?brief=1", None, ASK).await;
            if let Some((_, told)) = told.as_ref().filter(|(status, _)| status.is_success()) {
                self.keep_known(&computer.key, told);
                self.settle_update(&computer, told);
            }
            if hearing && voice && update && told.is_some() {
                return;
            }
        }
    }

    /// Gives a waiting model or voice. false — the computer gave no answer: it waits on.
    async fn give_waiting(&self, home: &HomeVoice, computer: &Computer, remote: &RemoteHelper, part: Part) -> bool {
        let mut waits = self.waits_of(&computer.key);
        let Some(choice) = part.of(&mut waits).take().filter(|choice| choice.why.is_none()) else { return true };
        // Another character came since, with a voice of its own.
        let character = self.character_now().filter(|_| part == Part::Voice);
        let replaced = character.is_some_and(|id| {
            choice.character.as_deref() != Some(&id)
                && (home.package_of)(&id).is_some_and(|package| !package.is_empty())
        });
        let told = match replaced {
            true => Some((StatusCode::OK, json!({ "taken": false, "why": "later" }))),
            false => self.give(remote, part, &choice, Given { waited: true, install: true, anyway: false }).await,
        };
        let Some((status, told)) = told else { return false };
        let refused = (!status.is_success()).then(|| refusal(status, &told).message);
        let outcome = match (&refused, told["taken"].as_bool()) {
            (Some(_), _) => "refused",
            (None, Some(false)) => "later",
            _ => "taken",
        };
        tracing::info!("helpers: «{}» was away: its {} «{}» — {outcome}", computer.entry.id, part.name(), choice.title);
        // Only this very choice: another may have come while the computer answered.
        let kept = self.change_waits(&computer.key, |waits| {
            let kept = part.of(waits);
            if kept.as_ref().is_some_and(|kept| kept.at == choice.at) {
                *kept = refused.clone().map(|why| WaitingChoice { why: Some(why), ..choice.clone() });
            }
        });
        if let Err(error) = kept {
            tracing::warn!("helpers: what waited for «{}» is kept: {}", computer.entry.id, error.message);
        }
        self.note_change(
            computer,
            part,
            &choice,
            Came { waited: true, outcome: Some(outcome), why: refused, by: None },
        );
        if outcome == "taken" && choice.take {
            if let Err(error) = self.put_in_charge(home, part.ability(), &computer.entry.id, None) {
                tracing::warn!("helpers: {} did not go to «{}»: {}", part.name(), computer.entry.id, error.message);
            }
        }
        true
    }

    /// Asks a waiting update of the computer; one that waited a day is dropped. false — no answer: it waits on.
    async fn give_waiting_update(&self, parts: &Parts, computer: &Computer, remote: &RemoteHelper) -> bool {
        let Some(update) = self.waits_of(&computer.key).update else { return true };
        if older_than(&update.at, UPDATE_WAITS) {
            tracing::info!(
                "helpers: the update asked of «{}» at {} is dropped: a day old",
                computer.entry.id,
                update.at
            );
            let _ = self.change_waits(&computer.key, |waits| waits.update = None);
            return true;
        }
        if update.given.is_some() {
            return true;
        }
        let told = self.ask_update(parts, remote, update.all).await;
        let Some((status, told)) = told else { return false };
        let taken = status.is_success() && told["taken"] != false;
        if !status.is_success() {
            let why = refusal(status, &told).message;
            let from = computer.entry.program.clone().unwrap_or_default();
            self.note_update(&computer.entry.id, &from, "", "hub", Some(&why));
        }
        let _ = self.change_waits(&computer.key, |waits| waits.update = taken.then(|| given(update, &told)));
        true
    }

    async fn ask_update(&self, parts: &Parts, remote: &RemoteHelper, all: bool) -> Told {
        // The speaker this hub runs on: a computer may give its version to several.
        let speaker = parts.placement.station_self().0;
        let body = json!({ "what": if all { "all" } else { "self" }, "speaker": speaker });
        self.ask_computer(remote, reqwest::Method::POST, "/update", Some(&body), ASK_UPDATE).await
    }

    /// The models of the computer of an entry, asked now and for no longer than `wait`. Nothing of the answer is kept.
    pub(super) async fn models_of(&self, id: &str, wait: Duration) -> Result<Has, ApiError> {
        let computer = self.computer(id)?;
        let mut has = Has {
            reach: computer.reach,
            models: None,
            waits: self.waits_of(&computer.key),
            why: computer.road().err().map(|error| error.message),
            key: computer.key.clone(),
        };
        if let (Reach::Up, Some(remote)) = (computer.reach, &computer.remote) {
            match self.ask_computer(remote, reqwest::Method::GET, "", None, wait).await {
                Some((status, mut told)) if status.is_success() => has.models = Some(told["models"].take()),
                Some((status, told)) => {
                    has.reach = Reach::Refused;
                    has.why = Some(refusal(status, &told).message);
                }
                None => has.reach = Reach::Away,
            }
        }
        if has.reach == Reach::Away {
            has.models = self.known_of(&computer.key).map(|mut known| known.computer["models"].take());
        }
        Ok(has)
    }

    /// The versions of the computer of an entry, asked now (`check`: with its feed read anew); while it is away, what is
    /// known of it. None: the home knows no such entry.
    pub async fn versions_of(&self, id: &str, check: bool) -> Option<Versions> {
        let computer = self.computer(id).ok()?;
        let mut versions = Versions {
            reach: computer.reach,
            told: None,
            known: self.known_of(&computer.key).map(|known| known.computer),
            program: computer.entry.program.clone(),
            update: None,
            why: None,
        };
        if let (Reach::Up, Some(remote)) = (computer.reach, &computer.remote) {
            let (path, wait) =
                if check { ("?only=update&check=1", ASK_UPDATE) } else { ("?only=update", ASK_VERSIONS) };
            match self.ask_computer(remote, reqwest::Method::GET, path, None, wait).await {
                Some((status, told)) if status.is_success() => {
                    self.settle_update(&computer, &told);
                    self.keep_speakers(&computer.key, &told);
                    versions.told = Some(told);
                }
                Some((status, told)) => {
                    versions.reach = Reach::Refused;
                    versions.why = Some(refusal(status, &told).message);
                }
                None => {}
            }
        }
        if computer.reach == Reach::Older {
            versions.why = Some(crate::tr!(hub::name_is_updated_there, name = computer.entry.name));
        }
        versions.update = self.waits_of(&computer.key).update;
        Some(versions)
    }

    /// The update of a computer, or of a speaker it gives its version to, asked for «Обновить всё». `wanted` — the
    /// version the home saw: one that read its feed before that release reads it again.
    pub async fn update_computer(&self, id: &str, speaker: Option<&str>, wanted: &str, by: Option<&str>) -> Asked {
        let computer = match self.computer(id) {
            Ok(computer) => computer,
            Err(error) => return Asked::Refused(error.message),
        };
        let remote = match computer.road() {
            Ok(Some(remote)) => remote.clone(),
            Ok(None) => return Asked::Away,
            Err(error) => return Asked::Refused(error.message),
        };
        let turn = self.led.turn(&computer.key);
        let _turn = turn.lock().await;
        let what = if speaker.is_some() { "all" } else { "self" };
        let body = json!({ "what": what, "speaker": speaker, "version": wanted });
        let told = self.ask_computer(&remote, reqwest::Method::POST, "/update", Some(&body), ASK_UPDATE).await;
        let Some((status, told)) = told else { return Asked::Away };
        if !status.is_success() {
            return Asked::Refused(refusal(status, &told).message);
        }
        if told["taken"] == false {
            return Asked::Latest;
        }
        if speaker.is_none() {
            // Its own page says so too, and what it takes in is told as the hub's doing.
            let update = given(waiting_update(by), &told);
            let _ = self.change_waits(&computer.key, |waits| waits.update = Some(update));
        }
        Asked::Taken
    }

    /// The update of a computer that sleeps, left for its return.
    pub fn leave_update(&self, id: &str, by: Option<&str>) {
        let Ok(computer) = self.computer(id) else { return };
        let _ = self.change_waits(&computer.key, |waits| waits.update = Some(waiting_update(by)));
    }

    /// An update left for a computer called off; one it took goes on there.
    pub fn call_off_left(&self, id: &str) -> Result<(), ApiError> {
        let computer = self.computer(id)?;
        self.change_waits(&computer.key, |waits| {
            if waits.update.as_ref().is_some_and(|update| update.given.is_none()) {
                waits.update = None;
            }
        })
    }

    /// «Обновлять колонку автоматически», kept by the computer that gives this speaker its version.
    pub async fn set_speaker_auto(&self, id: &str, speaker: &str, on: bool) -> Result<(), ApiError> {
        let computer = self.computer(id)?;
        let away = || ApiError::unavailable(crate::tr!(hub::name_is_not, name = computer.entry.name));
        let remote = computer.road()?.ok_or_else(away)?;
        let body = json!({ "speaker": speaker, "auto": on });
        let told = self.ask_computer(remote, reqwest::Method::PUT, "/speaker", Some(&body), ASK).await;
        let (status, told) = told.ok_or_else(away)?;
        if status.is_success() {
            Ok(())
        } else {
            Err(refusal(status, &told))
        }
    }

    /// An update the computer took and could not put in: told once, with its own words, and over.
    fn settle_update(&self, computer: &Computer, told: &Value) {
        let Some(update) = self.waits_of(&computer.key).update.filter(|update| update.given.is_some()) else { return };
        let own = &told["update"];
        let Some(why) = own["error"].as_str().filter(|_| own["installing"] != true) else { return };
        let from = told["version"].as_str().unwrap_or_default();
        self.note_update(&computer.entry.id, from, update.to.as_deref().unwrap_or_default(), "hub", Some(why));
        let _ = self.change_waits(&computer.key, |waits| waits.update = None);
    }
}

/// An update of the computer itself, asked now.
fn waiting_update(by: Option<&str>) -> WaitingUpdate {
    WaitingUpdate { at: now_iso(), by: by.map(str::to_string), ..WaitingUpdate::default() }
}

/// An update as the computer took it.
fn given(update: WaitingUpdate, told: &Value) -> WaitingUpdate {
    WaitingUpdate { given: Some(now_iso()), to: told["version"].as_str().map(str::to_string), ..update }
}

/// How a choice is given: at once, with the person's own answers, or after it waited.
#[derive(Debug, Clone, Copy)]
struct Given {
    waited: bool,
    install: bool,
    anyway: bool,
}

/// What came of a choice, for the event.
struct Came {
    waited: bool,
    outcome: Option<&'static str>,
    why: Option<String>,
    by: Option<Actor>,
}

/// What was kept of a computer the home knows no more.
pub(super) fn forget(settings: &SettingsService, computer: &str) {
    let mut waiting = settings.get(&COMPUTERS_WAITING, None).unwrap_or_default();
    if waiting.remove(computer).is_some() {
        if let Err(error) = settings.set(&COMPUTERS_WAITING, &waiting, None) {
            tracing::warn!("helpers: what waited for «{computer}» is kept: {}", error.message);
        }
    }
    let mut known = settings.get(&COMPUTERS_KNOWN, None).unwrap_or_default();
    if known.remove(computer).is_some() {
        if let Err(error) = settings.set(&COMPUTERS_KNOWN, &known, None) {
            tracing::warn!("helpers: the models of «{computer}» are kept: {}", error.message);
        }
    }
}

/// A computer on the line again, one that just joined, or one whose models changed, gets what waits for it and says its
/// models anew.
pub fn watch(events: &EventBus, hub: impl Fn() -> Option<(Parts, HomeVoice)> + Send + Sync + 'static) {
    events.on("helpers.computer", move |event| {
        let id = match &*event {
            GatewayEvent::HelperUp { id, .. } => id.clone(),
            GatewayEvent::HelpersChanged { id: Some(id), change, .. }
                if matches!(change.as_str(), "contract" | "models" | "added" | "updated") =>
            {
                id.clone()
            }
            _ => return,
        };
        let Some((parts, home)) = hub().filter(|_| id != SELF) else { return };
        if !locked(&parts.helpers.led.coming).insert(id.clone()) {
            return;
        }
        tokio::spawn(async move {
            // A burst settles first, and the home's character is named by then (home/character.rs).
            tokio::time::sleep(Duration::from_millis(500)).await;
            locked(&parts.helpers.led.coming).remove(&id);
            parts.helpers.caught_up(&parts, &home, &id).await;
        });
    });
}

#[derive(Debug, Default, Deserialize)]
struct Ask {
    /// Every voice of the open registry too: the list «Ещё голоса».
    #[serde(default)]
    whole: Option<String>,
    /// `update`: only the versions.
    #[serde(default)]
    only: Option<String>,
}

/// `{state, computer, at?, waits, why?}`: the computer's models, voices and versions as it says them now, else as it
/// said them last (`at`), and what waits for it.
async fn view(
    Uses(parts): Uses<Parts>,
    Uses(home): Uses<HomeVoice>,
    caller: Caller,
    Path(id): Path<String>,
    Query(ask): Query<Ask>,
) -> ApiResult<Value> {
    caller.permitted(STATION_VIEW)?;
    let helpers = &parts.helpers;
    let computer = helpers.computer(&id)?;
    let mut answer = json!({ "state": computer.reach, "computer": null });
    if let (Reach::Up, Some(remote)) = (computer.reach, &computer.remote) {
        let path = match (ask.only.as_deref(), ask.whole.is_some()) {
            (Some("update"), _) => "?only=update",
            (_, true) => "",
            _ => "?brief=1",
        };
        match helpers.ask_computer(remote, reqwest::Method::GET, path, None, ASK).await {
            Some((status, told)) if status.is_success() => {
                helpers.settle_update(&computer, &told);
                // Another model works there now, one that was on its way too: the pages behind this list name it at once.
                if ask.only.is_none() && ask.whole.is_none() && helpers.keep_known(&computer.key, &told) {
                    helpers.look_now(remote).await;
                }
                answer["computer"] = told;
            }
            Some((status, told)) => {
                answer["state"] = json!(Reach::Refused);
                answer["why"] = json!(refusal(status, &told).message);
            }
            None => answer["state"] = json!(Reach::Away),
        }
    }
    // What an older one said when it was newer is not how it works now.
    if answer["computer"].is_null() && computer.reach != Reach::Older {
        if let Some(known) = helpers.known_of(&computer.key) {
            answer["at"] = json!(known.at);
            answer["computer"] = known.computer;
        }
    }
    let waits = helpers.waits_of(&computer.key);
    // On the line, and still something waits that it has not refused: given now rather than at its next return.
    let waiting = [&waits.hearing, &waits.voice].into_iter().flatten().any(|choice| choice.why.is_none())
        || waits.update.as_ref().is_some_and(|update| update.given.is_none());
    if waiting && computer.reach == Reach::Up && locked(&helpers.led.coming).insert(id.clone()) {
        let parts = parts.clone();
        tokio::spawn(async move {
            locked(&parts.helpers.led.coming).remove(&id);
            parts.helpers.caught_up(&parts, &home, &id).await;
        });
    }
    answer["waits"] = json!(waits);
    Ok(ok(answer))
}

/// A model or a voice for a computer: the card by its id, one voice of a card with several; `take` — the work goes to
/// this computer too; `install`, `anyway` — a voice's download and its tight memory agreed to.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Choice {
    #[serde(alias = "modelId")]
    pub model: String,
    #[serde(default, alias = "voiceId")]
    pub voice: Option<String>,
    #[serde(default)]
    pub take: bool,
    #[serde(default)]
    pub install: bool,
    #[serde(default)]
    pub anyway: bool,
}

async fn hearing(
    Uses(parts): Uses<Parts>,
    Uses(home): Uses<HomeVoice>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<Choice>,
) -> ApiResult<Value> {
    choose(&parts, &home, &caller, &id, Part::Hearing, asked).await
}

async fn voice(
    Uses(parts): Uses<Parts>,
    Uses(home): Uses<HomeVoice>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<Choice>,
) -> ApiResult<Value> {
    choose(&parts, &home, &caller, &id, Part::Voice, asked).await
}

/// 200 `{taken}` — the computer took it (a voice on its way: `pending`), or keeps a later one of its own (`why`); 202
/// `{waits}` — it is away, and the choice waits for it. A refusal is the computer's own, and nothing is kept.
pub(super) async fn choose(
    parts: &Parts,
    home: &HomeVoice,
    caller: &Caller,
    id: &str,
    part: Part,
    asked: Choice,
) -> ApiResult<Value> {
    caller.permitted(MODELS_MANAGE)?;
    if asked.take {
        caller.permitted(CONNECTORS_MANAGE)?;
    }
    let helpers = &parts.helpers;
    let computer = helpers.computer(id)?;
    let road = computer.road()?;
    let known = helpers.known_of(&computer.key);
    let titled = known.as_ref().and_then(|known| title_of(&known.computer, part, &asked.model, asked.voice.as_deref()));
    let actor = caller.actor();
    let choice = WaitingChoice {
        title: titled.clone().unwrap_or_else(|| asked.model.clone()),
        model: asked.model,
        voice: asked.voice,
        at: now_iso(),
        by: actor.as_ref().map(|actor| actor.id.clone()),
        take: asked.take,
        character: helpers.character_now().filter(|_| part == Part::Voice),
        why: None,
    };
    let turn = helpers.led.turn(&computer.key);
    let _turn = turn.lock().await;
    let came = |outcome, waited| Came { waited, outcome, why: None, by: actor.clone() };
    if let Some(remote) = road {
        let given = Given { waited: false, install: asked.install, anyway: asked.anyway };
        if let Some((status, told)) = helpers.give(remote, part, &choice, given).await {
            if !status.is_success() {
                return Err(refusal(status, &told));
            }
            helpers.change_waits(&computer.key, |waits| *part.of(waits) = None)?;
            helpers.note_change(&computer, part, &choice, came(Some("taken"), false));
            if choice.take {
                helpers.put_in_charge(home, part.ability(), &computer.entry.id, actor.clone())?;
            }
            helpers.look_now(remote).await;
            return Ok(ok(told));
        }
    }
    // Away: only a card it said it has is kept for it.
    if titled.is_none() {
        return Err(match known {
            Some(_) => ApiError::not_found(crate::tr!(hub::name_has_no_such_model, name = computer.entry.name)),
            None => ApiError::conflict(crate::tr!(hub::name_not_known_yet, name = computer.entry.name)),
        });
    }
    helpers.change_waits(&computer.key, |waits| *part.of(waits) = Some(choice.clone()))?;
    helpers.note_change(&computer, part, &choice, came(None, true));
    Ok(Api(StatusCode::ACCEPTED, json!({ "waits": helpers.waits_of(&computer.key) })))
}

/// «Послушать» at a voice of the computer before it is chosen: `{text, modelId, voiceId?}`.
async fn speech(
    Uses(parts): Uses<Parts>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<Value>,
) -> Result<Response, ApiError> {
    caller.permitted(&use_of(CapabilityName::Chat))?;
    said_there(&parts.helpers, &id, &asked).await
}

/// A phrase said by the computer, or the sample of a voice made there. The sound goes on as it comes, never kept whole
/// here: this may be a speaker.
pub(super) async fn said_there(helpers: &Helpers, id: &str, asked: &Value) -> Result<Response, ApiError> {
    let computer = helpers.computer(id)?;
    let away = || ApiError::unavailable(crate::tr!(hub::name_is_not, name = computer.entry.name));
    let remote = computer.road()?.ok_or_else(away)?;
    let answer = helpers.call_computer(remote, reqwest::Method::POST, "/speech", Some(asked), SAY).await;
    let answer = answer.ok_or_else(away)?;
    if !answer.status().is_success() {
        let (status, why) = told(answer).await.ok_or_else(away)?;
        return Err(refusal(status, &why));
    }
    let sound = axum::body::Body::from_stream(answer.bytes_stream());
    Ok(([(header::CONTENT_TYPE, "audio/wav"), (header::CACHE_CONTROL, "no-store")], sound).into_response())
}

#[derive(Debug, Default, Deserialize)]
struct Update {
    /// `self` (the default): the computer alone; `all`: the computer, then this speaker it gives its version to.
    #[serde(default)]
    what: Option<String>,
}

/// 200 `{taken, version?, why?}` — the computer took the update, or has nothing newer; 202 `{waits}` — it is away, and
/// the update waits for it a day. A refusal is the computer's own: what to do there.
async fn update(
    Uses(parts): Uses<Parts>,
    caller: Caller,
    Path(id): Path<String>,
    Body(asked): Body<Update>,
) -> ApiResult<Value> {
    caller.permitted(SYSTEM_UPDATE)?;
    let helpers = &parts.helpers;
    let computer = helpers.computer(&id)?;
    let road = computer.road()?;
    let update = WaitingUpdate {
        all: asked.what.as_deref() == Some("all"),
        at: now_iso(),
        by: caller.actor().map(|actor| actor.id),
        ..WaitingUpdate::default()
    };
    let turn = helpers.led.turn(&computer.key);
    let _turn = turn.lock().await;
    if let Some(remote) = road {
        if let Some((status, told)) = helpers.ask_update(&parts, remote, update.all).await {
            if !status.is_success() {
                return Err(refusal(status, &told));
            }
            let taken = told["taken"] != false;
            helpers.change_waits(&computer.key, |waits| waits.update = taken.then(|| given(update, &told)))?;
            return Ok(ok(told));
        }
    }
    if helpers.known_of(&computer.key).is_none() {
        return Err(ApiError::conflict(crate::tr!(hub::name_not_known_yet, name = computer.entry.name)));
    }
    helpers.change_waits(&computer.key, |waits| waits.update = Some(update))?;
    Ok(Api(StatusCode::ACCEPTED, json!({ "waits": helpers.waits_of(&computer.key) })))
}

async fn call_off_hearing(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    call_off(&parts, &caller, &id, Part::Hearing).await
}

async fn call_off_voice(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    call_off(&parts, &caller, &id, Part::Voice).await
}

/// A choice that waits for the computer called off; with none here, a voice on its way at the computer itself.
async fn call_off(parts: &Parts, caller: &Caller, id: &str, part: Part) -> ApiResult<Value> {
    caller.permitted(MODELS_MANAGE)?;
    let helpers = &parts.helpers;
    let computer = helpers.computer(id)?;
    let turn = helpers.led.turn(&computer.key);
    let _turn = turn.lock().await;
    if let Some(choice) = part.of(&mut helpers.waits_of(&computer.key)).take() {
        helpers.change_waits(&computer.key, |waits| *part.of(waits) = None)?;
        let came = Came { waited: true, outcome: Some("called_off"), why: None, by: caller.actor() };
        helpers.note_change(&computer, part, &choice, came);
    } else if let (Some(remote), Part::Voice) = (computer.road()?, part) {
        if let Some((status, told)) = helpers.ask_computer(remote, reqwest::Method::DELETE, "/voice", None, ASK).await {
            if !status.is_success() {
                return Err(refusal(status, &told));
            }
        }
    }
    Ok(ok(json!({ "waits": helpers.waits_of(&computer.key) })))
}

/// An update that waits for the computer called off. One it took already goes on there.
async fn call_off_update(Uses(parts): Uses<Parts>, caller: Caller, Path(id): Path<String>) -> ApiResult<Value> {
    caller.permitted(SYSTEM_UPDATE)?;
    let helpers = &parts.helpers;
    let computer = helpers.computer(&id)?;
    let turn = helpers.led.turn(&computer.key);
    let _turn = turn.lock().await;
    helpers.call_off_left(&id)?;
    Ok(ok(json!({ "waits": helpers.waits_of(&computer.key) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_is_called_by_its_title_and_by_its_own_name_where_a_model_has_several() {
        let told = json!({ "models": {
            "asr": [{ "id": "gigaam-v4", "model": "v4_rnnt", "title": "GigaAM v4 RNNT" }],
            "tts": [
                { "id": "piper-irina", "title": "Ирина", "voices": [{ "id": "piper-irina/medium", "name": "irina" }] },
                { "id": "pokka", "title": "Pokka", "voices": [{ "id": "pokka/a", "name": "Alba" }, { "id": "pokka/b", "name": "Oak" }] },
            ],
        } });
        let voice = |model: &str, voice: Option<&str>| title_of(&told, Part::Voice, model, voice);
        assert_eq!(voice("piper-irina", Some("piper-irina/medium")).as_deref(), Some("Ирина"));
        assert_eq!(voice("pokka", Some("pokka/b")).as_deref(), Some("Pokka, Oak"));
        assert_eq!(voice("pokka", None).as_deref(), Some("Pokka"));
        assert_eq!(voice("gone", None), None);
        assert_eq!(title_of(&told, Part::Hearing, "v4_rnnt", None).as_deref(), Some("GigaAM v4 RNNT"));
    }
}
