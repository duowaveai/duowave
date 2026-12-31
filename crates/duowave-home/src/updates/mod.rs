//! Updates (new in the Rust gateway): the gateway learns of a new version from the release feed, offers it — in the
//! panel and, in the desktop app, in the tray menu — and installs it only when a person with `system.update` agrees.
//! An urgent release is the exception: the feed marks the versions it fixes (critical_below), and a gateway below
//! that installs it by itself on its next check (UPDATE_AUTO_CRITICAL turns that off) — the people who never open the
//! panel get the fix too. A gateway that something else manages (the desktop app, a Docker image, a Home Assistant
//! add-on) offers the update and leaves installing it to that manager: the app installs through its own updater (a
//! hook it sets, urgent releases included), an image or an add-on is updated where it came from.
//!
//! The feed is not signed, the archives are: each carries release.json with its version and platform, under the same
//! signature as the program, and a gateway installs an archive only as that very version, built for it, and newer
//! than its own (`install::check_release`) — a feed in the wrong hands cannot take it back to an older release.
//! Feed and archives come over https only (`feed::secure`).

pub mod feed;
pub mod home;
pub mod incoming;
pub mod install;
pub mod take;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod trial;
/// The releases' and the catalog's signatures: the base floor's (utils/verify.rs), the catalog checks its feeds too.
pub use crate::utils::verify;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::routing::{get, post};
use axum::Router;
use futures::future::BoxFuture;
use minisign_verify::PublicKey;
use serde::Serialize;

use crate::config::Config;
use crate::core::events::{EventBus, GatewayEvent};
use crate::core::identity::permissions::{STATION_VIEW, SYSTEM_UPDATE};
use crate::placement::station_fs::{self, StationFs};
use crate::placement::PlacementService;
use crate::platform::http::{ok, ApiError, ApiResult, Caller, Uses};
use crate::utils::time::now_iso;

pub use feed::{Asset, Feed};
use incoming::{Incoming, PausedApps};

crate::route_needs!(Arc<crate::placement::PlacementService>, Arc<UpdatesService>);

/// The feed this build checks when UPDATE_FEED_URL is not set: given at build time (the release workflow names the
/// repository's latest.json), none in a local build.
const BUILT_IN_FEED: Option<&str> = option_env!("DUOWAVE_UPDATE_FEED");

/// The release feed this gateway reads: UPDATE_FEED_URL, else the one built in.
pub fn feed_url(config: &Config) -> Option<String> {
    config.updates.feed_url.clone().or(BUILT_IN_FEED.filter(|url| !url.is_empty()).map(str::to_string))
}

/// What an update on the station asks of the rest of the gateway (src/updates/trial.rs): whether the station is quiet
/// now, and its apps switched off for a while and back.
pub trait StationHooks: Send + Sync {
    /// Nobody talks to the station and nothing plays: the gateway may restart for a moment.
    fn quiet(&self) -> bool;
    /// The station's apps switched off for the trial, not as the owner's choice: their memory back. The ids.
    fn pause_apps(&self) -> BoxFuture<'static, Vec<String>>;
    /// They may start again.
    fn resume_apps(&self);
}

/// Installs a version through whoever manages this gateway: the desktop app's updater.
pub trait Installer: Send + Sync {
    /// `progress` is the panel's window on it: what came down so far, then the install, then the restart.
    fn install(&self, version: String, progress: Arc<InstallProgress>) -> BoxFuture<'static, Result<(), String>>;

    /// The version of what gets installed, when it is not this gateway's own: the app's. The feed is the app's, so
    /// it is compared with the app's version — the gateway inside has its own crate version, and a release that
    /// moves one and not the other would otherwise offer the same app again and again.
    fn version(&self) -> Option<String> {
        None
    }
}

/// A download that has brought nothing for this long is given up: the panel says so and offers to try again.
pub const STALL_LIMIT: Duration = Duration::from_secs(60);

/// What a download that brought nothing for `STALL_LIMIT` says.
pub fn stalled_error() -> String {
    crate::tr!(placement::download_stands_still)
}

/// How an install goes, for the panel's update window (owner 03.12: «Обновить» on a Windows computer showed nothing for
/// minutes while 110 MB came from GitHub). Whoever installs moves it: the app's updater, or this gateway's own download.
#[derive(Debug, Default)]
pub struct InstallProgress {
    /// 0 downloading, 1 installing, 2 restarting.
    stage: AtomicU8,
    done: AtomicU64,
    /// 0: the size is not known.
    total: AtomicU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallStage {
    Download,
    Install,
    Restart,
}

/// What the panel shows of an install under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgressView {
    pub stage: InstallStage,
    /// Bytes down so far.
    pub done: u64,
    /// The whole download's size, when the server said it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

impl InstallProgress {
    /// `chunk` more bytes came; `total` is the whole size when known.
    pub fn downloaded(&self, chunk: u64, total: Option<u64>) {
        self.done.fetch_add(chunk, Ordering::Relaxed);
        if let Some(total) = total.filter(|total| *total > 0) {
            self.total.store(total, Ordering::Relaxed);
        }
    }

    /// Downloaded and checked: now it is put in place.
    pub fn installing(&self) {
        self.stage.store(1, Ordering::Relaxed);
    }

    /// In place: the app restarts as the new version.
    pub fn restarting(&self) {
        self.stage.store(2, Ordering::Relaxed);
    }

    /// Bytes down so far.
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    fn reset(&self) {
        self.stage.store(0, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
        self.total.store(0, Ordering::Relaxed);
    }

    pub fn view(&self) -> InstallProgressView {
        InstallProgressView {
            stage: match self.stage.load(Ordering::Relaxed) {
                0 => InstallStage::Download,
                1 => InstallStage::Install,
                _ => InstallStage::Restart,
            },
            done: self.done(),
            total: Some(self.total.load(Ordering::Relaxed)).filter(|total| *total > 0),
        }
    }

    /// Ends when the download has brought nothing for `limit`: raced against the download, it gives a stuck one up.
    pub async fn stalled(&self, limit: Duration) {
        let step = Duration::from_secs(1).min(limit);
        let mut seen = self.done();
        let mut still = Duration::ZERO;
        loop {
            tokio::time::sleep(step).await;
            let now = self.done();
            if now == seen {
                still += step;
                if still >= limit {
                    return;
                }
            } else {
                seen = now;
                still = Duration::ZERO;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Urgent for this version (`feed::is_critical`): the panel says so loudly, and a gateway that installs its own
    /// updates installs it by itself.
    pub critical: bool,
    #[serde(skip)]
    asset: Option<Asset>,
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current: String,
    /// This build's key in the feed.
    pub platform: String,
    /// Whether there is a feed to check.
    pub feed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    pub available: Option<Offer>,
    /// The version installed here as the feed tells of it, while it is the newest: «Что нового в этой версии».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<Offer>,
    pub installing: bool,
    /// How the install goes: what came down so far, then the install, then the restart. Not during a trial on the
    /// station (`trial` says how that goes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<InstallProgressView>,
    /// The version whose install did not go: `error` says why then, and not why the feed did not answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// desktop, docker, home-assistant: who installs updates of this gateway.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<String>,
    /// Whether «Обновить» can install the offered version here.
    pub can_install: bool,
    /// Whether an urgent release installs here by itself: UPDATE_AUTO_CRITICAL is on and this gateway (or the app
    /// around it) installs its own updates. Off in Docker, Home Assistant, a package: there the panel says what to do.
    /// Off too on a station where the offered version did not go before (`waits_for_a_click`).
    pub auto_critical: bool,
    /// What to do instead, when the gateway cannot install it itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// On the station: the new version tried from memory now (src/updates/trial.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial: Option<trial::TrialView>,
    /// On the station that its computer updates (`pc`): «Поставить без компьютера» may install the offered version
    /// from the feed here, by that button only (owner 20.11: the computer away for a week).
    pub can_install_alone: bool,
}

/// What this gateway knows of releases for itself. The computer that updates a station's gateway decides by it what
/// «Обновить колонку» does (src/placement/watch.rs): it gives the station only its own build, so a newer release goes
/// to this computer first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnRelease {
    /// The version installed here (the app's, in the desktop app).
    pub current: String,
    /// A newer version the feed offers here.
    pub offer: Option<String>,
    /// The feed's urgent floor (`critical_below`) as last read: a version below it should not wait for a click.
    pub critical_below: Option<String>,
    /// Ok — «Обновить» installs here (the app's updater, or this gateway itself); Err — what to do instead.
    pub installs_itself: Result<(), String>,
    /// Whether there is a feed to check at all.
    pub feed: bool,
    pub checked_at: Option<String>,
    /// Why the feed did not answer last time.
    pub error: Option<String>,
    /// An install of this gateway's own update is under way.
    pub installing: bool,
    /// UPDATE_AUTO_CRITICAL: an urgent release installs without a click — here, and on the station this computer updates.
    pub auto_critical: bool,
}

/// Where an update on the station finds its files, which program runs, and how the gateway becomes the new one: the
/// station's own (`StationFs::real`, the running program, exec). A test gives its own folder, program and «restart»,
/// so an update on the station runs whole there without the test's own program being replaced or exec'd.
#[derive(Clone, Default)]
pub struct StationEnv {
    pub root: Option<PathBuf>,
    pub running: Option<PathBuf>,
    #[allow(clippy::type_complexity)]
    pub restart: Option<Arc<dyn Fn(&Path, &[String]) -> std::io::Error + Send + Sync>>,
}

#[derive(Default)]
struct Progress {
    checked_at: Option<String>,
    available: Option<Offer>,
    /// The version installed here, when the feed's newest is that one.
    latest: Option<Offer>,
    installing: bool,
    /// Why the feed did not answer; the next check that reads it clears this.
    error: Option<String>,
    /// The install that failed — its version and why. A check of the feed keeps it (it is not the feed's error);
    /// another version offered, or the next install, clears it.
    failed: Option<(String, String)>,
    /// The last version announced on the event bus: each is announced once.
    announced: Option<String>,
    /// On the station: the new version tried from memory now.
    trial: Option<trial::TrialView>,
    /// The feed's urgent floor as the last check read it (`OwnRelease`).
    critical_below: Option<String>,
}

pub struct UpdatesService {
    current: String,
    platform: String,
    feed_url: Option<String>,
    /// The keys a release's signature may carry (one per line of updates.pub — a rotation adds its key).
    keys: Result<Vec<PublicKey>, String>,
    /// desktop, docker, home-assistant, pc (the computer that installed the station's gateway), yam, yse.
    managed_by: std::sync::RwLock<Option<String>>,
    /// The gateway on the station: its updates come from the computer, from the feed, or from its package (yam).
    station: std::sync::atomic::AtomicBool,
    downloads: PathBuf,
    check_every: Option<Duration>,
    /// UPDATE_AUTO_CRITICAL.
    auto_critical: bool,
    events: EventBus,
    state: Mutex<Progress>,
    /// How the install under way goes (`UpdateStatus::progress`).
    progress: Arc<InstallProgress>,
    installer: OnceLock<Arc<dyn Installer>>,
    /// The memory the system and Alice keep (PLUGINS_RESERVE_MB): a trial from memory leaves it.
    memory_reserve_kb: u64,
    /// The rest of the gateway, for an update on the station: set once it stands.
    hooks: OnceLock<Arc<dyn StationHooks>>,
    /// What this start found of a trial on the station (`set_station`), acted on at `start_on_station`.
    at_start: Mutex<Option<trial::AtStart>>,
    /// The station's files, the running program and the restart: the real ones unless a test set its own.
    station_env: OnceLock<StationEnv>,
    /// The home's database, whose hold (a move of the hub, docs/plans/self-host.md, 2.3) an urgent release waits out:
    /// a restart would cut the move.
    held_by: OnceLock<Arc<crate::storage::Db>>,
    /// «Обновить всё» over the devices of the home (home/mod.rs).
    home: Arc<home::Shared>,
}

impl UpdatesService {
    pub fn new(config: &Config, events: EventBus) -> UpdatesService {
        let managed_by = config
            .placement
            .managed_by
            .clone()
            .or_else(|| std::env::var("DUOWAVE_MANAGED").ok())
            .filter(|value| !value.is_empty())
            .or_else(|| {
                if std::path::Path::new("/.dockerenv").exists() {
                    Some("docker".into())
                } else if std::env::var_os("SUPERVISOR_TOKEN").is_some() {
                    Some("home-assistant".into())
                } else {
                    None
                }
            });
        let downloads = match &config.data_dir {
            Some(dir) => dir.join("updates"),
            None => std::env::temp_dir().join("duowave-updates"),
        };
        UpdatesService {
            current: env!("CARGO_PKG_VERSION").to_string(),
            platform: feed::platform_key(),
            feed_url: feed_url(config),
            keys: verify::public_keys(config.updates.public_key.as_deref().unwrap_or(verify::BUILT_IN_KEY)),
            managed_by: std::sync::RwLock::new(managed_by),
            station: std::sync::atomic::AtomicBool::new(false),
            downloads,
            check_every: (config.updates.check_hours > 0)
                .then(|| Duration::from_secs(config.updates.check_hours * 3600)),
            auto_critical: config.updates.auto_critical,
            events,
            state: Mutex::new(Progress::default()),
            progress: Arc::default(),
            installer: OnceLock::new(),
            // The trial of a new version from memory keeps the full reserve the Lite 2 proved (40 MB) unless
            // PLUGINS_RESERVE_MB says otherwise: the apps' smaller reserve on a smaller station is not for it.
            memory_reserve_kb: config.plugins.reserve_mb.unwrap_or(crate::plugins::budget::RESERVE_MAX_MB) * 1024,
            hooks: OnceLock::new(),
            at_start: Mutex::new(None),
            station_env: OnceLock::new(),
            held_by: OnceLock::new(),
            home: Arc::default(),
        }
    }

    /// A test's own station: its folder, the program said to run, and a «restart» that does not exec.
    #[cfg(test)]
    pub fn set_station_env(&self, env: StationEnv) {
        let _ = self.station_env.set(env);
    }

    fn fs(&self) -> StationFs {
        match self.station_env.get().and_then(|env| env.root.as_deref()) {
            Some(root) => StationFs::at(root),
            None => StationFs::real(),
        }
    }

    fn running(&self) -> std::io::Result<PathBuf> {
        match self.station_env.get().and_then(|env| env.running.clone()) {
            Some(program) => Ok(program),
            None => std::env::current_exe(),
        }
    }

    /// Becomes `program` (exec), started as this one was: returns only when that failed.
    fn restart(&self, program: &Path) -> std::io::Error {
        self.become_program(program, &std::env::args().skip(1).collect::<Vec<_>>())
    }

    fn become_program(&self, program: &Path, args: &[String]) -> std::io::Error {
        match self.station_env.get().and_then(|env| env.restart.clone()) {
            Some(restart) => restart(program, args),
            None => install::become_program(program, args),
        }
    }

    /// Whether nobody uses the station now, for the computer that updates it; None off the station.
    pub fn quiet(&self) -> Option<bool> {
        self.on_station().then(|| self.hooks.get().map(|hooks| hooks.quiet())).flatten()
    }

    /// The desktop app installs through its own updater.
    /// The version the feed is compared with: the installer's (the app's) when it names one, else this gateway's.
    fn current(&self) -> String {
        self.installer.get().and_then(|installer| installer.version()).unwrap_or_else(|| self.current.clone())
    }

    pub fn set_installer(&self, installer: Arc<dyn Installer>) {
        let _ = self.installer.set(installer);
    }

    /// The gateway on the station: who updates it (the station's mark: pc, yam, yse), and the station's own checks.
    /// What this start is to a trial of a new version is read here, before the apps start: the trial with the apps
    /// switched off does not start them (`holds_apps`).
    pub fn set_station(&self, managed_by: Option<String>) {
        self.station.store(true, std::sync::atomic::Ordering::Relaxed);
        if managed_by.is_some() {
            *self.managed_by.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = managed_by;
        }
        let fs = self.fs();
        let found = self.running().ok().map(|running| {
            trial::at_start(fs.trial(), &running, &fs.program_on_disk(), &self.current, fs.boot_id().as_deref())
        });
        *self.at_start.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = found;
    }

    pub fn set_station_hooks(&self, hooks: Arc<dyn StationHooks>) {
        let _ = self.hooks.set(hooks);
    }

    /// This process is a trial for which the station's apps were switched off: they do not start until the gateway
    /// restarts from the disk.
    pub fn holds_apps(&self) -> bool {
        matches!(
            self.at_start.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref(),
            Some(trial::AtStart::Trying(mark)) if mark.apps_paused
        )
    }

    fn managed(&self) -> Option<String> {
        self.managed_by.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn on_station(&self) -> bool {
        self.station.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn status(&self) -> UpdateStatus {
        let state = self.state.lock().unwrap();
        let (can_install, hint) = self.how_to_install();
        UpdateStatus {
            current: self.current(),
            platform: self.platform.clone(),
            feed: self.feed_url.is_some(),
            checked_at: state.checked_at.clone(),
            available: state.available.clone(),
            latest: state.latest.clone(),
            installing: state.installing || state.trial.is_some(),
            progress: (state.installing && state.trial.is_none()).then(|| self.progress.view()),
            failed: state.failed.as_ref().map(|(version, _)| version.clone()),
            error: state
                .failed
                .as_ref()
                .map(|(version, error)| crate::tr!(placement::version_version_was, version = version, error = error))
                .or_else(|| state.error.clone()),
            managed_by: self.managed(),
            can_install: can_install && state.available.is_some() && !state.installing && state.trial.is_none(),
            auto_critical: self.auto_critical
                && can_install
                && !state.available.as_ref().is_some_and(|offer| self.waits_for_a_click(&offer.version)),
            hint,
            trial: state.trial.clone(),
            can_install_alone: self.alone_allowed()
                && state.available.as_ref().is_some_and(|offer| offer.asset.is_some())
                && !state.installing
                && state.trial.is_none(),
        }
    }

    /// On the station every try of an update stops the gateway, so a version that did not go there is not tried by
    /// itself at each check: one that fell on its trial, or whose program does not run, waits for «Обновить» or for
    /// the next version; one stopped by something else (memory, room on the disk, a cut) is tried again a day later.
    /// The computer leaves a fallen version alone the same way (`failed_on_trial` in placement/watch.rs).
    fn waits_for_a_click(&self, version: &str) -> bool {
        if !self.on_station() {
            return false;
        }
        let fs = self.fs();
        if fs.trial_failed().is_some_and(|failed| failed.version == version && failed.crashed()) {
            return true;
        }
        fs.not_taken().filter(|not_taken| not_taken.version == version).is_some_and(|not_taken| {
            matches!(not_taken.why, take::Why::Program { .. })
                || chrono::DateTime::parse_from_rfc3339(&not_taken.at).is_ok_and(|at| {
                    let since = chrono::Utc::now().signed_duration_since(at);
                    since >= chrono::Duration::zero() && since < chrono::Duration::days(1)
                })
        })
    }

    /// The gateway on the station that its computer updates (`pc`), with the key to check a release: it may install
    /// the offered version from the feed itself — by «Поставить без компьютера» only, never by itself (owner 20.11).
    fn alone_allowed(&self) -> bool {
        self.on_station() && self.managed().as_deref() == Some("pc") && self.keys.is_ok()
    }

    /// What this gateway knows of releases for itself (`OwnRelease`).
    pub fn own_release(&self) -> OwnRelease {
        let state = self.state.lock().unwrap();
        let (installs, hint) = self.how_to_install();
        OwnRelease {
            current: self.current(),
            offer: state.available.as_ref().map(|offer| offer.version.clone()),
            critical_below: state.critical_below.clone(),
            installs_itself: if installs {
                Ok(())
            } else {
                Err(hint.unwrap_or_else(|| crate::tr!(placement::updates_can_t)))
            },
            feed: self.feed_url.is_some(),
            checked_at: state.checked_at.clone(),
            error: state.error.clone(),
            installing: state.installing,
            auto_critical: self.auto_critical,
        }
    }

    fn how_to_install(&self) -> (bool, Option<String>) {
        if self.installer.get().is_some() {
            return (true, None);
        }
        match self.managed().as_deref() {
            Some("pc") => (false, Some(crate::tr!(placement::duowave_on_speaker_is))),
            Some("yam") => (false, Some(crate::tr!(placement::duowave_was_installed))),
            Some("yse") => (false, Some(crate::tr!(placement::duowave_was_installed_through))),
            Some("docker") => (false, Some(crate::tr!(placement::update_image_docker))),
            Some("home-assistant") => (false, Some(crate::tr!(placement::update_add_on))),
            Some("desktop") => (false, Some(crate::tr!(placement::update_app_from))),
            Some(other) => (false, Some(crate::tr!(placement::this_duowave_is, other = other))),
            None if self.keys.is_err() => (false, Some(crate::tr!(placement::there_is_no_update))),
            None => (true, None),
        }
    }

    /// Reads the feed and offers what is newer than this version.
    pub async fn check(&self) -> Result<UpdateStatus, ApiError> {
        let Some(url) = self.feed_url.clone() else {
            return Ok(self.status());
        };
        let current = self.current();
        let outcome = ask_feed(&url, &current).await;
        let announce = {
            let mut state = self.state.lock().unwrap();
            state.checked_at = Some(now_iso());
            match outcome {
                Ok(feed) => {
                    state.error = None;
                    state.critical_below = feed.critical_below.clone();
                    let release = Offer {
                        version: feed.version.trim_start_matches('v').to_string(),
                        notes: feed.notes.clone(),
                        date: feed.pub_date.clone(),
                        critical: feed::is_critical(&feed, &current),
                        asset: feed.platforms.get(&self.platform).cloned(),
                    };
                    let newer = feed::is_newer(&release.version, &current);
                    state.latest = (!newer && release.version == current).then(|| release.clone());
                    state.available = newer.then_some(release);
                }
                Err(error) => state.error = Some(error),
            }
            if state
                .failed
                .as_ref()
                .is_some_and(|(version, _)| state.available.as_ref().map(|offer| &offer.version) != Some(version))
            {
                state.failed = None;
            }
            let fresh = state
                .available
                .as_ref()
                .filter(|offer| state.announced.as_deref() != Some(offer.version.as_str()))
                .map(|offer| (offer.version.clone(), offer.notes.clone()));
            if let Some((version, _)) = &fresh {
                state.announced = Some(version.clone());
            }
            fresh
        };
        if let Some((version, notes)) = announce {
            tracing::info!("update: version {version} is offered");
            self.events.emit(GatewayEvent::UpdateAvailable { version, notes });
        }
        Ok(self.status())
    }

    /// Starts installing the offered version; the status says how it goes. Answers at once.
    pub fn install(self: &Arc<Self>) -> Result<UpdateStatus, ApiError> {
        let (can_install, hint) = self.how_to_install();
        if !can_install {
            return Err(ApiError::conflict(hint.unwrap_or_else(|| crate::tr!(placement::updates_can_t))));
        }
        self.start_install(self.installer.get().cloned())
    }

    /// «Обновить» of a person here, whoever installs: a station whose computer is not in the home takes it from the feed.
    fn install_pressed(self: &Arc<Self>) -> Result<UpdateStatus, ApiError> {
        if self.alone_allowed() {
            self.install_alone()
        } else {
            self.install()
        }
    }

    /// «Поставить без компьютера» on the station that its computer updates (owner 20.11): the offered version from the
    /// feed, checked as every update is (the signature, the release's own version and platform) and tried from memory
    /// the station's way — what the computer would send it, fetched by the station itself. Only by this button: the
    /// station never installs alone by itself. Answers at once; the status says how it goes.
    pub fn install_alone(self: &Arc<Self>) -> Result<UpdateStatus, ApiError> {
        if !self.alone_allowed() {
            return Err(ApiError::conflict(crate::tr!(placement::only_duowave_on)));
        }
        if let Some(offer) = self.state.lock().unwrap().available.as_ref().filter(|offer| offer.asset.is_none()) {
            return Err(ApiError::conflict(crate::tr!(
                placement::release_version_has_no,
                version = offer.version,
                platform = self.platform
            )));
        }
        self.start_install(None)
    }

    /// The offered version installed by `installer` (the app's updater), else here; the status follows it.
    fn start_install(self: &Arc<Self>, installer: Option<Arc<dyn Installer>>) -> Result<UpdateStatus, ApiError> {
        let offer = {
            let mut state = self.state.lock().unwrap();
            if state.installing {
                return Err(ApiError::conflict(crate::tr!(placement::update_is_already)));
            }
            let Some(offer) = state.available.clone() else {
                return Err(ApiError::conflict(crate::tr!(placement::there_is_no_new)));
            };
            state.installing = true;
            state.error = None;
            state.failed = None;
            self.progress.reset();
            offer
        };
        let service = self.clone();
        tokio::spawn(async move {
            let result = match installer {
                Some(installer) => installer.install(offer.version.clone(), service.progress.clone()).await,
                None => service.install_here(&offer, true).await,
            };
            let mut state = service.state.lock().unwrap();
            state.installing = false;
            if let Err(error) = result {
                tracing::warn!("update {}: {error}", offer.version);
                state.failed = Some((offer.version, error));
            }
        });
        Ok(self.status())
    }

    /// Downloads, checks and puts the new program in place, then starts it. On the station the way of
    /// `install_on_station`: tried from memory first.
    async fn install_here(self: &Arc<Self>, offer: &Offer, restart: bool) -> Result<(), String> {
        let asset = offer.asset.as_ref().ok_or_else(|| {
            crate::tr!(placement::release_version_has_no, version = offer.version, platform = self.platform)
        })?;
        let keys = self.keys.as_ref().map_err(Clone::clone)?;
        if self.on_station() && restart {
            // Into a file, not the heap: the process that puts it in finds it there (updates/take.rs).
            let mut incoming = Incoming::new(&self.fs().updates_dir(), install::MAX_DOWNLOAD as u64)?;
            tokio::select! {
                down = install::download_into(&asset.url, Some(&self.progress), |chunk| incoming.write(chunk)) => down?,
                () = self.progress.stalled(STALL_LIMIT) => return Err(stalled_error()),
            }
            self.progress.installing();
            // `start_install` marked the install begun already: the station's way goes on from there (before 20.11 it
            // was begun twice, and every update of the station from the feed ended «Обновление уже ставится»).
            let (service, offer) = (self.clone(), offer.clone());
            let signature = asset.signature.clone();
            return tokio::task::spawn_blocking(move || {
                service.check_archive(&offer.version, &incoming, &signature)?;
                service.station_install(&offer.version, incoming, false).map(|_| ()).map_err(|error| error.message)
            })
            .await
            .map_err(|error| error.to_string())?;
        }
        let archive = tokio::select! {
            archive = install::download_seen(&asset.url, Some(&self.progress)) => archive?,
            () = self.progress.stalled(STALL_LIMIT) => return Err(stalled_error()),
        };
        self.progress.installing();
        verify::verify_any(keys, &archive, &asset.signature)?;
        install::check_release(&archive, &self.platform, &offer.version, &self.current())?;
        // A copy of the archive beside the data, where there is room for it: not on the station.
        if !self.on_station() {
            std::fs::create_dir_all(&self.downloads)
                .map_err(|error| format!("{}: {error}", self.downloads.display()))?;
            let _ = std::fs::write(self.downloads.join(format!("duowave-{}.tar.gz", offer.version)), &archive);
        }
        let current = self.running().map_err(|error| format!("the running program: {error}"))?;
        if self.on_station() {
            install::remove_leftovers(&current);
            let room = trial::Room::on_station(&self.fs(), &archive, &current, self.memory_reserve_kb)?;
            if room.free_kb.unwrap_or(u64::MAX) < room.disk_beside() {
                return Err(room.no_room_beside());
            }
        }
        let previous = install::replace_from_archive(&current, &archive, install::program_name())?;
        if self.on_station() {
            // The service's safety net may bring the one before back if this one does not come up.
            self.fs().mark_updated(&offer.version);
        }
        tracing::info!(
            "update {} installed; the one before is {} — starting the new one",
            offer.version,
            previous.display()
        );
        if !restart {
            return Ok(());
        }
        self.progress.restarting();
        // Give the answer to the panel a moment to leave, then become the new program.
        tokio::time::sleep(Duration::from_millis(500)).await;
        Err(format!("restart: {}", self.restart(&current)))
    }

    /// The archives of updates a gateway once kept beside its data: none on the station any more. The bytes freed.
    fn remove_downloads(&self) -> u64 {
        std::fs::read_dir(&self.downloads)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_name().to_str().is_some_and(|name| name.ends_with(".tar.gz")))
            .map(|entry| install::remove_counted(&entry.path()))
            .sum()
    }

    /// The archive the computer sends (`POST /api/v1/updates/archive`), received into a file: on the station into its
    /// memory, where the process that puts it in finds it (updates/take.rs). Its apps give theirs back when there is
    /// little; with none left even so, it is refused for memory before the gateway stops for anything.
    pub async fn receive(
        &self,
        length: Option<u64>,
        mut body: impl futures::Stream<Item = Result<axum::body::Bytes, axum::Error>> + Unpin,
    ) -> Result<Incoming, ApiError> {
        use futures::StreamExt as _;
        let dir =
            if self.on_station() { self.fs().updates_dir() } else { std::env::temp_dir().join("duowave-updates") };
        let mut incoming = Incoming::new(&dir, incoming::LARGEST).map_err(ApiError::internal)?;
        let need_kb = length.unwrap_or(0).div_ceil(1024) + incoming::SPARE_KB;
        let short =
            |available: Option<u64>| self.on_station() && available.is_some_and(|available| available < need_kb);
        if short(self.available_kb()) {
            incoming.apps = self.pause_apps().await;
            let available = self.available_kb();
            if short(available) {
                // The rest is read all the same: a sender cut off midway sees a broken link, not the reason.
                while body.next().await.is_some_and(|chunk| chunk.is_ok()) {}
                return Err(short_of_memory(crate::tr!(
                    services::speaker_lacks_memory_to_receive,
                    need = need_kb.div_ceil(1024),
                    available = available.unwrap_or(0) / 1024
                )));
            }
        }
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|error| ApiError::bad_request(error.to_string()))?;
            if let Err(error) = incoming.write(&chunk) {
                drop(incoming);
                while body.next().await.is_some_and(|chunk| chunk.is_ok()) {}
                return Err(ApiError::bad_request(error));
            }
        }
        Ok(incoming)
    }

    fn available_kb(&self) -> Option<u64> {
        station_fs::memory_of(&self.fs().path("/proc/meminfo"), None).map(|memory| memory.available_kb)
    }

    /// The station's apps switched off for an update, with the memory they gave back; None before the gateway stands.
    async fn pause_apps(&self) -> Option<PausedApps> {
        let hooks = self.hooks.get().cloned()?;
        let before = self.available_kb();
        let stopped = hooks.pause_apps().await;
        if !stopped.is_empty() {
            // An app's memory is back once its program has ended.
            tokio::time::sleep(Duration::from_secs(2)).await;
            tracing::info!("update: the station's apps are off for it: {}", stopped.join(", "));
        }
        let freed_kb = self.available_kb().unwrap_or(0).saturating_sub(before.unwrap_or(0));
        Some(PausedApps { hooks, freed_kb })
    }

    /// The archive's signature, with this gateway's own key, and its release.json: this platform, the version named,
    /// newer than this one (no way back to an older release).
    fn check_archive(&self, version: &str, incoming: &Incoming, signature: &str) -> Result<(), String> {
        let keys = self.keys.as_ref().map_err(Clone::clone)?;
        let archive = incoming.map()?;
        verify::verify_any(keys, &archive, signature)?;
        install::check_release(&archive, &self.platform, version, &self.current()).map(|_| ())
    }

    /// The computer sends the station's gateway its update: the archive (`receive`), its version and signature beside
    /// it. Checked, it goes the station's way (`station_install`). No internet on the station needed. Blocking: the
    /// route runs it off the threads that answer requests, so /health keeps answering the station's watchdog meanwhile.
    pub fn install_upload(
        self: &Arc<Self>,
        version: &str,
        incoming: Incoming,
        signature: &str,
    ) -> Result<UpdateStatus, ApiError> {
        if let Err(error) = &self.keys {
            return Err(ApiError::conflict(error.clone()));
        }
        self.check_archive(version, &incoming, signature).map_err(ApiError::bad_request)?;
        if self.on_station() {
            return self.station_install(version, incoming, true);
        }
        let current = self.running().map_err(ApiError::internal)?;
        let version = version.trim_start_matches('v').to_string();
        self.begin_install()?;
        let replaced = incoming.map().and_then(|archive| install::replace_from_archive(&current, &archive, "duowave"));
        let previous = match replaced {
            Ok(previous) => previous,
            Err(error) => return Err(self.install_failed(&version, error)),
        };
        tracing::info!("update {version} from the computer installed; the one before is {}", previous.display());
        self.become_later(current, std::env::args().skip(1).collect(), version, None);
        Ok(self.status())
    }

    /// An update on the station (docs/plans/station-update-low-memory.md, part 2): what the disk lacks is said at once;
    /// the rest — the room in memory, the unpacking, the trial — is for a process that starts once this gateway, with
    /// all it holds, has ended (updates/take.rs). Nothing of an update that does not go on is left: the program on the
    /// disk and the apps stay as they were. `begin` — mark the install begun here (the computer's archive), or it is
    /// begun already (`start_install`: «Поставить без компьютера», an update from the feed). Blocking.
    fn station_install(
        self: &Arc<Self>,
        version: &str,
        incoming: Incoming,
        begin: bool,
    ) -> Result<UpdateStatus, ApiError> {
        let version = version.trim_start_matches('v').to_string();
        let fs = self.fs();
        let running = self.running().map_err(ApiError::internal)?;
        let program = fs.program_on_disk();
        if self.state.lock().unwrap().trial.is_some() || !install::same_file(&running, &program) {
            let error = crate::tr!(services::new_version_is);
            return Err(if begin { ApiError::conflict(error) } else { self.install_failed(&version, error) });
        }
        if begin {
            self.begin_install()?;
        }
        match self.hand_over(&fs, &version, incoming, running, &program) {
            Ok(()) => Ok(self.status()),
            Err(error) => Err(self.install_failed(&version, error)),
        }
    }

    fn begin_install(&self) -> Result<(), ApiError> {
        let mut state = self.state.lock().unwrap();
        if state.installing {
            return Err(ApiError::conflict(crate::tr!(placement::update_is_already)));
        }
        state.installing = true;
        state.failed = None;
        Ok(())
    }

    fn install_failed(&self, version: &str, error: String) -> ApiError {
        let mut state = self.state.lock().unwrap();
        state.installing = false;
        state.failed = Some((version.to_string(), error.clone()));
        ApiError::conflict(error)
    }

    /// The order written, and this gateway becomes the process that carries it out.
    fn hand_over(
        self: &Arc<Self>,
        fs: &StationFs,
        version: &str,
        mut incoming: Incoming,
        running: PathBuf,
        program: &Path,
    ) -> Result<(), String> {
        let freed = install::remove_leftovers(program) + self.remove_downloads();
        if freed > 0 {
            tracing::info!("update: {} KB that earlier updates left removed", freed / 1024);
        }
        let room = trial::Room::on_station(fs, &incoming.map()?, program, self.memory_reserve_kb)?;
        if room.free_kb.unwrap_or(u64::MAX) < room.disk_for_trial() {
            return Err(room.no_room());
        }
        // The apps' programs are this process's children: they end before it becomes another program.
        if incoming.apps.is_none() {
            incoming.apps = tokio::runtime::Handle::current().block_on(self.pause_apps());
        }
        let order = take::Order {
            version: version.to_string(),
            archive: incoming.path().to_path_buf(),
            reserve_kb: self.memory_reserve_kb,
            apps_kb: incoming.apps.as_ref().map_or(0, |apps| apps.freed_kb),
            language: crate::locale::text::household_now(),
        };
        let path = fs.update_order();
        fs.clear_not_taken();
        let text = serde_json::to_vec(&order).map_err(|error| error.to_string())?;
        if let Err(error) = std::fs::write(&path, text) {
            let _ = std::fs::remove_file(&path);
            return Err(format!("{}: {error}", path.display()));
        }
        tracing::info!("update {version}: checked — the gateway ends, a process of its own puts it in");
        let args = vec!["serve".to_string(), take::OPTION.to_string(), path.display().to_string()];
        self.become_later(running, args, version.to_string(), Some(incoming));
        Ok(())
    }

    /// The answer leaves first, then the gateway becomes `program` (exec). A failed exec on the station takes the order
    /// back, and with `incoming` go the archive and the apps' pause.
    fn become_later(
        self: &Arc<Self>,
        program: PathBuf,
        args: Vec<String>,
        version: String,
        incoming: Option<Incoming>,
    ) {
        let service = self.clone();
        tokio::runtime::Handle::current().spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let error = service.become_program(&program, &args);
            if incoming.is_some() {
                let _ = std::fs::remove_file(service.fs().update_order());
            }
            drop(incoming);
            let mut state = service.state.lock().unwrap();
            state.installing = false;
            state.failed = Some((version, format!("restart: {error}")));
        });
    }

    /// An update that ended here, in the event log (`hub.update`): a station without a computer has no other record.
    fn note_ended(&self, version: &str, error: Option<String>) {
        use crate::course::{kinds, Event, How, DUOWAVE, NONE};
        let Some(db) = self.held_by.get() else { return };
        db.course().write(Event::new(NONE, kinds::HUB_UPDATE, DUOWAVE, How::Seen).data(serde_json::json!({
            "to": version, "way": "trial", "outcome": if error.is_some() { "failed" } else { "done" }, "why": error,
        })));
    }

    /// At the start on the station, once the gateway serves: what an update left is removed, and what a trial left
    /// is acted on — this process is the trial (watched until it goes onto the disk), or the trial ended without it
    /// (noted for the panel and the computer, its memory freed).
    pub fn start_on_station(self: &Arc<Self>) {
        if !self.on_station() {
            return;
        }
        let fs = self.fs();
        let found = self.at_start.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        self.after_order(&fs, matches!(found, Some(trial::AtStart::Trying(_))));
        if !matches!(found, Some(trial::AtStart::Trying(_))) {
            let freed = install::remove_leftovers(&fs.program_on_disk()) + self.remove_downloads();
            if freed > 0 {
                tracing::info!(
                    "update: {} KB that earlier updates left removed (duowave.failed and the like)",
                    freed / 1024
                );
            }
        }
        match found {
            Some(trial::AtStart::Trying(mark)) => {
                self.state.lock().unwrap().trial = Some(trial::TrialView::of(&mark));
                self.watch_trial(mark);
            }
            Some(trial::AtStart::Ended(mark, why)) => {
                let failed = trial::TrialFailed { version: mark.version.clone(), at: now_iso(), why: why.to_string() };
                tracing::warn!("update {}: {}", mark.version, failed.text());
                let _ = std::fs::remove_file(&mark.program);
                fs.clear_trial();
                fs.set_trial_failed(&failed);
                self.note_ended(&mark.version, Some(why.to_string()));
                self.state.lock().unwrap().failed = Some((mark.version.clone(), failed.reason()));
            }
            // Cut between the move and its note, or in the move itself and brought back by the service: it went well.
            Some(trial::AtStart::Done(mark)) => {
                tracing::info!("update {}: on the disk, its trial was cut before it was noted", mark.version);
                let _ = std::fs::remove_file(&mark.program);
                fs.clear_trial();
                fs.clear_trial_failed();
                self.note_ended(&mark.version, None);
            }
            Some(trial::AtStart::None) | None => {}
        }
    }

    /// What the process that puts an update in left (updates/take.rs): why it did not, told in the status and /health;
    /// an order still there is one it was cut in. The rest of the folder goes.
    fn after_order(&self, fs: &StationFs, trying: bool) {
        let order = std::fs::read(fs.update_order()).ok();
        let not_taken = fs.not_taken();
        for entry in std::fs::read_dir(fs.updates_dir()).into_iter().flatten().flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
        let _ = std::fs::remove_dir(fs.updates_dir());
        if trying {
            return;
        }
        let cut = order
            .and_then(|order| serde_json::from_slice::<take::Order>(&order).ok())
            .map(|order| take::NotTaken::new(&order.version, take::Why::Cut));
        if let Some(cut) = &cut {
            tracing::warn!("update {}: the process that puts it in was cut", cut.version);
            // Its program, half unpacked or not yet marked as a trial.
            let _ = std::fs::remove_file(fs.trial_dir().join(format!("duowave-{}", cut.version)));
        }
        // Refused here, then put in by the computer over SSH (part 1): this gateway is that version, nothing to tell.
        let newer = |not_taken: &take::NotTaken| feed::is_newer(&not_taken.version, &self.current());
        if let Some(mut not_taken) = cut.or(not_taken).filter(newer) {
            if !std::mem::replace(&mut not_taken.told, true) {
                self.note_ended(&not_taken.version, Some(not_taken.why.reason().to_string()));
            }
            fs.set_not_taken(&not_taken);
            self.state.lock().unwrap().failed = Some((not_taken.version, not_taken.why.text()));
        }
    }

    /// Four quiet looks in a row: nobody talks to the station and nothing plays. `most` — how long to wait for them at
    /// most, `memory_kb` — the memory that must be there too. `at_look` hears of every look. False — the time ran out.
    async fn quiet_minute(&self, most: Option<Duration>, memory_kb: u64, at_look: impl Fn()) -> bool {
        let began = tokio::time::Instant::now();
        let mut quiet = 0;
        while quiet < trial::QUIET_LOOKS {
            if most.is_some_and(|most| began.elapsed() >= most) {
                return false;
            }
            at_look();
            tokio::time::sleep(trial::LOOK_EVERY).await;
            let still = self.hooks.get().is_none_or(|hooks| hooks.quiet());
            let memory = station_fs::memory_of(&self.fs().path("/proc/meminfo"), None);
            let roomy = memory.is_none_or(|memory| memory.available_kb >= memory_kb);
            quiet = if still && roomy { quiet + 1 } else { 0 };
        }
        true
    }

    /// The trial watched: after `TRIAL`, in a quiet minute, the new program goes onto the disk in the old one's place
    /// (tried again while it cannot), then after another quiet minute the gateway restarts from the disk.
    fn watch_trial(self: &Arc<Self>, mark: trial::Trying) {
        let service = self.clone();
        tokio::spawn(async move {
            let wait = mark.until() - trial::now_seconds();
            if wait > 0 {
                tokio::time::sleep(Duration::from_secs(wait as u64)).await;
            }
            // Not amid a talk: on 29.12.2026 a speaker's hub was gone from one moment to the next as it wrote its
            // program while it spoke. The panel shows the trial as going on until the next look.
            let going_on = || {
                if let Some(trial) = service.state.lock().unwrap().trial.as_mut() {
                    trial.until = trial::rfc3339(trial::now_seconds() + trial::LOOK_EVERY.as_secs() as i64);
                }
            };
            if !service.quiet_minute(Some(trial::WAIT_TO_MOVE), trial::MOVE_MEMORY_KB, going_on).await {
                tracing::warn!("update {}: an hour without a quiet minute — onto the disk as it is", mark.version);
            }
            // The station's service with what brings a cut move back (`bring_back`): an update puts the program alone in,
            // so the scripts there are those of the first install. Before the old program goes, not after.
            match service.fs().renew_scripts() {
                // The loop that started this program is still the one of the version before.
                Ok(()) => service.fs().mind_the_move(),
                Err(error) => {
                    tracing::warn!("update {}: the station's service stays as it was: {error}", mark.version);
                }
            }
            loop {
                let program = service.fs().program_on_disk();
                let free =
                    station_fs::space_of(program.parent().unwrap_or(Path::new("/data"))).map(|space| space.free_kb);
                let (source, sha256, target) = (mark.program.clone(), mark.sha256.clone(), program.clone());
                let moved = tokio::task::spawn_blocking(move || install::move_to_disk(&source, &target, &sha256, free))
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|moved| moved);
                match moved {
                    Ok(moved) => {
                        tracing::info!(
                            "update {}: ten minutes from memory went well — on the disk now{}",
                            mark.version,
                            match (moved.tight, moved.kept) {
                                (false, _) => "",
                                (true, true) => " (in the old one's place, a packed copy beside it meanwhile)",
                                (true, false) => " (in the old one's place: no room for both, nor for a packed copy)",
                            }
                        );
                        break;
                    }
                    Err(error) => {
                        tracing::warn!("update {}: not onto the disk yet: {error}", mark.version);
                        service.trial_phase("stuck", Some(error));
                        tokio::time::sleep(trial::RETRY_MOVE).await;
                    }
                }
            }
            let fs = service.fs();
            fs.clear_trial();
            fs.clear_trial_failed();
            service.note_ended(&mark.version, None);
            // The program runs on from memory; its file there goes, and the memory with it at the restart.
            let _ = std::fs::remove_file(&mark.program);
            service.trial_phase("waiting", None);
            service.quiet_minute(None, 0, || {}).await;
            let program = fs.program_on_disk();
            tracing::info!("update {}: a quiet minute — the gateway starts from the disk", mark.version);
            let error = service.restart(&program);
            tracing::warn!("update {}: the start from the disk failed: {error}", mark.version);
            service.trial_phase("stuck", Some(format!("restart: {error}")));
        });
    }

    fn trial_phase(&self, phase: &'static str, message: Option<String>) {
        if let Some(trial) = self.state.lock().unwrap().trial.as_mut() {
            trial.phase = phase;
            trial.message = message;
        }
    }

    /// From the console (`duowave update`): checks, and installs what is offered without restarting — the service
    /// manager (or the person) starts the new program. Returns what happened, for people.
    pub async fn update_from_console(self: &Arc<Self>, check_only: bool) -> Result<String, String> {
        if self.feed_url.is_none() {
            return Err("no feed: set UPDATE_FEED_URL".into());
        }
        let status = self.check().await.map_err(|error| error.message)?;
        if let Some(error) = status.error {
            return Err(error);
        }
        let Some(offer) = self.state.lock().unwrap().available.clone() else {
            return Ok(format!("duowave {} is the latest", self.current()));
        };
        if check_only {
            return Ok(format!("duowave {} is offered (this is {})", offer.version, self.current()));
        }
        if let Some(hint) = self.how_to_install().1 {
            return Err(hint);
        }
        self.install_here(&offer, false).await?;
        Ok(format!("duowave {} installed; restart the gateway to run it", offer.version))
    }

    /// An urgent release waits while the home is held (`Db::held`).
    pub fn hold_by(&self, db: Arc<crate::storage::Db>) {
        let _ = self.held_by.set(db);
    }

    /// Checks half a minute after start (the gateway is up by then) and then every UPDATE_CHECK_HOURS, while there is a feed.
    /// An urgent release found there installs at once (`install_if_critical`).
    pub fn spawn_checks(self: &Arc<Self>) {
        if self.feed_url.is_none() {
            return;
        }
        let service = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                let _ = service.check().await;
                service.install_if_critical();
                match service.check_every {
                    Some(every) => tokio::time::sleep(every).await,
                    None => break,
                }
            }
        });
    }

    /// An urgent release offered here installs without waiting for «Обновить» — where this gateway (or the app around
    /// it) installs its own updates and UPDATE_AUTO_CRITICAL is on. One that fails is tried again at the next check,
    /// on the station only when `waits_for_a_click` lets it.
    /// True when an install started.
    fn install_if_critical(self: &Arc<Self>) -> bool {
        if self.held_by.get().is_some_and(|db| db.held()) {
            return false;
        }
        let status = self.status();
        let Some(offer) = status.available.filter(|offer| offer.critical) else {
            return false;
        };
        if !status.auto_critical || !status.can_install {
            return false;
        }
        tracing::warn!(
            "update: {} is urgent for {} — installing it without waiting for a click",
            offer.version,
            status.current
        );
        match self.install() {
            Ok(_) => true,
            Err(error) => {
                tracing::warn!("update {}: {}", offer.version, error.message);
                false
            }
        }
    }
}

/// The feed to offer: the addresses of this version (`feed::urls_for`), best first — the first one that offers
/// something newer (a rotation pins a cohort to the release it can still take), else the first that answers.
async fn ask_feed(url: &str, current: &str) -> Result<Feed, String> {
    let mut answered: Option<Feed> = None;
    let mut error: Option<String> = None;
    for url in feed::urls_for(url, current) {
        match fetch_feed(&url).await {
            Ok(feed) if feed::is_newer(&feed.version, current) => return Ok(feed),
            Ok(feed) => answered = answered.or(Some(feed)),
            Err(why) => error = error.or(Some(why)),
        }
    }
    answered.ok_or_else(|| error.unwrap_or_else(|| crate::tr!(placement::update_feed_is)))
}

async fn fetch_feed(url: &str) -> Result<Feed, String> {
    feed::secure(url).map_err(|error| format!("feed: {error}"))?;
    let response = feed::client()
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|error| format!("feed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("feed: HTTP {}", response.status()));
    }
    response.json::<Feed>().await.map_err(|error| format!("feed: {error}"))
}

/// `/api/v1/updates`: the status (who can see the station), a check now and the install (who may update).
pub fn router<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/updates", get(status))
        .route("/api/v1/updates/check", post(check))
        .route("/api/v1/updates/install", post(install_now))
        .route("/api/v1/updates/install-alone", post(install_alone))
        // Its size is limited as it is received (`incoming::LARGEST`): the body never lies whole in the heap.
        .route("/api/v1/updates/archive", post(archive))
}

/// A refusal for memory: the computer reads the reason and goes the way with the gateway stopped (placement/stopped.rs).
fn short_of_memory(message: String) -> ApiError {
    let errors = serde_json::json!({ "reason": [crate::placement::peer::SHORT_OF_MEMORY] });
    ApiError { errors: Some(errors), ..ApiError::conflict(message) }
}

/// The update's version beside the archive the computer sends (`POST /api/v1/updates/archive`).
pub const VERSION_HEADER: &str = "x-duowave-version";
/// Its signature: Tauri's form, one line of base64.
pub const SIGNATURE_HEADER: &str = "x-duowave-signature";

/// The computer of the pair sends the station's gateway its update: the archive itself as the body, its version and
/// signature in headers (PEER_API 2). Before, it came as base64 in JSON: the station held it four times over, and the
/// kernel killed the gateway midway (11.11.2026). The work runs on a blocking thread; its answer comes when the archive
/// is received and checked, just before the gateway ends for the process that puts it in: how that went is in /health.
async fn archive(
    Uses(placement): Uses<Arc<PlacementService>>,
    Uses(updates_service): Uses<Arc<UpdatesService>>,
    caller: Caller,
    headers: axum::http::HeaderMap,
    body: axum::body::Body,
) -> ApiResult<UpdateStatus> {
    if !crate::placement::peer::from_peer(&caller, placement.peer_key()) {
        return Err(ApiError::forbidden(crate::tr!(placement::only_pair_s_computer)));
    }
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("").trim().to_string();
    let (version, signature) = (header(VERSION_HEADER), header(SIGNATURE_HEADER));
    let updates = updates_service.clone();
    let length = header(axum::http::header::CONTENT_LENGTH.as_str()).parse().ok();
    let incoming = updates.receive(length, body.into_data_stream()).await?;
    let status = tokio::task::spawn_blocking(move || updates.install_upload(&version, incoming, &signature))
        .await
        .map_err(ApiError::internal)??;
    Ok(crate::platform::http::created(status))
}

async fn status(Uses(updates): Uses<Arc<UpdatesService>>, caller: Caller) -> ApiResult<UpdateStatus> {
    caller.permitted(STATION_VIEW)?;
    Ok(ok(updates.status()))
}

async fn check(Uses(updates): Uses<Arc<UpdatesService>>, caller: Caller) -> ApiResult<UpdateStatus> {
    caller.permitted(SYSTEM_UPDATE)?;
    Ok(ok(updates.check().await?))
}

async fn install_now(Uses(updates): Uses<Arc<UpdatesService>>, caller: Caller) -> ApiResult<UpdateStatus> {
    caller.permitted(SYSTEM_UPDATE)?;
    Ok(ok(updates.install()?))
}

/// «Поставить без компьютера»: the station's gateway that its computer updates installs the offered version itself.
async fn install_alone(Uses(updates): Uses<Arc<UpdatesService>>, caller: Caller) -> ApiResult<UpdateStatus> {
    caller.permitted(SYSTEM_UPDATE)?;
    Ok(ok(updates.install_alone()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::config::Env;

    fn service(feed: &str) -> Arc<UpdatesService> {
        let config = Config::for_tests(&Env::from_pairs([("UPDATE_FEED_URL", feed)]));
        Arc::new(UpdatesService::new(&config, EventBus::new()))
    }

    async fn feed_server(body: String) -> String {
        let router = Router::new().route("/latest.json", get(move || async move { body }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{address}/latest.json")
    }

    #[tokio::test]
    async fn offers_a_newer_version_once_and_nothing_older() {
        let platform = feed::platform_key();
        let url = feed_server(format!(
            r#"{{"version":"v99.0.0","notes":"Новое","pub_date":"2026-11-06T00:00:00Z","platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
        ))
        .await;
        let updates = service(&url);
        let mut events = updates.events.subscribe();
        let status = updates.check().await.unwrap();
        let offer = status.available.clone().expect("99.0.0 is newer");
        assert_eq!(offer.version, "99.0.0");
        assert_eq!(offer.notes.as_deref(), Some("Новое"));
        assert!(status.checked_at.is_some());
        updates.check().await.unwrap();
        let first = events.recv().await.unwrap();
        assert_eq!(first.name(), "update.available");
        assert!(events.try_recv().is_err(), "announced once");

        let old = service(&feed_server(r#"{"version":"0.0.1","platforms":{}}"#.into()).await);
        assert_eq!(old.check().await.unwrap().available, None);
    }

    #[tokio::test]
    async fn the_versions_own_feed_comes_first_the_plain_one_answers_without_it() {
        let platform = feed::platform_key();
        let feed = |version: &str| {
            format!(
                r#"{{"version":"{version}","platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
            )
        };
        let plain = feed("v99.0.0");
        let own = feed("v98.0.0");
        let own_path = format!("/{}/latest.json", env!("CARGO_PKG_VERSION"));
        let router = Router::new()
            .route("/latest.json", get(move || async move { plain.clone() }))
            .route(&own_path, get(move || async move { own.clone() }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

        // The version's own feed (98) shadows the plain one (99). Without it the plain feed answers: the servers of
        // the other tests have /latest.json only, and every check there runs through that fall.
        let updates = service(&format!("http://{address}/latest.json"));
        let offered = updates.check().await.unwrap().available.expect("offered");
        assert_eq!(offered.version, "98.0.0");
    }

    #[tokio::test]
    async fn a_feed_that_fails_is_an_error_in_the_status_not_a_failure() {
        let updates = service("http://127.0.0.1:9/latest.json");
        let status = updates.check().await.unwrap();
        assert!(status.error.is_some());
        assert_eq!(status.available, None);
        assert!(!status.can_install);
        assert!(updates.install().is_err(), "nothing to install");
    }

    #[tokio::test]
    async fn the_status_shows_how_the_install_goes() {
        // Owner 03.12: «Обновить» showed nothing for minutes while the app came down. The status carries the bytes
        // down, then the install and the restart, for the panel's window; nothing once it is over.
        let platform = feed::platform_key();
        let updates = service(
            &feed_server(format!(
                r#"{{"version":"v99.0.0","platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
            ))
            .await,
        );
        struct Slow(Arc<tokio::sync::Notify>);
        impl Installer for Slow {
            fn install(
                &self,
                _version: String,
                progress: Arc<InstallProgress>,
            ) -> BoxFuture<'static, Result<(), String>> {
                let go = self.0.clone();
                Box::pin(async move {
                    progress.downloaded(40, Some(100));
                    go.notified().await;
                    progress.downloaded(60, Some(100));
                    progress.installing();
                    go.notified().await;
                    Ok(())
                })
            }
        }
        let go = Arc::new(tokio::sync::Notify::new());
        updates.set_installer(Arc::new(Slow(go.clone())));
        updates.check().await.unwrap();
        assert_eq!(updates.status().progress, None, "nothing under way");
        updates.install().unwrap();
        let mut seen = None;
        for _ in 0..100 {
            seen = updates.status().progress.filter(|progress| progress.done == 40);
            if seen.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(seen, Some(InstallProgressView { stage: InstallStage::Download, done: 40, total: Some(100) }));
        go.notify_one();
        let mut seen = None;
        for _ in 0..100 {
            seen = updates.status().progress.filter(|progress| progress.stage == InstallStage::Install);
            if seen.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(seen.map(|progress| progress.done), Some(100));
        go.notify_one();
        for _ in 0..100 {
            if !updates.status().installing {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(updates.status().progress, None, "over");
    }

    #[tokio::test(start_paused = true)]
    async fn a_download_that_brings_nothing_is_given_up() {
        let progress = Arc::new(InstallProgress::default());
        let moving = progress.clone();
        // Bytes every 30 s keep it going; then nothing for a minute ends it.
        let feeder = tokio::spawn(async move {
            for _ in 0..4 {
                tokio::time::sleep(Duration::from_secs(30)).await;
                moving.downloaded(1, None);
            }
        });
        let started = tokio::time::Instant::now();
        progress.stalled(STALL_LIMIT).await;
        feeder.await.unwrap();
        let waited = started.elapsed();
        assert!(waited >= Duration::from_secs(180), "it waited while bytes came: {waited:?}");
        assert!(waited <= Duration::from_secs(182), "it gave up a minute after the last: {waited:?}");
    }

    #[tokio::test]
    async fn a_failed_install_stays_in_the_status_until_another_version_is_offered() {
        // Live 06.11: the install failed on the signature, and the check a moment later wiped the reason — the
        // panel never said why. The feed's body changes between checks here.
        let platform = feed::platform_key();
        let release = move |version: &str| {
            format!(
                r#"{{"version":"{version}","platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
            )
        };
        let body = Arc::new(Mutex::new(release("v99.0.0")));
        let served = body.clone();
        let router = Router::new().route("/latest.json", get(move || async move { served.lock().unwrap().clone() }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let updates = service(&format!("http://{address}/latest.json"));
        struct Broken;
        impl Installer for Broken {
            fn install(
                &self,
                _version: String,
                _progress: Arc<InstallProgress>,
            ) -> BoxFuture<'static, Result<(), String>> {
                Box::pin(async { Err("подпись не сошлась".into()) })
            }
        }
        updates.set_installer(Arc::new(Broken));
        updates.check().await.unwrap();
        assert!(updates.install().unwrap().installing);
        for _ in 0..100 {
            if !updates.status().installing {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let failed = updates.status();
        assert!(!failed.installing);
        assert_eq!(failed.error.as_deref(), Some("Версия 99.0.0 не установилась: подпись не сошлась"));
        assert!(failed.can_install, "may try again");

        let checked = updates.check().await.unwrap();
        assert_eq!(checked.error, failed.error, "a check of the same release keeps why it failed");

        *body.lock().unwrap() = release("v99.0.1");
        let newer = updates.check().await.unwrap();
        assert_eq!(newer.available.unwrap().version, "99.0.1");
        assert_eq!(newer.error, None, "a new release is a new try");
    }

    #[tokio::test]
    async fn the_apps_gateway_compares_the_feed_with_the_apps_version() {
        // Live 06.11: the app updated itself to 0.2.0, and the gateway inside — crate 0.1.0 — kept offering 0.2.0.
        let platform = feed::platform_key();
        let url = feed_server(format!(
            r#"{{"version":"0.2.0","platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
        ))
        .await;
        let updates = service(&url);
        struct App(&'static str);
        impl Installer for App {
            fn install(
                &self,
                _version: String,
                _progress: Arc<InstallProgress>,
            ) -> BoxFuture<'static, Result<(), String>> {
                Box::pin(async { Ok(()) })
            }
            fn version(&self) -> Option<String> {
                Some(self.0.into())
            }
        }
        updates.set_installer(Arc::new(App("0.2.0")));
        let status = updates.check().await.unwrap();
        assert_eq!(status.current, "0.2.0", "the app's version, not the crate's");
        assert_eq!(status.available, None, "the app is already 0.2.0");

        let older = service(&url);
        older.set_installer(Arc::new(App("0.1.0")));
        assert_eq!(older.check().await.unwrap().available.map(|offer| offer.version).as_deref(), Some("0.2.0"));
    }

    #[tokio::test]
    async fn an_urgent_release_installs_by_itself_where_the_gateway_installs_its_own() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let platform = feed::platform_key();
        let release = |floor: &str| {
            format!(
                r#"{{"version":"99.0.0",{floor}"platforms":{{"{platform}":{{"signature":"x","url":"http://127.0.0.1:9/v.tar.gz"}}}}}}"#
            )
        };
        let url = feed_server(release(r#""critical_below":"99.0.0","#)).await;
        struct Counting(Arc<AtomicUsize>);
        impl Installer for Counting {
            fn install(
                &self,
                _version: String,
                _progress: Arc<InstallProgress>,
            ) -> BoxFuture<'static, Result<(), String>> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(()) })
            }
        }
        let installs = Arc::new(AtomicUsize::new(0));

        // The app installs its own updates: the urgent one goes at once, without a click.
        let app = service(&url);
        app.set_installer(Arc::new(Counting(installs.clone())));
        let status = app.check().await.unwrap();
        assert!(status.available.as_ref().unwrap().critical);
        assert!(status.auto_critical);
        assert!(app.install_if_critical());
        for _ in 0..100 {
            if installs.load(Ordering::SeqCst) == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(installs.load(Ordering::SeqCst), 1);

        // UPDATE_AUTO_CRITICAL=false: offered as urgent, installed only by a click.
        let config =
            Config::for_tests(&Env::from_pairs([("UPDATE_FEED_URL", url.as_str()), ("UPDATE_AUTO_CRITICAL", "false")]));
        let off = Arc::new(UpdatesService::new(&config, EventBus::new()));
        off.set_installer(Arc::new(Counting(installs.clone())));
        let status = off.check().await.unwrap();
        assert!(status.available.unwrap().critical);
        assert!(!status.auto_critical);
        assert!(!off.install_if_critical());

        // In Docker the image is updated where it came from: urgent, but only said, never installed from here.
        let docker = service(&url);
        *docker.managed_by.write().unwrap() = Some("docker".into());
        let status = docker.check().await.unwrap();
        assert!(status.available.unwrap().critical);
        assert!(!status.auto_critical);
        assert!(!docker.install_if_critical());

        // An ordinary release waits for a click, as before.
        let ordinary = service(&feed_server(release("")).await);
        ordinary.set_installer(Arc::new(Counting(installs.clone())));
        assert!(!ordinary.check().await.unwrap().available.unwrap().critical);
        assert!(!ordinary.install_if_critical());
        assert_eq!(installs.load(Ordering::SeqCst), 1, "only the urgent one installed by itself");
    }

    #[tokio::test]
    async fn a_feed_over_plain_http_elsewhere_is_refused() {
        let status = service("http://updates.example.com/latest.json").check().await.unwrap();
        assert!(status.error.unwrap().contains("https"), "not even asked");
        assert_eq!(status.available, None);
    }

    /// The station's gateway as a test runs it: on a station of the test's own (`testing::Station`), trusting the
    /// test's key, updated by `managed_by` (the station's mark: «pc» — the computer that put it there).
    fn station_gateway(
        station: &testing::Station,
        signer: &testing::Signer,
        feed: Option<&str>,
        managed_by: Option<&str>,
    ) -> Arc<UpdatesService> {
        let data = station.root.path().join("data/opt/duowave/gateway");
        let mut pairs = vec![
            ("UPDATE_PUBKEY".to_string(), signer.public()),
            ("DATA_DIR".to_string(), data.to_string_lossy().into_owned()),
        ];
        if let Some(feed) = feed {
            pairs.push(("UPDATE_FEED_URL".to_string(), feed.to_string()));
        }
        let updates = Arc::new(UpdatesService::new(&Config::for_tests(&Env::from_pairs(pairs)), EventBus::new()));
        updates.set_station_env(station.env());
        updates.set_station(managed_by.map(str::to_string));
        updates
    }

    /// The way the owner's station is updated (20.11): the computer sends the archive of the new version, the
    /// station checks it with its own key, tries it from memory and becomes it — the program on the disk untouched
    /// until the trial is over.
    #[cfg(unix)] // the station's own update (Linux): its test station runs the new program, an extension-less file Windows cannot run
    #[tokio::test]
    async fn the_station_takes_the_computers_archive_tries_it_from_memory_and_keeps_the_old_program() {
        let station = testing::Station::new(400_000);
        let signer = testing::Signer::new();
        let updates = station_gateway(&station, &signer, None, Some("pc"));
        let before = std::fs::read(station.program()).unwrap();
        let archive = testing::release_archive("99.0.0", &feed::platform_key(), &testing::program_answering("99.0.0"));

        let (service, incoming, signature) = (updates.clone(), station.incoming(&archive), signer.sign(&archive));
        // Off the async threads, as the route runs it.
        let taken = tokio::task::spawn_blocking(move || service.install_upload("99.0.0", incoming, &signature)).await;
        let status = taken.unwrap().expect("taken");
        assert!(status.installing, "it says it is updating");
        let became = station.wait_became().await.expect("the gateway becomes the new version");
        let memory = std::fs::canonicalize(station.root.path().join("tmp")).unwrap();
        assert!(became.program.starts_with(&memory), "from memory: {:?}", became.program);
        assert_eq!(became.answers, "duowave 99.0.0", "the program it becomes is the version sent");
        assert_eq!(became.trying.as_deref(), Some("99.0.0"), "the trial's mark stands while it runs");
        assert_eq!(became.on_disk, before, "the program on the disk stays the way back");
    }

    /// The station never takes what its key did not sign, nor a version not newer than its own — whoever sends it.
    #[tokio::test]
    async fn the_station_refuses_an_archive_signed_by_another_key_or_not_newer_than_itself() {
        let station = testing::Station::new(400_000);
        let (signer, stranger) = (testing::Signer::new(), testing::Signer::new());
        let updates = station_gateway(&station, &signer, None, Some("pc"));
        let program = testing::program_answering("99.0.0");
        let archive = testing::release_archive("99.0.0", &feed::platform_key(), &program);

        let foreign =
            updates.install_upload("99.0.0", station.incoming(&archive), &stranger.sign(&archive)).unwrap_err();
        assert!(foreign.message.contains("Подпись не сходится"), "{}", foreign.message);
        let old = testing::release_archive("0.0.1", &feed::platform_key(), &testing::program_answering("0.0.1"));
        let back = updates.install_upload("0.0.1", station.incoming(&old), &signer.sign(&old)).unwrap_err();
        assert!(back.message.contains("не новее"), "no way back to an older release: {}", back.message);
        let renamed = updates.install_upload("99.0.1", station.incoming(&archive), &signer.sign(&archive)).unwrap_err();
        assert!(renamed.message.contains("99.0.0"), "a release sent as another version: {}", renamed.message);

        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(station.became.lock().unwrap().is_empty(), "the gateway stays what it is");
        assert!(!updates.status().installing);
        assert_eq!(std::fs::read_dir(station.root.path().join("tmp")).unwrap().count(), 0, "nothing in memory");
    }

    /// The station's apps as the updates see them: whether they are off, and the memory they hold.
    struct Apps {
        off: std::sync::atomic::AtomicBool,
        meminfo: PathBuf,
        /// MemAvailable once they are off, KB.
        without_them: u64,
    }

    impl StationHooks for Apps {
        fn quiet(&self) -> bool {
            true
        }
        fn pause_apps(&self) -> BoxFuture<'static, Vec<String>> {
            self.off.store(true, Ordering::Relaxed);
            std::fs::write(&self.meminfo, format!("MemTotal: 243000 kB\nMemAvailable: {} kB\n", self.without_them))
                .unwrap();
            Box::pin(async { vec!["p-one".to_string()] })
        }
        fn resume_apps(&self) {
            self.off.store(false, Ordering::Relaxed);
        }
    }

    fn with_apps(station: &testing::Station, updates: &UpdatesService, without_them: u64) -> Arc<Apps> {
        let meminfo = station.root.path().join("proc/meminfo");
        let apps = Arc::new(Apps { off: Default::default(), meminfo, without_them });
        updates.set_station_hooks(apps.clone());
        apps
    }

    fn body(bytes: &[u8]) -> axum::body::BodyDataStream {
        axum::body::Body::from(bytes.to_vec()).into_data_stream()
    }

    /// Received into a file of the station's memory, whole and only there; refused for memory by that name, with the
    /// apps started again.
    #[tokio::test]
    async fn an_archive_is_received_into_a_file_or_refused_for_memory() {
        let station = testing::Station::new(30 * 1024);
        let updates = station_gateway(&station, &testing::Signer::new(), None, Some("pc"));
        let folder = station.root.path().join("tmp/duowave-updates");
        let sent = vec![7u8; 100_000];
        let incoming = updates.receive(Some(100_000), body(&sent)).await.unwrap();
        assert!(incoming.path().starts_with(&folder) && incoming.apps.is_none());
        assert_eq!(&incoming.map().unwrap()[..], &sent[..]);
        drop(incoming);
        assert!(!folder.exists());

        let apps = with_apps(&station, &updates, 60 * 1024);
        let length = Some(30 * 1024 * 1024);
        let incoming = updates.receive(length, body(b"x")).await.unwrap();
        assert_eq!(incoming.apps.as_ref().unwrap().freed_kb, 30 * 1024, "the apps gave their memory");
        assert!(apps.off.load(Ordering::Relaxed));
        drop(incoming);
        assert!(!apps.off.load(Ordering::Relaxed), "an update that does not go on starts them again");

        let refused = updates.receive(Some(60 * 1024 * 1024), body(b"x")).await.err().unwrap();
        assert_eq!(refused.status, axum::http::StatusCode::CONFLICT);
        assert_eq!(refused.errors.unwrap()["reason"][0], crate::placement::peer::SHORT_OF_MEMORY);
        assert!(!apps.off.load(Ordering::Relaxed) && !folder.exists());
    }

    /// What the process that puts an update in left is told by the gateway that starts after it.
    #[tokio::test]
    async fn an_update_not_put_in_is_told_at_the_next_start() {
        let station = testing::Station::new(400_000);
        let fs = StationFs::at(station.root.path());
        fs.set_not_taken(&take::NotTaken::new("99.0.0", take::Why::Program { said: "does not start".into() }));
        let updates = station_gateway(&station, &testing::Signer::new(), None, Some("pc"));
        updates.start_on_station();
        assert!(updates.status().error.unwrap().contains("does not start"));
        let kept = fs.not_taken().unwrap();
        assert_eq!((kept.why.reason(), kept.told), ("program", true), "still there for the computer");

        // Killed midway: its order is still there, and the program half unpacked.
        let order = take::Order {
            version: "99.0.1".into(),
            archive: fs.updates_dir().join("archive-1"),
            reserve_kb: 0,
            apps_kb: 0,
            language: None,
        };
        std::fs::write(fs.update_order(), serde_json::to_vec(&order).unwrap()).unwrap();
        std::fs::write(&order.archive, b"archive").unwrap();
        std::fs::write(fs.trial_dir().join("duowave-99.0.1"), b"half").unwrap();
        let next = station_gateway(&station, &testing::Signer::new(), None, Some("pc"));
        next.start_on_station();
        let not_taken = fs.not_taken().unwrap();
        assert_eq!((not_taken.version.as_str(), not_taken.why), ("99.0.1", take::Why::Cut));
        assert!(!order.archive.exists() && !fs.update_order().exists());
        assert!(!fs.trial_dir().join("duowave-99.0.1").exists());
        assert!(next.status().error.is_some() && !next.status().installing);

        // Refused for memory, then put in by the computer with the gateway stopped: that version runs, nothing to tell.
        fs.set_not_taken(&take::NotTaken::new(env!("CARGO_PKG_VERSION"), take::Why::Cut));
        let runs = station_gateway(&station, &testing::Signer::new(), None, Some("pc"));
        runs.start_on_station();
        assert!(runs.status().error.is_none() && fs.not_taken().is_none());
    }

    /// An urgent release that did not go on a station without a computer is not put in again at every check: each try
    /// would silence it. «Обновить» still puts it in, and the next version goes by itself.
    #[cfg(unix)] // the station's own update (Linux): its test station runs the new program, an extension-less file Windows cannot run
    #[tokio::test]
    async fn an_urgent_release_that_fell_on_the_station_waits_for_a_click() {
        let site = testing::Site::start().await;
        let station = testing::Station::new(400_000);
        let signer = testing::Signer::new();
        let archive = testing::release_archive("99.0.0", &feed::platform_key(), &testing::program_answering("99.0.0"));
        let url = site.put("duowave-station.tar.gz", archive.clone());
        site.release("99.0.0", Some("99.0.0"), &[(&feed::platform_key(), &url, &signer.sign(&archive))]);
        let updates = station_gateway(&station, &signer, Some(&site.feed_url()), None);
        let fs = StationFs::at(station.root.path());
        let failed =
            |version: &str, why: &str| trial::TrialFailed { version: version.into(), at: now_iso(), why: why.into() };

        fs.set_trial_failed(&failed("99.0.0", "crashed"));
        let status = updates.check().await.unwrap();
        assert!(status.available.unwrap().critical && status.can_install, "offered, and «Обновить» puts it in");
        assert!(!status.auto_critical, "the panel does not promise that it goes by itself");
        assert!(!updates.install_if_critical());

        // The version before fell, or the station restarted during the trial: that is not this version's fault.
        for other in [failed("98.0.0", "crashed"), failed("99.0.0", "rebooted")] {
            fs.set_trial_failed(&other);
            assert!(updates.status().auto_critical, "{other:?}");
        }
        fs.clear_trial_failed();

        // Not put in at all: a program that does not run stays out, a lack of memory is looked at again in a day.
        let hours_ago = |hours: i64| (chrono::Utc::now() - chrono::Duration::hours(hours)).to_rfc3339();
        let bad = || take::Why::Program { said: "does not start".into() };
        for (why, at, by_itself) in [
            (bad(), hours_ago(1), false),
            (bad(), hours_ago(48), false),
            (take::Why::Cut, hours_ago(1), false),
            (take::Why::Cut, hours_ago(25), true),
            // Written before the station's clock was set: no reason to wait.
            (take::Why::Cut, "1970-01-01T00:00:20Z".to_string(), true),
        ] {
            fs.set_not_taken(&take::NotTaken { at: at.clone(), ..take::NotTaken::new("99.0.0", why.clone()) });
            assert_eq!(updates.status().auto_critical, by_itself, "{why:?} at {at}");
        }

        // By a click it goes all the same.
        fs.set_trial_failed(&failed("99.0.0", "crashed"));
        assert!(updates.install().expect("by the button").installing);
        assert_eq!(station.wait_became().await.expect("it becomes the new version").answers, "duowave 99.0.0");
    }

    /// «Колонка без компьютера» (owner 20.11): the station that its computer updates installs the feed's version
    /// itself only by «Поставить без компьютера» — not by «Обновить», not by itself even when it is urgent — and then
    /// the station's way as any update: checked, tried from memory, the old program kept.
    #[cfg(unix)] // the station's own update (Linux): its test station runs the new program, an extension-less file Windows cannot run
    #[tokio::test]
    async fn a_station_its_computer_updates_installs_from_the_feed_alone_only_by_the_button() {
        let site = testing::Site::start().await;
        let station = testing::Station::new(400_000);
        let signer = testing::Signer::new();
        let archive = testing::release_archive("99.0.0", &feed::platform_key(), &testing::program_answering("99.0.0"));
        let url = site.put("duowave-station.tar.gz", archive.clone());
        site.release("99.0.0", Some("99.0.0"), &[(&feed::platform_key(), &url, &signer.sign(&archive))]);
        let updates = station_gateway(&station, &signer, Some(&site.feed_url()), Some("pc"));

        let status = updates.check().await.unwrap();
        assert_eq!(status.available.as_ref().map(|offer| offer.version.as_str()), Some("99.0.0"));
        assert!(status.available.unwrap().critical, "urgent for this version");
        assert!(!status.can_install, "«Обновить» is the computer's");
        assert!(status.hint.unwrap().contains("компьютер"), "the panel says who updates it");
        assert!(status.can_install_alone, "«Установить без компьютера» is offered");
        assert!(updates.install().is_err(), "«Обновить» does not install it here");
        assert!(!updates.install_if_critical(), "urgent or not, never by itself");
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(station.became.lock().unwrap().is_empty());

        assert!(updates.install_alone().expect("by the button").installing);
        let became = station.wait_became().await.expect("the gateway becomes the new version");
        assert_eq!(became.answers, "duowave 99.0.0");
        assert_eq!(became.trying.as_deref(), Some("99.0.0"), "tried from memory first");
        assert_eq!(became.on_disk, testing::program_answering("0.0.1"), "the old program stays the way back");
    }

    /// The button is the station's that its computer updates: elsewhere — a computer, a station installed through
    /// YAM — «без компьютера» means nothing and installs nothing.
    #[tokio::test]
    async fn only_a_station_its_computer_updates_has_the_button() {
        let site = testing::Site::start().await;
        let signer = testing::Signer::new();
        site.release("99.0.0", None, &[(&feed::platform_key(), &site.put("a.tar.gz", vec![1]), "x")]);
        let station = testing::Station::new(400_000);
        let yam = station_gateway(&station, &signer, Some(&site.feed_url()), Some("yam"));
        assert!(!yam.check().await.unwrap().can_install_alone);
        assert!(yam.install_alone().is_err());
        let computer = service(&site.feed_url());
        assert!(!computer.check().await.unwrap().can_install_alone);
        assert!(computer.install_alone().is_err());
    }

    #[test]
    fn a_managed_gateway_leaves_installing_to_its_manager() {
        let updates = UpdatesService::new(&Config::for_tests(&Env::default()), EventBus::new());
        *updates.managed_by.write().unwrap() = Some("docker".into());
        let (can, hint) = updates.how_to_install();
        assert!(!can);
        assert!(hint.unwrap().contains("docker compose pull"));
        struct Desktop;
        impl Installer for Desktop {
            fn install(
                &self,
                _version: String,
                _progress: Arc<InstallProgress>,
            ) -> BoxFuture<'static, Result<(), String>> {
                Box::pin(async { Ok(()) })
            }
        }
        updates.set_installer(Arc::new(Desktop));
        assert!(updates.how_to_install().0, "the app's updater installs");
    }
}
