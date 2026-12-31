//! A device dials the hub (docs/plans/self-host-stage3.md, 2.7) — the hub's side. A device away from home with no
//! private network (a Mac now, our phone app later) calls `wss://<outside name>/home/v1/link` with ALPN `duowave/1`;
//! the relay pipes it, the outside listener ends its TLS with the hub's outside key (`outside:tls`, outside.rs), and its
//! upgrade comes here with `x-duowave-link-dial: helper`. A phone at home or in a private network calls the hub's link
//! port straight (docs/plans/self-host-phone-spec.md, 10.3; direct.rs): the same TLS and key, the same door.
//!
//! - **Pairing.** «Устройства» → «Подключить снаружи» shows a one-time connection key (128 bits, as a Турбо's) for
//!   `ARMED_FOR`, and a QR with the outside name, the fingerprint of the outside key and the key (`DialView::line`).
//!   The device pairs as a gateway pairs with a Турбо (link.rs): the device in the role `gateway` of the transcript,
//!   the hub in the role `helper`, the proofs bound to the outside key. The hub gives the link key, and the device
//!   becomes an entry of «Помощники» that dials (`Helpers::add_dialing`): the home's own when its `homeMac` proves
//!   this home's key (a Mac-Турбо of this home), a window otherwise. What it gives is its own to say, in its status.
//! - **Whose device** (docs/plans/self-host-phone-spec.md, 10.1). The admin may pick the person the key is for
//!   («Чей телефон»): the device that pairs with it acts as them, whatever its requests name, and `welcome` names them.
//!   A phone paired with a key shown for nobody in particular acts as the admin who showed it. A computer without a
//!   person names its people itself, as a Турбо does.
//! - **The paths** (direct.rs). The line and each call's `welcome` give the hub's addresses where its direct entry
//!   listens, and the outside name while the home has one; a line needs one of them, so without the relay a phone
//!   pairs directly. Each call is told the path it came by and whether it is at home (`near`, the owner's variant Б):
//!   straight from «Сети дома», but neither from this computer's own address nor from its router's. Through the relay
//!   a call is outside. The panel's list says how each device called last.
//! - **A later call.** The link key's id in the upgrade, the hub's challenge, the device's proof bound to the outside
//!   key, the hub's `welcome` (whether it takes the device's own requests, its epoch, the hub and its home as they name
//!   themselves now), then the device's status as its first frame. The hub serves the call on the entry's link
//!   (`Link::serve_call`) as its gateway side: it sends `req` and takes `up`, and that `up` is outside the home unless
//!   the call is at home.
//! - The household's six-digit code is never enough from outside (20 bits are guessed from the internet): only the key.
//! - Through the relay with «Внешний пульт» off, nothing but a device's call is served (`dial_socket`).
//!
//! Each pairing and each removal is a course event (`device.paired` here, with the path it came by; `device.removed` in
//! the helpers' list).

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::time::Instant;

use super::contract::HelperIdentity;
use super::direct::{DialPath, DirectCall, Routers, RELAY};
use super::link::{
    b64, link_key_hash, link_proof, new_link_key, read_text, same, unb64_32, wrapped_link_key, Binding, ConnectionKey,
    Transcript, Wire, WireSink, WireStream, DEVICE_HEADER, DIAL_HEADER, FRAME_MAX, GATEWAY_HEADER, GOING, HOME_HEADER,
    LINK_ID_HEADER, PAIR_FRAME_MAX, PAIR_HEADER, PATH, PROTOCOL, REFUSED, SILENT, VERSION, VERSION_HEADER,
};
use super::link_port::{
    axum_wire, locked, Deadline, LinkThrottle, TlsIdentity, OUTSIDE_TLS, PAIR_EXCHANGE, PAIR_FIRST, PROOF,
};
use super::{kept_name, DialMark, Helpers, UpPerson};
use crate::core::events::Actor;
use crate::core::identity::home::{Identity, HOME_KEY};
use crate::core::identity::PrincipalKind;
use crate::platform::http::caller::RelayOrigin;
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::settings::definitions::{HelperPin, OUTSIDE_PANEL};
use crate::settings::SettingsService;
use crate::utils::time::now_iso;

/// How long a key of «Подключить снаружи» waits for its device.
pub const ARMED_FOR: Duration = Duration::from_secs(15 * 60);
/// Pairings at once, each from a source of its own.
pub const PAIRINGS: usize = 4;
/// Wrong keys and proofs a source may make in `WINDOW` before it waits.
pub const FAILURES: usize = 10;
pub const WINDOW: Duration = Duration::from_secs(600);
/// What the hub takes of a phone beyond the panel's API, named in its `welcome`: `ear`, the live ear
/// (`POST /api/v1/listen/live`, docs/plans/phone-ear.md), and `talk`, the talk through the phone on it (`mode=talk`,
/// stage 2, docs/plans/phone-ear-talk-note.md).
pub const TAKES: [&str; 2] = ["ear", "talk"];

/// What `welcome` says the hub takes of this device beyond the panel's API (docs/plans/self-host-phone-spec.md, 7.1):
/// the live ear, for a phone whose requests it takes. A hub without it answers its path with 404, and the phone keeps
/// `POST /api/v1/listen`.
fn takes(up: bool, person: &UpPerson) -> Option<[&'static str; 2]> {
    matches!(person, UpPerson::Bound { device, .. } if device == "phone").then_some(TAKES).filter(|_| up)
}

/// The device's status, its first frame after the hub's `welcome`, within this.
const STATUS_FIRST: Duration = Duration::from_secs(10);

/// What the hub's side takes of the gateway once it is built.
pub struct DialParts {
    pub helpers: Arc<Helpers>,
    pub identity: Arc<Identity>,
}

/// The key of «Подключить снаружи» while it waits: until when, the admin who showed it, and the person it is for.
struct Armed {
    key: ConnectionKey,
    until: Instant,
    until_iso: String,
    by: Option<Actor>,
    /// The person the admin picked for the key («Чей телефон»): the device that pairs with it acts as them.
    person: Option<String>,
}

/// Says where the direct entry listens now; none before its port is bound.
pub type Listens = Arc<dyn Fn() -> Option<SocketAddr> + Send + Sync>;

/// The hub's side of the devices that dial it.
pub struct DialIn {
    secrets: Arc<SecretsService>,
    settings: Arc<SettingsService>,
    parts: OnceLock<DialParts>,
    armed: Mutex<Option<Armed>>,
    /// The SHA-256 of the outside key: what the QR carries and every proof binds.
    pin: OnceLock<Option<[u8; 32]>>,
    throttle: LinkThrottle,
    /// The sources pairing now.
    pairing: Mutex<HashSet<String>>,
    /// Where the direct entry listens: the link port's address, once it is bound with the hub's outside key.
    listens: Listens,
    /// The routers a call at home may not come from (direct.rs).
    routers: Routers,
    /// How each device called last since the hub started: its entry's id → `lan`, `private` or `relay`.
    vias: Mutex<HashMap<String, &'static str>>,
    /// No relay here, ever (`at_home_only`).
    home_only: bool,
    #[cfg(any(test, feature = "testing"))]
    stand_in: Mutex<Option<StandIn>>,
}

/// What a test puts in place of this computer's surroundings: its addresses (the direct entry then listens on all of
/// them), its routers, and whether a direct call is at home whatever its address.
#[cfg(any(test, feature = "testing"))]
#[derive(Debug, Clone, Default)]
pub struct StandIn {
    pub own: Vec<crate::operations::networks::OwnAddress>,
    pub routers: Vec<IpAddr>,
    pub near: Option<bool>,
}

/// «Подключить снаружи» as the panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialView {
    /// The outside name the devices dial; none while the home has no relay that gave one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The fingerprint of the hub's outside key, hex.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// The key shown now, grouped as it is read aloud.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The QR's text: `duowave://dial?host=<name>&lan=<address:port>&private=<address:port>&pin=<hex>&key=<key>`,
    /// the name or the addresses missing when the home has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// Where the direct entry is reached now: the home network's addresses first, then the private ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<DialPath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// The person the key shown now is for, when the admin picked one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<DialPerson>,
    /// This hub has no relay and takes none (a speaker's): a phone calls it at home only.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub home_only: bool,
    pub devices: Vec<DialDevice>,
}

/// A device that dials this hub.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialDevice {
    pub id: String,
    pub name: String,
    /// `mac`, `phone` or `other`.
    pub device: String,
    pub own_home: bool,
    pub since: String,
    pub enabled: bool,
    /// Its call is on the line now.
    pub online: bool,
    /// It gives this hub something, as its last status said: a Турбо; else a window.
    pub gives: bool,
    /// The person it acts as (a phone); none when each of its requests names its person (a Турбо).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<DialPerson>,
    /// How its last call came since the hub started: `lan`, `private` or `relay`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<&'static str>,
}

/// A person a key is for, or a device acts as: their id, and their name while the home has them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialPerson {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl DialPerson {
    fn of(helpers: &Helpers, id: &str) -> DialPerson {
        DialPerson { id: id.to_string(), name: helpers.home_person(id).map(|person| person.name) }
    }
}

/// The QR's text for a device through the relay: the outside name, the fingerprint of the outside key and the
/// connection key.
pub fn dial_line(name: &str, pin: &[u8; 32], key: &ConnectionKey) -> String {
    super::direct::line(Some(name), &[], pin, &key.shown().replace('-', ""))
}

impl DialIn {
    pub fn new(secrets: Arc<SecretsService>, settings: Arc<SettingsService>, listens: Listens) -> DialIn {
        DialIn {
            secrets,
            settings,
            parts: OnceLock::new(),
            armed: Mutex::new(None),
            pin: OnceLock::new(),
            throttle: LinkThrottle::new(FAILURES, WINDOW),
            pairing: Mutex::new(HashSet::new()),
            listens,
            routers: Routers::default(),
            vias: Mutex::new(HashMap::new()),
            home_only: false,
            #[cfg(any(test, feature = "testing"))]
            stand_in: Mutex::new(None),
        }
    }

    /// A hub that has no relay and takes none: a speaker's.
    pub fn at_home_only(mut self) -> DialIn {
        self.home_only = true;
        self
    }

    /// A test's surroundings in place of this computer's (`StandIn`); none: the computer's own again.
    #[cfg(any(test, feature = "testing"))]
    pub fn stand_in(&self, stand_in: Option<StandIn>) {
        *locked(&self.stand_in) = stand_in;
    }

    #[cfg(any(test, feature = "testing"))]
    fn standing_in(&self) -> Option<StandIn> {
        locked(&self.stand_in).clone()
    }

    /// This computer's addresses now, with their adapters.
    fn own(&self) -> Vec<crate::operations::networks::OwnAddress> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(stand_in) = self.standing_in() {
            return stand_in.own;
        }
        super::adapters::own_networks()
    }

    /// The outside name the relay gave the home, while it has one.
    fn outside_name(&self) -> Option<String> {
        let parts = self.parts()?;
        parts.helpers.outside_view().and_then(|view| view.details.name().map(str::to_string))
    }

    /// Where the direct entry is reached now (direct.rs): none before the link port listens with the hub's key.
    pub fn paths(&self) -> Vec<DialPath> {
        let Some(listening) = (self.listens)() else { return Vec::new() };
        // A test's addresses all count: the entry is taken to listen on every one of them.
        #[cfg(any(test, feature = "testing"))]
        let listening = match self.standing_in() {
            Some(_) => SocketAddr::new(IpAddr::from([0, 0, 0, 0]), listening.port()),
            None => listening,
        };
        let contained = super::adapters::in_container();
        super::direct::paths_of(&self.own(), listening, contained)
    }

    /// Whether a direct call from `from` is at home (direct.rs, the owner's variant Б).
    async fn near(&self, from: IpAddr) -> bool {
        #[cfg(any(test, feature = "testing"))]
        let stood = self.standing_in();
        #[cfg(any(test, feature = "testing"))]
        if let Some(near) = stood.as_ref().and_then(|stand_in| stand_in.near) {
            return near;
        }
        let Some(gate) = self.parts().and_then(|parts| parts.helpers.gate()) else { return false };
        let own: Vec<IpAddr> = self.own().iter().map(|own| own.address).collect();
        #[cfg(any(test, feature = "testing"))]
        let routers = match stood {
            Some(stand_in) => stand_in.routers,
            None => self.routers.now().await,
        };
        #[cfg(not(any(test, feature = "testing")))]
        let routers = self.routers.now().await;
        super::direct::near_by(from, &gate.home_networks(), &own, &routers, gate.never_home(from.to_canonical()))
    }

    pub fn attach(&self, parts: DialParts) {
        let _ = self.parts.set(parts);
    }

    fn parts(&self) -> Option<&DialParts> {
        self.parts.get()
    }

    /// The fingerprint of the hub's outside key, made the first time (outside.rs keeps it).
    pub fn pin(&self) -> Option<[u8; 32]> {
        *self.pin.get_or_init(|| match TlsIdentity::load_or_make_at(&self.secrets, OUTSIDE_TLS) {
            Ok(identity) => Some(identity.fingerprint),
            Err(error) => {
                tracing::warn!("dial: the hub's outside key is not there: {error}");
                None
            }
        })
    }

    /// The key shown now, while it waits.
    fn armed_key(&self) -> Option<ConnectionKey> {
        let armed = locked(&self.armed);
        armed.as_ref().filter(|armed| armed.until > Instant::now()).map(|armed| armed.key.clone())
    }

    /// «Подключить снаружи»: a new key for `ARMED_FOR`, the one before it gone, for `person` when the admin picked one
    /// (the device that pairs with it acts as them). The relay's pipes are wanted meanwhile, «Внешний пульт» on or
    /// off.
    pub fn arm(self: &Arc<Self>, by: Option<Actor>, person: Option<String>) -> ConnectionKey {
        let key = ConnectionKey::new();
        let until = Instant::now() + ARMED_FOR;
        let until_iso = chrono::TimeDelta::from_std(ARMED_FOR)
            .map(|left| crate::utils::time::iso(chrono::Utc::now() + left))
            .unwrap_or_default();
        *locked(&self.armed) = Some(Armed { key: key.clone(), until, until_iso, by, person });
        if let Some(parts) = self.parts() {
            parts.helpers.set_dial_armed(true);
        }
        let me = Arc::downgrade(self);
        let shown = key.clone();
        tokio::spawn(async move {
            tokio::time::sleep_until(until).await;
            if let Some(dial) = me.upgrade() {
                let still = locked(&dial.armed).as_ref().is_some_and(|armed| armed.key.bytes() == shown.bytes());
                if still {
                    dial.disarm();
                }
            }
        });
        key
    }

    /// The key taken back: no device pairs with it any more.
    pub fn disarm(&self) {
        locked(&self.armed).take();
        if let Some(parts) = self.parts() {
            parts.helpers.set_dial_armed(false);
        }
    }

    /// The key a pairing proved, spent if it is still the one shown: who showed it, and whom for.
    fn spend(&self, key: &ConnectionKey) -> Option<Armed> {
        let mut armed = locked(&self.armed);
        if !armed.as_ref().is_some_and(|armed| armed.key.bytes() == key.bytes() && armed.until > Instant::now()) {
            return None;
        }
        let spent = armed.take();
        drop(armed);
        if let Some(parts) = self.parts() {
            parts.helpers.set_dial_armed(false);
        }
        spent
    }

    /// The panel's view: the name, the key while it waits, the devices that dial.
    pub fn view(&self) -> DialView {
        let Some(parts) = self.parts() else {
            return DialView {
                name: None,
                pin: None,
                key: None,
                line: None,
                paths: Vec::new(),
                until: None,
                person: None,
                home_only: self.home_only,
                devices: Vec::new(),
            };
        };
        let name = self.outside_name();
        let paths = self.paths();
        let pin = self.pin();
        let armed = {
            let armed = locked(&self.armed);
            armed
                .as_ref()
                .filter(|armed| armed.until > Instant::now())
                .map(|armed| (armed.key.clone(), armed.until_iso.clone(), armed.person.clone()))
        };
        let line = match (&pin, &armed) {
            (Some(pin), Some((key, _, _))) if name.is_some() || !paths.is_empty() => {
                Some(super::direct::line(name.as_deref(), &paths, pin, &key.shown().replace('-', "")))
            }
            _ => None,
        };
        let vias = locked(&self.vias).clone();
        let devices = parts
            .helpers
            .list()
            .into_iter()
            .filter_map(|entry| {
                let mark = entry.dial.clone()?;
                let online = parts.helpers.link_of(&entry.id).is_some_and(|link| link.connected());
                let gives = parts
                    .helpers
                    .looked(&entry.id)
                    .and_then(|remote| remote.status())
                    .is_some_and(|status| !status.contract.abilities.is_empty());
                let person = mark.person.as_deref().map(|id| DialPerson::of(&parts.helpers, id));
                let via = vias.get(&entry.id).copied();
                Some(DialDevice {
                    id: entry.id,
                    name: entry.name,
                    device: mark.device,
                    own_home: mark.own_home,
                    since: mark.since,
                    enabled: entry.enabled,
                    online,
                    gives,
                    person,
                    via,
                })
            })
            .collect();
        let person =
            armed.as_ref().and_then(|(_, _, person)| person.as_deref()).map(|id| DialPerson::of(&parts.helpers, id));
        DialView {
            name,
            pin: pin.map(hex::encode),
            key: armed.as_ref().map(|(key, _, _)| key.shown()),
            line,
            paths,
            until: armed.map(|(_, until, _)| until),
            person,
            home_only: self.home_only,
            devices,
        }
    }
}

// ── The door: through the relay, in our app's pipe ──

/// Ahead of the routes, for what came through the home's relay: a device's call (`x-duowave-link-dial: helper` to
/// `/home/v1/link`) is taken here, and only in a `tls` pipe — our app's, whose TLS the hub ended —, never in a browser's.
/// With «Внешний пульт» off nothing else through the relay is served: the pipes come then for the devices alone.
pub async fn dial_socket(State(dial): State<Arc<DialIn>>, request: Request, next: Next) -> Response {
    let Some(relay) = request.extensions().get::<RelayOrigin>().cloned() else {
        return next.run(request).await;
    };
    let dialing = request.uri().path() == PATH
        && request.headers().get(DIAL_HEADER).and_then(|value| value.to_str().ok()).map(str::trim) == Some("helper");
    if !dialing {
        // The switch as the settings hold it now (as the access's own check reads it), not as the helpers last heard.
        let switch_on = dial.settings.get(&OUTSIDE_PANEL, None).unwrap_or(false);
        if !switch_on {
            // Answered here, outside the layers that give an error its body and its language: both are given now.
            let path = request.uri().path_and_query().map_or_else(|| "/".to_string(), |path| path.as_str().to_string());
            let language = request
                .headers()
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .and_then(crate::locale::from_accept);
            let error = crate::locale::with_language(language, async {
                ApiError::forbidden(crate::tr!(services::remote_panel_is))
            })
            .await;
            return crate::platform::http::api::error_response(error, &path);
        }
        return next.run(request).await;
    }
    if relay.edge {
        return StatusCode::NOT_FOUND.into_response();
    }
    door(dial, Via::Relay(relay), request).await
}

// ── The door straight on the link port: at home and in a private network ──

/// The devices' door on the link port (link_serve.rs, direct.rs): a device's call to `/home/v1/link` with
/// `x-duowave-link-dial: helper`, nothing else (404). As on the link port, every answer but the upgrade ends its
/// connection, and the upgrade disarms the connection's deadline.
pub fn direct_router(dial: Arc<DialIn>) -> axum::Router {
    axum::Router::new()
        .route(PATH, axum::routing::get(on_direct))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .with_state(dial)
}

async fn on_direct(State(dial): State<Arc<DialIn>>, request: Request) -> Response {
    let direct = request.extensions().get::<DirectCall>().copied();
    let deadline = request.extensions().get::<Arc<Deadline>>().cloned();
    let dialing =
        request.headers().get(DIAL_HEADER).and_then(|value| value.to_str().ok()).map(str::trim) == Some("helper");
    let mut response = match direct {
        Some(direct) if dialing => door(dial, Via::Direct(direct), request).await,
        _ => StatusCode::NOT_FOUND.into_response(),
    };
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(deadline) = &deadline {
            deadline.disarm();
        }
    } else {
        response.headers_mut().insert(header::CONNECTION, axum::http::HeaderValue::from_static("close"));
    }
    response
}

/// How a device's upgrade came: through the home's relay, or straight to the link port.
enum Via {
    Relay(RelayOrigin),
    Direct(DirectCall),
}

impl Via {
    /// Where its failures count: the client's address, the relay's apart from the direct entry's.
    fn source(&self) -> String {
        match self {
            Via::Relay(relay) => relay.source(),
            Via::Direct(direct) => format!("direct:{}", direct.from.ip().to_canonical()),
        }
    }
}

fn said(headers: &HeaderMap, name: &str) -> String {
    headers.get(name).and_then(|value| std::str::from_utf8(value.as_bytes()).ok()).unwrap_or("").trim().to_string()
}

/// The checks before an upgrade, in this order: a page's `Origin` — 403; another version — 426 with this one; the
/// source's failures — 429; then a pairing (the key taken now, a place among the pairings) or a later call (its key's
/// id naming a dialing device, else one empty 401, counted). The path it came by, and whether it is at home, go with it.
async fn door(dial: Arc<DialIn>, via: Via, request: Request) -> Response {
    let (mut parts, _) = request.into_parts();
    if parts.headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if parts.headers.get(VERSION_HEADER).and_then(|value| value.to_str().ok()) != Some(VERSION.to_string().as_str()) {
        return (StatusCode::UPGRADE_REQUIRED, [(VERSION_HEADER, VERSION.to_string())]).into_response();
    }
    let source = via.source();
    if dial.throttle.blocked(&source) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let Some(pin) = dial.pin() else { return StatusCode::SERVICE_UNAVAILABLE.into_response() };
    if dial.parts().is_none() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let path = match &via {
        Via::Relay(_) => RELAY,
        Via::Direct(direct) => super::direct::via_of(&dial.own(), direct.local.ip()),
    };
    let pairing = parts.headers.get(PAIR_HEADER).and_then(|value| value.to_str().ok()) == Some("pair");
    if pairing {
        let device = match said(&parts.headers, DEVICE_HEADER).as_str() {
            "mac" => "mac",
            "phone" => "phone",
            _ => "other",
        };
        {
            let mut open = locked(&dial.pairing);
            if open.len() >= PAIRINGS || !open.insert(source.clone()) {
                return StatusCode::TOO_MANY_REQUESTS.into_response();
            }
        }
        let socket = match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
            Ok(socket) => socket.max_frame_size(PAIR_FRAME_MAX).max_message_size(PAIR_FRAME_MAX),
            Err(rejection) => {
                locked(&dial.pairing).remove(&source);
                return rejection.into_response();
            }
        };
        return socket.on_upgrade(move |socket| async move {
            let (sink, stream) = axum_wire(socket);
            pair_session(&dial, sink, stream, Binding::Tls(pin), &source, device, path).await;
            locked(&dial.pairing).remove(&source);
        });
    }
    let link_id = said(&parts.headers, LINK_ID_HEADER);
    let found = dial.parts().and_then(|parts| parts.helpers.dialing_by_key_id(&link_id));
    let Some((entry, key)) = found else {
        dial.throttle.fail(&source);
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let socket = match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
        Ok(socket) => socket.max_frame_size(FRAME_MAX).max_message_size(FRAME_MAX),
        Err(rejection) => return rejection.into_response(),
    };
    let near = match &via {
        Via::Relay(_) => false,
        Via::Direct(direct) => dial.near(direct.from.ip()).await,
    };
    let knock = Knock {
        entry: entry.id,
        key_hash: link_key_hash(&key),
        binding: Binding::Tls(pin),
        link_id,
        gateway: said(&parts.headers, GATEWAY_HEADER),
        home: said(&parts.headers, HOME_HEADER),
        source,
        path,
        near,
    };
    socket.on_upgrade(move |socket| async move {
        let (sink, stream) = axum_wire(socket);
        call_session(dial, sink, stream, knock).await;
    })
}

/// What a later call said at its upgrade: the entry its key's id names, the key's hash, what its proof binds and the ids
/// it covers, where its failures count.
struct Knock {
    entry: String,
    key_hash: [u8; 32],
    binding: Binding,
    link_id: String,
    gateway: String,
    home: String,
    source: String,
    /// The path it came by: `lan`, `private` or `relay`.
    path: &'static str,
    /// It came straight from the home: its `up` is at home.
    near: bool,
}

async fn next_json(stream: &mut WireStream) -> Option<(String, Value)> {
    loop {
        match stream.next().await? {
            Wire::Text(text) => return read_text(&text),
            Wire::Ping(_) | Wire::Pong(_) => continue,
            Wire::Binary(_) | Wire::Close(..) => return None,
        }
    }
}

/// A later call after its upgrade: the challenge and the proof within `PROOF` — a wrong one closed with 4401, which
/// ends the device's tries, a late or missing one with `SILENT`, either counted —; the entry let in now (switched on,
/// let out by the regulator, its link waiting), else 1001 and the device calls again later; the `welcome`; the device's
/// status as its first frame, naming the device paired; then the call served on the entry's link.
async fn call_session(dial: Arc<DialIn>, mut sink: WireSink, mut stream: WireStream, knock: Knock) {
    let mut nonce = [0u8; 32];
    rand::fill(&mut nonce[..]);
    let proven = tokio::time::timeout(PROOF, async {
        if sink.send(Wire::json(&json!({ "t": "challenge", "nonce": b64(&nonce) }))).await.is_err() {
            return None;
        }
        let (kind, proof) = next_json(&mut stream).await.filter(|(kind, _)| kind == "proof")?;
        let mac = proof.get("mac").and_then(Value::as_str).and_then(|mac| unb64_32(Some(mac)));
        let expected = link_proof(&knock.key_hash, &nonce, &knock.binding, &knock.link_id, &knock.gateway, &knock.home);
        Some(kind == "proof" && mac.is_some_and(|mac| same(&mac, &expected)))
    })
    .await
    .unwrap_or(None);
    match proven {
        Some(true) => {}
        Some(false) => {
            dial.throttle.fail(&knock.source);
            let _ = sink.send(Wire::Close(REFUSED, String::new())).await;
            return;
        }
        None => {
            dial.throttle.fail(&knock.source);
            let _ = sink.send(Wire::Close(SILENT, String::new())).await;
            return;
        }
    }
    let Some(parts) = dial.parts() else {
        let _ = sink.send(Wire::Close(GOING, String::new())).await;
        return;
    };
    let link = parts.helpers.link_of(&knock.entry).filter(|link| !link.stopped());
    let Some(link) = link else {
        let _ = sink.send(Wire::Close(GOING, String::new())).await;
        return;
    };
    let me = super::remote::Me::of(&parts.identity);
    // The person the device acts as, when the hub bound it to one (a phone): `welcome` names them, and the device's
    // requests are theirs whatever they name. A device that acts as nobody is told the hub takes none of them.
    let person = parts.helpers.up_person(&knock.entry);
    let up = link.up_door().is_some_and(|door| door.open()) && !matches!(person, UpPerson::Nobody);
    let mut welcome = json!({
        "t": "welcome",
        "v": VERSION,
        "up": up,
        "epoch": me.epoch,
        "gateway": { "id": me.gateway.id, "name": me.gateway.name },
        "home": { "id": me.home.id, "name": me.home.name },
    });
    if let UpPerson::Bound { person, .. } = &person {
        let role = person.role.map(|role| role.as_str());
        welcome["person"] = json!({ "id": person.id, "name": person.name, "role": role });
    }
    if let Some(takes) = takes(up, &person) {
        welcome["takes"] = json!(takes);
    }
    // The ways to the hub now, which the device keeps in place of the line's, and how this call came.
    welcome["paths"] = json!(dial.paths());
    if let Some(host) = dial.outside_name() {
        welcome["host"] = json!(host);
    }
    welcome["via"] = json!(knock.path);
    welcome["near"] = json!(knock.near);
    if sink.send(Wire::json(&welcome)).await.is_err() {
        return;
    }
    let first = tokio::time::timeout(STATUS_FIRST, next_json(&mut stream)).await.ok().flatten();
    let status = match first {
        Some((kind, event)) if kind == "event" && event.get("name").and_then(Value::as_str) == Some("status") => {
            event.get("data").cloned().unwrap_or(Value::Null)
        }
        _ => {
            let _ = sink.send(Wire::Close(PROTOCOL, String::new())).await;
            return;
        }
    };
    if !link.same_helper(&status) {
        let _ = sink.send(Wire::Close(PROTOCOL, String::new())).await;
        return;
    }
    tracing::info!(
        "dial: the device «{}» called ({}{})",
        knock.entry,
        knock.path,
        if knock.near { ", at home" } else { "" }
    );
    locked(&dial.vias).insert(knock.entry.clone(), knock.path);
    link.serve_call(sink, stream, status, knock.near, knock.path).await;
}

// ── The pairing, the hub in the role `helper` ──

/// Why a pairing ended without a device: a wrong key (a guess, counted), a broken exchange (counted), the key no longer
/// shown (refused), an unconfirmed key (the device could not unwrap it), or a failure after the proof (quiet).
#[derive(Debug, PartialEq, Eq)]
enum Spoiled {
    Guess,
    Broken,
    Refused,
    Unconfirmed,
    Quiet,
}

async fn pair_session(
    dial: &Arc<DialIn>,
    mut sink: WireSink,
    mut stream: WireStream,
    binding: Binding,
    source: &str,
    device: &str,
    via: &'static str,
) {
    let outcome =
        tokio::time::timeout(PAIR_EXCHANGE, exchange(dial, &mut sink, &mut stream, &binding, device, via)).await;
    match outcome {
        Ok(Ok(())) => {
            // The device closes; its close is awaited a moment.
            let _ = tokio::time::timeout(Duration::from_secs(2), stream.next()).await;
        }
        Ok(Err(Spoiled::Guess | Spoiled::Broken)) | Err(_) => {
            dial.throttle.fail(source);
            let _ = sink.send(Wire::Close(REFUSED, String::new())).await;
        }
        Ok(Err(Spoiled::Refused)) => {
            let _ = sink.send(Wire::Close(REFUSED, String::new())).await;
        }
        Ok(Err(Spoiled::Unconfirmed)) => {
            let _ = sink.send(Wire::Close(PROTOCOL, String::new())).await;
        }
        Ok(Err(Spoiled::Quiet)) => {
            let _ = sink.send(Wire::Close(super::link::DONE, String::new())).await;
        }
    }
}

fn id_of(value: &Value, field: &str) -> Option<String> {
    let id = value.get(field)?.as_str()?;
    (!id.is_empty() && id.len() <= 100 && id.chars().all(|c| c.is_ascii_graphic())).then(|| id.to_string())
}

/// The pairing's exchange of 0.2 with the hub as the acceptor: the device's `pair` within `PAIR_FIRST`, the challenge,
/// its proof of the key (`mac`, and `homeMac` when it holds this home's key), the hub's `paired` with its own proof,
/// itself, its home and the new link key wrapped, the device's `ok` confirming that key, then the entry kept and the
/// key spent, and `confirmed`. `via`: the path the pairing came by, for the journal.
async fn exchange(
    dial: &Arc<DialIn>,
    sink: &mut WireSink,
    stream: &mut WireStream,
    binding: &Binding,
    device: &str,
    via: &'static str,
) -> Result<(), Spoiled> {
    let parts = dial.parts().ok_or(Spoiled::Quiet)?;
    let first = tokio::time::timeout(PAIR_FIRST, next_json(stream)).await.map_err(|_| Spoiled::Broken)?;
    let (kind, pair) = first.ok_or(Spoiled::Broken)?;
    let fields = (unb64_32(pair.get("nonce").and_then(Value::as_str)), id_of(&pair, "gateway"), id_of(&pair, "home"));
    let (true, Some(nonce_g), Some(gateway), Some(home)) =
        (kind == "pair" && pair["v"] == VERSION, fields.0, fields.1, fields.2)
    else {
        return Err(Spoiled::Broken);
    };
    // No probe from outside: a device pairs, or nothing happens.
    if pair.get("probe").and_then(Value::as_bool) == Some(true) {
        return Err(Spoiled::Refused);
    }
    let key = dial.armed_key().ok_or(Spoiled::Refused)?;
    let mut nonce_h = [0u8; 32];
    rand::fill(&mut nonce_h[..]);
    sink.send(Wire::json(&json!({ "t": "challenge", "nonce": b64(&nonce_h) }))).await.map_err(|_| Spoiled::Broken)?;
    let (kind, proof) = next_json(stream).await.ok_or(Spoiled::Broken)?;
    if kind != "proof" {
        return Err(Spoiled::Broken);
    }
    let transcript = Transcript { nonce_g: &nonce_g, nonce_h: &nonce_h, binding, gateway: &gateway, home: &home };
    let field = |name: &str| unb64_32(proof.get(name).and_then(Value::as_str));
    if !field("mac").is_some_and(|mac| same(&mac, &transcript.proof(key.bytes(), "gateway"))) {
        return Err(Spoiled::Guess);
    }
    let own_home = dial
        .secrets
        .get(HOME_KEY)
        .is_some_and(|home_key| field("homeMac").is_some_and(|mac| same(&mac, &transcript.home_proof(&home_key))));
    let me = super::remote::Me::of(&parts.identity);
    let (_, link_key) = new_link_key();
    let wrapped = wrapped_link_key(&link_key, &transcript.key_wrap(key.bytes())).ok_or(Spoiled::Quiet)?;
    let paired = json!({
        "t": "paired",
        "mac": b64(&transcript.proof(key.bytes(), "helper")),
        "helper": parts.identity.as_helper(),
        "status": {
            "gateway": { "id": me.gateway.id, "name": me.gateway.name },
            "home": { "id": me.home.id, "name": me.home.name },
            "epoch": me.epoch,
        },
        "key": wrapped,
    });
    sink.send(Wire::json(&paired)).await.map_err(|_| Spoiled::Quiet)?;
    let (kind, ok) = next_json(stream).await.ok_or(Spoiled::Quiet)?;
    if kind != "ok" {
        return Err(Spoiled::Quiet);
    }
    let confirmed = unb64_32(ok.get("keyMac").and_then(Value::as_str));
    if !confirmed.is_some_and(|mac| same(&mac, &transcript.key_confirm(&link_key_hash(&link_key)))) {
        return Err(Spoiled::Unconfirmed);
    }
    let name = ok.get("gateway").and_then(|named| named.get("name")).and_then(Value::as_str).map(kept_name);
    let name = name.filter(|name| !name.trim().is_empty()).unwrap_or_default();
    // The key this pairing proved, if it is still the one shown: else another pairing beside it won.
    let armed = dial.spend(&key).ok_or(Spoiled::Refused)?;
    let by = armed.by;
    // Whom the device acts as (docs/plans/self-host-phone-spec.md, 10.1): the person the admin picked for the key,
    // else, for a phone, the admin who showed it. A computer without one names its people itself, as a Турбо.
    let admin = by.as_ref().filter(|by| by.kind == PrincipalKind::User).map(|by| by.id.clone());
    let person = armed.person.or_else(|| admin.filter(|_| device == "phone"));
    let pin = HelperPin { sha256: Some(hex::encode(binding_pin(binding))), public: None, since: now_iso() };
    let mark = DialMark { own_home, device: device.to_string(), since: now_iso(), person: person.clone() };
    let again = parts
        .helpers
        .list()
        .iter()
        .any(|entry| entry.dial.is_some() && entry.helper_id.as_deref() == Some(gateway.as_str()));
    let helper = HelperIdentity { id: gateway.clone(), name: name.clone() };
    let entry =
        parts.helpers.add_dialing(&helper, &name, &link_key, pin, mark, by.clone()).map_err(|_| Spoiled::Quiet)?;
    let event = PairedEvent { entry: &entry, name: &name, device, own_home, again, person: person.as_deref(), via };
    paired_event(&dial.settings, &event, by.as_ref());
    locked(&dial.vias).insert(entry.clone(), via);
    tracing::info!("dial: a device paired ({}, {via})", if own_home { "this home's own" } else { "a window" });
    sink.send(Wire::json(&json!({ "t": "confirmed" }))).await.map_err(|_| Spoiled::Quiet)?;
    Ok(())
}

fn binding_pin(binding: &Binding) -> [u8; 32] {
    match binding {
        Binding::Tls(pin) => *pin,
        Binding::Name(_) => [0; 32],
    }
}

/// A device that paired, as its `device.paired` event tells it.
struct PairedEvent<'a> {
    entry: &'a str,
    name: &'a str,
    device: &'a str,
    own_home: bool,
    again: bool,
    /// The person it acts as.
    person: Option<&'a str>,
    /// The path it came by: `lan`, `private` or `relay`.
    via: &'a str,
}

/// A `device.paired` event (docs/architecture/course.md): who showed the key, and the device.
fn paired_event(settings: &SettingsService, paired: &PairedEvent, by: Option<&Actor>) {
    use crate::course::{kinds, person, Event, How, DUOWAVE, NONE};
    let who = by.map(|actor| person(&actor.id)).unwrap_or_else(|| DUOWAVE.to_string());
    let mut data = json!({
        "device": paired.entry,
        "name": paired.name,
        "kind": paired.device,
        "own_home": paired.own_home,
        "via": paired.via,
        "again": paired.again,
    });
    if let Some(id) = paired.person {
        data["person"] = json!(person(id));
    }
    settings.course().write(Event::new(NONE, kinds::DEVICE_PAIRED, who, How::Seen).data(data));
}

// ── The routes: «Подключить снаружи» ──

fn admin(caller: &crate::platform::http::Caller) -> Result<(), ApiError> {
    super::password_admin(caller)
}

/// The view as it is answered: never kept by a browser, as it may carry the key.
fn unkept(view: DialView) -> Response {
    let mut response = crate::platform::http::ok(view).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store"));
    response
}

/// `GET /api/v1/helpers/dial`: the outside name, the key while it waits, the devices that dial.
pub async fn view(
    crate::platform::http::Uses(dial): crate::platform::http::Uses<Arc<DialIn>>,
    caller: crate::platform::http::Caller,
) -> Result<Response, ApiError> {
    admin(&caller)?;
    Ok(unkept(dial.view()))
}

/// The body of `POST /api/v1/helpers/dial/key`: the person the key is for, when the admin picked one («Чей телефон»).
#[derive(Debug, Default, Deserialize)]
pub struct ArmBody {
    #[serde(default)]
    pub person: Option<String>,
}

/// `POST /api/v1/helpers/dial/key`: a new key for `ARMED_FOR`, from home only, for the person the admin picked. The
/// line needs a way to the hub: the outside name a relay gave the home, or an address of the direct entry.
pub async fn arm(
    crate::platform::http::Uses(dial): crate::platform::http::Uses<Arc<DialIn>>,
    caller: crate::platform::http::Caller,
    crate::platform::http::Body(body): crate::platform::http::Body<ArmBody>,
) -> Result<Response, ApiError> {
    admin(&caller)?;
    caller.zone_at_least(crate::platform::http::Zone::Home)?;
    let person = body.person.map(|id| id.trim().to_string()).filter(|id| !id.is_empty());
    if person.as_deref().is_some_and(|id| caller.gate().person(id).is_none()) {
        return Err(ApiError::field("person", crate::tr!(devices::there_is_no_such_person)));
    }
    if dial.outside_name().is_none() && dial.paths().is_empty() {
        return Err(ApiError::conflict(crate::tr!(devices::device_has_nowhere)));
    }
    if dial.pin().is_none() {
        return Err(ApiError::unavailable(crate::tr!(devices::hub_s_outside)));
    }
    dial.arm(caller.actor(), person);
    tracing::info!("dial: a key of «Подключить снаружи» is shown");
    Ok(unkept(dial.view()))
}

/// `DELETE /api/v1/helpers/dial/key`: the key taken back.
pub async fn disarm(
    crate::platform::http::Uses(dial): crate::platform::http::Uses<Arc<DialIn>>,
    caller: crate::platform::http::Caller,
) -> Result<Response, ApiError> {
    admin(&caller)?;
    dial.disarm();
    Ok(unkept(dial.view()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::Role;

    #[test]
    fn only_a_phone_whose_requests_the_hub_takes_is_told_of_the_live_ear() {
        let bound = |device: &str| UpPerson::Bound {
            person: user_principal("u-1", "Маша", Role::Member, None),
            device: device.to_string(),
        };
        assert_eq!(takes(true, &bound("phone")), Some(["ear", "talk"]));
        assert_eq!(takes(false, &bound("phone")), None, "its requests not taken now");
        assert_eq!(takes(true, &bound("mac")), None, "a computer has an ear of its own");
        assert_eq!(takes(true, &UpPerson::Named), None);
        assert_eq!(takes(true, &UpPerson::Nobody), None);
    }
}
