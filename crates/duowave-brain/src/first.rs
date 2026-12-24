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
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::core::identity::Principal;
use crate::core::origin::Origin;
use crate::inbox::keys;
use crate::inbox::worker::{Pick, Picker, Turn, THINKING};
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
/// A verdict stays the phrase's this long: the turn's gates read it.
const KEPT_MS: u64 = 120_000;
/// The talk's last lines the question reads.
const LINES: usize = 3;
/// The characters of a line it reads.
const LINE_CHARS: usize = 200;
/// The context's key of the task the phrase was said in.
pub const INSIDE: &str = "inside";
/// The question's field with the result the phrase points at, and the place in it (section 9).
pub const ABOUT: &str = "about";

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
}

impl Task {
    /// A phrase in the live lane, as the talk layer takes it.
    pub fn of_phrase(phrase: &crate::door::Phrase, principal: &Principal) -> Task {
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
        }
    }
}

/// What «Чутьё» decided on a device's last phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// The face answers on the fast model.
    Free,
    /// The face answers on the smart model.
    Think,
    /// The home's agent took it as this work; its line is the answer.
    Handed { work: String, said: String },
}

pub struct AgentFirst {
    me: Weak<AgentFirst>,
    sense: Arc<Sense>,
    talk: Weak<TalkLayer>,
    people: People,
    /// A device whose last phrase is being decided on, and since when.
    deciding: Mutex<HashMap<String, u64>>,
    /// What was decided on a device's last phrase, and when.
    verdicts: Mutex<HashMap<String, (Verdict, u64)>>,
    /// A device whose gate stopped waiting at the cap: a later answer is only written down.
    late: Mutex<HashMap<String, u64>>,
    /// Each device's phrases counted: a question's answer counts only for the phrase it was asked on.
    phrases: Mutex<HashMap<String, u64>>,
    settled: tokio::sync::Notify,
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
            settled: tokio::sync::Notify::new(),
        })
    }

    /// Beside the face on a live phrase: «Чутьё» is asked at once, and the gate waits for its answer.
    pub fn beside(&self, task: Task, thread: Option<String>) {
        let device = task.origin.device.clone();
        let phrase = self.next_phrase(&device);
        let Some(talk) = self.talk.upgrade() else { return };
        // «Ответить быстро» gave the phrase back: the face answers it, with no question.
        let quick = talk.given_back(&task.text);
        let given = quick.is_some();
        talk.answer_quickly(&device, quick);
        if given {
            tracing::info!(target: "first", "{device}: the phrase was given back, the face answers");
            self.settle(&device);
            return;
        }
        if task.text.trim().is_empty() || task.origin.timed.is_some() {
            self.settle(&device);
            return;
        }
        lock(&self.deciding).insert(device.clone(), now_ms());
        let Some(me) = self.me.upgrade() else { return };
        tokio::spawn(async move {
            let verdict = me.decide(&talk, &task, thread, CAP_MS, phrase).await;
            // A later phrase came meanwhile: this answer is not its.
            if lock(&me.phrases).get(&device).copied() != Some(phrase) {
                tracing::info!(target: "first", "{device}: «Чутьё» answered a phrase that is not the last one");
                return;
            }
            lock(&me.verdicts).insert(device.clone(), (verdict, now_ms()));
            me.settle(&device);
        });
    }

    /// A phrase «Чутьё» does not look at (a window's, a tap, an answer to our question): its gates find nothing of the
    /// phrase before, and the face answers it.
    pub fn skip(&self, device: &str) {
        self.next_phrase(device);
        if let Some(talk) = self.talk.upgrade() {
            talk.answer_quickly(device, None);
        }
        self.settle(device);
    }

    /// The device's next phrase: what was decided on the one before is dropped.
    fn next_phrase(&self, device: &str) -> u64 {
        lock(&self.verdicts).remove(device);
        lock(&self.late).remove(device);
        let mut phrases = lock(&self.phrases);
        let count = phrases.entry(device.to_string()).or_default();
        *count += 1;
        *count
    }

    fn settle(&self, device: &str) {
        lock(&self.deciding).remove(device);
        self.settled.notify_waiters();
    }

    /// What was decided on the device's last phrase, waited for while it is decided: at most the cap and a little.
    /// Every gate waits the same: the first word, what begins a thing, a timer, any tool.
    pub async fn gate(&self, device: &str) -> Beside {
        let waited = lock(&self.deciding).contains_key(device).then(now_ms);
        loop {
            let settled = self.settled.notified();
            tokio::pin!(settled);
            settled.as_mut().enable();
            let Some(since) = lock(&self.deciding).get(device).copied() else { break };
            let left = (since + CAP_MS + SETTLE_MS).saturating_sub(now_ms());
            if left == 0 || tokio::time::timeout(std::time::Duration::from_millis(left), settled).await.is_err() {
                tracing::info!(target: "first", "{device}: no answer of «Чутьё» by the cap, the face goes on");
                lock(&self.late).insert(device.to_string(), now_ms());
                break;
            }
        }
        if let Some(from) = waited {
            tracing::debug!(target: "first", "{device}: waited {} ms for «Чутьё»", now_ms().saturating_sub(from));
        }
        match lock(&self.verdicts).get(device).filter(|(_, at)| now_ms().saturating_sub(*at) < KEPT_MS) {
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
        let id = format!("a-{}", random_hex(6));
        let device = task.origin.device.clone();
        let origin = task.origin.clone().in_thread(thread.clone());
        let may = talk.may_give_anywhere(&task.origin);
        let mut question = Question::new(Kind::Agent, &crate::inbox::cut(&task.text, 1000));
        question.lang = task.lang.clone();
        question.deadline_ms = Some(deadline);
        question.about = Some(id.clone());
        question.device = Some(device.clone());
        if !may {
            question.options = vec!["self".into(), "think".into()];
        }
        // One phrase, one act (М1, fix 14 of the recheck of 21.12): a hand-over claims the phrase's turn; one acted on
        // by «Чутьё»'s act already (a work held, resumed, «какую?» asked) is not handed over too.
        let claims = || {
            let claimed = task.turn.as_deref().is_none_or(|turn| talk.claim(&device, turn, "agent"));
            if !claimed {
                talk.picked(&origin, &task.text, address::Pick::nowhere("sense", "acted"));
            }
            claimed
        };
        // The words step: an agent's name.
        if may {
            if let Some(named) = talk.systems().and_then(|executor| executor.named_agent(&task.text)) {
                if !claims() {
                    return Verdict::Free;
                }
                self.write_words(&question);
                let given = Given { title: None, named: named.as_deref(), why: Why::Named, id: &id };
                if let Some(inside) = origin.task.as_deref() {
                    return self.go_on(talk, &origin, inside, &task.text, given, None).await;
                }
                let verdict = self.hand(talk, origin.clone(), &task.text, given);
                return picked_new(talk, &origin, &task.text, verdict, address::Pick::new_task("rules", None));
            }
        }
        question.state.data = self.context(talk, task, thread.as_deref());
        // Nothing «Чутьё» said of an earlier phrase stands for this one.
        talk.judged(&device, &task.text, None);
        let answer = self.sense.ask_async(&question).await;
        let journal = self.sense.journal();
        // A later phrase clears the late mark of this one: the count tells it is past too.
        let past = lock(&self.phrases).get(&device).copied() != Some(phrase);
        if past || lock(&self.late).contains_key(&device) {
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
                let title = title_of(&answer);
                let given = Given { title: title.as_deref(), named: None, why: Why::Sense, id: &id };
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
                    match talk.go_on_with(origin.clone(), &task.text, &to).await {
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
                    talk.judged(&device, &task.text, Some((sure, lean)));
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
                talk.judged(&device, &task.text, Some((sure, handover::Lean::Agent { bar: agent_sure(talk) })));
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
        let Given { title, named, why, id } = given;
        let acted = |what: &str| {
            if let Some(journal) = self.sense.journal() {
                journal.acted(Kind::Agent, id, what);
            }
        };
        let more = address::More { title, named, about: Some(id.to_string()), ..address::More::by(why) };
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
        let Given { title, named, why, id } = given;
        let acted = |what: &str| {
            if let Some(journal) = self.sense.journal() {
                journal.acted(Kind::Agent, id, what);
            }
        };
        match talk.give_to_agent(origin, text, title, named, why, Some(id.to_string()), Default::default()) {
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
    fn context(&self, talk: &TalkLayer, task: &Task, thread: Option<&str>) -> Value {
        let mut lines = Vec::new();
        let inside = task.origin.task.as_deref();
        if let Some(chat) = talk.chat() {
            let mut said = match (inside, thread) {
                (Some(inside), _) => chat.lines_of_task(inside, None, LINES).unwrap_or_default(),
                (None, Some(thread)) => chat.lines(&[thread.to_string()], None, LINES).unwrap_or_default(),
                (None, None) => Vec::new(),
            };
            said.sort_by_key(|line| (line.at, line.id));
            lines = said
                .iter()
                .rev()
                .take(LINES)
                .rev()
                .map(|line| {
                    format!("{}: {}", line.who.as_str(), line.text).chars().take(LINE_CHARS).collect::<String>()
                })
                .collect();
        }
        let agent = talk
            .systems()
            .and_then(|executor| executor.home_agent().agent)
            .map(|agent| json!({ "title": agent.title, "computer": agent.computer }));
        let reader = crate::talk::recent::Reader::Sense;
        let recent = talk.recent_in(&talk.talk_of(&task.origin), &task.origin.device, reader);
        let mut context = json!({
            "lines": lines,
            "device": if task.speaker { "a speaker without a screen" } else { "a computer with the panel" },
            "agent": agent,
            "recent": recent,
        });
        if let Some(inside) = inside.and_then(|inside| talk.inside(inside)) {
            context[INSIDE] = inside;
        }
        if let Some(thing) = task.origin.about.as_ref().and_then(|about| about.words.as_deref()) {
            context[ABOUT] = json!(thing);
        }
        // Said over the answer and cut it (stage 5): it answers nothing said before it.
        if task.live && talk.asked.mark_of(&task.origin.device, &task.text).cut {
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
        })
    }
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
    named: Option<&'a str>,
    why: Why,
    id: &'a str,
}

/// `title` of «Чутьё»'s `agent` for a new task: the work's name, the model's own words in the person's language (the
/// hand check of 11.12, V2 and R2), as the face's `work_start` gives one. None: the work is named by its words.
fn title_of(answer: &Answer) -> Option<String> {
    let title = answer.detail.as_ref()?.get("title")?.as_str()?.trim();
    (!title.is_empty()).then(|| title.to_string())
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
        question.state.data = self.context(&talk, &task, keys::thread_of(&turn.key));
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
    let lang = crate::locale::text::household_now()
        .as_deref()
        .and_then(crate::locale::normalize)
        .unwrap_or_else(|| crate::locale::SOURCE.to_string());
    let checked = crate::dialog::sense_models::check_small(dialog, settings, &lang).await?;
    if let Some(db) = db {
        let event = duowave_base::course::Event::new(
            duowave_base::course::NONE.to_string(),
            duowave_base::course::kinds::SENSE_CHECK,
            duowave_base::course::DUOWAVE.to_string(),
            duowave_base::course::How::Seen,
        )
        .data(serde_json::to_value(&checked).unwrap_or_default());
        db.course().write(event);
    }
    Some(checked)
}

/// The small model's check for `act` (docs/plans/continuous-talk-b9.md, step 2) in the home's language, written to the
/// course (`sense.check`, with `kind`). None: no small model is set.
pub async fn check_act_and_write(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<&Arc<crate::storage::db::Db>>,
) -> Option<crate::dialog::sense_models::Checked> {
    let lang = crate::locale::text::household_now()
        .as_deref()
        .and_then(crate::locale::normalize)
        .unwrap_or_else(|| crate::locale::SOURCE.to_string());
    let checked = crate::dialog::sense_models::check_small_act(dialog, settings, &lang).await?;
    if let Some(db) = db {
        let mut data = serde_json::to_value(&checked).unwrap_or_default();
        if let Some(data) = data.as_object_mut() {
            data.insert("kind".into(), serde_json::json!("act"));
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

/// At the gateway's start: the small model is checked when it has no check of its own yet (a new model, or one set
/// before this check existed).
pub fn check_when_new(
    dialog: &Arc<crate::dialog::DialogService>,
    settings: &Arc<crate::settings::SettingsService>,
    db: Option<Arc<crate::storage::db::Db>>,
) {
    use crate::dialog::sense_models::SenseModels;
    let models = SenseModels::of(settings);
    let Some(small) = models.small.as_ref() else { return };
    // A check of before the phrases said inside a task says nothing of them: it is made anew, once.
    if small.check.as_ref().is_some_and(|check| check.of(small) && check.inside.is_some()) {
        return;
    }
    let (dialog, settings) = (dialog.clone(), settings.clone());
    tokio::spawn(async move {
        check_and_write(&dialog, &settings, db.as_ref()).await;
    });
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
