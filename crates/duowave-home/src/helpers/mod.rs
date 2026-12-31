//! Helpers (docs/plans/home-and-helpers.md, block 1): the muscles a gateway leans on — the computer at home now, one's
//! own server and the DuoWave cloud later — for the heavy work and the big storage. A helper has no memory, people,
//! characters or settings of its own: it gives abilities (hearing, voice, a model, …) by one contract, the same for
//! every helper.
//!
//! The household keeps them in one ordered list (the setting `helpers`, which travels with the settings package, and
//! each helper's key `helper:<id>:key`), and each ability goes to the first helper on the list that is switched on,
//! answers, declares it, is ready and is not kept from it — the hearing goes down the list within one request. The
//! regulator «Что может уходить из дома» (the setting `away`) is one rule per helper: a helper outside the home that it
//! keeps out gives nothing and is never looked at; a helper at home is never kept out. It also governs this gateway's
//! own cloud roads (the .env's cloud hearing, a cloud voice). A gateway knows itself in a list by the id its contract
//! names (`helperId`), and the same helper reached by two entries answers once.
//!
//! - contract.rs — the abilities, the contract's versions, and a helper's `/home/v1/status` read as one.
//! - remote.rs — a helper of the list as this gateway reaches it: the look at its status every 15 s, its bot's
//!   contacts, its clients for hearing and voice.
//! - door.rs — the pair's door: the entry `home-computer` as the install's .env and the computer's routes
//!   (`/api/v1/home-server*`) set it.
//! - models.rs — the helpers with a model, as «Мозг» reads them.
//! - builtin (crates/duowave-pc) — the built-in helper: the computer's heavy part behind the same contract, which
//!   `/home/v1` answers through and a computer that is not in the station role takes its own parts from.
//! - now.rs — «Где сейчас»: who gives each ability now, and why not the first.
//! - computer.rs — a computer's models, voice and update changed from the hub, and what waits while it sleeps.
//! - choices — everybody who can hear or speak for the home in one list, and one press that chooses.
//! - registry.rs — what works where (core/availability.rs) as the helpers give it.
//! - routes.rs — `/api/v1/helpers*`.
//! - link.rs — the link a gateway opens to its helper: pairing, the pinned TLS, frames, the bridge (stage 7).
//! - link_serve, clients (crates/duowave-pc) — the helper's side of the link and «Помогаю».
//! - wake.rs — waking a sleeping Турбо over the home network (docs/plans/turbo-devices.md).

/// This machine's network adapters.
pub mod adapters;
/// Who recognises the speech and who speaks for the home, by a person's choice (docs/plans/hub-and-devices.md, stage 5).
mod charge;
/// One list of all who can hear and speak, for the phones and for the panel's search (docs/plans/phone-live-voice.md).
pub mod choices;
/// A computer of the home led from its hub: its models, its voice, its update (docs/plans/hub-and-devices.md, stage 4).
pub mod computer;
/// A station hub's port for the devices that dial it.
pub mod device_port;
/// The devices that dial the hub, a phone first: pairing and the later calls.
pub mod dial_in;
/// The devices' direct entry: where it is reached, whether a call is at home.
pub mod direct;
pub mod door;
/// The house's voice: the computer's own or a Turbo's (was models/home_voice.rs).
pub mod home_voice;
pub mod link;
/// The link port's own parts: the certificate, the listener, the throttle.
pub mod link_port;
pub mod models;
pub mod now;
pub mod pipes;
pub mod registry;
pub mod remote;
/// A Турбо's work systems on the hub (docs/plans/work-systems.md, stage 9).
pub mod remote_systems;
/// A Турбо's works in folders led from the hub (docs/plans/self-host.md, stage 2, 2.2).
pub mod remote_works;
pub mod routes;
pub mod wake;

/// The words of a helper the floors below share (core/helpers): its kind, how far its road goes, the regulator, an
/// entry of the setting `helpers`, the contract of `/home/v1` and the reasons «Свой» gives way.
pub use crate::core::helpers::{
    abilities_lenient, contract, parse_helpers, sorted, valid_id, Away, DialMark, HelperKind, HelperSetting,
    HelperState, Reach, AWAY, BACK, BY_CLOUD, BY_YANDEX, DUOWAVE_BACK, FOR_DUOWAVE, GIVEN, HEARING_NOT_READY, NAME_MAX,
    NO_HEARING, NO_VOICE, RESERVED, SHUT, VOICE_NOT_READY,
};

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use self::contract::{Abilities, Ability, AbilityState, Contract, HelperIdentity, HelperStatus, PanelDetails};
use self::link::{LinkNews, LinkState, LinkTiming, Paired};
use self::remote::RemoteHelper;
use crate::config::Config;
use crate::core::availability::HomeServer;
use crate::core::build::Profile;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::core::identity::home::{clean_name, Identity};
use crate::core::identity::Principal;
use crate::core::notices::AdminNotices;
use crate::ear::mode::ModeService;
use crate::operations::networks::is_local_url;
use crate::platform::http::ApiError;
use crate::secrets::{SecretMask, SecretsService};
use crate::settings::definitions::{
    HelperPin, PanelMode, AWAY as AWAY_SETTING, HELPERS, HELPERS_CHOSEN, HELPER_PINS, OUTSIDE_PANEL,
};
use crate::settings::SettingsService;
use crate::speech::asr::speech_recognizer::SpeechRecognizer;
use crate::speech::tts::own_speech::OwnSpeech;

/// What the helpers' sheet and «Где сейчас» work with: the helpers, who this gateway and its home are, the secrets (a
/// pairing's key), the brain and the configuration (the model's road), the modes, the placement, the voice, and
/// whether this computer's own Telegram bot is on (src/calls, a floor above: asked through the gateway). The gateway
/// makes it (src/links/http.rs).
#[derive(Clone)]
pub struct Parts {
    pub helpers: Arc<Helpers>,
    pub identity: Arc<crate::core::identity::home::Identity>,
    pub secrets: Arc<crate::secrets::SecretsService>,
    pub brain: Arc<crate::dialog::brain::BrainService>,
    pub config: Arc<crate::config::Config>,
    pub modes: Arc<crate::ear::mode::ModeService>,
    pub placement: Arc<crate::placement::PlacementService>,
    pub voice: Arc<crate::speech::VoiceService>,
    pub own_bot: OwnBot,
    /// The models and voices of this computer; none on a speaker.
    pub own_models: Option<Arc<dyn choices::OwnModels>>,
    pub stations: Arc<crate::stations::StationsService>,
}

/// Whether this computer's own Telegram bot is on (none on the station).
pub type OwnBot = Arc<dyn Fn() -> bool + Send + Sync>;

crate::route_needs!(
    Parts,
    Arc<Helpers>,
    Arc<crate::core::identity::home::Identity>,
    Arc<crate::settings::SettingsService>,
    crate::core::events::EventBus,
    Arc<crate::oauth::OAuthService>,
    home_voice::HomeVoice,
);

/// The longest name kept of a home, a gateway or a device.
const NAME_KEPT: usize = 60;

/// A name as kept: cleaned, at most 60 characters.
pub fn kept_name(name: &str) -> String {
    clean_name(name).chars().take(NAME_KEPT).collect()
}

/// An administrator signed in by password: a connection key — and whatever pairs with one — is no one else's.
pub fn password_admin(caller: &crate::platform::http::Caller) -> Result<(), ApiError> {
    let principal = caller.permitted(crate::core::identity::permissions::USERS_MANAGE)?;
    if principal.kind != crate::core::identity::PrincipalKind::User
        || principal.role != Some(crate::core::identity::Role::Admin)
        || principal.id == "helper"
    {
        return Err(ApiError::forbidden(crate::tr!(placement::connection_key_is_shown)));
    }
    Ok(())
}

/// A phone's entry: the device said so at its pairing (its dial mark, docs/plans/self-host-phone-spec.md). Its kind
/// in the home's list is `phone`, not a computer (home/devices.rs).
pub fn phone_entry(entry: &HelperSetting) -> bool {
    entry.dial.as_ref().is_some_and(phone)
}

pub fn phone(mark: &DialMark) -> bool {
    mark.device == "phone"
}

/// How far an entry's road goes: the larger of its kind's reach and its address's (a home address — home, any other —
/// mine). An outside address is never «дома», whatever kind was given, and neither is a device that dials in through
/// the home's relay (docs/plans/self-host-stage3.md, 2.7): it has no address, and its road leaves the home.
pub fn reach_of(entry: &HelperSetting) -> Reach {
    let address = if entry.dial.is_none() && is_local_url(Some(&entry.url)) { Reach::Home } else { Reach::Mine };
    entry.kind.reach().max(address)
}

/// The pair's door: the entry the old «Домашний сервер» became (legacy.rs), each gateway's own (it never travels).
pub const HOME_COMPUTER: &str = "home-computer";

/// Whether a home computer's name is still the default one, in any language it was written in: «Компьютер дома» is
/// the source, its English is what a gateway without the household's language wrote (item 48).
fn default_name(name: &str) -> bool {
    let name = name.trim();
    name == "Компьютер дома" || name == "Home computer" || name == crate::tr!(placement::home_computer)
}
/// The built-in helper's id (builtin.rs): its row in the list as the panel sees it, its model servers in «Мозг» and
/// its roads in «Где сейчас».
pub const SELF: &str = "self";
/// How often each helper is looked at.
pub const CHECK_EVERY: Duration = Duration::from_secs(15);
/// Looks in a row without an answer before a helper counts as away (~30 s).
pub const DOWN_AFTER: u32 = 2;
/// How long the helpers answer before «Свой» comes back by itself.
pub const RETURN_AFTER: Duration = Duration::from_secs(60);
/// Reasons of a switch out of «Свой» for a part not given (and the old ones a station may still have stored): «Свой»
/// comes back saying `GIVEN`.
const FOR_A_PART: [&str; 6] =
    [NO_HEARING, NO_VOICE, HEARING_NOT_READY, VOICE_NOT_READY, "слух компьютера выключен", "голос компьютера выключен"];

/// The secret a helper's key lives under.
/// A short tag of a helper's address, as the station's health shows it instead of the address: the computer compares
/// it with its own address's tag.
pub fn url_tag(url: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(url.trim().trim_end_matches('/').as_bytes()))[..12].to_string()
}

pub fn key_secret(id: &str) -> String {
    format!("helper:{id}:key")
}

/// Who gives an ability: this gateway's own parts (the built-in helper, stage 6), or a helper of the list.
#[derive(Clone)]
pub enum Giver {
    Itself,
    Helper(Arc<RemoteHelper>),
}

impl Giver {
    /// The same giver: itself, or the same entry.
    fn same(&self, other: &Giver) -> bool {
        match (self, other) {
            (Giver::Itself, Giver::Itself) => true,
            (Giver::Helper(one), Giver::Helper(other)) => one.id() == other.id(),
            _ => false,
        }
    }
}

/// This gateway's own parts seen as a helper — the built-in helper of a computer that is not in the station role
/// (stage 6). Taken without the network.
pub trait OwnParts: Send + Sync {
    /// What it gives other gateways (ready flags as they see them).
    fn contract(&self) -> Contract;
    /// Whether this gateway takes the ability from itself now: the part is there (a loading engine counts).
    fn gives_here(&self, ability: Ability) -> bool;
    fn recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>>;
    fn speech(&self) -> Option<Arc<OwnSpeech>>;
    /// This computer's own model servers among «Мозг»'s rows, each with whether it answered the last look.
    fn models(&self) -> Vec<OwnModel>;
    /// An entry's address is this gateway itself (its port on loopback or one of its home addresses).
    fn is_me(&self, url: &str) -> bool;
    /// The server of a part it gives here — its recognition, its voice — was found closed at the last look: still
    /// tried first here, but «Где сейчас» names the road that answers and says why.
    fn silent(&self, _ability: Ability) -> bool {
        false
    }
    /// Its own parts looked at, on the helpers' tick (never its own /home/v1).
    fn check(&self) -> BoxFuture<'_, ()>;
}

/// A model server of this computer among «Мозг»'s rows (stage 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnModel {
    pub provider: String,
    pub base_url: String,
    /// It answered the last look; None — not looked at yet.
    pub up: Option<bool>,
}

/// Where this gateway's in-process clients reach a linked helper (stage 7): the port it really listens on and the
/// bridge's per-start token. Made by `Helpers::new`; never stored, never sent.
pub struct Local {
    port: AtomicU16,
    token: String,
}

impl Local {
    pub fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    pub fn token(&self) -> &str {
        &self.token
    }
}

/// A new helper, as the panel adds it (`POST /api/v1/helpers`).
#[derive(Debug, Clone, Default)]
pub struct AddInput {
    pub url: String,
    pub key: String,
    pub name: Option<String>,
    pub kind: Option<HelperKind>,
    pub without: Vec<Ability>,
    /// «Подключить заново» (stage 7): the entry a new pairing replaces.
    pub replace: Option<String>,
}

/// A change of an entry (`PUT /api/v1/helpers/{id}`): what is not given stays.
#[derive(Debug, Clone, Default)]
pub struct Change {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub without: Option<Vec<Ability>>,
}

/// The pair's door, in the old names (`/api/v1/home-server*`, legacy.rs).
#[derive(Debug, Clone, Default)]
pub struct DoorInput {
    pub url: Option<String>,
    pub key: Option<String>,
    pub enabled: Option<bool>,
    /// "asr", "tts", "llm", "messages".
    pub without: Option<Vec<String>>,
    /// The computer that calls, as it names itself (0.18.2): its own entry is the one written, so a home keeps a Turbo
    /// per computer (door.rs, `door_target`). None — an older computer: the door `home-computer`, as before.
    pub helper: Option<DoorHelper>,
}

/// A computer at the door: its own id (`gateway_self`, the id its contract names) and the name people see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorHelper {
    pub id: String,
    pub name: Option<String>,
}

/// The list, the regulator, the linked helpers' pins and the devices chosen for abilities as last read: no choice of
/// road reads the settings table.
#[derive(Debug, Default)]
pub struct Snapshot {
    list: Vec<HelperSetting>,
    away: Away,
    pins: BTreeMap<String, HelperPin>,
    /// «Где работает»: an ability's name → the device chosen for it (an entry's id, or `self`).
    chosen: BTreeMap<String, String>,
}

/// The abilities a device may be chosen for («Где работает», docs/plans/one-interface.md, stage 10).
pub const CHOSEN_ABILITIES: [Ability; 3] = [Ability::Hearing, Ability::Voice, Ability::Model];

/// The helpers together, for the registry and «Свой»: undecided until the first decided look.
#[derive(Debug, Default)]
struct Aggregate {
    state: Option<HomeServer>,
    up_since: Option<Instant>,
}

/// The helpers: the list and the choice of road, the looks, the regulator, «Свой» on the station.
pub struct Helpers {
    config: Arc<Config>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    profile: Profile,
    identity: Arc<Identity>,
    snapshot: RwLock<Arc<Snapshot>>,
    /// Each entry as this gateway reaches it, by its id: made again when its address or key changes.
    remotes: Mutex<BTreeMap<String, Arc<RemoteHelper>>>,
    /// Every read-modify-write of the list or the regulator, and the snapshot that follows them.
    writing: Mutex<()>,
    modes: OnceLock<Arc<ModeService>>,
    /// The station's cloud hearing and voice as its panel sets them (src/speech/cloud_speech.rs).
    cloud: OnceLock<Arc<crate::speech::cloud_speech::CloudSpeech>>,
    own: OnceLock<Arc<dyn OwnParts>>,
    local: Arc<Local>,
    stop: CancellationToken,
    aggregate: Mutex<Aggregate>,
    /// This gateway's own id, once known.
    me: OnceLock<String>,
    /// The listener that follows the settings: ended by `stop`.
    followers: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// The list, the regulator or the pins did not read at the last try: read again at the next tick.
    unread: AtomicBool,
    /// Itself, for the links' news.
    this: OnceLock<Weak<Helpers>>,
    /// Where a linked helper's own requests (`up`) go, once the gateway is built.
    up: OnceLock<UpWay>,
    /// The links' times (tests scale them).
    link_timing: Mutex<LinkTiming>,
    /// The looks have started, and the server listens on its port (the bridge's address): links run once both hold.
    started: AtomicBool,
    listening: AtomicBool,
    /// Where a relay's pipes go: the computer's outside listener once it serves (duowave-pc, helpers/outside.rs).
    outside: OnceLock<mpsc::Sender<pipes::Pipe>>,
    /// «Внешний пульт» as last read (`OUTSIDE_PANEL`).
    outside_switch: AtomicBool,
    /// A key of «Подключить снаружи» is shown now (2.7): the relay's pipes are wanted for it.
    dial_armed: AtomicBool,
    /// Bumped whenever the pipes a relay's link asks for may have changed: the switch, the listener, the list, a
    /// relay's status.
    outside_changes: watch::Sender<u64>,
    /// What each relay told last of its panel: its names, a second link of this home seen there.
    outside_told: Mutex<BTreeMap<String, OutsideTold>>,
    /// The home's computers led from here (computer.rs): one talk with each at a time, the updates asked of them.
    pub(crate) led: computer::Led,
    /// The admins' notices, once the gateway is built.
    notices: OnceLock<Arc<dyn AdminNotices>>,
}

/// The home's relay as «Снаружи» shows it (2.9): its entry, what it told last, whether its link is up, whether the
/// regulator keeps it out, whether its pipes come now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutsideView {
    pub entry: String,
    pub name: String,
    pub details: PanelDetails,
    pub up: bool,
    pub kept_out: bool,
    pub carries: bool,
}

/// What a relay told last of the home's panel (`PanelDetails`): its names, and whether a second link of this home is
/// at it (told to the admins once, `second_link`; `checking` while its grace runs).
#[derive(Debug, Clone, Default)]
struct OutsideTold {
    names: Vec<String>,
    second_link: bool,
    checking: bool,
}

/// A second link of this home at the relay counts only once it outlived this long: the relay closes a link that went
/// silent after 45 s, so this hub's own link from before a reconnect is not taken for someone else's.
const SECOND_LINK_GRACE: Duration = Duration::from_secs(90);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Helpers {
    /// The list and the regulator read once; their changes from elsewhere (the settings' route, a test) followed.
    pub fn new(
        config: Arc<Config>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
        profile: Profile,
        identity: Arc<Identity>,
    ) -> Arc<Helpers> {
        let local = Arc::new(Local { port: AtomicU16::new(config.app.port), token: crate::utils::ids::random_hex(32) });
        let helpers = Arc::new(Helpers {
            // Until the list and the regulator are read: no helper, and nothing leaves the home.
            snapshot: RwLock::new(Arc::new(Snapshot {
                list: Vec::new(),
                away: Away::Home,
                pins: BTreeMap::new(),
                chosen: BTreeMap::new(),
            })),
            config,
            settings,
            secrets,
            events,
            profile,
            identity,
            remotes: Mutex::new(BTreeMap::new()),
            writing: Mutex::new(()),
            modes: OnceLock::new(),
            cloud: OnceLock::new(),
            own: OnceLock::new(),
            local,
            stop: CancellationToken::new(),
            aggregate: Mutex::new(Aggregate::default()),
            me: OnceLock::new(),
            followers: Mutex::new(Vec::new()),
            unread: AtomicBool::new(false),
            this: OnceLock::new(),
            up: OnceLock::new(),
            link_timing: Mutex::new(LinkTiming::default()),
            started: AtomicBool::new(false),
            listening: AtomicBool::new(false),
            outside: OnceLock::new(),
            outside_switch: AtomicBool::new(false),
            dial_armed: AtomicBool::new(false),
            outside_changes: watch::Sender::new(0),
            outside_told: Mutex::new(BTreeMap::new()),
            led: computer::Led::default(),
            notices: OnceLock::new(),
        });
        let _ = helpers.this.set(Arc::downgrade(&helpers));
        helpers.reread_outside();
        helpers.reread();
        helpers.follow();
        helpers
    }

    /// The gateway's own switch out of «Свой» and back (the station), as the helpers go and come.
    /// The station's cloud hearing and voice: «Свой» stands on them while no helper gives them
    /// (docs/plans/speaker-alone.md).
    pub fn set_cloud(&self, cloud: Arc<crate::speech::cloud_speech::CloudSpeech>) {
        let _ = self.cloud.set(cloud);
    }

    /// The cloud hears for the station: the panel's (src/speech/cloud_speech.rs), else the .env's — while the
    /// regulator lets the clouds out.
    fn cloud_hears(&self) -> bool {
        let set = match self.cloud.get() {
            Some(cloud) => cloud.hears(),
            None => {
                let asr = &self.config.speech.asr;
                asr.enabled && !is_local_url(Some(&asr.base_url))
            }
        };
        set && self.lets(Reach::Foreign)
    }

    /// The cloud speaks for the station: the panel's, else the .env's — while the regulator lets the clouds out.
    fn cloud_speaks(&self) -> bool {
        let set = match self.cloud.get() {
            Some(cloud) => cloud.speaks(),
            None => self.config.gateway.tts.own.as_ref().is_some_and(|own| !is_local_url(Some(&own.base_url))),
        };
        set && self.lets(Reach::Foreign)
    }

    pub fn set_modes(&self, modes: Arc<ModeService>) {
        let _ = self.modes.set(modes);
    }

    /// This gateway's own parts as a helper (stage 6: a computer build that is not a station).
    pub fn set_own(&self, own: Arc<dyn OwnParts>) {
        let _ = self.own.set(own);
    }

    /// The gateway joins once built: the links started from now on take their helper's own requests (`up`).
    pub fn attach(&self, up: UpWay) {
        let _ = self.up.set(up);
    }

    /// This gateway's own hearing, when it takes it from itself (stage 6).
    pub fn own_recognizer(&self) -> Option<Arc<dyn SpeechRecognizer>> {
        self.own.get().and_then(|own| own.recognizer())
    }

    /// The port this gateway really listens on (`app::serve`; tests listen on port 0). The links start from now on: a
    /// linked helper's clients ask this gateway's own bridge, which answers only once the server listens.
    pub fn set_local_port(&self, port: u16) {
        self.local.port.store(port, Ordering::Relaxed);
        self.listening.store(true, Ordering::SeqCst);
        self.links();
    }

    pub fn local_port(&self) -> u16 {
        self.local.port()
    }

    pub fn local(&self) -> Arc<Local> {
        self.local.clone()
    }

    /// Follows `settings.changed` of the list and the regulator: a writer other than this one. Only where a runtime
    /// runs (a build in a sync test follows nothing).
    fn follow(self: &Arc<Self>) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let me = Arc::downgrade(self);
        let follower = self.events.on("helpers", move |event| {
            if let GatewayEvent::VoiceChanged { model_id: Some(_), .. } = &*event {
                if let Some(helpers) = me.upgrade() {
                    helpers.own_voice_on();
                }
                return;
            }
            let GatewayEvent::SettingsChanged { key, user_id: None, .. } = &*event else { return };
            if key == OUTSIDE_PANEL.key {
                if let Some(helpers) = me.upgrade() {
                    helpers.reread_outside();
                }
                return;
            }
            if key != HELPERS.key && key != AWAY_SETTING.key && key != HELPER_PINS.key && key != HELPERS_CHOSEN.key {
                return;
            }
            if let Some(helpers) = me.upgrade() {
                if let Some(before) = helpers.reread() {
                    helpers.prune();
                    helpers.forget_crossed(&before);
                    helpers.links();
                    helpers.settle();
                }
            }
        });
        locked(&self.followers).push(follower);
    }

    /// The snapshot read again from the settings; the one it replaced, when it changed. A part that does not read
    /// keeps its last read — before the first: no helper, «Только дома», no pin — and is read again at the next tick:
    /// a read error never empties the list nor opens the regulator. (A linked entry whose pin did not read stays linked
    /// by its key: never reached plainly, its `dwl1_` key goes nowhere — nor into «Мозг» —, remote.rs.)
    fn reread(&self) -> Option<Arc<Snapshot>> {
        let _writing = locked(&self.writing);
        let snap = self.snap();
        let (list, away, pins) =
            (self.settings.peek(&HELPERS), self.settings.peek(&AWAY_SETTING), self.settings.peek(&HELPER_PINS));
        if let Some(error) = list.as_ref().err().or(away.as_ref().err()).or(pins.as_ref().err()) {
            tracing::warn!(
                "helpers: the list, the regulator or the pins not read, the last read stays: {}",
                error.message
            );
        }
        self.unread.store(list.is_err() || away.is_err() || pins.is_err(), Ordering::Relaxed);
        let list = list.map(Option::unwrap_or_default).unwrap_or_else(|_| snap.list.clone());
        let away = away.map(Option::unwrap_or_default).unwrap_or(snap.away);
        let pins = pins.map(Option::unwrap_or_default).unwrap_or_else(|_| snap.pins.clone());
        // A choice that does not read is none: the list's order, as before it.
        let chosen = self.settings.peek(&HELPERS_CHOSEN).ok().flatten().unwrap_or_default();
        if snap.list == list && snap.away == away && snap.pins == pins && snap.chosen == chosen {
            return None;
        }
        *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Arc::new(Snapshot { list, away, pins, chosen });
        Some(snap)
    }

    fn snap(&self) -> Arc<Snapshot> {
        self.snapshot.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The looks: right away, then every `CHECK_EVERY`, until `stop`. The tick holds the helpers only while it looks,
    /// so a gateway started again in its process (the desktop app) leaves no tick behind.
    pub fn start(self: &Arc<Self>) {
        self.started.store(true, Ordering::SeqCst);
        self.links();
        let me: Weak<Helpers> = Arc::downgrade(self);
        let stop = self.stop.clone();
        tokio::spawn(async move {
            loop {
                let Some(helpers) = me.upgrade() else { break };
                tokio::select! {
                    _ = helpers.check_all() => {}
                    _ = stop.cancelled() => break,
                }
                if let Some(own) = helpers.own.get().cloned() {
                    own.check().await;
                }
                drop(helpers);
                tokio::select! {
                    _ = tokio::time::sleep(CHECK_EVERY) => {}
                    _ = stop.cancelled() => break,
                }
            }
        });
    }

    /// A linked entry's link address changed (a computer's `search_moved`, crates/duowave-pc): written, its link
    /// dialled anew at the new one.
    pub fn readdress(&self, id: &str, url: &str) -> Result<(), ApiError> {
        let changed = self.write(None, |list| {
            let entry = list.iter_mut().find(|entry| entry.id == id).ok_or_else(no_such_helper)?;
            if entry.url == url {
                return Ok(None);
            }
            entry.url = url.to_string();
            Ok(Some(()))
        })?;
        if changed.is_some() {
            self.changed(Some(id), "moved", None);
            self.links();
        }
        Ok(())
    }

    /// What stops with the helpers (`stop`): the computer's search for a moved Турбо ends with it.
    pub fn stopping(&self) -> CancellationToken {
        self.stop.clone()
    }

    /// The tick ends, and the listener with it (`App::shutdown`); the links too.
    pub fn stop(&self) {
        self.stop.cancel();
        for follower in locked(&self.followers).drain(..) {
            follower.abort();
        }
        self.stop_links();
    }

    /// Every link closed (1000), none started again: the gateway stops.
    pub fn stop_links(&self) {
        self.started.store(false, Ordering::SeqCst);
        for remote in locked(&self.remotes).values() {
            remote.halt_link(false);
        }
    }

    /// For tests: the links' times, for the links started from now on.
    pub fn set_link_timing(&self, timing: LinkTiming) {
        *locked(&self.link_timing) = timing;
    }

    pub fn link_timing(&self) -> LinkTiming {
        locked(&self.link_timing).clone()
    }

    /// The pin of a linked entry.
    pub fn pin(&self, id: &str) -> Option<HelperPin> {
        self.snap().pins.get(id).cloned()
    }

    /// The link of a linked entry, while it runs: the bridge's way to it.
    pub fn link_of(&self, id: &str) -> Option<Arc<link::Link>> {
        locked(&self.remotes).get(id).and_then(|remote| remote.link())
    }

    /// An entry that leaves its link's client behind — removed, or renewed with a new key —: its link says `bye` (the
    /// old key proves that client, so its helper forgets it) and ends; a link not up says nothing, and its client stays
    /// in the helper's «Помогаю» until removed there.
    fn say_bye(&self, id: &str) {
        let old = locked(&self.remotes).remove(id);
        if let Some(old) = old {
            old.halt_link(true);
        }
    }

    /// Each linked entry's link runs only while the entry may give at all — switched on, keyed, pinned, let out by
    /// the regulator, not this gateway —: started when it may, stopped (1000) as soon as it may not. A twin's link runs
    /// on: while the earlier entry stands for the helper the twin gives nothing, and freed it says at once how it is —
    /// its watch is its link's, never stale. Nothing dials before the looks start and the server listens on its port.
    fn links(&self) {
        let snap = self.snap();
        let started = self.started.load(Ordering::SeqCst) && self.listening.load(Ordering::SeqCst);
        for entry in &snap.list {
            let Some(remote) = self.remote(entry).filter(|remote| remote.linked()) else { continue };
            let runs = started && entry.enabled && snap.away.lets(reach_of(entry)) && !self.is_self(entry);
            if !runs {
                remote.halt_link(false);
                continue;
            }
            let me = self.this.get().cloned().unwrap_or_default();
            let news: self::link::NewsSink = Arc::new(move |id: &str, news: LinkNews| {
                if let Some(helpers) = me.upgrade() {
                    helpers.on_link(id, news);
                }
            });
            let door = self.up.get().map(|up| {
                let helpers = self.this.get().cloned().unwrap_or_default();
                let near = entry.dial.is_none();
                Arc::new(EntryDoor { helpers, up: up.clone(), entry: entry.id.clone(), near }) as Arc<dyn link::UpDoor>
            });
            remote.run_link(self.link_timing(), news, door, self.pipe_door(entry));
        }
        self.nudge_outside();
    }

    /// The door for a relay's pipes (stage 3, 2.2): an entry outside the home, on a computer or a server. A station
    /// carries no outside panel (its memory), so its links never say they speak pipes.
    fn pipe_door(&self, entry: &HelperSetting) -> Option<Arc<dyn pipes::PipeDoor>> {
        if self.profile.station || !matches!(entry.kind, HelperKind::Cloud | HelperKind::Own) {
            return None;
        }
        let helpers = self.this.get().cloned().unwrap_or_default();
        Some(Arc::new(OutsideDoor { helpers, entry: entry.id.clone(), changes: self.outside_changes.subscribe() }))
    }

    /// The computer's outside listener serves from now on: a relay's pipes go to it (stage 3, 2.3).
    pub fn attach_outside(&self, way: mpsc::Sender<pipes::Pipe>) {
        if self.outside.set(way).is_ok() {
            self.nudge_outside();
        }
    }

    /// The admins' notices go through the gateway's outbox from now on.
    pub fn set_notices(&self, notices: Arc<dyn AdminNotices>) {
        let _ = self.notices.set(notices);
    }

    /// «Внешний пульт» is on.
    pub fn outside_on(&self) -> bool {
        self.outside_switch.load(Ordering::SeqCst)
    }

    /// The switch read again (its route changed it, a test): the relay's link asks for pipes again.
    fn reread_outside(&self) {
        let on = self.settings.get(&OUTSIDE_PANEL, None).unwrap_or(false);
        if self.outside_switch.swap(on, Ordering::SeqCst) != on {
            self.nudge_outside();
        }
    }

    fn nudge_outside(&self) {
        self.outside_changes.send_modify(|changes| *changes = changes.wrapping_add(1));
    }

    /// The entry the panel goes through from outside: the first one switched on, not this gateway, whose status
    /// declares `panel` (one relay at a time in stage 3).
    pub fn outside_relay(&self) -> Option<String> {
        let snap = self.snap();
        let remotes = locked(&self.remotes).clone();
        snap.list
            .iter()
            .filter(|entry| entry.enabled && !self.is_self(entry))
            .find(|entry| {
                remotes
                    .get(&entry.id)
                    .and_then(|remote| remote.status())
                    .is_some_and(|status| status.contract.declares(Ability::Panel))
            })
            .map(|entry| entry.id.clone())
    }

    /// Whether an entry is a phone that dialed in (`phone_entry`). The hub never moves to it for now
    /// (home/hub_move.rs; a hub on a phone is for later, docs/plans/self-host-later.md).
    pub fn is_phone(&self, id: &str) -> bool {
        self.entry(id).is_some_and(|entry| phone_entry(&entry))
    }

    /// A phone that gives the home nothing (`RemoteHelper::declares_none`): a remote control, not a Турбо. The helpers
    /// together never count it (`state`, `shut`); once it says it gives an ability of its own, it is a Турбо.
    fn only_a_phone(&self, entry: &HelperSetting) -> bool {
        phone_entry(entry) && self.remote(entry).is_none_or(|remote| remote.declares_none())
    }

    /// Whether an entry is the home's relay (2.1): its status serves `panel`, on or off. The hub never moves to it
    /// (home/hub_move.rs).
    pub fn is_relay(&self, id: &str) -> bool {
        locked(&self.remotes)
            .get(id)
            .and_then(|remote| remote.status())
            .is_some_and(|status| status.contract.declares(Ability::Panel))
    }

    /// Whether this hub may take a relay for «Внешний пульт», asked before the trip to the DuoWave site (its sign-in
    /// takes a key there): not on a station, and no relay listed yet, on or off. `pair_check` says the same at the
    /// pairing.
    pub fn relay_wanted(&self) -> Result<(), ApiError> {
        if self.profile.station {
            return Err(ApiError::conflict(crate::tr!(placement::hub_on_speaker)));
        }
        let snap = self.snap();
        let remotes = locked(&self.remotes).clone();
        let relay = snap.list.iter().find(|entry| {
            remotes
                .get(&entry.id)
                .and_then(|remote| remote.status())
                .is_some_and(|status| status.contract.declares(Ability::Panel))
        });
        match relay {
            Some(entry) => Err(ApiError::conflict(crate::tr!(placement::remote_panel_already, name = entry.name))),
            None => Ok(()),
        }
    }

    /// The relay's panel as it told it last, for «Снаружи» (2.9).
    pub fn outside_view(&self) -> Option<OutsideView> {
        let id = self.outside_relay()?;
        let entry = self.entry(&id)?;
        let remote = locked(&self.remotes).get(&id).cloned()?;
        let details = remote.status().and_then(|status| PanelDetails::of(&status.contract))?;
        Some(OutsideView {
            kept_out: self.kept_out(&id),
            up: matches!(remote.link_state(), Some(LinkState::Up { .. })),
            carries: self.carries_outside(&id),
            entry: id,
            name: entry.name,
            details,
        })
    }

    /// Whether an entry's link asks for pipes now: the switch on — or a device that dials in (2.7) —, the listener
    /// serving, the entry the home's relay and let out by the regulator («Только дома» keeps it out: its link stops
    /// too), not a station.
    fn carries_outside(&self, entry: &str) -> bool {
        !self.profile.station
            && self.outside.get().is_some()
            && (self.outside_on() || self.dial_wanted())
            && !self.kept_out(entry)
            && self.outside_relay().as_deref() == Some(entry)
    }

    /// What a relay told of the panel: its names (a change is an event), and a second link of this home at it — told to
    /// the admins once it outlived its grace, with an event. The pipes are asked for again: the home's relay may be this
    /// entry now.
    fn outside_news(&self, remote: &RemoteHelper, news: &LinkNews) {
        let (LinkNews::Up(status) | LinkNews::Status(status)) = news else { return };
        let Some(details) = HelperStatus::read(status).and_then(|status| PanelDetails::of(&status.contract)) else {
            return;
        };
        let id = remote.id().to_string();
        let (renamed, check) = {
            let mut told = locked(&self.outside_told);
            let before = told.entry(id.clone()).or_default();
            // The first names of a run are only kept: they were given at the pairing, or before a restart.
            let renamed = !before.names.is_empty() && before.names != details.names;
            before.names = details.names.clone();
            let check = details.links > 1 && !before.second_link && !before.checking;
            before.checking |= check;
            if details.links <= 1 {
                before.second_link = false;
            }
            (renamed, check)
        };
        if renamed {
            let change = if details.names.is_empty() { "removed" } else { "given" };
            self.outside_event(&id, details.name(), change, None, details.links);
        }
        if check {
            let me = self.this.get().cloned().unwrap_or_default();
            tokio::spawn(async move {
                tokio::time::sleep(SECOND_LINK_GRACE).await;
                if let Some(helpers) = me.upgrade() {
                    helpers.second_link(&id);
                }
            });
        }
        self.nudge_outside();
    }

    /// After its grace: a second link of this home still at the relay is someone else's, holding this home's link key.
    /// The admins hear it once, the way out with it: remove the relay and add it again (a new key, a new name).
    fn second_link(&self, id: &str) {
        let Some(remote) = locked(&self.remotes).get(id).cloned() else { return };
        let details = remote.status().and_then(|status| PanelDetails::of(&status.contract));
        let still = details.as_ref().is_some_and(|details| details.links > 1);
        {
            let mut told = locked(&self.outside_told);
            let entry = told.entry(id.to_string()).or_default();
            entry.checking = false;
            if !still || entry.second_link {
                return;
            }
            entry.second_link = true;
        }
        let Some(details) = details else { return };
        let name = self.entry(id).map(|entry| entry.name).unwrap_or_else(|| id.to_string());
        tracing::warn!("helpers: a second link of this home at the relay «{id}» ({} links)", details.links);
        self.outside_event(id, details.name(), "second_link", None, details.links);
        if let Some(notices) = self.notices.get() {
            let text = crate::tr!(placement::someone_else_connected, name = name);
            notices.tell_admins("outside", &format!("second-link:{id}"), &text);
        }
    }

    /// An `outside.name` event (docs/architecture/course.md).
    fn outside_event(&self, entry: &str, name: Option<&str>, change: &str, why: Option<&str>, links: u32) {
        use crate::course::{kinds, Event, How, DUOWAVE, NONE};
        let mut data = json!({ "entry": entry, "change": change, "links": links });
        if let Some(name) = name {
            data["name"] = json!(name);
        }
        if let Some(why) = why {
            data["why"] = json!(why);
        }
        let how = if change == "removed" && links == 0 { How::Seen } else { How::Told };
        self.settings.course().write(Event::new(NONE, kinds::OUTSIDE_NAME, DUOWAVE, how).data(data));
    }

    /// Whether an entry's helper may ask this gateway for its own panel's requests over its link now (`up`, stage 7
    /// of docs/plans/home-setup-flow.md: a Turbo opens the home's panel through its centre).
    ///
    /// The trust rule: only a Turbo **at home** — an entry of this list of the kind «дома», at a home address (so never
    /// a server of one's own or the cloud, whatever kind it was given), switched on, not this gateway itself, let out by
    /// the regulator (a road at home always is) — reached over its link, which proved this home's link key over the
    /// pinned certificate. Such a computer is trusted as a station trusts its computer's pass (placement/proxy.rs): it
    /// names the person signed in at it and their role there, and the request acts as that person with that role —
    /// never above an admin, never as a key's script; a request that names nobody is refused (`caller::up_origin`). Its
    /// requests reach only the panel's API and the health (`link::up_path`), from the home zone, never this computer's.
    /// The owner made it this home's Turbo with its connection key or the household's code; another kind, «Выключить»
    /// or «Удалить» closes the door at the next request.
    ///
    /// A device that dials in through the relay (docs/plans/self-host-stage3.md, 2.7) is let in the same way — an admin
    /// showed it the key of «Подключить снаружи» —, as long as the regulator lets its road out; its requests are
    /// outside the home (`UpOrigin::near`), for every «only from home» rule.
    pub fn takes_up(&self, id: &str) -> bool {
        let snap = self.snap();
        snap.list.iter().find(|entry| entry.id == id).is_some_and(|entry| {
            let at_home = entry.kind == HelperKind::Home && reach_of(entry) == Reach::Home;
            entry.enabled
                && (at_home || entry.dial.is_some())
                && snap.away.lets(reach_of(entry))
                && !self.is_self(entry)
        })
    }

    /// A person of the home by id, as the gateway knows them now (`Gate::person`): none before the gateway joins.
    pub fn home_person(&self, id: &str) -> Option<Principal> {
        self.up.get()?.gate.upgrade()?.person(id)
    }

    /// The gateway's gate once it joined: its «Сети дома» and the peers that are never at home, for a device's direct
    /// call (docs/plans/self-host-phone-spec.md, 10.3).
    pub fn gate(&self) -> Option<Arc<dyn crate::platform::http::Gate>> {
        self.up.get()?.gate.upgrade()
    }

    /// Whom an entry's own requests act as (docs/plans/self-host-phone-spec.md, 10.1): the person the pairing bound the
    /// device to, as the home knows them now; else the person each request names, as a Турбо's do. A phone acts as
    /// its person only: one paired with nobody (never through the panel), or bound to a person the home no longer has,
    /// is let in as nobody.
    pub fn up_person(&self, id: &str) -> UpPerson {
        let Some(entry) = self.entry(id) else { return UpPerson::Nobody };
        let Some(mark) = entry.dial else { return UpPerson::Named };
        match mark.person {
            Some(person) => match self.home_person(&person) {
                Some(person) => UpPerson::Bound { person, device: mark.device },
                None => UpPerson::Nobody,
            },
            None if mark.device == "phone" => UpPerson::Nobody,
            None => UpPerson::Named,
        }
    }

    /// A device that dialed in and paired (docs/plans/self-host-stage3.md, 2.7): kept as an entry that dials — the hub
    /// never dials it —, with its link key and the pin of the hub's outside key its proofs bind. A device that pairs
    /// again (its helper id among the dialing entries) keeps its entry: the new key and pin replace the old ones, and
    /// its old link says `bye`. The entry's id.
    pub fn add_dialing(
        &self,
        helper: &HelperIdentity,
        name: &str,
        key: &str,
        pin: HelperPin,
        mark: DialMark,
        actor: Option<Actor>,
    ) -> Result<String, ApiError> {
        Helpers::writable(&self.settings)?;
        if self.me().as_deref() == Some(helper.id.as_str()) {
            return Err(ApiError::conflict(crate::tr!(devices::this_is_hub)));
        }
        let name = {
            let told = clean_name(name).chars().take(NAME_MAX).collect::<String>();
            if told.trim().is_empty() {
                crate::tr!(devices::device)
            } else {
                told
            }
        };
        let again = self
            .snap()
            .list
            .iter()
            .find(|entry| entry.dial.is_some() && entry.helper_id.as_deref() == Some(&helper.id))
            .map(|entry| entry.id.clone());
        let id = match again {
            Some(id) => {
                self.say_bye(&id);
                self.secrets.set(&key_secret(&id), Some(key))?;
                self.set_pin(&id, Some(pin))?;
                self.write(actor.clone(), |list| {
                    let entry = list.iter_mut().find(|entry| entry.id == id).ok_or_else(no_such_helper)?;
                    entry.name = name.clone();
                    entry.dial = Some(mark.clone());
                    Ok(Some(()))
                })?;
                tracing::info!("helpers: the dialing device «{id}» paired again");
                self.changed(Some(&id), "updated", actor);
                id
            }
            None => {
                let id = loop {
                    let id = format!("dial-{}", crate::utils::ids::random_hex(4));
                    if self.entry(&id).is_none() {
                        break id;
                    }
                };
                let draft = HelperSetting {
                    id: id.clone(),
                    name,
                    url: String::new(),
                    kind: HelperKind::Home,
                    enabled: true,
                    without: Vec::new(),
                    helper_id: Some(helper.id.clone()),
                    os: None,
                    form: None,
                    program: None,
                    also: Vec::new(),
                    dial: Some(mark),
                };
                // Its key first, then its pin, then the entry: never an entry with a pin and no key.
                self.secrets.set(&key_secret(&id), Some(key))?;
                self.set_pin(&id, Some(pin))?;
                self.write(actor.clone(), |list| {
                    list.push(draft.clone());
                    Ok(Some(()))
                })?;
                tracing::info!("helpers: a dialing device paired as «{id}»");
                self.changed(Some(&id), "added", actor);
                id
            }
        };
        Ok(id)
    }

    /// The dialing entry whose link key has this id, with the key: none when no such device is in the list.
    pub fn dialing_by_key_id(&self, link_id: &str) -> Option<(HelperSetting, String)> {
        self.snap().list.iter().filter(|entry| entry.dial.is_some()).find_map(|entry| {
            let key = self.secrets.get(&key_secret(&entry.id))?;
            (link::link_key_id(&key) == Some(link_id)).then(|| (entry.clone(), key))
        })
    }

    /// The devices that dial this hub, switched on: the relay's pipes are wanted for them even with «Внешний пульт»
    /// off (2.7). A key of «Подключить снаружи» shown now wants them too (`set_dial_armed`).
    pub fn dial_wanted(&self) -> bool {
        self.dial_armed.load(Ordering::SeqCst)
            || self.snap().list.iter().any(|entry| entry.enabled && entry.dial.is_some())
    }

    /// A key of «Подключить снаружи» is shown (or no more): the relay's pipes are asked for again.
    pub fn set_dial_armed(&self, armed: bool) {
        if self.dial_armed.swap(armed, Ordering::SeqCst) != armed {
            self.nudge_outside();
        }
    }

    /// What a link told: the entry's state and status at once, the events, «Свой»; a helper on the line with a bot has
    /// its contacts read through the bridge, its bot found or gone told as a look's is (`bot_news`). News of an entry
    /// the regulator keeps out now — told as the regulator closed — is forgotten with the watch, and nothing follows it
    /// (as a look's, `look_at`).
    fn on_link(&self, id: &str, news: LinkNews) {
        let Some(remote) = locked(&self.remotes).get(id).cloned() else { return };
        let before = remote.status().map(|status| status.contract);
        let changed = remote.linked_seen(&news);
        self.links_told(&remote, &news);
        self.note_status(&remote);
        self.outside_news(&remote, &news);
        if self.kept_out(id) {
            remote.reset();
            return;
        }
        let after = remote.status().map(|status| status.contract);
        let moved = remote.moved().then_some(DEVICE);
        self.after_look(&remote, changed, news_of(before.as_ref(), after.as_ref()).or(moved));
        if changed == Some(true) && remote.declares(Ability::Messages) {
            let (remote, me) = (remote.clone(), self.this.get().cloned().unwrap_or_default());
            tokio::spawn(async move {
                let found = remote.read_contacts().await;
                if let Some(helpers) = me.upgrade().filter(|_| found) {
                    helpers.bot_news(&remote);
                }
            });
        }
        self.settle();
    }

    /// The other addresses a helper's link answers at, as its status tells them (`links`, its own home only): the
    /// home's only, kept for the link's next tries and after a restart (docs/plans/self-host.md, stage 1). A status
    /// without the list (an older helper) changes nothing.
    fn links_told(&self, remote: &RemoteHelper, news: &LinkNews) {
        let (LinkNews::Up(status) | LinkNews::Status(status)) = news else { return };
        let Some(told) = status.get("links").and_then(serde_json::Value::as_array) else { return };
        let also = links_of(told, remote.url());
        if !remote.tell_also(also.clone()) {
            return;
        }
        let id = remote.id().to_string();
        let written = self.write(None, |list| {
            let Some(entry) = list.iter_mut().find(|entry| entry.id == id && entry.also != also) else {
                return Ok(None);
            };
            entry.also = also;
            Ok(Some(()))
        });
        if let Err(error) = written {
            tracing::warn!(target: "helpers", "the addresses {id} told are not kept: {}", error.message);
        }
    }

    /// A linked helper's bot found or gone, read through the bridge (`RemoteHelper::read_contacts`): news for the
    /// registry, as a look's is (`after_look`) — what it gives changed —, unless the regulator keeps it out now.
    fn bot_news(&self, remote: &RemoteHelper) {
        if !self.kept_out(remote.id()) {
            self.after_look(remote, None, Some(CONTRACT));
        }
    }

    /// One look at every helper that may be looked at — switched on, with a key, not this gateway, not the same as an
    /// earlier one on the line, let out by the regulator (a blocked helper's look would leave the home all the same) —
    /// at once; one found away frees an entry that reaches the same helper another way, looked at in the same tick —
    /// a twin keeps no watch (`forget_twins`), so that look decides at once. A linked helper is not looked at: its
    /// link says how it is, and its bot's contacts are read through the bridge (found or gone, news: `bot_news`).
    /// Then «Свой» as they are, with none looked at too: a station started in «Свой» whose helpers the regulator keeps
    /// out all (an imported «Только дома») leaves it at its first tick. A list that did not read is read first.
    pub async fn check_all(&self) {
        if self.unread.load(Ordering::Relaxed) {
            if let Some(before) = self.reread() {
                self.prune();
                self.forget_crossed(&before);
                self.links();
            }
        }
        let mut looked: Vec<String> = Vec::new();
        loop {
            let snap = self.snap();
            self.forget_twins(&snap, &looked);
            let (linked, next): (Vec<Arc<RemoteHelper>>, Vec<Arc<RemoteHelper>>) = snap
                .list
                .iter()
                .filter(|entry| !looked.contains(&entry.id) && self.eligible(entry, &snap, None))
                .filter_map(|entry| self.remote(entry))
                .partition(|remote| remote.linked());
            if next.is_empty() && linked.is_empty() {
                break;
            }
            looked.extend(next.iter().chain(&linked).map(|remote| remote.id().to_string()));
            let contacts: Vec<&Arc<RemoteHelper>> =
                linked.iter().filter(|remote| remote.up() && remote.declares(Ability::Messages)).collect();
            let reads = futures::future::join_all(contacts.iter().map(|remote| remote.read_contacts()));
            let looks = futures::future::join_all(next.iter().map(|remote| self.look_at(remote)));
            let (_, found) = futures::future::join(looks, reads).await;
            for (remote, found) in contacts.into_iter().zip(found) {
                if found {
                    self.bot_news(remote);
                }
            }
        }
        self.settle();
    }

    /// One look now at an entry, a switched-off one too; one the regulator keeps out says so and is not looked at.
    pub async fn check(&self, id: &str) -> Result<(), ApiError> {
        let snap = self.snap();
        let entry = snap.list.iter().find(|entry| entry.id == id).ok_or_else(no_such_helper)?;
        if !snap.away.lets(reach_of(entry)) {
            return Err(ApiError::conflict(crate::tr!(placement::what_may_leave)));
        }
        if self.is_self(entry) || self.twin_of(entry, &snap).is_some() {
            return Ok(());
        }
        let Some(remote) = self.remote(entry) else { return Ok(()) };
        // A linked helper: its link tries now, the pauses' count kept.
        if remote.linked() {
            if let Some(link) = remote.link() {
                link.wake();
            }
            return Ok(());
        }
        self.look_at(&remote).await;
        self.settle();
        Ok(())
    }

    /// A look and what follows it: the state, the contacts of a helper with a bot, the events; this gateway itself
    /// recognised. A look the regulator closed on while it was out is forgotten with the watch, and nothing follows
    /// it — no event, no contacts read: checked after `seen`, so a `set_away` on either side of the check leaves no
    /// watch behind (it forgets the watches after it has changed the snapshot).
    async fn look_at(&self, remote: &Arc<RemoteHelper>) {
        let before = remote.status().map(|status| status.contract);
        let outcome = remote.look().await;
        if let Ok(status) = &outcome {
            let named = status.contract.helper.id.clone();
            if !named.is_empty() && self.me().as_deref() == Some(named.as_str()) {
                remote.mark_itself();
            }
            if !named.is_empty() {
                self.note_helper_id(remote.id(), remote.url(), &named, &status.contract.helper.name);
            }
        }
        let changed = remote.seen(&outcome);
        if outcome.is_ok() {
            self.note_status(remote);
        }
        if self.kept_out(remote.id()) {
            remote.reset();
            return;
        }
        let mut bot = false;
        if remote.up() && remote.declares(Ability::Messages) && !remote.itself() {
            bot = remote.read_contacts().await;
        }
        let after = remote.status().map(|status| status.contract);
        let news = if bot { Some(CONTRACT) } else { news_of(before.as_ref(), after.as_ref()) };
        self.after_look(remote, changed, news);
    }

    /// A model or a voice was changed there from here: its look now rather than at the next tick, so that every page
    /// names the new one at once. A linked computer tells it over its link by itself.
    async fn look_now(&self, remote: &Arc<RemoteHelper>) {
        if !remote.linked() {
            self.look_at(remote).await;
            self.settle();
        }
    }

    /// The events of a look: up or down when the state changed — and the old ones for the pair's door —, and the news of
    /// what it says of itself (`news_of`), its bot found or gone among them (what it gives: the registry reads again).
    fn after_look(&self, remote: &RemoteHelper, changed: Option<bool>, news: Option<&str>) {
        let (id, url) = (remote.id().to_string(), remote.url().to_string());
        match changed {
            Some(true) => {
                tracing::info!("helpers: «{id}» at {url} is up");
                self.events.emit(GatewayEvent::HelperUp { id: id.clone(), url: url.clone() });
                if id == HOME_COMPUTER {
                    self.events.emit(GatewayEvent::HomeServerUp { url: url.clone() });
                }
            }
            Some(false) => {
                let reason = remote.error().unwrap_or_else(|| AWAY.to_string());
                tracing::warn!("helpers: «{id}» at {url} is away: {reason}");
                self.events.emit(GatewayEvent::HelperDown { id: id.clone(), url: url.clone(), reason: reason.clone() });
                if id == HOME_COMPUTER {
                    self.events.emit(GatewayEvent::HomeServerDown { url: url.clone(), reason });
                }
            }
            None => {}
        }
        if let Some(change) = news {
            self.events.emit(GatewayEvent::HelpersChanged { id: Some(id), change: change.into(), actor: None });
        }
    }

    /// The system, the look and the version of DuoWave a computer's status said, kept in its entry — one write, only when
    /// they change: a computer that sleeps is still «Мак» with its version after the hub's restart. A version seen after
    /// another one is an update of that computer (`device.updated`, docs/plans/hub-and-devices.md, stage 4).
    fn note_status(&self, remote: &RemoteHelper) {
        let Some(status) = remote.status() else { return };
        let id = remote.id().to_string();
        let same = |entry: &HelperSetting| {
            (status.os.is_none() || entry.os == status.os)
                && (status.form.is_none() || entry.form == status.form)
                && (status.program.is_none() || entry.program == status.program)
        };
        if self.entry(&id).is_none_or(|entry| same(&entry)) {
            return;
        }
        let written = self.write(None, |list| {
            let Some(entry) = list.iter_mut().find(|entry| entry.id == id && !same(entry)) else { return Ok(None) };
            let before = entry.program.clone();
            if status.os.is_some() {
                entry.os = status.os.clone();
            }
            if status.form.is_some() {
                entry.form = status.form.clone();
            }
            if status.program.is_some() {
                entry.program = status.program.clone();
            }
            Ok(Some(before))
        });
        match written {
            Ok(Some(Some(before))) => {
                if let Some(now) = status.program.as_deref().filter(|now| *now != before) {
                    self.computer_updated(&id, &before, now);
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!("helpers: what «{id}» says of itself is not kept: {}", error.message),
        }
    }

    /// A phone's app names itself in its own requests (`x-duowave-client: ios/…`): its system is kept in its entry, one
    /// write, only when it changes. Its status names none.
    fn note_client(&self, id: &str, client: &str) {
        let Some(os) = contract::phone_os(client) else { return };
        let other = |entry: &HelperSetting| phone_entry(entry) && entry.os.as_deref() != Some(os);
        if !self.entry(id).is_some_and(|entry| other(&entry)) {
            return;
        }
        let written = self.write(None, |list| {
            let Some(entry) = list.iter_mut().find(|entry| entry.id == id && other(entry)) else { return Ok(None) };
            entry.os = Some(os.to_string());
            Ok(Some(()))
        });
        match written {
            Ok(Some(())) => {
                let id = Some(id.to_string());
                self.events.emit(GatewayEvent::HelpersChanged { id, change: DEVICE.into(), actor: None });
            }
            Ok(None) => {}
            Err(error) => tracing::warn!("helpers: the system of «{id}» is not kept: {}", error.message),
        }
    }

    /// The id a look found at an entry, kept in it — one write, only when it changes, only while its address is the
    /// one looked at. The home's computer still under its default name («Компьютер дома», which a station whose
    /// household language was not set yet wrote as «Home computer») takes the name the computer gives itself
    /// (clean-path check 18.11, item 48: «Турбо · Home computer» in a Russian panel, «Мак» in the workshop).
    fn note_helper_id(&self, id: &str, url: &str, named: &str, own_name: &str) {
        let own_name = own_name.trim();
        // A home computer still under the default name takes its own; one found where another computer was takes its
        // own too (22.11: Windows took the door, and the station called it «Компьютер Mac» on).
        let renamed = |entry: &HelperSetting| {
            entry.kind == HelperKind::Home
                && !own_name.is_empty()
                && entry.name != own_name
                && (default_name(&entry.name) || entry.helper_id.as_deref().is_some_and(|was| was != named))
        };
        let noted = |entry: &HelperSetting| {
            entry.id == id && entry.url == url && entry.helper_id.as_deref() == Some(named) && !renamed(entry)
        };
        if self.snap().list.iter().any(noted) {
            return;
        }
        let written = self.write(None, |list| {
            let Some(entry) = list.iter_mut().find(|entry| entry.id == id && entry.url == url) else { return Ok(None) };
            let rename = renamed(entry);
            if entry.helper_id.as_deref() == Some(named) && !rename {
                return Ok(None);
            }
            entry.helper_id = Some(named.to_string());
            if rename {
                entry.name = own_name.to_string();
            }
            Ok(Some(()))
        });
        if let Err(error) = written {
            tracing::warn!("helpers: the id of «{id}» not kept: {}", error.message);
        }
    }

    pub fn list(&self) -> Vec<HelperSetting> {
        self.snap().list.clone()
    }

    pub fn entry(&self, id: &str) -> Option<HelperSetting> {
        self.snap().list.iter().find(|entry| entry.id == id).cloned()
    }

    /// Whether an entry still names this computer by its own id: one may be reached by two (at home, and dialing in).
    fn named(&self, computer: &str) -> bool {
        self.snap().list.iter().any(|entry| entry.helper_id.as_deref() == Some(computer))
    }

    pub fn away(&self) -> Away {
        self.snap().away
    }

    /// Whether the regulator lets a road of this reach out now.
    pub fn lets(&self, reach: Reach) -> bool {
        self.away().lets(reach)
    }

    /// This gateway's own id (core/identity/home.rs).
    pub fn me(&self) -> Option<String> {
        if let Some(me) = self.me.get() {
            return Some(me.clone());
        }
        let me = self.identity.gateway()?.id;
        Some(self.me.get_or_init(|| me).clone())
    }

    /// An entry that is this gateway itself: its id is ours, its look found us, or its address is ours.
    pub fn is_self(&self, entry: &HelperSetting) -> bool {
        (entry.helper_id.is_some() && entry.helper_id == self.me())
            || locked(&self.remotes).get(&entry.id).is_some_and(|remote| remote.itself() && remote.url() == entry.url)
            || self.own.get().is_some_and(|own| own.is_me(&entry.url))
    }

    /// An entry whose helper an earlier entry reaches now (the same `helperId`): passed by.
    pub fn is_twin(&self, entry: &HelperSetting) -> bool {
        self.twin_of(entry, &self.snap()).is_some()
    }

    /// The earlier entry that reaches the same helper (the same `helperId`) and stands for it now: it may give and is
    /// on the line. While it cannot — switched off, keyless, kept out by the regulator, away or not read yet — the
    /// same helper is reached by this one, after a look of its own (a twin keeps no watch: `forget_twins`).
    fn twin_of<'a>(&self, entry: &HelperSetting, snap: &'a Snapshot) -> Option<&'a HelperSetting> {
        let named = entry.helper_id.as_deref()?;
        snap.list.iter().take_while(|earlier| earlier.id != entry.id).find(|earlier| {
            earlier.helper_id.as_deref() == Some(named)
                && self.open(earlier, snap)
                && self.remote(earlier).is_some_and(|remote| remote.up())
        })
    }

    /// An entry's key, for the shell's old `configured()`.
    pub(crate) fn key(&self, id: &str) -> Option<String> {
        self.secrets.get(&key_secret(id))
    }

    /// What the panel may know of an entry's key.
    pub fn key_mask(&self, id: &str) -> SecretMask {
        self.secrets.mask(&key_secret(id))
    }

    /// The entry as this gateway looks at it already, without making it: none before its first look
    /// (`system/device` reads the Turbo's state from the last look, operations/device_state.rs).
    pub fn looked(&self, id: &str) -> Option<Arc<RemoteHelper>> {
        locked(&self.remotes).get(id).cloned()
    }

    /// The entry as this gateway reaches it — over its link when it has a pin; None without a key. Made again when
    /// its address, key or pin changes (its old link stopped).
    pub fn remote(&self, entry: &HelperSetting) -> Option<Arc<RemoteHelper>> {
        let key = self.secrets.get(&key_secret(&entry.id))?;
        let pin = self.snap().pins.get(&entry.id).cloned();
        let mut remotes = locked(&self.remotes);
        if let Some(remote) = remotes.get(&entry.id).filter(|remote| remote.same_as(entry, &key, pin.as_ref())) {
            return Some(remote.clone());
        }
        if let Some(old) = remotes.remove(&entry.id) {
            old.halt_link(false);
        }
        let remote =
            Arc::new(RemoteHelper::reached(entry, key, pin, &self.config, self.identity.clone(), self.local.clone()));
        remotes.insert(entry.id.clone(), remote.clone());
        Some(remote)
    }

    /// The runtime of entries gone from the list let go, their links stopped.
    fn prune(&self) {
        let snap = self.snap();
        locked(&self.remotes).retain(|id, remote| {
            let kept = snap.list.iter().any(|entry| entry.id == *id);
            if !kept {
                remote.halt_link(false);
            }
            kept
        });
    }

    /// The regulator keeps the entry out now: it is not looked at and keeps no watch.
    fn kept_out(&self, id: &str) -> bool {
        let snap = self.snap();
        snap.list.iter().find(|entry| entry.id == id).is_some_and(|entry| !snap.away.lets(reach_of(entry)))
    }

    /// After a change of the regulator or the list (`before` — the snapshot it replaced): the watch forgotten of every
    /// entry the regulator keeps out now, and of every one it let out only now. One kept out is not looked at, so what
    /// it last showed is not now — the pair's old view and the shell say «down» meanwhile —; one let out again gives
    /// after a new look, never on one from before — the add's, or a look the regulator closed on while it was out.
    fn forget_crossed(&self, before: &Snapshot) {
        let snap = self.snap();
        let let_out_before = |id: &str| {
            before.list.iter().find(|entry| entry.id == id).is_some_and(|entry| before.away.lets(reach_of(entry)))
        };
        let remotes = locked(&self.remotes);
        for entry in snap.list.iter().filter(|entry| !snap.away.lets(reach_of(entry)) || !let_out_before(&entry.id)) {
            if let Some(remote) = remotes.get(&entry.id) {
                remote.reset();
            }
        }
    }

    /// The watch of every twin not looked at in this tick (`looked`) forgotten: a twin is not looked at, so what it
    /// last showed is not now. Freed — its earlier entry switched off, kept out, keyless, removed or away — it gives
    /// only after a look of its own, which decides at once: in the same tick when the earlier entry went away in it,
    /// else at the next. A linked twin keeps its watch: its link runs on and tells it as it changes (`links`).
    fn forget_twins(&self, snap: &Snapshot, looked: &[String]) {
        let twins: Vec<&str> = snap
            .list
            .iter()
            .filter(|entry| !looked.contains(&entry.id) && self.twin_of(entry, snap).is_some())
            .map(|entry| entry.id.as_str())
            .collect();
        let remotes = locked(&self.remotes);
        for id in twins {
            if let Some(remote) = remotes.get(id).filter(|remote| !remote.linked()) {
                remote.reset();
            }
        }
    }

    /// The pair's door on the line, for its old views: its own watch up, or the same computer reached by an earlier
    /// entry that is (a twin keeps no watch of its own).
    pub(crate) fn door_up(&self, entry: &HelperSetting) -> bool {
        self.is_twin(entry) || self.remote(entry).is_some_and(|remote| remote.up())
    }

    /// An entry may give at all: switched on, with a key, let out by the regulator, not this gateway.
    fn open(&self, entry: &HelperSetting, snap: &Snapshot) -> bool {
        entry.enabled
            && self.secrets.has(&key_secret(&entry.id))
            && snap.away.lets(reach_of(entry))
            && !self.is_self(entry)
    }

    /// An entry may give: open, not switched off for the ability, and not the same as an earlier one on the line.
    fn eligible(&self, entry: &HelperSetting, snap: &Snapshot, ability: Option<Ability>) -> bool {
        self.open(entry, snap)
            && ability.is_none_or(|ability| !entry.without.contains(&ability))
            && self.twin_of(entry, snap).is_none()
    }

    /// For a sticky ability (the history): the first switched-on entry that declares it — regulator, liveness and
    /// `without` aside —, when it may give now; never the next one.
    fn sticky(&self, ability: Ability, snap: &Snapshot) -> Option<Arc<RemoteHelper>> {
        let first = snap.list.iter().find(|entry| {
            entry.enabled
                && !self.is_self(entry)
                && self.twin_of(entry, snap).is_none()
                && self.remote(entry).is_some_and(|remote| remote.declares(ability))
        })?;
        self.eligible(first, snap, Some(ability)).then(|| self.remote(first)).flatten()
    }

    /// Who gives the ability now, in order: this gateway's own parts first (stage 6), then the helpers that are on the
    /// line, have declared it and are ready.
    /// The device the person chose for this ability goes first while it gives it now («Где работает»); the order as
    /// before otherwise.
    pub fn pick_all(&self, ability: Ability) -> Vec<Giver> {
        let snap = self.snap();
        let mut givers = Vec::new();
        if self.own.get().is_some_and(|own| own.gives_here(ability)) {
            givers.push(Giver::Itself);
        }
        if ability.sticky() {
            givers.extend(
                self.sticky(ability, &snap).filter(|remote| remote.up() && remote.gives(ability)).map(Giver::Helper),
            );
            return givers;
        }
        for entry in snap.list.iter().filter(|entry| self.eligible(entry, &snap, Some(ability))) {
            if let Some(remote) = self.remote(entry).filter(|remote| remote.up() && remote.gives(ability)) {
                givers.push(Giver::Helper(remote));
            }
        }
        if let Some(chosen) = self.chosen_giver(ability, &snap) {
            givers.retain(|giver| !giver.same(&chosen));
            givers.insert(0, chosen);
        }
        givers
    }

    /// The device chosen for an ability («Где работает», docs/plans/one-interface.md, stage 10), while it gives it now:
    /// this computer itself with its part there and answering, or a helper that may give (switched on, keyed, let out,
    /// not kept from it), is on the line and ready. None — none chosen, or it does not give it now.
    fn chosen_giver(&self, ability: Ability, snap: &Snapshot) -> Option<Giver> {
        if !CHOSEN_ABILITIES.contains(&ability) {
            return None;
        }
        let id = snap.chosen.get(ability.as_str())?;
        if id == SELF {
            let own = self.own.get()?;
            return (own.gives_here(ability) && !own.silent(ability)).then_some(Giver::Itself);
        }
        let entry = snap.list.iter().find(|entry| entry.id == *id)?;
        if !self.eligible(entry, snap, Some(ability)) {
            return None;
        }
        self.remote(entry).filter(|remote| remote.up() && remote.gives(ability)).map(Giver::Helper)
    }

    /// The device chosen for an ability, whether it gives it now or not.
    pub fn chosen(&self, ability: Ability) -> Option<String> {
        self.snap().chosen.get(ability.as_str()).cloned()
    }

    /// The cloud was chosen for a work on a speaker's hub («Кто распознаёт речь», «Голос»: docs/plans/hub-and-devices.md,
    /// stage 5): it goes before the computers that could do it, while it can. A computer keeps this choice itself
    /// (`ComputerSpeech`).
    pub fn cloud_chosen(&self, ability: Ability) -> bool {
        self.snap().chosen.get(ability.as_str()).map(String::as_str) == Some(BY_CLOUD)
    }

    /// Every ability's chosen device, by the ability's name.
    pub fn chosen_all(&self) -> BTreeMap<String, String> {
        self.snap().chosen.clone()
    }

    /// The chosen device's id while it gives the ability now: «Где сейчас» puts its road first.
    pub fn chosen_now(&self, ability: Ability) -> Option<String> {
        match self.chosen_giver(ability, &self.snap())? {
            Giver::Itself => Some(SELF.to_string()),
            Giver::Helper(remote) => Some(remote.id().to_string()),
        }
    }

    /// «Где работает»: a device for one ability — hearing, voice, the model —, or none (`device` None: the list's order
    /// alone). The device is this computer (`self`, where it has its own parts) or an entry of the list that does not
    /// refuse it: it may be away now — the home takes it again once it gives the ability. The cloud (`BY_CLOUD`) and
    /// Yandex (`BY_YANDEX`) are chosen by `put_in_charge` (charge.rs), which sees to all a choice needs.
    pub fn choose_device(&self, ability: Ability, device: Option<&str>, actor: Option<Actor>) -> Result<(), ApiError> {
        if !CHOSEN_ABILITIES.contains(&ability) {
            return Err(ApiError::bad_request(crate::tr!(placement::ability_hearing_voice)));
        }
        match device {
            None => {}
            Some(SELF) if self.own.get().is_none() => {
                return Err(ApiError::bad_request(crate::tr!(placement::this_device_does)));
            }
            Some(SELF) => {}
            Some(BY_CLOUD) if self.profile.station && ability != Ability::Model => {}
            Some(BY_YANDEX) if ability == Ability::Hearing => {}
            Some(id) => {
                let entry = self.entry(id).ok_or_else(no_such_helper)?;
                if entry.without.contains(&ability) {
                    return Err(ApiError::conflict(crate::tr!(services::this_is_not_taken, name = entry.name)));
                }
                let read = self.remote(&entry).filter(|remote| remote.status().is_some());
                if read.is_some_and(|remote| !remote.declares(ability)) {
                    return Err(ApiError::conflict(crate::tr!(services::name_does_not, name = entry.name)));
                }
            }
        }
        {
            let _writing = locked(&self.writing);
            let mut chosen = self.settings.peek(&HELPERS_CHOSEN)?.unwrap_or_default();
            let before = chosen.clone();
            match device {
                Some(id) => chosen.insert(ability.as_str().to_string(), id.to_string()),
                None => chosen.remove(ability.as_str()),
            };
            if chosen != before {
                self.settings.set(&HELPERS_CHOSEN, &chosen, actor.clone())?;
            }
            let snap = self.snap();
            *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Arc::new(Snapshot { list: snap.list.clone(), away: snap.away, pins: snap.pins.clone(), chosen });
        }
        tracing::info!("helpers: {} goes to {}", ability.as_str(), device.unwrap_or("the list's order"));
        self.changed(None, "chosen", actor);
        Ok(())
    }

    /// The first who gives the ability now.
    pub fn pick(&self, ability: Ability) -> Option<Giver> {
        self.pick_all(ability).into_iter().next()
    }

    /// The first who would give it, on the line or not: the first eligible helper that declares it, or that is not
    /// read yet.
    pub fn offer(&self, ability: Ability) -> Option<Giver> {
        if let Some(chosen) = self.chosen_giver(ability, &self.snap()) {
            return Some(chosen);
        }
        if self.own.get().is_some_and(|own| own.gives_here(ability)) {
            return Some(Giver::Itself);
        }
        if ability.sticky() {
            return self.sticky(ability, &self.snap()).map(Giver::Helper);
        }
        self.offering(ability).into_iter().next().map(Giver::Helper)
    }

    /// Every helper that would give the ability, on the line or not, in order: eligible, and declaring it or not read
    /// yet (one not read only may give it).
    pub fn offering(&self, ability: Ability) -> Vec<Arc<RemoteHelper>> {
        let snap = self.snap();
        snap.list
            .iter()
            .filter(|entry| self.eligible(entry, &snap, Some(ability)))
            .filter_map(|entry| self.remote(entry))
            .filter(|remote| remote.declares(ability))
            .collect()
    }

    /// The helper that gives it now; None when this gateway gives it itself, or nobody.
    pub fn pick_remote(&self, ability: Ability) -> Option<Arc<RemoteHelper>> {
        match self.pick(ability)? {
            Giver::Helper(remote) => Some(remote),
            Giver::Itself => None,
        }
    }

    /// The helpers together, for the registry: none to lean on, one of them on the line, or all away.
    pub fn state(&self) -> HomeServer {
        let snap = self.snap();
        let mut eligible =
            snap.list.iter().filter(|entry| self.eligible(entry, &snap, None) && !self.only_a_phone(entry)).peekable();
        if eligible.peek().is_none() {
            return HomeServer::None;
        }
        if eligible.any(|entry| self.remote(entry).is_some_and(|remote| remote.up())) {
            HomeServer::Up
        } else {
            HomeServer::Down
        }
    }

    /// Whether the helpers together are decided: none to lean on, one on the line, or every one with its first look.
    fn decided(&self, state: HomeServer) -> bool {
        if state != HomeServer::Down {
            return true;
        }
        let snap = self.snap();
        snap.list
            .iter()
            .filter(|entry| self.eligible(entry, &snap, None) && !self.only_a_phone(entry))
            .all(|entry| self.remote(entry).is_some_and(|remote| remote.state() != HelperState::Unknown))
    }

    /// Helpers switched on and keyed exist, and the regulator keeps them all out.
    fn shut(&self) -> bool {
        let snap = self.snap();
        let mut keyed = snap
            .list
            .iter()
            .filter(|entry| entry.enabled && self.secrets.has(&key_secret(&entry.id)) && !self.only_a_phone(entry))
            .peekable();
        keyed.peek().is_some() && keyed.all(|entry| !snap.away.lets(reach_of(entry)))
    }

    /// What «Свой» on the station would lack now: hearing and voice, from a helper or a cloud the regulator lets out —
    /// there is no Yandex in «Свой». None on a computer (it hears and speaks itself), and while there is no helper to
    /// lean on (then «Свой» has gone already).
    pub fn svoi_lacks(&self) -> Option<&'static str> {
        if !self.profile.station || self.state() == HomeServer::None {
            return None;
        }
        let (cloud_hearing, cloud_voice) = (self.cloud_hears(), self.cloud_speaks());
        let lacks = |ability: Ability, cloud: bool, not_ready: &'static str, none: &'static str| {
            if cloud || self.pick(ability).is_some() {
                return None;
            }
            Some(match self.offer(ability) {
                Some(Giver::Helper(remote)) if remote.up() => not_ready,
                Some(_) => AWAY,
                None => none,
            })
        };
        lacks(Ability::Hearing, cloud_hearing, HEARING_NOT_READY, NO_HEARING)
            .or_else(|| lacks(Ability::Voice, cloud_voice, VOICE_NOT_READY, NO_VOICE))
    }

    /// The aggregate after a look or a change, and «Свой» on the station as it goes: away — «Свой» gives way, saying
    /// why; on the line — it stays only with hearing and voice, and comes back after a minute when the switch out of it
    /// was the gateway's own. Only a decided aggregate counts: a quick refusal of one helper while another is still
    /// looked at decides nothing. No lock is held while the mode switches (it asks the gate, which asks here).
    fn settle(&self) {
        if !self.profile.station {
            return;
        }
        let state = self.state();
        if !self.decided(state) {
            return;
        }
        let changed = {
            let mut aggregate = locked(&self.aggregate);
            let changed = aggregate.state != Some(state);
            if changed {
                aggregate.state = Some(state);
                aggregate.up_since = (state == HomeServer::Up).then(Instant::now);
            }
            changed
        };
        // The cloud hears and speaks for the station (docs/plans/speaker-alone.md): «Свой» stays on it. When the cloud
        // was DuoWave's and it is closed, that is the reason said: DuoWave's return then brings «Свой» back.
        let cloud = self.cloud_hears() && self.cloud_speaks();
        let closed = self.cloud.get().and_then(|cloud| cloud.closed_reason());
        match state {
            HomeServer::Down if changed && !cloud => self.leave_svoi(closed.unwrap_or(AWAY)),
            HomeServer::None if changed && !cloud => {
                self.leave_svoi(closed.unwrap_or(if self.shut() { SHUT } else { AWAY }))
            }
            HomeServer::Up => match self.svoi_lacks() {
                Some(reason) => self.leave_svoi(reason),
                None => self.maybe_return(),
            },
            _ => {}
        }
    }

    /// DuoWave's hearing or voice closed, or serves again (its budget, its plan: docs/plans/cloud-subscription.md,
    /// stage 2). A station in «Свой» has no Yandex to fall back on: while nothing of the home gives the part, «Свой»
    /// gives way to «Вместе» saying why, and comes back once DuoWave serves, if that switch was the gateway's own.
    pub fn cloud_moved(&self) {
        if !self.profile.station {
            return;
        }
        let closed = self.cloud.get().and_then(|cloud| cloud.closed_reason());
        if self.state() == HomeServer::Up {
            // Helpers on the line: a part one of them gives is given, the cloud's or not.
            match self.svoi_lacks() {
                Some(reason) => self.leave_svoi(closed.unwrap_or(reason)),
                None => self.maybe_return(),
            }
            return;
        }
        match closed {
            Some(reason) => self.leave_svoi(reason),
            None if self.cloud_hears() && self.cloud_speaks() => self.return_for_duowave(),
            None => {}
        }
    }

    /// «Свой» back on DuoWave's hearing and voice, when it was left for them.
    fn return_for_duowave(&self) {
        let Some(modes) = self.modes.get() else { return };
        if !modes.state().auto.is_some_and(|auto| FOR_DUOWAVE.contains(&auto.reason.as_str())) {
            return;
        }
        match modes.return_by_itself(DUOWAVE_BACK) {
            Ok(true) => tracing::info!("mode: «Свой» is back by itself: {DUOWAVE_BACK}"),
            Ok(false) => {}
            Err(error) => tracing::warn!("mode: «Свой» not back: {}", error.message),
        }
    }

    /// «Свой» gives way to «Вместе», kept as the gateway's own switch, with why.
    fn leave_svoi(&self, reason: &str) {
        let Some(modes) = self.modes.get() else { return };
        match modes.leave_by_itself(PanelMode::Own, PanelMode::Gateway, reason) {
            Ok(true) => tracing::warn!("mode: «Свой» → «Шлюз» by itself: {reason}"),
            Ok(false) => {}
            Err(error) => tracing::warn!("mode: «Свой» not left: {}", error.message),
        }
    }

    /// A minute of the helpers on the line: «Свой» back, if the switch out of it was the gateway's own — never while it
    /// would lack hearing or voice there.
    fn maybe_return(&self) {
        let Some(modes) = self.modes.get() else { return };
        let long_enough = locked(&self.aggregate).up_since.is_some_and(|since| since.elapsed() >= RETURN_AFTER);
        if !long_enough || self.svoi_lacks().is_some() {
            return;
        }
        let left_for = modes.state().auto.map(|auto| auto.reason);
        let left_for = left_for.as_deref().unwrap_or_default();
        // Left for DuoWave, and a helper gives the parts now while DuoWave is still closed: the helper is the reason.
        let duowave_serves = self.cloud.get().is_some_and(|cloud| {
            use crate::speech::cloud_speech::Part;
            (cloud.by_duowave(Part::Hearing) || cloud.by_duowave(Part::Voice)) && cloud.closed_reason().is_none()
        });
        let reason = match left_for {
            reason if FOR_DUOWAVE.contains(&reason) && duowave_serves => DUOWAVE_BACK,
            reason if FOR_DUOWAVE.contains(&reason) || FOR_A_PART.contains(&reason) => GIVEN,
            _ => BACK,
        };
        match modes.return_by_itself(reason) {
            Ok(true) => tracing::info!("mode: «Свой» is back by itself: {reason}"),
            Ok(false) => {}
            Err(error) => tracing::warn!("mode: «Свой» not back: {}", error.message),
        }
    }

    /// For tests: the helpers have been on the line this long longer.
    #[cfg(test)]
    pub(crate) fn age_up(&self, by: Duration) {
        let mut aggregate = locked(&self.aggregate);
        aggregate.up_since = aggregate.up_since.and_then(|since| since.checked_sub(by));
    }

    /// The plugins', the history's and the catalog's way to a helper (`HomeLink`): the address and the key of the one
    /// that gives the ability now; none while this gateway gives it itself, or nobody does.
    pub fn link_for(self: &Arc<Self>, ability: Ability) -> Arc<dyn crate::plugins::controller::HomeLink> {
        Arc::new(AbilityLink { helpers: Arc::downgrade(self), ability })
    }

    /// One read-modify-write of the list under `writing`, from the list as stored: a list that does not read is never
    /// written over. The change says None when there is nothing to write, and an error writes nothing. The snapshot
    /// follows at once.
    pub fn write<T>(
        &self,
        actor: Option<Actor>,
        change: impl FnOnce(&mut Vec<HelperSetting>) -> Result<Option<T>, ApiError>,
    ) -> Result<Option<T>, ApiError> {
        let _writing = locked(&self.writing);
        let mut list = self.settings.peek(&HELPERS)?.unwrap_or_default();
        let Some(done) = change(&mut list)? else { return Ok(None) };
        self.settings.set(&HELPERS, &list, actor)?;
        let snap = self.snap();
        *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Arc::new(Snapshot { list, away: snap.away, pins: snap.pins.clone(), chosen: snap.chosen.clone() });
        Ok(Some(done))
    }

    /// The list and the pins read now. Whatever writes both asks first, before anything it cannot take back — a
    /// pairing's key spent at its helper, a `bye`, an entry gone —: neither is ever written over when it does not read
    /// (`write`, `set_pin`), so such a change would stop half done.
    fn writable(settings: &SettingsService) -> Result<(), ApiError> {
        if settings.peek(&HELPERS).is_ok() && settings.peek(&HELPER_PINS).is_ok() {
            return Ok(());
        }
        Err(ApiError::unavailable(crate::tr!(placement::list_of_turbo)))
    }

    /// A linked entry's pin, or none: one read-modify-write of the pins as stored — pins that do not read are never
    /// written over, as the list's (`write`). The snapshot follows at once.
    fn set_pin(&self, id: &str, pin: Option<HelperPin>) -> Result<(), ApiError> {
        let _writing = locked(&self.writing);
        let mut pins = self.settings.peek(&HELPER_PINS)?.unwrap_or_default();
        let changed = match pin {
            Some(pin) => pins.insert(id.to_string(), pin.clone()) != Some(pin),
            None => pins.remove(id).is_some(),
        };
        if changed {
            self.settings.set(&HELPER_PINS, &pins, None)?;
        }
        let snap = self.snap();
        if snap.pins != pins {
            *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Arc::new(Snapshot { list: snap.list.clone(), away: snap.away, pins, chosen: snap.chosen.clone() });
        }
        Ok(())
    }

    /// After a change: the runtime pruned, the links as they may run now, the pair's door mirrored into its old
    /// setting, the events, the aggregate.
    fn changed(&self, id: Option<&str>, change: &str, actor: Option<Actor>) {
        self.prune();
        self.links();
        self.events.emit(GatewayEvent::HelpersChanged {
            id: id.map(str::to_string),
            change: change.to_string(),
            actor: actor.clone(),
        });
        if id == Some(HOME_COMPUTER) {
            let configured = self.entry(HOME_COMPUTER).is_some_and(|entry| entry.enabled)
                && self.secrets.has(&key_secret(HOME_COMPUTER));
            self.events.emit(GatewayEvent::HomeServerChanged { configured, actor });
        }
        self.settle();
    }

    /// The look at a helper not in the list yet: its address, its key, what it gives — checked before anything is
    /// stored. The draft entry and the status its look read.
    async fn look_first(&self, input: &AddInput) -> Result<(HelperSetting, String, HelperStatus), ApiError> {
        let url = helper_url(&input.url)?;
        let home = is_local_url(Some(&url));
        if url.starts_with("http://") && !home {
            return Err(ApiError::bad_request(crate::tr!(placement::plain_http_works)));
        }
        let key = input.key.trim().to_string();
        if key.is_empty() {
            return Err(ApiError::bad_request(crate::tr!(placement::turbo_s_connection)));
        }
        let kind = match input.kind {
            Some(HelperKind::Home) if !home => {
                return Err(ApiError::bad_request(crate::tr!(placement::turbo_at_address)))
            }
            Some(kind) => kind,
            None if home => HelperKind::Home,
            None => HelperKind::Own,
        };
        let name = input.name.as_deref().map(helper_name).transpose()?;
        let draft = HelperSetting {
            id: String::new(),
            name: name.unwrap_or_default(),
            url,
            kind,
            enabled: true,
            without: sorted(input.without.iter().copied()),
            helper_id: None,
            os: None,
            form: None,
            program: None,
            also: Vec::new(),
            dial: None,
        };
        let remote = RemoteHelper::new(&draft, key.clone(), &self.config, self.identity.clone(), self.local.clone());
        let status = remote.look().await.map_err(ApiError::bad_gateway)?;
        let named = status.contract.helper.id.clone();
        if !named.is_empty() && self.me().as_deref() == Some(named.as_str()) {
            return Err(ApiError::conflict(crate::tr!(placement::this_is_this)));
        }
        let mut draft = draft;
        draft.helper_id = (!named.is_empty()).then_some(named);
        if draft.name.is_empty() {
            // Read cleaned and short already (contract.rs).
            let told = status.contract.helper.name.clone();
            draft.name = if told.is_empty() { crate::tr!(placement::turbo) } else { told };
        }
        self.listed_already(&draft, &self.snap().list, input.replace.as_deref())?;
        Ok((draft, key, status))
    }

    /// The same address or the same helper is in the list already — the entry «Подключить заново» renews aside, which
    /// must be there.
    fn listed_already(
        &self,
        draft: &HelperSetting,
        list: &[HelperSetting],
        replace: Option<&str>,
    ) -> Result<(), ApiError> {
        if let Some(replace) = replace {
            if !list.iter().any(|entry| entry.id == replace) {
                return Err(no_such_helper());
            }
        }
        let same = list
            .iter()
            .filter(|entry| Some(entry.id.as_str()) != replace)
            .find(|entry| entry.url == draft.url || (draft.helper_id.is_some() && entry.helper_id == draft.helper_id));
        match same {
            Some(entry) => Err(ApiError::conflict(crate::tr!(placement::this_turbo_is, name = entry.name))),
            None => Ok(()),
        }
    }

    /// What a pairing would do to the list (stage 7): which entry it renews — the one `replace` names, or the one of
    /// the same helper whose pin is the very certificate or name this pairing saw —; none for a new entry. The pair's
    /// door `home-computer` is never one.
    pub fn matched(&self, replace: Option<&str>, paired: &Paired) -> Result<Option<String>, ApiError> {
        let snap = self.snap();
        if let Some(replace) = replace {
            let entry = snap.list.iter().find(|entry| entry.id == replace).ok_or_else(no_such_helper)?;
            if entry.id == HOME_COMPUTER {
                return Err(listed(&entry.name));
            }
            return Ok(Some(entry.id.clone()));
        }
        Ok(snap
            .list
            .iter()
            .filter(|entry| entry.id != HOME_COMPUTER)
            .find(|entry| {
                entry.helper_id.as_deref() == Some(paired.helper.id.as_str())
                    && snap.pins.get(&entry.id).is_some_and(|pin| same_pin(pin, &paired.pin))
            })
            .map(|entry| entry.id.clone()))
    }

    /// What a pairing checks before it spends anything (`link::pair`, before `ok`): the helper is not this gateway
    /// itself, nor the pair's door `home-computer` (D27), nor another entry's helper — unless `replace` names that
    /// entry or the pin is the one stored for it —, and the list and the pins read now (`writable`): the key is never
    /// spent for an entry that could not be stored. A relay (its status declares `panel`, stage 3) is refused on a
    /// station, and while another relay carries the panel (one at a time).
    pub fn pair_check(
        &self,
        replace: Option<String>,
    ) -> impl Fn(&HelperIdentity, &HelperPin, &Value) -> Result<(), ApiError> + Send + Sync + 'static {
        let snap = self.snap();
        let me = self.me();
        let settings = self.settings.clone();
        let station = self.profile.station;
        let remotes = locked(&self.remotes).clone();
        let relays: Vec<(String, String, Option<String>)> = snap
            .list
            .iter()
            .filter(|entry| {
                remotes
                    .get(&entry.id)
                    .and_then(|remote| remote.status())
                    .is_some_and(|status| status.contract.declares(Ability::Panel))
            })
            .map(|entry| (entry.id.clone(), entry.name.clone(), entry.helper_id.clone()))
            .collect();
        move |helper: &HelperIdentity, pin: &HelperPin, status: &Value| {
            if helper.id.is_empty() {
                return Err(ApiError::bad_gateway(crate::tr!(placement::this_address_is)));
            }
            if me.as_deref() == Some(helper.id.as_str()) {
                return Err(ApiError::conflict(crate::tr!(placement::this_is_this)));
            }
            if let Some(replace) = replace.as_deref() {
                let entry = snap.list.iter().find(|entry| entry.id == replace).ok_or_else(no_such_helper)?;
                if entry.id == HOME_COMPUTER {
                    return Err(listed(&entry.name));
                }
            }
            for entry in snap.list.iter().filter(|entry| entry.helper_id.as_deref() == Some(helper.id.as_str())) {
                let same = snap.pins.get(&entry.id).is_some_and(|stored| same_pin(stored, pin));
                if entry.id == HOME_COMPUTER || (replace.as_deref() != Some(entry.id.as_str()) && !same) {
                    return Err(listed(&entry.name));
                }
            }
            if HelperStatus::read(status).is_some_and(|status| status.contract.declares(Ability::Panel)) {
                if station {
                    return Err(ApiError::conflict(crate::tr!(placement::hub_on_speaker)));
                }
                let other = relays.iter().find(|(id, _, helper_id)| {
                    replace.as_deref() != Some(id.as_str()) && helper_id.as_deref() != Some(helper.id.as_str())
                });
                if let Some((_, name, _)) = other {
                    return Err(ApiError::conflict(crate::tr!(placement::remote_panel_already, name = name)));
                }
            }
            Helpers::writable(&settings)
        }
    }

    /// A helper paired over the link, stored: a re-pairing (`matched`) renews that entry's address, key and pin and
    /// keeps its name and «Не брать у него…»; else a new entry, last in the list, whose helper id is fixed. Its id and
    /// the entry it matched. Its link starts, and its first outcome is awaited a moment.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_linked(
        &self,
        url: &str,
        name: Option<String>,
        kind: Option<HelperKind>,
        without: Vec<Ability>,
        replace: Option<String>,
        paired: Paired,
        actor: Option<Actor>,
    ) -> Result<(String, Option<String>), ApiError> {
        let key = paired.key.clone().ok_or_else(|| ApiError::internal("helpers: a pairing without its key"))?;
        let home = is_local_url(Some(url));
        let relay = HelperStatus::read(&paired.status).and_then(|status| PanelDetails::of(&status.contract));
        let kind = match kind {
            Some(HelperKind::Home) if !home => {
                return Err(ApiError::bad_request(crate::tr!(placement::turbo_at_address)))
            }
            Some(kind) => kind,
            None if home => HelperKind::Home,
            // A relay told no kind is the DuoWave cloud's (stage 3); a relay of one's own comes with its code.
            None if relay.is_some() => HelperKind::Cloud,
            None => HelperKind::Own,
        };
        let name = name.as_deref().map(helper_name).transpose()?;
        let matched = self.matched(replace.as_deref(), &paired)?;
        // Read just now by the pairing's check; asked again before the old link's `bye`.
        Helpers::writable(&self.settings)?;
        let id = match &matched {
            Some(id) => {
                // The client its old key was: let go at its helper over the old link.
                self.say_bye(id);
                // Its key first, then its pin, then the entry: never an entry with a pin and no key.
                self.secrets.set(&key_secret(id), Some(&key))?;
                self.set_pin(id, Some(paired.pin.clone()))?;
                self.write(actor.clone(), |list| {
                    let entry = list.iter_mut().find(|entry| entry.id == *id).ok_or_else(no_such_helper)?;
                    entry.url = url.to_string();
                    entry.helper_id = Some(paired.helper.id.clone());
                    if entry.kind == HelperKind::Home && !home {
                        entry.kind = HelperKind::Own;
                    }
                    Ok(Some(()))
                })?;
                tracing::info!("helpers: «{id}» paired again at {url}");
                self.changed(Some(id), "updated", actor);
                id.clone()
            }
            None => {
                let told = clean_name(&paired.helper.name).chars().take(NAME_MAX).collect::<String>();
                let mut draft = HelperSetting {
                    id: String::new(),
                    name: name.unwrap_or(if told.is_empty() { crate::tr!(placement::turbo) } else { told }),
                    url: url.to_string(),
                    kind,
                    enabled: true,
                    without: sorted(without.iter().copied()),
                    helper_id: Some(paired.helper.id.clone()),
                    os: None,
                    form: None,
                    program: None,
                    also: Vec::new(),
                    dial: None,
                };
                let id = loop {
                    let id = format!("{}-{}", kind.as_str(), crate::utils::ids::random_hex(4));
                    if self.entry(&id).is_none() {
                        break id;
                    }
                };
                draft.id = id.clone();
                self.secrets.set(&key_secret(&id), Some(&key))?;
                self.set_pin(&id, Some(paired.pin.clone()))?;
                self.write(actor.clone(), |list| {
                    list.push(draft.clone());
                    Ok(Some(()))
                })?;
                tracing::info!("helpers: «{id}» paired at {url}");
                self.changed(Some(&id), "added", actor);
                id
            }
        };
        // A relay's outside name, as the pairing gave it.
        if let Some(relay) = &relay {
            locked(&self.outside_told)
                .insert(id.clone(), OutsideTold { names: relay.names.clone(), ..OutsideTold::default() });
            self.outside_event(&id, relay.name(), "given", None, relay.links);
        }
        // What it gives, as the pairing read it; its link comes up in a moment.
        if let Some(remote) = self.entry(&id).and_then(|entry| self.remote(&entry)) {
            remote.linked_seen(&LinkNews::Status(paired.status.clone()));
            if let Some(link) = remote.link() {
                link.settled(Duration::from_secs(5)).await;
            }
        }
        Ok((id, matched))
    }

    /// A pairing's probe as the panel shows it: the helper as it would be listed.
    pub fn paired_view(&self, url: &str, name: Option<&str>, kind: Option<HelperKind>, paired: &Paired) -> HelperView {
        let home = is_local_url(Some(url));
        let kind = kind.unwrap_or(if home { HelperKind::Home } else { HelperKind::Own });
        let told = clean_name(&paired.helper.name).chars().take(NAME_MAX).collect::<String>();
        let draft = HelperSetting {
            id: String::new(),
            name: name.map(clean_name).filter(|name| !name.is_empty()).unwrap_or(told),
            url: url.to_string(),
            kind,
            enabled: true,
            without: Vec::new(),
            helper_id: Some(paired.helper.id.clone()),
            os: None,
            form: None,
            program: None,
            also: Vec::new(),
            dial: None,
        };
        let mut view = self.view_of(&draft, &Snapshot::default(), None);
        view.state = HelperState::Up;
        view.allowed = self.lets(reach_of(&draft));
        view.link = Some(LinkView::of(&paired.pin, Some(LinkState::Up { since: crate::utils::time::now_iso() })));
        if let Some(status) = HelperStatus::read(&paired.status) {
            fill_status(&mut view, &status);
        }
        view
    }

    /// «До сохранения шлюз проверяет…»: the look and the checks of `add`, nothing stored — the helper as it would show.
    pub async fn probe(&self, input: &AddInput) -> Result<HelperView, ApiError> {
        let (draft, _, status) = self.look_first(input).await?;
        let mut view = self.view_of(&draft, &Snapshot::default(), None);
        view.state = HelperState::Up;
        view.allowed = self.lets(reach_of(&draft));
        fill_status(&mut view, &status);
        Ok(view)
    }

    /// A new helper, checked first (its address, its key, what it gives); last in the list. Its id. With `replace`
    /// («Подключить заново») that entry is renewed instead — its address, key and helper; its name, its kind at home and
    /// «Не брать у него…» kept, a link it had let go.
    pub async fn add(&self, input: AddInput, actor: Option<Actor>) -> Result<String, ApiError> {
        let (mut draft, key, status) = self.look_first(&input).await?;
        if let Some(id) = input.replace.clone() {
            // Its pin goes too: nothing changes unless both read.
            Helpers::writable(&self.settings)?;
            self.write(actor.clone(), |list| {
                self.listed_already(&draft, list, Some(&id))?;
                let entry = list.iter_mut().find(|entry| entry.id == id).ok_or_else(no_such_helper)?;
                self.secrets.set(&key_secret(&id), Some(&key))?;
                entry.url = draft.url.clone();
                entry.helper_id = draft.helper_id.clone();
                if entry.kind == HelperKind::Home && reach_of(&draft) != Reach::Home {
                    entry.kind = draft.kind;
                }
                Ok(Some(()))
            })?;
            // A link it had: the client of its old key let go at that helper.
            self.say_bye(&id);
            self.set_pin(&id, None)?;
            if let Some(remote) = self.entry(&id).and_then(|entry| self.remote(&entry)) {
                remote.seen(&Ok(status));
            }
            tracing::info!("helpers: «{id}» renewed at {}", draft.url);
            self.changed(Some(&id), "updated", actor);
            return Ok(id);
        }
        let id = self
            .write(actor.clone(), |list| {
                self.listed_already(&draft, list, None)?;
                let id = loop {
                    let id = format!("{}-{}", draft.kind.as_str(), crate::utils::ids::random_hex(4));
                    if !list.iter().any(|entry| entry.id == id) {
                        break id;
                    }
                };
                draft.id = id.clone();
                // Its key first: an entry is never stored without it.
                self.secrets.set(&key_secret(&id), Some(&key))?;
                list.push(draft.clone());
                Ok(Some(id))
            })?
            .ok_or_else(|| ApiError::internal("helpers: nothing added"))?;
        // It answered just now: on the line already, with what it read. One the regulator keeps out keeps what it
        // declares, not the watch: let out, it gives after a look.
        if let Some(remote) = self.remote(&draft) {
            remote.seen(&Ok(status));
            if self.kept_out(&id) {
                remote.reset();
            }
        }
        tracing::info!("helpers: «{id}» added at {}", draft.url);
        self.changed(Some(&id), "added", actor);
        Ok(id)
    }

    /// The name, the switch, what is not taken from it.
    pub fn update(&self, id: &str, change: Change, actor: Option<Actor>) -> Result<(), ApiError> {
        let name = change.name.as_deref().map(helper_name).transpose()?;
        let mut switched = false;
        let changed = self.write(actor.clone(), |list| {
            let entry = list.iter_mut().find(|entry| entry.id == id).ok_or_else(no_such_helper)?;
            let before = entry.clone();
            if let Some(name) = &name {
                entry.name = name.clone();
            }
            if let Some(on) = change.enabled {
                switched = entry.enabled != on;
                entry.enabled = on;
            }
            if let Some(without) = &change.without {
                entry.without = sorted(without.iter().copied());
            }
            Ok((*entry != before).then_some(()))
        })?;
        if changed.is_none() {
            return Ok(());
        }
        if switched {
            if let Some(remote) = locked(&self.remotes).get(id) {
                remote.reset();
            }
        }
        self.changed(Some(id), "updated", actor);
        Ok(())
    }

    /// The order of the list: every stored id once.
    pub fn order(&self, ids: &[String], actor: Option<Actor>) -> Result<(), ApiError> {
        let wrong = || ApiError::bad_request(crate::tr!(placement::ids_every_turbo));
        self.write(actor.clone(), |list| {
            let mut asked: Vec<&String> = ids.iter().collect();
            asked.sort();
            asked.dedup();
            let mut stored: Vec<&String> = list.iter().map(|entry| &entry.id).collect();
            stored.sort();
            if asked.len() != ids.len() || asked != stored {
                return Err(wrong());
            }
            let mut ordered = Vec::with_capacity(list.len());
            for id in ids {
                if let Some(at) = list.iter().position(|entry| entry.id == *id) {
                    ordered.push(list.remove(at));
                }
            }
            *list = ordered;
            Ok(Some(()))
        })?;
        self.changed(None, "order", actor);
        Ok(())
    }

    /// The entry and its key; for the pair's door also the old setting and its key (the mirror). A linked helper
    /// hears `bye` first (it forgets this home), and its pin goes — nothing goes unless the list and the pins read.
    pub fn remove(&self, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        self.remove_as(id, actor, "removed")
    }

    /// A phone that dialed in asks to be removed (`bye` on its link, the phones' note of 17.12, point 3): its entry goes
    /// as «Удалить» takes it, by its own person, whatever their role. Any other entry stays: a Турбо is removed in the
    /// panel. Whether it went.
    pub fn leave(&self, id: &str) -> bool {
        if !self.is_phone(id) {
            return false;
        }
        let actor = match self.up_person(id) {
            UpPerson::Bound { person, device } => {
                let origin = crate::platform::http::caller::bound_origin(id, person, &device, false);
                Some(Actor::from(&origin.principal))
            }
            UpPerson::Named | UpPerson::Nobody => None,
        };
        match self.remove_as(id, actor, "left") {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("helpers: the phone «{id}» asked to leave, not removed: {}", error.message);
                false
            }
        }
    }

    /// An entry removed; `why` goes into the journal's `device.removed` of a device that dialed in: `removed` by a
    /// person in the panel, `left` by the phone itself.
    fn remove_as(&self, id: &str, actor: Option<Actor>, why: &str) -> Result<(), ApiError> {
        Helpers::writable(&self.settings)?;
        let relay = locked(&self.remotes)
            .get(id)
            .and_then(|remote| remote.status())
            .and_then(|status| PanelDetails::of(&status.contract));
        let computer = self.entry(id).and_then(|entry| entry.helper_id);
        let dialed = self.write(actor.clone(), |list| {
            let at = list.iter().position(|entry| entry.id == id).ok_or_else(no_such_helper)?;
            let removed = list.remove(at);
            Ok(Some(removed.dial.is_some()))
        })?;
        self.say_bye(id);
        self.set_pin(id, None)?;
        self.secrets.delete(&key_secret(id))?;
        self.forget_chosen(id);
        if let Some(computer) = computer.filter(|computer| !self.named(computer)) {
            computer::forget(&self.settings, &computer);
        }
        tracing::info!("helpers: «{id}» removed");
        if let Some(relay) = relay {
            locked(&self.outside_told).remove(id);
            self.outside_event(id, relay.name(), "removed", None, 0);
        }
        if dialed == Some(true) {
            use crate::course::{kinds, person, Event, How, DUOWAVE, NONE};
            let who = actor.as_ref().map(|actor| person(&actor.id)).unwrap_or_else(|| DUOWAVE.to_string());
            let how = if actor.is_some() { How::Said } else { How::Seen };
            let event = Event::new(NONE, kinds::DEVICE_REMOVED, &who, how).data(json!({ "device": id, "why": why }));
            self.settings.course().write(event);
        }
        self.changed(Some(id), "removed", actor);
        Ok(())
    }

    /// A device chosen for abilities («Где работает») goes with its entry: those abilities go by the order again.
    fn forget_chosen(&self, id: &str) {
        let _writing = locked(&self.writing);
        let Ok(Some(mut chosen)) = self.settings.peek(&HELPERS_CHOSEN) else { return };
        let before = chosen.len();
        chosen.retain(|_, device| device != id);
        if chosen.len() == before {
            return;
        }
        if let Err(error) = self.settings.set(&HELPERS_CHOSEN, &chosen, None) {
            tracing::warn!("helpers: the devices chosen for «{id}» are kept: {}", error.message);
            return;
        }
        let snap = self.snap();
        *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Arc::new(Snapshot { list: snap.list.clone(), away: snap.away, pins: snap.pins.clone(), chosen });
    }

    /// The regulator.
    pub fn set_away(&self, away: Away, actor: Option<Actor>) -> Result<(), ApiError> {
        // The hub stays where the regulator lets it (docs/plans/self-host.md, 2.4): a regulator that would keep it out
        // of where it is now is refused with what to do first.
        crate::home::hub_move::regulator_fits(away, crate::home::hub_move::place(&self.settings, &self.config))?;
        let before = {
            let _writing = locked(&self.writing);
            self.settings.set(&AWAY_SETTING, &away, actor.clone())?;
            let before = self.snap();
            let (list, pins, chosen) = (before.list.clone(), before.pins.clone(), before.chosen.clone());
            *self.snapshot.write().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Arc::new(Snapshot { list, away, pins, chosen });
            before
        };
        self.forget_crossed(&before);
        tracing::info!("helpers: the regulator is at «{}»", serde_json::to_value(away).unwrap_or_default());
        self.events.emit(GatewayEvent::HelpersChanged { id: None, change: "away".into(), actor });
        // A link to a helper the regulator keeps out closes; one it lets out again opens.
        self.links();
        self.settle();
        Ok(())
    }

    /// One helper as the panel shows it; `twin` names the earlier entry it is the same as.
    fn view_of(&self, entry: &HelperSetting, snap: &Snapshot, twin: Option<&HelperSetting>) -> HelperView {
        let remote = (!entry.id.is_empty()).then(|| self.remote(entry)).flatten();
        let allowed = snap.away.lets(reach_of(entry));
        let mut view = HelperView {
            id: entry.id.clone(),
            name: crate::core::identity::home::name_for_reader(&entry.name),
            kind: entry.kind,
            builtin: false,
            url: entry.dial.is_none().then(|| entry.url.clone()),
            enabled: entry.enabled,
            without: entry.without.clone(),
            key: (!entry.id.is_empty()).then(|| self.secrets.mask(&key_secret(&entry.id))),
            state: HelperState::Unknown,
            since: None,
            error: None,
            allowed,
            contract: None,
            helper: None,
            version: entry.program.clone(),
            os: entry.os.clone(),
            form: entry.form.clone(),
            outside: None,
            abilities: Vec::new(),
            link: snap.pins.get(&entry.id).map(|pin| LinkView::of(pin, None)),
            dial: entry.dial.clone(),
            relay: false,
        };
        let Some(remote) = remote else {
            if !entry.id.is_empty() {
                view.error = Some(crate::tr!(placement::no_key_for));
            }
            return view;
        };
        if let Some(status) = remote.status() {
            fill_status(&mut view, &status);
        }
        if let Some(pin) = remote.pin() {
            view.link = Some(LinkView::of(pin, remote.link_state()));
        }
        if let Some(earlier) = twin {
            view.state = HelperState::Twin;
            view.error = Some(crate::tr!(placement::same_turbo_as, name = earlier.name));
        } else if self.is_self(entry) {
            view.state = HelperState::Itself;
        } else if !entry.enabled {
            view.state = HelperState::Off;
        } else if allowed {
            view.state = remote.state();
            view.since = remote.since();
            view.error = remote.error().map(|error| crate::core::tx_dyn(&error));
        }
        view.outside = remote.outside().filter(|_| view.state == HelperState::Up);
        view
    }

    /// Every entry as the panel shows it, in the list's order — on a computer that takes its own parts from itself,
    /// after its built-in helper.
    pub fn views(&self) -> Vec<HelperView> {
        let snap = self.snap();
        let own = self.own.get().map(|own| own_view(own.as_ref()));
        own.into_iter()
            .chain(snap.list.iter().map(|entry| self.view_of(entry, &snap, self.twin_of(entry, &snap))))
            .collect()
    }

    /// `/health` `placement.helpers`: the regulator and each helper in brief — what it declares and is not kept from,
    /// and whether the regulator lets it out (`allowed`, judged as the gateway judges it: by its kind and its address).
    pub fn health(&self) -> Value {
        // Who each computer of the home is (0.18.2): a Turbo finds its own entry by its id and keeps only that one's
        // address right (placement/watch.rs, `own_entry`) — a home may have several Turbos.
        let named: BTreeMap<String, String> = self
            .list()
            .into_iter()
            .filter(|entry| entry.kind == HelperKind::Home)
            .filter_map(|entry| Some((entry.id, entry.helper_id?)))
            .collect();
        let list: Vec<Value> = self
            .views()
            .into_iter()
            .map(|view| {
                let abilities: Abilities = view
                    .abilities
                    .iter()
                    .map(|ability| ability.id)
                    .filter(|ability| !view.without.contains(ability))
                    .collect();
                let mut brief = json!({
                    "id": view.id, "name": view.name, "kind": view.kind, "enabled": view.enabled,
                    "state": view.state, "allowed": view.allowed, "abilities": abilities,
                });
                if view.builtin {
                    brief["builtin"] = Value::Bool(true);
                }
                if let Some(since) = view.since {
                    brief["since"] = Value::String(since);
                }
                // No address in the brief: a tag of it, by which the computer knows its own is right.
                if let Some(helper_id) = named.get(&view.id) {
                    brief["helperId"] = Value::String(helper_id.clone());
                    brief["urlTag"] = view.url.as_deref().map(url_tag).map(Value::String).unwrap_or(Value::Null);
                    brief["without"] = json!(door::to_legacy(&view.without));
                }
                brief
            })
            .collect();
        // `perComputer`: this station keeps a Turbo per computer (0.18.2) — a computer not in the list is none of its.
        json!({ "away": self.away(), "list": list, "perComputer": true })
    }

    /// `/health` `placement.homeServer`, the old shape a 0.11 computer reads: the pair's door, while its key is stored.
    pub fn pair_view(&self) -> Option<Value> {
        let entry = self.entry(HOME_COMPUTER)?;
        if !self.secrets.has(&key_secret(HOME_COMPUTER)) {
            return None;
        }
        let remote = self.remote(&entry);
        let state = if !entry.enabled {
            HomeServer::None
        } else if self.door_up(&entry) {
            HomeServer::Up
        } else {
            HomeServer::Down
        };
        Some(json!({
            "url": entry.url,
            "enabled": entry.enabled,
            // Who the door's computer said it is at its last look: that computer knows itself by it and brings its
            // new address when its network changes (placement/watch.rs, `keep_links`).
            "helperId": entry.helper_id,
            "state": state,
            "since": remote.as_ref().and_then(|remote| remote.since()),
            "error": remote.as_ref().and_then(|remote| remote.error()).map(|error| crate::core::tx_dyn(&error)),
            "without": door::to_legacy(&entry.without),
        }))
    }
}

/// The news that a helper gives something else, or is ready otherwise: the registry reads it again.
const CONTRACT: &str = "contract";
/// The news that only the model or the voice it works with changed: the panels name another.
const MODELS: &str = "models";
/// The news that a device left the home or came back, or named its system: its picture on the scheme of the home.
const DEVICE: &str = "device";

/// What a contract declares and how ready, for «what it declares changed».
fn declared_of(contract: &Contract) -> (String, Vec<(Ability, bool)>) {
    (contract.helper.id.clone(), contract.abilities.iter().map(|state| (state.id, state.ready)).collect())
}

/// What it recognizes speech with and speaks with, by the names of its status.
fn works_with(contract: &Contract) -> Vec<Option<&serde_json::Value>> {
    let parts = contract.abilities.iter().filter(|state| matches!(state.id, Ability::Hearing | Ability::Voice));
    parts.flat_map(|state| ["title", "name", "model", "voice"].map(|name| state.details.get(name))).collect()
}

/// What of a helper's word on itself is news after a look.
fn news_of(before: Option<&Contract>, after: Option<&Contract>) -> Option<&'static str> {
    let after = after?;
    if before.map(declared_of) != Some(declared_of(after)) {
        return Some(CONTRACT);
    }
    (before.map(works_with) != Some(works_with(after))).then_some(MODELS)
}

fn no_such_helper() -> ApiError {
    ApiError::not_found(crate::tr!(placement::no_such_turbo))
}

fn listed(name: &str) -> ApiError {
    ApiError::conflict(crate::tr!(placement::this_turbo_is, name = name))
}

/// A helper's address as stored: http or https, a host, no query or fragment, no trailing `/`.
fn helper_url(text: &str) -> Result<String, ApiError> {
    let bad = || ApiError::bad_request(crate::tr!(placement::turbo_s_address));
    let parsed = url::Url::parse(text.trim()).map_err(|_| bad())?;
    let host = parsed.host_str().filter(|host| !host.is_empty()).ok_or_else(bad)?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(bad());
    }
    let port = parsed.port().map(|port| format!(":{port}")).unwrap_or_default();
    Ok(format!("{}://{host}{port}{}", parsed.scheme(), parsed.path().trim_end_matches('/')))
}

/// A helper's name as a person gave it: cleaned, 1–60 characters.
fn helper_name(text: &str) -> Result<String, ApiError> {
    let name = clean_name(text);
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(ApiError::bad_request(crate::tr!(placement::turbo_s_name)));
    }
    Ok(name)
}

/// The built-in helper's row (stage 6): this computer itself, on the line, always first — no address, no key, and
/// nothing to move, rename, switch off or remove.
fn own_view(own: &dyn OwnParts) -> HelperView {
    let contract = own.contract();
    HelperView {
        id: SELF.to_string(),
        name: crate::tr!(services::this_computer),
        kind: HelperKind::Home,
        builtin: true,
        url: None,
        enabled: true,
        without: Vec::new(),
        key: None,
        state: HelperState::Up,
        since: None,
        error: None,
        allowed: true,
        contract: Some(contract.version),
        helper: (!contract.helper.id.is_empty()).then_some(contract.helper),
        version: None,
        os: crate::core::build::own_os().map(str::to_string),
        form: crate::core::build::own_form().map(str::to_string),
        outside: None,
        abilities: contract.abilities,
        link: None,
        dial: None,
        relay: false,
    }
}

/// What a helper's last status said, into its view.
fn fill_status(view: &mut HelperView, status: &HelperStatus) {
    view.contract = Some(status.contract.version);
    view.helper = (!status.contract.helper.id.is_empty()).then(|| status.contract.helper.clone());
    if status.program.is_some() {
        view.version = status.program.clone();
    }
    if status.os.is_some() {
        view.os = status.os.clone();
    }
    if status.form.is_some() {
        view.form = status.form.clone();
    }
    view.abilities = status.contract.abilities.clone();
    view.relay = status.contract.declares(Ability::Panel);
}

/// Where a linked helper's own requests (`up`) go, from the gateway once it is built (`Helpers::attach`,
/// src/links/helpers.rs): its routes, made for each request, and the gate that names the person a request names. Both
/// hold the gateway weakly: none once it is gone.
#[derive(Clone)]
pub struct UpWay {
    pub router: Arc<dyn Fn() -> Option<axum::Router> + Send + Sync>,
    pub gate: Weak<dyn crate::platform::http::Gate>,
}

/// Whom a linked entry's own requests (`up`) act as (`Helpers::up_person`).
#[derive(Debug, Clone)]
pub enum UpPerson {
    /// The person each request names (`caller::up_origin`): a Турбо's people, at home or dialing in.
    Named,
    /// The person the hub bound the dialing device to, as the home knows them now, and the device's kind.
    Bound { person: Principal, device: String },
    /// Nobody: every request is refused.
    Nobody,
}

/// A linked entry's door for its helper's own requests (`link::UpDoor`): open while `Helpers::takes_up` says so; the
/// gateway's routes, and the person a request acts as (`Helpers::up_person`), from the gateway as it is now.
struct EntryDoor {
    helpers: Weak<Helpers>,
    up: UpWay,
    entry: String,
    /// Its link came from the home (the hub dialed it); a device that dials in is outside (`UpOrigin::near`).
    near: bool,
}

impl link::UpDoor for EntryDoor {
    fn open(&self) -> bool {
        self.helpers.upgrade().is_some_and(|helpers| helpers.takes_up(&self.entry))
    }

    fn router(&self) -> Option<axum::Router> {
        (self.up.router)()
    }

    fn origin(&self, person: &Value) -> Option<crate::platform::http::UpOrigin> {
        use crate::platform::http::caller::{bound_origin, up_origin};
        match self.helpers.upgrade()?.up_person(&self.entry) {
            UpPerson::Named => up_origin(&*self.up.gate.upgrade()?, &self.entry, person, self.near),
            UpPerson::Bound { person, device } => Some(bound_origin(&self.entry, person, &device, self.near)),
            UpPerson::Nobody => None,
        }
    }

    fn leave(&self) -> bool {
        self.helpers.upgrade().is_some_and(|helpers| helpers.leave(&self.entry))
    }

    fn client(&self, name: &str) {
        if let Some(helpers) = self.helpers.upgrade() {
            helpers.note_client(&self.entry, name);
        }
    }
}

/// A relay's door for its pipes (`pipes::PipeDoor`): open while `Helpers::carries_outside` says so; the pipes go to
/// the computer's outside listener.
struct OutsideDoor {
    helpers: Weak<Helpers>,
    entry: String,
    changes: watch::Receiver<u64>,
}

impl pipes::PipeDoor for OutsideDoor {
    fn wanted(&self) -> bool {
        self.helpers.upgrade().is_some_and(|helpers| helpers.carries_outside(&self.entry))
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.changes.clone()
    }

    fn take(&self, pipe: pipes::Pipe) -> Result<(), Box<pipes::Refused>> {
        let refused = |pipe, why| Box::new(pipes::Refused { pipe, why });
        let Some(helpers) = self.helpers.upgrade() else { return Err(refused(pipe, pipes::Why::Off)) };
        let way = match helpers.outside.get() {
            Some(way) if helpers.carries_outside(&self.entry) => way.clone(),
            _ => return Err(refused(pipe, pipes::Why::Off)),
        };
        // A browser's pipe only while «Внешний пульт» is on: the devices that dial in (2.7) come in our app's pipes.
        if matches!(pipe.info.kind, pipes::PipeKind::Http) && !helpers.outside_on() {
            return Err(refused(pipe, pipes::Why::Off));
        }
        way.try_send(pipe).map_err(|error| match error {
            mpsc::error::TrySendError::Full(pipe) => refused(pipe, pipes::Why::Busy),
            mpsc::error::TrySendError::Closed(pipe) => refused(pipe, pipes::Why::Off),
        })
    }
}

/// A helper as the panel shows it (`GET /api/v1/helpers`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperView {
    pub id: String,
    pub name: String,
    pub kind: HelperKind,
    /// This computer itself (stage 6).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub builtin: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub enabled: bool,
    pub without: Vec<Ability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<SecretMask>,
    pub state: HelperState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The regulator lets it out.
    pub allowed: bool,
    /// The contract's version it answered with: 0 or 1; absent — not read yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helper: Option<HelperIdentity>,
    /// Its program's version, as its status said it last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The system of the computer it runs on, as its status said it last: `mac`, `windows`, `linux`; of a phone, as its
    /// app names itself: `ios`, `android`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// What the computer looks like, as its status said it last: `laptop`, `mini`, `imac`, `pc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The device on the line now is not at home: it came by the home's `relay` or by a `private` network of its owner
    /// (`link::Link::outside`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside: Option<&'static str>,
    /// What it declares, as last read.
    pub abilities: Vec<AbilityState>,
    /// A linked helper's link (stage 7).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkView>,
    /// A device that dials this hub through the relay (docs/plans/self-host-stage3.md, 2.7): it has no address, and
    /// it pairs again with a new one-time key, never by «Подключить заново».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dial: Option<DialMark>,
    /// The home's relay for «Внешний пульт» (2.1): its status serves `panel`. It carries the panel from outside and
    /// takes no work, so the panel gives it a window of its own and the hub never moves to it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub relay: bool,
}

/// A linked helper's link as the panel shows it: its state, since when, why away, and what was pinned.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkView {
    /// `connecting`, `up` or `down`.
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `sha256:<64 hex>` or `public:<host>`.
    pub pin: String,
}

impl LinkView {
    pub fn of(pin: &HelperPin, state: Option<LinkState>) -> LinkView {
        let pin = match (&pin.sha256, &pin.public) {
            (Some(hash), _) => format!("sha256:{hash}"),
            (None, Some(host)) => format!("public:{host}"),
            (None, None) => String::new(),
        };
        let (state, since, reason) = match state {
            None | Some(LinkState::Connecting) => ("connecting", None, None),
            Some(LinkState::Up { since }) => ("up", Some(since), None),
            Some(LinkState::Down { since, reason }) => ("down", Some(since), Some(crate::core::tx_dyn(&reason))),
        };
        LinkView { state, since, reason, pin }
    }
}

/// Two pins of the same certificate or name.
pub fn same_pin(a: &HelperPin, b: &HelperPin) -> bool {
    a.sha256 == b.sha256 && a.public == b.public
}

/// The way of one ability to a helper, for the plugins, the history and the catalog.
struct AbilityLink {
    helpers: Weak<Helpers>,
    ability: Ability,
}

impl crate::plugins::controller::HomeLink for AbilityLink {
    fn up(&self) -> Option<(String, String)> {
        let remote = self.helpers.upgrade()?.pick_remote(self.ability)?;
        Some((remote.base(), remote.credential()))
    }

    fn offered(&self) -> bool {
        self.helpers.upgrade().is_some_and(|helpers| matches!(helpers.offer(self.ability), Some(Giver::Helper(_))))
    }

    fn name(&self) -> Option<String> {
        now::giver_name(&*self.helpers.upgrade()?, self.ability)
    }

    fn why_not(&self) -> Option<String> {
        now::why_not(&*self.helpers.upgrade()?, self.ability)
    }
}

/// `/health`: the old `homeServer` of the pair's door, and the helpers.
impl crate::placement::service::HomeServerView for Helpers {
    fn view(&self) -> Option<Value> {
        self.pair_view()
    }

    fn helpers(&self) -> Option<Value> {
        Some(self.health())
    }
}

/// Our voice through the helpers (src/speech/voice_service.rs): the first that gives it; the regulator for this
/// gateway's own cloud voice; a station leans on them for its voice, a computer never.
impl crate::speech::voice_service::HomeVoice for Helpers {
    fn speech(&self) -> Option<Arc<OwnSpeech>> {
        match self.pick(Ability::Voice)? {
            Giver::Helper(remote) => Some(remote.speech()),
            Giver::Itself => None,
        }
    }

    fn allows(&self, reach: Reach) -> bool {
        self.lets(reach)
    }

    fn leans(&self) -> bool {
        self.profile.station
    }

    fn cloud_first(&self) -> bool {
        self.cloud_chosen(Ability::Voice)
    }

    fn speaks_at_home(&self) -> bool {
        self.pick_remote(Ability::Voice)
            .and_then(|helper| helper.status())
            .and_then(|status| status.contract.get(Ability::Voice)?.details.get("home")?.as_bool())
            .unwrap_or(false)
    }
}

/// The unit tests of the helpers, and the stand-ins other modules' tests share: a helper's `/home/v1`, a station —
/// the program's tests too (feature `testing`).
#[cfg(any(test, feature = "testing"))]
pub mod tests;

#[cfg(test)]
mod relay_tests;

/// The addresses a helper told for its link, as they are tried: `https://` ones in the home's networks only, not the
/// entry's own, each once, eight at most.
fn links_of(told: &[serde_json::Value], url: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for link in told.iter().filter_map(serde_json::Value::as_str).map(|link| link.trim().trim_end_matches('/')) {
        let fits = link.starts_with("https://")
            && url::Url::parse(link).is_ok_and(|parsed| parsed.path() == "/" && parsed.query().is_none())
            && crate::operations::networks::is_local_url(Some(link));
        if fits && link != url && !links.iter().any(|known| known == link) && links.len() < 8 {
            links.push(link.to_string());
        }
    }
    links
}
