//! The home's passport (docs/plans/agent-first.md, §9): one short text of what the home is now. Every agent gets it at
//! the start of every task, under the task's note, and `home_brief` on the home line gives it fresh, or one part in
//! full.
//!
//! - **Parts.** Each part is one list of the home: «Сейчас» (the works, the desk, the projects), the person's wishes,
//!   the agents, the devices and screens, the apps, the connections an agent may use. A part is given by the floor that
//!   owns its list (`add`): the brain gives its own here, «Приложения» and the home theirs at start.
//! - **Size.** At most `TOKENS` in all: the parts go in the order they were added, each cut to its share, and a part
//!   that does not fit is left out with its name in the last line, so an agent knows to ask `home_brief` for it.
//! - **Who reads.** The task note is the same for every agent and reads as the household. `home_brief` reads with the
//!   key's own view, so another person's private wishes never reach it.

use std::sync::{Arc, RwLock, Weak};

use futures::future::BoxFuture;
use serde_json::{json, Map, Value};

use crate::core::capabilities::CapabilityName;
use crate::core::identity::permissions::AGENT_HOME;
use crate::core::identity::Principal;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorState, ConnectorStatus, LineUse, Mark, ToolContext,
    ToolContribution, LINE_ONLY,
};
use crate::dialog::llm::LlmTool;

use super::now::tokens;

/// The passport at most this long, in tokens.
pub const TOKENS: usize = 1500;
/// One part in the passport at most this long, in tokens: a long list leaves room for the others.
const PART_TOKENS: usize = 400;
/// A part in full (`home_brief`) at most this long, in tokens.
const FULL_TOKENS: usize = 6000;

/// One list of the home.
pub trait PassportPart: Send + Sync {
    /// Its name for `home_brief`: `now`, `wishes`, `agents`, `devices`, `apps`, `connections`.
    fn id(&self) -> &'static str;
    /// Its heading in the passport.
    fn title(&self) -> &'static str;
    /// The part in short, for the passport. None: nothing to say.
    fn short(&self, principal: &Principal) -> Option<String>;
    /// The part in full, for `home_brief`.
    fn full(&self, principal: &Principal) -> Option<String> {
        self.short(principal)
    }
}

/// The home's passport: its parts, in order.
#[derive(Default)]
pub struct Passport {
    parts: RwLock<Vec<Arc<dyn PassportPart>>>,
}

impl Passport {
    pub fn new() -> Arc<Passport> {
        Arc::new(Passport::default())
    }

    /// A part joins at the end; a second part of the same id takes the place of the first.
    pub fn add(&self, part: Arc<dyn PassportPart>) {
        let mut parts = self.parts.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        parts.retain(|known| known.id() != part.id());
        parts.push(part);
    }

    fn parts(&self) -> Vec<Arc<dyn PassportPart>> {
        self.parts.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The ids of the parts, in order.
    pub fn ids(&self) -> Vec<&'static str> {
        self.parts().iter().map(|part| part.id()).collect()
    }

    /// The passport as `principal` reads it: at most `TOKENS`.
    pub fn text(&self, principal: &Principal) -> String {
        const HEAD: &str = "The home now (DuoWave's passport; home_brief gives any part in full):\n";
        let mut text = String::from(HEAD);
        let mut left_out = Vec::new();
        for part in self.parts() {
            let Some(body) = part.short(principal).map(|body| body.trim().to_string()).filter(|body| !body.is_empty())
            else {
                continue;
            };
            let block = format!("{}:\n{}\n", part.title(), cut(&body, PART_TOKENS));
            if tokens(&text) + tokens(&block) + 20 > TOKENS {
                left_out.push(part.id());
                continue;
            }
            text.push_str(&block);
        }
        if text == HEAD && left_out.is_empty() {
            // Nothing to say: no passport at all.
            return String::new();
        }
        if !left_out.is_empty() {
            text.push_str(&format!("Left out for room: {}.\n", left_out.join(", ")));
        }
        text.trim_end().to_string()
    }

    /// One part in full, or the passport when `part` is none. An unknown part names the ones there are.
    pub fn brief(&self, part: Option<&str>, principal: &Principal) -> String {
        let Some(id) = part.map(str::trim).filter(|id| !id.is_empty()) else { return self.text(principal) };
        match self.parts().into_iter().find(|known| known.id() == id) {
            Some(part) => match part.full(principal).filter(|body| !body.trim().is_empty()) {
                Some(body) => format!("{}:\n{}", part.title(), cut(body.trim(), FULL_TOKENS)),
                None => format!("{}: nothing now.", part.title()),
            },
            None => format!("No part «{id}». The parts: {}.", self.ids().join(", ")),
        }
    }
}

/// A text cut to about `most` tokens at a line's end, with «…» when it was cut.
fn cut(text: &str, most: usize) -> String {
    if tokens(text) <= most {
        return text.to_string();
    }
    let mut kept = String::new();
    for line in text.lines() {
        if tokens(&kept) + tokens(line) + 1 > most {
            break;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    if kept.is_empty() {
        kept = text.chars().take(most * 3).collect();
    }
    format!("{}\n…", kept.trim_end())
}

/// How a part reads its list for a reader.
pub type ReadPart = Box<dyn Fn(&Principal) -> Option<String> + Send + Sync>;

/// A part made of a function: the brain's own parts, and the floors' that need no type of their own.
pub struct FnPart {
    pub id: &'static str,
    pub title: &'static str,
    pub short: ReadPart,
    pub full: Option<ReadPart>,
}

impl PassportPart for FnPart {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn short(&self, principal: &Principal) -> Option<String> {
        (self.short)(principal)
    }

    fn full(&self, principal: &Principal) -> Option<String> {
        match &self.full {
            Some(full) => full(principal),
            None => (self.short)(principal),
        }
    }
}

/// The brain's own parts: «Сейчас» on the computer, the wishes the reader may see, the agents of the home.
pub fn brain_parts(
    passport: &Passport,
    talk: &Arc<super::TalkLayer>,
    memory: Option<&Arc<crate::memory::MemoryService>>,
) {
    let layer = Arc::downgrade(talk);
    passport.add(Arc::new(FnPart {
        id: "now",
        title: "Now",
        short: Box::new(move |_| {
            let talk = layer.upgrade()?;
            let device = crate::core::origin::COMPUTER;
            Some(talk.now(device, talk.lang(device)))
        }),
        full: None,
    }));
    if let Some(memory) = memory {
        let memory = Arc::downgrade(memory);
        passport.add(Arc::new(FnPart {
            id: "wishes",
            title: "The person's wishes, keep to them",
            short: Box::new(move |principal| {
                let memory = memory.upgrade()?;
                let viewer = memory.viewer_for(principal);
                let wishes: Vec<String> =
                    memory.wishes(&viewer).into_iter().map(|view| format!("- {}", view.fact.text.trim())).collect();
                (!wishes.is_empty()).then(|| wishes.join("\n"))
            }),
            full: None,
        }));
    }
    let layer = Arc::downgrade(talk);
    passport.add(Arc::new(FnPart {
        id: "agents",
        title: "Agents and work systems",
        short: Box::new(move |_| agents(&layer)),
        full: None,
    }));
}

/// The systems that take works: each with its title and how it plugs in. One turned off in «Программы с ИИ» is not
/// named: an agent would send a person to it.
fn agents(layer: &Weak<super::TalkLayer>) -> Option<String> {
    let systems = layer.upgrade()?.systems()?;
    let lines: Vec<String> = systems
        .registry()
        .all()
        .iter()
        .filter(|system| systems.given(&system.id()))
        .map(|system| {
            let about = system.about();
            let names = if about.names.is_empty() { String::new() } else { format!(" ({})", about.names.join(", ")) };
            format!("- {}{names}: {}", about.title, about.plug)
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// `home_brief` on the home line, by `agent.home` (docs/plans/agent-first.md, §7). Not the face's: it is the line's
/// only.
pub struct PassportConnector {
    passport: Weak<Passport>,
}

impl PassportConnector {
    pub fn new(passport: &Arc<Passport>) -> PassportConnector {
        PassportConnector { passport: Arc::downgrade(passport) }
    }
}

impl Connector for PassportConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "home-passport".into(),
            // Not listed: nothing to set up; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::home_s_passport),
            description: crate::tr!(services::short_picture_of),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Memory]),
            setup: None,
        }
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async { ConnectorStatus::new(ConnectorState::Ready, None) })
    }

    fn listed(&self) -> bool {
        false
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(passport) = self.passport.upgrade() else { return Vec::new() };
        let parts = passport.ids();
        let tool = LlmTool {
            name: "home_brief".into(),
            description: format!(
                "What the home is now: its works, desks, projects, agents, devices, apps and connections. With no \
                 part, the short passport; with a part, that part in full. Parts: {}.",
                parts.join(", ")
            ),
            parameters: json!({ "type": "object", "properties": {
                "part": { "type": "string", "enum": parts, "description": "One part in full; none for the passport." }
            }, "additionalProperties": false }),
        };
        let weak = self.passport.clone();
        let run = Arc::new(
            move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
                let weak = weak.clone();
                Box::pin(async move {
                    let passport = weak.upgrade().ok_or_else(|| anyhow::anyhow!("the gateway is stopping"))?;
                    Ok(passport.brief(input.get("part").and_then(Value::as_str), &context.principal))
                })
            },
        );
        vec![ToolContribution {
            tool,
            app: None,
            permission: LINE_ONLY.to_string(),
            run,
            read_only: true,
            plays: false,
            outside: false,
            spoken: false,
            kept: None,
            line: Some(LineUse { grant: AGENT_HOME, mark: Mark::Read }),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::household_principal;
    use crate::core::identity::Role;

    fn part(id: &'static str, body: String) -> Arc<dyn PassportPart> {
        Arc::new(FnPart { id, title: id, short: Box::new(move |_| Some(body.clone())), full: None })
    }

    #[test]
    fn the_passport_stays_under_its_size_and_names_what_it_left_out() {
        let passport = Passport::new();
        let long: Vec<String> = (0..400).map(|n| format!("- app number {n} with a line about what it does")).collect();
        passport.add(part("now", "- the desk: weather, bitcoin".into()));
        for id in ["apps", "devices", "connections", "agents", "wishes"] {
            passport.add(part(id, long.join("\n")));
        }
        let reader = household_principal(Role::Admin, None);
        let text = passport.text(&reader);
        assert!(tokens(&text) <= TOKENS, "{} tokens", tokens(&text));
        assert!(text.contains("the desk: weather"));
        assert!(text.contains("Left out for room:"));
        assert!(text.contains("…"), "a long part is cut");
        let full = passport.brief(Some("apps"), &reader);
        assert!(full.contains("app number 399") || full.ends_with('…'));
        assert!(passport.brief(Some("nothing"), &reader).contains("The parts: now, apps"));
    }

    /// An agent reads who else takes works here. A program the person turned off takes none, so it is not named.
    #[tokio::test]
    async fn a_program_turned_off_is_not_among_the_agents() {
        use crate::core::events::EventBus;
        use crate::router::who::{assign, Assign, WorkSystemsSetup, WORK_SYSTEMS};
        use crate::talk::system::stand_in::StandIn;

        let layer = crate::talk::TalkLayer::new(None, EventBus::new());
        let systems = crate::talk::systems::Systems::new();
        systems.add(Arc::new(StandIn::full("bb")));
        systems.add(Arc::new(StandIn::full("t3")));
        let executor = crate::talk::systems::SystemExecutor::new(&layer, &systems, false);
        let settings =
            Arc::new(crate::settings::SettingsService::new(Arc::new(crate::storage::Db::memory()), EventBus::new()));
        executor.set_settings(settings.clone());
        let passport = Passport::new();
        brain_parts(&passport, &layer, None);
        let agents = || passport.brief(Some("agents"), &household_principal(Role::Admin, None));
        assert!(agents().contains("Stand-in bb") && agents().contains("Stand-in t3"), "{}", agents());

        let mut setup = WorkSystemsSetup::default();
        assign(&mut setup, "bb", &Assign::Off);
        settings.set(&WORK_SYSTEMS, &setup, None).unwrap();
        assert!(!agents().contains("Stand-in bb") && agents().contains("Stand-in t3"), "{}", agents());
    }

    #[test]
    fn a_part_of_the_same_id_takes_the_place_of_the_first_and_an_empty_part_is_left_out() {
        let passport = Passport::new();
        passport.add(part("apps", "- old".into()));
        passport.add(part("apps", "- new".into()));
        passport.add(part("devices", "  ".into()));
        let text = passport.text(&household_principal(Role::Admin, None));
        assert!(text.contains("- new") && !text.contains("- old") && !text.contains("devices:"));
        assert_eq!(passport.ids(), vec!["apps", "devices"]);
        assert_eq!(Passport::new().text(&household_principal(Role::Admin, None)), "", "no parts: no passport");
    }
}
