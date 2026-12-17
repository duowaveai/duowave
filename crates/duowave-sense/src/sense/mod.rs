//! «Чутьё» (docs/plans/audio-thinking-contract.md, «Чутьё»): one service with one way to ask, used by both sides of
//! the door. A kind of question and its state go in; a pick among the options, with how sure, comes out.
//!
//! Each kind runs a cascade of steps: the words of the language pack first — the word lists (words.rs) and the
//! thought's numbers (thought.rs), which were the talk layer's —, then the steps that wait for a model (models.rs): a
//! small decision model, then the router seat «Чутьё». A step that is not sure passes the question on. The model steps
//! come from above: the gateway gives them, so «Чутьё» stands right above the base floor and knows nothing of the
//! brain.
//!
//! Two ways to ask. `ask` is synchronous and asks the words steps alone: the audio side's kinds keep it, so their speed
//! does not change. `ask_async` runs the whole cascade, the model steps too, within the question's deadline
//! (docs/plans/always-on.md, section 7).
//!
//! | Kind | Asked by | Question | Words step |
//! |---|---|---|---|
//! | `finished` | audio | is the thought over, or wait longer? | thought.rs |
//! | `window` | audio | a phrase in the window: `close` it, or a phrase for Thinking | words.rs, `window.close` |
//! | `for_us` | audio | is it ours, or the device's own assistant's (said with a station's word)? | the station's words |
//! | `answer`, `quick` | Thinking | — | Thinking's own (thinking/sense.rs) |
//! | `speak` | the outbox's judge | an item rules A let through: `say`, `later`, `merge`, `quiet` | none |
//! | `agent` | the live lane, the inbox's Picker | the face answers (`self`), on the smart model (`think`), or the home's agent takes it (`agent`) | an agent's name (the caller's) |
//! | `steer` | the screen's door (talk/touch.rs), the computer's ear | a phrase said while a work acts: it stops the work (`stop`), asks what it does (`status`), is a new command after it (`next`), or is for it (`add`) | words.rs, `steer` |
//!
//! Every question goes to the log (target `sense`): the kind, the answer, the step, the time. The kinds that opt in
//! (`speak`, `agent`) and any kind with a step in shadow go to the journal in the database too (journal.rs).
//!
//! The kinds `route`, `shape`, `command`, `work`, `groups` and `profile` are gone with the dispatcher
//! (docs/plans/agent-first.md, «What goes»): a stored name of one parses to None and is skipped, and the journal's
//! old rows of them are never read.

pub mod journal;
pub mod models;
pub mod thought;
pub mod words;

use std::sync::{Arc, LazyLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub use journal::Journal;
pub use models::{Mode, ModelStep};
pub use thought::{End, Thought};
pub use words::Words;

/// A kind of question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Finished,
    ForUs,
    Window,
    Answer,
    Quick,
    /// The outbox's judge: whether an item goes now, later, merged or quiet (D8).
    Speak,
    /// «Сам или агенту» (docs/plans/agent-first.md, §2): the face answers on the fast model, on the smart one, or the
    /// home's agent takes the task.
    Agent,
    /// A phrase said while a work acts (docs/plans/continuous-talk.md, А3): it stops the work, asks what it does, is a
    /// new command after it, or is for it. The words answer the first three; nobody sure — `add`.
    Steer,
}

impl Kind {
    pub const ALL: [Kind; 8] =
        [Kind::Finished, Kind::ForUs, Kind::Window, Kind::Answer, Kind::Quick, Kind::Speak, Kind::Agent, Kind::Steer];

    /// Its name, as the settings, the line and the journal write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Finished => "finished",
            Kind::ForUs => "for_us",
            Kind::Window => "window",
            Kind::Answer => "answer",
            Kind::Quick => "quick",
            Kind::Speak => "speak",
            Kind::Agent => "agent",
            Kind::Steer => "steer",
        }
    }

    /// A kind by its name; a removed kind's name (`route`, `shape`, …) or any other — None.
    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    /// It writes every answer to the journal in the database, not only when a step of it is in shadow.
    pub fn journals(self) -> bool {
        matches!(self, Kind::Speak | Kind::Agent)
    }

    /// Its own options, when a question gives none.
    pub fn options(self) -> &'static [&'static str] {
        match self {
            Kind::Speak => &["say", "later", "merge", "quiet"],
            Kind::Agent => &AGENT,
            Kind::Steer => &STEER,
            _ => &[],
        }
    }
}

/// The answers of `agent`: the face on the fast model, the face on the smart model, the home's agent.
pub const AGENT: [&str; 3] = ["self", "think", "agent"];

/// The answers of `steer`: the work stops, what it does is told, a new command waits after it, the words go into it,
/// nothing was said (a sound or «э-э»: let go).
pub const STEER: [&str; 5] = ["stop", "status", "next", "add", "empty"];

/// How much the words lean to `add` when none of theirs is in a phrase: the default, not a pick, so a model step
/// (stage Б) may still answer.
const ADD_LEAN: f32 = 0.5;

/// What the question is asked about: a piece's place in its thought, the words that belong to another assistant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The thought's first piece: a short word ends a thought only there.
    pub first: bool,
    /// The words of the home's stations (their «Алиса» and the words of their activator apps): a phrase that begins
    /// with one is theirs (`for_us`).
    pub others: Vec<String>,
    /// The state of Thinking's kinds (`answer`, `quick`): the question open, the hands of the place — as the steps
    /// that read it agree. The words step does not.
    pub data: serde_json::Value,
}

/// A question to «Чутьё».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub kind: Kind,
    pub text: String,
    /// The phrase's language; None — the home's.
    pub lang: Option<String>,
    pub state: State,
    /// What may be picked; empty — the kind's own options.
    pub options: Vec<String>,
    /// How long the whole cascade may take (`ask_async`); None — `models::DEADLINE_MS`.
    pub deadline_ms: Option<u64>,
    /// What it is about, as the journal keeps it (`ref`): an inbox batch, an outbox item, a thread. What the policy
    /// did with the answer and what the person did next are written to its row by it.
    pub about: Option<String>,
    /// The device a phrase was said on: the record ties the answer to what was done there next (stage 7 of
    /// docs/plans/agent-first-decisions.md). None for what is not a phrase.
    pub device: Option<String>,
}

impl Question {
    pub fn new(kind: Kind, text: &str) -> Question {
        Question {
            kind,
            text: text.to_string(),
            lang: None,
            state: State::default(),
            options: Vec::new(),
            deadline_ms: None,
            about: None,
            device: None,
        }
    }

    /// What may be picked: the question's options, else its kind's own.
    pub fn choices(&self) -> Vec<String> {
        if self.options.is_empty() {
            self.kind.options().iter().map(|option| option.to_string()).collect()
        } else {
            self.options.clone()
        }
    }

    /// The phrase's language as a base code (`ru`, `en`): its own, else the household's, else the gateway's.
    pub fn language(&self) -> String {
        self.lang
            .as_deref()
            .and_then(crate::locale::normalize)
            .or_else(|| crate::locale::text::household_now().as_deref().and_then(crate::locale::normalize))
            .unwrap_or_else(|| crate::locale::SOURCE.to_string())
    }
}

/// Which step answered: the words, the small decision model, the router seat. In the order they are asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    #[default]
    Words,
    Small,
    Model,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            By::Words => "words",
            By::Small => "small",
            By::Model => "model",
        }
    }
}

/// An answer: the pick (None — nobody was sure), how sure of each option, the step and the time it took.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Answer {
    pub pick: Option<String>,
    pub p: Vec<(String, f32)>,
    pub by: By,
    pub ms: u64,
    /// What else a model step said, as its kind asks: `why` in a few words, and for `speak`'s `later` the `until`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

impl Answer {
    /// How sure of the pick: its own `p`, else 1 (a step that names a pick with no number is sure of it); no pick — the
    /// highest `p`, if any.
    pub fn sureness(&self) -> Option<f32> {
        match &self.pick {
            Some(pick) => Some(self.p.iter().find(|(option, _)| option == pick).map_or(1.0, |(_, p)| *p)),
            None => self.p.iter().map(|(_, p)| *p).reduce(f32::max),
        }
    }

    /// The option the numbers favour: the pick, else the one with the highest p (an answer that did not stand).
    pub fn lean(&self) -> Option<&str> {
        self.pick
            .as_deref()
            .or_else(|| self.p.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(option, _)| option.as_str()))
    }
}

/// One step of the cascade: it answers the kinds it knows, or passes (None).
pub trait Step: Send + Sync {
    fn by(&self) -> By;
    fn ask(&self, question: &Question) -> Option<Answer>;
}

/// The words step: the language pack's lists and the thought's numbers.
pub struct WordsStep;

impl WordsStep {
    fn words(lang: Option<&str>) -> &'static Words {
        match lang {
            Some(code) => words::of(code),
            None => words::household(),
        }
    }

    /// The words a short phrase is read by: its language's, then those of the language its letters are in, when that
    /// is another. «Слух» in a Russian home wrote «стоп» as «Stop.» and called it Russian (17.12): a stop is a stop in
    /// either.
    fn and_letters(lang: Option<&str>, text: &str) -> Vec<&'static Words> {
        let first = WordsStep::words(lang);
        let by_letters = crate::locale::letters(text).map(words::of).filter(|words| !std::ptr::eq(*words, first));
        std::iter::once(first).chain(by_letters).collect()
    }

    fn sure(pick: &str) -> Option<Answer> {
        Some(Answer { pick: Some(pick.to_string()), p: vec![(pick.to_string(), 1.0)], ..Answer::default() })
    }
}

impl Step for WordsStep {
    fn by(&self) -> By {
        By::Words
    }

    fn ask(&self, question: &Question) -> Option<Answer> {
        let words = WordsStep::words(question.lang.as_deref());
        match question.kind {
            Kind::Finished => {
                let end = thought::judge(&question.text, words, question.state.first).end;
                WordsStep::sure(match end {
                    End::Short => "short",
                    End::Plain => "plain",
                    End::Hanging => "hanging",
                    End::Wait => "wait",
                })
            }
            Kind::Window => {
                let text = &question.text;
                let closes =
                    WordsStep::and_letters(question.lang.as_deref(), text).iter().any(|words| words.closes(text));
                WordsStep::sure(if closes { "close" } else { "phrase" })
            }
            Kind::ForUs => {
                let heard = words.split(&question.text);
                let theirs = question.state.others.iter().any(|word| {
                    let word = words.split(word);
                    !word.is_empty() && heard.starts_with(&word)
                });
                WordsStep::sure(if theirs { "station" } else { "us" })
            }
            Kind::Steer => {
                let text = &question.text;
                let sets = WordsStep::and_letters(question.lang.as_deref(), text);
                if sets.iter().any(|words| words.says_nothing(text)) {
                    WordsStep::sure("empty")
                } else if sets.iter().any(|words| words.stops(text)) {
                    WordsStep::sure("stop")
                } else if sets.iter().any(|words| words.asks_status(text)) {
                    WordsStep::sure("status")
                } else if sets.iter().any(|words| words.after_next(text).is_some()) {
                    WordsStep::sure("next")
                } else {
                    Some(Answer { pick: None, p: vec![("add".to_string(), ADD_LEAN)], ..Answer::default() })
                }
            }
            _ => None,
        }
    }
}

/// What a phrase said while a work acts is for (kind `steer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Steer {
    /// The work stops: «стоп», «хватит».
    Stop,
    /// What the work does is told: «что делаешь?», «долго ещё?».
    Status,
    /// A new command, after the one that acts: the words that made it one are cut off («потом открой почту» →
    /// «открой почту»).
    Next(String),
    /// Words for the work that acts: «нет, второе письмо».
    Add,
    /// Nothing for it: no word, or only «э-э», «ну», «вот» — a sound or a hesitation the ear took for words. Let go:
    /// nothing goes into the work and nothing is said (the owner's word of 18.12).
    Empty,
}

impl Steer {
    /// What an answer of kind `steer` about `text` says. Nobody sure — `Add`.
    pub fn of(answer: &Answer, text: &str, lang: Option<&str>) -> Steer {
        match answer.pick.as_deref() {
            Some("stop") => Steer::Stop,
            Some("status") => Steer::Status,
            Some("empty") => Steer::Empty,
            // A model's `next` (stage Б) on a phrase without the words: the whole phrase is the command.
            Some("next") => Steer::Next(
                WordsStep::and_letters(lang, text)
                    .iter()
                    .find_map(|words| words.after_next(text))
                    .unwrap_or_else(|| text.trim().to_string()),
            ),
            _ => Steer::Add,
        }
    }
}

/// What a phrase in the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// A word that closes the window, the whole phrase: «хватит», «спасибо».
    Close,
    /// A phrase for Thinking.
    Phrase,
}

/// Whose a phrase heard without the button is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForUs {
    Us,
    /// Said with a station's word: the station takes it.
    Station,
}

/// «Чутьё»: its words steps, asked in order, then its model steps (models.rs), and its journal.
pub struct Sense {
    steps: Vec<Box<dyn Step>>,
    models: Vec<Arc<dyn ModelStep>>,
    journal: Option<Arc<Journal>>,
}

impl Sense {
    /// «Чутьё» with these steps, the first asked first.
    pub fn new(steps: Vec<Box<dyn Step>>) -> Sense {
        Sense { steps, models: Vec::new(), journal: None }
    }

    /// With the steps that wait for a model, from above: the small decision model is asked before the seat, whatever
    /// the order given.
    pub fn with_models(mut self, mut models: Vec<Arc<dyn ModelStep>>) -> Sense {
        models.sort_by_key(|step| step.by());
        self.models = models;
        self
    }

    /// With the journal in the database.
    pub fn with_journal(mut self, journal: Arc<Journal>) -> Sense {
        self.journal = Some(journal);
        self
    }

    /// The journal, when it has one: the policies write what they did with an answer, and what the person did next.
    pub fn journal(&self) -> Option<&Arc<Journal>> {
        self.journal.as_ref()
    }

    /// The words steps: the first that answers. An answer with no pick — they know the kind and nobody is sure.
    fn words(&self, question: &Question) -> Option<Answer> {
        self.steps.iter().find_map(|step| step.ask(question))
    }

    /// The cascade of the words steps: the first step that answers stands. Nobody — no pick, by the last step asked.
    /// The model steps are never asked here (`ask_async`): the audio side's kinds keep this way, and their speed.
    pub fn ask(&self, question: &Question) -> Answer {
        let started = Instant::now();
        let answer = self.words(question);
        let by = self.steps.last().map_or(By::Words, |step| step.by());
        let mut answer = answer.unwrap_or(Answer { by, ..Answer::default() });
        answer.ms = started.elapsed().as_millis() as u64;
        tracing::debug!(target: "sense", kind = ?question.kind, pick = ?answer.pick, by = ?answer.by, ms = answer.ms, "asked");
        answer
    }

    /// Kind `finished`: how the piece ends its thought, how long to wait, the text to add (thought.rs). The numbers
    /// are the words step's; a model step may only make the wait longer (stage 4).
    pub fn finished(&self, text: &str, lang: Option<&str>, first: bool) -> Thought {
        let mut question = Question::new(Kind::Finished, text);
        question.lang = lang.map(str::to_string);
        question.state.first = first;
        let _ = self.ask(&question);
        thought::judge(text, WordsStep::words(lang), first)
    }

    /// Kind `window`: whether a phrase heard in the window closes it.
    pub fn window(&self, text: &str, lang: Option<&str>) -> Window {
        let mut question = Question::new(Kind::Window, text);
        question.lang = lang.map(str::to_string);
        match self.ask(&question).pick.as_deref() {
            Some("close") => Window::Close,
            _ => Window::Phrase,
        }
    }

    /// Kind `steer`: what a phrase said while a work acts is for, and the answer as it came. Nobody sure — `Add`: a
    /// language without the words still talks to its work.
    pub fn steer(&self, text: &str, lang: Option<&str>) -> (Steer, Answer) {
        let mut question = Question::new(Kind::Steer, text);
        question.lang = lang.map(str::to_string);
        let answer = self.ask(&question);
        (Steer::of(&answer, text, lang), answer)
    }

    /// Kind `for_us`: whether a phrase the computer heard by itself was said to a station (stage 3, К9).
    pub fn for_us(&self, text: &str, lang: Option<&str>, others: &[String]) -> ForUs {
        let mut question = Question::new(Kind::ForUs, text);
        question.lang = lang.map(str::to_string);
        question.state.others = others.to_vec();
        match self.ask(&question).pick.as_deref() {
            Some("station") => ForUs::Station,
            _ => ForUs::Us,
        }
    }
}

static HOME: LazyLock<Sense> = LazyLock::new(|| Sense::new(vec![Box::new(WordsStep)]));
static SET: std::sync::OnceLock<Arc<Sense>> = std::sync::OnceLock::new();

/// The home's «Чутьё» as the gateway builds it, once at its start: its steps with the ones from above (Thinking's
/// kinds by the talk layer's rules, the model steps) and its journal. The parts the gateway builds that ask it
/// (the outbox's judge) are given the same one. False — it was set already.
pub fn set_home(sense: Arc<Sense>) -> bool {
    SET.set(sense).is_ok()
}

/// The home's «Чутьё»: as it was set, else its words step alone.
pub fn home() -> &'static Sense {
    SET.get().map_or(&HOME, |sense| sense.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// «Слух» in a Russian home wrote «стоп» as «Stop.» and called it Russian (the hand check of 17.12): the screen took
    /// it for a command. The words of the language its letters are in read it too.
    #[test]
    fn a_stop_written_in_the_letters_of_another_language_is_still_a_stop() {
        let sense = home();
        assert_eq!(sense.window("Stop.", Some("ru")), Window::Close);
        assert_eq!(sense.steer("Stop.", Some("ru")).0, Steer::Stop);
        assert_eq!(sense.steer("Стоп!", Some("en")).0, Steer::Stop);
        assert_eq!(sense.steer("then open mail", Some("ru")).0, Steer::Next("open mail".into()));
        // A Russian phrase with a name in Latin letters is Russian by its letters; a stop word must be the whole phrase.
        assert_eq!(sense.window("Открой Safari", Some("ru")), Window::Phrase);
        assert_eq!(sense.window("Stop Safari", Some("ru")), Window::Phrase);
        assert_eq!(sense.steer("Stop Safari", Some("ru")).0, Steer::Add);
    }

    /// The owner's check of 17.12: «Хватит, стоп.» with nothing acting began a work, and «Ничего не надо, стоп.» went
    /// into the work that acted. Stop words one after another are a stop; a phrase with a word of another kind is not.
    #[test]
    fn a_stop_said_in_more_than_one_word_is_still_a_stop() {
        let sense = home();
        for text in ["Хватит, стоп.", "Ничего не надо, стоп.", "Стоп, стоп, стоп!", "Не надо."]
        {
            assert_eq!(sense.window(text, Some("ru")), Window::Close, "{text}");
            assert_eq!(sense.steer(text, Some("ru")).0, Steer::Stop, "{text}");
        }
        assert_eq!(sense.window("Нет, спасибо, всё.", Some("ru")), Window::Close);
        assert_eq!(sense.steer("Stop, stop.", Some("en")).0, Steer::Stop);
        assert_eq!(sense.window("Хватит, открой почту", Some("ru")), Window::Phrase);
        assert_eq!(sense.steer("Стоп, открой почту", Some("ru")).0, Steer::Add);
    }

    #[test]
    fn the_words_step_answers_the_audio_side_s_kinds_and_passes_the_rest() {
        let sense = home();
        let thought = sense.finished("Сделай виджет, чтобы", Some("ru"), true);
        assert_eq!((thought.end, thought.wait_ms), (End::Hanging, thought::HANGING_MS));
        assert_eq!(sense.window("Хватит.", Some("ru")), Window::Close);
        assert_eq!(sense.window("и ещё кнопку", Some("ru")), Window::Phrase);
        let answer = sense.ask(&Question::new(Kind::Quick, "что у меня завтра"));
        assert_eq!((answer.pick, answer.by), (None, By::Words), "Thinking's kinds have no step here");
    }

    #[test]
    fn a_phrase_said_while_a_work_acts_stops_it_asks_after_it_queues_a_command_or_goes_into_it() {
        let sense = home();
        let steer = |text: &str, lang: &str| sense.steer(text, Some(lang)).0;
        assert_eq!(steer("Стоп!", "ru"), Steer::Stop);
        assert_eq!(steer("хватит", "ru"), Steer::Stop);
        assert_eq!(steer("Что делаешь?", "ru"), Steer::Status);
        assert_eq!(steer("долго ещё", "ru"), Steer::Status, "«ё» is folded");
        assert_eq!(steer("Потом открой почту", "ru"), Steer::Next("открой почту".into()));
        assert_eq!(steer("после этого, напиши Анне", "ru"), Steer::Next("напиши Анне".into()));
        assert_eq!(steer("нет, второе письмо", "ru"), Steer::Add);
        assert_eq!(steer("спасибо", "ru"), Steer::Add, "a thank-you is no stop: it closes a window, not a work");
        assert_eq!(steer("всё", "ru"), Steer::Add);
        assert_eq!(steer("потом", "ru"), Steer::Add, "nothing follows: no command");
        assert_eq!(steer("stop", "en"), Steer::Stop);
        assert_eq!(steer("What are you doing?", "en"), Steer::Status);
        assert_eq!(steer("then open my mail", "en"), Steer::Next("open my mail".into()));
        assert_eq!(steer("no, the second one", "en"), Steer::Add);
        // A sound or a hesitation the ear took for words (the owner's word of 18.12): nothing goes into the work.
        for nothing in ["…", " . ", "Э-э.", "Ммм…", "ну вот", "Ну, э", "а?"] {
            assert_eq!(steer(nothing, "ru"), Steer::Empty, "{nothing:?}");
        }
        assert_eq!(steer("Uh, um…", "en"), Steer::Empty);
        assert_eq!(steer("ну, второе письмо", "ru"), Steer::Add, "a word of its own goes in");
        let (_, unsure) = sense.steer("нет, второе письмо", Some("ru"));
        assert_eq!(unsure.pick, None, "the default is no pick: a model may still answer");
        assert_eq!(unsure.lean(), Some("add"));
    }

    #[test]
    fn a_removed_kind_s_name_parses_to_none() {
        for name in ["route", "shape", "command", "work", "groups", "profile", "nonsense"] {
            assert_eq!(Kind::parse(name), None, "{name}");
        }
        for kind in Kind::ALL {
            assert_eq!(Kind::parse(kind.as_str()), Some(kind));
        }
        assert!(Kind::Speak.journals() && Kind::Agent.journals() && !Kind::Finished.journals());
    }

    #[test]
    fn a_phrase_with_a_station_s_word_is_the_station_s() {
        let sense = home();
        let others = vec!["Алиса".to_string(), "Компьютер".to_string()];
        assert_eq!(sense.for_us("Алиса, включи музыку", Some("ru"), &others), ForUs::Station);
        assert_eq!(sense.for_us("компьютер который час", Some("ru"), &others), ForUs::Station);
        assert_eq!(sense.for_us("и ещё юань", Some("ru"), &others), ForUs::Us);
        assert_eq!(
            sense.for_us("скажи Алисе привет", Some("ru"), &others),
            ForUs::Us,
            "only a phrase that begins with it"
        );
        assert_eq!(sense.for_us("Алиса, включи музыку", Some("ru"), &[]), ForUs::Us, "no station — no word of its");
    }
}
