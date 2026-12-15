//! «Помогаю» (docs/plans/home-and-helpers.md, stage 7; pc): who this computer helps as a helper. Two kinds of client:
//!
//! - **link clients** (`link:<12 hex>`): a home paired over the link. Its record (`helper_clients`, each computer's
//!   own) says who it said it is, whether its home key proved it this computer's own home, its gateways, and what it
//!   is given — everything to its own home; to another home hearing, voice, the model and the catalog, more only when
//!   the owner switches it on (owner, 15.11). Its link key is kept only hashed (`helping:client:<id>`): the hash is
//!   what a link proves it holds (`link::link_proof`), and the key itself never comes again.
//! - **key clients** (`key:<api key id>`): a gateway that asks plain `/home/v1` at home with a key of «Доступ» →
//!   «Ключи» (a 0.11 station). It gets everything: the owner made that key. Known by the names it sends, in memory.
//!
//! Who was seen when and how often each ability was given today live in memory; the record is written on a pairing,
//! a change, at a link's close, at shutdown, and otherwise at most once every 10 minutes.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::contract::{Abilities, Ability, HelperIdentity, HubTake};
use super::link::{link_key_hash, new_link_key, Binding};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::core::identity::home::clean_name;
use crate::core::identity::principal::PrincipalKind;
use crate::platform::http::{ApiError, Caller};
use crate::secrets::SecretsService;
use crate::settings::definitions::{HelperClient, SeenGateway, HELPER_CLIENTS};
use crate::settings::SettingsService;
use crate::utils::time::now_iso;

/// What another home is given until the owner gives more (owner, 15.11): the muscles.
pub const MUSCLES: Abilities = Abilities::of(&[Ability::Hearing, Ability::Voice, Ability::Model, Ability::Catalog]);

/// What a home gets when it pairs: its own home everything of contract 1 and the computer's devices and folders
/// (contract 3); another home only the muscles (D31, owner 20.11, 9).
pub fn given_at_pairing(own_home: bool) -> Abilities {
    if own_home {
        Abilities::V1.union(Abilities::of(&Ability::V3)).union(Abilities::of(&Ability::V4))
    } else {
        MUSCLES
    }
}

/// The confirmed clients that are `client`'s home by any road: itself first, then the others of the same home (paired
/// at home, and dialing it from outside: docs/plans/self-host-stage3.md, 2.7). None when `client` is not confirmed.
fn roads_of(record: &BTreeMap<String, HelperClient>, client: &str) -> Option<Vec<String>> {
    let found = record.get(client).filter(|found| found.confirmed)?;
    let home = found.home.id.as_str();
    let others = record
        .iter()
        .filter(|(id, other)| id.as_str() != client && other.confirmed && !home.is_empty() && other.home.id == home)
        .map(|(id, _)| id.clone());
    Some(std::iter::once(client.to_string()).chain(others).collect())
}

/// What the owner may give a home on «Этот компьютер»: contract 1's and contract 3's.
pub fn givable(ability: Ability) -> bool {
    Ability::V1.contains(&ability) || Ability::V3.contains(&ability) || Ability::V4.contains(&ability)
}
/// The gateways a client keeps; the oldest seen goes.
pub const GATEWAYS: usize = 16;
/// The longest name kept of a home or a gateway.
const NAME_KEPT: usize = 60;
/// How often the last-seen times are written otherwise.
const WRITE_EVERY: Duration = Duration::from_secs(600);

/// The secret a link client's key hash lives under: under `helping:`, which never travels.
fn key_secret(id: &str) -> String {
    format!("helping:client:{id}")
}

pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A name as kept: cleaned, at most 60 characters.
pub fn kept_name(name: &str) -> String {
    clean_name(name).chars().take(NAME_KEPT).collect()
}

/// A confirmed link client, as its key found it, with what its pairing bound (none when paired before that was kept).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkClient {
    pub id: String,
    pub own_home: bool,
    pub home: HelperIdentity,
    pub binding: Option<Binding>,
}

/// The names a home gave at its pairing's `ok`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub gateway: String,
    pub home: String,
}

/// A gateway as the panel shows it under its client.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientGateway {
    pub id: String,
    pub name: String,
    pub online: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

/// How often and how fast an ability was given today.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Served {
    pub count: u64,
    pub avg_ms: u64,
}

/// A client as «Помогаю» shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientView {
    pub id: String,
    pub via: &'static str,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<HelperIdentity>,
    pub own_home: bool,
    /// The placed station whose home key this key client's key is: the panel folds it into that station's row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub station: Option<String>,
    pub gateways: Vec<ClientGateway>,
    pub gives: Vec<Ability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    pub today: BTreeMap<Ability, Served>,
    /// A window only: the hub takes nothing of this computer, «Помогать хабу» off (docs/plans/self-host.md, 2.1).
    pub window: bool,
    /// The hub this computer joined, by its address or asked into with a code («Подключить к дому»): «Помогать хабу»
    /// gives it what its own home would get, and it may take that hub.
    pub joined: bool,
}

/// What is known in memory of a gateway: when it was last seen, how many links it holds now.
#[derive(Debug, Clone, Default)]
pub struct Live {
    name: String,
    last_seen: Option<String>,
    links: usize,
}

/// A key client as its requests named it.
#[derive(Debug, Clone, Default)]
struct KeyClient {
    name: String,
    home: Option<String>,
    gateways: BTreeMap<String, Live>,
}

/// Today's counts, by client and ability: (day, count, ms).
type Today = HashMap<String, (String, BTreeMap<Ability, (u64, u64)>)>;

/// Cuts a client's live links.
type Cut = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
pub struct Memory {
    /// Link clients' gateways seen since the start, by client.
    pub seen: HashMap<String, BTreeMap<String, Live>>,
    keys: BTreeMap<String, KeyClient>,
    today: Today,
    written: Option<Instant>,
    pub dirty: bool,
}

/// Who this computer helps.
pub struct Clients {
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    pub memory: Mutex<Memory>,
    /// Every read-modify-write of the record.
    writing: Mutex<()>,
    /// Cuts a removed client's live links (the link server sets it).
    cut: Mutex<Option<Cut>>,
}

impl Clients {
    /// The record read; pairings never confirmed (a start between `paired` and `ok`) are let go with their keys.
    pub fn new(settings: Arc<SettingsService>, secrets: Arc<SecretsService>, events: EventBus) -> Clients {
        // The first write of the last-seen times comes ten minutes after the start, not at the first request.
        let memory = Memory { written: Some(Instant::now()), ..Memory::default() };
        let clients = Clients {
            settings,
            secrets,
            events,
            memory: Mutex::new(memory),
            writing: Mutex::new(()),
            cut: Mutex::new(None),
        };
        let pending: Vec<String> = clients
            .record()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, client)| !client.confirmed)
            .map(|(id, _)| id)
            .collect();
        for id in pending {
            clients.forget(&id);
        }
        clients
    }

    pub fn set_cut(&self, cut: Cut) {
        *locked(&self.cut) = Some(cut);
    }

    /// The record as stored, or the database's error: a record that does not read (an I/O error, a damaged row) is
    /// never taken for «nobody» — no valid key is refused for it, no live link cut, nothing written over it.
    fn record(&self) -> Result<BTreeMap<String, HelperClient>, ApiError> {
        Ok(self.settings.peek(&HELPER_CLIENTS)?.unwrap_or_default())
    }

    /// One read-modify-write of the record; the change says whether there is anything to write. A record that does not
    /// read is never written over: nothing changes, and the error says so.
    fn change<T>(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, HelperClient>) -> Option<T>,
    ) -> Result<Option<T>, ApiError> {
        let _writing = locked(&self.writing);
        let mut record = self.record()?;
        let Some(done) = change(&mut record) else { return Ok(None) };
        if let Err(error) = self.settings.set(&HELPER_CLIENTS, &record, None) {
            tracing::warn!("helpers: «Помогаю» not written: {}", error.message);
        }
        Ok(Some(done))
    }

    fn emit(&self, change: &str, client: &str, actor: Option<Actor>) {
        self.events.emit(GatewayEvent::HelperClients { change: change.into(), client: client.into(), actor });
    }

    /// A new home's pairing: its record, not confirmed yet, and its link key — the key's hash kept, the key given
    /// out once. `home` is only the id it claimed; `own_home` is what its home proof said; `binding` what the pairing
    /// bound, kept for its later links. While the record does not read, none: the pairing stops before its key is given
    /// out or the connection key spent.
    pub fn pair(
        &self,
        home: &str,
        gateway: &str,
        own_home: bool,
        binding: Option<&Binding>,
    ) -> Result<(String, String), ApiError> {
        self.pair_giving(home, gateway, own_home, binding, given_at_pairing(own_home), false, false)
    }

    /// A pairing that gives what it is told. `window`: the pairing of a hub this computer joined by its address, which
    /// takes nothing until «Помогать хабу» is on (docs/plans/self-host.md, stage 1 and 2.1): marked so for good.
    /// `joined`: the hub of a home this computer joined, by its address or asked into with a code, whose hub it may
    /// take while it helps (2.3); a window is always joined.
    #[allow(clippy::too_many_arguments)]
    pub fn pair_giving(
        &self,
        home: &str,
        gateway: &str,
        own_home: bool,
        binding: Option<&Binding>,
        gives: Abilities,
        window: bool,
        joined: bool,
    ) -> Result<(String, String), ApiError> {
        let (hex, key) = new_link_key();
        let id = format!("link:{hex}");
        let client = HelperClient {
            home: HelperIdentity { id: home.chars().take(100).collect(), name: String::new() },
            own_home,
            gateways: BTreeMap::from([(
                gateway.chars().take(100).collect(),
                SeenGateway { name: String::new(), last_seen: None },
            )]),
            gives: gives.iter().collect(),
            since: now_iso(),
            confirmed: false,
            binding: binding.map(Binding::stored),
            v3: true,
            window: window || gives.is_empty(),
            joined: joined || window,
        };
        self.change(|record| {
            record.insert(id.clone(), client);
            Some(())
        })?;
        if let Err(error) = self.secrets.set(&key_secret(&id), Some(&hex::encode(link_key_hash(&key)))) {
            tracing::warn!("helpers: a pairing's key not kept: {}", error.message);
        }
        Ok((id, key))
    }

    /// A hub this computer paired with by dialing it from outside (docs/plans/self-host-stage3.md, 2.7): the hub gave
    /// the link key, so the record is written confirmed at once, the key kept only hashed as every client's. What it
    /// gives is what this computer gives that home already, over a pairing at home (a Mac-Турбо of the home away from
    /// it: the same help by another road). Else this computer's own home (`own_home`: it proved the home's key) gets
    /// what a pairing at home would give it, and another home nothing: a window joined to that hub until «Помогать хабу»
    /// is on. Its id.
    pub fn keep_dialed(
        &self,
        key: &str,
        home: &HelperIdentity,
        gateway: &HelperIdentity,
        binding: &Binding,
        own_home: bool,
    ) -> Result<String, ApiError> {
        let hex = super::link::link_key_id(key)
            .ok_or_else(|| ApiError::internal("helpers: the hub gave no link key"))?
            .to_string();
        let id = format!("link:{hex}");
        let home_id: String = home.id.chars().take(100).collect();
        let at_home = self.record()?.into_values().find(|client| {
            client.confirmed && client.home.id == home_id && client.binding.as_deref() != Some(&binding.stored())
        });
        let (own_home, gives, window, joined) = match at_home {
            Some(client) => (client.own_home, client.gives, client.window, client.joined),
            None if own_home => (true, given_at_pairing(true).iter().collect(), false, false),
            None => (false, Vec::new(), true, true),
        };
        let client = HelperClient {
            home: HelperIdentity { id: home_id, name: kept_name(&home.name) },
            own_home,
            gateways: BTreeMap::from([(
                gateway.id.chars().take(100).collect(),
                SeenGateway { name: kept_name(&gateway.name), last_seen: Some(now_iso()) },
            )]),
            gives,
            since: now_iso(),
            confirmed: true,
            binding: Some(binding.stored()),
            v3: true,
            window,
            joined,
        };
        self.secrets.set(&key_secret(&id), Some(&hex::encode(link_key_hash(key))))?;
        self.change(|record| {
            record.insert(id.clone(), client);
            Some(())
        })?;
        self.emit("paired", &id, None);
        Ok(id)
    }

    /// The home said `ok`: confirmed, with the names it gave. A pairing of this computer's own home (its home key proved
    /// it) by a gateway it already helped replaces that gateway's old pairing under the same home — its old key
    /// forgotten —, whether the old one proved its home or only claimed it. A pairing that proved no home replaces
    /// nothing: the ids it names can be read by anyone at home. False when the pending record is gone.
    pub fn confirm(&self, id: &str, names: Names) -> bool {
        let replaced = self.change(|record| {
            let pending = record.get_mut(id).filter(|client| !client.confirmed)?;
            pending.confirmed = true;
            pending.home.name = kept_name(&names.home);
            for gateway in pending.gateways.values_mut() {
                gateway.name = kept_name(&names.gateway);
                gateway.last_seen = Some(now_iso());
            }
            let (home, own_home) = (pending.home.id.clone(), pending.own_home);
            let gateways: Vec<String> = pending.gateways.keys().cloned().collect();
            let replaced: Vec<String> = record
                .iter()
                .filter(|(other, client)| {
                    other.as_str() != id
                        && own_home
                        && client.home.id == home
                        && client.gateways.keys().any(|gateway| gateways.contains(gateway))
                })
                .map(|(other, _)| other.clone())
                .collect();
            for other in &replaced {
                record.remove(other);
            }
            Some(replaced)
        });
        let Ok(Some(replaced)) = replaced else { return false };
        for other in replaced {
            let _ = self.secrets.delete(&key_secret(&other));
            self.cut_links(&other);
            self.emit("removed", &other, None);
        }
        self.emit("paired", id, None);
        true
    }

    /// A pending pairing let go (no `ok`, or a probe's leftovers): its record and key — kept while the record does not
    /// read (a pending client opens nothing, and the next start lets it go).
    pub(crate) fn forget(&self, id: &str) {
        let _ = self.change(|record| record.remove(id).filter(|client| !client.confirmed).map(|_| ()));
        if self.record().is_ok_and(|record| !record.contains_key(id)) {
            let _ = self.secrets.delete(&key_secret(id));
        }
    }

    fn cut_links(&self, id: &str) {
        let cut = locked(&self.cut).clone();
        if let Some(cut) = cut {
            cut(id);
        }
    }

    /// The confirmed client a link key's id (its 12 hex) names, and the key's hash — what its link must prove it holds.
    /// The error: the id is known but the record does not read now — never a refusal (the link server answers 503,
    /// which a gateway tries again; 401 would end its tries).
    pub fn by_key_id(&self, key_id: &str) -> Result<Option<(LinkClient, [u8; 32])>, ApiError> {
        let lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if key_id.len() != 12 || !key_id.bytes().all(lower_hex) {
            return Ok(None);
        }
        let id = format!("link:{key_id}");
        let stored = self.secrets.get(&key_secret(&id));
        let Some(hash) = stored.and_then(|stored| hex::decode(stored.trim()).ok()?.try_into().ok()) else {
            return Ok(None);
        };
        let client = self.record()?.remove(&id).filter(|client| client.confirmed);
        let binding = |client: &HelperClient| client.binding.as_deref().and_then(Binding::from_stored);
        Ok(client.map(|client| {
            (LinkClient { binding: binding(&client), id, own_home: client.own_home, home: client.home }, hash)
        }))
    }

    /// The confirmed client a whole link key belongs to (tests: a link proves its key instead of showing it).
    #[cfg(any(test, feature = "testing"))]
    pub fn check(&self, token: &str) -> Result<Option<LinkClient>, ApiError> {
        let Some(hex) = super::link::link_key_id(token) else { return Ok(None) };
        let found = self.by_key_id(hex)?;
        Ok(found.filter(|(_, hash)| super::link::same(hash, &link_key_hash(token))).map(|(client, _)| client))
    }

    /// The client is still there and confirmed (a removed one's links are cut at the next look). A record that does
    /// not read cuts nothing: a removal cuts its links itself (`remove`), and its key opens nothing more.
    pub fn alive(&self, id: &str) -> bool {
        self.record().map_or(true, |record| record.get(id).is_some_and(|client| client.confirmed))
    }

    /// What a client is given: a link client its record's, a key client everything; nobody else anything — nor a link
    /// client while the record does not read.
    pub fn given(&self, client: &str) -> Abilities {
        if client.starts_with("key:") {
            return given_at_pairing(true);
        }
        self.record()
            .unwrap_or_default()
            .get(client)
            .filter(|client| client.confirmed)
            .map(|client| {
                let gives: Abilities = client.gives.iter().copied().collect();
                // A record written before contract 3: its own home gets the devices and folders as a new pairing would.
                if client.own_home && !client.v3 {
                    gives.union(Abilities::of(&Ability::V3))
                } else {
                    gives
                }
            })
            .unwrap_or_default()
    }

    pub fn gives(&self, client: &str, ability: Ability) -> bool {
        self.given(client).has(ability)
    }

    /// What a link client is given, as the owner set it on «Этот компьютер». The same for every road to its home: a
    /// hub paired at home and dialed from outside (docs/plans/self-host-stage3.md, 2.7) is one help.
    pub fn set_gives(&self, client: &str, gives: Vec<Ability>, actor: Option<Actor>) -> Result<(), ApiError> {
        let gives: Vec<Ability> =
            gives.into_iter().filter(|ability| givable(*ability)).collect::<Abilities>().iter().collect();
        let window = gives.is_empty();
        let changed = self.change(|record| {
            let roads = roads_of(record, client)?;
            let changed: Vec<String> = roads
                .into_iter()
                .filter(|id| {
                    let Some(found) = record.get_mut(id) else { return false };
                    let differs = found.gives != gives || !found.v3 || found.window != window;
                    if differs {
                        found.gives = gives.clone();
                        found.v3 = true;
                        found.window = window;
                    }
                    differs
                })
                .collect();
            (!changed.is_empty()).then_some(changed)
        })?;
        if !self.alive(client) {
            return Err(no_such_client());
        }
        for id in changed.unwrap_or_default() {
            self.emit("gives", &id, actor.clone());
        }
        Ok(())
    }

    /// «Помогать хабу» on «Этот компьютер» (docs/plans/self-host.md, 2.1): on — the home is given what a pairing with
    /// this computer's own home gives (the hub it joined by its address counts as its own; another home gets what its
    /// pairing gave it, the muscles); off — nothing, a window again. Told to the home as a change of `gives` is: its
    /// links' status says it, no new pairing. The same for every road to its home, as `set_gives`.
    pub fn set_helping(&self, client: &str, on: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        let changed = self.change(|record| {
            let roads = roads_of(record, client)?;
            let changed: Vec<String> = roads
                .into_iter()
                .filter(|id| {
                    let Some(found) = record.get_mut(id) else { return false };
                    let gives: Vec<Ability> =
                        if on { given_at_pairing(found.own_home || found.joined).iter().collect() } else { Vec::new() };
                    let differs = found.gives != gives || !found.v3 || found.window == on;
                    if differs {
                        found.gives = gives;
                        found.v3 = true;
                        found.window = !on;
                    }
                    differs
                })
                .collect();
            (!changed.is_empty()).then_some(changed)
        })?;
        if !self.alive(client) {
            return Err(no_such_client());
        }
        for id in changed.unwrap_or_default() {
            self.emit("gives", &id, actor.clone());
        }
        Ok(())
    }

    /// The hub this computer joined by its address and still helps (docs/plans/self-host.md, 2.1): the latest such
    /// home's name, its client's id when it gave none. None — this computer joined no hub that way.
    pub fn joined_hub(&self) -> Option<String> {
        let record = self.record().ok()?;
        let (id, client) = record
            .iter()
            .filter(|(_, client)| client.confirmed && client.joined)
            .max_by(|a, b| a.1.since.cmp(&b.1.since))?;
        Some(if client.home.name.is_empty() { id.clone() } else { client.home.name.clone() })
    }

    /// A link client removed: its record and key, its links cut.
    pub fn remove(&self, client: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        self.change(|record| record.remove(client).map(|_| ()))?.ok_or_else(no_such_client)?;
        let _ = self.secrets.delete(&key_secret(client));
        locked(&self.memory).seen.remove(client);
        self.cut_links(client);
        self.emit("removed", client, actor);
        Ok(())
    }

    /// A request seen: a link client's gateway, or a key client's names as its headers give them (a 0.11 station sends
    /// none and shows by its key's name). People are no clients.
    pub fn saw(&self, caller: &Caller) {
        let now = now_iso();
        let header = |name: &str| {
            caller.headers.get(name).and_then(|value| std::str::from_utf8(value.as_bytes()).ok()).map(kept_name)
        };
        let mut memory = locked(&self.memory);
        if let Some(link) = caller.link() {
            let gateways = memory.seen.entry(link.client.clone()).or_default();
            let gateway = gateways.entry(link.gateway.id.clone()).or_default();
            gateway.last_seen = Some(now);
            if !link.gateway.name.is_empty() {
                gateway.name = link.gateway.name.clone();
            }
            keep_gateways(gateways);
            memory.dirty = true;
        } else if let Some(principal) = caller.principal().filter(|principal| principal.kind == PrincipalKind::ApiKey) {
            let client = memory.keys.entry(format!("key:{}", principal.id)).or_default();
            client.name = principal.name.clone();
            if let Some(home) = header(super::link::HOME_HEADER).filter(|home| !home.is_empty()) {
                client.home = Some(home);
            }
            if let Some(gateway) = header(super::link::GATEWAY_HEADER).filter(|gateway| !gateway.is_empty()) {
                let seen = client.gateways.entry(gateway).or_default();
                seen.last_seen = Some(now);
                if let Some(name) = header(super::link::GATEWAY_NAME_HEADER).filter(|name| !name.is_empty()) {
                    seen.name = name;
                }
                keep_gateways(&mut client.gateways);
            }
        }
        let due = memory.dirty && memory.written.is_none_or(|written| written.elapsed() >= WRITE_EVERY);
        drop(memory);
        if due {
            self.persist_seen();
        }
    }

    /// One answer given to a client: today's count and time per ability.
    pub fn served(&self, caller: &Caller, ability: Ability, started: Instant) {
        let client = match (caller.link(), caller.principal()) {
            (Some(link), _) => link.client.clone(),
            (None, Some(principal)) if principal.kind == PrincipalKind::ApiKey => format!("key:{}", principal.id),
            _ => return,
        };
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut memory = locked(&self.memory);
        let today = memory.today.entry(client).or_default();
        if today.0 != day {
            *today = (day, BTreeMap::new());
        }
        let count = today.1.entry(ability).or_default();
        count.0 += 1;
        count.1 += started.elapsed().as_millis() as u64;
    }

    /// A gateway of a link client came on or went off the link: `online` / `offline` on a change only. A client's
    /// gateways are kept to `GATEWAYS`, the oldest seen without a link going first.
    pub fn online(&self, id: &str, gateway: &HelperIdentity, on: bool) {
        let changed = {
            let mut memory = locked(&self.memory);
            let gateways = memory.seen.entry(id.to_string()).or_default();
            let live = gateways.entry(gateway.id.clone()).or_default();
            if !gateway.name.is_empty() {
                live.name = gateway.name.clone();
            }
            live.last_seen = Some(now_iso());
            let before = live.links > 0;
            live.links = if on { live.links + 1 } else { live.links.saturating_sub(1) };
            let after = live.links > 0;
            keep_gateways(gateways);
            memory.dirty = true;
            before != after
        };
        if changed {
            self.emit(if on { "online" } else { "offline" }, id, None);
        }
        if !on {
            self.persist_seen();
        }
    }

    /// The last-seen times and names into the record.
    pub fn persist_seen(&self) {
        let seen = {
            let mut memory = locked(&self.memory);
            if !memory.dirty {
                return;
            }
            memory.dirty = false;
            memory.written = Some(Instant::now());
            memory.seen.clone()
        };
        let written = self.change(|record| {
            let mut changed = false;
            for (id, gateways) in &seen {
                let Some(client) = record.get_mut(id).filter(|client| client.confirmed) else { continue };
                for (gateway, live) in gateways {
                    let entry = client
                        .gateways
                        .entry(gateway.clone())
                        .or_insert_with(|| SeenGateway { name: String::new(), last_seen: None });
                    if !live.name.is_empty() && entry.name != live.name {
                        entry.name = live.name.clone();
                        changed = true;
                    }
                    if live.last_seen.is_some() && entry.last_seen != live.last_seen {
                        entry.last_seen = live.last_seen.clone();
                        changed = true;
                    }
                }
                // The newest `GATEWAYS` kept, in one pass.
                if client.gateways.len() > GATEWAYS {
                    let mut by_age: Vec<(String, SeenGateway)> =
                        std::mem::take(&mut client.gateways).into_iter().collect();
                    by_age.sort_by(|a, b| b.1.last_seen.cmp(&a.1.last_seen));
                    by_age.truncate(GATEWAYS);
                    client.gateways = by_age.into_iter().collect();
                    changed = true;
                }
            }
            changed.then_some(())
        });
        if written.is_err() {
            // Not read: kept for the next occasion, never written over the record.
            locked(&self.memory).dirty = true;
        }
    }

    /// «Помогаю»: the link clients, then the key clients seen since the start. `placements` are the stations this
    /// computer places, with the id of the key their gateways ask it with.
    pub fn view(&self, placements: &[(String, Option<String>)]) -> Vec<ClientView> {
        let memory = locked(&self.memory);
        let today = |id: &str| -> BTreeMap<Ability, Served> {
            let day = chrono::Local::now().format("%Y-%m-%d").to_string();
            memory
                .today
                .get(id)
                .filter(|(at, _)| *at == day)
                .map(|(_, counts)| {
                    counts
                        .iter()
                        .map(|(ability, (count, ms))| {
                            (*ability, Served { count: *count, avg_ms: ms.checked_div(*count).unwrap_or(0) })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut views: Vec<ClientView> = self
            .record()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, client)| client.confirmed)
            .map(|(id, client)| {
                let live = memory.seen.get(&id);
                let gateways = client
                    .gateways
                    .iter()
                    .map(|(gateway, seen)| {
                        let now = live.and_then(|live| live.get(gateway));
                        ClientGateway {
                            id: gateway.clone(),
                            name: now
                                .map(|now| now.name.clone())
                                .filter(|name| !name.is_empty())
                                .unwrap_or_else(|| seen.name.clone()),
                            online: now.is_some_and(|now| now.links > 0),
                            last_seen: now.and_then(|now| now.last_seen.clone()).or_else(|| seen.last_seen.clone()),
                        }
                    })
                    .collect();
                let name = if client.home.name.is_empty() { id.clone() } else { client.home.name.clone() };
                ClientView {
                    today: today(&id),
                    id,
                    via: "link",
                    name,
                    home: Some(client.home),
                    own_home: client.own_home,
                    station: None,
                    gateways,
                    gives: client.gives,
                    since: Some(client.since),
                    window: client.window,
                    joined: client.joined,
                }
            })
            .collect();
        for (id, client) in &memory.keys {
            let key = id.trim_start_matches("key:");
            let station = placements
                .iter()
                .find(|(_, home_key)| home_key.as_deref() == Some(key))
                .map(|(station, _)| station.clone());
            views.push(ClientView {
                id: id.clone(),
                via: "key",
                name: client.name.clone(),
                home: client.home.clone().map(|home| HelperIdentity { id: home, name: String::new() }),
                own_home: true,
                station,
                gateways: client
                    .gateways
                    .iter()
                    .map(|(gateway, live)| ClientGateway {
                        id: gateway.clone(),
                        name: live.name.clone(),
                        online: false,
                        last_seen: live.last_seen.clone(),
                    })
                    .collect(),
                gives: Ability::V1.to_vec(),
                since: None,
                today: today(id),
                window: false,
                joined: false,
            });
        }
        views
    }

    /// Whether this computer takes the hub of the home whose link is this client's (docs/plans/self-host.md, 2.3): its
    /// own home, or the hub it joined (by its address, or with a code) while «Помогать хабу» is on. The hub it joined
    /// but helps no more is a window only; a home it only lends its muscles to never moves its hub here — that would
    /// put another home in place of this computer's own.
    pub fn hub_take(&self, client: &str, own_home: bool) -> HubTake {
        if own_home {
            return HubTake::Yes;
        }
        match self.record_of(client).filter(|found| found.confirmed && found.joined) {
            Some(found) if !found.window => HubTake::Yes,
            Some(_) => HubTake::HelpOff,
            None => HubTake::OtherHome,
        }
    }

    /// A client's record.
    pub fn record_of(&self, client: &str) -> Option<HelperClient> {
        self.record().ok()?.remove(client)
    }
}

/// A client's gateways in memory kept to `GATEWAYS`: the one seen longest ago without a link of its own goes (a client
/// has at most that many links, so there is always one). One goes per gateway added: it never grows past the cap.
fn keep_gateways(gateways: &mut BTreeMap<String, Live>) {
    if gateways.len() <= GATEWAYS {
        return;
    }
    let oldest = gateways
        .iter()
        .filter(|(_, live)| live.links == 0)
        .min_by(|a, b| a.1.last_seen.cmp(&b.1.last_seen))
        .map(|(id, _)| id.clone());
    if let Some(oldest) = oldest {
        gateways.remove(&oldest);
    }
}

fn no_such_client() -> ApiError {
    ApiError::not_found(crate::tr!("Нет такого дома среди тех, кому помогает этот компьютер."))
}
