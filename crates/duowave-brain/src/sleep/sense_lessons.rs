//! «Чутьё учится», a part of the sleep (stage 7 of docs/plans/agent-first-decisions.md). At night it reads the event
//! log for what people did after «Чутьё» and the open window decided, and finds from it, by plain rules and with no
//! model:
//!
//! - **Examples**, «phrase → the right address», one per correction, only this home's. For «Чутьё»: a new task, goes
//!   on with the work it names, or `self`; for the window: take. A correction is a work begun by «Чутьё» and stopped
//!   or taken back within a minute (`self` was right), its words moved to another address soon after (`pick.moved`),
//!   a phrase it left to the face that the face gave away itself or the person asked an agent for again within a
//!   minute (a new task was right), a phrase the window dropped as noise and the person said again with the wake
//!   word, the button or in text within a minute (taking it was right). At most 8 for «Чутьё» and 6 for the window,
//!   the newest kept, each phrase cut to 120 characters. They go into «Чутьё»'s context as `examples` (first.rs) and
//!   into the window reader's instructions (talk/reader.rs), about 600 characters each at most.
//! - **Threshold moves**: `AGENT_SURE` (first.rs), and each language's thresholds of the small model and the seat
//!   (duowave-sense models.rs), within bounds set here, at most 0.05 a night, and only with 20 relevant decisions
//!   since the threshold's last move. The rule: wrong picks above the threshold raise it; corrected «self» answers
//!   just under it lower it (`count`, `moves`).
//!
//! What it finds waits in «Настройки → Чутьё» for «Принять» or «Отклонить»; nothing is used before that. With
//! «Применять самой» on, the night applies it at once, and «Убрать» takes it away. Everything carries the night's id:
//! «Откатить ночь» takes the night's findings away and its events are read again by the next night. Switched off,
//! nothing of it is used: «Чутьё» asks as the code says.
//!
//! Its switch is `sleep_sense_lessons` (off by default), where it stopped reading `sleep_sense_lessons_mark`, what it
//! found and what is in use `sense_lessons`, «Применять самой» `sense_lessons_apply` — the part's working state. What
//! happened to each finding is the event log's: `sense.lesson` and `sense.lesson.review`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::events::Actor;
use crate::core::identity::principal::Principal;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::course::{self, kinds, Event, Filter, How, Stored};
use crate::platform::http::ApiError;
use crate::sense::{models, By};
use crate::settings::SettingsService;
use crate::sleep::{Night, PartReport, PartState, SleepPart};
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

// ───────── Settings ─────────

/// The part's switch: off until a person turns it on (the sleep's settings, or «Настройки → Чутьё»).
pub const SENSE_LESSONS: SettingDefinition<bool> = SettingDefinition {
    key: "sleep_sense_lessons",
    scope: SettingScope::Global,
    description: "Чутьё учится: ночью искать в журнале событий, где люди поправили «Чутьё» и окно",
    sensitive: false,
    parse: |value| value.as_bool(),
};

/// Where the nights stopped reading the event log, and what they counted since each threshold's last move.
pub const SENSE_LESSONS_MARK: SettingDefinition<Mark> = SettingDefinition {
    key: "sleep_sense_lessons_mark",
    scope: SettingScope::Global,
    description: "Чутьё учится: докуда прочитан журнал событий и что насчитано с последнего сдвига порогов",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// «Применять самой»: the night applies what it found, with no «Принять». Off by default.
pub const SENSE_APPLY: SettingDefinition<bool> = SettingDefinition {
    key: "sense_lessons_apply",
    scope: SettingScope::Global,
    description: "Чутьё учится: применять найденное ночью самой, без «Принять»",
    sensitive: false,
    parse: |value| value.as_bool(),
};

/// What the nights found: the examples and the threshold moves, waiting or applied.
pub const SENSE_FOUND: SettingDefinition<Lessons> = SettingDefinition {
    key: "sense_lessons",
    scope: SettingScope::Global,
    description: "Чутьё учится: примеры и сдвиги порогов — предложенные и применённые",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

// ───────── The rules' numbers ─────────

/// Examples for «Чутьё» kept, waiting and applied each.
pub const SENSE_EXAMPLES: usize = 8;
/// Examples for the window kept, waiting and applied each.
pub const WINDOW_EXAMPLES: usize = 6;
/// An example's phrase, in characters.
pub const SAID_CHARS: usize = 120;
/// What the examples may take of a question, in characters: «Чутьё» runs on every phrase, with a 4 s cap.
pub const PROMPT_CHARS: usize = 600;
/// What one correction more on one side moves a threshold.
pub const STEP: f32 = 0.01;
/// What a threshold moves in a night at most.
pub const STEP_MAX: f32 = 0.05;
/// The relevant decisions a threshold needs since its last move.
pub const EVIDENCE: u32 = 20;
/// Corrections on one side more than on the other, at least, for a move.
pub const LEAD: u32 = 2;
/// «Just under» a threshold, and «relevant» to it: this far below it, or above.
pub const NEAR: f32 = 0.10;
/// A pick undone this soon after was wrong.
pub const UNDONE_MS: u64 = 60_000;
/// A «self» corrected this soon after was wrong.
pub const CORRECTED_MS: u64 = 60_000;
/// The same words said again this soon after the window dropped them were said to the home.
pub const AGAIN_MS: u64 = 60_000;
/// «Передать агенту» stands under a quick answer this long: a tap on it names the very phrase.
const TAPPED_MS: u64 = 24 * 3_600_000;
/// A pick of «Чутьё» follows its answer this soon.
const HANDED_MS: u64 = 30_000;
/// What the night leaves to the next one: decisions this fresh may still be corrected.
const SETTLE_MS: u64 = 5 * 60_000;
/// Events a night reads at most: the rest waits for the next one.
const EVENTS: usize = 5_000;
/// A night reads this far back at most: the first one, or one after the part was off for long.
const BACK_DAYS: u64 = 7;
/// The page's numbers are of this many days.
const WEEK_DAYS: u64 = 7;

/// Where a night's reading starts at the earliest, ms.
fn back() -> u64 {
    now_ms().saturating_sub(BACK_DAYS * 24 * 3_600_000)
}

/// `AGENT_SURE`'s key, and its bounds.
pub const AGENT: &str = "agent";
pub const AGENT_BOUNDS: (f32, f32) = (0.75, 0.95);
/// The small model's thresholds' bounds (`small:<lang>`).
pub const SMALL_BOUNDS: (f32, f32) = (0.7, 0.95);
/// The seat's thresholds' bounds (`seat:<lang>`).
pub const SEAT_BOUNDS: (f32, f32) = (0.4, 0.8);

/// The kinds a night reads: the decisions, what came after them (a work's stop, and the handoff that stopped it), and
/// the phrases that tie a drop to the same words said again.
const KINDS: [&str; 9] = [
    kinds::SENSE,
    kinds::PICK,
    kinds::PICK_MOVED,
    kinds::ROUTE,
    kinds::WORK_STATE,
    kinds::WORK_END,
    kinds::HANDOFF,
    kinds::WINDOW_DROPPED,
    kinds::PHRASE,
];

/// One writer of `sense_lessons` at a time: the night, and a person on the page.
static WRITING: Mutex<()> = Mutex::new(());

// ───────── What is kept ─────────

/// The last event a night read and the one before it, and what the nights counted toward each threshold since its
/// last move, now and before the last night: a rolled back night is read again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    /// The event log's row id.
    pub after: i64,
    /// The night that moved it.
    pub run: Option<String>,
    pub before: i64,
    pub counts: BTreeMap<String, Count>,
    pub counts_before: BTreeMap<String, Count>,
}

/// What was counted toward a threshold's move: the relevant decisions, the wrong picks above it, the corrected «self»
/// answers just under it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Count {
    pub decisions: u32,
    pub wrong: u32,
    pub missed: u32,
}

/// Whose an example is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// «Чутьё»'s question `agent`.
    Sense,
    /// The open window's reader.
    Window,
}

/// Where a finding is: waiting for a person, or in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Proposed,
    Applied,
}

/// A phrase of this home and its right address, as a correction showed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub id: String,
    pub part: Part,
    /// The phrase, cut to `SAID_CHARS`.
    pub said: String,
    /// For «Чутьё»: `self`, `new` (a new task), `work` (goes on with the work it names); for the window: `take`.
    pub right: String,
    /// What showed it: `undone`, `moved`, `gave_away`, `asked_agent`, `again`.
    pub why: String,
    /// When the phrase was said, ms.
    pub at: u64,
    pub night: String,
    pub state: State,
}

/// A threshold's move: its key, the step, and what it was counted from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub id: String,
    /// `agent`, `small:<lang>`, `seat:<lang>`.
    pub key: String,
    /// Up or down; what is in use is the code's value with every applied step, each kept in the bounds.
    #[serde(serialize_with = "hundredths")]
    pub step: f32,
    /// The value in use when it was found, and the one it made.
    #[serde(serialize_with = "hundredths")]
    pub from: f32,
    #[serde(serialize_with = "hundredths")]
    pub to: f32,
    pub wrong: u32,
    pub missed: u32,
    pub decisions: u32,
    pub night: String,
    pub state: State,
}

/// What the nights found and what is in use.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lessons {
    pub examples: Vec<Example>,
    pub moves: Vec<Move>,
    /// The thresholds whose value with no move is not the code's, by their keys (`SenseModels::bases`): a decision
    /// model's bar comes from its own check (docs/plans/sense-decision-models.md, stage А4). Read with the lessons,
    /// never kept with them.
    #[serde(skip)]
    pub bases: BTreeMap<String, f32>,
}

/// A threshold's key for a step and a language: `small:ru`, `seat:ru`. The words have none.
pub fn step_key(by: By, lang: &str) -> Option<String> {
    match by {
        By::Small => Some(format!("small:{lang}")),
        By::Model => Some(format!("seat:{lang}")),
        By::Words => None,
    }
}

/// A key's value in the code and its bounds.
pub fn code_of(key: &str) -> Option<(f32, (f32, f32))> {
    if key == AGENT {
        return Some((crate::first::AGENT_SURE, AGENT_BOUNDS));
    }
    match key.split_once(':')? {
        ("small", lang) => Some((models::threshold(By::Small, lang), SMALL_BOUNDS)),
        ("seat", lang) => Some((models::threshold(By::Model, lang), SEAT_BOUNDS)),
        _ => None,
    }
}

fn within(value: f32, (low, high): (f32, f32)) -> f32 {
    ((value.clamp(low, high)) * 100.0).round() / 100.0
}

/// A threshold's number as people read it, to the hundredth: 0.85, not 0.8500000238418579.
pub fn two(value: f32) -> f64 {
    (f64::from(value) * 100.0).round() / 100.0
}

fn hundredths<S: serde::Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(two(*value))
}

impl Lessons {
    /// A key's value with no move and its bounds: the code's, or for a threshold with a base of its own that base,
    /// which no move takes it under.
    pub fn base(&self, key: &str) -> Option<(f32, (f32, f32))> {
        let (code, (low, high)) = code_of(key)?;
        Some(match self.bases.get(key) {
            Some(base) => (*base, (low.max(*base), high.max(*base))),
            None => (code, (low, high)),
        })
    }

    /// A threshold as the applied moves make it: its base value with each applied step, in order, kept in the
    /// bounds. None: no move of it is applied.
    pub fn tuned(&self, key: &str) -> Option<f32> {
        let (base, bounds) = self.base(key)?;
        let mut applied = self.moves.iter().filter(|one| one.key == key && one.state == State::Applied).peekable();
        applied.peek()?;
        Some(applied.fold(base, |value, one| within(value + one.step, bounds)))
    }

    /// A threshold in use if the part is on: tuned, else its base.
    pub fn value(&self, key: &str) -> f32 {
        self.tuned(key).or_else(|| self.base(key).map(|(base, _)| base)).unwrap_or(1.0)
    }

    /// A move of the key waits for a person.
    fn waits(&self, key: &str) -> bool {
        self.moves.iter().any(|one| one.key == key && one.state == State::Proposed)
    }

    /// The examples past the limits, the oldest of each part and state: taken out, and given back.
    fn trim(&mut self) -> Vec<Example> {
        let mut kept: Vec<Example> = Vec::new();
        let mut dropped = Vec::new();
        let mut examples = std::mem::take(&mut self.examples);
        examples.sort_by_key(|example| std::cmp::Reverse(example.at));
        for example in examples {
            let limit = if example.part == Part::Sense { SENSE_EXAMPLES } else { WINDOW_EXAMPLES };
            let same = kept.iter().filter(|one| one.part == example.part && one.state == example.state).count();
            if same < limit {
                kept.push(example);
            } else {
                dropped.push(example);
            }
        }
        kept.sort_by_key(|example| example.at);
        self.examples = kept;
        dropped
    }
}

// ───────── In use ─────────

fn on(settings: &SettingsService) -> bool {
    settings.get(&SENSE_LESSONS, None).unwrap_or(false)
}

fn found(settings: &SettingsService) -> Lessons {
    let mut lessons: Lessons = settings.get(&SENSE_FOUND, None).unwrap_or_default();
    lessons.bases = crate::dialog::sense_models::SenseModels::of(settings).bases();
    lessons
}

/// What is in use: what the nights found, while the part is on.
fn in_use(settings: &SettingsService) -> Option<Lessons> {
    on(settings).then(|| found(settings))
}

/// The bar of «Чутьё»'s `agent`: the tuned one while the part is on and a move of it is applied, else the code's
/// `AGENT_SURE`. Read at each question.
pub fn agent_sure(settings: &SettingsService) -> f32 {
    in_use(settings).and_then(|lessons| lessons.tuned(AGENT)).unwrap_or(crate::first::AGENT_SURE)
}

/// A model step's threshold for a language: the tuned one while the part is on and a move of it is applied, else its
/// base — the code's, or the one a decision model's check set (`Lessons::base`). Read at each question.
pub fn bar(settings: &SettingsService, by: By, lang: &str) -> f32 {
    let Some(key) = step_key(by, lang) else { return models::threshold(by, lang) };
    let lessons = found(settings);
    let tuned = on(settings).then(|| lessons.tuned(&key)).flatten();
    tuned.or_else(|| lessons.base(&key).map(|(base, _)| base)).unwrap_or_else(|| models::threshold(by, lang))
}

/// The small step's model changed (docs/plans/sense-decision-models.md, stage А4): what the nights learned of the model
/// before is not this one's. Its moves — applied and waiting — and its counts go; the examples and the other steps'
/// thresholds stay. How many moves went.
pub fn forget_small(settings: &SettingsService) -> usize {
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let small = |key: &str| key.starts_with("small:");
    let mut lessons = found(settings);
    let before = lessons.moves.len();
    lessons.moves.retain(|one| !small(&one.key));
    let gone = before - lessons.moves.len();
    let mut mark: Mark = settings.get(&SENSE_LESSONS_MARK, None).unwrap_or_default();
    let counted = mark.counts.keys().chain(mark.counts_before.keys()).any(|key| small(key));
    mark.counts.retain(|key, _| !small(key));
    mark.counts_before.retain(|key, _| !small(key));
    let mut kept = Ok(());
    if gone > 0 {
        kept = settings.set(&SENSE_FOUND, &lessons, None);
    }
    if counted {
        kept = kept.and_then(|_| settings.set(&SENSE_LESSONS_MARK, &mark, None));
    }
    if let Err(error) = kept {
        tracing::warn!(target: "sleep", "the small step's thresholds were not put back: {}", error.message);
    }
    gone
}

/// The applied examples of a part while the part is on, the newest first.
fn applied(settings: &SettingsService, part: Part) -> Vec<Example> {
    let Some(lessons) = in_use(settings) else { return Vec::new() };
    let mut examples: Vec<Example> = lessons
        .examples
        .into_iter()
        .filter(|example| example.part == part && example.state == State::Applied)
        .collect();
    examples.sort_by_key(|example| std::cmp::Reverse(example.at));
    examples
}

/// The right answer as «Чутьё» answers: its pick, and the address of `agent`.
fn sense_right(right: &str) -> &'static str {
    match right {
        "new" => "agent, to: new",
        "work" => "agent, to: the work it goes on with",
        _ => "self",
    }
}

/// «Чутьё»'s `examples` (first.rs, `context`): the applied ones, the newest first, as many as fit `PROMPT_CHARS`.
/// None while the part is off or nothing is applied.
pub fn sense_examples(settings: &SettingsService) -> Vec<Value> {
    let mut size = 2;
    let mut examples = Vec::new();
    for example in applied(settings, Part::Sense).into_iter().take(SENSE_EXAMPLES) {
        let one = json!({ "said": example.said, "right": sense_right(&example.right) });
        let length = one.to_string().chars().count() + 1;
        if size + length > PROMPT_CHARS {
            break;
        }
        size += length;
        examples.push(one);
    }
    examples
}

/// The window reader's examples, a part of its instructions (talk/reader.rs): the applied ones, the newest first, as
/// many as fit `PROMPT_CHARS`. None while the part is off or nothing is applied. They are all «take»: a phrase the
/// window took and should not have leaves nothing in the record to learn from.
pub fn window_examples(settings: &SettingsService) -> Option<String> {
    const HEAD: &str = "\nPhrases of this home read as noise in the window before, that the person then said again \
                        with the wake word: read ones like them as said to the home.";
    let mut text = HEAD.to_string();
    let mut any = false;
    for example in applied(settings, Part::Window).into_iter().take(WINDOW_EXAMPLES) {
        let line = format!("\n- «{}»", example.said);
        if text.chars().count() + line.chars().count() > PROMPT_CHARS {
            break;
        }
        text.push_str(&line);
        any = true;
    }
    any.then_some(text)
}

// ───────── Reading the record ─────────

/// A phrase as the record's events are matched by it: its plain words, the first 100 characters.
fn key_of(text: &str) -> String {
    crate::thinking::words::plain(text).chars().take(100).collect()
}

/// The household's language, for an answer written before its event said its own.
fn home_lang() -> String {
    crate::locale::text::household_now()
        .as_deref()
        .and_then(crate::locale::normalize)
        .unwrap_or_else(|| crate::locale::SOURCE.to_string())
}

/// What the person did after «Чутьё» answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// Nothing that says it was wrong.
    Fine,
    /// The work it began was stopped or taken back within a minute: `self` was right.
    Undone,
    /// Its words were moved to another address soon after: a new task, or a work.
    Moved { to_new: bool },
    /// Left to the face, the face gave the task away itself within a minute.
    GaveAway,
    /// Left to the face, the person asked an agent for it within a minute (named the agent).
    AskedAgent,
    /// Answered by the face inside a task, the person gave the very words to the task's agent («Передать агенту»).
    Given,
}

impl After {
    /// A pick that went somewhere and was undone or moved.
    fn undone(self) -> bool {
        matches!(self, After::Undone | After::Moved { .. })
    }

    /// A «self» the person corrected.
    fn corrected(self) -> bool {
        matches!(self, After::GaveAway | After::AskedAgent | After::Given)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            After::Fine => "fine",
            After::Undone => "undone",
            After::Moved { .. } => "moved",
            After::GaveAway => "gave_away",
            After::AskedAgent | After::Given => "asked_agent",
        }
    }
}

/// «Чутьё»'s answer to `agent` on a phrase, and what came of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub id: i64,
    pub at: u64,
    pub text: String,
    pub device: String,
    pub lang: String,
    /// The step that answered: `small` or `model` (the seat).
    pub by: String,
    /// The pick that stood; none when no step was sure enough.
    pub pick: Option<String>,
    /// The option the numbers favour: the pick, else the top one.
    pub lean: Option<String>,
    pub p: f32,
    /// «Чутьё» sent the phrase somewhere (its `pick`): a new task or a work.
    pub handed: bool,
    pub after: After,
}

/// A phrase the open window dropped, and whether it was said again.
#[derive(Debug, Clone, PartialEq)]
pub struct Dropped {
    pub id: i64,
    pub at: u64,
    pub device: String,
    pub text: String,
    /// `noise` (the reader), `unread`, `no_reader`.
    pub why: String,
    /// Said again soon with the wake word, the button or in text: it was said to the home.
    pub again: bool,
}

/// The record read: «Чутьё»'s decisions on phrases and the window's drops, each with what came after.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Record {
    pub decisions: Vec<Decision>,
    pub drops: Vec<Dropped>,
}

fn number(stored: &Stored, name: &str) -> Option<f64> {
    stored.event.data.as_ref()?.get(name)?.as_f64()
}

fn text_of(stored: &Stored) -> &str {
    stored.event.text.as_deref().unwrap_or_default()
}

/// Events of a kind by time, each with its phrase's key: what follows a decision is looked up in its minute only.
struct Timed<'a> {
    events: Vec<(u64, String, &'a Stored)>,
}

impl<'a> Timed<'a> {
    fn of(events: &'a [Stored], kind: &str) -> Timed<'a> {
        let mut events: Vec<(u64, String, &Stored)> = events
            .iter()
            .filter(|stored| stored.event.kind == kind)
            .map(|stored| (stored.event.at, key_of(text_of(stored)), stored))
            .collect();
        events.sort_by_key(|(at, _, stored)| (*at, stored.id));
        Timed { events }
    }

    /// The ones from `from` to `to` (ms), both included, on the device (an event without one is anywhere's).
    fn within<'b>(&'b self, from: u64, to: u64, device: &'b str) -> impl Iterator<Item = (&'b str, &'a Stored)> + 'b {
        let start = self.events.partition_point(|(at, _, _)| *at < from);
        self.events[start..]
            .iter()
            .take_while(move |(at, _, _)| *at <= to)
            .filter(move |(_, _, stored)| stored.event.field("device").is_none_or(|one| one == device))
            .map(|(_, key, stored)| (key.as_str(), *stored))
    }
}

/// Reads the events into «Чутьё»'s decisions and the window's drops, each with what the person did after: the
/// events of each must be among them (`phrase` for a drop said again; `pick`, `pick.moved`, `route`, `work.state`,
/// `work.end`, `handoff` for a decision). An answer of the background (no device) and the words' (an agent's name) are not
/// «Чутьё»'s guesses on a phrase: left out.
pub fn judge(events: &[Stored]) -> Record {
    let phrases = Timed::of(events, kinds::PHRASE);
    let picks = Timed::of(events, kinds::PICK);
    let moves = Timed::of(events, kinds::PICK_MOVED);
    // A work handed to another agent ends stopped, and the task goes on there: its stop is no word on «Чутьё»'s pick
    // (the hand check of 11.12, N42: «задачу сразу остановили» learned from two hand-overs).
    let handed: HashSet<&str> = events
        .iter()
        .filter(|stored| stored.event.kind == kinds::HANDOFF)
        .filter_map(|stored| stored.event.work.as_deref())
        .collect();
    // When each work was stopped or taken back.
    let mut undone: HashMap<&str, Vec<u64>> = HashMap::new();
    for stored in events {
        let event = &stored.event;
        let undoes = match event.kind.as_str() {
            kinds::ROUTE => matches!(event.field("why"), Some("handback" | "cancelled")),
            kinds::WORK_STATE => event.field("to") == Some("stopped"),
            kinds::WORK_END => event.field("outcome") == Some("stopped"),
            _ => false,
        };
        if let (true, Some(work)) = (undoes, event.work.as_deref().filter(|work| !handed.contains(work))) {
            undone.entry(work).or_default().push(event.at);
        }
    }
    let mut decisions: Vec<Decision> = events
        .iter()
        .filter(|stored| stored.event.kind == kinds::SENSE)
        .filter_map(|stored| {
            let event = &stored.event;
            let by = event.field("by")?;
            if event.field("question") != Some("agent") || !matches!(by, "small" | "model") {
                return None;
            }
            let text = text_of(stored).to_string();
            // An answer written before its event said its device: the device of the phrase it answered.
            let device = event.field("device").map(str::to_string).or_else(|| {
                let key = key_of(&text);
                let start = phrases.events.partition_point(|(at, _, _)| *at + 30_000 < event.at);
                phrases.events[start..]
                    .iter()
                    .take_while(|(at, _, _)| *at <= event.at + 5_000)
                    .filter(|(_, one, _)| *one == key)
                    .min_by_key(|(at, _, _)| at.abs_diff(event.at))
                    .and_then(|(_, _, phrase)| phrase.event.field("device").map(str::to_string))
            })?;
            let pick = event.field("pick").map(str::to_string);
            Some(Decision {
                id: stored.id,
                at: event.at,
                lang: event.field("lang").map(str::to_string).unwrap_or_else(home_lang),
                by: by.to_string(),
                lean: pick.clone().or_else(|| event.field("top").map(str::to_string)),
                pick,
                p: number(stored, "p").unwrap_or(0.0) as f32,
                handed: false,
                after: After::Fine,
                text,
                device,
            })
        })
        .collect();
    decisions.sort_by_key(|decision| (decision.at, decision.id));
    // The work a pick began was stopped or taken back within a minute of it.
    let stopped = |pick: &Stored| {
        let at = pick.event.at;
        pick.event
            .field("work")
            .and_then(|work| undone.get(work))
            .is_some_and(|times| times.iter().any(|when| *when >= at && *when <= at + UNDONE_MS))
    };
    for index in 0..decisions.len() {
        let decision = &decisions[index];
        let key = key_of(&decision.text);
        let device = decision.device.as_str();
        let handed = picks
            .within(decision.at, decision.at + HANDED_MS, device)
            .find(|(one, pick)| pick.event.field("by") == Some("sense") && *one == key)
            .map(|(_, pick)| pick);
        let after = match handed {
            Some(pick) => {
                // Words moved say where they belonged; else the work the pick began stopped at once says nowhere —
                // only that work: a phrase sent on to a work already going may well stop it.
                let at = pick.event.at;
                let moved = moves
                    .within(at, at + crate::talk::address::MOVED_MS, device)
                    .find(|(one, moved)| moved.event.field("was") == Some("sense") && *one == key);
                match moved {
                    Some((_, moved)) => After::Moved { to_new: moved.event.field("to") == Some("new") },
                    None if stopped(pick) => After::Undone,
                    None => After::Fine,
                }
            }
            None => {
                // A correction after the device's next answer is that one's, unless it names this phrase; a task given
                // and stopped at once corrects nothing.
                let next = decisions[index + 1..].iter().find(|one| one.device == device).map(|one| one.at);
                let corrected = |by: &str| {
                    picks.within(decision.at, decision.at + CORRECTED_MS, device).any(|(one, pick)| {
                        pick.event.field("by") == Some(by)
                            && pick.event.field("to") == Some("new")
                            && (one == key || next.is_none_or(|next| pick.event.at < next))
                            && !stopped(pick)
                    })
                };
                let tapped = |(one, pick): (&str, &Stored)| {
                    one == key && pick.event.field("by") == Some(crate::talk::address::TAP) && !stopped(pick)
                };
                if picks.within(decision.at, decision.at + TAPPED_MS, device).any(tapped) {
                    After::Given
                } else if corrected("face") {
                    After::GaveAway
                } else if corrected("rules") {
                    After::AskedAgent
                } else {
                    After::Fine
                }
            }
        };
        decisions[index].handed = handed.is_some();
        decisions[index].after = after;
    }
    let drops = events
        .iter()
        .filter(|stored| stored.event.kind == kinds::WINDOW_DROPPED)
        .filter_map(|stored| {
            let device = stored.event.field("device")?.to_string();
            let text = text_of(stored).to_string();
            let at = stored.event.at;
            let again = phrases.within(at + 1, at + AGAIN_MS, &device).any(|(_, phrase)| {
                phrase.event.field("device").is_some()
                    && matches!(phrase.event.field("activator"), Some("word" | "button" | "text"))
                    && crate::talk::works::same_words(&text, text_of(phrase))
            });
            let why = stored.event.field("why").unwrap_or_default().to_string();
            Some(Dropped { id: stored.id, at, device, text, why, again })
        })
        .collect();
    Record { decisions, drops }
}

/// An example the record shows: a part, the phrase, its right address, and what showed it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub part: Part,
    pub said: String,
    pub right: &'static str,
    pub why: &'static str,
    pub at: u64,
}

/// The examples the record shows, one per correction: a pick undone (`self` was right), words moved (a new task, or
/// a work), a «self» the face gave away or the person asked an agent for (a new task) or gave to the agent of the task
/// they were in (that task's work); a phrase the window dropped
/// as noise and the person said again (take).
pub fn examples_of(record: &Record) -> Vec<Shown> {
    let cut = |text: &str| -> String {
        let text = text.trim();
        if text.chars().count() <= SAID_CHARS {
            return text.to_string();
        }
        let cut: String = text.chars().take(SAID_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    };
    let mut shown: Vec<Shown> = record
        .decisions
        .iter()
        .filter_map(|decision| {
            let right = match decision.after {
                After::Fine => return None,
                After::Undone => "self",
                After::Moved { to_new: true } | After::GaveAway | After::AskedAgent => "new",
                After::Moved { to_new: false } | After::Given => "work",
            };
            Some(Shown {
                part: Part::Sense,
                said: cut(&decision.text),
                right,
                why: decision.after.as_str(),
                at: decision.at,
            })
        })
        .collect();
    shown.extend(record.drops.iter().filter(|drop| drop.why == "noise" && drop.again).map(|drop| Shown {
        part: Part::Window,
        said: cut(&drop.text),
        right: "take",
        why: "again",
        at: drop.at,
    }));
    shown
}

/// Counts each decision toward the thresholds it bears on, with the bars in use (`bar` by key):
///
/// - `agent` (first.rs's `AGENT_SURE`): an answer that leans to `agent` at p from the bar less `NEAR` up is relevant;
///   one handed over and then undone or moved is a wrong pick above it; one not handed, under the bar, whose «self»
///   the person corrected is a corrected «self» just under it.
/// - the answering step's, `small:<lang>` or `seat:<lang>`: an answer at p from its bar less `NEAR` up is relevant; a
///   pick that stood and was wrong — `agent` handed and undone, `self` or `think` corrected — is a wrong pick above
///   it; no pick stood, the numbers leaning to `agent` just under the bar, and the «self» corrected is a corrected
///   «self» just under it.
pub fn count(decisions: &[Decision], bar: &dyn Fn(&str) -> f32, counts: &mut BTreeMap<String, Count>) {
    for decision in decisions {
        let leans_agent = decision.lean.as_deref() == Some("agent");
        let p = decision.p;
        let agent = bar(AGENT);
        if leans_agent && p >= agent - NEAR {
            let count = counts.entry(AGENT.to_string()).or_default();
            count.decisions += 1;
            if decision.handed && decision.after.undone() {
                count.wrong += 1;
            } else if !decision.handed && p < agent && decision.after.corrected() {
                count.missed += 1;
            }
        }
        let by = if decision.by == "small" { By::Small } else { By::Model };
        let Some(key) = step_key(by, &decision.lang) else { continue };
        let step = bar(&key);
        if p < step - NEAR {
            continue;
        }
        let count = counts.entry(key).or_default();
        count.decisions += 1;
        let wrong = match decision.pick.as_deref() {
            Some("agent") => decision.handed && decision.after.undone(),
            Some(_) => decision.after.corrected(),
            None => false,
        };
        if wrong {
            count.wrong += 1;
        } else if decision.pick.is_none() && p < step && leans_agent && decision.after.corrected() {
            count.missed += 1;
        }
    }
}

/// The moves the counts call for: a threshold with `EVIDENCE` relevant decisions since its last move, and `LEAD`
/// corrections more on one side, moves `STEP` for each correction more, at most `STEP_MAX`, up for wrong picks and
/// down for corrected «self» answers, never past its bounds. A threshold whose move still waits for a person gets
/// none, and goes on counting. The keys moved — or stopped at a bound — start counting again.
pub fn moves(counts: &mut BTreeMap<String, Count>, lessons: &Lessons, night: &str) -> Vec<Move> {
    let mut found = Vec::new();
    for (key, count) in counts.iter_mut() {
        if count.decisions < EVIDENCE || lessons.waits(key) {
            continue;
        }
        let Some((_, bounds)) = lessons.base(key) else { continue };
        let lead = count.wrong.abs_diff(count.missed);
        if lead < LEAD {
            continue;
        }
        let size = (STEP * lead as f32).min(STEP_MAX);
        let from = lessons.value(key);
        let to = within(if count.wrong > count.missed { from + size } else { from - size }, bounds);
        let step = ((to - from) * 100.0).round() / 100.0;
        if step != 0.0 {
            found.push(Move {
                id: format!("t-{}", random_hex(4)),
                key: key.clone(),
                step,
                from,
                to,
                wrong: count.wrong,
                missed: count.missed,
                decisions: count.decisions,
                night: night.to_string(),
                state: State::Proposed,
            });
        }
        *count = Count::default();
    }
    found
}

/// The events of these kinds after `after` (row id) and since `since` (ms), page by page, at most `most`.
fn read(db: &Db, kinds: &[&str], after: i64, since: Option<u64>, most: usize) -> Vec<Stored> {
    let mut events: Vec<Stored> = Vec::new();
    loop {
        let filter = Filter {
            kinds: kinds.iter().map(|kind| kind.to_string()).collect(),
            after: Some(events.last().map_or(after, |last| last.id)),
            since,
            limit: EVENTS.min(most - events.len()),
            ..Filter::default()
        };
        let page = course::read(db, &filter).unwrap_or_default();
        let full = page.len() == filter.limit;
        events.extend(page);
        if !full || events.len() >= most {
            return events;
        }
    }
}

// ───────── The part ─────────

/// «Чутьё учится»: the night's part, and what «Настройки → Чутьё» does with what it found.
pub struct SenseLessons {
    settings: Arc<SettingsService>,
    db: Arc<Db>,
}

/// What a person did to findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    Accepted,
    Rejected,
    Removed,
}

impl Review {
    fn as_str(self) -> &'static str {
        match self {
            Review::Accepted => "accepted",
            Review::Rejected => "rejected",
            Review::Removed => "removed",
        }
    }
}

impl SenseLessons {
    pub fn new(settings: Arc<SettingsService>, db: Arc<Db>) -> SenseLessons {
        SenseLessons { settings, db }
    }

    fn mark(&self) -> Mark {
        self.settings.get(&SENSE_LESSONS_MARK, None).unwrap_or_default()
    }

    fn applies(&self) -> bool {
        self.settings.get(&SENSE_APPLY, None).unwrap_or(false)
    }

    /// The events after the mark, of the last week at most.
    fn events(&self, mark: &Mark) -> Vec<Stored> {
        read(&self.db, &KINDS, mark.after, Some(back()), EVENTS)
    }

    async fn learn(&self, night: &Night) -> PartReport {
        let mark = self.mark();
        let events = self.events(&mark);
        let Some(last) = events.last() else {
            return PartReport::new(self, PartState::Nothing, crate::tr!(always_on::no_new_decisions));
        };
        // Decisions this fresh may still be corrected: they and what came after them wait for the next night. A full
        // read ends where it was cut.
        let horizon = if events.len() >= EVENTS { last.event.at } else { now_ms() };
        let settle = horizon.saturating_sub(SETTLE_MS);
        let read_to = events
            .iter()
            .filter(|stored| stored.event.at > settle)
            .map(|stored| stored.id - 1)
            .min()
            .unwrap_or(last.id)
            .max(mark.after);
        let mut record = judge(&events);
        record.decisions.retain(|decision| decision.id <= read_to && decision.at <= settle);
        record.drops.retain(|drop| drop.id <= read_to && drop.at <= settle);
        let apply = self.applies();
        let state = if apply { State::Applied } else { State::Proposed };
        let written = {
            let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut lessons = found(&self.settings);
            let mut counts = mark.counts.clone();
            count(&record.decisions, &|key| lessons.value(key), &mut counts);
            let mut moved = moves(&mut counts, &lessons, &night.run_id);
            for one in &mut moved {
                one.state = state;
            }
            // One example a phrase: the newest correction of it, none of a phrase already kept.
            let mut seen: HashSet<(Part, String)> =
                lessons.examples.iter().map(|example| (example.part, key_of(&example.said))).collect();
            let examples: Vec<Example> = examples_of(&record)
                .into_iter()
                .rev()
                .filter(|shown| seen.insert((shown.part, key_of(&shown.said))))
                .map(|shown| Example {
                    id: format!("x-{}", random_hex(4)),
                    part: shown.part,
                    said: shown.said,
                    right: shown.right.to_string(),
                    why: shown.why.to_string(),
                    at: shown.at,
                    night: night.run_id.clone(),
                    state,
                })
                .collect();
            lessons.examples.extend(examples.iter().cloned());
            lessons.moves.extend(moved.iter().cloned());
            let dropped = lessons.trim();
            let examples: Vec<Example> = examples
                .into_iter()
                .filter(|example| lessons.examples.iter().any(|one| one.id == example.id))
                .collect();
            let next = Mark {
                after: read_to,
                run: Some(night.run_id.clone()),
                before: mark.after,
                counts,
                counts_before: mark.counts.clone(),
            };
            self.settings
                .set(&SENSE_FOUND, &lessons, None)
                .and_then(|_| self.settings.set(&SENSE_LESSONS_MARK, &next, None))
                .map(|_| (examples, moved, dropped))
        };
        let (examples, moved, dropped) = match written {
            Ok(written) => written,
            Err(error) => {
                let why = crate::tr!(services::could_not_write, error = error.message.clone());
                return PartReport::new(self, PartState::Failed, why);
            }
        };
        for example in &examples {
            self.found_event(
                &night.run_id,
                &json!({ "what": "example", "id": example.id, "part": example.part,
                "right": example.right, "why": example.why, "state": example.state }),
                Some(&example.said),
            );
        }
        for one in &moved {
            self.found_event(
                &night.run_id,
                &json!({ "what": "threshold", "id": one.id, "key": one.key,
                "step": two(one.step), "from": two(one.from), "to": two(one.to), "wrong": one.wrong,
                "missed": one.missed, "decisions": one.decisions, "state": one.state }),
                None,
            );
        }
        for example in &dropped {
            self.review_event(None, &example.id, "example", "dropped", &example.night);
        }
        let mut report = PartReport::new(self, PartState::Done, summary(&record, &examples, &moved, apply));
        report.lines = examples
            .iter()
            .map(|example| {
                let part = if example.part == Part::Sense {
                    crate::tr!(always_on::sense)
                } else {
                    crate::tr!(always_on::window)
                };
                crate::tr!(
                    always_on::part_said_right,
                    part = part,
                    said = example.said.clone(),
                    right = right_words(&example.right)
                )
            })
            .chain(moved.iter().map(|one| {
                crate::tr!(
                    always_on::threshold_key_from,
                    key = key_words(&one.key),
                    from = format!("{:.2}", one.from),
                    to = format!("{:.2}", one.to),
                    wrong = one.wrong.to_string(),
                    missed = one.missed.to_string(),
                    decisions = one.decisions.to_string()
                )
            }))
            .collect();
        report
    }

    /// `sense.lesson`: what the night found, proposed or applied.
    fn found_event(&self, night: &str, data: &Value, said: Option<&str>) {
        let mut data = data.clone();
        data["night"] = json!(night);
        let mut event = Event::new(course::NONE, kinds::SENSE_LESSON, course::DUOWAVE, How::Guessed).data(data);
        if let Some(said) = said {
            event = event.text(said);
        }
        self.db.course().write(event);
    }

    /// `sense.lesson.review`: a person accepted, rejected or removed findings, or they went otherwise.
    fn review_event(&self, actor: Option<&Principal>, id: &str, what: &str, review: &str, night: &str) {
        let (who, how) = match actor {
            Some(actor) => (course::person(&actor.id), How::Said),
            None => (course::DUOWAVE.to_string(), How::Seen),
        };
        let data = json!({ "id": (!id.is_empty()).then_some(id), "what": what, "review": review, "night": night });
        self.db.course().write(Event::new(course::NONE, kinds::SENSE_LESSON_REVIEW, who, how).data(data));
    }

    /// The night's findings as `sense.lesson` events.
    fn found_in(&self, night: &str) -> Vec<Stored> {
        let filter =
            Filter { kinds: vec![kinds::SENSE_LESSON.to_string()], limit: 5_000, newest: true, ..Filter::default() };
        let events = course::read(&self.db, &filter).unwrap_or_default();
        events.into_iter().filter(|stored| stored.event.field("night") == Some(night)).collect()
    }

    // ───────── «Настройки → Чутьё» ─────────

    /// The page: the switches, what waits and what is in use, the thresholds, the last week's numbers.
    pub fn view(&self) -> LessonsView {
        let lessons = found(&self.settings);
        let mut keys: Vec<String> = vec![AGENT.to_string()];
        let lang = home_lang();
        keys.extend([By::Small, By::Model].iter().filter_map(|by| step_key(*by, &lang)));
        for one in &lessons.moves {
            if !keys.contains(&one.key) {
                keys.push(one.key.clone());
            }
        }
        let thresholds = keys
            .into_iter()
            .filter_map(|key| {
                let (code, (min, max)) = lessons.base(&key)?;
                Some(Threshold {
                    tuned: lessons.tuned(&key).map(two),
                    key,
                    code: two(code),
                    min: two(min),
                    max: two(max),
                })
            })
            .collect();
        let moves = lessons
            .moves
            .iter()
            .map(|one| {
                let now = lessons.value(&one.key);
                let then = match one.state {
                    State::Proposed => lessons.base(&one.key).map_or(now, |(_, bounds)| within(now + one.step, bounds)),
                    State::Applied => {
                        let mut without = lessons.clone();
                        without.moves.retain(|other| other.id != one.id);
                        without.value(&one.key)
                    }
                };
                MoveView { now: two(now), then: two(then), one: one.clone() }
            })
            .collect();
        let mut examples = lessons.examples.clone();
        examples.sort_by_key(|example| std::cmp::Reverse(example.at));
        LessonsView { on: on(&self.settings), apply: self.applies(), examples, moves, thresholds, week: self.week() }
    }

    /// The switches: the night's part, and «Применять самой».
    pub fn set(&self, on: Option<bool>, apply: Option<bool>, actor: &Principal) -> Result<(), ApiError> {
        if let Some(on) = on {
            self.settings.set(&SENSE_LESSONS, &on, Some(Actor::from(actor)))?;
        }
        if let Some(apply) = apply {
            self.settings.set(&SENSE_APPLY, &apply, Some(Actor::from(actor)))?;
        }
        Ok(())
    }

    /// «Принять», «Отклонить», «Убрать»: the findings named (all of them when none is named — not for «Убрать»).
    /// Accepted: in use from the next question; rejected and removed: gone. How many changed.
    pub fn review(&self, ids: &[String], review: Review, actor: &Principal) -> Result<usize, ApiError> {
        if review == Review::Removed && ids.is_empty() {
            return Err(ApiError::bad_request(crate::tr!(always_on::name_what_to)));
        }
        let from = if review == Review::Removed { State::Applied } else { State::Proposed };
        let named = |id: &str| ids.is_empty() || ids.iter().any(|one| one == id);
        let (changed, dropped) = {
            let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut lessons = found(&self.settings);
            let mut changed: Vec<(String, &'static str, String)> = Vec::new();
            let mut keep_example = |example: &mut Example| -> bool {
                if example.state != from || !named(&example.id) {
                    return true;
                }
                changed.push((example.id.clone(), "example", example.night.clone()));
                if review == Review::Accepted {
                    example.state = State::Applied;
                    return true;
                }
                false
            };
            lessons.examples.retain_mut(&mut keep_example);
            let mut keep_move = |one: &mut Move| -> bool {
                if one.state != from || !named(&one.id) {
                    return true;
                }
                changed.push((one.id.clone(), "threshold", one.night.clone()));
                if review == Review::Accepted {
                    one.state = State::Applied;
                    return true;
                }
                false
            };
            lessons.moves.retain_mut(&mut keep_move);
            let dropped = lessons.trim();
            if !changed.is_empty() {
                self.settings.set(&SENSE_FOUND, &lessons, Some(Actor::from(actor)))?;
            }
            (changed, dropped)
        };
        for (id, what, night) in &changed {
            self.review_event(Some(actor), id, what, review.as_str(), night);
        }
        for example in &dropped {
            self.review_event(None, &example.id, "example", "dropped", &example.night);
        }
        Ok(changed.len())
    }

    /// «Вернуть как было»: every applied example and move taken away; «Чутьё» asks as the code says. What waits
    /// stays. How many went.
    pub fn reset(&self, actor: &Principal) -> Result<usize, ApiError> {
        let gone = {
            let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut lessons = found(&self.settings);
            let before = lessons.examples.len() + lessons.moves.len();
            lessons.examples.retain(|example| example.state != State::Applied);
            lessons.moves.retain(|one| one.state != State::Applied);
            let gone = before - lessons.examples.len() - lessons.moves.len();
            if gone > 0 {
                self.settings.set(&SENSE_FOUND, &lessons, Some(Actor::from(actor)))?;
            }
            gone
        };
        if gone > 0 {
            self.review_event(Some(actor), "", "all", "reset", "");
        }
        Ok(gone)
    }

    /// The last week from the event log: the picks by who picked, the corrections, the receipts that fired, the
    /// offers, the window.
    pub fn week(&self) -> Week {
        let since = now_ms().saturating_sub(WEEK_DAYS * 24 * 3_600_000);
        let mut kinds: Vec<&str> = KINDS.to_vec();
        kinds.extend([kinds::WINDOW_TAKEN, kinds::RECEIPT_MISSING, kinds::OFFER_OPEN, kinds::OFFER_ANSWERED]);
        let events = read(&self.db, &kinds, 0, Some(since), 4 * EVENTS);
        let record = judge(&events);
        let mut week = Week { decisions: record.decisions.len() as u32, ..Week::default() };
        for decision in &record.decisions {
            if decision.after != After::Fine {
                *week.corrections.entry(decision.after.as_str().to_string()).or_default() += 1;
            }
        }
        for stored in &events {
            let event = &stored.event;
            match event.kind.as_str() {
                kinds::PICK => *week.picks.entry(event.field("by").unwrap_or("?").to_string()).or_default() += 1,
                kinds::PICK_MOVED => week.moved += 1,
                kinds::RECEIPT_MISSING => week.receipts += 1,
                kinds::OFFER_OPEN => week.offers.open += 1,
                kinds::OFFER_ANSWERED => {
                    let expired = event.data.as_ref().and_then(|data| data.get("expired")).and_then(Value::as_bool);
                    match (expired, event.field("answer")) {
                        (Some(true), _) => week.offers.expired += 1,
                        (_, Some("yes")) => week.offers.yes += 1,
                        _ => week.offers.no += 1,
                    }
                }
                kinds::WINDOW_TAKEN => week.window.taken += 1,
                _ => {}
            }
        }
        week.window.dropped = record.drops.len() as u32;
        week.window.missed = record.drops.iter().filter(|drop| drop.again).count() as u32;
        week
    }
}

/// The night's one line.
fn summary(record: &Record, examples: &[Example], moved: &[Move], apply: bool) -> String {
    let decisions = record.decisions.len();
    if examples.is_empty() && moved.is_empty() {
        return crate::tr!(always_on::decisions_read_decisions, decisions = decisions.to_string());
    }
    let sense = examples.iter().filter(|example| example.part == Part::Sense).count();
    let window = examples.len() - sense;
    let state = if apply { crate::tr!(always_on::applied) } else { crate::tr!(always_on::waits_for_accept) };
    crate::tr!(
        always_on::decisions_read_decisions_examples,
        decisions = decisions.to_string(),
        sense = sense.to_string(),
        window = window.to_string(),
        moved = moved.len().to_string(),
        state = state
    )
}

/// An example's right answer in words.
fn right_words(right: &str) -> String {
    match right {
        "self" => crate::tr!(always_on::answer_itself),
        "new" => crate::tr!(always_on::new_task_for),
        "work" => crate::tr!(always_on::to_work_it),
        "take" => crate::tr!(always_on::take),
        _ => crate::tr!(always_on::do_not_take),
    }
}

/// A threshold's key in words.
fn key_words(key: &str) -> String {
    match key.split_once(':') {
        Some(("small", lang)) => crate::tr!(always_on::of_small_model, lang = lang.to_string()),
        Some(("seat", lang)) => crate::tr!(always_on::of_sense_seat, lang = lang.to_string()),
        _ => crate::tr!(always_on::to_agent),
    }
}

impl SleepPart for SenseLessons {
    fn id(&self) -> &'static str {
        "sense_lessons"
    }

    fn title(&self) -> String {
        crate::tr!(always_on::sense_learns)
    }

    fn enabled(&self) -> bool {
        on(&self.settings)
    }

    fn work(&self) -> Result<(), String> {
        let mark = self.mark();
        let filter = Filter {
            kinds: vec![kinds::SENSE.to_string(), kinds::WINDOW_DROPPED.to_string()],
            after: Some(mark.after),
            since: Some(back()),
            limit: 1,
            ..Filter::default()
        };
        if course::read(&self.db, &filter).unwrap_or_default().is_empty() {
            return Err(crate::tr!(always_on::since_last_night));
        }
        Ok(())
    }

    fn run<'a>(&'a self, night: &'a Night) -> BoxFuture<'a, PartReport> {
        self.learn(night).boxed()
    }

    fn traces(&self, run_id: &str) -> usize {
        self.found_in(run_id).len()
    }

    /// Each finding of the night as it stands now: kept — waiting or in use; gone — how, from the record.
    fn details(&self, run_id: &str) -> Value {
        let lessons = found(&self.settings);
        let found = self.found_in(run_id);
        // The reviews of the night's findings and the resets come after the first of them.
        let first = found.iter().map(|stored| stored.id).min().unwrap_or_default();
        let mut reviews: Option<Vec<Stored>> = None;
        let items: Vec<Value> = found
            .into_iter()
            .map(|stored| {
                let mut item = stored.event.data.clone().unwrap_or_else(|| json!({}));
                let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                let kept = lessons
                    .examples
                    .iter()
                    .find(|example| example.id == id)
                    .map(|example| example.state)
                    .or_else(|| lessons.moves.iter().find(|one| one.id == id).map(|one| one.state));
                let now = match kept {
                    Some(State::Proposed) => Standing::Proposed,
                    Some(State::Applied) => Standing::Applied,
                    None => standing(
                        &stored,
                        reviews
                            .get_or_insert_with(|| read(&self.db, &[kinds::SENSE_LESSON_REVIEW], first, None, EVENTS)),
                    ),
                };
                item["state"] = json!(now);
                if let Some(said) = stored.event.text {
                    item["said"] = json!(said);
                }
                item
            })
            .collect();
        json!({ "items": items })
    }

    fn roll_back(&self, run_id: &str, actor: &Principal) -> Result<usize, String> {
        let gone = {
            let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut lessons = found(&self.settings);
            let mut gone: Vec<(String, &'static str)> = Vec::new();
            lessons.examples.retain(|example| {
                let keep = example.night != run_id;
                if !keep {
                    gone.push((example.id.clone(), "example"));
                }
                keep
            });
            lessons.moves.retain(|one| {
                let keep = one.night != run_id;
                if !keep {
                    gone.push((one.id.clone(), "threshold"));
                }
                keep
            });
            if !gone.is_empty() {
                self.settings.set(&SENSE_FOUND, &lessons, Some(Actor::from(actor))).map_err(|error| error.message)?;
            }
            // The night's events are read again by the next one, and counted again from where it began.
            let mark = self.mark();
            if mark.run.as_deref() == Some(run_id) {
                let back = Mark {
                    after: mark.before,
                    run: None,
                    before: mark.before,
                    counts: mark.counts_before.clone(),
                    counts_before: mark.counts_before,
                };
                self.settings
                    .set(&SENSE_LESSONS_MARK, &back, Some(Actor::from(actor)))
                    .map_err(|error| error.message)?;
            }
            gone
        };
        for (id, what) in &gone {
            self.review_event(Some(actor), id, what, "rolled_back", run_id);
        }
        Ok(gone.len())
    }

    fn switch(&self, on: bool, actor: Option<Actor>) -> Result<(), String> {
        self.settings.set(&SENSE_LESSONS, &on, actor).map_err(|error| error.message)
    }
}

// ───────── What became of a finding ─────────

/// A night's finding as «За ночь» shows it: kept — waiting (`proposed`) or in use (`applied`); or how it went, as the
/// record tells: «Отклонить» (`rejected`), «Убрать» (`removed`), «Вернуть как было» while it was in use (`reset`),
/// «Откатить ночь» (`rolled_back`); `gone` — otherwise (more were kept than the examples hold).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Proposed,
    Applied,
    Rejected,
    Removed,
    Reset,
    RolledBack,
    Gone,
}

/// How a finding no longer kept went: its `sense.lesson` event and the `sense.lesson.review` events (oldest first)
/// walked from where it was found. Its own review ends it, an «accepted» puts it in use; a reset (`what: all`) ends
/// it only when it was in use then — what waited stays.
pub fn standing(found: &Stored, reviews: &[Stored]) -> Standing {
    let id = found.event.field("id");
    let mut applied = found.event.field("state") == Some("applied");
    for review in reviews.iter().filter(|review| review.id > found.id) {
        let event = &review.event;
        let said = event.field("review");
        if id.is_some() && event.field("id") == id {
            match said {
                Some("accepted") => applied = true,
                Some("rejected") => return Standing::Rejected,
                Some("removed") => return Standing::Removed,
                Some("rolled_back") => return Standing::RolledBack,
                _ => return Standing::Gone,
            }
        } else if applied && event.field("what") == Some("all") && said == Some("reset") {
            return Standing::Reset;
        }
    }
    Standing::Gone
}

// ───────── The page's view ─────────

/// «Настройки → Чутьё» as the panel shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonsView {
    /// The night's part is on.
    pub on: bool,
    /// «Применять самой».
    pub apply: bool,
    /// Waiting and applied, the newest first.
    pub examples: Vec<Example>,
    pub moves: Vec<MoveView>,
    pub thresholds: Vec<Threshold>,
    pub week: Week,
}

/// A move with what it makes now: the value in use and the one with its step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveView {
    #[serde(flatten)]
    pub one: Move,
    /// The threshold in use now, and as it would be: with this move accepted, or with it removed.
    pub now: f64,
    pub then: f64,
}

/// A threshold: the code's value, the tuned one (none: the code's is in use), its bounds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Threshold {
    pub key: String,
    pub code: f64,
    pub tuned: Option<f64>,
    pub min: f64,
    pub max: f64,
}

/// The last week's numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Week {
    /// Where the words went, by who picked: `sense`, `face`, `reader`, `rules`.
    pub picks: BTreeMap<String, u32>,
    /// «Чутьё»'s answers on phrases.
    pub decisions: u32,
    /// Of them, the ones people corrected, by how: `undone`, `moved`, `gave_away`, `asked_agent`.
    pub corrections: BTreeMap<String, u32>,
    /// Words moved by a correction (`pick.moved`), whoever picked first.
    pub moved: u32,
    /// The face's «done» with no receipt behind it.
    pub receipts: u32,
    pub offers: Offers,
    pub window: WindowWeek,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Offers {
    pub open: u32,
    pub yes: u32,
    pub no: u32,
    /// A yes or a no that came past the offer's time.
    pub expired: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WindowWeek {
    pub taken: u32,
    pub dropped: u32,
    /// Dropped, and said again at once with the wake word, the button or in text.
    pub missed: u32,
}

#[cfg(test)]
#[path = "sense_lessons_tests.rs"]
mod tests;
