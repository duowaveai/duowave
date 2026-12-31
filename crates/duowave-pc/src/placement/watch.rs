//! The computer's watch over the station's gateway (docs/plans/station-placement.md, sections 6, 7 and 10): every
//! 30 s it asks the station's /health with the pair's key — whether it answers, its version and API, memory and
//! space, its home server, where the station's voice goes, its settings revision, the settings schema its import
//! knows. The sync is the computer's, the station stays passive: a new revision there and the settings live on the
//! station — the computer takes a copy; the settings live on the computer and its own changed — it sends them, the way
//! the station's build takes them. A newer station build inside this one — it offers the update, or installs it when
//! the household said «автоматически».
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use super::backup::Backups;
use super::payload::{self, PayloadInfo, PayloadSource};
use super::peer::{self, station_secret, PeerClient, PEER_SECRET};
use super::stopped::StoppedUpdates;
use crate::config::Config;
use crate::core::availability::Placement;
use crate::core::build::PEER_API;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::settings::definitions::{
    StationPlacement, StationUpdateAfter, GATEWAY_SELF, STATION_PLACEMENT, STATION_PLACEMENTS, STATION_UPDATES_AFTER,
};
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::updates::feed::is_newer;
use crate::updates::{OwnRelease, UpdatesService};
use crate::utils::time::{now_iso, now_ms, older_than};

/// How often the station's gateway is asked.
pub const POLL: Duration = Duration::from_secs(30);

/// While the station is away it is tried this often — a look, or a request of the pass —, and between the tries the
/// pass answers from its copies at once (placement/proxy.rs). A tester's Mini 2, 22.11: its Wi-Fi dropped for minutes
/// several times a day; every request of the panel waited 3 s for it and wrote a line in the journal.
pub const AWAY_LOOK: Duration = Duration::from_secs(5);

/// The looks every few seconds go on this long into an outage; after it the 30-s round and the pass's tries do.
const AWAY_LOOKS_FOR: Duration = Duration::from_secs(10 * 60);

/// What the computer knows of the station's gateway now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub reachable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    /// When it last answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Since when the station is away (unix ms): its first try with no answer at all, a look's or the pass's. None while
    /// it answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away_since: Option<u64>,
    /// When it was last tried while away.
    #[serde(skip)]
    pub tried: Option<Instant>,
    /// The station gateway's /health, as it answered last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<Value>,
    /// Why the home's copy was not kept up last time (src/home/copy.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_error: Option<String>,
    /// The station answers but refuses this computer's pair key (`401`): it was installed again with its data gone, or
    /// its key changed by hand. «Связать заново» takes its key again by its admin's password (issue #11).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub key_refused: bool,
    /// The station's gateway being updated from here, the percent of the archive that went to it, and how the last one
    /// went.
    pub updating: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_error: Option<String>,
    /// What an update for a station short of memory does now, for people (stopped.rs): it goes with DuoWave stopped, or
    /// waits until nobody uses the station.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_note: Option<String>,
}

/// How long a station that took an update's archive has to run the new version or to say why not, and how often it is
/// asked.
const PUT_IN_WITHIN: Duration = Duration::from_secs(120);
const PUT_IN_LOOKS: Duration = Duration::from_secs(1);
/// Looks in a row with the station quiet before an automatic update stops its gateway: a minute, a look each `POLL`.
const QUIET_LOOKS: u32 = 3;
/// A station that plays is looked at again after this long, not every `POLL`: each look is an SSH session.
const BUSY_AGAIN: Duration = Duration::from_secs(300);
/// A station whose sound card never rests is updated all the same after this long, at night.
const NEVER_QUIET: Duration = Duration::from_secs(24 * 3600);

/// An automatic update for a station short of memory: it waits for a quiet minute (the owner's decision of 23.12.2026).
#[derive(Debug, Clone)]
struct Waiting {
    version: String,
    since: Instant,
    /// Not looked at before this.
    next: Instant,
    /// Quiet looks in a row.
    quiet: u32,
}

/// How an update sent to a station ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// The station runs this version, or tries it.
    Done(String),
    /// The station is short of memory: this version waits for a quiet minute.
    Waits(String),
}

/// Something about the station's gateway the household should know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    /// silent, keyRefused, voiceAway, safety, unreached.
    pub kind: &'static str,
    pub text: String,
}

/// After this long without an answer the station's gateway is «не отвечает» (a reboot takes a minute).
pub const SILENT_AFTER: Duration = Duration::from_secs(120);

/// What tells the household (the station watch's ways: macOS, Telegram, the webhook).
pub type Teller = Arc<dyn Fn(String) + Send + Sync>;

/// This computer's addresses on the home network as a station dials them: «192.168.1.20», «192.168.1.20:3000».
pub type HomeAddresses = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Looks in a row without an answer before the computer looks for the station anew (its address may have changed).
pub const SEARCH_AFTER: u32 = 3;
/// And not more often than this.
pub const SEARCH_EVERY: Duration = Duration::from_secs(300);

/// How long «Обновить компьютер и колонку» waits for this computer to run the new version: the app's update takes
/// minutes; a request a day old is dropped, not acted on when nobody expects it.
pub const AFTER_COMPUTER_FOR: Duration = Duration::from_secs(24 * 3600);

/// This computer's own release knowledge counts as fresh this long before «Обновить колонку» decides by it.
const OWN_FRESH: Duration = Duration::from_secs(600);

/// What «Обновить колонку» does now (owner 20.11: «Доступна 0.16.3», and the button said «У колонки последняя
/// версия»). The computer gives the station only the station's build of its own version (src/placement/payload.rs), so
/// a release newer than the computer goes to the computer first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "way", rename_all = "camelCase")]
pub enum StationUpdate {
    /// This computer's own build, newer than the station's: sent now.
    Send { version: String },
    /// A release newer than this computer: it updates itself, then sends the station that version.
    ComputerFirst { version: String },
    /// A newer version for the station that this computer cannot give from here: why, and what to do.
    Blocked { version: String, why: String },
    /// The station runs a newer version than this computer: the computer is the one to update.
    StationAhead { station: String, computer: String },
}

/// What «Обновить колонку» started: `send` — the archive goes to the station now; `computerFirst` — this computer
/// updates itself and the station follows (`follow_up`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStarted {
    pub way: &'static str,
    pub version: String,
}

/// The way for a station whose gateway is at `station`, from this computer at `computer` — `sends`: it carries the
/// station's build of its version, else why not — that knows `own` of the releases for itself (None: it does not
/// check releases here).
pub fn plan_update(
    station: &str,
    computer: &str,
    sends: Result<(), String>,
    own: Option<&OwnRelease>,
) -> Option<StationUpdate> {
    let computer_newer = is_newer(computer, station);
    let offer =
        own.and_then(|own| own.offer.clone().filter(|offer| is_newer(offer, station)).map(|offer| (offer, own)));
    if let Some((offer, own)) = offer {
        return Some(match &own.installs_itself {
            Ok(()) => StationUpdate::ComputerFirst { version: offer },
            // What this computer has is still newer than the station's: better that now than nothing.
            Err(_) if computer_newer && sends.is_ok() => StationUpdate::Send { version: computer.to_string() },
            Err(hint) => StationUpdate::Blocked {
                why: crate::tr!(placement::this_computer_runs, computer = computer, version = offer, hint = hint),
                version: offer,
            },
        });
    }
    if computer_newer {
        return Some(match sends {
            Ok(()) => StationUpdate::Send { version: computer.to_string() },
            Err(why) => StationUpdate::Blocked { version: computer.to_string(), why },
        });
    }
    if is_newer(station, computer) {
        return Some(StationUpdate::StationAhead { station: station.to_string(), computer: computer.to_string() });
    }
    None
}

/// The station's gateway as the computer's panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StationGatewayView {
    /// The station: its device, else «at:<address>» (linked by hand).
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<StationPlacement>,
    pub live: Live,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// It speaks this computer's pair API; when not — update it first.
    pub compatible: bool,
    /// A newer build of the station's gateway inside this computer's: «Обновить колонку до X».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
    /// What «Обновить колонку» does now: send this computer's build, update this computer first, or why it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<StationUpdate>,
    /// «Обновить компьютер и колонку»: the version the station gets once this computer runs it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_computer: Option<String>,
    pub payload: PayloadInfo,
    /// When this computer last took the home's copy from the centre on the station (docs/plans/home-and-devices.md,
    /// stage 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copied_at: Option<String>,
    /// What the household should know now: the station's gateway silent, the voice away from it, the safety net.
    pub warnings: Vec<Warning>,
    /// The home's copy is older than a day: «Mac не видел колонку …».
    pub copy_stale: bool,
}

pub struct StationGateway {
    /// Which station this watch is over (see StationGatewayView::key).
    key: String,
    config: Arc<Config>,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    pub backups: Backups,
    live: Mutex<Live>,
    /// The percent of an update's archive that went to it.
    sent: Arc<AtomicU8>,
    /// The versions offered to update to automatically: each once.
    auto_tried: Mutex<Option<String>>,
    teller: std::sync::OnceLock<Teller>,
    /// The warnings already told: each once while it holds.
    told: Mutex<Vec<String>>,
    /// What the station refused last (an address for a door that is another computer's): not asked again on every
    /// look while it stays the same.
    refused_address: Mutex<Option<String>>,
    home_addresses: std::sync::OnceLock<HomeAddresses>,
    /// Looks without an answer in a row, and when the station was last looked for on the network.
    misses: Mutex<(u32, Option<std::time::Instant>)>,
    /// This computer's own updates: what it knows of releases, and its own install for «Обновить компьютер и колонку».
    updates: OnceLock<Arc<UpdatesService>>,
    /// The way for a station short of memory (stopped.rs).
    stopped: OnceLock<Weak<dyn StoppedUpdates>>,
    waiting: Mutex<Option<Waiting>>,
    /// Itself, for the looks while the station is away: they outlive the request that saw it go.
    me: Weak<StationGateway>,
    /// Those looks are going on.
    looking: AtomicBool,
}

impl StationGateway {
    pub fn new(
        config: Arc<Config>,
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
        key: &str,
    ) -> Arc<StationGateway> {
        let backups = Backups::for_station(config.skills.state_dir.as_deref(), key);
        Arc::new_cyclic(|me| StationGateway {
            me: me.clone(),
            looking: AtomicBool::new(false),
            key: key.to_string(),
            config,
            db,
            settings,
            secrets,
            events,
            backups,
            live: Mutex::new(Live::default()),
            sent: Arc::default(),
            auto_tried: Mutex::new(None),
            teller: std::sync::OnceLock::new(),
            told: Mutex::new(Vec::new()),
            refused_address: Mutex::new(None),
            home_addresses: std::sync::OnceLock::new(),
            misses: Mutex::new((0, None)),
            updates: OnceLock::new(),
            stopped: OnceLock::new(),
            waiting: Mutex::new(None),
        })
    }

    /// The way over SSH for a station that has too little memory for its update (computer/mod.rs).
    pub fn set_stopped(&self, stopped: Weak<dyn StoppedUpdates>) {
        let _ = self.stopped.set(stopped);
    }

    fn stopped(&self) -> Option<Arc<dyn StoppedUpdates>> {
        self.stopped.get()?.upgrade()
    }

    pub fn set_home_addresses(&self, addresses: HomeAddresses) {
        let _ = self.home_addresses.set(addresses);
    }

    /// This computer's own updates (app.rs): the watch decides by them what «Обновить колонку» does.
    pub fn set_updates(&self, updates: Arc<UpdatesService>) {
        let _ = self.updates.set(updates);
    }

    /// This computer as the station's home server: of its addresses on the home network, the one in the station's
    /// own network (the same first three numbers), else the first.
    pub fn home_url(&self) -> Option<String> {
        let record = self.record()?;
        let addresses = self.home_addresses.get().map(|addresses| addresses()).unwrap_or_default();
        pick_home(&addresses, &record.address).map(|best| format!("http://{best}"))
    }

    /// The computer's key with the station's home server is not there yet: the switch has to bring one.
    pub fn needs_home_key(&self) -> bool {
        let health = self.lock().health.clone();
        let no_key = self.record().is_none_or(|record| record.home_key_id.is_none());
        // A station that says who its computers are: a key goes along while it has no entry of this one (another
        // computer may hold the old door).
        if let Some(own) = health.as_ref().and_then(|health| self.own_entry(health)) {
            return no_key || own.is_none();
        }
        let known = health.as_ref().and_then(|health| health.pointer("/placement/homeServer/url").cloned());
        no_key || known.is_none()
    }

    /// «ПК помогает колонке»: the station leans on this computer or works alone; with a new key (secret, id) the
    /// address goes along. No move, no reboot: the station's switch only.
    pub async fn set_helper(
        &self,
        on: bool,
        key: Option<(String, String)>,
        actor: Option<Actor>,
    ) -> Result<(), String> {
        let mut record = self.on_station().ok_or(crate::tr!(placement::hub_is_not_on))?;
        let client = self.client().ok_or(crate::tr!(placement::no_pair_key_2))?;
        let mut body = serde_json::json!({ "enabled": on });
        self.helper_body(&mut body, key, &mut record)?;
        self.name_me(&mut body);
        client.post("/api/v1/home-server/link", body).await?;
        record.placement = if on { Placement::StationServer } else { Placement::Station };
        self.store(&record, actor).map_err(|error| error.message)?;
        self.events.emit(GatewayEvent::PlacementChanged { what: "helper".into() });
        self.poll().await;
        Ok(())
    }

    /// «Что даю колонке»: what the station does not take from this computer — "asr", "tts", "llm", "messages"
    /// (docs/plans/desk.md, stage 4). The switch itself stays as it is.
    pub async fn set_helper_parts(&self, without: Vec<String>, actor: Option<Actor>) -> Result<(), String> {
        let _ = actor;
        let client = self.client().ok_or(crate::tr!(placement::no_pair_key_2))?;
        let mut body = serde_json::json!({ "without": without });
        self.name_me(&mut body);
        client.post("/api/v1/home-server/link", body).await?;
        self.events.emit(GatewayEvent::PlacementChanged { what: "helper".into() });
        self.poll().await;
        Ok(())
    }

    fn helper_body(
        &self,
        body: &mut Value,
        key: Option<(String, String)>,
        record: &mut StationPlacement,
    ) -> Result<(), String> {
        if let Some((secret, id)) = key {
            body["url"] = Value::String(self.home_url().ok_or(crate::tr!(placement::can_t_see))?);
            body["key"] = Value::String(secret);
            record.home_key_id = Some(id);
        }
        Ok(())
    }

    /// This computer as it names itself at the station's door (0.18.2): its own id and, when people gave one, its
    /// name. A station that knows it writes this computer's own entry only — a home keeps a Turbo per computer.
    fn name_me(&self, body: &mut Value) {
        if let Some(me) = self.settings.get(&GATEWAY_SELF, None).filter(|me| !me.id.trim().is_empty()) {
            body["helper"] = match me.name.filter(|name| !name.trim().is_empty()) {
                Some(name) => serde_json::json!({ "id": me.id, "name": name }),
                None => serde_json::json!({ "id": me.id }),
            };
        }
    }

    /// This computer's own entry in the station's list (0.18.2: the station says who each computer is, `helperId`).
    /// `None` — the station does not say it (older): the door is read instead. `Some(None)` — it says it, and this
    /// computer is not among them: not a Turbo of that station (another computer took the old door, or a person
    /// removed it).
    fn own_entry(&self, health: &Value) -> Option<Option<Value>> {
        let helpers = health.pointer("/placement/helpers")?;
        if helpers.get("perComputer").and_then(Value::as_bool) != Some(true) {
            return None;
        }
        let list = helpers.get("list").and_then(Value::as_array)?;
        let me = self.settings.get(&GATEWAY_SELF, None).map(|me| me.id).filter(|id| !id.trim().is_empty());
        let own = me.and_then(|me| {
            list.iter().find(|helper| helper.get("helperId").and_then(Value::as_str) == Some(me.as_str())).cloned()
        });
        // A home computer the station has not named yet (a move's door, never looked at) may be this one: the door is
        // read, as before, rather than this computer told it helps nobody.
        let unnamed = list.iter().any(|helper| {
            helper.get("kind").and_then(Value::as_str) == Some("home") && helper.get("helperId").is_none()
        });
        if own.is_none() && unnamed {
            return None;
        }
        Some(own)
    }

    /// After an answer: the station's switch turned on its own panel shows here; this computer's address, changed
    /// on the home network, goes to the station — only where this computer gave it its key.
    async fn keep_links(&self, client: &PeerClient) {
        let Some(mut record) = self.on_station() else { return };
        let Some(health) = self.lock().health.clone() else { return };
        // A station that says who its computers are: this computer's own entry, and nobody else's (22.11: a Mac and a
        // Windows in one home each rewrote the one door with its own address every second).
        if let Some(own) = self.own_entry(&health) {
            let says = match own.as_ref().and_then(|own| own.get("enabled")).and_then(Value::as_bool) {
                Some(true) => Placement::StationServer,
                _ => Placement::Station,
            };
            if says != record.placement {
                record.placement = says;
                if self.store(&record, None).is_ok() {
                    self.events.emit(GatewayEvent::PlacementChanged { what: "helper".into() });
                }
            }
            let Some(own) = own else { return };
            // The station shows a tag of the address, not the address (no addresses in its health).
            let Some(known) = own.get("urlTag").and_then(Value::as_str) else { return };
            let Some(ours) = self.home_url() else { return };
            if known == crate::helpers::url_tag(&ours) {
                return;
            }
            self.tell_address(client, &ours, None, format!("own {ours} {known}")).await;
            return;
        }
        // A station with helpers (docs/plans/home-and-helpers.md) may lean on others while this computer's help is
        // off: the switch is its entry of this computer, `homeServer.enabled`. A 0.11 station says it in `placement`.
        let says = if health.pointer("/placement/helpers").is_some() {
            match health.pointer("/placement/homeServer/enabled").and_then(Value::as_bool) {
                Some(true) => Placement::StationServer,
                _ => Placement::Station,
            }
        } else {
            match health.pointer("/placement/placement").and_then(Value::as_str) {
                Some("stationServer") => Placement::StationServer,
                Some("station") => Placement::Station,
                _ => return,
            }
        };
        if says != record.placement {
            record.placement = says;
            if self.store(&record, None).is_ok() {
                self.events.emit(GatewayEvent::PlacementChanged { what: "helper".into() });
            }
        }
        // This computer is the station's home computer: it gave the station its key, or the station names this very
        // computer as its door's helper (a link by hand or by the code gives no key here; test 21.11: the station kept
        // dialling the Mac's old address after it changed networks). Another computer's address is never touched.
        let me = self.settings.get(&crate::settings::definitions::GATEWAY_SELF, None).map(|me| me.id);
        let named = health.pointer("/placement/homeServer/helperId").and_then(Value::as_str);
        let mine = named.is_some() && named == me.as_deref();
        // A door that names another computer is that computer's, whatever key this one gave once (22.11: the second
        // Turbo took the door, and the first kept writing its own address back over it).
        if !mine && (named.is_some() || record.home_key_id.is_none()) {
            return;
        }
        let Some(known) = health.pointer("/placement/homeServer/url").and_then(Value::as_str) else { return };
        let Some(ours) = self.home_url() else { return };
        if known.trim_end_matches('/') == ours {
            return;
        }
        let named = named.unwrap_or_default();
        self.tell_address(client, &ours, Some(known), format!("door {ours} {known} {named}")).await;
    }

    /// This computer's new address to the station, naming itself. A refusal is not asked again while what it was
    /// asked on (`asked`: the address, what the station had, whose entry) stays the same.
    async fn tell_address(&self, client: &PeerClient, ours: &str, known: Option<&str>, asked: String) {
        let refused = || self.refused_address.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if refused().as_deref() == Some(asked.as_str()) {
            return;
        }
        let mut body = serde_json::json!({ "url": ours });
        self.name_me(&mut body);
        match client.post("/api/v1/home-server/link", body).await {
            Ok(_) => {
                *refused() = None;
                match known {
                    Some(known) => {
                        tracing::info!("placement: told the station this computer's new address {ours} (was {known})")
                    }
                    None => tracing::info!("placement: told the station this computer's new address {ours}"),
                }
            }
            Err(error) => {
                *refused() = Some(asked);
                tracing::warn!("placement: the station not told this computer's new address: {error}");
            }
        }
    }

    /// The station silent a few looks in a row: its address may have changed. The stations that announce themselves
    /// on the network are asked — the one that opens with the pair's key is ours.
    async fn maybe_search(&self) {
        let due = {
            let mut misses = self.misses.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            misses.0 += 1;
            let due = misses.0 >= SEARCH_AFTER && misses.1.is_none_or(|at| at.elapsed() >= SEARCH_EVERY);
            if due {
                misses.1 = Some(std::time::Instant::now());
            }
            due
        };
        if !due {
            return;
        }
        let found = crate::stations::connect::discovery::discover_stations(1500).await;
        self.find_among(found.into_iter().map(|station| station.address).collect()).await;
    }

    /// Of these addresses, the one where the station's gateway opens with the pair's key becomes the record's.
    pub async fn find_among(&self, addresses: Vec<String>) -> Option<String> {
        let mut record = self.on_station()?;
        let key = self.pair_key()?;
        for address in addresses.into_iter().filter(|address| *address != record.address) {
            let client = PeerClient::new(&address, record.port, &key);
            let Ok(health) = client.health().await else { continue };
            if health.pointer("/placement/role").and_then(Value::as_str) != Some("station") {
                continue;
            }
            if client.settings().await.is_err() {
                continue;
            }
            tracing::info!("placement: the station's gateway found at {address} (was {})", record.address);
            record.address = address.clone();
            self.store(&record, None).ok()?;
            *self.misses.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = (0, None);
            self.events.emit(GatewayEvent::PlacementChanged { what: "address".into() });
            return Some(address);
        }
        None
    }

    pub fn set_teller(&self, teller: Teller) {
        let _ = self.teller.set(teller);
    }

    /// What the household should know about the station's gateway now.
    pub fn warnings(&self) -> Vec<Warning> {
        let mut warnings = Vec::new();
        let Some(record) = self.on_station() else { return warnings };
        let live = self.live();
        // The 2 minutes count from the move too: a fresh record has not heard the station yet, and it reboots for a
        // minute after a move (live, 10.11: «не отвечает» came at once).
        let quiet = |at: Option<&str>| at.is_none_or(|at| older_than(at, SILENT_AFTER));
        // An update may stop its gateway for a minute or two (stopped.rs): not a silence to tell of.
        let silent = live.checked_at.is_some()
            && !live.reachable
            && !live.updating
            && quiet(live.seen_at.as_deref())
            && quiet(record.moved_at.as_deref());
        if silent {
            let since = live
                .seen_at
                .as_deref()
                .map(local_time)
                .map(|at| crate::tr!(placement::since_at, at = at))
                .unwrap_or_default();
            warnings.push(Warning { kind: "silent", text: crate::tr!(placement::hub_on_speaker_is, since = since) });
        }
        if live.reachable && live.key_refused {
            warnings.push(Warning { kind: "keyRefused", text: crate::tr!(placement::speaker_does_not_take_this) });
        }
        if let (true, Some(health)) = (live.reachable, live.health.as_ref()) {
            if health.pointer("/placement/voice/local").and_then(Value::as_bool) == Some(false) {
                let text = match health.pointer("/placement/voice/pointsTo").and_then(Value::as_str) {
                    Some("yandex") => crate::tr!(placement::speaker_s_voice_goes_to_its),
                    _ => crate::tr!(placement::speaker_s_voice_does),
                };
                warnings.push(Warning { kind: "voiceAway", text });
            }
            // The station leans on this computer but does not reach it (Windows test 21.11: the firewall kept it out,
            // and only the station's panel said «Турбо нет»). The station's own words, and what to do on this computer.
            let leans = health.pointer("/placement/homeServer/enabled").and_then(Value::as_bool) == Some(true);
            if leans && health.pointer("/placement/homeServer/state").and_then(Value::as_str) == Some("down") {
                let url = health.pointer("/placement/homeServer/url").and_then(Value::as_str).unwrap_or_default();
                let why = health.pointer("/placement/homeServer/error").and_then(Value::as_str).unwrap_or_default();
                warnings.push(Warning { kind: "unreached", text: unreached_words(url, why, cfg!(windows)) });
            }
            if let Some(case) = health.pointer("/placement/safetyLast") {
                let at = case.get("at").and_then(Value::as_str).map(local_time).unwrap_or_default();
                let what = match case.get("what").and_then(Value::as_str) {
                    Some("previous-version") => crate::tr!(placement::new_version_did),
                    _ => crate::tr!(placement::duowave_did_not_come_up),
                };
                warnings.push(Warning {
                    kind: "safety",
                    text: crate::tr!(placement::safeguard_fired_at, at = at, what = what),
                });
            }
        }
        warnings
    }

    /// Tells each new warning once, by the station watch's ways.
    fn tell_news(&self) {
        let warnings = self.warnings();
        let fresh: Vec<String> = {
            let mut told = self.told.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let now: Vec<String> = warnings.iter().map(|warning| warning.text.clone()).collect();
            let fresh = now.iter().filter(|text| !told.contains(text)).cloned().collect();
            *told = now;
            fresh
        };
        if let Some(teller) = self.teller.get() {
            for text in fresh {
                teller(text);
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn record(&self) -> Option<StationPlacement> {
        self.settings.get(&STATION_PLACEMENTS, None).and_then(|all| all.get(&self.key).cloned())
    }

    /// This station's record kept, beside the other stations'.
    fn store(&self, record: &StationPlacement, actor: Option<Actor>) -> Result<(), ApiError> {
        let mut all = self.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default();
        all.insert(self.key.clone(), record.clone());
        self.settings.set(&STATION_PLACEMENTS, &all, actor)
    }

    /// The gateway runs on the station (alone or with this computer as its server).
    pub fn on_station(&self) -> Option<StationPlacement> {
        self.record().filter(|record| record.placement.on_station())
    }

    /// The station's name as this computer's list of stations has it («Детская»): /health says it beside the
    /// placement, the panels name the station by it (the helper's widgets, the station's window).
    pub fn name(&self) -> Option<String> {
        let device = self.record()?.device?;
        super::service::station_name(&self.db, &device)
    }

    pub fn set_record(&self, record: Option<&StationPlacement>, actor: Option<Actor>) -> Result<(), ApiError> {
        match record {
            Some(record) => self.store(record, actor)?,
            None => {
                let mut all = self.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default();
                if all.remove(&self.key).is_some() {
                    self.settings.set(&STATION_PLACEMENTS, &all, actor)?;
                    // What the station showed through the helper's pass goes with it.
                    super::proxy::forget_copies(self.config.skills.state_dir.as_deref(), &self.key);
                }
            }
        }
        *self.lock() = Live::default();
        self.events.emit(GatewayEvent::PlacementChanged { what: "record".into() });
        Ok(())
    }

    /// This station's pair key: its own — the one it gave when it was linked (`link`), or the one a move from here
    /// installed on it — else the computer's one key from before, which a station moved or linked before each had its
    /// own still opens with.
    pub fn pair_key(&self) -> Option<String> {
        self.secrets.get(&station_secret(&self.key)).or_else(|| self.secrets.get(PEER_SECRET))
    }

    /// The station's own pair key, when it has one: the one it gave when it was linked, or the one a move installed.
    /// A move installs it again (a station installed again after a reset gets the same); a station without one gets a
    /// new one, kept once it has it (`keep_key`). Never the computer's one key (`PEER_SECRET`): every station moved
    /// before opens with that one, and the admin of one station, who may take its key (`/api/v1/placement/pair`),
    /// would be the admin of them all (review S2). A station on that key gets its own at its next move.
    pub fn own_key(&self) -> Option<String> {
        self.secrets.get(&station_secret(&self.key))
    }

    /// The key a move installed on the station, kept as its own: this computer opens it with it from now.
    pub fn keep_key(&self, key: &str) -> Result<(), ApiError> {
        self.secrets.set(&station_secret(&self.key), Some(key))
    }

    /// The station's own key, made now and kept when it has none — for a station set up with it (the tests' pretend
    /// ones). Not for a station that opens with the computer's one key: it would not open with this.
    pub fn peer_key(&self) -> Result<String, ApiError> {
        if let Some(key) = self.own_key() {
            return Ok(key);
        }
        let key = super::peer::new_key();
        self.keep_key(&key)?;
        Ok(key)
    }

    /// Links to a gateway on the station put there by hand: it must answer as the station's, with this key.
    pub async fn link(
        &self,
        address: &str,
        port: u16,
        key: &str,
        actor: Option<Actor>,
    ) -> Result<StationGatewayView, String> {
        let client = PeerClient::new(address, port, key);
        let health = client.health().await?;
        if health.pointer("/placement/role").and_then(Value::as_str) != Some("station") {
            return Err(crate::tr!(placement::what_answers_at));
        }
        // The key is checked by what only the pair may read.
        client.settings().await.map_err(|_| crate::tr!(placement::speaker_did_not_accept))?;
        let placement = match health.pointer("/placement/placement").and_then(Value::as_str) {
            Some("stationServer") => Placement::StationServer,
            _ => Placement::Station,
        };
        // The home's settings live at its centre, the station (docs/plans/home-and-devices.md, stage 3).
        let settings_home = crate::settings::definitions::SettingsHome::Station;
        // This station's own: another station linked later keeps its own beside it.
        self.secrets.set(&station_secret(&self.key), Some(key)).map_err(|error| error.message)?;
        let record = StationPlacement {
            placement,
            address: address.to_string(),
            port,
            device: None,
            settings_home,
            auto_update: false,
            managed: false,
            home_key_id: None,
            moved_at: Some(now_iso()),
        };
        self.set_record(Some(&record), actor).map_err(|error| error.message)?;
        self.poll().await;
        Ok(self.view())
    }

    /// «Связать заново» (issue #11): the station took a new pair key — installed again with its data gone, or its key
    /// changed by hand — and refuses this computer's. The key it gave now goes in place of the old one, checked as a
    /// first link checks it; the record stays as it is (its device, its auto-update, its home key), and nothing else of
    /// the station changes here.
    pub async fn relink(&self, key: &str) -> Result<StationGatewayView, String> {
        let record = self.on_station().ok_or_else(|| crate::tr!(placement::hub_is_not))?;
        let client = PeerClient::new(&record.address, record.port, key);
        let health = client.health().await?;
        if health.pointer("/placement/role").and_then(Value::as_str) != Some("station") {
            return Err(crate::tr!(placement::what_answers_at));
        }
        client.settings().await.map_err(|_| crate::tr!(placement::speaker_did_not_accept))?;
        self.secrets.set(&station_secret(&self.key), Some(key)).map_err(|error| error.message)?;
        self.lock().sync_error = None;
        self.note_key(false);
        tracing::info!(target: "placement", "station {}: linked again with the pair key it gave", self.key);
        self.poll().await;
        Ok(self.view())
    }

    pub fn client(&self) -> Option<PeerClient> {
        let record = self.on_station()?;
        let key = self.pair_key()?;
        Some(PeerClient::new(&record.address, record.port, &key))
    }

    pub fn live(&self) -> Live {
        let live = self.lock().clone();
        let sent = live.updating.then(|| self.sent.load(Ordering::Relaxed));
        Live { sent, ..live }
    }

    /// The station gateway's version as it said last.
    pub fn station_version(&self) -> Option<String> {
        let live = self.lock();
        live.health.as_ref()?.pointer("/build/version")?.as_str().map(str::to_string)
    }

    fn station_peer_api(&self) -> Option<u64> {
        self.lock().health.as_ref()?.pointer("/build/peerApi")?.as_u64()
    }

    /// The station's gateway answered with a PEER_API from before updates as the archive itself (0.5.1): it would
    /// not know the route, so it is updated by hand once.
    fn too_old_for_archive(&self) -> bool {
        self.station_peer_api().is_some_and(|api| api < peer::ARCHIVE_SINCE_PEER_API)
    }

    /// The version a trial on the station ended without — the new version fell or hung there, not a power cut —
    /// as its /health says (src/updates/trial.rs): the computer does not install it by itself again.
    fn failed_on_trial(&self) -> Option<String> {
        let live = self.lock();
        let failed = live.health.as_ref()?.pointer("/placement/update/trialFailed")?;
        (failed.get("why").and_then(Value::as_str) != Some("rebooted"))
            .then(|| failed.get("version").and_then(Value::as_str).map(str::to_string))
            .flatten()
    }

    fn station_revision(&self) -> Option<u64> {
        self.lock().health.as_ref()?.pointer("/placement/settingsRevision")?.as_u64()
    }

    /// What the panel hears about when it changes: reachable, the version, the revision. Each lock taken alone.
    fn signature(&self) -> (bool, Option<String>, Option<u64>) {
        let reachable = self.lock().reachable;
        (reachable, self.station_version(), self.station_revision())
    }

    /// A newer station build is inside this computer's (or in the release of this version): the version to offer.
    pub fn update_offer(&self) -> Option<String> {
        let station = self.station_version()?;
        let info = payload::info(&self.config);
        if info.source == PayloadSource::None {
            return None;
        }
        is_newer(info.version, &station).then(|| info.version.to_string())
    }

    /// What «Обновить колонку» does now (`plan_update`), by the station's version as it said last.
    pub fn plan(&self) -> Option<StationUpdate> {
        let station = self.station_version()?;
        let info = payload::info(&self.config);
        let sends = if info.source == PayloadSource::None { Err(info.note.clone()) } else { Ok(()) };
        let own = self.updates.get().map(|updates| updates.own_release());
        plan_update(&station, info.version, sends, own.as_ref())
    }

    /// «Обновить компьютер и колонку»: the version the station is to get once this computer runs it.
    fn after_computer(&self) -> Option<StationUpdateAfter> {
        self.settings.get(&STATION_UPDATES_AFTER, None).and_then(|all| all.get(&self.key).cloned())
    }

    fn set_after_computer(&self, version: Option<&str>) -> Result<(), ApiError> {
        let mut all = self.settings.get(&STATION_UPDATES_AFTER, None).unwrap_or_default();
        match version {
            Some(version) => {
                all.insert(self.key.clone(), StationUpdateAfter { version: version.to_string(), at: now_iso() });
            }
            None if all.remove(&self.key).is_none() => return Ok(()),
            None => {}
        }
        self.settings.set(&STATION_UPDATES_AFTER, &all, None)
    }

    pub fn view(&self) -> StationGatewayView {
        let record = self.record();
        let live = self.live();
        // The home's copy older than a day while the centre is on the station: «Mac не видел колонку …».
        let copy_stale = record.as_ref().is_some_and(|record| record.placement.on_station())
            && crate::home::copy::copied_at(&self.db).is_none_or(|at| older_than(&at, Duration::from_secs(86_400)));
        StationGatewayView {
            key: self.key.clone(),
            warnings: self.warnings(),
            version: self.station_version(),
            compatible: self.station_peer_api().is_none_or(|api| api == PEER_API as u64),
            update: self.update_offer(),
            plan: self.plan(),
            after_computer: self.after_computer().map(|after| after.version),
            payload: payload::info(&self.config),
            copied_at: crate::home::copy::copied_at(&self.db),
            record,
            live,
            copy_stale,
        }
    }

    /// One look at the station's gateway, and the sync it calls for.
    pub async fn poll(&self) {
        let Some(client) = self.client() else { return };
        let answered = self.look(&client).await.is_ok();
        // It answers: does it still take this computer's key? Nothing below works without it (issue #11).
        let refused = answered && client.takes_key().await == Some(false);
        self.note_key(refused);
        self.tell_news();
        if !answered {
            self.maybe_search().await;
            return;
        }
        if refused {
            return;
        }
        self.misses.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0 = 0;
        // The home's centre moved (docs/plans/home-and-devices.md, stage 4): this station is its ear now — the computer
        // follows the centre, its address and key, as its Турбо and copy holder.
        if self.follow_centre(&client).await {
            return;
        }
        self.keep_links(&client).await;
        self.report_network(&client).await;
        match self.sync(&client).await {
            Ok(()) => self.lock().sync_error = None,
            Err(error) => {
                // Into the journal once while it holds: a sending held back says the same every look.
                let again = self.lock().sync_error.as_deref() == Some(error.as_str());
                if !again {
                    tracing::warn!("placement: the settings sync with the station: {error}");
                }
                self.lock().sync_error = Some(error);
            }
        }
        // The home's copy is taken above, before anything goes to the station.
        if !self.follow_up().await {
            self.auto_update().await;
        }
    }

    /// «Состояние дома» at the centre (docs/plans/home-setup-flow.md, stage 4): this computer tells the station what may
    /// keep the station from reaching it — Windows' network and firewall — over its own look, outbound, which a closed
    /// firewall lets through while the station's calls in are refused. Once on a change and at most every 5 minutes
    /// while there is something to tell; a station of a build before it answers 404, and nothing more is sent.
    async fn report_network(&self, client: &PeerClient) {
        use std::collections::HashMap;
        use std::sync::LazyLock;
        static SENT: LazyLock<Mutex<HashMap<String, (String, std::time::Instant)>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));
        let Some(network) = crate::platform::windows_net::last() else { return };
        let advice = crate::platform::windows_net::advice(&network);
        let mut report = serde_json::json!({ "closed": network.likely_closed(), "advice": advice });
        self.name_me(&mut report);
        let text = report.to_string();
        {
            let sent = SENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((last, at)) = sent.get(&self.key) {
                let fresh = at.elapsed() < Duration::from_secs(5 * 60);
                if last == &text && (fresh || advice.is_none()) {
                    return;
                }
            }
        }
        if client.post("/api/v1/home/turbo-network", report).await.is_ok() {
            SENT.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(self.key.clone(), (text, std::time::Instant::now()));
        }
    }

    /// Another record of this computer is at that centre.
    fn centre_followed_already(&self, address: &str, port: u16) -> bool {
        let all = self.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default();
        followed_elsewhere(&all, &self.key, address, port)
    }

    /// The watched station became an ear of another centre: the record moves to the centre with its key. True when it
    /// moved, or when it is an ear of a centre this computer follows already: nothing more to do with it this look.
    async fn follow_centre(&self, client: &PeerClient) -> bool {
        let ear = self.live().health.as_ref().and_then(|health| health.pointer("/placement/earOf").cloned());
        if ear.is_none() {
            return false;
        }
        let Ok(answer) = client.get("/api/v1/home/ear-centre").await else { return false };
        let Some(centre) = answer.get("centre").filter(|centre| !centre.is_null()) else { return false };
        let (Some(address), Some(port), Some(key)) = (
            centre.get("address").and_then(Value::as_str),
            centre.get("port").and_then(Value::as_u64).and_then(|port| u16::try_from(port).ok()),
            centre.get("key").and_then(Value::as_str),
        ) else {
            return false;
        };
        let Some(mut record) = self.record() else { return false };
        if record.address == address && record.port == port {
            return false;
        }
        // This computer follows that centre already: the station is an ear it took into the home itself («Ещё
        // колонка», stage 5 of docs/plans/home-setup-flow.md) — its record stays the ear's, so the panel counts it in
        // the home, and nothing more is done with it here: the centre keeps it. Moving it made the centre's second
        // record and the ear «не в доме» (pretend stations, 23.11).
        if self.centre_followed_already(address, port) {
            return true;
        }
        if self.keep_key(key).is_err() {
            return false;
        }
        tracing::info!("placement: the home's centre moved to {address}:{port}; this computer follows it");
        record.address = address.to_string();
        record.port = port;
        record.device = None;
        record.moved_at = Some(now_iso());
        let _ = self.set_record(Some(&record), None);
        true
    }

    /// The station gateway's /health, asked now and kept: whether it answers and what it says. The panel hears when
    /// that changed (`signature`).
    async fn look(&self, client: &PeerClient) -> Result<(), String> {
        let before = self.signature();
        let answer = client.look().await;
        // An answer — even one with an error — ends an outage; no answer at all begins one or goes on with it.
        match &answer {
            Err(missed) if missed.gone => self.missed(&missed.said, &missed.why),
            _ => self.answered(),
        }
        let outcome = {
            let mut live = self.lock();
            live.checked_at = Some(now_iso());
            match answer {
                Ok(health) => {
                    live.reachable = true;
                    live.seen_at = live.checked_at.clone();
                    live.error = None;
                    live.health = Some(health);
                    Ok(())
                }
                Err(missed) => {
                    live.reachable = false;
                    live.error = Some(missed.said.clone());
                    Err(missed.said)
                }
            }
        };
        if outcome.is_ok() {
            self.learn_device();
        }
        if before != self.signature() {
            self.events.emit(GatewayEvent::PlacementChanged { what: "station".into() });
        }
        outcome
    }

    /// Whether the station refuses this computer's pair key now: the panel hears of a change, the journal says it once.
    fn note_key(&self, refused: bool) {
        let was = std::mem::replace(&mut self.lock().key_refused, refused);
        if was == refused {
            return;
        }
        if refused {
            tracing::warn!(target: "placement", "station {}: it refuses this computer's pair key (installed again?)", self.key);
        } else {
            tracing::info!(target: "placement", "station {}: it takes this computer's pair key again", self.key);
        }
        self.events.emit(GatewayEvent::PlacementChanged { what: "station".into() });
    }

    /// The station's device as its /health says it, into a record that does not know it yet: a station linked by the
    /// code (not moved here by this computer) — the panel tells the hub and its ears from the stations not in the home
    /// by it (pretend stations, 23.11: it offered them all «Подключить к дому»). A known device is never replaced.
    fn learn_device(&self) {
        let said = self.lock().health.as_ref().and_then(device_of);
        let Some(device) = said else { return };
        let Some(mut record) = self.record() else { return };
        if record.device.is_some() {
            return;
        }
        record.device = Some(device);
        if self.store(&record, None).is_ok() {
            self.events.emit(GatewayEvent::PlacementChanged { what: "station".into() });
        }
    }

    /// Nothing answered — a look, or a request of the pass: refused, no route, no answer in time. The first miss of an
    /// outage marks the station away: one line in the journal with why, the panel told at once, and a look every few
    /// seconds until it answers. The misses after it say nothing more (a tester's journal, 22.11: 550 of 600 lines were
    /// «pass to the station: error sending request», one per request, with no cause).
    pub fn missed(&self, said: &str, why: &str) {
        let first = {
            let mut live = self.lock();
            live.reachable = false;
            live.error = Some(said.to_string());
            live.tried = Some(Instant::now());
            let first = live.away_since.is_none();
            if first {
                live.away_since = Some(now_ms());
            }
            first
        };
        if first {
            tracing::warn!(target: "placement", "station {}: no link — {why}", self.key);
            self.events.emit(GatewayEvent::PlacementChanged { what: "station".into() });
        }
        self.look_while_away();
    }

    /// The station answered — a look, or a request of the pass: an outage ends, with one line of how long it lasted.
    pub fn answered(&self) {
        let since = {
            let mut live = self.lock();
            let since = live.away_since.take();
            if since.is_some() {
                live.reachable = true;
                live.seen_at = Some(now_iso());
                live.error = None;
                live.tried = None;
            }
            since
        };
        if let Some(since) = since {
            let lasted = lasted(now_ms().saturating_sub(since));
            tracing::info!(target: "placement", "station {}: link back after {lasted}", self.key);
            self.events.emit(GatewayEvent::PlacementChanged { what: "station".into() });
        }
    }

    /// Since when the station is away (unix ms); None while it answers.
    pub fn away_since(&self) -> Option<u64> {
        self.lock().away_since
    }

    /// The pass may try the station now: it answers, or it has not been tried for a few seconds — then this request is
    /// the try. Otherwise the pass answers from its copy at once.
    pub fn worth_a_try(&self) -> bool {
        let mut live = self.lock();
        if live.away_since.is_none() {
            return true;
        }
        let due = live.tried.is_none_or(|at| at.elapsed() >= AWAY_LOOK);
        if due {
            live.tried = Some(Instant::now());
        }
        due
    }

    /// While the station is away: a look every few seconds, for the first minutes of the outage, so the panel sees it
    /// back by itself. One such round at a time; the 30-s round goes on as before.
    fn look_while_away(&self) {
        if !self.lately_away() || self.looking.swap(true, Ordering::SeqCst) {
            return;
        }
        let (Some(me), Ok(runtime)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            self.looking.store(false, Ordering::SeqCst);
            return;
        };
        runtime.spawn(async move {
            while me.lately_away() {
                tokio::time::sleep(AWAY_LOOK).await;
                let Some(client) = me.client() else { break };
                if me.look(&client).await.is_ok() {
                    me.tell_news();
                }
            }
            me.looking.store(false, Ordering::SeqCst);
            // Away again between the last look and here: its round begins.
            if me.lately_away() && me.client().is_some() {
                me.look_while_away();
            }
        });
    }

    /// Away, and for less than the minutes the looks every few seconds go on.
    fn lately_away(&self) -> bool {
        self.away_since().is_some_and(|since| now_ms().saturating_sub(since) < AWAY_LOOKS_FOR.as_millis() as u64)
    }

    /// The home's copy (docs/plans/home-and-devices.md, stage 3): the station's gateway is the home's centre and the
    /// only one that writes the home; this computer keeps a copy — a new revision applied here at once, the memory
    /// merged both ways, the changes made while the centre was away sent (src/home/copy.rs). Settings never live here:
    /// a clean install has no «настройки на компьютере».
    async fn sync(&self, client: &PeerClient) -> Result<(), String> {
        if self.on_station().is_none() {
            return Ok(());
        }
        let me = self.settings.get(&GATEWAY_SELF, None).map(|me| me.id).filter(|id| !id.is_empty());
        crate::home::copy::Keeper {
            db: &self.db,
            secrets: &self.secrets,
            settings: &self.settings,
            events: &self.events,
            client,
            revision: self.station_revision(),
            me,
        }
        .keep()
        .await
    }

    pub fn set_auto_update(&self, on: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        let Some(mut record) = self.on_station() else {
            return Err(ApiError::conflict(crate::tr!(placement::hub_is_not)));
        };
        record.auto_update = on;
        self.store(&record, actor)?;
        self.events.emit(GatewayEvent::PlacementChanged { what: "autoUpdate".into() });
        Ok(())
    }

    /// «Обновить колонку» (owner 20.11): what this computer can give the station now — its own newer build, sent in the
    /// background (the panel follows it in the view); or a release newer than this computer, which goes to the computer
    /// first and to the station once the computer runs it (`follow_up`); or, honestly, why not. `wanted` — the version
    /// the station's own panel saw offered (the station reads the feed itself): this computer looks at the feed again
    /// when it knows of nothing that new.
    pub async fn start_update(
        self: &Arc<Self>,
        wanted: Option<&str>,
        actor: Option<Actor>,
    ) -> Result<UpdateStarted, ApiError> {
        if self.client().is_none() {
            return Err(ApiError::conflict(crate::tr!(placement::hub_is_not)));
        }
        if self.too_old_for_archive() {
            return Err(ApiError::conflict(peer::old_station()));
        }
        if self.lock().updating {
            return Err(ApiError::conflict(crate::tr!(placement::speaker_is_already)));
        }
        self.refresh_own(wanted).await;
        match self.plan() {
            Some(StationUpdate::Send { version }) => {
                {
                    let mut live = self.lock();
                    if live.updating {
                        return Err(ApiError::conflict(crate::tr!(placement::speaker_is_already)));
                    }
                    live.updating = true;
                    live.update_error = None;
                    live.update_note = None;
                }
                let me = self.clone();
                tokio::spawn(async move {
                    let _ = me.send_update(actor, false).await;
                });
                Ok(UpdateStarted { way: "send", version })
            }
            Some(StationUpdate::ComputerFirst { version }) => self.computer_first(&version, actor),
            Some(StationUpdate::Blocked { why, .. }) => Err(ApiError::conflict(why)),
            Some(StationUpdate::StationAhead { station, computer }) => Err(ApiError::conflict(crate::tr!(
                placement::speaker_runs_duowave,
                station = station,
                computer = computer
            ))),
            None => Err(ApiError::conflict(self.nothing_newer(wanted))),
        }
    }

    /// This computer's own knowledge of releases made fresh before «Обновить колонку» decides by it: asked now when it
    /// never was, is older than ten minutes, or the station's panel saw a version newer than any this computer knows.
    async fn refresh_own(&self, wanted: Option<&str>) {
        let Some(updates) = self.updates.get() else { return };
        let own = updates.own_release();
        if !own.feed {
            return;
        }
        let known = own.offer.clone().unwrap_or_else(|| own.current.clone());
        let stale = own.checked_at.as_deref().is_none_or(|at| older_than(at, OWN_FRESH));
        if stale || wanted.is_some_and(|wanted| is_newer(wanted, &known)) {
            let _ = updates.check().await;
        }
    }

    /// Nothing to give the station: true «последняя версия» only when nothing newer is known — else why this computer
    /// does not see what the station's panel saw.
    fn nothing_newer(&self, wanted: Option<&str>) -> String {
        let station = self.station_version();
        let Some(wanted) = wanted.filter(|wanted| station.as_deref().is_some_and(|station| is_newer(wanted, station)))
        else {
            return crate::tr!(placement::speaker_has_latest);
        };
        let computer = payload::info(&self.config).version;
        match self.updates.get().map(|updates| updates.own_release()) {
            Some(own) if own.feed => match own.error {
                Some(error) => crate::tr!(placement::speaker_sees_version, wanted = wanted, error = error),
                None => crate::tr!(placement::speaker_sees_version_wanted, wanted = wanted, computer = computer),
            },
            _ => crate::tr!(placement::speaker_sees_version_wanted_and, wanted = wanted, computer = computer),
        }
    }

    /// «Обновить компьютер и колонку до X»: this computer installs its own update (the app's updater, or itself) and
    /// keeps the station's turn through its restart (`STATION_UPDATES_AFTER`); the station follows (`follow_up`).
    fn computer_first(&self, version: &str, actor: Option<Actor>) -> Result<UpdateStarted, ApiError> {
        let Some(updates) = self.updates.get() else {
            return Err(ApiError::conflict(crate::tr!(placement::updates_can_t)));
        };
        self.set_after_computer(Some(version))?;
        // Its own update already under way (the tray's, an urgent one): the station follows it all the same.
        if !updates.own_release().installing {
            if let Err(error) = updates.install() {
                let _ = self.set_after_computer(None);
                return Err(error);
            }
        }
        tracing::info!(
            "placement: the station {} gets {version} after this computer{}: the computer updates itself first",
            self.key,
            actor.map(|actor| format!(" (asked by {})", actor.name)).unwrap_or_default()
        );
        self.events.emit(GatewayEvent::PlacementChanged { what: "update".into() });
        Ok(UpdateStarted { way: "computerFirst", version: version.to_string() })
    }

    /// This computer's build sent to the station, with the panel told it is under way and how it ended. `by_itself` —
    /// nobody asked for it now: a station short of memory is not made silent while somebody uses it.
    async fn send_update(&self, actor: Option<Actor>, by_itself: bool) -> Result<Sent, String> {
        self.sent.store(0, Ordering::Relaxed);
        {
            let mut live = self.lock();
            live.updating = true;
            live.update_error = None;
            live.update_note = None;
        }
        self.events.emit(GatewayEvent::PlacementChanged { what: "update".into() });
        let outcome = self.update_station(actor, by_itself).await;
        {
            let mut live = self.lock();
            live.updating = false;
            live.update_error = outcome.clone().err();
            live.update_note =
                matches!(outcome, Ok(Sent::Waits(_))).then(|| crate::tr!(placement::update_waits_for_quiet));
        }
        self.events.emit(GatewayEvent::PlacementChanged { what: "update".into() });
        outcome
    }

    /// «Обновить компьютер и колонку»: this computer runs the version asked for now (it restarted as it) — the station
    /// gets it, once. Asked a day ago or more, or the station has it already: forgotten. True when it went now.
    async fn follow_up(&self) -> bool {
        let Some(after) = self.after_computer() else { return false };
        let Some(station) = self.station_version() else { return false };
        if !is_newer(&after.version, &station) {
            let _ = self.set_after_computer(None);
            return false;
        }
        if older_than(&after.at, AFTER_COMPUTER_FOR) {
            tracing::info!(
                "placement: the station {} was to get {} after this computer — asked {}, too long ago: dropped",
                self.key,
                after.version,
                after.at
            );
            let _ = self.set_after_computer(None);
            return false;
        }
        // This computer is not the version asked for yet (its update still downloads, or did not go): it waits.
        let Some(sending) = self.update_offer().filter(|sending| !is_newer(&after.version, sending)) else {
            return false;
        };
        if self.lock().updating || self.too_old_for_archive() {
            return false;
        }
        let _ = self.set_after_computer(None);
        tracing::info!("placement: this computer runs {sending} now — the station {} gets it", self.key);
        match self.send_update(None, false).await {
            Ok(sent) => tracing::info!("placement: the station's gateway after this computer's update: {sent:?}"),
            Err(error) => tracing::warn!("placement: the station's gateway not updated after this computer: {error}"),
        }
        true
    }

    /// The station's version is below the feed's urgent floor (scripts/release/critical.txt) and `sending` is not: a
    /// fix it should not wait a click for — this computer sends it by itself, «Обновлять колонку автоматически» or
    /// not (owner 20.11), unless UPDATE_AUTO_CRITICAL turned urgent installs off.
    fn urgent(&self, sending: &str) -> bool {
        let Some(own) = self.updates.get().map(|updates| updates.own_release()) else { return false };
        let (Some(floor), Some(station)) = (own.critical_below, self.station_version()) else { return false };
        own.auto_critical && is_newer(&floor, &station) && !is_newer(&floor, sending)
    }

    /// The station's gateway updated from this computer (the home's copy is here already, src/home/copy.rs): the signed
    /// archive over the home network; the station checks the signature with its own key, puts it in place and starts
    /// again. A station that has too little memory for that is updated over SSH with its gateway stopped (stopped.rs):
    /// at once when somebody asked for the update, after a quiet minute when it goes by itself.
    pub async fn update_station(&self, actor: Option<Actor>, by_itself: bool) -> Result<Sent, String> {
        let client = self.client().ok_or(crate::tr!(placement::hub_is_not_on))?;
        let version = self.update_offer().ok_or(crate::tr!(placement::speaker_has_latest_version))?;
        if self.too_old_for_archive() {
            return Err(peer::old_station());
        }
        let from = self.station_version();
        let payload = payload::load(&self.config).await?;
        let mut way = "archive";
        let sent = if by_itself && self.quiet_minute(&version) {
            // It refused this version for memory already, and waited for this minute.
            Err(peer::Refused::short_of_memory(crate::tr!(placement::update_waits_for_quiet)))
        } else {
            let sent = self.sent.clone();
            match client.upload_update(&payload.version, &payload.archive, &payload.signature, sent).await {
                Ok(_) => self.put_in(&client, &version).await,
                Err(refused) => Err(refused),
            }
        };
        let outcome = match sent {
            Ok(()) => Ok(()),
            Err(refused) => match self.short_of_memory(&refused, &payload).await {
                Ok(None) => Err(refused.said),
                Ok(Some(_)) if by_itself && !self.quiet_minute(&version) => {
                    self.wait_for_quiet(&version);
                    return Ok(Sent::Waits(version));
                }
                Ok(Some((ssh, address))) => {
                    way = "stopped";
                    self.lock().update_note = Some(crate::tr!(placement::update_stops_duowave));
                    self.events.emit(GatewayEvent::PlacementChanged { what: "update".into() });
                    ssh.update(&address, &payload).await
                }
                Err(problem) => {
                    Err(crate::tr!(placement::update_ssh_did_not_open, said = refused.said, problem = problem))
                }
            },
        };
        *self.waiting() = None;
        let error = outcome.as_ref().err().cloned();
        self.note_update(&version, from.as_deref(), way, error.as_deref(), actor.as_ref());
        self.events.emit(GatewayEvent::StationGatewayUpdated {
            version: version.clone(),
            result: if error.is_none() { "done" } else { "failed" }.into(),
            error,
            actor,
        });
        outcome.map(|_| Sent::Done(version))
    }

    /// The station took the archive; whether it put the version in. From 0.41 it does so after its answer, in a process of
    /// its own (updates/take.rs), and a refusal there comes in its /health. One that says neither in time — it is slow, or
    /// the new version does not answer — is left to the watch, as before.
    async fn put_in(&self, client: &PeerClient, version: &str) -> Result<(), peer::Refused> {
        let until = Instant::now() + PUT_IN_WITHIN;
        loop {
            if let Ok(health) = client.health().await {
                let says = |path: &str| health.pointer(path).and_then(Value::as_str);
                if says("/build/version") == Some(version) {
                    return Ok(());
                }
                if says("/placement/update/notTaken/version") == Some(version) {
                    return Err(peer::Refused {
                        status: Some(409),
                        reason: says("/placement/update/notTaken/reason").map(str::to_string),
                        said: says("/placement/update/notTaken/text").unwrap_or_default().to_string(),
                    });
                }
            }
            if Instant::now() >= until {
                return Ok(());
            }
            tokio::time::sleep(PUT_IN_LOOKS).await;
        }
    }

    /// The way over SSH and the station's address, when the refusal was for memory and that way helps. None — the
    /// refusal stands as the station said it. An error — SSH did not open, and so nothing more is known.
    async fn short_of_memory(
        &self,
        refused: &peer::Refused,
        payload: &payload::Payload,
    ) -> Result<Option<(Arc<dyn StoppedUpdates>, String)>, String> {
        // Every version up to 0.40.1 answers 409 for whatever stands in the way, in its own language's words: the
        // reason is seen on the station itself.
        if refused.status != Some(409) {
            return Ok(None);
        }
        let (Some(ssh), Some(record)) = (self.stopped(), self.on_station()) else { return Ok(None) };
        let named = refused.reason.as_deref() == Some(peer::SHORT_OF_MEMORY);
        if !named && refused.reason.is_some() {
            return Ok(None);
        }
        let helps = ssh.helps(&record.address, payload, named).await?;
        Ok(helps.map(|_| (ssh, record.address)))
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait_for_quiet(&self, version: &str) {
        let now = Instant::now();
        let mut waiting = self.waiting();
        if waiting.as_ref().is_none_or(|waiting| waiting.version != version) {
            tracing::info!("placement: {version} waits for a quiet minute of the station {}", self.key);
            *waiting = Some(Waiting { version: version.to_string(), since: now, next: now, quiet: 0 });
        }
    }

    /// Nothing waits any more: the station has the version, or «Обновлять колонку автоматически» was switched off.
    fn stop_waiting(&self) {
        if self.waiting().take().is_some() {
            self.lock().update_note = None;
            self.events.emit(GatewayEvent::PlacementChanged { what: "update".into() });
        }
    }

    /// The quiet minute this version waited for has passed.
    fn quiet_minute(&self, version: &str) -> bool {
        self.waiting().as_ref().is_some_and(|waiting| {
            waiting.version == version && (waiting.quiet >= QUIET_LOOKS || waiting.never_quiet(chrono::Local::now()))
        })
    }

    /// One look at a station whose update waits: whether it may go now. A station of 0.41 and later says itself that
    /// nobody uses it (`placement.update.quiet`); an earlier one is asked over SSH whether its sound card plays.
    async fn look_for_quiet(&self, version: &str) -> bool {
        if !self.waiting().as_ref().is_some_and(|waiting| waiting.version == version && Instant::now() >= waiting.next)
        {
            return false;
        }
        let said = {
            let live = self.lock();
            live.health.as_ref().and_then(|health| health.pointer("/placement/update/quiet")?.as_bool())
        };
        let quiet = match (said, self.stopped(), self.on_station()) {
            (Some(quiet), ..) => quiet,
            (None, Some(ssh), Some(record)) => ssh.playing(&record.address).await.is_ok_and(|playing| !playing),
            _ => false,
        };
        if let Some(waiting) = self.waiting().as_mut() {
            waiting.quiet = if quiet { waiting.quiet + 1 } else { 0 };
            waiting.next = Instant::now() + if quiet { Duration::ZERO } else { BUSY_AGAIN };
        }
        self.quiet_minute(version)
    }

    /// The hub's update in the event log (`hub.update`).
    fn note_update(&self, version: &str, from: Option<&str>, way: &str, error: Option<&str>, actor: Option<&Actor>) {
        use crate::course::{kinds, person, Event, How, DUOWAVE, NONE};
        let who = actor.map(|actor| person(&actor.id)).unwrap_or_else(|| DUOWAVE.into());
        let outcome = if error.is_some() { "failed" } else { "done" };
        self.db.course().write(Event::new(NONE, kinds::HUB_UPDATE, who, How::Seen).data(serde_json::json!({
            "station": self.key, "from": from, "to": version, "way": way, "outcome": outcome, "why": error,
        })));
    }

    /// «Обновлять колонку автоматически», and an urgent fix whatever that switch says (`urgent`): this computer's own
    /// newer build goes to the station by itself, each version once.
    async fn auto_update(&self) {
        let Some(record) = self.on_station() else { return };
        if !record.managed {
            return;
        }
        let Some(version) = self.update_offer() else { return self.stop_waiting() };
        let urgent = self.urgent(&version);
        if !record.auto_update && !urgent {
            return self.stop_waiting();
        }
        // It did not make it through its trial on the station: «Обновить» by hand still may, not this.
        if self.failed_on_trial().is_some_and(|failed| !is_newer(&version, &failed)) {
            return;
        }
        if self.lock().updating {
            return;
        }
        let waits = self.waiting().as_ref().is_some_and(|waiting| waiting.version == version);
        if waits && !self.look_for_quiet(&version).await {
            return;
        }
        if !waits {
            let mut tried = self.auto_tried.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if tried.as_deref() == Some(version.as_str()) {
                return;
            }
            *tried = Some(version.clone());
        }
        if urgent && !record.auto_update {
            tracing::warn!("placement: {version} is an urgent fix for the station {} — sent without a click", self.key);
        }
        match self.send_update(None, true).await {
            Ok(Sent::Done(version)) => {
                tracing::info!("placement: the station's gateway updated to {version} by itself")
            }
            Ok(Sent::Waits(_)) => {}
            Err(error) => tracing::warn!("placement: the station's gateway not updated: {error}"),
        }
    }

    /// The station's placement, for the gateway's /health and the tray.
    pub fn placement(&self) -> Placement {
        self.record().map(|record| record.placement).unwrap_or(Placement::Pc)
    }
}

impl Waiting {
    /// Its sound card has not rested for a day: then the hours before dawn will do.
    fn never_quiet(&self, now: chrono::DateTime<chrono::Local>) -> bool {
        use chrono::Timelike as _;
        self.since.elapsed() >= NEVER_QUIET && (3..5).contains(&now.hour())
    }
}

/// The key a station's placement is kept under: its device when known, else its address — a gateway linked by hand
/// before the station ever spoke to this computer.
pub fn key_of(device: Option<&str>, address: &str) -> String {
    match device.filter(|device| !device.is_empty()) {
        Some(device) => device.to_string(),
        None => format!("at:{address}"),
    }
}

/// The station's own device, as its /health says it (`placement.device`).
fn device_of(health: &Value) -> Option<String> {
    let device = health.pointer("/placement/device").and_then(Value::as_str)?;
    (!device.trim().is_empty()).then(|| device.to_string())
}

/// Of these records, another than `key` is at `address:port`.
fn followed_elsewhere(all: &BTreeMap<String, StationPlacement>, key: &str, address: &str, port: u16) -> bool {
    all.iter().any(|(other, record)| other != key && record.address == address && record.port == port)
}

/// The computer's watches over the stations' gateways, one per station with a placement of its own
/// (docs/plans/placement-per-station.md). What the panel and the moves ask about a station is asked of its watch.
pub struct StationGateways {
    config: Arc<Config>,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    watches: Mutex<BTreeMap<String, Arc<StationGateway>>>,
    teller: OnceLock<Teller>,
    home_addresses: OnceLock<HomeAddresses>,
    updates: OnceLock<Arc<UpdatesService>>,
    stopped: OnceLock<Weak<dyn StoppedUpdates>>,
}

impl StationGateways {
    pub fn new(
        config: Arc<Config>,
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
    ) -> Arc<StationGateways> {
        let gateways = Arc::new(StationGateways {
            config,
            db,
            settings,
            secrets,
            events,
            watches: Mutex::new(BTreeMap::new()),
            teller: OnceLock::new(),
            home_addresses: OnceLock::new(),
            updates: OnceLock::new(),
            stopped: OnceLock::new(),
        });
        gateways.adopt_the_one_before();
        for key in gateways.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default().into_keys() {
            gateways.watch(&key);
        }
        gateways
    }

    /// The one placement kept before each station had its own becomes its station's, with its copies.
    fn adopt_the_one_before(&self) {
        let Some(old) = self.settings.get(&STATION_PLACEMENT, None) else { return };
        let key = key_of(old.device.as_deref(), &old.address);
        let mut all = self.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default();
        all.entry(key.clone()).or_insert(old);
        if self.settings.set(&STATION_PLACEMENTS, &all, None).is_ok() {
            let _ = self.settings.forget(&STATION_PLACEMENT);
            let state = self.config.skills.state_dir.as_deref();
            Backups::for_station(state, &key).adopt_common(state);
            tracing::info!("placement: the computer's one placement is now the station's {key}");
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Arc<StationGateway>>> {
        self.watches.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The station's watch, made when there is none yet (a move to a station new to this computer).
    pub fn watch(&self, key: &str) -> Arc<StationGateway> {
        let mut watches = self.lock();
        if let Some(watch) = watches.get(key) {
            return watch.clone();
        }
        let watch = StationGateway::new(
            self.config.clone(),
            self.db.clone(),
            self.settings.clone(),
            self.secrets.clone(),
            self.events.clone(),
            key,
        );
        if let Some(teller) = self.teller.get() {
            watch.set_teller(teller.clone());
        }
        if let Some(addresses) = self.home_addresses.get() {
            watch.set_home_addresses(addresses.clone());
        }
        if let Some(updates) = self.updates.get() {
            watch.set_updates(updates.clone());
        }
        if let Some(stopped) = self.stopped.get() {
            watch.set_stopped(stopped.clone());
        }
        watches.insert(key.to_string(), watch.clone());
        watch
    }

    /// The stations with a placement here.
    pub fn all(&self) -> Vec<Arc<StationGateway>> {
        self.lock().values().filter(|watch| watch.record().is_some()).cloned().collect()
    }

    /// The station with a placement here under this key, without making a watch for a key nobody knows (the helper's
    /// pass takes any key from the address).
    pub fn find(&self, key: &str) -> Option<Arc<StationGateway>> {
        self.all().into_iter().find(|watch| watch.key() == key)
    }

    /// The station asked about; with none named, the one with a placement here — when it is the only one.
    pub fn pick(&self, key: Option<&str>) -> Option<Arc<StationGateway>> {
        match key.filter(|key| !key.is_empty()) {
            Some(key) => Some(self.watch(key)),
            None => {
                let all = self.all();
                (all.len() == 1).then(|| all[0].clone())
            }
        }
    }

    /// The station whose gateway runs on it at this address (the move back finds it so).
    pub fn at_address(&self, address: &str) -> Option<Arc<StationGateway>> {
        self.all().into_iter().find(|watch| watch.record().is_some_and(|record| record.address == address))
    }

    pub fn views(&self) -> Vec<StationGatewayView> {
        self.all().iter().map(|watch| watch.view()).collect()
    }

    /// No station of this computer's is to come to its /uni.ws: some station's record says its gateway runs on it, and
    /// every station approved here has such a record. The station watch is silent about «не подключена» then
    /// (src/operations/station_watch.rs): the station talks to its own gateway (live, 10.11, it warned all the same).
    pub fn none_here(&self) -> bool {
        let records = self.settings.get(&STATION_PLACEMENTS, None).unwrap_or_default();
        let elsewhere: Vec<(&String, &StationPlacement)> =
            records.iter().filter(|(_, record)| record.placement.on_station()).collect();
        if elsewhere.is_empty() {
            return false;
        }
        let approved: Vec<String> = self
            .db
            .with(|connection| {
                connection
                    .prepare("SELECT device FROM stations WHERE status = 'approved'")?
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect()
            })
            .unwrap_or_default();
        approved.iter().all(|device| {
            elsewhere.iter().any(|(key, record)| *key == device || record.device.as_deref() == Some(device.as_str()))
        })
    }

    pub fn set_teller(&self, teller: Teller) {
        let _ = self.teller.set(teller.clone());
        for watch in self.lock().values() {
            watch.set_teller(teller.clone());
        }
    }

    pub fn set_home_addresses(&self, addresses: HomeAddresses) {
        let _ = self.home_addresses.set(addresses.clone());
        for watch in self.lock().values() {
            watch.set_home_addresses(addresses.clone());
        }
    }

    /// This computer's own updates, for every station's watch (`StationGateway::set_updates`).
    pub fn set_updates(&self, updates: Arc<UpdatesService>) {
        let _ = self.updates.set(updates.clone());
        for watch in self.lock().values() {
            watch.set_updates(updates.clone());
        }
    }

    /// The way over SSH for a station short of memory, for every station's watch (`StationGateway::set_stopped`).
    pub fn set_stopped(&self, stopped: Weak<dyn StoppedUpdates>) {
        let _ = self.stopped.set(stopped.clone());
        for watch in self.lock().values() {
            watch.set_stopped(stopped.clone());
        }
    }

    /// A gateway put on a station by hand: its watch is by its address until the station is known by its device.
    pub async fn link(
        &self,
        address: &str,
        port: u16,
        key: &str,
        actor: Option<Actor>,
    ) -> Result<StationGatewayView, String> {
        // A station this computer already has on the station at this address — moved there from here, so known by its
        // device: linked again in its own record, not a second record beside it (issue #11).
        let known =
            self.at_address(address).filter(|watch| watch.on_station().is_some_and(|record| record.port == port));
        if let Some(known) = known {
            return known.relink(key).await;
        }
        self.watch(&key_of(None, address)).link(address, port, key, actor).await
    }

    /// Every 30 s, each station whose gateway runs on it.
    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                for watch in me.all() {
                    if watch.on_station().is_some() {
                        watch.poll().await;
                    }
                }
                tokio::time::sleep(POLL).await;
            }
        });
    }
}

/// Of this computer's addresses («192.168.1.20», «…:3000»), the one in the station's network — the same first three
/// numbers — else the first: the station dials it without anybody typing it.
pub fn pick_home(addresses: &[String], station: &str) -> Option<String> {
    let net = |address: &str| address.split(':').next().unwrap_or("").rsplit_once('.').map(|(net, _)| net.to_string());
    let station_net = net(station);
    addresses.iter().find(|address| station_net.is_some() && net(address) == station_net).or(addresses.first()).cloned()
}

/// «Колонка не достучалась до этого компьютера»: where it dialed, what it got, and what to do here — on Windows the
/// firewall's or the network's own words when the last look of them says what closes the computer.
fn unreached_words(url: &str, why: &str, windows: bool) -> String {
    let mut text = crate::tr!(services::speaker_could_not, url = url);
    if !why.is_empty() {
        text.push_str(&crate::tr!(services::speaker_says_why, why = why.trim_end_matches('.')));
    }
    if windows {
        let advice = crate::platform::windows_net::last().as_ref().and_then(crate::platform::windows_net::advice);
        text.push(' ');
        text.push_str(&advice.unwrap_or_else(|| crate::tr!(services::allow_duowave_in)));
    } else {
        text.push_str(&crate::tr!(services::is_computer_on));
    }
    text
}

/// «14:02» today, else with the date: as the household reads it.
fn local_time(at: &str) -> String {
    match at.parse::<chrono::DateTime<chrono::Utc>>() {
        Ok(at) => {
            let local = at.with_timezone(&chrono::Local);
            if local.date_naive() == chrono::Local::now().date_naive() {
                local.format("%H:%M").to_string()
            } else {
                local.format("%d.%m %H:%M").to_string()
            }
        }
        Err(_) => at.to_string(),
    }
}

/// How long an outage lasted, for the journal: «42 s», «4 min 12 s», «2 h 5 min».
fn lasted(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::routing::{get, post};
    use axum::Router;

    use super::*;
    use crate::config::Env;
    use crate::placement::transfer;
    use crate::settings::definitions::SettingsHome;
    use crate::settings::definitions::{ModeSetting, PanelMode, KEEP_REQUESTS, MODE};

    #[test]
    fn an_outage_reads_in_seconds_minutes_or_hours() {
        assert_eq!(lasted(42_400), "42 s");
        assert_eq!(lasted(252_000), "4 min 12 s");
        assert_eq!(lasted(7_500_000), "2 h 5 min");
    }

    /// A pretend station gateway of this build: /health with a revision, its settings sealed with the pair's key, and
    /// what it was sent.
    async fn station(key: &str, revision: Arc<AtomicUsize>, received: Arc<Mutex<Vec<transfer::Bundle>>>) -> u16 {
        pretend(key, Pretend::current(revision, received)).await
    }

    /// What a pretend station gateway says and holds, and what the computer asked of it.
    struct Pretend {
        revision: Arc<AtomicUsize>,
        received: Arc<Mutex<Vec<transfer::Bundle>>>,
        version: Mutex<String>,
        /// The schema its import knows: a package that needs a newer one is refused as every build's route refuses it
        /// (routes.rs, `import`), before anything is kept.
        knows: AtomicUsize,
        /// What its /health says it knows (`build.settingsSchema`): a build from before it was said, nothing.
        says: Mutex<Option<u32>>,
        /// Its own settings as its package carries them. At an earlier build a package taken goes into them as that
        /// build's import applies it (`transfer::earlier_import`).
        own: Mutex<BTreeMap<String, Value>>,
        /// «GET transfer», «POST transfer», «refused», «home station»: what the computer asked of it, in order.
        calls: Mutex<Vec<String>>,
        /// The key it checks an update's signature with, as a station checks it with its own (UPDATE_PUBKEY there);
        /// None — it takes no update.
        update_key: Mutex<Option<String>>,
        /// The versions of the updates it took: it restarted as each.
        updates: Mutex<Vec<String>>,
        /// It refuses an update with this reason, as a station short of memory does; an empty one — an earlier version,
        /// which names none.
        refuses: Mutex<Option<&'static str>>,
        /// It takes the archive and then does not put the version in, as a station of 0.41 tells: the reason.
        not_taken: Mutex<Option<&'static str>>,
        /// Whether nobody uses it, as a station of 0.41 says; None — an earlier version.
        quiet: Mutex<Option<bool>>,
    }

    impl Pretend {
        /// A station's gateway of this build: it knows this build's schema and says so.
        fn current(revision: Arc<AtomicUsize>, received: Arc<Mutex<Vec<transfer::Bundle>>>) -> Arc<Pretend> {
            Arc::new(Pretend {
                revision,
                received,
                version: Mutex::new("0.0.1".into()),
                knows: AtomicUsize::new(transfer::SCHEMA as usize),
                says: Mutex::new(Some(transfer::SCHEMA)),
                own: Mutex::new(BTreeMap::new()),
                calls: Mutex::new(Vec::new()),
                update_key: Mutex::new(None),
                updates: Mutex::new(Vec::new()),
                refuses: Mutex::new(None),
                not_taken: Mutex::new(None),
                quiet: Mutex::new(None),
            })
        }

        fn updates(&self) -> Vec<String> {
            self.updates.lock().unwrap().clone()
        }

        fn fresh() -> Arc<Pretend> {
            Pretend::current(Arc::new(AtomicUsize::new(1)), Arc::new(Mutex::new(Vec::new())))
        }

        fn received(&self) -> Vec<transfer::Bundle> {
            self.received.lock().unwrap().clone()
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    async fn pretend(key: &str, station: Arc<Pretend>) -> u16 {
        let db = Arc::new(Db::memory());
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let (key_out, key_in) = (key.to_string(), key.to_string());
        let (seen, read, sent, told, updated) =
            (station.clone(), station.clone(), station.clone(), station.clone(), station);
        let signed = key.to_string();
        // The home's copy beside the package (src/home/copy.rs): its memory both ways and who holds a copy.
        let router = Router::new()
            // Who is signed in: the pair's key is, another key is not (`401`, as a station installed again says it).
            .route(
                "/api/v1/auth/me",
                get(move |headers: axum::http::HeaderMap| {
                    let given = headers.get(axum::http::header::AUTHORIZATION).and_then(|value| value.to_str().ok());
                    let taken = given == Some(format!("Bearer {signed}").as_str());
                    async move {
                        if taken {
                            (axum::http::StatusCode::OK, axum::Json(serde_json::json!({"message": {"kind": "helper"}})))
                        } else {
                            (
                                axum::http::StatusCode::UNAUTHORIZED,
                                axum::Json(serde_json::json!({"message": "sign in"})),
                            )
                        }
                    }
                }),
            )
            .route(
                "/api/v1/home/memory",
                get(|| async { axum::Json(serde_json::json!({"message": {"rows": {}, "newest": null}})) })
                    .post(|| async { axum::Json(serde_json::json!({"message": {"merged": 0}})) }),
            )
            .route("/api/v1/home/held", post(|| async { axum::Json(serde_json::json!({"message": {"ok": true}})) }))
            // An update from the computer (PEER_API 2), taken as a station takes it: its signature by the station's
            // key, its release.json — the station's platform, the version sent, newer than its own — then it
            // restarts as that version.
            .route(
                "/api/v1/updates/archive",
                post(move |headers: axum::http::HeaderMap, body: axum::body::Bytes| {
                    let header = |name: &str| {
                        headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_string()
                    };
                    let (version, signature) =
                        (header(crate::updates::VERSION_HEADER), header(crate::updates::SIGNATURE_HEADER));
                    let key = updated.update_key.lock().unwrap().clone();
                    let current = updated.version.lock().unwrap().clone();
                    let checked = key.ok_or_else(|| "no key".to_string()).and_then(|key| {
                        let keys = crate::updates::verify::public_keys(&key)?;
                        crate::updates::verify::verify_any(&keys, &body, &signature)?;
                        crate::updates::install::check_release(&body, payload::STATION_PLATFORM, &version, &current)
                            .map(|_| ())
                    });
                    let refuses = *updated.refuses.lock().unwrap();
                    if checked.is_ok() && refuses.is_none() {
                        updated.updates.lock().unwrap().push(version.clone());
                        if updated.not_taken.lock().unwrap().is_none() {
                            *updated.version.lock().unwrap() = version;
                        }
                    }
                    async move {
                        if let Some(reason) = refuses {
                            let mut body = serde_json::json!({ "message": "short of memory" });
                            if !reason.is_empty() {
                                body["errors"] = serde_json::json!({ "reason": [reason] });
                            }
                            return (axum::http::StatusCode::CONFLICT, axum::Json(body));
                        }
                        match checked {
                            Ok(()) => (
                                axum::http::StatusCode::CREATED,
                                axum::Json(serde_json::json!({"message": {"installing": true}})),
                            ),
                            Err(why) => {
                                (axum::http::StatusCode::BAD_REQUEST, axum::Json(serde_json::json!({ "message": why })))
                            }
                        }
                    }
                }),
            )
            .route(
                "/health",
                get(move || {
                    let version = seen.version.lock().unwrap().clone();
                    let mut build = serde_json::json!({"version": version, "peerApi": PEER_API});
                    if let Some(schema) = *seen.says.lock().unwrap() {
                        build["settingsSchema"] = serde_json::json!(schema);
                    }
                    let revision = seen.revision.load(Ordering::Relaxed);
                    let mut placement = serde_json::json!({"role": "station", "settingsRevision": revision});
                    if let Some(quiet) = *seen.quiet.lock().unwrap() {
                        placement["update"] = serde_json::json!({ "quiet": quiet });
                    }
                    if let Some(reason) = *seen.not_taken.lock().unwrap() {
                        let version = seen.updates.lock().unwrap().last().cloned();
                        placement["update"]["notTaken"] =
                            serde_json::json!({ "version": version, "reason": reason, "text": "not put in" });
                    }
                    async move {
                        axum::Json(serde_json::json!({"message": {
                            "status": "ok",
                            "build": build,
                            "placement": placement
                        }}))
                    }
                }),
            )
            .route(
                "/api/v1/transfer",
                get(move || {
                    read.calls.lock().unwrap().push("GET transfer".into());
                    let mut bundle = transfer::export(&db, &secrets, "station").unwrap();
                    bundle.revision = read.revision.load(Ordering::Relaxed) as u64;
                    bundle.settings.extend(read.own.lock().unwrap().clone());
                    let sealed = transfer::seal(&bundle, &key_out);
                    async move { axum::Json(serde_json::json!({ "message": sealed })) }
                })
                .post(move |axum::Json(sealed): axum::Json<Value>| {
                    let bundle = transfer::open(&sealed, &key_in).unwrap();
                    let knows = sent.knows.load(Ordering::Relaxed);
                    let newer = bundle.schema as usize > knows;
                    sent.calls.lock().unwrap().push(if newer { "refused" } else { "POST transfer" }.into());
                    if !newer {
                        if knows < transfer::KEYS_IN_SETTINGS_SCHEMA as usize {
                            transfer::earlier_import(&mut sent.own.lock().unwrap(), &bundle).unwrap();
                        }
                        sent.received.lock().unwrap().push(bundle);
                    }
                    async move {
                        if newer {
                            let refusal = serde_json::json!({ "message": transfer::NOT_FOR_THIS_GATEWAY });
                            (axum::http::StatusCode::BAD_REQUEST, axum::Json(refusal))
                        } else {
                            let applied = serde_json::json!({"message": {"applied": "restart"}});
                            (axum::http::StatusCode::CREATED, axum::Json(applied))
                        }
                    }
                }),
            )
            .route(
                "/api/v1/placement/settings-home",
                post(move |axum::Json(body): axum::Json<Value>| {
                    told.calls.lock().unwrap().push(format!("home {}", body["home"].as_str().unwrap_or("?")));
                    async { axum::Json(serde_json::json!({"message": {}})) }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        port
    }

    fn computer(dir: &std::path::Path) -> (Arc<StationGateway>, Arc<SettingsService>) {
        let config = Arc::new(Config::for_tests(&Env::from_pairs([("STATE_DIR", dir.to_string_lossy().into_owned())])));
        let db = Arc::new(Db::memory());
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        (StationGateway::new(config, db, settings.clone(), secrets, EventBus::new(), "dev1"), settings)
    }

    fn placed(address: &str, device: Option<&str>, placement: Placement) -> StationPlacement {
        StationPlacement {
            placement,
            address: address.into(),
            port: 8790,
            device: device.map(str::to_string),
            settings_home: SettingsHome::Station,
            auto_update: false,
            managed: true,
            home_key_id: None,
            moved_at: None,
        }
    }

    fn gateways(dir: &std::path::Path, settings: Arc<SettingsService>, db: Arc<Db>) -> Arc<StationGateways> {
        let config = Arc::new(Config::for_tests(&Env::from_pairs([("STATE_DIR", dir.to_string_lossy().into_owned())])));
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        StationGateways::new(config, db, settings, secrets, EventBus::new())
    }

    #[test]
    fn the_computers_one_placement_becomes_its_stations_with_its_copies() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        settings.set(&STATION_PLACEMENT, &placed("192.0.2.23", Some("h:kitchen"), Placement::Station), None).unwrap();
        let common = dir.path().join("station-backups");
        std::fs::create_dir_all(&common).unwrap();
        std::fs::write(common.join("20261107-010000-r3.json"), b"{}").unwrap();

        let all = gateways(dir.path(), settings.clone(), db);
        assert!(settings.get(&STATION_PLACEMENT, None).is_none(), "the old record is gone");
        let kitchen = all.pick(None).expect("the only one with a placement");
        assert_eq!((kitchen.key(), kitchen.record().unwrap().address.as_str()), ("h:kitchen", "192.0.2.23"));
        assert_eq!(kitchen.backups.list().len(), 1, "its copies moved into its folder");
        assert!(!common.join("20261107-010000-r3.json").exists());
    }

    #[test]
    fn two_stations_each_its_own_placement_and_a_move_of_one_leaves_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let all = gateways(dir.path(), settings.clone(), db);
        let kitchen = all.watch("h:kitchen");
        let bedroom = all.watch("h:bedroom");
        kitchen.set_record(Some(&placed("192.0.2.23", Some("h:kitchen"), Placement::Station)), None).unwrap();
        bedroom.set_record(Some(&placed("192.0.2.24", Some("h:bedroom"), Placement::Pc)), None).unwrap();

        assert!(all.pick(None).is_none(), "two stations: which one must be said");
        assert_eq!(all.pick(Some("h:bedroom")).unwrap().record().unwrap().placement, Placement::Pc);
        assert_eq!(all.at_address("192.0.2.23").unwrap().key(), "h:kitchen");
        assert!(kitchen.on_station().is_some() && bedroom.on_station().is_none());

        kitchen.set_record(None, None).unwrap();
        assert_eq!(bedroom.record().unwrap().address, "192.0.2.24", "the other station's stays");
        assert_eq!(all.views().len(), 1);
        assert_eq!(key_of(None, "192.0.2.25"), "at:192.0.2.25");
    }

    #[tokio::test]
    async fn a_station_that_does_not_answer_is_said_so() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.peer_key().unwrap();
        let record = StationPlacement {
            placement: Placement::StationServer,
            address: "127.0.0.1".into(),
            port: 9,
            device: None,
            settings_home: SettingsHome::Station,
            auto_update: false,
            managed: true,
            home_key_id: None,
            moved_at: None,
        };
        watch.set_record(Some(&record), None).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        watch.set_teller(Arc::new(move |text| heard.lock().unwrap().push(text)));
        watch.poll().await;
        watch.poll().await;
        let view = watch.view();
        assert!(!view.live.reachable);
        assert!(view.live.error.is_some());
        assert!(view.copy_stale, "no copy at all");
        assert_eq!(view.warnings.iter().map(|warning| warning.kind).collect::<Vec<_>>(), vec!["silent"]);
        assert_eq!(told.lock().unwrap().len(), 1, "told once while it holds");
    }

    /// Live, 10.11: «Шлюз на колонке не отвечает» came right after the move — the fresh record had heard nothing yet,
    /// and the station reboots for a minute. The 2 minutes count from the move.
    #[tokio::test]
    async fn a_station_just_moved_is_not_silent_before_two_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.peer_key().unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        watch.set_teller(Arc::new(move |text| heard.lock().unwrap().push(text)));
        let mut record = placed("127.0.0.1", Some("dev1"), Placement::StationServer);
        record.port = 9;
        record.moved_at = Some(now_iso());
        watch.set_record(Some(&record), None).unwrap();
        watch.poll().await;
        assert!(!watch.live().reachable);
        assert!(watch.warnings().is_empty(), "{:?}", watch.warnings());
        assert!(told.lock().unwrap().is_empty());

        let long_ago = (chrono::Utc::now() - chrono::Duration::minutes(3)).to_rfc3339();
        record.moved_at = Some(long_ago);
        watch.set_record(Some(&record), None).unwrap();
        watch.poll().await;
        assert_eq!(watch.warnings().iter().map(|warning| warning.kind).collect::<Vec<_>>(), vec!["silent"]);
        assert_eq!(told.lock().unwrap().len(), 1);
    }

    /// Windows test 21.11: the station leaned on the computer but the firewall kept it out; only the station's panel
    /// said «Турбо нет». The computer says it too: where the station dialed, what it got, what to do here.
    #[test]
    fn says_when_the_station_does_not_reach_this_computer_and_what_to_do() {
        let text = unreached_words("http://192.0.2.70:7780", "error sending request: connection refused.", true);
        assert!(text.contains("192.0.2.70:7780") && text.contains("connection refused"), "{text}");
        assert!(text.contains("брандмауэре Windows"), "{text}");
        let mac = unreached_words("http://192.0.2.71:7780", "", false);
        assert!(!mac.contains("Windows") && mac.contains("VPN"), "{mac}");
    }

    /// Live, 10.11: the computer's station watch told «не подключена» while the station talked to its own gateway.
    /// No station is to come to this computer's /uni.ws while each approved one has its gateway on it.
    #[test]
    fn no_station_is_expected_here_while_each_runs_its_own_gateway() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let approve = |device: &str| {
            db.with(|c| {
                c.execute(
                    "INSERT INTO stations (device, name, status, first_seen, last_seen) VALUES (?1, 'Детская', 'approved', 'then', 'then')",
                    rusqlite::params![device],
                )
            })
            .unwrap();
        };
        approve("h:nursery");
        let all = gateways(dir.path(), settings.clone(), db.clone());
        assert!(!all.none_here(), "no record: the station comes here");
        all.watch("h:nursery").set_record(Some(&placed("192.0.2.23", Some("h:nursery"), Placement::Pc)), None).unwrap();
        assert!(!all.none_here(), "its record says «pc»");
        all.watch("h:nursery")
            .set_record(Some(&placed("192.0.2.23", Some("h:nursery"), Placement::StationServer)), None)
            .unwrap();
        assert!(all.none_here(), "its gateway is on it");
        assert_eq!(all.watch("h:nursery").name().as_deref(), Some("Детская"));
        // A second station approved here, its voice at this computer: it is missed again.
        approve("h:kitchen");
        assert!(!all.none_here());
    }

    #[tokio::test]
    async fn a_second_station_linked_keeps_its_own_pair_key_beside_the_firsts() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let all = gateways(dir.path(), settings, db);
        let keys = ["the-kitchens-own-pair-key-0123456789", "the-bedrooms-own-pair-key-0123456789"];
        let mut watches = Vec::new();
        for (name, key) in ["h:kitchen", "h:bedroom"].into_iter().zip(keys) {
            let port = station(key, Arc::new(AtomicUsize::new(1)), Arc::new(Mutex::new(Vec::new()))).await;
            let watch = all.watch(name);
            watch.link("127.0.0.1", port, key, None).await.unwrap();
            watches.push(watch);
        }
        for (watch, key) in watches.iter().zip(keys) {
            assert_eq!(watch.pair_key().as_deref(), Some(key));
            assert!(watch.client().unwrap().settings().await.is_ok(), "{} opens with its own key", watch.key());
            watch.poll().await;
            assert!(watch.live().reachable && watch.live().sync_error.is_none(), "{:?}", watch.live());
        }
        assert!(watches[0].secrets.get(PEER_SECRET).is_none(), "the computer's own key is not touched");

        // A station from before each kept its own: it opens with the computer's key, so do its copies.
        let before = "the-computers-one-key-from-before-0123";
        let port = station(before, Arc::new(AtomicUsize::new(1)), Arc::new(Mutex::new(Vec::new()))).await;
        watches[0].secrets.set(PEER_SECRET, Some(before)).unwrap();
        let hall = all.watch("h:hall");
        hall.set_record(Some(&on_station(port, Placement::Station, None)), None).unwrap();
        assert_eq!(hall.pair_key().as_deref(), Some(before));
        assert!(hall.client().unwrap().settings().await.is_ok());
        hall.poll().await;
        assert_eq!(watches[0].pair_key().as_deref(), Some(keys[0]), "its own before the computer's");

        // Its next move gives it a key of its own (kept once installed), never the computer's one: whoever is the
        // admin of one station (and may take its key) is not the admin of every station this computer moved (S2).
        assert_eq!(hall.own_key(), None, "none of its own yet");
        let own = crate::placement::peer::new_key();
        hall.keep_key(&own).unwrap();
        assert_eq!(hall.pair_key().as_deref(), Some(own.as_str()));
        assert_eq!(hall.secrets.get(PEER_SECRET).as_deref(), Some(before), "the computer's one key is not touched");
        let porch = all.watch("h:porch");
        let porchs = porch.peer_key().unwrap();
        assert!(porchs != own && porchs != before, "each station its own");
        assert_eq!(porch.own_key(), Some(porchs));

        // The pass asks by any key: one nobody linked makes no watch.
        assert!(all.find("h:nobody").is_none());
        assert!(!all.lock().contains_key("h:nobody"));
        assert_eq!(all.find("h:hall").map(|watch| watch.key().to_string()).as_deref(), Some("h:hall"));
    }

    /// The home's copy (docs/plans/home-and-devices.md, stage 3): a new revision at the centre is taken and applied
    /// here at once — the station's settings become the computer's, nothing goes the other way; the same revision is
    /// not taken twice.
    #[tokio::test]
    async fn takes_the_homes_copy_when_the_centre_names_a_new_revision_and_sends_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, settings) = computer(dir.path());
        let key = watch.peer_key().unwrap();
        let station = Pretend::fresh();
        station.own.lock().unwrap().insert("requests_keep_days".into(), serde_json::json!(7));
        station.own.lock().unwrap().insert("gateway_mode".into(), serde_json::json!({ "mode": "relay" }));
        let port = pretend(&key, station.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::StationServer, None)), None).unwrap();
        settings.set(&MODE, &ModeSetting { mode: PanelMode::Own }, None).unwrap();

        watch.poll().await;
        assert_eq!(settings.get(&KEEP_REQUESTS, None), Some(7), "{:?}", watch.live().sync_error);
        assert_eq!(settings.get(&MODE, None).map(|mode| mode.mode), Some(PanelMode::Relay), "the home's mode with it");
        assert!(watch.view().copied_at.is_some());
        watch.poll().await;
        assert_eq!(station.calls(), vec!["GET transfer"], "the same revision: taken once, nothing sent");
        assert!(station.received().is_empty());
        station.revision.store(2, Ordering::Relaxed);
        station.own.lock().unwrap().insert("requests_keep_days".into(), serde_json::json!(9));
        watch.poll().await;
        assert_eq!(settings.get(&KEEP_REQUESTS, None), Some(9), "a change at the centre reaches the copy");
    }

    #[tokio::test]
    async fn links_to_a_station_gateway_put_there_by_hand_only_with_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        let revision = Arc::new(AtomicUsize::new(1));
        let port = station("the-pairs-key-by-hand-0123456789", revision, Arc::new(Mutex::new(Vec::new()))).await;
        let refused = watch.link("127.0.0.1", port, "another-key-entirely-0123456789", None).await;
        assert_eq!(refused.unwrap_err(), "колонка не приняла ключ пары");
        assert!(watch.record().is_none(), "nothing kept");
        let view = watch.link("127.0.0.1", port, "the-pairs-key-by-hand-0123456789", None).await.unwrap();
        let record = view.record.unwrap();
        assert_eq!((record.placement, record.port, record.managed), (Placement::Station, port, false));
        assert!(view.live.reachable);
        assert!(view.copied_at.is_some(), "the home's copy at once: {:?}", view.live.sync_error);
    }

    /// Issue #11: the station was installed again with its data gone and has a new pair key. The watch sees it refuse
    /// this computer's (a warning, nothing else asked of it); «Связать заново» puts the station's new key in place of
    /// the old one, and the record stays as it was.
    #[tokio::test]
    async fn a_station_that_refuses_the_key_is_linked_again_in_its_own_record() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        let old = watch.peer_key().unwrap();
        let new = "the-key-after-a-reset-0123456789";
        let station = Pretend::fresh();
        let port = pretend(new, station.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::Station, Some("hk-1"))), None).unwrap();

        watch.poll().await;
        assert!(watch.live().key_refused);
        assert_eq!(watch.warnings().iter().map(|warning| warning.kind).collect::<Vec<_>>(), vec!["keyRefused"]);
        assert!(station.calls().is_empty(), "nothing asked of it with a key it refuses: {:?}", station.calls());

        let wrong = watch.relink("another-key-entirely-0123456789").await;
        assert_eq!(wrong.unwrap_err(), "колонка не приняла ключ пары");
        assert_eq!(watch.pair_key(), Some(old), "a key the station does not take is not kept");

        let view = watch.relink(new).await.unwrap();
        assert!(!view.live.key_refused && view.warnings.is_empty(), "{:?}", view.warnings);
        assert_eq!(watch.pair_key().as_deref(), Some(new));
        let record = view.record.unwrap();
        assert_eq!((record.managed, record.home_key_id.as_deref()), (true, Some("hk-1")), "the record as it was");
        assert!(view.copied_at.is_some(), "the home's copy goes on: {:?}", view.live.sync_error);
    }

    /// A station this computer moved there (its record by its device) linked again by its address — the first-run
    /// sheet, or the key typed by hand: the key goes into that record, not a second record «at:<address>» beside it.
    #[tokio::test]
    async fn a_link_by_address_to_a_station_it_has_goes_into_its_record() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let all = gateways(dir.path(), settings, db);
        let known = all.watch("h:kitchen");
        let new = "the-key-after-a-reset-0123456789";
        let port = pretend(new, Pretend::fresh()).await;
        known.set_record(Some(&on_station(port, Placement::Station, None)), None).unwrap();

        let view = all.link("127.0.0.1", port, new, None).await.unwrap();
        assert_eq!(view.key, "h:kitchen");
        assert_eq!(known.pair_key().as_deref(), Some(new));
        assert!(all.find("at:127.0.0.1").is_none(), "no second record");
        assert!(view.record.unwrap().managed, "the record as it was");
    }

    /// A pretend station gateway with a home server: its placement and the computer's address as /health tells
    /// them, and what /api/v1/home-server/link was sent.
    #[derive(Default)]
    struct Helped {
        placement: Mutex<String>,
        url: Mutex<Option<String>>,
        links: Mutex<Vec<Value>>,
        /// A station of this build: its helpers in /health, and its entry of this computer switched on or not.
        helpers: Mutex<Option<bool>>,
        /// The id its door's computer named at its last look (`homeServer.helperId`).
        helper_id: Mutex<Option<String>>,
    }

    async fn helped_station(key: &str, state: Arc<Helped>) -> u16 {
        let db = Arc::new(Db::memory());
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let key_out = key.to_string();
        let (seen, linked) = (state.clone(), state);
        let router = Router::new()
            .route(
                "/health",
                get(move || {
                    let placement = seen.placement.lock().unwrap().clone();
                    let url = seen.url.lock().unwrap().clone();
                    let helpers = *seen.helpers.lock().unwrap();
                    let helper_id = seen.helper_id.lock().unwrap().clone();
                    async move {
                        let mut health = serde_json::json!({"message": {
                            "build": {"version": "0.0.1", "peerApi": PEER_API},
                            "placement": {"role": "station", "placement": placement, "settingsRevision": 1,
                                          "homeServer": url.map(|url| serde_json::json!({"url": url}))}
                        }});
                        if let Some(id) = helper_id {
                            health["message"]["placement"]["homeServer"]["helperId"] = serde_json::json!(id);
                        }
                        if let Some(enabled) = helpers {
                            let placement = &mut health["message"]["placement"];
                            placement["helpers"] = serde_json::json!({"away": "any", "list": []});
                            placement["homeServer"]["enabled"] = serde_json::json!(enabled);
                        }
                        axum::Json(health)
                    }
                }),
            )
            .route(
                "/api/v1/transfer",
                get(move || {
                    let bundle = transfer::export(&db, &secrets, "station").unwrap();
                    let sealed = transfer::seal(&bundle, &key_out);
                    async move { axum::Json(serde_json::json!({ "message": sealed })) }
                }),
            )
            .route(
                "/api/v1/home-server/link",
                post(move |axum::Json(body): axum::Json<Value>| {
                    if let Some(url) = body.get("url").and_then(Value::as_str) {
                        *linked.url.lock().unwrap() = Some(url.to_string());
                    }
                    if let Some(on) = body.get("enabled").and_then(Value::as_bool) {
                        *linked.placement.lock().unwrap() = if on { "stationServer" } else { "station" }.into();
                    }
                    linked.links.lock().unwrap().push(body);
                    async { axum::Json(serde_json::json!({"message": {}})) }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        port
    }

    fn on_station(port: u16, placement: Placement, home_key_id: Option<&str>) -> StationPlacement {
        StationPlacement {
            placement,
            address: "127.0.0.1".into(),
            port,
            device: None,
            settings_home: SettingsHome::Station,
            auto_update: false,
            managed: true,
            home_key_id: home_key_id.map(str::to_string),
            moved_at: None,
        }
    }

    #[test]
    fn the_computers_address_in_the_stations_own_network_is_picked_nobody_types_it() {
        let addresses = vec!["10.8.0.2".to_string(), "192.0.2.20:3000".to_string()];
        assert_eq!(pick_home(&addresses, "192.0.2.23").as_deref(), Some("192.0.2.20:3000"));
        assert_eq!(pick_home(&addresses, "172.16.0.5").as_deref(), Some("10.8.0.2"), "none in its network: the first");
        assert_eq!(pick_home(&[], "192.0.2.23"), None);
    }

    #[tokio::test]
    async fn the_switch_brings_the_address_and_a_key_once_then_only_turns_on_and_off() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.set_home_addresses(Arc::new(|| vec!["127.0.0.5:3000".to_string()]));
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        *state.placement.lock().unwrap() = "station".into();
        let port = helped_station(&key, state.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::Station, None)), None).unwrap();
        watch.poll().await;
        assert!(watch.needs_home_key(), "the station does not know this computer yet");

        watch.set_helper(true, Some(("vgw_home_secret".into(), "key-1".into())), None).await.unwrap();
        let sent = state.links.lock().unwrap()[0].clone();
        assert_eq!(
            sent,
            serde_json::json!({"enabled": true, "url": "http://127.0.0.5:3000", "key": "vgw_home_secret"})
        );
        let record = watch.record().unwrap();
        assert_eq!((record.placement, record.home_key_id.as_deref()), (Placement::StationServer, Some("key-1")));
        assert!(!watch.needs_home_key());

        watch.set_helper(false, None, None).await.unwrap();
        assert_eq!(state.links.lock().unwrap()[1], serde_json::json!({"enabled": false}), "no address, no key again");
        assert_eq!(watch.record().unwrap().placement, Placement::Station);
    }

    #[tokio::test]
    async fn the_computers_new_address_goes_to_the_station_and_its_own_switch_shows_here() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.set_home_addresses(Arc::new(|| vec!["127.0.0.35".to_string()]));
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        // The station's panel turned the switch on; it still dials the computer's old address.
        *state.placement.lock().unwrap() = "stationServer".into();
        *state.url.lock().unwrap() = Some("http://127.0.0.20".into());
        let port = helped_station(&key, state.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::Station, Some("key-1"))), None).unwrap();
        watch.poll().await;
        assert_eq!(watch.record().unwrap().placement, Placement::StationServer);
        assert_eq!(state.links.lock().unwrap().clone(), vec![serde_json::json!({"url": "http://127.0.0.35"})]);
        watch.poll().await;
        assert_eq!(state.links.lock().unwrap().len(), 1, "told once: the station dials the new one now");
    }

    /// A station of this build leans on other helpers too: its «the computer helps» is its entry of this computer,
    /// not its placement — the switch here follows `homeServer.enabled`.
    #[tokio::test]
    async fn a_new_stations_switch_follows_its_home_computer_not_its_other_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        *state.placement.lock().unwrap() = "stationServer".into();
        *state.url.lock().unwrap() = Some("http://127.0.0.20".into());
        *state.helpers.lock().unwrap() = Some(false);
        let port = helped_station(&key, state.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::StationServer, None)), None).unwrap();
        watch.poll().await;
        assert_eq!(watch.record().unwrap().placement, Placement::Station, "its computer's help is off");
        *state.helpers.lock().unwrap() = Some(true);
        watch.poll().await;
        assert_eq!(watch.record().unwrap().placement, Placement::StationServer);
    }

    #[tokio::test]
    async fn a_station_whose_key_is_another_keeps_its_address_of_another_computer() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.set_home_addresses(Arc::new(|| vec!["127.0.0.35".to_string()]));
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        *state.placement.lock().unwrap() = "stationServer".into();
        *state.url.lock().unwrap() = Some("http://127.0.0.20".into());
        let port = helped_station(&key, state.clone()).await;
        // Linked by hand: this computer never gave the station a key.
        watch.set_record(Some(&on_station(port, Placement::StationServer, None)), None).unwrap();
        watch.poll().await;
        assert!(state.links.lock().unwrap().is_empty());
    }

    /// Linked by hand or by the code — no key from here — yet the station names this very computer as its door's
    /// helper: its new address goes there (test 21.11: the Mac changed networks, the station kept the old one).
    #[tokio::test]
    async fn a_station_that_names_this_computer_gets_its_new_address_without_a_key_from_here() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        watch.set_home_addresses(Arc::new(|| vec!["127.0.0.35".to_string()]));
        let me = crate::settings::definitions::GatewaySelf { id: "this-computer".into(), name: None };
        watch.settings.set(&crate::settings::definitions::GATEWAY_SELF, &me, None).unwrap();
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        *state.placement.lock().unwrap() = "stationServer".into();
        *state.url.lock().unwrap() = Some("http://127.0.0.20".into());
        *state.helper_id.lock().unwrap() = Some("another-computer".into());
        let port = helped_station(&key, state.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::StationServer, None)), None).unwrap();
        watch.poll().await;
        assert!(state.links.lock().unwrap().is_empty(), "another computer's address stays");
        *state.helper_id.lock().unwrap() = Some("this-computer".into());
        watch.poll().await;
        assert_eq!(
            state.links.lock().unwrap().clone(),
            vec![serde_json::json!({"url": "http://127.0.0.35", "helper": {"id": "this-computer"}})],
            "the computer names itself: the station writes its own entry"
        );
    }

    /// A station that says who its computers are (0.18.2): this computer finds its own entry by its id; not among
    /// them — it is not a Turbo there (another computer took the old door), and it writes nobody's address; a station
    /// that does not say it — the old door is read, as before.
    #[tokio::test]
    async fn this_computer_finds_its_own_entry_among_the_stations_turbos() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        let me = crate::settings::definitions::GatewaySelf { id: "gw-mac".into(), name: None };
        watch.settings.set(&crate::settings::definitions::GATEWAY_SELF, &me, None).unwrap();
        let health =
            |list: Value| serde_json::json!({ "placement": { "helpers": { "list": list, "perComputer": true } } });
        let two = health(serde_json::json!([
            { "id": "home-computer", "helperId": "gw-win", "urlTag": "a", "enabled": true },
            { "id": "turbo-gw-mac", "helperId": "gw-mac", "urlTag": "b", "enabled": true },
        ]));
        let own = watch.own_entry(&two).unwrap().unwrap();
        assert_eq!(own["id"], "turbo-gw-mac");
        let without_me = health(serde_json::json!([{ "id": "home-computer", "helperId": "gw-win" }]));
        assert_eq!(watch.own_entry(&without_me), Some(None), "not a Turbo of that station");
        let unknown_door = health(serde_json::json!([{ "id": "home-computer", "kind": "home" }]));
        assert_eq!(watch.own_entry(&unknown_door), None, "a door not named yet may be this computer's: read as before");
        let older = serde_json::json!({ "placement": { "helpers": { "list": [{ "id": "home-computer" }] } } });
        assert_eq!(watch.own_entry(&older), None, "an older station: the door is read");
    }

    #[tokio::test]
    async fn a_station_found_anew_on_the_network_is_ours_only_when_it_opens_with_the_pairs_key() {
        let dir = tempfile::tempdir().unwrap();
        let (watch, _) = computer(dir.path());
        let key = watch.peer_key().unwrap();
        let state = Arc::new(Helped::default());
        *state.placement.lock().unwrap() = "station".into();
        let port = helped_station(&key, state).await;
        let mut record = on_station(port, Placement::Station, None);
        record.address = "192.0.2.113".into();
        watch.set_record(Some(&record), None).unwrap();
        assert_eq!(watch.find_among(vec!["127.0.0.1".into()]).await.as_deref(), Some("127.0.0.1"));
        assert_eq!(watch.record().unwrap().address, "127.0.0.1");

        let dir = tempfile::tempdir().unwrap();
        let (stranger, _) = computer(dir.path());
        stranger.peer_key().unwrap();
        record.address = "192.0.2.113".into();
        stranger.set_record(Some(&record), None).unwrap();
        assert_eq!(stranger.find_among(vec!["127.0.0.1".into()]).await, None, "another pair's station");
        assert_eq!(stranger.record().unwrap().address, "192.0.2.113");
    }

    // ─── «Обновить колонку» (owner 20.11): the station saw 0.16.3, the computer was 0.16.2 ────────────────────────────

    use crate::updates::testing::{program_answering, release_archive, Signer, Site};

    /// The app's updater, as the desktop app sets it: the app's version, and what it was asked to install (it would
    /// download the app and restart as it).
    struct AppUpdater {
        version: String,
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl crate::updates::Installer for AppUpdater {
        fn install(
            &self,
            version: String,
            _progress: std::sync::Arc<crate::updates::InstallProgress>,
        ) -> futures::future::BoxFuture<'static, Result<(), String>> {
            self.asked.lock().unwrap().push(version);
            Box::pin(async { Ok(()) })
        }

        fn version(&self) -> Option<String> {
            Some(self.version.clone())
        }
    }

    /// This computer in an updates test: the desktop app at `app` (its updater counts what it is asked; None — a
    /// gateway without the app, `DUOWAVE_MANAGED` says who updates it), its own
    /// updates reading `site`'s feed, the station's build of its own version inside it — signed as a release's, by
    /// `signer` — and a station at `station` that checks what it is sent with the same key.
    struct Releasing {
        watch: Arc<StationGateway>,
        settings: Arc<SettingsService>,
        db: Arc<Db>,
        secrets: Arc<SecretsService>,
        config: Arc<Config>,
        updates: Arc<UpdatesService>,
        asked: Arc<Mutex<Vec<String>>>,
        station: Arc<Pretend>,
    }

    const THIS: &str = env!("CARGO_PKG_VERSION");

    async fn releasing(
        dir: &std::path::Path,
        site: &Site,
        signer: &Signer,
        app: Option<&str>,
        station_at: &str,
        env: &[(&str, &str)],
    ) -> Releasing {
        let build = dir.join("duowave-station-aarch64.tar.gz");
        let archive = release_archive(THIS, payload::STATION_PLATFORM, &program_answering(THIS));
        std::fs::write(&build, &archive).unwrap();
        std::fs::write(dir.join("duowave-station-aarch64.tar.gz.sig"), signer.sign(&archive)).unwrap();
        let mut pairs: Vec<(String, String)> = vec![
            ("STATE_DIR".into(), dir.to_string_lossy().into_owned()),
            ("UPDATE_FEED_URL".into(), site.feed_url()),
            ("UPDATE_PUBKEY".into(), signer.public()),
            ("STATION_PAYLOAD_FILE".into(), build.to_string_lossy().into_owned()),
        ];
        pairs.extend(env.iter().map(|(name, value)| (name.to_string(), value.to_string())));
        let config = Arc::new(Config::for_tests(&Env::from_pairs(pairs)));
        let db = Arc::new(Db::memory());
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let updates = Arc::new(UpdatesService::new(&config, EventBus::new()));
        if let Some(app) = app {
            updates.set_installer(Arc::new(AppUpdater { version: app.into(), asked: asked.clone() }));
        }
        let watch =
            StationGateway::new(config.clone(), db.clone(), settings.clone(), secrets.clone(), EventBus::new(), "dev1");
        watch.set_updates(updates.clone());
        let station = Pretend::fresh();
        *station.version.lock().unwrap() = station_at.into();
        *station.update_key.lock().unwrap() = Some(signer.public());
        let port = pretend(&watch.peer_key().unwrap(), station.clone()).await;
        watch.set_record(Some(&on_station(port, Placement::StationServer, None)), None).unwrap();
        Releasing { watch, settings, db, secrets, config, updates, asked, station }
    }

    impl Releasing {
        /// The same computer after its app restarted as `app`: the same database and keys, a new process.
        fn restarted_as(&self, app: &str) -> Releasing {
            let asked = Arc::new(Mutex::new(Vec::new()));
            let updates = Arc::new(UpdatesService::new(&self.config, EventBus::new()));
            updates.set_installer(Arc::new(AppUpdater { version: app.into(), asked: asked.clone() }));
            let watch = StationGateway::new(
                self.config.clone(),
                self.db.clone(),
                self.settings.clone(),
                self.secrets.clone(),
                EventBus::new(),
                "dev1",
            );
            watch.set_updates(updates.clone());
            Releasing {
                watch,
                settings: self.settings.clone(),
                db: self.db.clone(),
                secrets: self.secrets.clone(),
                config: self.config.clone(),
                updates,
                asked,
                station: self.station.clone(),
            }
        }

        /// What the app's updater was asked, once the install it was given has run.
        async fn asked(&self) -> Vec<String> {
            for _ in 0..100 {
                if !self.asked.lock().unwrap().is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            self.asked.lock().unwrap().clone()
        }

        /// The update sent in the background, ended.
        async fn sent(&self) {
            for _ in 0..500 {
                if !self.watch.live().updating {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the update to the station did not end");
        }
    }

    fn version(started: Result<UpdateStarted, ApiError>) -> (String, String) {
        let started = started.unwrap_or_else(|error| panic!("refused: {}", error.message));
        (started.way.to_string(), started.version)
    }

    fn refusal(started: Result<UpdateStarted, ApiError>) -> String {
        match started {
            Ok(started) => panic!("not refused: {started:?}"),
            Err(error) => error.message,
        }
    }

    /// The way over SSH, pretended: what the look finds there and how the update ends.
    struct OverSsh {
        station: Arc<Pretend>,
        looks: Mutex<Result<bool, String>>,
        playing: AtomicBool,
        ends: Mutex<Result<(), String>>,
        updates: Mutex<Vec<String>>,
    }

    impl OverSsh {
        /// The way over SSH of a computer whose station `releasing` made, wired as the gateway wires it.
        fn of(computer: &Releasing) -> Arc<OverSsh> {
            let ssh = Arc::new(OverSsh {
                station: computer.station.clone(),
                looks: Mutex::new(Ok(true)),
                playing: AtomicBool::new(false),
                ends: Mutex::new(Ok(())),
                updates: Mutex::new(Vec::new()),
            });
            let way: Arc<dyn StoppedUpdates> = ssh.clone();
            computer.watch.set_stopped(Arc::downgrade(&way));
            ssh
        }

        fn updates(&self) -> Vec<String> {
            self.updates.lock().unwrap().clone()
        }
    }

    impl StoppedUpdates for OverSsh {
        fn helps<'a>(
            &'a self,
            _address: &'a str,
            _payload: &'a payload::Payload,
            named: bool,
        ) -> futures::future::BoxFuture<'a, Result<Option<super::super::stopped::Look>, String>> {
            let looks = self.looks.lock().unwrap().clone();
            Box::pin(async move { looks.map(|helps| (helps || named).then(Default::default)) })
        }

        fn playing<'a>(&'a self, _address: &'a str) -> futures::future::BoxFuture<'a, Result<bool, String>> {
            Box::pin(async { Ok(self.playing.load(Ordering::SeqCst)) })
        }

        fn update<'a>(
            &'a self,
            _address: &'a str,
            payload: &'a payload::Payload,
        ) -> futures::future::BoxFuture<'a, Result<(), String>> {
            self.updates.lock().unwrap().push(payload.version.clone());
            let ends = self.ends.lock().unwrap().clone();
            if ends.is_ok() {
                *self.station.version.lock().unwrap() = payload.version.clone();
            }
            Box::pin(async move { ends })
        }
    }

    /// A station of 0.0.1 that has no memory for its update, its computer, and the way over SSH.
    async fn short_of_memory(dir: &std::path::Path, reason: &'static str) -> (Releasing, Arc<OverSsh>) {
        let (site, signer) = (Site::start().await, Signer::new());
        let computer = releasing(dir, &site, &signer, Some(THIS), "0.0.1", &[]).await;
        *computer.station.refuses.lock().unwrap() = Some(reason);
        let ssh = OverSsh::of(&computer);
        (computer, ssh)
    }

    fn hub_updates(db: &Db) -> Vec<Value> {
        let filter =
            crate::course::Filter { kinds: vec![crate::course::kinds::HUB_UPDATE.into()], ..Default::default() };
        crate::course::read(db, &filter).unwrap().into_iter().filter_map(|stored| stored.event.data).collect()
    }

    /// Issue #20: the speaker answers 409 to its update. Asked for by a person, it goes over SSH at once.
    #[tokio::test]
    async fn a_station_short_of_memory_is_updated_with_its_gateway_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let (computer, ssh) = short_of_memory(dir.path(), "").await;
        computer.watch.poll().await;
        version(computer.watch.start_update(None, None).await);
        computer.sent().await;
        let live = computer.watch.live();
        assert_eq!((live.update_error, live.update_note), (None, None));
        assert_eq!(ssh.updates(), vec![THIS]);
        assert!(computer.station.updates().is_empty(), "it took none itself");
        let logged = hub_updates(&computer.db);
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert_eq!((logged[0]["way"].as_str(), logged[0]["outcome"].as_str()), (Some("stopped"), Some("done")));
        assert_eq!((logged[0]["from"].as_str(), logged[0]["to"].as_str()), (Some("0.0.1"), Some(THIS)));
    }

    #[tokio::test]
    async fn a_refusal_for_another_reason_stands_as_the_station_said_it() {
        let dir = tempfile::tempdir().unwrap();
        let (computer, ssh) = short_of_memory(dir.path(), "").await;
        computer.watch.poll().await;
        *ssh.looks.lock().unwrap() = Ok(false);
        let error = computer.watch.update_station(None, false).await.unwrap_err();
        assert_eq!(
            error,
            crate::tr!(placement::speaker_status_message, status = 409, message = "short of memory".to_string())
        );
        // SSH is closed: both are said, the station's words and what stands in the way of the other way.
        *ssh.looks.lock().unwrap() = Err("no SSH there".into());
        let closed = computer.watch.update_station(None, false).await.unwrap_err();
        assert!(closed.starts_with(&error) && closed.contains("no SSH there"), "{closed}");
        // The way over SSH ended with the version before: said, and written down.
        *ssh.looks.lock().unwrap() = Ok(true);
        *ssh.ends.lock().unwrap() = Err("the version before is back".into());
        assert_eq!(computer.watch.update_station(None, false).await.unwrap_err(), "the version before is back");
        assert_eq!(hub_updates(&computer.db).last().unwrap()["why"], "the version before is back");
    }

    /// A station of 0.41 answers before it puts the version in: what went wrong after that comes in its /health, and for
    /// memory the way over SSH is taken as after a refusal.
    #[tokio::test]
    async fn an_update_the_station_could_not_put_in_after_its_answer_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let (computer, ssh) = short_of_memory(dir.path(), "").await;
        *computer.station.refuses.lock().unwrap() = None;
        *computer.station.not_taken.lock().unwrap() = Some("program");
        computer.watch.poll().await;
        assert_eq!(computer.watch.update_station(None, false).await.unwrap_err(), "not put in");
        assert!(ssh.updates().is_empty());
        *computer.station.not_taken.lock().unwrap() = Some("memory");
        assert_eq!(computer.watch.update_station(None, false).await.unwrap(), Sent::Done(THIS.into()));
        assert_eq!(ssh.updates(), vec![THIS]);
    }

    /// «Обновлять колонку автоматически»: nobody pressed anything, so the speaker is not made silent under music.
    #[tokio::test]
    async fn an_automatic_update_of_a_station_short_of_memory_waits_for_a_quiet_minute() {
        let dir = tempfile::tempdir().unwrap();
        let (computer, ssh) = short_of_memory(dir.path(), "memory").await;
        computer.watch.set_auto_update(true, None).unwrap();
        ssh.playing.store(true, Ordering::SeqCst);
        computer.watch.poll().await;
        let waits = Some(crate::tr!(placement::update_waits_for_quiet));
        assert_eq!((computer.watch.live().update_note, computer.watch.live().updating), (waits.clone(), false));
        let due = || computer.watch.waiting().as_mut().unwrap().next = Instant::now();
        computer.watch.poll().await;
        due();
        computer.watch.poll().await;
        assert!(ssh.updates().is_empty(), "it plays");
        assert_eq!(computer.watch.live().update_note, waits);

        // Quiet once is not a quiet minute, and what plays again begins the count anew.
        ssh.playing.store(false, Ordering::SeqCst);
        due();
        computer.watch.poll().await;
        ssh.playing.store(true, Ordering::SeqCst);
        computer.watch.poll().await;
        ssh.playing.store(false, Ordering::SeqCst);
        due();
        for _ in 1..QUIET_LOOKS {
            computer.watch.poll().await;
        }
        assert!(ssh.updates().is_empty(), "two quiet looks");
        computer.watch.poll().await;
        assert_eq!(ssh.updates(), vec![THIS]);
        computer.watch.poll().await;
        assert_eq!((computer.watch.live().update_note, ssh.updates().len()), (None, 1));
    }

    /// A station of 0.41 says itself whether somebody uses it, and switching the updates off ends the wait.
    #[tokio::test]
    async fn a_new_stations_own_word_on_quiet_is_enough() {
        let dir = tempfile::tempdir().unwrap();
        let (computer, ssh) = short_of_memory(dir.path(), "memory").await;
        computer.watch.set_auto_update(true, None).unwrap();
        *computer.station.quiet.lock().unwrap() = Some(false);
        computer.watch.poll().await;
        computer.watch.poll().await;
        computer.watch.set_auto_update(false, None).unwrap();
        computer.watch.poll().await;
        assert_eq!((computer.watch.live().update_note, computer.watch.waiting().is_none()), (None, true));
        assert!(ssh.updates().is_empty());
    }

    #[test]
    fn a_station_that_never_rests_is_updated_at_night() {
        use chrono::TimeZone as _;
        let at = |hour| chrono::Local.with_ymd_and_hms(2026, 12, 23, hour, 30, 0).unwrap();
        let day = Instant::now().checked_sub(NEVER_QUIET);
        let waiting = |since| Waiting { version: THIS.into(), since, next: since, quiet: 0 };
        assert!(!waiting(Instant::now()).never_quiet(at(4)), "not in its first night");
        // A machine up for less than a day has no such moment to count from.
        if let Some(day) = day {
            assert!(waiting(day).never_quiet(at(4)));
            assert!(!waiting(day).never_quiet(at(12)));
        }
    }

    /// The owner's case of 20.11: the station said «Доступна 0.16.3», the computer ran 0.16.2 and gives the station
    /// only its own build — «Обновить» answered «У колонки последняя версия». Now the computer updates itself first,
    /// and once it runs the new version the station gets it — once — with nothing more to press.
    #[tokio::test]
    async fn a_release_newer_than_the_computer_goes_to_the_computer_first_and_the_station_follows() {
        if payload::built_in().is_some() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (site, signer) = (Site::start().await, Signer::new());
        site.release(THIS, None, &[]);
        // The computer and the station both at 0.1.0; the release is this build's version.
        let before = releasing(dir.path(), &site, &signer, Some("0.1.0"), "0.1.0", &[]).await;
        before.watch.poll().await;

        let (way, to) = version(before.watch.start_update(Some(THIS), None).await);
        assert_eq!((way.as_str(), to.as_str()), ("computerFirst", THIS));
        assert_eq!(before.asked().await, vec![THIS.to_string()], "the app's updater installs the new version");
        assert!(before.station.updates().is_empty(), "nothing goes to the station before the computer runs it");
        assert_eq!(before.watch.view().after_computer.as_deref(), Some(THIS), "the panel says the station follows");

        // The app restarted as the new version: a new process on the same database.
        let after = before.restarted_as(THIS);
        after.watch.poll().await;
        after.sent().await;
        assert_eq!(after.station.updates(), vec![THIS.to_string()], "the station gets it once the computer runs it");
        assert_eq!(after.watch.view().after_computer, None);
        assert_eq!(after.watch.live().update_error, None);
        after.watch.poll().await;
        assert_eq!(after.station.updates().len(), 1, "once");
        assert_eq!(after.watch.view().version.as_deref(), Some(THIS));
        assert!(after.asked.lock().unwrap().is_empty(), "the computer is not updated again");
    }

    /// The computer newer than the station: «Обновить» sends its own build now, as before 20.11.
    #[tokio::test]
    async fn a_computer_newer_than_its_station_sends_its_own_build_now() {
        if payload::built_in().is_some() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (site, signer) = (Site::start().await, Signer::new());
        site.release(THIS, None, &[]);
        let computer = releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[]).await;
        computer.watch.poll().await;
        assert_eq!(computer.watch.view().plan, Some(StationUpdate::Send { version: THIS.into() }));

        let (way, to) = version(computer.watch.start_update(None, None).await);
        assert_eq!((way.as_str(), to.as_str()), ("send", THIS));
        computer.sent().await;
        assert_eq!(computer.station.updates(), vec![THIS.to_string()]);
        assert_eq!(computer.watch.live().update_error, None);
        assert!(computer.asked.lock().unwrap().is_empty(), "the computer itself is not touched");
    }

    /// «У колонки последняя версия» only when it is so; otherwise the button says what is in the way and what to do.
    #[tokio::test]
    async fn the_answer_says_why_not_and_latest_only_when_it_is_so() {
        if payload::built_in().is_some() {
            return;
        }
        let (site, signer) = (Site::start().await, Signer::new());

        // Everything at the same version: that is the latest.
        let dir = tempfile::tempdir().unwrap();
        site.release(THIS, None, &[]);
        let same = releasing(dir.path(), &site, &signer, Some(THIS), THIS, &[]).await;
        same.watch.poll().await;
        assert_eq!(refusal(same.watch.start_update(None, None).await), "У колонки последняя версия.");

        // A newer release, and a computer that does not install its own updates (a Docker image).
        let dir = tempfile::tempdir().unwrap();
        site.release("99.0.0", None, &[]);
        let docker = releasing(dir.path(), &site, &signer, None, THIS, &[("DUOWAVE_MANAGED", "docker")]).await;
        docker.watch.poll().await;
        let why = refusal(docker.watch.start_update(Some("99.0.0"), None).await);
        assert!(why.contains("99.0.0") && why.contains("docker compose pull"), "{why}");
        assert!(!why.contains("последняя"), "{why}");

        // The station newer than the computer: the computer is the one to update.
        let dir = tempfile::tempdir().unwrap();
        site.release(THIS, None, &[]);
        let ahead = releasing(dir.path(), &site, &signer, Some(THIS), "99.0.0", &[]).await;
        ahead.watch.poll().await;
        let why = refusal(ahead.watch.start_update(None, None).await);
        assert!(why.contains("99.0.0") && why.contains(THIS) && why.contains("новее"), "{why}");
        assert!(ahead.station.updates().is_empty());

        // The station's panel saw a newer version, and this computer's feed does not answer.
        let dir = tempfile::tempdir().unwrap();
        let nowhere = [("UPDATE_FEED_URL", "http://127.0.0.1:9/latest.json")];
        let unreachable = releasing(dir.path(), &site, &signer, Some(THIS), THIS, &nowhere).await;
        unreachable.watch.poll().await;
        let why = refusal(unreachable.watch.start_update(Some("99.0.0"), None).await);
        assert!(why.contains("99.0.0") && why.contains("не ответила"), "{why}");
    }

    /// An urgent fix (scripts/release/critical.txt) reaches the station without anybody pressing «Обновить», even with
    /// «Обновлять колонку автоматически» off (owner 20.11); an ordinary release waits for the button, as before.
    #[tokio::test]
    async fn an_urgent_fix_reaches_the_station_by_itself_an_ordinary_one_waits_for_the_button() {
        if payload::built_in().is_some() {
            return;
        }
        let (site, signer) = (Site::start().await, Signer::new());

        let dir = tempfile::tempdir().unwrap();
        site.release(THIS, None, &[]);
        let ordinary = releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[]).await;
        ordinary.updates.check().await.unwrap();
        ordinary.watch.poll().await;
        ordinary.watch.poll().await;
        assert!(ordinary.station.updates().is_empty(), "an ordinary release waits for «Обновить»");

        let dir = tempfile::tempdir().unwrap();
        site.release(THIS, Some(THIS), &[]);
        let urgent = releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[]).await;
        urgent.updates.check().await.unwrap();
        urgent.watch.poll().await;
        urgent.sent().await;
        assert_eq!(urgent.station.updates(), vec![THIS.to_string()], "the urgent fix is sent by itself");
        urgent.watch.poll().await;
        assert_eq!(urgent.station.updates().len(), 1, "once");

        // UPDATE_AUTO_CRITICAL=false: the household turned urgent installs off — for the station too.
        let dir = tempfile::tempdir().unwrap();
        let off =
            releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[("UPDATE_AUTO_CRITICAL", "false")]).await;
        off.updates.check().await.unwrap();
        off.watch.poll().await;
        assert!(off.station.updates().is_empty());

        // «Обновлять колонку автоматически» on: any newer build of the computer's goes, as before.
        let dir = tempfile::tempdir().unwrap();
        site.release(THIS, None, &[]);
        let auto = releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[]).await;
        auto.watch.set_auto_update(true, None).unwrap();
        auto.watch.poll().await;
        auto.sent().await;
        assert_eq!(auto.station.updates(), vec![THIS.to_string()]);
    }

    /// «Обновить компьютер и колонку» waits for the computer a day at most, and a station that got the version some
    /// other way is not sent it again.
    #[tokio::test]
    async fn the_station_follows_the_computer_within_a_day_and_only_when_it_still_needs_it() {
        if payload::built_in().is_some() {
            return;
        }
        let (site, signer) = (Site::start().await, Signer::new());
        site.release(THIS, None, &[]);
        let asked_at = |settings: &SettingsService, at: &str| {
            let mut all = BTreeMap::new();
            all.insert("dev1".to_string(), StationUpdateAfter { version: THIS.into(), at: at.into() });
            settings.set(&STATION_UPDATES_AFTER, &all, None).unwrap();
        };

        let dir = tempfile::tempdir().unwrap();
        let late = releasing(dir.path(), &site, &signer, Some(THIS), "0.1.0", &[]).await;
        asked_at(&late.settings, "2026-11-01T10:00:00Z");
        late.watch.poll().await;
        assert!(late.station.updates().is_empty(), "asked weeks ago: not acted on now");
        assert_eq!(late.watch.view().after_computer, None, "and forgotten");

        let dir = tempfile::tempdir().unwrap();
        let there = releasing(dir.path(), &site, &signer, Some(THIS), THIS, &[]).await;
        asked_at(&there.settings, &now_iso());
        there.watch.poll().await;
        assert!(there.station.updates().is_empty(), "the station has it already");
        assert_eq!(there.watch.view().after_computer, None);
    }

    /// What «Обновить колонку» does, by what the computer and the station run and what the computer knows of releases.
    #[test]
    fn the_way_to_update_the_station_follows_what_the_computer_can_give() {
        let own = |offer: Option<&str>, installs: Result<(), String>| OwnRelease {
            current: "0.16.2".into(),
            offer: offer.map(str::to_string),
            critical_below: None,
            installs_itself: installs,
            feed: true,
            checked_at: Some(now_iso()),
            error: None,
            installing: false,
            auto_critical: true,
        };
        let tray = || Err("Обновите приложение из меню в трее.".to_string());
        // 20.11: both at 0.16.2, 0.16.3 out, the app installs its own updates.
        assert_eq!(
            plan_update("0.16.2", "0.16.2", Ok(()), Some(&own(Some("0.16.3"), Ok(())))),
            Some(StationUpdate::ComputerFirst { version: "0.16.3".into() })
        );
        // The computer ahead and nothing newer out: its own build, now.
        assert_eq!(
            plan_update("0.16.2", "0.16.3", Ok(()), Some(&own(None, Ok(())))),
            Some(StationUpdate::Send { version: "0.16.3".into() })
        );
        // The computer ahead, a newer release out that it cannot install itself: what it has is better than nothing.
        assert_eq!(
            plan_update("0.16.2", "0.16.3", Ok(()), Some(&own(Some("0.16.4"), tray()))),
            Some(StationUpdate::Send { version: "0.16.3".into() })
        );
        // Both at 0.16.2, and the computer cannot install its own update: what to do, in words.
        match plan_update("0.16.2", "0.16.2", Ok(()), Some(&own(Some("0.16.3"), tray()))) {
            Some(StationUpdate::Blocked { version, why }) => {
                assert_eq!(version, "0.16.3");
                assert!(why.contains("0.16.3") && why.contains("трее"), "{why}");
            }
            other => panic!("{other:?}"),
        }
        // A computer without the station's build in it (built from source, no feed): why.
        assert_eq!(
            plan_update("0.16.2", "0.16.3", Err("нет сборки для колонки".into()), None),
            Some(StationUpdate::Blocked {
                version: "0.16.3".into(), why: "нет сборки для колонки".into()
            })
        );
        // The station ahead of the computer.
        assert_eq!(
            plan_update("0.16.4", "0.16.3", Ok(()), Some(&own(None, Ok(())))),
            Some(StationUpdate::StationAhead { station: "0.16.4".into(), computer: "0.16.3".into() })
        );
        // Everything at one version: nothing to do — «последняя версия» is true.
        assert_eq!(plan_update("0.16.3", "0.16.3", Ok(()), Some(&own(None, Ok(())))), None);
        assert_eq!(plan_update("0.16.3", "0.16.3", Ok(()), None), None);
    }

    /// An ear's record stays the ear's when this computer has the centre's record already (followed_elsewhere).
    #[test]
    fn an_ear_beside_a_followed_centre_is_not_moved() {
        let record = |address: &str, port: u16| {
            let mut record: StationPlacement = serde_json::from_value(serde_json::json!({
                "address": address, "port": port, "placement": "station", "managed": false
            }))
            .unwrap();
            record.port = port;
            record
        };
        let mut all = BTreeMap::new();
        all.insert("at:10.77.0.2".to_string(), record("10.77.0.2", 8790));
        all.insert("at:10.77.0.3".to_string(), record("10.77.0.3", 8790));
        assert!(followed_elsewhere(&all, "at:10.77.0.3", "10.77.0.2", 8790), "the centre is followed already");
        assert!(!followed_elsewhere(&all, "at:10.77.0.2", "10.77.0.2", 8790), "itself does not count");
        assert!(
            !followed_elsewhere(&all, "at:10.77.0.3", "10.77.0.9", 8790),
            "a centre not followed: the record moves"
        );
    }

    #[test]
    fn the_stations_device_is_read_from_its_health() {
        assert_eq!(device_of(&serde_json::json!({ "placement": { "device": "h:ab12" } })).as_deref(), Some("h:ab12"));
        assert_eq!(device_of(&serde_json::json!({ "placement": { "device": null } })), None);
        assert_eq!(device_of(&serde_json::json!({ "placement": { "device": " " } })), None);
    }
}
