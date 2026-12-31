//! «Обновления» as one list (docs/plans/hub-and-devices.md, stage 6): the devices of the home that run DuoWave, each
//! with its version, in the order they are updated, and «Обновить всё», which takes them one after another.
//!
//! What a device does then is what its own «Обновить» does: this gateway's `UpdatesService`, a computer's
//! `/home/v1/computer/update`, for a speaker the computer that gives it its version. New here are the order (`list.rs`)
//! and the run (`run.rs`), kept in `HOME_UPDATE`: this gateway starts again during its own update and goes on. A
//! computer that sleeps gets its update at its return as one asked on its own page does (helpers/computer.rs).
//!
//! `GET /api/v1/home/updates` is the list (`view.rs`), `POST …/check` reads the releases anew everywhere, `POST
//! …/install` is «Обновить всё» (`{alone}`: the speaker from the feed, without its computer), `DELETE …/install` calls
//! off what has not begun, `PUT …/auto` is «Обновлять колонку автоматически». `home.updates.changed` follows the run.
//!
//! The hub answers for the home. A computer that helps one tells of itself alone here: its panel is the hub's.

mod list;
mod run;
#[cfg(test)]
mod tests;
mod view;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::routing::{get, post, put};
use axum::Router;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Notify;

use self::list::{Device, Found, Release, Road, Seen};
use self::run::Step;
pub use self::view::HomeUpdatesView;
use super::UpdatesService;
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::permissions::{STATION_VIEW, SYSTEM_UPDATE};
use crate::course::{kinds, person, Event, How, DUOWAVE, NONE};
use crate::helpers::computer::Asked;
use crate::home::devices::{of_app, DeviceKind, HomeDevice};
use crate::home::Parts;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::settings::definitions::{DeviceUpdate, HomeUpdate, Outcome, HOME_UPDATE};

/// How often the devices are looked at while something goes, and while only what sleeps is waited for: its return is
/// heard of at once.
const LOOK: Duration = Duration::from_secs(3);
const LOOK_SLEEPING: Duration = Duration::from_secs(300);
/// What was seen this long ago serves whoever asks meanwhile.
const FRESH: Duration = Duration::from_millis(1500);

/// The last look: when, in whose language, and what was seen.
type LastLook = (Instant, Option<String>, Arc<Seen>);

/// What the home's updates keep in this gateway (`UpdatesService::home`).
#[derive(Default)]
pub struct Shared {
    /// The devices are asked by one look at a time.
    seen: tokio::sync::Mutex<Option<LastLook>>,
    /// The run is read and written as one.
    writing: Mutex<()>,
    /// «Обновить всё» was pressed, or a computer is back: the driver looks now.
    wake: Notify,
}

/// A run that still goes.
fn on(run: &HomeUpdate) -> bool {
    run.ended.is_none()
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// What another look saw a moment ago is as good.
    Any,
    Now,
    /// «Проверить сейчас»: with the releases read anew everywhere.
    Check,
}

impl Shared {
    async fn look(&self, parts: &Parts, updates: &UpdatesService, how: Look) -> Arc<Seen> {
        let language = crate::locale::text::language_now();
        let mut seen = self.seen.lock().await;
        if let Some((at, told_in, devices)) = seen.as_ref().filter(|_| how == Look::Any) {
            if at.elapsed() < FRESH && *told_in == language {
                return devices.clone();
            }
        }
        let devices = Arc::new(list::gather(find(parts, updates, how == Look::Check).await));
        *seen = Some((Instant::now(), language, devices.clone()));
        devices
    }

    /// Changes the run: one read and one write, only when something changes.
    fn change(&self, parts: &Parts, change: impl FnOnce(&mut Option<HomeUpdate>)) -> Result<(), ApiError> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let before = parts.settings.peek(&HOME_UPDATE)?;
        let mut run = before.clone();
        change(&mut run);
        let Some(run) = run.filter(|run| before.as_ref() != Some(run)) else { return Ok(()) };
        parts.settings.set(&HOME_UPDATE, &run, None)?;
        parts.events.emit(GatewayEvent::HomeUpdatesChanged { going: on(&run) });
        Ok(())
    }

    /// One device's part of the run that goes.
    fn change_device(&self, parts: &Parts, id: &str, change: impl FnOnce(&mut DeviceUpdate)) {
        let changed = self.change(parts, |run| {
            let devices = run.as_mut().filter(|run| on(run)).map(|run| &mut run.devices);
            if let Some(update) = devices.and_then(|devices| devices.iter_mut().find(|update| update.id == id)) {
                change(update);
            }
        });
        if let Err(error) = changed {
            tracing::warn!("updates: how the update of «{id}» went is not kept: {}", error.message);
        }
    }
}

/// This gateway and the home's computers asked what they run and what they get. `check`: their feeds are read anew.
async fn find(parts: &Parts, updates: &UpdatesService, check: bool) -> Found {
    let mut me = None;
    let mut speakers = Vec::new();
    let mut asked = Vec::new();
    for device in of_app(parts).devices {
        match device.kind {
            _ if device.itself => me = Some(device),
            DeviceKind::Station => speakers.push(device),
            DeviceKind::Computer | DeviceKind::Server if !device.relay && device.enabled != Some(false) => {
                asked.push(versions(parts, device, check));
            }
            _ => {}
        }
    }
    let own = async {
        if check {
            let _ = updates.check().await;
        }
    };
    let (computers, ()) = tokio::join!(futures::future::join_all(asked), own);
    Found {
        me: me.expect("a gateway is in its own list"),
        release: Release::of(&json!(updates.status())),
        computers: computers.into_iter().flatten().collect(),
        speakers,
    }
}

async fn versions(
    parts: &Parts,
    device: HomeDevice,
    check: bool,
) -> Option<(HomeDevice, String, crate::helpers::computer::Versions)> {
    let entry = device.id.strip_prefix("turbo:")?.to_string();
    let versions = parts.helpers.versions_of(&entry, check).await?;
    Some((device, entry, versions))
}

/// One look, and what it calls for. How long to wait for the next one; None: nothing goes.
pub async fn step(parts: &Parts, updates: &Arc<UpdatesService>) -> Option<Duration> {
    let before = parts.settings.get(&HOME_UPDATE, None).filter(on)?;
    let shared = &updates.home;
    let seen = shared.look(parts, updates, Look::Now).await;
    let mut now = before.clone();
    let mut step = Step::Ended;
    // Kept before anything is asked: this gateway's own update ends it.
    let kept = shared.change(parts, |run| {
        if let Some(run) = run.as_mut().filter(|run| on(run)) {
            step = run::next(run, &seen.devices, Utc::now());
            now = run.clone();
        }
    });
    if let Err(error) = kept {
        tracing::warn!("updates: «Обновить всё» waits, it could not be kept: {}", error.message);
        return Some(LOOK_SLEEPING);
    }
    let device = |id: &str| {
        let device = seen.devices.iter().find(|device| device.id == id);
        device.cloned().zip(now.devices.iter().find(|update| update.id == id).cloned())
    };
    match step {
        Step::Look => Some(LOOK),
        Step::Sleep => Some(LOOK_SLEEPING),
        Step::Ask(id) => {
            let (device, update) = device(&id)?;
            tracing::info!("updates: «{}» is asked for {}", device.name, update.to);
            match ask(parts, updates, &device, &update, now.by.as_deref()).await {
                Asked::Taken => {}
                Asked::Latest => shared.change_device(parts, &id, |update| update.outcome = Some(Outcome::Latest)),
                // It fell asleep since the look: the next one sees it away.
                Asked::Away => shared.change_device(parts, &id, |update| update.asked = None),
                Asked::Refused(why) => {
                    tracing::warn!("updates: «{}» did not take {}: {why}", device.name, update.to);
                    shared.change_device(parts, &id, |update| update.why = Some(why));
                }
            }
            Some(LOOK)
        }
        Step::Leave(id) => {
            if let (Device { road: Road::Computer(entry), .. }, _) = device(&id)? {
                parts.helpers.leave_update(&entry, now.by.as_deref());
            }
            Some(LOOK)
        }
        Step::Ended => {
            note_ended(parts, &now);
            None
        }
    }
}

/// «Обновить» of one device, as its own button asks it.
async fn ask(
    parts: &Parts,
    updates: &Arc<UpdatesService>,
    device: &Device,
    update: &DeviceUpdate,
    by: Option<&str>,
) -> Asked {
    let own = match &device.road {
        _ if update.alone => updates.install_alone(),
        Road::Own => updates.install_pressed(),
        Road::Computer(entry) => return parts.helpers.update_computer(entry, None, &update.to, by).await,
        Road::Given { computer, speaker } => {
            return parts.helpers.update_computer(computer, Some(speaker), &update.to, by).await;
        }
    };
    own.map_or_else(|error| Asked::Refused(error.message), |_| Asked::Taken)
}

fn note_ended(parts: &Parts, run: &HomeUpdate) {
    let any = |outcome: Outcome| run.devices.iter().any(|update| update.outcome == Some(outcome));
    let outcome = match (any(Outcome::Failed), any(Outcome::CalledOff)) {
        (true, _) => "failed",
        (_, true) => "called_off",
        _ => "done",
    };
    tracing::info!("updates: «Обновить всё» to {} is over: {outcome}", run.version);
    parts.settings.course().write(Event::new(NONE, kinds::HOME_UPDATE, DUOWAVE, How::Seen).data(json!({
        "version": run.version, "outcome": outcome, "devices": run.devices,
    })));
}

/// «Обновить всё» goes on by itself, after a start of this gateway too. The gateway gone, so is this.
pub fn watch(
    events: &EventBus,
    home: impl Fn() -> Option<(Parts, Arc<UpdatesService>)> + Clone + Send + Sync + 'static,
) {
    let back = home.clone();
    events.on("home.updates", move |event| {
        if matches!(&*event, GatewayEvent::HelperUp { .. } | GatewayEvent::HelpersChanged { .. }) {
            if let Some((_, updates)) = back() {
                updates.home.wake.notify_one();
            }
        }
    });
    tokio::spawn(async move {
        loop {
            let Some((parts, updates)) = home() else { return };
            let wait = step(&parts, &updates).await;
            let shared = updates.home.clone();
            drop((parts, updates));
            match wait {
                Some(wait) => drop(tokio::time::timeout(wait, shared.wake.notified()).await),
                None => shared.wake.notified().await,
            }
        }
    });
}

crate::route_needs!(Parts, Arc<UpdatesService>);

pub fn router<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/home/updates", get(view))
        .route("/api/v1/home/updates/check", post(check))
        .route("/api/v1/home/updates/install", post(install).delete(call_off))
        .route("/api/v1/home/updates/auto", put(auto))
}

async fn told(parts: &Parts, updates: &UpdatesService, how: Look) -> ApiResult<HomeUpdatesView> {
    let seen = updates.home.look(parts, updates, how).await;
    let run = parts.settings.get(&HOME_UPDATE, None);
    Ok(ok(view::of(run.as_ref(), &seen, Utc::now())))
}

async fn view(
    Uses(parts): Uses<Parts>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    caller: Caller,
) -> ApiResult<HomeUpdatesView> {
    caller.permitted(STATION_VIEW)?;
    told(&parts, &updates, Look::Any).await
}

async fn check(
    Uses(parts): Uses<Parts>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    caller: Caller,
) -> ApiResult<HomeUpdatesView> {
    caller.permitted(SYSTEM_UPDATE)?;
    told(&parts, &updates, Look::Check).await
}

#[derive(Debug, Default, Deserialize)]
struct Install {
    /// «Обновить колонку без Мака»: a speaker takes the version from the feed itself.
    #[serde(default)]
    alone: bool,
}

/// 409: nothing here can be updated from the hub.
async fn install(
    Uses(parts): Uses<Parts>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    caller: Caller,
    Body(asked): Body<Install>,
) -> ApiResult<HomeUpdatesView> {
    let by = caller.permitted(SYSTEM_UPDATE)?.id.clone();
    let seen = updates.home.look(&parts, &updates, Look::Now).await;
    let mut pressed = None;
    updates.home.change(&parts, |run| {
        pressed = run::press(run.as_ref(), &seen.devices, asked.alone, Some(by.clone()), Utc::now());
        if pressed.is_some() {
            run.clone_from(&pressed);
        }
    })?;
    let run = pressed.ok_or_else(|| ApiError::conflict(crate::tr!(placement::there_is_no_new)))?;
    parts.settings.course().write(Event::new(NONE, kinds::HOME_UPDATE, person(&by), How::Said).data(json!({
        "version": run.version, "outcome": "started", "alone": asked.alone, "devices": run.devices,
    })));
    updates.home.wake.notify_one();
    Ok(ok(view::of(Some(&run), &seen, Utc::now())))
}

async fn call_off(
    Uses(parts): Uses<Parts>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    caller: Caller,
) -> ApiResult<HomeUpdatesView> {
    caller.permitted(SYSTEM_UPDATE)?;
    let mut left = Vec::new();
    updates.home.change(&parts, |run| {
        if let Some(run) = run.as_mut().filter(|run| on(run)) {
            left = run::call_off(run);
        }
    })?;
    for entry in left.iter().filter_map(|id| id.strip_prefix("turbo:")) {
        parts.helpers.call_off_left(entry)?;
    }
    updates.home.wake.notify_one();
    told(&parts, &updates, Look::Any).await
}

#[derive(Debug, Deserialize)]
struct Auto {
    on: bool,
}

/// The computer that gives the speaker its version keeps this switch.
async fn auto(
    Uses(parts): Uses<Parts>,
    Uses(updates): Uses<Arc<UpdatesService>>,
    caller: Caller,
    Body(asked): Body<Auto>,
) -> ApiResult<HomeUpdatesView> {
    caller.permitted(SYSTEM_UPDATE)?;
    let seen = updates.home.look(&parts, &updates, Look::Any).await;
    let road = seen.devices.iter().find_map(|device| match &device.road {
        Road::Given { computer, speaker } => Some((computer.clone(), speaker.clone())),
        _ => None,
    });
    let (computer, speaker) =
        road.ok_or_else(|| ApiError::conflict(crate::tr!(placement::speaker_updates_by_itself)))?;
    parts.helpers.set_speaker_auto(&computer, &speaker, asked.on).await?;
    told(&parts, &updates, Look::Now).await
}
