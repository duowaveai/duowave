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
//! Each entry has a number that never changes (docs/plans/continuous-talk-b9.md, step 4): an entry put in or taken
//! out moves no other number, so a doer can place a person's words «after 3» while the plan changes. The doer places
//! them itself (`Plan::placed`, the screen planner's `place`, the home line's `task_place`): after an entry, in place
//! of one, the removal of one, or at the end — an «от вас» entry (`yours`). A doer whose plan the hub only sees (a
//! folder work's harness) takes the words as a new run: the entries new in its next plan are theirs (`taking`).
//!
//! The plan's words are an agent's words: plain text, cut, never read as instructions.

use serde::{Deserialize, Serialize};

use super::news::{Mark, Tell};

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
    /// Its number, which never changes when entries are put in or taken out (docs/plans/continuous-talk-b9.md,
    /// step 4); none — its place in the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u32>,
    /// The person's words put it there («от вас», step 4 of Б9).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yours: bool,
}

impl PlanEntry {
    pub fn new(text: impl Into<String>, state: EntryState) -> PlanEntry {
        PlanEntry { text: text.into(), state, hub: false, n: None, yours: false }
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
    /// The highest number an entry got: a new entry gets the next one (step 4 of Б9).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub last: u32,
    /// The person's words went to a doer whose plan the hub only sees, as a new run: the entries new in its next plan
    /// are theirs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub taking: bool,
    /// Its doer said at the end which entries are left (`end_with`): the work's end ticks none of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// An entry's number as a doer's tool gave it: a number, or its digits as text («#3»).
pub fn number_of(value: &serde_json::Value) -> Option<u32> {
    let text = || value.as_str().and_then(|n| n.trim().trim_start_matches('#').parse().ok());
    value.as_u64().or_else(text).and_then(|n| u32::try_from(n).ok())
}

/// Where a doer puts a person's words in its plan (step 4 of Б9): after the entry numbered `after` (0: before the
/// first), in place of the entry `change`, the removal of the entry `remove`, or, none of them, at the end before the
/// hub's own. `request` is the entry's words, in the person's language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub request: String,
    pub after: Option<u32>,
    pub change: Option<u32>,
    pub remove: Option<u32>,
}

impl Place {
    /// A tool's arguments: `request` (or `text`), and a number in `after`, `change` or `remove`.
    pub fn of(value: &serde_json::Value) -> Place {
        let number = |key: &str| value.get(key).and_then(number_of);
        let request = value.get("request").or_else(|| value.get("text")).and_then(|text| text.as_str());
        Place {
            request: request.unwrap_or_default().to_string(),
            after: number("after"),
            change: number("change"),
            remove: number("remove"),
        }
    }

    /// How it places: remove, change, after, end.
    pub fn way(&self) -> &'static str {
        match (self.remove, self.change, self.after) {
            (Some(_), _, _) => "remove",
            (None, Some(_), _) => "change",
            (None, None, Some(_)) => "after",
            (None, None, None) => "end",
        }
    }
}

/// Why words could not be placed, in English for the doer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unplaced {
    /// No entry has the number.
    NoEntry(u32),
    /// The entry is done: it cannot be changed or taken out.
    Done(u32),
    /// The hub's own entry: never the doer's to change.
    Hub(u32),
    /// No words for a new or changed entry.
    Empty,
    /// The plan holds as many entries as it may, and none of them is a done one of the agent's to make room.
    Full,
}

impl Unplaced {
    pub fn words(self) -> String {
        match self {
            Unplaced::NoEntry(n) => format!("there is no entry {n} in the plan"),
            Unplaced::Done(n) => format!("entry {n} is done: it is not changed or taken out"),
            Unplaced::Hub(n) => format!("entry {n} is DuoWave's own: it is not changed"),
            Unplaced::Empty => "say the entry's words in request".into(),
            Unplaced::Full => format!("the plan holds {ENTRIES} entries already: change one instead"),
        }
    }
}

/// A plan with a person's words placed: the entry's number, and where its list moved — the place an entry went in
/// at, and the place a done entry was let go from to make room — so that a question that points at an entry by its
/// place still points at the same one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub plan: Plan,
    pub n: u32,
    pub inserted: Option<usize>,
    pub dropped: Option<usize>,
}

impl Placed {
    /// Where the entry that was at `at` is now.
    pub fn moved(&self, at: usize) -> usize {
        let at = match self.dropped {
            Some(dropped) if dropped < at => at - 1,
            _ => at,
        };
        match self.inserted {
            Some(inserted) if inserted <= at => at + 1,
            _ => at,
        }
    }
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
    /// A plan with no entries yet: the hub's own entry, or a person's words placed before the agent sent its plan.
    pub fn empty(from: PlanFrom, at: u64) -> Plan {
        Plan { entries: Vec::new(), sub: None, from, done: 0, total: 0, at, last: 0, taking: false, closed: false }
    }

    /// Every entry with its number: the entries of a plan kept before numbers, which have none, get theirs in order.
    pub fn number(&mut self) {
        let mut last = self.entries.iter().filter_map(|entry| entry.n).max().unwrap_or(0).max(self.last);
        for entry in self.entries.iter_mut().filter(|entry| entry.n.is_none()) {
            last += 1;
            entry.n = Some(last);
        }
        self.last = last;
    }

    /// The number a new entry gets.
    pub fn next_n(&mut self) -> u32 {
        self.number();
        self.last += 1;
        self.last
    }

    /// The person's words placed (step 4 of Б9): an «от вас» entry after the entry numbered `after` (0: first), the
    /// entry `change` with their words, the entry `remove` skipped, or, none of them, a new entry at the end before the
    /// hub's own. A full plan lets its first done entry of the agent's go to make room (it is counted in `done` and
    /// `total` still). The hub's own entry and a done one are never changed.
    pub fn placed(&self, place: &Place, at: u64) -> Result<Placed, Unplaced> {
        let mut plan = self.clone();
        plan.number();
        plan.at = at;
        let request = clean(&place.request, ENTRY_CHARS);
        let entry_at = |plan: &Plan, n: u32| -> Result<usize, Unplaced> {
            let at = plan.entries.iter().position(|entry| entry.n == Some(n)).ok_or(Unplaced::NoEntry(n))?;
            match &plan.entries[at] {
                entry if entry.hub => Err(Unplaced::Hub(n)),
                entry if entry.state == EntryState::Done => Err(Unplaced::Done(n)),
                _ => Ok(at),
            }
        };
        if let Some(n) = place.remove {
            let at = entry_at(&plan, n)?;
            let entry = &mut plan.entries[at];
            entry.state = EntryState::Skipped;
            entry.yours = true;
            return Ok(Placed { plan, n, inserted: None, dropped: None });
        }
        if request.is_empty() {
            return Err(Unplaced::Empty);
        }
        if let Some(n) = place.change {
            let at = entry_at(&plan, n)?;
            let entry = &mut plan.entries[at];
            entry.text = request;
            entry.yours = true;
            return Ok(Placed { plan, n, inserted: None, dropped: None });
        }
        // The place first, by the plan as it is: a number the person's words name must be there.
        let hub = |plan: &Plan| plan.entries.iter().position(|entry| entry.hub).unwrap_or(plan.entries.len());
        let after = match place.after {
            Some(0) => None,
            Some(n) => Some(plan.entries.iter().position(|entry| entry.n == Some(n)).ok_or(Unplaced::NoEntry(n))?),
            None => Some(hub(&plan).wrapping_sub(1)),
        };
        let mut dropped = None;
        if plan.entries.len() >= ENTRIES {
            let done = plan
                .entries
                .iter()
                .position(|entry| !entry.hub && !entry.yours && entry.state == EntryState::Done)
                .ok_or(Unplaced::Full)?;
            plan.entries.remove(done);
            dropped = Some(done);
        }
        let mut at = match after {
            None => 0,
            Some(after) if after == usize::MAX => 0,
            Some(after) => after + 1,
        };
        if let Some(done) = dropped.filter(|done| *done < at) {
            at = at.max(done + 1) - 1;
        }
        // Never after the hub's own entry: it is the last step.
        let at = at.min(hub(&plan));
        let n = plan.next_n();
        plan.entries.insert(at, PlanEntry { n: Some(n), yours: true, ..PlanEntry::new(request, EntryState::Pending) });
        plan.total += 1;
        if serde_json::to_string(&plan).map(|text| text.len()).unwrap_or(0) > BYTES {
            return Err(Unplaced::Full);
        }
        Ok(Placed { plan, n, inserted: Some(at), dropped })
    }

    /// A plan from what was given: the entries cleaned and cut, the done ones of `before` with the same words kept
    /// done, the hub's own entries of `before` kept at the end, the entry a question holds (`held`) not done. None when
    /// no entry has words.
    ///
    /// Numbers (step 4 of Б9): an entry with the words of one before keeps its number and its «от вас»; a new one gets
    /// the next number, and is the person's when their words were being taken (`taking`, an agent's own plan or its
    /// tool's). The person's entries the plan left out stay, after the entry they followed: an agent that sends its
    /// plan again does not drop what the person asked.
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
            .map(|entry| PlanEntry { text: clean(&entry.text, ENTRY_CHARS), n: None, yours: false, ..entry })
            .filter(|entry| !entry.text.is_empty())
            .collect();
        let old = before.map(|before| {
            let mut old = before.clone();
            old.number();
            old
        });
        let taking = old.as_ref().is_some_and(|old| old.taking) && matches!(from, PlanFrom::Native | PlanFrom::Tool);
        let top = old.as_ref().map_or(0, |old| old.last);
        let mut last = top;
        let mut matched = std::collections::HashSet::new();
        for entry in &mut entries {
            let known = old.as_ref().and_then(|old| {
                old.entries.iter().find(|was| {
                    !was.hub && was.n.is_some_and(|n| !matched.contains(&n)) && same(&was.text, &entry.text)
                })
            });
            match known {
                Some(was) => {
                    entry.n = was.n;
                    entry.yours = was.yours;
                    matched.insert(was.n.unwrap_or_default());
                }
                None => {
                    last += 1;
                    entry.n = Some(last);
                    entry.yours = taking;
                }
            }
        }
        let placed = taking && last > top;
        if let Some(old) = old.as_ref().filter(|_| from != PlanFrom::Hub) {
            for (at, was) in old.entries.iter().enumerate() {
                if was.hub || !was.yours || was.n.is_some_and(|n| matched.contains(&n)) {
                    continue;
                }
                // After the nearest entry before it that is still there; none — first.
                let after = old.entries[..at].iter().rev().find_map(|before| before.n.filter(|n| matched.contains(n)));
                let place = match after {
                    Some(after) => {
                        entries.iter().position(|entry| entry.n == Some(after)).map_or(entries.len(), |at| at + 1)
                    }
                    None => 0,
                };
                entries.insert(place, was.clone());
                matched.insert(was.n.unwrap_or_default());
            }
        }
        if let Some(before) = old.as_ref() {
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
        // Still taking until a plan puts the words in.
        let taking = old.as_ref().is_some_and(|old| old.taking) && !placed;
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
        let mut plan = Plan { entries: kept, sub, from, done, total, at, last, taking, closed: false };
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
        plan.closed = false;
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
                let n = plan.next_n();
                plan.entries.push(PlanEntry {
                    hub: true,
                    n: Some(n),
                    ..PlanEntry::new(clean(text, ENTRY_CHARS), state)
                });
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
        // Its doer said itself what is left.
        if self.closed {
            return false;
        }
        let at = |state: EntryState| self.entries.iter().position(|entry| !entry.hub && entry.state == state);
        let Some(entry) = at(EntryState::Working).or_else(|| at(EntryState::Pending)) else { return false };
        self.entries[entry].state = EntryState::Done;
        self.done = (self.done + 1).min(self.total);
        true
    }

    /// Its doer is at the entry `n` now, as its own call says: the one it worked at is done. An entry done or skipped
    /// stays so: the doer looked back at it. Whether an entry changed.
    pub fn go_to(&mut self, n: u32) -> bool {
        self.number();
        let next = |entry: &PlanEntry| !entry.hub && entry.n == Some(n) && entry.state == EntryState::Pending;
        let Some(at) = self.entries.iter().position(next) else { return false };
        for entry in self.entries.iter_mut().filter(|entry| !entry.hub && entry.state == EntryState::Working) {
            entry.state = EntryState::Done;
            self.done += 1;
        }
        self.entries[at].state = EntryState::Working;
        true
    }

    /// Its doer ended and said which entries are not done (`left`, their numbers): every other one is, but those it
    /// skipped. After it the work's end ticks nothing by a guess (`close_done`).
    pub fn end_with(&mut self, left: &[u32]) {
        self.number();
        for entry in self.entries.iter_mut().filter(|entry| !entry.hub && entry.state != EntryState::Skipped) {
            let is_left = entry.n.is_some_and(|n| left.contains(&n));
            match (entry.state == EntryState::Done, is_left) {
                (true, true) => self.done = self.done.saturating_sub(1),
                (false, false) => self.done += 1,
                _ => {}
            }
            entry.state = if is_left { EntryState::Pending } else { EntryState::Done };
        }
        self.closed = true;
    }

    /// The words of the doer's last entry done now and not in the plan `before`: what the change has to tell.
    fn done_since(&self, before: Option<&Plan>) -> Option<String> {
        let was_done = |n: Option<u32>| {
            before.is_some_and(|before| {
                before.entries.iter().any(|old| old.n.is_some() && old.n == n && old.state == EntryState::Done)
            })
        };
        let done = |entry: &&PlanEntry| !entry.hub && entry.state == EntryState::Done && !was_done(entry.n);
        self.entries.iter().rfind(done).map(|entry| entry.text.clone())
    }

    /// Every entry is done or skipped.
    pub fn finished(&self) -> bool {
        self.entries.iter().all(|entry| matches!(entry.state, EntryState::Done | EntryState::Skipped))
    }

    /// The entry with the hub's own last step, if there is one.
    pub fn hub_entry(&self) -> Option<usize> {
        self.entries.iter().position(|entry| entry.hub)
    }

    /// The entries for a doer, in English: one a line, each with its number and state, the person's marked.
    pub fn lines(&self) -> String {
        let mut plan = self.clone();
        plan.number();
        let lines: Vec<String> = plan
            .entries
            .iter()
            .filter(|entry| !entry.hub)
            .map(|entry| {
                let yours = if entry.yours { " (the person's)" } else { "" };
                format!("{}. [{}] {}{yours}", entry.n.unwrap_or_default(), entry.state.as_str(), entry.text)
            })
            .collect();
        lines.join("\n")
    }

    /// The plan in the note an agent gets with a work that goes on (§2), in English: each entry with its number, the
    /// person's marked.
    pub fn for_agent(&self) -> String {
        format!(
            "This task goes on from an earlier one; its plan so far:\n{}\nKeep the words of the entries. Go on from the \
             first that is not done. Change the plan only if the task changed, and send it with task_plan. The \
             person's entries are what they asked while it went: keep them.",
            self.lines()
        )
    }

    /// The data of the event `work.plan`: who gave it, the count, the entries cut short with their states.
    pub fn event_data(&self) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|entry| {
                let mut data =
                    serde_json::json!({ "text": clean(&entry.text, EVENT_CHARS), "state": entry.state.as_str() });
                if let Some(n) = entry.n {
                    data["n"] = n.into();
                }
                if entry.yours {
                    data["yours"] = true.into();
                }
                data
            })
            .collect();
        serde_json::json!({ "from": self.from.as_str(), "done": self.done, "total": self.total, "entries": entries })
    }
}

/// How a doer reads the person's words said while it works, before the words (step 4 of docs/plans/continuous-talk-b9.md;
/// the agents' too since layer 3 of docs/plans/continuous-talk-b9-fixes.md): one shape for every doer.
pub const ADDED: &str = "The person adds, while you work:";

/// Words said one after another, as a doer reads them: one phrase as it is, several each in «».
pub fn added_words(added: &[String]) -> Option<String> {
    let added: Vec<&str> = added.iter().map(|text| text.trim()).filter(|text| !text.is_empty()).collect();
    match added.as_slice() {
        [] => None,
        [one] => Some(one.to_string()),
        many => Some(many.iter().map(|text| format!("«{text}»")).collect::<Vec<_>>().join(", then ")),
    }
}

/// What became of a person's words in a work, for its end (`work.end`'s `yours`): the words added on the way, the
/// «от вас» entries its plan got, and of them done, skipped (taken out included) and open. None when they added none
/// and its plan has none of theirs.
pub fn yours_of(work: &super::works::Work) -> Option<serde_json::Value> {
    let theirs: Vec<&PlanEntry> =
        work.plan.iter().flat_map(|plan| plan.entries.iter()).filter(|entry| entry.yours).collect();
    if work.notes.is_empty() && theirs.is_empty() {
        return None;
    }
    let count = |state: &[EntryState]| theirs.iter().filter(|entry| state.contains(&entry.state)).count();
    Some(serde_json::json!({
        "added": work.notes.len(),
        "placed": theirs.len(),
        "done": count(&[EntryState::Done]),
        "skipped": count(&[EntryState::Skipped]),
        "open": count(&[EntryState::Pending, EntryState::Working]),
    }))
}

/// Where and how the person's words made into the entry `n` were said: its receipt goes there (fix 18 of
/// docs/plans/continuous-talk-b9-fixes.md). None: no note of theirs holds it.
fn said_as(work: &super::works::Work, n: u32) -> Option<crate::core::origin::Origin> {
    work.notes.iter().find(|note| note.n == Some(n)).map(|note| note.origin.clone())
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
        let now = crate::utils::time::now_ms();
        let mut plan = Plan::made(given, sub, from, known.plan.as_ref(), held, now)?;
        // The doer's plan after it read the person's words, with none of them in it: the home puts them at its end.
        let homed = match from {
            PlanFrom::Native | PlanFrom::Tool if plan.taking => self.home_places(&known, &mut plan, now),
            _ => Vec::new(),
        };
        if known.plan.as_ref().is_some_and(|before| {
            before.entries == plan.entries && before.sub == plan.sub && before.taking == plan.taking
        }) {
            return Some(known);
        }
        let before = known.plan.as_ref().map(|before| {
            let mut before = before.clone();
            before.number();
            before
        });
        // The entries the person's taken words made (a folder work's next run): theirs, seen in its plan.
        let top = before.as_ref().map_or(0, |before| before.last);
        let homed_n = |n: u32| homed.iter().any(|(_, at, _)| *at == n);
        let theirs: Vec<(u32, String)> = plan
            .entries
            .iter()
            .filter(|entry| entry.yours && entry.n.is_some_and(|n| n > top && !homed_n(n)))
            .map(|entry| (entry.n.unwrap_or_default(), entry.text.clone()))
            .collect();
        // The steps done by this plan (step 5 of Б9): the last of them is the work's news, what came of it.
        let done_now = plan.done_since(before.as_ref());
        // Every entry closed: the step done now is the last, and the work's end tells what came of it — the step is the
        // telling itself, no news (fix 19 of docs/plans/continuous-talk-b9-fixes.md, recheck 100: «Сделано: показать
        // карточку и рассказать» was said just before the result).
        let closing = plan.entries.iter().all(|entry| matches!(entry.state, EntryState::Done | EntryState::Skipped));
        let work = self.works.update(work, |work| {
            work.plan = Some(plan);
            for (n, text) in &theirs {
                if let Some(at) = super::news::note_for(&work.notes, text) {
                    work.notes[at].n = Some(*n);
                }
            }
            for (at, n, _) in &homed {
                if let Some(note) = work.notes.get_mut(*at) {
                    note.n = Some(*n);
                }
            }
        })?;
        self.told(&work, "plan");
        let say = &super::pack::of(self.lang_of_work(&work)).work.say;
        // The doer's words: in the work's language, through the gate for outside text (layer 6, retold.rs).
        match done_now {
            Some(text) if closing => self.news_last(&work, say.step_done, &text),
            Some(text) => self.tell_entry(&work, say.step_done, &text, Tell::News, super::retold::Outside::Step, None),
            None => {}
        }
        for (n, text) in &theirs {
            self.placed_event(&work, *n, text, "end", crate::course::How::Seen, None);
        }
        for (_, n, text) in &homed {
            self.placed_event(&work, *n, text, "end", crate::course::How::Seen, Some(crate::course::DUOWAVE));
        }
        let last = homed.last().map(|(_, n, text)| (*n, text)).or(theirs.last().map(|(n, text)| (*n, text)));
        if let Some((n, text)) = last {
            let to = said_as(&work, n);
            self.tell_entry(&work, say.placed, text, Tell::Receipt, super::retold::Outside::Receipt, to);
        }
        Some(work)
    }

    /// The person's words its doer read and left out of its next plan, put at the plan's end as theirs (layer 3 of
    /// docs/plans/continuous-talk-b9-fixes.md: 618's wishes went as plain answers, never «от вас»), so none is lost.
    /// The doer's own placing goes first — its place tool, or a new entry of the plan it made after it read them —; the
    /// home only adds, and only words that ask something: a stop, a nod, a thanks or «как там?» alone, by «Чутьё»'s
    /// words in the person's language, asks nothing of a plan. The plan takes no more words after (`taking` ends). The
    /// notes' places among the work's notes, the entries' numbers and words.
    fn home_places(&self, work: &super::works::Work, plan: &mut Plan, now: u64) -> Vec<(usize, u32, String)> {
        let mut homed = Vec::new();
        for (at, note) in work.notes.iter().enumerate() {
            if note.read_at.is_none() || note.n.is_some() {
                continue;
            }
            if self.sense().reflex_only(&note.text, Some(self.lang_of_origin(&note.origin))) {
                continue;
            }
            let Ok(placed) = plan.placed(&Place { request: note.text.clone(), ..Place::default() }, now) else {
                break;
            };
            let text =
                placed.plan.entries.iter().find(|entry| entry.n == Some(placed.n)).map(|entry| entry.text.clone());
            *plan = placed.plan;
            homed.push((at, placed.n, text.unwrap_or_default()));
        }
        plan.taking = false;
        homed
    }

    /// A person's words placed in a work's plan by its doer (step 4 of docs/plans/continuous-talk-b9.md): kept as a
    /// plan given is (`work.changed`), with the event `work.placed`, how=told. A question that points at an entry by
    /// its place points at the same one after. The work and the entry's number, or why not, in English for the doer.
    pub fn plan_place(&self, work: &str, place: &Place) -> Result<(super::works::Work, u32), String> {
        let known = self.works.get(work).ok_or_else(|| "there is no such task".to_string())?;
        let now = crate::utils::time::now_ms();
        let plan = known.plan.clone().unwrap_or_else(|| Plan::empty(PlanFrom::Tool, now));
        let placed = plan.placed(place, now).map_err(Unplaced::words)?;
        let n = placed.n;
        let text = placed.plan.entries.iter().find(|entry| entry.n == Some(n)).map(|entry| entry.text.clone());
        let text = text.unwrap_or_default();
        let work = self
            .works
            .update(work, |work| {
                if let Some(entry) = work.question.as_mut().and_then(|question| question.entry.as_mut()) {
                    *entry = placed.moved(*entry);
                }
                work.plan = Some(placed.plan.clone());
                // The person's words this entry was made of: «учтено» on their line (step 5).
                if let Some(at) = super::news::note_for(&work.notes, &format!("{} {text}", place.request)) {
                    work.notes[at].n = Some(n);
                }
            })
            .ok_or_else(|| "there is no such task".to_string())?;
        self.told(&work, "plan");
        self.placed_event(&work, n, &text, place.way(), crate::course::How::Told, None);
        // Its news where the person listens: «Учтено: …», or «Убрано из плана: …».
        let say = &super::pack::of(self.lang_of_work(&work)).work.say;
        let line = if place.way() == "remove" { say.taken_out } else { say.placed };
        if work.state.paused() {
            // Held: said once it goes on.
            self.news.keep_mark(&work.id, Mark { line, text, n });
        } else {
            self.tell_entry(&work, line, &text, Tell::Receipt, super::retold::Outside::Receipt, said_as(&work, n));
        }
        Ok((work, n))
    }

    /// The marks that came while the work was held (`plan_place`), said now that it goes on.
    pub(super) fn tell_kept_marks(&self, work: &super::works::Work) {
        for Mark { line, text, n } in self.news.take_marks(&work.id) {
            self.tell_entry(work, line, &text, Tell::Receipt, super::retold::Outside::Receipt, said_as(work, n));
        }
    }

    /// A work's doer took the person's words (a folder work's runner as its next run, an agent as its next message, the
    /// screen's planner in its round): the entries new in its next plan are theirs, and what that plan leaves out the
    /// home places (`home_places`). A work with no plan yet takes nothing: its first plan was made with the words read.
    pub fn plan_taking(&self, work: &str) {
        let Some(known) = self.works.get(work) else { return };
        if known.plan.as_ref().is_none_or(|plan| plan.taking) {
            return;
        }
        self.works.update(work, |work| {
            if let Some(plan) = work.plan.as_mut() {
                plan.taking = true;
            }
        });
    }

    /// The event `work.placed`: an entry of a work's plan that a person's words made, changed or took out.
    /// `by`: who placed it when not the doer (`duowave`: the home, layer 3 of docs/plans/continuous-talk-b9-fixes.md).
    fn placed_event(
        &self,
        work: &super::works::Work,
        n: u32,
        text: &str,
        way: &str,
        how: crate::course::How,
        by: Option<&str>,
    ) {
        use crate::course::{self, kinds, Event};
        let Some(db) = self.works.db() else { return };
        let who = match by {
            Some(by) => by.to_string(),
            None => course::system(work.system.as_deref().unwrap_or(&work.executor)),
        };
        let mut data = serde_json::json!({ "n": n, "way": way });
        if by == Some(course::DUOWAVE) {
            data["by"] = "home".into();
        }
        let mut event =
            Event::new(work.course.clone().unwrap_or_else(|| course::NONE.into()), kinds::WORK_PLACED, who, how)
                .work(work.id.clone())
                .text(clean(text, EVENT_CHARS))
                .data(data);
        if let Some(system) = &work.system {
            event = event.system(system.clone());
        }
        db.course().write(event);
    }

    /// A work's doer is at the entry `n` of its plan now, by its own call (`Plan::go_to`): told as a plan given is, and
    /// the entry it left is done, news as any step done (step 5 of Б9).
    pub fn plan_at(&self, work: &str, n: u32) -> Option<super::works::Work> {
        let mut before = self.works.get(work)?.plan?;
        before.number();
        let work = self.plan_changed(work, |plan| plan.go_to(n))?;
        if let Some(text) = work.plan.as_ref().and_then(|plan| plan.done_since(Some(&before))) {
            let say = &super::pack::of(self.lang_of_work(&work)).work.say;
            self.tell_entry(&work, say.step_done, &text, Tell::News, super::retold::Outside::Step, None);
        }
        Some(work)
    }

    /// A work's doer ended and said which entries of its plan are not done (`Plan::end_with`), right before the end
    /// itself: no news, the end tells what came of it.
    pub fn plan_ended(&self, work: &str, left: &[u32]) -> Option<super::works::Work> {
        self.plan_changed(work, |plan| {
            plan.end_with(left);
            true
        })
    }

    /// A work's plan changed in place by `change`, when it says it did.
    fn plan_changed(&self, work: &str, change: impl FnOnce(&mut Plan) -> bool) -> Option<super::works::Work> {
        let known = self.works.get(work)?;
        let mut plan = known.plan.clone().filter(|plan| !plan.entries.is_empty())?;
        if !change(&mut plan) {
            return Some(known);
        }
        plan.at = crate::utils::time::now_ms();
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
            None => Plan::empty(PlanFrom::Hub, now).with_hub(text, state, now),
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

    fn plan_of(words: &[(&str, EntryState)]) -> Plan {
        let given = words.iter().map(|(text, state)| entry(text, *state)).collect();
        Plan::made(given, None, PlanFrom::Tool, None, None, 1).unwrap()
    }

    fn numbers(plan: &Plan) -> Vec<(u32, &str, bool)> {
        plan.entries.iter().map(|entry| (entry.n.unwrap_or_default(), entry.text.as_str(), entry.yours)).collect()
    }

    /// Step 4 of Б9: an entry keeps its number when the plan is sent again with the same words; a new one gets the
    /// next number, never one that was given before.
    #[test]
    fn numbers_never_change_and_never_come_back() {
        let first = plan_of(&[
            ("Найти рейсы", EntryState::Done),
            ("Отель", EntryState::Working),
            ("Такси", EntryState::Pending),
        ]);
        assert_eq!(numbers(&first), [(1, "Найти рейсы", false), (2, "Отель", false), (3, "Такси", false)]);
        let again = Plan::made(
            vec![entry("Отель", EntryState::Done), entry("Ужин", EntryState::Pending)],
            None,
            PlanFrom::Tool,
            Some(&first),
            None,
            2,
        )
        .unwrap();
        assert_eq!(numbers(&again), [(2, "Отель", false), (4, "Ужин", false)], "«Такси» was 3: no other gets it");
        assert_eq!(again.last, 4);
        // A plan kept before numbers is numbered in its order.
        let mut old = first.clone();
        old.last = 0;
        old.entries.iter_mut().for_each(|entry| entry.n = None);
        old.number();
        assert_eq!(numbers(&old), numbers(&first));
    }

    /// A doer places the person's words: after a step, in place of one, the removal of one, at the end before the
    /// hub's own; a done step and the hub's are never changed, a number not there is named back.
    #[test]
    fn a_persons_words_are_placed_where_the_doer_says() {
        let plan = plan_of(&[
            ("Найти рейсы", EntryState::Done),
            ("Отель", EntryState::Working),
            ("Такси", EntryState::Pending),
        ])
        .with_hub("Отправить ветку", EntryState::Pending, 2);
        let after =
            |n| Place { request: "Сравнить завтраки".into(), after: Some(n), ..Place::default() };
        let placed = plan.placed(&after(2), 3).unwrap();
        assert_eq!(placed.n, 5);
        assert_eq!(placed.inserted, Some(2));
        assert_eq!(
            numbers(&placed.plan),
            [
                (1, "Найти рейсы", false),
                (2, "Отель", false),
                (5, "Сравнить завтраки", true),
                (3, "Такси", false),
                (4, "Отправить ветку", false)
            ]
        );
        assert_eq!(placed.plan.total, plan.total + 1);
        assert_eq!(placed.moved(2), 3, "a question on «Такси» still points at it");
        let first = plan.placed(&after(0), 3).unwrap();
        assert_eq!(first.plan.entries[0].text, "Сравнить завтраки");
        let end = plan.placed(&Place { request: "Ужин".into(), ..Place::default() }, 3).unwrap();
        assert_eq!(numbers(&end.plan)[3], (5, "Ужин", true), "at the end, before the hub's own");
        let changed = plan.placed(&Place { request: "Отель у моря".into(), change: Some(2), ..Place::default() }, 3);
        assert_eq!(numbers(&changed.unwrap().plan)[1], (2, "Отель у моря", true));
        let removed = plan.placed(&Place { remove: Some(3), ..Place::default() }, 3).unwrap();
        assert_eq!((removed.plan.entries[2].state, removed.plan.entries[2].yours), (EntryState::Skipped, true));
        assert_eq!(plan.placed(&Place { remove: Some(1), ..Place::default() }, 3), Err(Unplaced::Done(1)));
        assert_eq!(
            plan.placed(&Place { request: "x".into(), change: Some(4), ..Place::default() }, 3),
            Err(Unplaced::Hub(4))
        );
        assert_eq!(plan.placed(&after(9), 3), Err(Unplaced::NoEntry(9)));
        assert_eq!(plan.placed(&Place::default(), 3), Err(Unplaced::Empty));
        assert!(Unplaced::NoEntry(9).words().contains("no entry 9"));
    }

    /// A full plan lets its first done entry of the agent's go to make room; with none done it is full.
    #[test]
    fn a_full_plan_makes_room_from_its_done_entries() {
        let full: Vec<(String, EntryState)> = (0..ENTRIES)
            .map(|n| (format!("Шаг {n}"), if n < 2 { EntryState::Done } else { EntryState::Pending }))
            .collect();
        let full: Vec<(&str, EntryState)> = full.iter().map(|(text, state)| (text.as_str(), *state)).collect();
        let plan = plan_of(&full);
        let placed = plan.placed(&Place { request: "Ещё шаг".into(), after: Some(5), ..Place::default() }, 2).unwrap();
        assert_eq!(placed.plan.entries.len(), ENTRIES);
        assert_eq!(placed.dropped, Some(0));
        assert_eq!(placed.plan.entries[4].text, "Ещё шаг", "after «Шаг 4», which moved up by one");
        assert_eq!((placed.plan.done, placed.plan.total), (2, ENTRIES + 1), "the let-go entry is counted still");
        let busy: Vec<(&str, EntryState)> = full.iter().map(|(text, _)| (*text, EntryState::Pending)).collect();
        assert_eq!(plan_of(&busy).placed(&Place { request: "x".into(), ..Place::default() }, 2), Err(Unplaced::Full));
    }

    /// An agent that sends its plan again does not drop what the person asked: their entry stays after the one it
    /// followed. After a folder work's run took the person's words, what its next plan adds is theirs, once.
    #[test]
    fn the_persons_entries_stay_and_taken_words_become_theirs() {
        let plan = plan_of(&[("Отель", EntryState::Working), ("Такси", EntryState::Pending)]);
        let placed =
            plan.placed(&Place { request: "Завтраки".into(), after: Some(1), ..Place::default() }, 2).unwrap().plan;
        let again = Plan::made(
            vec![entry("Отель", EntryState::Done), entry("Такси", EntryState::Working)],
            None,
            PlanFrom::Tool,
            Some(&placed),
            None,
            3,
        )
        .unwrap();
        assert_eq!(numbers(&again), [(1, "Отель", false), (3, "Завтраки", true), (2, "Такси", false)]);
        let mut taking = plan.clone();
        taking.taking = true;
        let same = Plan::made(
            vec![entry("Отель", EntryState::Done), entry("Такси", EntryState::Pending)],
            None,
            PlanFrom::Native,
            Some(&taking),
            None,
            2,
        )
        .unwrap();
        assert!(same.taking, "nothing new yet: still taking");
        let theirs = Plan::made(
            vec![
                entry("Отель", EntryState::Done),
                entry("Такси", EntryState::Pending),
                entry("Ужин", EntryState::Pending),
            ],
            None,
            PlanFrom::Native,
            Some(&same),
            None,
            3,
        )
        .unwrap();
        assert_eq!(numbers(&theirs)[2], (3, "Ужин", true));
        assert!(!theirs.taking);
        let next = Plan::made(
            vec![
                entry("Отель", EntryState::Done),
                entry("Такси", EntryState::Done),
                entry("Счёт", EntryState::Pending),
            ],
            None,
            PlanFrom::Native,
            Some(&theirs),
            None,
            4,
        )
        .unwrap();
        assert_eq!(numbers(&next), [(1, "Отель", false), (2, "Такси", false), (3, "Ужин", true), (4, "Счёт", false)]);
        assert!(next.for_agent().contains("3. [pending] Ужин (the person's)"));
        assert_eq!(next.event_data()["entries"][2]["yours"], true);
    }

    fn states(plan: &Plan) -> Vec<EntryState> {
        plan.entries.iter().map(|entry| entry.state).collect()
    }

    /// A screen run said «Готово» with one step of three ticked (24.12): its planner sent the plan once and never
    /// again. Now each of its calls names the step it is at, and the one it left is done.
    #[test]
    fn a_doer_that_goes_to_another_entry_has_done_the_one_it_was_at() {
        use EntryState::{Done, Pending, Working};
        let mut plan = plan_of(&[("Открыть Blender", Pending), ("Выбрать режим", Pending), ("Показать", Pending)]);
        assert!(plan.go_to(1));
        assert_eq!((states(&plan), plan.done), (vec![Working, Pending, Pending], 0));
        assert!(!plan.go_to(1), "it is there already");
        assert!(plan.go_to(2));
        assert_eq!((states(&plan), plan.done), (vec![Done, Working, Pending], 1));
        assert!(!plan.go_to(1), "it looked back: done stays done");
        assert!(!plan.go_to(0) && !plan.go_to(9), "no such entry");
        assert_eq!((states(&plan), plan.done), (vec![Done, Working, Pending], 1));
        // The one jumped over is not done by it.
        let mut jumped = plan_of(&[("Открыть", Working), ("Выбрать", Pending), ("Показать", Pending)]);
        assert!(jumped.go_to(3));
        assert_eq!((states(&jumped), jumped.done), (vec![Done, Pending, Working], 1));
    }

    #[test]
    fn a_doer_s_word_at_the_end_closes_the_plan_and_what_is_left_stays_left() {
        use EntryState::{Done, Pending, Skipped, Working};
        let of = || plan_of(&[("Открыть", Done), ("Чайник", Working), ("Куб", Skipped), ("Показать", Pending)]);
        let mut all = of();
        all.end_with(&[]);
        assert_eq!((states(&all), all.done), (vec![Done, Done, Skipped, Done], 3));
        assert!(all.finished());
        let mut left = of();
        left.end_with(&[1, 2]);
        assert_eq!((states(&left), left.done), (vec![Pending, Pending, Skipped, Done], 1));
        assert!(!left.close_done(), "the work's end ticks nothing by a guess after it");
        assert_eq!(left.done, 1);
        assert!(!left.carried(false, 2).closed, "a run that goes on with the plan closes it anew");
        // The hub's own entry is the hub's to close.
        let mut hubs = of().with_hub("Отправить ветку", Pending, 2);
        hubs.end_with(&[]);
        assert_eq!((states(&hubs), hubs.done), (vec![Done, Done, Skipped, Done, Pending], 3));
    }

    #[test]
    fn a_tools_place_reads_its_numbers() {
        let place = Place::of(&serde_json::json!({ "request": "Ужин", "after": "#3" }));
        assert_eq!((place.request.as_str(), place.after, place.way()), ("Ужин", Some(3), "after"));
        assert_eq!(Place::of(&serde_json::json!({ "remove": 2 })).way(), "remove");
        assert_eq!(Place::of(&serde_json::json!({ "text": "x" })).way(), "end");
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
