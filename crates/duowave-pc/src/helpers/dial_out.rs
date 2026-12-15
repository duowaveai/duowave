//! A device dials its hub from outside (docs/plans/self-host-stage3.md, 2.7) — the device's side, a Mac now (dial_in.rs
//! is the hub's). Away from home with no private network, this computer reaches its hub only through the home's relay:
//! it calls `wss://<outside name>/home/v1/link` itself, and on that call serves the hub as a helper serves a gateway
//! that dialed it — the hub sends its requests, this computer its own (`up`) when the hub takes them.
//!
//! - **Pairing.** The hub's «Подключить снаружи» gives a line (its QR): the outside name, the fingerprint of the hub's
//!   outside key and a one-time connection key. This computer pairs with it in the role `gateway` of the transcript
//!   (link.rs, `pair_with_hub`), gets the link key, keeps only its hash as every helper does (`Clients::keep_dialed`)
//!   and the hub's door in `helper_dials`. A window at first: the hub sees the panel, takes nothing until «Помогать
//!   хабу» is on in «Помогаю».
//! - **Calls.** One caller for each hub, from the start: while a link of that home is on the line (at home the hub dials
//!   this computer), it waits; otherwise it calls, and the call is served as a home's link (`serve_home`, `dialed`):
//!   never near, so this computer's own requests are outside the home at the hub. After a drop it calls again with the
//!   link's pauses. A refused key ends the calls until this computer pairs again.
//! - The hub's `bye` (the device removed there) forgets the client, and its caller then forgets the door.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::Path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::contract::HelperIdentity;
use super::link::{
    call_hub, pair_with_hub, tungstenite_wire, Binding, CallError, ConnectionKey, HubDoor, LinkTiming, PairError,
};
use super::link_serve::{locked, serve_home, LinkServer};
use super::remote::Me;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::core::helpers::contract::dns_name;
use crate::core::identity::home::HOME_KEY;
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::secrets::SecretsService;
use crate::settings::definitions::{HelperDial, HelperPin, HELPER_DIALS};
use crate::settings::SettingsService;
use crate::utils::time::now_iso;

/// The hub's line, as its QR says it: `duowave://dial?host=<name>&pin=<64 hex>&key=<26 characters>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialLine {
    /// The outside name, with a port in tests.
    pub host: String,
    pub pin: [u8; 32],
    pub key: ConnectionKey,
}

impl DialLine {
    /// As it was scanned or pasted: spaces around it aside, the fields in any order; none when one is missing or wrong.
    pub fn parse(text: &str) -> Option<DialLine> {
        let rest = text.trim().strip_prefix("duowave://dial?")?;
        let (mut host, mut pin, mut key) = (None, None, None);
        for pair in rest.split('&') {
            let (name, value) = pair.split_once('=')?;
            match name {
                "host" => host = Some(value.trim().to_ascii_lowercase()),
                "pin" => pin = hex::decode(value.trim()).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()),
                "key" => key = ConnectionKey::parse(value),
                _ => {}
            }
        }
        let host = host.filter(|host| outside_host(host))?;
        Some(DialLine { host, pin: pin?, key: key? })
    }

    pub fn url(&self) -> String {
        format!("https://{}", self.host)
    }
}

/// A DNS name, and a port after it in tests.
fn outside_host(host: &str) -> bool {
    match host.rsplit_once(':') {
        Some((name, port)) => dns_name(name) && port.parse::<u16>().is_ok_and(|port| port > 0),
        None => dns_name(host),
    }
}

/// What this computer is to the hub's list: `mac`, or `other` elsewhere (a phone is our phone app's).
pub fn device_kind() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else {
        "other"
    }
}

/// Where a hub's caller is, for «Хабы снаружи» on this computer: `calling`, `up`, `home` (a link of that home is on the
/// line, so no call is needed), or why the last call gave no link: `away`, `late`, `busy`, `foreign`, `version`,
/// `refused` (for good, until this computer pairs again).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallState {
    pub state: &'static str,
    /// Since when, apart from the pairing's own `since` in the view it is flattened into.
    #[serde(rename = "stateSince")]
    pub since: String,
}

impl CallState {
    fn now(state: &'static str) -> CallState {
        CallState { state, since: now_iso() }
    }
}

/// A hub this computer dials, as its screen shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialView {
    /// The client's id (`link:<12 hex>`), as «Помогаю» shows it too.
    pub id: String,
    /// The hub's home and the hub, as they named themselves.
    pub home: String,
    pub hub: String,
    pub host: String,
    pub since: String,
    /// «Помогать хабу» is on.
    pub helps: bool,
    #[serde(flatten)]
    pub call: CallState,
}

/// One hub's caller: its stop, a nudge to call now, where it is.
struct HubCall {
    stop: CancellationToken,
    nudge: Arc<Notify>,
    state: Arc<Mutex<CallState>>,
}

/// This computer's calls to its hubs from outside.
pub struct DialOut {
    server: Arc<LinkServer>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    events: EventBus,
    timing: Mutex<LinkTiming>,
    callers: Mutex<HashMap<String, HubCall>>,
    stopping: CancellationToken,
}

/// How long a caller waits while a link of its home is on the line before it looks again.
const AT_HOME_LOOK: std::time::Duration = std::time::Duration::from_secs(30);

impl DialOut {
    pub fn new(
        server: Arc<LinkServer>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
    ) -> DialOut {
        DialOut {
            server,
            settings,
            secrets,
            events,
            timing: Mutex::new(LinkTiming::default()),
            callers: Mutex::new(HashMap::new()),
            stopping: CancellationToken::new(),
        }
    }

    /// The link's timing for the calls made from now (tests: short pauses).
    pub fn set_timing(&self, timing: LinkTiming) {
        *locked(&self.timing) = timing;
    }

    fn timing(&self) -> LinkTiming {
        locked(&self.timing).clone()
    }

    fn records(&self) -> BTreeMap<String, HelperDial> {
        self.settings.get(&HELPER_DIALS, None).unwrap_or_default()
    }

    fn change(&self, edit: impl FnOnce(&mut BTreeMap<String, HelperDial>)) -> Result<(), ApiError> {
        let mut records = self.records();
        edit(&mut records);
        self.settings.set(&HELPER_DIALS, &records, None)
    }

    fn told(&self, id: &str) {
        self.events.emit(GatewayEvent::HelperClients { change: "dial".into(), client: id.into(), actor: None });
    }

    /// At the start: a caller for each hub this computer dials. A client removed elsewhere («Другие дома», the hub's
    /// `bye`) wakes its caller, which then forgets the hub's door.
    pub fn start(self: &Arc<Self>) {
        if !self.server.helps() {
            return;
        }
        for id in self.records().into_keys() {
            self.call(&id);
        }
        let me = Arc::downgrade(self);
        self.events.on("dial", move |event| {
            let GatewayEvent::HelperClients { change, client, .. } = &*event else { return };
            if change != "removed" {
                return;
            }
            if let Some(dial) = me.upgrade() {
                if let Some(caller) = locked(&dial.callers).get(client) {
                    caller.nudge.notify_one();
                }
            }
        });
    }

    /// The gateway stops: the callers end, the links close with the link server's (`close_all`).
    pub fn stop(&self) {
        self.stopping.cancel();
    }

    /// A caller for a hub, unless it has one.
    fn call(self: &Arc<Self>, id: &str) {
        let mut callers = locked(&self.callers);
        if callers.contains_key(id) {
            return;
        }
        let caller = HubCall {
            stop: self.stopping.child_token(),
            nudge: Arc::new(Notify::new()),
            state: Arc::new(Mutex::new(CallState::now("calling"))),
        };
        let (stop, nudge, state) = (caller.stop.clone(), caller.nudge.clone(), caller.state.clone());
        callers.insert(id.to_string(), caller);
        drop(callers);
        let me = self.clone();
        let id = id.to_string();
        tokio::spawn(async move { me.keep_calling(id, stop, nudge, state).await });
    }

    fn set_state(&self, id: &str, state: &Arc<Mutex<CallState>>, now: &'static str) {
        let changed = {
            let mut held = locked(state);
            let changed = held.state != now;
            if changed {
                *held = CallState::now(now);
            }
            changed
        };
        if changed {
            tracing::info!("dial: the call to the hub of {id}: {now}");
            self.told(id);
        }
    }

    /// One hub's calls until its door is forgotten or the gateway stops.
    async fn keep_calling(
        self: Arc<Self>,
        id: String,
        stop: CancellationToken,
        nudge: Arc<Notify>,
        state: Arc<Mutex<CallState>>,
    ) {
        let mut failures = 0usize;
        loop {
            if stop.is_cancelled() {
                break;
            }
            // Forgotten — the hub's `bye`, or «Помогаю» —: the door goes too.
            if !self.server.clients.alive(&id) {
                let _ = self.change(|records| {
                    records.remove(&id);
                });
                tracing::info!("dial: the hub of {id} forgot this computer, its door is gone");
                self.told(&id);
                break;
            }
            let Some(record) = self.records().get(&id).cloned() else { break };
            let timing = self.timing();
            let wait = match self.call_once(&id, &record, &timing, &state).await {
                Called::AtHome => {
                    self.set_state(&id, &state, "home");
                    failures = 0;
                    AT_HOME_LOOK
                }
                Called::Served(lasted) => {
                    self.set_state(&id, &state, "away");
                    failures = if lasted >= timing.steady { 0 } else { failures + 1 };
                    timing.pause(failures.saturating_sub(1))
                }
                Called::Failed(CallError::Refused) => {
                    // The hub refused the key: no more calls (each would count against this computer at the hub)
                    // until it pairs again or the gateway starts again.
                    self.set_state(&id, &state, CallError::Refused.word());
                    tokio::select! {
                        () = stop.cancelled() => {}
                        () = nudge.notified() => {}
                    }
                    failures = 0;
                    continue;
                }
                Called::Failed(error) => {
                    self.set_state(&id, &state, error.word());
                    failures += 1;
                    timing.pause(failures - 1)
                }
            };
            tokio::select! {
                () = stop.cancelled() => break,
                () = nudge.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
        }
        locked(&self.callers).remove(&id);
    }

    /// One call: none while a link of the hub's home is on the line; else the hub called, its `welcome` read, its epoch
    /// kept, and the link served until it ends.
    async fn call_once(
        &self,
        id: &str,
        record: &HelperDial,
        timing: &LinkTiming,
        state: &Arc<Mutex<CallState>>,
    ) -> Called {
        let Some(link_id) = id.strip_prefix("link:") else { return Called::Failed(CallError::Refused) };
        let Ok(Some((client, key_hash))) = self.server.clients.by_key_id(link_id) else {
            return Called::Failed(CallError::Refused);
        };
        if self.server.home_on_line(&client.home.id, id) {
            return Called::AtHome;
        }
        let Some(pin) = hex::decode(&record.pin).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()) else {
            return Called::Failed(CallError::Refused);
        };
        let Some(parts) = self.server.parts() else { return Called::Failed(CallError::Away) };
        let me = Me::of(&parts.identity);
        let hub = HubDoor { url: record.url.clone(), pin };
        let (socket, welcome) = match call_hub(&hub, link_id, &key_hash, &me, timing).await {
            Ok(called) => called,
            Err(error) => return Called::Failed(error),
        };
        // A hub of an older epoch than this computer has seen of its home is not the home's hub any more.
        let epoch = welcome.get("epoch").and_then(Value::as_u64).unwrap_or(0);
        if !self.server.epoch_fits(&client.home.id, epoch) {
            return Called::Failed(CallError::Foreign);
        }
        let Some(permit) = self.server.links.take_for(&format!("dial:{id}"), Some(&client.id)) else {
            return Called::Failed(CallError::Busy);
        };
        let named = HelperIdentity::read(welcome.get("gateway"));
        let up = welcome.get("up").and_then(Value::as_bool) == Some(true);
        let (sink, stream) = tungstenite_wire(socket);
        self.set_state(id, state, "up");
        let started = Instant::now();
        let nowhere = SocketAddr::from(([0, 0, 0, 0], 0));
        serve_home(self.server.clone(), sink, stream, client, named, nowhere, permit, up, true).await;
        Called::Served(started.elapsed())
    }

    /// A hub of the line: paired, kept, called from now on. Any door this computer had to the same home before goes:
    /// the hub keeps one entry for each device.
    pub async fn pair(self: &Arc<Self>, line: &DialLine) -> Result<String, ApiError> {
        if !self.server.helps() {
            return Err(ApiError::not_found(crate::tr!("Этот хаб не помогает другим домам: он не Турбо.")));
        }
        let parts = self
            .server
            .parts()
            .ok_or_else(|| ApiError::unavailable(crate::tr!("DuoWave ещё запускается. Попробуйте через минуту.")))?;
        let me = Me::of(&parts.identity);
        let home_key = self.secrets.get(HOME_KEY).unwrap_or_default();
        let hub = HubDoor { url: line.url(), pin: line.pin };
        let itself = me.gateway.id.clone();
        let check = move |helper: &HelperIdentity, _: &HelperPin, _: &Value| -> Result<(), ApiError> {
            if helper.id.is_empty() {
                return Err(ApiError::bad_gateway(crate::tr!("Хаб не назвал себя. Обновите на нём DuoWave.")));
            }
            if helper.id == itself {
                return Err(ApiError::conflict(crate::tr!("Это сам хаб.")));
            }
            Ok(())
        };
        let timing = self.timing();
        let paired =
            pair_with_hub(&hub, &line.key, &me, &home_key, device_kind(), &timing, &check).await.map_err(pair_error)?;
        let key = paired
            .key
            .ok_or_else(|| ApiError::bad_gateway(crate::tr!("Ответ хаба не сходится. Подключение отменено.")))?;
        let home = HelperIdentity::read(paired.status.get("home"));
        if home.id.is_empty() {
            return Err(ApiError::bad_gateway(crate::tr!("Ответ хаба не сходится. Подключение отменено.")));
        }
        let epoch = paired.status.get("epoch").and_then(Value::as_u64).unwrap_or(0);
        if !self.server.epoch_fits(&home.id, epoch) {
            return Err(ApiError::conflict(crate::tr!(
                "По этому имени отвечает старый хаб дома. Возьмите строку на новом."
            )));
        }
        let before: Vec<String> = self
            .records()
            .into_keys()
            .filter(|old| {
                let link_id = old.strip_prefix("link:").unwrap_or_default();
                self.server
                    .clients
                    .by_key_id(link_id)
                    .ok()
                    .flatten()
                    .is_some_and(|(client, _)| client.home.id == home.id)
            })
            .collect();
        for old in before {
            let _ = self.forget(&old, None);
        }
        // This computer's own home, when it holds the home's key under the same home id (a Mac-Турбо of this home).
        let own_home = !home_key.is_empty() && me.home.id == home.id;
        let id = self.server.clients.keep_dialed(&key, &home, &paired.helper, &Binding::Tls(line.pin), own_home)?;
        let record = HelperDial { url: line.url(), pin: hex::encode(line.pin), since: now_iso() };
        if let Err(error) = self.change(|records| {
            records.insert(id.clone(), record);
        }) {
            let _ = self.server.clients.remove(&id, None);
            return Err(error);
        }
        tracing::info!("dial: paired with a hub from outside ({id})");
        self.call(&id);
        Ok(id)
    }

    /// A hub's door forgotten here: its caller stopped, its client removed, its link cut (the hub sees the key refused).
    pub fn forget(&self, id: &str, actor: Option<Actor>) -> Result<(), ApiError> {
        if !self.records().contains_key(id) {
            return Err(ApiError::not_found(crate::tr!("Такого хаба нет.")));
        }
        if let Some(caller) = locked(&self.callers).remove(id) {
            caller.stop.cancel();
        }
        self.change(|records| {
            records.remove(id);
        })?;
        let _ = self.server.clients.remove(id, actor);
        self.told(id);
        Ok(())
    }

    /// The hubs this computer dials, with where each call is.
    pub fn list(&self) -> Vec<DialView> {
        let clients = self.server.clients.view(&[]);
        let callers = locked(&self.callers);
        self.records()
            .into_iter()
            .map(|(id, record)| {
                let client = clients.iter().find(|client| client.id == id);
                let call = callers.get(&id).map(|caller| locked(&caller.state).clone());
                DialView {
                    home: client
                        .and_then(|client| client.home.as_ref())
                        .map(|home| home.name.clone())
                        .unwrap_or_default(),
                    hub: client
                        .and_then(|client| client.gateways.first())
                        .map(|gateway| gateway.name.clone())
                        .unwrap_or_default(),
                    helps: client.is_some_and(|client| !client.window),
                    host: record.url.trim_start_matches("https://").to_string(),
                    since: record.since,
                    call: call.unwrap_or_else(|| CallState::now("calling")),
                    id,
                }
            })
            .collect()
    }
}

/// How one call went.
enum Called {
    AtHome,
    Served(std::time::Duration),
    Failed(CallError),
}

/// A pairing's failure, in the hub's words.
fn pair_error(error: PairError) -> ApiError {
    tracing::warn!("dial: pairing with a hub failed: {error:?}");
    match error {
        PairError::BadAddress => {
            ApiError::bad_request(crate::tr!("Строка подключения не читается. Возьмите её на хабе заново."))
        }
        PairError::Unreachable => ApiError::bad_gateway(crate::tr!(
            "Хаб не отвечает. Проверьте интернет на этом компьютере и что хаб включён."
        )),
        PairError::NoLink => {
            ApiError::bad_gateway(crate::tr!("По этому имени отвечает не тот хаб. Возьмите строку на хабе заново."))
        }
        PairError::Refused => ApiError::conflict(crate::tr!(
            "Хаб не принял ключ. Он неверный, уже использован или устарел. Покажите новый на хабе в «Устройствах»."
        )),
        PairError::Mismatch => ApiError::bad_gateway(crate::tr!("Ответ хаба не сходится. Подключение отменено.")),
        PairError::Timeout => {
            ApiError::new(axum::http::StatusCode::GATEWAY_TIMEOUT, crate::tr!("Хаб не ответил вовремя."))
        }
        PairError::Busy => ApiError::unavailable(crate::tr!("Хаб занят подключениями. Попробуйте через минуту.")),
        PairError::Version => ApiError::conflict(crate::tr!("На хабе другая версия DuoWave. Обновите оба.")),
        PairError::Checked(error) => error,
    }
}

// ── The routes: «Хабы снаружи» on this computer ──

/// An admin signed in by password, as for the connection key (`password_admin`), in this screen's words.
fn admin(caller: &Caller) -> Result<(), ApiError> {
    super::helping::password_admin(caller).map_err(|error| {
        if error.status == axum::http::StatusCode::FORBIDDEN {
            ApiError::forbidden(crate::tr!("Хабы снаружи подключает только администратор, вошедший по паролю."))
        } else {
            error
        }
    })
}

#[derive(Debug, Deserialize)]
pub struct AddDial {
    pub line: String,
}

/// `GET /api/v1/helpers/dials`.
pub async fn dials(Uses(dial): Uses<Arc<DialOut>>, caller: Caller) -> ApiResult<Vec<DialView>> {
    admin(&caller)?;
    Ok(ok(dial.list()))
}

/// What a pairing answers: the hub paired, and the whole list.
#[derive(Debug, Serialize)]
pub struct DialAdded {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dial: Option<DialView>,
    pub dials: Vec<DialView>,
}

/// `POST /api/v1/helpers/dials {line}`: the hub's line, from this computer's own panel at home.
pub async fn add(Uses(dial): Uses<Arc<DialOut>>, caller: Caller, Body(body): Body<AddDial>) -> ApiResult<DialAdded> {
    admin(&caller)?;
    caller.zone_at_least(Zone::Home)?;
    let line = DialLine::parse(&body.line).ok_or_else(|| {
        ApiError::bad_request(crate::tr!(
            "Это не строка подключения DuoWave. Возьмите её на хабе в «Устройствах», кнопка «Подключить снаружи»."
        ))
    })?;
    let id = dial.pair(&line).await?;
    let dials = dial.list();
    Ok(created(DialAdded { dial: dials.iter().find(|view| view.id == id).cloned(), dials }))
}

/// `DELETE /api/v1/helpers/dials/{id}`.
pub async fn remove(
    Uses(dial): Uses<Arc<DialOut>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Vec<DialView>> {
    admin(&caller)?;
    caller.zone_at_least(Zone::Home)?;
    dial.forget(&id, caller.actor())?;
    Ok(ok(dial.list()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_with_its_fields_in_any_order() {
        let key = ConnectionKey::new();
        let pin = [7u8; 32];
        let text = format!("duowave://dial?pin={}&key={}&host=Home-1.Example.app", hex::encode(pin), key.shown());
        let line = DialLine::parse(&format!("  {text}\n")).expect("a line");
        assert_eq!(line.host, "home-1.example.app");
        assert_eq!(line.pin, pin);
        assert_eq!(line.key.bytes(), key.bytes());
        assert_eq!(line.url(), "https://home-1.example.app");
    }

    #[test]
    fn the_hubs_own_line_reads_back() {
        let key = ConnectionKey::new();
        let pin = [9u8; 32];
        let line = DialLine::parse(&super::super::dial_in::dial_line("a.example.app", &pin, &key)).expect("a line");
        assert_eq!((line.host.as_str(), line.pin, line.key.bytes()), ("a.example.app", pin, key.bytes()));
    }

    /// The line of docs/plans/self-host-phone-spec.md's vectors, as the hub writes it and the phone reads it.
    #[test]
    fn the_line_of_the_vectors() {
        let key = ConnectionKey::from_bytes(std::array::from_fn(|i| i as u8));
        let text = format!(
            "duowave://dial?host=k3xq9m2pfa.hubs.example&pin={}&key=00041061050R3GG28A1C60T3GF",
            "33".repeat(32)
        );
        assert_eq!(super::super::dial_in::dial_line("k3xq9m2pfa.hubs.example", &[0x33; 32], &key), text);
        let line = DialLine::parse(&text).expect("a line");
        assert_eq!(
            (line.host.as_str(), line.pin, line.key.bytes()),
            ("k3xq9m2pfa.hubs.example", [0x33; 32], key.bytes())
        );
    }

    #[test]
    fn a_wrong_line_reads_as_none() {
        let key = ConnectionKey::new().shown();
        let pin = hex::encode([1u8; 32]);
        for text in [
            format!("https://dial?host=a.example.app&pin={pin}&key={key}"),
            format!("duowave://dial?host=a.example.app&pin={pin}"),
            format!("duowave://dial?host=a.example.app&pin=00&key={key}"),
            format!("duowave://dial?host=localhost&pin={pin}&key={key}"),
            format!("duowave://dial?host=a.example.app:0&pin={pin}&key={key}"),
            format!("duowave://dial?host=a.example.app&pin={pin}&key=ABC"),
        ] {
            assert_eq!(DialLine::parse(&text), None, "{text}");
        }
        let with_port = format!("duowave://dial?host=127.0.0.1:8443&pin={pin}&key={key}");
        assert_eq!(DialLine::parse(&with_port).map(|line| line.url()), Some("https://127.0.0.1:8443".to_string()));
    }
}
