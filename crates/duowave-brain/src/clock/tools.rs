//! The clock's tools for agents (docs/plans/always-on.md, section 4): `follow_up(when, task)`, `watch(what, every,
//! until?)`, `every(task, at|every)` — a regular task (stage 5, home-agent.md stage 9) —, `timers()`,
//! `change_timer(id, …)` — a timer changed where it is, with its history (the hand check of 23.12) —,
//! `cancel_timer(id)`. Our Thinking gets them as a tool group, not among the steady tools (those
//! keep to 6000 characters); an outside agent gets them on `/mcp/home` by the grant `agent.timers`. An agent sees,
//! changes and cancels only its own timers and those of its conversations; the home's face also those set in the chat
//! the person speaks in, whoever set them.
//!
//! Text in events never sets a timer: only these tools do, within the chain's rights (section 11).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde_json::{json, Value};

use super::rhythm::{minutes_of, Days, When};
use super::{Change, Clock, NewTimer, TimerKind, AGENT_TIMERS, EVERY_MIN_AGENT, PER_DAY, WATCH_MIN};
use crate::utils::time::now_ms;

pub const FOLLOW_UP: &str = "follow_up";
pub const WATCH: &str = "watch";
/// A watch's runs done by the home's agent (`by`).
pub const BY_AGENT: &str = "agent";
/// A watch the agent runs, at most this often: each run is a whole task of the agent's, with its browser.
pub const AGENT_RUN_MIN: u32 = 60;
pub const EVERY: &str = "every";
pub const TIMERS: &str = "timers";
pub const CHANGE_TIMER: &str = "change_timer";
pub const CANCEL_TIMER: &str = "cancel_timer";
/// The tools, by name.
pub const NAMES: [&str; 6] = [FOLLOW_UP, WATCH, EVERY, TIMERS, CHANGE_TIMER, CANCEL_TIMER];
/// A regular task runs at most once an hour: more often is a watch's work, which speaks only when it matters.
const EVERY_MIN: u32 = 60;
/// A task's words at most.
const TASK_MAX: usize = 1000;
/// A follow-up at most this far ahead.
const AHEAD_MAX_MS: u64 = 366 * 24 * 3_600_000;
/// A follow-up's task, as the model reads it.
const TASK_WORDS: &str =
    "What to do then, in the person's language. It begins with the matter («Проверь курс биткоина \
                          и скажи его»), not the timer («Таймер истёк: …»).";
/// The title the person sees, as the model reads it (the hand check of 05.12: an agent's timer showed «Таймер на 2
/// минуты истёк: проверь курс биткоина…» over its result).
const TITLE_WORDS: &str = "A few words the person sees for it in the chat and in «Расписание», in their language: the \
                           matter, like «Курс биткоина». Optional: the task's start otherwise.";

/// Who asks: the owner its timers are kept under, the conversation they write to, the chain's root.
#[derive(Debug, Clone)]
pub struct Asker {
    /// `thinking`, `agent-<id>`.
    pub owner: String,
    /// The key its timers wake: the conversation it talks in (`thread-<id>`).
    pub key: String,
    /// Who started the chain: the person who asked (`person-<id>`), or the agent itself.
    pub root: String,
    /// The executor its timers' events name: none — the conversation's own, or «Распределитель».
    pub executor: Option<String>,
    /// The conversations whose timers it sees besides its own.
    pub keys: Vec<String>,
    /// Whose timers besides those of its own conversation.
    pub reach: Reach,
    /// What its timers keep in their data: the task and the project an agent set them in (`{work, thread}`,
    /// docs/plans/projects-board.md, §9). Null — nothing.
    pub data: Value,
}

/// Whose timers an asker reaches besides those of its own conversation: the rule of the page «По расписанию»
/// (clock/routes.rs), for the home's face. A regular task the agent set for a person is that person's (the hand check
/// of 23.12: the face named it and could not touch it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Reach {
    /// An agent: those it set.
    #[default]
    Own,
    /// The face for a person: those of their chain and those said into the chat they speak in, whoever set them.
    Person { chat: String },
    /// The face for the household's voice or for the home's admin: all the face set as well; an admin's also any other
    /// by its id.
    Home { chat: String, admin: bool },
}

impl Asker {
    /// A person is at the chain's root: they asked for it, so a watch may run more often.
    fn person_asked(&self) -> bool {
        self.root.starts_with("person-")
    }

    /// Whether the timer says into the conversation it is asked in: a chat's, or the task and project of an agent.
    fn here(&self, timer: &super::Timer) -> bool {
        match &self.reach {
            Reach::Own => timer.key == self.key && timer.data.get("thread") == self.data.get("thread"),
            Reach::Person { chat } | Reach::Home { chat, .. } => {
                timer.key == self.key || timer.thread().as_deref() == Some(chat)
            }
        }
    }

    /// Whether the asker sees the timer. An app's rhythm and a command put off are not timers of a conversation.
    fn sees(&self, clock: &Clock, timer: &super::Timer) -> bool {
        if timer.key == self.key || self.keys.contains(&timer.key) || self.here(timer) {
            return true;
        }
        match &self.reach {
            Reach::Own => timer.owner == self.owner,
            _ if apps_own(clock, timer) => false,
            Reach::Person { .. } => timer.root == self.root,
            Reach::Home { .. } => timer.owner == self.owner || timer.root == self.root,
        }
    }

    /// The timer named, when it is the asker's to change or cancel.
    fn held(&self, clock: &Clock, id: &str) -> Result<super::Timer, String> {
        let timer = clock.get(id).ok_or_else(|| crate::tr!(always_on::there_is_no_such))?;
        let any = matches!(self.reach, Reach::Home { admin: true, .. });
        if !any && !self.sees(clock, &timer) {
            return Err(crate::tr!(always_on::this_timer_was));
        }
        if apps_own(clock, &timer) {
            return Err(crate::tr!(always_on::app_s_rhythm));
        }
        Ok(timer)
    }
}

/// An app's rhythm, or a row run by its source's own rules.
fn apps_own(clock: &Clock, timer: &super::Timer) -> bool {
    timer.owner.starts_with(super::rows::APP_PREFIX) || clock.is_own_rules(timer)
}

/// The tools' descriptions with their input schemas: the home line offers them as they are, Thinking as its group.
pub fn specs() -> Vec<Value> {
    let text = |about: &str| json!({ "type": "string", "description": about });
    vec![
        json!({
            "name": FOLLOW_UP,
            "description": "Wake yourself later in this conversation with a task: «через час спроси, как встреча». \
                            You get the task as an event at that time and decide then what to say.",
            "inputSchema": {
                "type": "object",
                "required": ["when", "task"],
                "properties": {
                    "when": text("When: a delay like 30m, 2h, 1d, or a time on the home's clock: HH:MM or YYYY-MM-DDTHH:MM."),
                    "task": text(TASK_WORDS),
                    "title": text(TITLE_WORDS),
                }
            }
        }),
        json!({
            "name": WATCH,
            "description": "Watch something on a rhythm and report in this conversation when it matters: «следи за ценой \
                            билета и скажи, когда станет дешевле 3000». Each run gets the task and the last result. \
                            When this conversation already watches something, the tool names it instead of setting a \
                            second one: change that one with replace, or set another with also. A watch on a web page: \
                            read it with read_page first; when it does not open, tell the person and, if they agree, \
                            set the watch with by: \"agent\".",
            "inputSchema": {
                "type": "object",
                "required": ["what", "every"],
                "properties": {
                    "what": text("The task of each run, with the condition to report on. It begins with the matter, \
                                  not the timer."),
                    "title": text(TITLE_WORDS),
                    "every": text("How often: 5m, 15m, 1h, 1d. As often as the person asked, 5m at least; 15m at least when \
                                   the person named no rhythm."),
                    "from": text("The window's start on the home's clock, HH:MM (default 08:00)."),
                    "to": text("The window's end, HH:MM or 24:00 (default 22:00)."),
                    "until": text("The last day, YYYY-MM-DD, or a span like 7d. Optional."),
                    "replace": text("The id of this conversation's watch this one takes the place of. Optional."),
                    "also": { "type": "boolean", "description": "true: a watch of something else beside this \
                                                              conversation's watches. Optional." },
                    "by": { "type": "string", "enum": [BY_AGENT], "description": "\"agent\": each run is done by the \
                                                              home's connected agent with its own browser, for a page \
                                                              read_page could not open; 1h at least. Optional." },
                }
            }
        }),
        json!({
            "name": EVERY,
            "description": "A regular task in this conversation: «каждое утро в 8 присылай сводку», «по будням в 18:00 \
                            напомни про спорт». Each run does the task and tells its result; use watch instead when it \
                            should speak only on a condition. Give at, or every. Another time or other words for one \
                            that is on: change_timer, never a second one.",
            "inputSchema": {
                "type": "object",
                "required": ["task"],
                "properties": {
                    "task": text("What to do each time, in the person's language. It begins with the matter, not the \
                                  timer."),
                    "title": text(TITLE_WORDS),
                    "at": text("A time on the home's clock, HH:MM: once a day at it."),
                    "days": text("With at: daily (the default), weekdays, weekends, or days like mon,wed,fri."),
                    "every": text("Instead of at: how often, 1h at least, like 3h."),
                    "from": text("With every: the window's start, HH:MM (default 08:00)."),
                    "to": text("With every: the window's end, HH:MM or 24:00 (default 22:00)."),
                    "also": { "type": "boolean", "description": "true: a second one of the same title beside the one \
                                                              that is on, when the person wants both. Optional." },
                }
            }
        }),
        json!({
            "name": TIMERS,
            "description": "The follow-ups, regular tasks and watches of the person and of this conversation, with their \
                            next time and last result. Not the countdown timers that ring (manage_timer).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": CHANGE_TIMER,
            "description": "Change a regular task, a watch or a follow-up by its id from timers: «пусть будет в девять», \
                            «только по средам и субботам», «проверяй раз в час», «и ещё курс евро». Give only what \
                            changes, the rest stays. Never cancel one and set another in its place: it keeps its \
                            history here.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": text("The timer's id."),
                    "at": text("A regular task: the new time on the home's clock, HH:MM."),
                    "days": text("A regular task: the new days, daily, weekdays, weekends, or days like mon,wed,fri."),
                    "every": text("A watch or a regular task by the hour: how often, like 15m or 3h."),
                    "from": text("With a rhythm by the hour: the window's new start, HH:MM."),
                    "to": text("With a rhythm by the hour: the window's new end, HH:MM or 24:00."),
                    "until": text("A watch: the new last day, YYYY-MM-DD, or a span like 7d."),
                    "when": text("A follow-up: the new moment, a delay like 30m, or HH:MM, or YYYY-MM-DDTHH:MM."),
                    "task": text("The whole new task in the person's language, only when what it does changes."),
                    "title": text("The new title, only when the matter changes."),
                }
            }
        }),
        json!({
            "name": CANCEL_TIMER,
            "description": "Cancel a follow-up, a regular task or a watch by its id from timers: «хватит следить за билетами». A bare \
                            «хватит следить» is about this conversation's watch. A countdown timer is manage_timer's.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": { "id": text("The timer's id.") }
            }
        }),
    ]
}

/// Runs one of the tools.
pub fn call(clock: &Clock, asker: &Asker, tool: &str, input: &Value) -> Result<Value, String> {
    match tool {
        FOLLOW_UP => follow_up(clock, asker, input, now_ms()),
        WATCH => watch(clock, asker, input, now_ms()),
        EVERY => every(clock, asker, input, now_ms()),
        TIMERS => Ok(timers(clock, asker)),
        CHANGE_TIMER => change(clock, asker, input, now_ms()),
        CANCEL_TIMER => cancel(clock, asker, input),
        other => Err(crate::tr!(works::there_is_no_such, tool = other)),
    }
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn needed<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    text(input, key).ok_or_else(|| crate::tr!(always_on::field_key_is, key = key))
}

fn room(clock: &Clock, asker: &Asker) -> Result<(), String> {
    let kept = clock.of_owner(&asker.owner).iter().filter(|timer| timer.enabled).count();
    if asker.owner != "thinking" && kept >= AGENT_TIMERS {
        return Err(crate::tr!(always_on::agent_already_has, max = AGENT_TIMERS));
    }
    Ok(())
}

/// `follow_up(when, task)`.
pub fn follow_up(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let task = crate::inbox::cut(needed(input, "task")?, TASK_MAX);
    let at = ahead(needed(input, "when")?, now, clock.zone())?;
    room(clock, asker)?;
    let mut timer = NewTimer::once(&asker.owner, &asker.key, at, &task);
    titled(&mut timer, input);
    tied(&mut timer, asker);
    timer.root = asker.root.clone();
    timer.executor = asker.executor.clone();
    let timer = clock.set_at(timer, now)?;
    Ok(json!({ "id": timer.id, "next": super::local_time(at, clock.zone()) }))
}

/// A follow-up's moment: from half a minute to a year ahead.
fn ahead(when: &str, now: u64, zone: chrono_tz::Tz) -> Result<u64, String> {
    let at = moment_of(when, now, zone).ok_or_else(|| crate::tr!(always_on::did_not_understand, when = when))?;
    if at <= now + 30_000 || at > now + AHEAD_MAX_MS {
        return Err(crate::tr!(always_on::time_can_be));
    }
    Ok(at)
}

/// How often a watch of this asker may run at most, in minutes.
fn watch_least(asker: &Asker, executor: Option<&str>) -> u32 {
    if executor.is_some_and(|executor| executor.starts_with("agent-")) {
        AGENT_RUN_MIN
    } else if asker.person_asked() {
        EVERY_MIN_AGENT
    } else {
        WATCH_MIN
    }
}

/// A rhythm by the hour: how often in a window of the day. What is not given stays as it `was`; `refused` says what is
/// wrong with how often.
fn stepped(input: &Value, was: Option<&When>, least: u32, refused: impl Fn() -> String) -> Result<When, String> {
    let (was_minutes, was_from, was_to) = match was {
        Some(When::Every { minutes, from, to }) => (Some(*minutes), Some(from.as_str()), Some(to.as_str())),
        _ => (None, None, None),
    };
    let minutes = match text(input, "every") {
        Some(every) => minutes_of(every),
        None => was_minutes,
    };
    let minutes = minutes.filter(|minutes| (least..=1440).contains(minutes)).ok_or_else(refused)?;
    let from = text(input, "from").or(was_from).unwrap_or(super::rhythm::WINDOW.0).to_string();
    let to = text(input, "to").or(was_to).unwrap_or(super::rhythm::WINDOW.1).to_string();
    let start = super::rhythm::clock(&from).map(|(hours, minutes)| hours * 60 + minutes);
    if !start.zip(super::rhythm::day_end(&to)).is_some_and(|(start, end)| start < end) {
        return Err(crate::tr!(always_on::day_s_window));
    }
    Ok(When::Every { minutes, from, to })
}

/// The rhythm of a regular task: a time on some days, or one by the hour. What is not given stays as it `was`.
fn regular(input: &Value, was: Option<&When>) -> Result<When, String> {
    let (was_at, was_days) = match was {
        Some(When::At { at, days }) => (Some(at.as_str()), Some(days)),
        _ => (None, None),
    };
    let by_the_hour = text(input, "every").is_some();
    if let Some(at) = text(input, "at").or(was_at.filter(|_| !by_the_hour)) {
        if super::rhythm::clock(at).is_none() {
            return Err(crate::tr!(always_on::give_at_as));
        }
        let days = match (text(input, "days"), was_days) {
            (None, Some(days)) => days.clone(),
            (days, _) => days_of(days)?,
        };
        return Ok(When::At { at: at.to_string(), days });
    }
    if !by_the_hour && (was.is_none() || text(input, "days").is_some()) {
        return Err(crate::tr!(always_on::give_time_at));
    }
    stepped(input, was, EVERY_MIN, || crate::tr!(always_on::how_often_from_once))
}

/// A watch's last day, when it is given.
fn last_day(input: &Value, now: u64, zone: chrono_tz::Tz) -> Result<Option<u64>, String> {
    let Some(until) = text(input, "until") else { return Ok(None) };
    let read = until_of(until, now, zone);
    read.map(Some).ok_or_else(|| crate::tr!(always_on::did_not_understand_until, until = until))
}

/// `watch(what, every, until?)`.
pub fn watch(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let what = crate::inbox::cut(needed(input, "what")?, TASK_MAX);
    needed(input, "every")?;
    let least = watch_least(asker, asker.executor.as_deref());
    let rhythm = stepped(input, None, least, || crate::tr!(always_on::how_often_from, least = least))?;
    let until = last_day(input, now, clock.zone())?;
    // The same watch is not set twice (the hand check of 05.12: «следи за ценой биткоина» a second time set a second
    // watch beside the first). Words cannot tell the same thing from another, so the model is shown what is on.
    let on = on_here(clock, asker, TimerKind::Watch);
    let replaced = match text(input, "replace") {
        Some(id) => {
            Some(on.iter().find(|timer| timer.id == id).map(|timer| timer.id.clone()).ok_or_else(|| {
                format!("Not set: this conversation has no watch {id}. Its watches: {}.", listed(&on))
            })?)
        }
        None if on.is_empty() || input.get("also").and_then(Value::as_bool) == Some(true) => None,
        None => {
            return Err(format!(
                "Not set: this conversation already watches {}. If the person asks about the same thing, set no \
                 second one: tell them it is already watched, or call watch with replace set to its id to change \
                 its task or rhythm. If it is something else, call watch again with also: true.",
                listed(&on)
            ))
        }
    };
    // The one it takes the place of is changed where it is, with its history; one another program ran is set anew.
    if let Some(id) = &replaced {
        if on.iter().any(|timer| timer.id == *id && timer.executor == asker.executor) {
            let title = text(input, "title").map(super::title_of).or_else(|| Some(super::title_of(&what)));
            let change = Change { rhythm: Some(rhythm), until_at: until, task: Some(what), title, at: None };
            return Ok(told(clock, &clock.change(id, change, now)?));
        }
    }
    room(clock, asker)?;
    let mut timer = NewTimer::every(&asker.owner, &asker.key, TimerKind::Watch, rhythm, &what);
    titled(&mut timer, input);
    tied(&mut timer, asker);
    timer.root = asker.root.clone();
    timer.executor = asker.executor.clone();
    timer.until_at = until;
    timer.per_day = PER_DAY;
    let timer = clock.set_at(timer, now)?;
    if let Some(id) = replaced {
        clock.remove(&id);
    }
    Ok(told(clock, &timer))
}

/// A timer just set or changed, for the model.
fn told(clock: &Clock, timer: &super::Timer) -> Value {
    let mut told = json!({
        "id": timer.id,
        "rhythm": super::rhythm_words(timer.rhythm.as_ref()),
        "next": timer.next_at.and_then(|at| super::local_time(at, clock.zone())),
    });
    if !timer.enabled {
        told["on"] = json!(false);
    }
    told
}

/// `change_timer(id, …)`: what is given changes, the rest stays.
pub fn change(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let timer = asker.held(clock, needed(input, "id")?)?;
    let has = |keys: &[&str]| keys.iter().any(|key| text(input, key).is_some());
    let mut change = Change {
        task: text(input, "task").map(|task| crate::inbox::cut(task, TASK_MAX)),
        title: text(input, "title").map(super::title_of),
        ..Change::default()
    };
    let by_the_hour = matches!(timer.rhythm, Some(When::Every { .. }));
    match timer.kind {
        TimerKind::Once => change.at = text(input, "when").map(|when| ahead(when, now, clock.zone())).transpose()?,
        TimerKind::Every if has(&["at", "days", "every"]) || (by_the_hour && has(&["from", "to"])) => {
            change.rhythm = Some(regular(input, timer.rhythm.as_ref())?);
        }
        TimerKind::Watch if has(&["every", "from", "to"]) => {
            let least = watch_least(asker, timer.executor.as_deref());
            let refused = || crate::tr!(always_on::how_often_from, least = least);
            change.rhythm = Some(stepped(input, timer.rhythm.as_ref(), least, refused)?);
        }
        TimerKind::Every | TimerKind::Watch => {}
    }
    if timer.kind == TimerKind::Watch {
        change.until_at = last_day(input, now, clock.zone())?;
    }
    if change.nothing() {
        return Err("Nothing changed: give what is to change — at, days, every, from, to, until, when, task or title."
            .to_string());
    }
    Ok(told(clock, &clock.change(&timer.id, change, now)?))
}

/// The task and the project the asker set it in, kept in its data.
fn tied(timer: &mut NewTimer, asker: &Asker) {
    if asker.data.is_object() {
        timer.data = asker.data.clone();
    }
}

/// The title the model gave, in place of the task's start.
fn titled(timer: &mut NewTimer, input: &Value) {
    if let Some(title) = text(input, "title") {
        timer.title = super::title_of(title);
    }
}

/// The timers of a kind that are on in the asker's conversation.
fn on_here(clock: &Clock, asker: &Asker, kind: TimerKind) -> Vec<super::Timer> {
    clock.all().into_iter().filter(|timer| timer.kind == kind && timer.enabled && asker.here(timer)).collect()
}

/// «Проверить цену биткоина… (id tm-…, каждый час с 08:00 до 22:00)», for the model.
fn listed(timers: &[super::Timer]) -> String {
    timers
        .iter()
        .map(|timer| format!("«{}» (id {}, {})", timer.task, timer.id, super::rhythm_words(timer.rhythm.as_ref())))
        .collect::<Vec<String>>()
        .join(", ")
}

/// `every(task, at|every)`: a regular task, its result told each time (talk/background.rs: a person at the root
/// asked for it).
pub fn every(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let task = crate::inbox::cut(needed(input, "task")?, TASK_MAX);
    let rhythm = regular(input, None)?;
    let mut timer = NewTimer::every(&asker.owner, &asker.key, TimerKind::Every, rhythm, &task);
    titled(&mut timer, input);
    // One regular task of a name in a conversation (the hand check of 23.12: a new time for «Погода в Лиссабоне» set a
    // second one, and the first went on): the model is shown the one that is on.
    let named = |title: &str| crate::memory::text::normalize(title);
    let mut on = on_here(clock, asker, TimerKind::Every);
    on.retain(|known| named(&known.title) == named(&timer.title));
    if !on.is_empty() && input.get("also").and_then(Value::as_bool) != Some(true) {
        return Err(format!(
            "Not set: this conversation already does {}. To give it another time or other words, call change_timer with \
             its id. If the person wants a second one beside it, call every again with also: true.",
            listed(&on)
        ));
    }
    room(clock, asker)?;
    tied(&mut timer, asker);
    timer.root = asker.root.clone();
    timer.executor = asker.executor.clone();
    timer.per_day = PER_DAY;
    let timer = clock.set_at(timer, now)?;
    Ok(told(clock, &timer))
}

/// The days of a regular task: `daily`, `weekdays`, `weekends`, or days like `mon,wed,fri`.
fn days_of(text: Option<&str>) -> Result<Days, String> {
    let Some(text) = text else { return Ok(Days::Daily) };
    let names: Vec<Value> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|name| !name.is_empty())
        .map(|name| Value::String(name.to_lowercase()))
        .collect();
    match names.as_slice() {
        [one] if matches!(one.as_str(), Some("daily" | "weekdays" | "weekends")) => Days::parse(Some(one)),
        _ => Days::parse(Some(&Value::Array(names))),
    }
}

/// `timers()`: what the asker sees.
pub fn timers(clock: &Clock, asker: &Asker) -> Value {
    let zone = clock.zone();
    let seen: Vec<Value> = clock
        .all()
        .into_iter()
        .filter(|timer| asker.sees(clock, timer))
        .map(|timer| {
            json!({
                "id": timer.id,
                "kind": timer.kind.as_str(),
                "title": timer.title,
                "task": timer.task,
                "rhythm": super::rhythm_words(timer.rhythm.as_ref()),
                "next": timer.next_at.and_then(|at| super::local_time(at, zone)),
                "last": timer.last,
                "on": timer.enabled,
            })
        })
        .collect();
    json!(seen)
}

/// `cancel_timer(id)`: only one it holds (`Asker::held`).
pub fn cancel(clock: &Clock, asker: &Asker, input: &Value) -> Result<Value, String> {
    let timer = asker.held(clock, needed(input, "id")?)?;
    clock.remove(&timer.id);
    Ok(json!("cancelled"))
}

/// A moment from `30m`, `2h`, `1d`, `HH:MM` (today, or tomorrow when it passed) or `YYYY-MM-DDTHH:MM` on the home's
/// clock.
pub fn moment_of(text: &str, now: u64, zone: chrono_tz::Tz) -> Option<u64> {
    let text = text.trim();
    if let Some(minutes) = minutes_of(text) {
        return Some(now + minutes as u64 * 60_000);
    }
    let local_now = zone.timestamp_millis_opt(now as i64).single()?;
    let wall = if let Ok(wall) = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M") {
        wall
    } else if let Ok(wall) = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M") {
        wall
    } else {
        let time = NaiveTime::parse_from_str(text, "%H:%M").ok()?;
        let today = local_now.date_naive().and_time(time);
        let at = super::rhythm::moment(zone, today)?;
        if at as u64 > now {
            today
        } else {
            today + chrono::Duration::days(1)
        }
    };
    super::rhythm::moment(zone, wall).map(|at| at.max(0) as u64)
}

/// The end of a watch: the end of a day `YYYY-MM-DD` on the home's clock, or a span like `7d` from now.
pub fn until_of(text: &str, now: u64, zone: chrono_tz::Tz) -> Option<u64> {
    if let Some(minutes) = minutes_of(text) {
        return Some(now + minutes as u64 * 60_000);
    }
    let day = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()?;
    let end = day.and_hms_opt(23, 59, 59)?;
    super::rhythm::moment(zone, end).map(|at| at.max(0) as u64).filter(|end| *end > now)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::inbox::Inbox;
    use crate::storage::Db;

    fn clock() -> Arc<Clock> {
        let db = Arc::new(Db::memory());
        let inbox = Inbox::new(db.clone(), false);
        Clock::new(db, inbox, Arc::new(|| "Europe/Moscow".parse().unwrap()), Arc::new(|| true))
    }

    fn asker(owner: &str, key: &str) -> Asker {
        Asker {
            owner: owner.into(),
            key: key.into(),
            root: "person-p1".into(),
            executor: None,
            keys: Vec::new(),
            reach: Reach::Own,
            data: Value::Null,
        }
    }

    /// The home's face as this person speaks in this chat.
    fn face(person: &str, chat: &str, admin: bool) -> Asker {
        let chat = chat.to_string();
        let reach =
            if admin { Reach::Home { chat: chat.clone(), admin } } else { Reach::Person { chat: chat.clone() } };
        Asker { root: format!("person-{person}"), reach, ..asker("thinking", &crate::inbox::keys::thread(&chat)) }
    }

    fn at(text: &str) -> u64 {
        chrono::DateTime::parse_from_rfc3339(text).unwrap().timestamp_millis() as u64
    }

    #[test]
    fn reads_when_as_a_delay_a_time_of_day_or_a_moment() {
        let zone: chrono_tz::Tz = "Europe/Moscow".parse().unwrap();
        let now = at("2026-12-04T10:00:00+03:00");
        assert_eq!(moment_of("30m", now, zone), Some(now + 30 * 60_000));
        assert_eq!(moment_of("09:00", now, zone), Some(at("2026-12-05T09:00:00+03:00")), "passed: tomorrow");
        assert_eq!(moment_of("18:30", now, zone), Some(at("2026-12-04T18:30:00+03:00")));
        assert_eq!(moment_of("2026-12-24T19:00", now, zone), Some(at("2026-12-24T19:00:00+03:00")));
        assert_eq!(moment_of("когда-нибудь", now, zone), None);
    }

    #[test]
    fn a_watch_is_set_listed_and_cancelled_by_its_conversation() {
        let clock = clock();
        let thinking = asker("thinking", "thread-t1");
        let set = watch(
            &clock,
            &thinking,
            &json!({ "what": "Проверь цену билета, скажи если дешевле 3000", "every": "1h" }),
            now_ms(),
        )
        .unwrap();
        let id = set["id"].as_str().unwrap().to_string();
        let listed = timers(&clock, &thinking);
        assert_eq!(listed.as_array().unwrap().len(), 1);
        // Another agent in another conversation neither sees nor cancels it.
        let other = asker("agent-k2", "thread-t9");
        assert!(timers(&clock, &other).as_array().unwrap().is_empty());
        assert!(cancel(&clock, &other, &json!({ "id": id })).is_err());
        assert_eq!(cancel(&clock, &thinking, &json!({ "id": id })).unwrap(), json!("cancelled"));
        assert!(clock.all().is_empty());
    }

    #[test]
    fn a_timer_takes_the_title_it_is_given_else_its_tasks_start() {
        let clock = clock();
        let agent = asker("agent-k1", "agent-k1");
        let input = json!({ "when": "2m", "task": "Таймер истёк: проверь курс биткоина", "title": "Курс биткоина" });
        let set = follow_up(&clock, &agent, &input, now_ms()).unwrap();
        assert_eq!(clock.get(set["id"].as_str().unwrap()).unwrap().title, "Курс биткоина");
        let set = follow_up(&clock, &agent, &json!({ "when": "3m", "task": "Спроси, как встреча" }), now_ms()).unwrap();
        assert_eq!(clock.get(set["id"].as_str().unwrap()).unwrap().title, "Спроси, как встреча");
    }

    #[test]
    fn an_agents_own_watch_runs_at_most_once_in_fifteen_minutes() {
        let clock = clock();
        let mut agent = asker("agent-k1", "thread-t1");
        agent.root = "agent-k1".into();
        assert!(watch(&clock, &agent, &json!({ "what": "x", "every": "5m" }), now_ms()).is_err());
        assert!(watch(&clock, &agent, &json!({ "what": "x", "every": "15m" }), now_ms()).is_ok());
        // The person asked for it: every 5 minutes is allowed.
        let person = asker("agent-k1", "thread-t1");
        assert!(watch(&clock, &person, &json!({ "what": "y", "every": "5m", "also": true }), now_ms()).is_ok());
    }

    /// A page only the agent's browser opens: Thinking's watch names the agent, which runs it once an hour at most.
    #[test]
    fn a_watch_the_agent_runs_names_it_and_runs_once_an_hour_at_most() {
        let clock = clock();
        let mut thinking = asker("thinking", "thread-t1");
        thinking.executor = Some("agent-k1".into());
        let page = |every: &str| json!({ "what": "Цена кружки на https://shop.example/mug, ниже 5", "every": every });
        assert!(watch(&clock, &thinking, &page("15m"), now_ms()).unwrap_err().contains("60"));
        let set = watch(&clock, &thinking, &page("1h"), now_ms()).unwrap();
        let timer = clock.get(set["id"].as_str().unwrap()).unwrap();
        assert_eq!((timer.kind, timer.executor.as_deref()), (TimerKind::Watch, Some("agent-k1")));
    }

    /// The hand check of 05.12: «следи за ценой биткоина» twice in one chat set two watches.
    #[test]
    fn the_same_conversation_gets_no_second_watch_unless_it_replaces_one_or_is_something_else() {
        let clock = clock();
        let thinking = asker("thinking", "thread-t1");
        let first = watch(&clock, &thinking, &json!({ "what": "Цена биткоина, больше 2%", "every": "1h" }), now_ms())
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let again = watch(&clock, &thinking, &json!({ "what": "Цена биткоина, больше 3%", "every": "1h" }), now_ms());
        let said = again.unwrap_err();
        assert!(said.contains(&first) && said.contains("Цена биткоина, больше 2%"), "{said}");
        assert_eq!(clock.all().len(), 1, "nothing set beside it");
        assert!(
            watch(&clock, &thinking, &json!({ "what": "x", "every": "1h", "replace": "tm-none" }), now_ms()).is_err()
        );
        let second = watch(
            &clock,
            &thinking,
            &json!({ "what": "Цена биткоина, больше 3%", "every": "1h", "replace": first }),
            now_ms(),
        )
        .unwrap();
        let all = clock.all();
        assert_eq!(all.len(), 1, "the first one gave its place");
        assert_eq!(
            (all[0].id.as_str(), all[0].task.as_str()),
            (second["id"].as_str().unwrap(), "Цена биткоина, больше 3%")
        );
        assert!(watch(&clock, &thinking, &json!({ "what": "Погода", "every": "1h", "also": true }), now_ms()).is_ok());
        // Another conversation is not this one's business.
        let other = asker("thinking", "thread-t2");
        assert!(watch(&clock, &other, &json!({ "what": "Цена биткоина", "every": "1h" }), now_ms()).is_ok());
    }

    #[test]
    fn an_agent_keeps_at_most_twenty_timers() {
        let clock = clock();
        let agent = asker("agent-k1", "thread-t1");
        for n in 0..AGENT_TIMERS {
            follow_up(&clock, &agent, &json!({ "when": format!("{}m", n + 2), "task": "x" }), now_ms()).unwrap();
        }
        assert!(follow_up(&clock, &agent, &json!({ "when": "1h", "task": "x" }), now_ms()).is_err());
    }

    #[test]
    fn a_follow_up_too_soon_or_too_far_is_refused() {
        let clock = clock();
        let agent = asker("agent-k1", "thread-t1");
        assert!(follow_up(&clock, &agent, &json!({ "when": "0m", "task": "x" }), now_ms()).is_err());
        assert!(follow_up(&clock, &agent, &json!({ "when": "2030-01-01T00:00", "task": "x" }), now_ms()).is_err());
        assert!(follow_up(&clock, &agent, &json!({ "when": "1h" }), now_ms()).is_err(), "a task is needed");
    }
    /// A regular task: once a day at a time on some days, or every few hours in a window; more often is a watch's.
    #[test]
    fn a_regular_task_runs_at_its_time_on_its_days_and_not_more_often_than_hourly() {
        let clock = clock();
        let person = asker("thinking", "thread-t1");
        let now = now_ms();
        let set = every(&clock, &person, &json!({"task": "Сводка погоды", "at": "08:00", "days": "mon, wed,fri"}), now)
            .unwrap();
        let timer = clock.get(set["id"].as_str().unwrap()).unwrap();
        assert_eq!(timer.kind, TimerKind::Every);
        assert_eq!(timer.rhythm, Some(When::At { at: "08:00".into(), days: Days::On(vec![0, 2, 4]) }));
        assert_eq!((timer.root.as_str(), timer.key.as_str()), ("person-p1", "thread-t1"));
        assert!(timer.next_at.is_some_and(|next| next > now));
        let hourly =
            every(&clock, &person, &json!({"task": "Курс", "every": "3h", "from": "09:00", "to": "21:00"}), now);
        assert!(hourly.is_ok(), "{hourly:?}");
        assert!(every(&clock, &person, &json!({"task": "Часто", "every": "15m"}), now).is_err(), "a watch's work");
        assert!(every(&clock, &person, &json!({"task": "Когда?"}), now).is_err());
        assert!(every(&clock, &person, &json!({"task": "Плохие дни", "at": "08:00", "days": "someday"}), now).is_err());
        assert!(every(&clock, &person, &json!({"task": "Плохое время", "at": "8 утра"}), now).is_err());
        assert_eq!(days_of(Some("weekdays")).unwrap(), Days::Weekdays);
    }

    /// The hand check of 23.12, 41: «по средам и субботам в девять» set a second «Погода в Лиссабоне» beside the first,
    /// which went on. A timer is changed where it is: what is not given stays, and so do its id and its last run.
    #[test]
    fn a_timer_is_changed_where_it_is_and_what_is_not_given_stays() {
        let clock = clock();
        let face = face("p1", "t1", true);
        let now = at("2026-12-23T17:46:00+03:00");
        let given = json!({"task": "Собери погоду в Лиссабоне", "title": "Погода в Лиссабоне", "at": "07:30",
                           "days": "weekdays"});
        let id = every(&clock, &face, &given, now).unwrap()["id"].as_str().unwrap().to_string();
        let with = |more: Value| {
            let mut input = json!({ "id": id });
            input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            input
        };
        // A second one of the same title is a new time for the first, unless the person wants both.
        let again = json!({"task": "Собирай погоду", "title": "Погода в Лиссабоне", "at": "09:00", "days": "wed,sat"});
        let said = every(&clock, &face, &again, now).unwrap_err();
        assert!(said.contains(&id) && said.contains(CHANGE_TIMER), "{said}");
        let changed = change(&clock, &face, &with(json!({"at": "09:00", "days": "wed,sat"})), now).unwrap();
        assert_eq!(changed["id"], json!(id));
        let timer = clock.get(&id).unwrap();
        assert_eq!(timer.rhythm, Some(When::At { at: "09:00".into(), days: Days::On(vec![2, 5]) }));
        assert_eq!(timer.next_at, Some(at("2026-12-26T09:00:00+03:00")), "Saturday, today's nine is past");
        assert_eq!((timer.title.as_str(), timer.task.as_str()), ("Погода в Лиссабоне", "Собери погоду в Лиссабоне"));
        assert_eq!(clock.all().len(), 1, "no second one");
        // The time alone keeps the days; the task alone moves nothing.
        change(&clock, &face, &with(json!({"at": "10:15"})), now).unwrap();
        assert_eq!(clock.get(&id).unwrap().rhythm, Some(When::At { at: "10:15".into(), days: Days::On(vec![2, 5]) }));
        let next = clock.get(&id).unwrap().next_at;
        change(&clock, &face, &with(json!({"task": "Собери погоду в Лиссабоне и в Порту"})), now).unwrap();
        let timer = clock.get(&id).unwrap();
        assert_eq!((timer.task.as_str(), timer.next_at), ("Собери погоду в Лиссабоне и в Порту", next));
        // From a time of the day to one by the hour, and its window.
        change(&clock, &face, &with(json!({"every": "3h"})), now).unwrap();
        change(&clock, &face, &with(json!({"to": "20:00"})), now).unwrap();
        assert_eq!(
            clock.get(&id).unwrap().rhythm,
            Some(When::Every { minutes: 180, from: "08:00".into(), to: "20:00".into() })
        );
        // Refused, with nothing changed: days with no time, too often, nothing given, no such timer.
        for wrong in [json!({"days": "mon"}), json!({"every": "5m"}), json!({}), json!({"when": "2h"})] {
            assert!(change(&clock, &face, &with(wrong.clone()), now).is_err(), "{wrong}");
        }
        assert!(change(&clock, &face, &json!({"id": "tm-none", "at": "09:00"}), now).is_err());
        assert_eq!(clock.get(&id).unwrap().rhythm.map(|rhythm| matches!(rhythm, When::Every { .. })), Some(true));
        // One that is off stays off, and its answer says so.
        clock.switch(&id, false).unwrap();
        assert_eq!(change(&clock, &face, &with(json!({"at": "09:00"})), now).unwrap()["on"], json!(false));
        assert!(!clock.get(&id).unwrap().enabled);
        // Both, when they are wanted.
        clock.switch(&id, true).unwrap();
        let mut both = again.clone();
        both["also"] = json!(true);
        assert!(every(&clock, &face, &both, now).is_ok());
    }

    /// A follow-up and a watch change too; a watch that takes another's place keeps its row.
    #[test]
    fn a_follow_up_and_a_watch_are_changed_where_they_are() {
        let clock = clock();
        let thinking = asker("thinking", "thread-t1");
        let now = now_ms();
        let once = follow_up(&clock, &thinking, &json!({"when": "30m", "task": "Спроси, как встреча"}), now).unwrap();
        let later = change(&clock, &thinking, &json!({"id": once["id"], "when": "2h"}), now).unwrap();
        assert_eq!(later["id"], once["id"]);
        assert_eq!(clock.get(once["id"].as_str().unwrap()).unwrap().next_at, Some(now + 120 * 60_000));
        assert!(change(&clock, &thinking, &json!({"id": once["id"], "when": "0m"}), now).is_err());

        let first = watch(&clock, &thinking, &json!({"what": "Цена биткоина, больше 2%", "every": "1h"}), now).unwrap();
        let input = json!({"what": "Цена биткоина, больше 3%", "every": "2h", "replace": first["id"]});
        assert_eq!(watch(&clock, &thinking, &input, now).unwrap()["id"], first["id"]);
        let input = json!({"id": first["id"], "every": "30m", "until": "7d"});
        change(&clock, &thinking, &input, now).unwrap();
        let kept = clock.get(first["id"].as_str().unwrap()).unwrap();
        assert_eq!(kept.task, "Цена биткоина, больше 3%");
        assert!(matches!(kept.rhythm, Some(When::Every { minutes: 30, .. })) && kept.until_at.is_some());
    }

    /// The face names the timers of the conversation, an agent's among them, so it may change them; another person's are
    /// not theirs, an admin's reach is the page's (clock/routes.rs), and an agent keeps to its own.
    #[test]
    fn the_face_reaches_what_the_agent_set_for_the_person_and_no_other_persons() {
        let clock = clock();
        let now = now_ms();
        let mut agent = asker("agent-k1", "agent-k1");
        agent.data = json!({ "work": "w1", "thread": "p-porto" });
        let task = |title: &str| json!({"task": title, "title": title, "at": "08:00"});
        let set = |asker: &Asker, title: &str| {
            every(&clock, asker, &task(title), now).unwrap()["id"].as_str().unwrap().to_string()
        };
        let agents = set(&agent, "Поезда в Порту");
        let mine = set(&face("p1", "t1", false), "Моя сводка");
        let hers = set(&face("p2", "t2", false), "Её сводка");
        let titles = |asker: &Asker| -> Vec<String> {
            let mut titles: Vec<String> = timers(&clock, asker)
                .as_array()
                .unwrap()
                .iter()
                .map(|timer| timer["title"].as_str().unwrap().to_string())
                .collect();
            titles.sort();
            titles
        };
        let nine = |id: &str| json!({"id": id, "at": "09:00"});
        // The person: their own and what the agent set for them, from any of their chats.
        let person = face("p1", "t1", false);
        assert_eq!(titles(&person), ["Моя сводка", "Поезда в Порту"]);
        assert!(change(&clock, &person, &nine(&agents), now).is_ok());
        assert!(
            change(&clock, &person, &nine(&hers), now).is_err()
                && cancel(&clock, &person, &json!({"id": hers})).is_err()
        );
        // Someone else of the project: what says into its chat.
        let guest = face("p3", "p-porto", false);
        assert_eq!(titles(&guest), ["Поезда в Порту"]);
        // The admin: any by its id.
        assert!(change(&clock, &face("p9", "t9", true), &nine(&hers), now).is_ok());
        // The agent: only what it set, though the person at its root has more.
        assert_eq!(titles(&agent), ["Поезда в Порту"]);
        assert!(change(&clock, &agent, &nine(&mine), now).is_err());
        // An app's rhythm is the app's, for an admin too.
        let app = clock
            .set(NewTimer::every(
                "app-weather",
                "app-weather",
                TimerKind::Every,
                When::At { at: "06:00".into(), days: Days::Daily },
                "x",
            ))
            .unwrap();
        assert!(change(&clock, &face("p9", "t9", true), &nine(&app.id), now).is_err());
    }
}
