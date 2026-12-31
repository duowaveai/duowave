//! The programs whose sessions begun by hand DuoWave hears (docs/plans/agent-sessions.md): Claude Code, whose card
//! comes with the app, and those of the store's cards with a block `sessions`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use serde_json::Value;

use super::card::SessionsCard;
use super::{locked, Course, Program, SessionSystem, CLAUDE_BY_HAND};
use crate::talk::system::WorkSystem;
use crate::talk::systems::Systems;
use crate::works::plugs::cards::{CardBlock, ProgramOf};

pub struct SessionSystems {
    systems: Weak<Systems>,
    program_of: ProgramOf,
    /// The folders of DuoWave's own runs: no session under them is the person's.
    ours: Vec<PathBuf>,
    /// The works' folder: the plugins are written beside it (`plugin::dir_of`).
    works_dir: PathBuf,
    course: Course,
    claude: Arc<SessionSystem>,
    /// The systems made of installed cards, with the block each was made of.
    made: Mutex<HashMap<String, (Value, Arc<SessionSystem>)>>,
}

impl SessionSystems {
    /// Claude Code joins the systems at once.
    pub fn new(
        systems: &Arc<Systems>,
        claude: Program,
        program_of: ProgramOf,
        ours: Vec<PathBuf>,
        works_dir: PathBuf,
        course: Course,
    ) -> Arc<SessionSystems> {
        let made = Arc::new(SessionSystems {
            systems: Arc::downgrade(systems),
            program_of,
            ours,
            works_dir,
            course,
            claude: SessionSystem::claude_code(claude),
            made: Mutex::new(HashMap::new()),
        });
        made.prepare(&made.claude);
        systems.add(made.claude.clone());
        made
    }

    fn prepare(&self, system: &SessionSystem) {
        for dir in &self.ours {
            system.ours_under(dir.clone());
        }
        system.plugin_at(super::plugin::dir_of(&self.works_dir, &WorkSystem::id(system)));
        system.attach(self.course.clone());
    }

    pub fn claude(&self) -> &Arc<SessionSystem> {
        &self.claude
    }

    pub fn get(&self, id: &str) -> Option<Arc<SessionSystem>> {
        if id == CLAUDE_BY_HAND {
            return Some(self.claude.clone());
        }
        locked(&self.made).get(id).map(|(_, system)| system.clone())
    }

    /// The cards installed now with a block `sessions`: a new or changed one makes its system anew, a removed one
    /// leaves.
    pub fn sync(&self, cards: Vec<CardBlock>) {
        let Some(systems) = self.systems.upgrade() else { return };
        let mut made = locked(&self.made);
        let now: Vec<String> = cards.iter().map(|card| card.id.clone()).collect();
        for card in cards {
            if made.get(&card.id).is_some_and(|(was, _)| *was == card.block) {
                continue;
            }
            let Some(read) = SessionsCard::of(&card.block) else { continue };
            // The program a person runs by hand may be another than the one the card runs (Codex by `codex-acp`): then
            // the path set for the card's own one says nothing of it, and it is looked for by its name.
            let by_hand = read.program.clone().filter(|name| *name != card.program);
            let (of, id) = (self.program_of.clone(), card.id.clone());
            let program: Program = match by_hand {
                Some(name) => Arc::new(move || of("", &name)),
                None => {
                    let name = card.program.clone();
                    Arc::new(move || of(&id, &name))
                }
            };
            let Some(system) = SessionSystem::of_card(&card.id, &card.title, read, program) else { continue };
            self.prepare(&system);
            systems.add(system.clone());
            made.insert(card.id, (card.block, system));
        }
        let gone: Vec<String> = made.keys().filter(|id| !now.contains(id)).cloned().collect();
        for id in gone {
            made.remove(&id);
            systems.remove(&id);
        }
    }
}
