//! A work with a time (docs/plans/agent-first-decisions.md, stage 2; finding 25 of the hand check of 09.12): «через
//! минуту найди …» does not start now. The time is read where the work is made — the face's `when`, else the phrase
//! itself, by the command packs' words — and the work waits in the queue with its `due_at`; its card says «в 18:52».
//! A timer of the layer starts it when due. The timers are set again after a restart from the works that still wait
//! (`Works::open` keeps them queued).
//!
//! - A time not later than now by `SLACK_MS` is now: the work starts at once.
//! - Late by more than `LATE_MS` (the gateway was off): it is let go, as a delayed command is (later_skill.rs).
//! - Each wait and each start is an event of the work's course: `work.waits`, `work.due`.

use std::sync::Arc;

use chrono::{Duration, TimeZone, Utc};
use chrono_tz::Tz;

use super::works::{Work, WorkState};
use super::{pack, TalkLayer};
use crate::skills::commands::{self, ClockTime, When};
use crate::skills::own::alarms_skill::DEFAULT_TIMEZONE;
use crate::utils::time::now_ms;
use duowave_base::course;

/// A time this close to now is now.
pub const SLACK_MS: u64 = 20_000;
/// Late by more than this, a waiting work is let go.
pub const LATE_MS: u64 = 30 * 60_000;
const DAY_MS: u64 = 86_400_000;

/// The home's time zone: the computer's, else the one the station last named, else the gateway's default.
pub fn zone() -> Tz {
    crate::dialog::llm::limits::home_timezone()
        .and_then(|zone| zone.parse().ok())
        .unwrap_or_else(|| DEFAULT_TIMEZONE.parse().unwrap_or(Tz::UTC))
}

/// When a task said with a time is due, ms since the epoch: the packs' words («через минуту», «в 18:30», «tomorrow at
/// 7 pm»), a clock time alone («18:52») or an RFC 3339 time. None: no time in it, or one not later than now.
pub fn due_of(said: &str, now: u64, zone: Tz) -> Option<u64> {
    let said = said.trim();
    if said.is_empty() {
        return None;
    }
    let at = match chrono::DateTime::parse_from_rfc3339(said) {
        Ok(at) => Some(at.timestamp_millis().max(0) as u64),
        Err(_) => {
            let text = crate::skills::text::normalize(said);
            let when = commands::read_as(said, |words| words.when_in(&text)).or_else(|| clock_alone(&text));
            when.and_then(|when| at_of(when, now, zone))
        }
    };
    at.filter(|at| *at > now + SLACK_MS)
}

/// The face's `when` holds only what the person said: its words, in their order, are in the phrase. One the model
/// made up is no time (the hand check of 11.12: «найти фильм на вечер» came with `when` «через минуту» nobody said, and
/// the work waited a minute). The words are compared, never read: the same in every language.
pub fn said_in(when: &str, phrase: &str) -> bool {
    let words = |text: &str| {
        crate::skills::text::normalize(text)
            .split(' ')
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let (when, phrase) = (words(when), words(phrase));
    !when.is_empty() && phrase.windows(when.len()).any(|window| window == when.as_slice())
}

/// The same for a phrase handed as it is: only a time said at its head («через минуту найди …», «завтра в 9 утра
/// пришли сводку») — one said later belongs to the task («сеансы на завтра в 19:00»).
pub fn due_first(phrase: &str, now: u64, zone: Tz) -> Option<u64> {
    let text = crate::skills::text::normalize(phrase);
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    let when = commands::read_as(phrase, |pack| pack.when_first(&words).map(|(when, _)| when))?;
    at_of(when, now, zone).filter(|at| *at > now + SLACK_MS)
}

/// «18:52» said alone: today's, or tomorrow's when it has passed.
fn clock_alone(text: &str) -> Option<When> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let (hours, minutes) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?);
    (hours < 24 && minutes < 60 && text.trim().len() <= 5)
        .then_some(When::At { day: 0, clock: ClockTime { hours, minutes } })
}

/// The moment of a «when» read: so many seconds on, or a clock time on a day where the home is.
fn at_of(when: When, now: u64, zone: Tz) -> Option<u64> {
    match when {
        When::After(seconds) => Some(now + seconds * 1000),
        When::At { day, clock } => {
            let local = Utc.timestamp_millis_opt(now as i64).single()?.with_timezone(&zone);
            let wall = (local.date_naive() + Duration::days(day)).and_hms_opt(clock.hours, clock.minutes, 0)?;
            let at = zone.from_local_datetime(&wall).earliest()?.timestamp_millis().max(0) as u64;
            // «в 7:30» said at 8:00: tomorrow's.
            Some(if at <= now && day == 0 { at + DAY_MS } else { at })
        }
    }
}

/// «в 18:52», «завтра в 09:00», «at 18:52»: a moment on the home's clock, in a language.
pub fn when_words(language: &str, at: u64, now: u64, zone: Tz) -> String {
    use crate::skills::own::clock_skill::{say_day_and_time, wall_clock};
    let wall =
        |ms: u64| Utc.timestamp_millis_opt(ms as i64).single().and_then(|moment| wall_clock(moment, Some(zone.name())));
    match (wall(at), wall(now)) {
        (Some(at), Some(now)) => say_day_and_time(language, &at, &now),
        _ => String::new(),
    }
}

/// «HH:MM» on the home's clock: the agent's note names the time so.
pub fn clock_of(at: u64, zone: Tz) -> String {
    Utc.timestamp_millis_opt(at as i64)
        .single()
        .map(|moment| moment.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// The card's line of a work that waits for its time: «Начнётся в 18:52». None: it does not wait for one.
pub fn waits_line(work: &Work) -> Option<String> {
    let due = work.due_at.filter(|_| work.state.queued())?;
    let language = Some(work.language.as_str()).filter(|code| !code.is_empty()).unwrap_or("ru");
    let when = when_words(language, due, now_ms(), zone());
    Some(pack::fill(pack::of(language).work.system.starts_at, &[("when", &when)]))
}

impl TalkLayer {
    /// The work waits for its time: queued, the course's `work.waits`, and a timer. `from`: where the time was read
    /// (`face`: the face's `when`, `phrase`: the phrase itself).
    pub(super) fn wait_until_due(&self, work: &Work, due_at: u64, from: &str) -> Work {
        let work = self
            .works
            .update(&work.id, |work| {
                work.state = WorkState::Queued;
                work.due_at = Some(due_at);
            })
            .unwrap_or_else(|| work.clone());
        let zone = zone();
        tracing::info!(target: "talk", "work {}: waits until {}", work.id, clock_of(due_at, zone));
        if let Some(db) = self.works.db() {
            let mut event = course::Event::new(
                work.course.clone().unwrap_or_else(|| course::NONE.into()),
                course::kinds::WORK_WAITS,
                work.origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.into()),
                course::How::Said,
            )
            .work(work.id.clone())
            .text(clock_of(due_at, zone))
            .data(serde_json::json!({ "due_at": due_at, "from": from }));
            if let Some(system) = &work.system {
                event = event.system(system.clone());
            }
            db.course().write(event);
        }
        self.told(&work, "queued");
        self.start_when_due(&work.id, due_at);
        work
    }

    /// A timer that starts the work when due.
    pub(super) fn start_when_due(&self, id: &str, due_at: u64) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        let (me, id) = (self.me.clone(), id.to_string());
        handle.spawn(async move {
            let wait = due_at.saturating_sub(now_ms());
            tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
            if let Some(layer) = me.upgrade() {
                layer.start_due(&id);
            }
        });
    }

    /// A waiting work's time came: it starts, or is let go when it is late by more than `LATE_MS`. A work no longer
    /// waiting (stopped, started) is left as it is.
    pub fn start_due(&self, id: &str) {
        let Some(work) = self.works.get(id).filter(|work| work.state.queued()) else { return };
        let Some(due_at) = work.due_at else { return };
        let now = now_ms();
        if due_at > now + 1000 {
            self.start_when_due(id, due_at);
            return;
        }
        // A move of the hub holds the home: the work starts after it, here or on the new hub (its due time moved with it).
        if self.held() {
            self.start_when_due(id, now + 15_000);
            return;
        }
        let late = now.saturating_sub(due_at);
        let started = late <= LATE_MS;
        if let Some(db) = self.works.db() {
            let mut event = course::Event::new(
                work.course.clone().unwrap_or_else(|| course::NONE.into()),
                course::kinds::WORK_DUE,
                course::DUOWAVE.to_string(),
                course::How::Seen,
            )
            .work(work.id.clone())
            .data(serde_json::json!({ "due_at": due_at, "late_ms": late, "started": started }));
            if let Some(system) = &work.system {
                event = event.system(system.clone());
            }
            db.course().write(event);
        }
        if !started {
            tracing::info!(target: "talk", "work {id}: late by {} min, let go", late / 60_000);
            if let Some(work) = self.works.update(id, |work| {
                work.state = WorkState::Interrupted;
                work.ended_at = Some(now);
            }) {
                self.told(&work, "interrupted");
            }
            return;
        }
        tracing::info!(target: "talk", "work {id}: its time came, it starts");
        // Another run of its task goes: from now on it waits for that one's end, not for a time.
        if self.run_before(&work).is_some() {
            let waits = self.works.update(id, |work| work.due_at = None).unwrap_or(work);
            self.enqueue(&waits, None);
            return;
        }
        if let Err(refusal) = self.launch(work) {
            tracing::warn!(target: "talk", "work {id} could not start at its time: {refusal:?}");
        }
    }

    /// After a start: the works that still wait for their time get their timers again.
    pub(super) fn due_after_restart(self: &Arc<Self>) {
        for work in self.works.all(None, Some(WorkState::Queued)) {
            if let Some(due_at) = work.due_at {
                self.start_when_due(&work.id, due_at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moscow() -> Tz {
        "Europe/Moscow".parse().unwrap()
    }

    /// 18:51:00 in Moscow on 09.12.2026.
    fn now() -> u64 {
        moscow().with_ymd_and_hms(2026, 12, 9, 18, 51, 0).unwrap().timestamp_millis() as u64
    }

    #[test]
    fn a_time_is_read_from_the_words_said_a_clock_or_rfc_3339() {
        let (now, zone) = (now(), moscow());
        assert_eq!(due_of("через минуту найди три рецепта", now, zone), Some(now + 60_000));
        assert_eq!(due_of("через минуту", now, zone), Some(now + 60_000));
        assert_eq!(due_of("find three dinner recipes in ten minutes", now, zone), Some(now + 600_000));
        assert_eq!(due_of("18:52", now, zone), Some(now + 60_000));
        assert_eq!(due_of("в 18:00", now, zone), Some(now + 23 * 3_600_000 + 9 * 60_000), "passed: tomorrow's");
        assert_eq!(due_of("2026-12-09T19:00:00+03:00", now, zone), Some(now + 9 * 60_000));
        assert_eq!(due_of("найди три рецепта", now, zone), None, "no time");
        assert_eq!(due_of("2026-12-09T18:00:00+03:00", now, zone), None, "a time past is now");
        assert_eq!(due_of("", now, zone), None);
        // A phrase handed as it is: only a time said at its head.
        assert_eq!(due_first("Через минуту найди три рецепта ужина", now, zone), Some(now + 60_000));
        assert_eq!(due_first("покажи сеансы на завтра в 19:00", now, zone), None, "the task's own time");
        assert_eq!(due_first("найди три рецепта", now, zone), None);
    }

    #[test]
    fn the_faces_time_is_one_only_when_its_words_are_in_the_phrase() {
        assert!(said_in("через минуту", "Найди три рецепта ужина через минуту"));
        assert!(said_in("in ten minutes", "find three dinner recipes in ten minutes"));
        assert!(said_in("в 18:30", "в 18:30 пришли сводку"));
        assert!(!said_in("через минуту", "найти фильм на вечер, триллер или боевик, что-то свежее"), "made up");
        assert!(!said_in("2026-12-09T19:00:00+03:00", "найди три рецепта в 19:00"), "not the words said");
        assert!(!said_in("минуту", "через минутку найди"), "a whole word, not a part of one");
        assert!(!said_in("", "через минуту"));
    }

    #[test]
    fn the_time_is_said_on_the_homes_clock_in_the_works_language() {
        let (now, zone) = (now(), moscow());
        assert_eq!(when_words("ru", now + 60_000, now, zone), "в 18:52");
        assert_eq!(when_words("en", now + 60_000, now, zone), "at 18:52");
        assert_eq!(when_words("ru", now + 14 * 3_600_000, now, zone), "завтра в 08:51");
        assert_eq!(clock_of(now + 60_000, zone), "2026-12-09 18:52");
    }
}
