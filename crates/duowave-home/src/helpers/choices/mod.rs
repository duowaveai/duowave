//! One list of who recognizes the speech and who speaks for the home, with everything each of them has, and one press
//! that chooses (docs/plans/phone-live-voice.md, section 2). The phones' settings are made of it, and so is the panel's
//! search. It keeps nothing of its own: it reads and sets what the panel's windows do.
//!
//! - `GET /api/v1/speech/choices?part=hearing|voice`: who can (`groups`), their models or voices (`items`), who does it
//!   now, and the live talk;
//! - `PUT` of the same: the model or the voice and the work with it, for all devices; `part: "live"` is the live talk;
//! - `POST …/listen`: a voice says a phrase before it is chosen;
//! - `PUT|DELETE …/key/{group}`: a service's key, asked first, and taken away.
//!
//! What stands between a press and its choice (a download, a key, short memory) is refused with `errors.needs`, and the
//! same press goes again with the answer. A change made anywhere is `speech.changed` on the live channel (watch.rs).

mod clouds;
mod computers;
mod items;
#[cfg(test)]
mod tests;
mod watch;

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use self::items::{Item, State};
pub use self::watch::watch;
use super::computer::{self, Part};
use super::home_voice::HomeVoice;
use super::now::{By, NowRow};
use super::{Parts, BY_CLOUD, BY_YANDEX, SELF};
use crate::core::events::{Actor, GatewayEvent};
use crate::core::identity::can;
use crate::core::identity::permissions::{use_of, CONNECTORS_MANAGE, MODELS_MANAGE, STATION_VIEW};
use crate::placement::service::Role;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::skills::capabilities::CapabilityName;
use crate::speech::cloud_speech::Part as CloudPart;
use crate::speech::voice_service::{AskedVoice, NotHere};
use crate::talk::routes::{not_here, phrase_of, say, sound};

pub fn router<S: super::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/speech/choices", get(list).put(choose))
        .route("/api/v1/speech/choices/listen", post(listen))
        .route("/api/v1/speech/choices/key/{group}", put(connect).delete(disconnect))
}

/// The hub's own models and voices (crates/duowave-pc, helpers/own_models.rs). A speaker's hub has none.
#[async_trait::async_trait]
pub trait OwnModels: Send + Sync {
    /// As the panel reads them (`GET /api/v1/models`).
    async fn view(&self) -> Result<Value, ApiError>;
    /// Turns one on, as by its own button there. What is not here yet comes down first.
    async fn take(&self, part: Part, taken: Taken, actor: Option<Actor>) -> Result<(), ApiError>;
    /// The first sample of a voice made on this computer, by its id among its voices.
    async fn sample(&self, voice: &str) -> Result<Bytes, ApiError>;
}

/// What is turned on at a computer.
#[derive(Debug, Clone, Default)]
pub struct Taken {
    pub model: String,
    pub voice: Option<String>,
    /// The person agreed to its download.
    pub install: bool,
    /// The person agreed to short memory.
    pub anyway: bool,
}

/// One who can do a part.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Group {
    id: String,
    kind: Kind,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon_url: Option<String>,
    state: GroupState,
    /// What stops it, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
    /// It can both hear and speak.
    both: bool,
    /// It can hold the live talk, with a key or not yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    live: bool,
    /// How the live talk would go with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    talk: Option<Talk>,
    /// Its key can be taken away from here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    forget: bool,
    /// Dollars for an hour of sound, where the service names a price.
    #[serde(skip_serializing_if = "Option::is_none")]
    hour: Option<f64>,
    /// What leaves the home with it. None: nothing does.
    #[serde(skip_serializing_if = "Option::is_none")]
    goes: Option<String>,
    /// What to know before a key is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    /// Where a person gets the key it needs.
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<KeyPage>,
}

impl Group {
    fn closed(&mut self, why: String) {
        self.state = GroupState::Closed;
        self.why = Some(why);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    #[default]
    Computer,
    Cloud,
    Yandex,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum GroupState {
    #[default]
    Ready,
    /// A key is needed first.
    Key,
    /// A computer that is not on the line: what is chosen waits for it.
    Away,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct KeyPage {
    page: &'static str,
    /// How its keys begin, where that tells them from another service's.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    begins: &'static [&'static str],
}

/// The live talk with a service.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Talk {
    #[serde(skip_serializing_if = "Option::is_none")]
    hour: Option<f64>,
    voice: String,
    goes: String,
}

/// One who can do a part, with what it has for it.
#[derive(Debug, Clone, Default)]
struct Doer {
    group: Group,
    items: Vec<Item>,
}

impl Doer {
    /// What works with it when only it was named: what worked there before, else its usual one, else the best at hand.
    fn first(&self) -> Option<&Item> {
        let worth = |item: &&Item| match &item.state {
            _ if item.works => 0,
            _ if item.usual => 1,
            State::Ready if item.advised => 2,
            State::Ready => 3,
            _ if item.advised => 4,
            _ => 5,
        };
        self.items.iter().min_by_key(worth)
    }
}

/// Who does a part now.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Now {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    title: String,
    /// Whose it is; none when the title says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    /// Why not the one that was chosen, or what went wrong with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

/// The live talk: with whom, or with whom it would be while it is off.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Live {
    on: bool,
    group: String,
    title: String,
    state: GroupState,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
    #[serde(flatten)]
    talk: Talk,
}

#[derive(Debug, Clone, Serialize)]
struct Choices {
    part: CloudPart,
    #[serde(skip_serializing_if = "Option::is_none")]
    now: Option<Now>,
    /// Whoever asks may change it.
    may: bool,
    groups: Vec<Group>,
    items: Vec<Item>,
    /// The same one hears and speaks.
    together: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    live: Option<Live>,
}

/// The list is read and changed for the home of these parts.
struct Home<'a> {
    parts: &'a Parts,
    voice: &'a HomeVoice,
}

impl Home<'_> {
    /// Everybody who can do the part, asked at the same time: the computers, the clouds, Yandex.
    async fn doers(&self, part: Part) -> Vec<Doer> {
        let (computers, clouds) = tokio::join!(self.computers(part), self.clouds(part));
        computers.into_iter().chain(clouds).chain(self.yandex(part)).collect()
    }

    /// One of them.
    async fn doer(&self, part: Part, group: &str) -> Option<Doer> {
        if group == BY_YANDEX {
            return self.yandex(part);
        }
        match self.is_cloud(group) {
            true => self.cloud(part, group).await,
            false => self.computer(part, group).await,
        }
    }

    async fn read(&self, caller: &Caller, part: Part) -> Choices {
        let doers = self.doers(part).await;
        let rows = super::now::rows(self.parts);
        let row = |part: Part| rows.iter().find(|row| row.ability == part.ability());
        let does = |part: Part| row(part).and_then(|row| self.does(part, row));
        let now = row(part).and_then(|row| self.now(part, row, &doers));
        let voice = does(Part::Voice);
        let (groups, items): (Vec<Group>, Vec<Vec<Item>>) =
            doers.into_iter().map(|doer| (doer.group, doer.items)).unzip();
        let items = items.concat();
        if items.iter().any(|item| matches!(item.state, State::Loading { .. })) {
            watch::moves(&self.parts.helpers);
        }
        Choices {
            part: part.of_cloud(),
            now,
            may: may(caller),
            groups,
            items,
            together: voice.is_some() && voice == does(Part::Hearing),
            live: self.live(voice.as_deref()),
        }
    }

    /// The hub runs on a computer that takes its own hearing and voice from itself.
    fn on_computer(&self) -> bool {
        self.parts.own_models.is_some() && self.parts.placement.role() != Role::Station
    }

    /// The group of whoever a row of «Где сейчас» names. None: a server that is nobody of the list, or nobody at all.
    fn does(&self, part: Part, row: &NowRow) -> Option<String> {
        match row.by {
            By::Helper => row.helper.clone(),
            By::Cloud => self.chosen_cloud(part),
            By::Yandex => Some(BY_YANDEX.to_string()),
            By::Here | By::None => None,
        }
    }

    fn now(&self, part: Part, row: &NowRow, doers: &[Doer]) -> Option<Now> {
        // Chosen, and nothing of it works: it is still the one, with what stops it.
        let chosen = || {
            let who = self.parts.helpers.in_charge(self.voice, part.ability())?;
            if who == BY_CLOUD {
                self.chosen_cloud(part)
            } else {
                Some(who)
            }
        };
        let group = if row.by == By::None { Some(chosen()?) } else { self.does(part, row) };
        let doer = group.as_ref().and_then(|group| doers.iter().find(|doer| doer.group.id == *group));
        let item = doer.and_then(|doer| doer.items.iter().find(|item| item.works));
        let by = doer.map(|doer| doer.group.title.clone()).or_else(|| row.name.clone());
        let told = || group.as_deref().and_then(|group| self.told(part, group));
        let title = item.map(|item| item.title.clone()).or_else(told);
        let refused = || self.cloud_problem(part).filter(|_| row.by == By::Cloud);
        Some(Now {
            id: item.map(|item| item.id.clone()),
            by: by.clone().filter(|by| title.as_ref().is_some_and(|title| title != by)),
            title: title.or(by).unwrap_or_else(|| crate::tr!(services::this_computer)),
            group,
            problem: row.why.clone().or_else(refused),
        })
    }
}

fn may(caller: &Caller) -> bool {
    [MODELS_MANAGE, CONNECTORS_MANAGE].iter().all(|right| can(caller.principal(), right))
}

#[derive(Debug, Deserialize)]
struct Asked {
    part: Part,
}

async fn list(
    Uses(parts): Uses<Parts>,
    Uses(voice): Uses<HomeVoice>,
    caller: Caller,
    Query(asked): Query<Asked>,
) -> ApiResult<Choices> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(Home { parts: &parts, voice: &voice }.read(&caller, asked.part).await))
}

/// What a press asks for. `both`: whoever is chosen does the other part too, with what the home had of it there before.
/// `on`, `group`: the live talk, with whom.
#[derive(Debug, Deserialize)]
struct Press {
    part: CloudPart,
    #[serde(default)]
    id: String,
    #[serde(default)]
    both: bool,
    #[serde(default)]
    install: bool,
    #[serde(default)]
    anyway: bool,
    #[serde(default)]
    on: bool,
    #[serde(default)]
    group: Option<String>,
}

async fn choose(
    Uses(parts): Uses<Parts>,
    Uses(voice): Uses<HomeVoice>,
    caller: Caller,
    Body(press): Body<Press>,
) -> ApiResult<Choices> {
    caller.permitted(MODELS_MANAGE)?;
    let home = Home { parts: &parts, voice: &voice };
    let part = match press.part {
        CloudPart::Hearing => Part::Hearing,
        CloudPart::Voice => Part::Voice,
        CloudPart::Live => {
            home.turn_live(press.on, press.group.as_deref(), caller.actor())?;
            return Ok(ok(home.read(&caller, Part::Voice).await));
        }
    };
    caller.permitted(CONNECTORS_MANAGE)?;
    home.press(&caller, part, &press).await?;
    Ok(ok(home.read(&caller, part).await))
}

impl Home<'_> {
    async fn press(&self, caller: &Caller, part: Part, press: &Press) -> Result<(), ApiError> {
        let group = press.id.split(':').next().unwrap_or_default();
        let taken = |doer: &Doer, item: &Item| self.free(doer, item, press.install);
        let doer = self.doer(part, group).await.ok_or_else(|| not_here(NotHere::Unknown))?;
        let item = doer.items.iter().find(|item| item.id == press.id);
        let mut turns = vec![(part, item.ok_or_else(|| gone(&doer, group))?.clone())];
        taken(&doer, &turns[0].1)?;
        if press.both {
            let other = part.other();
            let unable = || ApiError::conflict(crate::tr!(services::name_does_one, name = doer.group.title));
            let doer = self.doer(other, group).await.ok_or_else(unable)?;
            let item = doer.first().ok_or_else(unable)?;
            taken(&doer, item)?;
            turns.push((other, item.clone()));
        }
        // The voice first: only it can still be refused, for want of memory, and then nothing has changed.
        turns.sort_by_key(|(part, _)| *part == Part::Hearing);
        for (part, item) in turns {
            self.give(caller, part, &item, press).await.map_err(needs_in_brief)?;
        }
        Ok(())
    }

    /// Whether it can be chosen as it stands; what it needs first is said before anything changes.
    fn free(&self, doer: &Doer, item: &Item, install: bool) -> Result<(), ApiError> {
        let group = &doer.group;
        match (group.state, &item.state) {
            (GroupState::Key, _) => Err(needs_key(&group.id, &group.title)),
            (GroupState::Closed, _) => Err(ApiError::conflict(group.why.clone().unwrap_or_default())),
            (_, State::Download { mb }) if !install => Err(ApiError {
                errors: Some(json!({ "needs": { "title": item.title, "mb": mb } })),
                ..ApiError::conflict(crate::tr!(services::title_comes_first, title = item.title))
            }),
            _ => Ok(()),
        }
    }

    /// First the model or the voice, then the work, as a press in the panel's window does it.
    async fn give(&self, caller: &Caller, part: Part, item: &Item, press: &Press) -> Result<(), ApiError> {
        let (helpers, actor) = (&self.parts.helpers, caller.actor());
        let who = match item.group.as_str() {
            BY_YANDEX => BY_YANDEX,
            group if self.is_cloud(group) => {
                self.set_cloud(part, item, actor.clone())?;
                BY_CLOUD
            }
            SELF => {
                let own = self.parts.own_models.as_ref().ok_or_else(|| not_here(NotHere::NoServer))?;
                let taken = Taken {
                    model: item.card.clone(),
                    voice: item.voice.clone(),
                    install: press.install,
                    anyway: press.anyway,
                };
                own.take(part, taken, actor.clone()).await?;
                SELF
            }
            // An older one takes no model from here: it does the work with its own.
            id if item.card.is_empty() => id,
            id => {
                let choice = computer::Choice {
                    model: item.card.clone(),
                    voice: item.voice.clone(),
                    take: true,
                    install: press.install,
                    anyway: press.anyway,
                };
                return computer::choose(self.parts, self.voice, caller, id, part, choice).await.map(|_| ());
            }
        };
        helpers.put_in_charge(self.voice, part.ability(), who, actor)
    }
}

/// The model or the voice is no more where the list had it.
fn gone(doer: &Doer, group: &str) -> ApiError {
    match (doer.group.state, &doer.group.why) {
        (GroupState::Key, _) => needs_key(group, &doer.group.title),
        (GroupState::Closed, Some(why)) => ApiError::conflict(why.clone()),
        _ => ApiError::not_found(crate::tr!(hub::name_has_no_such_model, name = doer.group.title)),
    }
}

/// Its service has no key, or has none any more.
fn needs_key(group: &str, title: &str) -> ApiError {
    ApiError {
        errors: Some(json!({ "needs": { "key": group } })),
        ..ApiError::conflict(crate::tr!(services::no_service_key, service = title))
    }
}

/// A computer says at length what a voice needs. Of it a press takes the name and the size.
fn needs_in_brief(error: ApiError) -> ApiError {
    let Some(needs) = error.errors.as_ref().map(|errors| &errors["needs"]).filter(|needs| needs["kind"].is_string())
    else {
        return error;
    };
    let brief = json!({ "needs": { "title": needs["title"], "mb": needs["downloadMb"] } });
    ApiError { errors: Some(brief), ..error }
}

#[derive(Debug, Deserialize)]
struct Heard {
    id: String,
    #[serde(default)]
    text: Option<String>,
}

/// «Послушать»: a voice made at a computer gives its own sample, any other says the phrase asked for, or ours.
async fn listen(
    Uses(parts): Uses<Parts>,
    Uses(voice): Uses<HomeVoice>,
    caller: Caller,
    Body(asked): Body<Heard>,
) -> Result<Response, ApiError> {
    caller.permitted(&use_of(CapabilityName::Chat))?;
    let ours = crate::tr!(services::sample_phrase);
    let text = asked.text.as_deref().map_or(Ok(ours.as_str()), |text| phrase_of(Some(text)))?;
    let home = Home { parts: &parts, voice: &voice };
    let (group, id) = asked.id.split_once(':').ok_or_else(|| not_here(NotHere::Unknown))?;
    // A voice of a catalog is its model's id and its own name.
    let model = if id.starts_with(OWN) { id } else { id.split('/').next().unwrap_or(id) };
    let asked = match group {
        BY_YANDEX => return Err(not_here(NotHere::Alice)),
        group if home.is_cloud(group) => match home.said_by_cloud(group, id).await? {
            clouds::Said::Sample(kind, sound) => {
                return Ok(([(axum::http::header::CONTENT_TYPE, kind)], sound).into_response());
            }
            clouds::Said::By(asked) => asked,
        },
        SELF => {
            if let (Some(voice), Some(own)) = (id.strip_prefix(OWN), &parts.own_models) {
                return Ok(sound(own.sample(voice).await?));
            }
            AskedVoice::Catalog { model_id: model.to_string(), voice_id: Some(id.to_string()) }
        }
        far => {
            let phrase = json!({ "text": text, "modelId": model, "voiceId": id });
            return computer::said_there(&parts.helpers, far, &phrase).await;
        }
    };
    let sampler = voice.voice.sampler(&asked).map_err(not_here)?;
    // The phone going away drops the request, and that stops the synthesis.
    let cancel = tokio_util::sync::CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    Ok(sound(say(&voice.voice, &parts.secrets, &sampler, text, &cancel).await?))
}

/// How the id of a voice made at a computer begins, as its models say it.
const OWN: &str = "own:";

#[derive(Debug, Deserialize)]
struct NewKey {
    part: Part,
    key: String,
}

/// A service's key: the service is asked first, and one it does not take is kept nowhere. Nobody's work changes with it.
async fn connect(
    Uses(parts): Uses<Parts>,
    Uses(voice): Uses<HomeVoice>,
    caller: Caller,
    Path(group): Path<String>,
    Body(new): Body<NewKey>,
) -> ApiResult<Choices> {
    caller.permitted(MODELS_MANAGE)?;
    let home = Home { parts: &parts, voice: &voice };
    home.take_key(&group, &new.key).await?;
    // No setting changed with it: the other screens hear of it from here.
    parts.helpers.events.emit(GatewayEvent::SpeechChanged {});
    Ok(ok(home.read(&caller, new.part).await))
}

#[derive(Debug, Deserialize)]
struct Forget {
    #[serde(default)]
    part: Option<Part>,
    /// Whatever else goes by the same key stops too, and the person agreed.
    #[serde(default)]
    anyway: Option<String>,
}

/// The key leaves the safe. What the service did goes to the home's own hearing and voice, and its live talk ends.
async fn disconnect(
    Uses(parts): Uses<Parts>,
    Uses(voice): Uses<HomeVoice>,
    caller: Caller,
    Path(group): Path<String>,
    Query(asked): Query<Forget>,
) -> ApiResult<Choices> {
    caller.permitted(MODELS_MANAGE)?;
    caller.permitted(CONNECTORS_MANAGE)?;
    let home = Home { parts: &parts, voice: &voice };
    home.forget_key(&group, asked.anyway.is_some(), caller.actor())?;
    parts.helpers.events.emit(GatewayEvent::SpeechChanged {});
    Ok(ok(home.read(&caller, asked.part.unwrap_or(Part::Voice)).await))
}

/// The same key works for something else too: what stops with it, for the question.
fn also(what: String) -> ApiError {
    ApiError { status: StatusCode::CONFLICT, errors: Some(json!({ "needs": { "also": what } })), message: what }
}
