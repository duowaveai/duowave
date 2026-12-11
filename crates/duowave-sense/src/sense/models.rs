//! The steps that wait for a model, and the cascade that asks them: `ask_async` (docs/plans/always-on.md, section 7).
//!
//! - **From above.** «Чутьё» knows nothing of the brain: the gateway gives it the steps. The small decision model
//!   (`By::Small`): Jev in the cloud, or a local one on a Турбо or a Mac, never on a station. The router seat «Чутьё»
//!   (`By::Model`): the fast seat's model until the person picks another. The small one is asked first, and the seat
//!   only when it is not sure (section 8, level 2).
//! - **The words first.** What the words steps know stands: a model never overrules them. A words answer with no pick
//!   passes the question on.
//! - **The deadline.** The whole cascade answers within the question's `deadline_ms`. A step over it passes, and the
//!   next one gets what is left. Nobody sure in time: no pick, and the caller does what it does with no model.
//! - **How sure.** A model step's pick stands when it is one of the options and its `p` reaches the threshold of the
//!   phrase's language. Thresholds fitted on English do not hold for Russian (r3, XDecideBench), so each language has
//!   its own. Russian is set first; the others are stricter until the journal's numbers for them fit their own. A
//!   step may say its own (`ModelStep::threshold`): the gateway's steps read the one the night tuned from what people
//!   corrected (stage 7 of docs/plans/agent-first-decisions.md), at each question.
//! - **Shadow.** A step in shadow answers beside the active ones and only writes to the journal: how a second model is
//!   tried beside the one in use. No step starts in shadow (D7, D8).
//! - **The audio side never waits.** Its kinds keep the synchronous `ask`, which never asks a model step.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{Answer, By, Journal, Kind, Question, Sense};

/// How a model step runs for a kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Off,
    /// It answers beside the active steps and only writes to the journal.
    Shadow,
    On,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Shadow => "shadow",
            Mode::On => "on",
        }
    }
}

/// A step that waits for a model.
#[async_trait]
pub trait ModelStep: Send + Sync {
    fn by(&self) -> By;
    /// How it runs for this kind now. Read at each question, so a setting changed holds from the next one.
    fn mode(&self, kind: Kind) -> Mode;
    /// Its answer. None: it passes (no model chosen, no connection, an answer it could not read).
    async fn ask(&self, question: &Question) -> Option<Answer>;
    /// How sure its pick must be to stand, for a language (a base code): the code's own unless the step says another.
    /// Read at each question.
    fn threshold(&self, lang: &str) -> f32 {
        threshold(self.by(), lang)
    }
}

/// The deadline of a question that names none.
pub const DEADLINE_MS: u64 = 10_000;
/// How long a step in shadow may take. It holds nobody, so it may run past the deadline: the journal shows how late.
pub const SHADOW_MS: u64 = 30_000;

/// How sure a model step must be for its pick to stand, by language: (language, the small model, the seat).
const THRESHOLDS: &[(&str, f32, f32)] = &[("ru", 0.8, 0.5)];
/// A language not in `THRESHOLDS`.
const OTHER: (f32, f32) = (0.9, 0.6);

/// The threshold of a step for a language (a base code: `ru`). The words have none: what they know stands.
pub fn threshold(by: By, lang: &str) -> f32 {
    let (small, seat) =
        THRESHOLDS.iter().find(|(code, ..)| *code == lang).map_or(OTHER, |(_, small, seat)| (*small, *seat));
    match by {
        By::Words => 0.0,
        By::Small => small,
        By::Model => seat,
    }
}

/// A model step's answer stands: a pick among the question's options, sure enough for the step's threshold of the
/// language (`bar`).
pub fn stands(answer: &Answer, question: &Question, bar: f32) -> bool {
    let Some(pick) = &answer.pick else { return false };
    let choices = question.choices();
    (choices.is_empty() || choices.contains(pick)) && answer.sureness().unwrap_or(0.0) >= bar
}

/// What the cascade did, for the log and for an answer with no pick.
#[derive(Debug)]
struct Trail {
    /// The last step asked.
    asked: By,
    /// The steps over the deadline.
    late: Vec<By>,
    /// The last answer that was not sure enough: its numbers go with an answer with no pick.
    unsure: Option<Answer>,
}

impl Sense {
    /// The whole cascade within the question's deadline: the words steps, then the model steps that are on for its
    /// kind. The steps in shadow answer beside it and only write to the journal. Nobody sure in time: no pick, with
    /// the last unsure answer's numbers.
    pub async fn ask_async(&self, question: &Question) -> Answer {
        let started = Instant::now();
        let lang = question.language();
        let deadline = Duration::from_millis(question.deadline_ms.unwrap_or(DEADLINE_MS));
        let (mut active, mut shadow) = (Vec::new(), Vec::new());
        for step in &self.models {
            match step.mode(question.kind) {
                Mode::On => active.push(step.clone()),
                Mode::Shadow => shadow.push(step.clone()),
                Mode::Off => {}
            }
        }
        if let Some(journal) = &self.journal {
            for step in &shadow {
                beside(step.clone(), question.clone(), lang.clone(), deadline, journal.clone());
            }
        }
        let words = self.words(question);
        let mut trail = Trail {
            asked: self.steps.last().map_or(By::Words, |step| step.by()),
            late: Vec::new(),
            unsure: words.clone(),
        };
        let mut answer = words.filter(|words| words.pick.is_some());
        if answer.is_none() {
            for (at, step) in active.iter().enumerate() {
                trail.asked = step.by();
                let left = deadline.saturating_sub(started.elapsed());
                if left.is_zero() {
                    trail.late.push(step.by());
                    continue;
                }
                // A step with another after it gets half of what is left: a model that does not answer (a Mac
                // asleep, a Турбо away) leaves the next one time to.
                let given = if at + 1 < active.len() { left / 2 } else { left };
                match tokio::time::timeout(given, step.ask(question)).await {
                    Ok(Some(mut found)) => {
                        found.by = step.by();
                        if stands(&found, question, step.threshold(&lang)) {
                            answer = Some(found);
                            break;
                        }
                        trail.unsure = Some(found);
                    }
                    Ok(None) => {}
                    Err(_) => trail.late.push(step.by()),
                }
            }
        }
        let mut answer = answer.unwrap_or_else(|| Answer {
            pick: None,
            p: trail.unsure.take().map(|unsure| unsure.p).unwrap_or_default(),
            by: trail.asked,
            ..Answer::default()
        });
        answer.ms = started.elapsed().as_millis() as u64;
        tracing::debug!(
            target: "sense",
            kind = question.kind.as_str(),
            lang,
            pick = ?answer.pick,
            by = answer.by.as_str(),
            ms = answer.ms,
            late = ?trail.late,
            "asked"
        );
        if let Some(journal) = &self.journal {
            if question.kind.journals() || !shadow.is_empty() {
                journal.write(question, &lang, &answer, false, None);
            }
        }
        answer
    }
}

/// A step in shadow: asked beside the cascade, its answer only written, as it is. `acted` says what would have been
/// of it: `late` past the deadline, `unsure` short of its threshold, `passed` with no answer, none when it would have
/// stood.
fn beside(step: Arc<dyn ModelStep>, question: Question, lang: String, deadline: Duration, journal: Arc<Journal>) {
    tokio::spawn(async move {
        let started = Instant::now();
        let found = tokio::time::timeout(Duration::from_millis(SHADOW_MS), step.ask(&question)).await;
        let elapsed = started.elapsed();
        let found = found.ok().flatten();
        let mut answer = found.clone().unwrap_or_default();
        answer.by = step.by();
        answer.ms = elapsed.as_millis() as u64;
        let acted = if elapsed > deadline {
            Some("late")
        } else if found.is_none() {
            Some("passed")
        } else if !stands(&answer, &question, step.threshold(&lang)) {
            Some("unsure")
        } else {
            None
        };
        journal.write(&question, &lang, &answer, true, acted);
    });
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::sense::{Step, WordsStep};
    use duowave_base::storage::db::Db;

    /// A model step that answers one pick after a while, and counts how often it was asked.
    struct Fake {
        by: By,
        modes: Vec<(Kind, Mode)>,
        pick: &'static str,
        p: f32,
        delay_ms: u64,
        asked: AtomicUsize,
        /// Its own threshold, when it says one (a tuned one).
        bar: std::sync::Mutex<Option<f32>>,
    }

    fn fake(by: By, modes: &[(Kind, Mode)], pick: &'static str, p: f32, delay_ms: u64) -> Arc<Fake> {
        Arc::new(Fake {
            by,
            modes: modes.to_vec(),
            pick,
            p,
            delay_ms,
            asked: AtomicUsize::new(0),
            bar: std::sync::Mutex::new(None),
        })
    }

    #[async_trait]
    impl ModelStep for Fake {
        fn by(&self) -> By {
            self.by
        }

        fn mode(&self, kind: Kind) -> Mode {
            self.modes.iter().find(|(asked, _)| *asked == kind).map_or(Mode::Off, |(_, mode)| *mode)
        }

        async fn ask(&self, _question: &Question) -> Option<Answer> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
            Some(Answer { pick: Some(self.pick.into()), p: vec![(self.pick.into(), self.p)], ..Answer::default() })
        }

        fn threshold(&self, lang: &str) -> f32 {
            self.bar.lock().unwrap().unwrap_or_else(|| threshold(self.by, lang))
        }
    }

    impl Fake {
        fn asked(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }

        fn set_bar(&self, bar: Option<f32>) {
            *self.bar.lock().unwrap() = bar;
        }
    }

    /// Words of `agent` in a test: «который час» is the face's, the rest they do not know.
    struct AgentWords;

    impl Step for AgentWords {
        fn by(&self) -> By {
            By::Words
        }

        fn ask(&self, question: &Question) -> Option<Answer> {
            (question.kind == Kind::Agent).then(|| {
                let pick = question.text.contains("час").then(|| "self".to_string());
                Answer { p: pick.iter().map(|pick| (pick.clone(), 1.0)).collect(), pick, ..Answer::default() }
            })
        }
    }

    fn route(text: &str, lang: &str) -> Question {
        Question { lang: Some(lang.into()), about: Some("batch-1".into()), ..Question::new(Kind::Agent, text) }
    }

    fn sense(models: Vec<Arc<dyn ModelStep>>) -> Sense {
        Sense::new(vec![Box::new(AgentWords), Box::new(WordsStep)]).with_models(models)
    }

    const ON: &[(Kind, Mode)] = &[(Kind::Agent, Mode::On), (Kind::Speak, Mode::On)];

    #[tokio::test]
    async fn an_agent_or_speak_question_is_answered_by_words_or_by_the_seat_within_its_deadline() {
        let seat = fake(By::Model, ON, "agent", 0.9, 5);
        let with_seat = sense(vec![seat.clone()]);
        let answer = with_seat.ask_async(&route("который час", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("self"), By::Words));
        assert_eq!(seat.asked(), 0, "what the words know stands: the model is not asked");
        let answer = with_seat.ask_async(&route("найди билеты подешевле", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("agent"), By::Model));
        let speak = Question { lang: Some("ru".into()), ..Question::new(Kind::Speak, "Цена 3190") };
        let quiet = fake(By::Model, ON, "quiet", 0.7, 5);
        assert_eq!(sense_of(quiet.clone()).ask_async(&speak).await.pick.as_deref(), Some("quiet"), "its own options");
        // Over the deadline: no pick, in time.
        let slow = fake(By::Model, ON, "agent", 0.9, 5_000);
        let started = Instant::now();
        let late = Question { deadline_ms: Some(100), ..route("найди билеты", "ru") };
        let answer = sense(vec![slow.clone()]).ask_async(&late).await;
        assert_eq!((answer.pick, answer.by, slow.asked()), (None, By::Model, 1));
        assert!(started.elapsed() < Duration::from_millis(2_000), "{:?}", started.elapsed());
        // A step that is off is not asked; with no model step on, no pick: the caller does without a model.
        let off = fake(By::Model, &[(Kind::Speak, Mode::On)], "agent", 0.9, 5);
        let answer = sense(vec![off.clone()]).ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick, off.asked()), (None, 0));
    }

    fn sense_of(step: Arc<Fake>) -> Sense {
        sense(vec![step])
    }

    #[tokio::test]
    async fn the_small_model_goes_first_and_the_seat_only_when_it_is_not_sure_by_the_language_s_threshold() {
        let seat = fake(By::Model, ON, "think", 0.9, 5);
        let sure = fake(By::Small, ON, "agent", 0.95, 5);
        // Given in any order, the small one is asked first.
        let answer = sense(vec![seat.clone(), sure.clone()]).ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by, seat.asked()), (Some("agent"), By::Small, 0));
        // 0.85: sure enough in Russian, not in a language whose thresholds are not fitted yet.
        let middle = fake(By::Small, ON, "agent", 0.85, 5);
        let answer = sense(vec![middle.clone(), seat.clone()]).ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("agent"), By::Small));
        let answer = sense(vec![middle.clone(), seat.clone()]).ask_async(&route("find me tickets", "en")).await;
        assert_eq!((answer.pick.as_deref(), answer.by, seat.asked()), (Some("think"), By::Model, 1));
        // A pick that is not among the options does not stand; nobody sure — the last numbers, no pick.
        let stray = fake(By::Small, ON, "telegram", 0.99, 5);
        let unsure = fake(By::Model, ON, "agent", 0.3, 5);
        let answer = sense(vec![stray, unsure]).ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick, answer.by, answer.p), (None, By::Model, vec![("agent".to_string(), 0.3)]));
        assert_eq!(threshold(By::Words, "ru"), 0.0, "what the words know always stands");
    }

    /// A step that says its own threshold (one the night tuned, stage 7 of docs/plans/agent-first-decisions.md): the
    /// cascade takes it, read at each question, and the code's again once it says none.
    #[tokio::test]
    async fn a_step_s_own_threshold_is_read_at_each_question() {
        let small = fake(By::Small, ON, "agent", 0.75, 5);
        let seat = fake(By::Model, ON, "self", 0.9, 5);
        let both = sense(vec![small.clone(), seat.clone()]);
        let answer = both.ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("self"), By::Model), "0.75 is short of the code's 0.8");
        small.set_bar(Some(0.72));
        let answer = both.ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("agent"), By::Small), "the tuned 0.72 lets it stand");
        small.set_bar(None);
        let answer = both.ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("self"), By::Model), "the code's again");
    }

    #[tokio::test]
    async fn a_step_in_shadow_writes_to_the_journal_and_changes_nothing() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let seat = fake(By::Model, ON, "say", 0.9, 5);
        let tried = fake(By::Small, &[(Kind::Speak, Mode::Shadow), (Kind::Answer, Mode::Shadow)], "quiet", 0.95, 5);
        let alone = Sense::new(vec![Box::new(WordsStep)]).with_models(vec![seat.clone()]);
        let both = Sense::new(vec![Box::new(WordsStep)])
            .with_models(vec![seat.clone(), tried.clone()])
            .with_journal(journal.clone());
        let speak = Question { about: Some("item-7".into()), ..Question::new(Kind::Speak, "Цена 3190") };
        let before = alone.ask_async(&speak).await;
        let answer = both.ask_async(&speak).await;
        assert_eq!((answer.pick, answer.by), (before.pick, before.by), "the shadow changes nothing");
        let rows = written(&journal, Kind::Speak, 2).await;
        let active = rows.iter().find(|row| !row.shadow).unwrap();
        let shadow = rows.iter().find(|row| row.shadow).unwrap();
        assert_eq!((active.pick.as_deref(), active.by.as_deref()), (Some("say"), Some("model")));
        assert_eq!(
            (shadow.pick.as_deref(), shadow.by.as_deref(), shadow.acted.as_deref()),
            (Some("quiet"), Some("small"), None)
        );
        assert_eq!((active.about.as_deref(), active.lang.as_str()), (Some("item-7"), "ru"));
        assert_eq!(active.question["options"], serde_json::json!(["say", "later", "merge", "quiet"]));
        // A kind of Thinking's goes to the journal only while a step of it is in shadow.
        both.ask_async(&Question::new(Kind::Answer, "да")).await;
        assert_eq!(written(&journal, Kind::Answer, 2).await.len(), 2);
        both.ask_async(&Question::new(Kind::Quick, "погода")).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(journal.rows(Kind::Quick, 10).is_empty());
        // The policy and the person write to the active row.
        assert!(
            journal.acted(Kind::Speak, "item-7", "said") && journal.outcome(Kind::Speak, "item-7", "should_have_said")
        );
        let rows = journal.rows(Kind::Speak, 10);
        let active = rows.iter().find(|row| !row.shadow).unwrap();
        assert_eq!((active.acted.as_deref(), active.outcome.as_deref()), (Some("said"), Some("should_have_said")));
        assert!(rows.iter().find(|row| row.shadow).unwrap().outcome.is_none());
        assert!(!journal.acted(Kind::Speak, "item-8", "said"), "nothing about it");
    }

    /// The journal's rows of a kind once `count` are there: a step in shadow writes after the answer.
    async fn written(journal: &Journal, kind: Kind, count: usize) -> Vec<crate::sense::journal::Row> {
        for _ in 0..200 {
            let rows = journal.rows(kind, 10);
            if rows.len() >= count {
                return rows;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        journal.rows(kind, 10)
    }

    #[tokio::test]
    async fn a_step_in_shadow_past_the_deadline_is_written_late() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let tried = fake(By::Small, &[(Kind::Agent, Mode::Shadow)], "agent", 0.95, 300);
        let tried_beside = sense(vec![tried]).with_journal(journal.clone());
        let answer = tried_beside.ask_async(&Question { deadline_ms: Some(50), ..route("найди билеты", "ru") }).await;
        assert_eq!(answer.pick, None, "nobody on: no pick, at once");
        let rows = written(&journal, Kind::Agent, 2).await;
        let shadow = rows.iter().find(|row| row.shadow).unwrap();
        assert_eq!((shadow.pick.as_deref(), shadow.acted.as_deref()), (Some("agent"), Some("late")));
        assert!(shadow.ms.unwrap() >= 300, "{shadow:?}");
    }

    /// The audio side's kinds keep the synchronous way: a model step on for every kind is never asked by it, and the
    /// time of a thousand questions stays as it was.
    #[test]
    fn the_audio_side_s_kinds_answer_as_fast_as_before() {
        let every: Vec<(Kind, Mode)> = Kind::ALL.iter().map(|kind| (*kind, Mode::On)).collect();
        let slow = fake(By::Model, &every, "x", 1.0, 1_000);
        let before = Sense::new(vec![Box::new(WordsStep)]);
        let now = Sense::new(vec![Box::new(WordsStep)]).with_models(vec![slow.clone()]);
        let others = vec!["Алиса".to_string()];
        let time = |sense: &Sense| {
            let started = Instant::now();
            for _ in 0..1000 {
                sense.finished("Сделай виджет, чтобы", Some("ru"), true);
                sense.window("Хватит.", Some("ru"));
                sense.for_us("Алиса, включи музыку", Some("ru"), &others);
            }
            started.elapsed()
        };
        // Warm both, then measure.
        time(&before);
        time(&now);
        let (was, is) = (time(&before), time(&now));
        eprintln!("1000 × (finished, window, for_us): {was:?} before, {is:?} with a model step on");
        assert_eq!(slow.asked(), 0);
        assert!(is < was * 2 + Duration::from_millis(50), "{was:?} → {is:?}");
    }
}
