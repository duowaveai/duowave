//! Where a phrase came from: what opened it, on which device, by voice or in text — and the places kept for what comes
//! later: which wake word or button exactly, the character it was said to, who said it (docs/plans/audio-interface.md,
//! «Поля реплики»). A station's phrase is opened by its wake word (or is the answer to a question it asked); the
//! computer's by the button, the answer to a question, or a typed text. The record of a work, each of its notes and
//! the journal's request keep it.

use serde::{Deserialize, Serialize};

use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::core::identity::Role;

/// The device of a talk without a station: the journal's requests carry it, and the talk's state is kept under it.
pub const COMPUTER: &str = "computer";

/// The device of a talk through a phone (docs/plans/phone-ear.md, stage 2): `phone:<its entry>`, or `phone:<person>` for
/// a request without a line. Not the entry's `turbo:<entry>` of the home's devices: a Турбо has that too, and the chat,
/// the pill and the screen tell a phone by its device.
pub const PHONE_PREFIX: &str = "phone:";

/// Whether a phrase's device is a phone's talk.
pub fn is_phone(device: &str) -> bool {
    device.starts_with(PHONE_PREFIX)
}

/// The wake word of a Yandex station: today's only activator of a device. The prompts and the rules say the device's
/// activator, never this word itself.
pub const STATION_WORD: &str = "Алиса";

/// What opened the phrase: the device's wake word, the panel's «Сказать» (or its key), the answer to a question the
/// assistant asked (the microphone listened by itself), a typed text, or a call in the panel (the chat's lime button,
/// docs/plans/simpler-hub.md, stage 1): the panel listens again after each answer, and each of its phrases says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Activator {
    Word,
    Button,
    Answer,
    Text,
    Call,
}

impl Activator {
    /// What a panel may say opened its phrase: the computer has no wake word yet.
    pub fn parse(value: &str) -> Option<Activator> {
        match value {
            "button" => Some(Activator::Button),
            "answer" => Some(Activator::Answer),
            "text" => Some(Activator::Text),
            "call" => Some(Activator::Call),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Activator::Word => "word",
            Activator::Button => "button",
            Activator::Answer => "answer",
            Activator::Text => "text",
            Activator::Call => "call",
        }
    }
}

/// Why the microphone opened by itself (docs/plans/audio-interface-2.md, «К2»): the brain asked, a work's line
/// («Делаю…», «Добавлю…») invites more, a work's «Готово…» asks — or the person spoke over our speech, and the
/// computer's ear heard it (docs/plans/audio-interface-3.md, «К7»). A phrase said then is the closed window's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    Question,
    Work,
    Ready,
    Barge,
}

impl Why {
    pub fn parse(value: &str) -> Option<Why> {
        match value {
            "question" => Some(Why::Question),
            "work" => Some(Why::Work),
            "ready" => Some(Why::Ready),
            "barge" => Some(Why::Barge),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Why::Question => "question",
            Why::Work => "work",
            Why::Ready => "ready",
            Why::Barge => "barge",
        }
    }
}

/// By voice or in text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Voice,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub activator: Activator,
    /// Which wake word or button exactly: a place for several on one device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The character it was said to (one per gateway today).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    /// Who said it: a place for telling voices apart; the person signed in for the panel's own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    pub device: String,
    pub via: Via,
    /// Why the microphone opened by itself, for an answer: the window's reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// The chat it was said in (docs/plans/own-agent/home-agent.md, stages 6 and 8): a project's, when the panel had
    /// it open or the phrase named it. None — the general chat of whoever said it. A work keeps its origin, so it
    /// reports back in the same chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// The language of the phrase, a code (`ru`, `de`): a work keeps it with its origin, so what it says later, with
    /// no phrase behind it, is said in the language it was asked in (docs/plans/multilingual-speech.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The timer that began it (docs/plans/projects-board.md, §9): the week, the plan carried from run to run and the
    /// rule line read it. None — a phrase, a person's task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<String>,
    /// The role of who said it, as the phrase came (`of`): a work in a folder begins only an admin's (router-and-works,
    /// stage 5). Not kept in the records: read back, it is unknown.
    #[serde(skip)]
    pub role: Option<Role>,
    /// Said by the household's voice (`of`): anyone in the room with a speaker, while nobody is recognised. What it
    /// may give an agent is the admin's setting (docs/plans/improvements.md, item 1). Not kept in the records.
    #[serde(skip)]
    pub household: bool,
    /// Said inside the home (docs/plans/self-host.md, stage 1): the panel or a voice at home, a station's room. A
    /// caller from outside, a program's call and a phrase read back from the records are not: a new app's rights
    /// and sites are then agreed to in the panel at home only. Not kept in the records.
    #[serde(skip)]
    pub home: bool,
}

impl Origin {
    /// A phrase of this computer: said after the button or after a question, or typed.
    pub fn computer(activator: Activator) -> Origin {
        let via = if activator == Activator::Text { Via::Text } else { Via::Voice };
        Origin {
            activator,
            name: None,
            character: None,
            who: None,
            device: COMPUTER.into(),
            via,
            why: None,
            thread: None,
            language: None,
            timer: None,
            role: None,
            household: false,
            home: false,
        }
    }

    /// A station's phrase opened by an app's word of its own (src/activator): which word, and the character it goes
    /// to.
    pub fn station_word(device: &str, word: &str, character: Option<String>) -> Origin {
        Origin {
            activator: Activator::Word,
            name: Some(word.to_string()),
            character,
            who: None,
            device: device.to_string(),
            via: Via::Voice,
            why: None,
            thread: None,
            language: None,
            timer: None,
            role: None,
            household: false,
            // A station hears its own room.
            home: true,
        }
    }

    /// A station's phrase: with its wake word (which one: today's only, `STATION_WORD`), or without it — the answer
    /// to a question the station listened for.
    pub fn station(device: &str, wake_word: bool) -> Origin {
        let (activator, name) =
            if wake_word { (Activator::Word, Some(STATION_WORD.to_string())) } else { (Activator::Answer, None) };
        Origin {
            activator,
            name,
            character: None,
            who: None,
            device: device.to_string(),
            via: Via::Voice,
            why: None,
            thread: None,
            language: None,
            timer: None,
            role: None,
            household: false,
            // A station hears its own room.
            home: true,
        }
    }

    /// Who said it.
    pub fn by(mut self, who: Option<String>) -> Origin {
        self.who = who.filter(|who| !who.is_empty());
        self
    }

    /// Said inside the home, or not: as the caller's zone says.
    pub fn at_home(mut self, home: bool) -> Origin {
        self.home = home;
        self
    }

    /// Said in a chat: a project's. None or empty — the general chat.
    pub fn in_thread(mut self, thread: Option<String>) -> Origin {
        self.thread = thread.filter(|thread| !thread.is_empty());
        self
    }

    /// Who said it, and their role.
    pub fn of(self, principal: &Principal) -> Origin {
        let mut origin = self.by(Some(principal.name.clone()));
        origin.role = principal.role;
        origin.household = principal.kind == PrincipalKind::Household;
        origin
    }

    /// Said by the home's admin: they may begin a work in a folder.
    pub fn admin(&self) -> bool {
        self.role == Some(Role::Admin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_phrase_is_text_and_the_rest_is_voice() {
        assert_eq!(Origin::computer(Activator::Text).via, Via::Text);
        assert_eq!(Origin::computer(Activator::Button).via, Via::Voice);
        assert_eq!(Origin::computer(Activator::Answer).via, Via::Voice);
        assert_eq!(
            serde_json::to_value(Origin::computer(Activator::Answer)).unwrap(),
            serde_json::json!({"activator": "answer", "device": "computer", "via": "voice"})
        );
        assert_eq!(Activator::parse("word"), None, "the computer has no wake word yet");
    }

    #[test]
    fn a_call_in_the_panel_is_its_own_activator_by_voice() {
        assert_eq!(Activator::parse("call"), Some(Activator::Call));
        assert_eq!(Activator::Call.as_str(), "call");
        assert_eq!(Origin::computer(Activator::Call).via, Via::Voice);
        let read: Origin =
            serde_json::from_value(serde_json::json!({"activator": "call", "device": "computer", "via": "voice"}))
                .unwrap();
        assert_eq!(read.activator, Activator::Call);
    }

    #[test]
    fn a_station_phrase_is_opened_by_its_wake_word_or_answers_a_question() {
        let woken = Origin::station("kitchen", true).by(Some("Голос дома".into()));
        assert_eq!(
            serde_json::to_value(&woken).unwrap(),
            serde_json::json!({"activator": "word", "name": "Алиса", "who": "Голос дома", "device": "kitchen", "via": "voice"})
        );
        assert_eq!(Origin::station("kitchen", false).activator, Activator::Answer);
        let read: Origin =
            serde_json::from_value(serde_json::json!({"activator": "word", "device": "hall", "via": "voice"})).unwrap();
        assert_eq!((read.name, read.character, read.who), (None, None, None), "the places are empty when unknown");
    }
}
