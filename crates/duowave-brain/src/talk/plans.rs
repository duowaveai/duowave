//! The plan of a work (docs/plans/projects-board.md, §1 and §2): the agent's ordered entries with their states, kept
//! whole on the work (`works.plan`, migration 0032). It is not a run's steps (every tool call is one), and not the text
//! «С планом» shows before a folder work begins: that is the same plan before the yes.
//!
//! Three writers, one store (`TalkLayer::plan_set`):
//! 1. the harness's own plan of a folder work (Claude Code's `TodoWrite`, an ACP agent's plan), which the helper's
//!    runner sends on through its port (`PortEvent::Planned`);
//! 2. the home line's tool `task_plan`, for the agents whose plan the hub does not see (the built-in box, a linked
//!    agent, the simple agent);
//! 3. the hub, with what only it knows: the last entry of a folder work whose branch waits to be sent.
//!
//! A work that goes on with the same matter — a hand-over or a resume — takes the plan of the one before (`carried`);
//! a follow-up begins with none, and its own agent sends one (the hand check of 11.12, finding 11). When an agent
//! sends a plan, an entry with the same words as a done one stays done, and the rest is replaced. The entry a question
//! holds (a gate, §4) is never done by the agent's word: its tick is the hub's, after the yes.
//!
//! The plan's words are an agent's words: plain text, cut, never read as instructions.

use serde::{Deserialize, Serialize};

/// Entries kept; a longer plan keeps its first ones, and `done` and `total` count them all.
pub const ENTRIES: usize = 12;
/// An entry's words at most.
pub const ENTRY_CHARS: usize = 120;
/// The line under the title at most.
pub const SUB_CHARS: usize = 80;
/// The whole plan, as JSON, at most.
pub const BYTES: usize = 4 * 1024;
/// An entry's words in the event log.
pub const EVENT_CHARS: usize = 80;

/// Where an entry is. «Ждёт вас» is not one: it is the work's question pointing at the entry (`Question.entry`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryState {
    #[default]
    Pending,
    Working,
    Done,
    Skipped,
}

impl EntryState {
    /// The state an agent says, in its own words too: Claude Code's `in_progress` and `completed`, ACP's the same.
    pub fn parse(word: &str) -> Option<EntryState> {
        match word.trim().to_lowercase().as_str() {
            "pending" | "todo" | "" => Some(EntryState::Pending),
            "working" | "in_progress" | "in-progress" | "active" => Some(EntryState::Working),
            "done" | "completed" | "complete" => Some(EntryState::Done),
            "skipped" | "cancelled" | "canceled" => Some(EntryState::Skipped),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EntryState::Pending => "pending",
            EntryState::Working => "working",
            EntryState::Done => "done",
            EntryState::Skipped => "skipped",
        }
    }
}

/// One line of a plan: «Найти прямые рейсы».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanEntry {
    pub text: String,
    pub state: EntryState,
    /// The hub's own entry (a branch that waits to be sent): it stays at the end when the agent sends its plan again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hub: bool,
}

impl PlanEntry {
    pub fn new(text: impl Into<String>, state: EntryState) -> PlanEntry {
        PlanEntry { text: text.into(), state, hub: false }
    }
}

/// Who gave the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanFrom {
    /// The harness's own plan (Claude Code, an ACP agent).
    Native,
    /// The agent called `task_plan`.
    Tool,
    /// Taken from the work before on a hand-over or a resume, or from the same timer's last run.
    Carried,
    /// The hub's own entry.
    Hub,
}

impl PlanFrom {
    pub fn as_str(self) -> &'static str {
        match self {
            PlanFrom::Native => "native",
            PlanFrom::Tool => "tool",
            PlanFrom::Carried => "carried",
            PlanFrom::Hub => "hub",
        }
    }
}

/// A work's plan, whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub entries: Vec<PlanEntry>,
    /// The line under the title the agent gave («14–18 мая · двое»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    pub from: PlanFrom,
    /// Done entries of all of them, the cut ones too.
    pub done: usize,
    /// All the entries given, the cut ones too.
    pub total: usize,
    /// When it was set, ms since the epoch.
    pub at: u64,
}

/// An agent's words for a plan: one line, plain, cut.
pub fn clean(text: &str, max: usize) -> String {
    let flat: String = text.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = flat.trim_start_matches(['-', '*', '•', ' ']).trim();
    if flat.chars().count() <= max {
        return flat.to_string();
    }
    let mut cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// The words two entries are compared by: letters and digits, lower case.
fn same(a: &str, b: &str) -> bool {
    let key = |text: &str| -> String {
        text.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let (a, b) = (key(a), key(b));
    !a.is_empty() && a == b
}

impl Plan {
    /// A plan from what was given: the entries cleaned and cut, the done ones of `before` with the same words kept
    /// done, the hub's own entries of `before` kept at the end, the entry a question holds (`held`) not done. None when
    /// no entry has words.
    pub fn made(
        given: Vec<PlanEntry>,
        sub: Option<&str>,
        from: PlanFrom,
        before: Option<&Plan>,
        held: Option<usize>,
        at: u64,
    ) -> Option<Plan> {
        let mut entries: Vec<PlanEntry> = given
            .into_iter()
            .filter(|entry| !entry.hub)
            .map(|entry| PlanEntry { text: clean(&entry.text, ENTRY_CHARS), ..entry })
            .filter(|entry| !entry.text.is_empty())
            .collect();
        if let Some(before) = before {
            for entry in entries.iter_mut().filter(|entry| entry.state != EntryState::Done) {
                let was_done = before
                    .entries
                    .iter()
                    .any(|old| !old.hub && old.state == EntryState::Done && same(&old.text, &entry.text));
                if was_done {
                    entry.state = EntryState::Done;
                }
            }
            if from != PlanFrom::Hub {
                entries.extend(before.entries.iter().filter(|old| old.hub).cloned());
            }
        }
        if entries.is_empty() {
            return None;
        }
        if let Some(held) = held {
            if let Some(entry) = entries.get_mut(held).filter(|entry| entry.state == EntryState::Done) {
                entry.state = EntryState::Working;
            }
        }
        let total = entries.len();
        let done = entries.iter().filter(|entry| entry.state == EntryState::Done).count();
        let hub: Vec<PlanEntry> = entries.iter().filter(|entry| entry.hub).cloned().collect();
        let mut kept: Vec<PlanEntry> =
            entries.into_iter().filter(|entry| !entry.hub).take(ENTRIES - hub.len()).collect();
        kept.extend(hub);
        let sub = sub
            .map(|sub| clean(sub, SUB_CHARS))
            .filter(|sub| !sub.is_empty())
            .or_else(|| before.and_then(|before| before.sub.clone()));
        let mut plan = Plan { entries: kept, sub, from, done, total, at };
        // The whole stays small: the last entries go first (the hub's own last of all).
        while serde_json::to_string(&plan).map(|text| text.len()).unwrap_or(0) > BYTES && plan.entries.len() > 1 {
            let last = plan.entries.iter().rposition(|entry| !entry.hub).unwrap_or(plan.entries.len() - 1);
            plan.entries.remove(last);
        }
        Some(plan)
    }

    /// The plan a new work goes on with: the same words and states, given as carried. A timer's next run begins it
    /// again: its entries are pending, its words kept (§9).
    pub fn carried(&self, again: bool, at: u64) -> Plan {
        let hubs = self.entries.iter().filter(|entry| entry.hub).count();
        let hubs_done = self.entries.iter().filter(|entry| entry.hub && entry.state == EntryState::Done).count();
        let mut plan = self.clone();
        plan.from = PlanFrom::Carried;
        plan.at = at;
        plan.entries.retain(|entry| !entry.hub);
        plan.total = self.total.saturating_sub(hubs);
        plan.done = self.done.saturating_sub(hubs_done);
        if again {
            for entry in &mut plan.entries {
                entry.state = EntryState::Pending;
            }
            plan.done = 0;
        }
        plan
    }

    /// The hub's own last entry, added or put in its state; the rest stays.
    pub fn with_hub(&self, text: &str, state: EntryState, at: u64) -> Plan {
        let mut plan = self.clone();
        let done = |state: EntryState| usize::from(state == EntryState::Done);
        match plan.entries.iter_mut().find(|entry| entry.hub) {
            Some(entry) => {
                plan.done = plan.done.saturating_sub(done(entry.state)) + done(state);
                entry.state = state;
            }
            None => {
                if plan.entries.len() >= ENTRIES {
                    if let Some(last) = plan.entries.pop() {
                        plan.done = plan.done.saturating_sub(done(last.state));
                        plan.total = plan.total.saturating_sub(1);
                    }
                }
                plan.entries.push(PlanEntry { text: clean(text, ENTRY_CHARS), state, hub: true });
                plan.total += 1;
                plan.done += done(state);
            }
        }
        plan.at = at;
        plan
    }

    /// The entry it is at: the first working one, else the first pending one; with its number.
    pub fn current(&self) -> Option<(usize, &PlanEntry)> {
        self.entries
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.state == EntryState::Working)
            .or_else(|| self.entries.iter().enumerate().find(|(_, entry)| entry.state == EntryState::Pending))
    }

    /// The work ended done (the hand check of 11.12, finding 26): the entry it was at — the agent's first working
    /// one, else its first pending one — is the one its ending step did, so it is done. An agent's card ends its work
    /// before the agent ticks its last entry («показать карточкой»), and the board said «Готово · 2 из 3». Only the
    /// entries after it are really left and stay as they are; the hub's own entry stays as the hub has it. Whether an
    /// entry changed.
    pub fn close_done(&mut self) -> bool {
        let at = |state: EntryState| self.entries.iter().position(|entry| !entry.hub && entry.state == state);
        let Some(entry) = at(EntryState::Working).or_else(|| at(EntryState::Pending)) else { return false };
        self.entries[entry].state = EntryState::Done;
        self.done = (self.done + 1).min(self.total);
        true
    }

    /// Every entry is done or skipped.
    pub fn finished(&self) -> bool {
        self.entries.iter().all(|entry| matches!(entry.state, EntryState::Done | EntryState::Skipped))
    }

    /// The entry with the hub's own last step, if there is one.
    pub fn hub_entry(&self) -> Option<usize> {
        self.entries.iter().position(|entry| entry.hub)
    }

    /// The plan in the note an agent gets with a work that goes on (§2), in English.
    pub fn for_agent(&self) -> String {
        let lines: Vec<String> = self
            .entries
            .iter()
            .filter(|entry| !entry.hub)
            .enumerate()
            .map(|(n, entry)| format!("{}. [{}] {}", n + 1, entry.state.as_str(), entry.text))
            .collect();
        format!(
            "This task goes on from an earlier one; its plan so far:\n{}\nKeep the words of the entries. Go on from the \
             first that is not done. Change the plan only if the task changed, and send it with task_plan.",
            lines.join("\n")
        )
    }

    /// The data of the event `work.plan`: who gave it, the count, the entries cut short with their states.
    pub fn event_data(&self) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|entry| serde_json::json!({ "text": clean(&entry.text, EVENT_CHARS), "state": entry.state.as_str() }))
            .collect();
        serde_json::json!({ "from": self.from.as_str(), "done": self.done, "total": self.total, "entries": entries })
    }
}

/// The entries of the home line's `task_plan` or a harness's plan: `[{text, state}]`, the words also as `content`
/// (Claude Code's `TodoWrite`), a state also as `status`. Entries with no words are left out.
pub fn entries_of(value: &serde_json::Value) -> Vec<PlanEntry> {
    let Some(list) = value.as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|entry| {
            let text = match entry {
                serde_json::Value::String(text) => text.clone(),
                _ => entry.get("text").or_else(|| entry.get("content")).and_then(|text| text.as_str())?.to_string(),
            };
            let state = entry
                .get("state")
                .or_else(|| entry.get("status"))
                .and_then(|state| state.as_str())
                .and_then(EntryState::parse)
                .unwrap_or_default();
            Some(PlanEntry::new(text, state))
        })
        .collect()
}

impl super::layer::TalkLayer {
    /// A work's plan was given (docs/plans/projects-board.md, §2): kept whole on the work, told to the clients
    /// (`work.changed`) and written to the event log (`work.plan`). The entry its question holds stays not done. The
    /// work, or None: no such work, or no entry with words.
    pub fn plan_set(
        &self,
        work: &str,
        given: Vec<PlanEntry>,
        sub: Option<&str>,
        from: PlanFrom,
    ) -> Option<super::works::Work> {
        let known = self.works.get(work)?;
        let held = known.question.as_ref().and_then(|question| question.entry);
        let plan = Plan::made(given, sub, from, known.plan.as_ref(), held, crate::utils::time::now_ms())?;
        if known.plan.as_ref().is_some_and(|before| before.entries == plan.entries && before.sub == plan.sub) {
            return Some(known);
        }
        let work = self.works.update(work, |work| work.plan = Some(plan))?;
        self.told(&work, "plan");
        Some(work)
    }

    /// The hub's own last entry of a work (a branch that waits to be sent), added or put in its state.
    pub fn plan_hub_entry(&self, work: &str, text: &str, state: EntryState) -> Option<super::works::Work> {
        let known = self.works.get(work)?;
        let now = crate::utils::time::now_ms();
        let plan = match known.plan.as_ref() {
            Some(plan) => plan.with_hub(text, state, now),
            None => Plan { entries: Vec::new(), sub: None, from: PlanFrom::Hub, done: 0, total: 0, at: now }
                .with_hub(text, state, now),
        };
        let work = self.works.update(work, |work| work.plan = Some(plan))?;
        self.told(&work, "plan");
        Some(work)
    }

    /// The entry a gate holds is done: the yes was given and the step it held came back (§4).
    pub fn plan_entry_done(&self, work: &str, entry: usize) -> Option<super::works::Work> {
        let known = self.works.get(work)?;
        let mut plan = known.plan.clone()?;
        let target = plan.entries.get_mut(entry)?;
        if target.state == EntryState::Done {
            return Some(known);
        }
        target.state = EntryState::Done;
        plan.done += 1;
        plan.at = crate::utils::time::now_ms();
        let work = self.works.update(work, |work| work.plan = Some(plan))?;
        self.told(&work, "plan");
        Some(work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str, state: EntryState) -> PlanEntry {
        PlanEntry::new(text, state)
    }

    #[test]
    fn a_plan_is_cleaned_cut_and_counted() {
        let long = "а".repeat(200);
        let given: Vec<PlanEntry> = (0..15)
            .map(|n| entry(&format!("Шаг {n}"), if n < 3 { EntryState::Done } else { EntryState::Pending }))
            .collect();
        let plan = Plan::made(given, Some(&long), PlanFrom::Tool, None, None, 1).unwrap();
        assert_eq!(plan.entries.len(), ENTRIES);
        assert_eq!((plan.done, plan.total), (3, 15));
        assert_eq!(plan.sub.as_ref().unwrap().chars().count(), SUB_CHARS);
        let words =
            Plan::made(vec![entry("  - Найти\nрейсы  ", EntryState::Working)], None, PlanFrom::Tool, None, None, 1);
        assert_eq!(words.unwrap().entries[0].text, "Найти рейсы");
        assert!(Plan::made(vec![entry("  ", EntryState::Done)], None, PlanFrom::Tool, None, None, 1).is_none());
    }

    #[test]
    fn done_entries_with_the_same_words_stay_done_and_the_rest_is_replaced() {
        let before = Plan::made(
            vec![entry("Найти прямые рейсы", EntryState::Done), entry("Тихий отель", EntryState::Working)],
            Some("14–18 мая"),
            PlanFrom::Tool,
            None,
            None,
            1,
        )
        .unwrap();
        let after = Plan::made(
            vec![entry("найти прямые рейсы!", EntryState::Pending), entry("Отель у моря", EntryState::Working)],
            None,
            PlanFrom::Tool,
            Some(&before),
            None,
            2,
        )
        .unwrap();
        assert_eq!(after.entries[0].state, EntryState::Done);
        assert_eq!(after.entries[1].text, "Отель у моря");
        assert_eq!(after.sub.as_deref(), Some("14–18 мая"), "the line under the title stays");
        assert_eq!((after.done, after.total), (1, 2));
    }

    #[test]
    fn the_held_entry_is_never_done_by_the_agent() {
        let plan = Plan::made(
            vec![entry("Найти", EntryState::Done), entry("Оплатить", EntryState::Done)],
            None,
            PlanFrom::Tool,
            None,
            Some(1),
            1,
        )
        .unwrap();
        assert_eq!(plan.entries[1].state, EntryState::Working);
        assert_eq!(plan.done, 1);
    }

    #[test]
    fn the_hubs_entry_stays_at_the_end() {
        let plan = Plan::made(vec![entry("Исправить дату", EntryState::Done)], None, PlanFrom::Native, None, None, 1)
            .unwrap()
            .with_hub("Отправить ветку", EntryState::Pending, 2);
        assert_eq!((plan.done, plan.total), (1, 2));
        let again = Plan::made(
            vec![entry("Исправить дату", EntryState::Done), entry("Тесты", EntryState::Done)],
            None,
            PlanFrom::Native,
            Some(&plan),
            None,
            3,
        )
        .unwrap();
        assert_eq!(again.entries.last().map(|entry| (entry.text.as_str(), entry.hub)), Some(("Отправить ветку", true)));
        assert_eq!((again.done, again.total), (2, 3));
        assert_eq!(again.hub_entry(), Some(2));
    }

    #[test]
    fn a_carried_plan_keeps_its_words_and_a_timers_begins_again() {
        let plan = Plan::made(
            vec![entry("Гаммы", EntryState::Done), entry("Этюд", EntryState::Pending)],
            None,
            PlanFrom::Tool,
            None,
            None,
            1,
        )
        .unwrap();
        let carried = plan.carried(false, 2);
        assert_eq!((carried.from, carried.done), (PlanFrom::Carried, 1));
        let again = plan.carried(true, 2);
        assert_eq!(again.done, 0);
        assert!(again.for_agent().contains("2. [pending] Этюд"));
        assert_eq!(plan.current().map(|(n, _)| n), Some(1));
    }

    #[test]
    fn a_harness_plan_reads_in_its_own_words() {
        let todo = serde_json::json!([
            { "content": "Read the form", "status": "completed" },
            { "content": "Fix the date", "status": "in_progress" },
            "Run the tests"
        ]);
        let entries = entries_of(&todo);
        let states: Vec<EntryState> = entries.iter().map(|entry| entry.state).collect();
        assert_eq!(states, [EntryState::Done, EntryState::Working, EntryState::Pending]);
    }
}
