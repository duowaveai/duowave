//! The devices of «Обновления»: which of the home's run DuoWave, the version each has and the one it gets, from whom,
//! and how its update goes. Out of what this gateway says of itself and what the home's computers answer.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::helpers::computer::{Reach as Led, Versions};
use crate::helpers::HOME_COMPUTER;
use crate::home::devices::{DeviceKind, DeviceState, HomeDevice};
use crate::settings::definitions::WaitingUpdate;
use crate::updates::feed::is_newer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A computer or a server.
    Computer,
    Speaker,
}

/// How a device can be updated now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    Up,
    /// It sleeps or is away; a speaker's: the computer that gives it its version does.
    Asleep,
    /// It does not answer at this moment, or was not looked for yet.
    Unknown,
    /// Only where it runs: what to do there.
    Hand(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Download,
    /// Its computer sends it to a speaker.
    Send,
    Install,
    Restart,
}

/// How an update goes on a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Going {
    pub stage: Stage,
    pub percent: Option<u8>,
}

/// Whom «Обновить» of a device is asked of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Road {
    /// This gateway.
    Own,
    /// A computer, by its entry among the helpers.
    Computer(String),
    /// The computer that gives a speaker its version, by its entry, and the speaker's name there.
    Given { computer: String, speaker: String },
}

/// A device as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// Its id in `GET /api/v1/home/devices`.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub os: Option<String>,
    pub hub: bool,
    pub road: Road,
    /// The computer that gives a speaker its version, by its id here, and whether that computer sees the speaker now.
    pub giver: Option<String>,
    pub seen: bool,
    pub version: Option<String>,
    /// The newer version it gets.
    pub offer: Option<String>,
    pub reach: Reach,
    pub going: Option<Going>,
    /// The version that did not go in last, and why.
    pub failed: Option<(String, String)>,
    /// A speaker works from its memory as the new version for a while first (updates/trial.rs): as its status says it.
    pub trial: Option<Value>,
    /// A computer's update that waits here for its return, or that it took (helpers/computer.rs).
    pub left: Option<WaitingUpdate>,
    /// «Обновлять колонку автоматически», where a computer does it.
    pub auto: Option<bool>,
    /// The version a speaker can take from the feed without its computer.
    pub alone: Option<String>,
}

impl Device {
    pub fn new(id: String, kind: Kind, name: String, road: Road) -> Device {
        Device {
            id,
            kind,
            name,
            os: None,
            hub: false,
            road,
            giver: None,
            seen: false,
            version: None,
            offer: None,
            reach: Reach::Up,
            going: None,
            failed: None,
            trial: None,
            left: None,
            auto: None,
            alone: None,
        }
    }

    /// It runs this version or a newer one.
    pub fn reached(&self, version: &str) -> bool {
        self.version.as_deref().is_some_and(|now| !is_newer(version, now))
    }

    /// An update asked from here goes now, or once the computer is back.
    pub fn can(&self) -> bool {
        self.offer.is_some() && !matches!(self.reach, Reach::Hand(_))
    }

    pub fn away(&self) -> bool {
        matches!(self.reach, Reach::Asleep | Reach::Unknown)
    }

    /// Why its last update did not go in.
    pub fn failure(&self) -> Option<String> {
        self.failed.as_ref().filter(|(version, _)| !self.reached(version)).map(|(_, why)| why.clone())
    }

    /// Its version comes from this computer, which says so of it.
    fn take_from(&mut self, giver: &Giver, told: Given) {
        self.giver = Some(giver.id.clone());
        self.road = Road::Given { computer: giver.entry.clone(), speaker: told.key };
        self.auto = told.auto;
        self.reach = giver.reach.clone();
        if !giver.now {
            return;
        }
        self.seen = told.reachable && told.version.is_some();
        // The hub's own speaker is on the line: this is it. Another one is as its computer sees it.
        self.reach = if self.hub || told.reachable { Reach::Up } else { Reach::Unknown };
        match told.plan {
            Some(Plan::Send { version } | Plan::ComputerFirst { version }) => self.offer = Some(version),
            Some(Plan::Blocked { version, why }) => {
                // Its own words are about «this computer», and here that is another device.
                let after = || crate::tr!(hub::speaker_goes_after, name = giver.name);
                (self.offer, self.reach) = (Some(version), Reach::Hand(if giver.by_hand { after() } else { why }));
            }
            Some(Plan::Other) | None => {}
        }
        if told.updating && self.going.is_none() {
            // The whole archive is there: the speaker puts it in.
            let there = told.sent.is_some_and(|sent| sent >= 100);
            let stage = if there { Stage::Install } else { Stage::Send };
            self.going = Some(Going { stage, percent: told.sent.filter(|_| !there) });
        }
        if let (None, Some(why), Some(version)) = (&self.failed, told.error, &self.offer) {
            self.failed = Some((version.clone(), why));
        }
    }
}

/// What a device says of releases for itself: `UpdateStatus` as it reads over the network.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Release {
    pub current: Option<String>,
    pub feed: bool,
    pub checked_at: Option<String>,
    pub available: Option<Offered>,
    pub latest: Option<Offered>,
    pub installing: bool,
    progress: Option<Down>,
    pub failed: Option<String>,
    pub error: Option<String>,
    pub managed_by: Option<String>,
    can_install: bool,
    can_install_alone: bool,
    pub auto_critical: bool,
    hint: Option<String>,
    trial: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Offered {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub critical: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Down {
    stage: String,
    done: u64,
    total: Option<u64>,
}

impl Release {
    pub fn of(status: &Value) -> Release {
        serde_json::from_value(status.clone()).unwrap_or_default()
    }

    /// On its trial a speaker runs the new version already.
    fn going(&self) -> Option<Going> {
        if !self.installing || self.trial.is_some() {
            return None;
        }
        let down = self.progress.clone().unwrap_or_default();
        let stage = match down.stage.as_str() {
            "install" => Stage::Install,
            "restart" => Stage::Restart,
            _ => Stage::Download,
        };
        let total = down.total.filter(|total| *total > 0 && stage == Stage::Download);
        Some(Going { stage, percent: total.map(|total| (down.done.min(total) * 100 / total) as u8) })
    }

    fn offer(&self) -> Option<String> {
        self.available.as_ref().map(|offer| offer.version.clone())
    }

    /// What it says of itself, on the device.
    fn on(&self, device: &mut Device) {
        device.version = self.current.clone();
        device.offer = self.offer();
        device.going = self.going();
        device.failed = self.failed.clone().zip(self.error.clone());
        device.trial = self.trial.clone();
        device.alone = self.offer().filter(|_| self.can_install_alone);
        if let Some(hint) = self.hint.clone().filter(|_| !self.can_install && !self.installing) {
            device.reach = if self.can_install_alone { Reach::Up } else { Reach::Hand(hint) };
        }
    }
}

/// A speaker as the computer that gives it its version knows it (crates/duowave-pc, home_server/computer.rs).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Given {
    key: String,
    device: Option<String>,
    version: Option<String>,
    plan: Option<Plan>,
    updating: bool,
    /// Percent of the archive that went to it.
    sent: Option<u8>,
    error: Option<String>,
    reachable: bool,
    auto: Option<bool>,
}

/// What that computer can do for it now (crates/duowave-pc, placement/watch.rs, `StationUpdate`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "way", rename_all = "camelCase")]
enum Plan {
    Send {
        version: String,
    },
    ComputerFirst {
        version: String,
    },
    Blocked {
        version: String,
        why: String,
    },
    #[serde(other)]
    Other,
}

/// A computer with the speakers it gives its version to, and whether it says so now.
struct Giver {
    id: String,
    name: String,
    entry: String,
    speakers: Vec<Given>,
    reach: Reach,
    now: bool,
    /// It is updated only where it runs.
    by_hand: bool,
}

/// What this gateway and the home's computers say.
pub struct Found {
    pub me: HomeDevice,
    pub release: Release,
    /// Each computer with its entry among the helpers.
    pub computers: Vec<(HomeDevice, String, Versions)>,
    /// The other speakers of the home.
    pub speakers: Vec<HomeDevice>,
}

/// The devices in the order they are updated, and what they say of releases, this gateway first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub devices: Vec<Device>,
    pub releases: Vec<Release>,
}

/// The list out of what was found. A device whose version nobody knows runs no DuoWave: a speaker that only hears for the
/// hub, a server never seen.
pub fn gather(found: Found) -> Seen {
    let Found { me, release, computers, speakers } = found;
    let on_speaker = me.kind == DeviceKind::Station;
    let mut releases = vec![release.clone()];
    let mut givers: Vec<Giver> = Vec::new();
    let mut devices: Vec<Device> = Vec::new();
    for (device, entry, versions) in computers {
        let mut computer = Device::new(device.id, Kind::Computer, device.name, Road::Computer(entry.clone()));
        computer.os = device.os;
        computer.version = versions.program;
        computer.left = versions.update;
        computer.reach = match versions.reach {
            Led::Up => Reach::Unknown,
            Led::Away if device.state == DeviceState::Unknown => Reach::Unknown,
            Led::Away => Reach::Asleep,
            Led::Older | Led::Refused | Led::Off => Reach::Hand(versions.why.unwrap_or_default()),
        };
        let now = versions.told.is_some();
        let told = versions.told.or(versions.known).unwrap_or_default();
        if now {
            let release = Release::of(&told["update"]);
            computer.reach = Reach::Up;
            release.on(&mut computer);
            releases.push(release);
        }
        givers.push(Giver {
            id: computer.id.clone(),
            name: computer.name.clone(),
            entry,
            speakers: serde_json::from_value(told["speakers"].clone()).unwrap_or_default(),
            // By hand it is only what is newer than its own version: that one it gives.
            reach: if now { Reach::Up } else { computer.reach.clone() },
            now,
            by_hand: matches!(computer.reach, Reach::Hand(_)),
        });
        devices.push(computer);
    }
    let named = |speaker: &HomeDevice| {
        let device = speaker.device.as_deref()?;
        givers.iter().find_map(|giver| {
            let told = giver.speakers.iter().find(|told| told.device.as_deref() == Some(device))?;
            Some((giver, told.clone()))
        })
    };
    // A speaker that does not know its own device: the pair's computer updates one, and that is it.
    let paired = || {
        let giver = givers.iter().find(|giver| giver.entry == HOME_COMPUTER)?;
        let told = giver.speakers.first().filter(|_| giver.speakers.len() == 1).cloned();
        Some((giver, told.unwrap_or_default()))
    };
    let kind = if on_speaker { Kind::Speaker } else { Kind::Computer };
    let mut hub = Device::new(me.id.clone(), kind, me.name.clone(), Road::Own);
    hub.os = me.os.clone();
    hub.hub = true;
    release.on(&mut hub);
    if on_speaker && release.managed_by.as_deref() == Some("pc") {
        if let Some((giver, told)) = named(&me).or_else(paired) {
            hub.take_from(giver, told);
        }
    }
    let others: Vec<Device> = speakers
        .into_iter()
        .filter_map(|speaker| {
            let (giver, told) = named(&speaker)?;
            let mut device = Device::new(speaker.id, Kind::Speaker, speaker.name, Road::Own);
            device.version = told.version.clone();
            device.take_from(giver, told);
            Some(device)
        })
        .collect();
    devices.insert(0, hub);
    devices.extend(others);
    devices.retain(|device| device.version.is_some());
    Seen { devices: in_order(settle(devices)), releases }
}

pub fn newest(one: String, other: String) -> String {
    if is_newer(&other, &one) {
        other
    } else {
        one
    }
}

/// Who gets which version, once every device is known. A computer that names none — it sleeps, or its feed was read
/// before the release — gets the newest the home knows of; a speaker, what its computer has or gets.
fn settle(mut devices: Vec<Device>) -> Vec<Device> {
    let known = devices.iter().flat_map(|device| [device.offer.clone(), device.version.clone()]).flatten();
    let Some(newest_known) = known.reduce(newest) else { return devices };
    for computer in devices.iter_mut().filter(|device| device.kind == Kind::Computer) {
        computer.offer.get_or_insert_with(|| newest_known.clone());
    }
    let computers: Vec<Device> = devices.iter().filter(|device| device.kind == Kind::Computer).cloned().collect();
    for speaker in devices.iter_mut().filter(|device| device.kind == Kind::Speaker) {
        let Some(giver) = computers.iter().find(|computer| Some(&computer.id) == speaker.giver.as_ref()) else {
            continue;
        };
        // One updated by hand gives what it has now.
        let gets = giver.offer.clone().filter(|_| giver.can());
        speaker.offer = [speaker.offer.take(), gets, giver.version.clone()].into_iter().flatten().reduce(newest);
    }
    for device in &mut devices {
        device.offer = device.offer.take().filter(|offer| !device.reached(offer));
    }
    devices
}

/// The order they are updated in: a computer that gives a speaker its version, that speaker after it; a speaker that
/// takes it from the feed; the other computers. The hub comes first among its own.
pub fn in_order(devices: Vec<Device>) -> Vec<Device> {
    let at = |id: &str| devices.iter().position(|device| device.id == id).unwrap_or(usize::MAX);
    let gives = |id: &str| devices.iter().any(|device| device.giver.as_deref() == Some(id));
    let place = |device: &Device| match (device.kind, device.giver.as_deref()) {
        (Kind::Computer, _) if gives(&device.id) => (0, at(&device.id), 0),
        (Kind::Speaker, Some(giver)) => (0, at(giver), if device.hub { 1 } else { 2 }),
        (Kind::Speaker, None) => (1, 0, if device.hub { 1 } else { 2 }),
        (Kind::Computer, _) => (2, 0, if device.hub { 1 } else { 2 }),
    };
    let mut ordered = devices.clone();
    ordered.sort_by_key(place);
    ordered
}
