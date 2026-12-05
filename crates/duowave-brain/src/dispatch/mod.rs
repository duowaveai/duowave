//! «Распределитель» (docs/plans/always-on.md, section 6): who takes a task, and how. Never which model, never which work
//! system: the router's seats and `router/who.rs` keep those.
//!
//! - **The ladder** (ladder.rs): the address, the home's own words and the plain commands, «Чутьё»'s `route` with its
//!   model steps, then the default, Thinking. A model never overrules what the first steps know.
//! - **The policy** (policy.rs): what the person's or the home's words name acts; a model's pick acts by its risk. In
//!   the careful mode (the default, D7) a background work is the question «Агент может заняться этим в фоне и написать, когда закончит. Поручить?» in the
//!   person's chat, with «Да», «Нет» and «Всегда так». «Всегда так» keeps the task's words for that executor (words.rs).
//! - **Where it is asked:**
//!   - by the worker, for a batch that names no executor (`Picker`). A timer's run was decided when it was set: its
//!     batch gets the address and the words, never a model or a question, so a watch does not cost a call and a
//!     question every hour. A question makes the batch wait for the answer, at most 30 minutes, then the default;
//!   - beside Thinking in the live lane (R3, `beside`): the same phrase at the same time. What it did reaches
//!     Thinking's next round as a hint («Распределитель» began the work, or asked the person). No answer in time:
//!     nothing, and Thinking goes on as today;
//!   - at the hand-off (R1, `hand_off`): Thinking's `work_start` with no folder gets the work begun beside it, never a
//!     second one, and the home's words name the agent a task goes to.
//! - **The journal** («Чутьё»'s, kind `route`): each decision, what was done with it (`acted`, `asked`, `hint`,
//!   `default`), and what the person did next (`yes`, `no`, `always`, `none` with no answer in time, `stopped`).
//! - **The numbers and the switches** (numbers.rs, stage 10): the journal's numbers on the developer page, and the
//!   owner's switch of a kind of pick to the full mode.

pub mod cards;
pub mod ladder;
pub mod numbers;
pub mod policy;
pub mod routes;
pub mod words;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use self::cards::{Available, Card, CardKind};
use self::ladder::Found;
use self::policy::{Act, KindMode, Live, Mode, DISPATCH_LIVE, DISPATCH_MODE, DISPATCH_STEPS, FULL_KINDS};
use self::words::ROUTE_WORDS;
use crate::core::events::Actor;
use crate::core::identity::{Principal, Role};
use crate::core::origin::Origin;
use crate::door::Urgency;
use crate::inbox::worker::{Ended, Executor, Pick, Picker, Turn, THINKING};
use crate::inbox::{keys, EventKind, Inbox, NewEvent, Put};
use crate::outbox::{sources, Channel, NewItem, Outbox, Why};
use crate::sense::{Answer, By, Kind, Question, Sense};
use crate::settings::SettingsService;
use crate::talk::thinking::People;
use crate::talk::{Beside, Handed, TalkLayer};
use crate::utils::ids::random_hex;
use crate::utils::time::now_ms;
use crate::ApiError;

/// How long a question waits for the person; then the default takes the task.
pub const ASK_MS: u64 = 30 * 60_000;
/// How long the model may take beside Thinking: its pick is a hint for Thinking's next round, worth nothing later.
pub const LIVE_MS: u64 = 8_000;
/// How long the model may take for a batch in the background.
pub const BACKGROUND_MS: u64 = 10_000;
/// A work begun beside Thinking is the work Thinking's own `work_start` gets for this long (R1).
pub const BEGUN_MS: u64 = 2 * 60_000;
/// How much longer than `LIVE_MS` Thinking waits for a decision beside it: the question's line and the work's start.
const SETTLE_MS: u64 = 1_000;
/// Where an event's body carries «Распределитель»'s question: `{id, card, how, line, live, person}`.
pub const NOTE: &str = "dispatch";
/// The executor of a live question answered «Нет» or not at all: Thinking answered the phrase already.
pub const ANSWERED: &str = "answered";
/// The answers a question takes.
pub const ANSWERS: [&str; 3] = ["yes", "no", "always"];

/// A task to decide on.
#[derive(Debug, Clone)]
pub struct Task {
    pub text: String,
    /// Who it is from: their rights decide the cards they see (an agent's: the home's admin, or the household as the
    /// admin allows).
    pub origin: Origin,
    /// The person's id, when one is known: the question goes to their chat.
    pub person: Option<String>,
    pub lang: Option<String>,
    /// The live lane: the person waits, and the hands are among the cards.
    pub live: bool,
    /// A timer's run: decided when it was set.
    pub timer: bool,
}

impl Task {
    /// A phrase in the live lane, as the talk layer takes it.
    pub fn of_phrase(phrase: &crate::door::Phrase, principal: &Principal) -> Task {
        Task {
            text: phrase.text.trim().to_string(),
            origin: crate::talk::thinking::turn_of(phrase).origin.of(principal),
            person: phrase.who.person.clone().filter(|person| !person.is_empty()),
            lang: phrase.lang.clone(),
            live: true,
            timer: false,
        }
    }
}

/// What was decided.
#[derive(Debug, Clone)]
pub struct Decision {
    /// `d-<hex>`: the journal's `ref`, the question's, its answer's.
    pub id: String,
    pub found: Option<Found>,
    pub act: Act,
}

/// The question a batch waits on, as its events carry it (`NOTE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub card: String,
    pub how: String,
    /// The question's outbox item: its chat line keeps the answer.
    pub line: String,
    /// Asked beside Thinking: the phrase is answered already, «Нет» leaves it there.
    pub live: bool,
    pub person: Option<String>,
}

impl Asked {
    pub fn of(event: &crate::inbox::Event) -> Option<Asked> {
        let note = event.body.get(NOTE)?;
        let text = |name: &str| note.get(name).and_then(Value::as_str).map(str::to_string);
        Some(Asked {
            id: text("id")?,
            card: text("card")?,
            how: text("how").unwrap_or_else(|| "work".to_string()),
            line: text("line").unwrap_or_default(),
            live: note.get("live").and_then(Value::as_bool).unwrap_or(false),
            person: text("person"),
        })
    }

    fn value(&self) -> Value {
        json!({
            "id": self.id,
            "card": self.card,
            "how": self.how,
            "line": self.line,
            "live": self.live,
            "person": self.person,
        })
    }
}

/// Where a hint for Thinking's next round goes (R3).
pub type Tell = Arc<dyn Fn(String) + Send + Sync>;

pub struct Dispatch {
    settings: Arc<SettingsService>,
    sense: Arc<Sense>,
    talk: Weak<TalkLayer>,
    inbox: Weak<Inbox>,
    outbox: Weak<Outbox>,
    people: People,
    /// The work begun beside Thinking on a device's last phrase, and when (R1).
    begun: Mutex<HashMap<String, (String, u64)>>,
    /// The decision each work begun beside Thinking came from: its stop is what the person did next.
    works: Mutex<HashMap<String, String>>,
    /// A device whose last phrase waits on «Поручить агенту?», since when, and the question's words: Thinking's turn
    /// says nothing of its own and begins nothing for it (hand check 05.12: the model answered below the question and
    /// gave the task away itself while it waited).
    asking: Mutex<HashMap<String, (u64, String)>>,
    /// A device whose last phrase is being decided on beside Thinking, and since when (R3).
    deciding: Mutex<HashMap<String, u64>>,
    /// Told each time a decision beside Thinking is made.
    settled: tokio::sync::Notify,
    /// A device whose last phrase Thinking's `work_start` already gave away: no question comes after it.
    handed: Mutex<HashMap<String, u64>>,
}

impl Dispatch {
    pub fn new(
        settings: &Arc<SettingsService>,
        sense: &Arc<Sense>,
        talk: &Arc<TalkLayer>,
        inbox: &Arc<Inbox>,
        outbox: &Arc<Outbox>,
        people: People,
    ) -> Arc<Dispatch> {
        Arc::new(Dispatch {
            settings: settings.clone(),
            sense: sense.clone(),
            talk: Arc::downgrade(talk),
            inbox: Arc::downgrade(inbox),
            outbox: Arc::downgrade(outbox),
            people,
            begun: Mutex::new(HashMap::new()),
            works: Mutex::new(HashMap::new()),
            asking: Mutex::new(HashMap::new()),
            handed: Mutex::new(HashMap::new()),
            deciding: Mutex::new(HashMap::new()),
            settled: tokio::sync::Notify::new(),
        })
    }

    /// The cards there now for whoever asks: the hands in the live lane only, Thinking always, the agents for a person
    /// who may give one a task. An agent that is off is not offered; one on a Турбо that sleeps is woken by the worker.
    pub fn cards(&self, origin: &Origin, live: bool) -> Vec<Card> {
        let mut cards = Vec::new();
        if live {
            cards.push(Card::hands());
        }
        cards.push(Card::thinking());
        if let Some(talk) = self.talk.upgrade().filter(|talk| talk.may_give_anywhere(origin)) {
            // The worker's family `agent` takes them (talk/agent_events.rs).
            for agent in talk.agents().into_iter().filter(|agent| agent.id.starts_with("agent-")) {
                let available = match (agent.present, agent.id.contains('@')) {
                    (true, _) => Available::Here,
                    (false, true) => Available::Wake,
                    (false, false) => Available::Off,
                };
                if available != Available::Off {
                    cards.push(Card::agent(&agent.id, &agent.title, agent.names, available));
                }
            }
        }
        cards.truncate(cards::MAX_CARDS);
        cards
    }

    /// The ladder, then the policy: who takes the task and what is done with the pick. The model is asked within
    /// `deadline_ms`, about the decision's id; the journal keeps the decision.
    pub async fn decide(&self, task: &Task, deadline_ms: u64) -> Decision {
        let id = format!("d-{}", random_hex(6));
        let steps = self.settings.get(&DISPATCH_STEPS, None).unwrap_or_default();
        let cards = self.cards(&task.origin, task.live);
        let mut found = if steps.address { ladder::address(&task.text, &cards) } else { None };
        if found.is_none() && steps.words {
            let own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
            found = ladder::words(&task.text, &own, &cards);
        }
        if found.is_none() && task.live {
            found = ladder::hands(self.quick(task).as_deref(), &cards);
        }
        let question = ladder::question(&task.text, &cards, &id, task.lang.as_deref(), deadline_ms);
        // With no card but ours a model's pick changes nothing: the hands and Thinking take their tasks anyway. The
        // call is not paid for nothing.
        let others = cards.iter().any(|card| !matches!(card.kind, CardKind::Hands | CardKind::Thinking));
        let asked = found.is_none() && steps.model && !task.timer && others;
        let not_asked = match () {
            _ if found.is_some() => None,
            _ if !others => Some("no card but ours"),
            _ if task.timer => Some("a timer"),
            _ if !steps.model => Some("the model's step is off"),
            _ => None,
        };
        if asked {
            found = ladder::found_of(&self.sense.ask_async(&question).await, &cards);
            // A watch, a reminder, a rhythm is the home's own clock (stage 2), never a long task: the model's pick of
            // an agent for it is not acted on, nor asked about (the hand check of 05.12: «следи за ценой биткоина»
            // got «Это надолго. Поручить агенту?»). An agent named in the phrase takes it by the address above.
            if found.as_ref().is_some_and(|found| found.how == "watch" && found.card.kind == CardKind::Agent) {
                found = None;
            }
        }
        let modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        let mode = found.as_ref().map(|found| policy::mode_of(&modes, found.card.kind)).unwrap_or_default();
        let act = policy::act(found.as_ref(), mode);
        self.write(&question, found.as_ref(), act, asked);
        let offered: Vec<String> = cards
            .iter()
            .filter(|card| !matches!(card.kind, CardKind::Hands | CardKind::Thinking))
            .map(|card| format!("{}: {}", card.id, card.available.as_str()))
            .collect();
        tracing::info!(
            target: "dispatch",
            "{id}: {} by {} — {}; cards [{}]{}",
            found.as_ref().map_or(THINKING, |found| found.card.id.as_str()),
            found.as_ref().map_or("default", |found| found.step.as_str()),
            act.as_str(),
            offered.join(", "),
            not_asked.map(|why| format!("; the model not asked: {why}")).unwrap_or_default()
        );
        Decision { id, found, act }
    }

    /// The journal's numbers since `from` (stage 10). With no journal, none.
    pub fn numbers(&self, from: u64) -> numbers::Numbers {
        match self.sense.journal() {
            Some(journal) => numbers::numbers(journal, from),
            None => numbers::Numbers { from, ..numbers::Numbers::default() },
        }
    }

    /// The kinds of pick the full mode is for, with their modes now: the agents' always, and any other the journal has
    /// picks of (`picked`) or a mode is set for.
    pub fn modes(&self, picked: &[CardKind]) -> Vec<KindMode> {
        let modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        let set = modes.keys().filter_map(|kind| CardKind::parse(kind));
        let mut kinds: Vec<CardKind> = std::iter::once(CardKind::Agent)
            .chain(picked.iter().copied())
            .chain(set)
            .filter(|kind| FULL_KINDS.contains(kind))
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds.into_iter().map(|kind| KindMode { kind, mode: policy::mode_of(&modes, kind) }).collect()
    }

    /// The owner's switch: a kind of pick moves to a mode. The careful one is the default and is not kept. Ours have
    /// no mode: they act anyway.
    pub fn set_mode(&self, kind: CardKind, mode: Mode, actor: Option<Actor>) -> Result<KindMode, ApiError> {
        if !FULL_KINDS.contains(&kind) {
            return Err(ApiError::bad_request(crate::tr!(
                "Полный режим бывает только у агентов и других исполнителей в фоне."
            )));
        }
        let mut modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        match mode {
            Mode::Full => {
                modes.insert(kind.as_str().to_string(), Mode::Full);
            }
            Mode::Careful => {
                modes.remove(kind.as_str());
            }
        }
        self.settings.set(&DISPATCH_MODE, &modes, actor)?;
        tracing::info!(target: "dispatch", "the mode of {}: {:?}", kind.as_str(), mode);
        Ok(KindMode { kind, mode })
    }

    /// «Чутьё»'s kind `quick`: the skill a plain command names, with no model.
    fn quick(&self, task: &Task) -> Option<String> {
        let mut question = Question::new(Kind::Quick, &task.text);
        question.lang = task.lang.clone();
        question.state.data = json!({ "device": task.origin.device });
        self.sense.ask(&question).pick
    }

    /// The journal's row of a decision: the model's own row gets what was done with it; a pick of the first steps
    /// gets a row of its own, by the words.
    fn write(&self, question: &Question, found: Option<&Found>, act: Act, asked: bool) {
        let Some(journal) = self.sense.journal() else { return };
        let about = question.about.as_deref().unwrap_or_default();
        if asked {
            journal.acted(Kind::Route, about, act.as_str());
            return;
        }
        let pick = found.map_or(THINKING, |found| found.card.id.as_str()).to_string();
        let answer = Answer {
            p: vec![(pick.clone(), 1.0)],
            pick: Some(pick),
            by: By::Words,
            ms: 0,
            detail: found.map(|found| json!({ "step": found.step.as_str(), "how": found.how })),
        };
        journal.write(question, &question.language(), &answer, false, Some(act.as_str()));
    }

    /// The question «Агент может заняться этим в фоне и написать, когда закончит. Поручить?» in the person's chat, with «Да», «Нет», «Всегда так»: its outbox
    /// item's id. None: the outbox did not take it, and the default goes on.
    fn ask(&self, decision: &Decision, found: &Found, task: &Task, key: &str) -> Option<String> {
        let outbox = self.outbox.upgrade()?;
        let text = question_of(found);
        let item = NewItem::new(key, sources::DISPATCH, Why::Question, Urgency::Now, &text)
            .person(task.person.as_deref())
            .channel(Channel::Chat)
            .until(now_ms() + ASK_MS)
            // The panel says the question in its own language from the card; the text stays for the speaker and the
            // phone (hand check 45: a Russian question under English buttons).
            .card(json!({
                "ask": decision.id,
                "agent": found.card.kind == CardKind::Agent,
                "title": found.card.title,
            }))
            .idem(&format!("ask:{}", decision.id));
        match outbox.put(item) {
            Ok(id) => Some(id),
            Err(outcome) => {
                tracing::info!(target: "dispatch", "the question of {} not put: {outcome:?}", decision.id);
                None
            }
        }
    }

    /// The person's answer to a question: `yes`, `no`, `always`. Only the person asked, or the home's admin, answers.
    /// «Всегда так» keeps the task's words for its executor. The batch goes on: to the executor on «Да», to the default
    /// on «Нет» (nothing more for a live phrase, answered already).
    pub fn answer(&self, ask: &str, answer: &str, principal: &Principal) -> Result<(), ApiError> {
        if !ANSWERS.contains(&answer) {
            return Err(ApiError::bad_request(crate::tr!("Ответ может быть «да», «нет» или «всегда так».")));
        }
        let inbox = self.inbox.upgrade().ok_or_else(|| ApiError::not_found(crate::tr!("Этот вопрос уже закрыт.")))?;
        let waiting = inbox.waiting_of(ask);
        let Some(asked) = waiting.iter().find_map(Asked::of) else {
            return Err(ApiError::not_found(crate::tr!("Этот вопрос уже закрыт.")));
        };
        let admin = principal.role == Some(Role::Admin);
        if !admin && asked.person.as_deref().is_some_and(|person| person != principal.id) {
            return Err(ApiError::forbidden(crate::tr!("Ответить может тот, кого спросили.")));
        }
        if answer == "always" {
            let task = waiting.iter().map(|event| event.text()).collect::<Vec<_>>().join("\n");
            let mut own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
            if words::keep(&mut own, &task, &asked.card, Some(&asked.how)) {
                self.settings.set(&ROUTE_WORDS, &own, None)?;
            }
        }
        inbox.answered(ask, answer);
        if let Some(outbox) = self.outbox.upgrade().filter(|_| !asked.line.is_empty()) {
            outbox.answered(&asked.line, answer);
        }
        Ok(())
    }

    /// Beside Thinking in the live lane (R3): the same phrase, at the same time. A short answer to us («да»,
    /// «ага») gives nothing to decide. What its pick did reaches Thinking's next round through `tell`.
    pub fn beside(self: &Arc<Self>, task: Task, thread: Option<String>, tell: Tell) {
        // A new phrase on the device: the work begun beside the last one is no longer Thinking's to get.
        let device = task.origin.device.clone();
        lock(&self.begun).remove(&device);
        lock(&self.asking).remove(&device);
        lock(&self.handed).remove(&device);
        let off = self.settings.get(&DISPATCH_LIVE, None).unwrap_or_default() == Live::Off;
        if off || words::words_of(&task.text).is_none() {
            let why = if off { "dispatch.live is off" } else { "no words to decide on" };
            tracing::info!(target: "dispatch", "{device}: not decided, {why}");
            self.settle(&device);
            return;
        }
        // Thinking's first word and the tools that begin something wait for this (`gate`).
        lock(&self.deciding).insert(device.clone(), now_ms());
        let me = self.clone();
        tokio::spawn(async move {
            me.beside_now(task, thread, tell).await;
            me.settle(&device);
        });
    }

    /// The decision beside Thinking on a device is made.
    fn settle(&self, device: &str) {
        lock(&self.deciding).remove(device);
        self.settled.notify_waiters();
    }

    /// What was done beside Thinking with the device's last phrase (R3), waited for while it is being decided: at most
    /// `LIVE_MS` and a little from the phrase, then nothing.
    pub async fn gate(&self, device: &str) -> Beside {
        let waited = lock(&self.deciding).contains_key(device).then(now_ms);
        loop {
            let settled = self.settled.notified();
            tokio::pin!(settled);
            settled.as_mut().enable();
            let Some(since) = lock(&self.deciding).get(device).copied() else { break };
            let left = (since + LIVE_MS + SETTLE_MS).saturating_sub(now_ms());
            if left == 0 || tokio::time::timeout(std::time::Duration::from_millis(left), settled).await.is_err() {
                tracing::info!(target: "dispatch", "{device}: no decision in time, Thinking goes on");
                break;
            }
        }
        if let Some(from) = waited {
            tracing::info!(target: "dispatch", "{device}: Thinking waited {} ms for the decision", now_ms() - from);
        }
        let fresh = |at: u64| now_ms().saturating_sub(at) < BEGUN_MS;
        if let Some((work, _)) = lock(&self.begun).get(device).filter(|(_, at)| fresh(*at)) {
            return Beside::Begun(work.clone());
        }
        if let Some((_, question)) = lock(&self.asking).get(device).filter(|(at, _)| fresh(*at)) {
            return Beside::Asked(question.clone());
        }
        Beside::Free
    }

    /// `beside`, waited for: what it did, for the tests.
    pub async fn beside_now(&self, task: Task, thread: Option<String>, tell: Tell) -> Decision {
        let decision = self.decide(&task, LIVE_MS).await;
        let Some(found) = decision.found.clone() else { return decision };
        // The hands and Thinking itself: Thinking's own steps take them as today.
        if matches!(found.card.kind, CardKind::Hands | CardKind::Thinking) {
            return decision;
        }
        let title = found.card.title.clone();
        match decision.act {
            Act::Go => {
                if let Some(work) = self.begin(&task, &found, thread, &decision) {
                    tell(note(&format!(
                        "This task was given to {title} as a background work «{work}»: it says when it is done. Do \
                         not start it again. Tell the person in a few words that {title} took it."
                    )));
                }
            }
            Act::Ask => {
                // Thinking gave the task away already: the question would come after the answer.
                if lock(&self.handed).contains_key(&task.origin.device) {
                    tracing::info!(target: "dispatch", "{}: not asked, the task was given away already", decision.id);
                    return decision;
                }
                if self.ask_live(&task, &found, thread, &decision) {
                    lock(&self.asking).insert(task.origin.device.clone(), (now_ms(), question_of(&found)));
                    tell(note(&format!(
                        "The person is asked in the chat whether to give this task to {title}. Do not start it as \
                         a background work yourself: answer what you can now, briefly."
                    )));
                }
            }
            Act::Hint => {
                tell(note(&format!("This may be a task for {title}: {}. Offer it if it fits.", found.card.can)))
            }
            Act::Default => {}
        }
        decision
    }

    /// A work begun beside Thinking: what the person's words named, or a sure pick in the full mode. Its title.
    fn begin(&self, task: &Task, found: &Found, thread: Option<String>, decision: &Decision) -> Option<String> {
        let talk = self.talk.upgrade()?;
        let origin = task.origin.clone().in_thread(thread);
        match talk.start_own(origin, &found.card.id, &task.text, None) {
            Ok(work) => {
                lock(&self.begun).insert(task.origin.device.clone(), (work.id.clone(), now_ms()));
                lock(&self.works).insert(work.id.clone(), decision.id.clone());
                Some(work.title)
            }
            Err(refusal) => {
                tracing::info!(target: "dispatch", "{}: {} did not take it: {refusal:?}", decision.id, found.card.id);
                None
            }
        }
    }

    /// The question beside Thinking: the line in the person's chat, and the phrase written down as an event that waits
    /// for the answer. «Да» gives it to the executor; «Нет» or no answer leaves it with what Thinking said.
    fn ask_live(&self, task: &Task, found: &Found, thread: Option<String>, decision: &Decision) -> bool {
        let (Some(inbox), Some(thread)) = (self.inbox.upgrade(), thread) else { return false };
        let key = keys::thread(&thread);
        let Some(line) = self.ask(decision, found, task, &key) else { return false };
        let asked = Asked {
            id: decision.id.clone(),
            card: found.card.id.clone(),
            how: found.how.clone(),
            line,
            live: true,
            person: task.person.clone(),
        };
        let root = task.person.as_deref().map(|person| format!("person-{person}")).unwrap_or_else(|| "home".into());
        let event = NewEvent::message(&key, crate::inbox::sources::PERSON, &root, &task.text)
            .body(json!({ "text": task.text, NOTE: asked.value() }))
            .idem(&format!("ask:{}", decision.id));
        matches!(inbox.put_waiting(event, &decision.id, now_ms() + ASK_MS), Put::Written(_))
    }

    /// The hand-off (R1): Thinking's `work_start` with no folder. The work begun beside this device's phrase is that
    /// work, never a second one; else the home's own words for the task name the agent it goes to.
    pub fn hand_off(&self, origin: &Origin, task: &str) -> Option<Handed> {
        let begun = lock(&self.begun).get(&origin.device).cloned();
        if let Some((work, at)) = begun.filter(|(_, at)| now_ms().saturating_sub(*at) < BEGUN_MS) {
            tracing::debug!(target: "dispatch", "work_start on {} gets {work}, begun {} ms ago", origin.device, now_ms() - at);
            return Some(Handed::Begun(work));
        }
        if lock(&self.asking).get(&origin.device).is_some_and(|(at, _)| now_ms().saturating_sub(*at) < BEGUN_MS) {
            return Some(Handed::Asked);
        }
        lock(&self.handed).insert(origin.device.clone(), now_ms());
        if !self.settings.get(&DISPATCH_STEPS, None).unwrap_or_default().words {
            return None;
        }
        let own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
        let word = words::heard(&own, task)?;
        word.card.starts_with("agent-").then(|| Handed::To(word.card.clone()))
    }

    /// A work changed: stopped by the person, it is what the person did next with the decision it began from.
    pub fn work_changed(&self, work: &str, change: &str) {
        if change != "stopped" {
            return;
        }
        let decision = lock(&self.works).remove(work).or_else(|| {
            let inbox = self.inbox.upgrade()?;
            inbox.done_with(&format!("work {work}")).iter().find_map(Asked::of).map(|asked| asked.id)
        });
        if let (Some(decision), Some(journal)) = (decision, self.sense.journal()) {
            journal.outcome(Kind::Route, &decision, "stopped");
        }
    }

    /// The task of a batch that names nobody: its words, its person, a timer's or not.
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
            timer: turn.events.iter().all(|event| event.kind == EventKind::Timer),
        })
    }

    /// The answer the batch waited for: the journal gets it, and the batch goes on.
    fn answered(&self, turn: &Turn, asked: &Asked) -> Pick {
        let answer = turn.answer().unwrap_or("none");
        if let Some(journal) = self.sense.journal() {
            journal.outcome(Kind::Route, &asked.id, answer);
        }
        match answer {
            "yes" | "always" => Pick::Executor { id: asked.card.clone(), how: Some(asked.how.clone()) },
            _ if asked.live => Pick::Executor { id: ANSWERED.to_string(), how: None },
            _ => thinking(),
        }
    }
}

/// The question about a pick, in the person's chat.
fn question_of(found: &Found) -> String {
    match found.card.kind {
        CardKind::Agent => crate::tr!("Агент может заняться этим в фоне и написать, когда закончит. Поручить?"),
        _ => crate::tr!(
            "«{title}» может заняться этим в фоне и написать, когда закончит. Поручить?",
            title = found.card.title
        ),
    }
}

/// The default: Thinking.
fn thinking() -> Pick {
    Pick::Executor { id: THINKING.to_string(), how: None }
}

/// A line for Thinking's next round: «Распределитель»'s, not the person's.
fn note(text: &str) -> String {
    format!("[«Распределитель», not the person] {text}")
}

#[async_trait]
impl Picker for Dispatch {
    async fn pick(&self, turn: &Turn) -> Pick {
        if let Some(asked) = turn.answer().and_then(|_| turn.events.iter().find_map(Asked::of)) {
            return self.answered(turn, &asked);
        }
        let Some(task) = self.task_of(turn) else { return thinking() };
        let decision = self.decide(&task, BACKGROUND_MS).await;
        let Some(found) = decision.found.as_ref() else { return thinking() };
        match decision.act {
            Act::Go => Pick::Executor { id: found.card.id.clone(), how: Some(found.how.clone()) },
            Act::Ask => {
                let (Some(inbox), Some(line)) = (self.inbox.upgrade(), self.ask(&decision, found, &task, &turn.key))
                else {
                    return thinking();
                };
                let asked = Asked {
                    id: decision.id.clone(),
                    card: found.card.id.clone(),
                    how: found.how.clone(),
                    line,
                    live: false,
                    person: task.person.clone(),
                };
                inbox.note(&turn.ids(), NOTE, &asked.value());
                Pick::Ask { reason: decision.id.clone(), until: now_ms() + ASK_MS }
            }
            Act::Hint | Act::Default => thinking(),
        }
    }
}

/// The executor of a live question answered «Нет» or not at all: the phrase was answered when it was said.
pub struct Answered;

#[async_trait]
impl Executor for Answered {
    async fn turn(&self, _turn: Turn, _stop: CancellationToken) -> Ended {
        Ended::Done("answered live".to_string())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
