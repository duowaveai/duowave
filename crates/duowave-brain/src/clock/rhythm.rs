//! Rhythms (docs/plans/always-on.md, section 4; docs/plans/plugin-schedules.md): when something comes due — a time of
//! day on some days, every so many minutes within a window of the day, or once. One parser for the clock's timers and
//! the apps' schedules, moved here from the apps' scheduler so that the clock on the brain floor counts the same times.

use chrono::{Datelike, Duration, NaiveDateTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `every`: from 5 minutes to a day.
pub const EVERY_MIN: u32 = 5;
pub const EVERY_MAX: u32 = 1440;
/// `every`'s window of the day when the manifest names none (the owner's decision 1).
pub const WINDOW: (&str, &str) = ("08:00", "22:00");
pub const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The days a time of day holds on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Days {
    Daily,
    Weekdays,
    Weekends,
    /// Days of the week, Monday 0.
    On(Vec<u8>),
}

impl Days {
    pub fn holds(&self, day: Weekday) -> bool {
        let index = day.num_days_from_monday() as u8;
        match self {
            Days::Daily => true,
            Days::Weekdays => index < 5,
            Days::Weekends => index >= 5,
            Days::On(days) => days.contains(&index),
        }
    }

    pub fn parse(value: Option<&Value>) -> Result<Days, String> {
        match value {
            None => Ok(Days::Daily),
            Some(Value::String(text)) => match text.as_str() {
                "daily" => Ok(Days::Daily),
                "weekdays" => Ok(Days::Weekdays),
                "weekends" => Ok(Days::Weekends),
                other => Err(crate::tr!("days «{other}» — daily, weekdays, weekends или список дней", other = other)),
            },
            Some(Value::Array(days)) => {
                let mut on = Vec::new();
                for day in days {
                    let name = day.as_str().unwrap_or_default();
                    let index = WEEK
                        .iter()
                        .position(|known| *known == name)
                        .ok_or_else(|| crate::tr!("день «{name}» — mon … sun", name = name))?;
                    if !on.contains(&(index as u8)) {
                        on.push(index as u8);
                    }
                }
                if on.is_empty() {
                    return Err(crate::tr!("days — пустой список"));
                }
                on.sort_unstable();
                Ok(Days::On(on))
            }
            Some(_) => Err(crate::tr!("days — строка или список дней")),
        }
    }
}

/// When a job comes due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum When {
    /// A time of day where the station is — `HH:MM`, or `{key}`: a string setting of the plugin, read at each count —
    /// on some days.
    At { at: String, days: Days },
    /// Every so many minutes within a window of the day (`HH:MM`–`HH:MM`, `24:00` the day's end).
    Every { minutes: u32, from: String, to: String },
    /// Once, at a moment (ms since the epoch).
    Once { at_ms: i64 },
}

/// `HH:MM` (or `H:MM`) as hours and minutes; 24:00 is not a time of day.
pub fn clock(text: &str) -> Option<(u32, u32)> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let two = minutes.len() == 2 && (1..=2).contains(&hours.len());
    let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
    (two && hours < 24 && minutes < 60).then_some((hours, minutes))
}

/// The end of a window in minutes of the day: `HH:MM`, or `24:00` — the day's end.
pub fn day_end(text: &str) -> Option<u32> {
    if text.trim() == "24:00" {
        return Some(1440);
    }
    clock(text).map(|(hours, minutes)| hours * 60 + minutes)
}

/// `5m`, `2h`, `1d` as minutes.
pub fn minutes_of(text: &str) -> Option<u32> {
    let text = text.trim();
    let unit = text.chars().last()?;
    let number: u32 = text[..text.len() - unit.len_utf8()].parse().ok()?;
    match unit {
        'm' => Some(number),
        'h' => number.checked_mul(60),
        'd' => number.checked_mul(1440),
        _ => None,
    }
}

/// A repeat: `at` (+ `days`) or `every` (+ `from`, `to`) — exactly one.
pub fn when_of(item: &Value, at: &str, problems: &mut Vec<String>) -> Option<When> {
    match (item.get("at"), item.get("every")) {
        (Some(time), None) => {
            let time = time.as_str().unwrap_or_default().trim().to_string();
            let setting = time.strip_prefix('{').and_then(|rest| rest.strip_suffix('}'));
            if setting.is_none_or(|key| key.is_empty()) && clock(&time).is_none() {
                problems.push(crate::tr!(
                    "{at}: at «{time}» — ЧЧ:ММ или {key} строковой настройки",
                    at = at,
                    time = time
                ));
            }
            match Days::parse(item.get("days")) {
                Ok(days) => Some(When::At { at: time, days }),
                Err(why) => {
                    problems.push(format!("{at}: {why}"));
                    None
                }
            }
        }
        (None, Some(every)) => {
            let minutes =
                every.as_str().and_then(minutes_of).filter(|minutes| (EVERY_MIN..=EVERY_MAX).contains(minutes));
            if minutes.is_none() {
                problems.push(crate::tr!("{at}: every — от 5m до 1d: не чаще раза в 5 минут", at = at));
            }
            let from = item.get("from").and_then(Value::as_str).unwrap_or(WINDOW.0).trim().to_string();
            let to = item.get("to").and_then(Value::as_str).unwrap_or(WINDOW.1).trim().to_string();
            let start = clock(&from).map(|(hours, minutes)| hours * 60 + minutes);
            if !start.zip(day_end(&to)).is_some_and(|(start, end)| start < end) {
                problems.push(crate::tr!("{at}: from и to — ЧЧ:ММ, from раньше to (24:00 — конец дня)", at = at));
            }
            if item.get("days").is_some() {
                problems.push(crate::tr!("{at}: days — только у at", at = at));
            }
            minutes.map(|minutes| When::Every { minutes, from, to })
        }
        _ => {
            problems.push(crate::tr!("{at}: ровно одно из at и every", at = at));
            None
        }
    }
}

/// A wall-clock time where the station is, as a moment: a time the clock skips (spring) moves on to the first that
/// exists, a time it repeats (autumn) is the first of the two.
pub fn moment(zone: Tz, wall: NaiveDateTime) -> Option<i64> {
    (0..=180).find_map(|minutes| {
        zone.from_local_datetime(&(wall + Duration::minutes(minutes)))
            .earliest()
            .map(|moment| moment.timestamp_millis())
    })
}

/// When a job comes due next after `after` (ms since the epoch), where the station is; None — never again.
/// `setting` reads a string setting of the plugin for `at: "{key}"`.
pub fn next_after(when: &When, after: i64, zone: Tz, setting: &dyn Fn(&str) -> Option<String>) -> Option<i64> {
    let today = Utc.timestamp_millis_opt(after).single()?.with_timezone(&zone).date_naive();
    match when {
        When::Once { at_ms } => (*at_ms > after).then_some(*at_ms),
        When::At { at, days } => {
            let text = match at.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
                Some(key) => setting(key)?,
                None => at.clone(),
            };
            let (hours, minutes) = clock(&text)?;
            (0..=8).find_map(|shift| {
                let day = today + Duration::days(shift);
                if !days.holds(day.weekday()) {
                    return None;
                }
                moment(zone, day.and_hms_opt(hours, minutes, 0)?).filter(|due| *due > after)
            })
        }
        When::Every { minutes, from, to } => {
            let (hours, start) = clock(from)?;
            let (start, end, step) = (hours * 60 + start, day_end(to)?.min(1439), (*minutes).max(EVERY_MIN));
            (0..=2).find_map(|shift| {
                let day = today + Duration::days(shift);
                (start..=end).step_by(step as usize).find_map(|minute| {
                    moment(zone, day.and_hms_opt(minute / 60, minute % 60, 0)?).filter(|due| *due > after)
                })
            })
        }
    }
}
