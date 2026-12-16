//! `agents.changed` (the phones' note of 17.12, point 1): «Кто берёт задачи» as `GET /api/v1/agents` lists it, looked
//! at again after the events that may move it — a Турбо up or down, the helpers' list, the agents' links, the order,
//! the agent of this computer, the packages — and each `LOOK` in any case, told only when the list differs. An agent's
//! readiness is read when asked (`System::present`), so nothing says it by itself: the look each 30 s catches a linked
//! agent that went away. Screens that show the agents (the phones' «Дом») follow it instead of asking.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use super::layer::TalkLayer;
use super::systems::ListedAgent;
use crate::core::events::GatewayEvent;

/// How long a burst of events is gathered into one look.
const BURST: Duration = Duration::from_millis(500);
/// The look without an event: a linked agent's readiness moves with no event of its own.
const LOOK: Duration = Duration::from_secs(30);

/// The settings whose change may move the list: the agents' links, their order, the agent of this computer.
const KEYS: [&str; 3] = ["agent_links", "agents.order", "own_agent"];

/// The events that may move the list.
fn moves_agents(event: &GatewayEvent) -> bool {
    match event {
        GatewayEvent::SettingsChanged { key, .. } => KEYS.contains(&key.as_str()),
        _ => matches!(
            event.name(),
            "helpers.up" | "helpers.down" | "helpers.changed" | "own-agent.changed" | "packages.changed"
        ),
    }
}

/// The list now against the last one told: `agents.changed` when they differ.
struct Watch {
    layer: Weak<TalkLayer>,
    last: Mutex<Option<Vec<ListedAgent>>>,
}

impl Watch {
    fn look(&self, reason: &str) {
        let Some(layer) = self.layer.upgrade() else { return };
        let now = layer.listed_agents();
        if differs(&mut self.last.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), now) {
            layer.events.emit(GatewayEvent::AgentsChanged { reason: reason.to_string() });
        }
    }
}

/// Keeps `now` as the last list; true when it differs from the one before. The first look only keeps it: nobody has
/// read an older list from this gateway yet.
fn differs(last: &mut Option<Vec<ListedAgent>>, now: Vec<ListedAgent>) -> bool {
    match last.replace(now) {
        Some(before) => last.as_ref() != Some(&before),
        None => false,
    }
}

/// Starts the watch: after the events, once per burst, and each `LOOK`.
pub fn watch(layer: &Arc<TalkLayer>) {
    let watch = Arc::new(Watch { layer: Arc::downgrade(layer), last: Mutex::new(None) });
    watch.look("start");
    let pending = Arc::new(AtomicBool::new(false));
    let on_event = watch.clone();
    layer.events.on("agents.watch", move |event| {
        if !moves_agents(&event) || pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let (watch, pending, reason) = (on_event.clone(), pending.clone(), event.name().to_string());
        tokio::spawn(async move {
            tokio::time::sleep(BURST).await;
            pending.store(false, Ordering::SeqCst);
            watch.look(&reason);
        });
    });
    tokio::spawn(async move {
        let mut each = tokio::time::interval(LOOK);
        each.tick().await;
        loop {
            each.tick().await;
            if watch.layer.strong_count() == 0 {
                return;
            }
            watch.look("time");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, ready: bool) -> ListedAgent {
        ListedAgent { id: id.into(), title: id.into(), kind: "turbo", ready, computer: true }
    }

    #[test]
    fn the_list_is_told_only_when_it_differs() {
        let mut last = None;
        assert!(!differs(&mut last, vec![agent("a", true)]), "the first look only keeps it");
        assert!(!differs(&mut last, vec![agent("a", true)]), "the same");
        assert!(differs(&mut last, vec![agent("a", false)]), "not ready now");
        assert!(differs(&mut last, vec![agent("a", false), agent("b", true)]), "one more");
        assert!(differs(&mut last, vec![agent("b", true), agent("a", false)]), "the order moved");
    }

    #[test]
    fn the_events_that_move_the_list() {
        let setting = |key: &str| GatewayEvent::SettingsChanged { key: key.into(), user_id: None, actor: None };
        assert!(moves_agents(&setting("agents.order")));
        assert!(moves_agents(&setting("agent_links")));
        assert!(!moves_agents(&setting("persona")));
        assert!(moves_agents(&GatewayEvent::OwnAgentChanged { phase: "running".into(), bytes: 0, total: 0 }));
        assert!(!moves_agents(&GatewayEvent::AgentsChanged { reason: "time".into() }));
    }
}
