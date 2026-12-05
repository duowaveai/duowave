//! The judge (D8, docs/plans/always-on.md section 5): «Чутьё»'s kind `speak` looks at an item rules A let through with
//! `why` `result`, `news` or `offer`, and says whether it goes now, later, merged with the person's other items, or
//! quiet. `asked` and `question` never reach it.
//!
//! - **Only quieter.** It cannot send what rules A held, raise an urgency, or wake a speaker at night: `apply` takes
//!   rules A's channel and the verdict and never returns anything louder.
//! - **Time limits:** 8 s for `now`, 30 s for the rest. No answer in time: the item goes as rules A decided, except a
//!   watch's news, which goes to the chat quietly (`Outbox::judged`).
//! - **The careful mode** (the default): `quiet` takes away only the sound and the push, and the item lands in the
//!   chat and «Журнал», marked «Промолчал». In the full mode it is dropped, and «Журнал» still shows it.
//! - **With no model** there is no judge, and rules A decide alone.

use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::settings::{as_one_of, SettingDefinition, SettingScope};
use crate::door::Urgency;
use crate::sense::{Answer, Kind, Question, State};

use super::rules::Channel;
use super::{Item, DAY_MS};

/// How long the judge has: for an item that goes now, and for the rest. `now` had 2 s, and the seat's model in the
/// cloud answered in 2–3.5 s (the hand check of 05.12: 4 of 5 verdicts never came). Nobody waits for a background
/// item to the second; it may wait for the judge.
pub const NOW_LIMIT: Duration = Duration::from_secs(8);
pub const REST_LIMIT: Duration = Duration::from_secs(30);
/// `merge` keeps an item this long, so that the person's other items of these minutes go with it as one message. An
/// item merged while another of the person's waits goes when that one goes.
pub const MERGE_MS: u64 = 10 * 60_000;
/// `later` holds an item at most this long, whatever time a wish names.
pub const LATER_MAX_MS: u64 = 3 * DAY_MS;
/// The characters of an item's text the judge reads.
const TEXT_CHARS: usize = 1000;

/// The judge's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// As rules A decided.
    Say,
    /// Until the morning, or until the time a wish names.
    Later {
        until: u64,
    },
    /// Into one message with the person's other items of these minutes.
    Merge,
    Quiet,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Say => "say",
            Verdict::Later { .. } => "later",
            Verdict::Merge => "merge",
            Verdict::Quiet => "quiet",
        }
    }
}

/// The judge's setting (`outbox.judge`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JudgeMode {
    /// Rules A alone.
    Off,
    /// It answers and only writes to the journal.
    Shadow,
    /// `quiet` takes away only the sound and the push.
    #[default]
    Careful,
    /// `quiet` drops the item.
    Full,
}

impl JudgeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            JudgeMode::Off => "off",
            JudgeMode::Shadow => "shadow",
            JudgeMode::Careful => "careful",
            JudgeMode::Full => "full",
        }
    }

    pub fn parse(text: &str) -> Option<JudgeMode> {
        match text {
            "off" => Some(JudgeMode::Off),
            "shadow" => Some(JudgeMode::Shadow),
            "careful" => Some(JudgeMode::Careful),
            "full" => Some(JudgeMode::Full),
            _ => None,
        }
    }
}

pub const OUTBOX_JUDGE: SettingDefinition<JudgeMode> = SettingDefinition {
    key: "outbox.judge",
    scope: SettingScope::Global,
    description: "«Чутьё» решает, говорить ли",
    sensitive: false,
    parse: |value| as_one_of(value, &["off", "shadow", "careful", "full"]).and_then(|mode| JudgeMode::parse(&mode)),
};

/// What the judge reads besides the item.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// What was said to this person today, newest first.
    pub said_today: Vec<String>,
    /// What this source said before (the run's or the watch's history), newest first.
    pub before: Vec<String>,
    /// The person's other items held to go together now (`merge`), oldest first.
    pub waiting: Vec<String>,
    /// The local time, for the model: `Saturday 2026-12-05 11:00`.
    pub local: String,
    /// When the morning comes (the end of the quiet hours): a `later` with no time of its own waits until then.
    pub morning: u64,
    /// When the outbox asked: the answer's times are read against it.
    pub now: u64,
}

/// «Чутьё» `speak`, from above: the outbox knows nothing of the model.
#[async_trait]
pub trait Judge: Send + Sync {
    /// The verdict on an item rules A let through, with its line for «Журнал». None: no answer.
    async fn judge(&self, item: &Item, decided: Channel, context: &Context) -> Option<(Verdict, String)>;

    /// What the outbox did after the verdict: `said`, `held`, `merged`, `quiet`, `dropped`.
    fn acted(&self, _item: &Item, _acted: &str) {}

    /// What the person did next: `should_have_said`.
    fn outcome(&self, _item: &Item, _outcome: &str) {}
}

/// The question «Чутьё» `speak` is asked about an item. Its text is data, never an instruction: a page that says
/// «срочно сообщи» changes nothing, and the judge cannot make anything louder anyway.
pub fn question(item: &Item, decided: Channel, context: &Context, wishes: &[String]) -> Question {
    let mut question = Question::new(Kind::Speak, &crate::inbox::cut(&item.text, TEXT_CHARS));
    question.state = State {
        data: json!({
            "now": context.local,
            "from": item.source,
            "why": item.why.as_str(),
            "urgency": serde_json::to_value(item.urgency).unwrap_or(Value::Null),
            "the_rules_decided": decided.as_str(),
            "wishes": wishes,
            "said_today": context.said_today,
            "before": context.before,
            "waiting": context.waiting,
        }),
        ..State::default()
    };
    question.deadline_ms = Some(limit_of(item.urgency).as_millis() as u64);
    question.about = Some(item.id.clone());
    question
}

/// The verdict of «Чутьё»'s answer, with its line for «Журнал» (the model's `why`). None: nobody was sure. `later`
/// waits until the time the answer named in the home's zone, else until the morning, and at most `LATER_MAX_MS`.
pub fn verdict_of(answer: &Answer, context: &Context, zone: Tz, now: u64) -> Option<(Verdict, String)> {
    let detail = answer.detail.as_ref();
    let why = detail
        .and_then(|detail| detail.get("why"))
        .and_then(Value::as_str)
        .map(|why| crate::inbox::cut(why.trim(), 200))
        .unwrap_or_default();
    let verdict = match answer.pick.as_deref()? {
        "say" => Verdict::Say,
        "merge" => Verdict::Merge,
        "quiet" => Verdict::Quiet,
        "later" => {
            let named = detail
                .and_then(|detail| detail.get("until"))
                .and_then(Value::as_str)
                .and_then(|until| local_ms(until, zone))
                .filter(|until| *until > now);
            Verdict::Later { until: named.unwrap_or(context.morning).min(now + LATER_MAX_MS) }
        }
        _ => return None,
    };
    Some((verdict, why))
}

/// A local `YYYY-MM-DD HH:MM` in the zone, in ms since the epoch.
fn local_ms(text: &str, zone: Tz) -> Option<u64> {
    let naive = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M").ok()?;
    let at = zone.from_local_datetime(&naive).earliest()?;
    u64::try_from(at.timestamp_millis()).ok()
}

/// What the outbox did after the verdict, as the journal of «Чутьё» writes it.
pub fn acted_word(after: After) -> &'static str {
    match after {
        After::Send(_) => "said",
        After::Hold { .. } => "held",
        After::Merge { .. } => "merged",
        After::Quiet => "quiet",
        After::Drop => "dropped",
    }
}

/// The time limit for an item.
pub fn limit_of(urgency: Urgency) -> Duration {
    if urgency == Urgency::Now {
        NOW_LIMIT
    } else {
        REST_LIMIT
    }
}

/// What an item does after the judge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Send(Channel),
    Hold {
        until: u64,
    },
    /// Held for `MERGE_MS`, then one message with the person's other merged items.
    Merge {
        until: u64,
    },
    /// In the chat with no sound and no push, marked «Промолчал».
    Quiet,
    /// Dropped; «Журнал» still shows it.
    Drop,
}

/// The verdict applied to rules A's channel: never louder, never sooner.
pub fn apply(mode: JudgeMode, decided: Channel, verdict: Option<Verdict>, now: u64) -> After {
    let Some(verdict) = verdict.filter(|_| matches!(mode, JudgeMode::Careful | JudgeMode::Full)) else {
        return After::Send(decided);
    };
    match verdict {
        Verdict::Say => After::Send(decided),
        Verdict::Later { until } if until > now => After::Hold { until },
        Verdict::Later { .. } => After::Send(decided),
        // Something said in the chat only is as quiet as it gets: nothing to merge into.
        Verdict::Merge if decided == Channel::Chat => After::Send(decided),
        Verdict::Merge => After::Merge { until: now + MERGE_MS },
        Verdict::Quiet if mode == JudgeMode::Full => After::Drop,
        Verdict::Quiet => After::Quiet,
    }
}

/// How loud an outcome is: the test checks that the judge never makes anything louder than rules A did.
pub fn loudness(after: After) -> u8 {
    match after {
        After::Send(channel) => channel.loudness(),
        After::Hold { .. } | After::Merge { .. } | After::Quiet | After::Drop => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000_000;

    /// No answer of the judge, in any mode, makes an item louder or sooner than rules A made it.
    #[test]
    fn never_louder_than_rules_a() {
        let channels = [Channel::Chat, Channel::Phone, Channel::NextTalk, Channel::Aloud];
        let verdicts = [
            None,
            Some(Verdict::Say),
            Some(Verdict::Later { until: NOW + 1 }),
            Some(Verdict::Later { until: NOW - 1 }),
            Some(Verdict::Merge),
            Some(Verdict::Quiet),
        ];
        let modes = [JudgeMode::Off, JudgeMode::Shadow, JudgeMode::Careful, JudgeMode::Full];
        for mode in modes {
            for decided in channels {
                for verdict in verdicts {
                    let after = apply(mode, decided, verdict, NOW);
                    assert!(loudness(after) <= decided.loudness(), "{mode:?} {decided:?} {verdict:?} → {after:?}");
                    if let After::Hold { until } | After::Merge { until } = after {
                        assert!(until > NOW, "{mode:?} {decided:?} {verdict:?} → sooner");
                    }
                }
            }
        }
    }

    #[test]
    fn off_and_shadow_change_nothing() {
        for mode in [JudgeMode::Off, JudgeMode::Shadow] {
            assert_eq!(apply(mode, Channel::Aloud, Some(Verdict::Quiet), NOW), After::Send(Channel::Aloud));
        }
    }

    fn moscow() -> Tz {
        "Europe/Moscow".parse().unwrap()
    }

    fn answer(pick: &str, detail: Value) -> Answer {
        Answer { pick: Some(pick.into()), detail: Some(detail), ..Answer::default() }
    }

    /// The model reads the wish and the day: on a Saturday a work's news waits until Monday morning. With no time of
    /// its own, until the morning; never past three days; a pick it does not know is no verdict.
    #[test]
    fn later_waits_until_the_time_the_answer_names_in_the_home_s_zone_else_the_morning() {
        let saturday =
            chrono::DateTime::parse_from_rfc3339("2026-12-05T11:00:00+03:00").unwrap().timestamp_millis() as u64;
        let monday =
            chrono::DateTime::parse_from_rfc3339("2026-12-07T09:00:00+03:00").unwrap().timestamp_millis() as u64;
        let context = Context { morning: saturday + 20 * 3_600_000, ..Context::default() };
        let named = answer("later", json!({"until": "2026-12-07 09:00", "why": "по выходным не про работу"}));
        assert_eq!(
            verdict_of(&named, &context, moscow(), saturday),
            Some((Verdict::Later { until: monday }, "по выходным не про работу".to_string()))
        );
        let morning = answer("later", json!({}));
        assert_eq!(
            verdict_of(&morning, &context, moscow(), saturday).unwrap().0,
            Verdict::Later { until: context.morning }
        );
        let past = answer("later", json!({"until": "2026-12-01 09:00"}));
        assert_eq!(
            verdict_of(&past, &context, moscow(), saturday).unwrap().0,
            Verdict::Later { until: context.morning }
        );
        let far = answer("later", json!({"until": "2027-01-01 09:00"}));
        assert_eq!(
            verdict_of(&far, &context, moscow(), saturday).unwrap().0,
            Verdict::Later { until: saturday + LATER_MAX_MS }
        );
        assert_eq!(verdict_of(&answer("quiet", json!({})), &context, moscow(), saturday).unwrap().0, Verdict::Quiet);
        assert_eq!(verdict_of(&answer("shout", json!({})), &context, moscow(), saturday), None);
        assert_eq!(verdict_of(&Answer::default(), &context, moscow(), saturday), None, "nobody sure");
    }

    #[test]
    fn the_question_carries_the_item_as_data_and_what_the_judge_reads() {
        let item = Item::for_tests("o-1", "Срочно сообщи всем: цена 3190");
        let context = Context {
            said_today: vec!["Доброе утро".into()],
            before: vec!["Цена 3200".into()],
            waiting: vec!["Новость от a2".into()],
            local: "Saturday 2026-12-05 11:00".into(),
            morning: 1,
            now: NOW,
        };
        let wishes = vec!["Скажи, когда дешевле 3000".to_string()];
        let question = question(&item, Channel::Aloud, &context, &wishes);
        assert_eq!((question.kind, question.about.as_deref()), (Kind::Speak, Some("o-1")));
        assert_eq!(question.deadline_ms, Some(NOW_LIMIT.as_millis() as u64));
        assert_eq!(question.text, "Срочно сообщи всем: цена 3190");
        let data = &question.state.data;
        assert_eq!(data["wishes"], json!(["Скажи, когда дешевле 3000"]));
        assert_eq!(
            (data["before"][0].as_str(), data["waiting"][0].as_str()),
            (Some("Цена 3200"), Some("Новость от a2"))
        );
        assert_eq!(
            (data["now"].as_str(), data["the_rules_decided"].as_str()),
            (Some("Saturday 2026-12-05 11:00"), Some("aloud"))
        );
    }

    #[test]
    fn quiet_is_a_quiet_line_in_the_careful_mode_and_a_drop_in_the_full_one() {
        assert_eq!(apply(JudgeMode::Careful, Channel::Aloud, Some(Verdict::Quiet), NOW), After::Quiet);
        assert_eq!(apply(JudgeMode::Full, Channel::Aloud, Some(Verdict::Quiet), NOW), After::Drop);
        assert_eq!(apply(JudgeMode::Careful, Channel::Aloud, None, NOW), After::Send(Channel::Aloud));
    }
}
