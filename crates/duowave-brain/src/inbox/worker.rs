//! The worker (docs/plans/always-on.md, section 3): one task at the centre. It wakes on the inbox's signal and on a
//! 15 s tick. For each key with pending events and no turn running it takes the batch and picks who answers:
//! - the executor the events name, or the conversation's own (a project bound to the agent), or the app of an app's
//!   event — no question;
//! - otherwise «Распределитель» (the `Picker`), and with none the default, Thinking.
//!
//! One turn per key: events of a busy key wait and go together into the next turn. At most 2 turns at once on a
//! station, 4 on a computer; each executor keeps its own limits. A turn has 10 minutes: longer jobs are works. The live
//! lane has the right of way: `live(key)` stops the key's background turn at its next step, and its events go back for
//! the next turn with no try counted.
//!
//! A turn whose executor runs on a computer of the home that sleeps (a Турбо) waits for it: the `Sleeper` wakes it
//! first (docs/plans/always-on.md, section 12). Not awake in time, the events wait with no try counted.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use super::{keys, Event, Inbox};
use crate::utils::time::now_ms;

/// Turns at once on a station.
pub const TURNS_STATION: usize = 2;
/// Turns at once on a computer.
pub const TURNS_COMPUTER: usize = 4;
/// A turn's time: longer jobs are works.
pub const TURN_LIMIT: Duration = Duration::from_secs(600);
/// The worker looks at the inbox at least this often, besides its signal.
const TICK: Duration = Duration::from_secs(15);
/// The default executor, when nothing names one and nobody picks: our Thinking.
pub const THINKING: &str = "thinking";
/// An app's events go to its code.
pub const APP: &str = "app";
/// Why events wait for a computer of the home that sleeps.
pub const ASLEEP: &str = "asleep";

/// A turn: the events of one key, merged.
#[derive(Debug, Clone)]
pub struct Turn {
    pub key: String,
    pub events: Vec<Event>,
    /// The chain's root: the first event's.
    pub root: String,
    /// The longest chain among the events.
    pub hops: u32,
    /// Who answers it.
    pub executor: String,
    /// How «Распределитель» said to do it: `now`, `work`, `watch`. None: the executor's own way.
    pub how: Option<String>,
}

impl Turn {
    pub fn of(key: &str, events: Vec<Event>) -> Turn {
        let root = events.first().map(|event| event.root.clone()).unwrap_or_else(|| "system".to_string());
        let hops = events.iter().map(|event| event.hops).max().unwrap_or(0);
        Turn { key: key.to_string(), events, root, hops, executor: String::new(), how: None }
    }

    pub fn ids(&self) -> Vec<String> {
        self.events.iter().map(|event| event.id.clone()).collect()
    }

    /// The executor the events name, if any does.
    pub fn named(&self) -> Option<&str> {
        self.events.iter().find_map(|event| event.executor.as_deref()).filter(|name| !name.is_empty())
    }

    /// The events in one text, in order, each with its time and source, as a chat glues «привет» and «как дела»
    /// together. One event: its words alone.
    pub fn merged(&self) -> String {
        if self.events.len() == 1 {
            return self.events[0].text();
        }
        self.events
            .iter()
            .map(|event| {
                let at = chrono::DateTime::from_timestamp_millis(event.created_at as i64)
                    .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
                    .unwrap_or_default();
                let from = event.from().map(|from| format!(", {from}")).unwrap_or_default();
                format!("[{at}, {}{from}] {}", event.source, event.text())
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The person's answer to «Распределитель»'s question, when the batch waited for one: `yes`, `no`, `always`,
    /// `none` (no answer in time).
    pub fn answer(&self) -> Option<&str> {
        self.events.iter().find_map(|event| event.result.as_deref()?.strip_prefix("answer:"))
    }
}

/// What a turn ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Done: what it did, short.
    Done(String),
    /// An error worth another try.
    Retry(String),
    /// An error no try mends.
    Fail(String),
    /// The live lane took the key: the events go back, no try counted.
    GivenBack,
    /// The person is asked: the events wait for the answer, at most until `until`.
    Waiting { reason: String, until: u64 },
    /// What the turn needs is not there now (a computer asleep): the events wait until `until`, no try counted.
    Later { reason: String, until: u64 },
}

/// What answers a turn: our Thinking, the own agent, an app's code, a work system.
#[async_trait]
pub trait Executor: Send + Sync {
    /// Runs the turn. `stop` is cancelled when the live lane takes the key or the gateway closes: the executor stops
    /// at its next step, never inside a tool call, and answers `GivenBack`.
    async fn turn(&self, turn: Turn, stop: CancellationToken) -> Ended;
}

/// The computer of the home a turn's executor runs on, woken when it sleeps (docs/plans/always-on.md, section 12).
#[async_trait]
pub trait Sleeper: Send + Sync {
    /// Wakes the computer the turn needs when it sleeps, and waits for it. None: nothing to wake, or awake now. Some:
    /// it did not wake, and the events wait until then.
    async fn wake_for(&self, turn: &Turn) -> Option<u64>;
}

/// Who answers a turn whose events name nobody: «Распределитель» (dispatch).
#[async_trait]
pub trait Picker: Send + Sync {
    async fn pick(&self, turn: &Turn) -> Pick;
}

/// «Распределитель»'s pick for a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// This executor, this way.
    Executor { id: String, how: Option<String> },
    /// The person is asked first: the batch waits for the answer.
    Ask { reason: String, until: u64 },
}

/// The conversation's own executor: a project bound to the agent answers its own chat.
pub type OwnerOf = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
/// A line to the person when events were given up: «Не получилось разобрать сообщение из Telegram. Вот оно.»
pub type GaveUp = Arc<dyn Fn(&[Event]) + Send + Sync>;
/// A turn ended: the clock moves its timers (their `last`, their failures in a row).
pub type Settled = Arc<dyn Fn(&Turn, &Ended) + Send + Sync>;

pub struct Worker {
    inbox: Arc<Inbox>,
    executors: RwLock<HashMap<String, Arc<dyn Executor>>>,
    picker: RwLock<Option<Arc<dyn Picker>>>,
    owner_of: RwLock<Option<OwnerOf>>,
    gave_up: RwLock<Option<GaveUp>>,
    settled: RwLock<Option<Settled>>,
    sleeper: RwLock<Option<Arc<dyn Sleeper>>>,
    running: Mutex<HashMap<String, CancellationToken>>,
    limit: usize,
    cancel: CancellationToken,
}

impl Worker {
    pub fn new(inbox: Arc<Inbox>, station: bool) -> Arc<Worker> {
        Arc::new(Worker {
            inbox,
            executors: RwLock::new(HashMap::new()),
            picker: RwLock::new(None),
            owner_of: RwLock::new(None),
            gave_up: RwLock::new(None),
            settled: RwLock::new(None),
            sleeper: RwLock::new(None),
            running: Mutex::new(HashMap::new()),
            limit: if station { TURNS_STATION } else { TURNS_COMPUTER },
            cancel: CancellationToken::new(),
        })
    }

    pub fn inbox(&self) -> &Arc<Inbox> {
        &self.inbox
    }

    /// An executor by its id: `thinking`, `agent`, `app`, a work system's id. An event naming `agent-<id>` reaches
    /// `agent-<id>` when it is registered, else `agent`.
    pub fn register(&self, id: &str, executor: Arc<dyn Executor>) {
        write(&self.executors).insert(id.to_string(), executor);
    }

    pub fn set_picker(&self, picker: Arc<dyn Picker>) {
        *write(&self.picker) = Some(picker);
    }

    pub fn set_owner_of(&self, owner_of: OwnerOf) {
        *write(&self.owner_of) = Some(owner_of);
    }

    pub fn set_gave_up(&self, gave_up: GaveUp) {
        *write(&self.gave_up) = Some(gave_up);
    }

    pub fn set_settled(&self, settled: Settled) {
        *write(&self.settled) = Some(settled);
    }

    pub fn set_sleeper(&self, sleeper: Arc<dyn Sleeper>) {
        *write(&self.sleeper) = Some(sleeper);
    }

    /// Whether an executor answers this id.
    pub fn knows(&self, id: &str) -> bool {
        self.executor(id).is_some()
    }

    fn executor(&self, id: &str) -> Option<Arc<dyn Executor>> {
        let executors = read(&self.executors);
        if let Some(executor) = executors.get(id) {
            return Some(executor.clone());
        }
        let family = id.split_once('-').map(|(family, _)| family).unwrap_or(id);
        executors.get(family).cloned()
    }

    /// The loop: now, then on each signal and each tick, until the gateway closes.
    pub fn start(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let signal = self.inbox.signal();
        let cancel = self.cancel.clone();
        tokio::spawn(async move {
            loop {
                match me.upgrade() {
                    Some(worker) => worker.round(now_ms()),
                    None => break,
                };
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = signal.notified() => {}
                    _ = tokio::time::sleep(TICK) => {}
                }
            }
        });
    }

    /// The gateway closes: running turns stop at their next step.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// One look at the inbox: a turn for each ready key, while there is room. None while a move of the hub holds the
    /// home: the events wait for whoever is the hub after it.
    pub fn round(self: &Arc<Self>, now: u64) -> usize {
        if self.inbox.db().held() {
            return 0;
        }
        self.inbox.wake_waiting(now);
        let mut started = 0;
        for key in self.inbox.ready_keys(now) {
            if lock(&self.running).len() >= self.limit {
                break;
            }
            if lock(&self.running).contains_key(&key) {
                continue;
            }
            let events = self.inbox.take(&key, now);
            if events.is_empty() {
                continue;
            }
            self.spawn_turn(Turn::of(&key, events));
            started += 1;
        }
        started
    }

    /// Turns running now: their keys.
    pub fn running(&self) -> Vec<String> {
        lock(&self.running).keys().cloned().collect()
    }

    /// The live lane took this key (a phrase said or typed in its conversation): its background turn stops at its
    /// next step, and its events go back for the next turn.
    pub fn live(&self, key: &str) -> bool {
        match lock(&self.running).get(key) {
            Some(stop) => {
                stop.cancel();
                true
            }
            None => false,
        }
    }

    fn spawn_turn(self: &Arc<Self>, turn: Turn) {
        let stop = self.cancel.child_token();
        lock(&self.running).insert(turn.key.clone(), stop.clone());
        let me = self.clone();
        // The turn runs in the course its first event began (docs/plans/course-and-lessons.md): its requests, works
        // and model calls carry it.
        let course = turn.events.iter().find_map(|event| event.course.clone());
        let course = crate::course::course_or_new(course.as_deref());
        tokio::spawn(async move {
            let key = turn.key.clone();
            let (turn, ended) = crate::course::scope(course, me.run(turn, stop)).await;
            me.settle(&turn, ended);
            lock(&me.running).remove(&key);
            me.inbox.signal().notify_one();
        });
    }

    /// Picks who answers, then runs the turn within its time.
    pub async fn run(&self, mut turn: Turn, stop: CancellationToken) -> (Turn, Ended) {
        match self.who(&turn).await {
            Pick::Executor { id, how } => {
                turn.executor = id;
                turn.how = how;
                self.course_route(&turn);
            }
            Pick::Ask { reason, until } => return (turn, Ended::Waiting { reason, until }),
        }
        let Some(executor) = self.executor(&turn.executor) else {
            let error = format!("no executor «{}»", turn.executor);
            return (turn, Ended::Fail(error));
        };
        // Its computer sleeps: woken first; the live lane or the gateway's close stops the wait as it stops a turn.
        let sleeper = read(&self.sleeper).clone();
        if let Some(sleeper) = sleeper {
            tokio::select! {
                woken = sleeper.wake_for(&turn) => {
                    if let Some(until) = woken {
                        return (turn, Ended::Later { reason: ASLEEP.to_string(), until });
                    }
                }
                _ = stop.cancelled() => return (turn, Ended::GivenBack),
            }
        }
        tracing::info!(target: "inbox", "a turn of {} with {} event(s) goes to {}", turn.key, turn.events.len(), turn.executor);
        let ended = match tokio::time::timeout(TURN_LIMIT, executor.turn(turn.clone(), stop.clone())).await {
            Ok(ended) => ended,
            Err(_) => {
                stop.cancel();
                Ended::Retry("the turn took over 10 minutes".to_string())
            }
        };
        if stop.is_cancelled() && !self.cancel.is_cancelled() && matches!(ended, Ended::Retry(_)) {
            // Stopped by the live lane while it failed: the events still go back whole.
            return (turn, Ended::GivenBack);
        }
        (turn, ended)
    }

    /// «Распределитель»'s pick as a `route` event: guessed when it chose, seen when the events named the executor.
    fn course_route(&self, turn: &Turn) {
        use crate::course::{self, kinds, Event, How};
        let named = turn.named() == Some(turn.executor.as_str());
        let course = course::current().unwrap_or_else(|| course::NONE.into());
        self.inbox.db().course().write(
            Event::new(course, kinds::ROUTE, course::DUOWAVE, if named { How::Seen } else { How::Guessed }).data(
                serde_json::json!({ "key": turn.key, "executor": turn.executor, "how": turn.how, "events": turn.events.len() }),
            ),
        );
    }

    /// Who answers: the named executor, the conversation's own, the app of an app's event, then «Распределитель», then
    /// Thinking.
    async fn who(&self, turn: &Turn) -> Pick {
        if let Some(named) = turn.named() {
            if self.knows(named) {
                return Pick::Executor { id: named.to_string(), how: None };
            }
            tracing::info!(target: "inbox", "the events of {} name «{named}», which is not here: picked anew", turn.key);
        }
        let owner = read(&self.owner_of).clone();
        if let Some(own) = owner.and_then(|owner_of| owner_of(&turn.key)) {
            if self.knows(&own) {
                return Pick::Executor { id: own, how: None };
            }
        }
        if keys::app_of(&turn.key).is_some() && self.knows(APP) {
            return Pick::Executor { id: APP.to_string(), how: None };
        }
        let picker = read(&self.picker).clone();
        match picker {
            Some(picker) => match picker.pick(turn).await {
                Pick::Executor { id, how } if self.knows(&id) => Pick::Executor { id, how },
                Pick::Executor { id, .. } => {
                    tracing::info!(target: "inbox", "«Распределитель» picked «{id}», which is not here: Thinking takes it");
                    Pick::Executor { id: THINKING.to_string(), how: None }
                }
                ask => ask,
            },
            None => Pick::Executor { id: THINKING.to_string(), how: None },
        }
    }

    /// What the turn's end does to its rows.
    pub fn settle(&self, turn: &Turn, ended: Ended) {
        let settled = read(&self.settled).clone();
        if let Some(settled) = settled {
            settled(turn, &ended);
        }
        let ids = turn.ids();
        let given_up = match ended {
            Ended::Done(result) => {
                self.inbox.finish(&ids, &result);
                Vec::new()
            }
            Ended::Retry(error) => {
                let now = now_ms();
                let failed = self.inbox.fail(&ids, &error, now);
                match failed.next_at {
                    Some(next) => tracing::info!(
                        target: "inbox",
                        "a turn of {} failed (try {}): {error}; the next try in {} s",
                        turn.key,
                        failed.tries,
                        next.saturating_sub(now) / 1000
                    ),
                    None => tracing::info!(
                        target: "inbox",
                        "a turn of {} failed (try {}): {error}; no tries left",
                        turn.key,
                        failed.tries
                    ),
                }
                failed.given_up
            }
            Ended::Fail(error) => {
                tracing::info!(target: "inbox", "a turn of {} failed for good: {error}", turn.key);
                self.inbox.give_up(&ids, &error, now_ms())
            }
            Ended::GivenBack => {
                self.inbox.give_back(&ids);
                Vec::new()
            }
            Ended::Waiting { reason, until } => {
                self.inbox.wait(&ids, &reason, until);
                Vec::new()
            }
            Ended::Later { reason, until } => {
                tracing::info!(target: "inbox", "a turn of {} waits ({reason})", turn.key);
                self.inbox.later(&ids, &reason, until);
                Vec::new()
            }
        };
        if !given_up.is_empty() {
            let gave_up = read(&self.gave_up).clone();
            if let Some(gave_up) = gave_up {
                gave_up(&given_up);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::inbox::{NewEvent, RowState};
    use crate::storage::Db;

    /// Answers each turn with its merged text, after `wait`.
    struct Echo {
        turns: Mutex<Vec<String>>,
        wait: Duration,
        calls: AtomicUsize,
    }

    #[async_trait]
    impl Executor for Echo {
        async fn turn(&self, turn: Turn, stop: CancellationToken) -> Ended {
            self.calls.fetch_add(1, Ordering::SeqCst);
            tokio::select! {
                _ = stop.cancelled() => return Ended::GivenBack,
                _ = tokio::time::sleep(self.wait) => {}
            }
            lock(&self.turns).push(turn.merged());
            Ended::Done("said".to_string())
        }
    }

    fn echo(wait: Duration) -> Arc<Echo> {
        Arc::new(Echo { turns: Mutex::new(Vec::new()), wait, calls: AtomicUsize::new(0) })
    }

    async fn settled(worker: &Arc<Worker>) {
        for _ in 0..200 {
            if worker.running().is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the turns did not end");
    }

    #[tokio::test]
    async fn a_message_that_comes_during_a_turn_waits_and_goes_with_the_next_one() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        let thinking = echo(Duration::from_millis(50));
        worker.register(THINKING, thinking.clone());
        inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "привет"));
        assert_eq!(worker.round(now_ms()), 1);
        // Two more come while the first turn runs: they wait.
        inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "как дела"));
        inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "ты тут?"));
        assert_eq!(worker.round(now_ms()), 0, "one turn per key");
        settled(&worker).await;
        assert_eq!(worker.round(now_ms()), 1);
        settled(&worker).await;
        let turns = lock(&thinking.turns).clone();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0], "привет");
        assert!(turns[1].contains("как дела") && turns[1].contains("ты тут?"), "{}", turns[1]);
        assert!(inbox.list(None, 10).iter().all(|event| event.state == RowState::Done));
    }

    #[tokio::test]
    async fn a_held_home_starts_no_turn_and_the_events_wait_for_the_end_of_the_hold() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        let thinking = echo(Duration::from_millis(1));
        worker.register(THINKING, thinking.clone());
        inbox.put(NewEvent::message("thread-a", "telegram", "person-1", "привет"));
        inbox.db().hold(true);
        assert_eq!(worker.round(now_ms()), 0, "a move of the hub holds the turns");
        assert_eq!(thinking.calls.load(Ordering::SeqCst), 0);
        assert!(inbox.list(None, 10).iter().all(|event| event.state != RowState::Done), "the event waits");
        inbox.db().hold(false);
        assert_eq!(worker.round(now_ms()), 1, "after the hold the turn goes");
        settled(&worker).await;
        assert_eq!(lock(&thinking.turns).clone(), vec!["привет".to_string()]);
    }

    #[tokio::test]
    async fn the_named_executor_answers_and_an_unknown_one_falls_to_thinking() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        let thinking = echo(Duration::ZERO);
        let agent = echo(Duration::ZERO);
        worker.register(THINKING, thinking.clone());
        worker.register("agent", agent.clone());
        inbox.put(NewEvent::message("thread-a", "telegram", "p", "для агента").to("agent-k1"));
        inbox.put(NewEvent::message("thread-b", "telegram", "p", "для bb").to("bb"));
        worker.round(now_ms());
        settled(&worker).await;
        assert_eq!(lock(&agent.turns).clone(), vec!["для агента".to_string()]);
        assert_eq!(lock(&thinking.turns).clone(), vec!["для bb".to_string()]);
    }

    /// A computer that sleeps for the agent: woken before the turn, or the events wait with no try counted.
    struct Turbo {
        wakes: bool,
        asked: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl Sleeper for Turbo {
        async fn wake_for(&self, turn: &Turn) -> Option<u64> {
            if !turn.executor.starts_with("agent") {
                return None;
            }
            lock(&self.asked).push(turn.key.clone());
            (!self.wakes).then(|| now_ms() + 600_000)
        }
    }

    /// Section 12 of docs/plans/always-on.md: an agent's event wakes its sleeping computer first; one that does not
    /// wake keeps the events waiting, no try counted, and Thinking's turns never wait for it.
    #[tokio::test]
    async fn a_sleeping_computer_is_woken_for_its_turn_or_the_events_wait_for_it() {
        for wakes in [true, false] {
            let inbox = Inbox::new(Arc::new(Db::memory()), false);
            let worker = Worker::new(inbox.clone(), false);
            let (thinking, agent) = (echo(Duration::ZERO), echo(Duration::ZERO));
            worker.register(THINKING, thinking.clone());
            worker.register("agent", agent.clone());
            let turbo = Arc::new(Turbo { wakes, asked: Mutex::new(Vec::new()) });
            worker.set_sleeper(turbo.clone());
            let id = inbox.put(NewEvent::message("agent-k1", "timer-t1", "p", "проверь цену").to("agent-k1"));
            let id = id.id().unwrap().to_string();
            inbox.put(NewEvent::message("thread-a", "telegram", "p", "привет"));
            worker.round(now_ms());
            settled(&worker).await;
            assert_eq!(*lock(&turbo.asked), ["agent-k1"], "only the agent's turn needs the computer");
            assert_eq!(lock(&thinking.turns).len(), 1);
            let event = inbox.get(&id).unwrap();
            if wakes {
                assert_eq!(*lock(&agent.turns), ["проверь цену"]);
                assert_eq!(event.state, RowState::Done);
            } else {
                assert_eq!(agent.calls.load(Ordering::SeqCst), 0, "no turn without its computer");
                assert_eq!((event.state, event.tries, event.reason.as_deref()), (RowState::Pending, 0, Some(ASLEEP)));
                assert!(event.not_before > now_ms(), "waits");
                assert_eq!(worker.round(now_ms()), 0, "not before its time");
            }
        }
    }

    #[tokio::test]
    async fn the_live_lane_takes_the_key_and_the_events_come_back() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        let thinking = echo(Duration::from_secs(30));
        worker.register(THINKING, thinking.clone());
        let id = inbox.put(NewEvent::message("thread-a", "telegram", "p", "x")).id().unwrap().to_string();
        worker.round(now_ms());
        assert!(worker.live("thread-a"));
        settled(&worker).await;
        let event = inbox.get(&id).unwrap();
        assert_eq!((event.state, event.tries), (RowState::Pending, 0));
    }

    #[tokio::test]
    async fn a_station_runs_two_turns_at_once() {
        let inbox = Inbox::new(Arc::new(Db::memory()), true);
        let worker = Worker::new(inbox.clone(), true);
        worker.register(THINKING, echo(Duration::from_millis(30)));
        for key in ["thread-a", "thread-b", "thread-c"] {
            inbox.put(NewEvent::message(key, "telegram", "p", "x"));
        }
        assert_eq!(worker.round(now_ms()), 2);
        settled(&worker).await;
        assert_eq!(worker.round(now_ms()), 1);
        settled(&worker).await;
    }

    struct Asks;

    #[async_trait]
    impl Picker for Asks {
        async fn pick(&self, turn: &Turn) -> Pick {
            match turn.answer() {
                Some("yes") => Pick::Executor { id: "agent".to_string(), how: Some("work".to_string()) },
                Some(_) => Pick::Executor { id: THINKING.to_string(), how: None },
                None => Pick::Ask { reason: "ask-1".to_string(), until: now_ms() + 60_000 },
            }
        }
    }

    #[tokio::test]
    async fn a_batch_waits_for_the_persons_answer() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        let agent = echo(Duration::ZERO);
        worker.register(THINKING, echo(Duration::ZERO));
        worker.register("agent", agent.clone());
        worker.set_picker(Arc::new(Asks));
        let id = inbox.put(NewEvent::message("thread-a", "telegram", "p", "найди билеты")).id().unwrap().to_string();
        worker.round(now_ms());
        settled(&worker).await;
        assert_eq!(inbox.get(&id).unwrap().state, RowState::Waiting);
        assert_eq!(worker.round(now_ms()), 0, "it waits");
        inbox.answered("ask-1", "yes");
        worker.round(now_ms());
        settled(&worker).await;
        assert_eq!(lock(&agent.turns).clone(), vec!["найди билеты".to_string()]);
    }

    struct Breaks;

    #[async_trait]
    impl Executor for Breaks {
        async fn turn(&self, _: Turn, _: CancellationToken) -> Ended {
            Ended::Fail("no model".to_string())
        }
    }

    #[tokio::test]
    async fn a_given_up_batch_tells_the_person() {
        let inbox = Inbox::new(Arc::new(Db::memory()), false);
        let worker = Worker::new(inbox.clone(), false);
        worker.register(THINKING, Arc::new(Breaks));
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        worker.set_gave_up(Arc::new(move |events: &[Event]| {
            lock(&heard).extend(events.iter().map(Event::text));
        }));
        inbox.put(NewEvent::message("thread-a", "telegram", "p", "что-то"));
        worker.round(now_ms());
        settled(&worker).await;
        assert_eq!(lock(&told).clone(), vec!["что-то".to_string()]);
    }
}
