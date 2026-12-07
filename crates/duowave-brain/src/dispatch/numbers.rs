//! The journal's numbers for the developer page (docs/plans/always-on.md, stage 10). From «Чутьё»'s journal, per
//! language: thresholds fitted on one do not hold for another.
//!
//! - **«Распределитель»** (`route`), per kind of pick: what was done with the picks, and how often the person said «Да»
//!   to the question «Это надо было поручить?». A kind whose «Да» is high is worth moving to the full mode.
//! - **The judge** (`speak`): its verdicts, what the outbox did after them, and the quiet items the person pulled back
//!   with «Это надо было сказать».
//! - **What the Workshop makes** (`shape`, docs/plans/widgets-apps.md, stage 3), per value: the questions asked, the
//!   «Да» (with «Всегда так») and «Нет» to them, and what was made at once. A value whose «Да» is high is worth its
//!   full mode (`shape.desk`…).
//! - **The model steps:** how long they take, the ones in shadow apart, and how often a step in shadow picked what the
//!   active one did.
//!
//! The rows in shadow changed nothing, so the picks and the judge count only the active ones.

use std::collections::BTreeMap;

use serde::Serialize;

use super::cards::{CardKind, THINKING};
use crate::sense::journal::{Journal, Row, COMPUTER_ROWS};
use crate::sense::Kind;

/// What «Распределитель» did with the picks of one kind, in one language, and what the person said.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Picks {
    pub lang: String,
    pub kind: CardKind,
    /// The tasks this kind was picked for. A task nobody was picked for is Thinking's.
    pub picked: u64,
    /// Picked by the address, the home's words or a plain command. A task nobody was picked for counts in neither.
    pub by_words: u64,
    /// Picked by a model.
    pub by_model: u64,
    /// The pick acted alone.
    pub acted: u64,
    /// The person was asked first.
    pub asked: u64,
    /// Thinking heard it and decided.
    pub hint: u64,
    /// Thinking took it.
    pub default: u64,
    /// The answers to the question: «Да», «Всегда так», «Нет», none before it closed.
    pub yes: u64,
    pub always: u64,
    pub no: u64,
    pub unanswered: u64,
    /// The person stopped the work it was given.
    pub stopped: u64,
    /// «Да» and «Всегда так» among the answers. None: no answers yet.
    pub yes_share: Option<f64>,
}

impl Picks {
    fn new(lang: &str, kind: CardKind) -> Picks {
        Picks {
            lang: lang.to_string(),
            kind,
            picked: 0,
            by_words: 0,
            by_model: 0,
            acted: 0,
            asked: 0,
            hint: 0,
            default: 0,
            yes: 0,
            always: 0,
            no: 0,
            unanswered: 0,
            stopped: 0,
            yes_share: None,
        }
    }
}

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
    /// `route` or `speak`.
    pub question: String,
    pub lang: String,
    /// `small` or `model`.
    pub by: String,
    pub shadow: bool,
    pub answers: u64,
    pub median_ms: Option<u64>,
    pub p95_ms: Option<u64>,
    /// In shadow: past the deadline, short of its threshold, with no answer.
    pub late: u64,
    pub unsure: u64,
    pub passed: u64,
    /// In shadow: the answers beside an active one, and those that picked what it did.
    pub compared: u64,
    pub agreed: u64,
}

/// What was done with one value of `shape`, in every language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shaped {
    /// The person was asked «…Делать?».
    pub asked: u64,
    /// «Да» and «Всегда так».
    pub yes: u64,
    pub no: u64,
    /// Made with no question: by the words, the fast path, the full mode.
    pub at_once: u64,
}

/// The numbers since `from`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbers {
    /// Ms since the epoch.
    pub from: u64,
    pub route: Vec<Picks>,
    pub speak: Vec<Judged>,
    /// By the value: `desk`, `app`, `service`, `widget`, `card`, `agent`, `words`.
    pub shape: BTreeMap<String, Shaped>,
    pub steps: Vec<Step>,
}

/// The numbers of the journal's rows since `from`.
pub fn numbers(journal: &Journal, from: u64) -> Numbers {
    let since = |kind: Kind| -> Vec<Row> {
        journal.rows(kind, COMPUTER_ROWS as usize).into_iter().filter(|row| row.at >= from).collect()
    };
    let (route, speak) = (since(Kind::Route), since(Kind::Speak));
    let (shape, command) = (since(Kind::Shape), since(Kind::Command));
    Numbers {
        from,
        route: picks(&route),
        speak: judged(&speak),
        shape: shaped(&shape),
        steps: steps(&[&route, &speak, &shape, &command]),
    }
}

fn shaped(rows: &[Row]) -> BTreeMap<String, Shaped> {
    let mut all: BTreeMap<String, Shaped> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.shadow) {
        let Some(pick) = row.pick.as_deref() else { continue };
        let shaped = all.entry(pick.to_string()).or_default();
        match row.acted.as_deref() {
            Some("asked") => shaped.asked += 1,
            Some("acted" | "fast") => shaped.at_once += 1,
            _ => {}
        }
        match row.outcome.as_deref() {
            Some("yes" | "always") => shaped.yes += 1,
            Some("no") => shaped.no += 1,
            _ => {}
        }
    }
    all
}

/// Russian first: it is set first. Then the others by their code.
fn lang_key(lang: &str) -> (bool, String) {
    (lang != "ru", lang.to_string())
}

fn share(part: u64, of: u64) -> Option<f64> {
    (of > 0).then(|| (part as f64 / of as f64 * 1000.0).round() / 1000.0)
}

/// A step that waits for a model, not the words.
fn by_model(row: &Row) -> bool {
    matches!(row.by.as_deref(), Some("small" | "model"))
}

fn picks(rows: &[Row]) -> Vec<Picks> {
    let mut all: BTreeMap<((bool, String), CardKind), Picks> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.shadow) {
        let kind = CardKind::of_id(row.pick.as_deref().unwrap_or(THINKING));
        let picks = all.entry((lang_key(&row.lang), kind)).or_insert_with(|| Picks::new(&row.lang, kind));
        picks.picked += 1;
        if row.acted.as_deref() != Some("default") {
            if by_model(row) {
                picks.by_model += 1;
            } else {
                picks.by_words += 1;
            }
        }
        match row.acted.as_deref() {
            Some("acted") => picks.acted += 1,
            Some("asked") => picks.asked += 1,
            Some("hint") => picks.hint += 1,
            Some("default") => picks.default += 1,
            _ => {}
        }
        match row.outcome.as_deref() {
            Some("yes") => picks.yes += 1,
            Some("always") => picks.always += 1,
            Some("no") => picks.no += 1,
            Some("none") => picks.unanswered += 1,
            Some("stopped") => picks.stopped += 1,
            _ => {}
        }
    }
    all.into_values()
        .map(|mut picks| {
            picks.yes_share = share(picks.yes + picks.always, picks.yes + picks.always + picks.no);
            picks
        })
        .collect()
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
        // The active pick of each question, for the steps in shadow beside it.
        let active: BTreeMap<&str, Option<&str>> = rows
            .iter()
            .filter(|row| !row.shadow)
            .filter_map(|row| Some((row.about.as_deref()?, row.pick.as_deref())))
            .collect();
        for row in rows.iter().filter(|row| by_model(row)) {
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
        Answer { pick: pick.map(str::to_string), p: Vec::new(), by, ms, detail: None }
    }

    fn asked(journal: &Journal, kind: Kind, about: &str, lang: &str, answer: &Answer, acted: Option<&str>) {
        let question = Question { about: Some(about.to_string()), ..Question::new(kind, "найди билеты") };
        journal.write(&question, lang, answer, false, acted);
    }

    fn shadow(journal: &Journal, about: &str, answer: &Answer, acted: Option<&str>) {
        let question =
            Question { about: Some(about.to_string()), ..Question::new(Kind::Route, "найди билеты") };
        journal.write(&question, "ru", answer, true, acted);
    }

    /// The «Да» share per kind of pick counts the questions' answers, «Всегда так» as a «Да», and leaves the closed
    /// ones and the stopped works apart; the words' picks and the model's are told apart; Russian comes first.
    #[test]
    fn the_picks_count_the_answers_to_the_questions_per_kind_and_language() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let model = |pick| answer(Some(pick), By::Model, 500);
        for (about, outcome) in [("d-1", "yes"), ("d-2", "always"), ("d-3", "no"), ("d-4", "none")] {
            asked(&journal, Kind::Route, about, "ru", &model("agent-k1"), Some("asked"));
            assert!(journal.outcome(Kind::Route, about, outcome));
        }
        asked(&journal, Kind::Route, "d-5", "ru", &answer(Some("agent-k1"), By::Words, 0), Some("acted"));
        assert!(journal.outcome(Kind::Route, "d-5", "stopped"));
        asked(&journal, Kind::Route, "d-6", "ru", &answer(Some("hands"), By::Words, 0), Some("acted"));
        asked(&journal, Kind::Route, "d-7", "ru", &answer(None, By::Model, 900), Some("default"));
        asked(&journal, Kind::Route, "d-8", "en", &model("agent-k1"), Some("asked"));
        assert!(journal.outcome(Kind::Route, "d-8", "yes"));
        shadow(&journal, "d-1", &answer(Some("agent-k1"), By::Small, 40), None);

        let numbers = numbers(&journal, 0);
        let kinds: Vec<(&str, CardKind, u64)> =
            numbers.route.iter().map(|picks| (picks.lang.as_str(), picks.kind, picks.picked)).collect();
        assert_eq!(
            kinds,
            [
                ("ru", CardKind::Hands, 1),
                ("ru", CardKind::Thinking, 1),
                ("ru", CardKind::Agent, 5),
                ("en", CardKind::Agent, 1)
            ],
            "the step in shadow changed nothing and is not a pick"
        );
        let agent = &numbers.route[2];
        assert_eq!((agent.asked, agent.acted, agent.by_model, agent.by_words), (4, 1, 4, 1));
        assert_eq!((agent.yes, agent.always, agent.no, agent.unanswered, agent.stopped), (1, 1, 1, 1, 1));
        assert_eq!(agent.yes_share, Some(0.667), "«Да» and «Всегда так» of the three answers");
        assert_eq!(numbers.route[1].default, 1, "no pick: Thinking took it");
        assert_eq!((numbers.route[1].by_words, numbers.route[1].by_model), (0, 0), "nobody picked it");
        assert_eq!(numbers.route[0].yes_share, None, "no questions, no share");
        assert_eq!(numbers.route[3].yes_share, Some(1.0));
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
            asked(&journal, Kind::Route, &about, "ru", &answer(Some("agent-k1"), By::Model, ms), Some("asked"));
        }
        asked(&journal, Kind::Route, "d-9", "ru", &answer(Some("hands"), By::Words, 0), Some("acted"));
        shadow(&journal, "d-0", &answer(Some("agent-k1"), By::Small, 30), None);
        shadow(&journal, "d-1", &answer(Some("thinking"), By::Small, 50), Some("unsure"));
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

    /// The shapes by their value: the questions, their «Да» with «Всегда так», their «Нет», and what was made at once.
    #[test]
    fn the_shapes_count_their_questions_and_what_was_made_at_once() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        let model = |pick| answer(Some(pick), By::Model, 700);
        for (about, outcome) in [("d-1", "yes"), ("d-2", "always"), ("d-3", "no")] {
            asked(&journal, Kind::Shape, about, "ru", &model("app"), Some("asked"));
            assert!(journal.outcome(Kind::Shape, about, outcome));
        }
        asked(&journal, Kind::Shape, "d-4", "ru", &answer(Some("widget"), By::Words, 0), Some("fast"));
        asked(&journal, Kind::Shape, "d-5", "en", &model("widget"), Some("acted"));
        asked(&journal, Kind::Shape, "d-6", "ru", &model("words"), Some("default"));
        let numbers = numbers(&journal, 0);
        assert_eq!(numbers.shape["app"], Shaped { asked: 3, yes: 2, no: 1, at_once: 0 });
        assert_eq!(numbers.shape["widget"], Shaped { at_once: 2, ..Shaped::default() });
        assert_eq!(numbers.shape["words"], Shaped::default());
        let view = serde_json::to_value(&numbers.shape["widget"]).unwrap();
        assert_eq!(view, serde_json::json!({"asked": 0, "yes": 0, "no": 0, "atOnce": 2}));
        assert!(numbers.steps.iter().any(|step| step.question == "shape"), "{:?}", numbers.steps);
    }

    #[test]
    fn the_numbers_start_from_their_time() {
        let journal = Journal::new(Arc::new(Db::memory()), 100);
        asked(&journal, Kind::Route, "d-1", "ru", &answer(Some("agent-k1"), By::Model, 100), Some("asked"));
        assert_eq!(numbers(&journal, 0).route.len(), 1);
        let later = numbers(&journal, now_ms() + 60_000);
        assert!(later.route.is_empty() && later.steps.is_empty());
    }
}
