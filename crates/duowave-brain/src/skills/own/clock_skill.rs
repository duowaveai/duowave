//! Time and date where the station is, without the model: the most frequent question, answered at once. The words of
//! days and months and the ways a moment is said are the command packs' (`clock` replies), in the phrase's language;
//! the reminders and the delayed commands say their times with them too.

use chrono::{DateTime, Datelike, Local, NaiveDateTime, Offset, Timelike, Utc};
use chrono_tz::Tz;
use futures::future::BoxFuture;

use crate::skills::capabilities::{CapabilityName, Intent};
use crate::skills::commands;
use crate::skills::skill::{ExecutionContext, Outcome, OwnSkill};

/// The wall clock in a time zone; the server's own for none or one the gateway does not know. None where the local
/// time is past an end of chrono's range, as it is within hours of one in a zone off UTC (`naive_local()` panics).
pub fn wall_clock(now: DateTime<Utc>, timezone: Option<&str>) -> Option<NaiveDateTime> {
    let offset = match timezone.and_then(|zone| zone.parse::<Tz>().ok()) {
        Some(zone) => now.with_timezone(&zone).offset().fix(),
        None => now.with_timezone(&Local).offset().fix(),
    };
    now.naive_utc().checked_add_offset(offset)
}

/// «16:35», hours in two digits, as ru-RU writes `{hour: '2-digit', minute: '2-digit'}`; every language says it so.
pub fn say_time(clock: &NaiveDateTime) -> String {
    format!("{:02}:{:02}", clock.hour(), clock.minute())
}

/// An item of a list of the packs' replies (weekdays, months): the language's, else the English one's; a list cut
/// short — the item's number.
fn nth(language: &str, id: &str, index: usize) -> String {
    commands::list(language, id)
        .get(index)
        .cloned()
        .or_else(|| commands::list(crate::locale::FALLBACK, id).get(index).cloned())
        .unwrap_or_else(|| (index + 1).to_string())
}

/// «2 ноября», «November 2».
pub fn say_day_month(language: &str, clock: &NaiveDateTime) -> String {
    let month = nth(language, "clock.months", clock.month0() as usize);
    commands::say(language, "clock.day_month", &[("day", &clock.day().to_string()), ("month", &month)])
}

/// A moment where the station is, said against the wall clock of now there: «в 18:30» today, «завтра в 09:00»,
/// «2 ноября в 09:00» another day; «at 18:30», «tomorrow at 09:00», «on November 2 at 09:00».
pub fn say_day_and_time(language: &str, at: &NaiveDateTime, now: &NaiveDateTime) -> String {
    let time = say_time(at);
    match at.date().signed_duration_since(now.date()).num_days() {
        0 => commands::say(language, "clock.today_at", &[("time", &time)]),
        1 => commands::say(language, "clock.tomorrow_at", &[("time", &time)]),
        _ => commands::say(language, "clock.date_at", &[("date", &say_day_month(language, at)), ("time", &time)]),
    }
}

/// «через 5 минут», «in 5 minutes»: a moment that many seconds from now.
pub fn say_in(language: &str, seconds: i64) -> String {
    commands::say(language, "clock.in", &[("duration", &commands::say_duration(language, seconds, true))])
}

pub struct ClockSkill;

impl OwnSkill for ClockSkill {
    fn capability(&self) -> CapabilityName {
        CapabilityName::Chat
    }

    fn verified(&self, _intent: &Intent) -> bool {
        true
    }

    fn execute<'a>(
        &'a self,
        intent: &'a Intent,
        context: &'a ExecutionContext,
    ) -> BoxFuture<'a, anyhow::Result<Outcome>> {
        Box::pin(async move {
            let Some(clock) = wall_clock(context.now, context.timezone.as_deref()) else {
                anyhow::bail!("Invalid time value");
            };
            let language = context.language.as_str();
            match intent.action.as_str() {
                // As Yandex says it: "16:35."
                "time" => Ok(Outcome::speech(commands::say(language, "clock.time", &[("time", &say_time(&clock))]))),
                "date" => {
                    let weekday = nth(language, "clock.weekdays", clock.weekday().num_days_from_monday() as usize);
                    let date = say_day_month(language, &clock);
                    Ok(Outcome::speech(commands::say(
                        language,
                        "clock.date",
                        &[("weekday", &weekday), ("date", &date)],
                    )))
                }
                other => anyhow::bail!("clock: unknown action {other}"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(language: &str) -> ExecutionContext {
        let mut context = ExecutionContext::new("h:test", "2026-11-02T05:07:00Z".parse().unwrap());
        context.timezone = Some("Asia/Dubai".into());
        context.language = language.into();
        context
    }

    async fn said(action: &str, context: &ExecutionContext) -> String {
        let outcome = ClockSkill.execute(&Intent::new(CapabilityName::Chat, action), context).await.unwrap();
        outcome.speech.unwrap_or_default()
    }

    fn clock(at: &str) -> NaiveDateTime {
        at.parse().unwrap()
    }

    #[tokio::test]
    async fn says_the_time_and_the_date_where_the_station_is() {
        let mut context = context("ru");
        assert_eq!(said("time", &context).await, "09:07.");
        assert_eq!(said("date", &context).await, "Сегодня понедельник, 2 ноября.");
        context.timezone = Some("Nowhere/City".into());
        assert!(ClockSkill.execute(&Intent::new(CapabilityName::Chat, "time"), &context).await.is_ok());
    }

    #[tokio::test]
    async fn says_the_time_and_the_date_in_english() {
        let context = context("en");
        assert_eq!(said("time", &context).await, "It's 09:07.");
        assert_eq!(said("date", &context).await, "Today is Monday, November 2.");
        assert_eq!(
            said("date", &ExecutionContext { language: "de".into(), ..context }).await,
            "Today is Monday, November 2."
        );
    }

    #[test]
    fn says_a_moment_today_tomorrow_or_on_its_date() {
        let now = clock("2026-11-01T14:00:00");
        assert_eq!(say_day_and_time("ru", &clock("2026-11-01T21:00:00"), &now), "в 21:00");
        assert_eq!(say_day_and_time("ru", &clock("2026-11-02T09:00:00"), &now), "завтра в 09:00");
        assert_eq!(say_day_and_time("ru", &clock("2026-12-29T21:05:00"), &now), "29 декабря в 21:05");
        assert_eq!(say_day_and_time("ru", &clock("2026-10-31T09:00:00"), &now), "31 октября в 09:00");
        assert_eq!(say_day_and_time("en", &clock("2026-11-01T21:00:00"), &now), "at 21:00");
        assert_eq!(say_day_and_time("en", &clock("2026-11-02T09:00:00"), &now), "tomorrow at 09:00");
        assert_eq!(say_day_and_time("en", &clock("2026-12-29T21:05:00"), &now), "on December 29 at 21:05");
        assert_eq!(say_in("ru", 61), "через 1 минуту 1 секунду");
        assert_eq!(say_in("en", 5400), "in 1 hour 30 minutes");
        assert_eq!(
            say_day_and_time("ru", &wall_clock("2026-11-02T05:07:00Z".parse().unwrap(), Some("UTC")).unwrap(), &now),
            "завтра в 05:07"
        );
    }

    #[test]
    fn every_clock_reply_is_in_both_built_in_packs() {
        for language in ["ru", "en"] {
            let pack = commands::pack(language).unwrap();
            for id in ["time", "date", "day_month", "in", "today_at", "tomorrow_at", "date_at"] {
                assert!(pack.say.line(&format!("clock.{id}")).is_some(), "{language}: clock.{id}");
            }
            assert_eq!(pack.say.list("clock.weekdays").map(<[String]>::len), Some(7), "{language}: weekdays");
            assert_eq!(pack.say.list("clock.months").map(<[String]>::len), Some(12), "{language}: months");
        }
    }
}
