//! Our implementations of Alice's capabilities and the router that picks, per request, ours, Yandex's or "not
//! yet". One instance for the whole gateway: per-device state lives in the skills, keyed by device.
//!
//! The `.ts` files named here are the Node gateway's, removed from the tree: git tag `node-gateway-last`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use chrono::{DateTime, Utc};
use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use super::callbacks::OUR_CALLBACK_PREFIX;
use super::capabilities::{CapabilityName, Intent};
use super::js;
use super::lookups::news_skill::{FeedSource, NewsFeed, NewsSkill};
use super::lookups::weather_skill::{PlaceSource, WeatherSkill};
use super::media::app_playback::{AppPlayState, AppPlayback, ANY_DEVICE, APP_ACTIONS};
use super::media::favorites::Favorites;
use super::media::media_skills::{MediaControl, MusicSkill, RadioSkill, TalesSkill};
use super::media::playback::{PlaybackWatch, RETRY_CALLBACK};
use super::media::player::{MediaPlayer, PlayState, PlayerEvent, MEDIA_CALLBACK, MEDIA_PLAY_ID, STACK_GET_NEXT};
use super::media::sources::{FolderLibrary, MediaSources, StaticRadioCatalog};
use super::own::alarms_skill::AlarmsSkill;
use super::own::bluetooth_skill::BluetoothSkill;
use super::own::calls_skill::{CallsAccess, CallsSkill, HubAccess, MessengerAccess, NoCalls};
use super::own::clock_skill::ClockSkill;
use super::own::do_not_disturb_skill::DoNotDisturbSkill;
use super::own::games_skill::{GameHost, GamesSkill, ModelOn};
use super::own::led_skill::LedSkill;
use super::own::playback_skill::{PlaybackSkill, PlayerControl};
use super::own::reminders_skill::{RemindersSkill, Speaker};
use super::own::timers_skill::{TimerView, TimersSkill};
use super::own::volume_skill::VolumeSkill;
use super::player_memory::{ContentSource, PlayerMemory};
use super::router::{RouteInput, Router};
use super::routes::{serialize_routes, RouteTable};
use super::skill::{Outcome, OwnSkill, PhraseStream};
use super::skill_stats::SkillStats;
use super::smart_home::home_assistant::HomeAssistantProvider;
use super::smart_home::provider::SmartHomeProvider;
use super::smart_home::smart_home_skill::{ProviderSource, SmartHomeSkill};
use super::tools;
use crate::config::{HomeAssistantConfig, SkillsConfig};
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::dialog::llm::ToolCall;
use crate::ear::state::{DeviceState, PlayerState};
use crate::platform::http::ApiError;
use crate::settings::definitions::ROUTES;
use crate::settings::SettingsService;
use crate::storage::{Db, StateStore};
use crate::utils::time::now_ms;

/// What the skills need of the dialog (src/dialog/dialog.service.ts): whether a model answers, a game
/// hosted.
pub trait DialogAccess: Send + Sync {
    /// Whether a model answers now: the panel may switch it off and on without a restart.
    fn enabled(&self) -> bool;
    /// A conversation in a role (a game host): its own prompt and its own history under `key`; `fresh` forgets the
    /// history first.
    fn roleplay(
        &self,
        key: String,
        system: String,
        text: String,
        cancel: CancellationToken,
        fresh: bool,
    ) -> PhraseStream;
}

/// The calls module as the skills reach it; `CallsLinks::none()` where there is none (the station's build).
#[derive(Clone)]
pub struct CallsLinks {
    pub hub: Arc<dyn HubAccess>,
    pub calls: Arc<dyn CallsAccess>,
    pub messenger: Arc<dyn MessengerAccess>,
}

impl CallsLinks {
    pub fn none() -> CallsLinks {
        let none = Arc::new(NoCalls);
        CallsLinks { hub: none.clone(), calls: none.clone(), messenger: none }
    }
}

/// What the panel sets up for the skills (src/connectors, through src/links): read on every request, so a change
/// applies at once.
pub trait SkillConnectors: Send + Sync {
    /// The news feeds switched on.
    fn news_feeds(&self) -> Vec<NewsFeed>;
    /// The weather's usual place; None: the city of the station's time zone.
    fn weather_place(&self) -> Option<String>;
    /// Home Assistant, when it is set up and on.
    fn home_assistant(&self) -> Option<HomeAssistantConfig>;
}

/// Nothing set up: no feeds, no smart home, the weather by the time zone.
pub struct NoConnectors;

impl SkillConnectors for NoConnectors {
    fn news_feeds(&self) -> Vec<NewsFeed> {
        Vec::new()
    }

    fn weather_place(&self) -> Option<String> {
        None
    }

    fn home_assistant(&self) -> Option<HomeAssistantConfig> {
        None
    }
}

/// What the service is built from.
pub struct SkillsDeps {
    pub config: SkillsConfig,
    /// TTS_MARKUP: sounds in a game's speech.
    pub tts_markup: bool,
    pub db: Arc<Db>,
    pub settings: Arc<SettingsService>,
    pub events: EventBus,
    pub dialog: Arc<dyn DialogAccess>,
    pub calls: CallsLinks,
    /// The news feeds, the weather's place and Home Assistant, as the panel sets them up.
    pub connectors: Arc<dyn SkillConnectors>,
}

/// Takes a callback of one of our commands (our player's on_started, …): the device, the callback's name and its
/// payload; its outcome, if any, is the response.
pub type CallbackHandler =
    Arc<dyn Fn(String, String, Map<String, Value>) -> BoxFuture<'static, Option<Outcome>> + Send + Sync>;

/// The routes as the gateway uses them now, and whether nobody has changed the default yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutesSetting {
    pub routes: BTreeMap<CapabilityName, String>,
    pub is_default: bool,
}

/// The routes after a replacement; problems mean nothing was applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoutesUpdate {
    pub routes: BTreeMap<CapabilityName, String>,
    pub problems: Vec<String>,
}

/// The station's player has nothing to stop: idle, stopped or absent. Bluetooth from a phone does not show here; a
/// state we do not know counts as playing.
fn quiet(state: &DeviceState) -> bool {
    state.player.as_ref().is_none_or(|player| matches!(player.state, PlayerState::Idle | PlayerState::Stopped))
}

fn with_param(intent: &Intent, key: &str, value: Value) -> Intent {
    let mut changed = intent.clone();
    changed.params.insert(key.into(), value);
    changed
}

/// Where a station is, as its last request said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceContext {
    pub timezone: Option<String>,
    /// Where it fetches our /media: `http://<the host it connects to>/media`.
    pub media_base_url: Option<String>,
}

/// The buttons of a device's player (`SkillsService::press`).
pub const BUTTONS: &[&str] = &["pause", "resume", "next", "previous", "stop", "replay", "like", "dislike"];

/// What a button pressed on a device's player did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pressed {
    /// The commands the device got.
    pub commands: usize,
    /// What its own assistant plays: the words the button was said to it as («пауза»).
    pub said: Option<&'static str>,
    /// What there is to say of it, for people: a like kept, an app that did not answer.
    pub words: Option<String>,
}

pub struct SkillsService {
    pub config: SkillsConfig,
    pub router: Arc<Router>,
    pub stats: Arc<SkillStats>,
    pub playback: Arc<PlaybackSkill>,
    pub timers: Arc<TimersSkill>,
    pub alarms: Arc<AlarmsSkill>,
    pub player: Arc<MediaPlayer>,
    /// What the station says of what our player plays: the request's journal, the plugins, the gateway's way for a
    /// silent stream (media/playback.rs).
    pub player_watch: Arc<PlaybackWatch>,
    /// The computer's own player (media/here.rs): the device `computer` of our player, played by the DuoWave app.
    pub here: Arc<super::media::here::HerePlayer>,
    /// Where the radio, the music and the tales come from: ours, and the plugins' (src/plugins).
    pub media_sources: Arc<MediaSources>,
    /// Next, previous, continue and likes of what our player plays.
    media: Arc<MediaControl>,
    /// What an app plays on a station by itself (AirPlay): its player takes the voice commands while it plays.
    pub app_playback: Arc<AppPlayback>,
    pub reminders: Arc<RemindersSkill>,
    /// «через 10 минут выключи свет»: the person's words done later (skills/own/later_skill.rs).
    pub later: Arc<crate::skills::own::later_skill::LaterSkill>,
    /// Whether the station's player played before a break: its request to continue after reconnecting goes on only
    /// then.
    pub player_memory: Arc<PlayerMemory>,
    /// What Yandex plays, live: its tracks from its answers, its player's starts and stops (skills/yandex_now.rs).
    pub yandex_now: Arc<super::yandex_now::YandexNow>,
    pub led: Arc<LedSkill>,
    pub calls: Arc<CallsSkill>,
    pub weather: Arc<WeatherSkill>,
    settings: Arc<SettingsService>,
    events: EventBus,
    /// Whether the stored routes are still the ones the env seeded.
    routes_default: AtomicBool,
    callbacks: RwLock<Vec<(String, CallbackHandler)>>,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// How things are said without a request, once the station link gives it: the reminders, the calls, the
    /// plugins.
    speaker: RwLock<Option<Arc<dyn Speaker>>>,
    /// The station's state as its last request carried it — its player, its timers — with when (unix ms): the
    /// panel's widgets between requests (docs/plans/desk.md, stage 2).
    device_states: Mutex<HashMap<String, (DeviceState, u64)>>,
    /// Where the station is, as its last request said: its time zone, where it fetches our /media — for a phrase of
    /// it that Thinking answers, which hears no request of its own (docs/plans/thinking.md, «The station behind the
    /// door»).
    device_contexts: Mutex<HashMap<String, DeviceContext>>,
    /// The station's own radio we stopped from the panel (player_pause and clear_queue), per device, and when: its
    /// queue is gone with the station, so the panel's «продолжить» is answered in words until something plays there.
    radio_stopped: Mutex<HashMap<String, u64>>,
}

/// The panel's «продолжить» for the station's own radio after we stopped it: its player_continue brings nothing back
/// once the queue is cleared (live 03.11, `yandex_content`) — the words that do.
fn station_radio_stopped() -> String {
    crate::tr!(services::speaker_s_radio)
}

/// What plays on a station, for the panel's widget: our player's item, else what the station said it plays.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// `own` — our player, `station` — the station's own (Yandex's), `app` — an app that plays by itself, `none`.
    pub source: &'static str,
    /// `playing`, `paused`, `stopped`, `idle`.
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    /// FmRadio, Track, FairyTale…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Where in the item it is now, ms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    /// Unix ms when it started playing (a radio's «играет 44 минуты»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

impl SkillsService {
    /// Every skill, the router and its interceptors; the routes seeded and loaded from the database.
    pub fn new(deps: SkillsDeps) -> Arc<SkillsService> {
        let SkillsDeps { config, tts_markup, db, settings, events, dialog, calls, connectors } = deps;
        let content = std::path::absolute(&config.content_dir).unwrap_or_else(|_| config.content_dir.clone());
        let player = Arc::new(MediaPlayer::new());
        let player_watch = PlaybackWatch::new(player.clone());
        let here = super::media::here::HerePlayer::new(player_watch.clone(), player.clone(), Some(events.clone()));
        // Every source of media, ours first; the plugins' join as they are switched on (src/plugins).
        let media_sources = MediaSources::new(vec![
            Arc::new(StaticRadioCatalog::new(content.join("radio.json"))),
            Arc::new(FolderLibrary::new(content.clone(), "music", "Track")),
            Arc::new(FolderLibrary::new(content.clone(), "tales", "FairyTale")),
        ]);
        // The model may come and go with the panel's choice: the skills ask whether it answers on every request.
        let model_on: ModelOn = {
            let dialog = dialog.clone();
            Arc::new(move || dialog.enabled())
        };
        let favorites = Arc::new(Favorites::new(StateStore::open(db.clone(), "favorites")));
        let mut skills: Vec<Arc<dyn OwnSkill>> = vec![
            Arc::new(RadioSkill::new(media_sources.clone(), player.clone())),
            Arc::new(MusicSkill::new(media_sources.clone(), player.clone(), Some(favorites.clone()))),
            Arc::new(TalesSkill::new(media_sources.clone(), player.clone())),
        ];
        let media = Arc::new(MediaControl::new(player.clone(), Some(favorites)));
        let playback = Arc::new(PlaybackSkill::new());
        playback.attach_player(media.clone() as Arc<dyn PlayerControl>);
        let app_playback = Arc::new(AppPlayback::new());
        playback.attach_apps(app_playback.clone());

        // Quality: lookups, the smart home, games, reminders, the light.
        let reminders = Arc::new(RemindersSkill::new(StateStore::open(db.clone(), "reminders")));
        let later =
            Arc::new(crate::skills::own::later_skill::LaterSkill::new(StateStore::open(db.clone(), "later_commands")));
        let led = Arc::new(LedSkill::new(content.join("animations")));
        // The panel's feeds, place and Home Assistant, read on every request.
        let place: PlaceSource = {
            let connectors = connectors.clone();
            Arc::new(move || connectors.weather_place())
        };
        let weather = Arc::new(WeatherSkill::new(config.weather.clone(), None).with_place(place));
        let feeds: FeedSource = {
            let connectors = connectors.clone();
            Arc::new(move || connectors.news_feeds())
        };
        let home: ProviderSource = Arc::new(move || {
            connectors.home_assistant().map(|home| {
                Arc::new(HomeAssistantProvider::new(&home.url, &home.token, None, None)) as Arc<dyn SmartHomeProvider>
            })
        });
        let host: GameHost = {
            let dialog = dialog.clone();
            Arc::new(move |key, system, text, cancel, fresh| dialog.roleplay(key, system, text, cancel, fresh))
        };
        skills.push(weather.clone());
        skills.push(Arc::new(NewsSkill::live(feeds, None)));
        skills.push(Arc::new(SmartHomeSkill::live(home)));
        skills.push(Arc::new(GamesSkill::new(Some(host), tts_markup, Some(model_on))));
        skills.push(reminders.clone());
        skills.push(later.clone());
        skills.push(led.clone());
        let calls = CallsSkill::new(calls.hub, calls.calls, calls.messenger);
        skills.push(calls.clone());
        let player_memory = Arc::new(PlayerMemory::new(StateStore::open(db.clone(), "player")));
        let timers = Arc::new(TimersSkill::new(StateStore::open(db.clone(), "timers")).with_events(events.clone()));
        let alarms = Arc::new(AlarmsSkill::new(StateStore::open(db, "alarms")));
        skills.push(Arc::new(VolumeSkill));
        skills.push(playback.clone());
        skills.push(Arc::new(BluetoothSkill));
        skills.push(Arc::new(ClockSkill));
        skills.push(timers.clone());
        skills.push(alarms.clone());
        skills.push(Arc::new(DoNotDisturbSkill));
        let router = Arc::new(Router::new(RouteTable::parse(&config.route_default, &config.routes), skills));

        let service = Arc::new(SkillsService {
            config,
            router,
            stats: Arc::new(SkillStats::new()),
            playback,
            timers,
            alarms,
            player,
            player_watch,
            here,
            media_sources,
            media,
            app_playback,
            reminders,
            later,
            player_memory,
            yandex_now: Arc::new(super::yandex_now::YandexNow::new()),
            led,
            calls,
            weather,
            settings,
            events,
            routes_default: AtomicBool::new(true),
            callbacks: RwLock::new(Vec::new()),
            tasks: Mutex::new(Vec::new()),
            speaker: RwLock::new(None),
            device_states: Mutex::new(HashMap::new()),
            device_contexts: Mutex::new(HashMap::new()),
            radio_stopped: Mutex::new(HashMap::new()),
        });
        service.intercept();
        let watch = service.player_watch.clone();
        service.on_callback(
            "media_",
            Arc::new(move |device, name, payload| {
                // Our retry of an item the station kept silent on: the item anew, through the gateway's way.
                if name == format!("{MEDIA_CALLBACK}{RETRY_CALLBACK}") {
                    let play_id = js::string_or_empty(payload.get(MEDIA_PLAY_ID));
                    let again = watch.retried(&device, &play_id);
                    return Box::pin(async move { again.map(Outcome::commands) });
                }
                let event = name.strip_prefix(&format!("{MEDIA_CALLBACK}on_")).and_then(PlayerEvent::parse);
                let play_id = js::string_or_empty(payload.get("play_id"));
                let next = event.and_then(|event| watch.heard(&device, event, &play_id));
                Box::pin(async move { next.map(Outcome::commands) })
            }),
        );
        service.init_routes();
        service
    }

    fn intercept(&self) {
        let apps = self.app_playback.clone();
        self.router.intercept(Box::new(move |intent, input| app_content(&apps, intent, input)));
        let (timers, alarms, calls) = (self.timers.clone(), self.alarms.clone(), self.calls.clone());
        self.router.intercept(Box::new(move |intent, input| while_ringing(&timers, &alarms, &calls, intent, input)));
        let memory = self.player_memory.clone();
        self.router.intercept(Box::new(move |intent, input| yandex_content(&memory, intent, input)));
        let media = self.media.clone();
        self.router.intercept(Box::new(move |intent, input| our_content(&media, intent, input)));
        let player = self.player.clone();
        self.router.intercept(Box::new(move |intent, input| our_track_named(&player, intent, input)));
    }

    /// Routes live in the database: the panel's changes survive restarts. A fresh gateway seeds them from
    /// ROUTES/ROUTE_DEFAULT — after that the database wins and the env only names the default for resets.
    fn init_routes(&self) {
        if let Err(error) = self.settings.seed(&ROUTES, &self.router.routes().describe_by_name()) {
            tracing::warn!(target: "skills", "routes not seeded: {}", error.message);
        }
        self.load_routes();
        let routes = self.router.routes();
        for problem in &routes.problems {
            tracing::warn!(target: "skills", "{problem}");
        }
        let chat: Vec<&str> = routes.route(CapabilityName::Chat).iter().map(|step| step.as_str()).collect();
        let exceptions: Vec<String> = routes
            .describe()
            .into_iter()
            .filter(|(_, route)| *route != chat.join(","))
            .map(|(name, route)| format!("{name}={route}"))
            .collect();
        tracing::info!(
            target: "skills",
            "routes{}: {}{}",
            if self.routes_default.load(Ordering::SeqCst) { " (default)" } else { "" },
            self.config.route_default,
            if exceptions.is_empty() { String::new() } else { format!("; {}", exceptions.join(", ")) }
        );
    }

    /// The reminders' and the computer's timers' schedulers and the routes' listener: whoever writes the routes (the
    /// panel, the mode's one-time give-back, a future scenario), they apply at once. Inside the runtime.
    pub fn start(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let listener = self.events.on("skills.routes", move |event| {
            if let GatewayEvent::SettingsChanged { key, user_id: None, .. } = event.as_ref() {
                if key == ROUTES.key {
                    if let Some(me) = me.upgrade() {
                        me.load_routes();
                    }
                }
            }
        });
        let reminders = self.reminders.start();
        let later = self.later.start();
        let timers = self.timers.start();
        self.tasks.lock().unwrap().extend([listener, reminders, later, timers]);
    }

    /// The tasks stop: at shutdown.
    pub fn shutdown(&self) {
        self.reminders.stop();
        self.later.stop();
        self.timers.stop();
        for task in self.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
    }

    /// The stored routes into the router; a stored map with problems is reported and left out.
    fn load_routes(&self) {
        let Some(stored) = self.settings.entry(&ROUTES) else { return };
        self.routes_default.store(stored.is_default, Ordering::SeqCst);
        let table = RouteTable::parse(&self.config.route_default, &serialize_routes(&stored.value));
        if !table.problems.is_empty() {
            for problem in &table.problems {
                tracing::warn!(target: "skills", "stored routes: {problem}");
            }
        } else if !stored.is_default {
            self.router.replace_routes(table);
        }
    }

    /// The routes as the gateway uses them now, and whether nobody has changed the default yet.
    pub fn routes_setting(&self) -> RoutesSetting {
        let stored = self.settings.entry(&ROUTES);
        RoutesSetting {
            routes: self.router.routes().describe(),
            is_default: stored.map(|stored| stored.is_default).unwrap_or(true),
        }
    }

    /// Rewrites the routes the gateway uses from now on and keeps them in the database — no restart. The map is
    /// whole (what is not in it goes back to ROUTE_DEFAULT); problems mean nothing was applied. A panel's value that
    /// is not a string is written as JavaScript would (`js::string_of`) before it comes here.
    pub fn replace_routes(
        &self,
        routes: &BTreeMap<String, String>,
        actor: Option<Actor>,
    ) -> Result<RoutesUpdate, ApiError> {
        let table = RouteTable::parse(&self.config.route_default, &serialize_routes(routes));
        if !table.problems.is_empty() {
            return Ok(RoutesUpdate { routes: self.router.routes().describe(), problems: table.problems });
        }
        let described = table.describe();
        let by_name = table.describe_by_name();
        self.router.replace_routes(table);
        self.routes_default.store(false, Ordering::SeqCst);
        self.settings.set(&ROUTES, &by_name, actor.clone())?;
        self.events.emit(GatewayEvent::RoutesChanged { routes: by_name, actor });
        tracing::info!(target: "skills", "routes: replaced from the panel, {} capabilities", described.len());
        Ok(RoutesUpdate { routes: described, problems: Vec::new() })
    }

    /// The station's state its request carried: kept for the panel; a new player item or other timers tell the
    /// panel's widgets to read again.
    pub fn note_device_state(&self, device: &str, state: Option<&DeviceState>, now: u64) {
        let Some(state) = state else { return };
        // Something plays there again: the radio we stopped is not what its «продолжить» is about any more.
        if state.player.as_ref().is_some_and(|player| player.state == PlayerState::Playing) {
            self.radio_stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(device);
        }
        let changed = {
            let mut states = self.device_states.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let before = states.insert(device.to_string(), (state.clone(), now));
            let key = |state: &DeviceState| {
                (
                    state.player.as_ref().map(|player| (player.state, player.id.clone(), player.title.clone())),
                    state.timers.iter().map(|timer| (timer.id.clone(), timer.paused)).collect::<Vec<_>>(),
                )
            };
            before.is_none_or(|(old, _)| key(&old) != key(state))
        };
        if changed {
            self.events.emit(GatewayEvent::StationStateChanged { device: device.to_string(), what: "station".into() });
        }
    }

    /// Yandex sent the station these tracks (its answer, the next track of its queue): the widget shows their title,
    /// artist and cover.
    pub fn note_yandex_tracks(&self, device: &str, tracks: &[super::yandex_now::YandexTrack]) {
        if self.yandex_now.note_tracks(device, tracks) {
            self.player_changed(device);
        }
    }

    /// The station's player called back about Yandex's content between requests (`*_on_started`, `_on_stopped`,
    /// `_on_finished`, `_on_failed`): the widget follows a track change or a pause without anyone speaking.
    pub fn note_yandex_player(&self, device: &str, name: &str, payload: Option<&Value>, now: u64) {
        if name.starts_with("vgw_media") {
            return;
        }
        let started = name.ends_with("on_started");
        let finished = name.ends_with("on_finished") || name.ends_with("on_failed");
        if !(started || finished || name.ends_with("on_stopped")) {
            return;
        }
        let track = payload.and_then(super::yandex_now::track_id_in);
        if self.yandex_now.note_player(device, started, finished, track.as_deref(), now) {
            self.player_changed(device);
        }
    }

    fn player_changed(&self, device: &str) {
        self.events.emit(GatewayEvent::StationStateChanged { device: device.to_string(), what: "player".into() });
    }

    /// Where the station is, as its request says it (its time zone, where it fetches our /media).
    pub fn note_device_context(&self, device: &str, context: DeviceContext) {
        self.device_contexts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(device.to_string(), context);
    }

    /// Where the device is, as its last request said; nothing known — none of it.
    pub fn device_context(&self, device: &str) -> DeviceContext {
        let mut known = self
            .device_contexts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(device)
            .cloned()
            .unwrap_or_default();
        // The player knows it newest, and without a request: the computer's from the start, a speaker's as it connects.
        if let Some(base) = self.player.media_base(device) {
            known.media_base_url = Some(base);
        }
        known
    }

    /// The station's state its last request carried, and when.
    pub fn device_state(&self, device: &str) -> Option<(DeviceState, u64)> {
        self.device_states.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(device).cloned()
    }

    /// The station's last state of any device, when the panel names none: the newest.
    fn latest_state(&self) -> Option<(String, DeviceState, u64)> {
        let states = self.device_states.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        states.iter().max_by_key(|(_, (_, at))| *at).map(|(device, (state, at))| (device.clone(), state.clone(), *at))
    }

    /// The device the panel means: the one it names, else the one heard from last.
    pub fn device_or_latest(&self, device: Option<&str>) -> Option<String> {
        device
            .filter(|device| !device.is_empty())
            .map(str::to_string)
            .or_else(|| self.latest_state().map(|(device, _, _)| device))
    }

    /// The device the panel's widgets mean: as `device_or_latest`, else the station on the line now (`live`), else
    /// one with timers of ours. The states the requests carried live in memory: after a restart they are gone until
    /// the station's next request, the timers kept on disk are not.
    pub fn device_for_panel(
        &self,
        device: Option<&str>,
        live: impl FnOnce() -> Option<String>,
        now: u64,
    ) -> Option<String> {
        self.device_or_latest(device).or_else(live).or_else(|| self.timers.devices(now).into_iter().next())
    }

    /// Timers of a device for the panel: ours with their names and the station's own.
    pub fn timer_views(&self, device: &str, now: u64) -> Vec<TimerView> {
        let state = self.device_state(device);
        self.timers.views(device, state.as_ref().map(|(state, at)| (state, *at)), now)
    }

    /// What plays on a device: an app that plays by itself (AirPlay, the YouTube app), our player's item while it
    /// plays or stands paused by us, else the station's word.
    pub fn now_playing(&self, device: &str, now: u64) -> NowPlaying {
        use super::media::player::PlayState;
        if let Some(app) = self.app_playback.owner(device) {
            let track = app.track.clone().unwrap_or_default();
            return NowPlaying {
                source: "app",
                state: match app.state {
                    AppPlayState::Playing => "playing",
                    AppPlayState::Paused => "paused",
                },
                title: Some(track.title.unwrap_or_else(|| self.app_playback.title(&app.app))),
                subtitle: track.artist,
                image_url: track.cover,
                kind: None,
                duration_ms: None,
                position_ms: None,
                since: Some(app.since),
            };
        }
        let station = self.device_state(device);
        // When Yandex's player was last heard of (its callbacks, kept in the player memory).
        let yandex_since = self
            .player_memory
            .get(device)
            .filter(|record| record.source == Some(ContentSource::Yandex))
            .and_then(|record| DateTime::parse_from_rfc3339(&record.at).ok())
            .map(|at| at.timestamp_millis().max(0) as u64);
        if let Some((item, player)) = self.player.current(device) {
            let state = match player.state {
                PlayState::Starting | PlayState::Playing => "playing",
                PlayState::Stopped if player.stop_asked_at.is_some() => "paused",
                PlayState::Stopped | PlayState::Finished | PlayState::Failed => "stopped",
            };
            // The station's later word wins over a stopped item of ours: Yandex plays something else now. So does
            // Yandex's player heard after ours stopped or paused — «продолжи» goes to Yandex then, not to ours.
            let stale = state == "stopped" && station.as_ref().is_some_and(|(_, at)| *at > player.at);
            let superseded = state != "playing" && yandex_since.is_some_and(|since| since > player.at);
            if !stale && !superseded {
                return NowPlaying {
                    source: "own",
                    state,
                    title: Some(item.title.clone()),
                    subtitle: item.subtitle.clone(),
                    image_url: item.image_url.clone(),
                    kind: Some(item.r#type.clone()),
                    duration_ms: item.duration_ms,
                    // Paused, it stands where it was paused, not where this play began.
                    position_ms: Some(player.position_ms(now)),
                    since: player.started_at,
                };
            }
        }
        // Yandex's content as its player called back since the station's last word: live between requests, with the
        // title, artist and cover of Yandex's own answer (skills/yandex_now.rs).
        if let Some(yandex) =
            self.yandex_now.get(device).filter(|yandex| station.as_ref().is_none_or(|(_, at)| yandex.at >= *at))
        {
            return NowPlaying {
                source: "station",
                state: if yandex.playing { "playing" } else { "paused" },
                title: Some(yandex.track.title.clone()),
                subtitle: yandex.track.subtitle.clone(),
                image_url: yandex.track.image_url.clone(),
                kind: yandex.track.kind.clone(),
                duration_ms: yandex.track.duration_ms,
                position_ms: Some(yandex.position_ms(now)),
                since: Some(yandex.since),
            };
        }
        let Some((state, at)) = station else {
            return NowPlaying {
                source: "none",
                state: "idle",
                title: None,
                subtitle: None,
                image_url: None,
                kind: None,
                duration_ms: None,
                position_ms: None,
                since: None,
            };
        };
        let Some(player) = state.player else {
            return NowPlaying {
                source: "none",
                state: "idle",
                title: None,
                subtitle: None,
                image_url: None,
                kind: None,
                duration_ms: None,
                position_ms: None,
                since: None,
            };
        };
        use crate::ear::state::PlayerState as StationPlayer;
        let playing = player.state == StationPlayer::Playing;
        let offset = player.offset_ms.unwrap_or(0).max(0) as u64;
        // The station names the track by its id and title; Yandex's answer brought its artist and cover.
        let known = player.id.as_deref().and_then(|id| self.yandex_now.known(device, id));
        NowPlaying {
            source: if player.title.is_some() { "station" } else { "none" },
            state: match player.state {
                StationPlayer::Playing => "playing",
                StationPlayer::Stopped => "stopped",
                StationPlayer::Idle | StationPlayer::Unknown => "idle",
            },
            title: player.title,
            subtitle: known.as_ref().and_then(|track| track.subtitle.clone()),
            image_url: known.as_ref().and_then(|track| track.image_url.clone()),
            kind: player.r#type,
            duration_ms: known.as_ref().and_then(|track| track.duration_ms),
            position_ms: Some(if playing { offset + now.saturating_sub(at) } else { offset }),
            since: None,
        }
    }

    /// The station's player commanded from outside its own answer: pause, resume, next, previous, stop, like — as the
    /// voice commands do it, through the router's interceptors for what plays. What Yandex played is Yandex's to control
    /// while it is up: the voice command goes to it (`press`), our commands are refused with the words to say (they do
    /// nothing to Yandex's queue, and our old radio must not start in place of its music). What our player plays is ours:
    /// next and previous of its own items, «продолжить» where it stood. What there is to do and to say of it.
    async fn player_outcome(
        &self,
        device: &str,
        action: &str,
        yandex_available: bool,
        language: Option<&str>,
    ) -> Result<Outcome, ApiError> {
        let now = now_ms();
        let (action, radio, playing, intent) = self.player_intent(device, action, yandex_available, now);
        let action = action.as_str();
        // The station's own radio we stopped: its queue went with the station, its player_continue brings nothing
        // back — and Yandex's «продолжи» starts music instead. A pause the station made itself goes on as it was.
        if action == "resume" && !js::is_true(&intent.params, "ours") && self.stopped_radio(device) {
            return Err(ApiError::conflict(station_radio_stopped()));
        }
        if yandex_available && js::is_true(&intent.params, "external") {
            return Err(ApiError::conflict(yandex_plays(action)));
        }
        let mut context = super::skill::ExecutionContext::new(device, Utc::now());
        if let Some(language) = language {
            context.language = language.into();
        }
        let outcome =
            self.playback.execute(&intent, &context).await.map_err(|error| ApiError::bad_request(error.to_string()))?;
        if action == "stop" && radio && playing.source == "station" {
            self.radio_stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(device.to_string(), now);
        }
        Ok(outcome)
    }

    /// A button of the player on a device, pressed from anywhere: the panel, a phone's card, a phrase another device
    /// heard, an agent (docs/plans/control-from-anywhere.md). What Yandex plays while it is up is told to Yandex in the
    /// button's words, as if said aloud (the owner's decision 5 of 16.11, docs/plans/speaker-alone.md): Yandex holds its
    /// queue. What is ours goes to the device as commands. `language`: of what there is to say of it, the household's
    /// without one. Err: why nothing was done, in words for people.
    pub async fn press(&self, device: &str, action: &str, language: Option<&str>) -> Result<Pressed, ApiError> {
        if !BUTTONS.contains(&action) {
            return Err(ApiError::bad_request(crate::tr!(placement::action_pause_resume)));
        }
        let assistant = self.player_watch.assistant(device);
        if let Some(words) = self.yandex_words(device, action, assistant) {
            if !self.player_watch.tell_assistant(device, words).await {
                return Err(ApiError::conflict(crate::tr!(services::speaker_did_not_answer, words = words)));
            }
            return Ok(Pressed { said: Some(words), ..Pressed::default() });
        }
        let outcome = self.player_outcome(device, action, assistant, language).await?;
        let commands = outcome.commands.len();
        if !self.tell(device, outcome.commands) {
            return Err(ApiError::conflict(crate::tr!(placement::speaker_is_offline)));
        }
        Ok(Pressed { commands, said: None, words: outcome.speech })
    }

    /// Commands for a device outside its own answer: whether it took every one. A volume set so is its level from now
    /// on: its next request would say it, and «громче» said again before that counts from here.
    pub fn tell(&self, device: &str, commands: Vec<crate::ear::Command>) -> bool {
        for command in commands {
            let level = match &command {
                crate::ear::Command::SetVolume { level, .. } => Some(*level),
                _ => None,
            };
            if !self.player_watch.push(device, command) {
                return false;
            }
            if let Some(level) = level {
                self.note_volume(device, level);
            }
        }
        true
    }

    /// How loud a device is, 0–10, as last known: the computer's own player says it, a station's last request does.
    pub fn volume_of(&self, device: &str) -> Option<f64> {
        if device == crate::core::origin::COMPUTER {
            return super::media::here::installed().filter(|here| here.available()).map(|here| here.view().volume);
        }
        self.device_state(device).and_then(|(state, _)| state.sound_level)
    }

    fn note_volume(&self, device: &str, level: f64) {
        let mut states = self.device_states.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((state, _)) = states.get_mut(device) {
            state.sound_level = Some(level);
        }
    }

    /// What a device's player holds, as the home's devices tell it (`door::Device`): sounding, or paused so that
    /// «продолжи» brings it back. None: nothing.
    pub fn plays_on(&self, device: &str, now: u64) -> Option<crate::door::Plays> {
        let playing = self.now_playing(device, now);
        let on = match playing.state {
            "playing" => true,
            "paused" => false,
            _ => return None,
        };
        (playing.source != "none" || on).then_some(crate::door::Plays { title: playing.title, on })
    }

    /// A button of the player and what it is about: the action as it is taken (a radio's «pause» is its «stop»),
    /// whether a radio plays, what plays, and the intent the interceptors of what plays made of it.
    fn player_intent(
        &self,
        device: &str,
        action: &str,
        yandex_available: bool,
        now: u64,
    ) -> (String, bool, NowPlaying, Intent) {
        // Live radio has no pause: the station's player_pause alone left it playing (the owner, 10.11), while next and
        // previous worked. It is stopped as Yandex stops it — player_pause and clear_queue, ours marked stopping — and
        // «продолжить» starts ours again. The panel sends «stop» for it; a «pause» is taken the same.
        let playing = self.now_playing(device, now);
        let radio = playing.kind.as_deref() == Some("FmRadio");
        // An app's own sound (`/media/apps/…`) is the same to the station: YouTube's first track comes while yt-dlp still
        // fetches it, a stream with no length, and the panel's pause left it playing (the owner, 22.11, YouTube on a
        // Windows Turbo). It stops as radio does; «продолжить» plays ours again where it stood.
        let app_sound = playing.source == "own"
            && self.player.current(device).is_some_and(|(item, _)| item.url.contains("/media/apps/"));
        let action = if action == "pause" && (radio || app_sound) { "stop" } else { action };
        let mut intent = Intent::new(CapabilityName::Playback, action);
        if action == "like" || action == "dislike" {
            intent.params.insert("ours".into(), Value::Bool(true));
        }
        // The interceptors of what plays, as the router has them after `while_ringing` — that one is the voice's: a
        // «стоп» said while a timer rings is for the timer, a button of the player is for the player. No station state
        // here (between requests it is old): our player's own count stands in for its word.
        let input = RouteInput { device_tag: device.to_string(), yandex_available, now, ..RouteInput::default() };
        let intent = app_content(&self.app_playback, &intent, &input)
            .or_else(|| yandex_content(&self.player_memory, &intent, &input))
            .or_else(|| our_content(&self.media, &intent, &input))
            .unwrap_or(intent);
        (action.to_string(), radio, playing, intent)
    }

    /// The words a button of the player is said as when Yandex plays and its session is up: Yandex holds the queue,
    /// so the panel's «пауза» goes to it as the same words said aloud (the owner's decision 5, 16.11,
    /// docs/plans/speaker-alone.md). None: the button is ours (`player_outcome`).
    pub fn yandex_words(&self, device: &str, action: &str, yandex_available: bool) -> Option<&'static str> {
        if !yandex_available {
            return None;
        }
        let (action, _, _, intent) = self.player_intent(device, action, yandex_available, now_ms());
        js::is_true(&intent.params, "external").then(|| words_of(&action)).flatten()
    }

    /// An app says what it plays by itself on a station (`system/player` → `playing`, docs/plans/media-apps.md stage
    /// 2): kept for the voice commands. When it starts playing, the station's own player there is paused — Alice falls
    /// silent under the phone's music. The device it is kept for.
    pub fn app_playing(&self, app: &str, state: &str, device: Option<&str>) -> Result<String, String> {
        self.app_playing_track(app, state, device, None)
    }

    /// The same, with what it plays (title, artist, cover) for the panel's «Музыка».
    pub fn app_playing_track(
        &self,
        app: &str,
        state: &str,
        device: Option<&str>,
        track: Option<super::media::app_playback::AppTrack>,
    ) -> Result<String, String> {
        let state = AppPlayState::parse(state)?;
        let device = self.device_or_latest(device).unwrap_or_else(|| ANY_DEVICE.to_string());
        let started = self.app_playback.report(&device, app, state);
        self.app_playback.describe(&device, app, track);
        self.player_changed(&device);
        if started {
            // Ours paused by us is not the end of its track.
            if self.media.owns(&device) {
                self.media.stopping(&device);
            }
            let pushed = self.player_watch.push(&device, crate::ear::Command::PausePlayer);
            tracing::info!(target: "skills", "{device}: {app} plays — the station's player paused{}", if pushed { "" } else { " (no station on the line)" });
        }
        Ok(device)
    }

    /// The station's own player started on the device (a callback of Yandex's player or ours): an app that played
    /// there is paused, and the voice commands are the station's again. «Алиса, включи музыку» under AirPlay — the
    /// phone pauses.
    pub fn station_player_started(&self, device: &str) {
        let Some(app) = self.app_playback.taken_over(device) else { return };
        tracing::info!(target: "skills", "{device}: the station plays — {app} paused");
        let command = self.app_playback.command(&app, "pause");
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if let Err(why) = command.await {
                    tracing::warn!(target: "skills", "{app}: not paused — {why}");
                }
            });
        }
    }

    /// Whether the station's own radio on the device was stopped by us and nothing played there since: neither the
    /// station (`note_device_state`) nor our player.
    fn stopped_radio(&self, device: &str) -> bool {
        let mut stopped = self.radio_stopped.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(&at) = stopped.get(device) else { return false };
        let ours_since =
            self.player.current(device).is_some_and(|(_, player)| player.started_at.unwrap_or(player.at) > at);
        if ours_since {
            stopped.remove(device);
        }
        !ours_since
    }

    /// Whether a timer or an alarm of the station rings now.
    pub fn ringing_now(&self, device: &str, state: Option<&DeviceState>, now: u64) -> bool {
        !self.timers.ringing(device, state, now).is_empty() || self.alarms.ringing(device, state, at(now)).is_some()
    }

    /// A station connected: what its first requests will need is looked up now (the weather's city).
    pub fn prepare(&self, timezone: Option<&str>) {
        self.weather.prepare(timezone);
    }

    /// How our reminders and calls are said: the session registry knows the live station of a device.
    pub fn attach_speaker(&self, speaker: Arc<dyn Speaker>) {
        *self.speaker.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(speaker.clone());
        self.reminders.attach_speaker(speaker.clone());
        self.calls.attach_speaker(speaker);
    }

    /// The speaker the station link gave, when it stands.
    pub fn speaker(&self) -> Option<Arc<dyn Speaker>> {
        self.speaker.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn register(&self, skill: Arc<dyn OwnSkill>) {
        self.router.register(skill);
    }

    pub fn skill(&self, capability: CapabilityName) -> Option<Arc<dyn OwnSkill>> {
        self.router.skill(capability)
    }

    /// Our callbacks by name prefix: `media_` for the player (`vgw_media_…`).
    pub fn on_callback(&self, prefix: &str, handler: CallbackHandler) {
        let prefix = format!("{OUR_CALLBACK_PREFIX}{prefix}");
        let mut callbacks = self.callbacks.write().unwrap();
        match callbacks.iter_mut().find(|(known, _)| *known == prefix) {
            Some(entry) => entry.1 = handler,
            None => callbacks.push((prefix, handler)),
        }
    }

    /// Our handler of a callback, if it is ours and someone takes it. The request for the next track has Yandex's
    /// name: ours is the one with our play id.
    pub fn callback_handler(&self, name: &str, payload: Option<&Map<String, Value>>) -> Option<CallbackHandler> {
        if name == STACK_GET_NEXT
            && payload.and_then(|payload| payload.get(MEDIA_PLAY_ID)).is_some_and(Value::is_string)
        {
            let player = self.player.clone();
            return Some(Arc::new(move |device, _name, body| {
                let next = player.next(&device, &js::string_or_empty(body.get(MEDIA_PLAY_ID)));
                Box::pin(async move { next.map(Outcome::commands) })
            }));
        }
        if !name.starts_with(OUR_CALLBACK_PREFIX) {
            return None;
        }
        let callbacks = self.callbacks.read().unwrap();
        callbacks.iter().find(|(prefix, _)| name.starts_with(prefix.as_str())).map(|(_, handler)| handler.clone())
    }

    /// The intent of a model's tool call, or why the call cannot be one (said back to the model).
    pub fn intent_of(&self, call: &ToolCall) -> Result<Intent, String> {
        tools::intent_of(call)
    }

    /// Implemented capabilities and whether they are set up: for /health.
    pub fn implemented(&self) -> BTreeMap<CapabilityName, bool> {
        self.router.skills().into_iter().map(|skill| (skill.capability(), skill.available())).collect()
    }

    /// Where the station fetches our /media: MEDIA_BASE_URL, or the host it reached us at for /uni.ws.
    pub fn media_base_url(&self, host: Option<&str>) -> Option<String> {
        match &self.config.media_base_url {
            Some(base) => Some(format!("{base}/media")),
            None => host.map(|host| format!("http://{host}/media")),
        }
    }

    /// The content folder, for /media.
    pub fn content_dir(&self) -> &Path {
        &self.config.content_dir
    }
}

fn at(ms: u64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms as i64).unwrap_or_default()
}

/// "Стоп" while a timer or an alarm rings stops it, not the player; so does «выключи будильник» while one rings.
/// The station says which alarm rings; timers it lists that are not ours (Yandex set them) go to Yandex, which knows
/// whether they ring; so do their status and cancel. Live (02.11): «стоп» to a ringing alarm was our silent stop, the
/// alarm went on.
fn while_ringing(
    timers: &TimersSkill,
    alarms: &AlarmsSkill,
    calls: &CallsSkill,
    intent: &Intent,
    input: &RouteInput,
) -> Option<Intent> {
    let device = input.device_tag.as_str();
    let state = input.device_state.as_ref();
    let theirs: Vec<String> = state
        .map(|state| state.timer_ids.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| !timers.knows(device, id))
        .collect();
    let alarm = alarms.ringing(device, state, at(input.now));
    let stop_alarm = |alarm: &str| {
        let mut stop = Intent::new(CapabilityName::Alarms, "stop");
        stop.params.insert("alarmId".into(), alarm.into());
        stop
    };
    if let Some(alarm) = &alarm {
        if intent.capability == CapabilityName::Alarms
            && intent.action == "cancel"
            && !intent.params.contains_key("hours")
        {
            return Some(stop_alarm(alarm));
        }
    }
    if intent.capability == CapabilityName::Playback && intent.action == "stop" {
        if let Some(alarm) = &alarm {
            return Some(stop_alarm(alarm));
        }
        let ours = timers.ringing(device, state, input.now);
        let stop_timers = |ids: Vec<String>, external: bool| {
            let mut stop = Intent::new(CapabilityName::Timers, "stop");
            stop.params.insert("timerIds".into(), ids.into());
            if external {
                stop.params.insert("external".into(), true.into());
            }
            stop
        };
        if !ours.is_empty() {
            return Some(stop_timers(ours, false));
        }
        if !theirs.is_empty() {
            return Some(stop_timers(theirs, true));
        }
        // The player is not playing: the stop interrupts speech, which the station has cut already.
        if state.is_some_and(quiet) {
            return Some(Intent::new(CapabilityName::Playback, "silence"));
        }
    }
    // Calls are ours only when our hub or our contacts have them; the rest is Yandex's own calling.
    if intent.capability == CapabilityName::Calls {
        return Some(with_param(intent, "ours", calls.ours(intent, device).into()));
    }
    if intent.capability == CapabilityName::Timers
        && ["status", "cancel", "pause", "resume"].contains(&intent.action.as_str())
        && !theirs.is_empty()
        && timers.active(device, input.now).is_empty()
    {
        return Some(with_param(intent, "external", true.into()));
    }
    None
}

/// What an app plays by itself on the station (AirPlay) is the app's to control while it plays or stands paused there:
/// «пауза», «продолжай», «дальше», «назад», «стоп» go to its player (`app`), whatever plays of Yandex's or ours —
/// the station's player is paused under it. A timer or an alarm that rings keeps its «стоп».
fn app_content(apps: &AppPlayback, intent: &Intent, input: &RouteInput) -> Option<Intent> {
    if intent.capability != CapabilityName::Playback || !APP_ACTIONS.contains(&intent.action.as_str()) || input.ringing
    {
        return None;
    }
    let owner = apps.owner(&input.device_tag)?;
    let intent = with_param(intent, "app", owner.app.into());
    Some(with_param(&intent, "ours", true.into()))
}

/// Controlling what Yandex played (its FM radio, its music) is Yandex's: it holds the queue and the context. Live:
/// after our «стоп» (pause and clear the queue) «продолжи», «дальше», «назад» of ours did nothing; sent to Yandex,
/// «продолжи» started music instead of the FM radio, as Yandex only heard the station stop. So its stop goes to
/// Yandex too, while it plays; a stop with nothing playing stays our silent one.
fn yandex_content(memory: &PlayerMemory, intent: &Intent, input: &RouteInput) -> Option<Intent> {
    if intent.capability != CapabilityName::Playback {
        return None;
    }
    let player = memory.get(&input.device_tag).filter(|player| player.source == Some(ContentSource::Yandex))?;
    // A like is Yandex's too: its music is liked in the account (live 03.11 «мне нравится» under its radio went to
    // the model as a remark, and nothing was liked).
    let control = ["resume", "next", "previous", "replay", "like", "dislike"].contains(&intent.action.as_str());
    let stop = ["stop", "pause"].contains(&intent.action.as_str()) && player.playing;
    (control || stop).then(|| with_param(intent, "external", true.into()))
}

/// The words that do a button's action, said to Alice. Russian: Alice hears Russian.
fn words_of(action: &str) -> Option<&'static str> {
    Some(match action {
        "pause" => "пауза",
        "stop" => "стоп",
        "resume" => "продолжи",
        "next" => "дальше",
        "previous" => "назад",
        "replay" => "сначала",
        "like" => "мне нравится",
        "dislike" => "не нравится",
        _ => return None,
    })
}

/// Why the panel's button does nothing to what Yandex plays: the words that do it, said to the station.
fn yandex_plays(action: &str) -> String {
    match words_of(action) {
        Some(words) => {
            crate::tr!(services::speaker_plays_this, words = words)
        }
        None => crate::tr!(services::speaker_plays_this_and),
    }
}

/// Controlling what our player plays is ours, whatever the route says of Yandex: only we hold the queue and know the
/// track. Live 03.11 (music ours, the player's route Yandex's): «следующий трек» under our music went to Yandex,
/// which started a song of its own.
fn our_content(media: &MediaControl, intent: &Intent, input: &RouteInput) -> Option<Intent> {
    if intent.capability != CapabilityName::Playback
        || !["resume", "next", "previous", "replay", "like", "dislike"].contains(&intent.action.as_str())
    {
        return None;
    }
    media.owns(&input.device_tag).then(|| with_param(intent, "ours", true.into()))
}

/// «Что играет» under a track of our player (the YouTube app's, a file of the family's): we know its title — the
/// station's music recognition would only listen. A radio station's song is not known by its name: Yandex listens.
fn our_track_named(player: &MediaPlayer, intent: &Intent, input: &RouteInput) -> Option<Intent> {
    if intent.capability != CapabilityName::MusicRecognition || input.ringing {
        return None;
    }
    let (item, state) = player.current(&input.device_tag)?;
    let playing = matches!(state.state, PlayState::Starting | PlayState::Playing);
    (playing && item.r#type != "FmRadio" && !item.title.trim().is_empty())
        .then(|| with_param(&Intent::new(CapabilityName::Playback, "what"), "ours", true.into()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::ear::state::{PlayerView, StationAlarm};
    use crate::skills::router::{Decision, ModelState, Resolution};
    use crate::skills::skill::ExecutionContext;
    use futures::StreamExt;
    use serde_json::json;

    struct Model;

    impl DialogAccess for Model {
        fn enabled(&self) -> bool {
            true
        }
        fn roleplay(&self, _key: String, _system: String, text: String, _: CancellationToken, _: bool) -> PhraseStream {
            futures::stream::iter([Ok(format!("ход: {text}"))]).boxed()
        }
    }

    pub(crate) struct Built {
        pub(crate) service: Arc<SkillsService>,
        db: Arc<Db>,
        events: EventBus,
        _content: tempfile::TempDir,
    }

    fn build_on(db: Arc<Db>, env: &[(&str, &str)]) -> Built {
        build_with(db, env, Arc::new(NoConnectors))
    }

    /// Home Assistant set up in the panel.
    struct WithHome;

    impl SkillConnectors for WithHome {
        fn news_feeds(&self) -> Vec<NewsFeed> {
            Vec::new()
        }

        fn weather_place(&self) -> Option<String> {
            None
        }

        fn home_assistant(&self) -> Option<HomeAssistantConfig> {
            Some(HomeAssistantConfig { url: "http://ha.local".into(), token: "t".into() })
        }
    }

    fn build_with(db: Arc<Db>, env: &[(&str, &str)], connectors: Arc<dyn SkillConnectors>) -> Built {
        let content = tempfile::tempdir().unwrap();
        let mut pairs: Vec<(String, String)> = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        pairs.push(("CONTENT_DIR".into(), content.path().display().to_string()));
        let config = Config::for_tests(&Env::from_pairs(pairs));
        let events = EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let service = SkillsService::new(SkillsDeps {
            config: config.skills,
            tts_markup: false,
            db: db.clone(),
            settings,
            events: events.clone(),
            dialog: Arc::new(Model),
            calls: CallsLinks::none(),
            connectors,
        });
        Built { service, db, events, _content: content }
    }

    pub(crate) fn build(env: &[(&str, &str)]) -> Built {
        build_on(Arc::new(Db::memory()), env)
    }

    fn input(text: &str) -> RouteInput {
        RouteInput {
            text: text.into(),
            device_tag: "kitchen".into(),
            yandex_available: true,
            model: ModelState { enabled: true, tools: true, ..Default::default() },
            now: now_ms(),
            ..RouteInput::default()
        }
    }

    fn intent_of(decision: Decision) -> Intent {
        match decision {
            Decision::Intent { intent, .. } => intent,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn seeds_the_routes_once_and_keeps_the_panels_across_a_restart() {
        let built = build(&[("ROUTES", "radio=yandex")]);
        let setting = built.service.routes_setting();
        assert!(setting.is_default);
        assert_eq!(setting.routes[&CapabilityName::Radio], "yandex");
        let mut routes = BTreeMap::new();
        routes.insert("timers".to_string(), "own".to_string());
        routes.insert("calls".to_string(), "off".to_string());
        let mut changes = built.events.subscribe();
        let update = built.service.replace_routes(&routes, None).unwrap();
        assert!(update.problems.is_empty());
        assert_eq!(update.routes[&CapabilityName::Calls], "off");
        // What is not in the map goes back to ROUTE_DEFAULT.
        assert_eq!(update.routes[&CapabilityName::Radio], "own,yandex");
        let mut names = Vec::new();
        while let Ok(event) = changes.try_recv() {
            names.push(event.name());
        }
        assert_eq!(names, ["settings.changed", "routes.changed"]);

        let restarted = build_on(built.db.clone(), &[("ROUTES", "radio=yandex")]);
        let setting = restarted.service.routes_setting();
        assert!(!setting.is_default);
        assert_eq!(setting.routes[&CapabilityName::Calls], "off");
        assert_eq!(setting.routes[&CapabilityName::Radio], "own,yandex");

        let mut broken = BTreeMap::new();
        broken.insert("radio".to_string(), "everywhere".to_string());
        let refused = restarted.service.replace_routes(&broken, None).unwrap();
        assert_eq!(refused.problems, ["ROUTES radio: \"everywhere\" is not own, yandex or off"]);
        assert_eq!(refused.routes[&CapabilityName::Calls], "off");
    }

    #[tokio::test]
    async fn applies_routes_written_by_anyone_at_once() {
        let built = build(&[]);
        built.service.start();
        let settings = SettingsService::new(built.db.clone(), built.events.clone());
        let mut routes = built.service.router.routes().describe_by_name();
        routes.insert("music".into(), "yandex".into());
        settings.set(&ROUTES, &routes, None).unwrap();
        for _ in 0..100 {
            if built.service.router.routes().describe()[&CapabilityName::Music] == "yandex" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert_eq!(built.service.router.routes().describe()[&CapabilityName::Music], "yandex");
        built.service.shutdown();
    }

    /// An app's player as the plugin host carries its commands: what it was told.
    struct AppCommands(Mutex<Vec<String>>);

    impl crate::skills::media::app_playback::AppControl for AppCommands {
        fn control(&self, app: &str, action: &str) -> BoxFuture<'static, Result<(), String>> {
            self.0.lock().unwrap().push(format!("{app}:{action}"));
            let refused = action == "next";
            Box::pin(async move {
                if refused {
                    Err("no sender".into())
                } else {
                    Ok(())
                }
            })
        }
        fn alive(&self, _app: &str) -> bool {
            true
        }
        fn title(&self, _app: &str) -> String {
            "AirPlay".into()
        }
    }

    /// What the devices were told past an answer, in order: the device and the command's name.
    pub(crate) struct Pushed(pub(crate) Mutex<Vec<(String, String)>>);

    impl crate::skills::media::playback::Pusher for Pushed {
        fn push(&self, device: &str, command: crate::ear::Command) -> bool {
            self.0.lock().unwrap().push((device.to_string(), command.name().to_string()));
            true
        }
    }

    #[tokio::test]
    async fn an_app_that_plays_by_itself_pauses_alice_and_takes_the_players_voice_commands() {
        let built = build(&[]);
        let skills = &built.service;
        let commands = Arc::new(AppCommands(Mutex::new(Vec::new())));
        skills.app_playback.set_control(commands.clone());
        let pushed = Arc::new(Pushed(Mutex::new(Vec::new())));
        skills.player_watch.set_pusher(pushed.clone());
        // Yandex's music plays; the phone starts AirPlay: Alice is paused.
        skills.player_memory.note_callback("kitchen", "music_thin_client_on_started", Utc::now());
        assert_eq!(skills.app_playing("airplay", "playing", Some("kitchen")), Ok("kitchen".into()));
        assert_eq!(pushed.0.lock().unwrap().as_slice(), [("kitchen".to_string(), "pause_player".to_string())]);
        assert!(skills.app_playing("airplay", "playing", Some("kitchen")).is_ok());
        assert_eq!(pushed.0.lock().unwrap().len(), 1, "playing on: no second pause");
        assert!(skills.app_playing("airplay", "loud", Some("kitchen")).is_err());

        // «Алиса, пауза» goes to the app, not to Yandex that played before it; silently when done.
        // «Пауза» and «стоп» are one command (stop): the app pauses for both.
        for (text, action) in [("пауза", "stop"), ("продолжи", "resume"), ("стоп", "stop"), ("назад", "previous")]
        {
            let decision = skills.router.decide(&input(text));
            let Decision::Intent { intent, resolution: Resolution::Own(skill), .. } = decision else {
                panic!("{text}: {decision:?}")
            };
            assert_eq!((intent.action.as_str(), intent.params.get("app")), (action, Some(&json!("airplay"))), "{text}");
            let outcome = skill.execute(&intent, &ExecutionContext::new("kitchen", Utc::now())).await.unwrap();
            assert!(outcome.speech.is_none() && outcome.commands.is_empty(), "{text}: {outcome:?}");
        }
        // The app could not: said in words.
        let next = intent_of(skills.router.decide(&input("дальше")));
        let outcome = skills.playback.execute(&next, &ExecutionContext::new("kitchen", Utc::now())).await.unwrap();
        assert_eq!(outcome.speech.as_deref(), Some("AirPlay не ответил."));
        assert_eq!(
            commands.0.lock().unwrap().as_slice(),
            ["airplay:pause", "airplay:resume", "airplay:pause", "airplay:previous", "airplay:next"]
        );
        // Another station is not the app's; a ringing timer keeps its «стоп».
        let hall = intent_of(skills.router.decide(&RouteInput { device_tag: "hall".into(), ..input("пауза") }));
        assert_eq!(hall.params.get("app"), None);
        let ringing = skills.router.decide(&RouteInput { ringing: true, ..input("стоп") });
        assert_eq!(intent_of(ringing).params.get("app"), None);

        // «Алиса, включи музыку»: the station's player starts — the app is paused, the voice is Alice's again.
        commands.0.lock().unwrap().clear();
        skills.station_player_started("kitchen");
        for _ in 0..50 {
            if !commands.0.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(commands.0.lock().unwrap().as_slice(), ["airplay:pause"]);
        assert_eq!(intent_of(skills.router.decide(&input("пауза"))).params.get("app"), None);
        // Stopped: nothing of it stays.
        skills.app_playing("airplay", "paused", Some("kitchen")).unwrap();
        skills.app_playing("airplay", "stopped", Some("kitchen")).unwrap();
        assert_eq!(skills.app_playback.owner("kitchen"), None);
    }

    #[tokio::test]
    async fn stops_what_rings_not_the_player() {
        let built = build(&[]);
        let skills = &built.service;
        let mut context = ExecutionContext::new("kitchen", Utc::now() - chrono::Duration::seconds(70));
        let set = Intent {
            params: json!({"seconds": 60}).as_object().cloned().unwrap(),
            ..Intent::new(CapabilityName::Timers, "set")
        };
        skills.timers.execute(&set, &context).await.unwrap();
        // Our timer is due: «стоп» stops it.
        let stop = intent_of(skills.router.decide(&input("стоп")));
        assert_eq!((stop.capability, stop.action.as_str()), (CapabilityName::Timers, "stop"));
        assert!(skills.ringing_now("kitchen", None, now_ms()));
        // A timer the station lists that is not ours: Yandex's to stop.
        let theirs = RouteInput {
            device_tag: "hall".into(),
            device_state: Some(DeviceState { timer_ids: vec!["yandex-1".into()], ..DeviceState::default() }),
            ..input("стоп")
        };
        let stop = intent_of(skills.router.decide(&theirs));
        assert_eq!(serde_json::to_value(&stop.params).unwrap(), json!({"timerIds": ["yandex-1"], "external": true}));
        let status = intent_of(skills.router.decide(&RouteInput { text: "сколько осталось".into(), ..theirs.clone() }));
        assert_eq!(status.params.get("external"), Some(&Value::Bool(true)));
        // An alarm the station says rings: «выключи будильник» stops it.
        let alarm = StationAlarm {
            id: "a1".into(),
            hours: 7,
            minutes: 0,
            seconds: 0,
            date: None,
            timezone: None,
            offset_seconds: None,
            edit_timestamp: None,
            ringing: true,
            rung: false,
        };
        let ringing = RouteInput {
            device_tag: "hall".into(),
            device_state: Some(DeviceState { alarms: Some(vec![alarm]), ..DeviceState::default() }),
            ..input("выключи будильник")
        };
        let stop = intent_of(skills.router.decide(&ringing));
        assert_eq!((stop.action.as_str(), stop.params.get("alarmId")), ("stop", Some(&json!("a1"))));
        // Nothing rings and nothing plays: a silent stop of the speech.
        context.device_tag = "office".into();
        let idle = RouteInput {
            device_tag: "office".into(),
            device_state: Some(DeviceState {
                player: Some(PlayerView {
                    state: PlayerState::Idle,
                    id: None,
                    title: None,
                    r#type: None,
                    offset_ms: None,
                }),
                ..DeviceState::default()
            }),
            ..input("стоп")
        };
        assert_eq!(intent_of(skills.router.decide(&idle)).action, "silence");
        // Calls without our hub are Yandex's.
        let call = intent_of(skills.router.decide(&input("позвони маме")));
        assert_eq!(call.params.get("ours"), Some(&Value::Bool(false)));
    }

    /// Live 06.11 in «Свой»: «стоп» after Yandex's radio, the player's route Yandex's only, answered «Этого я
    /// пока не умею». Without Yandex the stop is ours: the commands Yandex would send.
    #[tokio::test]
    async fn stops_the_player_itself_without_yandex() {
        let built = build(&[("ROUTES", "playback=yandex")]);
        let skills = &built.service;
        skills.player_memory.note_callback("kitchen", "music_thin_client_on_started", Utc::now());
        let playing = |text: &str, yandex_available: bool| RouteInput {
            device_state: Some(DeviceState {
                player: Some(PlayerView {
                    state: PlayerState::Playing,
                    id: None,
                    title: None,
                    r#type: None,
                    offset_ms: None,
                }),
                ..DeviceState::default()
            }),
            yandex_available,
            ..input(text)
        };
        for text in ["стоп", "пауза"] {
            match skills.router.decide(&playing(text, false)) {
                Decision::Intent { intent, resolution: Resolution::Own(skill), .. } => {
                    let outcome = skill.execute(&intent, &ExecutionContext::new("kitchen", Utc::now())).await.unwrap();
                    // «Стоп» stops (on the Station: the pause and the queue cleared), «пауза» pauses.
                    assert!(
                        matches!(
                            outcome.commands[0],
                            crate::ear::Command::StopPlayer | crate::ear::Command::PausePlayer
                        ),
                        "{text}"
                    );
                    assert!(outcome.speech.is_none(), "{text}: no «не умею»");
                }
                other => panic!("{text}: {other:?}"),
            }
        }
        // With Yandex up the route stands: Yandex holds the queue of what it played.
        assert!(matches!(
            skills.router.decide(&playing("стоп", true)),
            Decision::Intent { resolution: Resolution::Yandex, .. }
        ));
    }

    #[tokio::test]
    async fn gives_the_control_of_yandexs_music_to_yandex_and_of_ours_to_us() {
        let built = build(&[]);
        let skills = &built.service;
        skills.player_memory.note_callback("kitchen", "music_thin_client_on_started", Utc::now());
        let next = intent_of(skills.router.decide(&input("дальше")));
        assert_eq!(next.params.get("external"), Some(&Value::Bool(true)));
        let directives = skills.player.play(
            "office",
            vec![crate::skills::media::media_types::MediaItem {
                id: "music/a.mp3".into(),
                title: "a".into(),
                url: "http://gw/media/music/a.mp3".into(),
                format: "MP3".into(),
                codec: None,
                r#type: "Track".into(),
                subtitle: None,
                image_url: None,
                duration_ms: None,
            }],
            0,
            0,
        );
        assert_eq!(directives[0].name(), "play");
        let ours = intent_of(skills.router.decide(&RouteInput { device_tag: "office".into(), ..input("дальше") }));
        assert_eq!(ours.params.get("ours"), Some(&Value::Bool(true)));
        let resolution = skills.router.resolve(&ours, true, None);
        assert_eq!(resolution.kind(), "own");
    }

    /// «Что играет» under a track of ours (the YouTube app's): its title and who, said by us — not Yandex's
    /// recognition, which only listens. Under a radio station of ours and with nothing of ours playing it stays the
    /// recognition's.
    #[tokio::test]
    async fn names_our_own_track_when_asked_what_plays() {
        let built = build(&[]);
        let skills = &built.service;
        let office = |text: &str| RouteInput { device_tag: "office".into(), ..input(text) };
        let recognition = intent_of(skills.router.decide(&office("что сейчас играет")));
        assert_eq!(recognition.capability, CapabilityName::MusicRecognition, "nothing of ours plays");
        let mut song = media("xtxjm7ciwmc", "Track", Some(285_000));
        song.title = "Группа крови".into();
        song.subtitle = Some("Группа КИНО".into());
        skills.player.play("office", vec![song], 0, 0);
        let decision = skills.router.decide(&office("что сейчас играет"));
        let Decision::Intent { intent, resolution: Resolution::Own(skill), .. } = decision else {
            panic!("ours: {decision:?}")
        };
        assert_eq!((intent.capability, intent.action.as_str()), (CapabilityName::Playback, "what"));
        let outcome = skill.execute(&intent, &ExecutionContext::new("office", Utc::now())).await.unwrap();
        assert_eq!(outcome.speech.as_deref(), Some("Сейчас играет «Группа крови», Группа КИНО."));
        assert!(outcome.commands.is_empty(), "the music goes on");
        skills.player.play("office", vec![media("jazz", "FmRadio", None)], 0, 0);
        let radio = intent_of(skills.router.decide(&office("что сейчас играет")));
        assert_eq!(radio.capability, CapabilityName::MusicRecognition, "a radio's song: Yandex listens");
    }

    fn media(id: &str, kind: &str, duration_ms: Option<u64>) -> crate::skills::media::media_types::MediaItem {
        crate::skills::media::media_types::MediaItem {
            id: id.into(),
            title: id.into(),
            url: format!("http://gw/media/{id}"),
            format: "MP3".into(),
            codec: None,
            r#type: kind.into(),
            subtitle: None,
            image_url: None,
            duration_ms,
        }
    }

    /// The commands a button of the player gives a device, or why there are none.
    async fn commands_of(
        skills: &SkillsService,
        device: &str,
        action: &str,
        yandex: bool,
    ) -> Result<Vec<crate::ear::Command>, ApiError> {
        skills.player_outcome(device, action, yandex, None).await.map(|outcome| outcome.commands)
    }

    /// Review G4: the panel's buttons go through the interceptors the voice commands do. Yandex's music after our old
    /// radio is Yandex's to control: our commands do nothing to its queue and «▶» must not start our radio in its
    /// place — the panel is told the words instead, and its widget does not show our radio.
    #[tokio::test]
    async fn the_panels_player_leaves_what_yandex_plays_to_yandex() {
        let built = build(&[]);
        let skills = &built.service;
        let now = now_ms();
        skills.player.play("kitchen", vec![media("studio21", "FmRadio", None)], 0, 0);
        let play = skills.player.current("kitchen").unwrap().1.play_id;
        skills.player.on_event("kitchen", PlayerEvent::Started, &play, now - 120_000);
        skills.player.on_event("kitchen", PlayerEvent::Stopped, &play, now - 60_000);
        skills.player_memory.note_callback("kitchen", "music_thin_client_on_started", Utc::now());
        assert_eq!(skills.now_playing("kitchen", now).source, "none", "not our old radio");
        for (action, words) in
            [("resume", "«Алиса, продолжи»"), ("next", "«Алиса, дальше»"), ("pause", "«Алиса, пауза»")]
        {
            let refused = commands_of(skills, "kitchen", action, true).await.unwrap_err();
            assert_eq!(refused.status.as_u16(), 409, "{action}");
            assert!(refused.message.contains(words), "{action}: {}", refused.message);
        }
        // Without Yandex the voice command is ours, and so is the panel's.
        let paused = commands_of(skills, "kitchen", "pause", false).await.unwrap();
        assert!(paused.iter().any(|directive| directive.name() == "pause_player"));
    }

    /// The owner's decision 5 (16.11, docs/plans/speaker-alone.md): the panel's buttons for what Yandex plays are said
    /// to Alice as the voice would say them; ours stay ours, and without Yandex there is nothing to say.
    #[tokio::test]
    async fn the_panels_buttons_for_yandexs_music_are_its_own_words() {
        let built = build(&[]);
        let skills = &built.service;
        skills.player_memory.note_callback("kitchen", "music_thin_client_on_started", Utc::now());
        for (action, words) in
            [("pause", "пауза"), ("resume", "продолжи"), ("next", "дальше"), ("like", "мне нравится")]
        {
            assert_eq!(skills.yandex_words("kitchen", action, true), Some(words), "{action}");
        }
        assert_eq!(skills.yandex_words("kitchen", "pause", false), None, "no Yandex, no words");
        skills.player.play("office", vec![media("music/a.mp3", "Track", Some(60_000))], 0, 0);
        assert_eq!(skills.yandex_words("office", "next", true), None, "our music is ours");
    }

    /// Stage 2: what Yandex plays follows its player between requests, with the title, artist and cover of its own
    /// answer; an app that plays by itself says what it plays.
    #[tokio::test]
    async fn the_widget_follows_yandexs_tracks_and_an_apps_music() {
        use crate::skills::yandex_now::YandexTrack;
        let built = build(&[]);
        let skills = &built.service;
        let track = |id: &str, title: &str| YandexTrack {
            id: id.into(),
            title: title.into(),
            subtitle: Some("Кино".into()),
            image_url: Some("https://avatars.yandex.net/x/400x400".into()),
            kind: Some("Track".into()),
            duration_ms: Some(200_000),
        };
        skills.note_yandex_tracks("kitchen", &[track("1", "Группа крови")]);
        let now = now_ms();
        skills.note_yandex_player("kitchen", "music_thin_client_on_started", None, now);
        let playing = skills.now_playing("kitchen", now + 5_000);
        assert_eq!(
            (playing.source, playing.state, playing.title.as_deref(), playing.subtitle.as_deref()),
            ("station", "playing", Some("Группа крови"), Some("Кино"))
        );
        assert_eq!(playing.position_ms, Some(5_000));
        assert!(playing.image_url.is_some());
        skills.note_yandex_player("kitchen", "music_thin_client_on_stopped", None, now + 10_000);
        assert_eq!(skills.now_playing("kitchen", now + 60_000).state, "paused");
        // Ours does not count as Yandex's.
        skills.note_yandex_player("kitchen", "vgw_media_on_started", None, now + 70_000);
        assert_eq!(skills.now_playing("kitchen", now + 70_000).state, "paused");

        let track = crate::skills::media::app_playback::AppTrack {
            title: Some("Песня с телефона".into()),
            artist: Some("Исполнитель".into()),
            cover: None,
        };
        skills.app_playing_track("airplay", "playing", Some("kitchen"), Some(track)).unwrap();
        let app = skills.now_playing("kitchen", now_ms());
        assert_eq!(
            (app.source, app.state, app.title.as_deref(), app.subtitle.as_deref()),
            ("app", "playing", Some("Песня с телефона"), Some("Исполнитель"))
        );
        skills.app_playing("airplay", "stopped", Some("kitchen")).unwrap();
        assert_eq!(skills.now_playing("kitchen", now_ms()).source, "station", "Yandex's again");
    }

    /// Review G5: our track paused from the panel stands where it was paused, and goes on from there — the panel's
    /// «продолжить» has no word from the station, our count stands in for it.
    #[tokio::test]
    async fn the_panels_player_pauses_our_track_and_goes_on_where_it_stood() {
        let built = build(&[]);
        let skills = &built.service;
        let now = now_ms();
        skills.player.play("kitchen", vec![media("music/a.mp3", "Track", Some(240_000))], 0, 0);
        let play = skills.player.current("kitchen").unwrap().1.play_id;
        skills.player_memory.note_callback("kitchen", "vgw_media_on_started", Utc::now());
        skills.player.on_event("kitchen", PlayerEvent::Started, &play, now - 130_000);
        let paused = commands_of(skills, "kitchen", "pause", true).await.unwrap();
        assert_eq!(paused[0].name(), "pause_player");
        skills.player.on_event("kitchen", PlayerEvent::Stopped, &play, now);
        let shown = skills.now_playing("kitchen", now + 600_000);
        assert_eq!((shown.source, shown.state, shown.position_ms), ("own", "paused", Some(130_000)));
        let resumed = commands_of(skills, "kitchen", "resume", true).await.unwrap();
        assert_eq!(resumed[0].name(), "play");
        assert_eq!(resumed[0].played().unwrap().2, 130_000);
    }

    /// The owner, 10.11: live radio played on through the panel's pause, while «дальше» and «назад» worked. A pause
    /// of live radio stops it as Yandex does — player_pause and clear_queue, ours marked stopping — and «продолжить»
    /// brings ours back: it plays the station again. The station's own radio lost its station with the queue, and its
    /// player_continue brings nothing back (live 03.11, review owner-4): «продолжить» says the words that do, until
    /// something plays there again; a pause the station made itself goes on with player_continue.
    #[tokio::test]
    async fn the_panels_pause_stops_live_radio_ours_comes_back_the_stations_own_is_asked_for_in_words() {
        let built = build(&[]);
        let skills = &built.service;
        let now = now_ms();
        let names = |commands: &[crate::ear::Command]| {
            commands.iter().map(|command| command.name().to_string()).collect::<Vec<_>>()
        };

        // Ours.
        skills.player.play("kitchen", vec![media("radio/hit", "FmRadio", None)], 0, 0);
        let play = skills.player.current("kitchen").unwrap().1.play_id;
        skills.player_memory.note_callback("kitchen", "vgw_media_on_started", Utc::now());
        skills.player.on_event("kitchen", PlayerEvent::Started, &play, now - 60_000);
        let paused = commands_of(skills, "kitchen", "pause", true).await.unwrap();
        assert_eq!(names(&paused), ["stop_player"]);
        assert!(skills.player.current("kitchen").unwrap().1.stop_asked_at.is_some(), "ours: its stop is ours");
        skills.player.on_event("kitchen", PlayerEvent::Stopped, &play, now);
        assert_eq!(skills.now_playing("kitchen", now + 1000).state, "paused");
        let resumed = commands_of(skills, "kitchen", "resume", true).await.unwrap();
        assert_eq!(resumed[0].name(), "play");
        assert_eq!(resumed[0].played().unwrap().0.id, "radio/hit");

        // The station's own, as its state says.
        let radio = DeviceState {
            player: Some(PlayerView {
                state: PlayerState::Playing,
                id: Some("europa".into()),
                title: Some("Европа Плюс".into()),
                r#type: Some("FmRadio".into()),
                offset_ms: None,
            }),
            ..DeviceState::default()
        };
        skills.note_device_state("hall", Some(&radio), now);
        let paused = commands_of(skills, "hall", "pause", false).await.unwrap();
        assert_eq!(names(&paused), ["stop_player"]);
        let stopped = DeviceState {
            player: Some(PlayerView { state: PlayerState::Stopped, ..radio.player.clone().unwrap() }),
            ..DeviceState::default()
        };
        skills.note_device_state("hall", Some(&stopped), now + 1000);
        for yandex in [false, true] {
            let refused = commands_of(skills, "hall", "resume", yandex).await.unwrap_err();
            assert_eq!(refused.status, axum::http::StatusCode::CONFLICT);
            assert_eq!(refused.message, station_radio_stopped(), "Yandex up: {yandex}");
        }
        // It plays again (asked of the station), then the station pauses it itself: its «продолжить» goes on.
        skills.note_device_state("hall", Some(&radio), now + 60_000);
        skills.note_device_state("hall", Some(&stopped), now + 120_000);
        let resumed = commands_of(skills, "hall", "resume", false).await.unwrap();
        assert_eq!(names(&resumed), ["continue_player"]);

        // A track still pauses.
        let track = DeviceState {
            player: Some(PlayerView { r#type: Some("Track".into()), ..radio.player.clone().unwrap() }),
            ..DeviceState::default()
        };
        skills.note_device_state("office", Some(&track), now);
        assert_eq!(names(&commands_of(skills, "office", "pause", false).await.unwrap()), ["pause_player"]);
    }

    /// The owner, 22.11: YouTube's track (an app's own sound, a stream with no length while it is fetched) played on
    /// through the panel's pause. It stops as live radio does, and «продолжить» goes on where it stood.
    #[tokio::test]
    async fn the_panels_pause_stops_an_apps_own_sound_and_it_goes_on_where_it_stood() {
        let built = build(&[]);
        let skills = &built.service;
        let now = now_ms();
        skills.player.play("kitchen", vec![media("apps/p-youtube/abc.mp3", "Track", Some(240_000))], 0, 0);
        let play = skills.player.current("kitchen").unwrap().1.play_id;
        skills.player_memory.note_callback("kitchen", "vgw_media_on_started", Utc::now());
        skills.player.on_event("kitchen", PlayerEvent::Started, &play, now - 30_000);
        let paused = commands_of(skills, "kitchen", "pause", true).await.unwrap();
        let names: Vec<_> = paused.iter().map(|directive| directive.name().to_string()).collect();
        assert_eq!(names, ["stop_player"]);
        skills.player.on_event("kitchen", PlayerEvent::Stopped, &play, now);
        assert_eq!(skills.now_playing("kitchen", now + 1000).state, "paused");
        let resumed = commands_of(skills, "kitchen", "resume", true).await.unwrap();
        assert_eq!(resumed[0].name(), "play");
        assert_eq!(resumed[0].played().unwrap().0.id, "apps/p-youtube/abc.mp3");
    }

    /// Review G8: after a restart the states the requests carried are gone; the widgets still find the station — the
    /// one on the line, else the one with timers of ours on disk.
    #[tokio::test]
    async fn the_widgets_find_the_station_after_a_restart_before_its_next_request() {
        let built = build(&[]);
        let skills = &built.service;
        let set = Intent {
            params: json!({"seconds": 600}).as_object().cloned().unwrap(),
            ..Intent::new(CapabilityName::Timers, "set")
        };
        skills.timers.execute(&set, &ExecutionContext::new("kitchen", Utc::now())).await.unwrap();
        let restarted = build_on(built.db.clone(), &[]);
        let skills = &restarted.service;
        let now = now_ms();
        assert_eq!(skills.device_for_panel(None, || None, now).as_deref(), Some("kitchen"), "its timers on disk");
        assert_eq!(skills.timer_views("kitchen", now).len(), 1);
        assert_eq!(skills.device_for_panel(None, || Some("hall".into()), now).as_deref(), Some("hall"), "on the line");
        skills.note_device_state("office", Some(&DeviceState::default()), now);
        assert_eq!(skills.device_for_panel(None, || Some("hall".into()), now).as_deref(), Some("office"), "heard last");
        assert_eq!(skills.device_for_panel(Some("hall"), || None, now).as_deref(), Some("hall"), "named");
    }

    #[tokio::test]
    async fn takes_our_callbacks_and_the_stations_request_for_the_next_track() {
        let built = build(&[]);
        let skills = &built.service;
        let item = |id: &str| crate::skills::media::media_types::MediaItem {
            id: id.into(),
            title: id.into(),
            url: format!("http://gw/media/{id}.mp3"),
            format: "MP3".into(),
            codec: None,
            r#type: "Track".into(),
            subtitle: None,
            image_url: None,
            duration_ms: None,
        };
        let directives = skills.player.play("kitchen", vec![item("a"), item("b")], 0, 0);
        let play_id = directives[0].played().unwrap().1.to_string();
        let started = skills.callback_handler("vgw_media_on_started", None).unwrap();
        let mut payload = Map::new();
        payload.insert("play_id".into(), play_id.clone().into());
        assert!(started("kitchen".into(), "vgw_media_on_started".into(), payload.clone()).await.is_none());
        let mut ask = Map::new();
        ask.insert(MEDIA_PLAY_ID.into(), play_id.clone().into());
        let next = skills.callback_handler(STACK_GET_NEXT, Some(&ask)).unwrap();
        let outcome = next("kitchen".into(), STACK_GET_NEXT.into(), ask.clone()).await.unwrap();
        assert_eq!(outcome.commands[0].played().unwrap().0.id, "b");
        assert!(skills.callback_handler(STACK_GET_NEXT, None).is_none());
        assert!(skills.callback_handler("music_thin_client_on_started", None).is_none());
        assert!(skills.callback_handler("vgw_other", None).is_none());
    }

    #[tokio::test]
    async fn tells_what_is_implemented_and_makes_intents_of_tool_calls() {
        let built = build_with(Arc::new(Db::memory()), &[], Arc::new(WithHome));
        let skills = &built.service;
        let implemented = skills.implemented();
        assert_eq!(implemented.len(), 18);
        // Home Assistant is set up in the panel; no news feeds and no radio list in an empty content folder.
        assert!(implemented[&CapabilityName::SmartHome]);
        assert!(!implemented[&CapabilityName::News]);
        assert!(!implemented[&CapabilityName::Radio]);
        assert!(implemented[&CapabilityName::Chat]);
        let call = ToolCall {
            id: "1".into(),
            name: "set_timer".into(),
            input: json!({"seconds": 90}).as_object().cloned().unwrap(),
            error: None,
            written: None,
        };
        assert_eq!(skills.intent_of(&call).unwrap().params.get("seconds"), Some(&json!(90)));
        assert_eq!(skills.media_base_url(Some("192.168.1.5:3000")).as_deref(), Some("http://192.168.1.5:3000/media"));
    }
}
