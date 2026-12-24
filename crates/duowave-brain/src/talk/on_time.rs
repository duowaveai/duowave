//! A project on time (docs/plans/projects-board.md, §9): the timers the board reads.
//!
//! - **The rhythm** of a project's `every` timer stands under its title, «Каждый день в 08:00».
//! - **The week:** the hub's card of the last seven days of that timer's works, a tile a day, «5 из 7».
//! - **A task's own timer:** an agent's timer set in a task (`data.work`, the home line's `work`) is that task's rule
//!   line, and the task stays on the board while the timer is on.
//!
//! A timer's work names its timer (`origin.timer`, written by `AgentEvents::turn`); the plan carried from run to run
//! is `Works::make`'s.

use chrono::{Datelike, Duration, TimeZone};
use chrono_tz::Tz;
use serde_json::{json, Value};

use super::works::{Work, WorkState};
use super::TalkLayer;
use crate::clock::{Timer, TimerKind};

/// The days the week's card shows, today the last.
const WEEK_DAYS: i64 = 7;
/// A conversation's timers its picture names at most.
const TIMERS_SHOWN: usize = 8;

impl TalkLayer {
    /// Every timer of the home, read from the database the chat keeps; none without it.
    fn timers(&self) -> Vec<Timer> {
        self.chat().map(|chat| crate::clock::all_of(chat.db())).unwrap_or_default()
    }

    /// A project's `every` timer: the one switched on, else the newest.
    pub fn thread_timer(&self, thread: &str) -> Option<Timer> {
        self.timers()
            .into_iter()
            .filter(|timer| timer.kind == TimerKind::Every && timer.thread().as_deref() == Some(thread))
            .max_by_key(|timer| (timer.enabled, timer.created_at))
    }

    /// The rhythm of a project's `every` timer, as its title says it (§9): «Каждый день в 08:00». None — no such timer
    /// on.
    pub fn thread_rhythm(&self, thread: &str) -> Option<String> {
        let timer = self.thread_timer(thread).filter(|timer| timer.enabled)?;
        Some(crate::clock::rhythm_title(timer.rhythm.as_ref()))
    }

    /// The timer an agent set in this task (§9): the one switched on, else the newest.
    pub fn work_timer(&self, work: &str) -> Option<Timer> {
        self.timers()
            .into_iter()
            .filter(|timer| timer.work() == Some(work))
            .max_by_key(|timer| (timer.enabled, timer.created_at))
    }

    /// A conversation's timers for the face's picture (the hand check of 11.12, finding 31: «отмени напоминание про
    /// пианино» found no work and stopped there, the timer «Пианино» stayed): its follow-ups, watches and regular tasks,
    /// the newest first, each by its title, when and id — the words a person calls it by find it, and `change_timer`
    /// and `cancel_timer` take its id. None — nothing set in it.
    pub fn timers_here(&self, thread: &str) -> Option<String> {
        let mut here: Vec<Timer> =
            self.timers().into_iter().filter(|timer| timer.thread().as_deref() == Some(thread)).collect();
        if here.is_empty() {
            return None;
        }
        here.sort_by_key(|timer| std::cmp::Reverse(timer.created_at));
        let items: Vec<String> = here.iter().take(TIMERS_SHOWN).map(named).collect();
        Some(format!(
            "Timers set in this conversation — reminders, regular tasks, watches (the tools of the group `wake`: \
             `timers` lists them, `change_timer` changes one by its id, `cancel_timer` cancels it): {}.",
            items.join("; ")
        ))
    }

    /// The regular task a phrase was said to on its own page (docs/plans/task-threads.md, section 10): it is there, and
    /// the page shows it to this person.
    pub fn timed_of(&self, id: &str, principal: &crate::core::identity::Principal) -> Option<String> {
        let timer = self.timers().into_iter().find(|timer| timer.id == id)?;
        crate::clock::routes::sees(&timer, principal).then_some(timer.id)
    }

    /// The regular task open in front of the person as they said it, in words for a model.
    pub fn timed_words(&self, origin: &super::Origin) -> Option<String> {
        let id = origin.timed.as_deref()?;
        self.timers().iter().find(|timer| timer.id == id).map(named)
    }

    /// The tasks whose timer is on: they stay on the board (§9).
    pub fn watched_tasks(&self) -> Vec<String> {
        self.timers()
            .into_iter()
            .filter(|timer| timer.enabled)
            .filter_map(|timer| timer.work().map(str::to_string))
            .collect()
    }
}

/// A timer by its title, when and id, for a model.
fn named(timer: &Timer) -> String {
    let when = match (timer.kind, timer.next_at) {
        (TimerKind::Once, Some(at)) => format!("once at {}", super::due::clock_of(at, super::due::zone())),
        _ => crate::clock::rhythm_title(timer.rhythm.as_ref()),
    };
    let off = if timer.enabled { "" } else { ", off" };
    format!("«{}» ({}, {when}{off}), id {}", timer.title, timer.kind.as_str(), timer.id)
}

/// The week's card of a timer (§9, the kit's `tiles`): a tile a day, the last seven with today last, «✓» for a day its
/// work ended well, «✗» for one that failed, «—» for none; `big` «5 из 7». None — the timer began nothing this week.
pub fn week_card(timer: &Timer, works: &[Work], now: u64, zone: Tz) -> Option<Value> {
    let today = zone.timestamp_millis_opt(now as i64).single()?.date_naive();
    let first = today - Duration::days(WEEK_DAYS - 1);
    let day_of = |at: u64| zone.timestamp_millis_opt(at as i64).single().map(|time| time.date_naive());
    let runs: Vec<&Work> = works
        .iter()
        .filter(|work| work.origin.timer.as_deref() == Some(timer.id.as_str()))
        .filter(|work| day_of(work.started_at).is_some_and(|day| day >= first && day <= today))
        .collect();
    if runs.is_empty() {
        return None;
    }
    let names = [
        crate::tr!(works::mon),
        crate::tr!(works::tue),
        crate::tr!(works::wed),
        crate::tr!(works::thu),
        crate::tr!(works::fri),
        crate::tr!(works::sat),
        crate::tr!(works::sun),
    ];
    let mut lit = 0;
    let tiles: Vec<Value> = (0..WEEK_DAYS)
        .map(|back| {
            let day = first + Duration::days(back);
            let of_day: Vec<&&Work> = runs.iter().filter(|work| day_of(work.started_at) == Some(day)).collect();
            let value = if of_day.iter().any(|work| matches!(work.state, WorkState::Done | WorkState::Ready)) {
                lit += 1;
                "✓"
            } else if of_day.is_empty() || of_day.iter().any(|work| work.going() || work.state.queued()) {
                "—"
            } else {
                "✗"
            };
            let label = names[day.weekday().num_days_from_monday() as usize].clone();
            json!({ "label": label, "value": value })
        })
        .collect();
    let big = crate::tr!(works::lit_of_days, lit = lit, days = WEEK_DAYS);
    let say = crate::tr!(works::this_week_lit, lit = lit, days = WEEK_DAYS);
    Some(json!({ "big": big, "cap": timer.title, "tiles": tiles, "say": say }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::origin::{Activator, Origin};

    fn timer() -> Timer {
        Timer {
            id: "t1".into(),
            owner: "agent-k1".into(),
            key: "agent-k1".into(),
            kind: TimerKind::Every,
            rhythm: None,
            task: "Пианино".into(),
            title: "Пианино".into(),
            executor: None,
            data: json!({ "thread": "p1" }),
            until_at: None,
            next_at: None,
            last_at: None,
            last: None,
            per_day: 1,
            day_runs: None,
            failures: 0,
            enabled: true,
            root: "agent-k1".into(),
            budget_micro: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn run(id: &str, at: u64, state: WorkState) -> Work {
        let mut origin = Origin::computer(Activator::Text);
        origin.timer = Some("t1".into());
        Work {
            id: id.into(),
            kind: "system".into(),
            face: None,
            executor: "system".into(),
            system: None,
            target: None,
            title: "Пианино".into(),
            state,
            brief: "Пианино".into(),
            again: false,
            outside: false,
            watched: false,
            notes: Vec::new(),
            result: None,
            question: None,
            card: None,
            origin,
            said_at: None,
            tokens: Default::default(),
            started_at: at,
            updated_at: at,
            ended_at: Some(at),
            course: None,
            from_work: None,
            task: id.into(),
            said: None,
            language: "ru".into(),
            due_at: None,
            asked: Default::default(),
            made: Vec::new(),
            lines: Vec::new(),
            plan: None,
            rules: None,
            paused_from: None,
        }
    }

    #[test]
    fn the_week_lights_the_days_its_timers_work_ended_well() {
        let zone: Tz = "Europe/Lisbon".parse().unwrap();
        let day = 24 * 60 * 60_000;
        let now = 1_765_360_000_000;
        let works = vec![
            run("1", now - 6 * day, WorkState::Done),
            run("2", now - 5 * day, WorkState::Failed),
            run("3", now - 3 * day, WorkState::Done),
            run("4", now, WorkState::Done),
            run("5", now - 30 * day, WorkState::Done),
        ];
        let card = week_card(&timer(), &works, now, zone).unwrap();
        assert_eq!(card["big"], "3 из 7");
        let values: Vec<&str> =
            card["tiles"].as_array().unwrap().iter().map(|tile| tile["value"].as_str().unwrap()).collect();
        assert_eq!(values, ["✓", "✗", "—", "✓", "—", "—", "✓"]);
        assert!(week_card(&timer(), &works[4..], now, zone).is_none(), "nothing this week");
    }
}
