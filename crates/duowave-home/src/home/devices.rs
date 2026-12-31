//! The devices of the home as its centre sees them (docs/plans/home-and-devices.md, stage 1): the centre itself, the
//! stations that hear for it (ears), and its Turbo in their order. Gathered from what the gateway already keeps — its
//! own identity and placement, the stations and their presence, the helpers' list — nothing new is stored.
//!
//! `GET /api/v1/home/devices` → `{home: {id, name}, centre, devices: [...]}`; the centre first, then the ears, then the
//! Turbo by their order, the phones among them. Each device: `id`, `kind` (`station`, `computer`, `server`, `cloud`,
//! `phone`), `name`, `roles` (`centre`, `turbo`; none — an ear only, or a phone), `hears` (has a microphone the home
//! listens through), `state` (`online`, `reconnecting`, `asleep` — a computer or a phone that sleeps or is away,
//! `offline`, `off` — switched off, `unknown`), `copy` (keeps a copy of the home and can answer by itself; stage 3),
//! `asking` (the device whose own request this is: a phone finds its record by it), and what is its own: a station's
//! `device` and `model`, a gateway's `gatewayId` (a computer finds itself in the list by it), a Turbo's `order`, and
//! `does`: the works the home takes from it now (`hearing`, `voice`, `model`, `works`), for a phone's «Дом». The scheme of
//! the home (docs/plans/home-scheme.md) draws a device by `form` (a computer: `laptop`, `mini`, `imac`, `pc`) and `os` (a
//! phone: `ios`, `android`), and beyond the wall by `outside` (`relay`, `private`).
//!
//! A phone that dialed in (docs/plans/self-host-phone-spec.md) is a remote control, not a Турбо: kind `phone`, no
//! role, it does not hear the home. Its id is its entry's, `turbo:<entry>`, as every entry of the helpers' list. Once
//! it says it gives the home an ability of its own (a model, a voice: docs/plans/self-host-later.md), it is a Турбо
//! in the order, still of kind `phone`.
//!
//! `home.devices.changed` follows any change of these sources, once per short burst: the panel reads the list again.
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::routing::get;
use axum::Router;
use serde::Serialize;

use super::Parts;
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::stations::presence::PresenceState;
use crate::helpers::contract::Ability;
use crate::helpers::{HelperKind, HelperState, HelperView};
use crate::platform::http::{ok, ApiResult, Caller, Uses};
use crate::stations::service::StationStatus;

/// What kind of thing a device is: its picture and its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Station,
    Computer,
    Server,
    Cloud,
    /// A phone that dialed in: the home's remote control in a pocket.
    Phone,
}

/// A role in the home. Hearing is not a role here: it is `hears`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceRole {
    Centre,
    Turbo,
}

/// How a device is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceState {
    Online,
    Reconnecting,
    /// A computer that is not answering: it sleeps or is away.
    Asleep,
    Offline,
    /// Switched off in the home's list.
    Off,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeDevice {
    pub id: String,
    pub kind: DeviceKind,
    pub name: String,
    pub roles: Vec<DeviceRole>,
    pub hears: bool,
    pub state: DeviceState,
    /// Keeps a copy of the home: answers by itself while the centre is away (stage 3).
    pub copy: bool,
    /// The centre that answers this request.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub itself: bool,
    /// The device whose own request this is (its link's `up`): a phone or a Турбо finds its own record by it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub asking: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
    /// A station's device id and model («plum»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The gateway's own id (src/core/identity/home.rs): a computer finds itself in the list by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gateway_id: Option<String>,
    /// A computer's system — `mac`, `windows`, `linux`: the panel and the phones call it «Мак» or «компьютер» by it
    /// (docs/plans/hub-and-devices.md, «Words»). A phone's — `ios`, `android` — once its app named itself. None: a
    /// speaker, a computer of an older version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// What a computer looks like: `laptop`, `mini`, `imac`, `pc`. None: not known, or an older version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The device is on the line and not at home now: it came by the home's `relay`, or by a `private` network.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside: Option<&'static str>,
    /// A Turbo's place in the order, from 1; and whether the home takes from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// What the home takes from a Turbo now, of the four works people see (docs/plans/hub-and-devices.md, stage 7): the
    /// phone says it under the name, «Турбо, распознаёт речь и озвучивает ответы».
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub does: Vec<Ability>,
    /// A Turbo the regulator «Что может уходить из дома» keeps out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<bool>,
    /// A Turbo that speaks an older contract than this centre (src/core/helpers/contract.rs): «обновите оба».
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub older: bool,
    /// A centre on a station: how its own voice client is (the station's voice to its own gateway) — one device, one
    /// row, «голос не на связи» on it when its voice went back to Yandex.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<DeviceState>,
    /// The home's relay for «Внешний пульт» (docs/plans/self-host-stage3.md, 2.1), listed among the Turbos: the panel
    /// names it «Пересылка» and opens a window of its own for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub relay: bool,
}

impl HomeDevice {
    pub fn new(id: String, kind: DeviceKind, name: String) -> HomeDevice {
        HomeDevice {
            id,
            kind,
            name,
            roles: Vec::new(),
            hears: false,
            state: DeviceState::Unknown,
            copy: false,
            itself: false,
            asking: false,
            since: None,
            last_seen: None,
            device: None,
            model: None,
            gateway_id: None,
            os: None,
            form: None,
            outside: None,
            order: None,
            enabled: None,
            does: Vec::new(),
            kept: None,
            older: false,
            voice: None,
            relay: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HomeInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HomeDevices {
    pub home: HomeInfo,
    /// The centre's id in `devices`.
    pub centre: String,
    pub devices: Vec<HomeDevice>,
}

/// The id of an entry of the helpers' list among the home's devices.
pub fn turbo_id(entry: &str) -> String {
    format!("turbo:{entry}")
}

impl HomeDevices {
    /// The record of the entry `entry` of the helpers' list is the asker's (`asking`).
    pub fn asked_by(&mut self, entry: &str) {
        let id = turbo_id(entry);
        for device in &mut self.devices {
            device.asking = device.id == id;
        }
    }
}

/// The centre as it knows itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Centre {
    /// A station's build: the centre is the station it runs on.
    pub on_station: bool,
    pub gateway_id: Option<String>,
    pub name: String,
    /// The station it runs on (a station's build).
    pub device: Option<String>,
    pub model: Option<String>,
    /// The computer's system (`core::build::own_os`) and its look (`own_form`); none on a station.
    pub os: Option<String>,
    pub form: Option<String>,
}

/// A station from the list of stations.
#[derive(Debug, Clone, PartialEq)]
pub struct StationIn {
    pub device: String,
    pub name: String,
    pub status: StationStatus,
    pub model: Option<String>,
    pub presence: Option<PresenceState>,
    pub since: Option<String>,
    pub last_seen: Option<String>,
    /// Its voice goes to a gateway of its own, not here (a computer's record of a station that runs its own): it is
    /// another centre, not an ear of this one.
    pub elsewhere: bool,
    /// Its own gateway holds a copy of the home (an ear, stage 4).
    pub copy: bool,
    /// Its voice came over loopback: on a station's gateway, the station's own voice client.
    pub local: bool,
}

/// The works of a computer that people see, in the order they are said.
const WORKS: [Ability; 4] = [Ability::Hearing, Ability::Voice, Ability::Model, Ability::Works];

/// What the home takes from this helper now: allowed, not switched off, and ready there as last read.
fn does(helper: &HelperView) -> Vec<Ability> {
    if !helper.enabled || !helper.allowed || helper.relay {
        return Vec::new();
    }
    let ready = |work: &Ability| helper.abilities.iter().any(|ability| ability.id == *work && ability.ready);
    WORKS.into_iter().filter(|work| !helper.without.contains(work) && ready(work)).collect()
}

fn presence_state(presence: Option<PresenceState>) -> DeviceState {
    match presence {
        Some(PresenceState::Voice | PresenceState::Alive) => DeviceState::Online,
        Some(PresenceState::Reconnecting) => DeviceState::Reconnecting,
        Some(PresenceState::Offline) | None => DeviceState::Offline,
    }
}

/// The list, from what the gateway keeps. Pure: the route and the tests feed it.
pub fn gather(
    home: HomeInfo,
    centre: Centre,
    stations: &[StationIn],
    helpers: &[HelperView],
    copies: &HashSet<String>,
) -> HomeDevices {
    let mut centre = centre;
    // A centre on a station that does not know its own device (put there by the one-command install, which names
    // none): its station's voice client is the one that comes over loopback. Without this it was a second row — «Колонка ·
    // слышит · не на связи» beside «Колонка Мини 2 · Центр» (Windows test 21.11), one station read as two.
    let own = centre.on_station.then(|| match &centre.device {
        Some(device) => stations.iter().find(|station| &station.device == device),
        None => stations.iter().find(|station| station.local && station.status == StationStatus::Approved),
    });
    let own = own.flatten();
    if centre.device.is_none() {
        if let Some(own) = own {
            centre.device = Some(own.device.clone());
            centre.model = centre.model.or_else(|| own.model.clone());
        }
    }
    let centre_id = match (&centre.device, centre.on_station) {
        (Some(device), true) => format!("station:{device}"),
        _ => format!("gateway:{}", centre.gateway_id.clone().unwrap_or_default()),
    };
    let mut me = HomeDevice::new(
        centre_id.clone(),
        if centre.on_station { DeviceKind::Station } else { DeviceKind::Computer },
        centre.name.clone(),
    );
    me.roles.push(DeviceRole::Centre);
    // A station hears always; a computer that is the centre hears through its microphone (the panel's button, the
    // «Микрофон» mode).
    me.hears = true;
    me.state = DeviceState::Online;
    me.itself = true;
    me.device = centre.device.clone();
    me.model = centre.model.clone();
    me.gateway_id = centre.gateway_id.clone();
    me.os = centre.os.clone().filter(|_| !centre.on_station);
    me.form = centre.form.clone().filter(|_| !centre.on_station);
    me.voice = own.map(|own| presence_state(own.presence));
    // The computer's own built-in Turbo is the centre itself: one device, two roles.
    if !centre.on_station && helpers.iter().any(|helper| helper.builtin && helper.enabled) {
        me.roles.push(DeviceRole::Turbo);
    }
    let mut devices = vec![me];

    let mut seen: HashSet<String> = HashSet::new();
    for station in stations {
        if station.status != StationStatus::Approved || station.elsewhere {
            continue;
        }
        if centre.on_station && centre.device.as_deref() == Some(station.device.as_str()) {
            continue;
        }
        if !seen.insert(station.device.clone()) {
            continue;
        }
        let mut ear = HomeDevice::new(format!("station:{}", station.device), DeviceKind::Station, station.name.clone());
        ear.hears = true;
        ear.state = presence_state(station.presence);
        ear.since = station.since.clone();
        ear.copy = station.copy;
        ear.last_seen = station.last_seen.clone();
        ear.device = Some(station.device.clone());
        ear.model = station.model.clone();
        devices.push(ear);
    }

    // One device per helper: a Mac-Турбо away from home dials in by an entry of its own (docs/plans/self-host-stage3.md,
    // 2.7) while its entry at home sleeps. The entry on the line stands for it then, the sleeping one is passed by.
    let on_line = |helper: &HelperView| matches!(helper.state, HelperState::Up | HelperState::Itself);
    let named =
        |helper: &HelperView| helper.helper.as_ref().map(|identity| identity.id.clone()).filter(|id| !id.is_empty());
    let stands_by_another = |helper: &HelperView| {
        named(helper).is_some_and(|id| {
            !on_line(helper)
                && helpers.iter().any(|other| {
                    other.id != helper.id && !other.builtin && on_line(other) && named(other).as_deref() == Some(&id)
                })
        })
    };
    let mut order = 0;
    for helper in helpers {
        // The computer's own Turbo is the centre itself; a second entry of the same helper answers once.
        if helper.builtin || helper.state == HelperState::Twin || stands_by_another(helper) {
            continue;
        }
        // A phone is a Турбо only once it gives the home an ability of its own; till then, a remote control.
        let phone = helper.dial.as_ref().is_some_and(|mark| mark.device == "phone");
        let turbo_role = !phone || !helper.abilities.is_empty();
        let kind = match helper.kind {
            _ if phone => DeviceKind::Phone,
            HelperKind::Home => DeviceKind::Computer,
            HelperKind::Own => DeviceKind::Server,
            HelperKind::Cloud => DeviceKind::Cloud,
        };
        let name = helper
            .helper
            .as_ref()
            .map(|identity| identity.name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| helper.name.clone());
        let mut turbo = HomeDevice::new(turbo_id(&helper.id), kind, name);
        if turbo_role {
            order += 1;
            turbo.roles.push(DeviceRole::Turbo);
            turbo.order = Some(order);
        }
        // A computer at home hears through its microphone and talks to the centre (stage 1); a server or the cloud
        // has no microphone.
        turbo.hears = kind == DeviceKind::Computer;
        turbo.state = if !helper.enabled {
            DeviceState::Off
        } else {
            match helper.state {
                HelperState::Up | HelperState::Itself => DeviceState::Online,
                HelperState::Down if matches!(kind, DeviceKind::Computer | DeviceKind::Phone) => DeviceState::Asleep,
                HelperState::Down => DeviceState::Offline,
                HelperState::Off => DeviceState::Off,
                HelperState::Unknown | HelperState::Twin => DeviceState::Unknown,
            }
        };
        turbo.since = helper.since.clone();
        // A phone is no gateway: its identity names the phone, and it keeps no copy of the home.
        turbo.gateway_id = helper
            .helper
            .as_ref()
            .map(|identity| identity.id.clone())
            .filter(|id| !id.is_empty() && kind != DeviceKind::Phone);
        turbo.os = helper.os.clone();
        turbo.form = helper.form.clone().filter(|_| kind != DeviceKind::Phone);
        turbo.outside = helper.outside;
        turbo.copy = turbo.gateway_id.as_deref().is_some_and(|id| copies.contains(id));
        turbo.enabled = Some(helper.enabled);
        turbo.does = does(helper);
        turbo.kept = (!helper.allowed).then_some(true);
        turbo.older = helper.contract.is_some_and(|version| version < crate::helpers::contract::VERSION);
        turbo.relay = helper.relay;
        devices.push(turbo);
    }

    HomeDevices { home, centre: centre_id, devices }
}

pub fn routes<S: crate::home::RouteNeeds>() -> Router<S> {
    Router::new().route("/api/v1/home/devices", get(list))
}

/// Anyone signed in sees the home's devices: the line at the top of every panel shows them. A computer that is the
/// Turbo of a station's home has no home of its own: it asks its centre with the pair's key, and while the centre is
/// away it says what it knows — the centre by its record, itself as Turbo.
async fn list(Uses(parts): Uses<Parts>, caller: Caller) -> ApiResult<serde_json::Value> {
    caller.signed_in()?;
    // An ear of the home's centre (stage 4): the home is the centre's.
    if let Some((ear, key)) = super::ear::centre(&parts.settings, &parts.secrets) {
        if let Ok(view) = super::ear::client(&ear, &key).get("/api/v1/home/devices").await {
            if view.get("devices").is_some() {
                return Ok(ok(view));
            }
        }
        return Ok(ok(
            serde_json::to_value(as_ear(&parts.placement, &parts.identity, &parts.settings, &ear)).unwrap_or_default()
        ));
    }
    // A computer that is a Турбо (crates/duowave-pc): its centre's list, or the home it helps over the link.
    if let Some(computer) = &parts.computer {
        if let Some(view) = computer.turbo_devices(&parts).await {
            return Ok(ok(view));
        }
    }
    let mut view = of_app(&parts);
    // A device's own request (a phone, a Турбо over its link): its record is marked, it finds itself by it.
    if let Some(entry) = caller.own_entry() {
        view.asked_by(entry);
    }
    Ok(ok(serde_json::to_value(view).unwrap_or_default()))
}

/// What an ear knows of its home while the centre is away: the centre by its address, itself with its copy.
fn as_ear(
    placement: &Arc<crate::placement::PlacementService>,
    identity: &Arc<crate::core::identity::home::Identity>,
    settings: &Arc<crate::settings::SettingsService>,
    ear: &super::ear::EarOf,
) -> HomeDevices {
    let id = format!("centre:{}", ear.address);
    let mut hub =
        HomeDevice::new(id.clone(), DeviceKind::Station, ear.name.clone().unwrap_or_else(|| ear.address.clone()));
    hub.roles.push(DeviceRole::Centre);
    hub.hears = true;
    hub.state = DeviceState::Offline;
    let (device, name) = placement.station_self();
    let me = identity.gateway();
    let mut itself = HomeDevice::new(
        device.as_ref().map(|device| format!("station:{device}")).unwrap_or_else(|| "station:this".into()),
        DeviceKind::Station,
        name.or_else(|| me.as_ref().map(|me| me.name.clone())).unwrap_or_default(),
    );
    itself.hears = true;
    itself.state = DeviceState::Online;
    itself.copy = super::copy::copied_revision(settings).is_some();
    itself.device = device;
    itself.gateway_id = me.map(|me| me.id);
    HomeDevices {
        home: HomeInfo { id: identity.home().map(|home| home.id), name: identity.home_name() },
        centre: id,
        devices: vec![hub, itself],
    }
}

/// The list as this gateway keeps it now.
pub fn of_app(parts: &Parts) -> HomeDevices {
    let home = HomeInfo { id: parts.identity.home().map(|home| home.id), name: parts.identity.home_name() };
    let me = parts.identity.gateway();
    let on_station = parts.placement.role() == crate::placement::service::Role::Station;
    let (device, station_name) = if on_station { parts.placement.station_self() } else { (None, None) };
    let model = device
        .as_deref()
        .and_then(|device| parts.stations.find(device))
        .and_then(|station| station.model.or(station.device_model));
    let centre = Centre {
        on_station,
        gateway_id: me.as_ref().map(|me| me.id.clone()),
        name: station_name.or_else(|| me.as_ref().map(|me| me.name.clone())).unwrap_or_else(|| home.name.clone()),
        device,
        model,
        os: crate::core::build::own_os().map(str::to_string),
        form: crate::core::build::own_form().map(str::to_string),
    };
    let elsewhere = elsewhere(parts);
    let stations: Vec<StationIn> = parts
        .stations
        .list()
        .into_iter()
        .map(|entry| {
            let view = entry.view;
            let presence = parts.presence.of(&view.device);
            StationIn {
                elsewhere: elsewhere.contains(&view.device),
                copy: super::copy::device_holds(&parts.settings, &view.device),
                device: view.device,
                name: view.name,
                status: view.status,
                model: view.model.or(view.device_model),
                since: presence.as_ref().map(|presence| presence.since.clone()),
                last_seen: presence.as_ref().and_then(|presence| presence.last_seen.clone()).or(Some(view.last_seen)),
                local: view.last_address.as_deref().is_some_and(is_loopback),
                presence: presence.map(|presence| presence.state),
            }
        })
        .collect();
    let copies: HashSet<String> = parts
        .helpers
        .views()
        .iter()
        .filter_map(|view| view.helper.as_ref().map(|identity| identity.id.clone()))
        .filter(|id| super::copy::holds(&parts.settings, id))
        .collect();
    gather(home, centre, &stations, &parts.helpers.views(), &copies)
}

/// 127.0.0.1, ::1 or localhost: a voice that came from the gateway's own machine.
fn is_loopback(address: &str) -> bool {
    address == "localhost" || address.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The stations whose voice goes to a gateway of their own (a computer's records): they are not this centre's ears.
fn elsewhere(parts: &Parts) -> HashSet<String> {
    parts.computer.as_ref().map(|computer| computer.elsewhere()).unwrap_or_default()
}

/// The events that move the list.
fn moves_devices(event: &GatewayEvent) -> bool {
    matches!(
        event.name(),
        "station.presence"
            | "station.updated"
            | "station.pending"
            | "helpers.changed"
            | "helpers.up"
            | "helpers.down"
            | "placement.changed"
            | "placement.moved"
            | "stationGateway.updated"
            | "gateway.state"
            | "identity.changed"
    )
}

/// How long a burst of changes is gathered into one `home.devices.changed`.
const BURST: Duration = Duration::from_millis(300);

/// Says `home.devices.changed` after the sources move, once per burst.
pub fn watch(events: &EventBus) {
    let pending = Arc::new(AtomicBool::new(false));
    let bus = events.clone();
    events.on("home.devices", move |event| {
        if !moves_devices(&event) || pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let pending = pending.clone();
        let bus = bus.clone();
        let reason = event.name().to_string();
        tokio::spawn(async move {
            tokio::time::sleep(BURST).await;
            pending.store(false, Ordering::SeqCst);
            bus.emit(GatewayEvent::HomeDevicesChanged { reason });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::contract::HelperIdentity;

    fn home() -> HomeInfo {
        HomeInfo { id: Some("h1".into()), name: "Дом".into() }
    }

    fn station_centre() -> Centre {
        Centre {
            on_station: true,
            gateway_id: Some("g-station".into()),
            name: "Кухня".into(),
            device: Some("d-kitchen".into()),
            model: Some("plum".into()),
            os: None,
            form: None,
        }
    }

    fn station(device: &str, name: &str, presence: Option<PresenceState>) -> StationIn {
        StationIn {
            device: device.into(),
            name: name.into(),
            status: StationStatus::Approved,
            model: None,
            presence,
            since: None,
            last_seen: None,
            elsewhere: false,
            copy: false,
            local: false,
        }
    }

    fn helper(id: &str, kind: HelperKind, state: HelperState, enabled: bool, builtin: bool) -> HelperView {
        HelperView {
            id: id.into(),
            name: format!("name {id}"),
            kind,
            builtin,
            url: None,
            enabled,
            without: Vec::new(),
            key: None,
            state,
            since: None,
            error: None,
            allowed: true,
            contract: None,
            helper: Some(HelperIdentity { id: format!("g-{id}"), name: format!("Компьютер {id}") }),
            version: None,
            os: None,
            form: None,
            outside: None,
            abilities: Vec::new(),
            link: None,
            dial: None,
            relay: false,
        }
    }

    #[test]
    fn a_station_centre_with_a_second_station_and_a_computer() {
        let stations = [
            station("d-kitchen", "Кухня", Some(PresenceState::Voice)),
            station("d-bed", "Спальня", Some(PresenceState::Reconnecting)),
        ];
        let helpers = [helper("mac", HelperKind::Home, HelperState::Down, true, false)];
        let list = gather(home(), station_centre(), &stations, &helpers, &HashSet::from(["g-mac".to_string()]));
        assert_eq!(list.centre, "station:d-kitchen");
        let ids: Vec<&str> = list.devices.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, ["station:d-kitchen", "station:d-bed", "turbo:mac"], "the centre once, then ears, then Turbo");
        assert_eq!(list.devices[0].roles, [DeviceRole::Centre]);
        assert!(list.devices[0].itself && list.devices[0].hears);
        assert!(list.devices[1].roles.is_empty() && list.devices[1].hears, "an ear: no role, hears");
        assert_eq!(list.devices[1].state, DeviceState::Reconnecting);
        let mac = &list.devices[2];
        assert_eq!((mac.kind, mac.state), (DeviceKind::Computer, DeviceState::Asleep), "a computer away sleeps");
        assert_eq!(mac.name, "Компьютер mac", "it is called as it calls itself");
        assert_eq!(mac.gateway_id.as_deref(), Some("g-mac"));
        assert_eq!(mac.order, Some(1));
        assert!(mac.copy, "it holds a copy of the home");
    }

    #[test]
    fn a_computer_alone_is_the_centre_and_its_own_turbo() {
        let centre = Centre {
            on_station: false,
            gateway_id: Some("g-pc".into()),
            name: "MacBook".into(),
            device: None,
            model: None,
            os: Some("mac".into()),
            form: None,
        };
        let helpers = [
            helper("builtin", HelperKind::Home, HelperState::Itself, true, true),
            helper("srv", HelperKind::Own, HelperState::Down, true, false),
            helper("off", HelperKind::Own, HelperState::Up, false, false),
        ];
        let list = gather(home(), centre, &[], &helpers, &HashSet::new());
        assert_eq!(list.centre, "gateway:g-pc");
        assert_eq!(list.devices[0].roles, [DeviceRole::Centre, DeviceRole::Turbo]);
        assert_eq!(list.devices[1].state, DeviceState::Offline, "a server away is offline, not asleep");
        assert!(!list.devices[1].hears, "a server has no microphone");
        assert_eq!((list.devices[2].state, list.devices[2].order), (DeviceState::Off, Some(2)));
    }

    /// The home's relay (2.1) is listed with the Turbos and marked, so the panel names it «Пересылка» and gives it a
    /// window of its own; a Turbo is not marked.
    #[test]
    fn the_relay_is_marked_in_the_list_and_a_turbo_is_not() {
        let mut relay = helper("cloud-1", HelperKind::Cloud, HelperState::Up, true, false);
        relay.relay = true;
        let turbo = helper("srv", HelperKind::Own, HelperState::Up, true, false);
        let list = gather(home(), station_centre(), &[], &[relay, turbo], &HashSet::new());
        let marks: Vec<(&str, bool)> = list.devices.iter().map(|device| (device.id.as_str(), device.relay)).collect();
        assert_eq!(marks, [("station:d-kitchen", false), ("turbo:cloud-1", true), ("turbo:srv", false)]);
        let json = serde_json::to_value(&list.devices).unwrap();
        assert_eq!(json[1]["relay"], serde_json::json!(true));
        assert!(json[2].get("relay").is_none(), "a Turbo's row says nothing of it");
    }

    /// A Mac-Турбо away from home dials in (2.7): its entry at home sleeps, its dialing entry is on the line. One row,
    /// the one on the line; at home again, the entry at home and its dialing twin are one row too.
    #[test]
    fn a_turbo_that_dials_in_away_from_home_is_one_row() {
        let at_home = helper("mac", HelperKind::Home, HelperState::Down, true, false);
        let mut dialing = helper("dial-1a2b", HelperKind::Home, HelperState::Up, true, false);
        dialing.helper = at_home.helper.clone();
        let list = gather(home(), station_centre(), &[], &[at_home.clone(), dialing.clone()], &HashSet::new());
        let turbos: Vec<(&str, DeviceState)> =
            list.devices.iter().skip(1).map(|device| (device.id.as_str(), device.state)).collect();
        assert_eq!(turbos, [("turbo:dial-1a2b", DeviceState::Online)]);
        let back = HelperView { state: HelperState::Up, ..at_home.clone() };
        let twin = HelperView { state: HelperState::Twin, ..dialing.clone() };
        let list = gather(home(), station_centre(), &[], &[back, twin], &HashSet::new());
        let turbos: Vec<&str> = list.devices.iter().skip(1).map(|device| device.id.as_str()).collect();
        assert_eq!(turbos, ["turbo:mac"]);
        // Both away: both rows, as before.
        let away = HelperView { state: HelperState::Down, ..dialing };
        let list = gather(home(), station_centre(), &[], &[at_home, away], &HashSet::new());
        assert_eq!(list.devices.len(), 3);
    }

    /// The phones' note of 17.12, point 2: a phone is a remote control — kind `phone`, no role, no place in the
    /// Турбо's order, not hearing the home —, a Турбо only once it gives an ability of its own; the asker finds itself.
    #[test]
    fn a_phone_is_a_phone_and_a_turbo_only_by_what_it_gives() {
        use crate::helpers::contract::{Ability, AbilityState};
        use crate::helpers::DialMark;
        let mark = DialMark { own_home: false, device: "phone".into(), since: String::new(), person: None };
        let mut phone = helper("dial-ph", HelperKind::Home, HelperState::Down, true, false);
        phone.dial = Some(mark);
        let mac = helper("mac", HelperKind::Home, HelperState::Up, true, false);
        let mut list = gather(home(), station_centre(), &[], &[phone.clone(), mac.clone()], &HashSet::new());
        let row = list.devices.iter().find(|device| device.id == "turbo:dial-ph").unwrap();
        assert_eq!((row.kind, row.hears, row.state), (DeviceKind::Phone, false, DeviceState::Asleep));
        assert!(row.roles.is_empty() && row.order.is_none() && row.gateway_id.is_none(), "{row:?}");
        let mac_row = list.devices.iter().find(|device| device.id == "turbo:mac").unwrap();
        assert_eq!((mac_row.kind, mac_row.order), (DeviceKind::Computer, Some(1)), "the phone takes no place");
        list.asked_by("dial-ph");
        let asking: Vec<&str> =
            list.devices.iter().filter(|device| device.asking).map(|device| device.id.as_str()).collect();
        assert_eq!(asking, ["turbo:dial-ph"]);
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["devices"][1]["kind"], "phone");
        assert_eq!(json["devices"][1]["asking"], true);
        assert!(json["devices"][2].get("asking").is_none());
        // A phone with a model of its own gives it: a Турбо in the order, still a phone.
        phone.abilities = vec![AbilityState::new(Ability::Model, true)];
        let list = gather(home(), station_centre(), &[], &[phone, mac], &HashSet::new());
        let row = list.devices.iter().find(|device| device.id == "turbo:dial-ph").unwrap();
        assert_eq!((row.kind, row.roles.as_slice(), row.order), (DeviceKind::Phone, &[DeviceRole::Turbo][..], Some(1)));
        assert!(!row.hears);
    }

    /// The scheme of the home draws a device by these (docs/plans/home-scheme.md): what a computer looks like, the
    /// phone's system, and that it is on the line from outside. A phone never looks like a computer, and a speaker's hub
    /// is no computer at all.
    #[test]
    fn a_device_says_how_it_looks_and_whether_it_is_out() {
        use crate::helpers::DialMark;
        let mut mac = helper("mac", HelperKind::Home, HelperState::Up, true, false);
        (mac.os, mac.form) = (Some("mac".into()), Some("mini".into()));
        let mut phone = helper("dial-ph", HelperKind::Home, HelperState::Up, true, false);
        phone.dial = Some(DialMark { own_home: false, device: "phone".into(), since: String::new(), person: None });
        (phone.os, phone.form, phone.outside) = (Some("ios".into()), Some("laptop".into()), Some("relay"));
        let pc = Centre {
            on_station: false,
            device: None,
            os: Some("mac".into()),
            form: Some("laptop".into()),
            ..station_centre()
        };
        let list = gather(home(), pc.clone(), &[], &[mac, phone], &HashSet::new());
        let said = |id: &str| {
            let device = list.devices.iter().find(|device| device.id == id).unwrap();
            (device.os.as_deref(), device.form.as_deref(), device.outside)
        };
        assert_eq!(said(&list.centre), (Some("mac"), Some("laptop"), None));
        assert_eq!(said("turbo:mac"), (Some("mac"), Some("mini"), None));
        assert_eq!(said("turbo:dial-ph"), (Some("ios"), None, Some("relay")));
        let on_a_speaker = gather(home(), Centre { on_station: true, ..pc }, &[], &[], &HashSet::new());
        assert_eq!((&on_a_speaker.devices[0].os, &on_a_speaker.devices[0].form), (&None, &None));
        let bare = serde_json::to_value(&on_a_speaker.devices[0]).unwrap();
        assert!(bare.get("form").is_none() && bare.get("outside").is_none(), "{bare}");
    }

    /// The phone says under a computer's name what the home takes from it: what is ready there, not switched off here.
    #[test]
    fn a_turbo_says_what_the_home_takes_from_it() {
        use crate::helpers::contract::AbilityState;
        let mut mac = helper("mac", HelperKind::Home, HelperState::Up, true, false);
        mac.abilities = vec![
            AbilityState::new(Ability::Works, true),
            AbilityState::new(Ability::Voice, true),
            AbilityState::new(Ability::Hearing, true),
            AbilityState::new(Ability::Model, false),
            AbilityState::new(Ability::Files, true),
        ];
        let does = |helper: &HelperView| {
            let list = gather(home(), station_centre(), &[], std::slice::from_ref(helper), &HashSet::new());
            serde_json::to_value(&list.devices[1]).unwrap()["does"].clone()
        };
        assert_eq!(does(&mac), serde_json::json!(["hearing", "voice", "works"]), "ready ones, in their order");
        mac.without = vec![Ability::Voice];
        assert_eq!(does(&mac), serde_json::json!(["hearing", "works"]), "switched off at this home");
        mac.allowed = false;
        assert!(does(&mac).is_null(), "kept out by «Что может уходить из дома»");
        mac = HelperView { allowed: true, enabled: false, ..mac };
        assert!(does(&mac).is_null(), "switched off in the home's list");
    }

    #[test]
    fn stations_of_another_centre_and_unapproved_ones_are_not_ears() {
        let centre = Centre {
            on_station: false,
            gateway_id: Some("g".into()),
            name: "PC".into(),
            device: None,
            model: None,
            os: None,
            form: None,
        };
        let mut own = station("d-own", "Дача", Some(PresenceState::Voice));
        own.elsewhere = true;
        let mut pending = station("d-new", "Колонка", None);
        pending.status = StationStatus::Pending;
        let list = gather(home(), centre, &[own, pending, station("d-ear", "Кухня", None)], &[], &HashSet::new());
        let ids: Vec<&str> = list.devices.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, ["gateway:g", "station:d-ear"]);
        assert_eq!(list.devices[1].state, DeviceState::Offline);
    }

    /// Windows test 21.11: a station put there by the one-command install knows no device of its own, and its own voice
    /// client was a second row. It is the centre's row, with how its voice is.
    #[test]
    fn a_station_centre_is_one_row_with_its_own_voice() {
        let centre = Centre { device: None, model: None, ..station_centre() };
        let mut voice = station("h:957d99e28d", "Колонка", Some(PresenceState::Offline));
        voice.local = true;
        voice.model = Some("yandexmini_2".into());
        let list = gather(home(), centre, &[voice, station("d-bed", "Спальня", None)], &[], &HashSet::new());
        let ids: Vec<&str> = list.devices.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, ["station:h:957d99e28d", "station:d-bed"], "the centre once");
        assert_eq!(list.devices[0].state, DeviceState::Online, "its gateway answers");
        assert_eq!(list.devices[0].voice, Some(DeviceState::Offline), "its voice is away");
        assert_eq!(list.devices[0].model.as_deref(), Some("yandexmini_2"));
        assert_eq!(list.devices[1].voice, None);
        // Known by its device: the same, and a computer centre has no voice of its own here.
        let list = gather(
            home(),
            station_centre(),
            &[station("d-kitchen", "Кухня", Some(PresenceState::Voice))],
            &[],
            &HashSet::new(),
        );
        assert_eq!((list.devices.len(), list.devices[0].voice), (1, Some(DeviceState::Online)));
        let pc = Centre { on_station: false, device: None, ..station_centre() };
        let mut local = station("d-x", "Колонка", None);
        local.local = true;
        assert_eq!(gather(home(), pc, &[local], &[], &HashSet::new()).devices[0].voice, None);
    }

    #[test]
    fn loopback_is_the_machine_itself() {
        assert!(is_loopback("127.0.0.1") && is_loopback("::1") && is_loopback("localhost"));
        assert!(!is_loopback("192.168.50.58"));
    }
}
