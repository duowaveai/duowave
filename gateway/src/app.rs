//! The gateway assembled: its services built in order (config, database, events, secrets, settings, access, then
//! the features on top), the links between them (src/links) and its HTTP routes. A new module adds its service here
//! (a field and a line in `build`), what it asks of the others in src/links, and its routes in `router`. What only a
//! computer has is wired in src/computer, in its turns of `build` (`App::pc`); the station's build has nothing there.
//!
//! The `*.module.ts` and `*.ts` named below are the Node gateway's, removed: git tag `node-gateway-last`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use tokio::net::TcpListener;

use crate::access::AccessService;
use crate::bus::BusFolders;
use crate::characters::CharactersService;
use crate::config::Config;
use crate::connectors::settings::ConnectorSettings;
use crate::connectors::{ConnectorLinks, ConnectorsService};
use crate::core::events::EventBus;
use crate::core::identity::home::{DeviceKind, Identity};
use crate::dialog::brain::BrainService;
use crate::dialog::{BrainSource, DialogService, PersonaService};
use crate::ear::mode::ModeService;
#[cfg(feature = "yandex-station")]
use crate::gateway::protocol::aapi_codec::AapiCodec;
#[cfg(feature = "yandex-station")]
use crate::gateway::uniproxy::{SessionDeps, SessionRegistry};
use crate::health_status::HealthStatusService;
use crate::links;
use crate::live::LiveHub;
use crate::mcp::McpService;
use crate::oauth::OAuthService;
use crate::operations::station_watch::{ActiveSessions, TelegramSender};
use crate::operations::{RetentionService, StationWatch};
use crate::placement::{AvailabilityService, PlacementService};
use crate::platform::http::api::{error_bodies, not_found};
use crate::platform::http::security::{security, AllowedHosts};
use crate::plugins::{CatalogDeps, PackageCatalog, PluginHost, PluginsDeps};
use crate::requests::{ModeSource, RequestsService};
use crate::secrets::SecretsService;
use crate::settings::SettingsService;
use crate::skills::{SkillsDeps, SkillsService};
use crate::speech::{SpeechService, VoiceService};
use crate::stations::{PresenceService, StationsService};
use crate::storage::{Db, StateStore};
use crate::updates::UpdatesService;
use crate::utils::time::now_iso;

pub struct App {
    pub config: Arc<Config>,
    pub db: Arc<Db>,
    pub events: EventBus,
    pub secrets: Arc<SecretsService>,
    pub settings: Arc<SettingsService>,
    /// The networks that count as home: `.env`'s and «Сети дома» (docs/plans/self-host.md, decision 6).
    pub home_networks: Arc<crate::operations::networks::HomeNetworks>,
    /// Who this gateway is (src/core/identity/home.rs): the home it is in, its own id and name.
    pub identity: Arc<Identity>,
    pub access: Arc<AccessService>,
    /// The requests going now and the journal; the `RequestStarter` sessions start requests with.
    pub requests: Arc<RequestsService>,
    /// An ear's request offered to the Thinking that answers its phrase: a station's, the computer's voice channel's
    /// (one request per phrase, whichever ear heard it).
    pub request_offers: Arc<crate::core::requests::RequestOffers>,
    /// The panel's live channel.
    pub live: Arc<LiveHub>,
    pub health: Arc<HealthStatusService>,
    pub connectors: Arc<ConnectorsService>,
    /// Home Assistant, Telegram, LiveKit, SIP, the weather and the news as the panel sets them up.
    pub connector_settings: Arc<ConnectorSettings>,
    /// The names requests may come by: the listed ones and LiveKit's from the panel.
    pub hosts: Arc<AllowedHosts>,
    pub updates: Arc<UpdatesService>,
    /// Alisa's character: the cards and the prompt read on every question.
    pub personas: Arc<PersonaService>,
    /// The model providers from the panel and the choice of models («Мозг»).
    pub brain: Arc<BrainService>,
    /// Sign-ins to outside services instead of their keys (src/oauth): the ones begun and their returns.
    pub oauth: Arc<OAuthService>,
    /// Answers with the model: phrases for speech, the history per device.
    pub dialog: Arc<DialogService>,
    /// The router (src/router): the journal of deals — every answer of a model with its seat, tokens and dollars —
    /// and the models' prices.
    pub router: Arc<crate::router::Router>,
    /// The characters' memory (src/memory): the household graph, the wake-up in the prompt, the «Память» window.
    pub memory: Arc<crate::memory::MemoryService>,
    /// The memory's reflection, the sleep's first part: it thinks the day over at night (src/memory/reflect.rs).
    pub reflection: Arc<crate::memory::reflect::Reflection>,
    /// The night's work in parts (src/sleep): its hour, «Запустить сон сейчас», «За ночь», «Откатить ночь».
    pub sleep: Arc<crate::sleep::SleepService>,
    /// VAD, recognition and a pipeline per voice request.
    pub speech: Arc<SpeechService>,
    /// Whose voice answers, and our own synthesis.
    pub voice: Arc<VoiceService>,
    /// MCP servers: their connections, and the tools the model is offered.
    pub mcp: Arc<McpService>,
    /// Our skills and the router that picks, per request, ours, Yandex's or "not yet".
    pub skills: Arc<SkillsService>,
    /// The plugins (src/plugins): their packages, the admin's choices, the code of those that are on.
    pub plugins: Arc<PluginHost>,
    /// «Выход в интернет» (src/egress): who goes to the internet directly and who through the person's own server.
    pub egress: Arc<crate::egress::Egress>,
    /// The apps' long tasks (src/tasks): what an app started and reports on, for the panel to follow and cancel.
    pub tasks: Arc<crate::tasks::Tasks>,
    /// The plugins' schedules (plugins/schedule.rs): rhythms of their manifests and tasks of their code.
    pub schedules: Arc<crate::plugins::schedule::Scheduler>,
    /// The plugins' pictures (plugins/files.rs).
    pub files: Arc<crate::plugins::files::PluginFiles>,
    /// «Смотри и выбирай»: an app's video with its fork on a page of this gateway (plugins/watch.rs).
    pub watch: Arc<crate::plugins::watch::WatchPages>,
    /// The addresses results' pages are open at now (client/result_pages.rs).
    pub result_pages: Arc<crate::client::result_pages::ResultPages>,
    /// Publishers (capabilities/publish.rs): where a file can go — the gateway's own and the platforms' upload pages.
    pub publishers: Arc<crate::capabilities::publish::Publishers>,
    /// Voices' providers (capabilities/voices.rs): the computer's and the cloud's behind `system/voice`.
    pub voices: Arc<crate::capabilities::voices::Voices>,
    /// A MIDI keyboard for apps (src/midi): the keyboards plugged into this computer, heard while an app listens.
    pub midi: Arc<crate::midi::MidiService>,
    /// The home's devices (src/home/turbo_devices.rs, docs/plans/turbo-devices.md): this gateway's own and its Турбо's,
    /// one `device/<kind>` on the bus each; what this computer gives its home as a Турбо.
    pub house: Arc<crate::home::turbo_devices::HouseDevices>,
    /// «Связи» (src/bus, docs/plans/bus.md): the bus between everything with an address — apps, the gateway's
    /// services, folders, devices — with its one rule, its questions «да» and its journal.
    pub bus: Arc<crate::bus::Bus>,
    /// The computer's screen (src/screen): windows of temporary content — a photo, a video, a sound — the DuoWave app
    /// opens over all the others; `device/screen` on the bus, the brain's `screen_*` tools.
    pub screen: Arc<crate::screen::Screen>,
    /// The packages' catalog and the installer (src/plugins/catalog.rs): one feed for every kind.
    pub catalog: Arc<PackageCatalog>,
    /// Streams the gateway relays for the station: the fallback for one it keeps silent on (gateway/media/stream.rs).
    pub streams: Arc<crate::gateway::media::stream::StreamRelays>,
    /// The workshop (src/plugins/workshop): drafts, the sandbox, the agent, the install.
    pub workshop: Arc<crate::plugins::workshop::Workshop>,
    /// The talk layer (src/talk): the records of works, what the brain knows now.
    pub talk: Arc<crate::talk::TalkLayer>,
    /// The chat (src/talk/chat.rs, docs/plans/own-agent/home-agent.md): a person's general chat and their projects.
    pub chat: Arc<crate::talk::chat::Chat>,
    /// The home's search (docs/architecture/search.md): its sources, the index, the model's `find` and `open`.
    pub search: Arc<crate::search::Search>,
    /// The work systems (talk/systems.rs, docs/plans/work-systems.md): ours and those of the installed cards.
    pub systems: Arc<crate::talk::systems::Systems>,
    /// `/mcp/home` (docs/plans/own-agent.md, stage 1): DuoWave's MCP server for an agent on this computer.
    pub home_line: Arc<crate::mcp::home_line::HomeLine>,
    /// «Свой агент» by its address and key (docs/plans/own-agent/first-version.md): the connections and their tasks.
    pub agent_links: Arc<crate::mcp::agent_link::AgentLinks>,
    /// The home's skills for agents (docs/plans/agent-first.md, §8).
    pub agent_skills: Arc<crate::agent_skills::SkillStore>,
    /// The home's sets (docs/plans/connections.md, §4): their skills, what they brought, their removal.
    pub sets: Arc<crate::sets::SetsService>,
    /// The simple agent (docs/plans/agent-first.md, §5): its door, its engine, its limits.
    pub simple_agent: Arc<crate::agents::simple::SimpleAgent>,
    /// Our Thinking behind the door (docs/plans/thinking.md): the doors of the audio side stand on its switch.
    pub thinking: Arc<crate::thinking::OurThinking>,
    /// The computer's own parts behind those doors («Управление экраном», docs/plans/touch-voice.md): the computer's
    /// switch and the stations' share them, and the chat reads which one «На компьютере …» calls.
    pub own_parts: Arc<crate::thinking::OwnParts>,
    /// The always-on spine (docs/plans/always-on.md): the inbox of events and its worker, the one clock, the outbox.
    pub inbox: Arc<crate::inbox::Inbox>,
    pub worker: Arc<crate::inbox::worker::Worker>,
    pub clock: Arc<crate::clock::Clock>,
    pub outbox: Arc<crate::outbox::Outbox>,
    /// «Распределитель» (docs/plans/always-on.md, section 6): who takes a task and how.
    /// The apps' history (src/plugins/history): every step and version kept by hash; None when its folder cannot be
    /// made — the gateway goes on without it.
    pub history: Option<Arc<crate::plugins::history::History>>,
    /// The characters (src/characters): the built-in ones and the packages', and their voices.
    pub characters: Arc<CharactersService>,
    pub stations: Arc<StationsService>,
    pub presence: Arc<PresenceService>,
    pub station_watch: Arc<StationWatch>,
    pub retention: Arc<RetentionService>,
    /// The language packs' refresh from our server ends with the gateway (`start_language_packs`).
    pub language_packs: tokio_util::sync::CancellationToken,
    /// Where this gateway runs, and its state record (src/placement).
    pub placement: Arc<PlacementService>,
    /// What works where, now (src/placement/availability.rs): the panels and the mode switch ask it.
    pub availability: Arc<AvailabilityService>,
    /// The helpers (src/helpers): the list, the choice of road, the regulator.
    pub helpers: Arc<crate::helpers::Helpers>,
    /// The station's cloud hearing and voice as the panel sets them (src/speech/cloud_speech.rs).
    pub cloud_speech: Arc<crate::speech::cloud_speech::CloudSpeech>,
    /// The station's home server (src/home_server): the helpers' entry `home-computer`, in the old shape.
    pub home_server: Arc<crate::home_server::HomeServerService>,
    /// What only a computer has (src/computer, crates/duowave-pc): the model shop, the voice lab, recognition and the
    /// own voice's server on this computer, the built-in helper and its link, the stations' setup and watch, the moves,
    /// the calls, the works in folders. Nothing in the station's build.
    pub pc: crate::computer::Computer,
    /// The talks through the home's phones (docs/plans/phone-ear.md, stage 2; src/links/phone_talk.rs).
    pub phone_talks: Arc<crate::channel::phone::PhoneTalks>,
    /// The routes the main port serves now (`serve`), for the links' own requests (src/links/helpers.rs): one set for
    /// all: with one of its own for each phone, five phones took 9 MB more (docs/plans/phones-on-a-speaker.md).
    pub served: std::sync::Mutex<std::sync::Weak<Router>>,
    /// The station link (src/gateway/mode, src/gateway/uniproxy): the station's mode, and its live sessions.
    pub modes: Arc<ModeService>,
    #[cfg(feature = "yandex-station")]
    pub sessions: Arc<SessionRegistry>,
    /// The requests into the home by a code, while this gateway is its centre (src/home/join.rs).
    pub joins: Arc<crate::home::join::Joins>,
    /// Where the hub is and its move (docs/plans/self-host.md, 2.3–2.4).
    pub hub_move: Arc<crate::home::hub_move::HubMove>,
    /// When this gateway started: uptime, and the stations' «reconnecting».
    pub started: Instant,
    pub started_at: String,
}

impl App {
    /// What runs once the services are built and before the first request, as the Node gateway's module starts
    /// did: the update checks, the model catalog seeded and the stored choices restored. The program and the
    /// desktop app both call it after `build`.
    pub async fn start(self: &Arc<Self>) -> anyhow::Result<()> {
        // The built-in agent's skill reads this home's «Рецепты», a newer one from the catalog at its next start.
        #[cfg(feature = "pc")]
        self.pc.own_agent.set_packages_dir(self.plugins.packages_dir().to_path_buf());
        #[cfg(feature = "pc")]
        self.pc.own_agent.set_skills(&self.agent_skills);
        // The language packs before anything hears a phrase.
        self.start_language_packs();
        // The event log (docs/plans/course-and-lessons.md): what the parts queue is written once a second and kept
        // within its size hourly.
        crate::course::spawn_flusher(&self.db);
        // «Выход в интернет» first: its routes stand and its entry for the apps' programs runs before any app starts.
        self.egress.start().await;
        // Background work the stations need: the records' sync listener, the presence tracker, the offline watch,
        // the journal retention.
        self.stations.start();
        self.presence.start();
        // An app that keeps each person's own asks who is in the home (plugins/person.rs): the home's hub knows.
        {
            let parts = crate::links::http::home_parts(self);
            self.plugins.set_people(Arc::new(move || parts().and_then(|parts| crate::home::join::people(&parts))));
        }
        // The devices of the home: the panel's top line hears when they move.
        crate::home::watch(&self.events);
        // The home's character and its voice: the Турбо that speaks hears it (stage 2).
        crate::home::character::watch(&self.events, crate::links::http::home_parts(self));
        // The character's voice up on the Турбо: the station switches to the computer's voice by itself (item 70).
        let weak = Arc::downgrade(self);
        crate::helpers::home_voice::watch_follow(&self.events, move || {
            weak.upgrade().map(|app| crate::platform::http::Provides::provide(&app))
        });
        // What the home chose for a computer that was away: given once it is on the line again.
        let weak = Arc::downgrade(self);
        crate::helpers::computer::watch(&self.events, move || {
            let app = weak.upgrade()?;
            Some((crate::platform::http::Provides::provide(&*app), crate::platform::http::Provides::provide(&*app)))
        });
        // Who hears and who speaks: the phones and the panels hear that the list is another.
        crate::helpers::choices::watch(&self.events);
        // «Обновить всё»: device after device, and on after this gateway's own update.
        let weak = Arc::downgrade(self);
        crate::updates::home::watch(&self.events, move || {
            let app = weak.upgrade()?;
            Some((crate::platform::http::Provides::provide(&*app), crate::platform::http::Provides::provide(&*app)))
        });
        crate::home::telegram::watch(&self.events, crate::links::http::home_parts(self));
        crate::home::telegram::read_messages(crate::links::http::home_parts(self), &self.inbox, &self.skills);
        crate::home::copy::watch(&self.events, crate::links::http::home_parts(self));
        // «Поиск дома» (docs/plans/home-setup-flow.md, stage 6): a computer or a server says what it is on the home
        // network (src/computer).
        self.pc.announce(self);
        // The apps' faces here, their code on the Турбо (stage 5б).
        crate::home::apps::watch(&self.events, crate::links::http::home_parts(self));
        // A second station as the centre's ear: its copy of the home (stage 4).
        crate::home::ear::start(crate::links::http::home_parts(self));
        // The station's own way out (operations/network_watch.rs): its Wi-Fi drops seen and kept for «Состояние дома»,
        // and the phrase it says at once without it, recorded while it had it (gateway/uniproxy/offline_phrase.rs).
        #[cfg(feature = "station")]
        {
            crate::operations::network_watch::start(self.config.skills.state_dir.as_deref());
            crate::gateway::uniproxy::offline_phrase::init(self.config.skills.state_dir.as_deref());
        }
        // Where the gateway runs: the safety net's news on the station, the watch over the station's gateway here.
        self.placement.start();
        // The settings revision counted anew after a change: the home's copy follows within seconds.
        self.placement.watch_revision();
        // A computer's: Windows' reach to the log, the built-in helper; then the helpers; then a Turbo that moved found
        // again, the stations' gateways watched and their live channels relayed (src/computer).
        self.pc.before_helpers();
        self.helpers.start();
        self.pc.after_helpers(self);
        self.station_watch.start();
        self.retention.start();
        // The old deals and their days cleaned: now and daily.
        self.router.start();
        // The works in folders: old works, journals and copies cleaned.
        self.pc.clean();
        // A pretend station takes no update: the station's build would replace this computer's program.
        if !self.config.placement.pretend.as_ref().is_some_and(crate::config::PretendConfig::is_station) {
            self.updates.spawn_checks();
            // On the station: what an update left, and a trial of a new version from memory (src/updates/trial.rs).
            self.updates.start_on_station();
        }
        // The reminders' scheduler and the routes' listener.
        self.skills.start();
        // The chat writes the talk and the works' lines as they happen, and folds old days (src/talk/chat.rs).
        self.chat.start();
        // An app that answered a request shows its desk card under the answer (docs/plans/landing-chat-tasks.md §4.3).
        crate::client::app_cards::start(&self.events, self.chat.clone(), self.plugins.clone());
        // The search's index gets what was there before it, once, in the background (docs/architecture/search.md).
        self.search.fill_later();
        // A new chat (the update made its tables) starts with the last week of the journal: the talk is not empty.
        let query = crate::requests::HistoryQuery { limit: Some(200.0), ..Default::default() };
        if let Ok(views) = self.requests.history(&query) {
            let brought = self.chat.import_journal(&views, crate::utils::time::now_ms());
            if brought > 0 {
                tracing::info!(target: "chat", "the chat begins with {brought} requests of the journal's last week");
            }
        }
        // The plugins' idle unloading and the events they follow; their schedules' tick.
        self.plugins.start();
        // The shelf (docs/plans/widgets-apps.md, stage 6): «Рецепты» take a newer signed version from the catalog by
        // themselves.
        self.catalog.spawn_shelf();
        // The apps' long tasks: a cancel nobody answered, an app that fell silent, results kept long enough.
        self.tasks.watch();
        self.schedules.start();
        // The always-on spine (docs/plans/always-on.md): the outbox first, so what turns say goes out; the inbox's
        // turns cut by the stop go again; the worker and the clock; then a contact's message goes into the inbox.
        self.outbox.start();
        let given_up = self.inbox.restart(crate::utils::time::now_ms());
        if !given_up.is_empty() {
            tracing::info!(target: "inbox", "{} event(s) that must not run twice were cut by the stop", given_up.len());
            // A line to the person each: it may have acted already (section 10).
            crate::talk::messages::cut_by_restart(&self.outbox, &given_up);
        }
        self.worker.start();
        self.clock.start();
        // The works the stop cut (section 10): held from the start. One that resumes its own session goes on as soon as who
        // does it is there; once the helpers and the speakers had their minute, a thing of the workshop is asked about.
        self.talk.hold_cut();
        tokio::spawn(self.talk.clone().go_on_as_they_come());
        {
            let talk = Arc::downgrade(&self.talk);
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                if let Some(talk) = talk.upgrade() {
                    talk.restarted().await;
                }
            });
        }
        // The bot's messages: into the inbox, or, on a computer running the home's bot for a station centre, kept for
        // the centre while it reads them (section 12).
        let entry = crate::talk::messages::entry(&self.inbox);
        self.skills.calls.set_entry(crate::talk::messages::entry_for_home(entry, crate::talk::messages::for_centre()));
        // An app came into force: its first data rhythm runs now, not at the next tick (plugins/schedule.rs, `soon`).
        let schedules = Arc::downgrade(&self.schedules);
        self.events.on("plugins.schedules", move |event| {
            if let crate::core::events::GatewayEvent::PackagesChanged { change, .. } = event.as_ref() {
                if crate::plugins::schedule::Scheduler::brings_into_force(change) {
                    if let Some(schedules) = schedules.upgrade() {
                        schedules.soon();
                    }
                }
            }
        });
        // The catalog read or its sources changed: the connection cards are read again at once, and a row whose card is
        // newer takes its changes (docs/plans/connections.md, §1 «Updates»). A change of the connections agents can
        // use: the boxes write the sets' `~~` blocks again (§4).
        {
            let (mcp, skills) = (Arc::downgrade(&self.mcp), Arc::downgrade(&self.agent_skills));
            let mut events = self.events.subscribe();
            tokio::spawn(async move {
                use crate::core::events::GatewayEvent;
                use tokio::sync::broadcast::error::RecvError;
                let mut seen: Option<Vec<crate::agent_skills::Connected>> = None;
                loop {
                    let catalog = match events.recv().await {
                        Ok(event) => match &*event {
                            GatewayEvent::PackagesCatalog { .. } => true,
                            GatewayEvent::McpChanged { .. } => false,
                            _ => continue,
                        },
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => return,
                    };
                    let Some(mcp) = mcp.upgrade() else { return };
                    if catalog {
                        mcp.cards_changed();
                        continue;
                    }
                    let now = mcp.connected();
                    if seen.as_ref().is_some_and(|seen| *seen != now) {
                        if let Some(skills) = skills.upgrade() {
                            skills.connections_changed();
                        }
                    }
                    seen = Some(now);
                }
            });
        }
        // The keyboards: the system's news of them first (a Mac), then the list and the keeper of idle ports.
        self.midi.start();
        // The home's devices keep what they saw at the Турбо: at each change of the helpers and every half minute
        // (a keyboard plugged into a Mac changes its status, not the helpers' list).
        {
            let app = Arc::downgrade(self);
            let mut events = self.events.subscribe();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
                loop {
                    tokio::select! {
                        event = events.recv() => match event {
                            Ok(event) if !matches!(&*event, crate::core::events::GatewayEvent::HelpersChanged { .. }) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                            _ => {}
                        },
                        _ = tick.tick() => {}
                    }
                    let Some(app) = app.upgrade() else { return };
                    app.house.remember();
                    // A Турбо's keyboard at home: «MIDI-клавиатура» works through the centre (docs/plans/turbo-devices.md).
                    let turbo_midi =
                        app.house.ready("midi").iter().any(|place| place.place != crate::home::turbo_devices::HERE);
                    if app.availability.set_turbo_midi(turbo_midi) {
                        app.availability.recheck();
                    }
                }
            });
        }
        // The bus follows the settings and the apps removed; the folders' `tmp/` and bin are cleaned every hour.
        self.bus.start();
        if self.config.data_dir.is_some() {
            if let Some(files) = self.bus.files() {
                files.places().prepare();
                if let Some(folders) = files.folders() {
                    folders.apply();
                }
                if let Some(drives) = files.drives() {
                    drives.start();
                }
                let places = files.places().clone();
                tokio::spawn(async move {
                    let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
                    loop {
                        tick.tick().await;
                        let places = places.clone();
                        let removed = tokio::task::spawn_blocking(move || places.sweep()).await.unwrap_or(0);
                        if removed > 0 {
                            tracing::info!(target: "bus", "files: {removed} old file(s) cleaned from tmp/ and the bin");
                        }
                    }
                });
            }
        }
        // The apps' history: what is on disk and not in it yet, recorded; its cleaning once a day and the station's
        // sending to the computer.
        if let Some(history) = &self.history {
            history.start();
        }
        // The night's work: at its hour, when a part that is on has work.
        self.sleep.start();
        // The packages' characters in the table, their voices in the voice lab; followed as packages come and go.
        self.characters.start();
        // The subscription's hearing and voice follow the account: the voices read, the parts that come by themselves.
        crate::links::subscription::start(self);
        // The talk layer's constant phrases in our own voice, kept ahead: now and whenever the voice changes.
        self.warm_phrases();
        {
            let me = Arc::downgrade(self);
            self.events.on("talk.phrases", move |event| {
                if let (Some(app), crate::core::events::GatewayEvent::VoiceChanged { .. }) =
                    (me.upgrade(), event.as_ref())
                {
                    app.warm_phrases();
                }
            });
        }
        // The station link: the skills speak through the live stations; a mode switch reconnects them.
        #[cfg(feature = "yandex-station")]
        self.sessions.start();
        // A computer's: the voice lab, the calls, the shop, recognition and the own voice's server here.
        self.pc.start().await?;
        // The hub's move: what an install or a step-down at this start did, and the old hub paired as a Турбо.
        self.hub_move.after_start();
        Ok(())
    }

    /// The language pack's constant phrases synthesized ahead in our own voice, in the background (only while our
    /// voice speaks: Alice's needs none).
    fn warm_phrases(&self) {
        let Some(own) = self.voice.own_speech().cloned() else { return };
        if self.voice.for_computer().is_none() {
            return;
        }
        let prompt = self.personas.system_prompt_for(None, crate::dialog::Channel::Station).text;
        let pack = crate::talk::pack::of(crate::memory::text::lang_of(&prompt));
        let texts: Vec<String> = pack.ahead().into_iter().map(str::to_string).collect();
        tokio::spawn(async move { own.warm(&texts, &tokio_util::sync::CancellationToken::new()).await });
    }

    /// Every service, in order. The database is migrated here. Runs inside a tokio runtime: services start their
    /// listeners on the bus and their timers here.
    pub fn build(config: Config) -> anyhow::Result<Arc<App>> {
        // The computer's floor says it is here (the program said it at its start; a test's gateway says it now).
        crate::computer::install();
        let config = Arc::new(config);
        // Where the program lies on the station's disk, for the floors below (the apps' storage reserve).
        crate::core::build::station_program_by(|| crate::placement::station_fs::StationFs::real().program_on_disk());
        let state_dir = config.skills.state_dir.clone();
        // The hub's move (docs/plans/self-host.md, 2.3), before the database opens: an old hub that saw the new one
        // steps down; a new hub puts the home it took in place. Either keeps its own database when anything fails.
        if let Some(dir) = state_dir.as_deref() {
            if let Err(why) = crate::home::hub_install::step_down_at_start(dir, &config) {
                tracing::error!("hub: the step-down did not happen: {why}");
            }
            if let Err(why) = crate::home::hub_install::install_at_start(dir, &config) {
                tracing::error!("hub: the home taken in was not put in place: {why}");
            }
        }
        let db = Arc::new(Db::open(state_dir.as_deref())?);
        // A start while a move of the hub waits for the new hub: the home is held before any background work begins
        // (`HubMove::after_start` goes on waiting).
        if state_dir.as_deref().and_then(crate::home::hub_install::waiting).is_some() {
            db.hold(true);
        }
        if let Some(file) = db.file() {
            tracing::info!("database: {} ({} migration(s) applied)", file.display(), db.applied_migrations());
        }
        // The simple agent's runs (migration 0028): a task a stop cut goes on from its last step.
        crate::agents::runs::set(crate::agents::runs::Runs::open(db.clone()));
        // What the removed parts left (docs/plans/agent-first.md, stage 5): cleaned once, then nothing to find.
        crate::first::clean_old_rows(&db);
        if let Some(backup) = db.backup() {
            tracing::info!("database copied before the migrations: {}", backup.display());
        }
        let events = EventBus::new();
        // The secrets' key: in this Mac's Keychain for the desktop app on a Mac, else in its file beside the database.
        let key_place = if config.app.secrets_in_keychain {
            crate::secrets::KeyPlace::Keychain
        } else {
            crate::secrets::KeyPlace::File
        };
        // SECRETS_KEY_FILE: in a file apart from the database (docs/plans/self-host.md, stage 1), read only.
        let secrets = Arc::new(match &config.app.secrets_key_file {
            Some(file) => {
                let beside = state_dir.as_deref().map(|dir| dir.join(crate::secrets::secret_box::KEY_FILE));
                if let Some(beside) = beside.filter(|beside| beside.exists() && beside != file) {
                    tracing::warn!(
                        "secrets: the key is read from {} (SECRETS_KEY_FILE), and an old key file is still beside the \
                         database: {}. Delete it once the gateway runs: whoever has the data volume has the secrets",
                        file.display(),
                        beside.display()
                    );
                }
                SecretsService::opened_from(db.clone(), file)?
            }
            None => SecretsService::opened(db.clone(), state_dir.as_deref(), key_place)?,
        });
        // Settings the other gateway of the pair sent (src/placement/transfer.rs): applied before anything reads them.
        if let Some(dir) = state_dir.as_deref() {
            let station = crate::core::build::Profile::for_role(config.placement.role.as_deref()).station;
            let pictures = crate::plugins::files::root_of(&config.data_dir);
            // A move's characters and own sources first (placement/carry.rs, item 43): the package is applied after.
            crate::placement::transfer::take_carried(
                dir,
                &config.plugins.packages_dir,
                &config.plugins.catalog_dir,
                &db,
            );
            crate::placement::transfer::apply_incoming(dir, &db, &secrets, station, Some(&pictures));
        }
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let home_networks =
            Arc::new(crate::operations::networks::HomeNetworks::new(config.gateway.debug_api_allow.clone()));
        if let Some(added) = settings.get(&crate::settings::definitions::HOME_NETWORKS, None) {
            home_networks.set_added(&added);
        }
        // A new home's first language: the system's, as the desktop app named it, else English (`locale::seed_first`),
        // so nothing is said in another language before the panel's first sign-in. Then the home's language for the
        // gateway's own words (src/locale/text.rs).
        let fresh = db
            .with(|c| c.query_row("SELECT count(*) FROM users", [], |row| row.get::<_, i64>(0)))
            .is_ok_and(|n| n == 0);
        let named = std::env::var(crate::locale::SYSTEM_LANGUAGE_ENV).ok();
        if let Some(code) = crate::locale::seed_first(&settings, fresh && config.app.first_language, named.as_deref()) {
            tracing::info!("a new home: its first language is {code}");
        }
        crate::locale::text::remember_household(crate::locale::spoken(&settings));
        // The home's time zone, when one is chosen: every clock of the gateway keeps to it.
        crate::dialog::llm::limits::follow_zone(&settings, &events);
        // Who this gateway is: its home and itself, made when missing — after the other gateway's package, which may
        // bring the home, and before the audit log listens (nobody made them).
        let identity = Arc::new(Identity::new(
            settings.clone(),
            secrets.clone(),
            db.clone(),
            DeviceKind::of(crate::core::build::Profile::for_role(config.placement.role.as_deref())),
            events.clone(),
        ));
        if let Err(error) = identity.ensure() {
            tracing::error!("identity: the home and this gateway's id are not made: {error}");
        }
        // What only a computer has (src/computer), made in its turns below: first this computer as a helper (stage
        // 7) — who it helps, and its side of the link.
        let base =
            crate::computer::Base { config: &config, db: &db, settings: &settings, secrets: &secrets, events: &events };
        let mut pc = crate::computer::Building::new();
        pc.link(&base);
        // The old «Домашний сервер» into the helpers' list (and back, for a rollback): before anything reads the
        // placement.
        crate::helpers::door::at_start(&config, &settings, &secrets);
        // «Выход в интернет» (src/egress): its routes are read by every HTTP client; decided before anything goes out.
        let egress =
            crate::egress::Egress::new(config.clone(), db.clone(), settings.clone(), secrets.clone(), events.clone());
        // Alice's road to Yandex goes by its decisions (src/gateway/yandex: the Station's adapter asks through a trait).
        #[cfg(feature = "yandex-station")]
        crate::gateway::yandex::yandex_session::set_road(Arc::new(links::stations::EgressRoad));
        // «Связи» (src/bus): made before what registers on it; each kind of participant joins as it stands.
        let bus = crate::bus::Bus::new(crate::bus::BusDeps {
            db: db.clone(),
            settings: settings.clone(),
            events: events.clone(),
            keep_lines: if cfg!(feature = "station") {
                crate::bus::journal::STATION_LINES
            } else {
                crate::bus::journal::COMPUTER_LINES
            },
        });
        let access = Arc::new(AccessService::new(db.clone(), events.clone(), settings.clone(), &secrets)?);
        // The desktop app's own window signs in by its key, as this computer's owner (docs/plans/onboarding-computer.md,
        // part K); without the key (a server, Docker, the speaker) the first setup asks for a password as before.
        if let Some(key) = config.app.window_key.clone() {
            access.set_window_key(key);
        }
        access.start();
        // The connectors the panel sets up (src/connectors/settings.rs): .env seeds the ones never stored, once.
        let connector_settings = Arc::new(ConnectorSettings::new(
            &config.connectors,
            settings.clone(),
            secrets.clone(),
            events.clone(),
            config.calls.telegram_inbox.clone(),
        ));
        let hosts = Arc::new(AllowedHosts::new(config.app.allowed_hosts.clone()));
        links::connectors::follow_livekit_hosts(&connector_settings, &hosts);
        // The station's mode (src/gateway/mode), read by the requests, /health and the connectors. Its view says whose
        // voice speaks, so the voice is built here, before them.
        let voice = Arc::new(VoiceService::new(&config.gateway, events.clone()));
        // Ready phrases in the household's own voice, kept on disk (src/speech/tts/phrase_cache.rs).
        let phrases = config
            .data_dir
            .as_ref()
            .map(|dir| Arc::new(crate::speech::tts::phrase_cache::PhraseCache::new(dir.join("phrases"))));
        if let (Some(phrases), Some(own)) = (&phrases, voice.own_speech()) {
            own.set_cache(phrases.clone());
        }
        // Where the gateway runs and what works there (src/placement): the mode switch asks the registry.
        let profile = crate::core::build::Profile::for_role(config.placement.role.as_deref());
        let placement = Arc::new(PlacementService::new(
            profile,
            config.clone(),
            db.clone(),
            secrets.clone(),
            settings.clone(),
            events.clone(),
        ));
        let availability = AvailabilityService::new(&config, profile, events.clone());
        availability.set_placement(placement.clone());
        // The cloud hearing and voice as the panel sets them (src/speech/cloud_speech.rs): read on every use. The
        // station goes to them after its helpers; a computer only as its person chose (docs/plans/onboarding-computer.md,
        // parts D and E, the setting `computer_speech`).
        let cloud_speech = Arc::new(crate::speech::cloud_speech::CloudSpeech::new(
            settings.clone(),
            secrets.clone(),
            config.speech.asr.clone(),
            config.gateway.tts.own.clone(),
            true,
        ));
        // DuoWave's voice keeps the words of a budget's end ahead in the same store (stage 2 of the subscription).
        if let Some(phrases) = &phrases {
            cloud_speech.set_phrases(phrases.clone());
        }
        voice.set_cloud(cloud_speech.clone());
        if profile.station {
            availability.set_cloud(cloud_speech.clone());
        } else {
            voice.set_computer(settings.clone());
        }
        // The helpers: their state feeds what works where and /health; a station's voice goes through them first.
        let helpers = crate::helpers::Helpers::new(
            config.clone(),
            settings.clone(),
            secrets.clone(),
            events.clone(),
            profile,
            identity.clone(),
        );
        availability.set_helpers(helpers.clone());
        placement.set_home_server(helpers.clone());
        // The device's state for the apps (`system/device`, operations/device_state.rs): this machine's reading and who
        // it is in the home; the other devices from the looks the links already take — the computer's at its station's
        // /health, the centre's at its Turbo's status.
        {
            use crate::operations::device_state::{DeviceState, Machine, Me};
            let storage = config
                .data_dir
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from(if profile.station { "/data" } else { "." }));
            let label = profile.station.then(|| "/data".to_string());
            let state = DeviceState::new(Box::new(Machine::new(storage, label, Instant::now())));
            let (who_identity, who_settings) = (Arc::downgrade(&identity), Arc::downgrade(&settings));
            let who_placement = Arc::downgrade(&placement);
            let station = profile.station;
            state.set_who(Arc::new(move || {
                let me = who_identity.upgrade().and_then(|identity| identity.gateway());
                let roles = if station {
                    let ear = who_settings
                        .upgrade()
                        .is_some_and(|settings| settings.get(&crate::home::ear::HOME_EAR, None).is_some());
                    vec![if ear { "ear" } else { "centre" }]
                } else {
                    // A computer whose station runs a gateway of its own helps that centre: its Turbo.
                    let turbo = who_placement
                        .upgrade()
                        .is_some_and(|placement| placement.computer().is_some_and(|computer| computer.turbo()));
                    vec![if turbo { "turbo" } else { "centre" }]
                };
                Me {
                    id: me.as_ref().map(|me| me.id.clone()).unwrap_or_default(),
                    name: me.map(|me| me.name).unwrap_or_else(|| crate::tr!(services::this_device)),
                    kind: if station { "station" } else { "computer" },
                    roles,
                }
            }));
            let others_helpers = Arc::downgrade(&helpers);
            let others_placement = Arc::downgrade(&placement);
            state.set_others(Arc::new(move || {
                let mut found: Vec<serde_json::Value> = Vec::new();
                // The computer's stations, as their /health says.
                if let Some(placement) = others_placement.upgrade() {
                    if let Some(computer) = placement.computer() {
                        found.extend(computer.device_states());
                    }
                }
                if let Some(helpers) = others_helpers.upgrade() {
                    for entry in helpers.list().into_iter().filter(|entry| entry.enabled && !helpers.is_self(entry)) {
                        let Some(remote) = helpers.looked(&entry.id) else { continue };
                        if let Some(mut state) = remote.status().and_then(|status| status.device) {
                            state["reachable"] = remote.up().into();
                            found.push(state);
                        }
                    }
                }
                found
            }));
            crate::operations::device_state::set_shared(state);
        }
        // Our voice through the helpers on every gateway: a computer's own first (its built-in helper), the regulator
        // over a cloud one; only a station leans on them for its «Голос» window (`HomeVoice::leans`).
        voice.set_home(helpers.clone());
        // «Свой» on the station stands on the cloud's hearing and voice while no helper gives them.
        if profile.station {
            helpers.set_cloud(cloud_speech.clone());
        }
        // The old «Домашний сервер», now the helpers' entry `home-computer`, for the code and the routes that ask it.
        let home_server = crate::home_server::HomeServerService::over(helpers.clone());
        let mode_service = Arc::new(ModeService::new(
            config.gateway.mode,
            settings.clone(),
            events.clone(),
            voice.clone(),
            availability.clone(),
        ));
        // The computer's microphone holds «Своё» (src/talk/input.rs), whatever mode was stored.
        crate::talk::input::hold_at_start(&mode_service, &settings, profile.station);
        // A device the hub moved away from (docs/plans/self-host.md, 2.3): the stations whose voice still comes here
        // are never answered from the home it gave away. Those whose voice went to Yandex are the usual Alice.
        if let Some(moved) = settings.get(&crate::home::hub_install::HUB_MOVED, None) {
            mode_service.moved_away(&moved.to_name, moved.alice);
        }
        let modes: Arc<dyn ModeSource> = mode_service.clone();
        availability.set_modes(modes.clone());
        // The gateway's own switch out of «Свой» and back, as its helpers go and come.
        helpers.set_modes(mode_service.clone());
        // The station by itself in «Свой» on the cloud's hearing and voice: one gone (off in its panel, the key
        // removed) — «Свой» gives way to «Шлюз» rather than stay deaf or mute (docs/plans/speaker-alone.md).
        if profile.station && tokio::runtime::Handle::try_current().is_ok() {
            let (modes, registry) = (mode_service.clone(), availability.clone());
            events.on("cloud-svoi", move |event| {
                let crate::core::events::GatewayEvent::AvailabilityChanged { features } = &*event else { return };
                // With helpers their watch leaves and brings back «Свой» itself (src/helpers).
                let alone = registry.context().placement == crate::core::availability::Placement::Station;
                let own = modes.current() == crate::settings::definitions::PanelMode::Own;
                if !alone || !own || !features.iter().any(|id| id == "mode.own") {
                    return;
                }
                let Some(state) = registry.get("mode.own").filter(|state| !state.on()) else { return };
                match modes.leave_by_itself(
                    crate::settings::definitions::PanelMode::Own,
                    crate::settings::definitions::PanelMode::Gateway,
                    &state.reason,
                ) {
                    Ok(true) => tracing::warn!("mode: «Свой» → «Шлюз» by itself: {}", state.reason),
                    Ok(false) => {}
                    Err(error) => tracing::warn!("mode: «Свой» not left: {}", error.message),
                }
            });
        }
        availability.start(&events);
        let requests = RequestsService::new(db.clone(), events.clone(), settings.clone(), modes.clone());
        requests.start();
        let live = LiveHub::new(requests.clone());
        live.start(&events);
        let health = Arc::new(HealthStatusService::new(modes.clone()));
        health.set_placement(placement.clone());
        health.set_gate(availability.clone());
        health.set_identity(identity.clone());
        let updates = Arc::new(UpdatesService::new(&config, events.clone()));
        // A move of the hub holds the home: an urgent release waits, its restart would cut the move.
        updates.hold_by(db.clone());
        if profile.station {
            updates.set_station(placement.managed_by());
        }
        let personas = Arc::new(PersonaService::new(&config.dialog, db.clone(), settings.clone(), events.clone())?);
        let memory =
            Arc::new(crate::memory::MemoryService::new(db.clone(), settings.clone(), events.clone(), personas.clone()));
        let brain = Arc::new(BrainService::new(
            config.dialog.clone(),
            db.clone(),
            settings.clone(),
            secrets.clone(),
            events.clone(),
        )?);
        // «Мозг» knows the helpers (docs/plans/home-and-helpers.md, stage 4): each helper with a model has its row, a
        // chosen model whose helper is away gives way at once, and the gateway sets a backup by itself where it keeps
        // its own settings.
        brain.set_helpers(helpers.clone());
        {
            let placement = placement.clone();
            brain.set_owner(Arc::new(move || placement.owns_settings()));
        }
        // A model whose VPN does not answer now («Выход в интернет», published since `Egress::new`) stands in for
        // nobody: not for an away helper's model, not as the gateway's own backup.
        brain.set_refusals(Arc::new(|provider| crate::egress::refused_row(&format!("provider:{provider}"))));
        if let Err(error) = brain.keep_helper_models() {
            tracing::warn!("brain: the helpers' models are not kept: {}", error.message);
        }
        brain.keep_backup();
        {
            use crate::core::events::GatewayEvent;
            // The rows follow the helpers; a row a choice kept goes once no choice answers with it; a helper up, or one
            // away (the next helper is wanted then), gets the list asked that it could not give before.
            let models = Arc::downgrade(&brain);
            events.on("helper-models", move |event| {
                let follows = match &*event {
                    GatewayEvent::HelpersChanged { .. } | GatewayEvent::HelperUp { .. } => true,
                    GatewayEvent::HelperDown { .. } => true,
                    GatewayEvent::BrainChanged { change, .. } => change == "choice" || change == "choice.auto",
                    _ => false,
                };
                if let Some(brain) = models.upgrade().filter(|_| follows) {
                    if let Err(error) = brain.keep_helper_models() {
                        tracing::warn!("brain: the helpers' models are not kept: {}", error.message);
                    }
                }
            });
            let backup = Arc::downgrade(&brain);
            events.on("brain-backup", move |event| {
                let looks_again = match &*event {
                    GatewayEvent::BrainChanged { change, .. } => change != "backup.auto",
                    GatewayEvent::HelpersChanged { .. } => true,
                    GatewayEvent::SettingsChanged { key, .. } => key == crate::settings::definitions::AWAY.key,
                    _ => false,
                };
                if let Some(brain) = backup.upgrade().filter(|_| looks_again) {
                    brain.keep_backup();
                }
            });
        }
        // The cloud's hearing and voice learn of the account: DuoWave can serve them from here on (stage 2).
        links::subscription::link(&cloud_speech, &brain);
        // The home's account at DuoWave (docs/plans/cloud-subscription.md, stage 1): asked at the start, and from
        // then on by the contract's rules. Without a provider of DuoWave nothing is asked.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(crate::dialog::brain::keep_account(Arc::downgrade(&brain)));
        }
        // The services' lists of models follow what they offer: a minute after the start and once a day, looked at every
        // hour.
        {
            let brain = Arc::downgrade(&brain);
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    // The start itself goes first.
                    let start = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
                    let mut hours = tokio::time::interval_at(start, std::time::Duration::from_secs(60 * 60));
                    hours.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                    loop {
                        hours.tick().await;
                        let Some(brain) = brain.upgrade() else { return };
                        brain.refresh_lists(chrono::Utc::now()).await;
                    }
                });
            }
        }
        // A sign-in's return comes to the address a browser on this computer reaches the gateway at.
        let oauth = Arc::new(OAuthService::new(config.app.public_port.unwrap_or(config.app.port), secrets.clone()));
        duowave_brain::oauth::page::set_in_app(config.placement.managed_by.as_deref() == Some("desktop"));
        let source: Arc<dyn BrainSource> = brain.clone();
        let dialog = Arc::new(DialogService::new(config.dialog.clone(), personas.clone(), Some(source)));
        dialog.attach_memory(memory.clone());
        // The journal of deals and the prices (src/router): what each answer of a model cost; the model of .env is
        // priced by its kind and address.
        let router = crate::router::Router::new(
            db.clone(),
            settings.clone(),
            events.clone(),
            crate::router::pool::EnvModel { kind: config.dialog.provider, base_url: config.dialog.base_url.clone() },
        );
        // The sleep and its first part, the reflection: off until the owner turns it on.
        let reflection =
            Arc::new(crate::memory::reflect::Reflection::new(memory.clone(), settings.clone(), brain.clone()));
        // The router's door: every answer's model and the memory's night go through it (src/router).
        dialog.attach_router(router.clone());
        reflection.attach_router(router.clone());
        // Whether DuoWave's models are paid by the home's subscription there (core/account.rs).
        router.attach_account(brain.board());
        let sleep = Arc::new(crate::sleep::SleepService::new(db.clone(), settings.clone(), events.clone()));
        sleep.register(reflection.clone());
        // «Уроки работ»: the work folders' lessons from the day's events, on a computer, off until the owner turns it
        // on (docs/plans/course-and-lessons.md, section 4).
        if !profile.station {
            sleep.register(Arc::new(crate::sleep::work_lessons::WorkLessons::new(
                memory.clone(),
                reflection.clone(),
                settings.clone(),
            )));
        }
        // Thinking's night part: the places' usual tools from the turns' lines (docs/plans/thinking.md, §4).
        sleep.register(Arc::new(crate::thinking::usual::UsualPart {
            lines: requests.clone(),
            settings: settings.clone(),
        }));
        // «Чутьё учится»: examples and threshold moves for «Чутьё» and the open window from what people corrected, by
        // plain rules over the event log; off until the owner turns it on (stage 7 of
        // docs/plans/agent-first-decisions.md). On a station too: «Чутьё» decides there as well.
        sleep.register(Arc::new(crate::sleep::sense_lessons::SenseLessons::new(settings.clone(), db.clone())));
        // A computer's heavy part: recognition on it, the own voice's server, the built-in helper (src/computer).
        pc.heavy(&base, profile, &identity, &voice, &helpers, &brain);
        // Recognition goes the helpers' way (src/home_server/chain.rs): this computer's own parts first, then the helpers
        // of the list, then the cloud while the regulator lets it out — else Yandex.
        // On the station the cloud is the panel's (src/speech/cloud_speech.rs), read on every request; on a computer
        // the .env's, or the panel's as its person chose it (first, or while the model downloads).
        let chain = if profile.station {
            crate::home_server::chain::station_chain(cloud_speech.clone(), helpers.clone())
        } else {
            crate::home_server::chain::computer_chain(
                cloud_speech.clone(),
                &config.speech.asr,
                settings.clone(),
                helpers.clone(),
            )
        };
        let speech = SpeechService::with_recognizer(config.speech.clone(), Some(Arc::new(chain)));
        // The gains the stations' wake words picked outlive a restart: a request without one starts from them.
        let speech = Arc::new(speech.keeping_wake_word_gains(StateStore::open(db.clone(), "wake_word_gain")));
        speech.start(&events);
        let mcp = McpService::new(
            db.clone(),
            secrets.clone(),
            events.clone(),
            &config,
            links::connectors::home_assistant_url(&connector_settings),
        );
        // The servers that are on connect at the start (a build outside a runtime, a sync test, connects nothing).
        if tokio::runtime::Handle::try_current().is_ok() {
            mcp.start_all();
        }
        let stations = Arc::new(StationsService::new(db.clone(), events.clone(), config.gateway.station_pairing)?);
        let presence = Arc::new(PresenceService::new(stations.clone(), events.clone()));
        // A computer's stations: the connect over SSH, the voice lab, its watch over their gateways, the moves
        // (src/computer).
        pc.stations(&base, &access, &stations, &updates, &placement);

        // ── Links between the modules (src/links): what each asks of the others, as the Nest modules injected one
        // service into another. ──

        // The panel's live channel (live.module.ts) says in its hello where each station is.
        live.set_presence(Arc::new(links::stations::LivePresence(presence.clone())));

        // The voice, the model shop and the own voices: the stored choice speaks from now on — through a computer's
        // shop, or only the stored provider in the station's build (src/computer).
        pc.models(&base, &voice);

        // Our calls on a computer (src/computer) and what the skills take of them; none in the station's build.
        // Without a bot here, «передай …» goes through the computer's while it helps the station
        // (src/home_server/messenger.rs).
        let calls_links = pc.calls(&base, &stations, &connector_settings);
        let calls_links = crate::skills::CallsLinks {
            messenger: crate::home_server::messenger::HomeMessenger::new(
                calls_links.messenger.clone(),
                helpers.clone(),
            ),
            ..calls_links
        };
        let skills = SkillsService::new(SkillsDeps {
            config: config.skills.clone(),
            tts_markup: config.gateway.tts.markup,
            db: db.clone(),
            settings: settings.clone(),
            events: events.clone(),
            dialog: Arc::new(links::dialog::SkillsDialog(dialog.clone())),
            calls: calls_links,
            connectors: Arc::new(links::connectors::SkillSettings(connector_settings.clone())),
        });
        pc.skills(&skills);
        // The computer's own player (skills/media/here.rs): its page fetches our /media from the gateway on this
        // computer; the voice channel and the panel's chat give it the computer's commands. It plays only once the
        // DuoWave app follows it (desktop/src-tauri/src/player.rs).
        skills.here.set_media_base(&format!("http://127.0.0.1:{}/media", config.app.port));
        crate::skills::media::here::install(&skills.here);

        // The plugins (src/plugins): their phrases go to the router, their intents to the bridge skill, their media
        // sources join the media skills', their tools the connectors' (below). No code loads until it is called.
        // What the plugins reach through `host.call`: the household's content, tools, the smart home (links/plugins.rs).
        let plugin_services = links::plugins::PluginServices::new(
            &skills,
            Arc::new(links::connectors::SkillSettings(connector_settings.clone())),
        );
        plugin_services.set_model(&dialog);
        // Kept for the end of the build: the computer's ear answers the word's apps once the gateway stands.
        let plugin_services_late = plugin_services.clone();
        // The voices' providers (capabilities/voices.rs): the computer's and the services' by a key, the clouds' only
        // while the regulator «Что может уходить из дома» lets them out. The computer's client for ElevenLabs takes the
        // place of its card's.
        let voices = {
            let helpers = helpers.clone();
            Arc::new(crate::capabilities::voices::Voices::new(Arc::new(move |reach| helpers.lets(reach))))
        };
        voices.register(Arc::new(crate::capabilities::voices::Computer::new(&voice)));
        for service in crate::capabilities::voices::ByCard::all(&cloud_speech, &secrets) {
            voices.register(service);
        }
        pc.voices(&voices, &secrets);
        plugin_services.set_voices(&voices);
        plugin_services.set_memory(&memory);
        plugin_services.set_speech(&speech);
        plugin_services.set_brain(&brain);
        let plugins = {
            // The plugins' free memory, kept by the host's watch and read by the availability registry.
            let gauge = Arc::new(crate::plugins::budget::MemoryGauge::default());
            availability.set_memory(gauge.clone());
            let availability = availability.clone();
            let host = PluginHost::new(PluginsDeps {
                config: config.plugins.clone(),
                db: db.clone(),
                settings: settings.clone(),
                events: events.clone(),
                media: skills.media_sources.clone(),
                placement: Arc::new(move || availability.placement()),
                runtime: Arc::new(crate::plugins::quickjs::QuickJs),
                memory: Arc::new(crate::plugins::budget::MachineMemory),
                gauge,
                bundled: if config.plugins.bundled { crate::plugins::bundled::packages() } else { Vec::new() },
                player: Some(skills.player.clone()),
                watch: Some(skills.player_watch.clone()),
                home: Some(helpers.link_for(crate::helpers::contract::Ability::Apps)),
                gateway_url: format!("http://127.0.0.1:{}", config.app.port),
                services: Some(plugin_services.clone() as Arc<dyn crate::plugins::host_api::HostServices>),
                secrets: secrets.clone(),
            });
            skills.router.add_rules(host.clone());
            let skill = Arc::new(crate::plugins::skill::PluginSkill::new(
                Arc::downgrade(&host),
                Arc::downgrade(&skills.router),
                skills.player.clone(),
            ));
            skills.register(skill.clone());
            host.set_skill(&skill);
            (host, skill)
        };
        let (plugins, plugin_skill) = plugins;
        plugin_services.set_plugins(&plugins);
        egress.set_plugins(&plugins);
        plugin_services.set_egress(&egress);
        // The apps' long tasks (src/tasks): what ran when the gateway stopped is marked interrupted here. The plugin
        // host tells them when an app's program is gone and when an app is removed.
        let tasks = crate::tasks::Tasks::new(db.clone(), events.clone());
        plugins.set_tasks(tasks.clone());
        plugin_services.set_tasks(&tasks);
        {
            let dialog = dialog.clone();
            plugins.set_cloud_model(Arc::new(move || dialog.in_cloud()));
        }
        // Apps and the gateway's services on the bus; the services reach the bus for the plugins' `host.bus`.
        {
            let apps = Arc::new(crate::bus::providers::apps::Apps::new());
            apps.set_host(Arc::downgrade(&plugins));
            // An app without its own `ask` answers in words through the household's model with its tools.
            apps.set_words(Arc::new(links::bus_words::BrainWords::new(&dialog, &plugins, &bus)));
            bus.register(apps);
            // What an app reaches outside a letter (its speech by schedule, the model's answer in its words, its page
            // hearing the keyboard) is the bus's word too: in the trail it runs in, else its own.
            let gate_bus = Arc::downgrade(&bus);
            plugins.set_gate(Arc::new(move |app: &str, to: &str, handle: &str| {
                let bus = gate_bus.upgrade().ok_or_else(|| "шина остановлена".to_string())?;
                let trail = crate::bus::trail::current().unwrap_or_else(|| crate::bus::Trail::app(app));
                bus.may(&trail, &crate::bus::Address::app(app), to, handle)
            }));
            let system = Arc::new(crate::bus::providers::system::System::new());
            let services: Arc<dyn crate::plugins::host_api::HostServices> = plugin_services.clone();
            system.set_services(Arc::downgrade(&services));
            bus.register(system);
            // The home's MCP connections with «Приложениям можно»: an app calls their tools with `call:mcp/<id>`, and
            // the gateway calls the server with its own keys (docs/plans/widgets-apps.md, §7).
            bus.register(Arc::new(crate::bus::providers::mcp::Mcp::new(&mcp)));
            // Who sees an app's widgets is computed from its rights over these connections and the projects' folders
            // (docs/plans/widgets-apps.md, §8).
            plugins.set_audience_facts(Arc::new(crate::plugins::audience::HomeFacts::new(&mcp, &db)));
            plugin_services.set_bus(&bus);
            // Folders: DATA_DIR/files and the household's music and tales; an app's own folder within its budget.
            // The home folder is a person's own folder in the app (HOME_FILES: `~/DuoWave`), the data's elsewhere.
            let places = crate::bus::providers::files::Places::new(
                &config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data")),
                &config.skills.content_dir,
                placement.role() == crate::placement::service::Role::Station,
            )
            .with_home(config.files.home.clone());
            let host = Arc::downgrade(&plugins);
            let folders_places = places.clone();
            // Before anyone reads the base: the projects' folders of before `folder_names`, and every path into them.
            {
                let named = crate::plugins::registry::projects_named(&config.plugins.packages_dir);
                let folders = crate::client::chat::HomeProjects(places.projects());
                crate::talk::folder_moves::name_anew(&db, &folders, &|name| named.contains(name));
            }
            let files = Arc::new(crate::bus::providers::files::Files::new(
                places,
                Arc::new(move |id: &str| {
                    host.upgrade()
                        .and_then(|host| host.package(id))
                        .map(|package| package.manifest.budget.files_mb)
                        .unwrap_or(crate::bus::providers::files::APP_FOLDER_MB)
                }),
            ));
            files.set_bus(Arc::downgrade(&bus));
            {
                let db = db.clone();
                files.set_project_titles(Arc::new(move |name: &str| {
                    let folder = format!("{}/{name}", crate::talk::chat::PROJECTS);
                    let mut projects = crate::talk::threads::projects_of_folder(&db, &folder).ok()?.into_iter();
                    projects.next().map(|project| project.title)
                }));
            }
            // The household's word on its folders and what is attached (docs/plans/shared-folders.md); drives are
            // watched by a computer's gateway with FOLDERS on.
            let folders =
                crate::bus::providers::files::rules::Folders::new(db.clone(), folders_places, Some(events.clone()));
            files.set_folders(folders.clone());
            // What leaves the house: the station's voice (ours, or Yandex's) and the model's place, as they are now.
            {
                let (voice, dialog) = (voice.clone(), dialog.clone());
                files.set_leaving(
                    Arc::new(move || voice.whose(true) == crate::speech::voice_service::Whose::Own),
                    Arc::new(move || dialog.in_cloud()),
                );
            }
            if config.files.attach && placement.role() != crate::placement::service::Role::Station {
                files.set_drives(crate::bus::providers::files::drives::Drives::new(folders, Some(events.clone())));
            }
            bus.set_files(files.clone());
            bus.register(files);
        }
        // The plugins' schedules are kept by the gateway that keeps the station's session: the station's own, or the
        // computer the station talks to — not a computer that only helps a station (they would run twice).
        let schedules = {
            let station_build = placement.role() == crate::placement::service::Role::Station;
            let availability = availability.clone();
            let leads = move || station_build || availability.placement() == crate::core::availability::Placement::Pc;
            Arc::new(crate::plugins::schedule::Scheduler::new(
                db.clone(),
                Arc::downgrade(&plugins),
                Arc::new(leads),
                config.plugins.schedules,
            ))
        };
        plugin_services.set_schedules(&schedules);
        // A receiver on the station shows itself to phones by the station's name in DuoWave (DUOWAVE_STATION_NAME).
        if placement.role() == crate::placement::service::Role::Station {
            let placement = Arc::downgrade(&placement);
            plugins.set_station_name(Arc::new(move || {
                placement.upgrade().and_then(|placement| placement.station_self().1)
            }));
        }
        // The plugins' pictures, in DATA_DIR/plugin-files; the station's limits where the gateway runs there.
        let files = {
            let root = crate::plugins::files::root_of(&config.data_dir);
            // An app's program writes its own folder itself (DUOWAVE_APP_FILES): what its window plays.
            plugins.set_app_files_root(root.clone());
            let plugins = Arc::downgrade(&plugins);
            Arc::new(crate::plugins::files::PluginFiles::new(
                root,
                Arc::new(move || plugins.upgrade().is_some_and(|plugins| plugins.on_station())),
            ))
        };
        plugin_services.set_files(&files);
        // A MIDI keyboard for apps (docs/plans/midi.md): the computer's build with `midi`; an app's page hears it while
        // the app is on here with the right `midi`, and its journal says when the keyboard opened and closed.
        let midi = {
            let off = (!config.midi.enabled).then(|| "MIDI выключен (MIDI=0).".to_string());
            let midi = crate::midi::MidiService::new(crate::midi::ports::system(), off, config.midi.remote);
            midi.set_events(events.clone());
            availability.set_midi(midi.available());
            // Which app's page may hear the keyboard is the bus's to say (`listen:device/midi`, the owner's «да»).
            let host = Arc::downgrade(&plugins);
            midi.set_gate(Arc::new(move |package: &str| {
                let host = host.upgrade().ok_or_else(|| "приложения остановлены".to_string())?;
                host.may_hear_midi(package)
            }));
            let host = Arc::downgrade(&plugins);
            midi.set_journal(Arc::new(move |package: &str, line: &str| {
                if let Some(host) = host.upgrade() {
                    host.note_line(package, "info", line);
                }
            }));
            midi
        };
        // The computer's screen: its windows show only links the gateway made (Files' `media`).
        let screen = crate::screen::Screen::new(Some(events.clone()));
        {
            let db = Arc::downgrade(&db);
            screen.set_course(Arc::new(move |event| {
                if let Some(db) = db.upgrade() {
                    db.course().write(event);
                }
            }));
        }
        {
            let bus = Arc::downgrade(&bus);
            screen.set_known(Arc::new(move |token| {
                bus.upgrade().and_then(|bus| bus.files()).is_some_and(|files| files.played(token).is_some())
            }));
        }
        // This gateway's devices: the MIDI keyboard first, the screen; a new device is one more `add`. On the bus they are
        // the home's (docs/plans/turbo-devices.md): `device/<kind>` is this gateway's and every Турбо's that has the kind.
        let house = {
            let local = Arc::new(crate::bus::providers::devices::Devices::new());
            local.add(Arc::new(crate::bus::providers::devices::MidiKeyboard::new(midi.clone())));
            local.add(Arc::new(crate::screen::device::ScreenDevice::new(screen.clone())));
            // What is attached — a flash drive, a folder dropped on the window — as one device (`device/storage`).
            if let Some(files) = bus.files() {
                local.add(Arc::new(crate::home::turbo_devices::storage::StorageDevice::new(&files)));
            }
            let house = crate::home::turbo_devices::HouseDevices::new(local, Some(db.clone()));
            house.set_source(Arc::new(crate::home::turbo_devices::HelpersSource::new(&helpers)));
            {
                let settings = settings.clone();
                house.set_shares(Arc::new(move || {
                    settings.get(&crate::settings::definitions::TURBO_SHARES, None).unwrap_or_default()
                }));
            }
            house.set_name_here(&identity.as_helper().name);
            let devices = Arc::new(crate::bus::providers::devices::Devices::new());
            crate::home::turbo_devices::register(&devices, &house);
            bus.register(devices);
            // The home's folders at its Турбо are places of the same folders (docs/plans/turbo-devices.md): look
            // everywhere, act at one place; the gateway's own work on them keeps this gateway's `Files`.
            if let Some(files) = bus.files() {
                let placement = placement.clone();
                let on_station = Arc::new(move || placement.role() == crate::placement::service::Role::Station);
                // «Папки» say where else the home's folders are.
                let held = Arc::downgrade(&house);
                files.set_turbo(Arc::new(move || held.upgrade()?.folders_at_turbo()));
                let held = Arc::downgrade(&house);
                files.set_music_turbo(Arc::new(move || held.upgrade()?.music_at_turbo()));
                bus.register(Arc::new(crate::home::turbo_devices::files::HouseFiles::new(files, &house, on_station)));
            }
            house
        };

        // What the station says of our player (stage 5а): into the request's journal and to the plugin whose item it
        // is; a stream it keeps silent on goes the gateway's way — through /media/stream, AAC transcoded by ffmpeg on a
        // computer and on the station only by the owner's flag (MEDIA_TRANSCODE_ON_STATION).
        let streams = {
            let ffmpeg = crate::gateway::media::stream::find_ffmpeg();
            let on_station_flag = config.skills.transcode_on_station;
            availability.set_transcoding(ffmpeg.is_some(), on_station_flag);
            let availability = availability.clone();
            crate::gateway::media::stream::StreamRelays::new(
                ffmpeg,
                Arc::new(move || !availability.placement().on_station() || on_station_flag),
            )
        };
        skills.player_watch.set_relay(Arc::new(crate::gateway::media::stream::Relay(streams.clone())));
        // The workshop: drafts in DATA_DIR/packages-dev, installed into the packages through the plugin host; by voice
        // too («давай сделаем навык»), through the plugins' skill and a rule of the router.
        let workshop = crate::plugins::workshop::Workshop::new(config.plugins.dev_dir.clone(), plugins.clone());
        // A teacher for a MIDI keyboard is made only where a keyboard is heard (docs/plans/midi.md).
        workshop.set_midi(midi.available());
        workshop.set_folders(placement.role() != crate::placement::service::Role::Station);
        // A keyboard or folders at a Турбо are the home's too (docs/plans/turbo-devices.md).
        workshop.set_house(house.clone());
        plugin_services.set_house(&house);
        // The builder is told the theme and the desk of whoever asked (docs/plans/widgets-apps.md, §2).
        workshop.set_home_look(Arc::new(crate::panel::look::PanelLook::new(db.clone())));
        // Builders are told the home's MCP connections and call them over the bus, never with `net:` to their hosts.
        let servers = Arc::downgrade(&mcp);
        workshop.set_connections(Arc::new(move || servers.upgrade().map(|mcp| mcp.for_builders()).unwrap_or_default()));
        // The agent's steps reach the panel as `workshop.changed` (the plaque «Делаю виджет», the workshop's log).
        workshop.attach_events(events.clone());
        // A trial left running before a restart is still taken back on its time; a run the restart cut is interrupted.
        workshop.resume_trials();
        workshop.after_restart();
        // The talk layer (docs/plans/audio-interface.md): the works the workshop does, what the brain knows now.
        // A station has little room: its works go after a month, a computer's stay until they are deleted.
        let kept = match placement.role() {
            crate::placement::service::Role::Station => crate::talk::works::Kept::Month,
            _ => crate::talk::works::Kept::Always,
        };
        let talk = crate::talk::TalkLayer::keeping(Some(db.clone()), events.clone(), kept);
        // The chat (docs/plans/own-agent/home-agent.md, stages 6 and 8): the talk and the works' cards, by threads; a
        // project's folder is made in the home folder.
        let chat = crate::talk::chat::Chat::new(db.clone(), events.clone(), talk.clone(), Some(memory.clone()));
        if let Some(files) = bus.files() {
            chat.set_folders(Arc::new(crate::client::chat::HomeProjects(files.places().projects())));
        }
        // What tasks made and a person kept (docs/plans/task-threads.md, section 5), its copies beside the base; a
        // station keeps the list alone.
        let on_station = placement.role() == crate::placement::service::Role::Station;
        let results = {
            let data = config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data"));
            let history = duowave_files::files::History::new(db.clone(), (!on_station).then_some(data));
            crate::talk::results::Results::new(db.clone(), events.clone(), history)
        };
        results.set_windows(mcp.windows());
        // What the tools give beside their words, until the chat shows it, and how much of what was shown is kept
        // (docs/plans/show-in-chat.md).
        {
            use crate::settings::definitions::{SHOWN_GB_USUAL, SHOWN_KEEP_GB};
            use crate::talk::given::{Given, Limits};
            let data = config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data"));
            let limits = if on_station { Limits::STATION } else { Limits::COMPUTER };
            chat.set_given(Arc::new(Given::new(data.join("talk").join("given"), limits)));
            // The marks sent on things, with the small pictures of their places (docs/plans/file-marks.md).
            let pictures = (!on_station).then(|| data.join("talk"));
            talk.set_marks(crate::talk::marks::Marks::new(db.clone(), pictures));
            let settings = settings.clone();
            results.set_shown_limit(Arc::new(move || {
                u64::from(settings.get(&SHOWN_KEEP_GB, None).unwrap_or(SHOWN_GB_USUAL)) << 30
            }));
        }
        talk.set_results(results.clone());
        // Files attached at the chat's line (docs/plans/chat-attach.md): a station's own gateway takes none.
        if !on_station {
            let dialog = dialog.clone();
            let sight = Arc::new(move || dialog.sees_pictures(&crate::talk::answer_context()));
            let files = crate::client::attach::HomeTalkFiles::new(bus.clone(), sight);
            results.set_files(files.clone());
            chat.set_files(files);
        }
        {
            let talk = talk.clone();
            std::thread::spawn(move || talk.keep_older());
        }
        // The home's search (docs/architecture/search.md): each floor's source of what was there — the works and the
        // chat of «Мозг», the journal of «Уши». The journal's words go to it while the memory keeps words, as the chat.
        let search = crate::search::Search::new(db.clone());
        search.add(crate::talk::search_sources::WorksSource::new(&talk));
        search.add(crate::talk::search_sources::ChatSource::new(db.clone()));
        search.add(crate::talk::search_sources::ResultsSource::new(results.clone()));
        search.add(crate::requests::search_source::JournalSource::new(db.clone()));
        {
            let memory = Arc::downgrade(&memory);
            requests.set_words_kept(Arc::new(move || memory.upgrade().is_none_or(|memory| memory.writing().is_ok())));
        }
        {
            let live = live.clone();
            chat.set_panels(Arc::new(move || live.size() > 0));
        }
        {
            // The files an app's answer shows (src/plugins/show.rs).
            plugins.set_show(crate::plugins::files::root_of(&config.data_dir), &chat);
            // An app's answer that asks for its page: the open panels and DuoWave's window (src/plugins/page.rs).
            let chat = Arc::downgrade(&chat);
            plugins.set_screens(Arc::new(move |device: &str, place: &str| {
                chat.upgrade().is_some_and(|chat| chat.show_place(device, place))
            }));
        }
        // A sleeping Турбо is woken on a «да» (docs/plans/turbo-devices.md, owner 20.11, 5): «…а Mac спит. Разбудить?» —
        // asked where an app's code at the Турбо could not be reached; the answer read by sense (talk/reader.rs).
        {
            let house: Arc<dyn crate::talk::layer::TurboWake> = house.clone();
            talk.set_house(&house);
        }
        {
            let (house, talk) = (Arc::downgrade(&house), Arc::downgrade(&talk));
            plugins.set_wake_offer(Arc::new(move |device: &str| {
                let (house, talk) = (house.upgrade()?, talk.upgrade()?);
                let (helper, name) = house.sleeping_turbo()?;
                Some(talk.offer_wake(device, &helper, &name))
            }));
        }
        let workshop_executor = crate::plugins::workshop::talk_work::WorkshopExecutor::new(workshop.clone());
        {
            let live = live.clone();
            workshop_executor.set_panels(Arc::new(move || live.size() > 0));
        }
        {
            // Which rights only the panel approves: a handle the bus marks dangerous under one of them.
            let bus = Arc::downgrade(&bus);
            workshop_executor.set_dangers(Arc::new(move |rights: &[String]| {
                bus.upgrade().is_some_and(|bus| bus.any_dangerous(rights))
            }));
        }
        talk.add_executor(workshop_executor.clone());
        // MCP tools marked «В фоне» run as works (docs/plans/long-tools.md): the executor joins the layer and takes
        // the servers' background calls.
        crate::mcp::talk_work::ToolExecutor::new(&talk, &mcp, Some(&dialog));
        // An app's long task begun in a conversation is a work too: «как там…?», «стоп», its «Готово» said there.
        crate::talk::task_work::TaskExecutor::new(&talk, &tasks, &events, Some(&dialog));
        // A work in a work folder (docs/plans/router-and-works.md, 10): the executor in both builds, its helper — the
        // works' module — only on a computer.
        let folder_executor = crate::talk::folder::FolderExecutor::new(&talk);
        talk.follow_folders();
        // The work systems: the works of every system but ours go through their executor, by the contract.
        let systems = crate::talk::systems::Systems::new();
        let system_executor = crate::talk::systems::SystemExecutor::new(&talk, &systems, config.app.poll_systems);
        system_executor.set_settings(settings.clone());
        // One's own words for the actions on works (stage 7): kept in the settings.
        talk.keep_words_in(settings.clone());
        // A station as the hub (stage 9): the Турбо's systems and folders over the home link.
        {
            let source = crate::helpers::remote_systems::source_of(&helpers);
            let remote = crate::helpers::remote_systems::RemoteSystems::new(&systems, source);
            // A Турбо whose works in folders go over the link (below) offers no runner of its own as a system.
            remote.set_served(crate::helpers::remote_works::served_by(&helpers));
            remote.hold_by(db.clone());
            remote.run();
            system_executor.set_remote_folders(Arc::new(move || remote.folders()));
        }
        // Self-host stage 2, 2.2: a Турбо's work folders join the hub's own; a work there keeps its face here.
        let turbo_works = crate::helpers::remote_works::TurboWorks::new(
            db.clone(),
            crate::helpers::remote_works::source_of(&helpers),
        );
        turbo_works.run();
        folder_executor.attach_remote(turbo_works.clone());
        let system_tools = Arc::new(crate::mcp::for_systems::SystemTools(mcp.clone()));
        pc.works(&base, &folder_executor, &plugins, &helpers, &systems, system_tools);
        // The computer's agents that can build at the Workshop's bench: the plumbing the home's agent uses.
        pc.bench(&workshop_executor);
        {
            // «…: готово.» of a work synthesized ahead, while it is made: its title is known from the start.
            let voice = voice.clone();
            talk.set_warm(Arc::new(move |texts: Vec<String>| {
                let (Some(own), true) = (voice.own_speech().cloned(), voice.for_computer().is_some()) else { return };
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move { own.warm(&texts, &tokio_util::sync::CancellationToken::new()).await });
                }
            }));
        }
        {
            // The language of a device's character: its pack's words for the works' phrases and the block.
            let personas = personas.clone();
            talk.set_langs(Arc::new(move |device: &str| {
                let channel = if device == crate::talk::COMPUTER {
                    crate::dialog::Channel::Computer
                } else {
                    crate::dialog::Channel::Station
                };
                crate::memory::text::lang_of(&personas.system_prompt_for(None, channel).text)
            }));
        }
        {
            let skills = skills.clone();
            talk.set_countdowns(Arc::new(move |device: &str| {
                let running = skills.timer_views(device, crate::utils::time::now_ms());
                let countdown = |timer: crate::skills::own::timers_skill::TimerView| crate::talk::Countdown {
                    name: timer.name,
                    seconds: timer.seconds,
                    left: timer.left,
                };
                running.into_iter().map(countdown).collect()
            }));
        }
        {
            let host = Arc::downgrade(&plugins);
            talk.set_desk(Arc::new(move || {
                let Some(host) = host.upgrade() else { return Vec::new() };
                let here = host.placement_now();
                // Apps and plugins only: a character, a theme, a voice is not something to ask for its data.
                host.visible_all()
                    .iter()
                    .filter(|package| {
                        matches!(
                            package.manifest.kind,
                            crate::plugins::manifest::PackageKind::App | crate::plugins::manifest::PackageKind::Plugin
                        )
                    })
                    .filter(|package| host.is_active(&package.manifest.id) && !host.waits_for_key(&package.manifest.id))
                    .map(|package| crate::talk::layer::DeskApp {
                        id: package.manifest.id.clone(),
                        title: package.manifest.title.clone(),
                        turbo: package.manifest.face_at(here),
                        tools: package.manifest.contributes.tools.iter().map(|tool| tool.name.clone()).collect(),
                    })
                    .collect()
            }));
            // A connection of a kind came up: an app of that kind still waiting for its setting is switched off, with
            // a note (docs/plans/connections.md, «Apps and connections of one kind»).
            let apps = Arc::downgrade(&plugins);
            mcp.set_on_ready(Arc::new(move |kind: &str, title: &str| {
                let Some(apps) = apps.upgrade() else { return };
                let (kind, title) = (kind.to_string(), title.to_string());
                if kind == "other" {
                    return;
                }
                tokio::spawn(async move { apps.switch_off_for(&kind, &title).await });
            }));
            // What the home lacks: an app waiting for its setting, with the connections of its kind that would do it
            // too; none when one of them is already connected (docs/plans/connections.md, «Apps and connections of
            // one kind»). The app itself is offered to no model while it waits.
            let (apps, servers) = (Arc::downgrade(&plugins), Arc::downgrade(&mcp));
            talk.set_missing(Arc::new(move || {
                let (Some(apps), Some(servers)) = (apps.upgrade(), servers.upgrade()) else { return Vec::new() };
                let connected: Vec<String> = servers.connected().into_iter().map(|row| row.category).collect();
                let cards = servers.cards();
                apps.visible_all()
                    .iter()
                    .filter(|package| apps.is_active(&package.manifest.id))
                    .filter_map(|package| {
                        let (needs, covers) = apps.waited(&package.manifest.id)?;
                        if covers.iter().any(|kind| connected.contains(kind)) {
                            return None;
                        }
                        let ways: Vec<String> = cards
                            .all()
                            .iter()
                            .filter(|card| covers.iter().any(|kind| kind == card.category()))
                            .map(|card| format!("«{}»", card.title))
                            .take(3)
                            .collect();
                        let (app, needs) = (&package.manifest.title, needs.join(", "));
                        Some(if ways.is_empty() {
                            crate::tr!(plugins::app_app_waits, app = app, needs = &needs)
                        } else {
                            crate::tr!(plugins::app_app_waits_for, app = app, needs = &needs, ways = &ways.join(", "))
                        })
                    })
                    .collect()
            }));
            let layer = Arc::downgrade(&talk);
            // In the language the talk speaks on the device: its latest phrase's.
            dialog.attach_now(Arc::new(move |device: &str| {
                layer.upgrade().map(|layer| layer.now(device, layer.lang(device))).unwrap_or_default()
            }));
            // Beside it, the picture of the device: the face's and the window reader's, with the hot result.
            let layer = Arc::downgrade(&talk);
            dialog.attach_recent(Arc::new(move |key: &crate::dialog::TalkKey, said: Option<&crate::talk::Origin>| {
                let (Some(layer), Some(device)) = (layer.upgrade(), key.device.as_deref()) else {
                    return String::new();
                };
                layer.recent_to(&key.of, device, said, crate::talk::recent::Reader::Face)
            }));
            // What was said or shown in a talk after an answer (a work's result) goes into its history after that
            // answer: the history reads in the order the person saw (the re-check of 11.12, N48).
            let layer = Arc::downgrade(&talk);
            dialog.attach_shown(Arc::new(move |key: &crate::dialog::TalkKey, since: u64| {
                layer.upgrade().map(|layer| layer.shown_in(key, since)).unwrap_or_default()
            }));
            // What a project's or a task's talk had before the program started, from the chat's lines.
            let lines = Arc::downgrade(&chat);
            dialog.attach_past(Arc::new(move |key: &crate::dialog::TalkKey| {
                lines.upgrade().map(|chat| chat.past_of(key)).unwrap_or_default()
            }));
            // The thing a talk is about — a picture sent, a film shown, a result open — goes with its next phrases,
            // typed or said (src/talk/subject.rs). Its pictures are drawn off the async workers.
            let layer = Arc::downgrade(&talk);
            dialog.attach_subject(Arc::new(
                move |key: &crate::dialog::TalkKey, said: Option<&crate::talk::Origin>, sees: bool| {
                    let (layer, key, said) = (layer.upgrade(), key.clone(), said.cloned());
                    Box::pin(async move {
                        let layer = layer?;
                        let drawn = tokio::task::spawn_blocking(move || layer.before(&key, said.as_ref(), sees));
                        tokio::time::timeout(crate::talk::subject::WAIT, drawn).await.ok()?.ok()?
                    })
                },
            ));
            // A phrase about the works is read by the brain's model before the talk (src/talk/reader.rs).
            talk.set_reader(crate::talk::reader::Reader::new(&talk, &dialog));
            // A talk is remembered while the work asked for in it goes on, and half an hour after.
            let memory: Arc<dyn crate::dialog::ShortMemory> = dialog.clone();
            talk.set_memory(&memory);
            // What the model spent, round by round: the workshop's agent on its work, a conversation on the device's
            // request in the journal (docs/plans/audio-interface.md, «Счёт токенов»). Each answer once it is over: a
            // deal of the router, with the request or the work it belongs to (src/router).
            let (layer, journal, deals) = (Arc::downgrade(&talk), Arc::downgrade(&requests), Arc::downgrade(&router));
            let deals_db = db.clone();
            let usage: crate::router::UsageSink = Arc::new(move |heard: crate::router::Usage<'_>| {
                let key = match heard {
                    crate::router::Usage::Round { key, .. } => key,
                    crate::router::Usage::Answer(spent) => spent.key.as_str(),
                };
                let draft = key.strip_prefix("workshop:make:");
                // The device whose request in the journal it is: none for a history that is no person's talk.
                let device = (!key.is_empty()).then(|| crate::dialog::TalkKey::from(key).device).flatten();
                let device = device.as_deref();
                // An agent's turn through the model door (`agent:<key id>`) is on its going work; the simple agent's
                // (`agent:<key id>:<work>`, src/agents/simple.rs) on that very work.
                let agent_task = |key: &str| -> Option<crate::talk::works::Work> {
                    let layer = layer.upgrade()?;
                    let rest = key.strip_prefix("agent:")?;
                    match rest.split_once(':') {
                        Some((id, task)) => {
                            layer.work_at(crate::talk::systems::SYSTEM_EXECUTOR, &format!("agent-{id}/{task}"))
                        }
                        None => layer.agent_work(rest),
                    }
                };
                // The work a round or an answer belongs to: the workshop's agent on its draft, a background work's
                // round (talk/tool_work.rs, task_work.rs) by `work:<executor>:<target>`.
                let work = || match draft {
                    Some(draft) => layer.upgrade().and_then(|layer| layer.work_of(crate::talk::works::WORKSHOP, draft)),
                    None => key
                        .strip_prefix("work:")
                        .and_then(|rest| rest.split_once(':'))
                        .and_then(|(executor, target)| layer.upgrade()?.work_of(executor, target))
                        .or_else(|| agent_task(key).map(|work| work.id)),
                };
                match heard {
                    crate::router::Usage::Round { provider, model, seat, usage, .. } => {
                        match (draft, device) {
                            (Some(draft), _) => {
                                if let Some(layer) = layer.upgrade() {
                                    layer.spent(crate::talk::works::WORKSHOP, draft, usage);
                                }
                            }
                            (None, Some(device)) => {
                                if let Some(journal) = journal.upgrade() {
                                    journal.spent(device, model, usage);
                                }
                            }
                            (None, None) => {
                                // An agent's round through the model door: summed into the task it is on («Работы»).
                                let layer = layer.upgrade();
                                if let (Some(layer), Some(task)) = (layer.as_ref(), agent_task(key)) {
                                    if let Some(target) = task.target.as_deref() {
                                        layer.spent(&task.executor, target, usage);
                                    }
                                }
                            }
                        }
                        // Who answers a work going on, before its deal is written (the page «Работы»).
                        if let (Some(work), Some(router)) = (work(), deals.upgrade()) {
                            router.heard(&work, provider, model, seat);
                        }
                    }
                    crate::router::Usage::Answer(spent) => {
                        let Some(deals) = deals.upgrade() else { return };
                        let journal = journal.upgrade();
                        let links = crate::router::Links {
                            request: device.and_then(|device| journal.as_ref()?.going(device)),
                            work: work(),
                            part: None,
                            // The phrase's course: this task's, or the course its device's last phrase opened.
                            course: device.and_then(|device| deals_db.course().now_of(device)),
                        };
                        // The journal's request shows its deal: seat, model, dollars.
                        if let (Some(deal), Some(journal)) = (deals.close(spent, links), journal) {
                            if let Some(request) = &deal.request {
                                journal.dealt(request, &deal);
                            }
                        }
                    }
                }
            });
            dialog.attach_usage(usage.clone());
            reflection.attach_usage(usage);
            // The work a model call serves rides with it to DuoWave as an opaque id (`x-duowave-work`,
            // docs/plans/cloud-subscription.md, stage 1): the work its deal will name, never a person's words.
            {
                let layer = Arc::downgrade(&talk);
                router.attach_works(Arc::new(move |key: &str| {
                    let layer = layer.upgrade()?;
                    if let Some(draft) = key.strip_prefix("workshop:make:") {
                        return layer.work_of(crate::talk::works::WORKSHOP, draft);
                    }
                    let by_target = key
                        .strip_prefix("work:")
                        .and_then(|rest| rest.split_once(':'))
                        .and_then(|(executor, target)| layer.work_of(executor, target));
                    by_target.or_else(|| {
                        let rest = key.strip_prefix("agent:")?;
                        let work = match rest.split_once(':') {
                            Some((id, task)) => {
                                layer.work_at(crate::talk::systems::SYSTEM_EXECUTOR, &format!("agent-{id}/{task}"))
                            }
                            None => layer.agent_work(rest),
                        };
                        work.map(|work| work.id)
                    })
                }));
            }
            // Each run of an agent in a work folder is one deal, by `work:folder:<id>` (talk/folder.rs).
            let (layer, deals) = (Arc::downgrade(&talk), Arc::downgrade(&router));
            let work_of = move |key: &str| {
                let (executor, target) = key.strip_prefix("work:")?.split_once(':')?;
                layer.upgrade()?.work_of(executor, target)
            };
            let work_of = Arc::new(work_of);
            let (closing, hearing) = (work_of.clone(), work_of.clone());
            let (heard_by, raised_by) = (deals.clone(), deals.clone());
            folder_executor.attach_deals(crate::talk::folder::FolderDeals {
                close: Arc::new(move |spent: &crate::router::Spent| {
                    let links =
                        crate::router::Links { request: None, work: closing(&spent.key), part: None, course: None };
                    deals.upgrade()?.close(spent, links).map(|deal| deal.id)
                }),
                heard: Arc::new(move |key: &str, provider: &str, model: &str| {
                    if let (Some(work), Some(router)) = (hearing(key), heard_by.upgrade()) {
                        router.heard(&work, provider, model, crate::router::Seat::Worker);
                    }
                }),
                raise: Arc::new(move |work: &str, since: u64, budget: &crate::router::budgets::Budget| {
                    let Some(router) = raised_by.upgrade() else { return false };
                    match router.budgets.set(work, since, Some(budget), crate::utils::time::now_ms()) {
                        Ok(()) => true,
                        Err(error) => {
                            tracing::warn!(target: "router", "the budget of the work {work} not kept: {error}");
                            false
                        }
                    }
                }),
            });
            // The router's door before each run of a work in a folder: what the work spent since it began and its own
            // budget, by its record in the talk layer. A computer's own works take it, and in both builds the works
            // led on a Турбо (helpers/remote_works.rs).
            let (layer, door_of) = (Arc::downgrade(&talk), Arc::downgrade(&router));
            let door = Arc::new(move |key: &str, mut ask: crate::router::WorkerAsk| {
                let began = work_of(key).and_then(|work| {
                    let since = layer.upgrade()?.began_at(&work)?;
                    Some((work, since))
                });
                let Some(router) = door_of.upgrade() else {
                    return crate::router::WorkerDeal::none(&ask);
                };
                if let Some((work, since)) = &began {
                    // A second before the work began: its first deal may be stamped a moment earlier.
                    ask.spent = router.spending(work, since.saturating_sub(1000));
                    ask.work = router.budgets.get(work, *since);
                }
                router.worker(&ask)
            });
            // The Турбо's works are asked here as the computer's own: what they spent is in the hub's deals.
            turbo_works.attach_door(door.clone());
            pc.works_door(door);
        }
        // The apps' history (src/plugins/history), in DATA_DIR/package-history: the workshop's steps, the versions
        // the workshop, the catalog and copies put in, the plugins' data before each change.
        let history = {
            let host = Arc::downgrade(&plugins);
            crate::plugins::history::History::open(
                config.plugins.history_dir(),
                config.plugins.dev_dir.clone(),
                Some(settings.clone()),
                Arc::new(move || host.upgrade().is_some_and(|host| host.on_station())),
            )
        };
        if let Some(history) = &history {
            history.set_host(&plugins);
            history.set_events(events.clone());
            history.set_data(crate::plugins::history::data::DataParts {
                db: db.clone(),
                schedules: Some(schedules.clone()),
                files: Some(files.clone()),
            });
            history.set_home(helpers.link_for(crate::helpers::contract::Ability::History));
            plugins.set_history(history.clone());
            workshop.set_history(history.clone());
        }
        // The agent works with «Мозг»; the talk layer says «Готово» where the work was asked and hears the answer.
        workshop.set_dialog(dialog.clone());
        // The talk layer's rules (docs/plans/audio-interface.md): the works and the workshop's door, first among the
        // extra rules.
        let talk_rules = crate::talk::rules::TalkRules::new(&talk);
        skills.router.add_rules_first(talk_rules.clone());
        plugin_skill.set_talk(talk_rules);
        // The memory's voice commands («запомни», «забудь», «что ты помнишь»): ours, at once, without the model.
        skills.register(Arc::new(crate::skills::own::memory_skill::MemorySkill::new(memory.clone())));
        skills.router.add_rules(Arc::new(crate::skills::own::memory_skill::MemoryRules));
        // «Верни погоду как было вчера»: the history by voice, beside the plugins' phrases; «верни как было» also undoes
        // a new version a device's voice put on the desk lately (src/talk/ready.rs).
        if let Some(history) = &history {
            let voice_history = crate::plugins::history::voice::VoiceHistory::new(history.clone());
            {
                let layer = Arc::downgrade(&talk);
                voice_history.set_recent_edit(Arc::new(move |device: &str| {
                    layer.upgrade().and_then(|layer| layer.recent_edit(device))
                }));
            }
            skills.router.add_rules(voice_history.clone());
            plugin_skill.set_history_voice(voice_history);
        }
        // Answers said by the gateway's model in a plugin's words (`model`, right llm.chat): a game's host, a tale.
        {
            let dialog = dialog.clone();
            plugin_skill.set_model(Arc::new(move |key: String, system: String, text: String, cancel, fresh| {
                dialog.roleplay(&key, &system, &text, cancel, fresh)
            }));
        }
        // What an app plays by itself (AirPlay): the player's voice commands reach it through the plugin host.
        skills.app_playback.set_control(Arc::new(links::app_player::AppPlayerLink(Arc::downgrade(&plugins))));
        skills.player_watch.set_sink(Arc::new(links::playback::PlaybackLinks {
            requests: requests.clone(),
            plugins: Arc::downgrade(&plugins),
            talk: Arc::downgrade(&talk),
            events: events.clone(),
        }));

        // The packages' catalog and installer over the plugin host; the characters over the packages and the persona,
        // their voices over the voice lab and the models (a PC's build).
        let catalog = {
            let availability = availability.clone();
            PackageCatalog::new(CatalogDeps {
                config: config.plugins.clone(),
                host: plugins.clone(),
                db: db.clone(),
                settings: settings.clone(),
                events: events.clone(),
                placement: Arc::new(move || availability.placement()),
                home: Some(helpers.link_for(crate::helpers::contract::Ability::Catalog)),
                apps: Some(helpers.link_for(crate::helpers::contract::Ability::Apps)),
            })
        };
        // MagicPlace by voice (src/talk/store.rs, docs/plans/magicplace.md): it installs from this catalog under the
        // switch of the desk by voice, and the panel opens the store when one listens.
        {
            let live = live.clone();
            let store: Arc<dyn crate::talk::store::StoreCatalog> = catalog.clone();
            talk.set_store(Arc::downgrade(&store), settings.clone(), Arc::new(move || live.size() > 0));
        }
        // The catalog's connection cards (docs/plans/connections.md, §1): read in place from its copies, beside the
        // built-in cards; those for a newer DuoWave apart, for the panel to name.
        {
            let (cards, later) = (Arc::downgrade(&catalog), Arc::downgrade(&catalog));
            mcp.set_catalog_cards(Arc::new(move || {
                cards.upgrade().map(|catalog| catalog.connection_cards()).unwrap_or_default()
            }));
            mcp.set_later_cards(Arc::new(move || {
                later.upgrade().map(|catalog| catalog.later_cards()).unwrap_or_default()
            }));
        }
        let characters = CharactersService::new(db.clone(), events.clone(), personas.clone(), plugins.clone());
        memory.attach_characters(characters.clone());
        // The chosen character's catchphrases, from the feed its package came from (src/characters/catchphrases.rs):
        // said now and then by the dialog, word for word.
        {
            let (catalog, personas) = (Arc::downgrade(&catalog), personas.clone());
            dialog.attach_catchphrases(Arc::new(move || {
                let chosen = personas.chosen()?.preset_id?;
                let (package, character) = chosen.split_once(':')?;
                catalog.upgrade()?.catchphrases(package, character)
            }));
        }
        pc.characters(&characters, &settings, &voice);

        // The connectors (connectors.module.ts): every built-in in the Node order, the model's over the dialog, our
        // voice's over the voice, the MCP servers last, the plugins as one more. The station link gives the Yandex
        // connector its sessions (`connectors.set_station_sessions`); the station's conversations take the tools
        // the connectors give.
        let connectors = Arc::new(ConnectorsService::with_links(
            &config,
            connector_settings.clone(),
            ConnectorLinks {
                modes: modes.clone(),
                dialog: Arc::new(links::connectors::DialogConnector(dialog.clone())),
                voice: Arc::new(links::connectors::VoiceConnector(voice.clone())),
            },
        ));
        connectors.set_mcp(Arc::new(links::connectors::McpConnectors(mcp.clone())));
        if let Err(error) =
            connectors.register(Arc::new(crate::plugins::connector::PluginsConnector::new(Arc::downgrade(&plugins))))
        {
            tracing::error!("{error}");
        }
        // The always-on spine (docs/plans/always-on.md): the inbox and its worker, the one clock, the outbox. The clock
        // ticks only at the home's centre: not on an ear of another's, not on a Турбо of a station's.
        let computer_home: Arc<std::sync::OnceLock<Arc<dyn crate::home::computer::ComputerHome>>> =
            Arc::new(std::sync::OnceLock::new());
        let spine = {
            let (kept, secrets, home) = (settings.clone(), secrets.clone(), computer_home.clone());
            let leads = Arc::new(move || {
                crate::ear::centre::centre(&kept, &secrets).is_none()
                    && home.get().is_none_or(|home| home.centre_address().is_none())
            });
            let station = placement.role() == crate::placement::service::Role::Station;
            links::always_on::spine(&db, &settings, station, leads)
        };
        // A watch's day against its budget «Слежка»: a cheaper model at 80%, a pause till tomorrow at 100%.
        spine.clock.set_spend(links::always_on::watch_spend(&router));
        // A timer set, switched or removed, whichever way: the panels showing its conversation read it again — a
        // project's rhythm on the board, its line (the hand check of 11.12: «Каждый день в 08:00» only after a
        // reload). One without a conversation (a task's own) changes «Сейчас».
        {
            let events = events.clone();
            spine.clock.set_changed(Arc::new(move |timer| {
                use crate::core::events::GatewayEvent;
                match timer.thread() {
                    Some(thread) => events.emit(GatewayEvent::TalkChanged { thread }),
                    None => events.emit(GatewayEvent::ClientNow { why: "timer".into() }),
                }
            }));
        }
        // The clock's tools for the model: `follow_up`, `watch`, `every`, `timers`, `change_timer`, `cancel_timer`
        // (src/clock/connector.rs).
        {
            let chat = Arc::downgrade(&chat);
            let thread_of: crate::clock::connector::ThreadOf = Arc::new(move |principal| {
                chat.upgrade().and_then(|chat| chat.main_of(principal).ok()).map(|thread| thread.id)
            });
            let clock = crate::clock::connector::ClockConnector::new(&spine.clock, thread_of).with_talk(&talk);
            if let Err(error) = connectors.register(Arc::new(clock)) {
                tracing::error!("{error}");
            }
        }
        // The memory's tools for the model: `remember`, `forget`, `recall` (src/memory/tools.rs).
        if let Err(error) = connectors.register(Arc::new(crate::memory::tools::MemoryConnector::new(&memory))) {
            tracing::error!("{error}");
        }
        // A web page for the model: `read_page`, by the agent cards' guarded way out (connectors/page.rs).
        let pages = crate::connectors::page::PageConnector::new(crate::computer::own_addresses);
        if let Err(error) = connectors.register(Arc::new(pages)) {
            tracing::error!("{error}");
        }
        // The search's tools for the model: `find` and `open` over the home's past (talk/search_sources.rs).
        if let Err(error) = connectors.register(Arc::new(crate::talk::search_sources::SearchConnector::new(&search))) {
            tracing::error!("{error}");
        }
        // The works' tools for the brain: begin a thing from the whole wish, how it goes, the desk (src/talk).
        if let Err(error) = connectors.register(Arc::new(crate::talk::work_tools::TalkConnector::new(&talk))) {
            tracing::error!("{error}");
        }
        // The screen's windows for the model: which are open, keep, close, pause (src/screen/tools.rs).
        if let Err(error) = connectors.register(Arc::new(crate::screen::tools::ScreenConnector::new(&screen))) {
            tracing::error!("{error}");
        }
        // The home's devices for the brain (docs/plans/turbo-devices.md): what is plugged in where, use, place, wake.
        if let Err(error) =
            connectors.register(Arc::new(crate::home::turbo_devices::tools::DevicesConnector::new(&house, &bus)))
        {
            tracing::error!("{error}");
        }
        // The VPN's switch for the brain: `vpn_on`, `vpn_off`, `vpn_status`, while the app «VPN» is installed
        // (src/egress/tools.rs).
        if let Err(error) = connectors.register(Arc::new(crate::egress::tools::VpnConnector::new(&egress))) {
            tracing::error!("{error}");
        }
        // What takes the pictures and files the cards show: the agents' and the quick model's.
        let card_media = bus.files().map(|files| {
            crate::mcp::agent_media::AgentMedia::new(files.places().clone(), crate::computer::own_addresses)
        });
        // The quick model's card in the chat: `show_card` (docs/plans/chat-flow.md, section 2), and the card the hub
        // asks for once when an answer came without one.
        {
            use crate::mcp::thinking_card::{QuickCards, ThinkingCardConnector};
            let cards = QuickCards::new(card_media.clone());
            talk.set_cards(crate::talk::card_check::Cards::new(dialog.clone(), cards.clone()));
            if let Err(error) = connectors.register(Arc::new(ThinkingCardConnector::new(&talk, cards))) {
                tracing::error!("{error}");
            }
        }

        // What an answer shows in the chat: `show_in_chat` (docs/plans/show-in-chat.md).
        {
            let show = crate::mcp::show_in_chat::ShowInChatConnector::new(&talk, &bus, card_media.clone());
            if let Err(error) = connectors.register(Arc::new(show)) {
                tracing::error!("{error}");
            }
            // And what the model itself sees or reads again: `look_at` (docs/plans/chat-attach.md, section 9).
            let look = crate::mcp::look_at::LookAtConnector::new(&talk, &bus, card_media.clone()).hearing(&speech, &db);
            if let Err(error) = connectors.register(Arc::new(look)) {
                tracing::error!("{error}");
            }
        }

        // The home's «Чутьё» with Thinking's words steps first (docs/plans/thinking.md, §13): the computer's channel
        // and the stations ask the same one. Its model steps and its journal (docs/plans/always-on.md, section 7): the
        // seat «Чутьё», and the small decision model on a computer only.
        let sense = {
            use duowave_brain::dialog::sense_models::SenseStep;
            use duowave_brain::sense::journal::{Journal, COMPUTER_ROWS, STATION_ROWS};
            // A hub on a speaker asks a computer's local model by its address too (docs/plans/agent-first.md, decision
            // 13): a sleeping computer only makes the step pass.
            // One reading at the door (docs/plans/sense-decision-models.md, stage Б2) stands before the small step:
            // a decision model asked a phrase's questions in one request answers the kinds whose check in a reading
            // passed, and the small step does not ask it the same question again.
            let readings = talk.readings();
            let mut models: Vec<Arc<dyn duowave_brain::sense::ModelStep>> = vec![
                Arc::new(SenseStep::seat(&dialog, &settings)),
                Arc::new(SenseStep::reading(&dialog, &settings, readings)),
                Arc::new(SenseStep::small(&dialog, &settings).with_readings(readings)),
            ];
            // The decision models tried beside the one in use (docs/plans/sense-decision-models.md, stage А5): a step
            // for each place in `sense.models.candidates`, off while its place is empty.
            for slot in 0..duowave_brain::dialog::sense_models::CANDIDATES {
                models.push(Arc::new(SenseStep::candidate(&dialog, &settings, slot)));
            }
            crate::first::check_when_new(&dialog, &settings, Some(db.clone()));
            // The seat's checks of `line` and `screen` run as their kinds are first asked, not here.
            talk.set_seat_checks(crate::first::seat_checks(&dialog, &settings, Some(db.clone())));
            let rows = if profile.station { STATION_ROWS } else { COMPUTER_ROWS };
            Arc::new(
                crate::thinking::sense::sense(&skills)
                    .with_models(models)
                    .with_journal(Arc::new(Journal::new(db.clone(), rows))),
            )
        };
        // The talk and Thinking ask this gateway's own; the ears, which know no gateway, the one set last.
        talk.set_sense(sense.clone());
        duowave_brain::sense::set_home(sense.clone());
        // The home's devices as Thinking asks them: the stations on the line with their rooms, this computer.
        let home_devices = crate::links::thinking::HomeDevices::new(
            stations.clone(),
            placement.role() != crate::placement::service::Role::Station,
            skills.clone(),
        );
        // The computer's picture says which speaker does what it cannot (agent-first, stage 6).
        talk.set_devices(home_devices.clone());
        // An app's tool that plays outside a station's own turn plays on one of these stations.
        plugins.set_devices(home_devices.clone());
        // A station's request offered to the brain that answers its phrase.
        let offers = Arc::new(crate::core::requests::RequestOffers::default());
        // The computer's own parts: added once the gateway is built (src/computer), heard by every switch.
        let own_parts = Arc::new(crate::thinking::OwnParts::default());
        // Our Thinking behind the door (docs/plans/thinking.md), from the talk's parts as the routes get them.
        let thinking = {
            let (journal, connectors, offered) = (requests.clone(), connectors.clone(), offers.clone());
            let parts = crate::talk::Parts {
                talk: talk.clone(),
                dialog: dialog.clone(),
                voice: voice.clone(),
                secrets: secrets.clone(),
                skills: skills.clone(),
                mcp: mcp.clone(),
                router: router.clone(),
                // A station's phrase: the brain goes on in the request the station opened (one per phrase).
                journal: Arc::new(move |start| {
                    offered.take(&start.device).unwrap_or_else(|| journal.begin_in(start, "own"))
                }),
                connector_tools: Arc::new(move |principal| connectors.tools(principal)),
            };
            let apps = plugins.clone();
            let titles: crate::thinking::catalog::AppTitles =
                Arc::new(move |id| apps.installed(id).map(|package| package.manifest.title.clone()));
            let known = characters.clone();
            let agents: crate::thinking::agent::Characters = Arc::new(move |id, language| {
                let character = known.character(id)?;
                let prompt = character.prompt_in(language).to_string();
                Some((character.title, prompt))
            });
            crate::links::thinking::ours(
                parts,
                personas.clone(),
                &access,
                settings.clone(),
                requests.clone(),
                Some(titles),
                Some(agents),
                Some(home_devices.clone() as Arc<dyn crate::door::Devices>),
            )
        };

        // The station link (session-registry.ts): the station's sessions, answered with the speech, the dialog, the
        // skills, the voice and the MCP servers, or relayed to Yandex, as the mode says. The offline watch counts
        // them.
        #[cfg(feature = "yandex-station")]
        let station_sessions = {
            // The emergency words' way back (src/gateway/uniproxy/rescue.rs): the station's own gateway changes its own
            // files; a computer's goes over SSH, as «Вернуть к Яндексу» does.
            let over_ssh = pc.rescue();
            let rescue = if placement.role() == crate::placement::service::Role::Station {
                Some(Arc::new(crate::placement::station_fs::OwnStation)
                    as Arc<dyn crate::gateway::uniproxy::rescue::StationRescue>)
            } else {
                over_ssh
            };
            // The station's own chain stands behind the switch too, for the phrases Thinking does not take.
            let station_door = crate::talk::thinking::DialogThinking::new(dialog.clone(), personas.clone());
            let station_door = Arc::new(station_door.with_talk(&talk));
            SessionRegistry::new(SessionDeps {
                codec: Arc::new(AapiCodec::new()),
                config: Arc::new(config.gateway.clone()),
                speech: speech.clone(),
                dialog: dialog.clone(),
                skills: skills.clone(),
                voice: voice.clone(),
                modes: mode_service.clone(),
                household: access.household.clone(),
                events: events.clone(),
                requests: Some(requests.clone()),
                mcp: Some(mcp.clone()),
                tools: Some(connectors.clone()),
                rescue,
                talk: Some(talk.clone()),
                characters: Some(characters.clone()),
                // The station's conversation goes through the door to Thinking (stage 3, part Н).
                door: station_door.clone(),
                // Thinking takes the station's phrases while the setting gives it the station (docs/plans/thinking.md).
                thinking: Some(crate::gateway::uniproxy::StationThinking {
                    door: Arc::new(
                        crate::thinking::Switch::with_parts(
                            station_door,
                            thinking.clone(),
                            settings.clone(),
                            own_parts.clone(),
                        )
                        .placing(crate::links::thinking::places(&chat, &access))
                        .planning(crate::links::thinking::planner(&thinking))
                        .asking(sense.clone()),
                    ),
                    takes: {
                        let settings = settings.clone();
                        Arc::new(move || crate::thinking::settings::Settings::of(&settings).takes_station())
                    },
                    // «На компьютере …» (docs/plans/touch-voice.md): a phrase that calls the computer's own part goes
                    // through the door whatever the setting, and the part answers.
                    calls: {
                        let parts = own_parts.clone();
                        Arc::new(move |text: &str| parts.called(text).is_some())
                    },
                    offers: offers.clone(),
                }),
                // An app's tool is named by its app on the journal's step, as on the computer (finding 20 of 11.12).
                titles: Some({
                    let apps = plugins.clone();
                    Arc::new(move |id: &str| apps.installed(id).map(|package| package.manifest.title.clone()))
                }),
            })
        };
        #[cfg(feature = "yandex-station")]
        home_devices.set_sessions(&station_sessions);
        #[cfg(feature = "yandex-station")]
        {
            // An app on the station that hears a word of its own wakes the station through its session (src/activator).
            plugin_services.set_activator(crate::activator::Activator::new(
                placement.role() == crate::placement::service::Role::Station,
                station_sessions.wake_station(),
            ));
            // The plugins' turn timer says «время вышло» on the device's live station; their schedules speak there too.
            plugin_skill.set_turns(station_sessions.turns());
            // «Готово» of a work said on the station that asked; once more after its next talk when it was cut.
            talk.set_turns(station_sessions.turns());
        }
        talk.follow_requests();
        // A thing removed — an app off the desk, a draft deleted — reaches its works by its id; what went while the
        // gateway was off is checked now.
        talk.follow_removals();
        talk.reconcile();
        // «Кто берёт задачи» told when it changes: screens that show the agents follow it instead of asking.
        crate::talk::agents_watch::watch(&talk);
        // A drive plugged in: the station asks about it when it is free, by the app «Папки» (its function
        // `driveFound`); the tile on the desk asks in any case (docs/plans/shared-folders.md, the owner's decision 3).
        #[cfg(feature = "yandex-station")]
        if let Some(drives) = bus.files().and_then(|files| files.drives()) {
            let turns = station_sessions.turns();
            let host = Arc::downgrade(&plugins);
            let watched = Arc::downgrade(&drives);
            drives.set_on_offer(Arc::new(move |offer: &crate::bus::providers::files::drives::Offer| {
                let (turns, host, watched, offer) = (turns.clone(), host.clone(), watched.clone(), offer.clone());
                tokio::spawn(async move {
                    let app = crate::bus::providers::files::FOLDERS_APP;
                    if !host.upgrade().is_some_and(|host| host.is_active(app)) || turns.busy("*") {
                        return;
                    }
                    use crate::skills::capabilities::{CapabilityName, Intent};
                    let mut intent = Intent::new(CapabilityName::Plugins, "drive");
                    intent.params.insert("plugin".into(), serde_json::json!(app));
                    intent.params.insert("handler".into(), serde_json::json!("driveFound"));
                    intent.params.insert("slots".into(), serde_json::json!({ "name": offer.name, "offer": offer.id }));
                    let id = offer.id.clone();
                    let still = Arc::new(move || watched.upgrade().is_some_and(|drives| drives.offer(&id).is_some()))
                        as Arc<dyn Fn() -> bool + Send + Sync>;
                    turns.ask("*", intent, format!("флешка · {}", offer.name), still).await;
                });
            }));
        }
        #[cfg(feature = "yandex-station")]
        {
            schedules.set_station(station_sessions.schedule_station());
            // The nights keep to the station's clock.
            let clock = station_sessions.schedule_station();
            sleep.set_zone(Arc::new(move || {
                crate::dialog::llm::limits::own_zone().or_else(|| crate::ear::ScheduleStation::timezone(&*clock))
            }));
        }
        // The station watch alerts through the calls' Telegram bot on a PC; the station's build has no bot.
        #[cfg(feature = "yandex-station")]
        let sessions: Arc<dyn ActiveSessions> = station_sessions.clone();
        // Without the Station's adapter no station is ever on the line.
        #[cfg(not(feature = "yandex-station"))]
        let sessions: Arc<dyn ActiveSessions> = Arc::new(NoStationSessions);
        let telegram: Option<Arc<dyn TelegramSender>> = pc.telegram();
        let station_watch = Arc::new(StationWatch::new(sessions, telegram, config.operations.clone(), events.clone()));
        // Only a station let in before is missed: a fresh install has none to miss (Windows test 21.11). Weak, as the
        // other closures the watch holds.
        {
            let known = Arc::downgrade(&stations);
            station_watch.set_known(Arc::new(move || known.upgrade().is_some_and(|stations| stations.any_approved())));
        }
        // The plugins' messages to the owner go the station watch's ways: the chat «Оповещения», the webhook, the Mac.
        schedules.set_notice(Arc::new(links::plugins::OwnerAlerts(station_watch.clone())));
        // So does a delayed command that came too late to run.
        {
            let watch = station_watch.clone();
            skills.later.set_notice(Arc::new(move |text: String| {
                let watch = watch.clone();
                tokio::spawn(async move { watch.tell(&text).await });
            }));
        }
        // The home line `/mcp/home`: an agent says, asks, writes to the phone and shows its own tasks; the station
        // speaks as for an app, the phone gets it the alerts' way, «Не беспокоить» holds the voice.
        let home_line = {
            let speaker = Arc::downgrade(&skills);
            let alerts = links::plugins::OwnerAlerts(station_watch.clone());
            let alerts: Arc<dyn crate::plugins::schedule::OwnerNotice> = Arc::new(alerts);
            crate::mcp::home_line::HomeLine::new(
                systems.clone(),
                Arc::new(move |device: String, text: String| {
                    let speaker = speaker.upgrade().and_then(|skills| skills.speaker());
                    Box::pin(async move {
                        match speaker {
                            Some(speaker) => speaker.say(device, text, None).await,
                            None => false,
                        }
                    })
                }),
                Arc::new(move |text: String| {
                    let alerts = alerts.clone();
                    Box::pin(async move {
                        alerts.ready()?;
                        alerts.tell(text).await;
                        Ok(())
                    })
                }),
                Arc::new(crate::skills::own::do_not_disturb_skill::is_on),
            )
        };
        // The outbox's ways to a person: the chat, the speaker near them, the phone the alerts' way.
        let outbox_channels = links::always_on::HomeChannels::new(
            &chat,
            &talk,
            &skills,
            Arc::new(links::plugins::OwnerAlerts(station_watch.clone())),
        );
        spine.outbox.set_channels(outbox_channels.clone());
        // The judge (D8): «Чутьё»'s `speak` on what rules A let through, with the person's wishes. Careful by default.
        spine.outbox.set_judge(links::always_on::SenseJudge::new(
            sense.clone(),
            &memory,
            crate::links::thinking::people(&access),
        ));
        // The background lane's executors: our Thinking for timers and events, the contacts' messages.
        {
            let tools = connectors.clone();
            let background = crate::talk::background::BackgroundThinking::new(
                dialog.clone(),
                crate::links::thinking::people(&access),
                Arc::new(move |principal| tools.tools(principal)),
                &spine.clock,
                &spine.outbox,
            );
            // The wake card: wishes, the timer's last run, «Сейчас», what memory knows, the thread's tail.
            let card = links::always_on::HomeWakeCard::new(&memory, &spine.clock, &talk, &chat);
            background.set_card(card.clone());
            spine.worker.register(crate::inbox::worker::THINKING, background);
            spine
                .worker
                .register(crate::talk::messages::EXECUTOR, crate::talk::messages::MessageTurns::new(&spine.outbox));
            // An agent's own timers: each that comes is a task of its system.
            let agents = crate::talk::agent_events::AgentEvents::new(&talk, crate::links::thinking::people(&access));
            agents.set_card(card);
            spine.worker.register(crate::talk::agent_events::AGENT, agents);
            // A turn whose system lives on a Турбо that sleeps wakes it first (section 12).
            spine.worker.set_sleeper(links::always_on::TurboSleeper::new(&house, &talk, &spine.outbox));
        }
        // The agents' timers on the home line, by `agent.timers`; their lines and the works' «Готово» through the
        // outbox's rules A.
        home_line.set_clock(&spine.clock);
        home_line.set_outbox(&spine.outbox);
        home_line.set_memory(&memory);
        talk.set_outbox(&spine.outbox);
        // The admins hear of the relay and of the sign-in from outside (docs/plans/self-host-stage3.md, 2.1 and 2.5).
        {
            let notices: Arc<dyn crate::core::notices::AdminNotices> =
                links::always_on::AdminLines::new(&spine.outbox, &access);
            helpers.set_notices(notices.clone());
            access.auth.set_notices(notices);
        }
        // The account at DuoWave: its news go out by the outbox, and a work its budget holds asks and answers
        // through it (docs/plans/cloud-subscription.md, stage 3).
        links::subscription::link_works(&brain, &talk, &spine.outbox, &access);
        spine.outbox.follow_requests(&events);
        links::always_on::record_results(&events, &spine.inbox, &talk);
        // One clock for everything (stage 5): the apps' rhythms and the delayed commands are its rows, run by their own
        // rules on its tick; the plugins' messages to the owner go through the outbox.
        {
            let apps: Arc<dyn crate::clock::Rider> = schedules.clone();
            spine.clock.ride(&apps);
            let later: Arc<dyn crate::clock::Rider> = skills.later.clone();
            spine.clock.ride(&later);
            schedules.set_outbox(&spine.outbox);
        }
        // «Приложения» at night (docs/plans/widgets-apps.md, «Updates»): a card of offers in each admin's general chat,
        // through the outbox as an app's offers go (links/plugins.rs).
        {
            let (chat, outbox, access) = (Arc::downgrade(&chat), Arc::downgrade(&spine.outbox), access.clone());
            let cards: crate::plugins::night::OfferCards = Arc::new(move |offers| {
                use crate::talk::offers;
                let (Some(chat), Some(outbox)) = (chat.upgrade(), outbox.upgrade()) else {
                    return Err("closing".to_string());
                };
                let (now, zone) = (crate::utils::time::now_ms(), crate::talk::chat::home_zone());
                let people: Vec<offers::Person> = access
                    .users
                    .list()
                    .map_err(|error| error.message)?
                    .into_iter()
                    .filter(|person| {
                        person.role == crate::core::identity::Role::Admin
                            && person.status == crate::access::users_repository::UserStatus::Active
                    })
                    .map(|person| offers::Person { id: person.id, name: person.name })
                    .collect();
                const SOURCE: &str = "sleep.apps";
                let gate = |thread: &str, words: &str| -> Result<(), String> {
                    use crate::outbox::{fuses, sources, Channel, NewItem, Why};
                    let key = crate::inbox::keys::thread(thread);
                    let item = NewItem::new(&key, sources::SYSTEM, Why::Offer, crate::door::Urgency::Whenever, words)
                        .fuse(fuses::offers(SOURCE))
                        .no_chat();
                    outbox
                        .said_by(item, Channel::Chat, "chat:card")
                        .map_err(|reason| crate::tr!(always_on::not_now_why, why = reason.words()))
                };
                let title = crate::tr!(plugins::apps);
                let mut lines = Vec::new();
                for person in &people {
                    let thread = crate::talk::threads::main_of(chat.db(), &person.id, now)
                        .map_err(|error| error.to_string())?
                        .id;
                    let items: Vec<serde_json::Value> = offers
                        .iter()
                        .map(|offer| {
                            serde_json::json!({
                                "title": offer.title, "phrase": offer.phrase, "why": offer.why, "thread": thread,
                            })
                        })
                        .collect();
                    let input = serde_json::json!({ "thread": thread, "items": items });
                    let answer = offers::offer_through(
                        &chat,
                        SOURCE,
                        &title,
                        std::slice::from_ref(person),
                        &input,
                        now,
                        zone,
                        &gate,
                    )?;
                    lines.extend(answer["line"].as_i64());
                }
                Ok(lines)
            });
            sleep.register(Arc::new(crate::plugins::night::AppsNight::new(plugins.clone(), cards)));
        }
        // The live lane's right of way: a phrase stops the background turn of its conversation at its next step.
        {
            let (worker, chats, people) =
                (Arc::downgrade(&spine.worker), Arc::downgrade(&chat), crate::links::thinking::people(&access));
            thinking.set_live(Arc::new(move |phrase: &crate::door::Phrase| {
                let Some(worker) = worker.upgrade() else { return };
                let thread = phrase.context.thread.clone().or_else(|| {
                    let principal = people(phrase.who.person.as_deref());
                    chats.upgrade()?.main_of(&principal).ok().map(|thread| thread.id)
                });
                if let Some(thread) = thread {
                    if worker.live(&crate::inbox::keys::thread(&thread)) {
                        tracing::info!(target: "inbox", "the background turn of {thread} gave way to a phrase");
                    }
                }
            }));
        }
        // «Чутьё» decides «сам или агенту» (docs/plans/agent-first.md): beside Thinking on each live phrase, at the one
        // gate of its first word and tools, and for a background batch that names nobody (the inbox's Picker).
        let first = crate::first::AgentFirst::new(&sense, &talk, crate::links::thinking::people(&access));
        spine.worker.set_picker(first.clone());
        {
            let (first_beside, chats) = (Arc::downgrade(&first), Arc::downgrade(&chat));
            thinking.set_beside(Arc::new(move |phrase: &crate::door::Phrase, principal, asked| {
                let Some(given_up) = asked else {
                    if let Some(first) = first_beside.upgrade() {
                        first.skip(&crate::talk::thinking::turn_of(phrase).origin);
                    }
                    return;
                };
                let thread = phrase
                    .context
                    .thread
                    .clone()
                    .or_else(|| chats.upgrade()?.main_of(principal).ok().map(|thread| thread.id));
                if let Some(first) = first_beside.upgrade() {
                    first.beside(crate::first::Task::of_phrase(phrase, principal, given_up), thread);
                }
            }));
            // The same phrase at the door, for its reading (docs/plans/sense-decision-models.md, stage Б1, Б2): the
            // picture of the moment, and the question its turn will ask beside.
            let (first_door, chats) = (Arc::downgrade(&first), Arc::downgrade(&chat));
            thinking.set_at_door(Arc::new(move |phrase: &crate::door::Phrase, principal, asked, cut| {
                let thread = phrase
                    .context
                    .thread
                    .clone()
                    .or_else(|| chats.upgrade()?.main_of(principal).ok().map(|thread| thread.id));
                // Only looked at here, and nothing is begun: its turn brings the word that gives it up.
                let task = crate::first::Task::of_phrase(phrase, principal, Default::default());
                first_door.upgrade()?.at_door(&task, thread.as_deref(), asked, cut)
            }));
            // The words a task begins with, when a decision model gave it away: it only picks (stage А).
            let words_by = Arc::downgrade(&dialog);
            first.set_words(Arc::new(move |question| {
                let dialog = words_by.upgrade();
                Box::pin(async move { crate::dialog::sense_models::words(&*dialog?, &question).await })
            }));
            let first_gate = Arc::downgrade(&first);
            talk.set_beside(Arc::new(move |lane: &str| {
                let (first, lane) = (first_gate.upgrade(), lane.to_string());
                Box::pin(async move {
                    match first {
                        Some(first) => first.gate(&lane).await,
                        None => crate::talk::Beside::Free,
                    }
                })
            }));
        }
        // An agent's cards are kept with its works (docs/plans/own-agent/result-cards.md).
        home_line.set_talk(&talk);
        // The cards a person pinned to a desk: their agent updates them (docs/plans/widgets-apps.md, §9).
        home_line.set_desk(&db, &events);
        // Their pictures and files: copies in the work's folder (`files/work/<id>`), taken from https addresses outside
        // the home network or from the built-in agent's shared folders. The folders of the works the table dropped as
        // it opened go now, before any new work.
        if let Some(media) = card_media {
            // The works still kept, and the quick model's cards a chat or a result still shows.
            let kept = talk.chat().map_or_else(|| Some(Default::default()), |chat| chat.card_folders()).map(|cards| {
                let mut kept = talk.works().ids();
                kept.extend(cards);
                kept
            });
            // A project's work keeps its cards' files in the project's `output` (docs/plans/projects-board.md,
            // decision 10); the sweep never touches it.
            let layer = Arc::downgrade(&talk);
            media.set_outputs(Box::new(move |work| layer.upgrade()?.output_of(work)));
            if let Some(given) = talk.chat().and_then(|chat| chat.given().cloned()) {
                let layer = Arc::downgrade(&talk);
                let owner_of = move |work: &str| {
                    let layer = layer.upgrade()?;
                    Some(layer.chat()?.owner_of_work(&layer.works.get(work)?))
                };
                media.set_given(given, Box::new(owner_of));
            }
            // A device that stepped down as the hub keeps no works: its sweep would take what is left of the home for
            // leftovers of a database that no longer knows it (the hand check of 15.12 lost the works' files so).
            let stepped_down = settings.get(&crate::home::hub_install::HUB_MOVED, None).is_some();
            let swept = kept.filter(|_| !stepped_down).map_or(0, |kept| media.sweep(&kept));
            if swept > 0 {
                tracing::info!(target: "mcp", "{swept} folder(s) of works gone removed with their cards' files");
            }
            home_line.set_media(media);
        }
        // The servers of «Подключения» with «Агенту можно»: an agent calls them through DuoWave, with DuoWave's keys
        // (docs/plans/own-agent/result-cards.md, stage 7).
        home_line.set_servers(mcp.clone());
        home_line.set_connectors(&connectors);
        if let Some(files) = bus.files().filter(|_| !cfg!(feature = "station")) {
            home_line.set_files(files);
            // What is said in a film or a recording, for the agents (docs/plans/chat-attach.md, section 10).
            home_line.set_speech(&speech);
        }
        // A sheet before an app's tool and «Без вопроса» speak the app's own words, not its ids.
        home_line.set_app_words(&plugins);
        // The home's skills (docs/plans/agent-first.md, §8): `skills/` in the state folder, the build's and «Рецепты».
        let agent_skills = {
            let host = Arc::downgrade(&plugins);
            let store =
                crate::agent_skills::SkillStore::new(state_dir.as_ref().map(|dir| dir.join("skills")), move || {
                    host.upgrade().map(|host| crate::plugins::recipes::Recipes::of(&host))
                });
            // The catalog's skill packages (kind `skill`).
            let host = Arc::downgrade(&plugins);
            store.set_catalog(move || host.upgrade().map(|host| host.skill_folders()).unwrap_or_default());
            let answers = Arc::downgrade(&store);
            // The talking model's own: the skills made for the talk.
            if let Err(error) = connectors.register(Arc::new(crate::mcp::talk_skill::TalkSkillConnector::new(&store))) {
                tracing::error!("{error}");
            }
            talk.set_quick_answers(Arc::new(move || answers.upgrade().map(|store| store.quick()).unwrap_or_default()));
            let (log, store_of) = (db.clone(), Arc::downgrade(&store));
            store.on_change(move |name, change, who| {
                use crate::course::{self, kinds, Event, How};
                // The connections changed: the boxes write the sets' `~~` blocks again; no skill changed.
                if name == "connections" {
                    return;
                }
                let origin = store_of.upgrade().and_then(|store| store.info(name)).map(|skill| skill.origin.as_str());
                let who = if who == "person" { course::HOUSEHOLD.to_string() } else { who.to_string() };
                let event = Event::new(
                    course::course_or_new(course::current().as_deref()),
                    kinds::SKILL_CHANGE,
                    who,
                    How::Said,
                )
                .data(serde_json::json!({ "skill": name, "what": change.as_str(), "origin": origin }));
                log.course().write(event);
            });
            // A skill package from the catalog installed, updated or removed: the boxes write their skills again.
            let store_of = Arc::downgrade(&store);
            plugins.on_skills_changed(move || {
                if let Some(store) = store_of.upgrade() {
                    store.catalog_changed();
                }
            });
            home_line.set_skills(&store);
            workshop.set_skills(&store);
            // A set's skill is told what this home connected for each `~~` word (docs/plans/connections.md, §4).
            let connected_of = Arc::downgrade(&mcp);
            store.set_connected(move || connected_of.upgrade().map(|mcp| mcp.connected()).unwrap_or_default());
            // A skill an agent wrote for a person's task is switched on by their «да» at its end (stage 3 of
            // docs/plans/agent-first-decisions.md).
            let switch_of = Arc::downgrade(&store);
            talk.set_skills(Arc::new(move |name: &str, on: bool| {
                switch_of.upgrade().ok_or_else(|| "no skills here".to_string())?.switch(name, on)
            }));
            store
        };
        // The home's sets (docs/plans/connections.md, §4).
        let sets = crate::sets::SetsService::new(db.clone(), plugins.clone(), catalog.clone(), mcp.clone());
        sets.set_skills(&agent_skills);
        // The home's passport (docs/plans/agent-first.md, §9): every floor gives its list, and `home_brief` reads it.
        {
            use crate::talk::passport::{brain_parts, FnPart, PassportConnector};
            let passport = home_line.passport();
            brain_parts(&passport, &talk, Some(&memory));
            let host = Arc::downgrade(&plugins);
            passport.add(Arc::new(FnPart {
                id: "apps",
                title: "Apps",
                short: Box::new(move |_| {
                    let lines: Vec<String> = host
                        .upgrade()?
                        .visible_all()
                        .iter()
                        .map(|package| {
                            let about = package.manifest.description.as_deref().unwrap_or_default();
                            let about: String = about.lines().next().unwrap_or_default().chars().take(90).collect();
                            format!("- {}: {about}", package.manifest.title)
                        })
                        .collect();
                    (!lines.is_empty()).then(|| lines.join("\n"))
                }),
                full: None,
            }));
            let servers = Arc::downgrade(&mcp);
            passport.add(Arc::new(FnPart {
                id: "connections",
                title: "Connections an agent may use",
                short: Box::new(move |_| {
                    use crate::mcp::agent_servers::Servers;
                    let passed = servers.upgrade()?.passed();
                    let mut by_server: Vec<(String, usize)> = Vec::new();
                    for tool in &passed {
                        match by_server.iter_mut().find(|(title, _)| *title == tool.server_title) {
                            Some((_, count)) => *count += 1,
                            None => by_server.push((tool.server_title.clone(), 1)),
                        }
                    }
                    let lines: Vec<String> =
                        by_server.iter().map(|(title, count)| format!("- {title}: {count} tools")).collect();
                    (!lines.is_empty()).then(|| lines.join("\n"))
                }),
                full: None,
            }));
            passport.add(Arc::new(crate::links::thinking::DevicesPart {
                home: Arc::downgrade(&home_devices),
                helpers: Arc::downgrade(&helpers),
                house: Arc::downgrade(&house),
            }));
            if let Err(error) = connectors.register(Arc::new(PassportConnector::new(&passport))) {
                tracing::error!("{error}");
            }
            // `open_place` and `open_project` (docs/plans/agent-first.md, §1): the face's and the agents'.
            let places = crate::talk::places::PlacesConnector::new(&chat);
            if let Err(error) = connectors.register(Arc::new(places)) {
                tracing::error!("{error}");
            }
            // The home's projects, chats and works on the home line (docs/plans/agent-first.md, §7): the agents' only.
            let home_tools = crate::talk::home_tools::HomeToolsConnector::new(&chat, &talk);
            if let Err(error) = connectors.register(Arc::new(home_tools)) {
                tracing::error!("{error}");
            }
            // What plays in the home and how loud, for the agents: by the rule a phone's phrase goes by.
            let player = crate::talk::player_tools::PlayerConnector::new(&skills, &talk);
            if let Err(error) = connectors.register(Arc::new(player)) {
                tracing::error!("{error}");
            }
        }
        // «Свой агент» by its address (docs/plans/own-agent/first-version.md): every connection kept is bound now, so
        // its agent is in «Работы» before it first calls home.
        let agent_links = crate::mcp::agent_link::AgentLinks::new(
            home_line.clone(),
            settings.clone(),
            secrets.clone(),
            config.app.public_port.unwrap_or(config.app.port),
        );
        agent_links.set_box_hosts(Arc::new(crate::computer::box_hosts));
        // A task the account at DuoWave stopped waits for it and goes on (docs/plans/cloud-subscription.md, stage 3).
        agent_links.set_account(brain.board());
        agent_links.bind_all();
        // The simple agent (docs/plans/agent-first.md, §5): its connection made, kept or taken away as
        // `simple_agent.on` says; its door is this hub.
        let simple_agent = crate::agents::simple::SimpleAgent::new(
            dialog.clone(),
            home_line.clone(),
            settings.clone(),
            router.clone(),
            spine.outbox.clone(),
            placement.role() == crate::placement::service::Role::Station,
        );
        simple_agent.set_workshop(&workshop);
        // An agent's bench calls belong to its tasks: the draft is the work's (stage 3 of
        // docs/plans/agent-first-decisions.md).
        workshop.set_talk(&talk);
        workshop.set_tasks(home_line.clone());
        crate::plugins::workshop::revoke_build_keys(&access.keys);
        if let Err(error) = agent_links.ensure_simple(&access.keys, simple_agent.on()) {
            tracing::warn!(target: "mcp", "the simple agent is not connected: {}", error.message);
        }
        // The names of what speaks, for the wishes «Чутьё» suggests after «Это надо было сказать».
        outbox_channels.set_titles(links::always_on::titles(&agent_links, &spine.clock));
        // The built-in agent on a Mac (src/computer, own_agent): one of these connections, made by DuoWave itself.
        pc.own_agent(&base, &access, &agent_links);
        let retention = Arc::new(RetentionService::new(
            config.gateway.recorder.dir.clone(),
            config.operations.retention_days,
            config.operations.journal_cap,
        ));

        // A computer's stations' gateways: its addresses, the watch's way to tell, «none missing here», the bot's
        // messages to them (src/computer).
        pc.station_watch(&station_watch, &settings, &skills);
        {
            let watch = station_watch.clone();
            events.on("safety-alert", move |event| {
                if let crate::core::events::GatewayEvent::SafetyFired { what, .. } = &*event {
                    let text = match what.as_str() {
                        "previous-version" => {
                            "Страховка: новая версия DuoWave на колонке не поднялась — вернулась прежняя."
                        }
                        _ => "Страховка: DuoWave на колонке не поднимался — колонка вернулась к прежнему адресу.",
                    };
                    let watch = watch.clone();
                    tokio::spawn(async move { watch.tell(text).await });
                }
            });
        }

        // The check chat (ask.controller.ts) asks the dialog.
        mcp.attach_dialog(Arc::new(links::dialog::AskBrain(dialog.clone())));

        // /health reads the speech, the dialog, the voice and the skills (health-status.service.ts); the station
        // link adds its own source for the sessions and the station.
        health.add_sources(Arc::new(links::health::ModuleHealth {
            settings: settings.clone(),
            speech: speech.clone(),
            dialog: dialog.clone(),
            voice: voice.clone(),
            skills: skills.clone(),
        }));
        // The station link's part of /health: the sessions open now and the station's presence.
        #[cfg(feature = "yandex-station")]
        health.add_sources(Arc::new(links::health::StationLinkHealth {
            sessions: station_sessions.clone(),
            watch: station_watch.clone(),
        }));

        // The Yandex connector reads the station link's sessions.
        #[cfg(feature = "yandex-station")]
        connectors.set_station_sessions(station_sessions.clone());

        // An update on the station (src/updates/trial.rs): whether the station is quiet now, its apps switched off for a
        // trial's memory and back. A trial that switched them off holds them from its start.
        updates.set_station_hooks(Arc::new(StationUpdateHooks {
            #[cfg(feature = "yandex-station")]
            sessions: Arc::downgrade(&station_sessions),
            apps: skills.app_playback.clone(),
            plugins: Arc::downgrade(&plugins),
        }));
        if updates.holds_apps() {
            plugins.hold_apps(true);
        }
        let of_updates = Arc::downgrade(&updates);
        placement.set_quiet(Arc::new(move || of_updates.upgrade()?.quiet()));

        // ── The links end here. ──

        let watch = Arc::new(crate::plugins::watch::WatchPages::new(
            config.data_dir.clone().unwrap_or_else(|| std::path::PathBuf::from("data")).join("watch"),
        ));
        // Publishers (capabilities/publish.rs): the gateway's own first, then the platforms' upload pages.
        let publishers = Arc::new(crate::capabilities::publish::Publishers::new());
        publishers.register(Arc::new(crate::capabilities::publish::Watch { pages: watch.clone() }));
        pc.publishers(&publishers);
        publishers.register_upload_pages();
        plugin_services.set_publishers(&publishers);
        let pc = pc.done(&events);
        if let Some(home) = pc.home() {
            let _ = computer_home.set(home);
        }

        let hub_move = crate::home::hub_move::HubMove::new(
            config.clone(),
            db.clone(),
            settings.clone(),
            secrets.clone(),
            identity.clone(),
            helpers.clone(),
            placement.clone(),
        );
        let app = Arc::new(App {
            hub_move,
            config,
            db,
            events,
            secrets,
            settings,
            home_networks,
            identity,
            egress,
            access,
            requests,
            request_offers: offers,
            live,
            health,
            connectors,
            connector_settings,
            hosts,
            updates,
            personas,
            brain,
            oauth,
            dialog,
            router,
            memory,
            reflection,
            sleep,
            speech,
            voice,
            mcp,
            skills,
            workshop,
            talk,
            chat,
            search,
            systems,
            home_line,
            agent_links,
            agent_skills,
            sets,
            simple_agent,
            thinking,
            own_parts,
            inbox: spine.inbox,
            worker: spine.worker,
            clock: spine.clock,
            outbox: spine.outbox,
            history,
            plugins,
            tasks,
            schedules,
            files,
            watch,
            result_pages: Arc::default(),
            publishers,
            voices,
            midi,
            house,
            bus,
            screen,
            catalog,
            streams,
            characters,
            stations,
            presence,
            station_watch,
            retention,
            language_packs: tokio_util::sync::CancellationToken::new(),
            placement,
            availability,
            helpers,
            cloud_speech,
            home_server,
            pc,
            phone_talks: crate::channel::phone::PhoneTalks::new(),
            served: Default::default(),
            modes: mode_service,
            #[cfg(feature = "yandex-station")]
            sessions: station_sessions,
            joins: Arc::new(crate::home::join::Joins::new()),
            started: Instant::now(),
            started_at: now_iso(),
        });
        // What the helpers take of the gateway once it is built (src/links/helpers.rs): the built-in helper's late
        // parts (stage 6), the link's door (stage 7), and where a linked helper's own requests (`up`) go.
        crate::links::helpers::attach(&app);
        // What a computer takes of the gateway once it is built: the built-in helper's late parts, the link's door,
        // the home it is the Turbo of (src/computer).
        crate::computer::attach(&app);
        // The talk through the home's phones: every hub takes it, one on a speaker too.
        crate::links::phone_talk::attach(&app);
        // The word's apps reach the computer's own ear through the gateway (stage 3, «К10»).
        plugin_services_late.set_app(&app);
        Ok(app)
    }

    /// The language packs (docs/plans/multilingual-speech.md): the kinds read here with their built-in `ru` and `en`,
    /// the wake words a command loses, and the packs of other languages from our server, kept in `STATE_DIR/packs` and
    /// refreshed daily, where a server is named (`language_packs_server`).
    fn start_language_packs(&self) {
        crate::skills::commands::register();
        crate::skills::commands::set_wake_words(&self.config.speech.asr.wake_words);
        crate::talk::pack::register();
        crate::thinking::words::register();
        duowave_brain::sense::words::register();
        // The words' kinds: the gateway's own and the panel's, in a language not built in.
        crate::locale::text::register();
        crate::locale::panel::register();
        let Some(server) = language_packs_server(self.config.updates.language_packs_url.as_deref()) else { return };
        let Some(state) = self.config.skills.state_dir.as_deref() else { return };
        let keys: Vec<String> = self.config.plugins.catalog_key.iter().cloned().collect();
        let packs = crate::locale::packs::global().clone();
        match crate::locale::packs::refresh::Refresh::new(
            packs,
            state.join("packs"),
            &server,
            &keys,
            crate::utils::http::client(),
        ) {
            Ok(refresh) => {
                refresh.start(self.language_packs.clone());
            }
            Err(error) => tracing::warn!(target: "packs", "the language packs are not refreshed: {error}"),
        }
    }

    /// Stops what runs beside the HTTP server: MCP connections and their programs, the skills' tasks.
    pub async fn shutdown(&self) {
        // Goodbye to the home network's caches: this gateway is not there to be found any more.
        self.pc.goodbye().await;
        // The helpers' looks end: an engine started again in its process leaves no tick behind; the links close.
        self.helpers.stop();
        // Who this computer helped, and when it last saw them.
        self.pc.persist();
        self.mcp.shutdown().await;
        self.skills.shutdown();
        // Before the apps stop: what they ran was cut short by the gateway, not by them.
        self.tasks.shutdown();
        self.plugins.shutdown();
        // Their programs end with the gateway: asked to stop above, the ones left after their grace are killed.
        self.plugins.programs_ended(APPS_STOP_LIMIT).await;
        self.schedules.stop();
        // The background turns stop at their next step; their events wait in the inbox for the next start.
        self.worker.stop();
        self.clock.stop();
        self.outbox.stop();
        self.sleep.stop();
        // Every page's notes let go: no note sounds on after the gateway.
        self.midi.stop();
        self.characters.shutdown();
        // On the way down keep every reachable station's «last seen», so a restart shows it reconnecting.
        self.presence.stop();
        self.station_watch.stop();
        self.retention.stop();
        self.language_packs.cancel();
        self.router.stop();
        // The agents in work folders end their turns: their works are interrupted, «продолжай» goes on.
        self.pc.stop_works();
        // Recognition's worker and the own voice's server end with the gateway (src/computer).
        self.pc.shutdown().await;
    }

    /// The gateway stops: what would hold the server's graceful close ends now (the station clients' polls and
    /// streams, the calls' sockets) and the bridges leave.
    pub fn before_shutdown(&self) {
        // From here on a work's cut run is no end of it, and the agents leave before what they work through goes.
        self.talk.close();
        self.agent_links.leave();
        // A computer's calls end; the homes' links hear that this helper stops, its own links close (src/computer).
        self.pc.before_shutdown();
        self.helpers.stop_links();
        // The stations' sockets are cut: they reconnect to the next gateway.
        #[cfg(feature = "yandex-station")]
        self.sessions.stop();
        // The streams relayed to the stations end: endless, they would hold the close.
        self.streams.close();
    }
}

/// The gateway behind a caller — `caller.app()` — for the modules that still take it whole (their `-> app` in
/// gateway/layers.json). A module whose routes say what they use (src/platform/http/state.rs) stops needing it.
/// Where the language packs come from: LANGUAGE_PACKS_URL (`off`: nowhere), else ours in a release build, the one
/// the packages' feed is built into; a local build and the tests ask nobody.
fn language_packs_server(configured: Option<&str>) -> Option<String> {
    match configured.map(str::trim).filter(|url| !url.is_empty()) {
        Some(url) if url.eq_ignore_ascii_case("off") => None,
        Some(url) => Some(url.to_string()),
        None => option_env!("DUOWAVE_PACKAGES_FEED").map(|_| crate::locale::packs::refresh::SERVER.to_string()),
    }
}

pub trait CallerApp {
    fn app(&self) -> &App;
}

impl CallerApp for crate::platform::http::Caller {
    fn app(&self) -> &App {
        self.gate().as_any().downcast_ref::<App>().expect("a caller is checked against this gateway itself")
    }
}

/// Every route of the gateway, behind the Host check and the error envelope; the station's voice socket ahead of them.
pub fn router(app: Arc<App>) -> Router {
    let names = app.hosts.clone();
    let routes = Router::new()
        .merge(crate::access::routes())
        .merge(crate::requests::routes())
        .merge(crate::live::routes())
        .merge(crate::speech::cloud_speech::routes())
        .merge(crate::health_status::routes())
        .merge(crate::panel::routes())
        .merge(crate::connectors::routes())
        .merge(crate::updates::router())
        .merge(crate::updates::home::router())
        .merge(crate::gateway::media::router())
        .merge(crate::dialog::routes())
        .merge(crate::router::routes::routes())
        .merge(crate::thinking::routes::routes())
        .merge(crate::memory::routes())
        .merge(crate::courses::routes())
        .merge(crate::sleep::routes())
        .merge(crate::outbox::routes::routes())
        .merge(crate::clock::routes::routes())
        .merge(crate::models::router())
        .merge(crate::helpers::home_voice::routes())
        .merge(crate::mcp::routes())
        .merge(crate::mcp::home_line::routes())
        .merge(crate::mcp::agent_link::routes())
        .merge(crate::agent_skills::routes())
        .merge(crate::sets::routes())
        .merge(crate::agents::simple::routes())
        // The model door for agents (crates/duowave-apps/src/mcp/agent_model.rs): «Мозг» with DuoWave's own key.
        .merge(crate::mcp::agent_model::routes())
        .merge(crate::oauth::routes())
        .merge(crate::plugins::routes())
        .merge(crate::icons::routes())
        .merge(crate::bus::routes::routes())
        .merge(crate::client::routes())
        .merge(crate::client::chat::routes())
        .merge(crate::client::attach::routes())
        .merge(crate::client::files::routes())
        .merge(crate::client::pictures::routes())
        .merge(crate::client::desk::routes())
        .merge(crate::client::tasks::routes())
        .merge(crate::client::results::routes())
        .merge(crate::client::result_pages::routes())
        .merge(crate::client::result_shots::routes())
        .merge(crate::bus::providers::files::routes::routes())
        .merge(crate::screen::routes::routes())
        .merge(crate::skills::media::here::routes())
        .merge(crate::midi::routes::routes())
        .merge(crate::skills::own::later_skill::routes())
        .merge(crate::plugins::workshop::routes::routes())
        .merge(crate::plugins::history::routes::routes())
        .merge(crate::talk::listen::routes())
        // The live ear of the home's phones: dictation, and the talk through a phone.
        .merge(crate::channel::listen_live::routes())
        .merge(crate::talk::routes())
        .merge(crate::talk::board_routes::routes())
        .merge(crate::talk::task_routes::routes())
        .merge(crate::talk::systems::routes())
        .merge(crate::locale::routes())
        .merge(crate::egress::routes::routes())
        .merge(crate::apps::host_http::routes())
        .merge(crate::plugins::watch::router())
        .merge(crate::capabilities::routes::routes())
        .merge(crate::tasks::routes::routes())
        .merge(crate::characters::routes())
        .merge(crate::stations::router())
        .merge(crate::placement::router())
        .merge(crate::home_server::router())
        .merge(crate::helpers::routes::router())
        .merge(crate::home::routes())
        // Where the hub is and its move (docs/plans/self-host.md, 2.3–2.4).
        .merge(crate::home::hub_move::routes())
        // The bridge of this gateway's own clients to its linked helpers (src/helpers/link.rs).
        .merge(crate::helpers::link::via_routes())
        .merge(crate::voice_lab::router());
    // The Station's adapter (src/gateway, behind its own feature): the station's API (/api/v1/station, /debug) and the
    // routes of a Station that is an ear of the centre. Its voice socket comes before the routes (below).
    #[cfg(feature = "yandex-station")]
    let routes = routes
        .merge(crate::gateway::station_http::router())
        .merge(crate::gateway::debug::router())
        .merge(crate::home::ear::routes());
    // A computer's: our calls, Windows' reach, the works in folders, the helper's pass to the station's gateway; the
    // station's build has none of them (src/computer).
    let routes = crate::computer::routes(routes);
    let routes = routes
        .fallback(not_found)
        // After every route: a path that exists with another method is Express's 404 too, not 405.
        .method_not_allowed_fallback(not_found)
        .with_state(app.clone());
    // An ear of the home's centre (src/home/ear.rs, stage 4): the home is edited at the centre, not here.
    #[cfg(feature = "yandex-station")]
    let routes = routes.layer(axum::middleware::from_fn_with_state(app.clone(), crate::home::ear::guard));
    // A home paused for its hub's move takes no changes through the API (src/home/hub_move.rs).
    let routes =
        routes.layer(axum::middleware::from_fn_with_state(app.hub_move.clone(), crate::home::hub_move::pause_guard));
    // A session from outside lasts a month from its last use: its answers carry a fresh token (docs/plans/
    // self-host-stage3.md, 2.6).
    let routes = routes.layer(axum::middleware::from_fn_with_state(app.access.clone(), crate::access::renew_token));
    let routes = routes
        .layer(axum::middleware::from_fn(error_bodies))
        // The language of the request (`Accept-Language`): the views of the apps answer in it (src/locale).
        .layer(axum::middleware::from_fn(crate::locale::request_language))
        .layer(axum::middleware::from_fn_with_state(names, security));
    // The station's voice socket (an upgrade to UNIPROXY_PATH), before the Host check: Node's 'upgrade' listener never
    // went through Express's middleware. The upgrade has its own checks.
    #[cfg(feature = "yandex-station")]
    let routes = routes.layer(axum::middleware::from_fn_with_state(
        app.clone(),
        crate::gateway::uniproxy::uniproxy_server::station_socket::<Arc<App>>,
    ));
    // The link's door for a proxy on a computer, outermost (src/computer).
    crate::computer::outermost(routes, &app)
}

/// How long the server's graceful close waits for the requests still open once the stop began: past it they are cut.
/// On the station on 20.11.2026 a radio stream relayed to the station (`/media/stream`, endless) held the close for
/// good, and nothing after it ran — the apps' programs were never stopped, the process never ended.
pub const DRAIN_LIMIT: Duration = Duration::from_secs(4);
/// How long the services beside the server have to stop (`App::shutdown`): past it the gateway goes on to its end.
pub const SERVICES_LIMIT: Duration = Duration::from_secs(6);
/// The longest a stop of the program takes from its signal (`run`): past it the process ends anyway, the apps'
/// programs killed first. Under the station's service's own wait (gateway.sh, 14 s), which kills a gateway that
/// outlives it, and that under the 20 s a command over SSH has (stations/connect/station_shell.rs, `RUN_MS`).
pub const EXIT_LIMIT: Duration = Duration::from_secs(12);
/// How long the apps' programs have to end once asked (each has three seconds before it is killed by its supervisor).
const APPS_STOP_LIMIT: Duration = Duration::from_secs(4);

/// Serves the router on a listener until `shutdown` resolves, then stops the services that run beside it. A computer
/// that helps serves the link's own TLS port beside it, on the same address (src/helpers/link_serve.rs): both end
/// together, and both ports are free when this returns. Neither waits for good: the open requests get `DRAIN_LIMIT`
/// once `shutdown` resolved, the services `SERVICES_LIMIT`.
pub async fn serve(
    app: Arc<App>,
    listener: TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let stopping = app.clone();
    // Apps reach the Host API at the address the server really listens on.
    if let Ok(address) = listener.local_addr() {
        // On its one address when BIND_ADDRESS names it (a pretend station), else on this machine's loopback.
        let host = if address.ip().is_unspecified() { "127.0.0.1".to_string() } else { address.ip().to_string() };
        app.plugins.set_gateway_url(format!("http://{host}:{}", address.port()));
        // Builders outside the Workshop reach its bench here (docs/plans/widgets-apps.md, §10).
        app.workshop.set_bench_url(format!("http://{host}:{}/mcp/workshop", address.port()));
        app.helpers.set_local_port(address.port());
        // imprint.py hears the words of a take through this gateway when recognition is inside it.
        app.pc.listening(address.port());
    }
    // A computer's link port beside the HTTP one (src/computer).
    let link = crate::computer::bind_link(&app, &listener).await;
    let link_stop = tokio_util::sync::CancellationToken::new();
    let stop_link = link_stop.clone();
    // Cancelled once the stop began: from then on the open requests have DRAIN_LIMIT.
    let draining = tokio_util::sync::CancellationToken::new();
    let drain_began = draining.clone();
    let routes = router(app.clone());
    let shared = Arc::new(routes.clone());
    *app.served.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::downgrade(&shared);
    let own_port = listener.local_addr().map(|address| address.port()).unwrap_or(app.config.app.port);
    let home_door = crate::computer::serve_home_door(app.clone(), routes.clone(), own_port, link_stop.clone());
    let main = axum::serve(listener, routes.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            shutdown.await;
            // No app's code is loaded from now on: an event of the stop itself (a station offline) loaded the radio
            // on the station on 20.11.2026.
            stopping.plugins.close();
            // What would hold the graceful close ends now: the panel's live streams, the station clients' polls and
            // streams, the calls' sockets, the links.
            stopping.live.shutdown();
            stopping.before_shutdown();
            stop_link.cancel();
            drain_began.cancel();
        });
    let serving = async {
        let main = async {
            let served = crate::computer::serve_with(&app, link, main, link_stop.clone()).await;
            // The home network's door never outlives the main port, however that one ended.
            link_stop.cancel();
            served
        };
        tokio::join!(main, home_door).0
    };
    let served = tokio::select! {
        served = serving => served,
        () = async {
            draining.cancelled().await;
            tokio::time::sleep(DRAIN_LIMIT).await;
        } => {
            tracing::warn!("requests still open {} s after the stop began: cut", DRAIN_LIMIT.as_secs());
            Ok(())
        }
    };
    drop(shared);
    if tokio::time::timeout(SERVICES_LIMIT, app.shutdown()).await.is_err() {
        tracing::warn!(
            "the services did not stop within {} s: the gateway ends without them",
            SERVICES_LIMIT.as_secs()
        );
    }
    // What is still going is journaled as cancelled, and the event log's queue is written: its writer runs once a
    // second, so the events of the stop's last second would be lost (codes turned on, then the app quit at once).
    app.requests.shutdown();
    crate::course::flush(&app.db);
    served
}

/// The gateway as the program runs it: build, listen on PORT, serve until Ctrl+C or SIGTERM.
pub async fn run(config: Config) -> anyhow::Result<()> {
    let port = config.app.port;
    let bind = config.app.bind_address.unwrap_or(std::net::IpAddr::from([0, 0, 0, 0]));
    // A pretend station or the Turbo beside them (docs/plans/pretend-stations.md): its search and its connections;
    // the station's own build plays none (src/computer).
    let pretend = crate::computer::pretend(&config)?;
    let app = App::build(config)?;
    // The networks the admin added count for what stays at home, in this process (operations/networks.rs).
    app.home_networks.serve();
    app.start().await?;
    crate::computer::pretend_started(&app, pretend).await;
    let listener = TcpListener::bind((bind, port)).await?;
    tracing::info!("HTTP server running on {bind}:{port}");
    // A hub on a rented server answers on its public address unless told otherwise (docs/plans/self-host.md, stage 1):
    // say so at the start. In a container the adapters are the container's: deploy/server/ binds it there.
    if bind.is_unspecified() {
        let own = crate::computer::own_networks();
        let open =
            crate::operations::networks::exposed(&crate::operations::networks::reaches(&own, &app.home_networks.all()));
        if !open.is_empty() {
            tracing::warn!(
                "the hub answers on internet addresses too: {}. Sign-in from outside is {}. Let it listen on the private \
                 network only (BIND_ADDRESS, deploy/server/), or close port {port} in the firewall",
                open.join(", "),
                if app.config.gateway.panel_remote { "on (PANEL_REMOTE)" } else { "off" }
            );
        }
    }
    let plugins = app.plugins.clone();
    let stop = async move {
        let again = shutdown_signal().await;
        // The program's stop has an end: past EXIT_LIMIT, or at a second signal, the process ends anyway.
        exit_deadline(EXIT_LIMIT, again, plugins);
    };
    serve(app.clone(), listener, stop).await?;
    // What is still going is journaled as cancelled before the database closes.
    app.requests.shutdown();
    // No app's program outlives the gateway, whatever stopped it.
    app.plugins.kill_programs_now();
    Ok(())
}

/// The stop of the program has an end: a thread of its own (the runtime may be what holds it) ends the process
/// `limit` after the signal, and a second signal ends it at once — the apps' programs killed first. On the station on
/// 20.11.2026 the stop hung and a second TERM went unheard: the process stayed until the station rebooted.
fn exit_deadline(limit: Duration, again: futures::future::BoxFuture<'static, ()>, plugins: Arc<PluginHost>) {
    let late = plugins.clone();
    let spawned = std::thread::Builder::new().name("exit-deadline".into()).spawn(move || {
        std::thread::sleep(limit);
        exit_now(&format!("the stop took longer than {} s", limit.as_secs()), &late);
    });
    if let Err(error) = spawned {
        tracing::warn!("the stop's deadline did not start: {error}");
    }
    tokio::spawn(async move {
        again.await;
        exit_now("a second signal during the stop", &plugins);
    });
}

fn exit_now(why: &str, plugins: &PluginHost) -> ! {
    tracing::warn!("{why}: the gateway ends now");
    plugins.kill_programs_now();
    std::process::exit(1)
}

/// Ctrl+C, or SIGTERM from a service manager. Resolves with the next one: once tokio listens for a signal it no longer
/// ends the process by itself, so a second TERM is heard only through this.
pub async fn shutdown_signal() -> futures::future::BoxFuture<'static, ()> {
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    let first = async {
        #[cfg(unix)]
        if let Some(signal) = terminate.as_mut() {
            signal.recv().await;
            return;
        }
        std::future::pending::<()>().await
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        () = first => {},
    }
    tracing::info!("shutting down");
    Box::pin(async move {
        #[cfg(unix)]
        let next = async {
            match terminate.as_mut() {
                Some(signal) => {
                    signal.recv().await;
                }
                None => std::future::pending::<()>().await,
            }
        };
        #[cfg(not(unix))]
        let next = std::future::pending::<()>();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            () = next => {},
        }
    })
}

/// The live stations' count without the Station's adapter: none, ever (the offline watch reads it).
#[cfg(not(feature = "yandex-station"))]
struct NoStationSessions;

#[cfg(not(feature = "yandex-station"))]
impl ActiveSessions for NoStationSessions {
    fn active_count(&self) -> usize {
        0
    }
}

/// What an update on the station asks of the rest of the gateway (src/updates/trial.rs).
struct StationUpdateHooks {
    #[cfg(feature = "yandex-station")]
    sessions: std::sync::Weak<SessionRegistry>,
    apps: Arc<crate::skills::media::app_playback::AppPlayback>,
    plugins: std::sync::Weak<PluginHost>,
}

impl crate::updates::StationHooks for StationUpdateHooks {
    fn quiet(&self) -> bool {
        #[cfg(feature = "yandex-station")]
        let stations_quiet = self.sessions.upgrade().is_none_or(|sessions| sessions.quiet());
        #[cfg(not(feature = "yandex-station"))]
        let stations_quiet = true;
        stations_quiet && !self.apps.any_playing()
    }

    fn pause_apps(&self) -> futures::future::BoxFuture<'static, Vec<String>> {
        let plugins = self.plugins.upgrade();
        Box::pin(async move {
            match plugins {
                Some(plugins) => plugins.pause_apps().await,
                None => Vec::new(),
            }
        })
    }

    fn resume_apps(&self) {
        if let Some(plugins) = self.plugins.upgrade() {
            plugins.hold_apps(false);
        }
    }
}
