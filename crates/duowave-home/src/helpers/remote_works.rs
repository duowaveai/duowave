//! A Турбо's works in folders, led from the hub (docs/plans/self-host.md, stage 2, 2.2; block В of
//! docs/plans/router-and-works.md). The hub begins a work in a folder of a Турбо; the work runs there, and its face —
//! its state, steps, questions, budget, deals and course — stays on the hub. The letters go to the Турбо's
//! `/home/v1/works/call` (home_server/works.rs there); a run's journal is read at `/home/v1/works/runs/…` only when
//! someone opens it. This file holds what the letters carry, both sides' words.
//!
//! A work the hub began is marked so on the Турбо: what it tells goes into a numbered log of that work, never to the
//! Турбо's own listeners, so the Турбо writes neither deals nor course events for it. The hub reads the log after the
//! last number it has, and the numbers are kept on both sides: a dropped link or a restart loses nothing.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::contract::Ability;
use super::remote::RemoteHelper;
use super::{Giver, Helpers};
use crate::course::{self, kinds, Event};
use crate::router::budgets::{Act, Budget, Scope, Spending};
use crate::router::pool::PriceSource;
use crate::router::{Answerer, Bill, Billing, Outcome, Reason, Seat, Spent, Tokens, WorkerAsk, WorkerDeal};
use crate::storage::{Db, StateStore};
use crate::talk::folder::{
    deal_key, FolderDoing, FolderEnd, FolderStart, FolderTold, FolderWhy, PortEvent, PortListener, WorkerDoor,
    WorksPort,
};
use crate::talk::folder_route::{qualified, Page, RemotePort, RemotePorts};
use crate::talk::plans::PlanEntry;
use crate::utils::time::now_ms;

/// The Турбо's path of the works' letters.
pub const PATH: &str = "/home/v1/works/call";
/// Where a run's journal is read there: `<JOURNAL>/<work>`, `…/<n>/log?after=`, `…/<n>/raw`.
pub const JOURNAL: &str = "/home/v1/works/runs";
/// A look at the events gives at most this many of one work; the rest at the next look, at once.
pub const PAGE: usize = 200;

/// What the hub's door said of a work, sent with its start and with each nudge: the budget that holds and where it
/// comes from, what the work spent by the hub's deals of its runs up to the run `upto`, and whether the regulator keeps
/// the agent's model in. The Турбо counts its runs after `upto` on top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub budget: Budget,
    pub scope: Scope,
    #[serde(default)]
    pub spent: Spending,
    #[serde(default)]
    pub upto: u32,
    #[serde(default)]
    pub closed: bool,
}

impl Word {
    pub fn of(deal: &WorkerDeal, upto: u32) -> Word {
        Word { budget: deal.budget.clone(), scope: deal.scope, spent: deal.spent, upto, closed: deal.closed }
    }
}

/// A run's spending as it crosses the link: [`Spent`] without its key, which is the hub's
/// (`work:folder:<work>@<Турбо>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSpent {
    pub provider: String,
    pub model: String,
    pub kind: String,
    pub cloud: bool,
    pub seat: Seat,
    pub reason: String,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default)]
    pub rounds: u32,
    #[serde(default)]
    pub ms: u64,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bill: Option<RunBill>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunBill {
    pub via: String,
    pub billing: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd_micro: Option<u64>,
    pub from: PriceSource,
}

impl RunSpent {
    pub fn of(spent: &Spent) -> RunSpent {
        RunSpent {
            provider: spent.by.provider.clone(),
            model: spent.by.model.clone(),
            kind: spent.by.kind.as_str().to_string(),
            cloud: spent.by.cloud,
            seat: spent.by.seat,
            reason: spent.by.reason.as_str().to_string(),
            tokens: spent.tokens,
            rounds: spent.rounds,
            ms: spent.ms,
            outcome: spent.outcome.as_str().to_string(),
            bill: spent.bill.as_ref().map(|bill| RunBill {
                via: bill.via.clone(),
                billing: bill.billing.as_str().to_string(),
                usd_micro: bill.usd_micro,
                from: bill.from,
            }),
        }
    }

    /// The deal to close on the hub, by its key there.
    pub fn spent(&self, key: String) -> Spent {
        Spent {
            key,
            by: Answerer {
                provider: self.provider.clone(),
                model: self.model.clone(),
                kind: crate::config::DialogProvider::parse(&self.kind).unwrap_or(crate::config::DialogProvider::None),
                cloud: self.cloud,
                seat: self.seat,
                reason: reason_of(&self.reason),
            },
            tokens: self.tokens,
            rounds: self.rounds,
            ms: self.ms,
            outcome: Outcome::parse(&self.outcome),
            bill: self.bill.as_ref().map(|bill| Bill {
                via: bill.via.clone(),
                billing: Billing::parse(&bill.billing).unwrap_or(Billing::Agent),
                usd_micro: bill.usd_micro,
                from: bill.from,
            }),
        }
    }

    /// What it adds to a work's spending, as the hub's deals would count it.
    pub fn add_to(&self, spending: &mut Spending) {
        match self.bill.as_ref().and_then(|bill| bill.usd_micro) {
            Some(usd_micro) => spending.usd_micro += usd_micro,
            None => spending.unpriced += 1,
        }
        spending.tokens.add(self.tokens);
    }
}

/// A reason as [`Reason::as_str`] wrote it.
fn reason_of(text: &str) -> Reason {
    match text {
        "rule:command" => Reason::RuleCommand,
        "rule:hard" => Reason::RuleHard,
        "rule:short" => Reason::RuleShort,
        "backup" => Reason::Backup,
        "sight" => Reason::Sight,
        _ => match (text.strip_prefix("table:"), text.strip_prefix("budget:").and_then(Act::parse)) {
            (Some(rule), _) => Reason::Table(rule.to_string()),
            (_, Some(act)) => Reason::Budget(act),
            _ => Reason::Seat,
        },
    }
}

/// How a work ended, as the letters say it.
pub fn end_word(end: FolderEnd) -> &'static str {
    match end {
        FolderEnd::Ready => "ready",
        FolderEnd::Unfinished => "unfinished",
        FolderEnd::Failed => "failed",
        FolderEnd::Stopped => "stopped",
    }
}

pub fn end_of(word: &str) -> FolderEnd {
    match word {
        "ready" => FolderEnd::Ready,
        "failed" => FolderEnd::Failed,
        "stopped" => FolderEnd::Stopped,
        _ => FolderEnd::Unfinished,
    }
}

/// What a work's end tells besides [`FolderTold`]: the files it changed with their lines, whether its folder has a
/// remote to send the branch to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Changes {
    pub counts: Vec<(String, u32, u32)>,
    pub files: Vec<String>,
    pub remote: bool,
}

/// One event of a work the hub began, as the Турбо keeps it for the hub.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum LinkEvent {
    /// The notes said on the way went to the agent.
    Taken,
    /// Who answers it now.
    Model { provider: String, model: String },
    /// A plan's limit holds it.
    Waits {
        #[serde(default)]
        until: Option<u64>,
        agent: String,
        /// It waits for the agent's sign-in, not for a limit (docs/plans/agent-sessions.md, stage 2). Said as a wait, so
        /// that an older hub reads it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        signin: bool,
    },
    /// The wait is over.
    Goes,
    /// Its budget is used up: the person is asked to add or stop; the work waits for a nudge.
    Budget {
        budget: Budget,
        scope: Scope,
        #[serde(default)]
        spent: Spending,
        #[serde(default)]
        step: Option<Act>,
    },
    /// «С планом»: the plan waits for «да».
    Plan { plan: String },
    /// The agent's own plan.
    Planned { entries: Vec<PlanEntry> },
    /// A run ended: a deal to close on the hub.
    Ran { run: u32, spent: RunSpent },
    /// The work ended: how, and what it came to.
    Ended {
        end: String,
        told: FolderTold,
        #[serde(default)]
        changes: Changes,
    },
    /// A step of a run as an event of the work's course, without its course and work: the hub's are put in.
    Step { event: Event },
    /// The Турбо stopped while the work went on: it was interrupted there, and goes on when the hub says «again».
    Cut,
}

/// An event with its number in the work's log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Numbered {
    pub n: u64,
    pub at: u64,
    pub event: LinkEvent,
}

/// A work folder of the Турбо, as the hub lists it: its id and name, its other names, whether the Турбо found it by
/// itself, and the system that does its works by the Турбо's own setup (`duowave` — the folder path).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListedFolder {
    pub id: String,
    pub name: String,
    pub names: Vec<String>,
    pub found: bool,
    pub system: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListedAgent {
    pub id: String,
    pub title: String,
}

/// The answer to `folders`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Listed {
    pub folders: Vec<ListedFolder>,
    pub agents: Vec<ListedAgent>,
}

/// One work in the answer to `events`: whether the Турбо has it, its events after the number asked, its last number,
/// whether it goes on and what it is at; `more` — the page was full, ask again at once.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub known: bool,
    pub events: Vec<Numbered>,
    pub last: u64,
    pub going: bool,
    pub doing: Option<FolderDoing>,
    /// What it waits for is the agent's sign-in: `doing` says a wait then, the word an older hub knows.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub signin: bool,
    pub more: bool,
}

impl Look {
    /// A look at a work going on or ended, with what it is at in words every version reads.
    pub fn of(events: Vec<Numbered>, last: u64, going: bool, doing: Option<FolderDoing>, more: bool) -> Look {
        let signin = doing == Some(FolderDoing::WaitsSignin);
        let doing = if signin { Some(FolderDoing::Waits(None)) } else { doing };
        Look { known: true, events, last, going, doing, signin, more }
    }
}

/// A work to begin, as the letter `start` carries it: the id the hub chose for it, and the rest of [`FolderStart`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StartLetter {
    pub id: String,
    pub folder: String,
    pub task: String,
    pub title: String,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub resume: String,
    pub set: Option<String>,
    pub way: Option<String>,
}

impl StartLetter {
    pub fn of(id: &str, start: &FolderStart) -> StartLetter {
        StartLetter {
            id: id.to_string(),
            folder: start.folder.clone(),
            task: start.task.clone(),
            title: start.title.clone(),
            agent: start.agent.clone(),
            model: start.model.clone(),
            resume: start.resume.clone(),
            set: start.set.clone(),
            way: start.way.clone(),
        }
    }

    pub fn start(&self) -> FolderStart {
        FolderStart {
            folder: self.folder.clone(),
            task: self.task.clone(),
            title: self.title.clone(),
            agent: self.agent.clone(),
            model: self.model.clone(),
            resume: self.resume.clone(),
            set: self.set.clone(),
            way: self.way.clone(),
        }
    }
}

/// A letter of the hub: `{verb, work?, …}`.
///
/// - `folders` → [`Listed`];
/// - `start {start, word}` → `{}`: the work begins with the hub's id; a resent start of the same work is no new one;
/// - `add {work, text}` → `{added}`; `again {work, text, resume, word?}`, `pushing {work, text, word?}`,
///   `switch {work, set}` → `{}`;
/// - `stop {work}` → `{stopped}`; `nudge {work, word?}` → `{nudged}`; `dealt {work, run, deal}` → `{}`;
/// - `told {work}` → `{told, changes}`; `confirm {folder, yes}` → `{done}`;
/// - `events {since: {<work>: <n>}}` → `{works: {<work>: Look}}`.
///
/// A refusal comes back as `{refused: <words>}`; only the hub's own works are answered.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Letter {
    pub verb: String,
    pub work: Option<String>,
    pub start: Option<StartLetter>,
    pub word: Option<Word>,
    pub text: Option<String>,
    pub resume: Option<String>,
    pub set: Option<String>,
    pub run: Option<u32>,
    pub deal: Option<i64>,
    pub folder: Option<String>,
    pub yes: Option<bool>,
    pub since: std::collections::BTreeMap<String, u64>,
}

// ─── The hub's side: one Турбо's works as a port, every Турбо's together ───

/// How often the works followed are looked at; how often a Турбо's folders are listed.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const LIST_EVERY: Duration = Duration::from_secs(60);
/// A start the Турбо has not taken in this long ends the work: the Турбо did not answer.
const START_FOR: Duration = Duration::from_secs(120);
/// How many full pages of events one look reads at most.
const PAGES: usize = 5;
/// The ended works a Турбо's list keeps for what they came to.
const ENDED_KEPT: usize = 100;
/// The contract's version from which a Турбо's works in folders go over the link.
pub const SINCE: u32 = 4;
/// The state store's kind: the works followed, by Турбо.
const KIND: &str = "remote-works";
/// The letters that carry the hub's door's word of the work.
const WORDED: [&str; 4] = ["start", "again", "pushing", "nudge"];

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Why a letter did not go: the Турбо away (the letter goes again later), or refused in its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    Away(String),
    Refused(String),
}

/// A letter to a Турбо and its answer.
pub type Call = Arc<dyn Fn(Value) -> BoxFuture<'static, Result<Value, Failed>> + Send + Sync>;
/// A page of a Турбо's journal of a work, by its path under [`JOURNAL`].
pub type Read = Arc<dyn Fn(String) -> BoxFuture<'static, Result<Page, String>> + Send + Sync>;

/// A Турбо whose works in folders the hub leads: its entry, its name, the ways to write to it and to read its journal.
#[derive(Clone)]
pub struct Turbo {
    pub entry: String,
    pub name: String,
    pub call: Call,
    pub read: Read,
}

/// The Турбо that give their works in folders over the link now.
pub type Source = Arc<dyn Fn() -> Vec<Turbo> + Send + Sync>;

/// Whether the hub leads a Турбо's works in folders over the link: it gives works, and its contract has them.
pub fn serves(remote: &RemoteHelper) -> bool {
    remote.gives(Ability::Works) && remote.status().is_some_and(|status| status.contract.version >= SINCE)
}

/// The Турбо of this hub whose works in folders go over the link now, each written to with its credential.
pub fn source_of(helpers: &Arc<Helpers>) -> Source {
    let helpers = Arc::downgrade(helpers);
    Arc::new(move || {
        let Some(helpers) = helpers.upgrade() else { return Vec::new() };
        helpers
            .pick_all(Ability::Works)
            .into_iter()
            .filter_map(|giver| match giver {
                Giver::Helper(remote) if serves(&remote) => {
                    let entry = remote.id().to_string();
                    let name = helpers.entry(&entry).map_or_else(|| entry.clone(), |setting| setting.name);
                    Some(Turbo { entry, name, call: call_of(remote.clone()), read: read_of(remote) })
                }
                _ => None,
            })
            .collect()
    })
}

/// Whether the hub leads the works in folders of a Турбо, by its entry.
pub type Served = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Whether the hub leads the works in folders of the Турбо `entry` now: its system `duowave` is then not offered as a
/// system of the hub (helpers/remote_systems.rs).
pub fn served_by(helpers: &Arc<Helpers>) -> Served {
    let helpers = Arc::downgrade(helpers);
    Arc::new(move |entry: &str| {
        helpers.upgrade().and_then(|helpers| helpers.looked(entry)).is_some_and(|remote| serves(&remote))
    })
}

/// A Турбо's answer: what it gave, or its refusal (`{refused: <words>}`).
pub fn answered(answer: Value) -> Result<Value, Failed> {
    match answer.get("refused") {
        Some(words) => Err(Failed::Refused(words.as_str().unwrap_or_default().to_string())),
        None => Ok(answer),
    }
}

fn away() -> Failed {
    Failed::Away(crate::tr!(devices::turbo_did_not_answer))
}

/// A letter to one Турбо at its `/home/v1/works/call`.
fn call_of(remote: Arc<RemoteHelper>) -> Call {
    Arc::new(move |letter: Value| {
        let (url, key) = (format!("{}{PATH}", remote.base().trim_end_matches('/')), remote.credential());
        Box::pin(async move {
            let response = crate::utils::http::client_without_redirects()
                .post(url)
                .bearer_auth(key)
                .timeout(Duration::from_secs(15))
                .json(&letter)
                .send()
                .await
                .map_err(|_| away())?;
            let status = response.status();
            let answer: Value = response.json().await.unwrap_or(Value::Null);
            if !status.is_success() {
                let words = answer.get("message").and_then(Value::as_str).map(str::to_string);
                let words = words.unwrap_or_else(|| crate::tr!(devices::turbo_refused_http, status = status.as_u16()));
                // The bridge's «not on the link», a gateway starting: the letter goes again.
                return Err(match status.as_u16() {
                    502..=504 => Failed::Away(words),
                    _ => Failed::Refused(words),
                });
            }
            answered(answer.get("message").cloned().unwrap_or(Value::Null))
        })
    })
}

/// A page of one Турбо's journal, as it answered.
fn read_of(remote: Arc<RemoteHelper>) -> Read {
    Arc::new(move |path: String| {
        let (url, key) = (format!("{}{JOURNAL}/{path}", remote.base().trim_end_matches('/')), remote.credential());
        Box::pin(async move {
            let response = crate::utils::http::client_without_redirects()
                .get(url)
                .bearer_auth(key)
                .timeout(Duration::from_secs(15))
                .send()
                .await
                .map_err(|_| crate::tr!(devices::turbo_did_not_answer))?;
            let header =
                |name: &str| response.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
            let (kind, disposition) = (header("content-type").unwrap_or_default(), header("content-disposition"));
            let status = response.status().as_u16();
            let bytes = response.bytes().await.map_err(|_| crate::tr!(devices::turbo_did_not_answer))?.to_vec();
            Ok(Page { status, kind, disposition, bytes })
        })
    })
}

/// A work the hub began on a Турбо, as the hub follows it; kept over the hub's restarts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Follow {
    /// The Турбо's id of it; the hub's is `<id>@<entry>`.
    id: String,
    folder: String,
    title: String,
    agent: String,
    resume: String,
    /// The last number of its log the hub heard.
    n: u64,
    /// The last run the hub heard of, its deal closed.
    ran: u32,
    /// The Турбо took its start; when it was asked to (ms).
    begun: bool,
    asked: u64,
    going: bool,
    doing: Option<FolderDoing>,
    /// It waits for its agent's sign-in there.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    signin: bool,
    ended: bool,
    told: Option<FolderTold>,
    changes: Changes,
    /// The letters not sent yet, in order.
    letters: Vec<Value>,
    /// When it last changed (ms): of the ended, the oldest go first.
    at: u64,
}

/// What every Турбо's works share: the database of the course and of the list kept, the executor's ears, the door.
struct Shared {
    db: Arc<Db>,
    store: StateStore<Follow>,
    listeners: Mutex<Vec<PortListener>>,
    door: OnceLock<WorkerDoor>,
}

impl Shared {
    fn emit(&self, event: PortEvent) {
        let listeners: Vec<PortListener> = locked(&self.listeners).clone();
        for listener in listeners {
            listener(event.clone());
        }
    }
}

/// One Турбо's works in folders as the hub leads them: a [`WorksPort`] from its cache, its letters sent in the
/// background, in order, again while the Турбо is away. The port is synchronous: a refusal comes back as the work's end.
pub struct RemoteWorks {
    entry: String,
    name: Mutex<String>,
    call: Mutex<Option<Call>>,
    read: Mutex<Option<Read>>,
    listed: Mutex<Option<(Instant, Listed)>>,
    follows: Mutex<BTreeMap<String, Follow>>,
    sending: tokio::sync::Mutex<()>,
    shared: Arc<Shared>,
    me: Weak<RemoteWorks>,
}

impl RemoteWorks {
    fn new(entry: &str, shared: Arc<Shared>) -> Arc<RemoteWorks> {
        let follows = shared.store.get(entry).into_iter().map(|follow| (follow.id.clone(), follow)).collect();
        Arc::new_cyclic(|me| RemoteWorks {
            entry: entry.to_string(),
            name: Mutex::new(entry.to_string()),
            call: Mutex::new(None),
            read: Mutex::new(None),
            listed: Mutex::new(None),
            follows: Mutex::new(follows),
            sending: tokio::sync::Mutex::new(()),
            shared,
            me: me.clone(),
        })
    }

    /// Seen giving works now: its name and the ways to it, as the helpers have them.
    fn seen(&self, turbo: &Turbo) {
        *locked(&self.name) = turbo.name.clone();
        *locked(&self.call) = Some(turbo.call.clone());
        *locked(&self.read) = Some(turbo.read.clone());
    }

    pub fn entry(&self) -> &str {
        &self.entry
    }

    pub fn name(&self) -> String {
        locked(&self.name).clone()
    }

    /// The hub's id of a work here.
    fn target(&self, id: &str) -> String {
        qualified(id, &self.entry)
    }

    fn follow(&self, id: &str) -> Option<Follow> {
        locked(&self.follows).get(id).cloned()
    }

    /// The works followed, whole, into the store; of the ended, the oldest beyond [`ENDED_KEPT`] go.
    fn keep(&self, follows: &mut BTreeMap<String, Follow>) {
        let mut ended: Vec<(u64, String)> =
            follows.values().filter(|follow| follow.ended).map(|follow| (follow.at, follow.id.clone())).collect();
        if ended.len() > ENDED_KEPT {
            ended.sort();
            for (_, id) in &ended[..ended.len() - ENDED_KEPT] {
                follows.remove(id);
            }
        }
        self.shared.store.set(&self.entry, follows.values().cloned().collect());
    }

    /// A change of a work followed, kept at once.
    fn change<R>(&self, id: &str, change: impl FnOnce(&mut Follow) -> R) -> Option<R> {
        let mut follows = locked(&self.follows);
        let follow = follows.get_mut(id)?;
        let result = change(follow);
        follow.at = now_ms();
        self.keep(&mut follows);
        Some(result)
    }

    /// A letter of a work: after the ones before it, in the background.
    fn post(&self, id: &str, letter: Value) {
        if self.change(id, |follow| follow.letters.push(letter)).is_some() {
            self.send_soon();
        }
    }

    fn send_soon(&self) {
        let (Some(me), Ok(handle)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else { return };
        handle.spawn(async move { me.send().await });
    }

    /// What the hub's door says of a work now: sent with its start, «again» and a nudge, asked as the letter goes.
    fn word(&self, id: &str, agent: &str, upto: u32) -> Option<Word> {
        let door = self.shared.door.get()?;
        let ask = WorkerAsk {
            agent: agent.to_string(),
            model: None,
            cloud: true,
            folder: None,
            work: None,
            spent: Spending::default(),
        };
        Some(Word::of(&door(&deal_key(&self.target(id)), ask), upto))
    }

    fn listed_folder(&self, folder: &str) -> Option<ListedFolder> {
        let listed = locked(&self.listed);
        listed.as_ref()?.1.folders.iter().find(|listed| listed.id == folder).cloned()
    }

    /// One look: the letters waiting, the list when due, the events of the works followed.
    pub async fn look(&self) {
        self.send().await;
        self.list().await;
        for _ in 0..PAGES {
            if !self.events().await {
                break;
            }
        }
    }

    /// The letters waiting, in order, while the Турбо takes them; a start not taken in time ends its work.
    pub async fn send(&self) {
        let _one = self.sending.lock().await;
        let call = locked(&self.call).clone();
        while let Some(call) = &call {
            let next = locked(&self.follows)
                .values()
                .find_map(|follow| follow.letters.first().map(|letter| (follow.id.clone(), letter.clone())));
            let Some((id, letter)) = next else { break };
            // The door's word is asked as the letter goes: what the hub dealt by then.
            let mut sending = letter.clone();
            if WORDED.contains(&letter["verb"].as_str().unwrap_or_default()) {
                if let Some(follow) = self.follow(&id) {
                    sending["word"] = json!(self.word(&id, &follow.agent, follow.ran));
                }
            }
            match call(sending).await {
                Ok(_) => self.sent(&id, &letter, None),
                Err(Failed::Refused(words)) => self.sent(&id, &letter, Some(words)),
                Err(Failed::Away(_)) => break,
            }
        }
        self.late();
    }

    fn sent(&self, id: &str, letter: &Value, refused: Option<String>) {
        let verb = letter["verb"].as_str().unwrap_or_default().to_string();
        let target = self.target(id);
        let ended = self.change(id, |follow| {
            if follow.letters.first() == Some(letter) {
                follow.letters.remove(0);
            }
            match (&refused, verb.as_str()) {
                (None, "start") => {
                    follow.begun = true;
                    None
                }
                (Some(words), "start" | "again" | "pushing") if !follow.ended => {
                    Some(ended_failed(follow, &target, words))
                }
                _ => None,
            }
        });
        if let Some(words) = &refused {
            tracing::info!(target: "works", "{target}: the Турбо refused the letter {verb}: {words}");
        }
        if let Some(Some(event)) = ended {
            self.shared.emit(event);
        }
    }

    /// The starts the Турбо has not taken in [`START_FOR`]: their works end; a stop goes after, should one have begun.
    fn late(&self) {
        let now = now_ms();
        let late: Vec<String> = locked(&self.follows)
            .values()
            .filter(|follow| !follow.begun && !follow.ended)
            .filter(|follow| now.saturating_sub(follow.asked) > START_FOR.as_millis() as u64)
            .map(|follow| follow.id.clone())
            .collect();
        for id in late {
            let target = self.target(&id);
            let ended = self.change(&id, |follow| {
                follow.letters = vec![json!({ "verb": "stop", "work": follow.id })];
                ended_failed(follow, &target, &crate::tr!(devices::turbo_did_not_answer))
            });
            if let Some(event) = ended {
                self.shared.emit(event);
            }
        }
    }

    /// The Турбо's folders and agents, when the last list is old.
    async fn list(&self) {
        let due = locked(&self.listed).as_ref().is_none_or(|(at, _)| at.elapsed() >= LIST_EVERY);
        let call = locked(&self.call).clone();
        let (true, Some(call)) = (due, call) else { return };
        if let Ok(Ok(listed)) = call(json!({ "verb": "folders" })).await.map(serde_json::from_value::<Listed>) {
            *locked(&self.listed) = Some((Instant::now(), listed));
        }
    }

    /// The events of the works followed after the numbers heard: true — a page came full, look again.
    async fn events(&self) -> bool {
        let since: BTreeMap<String, u64> = locked(&self.follows)
            .values()
            .filter(|follow| follow.begun && !follow.ended)
            .map(|follow| (follow.id.clone(), follow.n))
            .collect();
        let call = locked(&self.call).clone();
        let Some(call) = call.filter(|_| !since.is_empty()) else { return false };
        let Ok(answer) = call(json!({ "verb": "events", "since": since })).await else { return false };
        let looks: BTreeMap<String, Look> = serde_json::from_value(answer["works"].clone()).unwrap_or_default();
        let mut more = false;
        for (id, look) in looks {
            more |= look.more;
            self.heard(&id, look);
        }
        more
    }

    /// A work's events as the hub's own: to the executor as its port's, the steps into the hub's course; a cut by the
    /// Турбо's restart — the work goes on in its session there.
    fn heard(&self, id: &str, look: Look) {
        let target = self.target(id);
        let place = course::work_of_target(&self.shared.db, &target);
        let (mut out, mut steps, mut cut) = (Vec::new(), Vec::new(), false);
        let changed = self.change(id, |follow| {
            if !look.known {
                if !follow.ended {
                    out.push(ended_failed(follow, &target, &crate::tr!(services::there_is_no_such)));
                }
                return;
            }
            for numbered in look.events {
                if numbered.n <= follow.n {
                    continue;
                }
                follow.n = numbered.n;
                cut = false;
                let id = target.clone();
                match numbered.event {
                    LinkEvent::Taken => out.push(PortEvent::Taken { id }),
                    LinkEvent::Model { provider, model } => out.push(PortEvent::Model { id, provider, model }),
                    LinkEvent::Waits { agent, signin: true, .. } => out.push(PortEvent::Signin { id, agent }),
                    LinkEvent::Waits { until, agent, .. } => out.push(PortEvent::Waits { id, until, agent }),
                    LinkEvent::Goes => out.push(PortEvent::Goes { id }),
                    LinkEvent::Budget { budget, scope, spent, step } => {
                        let deal = WorkerDeal {
                            model: None,
                            reason: Reason::Seat,
                            step,
                            budget,
                            scope,
                            spent,
                            ceiling_usd: None,
                            closed: false,
                        };
                        out.push(PortEvent::Budget { id, deal: Box::new(deal) })
                    }
                    LinkEvent::Plan { plan } => out.push(PortEvent::Plan { id, plan }),
                    LinkEvent::Planned { entries } => out.push(PortEvent::Planned { id, entries }),
                    LinkEvent::Ran { run, spent } => {
                        follow.ran = follow.ran.max(run);
                        out.push(PortEvent::Ran { spent: spent.spent(deal_key(&id)), id, n: run })
                    }
                    LinkEvent::Ended { end, told, changes } => {
                        (follow.ended, follow.going, follow.doing) = (true, false, None);
                        (follow.told, follow.changes) = (Some(told), changes);
                        out.push(PortEvent::Ended { id, end: end_of(&end) })
                    }
                    LinkEvent::Step { event } => steps.extend(self.step(event, follow, place.as_ref())),
                    LinkEvent::Cut => cut = true,
                }
            }
            if !follow.ended {
                (follow.going, follow.doing, follow.signin) = (look.going, look.doing.clone(), look.signin);
            }
        });
        if changed.is_none() {
            return;
        }
        for event in steps {
            self.shared.db.course().write(event);
        }
        for event in out {
            self.shared.emit(event);
        }
        if let Some(follow) = self.follow(id).filter(|follow| cut && !follow.ended) {
            tracing::info!(target: "works", "{target}: cut by the Турбо's restart, goes on in its session");
            self.post(id, json!({ "verb": "again", "work": id, "text": follow.resume, "resume": follow.resume }));
        }
    }

    /// A step of a run there as an event of the hub's course: the work's course and id here, the folder by the hub's
    /// id, the journal's place by the hub's id of the work. Only the steps' kinds cross.
    fn step(&self, mut event: Event, follow: &Follow, place: Option<&(String, Option<String>)>) -> Option<Event> {
        if !kinds::is_step(&event.kind) || !kinds::known(&event.kind) {
            return None;
        }
        if let Some((work, course)) = place {
            event.work = Some(work.clone());
            event.course = course.clone().unwrap_or_else(|| course::NONE.to_string());
        }
        event.folder = Some(qualified(&follow.folder, &self.entry));
        let there = format!("steps:{}/", follow.id);
        event.reference = event.reference.map(|at| match at.strip_prefix(&there) {
            Some(rest) => format!("steps:{}/{rest}", self.target(&follow.id)),
            None => at,
        });
        Some(event)
    }

    /// A letter tied to no work (a folder's yes): sent once, in the background.
    fn fire(&self, letter: Value) {
        let call = locked(&self.call).clone();
        let (Some(call), Ok(handle)) = (call, tokio::runtime::Handle::try_current()) else { return };
        handle.spawn(async move {
            if let Err(failed) = call(letter).await {
                tracing::info!(target: "works", "a letter to the Турбо did not go: {failed:?}");
            }
        });
    }

    /// «Again» or «pushing» of a work that ended there; one that goes on there is followed on (the hub restarted).
    fn again_by(&self, verb: &str, id: &str, text: &str, resume: &str) -> Result<(), String> {
        let follow = self.follow(id).ok_or("no such work")?;
        if !follow.ended {
            return Ok(());
        }
        let letter = json!({ "verb": verb, "work": id, "text": text, "resume": resume });
        self.change(id, |follow| {
            (follow.ended, follow.going, follow.doing, follow.told) = (false, true, None, None);
            follow.letters.push(letter);
        });
        self.send_soon();
        Ok(())
    }
}

/// A work ends here as failed, in the words of why: what the hub's card says.
fn ended_failed(follow: &mut Follow, target: &str, words: &str) -> PortEvent {
    (follow.ended, follow.going, follow.doing) = (true, false, None);
    let told = follow.told.take().unwrap_or_default();
    follow.told = Some(FolderTold { why: Some(FolderWhy::Failed), error: Some(words.to_string()), ..told });
    PortEvent::Ended { id: target.to_string(), end: FolderEnd::Failed }
}

impl WorksPort for RemoteWorks {
    fn folder_name(&self, folder: &str) -> Option<String> {
        self.listed_folder(folder).map(|listed| listed.name)
    }

    fn folders(&self) -> Vec<(String, String)> {
        let listed = locked(&self.listed);
        let folders = listed.as_ref().map(|(_, listed)| listed.folders.as_slice()).unwrap_or_default();
        folders.iter().map(|folder| (folder.id.clone(), folder.name.clone())).collect()
    }

    fn agents(&self) -> Vec<(String, String)> {
        let listed = locked(&self.listed);
        let agents = listed.as_ref().map(|(_, listed)| listed.agents.as_slice()).unwrap_or_default();
        agents.iter().map(|agent| (agent.id.clone(), agent.title.clone())).collect()
    }

    /// A new work there, by the hub's id for it: its start goes in the background with the door's word.
    fn start(&self, start: FolderStart) -> Result<String, String> {
        let id = format!("h{}", crate::utils::ids::random_hex(6));
        let agent = start.agent.clone().unwrap_or_default();
        let follow = Follow {
            id: id.clone(),
            folder: start.folder.clone(),
            title: start.title.clone(),
            agent,
            resume: start.resume.clone(),
            asked: now_ms(),
            going: true,
            letters: vec![json!({ "verb": "start", "start": StartLetter::of(&id, &start) })],
            at: now_ms(),
            ..Follow::default()
        };
        {
            let mut follows = locked(&self.follows);
            follows.insert(id.clone(), follow);
            self.keep(&mut follows);
        }
        self.send_soon();
        Ok(id)
    }

    fn add(&self, id: &str, text: &str) -> bool {
        let going = self.follow(id).is_some_and(|follow| !follow.ended);
        if going {
            self.post(id, json!({ "verb": "add", "work": id, "text": text }));
        }
        going
    }

    fn can_again(&self, id: &str) -> Result<String, String> {
        let follow = self.follow(id).ok_or("no such work")?;
        let listed = locked(&self.listed).is_some();
        if listed && self.listed_folder(&follow.folder).is_none() {
            return Err("no such work folder".into());
        }
        Ok(follow.title)
    }

    fn again(&self, id: &str, text: &str, resume: &str) -> Result<(), String> {
        self.again_by("again", id, text, resume)
    }

    fn doing(&self, id: &str) -> Option<FolderDoing> {
        let follow = self.follow(id).filter(|follow| !follow.ended)?;
        if follow.signin {
            return Some(FolderDoing::WaitsSignin);
        }
        Some(follow.doing.unwrap_or(FolderDoing::Begins))
    }

    fn stop(&self, id: &str) -> bool {
        let going = self.follow(id).is_some_and(|follow| !follow.ended);
        if going {
            self.post(id, json!({ "verb": "stop", "work": id }));
        }
        going
    }

    fn nudge(&self, id: &str) -> bool {
        if !self.follow(id).is_some_and(|follow| !follow.ended) {
            return false;
        }
        self.post(id, json!({ "verb": "nudge", "work": id }));
        true
    }

    /// Opened on the Турбо itself, where the agent is.
    fn open_signin(&self, id: &str) -> bool {
        if !self.follow(id).is_some_and(|follow| !follow.ended) {
            return false;
        }
        self.post(id, json!({ "verb": "signin", "work": id }));
        true
    }

    fn told(&self, id: &str) -> Option<FolderTold> {
        self.follow(id)?.told
    }

    fn dealt(&self, id: &str, n: u32, deal: i64) {
        self.post(id, json!({ "verb": "dealt", "work": id, "run": n, "deal": deal }));
    }

    /// The executor hears every Турбо through [`TurboWorks`].
    fn listen(&self, _listener: PortListener) {}

    fn switch_set(&self, id: &str, set: &str) -> Result<(), String> {
        self.follow(id).ok_or("no such work")?;
        self.post(id, json!({ "verb": "switch", "work": id, "set": set }));
        Ok(())
    }

    fn folder_of(&self, id: &str) -> Option<String> {
        Some(self.follow(id)?.folder)
    }

    /// The agent the work was asked of, else the one that told of its end.
    fn agent_of(&self, id: &str) -> Option<(String, String)> {
        let follow = self.follow(id)?;
        let told = follow.told.map(|told| told.agent);
        self.agents().into_iter().find(|(id, title)| match follow.agent.is_empty() {
            true => told.as_ref() == Some(title),
            false => *id == follow.agent,
        })
    }

    fn changed_counts(&self, id: &str) -> Vec<(String, u32, u32)> {
        self.follow(id).map(|follow| follow.changes.counts).unwrap_or_default()
    }

    fn has_remote(&self, id: &str) -> bool {
        self.follow(id).is_some_and(|follow| follow.changes.remote)
    }

    fn again_pushing(&self, id: &str, text: &str) -> Result<(), String> {
        let resume = self.follow(id).map(|follow| follow.resume).unwrap_or_default();
        self.again_by("pushing", id, text, &resume)
    }

    fn changed_files(&self, id: &str) -> Vec<String> {
        self.follow(id).map(|follow| follow.changes.files).unwrap_or_default()
    }

    fn other_names(&self) -> Vec<(String, String)> {
        let listed = locked(&self.listed);
        let folders = listed.as_ref().map(|(_, listed)| listed.folders.as_slice()).unwrap_or_default();
        folders.iter().flat_map(|folder| folder.names.iter().map(|name| (folder.id.clone(), name.clone()))).collect()
    }

    fn is_found(&self, folder: &str) -> bool {
        self.listed_folder(folder).is_some_and(|listed| listed.found)
    }

    fn confirm(&self, folder: &str, yes: bool) -> bool {
        self.fire(json!({ "verb": "confirm", "folder": folder, "yes": yes }));
        true
    }

    fn system_of(&self, folder: &str) -> Option<String> {
        self.listed_folder(folder).map(|listed| listed.system).filter(|system| !system.is_empty())
    }
}

/// Every Турбо's works in folders as the hub leads them (docs/plans/self-host.md, stage 2, 2.2): one [`RemoteWorks`]
/// per Турбо, made when first seen and kept while it has works followed, its look every [`LOOK_EVERY`].
pub struct TurboWorks {
    source: Source,
    shared: Arc<Shared>,
    made: Mutex<BTreeMap<String, Arc<RemoteWorks>>>,
}

impl TurboWorks {
    /// The works followed when the hub stopped are followed again.
    pub fn new(db: Arc<Db>, source: Source) -> Arc<TurboWorks> {
        let store = StateStore::open(db.clone(), KIND);
        let entries = store.devices();
        let shared = Arc::new(Shared { db, store, listeners: Mutex::new(Vec::new()), door: OnceLock::new() });
        let made = entries.into_iter().map(|entry| (entry.clone(), RemoteWorks::new(&entry, shared.clone()))).collect();
        Arc::new(TurboWorks { source, shared, made: Mutex::new(made) })
    }

    /// The router's door: the budget of a work there is the hub's to say.
    pub fn attach_door(&self, door: WorkerDoor) {
        let _ = self.shared.door.set(door);
    }

    /// The look, while the hub lives (none outside a runtime). It waits while a move of the hub holds the home: the
    /// Турбо keeps what its works said for the next look.
    pub fn run(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
        handle.spawn(async move {
            loop {
                tokio::time::sleep(LOOK_EVERY).await;
                let Some(me) = me.upgrade() else { break };
                if me.shared.db.held() {
                    continue;
                }
                me.look().await;
            }
        });
    }

    /// One look at every Турбо that gives its works now; of one away, only the starts it never took end.
    pub async fn look(&self) {
        let given = (self.source)();
        for turbo in &given {
            self.made(turbo).look().await;
        }
        let away: Vec<Arc<RemoteWorks>> = locked(&self.made)
            .values()
            .filter(|works| !given.iter().any(|turbo| turbo.entry == works.entry))
            .cloned()
            .collect();
        for works in away {
            works.late();
        }
    }

    /// A Турбо's works as the hub leads them.
    pub fn of(&self, entry: &str) -> Option<Arc<RemoteWorks>> {
        locked(&self.made).get(entry).cloned()
    }

    fn made(&self, turbo: &Turbo) -> Arc<RemoteWorks> {
        let works = locked(&self.made)
            .entry(turbo.entry.clone())
            .or_insert_with(|| RemoteWorks::new(&turbo.entry, self.shared.clone()))
            .clone();
        works.seen(turbo);
        works
    }
}

impl RemotePorts for TurboWorks {
    fn ports(&self, all: bool) -> Vec<RemotePort> {
        let port = |works: Arc<RemoteWorks>| RemotePort {
            entry: works.entry.clone(),
            name: works.name(),
            port: works as Arc<dyn WorksPort>,
        };
        let mut ports: Vec<RemotePort> = (self.source)().iter().map(|turbo| port(self.made(turbo))).collect();
        if all {
            let away: Vec<Arc<RemoteWorks>> = locked(&self.made)
                .values()
                .filter(|works| !ports.iter().any(|given| given.entry == works.entry))
                .cloned()
                .collect();
            ports.extend(away.into_iter().map(port));
        }
        ports
    }

    fn listen(&self, listener: PortListener) {
        locked(&self.shared.listeners).push(listener);
    }

    fn journal(&self, entry: &str, path: String) -> BoxFuture<'static, Result<Page, String>> {
        let read = self.of(entry).and_then(|works| locked(&works.read).clone());
        Box::pin(async move {
            match read {
                Some(read) => read(path).await,
                None => Err(crate::tr!(devices::turbo_did_not_answer)),
            }
        })
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn a_run_spent_crosses_the_link_and_closes_under_the_hubs_key() {
        let spent = Spent {
            key: "work:folder:w0123abcd".into(),
            by: Answerer {
                provider: "claude-code".into(),
                model: "claude-sonnet-5-5".into(),
                kind: crate::config::DialogProvider::Anthropic,
                cloud: true,
                seat: Seat::Worker,
                reason: Reason::Budget(Act::Cheaper),
            },
            tokens: Tokens { input: 100, output: 50, cache_read: 1000, cache_write: 10 },
            rounds: 1,
            ms: 1200,
            outcome: Outcome::Ok,
            bill: Some(Bill {
                via: "harness:claude-code".into(),
                billing: Billing::Plan,
                usd_micro: Some(1_200_000),
                from: PriceSource::Harness,
            }),
        };
        let wire: RunSpent = serde_json::from_value(serde_json::to_value(RunSpent::of(&spent)).unwrap()).unwrap();
        let key = "work:folder:w0123abcd@mac-1".to_string();
        assert_eq!(wire.spent(key.clone()), Spent { key, ..spent });
        let mut spending = Spending::default();
        wire.add_to(&mut spending);
        assert_eq!((spending.usd_micro, spending.tokens(), spending.unpriced), (1_200_000, 1160, 0));
        for reason in [Reason::Seat, Reason::Backup, Reason::Sight, Reason::Table("cheap".into()), Reason::RuleHard] {
            assert_eq!(reason_of(&reason.as_str()), reason);
        }
    }

    #[test]
    fn the_events_read_back_as_they_were_written() {
        let events = [
            LinkEvent::Taken,
            LinkEvent::Waits { until: Some(5), agent: "Claude Code".into(), signin: false },
            LinkEvent::Budget {
                budget: Budget::usd(5.0),
                scope: Scope::Folder,
                spent: Spending { usd_micro: 5_000_000, ..Spending::default() },
                step: Some(Act::Ask),
            },
            LinkEvent::Ended {
                end: end_word(FolderEnd::Ready).into(),
                told: FolderTold {
                    folder: "Сайт".into(), branch: "duowave/kontakty".into(), ..FolderTold::default()
                },
                changes: Changes { counts: vec![("contacts.txt".into(), 1, 0)], files: Vec::new(), remote: true },
            },
            LinkEvent::Cut,
        ];
        for event in events {
            let numbered = Numbered { n: 3, at: 7, event };
            let line = serde_json::to_string(&numbered).unwrap();
            assert_eq!(serde_json::from_str::<Numbered>(&line).unwrap(), numbered, "{line}");
        }
        assert_eq!(end_of(end_word(FolderEnd::Stopped)), FolderEnd::Stopped);
        assert_eq!(end_of("anything"), FolderEnd::Unfinished);
    }
}

#[cfg(test)]
mod hub_tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// A Турбо as a test keeps it: the letters it took, the events of its one work, whether it answers.
    #[derive(Default)]
    struct Fake {
        letters: Mutex<Vec<Value>>,
        events: Mutex<Vec<Numbered>>,
        up: AtomicBool,
    }

    fn turbo(fake: &Arc<Fake>) -> Turbo {
        let fake = fake.clone();
        let call: Call = Arc::new(move |letter: Value| {
            let fake = fake.clone();
            Box::pin(async move {
                if !fake.up.load(Ordering::Relaxed) {
                    return Err(Failed::Away("away".into()));
                }
                locked(&fake.letters).push(letter.clone());
                Ok(match letter["verb"].as_str() {
                    Some("folders") => json!({
                        "folders": [{ "id": "sayt", "name": "Сайт", "system": "duowave" }],
                        "agents": [{ "id": "claude-code", "title": "Claude Code" }],
                    }),
                    Some("events") => {
                        let all = locked(&fake.events).clone();
                        let mut works = serde_json::Map::new();
                        for (id, after) in letter["since"].as_object().cloned().unwrap_or_default() {
                            let after = after.as_u64().unwrap_or(0);
                            let events: Vec<Numbered> = all.iter().filter(|event| event.n > after).cloned().collect();
                            let last = all.last().map_or(0, |event| event.n);
                            let look = Look::of(events, last, true, None, false);
                            works.insert(id, json!(look));
                        }
                        json!({ "works": works })
                    }
                    _ => json!({}),
                })
            })
        });
        let read: Read = Arc::new(|_path| Box::pin(async { Err("no journal".to_string()) }));
        Turbo { entry: "mac-1".into(), name: "Мак".into(), call, read }
    }

    fn sent(fake: &Fake, verb: &str) -> Vec<Value> {
        locked(&fake.letters).iter().filter(|letter| letter["verb"] == verb).cloned().collect()
    }

    fn ran(n: u32) -> LinkEvent {
        let bill = RunBill {
            via: "harness:claude-code".into(),
            billing: "plan".into(),
            usd_micro: Some(1_200_000),
            from: PriceSource::Harness,
        };
        let spent = RunSpent {
            provider: "claude-code".into(),
            model: "claude-sonnet-5-5".into(),
            kind: "anthropic".into(),
            cloud: true,
            seat: Seat::Worker,
            reason: "seat".into(),
            tokens: Tokens::default(),
            rounds: 1,
            ms: 10,
            outcome: "ok".into(),
            bill: Some(bill),
        };
        LinkEvent::Ran { run: n, spent }
    }

    /// A work begun while the Турбо is away waits with its start; the hub restarts and still follows it; once the
    /// Турбо answers, the start goes, the events come under the hub's id, and a cut by the Турбо's restart sends «again»
    /// with the resume words.
    #[tokio::test]
    async fn a_work_there_outlives_the_link_and_the_hubs_restart() {
        let fake = Arc::new(Fake::default());
        let db = Arc::new(Db::memory());
        let given = turbo(&fake);
        let source: Source = Arc::new(move || vec![given.clone()]);
        let hub = TurboWorks::new(db.clone(), source.clone());
        let start = FolderStart {
            folder: "sayt".into(),
            task: "сделай контакты".into(),
            title: "Контакты".into(),
            agent: None,
            model: None,
            resume: "Продолжай.".into(),
            set: None,
            way: None,
        };
        let id = hub.ports(false)[0].port.start(start).unwrap();
        assert!(id.starts_with('h') && id.len() == 13, "{id}");
        hub.look().await;
        assert!(locked(&fake.letters).is_empty(), "the Турбо is away");

        // The hub restarts: the work is followed again, its start still to go.
        drop(hub);
        let hub = TurboWorks::new(db.clone(), source);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let kept = heard.clone();
        hub.listen(Arc::new(move |event| locked(&kept).push(event)));
        let port = hub.ports(true)[0].port.clone();
        assert_eq!(port.doing(&id), Some(FolderDoing::Begins));
        fake.up.store(true, Ordering::Relaxed);
        hub.look().await;
        let starts = sent(&fake, "start");
        assert_eq!((starts.len(), starts[0]["start"]["id"].as_str()), (1, Some(id.as_str())));
        assert_eq!(port.folders(), [("sayt".to_string(), "Сайт".to_string())]);

        // A run, then a cut by the Турбо's restart: the deal comes under the hub's key, «again» goes with the words.
        locked(&fake.events).extend([
            Numbered { n: 1, at: 1, event: LinkEvent::Model { provider: "claude-code".into(), model: "m".into() } },
            Numbered { n: 2, at: 2, event: ran(1) },
            Numbered { n: 3, at: 3, event: LinkEvent::Cut },
        ]);
        hub.look().await;
        hub.look().await;
        let again = sent(&fake, "again");
        assert_eq!(again.len(), 1);
        assert_eq!((again[0]["work"].as_str(), again[0]["text"].as_str()), (Some(id.as_str()), Some("Продолжай.")));
        let target = qualified(&id, "mac-1");
        let ran: Vec<(String, u32, String)> = locked(&heard)
            .iter()
            .filter_map(|event| match event {
                PortEvent::Ran { id, n, spent } => Some((id.clone(), *n, spent.key.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(ran, [(target.clone(), 1, deal_key(&target))]);

        // The end with what it came to: kept for the hub's card; the hub's deal goes back to the Турбо.
        let told = FolderTold { folder: "Сайт".into(), branch: "duowave/kontakty".into(), ..FolderTold::default() };
        let changes =
            Changes { counts: vec![("contacts.txt".into(), 3, 0)], files: vec!["contacts.txt".into()], remote: true };
        let ended = LinkEvent::Ended { end: "ready".into(), told, changes };
        locked(&fake.events).push(Numbered { n: 4, at: 4, event: ended });
        hub.look().await;
        assert!(locked(&heard).iter().any(|event| matches!(event, PortEvent::Ended { end: FolderEnd::Ready, .. })));
        assert_eq!(port.told(&id).unwrap().branch, "duowave/kontakty");
        assert_eq!(port.changed_files(&id), ["contacts.txt"]);
        assert!(port.has_remote(&id) && port.doing(&id).is_none());
        port.dealt(&id, 1, 42);
        hub.look().await;
        let dealt = sent(&fake, "dealt");
        assert_eq!((dealt.len(), dealt[0]["deal"].as_i64()), (1, Some(42)));
        assert!(sent(&fake, "events").iter().all(|letter| letter["since"].get(&id).is_some()));
    }

    /// A start the Турбо refuses ends the work at once, in its words; one never taken ends after a while.
    #[tokio::test]
    async fn a_refused_or_never_taken_start_ends_the_work() {
        let fake = Arc::new(Fake::default());
        let given = turbo(&fake);
        let hub = TurboWorks::new(Arc::new(Db::memory()), Arc::new(move || vec![given.clone()]));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let kept = heard.clone();
        hub.listen(Arc::new(move |event| locked(&kept).push(event)));
        let port = hub.ports(false)[0].port.clone();
        let start = FolderStart {
            folder: "sayt".into(),
            task: "сделай".into(),
            title: "Работа".into(),
            agent: None,
            model: None,
            resume: String::new(),
            set: None,
            way: None,
        };
        let id = port.start(start.clone()).unwrap();
        let works = hub.of("mac-1").unwrap();
        let letter = locked(&works.follows)[&id].letters[0].clone();
        works.sent(&id, &letter, Some("no such work folder".into()));
        assert!(locked(&heard).iter().any(|event| matches!(event, PortEvent::Ended { end: FolderEnd::Failed, .. })));
        assert_eq!(port.told(&id).unwrap().error.as_deref(), Some("no such work folder"));

        let late = port.start(start).unwrap();
        works.change(&late, |follow| follow.asked = 0);
        hub.look().await;
        assert_eq!(
            port.told(&late).unwrap().error.as_deref(),
            Some(crate::tr!(devices::turbo_did_not_answer).as_str())
        );
        assert_eq!(locked(&works.follows)[&late].letters[0]["verb"], "stop", "should it have begun, it stops");
    }
}
