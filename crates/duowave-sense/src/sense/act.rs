//! The acts on works (docs/plans/continuous-talk-b9.md, step 1): one language of what a person's phrase does to the
//! works of a device, the same in every language. A language's words give an intent, never an act: the moment — our
//! voice, the works and their states — makes the act of it (`Moment::act_of`). The talk layer's «записи работ» check
//! each act against the work's state and do it; nothing here acts.
//!
//! - **The words are sure of whole phrases only** (rule 2 of docs/plans/continuous-talk-b.md): «стоп», «ну, продолжай»,
//!   «отмени задачу». Anything more is not theirs: None, and the model or the face reads it.
//! - **A stop holds a work** where its executor can hold it, else ends it (rule 2 of Б9); only a cancel ends a held one.
//! - **Several works fit**: the act waits for «какую?» (Q2 А of Б), never a silent pick.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::words::Words;
use super::{Answer, Kind, Question, WordsStep};

/// The lean of an act the words know when several works fit: «какую?», the face asks.
const WHICH_LEAN: f32 = 0.5;
/// The works «какую?» names at most (layer 2 of docs/plans/continuous-talk-b9-fixes.md; 85 listed every old one).
pub const WHICH_MAX: usize = 3;

/// What a phrase does to the works of its device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// The face answers: the phrase is the conversation's.
    Home,
    /// The work's line: what it does, its step.
    Status,
    /// Words to the work, read between its steps.
    Add,
    /// A new step after a step of its plan.
    Insert,
    /// The step it is in stops, and it goes on with the new words.
    Correct,
    /// The work holds where it is.
    Pause,
    /// A held work goes on from where it stopped.
    Resume,
    /// Our voice stops; the work goes on.
    Quiet,
    /// The work ends, stopped.
    Cancel,
    /// Said to someone else in the room: nothing happens.
    NotUs,
    /// A listener's nod: nothing happens, the voice goes on.
    Nod,
    /// A new task.
    New,
    /// A sound, a hesitation: nothing happens.
    Empty,
}

impl Act {
    pub const ALL: [Act; 13] = [
        Act::Home,
        Act::Status,
        Act::Add,
        Act::Insert,
        Act::Correct,
        Act::Pause,
        Act::Resume,
        Act::Quiet,
        Act::Cancel,
        Act::NotUs,
        Act::Nod,
        Act::New,
        Act::Empty,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Act::Home => "home",
            Act::Status => "status",
            Act::Add => "add",
            Act::Insert => "insert",
            Act::Correct => "correct",
            Act::Pause => "pause",
            Act::Resume => "resume",
            Act::Quiet => "quiet",
            Act::Cancel => "cancel",
            Act::NotUs => "not_us",
            Act::Nod => "nod",
            Act::New => "new",
            Act::Empty => "empty",
        }
    }

    pub fn parse(text: &str) -> Option<Act> {
        Act::ALL.into_iter().find(|act| act.as_str() == text.trim())
    }

    /// It is done to a work, and needs one.
    pub fn on_work(self) -> bool {
        matches!(self, Act::Status | Act::Add | Act::Insert | Act::Correct | Act::Pause | Act::Resume | Act::Cancel)
    }
}

/// What a language's words hear in a whole phrase, before the moment makes an act of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Intent {
    /// «Стоп», «хватит», «брось»: a work holds, or our voice stops.
    Stop,
    /// «Отмени»: a work ends.
    Cancel,
    /// «Продолжай»: a held work goes on.
    Resume,
    /// «Замолчи»: our voice stops, the work goes on.
    Quiet,
    /// «Как там?»: a work's line.
    Status,
    /// «Угу», «да-да»: a listener's sound.
    Nod,
    /// No words, or a hesitation only («э-э»).
    Empty,
}

impl Intent {
    pub fn as_str(self) -> &'static str {
        match self {
            Intent::Stop => "stop",
            Intent::Cancel => "cancel",
            Intent::Resume => "resume",
            Intent::Quiet => "quiet",
            Intent::Status => "status",
            Intent::Nod => "nod",
            Intent::Empty => "empty",
        }
    }
}

/// The intent a whole phrase says by a language's words; None — no list holds the whole of it (the face or the model
/// reads it). Nothing said, a hesitation or fillers alone are empty («ну вот», «uh, well»); a cancel before a stop
/// («стоп, отмени» ends the work), a quiet before a stop («стоп, замолчи» stops the voice), a resume before a nod
/// («да, продолжай»); a nod needs a nod word among its fillers («ну да», «ладно»).
pub fn intent(words: &Words, text: &str) -> Option<Intent> {
    let nods = words.nods(text);
    if words.split(text).is_empty() || !nods && words.hesitates(text) {
        return Some(Intent::Empty);
    }
    // A whole entry of a list is what it says, also when the word is a filler too (Ukrainian «давай» goes on).
    if words.cancels(text) {
        Some(Intent::Cancel)
    } else if words.quiets(text) {
        Some(Intent::Quiet)
    } else if words.resumes(text) {
        Some(Intent::Resume)
    } else if words.stops(text) {
        Some(Intent::Stop)
    } else if words.asks_status(text) {
        Some(Intent::Status)
    } else if nods {
        Some(Intent::Nod)
    } else if words.fills(text) {
        Some(Intent::Empty)
    } else {
        None
    }
}

/// Where a work is, as the moment sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Now {
    /// Its executor is at it.
    Going,
    /// Going, and it waits for the person's answer.
    Asking,
    /// A person held it: «Остановлено».
    Held,
    /// It waits for its turn.
    Queued,
}

impl Now {
    pub fn as_str(self) -> &'static str {
        match self {
            Now::Going => "going",
            Now::Asking => "asking",
            Now::Held => "held",
            Now::Queued => "queued",
        }
    }

    /// Its executor is at it.
    pub fn going(self) -> bool {
        matches!(self, Now::Going | Now::Asking)
    }
}

/// A step of a work's plan as the moment shows it: its number, which never changes (step 4 of Б9), its words, whether
/// it is done, and whether the person's words put it there («от вас»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepNow {
    pub n: u32,
    pub text: String,
    pub done: bool,
    #[serde(default)]
    pub yours: bool,
}

/// A work of the device as the moment shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkNow {
    /// Its id in the works.
    pub id: String,
    /// Its label as the face reads it: «р3».
    pub label: String,
    pub title: String,
    pub now: Now,
    /// Its executor can hold it and go on later where it was.
    pub holds: bool,
    /// Words can go into it.
    pub takes: bool,
    /// What it does now, in its language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The step it is at, from 1; none before its first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    /// Its plan, when it has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepNow>,
    /// Talked about on this device just now — within its channel's near window (layer 2 of
    /// docs/plans/continuous-talk-b9-fixes.md, the owner's rule of 20.12): a phrase that names no work means it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub near: bool,
    /// Seconds since this device last talked about it; none — it never did (a work of its own going on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ago: Option<u64>,
}

/// A device's moment: our voice, a turn thinking, a question open, its works.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    /// Our voice sounds there now.
    pub speaking: bool,
    /// A turn thinks there now.
    pub thinking: bool,
    /// A question of ours waits for its answer there: «да» is its answer, not a nod.
    pub asked: bool,
    pub works: Vec<WorkNow>,
}

/// What the moment makes of an intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Nothing about the works: the phrase goes where it went before (the window, the face).
    None,
    /// This act; on this work (its id) when the act is done to one.
    Do(Act, Option<String>),
    /// Several works fit: «какую?» (their ids); the act is done to the one named.
    Which(Act, Vec<String>),
}

impl Moment {
    /// Its works that are at one of these states.
    fn at(&self, states: &[Now]) -> Vec<&WorkNow> {
        self.works.iter().filter(|work| states.contains(&work.now)).collect()
    }

    /// The act on one work of these, or «какую?» of all of them; nothing — none.
    /// The act on the work of these a phrase naming none means, by `pick`.
    fn one_of(works: Vec<&WorkNow>, act: impl Fn(&WorkNow) -> Act) -> Choice {
        match pick(works, |work| work.near, |work| work.now == Now::Going, |work| work.ago) {
            Pick::None => Choice::None,
            Pick::Near(work) | Pick::Only(work) => Choice::Do(act(work), Some(work.id.clone())),
            Pick::Which(works) => Choice::Which(act(works[0]), works.iter().map(|work| work.id.clone()).collect()),
        }
    }

    /// The works an act can be done to now, as `can` counts them.
    pub fn fit(&self, act: Act) -> Vec<&WorkNow> {
        let going = [Now::Going, Now::Asking];
        let open = [Now::Going, Now::Asking, Now::Held, Now::Queued];
        self.works
            .iter()
            .filter(|work| match act {
                Act::Pause => going.contains(&work.now) && work.holds,
                Act::Add => going.contains(&work.now) && work.takes,
                Act::Correct => (going.contains(&work.now) || work.now == Now::Held) && work.takes,
                Act::Resume => work.now == Now::Held,
                Act::Insert => open.contains(&work.now) && !work.steps.is_empty() && work.takes,
                Act::Status | Act::Cancel => open.contains(&work.now),
                Act::Home | Act::New | Act::NotUs | Act::Nod | Act::Empty | Act::Quiet => false,
            })
            .collect()
    }

    /// The act an intent is now (steps 1 and 2 of Б9).
    /// - stop: over our voice it stops the voice only (`quiet`: audio stage 3, К7, a phrase said over the voice never
    ///   stops a work); one work going — `pause` where it can be held, else `cancel`; several — «какую?»; none going —
    ///   a turn of ours that thinks stops (`quiet`); else a held work talked about just now ends (`cancel`: a stop said
    ///   to a work held already ends it, never says its state again or goes on, fix 8 of the recheck of 21.12); else
    ///   nothing about the works: the face reads it (it may be the music's).
    /// - cancel: over our voice, as a stop; a work going, held or queued; none — our turn stops, else the face.
    /// - resume: a held one; over our voice, with none held, a nod («продолжай» — talk on); else the face (the music's
    ///   «продолжай» is the face's to read).
    /// - status: any work not ended; several — «какую?».
    /// - quiet: our voice or turn stops; with neither, the face's («Разговор» off, the music).
    /// - nod, empty: nothing done to a work. A nod while our question waits is its answer, not a nod.
    pub fn act_of(&self, intent: Intent) -> Choice {
        let going = || self.at(&[Now::Going, Now::Asking]);
        let open = || self.at(&[Now::Going, Now::Asking, Now::Held, Now::Queued]);
        match intent {
            Intent::Empty => Choice::Do(Act::Empty, None),
            Intent::Nod if self.asked => Choice::None,
            Intent::Nod => Choice::Do(Act::Nod, None),
            // «Замолчи» with nothing of ours sounding or thinking is the face's: «Разговор» off, the music's volume.
            Intent::Quiet if self.speaking || self.thinking => Choice::Do(Act::Quiet, None),
            Intent::Quiet => Choice::None,
            Intent::Stop | Intent::Cancel if self.speaking => Choice::Do(Act::Quiet, None),
            Intent::Stop => match Moment::one_of(going(), |work| if work.holds { Act::Pause } else { Act::Cancel }) {
                Choice::None if self.thinking => Choice::Do(Act::Quiet, None),
                Choice::None => {
                    let held = self.works.iter().filter(|work| work.now == Now::Held && work.near).collect();
                    Moment::one_of(held, |_| Act::Cancel)
                }
                choice => choice,
            },
            Intent::Cancel => match Moment::one_of(open(), |_| Act::Cancel) {
                Choice::None if self.thinking => Choice::Do(Act::Quiet, None),
                choice => choice,
            },
            // «Продолжай» with none held, over our voice or while our turn thinks: go on, a nod.
            Intent::Resume => match Moment::one_of(self.at(&[Now::Held]), |_| Act::Resume) {
                Choice::None if self.speaking || self.thinking => Choice::Do(Act::Nod, None),
                choice => choice,
            },
            Intent::Status => Moment::one_of(open(), |_| Act::Status),
        }
    }

    /// A work's label by its id.
    pub fn label(&self, id: &str) -> Option<&str> {
        self.works.iter().find(|work| work.id == id).map(|work| work.label.as_str())
    }

    /// A work by its label, as the small model names it: any case.
    pub fn by_label(&self, label: &str) -> Option<&WorkNow> {
        let label = label.trim().to_lowercase();
        self.works.iter().find(|work| work.label.to_lowercase() == label)
    }

    /// The acts that can be done now, in `Act::ALL`'s order.
    pub fn can(&self) -> Vec<Act> {
        let going = self.at(&[Now::Going, Now::Asking]);
        let held = self.at(&[Now::Held]);
        let open = self.at(&[Now::Going, Now::Asking, Now::Held, Now::Queued]);
        Act::ALL
            .into_iter()
            .filter(|act| match act {
                Act::Home | Act::New | Act::NotUs | Act::Nod | Act::Empty => true,
                Act::Quiet => self.speaking,
                Act::Status | Act::Cancel => !open.is_empty(),
                Act::Pause => going.iter().any(|work| work.holds),
                Act::Add => going.iter().any(|work| work.takes),
                Act::Correct => going.iter().chain(held.iter()).any(|work| work.takes),
                Act::Resume => !held.is_empty(),
                Act::Insert => open.iter().any(|work| !work.steps.is_empty() && work.takes),
            })
            .collect()
    }

    /// The moment as the small model and the face read it: short, in English, the works' own words as they are.
    pub fn picture(&self) -> String {
        let mut lines = Vec::new();
        let mut state = Vec::new();
        if self.speaking {
            state.push("our voice is speaking");
        }
        if self.thinking {
            state.push("a turn is thinking");
        }
        if self.asked {
            state.push("our question waits for an answer");
        }
        if !state.is_empty() {
            lines.push(format!("Now: {}.", state.join(", ")));
        }
        if self.works.is_empty() {
            lines.push("Works: none.".to_string());
        } else {
            lines.push("Works:".to_string());
            for work in &self.works {
                let mut line = format!("- [{}] «{}»: {}", work.label, work.title, work.now.as_str());
                // How long ago this device talked about it: the model tells a work held now from one of an hour ago.
                match work.ago {
                    _ if work.near => line.push_str(", talked about just now"),
                    Some(ago) => line.push_str(&format!(", talked about {} ago", ago_words(ago))),
                    None => {}
                }
                if let Some(step) = work.step {
                    line.push_str(&format!(", step {step}"));
                }
                if let Some(doing) = work.line.as_deref().filter(|doing| !doing.is_empty()) {
                    line.push_str(&format!(": {doing}"));
                }
                if !work.takes {
                    line.push_str(" (takes no words)");
                }
                lines.push(line);
                for step in &work.steps {
                    let mark = if step.done { "done" } else { "to do" };
                    let yours = if step.yours { ", from the person" } else { "" };
                    lines.push(format!("  {}. {} ({mark}{yours})", step.n, step.text));
                }
            }
        }
        let can: Vec<&str> = self.can().into_iter().map(Act::as_str).collect();
        lines.push(format!("Acts now: {}.", can.join(", ")));
        lines.join("\n")
    }
}

/// Which work of those an act fits a phrase that names none means (layer 2 of docs/plans/continuous-talk-b9-fixes.md,
/// the owner's rule of 20.12): the one talked about on the device just now, within its channel's near window, is meant;
/// of several talked about just now, the one being made now when only one of them is (the thing in work, as the focus
/// was before the windows: «на стол» right after «Сделай виджет: часы» is the clock's, not the draft that ended a moment
/// before); else the only one; several — the person is asked which: of those talked about just now when they are
/// several, else of all, the one talked about last first, `WHICH_MAX` at most. The one rule for every picker:
/// «Чутьё»'s acts, the face's tools, the reader, the open window, the screen.
pub fn pick<T>(
    works: Vec<T>,
    near: impl Fn(&T) -> bool,
    made_now: impl Fn(&T) -> bool,
    ago: impl Fn(&T) -> Option<u64>,
) -> Pick<T> {
    let (mut near, far): (Vec<T>, Vec<T>) = works.into_iter().partition(|work| near(work));
    if near.len() == 1 {
        return Pick::Near(near.remove(0));
    }
    let made: Vec<usize> = (0..near.len()).filter(|&at| made_now(&near[at])).collect();
    if let [at] = made.as_slice() {
        return Pick::Near(near.remove(*at));
    }
    let mut asked = if near.is_empty() { far } else { near };
    match asked.len() {
        0 => Pick::None,
        1 => Pick::Only(asked.remove(0)),
        _ => {
            asked.sort_by_key(|work| ago(work).unwrap_or(u64::MAX));
            asked.truncate(WHICH_MAX);
            Pick::Which(asked)
        }
    }
}

/// What `pick` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick<T> {
    /// Nothing fits.
    None,
    /// Talked about just now: acted on and named.
    Near(T),
    /// The only one that fits, talked about longer ago: acted on and named too.
    Only(T),
    /// Several: the person is asked which.
    Which(Vec<T>),
}

impl<T> Pick<T> {
    /// The same answer about other things: each work turned into `f`'s.
    pub fn map<U>(self, f: impl Fn(T) -> U) -> Pick<U> {
        match self {
            Pick::None => Pick::None,
            Pick::Near(work) => Pick::Near(f(work)),
            Pick::Only(work) => Pick::Only(f(work)),
            Pick::Which(works) => Pick::Which(works.into_iter().map(f).collect()),
        }
    }

    /// The one meant, near or the only one.
    pub fn one(self) -> Option<T> {
        match self {
            Pick::Near(work) | Pick::Only(work) => Some(work),
            Pick::None | Pick::Which(_) => None,
        }
    }
}

/// A time ago in plain English for the picture: «40 s», «12 min», «2 h».
fn ago_words(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min", seconds / 60),
        _ => format!("{} h", seconds / 3600),
    }
}

/// The question `act` (step 2 of Б9): the phrase, its language, the moment with its picture, the menu — the acts that
/// can be done now (`Moment::can`) —, and whether it was typed. Voice and typed messages ask it alike; typed words are
/// no sound, so nothing typed is let go as one.
pub fn question(text: &str, lang: Option<&str>, moment: &Moment, typed: bool) -> Question {
    let mut question = Question::new(Kind::Act, text);
    question.lang = lang.map(str::to_string);
    question.options = moment.can().into_iter().map(|act| act.as_str().to_string()).collect();
    question.state.data = json!({ "moment": moment, "picture": moment.picture(), "typed": typed });
    question
}

/// The moment a question `act` was asked with; none given — an empty one.
pub fn moment_of(question: &Question) -> Moment {
    question.state.data.get("moment").and_then(|moment| serde_json::from_value(moment.clone()).ok()).unwrap_or_default()
}

/// The question was typed.
pub fn typed(question: &Question) -> bool {
    question.state.data.get("typed").and_then(Value::as_bool) == Some(true)
}

/// The words' answer to `act`: the intent of the whole phrase, made an act by the moment. Done to one work — the pick
/// and the work's label in `to`; several works fit — no pick, the act's lean and their labels in `which` (the face
/// asks «какую?»); no reflex holds the phrase — no pick (the model or the face reads it), except «потом открой почту»
/// while a work goes: a new task after it, its words in `rest`.
pub(super) fn by_words(question: &Question) -> Answer {
    let text = &question.text;
    let moment = moment_of(question);
    let typed = typed(question);
    let sets = WordsStep::and_letters(question.lang.as_deref(), text);
    // Typed words are not misheard: nothing typed is a sound or a nod. Asked with a question mark while nothing of ours
    // sounds or thinks («Хорошо?», «Fine?»), it is asked of us: the face's, not a nod.
    let asks = !moment.speaking && !moment.thinking && text.trim_end().ends_with(['?', '？', '؟']);
    let intent = sets
        .iter()
        .find_map(|words| intent(words, text))
        .filter(|intent| !((typed || asks) && matches!(intent, Intent::Empty | Intent::Nod)));
    let sure = |act: Act, detail: Option<Value>| Answer {
        pick: Some(act.as_str().to_string()),
        p: vec![(act.as_str().to_string(), 1.0)],
        detail,
        ..Answer::default()
    };
    match intent.map(|intent| moment.act_of(intent)) {
        Some(Choice::Do(act, work)) => {
            let to = work.as_deref().and_then(|id| moment.label(id)).map(|label| json!({ "to": label }));
            sure(act, to)
        }
        Some(Choice::Which(act, ids)) => {
            let labels: Vec<&str> = ids.iter().filter_map(|id| moment.label(id)).collect();
            Answer {
                p: vec![(act.as_str().to_string(), WHICH_LEAN)],
                detail: Some(json!({ "which": labels })),
                ..Answer::default()
            }
        }
        Some(Choice::None) => Answer::default(),
        None => {
            let going = moment.works.iter().any(|work| work.now.going());
            match sets.iter().find_map(|words| words.after_next(text)).filter(|_| going) {
                Some(rest) => sure(Act::New, Some(json!({ "rest": rest }))),
                None => Answer::default(),
            }
        }
    }
}

/// What an answer of `act` says against the moment it was asked with. A pick done to a work names it in `to`, by its
/// label: none named or none known and one work fits — that one; several — «какую?». No pick: «какую?» when the words
/// knew the act (`which`), else nothing about the works.
pub fn read(answer: &Answer, moment: &Moment) -> Choice {
    let detail = answer.detail.as_ref();
    let ids = |labels: &[Value]| -> Vec<String> {
        labels
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|label| moment.by_label(label))
            .map(|work| work.id.clone())
            .collect()
    };
    let Some(act) = answer.pick.as_deref().and_then(Act::parse) else {
        let which = detail.and_then(|detail| detail.get("which")).and_then(Value::as_array);
        return match (answer.lean().and_then(Act::parse), which.map(|labels| ids(labels))) {
            (Some(act), Some(ids)) if !ids.is_empty() => Choice::Which(act, ids),
            _ => Choice::None,
        };
    };
    if !act.on_work() {
        return Choice::Do(act, None);
    }
    let to = detail.and_then(|detail| detail.get("to")).and_then(Value::as_str);
    if let Some(work) = to.and_then(|label| moment.by_label(label)) {
        return Choice::Do(act, Some(work.id.clone()));
    }
    // None named: the works the act fits, by the focus (layer 2 of docs/plans/continuous-talk-b9-fixes.md); none fits
    // — any of the moment's, as before.
    let fit = moment.fit(act);
    let works = if fit.is_empty() { moment.works.iter().collect() } else { fit };
    Moment::one_of(works, |_| act)
}

/// The words of a new task after the one that goes («потом открой почту» → «открой почту»), when the answer has them.
pub fn rest(answer: &Answer) -> Option<String> {
    answer.detail.as_ref()?.get("rest")?.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(id: &str, now: Now) -> WorkNow {
        WorkNow {
            id: id.into(),
            label: format!("р{id}"),
            title: format!("Работа {id}"),
            now,
            holds: true,
            takes: true,
            line: None,
            step: None,
            steps: Vec::new(),
            near: false,
            ago: None,
        }
    }

    fn moment(works: Vec<WorkNow>) -> Moment {
        Moment { works, ..Moment::default() }
    }

    /// The words of both built-in languages give the same intents: behaviour does not change with the language.
    #[test]
    fn the_words_give_intents_alike_in_every_language() {
        let ru = super::super::words::of("ru");
        let en = super::super::words::of("en");
        for (ru_text, en_text, want) in [
            ("стоп", "stop", Some(Intent::Stop)),
            ("ээ, хватит", "uh, enough", Some(Intent::Stop)),
            ("отмени", "cancel it", Some(Intent::Cancel)),
            ("стоп, отмени задачу", "stop, cancel the task", Some(Intent::Cancel)),
            ("продолжай", "go on", Some(Intent::Resume)),
            ("да, продолжай", "yeah, keep going", Some(Intent::Resume)),
            ("замолчи", "be quiet", Some(Intent::Quiet)),
            ("стоп, помолчи", "stop, stop talking", Some(Intent::Quiet)),
            ("как там?", "how is it going?", Some(Intent::Status)),
            ("угу", "uh huh", Some(Intent::Nod)),
            ("э-э", "um", Some(Intent::Empty)),
            ("", "", Some(Intent::Empty)),
            ("открой почту", "open my mail", None),
            ("продолжай искать билеты в Пхукет", "keep looking for flights to Phuket", None),
        ] {
            assert_eq!(intent(ru, ru_text), want, "ru: {ru_text}");
            assert_eq!(intent(en, en_text), want, "en: {en_text}");
        }
    }

    /// Check 83 of docs/plans/touch-checks.md: Ukrainian holds, goes on and cancels as the built-in languages do.
    #[test]
    fn the_command_words_of_check_83_work_in_ukrainian() {
        let uk = Words::read(include_str!("../../../../gateway/locales/sense/uk.json")).unwrap();
        for (text, want) in [("стоп", Intent::Stop), ("продовжуй", Intent::Resume), ("скасуй", Intent::Cancel)]
        {
            assert_eq!(intent(&uk, text), Some(want), "{text}");
        }
    }

    #[test]
    fn a_stop_holds_one_work_and_ends_one_that_cannot_hold() {
        let one = moment(vec![work("1", Now::Going)]);
        assert_eq!(one.act_of(Intent::Stop), Choice::Do(Act::Pause, Some("1".into())));
        let stiff = moment(vec![WorkNow { holds: false, ..work("1", Now::Going) }]);
        assert_eq!(stiff.act_of(Intent::Stop), Choice::Do(Act::Cancel, Some("1".into())));
        let asking = moment(vec![work("1", Now::Asking)]);
        assert_eq!(asking.act_of(Intent::Stop), Choice::Do(Act::Pause, Some("1".into())));
    }

    #[test]
    fn a_stop_with_several_works_asks_which() {
        let two = moment(vec![work("1", Now::Going), work("2", Now::Going), work("3", Now::Held)]);
        assert_eq!(two.act_of(Intent::Stop), Choice::Which(Act::Pause, vec!["1".into(), "2".into()]));
        assert_eq!(two.act_of(Intent::Resume), Choice::Do(Act::Resume, Some("3".into())));
        assert_eq!(two.act_of(Intent::Cancel), Choice::Which(Act::Cancel, vec!["1".into(), "2".into(), "3".into()]));
    }

    /// The focus (layer 2 of docs/plans/continuous-talk-b9-fixes.md, the owner's rule of 20.12): the work talked about
    /// just now is meant, of several the one being made now when only one is; talked about longer ago, the person is
    /// asked, three at most, the one talked about last first.
    #[test]
    fn the_work_talked_about_just_now_is_meant_and_older_ones_are_asked_about() {
        let near = |id: &str, ago: u64| WorkNow { near: true, ago: Some(ago), ..work(id, Now::Going) };
        let far = |id: &str, ago: u64| WorkNow { ago: Some(ago), ..work(id, Now::Going) };
        let one_near = moment(vec![far("1", 60), near("2", 10), far("3", 300)]);
        assert_eq!(one_near.act_of(Intent::Stop), Choice::Do(Act::Pause, Some("2".into())), "talked about 10 s ago");
        assert_eq!(one_near.act_of(Intent::Status), Choice::Do(Act::Status, Some("2".into())));
        let none_near = moment(vec![far("1", 600), far("2", 60), far("3", 300), far("4", 1200)]);
        assert_eq!(
            none_near.act_of(Intent::Stop),
            Choice::Which(Act::Pause, vec!["2".into(), "3".into(), "1".into()]),
            "three at most, the one talked about last first"
        );
        let two_near = moment(vec![near("1", 20), far("2", 60), near("3", 5)]);
        assert_eq!(two_near.act_of(Intent::Stop), Choice::Which(Act::Pause, vec!["3".into(), "1".into()]));
        // Of two talked about just now, the one being made now; one waiting for the person's answer is not.
        let one_made = moment(vec![near("1", 20), WorkNow { near: true, ago: Some(5), ..work("2", Now::Asking) }]);
        assert_eq!(one_made.act_of(Intent::Status), Choice::Do(Act::Status, Some("1".into())));
        // Only the works an act fits count: a held work talked about just now is meant by «как там» and «продолжай»,
        // never by a stop.
        let held = moment(vec![far("1", 60), WorkNow { near: true, ago: Some(5), ..work("2", Now::Held) }]);
        assert_eq!(
            held.act_of(Intent::Stop),
            Choice::Do(Act::Pause, Some("1".into())),
            "a stop fits the going one only"
        );
        assert_eq!(held.act_of(Intent::Status), Choice::Do(Act::Status, Some("2".into())));
        assert_eq!(held.act_of(Intent::Resume), Choice::Do(Act::Resume, Some("2".into())));
        assert_eq!(pick(Vec::<u8>::new(), |_| false, |_| false, |_| None), Pick::None);
        assert_eq!(pick(vec![7u8], |_| false, |_| false, |_| None), Pick::Only(7));
    }

    /// The small model sees how long ago each work was talked about: a work held now is told from one of an hour ago.
    #[test]
    fn the_picture_says_when_each_work_was_talked_about() {
        let picture = moment(vec![
            WorkNow { near: true, ago: Some(8), ..work("1", Now::Going) },
            WorkNow { ago: Some(12 * 60), ..work("2", Now::Held) },
            work("3", Now::Queued),
        ])
        .picture();
        assert!(picture.contains("- [р1] «Работа 1»: going, talked about just now"), "{picture}");
        assert!(picture.contains("- [р2] «Работа 2»: held, talked about 12 min ago"), "{picture}");
        assert!(picture.contains("- [р3] «Работа 3»: queued") && !picture.contains("queued, talked"), "{picture}");
    }

    #[test]
    fn a_stop_over_our_voice_stops_the_voice_and_with_nothing_going_is_the_face_s() {
        let voice = Moment { speaking: true, ..moment(vec![work("1", Now::Going)]) };
        assert_eq!(voice.act_of(Intent::Stop), Choice::Do(Act::Quiet, None), "К7: never a work over the voice");
        assert_eq!(voice.act_of(Intent::Cancel), Choice::Do(Act::Quiet, None));
        assert_eq!(voice.act_of(Intent::Resume), Choice::Do(Act::Nod, None), "«продолжай» over the voice: talk on");
        let thinking = Moment { thinking: true, ..moment(Vec::new()) };
        assert_eq!(thinking.act_of(Intent::Stop), Choice::Do(Act::Quiet, None), "a turn that thinks stops");
        assert_eq!(thinking.act_of(Intent::Cancel), Choice::Do(Act::Quiet, None));
        let held = moment(vec![work("1", Now::Held)]);
        assert_eq!(held.act_of(Intent::Stop), Choice::None, "nothing going: it may be the music's, the face reads it");
        // Fix 8 of the recheck of 21.12: «Стоп» held the screen work, «Останови» said its state again. A stop said to
        // a work held just now ends it; one held longer ago is not woken by a stop that may be the music's.
        let held_now = moment(vec![WorkNow { near: true, ago: Some(6), ..work("1", Now::Held) }]);
        assert_eq!(held_now.act_of(Intent::Stop), Choice::Do(Act::Cancel, Some("1".into())));
        let thinking_held = Moment { thinking: true, ..held_now.clone() };
        assert_eq!(thinking_held.act_of(Intent::Stop), Choice::Do(Act::Quiet, None), "our turn first");
        assert_eq!(held.act_of(Intent::Status), Choice::Do(Act::Status, Some("1".into())));
        assert_eq!(held.act_of(Intent::Resume), Choice::Do(Act::Resume, Some("1".into())));
        let going = moment(vec![work("1", Now::Going)]);
        assert_eq!(going.act_of(Intent::Resume), Choice::None, "nothing held: the music's «продолжай» is the face's");
        assert_eq!(moment(Vec::new()).act_of(Intent::Stop), Choice::None);
        assert_eq!(moment(Vec::new()).act_of(Intent::Resume), Choice::None);
    }

    #[test]
    fn a_nod_while_our_question_waits_is_its_answer() {
        let asked = Moment { asked: true, ..moment(vec![work("1", Now::Going)]) };
        assert_eq!(asked.act_of(Intent::Nod), Choice::None);
        assert_eq!(moment(Vec::new()).act_of(Intent::Nod), Choice::Do(Act::Nod, None));
    }

    #[test]
    fn the_acts_that_can_be_done_follow_the_works() {
        assert_eq!(moment(Vec::new()).can(), [Act::Home, Act::NotUs, Act::Nod, Act::New, Act::Empty]);
        let going = moment(vec![work("1", Now::Going)]);
        let can = going.can();
        for act in [Act::Status, Act::Add, Act::Correct, Act::Pause, Act::Cancel] {
            assert!(can.contains(&act), "{act:?}");
        }
        assert!(!can.contains(&Act::Resume) && !can.contains(&Act::Quiet));
        let held = moment(vec![work("1", Now::Held)]);
        assert!(held.can().contains(&Act::Resume) && !held.can().contains(&Act::Pause));
    }

    #[test]
    fn the_picture_names_the_works_their_steps_and_the_acts() {
        let mut going = work("3", Now::Going);
        going.step = Some(3);
        going.line = Some("Открываю письмо".into());
        going.steps = vec![
            StepNow { n: 1, text: "Найти письмо".into(), done: true, yours: false },
            StepNow { n: 2, text: "Приложить файл".into(), done: false, yours: true },
        ];
        let picture = Moment { speaking: true, ..moment(vec![going, work("4", Now::Held)]) }.picture();
        assert!(picture.contains("our voice is speaking"), "{picture}");
        assert!(picture.contains("- [р3] «Работа 3»: going, step 3: Открываю письмо"), "{picture}");
        assert!(picture.contains("2. Приложить файл (to do, from the person)"), "{picture}");
        assert!(picture.contains("- [р4] «Работа 4»: held"), "{picture}");
        assert!(
            picture.contains("Acts now: home, status, add, insert, correct, pause, resume, quiet, cancel"),
            "{picture}"
        );
    }

    #[test]
    fn every_act_reads_back_from_its_name() {
        for act in Act::ALL {
            assert_eq!(Act::parse(act.as_str()), Some(act));
        }
        assert_eq!(Act::parse("stop"), None);
    }
}
