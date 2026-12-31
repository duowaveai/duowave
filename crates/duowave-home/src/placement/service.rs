//! The placement of this gateway and its state, as both panels read them: the computer's build is on a computer;
//! the station's is on the station, alone or with a home server (its connector says which). /health's `placement`
//! comes from here — on the station its settings revision, space, memory, home server and where its voice goes,
//! which the computer reads every 30 s.
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use super::availability::PlacementSource;
use super::station_fs::{own_memory, space_of, StationFs};
use crate::config::Config;
use crate::core::availability::Placement;
use crate::core::build::{Profile, PEER_API};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::settings::definitions::{GatewayState, SafetyCase, SettingsHome, GATEWAY_STATE, HELPERS};
use crate::settings::SettingsService;
use crate::storage::Db;

/// Which gateway this is: the computer's, or the one on the station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Pc,
    Station,
}

/// The home server as the station's gateway sees it (src/home_server): its address, up or down, since when — the old
/// shape of the pair's door; and the helpers (src/helpers).
pub trait HomeServerView: Send + Sync {
    fn view(&self) -> Option<Value>;
    /// `placement.helpers`: the regulator and the helpers in brief.
    fn helpers(&self) -> Option<Value> {
        None
    }
}

/// What starts this gateway again: the program anew in its own process (exec) — the station's service sees no exit,
/// so its safety net counts no failure; a test counts instead.
pub type Restarter = Arc<dyn Fn() + Send + Sync>;

pub fn restart_soon() -> Restarter {
    Arc::new(|| {
        tokio::spawn(async {
            // The answer leaves first.
            tokio::time::sleep(Duration::from_secs(1)).await;
            match std::env::current_exe() {
                Ok(program) => tracing::error!("restart: {}", crate::updates::install::restart(&program)),
                Err(error) => tracing::error!("restart: {error}"),
            }
        });
    })
}

pub struct PlacementService {
    profile: Profile,
    config: Arc<Config>,
    db: Arc<Db>,
    secrets: Arc<SecretsService>,
    settings: Arc<SettingsService>,
    events: EventBus,
    home: OnceLock<Arc<dyn HomeServerView>>,
    /// The computer it runs on: its stations, the home it is the Turbo of (crates/duowave-pc); none on the station.
    computer: OnceLock<Arc<dyn super::computer::PlacementComputer>>,
    /// What starts it again; the last one set wins (a test's own over the test support's).
    restarter: Mutex<Option<Restarter>>,
    /// The revision, computed at most every few seconds: the panels and the computer ask /health often.
    revision: Mutex<Option<(Instant, u64)>>,
    /// The pair's key made here, on the station, when its .env had none: the computer took it with the admin's
    /// password (`POST /api/v1/placement/pair`, docs/plans/desk.md, stage 4). Kept as a secret.
    made_key: OnceLock<String>,
    /// Whether nobody uses the station now (`UpdatesService::quiet`).
    quiet: OnceLock<Quiet>,
}

/// Whether nobody uses the station now; None when it is not known.
pub type Quiet = Arc<dyn Fn() -> Option<bool> + Send + Sync>;

/// The secret a station keeps the pair's key under when its .env has none.
pub const MADE_PEER_SECRET: &str = "placement:peer-made";

impl PlacementService {
    pub fn new(
        profile: Profile,
        config: Arc<Config>,
        db: Arc<Db>,
        secrets: Arc<SecretsService>,
        settings: Arc<SettingsService>,
        events: EventBus,
    ) -> PlacementService {
        PlacementService {
            profile,
            config,
            db,
            secrets,
            settings,
            events,
            home: OnceLock::new(),
            computer: OnceLock::new(),
            restarter: Mutex::new(None),
            revision: Mutex::new(None),
            made_key: OnceLock::new(),
            quiet: OnceLock::new(),
        }
        .with_made_key()
    }

    /// A station without PEER_KEY in its .env reads the key it made before.
    fn with_made_key(self) -> PlacementService {
        if self.profile.station && self.config.placement.peer_key.is_none() {
            if let Some(key) = self.secrets.get(MADE_PEER_SECRET).filter(|key| key.len() >= 16) {
                let _ = self.made_key.set(key);
            }
        }
        self
    }

    /// The pair's key for the computer that has the admin's password: the .env's, else one made here now and kept.
    pub fn pair_key(&self) -> Result<String, ApiError> {
        if let Some(key) = self.peer_key() {
            return Ok(key.to_string());
        }
        if !self.profile.station {
            return Err(ApiError::conflict(crate::tr!(placement::pair_key_is_given_by)));
        }
        let key = super::peer::new_key();
        self.secrets.set(MADE_PEER_SECRET, Some(&key))?;
        Ok(self.made_key.get_or_init(|| key).clone())
    }

    pub fn set_home_server(&self, home: Arc<dyn HomeServerView>) {
        let _ = self.home.set(home);
    }

    /// The computer's side (crates/duowave-pc): its stations and the home it is the Turbo of.
    pub fn set_computer(&self, computer: Arc<dyn super::computer::PlacementComputer>) {
        let _ = self.computer.set(computer);
    }

    pub fn computer(&self) -> Option<&Arc<dyn super::computer::PlacementComputer>> {
        self.computer.get()
    }

    pub fn set_restarter(&self, restarter: Restarter) {
        *self.restarter.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(restarter);
    }

    /// Starts this gateway again: new settings are applied at its start.
    pub fn restart(&self) {
        let restarter = self.restarter.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        match restarter {
            Some(restarter) => restarter(),
            None => restart_soon()(),
        }
    }

    pub fn role(&self) -> Role {
        if self.profile.station {
            Role::Station
        } else {
            Role::Pc
        }
    }

    pub fn peer_api(&self) -> u32 {
        PEER_API
    }

    /// The pair's key this gateway is reached with: the station's .env (PEER_KEY), else the one it made (pair_key).
    pub fn peer_key(&self) -> Option<&str> {
        self.config.placement.peer_key.as_deref().or_else(|| self.made_key.get().map(String::as_str))
    }

    /// The gateway's state record, defaults where nothing is stored.
    pub fn state(&self) -> GatewayState {
        self.settings.get(&GATEWAY_STATE, None).unwrap_or_default()
    }

    fn update_state(
        &self,
        what: &str,
        actor: Option<Actor>,
        edit: impl FnOnce(&mut GatewayState),
    ) -> Result<(), ApiError> {
        let mut state = self.state();
        edit(&mut state);
        self.settings.set(&GATEWAY_STATE, &state, actor.clone())?;
        self.events.emit(GatewayEvent::GatewayStateChanged { what: what.into(), actor });
        Ok(())
    }

    /// Where the main settings live (the station's own record; the computer keeps its own in its station record).
    pub fn set_settings_home(&self, home: SettingsHome, actor: Option<Actor>) -> Result<GatewayState, ApiError> {
        self.update_state("settingsHome", actor, |state| state.settings_home = home)?;
        Ok(self.state())
    }

    /// The safety net on or off: the record, and on the station the service's mark.
    pub fn set_safety(&self, on: bool, actor: Option<Actor>) -> Result<GatewayState, ApiError> {
        if self.role() == Role::Station {
            StationFs::real().set_safety(on).map_err(ApiError::internal)?;
        }
        self.update_state("safety", actor, |state| state.safety = on)?;
        Ok(self.state())
    }

    /// How /health tells whether nobody uses the station.
    pub fn set_quiet(&self, quiet: Quiet) {
        let _ = self.quiet.set(quiet);
    }

    /// At the start on the station: what the safety net did while the gateway was down goes into the record and the
    /// history; and a new version that has run well lets the one before go.
    pub fn start(self: &Arc<Self>) {
        if self.role() != Role::Station {
            return;
        }
        let fs = StationFs::real();
        if let Some((what, at)) = fs.take_fired() {
            tracing::warn!("safety net: {what} at {at}");
            let case = SafetyCase { what: what.clone(), at: at.clone() };
            let _ = self.update_state("safety", None, |state| state.safety_last = Some(case));
            self.events.emit(GatewayEvent::SafetyFired { what, at });
        }
        let db = self.db.clone();
        for ended in fs.take_ended() {
            use crate::course::{kinds, Event, How, DUOWAVE, NONE};
            tracing::warn!("the gateway ended at {}: code {}, {}", ended.at, ended.code, ended.why);
            db.course().write(Event::new(NONE, kinds::HUB_ENDED, DUOWAVE, How::Seen).data(json!({
                "at": ended.at, "code": ended.code, "why": ended.why, "free_mb": ended.free_kb / 1024,
            })));
        }
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(600)).await;
            // The program on the disk: a trial runs from memory, and its way back is not a `.previous`.
            let fs = StationFs::real();
            if fs.settle_update(&fs.program_on_disk()) {
                use crate::course::{kinds, Event, How, DUOWAVE, NONE};
                db.course().write(Event::new(NONE, kinds::HUB_UPDATE, DUOWAVE, How::Seen).data(json!({
                    "to": env!("CARGO_PKG_VERSION"), "way": "beside", "outcome": "done",
                })));
                tracing::info!("update: the new version ran ten minutes; the one before is removed");
            }
        });
    }

    /// The revision is counted anew at the next ask: something that travels may have changed (the home's copy on a
    /// computer takes a new one within seconds, docs/plans/home-and-devices.md, stage 3).
    pub fn forget_revision(&self) {
        *self.revision.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Forgets the counted revision after any change but the busy ones of requests and presence.
    pub fn watch_revision(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.events.on("placement.revision", move |event| {
            let name = event.name();
            let busy = name.starts_with("request.")
                || matches!(
                    name,
                    "station.presence"
                        | "station.channel"
                        | "station.state"
                        | "tasks.changed"
                        | "workshop.changed"
                        | "talk.changed"
                        | "talk.place"
                        | "talk.open"
                        | "talk.view"
                        | "talk.dropped"
                        | "desk.card"
                        | "works.run"
                        | "work.path"
                        | "work.doing"
                        | "home.devices.changed"
                        | "home.updates.changed"
                        | "router.deal"
                );
            if !busy {
                if let Some(service) = weak.upgrade() {
                    service.forget_revision();
                }
            }
        });
    }

    /// The settings revision: grows with each change of what travels.
    pub fn settings_revision(&self) -> Option<u64> {
        let mut cached = self.revision.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((at, revision)) = *cached {
            if at.elapsed() < Duration::from_secs(5) {
                return Some(revision);
            }
        }
        let revision = super::transfer::revision(&self.db, &self.secrets).ok()?;
        *cached = Some((Instant::now(), revision));
        Some(revision)
    }

    /// Who installs this gateway's updates: DUOWAVE_MANAGED, else the station's mark (pc, yse).
    pub fn managed_by(&self) -> Option<String> {
        self.config.placement.managed_by.clone().or_else(|| match self.role() {
            Role::Station => StationFs::real().managed_by(),
            Role::Pc => None,
        })
    }

    /// The station this gateway runs on, as the computer that moved it here knows it (`station_self`).
    pub fn station_self(&self) -> (Option<String>, Option<String>) {
        station_self(&self.settings, &self.db)
    }

    /// Whether this gateway keeps its main settings itself: a computer always, a station unless they live on the
    /// computer — whose package then replaces them.
    pub fn owns_settings(&self) -> bool {
        self.role() == Role::Pc || self.state().settings_home == SettingsHome::Station
    }

    pub fn health_value(&self) -> Value {
        let state = self.state();
        let mut health = json!({
            "role": self.role(),
            "placement": self.placement(),
            "peerApi": self.peer_api(),
        });
        // The helpers on both roles (a 0.11 computer reads only `homeServer`, below).
        if let Some(helpers) = self.home.get().and_then(|home| home.helpers()) {
            merge(&mut health, json!({ "helpers": helpers }));
        }
        match self.role() {
            Role::Station => {
                let fs = StationFs::real();
                let data = self
                    .config
                    .data_dir
                    .as_deref()
                    .and_then(space_of)
                    .or_else(|| space_of(std::path::Path::new("/data")));
                let extra = json!({
                    "settingsRevision": self.settings_revision(),
                    "data": data,
                    "memory": own_memory(),
                    // The station's state for the apps of the computer that watches it (`system/device`,
                    // operations/device_state.rs): read every 30 s with the rest, no request of its own.
                    "deviceState": crate::operations::device_state::shared().snapshot(),
                    "homeServer": self.home.get().and_then(|home| home.view()),
                    "voice": fs.voice().ok().map(|voice| json!({
                        "url": voice.url,
                        "pointsTo": crate::stations::connect::quasar_config::points_to(&voice.url),
                        "local": voice == fs.local_addresses(),
                    })),
                    "managedBy": self.managed_by(),
                    "settingsHome": state.settings_home,
                    "settingsCopiedAt": super::transfer::synced_at(&self.db, "copied"),
                    "settingsReceivedAt": super::transfer::synced_at(&self.db, "received"),
                    "safety": state.safety,
                    "safetyLast": state.safety_last,
                    // A trial of a new version from memory now, or the last one that did not make it
                    // (src/updates/trial.rs): the computer's card says so, and does not offer a failed one by itself.
                    "update": json!({
                        "trial": fs.trial().map(|mark| json!({
                            "version": mark.version,
                            "since": crate::updates::trial::rfc3339(mark.started),
                            "until": crate::updates::trial::rfc3339(mark.until()),
                            "appsPaused": mark.apps_paused,
                        })),
                        "trialFailed": fs.trial_failed().map(|failed| json!({
                            "version": failed.version,
                            "at": failed.at,
                            "why": failed.why,
                            "text": failed.text(),
                        })),
                        // An update taken from the computer that could not be put in after its answer
                        // (src/updates/take.rs): the computer waits for the new version or for this.
                        "notTaken": fs.not_taken().map(|not_taken| json!({
                            "version": not_taken.version,
                            "at": not_taken.at,
                            "reason": not_taken.why.reason(),
                            "text": not_taken.why.text(),
                        })),
                        // Nobody uses the station now: an update that makes it silent may go by itself.
                        "quiet": self.quiet.get().and_then(|quiet| quiet()),
                    }),
                });
                merge(&mut health, extra);
                let (device, name) = self.station_self();
                merge(&mut health, json!({ "device": device, "name": name }));
                // An ear of the home's centre (src/home/ear.rs): its computer follows the centre.
                if let Some(ear) = self.settings.get(&crate::home::ear::HOME_EAR, None) {
                    merge(&mut health, json!({ "earOf": { "address": ear.address, "port": ear.port } }));
                }
            }
            Role::Pc => {
                // The computer's stations and the home it is the Turbo of (crates/duowave-pc).
                if let Some(computer) = self.computer.get() {
                    merge(&mut health, computer.health());
                }
            }
        }
        health
    }
}

/// The station this gateway runs on, and its name: the base floor's (core/stations), as the gateway's own name reads
/// them.
pub use crate::core::stations::{station_name, station_self, DEFAULT_STATION_NAME};

fn merge(into: &mut Value, extra: Value) {
    if let (Some(into), Value::Object(extra)) = (into.as_object_mut(), extra) {
        for (key, value) in extra {
            if !value.is_null() {
                into.insert(key, value);
            }
        }
    }
}

/// /health's `placement`: who this is and where it runs; the station's space, memory and home server join it.
impl crate::health_status::service::PlacementHealthSource for PlacementService {
    fn health(&self) -> Value {
        self.health_value()
    }
}

impl PlacementSource for PlacementService {
    /// «ПК помогает колонке» on: the pair's door `home-computer` switched on with its key — the address alone (a move
    /// to the station brings it) is not it, and other helpers do not make it: a 0.11 computer's switch and the
    /// registry's «с компьютера» keep meaning the computer.
    fn placement(&self) -> Placement {
        match self.role() {
            Role::Pc => Placement::Pc,
            Role::Station if self.computer_helps() => Placement::StationServer,
            Role::Station => Placement::Station,
        }
    }
}

impl PlacementService {
    /// The station leans on its computer: the pair's door switched on, with its key (src/helpers/legacy.rs).
    fn computer_helps(&self) -> bool {
        use crate::helpers::{key_secret, HOME_COMPUTER};
        let door =
            self.settings.get(&HELPERS, None).and_then(|list| list.into_iter().find(|entry| entry.id == HOME_COMPUTER));
        door.is_some_and(|entry| entry.enabled) && self.secrets.has(&key_secret(HOME_COMPUTER))
    }
}

/// A station of this computer for its window on the keyboard plugged in here (midi/routes.rs): the computer's answer;
/// none on the station.
impl crate::midi::routes::PairedStations for PlacementService {
    fn pair_of(&self, station: &str) -> crate::midi::routes::StationPair {
        match self.computer.get() {
            Some(computer) => computer.pair_of(station),
            None => crate::midi::routes::StationPair::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Env;

    fn station(settings: &Arc<SettingsService>, secrets: &Arc<SecretsService>, db: &Arc<Db>) -> PlacementService {
        let config = Arc::new(Config::for_tests(&Env::from_pairs::<[(&str, &str); 0], &str, &str>([])));
        let station = Profile { station: true };
        PlacementService::new(station, config, db.clone(), secrets.clone(), settings.clone(), EventBus::new())
    }

    fn entry(id: &str, url: &str, kind: crate::helpers::HelperKind, enabled: bool) -> crate::helpers::HelperSetting {
        crate::helpers::HelperSetting {
            id: id.into(),
            name: "Турбо".into(),
            url: url.into(),
            kind,
            enabled,
            without: Vec::new(),
            helper_id: None,
            os: None,
            form: None,
            program: None,
            also: Vec::new(),
            dial: None,
        }
    }

    #[test]
    fn the_station_with_its_helpers_off_is_alone() {
        use crate::helpers::HelperKind;
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let service = station(&settings, &secrets, &db);
        assert_eq!(service.placement(), Placement::Station);
        let door = |enabled| vec![entry("home-computer", "http://192.0.2.10", HelperKind::Home, enabled)];
        settings.set(&HELPERS, &door(false), None).unwrap();
        secrets.set("helper:home-computer:key", Some("vgw_home")).unwrap();
        assert_eq!(service.placement(), Placement::Station, "the move brought the address; the switch is off");
        settings.set(&HELPERS, &door(true), None).unwrap();
        assert_eq!(service.placement(), Placement::StationServer);
        secrets.delete("helper:home-computer:key").unwrap();
        assert_eq!(service.placement(), Placement::Station, "on, without its key: not leaned on");
    }

    #[test]
    fn another_helper_than_the_computer_leaves_the_placement_alone() {
        use crate::helpers::HelperKind;
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let service = station(&settings, &secrets, &db);
        settings
            .set(&HELPERS, &vec![entry("own-1", "https://helper.example.com", HelperKind::Own, true)], None)
            .unwrap();
        secrets.set("helper:own-1:key", Some("vgw_own")).unwrap();
        assert_eq!(service.placement(), Placement::Station, "«the computer helps» stays the computer's");
    }

    /// Installed from the terminal, never moved here: its own station is the one whose voice comes from this machine.
    #[test]
    fn a_station_nobody_moved_knows_itself_by_its_own_voice() {
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        assert_eq!(station_self(&settings, &db), (None, None));
        db.with(|connection| {
            connection.execute_batch(
                "INSERT INTO stations (device, name, status, last_address, first_seen, last_seen) VALUES \
                 ('h:ear', 'Колонка', 'approved', '10.77.0.3', 't', 't2'), \
                 ('h:own', 'Кухня', 'approved', '127.0.0.1', 't', 't1'), \
                 ('h:wait', 'Колонка', 'pending', '127.0.0.1', 't', 't3')",
            )
        })
        .unwrap();
        assert_eq!(station_self(&settings, &db), (Some("h:own".into()), Some("Кухня".into())));
    }
}
