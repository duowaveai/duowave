//! The address of a talk's short memory (docs/plans/task-threads.md, section 4, «The short memory»): which talk the
//! words belong to, the device they are said on, whose they are, and the agent that keeps a history of its own.
//!
//! A phrase's key is made in one place (`TalkLayer::key_of`, talk/place.rs) and read here. Nobody else puts a key
//! together from a person's id or cuts one apart: the home's memory takes the person from the key's own field, so a
//! phrase said in a project is still known by who said it.
//!
//! The histories that belong to no talk of a person (the workshop's agent, an app's agent, a game's host, a work's own
//! rounds) keep the names they are given: `TalkOf::Own`.

use std::fmt;

use super::llm::LlmMessage;
use crate::talk::COMPUTER;

/// The short memory of the talks, as the layer of works reaches it (the dialog keeps it).
pub trait ShortMemory: Send + Sync {
    /// The talk is kept past its pause until `until` (ms since the epoch): a work asked for in it goes on.
    fn hold(&self, talk: &TalkOf, until: u64);
    /// The talk as it stands: its questions and answers in order, with what was shown in it, and last the words that
    /// got no answer.
    fn so_far(&self, key: &TalkKey) -> Vec<LlmMessage>;
    /// Words of the talk were written elsewhere (a phrase of the chat that went to a task): its lines are read again
    /// before the next answer in it.
    fn reread(&self, talk: &TalkOf);
}

/// Which talk.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TalkOf {
    /// A person's general chat, by their id.
    Person(String),
    /// A project's chat, by its thread.
    Project(String),
    /// A task's talk, by the task's id.
    Task(String),
    /// A speaker's talk, by its tag.
    Device(String),
    /// A history of its own, by its whole name.
    Own(String),
}

const PERSON: &str = "panel:";
const PROJECT: &str = "project:";
const TASK: &str = "task:";

impl TalkOf {
    /// The talk's name: what its history is kept by.
    pub fn name(&self) -> String {
        match self {
            TalkOf::Person(id) => format!("{PERSON}{id}"),
            TalkOf::Project(id) => format!("{PROJECT}{id}"),
            TalkOf::Task(id) => format!("{TASK}{id}"),
            TalkOf::Device(tag) => tag.clone(),
            TalkOf::Own(name) => name.clone(),
        }
    }

    /// Whether the talk is about one matter and stands in the chat's store: it has no end, and what the program does
    /// not hold is read from its lines.
    pub fn stays(&self) -> bool {
        matches!(self, TalkOf::Project(_) | TalkOf::Task(_))
    }
}

/// The address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkKey {
    pub of: TalkOf,
    /// The device whose «Сейчас» and picture the answer sees: the computer for the panel's talk, a speaker's tag. None
    /// for a history of its own.
    pub device: Option<String>,
    /// Whose words they are, for the home's memory: a person's id. None — the household's voice at a speaker.
    pub person: Option<String>,
    /// The agent that keeps a history of its own beside the talk's.
    pub agent: Option<String>,
    /// The talk the words were said at, when they named a project and went to it: it remembers them too, so the next
    /// phrase there without the name («а сколько это стоит?») has what it is about.
    pub beside: Option<TalkOf>,
}

impl TalkKey {
    pub fn new(of: TalkOf) -> TalkKey {
        let (device, person) = match &of {
            TalkOf::Person(id) => (Some(COMPUTER.to_string()), Some(id.clone())),
            TalkOf::Device(tag) => (Some(tag.clone()), None),
            TalkOf::Project(_) | TalkOf::Task(_) => (Some(COMPUTER.to_string()), None),
            TalkOf::Own(_) => (None, None),
        };
        TalkKey { of, device, person, agent: None, beside: None }
    }

    /// Said on this device.
    pub fn on(mut self, device: &str) -> TalkKey {
        self.device = Some(device.to_string());
        self
    }

    /// Said by this person.
    pub fn by(mut self, person: Option<&str>) -> TalkKey {
        self.person = person.map(str::to_string);
        self
    }

    /// The same talk as an agent with a history of its own has it.
    pub fn of_agent(mut self, agent: &str) -> TalkKey {
        self.agent = Some(agent.to_string());
        self
    }

    /// The key's string: what a history is kept by and what a deal (src/router) names.
    pub fn id(&self) -> String {
        self.named(&self.of)
    }

    fn named(&self, of: &TalkOf) -> String {
        match &self.agent {
            Some(agent) => format!("{}#{agent}", of.name()),
            None => of.name(),
        }
    }

    /// Every history the words go into: the talk's own, and the one they were said at.
    pub fn kept_in(&self) -> Vec<TalkKey> {
        let mut kept = vec![TalkKey { beside: None, ..self.clone() }];
        if let Some(of) = &self.beside {
            kept.push(TalkKey { of: of.clone(), beside: None, ..self.clone() });
        }
        kept
    }

    /// Where a window's words wait for the person's next answer: with the person, whichever talk that answer is in.
    pub fn waits(&self) -> String {
        match &self.person {
            Some(person) => TalkOf::Person(person.clone()).name(),
            None => self.of.name(),
        }
    }
}

impl fmt::Display for TalkKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id())
    }
}

/// A key read back from its string: a talk's name, an agent's after `#`; any other name with a colon is a history of
/// its own.
impl From<&str> for TalkKey {
    fn from(text: &str) -> TalkKey {
        let (name, agent) = match text.split_once('#') {
            Some((name, agent)) => (name, Some(agent.to_string())),
            None => (text, None),
        };
        let of = if let Some(id) = name.strip_prefix(PERSON) {
            TalkOf::Person(id.to_string())
        } else if let Some(id) = name.strip_prefix(PROJECT) {
            TalkOf::Project(id.to_string())
        } else if let Some(id) = name.strip_prefix(TASK) {
            TalkOf::Task(id.to_string())
        } else if name.contains(':') {
            return TalkKey::new(TalkOf::Own(text.to_string()));
        } else {
            TalkOf::Device(name.to_string())
        };
        TalkKey { agent, ..TalkKey::new(of) }
    }
}

impl From<&String> for TalkKey {
    fn from(text: &String) -> TalkKey {
        TalkKey::from(text.as_str())
    }
}

impl From<String> for TalkKey {
    fn from(text: String) -> TalkKey {
        TalkKey::from(text.as_str())
    }
}

impl From<&TalkKey> for TalkKey {
    fn from(key: &TalkKey) -> TalkKey {
        key.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_reads_back_as_it_is_written() {
        for (text, of) in [
            ("panel:u-1", TalkOf::Person("u-1".into())),
            ("project:t-0a1b", TalkOf::Project("t-0a1b".into())),
            ("task:12", TalkOf::Task("12".into())),
            ("kitchen", TalkOf::Device("kitchen".into())),
            ("workshop:voice:kitchen", TalkOf::Own("workshop:voice:kitchen".into())),
            ("game:1", TalkOf::Own("game:1".into())),
        ] {
            let key = TalkKey::from(text);
            assert_eq!((key.of.clone(), key.id()), (of, text.to_string()));
        }
        let own = TalkKey::from("kitchen#butler:otto");
        assert_eq!((own.of.clone(), own.agent.as_deref()), (TalkOf::Device("kitchen".into()), Some("butler:otto")));
        assert_eq!(own.id(), "kitchen#butler:otto");
    }

    #[test]
    fn a_key_knows_the_device_and_whose_words_they_are() {
        let panel = TalkKey::from("panel:u-1");
        assert_eq!((panel.device.as_deref(), panel.person.as_deref()), (Some(COMPUTER), Some("u-1")));
        let station = TalkKey::from("kitchen#butler");
        assert_eq!((station.device.as_deref(), station.person.as_deref()), (Some("kitchen"), None));
        let own = TalkKey::from("workshop:voice:kitchen");
        assert_eq!((own.device, own.person), (None, None));
        let project = TalkKey::new(TalkOf::Project("t-1".into())).on("kitchen").by(None);
        assert_eq!((project.id().as_str(), project.device.as_deref()), ("project:t-1", Some("kitchen")));
    }

    #[test]
    fn words_that_named_a_project_are_kept_where_they_were_said_too() {
        let mut key = TalkKey::new(TalkOf::Project("t-1".into())).by(Some("u-1")).of_agent("butler");
        assert_eq!(key.kept_in().len(), 1);
        key.beside = Some(TalkOf::Person("u-1".into()));
        let kept: Vec<String> = key.kept_in().iter().map(TalkKey::id).collect();
        assert_eq!(kept, ["project:t-1#butler", "panel:u-1#butler"]);
        assert_eq!(key.waits(), "panel:u-1", "a window waits for the person, not for the talk");
        assert_eq!(TalkKey::from("kitchen").waits(), "kitchen");
    }
}
