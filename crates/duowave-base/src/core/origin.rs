//! Where a phrase came from: what opened it, on which device, by voice or in text — and the places kept for what comes
//! later: which wake word or button exactly, the character it was said to, who said it (docs/plans/audio-interface.md,
//! «Поля реплики»). A station's phrase is opened by its wake word (or is the answer to a question it asked); the
//! computer's by the button, the answer to a question, or a typed text. The record of a work, each of its notes and
//! the journal's request keep it.

use serde::{Deserialize, Serialize};

use crate::core::danger::Place;
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::core::identity::Role;

pub use duowave_hearing::voices::Voice;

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

/// A result a phrase points at, and the place in it the person showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub result: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Shown>,
    /// The thing in words for a model, written where the phrase comes in (`TalkLayer::pointed`, talk/result_view.rs):
    /// whoever does something with the phrase reads it from here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

impl About {
    /// Words as a model reads them: with the thing they are about. Told twice, it is said once.
    pub fn told(&self, words: &str) -> String {
        match self.words.as_deref().filter(|thing| !words.contains(*thing)) {
            Some(thing) => format!("{}\n[These words are about {thing}.]", words.trim_end()),
            None => words.to_string(),
        }
    }

    /// The same thing pointed at, however it was told.
    pub fn same(&self, other: &About) -> bool {
        (&self.result, self.version, &self.place) == (&other.result, other.version, &other.place)
    }
}

/// The marks that came with a phrase (docs/plans/file-marks.md): places shown in things, with what to do at each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marked {
    /// Their set, by its id: the marks themselves are kept by talk/marks.rs.
    pub set: String,
    /// The things they are on, each at the version it was marked in.
    pub on: Vec<About>,
    /// All of them in words for whoever does them, written where the phrase comes in. The journal's copy has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
}

impl Marked {
    /// Words as whoever does them reads them: with the marks after them. Told twice, they are said once.
    pub fn told(&self, words: &str) -> String {
        if self.words.is_empty() || words.contains(&self.words) {
            return words.to_string();
        }
        match words.trim_end() {
            "" => self.words.clone(),
            words => format!("{words}\n\n{}", self.words),
        }
    }
}

/// A place in a page: what it says and its path there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub text: String,
    pub path: String,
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
    /// The task it was said in (docs/plans/task-threads.md, section 4): typed in the open task, or heard while the task
    /// was open on this computer. Its answer stays in that task's talk. None — said in the chat itself. The task's own
    /// chat is `thread`; the task a work is a part of is `Work::task`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The result it points at (docs/plans/task-threads.md, section 9): the one open under the line it was typed in, or
    /// in front of the person as it was said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<About>,
    /// The marks it carries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<Marked>,
    /// The language of the phrase, a code (`ru`, `de`): a work keeps it with its origin, so what it says later, with
    /// no phrase behind it, is said in the language it was asked in (docs/plans/multilingual-speech.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The timer that began it (docs/plans/projects-board.md, §9): the week, the plan carried from run to run and the
    /// rule line read it. None — a phrase, a person's task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<String>,
    /// The regular task open in front of the person as they said it (docs/plans/task-threads.md, section 10), by its
    /// timer: what they change is this one. Not kept in the records.
    #[serde(skip)]
    pub timed: Option<String>,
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
    /// Where a yes in it comes from (docs/plans/dangerous-yes.md, `core::danger::Place`): the route sets it from its
    /// caller, a voice's from the device that heard. Nobody's until somebody says: from there no dangerous yes counts.
    /// Not kept in the records.
    #[serde(skip)]
    pub place: Place,
    /// Typed or pressed on a phone: its line in the chat is signed «Телефон». What is typed on any screen of the home is
    /// one device's (`lane`), so `device` stays the computer's. Not kept in the records.
    #[serde(skip)]
    pub phone: bool,
    /// The question a tap answers, by the id its button carries (`with.q`): a button of an old card never answers the
    /// question that stands there now. Empty: a tap that named none. None: a phrase, whose question is noted as it
    /// comes in (talk/allow.rs). Not kept in the records.
    #[serde(skip)]
    pub q: Option<String>,
    /// The phrase itself: its turn's id. What is decided on a phrase and what it began are looked for by it (`lane`,
    /// `same_phrase`). None — nobody's phrase, or one read back from the records. Not kept in the records.
    #[serde(skip)]
    pub turn: Option<String>,
    /// Whose voice said it, as the ear heard (docs/plans/voices-apart.md): the one the home talks with, another's, or
    /// nobody can tell. None — not judged: a typed phrase, the person's own press, a speaker's room, or «Различать
    /// голоса» is off. Not kept in the records.
    #[serde(skip)]
    pub voice: Option<Voice>,
    /// The agent's call it came in (`talk::asked::Asked::begin_call`): a question the home has about it goes back to
    /// that call, not to a device where nobody said anything. None — no agent called. Not kept in the records.
    #[serde(skip)]
    pub call: Option<String>,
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
            task: None,
            about: None,
            marks: None,
            language: None,
            timer: None,
            timed: None,
            role: None,
            household: false,
            home: false,
            place: if via == Via::Voice { Place::COMPUTER_VOICE } else { Place::Nobody },
            phone: false,
            q: None,
            turn: None,
            voice: None,
            call: None,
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
            task: None,
            about: None,
            marks: None,
            language: None,
            timer: None,
            timed: None,
            role: None,
            household: false,
            // A station hears its own room.
            home: true,
            place: Place::SpeakerVoice,
            phone: false,
            q: None,
            turn: None,
            voice: None,
            call: None,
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
            task: None,
            about: None,
            marks: None,
            language: None,
            timer: None,
            timed: None,
            role: None,
            household: false,
            // A station hears its own room.
            home: true,
            place: Place::SpeakerVoice,
            phone: false,
            q: None,
            turn: None,
            voice: None,
            call: None,
        }
    }

    /// Who said it.
    pub fn by(mut self, who: Option<String>) -> Origin {
        self.who = who.filter(|who| !who.is_empty());
        self
    }

    /// The result it points at.
    pub fn pointing_at(mut self, about: Option<About>) -> Origin {
        self.about = about;
        self
    }

    /// Words said here as a model reads them: with the result they point at, and the marks that came with them.
    pub fn told(&self, words: &str) -> String {
        let words = self.about.as_ref().map_or_else(|| words.to_string(), |about| about.told(words));
        match &self.marks {
            Some(marks) => marks.told(&words),
            None => words,
        }
    }

    /// The things its words are about: the one it points at, and those it carries marks on.
    pub fn things(&self) -> impl Iterator<Item = &About> {
        self.about.iter().chain(self.marks.iter().flat_map(|marks| &marks.on))
    }

    /// For the journal: the marks by their set, without their words. They stand with the person's line.
    pub fn for_journal(mut self) -> Origin {
        if let Some(marks) = &mut self.marks {
            marks.words.clear();
        }
        self
    }

    /// Said inside the home, or not: as the caller's zone says.
    pub fn at_home(mut self, home: bool) -> Origin {
        self.home = home;
        self
    }

    /// A tap that answers the question of this id; none named — it answers no dangerous one.
    pub fn to_question(mut self, q: Option<&str>) -> Origin {
        self.q = Some(q.unwrap_or_default().trim().to_string());
        self
    }

    /// Where a yes in it comes from.
    pub fn from_place(mut self, place: Place) -> Origin {
        self.place = place;
        self
    }

    /// Typed or pressed on a phone, or not.
    pub fn on_phone(mut self, phone: bool) -> Origin {
        self.phone = phone;
        self
    }

    /// Said in a chat: a project's. None or empty — the general chat.
    pub fn in_thread(mut self, thread: Option<String>) -> Origin {
        self.thread = thread.filter(|thread| !thread.is_empty());
        self
    }

    /// Said inside a task: its answer stays there. None or empty — in the chat itself.
    pub fn in_task(mut self, task: Option<String>) -> Origin {
        self.task = task.filter(|task| !task.is_empty());
        self
    }

    /// Who said it, and their role.
    pub fn of(self, principal: &Principal) -> Origin {
        let mut origin = self.by(Some(principal.name.clone()));
        origin.role = principal.role;
        origin.household = principal.kind == PrincipalKind::Household;
        origin
    }

    /// What is decided on this phrase is kept under this. A written phrase stands by itself: several are answered side
    /// by side, and every panel and phone of a home is one device. A spoken one is its device's: a later one there takes
    /// its place.
    pub fn lane(&self) -> &str {
        match &self.turn {
            Some(turn) if self.via == Via::Text => turn,
            _ => &self.device,
        }
    }

    /// Whether what was kept of the phrase of `turn` is this one's: not when both are known and differ.
    pub fn same_phrase(&self, turn: Option<&str>) -> bool {
        match (self.turn.as_deref(), turn) {
            (Some(mine), Some(its)) => mine == its,
            _ => true,
        }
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
    fn a_written_phrase_stands_by_itself_and_a_spoken_one_is_its_devices() {
        let of = |activator, turn: &str| Origin { turn: Some(turn.into()), ..Origin::computer(activator) };
        let (one, two) = (of(Activator::Text, "t-1"), of(Activator::Text, "t-2"));
        assert_eq!((one.lane(), two.lane()), ("t-1", "t-2"));
        assert_eq!(of(Activator::Button, "t-3").lane(), COMPUTER);
        assert_eq!(Origin::computer(Activator::Text).lane(), COMPUTER, "no phrase known");
        assert!(one.same_phrase(Some("t-1")) && one.same_phrase(None) && !one.same_phrase(Some("t-2")));
        assert!(Origin::computer(Activator::Text).same_phrase(Some("t-2")));
    }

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

    /// What a phrase points at and the marks that came with it reach whoever does it once, and the journal without words.
    #[test]
    fn the_marks_of_a_phrase_are_told_once_and_not_in_the_journal() {
        let about = |result: &str| About {
            result: result.into(),
            version: 2,
            place: None,
            words: Some(format!("the film “{result}”")),
        };
        let words = "Marks on “Film”:\n1. 0:06: Brighter";
        let marks = Marked { set: "m-1".into(), on: vec![about("r-1"), about("r-2")], words: words.into() };
        let marked = Origin { marks: Some(marks), ..Origin::computer(Activator::Text) };
        assert_eq!(marked.told(""), words);
        let told = marked.told("For the site");
        assert_eq!(told, format!("For the site\n\n{words}"));
        assert_eq!(marked.told(&told), told, "once");
        let open = Origin { about: Some(about("r-3")), ..marked.clone() };
        assert_eq!(open.told("Now"), format!("Now\n[These words are about the film “r-3”.]\n\n{words}"));
        assert_eq!(open.things().map(|thing| thing.result.as_str()).collect::<Vec<_>>(), ["r-3", "r-1", "r-2"]);
        let journal = open.for_journal();
        assert!(!serde_json::to_string(&journal).unwrap().contains("Brighter"));
        assert_eq!(journal.marks.unwrap().set, "m-1");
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

    #[test]
    fn a_phrase_keeps_the_chat_and_the_task_it_was_said_in() {
        let said = Origin::computer(Activator::Text).in_thread(Some("t-1".into())).in_task(Some("12".into()));
        let kept = serde_json::to_value(&said).unwrap();
        assert_eq!((kept["thread"].as_str(), kept["task"].as_str()), (Some("t-1"), Some("12")));
        assert_eq!(serde_json::from_value::<Origin>(kept).unwrap(), said);
        let nowhere = Origin::computer(Activator::Text).in_task(Some(String::new()));
        assert_eq!(nowhere.task, None, "an empty name is no task");
    }
}
