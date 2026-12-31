//! The station's mode — Яндекс (relay), Шлюз (gateway), Свой (own) — the one source of truth for it. Relay and
//! gateway are different sessions with the station, so a switch between them closes the live connections and the
//! station reconnects into the new one (the session registry hears `mode.changed`). «Свой» is the gateway with
//! Yandex forbidden: no session with Yandex opens and no route step goes to it. It is an overlay — the routes stay
//! the household's preference and come back as they were on the way out of «Свой».
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;

use crate::config::UniproxyMode;
use crate::core::build::ModeGate;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::core::helpers::BY_YANDEX;
use crate::platform::http::ApiError;
use crate::settings::definitions::{
    AutoSwitch, GatewayState, ModeBy, ModeSetting, PanelMode, GATEWAY_STATE, HELPERS_CHOSEN, MODE, ROOMS, YANDEX_EAR,
};
use crate::settings::SettingsService;
use crate::speech::voice_service::Whose;
use crate::speech::VoiceService;

fn note(mode: PanelMode) -> String {
    match mode {
        PanelMode::Relay => crate::tr!(placement::speaker_answers_everything),
        PanelMode::Gateway => crate::tr!(placement::ours_first_speaker),
        PanelMode::Own => crate::tr!(placement::without_speaker_s),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeView {
    pub mode: PanelMode,
    pub note: String,
    /// Whose voice is chosen: what «Свой» warns about when it is Alice's (it cannot speak without Yandex).
    pub voice: Whose,
    /// Whose voice speaks now, after the mode: in «Свой» Alice's gives way to ours.
    pub speaking: Whose,
    /// Who chose the mode in force: a person, or the gateway itself.
    pub by: ModeBy,
    /// The gateway's own switch, while it holds: from which mode and why — it goes back by itself when the reason
    /// passes, unless a person decides first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto: Option<AutoSwitch>,
    /// «Слух Яндекса» (docs/plans/yandex-ear.md): in «Вместе» with no ear of our own, Yandex recognizes and our router
    /// answers.
    #[serde(rename = "yandexEar")]
    pub yandex_ear: bool,
}

/// Which session a connecting station gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    /// Relayed to Yandex.
    Relay,
    /// Answered by us.
    Gateway,
}

pub struct ModeService {
    settings: Arc<SettingsService>,
    events: EventBus,
    voice: Arc<VoiceService>,
    /// What may be switched to now: the registry of what works where (src/core/availability.rs) — no «Свой» on the
    /// station alone, on the station with a helper only while one is on the line and gives it hearing and voice.
    gate: Arc<dyn ModeGate>,
    mode: Mutex<PanelMode>,
    /// On a device the hub moved away from (docs/plans/self-host.md, 2.3): its stations are never answered from the
    /// home it gave away.
    moved_away: std::sync::OnceLock<MovedAway>,
}

/// Where the hub went, and the stations that answer as the usual Alice here since: those whose voice went to Yandex
/// before the move.
struct MovedAway {
    alice: std::collections::BTreeSet<String>,
}

impl ModeService {
    /// The mode UNIPROXY_MODE names, then the panel's stored choice over it (the TS `onModuleInit`). The first
    /// panel's routes kept aside by its «Свой» are a Node data format and are not read here (gateway/PORTING.md).
    /// A mode that has no way at all here — «Свой» kept in a database moved onto the station alone — becomes «Шлюз»,
    /// and the setting with it, so everything that reads the setting agrees. One only out of reach for now («Свой» on
    /// the station while its helper is not on the line yet) stays: the gateway's state decides about it.
    pub fn new(
        configured: UniproxyMode,
        settings: Arc<SettingsService>,
        events: EventBus,
        voice: Arc<VoiceService>,
        gate: Arc<dyn ModeGate>,
    ) -> ModeService {
        let mut mode = match configured {
            UniproxyMode::Gateway => PanelMode::Gateway,
            UniproxyMode::Relay => PanelMode::Relay,
        };
        if let Some(ModeSetting { mode: stored }) = settings.get(&MODE, None) {
            if stored != mode {
                tracing::info!(target: "mode", "mode: {} (from the settings)", stored.as_str());
            }
            mode = stored;
        }
        if let Some(why) = gate.absent(mode) {
            tracing::warn!(target: "mode", "mode: {} is not for this gateway, gateway instead — {why}", mode.as_str());
            mode = PanelMode::Gateway;
            let _ = settings.set(&MODE, &ModeSetting { mode }, None);
        }
        ModeService { settings, events, voice, gate, mode: Mutex::new(mode), moved_away: std::sync::OnceLock::new() }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PanelMode> {
        self.mode.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn current(&self) -> PanelMode {
        *self.lock()
    }

    pub fn view(&self) -> ModeView {
        let mode = self.current();
        let state = self.state();
        ModeView {
            mode,
            note: note(mode),
            voice: self.voice.whose(true),
            speaking: self.voice.whose(mode != PanelMode::Own),
            by: state.mode_by,
            auto: state.auto,
            yandex_ear: self.yandex_ear(),
        }
    }

    /// «Слух Яндекса»: on unless the owner turned it off.
    pub fn yandex_ear(&self) -> bool {
        self.settings.get(&YANDEX_EAR, None).unwrap_or(true)
    }

    /// Yandex was chosen to recognise what is said to a speaker («Кто распознаёт речь»: docs/plans/hub-and-devices.md,
    /// stage 5): its words are asked for even while something here could hear. Our router answers them, so without
    /// «Слух Яндекса» the choice means nothing. What is said to a computer or a phone goes on by the others.
    pub fn yandex_hears(&self) -> bool {
        let chosen = self.settings.get(&HELPERS_CHOSEN, None).unwrap_or_default();
        chosen.get("hearing").map(String::as_str) == Some(BY_YANDEX) && self.yandex_ear()
    }

    /// The panel's switch of «Слух Яндекса»: from the next request on, no reconnect.
    pub fn set_yandex_ear(&self, on: bool, actor: Option<Actor>) -> Result<ModeView, ApiError> {
        if self.yandex_ear() != on {
            self.settings.set(&YANDEX_EAR, &on, actor.clone())?;
            self.events.emit(GatewayEvent::GatewayStateChanged { what: "yandexEar".into(), actor });
            tracing::info!(target: "mode", "Yandex's ear for our brain: {}", if on { "on" } else { "off" });
        }
        Ok(self.view())
    }

    /// The gateway's state record: who chose the mode, and its own switch.
    pub fn state(&self) -> GatewayState {
        self.settings.get(&GATEWAY_STATE, None).unwrap_or_default()
    }

    fn record(&self, by: ModeBy, auto: Option<AutoSwitch>, actor: Option<Actor>) -> Result<(), ApiError> {
        let mut state = self.state();
        if state.mode_by == by && state.auto == auto {
            return Ok(());
        }
        state.mode_by = by;
        state.auto = auto;
        self.settings.set(&GATEWAY_STATE, &state, actor.clone())?;
        self.events.emit(GatewayEvent::GatewayStateChanged { what: "mode".into(), actor });
        Ok(())
    }

    /// Which session a connecting station gets: relayed to Yandex, or answered by us.
    pub fn session_kind(&self) -> SessionKind {
        self.session_kind_for(None)
    }

    /// Whether anything may go to Yandex: not in «Свой».
    pub fn yandex_allowed(&self) -> bool {
        self.current() != PanelMode::Own
    }

    /// The mode in a device's room (docs/plans/home-and-devices.md, «Комнаты»): its own when its room has one, else
    /// the home's. The computer's microphone lock holds the home at «Свой», not a speaker's room: a speaker set to
    /// «Алиса» answers as Alice even while the computer listens by its microphone (owner's hand check 01.12: the room
    /// said «Сохранено», and the character still answered).
    pub fn current_for(&self, device: Option<&str>) -> PanelMode {
        let home = self.current();
        let room = device.and_then(|device| self.settings.get(&ROOMS, None)?.remove(device)?.mode);
        room.filter(|mode| self.gate.check(*mode).is_ok()).unwrap_or(home)
    }

    /// The hub moved away to `hub`: the stations of `alice` (device tags), whose voice went to Yandex before the move,
    /// answer as the usual Alice from now on, whatever their room's mode was. Any other station is refused
    /// (`refused_after_move`): a move never sends its voice to Yandex.
    pub fn moved_away(&self, hub: &str, alice: impl IntoIterator<Item = String>) {
        let alice: std::collections::BTreeSet<String> = alice.into_iter().collect();
        let count = alice.len();
        if self.moved_away.set(MovedAway { alice }).is_ok() {
            tracing::info!(
                target: "mode",
                "mode: the hub is «{hub}» now; {count} station(s) answer here as the usual Alice, any other is refused"
            );
        }
    }

    /// On a device the hub moved away from, a station that may not answer as the usual Alice: its voice never went to
    /// Yandex («Ваш ИИ»), or this device did not know it at the move.
    pub fn refused_after_move(&self, device: &str) -> bool {
        self.moved_away.get().is_some_and(|moved| !moved.alice.contains(device))
    }

    /// The session a connecting station gets by its room's mode; on a device the hub moved away from, Yandex's.
    pub fn session_kind_for(&self, device: Option<&str>) -> SessionKind {
        if self.moved_away.get().is_some() || self.current_for(device) == PanelMode::Relay {
            SessionKind::Relay
        } else {
            SessionKind::Gateway
        }
    }

    /// Whether anything of this device's requests may go to Yandex: not in «Свой» of its room.
    pub fn yandex_allowed_for(&self, device: Option<&str>) -> bool {
        self.current_for(device) != PanelMode::Own
    }

    /// The panel's switch: `to` as the body gave it, anything but one of the three refused. A person's choice ends
    /// the gateway's own switch: no going back by itself after it.
    pub fn switch(&self, to: Option<&Value>, actor: Option<Actor>) -> Result<ModeView, ApiError> {
        let Some(to) = to.and_then(Value::as_str).and_then(PanelMode::parse) else {
            return Err(ApiError::bad_request(crate::tr!(placement::mode_relay_gateway)));
        };
        if to != PanelMode::Own && self.locked() {
            return Err(ApiError::conflict(super::input::ONLY_OWN));
        }
        self.gate.check(to).map_err(ApiError::conflict)?;
        self.change(to, actor.clone(), None)?;
        self.record(ModeBy::Person, None, actor)?;
        Ok(self.view())
    }

    /// The computer's microphone is chosen (src/talk/input.rs): «Своё» under a lock — every way out of it is refused,
    /// the panel's switch and a station's emergency words alike.
    pub fn locked(&self) -> bool {
        super::input::on_computer(&self.settings)
    }

    /// Whether a mode has a way here now: what the way back from the microphone asks before it returns one.
    pub fn possible(&self, mode: PanelMode) -> bool {
        self.gate.check(mode).is_ok()
    }

    /// Whether a room may take this mode now, and why not: the same way as the home's switch.
    pub fn possible_now(&self, mode: PanelMode) -> Result<(), String> {
        self.gate.check(mode)
    }

    /// «Своё» for the microphone, when the mode in force is another (the start, a setting written past the switch).
    pub fn hold_own(&self) -> Result<(), ApiError> {
        self.gate.check(PanelMode::Own).map_err(ApiError::conflict)?;
        self.change(PanelMode::Own, None, None)?;
        self.record(ModeBy::Person, None, None)
    }

    /// «Остаться»: the mode in force becomes the person's choice; the gateway will not switch back by itself.
    pub fn keep(&self, actor: Option<Actor>) -> Result<ModeView, ApiError> {
        self.record(ModeBy::Person, None, actor)?;
        Ok(self.view())
    }

    /// The gateway leaves a mode by itself (its helper went): to `to`, kept as its own switch, with why.
    /// Nothing happens when the mode is not `from` any more.
    pub fn leave_by_itself(&self, from: PanelMode, to: PanelMode, reason: &str) -> Result<bool, ApiError> {
        if self.current() != from || (to != PanelMode::Own && self.locked()) {
            return Ok(false);
        }
        self.gate.check(to).map_err(ApiError::conflict)?;
        self.change(to, Some(Actor::from(&crate::core::identity::principal::system())), Some(reason.to_string()))?;
        let auto = AutoSwitch { from, to, reason: reason.to_string(), at: crate::utils::time::now_iso() };
        self.record(ModeBy::Auto, Some(auto), None)?;
        Ok(true)
    }

    /// The reason passed (the helper is back): the mode the gateway left by itself comes back — only while that
    /// switch still holds, a person's choice since is never undone.
    pub fn return_by_itself(&self, reason: &str) -> Result<bool, ApiError> {
        let state = self.state();
        let Some(auto) = state.auto.filter(|_| state.mode_by == ModeBy::Auto) else { return Ok(false) };
        if self.current() != auto.to || self.gate.check(auto.from).is_err() {
            return Ok(false);
        }
        self.change(
            auto.from,
            Some(Actor::from(&crate::core::identity::principal::system())),
            Some(reason.to_string()),
        )?;
        self.record(ModeBy::Person, None, None)?;
        Ok(true)
    }

    fn change(&self, to: PanelMode, actor: Option<Actor>, auto: Option<String>) -> Result<(), ApiError> {
        let from = {
            let mut mode = self.lock();
            let from = *mode;
            if to == from {
                return Ok(());
            }
            *mode = to;
            from
        };
        self.settings.set(&MODE, &ModeSetting { mode: to }, actor.clone())?;
        let why = auto.as_deref().map(|why| format!(" by itself: {why}")).unwrap_or_default();
        self.events.emit(GatewayEvent::ModeChanged { from: from.as_str().into(), to: to.as_str().into(), actor, auto });
        tracing::info!(target: "mode", "mode: {} → {}{why}; the station reconnects into it", from.as_str(), to.as_str());
        Ok(())
    }
}

/// The mode for the requests' journal, health and the connectors: the panel's mode now.
impl ModeSource for ModeService {
    fn current(&self) -> PanelMode {
        ModeService::current(self)
    }

    fn yandex_ear(&self) -> Option<bool> {
        Some(ModeService::yandex_ear(self))
    }
}

/// The mode as a request starts in it, and as /health and the connectors read it: the ModeService's, or `StoredMode`.
pub trait ModeSource: Send + Sync {
    /// The panel's mode now: relay, gateway, own.
    fn current(&self) -> PanelMode;
    /// «Слух Яндекса» (docs/plans/yandex-ear.md), where the source knows it.
    fn yandex_ear(&self) -> Option<bool> {
        None
    }
}

/// The mode as the gateway keeps it: the panel's choice (the `gateway_mode` setting), else UNIPROXY_MODE — what the
/// ModeService reads at its start.
pub struct StoredMode {
    settings: Arc<SettingsService>,
    configured: PanelMode,
}

impl StoredMode {
    pub fn new(settings: Arc<SettingsService>, configured: UniproxyMode) -> StoredMode {
        let configured = match configured {
            UniproxyMode::Gateway => PanelMode::Gateway,
            UniproxyMode::Relay => PanelMode::Relay,
        };
        StoredMode { settings, configured }
    }
}

impl ModeSource for StoredMode {
    fn current(&self) -> PanelMode {
        self.settings.get(&MODE, None).map(|stored| stored.mode).unwrap_or(self.configured)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::config::{Config, Env, TtsProvider};
    use crate::core::build::Profile;
    use crate::storage::Db;
    use serde_json::json;

    fn build(provider: &str, own: bool) -> (ModeService, Arc<VoiceService>, EventBus) {
        let mut pairs = vec![("TTS_PROVIDER", provider), ("UNIPROXY_MODE", "gateway")];
        if own {
            pairs.push(("TTS_OWN_URL", "http://127.0.0.1:8091/v1"));
        }
        let config = Config::load(&Env::from_pairs(pairs)).unwrap();
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), events.clone()));
        let voice = Arc::new(VoiceService::new(&config.gateway, events.clone()));
        (
            ModeService::new(
                config.gateway.mode,
                settings,
                events.clone(),
                voice.clone(),
                Arc::new(Profile { station: false }),
            ),
            voice,
            events,
        )
    }

    /// A device the hub moved away from: a station whose voice went to Yandex before the move is the usual Alice,
    /// whatever its room's mode is now; one in «Ваш ИИ» then, or one the device did not know, is refused.
    #[test]
    fn a_hub_that_moved_away_gives_only_its_yandex_stations_to_yandex() {
        let (modes, _voice, _events) = build("yandex", true);
        let mut rooms = BTreeMap::new();
        rooms.insert(
            "bedroom".to_string(),
            crate::settings::definitions::RoomSetting { mode: Some(PanelMode::Own), ..Default::default() },
        );
        modes.settings.set(&ROOMS, &rooms, None).unwrap();
        assert_eq!(modes.session_kind_for(Some("kitchen")), SessionKind::Gateway);
        assert!(!modes.refused_after_move("kitchen"), "the hub is here");
        modes.moved_away("Сервер", ["kitchen".to_string()]);
        assert_eq!(modes.session_kind_for(Some("kitchen")), SessionKind::Relay);
        assert!(!modes.refused_after_move("kitchen"));
        assert!(modes.refused_after_move("bedroom"), "«Ваш ИИ» before the move");
        assert!(modes.refused_after_move("hall"), "a station it did not know");
        assert_eq!(modes.current(), PanelMode::Gateway, "the computer's own mode stays as it was");
    }

    #[test]
    fn a_rooms_own_mode_counts_for_its_station_only() {
        let (modes, _voice, _events) = build("yandex", true);
        let mut rooms = BTreeMap::new();
        rooms.insert(
            "nursery".to_string(),
            crate::settings::definitions::RoomSetting { mode: Some(PanelMode::Relay), ..Default::default() },
        );
        modes.settings.set(&ROOMS, &rooms, None).unwrap();
        assert_eq!(modes.current_for(Some("nursery")), PanelMode::Relay, "«Алиса» in the nursery");
        assert_eq!(modes.session_kind_for(Some("nursery")), SessionKind::Relay);
        assert_eq!(modes.current_for(Some("kitchen")), PanelMode::Gateway, "the home's elsewhere");
        assert_eq!(modes.current_for(None), PanelMode::Gateway);
        assert!(modes.yandex_allowed_for(Some("nursery")) && modes.yandex_allowed_for(Some("kitchen")));
    }

    #[test]
    fn a_rooms_own_mode_counts_under_the_microphone_lock() {
        let (modes, _voice, _events) = build("yandex", true);
        super::super::input::choose(&modes, &modes.settings, false, Some(&serde_json::json!("computer")), None)
            .unwrap();
        assert!(modes.locked());
        let mut rooms = BTreeMap::new();
        rooms.insert(
            "nursery".to_string(),
            crate::settings::definitions::RoomSetting { mode: Some(PanelMode::Relay), ..Default::default() },
        );
        modes.settings.set(&ROOMS, &rooms, None).unwrap();
        assert_eq!(modes.session_kind_for(Some("nursery")), SessionKind::Relay, "the speaker's room is «Алиса»");
        assert_eq!(modes.current_for(Some("kitchen")), PanelMode::Own, "elsewhere the home's «Свой»");
        assert_eq!(modes.current_for(None), PanelMode::Own, "the computer's microphone keeps «Свой»");
    }

    #[tokio::test]
    async fn takes_svoi_as_the_gateway_without_yandex_no_session_with_it_and_our_voice_for_alices() {
        let (modes, voice, events) = build("yandex", true);
        let mut changes = events.subscribe();
        assert!(modes.yandex_allowed());
        assert_eq!(voice.provider(modes.yandex_allowed()), TtsProvider::Yandex);

        let view = modes.switch(Some(&json!("own")), None).unwrap();
        assert_eq!(serde_json::to_value(&view).unwrap()["mode"], "own");
        assert_eq!((view.voice, view.speaking), (Whose::Yandex, Whose::Own));
        assert_eq!(modes.session_kind(), SessionKind::Gateway);
        assert!(!modes.yandex_allowed());
        assert_eq!(voice.provider(modes.yandex_allowed()), TtsProvider::Mixed);
        assert!(!voice.markup(modes.yandex_allowed()));
        let mut seen = Vec::new();
        while let Ok(event) = changes.try_recv() {
            if let GatewayEvent::ModeChanged { from, to, .. } = &*event {
                seen.push(format!("{from}→{to}"));
            }
        }
        assert_eq!(seen, vec!["gateway→own"]);
    }

    #[test]
    fn goes_silent_rather_than_pretend_when_svoi_has_no_voice_of_ours() {
        let (modes, voice, _) = build("yandex", false);
        modes.switch(Some(&json!("own")), None).unwrap();
        assert_eq!(voice.provider(modes.yandex_allowed()), TtsProvider::None);
    }

    #[test]
    fn yandexs_ear_is_on_until_the_owner_turns_it_off() {
        let (modes, _, _) = build("yandex", false);
        assert!(modes.yandex_ear());
        assert!(modes.view().yandex_ear);
        let off = modes.set_yandex_ear(false, None).unwrap();
        assert!(!off.yandex_ear && !modes.yandex_ear());
        assert_eq!(serde_json::to_value(&off).unwrap()["yandexEar"], false);
        assert_eq!(ModeSource::yandex_ear(&modes), Some(false));
        assert!(modes.set_yandex_ear(true, None).unwrap().yandex_ear);
    }

    #[test]
    fn yandex_chosen_for_the_hearing_hears_only_with_her_ear_on() {
        let (modes, _, _) = build("yandex", false);
        assert!(modes.yandex_ear() && !modes.yandex_hears(), "her ear is on, and nobody chose her");
        let chosen = std::collections::BTreeMap::from([("hearing".to_string(), BY_YANDEX.to_string())]);
        modes.settings.set(&HELPERS_CHOSEN, &chosen, None).unwrap();
        assert!(modes.yandex_hears());
        modes.set_yandex_ear(false, None).unwrap();
        assert!(!modes.yandex_hears(), "our router would not hear her words");
    }

    #[test]
    fn refuses_what_is_not_a_mode_the_object_prototypes_names_included() {
        let (modes, _, _) = build("yandex", true);
        for wrong in [json!("constructor"), json!("__proto__"), json!(1), Value::Null] {
            let error = modes.switch(Some(&wrong), None).unwrap_err();
            assert_eq!((error.status.as_u16(), error.message.as_str()), (400, "mode: relay, gateway или own"));
        }
        assert!(modes.switch(None, None).is_err());
    }

    #[test]
    fn keeps_the_panels_choice_across_a_restart() {
        // The TS spec's last case gave back the first panel's routes kept aside by its «Свой»: a Node data format,
        // not read by the Rust gateway (PORTING.md). What is left of it: the stored mode wins over UNIPROXY_MODE.
        let config = Config::load(&Env::from_pairs([("UNIPROXY_MODE", "relay")])).unwrap();
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), events.clone()));
        settings.set(&MODE, &ModeSetting { mode: PanelMode::Own }, None).unwrap();
        let voice = Arc::new(VoiceService::new(&config.gateway, events.clone()));
        let modes =
            ModeService::new(config.gateway.mode, settings, events, voice, Arc::new(Profile { station: false }));
        assert_eq!(modes.current(), PanelMode::Own);
        assert_eq!(ModeSource::current(&modes), PanelMode::Own);
    }

    /// The station with a helper: «Свой» only while the helper is on the line.
    struct Server(std::sync::atomic::AtomicBool);

    impl ModeGate for Server {
        fn check(&self, mode: PanelMode) -> Result<(), String> {
            if mode == PanelMode::Own && !self.0.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("«Ваш ИИ» сейчас не включить: Турбо не на связи.".into());
            }
            Ok(())
        }
        fn absent(&self, _mode: PanelMode) -> Option<String> {
            None
        }
    }

    fn with_server() -> (ModeService, Arc<Server>, Arc<SettingsService>) {
        let config = Config::load(&Env::from_pairs([("UNIPROXY_MODE", "gateway")])).unwrap();
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(Arc::new(Db::memory()), events.clone()));
        let voice = Arc::new(VoiceService::new(&config.gateway, events.clone()));
        let server = Arc::new(Server(std::sync::atomic::AtomicBool::new(true)));
        let modes = ModeService::new(config.gateway.mode, settings.clone(), events, voice, server.clone());
        (modes, server, settings)
    }

    #[test]
    fn leaves_svoi_by_itself_when_the_server_goes_and_comes_back_only_if_nobody_chose_since() {
        let (modes, server, settings) = with_server();
        modes.switch(Some(&json!("own")), None).unwrap();
        server.0.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(modes.leave_by_itself(PanelMode::Own, PanelMode::Gateway, "Турбо не на связи").unwrap());
        let view = modes.view();
        assert_eq!((view.mode, view.by), (PanelMode::Gateway, ModeBy::Auto));
        assert_eq!(
            view.auto.as_ref().map(|auto| (auto.from, auto.reason.as_str())),
            Some((PanelMode::Own, "Турбо не на связи"))
        );
        assert_eq!(settings.get(&GATEWAY_STATE, None).unwrap().mode_by, ModeBy::Auto, "kept in the database");
        assert!(!modes.return_by_itself("Турбо снова на связи").unwrap(), "not while the helper is away");
        server.0.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(modes.return_by_itself("Турбо снова на связи").unwrap());
        assert_eq!((modes.current(), modes.view().by, modes.view().auto), (PanelMode::Own, ModeBy::Person, None));

        // A person decides while it holds: the choice stays.
        server.0.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(modes.leave_by_itself(PanelMode::Own, PanelMode::Gateway, "Турбо не на связи").unwrap());
        modes.switch(Some(&json!("relay")), None).unwrap();
        server.0.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(!modes.return_by_itself("Турбо снова на связи").unwrap());
        assert_eq!(modes.current(), PanelMode::Relay);

        // «Остаться в «Шлюзе»»: the same, without switching.
        modes.switch(Some(&json!("own")), None).unwrap();
        assert!(modes.leave_by_itself(PanelMode::Own, PanelMode::Gateway, "Турбо не на связи").unwrap());
        modes.keep(None).unwrap();
        assert!(!modes.return_by_itself("Турбо снова на связи").unwrap());
        assert_eq!((modes.current(), modes.view().by), (PanelMode::Gateway, ModeBy::Person));
        assert!(!modes.leave_by_itself(PanelMode::Own, PanelMode::Gateway, "x").unwrap(), "not in «Свой»: nothing");
    }
}
