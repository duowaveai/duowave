//! Who is calling and from where — the Rust form of the Node gateway's AccessGuard. Every route is closed unless it
//! says otherwise; a handler takes a `Caller` and asks it, in this order, as the guard did:
//!
//! 1. `caller.zone_at_least(Zone::Home)?` — only from this computer or the home network (a route's @Zone);
//! 2. `caller.signed_in()?` / `caller.permitted(perm)?` — from outside the home only with PANEL_REMOTE, or through the
//!    home's relay with «Внешний пульт» on, then a signed-in person or a key (401), then the right (403). From outside
//!    a person's sign-in counts only after the codes (docs/plans/self-host-stage3.md, 2.6), and through the relay no
//!    key counts.
//!
//! A public route (@Public) asks none of it and may still read `caller.principal()`: who signed the request, when
//! anyone did.
//!
//! A sign-in that cannot be checked (the database failed) is the server's error (500) where a sign-in is required —
//! never a 401, which would make the panel drop its session — and nobody on a public route.
//!
//! A caller is checked against a `Gate`, not the whole gateway: the HTTP layer stands below every module
//! (gateway/layers.json), and the gateway fills the gate in (src/links/http.rs).
use std::any::Any;
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap};

use super::api::ApiError;
use super::state::RouteState;
use super::zone::{client_address, zone_allows, zone_of, Zone};
use crate::core::danger::Place;
use crate::core::events::Actor;
use crate::core::identity::permissions::title_of;
use crate::core::identity::principal::PrincipalKind;
use crate::core::identity::{can, Principal};
use crate::core::origin::{Activator, Origin, PHONE_PREFIX};

/// The header a client names itself and the parts it draws in: `ios/1.0; parts=big,cap,rows` (client/mod.rs). The
/// panel's page sends none.
pub const CLIENT_HEADER: &str = "x-duowave-client";
/// The pill over the windows (panel/src/screens/voice-strip.tsx, `STRIP_CLIENT`).
pub const STRIP_CLIENT: &str = "strip";

/// A request a home sent over the link (src/helpers/link_serve.rs): which client of this computer it is, whether its
/// home key proved it this computer's own home, and who it named. Only the link server inserts it, as an extension —
/// never a header —, and a caller with it is outside the home whatever socket it came by.
#[derive(Clone, Debug)]
pub struct LinkOrigin {
    pub client: String,
    pub own_home: bool,
    pub home: crate::core::helpers::contract::HelperIdentity,
    pub gateway: crate::core::helpers::contract::HelperIdentity,
    /// The link came from this computer's «Сети дома», not through a proxy (docs/plans/self-host.md, 2.1): the
    /// things at hand go to such a home (owner 20.11, 6). Still outside the home for everything else.
    pub near: bool,
}

impl LinkOrigin {
    /// The principal of its requests: a key that grants only the computer's help (`home.models`), named by the home
    /// and the gateway.
    fn principal(&self) -> Principal {
        let name = match (self.home.name.trim(), self.gateway.name.trim()) {
            ("", "") => self.client.clone(),
            (home, "") => home.to_string(),
            ("", gateway) => gateway.to_string(),
            (home, gateway) => format!("{home} · {gateway}"),
        };
        Principal {
            kind: PrincipalKind::ApiKey,
            id: format!("link-{}", self.client),
            name,
            role: None,
            grants: vec![crate::core::identity::permissions::HOME_MODELS.to_string()],
            denies: Vec::new(),
        }
    }
}

/// A request that came through the home's relay, in a pipe (docs/plans/self-host-stage3.md, 2.3): the relay's entry,
/// the client's address as the relay saw it, whether the relay ended the client's TLS (`edge`, a browser) or the hub
/// did (our app), and the home's outside names the relay told. Only the outside listener inserts it, as an extension —
/// never a header —, and a caller with it is outside the home before anything else: no socket, no forwarding header,
/// no pair's key counts for it.
#[derive(Clone, Debug)]
pub struct RelayOrigin {
    pub entry: String,
    pub from: Option<SocketAddr>,
    pub edge: bool,
    pub names: Arc<Vec<String>>,
}

impl RelayOrigin {
    /// Where its sign-in failures are counted: the client's address behind the relay.
    pub fn source(&self) -> String {
        match self.from {
            Some(from) => format!("relay:{}", from.ip()),
            None => "relay:unknown".into(),
        }
    }

    /// The Host a request through the relay may name: one of the home's outside names, nothing else (421 otherwise).
    pub fn allows(&self, host_header: Option<&str>) -> bool {
        let Some(host) = host_header else { return false };
        let host = host.trim().to_ascii_lowercase();
        let name = match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => name,
            _ => host.as_str(),
        };
        let name = name.strip_suffix('.').unwrap_or(name);
        self.names.iter().any(|known| known == name)
    }
}

/// What a `Caller` asks of the gateway around it — who signed and from where — and nothing else.
pub trait Gate: Send + Sync + 'static {
    /// The networks besides this computer's that count as home: DEBUG_API_ALLOW and «Сети дома»
    /// (operations/networks.rs, `HomeNetworks`).
    fn home_networks(&self) -> Arc<Vec<String>>;
    /// A peer that is never at home, whatever network it is in: the built-in agent's container
    /// (AGENT_MACHINE=container, docs/plans/self-host.md, stage 1). Its network is a private one, and the agent must
    /// not reach the panel as the home does.
    fn never_home(&self, _peer: std::net::IpAddr) -> bool {
        false
    }
    /// Whether the panel answers from outside the home (PANEL_REMOTE).
    fn panel_remote(&self) -> bool;
    /// The pair's key, when this gateway has a pair (src/placement).
    fn peer_key(&self) -> Option<&str>;
    /// Whether the home knows a person by this id.
    fn knows_person(&self, id: &str) -> bool;
    /// A person of the home by id, as their own sign-in names them now: their name, their role and their rights. None
    /// when the home does not know them or they are switched off. The default, for a gate without people (a test's):
    /// none.
    fn person(&self, _id: &str) -> Option<Principal> {
        None
    }
    /// Who signed with this `Authorization`: nobody, somebody, or a check that failed (src/access).
    fn authenticate(&self, authorization: Option<&str>) -> Result<Option<Principal>, ApiError>;
    /// Who signed a request from outside the home (docs/plans/self-host-stage3.md, 2.6 and question 6): a person's
    /// token only when it was given after the codes (scope `o`), a key only when `keys` (never through the relay: a
    /// key has no second factor). The default, for a gate without codes (a test's), is `authenticate` without keys.
    fn authenticate_outside(&self, authorization: Option<&str>, keys: bool) -> Result<Option<Principal>, ApiError> {
        let principal = self.authenticate(authorization)?;
        Ok(principal.filter(|principal| keys || principal.kind != PrincipalKind::ApiKey))
    }
    /// Whether the panel answers through the home's relay («Внешний пульт», 2.5).
    fn outside_panel(&self) -> bool {
        false
    }
    /// The gateway itself, for the modules that still take it whole (`crate::app::CallerApp`).
    fn as_any(&self) -> &dyn Any;
}

/// A request a helper at home sent this gateway over its link — its own request, `up` (src/helpers/link.rs; stage 7 of
/// docs/plans/home-setup-flow.md): its entry, and the person at the helper as its pass names them (`up_origin`), or the
/// person the hub bound a dialing device to (`bound_origin`, a phone). Only the link's
/// `up` inserts it, as an extension — never a header —; a caller with it is that person alone, whatever the request
/// carries, and never this computer. `near`: its link came from the home (the hub dialed it there); a device that
/// dialed in through the relay (docs/plans/self-host-stage3.md, 2.7) is outside, for every «only from home» rule.
/// `phone`: the device is a phone the hub bound to its person — at home too, never a screen of the home's for a
/// dangerous «да» (docs/plans/self-host.md, stage 1: «a phone and the strip never»).
#[derive(Clone, Debug)]
pub struct UpOrigin {
    pub entry: String,
    pub principal: Principal,
    pub near: bool,
    pub phone: bool,
}

/// The origin of a helper's own request (`up`) of the entry `entry`: the person its frame names, as a pass names them
/// (`person_principal`) — their role there (an unknown one is a guest's: never above an admin), their name, their id
/// when this home knows it. None when it names nobody (no role): such a request is refused, never let in as the helper
/// or as a key.
pub fn up_origin(gate: &dyn Gate, entry: &str, person: &serde_json::Value, near: bool) -> Option<UpOrigin> {
    let field = |name: &str| person.get(name).and_then(serde_json::Value::as_str);
    let role = field("role").map(str::trim).filter(|role| !role.is_empty())?;
    let principal = person_principal(gate, field("name"), Some(role), field("id"));
    Some(UpOrigin { entry: entry.to_string(), principal, near, phone: false })
}

/// The origin of the own request of a device the hub bound to a person (a phone, docs/plans/self-host-phone-spec.md,
/// 10.1): that person as the home knows them now (`Gate::person`), whatever the request names. The hub's records name
/// them with the device: «Телефон (Маша)», as a Турбо's people are «Турбо (Маша)».
pub fn bound_origin(entry: &str, person: Principal, device: &str, near: bool) -> UpOrigin {
    let name: String = person.name.chars().filter(|c| !c.is_control()).take(40).collect();
    let word = if device == "phone" { "Телефон" } else { "Турбо" };
    let principal = Principal { name: format!("{word} ({})", name.trim()), ..person };
    UpOrigin { entry: entry.to_string(), principal, near, phone: device == "phone" }
}

pub struct Caller {
    gate: Arc<dyn Gate>,
    pub zone: Zone,
    /// The address sign-in failures are counted by.
    pub source: String,
    /// The socket's address.
    pub peer: Option<SocketAddr>,
    pub headers: HeaderMap,
    authorization: Option<String>,
    /// A home's request over the link.
    link: Option<LinkOrigin>,
    /// A helper's own request over its link (`up`).
    up: Option<UpOrigin>,
    /// A request through the home's relay.
    relay: Option<RelayOrigin>,
    /// Who signed, checked once: nobody, somebody, or a check that failed.
    principal: OnceLock<Result<Option<Principal>, ApiError>>,
}

impl<S: RouteState> FromRequestParts<S> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let gate = super::state::GateOf::gate(state);
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
        let link = parts.extensions.get::<LinkOrigin>().cloned();
        let up = parts.extensions.get::<UpOrigin>().cloned();
        let relay = parts.extensions.get::<RelayOrigin>().cloned();
        // Through the relay, or a home over the link: outside, whatever socket it came by (a proxy on this computer). A
        // helper's own request is at home when its link came from the home — its door lets in only a helper at home,
        // whose pass serves only its home network —, outside when the device dialed in through the relay.
        let zone = if relay.is_some() || link.is_some() {
            Zone::Remote
        } else if let Some(up) = &up {
            if up.near {
                Zone::Home
            } else {
                Zone::Remote
            }
        } else if peer.is_some_and(|peer| gate.never_home(peer.ip())) {
            Zone::Remote
        } else {
            zone_of(&parts.headers, peer, &gate.home_networks())
        };
        let authorization =
            || parts.headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).map(str::to_string);
        // A helper's own request has no socket of its own here: it counts by its entry, and no key it carries counts.
        // Through the relay: by the client's address behind it, never a forwarding header (the client writes them).
        let (source, peer, authorization) = match (&up, &relay) {
            (_, Some(relay)) => (relay.source(), None, authorization()),
            (Some(up), None) => (format!("up:{}", up.entry), None, None),
            (None, None) => (client_address(&parts.headers, peer), peer, authorization()),
        };
        let up = up.filter(|_| relay.is_none());
        Ok(Caller {
            gate,
            zone,
            source,
            peer,
            headers: parts.headers.clone(),
            authorization,
            link,
            up,
            relay,
            principal: OnceLock::new(),
        })
    }
}

/// The person a pass names — the computer's to a station with the pair's key, or a helper's own request over its link
/// (`up`) —: `helper_principal`, by their id only when this home knows it.
fn person_principal(gate: &dyn Gate, person: Option<&str>, role: Option<&str>, id: Option<&str>) -> Principal {
    let known = id.map(str::trim).filter(|id| {
        !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_graphic()) && gate.knows_person(id)
    });
    helper_principal(person, role, known)
}

/// «Помощник» — the computer's gateway with the pair's key, named with the person at the computer when the pass says
/// who it is. Its rights are that person's role's, as the pass says it (`HELPER_ROLE`; an unknown one is the least, a
/// guest); without a role — the computer's own calls, which ask with the key itself — a member's, never an admin's.
fn helper_principal(person: Option<&str>, role: Option<&str>, id: Option<&str>) -> Principal {
    use crate::core::identity::roles::{normalize_role, Role};
    let person: String = person.unwrap_or("").chars().filter(|c| !c.is_control()).take(40).collect();
    let name =
        if person.trim().is_empty() { "Турбо".to_string() } else { format!("Турбо ({})", person.trim()) };
    let role = role.map(|role| normalize_role(role.trim())).unwrap_or(Role::Member);
    Principal {
        kind: PrincipalKind::User,
        // The person by their id in the home when the pass names one the home knows (docs/plans/home-and-devices.md,
        // stage 2): their desk and panel memory are theirs on every device; else the one shared row of the computer.
        id: id.map(str::to_string).unwrap_or_else(|| "helper".into()),
        name,
        role: Some(role),
        grants: role.info().grants,
        denies: Vec::new(),
    }
}

impl Caller {
    /// The networks that count as home now (DEBUG_API_ALLOW and «Сети дома»): for a check by the socket alone.
    pub fn home_networks(&self) -> Arc<Vec<String>> {
        self.gate.home_networks()
    }

    /// A caller for a test or a tool: from this computer, signed by `principal`.
    pub fn local(gate: Arc<dyn Gate>, principal: Option<Principal>) -> Caller {
        let cell = OnceLock::new();
        let _ = cell.set(Ok(principal));
        Caller {
            gate,
            zone: Zone::Local,
            source: "127.0.0.1".into(),
            peer: None,
            headers: HeaderMap::new(),
            authorization: None,
            link: None,
            up: None,
            relay: None,
            principal: cell,
        }
    }

    /// The same for a device's own request over its line (`up`): at home when its line came from the home.
    pub fn over_line(gate: Arc<dyn Gate>, origin: UpOrigin) -> Caller {
        let mut caller = Caller::local(gate, Some(origin.principal.clone()));
        caller.zone = if origin.near { Zone::Home } else { Zone::Remote };
        caller.up = Some(origin);
        caller
    }

    /// The home that sent this request over the link, when one did.
    pub fn link(&self) -> Option<&LinkOrigin> {
        self.link.as_ref()
    }

    /// The relay this request came through, when it did.
    pub fn relay(&self) -> Option<&RelayOrigin> {
        self.relay.as_ref()
    }

    /// The request is a phone's own, the phone the hub bound to its person (`bound_origin`): at home or outside it.
    pub fn phone(&self) -> bool {
        self.up.as_ref().is_some_and(|up| up.phone)
    }

    /// The phone whose own request this is, as the talk names a device (`core::origin::PHONE_PREFIX`).
    pub fn phone_device(&self) -> Option<String> {
        self.up.as_ref().filter(|up| up.phone).map(|up| format!("{PHONE_PREFIX}{}", up.entry))
    }

    /// The hub's entry of the device whose own request this is (`up`): a Турбо's, a phone's. None for anyone else.
    pub fn own_entry(&self) -> Option<&str> {
        self.up.as_ref().map(|up| up.entry.as_str())
    }

    /// The client this request names itself (`CLIENT_HEADER`): `ios`, `android`, `strip`. None: the panel's page.
    pub fn client(&self) -> Option<String> {
        let value = self.headers.get(CLIENT_HEADER)?.to_str().unwrap_or("unknown");
        let name = value.split([';', '/']).next().unwrap_or_default().trim().to_lowercase();
        Some(if name.is_empty() { "unknown".into() } else { name })
    }

    /// Where a tap or typed words of this caller come from, for a dangerous «да» (docs/plans/dangerous-yes.md,
    /// `core::danger::counts`): the one spot that says it. A person signed in, at one of their own screens; a key, an
    /// agent, an app and any other client on a phone's line (the round ear, a watch) are nobody.
    pub fn place(&self) -> Place {
        if self.principal().is_none_or(|principal| principal.kind != PrincipalKind::User) {
            return Place::Nobody;
        }
        match (self.phone(), self.client().as_deref()) {
            (true, None) => Place::PhonePage,
            (true, Some("ios" | "android")) => Place::Phone { unlocked: false },
            (false, None | Some(STRIP_CLIENT)) if self.zone == Zone::Remote => Place::Outside,
            (false, None | Some(STRIP_CLIENT)) => Place::Window,
            _ => Place::Nobody,
        }
    }

    /// The same for a tap that says the phone was unlocked for it (docs/plans/phone-yes.md): only the phone's own app
    /// may say so.
    pub fn place_unlocked(&self, unlocked: bool) -> Place {
        match self.place() {
            Place::Phone { .. } => Place::Phone { unlocked },
            place => place,
        }
    }

    /// A text typed or a button pressed by this caller: who, with their role (a system's question takes only the admin's
    /// answer, docs/plans/work-systems.md, D3), at home or outside it, on a phone or not.
    pub fn typed(&self) -> Origin {
        let origin = Origin::computer(Activator::Text)
            .at_home(self.zone != Zone::Remote)
            .from_place(self.place())
            .on_phone(self.phone());
        match self.principal() {
            Some(principal) => origin.of(principal),
            None => origin,
        }
    }

    /// What decides over the home's safety is changed only by the person at one of its own screens: at home, and never
    /// over a phone's line, where nobody sees who holds it.
    pub fn at_home_window(&self) -> Result<(), ApiError> {
        self.zone_at_least(Zone::Home)?;
        if self.phone() {
            return Err(ApiError::forbidden(crate::tr!(placement::only_in_window)));
        }
        Ok(())
    }

    /// The panel answers this caller's sign-in: at home always; from outside through the relay while «Внешний пульт»
    /// is on, otherwise while PANEL_REMOTE is. The refusal says which.
    pub fn outside_door(&self) -> Result<(), ApiError> {
        if self.relay.is_some() {
            if !self.gate.outside_panel() {
                return Err(ApiError::forbidden(crate::tr!(services::remote_panel_is)));
            }
            return Ok(());
        }
        // A paired device's own request (`up`) from outside is let in as that device, not through «Внешний пульт».
        if self.zone == Zone::Remote && !self.gate.panel_remote() && self.link.is_none() && self.up.is_none() {
            return Err(ApiError::forbidden(crate::tr!(placement::panel_away_from)));
        }
        Ok(())
    }

    /// Only from this computer (`Local`) or the home network too (`Home`).
    pub fn zone_at_least(&self, required: Zone) -> Result<(), ApiError> {
        if zone_allows(required, self.zone) {
            return Ok(());
        }
        Err(ApiError::forbidden(if required == Zone::Local {
            crate::tr!(placement::only_from_this)
        } else {
            crate::tr!(placement::only_from_home)
        }))
    }

    /// Who signed the request, when anyone did (a token or a key), whatever the route. A check that failed reads as
    /// nobody here.
    pub fn principal(&self) -> Option<&Principal> {
        self.checked().as_ref().ok().and_then(Option::as_ref)
    }

    fn checked(&self) -> &Result<Option<Principal>, ApiError> {
        self.principal.get_or_init(|| {
            // A home over the link: the link's own principal, whatever the request carries.
            if let Some(link) = &self.link {
                return Ok(Some(link.principal()));
            }
            // A helper at home asking for its person (`up`): that person, as its pass names them.
            if let Some(up) = &self.up {
                return Ok(Some(up.principal.clone()));
            }
            // From outside: a person's sign-in after the codes only; through the relay, no key.
            if self.zone == Zone::Remote {
                return self.gate.authenticate_outside(self.authorization.as_deref(), self.relay.is_none());
            }
            // The pair's key from the home network: the helper — the computer's gateway passing its panel's requests
            // to this station (src/placement/proxy.rs) — acts here with the rights of the role of who is at the
            // computer, under their name. Both headers count only beside the key. A name comes as UTF-8 («Мама»).
            if crate::platform::http::peer::from_peer(self, self.gate.peer_key()) {
                let header =
                    |name: &str| self.headers.get(name).and_then(|value| std::str::from_utf8(value.as_bytes()).ok());
                return Ok(Some(person_principal(
                    &*self.gate,
                    header(crate::platform::http::peer::HELPER_PERSON),
                    header(crate::platform::http::peer::HELPER_ROLE),
                    header(crate::platform::http::peer::HELPER_PERSON_ID),
                )));
            }
            self.gate.authenticate(self.authorization.as_deref())
        })
    }

    /// A signed-in person or a key; from outside the home only when the owner opened it (PANEL_REMOTE, or «Пульт
    /// снаружи» through the relay) — a home over the link aside, which reaches only `/home/v1`, and a paired device that
    /// dialed in (its `up`, as the person it names). A sign-in that could not be checked is the server's error, not «sign
    /// in again».
    pub fn signed_in(&self) -> Result<&Principal, ApiError> {
        self.outside_door()?;
        match self.checked() {
            Ok(Some(principal)) => Ok(principal),
            Ok(None) => Err(ApiError::unauthorized(crate::tr!(placement::sign_in_is))),
            Err(error) => Err(error.clone()),
        }
    }

    /// Signed in and holding the right.
    pub fn permitted(&self, permission: &str) -> Result<&Principal, ApiError> {
        let principal = self.signed_in()?;
        if !can(Some(principal), permission) {
            return Err(ApiError::forbidden(crate::tr!(
                placement::no_right_right,
                right = title_of(permission).to_lowercase()
            )));
        }
        Ok(principal)
    }

    /// The signed-in principal as the events' actor.
    pub fn actor(&self) -> Option<Actor> {
        self.principal().map(Actor::from)
    }

    /// The gate this caller was checked against.
    pub fn gate(&self) -> &Arc<dyn Gate> {
        &self.gate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::roles::Role;

    /// The gateway around the caller: nobody is read from a key.
    struct Gateless;

    impl Gate for Gateless {
        fn home_networks(&self) -> Arc<Vec<String>> {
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
        fn authenticate(&self, _authorization: Option<&str>) -> Result<Option<Principal>, ApiError> {
            Ok(None)
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// A device's own request (`up`) as the link gives it.
    fn device(origin: UpOrigin) -> Caller {
        Caller::over_line(Arc::new(Gateless), origin)
    }

    /// Where a dangerous «да» comes from (docs/plans/dangerous-yes.md): a phone's app is a phone wherever it is, the
    /// panel's page in it is not, the round ear and a watch are nobody; a Турбо's window at home is the home's, and the
    /// same outside is outside.
    #[test]
    fn a_caller_says_where_its_yes_comes_from() {
        let person = user_principal("u1", "Администратор", Role::Admin, None);
        let named = |mut caller: Caller, client: Option<&str>| {
            if let Some(client) = client {
                caller.headers.insert(CLIENT_HEADER, client.parse().unwrap());
            }
            caller
        };
        let phone = |near, client| named(device(bound_origin("dial-1", person.clone(), "phone", near)), client);
        let app = phone(true, Some("ios/1.4; parts=big,rows; lines=result"));
        assert_eq!((app.own_entry(), app.phone_device().as_deref()), (Some("dial-1"), Some("phone:dial-1")));
        assert_eq!(app.principal().map(|principal| principal.name.as_str()), Some("Телефон (Администратор)"));
        for near in [true, false] {
            for client in ["ios/1.4; parts=big", "Android/2"] {
                let app = phone(near, Some(client));
                assert_eq!(app.place(), Place::Phone { unlocked: false }, "{client}");
                assert_eq!(app.place_unlocked(true), Place::Phone { unlocked: true });
            }
            assert_eq!(phone(near, None).place_unlocked(true), Place::PhonePage, "a page cannot ask for a face");
            for client in ["ear/1", "watchos/11", "wearos/5", "strip", ""] {
                assert_eq!(phone(near, Some(client)).place_unlocked(true), Place::Nobody, "{client}");
            }
            assert!(phone(near, None).at_home_window().is_err());
        }
        let turbo = |near, client| named(device(bound_origin("dial-2", person.clone(), "turbo", near)), client);
        assert_eq!((turbo(true, None).place(), turbo(false, None).place()), (Place::Window, Place::Outside));
        assert!(turbo(true, None).at_home_window().is_ok() && turbo(false, None).at_home_window().is_err());
        assert_eq!(turbo(true, Some("ios/1.4")).place(), Place::Nobody, "the app's name off a phone's line");
        let here = || Caller::local(Arc::new(Gateless), Some(person.clone()));
        assert_eq!((here().place(), named(here(), Some("strip/1; parts=big")).place()), (Place::Window, Place::Window));
        assert!(here().own_entry().is_none() && !here().phone() && here().at_home_window().is_ok());
        assert_eq!(Caller::local(Arc::new(Gateless), None).place(), Place::Nobody);
        let key = Principal { kind: PrincipalKind::ApiKey, ..person.clone() };
        assert_eq!(Caller::local(Arc::new(Gateless), Some(key)).place(), Place::Nobody, "a key is not a person");
    }

    /// The phones' check of 30.12: a task given on a phone was signed «Компьютер» in the chat. Whatever comes over a
    /// phone's own line is a phone's, its app's and its page's alike; the screen it is typed on stays one for the home.
    #[test]
    fn what_is_typed_over_a_phones_line_is_a_phones() {
        let person = user_principal("u1", "Администратор", Role::Admin, None);
        let typed = |kind: &str, near: bool| device(bound_origin("dial-1", person.clone(), kind, near)).typed();
        let of_phone = typed("phone", false);
        assert!(of_phone.phone && !of_phone.home && typed("phone", true).home);
        assert_eq!((of_phone.role, of_phone.place), (Some(Role::Admin), Place::PhonePage));
        let of_turbo = typed("turbo", true);
        let here = Caller::local(Arc::new(Gateless), Some(person.clone())).typed();
        assert!(!of_turbo.phone && !here.phone);
        assert_eq!((of_phone.device, of_turbo.device), (here.device.clone(), here.device));
    }
}
