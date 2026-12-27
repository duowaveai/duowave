//! The path of a screen run (docs/plans/screen-path.md): what ScreenWave did for one command, as the card in the chat
//! draws it, the panel's and the phones' alike: its plan as stages, the steps of each, what happens now, how it ended.
//!
//! It is read from the event log and kept nowhere while the run goes. When the run ends, the path is written into the
//! chat's line that tells of it (`keep`): the log forgets in 30 days, the chat does not. The shape is the phones'
//! contract too (docs/plans/phone-tasks/README.md, section 6a): a field may be added, none changes its meaning.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::executor::Doing;
use super::layer::TalkLayer;
use super::plans::{clean, EntryState, PlanEntry, EVENT_CHARS};
use super::tasks::{Clock, Steps, TaskState};
use super::threads::{self, Message};
use super::works::{Work, TOUCH};
use crate::course::{self, kinds, Filter, Stored};
use crate::storage::Db;
use crate::utils::time::now_ms;

/// The shape's version.
const V: u32 = 1;
/// Where a line's card keeps the path.
const KEPT: &str = "path";
/// The events of one run that are read.
const EVENTS: usize = 3_000;
/// The steps a path holds: the first ones and the last ones of a longer run.
const FIRST: usize = 20;
const LAST: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Path {
    pub v: u32,
    pub work: String,
    pub task: String,
    /// Whose path it is: the executor's id, and its name for people.
    pub system: String,
    pub name: String,
    pub title: String,
    pub state: TaskState,
    pub started_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// How long it worked, ms, without the time it stood, at the moment `as_of`.
    pub took: u64,
    pub as_of: u64,
    /// How many times it acted on the screen.
    pub acts: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Steps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<Now>,
    pub stages: Vec<Stage>,
    /// Its last words, once it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// The steps of a long run that are not here.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cut: usize,
    /// The last screenshot of an ended run (docs/plans/show-in-chat.md, section 8). A line's card keeps the result's id
    /// and version; who reads the path gets the result as it is now (`Chat::framed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Value>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// What it does at this moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Now {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// An entry of the plan with what was done in it. With no `text`: what was done before the plan, or without one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub state: StageState,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yours: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<u64>,
    pub count: usize,
    /// Only in a path read whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<Step>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StageState {
    Pending,
    Working,
    Done,
    Skipped,
    /// The run ended and it was not done.
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Thinks what to do next: only of `now`.
    Think,
    Look,
    Act,
    Type,
    Open,
    /// The guard held a press.
    Guard,
    Ask,
    /// The person's words into the run.
    Said,
    Pause,
    Resume,
}

impl Kind {
    /// The word `touch.step` keeps in `what`. An event of before it: by its actions.
    fn of_step(what: Option<&str>, actions: u64) -> Kind {
        match what {
            Some("type") => Kind::Type,
            Some("open") => Kind::Open,
            _ if actions > 0 => Kind::Act,
            _ => Kind::Look,
        }
    }

    fn of_doing(doing: Doing) -> Kind {
        match doing {
            Doing::Starting | Doing::Thinking => Kind::Think,
            Doing::Writing => Kind::Type,
            Doing::Phrase => Kind::Ask,
            Doing::Reading | Doing::Checking | Doing::Docs | Doing::Journal => Kind::Look,
            Doing::Trying => Kind::Act,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Done,
    /// It did not come out, or nobody answered the question.
    Failed,
    /// A question that waits for its answer.
    Waits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The event it was read from: it grows, and a list keys by it.
    pub id: i64,
    pub at: u64,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The app in front, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<u64>,
    pub state: StepState,
    /// What cannot be undone: send, pay, publish, delete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// A question's answer: yes, no, choice, words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// The option picked or the words said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// Who paused it, when it was the person's mouse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

impl Path {
    /// As a line of the chat carries it: without the steps.
    pub fn short(mut self) -> Path {
        for stage in &mut self.stages {
            stage.steps = None;
        }
        self
    }
}

/// Which entry of the plan: by its number, else by its words.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Numbered(u64),
    Named(String),
}

impl Entry {
    fn of(entry: &PlanEntry) -> Entry {
        entry.n.map_or_else(|| Entry::Named(clean(&entry.text, EVENT_CHARS)), |n| Entry::Numbered(n.into()))
    }

    fn of_event(entry: &Value) -> Entry {
        let text = entry.get("text").and_then(Value::as_str).unwrap_or_default();
        entry.get("n").and_then(Value::as_u64).map_or_else(|| Entry::Named(text.into()), Entry::Numbered)
    }
}

/// How long an entry was worked at: when it became current, on the run's own clock, and how long it took.
struct Lap {
    entry: Entry,
    from: u64,
    took: Option<u64>,
}

/// A run's events read into its steps.
struct Reading {
    clock: Clock,
    at: Option<Entry>,
    laps: Vec<Lap>,
    steps: Vec<(Option<Entry>, Step)>,
}

impl Reading {
    fn of(started_at: u64, events: Vec<Stored>) -> Reading {
        let mut reading = Reading { clock: Clock::from(started_at), at: None, laps: Vec::new(), steps: Vec::new() };
        for stored in events {
            reading.hear(stored);
        }
        reading
    }

    fn hear(&mut self, Stored { id, event }: Stored) {
        let change = event.field("change");
        // It waited for its turn: its time goes from here.
        if event.kind == kinds::WORK_STATE && change == Some("working") && self.steps.is_empty() {
            self.clock = Clock::from(event.at);
        }
        self.clock.hear(&event);
        let text = event.text.clone().filter(|text| !text.trim().is_empty());
        let step = |kind| Step {
            id,
            at: event.at,
            kind,
            text: text.clone(),
            app: None,
            took: None,
            state: StepState::Done,
            effect: None,
            reply: None,
            answer: None,
            by: None,
        };
        let number = |name: &str| event.data.as_ref().and_then(|data| data.get(name)).and_then(Value::as_u64);
        match event.kind.as_str() {
            kinds::WORK_PLAN => self.plan(event.data.as_ref(), event.at),
            kinds::TOUCH_STEP => {
                let took = number("ms").unwrap_or(0);
                let failed = event.data.as_ref().and_then(|data| data.get("failed")).and_then(Value::as_bool);
                let kind = Kind::of_step(event.field("what"), number("actions").unwrap_or(0));
                // Looks one after another say nothing more than one does.
                if let (Kind::Look, None, Some((entry, last))) = (kind, &text, self.steps.last_mut()) {
                    if last.kind == Kind::Look && last.text.is_none() && *entry == self.at {
                        last.took = Some(last.took.unwrap_or(0) + took);
                        return;
                    }
                }
                self.push(Step {
                    at: event.at.saturating_sub(took),
                    app: event.field("name").map(str::to_string),
                    took: Some(took),
                    state: if failed == Some(true) { StepState::Failed } else { StepState::Done },
                    effect: event.field("effect").filter(|effect| *effect != "none").map(str::to_string),
                    ..step(kind)
                });
            }
            kinds::TOUCH_HELD => self.push(step(Kind::Guard)),
            kinds::WORK_QUESTION => {
                let bare = event.field("bare").map(str::to_string);
                self.push(Step { state: StepState::Waits, text: bare.or(text.clone()), ..step(Kind::Ask) });
            }
            kinds::WORK_ANSWER if change.is_none() => self.push(step(Kind::Said)),
            kinds::WORK_ANSWER if change != Some("later") => {
                let asked = |(_, step): &&mut (Option<Entry>, Step)| step.state == StepState::Waits;
                if let Some((_, asked)) = self.steps.iter_mut().rev().find(asked) {
                    asked.took = Some(event.at.saturating_sub(asked.at));
                    asked.reply = event.field("reply").map(str::to_string);
                    asked.answer = text;
                    // Taken off with nobody's answer.
                    asked.state = if asked.reply.is_some() { StepState::Done } else { StepState::Failed };
                }
            }
            kinds::WORK_STATE if change == Some("paused") => self.push(step(Kind::Pause)),
            kinds::WORK_STATE if change == Some("resumed") => self.push(step(Kind::Resume)),
            // Who held it is told right after the hold.
            kinds::WORK_ACTED if event.field("by") == Some("mouse") => {
                if let Some((_, last)) = self.steps.last_mut().filter(|(_, last)| last.kind == Kind::Pause) {
                    last.by = Some("mouse".into());
                }
            }
            _ => {}
        }
    }

    fn push(&mut self, step: Step) {
        self.steps.push((self.at.clone(), step));
    }

    /// The plan as it became: which entry it is at now, and how long the one before took.
    fn plan(&mut self, data: Option<&Value>, at: u64) {
        let entries = data.and_then(|data| data.get("entries")).and_then(Value::as_array);
        let entries: Vec<(Entry, &str)> = entries
            .into_iter()
            .flatten()
            .map(|entry| (Entry::of_event(entry), entry.get("state").and_then(Value::as_str).unwrap_or_default()))
            .collect();
        let worked = self.clock.worked(at);
        for lap in self.laps.iter_mut().filter(|lap| lap.took.is_none()) {
            if entries.iter().any(|(entry, state)| *entry == lap.entry && *state == EntryState::Done.as_str()) {
                lap.took = Some(worked.saturating_sub(lap.from));
            }
        }
        let first = |wanted: EntryState| entries.iter().find(|(_, state)| *state == wanted.as_str());
        // All of it done: what comes after belongs to the last one.
        let Some((entry, _)) = first(EntryState::Working).or_else(|| first(EntryState::Pending)) else { return };
        if !self.laps.iter().any(|lap| lap.entry == *entry) {
            self.laps.push(Lap { entry: entry.clone(), from: worked, took: None });
        }
        self.at = Some(entry.clone());
    }
}

/// The path of a run read whole, from its record and its events.
fn build(work: &Work, title: String, state: TaskState, now: Option<Now>, events: Vec<Stored>, moment: u64) -> Path {
    let as_of = work.ended_at.filter(|_| state.over()).unwrap_or(moment);
    let mut read = Reading::of(work.started_at, events);
    if state.over() {
        for (_, step) in read.steps.iter_mut().filter(|(_, step)| step.state == StepState::Waits) {
            step.state = StepState::Failed;
        }
    }
    let took = if state == TaskState::Queued { 0 } else { read.clock.worked(as_of) };
    let acted = |step: &Step| step.state == StepState::Done && matches!(step.kind, Kind::Act | Kind::Type | Kind::Open);
    let acts = read.steps.iter().filter(|(_, step)| acted(step)).count();

    let plan = work.plan.as_ref().filter(|plan| !plan.entries.is_empty());
    let entries = plan.map(|plan| plan.entries.as_slice()).unwrap_or_default();
    let known: Vec<Entry> = entries.iter().map(Entry::of).collect();
    // The first stage is for what came before the plan.
    let mut stages = vec![Stage {
        text: None,
        state: match state {
            // With a plan, it was before the plan.
            _ if !known.is_empty() => StageState::Done,
            TaskState::Done => StageState::Done,
            _ if state.over() => StageState::Left,
            _ => StageState::Working,
        },
        yours: false,
        took: None,
        count: 0,
        steps: Some(Vec::new()),
    }];
    stages.extend(entries.iter().zip(&known).map(|(entry, key)| Stage {
        text: Some(entry.text.clone()),
        state: match entry.state {
            EntryState::Done => StageState::Done,
            EntryState::Skipped => StageState::Skipped,
            _ if state.over() => StageState::Left,
            EntryState::Working => StageState::Working,
            EntryState::Pending => StageState::Pending,
        },
        yours: entry.yours,
        took: read.laps.iter().find(|lap| lap.entry == *key).and_then(|lap| lap.took),
        count: 0,
        steps: Some(Vec::new()),
    }));

    let all = read.steps.len();
    let cut = all.saturating_sub(FIRST + LAST);
    let mut at = 0;
    for (nth, (entry, step)) in read.steps.into_iter().enumerate() {
        // A step of an entry the plan has no more stays with the one before it.
        at = entry.map_or(0, |entry| known.iter().position(|known| *known == entry).map_or(at, |place| place + 1));
        let stage = &mut stages[at];
        stage.count += 1;
        if nth < FIRST || nth >= FIRST + cut {
            stage.steps.get_or_insert_default().push(step);
        }
    }
    if stages[0].count == 0 {
        stages.remove(0);
    }
    Path {
        v: V,
        work: work.id.clone(),
        task: work.task.clone(),
        system: work.executor.clone(),
        name: name_of(work),
        title,
        state,
        started_at: work.started_at,
        ended_at: work.ended_at.filter(|_| state.over()),
        took,
        as_of,
        acts,
        plan: plan.map(|plan| Steps { done: plan.done, total: plan.total }),
        now,
        stages,
        end: work
            .result
            .as_ref()
            .filter(|_| state.over())
            .map(|result| result.line.clone())
            .filter(|end| !end.is_empty()),
        cut,
        frame: None,
    }
}

fn name_of(work: &Work) -> String {
    super::systems::called_aside(&work.executor).map_or_else(|| work.executor.clone(), Into::into)
}

/// The path of this run as it is now, with its steps. None: a run of a kind that has none.
pub fn of(talk: &TalkLayer, db: &Db, work: &Work) -> Option<Path> {
    if work.kind != TOUCH {
        return None;
    }
    let filter = Filter {
        work: Some(work.id.clone()),
        kinds: [
            kinds::TOUCH_STEP,
            kinds::TOUCH_HELD,
            kinds::WORK_PLAN,
            kinds::WORK_QUESTION,
            kinds::WORK_ANSWER,
            kinds::WORK_STATE,
            kinds::WORK_ACTED,
        ]
        .map(Into::into)
        .into(),
        limit: EVENTS,
        ..Filter::default()
    };
    let events = course::read(db, &filter).unwrap_or_default();
    let state = state_of(talk, work);
    let now = match state {
        TaskState::Asking => {
            let said =
                |question: &super::works::Question| question.bare.clone().unwrap_or_else(|| question.text.clone());
            work.question.as_ref().map(|question| Now { kind: Kind::Ask, text: Some(said(question)) })
        }
        TaskState::Going => talk
            .executor(&work.executor)
            .and_then(|executor| Some(Now { kind: Kind::of_doing(executor.status(work)?), text: executor.says(work) })),
        _ => None,
    };
    Some(build(work, talk.works().name_of_task(work), state, now, events, now_ms()))
}

fn state_of(talk: &TalkLayer, work: &Work) -> TaskState {
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    TaskState::of(work, &asking)
}

/// The line that tells of this run first: its path stands there, where the command was given.
fn line_of(db: &Db, work: &str) -> Option<Message> {
    threads::work_lines(db, work).ok()?.into_iter().find(|line| !asks(line))
}

fn asks(line: &Message) -> bool {
    line.card.as_ref().and_then(|card| card.get("asks")).and_then(Value::as_bool) == Some(true)
}

fn kept_on(line: &Message) -> Option<Path> {
    line.card.as_ref()?.get(KEPT).cloned().and_then(|path| serde_json::from_value(path).ok())
}

/// A run ended: its path stays in the chat's line that tells of it, once for an end: what is told of the run later
/// comes when the log may have forgotten it. `frame` puts its last screenshot away for that line. Whether it was written.
pub fn keep(talk: &TalkLayer, db: &Db, work: &Work, frame: impl FnOnce(&Message) -> Option<Value>) -> bool {
    if work.kind != TOUCH || !work.ended() {
        return false;
    }
    let Some(line) = line_of(db, &work.id) else { return false };
    if kept_on(&line).is_some_and(|kept| kept.ended_at == work.ended_at) {
        return false;
    }
    let Some(mut path) = of(talk, db, work) else { return false };
    let Some(mut card) = line.card.clone().filter(Value::is_object) else { return false };
    path.frame = frame(&line);
    card[KEPT] = serde_json::to_value(path).unwrap_or_default();
    threads::set_card(db, line.id, &card).unwrap_or(false)
}

/// The path a run left in the chat, or as it is now while it goes.
pub fn whole(talk: &TalkLayer, db: &Db, work: &Work) -> Option<Path> {
    if work.kind != TOUCH {
        return None;
    }
    let kept = Some(work).filter(|work| work.ended()).and_then(|work| kept_on(&line_of(db, &work.id)?));
    kept.map(|path| renewed(talk, path, work)).or_else(|| of(talk, db, work))
}

/// The path a line of the chat shows, short; none: another line of the run, or a run of another kind. `work` is the
/// run's record, which may be gone: then what the line kept is shown.
pub fn on_line(talk: &TalkLayer, db: &Db, line: &Message, work: Option<&Work>) -> Option<Path> {
    let kept = kept_on(line);
    let path = match (work, kept) {
        (None, kept) => kept?,
        (Some(work), Some(kept)) if work.ended() => renewed(talk, kept, work),
        (Some(work), _) => {
            let here =
                work.kind == TOUCH && !asks(line) && line_of(db, &work.id).is_some_and(|first| first.id == line.id);
            here.then(|| of(talk, db, work)).flatten()?
        }
    };
    Some(path.short())
}

/// A kept path under the name and in the state its run has now.
fn renewed(talk: &TalkLayer, path: Path, work: &Work) -> Path {
    Path { title: talk.works().name_of_task(work), state: state_of(talk, work), task: work.task.clone(), ..path }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::plans::{Plan, PlanFrom};
    use super::super::works::{NewWork, Works};
    use super::*;
    use crate::course::{Event, How, DUOWAVE, NONE};

    fn event(at: u64, kind: &'static str, text: &str, data: Value) -> Stored {
        let mut event = Event::new(NONE, kind, DUOWAVE, How::Seen).text(text);
        (event.at, event.data) = (at, (!data.is_null()).then_some(data));
        Stored { id: at as i64, event }
    }

    fn plan(at: u64, states: [&str; 2]) -> Stored {
        let entries = json!([
            { "text": "Открыть почту", "state": states[0], "n": 1 },
            { "text": "Написать письмо", "state": states[1], "n": 2 },
        ]);
        event(at, kinds::WORK_PLAN, "", json!({ "from": "tool", "entries": entries }))
    }

    fn step(at: u64, text: &str, what: &str, actions: u64, ms: u64) -> Stored {
        let data =
            json!({ "what": what, "name": "Почта", "actions": actions, "effect": "none", "failed": false, "ms": ms });
        event(at, kinds::TOUCH_STEP, text, data)
    }

    fn work(states: [EntryState; 2]) -> Work {
        let mut entries: Vec<PlanEntry> = [("Открыть почту", states[0]), ("Написать письмо", states[1])]
            .map(|(text, state)| PlanEntry::new(text, state))
            .into();
        for (nth, entry) in entries.iter_mut().enumerate() {
            entry.n = Some(nth as u32 + 1);
        }
        let done = entries.iter().filter(|entry| entry.state == EntryState::Done).count();
        let origin = crate::talk::Origin::station("kitchen", true);
        let (title, brief) = ("Письмо".to_string(), "письмо Ане".to_string());
        let new = NewWork {
            kind: TOUCH,
            face: None,
            executor: TOUCH.into(),
            target: None,
            title,
            brief,
            origin,
            again: false,
        };
        let mut work = Work { started_at: 1_000, ended_at: None, ..Works::open(None).create(new) };
        work.plan = Some(Plan {
            total: 2,
            done,
            entries,
            sub: None,
            from: PlanFrom::Tool,
            at: 0,
            last: 2,
            taking: false,
            closed: false,
        });
        work
    }

    fn texts(stage: &Stage) -> Vec<&str> {
        stage.steps.iter().flatten().filter_map(|step| step.text.as_deref()).collect()
    }

    #[test]
    fn steps_stand_in_the_stage_that_was_worked_at_and_a_question_stops_the_clock() {
        let events = vec![
            step(2_000, "", "act", 0, 500),
            step(2_500, "", "act", 0, 500),
            plan(3_000, ["working", "pending"]),
            step(5_000, "Открываю почту", "open", 0, 1_000),
            plan(6_000, ["done", "working"]),
            step(8_000, "Печатаю", "type", 0, 1_000),
            event(9_000, kinds::WORK_QUESTION, "Отправить?", Value::Null),
            event(19_000, kinds::WORK_ANSWER, "", json!({ "change": "answered", "reply": "yes" })),
            event(20_000, kinds::WORK_ANSWER, "и копию мне", Value::Null),
        ];
        let work = work([EntryState::Done, EntryState::Working]);
        let path = build(&work, "Письмо".into(), TaskState::Going, None, events, 21_000);
        assert_eq!(path.stages.len(), 3);
        assert_eq!(
            (path.stages[0].count, path.stages[0].steps.as_ref().unwrap()[0].took),
            (1, Some(1_000)),
            "looks are one"
        );
        assert_eq!(texts(&path.stages[1]), ["Открываю почту"]);
        assert_eq!(path.stages[1].took, Some(3_000));
        assert_eq!(texts(&path.stages[2]), ["Печатаю", "Отправить?", "и копию мне"]);
        let asked = &path.stages[2].steps.as_ref().unwrap()[1];
        assert_eq!((asked.reply.as_deref(), asked.took, asked.state), (Some("yes"), Some(10_000), StepState::Done));
        assert_eq!((path.took, path.acts), (10_000, 2), "the ten seconds of the question are not work");
        assert_eq!(path.plan, Some(Steps { done: 1, total: 2 }));
        assert!(path.short().stages.iter().all(|stage| stage.steps.is_none()));
    }

    #[test]
    fn a_mouse_holds_it_and_what_was_not_done_is_left() {
        let mut work = work([EntryState::Working, EntryState::Pending]);
        work.ended_at = Some(9_000);
        let events = vec![
            plan(1_000, ["working", "pending"]),
            event(4_000, kinds::WORK_STATE, "", json!({ "change": "paused", "to": "paused" })),
            event(4_001, kinds::WORK_ACTED, "", json!({ "act": "pause", "by": "mouse" })),
            event(6_000, kinds::WORK_STATE, "", json!({ "change": "resumed", "to": "working" })),
            event(7_000, kinds::WORK_QUESTION, "Удалить?", Value::Null),
        ];
        let path = build(&work, String::new(), TaskState::Stopped, None, events, 99_000);
        let steps = path.stages[0].steps.as_ref().unwrap();
        assert_eq!((steps[0].kind, steps[0].by.as_deref()), (Kind::Pause, Some("mouse")));
        assert_eq!((steps[2].kind, steps[2].state), (Kind::Ask, StepState::Failed), "nobody answered");
        assert_eq!(path.stages.iter().map(|stage| stage.state).collect::<Vec<_>>(), [StageState::Left; 2]);
        assert_eq!((path.took, path.as_of, path.now), (4_000, 9_000, None));
    }

    #[test]
    fn a_long_run_keeps_its_first_and_last_steps_and_counts_them_all() {
        let events = (0..100).map(|nth| step(2_000 + nth, &format!("шаг {nth}"), "act", 1, 0)).collect();
        let work = Work { plan: None, ..work([EntryState::Pending; 2]) };
        let path = build(&work, String::new(), TaskState::Going, None, events, 3_000);
        let steps = path.stages[0].steps.as_ref().unwrap();
        assert_eq!((path.stages[0].count, steps.len(), path.cut), (100, FIRST + LAST, 20));
        assert_eq!((steps[19].text.as_deref(), steps[20].text.as_deref()), (Some("шаг 19"), Some("шаг 40")));
        let told: Path = serde_json::from_value(serde_json::to_value(&path).unwrap()).unwrap();
        assert_eq!(told, path, "what a line keeps reads back the same");
    }
}
