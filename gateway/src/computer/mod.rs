//! The computer's floor in the gateway (crates/duowave-pc; docs/plans/modular-gateway.md, step 9): what only a computer
//! has, wired in one place — its services made in their turns of `App::build`, started and stopped with the gateway,
//! their routes, their parts for the handlers, the link's port beside the HTTP one, the pretend stations, the
//! computer's own commands. The station's build has none.rs in its place: the same names, nothing behind them.

use std::sync::Arc;

use axum::Router;
use tokio::net::TcpListener;

pub use duowave_pc::{
    calls, capabilities, characters, dictation, helpers, home, home_server, machine, mcp, meetings, models, own_agent,
    permissions, placement, platform, settings, speech, stations, touch, voice_lab, works,
};

use crate::access::AccessService;
use crate::app::App;
use crate::config::Config;
use crate::connectors::settings::ConnectorSettings;
use crate::core::events::EventBus;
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

pub mod links;
/// The computer's own voice channel, wired to the gateway (docs/plans/audio-interface-3.md, part К).
pub mod tools;
pub mod voice;

#[cfg(test)]
mod tests;

/// This program started as the worker of the agent's Linux machine (own_agent/machine_krun.rs): it becomes the machine,
/// and the answer is its exit code. None is an ordinary start. Asked first thing in `main`, before any thread.
#[cfg(feature = "agent-machine")]
pub fn agent_machine_worker() -> Option<i32> {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next()? != own_agent::machine_krun::WORKER_FLAG {
        return None;
    }
    let file = arguments.next()?;
    Some(own_agent::worker::run(std::path::Path::new(&file)))
}

/// What the computer's floor says at the program's start, before the configuration is read (`duowave_pc::install`).
pub fn install() {
    duowave_pc::install();
}

/// This computer's addresses toward the boxes on it, for an agent that runs in one (docs/plans/own-agent/home-agent.md,
/// stage 1): Windows as WSL's network sees it, Docker's bridge on Linux. There 127.0.0.1 is the box itself.
pub fn box_hosts() -> Vec<(String, String)> {
    stations::connect::station_connect::host_interfaces()
        .into_iter()
        .filter(|iface| iface.ipv4 && !iface.internal)
        .filter_map(|iface| {
            let name = iface.name.to_lowercase();
            if name.contains("wsl") {
                Some(("wsl".to_string(), iface.address))
            } else if name == "docker0" {
                Some(("docker-linux".to_string(), iface.address))
            } else {
                None
            }
        })
        .collect()
}

/// This computer's own addresses: an agent's card never takes a picture or a file from them (mcp/agent_media.rs).
pub fn own_addresses() -> Vec<std::net::IpAddr> {
    own_agent::proxy::own_addresses()
}

/// This computer's addresses with their adapters, for «Сети дома» (src/panel/networks.rs).
pub fn own_networks() -> Vec<crate::operations::networks::OwnAddress> {
    stations::connect::station_connect::own_networks()
}

/// Whether the gateway runs in a container: its adapters are then the container's, not the machine's.
pub fn in_container() -> bool {
    stations::connect::station_connect::in_container()
}

/// This computer's facts for `GET /api/v1/machine` (docs/plans/simpler-hub.md, 6a): the voice lab's reading of it,
/// the RAM, the free disk where the data is, the battery, the tier, and who installs its updates (`managedBy`).
pub async fn machine(app: &App) -> Option<serde_json::Value> {
    let platform = app.pc.voice_lab.platform(false).await;
    let data_dir = app.config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data"));
    let facts = machine::read(&platform, &data_dir).await;
    let mut value = serde_json::to_value(facts).ok()?;
    value["managedBy"] = app.updates.status().managed_by.into();
    Some(value)
}

/// The computer's services in the gateway.
pub struct Computer {
    /// Who this computer helps over the link («Помогаю», helpers/clients.rs).
    pub clients: Arc<helpers::clients::Clients>,
    /// The helper's side of the link (helpers/link_serve.rs): its TLS port, the pairings, the homes' links.
    pub link: Arc<helpers::link_serve::LinkServer>,
    /// The devices that dial this hub through the home's relay (helpers/dial_in.rs, self-host stage 3, 2.7).
    pub dial: Arc<helpers::dial_in::DialIn>,
    /// This computer's own calls to its hubs from outside (helpers/dial_out.rs, 2.7).
    pub dial_out: Arc<helpers::dial_out::DialOut>,
    /// Recognition on this computer itself (speech/asr/local), when it hears by itself (ASR_PROVIDER=local).
    pub local_asr: Option<Arc<speech::asr::local::supervisor::LocalAsr>>,
    /// The own voice's server the desktop app sets up and keeps (speech/tts/managed.rs).
    pub managed_tts: Option<Arc<speech::tts::managed::ManagedTts>>,
    /// The built-in helper (helpers/builtin.rs): this computer's heavy part behind the helpers' contract —
    /// `/home/v1` answers through it, and a computer that is not in the station role takes its own parts through it.
    pub builtin: Arc<helpers::builtin::BuiltinHelper>,
    /// The panel's wizard that connects a station over SSH.
    pub station_connect: Arc<stations::connect::station_connect::StationConnectService>,
    /// The owner's own voices (voice_lab).
    pub voice_lab: Arc<voice_lab::VoiceLabService>,
    /// The computer's watches over the stations' gateways (one per station with a placement of its own), and the
    /// moves between the computer and a station.
    pub station_gateway: Arc<placement::watch::StationGateways>,
    pub moves: Arc<placement::moves::MovesService>,
    /// What the placement asks of this computer (`placement::computer::PlacementComputer`).
    pub placement: Arc<placement::computer::Computer>,
    /// The model shop: the catalog, the voices on disk, the local recognition and voice servers.
    pub models: Arc<models::ModelsService>,
    /// Our own calls (calls): the hub, the station clients, the bridges, the Telegram bot.
    pub calls: Arc<calls::CallsService>,
    /// The works in folders, the helper's heavy part (works): work folders, agents, work copies, journals of runs.
    pub works: Option<Arc<works::FolderWorks>>,
    /// The programs whose sessions a person begins by hand, as work systems (works/plugs/sessions): Claude Code, and
    /// those of the store's cards, heard by their hooks.
    pub sessions: Option<Arc<works::plugs::sessions::SessionSystems>>,
    /// What the home asks of this computer (`home::computer::ComputerHome`): its stations, its shop and voice lab,
    /// its link.
    pub home: Arc<home::computer::Computer>,
    /// The computer's own voice channel (docs/plans/audio-interface-3.md, part К; src/computer/voice.rs), once the app
    /// gave its audio port.
    pub voice: std::sync::OnceLock<Arc<crate::channel::VoiceChannel>>,
    /// Where the ear's sound waits for the word's program (К10, channel/share.rs).
    pub voice_share: std::sync::OnceLock<u16>,
    /// The built-in agent in its own Linux machine (own_agent, docs/plans/own-agent/home-agent.md, stage 1).
    pub own_agent: Arc<own_agent::OwnAgent>,
    /// Dictation in any program (docs/plans/dictation.md): the app gives its hands through the port.
    pub dictation: Arc<dictation::DictationService>,
    /// Call notes, «Встречи» (docs/plans/hearing-core-and-apps.md, stage 3): the app gives its ears through the port.
    pub meetings: Arc<meetings::MeetingsService>,
    /// «Управление экраном» (docs/plans/touch.md): Dexter-1 acts on this Mac's screen; the app gives «Запись экрана»,
    /// the pill and the key through its port.
    pub touch: Arc<touch::TouchService>,
}

/// What each step of `App::build` takes of the gateway's base.
pub struct Base<'a> {
    pub config: &'a Arc<Config>,
    pub db: &'a Arc<Db>,
    pub settings: &'a Arc<SettingsService>,
    pub secrets: &'a Arc<SecretsService>,
    pub events: &'a EventBus,
}

/// The computer's services as `App::build` makes them, in their turns.
#[derive(Default)]
pub struct Building {
    clients: Option<Arc<helpers::clients::Clients>>,
    link: Option<Arc<helpers::link_serve::LinkServer>>,
    dial: Option<Arc<helpers::dial_in::DialIn>>,
    dial_out: Option<Arc<helpers::dial_out::DialOut>>,
    local_asr: Option<Arc<speech::asr::local::supervisor::LocalAsr>>,
    managed_tts: Option<Arc<speech::tts::managed::ManagedTts>>,
    builtin: Option<Arc<helpers::builtin::BuiltinHelper>>,
    station_connect: Option<Arc<stations::connect::station_connect::StationConnectService>>,
    voice_lab: Option<Arc<voice_lab::VoiceLabService>>,
    station_gateway: Option<Arc<placement::watch::StationGateways>>,
    moves: Option<Arc<placement::moves::MovesService>>,
    placement: Option<Arc<placement::computer::Computer>>,
    models: Option<Arc<models::ModelsService>>,
    calls: Option<Arc<calls::CallsService>>,
    works: Option<Arc<works::FolderWorks>>,
    sessions: Option<Arc<works::plugs::sessions::SessionSystems>>,
    own_agent: Option<Arc<own_agent::OwnAgent>>,
    dictation: Option<Arc<dictation::DictationService>>,
    meetings: Option<Arc<meetings::MeetingsService>>,
    touch: Option<Arc<touch::TouchService>>,
}

/// A step's part that an earlier step made.
const MADE: &str = "made by an earlier step of App::build";

impl Building {
    pub fn new() -> Building {
        Building::default()
    }

    /// This computer as a helper (stage 7): who it helps, and its side of the link — its certificate made at the first
    /// start of a computer that helps (never in the station role).
    pub fn link(&mut self, base: &Base<'_>) {
        let station = crate::core::build::Profile::for_role(base.config.placement.role.as_deref()).station;
        let clients =
            Arc::new(helpers::clients::Clients::new(base.settings.clone(), base.secrets.clone(), base.events.clone()));
        let link = Arc::new(helpers::link_serve::LinkServer::new(
            base.config.clone(),
            base.secrets.clone(),
            base.settings.clone(),
            base.events.clone(),
            clients.clone(),
            !station,
        ));
        self.dial = Some(Arc::new(helpers::dial_in::DialIn::new(base.secrets.clone(), base.settings.clone(), {
            let link = Arc::downgrade(&link);
            Arc::new(move || link.upgrade().and_then(|link| link.direct()))
        })));
        self.dial_out = Some(Arc::new(helpers::dial_out::DialOut::new(
            link.clone(),
            base.settings.clone(),
            base.secrets.clone(),
            base.events.clone(),
        )));
        self.clients = Some(clients);
        self.link = Some(link);
    }

    /// Recognition on this computer itself, the own voice's server, the built-in helper — this computer's heavy part.
    pub fn heavy(
        &mut self,
        base: &Base<'_>,
        profile: crate::core::build::Profile,
        identity: &Arc<Identity>,
        voice: &Arc<VoiceService>,
        helpers: &Arc<crate::helpers::Helpers>,
        brain: &Arc<BrainService>,
    ) {
        let config = base.config;
        // Recognition on this computer itself: its engine in a worker of this program, the model fetched once
        // (speech/asr/local). Started with the gateway's start; the models' shop says which model.
        let local_asr = match &config.speech.asr.local {
            Some(local) if config.speech.asr.enabled && !profile.station => {
                use speech::asr::local::supervisor::LocalAsr;
                // The edition, the catalog and the language packs first: the models' choices read them.
                speech::asr::local::start_data(&local.dir);
                let mut options = speech::asr::local::options(
                    local.dir.clone(),
                    local.mirror.clone(),
                    config.speech.asr.language.clone(),
                    local.gpu,
                );
                // It hears the household's language (unless ASR_LANGUAGE says one), read from the setting itself:
                // the models' shop looks again when it changes (models). A new home's guessed one fetches nothing.
                let household = base.settings.clone();
                options.household = Arc::new(move || crate::locale::settled(&household));
                match LocalAsr::new(options) {
                    Ok(asr) => Some(asr),
                    Err(error) => {
                        tracing::error!("local recognition cannot start: {error:#}");
                        None
                    }
                }
            }
            _ => None,
        };
        // The own voice's server, the app's own: set up when a Silero or Piper voice is chosen, kept while one speaks.
        let managed_tts = match &config.models.tts_managed {
            Some(managed) if !profile.station => {
                use speech::tts::managed::{ManagedTts, ManagedTtsOptions};
                let options = ManagedTtsOptions {
                    dir: managed.dir.clone(),
                    // Beside the program: the app's resources (its working folder), the repository's folder elsewhere.
                    server_dir: std::path::absolute("tts-server").unwrap_or_else(|_| "tts-server".into()),
                    models_dir: config.models.tts_dir.clone(),
                    piper_root: managed.piper_root.clone(),
                    port: managed.port,
                };
                Some(ManagedTts::new(options, base.events.clone()))
            }
            _ => None,
        };
        // The built-in helper (helpers/builtin.rs): this computer's heavy part behind the helpers' contract, made in
        // both roles — `/home/v1` answers through it —; a computer that is not in the station role takes its own
        // hearing, voice and model through it, first among its helpers.
        let builtin = helpers::builtin::BuiltinHelper::new(helpers::builtin::BuiltinParts {
            config: config.clone(),
            db: base.db.clone(),
            settings: base.settings.clone(),
            secrets: base.secrets.clone(),
            events: base.events.clone(),
            identity: identity.clone(),
            local_asr: local_asr.clone(),
            voice: voice.clone(),
            local: helpers.local(),
        });
        // Its voice server came up or went: the home says who speaks by a look taken then.
        if let Some(tts) = &managed_tts {
            let shown = Arc::downgrade(&builtin);
            tts.on_turn(move || {
                let Some(builtin) = shown.upgrade() else { return };
                tokio::spawn(async move { helpers::OwnParts::check(&*builtin).await });
            });
        }
        if !profile.station {
            helpers.set_own(builtin.clone());
            // «Мозг» sees this computer's model servers now: a main model on one of them gets its default backup.
            brain.keep_backup();
        }
        // Dictation and call notes hear through this computer's own recognition, or the cloud once chosen
        // (`attach`); their pieces are cut by the gateway's voice activity check, one engine for both.
        let vad = dictation::vad(&config.speech.vad);
        let dictation = dictation::DictationService::new(base.settings.clone(), vad.clone());
        dictation.set_hearings(dictation::hearing::Hearings { local: local_asr.clone(), ..Default::default() });
        // A dictation's sound stays in DATA_DIR/dictation until its text is delivered.
        dictation
            .keep_in(config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data")).join("dictation"));
        self.dictation = Some(dictation);
        let meetings =
            meetings::MeetingsService::new(base.settings.clone(), base.db.clone(), config.data_dir.clone(), vad);
        meetings.set_hearings(dictation::hearing::Hearings { local: local_asr.clone(), ..Default::default() });
        self.meetings = Some(meetings);
        // «Управление экраном»: its model and environments in DATA_DIR/touch, on the person's request only.
        let data_dir = config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data"));
        self.touch = Some(touch::TouchService::new(&data_dir, base.settings.clone(), Some(base.db.clone())));
        self.local_asr = local_asr;
        self.managed_tts = managed_tts;
        self.builtin = Some(builtin);
    }

    /// The station connect over SSH, the voice lab, the computer's watch over its stations' gateways and the moves
    /// between the two; what the placement asks of this computer.
    pub fn stations(
        &mut self,
        base: &Base<'_>,
        access: &Arc<AccessService>,
        stations: &Arc<StationsService>,
        updates: &Arc<UpdatesService>,
        placement: &Arc<crate::placement::PlacementService>,
    ) {
        use placement::moves::{MovesDeps, MovesService};
        use stations::connect::station_connect::{ShellConfig, StationConnectService, StationPasswords};
        use stations::connect::station_shell::RusshOpener;
        let Base { config, db, settings, secrets, events } = *base;
        let ssh = || ShellConfig {
            port: config.gateway.station_ssh.port,
            user: config.gateway.station_ssh.user.clone(),
            password: config.gateway.station_ssh.password.clone(),
            passwords: StationPasswords::new(secrets.clone()),
        };
        let station_connect = Arc::new(StationConnectService::new(
            settings.clone(),
            stations.clone(),
            events.clone(),
            Arc::new(RusshOpener),
            ssh(),
            config.gateway.uniproxy_path.clone(),
            // The port the station dials: the published one in a container, else the gateway's own.
            config.app.public_port.unwrap_or(config.app.port),
            Default::default(),
        ));
        let voice_lab = voice_lab::VoiceLabService::new(config, events.clone());
        // The station's gateway as this computer sees it, and the moves between the two (placement).
        let station_gateway = placement::watch::StationGateways::new(
            config.clone(),
            db.clone(),
            settings.clone(),
            secrets.clone(),
            events.clone(),
        );
        // What «Обновить колонку» does depends on this computer's own updates (placement/watch.rs).
        station_gateway.set_updates(updates.clone());
        let moves = MovesService::new(MovesDeps {
            config: config.clone(),
            db: db.clone(),
            settings: settings.clone(),
            secrets: secrets.clone(),
            events: events.clone(),
            access: access.clone(),
            opener: Arc::new(RusshOpener),
            ssh: ssh(),
            station: station_gateway.clone(),
            stations: stations.clone(),
            restarter: crate::placement::service::restart_soon(),
            timing: Default::default(),
            payload: placement::moves::this_computers_build(),
        });
        // A station short of memory for its update gets it over SSH, by the moves' own way there (placement/stopped.rs).
        let stopped: Arc<dyn placement::stopped::StoppedUpdates> = moves.clone();
        station_gateway.set_stopped(Arc::downgrade(&stopped));
        // What the placement asks of this computer: its stations, the move going now, the addresses a station dials.
        let computer = Arc::new(placement::computer::Computer::new(
            station_gateway.clone(),
            moves.clone(),
            station_connect.clone(),
        ));
        placement.set_computer(computer.clone());
        self.station_connect = Some(station_connect);
        self.voice_lab = Some(voice_lab);
        self.station_gateway = Some(station_gateway);
        self.moves = Some(moves);
        self.placement = Some(computer);
    }

    /// The voice, the model shop and the own voices (models.module.ts, voice-lab.module.ts): the shop chooses through
    /// the voice, an own voice's route comes from the voice lab, the voice lab asks which voice is chosen. The stored
    /// choice speaks from now on, resolved through the shop's catalog in the database; the shop's start resolves it
    /// again once it has read the registry.
    pub fn models(&mut self, base: &Base<'_>, voice: &Arc<VoiceService>) {
        let voice_lab = self.voice_lab.as_ref().expect(MADE);
        voice_lab.link_speech(Arc::new(links::voice::LabSpeech(voice.clone())));
        let driven = models::ModelsLinks {
            voice: Some(Arc::new(links::voice::ShopVoice(voice.clone()))),
            own_voices: Some(Arc::new(links::voice::LabVoices(voice_lab.clone()))),
            local_asr: self.local_asr.clone(),
            managed_tts: self.managed_tts.clone(),
        };
        let models = Arc::new(models::ModelsService::new(
            base.config,
            base.db.clone(),
            base.events.clone(),
            base.settings.clone(),
            driven,
        ));
        voice.restore_from_settings(base.settings, Some(models.as_ref()));
        // «Послушать» at every voice (docs/plans/one-interface.md, stage 10): a phrase in a voice of the catalog.
        voice.set_catalog(models.clone());
        self.models = Some(models);
    }

    /// Our calls (calls.module.ts): the stations say which address is an approved station's; the codec is speech's;
    /// the bot and the bridges are the panel's and follow its changes. What the skills take of them.
    pub fn calls(
        &mut self,
        base: &Base<'_>,
        stations: &Arc<StationsService>,
        connector_settings: &Arc<ConnectorSettings>,
    ) -> CallsLinks {
        let calls = calls::CallsService::new(
            &base.config.calls,
            base.events.clone(),
            stations.clone(),
            Arc::new(calls::SpeechOpus),
            Arc::new(links::calls::CallsSettings(connector_settings.clone())),
        );
        // A move of the hub holds the home: the bot reads nothing meanwhile (docs/plans/self-host.md, 2.3).
        calls.telegram.hold_by(base.db.clone());
        links::calls::follow_settings(&calls, connector_settings);
        let skills = links::calls::calls_links(&calls);
        self.calls = Some(calls);
        skills
    }

    /// The calls' events told to the calls skill.
    pub fn skills(&self, skills: &SkillsService) {
        links::calls::report_calls(self.calls.as_ref().expect(MADE), skills);
    }

    /// ElevenLabs by the owner's key among the voices of the apps' lines.
    pub fn voices(&self, voices: &crate::capabilities::voices::Voices, secrets: &Arc<SecretsService>) {
        voices.register(Arc::new(capabilities::voices::ElevenLabs::new(secrets)));
    }

    /// A work in a work folder (docs/plans/router-and-works.md, 10): the executor's helper — the works' module.
    pub fn works(
        &mut self,
        base: &Base<'_>,
        folder_executor: &Arc<crate::talk::folder::FolderExecutor>,
        plugins: &Arc<crate::plugins::PluginHost>,
        helpers: &Arc<crate::helpers::Helpers>,
        systems: &Arc<crate::talk::systems::Systems>,
        mcp: Arc<dyn crate::talk::system::McpCaller>,
    ) {
        let config = base.config;
        let dir = config.plugins.dev_dir.with_file_name("works");
        let mut guarded: Vec<std::path::PathBuf> = vec![
            config.plugins.packages_dir.clone(),
            config.plugins.dev_dir.clone(),
            config.plugins.catalog_dir.clone(),
            dir.clone(),
        ];
        guarded.extend(config.data_dir.clone());
        guarded.extend(config.skills.state_dir.clone());
        let works = works::FolderWorks::new(
            base.db.clone(),
            dir,
            guarded,
            base.settings.clone(),
            base.secrets.clone(),
            base.events.clone(),
        );
        // Behind the port stands the built-in helper (docs/plans/router-and-works.md, stage 5): its ability `works`. A
        // new work begins only while the helpers pick this computer for it; the works going on are followed through the
        // port either way.
        let builtin = self.builtin.clone().expect(MADE);
        builtin.set_works(works.clone());
        // A box of its own takes tasks with no folder: the hub counts this computer's agents too.
        let registry = Arc::downgrade(systems);
        builtin.set_boxes(Arc::new(move || {
            registry.upgrade().is_some_and(|systems| {
                systems.all().iter().any(|system| {
                    let can = system.can();
                    can.anywhere && can.takes && !can.hub && system.id().starts_with("agent-")
                })
            })
        }));
        folder_executor.attach(works.clone());
        // Our runner is the system `duowave` too (works/system.rs): what the contract asks of every system.
        systems.add(works::system::DuowaveSystem::new(works.clone()));
        // The sessions a person begins in a terminal (works/plugs/sessions), quiet until watched: Claude Code's, and
        // those of the store's cards with a block `sessions` (docs/plans/agent-sessions.md).
        let sessions = {
            let (program, find) = (Arc::downgrade(&works), Arc::downgrade(&works));
            let search = config.app.find_systems;
            // DuoWave's own runs in the works' copies are not begun outside.
            let mut ours = vec![works.root().to_path_buf()];
            ours.extend(works.root().canonicalize().ok());
            works::plugs::sessions::SessionSystems::new(
                systems,
                Arc::new(move || program.upgrade().and_then(|works| works.claude_program())),
                Arc::new(move |id: &str, name: &str| {
                    find.upgrade().and_then(|works| works.program_of(id, name, search))
                }),
                ours,
                works.root().to_path_buf(),
                // Their sessions in the event log, the watch rules before their steps, the lessons of their folder
                // (docs/plans/course-and-lessons.md).
                works::plugs::sessions::Course::new(base.db.clone(), base.settings.clone()),
            )
        };
        self.sessions = Some(sessions.clone());
        // The systems led by the command plug (works/plugs/cards.rs): bb and T3 Code come with DuoWave, each ready
        // once its program is found; a card from MagicPlace with a block `system` adds one, or takes the place of the
        // bundled one with its id (docs/plans/work-systems.md, stage 4).
        {
            let (find, list) = (Arc::downgrade(&works), Arc::downgrade(&works));
            let search = config.app.find_systems;
            let cards = works::plugs::cards::CardSystems::new(
                systems,
                Arc::new(move |id: &str, name: &str| {
                    find.upgrade().and_then(|works| works.program_of(id, name, search))
                }),
                Arc::new(move || list.upgrade().map(|works| works.folder_paths()).unwrap_or_default()),
            );
            // A verb of a card may be a tool of an MCP server (stage 8): T3 Code stops this way.
            cards.set_mcp(mcp);
            // Their works' status lines go to the event log.
            cards.set_db(base.db.clone());
            let host = Arc::downgrade(plugins);
            systems.set_refresh(Arc::new(move || {
                let Some(host) = host.upgrade() else { return };
                let mut led = Vec::new();
                let mut heard = Vec::new();
                for (id, title, _, card) in host.agent_cards() {
                    let program = card.program.name;
                    if let Some(block) = card.sessions {
                        let (id, title, program) = (id.clone(), title.clone(), program.clone());
                        heard.push(works::plugs::cards::CardBlock { id, title, program, block });
                    }
                    if let Some(block) = card.system {
                        led.push(works::plugs::cards::CardBlock { id, title, program, block });
                    }
                }
                cards.sync(led);
                sessions.sync(heard);
            }));
        }
        {
            let (helpers, builtin) = (Arc::downgrade(helpers), Arc::downgrade(&builtin));
            folder_executor.set_giver(Arc::new(move || {
                let helpers = helpers.upgrade()?;
                match helpers.pick(crate::core::helpers::contract::Ability::Works)? {
                    crate::helpers::Giver::Itself => builtin.upgrade()?.works(),
                    // A helper over the link does not carry works yet (block В of that plan).
                    crate::helpers::Giver::Helper(_) => None,
                }
            }));
        }
        // The agents' cards from MagicPlace: only those installed from the catalog (works/agents.rs).
        let host = Arc::downgrade(plugins);
        works.agents.set_cards(Arc::new(move || {
            let Some(host) = host.upgrade() else { return Vec::new() };
            host.agent_cards()
                .into_iter()
                .map(|(id, title, description, card)| works::agents::Card { id, title, description, card })
                .collect()
        }));
        self.works = Some(works);
    }

    /// The computer's agents as builders at the Workshop's bench (works/bench.rs, docs/plans/widgets-apps.md, §10):
    /// the Workshop's executor takes them.
    pub fn bench(&self, workshop: &crate::plugins::workshop::talk_work::WorkshopExecutor) {
        if let Some(works) = &self.works {
            workshop.set_bench(works::bench::BenchRuns::new(works));
        }
    }

    /// The router's door before each run of a work in a folder (app.rs): the works made above take it.
    pub fn works_door(&self, door: crate::talk::folder::WorkerDoor) {
        if let Some(works) = &self.works {
            works.attach_door(door);
        }
    }

    /// The characters' voices on this computer (characters/voices.rs): the voice lab's, the shop's.
    /// A simple voice stands in for a cloned one that is late or down.
    pub fn characters(
        &self,
        characters: &Arc<crate::characters::CharactersService>,
        settings: &Arc<SettingsService>,
        voice: &VoiceService,
    ) {
        let voice_lab = self.voice_lab.clone().expect(MADE);
        let models = self.models.clone().expect(MADE);
        let voices = characters::voices::CharacterVoices::new(
            voice_lab.clone(),
            models.clone(),
            Arc::new(links::voice::LabVoices(voice_lab)),
            settings.clone(),
        );
        if let Some(own) = voice.own_speech() {
            own.set_stand_in(Arc::new(links::voice::SimpleVoice {
                models,
                voices: voices.clone(),
                characters: Arc::downgrade(characters),
                server: self.managed_tts.clone(),
            }));
        }
        characters.link_voices(voices);
    }

    /// The emergency words' way back on a computer's gateway (gateway/uniproxy/rescue.rs): over SSH, as «Вернуть к
    /// Яндексу» does.
    #[cfg(feature = "yandex-station")]
    pub fn rescue(&self) -> Option<Arc<dyn crate::gateway::uniproxy::rescue::StationRescue>> {
        let connect = self.station_connect.clone().expect(MADE);
        Some(Arc::new(stations::connect::station_connect::OverSsh(connect)))
    }

    /// The station watch's alerts through the calls' Telegram bot.
    pub fn telegram(&self) -> Option<Arc<dyn TelegramSender>> {
        let calls = self.calls.as_ref().expect(MADE);
        Some(Arc::new(links::calls::TelegramAlerts(calls.telegram.clone())))
    }

    /// What the computer's stations' gateways take of the station watch, the settings and the skills.
    pub fn station_watch(
        &self,
        station_watch: &Arc<StationWatch>,
        settings: &Arc<SettingsService>,
        skills: &SkillsService,
    ) {
        let station_gateway = self.station_gateway.as_ref().expect(MADE);
        // This computer's own addresses, for the station's home server: told to it when they change.
        let connect = self.station_connect.clone().expect(MADE);
        station_gateway.set_home_addresses(Arc::new(move || {
            connect.home_addresses(
                &stations::connect::station_connect::host_interfaces(),
                stations::connect::station_connect::in_container(),
            )
        }));
        // The station's gateway and the safety net tell the household the way the station watch does.
        let watch = station_watch.clone();
        station_gateway.set_teller(Arc::new(move |text: String| {
            let watch = watch.clone();
            tokio::spawn(async move { watch.tell(&text).await });
        }));
        // While every station's gateway runs on it, none is missing at this computer's /uni.ws. Weak: the watches hold
        // the station watch already (its teller), and an engine started again leaves neither behind. Nor is one awaited
        // while the household talks by this computer's microphone (docs/plans/mic-mode.md): «колонка не подключена…
        // вернуть к Яндексу» every five minutes to someone with no station is noise (live 14.11).
        let gateways = Arc::downgrade(station_gateway);
        let talk_settings = Arc::downgrade(settings);
        station_watch.set_elsewhere(Arc::new(move || {
            talk_settings.upgrade().is_some_and(|settings| crate::talk::input::on_computer(&settings))
                || gateways.upgrade().is_some_and(|gateways| gateways.none_here())
        }));
        // The bot's messages reach the stations this computer helps: they are not at its /uni.ws (live 11.11).
        skills.calls.attach_relay(placement::messages::StationMessages::new(station_gateway));
    }

    /// The built-in agent (own_agent) in a Linux machine of its own, connected as one of «Свой агент»'s connections. AGENT_BOX_FILE runs boxes built here (agent-box/build.sh), `:` between files.
    /// Beside a gateway in Docker the same box runs as a container (AGENT_MACHINE=container).
    pub fn own_agent(
        &mut self,
        base: &Base<'_>,
        access: &Arc<AccessService>,
        links: &Arc<crate::mcp::agent_link::AgentLinks>,
    ) {
        let config = base.config;
        let data_dir = config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data"));
        let paths = own_agent::paths_of(&data_dir, config.files.home.as_deref());
        // One file or several, `:` between them (each says its box).
        let local_boxes: Vec<std::path::PathBuf> = config
            .app
            .agent_box_file
            .as_ref()
            .map(|paths| std::env::split_paths(paths.as_os_str()).filter(|path| path.is_file()).collect())
            .unwrap_or_default();
        let agent = own_agent::OwnAgent::new(
            paths,
            config.app.port,
            config.placement.managed_by.as_deref() == Some("desktop"),
            // AGENT_MACHINE=container: beside a gateway in Docker, the box runs as a sibling container
            // (deploy/server/agent.yaml).
            &config.app.agent_machine,
            local_boxes,
            base.settings.clone(),
            base.secrets.clone(),
            access.clone(),
            links.clone(),
        );
        agent.tell_to(base.events);
        agent.log_to(base.db);
        self.own_agent = Some(agent);
    }

    /// The calls' Telegram bot among the publishers: where a file can go.
    pub fn publishers(&self, publishers: &crate::capabilities::publish::Publishers) {
        let calls = self.calls.as_ref().expect(MADE);
        publishers.register(Arc::new(calls::publish::Telegram { bot: calls.telegram.clone() }));
    }

    /// The computer's services, made.
    pub fn done(self, events: &EventBus) -> Computer {
        let station_gateway = self.station_gateway.expect(MADE);
        let models = self.models.expect(MADE);
        let voice_lab = self.voice_lab.expect(MADE);
        let link = self.link.expect(MADE);
        let clients = self.clients.expect(MADE);
        let home = Arc::new(home::computer::Computer {
            station_gateway: station_gateway.clone(),
            models: models.clone(),
            voice_lab: voice_lab.clone(),
            link: link.clone(),
            clients: clients.clone(),
            events: events.clone(),
        });
        Computer {
            clients,
            link,
            dial: self.dial.expect(MADE),
            dial_out: self.dial_out.expect(MADE),
            local_asr: self.local_asr,
            managed_tts: self.managed_tts,
            builtin: self.builtin.expect(MADE),
            station_connect: self.station_connect.expect(MADE),
            voice_lab,
            station_gateway,
            moves: self.moves.expect(MADE),
            placement: self.placement.expect(MADE),
            models,
            calls: self.calls.expect(MADE),
            works: self.works,
            sessions: self.sessions,
            home,
            voice: std::sync::OnceLock::new(),
            voice_share: std::sync::OnceLock::new(),
            own_agent: self.own_agent.expect(MADE),
            dictation: self.dictation.expect(MADE),
            meetings: self.meetings.expect(MADE),
            touch: self.touch.expect(MADE),
        }
    }
}

impl Computer {
    /// Whether a peer is the built-in agent's container (AGENT_MACHINE=container): never at home.
    pub fn agent_machine(&self, peer: std::net::IpAddr) -> bool {
        self.own_agent.is_machine_address(peer)
    }

    /// What the home asks of this computer (`home::Parts::computer`).
    pub fn home(&self) -> Option<Arc<dyn home::computer::ComputerHome>> {
        Some(self.home.clone())
    }

    /// The calls a connector's change would end, as its sheet sees them (`connectors::controller::Parts::calls`).
    pub fn calls_sheet(&self) -> Option<Arc<dyn crate::connectors::controller::CallsSheet>> {
        Some(self.calls.clone())
    }

    /// Whether this computer's own Telegram bot runs (`helpers::Parts::own_bot`).
    pub fn own_bot(&self) -> crate::helpers::OwnBot {
        let calls = self.calls.clone();
        Arc::new(move || calls.telegram.enabled())
    }

    /// This computer's own models and voices (`helpers::Parts::own_models`).
    pub fn own_models(&self) -> Option<Arc<dyn crate::helpers::choices::OwnModels>> {
        let (models, voice_lab) = (self.models.clone(), self.voice_lab.clone());
        Some(Arc::new(crate::helpers::own_models::ThisComputer { models, voice_lab }))
    }

    /// «Поиск дома» (docs/plans/home-setup-flow.md, stage 6): this computer or server says what it is on the home
    /// network — a centre, a Turbo, an ear — so another computer finds its home on any port. Never by a pretend
    /// gateway: the home network does not hear of it (docs/plans/pretend-stations.md).
    pub fn announce(&self, app: &App) {
        // The mark of the ports a Linux firewall was told to let in sits in the state folder.
        platform::linux_net::set_mark_dir(app.config.skills.state_dir.as_deref());
        if app.config.placement.pretend.is_none() {
            home::announce::start(Provides::provide(app), self.home.clone());
        }
    }

    /// Before the helpers start: whether others can reach this computer on Windows (the network's category, the
    /// firewall's rules), to the log; the built-in helper follows what it declares (the helpers' tick looks at its
    /// model servers).
    pub fn before_helpers(&self) {
        platform::windows_net::start();
        self.builtin.start();
    }

    /// DuoWave's hearing and voice came with the subscription: this computer takes them only where it has none of
    /// its own that work (models/variants.rs, `subscription`).
    pub async fn subscription(&self, app: &App) {
        if let Err(error) = models::variants::subscription(&self.models, &app.cloud_speech, &app.settings).await {
            tracing::warn!(target: "speech", "the subscription's parts are not placed: {}", error.message);
        }
    }

    /// The subscription was turned off: a part DuoWave served is this computer's own again (models/variants.rs,
    /// `subscription_over`).
    pub fn subscription_over(&self, app: &App) {
        if let Err(error) = models::variants::subscription_over(&app.cloud_speech, &app.settings) {
            tracing::warn!(target: "speech", "DuoWave's parts are not taken back: {}", error.message);
        }
    }

    /// DuoWave's parts opened or closed: the computer's own model and voice take over while they are closed, and
    /// rest again once the cloud serves (models_service.rs, `cloud_moved`).
    pub fn cloud_moved(&self, app: &App) {
        self.models.cloud_moved(app.cloud_speech.closed(crate::speech::cloud_speech::Part::Hearing));
    }

    /// After the helpers start: a Turbo at home that moved to another address is found again by its announcement
    /// (stage 6); the stations' gateways watched, the live channel of each relayed to this gateway's panels.
    pub fn after_helpers(&self, app: &App) {
        helpers::search_moved(&app.helpers);
        self.station_gateway.start();
        placement::relay::StationRelay::start(self.station_gateway.clone(), &app.live, &app.events);
    }

    /// The works in folders: old works, journals and copies cleaned; the watch rules over the event log and its
    /// export started (docs/plans/course-and-lessons.md).
    pub fn clean(&self) {
        if let Some(works) = &self.works {
            works.start_cleaning();
            works.start_course();
        }
    }

    /// The voice lab, the calls, the shop; recognition on this computer (the model the shop chose is fetched and
    /// loaded in the background) and the app's own voice server (kept running while a Silero or Piper voice speaks —
    /// the shop said which).
    pub async fn start(&self) -> anyhow::Result<()> {
        tokio::spawn(machine::tell_form());
        self.voice_lab.start();
        self.calls.start();
        self.models.start().await?;
        if let Some(local) = &self.local_asr {
            local.start();
        }
        if let Some(tts) = &self.managed_tts {
            tts.start();
        }
        self.own_agent.start();
        self.dictation.start();
        self.meetings.start();
        self.touch.start();
        Ok(())
    }

    /// Goodbye to the home network's caches: this gateway is not there to be found any more.
    pub async fn goodbye(&self) {
        home::announce::stop().await;
    }

    /// Who this computer helped, and when it last saw them.
    pub fn persist(&self) {
        self.clients.persist_seen();
    }

    /// The agents in work folders end their turns: their works are interrupted, «продолжай» goes on.
    pub fn stop_works(&self) {
        if let Some(works) = &self.works {
            works.stop_all();
        }
    }

    /// Recognition's worker and the own voice's server end with the gateway: the desktop app restarts the gateway
    /// inside its process, and an old gateway's processes must not stay behind with their models.
    pub async fn shutdown(&self) {
        // The computer's microphone closes before the gateway goes (part К), and so do dictation's and a meeting's:
        // a meeting being recorded stops where it is, and the next start brings it back from its checkpoints.
        if let Some(voice) = self.voice.get() {
            voice.shutdown();
        }
        self.dictation.shutdown();
        self.meetings.shutdown();
        // A work on the screen stops, and Dexter's server ends with the gateway.
        self.touch.shutdown().await;
        if let Some(local) = &self.local_asr {
            local.shutdown().await;
        }
        if let Some(tts) = &self.managed_tts {
            tts.shutdown().await;
        }
        // Its downloads stop too: the next gateway goes on with the voice that waits.
        self.models.shutdown().await;
        // The agent's machine is asked to stop and given a little time; it ends with the process anyway.
        self.own_agent.shutdown().await;
    }

    /// The gateway stops: the calls' station clients and sockets end; the homes' links hear that this helper stops
    /// (1001), this gateway's own links close (1000).
    pub fn before_shutdown(&self) {
        self.calls.stop();
        self.dial_out.stop();
        self.link.close_all();
    }

    /// The port the link listens on (a computer that helps), once bound.
    pub fn link_port(&self) -> Option<u16> {
        self.link.port()
    }

    /// The port the gateway listens on: imprint.py hears the words of a take through this gateway when recognition is
    /// inside it.
    pub fn listening(&self, port: u16) {
        self.voice_lab.set_local_port(port);
        // A Linux firewall is checked for this port (platform/linux_net.rs).
        platform::linux_net::listening(port);
    }
}

/// What the computer takes of the gateway once it is built: the built-in helper's late parts, the link's door, the
/// home this computer is the Turbo of for /health's `placement.centre`. Each holds the gateway weakly.
pub fn attach(app: &Arc<App>) {
    let pc = &app.pc;
    // The built-in helper's late parts: the bot, the apps, their history, the catalog (stage 6).
    pc.builtin.attach(Arc::new(links::helpers::Late(Arc::downgrade(app))));
    // The link's door (stage 7): who this home is, the built-in helper and the voice — a pairing's answer, the status a
    // home sees —, and `/home/v1` for a link's requests, made for each link.
    let weak = Arc::downgrade(app);
    pc.link.attach(helpers::link_serve::LinkParts {
        identity: app.identity.clone(),
        builtin: pc.builtin.clone(),
        voice: app.voice.clone(),
        home_v1: Arc::new(move || weak.upgrade().map(|app| home_server::serve::router().with_state(app))),
        home_networks: app.home_networks.clone(),
    });
    // The devices that dial this hub through the home's relay (docs/plans/self-host-stage3.md, 2.7): the helpers' list
    // they are kept in, and who this hub is.
    pc.dial.attach(helpers::dial_in::DialParts { helpers: app.helpers.clone(), identity: app.identity.clone() });
    // And this computer's own calls to its hubs from outside, once the link knows who this computer is.
    pc.dial_out.start();
    // The hub's move (docs/plans/self-host.md, 2.3): a computer's hub moves — it arms a connection key for the new hub
    // and says its link's addresses —, and an old hub that hears the new one's epoch steps down.
    app.hub_move.set_seat(Arc::new(HubSeat {
        link: pc.link.clone(),
        settings: app.settings.clone(),
        stations: app.stations.clone(),
        modes: app.modes.clone(),
        station_gateway: pc.station_gateway.clone(),
    }));
    let weak = Arc::downgrade(app);
    pc.link.set_on_epoch(Arc::new(move |home: &str, epoch: u64| {
        if let Some(app) = weak.upgrade() {
            app.hub_move.heard_epoch(home, epoch);
        }
    }));
    // The home this computer is the Turbo of over the link, for /health's `placement.centre`.
    let weak = Arc::downgrade(app);
    pc.placement.set_centre(Arc::new(move || {
        weak.upgrade().and_then(|app| home::devices::link_centre(&app.pc.home, &Provides::provide(&app)))
    }));
    // The computer's own parts behind every door of Thinking: the computer's and the stations' (src/app.rs).
    for (name, part) in thinking_parts(app) {
        app.own_parts.add(name, part);
    }
    // The computer's own ear and voice, when the app gave its audio port (part К).
    voice::attach(app);
    // Dictation hears in the cloud only when the person chose it (docs/plans/dictation.md, principle 2).
    pc.dictation.set_hearings(dictation::hearing::Hearings {
        local: pc.local_asr.clone(),
        cloud: Some(app.cloud_speech.clone()),
    });
    // Call notes too; their notes are written by «Мозг» (the smart model), and the home's search finds the meetings.
    pc.meetings.set_hearings(dictation::hearing::Hearings {
        local: pc.local_asr.clone(),
        cloud: Some(app.cloud_speech.clone()),
    });
    pc.meetings.set_writer(meetings::notes::BrainNotes::new(app.dialog.clone()));
    // «Управление экраном»'s works join the talk; its planner thinks through «Мышление».
    pc.touch.join(&app.talk, &app.dialog);
    app.search.add(meetings::search::MeetingsSource::new(&pc.meetings));
    // A watch rule that stops a work stops it as «стоп» does (works/watch).
    if let Some(works) = &pc.works {
        let weak = Arc::downgrade(app);
        works.watch.set_stop(Arc::new(move |work: &str, _why: &str| {
            let Some(app) = weak.upgrade() else { return };
            let work = work.to_string();
            tokio::spawn(async move {
                let origin = crate::talk::Origin::computer(crate::talk::Activator::Text);
                if let Err(refusal) = app.talk.act(&origin, "stop", Some(&work)).await {
                    tracing::warn!(target: "works", "work {work}: the watch rule could not stop it: {refusal:?}");
                }
            });
        }));
    }
}

/// A computer's seat for the hub's move: the link's addresses (its own networks', and «Адрес снаружи»), a connection
/// key armed for the new hub, the stations whose voice comes here, and the station whose gateway is the hub while this
/// computer is its Турбо.
struct HubSeat {
    link: Arc<helpers::link_serve::LinkServer>,
    settings: Arc<SettingsService>,
    stations: Arc<StationsService>,
    modes: Arc<crate::ear::mode::ModeService>,
    station_gateway: Arc<placement::watch::StationGateways>,
}

/// How lately a station was heard to count as one whose voice comes here: a month.
const HEARD_LATELY_MS: u64 = 30 * 24 * 60 * 60 * 1000;

impl crate::home::hub_move::HubSeat for HubSeat {
    fn addresses(&self) -> Vec<String> {
        let link = &self.link;
        if link.port().is_none() || !link.helps() {
            return Vec::new();
        }
        let mut urls = home_server::serve::link_addresses(link);
        let outside = self.settings.get(&crate::settings::definitions::HELPER_OUTSIDE, None).map(|outside| outside.url);
        if let Some(outside) = outside.filter(|url| !url.trim().is_empty() && !urls.contains(url)) {
            urls.push(outside);
        }
        urls
    }

    fn arm(&self) -> String {
        self.link.connection_key(true).shown()
    }

    fn arm_again(&self, left: std::time::Duration) {
        self.link.arm_again(left);
    }

    fn stations(&self) -> Vec<crate::home::hub_move::SeatStation> {
        let since = crate::utils::time::now_ms().saturating_sub(HEARD_LATELY_MS);
        self.stations
            .heard_since(since)
            .into_iter()
            .map(|(device, name)| crate::home::hub_move::SeatStation {
                alice: self.modes.yandex_allowed_for(Some(&device)),
                device,
                name,
            })
            .collect()
    }

    fn hub_on_station(&self) -> Option<String> {
        let centre = home::devices::centre_elsewhere(&self.station_gateway)?;
        Some(centre.name().or_else(|| centre.record().map(|record| record.address)).unwrap_or_default())
    }
}

/// The computer's routes: our calls, Windows' reach and the report, the works in folders (folders, agents, runs and
/// their journals), the helper's pass to the station's gateway, the phones' live ear (docs/plans/phone-ear.md).
pub fn routes(routes: Router<Arc<App>>) -> Router<Arc<App>> {
    routes
        .merge(calls::router())
        .merge(platform::windows_net::routes())
        .merge(permissions::routes::routes())
        .merge(platform::report::routes())
        .merge(works::routes::routes())
        .merge(placement::proxy::routes())
        .merge(crate::channel::routes::routes())
        .merge(models::variants::router())
        .merge(own_agent::routes::routes())
        .merge(dictation::routes::routes())
        .merge(meetings::routes::routes())
        .merge(touch::routes::routes())
}

/// The computer's own parts behind the door of Thinking (thinking/switch.rs): «Управление экраном» hears the phrases
/// said by its own key (docs/plans/touch.md), and, while it is on, those that begin with «На компьютере …»
/// (docs/plans/touch-voice.md) and those «Чутьё»'s `screen` gives it by their meaning (layer 6 of
/// docs/plans/continuous-talk-b9-fixes.md). The seat is checked for `screen` once it is first on, when it has no check
/// of the model it stands on.
fn thinking_parts(app: &App) -> Vec<(&'static str, crate::thinking::Part)> {
    let touch = app.pc.touch.clone();
    let thinking = Arc::new(crate::talk::touch::TouchThinking::new(touch.clone(), &app.talk));
    let called = {
        let touch = touch.clone();
        Arc::new(move |text: &str| touch.settings().on && crate::talk::touch::called(text).is_some())
    };
    let meant = {
        // Weak, as the part's thinking holds the layer.
        let talk = Arc::downgrade(&app.talk);
        Arc::new(move || {
            let on = touch.settings().on;
            if let Some(talk) = talk.upgrade().filter(|_| on) {
                // The seat's check of `screen`, once the part is on (`first::seat_checks`).
                talk.seat_check(duowave_brain::sense::Kind::Screen);
            }
            on
        })
    };
    vec![(crate::talk::touch::PART, crate::thinking::Part { thinking, called: Some(called), meant: Some(meant) })]
}

/// Outermost: the link's door for a proxy on this computer (a plain upgrade to /home/v1/link) — the proxy passes the
/// site's name, which the Host check does not know —, and around it the door of the devices that dial this hub
/// through the home's relay, which also keeps everything else from the relay out while «Внешний пульт» is off.
pub fn outermost(routes: Router, app: &Arc<App>) -> Router {
    routes
        .layer(axum::middleware::from_fn_with_state(app.pc.link.clone(), helpers::link_serve::link_socket))
        .layer(axum::middleware::from_fn_with_state(app.pc.dial.clone(), helpers::dial_in::dial_socket))
}

/// The link's port beside the HTTP one (helpers/link_serve.rs), bound with it.
pub struct LinkPort(Option<helpers::link_serve::LinkListener>);

pub async fn bind_link(app: &Arc<App>, listener: &TcpListener) -> LinkPort {
    helpers::link_serve::raise_open_files();
    // The devices' direct entry on the same port (docs/plans/self-host-phone-spec.md, 10.3): their door first.
    app.pc.link.set_dial_door(helpers::dial_in::direct_router(app.pc.dial.clone()));
    LinkPort(helpers::link_serve::bind(&app.pc.link, &app.config, listener).await)
}

/// The gateway starts on this computer alone, until a password or a joined home (the desktop app says so).
pub fn shut_home_door(app: &App) {
    app.pc.link.door.shut();
}

/// How often an open door looks for addresses this computer got since (another Wi-Fi, a VPN switched on).
const ADDRESSES_AGAIN: std::time::Duration = std::time::Duration::from_secs(20);

/// Once this computer asked into a home while it listened on itself alone (helpers/home_door.rs): the same router and
/// the link's port on its own addresses too, until `stop`. Nothing is opened before that.
pub async fn serve_home_door(
    app: Arc<App>,
    router: axum::Router,
    port: u16,
    stop: tokio_util::sync::CancellationToken,
) {
    let door = &app.pc.link.door;
    tokio::select! {
        () = door.asked() => {}
        () = stop.cancelled() => return,
    }
    let mut serving = tokio::task::JoinSet::new();
    let mut open = std::collections::BTreeSet::new();
    loop {
        for address in helpers::home_door::addresses() {
            if open.contains(&address) {
                continue;
            }
            let listener = match TcpListener::bind((address, port)).await {
                Ok(listener) => listener,
                Err(error) => {
                    tracing::debug!("home network: {address}:{port} does not open: {error}");
                    continue;
                }
            };
            open.insert(address);
            tracing::info!("home network: listening on {address}:{port} too, this computer asked into a home");
            if let Some(link) = helpers::link_serve::bind(&app.pc.link, &app.config, &listener).await {
                let (server, stop) = (app.pc.link.clone(), stop.clone());
                serving.spawn(async move {
                    let _ = helpers::link_serve::serve(server, link, stop.cancelled_owned()).await;
                });
            }
            let (router, stop) = (router.clone(), stop.clone());
            serving.spawn(async move {
                let service = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
                let _ = axum::serve(listener, service).with_graceful_shutdown(stop.cancelled_owned()).await;
            });
        }
        if !open.is_empty() {
            door.opened();
        }
        tokio::select! {
            () = tokio::time::sleep(ADDRESSES_AGAIN) => {}
            () = stop.cancelled() => break,
        }
    }
    while serving.join_next().await.is_some() {}
}

/// The HTTP server, and beside it until `stop` the link's port and the pipes of the home's relay.
pub async fn serve_with(
    app: &Arc<App>,
    link: LinkPort,
    main: impl std::future::IntoFuture<Output = std::io::Result<()>>,
    stop: tokio_util::sync::CancellationToken,
) -> std::io::Result<()> {
    let outside = outside(app, stop.clone());
    match link.0 {
        Some(port) => {
            let link = helpers::link_serve::serve(app.pc.link.clone(), port, stop.cancelled_owned());
            let (served, linked, ()) = tokio::join!(main.into_future(), link, outside);
            if let Err(error) = linked {
                tracing::warn!("link: the port stopped: {error}");
            }
            served
        }
        None => tokio::join!(main.into_future(), outside).0,
    }
}

/// The panel from outside (docs/plans/self-host-stage3.md, 2.3): the pipes of the home's relay served by the same
/// router as the main port, until `stop`. The helpers' relay link asks for pipes only once this listens.
async fn outside(app: &Arc<App>, stop: tokio_util::sync::CancellationToken) {
    let tls = match helpers::outside::outside_tls(&app.secrets) {
        Ok((tls, _)) => tls,
        Err(error) => {
            tracing::warn!("outside: the hub's outside key is not there, the panel from outside stays off: {error}");
            return;
        }
    };
    let (way, pipes) = tokio::sync::mpsc::channel(helpers::outside::WAITING);
    app.helpers.attach_outside(way);
    let router = crate::app::router(app.clone());
    if let Err(error) = helpers::outside::serve(router, pipes, tls, stop.cancelled_owned()).await {
        tracing::warn!("outside: the pipes stopped: {error}");
    }
}

/// The computer's own voice channel, when its app gave the gateway an ear: a phone's talk silences it for its person
/// (src/links/phone_talk.rs).
pub fn own_channel(app: &App) -> Option<Arc<crate::channel::VoiceChannel>> {
    app.pc.voice.get().cloned()
}

/// What only a computer has for an ear's judging: the screen's «Отвечать голосом», Smart Turn, whose voice it is.
pub use voice::{says_work, turn_model, voice_model};

/// A pretend station or the Turbo beside them (docs/plans/pretend-stations.md): its search and its connections.
pub fn pretend(config: &Config) -> anyhow::Result<Option<crate::config::PretendConfig>> {
    let pretend = config.placement.pretend.clone();
    if let Some(pretend) = &pretend {
        stations::pretend::install(pretend);
    }
    Ok(pretend)
}

/// The pretend parts beside the gateway, once it started.
pub async fn pretend_started(app: &Arc<App>, pretend: Option<crate::config::PretendConfig>) {
    if let Some(pretend) = &pretend {
        links::stations::pretend_entry().await;
        stations::pretend::start(&app.identity, pretend).await;
    }
}

// ── The computer's parts for the handlers (`Uses<…>`, src/links/http.rs) ──

macro_rules! provides {
    ($($field:ident: $ty:ty,)*) => {$(
        impl Provides<$ty> for App {
            fn provide(&self) -> $ty {
                self.pc.$field.clone()
            }
        }
    )*};
}

provides! {
    own_agent: Arc<own_agent::OwnAgent>,
    dictation: Arc<dictation::DictationService>,
    meetings: Arc<meetings::MeetingsService>,
    touch: Arc<touch::TouchService>,
    voice_lab: Arc<voice_lab::VoiceLabService>,
    builtin: Arc<helpers::builtin::BuiltinHelper>,
    models: Arc<models::ModelsService>,
    local_asr: Option<Arc<speech::asr::local::supervisor::LocalAsr>>,
    station_connect: Arc<stations::connect::station_connect::StationConnectService>,
    calls: Arc<calls::CallsService>,
    works: Option<Arc<works::FolderWorks>>,
    sessions: Option<Arc<works::plugs::sessions::SessionSystems>>,
    station_gateway: Arc<placement::watch::StationGateways>,
    moves: Arc<placement::moves::MovesService>,
    clients: Arc<helpers::clients::Clients>,
    link: Arc<helpers::link_serve::LinkServer>,
    dial: Arc<helpers::dial_in::DialIn>,
    dial_out: Arc<helpers::dial_out::DialOut>,
}

impl Provides<home_server::serve::Door> for App {
    fn provide(&self) -> home_server::serve::Door {
        home_server::serve::Door { clients: self.pc.clients.clone(), voice: self.voice.clone() }
    }
}

/// This computer's own Telegram bot for the station's «передай …» (calls).
impl Provides<home_server::serve::OwnBot> for App {
    fn provide(&self) -> home_server::serve::OwnBot {
        home_server::serve::OwnBot(Arc::new(links::calls::SkillsTelegram(self.pc.calls.telegram.clone())))
    }
}

/// The work folders an agent's removal frees (works).
impl Provides<Arc<dyn crate::plugins::routes::AgentSeats>> for App {
    fn provide(&self) -> Arc<dyn crate::plugins::routes::AgentSeats> {
        Arc::new(works::folders::Seats(self.settings.clone()))
    }
}
