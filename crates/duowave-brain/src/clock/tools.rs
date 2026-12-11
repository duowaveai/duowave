//! The clock's tools for agents (docs/plans/always-on.md, section 4): `follow_up(when, task)`, `watch(what, every,
//! until?)`, `every(task, at|every)` — a regular task (stage 5, home-agent.md stage 9) —, `timers()`,
//! `cancel_timer(id)`. Our Thinking gets them as a tool group, not among the steady tools (those
//! keep to 6000 characters); an outside agent gets them on `/mcp/home` by the grant `agent.timers`. An agent sees and
//! cancels only its own timers and those of its conversations.
//!
//! Text in events never sets a timer: only these tools do, within the chain's rights (section 11).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde_json::{json, Value};

use super::rhythm::{minutes_of, Days, When};
use super::{Clock, NewTimer, TimerKind, AGENT_TIMERS, EVERY_MIN_AGENT, PER_DAY, WATCH_MIN};
use crate::utils::time::now_ms;

pub const FOLLOW_UP: &str = "follow_up";
pub const WATCH: &str = "watch";
/// A watch's runs done by the home's agent (`by`).
pub const BY_AGENT: &str = "agent";
/// A watch the agent runs, at most this often: each run is a whole task of the agent's, with its browser.
pub const AGENT_RUN_MIN: u32 = 60;
pub const EVERY: &str = "every";
pub const TIMERS: &str = "timers";
pub const CANCEL_TIMER: &str = "cancel_timer";
/// The tools, by name.
pub const NAMES: [&str; 5] = [FOLLOW_UP, WATCH, EVERY, TIMERS, CANCEL_TIMER];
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
    /// What its timers keep in their data: the task and the project an agent set them in (`{work, thread}`,
    /// docs/plans/projects-board.md, §9). Null — nothing.
    pub data: Value,
}

impl Asker {
    /// A person is at the chain's root: they asked for it, so a watch may run more often.
    fn person_asked(&self) -> bool {
        self.root.starts_with("person-")
    }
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
                            should speak only on a condition. Give at, or every.",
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
                }
            }
        }),
        json!({
            "name": TIMERS,
            "description": "The follow-ups and watches you set and those of this conversation, with their next time and \
                            last result. Not the countdown timers that ring (manage_timer).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": CANCEL_TIMER,
            "description": "Cancel a follow-up or a watch by its id from timers: «хватит следить за билетами». A bare \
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
        CANCEL_TIMER => cancel(clock, asker, input),
        other => Err(crate::tr!("Такого инструмента нет: {tool}.", tool = other)),
    }
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

fn needed<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    text(input, key).ok_or_else(|| crate::tr!("Нужно поле «{key}».", key = key))
}

fn room(clock: &Clock, asker: &Asker) -> Result<(), String> {
    let kept = clock.of_owner(&asker.owner).iter().filter(|timer| timer.enabled).count();
    if asker.owner != "thinking" && kept >= AGENT_TIMERS {
        return Err(crate::tr!("У агента уже {max} таймеров: сначала отмените ненужные.", max = AGENT_TIMERS));
    }
    Ok(())
}

/// `follow_up(when, task)`.
pub fn follow_up(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let task = crate::inbox::cut(needed(input, "task")?, TASK_MAX);
    let when = needed(input, "when")?;
    let at = moment_of(when, now, clock.zone()).ok_or_else(|| {
        crate::tr!("Не понял, когда: «{when}». Нужно 30m, 2h, 1d, ЧЧ:ММ или ГГГГ-ММ-ДДTЧЧ:ММ.", when = when)
    })?;
    if at <= now + 30_000 || at > now + AHEAD_MAX_MS {
        return Err(crate::tr!("Срок может быть от минуты до года вперёд."));
    }
    room(clock, asker)?;
    let mut timer = NewTimer::once(&asker.owner, &asker.key, at, &task);
    titled(&mut timer, input);
    tied(&mut timer, asker);
    timer.root = asker.root.clone();
    timer.executor = asker.executor.clone();
    let timer = clock.set_at(timer, now)?;
    Ok(json!({ "id": timer.id, "next": super::local_time(at, clock.zone()) }))
}

/// `watch(what, every, until?)`.
pub fn watch(clock: &Clock, asker: &Asker, input: &Value, now: u64) -> Result<Value, String> {
    let what = crate::inbox::cut(needed(input, "what")?, TASK_MAX);
    let every = needed(input, "every")?;
    let by_agent = asker.executor.as_deref().is_some_and(|executor| executor.starts_with("agent-"));
    let least = if by_agent {
        AGENT_RUN_MIN
    } else if asker.person_asked() {
        EVERY_MIN_AGENT
    } else {
        WATCH_MIN
    };
    let minutes = minutes_of(every).filter(|minutes| (least..=1440).contains(minutes)).ok_or_else(|| {
        crate::tr!("Как часто: от {least} минут до раза в день, например 15m, 1h, 1d.", least = least)
    })?;
    let from = text(input, "from").unwrap_or(super::rhythm::WINDOW.0).to_string();
    let to = text(input, "to").unwrap_or(super::rhythm::WINDOW.1).to_string();
    let start = super::rhythm::clock(&from).map(|(hours, minutes)| hours * 60 + minutes);
    if !start.zip(super::rhythm::day_end(&to)).is_some_and(|(start, end)| start < end) {
        return Err(crate::tr!("Окно дня задают from и to в виде ЧЧ:ММ, и from раньше to."));
    }
    let until = match text(input, "until") {
        Some(until) => Some(until_of(until, now, clock.zone()).ok_or_else(|| {
            crate::tr!("Не понял, до какого дня: «{until}». Нужно ГГГГ-ММ-ДД или 7d.", until = until)
        })?),
        None => None,
    };
    // The same watch is not set twice (the hand check of 05.12: «следи за ценой биткоина» a second time set a second
    // watch beside the first). Words cannot tell the same thing from another, so the model is shown what is on.
    let on = watching(clock, asker);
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
    room(clock, asker)?;
    let rhythm = When::Every { minutes, from, to };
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
    Ok(json!({
        "id": timer.id,
        "rhythm": super::rhythm_words(timer.rhythm.as_ref()),
        "next": timer.next_at.and_then(|at| super::local_time(at, clock.zone())),
    }))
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

/// The watches on in the asker's conversation that the asker set.
fn watching(clock: &Clock, asker: &Asker) -> Vec<super::Timer> {
    clock
        .of_owner(&asker.owner)
        .into_iter()
        .filter(|timer| timer.kind == TimerKind::Watch && timer.enabled && timer.key == asker.key)
        .collect()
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
    let rhythm = match (text(input, "at"), text(input, "every")) {
        (Some(at), _) => {
            if super::rhythm::clock(at).is_none() {
                return Err(crate::tr!("Время at задают в виде ЧЧ:ММ, например 08:00."));
            }
            When::At { at: at.to_string(), days: days_of(text(input, "days"))? }
        }
        (None, Some(every)) => {
            let minutes = minutes_of(every)
                .filter(|minutes| (EVERY_MIN..=1440).contains(minutes))
                .ok_or_else(|| crate::tr!("Как часто: от часа до раза в день, например 3h. Чаще следит watch."))?;
            let from = text(input, "from").unwrap_or(super::rhythm::WINDOW.0).to_string();
            let to = text(input, "to").unwrap_or(super::rhythm::WINDOW.1).to_string();
            let start = super::rhythm::clock(&from).map(|(hours, minutes)| hours * 60 + minutes);
            if !start.zip(super::rhythm::day_end(&to)).is_some_and(|(start, end)| start < end) {
                return Err(crate::tr!("Окно дня задают from и to в виде ЧЧ:ММ, и from раньше to."));
            }
            When::Every { minutes, from, to }
        }
        (None, None) => return Err(crate::tr!("Нужно время at (ЧЧ:ММ) или ритм every (например 3h).")),
    };
    room(clock, asker)?;
    let mut timer = NewTimer::every(&asker.owner, &asker.key, TimerKind::Every, rhythm, &task);
    titled(&mut timer, input);
    tied(&mut timer, asker);
    timer.root = asker.root.clone();
    timer.executor = asker.executor.clone();
    timer.per_day = PER_DAY;
    let timer = clock.set_at(timer, now)?;
    Ok(json!({
        "id": timer.id,
        "rhythm": super::rhythm_words(timer.rhythm.as_ref()),
        "next": timer.next_at.and_then(|at| super::local_time(at, clock.zone())),
    }))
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
    let mut keys = asker.keys.clone();
    keys.push(asker.key.clone());
    let seen: Vec<Value> = clock
        .seen_by(&asker.owner, &keys)
        .into_iter()
        .map(|timer| {
            json!({
                "id": timer.id,
                "kind": timer.kind.as_str(),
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

/// `cancel_timer(id)`: only its own, or one of its conversations.
pub fn cancel(clock: &Clock, asker: &Asker, input: &Value) -> Result<Value, String> {
    let id = needed(input, "id")?;
    let timer = clock.get(id).ok_or_else(|| crate::tr!("Такого таймера нет."))?;
    if timer.owner != asker.owner && timer.key != asker.key && !asker.keys.contains(&timer.key) {
        return Err(crate::tr!("Этот таймер ставил не этот агент."));
    }
    if timer.owner.starts_with("app-") {
        return Err(crate::tr!("Ритм приложения выключают в «Расписании»."));
    }
    clock.remove(id);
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
            data: Value::Null,
        }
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
        let person = Asker {
            owner: "thinking".into(),
            key: "thread-t1".into(),
            root: "person-p1".into(),
            executor: None,
            keys: Vec::new(),
            data: Value::Null,
        };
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
}
