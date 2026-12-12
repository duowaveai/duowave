//! `host.i18n`'s shared words (docs/plans/radio-and-package-languages.md, B1): what an app reads in what was said
//! (yes, no, stop, a number, a day, a place, a duration) and how it says a date, a time or a number, all from the
//! command packs of the home (`gateway/locales/commands/<code>.json`). One copy of these words for every app and
//! every language, instead of each app keeping its own ru/en lists.
//!
//! QuickJS has no `Intl`, so the wall clock of a time zone is read here too (`chrono-tz`).

use chrono::{DateTime, Datelike, NaiveDateTime, TimeZone, Timelike, Utc};
use duowave_brain::skills::commands::{self, Set};
use duowave_brain::skills::own::clock_skill;
use serde_json::{json, Value};

/// Languages that write a decimal comma: «3,5». The rest write «3.5».
const DECIMAL_COMMA: &[&str] = &["ru", "uk", "be", "de", "es", "fr", "pt", "tr", "id", "vi", "it", "pl", "nl"];

/// Languages whose homes read a clock by 12 hours with AM and PM, on a card: «4:35 PM». Speech always says «16:35»
/// (`clock_skill::say_time`), the way the packs' replies are written.
const HOUR12: &[&str] = &["en", "hi", "bn", "ur", "tl"];

/// One call of an app: the operation and its arguments as JSON, the answer as JSON (`null` when there is none).
pub fn answer(op: &str, args: &Value) -> Value {
    let text = || args["text"].as_str().unwrap_or_default();
    let language = || args["language"].as_str().unwrap_or(duowave_brain::locale::FALLBACK).to_string();
    match op {
        "yes" => Value::Bool(says(text(), |words, plain| words.says_yes(plain))),
        "no" => Value::Bool(says(text(), |words, plain| words.says_no(plain))),
        "stop" => Value::Bool(is_stop(text())),
        "number" => number(text()).map_or(Value::Null, |n| json!(n)),
        "day" => day(text()).map_or(Value::Null, |shift| json!(shift)),
        "place" => place(text()).map_or(Value::Null, Value::String),
        "duration" => duration(text()).map_or(Value::Null, |seconds| json!(seconds)),
        "clock" => clock(args["timezone"].as_str(), args["at"].as_i64()).unwrap_or(Value::Null),
        "time" => {
            Value::String(time(&language(), args["hour"].as_u64(), args["minute"].as_u64(), args["spoken"].as_bool()))
        }
        "date" => date(&language(), args["timezone"].as_str(), args["at"].as_i64()).map_or(Value::Null, Value::String),
        "weekday" => Value::String(nth(&language(), "clock.weekdays", args["index"].as_u64().unwrap_or(0) as usize)),
        "month" => Value::String(nth(&language(), "clock.months", args["index"].as_u64().unwrap_or(0) as usize)),
        "sayDuration" => {
            Value::String(commands::say_duration(&language(), args["seconds"].as_i64().unwrap_or(0), false))
        }
        "decimal" => decimal(&language(), args["value"].as_f64(), args["digits"].as_u64()),
        _ => Value::Null,
    }
}

/// The text as the packs compare it: lower case, no punctuation, no «please» or wake word.
fn plain(text: &str) -> String {
    commands::normalize(text)
}

/// Whether any pack the home holds takes the whole text: a home in German still hears «yes».
fn says(text: &str, take: impl Fn(&commands::Words, &str) -> bool) -> bool {
    let plain = plain(text);
    !plain.is_empty() && commands::held().iter().any(|pack| take(&pack.words, &plain))
}

/// «Стоп», «хватит», «stop», «basta»: the packs' stop command, as said or as heard while something plays.
fn is_stop(text: &str) -> bool {
    commands::find(Set::Main, text).is_some_and(|found| found.id == "stop")
        || commands::find(Set::WhileBusy, text).is_some_and(|found| found.id.starts_with("stop"))
}

fn number(text: &str) -> Option<f64> {
    let plain = plain(text);
    commands::read_as(&plain, |words| words.find_number(&plain))
}

fn day(text: &str) -> Option<i64> {
    let plain = plain(text);
    let split: Vec<&str> = plain.split(' ').collect();
    commands::read_as(&plain, |words| words.day_in(&split))
}

fn place(text: &str) -> Option<String> {
    let plain = plain(text);
    commands::read_as(&plain, |words| words.place_in(&plain))
}

fn duration(text: &str) -> Option<u64> {
    let plain = plain(text);
    commands::read_as(&plain, |words| words.parse_duration(&plain))
}

/// The moment (`at`, ms since the epoch; none — now) on the wall clock of a time zone (none or unknown — the
/// computer's own).
fn wall(timezone: Option<&str>, at: Option<i64>) -> Option<NaiveDateTime> {
    let moment: DateTime<Utc> = match at {
        Some(ms) => Utc.timestamp_millis_opt(ms).single()?,
        None => Utc::now(),
    };
    clock_skill::wall_clock(moment, timezone.filter(|zone| !zone.is_empty()))
}

/// The wall clock as parts: the month from 1, the weekday from Monday = 0 (the packs' `clock.weekdays` order).
fn clock(timezone: Option<&str>, at: Option<i64>) -> Option<Value> {
    let wall = wall(timezone, at)?;
    Some(json!({
        "year": wall.year(),
        "month": wall.month(),
        "day": wall.day(),
        "hour": wall.hour(),
        "minute": wall.minute(),
        "second": wall.second(),
        "weekday": wall.weekday().num_days_from_monday(),
    }))
}

/// «16:35»; on a card of a 12-hour language «4:35 PM». Spoken (`spoken`) — always «16:35».
fn time(language: &str, hour: Option<u64>, minute: Option<u64>, spoken: Option<bool>) -> String {
    let (hour, minute) = (hour.unwrap_or(0) % 24, minute.unwrap_or(0) % 60);
    if spoken != Some(true) && HOUR12.contains(&base(language)) {
        let half = if hour < 12 { "AM" } else { "PM" };
        let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
        return format!("{twelve}:{minute:02} {half}");
    }
    format!("{hour:02}:{minute:02}")
}

/// «2 ноября», «November 2», «2. November».
fn date(language: &str, timezone: Option<&str>, at: Option<i64>) -> Option<String> {
    Some(clock_skill::say_day_month(language, &wall(timezone, at)?))
}

/// An item of a pack's list in a language, else in English; out of the list — its number.
fn nth(language: &str, id: &str, index: usize) -> String {
    commands::list(language, id)
        .get(index)
        .cloned()
        .or_else(|| commands::list(duowave_brain::locale::FALLBACK, id).get(index).cloned())
        .unwrap_or_else(|| (index + 1).to_string())
}

/// A number with `digits` after the point (none — as few as it needs, up to 2), with the language's decimal mark.
fn decimal(language: &str, value: Option<f64>, digits: Option<u64>) -> Value {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return Value::Null;
    };
    let text = match digits {
        Some(digits) => format!("{value:.*}", digits.min(6) as usize),
        None => {
            let fixed = format!("{value:.2}");
            fixed.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    };
    let text = if DECIMAL_COMMA.contains(&base(language)) { text.replace('.', ",") } else { text };
    Value::String(text)
}

/// `pt-BR` → `pt`.
fn base(language: &str) -> &str {
    language.split(['-', '_']).next().unwrap_or(language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(op: &str, args: Value) -> Value {
        answer(op, &args)
    }

    #[test]
    fn yes_no_and_stop_come_from_the_packs() {
        assert_eq!(ask("yes", json!({"text": "Да"})), json!(true));
        assert_eq!(ask("yes", json!({"text": "yes please"})), json!(true));
        assert_eq!(ask("no", json!({"text": "нет"})), json!(true));
        assert_eq!(ask("no", json!({"text": "nope"})), json!(true));
        assert_eq!(ask("yes", json!({"text": "включи радио"})), json!(false));
        assert_eq!(ask("stop", json!({"text": "стоп"})), json!(true));
        assert_eq!(ask("stop", json!({"text": "stop the music"})), json!(true));
        assert_eq!(ask("stop", json!({"text": "включи джаз"})), json!(false));
    }

    #[test]
    fn numbers_days_and_durations_are_read_in_words() {
        assert_eq!(ask("number", json!({"text": "станция двадцать пять"})), json!(25.0));
        assert_eq!(ask("number", json!({"text": "number 3"})), json!(3.0));
        assert_eq!(ask("day", json!({"text": "погода завтра"})), json!(1));
        assert_eq!(ask("day", json!({"text": "weather tomorrow"})), json!(1));
        assert_eq!(ask("duration", json!({"text": "пять минут"})), json!(300));
        assert_eq!(ask("number", json!({"text": "радио"})), Value::Null);
    }

    #[test]
    fn the_clock_of_a_time_zone_and_its_words() {
        // 2026-12-12 06:30 UTC: Bangkok is 13:30, a Saturday.
        let at = 1_797_057_000_000_i64;
        let clock = ask("clock", json!({"timezone": "Asia/Bangkok", "at": at}));
        assert_eq!((clock["hour"].clone(), clock["minute"].clone()), (json!(13), json!(30)));
        assert_eq!(clock["weekday"], json!(5));
        assert_eq!(ask("date", json!({"language": "ru", "timezone": "Asia/Bangkok", "at": at})), json!("12 декабря"));
        assert_eq!(ask("date", json!({"language": "en", "timezone": "UTC", "at": at})), json!("December 12"));
        assert_eq!(ask("weekday", json!({"language": "ru", "index": 5})), json!("суббота"));
        assert_eq!(ask("month", json!({"language": "en", "index": 11})), json!("December"));
    }

    #[test]
    fn times_and_numbers_as_each_language_writes_them() {
        assert_eq!(ask("time", json!({"language": "ru", "hour": 16, "minute": 5})), json!("16:05"));
        assert_eq!(ask("time", json!({"language": "en", "hour": 16, "minute": 5})), json!("4:05 PM"));
        assert_eq!(ask("time", json!({"language": "en", "hour": 0, "minute": 0})), json!("12:00 AM"));
        assert_eq!(ask("time", json!({"language": "en", "hour": 16, "minute": 5, "spoken": true})), json!("16:05"));
        assert_eq!(ask("decimal", json!({"language": "ru", "value": 3.5})), json!("3,5"));
        assert_eq!(ask("decimal", json!({"language": "de-AT", "value": 92.1, "digits": 2})), json!("92,10"));
        assert_eq!(ask("decimal", json!({"language": "en", "value": 3.0})), json!("3"));
        assert_eq!(ask("sayDuration", json!({"language": "ru", "seconds": 90})), json!("1 минута 30 секунд"));
    }
}
