//! Events for an agent of its own (docs/plans/always-on.md, sections 1 and 4): a timer the agent set on the home line
//! (`/mcp/home`: `follow_up`, `watch`) came, or an event named the agent. The worker gives the batch to this executor,
//! and it becomes a task of the agent's system: a work with no folder, begun at once, as DuoWave's own tasks reach the
//! agent. The agent's answer is the work's result, and «Готово» goes as any work's.
//!
//! - **Who gave it:** the person at the chain's root, else the home. The agent set the timer with its own key's grant
//!   (`agent.timers`), so no person's «да» is asked.
//! - **The task's words:** the timer's task, and for a watch its last result, so a run can tell what changed.
//! - **An agent that is gone** (no such system now): the events wait for the next try, then the person gets a line.

use std::sync::{Arc, OnceLock, Weak};

use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::background::{person_of, WakeCard};
use super::thinking::People;
use super::work_tools::Refusal;
use super::{Activator, Origin, TalkLayer};
use crate::inbox::worker::{Ended, Executor, Turn};
use crate::inbox::{keys, Event, EventKind};

/// The executors' family of agents: an event naming `agent-<key>` reaches this one unless `agent-<key>` has its own.
pub const AGENT: &str = "agent";
/// What opened a work an agent's own timer began (`Origin::name`): what the agent says in it is its own news.
pub const TIMER: &str = "timer";
/// What opened the work of one run of a watch (`timer:<the watch's id>`): the agent's own watch, or one Thinking set
/// for a page only the agent's browser opens (the watch tool's `by: "agent"`). Its news counts against the watch's
/// fuse.
pub const WATCH_RUN: &str = "timer:";
/// The whole answer of a watch's run with nothing to tell: nothing is said and nothing goes to the chat.
pub const NOTHING: &str = "NOTHING";

/// A work a timer began: its words are the agent's news.
pub fn own_timer(origin: &Origin) -> bool {
    origin.name.as_deref().is_some_and(|name| name == TIMER || name.starts_with(WATCH_RUN))
}

/// The watch whose run began the work.
pub fn watch_of(origin: &Origin) -> Option<&str> {
    origin.name.as_deref()?.strip_prefix(WATCH_RUN).filter(|id| !id.is_empty())
}

/// A run's answer that tells nothing: it begins with NOTHING.
pub fn says_nothing(answer: &str) -> bool {
    answer.trim_start().trim_start_matches(['*', '_', '`', '"', '«']).starts_with(NOTHING)
}

pub struct AgentEvents {
    talk: Weak<TalkLayer>,
    people: People,
    /// The wake card (docs/plans/always-on.md, section 9): an agent of its own reads it under its task's words.
    card: OnceLock<Arc<dyn WakeCard>>,
}

impl AgentEvents {
    pub fn new(talk: &Arc<TalkLayer>, people: People) -> Arc<AgentEvents> {
        Arc::new(AgentEvents { talk: Arc::downgrade(talk), people, card: OnceLock::new() })
    }

    pub fn set_card(&self, card: Arc<dyn WakeCard>) {
        let _ = self.card.set(card);
    }
}

/// The agent's system a turn is for: the executor its events name, the one «Распределитель» picked
/// (docs/plans/always-on.md, section 6), else its key's agent.
pub fn system_of(turn: &Turn) -> Option<String> {
    let named = turn.named().filter(|named| named.starts_with("agent-")).map(str::to_string);
    let picked = || Some(turn.executor.clone()).filter(|picked| picked.starts_with("agent-"));
    named.or_else(picked).or_else(|| keys::agent_of(&turn.key).map(|id| format!("agent-{id}")))
}

/// One event's words for the agent: a timer's task, with a watch's last result.
fn words_of(event: &Event) -> String {
    let text = event.text();
    let last = event.body.get("last").and_then(Value::as_str).map(str::trim).filter(|last| !last.is_empty());
    match last {
        Some(last) if watch_event(event) => {
            format!("{text}\n{}\n{RUN_NOTE}", crate::tr!(always_on::last_time_last, last = last))
        }
        _ if watch_event(event) => format!("{text}\n{RUN_NOTE}"),
        _ => text,
    }
}

/// What a watch's run tells the agent, in English as its other notes: an empty run says one word.
const RUN_NOTE: &str = "This is one run of a watch. If nothing the task asks to report on has happened, answer only \
                        NOTHING, with no other words.";

fn watch_event(event: &Event) -> bool {
    event.kind == EventKind::Timer && event.body.get("kind").and_then(Value::as_str) == Some("watch")
}

/// The watch a batch of one watch's events is a run of.
fn watch_run(turn: &Turn) -> Option<String> {
    let mut timers = turn.events.iter().filter(|event| watch_event(event)).map(|event| event.body.get("timer"));
    let first = timers.next()??.as_str()?.to_string();
    (timers.all(|timer| timer.and_then(Value::as_str) == Some(first.as_str())) && turn.events.iter().all(watch_event))
        .then_some(first)
}

/// The one timer all of a batch's events came from, and the thread its data names: none when anything else is in it.
fn timer_of(turn: &Turn) -> Option<(String, Option<String>)> {
    let first = turn.events.first()?;
    let id = first.body.get("timer").and_then(Value::as_str).filter(|id| !id.is_empty())?;
    let one = turn
        .events
        .iter()
        .all(|event| event.kind == EventKind::Timer && event.body.get("timer").and_then(Value::as_str) == Some(id));
    let thread = first.body.pointer("/data/thread").and_then(Value::as_str).map(str::to_string);
    one.then(|| (id.to_string(), thread))
}

/// The title of a batch of one timer's event: the timer's own, set by whoever set it (the hand check of 05.12: the
/// work an agent's timer began was titled «Таймер на 2 минуты истёк: проверь курс биткоина…», the agent's note to
/// itself). None: the task's words title it.
pub fn title_of(turn: &Turn) -> Option<String> {
    let [event] = turn.events.as_slice() else { return None };
    if event.kind != EventKind::Timer {
        return None;
    }
    event.body.get("title").and_then(Value::as_str).map(str::trim).filter(|title| !title.is_empty()).map(str::to_string)
}

/// The task a batch makes: its events' words, one per line.
pub fn task_of(turn: &Turn) -> String {
    turn.events.iter().map(words_of).filter(|words| !words.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

#[async_trait]
impl Executor for AgentEvents {
    async fn turn(&self, turn: Turn, _stop: CancellationToken) -> Ended {
        let Some(talk) = self.talk.upgrade() else { return Ended::Retry("the talk is not running".into()) };
        let Some(system) = system_of(&turn) else { return Ended::Fail("no agent named".into()) };
        let principal = (self.people)(person_of(&turn.root));
        // A timer an agent set in a project's task writes to that project (docs/plans/projects-board.md, §9).
        let timer = timer_of(&turn);
        let thread =
            keys::thread_of(&turn.key).map(str::to_string).or_else(|| timer.as_ref().and_then(|t| t.1.clone()));
        let mut origin = Origin::computer(Activator::Text).in_thread(thread).of(&principal);
        // The work names its timer: the week, the plan carried from run to run and the rule line read it.
        origin.timer = timer.map(|(id, _)| id);
        // The agent's own timers: what it says in their works is its own news. A person's task «Распределитель» gave
        // it is the person's.
        if turn.named().is_some() && turn.events.iter().all(|event| event.kind == EventKind::Timer) {
            origin.name = Some(match watch_run(&turn) {
                Some(watch) => format!("{WATCH_RUN}{watch}"),
                None => TIMER.to_string(),
            });
        }
        // The task's words first, the card under them: the work's line shows the task.
        let card = self.card.get().map(|card| card.card(&turn, &principal)).unwrap_or_default();
        let task = match card.trim() {
            "" => task_of(&turn),
            card => format!("{}\n\n{}\n{card}", task_of(&turn), super::works::NOTES_MARK),
        };
        match talk.start_own(origin, &system, &task, title_of(&turn).as_deref()) {
            Ok(work) => Ended::Done(crate::clock::last::work(&work.id)),
            // The agent is not there now: its system is gone or did not take the task. The next try.
            Err(Refusal::Failed(error)) => Ended::Retry(error),
            Err(Refusal::NoBrief) => Ended::Fail("no task in the events".into()),
            Err(other) => Ended::Fail(format!("{other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::{sources, Delivery, EventKind, RowState};
    use serde_json::json;

    fn event(key: &str, executor: Option<&str>, body: Value) -> Event {
        Event {
            id: "e1".into(),
            key: key.into(),
            source: sources::timer("t1"),
            kind: EventKind::Timer,
            executor: executor.map(str::to_string),
            body,
            root: "agent-k1".into(),
            hops: 0,
            idem: None,
            delivery: Delivery::AtLeastOnce,
            state: RowState::Taken,
            tries: 0,
            not_before: 0,
            reason: None,
            result: None,
            taken_at: None,
            done_at: None,
            created_at: 0,
            course: None,
        }
    }

    #[test]
    fn a_watchs_run_carries_its_last_result_and_finds_its_agent() {
        let watch = event(
            "agent-k1",
            Some("agent-k1"),
            json!({"text": "Проверь цену билета", "kind": "watch", "last": "Цена 3100"}),
        );
        let turn = Turn::of("agent-k1", vec![watch]);
        assert_eq!(system_of(&turn).as_deref(), Some("agent-k1"));
        assert_eq!(task_of(&turn), format!("Проверь цену билета\nВ прошлый раз: Цена 3100\n{RUN_NOTE}"));
        // A follow-up has no last result to tell; the key alone names the agent.
        let once = event("agent-k2", None, json!({"text": "Спроси, как встреча", "kind": "once", "last": "x"}));
        let turn = Turn::of("agent-k2", vec![once]);
        assert_eq!(system_of(&turn).as_deref(), Some("agent-k2"));
        assert_eq!(task_of(&turn), "Спроси, как встреча");
        // A thread's event names no agent.
        let turn = Turn::of("thread-t1", vec![event("thread-t1", None, json!({"text": "x"}))]);
        assert_eq!(system_of(&turn), None);
    }

    /// A watch's run is marked by its watch, so its news counts against the watch's fuse; an empty run says one word.
    #[test]
    fn a_watchs_run_is_marked_by_its_watch_and_an_empty_one_says_nothing() {
        let run =
            |timer: &str| event("thread-t1", Some("agent-k1"), json!({"text": "x", "kind": "watch", "timer": timer}));
        assert_eq!(watch_run(&Turn::of("thread-t1", vec![run("t7")])).as_deref(), Some("t7"));
        assert_eq!(watch_run(&Turn::of("thread-t1", vec![run("t7"), run("t8")])), None, "two watches");
        let once = event("thread-t1", Some("agent-k1"), json!({"text": "x", "kind": "once", "timer": "t9"}));
        assert_eq!(watch_run(&Turn::of("thread-t1", vec![once])), None);
        let mut origin = Origin::computer(Activator::Text);
        origin.name = Some(format!("{WATCH_RUN}t7"));
        assert!(own_timer(&origin) && watch_of(&origin) == Some("t7"));
        origin.name = Some(TIMER.into());
        assert!(own_timer(&origin) && watch_of(&origin).is_none());
        assert!(says_nothing("NOTHING") && says_nothing("**NOTHING**") && !says_nothing("Цена упала: 4.50"));
    }

    /// A work names the timer that began it, and a timer set in a project's task writes to that project (§9 of
    /// docs/plans/projects-board.md).
    #[test]
    fn a_timers_work_names_its_timer_and_its_project() {
        let set = |timer: &str, data: Value| {
            event("agent-k1", Some("agent-k1"), json!({"text": "x", "kind": "every", "timer": timer, "data": data}))
        };
        let tied = Turn::of("agent-k1", vec![set("t1", json!({"work": "42", "thread": "p9"}))]);
        assert_eq!(timer_of(&tied), Some(("t1".to_string(), Some("p9".to_string()))));
        assert_eq!(timer_of(&Turn::of("agent-k1", vec![set("t1", Value::Null)])), Some(("t1".to_string(), None)));
        let two = Turn::of("agent-k1", vec![set("t1", Value::Null), set("t2", Value::Null)]);
        assert_eq!(timer_of(&two), None, "two timers name no one");
    }

    /// The hand check of 05.12: a timer's work is titled by the timer, not by the agent's note to itself.
    #[test]
    fn a_timers_work_takes_the_timers_title() {
        let once = |body: Value| Turn::of("agent-k1", vec![event("agent-k1", Some("agent-k1"), body)]);
        let titled = once(json!({"text": "Таймер на 2 минуты истёк: проверь курс биткоина", "title": "Курс биткоина"}));
        assert_eq!(title_of(&titled).as_deref(), Some("Курс биткоина"));
        assert_eq!(title_of(&once(json!({"text": "Проверь курс", "title": " "}))), None);
        assert_eq!(title_of(&once(json!({"text": "Проверь курс"}))), None);
        // Two events together: their words title the work.
        let both = Turn::of(
            "agent-k1",
            vec![
                event("agent-k1", Some("agent-k1"), json!({"text": "a", "title": "A"})),
                event("agent-k1", Some("agent-k1"), json!({"text": "b", "title": "B"})),
            ],
        );
        assert_eq!(title_of(&both), None);
    }
}
