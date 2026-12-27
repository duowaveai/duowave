//! «Чутьё»'s journal in the database (`sense_journal`, docs/plans/always-on.md, section 7). The kinds that opt in
//! (`speak`, `agent`) and any kind with a step in shadow write each answer: the question cut, the pick, how sure, the
//! step, the time. The policy that asked writes later what it did with the answer (`acted`), and what the person did
//! next (`outcome`), by what the question was about (`ref`). The words-only kinds keep the log line: `finished` is asked
//! on every piece of speech.
//!
//! - A row of a step in shadow (`shadow` 1) changed nothing. Its `acted` says what would have been of it: `failed`
//!   when its model gave nothing, `unread` for an answer that does not read, `late` past the deadline, `unsure` short
//!   of its threshold; none when it would have stood. Rows before migration 0042 say `passed` for any missing answer.
//! - A row of a step that is on and passed the question on (`shadow` 2) is that asking's own: its model, its own time,
//!   and in `acted` why it passed: `unsure`, `late`, `failed`, `unread`. The question's row (`shadow` 0) names the
//!   model that answered, or the last one asked when no pick stood. Each row names its model (`model`,
//!   `<provider>/<model>`; none for the words): stage 0 of docs/plans/sense-decision-models.md.
//! - The numbers are per language (`lang`): thresholds fitted on one do not hold for another.
//! - The `sense` course event carries the answer's `detail` (cut to 1 KB): what else a model step said.
//! - Old rows of the removed kinds (`route`, `shape`, `command`, …) stay until the cap lets them go: nothing reads
//!   them, since rows are read by a kind that is.
//! - At most 5000 rows on a computer and 500 on a station: the oldest go.
//! - A pick of `aim` that names a work is written with it, `stop:р3`, as its `acted` is (docs/plans/continuous-talk-b.md,
//!   Б5): a step in shadow agrees with what was done only when it named the same work.

use std::sync::Arc;

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use duowave_base::storage::db::Db;
use duowave_base::utils::time::now_ms;

use super::{Answer, Kind, NoPick, Question};

/// The rows kept on a computer.
pub const COMPUTER_ROWS: u64 = 5000;
/// The rows kept on a station: its /data is small.
pub const STATION_ROWS: u64 = 500;
/// The characters of a question's text kept.
const TEXT_CHARS: usize = 500;
/// The bytes of an answer's detail a course event keeps.
const DETAIL_BYTES: usize = 1024;

/// An answer's detail as the course event keeps it: whole up to 1 KB, else its text cut.
fn detail_cut(detail: Option<&Value>) -> Value {
    let Some(detail) = detail else { return Value::Null };
    let text = detail.to_string();
    if text.len() <= DETAIL_BYTES {
        return detail.clone();
    }
    let mut end = DETAIL_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Value::String(text[..end].to_string())
}

/// A question's text as the journal keeps it.
fn cut(text: &str) -> String {
    text.chars().take(TEXT_CHARS).collect()
}

/// The pick as the journal keeps it: a pick of `act` (and of `aim` before it) with the work it names (`to`), `pause:р3`.
fn written_pick(question: &Question, answer: &Answer) -> Option<String> {
    let pick = answer.pick.clone()?;
    let to = answer.detail.as_ref().and_then(|detail| detail.get("to")).and_then(Value::as_str);
    Some(match (question.kind, to) {
        (Kind::Aim | Kind::Act, Some(to)) if !to.is_empty() => format!("{pick}:{to}"),
        _ => pick,
    })
}

/// A row of the journal.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub id: i64,
    pub at: u64,
    pub kind: String,
    pub lang: String,
    /// `{text, options}`, the text cut.
    pub question: Value,
    pub pick: Option<String>,
    pub p: Option<f64>,
    pub by: Option<String>,
    pub ms: Option<u64>,
    /// Beside the question's answer: a step in shadow, or one that is on and passed the question on (`passed_on`).
    pub shadow: bool,
    /// A step that is on wrote it, having passed the question on: `acted` says why.
    pub passed_on: bool,
    /// The model that was asked, `<provider>/<model>`. None: the words, or a row before migration 0042.
    pub model: Option<String>,
    pub acted: Option<String>,
    pub outcome: Option<String>,
    #[serde(rename = "ref")]
    pub about: Option<String>,
}

/// Whose a row is, as the column `shadow` keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// The question's answer.
    Answer = 0,
    /// A step in shadow.
    Shadow = 1,
    /// A step that is on and passed the question on.
    PassedOn = 2,
}

pub struct Journal {
    db: Arc<Db>,
    cap: u64,
}

impl Journal {
    /// The journal in this database, keeping at most `cap` rows.
    pub fn new(db: Arc<Db>, cap: u64) -> Journal {
        Journal { db, cap: cap.max(1) }
    }

    /// Writes an answer, and lets the oldest rows go past the cap: the question's own, or a step's in shadow. The
    /// row's id; None — the database refused it.
    pub fn write(
        &self,
        question: &Question,
        lang: &str,
        answer: &Answer,
        shadow: bool,
        acted: Option<&str>,
    ) -> Option<i64> {
        let whose = if shadow { Whose::Shadow } else { Whose::Answer };
        let id = self.row(question, lang, answer, whose, acted)?;
        if !shadow {
            self.course_event(id, question, lang, answer, acted, &[]);
        }
        Some(id)
    }

    /// Writes the question's answer after the model steps that were on and passed it on (`passed`, each with its
    /// model, its own time and `why`): each of them gets a row of its own, and the answer's event names them.
    pub fn write_after(&self, question: &Question, lang: &str, answer: &Answer, passed: &[Answer]) -> Option<i64> {
        for step in passed {
            self.row(question, lang, step, Whose::PassedOn, step.why.map(NoPick::as_str));
        }
        let id = self.row(question, lang, answer, Whose::Answer, None)?;
        self.course_event(id, question, lang, answer, None, passed);
        Some(id)
    }

    /// One row, and the oldest go past the cap.
    fn row(&self, question: &Question, lang: &str, answer: &Answer, whose: Whose, acted: Option<&str>) -> Option<i64> {
        let asked = json!({"text": cut(&question.text), "options": question.choices()});
        let pick = written_pick(question, answer);
        let written = self.db.with(|conn| {
            conn.execute(
                "INSERT INTO sense_journal (at, kind, lang, question, pick, p, by, ms, shadow, acted, ref, model) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    now_ms() as i64,
                    question.kind.as_str(),
                    lang,
                    asked.to_string(),
                    pick,
                    answer.sureness().map(f64::from),
                    answer.by.as_str(),
                    answer.ms as i64,
                    whose as i64,
                    acted,
                    question.about,
                    answer.model,
                ],
            )?;
            let id = conn.last_insert_rowid();
            conn.execute("DELETE FROM sense_journal WHERE id <= ?1", params![id - self.cap as i64])?;
            Ok(id)
        });
        match written {
            Ok(id) => Some(id),
            Err(error) => {
                tracing::warn!(target: "sense", "the journal: {error}");
                None
            }
        }
    }

    /// What the policy did with the last answer of a kind about `about`: `acted`, `asked`, `hint`, `default`, `said`,
    /// `held`, `merged`, `quiet`. False — no such answer.
    pub fn acted(&self, kind: Kind, about: &str, acted: &str) -> bool {
        self.mark(kind, about, "acted", acted)
    }

    /// What the person did next: `yes`, `no`, `always`, `stopped`, `not_that`, `again`, `should_have_said`.
    pub fn outcome(&self, kind: Kind, about: &str, outcome: &str) -> bool {
        self.mark(kind, about, "outcome", outcome)
    }

    fn mark(&self, kind: Kind, about: &str, column: &str, value: &str) -> bool {
        let sql = format!(
            "UPDATE sense_journal SET {column} = ?1 WHERE id = (SELECT id FROM sense_journal \
             WHERE kind = ?2 AND ref = ?3 AND shadow = 0 ORDER BY id DESC LIMIT 1)"
        );
        self.db.with(|conn| conn.execute(&sql, params![value, kind.as_str(), about])).unwrap_or(0) > 0
    }

    /// The newest rows of a kind, newest first.
    pub fn rows(&self, kind: Kind, limit: usize) -> Vec<Row> {
        self.db
            .with(|conn| {
                let mut statement = conn.prepare(
                    "SELECT id, at, kind, lang, question, pick, p, by, ms, shadow, acted, outcome, ref, model \
                     FROM sense_journal WHERE kind = ?1 ORDER BY id DESC LIMIT ?2",
                )?;
                let rows = statement.query_map(params![kind.as_str(), limit as i64], |row| {
                    let question: String = row.get(4)?;
                    let whose: i64 = row.get(9)?;
                    Ok(Row {
                        id: row.get(0)?,
                        at: row.get::<_, i64>(1)?.max(0) as u64,
                        kind: row.get(2)?,
                        lang: row.get(3)?,
                        question: serde_json::from_str(&question).unwrap_or(Value::Null),
                        pick: row.get(5)?,
                        p: row.get(6)?,
                        by: row.get(7)?,
                        ms: row.get::<_, Option<i64>>(8)?.map(|ms| ms.max(0) as u64),
                        shadow: whose != Whose::Answer as i64,
                        passed_on: whose == Whose::PassedOn as i64,
                        model: row.get(13)?,
                        acted: row.get(10)?,
                        outcome: row.get(11)?,
                        about: row.get(12)?,
                    })
                })?;
                rows.collect()
            })
            .unwrap_or_default()
    }

    /// How many rows it keeps now.
    pub fn count(&self) -> u64 {
        self.db
            .with(|conn| {
                conn.query_row("SELECT COUNT(*) FROM sense_journal", [], |row| row.get::<_, i64>(0)).optional()
            })
            .ok()
            .flatten()
            .map_or(0, |count| count.max(0) as u64)
    }
}

impl Journal {
    /// A verdict as a `sense` event (docs/plans/course-and-lessons.md, «Who writes what»): guessed, in the course of
    /// what it judged: this task's, or the inbox batch's or the outbox item's it was about. A phrase's carries its
    /// device, its language and the option the numbers favoured when no pick stood (`top`): the night of «Чутьё
    /// учится» ties it to what the person did next (stage 7 of docs/plans/agent-first-decisions.md). It names the model
    /// that answered (`model`), why no pick stood (`why`), and the model steps that were on and passed the question on
    /// (`passed`: each step, its model, why and its own time): stage 0 of docs/plans/sense-decision-models.md.
    fn course_event(
        &self,
        id: i64,
        question: &Question,
        lang: &str,
        answer: &Answer,
        acted: Option<&str>,
        passed: &[Answer],
    ) {
        use duowave_base::course::{self, kinds, Event, How, Owner};
        let passed: Vec<Value> = passed
            .iter()
            .map(|step| json!({ "by": step.by.as_str(), "model": step.model, "why": step.why, "ms": step.ms }))
            .collect();
        let about = question.about.as_deref();
        let course = course::current()
            .or_else(|| {
                let about = about?;
                let owner = if about.starts_with("e-") {
                    Owner::Inbox
                } else if about.starts_with("o-") {
                    Owner::Outbox
                } else {
                    return None;
                };
                course::course_of(&self.db, owner, about)
            })
            .unwrap_or_else(|| course::NONE.into());
        self.db.course().write(
            Event::new(course, kinds::SENSE, course::DUOWAVE, How::Guessed)
                .text(cut(&question.text))
                .data(json!({
                    "question": question.kind.as_str(),
                    "pick": answer.pick,
                    "p": answer.sureness(),
                    "by": answer.by.as_str(),
                    "ms": answer.ms,
                    "acted": acted,
                    "about": about,
                    "detail": detail_cut(answer.detail.as_ref()),
                    "lang": lang,
                    "device": question.device,
                    "top": answer.pick.is_none().then(|| answer.lean()).flatten(),
                    "model": answer.model,
                    "why": answer.why,
                    "passed": (!passed.is_empty()).then_some(passed),
                }))
                .reference(format!("sense:{id}")),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sense::By;

    fn answer(pick: &str) -> Answer {
        Answer { pick: Some(pick.into()), p: vec![(pick.into(), 0.75)], by: By::Model, ms: 12, ..Answer::default() }
    }

    #[test]
    fn keeps_at_most_its_cap_and_the_oldest_go() {
        let journal = Journal::new(Arc::new(Db::memory()), 5);
        for n in 0..8 {
            let question =
                Question { about: Some(format!("batch-{n}")), ..Question::new(Kind::Agent, "найди билеты") };
            journal.write(&question, "ru", &answer("agent"), false, None);
        }
        assert_eq!(journal.count(), 5);
        let rows = journal.rows(Kind::Agent, 10);
        assert_eq!(rows.first().and_then(|row| row.about.as_deref()), Some("batch-7"));
        assert_eq!(rows.last().and_then(|row| row.about.as_deref()), Some("batch-3"));
        assert_eq!((rows[0].p, rows[0].ms, rows[0].by.as_deref()), (Some(0.75), Some(12), Some("model")));
    }

    #[test]
    fn the_course_event_carries_the_detail_cut() {
        let db = Arc::new(Db::memory());
        let journal = Journal::new(db.clone(), 5);
        let mut later = answer("later");
        later.detail = Some(json!({ "until": "2026-12-10 08:00", "why": "утром" }));
        journal.write(&Question::new(Kind::Speak, "Цена 3190"), "ru", &later, false, Some("held"));
        let filter = duowave_base::course::Filter {
            kinds: vec![duowave_base::course::kinds::SENSE.to_string()],
            ..Default::default()
        };
        let events = duowave_base::course::read(&db, &filter).unwrap();
        let data = events[0].event.data.clone().expect("its data");
        assert_eq!(data["question"], "speak");
        assert_eq!(data["detail"]["until"], "2026-12-10 08:00");
        let long = json!({ "why": "я".repeat(2000) });
        assert!(detail_cut(Some(&long)).as_str().is_some_and(|cut| cut.len() <= DETAIL_BYTES));
        assert_eq!(detail_cut(None), Value::Null);
    }

    /// A phrase's event says where it was said, in which language, and which option the numbers favoured when no
    /// pick stood (stage 7 of docs/plans/agent-first-decisions.md).
    #[test]
    fn a_phrase_s_event_carries_its_device_language_and_the_option_favoured() {
        let db = Arc::new(Db::memory());
        let journal = Journal::new(db.clone(), 5);
        let question =
            Question { device: Some("kitchen".into()), ..Question::new(Kind::Agent, "найди билеты") };
        let unsure = Answer {
            pick: None,
            p: vec![("self".into(), 0.2), ("agent".into(), 0.7)],
            by: By::Model,
            ms: 5,
            ..Answer::default()
        };
        journal.write(&question, "ru", &unsure, false, None);
        journal.write(&Question::new(Kind::Agent, "привет"), "ru", &answer("self"), false, None);
        let filter = duowave_base::course::Filter {
            kinds: vec![duowave_base::course::kinds::SENSE.to_string()],
            ..Default::default()
        };
        let events = duowave_base::course::read(&db, &filter).unwrap();
        let data = events[0].event.data.clone().expect("its data");
        assert_eq!(
            (data["device"].as_str(), data["lang"].as_str(), data["top"].as_str()),
            (Some("kitchen"), Some("ru"), Some("agent"))
        );
        let data = events[1].event.data.clone().expect("its data");
        assert_eq!((data["device"].clone(), data["top"].clone()), (Value::Null, Value::Null), "a pick stood: no top");
    }

    /// Stage 0 of docs/plans/sense-decision-models.md: a row names its model, and the event of a question tells who
    /// answered, why no pick stood, and which steps passed it on.
    #[test]
    fn a_row_names_its_model_and_the_event_says_why_no_pick_stood() {
        let db = Arc::new(Db::memory());
        let journal = Journal::new(db.clone(), 20);
        let named = |pick: Option<&str>, by: By, model: &str, why: Option<NoPick>| Answer {
            pick: pick.map(str::to_string),
            by,
            ms: 40,
            model: Some(model.into()),
            why,
            ..Answer::default()
        };
        let question = Question { about: Some("t-1".into()), ..Question::new(Kind::Agent, "найди билеты") };
        // The small model failed, the seat answered.
        let passed = [named(None, By::Small, "typesafe/jev-1.16.0", Some(NoPick::Failed))];
        journal.write_after(&question, "ru", &named(Some("agent"), By::Model, "glm/glm-5", None), &passed);
        // Nobody answered: the seat was late.
        let late = named(None, By::Model, "glm/glm-5", Some(NoPick::Late));
        journal.write_after(&question, "ru", &late, std::slice::from_ref(&late));
        // The words: no model.
        journal.write(&question, "ru", &Answer { pick: Some("self".into()), ..Answer::default() }, false, None);
        let rows = journal.rows(Kind::Agent, 10);
        let told: Vec<_> = rows.iter().map(|row| (row.model.as_deref(), row.passed_on, row.acted.as_deref())).collect();
        assert_eq!(
            told,
            [
                (None, false, None),
                (Some("glm/glm-5"), false, None),
                (Some("glm/glm-5"), true, Some("late")),
                (Some("glm/glm-5"), false, None),
                (Some("typesafe/jev-1.16.0"), true, Some("failed")),
            ]
        );
        let filter = duowave_base::course::Filter {
            kinds: vec![duowave_base::course::kinds::SENSE.to_string()],
            ..Default::default()
        };
        let events = duowave_base::course::read(&db, &filter).unwrap();
        assert_eq!(events.len(), 3, "one event a question, none for a step that passed it on");
        let data: Vec<Value> = events.iter().map(|event| event.event.data.clone().expect("its data")).collect();
        assert_eq!((data[0]["model"].as_str(), data[0]["why"].clone()), (Some("glm/glm-5"), Value::Null));
        assert_eq!(
            data[0]["passed"],
            json!([{ "by": "small", "model": "typesafe/jev-1.16.0", "why": "failed", "ms": 40 }])
        );
        assert_eq!((data[1]["pick"].clone(), data[1]["why"].as_str()), (Value::Null, Some("late")));
        assert_eq!((data[2]["model"].clone(), data[2]["passed"].clone()), (Value::Null, Value::Null));
    }

    #[test]
    fn cuts_the_question_s_text() {
        let journal = Journal::new(Arc::new(Db::memory()), 5);
        let long = "я".repeat(2000);
        journal.write(&Question::new(Kind::Speak, &long), "ru", &answer("say"), false, None);
        let rows = journal.rows(Kind::Speak, 1);
        assert_eq!(rows[0].question["text"].as_str().unwrap().chars().count(), TEXT_CHARS);
    }
}
