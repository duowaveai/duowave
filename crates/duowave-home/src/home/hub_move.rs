//! Where the hub is and how it moves (docs/plans/self-host.md, stage 2: 2.3 «Сделать хабом», 2.4 the regulator over
//! the hub's place).
//!
//! The hub knows its place — at home, on one's own server, in DuoWave's cloud — from the local setting `hub_place`,
//! else from `HUB_PLACE` in .env (the server recipes say `own`), else `cloud` in DuoWave's cloud, else home. The
//! regulator «Что может уходить из дома» holds it there: a regulator that would not let the hub be where it is now is
//! refused with words, never taken silently.
//!
//! «Сделать хабом» (2.3): an admin at home moves the hub to a Турбо of its home that is on the line, speaks contract
//! 4 and is somewhere the regulator lets the hub be. The home pauses (`pause_guard`: no changes through the API), the
//! snapshot is packed (hub_install.rs) and goes over the link in pieces, resumable through a `have` question; `ready`,
//! then the commit carries the move's one-time key and a connection key this computer arms for the new hub. Until the
//! commit everything can be undone («Отменить»). After it this hub waits, paused, for the new hub's link with the new
//! epoch, and then steps down (hub_install.rs). An install that failed is told back through `have`, and this hub goes
//! on. The Турбо's side of it is `take_*` here, behind `/home/v1/hub/*` (crates/duowave-pc/src/home_server/hub_take.rs).
//!
//! `GET /api/v1/home/hub` → where the hub is, the regulator, the home's epoch, the move and the Турбо it may go to;
//! `PUT /api/v1/home/hub/place {place}` — an admin says where this hub runs; `POST /api/v1/home/hub/move {helper}`,
//! `POST /api/v1/home/hub/move/abort`; `GET /api/v1/home/hub/moved` — where the hub went, for the devices that come
//! looking for it at this address.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::routing::{get, post, put};
use axum::Router;
use base64::Engine as _;
use serde::Serialize;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::hub_install::{self, Join, Moved, Packed, HUB_MOVED};
use crate::config::Config;
use crate::core::events::Actor;
use crate::core::helpers::contract::HubTake;
use crate::core::helpers::{Away, HelperState, HubPlace, Reach};
use crate::core::identity::home::Identity;
use crate::core::identity::permissions::{CONNECTORS_VIEW, USERS_MANAGE};
use crate::course::{self, kinds, Event, How};
use crate::helpers::remote::RemoteHelper;
use crate::helpers::{Helpers, HOME_COMPUTER};
use crate::placement::PlacementService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, LinkOrigin, Uses, Zone};
use crate::secrets::SecretsService;
use crate::settings::definitions::{AWAY as AWAY_SETTING, HUB_EPOCH, HUB_EPOCHS, HUB_PLACE};
use crate::settings::SettingsService;
use crate::storage::Db;

/// Where this gateway runs as the hub: the setting, else what .env says (`PlacementConfig::hub_place`).
pub fn place(settings: &SettingsService, config: &Config) -> HubPlace {
    settings.get(&HUB_PLACE, None).unwrap_or(config.placement.hub_place)
}

/// The home's epoch: 0 until the hub first moves.
pub fn epoch(settings: &SettingsService) -> u64 {
    settings.get(&HUB_EPOCH, None).unwrap_or(0)
}

/// A people's word for a place.
pub fn place_words(place: HubPlace) -> String {
    match place {
        HubPlace::Home => crate::tr!("Дома"),
        HubPlace::Own => crate::tr!("На своём сервере"),
        HubPlace::Cloud => crate::tr!("В облаке DuoWave"),
    }
}

/// A regulator set while the hub is at `place`: refused, with what to do first, when it would not let the hub be there
/// (2.4).
pub fn regulator_fits(away: Away, place: HubPlace) -> Result<(), ApiError> {
    if away.lets_hub(place) {
        return Ok(());
    }
    Err(ApiError::conflict(match (place, away) {
        (HubPlace::Own, _) => crate::tr!("Хаб сейчас на сервере: сначала верните его домой."),
        (HubPlace::Cloud, Away::Home) => crate::tr!("Хаб сейчас в облаке DuoWave: сначала верните его домой."),
        _ => crate::tr!("Хаб сейчас в облаке DuoWave: сначала перенесите его домой или на свой сервер."),
    }))
}

/// The hub going to `place` (a move, or a person saying where it runs): refused when the regulator keeps it out.
pub fn place_allowed(away: Away, place: HubPlace) -> Result<(), ApiError> {
    if away.lets_hub(place) {
        return Ok(());
    }
    Err(ApiError::conflict(match (away, place) {
        (Away::Home, HubPlace::Own) => crate::tr!("Регулятор «Только дома» не пускает хаб на сервер."),
        (Away::Home, _) => crate::tr!("Регулятор «Только дома» не пускает хаб в облако DuoWave."),
        _ => crate::tr!("Регулятор «Дом и моё облако» не пускает хаб в облако DuoWave."),
    }))
}

/// The admins at home only: a person with the right to manage people, never a key, from the home's networks.
pub fn admin_at_home(caller: &Caller) -> Result<(), ApiError> {
    use crate::core::identity::principal::PrincipalKind;
    let principal = caller.permitted(USERS_MANAGE)?;
    if principal.kind != PrincipalKind::User {
        return Err(ApiError::forbidden(crate::tr!("Хаб переносит только администратор дома.")));
    }
    caller.zone_at_least(Zone::Home)
}

/// How long a count of the copies moves left stands before it is made again.
const KEPT_COUNTED: Duration = Duration::from_secs(60);

/// The helper contract a Турбо must speak to take the hub (`/home/v1/hub/*`).
pub const CONTRACT: u32 = 4;
/// How long a question over the link waits; a piece's sending more.
const ASK: Duration = Duration::from_secs(60);
const PIECE_WAIT: Duration = Duration::from_secs(300);
/// How many times a piece is sent before the move gives up.
const TRIES: u32 = 5;
/// How often the old hub asks the new one after the commit.
const WATCH: Duration = Duration::from_secs(5);
/// How long after the commit a person may keep the hub here when the new hub has not taken the home («Остаться хабом
/// здесь»): by then the connection key armed for the new hub has run out (crates/duowave-pc, `ARMED_FOR`).
const STAY_AFTER: Duration = Duration::from_secs(15 * 60);

/// What the computer gives a move (crates/duowave-pc): the station's build has none, and its hub does not move.
pub trait HubSeat: Send + Sync {
    /// The addresses this computer's link answers at, for the new hub to pair with it as its Турбо: none — it takes no
    /// link now, or nobody knows where it is.
    fn addresses(&self) -> Vec<String>;
    /// A connection key armed for the new hub: its quarter of an hour starts now.
    fn arm(&self) -> String;
    /// The key `arm` gave, taken again for `left` after this computer started again as the new hub's Турбо.
    fn arm_again(&self, _left: Duration) {}
    /// The stations whose voice comes to this computer. They stay with it after a move: the sheet names them before the
    /// move starts, and the move's word keeps which of them answer as the usual Alice afterwards (`Moved::alice`).
    fn stations(&self) -> Vec<SeatStation> {
        Vec::new()
    }
    /// The station whose gateway is the home's hub while this computer is its Турбо, by name: this computer holds a
    /// copy of that home, never the home, so the hub does not move from here.
    fn hub_on_station(&self) -> Option<String> {
        None
    }
}

/// A station whose voice comes to this computer, as a move's sheet tells it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeatStation {
    /// The device's tag: kept in the move's word for the start after it, never shown.
    #[serde(skip)]
    pub device: String,
    pub name: String,
    /// Its voice may go to Yandex now (its mode is not «Ваш ИИ»): after the move it answers as the usual Alice. A
    /// station that never talks to Yandex goes silent instead, so a move never sends its voice there.
    pub alice: bool,
}

/// Where a move stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// The Турбо is asked whether it takes the hub.
    Asking,
    /// The home paused and packed.
    Packing,
    /// The pieces go over the link.
    Sending,
    /// The commit is sent.
    Committing,
    /// The Турбо took the hub: this hub waits for its link, paused.
    Committed,
    /// It did not happen: this hub goes on.
    Failed,
    /// A person stopped it before the commit: this hub goes on.
    Aborted,
}

impl Stage {
    /// Still running: another move waits, a person may stop it before the commit.
    fn running(self) -> bool {
        matches!(self, Stage::Asking | Stage::Packing | Stage::Sending | Stage::Committing | Stage::Committed)
    }

    fn abortable(self) -> bool {
        matches!(self, Stage::Asking | Stage::Packing | Stage::Sending)
    }
}

/// A move as the panel shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveView {
    pub id: String,
    /// The Турбо's entry and the name people know it by.
    pub helper: String,
    pub name: String,
    pub stage: Stage,
    pub sent: u32,
    pub count: u32,
    pub bytes: u64,
    pub epoch: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub started: String,
}

struct Run {
    view: MoveView,
    cancel: CancellationToken,
    /// The Турбо's gateway id and its addresses.
    to: String,
    urls: Vec<String>,
    actor: Option<Actor>,
    started: Instant,
    /// When the commit went, or this start found it gone: «Остаться хабом здесь» a quarter of an hour on.
    committed: Option<Instant>,
    /// A person kept the hub here after the commit: the run's end says so.
    staying: bool,
}

/// The hub's move: the old hub's run (`start`, `abort`, `heard_epoch`) and the Турбо's taking (`take_*`).
pub struct HubMove {
    config: Arc<Config>,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    identity: Arc<Identity>,
    helpers: Arc<Helpers>,
    placement: Arc<PlacementService>,
    seat: OnceLock<Arc<dyn HubSeat>>,
    run: Mutex<Option<Run>>,
    /// The step-down is under way: the new hub's link and its word may both say so.
    stepping: AtomicBool,
    /// The Турбо's side: one question of a move at a time.
    taking: tokio::sync::Mutex<()>,
    /// The copies moves left here as last counted (a big folder is not walked at every look): when, how many, bytes.
    kept_seen: Mutex<Option<(Instant, usize, u64)>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl HubMove {
    pub fn new(
        config: Arc<Config>,
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        identity: Arc<Identity>,
        helpers: Arc<Helpers>,
        placement: Arc<PlacementService>,
    ) -> Arc<HubMove> {
        Arc::new(HubMove {
            config,
            db,
            settings,
            secrets,
            identity,
            helpers,
            placement,
            seat: OnceLock::new(),
            run: Mutex::new(None),
            stepping: AtomicBool::new(false),
            taking: tokio::sync::Mutex::new(()),
            kept_seen: Mutex::new(None),
        })
    }

    /// The computer's part: a computer's hub can move, the station's cannot.
    pub fn set_seat(&self, seat: Arc<dyn HubSeat>) {
        let _ = self.seat.set(seat);
    }

    /// The home is paused for a move: the API takes no changes (`pause_guard`), and its background work waits
    /// (`Db::held`: the clock, the inbox and the outbox, the night, the bot, the looks at the Турбо…).
    pub fn paused(&self) -> bool {
        self.db.held()
    }

    fn state_dir(&self) -> Result<std::path::PathBuf, ApiError> {
        self.config
            .skills
            .state_dir
            .clone()
            .ok_or_else(|| ApiError::conflict(crate::tr!("У этого хаба нет папки данных.")))
    }

    fn own_home(&self) -> String {
        self.identity.home().map(|home| home.id).unwrap_or_default()
    }

    /// The move now, or the last one since the start.
    pub fn view(&self) -> Option<MoveView> {
        locked(&self.run).as_ref().map(|run| run.view.clone())
    }

    /// Where the hub went, on a device that was the hub.
    pub fn moved(&self) -> Option<Moved> {
        self.settings.get(&HUB_MOVED, None)
    }

    /// The Турбо the hub may go to now, by their entries: on the line over the link, contract 4, the regulator lets the
    /// hub be where each is.
    pub fn candidates(&self) -> Vec<String> {
        self.turbos().into_iter().filter(|(_, take)| takes(*take)).map(|(id, _)| id).collect()
    }

    /// The Турбо of this home the hub could go to — on the line over the link, new enough, somewhere the regulator lets
    /// the hub be, and not the home's relay, which keeps no home — each with its own word on taking it (`hubTake` of its
    /// status: None from one that has not said yet, which the move asks).
    fn turbos(&self) -> Vec<(String, Option<HubTake>)> {
        if self.seat.get().is_none() {
            return Vec::new();
        }
        let away = self.helpers.away();
        self.helpers
            .views()
            .into_iter()
            .filter(|view| view.id != HOME_COMPUTER && view.enabled && view.state == HelperState::Up)
            .filter(|view| view.contract.unwrap_or(0) >= CONTRACT && !self.helpers.is_relay(&view.id))
            .filter_map(|view| {
                let entry = self.helpers.entry(&view.id)?;
                let remote = self.helpers.remote(&entry).filter(|remote| remote.linked())?;
                away.lets_hub(target_place(&entry, None))
                    .then(|| (view.id, remote.status().and_then(|status| status.hub_take)))
            })
            .collect()
    }

    fn set_stage(&self, id: &str, stage: Stage, why: Option<String>) {
        if let Some(run) = locked(&self.run).as_mut().filter(|run| run.view.id == id) {
            run.view.stage = stage;
            if why.is_some() {
                run.view.why = why;
            }
        }
    }

    fn progress(&self, id: &str, edit: impl FnOnce(&mut MoveView)) {
        if let Some(run) = locked(&self.run).as_mut().filter(|run| run.view.id == id) {
            edit(&mut run.view);
        }
    }

    /// «Сделать хабом»: the checks, then the move runs on its own; its view at once.
    pub fn start(self: &Arc<Self>, helper: &str, actor: Option<Actor>) -> Result<MoveView, ApiError> {
        if self.seat.get().is_none() || self.placement.role() == crate::placement::service::Role::Station {
            return Err(ApiError::conflict(crate::tr!(
                "Хаб на колонке пока не переезжает: переносится только хаб на компьютере или сервере."
            )));
        }
        // A Турбо of a hub on a station holds a copy of the home: moved from here, the home would have two hubs.
        if let Some(station) = self.seat.get().and_then(|seat| seat.hub_on_station()) {
            return Err(ApiError::conflict(crate::tr!(
                "Хаб этого дома на колонке «{station}». Сначала верните его на этот компьютер: «Вернуть хаб на компьютер» в окне колонки.",
                station = station
            )));
        }
        if self.moved().is_some() {
            return Err(ApiError::conflict(crate::tr!("Хаб уже переехал отсюда.")));
        }
        let entry = self
            .helpers
            .entry(helper)
            .filter(|entry| entry.id != HOME_COMPUTER)
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого Турбо нет.")))?;
        // The relay carries the panel from outside and keeps no home: it answers no move (owner's hand check 15.12).
        if self.helpers.is_relay(&entry.id) {
            return Err(ApiError::conflict(crate::tr!(
                "Пересылка не может стать хабом. Хаб переносится только на Турбо."
            )));
        }
        let view = self
            .helpers
            .views()
            .into_iter()
            .find(|view| view.id == entry.id)
            .ok_or_else(|| ApiError::not_found(crate::tr!("Такого Турбо нет.")))?;
        if !view.enabled || view.state != HelperState::Up {
            return Err(ApiError::conflict(crate::tr!("«{name}» сейчас не на связи.", name = entry.name.clone())));
        }
        let remote = self.helpers.remote(&entry).filter(|remote| remote.linked()).ok_or_else(|| {
            ApiError::conflict(crate::tr!("Хаб переносится только на Турбо, подключённый ключом подключения."))
        })?;
        if view.contract.unwrap_or(0) < CONTRACT {
            return Err(ApiError::conflict(crate::tr!(
                "На «{name}» DuoWave постарше: обновите его, чтобы перенести хаб.",
                name = entry.name.clone()
            )));
        }
        let name = entry.name.clone();
        let refused = match remote.status().and_then(|status| status.hub_take) {
            Some(HubTake::HelpOff) => Some(crate::tr!(
                "На «{name}» выключено «Помогать хабу»: включите его там, тогда хаб можно перенести туда.",
                name = name
            )),
            Some(HubTake::OtherHome) => Some(crate::tr!(
                "«{name}» только даёт силы этому дому: хаб переносится на Турбо, который подключён к хабу этого дома.",
                name = name
            )),
            Some(HubTake::Yes) | None => None,
        };
        if let Some(refused) = refused {
            return Err(ApiError::conflict(refused));
        }
        let state_dir = self.state_dir()?;
        if self.seat.get().is_some_and(|seat| seat.addresses().is_empty()) {
            return Err(ApiError::conflict(crate::tr!(
                "Новый хаб не сможет связаться с этим компьютером: задайте ему «Адрес снаружи»."
            )));
        }
        place_allowed(self.helpers.away(), target_place(&entry, None))?;
        let to = entry.helper_id.clone().unwrap_or_default();
        let epoch = epoch(&self.settings) + 1;
        let id = hub_install::new_move();
        let cancel = CancellationToken::new();
        let move_view = MoveView {
            id: id.clone(),
            helper: entry.id.clone(),
            name: entry.name.clone(),
            stage: Stage::Asking,
            sent: 0,
            count: 0,
            bytes: 0,
            epoch,
            why: None,
            started: crate::utils::time::now_iso(),
        };
        {
            let mut run = locked(&self.run);
            if run.as_ref().is_some_and(|run| run.view.stage.running()) {
                return Err(ApiError::conflict(crate::tr!("Хаб уже переезжает.")));
            }
            let mut urls = vec![entry.url.clone()];
            urls.extend(entry.also.iter().cloned());
            *run = Some(Run {
                view: move_view.clone(),
                cancel: cancel.clone(),
                to,
                urls,
                actor: actor.clone(),
                started: Instant::now(),
                committed: None,
                staying: false,
            });
        }
        tracing::info!(target: "home", "hub move {id}: to «{}», epoch {epoch}", entry.name);
        let me = self.clone();
        tokio::spawn(async move {
            let outcome = tokio::select! {
                outcome = me.lead(&id, &remote, &entry, epoch, &state_dir) => outcome,
                _ = cancel.cancelled() => Err(Ended::Aborted),
            };
            me.ended(&id, Some(&remote), &state_dir, outcome).await;
        });
        Ok(move_view)
    }

    /// «Отменить» before the commit: the move stops, the Турбо drops its pieces, this hub goes on.
    pub fn abort(&self, actor: Option<Actor>) -> Result<MoveView, ApiError> {
        let mut run = locked(&self.run);
        let Some(run) = run.as_mut().filter(|run| run.view.stage.running()) else {
            return Err(ApiError::conflict(crate::tr!("Хаб сейчас не переезжает.")));
        };
        if !run.view.stage.abortable() {
            return Err(ApiError::conflict(crate::tr!(
                "Новый хаб уже взял дом: вернуть хаб сюда можно новым переездом оттуда."
            )));
        }
        run.actor = actor.or(run.actor.take());
        run.cancel.cancel();
        Ok(run.view.clone())
    }

    /// Whether a person may keep the hub here now: the commit went a quarter of an hour ago and the new hub has not
    /// taken the home since.
    fn may_stay(&self) -> bool {
        locked(&self.run).as_ref().is_some_and(|run| {
            run.view.stage == Stage::Committed && run.committed.is_some_and(|at| at.elapsed() >= STAY_AFTER)
        })
    }

    /// «Остаться хабом здесь» (docs/plans/self-host.md, 2.3): the new hub has not taken the home a quarter of an hour
    /// after the commit — it is gone, or cannot start. This hub goes on with an epoch above the move's, so the home's
    /// devices refuse the new one should it start after all; the Турбо, when it answers, drops the snapshot.
    pub fn stay(&self, actor: Option<Actor>) -> Result<MoveView, ApiError> {
        let mut run = locked(&self.run);
        let Some(run) = run.as_mut().filter(|run| run.view.stage == Stage::Committed) else {
            return Err(ApiError::conflict(crate::tr!("Хаб сейчас не ждёт нового.")));
        };
        if !run.committed.is_some_and(|at| at.elapsed() >= STAY_AFTER) {
            return Err(ApiError::conflict(crate::tr!(
                "Новый хаб ещё ставит дом. Остаться хабом здесь можно через четверть часа после переноса."
            )));
        }
        self.settings.set(&HUB_EPOCH, &(run.view.epoch + 1), actor.clone())?;
        run.staying = true;
        run.actor = actor.or(run.actor.take());
        run.cancel.cancel();
        Ok(run.view.clone())
    }

    /// The move's steps up to the commit and the watch after it.
    async fn lead(
        &self,
        id: &str,
        remote: &Arc<RemoteHelper>,
        entry: &crate::core::helpers::HelperSetting,
        epoch: u64,
        state_dir: &std::path::Path,
    ) -> Result<(), Ended> {
        let me = self.identity.as_helper();
        // Room on both disks before anything is packed: here for the archive and its pieces, there for the home (the
        // Турбо checks its own by the size it is told).
        let (config, db) = (self.config.clone(), self.db.clone());
        let size = tokio::task::spawn_blocking(move || {
            db.file().map(|database| hub_install::home_size(&config, database)).unwrap_or(0)
        })
        .await
        .map_err(|error| Ended::Failed(error.to_string()))?;
        hub_install::room(state_dir, hub_install::room_to_pack(size)).map_err(|(need, free)| {
            Ended::Refused(crate::tr!(
                "На этом хабе мало места для переезда: нужно около {need}, свободно {free}.",
                need = need,
                free = free
            ))
        })?;
        let asked = json!({
            "move": id, "home": self.own_home(), "epoch": epoch, "from": me.id, "fromName": me.name, "bytes": size,
        });
        let have = ask(remote, "have", &asked).await.map_err(Ended::Refused)?;
        let told = have.get("place").and_then(Value::as_str).and_then(HubPlace::parse);
        place_allowed(self.helpers.away(), target_place(entry, told)).map_err(|error| Ended::Refused(error.message))?;
        // The home pauses: no changes through the API and no background work from now until the move ends.
        self.db.hold(true);
        self.set_stage(id, Stage::Packing, None);
        let (config, db, secrets, move_id) =
            (self.config.clone(), self.db.clone(), self.secrets.clone(), id.to_string());
        let packed = tokio::task::spawn_blocking(move || hub_install::pack(&config, &db, &secrets, &move_id))
            .await
            .map_err(|error| Ended::Failed(error.to_string()))?
            .map_err(Ended::Failed)?;
        self.progress(id, |view| {
            view.stage = Stage::Sending;
            view.count = packed.count();
            view.bytes = packed.bytes;
        });
        self.send(id, remote, &packed, have).await?;
        let ready = json!({ "move": id, "sums": packed.sums, "bytes": packed.bytes });
        ask(remote, "ready", &ready).await.map_err(Ended::Failed)?;
        let seat = self.seat.get().cloned().ok_or_else(|| Ended::Failed("no seat".into()))?;
        let urls = seat.addresses();
        if urls.is_empty() {
            return Err(Ended::Failed(crate::tr!(
                "Новый хаб не сможет связаться с этим компьютером: задайте ему «Адрес снаружи»."
            )));
        }
        let key = seat.arm();
        self.set_stage(id, Stage::Committing, None);
        let ms = locked(&self.run).as_ref().map(|run| run.started.elapsed().as_millis() as u64).unwrap_or(0);
        let commit = json!({
            "move": id,
            "key": base64::engine::general_purpose::STANDARD.encode(packed.key),
            "epoch": epoch,
            "ms": ms,
            "hub": { "urls": urls, "key": key, "name": me.name },
        });
        if let Err(why) = ask(remote, "commit", &commit).await {
            // The answer may be lost after the Турбо took it: its word decides.
            let state = ask(remote, "have", &asked).await.ok();
            if !state.as_ref().is_some_and(|state| matches!(state["state"].as_str(), Some("committed" | "installed"))) {
                return Err(Ended::Failed(why));
            }
        }
        hub_install::forget_move(state_dir, id);
        let waiting = hub_install::Waiting {
            id: id.to_string(),
            helper: entry.id.clone(),
            moved: Moved {
                home: self.own_home(),
                epoch,
                to: entry.helper_id.clone().unwrap_or_default(),
                to_name: entry.name.clone(),
                urls: locked(&self.run).as_ref().map(|run| run.urls.clone()).unwrap_or_default(),
                at: crate::utils::time::now_iso(),
                kept: String::new(),
                bytes: packed.bytes,
                ms,
                told: false,
                alice: seat
                    .stations()
                    .into_iter()
                    .filter(|station| station.alice)
                    .map(|station| station.device)
                    .collect(),
                folders: Vec::new(),
            },
        };
        // Kept on disk: a start meanwhile waits on, paused, and never takes the home back by itself.
        if let Err(error) = hub_install::wait_for_new_hub(state_dir, &waiting) {
            tracing::error!(target: "home", "hub move {id}: the wait is not written: {error}");
        }
        self.set_stage(id, Stage::Committed, None);
        if let Some(run) = locked(&self.run).as_mut().filter(|run| run.view.id == id) {
            run.committed = Some(Instant::now());
        }
        tracing::info!(target: "home", "hub move {id}: committed; waiting for the new hub");
        self.watch(remote, &waiting).await
    }

    /// After the commit: paused until the new hub's link comes with the new epoch (`heard_epoch`) or the Турбо says it
    /// installed the home — then this hub steps down —, or says its install failed — then this hub goes on.
    async fn watch(&self, remote: &RemoteHelper, waiting: &hub_install::Waiting) -> Result<(), Ended> {
        let asked = json!({ "move": waiting.id });
        loop {
            tokio::time::sleep(WATCH).await;
            let Ok(state) = ask(remote, "have", &asked).await else { continue };
            match state["state"].as_str() {
                Some("failed") => {
                    let why = state["why"].as_str().unwrap_or_default().to_string();
                    return Err(Ended::Failed(crate::tr!("Новый хаб не смог поставить дом: {why}", why = why)));
                }
                Some("installed") => {
                    self.step_down(waiting);
                    return Ok(());
                }
                _ => {}
            }
        }
    }

    /// The new hub took the home: this hub sets it aside and starts again as a device of it.
    fn step_down(&self, waiting: &hub_install::Waiting) {
        if self.stepping.swap(true, Ordering::SeqCst) {
            return;
        }
        let Ok(state_dir) = self.state_dir() else { return };
        let mut moved = waiting.moved.clone();
        moved.at = crate::utils::time::now_iso();
        if let Err(error) = hub_install::step_down_later(&state_dir, &moved) {
            tracing::error!(target: "home", "hub move {}: the step-down is not written: {error}", waiting.id);
            self.stepping.store(false, Ordering::SeqCst);
            return;
        }
        tracing::info!(target: "home", "hub move {}: the new hub took the home (epoch {}): stepping down", waiting.id, moved.epoch);
        self.placement.restart();
    }

    /// The pieces the Турбо does not hold yet, each tried again a few times; between tries its `have` says what it
    /// holds, so a dropped link resumes where it was.
    async fn send(&self, id: &str, remote: &Arc<RemoteHelper>, packed: &Packed, have: Value) -> Result<(), Ended> {
        let held = |have: &Value| -> Vec<u32> {
            have.get("held")
                .and_then(Value::as_array)
                .map(|held| held.iter().filter_map(Value::as_u64).map(|index| index as u32).collect())
                .unwrap_or_default()
        };
        let mut holds = held(&have);
        let count = packed.count();
        for index in 0..count {
            let mut tries = 0;
            while !holds.contains(&index) {
                let bytes = packed.piece(index).map_err(|error| Ended::Failed(error.to_string()))?;
                let sum = &packed.sums[index as usize];
                match send_piece(remote, id, index, count, sum, bytes).await {
                    Ok(()) => holds.push(index),
                    Err(why) => {
                        tries += 1;
                        if tries >= TRIES {
                            return Err(Ended::Failed(why));
                        }
                        tokio::time::sleep(Duration::from_secs(2 * u64::from(tries))).await;
                        let asked = json!({ "move": id });
                        if let Ok(have) = ask(remote, "have", &asked).await {
                            holds = held(&have);
                        }
                    }
                }
            }
            self.progress(id, |view| view.sent = (index + 1).max(view.sent));
        }
        Ok(())
    }

    /// The move ended before or after its commit: what it did, written to the event log; the home goes on unless the
    /// new hub took it.
    async fn ended(
        &self,
        id: &str,
        remote: Option<&Arc<RemoteHelper>>,
        state_dir: &std::path::Path,
        outcome: Result<(), Ended>,
    ) {
        let Err(ended) = outcome else { return };
        let (committed, staying) = locked(&self.run)
            .as_ref()
            .filter(|run| run.view.id == id)
            .map_or((false, false), |run| (run.view.stage == Stage::Committed, run.staying));
        let ended = if staying { Ended::Stayed } else { ended };
        if let Some(remote) = remote {
            if matches!(ended, Ended::Aborted) && !committed {
                let _ = ask(remote, "abort", &json!({ "move": id })).await;
            }
            // A move that broke before its commit: the pieces the Турбо holds would only take its disk (a next move is
            // a new one). A commit it took after all stays: its own word decides (`take_abort`).
            if matches!(ended, Ended::Failed(_)) && !committed {
                let _ =
                    tokio::time::timeout(Duration::from_secs(10), ask(remote, "abort", &json!({ "move": id }))).await;
            }
            // The Турбо that answers drops a commit it has not put in place.
            if matches!(ended, Ended::Stayed) {
                let stay = json!({ "move": id, "stay": true });
                let _ = tokio::time::timeout(Duration::from_secs(10), ask(remote, "abort", &stay)).await;
            }
        }
        hub_install::forget_move(state_dir, id);
        hub_install::wait_over(state_dir);
        self.db.hold(false);
        let (stage, outcome, why) = match ended {
            Ended::Aborted => (Stage::Aborted, "aborted", None),
            Ended::Refused(why) => (Stage::Failed, "refused", Some(why)),
            Ended::Failed(why) => (Stage::Failed, "failed", Some(why)),
            Ended::Stayed => (Stage::Failed, "stayed", Some(crate::tr!("Хаб остался здесь: новый хаб не взял дом."))),
        };
        self.set_stage(id, stage, why.clone());
        let (view, to, actor, ms) = match locked(&self.run).as_ref() {
            Some(run) => {
                (run.view.clone(), run.to.clone(), run.actor.clone(), run.started.elapsed().as_millis() as u64)
            }
            None => return,
        };
        tracing::warn!(target: "home", "hub move {id}: {outcome}{}", why.as_deref().map(|why| format!(": {why}")).unwrap_or_default());
        let who = actor.as_ref().map(|actor| course::person(&actor.id)).unwrap_or_else(|| course::DUOWAVE.to_string());
        let event = Event::new(course::NONE, kinds::HUB_MOVE_FAILED, who, How::Seen).data(json!({
            "from": self.identity.as_helper().id, "to": to, "to_name": view.name, "epoch": view.epoch,
            "bytes": view.bytes, "ms": ms, "outcome": outcome, "why": why,
        }));
        self.db.course().write(event);
        if outcome == "stayed" {
            // The home's links start again with the new epoch: its devices learn it before the new hub could come.
            self.placement.restart();
        }
    }

    /// A link of this home came with `epoch` (the link server heard it, crates/duowave-pc): when it is the new hub's
    /// after this hub's commit, this hub steps down at once.
    pub fn heard_epoch(&self, home: &str, epoch: u64) {
        let Ok(state_dir) = self.state_dir() else { return };
        let Some(waiting) = hub_install::waiting(&state_dir) else { return };
        if waiting.moved.epoch == epoch && waiting.moved.home == home {
            self.step_down(&waiting);
        }
    }

    /// After the start: the event of an install or a step-down done at it, and the old hub paired with as this hub's
    /// Турбо through the key it gave in the commit — tried for its quarter of an hour.
    pub fn after_start(self: &Arc<Self>) {
        let Some(state_dir) = self.config.skills.state_dir.clone() else { return };
        if let Some(installed) = hub_install::installed_untold(&state_dir) {
            let event = Event::new(course::NONE, kinds::HUB_MOVED, course::DUOWAVE, How::Seen).data(json!({
                "from": installed.from, "to": self.identity.as_helper().id, "to_name": self.identity.as_helper().name,
                "epoch": installed.epoch, "bytes": installed.bytes, "ms": installed.ms, "outcome": "installed",
                "folders": installed.folders,
            }));
            self.db.course().write(event);
            hub_install::mark_told(&state_dir, installed);
        }
        // An old hub started again as the new hub's Турбо: the key it armed for the new hub in the commit is taken
        // again for what is left of its quarter of an hour, which the start forgot (the hand check of 15.12).
        if let (Some(moved), Some(seat)) = (self.moved(), self.seat.get()) {
            if let Ok(at) = chrono::DateTime::parse_from_rfc3339(&moved.at) {
                let since = (chrono::Utc::now() - at.with_timezone(&chrono::Utc)).to_std().unwrap_or_default();
                seat.arm_again(STAY_AFTER.saturating_sub(since));
            }
        }
        if let Some(moved) = hub_install::stepped_down_untold(&state_dir) {
            let event = Event::new(course::NONE, kinds::HUB_MOVED, course::DUOWAVE, How::Seen).data(json!({
                "from": self.identity.as_helper().id, "to": moved.to, "to_name": moved.to_name, "epoch": moved.epoch,
                "bytes": moved.bytes, "ms": moved.ms, "outcome": "stepped_down", "folders": moved.folders,
            }));
            self.db.course().write(event);
            hub_install::mark_stepped_down_told(&state_dir, moved);
        }
        if let Some(waiting) = hub_install::waiting(&state_dir) {
            self.wait_on(waiting, state_dir.clone());
        }
        let Some(join) = hub_install::join_waiting(&state_dir) else { return };
        let me = self.clone();
        tokio::spawn(async move {
            let until = Instant::now() + Duration::from_secs(15 * 60);
            // The helpers start with the gateway: give their links a moment.
            tokio::time::sleep(Duration::from_secs(3)).await;
            while Instant::now() < until {
                match me.pair_with_old_hub(&join).await {
                    Ok(id) => {
                        tracing::info!(target: "home", "hub move: the old hub «{}» is this hub's Турбо «{id}» now", join.name);
                        hub_install::joined(&state_dir);
                        return;
                    }
                    Err(why) => tracing::warn!(target: "home", "hub move: the old hub is not paired yet: {why}"),
                }
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
            tracing::warn!(target: "home", "hub move: the old hub's key ran out; it joins by its code or key now");
            hub_install::joined(&state_dir);
        });
    }

    /// A start after the commit: the home stays paused and the wait goes on.
    fn wait_on(self: &Arc<Self>, waiting: hub_install::Waiting, state_dir: std::path::PathBuf) {
        self.db.hold(true);
        let cancel = CancellationToken::new();
        let moved = &waiting.moved;
        *locked(&self.run) = Some(Run {
            view: MoveView {
                id: waiting.id.clone(),
                helper: waiting.helper.clone(),
                name: moved.to_name.clone(),
                stage: Stage::Committed,
                sent: 0,
                count: 0,
                bytes: moved.bytes,
                epoch: moved.epoch,
                why: None,
                started: moved.at.clone(),
            },
            cancel: cancel.clone(),
            to: moved.to.clone(),
            urls: moved.urls.clone(),
            actor: None,
            started: Instant::now(),
            committed: Some(Instant::now()),
            staying: false,
        });
        tracing::info!(target: "home", "hub move {}: committed before this start; still waiting for the new hub", waiting.id);
        let me = self.clone();
        tokio::spawn(async move {
            let remote = me.helpers.entry(&waiting.helper).and_then(|entry| me.helpers.remote(&entry));
            let outcome = match remote.as_ref() {
                Some(remote) => tokio::select! {
                    outcome = me.watch(remote, &waiting) => outcome,
                    _ = cancel.cancelled() => Err(Ended::Aborted),
                },
                None => {
                    tracing::warn!(target: "home", "hub move {}: its Турбо is not among the helpers; its link or «Остаться хабом здесь» ends the wait", waiting.id);
                    cancel.cancelled().await;
                    Err(Ended::Aborted)
                }
            };
            me.ended(&waiting.id, remote.as_ref(), &state_dir, outcome).await;
        });
    }

    /// The old hub paired as this hub's Турбо: at the first of its addresses that answers, by its kind at that address.
    async fn pair_with_old_hub(&self, join: &Join) -> Result<String, String> {
        let connection = crate::helpers::link::ConnectionKey::parse(join.key.trim()).ok_or("no connection key")?;
        let me = crate::helpers::remote::Me::of(&self.identity);
        let home_key = self.secrets.get(crate::core::identity::home::HOME_KEY).unwrap_or_default();
        let mut last = String::new();
        for url in &join.urls {
            let Some(url) = crate::helpers::routes::link_url(url) else { continue };
            let check = self.helpers.pair_check(None);
            let timing = self.helpers.link_timing();
            match crate::helpers::link::pair(&url, &connection, &me, &home_key, &timing, false, &check).await {
                Ok(paired) => {
                    let name = Some(join.name.clone()).filter(|name| !name.trim().is_empty());
                    return self
                        .helpers
                        .add_linked(&url, name, None, Vec::new(), None, paired, None)
                        .await
                        .map(|(id, _)| id)
                        .map_err(|error| error.message);
                }
                Err(error) => last = error.into_api(&url).message,
            }
        }
        Err(last)
    }

    // ── The Турбо's side: `/home/v1/hub/*` ──

    fn taking_checks(&self, link: &LinkOrigin, epoch: Option<u64>) -> Result<std::path::PathBuf, ApiError> {
        if self.seat.get().is_none() {
            return Err(ApiError::conflict(crate::tr!("Хабом может стать только компьютер или сервер.")));
        }
        if locked(&self.run).as_ref().is_some_and(|run| run.view.stage.running()) {
            return Err(ApiError::conflict(crate::tr!("Этот хаб сам сейчас переезжает.")));
        }
        if let Some(epoch) = epoch {
            let known =
                self.settings.get(&HUB_EPOCHS, None).unwrap_or_default().get(&link.home.id).copied().unwrap_or(0);
            if epoch <= known {
                return Err(ApiError::conflict(crate::tr!(
                    "Этот Турбо уже знает хаб этого дома новее: переезд с этого хаба не нужен."
                )));
            }
        }
        self.state_dir()
    }

    /// `have`: whether this gateway takes the move, which pieces it holds, its place; once committed, what came of it.
    pub async fn take_have(&self, link: &LinkOrigin, body: &Value) -> Result<Value, ApiError> {
        let _one = self.taking.lock().await;
        let id = move_of(body)?;
        let state_dir = self.state_dir()?;
        if let Some((state, why)) = hub_install::outcome(&state_dir, &id) {
            return Ok(json!({ "move": id, "state": state, "why": why, "held": [] }));
        }
        let epoch = body.get("epoch").and_then(Value::as_u64);
        let state_dir = self.taking_checks(link, epoch)?;
        let place = place(&self.settings, &self.config);
        match hub_install::incoming(&state_dir).filter(|incoming| incoming.id == id) {
            Some(_) => {}
            None => {
                let epoch = epoch.ok_or_else(|| ApiError::bad_request("epoch".to_string()))?;
                let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
                let told = hub_install::Incoming {
                    id: id.clone(),
                    home: link.home.id.clone(),
                    epoch,
                    from: text("from"),
                    from_name: text("fromName"),
                    sums: Vec::new(),
                    bytes: 0,
                };
                hub_install::begin(&state_dir, &told).map_err(|error| ApiError::internal(error.to_string()))?;
                // Room for the home by the size the old hub counted, once any other move's pieces are gone (an older
                // hub says none).
                let size = body.get("bytes").and_then(Value::as_u64).filter(|size| *size > 0);
                if let Some(Err((need, free))) =
                    size.map(|size| hub_install::room(&state_dir, hub_install::room_to_take(size)))
                {
                    hub_install::abort(&state_dir, &id);
                    return Err(ApiError::conflict(crate::tr!(
                        "На новом хабе мало места для дома: нужно около {need}, свободно {free}.",
                        need = need,
                        free = free
                    )));
                }
                tracing::info!(target: "home", "hub move {id}: «{}» offers this computer the hub", told.from_name);
            }
        }
        Ok(json!({
            "move": id, "state": "receiving", "place": place.as_str(), "held": hub_install::held(&state_dir, &id),
        }))
    }

    /// A piece: checked against its sum and kept; nothing else changes.
    pub async fn take_piece(
        &self,
        link: &LinkOrigin,
        id: &str,
        index: u32,
        sum: &str,
        bytes: &[u8],
    ) -> Result<Value, ApiError> {
        let _one = self.taking.lock().await;
        if !hub_install::valid_move(id) {
            return Err(ApiError::bad_request("move".to_string()));
        }
        let state_dir = self.taking_checks(link, None)?;
        hub_install::store_piece(&state_dir, id, index, sum, bytes).map_err(ApiError::conflict)?;
        Ok(json!({ "move": id, "index": index }))
    }

    /// `ready`: every piece is here and fits its sum.
    pub async fn take_ready(&self, link: &LinkOrigin, body: &Value) -> Result<Value, ApiError> {
        let _one = self.taking.lock().await;
        let id = move_of(body)?;
        let state_dir = self.taking_checks(link, None)?;
        let sums: Vec<String> = body
            .get("sums")
            .and_then(Value::as_array)
            .map(|sums| sums.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let bytes = body.get("bytes").and_then(Value::as_u64).unwrap_or(0);
        hub_install::ready(&state_dir, &id, &sums, bytes).map_err(ApiError::conflict)?;
        Ok(json!({ "move": id, "ready": true }))
    }

    /// The commit: the snapshot opened with the move's key and its secrets sealed again here; this gateway starts
    /// again in a moment and installs it.
    pub async fn take_commit(&self, link: &LinkOrigin, body: &Value) -> Result<Value, ApiError> {
        let _one = self.taking.lock().await;
        let id = move_of(body)?;
        let state_dir = self.taking_checks(link, None)?;
        let key = body
            .get("key")
            .and_then(Value::as_str)
            .and_then(|key| base64::engine::general_purpose::STANDARD.decode(key).ok())
            .and_then(|key| <[u8; 32]>::try_from(key.as_slice()).ok())
            .ok_or_else(|| ApiError::bad_request("key".to_string()))?;
        let hub = body.get("hub").cloned().unwrap_or(Value::Null);
        let join = Join {
            urls: hub
                .get("urls")
                .and_then(Value::as_array)
                .map(|urls| urls.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default(),
            key: hub.get("key").and_then(Value::as_str).unwrap_or_default().to_string(),
            name: hub.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        };
        let ms = body.get("ms").and_then(Value::as_u64).unwrap_or(0);
        let (secrets, dir, move_id) = (self.secrets.clone(), state_dir.clone(), id.clone());
        tokio::task::spawn_blocking(move || hub_install::commit(&dir, &secrets, &move_id, &key, join, ms))
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?
            .map_err(ApiError::conflict)?;
        tracing::info!(target: "home", "hub move {id}: committed here; starting again to take the home");
        // The answer leaves first (the restart waits a second).
        self.placement.restart();
        Ok(json!({ "move": id, "state": "committed" }))
    }

    /// A move given up before its commit: its pieces go.
    pub async fn take_abort(&self, link: &LinkOrigin, body: &Value) -> Result<Value, ApiError> {
        let _one = self.taking.lock().await;
        let id = move_of(body)?;
        let state_dir = self.state_dir()?;
        let _ = link;
        match hub_install::outcome(&state_dir, &id) {
            None => hub_install::abort(&state_dir, &id),
            // The old hub stayed the hub («Остаться хабом здесь») before this gateway put the home in place: the commit
            // goes with its snapshot.
            Some(("committed", _)) if body.get("stay").and_then(Value::as_bool) == Some(true) => {
                hub_install::drop_commit(&state_dir, &id);
            }
            Some(_) => {}
        }
        Ok(json!({ "move": id, "state": "aborted" }))
    }
}

/// A Турбо's word on taking the hub lets it be offered: yes, or not said (an older one, asked at the move).
fn takes(take: Option<HubTake>) -> bool {
    take.is_none_or(|take| take == HubTake::Yes)
}

/// How a move ended before it was done.
#[derive(Debug)]
enum Ended {
    Aborted,
    /// A person kept the hub here after the commit («Остаться хабом здесь»).
    Stayed,
    Refused(String),
    Failed(String),
}

fn move_of(body: &Value) -> Result<String, ApiError> {
    body.get("move")
        .and_then(Value::as_str)
        .filter(|id| hub_install::valid_move(id))
        .map(str::to_string)
        .ok_or_else(|| ApiError::bad_request("move".to_string()))
}

/// Where the hub would be on a Турбо: its kind, its address and what it says of itself — the farthest counts.
fn target_place(entry: &crate::core::helpers::HelperSetting, told: Option<HubPlace>) -> HubPlace {
    let by_reach = match crate::helpers::reach_of(entry) {
        Reach::Home => HubPlace::Home,
        _ => HubPlace::Own,
    };
    let place = HubPlace::of_kind(entry.kind).farther(by_reach);
    told.map_or(place, |told| place.farther(told))
}

/// A question to the Турбо over the link (`/home/v1/hub/<what>`): its answer, or the words it refused with.
async fn ask(remote: &RemoteHelper, what: &str, body: &Value) -> Result<Value, String> {
    let response = crate::utils::http::client()
        .post(format!("{}/home/v1/hub/{what}", remote.base().trim_end_matches('/')))
        .bearer_auth(remote.credential())
        .json(body)
        .timeout(ASK)
        .send()
        .await
        .map_err(|error| crate::tr!("Турбо не ответил: {error}", error = error.to_string()))?;
    answer(response).await
}

async fn send_piece(
    remote: &RemoteHelper,
    id: &str,
    index: u32,
    count: u32,
    sum: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let response = crate::utils::http::client()
        .post(format!(
            "{}/home/v1/hub/piece?move={id}&index={index}&count={count}&sum={sum}",
            remote.base().trim_end_matches('/')
        ))
        .bearer_auth(remote.credential())
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
        .body(bytes)
        .timeout(PIECE_WAIT)
        .send()
        .await
        .map_err(|error| crate::tr!("Турбо не ответил: {error}", error = error.to_string()))?;
    answer(response).await.map(drop)
}

async fn answer(response: reqwest::Response) -> Result<Value, String> {
    let status = response.status();
    // A Турбо of a build before the move has no `/home/v1/hub/*`.
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(crate::tr!("На Турбо DuoWave постарше: обновите его, чтобы перенести хаб."));
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body);
    }
    let said = body.get("error").and_then(Value::as_str).or_else(|| body.get("message").and_then(Value::as_str));
    Err(said.map(str::to_string).unwrap_or_else(|| crate::tr!("Турбо отказал ({status}).", status = status.as_u16())))
}

// ── The routes ──

pub fn routes<S>() -> Router<S>
where
    S: crate::platform::http::RouteState + crate::platform::http::Provides<Arc<HubMove>>,
{
    Router::new()
        .route("/api/v1/home/hub", get(view))
        .route("/api/v1/home/hub/place", put(set_place))
        .route("/api/v1/home/hub/move", post(start_move))
        .route("/api/v1/home/hub/move/abort", post(abort_move))
        .route("/api/v1/home/hub/move/stay", post(stay_move))
        .route("/api/v1/home/hub/moved", get(moved))
        .route("/api/v1/home/hub/kept/remove", post(remove_kept))
}

/// Where the hub is, what the regulator says of it, the home's epoch.
pub fn view_of(settings: &SettingsService, config: &Config) -> Value {
    let place = place(settings, config);
    let away = settings.get(&AWAY_SETTING, None).unwrap_or_default();
    json!({
        "place": place.as_str(),
        "placeWords": place_words(place),
        "placeFromEnv": settings.get(&HUB_PLACE, None).is_none(),
        "away": away,
        "lets": away.lets_hub(place),
        "epoch": epoch(settings),
    })
}

impl HubMove {
    /// The view with the move, the Турбо it may go to, and where it went.
    pub fn full_view(&self) -> Value {
        let mut view = view_of(&self.settings, &self.config);
        let on_station = self.seat.get().and_then(|seat| seat.hub_on_station());
        view["canMove"] = json!(self.seat.get().is_some() && self.moved().is_none() && on_station.is_none());
        view["hubOnStation"] = json!(on_station);
        view["move"] = json!(self.view());
        let turbos = self.turbos();
        let with = |pick: fn(Option<HubTake>) -> bool| -> Vec<&String> {
            turbos.iter().filter(|(_, take)| pick(*take)).map(|(id, _)| id).collect()
        };
        view["candidates"] = json!(with(takes));
        // A Турбо joined to this hub with «Помогать хабу» off: its window says what to switch on there.
        view["helpOff"] = json!(with(|take| take == Some(HubTake::HelpOff)));
        // A Турбо that only lends this home its muscles: its window says why the hub never moves there.
        view["otherHome"] = json!(with(|take| take == Some(HubTake::OtherHome)));
        view["moved"] = json!(self.moved());
        view["paused"] = json!(self.paused());
        view["canStay"] = json!(self.may_stay());
        view["stations"] = json!(self.seat.get().map(|seat| seat.stations()).unwrap_or_default());
        view["kept"] = self.kept_view();
        view
    }

    /// The copies moves left on this device, as «Где хаб» shows them: how many, their size; counted again a minute
    /// after the last count.
    fn kept_view(&self) -> Value {
        let mut seen = locked(&self.kept_seen);
        let fresh = seen.filter(|(at, _, _)| at.elapsed() < KEPT_COUNTED);
        let (count, bytes) = match (fresh, self.state_dir()) {
            (Some((_, count, bytes)), _) => (count, bytes),
            (None, Ok(state_dir)) => {
                let kept = hub_install::kept(&state_dir, &self.config);
                let counted = (kept.len(), kept.iter().map(|kept| kept.bytes).sum::<u64>());
                *seen = Some((Instant::now(), counted.0, counted.1));
                counted
            }
            (None, Err(_)) => (0, 0),
        };
        json!({ "count": count, "bytes": bytes, "size": hub_install::size_words(bytes) })
    }

    /// «Удалить старые копии»: what moves left here goes, never while the hub moves (docs/plans/self-host.md, 2.3).
    pub async fn remove_kept(&self, actor: Option<Actor>) -> Result<(), ApiError> {
        if self.paused() || locked(&self.run).as_ref().is_some_and(|run| run.view.stage.running()) {
            return Err(ApiError::conflict(crate::tr!(
                "Хаб переезжает: старые копии можно удалить, когда он закончит."
            )));
        }
        let (state_dir, config) = (self.state_dir()?, self.config.clone());
        let (count, bytes) = tokio::task::spawn_blocking(move || hub_install::remove_kept(&state_dir, &config))
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?;
        *locked(&self.kept_seen) = None;
        tracing::info!(target: "home", "hub: {count} copies moves left removed, {bytes} bytes");
        if count > 0 {
            let who =
                actor.as_ref().map(|actor| course::person(&actor.id)).unwrap_or_else(|| course::DUOWAVE.to_string());
            let event = Event::new(course::NONE, kinds::HUB_COPIES_REMOVED, who, How::Said)
                .data(json!({ "count": count, "bytes": bytes }));
            self.db.course().write(event);
        }
        Ok(())
    }
}

async fn view(Uses(hub): Uses<Arc<HubMove>>, caller: Caller) -> ApiResult<Value> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(hub.full_view()))
}

/// `{place}`: where this hub runs, said by an admin at home; the regulator must let it be there.
async fn set_place(Uses(hub): Uses<Arc<HubMove>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    admin_at_home(&caller)?;
    let place = body
        .get("place")
        .and_then(Value::as_str)
        .and_then(HubPlace::parse)
        .ok_or_else(|| ApiError::bad_request(crate::tr!("place: home, own или cloud.")))?;
    let away = hub.settings.get(&AWAY_SETTING, None).unwrap_or_default();
    place_allowed(away, place)?;
    hub.settings.set(&HUB_PLACE, &place, caller.actor())?;
    tracing::info!(target: "home", "hub: its place is «{}» now", place.as_str());
    Ok(ok(hub.full_view()))
}

/// `{helper}`: «Сделать хабом».
async fn start_move(Uses(hub): Uses<Arc<HubMove>>, caller: Caller, Body(body): Body<Value>) -> ApiResult<Value> {
    admin_at_home(&caller)?;
    let helper =
        body.get("helper").and_then(Value::as_str).ok_or_else(|| ApiError::bad_request("helper".to_string()))?;
    hub.start(helper, caller.actor())?;
    Ok(ok(hub.full_view()))
}

async fn abort_move(Uses(hub): Uses<Arc<HubMove>>, caller: Caller) -> ApiResult<Value> {
    admin_at_home(&caller)?;
    hub.abort(caller.actor())?;
    Ok(ok(hub.full_view()))
}

/// «Остаться хабом здесь»: after a commit the new hub did not follow.
async fn stay_move(Uses(hub): Uses<Arc<HubMove>>, caller: Caller) -> ApiResult<Value> {
    admin_at_home(&caller)?;
    hub.stay(caller.actor())?;
    Ok(ok(hub.full_view()))
}

/// «Удалить старые копии»: an admin at home.
async fn remove_kept(Uses(hub): Uses<Arc<HubMove>>, caller: Caller) -> ApiResult<Value> {
    admin_at_home(&caller)?;
    hub.remove_kept(caller.actor()).await?;
    Ok(ok(hub.full_view()))
}

/// Where the hub went, for whoever comes looking for it here (a device's panel, an ear): from home only, no sign-in —
/// the new hub's name and its addresses in the home's networks.
async fn moved(Uses(hub): Uses<Arc<HubMove>>, caller: Caller) -> ApiResult<Value> {
    caller.zone_at_least(Zone::Home)?;
    let moved = hub.moved().map(|moved| {
        json!({ "to": moved.to, "name": moved.to_name, "urls": moved.urls, "epoch": moved.epoch, "at": moved.at })
    });
    Ok(ok(json!({ "moved": moved })))
}

/// While the home is paused for a move, the API takes no changes — the move's own routes, signing in, the link's and
/// the bridge's requests aside.
pub async fn pause_guard(
    axum::extract::State(hub): axum::extract::State<Arc<HubMove>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::Method;
    use axum::response::IntoResponse;
    let changing = !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if changing && hub.paused() {
        let path = request.uri().path();
        let passes =
            ["/api/v1/home/hub", "/api/v1/auth/", "/via/", "/home/v1/"].iter().any(|start| path.starts_with(start));
        if path.starts_with("/api/") && !passes {
            return ApiError::unavailable(crate::tr!("Хаб переезжает: изменения подождут, пока он не закончит."))
                .into_response();
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SettingsService {
        SettingsService::new(Arc::new(crate::storage::Db::memory()), crate::core::events::EventBus::new())
    }

    /// 2.4: the place is the setting, else .env's; a regulator that would keep the hub out of where it is now is
    /// refused with words that say what to do first.
    #[test]
    fn a_regulator_that_would_not_let_the_hub_stay_where_it_is_is_refused_with_words() {
        let settings = settings();
        let mut config = Config::for_tests(&crate::config::Env::default());
        assert_eq!(place(&settings, &config), HubPlace::Home);
        config.placement.hub_place = HubPlace::Own;
        assert_eq!(place(&settings, &config), HubPlace::Own, "the server recipes say own");
        settings.set(&HUB_PLACE, &HubPlace::Cloud, None).unwrap();
        assert_eq!(place(&settings, &config), HubPlace::Cloud, "the setting says it once set");

        assert!(regulator_fits(Away::Home, HubPlace::Home).is_ok());
        let words = |result: Result<(), ApiError>| result.unwrap_err().message;
        assert_eq!(
            words(regulator_fits(Away::Home, HubPlace::Own)),
            "Хаб сейчас на сервере: сначала верните его домой."
        );
        assert!(words(regulator_fits(Away::Home, HubPlace::Cloud)).contains("в облаке DuoWave"));
        assert!(words(regulator_fits(Away::Mine, HubPlace::Cloud)).contains("на свой сервер"));
        assert!(regulator_fits(Away::Mine, HubPlace::Own).is_ok());
        assert!(regulator_fits(Away::Any, HubPlace::Cloud).is_ok());

        assert!(words(place_allowed(Away::Home, HubPlace::Own)).contains("«Только дома»"));
        assert!(words(place_allowed(Away::Mine, HubPlace::Cloud)).contains("«Дом и моё облако»"));
        assert!(place_allowed(Away::Mine, HubPlace::Own).is_ok());
    }

    #[test]
    fn the_view_says_the_place_the_regulator_and_the_epoch() {
        let settings = settings();
        let config = Config::for_tests(&crate::config::Env::default());
        let view = view_of(&settings, &config);
        assert_eq!(
            (view["place"].as_str(), view["lets"].as_bool(), view["epoch"].as_u64()),
            (Some("home"), Some(true), Some(0))
        );
        assert_eq!(view["placeFromEnv"], json!(true));
        settings.set(&HUB_EPOCH, &3, None).unwrap();
        assert_eq!(view_of(&settings, &config)["epoch"], json!(3));
    }
}
