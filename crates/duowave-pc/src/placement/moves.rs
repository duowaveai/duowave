//! Moving the gateway between the computer and the station, from the computer's panel (docs/plans/station-placement.md,
//! section 4): a job of steps the panel follows, over the station's SSH as the connect wizard does it.
//!
//! - **To the station** (alone or with this computer as its home server): the station looked at (aarch64, 30 MB free
//!   in /data, memory), the way back kept (restore.sh, the station's link), this computer's station build put in
//!   place and its own `duowave station install` run, the settings sent, the service started, the voice pointed at
//!   the station's own gateway and the station rebooted, then waited for — its gateway answering with the station in.
//! - **To the computer**: the settings taken from the station when they lived there, the voice pointed back here, the
//!   station rebooted and waited for at /uni.ws, the station's gateway stopped. This gateway then starts again on the
//!   settings it took.
//! - **«Вернуть как было»**: the station back to Yandex, its gateway stopped; nothing of ours answers it.
//!
//! The station changes only at the household's press, every move is in «Кто что менял», and quasar.cfg is changed by
//! one at a time (the station's lock).
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;
use tokio::time::{timeout_at, Instant};

use super::payload;
use super::peer::PeerClient;
use super::service::Restarter;
use super::station_fs::{BIN, DATA, DIR, SERVICE, SERVICE_COMMAND};
use super::stopped::{Going, StoppedTiming};
use super::transfer;
use super::watch::{key_of, StationGateway, StationGateways};
use crate::access::AccessService;
use crate::config::{Config, TtsProvider};
use crate::core::availability::Placement;
use crate::core::events::{Actor, EventBus, GatewayEvent};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::settings::definitions::{
    SettingsHome, StationLink, StationPlacement, StationSelf, HOME_IDENTITY, STATION_LINKS, VOICE_PROVIDER,
};
use crate::settings::SettingsService;
use crate::stations::connect::quasar_config::{
    gateway_addresses, points_to, read_config, yandex, GatewayHost, PointsTo, VoiceAddresses,
};
use crate::stations::connect::station_connect::{problem_of, ShellConfig, Stations};
use crate::stations::connect::station_scripts::{deliveries, switch_to, uninstall_script, STEPS};
use crate::stations::connect::station_shell::{ShellOpener, ShellOptions, StationShell};
use crate::storage::Db;
use crate::utils::time::now_iso;

/// The room in /data the one-line setup asks for at its first look, before it takes the build (setup.rs): a move counts
/// it from the program itself (`needed_kb`).
pub const NEEDED_KB: u64 = 30 * 1024;

/// What a station needs in /data for its gateway besides the program itself: its database and journal.
pub const DATA_KB: u64 = 5 * 1024;

/// Free space a station needs in /data for a gateway whose program is `program_bytes`: the program, its database and
/// journal, and the floor no update takes (`updates::install::STATION_FLOOR_KB`). Its updates need no room for a
/// second program: they are tried from memory (docs/plans/station-update-space.md).
pub fn needed_kb(program_bytes: u64) -> u64 {
    program_bytes.div_ceil(1024) + DATA_KB + crate::updates::install::STATION_FLOOR_KB
}
/// Stops a gateway already running on the station, detached from the session (busybox keeps a restart's pipes open).
fn stop_running() -> String {
    format!("[ -f {SERVICE} ] && setsid sh {SERVICE} stop </dev/null >/dev/null 2>&1; true")
}

/// The size of the program already on the station (an earlier move's), in bytes; 0 without one.
fn replaced_size() -> String {
    format!("wc -c < {BIN} 2>/dev/null || echo 0")
}

/// What updates left beside the program (`updates::install::leftovers`, the same names): half of a new program, one the
/// safety net put aside, the packed copy of a move to the disk. And what an upload cut short left (`.incoming`, not
/// among the gateway's own: it would take away an upload that goes on). A program that goes there takes their room.
fn left_beside() -> String {
    format!("{BIN}.failed {BIN}.new {BIN}.incoming {BIN}.kept.gz {DIR}/bin/.duowave.new {DIR}/bin/.duowave.kept.new")
}

/// Their size together, in bytes; 0 without any.
fn left_size() -> String {
    format!("cat {} 2>/dev/null | wc -c", left_beside())
}

/// Whether the station keeps a home whose gateway's program is gone: the service and the database are there, the
/// program is not — an update was cut in the seconds it put the new one in the old one's place.
fn home_without_program() -> String {
    format!(
        "[ -f {SERVICE} ] && [ -s {DATA}/state/{db} ] && [ ! -x \"$(cat {DIR}/gateway-bin 2>/dev/null)\" ] && \
         echo home-without-program; true",
        db = crate::storage::db::DB_FILE,
    )
}

/// Memory the station should have free for a gateway that holds ~10 MB.
pub const NEEDED_MEMORY_KB: u64 = 20 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveTo {
    Station,
    StationServer,
    Pc,
    /// «Вернуть как было»: the station as before any gateway.
    Yandex,
    /// «Ещё колонка» (stage 5 of docs/plans/home-setup-flow.md): DuoWave onto a second station straight as the
    /// centre's ear — no settings of this computer go there; it takes the home's copy from the centre.
    Ear,
    /// «Убрать из дома»: the station as if DuoWave had never been on it — an ear whose voice comes here (the connect
    /// wizard's) or a station with a gateway of its own — then out of this home: its record, its key, its link here.
    Away,
    /// «Забыть без подключения»: only the home forgets the station — nothing on it changes, no SSH. For a station given
    /// back already (the emergency words, a reset) or out of reach for good.
    Forget,
}

impl MoveTo {
    pub fn as_str(self) -> &'static str {
        match self {
            MoveTo::Station => "station",
            MoveTo::StationServer => "stationServer",
            MoveTo::Pc => "pc",
            MoveTo::Yandex => "yandex",
            MoveTo::Ear => "ear",
            MoveTo::Away => "away",
            MoveTo::Forget => "forget",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveStep {
    /// The station looked at: SSH, its machine, space, memory, where its voice goes.
    Check,
    /// The way back kept: the station's link and restore.sh.
    Copy,
    /// This computer's station build put in place and installed.
    Install,
    /// The settings sent (or taken back).
    Settings,
    /// The voice pointed, the station rebooted.
    Point,
    /// The station back and talking to its gateway.
    Arrive,
    /// The station's gateway stopped.
    Stop,
    /// DuoWave off the station (uninstall.sh): the voice back to Yandex first, then whatever of ours runs or lies
    /// there, then a reboot.
    Remove,
    /// The station out of this home: its record, its placement and key, its link's gateway.
    Forget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub id: MoveStep,
    pub state: StepState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveJob {
    pub id: String,
    pub to: MoveTo,
    pub address: String,
    pub status: MoveStatus,
    pub steps: Vec<Step>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What the household should know as it goes: the port taken, the restart to come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Why it stopped, for the panel to offer the way on: `homeOnStation` — the station keeps a home of its own, and
    /// «Заменить дом на колонке» moves anyway (`MoveRequest::replace_home`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub started_at: String,
}

/// What a move asks.
#[derive(Debug, Clone)]
pub struct MoveRequest {
    pub to: MoveTo,
    pub address: String,
    /// This computer as the station dials it: for «на компьютере» and as the home server.
    pub gateway: Option<GatewayHost>,
    pub settings_home: SettingsHome,
    /// To the computer: take the station's gateway off it (its data kept), not only stop it.
    pub remove: bool,
    /// The centre an ear move joins the station to: its address, port, pair key and name (MoveTo::Ear).
    pub ear_of: Option<EarTarget>,
    /// «Заменить дом на колонке»: the station's own home — its people, characters and settings — gives way to this
    /// computer's. Without it a move onto a station with another home stops at the check, nothing changed (stage 0 of
    /// docs/plans/home-setup-flow.md: «Это новый дом» had covered a station's home with this computer's settings).
    pub replace_home: bool,
    /// The station's device as the list of stations has it (MoveTo::Away forgets that record); else the one last seen
    /// at the address.
    pub station: Option<String>,
}

/// The home's centre, as a new ear dials it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarTarget {
    pub address: String,
    pub port: u16,
    pub key: String,
    pub name: Option<String>,
}

/// How long things may take.
#[derive(Debug, Clone, Copy)]
pub struct MoveTiming {
    /// The station's gateway answering after its start.
    pub start_ms: u64,
    /// The station back after its reboot, its voice at the gateway.
    pub arrival_ms: u64,
    pub poll_ms: u64,
    /// An update with the station's gateway stopped (stopped.rs).
    pub stopped: StoppedTiming,
}

impl Default for MoveTiming {
    fn default() -> MoveTiming {
        MoveTiming { start_ms: 60_000, arrival_ms: 3 * 60_000, poll_ms: 3000, stopped: StoppedTiming::default() }
    }
}

/// Where the station's build comes from: this computer's (payload::load); a pretend one in the tests.
pub type PayloadLoader =
    Arc<dyn Fn(Arc<Config>) -> futures::future::BoxFuture<'static, Result<payload::Payload, String>> + Send + Sync>;

pub fn this_computers_build() -> PayloadLoader {
    Arc::new(|config: Arc<Config>| Box::pin(async move { payload::load(&config).await }))
}

pub struct MovesDeps {
    pub config: Arc<Config>,
    pub db: Arc<Db>,
    pub settings: Arc<SettingsService>,
    pub secrets: Arc<SecretsService>,
    pub events: EventBus,
    pub access: Arc<AccessService>,
    pub opener: Arc<dyn ShellOpener>,
    pub ssh: ShellConfig,
    /// The computer's watches over the stations' gateways, one per station.
    pub station: Arc<StationGateways>,
    pub stations: Arc<dyn Stations>,
    pub restarter: Restarter,
    pub timing: MoveTiming,
    pub payload: PayloadLoader,
}

pub struct MovesService {
    deps: MovesDeps,
    jobs: Mutex<HashMap<String, MoveJob>>,
    /// A station is updated with its gateway stopped now (stopped.rs): no move meanwhile.
    stopped: AtomicBool,
}

impl MovesService {
    pub fn new(deps: MovesDeps) -> Arc<MovesService> {
        Arc::new(MovesService { deps, jobs: Mutex::new(HashMap::new()), stopped: AtomicBool::new(false) })
    }

    fn jobs(&self) -> std::sync::MutexGuard<'_, HashMap<String, MoveJob>> {
        self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The one place for a change of a station over SSH, taken for an update with its gateway stopped; None while a
    /// move or another such update goes.
    pub(super) fn begin_stopped(&self) -> Option<Going<'_>> {
        let jobs = self.jobs();
        if jobs.values().any(|job| job.status == MoveStatus::Running) {
            return None;
        }
        Going::begin(&self.stopped)
    }

    pub(super) fn stopped_timing(&self) -> StoppedTiming {
        self.deps.timing.stopped
    }

    pub fn job(&self, id: &str) -> Result<MoveJob, ApiError> {
        self.jobs().get(id).cloned().ok_or_else(|| ApiError::not_found(crate::tr!(placement::no_such_move)))
    }

    /// The move going now, if any: the panel shows it after a reload.
    pub fn running(&self) -> Option<MoveJob> {
        self.jobs().values().find(|job| job.status == MoveStatus::Running).cloned()
    }

    /// Starts a move; the panel follows it by its id.
    pub fn start(self: &Arc<Self>, request: MoveRequest, actor: Option<Actor>) -> Result<MoveJob, ApiError> {
        if matches!(request.to, MoveTo::Pc | MoveTo::StationServer) && request.gateway.is_none() {
            return Err(ApiError::bad_request(crate::tr!(placement::this_computer_s_address)));
        }
        if request.to == MoveTo::Ear && request.ear_of.is_none() {
            return Err(ApiError::conflict(crate::tr!(placement::home_s_hub_is)));
        }
        if matches!(request.to, MoveTo::Station | MoveTo::StationServer | MoveTo::Ear)
            && payload::info(&self.deps.config).source == payload::PayloadSource::None
        {
            return Err(ApiError::conflict(payload::info(&self.deps.config).note));
        }
        let steps: &[MoveStep] = match request.to {
            MoveTo::Station | MoveTo::StationServer | MoveTo::Ear => &[
                MoveStep::Check,
                MoveStep::Copy,
                MoveStep::Install,
                MoveStep::Settings,
                MoveStep::Point,
                MoveStep::Arrive,
            ],
            MoveTo::Pc => &[MoveStep::Check, MoveStep::Settings, MoveStep::Point, MoveStep::Arrive, MoveStep::Stop],
            MoveTo::Yandex => &[MoveStep::Check, MoveStep::Point, MoveStep::Stop],
            MoveTo::Away => &[MoveStep::Check, MoveStep::Remove, MoveStep::Forget],
            MoveTo::Forget => &[MoveStep::Forget],
        };
        let job = {
            let mut jobs = self.jobs();
            if jobs.values().any(|job| job.status == MoveStatus::Running) {
                return Err(ApiError::conflict(crate::tr!(placement::move_is_already)));
            }
            if self.stopped.load(Ordering::SeqCst) {
                return Err(ApiError::conflict(crate::tr!(placement::speaker_is_already)));
            }
            let job = MoveJob {
                id: crate::utils::ids::uuid(),
                to: request.to,
                address: request.address.clone(),
                status: MoveStatus::Running,
                steps: steps.iter().map(|id| Step { id: *id, state: StepState::Pending }).collect(),
                error: None,
                note: None,
                code: None,
                started_at: now_iso(),
            };
            let now = crate::utils::time::now_ms();
            jobs.retain(|_, old| {
                now.saturating_sub(parse_ms(&old.started_at)) <= 3_600_000 || old.status == MoveStatus::Running
            });
            jobs.insert(job.id.clone(), job.clone());
            job
        };
        self.audit(&job.id, "started", actor.clone());
        let me = self.clone();
        let id = job.id.clone();
        // The language of whoever started it goes with the move: its notes in it, and a station without a household
        // language gets it (`to_station`).
        let language = crate::locale::of_request();
        tokio::spawn(crate::locale::with_language(language, async move { me.run(id, request, actor).await }));
        Ok(job)
    }

    fn step(&self, id: &str, step: MoveStep, state: StepState) {
        if let Some(job) = self.jobs().get_mut(id) {
            if let Some(entry) = job.steps.iter_mut().find(|entry| entry.id == step) {
                entry.state = state;
            }
        }
    }

    /// One more thing the household should know: added to what the move said already, not over it (a port taken and
    /// a character left behind are both said).
    fn note(&self, id: &str, note: &str) {
        if let Some(job) = self.jobs().get_mut(id) {
            job.note = Some(match job.note.take() {
                Some(said) if !said.is_empty() && said != note => format!("{said} {note}"),
                _ => note.to_string(),
            });
        }
    }

    fn audit(&self, id: &str, result: &str, actor: Option<Actor>) {
        let job = self.jobs().get(id).cloned();
        self.deps.events.emit(GatewayEvent::PlacementMoved {
            to: job.as_ref().map(|job| job.to.as_str().to_string()).unwrap_or_default(),
            result: result.into(),
            address: job.as_ref().map(|job| job.address.clone()),
            error: job.and_then(|job| job.error),
            actor,
        });
    }

    async fn run(self: Arc<Self>, id: String, request: MoveRequest, actor: Option<Actor>) {
        let mut shell: Option<Box<dyn StationShell>> = None;
        let outcome = match request.to {
            MoveTo::Station | MoveTo::StationServer | MoveTo::Ear => {
                self.to_station(&id, &request, actor.clone(), &mut shell).await
            }
            MoveTo::Pc => self.to_pc(&id, &request, actor.clone(), &mut shell).await,
            MoveTo::Yandex => self.to_yandex(&id, &request, actor.clone(), &mut shell).await,
            MoveTo::Away => self.away(&id, &request, actor.clone(), &mut shell).await,
            MoveTo::Forget => self.forget(&id, &request, actor.clone()).map(|_| false),
        };
        if let Some(shell) = shell.take() {
            shell.close().await;
        }
        let restart = match outcome {
            Ok(restart) => {
                if let Some(job) = self.jobs().get_mut(&id) {
                    job.status = MoveStatus::Done;
                }
                self.audit(&id, "done", actor);
                restart
            }
            Err(error) => {
                let problem = problem_of(&error);
                let code = error.downcast_ref::<HomeOnStation>().map(|_| "homeOnStation".to_string());
                if let Some(job) = self.jobs().get_mut(&id) {
                    if let Some(running) = job.steps.iter_mut().find(|step| step.state == StepState::Running) {
                        running.state = StepState::Failed;
                    }
                    job.status = MoveStatus::Failed;
                    job.error = Some(problem.clone());
                    job.code = code;
                }
                tracing::warn!("placement: the move to {} failed: {problem}", request.to.as_str());
                // The hub is still at the station: nothing of its settings is for this computer.
                if let Some(dir) = self.deps.config.skills.state_dir.as_ref().filter(|_| request.to == MoveTo::Pc) {
                    transfer::drop_aside(dir);
                }
                self.audit(&id, "failed", actor);
                false
            }
        };
        self.deps.events.emit(GatewayEvent::PlacementChanged { what: "move".into() });
        if restart {
            (self.deps.restarter)();
        }
    }

    fn links(&self) -> anyhow::Result<BTreeMap<String, StationLink>> {
        let mut links = self.deps.settings.try_entry(&STATION_LINKS)?.map(|entry| entry.value).unwrap_or_default();
        links.retain(|_, link| !link.fingerprint.is_empty());
        Ok(links)
    }

    fn keep_link(&self, address: &str, edit: impl FnOnce(&mut StationLink)) -> anyhow::Result<()> {
        let mut links = self.links()?;
        let Some(link) = links.get_mut(address) else { return Ok(()) };
        edit(link);
        self.deps
            .settings
            .set(&STATION_LINKS, &links, None)
            .map_err(|_| anyhow::anyhow!("the station link is not saved: the gateway's database failed"))
    }

    /// The station's shell, held to the key learned before; a first look learns it, as the connect wizard does.
    pub(super) async fn open(&self, address: &str) -> anyhow::Result<Box<dyn StationShell>> {
        let trust = self.links()?.get(address).map(|link| link.fingerprint.clone());
        let options = ShellOptions {
            port: self.deps.ssh.port,
            user: self.deps.ssh.user.clone(),
            password: self.deps.ssh.password_for(address),
            trust: trust.clone(),
            timeout_ms: None,
        };
        let shell = self.deps.opener.open(address, options).await?;
        if trust.is_none() {
            let mut links = self.links()?;
            links.insert(
                address.to_string(),
                StationLink {
                    fingerprint: shell.fingerprint().to_string(),
                    original: None,
                    previous: None,
                    gateway: None,
                    device: None,
                    connected_at: None,
                },
            );
            self.deps.settings.set(&STATION_LINKS, &links, None).map_err(|error| anyhow::anyhow!(error.message))?;
        }
        Ok(shell)
    }

    /// voice.sh, the boot script's source and restore.sh onto the station.
    async fn deliver(&self, shell: &dyn StationShell) -> anyhow::Result<()> {
        for (command, input) in deliveries() {
            self.run_ok(shell, &command, Some(&input)).await?;
        }
        Ok(())
    }

    pub(super) async fn run_ok(
        &self,
        shell: &dyn StationShell,
        command: &str,
        input: Option<&str>,
    ) -> anyhow::Result<String> {
        let result = shell.run(command, input).await?;
        if result.code != 0 {
            let said = if result.stderr.trim().is_empty() { result.stdout.trim() } else { result.stderr.trim() };
            anyhow::bail!("{}", if said.is_empty() { format!("ended with {}", result.code) } else { said.to_string() });
        }
        Ok(result.stdout)
    }

    /// The station looked at: what it is, how much room, where its voice goes. Changes nothing.
    /// `program_bytes`: the program moving onto the station, when `to_station` — the room it needs is `needed_kb`.
    async fn check(
        &self,
        shell: &dyn StationShell,
        to_station: bool,
        program_bytes: u64,
    ) -> anyhow::Result<VoiceAddresses> {
        let config = self.run_ok(shell, &STEPS.read, None).await?;
        let facts = read_config(&config)?;
        if to_station {
            let machine = self.run_ok(shell, "uname -m", None).await?;
            if machine.trim() != "aarch64" {
                anyhow::bail!(crate::tr!(placement::speaker_is_machine, machine = machine.trim()));
            }
            let space = self.run_ok(shell, "df -k /data | tail -n 1", None).await?;
            let bytes = |size: anyhow::Result<String>| {
                size.ok().and_then(|size| size.trim().parse::<u64>().ok()).unwrap_or(0) / 1024
            };
            // What updates left there goes before the program comes: its room is free already.
            let left = bytes(self.run_ok(shell, &left_size(), None).await);
            let free = space.split_whitespace().nth(3).and_then(|kb| kb.parse::<u64>().ok()).unwrap_or(0) + left;
            let need_kb = needed_kb(program_bytes);
            // A gateway already there (an earlier move): its program is replaced, so its room comes back — counted as
            // free. While the new one is written beside it both stand, so the new one alone must fit in what is free
            // now (live 16.11: 26 MB free and an old 23 MB program in place — refused as «33 МБ нужно»).
            let replaced = bytes(self.run_ok(shell, &replaced_size(), None).await);
            let program_kb = program_bytes.div_ceil(1024);
            if free + replaced < need_kb || free < program_kb {
                anyhow::bail!(crate::tr!(
                    placement::data_has_free,
                    free = free / 1024,
                    needed = need_kb.div_ceil(1024)
                ));
            }
            let memory = self.run_ok(shell, "grep MemAvailable /proc/meminfo", None).await?;
            let available = memory.split_whitespace().nth(1).and_then(|kb| kb.parse::<u64>().ok()).unwrap_or(u64::MAX);
            if available < NEEDED_MEMORY_KB {
                anyhow::bail!(crate::tr!(
                    placement::speaker_has_free,
                    free = available / 1024,
                    needed = NEEDED_MEMORY_KB / 1024
                ));
            }
        }
        Ok(facts.addresses)
    }

    async fn to_station(
        &self,
        id: &str,
        request: &MoveRequest,
        actor: Option<Actor>,
        shell: &mut Option<Box<dyn StationShell>>,
    ) -> anyhow::Result<bool> {
        let address = request.address.as_str();
        let watch = self.watch_for(address);
        self.step(id, MoveStep::Check, StepState::Running);
        *shell = Some(self.open(address).await?);
        // The program first: the room the station needs is counted from it.
        let payload = (self.deps.payload)(self.deps.config.clone()).await.map_err(|error| anyhow::anyhow!(error))?;
        let program = payload.program().map_err(|error| anyhow::anyhow!(error))?;
        let now = self.check(shell.as_deref().unwrap(), true, program.len() as u64).await?;
        if !request.replace_home {
            self.no_other_home(address, shell.as_deref().unwrap()).await?;
        }
        self.step(id, MoveStep::Check, StepState::Done);

        // The way back, before anything changes: what the firmware's own file says (under our copy, when one is
        // mounted), and voice.sh with restore.sh on the station.
        self.step(id, MoveStep::Copy, StepState::Running);
        let firmware = self.run_ok(shell.as_deref().unwrap(), &STEPS.firmware, None).await?;
        let original = read_config(&firmware)?.addresses;
        self.keep_link(address, |link| {
            link.original = Some(original.clone());
            link.previous = Some(now.clone());
        })?;
        self.deliver(shell.as_deref().unwrap()).await?;
        self.step(id, MoveStep::Copy, StepState::Done);

        self.step(id, MoveStep::Install, StepState::Running);
        // The station's own key: the one it was linked or moved with, else a new one, kept once the station has it —
        // never the computer's one key, which every station moved before opens with (review S2). Its watch opens it
        // with the same.
        let own = watch.own_key();
        let key = own.clone().unwrap_or_else(super::peer::new_key);
        let mut home = None;
        // The computer's address and its key travel on every move to the station: alone, the station keeps them
        // off, and «ПК помогает колонке» is a switch later — no addresses, no keys (decision 7 of
        // docs/plans/duowave-placement-ui.md).
        if let Some(gateway) = request.gateway.as_ref() {
            let created = self
                .deps
                .access
                .keys
                .create(
                    &Map::from_iter([
                        ("name".into(), json!("Колонка: домашний сервер")),
                        ("grants".into(), json!(["home.models"])),
                    ]),
                    actor.clone(),
                )
                .map_err(|error| anyhow::anyhow!(error.message))?;
            home = Some((format!("http://{}:{}", gateway.host, gateway.port), created.secret, created.key.id));
        }
        let shell_ref = shell.as_deref().unwrap();
        self.run_ok(shell_ref, &format!("mkdir -p {DIR}/bin"), None).await?;
        // A gateway already running there (an earlier move) stops first: it holds its program's room and the
        // station's memory while the new one is written and installed (live 16.11: «no answer in 20 s», then «No
        // space left»). Its voice is not switched yet; the move starts the new one.
        let _ = shell_ref.run(&stop_running(), None).await;
        self.run_ok(shell_ref, &format!("rm -f {}", left_beside()), None).await?;
        shell_ref.upload(BIN, &program).await?;
        self.run_ok(shell_ref, &format!("chmod 755 {BIN}"), None).await?;
        let mut install = format!("{BIN} station install --managed pc --no-start --peer-key {key}");
        if let Some((url, secret, _)) = &home {
            install.push_str(&format!(" --home-server {url} --key {secret}"));
        }
        self.run_ok(shell_ref, &install, None).await?;
        if own.is_none() {
            watch.keep_key(&key).map_err(|error| anyhow::anyhow!(error.message))?;
        }
        let status: Value =
            serde_json::from_str(&self.run_ok(shell_ref, &format!("{BIN} station status --json"), None).await?)
                .unwrap_or(Value::Null);
        let port = status.get("port").and_then(Value::as_u64).unwrap_or(super::station_fs::DEFAULT_PORT as u64) as u16;
        if port != super::station_fs::DEFAULT_PORT {
            self.note(id, &crate::tr!(placement::port_busy_on, busy = super::station_fs::DEFAULT_PORT, port = port));
        }
        self.step(id, MoveStep::Install, StepState::Done);

        // An ear: no settings of this computer go there — it starts as it is and takes the home's copy from the centre.
        if let Some(centre) = request.ear_of.as_ref().filter(|_| request.to == MoveTo::Ear) {
            self.step(id, MoveStep::Settings, StepState::Running);
            self.run_ok(shell_ref, &format!("{SERVICE_COMMAND} start"), None).await?;
            let client = PeerClient::new(address, port, &key);
            self.wait(self.deps.timing.start_ms, || async { client.health().await.is_ok() })
                .await
                .ok_or_else(|| anyhow::anyhow!(crate::tr!(placement::duowave_on_speaker_did)))?;
            let body =
                json!({ "address": centre.address, "port": centre.port, "key": centre.key, "name": centre.name });
            client
                .put("/api/v1/home/ear", body)
                .await
                .map_err(|error| anyhow::anyhow!(crate::tr!(placement::speaker_did_not_become, error = error)))?;
            self.step(id, MoveStep::Settings, StepState::Done);
            return self.point_and_arrive(id, request, actor, shell, address, port, &key, &watch, None).await;
        }

        // The settings go before its first start: it starts on them.
        self.step(id, MoveStep::Settings, StepState::Running);
        // The plugins' keys among their settings too: a build from before the safe kept them (0.5.x) reads them there,
        // and this one's start moves them into its safe (`transfer::keys_in_settings`).
        let mut bundle = transfer::keys_in_settings(transfer::export(&self.deps.db, &self.deps.secrets, "pc")?);
        bundle.revision = transfer::revision(&self.deps.db, &self.deps.secrets)?;
        // The mode in force goes too, the one .env set included: the station starts in it (live, 07.11 — a mode only
        // in .env did not travel, the station started in «Яндекс»). Only a move carries it (`transfer::MOVE_ONLY`):
        // from then on the station switches its own. A whole package (`transfer::WHOLE`): the program just put there
        // imports it at its first start, and a build older than this computer's (a file, the release of this version
        // number) takes it too.
        let mode =
            self.deps.settings.get(&crate::settings::definitions::MODE, None).map(|setting| setting.mode).unwrap_or(
                match self.deps.config.gateway.mode {
                    crate::config::UniproxyMode::Gateway => crate::settings::definitions::PanelMode::Gateway,
                    crate::config::UniproxyMode::Relay => crate::settings::definitions::PanelMode::Relay,
                },
            );
        bundle.settings.insert("gateway_mode".into(), json!({ "mode": mode.as_str() }));
        // The household's language: this computer's when set (it travels with the settings), else the language of whoever
        // moves it — a station without one speaks English (clean-path check 18.11, items 48 and 50: «Home computer» in a
        // Russian panel, a widget made by voice in Russian answering in English with an American date).
        if !bundle.settings.contains_key("language") {
            if let Some(language) = crate::locale::of_request().or_else(crate::locale::text::household_now) {
                bundle.settings.insert("language".into(), json!(language));
            }
        }
        // The plugins' switches and their data go with the gateway: they live where it runs (transfer.rs), and the
        // station takes them for the packages it has too (live, 10.11: «Список покупок» was off there, its list here).
        bundle.plugins = Some(transfer::plugins(&self.deps.db)?);
        // The clock's timers too: the regular tasks, the watches, the delayed commands run where the gateway is.
        bundle.timers = Some(transfer::timers(&self.deps.db)?);
        // Their pictures too, as many as the station has room for (5 MB, the newest first, the owner's decision 11);
        // the rest stay here, and the plugins download again what they miss.
        let root = crate::plugins::files::root_of(&self.deps.config.data_dir);
        let (all, fit) =
            (transfer::pictures(&root, None), transfer::pictures(&root, Some(crate::plugins::files::STATION_ALL_MAX)));
        if all.len() > fit.len() {
            let left: usize =
                all.iter().filter(|picture| !fit.contains(picture)).map(|picture| picture.data.len() * 3 / 4).sum();
            self.note(
                id,
                &crate::tr!(placement::app_pictures_size, size = format!("{:.1}", left as f64 / (1024.0 * 1024.0))),
            );
        }
        bundle.pictures = Some(fit);
        // The computer's own sources and its characters (carry.rs, item 43): a character chosen before the station was
        // set up stands at the centre too — as many as fit what the program left in /data, the chosen one first. What
        // does not fit stays here, and the move says so.
        let free = self
            .run_ok(shell_ref, "df -k /data | tail -n 1", None)
            .await
            .ok()
            .and_then(|line| line.split_whitespace().nth(3)?.parse::<u64>().ok());
        let room = free.map(|free| free.saturating_sub(DATA_KB + crate::updates::install::STATION_FLOOR_KB));
        let chosen = self
            .deps
            .settings
            .get(&crate::settings::definitions::PERSONA, None)
            .and_then(|persona| persona.preset_id)
            .and_then(|preset| preset.split(':').next().map(str::to_string));
        let gathered = super::carry::gather(
            &self.deps.config.plugins.packages_dir,
            &self.deps.config.plugins.catalog_dir,
            &self.deps.db,
            chosen.as_deref(),
            room,
        );
        for (title, kb) in &gathered.left {
            self.note(
                id,
                &crate::tr!(
                    placement::character_title_did,
                    title = title,
                    need = format!("{:.1}", *kb as f64 / 1024.0),
                    room = format!("{:.1}", room.unwrap_or(0) as f64 / 1024.0)
                ),
            );
        }
        if !gathered.carried.sources.is_empty() || !gathered.carried.packages.is_empty() {
            bundle.carried = Some(gathered.carried);
        }
        // With this computer as its server the station speaks this computer's voice as this computer does — in
        // «Шлюз» too (live, 10.11: Alice's voice there, the station's own choice was «yandex»).
        if request.to == MoveTo::StationServer {
            if let Some(provider) = self.voice_given() {
                bundle.settings.insert("tts_provider".into(), json!(provider.as_str()));
            }
        }
        // The station's name as this computer knows it: its own windows say it, not «Колонка».
        let device = self.deps.stations.device_for_address(address);
        let name = device.as_deref().and_then(|device| self.deps.stations.find(device)).map(|station| station.name);
        if device.is_some() || name.is_some() {
            bundle.settings.insert("station_self".into(), serde_json::to_value(StationSelf { device, name })?);
        }
        let text = serde_json::to_string(&bundle)?;
        self.run_ok(shell_ref, &format!("{BIN} station receive-settings"), Some(&text)).await?;
        self.run_ok(shell_ref, &format!("{SERVICE_COMMAND} start"), None).await?;
        let client = PeerClient::new(address, port, &key);
        self.wait(self.deps.timing.start_ms, || async { client.health().await.is_ok() })
            .await
            .ok_or_else(|| anyhow::anyhow!(crate::tr!(placement::duowave_on_speaker_did)))?;
        if request.to == MoveTo::Station && home.is_some() {
            // Alone: the computer stays known, the station does not lean on it.
            client
                .post("/api/v1/home-server/link", json!({ "enabled": false }))
                .await
                .map_err(|error| anyhow::anyhow!(crate::tr!(placement::computer_s_help, error = error)))?;
        }
        self.step(id, MoveStep::Settings, StepState::Done);

        self.point_and_arrive(id, request, actor, shell, address, port, &key, &watch, home.map(|(_, _, id)| id)).await
    }

    /// The station's voice to its new gateway, the reboot, and the wait for it to come back talking to it — the end
    /// of every move onto a station, an ear's too.
    #[allow(clippy::too_many_arguments)]
    async fn point_and_arrive(
        &self,
        id: &str,
        request: &MoveRequest,
        actor: Option<Actor>,
        shell: &mut Option<Box<dyn StationShell>>,
        address: &str,
        port: u16,
        key: &str,
        watch: &StationGateway,
        home_key_id: Option<String>,
    ) -> anyhow::Result<bool> {
        let shell_ref = shell.as_deref().ok_or_else(|| anyhow::anyhow!("the station's shell is closed"))?;
        self.step(id, MoveStep::Point, StepState::Running);
        self.run_ok(shell_ref, &format!("{BIN} station point local --reboot"), None).await?;
        if let Some(shell) = shell.take() {
            shell.close().await;
        }
        self.step(id, MoveStep::Point, StepState::Done);

        self.step(id, MoveStep::Arrive, StepState::Running);
        let client = PeerClient::new(address, port, key);
        let record = StationPlacement {
            placement: if request.to == MoveTo::StationServer { Placement::StationServer } else { Placement::Station },
            address: address.to_string(),
            port,
            device: self.deps.stations.device_for_address(address),
            settings_home: request.settings_home,
            auto_update: false,
            managed: true,
            home_key_id,
            moved_at: Some(now_iso()),
        };
        watch.set_record(Some(&record), actor).map_err(|error| anyhow::anyhow!(error.message))?;
        let arrived = self
            .wait(self.deps.timing.arrival_ms, || async {
                client.health().await.ok().and_then(|health| health.pointer("/station/connected")?.as_bool())
                    == Some(true)
            })
            .await;
        if arrived.is_none() {
            anyhow::bail!(crate::tr!(placement::speaker_did_not_return));
        }
        // Where the main settings live from now: the station's gateway is told (it keeps them, or takes them).
        let home = if request.settings_home == SettingsHome::Pc { "pc" } else { "station" };
        let _ = client.post("/api/v1/placement/settings-home", json!({ "home": home })).await;
        self.step(id, MoveStep::Arrive, StepState::Done);
        watch.poll().await;
        Ok(false)
    }

    async fn to_pc(
        &self,
        id: &str,
        request: &MoveRequest,
        actor: Option<Actor>,
        shell: &mut Option<Box<dyn StationShell>>,
    ) -> anyhow::Result<bool> {
        let address = request.address.as_str();
        let watch = self.watch_for(address);
        let gateway = request.gateway.clone().expect("checked at the start");
        self.step(id, MoveStep::Check, StepState::Running);
        *shell = Some(self.open(address).await?);
        self.check(shell.as_deref().unwrap(), false, 0).await?;
        let ours =
            self.run_ok(shell.as_deref().unwrap(), &format!("[ -x {BIN} ] && echo ours || echo none"), None).await?;
        self.step(id, MoveStep::Check, StepState::Done);

        // The settings come back when they lived on the station, the plugins' switches and data always — they live
        // where the gateway runs: applied at this gateway's restart.
        self.step(id, MoveStep::Settings, StepState::Running);
        let state = self.deps.config.skills.state_dir.clone();
        if let Some(dir) = &state {
            transfer::drop_aside(dir);
        }
        let record = watch.record();
        let mut restart = false;
        match (record.as_ref().map(|record| record.settings_home), watch.client()) {
            (Some(SettingsHome::Station), Some(client)) => {
                let bundle = client.settings_and_plugins().await.map_err(|error| anyhow::anyhow!(error))?;
                // Sealed with the key the station opens with now, as its other copies are. A copy is the settings':
                // its restore leaves the plugins' data as it is then.
                let key = watch.pair_key().ok_or_else(|| anyhow::anyhow!(crate::tr!(placement::no_pair_key_2)))?;
                let copy = transfer::Bundle { plugins: None, timers: None, ..bundle.clone() };
                let _ = watch.backups.save(&transfer::seal(&copy, &key), bundle.revision);
                let dir = state.as_ref().ok_or_else(|| anyhow::anyhow!("no state folder"))?;
                transfer::put_aside(&transfer::incoming_file(dir), &serde_json::to_vec(&bundle)?)
                    .map_err(|error| anyhow::anyhow!(error))?;
                restart = true;
                self.note(id, &crate::tr!(placement::settings_were_taken));
                self.step(id, MoveStep::Settings, StepState::Done);
            }
            (Some(SettingsHome::Pc), Some(client)) => {
                // The settings live here already; the plugins' state comes back alone. Not taken (the station silent,
                // a build before it): the move goes on, the plugins' data stays on the station.
                let taken = match client.settings_and_plugins().await {
                    Ok(bundle) => self.take_plugins(bundle).map_err(|error| error.to_string()),
                    Err(error) => Err(error),
                };
                match taken {
                    Ok(true) => {
                        restart = true;
                        self.note(id, &crate::tr!(placement::apps_and_their));
                        self.step(id, MoveStep::Settings, StepState::Done);
                    }
                    Ok(false) => self.step(id, MoveStep::Settings, StepState::Skipped),
                    Err(error) => {
                        tracing::warn!("placement: the plugins' state stays on the station: {error}");
                        self.note(id, &crate::tr!(placement::app_data_stayed, error = error));
                        self.step(id, MoveStep::Settings, StepState::Skipped);
                    }
                }
            }
            _ => self.step(id, MoveStep::Settings, StepState::Skipped),
        }

        self.step(id, MoveStep::Point, StepState::Running);
        let target = gateway_addresses(&gateway, &self.deps.config.gateway.uniproxy_path);
        self.deps.stations.expect(address, 5 * 60_000);
        let receiver = self.deps.events.subscribe();
        if ours.trim() == "ours" {
            let host =
                if gateway.port == 80 { gateway.host.clone() } else { format!("{}:{}", gateway.host, gateway.port) };
            self.run_ok(shell.as_deref().unwrap(), &format!("{BIN} station point {host} --reboot"), None).await?;
        } else {
            self.deliver(shell.as_deref().unwrap()).await?;
            self.run_ok(shell.as_deref().unwrap(), &switch_to(&target, false)?, None).await?;
            let _ = shell.as_deref().unwrap().run(STEPS.reboot, None).await;
        }
        if let Some(shell) = shell.take() {
            shell.close().await;
        }
        self.keep_link(address, |link| {
            link.gateway = Some(target.url.clone());
            link.connected_at = None;
        })?;
        self.step(id, MoveStep::Point, StepState::Done);

        self.step(id, MoveStep::Arrive, StepState::Running);
        let device = self.await_arrival(receiver, address).await;
        if device.is_none() {
            anyhow::bail!(crate::tr!(placement::speaker_did_not_come));
        }
        self.step(id, MoveStep::Arrive, StepState::Done);

        self.step(id, MoveStep::Stop, StepState::Running);
        if ours.trim() == "ours" {
            *shell = Some(self.open(address).await?);
            // Left there, it is off for the station's next boots too: started by one, it would be this home's hub once
            // more beside this computer's, with the timers, the schedules and the bot it had. A move back onto the
            // station, or «Попробовать снова», turns it on.
            let command = if request.remove {
                format!("{BIN} station remove --keep-data")
            } else {
                format!(": > {DIR}/disabled && {SERVICE_COMMAND} stop")
            };
            self.run_ok(shell.as_deref().unwrap(), &command, None).await?;
            self.step(id, MoveStep::Stop, StepState::Done);
        } else {
            self.step(id, MoveStep::Stop, StepState::Skipped);
        }
        // The hub is here from now on: what came of it is for the start that follows.
        if let Some(dir) = &state {
            transfer::hand_over(dir)?;
        }
        let record = StationPlacement {
            placement: Placement::Pc,
            address: address.to_string(),
            port: record.as_ref().map(|record| record.port).unwrap_or(super::station_fs::DEFAULT_PORT),
            device,
            settings_home: SettingsHome::Station,
            auto_update: false,
            managed: false,
            home_key_id: None,
            moved_at: Some(now_iso()),
        };
        if let Some(key) = watch.record().and_then(|record| record.home_key_id) {
            let _ = self.deps.access.keys.revoke(&key, actor.clone());
        }
        watch.set_record(Some(&record), actor).map_err(|error| anyhow::anyhow!(error.message))?;
        Ok(restart)
    }

    async fn to_yandex(
        &self,
        id: &str,
        request: &MoveRequest,
        actor: Option<Actor>,
        shell: &mut Option<Box<dyn StationShell>>,
    ) -> anyhow::Result<bool> {
        let address = request.address.as_str();
        let watch = self.watch_for(address);
        self.step(id, MoveStep::Check, StepState::Running);
        *shell = Some(self.open(address).await?);
        let now = self.check(shell.as_deref().unwrap(), false, 0).await?;
        let ours =
            self.run_ok(shell.as_deref().unwrap(), &format!("[ -x {BIN} ] && echo ours || echo none"), None).await?;
        self.step(id, MoveStep::Check, StepState::Done);

        self.step(id, MoveStep::Point, StepState::Running);
        // As «Вернуть к Яндексу» does: the station's own addresses when they are Yandex's, else Yandex's.
        let original = self
            .links()?
            .get(address)
            .and_then(|link| link.original.clone())
            .filter(|own| points_to(&own.url) == PointsTo::Yandex)
            .unwrap_or_else(yandex);
        if now == original {
            self.step(id, MoveStep::Point, StepState::Skipped);
        } else {
            if ours.trim() == "ours" {
                // Its own gateway goes off first: nothing starts it before the reboot.
                let _ = self.run_ok(shell.as_deref().unwrap(), &format!("{SERVICE_COMMAND} stop"), None).await;
            }
            self.deliver(shell.as_deref().unwrap()).await?;
            self.run_ok(shell.as_deref().unwrap(), &switch_to(&original, true)?, None).await?;
            let written = read_config(&self.run_ok(shell.as_deref().unwrap(), &STEPS.read, None).await?)?;
            if written.addresses != original {
                anyhow::bail!("the written file is not the one expected");
            }
            self.step(id, MoveStep::Point, StepState::Done);
        }
        self.step(id, MoveStep::Stop, StepState::Running);
        if ours.trim() == "ours" {
            self.run_ok(shell.as_deref().unwrap(), &format!("{BIN} station remove --keep-data"), None).await?;
            self.step(id, MoveStep::Stop, StepState::Done);
        } else {
            self.step(id, MoveStep::Stop, StepState::Skipped);
        }
        if now != original {
            let _ = shell.as_deref().unwrap().run(STEPS.reboot, None).await;
        }
        self.keep_link(address, |link| {
            link.gateway = None;
            link.connected_at = None;
        })?;
        if let Some(key) = watch.record().and_then(|record| record.home_key_id) {
            let _ = self.deps.access.keys.revoke(&key, actor.clone());
        }
        watch.set_record(None, actor).map_err(|error| anyhow::anyhow!(error.message))?;
        Ok(false)
    }

    /// «Убрать из дома». Whatever the station is to this home — an ear the connect wizard pointed here, a station with a
    /// gateway of its own (moved from here, an ear of a centre), a YAM package's — uninstall.sh takes DuoWave off it:
    /// the voice back to the firmware's own config first, then the station's gateway and call client stopped, our
    /// files gone. What is left is looked at before the reboot; only then the home forgets it. A station not reached
    /// over SSH changes nothing here: the panel keeps it out instead (its sockets cut, a new one refused).
    async fn away(
        &self,
        id: &str,
        request: &MoveRequest,
        actor: Option<Actor>,
        shell: &mut Option<Box<dyn StationShell>>,
    ) -> anyhow::Result<bool> {
        let address = request.address.as_str();
        self.step(id, MoveStep::Check, StepState::Running);
        *shell = Some(self.open(address).await?);
        let station = shell.as_deref().unwrap();
        self.step(id, MoveStep::Check, StepState::Done);

        self.step(id, MoveStep::Remove, StepState::Running);
        // The script as this gateway has it, whatever the station kept (or did not: connected by an older build).
        let removed = station.run(STEPS.uninstall, Some(&uninstall_script())).await?;
        if removed.code != 0 {
            let said = if removed.stderr.trim().is_empty() { removed.stdout.trim() } else { removed.stderr.trim() };
            anyhow::bail!(
                "{}",
                if said.is_empty() { format!("uninstall.sh ended with {}", removed.code) } else { said.to_string() }
            );
        }
        let left = self.run_ok(station, &STEPS.leftovers, None).await?;
        let left: Vec<&str> = left.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        if !left.is_empty() {
            anyhow::bail!("left on the station: {}", left.join(", "));
        }
        // The firmware's own file pointed elsewhere (a station pointed by hand, or by an older gateway): Yandex's
        // addresses in a copy of ours, as «Вернуть к Яндексу» does — that copy is all of ours that stays.
        let now = read_config(&self.run_ok(station, &STEPS.read, None).await?)?.addresses;
        if points_to(&now.url) != PointsTo::Yandex {
            self.deliver(station).await?;
            self.run_ok(station, &switch_to(&yandex(), true)?, None).await?;
            let written = read_config(&self.run_ok(station, &STEPS.read, None).await?)?;
            if written.addresses != yandex() {
                anyhow::bail!("the station's voice is not back with Yandex");
            }
            self.note(id, &crate::tr!(placement::speaker_s_own_setting));
        }
        let _ = station.run(STEPS.reboot, None).await;
        self.step(id, MoveStep::Remove, StepState::Done);

        self.forget(id, request, actor)?;
        Ok(false)
    }

    /// The home forgets the station: its key revoked, its placement and record gone (its sockets with them), its link's
    /// gateway cleared. Nothing on the station: a station whose voice still comes here asks to join again.
    fn forget(&self, id: &str, request: &MoveRequest, actor: Option<Actor>) -> anyhow::Result<()> {
        let address = request.address.as_str();
        let watch = self.watch_for(address);
        self.step(id, MoveStep::Forget, StepState::Running);
        // The station's key and its own addresses stay: «Добавить устройство» finds it as it knew it.
        self.keep_link(address, |link| {
            link.gateway = None;
            link.connected_at = None;
        })?;
        if let Some(key) = watch.record().and_then(|record| record.home_key_id) {
            let _ = self.deps.access.keys.revoke(&key, actor.clone());
        }
        watch.set_record(None, actor.clone()).map_err(|error| anyhow::anyhow!(error.message))?;
        let device = request
            .station
            .clone()
            .filter(|device| !device.is_empty())
            .or_else(|| self.deps.stations.device_for_address(address));
        if let Some(device) = device {
            // Its sockets go with its record (the sessions close on «station.updated»); it reboots to Yandex already.
            self.deps.stations.forget(&device, actor);
        }
        self.step(id, MoveStep::Forget, StepState::Done);
        Ok(())
    }

    /// This computer's choice of voice when it gives a voice of its own (`own`, `mixed`), as it speaks now: what the
    /// station speaks with while this computer is its server. None: Alice's here — the station keeps its own choice.
    /// A station that keeps a home of its own is not this computer's to cover: the move goes on only onto a station
    /// without one, or whose home is this computer's (a move made from here before). Read, changes nothing: its
    /// gateway's own /health (the home's id) and /api/v1/auth/state (people) at the port its status names, else at
    /// 8790 — a gateway put there another way (a package) answers too.
    ///
    /// A home whose gateway's program is gone answers nothing and has no status to say: its files tell it. It is never
    /// covered unasked, one this computer moved there included: the household's changes since are there alone, and the
    /// program can be put back.
    async fn no_other_home(&self, address: &str, shell: &dyn StationShell) -> anyhow::Result<()> {
        if self.run_ok(shell, &home_without_program(), None).await?.contains("home-without-program") {
            let retry = self.watch_for(address).on_station().is_some();
            return Err(HomeOnStation::NoProgram { retry }.into());
        }
        let status = shell
            .run(&format!("{BIN} station status --json 2>/dev/null"), None)
            .await
            .ok()
            .filter(|result| result.code == 0)
            .and_then(|result| serde_json::from_str::<Value>(&result.stdout).ok());
        let installed =
            status.as_ref().and_then(|status| status.get("installed")).and_then(Value::as_bool) == Some(true);
        let port = status
            .as_ref()
            .and_then(|status| status.get("port"))
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or(super::station_fs::DEFAULT_PORT);
        let ours = self.deps.settings.get(&HOME_IDENTITY, None).map(|home| home.id);
        // The home this computer moved onto the station before: its record says so.
        let moved_here = self.watch_for(address).record().is_some_and(|record| record.managed);
        match home_at(address, port).await {
            Some(found) if found.home.is_some() && found.home == ours => Ok(()),
            Some(found) if !found.people => Ok(()),
            // A gateway from before the home's id: the record is all there is to go by.
            Some(found) if found.home.is_none() && moved_here => Ok(()),
            Some(_) => Err(HomeOnStation::Answers.into()),
            None if !installed || moved_here => Ok(()),
            None => Err(HomeOnStation::Silent.into()),
        }
    }

    fn voice_given(&self) -> Option<TtsProvider> {
        let stored = self.deps.settings.get(&VOICE_PROVIDER, None).and_then(|provider| TtsProvider::parse(&provider));
        let provider = crate::speech::voice_service::provider_at_start(&self.deps.config.gateway.tts, stored);
        matches!(provider, TtsProvider::Own | TtsProvider::Mixed).then_some(provider)
    }

    /// The station's plugins' state and its clock's timers, left for this gateway's restart when it carries any: true
    /// then.
    fn take_plugins(&self, bundle: transfer::Bundle) -> anyhow::Result<bool> {
        let plugins = bundle.plugins.unwrap_or_default();
        if plugins.is_empty() && bundle.timers.is_none() {
            return Ok(false);
        }
        let dir = self.deps.config.skills.state_dir.clone().ok_or_else(|| anyhow::anyhow!("no state folder"))?;
        let package = transfer::PluginsPackage {
            from: bundle.from,
            at: bundle.at,
            plugins,
            pictures: bundle.pictures.unwrap_or_default(),
            timers: bundle.timers,
        };
        transfer::put_aside(&transfer::incoming_plugins_file(&dir), &serde_json::to_vec(&package)?)
            .map_err(|error| anyhow::anyhow!(error))?;
        Ok(true)
    }

    /// Asks `check` until it says yes or the time is up.
    async fn wait<F, Fut>(&self, ms: u64, mut check: F) -> Option<()>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = bool>,
    {
        let deadline = Instant::now() + Duration::from_millis(ms);
        loop {
            if check().await {
                return Some(());
            }
            if Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(self.deps.timing.poll_ms)).await;
        }
    }

    /// The device that comes to /uni.ws from this address next, or None when none does in time.
    async fn await_arrival(
        &self,
        mut receiver: broadcast::Receiver<Arc<GatewayEvent>>,
        address: &str,
    ) -> Option<String> {
        let deadline = Instant::now() + Duration::from_millis(self.deps.timing.arrival_ms);
        loop {
            match timeout_at(deadline, receiver.recv()).await {
                Ok(Ok(event)) => {
                    if let GatewayEvent::StationConnected { device_tag, .. } = &*event {
                        if self.deps.stations.find(device_tag).and_then(|station| station.last_address).as_deref()
                            == Some(address)
                        {
                            return Some(device_tag.clone());
                        }
                    }
                }
                Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
                _ => return None,
            }
        }
    }

    /// «Проверить»: the station's own account of its gateway, over SSH — by its shell, not the program: after the
    /// safety net the program may be the very thing that does not start (live, 07.11). The service, the safety
    /// net's marks, where the voice goes, the end of the gateway's log; the program's own status when it answers.
    pub async fn inspect(&self, address: &str) -> Result<Value, String> {
        let shell = self.open(address).await.map_err(|error| problem_of(&error))?;
        let marks = format!(
            "[ -f {SERVICE} ] && echo installed; [ -f {DIR}/disabled ] && echo disabled; \
             [ -f {SERVICE} ] && {{ [ -x \"$(cat {DIR}/gateway-bin 2>/dev/null)\" ] || echo program-missing; }}; \
             [ -f {DIR}/safety-fired ] && echo \"fired $(cat {DIR}/safety-fired)\"; \
             grep -q '\"uniProxyUrl\" *: *\"ws://127\\.0\\.0\\.1:' {config} && echo local; \
             [ -f {SERVICE} ] && {SERVICE_COMMAND} status",
            config = crate::stations::connect::quasar_config::STATION_CONFIG,
        );
        let found = shell.run(&marks, None).await;
        let log = shell.run(&format!("tail -n 40 {}/gateway.log 2>/dev/null", super::station_fs::DATA), None).await;
        // Who moved the voice and when (voice.sh's own lines, test 21.11: the copy went and nothing said who took it).
        let voice = shell.run(&format!("tail -n 15 {DIR}/voice/changes.log 2>/dev/null"), None).await;
        let status = shell.run(&format!("{BIN} station status --json 2>/dev/null"), None).await;
        shell.close().await;
        let found = found.map_err(|error| problem_of(&error))?.stdout;
        let lines: Vec<&str> = found.lines().map(str::trim).collect();
        let fired = lines.iter().find_map(|line| line.strip_prefix("fired ")).map(|what| {
            match what.split_whitespace().next() {
                Some("previous-version") => crate::tr!(placement::new_version_did),
                Some("previous-address") => crate::tr!(placement::duowave_did_not_come),
                _ => what.to_string(),
            }
        });
        Ok(json!({
            "installed": lines.contains(&"installed"),
            "running": lines.iter().any(|line| line.contains(": running")),
            "disabled": lines.contains(&"disabled"),
            // The service is there and its program is not: the power went in the seconds an update put the new
            // version in the old one's place (src/updates/trial.rs). «Попробовать снова» puts it back.
            "programMissing": lines.contains(&"program-missing"),
            "local": lines.contains(&"local"),
            "fired": fired,
            "status": status.ok().filter(|status| status.code == 0).and_then(|status| serde_json::from_str::<Value>(&status.stdout).ok()),
            "log": log.map(|log| log.stdout).unwrap_or_default(),
            "voiceChanges": voice.map(|voice| voice.stdout).unwrap_or_default(),
        }))
    }

    /// The watch over the station at this address: the one whose placement has it, else its station's by device.
    fn watch_for(&self, address: &str) -> Arc<StationGateway> {
        self.deps.station.at_address(address).unwrap_or_else(|| {
            self.deps.station.watch(&key_of(self.deps.stations.device_for_address(address).as_deref(), address))
        })
    }

    /// «Попробовать снова» after the safety net: by the station's shell (the program may be the broken part) the
    /// safety net's mark goes and the service starts; once the gateway answers, its voice goes back to it.
    pub async fn retry(&self, address: &str) -> Result<(), String> {
        let watch = self.watch_for(address);
        let shell = self.open(address).await.map_err(|error| problem_of(&error))?;
        // The program itself may be gone: the power went in the seconds an update put the new version in the old
        // one's place (src/updates/trial.rs). This computer's build of it goes there again.
        if let Err(error) = self.put_program_back(shell.as_ref()).await {
            shell.close().await;
            return Err(error);
        }
        let started = self
            .run_ok(
                shell.as_ref(),
                &format!("rm -f {DIR}/disabled {DIR}/safety-fired && {SERVICE_COMMAND} start"),
                None,
            )
            .await;
        let outcome = async {
            started.map_err(|error| error.to_string())?;
            let client = watch.client().ok_or(crate::tr!(placement::hub_is_not_on))?;
            self.wait(self.deps.timing.start_ms, || async { client.health().await.is_ok() })
                .await
                .ok_or(crate::tr!(placement::duowave_on_speaker_failed))?;
            self.run_ok(shell.as_ref(), &format!("{BIN} station point local --reboot"), None)
                .await
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
        .await;
        shell.close().await;
        outcome
    }

    /// The station's gateway program, put back when the service names it and it is not there: this computer's build,
    /// in the panel's own place. One the service runs from elsewhere (a YAM package) is that package's to bring back.
    async fn put_program_back(&self, shell: &dyn StationShell) -> Result<(), String> {
        let found = self.run_ok(shell, &program_look(), None).await.map_err(|error| error.to_string())?;
        let mut lines = found.lines().map(str::trim).filter(|line| !line.is_empty());
        let named = lines.clone().find(|line| *line != "program-missing").unwrap_or("").to_string();
        if !lines.any(|line| line == "program-missing") {
            return Ok(());
        }
        if !named.is_empty() && named != BIN {
            return Err(crate::tr!(placement::duowave_program_is, named = named));
        }
        let payload = (self.deps.payload)(self.deps.config.clone()).await?;
        let program = payload.program()?;
        tracing::warn!("placement: the station's gateway program is gone — this computer's build goes there again");
        self.run_ok(shell, &format!("mkdir -p {DIR}/bin"), None).await.map_err(|error| error.to_string())?;
        // Half of the program an update was cut at may hold the room this one needs.
        self.run_ok(shell, &format!("rm -f {}", left_beside()), None).await.map_err(|error| error.to_string())?;
        shell.upload(BIN, &program).await.map_err(|error| error.to_string())?;
        self.run_ok(shell, &format!("chmod 755 {BIN} && printf '%s\\n' {BIN} > {DIR}/gateway-bin"), None)
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// The station keeps a home of its own: the move stopped at the check, nothing changed.
#[derive(Debug)]
pub enum HomeOnStation {
    /// Its gateway says so.
    Answers,
    /// Its gateway is there and does not answer: whether it keeps a home cannot be told.
    Silent,
    /// Its home is there and its gateway's program is not. `retry` — this computer knows it as a hub, so «Попробовать
    /// снова» of its window puts the program back; else the install on the station itself does.
    NoProgram { retry: bool },
}

impl std::fmt::Display for HomeOnStation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            HomeOnStation::Answers => crate::tr!(placement::speaker_has_duowave),
            HomeOnStation::Silent => crate::tr!(placement::duowave_is_on),
            HomeOnStation::NoProgram { retry: true } => crate::tr!(placement::home_without_program_retry),
            HomeOnStation::NoProgram { retry: false } => {
                crate::tr!(placement::home_without_program_install, command = INSTALL_THERE)
            }
        })
    }
}

/// The install typed on the station itself (station-client/station.sh): over a DuoWave there it keeps the home.
const INSTALL_THERE: &str = "wget -qO- http://get.duowave.app/station.sh | sh";

impl std::error::Error for HomeOnStation {}

/// What a station's gateway says of its home: its id (none from a gateway before the home's id) and whether people
/// are in it. None — nothing answers there as a gateway of ours.
struct HomeThere {
    home: Option<String>,
    people: bool,
}

async fn home_at(address: &str, port: u16) -> Option<HomeThere> {
    let client = crate::utils::http::client();
    let read = |path: &str| {
        let request = client.get(format!("http://{address}:{port}{path}")).timeout(Duration::from_secs(5));
        async move {
            let answer: Value = request.send().await.ok()?.json().await.ok()?;
            // The API's envelope ({code, message}); a gateway from before it answered bare.
            Some(answer.get("message").filter(|message| message.is_object()).cloned().unwrap_or(answer))
        }
    };
    let health = read("/health").await?;
    health.pointer("/build/version")?;
    let state = read("/api/v1/auth/state").await?;
    Some(HomeThere {
        home: health.pointer("/home/id").and_then(Value::as_str).map(str::to_string),
        people: state.get("configured").and_then(Value::as_bool)?,
    })
}

/// The program the station's service names, and `program-missing` when it is not there; nothing without the service.
fn program_look() -> String {
    format!(
        "[ -f {SERVICE} ] || exit 0; cat {DIR}/gateway-bin 2>/dev/null; echo; \
         [ -x \"$(cat {DIR}/gateway-bin 2>/dev/null)\" ] || echo program-missing"
    )
}

fn parse_ms(iso: &str) -> u64 {
    iso.parse::<chrono::DateTime<chrono::Utc>>().map(|at| at.timestamp_millis().max(0) as u64).unwrap_or(0)
}

#[cfg(test)]
pub(super) mod tests {
    //! A move against a pretend station: its files in a folder, run through the station's own commands
    //! (station_fs.rs) — the same code the program runs there — and its gateway a pretend HTTP server. Never a station.
    //! The moves that run the station's voice.sh are unix only (Windows has no sh); their helpers go unused there.
    #![cfg_attr(not(unix), allow(dead_code, unused_imports))]

    use std::sync::atomic::AtomicUsize;
    use std::sync::LazyLock;

    use axum::routing::{get, post};
    use axum::Router;
    use futures::future::BoxFuture;
    use regex::Regex;

    use super::*;

    /// The built-in «Список покупок»: its id is random (packages/bundled.json).
    const SHOPPING: &str = "p-d31a99a7e5b1";
    use crate::config::Env;
    use crate::placement::station_fs::{InstallOptions, StationFs, StationStatus, System, Target};
    use crate::stations::connect::quasar_config::{YANDEX_QUIC_URL, YANDEX_URL};
    use crate::stations::connect::station_shell::ShellResult;
    use crate::stations::service::{StationStatus as RecordStatus, StationView};

    /// voice.sh's switch: `sh …/voice.sh point '<url>' '<quic>'[ --force]`.
    static POINT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^sh \S+/voice\.sh point '([^']*)' '([^']*)'( --force)?$").unwrap());

    /// The station's commands that do not run here: recorded.
    #[derive(Default)]
    struct Quiet {
        reboots: AtomicUsize,
        /// The pretend station's folder: voice.sh runs with its pretend tools.
        root: std::path::PathBuf,
    }

    impl System for Quiet {
        fn remount(&self, _writable: bool) -> std::io::Result<()> {
            Ok(())
        }
        fn sync(&self) {}
        fn reboot(&self) -> std::io::Result<()> {
            self.reboots.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn service(&self, _script: &std::path::Path, _action: &str) -> std::io::Result<String> {
            Ok("gateway: not running".into())
        }
        fn port_free(&self, _port: u16) -> bool {
            true
        }
        fn healthy(&self, _port: u16) -> bool {
            true
        }
        fn run(&self, command: &mut std::process::Command) -> std::io::Result<std::process::Output> {
            let inherited = std::env::var("PATH").unwrap_or_default();
            command
                .env("PATH", format!("{}:{inherited}", self.root.join("bin").display()))
                .env("PRETEND", &self.root)
                .output()
        }
    }

    /// The pretend station: its files, its gateway's state, what was run.
    struct Station {
        _dir: tempfile::TempDir,
        fs: StationFs,
        system: Quiet,
        /// The port its pretend gateway answers on.
        port: u16,
        started: AtomicBool,
        /// Its voice goes to its own gateway and it rebooted: the gateway hears it.
        connected: AtomicBool,
        commands: Mutex<Vec<String>>,
        received: Mutex<Option<String>>,
        /// What its gateway's /api/v1/home-server/link was sent.
        links: Mutex<Vec<Value>>,
        /// Its gateway's home: people in it, and its id (none from a gateway before the home's id).
        people: AtomicBool,
        home: Mutex<Option<String>>,
        /// What its gateway's /api/v1/home/ear was told: the centre it is the ear of.
        ears: Mutex<Vec<Value>>,
    }

    impl Station {
        fn status(&self) -> StationStatus {
            self.fs.status(&self.system)
        }

        fn run(&self, command: &str, input: Option<&str>) -> ShellResult {
            self.commands.lock().unwrap().push(command.to_string());
            let ok = |stdout: String| ShellResult { code: 0, stdout, stderr: String::new() };
            let fail = |stderr: String| ShellResult { code: 1, stdout: String::new(), stderr };
            let bin = format!("{BIN} station ");
            if command == STEPS.read {
                return ok(std::fs::read_to_string(self.fs.path("/system/vendor/quasar/quasar.cfg")).unwrap());
            }
            if command == STEPS.firmware {
                let config = self.fs.path("/system/vendor/quasar/quasar.cfg");
                let mounted = std::fs::read_to_string(self.fs.path("/proc/mounts"))
                    .unwrap_or_default()
                    .contains(&format!(" {} ", config.display()));
                let file = if mounted { self.fs.path("/data/opt/duowave/voice/firmware.cfg") } else { config };
                return ok(std::fs::read_to_string(file).unwrap());
            }
            if let Some((step, _)) = deliveries().into_iter().find(|(step, _)| step == command) {
                let path = step.split("mv -f ").nth(1).and_then(|rest| rest.split(' ').nth(1)).unwrap().to_string();
                std::fs::create_dir_all(self.fs.path(DIR)).unwrap();
                std::fs::write(self.fs.path(&path), input.unwrap_or_default()).unwrap();
                return ok(String::new());
            }
            if command == STEPS.reboot {
                self.system.reboot().unwrap();
                return ok(String::new());
            }
            if command == STEPS.uninstall && input == Some(uninstall_script().as_str()) {
                // uninstall.sh as the station runs it (its own test: station_scripts.rs): the voice back to the
                // firmware's own file — our copy unmounted — then the gateway stopped and /data/opt/duowave gone.
                let config = self.fs.path("/system/vendor/quasar/quasar.cfg");
                let mounts = std::fs::read_to_string(self.fs.path("/proc/mounts")).unwrap_or_default();
                let line = format!(" {} ", config.display());
                if mounts.contains(&line) {
                    std::fs::rename(config.with_extension("cfg.under"), &config).unwrap();
                    let kept: String =
                        mounts.lines().filter(|l| !l.contains(&line)).map(|l| format!("{l}\n")).collect();
                    std::fs::write(self.fs.path("/proc/mounts"), kept).unwrap();
                }
                self.started.store(false, Ordering::Relaxed);
                let _ = std::fs::remove_dir_all(self.fs.path(DIR));
                return ok("DuoWave is off this station; the reboot is next\n".into());
            }
            if command == STEPS.leftovers {
                let config = self.fs.path("/system/vendor/quasar/quasar.cfg");
                let mounted = std::fs::read_to_string(self.fs.path("/proc/mounts"))
                    .unwrap_or_default()
                    .contains(&format!(" {} ", config.display()));
                let mut left = Vec::new();
                if mounted {
                    left.push("/system/vendor/quasar/quasar.cfg".to_string());
                }
                if self.fs.path(DIR).exists() {
                    left.push(DIR.to_string());
                }
                return ok(left.join("\n"));
            }
            match command {
                "uname -m" => {
                    let machine = if self.fs.path("/data/not-aarch64").exists() { "armv7l" } else { "aarch64" };
                    return ok(format!("{machine}\n"));
                }
                "df -k /data | tail -n 1" => {
                    let free =
                        std::fs::read_to_string(self.fs.path("/data/free-kb")).unwrap_or_else(|_| "59000".into());
                    return ok(format!("/dev/ubi0_5 61000 2000 {} 4% /data\n", free.trim()));
                }
                "grep MemAvailable /proc/meminfo" => return ok("MemAvailable:      61234 kB\n".into()),
                _ => {}
            }
            let beside: Vec<_> = left_beside().split(' ').map(|path| self.fs.path(path)).collect();
            if command == left_size() {
                let size: u64 =
                    beside.iter().filter_map(|path| std::fs::metadata(path).ok()).map(|meta| meta.len()).sum();
                return ok(format!("{size}\n"));
            }
            if command == format!("rm -f {}", left_beside()) {
                for path in beside {
                    let _ = std::fs::remove_file(path);
                }
                return ok(String::new());
            }
            if command == replaced_size() {
                let size = std::fs::metadata(self.fs.path(BIN)).map(|meta| meta.len()).unwrap_or(0);
                return ok(format!("{size}\n"));
            }
            if command == format!("mkdir -p {DIR}/bin") {
                std::fs::create_dir_all(self.fs.path(&format!("{DIR}/bin"))).unwrap();
                return ok(String::new());
            }
            if command.starts_with("chmod ") {
                return ok(String::new());
            }
            if command == format!("[ -x {BIN} ] && echo ours || echo none") {
                return ok(if self.fs.path(BIN).exists() { "ours\n" } else { "none\n" }.into());
            }
            let named = std::fs::read_to_string(self.fs.path(&format!("{DIR}/gateway-bin")))
                .map(|text| text.trim().to_string())
                .unwrap_or_default();
            let program_missing = self.fs.path(SERVICE).exists() && !self.fs.path(&named).exists();
            if command == home_without_program() {
                let home = self.fs.path(&format!("{DATA}/state/duowave.sqlite")).exists();
                return ok(if program_missing && home { "home-without-program\n" } else { "" }.into());
            }
            if command == program_look() {
                if !self.fs.path(SERVICE).exists() {
                    return ok(String::new());
                }
                let missing = if program_missing { "program-missing\n" } else { "" };
                return ok(format!("{named}\n{missing}"));
            }
            if command.contains("echo installed") {
                // «Проверить»: the shell's own account of the service and the safety net's marks.
                let mut lines = Vec::new();
                if self.fs.path(SERVICE).exists() {
                    lines.push("installed".to_string());
                }
                if program_missing {
                    lines.push("program-missing".to_string());
                }
                if self.fs.path(&format!("{DIR}/disabled")).exists() {
                    lines.push("disabled".to_string());
                }
                if let Ok(fired) = std::fs::read_to_string(self.fs.path(&format!("{DIR}/safety-fired"))) {
                    lines.push(format!("fired {}", fired.trim()));
                }
                if self.fs.status(&self.system).local {
                    lines.push("local".to_string());
                }
                return ok(lines.join("\n"));
            }
            if command.starts_with("tail -n 40 ") {
                return ok("safety net: the gateway does not come up\n".into());
            }
            if command == format!("rm -f {DIR}/disabled {DIR}/safety-fired && {SERVICE_COMMAND} start") {
                let _ = std::fs::remove_file(self.fs.path(&format!("{DIR}/disabled")));
                let _ = std::fs::remove_file(self.fs.path(&format!("{DIR}/safety-fired")));
                self.started.store(true, Ordering::Relaxed);
                return ok(String::new());
            }
            if command == format!("{SERVICE_COMMAND} start") {
                self.started.store(true, Ordering::Relaxed);
                return ok(String::new());
            }
            if command == format!("{SERVICE_COMMAND} stop") {
                self.started.store(false, Ordering::Relaxed);
                return ok(String::new());
            }
            if command == format!(": > {DIR}/disabled && {SERVICE_COMMAND} stop") {
                if self.fs.path("/data/no-stop").exists() {
                    return fail("the service does not stop".into());
                }
                std::fs::write(self.fs.path(&format!("{DIR}/disabled")), "").unwrap();
                self.started.store(false, Ordering::Relaxed);
                return ok(String::new());
            }
            if let Some(rest) = command.strip_prefix(&bin) {
                let words: Vec<&str> = rest.split_whitespace().collect();
                let value =
                    |name: &str| words.iter().position(|word| *word == name).map(|at| words[at + 1].to_string());
                return match words.first().copied() {
                    Some("install") => {
                        let options = InstallOptions {
                            port: Some(self.port),
                            home_server: value("--home-server").zip(value("--key")),
                            peer_key: value("--peer-key"),
                            managed: value("--managed"),
                            program: Some(self.fs.path(BIN)),
                            in_place: false,
                            start: false,
                            wait: None,
                        };
                        match self.fs.install(&options, &self.system) {
                            Ok(_) => ok("installed\n".into()),
                            Err(error) => fail(error),
                        }
                    }
                    Some("status") => ok(serde_json::to_string(&self.status()).unwrap()),
                    Some("receive-settings") => match self.fs.receive_settings(input.unwrap_or_default().as_bytes()) {
                        Ok(()) => {
                            *self.received.lock().unwrap() = input.map(str::to_string);
                            ok(String::new())
                        }
                        Err(error) => fail(error),
                    },
                    Some("point") => {
                        let target = Target::parse(words[1]).unwrap();
                        match self.fs.point(&target, words.contains(&"--reboot"), &self.system) {
                            Ok(_) => {
                                self.connected.store(self.fs.status(&self.system).local, Ordering::Relaxed);
                                ok(String::new())
                            }
                            Err(error) => fail(error),
                        }
                    }
                    Some("remove") => match self.fs.remove(words.contains(&"--keep-data"), &self.system) {
                        Ok(()) => ok(String::new()),
                        Err(error) => fail(error),
                    },
                    _ => fail(format!("unexpected: {command}")),
                };
            }
            if let Some(point) = POINT.captures(command) {
                // voice.sh itself, through the station's files: the target as `duowave station point` names it.
                let url = &point[1];
                let target = if url == YANDEX_URL {
                    Target::Yandex
                } else {
                    let authority = url.trim_start_matches("ws://").trim_end_matches("/uni.ws");
                    Target::Gateway(crate::stations::connect::quasar_config::parse_gateway_host(authority).unwrap())
                };
                return match self.fs.point(&target, false, &self.system) {
                    Ok(pointed) => ok(format!("copy: {}\n", pointed.copy.unwrap_or_default())),
                    Err(error) => fail(error),
                };
            }
            fail(format!("unexpected: {command}"))
        }
    }

    struct Shell(Arc<Station>);

    impl StationShell for Shell {
        fn run<'a>(&'a self, command: &'a str, input: Option<&'a str>) -> BoxFuture<'a, anyhow::Result<ShellResult>> {
            let result = self.0.run(command, input);
            Box::pin(async move { Ok(result) })
        }
        fn fingerprint(&self) -> &str {
            "SHA256:station"
        }
        fn close(&self) -> BoxFuture<'_, ()> {
            Box::pin(async {})
        }
        fn upload<'a>(&'a self, path: &'a str, bytes: &'a [u8]) -> BoxFuture<'a, anyhow::Result<()>> {
            std::fs::write(self.0.fs.path(path), bytes).unwrap();
            Box::pin(async { Ok(()) })
        }
    }

    struct Opener(Arc<Station>);

    impl ShellOpener for Opener {
        fn banner<'a>(
            &'a self,
            _address: &'a str,
            _port: u16,
        ) -> BoxFuture<'a, Result<String, crate::stations::connect::discovery::NoBanner>> {
            Box::pin(async { Ok("SSH-2.0-dropbear".into()) })
        }
        fn open<'a>(
            &'a self,
            _address: &'a str,
            options: ShellOptions,
        ) -> BoxFuture<'a, anyhow::Result<Box<dyn StationShell>>> {
            let station = self.0.clone();
            Box::pin(async move {
                if options.trust.as_deref().is_some_and(|trust| trust != "SHA256:station") {
                    anyhow::bail!("the station’s SSH key changed");
                }
                Ok(Box::new(Shell(station)) as Box<dyn StationShell>)
            })
        }
    }

    /// The pretend list of stations: every address is «dev1»; what «Убрать из дома» forgot.
    #[derive(Default)]
    struct Records {
        forgotten: Mutex<Vec<String>>,
    }

    impl Stations for Records {
        fn find(&self, device: &str) -> Option<StationView> {
            Some(StationView {
                device: device.into(),
                name: "Детская".into(),
                status: RecordStatus::Approved,
                last_address: Some("127.0.0.1".into()),
                first_seen: now_iso(),
                last_seen: now_iso(),
                device_model: None,
                device_color: None,
                firmware: None,
                model: None,
                color: None,
                sticker: None,
            })
        }
        fn device_for_address(&self, _address: &str) -> Option<String> {
            Some("dev1".into())
        }
        fn expect(&self, _address: &str, _ms: u64) {}
        fn forget(&self, device: &str, _actor: Option<Actor>) {
            self.forgotten.lock().unwrap().push(device.to_string());
        }
    }

    /// The station's gateway: answers once the service started it, says the station is in once its voice came.
    async fn gateway(station: Arc<Station>, listener: tokio::net::TcpListener) {
        let health = station.clone();
        let router = Router::new()
            .route(
                "/health",
                get(move || {
                    let station = health.clone();
                    async move {
                        if !station.started.load(Ordering::Relaxed) {
                            return Err(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        }
                        let home = station.home.lock().unwrap().clone().map(|id| json!({ "id": id }));
                        Ok(axum::Json(json!({"message": {
                            "status": "ok",
                            "build": {"version": crate::VERSION, "peerApi": crate::core::build::PEER_API},
                            "station": {"connected": station.connected.load(Ordering::Relaxed), "lastSeenAt": now_iso()},
                            "placement": {"role": "station", "settingsRevision": 1},
                            "home": home,
                        }})))
                    }
                }),
            )
            .route("/api/v1/auth/state", {
                let station = station.clone();
                get(move || {
                    let station = station.clone();
                    async move {
                        if !station.started.load(Ordering::Relaxed) {
                            return Err(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        }
                        let configured = station.people.load(Ordering::Relaxed);
                        Ok(axum::Json(json!({"message": { "configured": configured, "accounts": usize::from(configured) }})))
                    }
                })
            })
            .route("/api/v1/placement/settings-home", post(|| async { axum::Json(json!({"message": {}})) }))
            .route("/api/v1/home/ear", {
                let station = station.clone();
                axum::routing::put(move |axum::Json(body): axum::Json<Value>| {
                    station.ears.lock().unwrap().push(body);
                    async { axum::Json(json!({"message": {}})) }
                })
            })
            .route(
                "/api/v1/home-server/link",
                post(move |axum::Json(body): axum::Json<Value>| {
                    station.links.lock().unwrap().push(body);
                    async { axum::Json(json!({"message": {}})) }
                }),
            );
        axum::serve(listener, router).await.unwrap();
    }

    fn pretend_build() -> PayloadLoader {
        Arc::new(|_config| {
            Box::pin(async {
                let mut builder =
                    tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
                let program = vec![0x7fu8; 4096];
                let mut header = tar::Header::new_gnu();
                header.set_size(program.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                builder.append_data(&mut header, "duowave", program.as_slice()).unwrap();
                let archive = builder.into_inner().unwrap().finish().unwrap();
                Ok(payload::Payload {
                    archive,
                    signature: "checked by the real loader".into(),
                    version: crate::VERSION.into(),
                    source: payload::PayloadSource::BuiltIn,
                })
            })
        })
    }

    pub(crate) struct Computer {
        pub(crate) moves: Arc<MovesService>,
        watch: Arc<StationGateway>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
        restarts: Arc<AtomicUsize>,
        records: Arc<Records>,
        _state: tempfile::TempDir,
    }

    async fn setup() -> (Computer, Arc<Station>) {
        setup_with(&[]).await
    }

    /// The computer with these in its .env besides.
    async fn setup_with(env: &[(&str, &str)]) -> (Computer, Arc<Station>) {
        let dir = tempfile::Builder::new().prefix("station-").tempdir().unwrap();
        let dir_path = dir.path().to_path_buf();
        let fs = StationFs::at(dir.path());
        for folder in ["/system/vendor/quasar", "/etc/init.d", "/data", "/proc", "/bin"] {
            std::fs::create_dir_all(fs.path(folder)).unwrap();
        }
        std::fs::write(fs.path("/proc/mounts"), "").unwrap();
        crate::stations::connect::station_scripts::tests::pretend_tools(&fs.path("/bin"));
        std::fs::write(
            fs.path("/system/vendor/quasar/quasar.cfg"),
            crate::placement::station_fs::tests::config_text(YANDEX_URL, YANDEX_QUIC_URL),
        )
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let station = Arc::new(Station {
            _dir: dir,
            fs,
            system: Quiet { reboots: AtomicUsize::new(0), root: dir_path.clone() },
            port: listener.local_addr().unwrap().port(),
            started: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            commands: Mutex::new(Vec::new()),
            received: Mutex::new(None),
            links: Mutex::new(Vec::new()),
            people: AtomicBool::new(false),
            home: Mutex::new(None),
            ears: Mutex::new(Vec::new()),
        });
        tokio::spawn(gateway(station.clone(), listener));
        (computer_with(env, Arc::new(Opener(station.clone()))), station)
    }

    /// The computer alone, its stations behind `opener`.
    pub(crate) fn computer_over(opener: Arc<dyn ShellOpener>) -> Computer {
        computer_with(&[], opener)
    }

    fn computer_with(env: &[(&str, &str)], opener: Arc<dyn ShellOpener>) -> Computer {
        let state = tempfile::tempdir().unwrap();
        let config = Arc::new(Config::for_tests(&Env::from_pairs(
            [
                ("STATE_DIR", state.path().to_string_lossy().into_owned()),
                ("UPDATE_FEED_URL", "https://github.com/o/r/releases/latest/download/latest.json".into()),
            ]
            .into_iter()
            .chain(env.iter().map(|(name, value)| (*name, value.to_string()))),
        )));
        let db = Arc::new(Db::memory());
        let events = EventBus::new();
        let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let access = Arc::new(AccessService::new(db.clone(), events.clone(), settings.clone(), &secrets).unwrap());
        let gateways =
            StationGateways::new(config.clone(), db.clone(), settings.clone(), secrets.clone(), events.clone());
        // The pretend stations' list names every address «dev1».
        let watch = gateways.watch("dev1");
        let restarts = Arc::new(AtomicUsize::new(0));
        let counted = restarts.clone();
        let records = Arc::new(Records::default());
        let moves = MovesService::new(MovesDeps {
            config,
            db,
            settings: settings.clone(),
            secrets: secrets.clone(),
            events: events.clone(),
            access,
            opener,
            ssh: ShellConfig {
                port: 2222,
                user: "root".into(),
                password: String::new(),
                passwords: Default::default(),
            },
            station: gateways,
            stations: records.clone(),
            restarter: Arc::new(move || {
                counted.fetch_add(1, Ordering::Relaxed);
            }),
            timing: MoveTiming {
                start_ms: 3000,
                arrival_ms: 3000,
                poll_ms: 20,
                stopped: StoppedTiming { ready_ms: 15_000, end_ms: 15_000, poll_ms: 10, again_ms: 10 },
            },
            payload: pretend_build(),
        });
        Computer { moves, watch, settings, secrets, events, restarts, records, _state: state }
    }

    async fn finished(moves: &MovesService, id: &str) -> MoveJob {
        for _ in 0..500 {
            let job = moves.job(id).unwrap();
            if job.status != MoveStatus::Running {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the move did not end");
    }

    fn states(job: &MoveJob) -> Vec<(MoveStep, StepState)> {
        job.steps.iter().map(|step| (step.id, step.state)).collect()
    }

    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn moves_the_gateway_onto_the_station_with_the_computer_as_its_server_and_back_to_yandex() {
        let (computer, station) = setup().await;
        // A computer that moved stations before keeps its one key: this station gets a key of its own all the same.
        let before = "the-computers-one-key-from-before-0123";
        computer.secrets.set(crate::placement::peer::PEER_SECRET, Some(before)).unwrap();
        let gateway = crate::stations::connect::quasar_config::parse_gateway_host("192.0.2.10:3000");
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::StationServer,
                    address: "127.0.0.1".into(),
                    gateway,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert!(states(&job).iter().all(|(_, state)| *state == StepState::Done));

        let status = station.status();
        assert!(status.installed && status.local, "the program, the service, the voice at its own gateway");
        assert_eq!(status.home_server.as_deref(), Some("http://192.0.2.10:3000"));
        assert_eq!(station.fs.env_value("PEER_KEY").unwrap(), computer.watch.peer_key().unwrap());
        // Its own key, kept as its own: never the computer's one, which would open every station it moved (S2).
        let own = computer.secrets.get(&crate::placement::peer::station_secret("dev1"));
        assert_eq!(own, station.fs.env_value("PEER_KEY"));
        assert_ne!(own.as_deref(), Some(before));
        assert_eq!(computer.secrets.get(crate::placement::peer::PEER_SECRET).as_deref(), Some(before), "untouched");
        assert_eq!(status.managed_by.as_deref(), Some("pc"));
        assert!(station.fs.path("/data/opt/duowave/restore.sh").exists(), "the way back before anything changed");
        let received: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        assert_eq!(received.from, "pc");
        // The mode in force travels with a move, .env's too — the routine sending leaves the station its own (G1).
        assert_eq!(received.settings["gateway_mode"], json!({ "mode": "relay" }), "the mode in force travels");
        assert_eq!(received.schema, transfer::WHOLE, "whole: a station's build older than this one takes it too");
        assert_eq!(station.system.reboots.load(Ordering::Relaxed), 1);
        let record = computer.watch.record().unwrap();
        assert_eq!((record.placement, record.port, record.managed), (Placement::StationServer, station.port, true));
        assert!(record.home_key_id.is_some(), "a key on this computer for the station's home server");
        let commands = station.commands.lock().unwrap().clone();
        let at = |needle: &str| commands.iter().position(|command| command.contains(needle)).unwrap();
        assert!(at("receive-settings") < at(&format!("{SERVICE_COMMAND} start")), "it starts on the settings");
        assert!(
            at(&format!("{SERVICE_COMMAND} start")) < at("point local"),
            "the voice moves once the gateway answers"
        );

        // «Вернуть как было»: Yandex's addresses, its gateway off the station, nothing of ours.
        let back = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Yandex,
                    address: "127.0.0.1".into(),
                    gateway: None,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        let back = finished(&computer.moves, &back.id).await;
        assert_eq!(back.status, MoveStatus::Done, "{:?}", back.error);
        let voice = station.fs.voice().unwrap();
        assert_eq!((voice.url.as_str(), voice.quic.as_str()), (YANDEX_URL, YANDEX_QUIC_URL));
        assert!(!station.status().installed);
        assert!(computer.watch.record().is_none());
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 0);
    }

    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn alone_on_the_station_the_computers_address_and_key_travel_too_and_wait_switched_off() {
        let (computer, station) = setup().await;
        let gateway = crate::stations::connect::quasar_config::parse_gateway_host("192.0.2.10:3000");
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Station,
                    address: "127.0.0.1".into(),
                    gateway,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(station.status().home_server.as_deref(), Some("http://192.0.2.10:3000"), "known");
        assert_eq!(station.links.lock().unwrap().clone(), vec![json!({"enabled": false})], "and off");
        let record = computer.watch.record().unwrap();
        assert_eq!(record.placement, Placement::Station);
        assert!(record.home_key_id.is_some(), "«ПК помогает колонке» later needs no new key");
    }

    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn moving_back_to_the_computer_takes_the_settings_that_lived_on_the_station_and_restarts_on_them() {
        let (computer, station) = setup().await;
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Station,
                    address: "127.0.0.1".into(),
                    gateway: None,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        // The station's gateway gives its settings: a pretend one that seals what the computer itself sent.
        let key = computer.watch.peer_key().unwrap();
        let sent: transfer::Bundle = serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        let sealed = transfer::seal(&sent, &key);
        let router = Router::new().route(
            "/api/v1/transfer",
            get(move || {
                let sealed = sealed.clone();
                async move { axum::Json(json!({ "message": sealed })) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut record = computer.watch.record().unwrap();
        record.port = port;
        computer.watch.set_record(Some(&record), None).unwrap();

        let events = computer.events.clone();
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Pc,
                    address: "127.0.0.1".into(),
                    gateway: crate::stations::connect::quasar_config::parse_gateway_host("192.0.2.10:3000"),
                    settings_home: SettingsHome::Station,
                    remove: true,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        // The station comes to this computer's /uni.ws after its reboot.
        for _ in 0..200 {
            if station.fs.voice().unwrap().url == "ws://192.0.2.10:3000/uni.ws" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        events.emit(GatewayEvent::StationConnected { session_id: "s".into(), device_tag: "dev1".into() });
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(states(&job)[1], (MoveStep::Settings, StepState::Done));
        assert_eq!(computer.watch.record().unwrap().placement, Placement::Pc);
        assert!(!station.status().installed, "removed, its data kept");
        assert!(station.fs.path("/data/opt/duowave/gateway/.env").exists());
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 1, "restarts on the settings it took");
        assert_eq!(computer.watch.backups.list().len(), 1, "and keeps a copy of them");
    }

    fn station_server(gateway: Option<&str>, settings_home: SettingsHome) -> MoveRequest {
        MoveRequest {
            to: MoveTo::StationServer,
            address: "127.0.0.1".into(),
            gateway: gateway.and_then(crate::stations::connect::quasar_config::parse_gateway_host),
            settings_home,
            remove: false,
            replace_home: false,
            station: None,
            ear_of: None,
        }
    }

    fn away(station: Option<&str>) -> MoveRequest {
        MoveRequest {
            to: MoveTo::Away,
            address: "127.0.0.1".into(),
            gateway: None,
            settings_home: SettingsHome::Station,
            remove: false,
            replace_home: false,
            station: station.map(str::to_string),
            ear_of: None,
        }
    }

    fn mounted(station: &Station) -> bool {
        let config = station.fs.path("/system/vendor/quasar/quasar.cfg");
        std::fs::read_to_string(station.fs.path("/proc/mounts"))
            .unwrap_or_default()
            .contains(&format!(" {} ", config.display()))
    }

    /// «Убрать из дома» on a station with a gateway of its own: DuoWave off it by uninstall.sh, the voice back with
    /// Yandex, a reboot, and the home forgets it — its placement, its key, its record.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh; Windows has no sh
    #[tokio::test]
    async fn away_takes_a_stations_own_gateway_off_it_and_the_home_forgets_it() {
        let (computer, station) = setup().await;
        let onto = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Station), None).unwrap();
        assert_eq!(finished(&computer.moves, &onto.id).await.status, MoveStatus::Done);
        let key = computer.watch.record().unwrap().home_key_id.unwrap();
        let reboots = station.system.reboots.load(Ordering::Relaxed);

        let job = computer.moves.start(away(Some("dev1")), None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(
            states(&job),
            vec![
                (MoveStep::Check, StepState::Done),
                (MoveStep::Remove, StepState::Done),
                (MoveStep::Forget, StepState::Done)
            ]
        );
        let voice = station.fs.voice().unwrap();
        assert_eq!((voice.url.as_str(), voice.quic.as_str()), (YANDEX_URL, YANDEX_QUIC_URL));
        assert!(!mounted(&station) && !station.fs.path(DIR).exists(), "nothing of ours on the station");
        assert!(!station.status().installed);
        assert_eq!(station.system.reboots.load(Ordering::Relaxed), reboots + 1);
        assert!(computer.watch.record().is_none());
        let keys = computer.moves.deps.access.keys.list().unwrap();
        assert!(keys.iter().any(|entry| entry.id == key && entry.revoked), "its key revoked");
        assert_eq!(*computer.records.forgotten.lock().unwrap(), vec!["dev1".to_string()]);
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 0);
    }

    /// The same on an ear the connect wizard pointed here (live, 06.12: «Убрать» only kept it out, its voice still
    /// here): the voice back with Yandex, our copy and files gone, the link's gateway cleared, its key kept.
    #[cfg(unix)]
    #[tokio::test]
    async fn away_gives_an_ear_its_voice_back_and_takes_our_files_off_it() {
        let (computer, station) = setup().await;
        let shell = Shell(station.clone());
        let here = gateway_addresses(&GatewayHost { host: "192.0.2.10".into(), port: 7780 }, "/uni.ws");
        computer.moves.deliver(&shell).await.unwrap();
        computer.moves.run_ok(&shell, &switch_to(&here, false).unwrap(), None).await.unwrap();
        assert_eq!(station.fs.voice().unwrap(), here, "the ear dials this computer");
        let link = StationLink {
            fingerprint: "SHA256:station".into(),
            original: None,
            previous: None,
            gateway: Some(here.url.clone()),
            device: Some("dev1".into()),
            connected_at: Some(now_iso()),
        };
        computer.settings.set(&STATION_LINKS, &BTreeMap::from([("127.0.0.1".to_string(), link)]), None).unwrap();

        let job = computer.moves.start(away(None), None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        let voice = station.fs.voice().unwrap();
        assert_eq!((voice.url.as_str(), voice.quic.as_str()), (YANDEX_URL, YANDEX_QUIC_URL));
        assert!(!mounted(&station) && !station.fs.path(DIR).exists(), "nothing of ours on the station");
        assert_eq!(station.system.reboots.load(Ordering::Relaxed), 1);
        let links = computer.moves.links().unwrap();
        let kept = &links["127.0.0.1"];
        assert_eq!((kept.fingerprint.as_str(), &kept.gateway, &kept.connected_at), ("SHA256:station", &None, &None));
        assert_eq!(*computer.records.forgotten.lock().unwrap(), vec!["dev1".to_string()], "the record by its address");
    }

    /// A station that answers with another SSH key is not opened: nothing changes on it, the home keeps it.
    #[tokio::test]
    async fn away_changes_nothing_on_a_station_it_cannot_open() {
        let (computer, station) = setup().await;
        let link = StationLink {
            fingerprint: "SHA256:another".into(),
            original: None,
            previous: None,
            gateway: None,
            device: None,
            connected_at: None,
        };
        computer.settings.set(&STATION_LINKS, &BTreeMap::from([("127.0.0.1".to_string(), link)]), None).unwrap();
        let job = computer.moves.start(away(Some("dev1")), None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Failed);
        assert_eq!(
            states(&job),
            vec![
                (MoveStep::Check, StepState::Failed),
                (MoveStep::Remove, StepState::Pending),
                (MoveStep::Forget, StepState::Pending)
            ]
        );
        assert!(station.commands.lock().unwrap().is_empty());
        assert!(computer.records.forgotten.lock().unwrap().is_empty());
    }

    /// «Забыть без подключения»: a station given back by the emergency words, out of reach now — the home forgets it,
    /// nothing is tried on it (live 07.12: «unreachable», and no way to take it out of the home).
    #[tokio::test]
    async fn forget_takes_a_station_out_of_the_home_without_reaching_it() {
        let (computer, station) = setup().await;
        let link = StationLink {
            fingerprint: "SHA256:another".into(),
            original: None,
            previous: None,
            gateway: Some("ws://192.0.2.10:7780/uni.ws".into()),
            device: Some("dev1".into()),
            connected_at: Some(now_iso()),
        };
        computer.settings.set(&STATION_LINKS, &BTreeMap::from([("127.0.0.1".to_string(), link)]), None).unwrap();
        let mut request = away(Some("dev1"));
        request.to = MoveTo::Forget;
        let job = computer.moves.start(request, None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(states(&job), vec![(MoveStep::Forget, StepState::Done)]);
        assert!(station.commands.lock().unwrap().is_empty(), "nothing tried on the station");
        assert_eq!(*computer.records.forgotten.lock().unwrap(), vec!["dev1".to_string()]);
        let links = computer.moves.links().unwrap();
        assert_eq!((&links["127.0.0.1"].gateway, &links["127.0.0.1"].connected_at), (&None, &None));
    }

    fn shopping_list(db: &Db, list: &str) {
        crate::plugins::registry::set_enabled(db, SHOPPING, true, None, None).unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO plugin_kv (plugin_id, key, value, updated_at) VALUES (?2, 'list', ?1, 'then')
                 ON CONFLICT (plugin_id, key) DO UPDATE SET value = excluded.value",
                rusqlite::params![list, SHOPPING],
            )
        })
        .unwrap();
    }

    fn list_of(db: &Db) -> Option<String> {
        use rusqlite::OptionalExtension;
        db.with(|c| {
            c.query_row("SELECT value FROM plugin_kv WHERE plugin_id = ?1 AND key = 'list'", [SHOPPING], |row| {
                row.get(0)
            })
            .optional()
        })
        .unwrap()
    }

    /// The station's gateway answering the pair's GET of its package with this one, sealed: the computer's watch
    /// asks it there from now.
    async fn station_gives(computer: &Computer, bundle: &transfer::Bundle) {
        let sealed = transfer::seal(bundle, &computer.watch.peer_key().unwrap());
        let router = Router::new().route(
            "/api/v1/transfer",
            get(move || {
                let sealed = sealed.clone();
                async move { axum::Json(json!({ "message": sealed })) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut record = computer.watch.record().unwrap();
        record.port = port;
        computer.watch.set_record(Some(&record), None).unwrap();
    }

    /// Back to the computer: the station's voice comes to its /uni.ws after the reboot.
    async fn back_to_the_computer(computer: &Computer, station: &Station, settings_home: SettingsHome) -> MoveJob {
        let events = computer.events.clone();
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Pc,
                    address: "127.0.0.1".into(),
                    gateway: crate::stations::connect::quasar_config::parse_gateway_host("192.0.2.10:3000"),
                    settings_home,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        for _ in 0..200 {
            if station.fs.voice().unwrap().url == "ws://192.0.2.10:3000/uni.ws" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        events.emit(GatewayEvent::StationConnected { session_id: "s".into(), device_tag: "dev1".into() });
        finished(&computer.moves, &job.id).await
    }

    /// Live, 10.11: the computer speaks «mixed» and moved the gateway to the station as its server; the station spoke
    /// Alice's voice in «Шлюз», «Список покупок» was off there with its list on the computer, and its windows called it
    /// «Колонка». The move carries this computer's voice choice, the plugins' switches and data, and the station's name
    /// as this computer knows it; a move alone carries no voice.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn the_move_with_the_computer_as_its_server_carries_its_voice_its_plugins_and_the_stations_name() {
        let (computer, station) = setup_with(&[("TTS_OWN_URL", "http://127.0.0.1:9/v1")]).await;
        computer.moves.deps.settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        shopping_list(&computer.moves.deps.db, r#"["молоко"]"#);
        let job = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Station), None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        let received: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        assert_eq!(received.settings["tts_provider"], json!("mixed"), "the computer's voice, in «Шлюз» too");
        assert_eq!(received.settings["station_self"], json!({ "device": "dev1", "name": "Детская" }));
        let shopping = &received.plugins.as_ref().expect("the plugins' state")[SHOPPING];
        assert!(shopping.enabled);
        assert_eq!(shopping.kv.iter().map(|entry| entry.value.as_str()).collect::<Vec<_>>(), vec![r#"["молоко"]"#]);

        // Alone on the station: the computer gives it no voice — the station keeps its own choice.
        let (computer, station) = setup_with(&[("TTS_OWN_URL", "http://127.0.0.1:9/v1")]).await;
        computer.moves.deps.settings.set(&VOICE_PROVIDER, &"mixed".to_string(), None).unwrap();
        let alone =
            MoveRequest { to: MoveTo::Station, ..station_server(Some("192.0.2.10:3000"), SettingsHome::Station) };
        let job = computer.moves.start(alone, None).unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        let received: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        assert!(!received.settings.contains_key("tts_provider"));
        assert!(received.plugins.is_some(), "the plugins go along all the same");
    }

    /// Item 43: a character chosen on the computer before the station was set up — from an own source (an
    /// invitation's demo) — stands at the centre after the move: the own source joins the station's, the package is
    /// installed there from the computer's archive (its hash checked), its registry row keeps the feed, and the choice
    /// travels with the settings. A character that does not fit the room the program left stays here and the move says
    /// so.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn the_move_carries_the_characters_from_an_own_source_and_says_what_did_not_fit() {
        use crate::plugins::install::tests::{archive, character_manifest, expected, noise, vgp, Item};
        let data = tempfile::tempdir().unwrap();
        let (computer, station) = setup_with(&[("DATA_DIR", &data.path().to_string_lossy())]).await;
        let deps = &computer.moves.deps;
        let (root, catalog) = (deps.config.plugins.packages_dir.clone(), deps.config.plugins.catalog_dir.clone());
        let feed = "https://demo.example/invite/catalog.json";
        std::fs::create_dir_all(&catalog).unwrap();
        std::fs::write(
            catalog.join("sources.json"),
            json!([{ "url": feed, "addedAt": "2026-11-18T10:00:00Z" }]).to_string(),
        )
        .unwrap();
        let arthur = vgp(&character_manifest("arthur", "1.2.0"));
        let mut sha = String::new();
        crate::plugins::install::install_archive(&root, &arthur, expected("arthur", "1.2.0", &arthur, &mut sha))
            .unwrap();
        crate::plugins::registry::set_installed(&deps.db, "arthur", "catalog", false, None).unwrap();
        crate::plugins::registry::set_feed(&deps.db, "arthur", feed).unwrap();
        let mut manifest = character_manifest("big", "1.0.0");
        manifest["title"] = json!("Большой");
        let text = manifest.to_string();
        let sample = noise(2 * 1024 * 1024, 7);
        let big = archive(&[
            Item::File("manifest.json", text.as_bytes()),
            Item::Dir("assets/"),
            Item::File("assets/voice.ogg", &sample),
        ]);
        let mut sha = String::new();
        crate::plugins::install::install_archive(&root, &big, expected("big", "1.0.0", &big, &mut sha)).unwrap();
        crate::plugins::registry::set_installed(&deps.db, "big", "catalog", true, None).unwrap();
        let persona = crate::settings::definitions::Persona {
            preset_id: Some("arthur:arthur".into()),
            text: "Ты — Артур, дворецкий.".into(),
            ..Default::default()
        };
        deps.settings.set(&crate::settings::definitions::PERSONA, &persona, None).unwrap();
        // Room for one megabyte of packages besides the program, its data and the floor.
        let free = DATA_KB + crate::updates::install::STATION_FLOOR_KB + 1024;
        std::fs::write(station.fs.path("/data/free-kb"), free.to_string()).unwrap();

        let job = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Station), None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert!(
            job.note.as_deref().is_some_and(|note| note.contains("«Большой» на колонку не поместился")),
            "what stayed behind is said: {:?}",
            job.note
        );
        let received: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        let carried = received.carried.clone().expect("the computer's characters and sources");
        assert_eq!(carried.sources, vec![json!({ "url": feed, "addedAt": "2026-11-18T10:00:00Z" })]);
        assert_eq!(carried.packages.iter().map(|package| package.id.as_str()).collect::<Vec<_>>(), vec!["arthur"]);
        assert_eq!(received.settings["dialog_persona"]["presetId"], json!("arthur:arthur"), "the choice travels");

        // The station's gateway at its first start: the package and the source are there before anything reads them.
        let there = tempfile::tempdir().unwrap();
        let (station_root, station_catalog) = (there.path().join("packages"), there.path().join("packages-catalog"));
        let station_db = Db::memory();
        let state = there.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(transfer::incoming_file(&state), serde_json::to_vec(&received).unwrap()).unwrap();
        assert_eq!(transfer::take_carried(&state, &station_root, &station_catalog, &station_db), 1);
        assert!(station_root.join("arthur").join("1.2.0").join("manifest.json").is_file());
        let row = crate::plugins::registry::choices(&station_db).remove("arthur").expect("its registry row");
        assert_eq!((row.source.as_str(), row.feed.as_deref()), ("catalog", Some(feed)));
        let sources: Value =
            serde_json::from_str(&std::fs::read_to_string(station_catalog.join("sources.json")).unwrap()).unwrap();
        assert_eq!(sources[0]["url"], json!(feed));
        assert_eq!(transfer::take_carried(&state, &station_root, &station_catalog, &station_db), 0, "installed once");

        // A forged archive is refused: nothing of it on the station.
        let mut forged = received.clone();
        let package = &mut forged.carried.as_mut().unwrap().packages[0];
        package.id = "rick".into();
        std::fs::write(transfer::incoming_file(&state), serde_json::to_vec(&forged).unwrap()).unwrap();
        assert_eq!(transfer::take_carried(&state, &station_root, &station_catalog, &station_db), 0);
        assert!(!station_root.join("rick").exists());
    }

    /// Live, 10.11 (and 08.11): the move back revoked the station's key to its home server and the station's settings
    /// applied at the restart brought it back; the station's plugins' data stayed on it. The move back takes the
    /// plugins' state with the settings, and the key stays revoked.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn the_move_back_brings_the_plugins_data_and_the_revoked_home_key_stays_revoked() {
        let (computer, station) = setup().await;
        let job = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Station), None).unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        let home_key = computer.watch.record().unwrap().home_key_id.expect("a key for its home server");
        // The station's package: what it was sent, the key alive in it, and its list grown there.
        let mut theirs: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        let station_db = Db::memory();
        shopping_list(&station_db, r#"["молоко","хлеб"]"#);
        theirs.plugins = Some(transfer::plugins(&station_db).unwrap());
        assert!(theirs.tables["api_keys"]
            .iter()
            .any(|row| row["id"] == json!(home_key) && row["revoked_at"].is_null()));
        station_gives(&computer, &theirs).await;

        let job = back_to_the_computer(&computer, &station, SettingsHome::Station).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 1);
        let deps = &computer.moves.deps;
        let revoked = |db: &Db| -> Option<String> {
            db.with(|c| c.query_row("SELECT revoked_at FROM api_keys WHERE id = ?1", [&home_key], |row| row.get(0)))
                .unwrap()
        };
        assert!(revoked(&deps.db).is_some(), "the move back revokes it");
        // The restart: the package applied, the key as revoked as before it.
        let state = deps.config.skills.state_dir.clone().unwrap();
        let imported = transfer::apply_incoming(&state, &deps.db, &deps.secrets, false, None).unwrap();
        assert!(imported.plugins >= 1);
        assert!(revoked(&deps.db).is_some(), "not brought back to life by the station's settings");
        assert_eq!(list_of(&deps.db).as_deref(), Some(r#"["молоко","хлеб"]"#), "the station's list, here now");
        // The copy of the station's settings kept here is the settings': its restore leaves the plugins be.
        assert_eq!(computer.watch.backups.list().len(), 1);
        // The hub there is off, at its next boots too: two hubs of one home would ring the same timers.
        assert!(station.fs.path(&format!("{DIR}/disabled")).exists());
        // Moved there once more, it is on again.
        let mut again = station_server(Some("192.0.2.10:3000"), SettingsHome::Station);
        again.replace_home = true;
        let job = computer.moves.start(again, None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert!(!station.fs.path(&format!("{DIR}/disabled")).exists());
    }

    /// 31.12: a move back that failed after it had taken the station's settings left them for this computer's next
    /// start: they would stand in the place of its own settings and access keys with the hub still at the station.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn a_move_back_that_failed_leaves_nothing_for_the_next_start() {
        let (computer, station) = setup().await;
        let job = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Station), None).unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        let theirs: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        station_gives(&computer, &theirs).await;
        std::fs::write(station.fs.path("/data/no-stop"), "").unwrap();

        let state = computer.moves.deps.config.skills.state_dir.clone().unwrap();
        let left = || -> Vec<String> {
            let names = std::fs::read_dir(&state).unwrap().map(|entry| entry.unwrap().file_name());
            names.map(|name| name.to_string_lossy().into_owned()).filter(|name| name.contains("incoming")).collect()
        };
        let job = back_to_the_computer(&computer, &station, SettingsHome::Station).await;
        assert_eq!(job.status, MoveStatus::Failed);
        assert_eq!(states(&job).last(), Some(&(MoveStep::Stop, StepState::Failed)));
        assert_eq!(left(), Vec::<String>::new(), "the hub is at the station still");
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 0);
        assert_ne!(computer.watch.record().unwrap().placement, Placement::Pc);

        // Tried again, it comes back with its settings.
        std::fs::remove_file(station.fs.path("/data/no-stop")).unwrap();
        let job = back_to_the_computer(&computer, &station, SettingsHome::Station).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(left(), ["incoming-settings.json"]);
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 1);
        assert_eq!(computer.watch.record().unwrap().placement, Placement::Pc);
    }

    /// The settings live on the computer: the move back takes the plugins' state alone, for the restart.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn with_the_settings_on_the_computer_the_move_back_takes_the_plugins_alone() {
        let (computer, station) = setup().await;
        let job = computer.moves.start(station_server(Some("192.0.2.10:3000"), SettingsHome::Pc), None).unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        let mut theirs: transfer::Bundle =
            serde_json::from_str(&station.received.lock().unwrap().clone().unwrap()).unwrap();
        let station_db = Db::memory();
        shopping_list(&station_db, r#"["хлеб"]"#);
        theirs.plugins = Some(transfer::plugins(&station_db).unwrap());
        station_gives(&computer, &theirs).await;
        let mut record = computer.watch.record().unwrap();
        record.settings_home = SettingsHome::Pc;
        computer.watch.set_record(Some(&record), None).unwrap();

        let job = back_to_the_computer(&computer, &station, SettingsHome::Pc).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert_eq!(states(&job)[1], (MoveStep::Settings, StepState::Done));
        let state = computer.moves.deps.config.skills.state_dir.clone().unwrap();
        assert!(!transfer::incoming_file(&state).exists(), "the settings are the computer's own");
        assert!(transfer::incoming_plugins_file(&state).exists());
        assert_eq!(computer.restarts.load(Ordering::Relaxed), 1);
        let deps = &computer.moves.deps;
        assert!(transfer::apply_incoming(&state, &deps.db, &deps.secrets, false, None).is_none());
        assert_eq!(list_of(&deps.db).as_deref(), Some(r#"["хлеб"]"#));
    }

    #[tokio::test]
    async fn refuses_a_second_move_and_a_station_that_is_not_aarch64_changes_nothing() {
        let (computer, station) = setup().await;
        std::fs::write(station.fs.path("/data/not-aarch64"), "").unwrap();
        // A computer address is needed to be its server.
        let error = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::StationServer,
                    address: "127.0.0.1".into(),
                    gateway: None,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap_err();
        assert_eq!(error.status.as_u16(), 400);
        let request = MoveRequest {
            to: MoveTo::Station,
            address: "127.0.0.1".into(),
            gateway: None,
            settings_home: SettingsHome::Station,
            remove: false,
            replace_home: false,
            station: None,
            ear_of: None,
        };
        let first = computer.moves.start(request.clone(), None).unwrap();
        assert_eq!(computer.moves.start(request, None).unwrap_err().status.as_u16(), 409);
        let first = finished(&computer.moves, &first.id).await;
        assert_eq!(first.status, MoveStatus::Failed);
        assert!(first.error.as_deref().unwrap_or_default().contains("aarch64"), "{:?}", first.error);
        assert_eq!(states(&first)[0], (MoveStep::Check, StepState::Failed));
        assert_eq!(station.fs.voice().unwrap().url, YANDEX_URL, "nothing changed");
        assert!(!station.fs.path(BIN).exists() && !station.fs.path("/data/opt/duowave/restore.sh").exists());
        assert!(computer.watch.record().is_none());
        let _ = Target::Yandex;
    }

    fn onto_station(replace_home: bool) -> MoveRequest {
        MoveRequest {
            to: MoveTo::Station,
            address: "127.0.0.1".into(),
            gateway: None,
            settings_home: SettingsHome::Station,
            remove: false,
            replace_home,
            ear_of: None,
            station: None,
        }
    }

    /// Stage 5 of docs/plans/home-setup-flow.md: a second station without DuoWave becomes the centre's ear in one go —
    /// DuoWave put there over SSH, no settings of this computer sent, the centre's address and key handed to it, its
    /// voice to its own gateway. Without a centre to join, the move is refused before it starts.
    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh; Windows has no sh
    #[tokio::test]
    async fn a_second_station_becomes_the_centres_ear_without_this_computers_settings() {
        let (computer, station) = setup().await;
        let mut request = onto_station(false);
        request.to = MoveTo::Ear;
        let refused = computer.moves.start(request.clone(), None).unwrap_err();
        assert_eq!(refused.status.as_u16(), 409, "{}", refused.message);

        request.ear_of = Some(EarTarget {
            address: "192.0.2.7".into(),
            port: 8790,
            key: "the-centres-pair-key-0123456789".into(),
            name: Some("Кухня".into()),
        });
        let job = computer.moves.start(request, None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(job.status, MoveStatus::Done, "{:?}", job.error);
        assert!(station.received.lock().unwrap().is_none(), "no settings of this computer went there");
        let ears = station.ears.lock().unwrap().clone();
        assert_eq!(ears.len(), 1, "{ears:?}");
        assert_eq!(
            (ears[0]["address"].as_str(), ears[0]["key"].as_str()),
            (Some("192.0.2.7"), Some("the-centres-pair-key-0123456789"))
        );
        assert!(station.fs.status(&station.system).local, "its voice to its own gateway, the ear");
        assert_eq!(computer.watch.record().map(|record| record.placement), Some(Placement::Station));
    }

    /// Stage 0 of docs/plans/home-setup-flow.md: «Это новый дом» moved this computer's home over a station's own — its
    /// people, characters and settings gone (test 21.11). A station whose gateway keeps another home with people, or
    /// whose gateway is there and silent, now stops the move at the check: nothing sent, nothing pointed, the panel
    /// told by `homeOnStation`. «Заменить дом на колонке» moves as before.
    #[cfg(unix)] // the replacing move runs the station's own voice.sh under sh; Windows has no sh
    #[tokio::test]
    async fn a_station_with_a_home_of_its_own_refuses_the_move_unless_asked_to_replace_it() {
        let (computer, station) = setup().await;
        // DuoWave there already, as a terminal install leaves it: its own home, people in it, no record here.
        let first = computer.moves.start(onto_station(false), None).unwrap();
        assert_eq!(finished(&computer.moves, &first.id).await.status, MoveStatus::Done, "a station without DuoWave");
        computer.watch.set_record(None, None).unwrap();
        *station.home.lock().unwrap() = Some("the-stations-own-home".into());
        station.people.store(true, Ordering::Relaxed);
        *station.received.lock().unwrap() = None;
        let commands = station.commands.lock().unwrap().len();

        let refused = computer.moves.start(onto_station(false), None).unwrap();
        let refused = finished(&computer.moves, &refused.id).await;
        assert_eq!((refused.status, refused.code.as_deref()), (MoveStatus::Failed, Some("homeOnStation")));
        assert!(
            refused.error.as_deref().unwrap_or_default().contains("Заменить дом на колонке"),
            "{:?}",
            refused.error
        );
        assert_eq!(states(&refused)[0], (MoveStep::Check, StepState::Failed));
        let sent: Vec<String> = station.commands.lock().unwrap()[commands..].to_vec();
        assert!(
            !sent.iter().any(|command| command.contains("receive-settings") || command.contains(" point ")),
            "nothing sent or pointed: {sent:?}"
        );
        assert!(station.received.lock().unwrap().is_none() && computer.watch.record().is_none());

        // Its gateway there and silent: whether it keeps a home cannot be told — refused the same way.
        station.started.store(false, Ordering::Relaxed);
        let silent = computer.moves.start(onto_station(false), None).unwrap();
        let silent = finished(&computer.moves, &silent.id).await;
        assert_eq!((silent.status, silent.code.as_deref()), (MoveStatus::Failed, Some("homeOnStation")));
        assert!(silent.error.as_deref().unwrap_or_default().contains("не отвечает"), "{:?}", silent.error);
        station.started.store(true, Ordering::Relaxed);

        let replaced = computer.moves.start(onto_station(true), None).unwrap();
        let replaced = finished(&computer.moves, &replaced.id).await;
        assert_eq!((replaced.status, replaced.code), (MoveStatus::Done, None), "{:?}", replaced.error);
        assert!(station.received.lock().unwrap().is_some(), "this computer's home went there");
    }

    /// 29.12.2026: an update was cut, the speaker's home stayed on its disk without a program, and the program is what
    /// the look at the station asked — the move took such a station for an empty one and would have covered its home.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_home_whose_program_is_gone_is_never_covered_unasked() {
        let (computer, station) = setup().await;
        let first = computer.moves.start(onto_station(false), None).unwrap();
        assert_eq!(finished(&computer.moves, &first.id).await.status, MoveStatus::Done);
        let database = station.fs.path(&format!("{DATA}/state/duowave.sqlite"));
        std::fs::create_dir_all(database.parent().unwrap()).unwrap();
        std::fs::write(&database, "the home").unwrap();
        std::fs::remove_file(station.fs.path(BIN)).unwrap();
        let half = station.fs.path(&format!("{BIN}.new"));
        std::fs::write(&half, vec![0u8; 5_000_000]).unwrap();
        station.started.store(false, Ordering::Relaxed);
        *station.received.lock().unwrap() = None;

        // Moved there from here before: the household lived on there since. Its window puts the program back.
        let refused = computer.moves.start(onto_station(false), None).unwrap();
        let refused = finished(&computer.moves, &refused.id).await;
        assert_eq!((refused.status, refused.code.as_deref()), (MoveStatus::Failed, Some("homeOnStation")));
        assert!(refused.error.as_deref().unwrap_or_default().contains("Попробовать снова"), "{:?}", refused.error);
        // Not known here: the install on the station itself does.
        computer.watch.set_record(None, None).unwrap();
        let refused = computer.moves.start(onto_station(false), None).unwrap();
        let refused = finished(&computer.moves, &refused.id).await;
        assert_eq!((refused.status, refused.code.as_deref()), (MoveStatus::Failed, Some("homeOnStation")));
        assert!(refused.error.as_deref().unwrap_or_default().contains(INSTALL_THERE), "{:?}", refused.error);
        assert!(half.exists() && !station.fs.path(BIN).exists() && station.received.lock().unwrap().is_none());

        // Asked to replace it: what the update left gives its room, and goes before the program comes.
        std::fs::write(station.fs.path("/data/free-kb"), "6000").unwrap();
        let replaced = computer.moves.start(onto_station(true), None).unwrap();
        let replaced = finished(&computer.moves, &replaced.id).await;
        assert_eq!(replaced.status, MoveStatus::Done, "{:?}", replaced.error);
        assert!(station.fs.path(BIN).exists() && !half.exists());
        assert!(station.received.lock().unwrap().is_some(), "this computer's home went there");
    }

    /// The home this computer moved onto the station is its own: the same home's id there, or the record of the move
    /// for a gateway from before the home's id — a move again goes on without asking; so does a station whose gateway
    /// has nobody in it.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_computers_own_home_on_the_station_and_an_empty_one_move_again_without_asking() {
        let (computer, station) = setup().await;
        let first = computer.moves.start(onto_station(false), None).unwrap();
        assert_eq!(finished(&computer.moves, &first.id).await.status, MoveStatus::Done);
        station.people.store(true, Ordering::Relaxed);
        // A gateway from before the home's id, moved there from here: the record says it is this home.
        let again = computer.moves.start(onto_station(false), None).unwrap();
        assert_eq!(finished(&computer.moves, &again.id).await.status, MoveStatus::Done, "the record");

        computer.watch.set_record(None, None).unwrap();
        let ours = crate::settings::definitions::HomeIdentity { id: "this-home".into(), name: None };
        computer.settings.set(&HOME_IDENTITY, &ours, None).unwrap();
        *station.home.lock().unwrap() = Some("this-home".into());
        let same = computer.moves.start(onto_station(false), None).unwrap();
        let same = finished(&computer.moves, &same.id).await;
        assert_eq!(same.status, MoveStatus::Done, "the same home's id: {:?}", same.error);

        computer.watch.set_record(None, None).unwrap();
        *station.home.lock().unwrap() = Some("a-home-nobody-is-in".into());
        station.people.store(false, Ordering::Relaxed);
        let empty = computer.moves.start(onto_station(false), None).unwrap();
        let empty = finished(&computer.moves, &empty.id).await;
        assert_eq!(empty.status, MoveStatus::Done, "nobody there: {:?}", empty.error);
    }

    /// Live 16.11: 26 MB free in /data and an earlier move's 23 MB program in place — the move refused it as «нужно
    /// 33 МБ», though the program it replaces gives its room back. It counts now; without one, short room still refuses.
    #[tokio::test]
    async fn counts_the_program_it_replaces_as_room() {
        let request = MoveRequest {
            to: MoveTo::Station,
            address: "127.0.0.1".into(),
            gateway: None,
            settings_home: SettingsHome::Station,
            remove: false,
            replace_home: false,
            station: None,
            ear_of: None,
        };
        let (computer, station) = setup().await;
        std::fs::write(station.fs.path("/data/free-kb"), "6000").unwrap();
        let short = computer.moves.start(request.clone(), None).unwrap();
        let short = finished(&computer.moves, &short.id).await;
        assert_eq!(short.status, MoveStatus::Failed);
        assert!(short.error.as_deref().unwrap_or_default().contains("свободно 5 МБ"), "{:?}", short.error);
        assert_eq!(station.fs.voice().unwrap().url, YANDEX_URL, "nothing changed");

        // An old program of 5 MB in place: 6 MB free and 5 MB coming back are room enough.
        std::fs::create_dir_all(station.fs.path(&format!("{DIR}/bin"))).unwrap();
        std::fs::write(station.fs.path(BIN), vec![0u8; 5_000_000]).unwrap();
        let job = computer.moves.start(request, None).unwrap();
        let job = finished(&computer.moves, &job.id).await;
        assert_eq!(states(&job)[0], (MoveStep::Check, StepState::Done), "{:?}", job.error);
    }

    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn tells_what_happened_by_the_shell_when_the_program_is_the_broken_part_and_tries_again() {
        let (computer, station) = setup().await;
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Station,
                    address: "127.0.0.1".into(),
                    gateway: None,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        // The safety net acted: the gateway off, the station at its previous address, the program broken.
        std::fs::write(station.fs.path(&format!("{DIR}/disabled")), "").unwrap();
        std::fs::write(station.fs.path(&format!("{DIR}/safety-fired")), "previous-address 1793991442\n").unwrap();
        station.fs.point(&crate::placement::station_fs::Target::Previous, false, &station.system).unwrap();
        station.started.store(false, Ordering::Relaxed);
        std::fs::write(station.fs.path(BIN), "#!/bin/sh\nexit 1\n").unwrap();
        let seen = computer.moves.inspect("127.0.0.1").await.unwrap();
        assert_eq!(
            (seen["installed"].as_bool(), seen["disabled"].as_bool(), seen["local"].as_bool()),
            (Some(true), Some(true), Some(false))
        );
        assert_eq!(seen["fired"], "DuoWave не поднимался — колонка вернулась к прежнему адресу");
        assert!(seen["log"].as_str().unwrap().contains("safety net"));

        // «Попробовать снова»: the mark goes by the shell, the service starts, the voice comes back to the gateway.
        computer.moves.retry("127.0.0.1").await.unwrap();
        assert!(!station.fs.path(&format!("{DIR}/disabled")).exists());
        assert!(station.status().local);
    }

    #[cfg(unix)] // the pretend station runs the station's own voice.sh under sh (station half of the move); Windows has no sh
    #[tokio::test]
    async fn a_program_the_power_cut_took_goes_back_with_the_retry() {
        let (computer, station) = setup().await;
        let job = computer
            .moves
            .start(
                MoveRequest {
                    to: MoveTo::Station,
                    address: "127.0.0.1".into(),
                    gateway: None,
                    settings_home: SettingsHome::Station,
                    remove: false,
                    replace_home: false,
                    station: None,
                    ear_of: None,
                },
                None,
            )
            .unwrap();
        assert_eq!(finished(&computer.moves, &job.id).await.status, MoveStatus::Done);
        let installed = std::fs::read(station.fs.path(BIN)).unwrap();
        // The power went in the seconds an update put the new version in the old one's place: no program on the
        // disk; at boot the voice went where it went before the gateway.
        std::fs::remove_file(station.fs.path(BIN)).unwrap();
        station.fs.point(&crate::placement::station_fs::Target::Previous, false, &station.system).unwrap();
        station.started.store(false, Ordering::Relaxed);
        let seen = computer.moves.inspect("127.0.0.1").await.unwrap();
        assert_eq!(seen["programMissing"], true);

        computer.moves.retry("127.0.0.1").await.unwrap();
        assert_eq!(std::fs::read(station.fs.path(BIN)).unwrap(), installed, "the computer's build is back");
        assert!(station.started.load(Ordering::Relaxed));
        assert!(station.status().local);
        let seen = computer.moves.inspect("127.0.0.1").await.unwrap();
        assert_eq!(seen["programMissing"], false);
    }
}
