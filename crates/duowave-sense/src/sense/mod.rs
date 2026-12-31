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
//! | `answered` | a home's question raised on an agent's call (talk/home_asks.rs) | do the person's own words in the task answer it: an answer, or `unsaid` | none |
//! | `act` | the screen's door (talk/touch.rs), our Thinking before the face, the window, the computer's ear | a phrase, said or typed, against the device's moment — our voice, a turn, its works and their states —: what it does (act.rs, `Act`); `to` names the work | words.rs, `steer`: an intent the moment makes an act of |
//!
//! Every question goes to the log (target `sense`): the kind, the answer, the step, the time. The kinds that opt in
//! (`speak`, `agent`, `act`) and any kind with a step in shadow go to the journal in the database too (journal.rs).
//!
//! `steer` and `aim` were asked before `act` took their place (docs/plans/continuous-talk-b9.md, step 2): their names
//! stay so the journal's old rows still read and count, and nothing asks them.
//!
//! The kinds `route`, `shape`, `command`, `work`, `groups` and `profile` are gone with the dispatcher
//! (docs/plans/agent-first.md, «What goes»): a stored name of one parses to None and is skipped, and the journal's
//! old rows of them are never read.

pub mod act;
pub mod journal;
pub mod models;
pub mod thought;
pub mod words;

use std::sync::{Arc, LazyLock, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub use act::{pick, Act, Choice, Intent, Moment, Now, Pick, StepNow, WorkNow};
pub use journal::Journal;
pub use models::{Missed, Mode, ModelStep, NoPick, Rests};
pub use thought::{End, Thought};
pub use words::{EndsCall, Hush, Words};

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
    /// Was a phrase said while a work acts (А3). Old rows only: `act` asks it now.
    Steer,
    /// Was a phrase said by voice while works act on its device (Б4). Old rows only: `act` asks it now.
    Aim,
    /// What a phrase, said or typed, does to the device's works and our voice (docs/plans/continuous-talk-b9.md):
    /// the words give an intent, the moment makes it an act; the small model reads the moment's picture and picks
    /// from the acts that can be done now.
    Act,
    /// A line a work wrote while it goes, from outside our own words (an agent's sentence, a step it reported): news
    /// of a step done, said short in the work's language, or nothing (layer 4 of
    /// docs/plans/continuous-talk-b9-fixes.md). The words never know: a model reads it.
    Line,
    /// Whether a phrase said on this computer, while «Управление экраном» is on, is a command for its screen: open,
    /// click, type, write or reply in its apps now (layer 6 of docs/plans/continuous-talk-b9-fixes.md). The words know
    /// only the calls («на компьютере …», talk/touch.rs); a model reads the rest.
    Screen,
    /// What a phrase does to the one dangerous act a person was asked to allow (docs/plans/dangerous-yes.md): allows
    /// it and names it, only agrees, refuses, or neither. The language pack reads the usual forms (talk/allow.rs); a
    /// model reads the rest, and never makes a yes out of a refusal.
    Allow,
    /// Whether what a person said in a task already answers a question the home has about it
    /// (docs/plans/home-questions.md): an agent's call raised it, and nobody was there to hear it. A model reads the
    /// person's own words; no answer in them, and the person is asked.
    Answered,
}

impl Kind {
    pub const ALL: [Kind; 14] = [
        Kind::Finished,
        Kind::ForUs,
        Kind::Window,
        Kind::Answer,
        Kind::Quick,
        Kind::Speak,
        Kind::Agent,
        Kind::Steer,
        Kind::Aim,
        Kind::Act,
        Kind::Line,
        Kind::Screen,
        Kind::Allow,
        Kind::Answered,
    ];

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
            Kind::Aim => "aim",
            Kind::Act => "act",
            Kind::Line => "line",
            Kind::Screen => "screen",
            Kind::Allow => "allow",
            Kind::Answered => "answered",
        }
    }

    /// A kind by its name; a removed kind's name (`route`, `shape`, …) or any other — None.
    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    /// It writes every answer to the journal in the database, not only when a step of it is in shadow.
    pub fn journals(self) -> bool {
        matches!(self, Kind::Speak | Kind::Agent | Kind::Act | Kind::Line | Kind::Screen | Kind::Allow | Kind::Answered)
    }

    /// Its own options, when a question gives none.
    pub fn options(self) -> &'static [&'static str] {
        match self {
            Kind::Speak => &["say", "later", "merge", "quiet"],
            Kind::Agent => &AGENT,
            Kind::Act => &ACT,
            Kind::Line => &LINE,
            Kind::Screen => &SCREEN,
            Kind::Allow => &ALLOW,
            Kind::Answered => &ANSWERED,
            _ => &[],
        }
    }
}

/// The answers of `agent`: the face on the fast model, the face on the smart model, the home's agent.
pub const AGENT: [&str; 3] = ["self", "think", "agent"];

/// The answers of `act`, in `Act::ALL`'s order: a question gives the menu of the moment (`Moment::can`) as its options.
pub const ACT: [&str; 13] = [
    "home", "status", "add", "insert", "correct", "pause", "resume", "quiet", "cancel", "not_us", "nod", "new", "empty",
];

/// The answers of `allow`: a yes that names the act, a yes that names nothing, a no, and anything else.
pub const ALLOW: [&str; 4] = ["allow", "bare", "refuse", "other"];

/// The answers of `answered` to a yes-or-no question: the person's words say yes, say no, name another thing, or do not
/// say. A question of a choice has the numbers of its options, `other` and `unsaid`.
pub const ANSWERED: [&str; 4] = ["yes", "no", OTHER, UNSAID];
/// The person named another thing in place of the one asked about.
pub const OTHER: &str = "other";
/// The person's words do not answer the question.
pub const UNSAID: &str = "unsaid";

/// The answers of `line`: say the news the answer's `line` gives, or nothing.
pub const LINE: [&str; 2] = ["say", "none"];

/// The answers of `screen`: a command for this computer's screen, or anything else.
pub const SCREEN: [&str; 2] = ["screen", "other"];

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
    /// The model that gave it, `<provider>/<model>`. None: the words, or a step that does not name its model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// With no pick: why the last model step asked gave none that stands. None: a pick stood, or no model was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<NoPick>,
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
                let closes = WordsStep::and_letters(question.lang.as_deref(), text)
                    .iter()
                    .any(|words| words.closes(text) || words.ends_with_stop(text));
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
            // The acts on works (docs/plans/continuous-talk-b9.md, step 2): an intent of the whole phrase, made an
            // act by the moment the question carries (act.rs).
            Kind::Act => Some(act::by_words(question)),
            _ => None,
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

    /// How its model steps take a kind now: on when one of them decides it, in shadow when they only write beside it,
    /// off when none is asked. The words steps are not counted.
    pub fn mode(&self, kind: Kind) -> Mode {
        let modes: Vec<Mode> = self.models.iter().map(|step| step.mode(kind)).collect();
        if modes.contains(&Mode::On) {
            Mode::On
        } else if modes.contains(&Mode::Shadow) {
            Mode::Shadow
        } else {
            Mode::Off
        }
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
    /// are the words step's, with the marks that end a question or an exclamation; a model step may only make the
    /// wait longer (stage 4). The sound shortens it where the words are unsure: the computer's ear asks
    /// `Thought::by_sound` with Smart Turn's chance (layer 7 of docs/plans/continuous-talk-b9-fixes.md).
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

    /// Kind `act` by the words alone (docs/plans/continuous-talk-b9.md, step 2): what a phrase does now, against the
    /// device's moment, and the question as it was asked. The audio side and the screen's session ask so, in their
    /// own time; our Thinking asks the same question through the whole cascade (`ask_async`).
    pub fn act(&self, text: &str, lang: Option<&str>, moment: &Moment, typed: bool) -> (Question, Answer) {
        let question = act::question(text, lang, moment, typed);
        let answer = self.ask(&question);
        (question, answer)
    }

    /// The intent of a whole phrase by the reflex words (step 1 of Б9): of the phrase's language first, then of its
    /// letters. None — no reflex holds it. For the audio side's own checks, where no moment is known: a stop of a turn
    /// that thinks, a cancel that ends a session.
    pub fn intent(&self, text: &str, lang: Option<&str>) -> Option<Intent> {
        WordsStep::and_letters(lang, text).into_iter().find_map(|words| act::intent(words, text))
    }

    /// What a phrase said over our voice asks of it, by the words of its language, then of its letters: a stop, also with
    /// the assistant's name (`names`) or a thanks beside it, or «подожди».
    pub fn hush(&self, text: &str, lang: Option<&str>, names: &[String]) -> Option<Hush> {
        WordsStep::and_letters(lang, text).into_iter().find_map(|words| words.hush(text, names))
    }

    /// How a phrase ends the call it is said in, by the words of its language, then of its letters: «сбрось звонок»,
    /// «спасибо, пока», also with the assistant's name (`names`) beside it.
    pub fn ends_call(&self, text: &str, lang: Option<&str>, names: &[String]) -> Option<EndsCall> {
        WordsStep::and_letters(lang, text).into_iter().find_map(|words| words.ends_call(text, names))
    }

    /// Whether the whole phrase is reflex words alone — a stop, a nod, a thanks, «как там?», a hesitation — and so asks
    /// nothing a work's plan could do (layer 3 of docs/plans/continuous-talk-b9-fixes.md): the home never makes a step of
    /// the person's of it. By the words of the phrase's language, then of its letters.
    pub fn reflex_only(&self, text: &str, lang: Option<&str>) -> bool {
        WordsStep::and_letters(lang, text)
            .into_iter()
            .any(|words| act::intent(words, text).is_some() || words.closes(text))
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

static HOME: LazyLock<Arc<Sense>> = LazyLock::new(|| Arc::new(Sense::new(vec![Box::new(WordsStep)])));
static SET: RwLock<Option<Arc<Sense>>> = RwLock::new(None);

/// The home's «Чутьё» as the gateway builds it at its start: its steps with the ones from above (Thinking's kinds by the
/// talk layer's rules, the model steps) and its journal. The parts the gateway builds that ask it (the outbox's judge)
/// are given the same one.
///
/// The one set last stands: the desktop app starts its gateway again inside the same program (the first password, a
/// new port), and the gateway before knows neither a provider added since nor its key (the owner's check of 25.12: the
/// decision model was «not at typesafe», then «must supply an API key», for every question asked through here).
pub fn set_home(sense: Arc<Sense>) {
    *SET.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(sense);
}

/// The home's «Чутьё»: as it was set last, else its words step alone. For one question: kept longer, it may be of a
/// gateway that has ended.
pub fn home() -> Arc<Sense> {
    let set = SET.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    set.as_ref().unwrap_or(&HOME).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gateway started again inside one program: its own «Чутьё» answers from then on, not the ended one's.
    #[test]
    fn the_home_s_judge_is_the_one_of_the_gateway_started_last() {
        let words = || Arc::new(Sense::new(vec![Box::new(WordsStep)]));
        let (before, after) = (words(), words());
        set_home(before.clone());
        assert!(Arc::ptr_eq(&home(), &before));
        set_home(after.clone());
        assert!(Arc::ptr_eq(&home(), &after));
    }

    /// `act` by the words, with these works (each holds and takes words) and our voice: the pick and the work's label.
    fn act_with(
        text: &str,
        lang: &str,
        works: &[(&str, Now)],
        speaking: bool,
        typed: bool,
    ) -> (Option<String>, Option<String>) {
        let works = works
            .iter()
            .map(|(label, now)| WorkNow {
                id: label.to_string(),
                label: label.to_string(),
                title: "Отели".into(),
                now: *now,
                holds: true,
                takes: true,
                line: None,
                step: None,
                steps: Vec::new(),
                near: false,
                ago: None,
            })
            .collect();
        let moment = Moment { speaking, works, ..Moment::default() };
        let (_, answer) = home().act(text, Some(lang), &moment, typed);
        let detail = answer.detail.as_ref();
        let to = detail.and_then(|detail| detail.get("to").or(detail.get("rest"))).and_then(|to| to.as_str());
        (answer.pick, to.map(str::to_string))
    }

    /// Said by voice with one work going.
    fn act(text: &str, lang: &str) -> (Option<String>, Option<String>) {
        act_with(text, lang, &[("р1", Now::Going)], false, false)
    }

    fn pause() -> (Option<String>, Option<String>) {
        (Some("pause".into()), Some("р1".into()))
    }

    /// «Слух» in a Russian home wrote «стоп» as «Stop.» and called it Russian (the hand check of 17.12): the screen took
    /// it for a command. The words of the language its letters are in read it too.
    #[test]
    fn a_stop_written_in_the_letters_of_another_language_is_still_a_stop() {
        let sense = home();
        assert_eq!(sense.window("Stop.", Some("ru")), Window::Close);
        assert_eq!(act("Stop.", "ru"), pause());
        assert_eq!(act("Стоп!", "en"), pause());
        assert_eq!(act("then open mail", "ru"), (Some("new".into()), Some("open mail".into())));
        // A Russian phrase with a name in Latin letters is Russian by its letters; a stop word must be the whole phrase.
        assert_eq!(sense.window("Открой Safari", Some("ru")), Window::Phrase);
        assert_eq!(sense.window("Stop Safari", Some("ru")), Window::Phrase);
        assert_eq!(act("Stop Safari", "ru"), (None, None));
    }

    /// The owner's check of 17.12: «Хватит, стоп.» with nothing acting began a work, and «Ничего не надо, стоп.» went
    /// into the work that acted. Stop words one after another are a stop; a phrase with a word of another kind is not.
    #[test]
    fn a_stop_said_in_more_than_one_word_is_still_a_stop() {
        let sense = home();
        for text in ["Хватит, стоп.", "Ничего не надо, стоп.", "Стоп, стоп, стоп!", "Не надо."]
        {
            assert_eq!(sense.window(text, Some("ru")), Window::Close, "{text}");
            assert_eq!(act(text, "ru"), pause(), "{text}");
        }
        assert_eq!(sense.window("Нет, спасибо, всё.", Some("ru")), Window::Close);
        assert_eq!(act("Stop, stop.", "en"), pause());
        assert_eq!(sense.window("Хватит, открой почту", Some("ru")), Window::Phrase);
        assert_eq!(act("Стоп, открой почту", "ru"), (None, None));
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

    /// A phrase said while one work goes (А3 and Б4, asked as `act` since Б9): a stop holds it, a status tells it, «потом
    /// …» is a new task after it, a sound is nothing; any other words are no pick, for the work or the face.
    #[test]
    fn a_phrase_said_while_a_work_goes_holds_it_asks_after_it_queues_a_command_or_is_left_to_others() {
        let status = || (Some("status".into()), Some("р1".into()));
        let new = |rest: &str| (Some("new".into()), Some(rest.to_string()));
        assert_eq!(act("Стоп!", "ru"), pause());
        assert_eq!(act("хватит", "ru"), pause());
        assert_eq!(act("Что делаешь?", "ru"), status());
        assert_eq!(act("долго ещё", "ru"), status(), "«ё» is folded");
        assert_eq!(act("Потом открой почту", "ru"), new("открой почту"));
        assert_eq!(act("после этого, напиши Анне", "ru"), new("напиши Анне"));
        assert_eq!(act("нет, второе письмо", "ru"), (None, None));
        assert_eq!(act("спасибо", "ru"), (None, None), "a thank-you is no stop: it closes a window, not a work");
        assert_eq!(act("всё", "ru"), (None, None));
        assert_eq!(act("потом", "ru"), (None, None), "nothing follows: no command");
        assert_eq!(act("stop", "en"), pause());
        assert_eq!(act("What are you doing?", "en"), status());
        assert_eq!(act("then open my mail", "en"), new("open my mail"));
        assert_eq!(act("no, the second one", "en"), (None, None));
        // A sound or a hesitation the ear took for words (the owner's word of 18.12): nothing goes into the work.
        for nothing in ["…", " . ", "Э-э.", "Ммм…", "Ну, э"] {
            assert_eq!(act(nothing, "ru"), (Some("empty".into()), None), "{nothing:?}");
        }
        assert_eq!(act("Uh, um…", "en"), (Some("empty".into()), None));
        assert_eq!(act("ну, второе письмо", "ru"), (None, None), "a word of its own goes in");
        // Fillers around a stop or a status change nothing (Б4): «ээ стоп» was a word for the work until 19.12. «Стоп»
        // with a command of its own is no stop: its words are for the work.
        assert_eq!(act("Ээ, стоп.", "ru"), pause());
        assert_eq!(act("остановись, пожалуйста", "ru"), pause());
        assert_eq!(act("харэ", "ru"), pause());
        assert_eq!(act("ну как там?", "ru"), status());
        assert_eq!(act("ну, потом открой почту", "ru"), new("открой почту"));
        assert_eq!(act("стоп, не туда, открой другую папку", "ru"), (None, None));
        assert_eq!(act("uh, stop it please", "en"), pause());
        // Not a hesitation: a goodbye, a question. «Ладно» alone is a listener's word: a nod, nothing to do.
        for said in ["пока", "как?"] {
            assert_eq!(act(said, "ru"), (None, None), "{said}");
        }
        assert_eq!(act("ладно", "ru"), (Some("nod".into()), None));
        assert_eq!(Kind::Act.options(), &ACT);
        assert_eq!(ACT.to_vec(), Act::ALL.map(Act::as_str).to_vec());
        assert!(Kind::Act.journals() && !Kind::Aim.journals() && !Kind::Steer.journals());
    }

    /// The moment makes the act (Б9): several works — no pick, «какую?» with their labels; a held work goes on, is told,
    /// ends; over our voice a stop quiets it and «продолжай» is a nod; typed words are never a sound or a nod, nor is a
    /// nod asked with a question mark while nothing of ours sounds.
    #[test]
    fn the_moment_makes_the_act_of_the_words() {
        let two = [("р1", Now::Going), ("р2", Now::Going)];
        let (_, answer) = home().act("Стоп!", Some("ru"), &moment_of(&two), false);
        assert_eq!((answer.pick.as_deref(), answer.lean()), (None, Some("pause")));
        assert_eq!(answer.detail, Some(serde_json::json!({ "which": ["р1", "р2"] })));
        assert_eq!(act::read(&answer, &moment_of(&two)), Choice::Which(Act::Pause, vec!["р1".into(), "р2".into()]));
        assert_eq!(act_with("Ммм", "ru", &two, false, false), (Some("empty".into()), None), "nothing for any");
        let held = [("р1", Now::Held)];
        assert_eq!(act_with("продолжай", "ru", &held, false, false), (Some("resume".into()), Some("р1".into())));
        assert_eq!(act_with("go on", "en", &held, false, false), (Some("resume".into()), Some("р1".into())));
        assert_eq!(act_with("стоп", "ru", &held, false, false), (None, None), "nothing going: the face's");
        assert_eq!(act_with("как там?", "ru", &held, false, false), (Some("status".into()), Some("р1".into())));
        assert_eq!(act_with("отмени", "ru", &held, false, false), (Some("cancel".into()), Some("р1".into())));
        assert_eq!(act_with("стоп", "ru", &[], true, false), (Some("quiet".into()), None));
        assert_eq!(act_with("стоп", "ru", &[("р1", Now::Going)], true, false), (Some("quiet".into()), None), "К7");
        assert_eq!(act_with("да, продолжай", "ru", &[], true, false), (Some("nod".into()), None));
        assert_eq!(act_with("угу", "ru", &[], true, false), (Some("nod".into()), None));
        assert_eq!(act_with("продолжай", "ru", &[("р1", Now::Going)], false, false), (None, None), "the face's");
        assert_eq!(act_with("угу", "ru", &[("р1", Now::Going)], false, true), (None, None), "typed: no nod");
        assert_eq!(act_with("хорошо", "ru", &[("р1", Now::Going)], false, false), (Some("nod".into()), None));
        assert_eq!(act_with("Хорошо?", "ru", &[("р1", Now::Going)], false, false), (None, None), "asked: the face's");
        assert_eq!(act_with("Fine?", "en", &[("р1", Now::Going)], false, false), (None, None), "asked: the face's");
        assert_eq!(act_with("да?", "ru", &[], true, false), (Some("nod".into()), None), "over our voice: a nod");
        assert_eq!(act_with("э-э", "ru", &[("р1", Now::Going)], false, true), (None, None), "typed: no sound");
        assert_eq!(act_with("стоп", "ru", &[("р1", Now::Going)], false, true), pause(), "typed «стоп» is a stop");
        let (question, _) = home().act("стоп", Some("ru"), &moment_of(&held), true);
        assert_eq!(
            question.options,
            ["home", "status", "correct", "resume", "cancel", "not_us", "nod", "new", "empty"]
        );
        assert!(act::typed(&question) && act::moment_of(&question) == moment_of(&held));
    }

    fn moment_of(works: &[(&str, Now)]) -> Moment {
        Moment {
            works: works
                .iter()
                .map(|(label, now)| WorkNow {
                    id: label.to_string(),
                    label: label.to_string(),
                    title: "Отели".into(),
                    now: *now,
                    holds: true,
                    takes: true,
                    line: None,
                    step: None,
                    steps: Vec::new(),
                    near: false,
                    ago: None,
                })
                .collect(),
            ..Moment::default()
        }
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
        assert!(Kind::Line.journals() && Kind::Line.options() == LINE);
        assert!(Kind::Screen.journals() && Kind::Screen.options() == SCREEN);
        assert_eq!(
            home().words(&Question::new(Kind::Screen, "Ответь на последнее письмо в Почте.")),
            None,
            "a model's"
        );
        assert_eq!(home().mode(Kind::Screen), Mode::Off, "no model steps");
        assert!(Kind::Allow.journals() && Kind::Allow.options() == ALLOW);
        assert!(Kind::Answered.journals() && Kind::Answered.options() == ANSWERED);
        assert_eq!(home().words(&Question::new(Kind::Answered, "В dev-env, да.")), None, "a model's");
        assert_eq!(home().words(&Question::new(Kind::Allow, "Ну валяй, проводи.")), None, "a model's");
        assert_eq!(home().words(&Question::new(Kind::Line, "Нашёл 18 отелей, собираю карточку.")), None, "a model's");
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
