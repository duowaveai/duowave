//! «Управление экраном» (docs/plans/touch.md): DuoWave acts on this Mac's screen with Dexter-1, a small model of
//! Steelman Labs that moves the real mouse from short instructions, while «Мышление» plans the steps from frames of the
//! screen. Stage 1, «Опыт в DuoWave»: only a Mac with Apple silicon, behind the switch on its page (experimental),
//! Dexter's own server and client run from environments built on the person's request; every step checked against «Что
//! можно на экране», which by default presses and opens by itself and asks before the screen leaves the Mac; a send, a
//! payment, a post or a deletion is confirmed by a tap in DuoWave's window.
//!
//! - machine.rs — whether this Mac takes it;
//! - model.rs, source.rs, install.rs — the pinned model and sources, the environments, on request, into
//!   `DATA_DIR/touch`;
//! - server.rs — Dexter's server, started by a work, asleep after ten quiet minutes;
//! - session.rs — Dexter's MCP client: `act` as the planner gets it;
//! - prompt.rs, dexter_guide.md — what the planner reads;
//! - rights.rs — «Что можно на экране»;
//! - front.rs — the app in front, the apps by name;
//! - port.rs — what the desktop app gives: «Запись экрана», the pill while a work acts, the own key;
//! - work.rs — the work: the loop of frames and steps;
//! - routes.rs — the page's API.

pub mod front;
pub mod guard;
pub mod install;
pub mod instant;
pub mod machine;
pub mod model;
pub mod notes;
pub mod port;
pub mod prompt;
pub mod recipient;
pub mod rights;
pub mod routes;
pub mod server;
pub mod session;
pub mod show;
pub mod source;
pub mod work;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::core::settings::{SettingDefinition, SettingScope};
use crate::dialog::DialogService;
use crate::platform::http::ApiError;
use crate::settings::SettingsService;
use crate::talk::acts::ActBy;
use crate::talk::layer::TalkLayer;
use crate::talk::origin::Origin;
use install::Step;
use machine::Machine;
use rights::{TouchRights, Verdict};
use server::{Phase, Server};
use work::TouchExecutor;

crate::route_needs!(Arc<TouchService>, duowave_ears::channel::routes::VoiceHandle);

pub const TOUCH_SETTINGS: SettingDefinition<TouchSettings> = SettingDefinition {
    key: "touch",
    scope: SettingScope::Global,
    description: "Управление экраном: действия на экране этого Mac",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// «Управление экраном»'s own key unless another is chosen.
pub const KEY_DEFAULT: &str = "Ctrl+Alt+Space";
/// How often the server's quiet is checked.
const QUIET_CHECK: Duration = Duration::from_secs(30);
/// The setup window's try: how long the app behind DuoWave takes to come in front, and how long the person sees the
/// command done before DuoWave comes back.
const ASIDE_SETTLES: Duration = Duration::from_millis(500);
const ASIDE_SEEN: Duration = Duration::from_millis(1500);

fn key_default() -> String {
    KEY_DEFAULT.to_string()
}

/// Quiet minutes before the server sleeps, unless another number is chosen (10 until 16.12).
pub const SLEEP_DEFAULT: u32 = 30;
/// The longest the page offers: a day.
const SLEEP_MAX: u32 = 24 * 60;

fn sleep_default() -> u32 {
    SLEEP_DEFAULT
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchSettings {
    /// The switch on «Управление экраном»'s page, off by default: the key, the download and the works exist only with
    /// it on.
    #[serde(default)]
    pub on: bool,
    /// «Управление экраном»'s own key, as the app names keys (`Ctrl+Alt+Space`).
    #[serde(default = "key_default")]
    pub key: String,
    /// «ОЗУ впритык»: the person turned it on all the same.
    #[serde(default)]
    pub tight_ok: bool,
    /// «Кто может вызывать голосом» → «Вы и колонки дома» (docs/plans/touch-voice.md): «На компьютере …» said to a
    /// station of this home commands this screen too. Off by default: voices are not told apart yet, so anyone near a
    /// station could.
    #[serde(default)]
    pub stations: bool,
    /// «Телефоны» (docs/plans/phone-ear.md, decision 4): a phrase said into a phone of the home commands this screen,
    /// at home and away. Off by default, as for the stations. A dangerous step still waits for the computer.
    #[serde(default)]
    pub phones: bool,
    /// «Модель засыпает»: after this many quiet minutes the Dexter server ends and gives its memory back; 0 — never
    /// (the owner, 16.12: «я бы дал больше … и выключить засыпание вообще»).
    #[serde(default = "sleep_default")]
    pub sleep_minutes: u32,
    /// «Слушать дальше после команды» (docs/plans/continuous-talk.md, А2, P4): a command said by this computer's voice
    /// keeps the microphone listening, as «Управлять голосом» does. On by default.
    #[serde(default = "yes")]
    pub listen_on: bool,
    /// «Отвечать голосом» (А5): the screen says its lines. Off, they are shown and not said, and a screen work's
    /// «готово» is a notification. On by default.
    #[serde(default = "yes")]
    pub aloud: bool,
}

fn yes() -> bool {
    true
}

impl Default for TouchSettings {
    fn default() -> Self {
        TouchSettings {
            on: false,
            key: key_default(),
            tight_ok: false,
            stations: false,
            phones: false,
            sleep_minutes: sleep_default(),
            listen_on: true,
            aloud: true,
        }
    }
}

/// An install going on.
struct Installing {
    step: Step,
    cancel: CancellationToken,
}

#[derive(Default)]
struct State {
    installing: Option<Installing>,
    /// Why the last install stopped.
    install_error: Option<String>,
    machine: Option<Machine>,
    /// What «ещё» repeats.
    last: instant::Last,
}

pub struct TouchService {
    me: Weak<TouchService>,
    dir: PathBuf,
    settings: Arc<SettingsService>,
    server: Server,
    http: reqwest::Client,
    state: Mutex<State>,
    executor: OnceLock<Arc<TouchExecutor>>,
    dialog: OnceLock<Weak<DialogService>>,
    /// The computer's voice channel: a command said by voice listens on in it (`listen_on`).
    voice: OnceLock<Weak<duowave_ears::channel::VoiceChannel>>,
    stop: CancellationToken,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The thinking model as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingView {
    pub title: String,
    /// It thinks away from this Mac: the frames go there.
    pub cloud: bool,
    /// It sees pictures: without it «Управление экраном» cannot work.
    pub pictures: bool,
    /// Where the screen goes, in the page's language: «Экран → Claude», «Экран остаётся дома».
    pub recipient: String,
}

/// The work that acts now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActingView {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    pub steps: u32,
    /// Its steps with their times (docs/plans/touch-ux.md, item 1).
    pub trail: Vec<String>,
}

/// The sizes the page names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    pub model: u64,
    pub environments: u64,
    /// What is still to come down.
    pub to_come: u64,
}

/// A step of ScreenWave's first enabling (docs/plans/screenwave-look.md, decision 5): the window of steps shows them in
/// this order, each done or not. `try` is never done here: the window marks it when its try went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStep {
    /// `model`, `screen`, `access`, `key`, `try`.
    pub id: &'static str,
    pub done: bool,
}

/// The steps of the first enabling on this system: a Mac has the two permissions, Windows and Linux have none (three
/// steps). The key is done when it is watched.
pub fn setup_steps(os: &str, installed: bool, permissions: port::Permissions, key_watched: bool) -> Vec<SetupStep> {
    let mac = os == "mac";
    let mut steps = vec![SetupStep { id: "model", done: installed }];
    if mac {
        steps.push(SetupStep { id: "screen", done: permissions.screen_recording });
        steps.push(SetupStep { id: "access", done: permissions.accessibility });
    }
    steps.push(SetupStep { id: "key", done: key_watched });
    steps.push(SetupStep { id: "try", done: false });
    steps
}

/// `GET /api/v1/touch`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchView {
    /// The desktop app gave its hands: without it there is no «Управление экраном» on this gateway.
    pub app: bool,
    /// `mac`, `windows`, `linux`.
    pub os: &'static str,
    pub settings: TouchSettings,
    pub machine: Machine,
    /// `off`, `missing`, `installing`, `ready`, `starting`, `running`, `failed`.
    pub phase: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The server fell three times in five minutes: it waits for «Повторить».
    pub paused: bool,
    pub sizes: Sizes,
    pub permissions: port::Permissions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<ThinkingView>,
    /// `taken`, `unreadable`: the own key is not watched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_problem: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acting: Option<ActingView>,
    /// A command could act now (`ready_to_act`): «Управлять голосом» and the pill's «Экран» begin a session.
    pub ready: bool,
    /// An older Dexter's install is on disk (`install::outdated`): «Скачать» reads «Обновить», the model stays.
    pub outdated: bool,
    /// The steps of the first enabling, for the window of steps (`setup_steps`).
    pub setup: Vec<SetupStep>,
    /// The window's try, an instant command in the page's language that needs no model: the talk pack's first
    /// «прокрути вниз».
    pub try_command: String,
}

fn os() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

impl TouchService {
    /// «Управление экраном» of this computer, its folder `DATA_DIR/touch`.
    pub fn new(
        data_dir: &Path,
        settings: Arc<SettingsService>,
        db: Option<Arc<crate::storage::Db>>,
    ) -> Arc<TouchService> {
        let dir = data_dir.join("touch");
        Arc::new_cyclic(|me| TouchService {
            me: me.clone(),
            server: Server::new(dir.clone(), db),
            dir,
            settings,
            http: crate::utils::http::client(),
            state: Mutex::new(State::default()),
            executor: OnceLock::new(),
            dialog: OnceLock::new(),
            voice: OnceLock::new(),
            stop: CancellationToken::new(),
        })
    }

    /// The talk's side: the executor of `touch` works joins the layer, the planner thinks through `dialog`.
    pub fn join(self: &Arc<Self>, layer: &Arc<TalkLayer>, dialog: &Arc<DialogService>) {
        let _ = self.dialog.set(Arc::downgrade(dialog));
        let _ = self.executor.set(TouchExecutor::new(layer, Some(dialog), self));
    }

    /// The computer's voice channel, once it starts: a command said by voice listens on in it.
    pub fn hear_with(&self, voice: &Arc<duowave_ears::channel::VoiceChannel>) {
        let _ = self.voice.set(Arc::downgrade(voice));
    }

    /// The gateway starts: the key is watched, the server's quiet counted.
    pub fn start(self: &Arc<Self>) {
        self.watch_key();
        let me = self.me.clone();
        let stop = self.stop.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(QUIET_CHECK) => {}
                    _ = stop.cancelled() => return,
                }
                let Some(service) = me.upgrade() else { return };
                let acting = service.executor.get().and_then(|executor| executor.acting()).is_some();
                let minutes = service.settings().sleep_minutes;
                if !acting
                    && minutes > 0
                    && service.server.view().phase == Phase::Running
                    && service.server.quiet_for() > Duration::from_secs(u64::from(minutes) * 60)
                {
                    tracing::info!(target: "touch", "{minutes} quiet minutes: the Dexter server goes to sleep");
                    service.server.sleep().await;
                }
            }
        });
    }

    /// The gateway stops: a work stops, an install stops, the server ends.
    pub async fn shutdown(&self) {
        self.stop.cancel();
        if let Some(executor) = self.executor.get() {
            executor.stop_all(None);
        }
        if let Some(installing) = &locked(&self.state).installing {
            installing.cancel.cancel();
        }
        if let Some(port) = port::port() {
            port.acting(None);
            port.watch_key(None);
        }
        self.server.shutdown().await;
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn server(&self) -> &Server {
        &self.server
    }

    pub fn settings(&self) -> TouchSettings {
        self.settings.get(&TOUCH_SETTINGS, None).unwrap_or_default()
    }

    pub fn rights(&self) -> TouchRights {
        rights::read(&self.settings)
    }

    /// The rights as a work changed them («Всегда»).
    pub fn save_rights(&self, rights: &TouchRights) {
        if let Err(error) = self.settings.set(&rights::TOUCH_RIGHTS, rights, None) {
            tracing::warn!(target: "touch", "the rights were not saved: {}", error.message);
        }
    }

    /// The person's notes for apps (docs/plans/touch-ux.md, item 10).
    pub fn notes(&self) -> notes::TouchNotes {
        notes::read(&self.settings)
    }

    /// `PUT /api/v1/touch/notes`: the notes whole.
    pub fn set_notes(
        &self,
        body: &serde_json::Value,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<notes::TouchNotes, ApiError> {
        let mut next = notes::changed(body)?;
        next.seen = notes::read(&self.settings).seen;
        self.settings.set(&notes::TOUCH_NOTES, &next, actor)?;
        Ok(next)
    }

    /// A work is in `app`: the notes' sheet offers it (`TouchNotes::saw`).
    pub fn saw(&self, app: &front::App) {
        let mut notes = notes::read(&self.settings);
        if notes.saw(&app.bundle, &app.name) {
            if let Err(error) = self.settings.set(&notes::TOUCH_NOTES, &notes, None) {
                tracing::warn!(target: "touch", "the app a work was in is not kept: {}", error.message);
            }
        }
    }

    /// `PUT /api/v1/touch/rights`.
    pub fn set_rights(
        &self,
        body: &serde_json::Value,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<rights::RightsView, ApiError> {
        let next = rights::changed(self.rights(), body)?;
        self.settings.set(&rights::TOUCH_RIGHTS, &next, actor)?;
        Ok(rights::view(next))
    }

    /// `PUT /api/v1/touch`: the flag, the key, «всё равно», who may call, when the model sleeps, whether a command said
    /// by voice listens on and the screen answers aloud.
    pub fn set_settings(
        &self,
        body: &serde_json::Value,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<(), ApiError> {
        let Some(given) = body.as_object() else {
            return Err(ApiError::bad_request(crate::tr!(touch::screen_control_s)));
        };
        let mut next = self.settings();
        if let Some(on) = given.get("on") {
            next.on = on.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::on_true_or)))?;
        }
        if let Some(tight) = given.get("tightOk") {
            next.tight_ok = tight.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::tightok_true_or)))?;
        }
        if let Some(stations) = given.get("stations") {
            next.stations =
                stations.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::stations_true_or)))?;
        }
        if let Some(phones) = given.get("phones") {
            next.phones = phones.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::phones_true_or)))?;
        }
        if let Some(listen_on) = given.get("listenOn") {
            next.listen_on =
                listen_on.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::listenon_true_or)))?;
        }
        if let Some(aloud) = given.get("aloud") {
            next.aloud = aloud.as_bool().ok_or_else(|| ApiError::bad_request(crate::tr!(touch::aloud_true_or)))?;
        }
        if let Some(minutes) = given.get("sleepMinutes") {
            next.sleep_minutes = minutes
                .as_u64()
                .and_then(|minutes| u32::try_from(minutes).ok())
                .filter(|minutes| *minutes <= SLEEP_MAX)
                .ok_or_else(|| ApiError::bad_request(crate::tr!(touch::sleepminutes_minutes_from)))?;
        }
        if let Some(key) = given.get("key") {
            let key = key.as_str().map(str::trim).filter(|key| !key.is_empty() && key.len() <= 60);
            next.key = key.ok_or_else(|| ApiError::bad_request(crate::tr!(touch::key_name_of)))?.to_string();
        }
        self.settings.set(&TOUCH_SETTINGS, &next, actor)?;
        if !next.on {
            // The switch is turned off: a work that acts stops, by that button (fix 27).
            if let Some(executor) = self.executor.get() {
                executor.stop_all(Some(ActBy::Button));
            }
        }
        self.watch_key();
        Ok(())
    }

    /// The own key is watched while «Управление экраном» is on and the app is here.
    fn watch_key(&self) {
        let Some(port) = port::port() else { return };
        let settings = self.settings();
        port.watch_key(settings.on.then_some(settings.key.as_str()));
    }

    /// This Mac, as it was read last («Проверить снова» reads it again).
    pub async fn machine(&self, again: bool) -> Machine {
        if !again {
            if let Some(machine) = locked(&self.state).machine.clone() {
                return machine;
            }
        }
        let machine = machine::read().await;
        locked(&self.state).machine = Some(machine.clone());
        machine
    }

    /// The page's view.
    pub async fn view(&self) -> TouchView {
        let machine = self.machine(false).await;
        let ready = self.ready_to_act(&page_lang()).is_ok();
        let settings = self.settings();
        let server = self.server.view();
        let installed = install::installed(&self.dir);
        let state = locked(&self.state);
        let step = state.installing.as_ref().map(|installing| installing.step);
        let phase = match () {
            _ if !settings.on => "off",
            _ if step.is_some() => "installing",
            _ if !installed => "missing",
            _ => match server.phase {
                Phase::Asleep => "ready",
                Phase::Starting => "starting",
                Phase::Running => "running",
                Phase::Failed => "failed",
            },
        };
        let error = if step.is_some() { None } else { state.install_error.clone().or(server.error) };
        let thinking = self.dialog.get().and_then(Weak::upgrade).and_then(|dialog| dialog.touch_model()).map(|slot| {
            ThinkingView {
                title: slot.title.clone(),
                cloud: slot.cloud,
                pictures: slot.pictures,
                recipient: work::recipient_line(&slot, &page_lang()),
            }
        });
        let acting = self.executor.get().and_then(|executor| executor.acting());
        TouchView {
            app: port::port().is_some(),
            os: os(),
            settings,
            machine,
            phase,
            step,
            error,
            paused: server.paused,
            sizes: Sizes {
                model: model::total_bytes(),
                environments: install::ENVIRONMENTS_BYTES,
                to_come: install::bytes_to_come(&self.dir),
            },
            permissions: port::permissions(),
            setup: setup_steps(
                os(),
                installed,
                port::permissions(),
                port::port().is_some_and(|port| port.key_problem().is_none()),
            ),
            try_command: crate::talk::pack::of(&page_lang())
                .screen
                .instant
                .scroll_down
                .first()
                .map(|words| words.to_string())
                .unwrap_or_default(),
            thinking,
            key_problem: port::port().and_then(|port| port.key_problem()),
            acting: acting.map(|(target, line, steps)| ActingView {
                target,
                line,
                steps,
                trail: self.executor.get().map(|executor| executor.acting_trail()).unwrap_or_default(),
            }),
            ready,
            outdated: install::outdated(&self.dir),
        }
    }

    /// «Скачать»: the model and its environments come down in the background; the page follows the steps.
    pub async fn install(&self) -> Result<(), String> {
        let machine = self.machine(false).await;
        if let Some(why) = machine.why_not(self.settings().tight_ok, &page_lang()) {
            return Err(why);
        }
        let cancel = {
            let mut state = locked(&self.state);
            if state.installing.is_some() {
                return Ok(());
            }
            let cancel = CancellationToken::new();
            state.installing = Some(Installing { step: Step::Checking, cancel: cancel.clone() });
            state.install_error = None;
            cancel
        };
        let me = self.me.clone();
        tokio::spawn(async move {
            let Some(service) = me.upgrade() else { return };
            let outcome = match crate::speech::tts::managed::find_uv().await {
                Some(uv) => {
                    let step = {
                        let me = me.clone();
                        move |step: Step| {
                            if let Some(service) = me.upgrade() {
                                if let Some(installing) = locked(&service.state).installing.as_mut() {
                                    installing.step = step;
                                }
                            }
                        }
                    };
                    install::install(&service.dir, &uv, &service.http, &step, &cancel).await
                }
                None => Err(crate::tr!(touch::uv_is_missing)),
            };
            let mut state = locked(&service.state);
            state.installing = None;
            match outcome {
                Ok(()) => tracing::info!(target: "touch", "Dexter-1 and its environments are installed"),
                Err(_) if cancel.is_cancelled() => {}
                Err(why) => {
                    tracing::warn!(target: "touch", "the install stopped: {why}");
                    state.install_error = Some(why);
                }
            }
        });
        Ok(())
    }

    /// «Отменить»: what came down stays for the next try.
    pub fn cancel_install(&self) -> bool {
        match &locked(&self.state).installing {
            Some(installing) => {
                installing.cancel.cancel();
                true
            }
            None => false,
        }
    }

    /// «Повторить»: the server's falls and the last error are forgotten.
    pub fn retry(&self) {
        self.server.retry();
        locked(&self.state).install_error = None;
    }

    /// «Удалить модель»: the server ends, and everything «Управление экраном» put on disk goes.
    pub async fn remove(&self) -> Result<(), String> {
        if self.executor.get().and_then(|executor| executor.acting()).is_some() {
            return Err(crate::tr!(touch::screen_control_is));
        }
        if locked(&self.state).installing.is_some() {
            return Err(crate::tr!(touch::model_is_downloading));
        }
        self.server.sleep().await;
        install::remove(&self.dir)?;
        locked(&self.state).install_error = None;
        Ok(())
    }

    /// «Стоп»: the work that acts stops; its end writes the act by `by` (fix 27).
    pub fn stop_acting(&self, by: ActBy) -> bool {
        self.executor.get().is_some_and(|executor| executor.stop_all(Some(by)))
    }

    /// Whether a work may act now; why not, in the words of `lang` (the talk pack's `screen`).
    pub fn ready_to_act(&self, lang: &str) -> Result<(), String> {
        let words = crate::talk::pack::of(lang).screen;
        let settings = self.settings();
        if !settings.on {
            return Err(words.off.into());
        }
        if port::port().is_none() {
            return Err(words.app_only.into());
        }
        let machine = locked(&self.state).machine.clone();
        if let Some(why) = machine.and_then(|machine| machine.why_not(settings.tight_ok, lang)) {
            return Err(why);
        }
        if locked(&self.state).installing.is_some() {
            return Err(words.downloading.into());
        }
        if !install::installed(&self.dir) {
            let why = if install::outdated(&self.dir) { words.outdated } else { words.not_downloaded };
            return Err(why.into());
        }
        if !port::permissions().all() {
            return Err(words.permissions.into());
        }
        Ok(())
    }

    /// A command for the screen by voice, from the page or a key: an instant command done at once (nothing said, no
    /// work: an empty id), else a work; or why not — in the language the person is answered in (their phrase's, else
    /// the device's).
    pub async fn command(&self, origin: Origin, text: &str) -> Result<(String, String), String> {
        let Some(executor) = self.executor.get() else {
            let lang = origin.language.as_deref().unwrap_or(crate::locale::SOURCE);
            return Err(crate::talk::pack::of(lang).screen.unavailable.into());
        };
        let lang = executor.lang_of(&origin);
        if let Some(done) = self.instant(text, lang).await {
            return done.map(|said| (said, String::new()));
        }
        self.ready_to_act(lang)?;
        executor.begin(origin, text, lang)
    }

    /// The try of the window of first steps (docs/plans/screenwave-look.md, decision 5): an instant command, made on
    /// the app behind DuoWave's window. DuoWave steps aside for it — ScreenWave never acts in DuoWave itself — and
    /// comes back once the person has seen it done. No model and no Screen Recording: an instant command needs neither.
    pub async fn setup_try(&self, origin: Origin, text: &str) -> Result<(), String> {
        let lang = origin.language.as_deref().unwrap_or(crate::locale::SOURCE);
        let words = crate::talk::pack::of(lang).screen;
        let Some(executor) = self.executor.get() else { return Err(words.unavailable.into()) };
        let lang = executor.lang_of(&origin);
        let words = crate::talk::pack::of(lang).screen;
        if instant::of_packs().parse(text).is_none() {
            return Err(words.unavailable.into());
        }
        let Some(port) = port::port() else { return Err(words.app_only.into()) };
        port.step_aside(true);
        tokio::time::sleep(ASIDE_SETTLES).await;
        let done = self.instant(text, lang).await.map(|done| done.map(|_| ()));
        tokio::time::sleep(ASIDE_SEEN).await;
        port.step_aside(false);
        done.unwrap_or_else(|| Err(words.unavailable.into()))
    }

    /// «Попробовать без нажатий» (docs/plans/touch-ux.md, item 9): one planning round on the real screen, its presses
    /// drawn and none made. What DuoWave says, and the work.
    pub fn try_command(&self, origin: Origin, text: &str) -> Result<(String, String), String> {
        let Some(executor) = self.executor.get() else {
            let lang = origin.language.as_deref().unwrap_or(crate::locale::SOURCE);
            return Err(crate::talk::pack::of(lang).screen.unavailable.into());
        };
        let lang = executor.lang_of(&origin);
        self.ready_to_act(lang)?;
        executor.begin_as(origin, text, lang, show::Mode::Try)
    }

    /// An instant command (docs/plans/touch-ux.md, item 6): done at once with no model and no Dexter, by the same
    /// rights as a work's step. None — it is not one, or it needs what only a work has (a question, a browser in front,
    /// the mouse a work holds): the planner has it.
    async fn instant(&self, text: &str, lang: &str) -> Option<Result<String, String>> {
        let command = instant::of_packs().parse(text)?;
        let executor = self.executor.get()?;
        if executor.acting().is_some() {
            return None;
        }
        let words = crate::talk::pack::of(lang).screen;
        if !self.settings().on {
            return Some(Err(words.off.into()));
        }
        let Some(port) = port::port() else { return Some(Err(words.app_only.into())) };
        if !port::permissions().accessibility {
            return Some(Err(words.permissions.into()));
        }
        let command = locked(&self.state).last.resolve(command, std::time::Instant::now())?;
        let rights = self.rights();
        let started = std::time::Instant::now();
        let opened = matches!(command, instant::Command::Open(_));
        let (app, done) = match command {
            instant::Command::Open(name) => {
                let app = front::resolve(&name).await?;
                match rights.opening(&app, false) {
                    Verdict::Go => {}
                    Verdict::Ask => return None,
                    Verdict::Refuse(why) => return Some(Err(why)),
                }
                let done = front::open(&app).await;
                (Some(app), done)
            }
            command => {
                let app = front::front().await;
                match rights.in_app(app.as_ref(), false) {
                    Verdict::Go => {}
                    Verdict::Ask => return None,
                    Verdict::Refuse(why) => return Some(Err(why)),
                }
                let done = match command {
                    instant::Command::Scroll(notches) => port.scroll(notches),
                    instant::Command::Keys(keys) => match port.keys_held(keys) {
                        Some(held) => return Some(Err(crate::talk::pack::fill(words.held, &[("name", held.name())]))),
                        None => port.press_keys(keys),
                    },
                    instant::Command::BrowserKeys(keys) => {
                        if !app.as_ref().is_some_and(|app| instant::BROWSERS.contains(&app.bundle.as_str())) {
                            return None;
                        }
                        port.press_keys(keys)
                    }
                    instant::Command::Open(_) | instant::Command::Again { .. } => return None,
                };
                (app, done)
            }
        };
        executor.instant_done(text, app.as_ref(), done.is_err(), started.elapsed());
        // Its short answer in the phrase's language (fix 12 of docs/plans/continuous-talk-b9-fixes.md): the app opened,
        // or done.
        let said = match (opened, &app) {
            (true, Some(app)) => words
                .instant_opened
                .map(|line| crate::talk::pack::fill(line, &[("app", &app.name)]))
                .unwrap_or_default(),
            _ => words.instant_done.unwrap_or_default().to_string(),
        };
        Some(done.map(|()| said))
    }
}

/// The language of the page and of the answers to its requests: the request's, else the household's.
pub fn page_lang() -> String {
    crate::locale::text::language_now().unwrap_or_else(|| crate::locale::SOURCE.to_string())
}

/// The talk's socket (talk/touch.rs): a phrase said by «Управление экраном»'s key becomes a work here.
impl crate::talk::touch::TouchSocket for TouchService {
    fn begin<'a>(
        &'a self,
        origin: Origin,
        text: &'a str,
    ) -> futures::future::BoxFuture<'a, Result<(String, String), String>> {
        Box::pin(self.command(origin, text))
    }

    fn stop(&self, by: ActBy) -> bool {
        self.stop_acting(by)
    }

    fn stations(&self) -> bool {
        let settings = self.settings();
        settings.on && settings.stations
    }

    fn phones(&self) -> bool {
        let settings = self.settings();
        settings.on && settings.phones
    }

    fn acting(&self) -> Option<crate::talk::touch::Acting> {
        self.executor.get()?.acting_now()
    }

    fn held(&self) -> Option<crate::talk::touch::Acting> {
        self.executor.get()?.held_now()
    }

    fn listen_on(&self) {
        if !self.settings().listen_on {
            return;
        }
        if let Err(why) = self.ready_to_act(&page_lang()) {
            tracing::info!(target: "touch", "a command said by voice does not listen on: {why}");
            return;
        }
        if let Some(voice) = self.voice.get().and_then(Weak::upgrade) {
            voice.listen_on(crate::talk::touch::PART);
        }
    }

    fn aloud(&self) -> bool {
        self.settings().aloud
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_has_five_steps_of_enabling_and_other_systems_three() {
        let none = port::Permissions { accessibility: false, screen_recording: false };
        let ids = |steps: Vec<SetupStep>| steps.into_iter().map(|step| step.id).collect::<Vec<_>>();
        assert_eq!(ids(setup_steps("mac", false, none, false)), ["model", "screen", "access", "key", "try"]);
        assert_eq!(ids(setup_steps("windows", false, none, false)), ["model", "key", "try"]);
        let mac = setup_steps("mac", true, port::Permissions { accessibility: true, screen_recording: false }, true);
        let done: Vec<bool> = mac.iter().map(|step| step.done).collect();
        assert_eq!(done, [true, false, true, true, false], "the try is the window's own");
    }

    #[test]
    fn stored_settings_without_new_fields_read_with_their_defaults() {
        let settings: TouchSettings = serde_json::from_value(serde_json::json!({"on": true})).unwrap();
        assert_eq!(
            settings,
            TouchSettings { on: true, key: KEY_DEFAULT.into(), tight_ok: false, ..TouchSettings::default() }
        );
        assert_eq!(settings.sleep_minutes, SLEEP_DEFAULT);
        assert!(settings.listen_on && settings.aloud, "a command listens on and the screen answers aloud");
    }
}
