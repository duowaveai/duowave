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
//! - **Why there is no answer.** A step that was asked and gave no pick that stands says why (`NoPick`): unsure, late,
//!   its model failed, or its answer does not read. Each such asking gets a row of its own in the journal with the
//!   model's name, so a model that is down is told from one that is unsure (stage 0 of
//!   docs/plans/sense-decision-models.md). A step that was not asked (no model chosen for it, or the question is not
//!   its) writes nothing.
//! - **A step's own wait.** A step may say how long it is worth waiting for (`ModelStep::cap_ms`): a decision model
//!   that answers in a quarter of a second is not waited for half of the deadline when it is down (stage А9 of
//!   docs/plans/sense-decision-models.md). The next step gets what is left.
//! - **A model that keeps failing rests.** After `FAILS_IN_A_ROW` failures in a row — not reached, refused, past its
//!   time — a step leaves its model alone for `REST_MS` and the next step answers meanwhile (`Rests`, stage А6). The
//!   cascade tells a step that it ran past its time (`ModelStep::late`): the step cannot see that itself.
//! - **The audio side never waits.** Its kinds keep the synchronous `ask`, which never asks a model step.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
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

/// Why a model step that was asked gave no pick that stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoPick {
    /// Short of its threshold, or a pick that is not among the options.
    Unsure,
    /// Past its time.
    Late,
    /// Its model was not reached, refused, or is out of its limit.
    Failed,
    /// Its model answered, and the answer does not read.
    Unread,
}

impl NoPick {
    pub fn as_str(self) -> &'static str {
        match self {
            NoPick::Unsure => "unsure",
            NoPick::Late => "late",
            NoPick::Failed => "failed",
            NoPick::Unread => "unread",
        }
    }
}

/// A model step with no answer for a question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Missed {
    /// None: it was not asked — no model is chosen for it, or the question is not its. Nothing is written of it.
    pub why: Option<NoPick>,
    /// The model asked, `<provider>/<model>`.
    pub model: Option<String>,
}

impl Missed {
    /// Not asked: no model is chosen for the step, or the question is not its.
    pub fn not_asked() -> Missed {
        Missed::default()
    }

    /// Its model was not reached, refused, or is out of its limit.
    pub fn failed(model: Option<String>) -> Missed {
        Missed { why: Some(NoPick::Failed), model }
    }

    /// Its model answered, and the answer does not read.
    pub fn unread(model: Option<String>) -> Missed {
        Missed { why: Some(NoPick::Unread), model }
    }
}

/// A step that waits for a model.
#[async_trait]
pub trait ModelStep: Send + Sync {
    fn by(&self) -> By;
    /// How it runs for this kind now. Read at each question, so a setting changed holds from the next one.
    fn mode(&self, kind: Kind) -> Mode;
    /// The model it asks now, `<provider>/<model>`: for the row of an asking that ran past its time, which gave no
    /// answer to read it from. None: not known.
    fn model(&self) -> Option<String> {
        None
    }
    /// Its answer, with the model that gave it (`Answer::model`). `Missed`: it has none — not asked, its model failed,
    /// or an answer that does not read.
    async fn ask(&self, question: &Question) -> Result<Answer, Missed>;
    /// How sure its pick must be to stand, for a kind and a language (a base code): the code's own unless the step
    /// says another. Read at each question.
    fn threshold(&self, _kind: Kind, lang: &str) -> f32 {
        threshold(self.by(), lang)
    }
    /// The longest it is worth waiting for, for a kind, ms: a step that knows how fast its model answers says so, and
    /// the cascade waits no longer than that, nor than its share of the deadline. None: its share.
    fn cap_ms(&self, _kind: Kind) -> Option<u64> {
        None
    }
    /// The cascade stopped waiting for it: the asking ran past its time. A step that counts its model's failures
    /// counts this one.
    fn late(&self, _kind: Kind) {}
}

/// After this many failures in a row a model rests.
pub const FAILS_IN_A_ROW: u32 = 3;
/// How long a model that keeps failing is left alone, ms.
pub const REST_MS: u64 = 5 * 60 * 1000;

/// The models that keep failing, each by its name (`<provider>/<model>`): after `FAILS_IN_A_ROW` failures in a row a
/// model rests for `REST_MS` and is not asked; then it is tried again, and one more failure sends it back to rest. An
/// answer clears its count. Kept by a step for this start only.
#[derive(Default)]
pub struct Rests {
    state: Mutex<HashMap<String, Rest>>,
}

#[derive(Default, Clone, Copy)]
struct Rest {
    fails: u32,
    until: Option<Instant>,
}

impl Rests {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Rest>> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether the model is left alone at `now`.
    pub fn resting(&self, model: &str, now: Instant) -> bool {
        self.lock().get(model).and_then(|rest| rest.until).is_some_and(|until| now < until)
    }

    /// The model failed at `now`. True when this failure sends it to rest.
    pub fn failed(&self, model: &str, now: Instant) -> bool {
        let mut state = self.lock();
        let rest = state.entry(model.to_string()).or_default();
        rest.fails = rest.fails.saturating_add(1);
        if rest.fails < FAILS_IN_A_ROW {
            return false;
        }
        rest.until = Some(now + Duration::from_millis(REST_MS));
        true
    }

    /// The model answered.
    pub fn answered(&self, model: &str) {
        self.lock().remove(model);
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
    /// The model steps that were asked and passed the question on, in order: each with its own time, its model and
    /// why (`Answer::why`). The journal keeps a row of each.
    passed: Vec<Answer>,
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
            passed: Vec::new(),
        };
        let mut answer = words.filter(|words| words.pick.is_some());
        if answer.is_none() {
            for (at, step) in active.iter().enumerate() {
                let left = deadline.saturating_sub(started.elapsed());
                // No time is left to ask it.
                if left.is_zero() {
                    trail.asked = step.by();
                    trail.late.push(step.by());
                    trail.passed.push(Answer {
                        by: step.by(),
                        model: step.model(),
                        why: Some(NoPick::Late),
                        ..Answer::default()
                    });
                    continue;
                }
                // A step with another after it gets half of what is left: a model that does not answer (a Mac
                // asleep, a Турбо away) leaves the next one time to. And never longer than the step says its model
                // is worth waiting for.
                let share = if at + 1 < active.len() { left / 2 } else { left };
                let given = step.cap_ms(question.kind).map_or(share, |cap| share.min(Duration::from_millis(cap)));
                let asked = Instant::now();
                let mut passed = match tokio::time::timeout(given, step.ask(question)).await {
                    Ok(Ok(mut found)) => {
                        found.by = step.by();
                        if stands(&found, question, step.threshold(question.kind, &lang)) {
                            trail.asked = step.by();
                            answer = Some(found);
                            break;
                        }
                        trail.unsure = Some(found.clone());
                        found.why = Some(NoPick::Unsure);
                        found
                    }
                    // Not asked: the step has no model, or the question is not its.
                    Ok(Err(Missed { why: None, .. })) => continue,
                    Ok(Err(Missed { why, model })) => Answer { model, why, ..Answer::default() },
                    Err(_) => {
                        trail.late.push(step.by());
                        step.late(question.kind);
                        Answer { model: step.model(), why: Some(NoPick::Late), ..Answer::default() }
                    }
                };
                passed.by = step.by();
                passed.ms = asked.elapsed().as_millis() as u64;
                trail.asked = step.by();
                trail.passed.push(passed);
            }
        }
        let mut answer = answer.unwrap_or_else(|| {
            // Nobody sure: the last step asked says whose the question was and why it has no pick.
            let last = trail.passed.last();
            Answer {
                pick: None,
                p: trail.unsure.take().map(|unsure| unsure.p).unwrap_or_default(),
                by: trail.asked,
                model: last.and_then(|last| last.model.clone()),
                why: last.and_then(|last| last.why),
                ..Answer::default()
            }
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
                journal.write_after(question, &lang, &answer, &trail.passed);
            }
        }
        answer
    }
}

/// A step in shadow: asked beside the cascade, its answer only written, as it is. `acted` says what would have been
/// of it: `failed` when its model gave nothing, `unread` for an answer that does not read, `late` past the deadline,
/// `unsure` short of its threshold, none when it would have stood. A step that was not asked writes nothing.
fn beside(step: Arc<dyn ModelStep>, question: Question, lang: String, deadline: Duration, journal: Arc<Journal>) {
    tokio::spawn(async move {
        let started = Instant::now();
        let told = tokio::time::timeout(Duration::from_millis(SHADOW_MS), step.ask(&question)).await;
        let elapsed = started.elapsed();
        let (mut answer, why) = match told {
            Ok(Ok(found)) => {
                let why = if elapsed > deadline {
                    Some(NoPick::Late)
                } else if !stands(&found, &question, step.threshold(question.kind, &lang)) {
                    Some(NoPick::Unsure)
                } else {
                    None
                };
                (found, why)
            }
            Ok(Err(Missed { why: None, .. })) => return,
            Ok(Err(Missed { why, model })) => (Answer { model, ..Answer::default() }, why),
            Err(_) => {
                step.late(question.kind);
                (Answer { model: step.model(), ..Answer::default() }, Some(NoPick::Late))
            }
        };
        answer.by = step.by();
        answer.ms = elapsed.as_millis() as u64;
        journal.write(&question, &lang, &answer, true, why.map(NoPick::as_str));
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
        /// What it has in place of an answer, when it has none.
        missed: std::sync::Mutex<Option<Missed>>,
        /// The longest it says it is worth waiting for, when it says so.
        cap: std::sync::Mutex<Option<u64>>,
        /// How often the cascade told it that it ran past its time.
        late: AtomicUsize,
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
            missed: std::sync::Mutex::new(None),
            cap: std::sync::Mutex::new(None),
            late: AtomicUsize::new(0),
        })
    }

    /// The name the fake's model goes by.
    const FAKE: &str = "lab/fake-1";

    #[async_trait]
    impl ModelStep for Fake {
        fn by(&self) -> By {
            self.by
        }

        fn mode(&self, kind: Kind) -> Mode {
            self.modes.iter().find(|(asked, _)| *asked == kind).map_or(Mode::Off, |(_, mode)| *mode)
        }

        fn model(&self) -> Option<String> {
            Some(FAKE.into())
        }

        async fn ask(&self, _question: &Question) -> Result<Answer, Missed> {
            if let Some(missed) = self.missed.lock().unwrap().clone() {
                return Err(missed);
            }
            self.asked.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
            Ok(Answer {
                pick: Some(self.pick.into()),
                p: vec![(self.pick.into(), self.p)],
                model: Some(FAKE.into()),
                ..Answer::default()
            })
        }

        fn threshold(&self, _kind: Kind, lang: &str) -> f32 {
            self.bar.lock().unwrap().unwrap_or_else(|| threshold(self.by, lang))
        }

        fn cap_ms(&self, _kind: Kind) -> Option<u64> {
            *self.cap.lock().unwrap()
        }

        fn late(&self, _kind: Kind) {
            self.late.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl Fake {
        fn asked(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }

        fn set_bar(&self, bar: Option<f32>) {
            *self.bar.lock().unwrap() = bar;
        }

        fn misses(&self, missed: Option<Missed>) {
            *self.missed.lock().unwrap() = missed;
        }

        fn set_cap(&self, cap: Option<u64>) {
            *self.cap.lock().unwrap() = cap;
        }

        fn told_late(&self) -> usize {
            self.late.load(Ordering::SeqCst)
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

    /// Stage 0 of docs/plans/sense-decision-models.md: a step that is on and passes the question on keeps a row of its
    /// own with its model and why — unsure, failed, an answer that does not read, late —, and the question's row names
    /// the model that answered. A step that was not asked keeps none.
    #[tokio::test]
    async fn a_step_that_passes_the_question_on_is_written_with_its_model_and_why() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let small = fake(By::Small, ON, "agent", 0.4, 5);
        let seat = fake(By::Model, ON, "self", 0.9, 5);
        let both = sense(vec![small.clone(), seat.clone()]).with_journal(journal.clone());
        let fate = |rows: &[crate::sense::journal::Row]| -> Vec<(bool, bool, Option<String>, Option<String>)> {
            rows.iter().map(|row| (row.shadow, row.passed_on, row.acted.clone(), row.pick.clone())).collect()
        };
        // Unsure: its own row beside, with what it leaned to; the seat's answer is the question's.
        let answer = both.ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.pick.as_deref(), answer.by, answer.model.as_deref()), (Some("self"), By::Model, Some(FAKE)));
        assert_eq!(answer.why, None, "a pick stood");
        let rows = journal.rows(Kind::Agent, 10);
        assert_eq!(
            fate(&rows),
            [(false, false, None, Some("self".into())), (true, true, Some("unsure".into()), Some("agent".into()))]
        );
        assert_eq!((rows[1].by.as_deref(), rows[1].model.as_deref()), (Some("small"), Some(FAKE)));
        assert_eq!(rows[0].model.as_deref(), Some(FAKE), "the question's row names who answered");
        // The model was not reached: `failed`, with the model the step named.
        small.misses(Some(Missed::failed(Some("lab/down".into()))));
        both.ask_async(&route("найди отель", "ru")).await;
        let rows = journal.rows(Kind::Agent, 2);
        assert_eq!(fate(&rows), [(false, false, None, Some("self".into())), (true, true, Some("failed".into()), None)]);
        assert_eq!(rows[1].model.as_deref(), Some("lab/down"));
        // An answer that does not read.
        small.misses(Some(Missed::unread(Some(FAKE.into()))));
        both.ask_async(&route("найди отель", "ru")).await;
        assert_eq!(journal.rows(Kind::Agent, 2)[1].acted.as_deref(), Some("unread"));
        // Not asked: no row of its own, and the seat answers as with no small step.
        small.misses(Some(Missed::not_asked()));
        let before = journal.count();
        let answer = both.ask_async(&route("найди отель", "ru")).await;
        assert_eq!((answer.by, journal.count()), (By::Model, before + 1));
        // Nobody answered: the question's row has no pick and says whose it was; the event says why.
        seat.misses(Some(Missed::failed(Some("lab/seat".into()))));
        small.misses(Some(Missed::failed(Some("lab/down".into()))));
        let answer = both.ask_async(&route("найди отель", "ru")).await;
        assert_eq!((answer.pick.clone(), answer.by, answer.why), (None, By::Model, Some(NoPick::Failed)));
        assert_eq!(answer.model.as_deref(), Some("lab/seat"));
        let rows = journal.rows(Kind::Agent, 3);
        assert_eq!(
            fate(&rows),
            [
                (false, false, None, None),
                (true, true, Some("failed".into()), None),
                (true, true, Some("failed".into()), None)
            ]
        );
        // What the policy did goes to the question's row, never to a step's.
        assert!(journal.acted(Kind::Agent, "batch-1", "none"));
        let rows = journal.rows(Kind::Agent, 3);
        assert_eq!((rows[0].acted.as_deref(), rows[1].acted.as_deref()), (Some("none"), Some("failed")));
    }

    /// A step past its time: its row is `late`, with the model the step asks now.
    #[tokio::test]
    async fn a_step_past_its_time_is_written_late_with_its_model() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let slow = fake(By::Model, ON, "agent", 0.9, 5_000);
        let asked = sense(vec![slow]).with_journal(journal.clone());
        let answer = asked.ask_async(&Question { deadline_ms: Some(60), ..route("найди билеты", "ru") }).await;
        assert_eq!((answer.pick.clone(), answer.why, answer.model.as_deref()), (None, Some(NoPick::Late), Some(FAKE)));
        let rows = journal.rows(Kind::Agent, 5);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[1].passed_on, rows[1].acted.as_deref(), rows[1].model.as_deref()),
            (true, Some("late"), Some(FAKE))
        );
    }

    /// Stage А9 of docs/plans/sense-decision-models.md: a step that says how long its model is worth waiting for is
    /// waited for no longer, the next step gets the rest of the deadline, and the step is told that it ran late.
    #[tokio::test]
    async fn a_step_is_waited_for_no_longer_than_it_says_and_is_told_when_it_ran_late() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let slow = fake(By::Small, ON, "agent", 0.95, 2_000);
        let seat = fake(By::Model, ON, "self", 0.9, 5);
        let both = sense(vec![slow.clone(), seat.clone()]).with_journal(journal.clone());
        // With no cap it has half of the deadline: the seat answers after a second and a half.
        slow.set_cap(Some(80));
        let started = Instant::now();
        let answer = both.ask_async(&Question { deadline_ms: Some(3_000), ..route("найди билеты", "ru") }).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("self"), By::Model));
        assert!(started.elapsed() < Duration::from_millis(900), "the cap, not half of 3 s: {:?}", started.elapsed());
        assert_eq!((slow.told_late(), seat.told_late()), (1, 0));
        let rows = journal.rows(Kind::Agent, 5);
        assert_eq!(
            (rows[1].passed_on, rows[1].acted.as_deref(), rows[1].by.as_deref()),
            (true, Some("late"), Some("small"))
        );
        // A cap longer than its share changes nothing: the share holds.
        slow.set_cap(Some(60_000));
        let started = Instant::now();
        let answer = both.ask_async(&Question { deadline_ms: Some(300), ..route("найди отель", "ru") }).await;
        assert_eq!((answer.pick.as_deref(), answer.by), (Some("self"), By::Model));
        assert!(started.elapsed() < Duration::from_millis(1_000), "{:?}", started.elapsed());
        assert_eq!(slow.told_late(), 2);
        // An answer in time is no lateness.
        let quick = fake(By::Small, ON, "agent", 0.95, 5);
        quick.set_cap(Some(400));
        let answer = sense(vec![quick.clone(), seat.clone()]).ask_async(&route("найди билеты", "ru")).await;
        assert_eq!((answer.by, quick.told_late()), (By::Small, 0));
    }

    /// Stage А6: three failures in a row send a model to rest, it is tried again when the rest is over, one more
    /// failure sends it back, and an answer clears the count.
    #[test]
    fn a_model_that_keeps_failing_rests_and_is_tried_again() {
        let rests = Rests::default();
        let start = Instant::now();
        let later = |ms: u64| start + Duration::from_millis(ms);
        assert!(!rests.resting("lab/jev", start));
        assert!(!rests.failed("lab/jev", start) && !rests.failed("lab/jev", later(10)));
        assert!(!rests.resting("lab/jev", later(20)), "two failures: still asked");
        assert!(rests.failed("lab/jev", later(30)), "the third one sends it to rest");
        assert!(rests.resting("lab/jev", later(40)) && rests.resting("lab/jev", later(30 + REST_MS - 1)));
        assert!(!rests.resting("lab/other", later(40)), "each model by its own name");
        // The rest is over: it is tried again, and one failure is enough to rest again.
        let after = later(30 + REST_MS);
        assert!(!rests.resting("lab/jev", after));
        assert!(rests.failed("lab/jev", after) && rests.resting("lab/jev", after + Duration::from_millis(5)));
        // An answer clears the count: three failures are needed anew.
        rests.answered("lab/jev");
        assert!(!rests.resting("lab/jev", after + Duration::from_millis(6)));
        assert!(!rests.failed("lab/jev", after) && !rests.failed("lab/jev", after));
        // Two failures, an answer, two failures: never three in a row.
        rests.answered("lab/jev");
        assert!(!rests.failed("lab/jev", after) && !rests.failed("lab/jev", after));
        assert!(!rests.resting("lab/jev", after));
    }

    /// In shadow: a model that failed is written `failed`, and a step that was not asked writes nothing.
    #[tokio::test]
    async fn a_step_in_shadow_tells_a_failure_from_a_pass() {
        let journal = Arc::new(Journal::new(Arc::new(Db::memory()), 100));
        let tried = fake(By::Small, &[(Kind::Agent, Mode::Shadow)], "agent", 0.95, 5);
        let tried_beside = sense(vec![tried.clone()]).with_journal(journal.clone());
        tried.misses(Some(Missed::failed(Some("lab/down".into()))));
        tried_beside.ask_async(&route("найди билеты", "ru")).await;
        let rows = written(&journal, Kind::Agent, 2).await;
        let shadow = rows.iter().find(|row| row.shadow).unwrap();
        assert_eq!(
            (shadow.acted.as_deref(), shadow.model.as_deref(), shadow.passed_on),
            (Some("failed"), Some("lab/down"), false)
        );
        tried.misses(Some(Missed::not_asked()));
        tried_beside.ask_async(&route("найди отель", "ru")).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(
            journal.rows(Kind::Agent, 10).iter().filter(|row| row.shadow).count(),
            1,
            "nothing of a step not asked"
        );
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
