//! The judge's numbers and «Чутьё»'s model steps for the developer page (docs/plans/always-on.md, stage 10), from
//! «Чутьё»'s journal, per language: thresholds fitted on one do not hold for another.
//!
//! - **The judge** (`speak`): its verdicts, what the outbox did after them, and the quiet items the person pulled back
//!   with «Это надо было сказать».
//! - **The model steps** (`speak`, `agent` and `aim`): how long they take, the ones in shadow apart, and how often a
//!   step in shadow picked what the active one did — for `aim`, what was done (docs/plans/continuous-talk-b.md, Б5):
//!   its words pick little, and the face's work tools wrote the rest.
//!
//! - **By model** (`by_model`, stage 0 of docs/plans/sense-decision-models.md): each model on each kind of question,
//!   on or in shadow — how often it was asked, answered, was unsure, failed, gave an answer that does not read, was
//!   late, and how long it takes. A model that is on is counted from its own rows: a pick that stood (the question's
//!   row) and each asking it passed on (its own row beside). Rows before migration 0042 name no model and are not
//!   counted here. Models tried beside the one in use (stage А5) are compared by the same rows: how often a pick of
//!   theirs that would have stood was what was done, and how often the person undid it afterwards.
//!
//! The rows in shadow changed nothing, so the judge counts only the active ones.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::sense::journal::{Journal, Row, COMPUTER_ROWS};
use crate::sense::Kind;

/// The judge in one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Judged {
    pub lang: String,
    /// The items it was asked about.
    pub judged: u64,
    /// Its verdicts: `say`, `later`, `merge`, `quiet`, and no verdict in time.
    pub say: u64,
    pub later: u64,
    pub merge: u64,
    pub quiet: u64,
    pub none: u64,
    /// What the outbox did: said, held, merged, quiet in the chat, dropped.
    pub said: u64,
    pub held: u64,
    pub merged: u64,
    pub kept_quiet: u64,
    pub dropped: u64,
    /// The quiet or dropped items the person pulled back with «Это надо было сказать».
    pub pulled_back: u64,
    /// Of the quiet and dropped ones. None: none was kept quiet.
    pub pulled_back_share: Option<f64>,
}

/// A model step in one language, for one kind of question: its times, and in shadow, how it compares.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// `speak`, `agent` or `aim`.
    pub question: String,
    pub lang: String,
    /// `small` or `model`.
    pub by: String,
    pub shadow: bool,
    pub answers: u64,
    pub median_ms: Option<u64>,
    pub p95_ms: Option<u64>,
    /// In shadow: past the deadline, short of its threshold, with no answer (rows before migration 0042), its model
    /// failed, an answer that does not read.
    pub late: u64,
    pub unsure: u64,
    pub passed: u64,
    pub failed: u64,
    pub unread: u64,
    /// In shadow: the answers beside an active one, and those that picked what it did.
    pub compared: u64,
    pub agreed: u64,
}

/// A model of «Чутьё» on one kind of question, on or in shadow.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ByModel {
    /// `<provider>/<model>`.
    pub model: String,
    /// The kind asked: `agent`, `act`, `screen`, `line`, `speak`.
    pub question: String,
    /// `small` or `model`.
    pub by: String,
    pub shadow: bool,
    /// The times it was asked.
    pub asked: u64,
    /// It answered in time with an answer that reads, sure or not.
    pub answered: u64,
    /// Its pick stood, or in shadow would have.
    pub stood: u64,
    pub unsure: u64,
    /// Its model was not reached, refused, or was out of its limit.
    pub failed: u64,
    /// An answer that does not read.
    pub unread: u64,
    pub late: u64,
    /// Of the askings it answered. For a pick that stood while the model is on it is the question's whole time, with
    /// the steps before it.
    pub median_ms: Option<u64>,
    pub p95_ms: Option<u64>,
    /// Beside an answer: its picks that would have stood, of questions whose answer is known, and those of them that
    /// were what was done (for `act`, what the phrase ended as).
    pub compared: u64,
    pub agreed: u64,
    /// Its picks that were what was done and that the person undid afterwards (`UNDONE`): for a model that is on,
    /// of the picks that stood. A model in shadow would have made the same mistake.
    pub corrected: u64,
}

/// The outcomes that say the person undid what was done: a task taken back from the agent, a work stopped right after
/// a phrase was given to it, «не то», «это надо было сказать».
const UNDONE: [&str; 6] = ["fast", "cancelled", "stopped_soon", "stopped", "not_that", "should_have_said"];

/// Each model's numbers since `from`, over the kinds the journal keeps: by kind, the ones that are on first, then by
/// name.
pub fn by_model(journal: &Journal, from: u64) -> Vec<ByModel> {
    type Key = (String, bool, String, String);
    let mut all: BTreeMap<Key, (ByModel, Vec<u64>)> = BTreeMap::new();
    for kind in Kind::ALL.iter().filter(|kind| kind.journals()) {
        let rows: Vec<Row> =
            journal.rows(*kind, COMPUTER_ROWS as usize).into_iter().filter(|row| row.at >= from).collect();
        // What was done about each question and whether the person undid it, for the askings beside its answer. For
        // `act` and `aim` it is what the phrase ended as: a phrase nothing was written of is not compared.
        let done: BTreeMap<String, (Option<String>, bool)> = rows
            .iter()
            .filter(|row| !row.shadow)
            .filter_map(|row| {
                let about = row.about.clone()?;
                let undone = row.outcome.as_deref().is_some_and(|outcome| UNDONE.contains(&outcome));
                if matches!(*kind, Kind::Act | Kind::Aim) {
                    return Some((about, (Some(row.acted.clone()?), undone)));
                }
                Some((about, (row.pick.clone(), undone)))
            })
            .collect();
        for row in rows {
            let (Some(model), true) = (row.model.clone(), by_model_step(&row)) else { continue };
            let beside = row.shadow;
            // The question's row with no pick is nobody's asking: the last step asked has its own row beside it.
            if !beside && row.pick.is_none() {
                continue;
            }
            let shadow = beside && !row.passed_on;
            let by = row.by.clone().unwrap_or_default();
            let key = (row.kind.clone(), shadow, model.clone(), by.clone());
            let (numbers, times) = all.entry(key).or_insert_with(|| {
                (ByModel { model, question: row.kind.clone(), by, shadow, ..ByModel::default() }, Vec::new())
            });
            numbers.asked += 1;
            let fate = if beside { row.acted.as_deref() } else { None };
            match fate {
                Some("failed") => numbers.failed += 1,
                Some("unread") => numbers.unread += 1,
                Some("late") => numbers.late += 1,
                unsure => {
                    numbers.answered += 1;
                    times.extend(row.ms);
                    if unsure == Some("unsure") {
                        numbers.unsure += 1;
                        continue;
                    }
                    numbers.stood += 1;
                    if !beside {
                        let undone = row.outcome.as_deref().is_some_and(|outcome| UNDONE.contains(&outcome));
                        numbers.corrected += u64::from(undone);
                    } else if let Some((did, undone)) = row.about.as_ref().and_then(|about| done.get(about)) {
                        numbers.compared += 1;
                        if row.pick.is_some() && row.pick == *did {
                            numbers.agreed += 1;
                            numbers.corrected += u64::from(*undone);
                        }
                    }
                }
            }
        }
    }
    all.into_values()
        .map(|(mut numbers, mut times)| {
            times.sort_unstable();
            numbers.median_ms = rank(&times, 0.5);
            numbers.p95_ms = rank(&times, 0.95);
            numbers
        })
        .collect()
}

/// The numbers since `from`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbers {
    /// Ms since the epoch.
    pub from: u64,
    pub speak: Vec<Judged>,
    pub steps: Vec<Step>,
}

/// The numbers of the journal's rows since `from`.
pub fn numbers(journal: &Journal, from: u64) -> Numbers {
    let since = |kind: Kind| -> Vec<Row> {
        journal.rows(kind, COMPUTER_ROWS as usize).into_iter().filter(|row| row.at >= from).collect()
    };
    // `act` (Б9), and `aim`'s old rows (Б5): both compared with what was done.
    let (speak, agent, aim, act) = (since(Kind::Speak), since(Kind::Agent), since(Kind::Aim), since(Kind::Act));
    Numbers { from, speak: judged(&speak), steps: steps(&[&speak, &agent, &aim, &act]) }
}

/// Russian first: it is set first. Then the others by their code.
fn lang_key(lang: &str) -> (bool, String) {
    (lang != "ru", lang.to_string())
}

fn share(part: u64, of: u64) -> Option<f64> {
    (of > 0).then(|| (part as f64 / of as f64 * 1000.0).round() / 1000.0)
}

/// A step that waits for a model, not the words.
fn by_model_step(row: &Row) -> bool {
    matches!(row.by.as_deref(), Some("small" | "model"))
}

fn judged(rows: &[Row]) -> Vec<Judged> {
    let mut all: BTreeMap<(bool, String), Judged> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.shadow) {
        let judged =
            all.entry(lang_key(&row.lang)).or_insert_with(|| Judged { lang: row.lang.clone(), ..Judged::default() });
        judged.judged += 1;
        match row.pick.as_deref() {
            Some("say") => judged.say += 1,
            Some("later") => judged.later += 1,
            Some("merge") => judged.merge += 1,
            Some("quiet") => judged.quiet += 1,
            _ => judged.none += 1,
        }
        let quiet = match row.acted.as_deref() {
            Some("said") => {
                judged.said += 1;
                false
            }
            Some("held") => {
                judged.held += 1;
                false
            }
            Some("merged") => {
                judged.merged += 1;
                false
            }
            Some("quiet") => {
                judged.kept_quiet += 1;
                true
            }
            Some("dropped") => {
                judged.dropped += 1;
                true
            }
            _ => false,
        };
        if quiet && row.outcome.as_deref() == Some("should_have_said") {
            judged.pulled_back += 1;
        }
    }
    all.into_values()
        .map(|mut judged| {
            judged.pulled_back_share = share(judged.pulled_back, judged.kept_quiet + judged.dropped);
            judged
        })
        .collect()
}

/// The value at a share of the sorted values, by the nearest rank.
fn rank(sorted: &[u64], share: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = ((share * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[rank - 1])
}

fn steps(kinds: &[&[Row]]) -> Vec<Step> {
    type Key = (String, (bool, String), String, bool);
    let mut all: BTreeMap<Key, (Step, Vec<u64>)> = BTreeMap::new();
    for rows in kinds {
        // The active pick of each question, for the steps in shadow beside it; for `act` and `aim`, what was done, and a
        // phrase nothing was written of (a turn cut short) is not compared.
        let active: BTreeMap<&str, Option<&str>> = rows
            .iter()
            .filter(|row| !row.shadow)
            .filter_map(|row| {
                let about = row.about.as_deref()?;
                if row.kind == Kind::Act.as_str() || row.kind == Kind::Aim.as_str() {
                    return Some((about, Some(row.acted.as_deref()?)));
                }
                Some((about, row.pick.as_deref()))
            })
            .collect();
        // A step that is on and passed the question on has a row of its own (`by_model`): here the question's row
        // already counts that question, as before.
        for row in rows.iter().filter(|row| by_model_step(row) && !row.passed_on) {
            let by = row.by.clone().unwrap_or_default();
            let key = (row.kind.clone(), lang_key(&row.lang), by.clone(), row.shadow);
            let (step, times) = all.entry(key).or_insert_with(|| {
                let step = Step {
                    question: row.kind.clone(),
                    lang: row.lang.clone(),
                    by,
                    shadow: row.shadow,
                    ..Step::default()
                };
                (step, Vec::new())
            });
            step.answers += 1;
            if let Some(ms) = row.ms {
                times.push(ms);
            }
            if !row.shadow {
                continue;
            }
            match row.acted.as_deref() {
                Some("late") => step.late += 1,
                Some("unsure") => step.unsure += 1,
                Some("passed") => step.passed += 1,
                Some("failed") => step.failed += 1,
                Some("unread") => step.unread += 1,
                _ => {}
            }
            if let Some(pick) = row.about.as_deref().and_then(|about| active.get(about)) {
                step.compared += 1;
                if row.pick.is_some() && row.pick.as_deref() == *pick {
                    step.agreed += 1;
                }
            }
        }
    }
    all.into_values()
        .map(|(mut step, mut times)| {
            times.sort_unstable();
            step.median_ms = rank(&times, 0.5);
            step.p95_ms = rank(&times, 0.95);
            step
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::sense::{Answer, By, Question};
    use crate::storage::Db;
    use crate::utils::time::now_ms;

    fn answer(pick: Option<&str>, by: By, ms: u64) -> Answer {
        Answer { pick: pick.map(str::to_string), by, ms, ..Answer::default() }
    }

    fn asked(journal: &Journal, kind: Kind, about: &str, lang: &str, answer: &Answer, acted: Option<&str>) {
        let question = Question { about: Some(about.to_string()), ..Question::new(kind, "найди билеты") };
        journal.write(&question, lang, answer, false, acted);
    }

    fn shadow(journal: &Journal, about: &str, answer: &Answer, acted: Option<&str>) {
        let question =
            Question { about: Some(about.to_string()), ..Question::new(Kind::Agent, "найди билеты") };
        journal.write(&question, "ru", answer, true, acted);
    }

    /// The judge's quiet items pulled back are counted of the quiet and dropped ones; in shadow mode its verdict
    /// counts, and the item was said.
    #[test]
    fn the_judge_counts_its_verdicts_and_the_quiet_items_pulled_back() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let rows = [
            ("o-1", Some("say"), "said"),
            ("o-2", Some("quiet"), "quiet"),
            ("o-3", Some("quiet"), "quiet"),
            ("o-4", Some("quiet"), "dropped"),
            ("o-5", Some("later"), "held"),
            ("o-6", Some("merge"), "merged"),
            ("o-7", None, "said"),
            ("o-8", Some("quiet"), "said"),
        ];
        for (about, pick, acted) in rows {
            asked(&journal, Kind::Speak, about, "ru", &answer(pick, By::Model, 300), Some(acted));
        }
        assert!(journal.outcome(Kind::Speak, "o-2", "should_have_said"));
        assert!(journal.outcome(Kind::Speak, "o-1", "should_have_said"), "said anyway: not a quiet one pulled back");

        let numbers = numbers(&journal, 0);
        assert_eq!(numbers.speak.len(), 1);
        let judged = &numbers.speak[0];
        assert_eq!(judged.judged, 8);
        assert_eq!((judged.say, judged.later, judged.merge, judged.quiet, judged.none), (1, 1, 1, 4, 1));
        assert_eq!((judged.said, judged.held, judged.merged, judged.kept_quiet, judged.dropped), (3, 1, 1, 2, 1));
        assert_eq!((judged.pulled_back, judged.pulled_back_share), (1, Some(0.333)));
    }

    /// The model steps' times by the nearest rank, the words apart; a step in shadow is compared with the active
    /// pick of the same question.
    #[test]
    fn the_steps_have_their_times_and_the_shadow_its_agreement() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        for (n, ms) in [100, 200, 300, 400, 1000].into_iter().enumerate() {
            let about = format!("d-{n}");
            asked(&journal, Kind::Agent, &about, "ru", &answer(Some("agent"), By::Model, ms), Some("asked"));
        }
        asked(&journal, Kind::Agent, "d-9", "ru", &answer(Some("self"), By::Words, 0), Some("acted"));
        shadow(&journal, "d-0", &answer(Some("agent"), By::Small, 30), None);
        shadow(&journal, "d-1", &answer(Some("self"), By::Small, 50), Some("unsure"));
        shadow(&journal, "d-2", &answer(None, By::Small, 12_000), Some("late"));
        shadow(&journal, "d-x", &answer(None, By::Small, 20), Some("passed"));

        let numbers = numbers(&journal, 0);
        assert_eq!(numbers.steps.len(), 2, "the words have no step here: {:?}", numbers.steps);
        let active = &numbers.steps[0];
        assert_eq!((active.by.as_str(), active.shadow, active.answers), ("model", false, 5));
        assert_eq!((active.median_ms, active.p95_ms), (Some(300), Some(1000)));
        let tried = &numbers.steps[1];
        assert_eq!((tried.by.as_str(), tried.shadow, tried.answers), ("small", true, 4));
        assert_eq!((tried.late, tried.unsure, tried.passed), (1, 1, 1));
        assert_eq!((tried.compared, tried.agreed), (3, 1), "d-x has no active answer");
        assert_eq!(tried.median_ms, Some(30));
    }

    /// `aim` (docs/plans/continuous-talk-b.md, Б5): the small model in shadow is compared with what was done — the
    /// words' own action, or the face's work tools —, with the work it named; a phrase nothing was written of is not.
    #[test]
    fn aim_in_shadow_is_compared_with_what_was_done() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let aim = |about: &str, text: &str, answer: &Answer, shadow: bool, acted: Option<&str>| {
            let question = Question { about: Some(about.to_string()), ..Question::new(Kind::Aim, text) };
            journal.write(&question, "ru", answer, shadow, acted);
        };
        let to = |pick: &str, to: Option<&str>| Answer {
            pick: Some(pick.to_string()),
            p: vec![(pick.to_string(), 0.9)],
            by: By::Small,
            ms: 400,
            detail: to.map(|to| serde_json::json!({ "to": to })),
            ..Answer::default()
        };
        // The words stopped р3; the face added words to р4; the face answered itself; a turn cut short.
        aim(
            "t-1",
            "стоп",
            &Answer { detail: Some(serde_json::json!({ "to": "р3" })), ..answer(Some("stop"), By::Words, 0) },
            false,
            Some("stop:р3"),
        );
        aim("t-2", "и ещё хлеб", &answer(None, By::Words, 0), false, None);
        assert!(journal.acted(Kind::Aim, "t-2", "add:р4"));
        aim("t-3", "который час", &answer(None, By::Words, 0), false, None);
        assert!(journal.acted(Kind::Aim, "t-3", "home"));
        aim("t-4", "и это тоже", &answer(None, By::Words, 0), false, None);
        aim("t-1", "стоп", &to("stop", Some("р3")), true, None);
        aim("t-2", "и ещё хлеб", &to("add", Some("р3")), true, None);
        aim("t-3", "который час", &to("home", None), true, None);
        aim("t-4", "и это тоже", &to("add", Some("р4")), true, None);

        let rows = journal.rows(Kind::Aim, 10);
        assert!(rows.iter().any(|row| row.shadow && row.pick.as_deref() == Some("stop:р3")), "{rows:?}");
        let numbers = numbers(&journal, 0);
        let tried = numbers.steps.iter().find(|step| step.question == "aim" && step.shadow).expect("aim in shadow");
        assert_eq!((tried.by.as_str(), tried.answers), ("small", 4));
        assert_eq!((tried.compared, tried.agreed), (3, 2), "the wrong work is not agreed; t-4 is not compared");
    }

    /// Stage 0 of docs/plans/sense-decision-models.md: each model's own numbers, a failure told from an unsure
    /// answer, on and in shadow apart; the question's row with no pick is nobody's asking twice.
    #[test]
    fn each_model_has_its_own_numbers() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let of = |pick: Option<&str>, by: By, model: &str, ms: u64, why: Option<crate::sense::NoPick>| Answer {
            pick: pick.map(str::to_string),
            p: pick.map(|pick| vec![(pick.to_string(), 0.9)]).unwrap_or_default(),
            by,
            ms,
            model: Some(model.into()),
            why,
            ..Answer::default()
        };
        let (jev, glm) = ("typesafe/jev-1.16.0", "glm/glm-5");
        let question = |about: &str| Question { about: Some(about.into()), ..Question::new(Kind::Agent, "найди") };
        use crate::sense::NoPick::{Failed, Late, Unsure};
        // Jev stood twice; once unsure and once down, and the seat answered; once both gave nothing.
        journal.write_after(&question("t-1"), "ru", &of(Some("agent"), By::Small, jev, 250, None), &[]);
        journal.write_after(&question("t-2"), "ru", &of(Some("self"), By::Small, jev, 270, None), &[]);
        let unsure = [of(Some("agent"), By::Small, jev, 260, Some(Unsure))];
        journal.write_after(&question("t-3"), "ru", &of(Some("self"), By::Model, glm, 1900, None), &unsure);
        let down = [of(None, By::Small, jev, 90, Some(Failed))];
        journal.write_after(&question("t-4"), "ru", &of(Some("agent"), By::Model, glm, 1700, None), &down);
        let none = [of(None, By::Small, jev, 80, Some(Failed)), of(None, By::Model, glm, 5000, Some(Late))];
        journal.write_after(&question("t-5"), "ru", &of(None, By::Model, glm, 5080, Some(Late)), &none);
        // Another model in shadow beside them: one that would have stood, one answer that does not read.
        journal.write(&question("t-1"), "ru", &of(Some("agent"), By::Small, "ollama/kev", 1600, None), true, None);
        journal.write(&question("t-2"), "ru", &of(None, By::Small, "ollama/kev", 1500, None), true, Some("unread"));
        // A row before the migration names no model, and the words never do.
        journal.write(&question("t-0"), "ru", &answer(Some("self"), By::Model, 900), false, None);
        journal.write(&question("t-6"), "ru", &answer(Some("self"), By::Words, 0), false, None);

        let all = by_model(&journal, 0);
        let told: Vec<_> = all.iter().map(|m| (m.model.as_str(), m.by.as_str(), m.shadow, m.asked)).collect();
        assert_eq!(
            told,
            [(glm, "model", false, 3), (jev, "small", false, 5), ("ollama/kev", "small", true, 2)],
            "the ones that are on first"
        );
        let small = &all[1];
        assert_eq!(
            (small.answered, small.stood, small.unsure, small.failed, small.unread, small.late),
            (3, 2, 1, 2, 0, 0)
        );
        assert_eq!((small.median_ms, small.question.as_str()), (Some(260), "agent"), "of the askings it answered");
        let seat = &all[0];
        assert_eq!((seat.answered, seat.stood, seat.late, seat.median_ms), (2, 2, 1, Some(1700)));
        let tried = &all[2];
        assert_eq!((tried.answered, tried.stood, tried.unread, tried.median_ms), (1, 1, 1, Some(1600)));
        // The older table counts each question once, as before: a step's own row beside is not one of its answers.
        let steps = numbers(&journal, 0).steps;
        let active: u64 = steps.iter().filter(|step| step.question == "agent" && !step.shadow).map(|s| s.answers).sum();
        assert_eq!(active, 6, "t-0 to t-5 by a model, each once");
        let shadow = steps.iter().find(|step| step.shadow).expect("the model in shadow");
        assert_eq!((shadow.answers, shadow.unread), (2, 1));
    }

    /// Stage А5 of docs/plans/sense-decision-models.md: a model tried beside the one in use is compared by what was
    /// done and by what the person undid afterwards.
    #[test]
    fn a_model_tried_beside_is_compared_with_what_was_done_and_what_the_person_undid() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let of = |pick: &str, model: &str| Answer {
            pick: Some(pick.into()),
            p: vec![(pick.to_string(), 0.9)],
            by: By::Small,
            ms: 250,
            model: Some(model.into()),
            ..Answer::default()
        };
        let (jev, kev) = ("typesafe/jev-1.16.0", "ollama/kev");
        let question = |about: &str| Question { about: Some(about.into()), ..Question::new(Kind::Agent, "найди") };
        // Jev is on: three tasks given to the agent, one of them taken back at once; one phrase answered by itself.
        for about in ["t-1", "t-2", "t-3"] {
            journal.write_after(&question(about), "ru", &of("agent", jev), &[]);
        }
        journal.write_after(&question("t-4"), "ru", &of("self", jev), &[]);
        assert!(journal.outcome(Kind::Agent, "t-2", "fast"));
        // Kev beside it: the same on t-1 and t-2, another answer on t-3, unsure on t-4, which is never compared.
        journal.write(&question("t-1"), "ru", &of("agent", kev), true, None);
        journal.write(&question("t-2"), "ru", &of("agent", kev), true, None);
        journal.write(&question("t-3"), "ru", &of("self", kev), true, None);
        journal.write(&question("t-4"), "ru", &of("agent", kev), true, Some("unsure"));

        let all = by_model(&journal, 0);
        let on = all.iter().find(|m| m.model == jev).expect("the model in use");
        assert_eq!((on.stood, on.compared, on.agreed, on.corrected), (4, 0, 0, 1), "one of its picks was undone");
        let tried = all.iter().find(|m| m.model == kev).expect("the model beside");
        assert_eq!((tried.stood, tried.unsure), (3, 1));
        assert_eq!((tried.compared, tried.agreed, tried.corrected), (3, 2, 1), "it would have made the same mistake");
    }

    #[test]
    fn the_numbers_start_from_their_time() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        asked(&journal, Kind::Speak, "o-1", "ru", &answer(Some("say"), By::Model, 100), Some("said"));
        assert_eq!(numbers(&journal, 0).speak.len(), 1);
        let later = numbers(&journal, now_ms() + 60_000);
        assert!(later.speak.is_empty() && later.steps.is_empty());
    }
}
