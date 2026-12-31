//! A provider's limits (docs/plans/provider-limits.md): one logic for every service. A refusal is read as one of three
//! kinds — wait a minute, run out until a time, or the owner must act — and the two last put the provider on a pause:
//! no request goes to it until the limit's time, or until one probe in 15 minutes goes through. While it is paused
//! «Мозг» gives its questions to the backup at once (brain_service.rs, `Judged::Limited`), said once in words; without a
//! backup the station says when the limit renews, or — in «Вместе», as the owner chose — Alice answers.
//!
//! DuoWave's gateway also tells what is spent (`x-quota-*`, `GET /v1/quota`): kept here for the card, and said once a
//! day at 90 %. And how long an answer its plan gives each model (`max_output_tokens` in `GET /v1/models`): a request
//! asks no more than that.
//!
//! With a subscription (docs/plans/cloud-subscription-contract.md) a refusal by budget names the pocket that is spent
//! (`x-budget-pocket`). Such a refusal holds only the use it came for, the conversation or the works (`Use`): a spent
//! budget of tasks leaves the conversation going. What the answers say of the pockets goes to the account's board.
//!
//! All in memory: a restart starts clean, the next request finds out again.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use chrono::{DateTime, Datelike, Duration, NaiveDateTime, Timelike, Utc};
use reqwest::header::HeaderMap;
use serde::Serialize;
use serde_json::Value;

use futures::StreamExt;
use tokio_util::sync::CancellationToken;

use super::llm_client::{
    AccessProblem, ErrorWords, LlmClient, LlmEvent, LlmRequest, LlmStream, Refused, SpokenFailure,
};
pub use crate::core::account::Use;
use crate::core::account::{
    Account, AccountBoard, Hold, HoldWhy, PocketSeen, POCKET_AGENT, POCKET_MACHINE, POCKET_TOPUP,
};
use crate::dialog::generator::generate;

/// How often a paused provider is asked once more: its limit may be raised, its plan renewed.
pub const PROBE_EVERY_MINUTES: i64 = 15;
/// A probe that never told how it ended (its stream dropped) stops counting after this.
const PROBE_STALE_SECONDS: i64 = 120;
/// A `Retry-After` longer than this is no «through a minute»: the limit is out until a time.
const LONG_WAIT_SECONDS: u64 = 10 * 60;
/// The share of the day's limit spent at which the station says so, once a day.
pub const NEAR_PERCENT: u8 = 90;
/// How often DuoWave's models are asked for their output limits again: a plan changes (the trial week ends), and a
/// list that failed once is asked again.
const CAPS_EVERY_MINUTES: i64 = 60;
/// While a use is held, a call of it asks the account again at most this often: bought tokens show without waiting
/// for the next probe.
const ACCOUNT_EVERY_SECONDS: i64 = 60;
/// An account older than this does not keep a call at home: the cloud hub is asked and says itself.
const ACCOUNT_FRESH_MINUTES: i64 = 120;

/// What a refusal asks: wait a minute, wait until a time, or act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    Wait,
    Until,
    Action,
}

/// Why a service refused, as the station and the panel word it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitReason {
    /// Too many requests a minute, or at once.
    Busy,
    /// Too many requests, and the service asks to wait long: until a time.
    Later,
    /// The day's limit (DuoWave's `day_limit`).
    Day,
    /// The plan period's limit (DuoWave's `quota_exhausted` from a cloud hub that names no pocket).
    Week,
    /// A pocket of the plan's budget is spent (DuoWave's `quota_exhausted` that names its pocket).
    Budget,
    /// The plan does not hold this use (DuoWave's `service_not_in_plan`).
    Absent,
    /// The subscription's limit (the ChatGPT plan).
    Plan,
    /// The service as a whole is busy (DuoWave's `service_busy`).
    Service,
    /// The money on the account ran out (OpenAI's `insufficient_quota`, OpenRouter's 402, Claude's credit balance).
    Credits,
    /// The access ended (DuoWave's 402).
    Ended,
    /// The key was revoked (DuoWave's 401).
    Revoked,
}

impl LimitReason {
    pub fn kind(self) -> LimitKind {
        match self {
            LimitReason::Busy => LimitKind::Wait,
            LimitReason::Later
            | LimitReason::Day
            | LimitReason::Week
            | LimitReason::Budget
            | LimitReason::Plan
            | LimitReason::Service => LimitKind::Until,
            LimitReason::Credits | LimitReason::Ended | LimitReason::Revoked | LimitReason::Absent => LimitKind::Action,
        }
    }
}

/// One refusal read: why, and until when when the service said so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    pub reason: LimitReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    /// How long `Retry-After` asked to wait, for «через N мин».
    #[serde(skip)]
    pub wait_seconds: Option<u64>,
    /// The pocket of budget the refusal named (`x-budget-pocket`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pocket: Option<String>,
}

impl Limit {
    /// A refusal that holds one use, not the whole provider: a spent pocket, or a use the plan does not hold.
    pub fn of_use(&self) -> bool {
        match self.reason {
            LimitReason::Budget | LimitReason::Absent => true,
            LimitReason::Day => self.pocket.is_some(),
            _ => false,
        }
    }
}

/// One of DuoWave's counters: spent, the limit, and when it renews (the day) or the period ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaPart {
    pub used: u64,
    pub limit: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
}

impl QuotaPart {
    /// The share spent, 0–100: what is spent may pass the limit by the last request let through.
    pub fn percent(&self) -> u8 {
        if self.limit == 0 {
            return 100;
        }
        (self.used.saturating_mul(100) / self.limit).min(100) as u8
    }
}

/// What DuoWave's gateway said is spent, and when it said so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<QuotaPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<QuotaPart>,
    pub at: DateTime<Utc>,
}

/// A limit as the panel shows it on the provider's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitView {
    pub reason: LimitReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    /// The station's words for it now.
    pub words: String,
}

/// A use held on its own, as the provider's card shows it: the conversation goes on while the works wait, or the
/// other way round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UseLimit {
    #[serde(rename = "use")]
    pub usage: Use,
    pub reason: LimitReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pocket: Option<String>,
    pub words: String,
}

/// A held limit: the pause and what was said about it.
#[derive(Debug, Clone)]
struct Held {
    limit: Limit,
    next_probe: DateTime<Utc>,
    probing_since: Option<DateTime<Utc>>,
    /// The backup's one sentence was said.
    warned: bool,
    /// «Пока передавать вопросы Алисе?» was asked.
    asked: bool,
}

impl Held {
    fn probing(&self, now: DateTime<Utc>) -> bool {
        self.probing_since.is_some_and(|since| now - since < Duration::seconds(PROBE_STALE_SECONDS))
    }
}

#[derive(Debug, Default)]
struct CellState {
    /// DuoWave's last word on the access that a new connection fixes: the model is not in the plan.
    problem: Option<AccessProblem>,
    /// The whole provider is held.
    held: Option<Held>,
    /// One use is held on its own (`Limit::of_use`).
    uses: BTreeMap<Use, Held>,
    /// The account's board, on the provider that reaches DuoWave: what the answers say of the pockets goes there.
    board: Option<Arc<AccountBoard>>,
    /// When a held use last asked for a fresh account.
    account_asked: Option<DateTime<Utc>>,
    quota: Option<Quota>,
    /// The day (by its reset) the 90 % line was said for.
    near_said: Option<DateTime<Utc>>,
    /// When `GET /v1/quota` was last asked.
    quota_asked: Option<DateTime<Utc>>,
    /// The longest answer the service gives each model, its plan's ceiling within it (`GET /v1/models`).
    output_caps: BTreeMap<String, u32>,
    /// When the models were last asked for it.
    caps_asked: Option<DateTime<Utc>>,
}

impl CellState {
    /// The hold that stops a use now: the provider's own, else the use's.
    fn held_of(&self, usage: Use) -> Option<&Held> {
        self.held.as_ref().or_else(|| self.uses.get(&usage))
    }

    fn held_of_mut(&mut self, usage: Use) -> Option<&mut Held> {
        match self.held {
            Some(_) => self.held.as_mut(),
            None => self.uses.get_mut(&usage),
        }
    }
}

#[derive(Debug)]
struct CellInner {
    title: String,
    words: ErrorWords,
    state: Mutex<CellState>,
}

/// One provider's limits, shared by its clients, «Мозг» and its card. One per provider row.
#[derive(Debug, Clone)]
pub struct ProviderCell(Arc<CellInner>);

/// Whether the claim of a request went through: it may go out (`Go`, `probe` when it is the paused provider's one
/// probe), or not — the words say why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Go { probe: bool },
    Paused(Limit),
}

impl ProviderCell {
    pub fn new(title: &str, words: ErrorWords) -> ProviderCell {
        ProviderCell(Arc::new(CellInner { title: title.to_string(), words, state: Mutex::default() }))
    }

    fn state(&self) -> MutexGuard<'_, CellState> {
        self.0.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn title(&self) -> &str {
        &self.0.title
    }

    pub fn words(&self) -> ErrorWords {
        self.0.words
    }

    pub fn same(&self, other: &ProviderCell) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    // DuoWave's word on the access.

    pub fn problem(&self) -> Option<AccessProblem> {
        self.state().problem
    }

    pub fn set_problem(&self, problem: Option<AccessProblem>) {
        self.state().problem = problem;
    }

    /// A new connection (a key, a sign-in): what the old one was refused for goes.
    pub fn reset(&self) {
        let mut state = self.state();
        state.problem = None;
        state.held = None;
        state.uses.clear();
    }

    // The account's board.

    /// This provider reaches DuoWave for the whole home: the pockets its answers name go to the board.
    pub fn set_board(&self, board: Option<Arc<AccountBoard>>) {
        self.state().board = board;
    }

    /// The board, while the home has the subscription turned on (`AccountBoard::on`). With it off a provider knows no
    /// pockets and no uses of a plan.
    pub fn board(&self) -> Option<Arc<AccountBoard>> {
        let board = self.state().board.clone();
        board.filter(|board| board.on())
    }

    /// DuoWave's provider in a home without the subscription: its refusals are read as a cloud hub of contract 1 gives
    /// them, whatever contract it speaks.
    fn plain(&self) -> bool {
        self.words() == ErrorWords::DuoWave && self.board().is_none()
    }

    /// A refusal of this provider read as a limit (`limit_of`). In a home without the subscription DuoWave's names no
    /// pocket, and a service the plan lacks is a plain error.
    pub fn limit_of(&self, status: u16, headers: &HeaderMap, body: &str, now: DateTime<Utc>) -> Option<Limit> {
        if !self.plain() {
            return limit_of(self.words(), status, headers, body, now);
        }
        let mut headers = headers.clone();
        headers.remove("x-duowave-code");
        headers.remove("x-budget-pocket");
        limit_of(self.words(), status, &headers, body, now).filter(|limit| limit.reason != LimitReason::Absent)
    }

    /// The subscription was turned on or off: what held single uses of the plan goes, the provider's own limit stays.
    pub fn forget_uses(&self) {
        self.state().uses.clear();
    }

    /// A fresh account: a use held by its budget goes on at once when a pocket for it has room again (bought tokens, a
    /// new period, another plan), and so does the provider held by a plan that is served again. The uses let go.
    ///
    /// A hold also ends without the use going on, when the account no longer gives its reason: the plan ended while
    /// a budget was spent, or changed to one without the use. Nothing covers the use then, the spent budget is no
    /// reason any more, and the account's own word stops the calls (`absent`) with the words that are true now.
    pub fn account_seen(&self, account: &Account, now: DateTime<Utc>) -> Vec<Use> {
        let mut state = self.state();
        let mut freed = Vec::new();
        let over = !account.plan.state.served();
        state.uses.retain(|usage, held| {
            let room = account.room(*usage, now);
            // An account that lists no pockets at all says nothing about what covers a use.
            let uncovered = room.is_none() && (over || !account.budget.is_empty());
            let goes = match held.limit.reason {
                LimitReason::Absent => account.covers(*usage),
                _ => room == Some(true),
            };
            if goes {
                freed.push(*usage);
            }
            let outdated = match held.limit.reason {
                LimitReason::Absent => over,
                _ => uncovered,
            };
            !(goes || outdated)
        });
        let whole = state.held.as_ref().map(|held| held.limit.reason);
        let served = account.plan.state.served() || account.room(Use::Talk, now) == Some(true);
        let goes = match whole {
            Some(LimitReason::Ended) => served,
            Some(LimitReason::Week) => account.room(Use::Talk, now) == Some(true),
            _ => false,
        };
        if goes {
            state.held = None;
            if state.problem == Some(AccessProblem::Ended) {
                state.problem = None;
            }
            freed.extend([Use::Talk, Use::Agent].into_iter().filter(|usage| !state.uses.contains_key(usage)));
            freed.dedup();
        }
        freed
    }

    /// The account says the plan does not hold this use (no pocket covers it), or that the plan is over: its calls
    /// are not sent at all. Only a fresh account with pockets says so; anything less is left to the cloud hub.
    fn absent(&self, usage: Use, now: DateTime<Utc>) -> Option<LimitReason> {
        let board = self.board()?;
        let account = board.account()?;
        if account.covers(usage) || now - account.at > Duration::minutes(ACCOUNT_FRESH_MINUTES) {
            return None;
        }
        match account.plan.state.served() {
            true if account.budget.is_empty() => None,
            true => Some(LimitReason::Absent),
            false => Some(LimitReason::Ended),
        }
    }

    /// A call of a held use asks the account again, now and then: the hold ends as soon as the account shows room.
    fn ask_account(&self, now: DateTime<Utc>) {
        {
            let mut state = self.state();
            if state.account_asked.is_some_and(|asked| now - asked < Duration::seconds(ACCOUNT_EVERY_SECONDS)) {
                return;
            }
            state.account_asked = Some(now);
        }
        if let Some(board) = self.board() {
            board.ask();
        }
    }

    // The pause.

    /// The limit that holds the conversation now, paused or due for its probe.
    pub fn limit(&self) -> Option<Limit> {
        self.limit_for(Use::Talk)
    }

    /// The limit that holds a use now: the provider's own, else the use's.
    pub fn limit_for(&self, usage: Use) -> Option<Limit> {
        self.state().held_of(usage).map(|held| held.limit.clone())
    }

    /// Whether «Мозг» passes the provider by now: a limit is held and its probe is not due (or is under way).
    pub fn paused(&self) -> bool {
        self.paused_at(Utc::now())
    }

    pub fn paused_at(&self, now: DateTime<Utc>) -> bool {
        self.paused_for(Use::Talk, now)
    }

    /// The same for one use: the provider is held, or the use is on its own.
    pub fn paused_for(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.stopping(usage, now).is_some()
    }

    /// The limit that would stop a call of a use right now, its probe left untaken: the provider's or the use's hold
    /// whose probe is not due, or the account's word that the plan lacks the use or is over.
    fn stopping(&self, usage: Use, now: DateTime<Utc>) -> Option<Limit> {
        let held = {
            let state = self.state();
            let held = state.held_of(usage).filter(|held| held.probing(now) || now < held.next_probe);
            held.map(|held| held.limit.clone())
        };
        held.or_else(|| {
            let reason = self.absent(usage, now)?;
            Some(Limit { reason, until: None, wait_seconds: None, pocket: None })
        })
    }

    /// Whether a person is asked before anything else answers a call this limit stopped (docs/plans/
    /// cloud-subscription.md, stage 3): a work whose budget at DuoWave is spent, whose plan lacks works or is over
    /// is not moved to the person's own key without their word. The conversation never asks: its backup answers by
    /// itself and says so once. Nor does a work once the person said «на своём ключе» (the board keeps the answer
    /// until the budget is full again), nor anything of a cloud hub that has no account to show (contract 1).
    pub fn asks_first(&self, usage: Use, limit: &Limit, now: DateTime<Utc>) -> bool {
        if usage != Use::Agent {
            return false;
        }
        let Some(board) = self.board() else { return false };
        // A home with an account is asked at any of its ends, one told without its pocket too: a refusal that says
        // less than the contract asks for is no leave to spend the person's own money.
        let ends = matches!(limit.reason, LimitReason::Ended | LimitReason::Week | LimitReason::Day);
        let ours = limit.of_use() || (ends && board.account().is_some());
        ours && !board.own_key(usage, now)
    }

    /// Whether a call of this use now would be refused with the person asked first: a limit stops it, and it is one of
    /// those (`asks_first`).
    pub fn asks_now(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.stopping(usage, now).is_some_and(|limit| self.asks_first(usage, &limit, now))
    }

    /// Whether «Мозг» passes the provider by for a call of this use now: a limit stops it, and nobody is to be asked
    /// first — the backup takes the call at once. A call a person is asked about goes to the provider all the same:
    /// it is refused in words there, and the work asks.
    pub fn passed_by(&self, usage: Use, now: DateTime<Utc>) -> bool {
        self.stopping(usage, now).is_some_and(|limit| !self.asks_first(usage, &limit, now))
    }

    /// Right before a request: it goes out, or — paused — not, and no request goes to the service. While the probe is
    /// due exactly one request is let through as the probe; the others wait for its end.
    pub fn claim(&self) -> Claim {
        self.claim_at(Utc::now())
    }

    pub fn claim_at(&self, now: DateTime<Utc>) -> Claim {
        self.claim_for(Use::Talk, now)
    }

    pub fn claim_for(&self, usage: Use, now: DateTime<Utc>) -> Claim {
        let paused = {
            let mut state = self.state();
            match state.held_of_mut(usage) {
                None => None,
                Some(held) if held.probing(now) || now < held.next_probe => Some(held.limit.clone()),
                Some(held) => {
                    held.probing_since = Some(now);
                    return Claim::Go { probe: true };
                }
            }
        };
        if let Some(limit) = paused {
            if limit.of_use() || limit.reason == LimitReason::Ended {
                self.ask_account(now);
            }
            return Claim::Paused(limit);
        }
        if let Some(reason) = self.absent(usage, now) {
            self.ask_account(now);
            return Claim::Paused(Limit { reason, until: None, wait_seconds: None, pocket: None });
        }
        Claim::Go { probe: false }
    }

    /// A refusal read as a limit. Wait is held by no pause (a probe under way ends, its next one in 15 minutes);
    /// until-a-time and act are: until the next probe. The same reason again keeps what was said about it.
    pub fn refused(&self, limit: &Limit) {
        self.refused_at(limit, Utc::now());
    }

    pub fn refused_at(&self, limit: &Limit, now: DateTime<Utc>) {
        self.refused_for(Use::Talk, limit, now);
    }

    /// The same for a call of one use: a refusal by budget holds that use alone (`Limit::of_use`), any other the
    /// whole provider.
    pub fn refused_for(&self, usage: Use, limit: &Limit, now: DateTime<Utc>) {
        let mut state = self.state();
        let next_probe = next_probe(limit.until, now);
        if limit.reason.kind() == LimitKind::Wait {
            if let Some(held) = state.held_of_mut(usage).filter(|held| held.probing_since.is_some()) {
                held.probing_since = None;
                held.next_probe = next_probe;
            }
            return;
        }
        let before = if limit.of_use() { state.uses.get(&usage) } else { state.held.as_ref() };
        let (warned, asked) = match before {
            Some(held) if held.limit.reason == limit.reason => (held.warned, held.asked),
            _ => (false, false),
        };
        let held = Held { limit: limit.clone(), next_probe, probing_since: None, warned, asked };
        if !limit.of_use() {
            state.held = Some(held);
            return;
        }
        state.uses.insert(usage, held);
        let board = state.board.clone();
        drop(state);
        // The board holds the use for everyone who shows or asks about it, and asks the account again.
        if let Some(board) = board {
            let why = match limit.reason {
                LimitReason::Absent => HoldWhy::Absent,
                _ => HoldWhy::Budget,
            };
            board.refused(usage, Hold::new(why, limit.pocket.clone(), limit.until, now));
        }
    }

    /// A request failed otherwise (no connection, the service's own error): a probe under way ends, the pause goes on.
    pub fn failed(&self) {
        self.failed_at(Utc::now());
    }

    pub fn failed_at(&self, now: DateTime<Utc>) {
        self.failed_for(Use::Talk, now);
    }

    pub fn failed_for(&self, usage: Use, now: DateTime<Utc>) {
        if let Some(held) = self.state().held_of_mut(usage).filter(|held| held.probing_since.is_some()) {
            held.probing_since = None;
            held.next_probe = next_probe(held.limit.until, now);
        }
    }

    /// A request went through: the limit and the access's word go.
    pub fn answered(&self) {
        self.answered_for(Use::Talk);
    }

    /// A call of one use went through: what held the provider and that use goes. Another use held on its own stays.
    pub fn answered_for(&self, usage: Use) {
        let board = {
            let mut state = self.state();
            state.held = None;
            state.uses.remove(&usage);
            state.problem = None;
            state.board.clone()
        };
        if let Some(board) = board {
            board.served(usage);
        }
    }

    /// The backup's one sentence for this pause: once, then None until another limit.
    pub fn take_warning(&self) -> Option<Limit> {
        let mut state = self.state();
        let held = state.held_of_mut(Use::Talk).filter(|held| !held.warned)?;
        held.warned = true;
        Some(held.limit.clone())
    }

    /// «Пока передавать вопросы Алисе?» for this pause: once, then None until another limit.
    pub fn take_ask(&self) -> Option<Limit> {
        let mut state = self.state();
        let held = state.held_of_mut(Use::Talk).filter(|held| !held.asked)?;
        held.asked = true;
        Some(held.limit.clone())
    }

    /// The uses held on their own now, with the station's words for each: for the card.
    pub fn use_limits(&self) -> Vec<UseLimit> {
        let (now, zone) = (Utc::now(), timezone());
        let state = self.state();
        state
            .uses
            .iter()
            .map(|(usage, held)| UseLimit {
                usage: *usage,
                reason: held.limit.reason,
                until: held.limit.until,
                pocket: held.limit.pocket.clone(),
                words: phrase(&held.limit, self.title(), now, zone.as_deref()),
            })
            .collect()
    }

    /// The station's words for what holds a use now: the provider's limit, the use's own, or the account's word
    /// that the plan lacks the use.
    pub fn phrase_for(&self, usage: Use) -> Option<String> {
        let now = Utc::now();
        let limit = self.limit_for(usage).or_else(|| {
            let reason = self.absent(usage, now)?;
            Some(Limit { reason, until: None, wait_seconds: None, pocket: None })
        })?;
        Some(phrase(&limit, self.title(), now, timezone().as_deref()))
    }

    /// The station's words for the held limit now.
    pub fn phrase(&self) -> Option<String> {
        let limit = self.limit()?;
        Some(phrase(&limit, self.title(), Utc::now(), timezone().as_deref()))
    }

    /// The card's view of the held limit.
    pub fn view(&self) -> Option<LimitView> {
        let limit = self.limit()?;
        let words = phrase(&limit, self.title(), Utc::now(), timezone().as_deref());
        Some(LimitView { reason: limit.reason, until: limit.until, words })
    }

    // What DuoWave's gateway says is spent.

    /// The `x-quota-*` of a response, refusals too: none — the last snapshot stays.
    pub fn quota_seen(&self, headers: &HeaderMap) {
        self.quota_seen_at(headers, Utc::now());
    }

    pub fn quota_seen_at(&self, headers: &HeaderMap, now: DateTime<Utc>) {
        if let Some(quota) = quota_of_headers(headers, now) {
            self.state().quota = Some(quota);
        }
        // The pocket this call is paid from, or the one that refused it (contract 2).
        if let Some(seen) = pocket_of_headers(headers) {
            if let Some(board) = self.board() {
                board.pocket_seen(&seen);
            }
        }
    }

    /// The answer of `GET /v1/quota`.
    pub fn quota_read(&self, quota: Quota) {
        self.state().quota = Some(quota);
    }

    pub fn quota(&self) -> Option<Quota> {
        self.state().quota.clone()
    }

    /// Whether `GET /v1/quota` may be asked now: not more than once a minute, and not while the answers' headers are
    /// fresh. Marks it asked.
    pub fn take_quota_turn(&self, now: DateTime<Utc>) -> bool {
        let mut state = self.state();
        let minute = Duration::seconds(60);
        let fresh = state.quota.as_ref().is_some_and(|quota| now - quota.at < minute);
        if fresh || state.quota_asked.is_some_and(|asked| now - asked < minute) {
            return false;
        }
        state.quota_asked = Some(now);
        true
    }

    /// The longest answer the service gives `model`, as its list of models said; None while it said nothing.
    pub fn output_cap(&self, model: &str) -> Option<u32> {
        self.state().output_caps.get(model).copied()
    }

    /// What the list of models said (`output_caps_of`): it replaces the last list's, a model not in it has no limit
    /// known. An empty one (a list without the field) keeps the last.
    pub fn caps_read(&self, caps: BTreeMap<String, u32>, now: DateTime<Utc>) {
        let mut state = self.state();
        state.caps_asked = Some(now);
        if !caps.is_empty() {
            state.output_caps = caps;
        }
    }

    /// Whether DuoWave's models may be asked for their output limits now: never asked since the start, or not for
    /// `CAPS_EVERY_MINUTES`. Marks it asked. Another service's cell never asks.
    pub fn take_caps_turn(&self, now: DateTime<Utc>) -> bool {
        if self.words() != ErrorWords::DuoWave {
            return false;
        }
        let mut state = self.state();
        if state.caps_asked.is_some_and(|asked| now - asked < Duration::minutes(CAPS_EVERY_MINUTES)) {
            return false;
        }
        state.caps_asked = Some(now);
        true
    }

    /// The 90 % line, once a day (by the day's reset): Some(words) the first time the day's share reaches it.
    pub fn take_near(&self) -> Option<String> {
        let mut state = self.state();
        let day = state.quota.as_ref()?.day.clone()?;
        if day.percent() < NEAR_PERCENT || day.percent() >= 100 {
            return None;
        }
        let key = day.resets_at.unwrap_or(DateTime::<Utc>::MIN_UTC);
        if state.near_said == Some(key) {
            return None;
        }
        state.near_said = Some(key);
        Some(crate::tr!(services::title_daily_limit, title = self.title()))
    }
}

/// The next probe: in 15 minutes, or sooner at the limit's own time.
fn next_probe(until: Option<DateTime<Utc>>, now: DateTime<Utc>) -> DateTime<Utc> {
    let later = now + Duration::minutes(PROBE_EVERY_MINUTES);
    match until {
        Some(until) if until > now && until < later => until,
        _ => later,
    }
}

// Reading a refusal.

/// The `x-quota-*` pair of a counter, with its time: none without both numbers.
fn quota_part(headers: &HeaderMap, name: &str, time: &str) -> Option<QuotaPart> {
    let number = |header: String| headers.get(header)?.to_str().ok()?.trim().parse::<u64>().ok();
    let used = number(format!("x-quota-{name}-used"))?;
    let limit = number(format!("x-quota-{name}-limit"))?;
    let resets_at =
        headers.get(format!("x-quota-{name}-{time}")).and_then(|value| value.to_str().ok()).and_then(parse_time);
    Some(QuotaPart { used, limit, resets_at })
}

/// DuoWave's `x-quota-*` headers (docs: quota-headers.md): none of them — None.
pub fn quota_of_headers(headers: &HeaderMap, now: DateTime<Utc>) -> Option<Quota> {
    let day = quota_part(headers, "day", "reset");
    let period = quota_part(headers, "period", "ends");
    (day.is_some() || period.is_some()).then_some(Quota { day, period, at: now })
}

/// The pocket an answer names (`x-budget-pocket`, `-used`, `-limit`, `-resets`): none without its id and both numbers.
pub fn pocket_of_headers(headers: &HeaderMap) -> Option<PocketSeen> {
    PocketSeen::of_headers(headers)
}

/// The answer of `GET /v1/quota`: `day` and `period` null when the plan has no such limit.
pub fn quota_of_body(body: &Value, now: DateTime<Utc>) -> Option<Quota> {
    let part = |name: &str, time: &str| {
        let part = body.get(name)?;
        Some(QuotaPart {
            used: part.get("used")?.as_u64()?,
            limit: part.get("limit")?.as_u64()?,
            resets_at: part.get(time).and_then(Value::as_str).and_then(parse_time),
        })
    };
    body.as_object()?;
    Some(Quota { day: part("day", "resets_at"), period: part("period", "ends_at"), at: now })
}

/// Each model's output limit in a list of models: OpenAI's form (`data`, `id`, `max_output_tokens`) or Anthropic's
/// (`max_tokens`), as DuoWave's gateway gives both. A model without it, or a zero, is left out.
pub fn output_caps_of(body: &Value) -> BTreeMap<String, u32> {
    let Some(models) = body.get("data").or_else(|| body.get("models")).and_then(Value::as_array) else {
        return BTreeMap::new();
    };
    models
        .iter()
        .filter_map(|model| {
            let id = model.get("id").or_else(|| model.get("name")).and_then(Value::as_str)?;
            let cap = model.get("max_output_tokens").or_else(|| model.get("max_tokens")).and_then(Value::as_u64)?;
            let cap = u32::try_from(cap).ok().filter(|cap| *cap > 0)?;
            Some((id.to_string(), cap))
        })
        .collect()
}

fn parse_time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text.trim()).ok().map(|at| at.with_timezone(&Utc))
}

/// A service's refusal as a limit; None — not a limit (a wrong request, the service's own fault, a key refused by a
/// service that does not say why in words: they stay plain errors). `words` says whose codes are read.
pub fn limit_of(words: ErrorWords, status: u16, headers: &HeaderMap, body: &str, now: DateTime<Utc>) -> Option<Limit> {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let error = parsed.get("error").unwrap_or(&parsed);
    let code = error.get("code").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    // DuoWave says the code in a header too, where a body's form has no place for one (contract 2).
    let code = match headers.get("x-duowave-code").and_then(|value| value.to_str().ok()) {
        Some(header) if code.is_empty() && words == ErrorWords::DuoWave => header.trim().to_lowercase(),
        _ => code,
    };
    let message = error.get("message").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    let kind = error.get("type").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    let wait = super::llm_client::retry_after_secs(headers).map(|after| after.as_secs());
    let after = wait.map(|seconds| now + Duration::seconds(seconds as i64));
    let header_time = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).and_then(parse_time);
    let limit = |reason: LimitReason, until: Option<DateTime<Utc>>| {
        Some(Limit { reason, until, wait_seconds: wait, pocket: None })
    };
    // Too many requests: a minute's wait, or — asked to wait long — until a time.
    let busy = || match wait {
        Some(seconds) if seconds > LONG_WAIT_SECONDS => limit(LimitReason::Later, after),
        _ => limit(LimitReason::Busy, after),
    };
    if words == ErrorWords::DuoWave {
        return match (status, code.as_str()) {
            (401, _) => limit(LimitReason::Revoked, None),
            // A cloud hub of contract 2 names the pocket that is spent: only the call's use is held.
            (402, "quota_exhausted") => match pocket_of_headers(headers) {
                Some(pocket) => Some(Limit {
                    reason: LimitReason::Budget,
                    until: after.or(pocket.resets_at),
                    wait_seconds: wait,
                    pocket: Some(pocket.id),
                }),
                None => limit(LimitReason::Week, after.or_else(|| header_time("x-quota-period-ends"))),
            },
            (402, _) => limit(LimitReason::Ended, None),
            (403, "service_not_in_plan") => limit(LimitReason::Absent, None),
            (429, "day_limit") => Some(Limit {
                reason: LimitReason::Day,
                until: after.or_else(|| header_time("x-quota-day-reset")),
                wait_seconds: wait,
                pocket: pocket_of_headers(headers).map(|pocket| pocket.id),
            }),
            (429, "rate_limited" | "too_many_parallel") => limit(LimitReason::Busy, after),
            (429, _) => busy(),
            (503, "service_busy") => limit(LimitReason::Service, after),
            _ => None,
        };
    }
    // The ChatGPT plan: its own code; the time when it is told.
    if code.contains("usage_limit") {
        let told = error
            .get("resets_in_seconds")
            .and_then(Value::as_i64)
            .map(|seconds| now + Duration::seconds(seconds))
            .or_else(|| error.get("resets_at").and_then(Value::as_i64).and_then(|at| DateTime::from_timestamp(at, 0)));
        return limit(LimitReason::Plan, told.or(after));
    }
    match status {
        // OpenAI's money ran out: a 429 with its own code, or (since 12.2026) the code «credit_balance_exhausted» with
        // the type «insufficient_quota»; read as «too many requests» it told the person to wait instead of to top up.
        _ if code == "insufficient_quota" || kind == "insufficient_quota" || code == "credit_balance_exhausted" => {
            limit(LimitReason::Credits, None)
        }
        402 => limit(LimitReason::Credits, None),
        // Claude's money: a 400 that says so.
        400 if message.contains("credit balance") => limit(LimitReason::Credits, None),
        429 => busy(),
        _ => None,
    }
}

/// A limit as the error a client returns: the station's words, the detail for the log. Held limits are kept on the
/// cell first.
pub fn failure(cell: &ProviderCell, limit: &Limit, status: Option<u16>, code: &str) -> anyhow::Error {
    failure_for(cell, Use::Talk, limit, status, code)
}

/// The same for a call of one use: the error says which use the limit stopped.
pub fn failure_for(cell: &ProviderCell, usage: Use, limit: &Limit, status: Option<u16>, code: &str) -> anyhow::Error {
    let phrase = phrase(limit, cell.title(), Utc::now(), timezone().as_deref());
    let status = status.map(|status| format!("HTTP {status}")).unwrap_or_else(|| "paused".into());
    let code = if code.is_empty() { String::new() } else { format!(": {code}") };
    let until = limit.until.map(|until| format!(" until {}", until.to_rfc3339())).unwrap_or_default();
    let asks = cell.asks_first(usage, limit, Utc::now());
    anyhow::Error::new(SpokenFailure {
        phrase,
        detail: format!("{}: {status}{code} ({:?}{until})", cell.title(), limit.reason),
        held: (!cell.plain()).then(|| Refused { usage, limit: limit.clone(), asks }),
    })
}

/// The provider's limit behind a failure, when it is one: which use it stopped, and why.
pub fn refused_of(error: &anyhow::Error) -> Option<&Refused> {
    error.downcast_ref::<SpokenFailure>().and_then(|failure| failure.held.as_ref())
}

/// A failure the person is asked about before anything else answers in the model's place (`ProviderCell::
/// asks_first`): the backup does not take this call over.
pub fn asks_first(error: &anyhow::Error) -> bool {
    refused_of(error).is_some_and(|refused| refused.asks)
}

/// The refusal's code, for the log: `error.code`, else `error.type`.
pub fn code_of(body: &str) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let error = parsed.get("error").unwrap_or(&parsed);
    ["code", "type"]
        .iter()
        .find_map(|name| error.get(*name).and_then(Value::as_str).filter(|code| !code.is_empty()))
        .unwrap_or_default()
        .to_string()
}

// The home's time zone: one answer for everything that has a clock (the quiet hours, the schedules, the night, answers).

/// The zone the station last named.
static TIMEZONE: RwLock<Option<String>> = RwLock::new(None);
/// The zone the person chose for the home (`HOME_ZONE`).
static CHOSEN: RwLock<Option<String>> = RwLock::new(None);

/// The home keeps to the zone chosen in the settings, now and at each change of it.
pub fn follow_zone(settings: &Arc<crate::settings::SettingsService>, events: &crate::core::events::EventBus) {
    let read = |settings: &crate::settings::SettingsService| {
        choose_zone(settings.get(&crate::settings::definitions::HOME_ZONE, None).as_deref());
    };
    read(settings);
    let settings = Arc::downgrade(settings);
    events.on("home-zone", move |event| {
        if let crate::core::events::GatewayEvent::SettingsChanged { key, user_id: None, .. } = &*event {
            if key == crate::settings::definitions::HOME_ZONE.key {
                if let Some(settings) = settings.upgrade() {
                    read(&settings);
                }
            }
        }
    });
}

fn choose_zone(zone: Option<&str>) {
    let zone = zone.filter(|zone| zone.parse::<chrono_tz::Tz>().is_ok()).map(str::to_string);
    *CHOSEN.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = zone;
}

fn chosen_zone() -> Option<String> {
    CHOSEN.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// The time zone the station last named (an answer's context): the limits' times are said in it.
pub fn set_timezone(timezone: Option<&str>) {
    let Some(timezone) = timezone.filter(|timezone| !timezone.is_empty()) else { return };
    let mut kept = TIMEZONE.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if kept.as_deref() != Some(timezone) {
        *kept = Some(timezone.to_string());
    }
}

fn timezone() -> Option<String> {
    TIMEZONE.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// The home's time zone for a phrase with none of its own (the computer's channel, the panel): the one the station
/// last named. 27.11, the trial of main: on a station hub «Который час?» from its Турбо was answered by the station's
/// own clock, UTC — «9» at 16:00 in the home. None — the computer's own clock is the home's (the computer is the hub).
/// The one chosen in the settings goes before both.
pub fn home_timezone() -> Option<String> {
    chosen_zone().or_else(unchosen_zone)
}

/// The home's zone while none is chosen: what «As on this computer» means.
pub fn unchosen_zone() -> Option<String> {
    system_zone().or_else(timezone)
}

/// The zone this hub knows by itself, without a station: the chosen one, else its own clock's.
pub fn own_zone() -> Option<String> {
    chosen_zone().or_else(system_zone)
}

/// The zone of a phrase said at a device: the chosen one, else the device's (a station names it), else the home's.
pub fn zone_at(device: Option<String>) -> Option<String> {
    chosen_zone().or(device).or_else(unchosen_zone)
}

/// The zone this machine's own clock is set to, when it knows one: a computer's. A station's system says none (UTC),
/// and its zone is the one it names in its answers. 05.12, the trial of always-on: a Mac hub in Thailand took the
/// station's Moscow and the agent said Moscow time.
pub fn system_zone() -> Option<String> {
    // Tests keep to the zones they name, whatever the machine running them is set to.
    if cfg!(test) {
        return None;
    }
    let zone = std::env::var("TZ").ok().filter(|zone| zone.parse::<chrono_tz::Tz>().is_ok());
    let zone = zone.or_else(|| iana_time_zone::get_timezone().ok());
    zone.filter(|zone| {
        zone.parse::<chrono_tz::Tz>().is_ok() && !matches!(zone.as_str(), "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT")
    })
}

// The words.

/// The genitive month, translated.
fn month_name(month0: u32) -> String {
    match month0 {
        0 => crate::tr!(services::january),
        1 => crate::tr!(services::february),
        2 => crate::tr!(services::march),
        3 => crate::tr!(services::april),
        4 => crate::tr!(services::may),
        5 => crate::tr!(services::june),
        6 => crate::tr!(services::july),
        7 => crate::tr!(services::august),
        8 => crate::tr!(services::september),
        9 => crate::tr!(services::october),
        10 => crate::tr!(services::november),
        _ => crate::tr!(services::december),
    }
}

fn local(at: DateTime<Utc>, timezone: Option<&str>) -> Option<NaiveDateTime> {
    crate::skills::own::clock_skill::wall_clock(at, timezone)
}

/// When, where the station is: «в 7:00» today, «завтра в 7:00», «28 ноября в 7:00» later.
fn when_words(until: DateTime<Utc>, now: DateTime<Utc>, timezone: Option<&str>) -> Option<String> {
    let (at, today) = (local(until, timezone)?, local(now, timezone)?);
    let time = format!("{}:{:02}", at.hour(), at.minute());
    let days = (at.date() - today.date()).num_days();
    Some(match days {
        ..=0 => crate::tr!(services::at_time, time = time),
        1 => crate::tr!(services::tomorrow_at_time, time = time),
        _ => crate::tr!(services::on_day_month, day = at.day(), month = month_name(at.month0()), time = time),
    })
}

/// «Попробуйте после …»: «после 7:00» today, «завтра после 7:00», «28 ноября после 7:00» later.
fn after_words(until: DateTime<Utc>, now: DateTime<Utc>, timezone: Option<&str>) -> Option<String> {
    let (at, today) = (local(until, timezone)?, local(now, timezone)?);
    let time = format!("{}:{:02}", at.hour(), at.minute());
    Some(match (at.date() - today.date()).num_days() {
        ..=0 => crate::tr!(services::after_time, time = time),
        1 => crate::tr!(services::after_time_tomorrow, time = time),
        _ => crate::tr!(services::after_time_on, day = at.day(), month = month_name(at.month0()), time = time),
    })
}

/// The date only: «28 ноября», «завтра».
fn date_words(until: DateTime<Utc>, now: DateTime<Utc>, timezone: Option<&str>) -> Option<String> {
    let (at, today) = (local(until, timezone)?, local(now, timezone)?);
    Some(match (at.date() - today.date()).num_days() {
        ..=0 => crate::tr!(services::today),
        1 => crate::tr!(services::tomorrow),
        _ => crate::tr!(services::day_month, day = at.day(), month = month_name(at.month0())),
    })
}

/// «Через минуту», «через N мин», «позже».
fn wait_words(seconds: Option<u64>) -> String {
    match seconds.map(|seconds| seconds.div_ceil(60)) {
        None | Some(0) => crate::tr!(services::later),
        Some(1) => crate::tr!(services::in_minute),
        Some(minutes) => crate::tr!(services::in_minutes_min, minutes = minutes),
    }
}

/// What happened, in one sentence: «Дневной лимит DuoWave закончился.»
pub fn headline(limit: &Limit, title: &str) -> String {
    match limit.reason {
        LimitReason::Busy | LimitReason::Later => crate::tr!(services::too_many_requests, title = title),
        LimitReason::Day => crate::tr!(services::title_daily_limit_is, title = title),
        LimitReason::Week => crate::tr!(services::title_limit_for, title = title),
        LimitReason::Budget => match limit.pocket.as_deref() {
            Some(POCKET_AGENT) => crate::tr!(services::title_tasks_budget, title = title),
            Some(POCKET_MACHINE) => crate::tr!(services::title_machine_budget, title = title),
            Some(POCKET_TOPUP) => crate::tr!(services::title_bought_tokens, title = title),
            _ => crate::tr!(services::title_budget_is, title = title),
        },
        LimitReason::Absent => crate::tr!(services::title_plan_lacks, title = title),
        LimitReason::Plan => crate::tr!(services::title_subscription_limit, title = title),
        LimitReason::Service => crate::tr!(services::title_is_overloaded, title = title),
        LimitReason::Credits => crate::tr!(services::title_account_is, title = title),
        LimitReason::Ended => crate::tr!(services::access_to_title, title = title),
        LimitReason::Revoked => crate::tr!(services::title_connection_is, title = title),
    }
}

/// The station's words without a backup: what happened and when it renews, or what to do.
pub fn phrase(limit: &Limit, title: &str, now: DateTime<Utc>, timezone: Option<&str>) -> String {
    let head = headline(limit, title);
    let when = limit.until.and_then(|until| when_words(until, now, timezone));
    let tail = match limit.reason {
        LimitReason::Busy => crate::tr!(services::try_again_when, when = wait_words(limit.wait_seconds)),
        LimitReason::Later | LimitReason::Service => {
            match limit.until.and_then(|until| after_words(until, now, timezone)) {
                Some(after) => crate::tr!(services::try_again_after, after = after),
                None => crate::tr!(services::try_again_later),
            }
        }
        LimitReason::Day => match when {
            Some(when) => crate::tr!(services::it_renews_when, when = when),
            None => crate::tr!(services::it_renews_tomorrow),
        },
        LimitReason::Week | LimitReason::Budget => {
            match limit.until.and_then(|until| date_words(until, now, timezone)) {
                Some(date) => crate::tr!(services::it_renews_date, date = date),
                None => crate::tr!(services::check_your_title, title = title),
            }
        }
        LimitReason::Absent => crate::tr!(services::check_your_title, title = title),
        LimitReason::Plan => match when {
            Some(when) => crate::tr!(services::it_renews_when, when = when),
            None => crate::tr!(services::choose_another_model),
        },
        LimitReason::Credits => crate::tr!(services::top_up_account),
        LimitReason::Ended => crate::tr!(services::check_your_title, title = title),
        LimitReason::Revoked => crate::tr!(services::connect_title_again, title = title),
    };
    format!("{head} {tail}")
}

/// A hold of hearing, voice or the machine in a limit's own words: «Бюджет DuoWave закончился. Он обновится 24
/// января.» The floors below «Мозг» show them through the gateway's wiring (speech/cloud_speech.rs).
pub fn hold_words(hold: &Hold, title: &str, now: DateTime<Utc>, timezone: Option<&str>) -> String {
    let reason = match hold.why {
        HoldWhy::Budget => LimitReason::Budget,
        HoldWhy::Ended => LimitReason::Ended,
        HoldWhy::Absent => LimitReason::Absent,
        HoldWhy::Revoked => LimitReason::Revoked,
    };
    phrase(&Limit { reason, until: hold.until, wait_seconds: None, pocket: hold.pocket.clone() }, title, now, timezone)
}

/// The same for DuoWave, with the home's time zone and the clock now.
pub fn hold_words_now(hold: &Hold) -> String {
    hold_words(hold, "DuoWave", Utc::now(), home_timezone().as_deref())
}

/// The backup's one sentence: «Дневной лимит DuoWave закончился. До 7:00 отвечает OpenRouter.»
pub fn notice(limit: &Limit, title: &str, backup: &str, now: DateTime<Utc>, timezone: Option<&str>) -> String {
    let head = headline(limit, title);
    let until = match limit.reason.kind() {
        LimitKind::Until => limit.until.and_then(|until| local(until, timezone).zip(local(now, timezone))),
        _ => None,
    };
    let tail = match until {
        Some((at, today)) if at.date() == today.date() => {
            crate::tr!(services::until_time_backup, time = format!("{}:{:02}", at.hour(), at.minute()), backup = backup)
        }
        _ => crate::tr!(services::for_now_backup, backup = backup),
    };
    format!("{head} {tail}")
}

/// The question in «Вместе», asked once a pause: the words, then «Пока передавать вопросы Алисе?».
pub fn ask_words(limit: &Limit, title: &str, now: DateTime<Utc>, timezone: Option<&str>) -> String {
    format!("{} {}", phrase(limit, title, now, timezone), crate::tr!(services::hand_questions_to))
}

/// The same with the station's last time zone and the clock now.
pub fn ask_words_now(limit: &Limit, title: &str) -> String {
    ask_words(limit, title, Utc::now(), timezone().as_deref())
}

/// The backup's sentence with the station's last time zone and the clock now.
pub fn notice_now(limit: &Limit, title: &str, backup: &str) -> String {
    notice(limit, title, backup, Utc::now(), timezone().as_deref())
}

static YES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^(да|давай|давайте|конечно|ага|угу|передавай|передавайте|да передавай|да давай|можно|хорошо)$")
        .expect("a valid pattern")
});
static NO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^(нет|не надо|не нужно|не передавай|не передавайте|нет спасибо|нет не надо|не стоит)$")
        .expect("a valid pattern")
});

/// The answer to «Пока передавать вопросы Алисе?»: yes, no, or None — something else (a new question).
pub fn yes_or_no(text: &str) -> Option<bool> {
    let said = crate::skills::text::normalize(text);
    if YES.is_match(&said) {
        Some(true)
    } else if NO.is_match(&said) {
        Some(false)
    } else {
        None
    }
}

/// A model that speaks of its provider's limit (brain_service.rs `speaking`): as the backup taking over from a limit it
/// says so first, once a pause — «Дневной лимит DuoWave закончился. До 7:00 отвечает OpenRouter.»; as the chosen model
/// it adds the day's 90 % to its last words, once a day. Only the answers people hear are wrapped.
pub struct Spoken {
    inner: Arc<dyn LlmClient>,
    cell: ProviderCell,
    /// The backup's title: it says the limit's sentence; None — the chosen model itself.
    backup: Option<String>,
}

impl Spoken {
    pub fn new(inner: Arc<dyn LlmClient>, cell: ProviderCell, backup: Option<String>) -> Spoken {
        Spoken { inner, cell, backup }
    }
}

impl LlmClient for Spoken {
    fn description(&self) -> String {
        self.inner.description()
    }

    fn output_cap(&self, model: &str) -> Option<u32> {
        self.inner.output_cap(model)
    }

    fn tools(&self) -> bool {
        self.inner.tools()
    }

    fn stream(&self, request: LlmRequest, cancel: CancellationToken) -> LlmStream {
        // Asked when the round starts: the backup only once the chosen model failed, so the limit is the one it failed
        // with; taken once, never again this pause.
        let first = self
            .backup
            .as_ref()
            .and_then(|backup| self.cell.take_warning().map(|limit| notice_now(&limit, self.cell.title(), backup)));
        let near = self.backup.is_none().then(|| self.cell.clone());
        let mut events = self.inner.stream(request, cancel);
        generate(move |y| async move {
            if let Some(first) = first {
                y.send(Ok(LlmEvent::Text(format!("{first} ")))).await;
            }
            while let Some(item) = events.next().await {
                // The last words of an answer (a turn with no calls): the 90 % after them.
                if let (Some(cell), Ok(LlmEvent::Turn(turn))) = (&near, &item) {
                    if turn.tool_calls.is_empty() && !turn.content.trim().is_empty() {
                        if let Some(line) = cell.take_near() {
                            y.send(Ok(LlmEvent::Text(format!(" {line}")))).await;
                        }
                    }
                }
                y.send(item).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use reqwest::header::{HeaderName, HeaderValue};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_str(value).unwrap());
        }
        map
    }

    /// 23.11, 17:52 UTC — 00:52 in Jakarta the next day; the limit renews at 00:00 UTC, 07:00 there.
    fn evening() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 22, 17, 52, 0).unwrap()
    }

    fn body(code: &str) -> String {
        format!(r#"{{"error":{{"code":"{code}","message":"x","type":"rate_limit_error"}}}}"#)
    }

    /// Hearing and voice have no cell of their own in «Мозг»: their hold is said in a limit's words all the same
    /// (docs/plans/cloud-subscription.md, stage 2).
    #[test]
    fn a_hold_of_hearing_or_voice_is_said_in_a_limits_own_words() {
        let now = evening();
        let back = Utc.with_ymd_and_hms(2026, 12, 24, 9, 0, 0).unwrap();
        let hold = |why, pocket: Option<&str>, until| Hold::new(why, pocket.map(str::to_string), until, now);
        let spent = hold_words(&hold(HoldWhy::Budget, Some("plan"), Some(back)), "DuoWave", now, Some("Asia/Jakarta"));
        let same = phrase(
            &Limit { reason: LimitReason::Budget, until: Some(back), wait_seconds: None, pocket: Some("plan".into()) },
            "DuoWave",
            now,
            Some("Asia/Jakarta"),
        );
        assert_eq!(spent, same, "one wording for a model's limit and a voice's");
        assert!(spent.contains("DuoWave") && spent.contains("24"), "{spent}");
        let said: Vec<String> = [HoldWhy::Ended, HoldWhy::Absent, HoldWhy::Revoked]
            .into_iter()
            .map(|why| hold_words(&hold(why, None, None), "DuoWave", now, None))
            .collect();
        assert!(said.iter().all(|words| words.contains("DuoWave")), "{said:?}");
        assert!(said[0] != said[1] && said[1] != said[2], "each reason has its own sentence: {said:?}");
    }

    #[test]
    fn reads_every_services_refusals_as_three_kinds() {
        let now = evening();
        let duowave = |status: u16, code: &str, after: Option<&str>| {
            let headers = headers(&after.map(|after| vec![("retry-after", after)]).unwrap_or_default());
            limit_of(ErrorWords::DuoWave, status, &headers, &body(code), now).map(|limit| limit.reason)
        };
        assert_eq!(duowave(429, "day_limit", Some("22080")), Some(LimitReason::Day));
        assert_eq!(duowave(429, "rate_limited", Some("30")), Some(LimitReason::Busy));
        assert_eq!(duowave(429, "too_many_parallel", Some("2")), Some(LimitReason::Busy));
        assert_eq!(duowave(429, "", Some("3600")), Some(LimitReason::Later));
        assert_eq!(duowave(429, "", Some("60")), Some(LimitReason::Busy));
        assert_eq!(duowave(402, "quota_exhausted", None), Some(LimitReason::Week));
        assert_eq!(duowave(402, "no_access", None), Some(LimitReason::Ended));
        assert_eq!(duowave(401, "unauthorized", None), Some(LimitReason::Revoked));
        assert_eq!(duowave(503, "service_busy", Some("600")), Some(LimitReason::Service));
        assert_eq!(duowave(403, "model_not_in_plan", None), None, "a model, not a limit");
        assert_eq!(duowave(500, "internal", None), None);

        let plain = |status: u16, body: &str, after: Option<&str>| {
            let headers = headers(&after.map(|after| vec![("retry-after", after)]).unwrap_or_default());
            limit_of(ErrorWords::Plain, status, &headers, body, now).map(|limit| limit.reason)
        };
        assert_eq!(plain(429, &body("insufficient_quota"), None), Some(LimitReason::Credits), "OpenAI's money");
        let no_credits = r#"{"error":{"message":"You have no credits remaining.","type":"insufficient_quota","code":"credit_balance_exhausted"}}"#;
        assert_eq!(plain(429, no_credits, None), Some(LimitReason::Credits), "OpenAI's money, the newer code");
        assert_eq!(plain(429, &body("rate_limit_exceeded"), Some("20")), Some(LimitReason::Busy));
        assert_eq!(
            plain(429, r#"{"error":{"message":"free models per day"}}"#, Some("40000")),
            Some(LimitReason::Later)
        );
        assert_eq!(plain(402, r#"{"error":{"message":"Insufficient credits"}}"#, None), Some(LimitReason::Credits));
        let claude =
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"Your credit balance is too low"}}"#;
        assert_eq!(plain(400, claude, None), Some(LimitReason::Credits));
        assert_eq!(plain(400, r#"{"error":{"message":"max_tokens is too large"}}"#, None), None);
        assert_eq!(plain(401, r#"{"error":"bad key"}"#, None), None, "a key refused stays a plain error");
        assert_eq!(plain(429, &body("subscription_sharing_usage_limit_exceeded"), None), Some(LimitReason::Plan));
    }

    #[test]
    fn the_day_limits_time_comes_from_retry_after_or_the_quota_header() {
        let now = evening();
        let by_after =
            limit_of(ErrorWords::DuoWave, 429, &headers(&[("retry-after", "22080")]), &body("day_limit"), now);
        assert_eq!(by_after.unwrap().until, Some(Utc.with_ymd_and_hms(2026, 11, 23, 0, 0, 0).unwrap()));
        let by_header = limit_of(
            ErrorWords::DuoWave,
            429,
            &headers(&[("x-quota-day-reset", "2026-11-23T00:00:00.000Z")]),
            &body("day_limit"),
            now,
        );
        assert_eq!(by_header.unwrap().until, Some(Utc.with_ymd_and_hms(2026, 11, 23, 0, 0, 0).unwrap()));
    }

    #[test]
    fn says_when_the_limit_renews_where_the_station_is() {
        let now = evening();
        let day = Limit {
            reason: LimitReason::Day,
            until: Some(now + Duration::seconds(22080)),
            wait_seconds: None,
            pocket: None,
        };
        // 00:52 in Jakarta: the renewal at 07:00 is the same local day.
        assert_eq!(
            phrase(&day, "DuoWave", now, Some("Asia/Jakarta")),
            "Дневной лимит DuoWave закончился. Он обновится в 7:00."
        );
        // In Moscow it is 20:52: 03:00 tomorrow.
        assert_eq!(
            phrase(&day, "DuoWave", now, Some("Europe/Moscow")),
            "Дневной лимит DuoWave закончился. Он обновится завтра в 3:00."
        );
        let unknown = Limit { until: None, ..day.clone() };
        assert_eq!(
            phrase(&unknown, "DuoWave", now, Some("Asia/Jakarta")),
            "Дневной лимит DuoWave закончился. Он обновится завтра."
        );
        let week = Limit {
            reason: LimitReason::Week,
            until: Some(Utc.with_ymd_and_hms(2026, 11, 28, 9, 14, 2).unwrap()),
            wait_seconds: None,
            pocket: None,
        };
        assert_eq!(
            phrase(&week, "DuoWave", now, Some("Asia/Jakarta")),
            "Лимит DuoWave закончился. Он обновится 28 ноября."
        );
        let busy = Limit { reason: LimitReason::Busy, until: None, wait_seconds: Some(30), pocket: None };
        assert_eq!(phrase(&busy, "DuoWave", now, None), "Слишком много запросов к DuoWave. Попробуйте через минуту.");
        let later = Limit {
            reason: LimitReason::Later,
            until: Some(now + Duration::seconds(22080)),
            wait_seconds: Some(22080),
            pocket: None,
        };
        assert_eq!(
            phrase(&later, "OpenRouter", now, Some("Asia/Jakarta")),
            "Слишком много запросов к OpenRouter. Попробуйте после 7:00."
        );
        let credits = Limit { reason: LimitReason::Credits, until: None, wait_seconds: None, pocket: None };
        assert_eq!(
            phrase(&credits, "OpenAI", now, None),
            "Деньги на счёте OpenAI закончились. Пополните счёт или выберите в пульте другую модель."
        );
        assert_eq!(
            notice(&day, "DuoWave", "OpenRouter", now, Some("Asia/Jakarta")),
            "Дневной лимит DuoWave закончился. До 7:00 отвечает OpenRouter."
        );
        assert_eq!(
            notice(&day, "DuoWave", "OpenRouter", now, Some("Europe/Moscow")),
            "Дневной лимит DuoWave закончился. Пока отвечает OpenRouter.",
            "tomorrow's time is no «до»"
        );
        assert_eq!(
            ask_words(&day, "DuoWave", now, Some("Asia/Jakarta")),
            "Дневной лимит DuoWave закончился. Он обновится в 7:00. Пока передавать вопросы Алисе?"
        );
    }

    #[test]
    fn a_pause_lets_one_probe_through_in_fifteen_minutes_and_an_answer_ends_it() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        assert_eq!(cell.claim_at(now), Claim::Go { probe: false });
        let day =
            Limit { reason: LimitReason::Day, until: Some(now + Duration::hours(6)), wait_seconds: None, pocket: None };
        cell.refused_at(&day, now);
        assert!(cell.paused_at(now));
        assert_eq!(cell.claim_at(now + Duration::minutes(5)), Claim::Paused(day.clone()), "no request while paused");
        let due = now + Duration::minutes(15);
        assert!(!cell.paused_at(due), "the probe is due: «Мозг» asks it");
        assert_eq!(cell.claim_at(due), Claim::Go { probe: true });
        assert_eq!(cell.claim_at(due), Claim::Paused(day.clone()), "one probe at a time");
        assert!(cell.paused_at(due), "while the probe is out, the others go to the backup");
        // Refused again: 15 more minutes, the words not said twice.
        assert_eq!(cell.take_warning(), Some(day.clone()));
        cell.refused_at(&day, due);
        assert_eq!(cell.take_warning(), None, "said once a pause");
        assert_eq!(cell.claim_at(due + Duration::minutes(14)), Claim::Paused(day.clone()));
        // A probe that never reported stops counting after two minutes.
        let second = due + Duration::minutes(15);
        assert_eq!(cell.claim_at(second), Claim::Go { probe: true });
        assert_eq!(cell.claim_at(second + Duration::minutes(3)), Claim::Go { probe: true });
        // A failure of another kind: the pause goes on.
        cell.failed_at(second + Duration::minutes(3));
        assert!(cell.paused_at(second + Duration::minutes(4)));
        // An answer ends it.
        cell.answered();
        assert!(!cell.paused_at(second + Duration::minutes(4)));
        assert_eq!(cell.limit(), None);
    }

    #[test]
    fn the_probe_comes_at_the_limits_own_time_when_it_is_sooner() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        let soon = Limit {
            reason: LimitReason::Day,
            until: Some(now + Duration::minutes(4)),
            wait_seconds: None,
            pocket: None,
        };
        cell.refused_at(&soon, now);
        assert!(cell.paused_at(now + Duration::minutes(3)));
        assert!(!cell.paused_at(now + Duration::minutes(4)));
    }

    #[test]
    fn hears_yes_and_no_and_nothing_else() {
        assert_eq!(yes_or_no("Да."), Some(true));
        assert_eq!(yes_or_no("Алиса, давай"), Some(true));
        assert_eq!(yes_or_no("Нет, не надо"), Some(false));
        assert_eq!(yes_or_no("какая погода"), None);
        assert_eq!(yes_or_no("да нет наверное"), None);
    }

    #[test]
    fn a_minutes_wait_holds_no_pause() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        cell.refused_at(&Limit { reason: LimitReason::Busy, until: None, wait_seconds: Some(30), pocket: None }, now);
        assert!(!cell.paused_at(now));
        assert_eq!(cell.limit(), None);
    }

    #[test]
    fn reads_the_quota_headers_and_says_ninety_percent_once_a_day() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        cell.quota_seen_at(&headers(&[]), now);
        assert_eq!(cell.quota(), None, "no headers: no data, not zero");
        cell.quota_seen_at(
            &headers(&[
                ("x-quota-day-used", "243118"),
                ("x-quota-day-limit", "300000"),
                ("x-quota-day-reset", "2026-11-23T00:00:00.000Z"),
            ]),
            now,
        );
        let quota = cell.quota().unwrap();
        assert_eq!(quota.day.as_ref().unwrap().percent(), 81);
        assert_eq!(quota.period, None, "only the day's triple");
        assert_eq!(cell.take_near(), None, "81 %");
        let full = [
            ("x-quota-day-used", "271000"),
            ("x-quota-day-limit", "300000"),
            ("x-quota-day-reset", "2026-11-23T00:00:00.000Z"),
            ("x-quota-period-used", "612400"),
            ("x-quota-period-limit", "1000000"),
            ("x-quota-period-ends", "2026-11-28T09:14:02.000Z"),
        ];
        cell.quota_seen_at(&headers(&full), now);
        assert_eq!(cell.quota().unwrap().period.unwrap().percent(), 61);
        assert_eq!(cell.take_near().as_deref(), Some("Дневной лимит DuoWave почти закончился."));
        assert_eq!(cell.take_near(), None, "once a day");
        let next_day = [
            ("x-quota-day-used", "280000"),
            ("x-quota-day-limit", "300000"),
            ("x-quota-day-reset", "2026-11-24T00:00:00.000Z"),
        ];
        cell.quota_seen_at(&headers(&next_day), now + Duration::days(1));
        assert!(cell.take_near().is_some(), "a new day");
        let over = QuotaPart { used: 304000, limit: 300000, resets_at: None };
        assert_eq!(over.percent(), 100, "what passes the limit is cut to 100");
        let body = serde_json::json!({
            "plan": {"tier": "trial", "title": "Пробная неделя"},
            "day": {"used": 243118, "limit": 300000, "resets_at": "2026-11-24T00:00:00.000Z"},
            "period": null,
            "now": "2026-11-23T17:40:11.512Z"
        });
        let read = quota_of_body(&body, now).unwrap();
        assert_eq!((read.day.unwrap().percent(), read.period), (81, None));
    }

    #[test]
    fn the_quota_is_asked_at_most_once_a_minute_and_not_while_the_headers_are_fresh() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        assert!(cell.take_quota_turn(now));
        assert!(!cell.take_quota_turn(now + Duration::seconds(30)));
        assert!(cell.take_quota_turn(now + Duration::seconds(61)));
        cell.quota_seen_at(
            &headers(&[("x-quota-day-used", "1"), ("x-quota-day-limit", "2")]),
            now + Duration::seconds(200),
        );
        assert!(!cell.take_quota_turn(now + Duration::seconds(230)), "the answers told it");
    }

    /// DuoWave's `GET /v1/models` (27.11): each model's `max_output_tokens`, its plan's ceiling within it; Anthropic's
    /// form names it `max_tokens`. A model without it, or a zero, has no limit known.
    #[test]
    fn reads_each_models_output_limit_from_the_list_in_either_form() {
        let openai = serde_json::json!({"object": "list", "data": [
            {"id": "duowave-smart", "max_output_tokens": 16384, "context_window": 200000},
            {"id": "duowave-fast", "max_output_tokens": 0},
            {"id": "plain"}
        ]});
        assert_eq!(output_caps_of(&openai), BTreeMap::from([("duowave-smart".to_string(), 16384)]));
        let anthropic =
            serde_json::json!({"data": [{"id": "duowave-smart", "max_tokens": 8192, "max_input_tokens": 1}]});
        assert_eq!(output_caps_of(&anthropic), BTreeMap::from([("duowave-smart".to_string(), 8192)]));
        assert!(output_caps_of(&serde_json::json!({"error": "x"})).is_empty());
    }

    #[test]
    fn duowaves_models_are_asked_for_their_limits_once_an_hour_and_another_service_never() {
        let now = evening();
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        assert_eq!(cell.output_cap("duowave-smart"), None);
        assert!(cell.take_caps_turn(now));
        assert!(!cell.take_caps_turn(now + Duration::minutes(30)));
        cell.caps_read(BTreeMap::from([("duowave-smart".to_string(), 8192)]), now + Duration::minutes(40));
        assert_eq!(cell.output_cap("duowave-smart"), Some(8192));
        assert!(!cell.take_caps_turn(now + Duration::minutes(90)), "read 50 minutes ago");
        assert!(cell.take_caps_turn(now + Duration::minutes(101)), "the plan may have changed");
        // A list without the field keeps what the last one said; a new one replaces it.
        cell.caps_read(BTreeMap::new(), now + Duration::minutes(102));
        assert_eq!(cell.output_cap("duowave-smart"), Some(8192));
        cell.caps_read(BTreeMap::from([("duowave-smart".to_string(), 16384)]), now + Duration::minutes(103));
        assert_eq!(cell.output_cap("duowave-smart"), Some(16384));
        assert!(!ProviderCell::new("OpenRouter", ErrorWords::Plain).take_caps_turn(now));
    }

    /// An account of the contract's kind: «Плюс с агентом», the agent's pocket spent or not.
    fn account(agent_used: u64, now: DateTime<Utc>) -> Account {
        let resets = (now + Duration::days(30)).to_rfc3339();
        let body = serde_json::json!({
            "contract": 2, "now": now.to_rfc3339(),
            "plan": { "tier": "plus_agent", "state": "active", "renews": false },
            "budget": [
                { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 10, "limit": 6_000_000,
                  "resets_at": resets },
                { "id": "agent", "covers": ["agent"], "used": agent_used, "limit": 12_000_000, "resets_at": resets }
            ]
        });
        Account::of_in(&body, now, None).expect("an account")
    }

    fn duowave_with_board() -> (ProviderCell, Arc<AccountBoard>) {
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        let board = crate::core::account::testing::turned_on();
        cell.set_board(Some(board.clone()));
        (cell, board)
    }

    /// The cloud hub's refusal by the agent's pocket, as the contract words it.
    fn agent_refusal(now: DateTime<Utc>) -> Limit {
        let resets = (now + Duration::days(30)).to_rfc3339();
        let refusal = headers(&[
            ("x-duowave-code", "quota_exhausted"),
            ("x-budget-pocket", "agent"),
            ("x-budget-used", "12003400"),
            ("x-budget-limit", "12000000"),
            ("x-budget-resets", resets.as_str()),
        ]);
        limit_of(ErrorWords::DuoWave, 402, &refusal, "", now).expect("a limit")
    }

    /// A work's budget that ended holds the works alone: the conversation goes on with the same provider. The work
    /// is not moved to the backup by itself — the person is asked first, and their «на своём ключе» lets it.
    #[test]
    fn a_spent_pocket_holds_its_use_alone_and_a_work_asks_before_the_backup() {
        let now = Utc::now();
        let (cell, board) = duowave_with_board();
        board.set_account(Some(account(11_000_000, now)), now);
        let limit = agent_refusal(now);
        assert_eq!((limit.reason, limit.pocket.as_deref()), (LimitReason::Budget, Some("agent")));
        assert!(limit.until.is_some_and(|until| until > now + Duration::days(29)), "the pocket's own date");
        assert!(limit.of_use());
        cell.refused_for(Use::Agent, &limit, now);

        // The conversation is not touched; the works are stopped before anything goes out.
        assert!(!cell.paused_for(Use::Talk, now) && cell.paused_for(Use::Agent, now));
        assert_eq!(cell.claim_for(Use::Talk, now), Claim::Go { probe: false });
        assert_eq!(cell.claim_for(Use::Agent, now), Claim::Paused(limit.clone()));
        assert_eq!(cell.limit(), None, "the card's own limit is the conversation's");
        assert_eq!(cell.use_limits().iter().map(|held| held.usage).collect::<Vec<_>>(), [Use::Agent]);
        assert_eq!(cell.phrase_for(Use::Agent).map(|words| words.contains("Бюджет задач DuoWave")), Some(true));
        // The board holds it for the panel and the question.
        let hold = board.hold(Use::Agent, now).expect("held on the board");
        assert_eq!((hold.why, hold.pocket.as_deref()), (HoldWhy::Budget, Some("agent")));
        assert!(board.hold(Use::Talk, now).is_none());

        // «Мозг» does not pass the provider by for a work: the call is refused in words and the work asks.
        assert!(cell.asks_first(Use::Agent, &limit, now));
        assert!(!cell.passed_by(Use::Agent, now) && !cell.passed_by(Use::Talk, now));
        let refused = failure_for(&cell, Use::Agent, &limit, Some(402), "quota_exhausted");
        assert!(asks_first(&refused));
        assert_eq!(refused_of(&refused).map(|refused| refused.usage), Some(Use::Agent));
        // The person's yes: from now on the backup takes the works at once.
        board.choose(Use::Agent, crate::core::account::Choice::Own, now);
        assert!(cell.passed_by(Use::Agent, now) && !cell.passed_by(Use::Talk, now));
        assert!(!asks_first(&failure_for(&cell, Use::Agent, &limit, Some(402), "quota_exhausted")));

        // Tokens bought: the account shows room, and the works go on at once, with no probe to wait for.
        let fresh = account(1_000_000, now);
        board.set_account(Some(fresh.clone()), now);
        assert_eq!(cell.account_seen(&fresh, now), [Use::Agent]);
        assert!(!cell.paused_for(Use::Agent, now) && !cell.passed_by(Use::Agent, now));
        assert!(board.hold(Use::Agent, now).is_none() && !board.own_key(Use::Agent, now));
        assert_eq!(cell.claim_for(Use::Agent, now), Claim::Go { probe: false });
    }

    /// The subscription turned off, as every home has it until a developer turns it on: the same refusals of a cloud
    /// hub that speaks contract 2 already are read as contract 1 gives them. The period's limit holds the whole
    /// provider, the backup takes everything by itself, and nobody is asked. Turned off again, the uses it held go.
    #[test]
    fn without_the_subscription_a_refusal_names_no_pocket_and_nobody_is_asked() {
        let now = Utc::now();
        let ends = Utc.with_ymd_and_hms(2027, 1, 24, 9, 0, 0).unwrap();
        let refusal = headers(&[
            ("x-duowave-code", "quota_exhausted"),
            ("x-budget-pocket", "agent"),
            ("x-budget-used", "12003400"),
            ("x-budget-limit", "12000000"),
            ("x-budget-resets", "2027-01-20T09:00:00Z"),
            ("x-quota-period-ends", "2027-01-24T09:00:00Z"),
        ]);
        let cell = ProviderCell::new("DuoWave", ErrorWords::DuoWave);
        let board = AccountBoard::new();
        cell.set_board(Some(board.clone()));
        assert!(cell.board().is_none(), "the board is there, and it is turned off");
        let limit = cell.limit_of(402, &refusal, &body("quota_exhausted"), now).expect("a limit");
        assert_eq!((limit.reason, limit.pocket.as_deref(), limit.until), (LimitReason::Week, None, Some(ends)));
        cell.quota_seen_at(&refusal, now);
        cell.refused_for(Use::Agent, &limit, now);
        for usage in [Use::Agent, Use::Talk] {
            assert!(cell.passed_by(usage, now) && !cell.asks_first(usage, &limit, now), "{usage:?}");
        }
        assert!(cell.use_limits().is_empty() && cell.limit() == Some(limit.clone()));
        let refused = failure_for(&cell, Use::Agent, &limit, Some(402), "quota_exhausted");
        assert!(refused_of(&refused).is_none() && !asks_first(&refused), "a work goes on with the backup");
        // The code told in the header alone, and a service the plan lacks: contract 1 has neither.
        assert_eq!(cell.limit_of(402, &refusal, "", now).map(|limit| limit.reason), Some(LimitReason::Ended));
        assert!(cell.limit_of(403, &headers(&[]), &body("service_not_in_plan"), now).is_none());
        // Another provider's refusals are read as ever, and a work's stop knows its limit.
        let other = ProviderCell::new("OpenRouter", ErrorWords::Plain);
        let money = other.limit_of(402, &headers(&[]), "", now).expect("a limit");
        assert_eq!(money.reason, LimitReason::Credits);
        assert!(refused_of(&failure_for(&other, Use::Agent, &money, Some(402), "")).is_some());

        // The same refusal with the subscription on, and turned off again: the use is held no more.
        cell.reset();
        board.turn(true);
        board.set_account(Some(account(11_000_000, now)), now);
        let limit = cell.limit_of(402, &refusal, &body("quota_exhausted"), now).expect("a limit");
        assert_eq!((limit.reason, limit.pocket.as_deref()), (LimitReason::Budget, Some("agent")));
        cell.refused_for(Use::Agent, &limit, now);
        assert!(cell.asks_now(Use::Agent, now) && !cell.passed_by(Use::Agent, now));
        board.turn(false);
        cell.forget_uses();
        assert!(!cell.paused_for(Use::Agent, now) && cell.use_limits().is_empty());
        assert_eq!(cell.claim_for(Use::Agent, now), Claim::Go { probe: false });
    }

    /// The plan ended while a budget was spent (seen on a run against the pretend cloud hub, 24.12.2026): the words
    /// about the budget and its date would be false now. The hold goes, and the account's word stops the calls.
    #[test]
    fn a_spent_budget_is_no_reason_once_the_plan_is_over() {
        let now = Utc::now();
        let (cell, board) = duowave_with_board();
        board.set_account(Some(account(0, now)), now);
        let refusal = headers(&[("x-budget-pocket", "plan"), ("x-budget-used", "6"), ("x-budget-limit", "6")]);
        let limit = limit_of(ErrorWords::DuoWave, 402, &refusal, &body("quota_exhausted"), now).unwrap();
        cell.refused_for(Use::Talk, &limit, now);
        assert_eq!(cell.use_limits().iter().map(|held| held.reason).collect::<Vec<_>>(), [LimitReason::Budget]);
        assert_eq!(board.hold(Use::Talk, now).map(|hold| hold.why), Some(HoldWhy::Budget));

        // The plan is over, and the cloud hub lists no pocket any more.
        let mut ended = account(0, now);
        ended.plan.state = crate::core::account::PlanState::Ended;
        ended.budget.clear();
        board.set_account(Some(ended.clone()), now);
        assert!(cell.account_seen(&ended, now).is_empty(), "nothing has budget again");
        assert!(cell.use_limits().is_empty(), "no words about a budget that is no reason now");
        assert!(board.hold(Use::Talk, now).is_none());
        assert_eq!(board.state(Use::Talk, now), crate::core::account::UseState::Ended);
        // The calls are still not sent, and the words are about the plan.
        let Claim::Paused(stopped) = cell.claim_for(Use::Talk, now) else {
            panic!("a use of an ended plan is not sent")
        };
        assert_eq!(stopped.reason, LimitReason::Ended);

        // A plan again, with room: the calls go.
        let fresh = account(1_000_000, now);
        board.set_account(Some(fresh.clone()), now);
        cell.account_seen(&fresh, now);
        assert_eq!(cell.claim_for(Use::Talk, now), Claim::Go { probe: false });
        assert_eq!(board.state(Use::Talk, now), crate::core::account::UseState::Fine);
    }

    /// The conversation's budget keeps today's manner: the provider is passed by, the backup answers by itself and
    /// says so once. Nobody is asked.
    #[test]
    fn the_conversations_budget_is_passed_to_the_backup_without_a_question() {
        let now = Utc::now();
        let (cell, board) = duowave_with_board();
        board.set_account(Some(account(0, now)), now);
        let refusal = headers(&[("x-budget-pocket", "plan"), ("x-budget-used", "6"), ("x-budget-limit", "6")]);
        let limit = limit_of(ErrorWords::DuoWave, 402, &refusal, &body("quota_exhausted"), now).unwrap();
        assert_eq!(limit.reason, LimitReason::Budget);
        cell.refused_for(Use::Talk, &limit, now);
        assert!(cell.passed_by(Use::Talk, now) && !cell.asks_first(Use::Talk, &limit, now));
        assert!(!cell.paused_for(Use::Agent, now), "the works have a pocket of their own");
        assert_eq!(cell.take_warning().map(|limit| limit.reason), Some(LimitReason::Budget));
        assert_eq!(cell.take_warning(), None, "said once");
        assert!(!asks_first(&failure_for(&cell, Use::Talk, &limit, Some(402), "quota_exhausted")));
        // An answer of the conversation ends its hold; a work's hold would stay.
        cell.refused_for(Use::Agent, &agent_refusal(now), now);
        cell.answered_for(Use::Talk);
        assert!(!cell.paused_for(Use::Talk, now) && cell.paused_for(Use::Agent, now));
        assert!(board.hold(Use::Talk, now).is_none() && board.hold(Use::Agent, now).is_some());
    }

    /// A plan without works («Плюс»): a work's call is not sent at all, in words the plan lacks it, and the work
    /// asks. A cloud hub of contract 1 names no pocket and has no account: everything is as before.
    #[test]
    fn a_use_the_plan_lacks_is_not_sent_and_an_old_cloud_hub_changes_nothing() {
        let now = Utc::now();
        let (cell, board) = duowave_with_board();
        let plus = serde_json::json!({
            "contract": 2, "now": now.to_rfc3339(), "plan": { "tier": "plus", "state": "active" },
            "budget": [ { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 1, "limit": 10 } ]
        });
        board.set_account(Account::of_in(&plus, now, None), now);
        let Claim::Paused(limit) = cell.claim_for(Use::Agent, now) else { panic!("a work's call went out") };
        assert_eq!(limit.reason, LimitReason::Absent);
        assert!(cell.asks_first(Use::Agent, &limit, now) && !cell.passed_by(Use::Agent, now));
        assert_eq!(
            cell.phrase_for(Use::Agent).as_deref(),
            Some("В тарифе DuoWave этого нет. Загляните в кабинет DuoWave.")
        );
        assert_eq!(cell.claim_for(Use::Talk, now), Claim::Go { probe: false });
        // An account read long ago says nothing: the cloud hub is asked.
        let later = now + Duration::minutes(ACCOUNT_FRESH_MINUTES + 1);
        assert_eq!(cell.claim_for(Use::Agent, later), Claim::Go { probe: false });
        // The plan over, as the account says it: a work asks («Продлить»), the conversation goes to its backup.
        let ended = Limit { reason: LimitReason::Ended, until: None, wait_seconds: None, pocket: None };
        assert!(cell.asks_first(Use::Agent, &ended, now) && !cell.asks_first(Use::Talk, &ended, now));

        // Contract 1: the period's limit holds the whole provider, the backup takes everything, nobody is asked.
        let (old, _) = duowave_with_board();
        let week = limit_of(ErrorWords::DuoWave, 402, &headers(&[]), &body("quota_exhausted"), now).unwrap();
        assert_eq!((week.reason, week.of_use()), (LimitReason::Week, false));
        old.refused_for(Use::Agent, &week, now);
        assert!(old.passed_by(Use::Agent, now) && old.passed_by(Use::Talk, now));
        assert!(!old.asks_first(Use::Agent, &week, now));
        assert!(!old.asks_first(Use::Agent, &ended, now), "no account to show: as before");
        // The same refusal told a home with an account, its pocket left out: the person is asked all the same.
        assert!(cell.asks_first(Use::Agent, &week, now) && !cell.asks_first(Use::Talk, &week, now));
        // Another provider's limit never asks.
        let other = ProviderCell::new("OpenRouter", ErrorWords::Plain);
        let credits = Limit { reason: LimitReason::Credits, until: None, wait_seconds: None, pocket: None };
        other.refused_for(Use::Agent, &credits, now);
        assert!(other.passed_by(Use::Agent, now) && !other.asks_first(Use::Agent, &credits, now));
    }
}
