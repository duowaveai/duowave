//! What `GET /api/v1/home/updates` says: the version on offer, the devices in their order, each with its state, and how
//! «Обновить всё» goes. Which card the page shows is the page's own.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use super::list::{newest, Device, Kind, Reach, Seen, Stage};
use super::run::restarts;
use crate::settings::definitions::{DeviceUpdate, HomeUpdate, Outcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nothing newer for it.
    Fresh,
    New,
    /// «Обновить всё» goes, and its turn comes.
    Waits,
    Going,
    Done,
    Failed,
    Asleep,
    /// Updated only where it runs (`why`: what to do there).
    Hand,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    /// Its id in `GET /api/v1/home/devices`.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hub: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The version it gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The computer that gives a speaker its version, by its id here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub giver: Option<String>,
    pub state: State,
    /// A computer that sleeps gets it by itself at its return.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub later: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The new version works from the speaker's memory for a while first (`TrialView`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial: Option<Value>,
}

/// «Обновить всё» while it goes: «1 из 2».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunView {
    pub done: usize,
    pub total: usize,
}

/// The speaker's own two: «Обновлять колонку автоматически», and that it can do without its computer now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpeakerView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    pub alone: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeUpdatesView {
    /// The newest version a device of the home gets; none when there is nothing newer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// What is new in it; with nothing newer, in the version the home has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// It mends something important in the version that is here, and goes in by itself (`UPDATE_AUTO_CRITICAL`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub critical: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// Whether anyone here has a feed to check, when it was read last, and why it did not answer.
    pub feed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub devices: Vec<DeviceView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<RunView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker: Option<SpeakerView>,
}

/// What «Обновить всё» says of a device; None where the device itself says more.
fn by_run(device: &Device, update: &DeviceUpdate, on: bool, now: DateTime<Utc>) -> Option<(State, Option<String>)> {
    let reached = device.reached(&update.to);
    match update.outcome {
        Some(Outcome::Done) if on && reached => Some((State::Done, None)),
        // Until a newer version comes, or this one goes in by another way.
        Some(Outcome::Failed) if !reached && device.offer.as_ref().is_none_or(|offer| offer == &update.to) => {
            Some((State::Failed, update.why.clone()))
        }
        Some(Outcome::Latest) if !reached => Some((State::Fresh, None)),
        None if on && restarts(update.asked.as_deref(), now) => Some((State::Going, None)),
        None if on && !(device.away() && device.kind == Kind::Computer) => Some((State::Waits, None)),
        _ => None,
    }
}

fn by_itself(device: &Device, now: DateTime<Utc>) -> (State, Option<String>) {
    let given = device.left.as_ref().and_then(|left| left.given.as_deref());
    match &device.reach {
        _ if device.away() && restarts(given, now) => (State::Going, None),
        Reach::Hand(why) if device.offer.is_some() => (State::Hand, Some(why.clone())),
        _ if device.failure().is_some() => (State::Failed, device.failure()),
        Reach::Asleep if device.kind == Kind::Computer => (State::Asleep, None),
        Reach::Unknown if !device.hub => (State::Unknown, None),
        _ if device.offer.is_some() => (State::New, None),
        _ => (State::Fresh, None),
    }
}

fn row(device: &Device, run: Option<&HomeUpdate>, now: DateTime<Utc>) -> DeviceView {
    let on = run.is_some_and(|run| run.ended.is_none());
    let update = run.and_then(|run| run.devices.iter().find(|update| update.id == device.id));
    let (state, why) = match device.going {
        Some(_) => (State::Going, None),
        None => update.and_then(|update| by_run(device, update, on, now)).unwrap_or_else(|| by_itself(device, now)),
    };
    let wanted = update.map(|update| update.to.clone()).filter(|to| !device.reached(to));
    let shown = !matches!(state, State::Fresh | State::Done);
    let stage = device.going.map(|going| going.stage).or(device.away().then_some(Stage::Restart));
    DeviceView {
        id: device.id.clone(),
        kind: device.kind,
        name: device.name.clone(),
        os: device.os.clone(),
        hub: device.hub,
        version: device.version.clone(),
        to: wanted.or_else(|| device.offer.clone()).filter(|_| shown),
        giver: device.giver.clone(),
        state,
        later: device.left.as_ref().is_some_and(|left| left.given.is_none()),
        stage: stage.filter(|_| state == State::Going),
        percent: device.going.and_then(|going| going.percent),
        why,
        trial: device.trial.clone(),
    }
}

pub fn of(run: Option<&HomeUpdate>, seen: &Seen, now: DateTime<Utc>) -> HomeUpdatesView {
    let devices: Vec<DeviceView> = seen.devices.iter().map(|device| row(device, run, now)).collect();
    let on = run.filter(|run| run.ended.is_none());
    let releases = || seen.releases.iter();
    let version = on
        .map(|run| run.version.clone())
        .or_else(|| devices.iter().filter_map(|device| device.to.clone()).reduce(newest));
    let offer = releases()
        .flat_map(|release| release.available.iter().chain(&release.latest))
        .find(|offer| version.as_ref().is_none_or(|version| &offer.version == version));
    let critical = || releases().filter(|release| release.available.as_ref().is_some_and(|offer| offer.critical));
    let speaker = seen.devices.iter().find(|device| device.auto.is_some() || device.alone.is_some());
    let over = |update: &&DeviceUpdate| matches!(update.outcome, Some(Outcome::Done | Outcome::Latest));
    HomeUpdatesView {
        notes: offer.and_then(|offer| offer.notes.clone()),
        date: offer.and_then(|offer| offer.date.clone()),
        critical: critical().next().is_some(),
        auto: critical().any(|release| release.auto_critical),
        version,
        feed: releases().any(|release| release.feed),
        checked_at: releases().filter_map(|release| release.checked_at.clone()).max(),
        // One that read it knows what there is.
        error: releases()
            .filter(|release| release.feed)
            .map(|release| release.error.clone().filter(|_| release.failed.is_none()))
            .reduce(|one, other| one.and(other))
            .flatten(),
        run: on.map(|run| RunView {
            done: run.devices.iter().filter(over).count(),
            total: run
                .devices
                .iter()
                .filter(|update| !matches!(update.outcome, Some(Outcome::Left | Outcome::CalledOff)))
                .count(),
        }),
        speaker: speaker.map(|speaker| SpeakerView {
            id: speaker.id.clone(),
            auto: speaker.auto,
            alone: speaker.alone.is_some(),
        }),
        devices,
    }
}
