//! The agent-first way (docs/plans/agent-first.md, stage 4), behind the switch `agent_first.on`: «Чутьё» decides
//! «сам или агенту» on each phrase, and the one hand-over gives tasks to the home's agent. It replaced
//! «Распределитель» (stage 5).
//!
//! - **Beside the face.** The face starts at once and prepares in silence; its first word and every tool call wait at
//!   the one gate (`gate`) until «Чутьё» answers, at most the cap (4 s). No answer by then counts as `self`.
//! - **The words step:** only an agent's name («агент, …», a card's name). It hands the task over at once.
//! - **The model step:** `Kind::Agent` asked through the cascade: the small model when one passed its check, then the
//!   seat. `agent` stands at p 0.85 or more (stage 0: every answer that sure was right); under it the phrase is the
//!   face's, and the face may still give it away.
//! - **The words it begins with** (docs/plans/chat-flow.md, section 1): the task's name and the first phrase come with
//!   the answer of a model that writes them. A decision model only picks, so for a new task the fast model is asked for
//!   both (`worded`): once, shortly, and while the phrase is still this one's. None in time: the plain words, and the
//!   task is named by its own.
//! - **The address** (stage 5 of docs/plans/agent-first-decisions.md): `agent` is a new task, or `to` an agent's work
//!   the device's picture shows — going, or ended lately —, which the phrase goes on with: its words go to that work
//!   (added, or a follow-up), never a new work with the old task. An answer without `to` is a new task. Where the
//!   words went is the course's `pick`.
//! - **Inside a task** (docs/plans/task-threads.md, section 4): the phrase was said in the talk of a task the person
//!   has open. The question carries that task (`inside`), the result the person points at (`about`), and the talk's
//!   lines; an agent's name and `agent` give its next run (`TalkLayer::go_on_in`). A new task begins only for a
//!   separate one asked for in words: the model copies those words out of the phrase, and they are looked for there
//!   (`asks_apart`). A small model whose check had no such phrases, or did not pass them, is not asked there.
//! - **On a regular task's page** (section 10 there) nothing is asked: its time and its words are the clock's, which the
//!   face sets, and the task itself is done when its time comes.
//! - **Rights.** Who may not give tasks to agents gets `self` or `think` only.
//! - **The background.** The inbox's Picker asks the same question for a batch that names nobody, with 10 s.
//! - **Tuned from the record** (stage 7 of docs/plans/agent-first-decisions.md): with «Чутьё учится» on, the bar of
//!   `agent` is the one the night tuned (sleep/sense_lessons.rs), read at each question, and the question carries this
//!   home's corrected phrases as `examples` — only those applied, about 600 characters in all. The seat reads them as a
//!   part of its instructions that wins over the rules (dialog/sense_models.rs, `CORRECTIONS`), not in the context.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use futures::future::BoxFuture;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::core::identity::Principal;
use crate::core::origin::Origin;
use crate::inbox::keys;
use crate::inbox::worker::{Pick, Picker, Turn, THINKING};
use crate::sense::models::Rests;
use crate::sense::{Answer, By, Kind, Question, Sense};
use crate::talk::address;
use crate::talk::handover::{self, Why};
use crate::talk::thinking::People;
use crate::talk::{Beside, TalkLayer};
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;

/// How long the face waits for «Чутьё» on a live phrase, by voice or typed: a safety, not a rule (decision 13).
pub const CAP_MS: u64 = 4_000;
/// How long a background batch waits for it.
pub const BACKGROUND_MS: u64 = 10_000;
/// `agent` stands from this sureness up (stage 0), unless the night tuned it (`agent_sure`).
pub const AGENT_SURE: f32 = 0.85;
/// A little more than the cap, for the answer to land.
const SETTLE_MS: u64 = 300;
/// How long a task's beginning waits for its words, when the model that decided wrote none.
const WORDS_MS: u64 = 1_500;
/// The words' own name among what rests after failing three times in a row (`Rests`).
const WORDS: &str = "words";
/// A verdict stays the phrase's this long: the turn's gates read it.
const KEPT_MS: u64 = 120_000;
/// The context's key of the task the phrase was said in.
pub const INSIDE: &str = "inside";
/// The question's field with the result the phrase points at, and the place in it (section 9).
pub const ABOUT: &str = "about";
/// The key of the files and results its talk was about lately (talk/subject.rs), by their names in words: whether the
/// task is done with them goes back as `with`.
pub const WITH: &str = "with";

/// A phrase or a batch to decide on.
#[derive(Debug, Clone)]
pub struct Task {
    pub text: String,
    /// Who it is from: their rights decide whether it may go to an agent.
    pub origin: Origin,
    /// The person's id, when one is known.
    pub person: Option<String>,
    pub lang: Option<String>,
    /// The live lane: the person waits.
    pub live: bool,
    /// A timer's run: it named its executor when it was set.
    pub timer: bool,
    /// Said to a speaker (a station, a box): no screen.
    pub speaker: bool,
    /// When it came, ms.
    pub at: u64,
    /// The live phrase's turn: one phrase, one act — a hand-over claims it (`TalkLayer::claim`). None for a batch.
    pub turn: Option<String>,
    /// The phrase's answer was given up («Стоп» of the chat, the stream closed): a written one then begins nothing.
    pub given_up: CancellationToken,
}

impl Task {
    /// A phrase in the live lane, as the talk layer takes it.
    pub fn of_phrase(phrase: &crate::door::Phrase, principal: &Principal, given_up: CancellationToken) -> Task {
        Task {
            text: phrase.text.trim().to_string(),
            origin: crate::talk::thinking::turn_of(phrase).origin.of(principal),
            person: phrase.who.person.clone().filter(|person| !person.is_empty()),
            lang: Some(crate::talk::thinking::language_of(phrase)),
            live: true,
            timer: false,
            speaker: matches!(phrase.place.kind, crate::door::Kind::Station | crate::door::Kind::Box),
            at: now_ms(),
            turn: Some(phrase.turn.clone()),
            given_up,
        }
    }
}

/// What «Чутьё» decided on a phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// The face answers on the fast model.
    Free,
    /// The face answers on the smart model.
    Think,
    /// The home's agent took it as this work; its line is the answer.
    Handed { work: String, said: String },
}

/// Who writes the words a task begins with, when the model that decided wrote none: `title`, the task's name, and
/// `says`, the first phrase. None: there are none.
pub type Words = Arc<dyn Fn(Question) -> BoxFuture<'static, Option<Value>> + Send + Sync>;

pub struct AgentFirst {
    me: Weak<AgentFirst>,
    sense: Arc<Sense>,
    talk: Weak<TalkLayer>,
    people: People,
    // Each of these is kept by the phrase's lane (`Origin::lane`): a written phrase's own turn, a spoken one's device.
    /// A lane whose last phrase is being decided on, and since when.
    deciding: Mutex<HashMap<String, u64>>,
    /// What was decided on a lane's last phrase, and when.
    verdicts: Mutex<HashMap<String, (Verdict, u64)>>,
    /// A lane whose gate stopped waiting at the cap: a later answer is only written down.
    late: Mutex<HashMap<String, u64>>,
    /// Each lane's last phrase by its number, and when it came: a question's answer counts only for the phrase it was
    /// asked on.
    phrases: Mutex<HashMap<String, (u64, u64)>>,
    count: AtomicU64,
    settled: tokio::sync::Notify,
    words: OnceLock<Words>,
    /// The words that keep coming late, or not at all, are not waited for a while: a small model at home that is busy
    /// with the face's own round.
    rests: Rests,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AgentFirst {
    pub fn new(sense: &Arc<Sense>, talk: &Arc<TalkLayer>, people: People) -> Arc<AgentFirst> {
        Arc::new_cyclic(|me| AgentFirst {
            me: me.clone(),
            sense: sense.clone(),
            talk: Arc::downgrade(talk),
            people,
            deciding: Mutex::new(HashMap::new()),
            verdicts: Mutex::new(HashMap::new()),
            phrases: Mutex::new(HashMap::new()),
            late: Mutex::new(HashMap::new()),
            count: AtomicU64::new(0),
            settled: tokio::sync::Notify::new(),
            words: OnceLock::new(),
            rests: Rests::default(),
        })
    }

    /// Who writes the words a task begins with, when the model that decided wrote none.
    pub fn set_words(&self, words: Words) {
        let _ = self.words.set(words);
    }

    /// Beside the face on a live phrase: «Чутьё» is asked at once, and the gate waits for its answer.
    pub fn beside(&self, task: Task, thread: Option<String>) {
        let (device, lane) = (task.origin.device.clone(), task.origin.lane().to_string());
        let phrase = self.next_phrase(&lane);
        let Some(talk) = self.talk.upgrade() else { return };
        // «Ответить быстро» gave the phrase back: the face answers it, with no question.
        let quick = talk.given_back(&task.text);
        let given = quick.is_some();
        talk.answer_quickly(&lane, quick);
        if given {
            tracing::info!(target: "first", "{device}: the phrase was given back, the face answers");
            self.settle(&lane);
            return;
        }
        if task.text.trim().is_empty() || task.origin.timed.is_some() {
            self.settle(&lane);
            return;
        }
        lock(&self.deciding).insert(lane.clone(), now_ms());
        let Some(me) = self.me.upgrade() else { return };
        tokio::spawn(async move {
            let verdict = me.decide(&talk, &task, thread, CAP_MS, phrase).await;
            // A later phrase came meanwhile: this answer is not its.
            if !me.is_last(&lane, phrase) {
                tracing::info!(target: "first", "{device}: «Чутьё» answered a phrase that is not the last one");
                return;
            }
            lock(&me.verdicts).insert(lane.clone(), (verdict, now_ms()));
            me.settle(&lane);
        });
    }

    /// A phrase «Чутьё» does not look at (a window's, a tap, an answer to our question): its gates find nothing of the
    /// phrase before, and the face answers it.
    pub fn skip(&self, origin: &Origin) {
        self.next_phrase(origin.lane());
        if let Some(talk) = self.talk.upgrade() {
            talk.answer_quickly(origin.lane(), None);
        }
        self.settle(origin.lane());
    }

    /// The lane's next phrase: what was decided on the one before is dropped. Written phrases of long ago go too.
    fn next_phrase(&self, lane: &str) -> u64 {
        let now = now_ms();
        let fresh = |at: u64| now.saturating_sub(at) < KEPT_MS;
        lock(&self.verdicts).retain(|of, (_, at)| of != lane && fresh(*at));
        lock(&self.late).retain(|of, at| of != lane && fresh(*at));
        let phrase = self.count.fetch_add(1, Ordering::Relaxed) + 1;
        let mut phrases = lock(&self.phrases);
        phrases.retain(|_, (_, at)| fresh(*at));
        phrases.insert(lane.to_string(), (phrase, now));
        phrase
    }

    /// No later phrase came on the lane.
    fn is_last(&self, lane: &str, phrase: u64) -> bool {
        lock(&self.phrases).get(lane).is_some_and(|(last, _)| *last == phrase)
    }

    fn settle(&self, lane: &str) {
        lock(&self.deciding).remove(lane);
        self.settled.notify_waiters();
    }

    /// What was decided on the lane's last phrase, waited for while it is decided: at most the cap and a little.
    /// Every gate waits the same: the first word, what begins a thing, a timer, any tool.
    pub async fn gate(&self, lane: &str) -> Beside {
        let waited = lock(&self.deciding).contains_key(lane).then(now_ms);
        loop {
            let settled = self.settled.notified();
            tokio::pin!(settled);
            settled.as_mut().enable();
            let Some(since) = lock(&self.deciding).get(lane).copied() else { break };
            let left = (since + CAP_MS + SETTLE_MS).saturating_sub(now_ms());
            if left == 0 || tokio::time::timeout(Duration::from_millis(left), settled).await.is_err() {
                tracing::info!(target: "first", "{lane}: no answer of «Чутьё» by the cap, the face goes on");
                lock(&self.late).insert(lane.to_string(), now_ms());
                break;
            }
        }
        if let Some(from) = waited {
            tracing::debug!(target: "first", "{lane}: waited {} ms for «Чутьё»", now_ms().saturating_sub(from));
        }
        match lock(&self.verdicts).get(lane).filter(|(_, at)| now_ms().saturating_sub(*at) < KEPT_MS) {
            Some((Verdict::Think, _)) => Beside::Think,
            Some((Verdict::Handed { work, said }, _)) => Beside::Handed { work: work.clone(), said: said.clone() },
            _ => Beside::Free,
        }
    }

    /// The question, and what its answer does: a name hands over at once; `agent` sure enough hands over; `think`
    /// gives the smart model; anything else is the face's. `phrase`: the device's phrase it is asked on — an answer
    /// that comes after the cap, or after a later phrase, is only written down.
    async fn decide(
        &self,
        talk: &TalkLayer,
        task: &Task,
        thread: Option<String>,
        deadline: u64,
        phrase: u64,
    ) -> Verdict {
        let began = tokio::time::Instant::now();
        let id = format!("a-{}", random_hex(6));
        let device = task.origin.device.clone();
        let lane = task.origin.lane();
        let origin = task.origin.clone().in_thread(thread.clone());
        let may = talk.may_give_anywhere(&task.origin);
        let mut question = self.bare(talk, task);
        question.deadline_ms = Some(deadline);
        question.about = Some(id.clone());
        // One phrase, one act (М1, fix 14 of the recheck of 21.12): a hand-over claims the phrase's turn; one acted on
        // by «Чутьё»'s act already (a work held, resumed, «какую?» asked) is not handed over too.
        let claims = || {
            let claimed = task.turn.as_deref().is_none_or(|turn| talk.claim(lane, turn, "agent"));
            if !claimed {
                talk.picked(&origin, &task.text, address::Pick::nowhere("sense", "acted"));
            }
            claimed
        };
        // A program turned off in «Программы с ИИ» is asked: the turn says so itself (talk/turned_off.rs), and nobody
        // takes the task before the person's answer.
        if may && asks_off(talk, &task.text) {
            return Verdict::Free;
        }
        // The words step: an agent's name.
        if may {
            if let Some(named) = talk.systems().and_then(|executor| executor.named_agent(&task.text)) {
                if !claims() {
                    return Verdict::Free;
                }
                self.write_words(&question);
                let given = Given { title: None, says: None, named: named.as_deref(), why: Why::Named, id: &id };
                if let Some(inside) = origin.task.as_deref() {
                    return self.go_on(talk, &origin, inside, &task.text, given, None).await;
                }
                let verdict = self.hand(talk, origin.clone(), &task.text, given);
                return picked_new(talk, &origin, &task.text, verdict, address::Pick::new_task("rules", None));
            }
        }
        // One picture for a phrase (stage Б1 of docs/plans/sense-decision-models.md): the question planned at the
        // door for this phrase is asked as it was made there, so its answer comes with the reading's.
        let planned = task.live.then(|| talk.readings().planned(lane, Kind::Agent, &question.text)).flatten();
        question.state.data = match planned.filter(|planned| planned.options == question.options) {
            Some(planned) => planned.state.data,
            None => self.context(talk, task, thread.as_deref(), None),
        };
        // Nothing «Чутьё» said of an earlier phrase stands for this one.
        talk.judged(lane, &task.text, None);
        let mut answer = self.sense.ask_async(&question).await;
        let journal = self.sense.journal();
        // A later phrase clears the late mark of this one: its number tells it is past too. A written one is past once
        // the person gave its answer up: said again in other words, it would begin the same task twice.
        let past = || {
            let given_up = lane != device && task.given_up.is_cancelled();
            !self.is_last(lane, phrase) || given_up || lock(&self.late).contains_key(lane)
        };
        let gives = answer.pick.as_deref() == Some("agent") && answer.sureness().unwrap_or(0.0) >= agent_sure(talk);
        if may && gives && !past() {
            let left = deadline.saturating_sub(began.elapsed().as_millis() as u64);
            answer = self.worded(answer, &question, &origin, &task.text, left).await;
        }
        if past() {
            tracing::info!(target: "first", "{device}: «Чутьё» answered after the cap or a later phrase, only written");
            if let Some(journal) = journal {
                journal.acted(Kind::Agent, &id, "late");
            }
            return Verdict::Free;
        }
        let sure = answer.sureness().unwrap_or(0.0);
        tracing::info!(
            target: "first",
            "{device}: «Чутьё» {} by {} at p {sure:.2} in {} ms",
            answer.pick.as_deref().unwrap_or("none"),
            answer.by.as_str(),
            answer.ms
        );
        let verdict = match answer.pick.as_deref() {
            Some("agent") if may && sure >= agent_sure(talk) && !claims() => {
                if let Some(journal) = &journal {
                    journal.acted(Kind::Agent, &id, "acted");
                }
                return Verdict::Free;
            }
            Some("agent") if may && sure >= agent_sure(talk) => {
                let (title, says) = (title_of(&answer), detail_of(&answer, "says"));
                // The task is done with what the talk is about: it goes with the phrase.
                if answer.detail.as_ref().and_then(|detail| detail.get(WITH)) == Some(&json!(true)) {
                    talk.about_goes_with(&origin);
                }
                let given =
                    Given { title: title.as_deref(), says: says.as_deref(), named: None, why: Why::Sense, id: &id };
                let to = address_in(&answer, &origin, &task.text);
                // Said inside a task: more work is that task's, unless a separate one is asked for or another task's
                // work is named.
                let own = |to: &str| talk.task_labelled(to).is_some_and(|its| origin.task.as_ref() == Some(&its));
                if let Some(inside) = origin.task.as_deref() {
                    if match &to {
                        To::Unsaid => true,
                        To::New => false,
                        To::Work(to) => own(to),
                    } {
                        return self.go_on(talk, &origin, inside, &task.text, given, Some(sure)).await;
                    }
                }
                // `to` a work the phrase goes on with: its words go there, not to a new work with the old task.
                if let To::Work(to) = to {
                    match talk.go_on_with(origin.clone(), &task.text, &to, says.as_deref()).await {
                        Some(Ok((said, work))) => {
                            if let Some(journal) = &journal {
                                journal.acted(Kind::Agent, &id, "continued");
                            }
                            talk.picked(
                                &origin,
                                &task.text,
                                address::Pick::work("sense", &work).sure(sure).why("continues"),
                            );
                            return Verdict::Handed { work, said };
                        }
                        Some(Err(refusal)) => {
                            tracing::info!(target: "first", "{device}: the words for {to} were refused: {refusal:?}; the face answers");
                            if let Some(journal) = &journal {
                                journal.acted(Kind::Agent, &id, "refused");
                            }
                            return Verdict::Free;
                        }
                        None => {
                            tracing::info!(target: "first", "{device}: «Чутьё» named {to}, no agent's work of the picture: a new task")
                        }
                    }
                }
                let verdict = self.hand(talk, origin.clone(), &task.text, given);
                return picked_new(talk, &origin, &task.text, verdict, address::Pick::new_task("sense", Some(sure)));
            }
            // `self` and `think`: the face's, and its picture says so, with the home's corrections «Чутьё» read — the
            // face gives it away only for what its tools cannot do (the re-check of 11.12, N43: a phrase like one the
            // home corrected to «отвечать самой», judged `self` at p 0.99, the face handed to the agent on its own).
            Some(pick @ ("self" | "think")) => {
                if may {
                    let lean = handover::Lean::Face { corrections: corrections_to_self(&question) };
                    talk.judged(lane, &task.text, Some((sure, lean)));
                }
                if pick == "think" {
                    Verdict::Think
                } else {
                    Verdict::Free
                }
            }
            // `agent` under the bar: the face keeps the phrase, and its picture says «Чутьё» leaned to the agent — after
            // a tool that failed it may still hand it over (the hand check of 11.12, finding 13).
            Some("agent") if may => {
                talk.judged(lane, &task.text, Some((sure, handover::Lean::Agent { bar: agent_sure(talk) })));
                Verdict::Free
            }
            _ => Verdict::Free,
        };
        if let Some(journal) = journal {
            let acted = match (&verdict, answer.pick.as_deref()) {
                (Verdict::Think, _) => "think",
                (_, Some("agent")) => "unsure",
                (_, None) => "none",
                _ => "self",
            };
            journal.acted(Kind::Agent, &id, acted);
        }
        verdict
    }

    /// The answer with the words a new task begins with, its name and the first phrase, as if the model that decided had
    /// written them (docs/plans/sense-decision-models.md, «The words a task begins with»). It is given back as it is
    /// when the seat answered, which is the fast model and had its say; when it has the words; and when the phrase goes
    /// to a work there is, whose words are its own. `left`: what the gate has left of its wait.
    async fn worded(&self, answer: Answer, question: &Question, origin: &Origin, text: &str, left: u64) -> Answer {
        let has = answer.by == By::Model || detail_of(&answer, "says").is_some();
        if has || matches!(address_in(&answer, origin, text), To::Work(_)) {
            return answer;
        }
        let wait = WORDS_MS.min(left.saturating_sub(SETTLE_MS));
        let words = self.words.get().filter(|_| wait > 0 && !self.rests.resting(WORDS, std::time::Instant::now()));
        let Some(words) = words else { return answer };
        let written = tokio::time::timeout(Duration::from_millis(wait), words(question.clone())).await;
        let Ok(Some(written)) = written else {
            let rests = self.rests.failed(WORDS, std::time::Instant::now());
            tracing::info!(target: "first", "no words for the task's beginning within {wait} ms, resting: {rests}");
            return answer;
        };
        self.rests.answered(WORDS);
        let mut detail = answer.detail.clone().filter(Value::is_object).unwrap_or_else(|| json!({}));
        for key in ["title", "says"] {
            if let Some(words) = written.get(key).and_then(Value::as_str) {
                detail[key] = json!(words);
            }
        }
        if written.get(WITH) == Some(&json!(true)) {
            detail[WITH] = json!(true);
        }
        Answer { detail: Some(detail), ..answer }
    }

    /// The question of a phrase with no state yet: its words, its language, its device, and what may be picked.
    fn bare(&self, talk: &TalkLayer, task: &Task) -> Question {
        let mut question = Question::new(Kind::Agent, &crate::inbox::cut(&task.text, 1000));
        question.lang = task.lang.clone();
        question.device = Some(task.origin.device.clone());
        if !talk.may_give_anywhere(&task.origin) {
            question.options = vec!["self".into(), "think".into()];
        }
        question
    }

    /// The question a live phrase will be asked beside its turn, made at the door for a reading (stage Б2 of
    /// docs/plans/sense-decision-models.md) from the picture of the moment: `decide` takes it as it stands here.
    /// `cut`: whether the phrase cut the answer before it. None: the phrase is not asked — given back by «Ответить
    /// быстро», with no words, a timer's, or an agent is named by its words.
    pub fn planned(&self, task: &Task, picture: &crate::talk::reading::Picture, cut: bool) -> Option<Question> {
        let talk = self.talk.upgrade()?;
        if task.text.trim().is_empty() || task.origin.timed.is_some() || talk.is_given_back(&task.text) {
            return None;
        }
        let mut question = self.bare(&talk, task);
        let named = question.options.is_empty()
            && talk.systems().and_then(|executor| executor.named_agent(&task.text)).is_some();
        if named || asks_off(&talk, &task.text) {
            return None;
        }
        question.state.data = self.context_of(&talk, task, picture, Some(cut));
        Some(question)
    }

    /// What a reading planned at the door has of a live phrase (stage Б1, Б2): the picture of the moment it is said
    /// in, and its question of «сам или агенту» when its turn will ask one (`asked`). `thread`: the chat its lines are
    /// read from; `cut`: whether it cut the answer before it.
    pub fn at_door(
        &self,
        task: &Task,
        thread: Option<&str>,
        asked: bool,
        cut: bool,
    ) -> Option<(crate::talk::reading::Picture, Option<Question>)> {
        let talk = self.talk.upgrade()?;
        let picture = talk.picture(&task.origin, thread, task.speaker);
        let question = asked.then(|| self.planned(task, &picture, cut)).flatten();
        Some((picture, question))
    }

    /// More work on the task the phrase was said in: the words go to its run or begin its next one
    /// (`TalkLayer::go_on_in`). Refused: the face answers. `sure`: «Чутьё»'s, none for an agent named.
    async fn go_on(
        &self,
        talk: &TalkLayer,
        origin: &Origin,
        task: &str,
        text: &str,
        given: Given<'_>,
        sure: Option<f32>,
    ) -> Verdict {
        let Given { title, says, named, why, id } = given;
        let acted = |what: &str| {
            if let Some(journal) = self.sense.journal() {
                journal.acted(Kind::Agent, id, what);
            }
        };
        // A session's own talk, and no way to the session: said so at once, handed to nobody.
        if let Some((session, why)) = talk.unheard_in(task, named) {
            tracing::info!(target: "first", "{}: words for a session its system only watches: said so", session.id);
            acted("refused");
            talk.picked(origin, text, address::Pick::nowhere("sense", "no_words"));
            return Verdict::Handed { work: session.id, said: why };
        }
        let more = address::More { title, says, named, about: Some(id.to_string()), ..address::More::by(why) };
        match talk.go_on_in(origin.clone(), task, text, more).await {
            Ok(handed) => {
                acted(if handed.away { "handed_away" } else { "continued" });
                let by = if why == Why::Named { "rules" } else { "sense" };
                let pick = match handed.began {
                    true => address::Pick::new_task(by, sure).began(&handed.work.id),
                    false => match sure {
                        Some(sure) => address::Pick::work(by, &handed.work.id).sure(sure),
                        None => address::Pick::work(by, &handed.work.id),
                    },
                };
                talk.picked(origin, text, pick.why("continues"));
                Verdict::Handed { work: handed.work.id, said: handed.said }
            }
            Err(refusal) => {
                tracing::info!(target: "first", "more work on the task {task} was refused: {refusal:?}; the face answers");
                acted("refused");
                Verdict::Free
            }
        }
    }

    /// The hand-over, and the journal's `acted`. Refused (no rights, no agent): the face answers.
    fn hand(&self, talk: &TalkLayer, origin: Origin, text: &str, given: Given<'_>) -> Verdict {
        let Given { title, says, named, why, id } = given;
        let acted = |what: &str| {
            if let Some(journal) = self.sense.journal() {
                journal.acted(Kind::Agent, id, what);
            }
        };
        let more = address::More { title, says, named, about: Some(id.to_string()), ..address::More::by(why) };
        match talk.give(origin, text, more) {
            Ok(handed) => {
                acted(if handed.away { "handed_away" } else { "handed" });
                Verdict::Handed { work: handed.work.id, said: handed.said }
            }
            Err(refusal) => {
                tracing::info!(target: "first", "the hand-over was refused: {refusal:?}; the face answers");
                acted("refused");
                Verdict::Free
            }
        }
    }

    /// The words step's own row in the journal: a name decides with no model.
    fn write_words(&self, question: &Question) {
        if let Some(journal) = self.sense.journal() {
            let answer = Answer {
                pick: Some("agent".into()),
                p: vec![("agent".into(), 1.0)],
                by: By::Words,
                ..Answer::default()
            };
            journal.write(question, &question.language(), &answer, false, None);
        }
    }

    /// What the model sees beside the phrase (§2): the talk's last lines, the device, the home's agent, and the
    /// device's picture (talk/recent.rs, decision 2 of docs/plans/agent-first-decisions.md) — the works going on with
    /// their last steps, what was said there lately with its items, the question open, the last phrases and what they
    /// began, what the device cannot do — in place of the titles of the agent's works.
    /// `cut`: whether the phrase cut the answer before it, when the caller knows it before the phrase is marked (a
    /// reading planned at the door); None — as the phrase's mark says.
    fn context(&self, talk: &TalkLayer, task: &Task, thread: Option<&str>, cut: Option<bool>) -> Value {
        self.context_of(talk, task, &talk.picture(&task.origin, thread, task.speaker), cut)
    }

    /// The same from a picture of the moment made already (talk/reading.rs).
    fn context_of(
        &self,
        talk: &TalkLayer,
        task: &Task,
        picture: &crate::talk::reading::Picture,
        cut: Option<bool>,
    ) -> Value {
        let inside = task.origin.task.as_deref();
        let mut context = picture.context();
        if let Some(inside) = inside.and_then(|inside| talk.inside(inside)) {
            context[INSIDE] = inside;
        }
        if let Some(thing) = task.origin.about.as_ref().and_then(|about| about.words.as_deref()) {
            context[ABOUT] = json!(thing);
        }
        let with = talk.about_now(&talk.talk_of(&task.origin));
        if !with.is_empty() {
            context[WITH] = json!(with.iter().map(crate::talk::subject::Thing::words).collect::<Vec<_>>());
        }
        // Said over the answer and cut it (stage 5): it answers nothing said before it.
        let cut = cut.unwrap_or_else(|| talk.asked.mark_of(&task.origin.device, &task.text).cut);
        if task.live && cut {
            context["cut"] = json!(true);
        }
        // This home's phrases the person corrected (stage 7): only those «Чутьё учится» applied, the newest first.
        let examples = talk.settings().map(|settings| crate::sleep::sense_lessons::sense_examples(settings));
        if let Some(examples) = examples.filter(|examples| !examples.is_empty()) {
            context["examples"] = json!(examples);
        }
        context
    }

    /// A batch of the background that names nobody, as a task: the merged words, from its person.
    fn task_of(&self, turn: &Turn) -> Option<Task> {
        let text = turn.merged();
        if text.trim().is_empty() {
            return None;
        }
        let person = crate::talk::background::person_of(&turn.root).map(str::to_string);
        let principal = (self.people)(person.as_deref());
        let thread = keys::thread_of(&turn.key).map(str::to_string);
        let origin = Origin::computer(crate::core::origin::Activator::Text).in_thread(thread).of(&principal);
        Some(Task {
            text,
            origin,
            person,
            lang: None,
            live: false,
            timer: turn.events.iter().all(|event| event.kind == crate::inbox::EventKind::Timer),
            speaker: false,
            at: now_ms(),
            turn: None,
            given_up: CancellationToken::new(),
        })
    }
}

/// The phrase asks a program turned off in «Программы с ИИ» to do something.
fn asks_off(talk: &TalkLayer, phrase: &str) -> bool {
    talk.systems().is_some_and(|systems| systems.off_asked(phrase).is_some())
}

/// This home's corrections «Чутьё» was given that answer `self` (`context`'s `examples`): the phrases, as said.
fn corrections_to_self(question: &Question) -> Vec<String> {
    let examples = question.state.data.get("examples").and_then(Value::as_array);
    examples
        .into_iter()
        .flatten()
        .filter(|example| example.get("right").and_then(Value::as_str) == Some("self"))
        .filter_map(|example| example.get("said").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

fn thinking() -> Pick {
    Pick::Executor { id: THINKING.to_string(), how: None }
}

/// Where «Чутьё»'s `agent` sends the phrase (stage 5).
enum To {
    /// No `to`: a new task in the chat, this same task inside one.
    Unsaid,
    /// `new`: a new task, a separate one.
    New,
    /// The work the phrase goes on with, by its label.
    Work(String),
}

/// The same for a phrase said inside a task: a new one only with the words that ask for it.
fn address_in(answer: &Answer, origin: &Origin, text: &str) -> To {
    match address_of(answer) {
        to if origin.task.is_none() => to,
        _ if asks_apart(answer, text) => To::New,
        To::New => To::Unsaid,
        to => to,
    }
}

/// Whether a phrase said inside a task asks for a separate one (docs/plans/task-threads.md, section 4): the words that
/// ask for it, copied by the model (`apart`), stand in the phrase. Words that are not there ask for nothing.
pub fn asks_apart(answer: &Answer, text: &str) -> bool {
    let copied = answer.detail.as_ref().and_then(|detail| detail.get("apart")).and_then(Value::as_str);
    let copied = copied.map(crate::memory::text::normalize).filter(|copied| !copied.is_empty());
    copied.is_some_and(|copied| crate::memory::text::normalize(text).contains(&copied))
}

fn address_of(answer: &Answer) -> To {
    let to = answer.detail.as_ref().and_then(|detail| detail.get("to")).and_then(Value::as_str).unwrap_or_default();
    match to.trim().trim_matches(['[', ']', '«', '»']).trim() {
        "" => To::Unsaid,
        to if to.eq_ignore_ascii_case("new") => To::New,
        to => To::Work(to.to_string()),
    }
}

/// A task given to an agent: how, and the journal's id of the answer it came of.
#[derive(Clone, Copy)]
struct Given<'a> {
    title: Option<&'a str>,
    /// The first phrase for the person, in the model's words (docs/plans/chat-flow.md, section 1).
    says: Option<&'a str>,
    named: Option<&'a str>,
    why: Why,
    id: &'a str,
}

/// `title` of «Чутьё»'s `agent` for a new task: the work's name, the model's own words in the person's language (the
/// hand check of 11.12, V2 and R2), as the face's `work_start` gives one. None: the work is named by its words.
fn title_of(answer: &Answer) -> Option<String> {
    detail_of(answer, "title")
}

fn detail_of(answer: &Answer, key: &str) -> Option<String> {
    let words = answer.detail.as_ref()?.get(key)?.as_str()?.trim();
    (!words.is_empty()).then(|| words.to_string())
}

/// A hand-over to a new work is the course's `pick` (stage 5), with the work it began (stage 7): by the rules when
/// the agent was named, else by «Чутьё»; a refused one is the face's.
fn picked_new(talk: &TalkLayer, origin: &Origin, text: &str, verdict: Verdict, pick: address::Pick) -> Verdict {
    if let Verdict::Handed { work, .. } = &verdict {
        talk.picked(origin, text, pick.began(work));
    }
    verdict
}

/// `agent` stands from this sureness up: the night's tuned bar while «Чутьё учится» is on and one is applied, else
/// `AGENT_SURE`. Read at each question, so a rollback or a removal holds from the next one.
fn agent_sure(talk: &TalkLayer) -> f32 {
    talk.settings().map_or(AGENT_SURE, |settings| crate::sleep::sense_lessons::agent_sure(settings))
}

/// The inbox's Picker on the agent-first way: `agent` gives the batch to the home's agent, anything else to Thinking.
#[async_trait]
impl Picker for AgentFirst {
    async fn pick(&self, turn: &Turn) -> Pick {
        let (Some(talk), Some(task)) = (self.talk.upgrade(), self.task_of(turn)) else { return thinking() };
        if !talk.may_give_anywhere(&task.origin) {
            return thinking();
        }
        let home = talk.systems().and_then(|executor| executor.home_agent().agent);
        let Some(home) = home else { return thinking() };
        let named = talk.systems().and_then(|executor| executor.named_agent(&task.text));
        if let Some(named) = named {
            return Pick::Executor { id: named.unwrap_or(home.id), how: None };
        }
        // A watch's run is the home's own clock, never a long task: no question and no agent's work on every fire
        // (the old Picker's rule; a plain timer's task still goes to the agent, hand check 17).
        let watch = |event: &crate::inbox::Event| {
            event.kind == crate::inbox::EventKind::Timer
                && event.body.get("kind").and_then(serde_json::Value::as_str) == Some("watch")
        };
        if task.timer && turn.events.iter().any(watch) {
            return thinking();
        }
        let mut question = Question::new(Kind::Agent, &crate::inbox::cut(&task.text, 1000));
        question.deadline_ms = Some(BACKGROUND_MS);
        question.about = Some(format!("a-{}", random_hex(6)));
        question.state.data = self.context(&talk, &task, keys::thread_of(&turn.key), None);
        let answer = self.sense.ask_async(&question).await;
        match answer.pick.as_deref() {
            Some("agent") if answer.sureness().unwrap_or(0.0) >= agent_sure(&talk) => {
                if let (Some(journal), Some(about)) = (self.sense.journal(), &question.about) {
                    journal.acted(Kind::Agent, about, "background");
                }
                Pick::Executor { id: home.id, how: None }
            }
            _ => thinking(),
        }
    }
}

/// The small model's check for `agent` (decision 14) in the home's language, written to the course (`sense.check`).
/// None: no small model is set.
pub async fn check_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
) -> Option<crate::dialog::sense_models::Checked> {
    check_small_and_write(dialog, settings, db, Kind::Agent).await
}

/// The small model's check for `act` (docs/plans/continuous-talk-b9.md, step 2) in the home's language, written to the
/// course (`sense.check`, with `kind`). None: no small model is set.
pub async fn check_act_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
) -> Option<crate::dialog::sense_models::Checked> {
    check_small_and_write(dialog, settings, db, Kind::Act).await
}

/// The small model's check of a kind in the home's language, written to the course (`sense.check`, with its `kind`,
/// and `decides` for a decision model's). None: no small model is set, or it has no check of the kind.
pub async fn check_small_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
    kind: Kind,
) -> Option<crate::dialog::sense_models::Checked> {
    let lang = crate::dialog::sense_models::home_lang();
    let checked = crate::dialog::sense_models::check_small_kind(dialog, settings, kind, &lang).await?;
    write_check(db, &checked, kind, None);
    Some(checked)
}

/// A decision model's check of a kind asked in a reading (stage Б6 of docs/plans/sense-decision-models.md) in the
/// home's language, written to the course (`sense.check`, with its `kind`, `decides` and `layout`: `reading`). None:
/// no decision model is set, or a kind it does not take.
pub async fn check_reading_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
    kind: Kind,
) -> Option<crate::dialog::sense_models::Checked> {
    let lang = crate::dialog::sense_models::home_lang();
    let checked = crate::dialog::sense_models::check_small_reading(dialog, settings, kind, &lang).await?;
    write_check(db, &checked, kind, Some("reading"));
    Some(checked)
}

/// A check of the small step's model written to the course (`sense.check`): its numbers, its kind, `decides` for a
/// decision model's, and `layout` when it was not asked alone.
fn write_check(
    db: Option<&Arc<crate::storage::db::Db>>,
    checked: &crate::dialog::sense_models::Checked,
    kind: Kind,
    layout: Option<&str>,
) {
    let Some(db) = db else { return };
    let mut data = serde_json::to_value(checked).unwrap_or_default();
    if let Some(data) = data.as_object_mut() {
        data.insert("kind".into(), json!(kind.as_str()));
        if checked.times.is_some() {
            data.insert("decides".into(), json!(true));
        }
        if let Some(layout) = layout {
            data.insert("layout".into(), json!(layout));
        }
    }
    let event = duowave_base::course::Event::new(
        duowave_base::course::NONE.to_string(),
        duowave_base::course::kinds::SENSE_CHECK,
        duowave_base::course::DUOWAVE.to_string(),
        duowave_base::course::How::Seen,
    )
    .data(data);
    db.course().write(event);
}

/// The small step's models being checked now, by their names: the panel says «Проверяется» while one is.
static CHECKING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A check of a model going on: said from its first moment to its last.
struct Checking(String);

impl Checking {
    fn begin(model: String) -> Checking {
        lock(&CHECKING).push(model.clone());
        Checking(model)
    }
}

impl Drop for Checking {
    fn drop(&mut self) {
        let mut now = lock(&CHECKING);
        if let Some(at) = now.iter().position(|model| *model == self.0) {
            now.remove(at);
        }
    }
}

/// Whether a check of this model (`<provider>/<model>`) runs now.
pub fn checking(model: &str) -> bool {
    lock(&CHECKING).iter().any(|now| now == model)
}

/// A decision model's checks of the kinds given, one after another, each written to the course
/// (docs/plans/sense-decision-models.md, stage А4): each kind asked alone, then the same phrases asked in a reading
/// (stage Б6). How many kinds were checked. No decision model on the small step: none.
pub async fn check_decider_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
    kinds: &[Kind],
) -> usize {
    use crate::dialog::sense_models::{named, SenseModels};
    let models = SenseModels::of(settings);
    let Some(small) = models.decider() else { return 0 };
    let _checking = Checking::begin(named(&small.pick()));
    let mut made = 0;
    for kind in kinds {
        made += usize::from(check_small_and_write(dialog, settings, db, *kind).await.is_some());
        check_reading_and_write(dialog, settings, db, *kind).await;
    }
    made
}

/// At the gateway's start, and when the small model is set: it is checked when it has no check of its own yet (a new
/// model, or one set before this check existed). A decision model: every kind it takes that has no check of this
/// model on the phrases the home's language is checked on — a new model, a new language of the home —, alone and in
/// a reading (stage Б6 of docs/plans/sense-decision-models.md), each when it is the one missing.
pub fn check_when_new(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<Arc<crate::storage::db::Db>>,
) {
    use crate::dialog::sense_models::{home_lang, named, SenseModels};
    let models = SenseModels::of(settings);
    let Some(small) = models.small.as_ref() else { return };
    if small.decides {
        let home = home_lang();
        // Each kind: whether its check alone is missing, and its check in a reading.
        let kinds: Vec<(Kind, bool, bool)> = crate::dialog::sense_decisions::CHECKED
            .into_iter()
            .map(|kind| {
                let read = crate::dialog::sense_decisions::KINDS.contains(&kind);
                (kind, !small.checked_for(kind, &home), read && !small.reading_checked_for(kind, &home))
            })
            .filter(|(_, alone, reading)| *alone || *reading)
            .collect();
        let model = named(&small.pick());
        if kinds.is_empty() || checking(&model) {
            return;
        }
        // Said to be checked before the task begins: the panel's next read shows it.
        let checking = Checking::begin(model);
        let (dialog, settings) = (dialog.clone(), settings.clone());
        tokio::spawn(async move {
            let _checking = checking;
            for (kind, alone, reading) in kinds {
                if alone {
                    check_small_and_write(&dialog, &settings, db.as_ref(), kind).await;
                }
                if reading {
                    check_reading_and_write(&dialog, &settings, db.as_ref(), kind).await;
                }
            }
        });
        return;
    }
    // A check of before the phrases said inside a task says nothing of them: it is made anew, once.
    if small.check.as_ref().is_some_and(|check| check.of(small) && check.inside.is_some()) {
        return;
    }
    let (dialog, settings) = (dialog.clone(), settings.clone());
    tokio::spawn(async move {
        check_and_write(&dialog, &settings, db.as_ref()).await;
    });
}

/// The small step's model set, or none (`pick` None): a model of «Мозг», asked as a decision model when its provider
/// says it is one (stage А1 of docs/plans/sense-decision-models.md), else as a chat model. The same model again keeps
/// what it has; a new one starts with no check of its own — a decision model's kinds in shadow until each passed, a
/// chat model's `act` in shadow when it was on for the model before (Б5) —, and what the nights learned of the model
/// before goes (`sense_lessons::forget_small`). The checks are the caller's to start (`check_when_new`).
pub fn set_small(
    dialog: &crate::dialog::DialogService,
    settings: &crate::settings::SettingsService,
    pick: Option<crate::settings::definitions::BrainPick>,
    actor: Option<crate::core::events::Actor>,
) -> Result<crate::dialog::sense_models::SenseModels, crate::platform::http::ApiError> {
    use crate::dialog::sense_models::{SenseModels, Small, SENSE_MODELS};
    use crate::sense::Mode;
    let mut models = SenseModels::of(settings);
    let before = models.small.take();
    let same = |small: &Small, pick: &crate::settings::definitions::BrainPick| small.pick() == *pick;
    let changed = match (&before, &pick) {
        (Some(small), Some(pick)) => !same(small, pick),
        (None, None) => false,
        _ => true,
    };
    models.small = pick.map(|pick| {
        let decides = dialog.sense_decides(&pick);
        let mut small = before.clone().unwrap_or_default();
        let was = before.as_ref().filter(|small| same(small, &pick));
        if was.is_none() {
            // `act` put on for the model before is in shadow for a new one (Б5): its check is that model's.
            let act_was = before.as_ref().and_then(Small::act_mode);
            small.kinds.clear();
            small.reading.clear();
            if matches!(act_was, Some(Mode::On | Mode::Shadow)) {
                small.kinds.insert(Kind::Act.as_str().to_string(), Mode::Shadow);
            }
        }
        // A decision model has no switch of the person's: its kinds go on by their checks.
        if decides {
            small.kinds.clear();
        }
        Small { provider: pick.provider, model: pick.model, decides, ..small }
    });
    settings.set(&SENSE_MODELS, &models, actor)?;
    if changed {
        let gone = crate::sleep::sense_lessons::forget_small(settings);
        tracing::info!(
            target: "first",
            "the small model of «Чутьё» is now {:?}; {gone} of the nights' moves of the model before went",
            models.small.as_ref().map(|small| (&small.model, small.decides))
        );
    }
    Ok(models)
}

/// The decision models tried beside the one in use (stage А5), `CANDIDATES` at most: each a decision model of a
/// connected provider, each once. The models kept.
pub fn set_candidates(
    dialog: &crate::dialog::DialogService,
    settings: &crate::settings::SettingsService,
    picks: Vec<crate::settings::definitions::BrainPick>,
    actor: Option<crate::core::events::Actor>,
) -> Result<crate::dialog::sense_models::SenseModels, crate::platform::http::ApiError> {
    use crate::dialog::sense_models::{SenseModels, CANDIDATES, SENSE_MODELS};
    use crate::platform::http::ApiError;
    let mut kept: Vec<crate::settings::definitions::BrainPick> = Vec::new();
    for pick in picks {
        if kept.contains(&pick) {
            continue;
        }
        if !dialog.sense_decides(&pick) {
            return Err(ApiError::bad_request(crate::tr!(always_on::not_a_decision_model, model = pick.model.clone())));
        }
        kept.push(pick);
    }
    if kept.len() > CANDIDATES {
        return Err(ApiError::bad_request(crate::tr!(always_on::too_many_candidates, max = CANDIDATES)));
    }
    let mut models = SenseModels::of(settings);
    models.candidates = kept;
    settings.set(&SENSE_MODELS, &models, actor)?;
    Ok(models)
}

/// The seat's check of a kind it takes once checked (`line`, layer 4; `screen`, layer 6 of
/// docs/plans/continuous-talk-b9-fixes.md) in the home's language, written to the course (`sense.check`, with its
/// `kind`). None: the seat has no model.
pub async fn check_seat_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
    kind: crate::sense::Kind,
) -> Option<crate::dialog::sense_models::Checked> {
    let lang = crate::locale::text::household_now()
        .as_deref()
        .and_then(crate::locale::normalize)
        .unwrap_or_else(|| crate::locale::SOURCE.to_string());
    let checked = crate::dialog::sense_models::check_seat(dialog, settings, kind, &lang).await?;
    if let Some(db) = db {
        let mut data = serde_json::to_value(&checked).unwrap_or_default();
        if let Some(data) = data.as_object_mut() {
            data.insert("kind".into(), serde_json::json!(kind.as_str()));
            data.insert("by".into(), serde_json::json!("model"));
        }
        let event = duowave_base::course::Event::new(
            duowave_base::course::NONE.to_string(),
            duowave_base::course::kinds::SENSE_CHECK,
            duowave_base::course::DUOWAVE.to_string(),
            duowave_base::course::How::Seen,
        )
        .data(data);
        db.course().write(event);
    }
    Some(checked)
}

/// The seat's checks as they are first needed (layers 4 and 6 of docs/plans/continuous-talk-b9-fixes.md): a kind's
/// check of the model the seat stands on runs once in a process, when the kind is first asked of it — `line` at a
/// work's first own line, `screen` once the screen part is on —, never at every start (the start's check asked the
/// model twenty times in every gateway; the station's test of 21.12 saw them). The model switched: its own check.
pub type SeatChecks = Arc<dyn Fn(crate::sense::Kind) + Send + Sync>;

/// `SeatChecks` over `check_seat_when_new`, once per kind and model. The dialog is held weakly, as «Чутьё»'s own seat
/// step holds it: the talk layer that keeps these checks keeps no dialog alive.
pub fn seat_checks(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<Arc<crate::storage::db::Db>>,
) -> SeatChecks {
    let (dialog, settings) = (Arc::downgrade(dialog), settings.clone());
    let asked = Mutex::new(std::collections::HashSet::<String>::new());
    Arc::new(move |kind| {
        let Some(dialog) = dialog.upgrade() else { return };
        let Some(seat) = dialog.sense_seat() else { return };
        let key = format!("{}:{}/{}", kind.as_str(), seat.provider, seat.model);
        if asked.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key) {
            check_seat_when_new(&dialog, &settings, db.clone(), kind);
        }
    })
}

/// The seat checked for a kind it takes once checked when it has no check of the model it stands on (a new model, or
/// one set before this check), and the person did not put the kind off: through `seat_checks`, `line` at a work's
/// first own line, `screen` when the screen part is on. Until it passes, the kind is in shadow.
pub fn check_seat_when_new(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<Arc<crate::storage::db::Db>>,
    kind: crate::sense::Kind,
) {
    use crate::dialog::sense_models::SenseModels;
    let models = SenseModels::of(settings);
    let Some(seat) = dialog.sense_seat() else { return };
    if models.seat_mode(kind, Some(&seat)) == crate::sense::Mode::Off
        || models.seat_check(kind).is_some_and(|check| check.is(&seat))
    {
        return;
    }
    let (dialog, settings) = (dialog.clone(), settings.clone());
    tokio::spawn(async move {
        check_seat_and_write(&dialog, &settings, db.as_ref(), kind).await;
    });
}

/// The settings of the parts stage 5 removed (docs/plans/agent-first.md, «What goes»): the dispatcher's modes, steps and
/// live switch, and the agent-first switch itself.
const OLD_SETTINGS: [&str; 4] = ["dispatch.mode", "dispatch.steps", "dispatch.live", "agent_first.on"];
/// «Чутьё»'s kinds stage 5 removed: their journal rows count nowhere any more.
const OLD_KINDS: [&str; 6] = ["route", "shape", "command", "work", "groups", "profile"];

/// The rows and settings of the removed parts, cleaned at start (stage 5, «Old rows», «Old settings»): the dispatcher's
/// waiting inbox rows (`body.dispatch`), its outbox items (source `dispatch`), the journal rows of the removed kinds and
/// the removed settings. Read and ignored before this; a second run finds nothing. The rows removed.
pub fn clean_old_rows(db: &crate::storage::Db) -> usize {
    let cleaned = db.with(|c| {
        let mut removed = c.execute(
            "DELETE FROM agent_inbox WHERE state IN ('pending', 'taken', 'waiting')
                 AND json_valid(body) AND json_extract(body, '$.dispatch') IS NOT NULL",
            [],
        )?;
        removed += c.execute("DELETE FROM agent_outbox WHERE source = 'dispatch'", [])?;
        for kind in OLD_KINDS {
            removed += c.execute("DELETE FROM sense_journal WHERE kind = ?1", [kind])?;
        }
        for key in OLD_SETTINGS {
            removed += c.execute("DELETE FROM settings WHERE key = ?1", [key])?;
        }
        Ok(removed)
    });
    match cleaned {
        Ok(0) => 0,
        Ok(removed) => {
            tracing::info!(target: "first", "the removed parts' old rows and settings cleaned: {removed}");
            removed
        }
        Err(error) => {
            tracing::warn!(target: "first", "the removed parts' old rows not cleaned: {error}");
            0
        }
    }
}

#[cfg(test)]
#[path = "first_tests.rs"]
mod tests;
