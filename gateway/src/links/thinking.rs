//! Thinking behind the door (docs/plans/thinking.md): the gateway makes `OurThinking` once, from the talk's parts, the
//! characters and the setting `thinking`, and every door the audio side talks to stands on the switch
//! (`thinking::Switch`): per phrase ours, or the talk layer's stand-in, as the setting `thinking.implementation` says;
//! a second agent's own Thinking takes the phrases said to it (stage M10). The home's devices it asks about are the
//! stations on the line and this computer (`HomeDevices`).

use std::sync::Arc;

use crate::access::AccessService;
use crate::app::App;
use crate::core::identity::principal::user_principal;
use crate::door::{Device, Kind};
use crate::talk::thinking::People;
use crate::thinking::{Deps, OurThinking, Switch};
use duowave_brain::door::Thinking;

/// A station's name nobody chose (stations/service.rs, `first_name`): not a room.
#[cfg(feature = "yandex-station")]
const NO_ROOM: &str = "Колонка";

/// The home's devices as Thinking asks them (`door::Devices`): the stations on the line now, each with the room its
/// name says («Кухня»), its hands and whether someone talks with it or it rings; and this computer, where the
/// gateway runs on one, with its timers once its voice rings them (stage 6 of docs/plans/agent-first-decisions.md).
/// What each of them plays and how loud, a stop said into a phone is for (docs/plans/control-from-anywhere.md).
/// A station relayed to Yandex (the mode «Алиса») is Yandex's: not among them. Each session is asked for its state:
/// nobody asks for the devices, or gives Thinking a phrase, while they hold a session's.
pub struct HomeDevices {
    stations: Arc<crate::stations::StationsService>,
    computer: bool,
    /// The timers the gateway keeps and rings (the computer has its hand `timers` while something rings them), and what
    /// each device plays.
    skills: Arc<crate::skills::SkillsService>,
    #[cfg(feature = "yandex-station")]
    sessions: std::sync::OnceLock<std::sync::Weak<crate::gateway::uniproxy::SessionRegistry>>,
}

impl HomeDevices {
    pub fn new(
        stations: Arc<crate::stations::StationsService>,
        computer: bool,
        skills: Arc<crate::skills::SkillsService>,
    ) -> Arc<HomeDevices> {
        Arc::new(HomeDevices {
            stations,
            computer,
            skills,
            #[cfg(feature = "yandex-station")]
            sessions: std::sync::OnceLock::new(),
        })
    }

    /// The stations' sessions, once they are built (after Thinking: they take its door).
    #[cfg(feature = "yandex-station")]
    pub fn set_sessions(&self, sessions: &Arc<crate::gateway::uniproxy::SessionRegistry>) {
        let _ = self.sessions.set(Arc::downgrade(sessions));
    }

    #[cfg(feature = "yandex-station")]
    fn stations(&self, devices: &mut Vec<Device>) {
        let Some(sessions) = self.sessions.get().and_then(std::sync::Weak::upgrade) else { return };
        let turns = sessions.turns();
        let now = crate::utils::time::now_ms();
        for snapshot in sessions.list() {
            // Only a relayed one is Yandex's: our own sessions say `gateway` (every station was skipped till 10.12).
            let relayed = snapshot.mode == Some("relay");
            let device = snapshot.device_tag;
            if snapshot.closed_at.is_some() || relayed || devices.iter().any(|known| known.device == device) {
                continue;
            }
            let room = self.stations.find(&device).map(|station| station.name).filter(|name| name != NO_ROOM);
            devices.push(Device {
                busy: turns.busy(&device),
                plays: self.skills.plays_on(&device, now),
                volume: self.skills.volume_of(&device),
                device,
                room,
                kind: Kind::Station,
                screen: false,
                speaker: true,
                hands: crate::ear::hands::station(),
            });
        }
    }
}

impl crate::door::Devices for HomeDevices {
    fn devices(&self) -> Vec<Device> {
        let mut devices = Vec::new();
        #[cfg(feature = "yandex-station")]
        self.stations(&mut devices);
        #[cfg(not(feature = "yandex-station"))]
        let _ = &self.stations;
        if self.computer {
            let computer = crate::core::origin::COMPUTER;
            let holds = crate::skills::media::here::hands_now();
            devices.push(Device {
                device: computer.to_string(),
                room: None,
                kind: Kind::Computer,
                screen: true,
                speaker: crate::ear::port::port().is_some(),
                hands: crate::ear::hands::computer(self.skills.timers.rings(), holds),
                busy: false,
                plays: self.skills.plays_on(computer, crate::utils::time::now_ms()),
                volume: self.skills.volume_of(computer),
            });
        }
        devices
    }
}

/// The passport's part `devices` (docs/architecture/passport.md): the home's speakers and its computer with what plays
/// there, the paired phones, and what is plugged into its computers.
pub struct DevicesPart {
    pub home: std::sync::Weak<HomeDevices>,
    pub helpers: std::sync::Weak<crate::helpers::Helpers>,
    pub house: std::sync::Weak<crate::home::turbo_devices::HouseDevices>,
}

impl DevicesPart {
    fn lines(&self, whole: bool) -> Option<String> {
        use crate::door::Devices;
        let mut lines = Vec::new();
        if let Some(home) = self.home.upgrade() {
            lines.extend(crate::skills::media::players::passport_lines(&home.devices(), whole));
        }
        if let Some(helpers) = self.helpers.upgrade() {
            let here = |id: &str| helpers.link_of(id).is_some_and(|link| link.connected());
            let phones: Vec<(String, bool)> = helpers
                .list()
                .into_iter()
                .filter(|entry| entry.enabled && helpers.is_phone(&entry.id))
                .map(|entry| (entry.name.clone(), here(&entry.id)))
                .collect();
            let online = phones.iter().filter(|(_, here)| *here).count();
            if whole {
                lines.extend(phones.iter().map(|(name, here)| {
                    format!("- «{name}», a phone: {}", if *here { "on the line" } else { "not on the line" })
                }));
            } else if !phones.is_empty() {
                lines.push(format!("- Phones: {} paired, {online} on the line", phones.len()));
            }
        }
        if let Some(plugged) =
            self.house.upgrade().and_then(|house| crate::home::turbo_devices::tools::passport_lines(house.as_ref()))
        {
            lines.push(plugged);
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

impl crate::talk::passport::PassportPart for DevicesPart {
    fn id(&self) -> &'static str {
        "devices"
    }

    fn title(&self) -> &'static str {
        "Devices and screens"
    }

    fn short(&self, _principal: &crate::core::identity::Principal) -> Option<String> {
        self.lines(false)
    }

    fn full(&self, _principal: &crate::core::identity::Principal) -> Option<String> {
        self.lines(true)
    }
}

/// Who speaks into a device: the person signed in on its panel, by their id; nobody — the household's voice.
pub fn people(access: &Arc<AccessService>) -> People {
    let (users, household) = (access.users.clone(), access.household.clone());
    Arc::new(move |id| {
        id.and_then(|id| users.get(id).ok())
            .filter(|person| person.status == crate::access::users_repository::UserStatus::Active)
            .map(|person| user_principal(&person.id, &person.name, person.role, Some(&person.restrictions)))
            .unwrap_or_else(|| household.speaker(None))
    })
}

/// Where a phrase of a door is said (talk/place.rs): by the chat and whoever speaks there.
pub fn places(chat: &Arc<crate::talk::chat::Chat>, access: &Arc<AccessService>) -> crate::talk::place::Places {
    let (chat, people) = (Arc::downgrade(chat), people(access));
    Arc::new(move |phrase| {
        let Some(chat) = chat.upgrade() else { return };
        let principal = people(phrase.who.person.as_deref());
        crate::talk::place::settle(&chat, &principal, phrase);
    })
}

/// Our Thinking, made once for the gateway.
#[allow(clippy::too_many_arguments)]
pub fn ours(
    parts: crate::talk::Parts,
    personas: Arc<crate::dialog::PersonaService>,
    access: &Arc<AccessService>,
    settings: Arc<crate::settings::SettingsService>,
    lines: Arc<dyn crate::core::requests::RequestLines>,
    titles: Option<crate::thinking::catalog::AppTitles>,
    characters: Option<crate::thinking::agent::Characters>,
    devices: Option<Arc<dyn crate::door::Devices>>,
) -> Arc<OurThinking> {
    Arc::new(OurThinking::new(Deps {
        parts,
        personas,
        people: people(access),
        settings,
        devices,
        lines: Some(lines),
        titles,
        characters,
    }))
}

/// The door for an audio side: the switch in front of ours and the talk layer's stand-in, with the computer's own parts
/// («Управление экраном» hears what its own key opened, and «На компьютере …», docs/plans/touch.md, touch-voice.md).
pub fn door(app: &App, talk: Arc<dyn Thinking>) -> Arc<Switch> {
    let switch = Switch::with_parts(talk, app.thinking.clone(), app.settings.clone(), app.own_parts.clone());
    let switch = switch.placing(places(&app.chat, &app.access)).planning(planner(&app.thinking));
    Arc::new(switch.asking(app.talk.sense()))
}

/// One reading for a phrase (docs/plans/sense-decision-models.md, stage Б2): our Thinking plans the questions its
/// turn will ask «Чутьё» as the phrase comes through a door, before anyone is asked.
pub fn planner(thinking: &Arc<OurThinking>) -> crate::thinking::Planner {
    let thinking = Arc::downgrade(thinking);
    Arc::new(move |phrase, ours, screen| {
        if let Some(thinking) = thinking.upgrade() {
            thinking.plan(phrase, ours, screen);
        }
    })
}
