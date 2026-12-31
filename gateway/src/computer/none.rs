//! The computer's floor in the station's build: none. The same names as computer/mod.rs — the gateway calls them the
//! same way in both builds —, nothing behind them: the floors' own modules in place of the computer's merged ones, the
//! steps of `App::build` that make nothing, the answers the station's build gave before (docs/plans/modular-gateway.md,
//! step 9).

use std::sync::Arc;

use axum::Router;
use tokio::net::TcpListener;

pub use duowave_apps::{capabilities, mcp};
pub use duowave_base::{platform, settings};
pub use duowave_brain::characters;
pub use duowave_home::{helpers, home, home_server, placement};
pub use duowave_voice::{models, speech, voice_lab};
pub use duowave_yandex_station::stations;

use crate::access::AccessService;
use crate::app::App;
use crate::config::Config;
use crate::connectors::settings::ConnectorSettings;
use crate::core::identity::home::Identity;
use crate::dialog::brain::BrainService;
use crate::operations::station_watch::{StationWatch, TelegramSender};
use crate::platform::http::Provides;
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::skills::{CallsLinks, SkillsService};
use crate::speech::VoiceService;
use crate::stations::StationsService;
use crate::storage::Db;
use crate::updates::UpdatesService;

#[cfg(test)]
#[path = "none_tests/mod.rs"]
mod tests;

/// Nothing to say: the computer's floor is not in this program.
pub fn install() {}

/// No boxes: the station has no agent on it.
pub fn box_hosts() -> Vec<(String, String)> {
    Vec::new()
}

/// No addresses to add: the station's own are in the home network, which an agent's card never takes from anyway
/// (mcp/agent_media.rs).
pub fn own_addresses() -> Vec<std::net::IpAddr> {
    Vec::new()
}

/// No adapters listed: the station's build has no «Сети дома» offers (src/panel/networks.rs).
pub fn own_networks() -> Vec<crate::operations::networks::OwnAddress> {
    Vec::new()
}

/// The station is no container.
pub fn in_container() -> bool {
    false
}

/// The computer's services: none. The devices' door of a station hub (helpers/dial_in.rs) stands here as the computer's
/// does, with its own port (helpers/device_port.rs).
pub struct Computer {
    pub dial: Arc<helpers::dial_in::DialIn>,
    port: helpers::device_port::DevicePort,
}

/// What each step of `App::build` takes of the gateway's base.
pub struct Base<'a> {
    pub config: &'a Arc<Config>,
    pub db: &'a Arc<Db>,
    pub settings: &'a Arc<SettingsService>,
    pub secrets: &'a Arc<SecretsService>,
    pub events: &'a crate::core::events::EventBus,
}

/// The steps of `App::build` that make the computer's services: here only the devices' door.
#[derive(Default)]
pub struct Building {
    dial: Option<Arc<helpers::dial_in::DialIn>>,
    port: helpers::device_port::DevicePort,
}

impl Building {
    pub fn new() -> Building {
        Building::default()
    }

    /// The door of the devices that dial this hub: a phone at home.
    pub fn link(&mut self, base: &Base<'_>) {
        let (secrets, settings) = (base.secrets.clone(), base.settings.clone());
        let dial = helpers::dial_in::DialIn::new(secrets, settings, self.port.listens());
        self.dial = Some(Arc::new(dial.at_home_only()));
    }

    pub fn heavy(
        &mut self,
        _base: &Base<'_>,
        _profile: crate::core::build::Profile,
        _identity: &Arc<Identity>,
        _voice: &Arc<VoiceService>,
        _helpers: &Arc<crate::helpers::Helpers>,
        _brain: &Arc<BrainService>,
    ) {
    }

    pub fn stations(
        &mut self,
        _base: &Base<'_>,
        _access: &Arc<AccessService>,
        _stations: &Arc<StationsService>,
        _updates: &Arc<UpdatesService>,
        _placement: &Arc<crate::placement::PlacementService>,
    ) {
    }

    /// The station's build has no shop: only the stored provider comes back.
    pub fn models(&mut self, base: &Base<'_>, voice: &Arc<VoiceService>) {
        voice.restore_from_settings(base.settings, None);
    }

    /// No calls: the skills' calls are none.
    pub fn calls(
        &mut self,
        _base: &Base<'_>,
        _stations: &Arc<StationsService>,
        _connector_settings: &Arc<ConnectorSettings>,
    ) -> CallsLinks {
        CallsLinks::none()
    }

    pub fn skills(&self, _skills: &SkillsService) {}

    pub fn voices(&self, _voices: &crate::capabilities::voices::Voices, _secrets: &Arc<SecretsService>) {}

    pub fn works(
        &mut self,
        _base: &Base<'_>,
        _folder_executor: &Arc<crate::talk::folder::FolderExecutor>,
        _plugins: &Arc<crate::plugins::PluginHost>,
        _helpers: &Arc<crate::helpers::Helpers>,
        _systems: &Arc<crate::talk::systems::Systems>,
        _mcp: Arc<dyn crate::talk::system::McpCaller>,
    ) {
    }

    /// No agents of the computer build on the station.
    pub fn bench(&self, _workshop: &crate::plugins::workshop::talk_work::WorkshopExecutor) {}

    /// No works in folders on the station: the door has no one to stand before.
    pub fn works_door(&self, _door: crate::talk::folder::WorkerDoor) {}

    pub fn characters(
        &self,
        _characters: &Arc<crate::characters::CharactersService>,
        _settings: &Arc<SettingsService>,
        _voice: &VoiceService,
    ) {
    }

    /// The station's own gateway changes its own files (`App::build` says so itself); no way over SSH.
    #[cfg(feature = "yandex-station")]
    pub fn rescue(&self) -> Option<Arc<dyn crate::gateway::uniproxy::rescue::StationRescue>> {
        None
    }

    /// The station's build has no bot to alert through.
    pub fn telegram(&self) -> Option<Arc<dyn TelegramSender>> {
        None
    }

    pub fn station_watch(
        &self,
        _station_watch: &Arc<StationWatch>,
        _settings: &Arc<SettingsService>,
        _skills: &SkillsService,
    ) {
    }

    pub fn publishers(&self, _publishers: &crate::capabilities::publish::Publishers) {}

    /// No built-in agent: the station runs no machine.
    pub fn own_agent(
        &mut self,
        _base: &Base<'_>,
        _access: &Arc<AccessService>,
        _links: &Arc<crate::mcp::agent_link::AgentLinks>,
    ) {
    }

    pub fn done(self, _events: &crate::core::events::EventBus) -> Computer {
        Computer { dial: self.dial.expect("the devices' door is made in `link`"), port: self.port }
    }
}

impl Computer {
    /// No agent's machine on the station.
    pub fn agent_machine(&self, _peer: std::net::IpAddr) -> bool {
        false
    }

    /// The home asks no computer here.
    pub fn home(&self) -> Option<Arc<dyn home::computer::ComputerHome>> {
        None
    }

    /// No calls for a connector's change to end.
    pub fn calls_sheet(&self) -> Option<Arc<dyn crate::connectors::controller::CallsSheet>> {
        None
    }

    /// No bot of its own.
    pub fn own_bot(&self) -> crate::helpers::OwnBot {
        Arc::new(|| false)
    }

    /// Its models are at the computers that help it.
    pub fn own_models(&self) -> Option<Arc<dyn crate::helpers::choices::OwnModels>> {
        None
    }

    /// Stations do not announce: their RAM and space are tight, and they are found as before.
    pub fn announce(&self, _app: &App) {}

    pub fn before_helpers(&self) {}

    /// A station has no engines of its own to choose between: its chain and its «Голос» place the cloud's parts.
    pub async fn subscription(&self, _app: &App) {}

    /// Nor to take a part back to.
    pub fn subscription_over(&self, _app: &App) {}

    /// A station keeps no model or voice of its own to wake.
    pub fn cloud_moved(&self, _app: &App) {}

    pub fn after_helpers(&self, _app: &App) {}

    pub fn clean(&self) {}

    pub async fn start(&self) -> anyhow::Result<()> {
        Ok(())
    }

    pub async fn goodbye(&self) {}

    pub fn persist(&self) {}

    pub fn stop_works(&self) {}

    pub async fn shutdown(&self) {}

    pub fn before_shutdown(&self) {}

    /// No link's port.
    pub fn link_port(&self) -> Option<u16> {
        None
    }

    pub fn listening(&self, _port: u16) {}
}

/// The devices' door takes the helpers' list it keeps them in, and who this hub is.
pub fn attach(app: &Arc<App>) {
    let parts = helpers::dial_in::DialParts { helpers: app.helpers.clone(), identity: app.identity.clone() };
    app.pc.dial.attach(parts);
}

/// No routes of a computer's: the station's build has no /calls. The call in the panel asks for the computer's talk
/// session (docs/plans/simpler-hub.md, stage 1): here there is none, and the panel runs its own call.
pub fn routes(routes: Router<Arc<App>>) -> Router<Arc<App>> {
    use axum::routing::post;
    routes
        .route("/api/v1/talk/voice/session", post(no_ear).put(no_ear).delete(no_ear))
        .route("/api/v1/helpers/dial", axum::routing::get(helpers::dial_in::view))
        .route("/api/v1/helpers/dial/key", post(helpers::dial_in::arm).delete(helpers::dial_in::disarm))
}

/// No voice channel of its own: the station hears a room through its sessions, and a phone's talk has a channel apart.
pub fn own_channel(_app: &App) -> Option<Arc<crate::channel::VoiceChannel>> {
    None
}

/// No screen here to keep quiet: every work's notice is said.
pub fn says_work(_app: &Arc<App>) -> Arc<dyn Fn(&str) -> bool + Send + Sync> {
    Arc::new(|_| true)
}

/// No model that reads the pauses: they are judged by their length.
pub fn turn_model(_app: &App) -> Option<crate::channel::TurnModel> {
    None
}

/// No model of the voices: a phone's words over an answer are not told from another person's.
pub fn voice_model() -> Option<crate::channel::VoiceModel> {
    None
}

/// No facts of a computer's: the station's `GET /api/v1/machine` says only what it is and where the hub is.
pub async fn machine(_app: &App) -> Option<serde_json::Value> {
    None
}

/// The computer's ear is not in this build: the same answer as a computer's gateway without its app.
async fn no_ear(caller: crate::platform::http::Caller) -> crate::platform::http::ApiResult<()> {
    caller.permitted(crate::core::identity::permissions::STATION_VIEW)?;
    Err(crate::platform::http::ApiError::conflict(crate::tr!(devices::this_gateway_has)))
}

pub fn outermost(routes: Router, _app: &Arc<App>) -> Router {
    routes
}

/// The devices' port: the station helps no home over the link, but a phone at home calls it there.
pub struct LinkPort(Option<helpers::link_port::LinkListener>);

pub async fn bind_link(app: &Arc<App>, listener: &TcpListener) -> LinkPort {
    LinkPort(app.pc.port.bind(&app.secrets, listener, app.config.app.link_port).await)
}

/// A station listens on the home network from its first start: no door to open later.
pub async fn serve_home_door(
    _app: Arc<App>,
    _router: axum::Router,
    _port: u16,
    _stop: tokio_util::sync::CancellationToken,
) {
}

/// The HTTP server, and beside it until `stop` the devices' port.
pub async fn serve_with(
    app: &Arc<App>,
    link: LinkPort,
    main: impl std::future::IntoFuture<Output = std::io::Result<()>>,
    stop: tokio_util::sync::CancellationToken,
) -> std::io::Result<()> {
    let Some(port) = link.0 else { return main.await };
    let devices = helpers::device_port::serve(app.pc.dial.clone(), port, stop.cancelled_owned());
    let (served, devices) = tokio::join!(main.into_future(), devices);
    if let Err(error) = devices {
        tracing::warn!("devices: the port stopped: {error}");
    }
    served
}

/// The station's own build plays no pretend station.
pub fn pretend(config: &Config) -> anyhow::Result<Option<crate::config::PretendConfig>> {
    if config.placement.pretend.is_some() {
        anyhow::bail!("DUOWAVE_PRETEND is the computer's build's only");
    }
    Ok(None)
}

pub async fn pretend_started(_app: &Arc<App>, _pretend: Option<crate::config::PretendConfig>) {}

/// The computer's own commands (src/computer/tools): the station's build says it has none.
pub mod tools {
    use crate::tools::Usage;

    pub fn run(name: &str, _args: &[String]) -> Option<anyhow::Result<()>> {
        Some(match name {
            #[cfg(feature = "yandex-station")]
            "pretend" => Err(Usage("duowave pretend: the computer's build's only".into()).into()),
            "asr-check" => Err(Usage("duowave asr-check: not in the station's build".into()).into()),
            "call-sim" | "livekit-token" => {
                Err(Usage(format!("duowave {name}: not in this build — the station's build has no calls")).into())
            }
            _ => return None,
        })
    }
}

/// No work folders for an agent's removal to free.
impl Provides<Arc<dyn crate::plugins::routes::AgentSeats>> for App {
    fn provide(&self) -> Arc<dyn crate::plugins::routes::AgentSeats> {
        Arc::new(crate::plugins::routes::NoSeats)
    }
}

impl Provides<Arc<helpers::dial_in::DialIn>> for App {
    fn provide(&self) -> Arc<helpers::dial_in::DialIn> {
        self.pc.dial.clone()
    }
}
