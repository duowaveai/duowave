//! «Обновить всё» as it goes: which device is asked next, and what is over. Pure: the driver (mod.rs) looks at the
//! devices, does what is said here and keeps the run (`HOME_UPDATE`) — this gateway starts again during its own update.

use chrono::{DateTime, TimeDelta, Utc};

use super::list::{newest, Device, Kind, Reach};
use crate::helpers::computer::UPDATE_WAITS;
use crate::settings::definitions::{DeviceUpdate, HomeUpdate, Outcome};
use crate::utils::time::iso;

/// A device that took its update has this long to come back as the new version; after it, one away counts as asleep.
const RESTARTS: TimeDelta = TimeDelta::minutes(10);
/// One that took it and does nothing is asked again after this, `TRIES` times in all.
const SETTLES: TimeDelta = TimeDelta::seconds(90);
const TRIES: u32 = 3;

/// What the driver does after a look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Something goes: look again soon.
    Look,
    /// This device is asked now: it is marked as asked already.
    Ask(String),
    /// This computer sleeps: its update is left for its return.
    Leave(String),
    /// Only what sleeps is waited for.
    Sleep,
    Ended,
}

/// What a device of the run does now.
enum Turn {
    Over(Outcome, Option<String>),
    Goes,
    Asks,
    Leaves,
    Waits,
}

/// Whether this moment was less than `within` ago.
fn since(at: &str, within: TimeDelta, now: DateTime<Utc>) -> bool {
    at.parse::<DateTime<Utc>>().is_ok_and(|at| now.signed_duration_since(at) < within)
}

/// It took an update a moment ago, and is away because it starts again.
pub fn restarts(at: Option<&str>, now: DateTime<Utc>) -> bool {
    at.is_some_and(|at| since(at, RESTARTS, now))
}

fn turn(update: &DeviceUpdate, device: Option<&Device>, before: &[DeviceUpdate], now: DateTime<Utc>) -> Turn {
    // It left the home.
    let Some(device) = device else { return Turn::Over(Outcome::CalledOff, None) };
    if device.reached(&update.to) {
        return Turn::Over(Outcome::Done, None);
    }
    let failure = || update.why.clone().or_else(|| device.failure());
    match update.outcome {
        // It was, and runs the version before again: the new one did not live through its trial.
        Some(Outcome::Done) => return Turn::Over(Outcome::Failed, failure()),
        Some(outcome) => return Turn::Over(outcome, update.why.clone()),
        None => {}
    }
    if device.going.is_some() {
        return Turn::Goes;
    }
    // A computer that slept got what was left for it at its return (helpers/computer.rs).
    let given = device.left.as_ref().and_then(|left| left.given.as_deref());
    let again = if update.tries < TRIES { Turn::Asks } else { Turn::Over(Outcome::Failed, failure()) };
    if let Some(asked) = update.asked.as_deref().or(given) {
        return match (device.away(), failure()) {
            (true, _) if since(asked, RESTARTS, now) => Turn::Goes,
            (true, _) => Turn::Waits,
            (false, Some(why)) => Turn::Over(Outcome::Failed, Some(why)),
            (false, None) if since(asked, SETTLES, now) => Turn::Goes,
            (false, None) => again,
        };
    }
    // Without its computer: its own word whether it can.
    if update.alone {
        return again;
    }
    if let Some(giver) = before.iter().find(|before| Some(&before.id) == device.giver.as_ref()) {
        match giver.outcome {
            None => return Turn::Waits,
            Some(Outcome::Failed | Outcome::CalledOff) => return Turn::Over(Outcome::Left, None),
            // Started as its new version just now, it has not looked for the speaker yet.
            Some(_) if !device.seen && giver.asked.as_deref().is_some_and(|at| since(at, RESTARTS, now)) => {
                return Turn::Goes;
            }
            Some(_) => {}
        }
    }
    match &device.reach {
        Reach::Up => again,
        Reach::Hand(why) => Turn::Over(Outcome::Failed, Some(why.clone())),
        // It is off, or its computer sleeps.
        _ if device.kind == Kind::Speaker => Turn::Waits,
        Reach::Unknown => Turn::Goes,
        Reach::Asleep if device.left.is_some() => Turn::Waits,
        // Left for it already, and called off since on its own page.
        Reach::Asleep if update.left => Turn::Over(Outcome::CalledOff, None),
        Reach::Asleep => Turn::Leaves,
    }
}

/// What is done next, with what is over by now written into the run. One device at a time; one that failed holds up only
/// the speaker it gives its version to, one that sleeps nobody else either.
pub fn next(run: &mut HomeUpdate, devices: &[Device], now: DateTime<Utc>) -> Step {
    let mut waits = false;
    for place in 0..run.devices.len() {
        let (before, rest) = run.devices.split_at_mut(place);
        let update = &mut rest[0];
        let device = devices.iter().find(|device| device.id == update.id);
        match turn(update, device, before, now) {
            Turn::Over(outcome, why) => {
                (update.outcome, update.why) = (Some(outcome), why);
                update.asked.get_or_insert_with(|| iso(now));
            }
            Turn::Goes => {
                // The last sign of it: a slow download may take longer than the start after it does.
                let seen = update.asked.as_deref().is_some_and(|at| since(at, TimeDelta::minutes(1), now));
                if !seen && device.is_some_and(|device| device.going.is_some()) {
                    update.asked = Some(iso(now));
                }
                return Step::Look;
            }
            Turn::Asks => {
                (update.asked, update.tries) = (Some(iso(now)), update.tries + 1);
                return Step::Ask(update.id.clone());
            }
            Turn::Leaves => {
                update.left = true;
                return Step::Leave(update.id.clone());
            }
            Turn::Waits => waits = true,
        }
    }
    if waits && since(&run.at, TimeDelta::seconds(UPDATE_WAITS.as_secs() as i64), now) {
        return Step::Sleep;
    }
    for update in &mut run.devices {
        update.outcome.get_or_insert(Outcome::CalledOff);
    }
    run.ended = Some(iso(now));
    Step::Ended
}

/// «Обновить всё», pressed; `alone` is «Обновить колонку без Мака»: a speaker takes the version from the feed. What goes
/// already goes on, what failed or was called off is tried again. None: there is nothing to update from here.
pub fn press(
    on: Option<&HomeUpdate>,
    devices: &[Device],
    alone: bool,
    by: Option<String>,
    now: DateTime<Utc>,
) -> Option<HomeUpdate> {
    let on = on.filter(|run| run.ended.is_none());
    let mut updates: Vec<DeviceUpdate> = Vec::new();
    for device in devices {
        let goes = on
            .and_then(|run| run.devices.iter().find(|update| update.id == device.id))
            .filter(|update| matches!(update.outcome, None | Some(Outcome::Done)));
        let mut update = match (goes, &device.offer) {
            (Some(update), _) => update.clone(),
            (None, Some(offer)) if if alone { device.alone.is_some() } else { device.can() } => DeviceUpdate {
                id: device.id.clone(),
                from: device.version.clone(),
                to: offer.clone(),
                ..DeviceUpdate::default()
            },
            _ => continue,
        };
        if let Some(version) = device.alone.clone().filter(|_| alone && update.asked.is_none()) {
            (update.to, update.alone) = (version, true);
        }
        updates.push(update);
    }
    let version = updates.iter().map(|update| update.to.clone()).reduce(newest)?;
    Some(HomeUpdate { version, at: iso(now), by, devices: updates, ended: None })
}

/// What has not begun is called off: what a device does already it ends. The computers it was left for.
pub fn call_off(run: &mut HomeUpdate) -> Vec<String> {
    let mut left = Vec::new();
    for update in run.devices.iter_mut().filter(|update| update.outcome.is_none() && update.asked.is_none()) {
        update.outcome = Some(Outcome::CalledOff);
        if update.left {
            left.push(update.id.clone());
        }
    }
    left
}
