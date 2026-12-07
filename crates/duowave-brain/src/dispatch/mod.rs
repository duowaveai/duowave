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
//! - **What the Workshop makes** (docs/plans/widgets-apps.md, stage 3, shape.rs): beside Thinking, never in front of
//!   it. «Чутьё» `shape`'s rules run at once; only a make-like phrase asks its model. Thinking's first word never waits
//!   for it; what begins a thing (the reader, `work_start`) waits at most `SHAPE_MS` (`Gate`). A widget begins at once,
//!   a desk, an app, a service are the question «…Делать?» in the careful mode; decided after the first word, nothing
//!   begins (`late`).
//! - **Commands in any language** (command.rs): a short phrase no pattern took may be a command, picked by «Чутьё»
//!   `command` beside Thinking: a small server command, or the panel's action on screen.
//! - **The journal** («Чутьё»'s, kinds `route`, `shape`, `command`): each decision, what was done with it (`acted`,
//!   `asked`, `hint`, `default`, `fast`, `late`), and what the person did next (`yes`, `no`, `always`, `none` with no
//!   answer in time, `stopped`).
//! - **The numbers and the switches** (numbers.rs, stage 10): the journal's numbers on the developer page, and the
//!   owner's switch of a kind of pick, or of a shape, to the full mode.

pub mod cards;
pub mod command;
pub mod ladder;
pub mod numbers;
pub mod policy;
pub mod routes;
pub mod shape;
pub mod words;
pub mod workshop;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use async_trait::async_trait;
use futures::future::BoxFuture;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_util::sync::CancellationToken;

use self::cards::{Available, Card, CardKind};
use self::command::{OnScreen, Picked, Screen, COMMAND_WORDS};
use self::ladder::{Found, Step};
use self::policy::{Act, KindMode, Live, Mode, DISPATCH_LIVE, DISPATCH_MODE, DISPATCH_STEPS, FULL_KINDS, SHAPE_KEYS};
use self::shape::{Facts, ShapeFacts, Verdict, SHAPE_MS};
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
use crate::talk::rules::{Heard, TalkRules};
use crate::talk::shape::{list_of, widgets, Shape, ShapeDesk, Shaped};
use crate::talk::thinking::People;
use crate::talk::work_tools::{in_sentence, Refusal};
use crate::talk::works::{Face, Work, WORKSHOP};
use crate::talk::{Beside, Gate, Handed, TalkLayer};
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
/// Where an event's body carries «Распределитель»'s question: `{id, card, how, line, live, person}`, and for a shape's
/// `{shape, origin}`.
pub const NOTE: &str = "dispatch";
/// The executor of a live question answered «Нет» or not at all: Thinking answered the phrase already.
pub const ANSWERED: &str = "answered";
/// The answers a question takes.
pub const ANSWERS: [&str; 3] = ["yes", "no", "always"];
/// The characters of a chat's line `shape` reads.
const LINE_CHARS: usize = 200;
/// The chat's last lines `shape` reads.
const LINES: usize = 6;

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
    /// Said to a speaker (a station, a box): no card in the chat is a look for it.
    pub speaker: bool,
    /// When it came, ms.
    pub at: u64,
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
            speaker: matches!(phrase.place.kind, crate::door::Kind::Station | crate::door::Kind::Box),
            at: now_ms(),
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
    /// A shape's question «…Делать?»: what «Да» makes.
    pub shape: Option<Shaped>,
    /// Where the phrase was said, for a shape's question: the thing reports back there.
    pub origin: Option<Origin>,
}

impl Asked {
    pub fn of(event: &crate::inbox::Event) -> Option<Asked> {
        let note = event.body.get(NOTE)?;
        let text = |name: &str| note.get(name).and_then(Value::as_str).map(str::to_string);
        let of = |name: &str| note.get(name).filter(|value| !value.is_null()).cloned();
        Some(Asked {
            id: text("id")?,
            card: text("card")?,
            how: text("how").unwrap_or_else(|| "work".to_string()),
            line: text("line").unwrap_or_default(),
            live: note.get("live").and_then(Value::as_bool).unwrap_or(false),
            person: text("person"),
            shape: of("shape").and_then(|shape| serde_json::from_value(shape).ok()),
            origin: of("origin").and_then(|origin| serde_json::from_value(origin).ok()),
        })
    }

    fn value(&self) -> Value {
        let mut value = json!({
            "id": self.id,
            "card": self.card,
            "how": self.how,
            "line": self.line,
            "live": self.live,
            "person": self.person,
        });
        if let Some(shape) = &self.shape {
            value["shape"] = json!(shape);
        }
        if let Some(origin) = &self.origin {
            value["origin"] = json!(origin);
        }
        value
    }
}

/// Where a hint for Thinking's next round goes (R3).
pub type Tell = Arc<dyn Fn(String) + Send + Sync>;

/// What is known of a phrase at once, before any model (`plan`): the `shape` question with its rules' part, and what
/// runs beside Thinking.
struct Plan {
    id: String,
    shape: Question,
    /// The rules' answer: a sure pick, or none for a make-like phrase.
    ruled: Answer,
    /// Make-like: `shape`'s model part runs.
    makes: bool,
    /// The route decides.
    route: bool,
    /// «Чутьё» `command` may take it.
    command: bool,
}

pub struct Dispatch {
    me: Weak<Dispatch>,
    settings: Arc<SettingsService>,
    sense: Arc<Sense>,
    talk: Weak<TalkLayer>,
    inbox: Weak<Inbox>,
    outbox: Weak<Outbox>,
    people: People,
    /// What the home can build with, for `shape`'s model (set by the gateway).
    facts: OnceLock<ShapeFacts>,
    /// The work begun beside Thinking on a device's last phrase, and when (R1).
    begun: Mutex<HashMap<String, (String, u64)>>,
    /// The decision each work begun beside Thinking came from, and its kind: its stop is what the person did next.
    works: Mutex<HashMap<String, (String, Kind)>>,
    /// A device whose last phrase waits on «Поручить агенту?», since when, and the question's words: Thinking's turn
    /// says nothing of its own and begins nothing for it (hand check 05.12: the model answered below the question and
    /// gave the task away itself while it waited).
    asking: Mutex<HashMap<String, (u64, String)>>,
    /// A device whose last phrase is being decided on beside Thinking, and since when (R3).
    deciding: Mutex<HashMap<String, u64>>,
    /// A device whose last phrase «Чутьё» `shape` decides on, and since when: only what begins a thing waits for it.
    shaping: Mutex<HashMap<String, u64>>,
    /// The shape that stood for a device's last phrase, and when.
    verdicts: Mutex<HashMap<String, (Shaped, u64)>>,
    /// A device whose turn said its first word on the last phrase: a later verdict begins nothing.
    passed: Mutex<HashMap<String, u64>>,
    /// The starts waiting on a device (`Gate::Start`): a verdict that comes while one waits is on time.
    starting: Mutex<HashMap<String, usize>>,
    /// The command «Чутьё» `command` did on a device's last phrase before the first word: its words, and when.
    took: Mutex<HashMap<String, (String, u64)>>,
    /// The panel's phrases on screen for a device's next phrase.
    screens: Mutex<HashMap<String, Screen>>,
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
        let dispatch = Arc::new_cyclic(|me| Dispatch {
            me: me.clone(),
            settings: settings.clone(),
            sense: sense.clone(),
            talk: Arc::downgrade(talk),
            inbox: Arc::downgrade(inbox),
            outbox: Arc::downgrade(outbox),
            people,
            facts: OnceLock::new(),
            begun: Mutex::new(HashMap::new()),
            works: Mutex::new(HashMap::new()),
            asking: Mutex::new(HashMap::new()),
            handed: Mutex::new(HashMap::new()),
            deciding: Mutex::new(HashMap::new()),
            shaping: Mutex::new(HashMap::new()),
            verdicts: Mutex::new(HashMap::new()),
            passed: Mutex::new(HashMap::new()),
            starting: Mutex::new(HashMap::new()),
            took: Mutex::new(HashMap::new()),
            screens: Mutex::new(HashMap::new()),
            settled: tokio::sync::Notify::new(),
        });
        // The talk layer asks it about shapes: a verdict, a shape `work_start` named, «да» to «…Делать?».
        let desk: Weak<dyn ShapeDesk> = Arc::downgrade(&dispatch) as Weak<dyn ShapeDesk>;
        talk.set_shapes(desk);
        dispatch
    }

    /// What the home can build with, for `shape`'s model: the kit's parts, the recipes, what is connected.
    pub fn set_facts(&self, facts: ShapeFacts) {
        let _ = self.facts.set(facts);
    }

    fn facts(&self, principal: &Principal) -> Facts {
        self.facts.get().map(|facts| facts(principal)).unwrap_or_default()
    }

    /// The cards there now for whoever asks: the hands in the live lane only, Thinking always, the Workshop for a
    /// person who may have things made, the agents for a person who may give one a task. An agent that is off is not
    /// offered; one on a Турбо that sleeps is woken by the worker.
    pub fn cards(&self, task: &Task) -> Vec<Card> {
        let mut cards = Vec::new();
        if task.live {
            cards.push(Card::hands());
        }
        cards.push(Card::thinking());
        let Some(talk) = self.talk.upgrade() else { return cards };
        if talk.can_build(&(self.people)(task.person.as_deref())) {
            cards.push(Card::workshop());
        }
        if talk.may_give_anywhere(&task.origin) {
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
        self.decide_with(&format!("d-{}", random_hex(6)), task, deadline_ms).await
    }

    async fn decide_with(&self, id: &str, task: &Task, deadline_ms: u64) -> Decision {
        let id = id.to_string();
        let steps = self.settings.get(&DISPATCH_STEPS, None).unwrap_or_default();
        let cards = self.cards(task);
        let mut found = if steps.address { ladder::address(&task.text, &cards) } else { None };
        if found.is_none() && steps.words {
            let own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
            found = ladder::words(&task.text, &own, &cards);
        }
        if found.is_none() && task.live {
            found = ladder::hands(self.quick(task).as_deref(), &cards);
        }
        let question = ladder::question(&task.text, &cards, &id, task.lang.as_deref(), deadline_ms);
        // With no card but ours a model's pick changes nothing: the hands and Thinking take their tasks anyway, and the
        // Workshop is `shape`'s. The call is not paid for nothing.
        let ours = |card: &Card| matches!(card.kind, CardKind::Hands | CardKind::Thinking | CardKind::Workshop);
        let others = cards.iter().any(|card| !ours(card));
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
            .filter(|card| !ours(card))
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

    /// The kinds of pick the full mode is for, with their modes now: the agents' always, the Workshop's (its builds'
    /// updates) and the shapes it makes when it is here, any other the journal has picks of (`picked`) or a mode is
    /// set for.
    pub fn modes(&self, picked: &[CardKind]) -> Vec<KindMode> {
        let modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        let set = modes.keys().filter_map(|kind| CardKind::parse(kind));
        let builds = self.talk.upgrade().is_some_and(|talk| talk.builds());
        let mut kinds: Vec<CardKind> = std::iter::once(CardKind::Agent)
            .chain(builds.then_some(CardKind::Workshop))
            .chain(picked.iter().copied())
            .chain(set)
            .filter(|kind| FULL_KINDS.contains(kind))
            .collect();
        kinds.sort();
        kinds.dedup();
        let mut all: Vec<KindMode> = kinds
            .into_iter()
            .map(|kind| KindMode { kind: kind.as_str().to_string(), mode: policy::mode_of(&modes, kind) })
            .collect();
        if builds {
            all.extend(
                SHAPE_KEYS.iter().map(|key| KindMode { kind: key.to_string(), mode: policy::mode_of_key(&modes, key) }),
            );
        }
        all
    }

    /// The owner's switch: a kind of pick (`agent`) or a shape (`shape.desk`) moves to a mode. The careful one is the
    /// default and is not kept. Ours have no mode: they act anyway.
    pub fn set_mode(&self, key: &str, mode: Mode, actor: Option<Actor>) -> Result<KindMode, ApiError> {
        let card = CardKind::parse(key);
        if !SHAPE_KEYS.contains(&key) && !card.is_some_and(|kind| FULL_KINDS.contains(&kind)) {
            return Err(ApiError::bad_request(match card {
                Some(_) => crate::tr!(
                    "Полный режим бывает только у агентов, других исполнителей в фоне и у того, что делает «Мастерская»."
                ),
                None => crate::tr!("Такого вида исполнителей нет."),
            }));
        }
        let mut modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        match mode {
            Mode::Full => {
                modes.insert(key.to_string(), Mode::Full);
            }
            Mode::Careful => {
                modes.remove(key);
            }
        }
        self.settings.set(&DISPATCH_MODE, &modes, actor)?;
        tracing::info!(target: "dispatch", "the mode of {key}: {mode:?}");
        Ok(KindMode { kind: key.to_string(), mode })
    }

    /// «Чутьё»'s kind `quick`: the skill a plain command names, with no model.
    fn quick(&self, task: &Task) -> Option<String> {
        let mut question = Question::new(Kind::Quick, &task.text);
        question.lang = task.lang.clone();
        question.state.data = json!({ "device": task.origin.device });
        self.sense.ask(&question).pick
    }

    /// «Чутьё»'s kind `work`: the talk layer takes the phrase (the workshop's door, the works' words).
    fn taken(&self, task: &Task) -> bool {
        let mut question = Question::new(Kind::Work, &task.text);
        question.lang = task.lang.clone();
        question.state.data = json!({ "device": task.origin.device });
        self.sense.ask(&question).pick.is_some()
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
        self.answer_with(ask, answer, principal, "").map(|_| ())
    }

    /// `answer`, with the words said with it (a desk's data, «да, из кассы»): for a shape's question, what was begun.
    pub fn answer_with(
        &self,
        ask: &str,
        answer: &str,
        principal: &Principal,
        said: &str,
    ) -> Result<Option<String>, ApiError> {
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
        self.settle_ask(&inbox, &waiting, &asked, answer, said)
    }

    /// The answer, wherever it came from: «Всегда так» keeps the words, a shape's «Да» makes the thing, the question
    /// closes everywhere.
    fn settle_ask(
        &self,
        inbox: &Inbox,
        waiting: &[crate::inbox::Event],
        asked: &Asked,
        answer: &str,
        said: &str,
    ) -> Result<Option<String>, ApiError> {
        let task = waiting.iter().map(|event| event.text()).collect::<Vec<_>>().join("\n");
        if answer == "always" {
            let (card, how) = match &asked.shape {
                Some(shaped) => (WORKSHOP, shaped.shape.as_str()),
                None => (asked.card.as_str(), asked.how.as_str()),
            };
            let mut own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
            if words::keep(&mut own, &task, card, Some(how)) {
                self.settings.set(&ROUTE_WORDS, &own, None)?;
            }
        }
        let back = asked.shape.as_ref().map(|shaped| match answer {
            "no" => crate::tr!("Хорошо, не делаю."),
            _ => self.make_asked(asked, shaped, &task, said),
        });
        inbox.answered(&asked.id, answer);
        if let Some(outbox) = self.outbox.upgrade().filter(|_| !asked.line.is_empty()) {
            outbox.answered(&asked.line, answer);
        }
        if let (Some(talk), Some(origin)) = (self.talk.upgrade(), asked.origin.as_ref()) {
            talk.close_shape(&origin.device, &asked.id);
        }
        Ok(back)
    }

    /// «Да» to «…Делать?»: the thing is begun as it was decided, a desk's data from the words said with it. The words.
    fn make_asked(&self, asked: &Asked, shaped: &Shaped, task: &str, said: &str) -> String {
        let Some(talk) = self.talk.upgrade() else { return crate::tr!("Не получилось начать.") };
        let principal = (self.people)(asked.person.as_deref());
        let origin = asked.origin.clone().unwrap_or_else(|| Origin::computer(crate::talk::Activator::Text));
        let origin = origin.of(&principal);
        let mut shaped = shaped.clone();
        if shaped.shape == Shape::Desk && shaped.data.is_none() {
            shaped.data = data_of(said);
        }
        let pack = crate::talk::pack::of(talk.lang_of_origin(&origin));
        match make(&talk, origin, task, &shaped, true) {
            Ok((work, said)) => {
                lock(&self.works).insert(work.id.clone(), (asked.id.clone(), Kind::Shape));
                said
            }
            Err(refusal) => refusal.for_person(pack),
        }
    }

    /// The panel's phrases on screen for the device's next phrase (`POST /api/v1/talk` with `screen`): the action
    /// «Чутьё» `command` picks comes back on the receiver, which closes once it settled. The mark is the talk's own
    /// (`unscreen`).
    pub fn screen(&self, device: &str, phrases: Vec<OnScreen>) -> (String, UnboundedReceiver<String>) {
        let (actions, receiver) = tokio::sync::mpsc::unbounded_channel();
        let token = random_hex(6);
        lock(&self.screens).insert(device.to_string(), Screen { phrases, actions, token: token.clone() });
        (token, receiver)
    }

    /// The talk ended and nothing took its screen (no phrase was decided on): it goes, and its receiver closes.
    pub fn unscreen(&self, device: &str, token: &str) {
        let mut screens = lock(&self.screens);
        if screens.get(device).is_some_and(|screen| screen.token == token) {
            screens.remove(device);
        }
    }

    /// Beside Thinking in the live lane (R3): the same phrase, at the same time. A short answer to us («да»,
    /// «ага») gives nothing to decide. What its pick did reaches Thinking's next round through `tell`.
    pub fn beside(self: &Arc<Self>, task: Task, thread: Option<String>, tell: Tell) {
        // A new phrase on the device: what was decided beside the last one is no longer Thinking's to get.
        let device = task.origin.device.clone();
        lock(&self.begun).remove(&device);
        lock(&self.asking).remove(&device);
        lock(&self.handed).remove(&device);
        lock(&self.verdicts).remove(&device);
        lock(&self.passed).remove(&device);
        lock(&self.took).remove(&device);
        let screen = lock(&self.screens).remove(&device);
        let off = self.settings.get(&DISPATCH_LIVE, None).unwrap_or_default() == Live::Off;
        if off || words::words_of(&task.text).is_none() {
            let why = if off { "dispatch.live is off" } else { "no words to decide on" };
            tracing::info!(target: "dispatch", "{device}: not decided, {why}");
            self.settle(&device);
            return;
        }
        let plan = self.plan(&task, thread.as_deref());
        // Thinking's first word waits for the route; what begins a thing waits for `shape` too (`gate`).
        if plan.route {
            lock(&self.deciding).insert(device.clone(), now_ms());
        }
        if plan.makes {
            lock(&self.shaping).insert(device.clone(), now_ms());
        }
        if plan.command {
            let (me, task, id, tell, thread) =
                (self.clone(), task.clone(), plan.id.clone(), tell.clone(), thread.clone());
            tokio::spawn(async move { me.command_now(&task, &id, thread, screen, &tell).await });
        }
        let me = self.clone();
        tokio::spawn(async move {
            me.run(task, thread, tell, plan).await;
            me.settle(&device);
        });
    }

    /// The decision beside Thinking on a device is made.
    fn settle(&self, device: &str) {
        lock(&self.deciding).remove(device);
        lock(&self.shaping).remove(device);
        self.settled.notify_waiters();
    }

    /// What was done beside Thinking with the device's last phrase (R3), waited for while it is being decided: at most
    /// `LIVE_MS` and a little from the phrase, then nothing. Thinking's first word (`Gate::Word`) waits for the route
    /// only; what begins a thing (`Gate::Start`) for `shape` too, at most `SHAPE_MS` and a little.
    pub async fn gate(&self, device: &str, gate: Gate) -> Beside {
        let start = gate == Gate::Start;
        if start {
            *lock(&self.starting).entry(device.to_string()).or_insert(0) += 1;
        }
        let waited = (lock(&self.deciding).contains_key(device) || (start && lock(&self.shaping).contains_key(device)))
            .then(now_ms);
        loop {
            let settled = self.settled.notified();
            tokio::pin!(settled);
            settled.as_mut().enable();
            let deciding = lock(&self.deciding).get(device).map(|since| since + LIVE_MS + SETTLE_MS);
            let shaping =
                if start { lock(&self.shaping).get(device).map(|since| since + SHAPE_MS + SETTLE_MS) } else { None };
            let Some(until) = deciding.max(shaping) else { break };
            let left = until.saturating_sub(now_ms());
            if left == 0 || tokio::time::timeout(std::time::Duration::from_millis(left), settled).await.is_err() {
                tracing::info!(target: "dispatch", "{device}: no decision in time, Thinking goes on");
                break;
            }
        }
        if start {
            let mut starting = lock(&self.starting);
            if let Some(count) = starting.get_mut(device) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    starting.remove(device);
                }
            }
        }
        if gate == Gate::Word {
            lock(&self.passed).insert(device.to_string(), now_ms());
        }
        if let Some(from) = waited {
            tracing::info!(target: "dispatch", "{device}: {gate:?} waited {} ms for the decision", now_ms() - from);
        }
        let fresh = |at: u64| now_ms().saturating_sub(at) < BEGUN_MS;
        if let Some((said, _)) = lock(&self.took).get(device).filter(|(_, at)| fresh(*at)) {
            return Beside::Took(said.clone());
        }
        if let Some((work, _)) = lock(&self.begun).get(device).filter(|(_, at)| fresh(*at)) {
            return Beside::Begun(work.clone());
        }
        if let Some((_, question)) = lock(&self.asking).get(device).filter(|(at, _)| fresh(*at)) {
            return Beside::Asked(question.clone());
        }
        Beside::Free
    }

    /// A verdict now is late: Thinking said its first word, and no start waits for it.
    fn late(&self, device: &str) -> bool {
        lock(&self.passed).contains_key(device) && lock(&self.starting).get(device).copied().unwrap_or(0) == 0
    }

    /// What is known of the phrase at once: `shape`'s rules (microseconds), and what runs beside Thinking.
    fn plan(&self, task: &Task, thread: Option<&str>) -> Plan {
        let id = format!("d-{}", random_hex(6));
        let talk = self.talk.upgrade();
        let principal = (self.people)(task.person.as_deref());
        let builder = task.live && talk.as_ref().is_some_and(|talk| talk.can_build(&principal));
        let device = task.origin.device.as_str();
        let fast = talk
            .as_ref()
            .filter(|_| builder)
            .and_then(|talk| TalkRules::new(talk).start_of(&crate::skills::text::normalize(&task.text), device))
            .map(|face| face.unwrap_or(Face::Widget).as_str());
        let taken = builder && fast.is_none() && self.taken(task);
        let quick = self.quick(task);
        let project = thread.is_some_and(|thread| {
            let origin = task.origin.clone().in_thread(Some(thread.to_string()));
            talk.as_ref().is_some_and(|talk| talk.desk_of(&origin).is_some())
        });
        let place = match () {
            _ if task.speaker => "speaker",
            _ if project => "project",
            _ => "desk",
        };
        let mut shape = Question::new(Kind::Shape, &crate::inbox::cut(&task.text, 1000));
        shape.lang = task.lang.clone();
        shape.deadline_ms = Some(SHAPE_MS);
        shape.about = Some(id.clone());
        shape.state.data = json!({ "builder": builder, "fast": fast, "taken": taken, "quick": quick, "where": place });
        let words = match task.lang.as_deref() {
            Some(code) => crate::sense::words::of(code),
            None => crate::sense::words::household(),
        };
        let ruled = crate::sense::shape::rules(&shape, words).unwrap_or_default();
        let makes = builder && ruled.pick.is_none();
        let route = !makes || self.cards(task).iter().any(|card| card.kind == CardKind::Agent);
        let plain = matches!(ruled.pick.as_deref(), Some("words"));
        let short = task.text.split_whitespace().count() <= COMMAND_WORDS;
        let command = task.live && plain && !taken && quick.is_none() && short;
        Plan { id, shape, ruled, makes, route, command }
    }

    /// `beside`, waited for: what it did, for the tests. «Чутьё» `command` is `beside`'s alone.
    pub async fn beside_now(&self, task: Task, thread: Option<String>, tell: Tell) -> Decision {
        let plan = self.plan(&task, thread.as_deref());
        self.run(task, thread, tell, plan).await
    }

    /// The route and `shape` at the same time, then both acted on.
    async fn run(&self, task: Task, thread: Option<String>, tell: Tell, plan: Plan) -> Decision {
        match plan.ruled.pick.as_deref() {
            // «Сделай виджет …»: the talk pack's fast path begins it with no model; the journal knows.
            Some("widget") => self.write_ruled(&plan, "fast"),
            Some("card") => {
                tell(note(
                    "This is a one-time look, not a thing to make: answer with show_card in the chat, not with \
                     work_start.",
                ));
                self.write_ruled(&plan, "acted");
            }
            _ => {}
        }
        let route = async {
            match plan.route {
                true => Some(self.decide_with(&plan.id, &task, LIVE_MS).await),
                false => None,
            }
        };
        let shaped = async {
            match plan.makes {
                true => self.shape_now(&task, &plan, thread.as_deref()).await,
                false => (None, false),
            }
        };
        let (decision, (verdict, modeled)) = tokio::join!(route, shaped);
        let decision = decision.unwrap_or(Decision { id: plan.id.clone(), found: None, act: Act::Default });
        self.combine(&task, thread, &tell, &plan, decision, verdict, modeled)
    }

    /// The journal's row of the rules' own pick, by the words.
    fn write_ruled(&self, plan: &Plan, acted: &str) {
        if let Some(journal) = self.sense.journal() {
            let mut answer = plan.ruled.clone();
            answer.by = By::Words;
            journal.write(&plan.shape, &plan.shape.language(), &answer, false, Some(acted));
        }
    }

    /// «Чутьё» `shape` on a make-like phrase: the home's words first, then the model with what the home can build. The
    /// verdict, and whether a model's row was written.
    async fn shape_now(&self, task: &Task, plan: &Plan, thread: Option<&str>) -> (Option<Verdict>, bool) {
        let steps = self.settings.get(&DISPATCH_STEPS, None).unwrap_or_default();
        if steps.words {
            let own = self.settings.get(&ROUTE_WORDS, None).unwrap_or_default();
            if let Some(found) = ladder::words(&task.text, &own, &[Card::workshop()]) {
                return (Some(by_words(&found.how)), false);
            }
        }
        if !steps.model {
            return (None, false);
        }
        let principal = (self.people)(task.person.as_deref());
        let facts = self.facts(&principal);
        let mut question = plan.shape.clone();
        self.model_part(&mut question, thread, &facts);
        let answer = self.sense.ask_async(&question).await;
        let verdict = Verdict::of(&answer, &facts);
        let passed = lock(&self.passed).get(&task.origin.device).map(|at| at.saturating_sub(task.at));
        tracing::info!(
            target: "dispatch",
            "{}: shape {} by {} in {} ms; word gate passed at {}",
            task.origin.device,
            answer.pick.as_deref().unwrap_or("none"),
            answer.by.as_str(),
            answer.ms,
            passed.map_or("—".to_string(), |ms| format!("{ms} ms"))
        );
        (verdict, true)
    }

    /// The model's part of the `shape` question: the project and its chat's last lines, the kit's parts, the recipes,
    /// what is connected.
    fn model_part(&self, question: &mut Question, thread: Option<&str>, facts: &Facts) {
        let chat = self.talk.upgrade().and_then(|talk| talk.chat());
        let (mut project, mut lines) = (Value::Null, Vec::new());
        if let (Some(chat), Some(thread)) = (chat, thread) {
            if let Ok(Some(found)) = crate::talk::threads::thread(chat.db(), thread) {
                if found.kind == crate::talk::threads::ThreadKind::Project {
                    project = json!(found.title);
                }
            }
            let mut said = chat.lines(&[thread.to_string()], None, LINES).unwrap_or_default();
            said.sort_by_key(|line| line.at);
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
        let data = &mut question.state.data;
        data["project"] = project;
        data["lines"] = json!(lines);
        data["parts"] = json!(facts.parts_view());
        data["recipes"] = json!(facts.recipes);
        data["connected"] = facts.connected.clone();
    }

    /// Both decided: what the person's words name acts; a shape the Workshop makes acts by its own policy; a card is a
    /// hint for Thinking; anything else is the route's.
    #[allow(clippy::too_many_arguments)]
    fn combine(
        &self,
        task: &Task,
        thread: Option<String>,
        tell: &Tell,
        plan: &Plan,
        decision: Decision,
        verdict: Option<Verdict>,
        modeled: bool,
    ) -> Decision {
        let device = task.origin.device.clone();
        let mut verdict = verdict;
        // The home's words gave the phrase to the Workshop with its shape.
        if let Some(found) = decision.found.as_ref().filter(|found| found.card.kind == CardKind::Workshop) {
            verdict.get_or_insert_with(|| by_words(&found.how));
        }
        let named = decision.found.as_ref().is_some_and(|found| {
            found.card.kind != CardKind::Workshop && matches!(found.step, Step::Address | Step::Words | Step::Hands)
        });
        match verdict.filter(|_| !named) {
            Some(verdict) => {
                lock(&self.verdicts).insert(device.clone(), (verdict.shaped.clone(), now_ms()));
                let shape = verdict.shaped.shape;
                if shape.built() {
                    let late = self.late(&device);
                    let step = if verdict.by == By::Words { Step::Words } else { Step::Model };
                    let found = Found::of(&Card::workshop(), Some(shape.as_str()), step, verdict.p);
                    let modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
                    let act = policy::act_shape(&found, &modes, late);
                    let acted = self.act_shaped(task, thread, tell, &plan.id, &verdict, act, late);
                    self.write_shape(plan, &verdict, acted);
                    tracing::info!(target: "dispatch", "{}: the Workshop, {} by {} — {acted}", plan.id, shape.as_str(), step.as_str());
                    return Decision { id: plan.id.clone(), found: Some(found), act };
                }
                if shape == Shape::Card {
                    tell(note(
                        "This is a one-time look, not a thing to make: answer with show_card in the chat, not with \
                         work_start.",
                    ));
                }
                self.write_shape(plan, &verdict, if shape == Shape::Card { "acted" } else { "default" });
            }
            None if modeled => {
                if let Some(journal) = self.sense.journal() {
                    journal.acted(Kind::Shape, &plan.id, "default");
                }
            }
            None => {}
        }
        self.act_route(task, thread, tell, decision)
    }

    /// The journal's `acted` of a verdict: on the model's row, or a row of its own by the home's words.
    fn write_shape(&self, plan: &Plan, verdict: &Verdict, acted: &str) {
        let Some(journal) = self.sense.journal() else { return };
        if verdict.by != By::Words {
            journal.acted(Kind::Shape, &plan.id, acted);
            return;
        }
        let pick = verdict.shaped.shape.as_str().to_string();
        let answer = Answer {
            p: vec![(pick.clone(), 1.0)],
            pick: Some(pick),
            by: By::Words,
            ms: 0,
            detail: Some(verdict.detail()),
        };
        journal.write(&plan.shape, &plan.shape.language(), &answer, false, Some(acted));
    }

    /// What the route's pick does beside Thinking, as before the shapes.
    fn act_route(&self, task: &Task, thread: Option<String>, tell: &Tell, decision: Decision) -> Decision {
        let Some(found) = decision.found.clone() else { return decision };
        // The hands and Thinking itself: Thinking's own steps take them as today.
        if matches!(found.card.kind, CardKind::Hands | CardKind::Thinking | CardKind::Workshop) {
            return decision;
        }
        let title = found.card.title.clone();
        match decision.act {
            Act::Go => {
                if let Some(work) = self.begin(task, &found, thread, &decision) {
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
                if self.ask_live(task, &found, thread, &decision) {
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

    /// What is done with a shape the Workshop makes: begun, asked, or a hint for Thinking. What the journal says of it.
    #[allow(clippy::too_many_arguments)]
    fn act_shaped(
        &self,
        task: &Task,
        thread: Option<String>,
        tell: &Tell,
        id: &str,
        verdict: &Verdict,
        act: Act,
        late: bool,
    ) -> &'static str {
        let shaped = &verdict.shaped;
        let shape = shaped.shape.as_str();
        let what = shape_in_words(shaped.shape);
        match act {
            Act::Go => {
                if let Some(title) = self.begin_shaped(task, thread, id, shaped) {
                    tell(note(&format!(
                        "This was given to the Workshop: it makes {what} «{title}» and says when it is ready. Do not \
                         start it again. Tell the person in a few words that it is being made."
                    )));
                }
                "acted"
            }
            Act::Ask => {
                if !self.ask_shape(task, shaped, thread, id, late) {
                    return "default";
                }
                if late {
                    tell(note(&format!(
                        "The person is asked in the chat whether to make this as {what}. If they say yes, start it \
                         with work_start and shape «{shape}»."
                    )));
                    return "late";
                }
                tell(note(&format!(
                    "The person is asked in the chat whether to make this as {what}. Do not start it yourself: \
                     answer briefly."
                )));
                "asked"
            }
            Act::Hint => {
                let why = verdict.why.as_deref().map(|why| format!(" ({why})")).unwrap_or_default();
                tell(note(&format!(
                    "This may be best made as {what}{why}. If it fits, start it with work_start and shape «{shape}»."
                )));
                if late {
                    "late"
                } else {
                    "hint"
                }
            }
            Act::Default => "default",
        }
    }

    /// A thing begun beside Thinking: its title. A thing alike made lately: the layer's own question «Поправить … или
    /// новую?» is the turn's answer.
    fn begin_shaped(&self, task: &Task, thread: Option<String>, id: &str, shaped: &Shaped) -> Option<String> {
        let talk = self.talk.upgrade()?;
        let device = task.origin.device.clone();
        let origin = task.origin.clone().in_thread(thread);
        let pack = crate::talk::pack::of(talk.lang(&device));
        match make(&talk, origin, &task.text, shaped, false) {
            Ok((work, _)) => {
                lock(&self.begun).insert(device, (work.id.clone(), now_ms()));
                lock(&self.works).insert(work.id.clone(), (id.to_string(), Kind::Shape));
                Some(work.title)
            }
            Err(refusal @ Refusal::Similar { .. }) => {
                lock(&self.asking).insert(device, (now_ms(), refusal.for_person(pack)));
                None
            }
            Err(refusal) => {
                tracing::info!(target: "dispatch", "{id}: the Workshop did not take it: {refusal:?}");
                None
            }
        }
    }

    /// The question «…Делать?» of a shape: the line in the person's chat with «Да», «Нет», «Всегда так», the phrase
    /// written down as an event that waits for the answer, and the device's own question, so «да» said aloud answers
    /// it. On time it is the turn's answer; late, only the chat's line (on a speaker, said when the device is free).
    fn ask_shape(&self, task: &Task, shaped: &Shaped, thread: Option<String>, id: &str, late: bool) -> bool {
        let (Some(inbox), Some(outbox), Some(talk), Some(thread)) =
            (self.inbox.upgrade(), self.outbox.upgrade(), self.talk.upgrade(), thread)
        else {
            return false;
        };
        let device = task.origin.device.clone();
        // Late, and the turn began a thing of its own already: no question after it.
        if late && talk.works().all(Some(&device), None).iter().any(|work| work.started_at >= task.at) {
            tracing::info!(target: "dispatch", "{id}: not asked, the turn began a thing already");
            return false;
        }
        let key = keys::thread(&thread);
        let text = shape_question(shaped);
        let mut item = NewItem::new(&key, sources::DISPATCH, Why::Question, Urgency::Now, &text)
            .person(task.person.as_deref())
            .until(now_ms() + ASK_MS)
            .card(json!({ "ask": id, "shape": shaped.shape.as_str() }))
            .idem(&format!("ask:{id}"));
        if !(late && task.speaker) {
            item = item.channel(Channel::Chat);
        }
        let line = match outbox.put(item) {
            Ok(line) => line,
            Err(outcome) => {
                tracing::info!(target: "dispatch", "the question of {id} not put: {outcome:?}");
                return false;
            }
        };
        let asked = Asked {
            id: id.to_string(),
            card: WORKSHOP.to_string(),
            how: shaped.shape.as_str().to_string(),
            line,
            live: true,
            person: task.person.clone(),
            shape: Some(shaped.clone()),
            origin: Some(task.origin.clone().in_thread(Some(thread))),
        };
        let root = task.person.as_deref().map(|person| format!("person-{person}")).unwrap_or_else(|| "home".into());
        let event = NewEvent::message(&key, crate::inbox::sources::PERSON, &root, &task.text)
            .body(json!({ "text": task.text, NOTE: asked.value() }))
            .idem(&format!("ask:{id}"));
        if !matches!(inbox.put_waiting(event, id, now_ms() + ASK_MS), Put::Written(_)) {
            return false;
        }
        talk.ask_shape(&device, id, &text);
        if !late {
            lock(&self.asking).insert(device, (now_ms(), text));
        }
        true
    }

    /// A work begun beside Thinking: what the person's words named, or a sure pick in the full mode. Its title.
    fn begin(&self, task: &Task, found: &Found, thread: Option<String>, decision: &Decision) -> Option<String> {
        let talk = self.talk.upgrade()?;
        let origin = task.origin.clone().in_thread(thread);
        match talk.start_own(origin, &found.card.id, &task.text, None) {
            Ok(work) => {
                lock(&self.begun).insert(task.origin.device.clone(), (work.id.clone(), now_ms()));
                lock(&self.works).insert(work.id.clone(), (decision.id.clone(), Kind::Route));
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
            shape: None,
            origin: None,
        };
        let root = task.person.as_deref().map(|person| format!("person-{person}")).unwrap_or_else(|| "home".into());
        let event = NewEvent::message(&key, crate::inbox::sources::PERSON, &root, &task.text)
            .body(json!({ "text": task.text, NOTE: asked.value() }))
            .idem(&format!("ask:{}", decision.id));
        matches!(inbox.put_waiting(event, &decision.id, now_ms() + ASK_MS), Put::Written(_))
    }

    /// «Чутьё» `command` beside Thinking: a short phrase no pattern took, against the server commands that fit here and
    /// the panel's phrases on screen. Before the first word its words are the turn's answer; later it still acts, and
    /// Thinking's next round hears so. The screen goes with it: its receiver closes when this ends.
    async fn command_now(&self, task: &Task, id: &str, thread: Option<String>, screen: Option<Screen>, tell: &Tell) {
        let Some(talk) = self.talk.upgrade() else { return };
        let phrases = screen.as_ref().map(|screen| screen.phrases.clone()).unwrap_or_default();
        let offered = self.offers(&talk, task, screen.is_some());
        if offered.is_empty() && phrases.is_empty() {
            return;
        }
        let question = command::question(&task.text, &offered, &phrases, id, task.lang.as_deref());
        let answer = self.sense.ask_async(&question).await;
        let journal = self.sense.journal();
        let Some(picked) = command::picked(answer.pick.as_deref(), answer.detail.as_ref(), &offered, &phrases) else {
            if let Some(journal) = journal {
                journal.acted(Kind::Command, id, "default");
            }
            return;
        };
        let device = task.origin.device.clone();
        let said = match &picked {
            Picked::Panel(action) => {
                if let Some(screen) = &screen {
                    let _ = screen.actions.send(action.clone());
                }
                String::new()
            }
            Picked::Server { key, name } => {
                let heard = match (key.as_str(), name) {
                    ("chat.desk", Some(name)) => Heard::ProjectDesk { name: name.clone() },
                    (key, _) => match key.strip_prefix("chat.places.") {
                        Some(place) => Heard::Place { place: place.to_string() },
                        None => return,
                    },
                };
                let origin = task.origin.clone().in_thread(thread);
                TalkRules::new(&talk).act(heard, origin).await.unwrap_or_default()
            }
        };
        // Before the first word, its words are the turn's answer; after it, Thinking hears it was done.
        let late = {
            let passed = lock(&self.passed);
            let late = passed.contains_key(&device);
            if !late {
                lock(&self.took).insert(device.clone(), (said.clone(), now_ms()));
            }
            late
        };
        if late {
            let done = match &picked {
                Picked::Panel(action) => phrases
                    .iter()
                    .find(|phrase| phrase.id == *action)
                    .map(|phrase| format!("the panel did «{}»", phrase.words))
                    .unwrap_or_default(),
                Picked::Server { .. } => format!("«{said}»"),
            };
            tell(note(&format!(
                "The person's phrase was a command and is done already: {done}. Do not do it again; just confirm in a \
                 few words."
            )));
        }
        if let Some(journal) = journal {
            journal.acted(Kind::Command, id, if late { "late" } else { "acted" });
        }
        tracing::info!(target: "dispatch", "{id}: command {picked:?} in {} ms{}", answer.ms, if late { ", late" } else { "" });
    }

    /// The server commands that fit here, each with one example in the phrase's language: a project's desk when the
    /// person sees projects, the panel's places when a panel sent the phrase. Only small things: open, show.
    fn offers(&self, talk: &Arc<TalkLayer>, task: &Task, panel: bool) -> Vec<command::Offered> {
        let pack = match task.lang.as_deref() {
            Some(code) => crate::talk::pack::of(code),
            None => crate::talk::pack::of(talk.lang(&task.origin.device)),
        };
        let example = |key: &str| pack.examples.0.get(key).and_then(|examples| examples.first()).cloned();
        let mut offered = Vec::new();
        if let Some(chat) = talk.chat() {
            let principal = (self.people)(task.person.as_deref());
            let projects: Vec<String> = chat
                .threads_of(&principal)
                .unwrap_or_default()
                .into_iter()
                .filter(|thread| thread.kind == crate::talk::threads::ThreadKind::Project && !thread.archived)
                .map(|thread| thread.title)
                .collect();
            if let Some(example) = example("chat.desk").filter(|_| !projects.is_empty()) {
                offered.push(command::Offered { key: "chat.desk".into(), example, names: projects });
            }
        }
        if panel {
            for (place, _) in pack.chat.say.places {
                let key = format!("chat.places.{place}");
                if let Some(example) = example(&key) {
                    offered.push(command::Offered { key, example, names: Vec::new() });
                }
            }
        }
        offered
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
            let asked = inbox.done_with(&format!("work {work}")).iter().find_map(Asked::of)?;
            Some((asked.id, if asked.shape.is_some() { Kind::Shape } else { Kind::Route }))
        });
        if let (Some((decision, kind)), Some(journal)) = (decision, self.sense.journal()) {
            journal.outcome(kind, &decision, "stopped");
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
            speaker: false,
            at: now_ms(),
        })
    }

    /// The answer the batch waited for: the journal gets it, and the batch goes on. A shape's thing was begun on the
    /// answer itself (`settle_ask`): the batch is done.
    fn answered(&self, turn: &Turn, asked: &Asked) -> Pick {
        let answer = turn.answer().unwrap_or("none");
        let kind = if asked.shape.is_some() { Kind::Shape } else { Kind::Route };
        if let Some(journal) = self.sense.journal() {
            journal.outcome(kind, &asked.id, answer);
        }
        if asked.shape.is_some() {
            return Pick::Executor { id: ANSWERED.to_string(), how: None };
        }
        match answer {
            "yes" | "always" => Pick::Executor { id: asked.card.clone(), how: Some(asked.how.clone()) },
            _ if asked.live => Pick::Executor { id: ANSWERED.to_string(), how: None },
            _ => thinking(),
        }
    }

    /// A shape Thinking's `work_start` named (desk, app, service): with no more than its name, «Чутьё» `shape` is asked
    /// for the rest (the recipe, a desk's set); then the policy, as beside the phrase.
    async fn named_now(&self, origin: Origin, brief: String, shaped: Shaped) -> Result<String, Refusal> {
        let talk = self.talk.upgrade().ok_or_else(|| Refusal::Failed("the talk is not running".into()))?;
        let device = origin.device.clone();
        let task = Task {
            text: brief.trim().to_string(),
            origin: origin.clone(),
            person: origin.who.clone(),
            lang: origin.language.clone(),
            live: true,
            timer: false,
            speaker: false,
            at: now_ms(),
        };
        let id = format!("d-{}", random_hex(6));
        let mut shaped = shaped;
        let mut verdict = Verdict { shaped: shaped.clone(), p: 1.0, by: By::Model, why: None };
        let bare = shaped.recipe.is_none() && shaped.set.is_empty() && shaped.missing.is_empty();
        if bare && self.settings.get(&DISPATCH_STEPS, None).unwrap_or_default().model {
            let principal = (self.people)(task.person.as_deref());
            let facts = self.facts(&principal);
            let mut question = Question::new(Kind::Shape, &crate::inbox::cut(&task.text, 1000));
            question.lang = task.lang.clone();
            question.deadline_ms = Some(SHAPE_MS);
            question.about = Some(id.clone());
            question.state.data = json!({ "builder": true, "named": shaped.shape.as_str() });
            self.model_part(&mut question, origin.thread.as_deref(), &facts);
            let answer = self.sense.ask_async(&question).await;
            if let Some(found) = Verdict::of(&answer, &facts).filter(|found| found.shaped.shape == shaped.shape) {
                shaped = Shaped { by: shaped.by.clone(), ..found.shaped.clone() };
                verdict = Verdict { shaped: shaped.clone(), ..found };
            }
        }
        let found = Found::of(&Card::workshop(), Some(shaped.shape.as_str()), Step::Model, verdict.p);
        let modes = self.settings.get(&DISPATCH_MODE, None).unwrap_or_default();
        let journal = self.sense.journal();
        match policy::act_shape(&found, &modes, false) {
            Act::Ask if self.ask_shape(&task, &shaped, origin.thread.clone(), &id, false) => {
                if let Some(journal) = journal {
                    journal.acted(Kind::Shape, &id, "asked");
                }
                Ok(format!(
                    "Not started: the person is asked in the chat: «{}» Tell them so in a few words and wait for the \
                     answer.",
                    shape_question(&shaped)
                ))
            }
            _ => {
                let (work, said) = make(&talk, origin, &task.text, &shaped, false)?;
                lock(&self.begun).insert(device, (work.id.clone(), now_ms()));
                lock(&self.works).insert(work.id.clone(), (id.clone(), Kind::Shape));
                if let Some(journal) = journal {
                    journal.acted(Kind::Shape, &id, "acted");
                }
                Ok(said)
            }
        }
    }
}

/// A thing of a shape begun: a desk's set one after another, else one work with the shape's note.
fn make(talk: &TalkLayer, origin: Origin, brief: &str, shaped: &Shaped, new: bool) -> Result<(Work, String), Refusal> {
    match shaped.shape {
        Shape::Desk => talk.start_set(origin, brief, shaped),
        _ => talk.start_shaped(origin, brief, Some(Face::Widget), None, new, shaped),
    }
}

/// A shape the home's words named.
fn by_words(how: &str) -> Verdict {
    let shape = Shape::parse(how).filter(|shape| shape.built()).unwrap_or_default();
    Verdict { shaped: Shaped { by: Some("words".into()), ..Shaped::of(shape) }, p: 1.0, by: By::Words, why: None }
}

/// The words said with «да» to a desk's question, as its data: «да, из кассы» — «из кассы». None: only the «да».
fn data_of(said: &str) -> Option<String> {
    let rest: Vec<&str> = said.split_whitespace().skip(1).collect();
    let data = rest.join(" ");
    let data = data.trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace());
    (rest.len() >= 2 && !data.is_empty()).then(|| data.chars().take(120).collect())
}

/// A shape for Thinking's hints, in English.
fn shape_in_words(shape: Shape) -> &'static str {
    match shape {
        Shape::Widget => "a widget",
        Shape::Desk => "a desk of several widgets",
        Shape::App => "an app with a window",
        Shape::Service => "a service that runs on a schedule",
        Shape::Card => "a one-time card",
        Shape::Agent => "a long task for an agent",
    }
}

/// The question «…Делать?» of a shape, in the person's chat and aloud.
pub fn shape_question(shaped: &Shaped) -> String {
    let source = || match shaped.data.as_deref() {
        Some(data) => crate::tr!("Данные возьму из {data}.", data = data),
        None => crate::tr!("Откуда брать данные? Скажите, или начну с примерных."),
    };
    match shaped.shape {
        Shape::App => crate::tr!("Это лучше сделать приложением. Делать?"),
        Shape::Service => {
            crate::tr!("Это лучше сделать службой: она будет работать сама, по расписанию, даже без окна. Делать?")
        }
        Shape::Desk if !shaped.set.is_empty() => {
            let titles: Vec<String> = shaped.set.iter().map(|item| in_sentence(&item.title)).collect();
            crate::tr!(
                "Сделаю {n}: {list}. {source} Делать?",
                n = widgets(shaped.set.len()),
                list = list_of(&titles),
                source = source()
            )
        }
        Shape::Desk => crate::tr!("Сделаю рабочую панель. {source} Делать?", source = source()),
        _ => crate::tr!("Это лучше сделать виджетом. Делать?"),
    }
}

impl ShapeDesk for Dispatch {
    fn verdict(&self, device: &str) -> Option<Shaped> {
        let verdicts = lock(&self.verdicts);
        let (shaped, at) = verdicts.get(device)?;
        (now_ms().saturating_sub(*at) < BEGUN_MS).then(|| shaped.clone())
    }

    fn named(&self, origin: Origin, brief: String, shaped: Shaped) -> BoxFuture<'static, Result<String, Refusal>> {
        let me = self.me.clone();
        Box::pin(async move {
            let me = me.upgrade().ok_or_else(|| Refusal::Failed("«Распределитель» is not running".into()))?;
            me.named_now(origin, brief, shaped).await
        })
    }

    fn answer(&self, _origin: &Origin, ask: &str, yes: bool, said: &str) -> Option<String> {
        let inbox = self.inbox.upgrade()?;
        let waiting = inbox.waiting_of(ask);
        let asked = waiting.iter().find_map(Asked::of).filter(|asked| asked.shape.is_some())?;
        self.settle_ask(&inbox, &waiting, &asked, if yes { "yes" } else { "no" }, said).ok().flatten()
    }

    fn open(&self, device: &str) -> Option<(String, Shape)> {
        let talk = self.talk.upgrade()?;
        let question = talk.asked.open(device).filter(|question| question.kind == crate::talk::asked::Kind::Shape)?;
        let inbox = self.inbox.upgrade()?;
        let asked = inbox.waiting_of(&question.work).iter().find_map(Asked::of)?;
        Some((question.work, asked.shape?.shape))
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
                    shape: None,
                    origin: None,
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
