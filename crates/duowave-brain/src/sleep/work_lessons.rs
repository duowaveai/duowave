//! «Уроки работ», a part of the sleep (docs/plans/course-and-lessons.md, section 4): at night it reads the day of each
//! work folder from the event log (the tasks, the words people added, what failed and what came after, what was
//! stopped, the watch rules that matched) and asks the memory's model what the folder teaches. The model answers with
//! actions, as the reflection does: `propose_lesson`, `merge_lesson`, `close_lesson`. Each is checked, at most ten a
//! folder a night, and written with the night's id, so «Откатить ночь» undoes them. A proposed lesson waits for a
//! person's «Принять» in «За ночь» or on the folder's page; nothing is used before that.
//!
//! Off by default: its own switch is `sleep_work_lessons`, defined here. Where the night stopped reading is
//! `sleep_work_lessons_mark`, so a day is read once.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use futures::future::BoxFuture;
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::events::Actor;
use crate::core::identity::principal::Principal;
use crate::core::settings::{SettingDefinition, SettingScope};
use crate::course::{self, kinds, Filter, Stored};
use crate::memory::lessons::{self, NightLesson, WorkFolder, LESSON_CHARS};
use crate::memory::model::{LessonKind, Review};
use crate::memory::reflect::Reflection;
use crate::memory::store::{self, Fact};
use crate::memory::MemoryService;
use crate::settings::SettingsService;
use crate::sleep::{Night, PartReport, PartState, SleepPart};

/// The part's switch: off until a person turns it on in the sleep's settings.
pub const WORK_LESSONS: SettingDefinition<bool> = SettingDefinition {
    key: "sleep_work_lessons",
    scope: SettingScope::Global,
    description: "Уроки работ: ночью предлагать уроки рабочих папок",
    sensitive: false,
    parse: |value| value.as_bool(),
};

/// Where the nights stopped reading the event log.
pub const WORK_LESSONS_MARK: SettingDefinition<Mark> = SettingDefinition {
    key: "sleep_work_lessons_mark",
    scope: SettingScope::Global,
    description: "Уроки работ: докуда прочитан журнал событий",
    sensitive: false,
    parse: |value| serde_json::from_value(value.clone()).ok(),
};

/// The last event a night read, and the one before it, so a rolled back night is read again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The event log's row id.
    pub after: i64,
    /// The night that moved it.
    pub run: Option<String>,
    pub before: i64,
}

/// At most this many actions a folder a night.
pub const PER_FOLDER: usize = 10;
/// At most this many folders a night: the others are read again the next night.
const FOLDERS: usize = 12;
/// How far back a night reads: the day, and the evening before it.
const DAY_HOURS: u64 = 36;
/// At most this many events a night.
const EVENTS: usize = 5000;
/// One line of the day.
const LINE_CHARS: usize = 300;
/// One folder's day in the question.
const DAY_CHARS: usize = 12_000;
/// Failed tool calls shown for one work.
const FAILS_PER_WORK: usize = 12;
/// The kinds a folder's day is made of. The runs' words and thinking are left out: what happened is enough.
const KINDS: [&str; 11] = [
    "work.",
    kinds::HANDOFF,
    kinds::RULE,
    kinds::STEP_TOOL,
    kinds::STEP_DENIED,
    kinds::STEP_RETRY,
    kinds::STEP_LIMIT,
    kinds::STEP_ASKS,
    kinds::STEP_END,
    kinds::STEP_CHORE,
    kinds::STEP_BEGIN,
];

pub struct WorkLessons {
    memory: Arc<MemoryService>,
    reflection: Arc<Reflection>,
    settings: Arc<SettingsService>,
}

impl WorkLessons {
    /// The part asks the memory's model through the reflection's door: the same choice, the same seat.
    pub fn new(memory: Arc<MemoryService>, reflection: Arc<Reflection>, settings: Arc<SettingsService>) -> WorkLessons {
        WorkLessons { memory, reflection, settings }
    }

    fn on(&self) -> bool {
        self.settings.get(&WORK_LESSONS, None).unwrap_or(false)
    }

    fn mark(&self) -> Mark {
        self.settings.get(&WORK_LESSONS_MARK, None).unwrap_or_default()
    }

    /// The day's events after the mark, the newest left for the next night when there are too many.
    fn events(&self) -> Vec<Stored> {
        let mark = self.mark();
        let filter = Filter {
            kinds: KINDS.iter().map(|kind| kind.to_string()).collect(),
            after: (mark.after > 0).then_some(mark.after),
            since: Some(crate::utils::time::now_ms().saturating_sub(DAY_HOURS * 3_600_000)),
            limit: EVENTS,
            ..Filter::default()
        };
        course::read(self.memory.db(), &filter).unwrap_or_default()
    }

    /// Each known folder's day, by the folder: the works in it, each with its lines.
    fn days(&self, events: &[Stored], zone: Tz) -> Vec<Day> {
        let folders: Vec<WorkFolder> =
            lessons::work_folders(&self.settings).into_iter().filter(|folder| !folder.hidden).collect();
        if folders.is_empty() {
            return Vec::new();
        }
        // A work's folder: from its events that say it, else from its start before the day.
        let mut folder_of: HashMap<String, Option<String>> = HashMap::new();
        for stored in events {
            if let (Some(work), Some(folder)) = (&stored.event.work, &stored.event.folder) {
                folder_of.insert(work.clone(), Some(folder.clone()));
            }
        }
        for stored in events {
            let Some(work) = &stored.event.work else { continue };
            folder_of.entry(work.clone()).or_insert_with(|| self.started_in(work));
        }
        let mut days: BTreeMap<String, Day> = BTreeMap::new();
        for stored in events {
            let event = &stored.event;
            let Some(work) = &event.work else { continue };
            let Some(Some(folder_id)) = folder_of.get(work) else { continue };
            let Some(folder) = folders.iter().find(|folder| &folder.id == folder_id) else { continue };
            let day =
                days.entry(folder.id.clone()).or_insert_with(|| Day { folder: folder.clone(), works: Vec::new() });
            let at = day.works.iter().position(|known| &known.id == work).unwrap_or_else(|| {
                day.works.push(WorkDay { id: work.clone(), ..WorkDay::default() });
                day.works.len() - 1
            });
            day.works[at].add(event, zone);
        }
        let mut days: Vec<Day> =
            days.into_values().filter(|day| day.works.iter().any(|work| !work.lines.is_empty())).collect();
        days.truncate(FOLDERS);
        days
    }

    /// The folder a work began in, from its `work.start`.
    fn started_in(&self, work: &str) -> Option<String> {
        let filter = Filter {
            work: Some(work.to_string()),
            kinds: vec![kinds::WORK_START.to_string()],
            limit: 1,
            ..Filter::default()
        };
        course::read(self.memory.db(), &filter).ok()?.into_iter().find_map(|stored| stored.event.folder)
    }

    async fn think(&self, night: &Night) -> PartReport {
        let (slot, asked) = match self.reflection.seat() {
            Ok(seat) => seat,
            Err(why) => return PartReport::new(self, PartState::Waiting, why),
        };
        let events = self.events();
        let last = events.iter().map(|stored| stored.id).max();
        let days = self.days(&events, night.zone);
        let today = Utc::now().with_timezone(&night.zone).format("%Y-%m-%d").to_string();
        let mut tally = Tally::default();
        let mut broke = None;
        for day in &days {
            if night.cancel.is_cancelled() {
                broke = Some(crate::tr!("Время ночи вышло."));
                break;
            }
            let Ok(known) = self.memory.db().with(|c| Known::of(c, &day.folder.id)) else {
                broke = Some(crate::tr!("Не прочитала уроки папки «{folder}».", folder = day.folder.name.clone()));
                break;
            };
            let (system, user) = prompt(&today, day, &known);
            let answer = match self.reflection.ask_seat(&slot, &asked, system, user, night.cancel.clone()).await {
                Ok(answer) => answer,
                Err(error) => {
                    let why = clip(error.to_string().lines().next().unwrap_or_default(), 160);
                    broke = Some(crate::tr!("{model} не ответила: {why}", model = slot.title.clone(), why = why));
                    break;
                }
            };
            let Some(plan) = parse(&answer) else {
                broke = Some(crate::tr!("{model} ответила не списком действий.", model = slot.title.clone()));
                break;
            };
            let (actions, skipped) = check(&plan, &day.folder.id, &known);
            match self.memory.night_lessons(&night.run_id, &actions) {
                Ok(done) => {
                    let proposed = done.proposed.len();
                    tally.proposed += proposed;
                    tally.merged += done.merged + done.rewritten;
                    tally.closed += done.closed;
                    tally.skipped += skipped + done.skipped;
                    if proposed + done.merged + done.rewritten + done.closed > 0 {
                        tally.lines.push(crate::tr!(
                            "«{folder}»: предложено {proposed}, склеено {merged}, закрыто {closed}.",
                            folder = day.folder.name.clone(),
                            proposed = proposed.to_string(),
                            merged = (done.merged + done.rewritten).to_string(),
                            closed = done.closed.to_string()
                        ));
                    }
                }
                Err(error) => {
                    broke = Some(crate::tr!("Не записала: {error}", error = error.to_string()));
                    break;
                }
            }
        }
        if broke.is_none() {
            if let Some(last) = last {
                let mark = Mark { after: last, run: Some(night.run_id.clone()), before: self.mark().after };
                if let Err(error) = self.settings.set(&WORK_LESSONS_MARK, &mark, None) {
                    broke = Some(error.message.clone());
                }
            }
        }
        let summary = if tally.proposed + tally.merged + tally.closed == 0 {
            crate::tr!("Новых уроков за день нет.")
        } else {
            crate::tr!(
                "Уроков предложено: {proposed}, склеено: {merged}, закрыто: {closed}.",
                proposed = tally.proposed.to_string(),
                merged = tally.merged.to_string(),
                closed = tally.closed.to_string()
            )
        };
        let mut report = PartReport::new(self, PartState::Done, summary);
        report.lines = tally.lines;
        if let Some(why) = broke {
            report.state = PartState::Failed;
            report.summary = format!("{} {why}", report.summary);
        }
        report
    }
}

impl SleepPart for WorkLessons {
    fn id(&self) -> &'static str {
        "work_lessons"
    }

    fn title(&self) -> String {
        crate::tr!("Уроки работ")
    }

    fn enabled(&self) -> bool {
        self.on()
    }

    fn work(&self) -> Result<(), String> {
        if !self.memory.enabled() {
            return Err(crate::tr!("Память выключена."));
        }
        if lessons::work_folders(&self.settings).iter().all(|folder| folder.hidden) {
            return Err(crate::tr!("Рабочих папок нет."));
        }
        if self.days(&self.events(), Tz::UTC).is_empty() {
            return Err(crate::tr!("За день в рабочих папках ничего не было."));
        }
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        self.reflection.seat_ready()
    }

    fn run<'a>(&'a self, night: &'a Night) -> BoxFuture<'a, PartReport> {
        self.think(night).boxed()
    }

    fn traces(&self, run_id: &str) -> usize {
        let changes = self.memory.db().with(|c| store::changes_of_run(c, run_id));
        changes.map(|changes| changes.iter().filter(|change| change.target == "lesson").count()).unwrap_or(1)
    }

    fn details(&self, run_id: &str) -> Value {
        let changes: Vec<store::Change> = self
            .memory
            .db()
            .with(|c| store::changes_of_run(c, run_id))
            .unwrap_or_default()
            .into_iter()
            .filter(|change| change.target == "lesson")
            .collect();
        json!({ "lessons": self.memory.night_proposals(run_id), "changes": changes })
    }

    fn roll_back(&self, run_id: &str, actor: &Principal) -> Result<usize, String> {
        let undone = self.memory.roll_back_lessons(run_id, actor).map_err(|error| error.to_string())?;
        // The night's day is read again by the next one.
        let mark = self.mark();
        if mark.run.as_deref() == Some(run_id) {
            let back = Mark { after: mark.before, run: None, before: mark.before };
            self.settings.set(&WORK_LESSONS_MARK, &back, Some(Actor::from(actor))).map_err(|error| error.message)?;
        }
        Ok(undone)
    }

    fn switch(&self, on: bool, actor: Option<Actor>) -> Result<(), String> {
        self.settings.set(&WORK_LESSONS, &on, actor).map_err(|error| error.message)
    }
}

// ───────── A folder's day ─────────

/// One folder's day.
struct Day {
    folder: WorkFolder,
    works: Vec<WorkDay>,
}

/// One work's day: its title, the system that did it and what happened, line by line.
#[derive(Default)]
struct WorkDay {
    id: String,
    title: String,
    system: Option<String>,
    lines: Vec<String>,
    fails: usize,
}

impl WorkDay {
    fn add(&mut self, event: &course::Event, zone: Tz) {
        let field = |name: &str| event.field(name).unwrap_or_default().to_string();
        let said = || clip(event.text.as_deref().unwrap_or_default(), LINE_CHARS);
        if self.system.is_none() {
            self.system = event.system.clone();
        }
        let line = match event.kind.as_str() {
            kinds::WORK_START => {
                self.title = said();
                let from = if event.how == course::How::Said { "a person's task" } else { "a session outside" };
                Some(format!("began ({from}): {}", said()))
            }
            kinds::WORK_ANSWER if event.text.as_deref().is_some_and(|text| !text.trim().is_empty()) => {
                Some(format!("the person added: {}", said()))
            }
            kinds::WORK_ANSWER => Some("the person answered a question".into()),
            kinds::WORK_QUESTION => Some(format!("asked the person: {}", said())),
            kinds::WORK_STATE => match field("to").as_str() {
                to @ ("stopped" | "interrupted") => Some(format!("{to} by the person")),
                _ => None,
            },
            kinds::WORK_END => Some(format!("ended {}: {}", field("outcome"), said())),
            kinds::HANDOFF => Some(format!("handed to {} ({})", field("to_system"), field("way"))),
            kinds::RULE => Some(format!("a watch rule matched: {} → {}", said(), field("action"))),
            kinds::STEP_DENIED => Some(format!("refused: {} ({})", field("tool"), field("why"))),
            kinds::STEP_RETRY => Some(format!("retried: {}", field("why"))),
            kinds::STEP_LIMIT => Some(format!("hit a limit: {}", field("limit"))),
            kinds::STEP_ASKS => Some(format!("the run asked: {}", said())),
            kinds::STEP_END => match field("outcome").as_str() {
                "" | "done" | "ok" => None,
                outcome => Some(format!("a run ended: {outcome}")),
            },
            kinds::STEP_TOOL => {
                let failed =
                    event.data.as_ref().and_then(|data| data.get("ok")).and_then(Value::as_bool) == Some(false);
                if !failed || self.fails >= FAILS_PER_WORK {
                    None
                } else {
                    self.fails += 1;
                    let what =
                        [field("command"), field("path")].into_iter().find(|what| !what.is_empty()).unwrap_or_default();
                    Some(format!("failed: {} {}", field("tool"), what))
                }
            }
            _ => None,
        };
        if let Some(line) = line {
            let time = Utc
                .timestamp_millis_opt(event.at as i64)
                .single()
                .map(|at| at.with_timezone(&zone).format("%H:%M").to_string());
            self.lines.push(format!("{} {}", time.unwrap_or_default(), clip(line.trim(), LINE_CHARS)));
        }
    }
}

/// The folder's lessons the model sees: the current ones by number (L1…), and the rejected ones it must not bring back.
struct Known {
    current: Vec<Fact>,
    rejected: Vec<Fact>,
}

impl Known {
    fn of(c: &rusqlite::Connection, folder: &str) -> rusqlite::Result<Known> {
        let current = store::lessons(c, Some(folder), None, true)?
            .into_iter()
            .filter(|fact| fact.review != Some(Review::Rejected))
            .collect();
        let rejected = store::lessons(c, Some(folder), Some(Review::Rejected), false)?;
        Ok(Known { current: lessons::ordered(current), rejected })
    }

    fn lesson(&self, value: Option<&Value>) -> Option<&Fact> {
        let index = value?.as_str()?.trim().strip_prefix('L')?.parse::<usize>().ok()?.checked_sub(1)?;
        self.current.get(index)
    }
}

/// The question: the instructions, then the folder's lessons and its day.
fn prompt(today: &str, day: &Day, known: &Known) -> (String, String) {
    let mut said = String::new();
    for work in &day.works {
        said.push_str(&work.title);
        said.push(' ');
    }
    // The language of the folder's works as a phrase's is told: their letters in a Russian or English home, else the
    // household's (docs/plans/multilingual-speech.md).
    let language = match crate::locale::of_phrase(None, None, &said).as_str() {
        "ru" => "Russian".to_string(),
        "en" => "English".to_string(),
        code => format!("the language with the BCP 47 tag «{code}»"),
    };
    let system = format!(
        "You keep the lessons of a work folder: short rules that help the next work in it go right. At night you get \
         one folder's day (its works, what people asked and added, what failed and what came after, what was \
         stopped) and its lessons so far. Answer with one JSON object and nothing else, no prose, no code fences:\n\
         {{\"actions\":[…]}}\n\n\
         - {{\"do\":\"propose_lesson\",\"kind\":\"workflow|correction|gotcha|convention|debugging\",\"text\":\"…\",\"why\":\"…\"}}: a new lesson the day teaches.\n\
         - {{\"do\":\"merge_lesson\",\"lesson\":\"L1\",\"drop\":[\"L4\"],\"text\":\"optional: L1 in words that keep what L4 adds\",\"why\":\"…\"}}: the same lesson written more than once.\n\
         - {{\"do\":\"close_lesson\",\"lesson\":\"L2\",\"why\":\"…\"}}: the day shows it no longer holds.\n\n\
         Kinds: workflow (how things are done here: tests, builds), correction (a person's «no, …»), gotcha (a trap \
         and how to avoid it), convention (names, language, style), debugging (a fix that worked).\n\n\
         Rules:\n\
         - A lesson is one or two short sentences about this folder, at most {LESSON_CHARS} characters, that will \
         still hold next time. Only what the day shows. Nothing about one task alone, nothing everyone knows.\n\
         - No people's names, no secrets, keys, passwords or personal data.\n\
         - Never propose what the folder has already, nor anything under «Rejected»: a person said no to it.\n\
         - At most {PER_FOLDER} actions. When the day teaches nothing: {{\"actions\":[]}}.\n\
         - Use only the ids given (L…). Write every text in {language}; \"why\" is a few words for the owner."
    );
    let mut user = format!("Today: {today}.\nFolder «{}» ({})\n\nLessons (L):\n", day.folder.name, day.folder.path);
    for (index, fact) in known.current.iter().enumerate() {
        let kind = fact.relation.as_deref().and_then(LessonKind::parse).unwrap_or(LessonKind::Workflow);
        let review = fact.review.map(Review::as_str).unwrap_or("proposed");
        let pinned = if fact.pinned { ", pinned" } else { "" };
        user.push_str(&format!("L{} [{}, {review}{pinned}] {}\n", index + 1, kind.as_str(), fact.text));
    }
    if known.current.is_empty() {
        user.push_str("(none)\n");
    }
    if !known.rejected.is_empty() {
        user.push_str("\nRejected:\n");
        for fact in &known.rejected {
            user.push_str(&format!("- {}\n", fact.text));
        }
    }
    user.push_str("\nThe day:\n");
    let mut written = 0;
    for work in day.works.iter().filter(|work| !work.lines.is_empty()) {
        let system = work.system.as_deref().map(|system| format!(" · {system}")).unwrap_or_default();
        let head =
            format!("\n## {}{system}\n", if work.title.is_empty() { work.id.as_str() } else { work.title.as_str() });
        if written + head.len() > DAY_CHARS {
            break;
        }
        user.push_str(&head);
        written += head.len();
        for line in &work.lines {
            if written + line.len() + 1 > DAY_CHARS {
                break;
            }
            user.push_str(line);
            user.push('\n');
            written += line.len() + 1;
        }
    }
    (system, user)
}

/// The JSON object in the model's answer, fences or words around it aside.
fn parse(answer: &str) -> Option<Value> {
    let start = answer.find('{')?;
    let end = answer.rfind('}')?;
    let plan: Value = serde_json::from_str(answer.get(start..=end)?).ok()?;
    plan.get("actions")?.is_array().then_some(plan)
}

/// The actions that pass: at most ten, valid kinds and words, lessons the folder has, each lesson touched once, no
/// proposal the folder has or a person rejected, no pinned lesson changed. How many did not pass.
fn check(plan: &Value, folder: &str, known: &Known) -> (Vec<NightLesson>, usize) {
    let all = plan.get("actions").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut actions = Vec::new();
    let mut touched: HashSet<String> = HashSet::new();
    let mut skipped = all.len().saturating_sub(PER_FOLDER);
    let words = |value: Option<&Value>| -> Option<String> {
        let said = value?.as_str()?.trim();
        (!said.is_empty() && said.chars().count() <= LESSON_CHARS).then(|| said.to_string())
    };
    let why = |action: &Value| clip(action.get("why").and_then(Value::as_str).unwrap_or_default().trim(), 200);
    for action in all.iter().take(PER_FOLDER) {
        let passed = match action.get("do").and_then(Value::as_str).unwrap_or_default() {
            "propose_lesson" => {
                let kind = action.get("kind").and_then(Value::as_str).and_then(LessonKind::parse);
                match (kind, words(action.get("text"))) {
                    (Some(kind), Some(said)) => {
                        let met =
                            known.current.iter().chain(&known.rejected).any(|fact| lessons::same(&fact.text, &said));
                        let twice = actions.iter().any(
                            |other| matches!(other, NightLesson::Propose { text, .. } if lessons::same(text, &said)),
                        );
                        (!met && !twice).then(|| NightLesson::Propose {
                            folder: folder.to_string(),
                            kind,
                            text: said,
                            why: why(action),
                        })
                    }
                    _ => None,
                }
            }
            "merge_lesson" => {
                let keep =
                    known.lesson(action.get("lesson")).filter(|fact| !fact.pinned && !touched.contains(&fact.id));
                let drop: Vec<&Fact> = action
                    .get("drop")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|id| known.lesson(Some(id)))
                    .filter(|fact| !fact.pinned && !touched.contains(&fact.id))
                    .collect();
                let text = match action.get("text") {
                    None | Some(Value::Null) => Some(None),
                    Some(Value::String(said)) if said.trim().is_empty() => Some(None),
                    value => words(value).map(Some),
                };
                match (keep, text) {
                    (Some(keep), Some(text))
                        if drop.iter().all(|fact| fact.id != keep.id) && (!drop.is_empty() || text.is_some()) =>
                    {
                        touched.insert(keep.id.clone());
                        touched.extend(drop.iter().map(|fact| fact.id.clone()));
                        Some(NightLesson::Merge {
                            keep: keep.id.clone(),
                            drop: drop.iter().map(|fact| fact.id.clone()).collect(),
                            text,
                            why: why(action),
                        })
                    }
                    _ => None,
                }
            }
            "close_lesson" => known
                .lesson(action.get("lesson"))
                .filter(|fact| !fact.pinned && !touched.contains(&fact.id))
                .map(|fact| {
                    touched.insert(fact.id.clone());
                    NightLesson::Close { lesson: fact.id.clone(), why: why(action) }
                }),
            _ => None,
        };
        match passed {
            Some(action) => actions.push(action),
            None => skipped += 1,
        }
    }
    (actions, skipped)
}

#[derive(Default)]
struct Tally {
    proposed: usize,
    merged: usize,
    closed: usize,
    skipped: usize,
    lines: Vec<String>,
}

/// At most `most` characters, with «…» when cut.
fn clip(said: &str, most: usize) -> String {
    if said.chars().count() <= most {
        return said.to_string();
    }
    let mut cut: String = said.chars().take(most.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::course::{Event, How};
    use crate::memory::lessons::tests::{admin, memory_with_folders};
    use crate::memory::lessons::Proposal;
    use crate::memory::model::{Origin, Source};
    use crate::memory::reflect::tests::{scripted, slot, Models};

    fn night(run_id: &str) -> Night {
        Night { run_id: run_id.into(), zone: "Europe/Moscow".parse().unwrap(), cancel: CancellationToken::new() }
    }

    fn write(memory: &MemoryService, event: Event) {
        memory.db().course().write(event);
    }

    /// A day in the folder «duowave»: tests failed by cargo, the person said how they run, then it went right. A work
    /// in a folder nobody has is not read.
    fn a_day(memory: &MemoryService) {
        let course = "c-0123456789ab";
        write(
            memory,
            Event::new(course, kinds::WORK_START, course::HOUSEHOLD, How::Said)
                .work("w1")
                .folder("f-gw")
                .text("Почини тесты шлюза"),
        );
        write(
            memory,
            Event::new(course, kinds::STEP_TOOL, course::system("claude-code"), How::Seen)
                .work("w1")
                .data(json!({ "tool": "bash", "command": "cargo test", "ok": false })),
        );
        write(
            memory,
            Event::new(course, kinds::STEP_TOOL, course::system("claude-code"), How::Seen)
                .work("w1")
                .data(json!({ "tool": "read", "path": "README.md", "ok": true })),
        );
        write(
            memory,
            Event::new(course, kinds::WORK_ANSWER, course::HOUSEHOLD, How::Said)
                .work("w1")
                .text("нет, тесты запускаются через make check"),
        );
        write(
            memory,
            Event::new(course, kinds::WORK_END, course::system("claude-code"), How::Told)
                .work("w1")
                .folder("f-gw")
                .data(json!({ "outcome": "done" }))
                .text("Тесты зелёные"),
        );
        write(
            memory,
            Event::new(course, kinds::WORK_START, course::HOUSEHOLD, How::Said)
                .work("w9")
                .folder("f-nowhere")
                .text("Чужое"),
        );
    }

    #[tokio::test]
    async fn proposes_the_days_lessons_within_the_checks_and_rolls_them_back() {
        let memory = memory_with_folders();
        let settings = memory.settings().clone();
        let admin = admin();
        let client = scripted(|question| {
            if !question.contains("«duowave»") {
                return "{\"actions\":[]}".into();
            }
            let long = "очень ".repeat(80);
            let mut actions = vec![
                json!({"do":"propose_lesson","kind":"correction","text":"Тесты запускаются через make check, не cargo test","why":"поправили"}),
                json!({"do":"propose_lesson","kind":"gotcha","text":"Ветку desk никогда не сливать","why":"отклонено"}),
                json!({"do":"propose_lesson","kind":"workflow","text":long,"why":"длинно"}),
                json!({"do":"propose_lesson","kind":"mood","text":"Странный вид","why":"нет такого"}),
                json!({"do":"merge_lesson","lesson":"L1","drop":["L2"],"why":"закреплён"}),
                json!({"do":"close_lesson","lesson":"L1","why":"закреплён"}),
                json!({"do":"close_lesson","lesson":"L9","why":"нет такого"}),
            ];
            for n in 0..6 {
                actions.push(json!({"do":"propose_lesson","kind":"workflow","text":format!("Шаг{n} сборки описан в файле заметка{n}"),"why":"много"}));
            }
            json!({ "actions": actions }).to_string()
        });
        let reflection = Arc::new(Reflection::new(
            memory.clone(),
            settings.clone(),
            Arc::new(Models { home: Some(slot(client.clone(), false)), brain: None }),
        ));
        let part = WorkLessons::new(memory.clone(), reflection, settings.clone());
        assert!(!part.enabled(), "off by default");
        part.switch(true, None).unwrap();
        assert!(part.enabled());
        assert!(part.work().is_err(), "no day yet");

        // The folder's lessons so far: a pinned one (L1), two alike, a rejected one.
        let origin = Origin::panel_user("u1");
        let pinned = memory
            .add_lesson(
                "f-gw",
                "Сначала читать docs/ARCHITECTURE.md",
                LessonKind::Convention,
                Source::Panel,
                origin,
                Some(&admin),
            )
            .unwrap();
        memory.db().with(|c| store::pin_fact(c, &pinned.id, true)).unwrap();
        let propose = |said: &str| {
            let proposal = Proposal {
                folder: "f-gw".into(),
                text: said.into(),
                kind: LessonKind::Workflow,
                source: Source::Model,
                who: course::agent("k1"),
            };
            match memory.propose_lesson(proposal).unwrap() {
                lessons::Proposed::Added(lesson) => lesson,
                other => panic!("{other:?}"),
            }
        };
        let one = propose("Сборка шлюза через cargo build в папке gateway");
        let two = propose("Шлюз собирать командой cargo build из папки gateway");
        let refused = propose("Ветку desk никогда не сливать");
        memory.review_lesson(&refused.id, Review::Rejected, &admin).unwrap();
        let order: Vec<String> =
            memory.db().with(|c| Known::of(c, "f-gw")).unwrap().current.into_iter().map(|fact| fact.id).collect();
        assert_eq!(order[0], pinned.id, "pinned first");

        a_day(&memory);
        assert!(part.work().is_ok());
        let report = part.run(&night("run-1")).await;
        assert_eq!(report.state, PartState::Done, "{report:?}");

        let asked = client.asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 1, "one folder had a day: {asked:?}");
        let question = &asked[0];
        assert!(question.contains("failed: bash cargo test"), "{question}");
        assert!(question.contains("the person added: нет, тесты запускаются через make check"), "{question}");
        assert!(!question.contains("README.md"), "only failed tools");
        assert!(question.contains("Rejected:\n- Ветку desk никогда не сливать"));
        assert!(!question.contains("Чужое"));

        let proposals = part.memory.night_proposals("run-1");
        let texts: Vec<&str> = proposals.iter().map(|lesson| lesson.text.as_str()).collect();
        // The first passes; the rejected, the long, the unknown kind do not; the cap of ten leaves 3 of the 6.
        assert_eq!(texts.len(), 4, "{texts:?}");
        assert_eq!(texts[0], "Тесты запускаются через make check, не cargo test");
        assert!(proposals.iter().all(|lesson| lesson.review == Review::Proposed && lesson.how == How::Guessed));
        assert!(report.summary.contains('4'), "{}", report.summary);
        // L1 is the pinned one: neither the merge into it nor its close passes.
        assert!(memory.lesson(&one.id).is_some_and(|lesson| !lesson.closed));
        assert!(memory.lesson(&two.id).is_some_and(|lesson| !lesson.closed));
        assert!(!memory.lesson(&pinned.id).unwrap().closed);

        let details = part.details("run-1");
        assert_eq!(details["lessons"].as_array().unwrap().len(), 4);
        let filter = Filter { kinds: vec![kinds::LESSON_PROPOSED.into()], ..Filter::default() };
        let events = course::read(memory.db(), &filter).unwrap();
        assert_eq!(events.iter().filter(|stored| stored.event.who == course::DUOWAVE).count(), 4);

        // Read once: the next night has no day.
        assert!(part.work().is_err());
        // «Откатить ночь»: the lessons go, the day is read again.
        assert_eq!(part.roll_back("run-1", &admin).unwrap(), 4);
        assert!(part.memory.night_proposals("run-1").is_empty());
        assert!(part.work().is_ok());
        assert_eq!(part.mark().after, 0);
    }

    #[tokio::test]
    async fn merges_and_closes_what_it_may() {
        let memory = memory_with_folders();
        let settings = memory.settings().clone();
        let admin = admin();
        let proposal = |said: &str| Proposal {
            folder: "f-gw".into(),
            text: said.into(),
            kind: LessonKind::Workflow,
            source: Source::Model,
            who: course::agent("k1"),
        };
        let lessons::Proposed::Added(one) = memory.propose_lesson(proposal("Сборка шлюза через cargo build")).unwrap()
        else {
            panic!()
        };
        let lessons::Proposed::Added(two) =
            memory.propose_lesson(proposal("Шлюз собирается командой cargo build")).unwrap()
        else {
            panic!()
        };
        let lessons::Proposed::Added(old) = memory.propose_lesson(proposal("Тесты лежат в папке tests")).unwrap()
        else {
            panic!()
        };
        memory.review_lesson(&one.id, Review::Approved, &admin).unwrap();
        let known = memory.db().with(|c| Known::of(c, "f-gw")).unwrap();
        let at = |id: &str| format!("L{}", known.current.iter().position(|fact| fact.id == id).unwrap() + 1);
        let plan = json!({"actions":[
            {"do":"merge_lesson","lesson":at(&one.id),"drop":[at(&two.id)],"why":"одно и то же"},
            {"do":"close_lesson","lesson":at(&old.id),"why":"тесты переехали"},
            {"do":"close_lesson","lesson":at(&old.id),"why":"дважды"},
        ]});
        let (actions, skipped) = check(&plan, "f-gw", &known);
        assert_eq!((actions.len(), skipped), (2, 1));
        let done = memory.night_lessons("run-2", &actions).unwrap();
        assert_eq!((done.merged, done.closed, done.skipped), (1, 1, 0));
        assert!(memory.lesson(&two.id).unwrap().closed);
        assert!(memory.lesson(&old.id).unwrap().closed);
        assert_eq!(memory.lesson(&one.id).unwrap().review, Review::Approved, "no new words: still in use");

        // New words put a lesson in use back to review; a lesson in use is never dropped into one that waits.
        let known = memory.db().with(|c| Known::of(c, "f-gw")).unwrap();
        let plan = json!({"actions":[{"do":"merge_lesson","lesson":"L1","text":"Шлюз собирается через cargo build -p duowave","why":"точнее"}]});
        let (actions, _) = check(&plan, "f-gw", &known);
        memory.night_lessons("run-3", &actions).unwrap();
        let rewritten = memory.lesson(&one.id).unwrap();
        assert_eq!(
            (rewritten.text.as_str(), rewritten.review),
            ("Шлюз собирается через cargo build -p duowave", Review::Proposed)
        );
        assert_eq!(memory.night_proposals("run-3").len(), 1);

        // Both nights undone: the words, the review, the closed ones back.
        let reflection =
            Arc::new(Reflection::new(memory.clone(), settings.clone(), Arc::new(Models { home: None, brain: None })));
        let part = WorkLessons::new(memory.clone(), reflection, settings);
        assert_eq!(part.roll_back("run-3", &admin).unwrap(), 1);
        assert_eq!(part.roll_back("run-2", &admin).unwrap(), 2);
        let back = memory.lesson(&one.id).unwrap();
        assert_eq!((back.text.as_str(), back.review), ("Сборка шлюза через cargo build", Review::Approved));
        assert!(!memory.lesson(&two.id).unwrap().closed && !memory.lesson(&old.id).unwrap().closed);
        assert!(part.ready().is_err(), "no model at home");
    }
}
