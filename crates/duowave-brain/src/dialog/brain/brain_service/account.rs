//! The home's account at DuoWave, asked of the cloud hub (docs/plans/cloud-subscription.md, stage 1; the contract's
//! section 3). «Мозг» asks `GET /v1/account` by the contract's rules, writes the answer on the board the floors share
//! (core/account.rs) and keeps the last one on the provider's row, so a restart knows the services before the first
//! answer. A cloud hub of contract 1 answers 404, and everything goes on as before it.
//!
//! What a person sees of it is `SubscriptionView`: shares and dates, never the numbers. A page of the cabinet is
//! opened by a link the account gave (`account_link`), and the account is then asked every few seconds, so a purchase
//! shows without a restart.
//!
//! When a budget ends (stage 3) the person answers once per budget and period: their own key takes the use, or it
//! waits (`account_choose`); buying tokens is the cabinet's page. Each answer is the event `budget.choice`. The home
//! says a budget's last share, its end, bought tokens and its return once each (`HomeNotices`), and a use the person
//! gave to their own key returns to DuoWave by itself when the budget has room again.
//!
//! All of it waits behind one switch, off until the subscription is checked (`DUOWAVE_SUBSCRIPTION`, a hidden
//! developer's option). It is read here alone and turns the board on or off. Off, the cloud hub is not asked and the
//! board stays empty, so every floor works as it did before the subscription.

use std::collections::BTreeMap;
use std::sync::{Mutex, Weak};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};

use super::{key_of, BrainService, ProviderRow};
use crate::core::account::{
    Account, Choice, Chosen, Hold, HoldWhy, Level, PlanState, Pocket, Reach, Use, UseState, CONTRACT, POCKET_AGENT,
    POCKET_MACHINE, POCKET_TOPUP,
};
use crate::core::events::{Actor, GatewayEvent};
use crate::core::identity::PrincipalKind;
use crate::core::notices::HomeNotices;
use crate::course::{self, kinds, Event, How};
use crate::dialog::brain::presets::DUOWAVE_PRESET;
use crate::dialog::llm::limits::hold_words_now;
use crate::dialog::llm::{bearer_of, describe_http_error as describe, egress_refusal, LlmSettings};
use crate::platform::http::ApiError;
use crate::settings::definitions::{DUOWAVE_CHOICES, DUOWAVE_SUBSCRIPTION};
use crate::utils::http::client;

/// What the cloud hub said of the account lies on its provider's row under this prefix (`options`): the cloud hub's
/// word, never the panel's to change, and not shown to it as it is.
pub(super) const ACCOUNT_PREFIX: &str = "account.";
/// The last answer, as the board holds it.
const ACCOUNT_LAST: &str = "account.last";

/// The contract's rules of asking (section 3).
const HOURLY: i64 = 60 * 60;
/// While a person looks at the account in the panel.
const LOOKED_EVERY: i64 = 60;
/// After a link of the cabinet was followed.
const FOLLOWED_EVERY: i64 = 5;
const FOLLOWED_FOR: i64 = 10 * 60;
/// Two questions are never closer than this.
const SOONEST: i64 = 5;
/// A date of the account is looked at this long after it came: the cloud hub's clock may be a little behind.
const AFTER_DATE: i64 = 5;
/// The first question after one that did not go through, doubled up to an hour.
const AGAIN_FIRST: i64 = 60;
/// The answer kept on the row is written again when it is this old, so the card of a restart is not far behind.
const STORED_FRESH: i64 = 60 * 60;
const ASK_TIMEOUT: Duration = Duration::from_secs(10);
/// A page's way back to the panel, as the contract takes it.
const RETURN_URL_MAX: usize = 512;

/// How a question to the cloud hub ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    /// No provider of DuoWave has a key: nobody to ask about.
    Nobody,
    /// The cloud hub of contract 1: it has no account.
    Old,
    Fresh,
    /// It did not go through, or the answer was no account: asked again soon.
    Failed,
}

/// What the account's client remembers between two questions.
#[derive(Default)]
pub(super) struct Watch {
    state: Mutex<Watching>,
    /// Who says the budget's lines to the people of the home (the gateway's link to the outbox). Unset — nobody: the
    /// events and the card still tell.
    notices: std::sync::OnceLock<std::sync::Arc<dyn HomeNotices>>,
}

#[derive(Default)]
struct Watching {
    /// When the cloud hub was asked last, answered or not.
    asked_at: Option<DateTime<Utc>>,
    /// The next question by the rules; None — at once.
    next_at: Option<DateTime<Utc>>,
    /// Questions in a row that did not go through.
    failures: u32,
    /// A link of the cabinet was followed.
    followed: Option<Followed>,
    /// What the event log was told last, by the pocket's id.
    told: Option<Told>,
    /// What the panel was told last.
    shown: Option<SubscriptionView>,
    /// The person's answers as last seen: one that is gone while its use goes out again is the use's return to
    /// DuoWave. None — not looked at yet.
    chosen: Option<BTreeMap<Use, Chosen>>,
}

struct Followed {
    until: DateTime<Utc>,
    /// The account's shape when the link was followed: a change of it is what the person went for.
    from: Option<Value>,
}

/// The marks of the account the event log has: each pocket's level, the plan, and the uses whose calls do not go
/// out for the account's own reason.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Told {
    plan: (Option<String>, PlanState),
    levels: BTreeMap<String, Level>,
    closed: std::collections::BTreeSet<Use>,
}

/// The thread the budget's lines share in the outbox.
const NOTICE_KEY: &str = "duowave-budget";
/// The uses a person answers for at a budget's end: the agent's tasks take a key of their own or wait, the machine
/// waits. The conversation, hearing and voice go on with what the home has by themselves.
const ASKED_USES: [Use; 2] = [Use::Agent, Use::Machine];

/// What holds a use of the account, as a work asks about it (stage 3): the words, and what the person can answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountAsk {
    /// «Бюджет задач DuoWave закончился. Он обновится 24 января.»
    pub words: String,
    /// The same with the answers named: «… Докупить токены, работать на своём ключе OpenRouter или подождать?»
    pub question: String,
    pub why: HoldWhy,
    /// The cabinet's page that answers it, when the account offers it: `topup`, or `plans` once the plan is over or
    /// lacks the use.
    pub page: Option<&'static str>,
    /// Whose key takes the use over on «Работать на своём ключе»: the provider's title. None — no key of the
    /// person's own is connected.
    pub own: Option<String>,
    /// Waiting brings it back (a budget's date, the plan's next payment): «Подождать» is an answer.
    pub waits: bool,
    pub until: Option<DateTime<Utc>>,
}

/// The name of a budget in a sentence about it, by the pocket that pays: the tasks', the machine's, the bought
/// tokens, or DuoWave's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    Tasks,
    Machine,
    Bought,
    Plan,
}

impl Named {
    fn of_pocket(id: &str) -> Named {
        match id {
            POCKET_AGENT => Named::Tasks,
            POCKET_MACHINE => Named::Machine,
            POCKET_TOPUP => Named::Bought,
            _ => Named::Plan,
        }
    }

    fn of_use(usage: Use) -> Named {
        match usage {
            Use::Agent => Named::Tasks,
            Use::Machine => Named::Machine,
            Use::Talk | Use::Hearing | Use::Voice => Named::Plan,
        }
    }

    /// «Бюджет задач почти закончился.»
    fn almost(self) -> String {
        match self {
            Named::Tasks => crate::tr!(services::tasks_budget_almost),
            Named::Machine => crate::tr!(services::machine_budget_almost),
            Named::Bought => crate::tr!(services::bought_tokens_almost),
            Named::Plan => crate::tr!(services::duowave_budget_almost),
        }
    }

    /// «Бюджет задач обновился.»
    fn renewed(self) -> String {
        match self {
            Named::Tasks => crate::tr!(services::tasks_budget_renewed),
            Named::Machine => crate::tr!(services::machine_budget_renewed),
            Named::Bought | Named::Plan => crate::tr!(services::duowave_budget_renewed),
        }
    }
}

impl Watch {
    fn lock(&self) -> std::sync::MutexGuard<'_, Watching> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

// ───────── What the panel shows ─────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub state: PlanState,
    pub renews: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<DateTime<Utc>>,
}

/// A day's limit inside a pocket, as a share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    pub percent: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
}

/// A pocket as a share with its dates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PocketView {
    pub id: String,
    /// The cloud hub's name for a pocket the gateway has no words for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub covers: Vec<Use>,
    pub percent: u8,
    pub level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<DayView>,
}

/// Where one use stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UseView {
    #[serde(rename = "use")]
    pub usage: Use,
    pub state: UseState,
    /// The pocket that pays for it now, or the one that refused it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pocket: Option<String>,
    /// When it has budget again, as far as the account tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime<Utc>>,
    /// The question stands (stage 3): the use does not go out and the person has not answered. With `words`: what
    /// the home says of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// The key of the person's own that takes a use over when they say so (stage 3): «Запасная», on a provider that is
/// not DuoWave's. The screen names it before the switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnKeyView {
    pub provider: String,
    pub title: String,
    pub model: String,
}

/// The account at DuoWave on its provider's card: the plan, what it holds, the budgets as shares with their dates,
/// where each use stands, and which pages of the cabinet the account offers. A person sees a share, never the number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionView {
    pub plan: PlanView,
    /// What the plan holds: `thinking`, `hearing`, `voice`, `machine`.
    pub services: Vec<&'static str>,
    pub pockets: Vec<PocketView>,
    pub uses: Vec<UseView>,
    /// The pages the account offers now (`plans`, `topup`, `manage`, `usage`): each is opened by
    /// `POST /api/v1/brain/account/link`.
    pub links: Vec<&'static str>,
    /// Whose key pays after «Работать на своём ключе»; absent — none is connected, and the answer leads to choosing
    /// one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnKeyView>,
}

const LINKS: [&str; 4] = ["plans", "topup", "manage", "usage"];

fn pocket_view(pocket: &Pocket, clock: DateTime<Utc>) -> PocketView {
    PocketView {
        id: pocket.id.clone(),
        title: pocket.title.clone().filter(|_| !pocket.known()),
        covers: pocket.covers.clone(),
        percent: pocket.percent(),
        level: pocket.level(clock),
        resets_at: pocket.resets_at,
        expires_at: pocket.expires_at,
        day: pocket.day.as_ref().map(|day| DayView {
            percent: day.used.saturating_mul(100).checked_div(day.limit).map_or(100, |share| share.min(100) as u8),
            resets_at: day.resets_at,
        }),
    }
}

/// The account without what changes with every call: what a restart has to know, and what a purchase changes.
fn shape(account: &Account) -> Value {
    let mut shape = account.clone();
    shape.now = DateTime::<Utc>::UNIX_EPOCH;
    shape.at = DateTime::<Utc>::UNIX_EPOCH;
    for pocket in &mut shape.budget {
        pocket.used = 0;
        if let Some(day) = &mut pocket.day {
            day.used = 0;
        }
    }
    serde_json::to_value(shape).unwrap_or(Value::Null)
}

/// Where each pocket stands at `now`: near its end, at its last share, spent. A few changes a month.
fn levels(account: &Account, now: DateTime<Utc>) -> Vec<Level> {
    let clock = account.clock(now);
    account.budget.iter().map(|pocket| pocket.level(clock)).collect()
}

/// A way back to the panel as the cabinet takes it (the contract's section 5): `https` anywhere, `http` only to this
/// computer, the home network and `*.local`, without a login, up to 512 characters.
fn return_url(given: &str) -> Option<String> {
    let given = given.trim();
    if given.is_empty() || given.chars().count() > RETURN_URL_MAX {
        return None;
    }
    let url = url::Url::parse(given).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?;
    let home = crate::operations::networks::is_local_url(Some(given)) || host.ends_with(".local");
    match url.scheme() {
        "https" => Some(given.to_string()),
        "http" if home => Some(given.to_string()),
        _ => None,
    }
}

/// A language tag as a page takes it: letters, digits and `-`, up to 35.
fn language(given: &str) -> Option<String> {
    let tag = given.trim();
    (!tag.is_empty() && tag.len() <= 35 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .then(|| tag.to_string())
}

impl BrainService {
    /// Whether the home has DuoWave's subscription turned on, told to the board: the one place that reads the
    /// setting. At «Мозг»'s build and at the switch.
    pub(super) fn read_subscription(&self) {
        self.board.turn(self.settings.get(&DUOWAVE_SUBSCRIPTION, None).unwrap_or(false));
    }

    /// DuoWave's subscription turned on or off (a hidden developer's option). Off, what the account left behind goes:
    /// its last answer on the provider's row, the uses it held, the answers at a budget's end. The hearing and voice it
    /// gave go with the board's word (src/links/subscription.rs). On, the cloud hub is asked at once.
    pub fn set_subscription(&self, on: bool, actor: Option<Actor>) -> Result<(), ApiError> {
        self.settings.set(&DUOWAVE_SUBSCRIPTION, &on, actor.clone())?;
        if self.board.on() == on {
            return Ok(());
        }
        // The next question is due at once, and what was told and shown of the account starts anew.
        *self.account.lock() = Watching::default();
        self.read_subscription();
        if !on {
            let (rows, _) = self.snapshot();
            for row in rows.iter().filter(|row| row.preset == DUOWAVE_PRESET) {
                self.keep_answer(row, None);
                if let Some(cell) = self.limit_cell(row) {
                    cell.forget_uses();
                }
            }
        }
        self.board.ask();
        self.events.emit(GatewayEvent::BrainChanged { change: "subscription".into(), provider_id: None, actor });
        Ok(())
    }

    /// The provider that reaches DuoWave now, with its settings: the first of DuoWave's with a key. Written on the
    /// board. With another one than before, the answer kept on its row and the person's answers come back first.
    /// Nobody, while the subscription is turned off.
    fn sync_reach(&self, now: DateTime<Utc>) -> Option<(ProviderRow, LlmSettings)> {
        if !self.board.on() {
            return None;
        }
        let (rows, _) = self.snapshot();
        let id = rows
            .iter()
            .find(|row| row.preset == DUOWAVE_PRESET && self.secrets.has(&key_of(&row.id)))
            .map(|row| row.id.clone());
        let paired = id
            .and_then(|id| self.paired(&id).ok())
            .filter(|(row, settings)| row.preset == DUOWAVE_PRESET && settings.api_key.is_some());
        let base = paired
            .as_ref()
            .and_then(|(_, settings)| settings.base_url.as_deref())
            .map(|base| base.trim_end_matches('/').to_string())
            .filter(|base| !base.is_empty());
        let (Some((row, settings)), Some(base_url)) = (paired, base) else {
            self.board.set_reach(None);
            return None;
        };
        let reach = Reach { provider: row.id.clone(), base_url, key_id: key_of(&row.id) };
        let before = self.board.reach();
        let another = before.is_none_or(|before| before.provider != reach.provider || before.key_id != reach.key_id);
        self.board.set_reach(Some(reach));
        if another {
            let kept = row.options.get(ACCOUNT_LAST).and_then(|text| serde_json::from_str::<Account>(text).ok());
            if let Some(account) = kept {
                self.board.set_account(Some(account), now);
                let answers = self.settings.get(&DUOWAVE_CHOICES, None).unwrap_or_default();
                self.board.restore_choices(answers.clone(), now);
                // As they were kept: one whose date came while the gateway did not run is the use's return, told at
                // the next look (`note_account`).
                self.account.lock().chosen = Some(answers);
            }
        }
        Some((row, settings))
    }

    /// Who says the budget's lines to the people of the home: the gateway's link to the outbox.
    pub fn set_home_notices(&self, notices: std::sync::Arc<dyn HomeNotices>) {
        let _ = self.account.notices.set(notices);
    }

    /// The board learns who reaches DuoWave and the account's last kept answer with nothing asked of the cloud hub:
    /// at the gateway's build, so what stands on the account (the subscription's hearing and voice) does not count
    /// as lost between a start and the first answer.
    pub fn recall_account(&self) {
        self.sync_reach(Utc::now());
    }

    /// DuoWave's provider with a key, asked at a pretend cloud hub's address, in a home with the subscription turned
    /// on: for tests that sign a home in.
    #[cfg(any(test, feature = "testing"))]
    pub fn sign_in_at(&self, url: &str) -> String {
        self.set_subscription(true, None).unwrap();
        self.sign_in_plain(url)
    }

    /// The same in a home that has not turned the subscription on.
    #[cfg(any(test, feature = "testing"))]
    pub fn sign_in_plain(&self, url: &str) -> String {
        let input = super::ProviderInput::from_value(json!({ "preset": "duowave", "key": "dw-test-key-1234" }));
        let id = self.add(&input, None).unwrap().id;
        self.db.with(|c| c.execute("UPDATE llm_providers SET base_url = ?2 WHERE id = ?1", params![id, url])).unwrap();
        self.reload().unwrap();
        id
    }

    /// One question to the cloud hub about the account.
    pub async fn read_account(&self) -> Looked {
        let now = Utc::now();
        let Some((row, settings)) = self.sync_reach(now) else { return Looked::Nobody };
        let base = settings.base_url.as_deref().unwrap_or_default().trim_end_matches('/');
        let url = format!("{base}/account");
        if egress_refusal(&url).is_some() {
            return Looked::Failed;
        }
        let Ok(Some(key)) = bearer_of(&settings).await else { return Looked::Nobody };
        let sent = client()
            .get(&url)
            .bearer_auth(key)
            .header("x-duowave-contract", CONTRACT.to_string())
            .timeout(ASK_TIMEOUT)
            .send()
            .await;
        let now = Utc::now();
        let response = match sent {
            Ok(response) => response,
            Err(error) => {
                tracing::debug!(target: "brain", "the account at DuoWave: {}", describe(&error));
                return Looked::Failed;
            }
        };
        let status = response.status().as_u16();
        if status == 404 {
            // Contract 1: the cloud hub has no account. What an earlier one said is over.
            self.board.set_account(None, now);
            self.keep_answer(&row, None);
            return Looked::Old;
        }
        if !response.status().is_success() {
            tracing::debug!(target: "brain", "the account at DuoWave: HTTP {status}");
            return Looked::Failed;
        }
        let Ok(body) = response.json::<Value>().await else { return Looked::Failed };
        let Some(account) = Account::of(&body, now) else {
            tracing::debug!(target: "brain", "the account at DuoWave: the answer is no account of contract 2");
            return Looked::Failed;
        };
        if !self.board.on() {
            // Turned off while the cloud hub answered: nothing of it is kept.
            return Looked::Nobody;
        }
        self.board.set_account(Some(account.clone()), now);
        if let Some(cell) = self.limit_cell(&row) {
            let freed = cell.account_seen(&account, now);
            if !freed.is_empty() {
                tracing::info!(target: "brain", "DuoWave has budget again for {} use(s)", freed.len());
            }
        }
        self.keep_answer(&row, Some(&account));
        Looked::Fresh
    }

    /// The last answer on the provider's row: written when its shape changed, a pocket crossed a line (a start has to
    /// know a spent budget) or what is kept is an hour old, and taken away with None. The row's `updated_at` stays:
    /// its client is not built anew for it.
    fn keep_answer(&self, row: &ProviderRow, account: Option<&Account>) {
        let kept = row.options.get(ACCOUNT_LAST).and_then(|text| serde_json::from_str::<Account>(text).ok());
        let same = match (&kept, account) {
            (None, None) => true,
            (Some(kept), Some(account)) => {
                shape(kept) == shape(account)
                    && levels(kept, account.at) == levels(account, account.at)
                    && account.at - kept.at < chrono::Duration::seconds(STORED_FRESH)
            }
            _ => false,
        };
        if same {
            return;
        }
        let _mutation = self.lock();
        let written = (|| -> Result<(), ApiError> {
            let Some(stored) = self.stored_row(&row.id)?.filter(|stored| stored.created_at == row.created_at) else {
                return Ok(());
            };
            let mut options = stored.options.clone();
            match account {
                Some(account) => {
                    options.insert(ACCOUNT_LAST.into(), serde_json::to_string(account).map_err(ApiError::internal)?);
                }
                None => options.retain(|name, _| !name.starts_with(ACCOUNT_PREFIX)),
            }
            self.db.with(|c| {
                c.execute(
                    "UPDATE llm_providers SET options = ?3 WHERE id = ?1 AND created_at = ?2",
                    params![row.id, row.created_at, json!(options).to_string()],
                )
            })?;
            self.reload()
        })();
        if let Err(error) = written {
            tracing::warn!(target: "brain", "the account at DuoWave is not kept on its row: {}", error.message);
        }
    }

    /// The account changed, or may have: the event log gets the pockets that crossed a line and a change of the plan
    /// (`budget.state`), the home says what a person has to hear of it (`say_budget`), the person's answers are kept
    /// for the next start, and the panel is told when what it shows differs.
    fn note_account(&self, now: DateTime<Utc>) {
        let account = self.board.account();
        let marks = account.as_ref().map(|account| {
            let clock = account.clock(now);
            Told {
                plan: (account.plan.tier.clone(), account.plan.state),
                levels: account.budget.iter().map(|pocket| (pocket.id.clone(), pocket.level(clock))).collect(),
                closed: Use::ALL.into_iter().filter(|usage| self.held_by_account(*usage, now).is_some()).collect(),
            }
        });
        // The answers as they stand now: one whose date came is let go here.
        let chosen: BTreeMap<Use, Chosen> =
            Use::ALL.into_iter().filter_map(|usage| Some((usage, self.board.chosen(usage, now)?))).collect();
        let shown = self.board.reach().and_then(|reach| self.subscription_of(&reach.provider, now));
        let (before, answered, tell_panel) = {
            let mut watch = self.account.lock();
            let before = watch.told.clone();
            if marks.is_some() {
                watch.told = marks.clone();
            }
            // Without an account (signed out, another key) the answers went with it: no use returned anywhere.
            let answered = match account.is_some() {
                true => watch.chosen.replace(chosen.clone()),
                false => watch.chosen.take(),
            };
            let tell_panel = watch.shown != shown;
            watch.shown = shown;
            (before, answered, tell_panel)
        };
        if let (Some(account), Some(marks)) = (&account, &marks) {
            // An answer that is gone while its use goes out again: the use returned to DuoWave by itself.
            let back: Vec<(Use, Chosen)> = answered
                .unwrap_or_default()
                .into_iter()
                .filter(|(usage, _)| !chosen.contains_key(usage) && self.board.open(*usage, now))
                .collect();
            // The first sight of an account is no change of it: nothing is told of where it stood before.
            let changed = before.as_ref().filter(|before| *before != marks);
            if let Some(before) = changed {
                self.tell_budget(account, before, marks);
            }
            self.say_budget(account, changed, marks, &back, now);
        }
        self.keep_choices();
        if tell_panel {
            self.events.emit(GatewayEvent::BrainChanged {
                change: "account".into(),
                provider_id: self.board.reach().map(|reach| reach.provider),
                actor: None,
            });
        }
    }

    /// `budget.state`, once per pocket that crossed a line and once for a change of the plan.
    fn tell_budget(&self, account: &Account, before: &Told, now: &Told) {
        let plan = account.plan.tier.clone().unwrap_or_default();
        let write = |pocket: Option<&Pocket>, state: &str, text: String| {
            let mut data = json!({ "state": state, "plan": plan, "plan_state": account.plan.state });
            if let Some(pocket) = pocket {
                data["pocket"] = json!(pocket.id);
                data["uses"] = json!(pocket.covers);
                data["share"] = json!(pocket.percent());
                data["resets"] = json!(pocket.resets_at);
            }
            let event = Event::new(course::NONE, kinds::BUDGET_STATE, course::DUOWAVE, How::Told).text(text).data(data);
            self.db.course().write(event);
        };
        if before.plan != now.plan {
            write(None, "plan", format!("plan {plan}"));
        }
        for pocket in &account.budget {
            let (was, is) = (before.levels.get(&pocket.id).copied(), now.levels.get(&pocket.id).copied());
            let state = match (was, is) {
                (was, Some(is)) if was == Some(is) => continue,
                (_, Some(Level::Out)) => "out",
                (_, Some(Level::Last)) => "last",
                (_, Some(Level::Near)) => "near",
                // Bought tokens that appeared are told as they come; any other pocket only when it is full again.
                (None, Some(Level::Fine)) if pocket.id == POCKET_TOPUP => "added",
                (Some(Level::Fine) | None, Some(Level::Fine)) => continue,
                (_, Some(Level::Fine)) => "full",
                (_, None) => continue,
            };
            write(Some(pocket), state, format!("{} {state}", pocket.id));
        }
    }

    /// Why calls of a use do not go out now, when the reason is the account's own: a spent budget, the plan over, a
    /// use the plan lacks. A key the cloud hub refuses is the connection's trouble, and no budget's.
    fn held_by_account(&self, usage: Use, now: DateTime<Utc>) -> Option<Hold> {
        self.board.closed(usage, now).filter(|hold| hold.why != HoldWhy::Revoked)
    }

    /// What the home says of its budgets, once per change (stage 3). A use that goes out again: «Токены докуплены.
    /// Продолжаю.» after a purchase, «Бюджет задач обновился. Агент снова работает через DuoWave.» on the day the
    /// budget is full and the person's own key gives the tasks back. Bought tokens with nothing waiting: «Токены
    /// докуплены.» A budget's last share: «Бюджет задач почти закончился.» The budget's end itself is asked by the
    /// work it stopped and shown on the card: nothing is said of it here. `back`: the answers that are over.
    fn say_budget(
        &self,
        account: &Account,
        before: Option<&Told>,
        now: &Told,
        back: &[(Use, Chosen)],
        at: DateTime<Utc>,
    ) {
        for (usage, chosen) in back {
            let data = json!({
                "use": usage, "pocket": chosen.pocket, "choice": "back", "was": chosen.choice.as_str(),
            });
            let event = Event::new(course::NONE, kinds::BUDGET_CHOICE, course::DUOWAVE, How::Seen)
                .text(format!("{} back", usage.as_str()))
                .data(data);
            self.db.course().write(event);
        }
        let clock = account.clock(at);
        let was = |pocket: &str| before.and_then(|before| before.levels.get(pocket).copied());
        // Bought tokens that came, or came again after the last of them were spent.
        let bought = before.is_some()
            && account
                .pocket(POCKET_TOPUP)
                .is_some_and(|pocket| pocket.room(clock) && matches!(was(POCKET_TOPUP), None | Some(Level::Out)));
        let mut returned: Vec<Use> =
            before.map(|before| before.closed.difference(&now.closed).copied().collect()).unwrap_or_default();
        returned.extend(back.iter().map(|(usage, _)| *usage).filter(|usage| !now.closed.contains(usage)));
        returned.sort();
        returned.dedup();
        let period = |pocket: Option<&Pocket>| {
            pocket
                .and_then(|pocket| pocket.resets_at.or(pocket.expires_at))
                .map(|date| date.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        };
        if let Some(first) = returned.first().copied() {
            let plan_changed = before.is_some_and(|before| before.plan != now.plan);
            let head = match (bought, plan_changed) {
                (true, _) => crate::tr!(services::tokens_are_bought),
                (false, true) => crate::tr!(services::duowave_plan_changed),
                (false, false) => Named::of_use(first).renewed(),
            };
            let own_back = back.iter().any(|(usage, chosen)| *usage == Use::Agent && chosen.choice == Choice::Own);
            let waited = returned.iter().any(|usage| ASKED_USES.contains(usage));
            let tail = match (own_back, waited) {
                (true, _) => Some(crate::tr!(services::agent_back_to_duowave)),
                (false, true) => Some(crate::tr!(services::going_on_now)),
                (false, false) => None,
            };
            let text = tail.map_or(head.clone(), |tail| format!("{head} {tail}"));
            let paying = account.paying(first, at);
            self.say_home(&format!("back:{}:{}", first.as_str(), period(paying)), &text);
            return;
        }
        if bought {
            let idem = format!("added:{}", period(account.pocket(POCKET_TOPUP)));
            self.say_home(&idem, &crate::tr!(services::tokens_are_bought));
            return;
        }
        let Some(before) = before else { return };
        for pocket in &account.budget {
            let (was, is) = (before.levels.get(&pocket.id).copied(), now.levels.get(&pocket.id).copied());
            // One pocket alone pays for what it covers: with bought tokens behind it its end stops nothing.
            let alone = pocket.covers.iter().any(|usage| {
                account.covering(*usage).filter(|other| other.room(clock)).all(|other| other.id == pocket.id)
            });
            if !alone || was.is_none() {
                continue;
            }
            let named = Named::of_pocket(&pocket.id);
            match (was, is) {
                (Some(was), Some(Level::Last)) if was < Level::Last => {
                    self.say_home(&format!("last:{}:{}", pocket.id, period(Some(pocket))), &named.almost());
                }
                // The conversation's budget with no key of the person's own behind it: its end leaves the home
                // silent, so the first warning is said too.
                (Some(Level::Fine), Some(Level::Near)) if named == Named::Plan && self.own_key().is_none() => {
                    let idem = format!("near:{}:{}", pocket.id, period(Some(pocket)));
                    self.say_home(&idem, &crate::tr!(services::duowave_budget_low));
                }
                _ => {}
            }
        }
    }

    /// A line of the budget for the people of the home.
    fn say_home(&self, idem: &str, text: &str) {
        match self.account.notices.get() {
            Some(notices) => notices.tell_home(NOTICE_KEY, idem, text),
            None => tracing::debug!(target: "brain", "the budget's line has nobody to say it: {text}"),
        }
    }

    /// Whose key takes a use over when the person says so (stage 3): «Запасная», when it is on a provider that is
    /// not DuoWave's. None — no key of the person's own is connected.
    pub(super) fn own_key(&self) -> Option<OwnKeyView> {
        let (rows, choice) = self.snapshot();
        let pick = choice.backup?;
        match rows.iter().find(|row| row.id == pick.provider) {
            Some(row) if row.preset == DUOWAVE_PRESET => None,
            Some(row) => Some(OwnKeyView { provider: row.id.clone(), title: row.title.clone(), model: pick.model }),
            None => self.env_key(&pick),
        }
    }

    /// What holds a use of the account now, as a work asks about it: the words, the question with its answers named,
    /// and what the person can answer. None — nothing of the account's holds it, or their own key has it already.
    pub fn account_ask(&self, usage: Use) -> Option<AccountAsk> {
        let now = Utc::now();
        if self.board.own_key(usage, now) {
            return None;
        }
        let hold = self.held_by_account(usage, now)?;
        let account = self.board.account();
        let offered = |name: &'static str| {
            account.as_ref().is_some_and(|account| account.links.of(name).is_some()).then_some(name)
        };
        let page = match hold.why {
            HoldWhy::Budget => offered("topup"),
            _ => offered("plans"),
        };
        // Only the agent's tasks go on with a key of the person's own.
        let own = (usage == Use::Agent).then(|| self.own_key()).flatten().map(|own| own.title);
        let waits = hold.why != HoldWhy::Absent;
        let words = hold_words_now(&hold);
        let asks = match (hold.why, &own) {
            (HoldWhy::Budget, Some(key)) => crate::tr!(services::budget_q_key, key = key),
            (HoldWhy::Budget, None) => crate::tr!(services::budget_q),
            (HoldWhy::Absent, Some(key)) => crate::tr!(services::plan_lacks_q_key, key = key),
            (HoldWhy::Absent, None) => crate::tr!(services::plan_lacks_q),
            (_, Some(key)) => crate::tr!(services::plan_over_q_key, key = key),
            (_, None) => crate::tr!(services::plan_over_q),
        };
        Some(AccountAsk {
            question: format!("{words} {asks}"),
            words,
            why: hold.why,
            page,
            own,
            waits,
            until: hold.until,
        })
    }

    /// A person's answer at a budget's end (stage 3): their own key takes the use over, or it waits. Kept for the
    /// next start and written as `budget.choice`. Their own key is «Запасная»: with none connected the answer is
    /// refused in words, and the screen leads to choosing one. The answer holds until the budget has room again.
    pub fn account_choose(&self, usage: Use, choice: Choice, by: Option<&Actor>) -> Result<Chosen, ApiError> {
        let now = Utc::now();
        let asked = ASKED_USES.contains(&usage) && (choice == Choice::Wait || usage == Use::Agent);
        let hold = self.held_by_account(usage, now).filter(|_| asked);
        let Some(hold) = hold else {
            return Err(ApiError::conflict(crate::tr!(services::budget_asks_nothing)));
        };
        let own = match choice {
            Choice::Own => Some(self.own_key().ok_or_else(|| ApiError::conflict(crate::tr!(services::no_own_key)))?),
            Choice::Wait => None,
        };
        let chosen = self.board.choose(usage, choice, now);
        let who = match by {
            Some(actor) if actor.kind == PrincipalKind::User => course::person(&actor.id),
            _ => course::HOUSEHOLD.to_string(),
        };
        let mut data = json!({
            "use": usage, "pocket": chosen.pocket, "choice": choice.as_str(), "until": chosen.until, "why": hold.why,
        });
        if let Some(own) = &own {
            data["key"] = json!(own.title);
        }
        let event = Event::new(course::NONE, kinds::BUDGET_CHOICE, who, How::Said)
            .text(format!("{} {}", usage.as_str(), choice.as_str()))
            .data(data);
        self.db.course().write(event);
        self.note_account(now);
        Ok(chosen)
    }

    /// The tasks' budget holds them and nobody answered yet: the words for the home's status row.
    pub fn tasks_held(&self) -> Option<String> {
        let hold = self.board.asks(Use::Agent, Utc::now())?;
        // A plan that never held the tasks is no news of the home's state.
        (hold.why != HoldWhy::Absent).then(|| hold_words_now(&hold))
    }

    /// What the home answers to «на своём ключе»: «Задачи будет оплачивать ваш ключ OpenRouter.»
    pub fn own_key_words(&self) -> Option<String> {
        self.own_key().map(|own| crate::tr!(services::tasks_on_your_key, key = own.title))
    }

    /// The person's answers at a budget's end, kept for the next start when they changed.
    fn keep_choices(&self) {
        let choices: BTreeMap<Use, Chosen> = self.board.choices();
        let kept = self.settings.get(&DUOWAVE_CHOICES, None).unwrap_or_default();
        if choices == kept {
            return;
        }
        let written = match choices.is_empty() {
            true => self.settings.forget(&DUOWAVE_CHOICES),
            false => self.settings.set(&DUOWAVE_CHOICES, &choices, None),
        };
        if let Err(error) = written {
            tracing::warn!(target: "brain", "the answers at a budget's end are not kept: {}", error.message);
        }
    }

    /// When the cloud hub is asked next, by the contract's rules.
    fn next_look(&self, looked: Looked, now: DateTime<Utc>) -> DateTime<Utc> {
        let seconds = chrono::Duration::seconds;
        let mut watch = self.account.lock();
        watch.asked_at = Some(now);
        match looked {
            Looked::Failed => watch.failures = watch.failures.saturating_add(1),
            _ => watch.failures = 0,
        }
        let account = self.board.account();
        // A link was followed: every few seconds until the account's shape changes, ten minutes at most.
        if let Some(followed) = &watch.followed {
            let changed = account.as_ref().map(shape) != followed.from;
            if followed.until <= now || (looked == Looked::Fresh && changed) {
                watch.followed = None;
            }
        }
        let next = if watch.followed.is_some() {
            now + seconds(FOLLOWED_EVERY)
        } else if looked == Looked::Failed {
            let again = AGAIN_FIRST.saturating_mul(1 << watch.failures.saturating_sub(1).min(6));
            now + seconds(again.min(HOURLY))
        } else {
            // The nearest date of the account, on this computer's clock: a pocket full again, bought tokens gone, the
            // plan's end, a use held until its date.
            let skew = account.as_ref().map(|account| account.now - account.at).unwrap_or_else(chrono::Duration::zero);
            let mut dates: Vec<DateTime<Utc>> = Vec::new();
            if let Some(account) = &account {
                dates.extend(account.plan.ends_at);
                for pocket in &account.budget {
                    dates.extend(pocket.resets_at);
                    dates.extend(pocket.expires_at);
                    dates.extend(pocket.day.as_ref().and_then(|day| day.resets_at));
                }
            }
            for usage in Use::ALL {
                dates.extend(self.board.hold(usage, now).and_then(|hold| hold.until));
            }
            let nearest =
                dates.into_iter().map(|date| date - skew + seconds(AFTER_DATE)).filter(|date| *date > now).min();
            nearest.map_or(now + seconds(HOURLY), |date| date.min(now + seconds(HOURLY)))
        };
        watch.next_at = Some(next);
        next
    }

    /// Somebody wants the account now (a refusal, a sign-in, a look, a link): the next question is due, though never
    /// sooner than a few seconds after the last one.
    fn hurry(&self, now: DateTime<Utc>) {
        let mut watch = self.account.lock();
        let soonest = watch.asked_at.map_or(now, |asked| asked + chrono::Duration::seconds(SOONEST));
        watch.next_at = Some(watch.next_at.map_or(soonest, |next| next.min(soonest.max(now))));
    }

    /// A person looks at the account in the panel: it is asked again when the last answer is a minute old.
    pub(super) fn account_looked(&self, now: DateTime<Utc>) {
        if self.board.reach().is_none() {
            return;
        }
        let stale = {
            let watch = self.account.lock();
            watch.asked_at.is_none_or(|asked| now - asked >= chrono::Duration::seconds(LOOKED_EVERY))
        };
        if stale {
            self.board.ask();
        }
    }

    /// A provider's key came, changed or went: when it is the one that reaches DuoWave, or nobody does yet, what the
    /// board held was another key's, and the account is asked anew.
    pub(super) fn account_key_changed(&self, provider: &str) {
        if self.board.reach().is_none_or(|reach| reach.provider == provider) {
            self.board.set_reach(None);
            self.board.ask();
        }
    }

    /// The account of the provider that reaches DuoWave: None for any other provider, or before the cloud hub of
    /// contract 2 answered.
    pub(super) fn account_of(&self, provider: &str) -> Option<Account> {
        self.board.reach().filter(|reach| reach.provider == provider)?;
        self.board.account()
    }

    /// The account for the card of the provider that reaches DuoWave: None for any other provider, or before the
    /// cloud hub of contract 2 answered.
    pub(super) fn subscription_of(&self, provider: &str, now: DateTime<Utc>) -> Option<SubscriptionView> {
        let account = self.account_of(provider)?;
        let clock = account.clock(now);
        let mut services = Vec::new();
        for (name, held) in [
            ("thinking", account.services.thinking),
            ("hearing", account.services.hearing.is_some()),
            ("voice", account.services.voice.is_some()),
            ("machine", account.services.machine.is_some()),
        ] {
            if held {
                services.push(name);
            }
        }
        let uses = Use::ALL
            .into_iter()
            .map(|usage| {
                let hold = self.board.hold(usage, now);
                let paying = account.paying(usage, now);
                // The words of what holds it, for the card's banner: a spent budget with its date, the plan over, a
                // use the plan lacks.
                let held = self.held_by_account(usage, now);
                UseView {
                    usage,
                    state: self.board.state(usage, now),
                    pocket: hold
                        .as_ref()
                        .and_then(|hold| hold.pocket.clone())
                        .or_else(|| paying.map(|pocket| pocket.id.clone())),
                    until: hold
                        .as_ref()
                        .and_then(|hold| hold.until.filter(|_| hold.why == HoldWhy::Budget))
                        .or_else(|| paying.and_then(|pocket| pocket.back_at(clock))),
                    asks: ASKED_USES.contains(&usage) && self.board.asks(usage, now).is_some(),
                    words: held.as_ref().map(hold_words_now),
                }
            })
            .collect();
        Some(SubscriptionView {
            plan: PlanView {
                tier: account.plan.tier.clone(),
                title: account.plan.title.clone(),
                state: account.plan.state,
                renews: account.plan.renews,
                ends_at: account.plan.ends_at,
            },
            services,
            pockets: account.budget.iter().map(|pocket| pocket_view(pocket, clock)).collect(),
            uses,
            links: LINKS.into_iter().filter(|name| account.links.of(name).is_some()).collect(),
            own: self.own_key(),
        })
    }

    /// A page of the cabinet for the person's browser: the link the account gave (taken only by the contract's rule
    /// 9), with the way back to the panel and the panel's language added. From now the account is asked every few
    /// seconds, ten minutes at most, so what the person does there shows here.
    ///
    /// A page that sells (`topup`, `plans`) opened while a use is held is the person's answer to its question: buy.
    /// Written as `budget.choice` `topup`, by the use named, else by the first one held.
    pub fn account_link(
        &self,
        name: &str,
        back: Option<&str>,
        lang: Option<&str>,
        usage: Option<Use>,
        by: Option<&Actor>,
    ) -> Result<String, ApiError> {
        let now = Utc::now();
        let account = self.board.account().ok_or_else(|| ApiError::not_found(crate::tr!(services::no_such_page)))?;
        let link = account.links.of(name).ok_or_else(|| ApiError::not_found(crate::tr!(services::no_such_page)))?;
        let mut url = url::Url::parse(link).map_err(|_| ApiError::not_found(crate::tr!(services::no_such_page)))?;
        let added = [("return_url", back.and_then(return_url)), ("lang", lang.and_then(language))];
        for (name, value) in added {
            if let Some(value) = value {
                url.query_pairs_mut().append_pair(name, &value);
            }
        }
        {
            let mut watch = self.account.lock();
            watch.followed =
                Some(Followed { until: now + chrono::Duration::seconds(FOLLOWED_FOR), from: Some(shape(&account)) });
        }
        self.board.ask();
        if matches!(name, "topup" | "plans") {
            let held = [Use::Agent, Use::Machine, Use::Talk, Use::Hearing, Use::Voice]
                .into_iter()
                .filter(|held| usage.is_none_or(|usage| usage == *held))
                .find_map(|held| Some((held, self.held_by_account(held, now)?)));
            if let Some((usage, hold)) = held {
                let who = match by {
                    Some(actor) if actor.kind == PrincipalKind::User => course::person(&actor.id),
                    _ => course::HOUSEHOLD.to_string(),
                };
                let data = json!({
                    "use": usage, "pocket": hold.pocket, "choice": "topup", "page": name, "why": hold.why,
                });
                let event = Event::new(course::NONE, kinds::BUDGET_CHOICE, who, How::Said)
                    .text(format!("{} topup", usage.as_str()))
                    .data(data);
                self.db.course().write(event);
            }
        }
        Ok(url.to_string())
    }
}

/// The works a spent budget holds ask and answer through the account (talk/account.rs).
impl crate::talk::account::AccountDesk for BrainService {
    fn asks(&self, usage: Use) -> Option<AccountAsk> {
        self.account_ask(usage)
    }

    fn choose(&self, usage: Use, choice: Choice, who: Option<&str>) -> Result<String, String> {
        let by = who.map(|id| Actor { kind: PrincipalKind::User, id: id.to_string(), name: String::new() });
        self.account_choose(usage, choice, by.as_ref()).map_err(|error| error.message)?;
        Ok(self.own_key_words().filter(|_| choice == Choice::Own).unwrap_or_default())
    }
}

/// Keeps the account for as long as «Мозг» lives: asked at the start, every hour, when a date of the account comes,
/// after a refusal by budget or by plan, after a sign-in, while a person looks at it (once a minute at most) and
/// every few seconds after a link of the cabinet was followed.
pub async fn keep_account(brain: Weak<BrainService>) {
    let Some(board) = brain.upgrade().map(|brain| brain.board()) else { return };
    let mut changes = board.changes();
    loop {
        let wait = {
            let Some(brain) = brain.upgrade() else { return };
            let now = Utc::now();
            let due = brain.account.lock().next_at.is_none_or(|next| next <= now);
            let next = match due {
                true => {
                    let looked = brain.read_account().await;
                    brain.next_look(looked, Utc::now())
                }
                false => brain.account.lock().next_at.unwrap_or(now),
            };
            brain.note_account(Utc::now());
            (next - Utc::now()).to_std().unwrap_or(Duration::ZERO)
        };
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = board.wanted() => {
                let Some(brain) = brain.upgrade() else { return };
                brain.hurry(Utc::now());
            }
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Env};
    use crate::core::events::EventBus;
    use crate::secrets::SecretsService;
    use crate::settings::SettingsService;
    use crate::storage::Db;
    use axum::extract::State as AxumState;
    use axum::http::HeaderMap as Headers;
    use axum::response::IntoResponse;
    use std::sync::Arc;

    /// A cloud hub's account: what it answers now, and what it was asked with.
    #[derive(Clone, Default)]
    struct Hub {
        /// None — a cloud hub of contract 1 (404).
        answer: Arc<Mutex<Option<Value>>>,
        asked: Arc<Mutex<Vec<Headers>>>,
    }

    impl Hub {
        fn say(&self, answer: Option<Value>) {
            *self.answer.lock().unwrap() = answer;
        }
    }

    async fn account(AxumState(hub): AxumState<Hub>, headers: Headers) -> axum::response::Response {
        hub.asked.lock().unwrap().push(headers);
        match hub.answer.lock().unwrap().clone() {
            Some(answer) => axum::Json(answer).into_response(),
            None => axum::http::StatusCode::NOT_FOUND.into_response(),
        }
    }

    async fn hub() -> (Hub, String) {
        let hub = Hub::default();
        let app = axum::Router::new().route("/v1/account", axum::routing::get(account)).with_state(hub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (hub, url)
    }

    struct Home {
        db: Arc<Db>,
        settings: Arc<SettingsService>,
        secrets: Arc<SecretsService>,
        events: EventBus,
    }

    impl Home {
        fn new() -> Home {
            let db = Arc::new(Db::memory());
            let events = EventBus::new();
            let secrets = Arc::new(SecretsService::new(db.clone(), None).unwrap());
            let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
            Home { db, settings, secrets, events }
        }

        /// «Мозг» as a start of the gateway makes it.
        fn brain(&self) -> BrainService {
            let pairs = vec![("DIALOG_PROVIDER", "none"), ("LLM_MAX_TOKENS", "300"), ("LLM_TIMEOUT_MS", "2000")];
            let config = Config::for_tests(&Env::from_pairs(pairs)).dialog;
            let (db, settings) = (self.db.clone(), self.settings.clone());
            BrainService::new(config, db, settings, self.secrets.clone(), self.events.clone()).unwrap()
        }
    }

    /// DuoWave's provider with a key, asked at the pretend cloud hub's address.
    fn signed_in(brain: &BrainService, url: &str) -> String {
        brain.sign_in_at(url)
    }

    /// The contract's own example (section 3), with the budget of tasks spent to `agent_used`.
    fn example(agent_used: u64) -> Value {
        json!({
            "contract": 2,
            "now": Utc::now().to_rfc3339(),
            "plan": {
                "tier": "plus_agent", "title": "Плюс с агентом", "state": "active", "renews": true,
                "period": { "started_at": "2026-12-24T09:00:00.000Z", "ends_at": "2027-01-24T09:00:00.000Z" }
            },
            "services": {
                "thinking": { "included": true },
                "hearing": { "included": true, "model": "duowave-hearing", "max_upload_bytes": 26214400 },
                "voice": { "included": true, "model": "duowave-voice", "max_input_chars": 2000, "formats": ["opus"] },
                "machine": { "included": true, "boxes": { "hermes": [3] } }
            },
            "budget": [
                { "id": "plan", "covers": ["talk", "hearing", "voice"], "used": 2140000, "limit": 6000000,
                  "resets_at": "2027-01-24T09:00:00.000Z" },
                { "id": "agent", "covers": ["agent"], "used": agent_used, "limit": 12000000,
                  "resets_at": "2027-01-24T09:00:00.000Z" },
                { "id": "machine", "covers": ["machine"], "used": 310000, "limit": 1500000,
                  "resets_at": "2027-01-24T09:00:00.000Z" }
            ],
            "links": {
                "plans": "https://my.duowave.app/plans",
                "topup": "https://my.duowave.app/topup",
                "manage": "https://evil.example/billing"
            }
        })
    }

    #[tokio::test]
    async fn the_account_is_asked_kept_for_a_restart_and_shown_as_shares() {
        let (hub, url) = hub().await;
        hub.say(Some(example(11_260_000)));
        let home = Home::new();
        let brain = home.brain();
        assert_eq!(brain.read_account().await, Looked::Nobody, "nobody signed in: nothing is asked");
        assert!(hub.asked.lock().unwrap().is_empty());

        let id = signed_in(&brain, &url);
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let asked = hub.asked.lock().unwrap().clone();
        let header = |name: &str| asked[0].get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
        assert_eq!(header("authorization").as_deref(), Some("Bearer dw-test-key-1234"));
        assert_eq!(header("x-duowave-contract").as_deref(), Some("2"));

        // The board the floors share has who reaches DuoWave and what the plan holds.
        let board = brain.board();
        let reach = board.reach().expect("somebody reaches DuoWave");
        assert_eq!((reach.provider.as_str(), reach.base_url.as_str()), (id.as_str(), url.as_str()));
        assert_eq!(reach.key_id, key_of(&id));
        assert_eq!(board.speech(Use::Voice).map(|(_, voice)| voice.model).as_deref(), Some("duowave-voice"));

        // The card: shares, levels and dates, the pages by their names. Never a number of tokens, never an address.
        let view = serde_json::to_value(brain.view()).unwrap();
        let card = &view["providers"][0];
        let subscription = &card["subscription"];
        assert_eq!(subscription["plan"]["tier"], "plus_agent");
        assert_eq!(subscription["plan"]["title"], "Плюс с агентом");
        assert_eq!(subscription["services"], json!(["thinking", "hearing", "voice", "machine"]));
        assert_eq!(
            subscription["pockets"][0],
            json!({
                "id": "plan", "covers": ["talk", "hearing", "voice"], "percent": 35, "level": "fine",
                "resetsAt": "2027-01-24T09:00:00Z"
            })
        );
        assert_eq!(subscription["pockets"][1]["percent"], 93);
        assert_eq!(subscription["pockets"][1]["level"], "near");
        // A page outside DuoWave's own domains is no page (the contract's rule 9).
        assert_eq!(subscription["links"], json!(["plans", "topup"]));
        let agent = subscription["uses"].as_array().unwrap().iter().find(|usage| usage["use"] == "agent").unwrap();
        assert_eq!(agent, &json!({ "use": "agent", "state": "near", "pocket": "agent" }));
        let text = subscription.to_string();
        assert!(!text.contains("11260000") && !text.contains("12000000") && !text.contains("my.duowave.app"));
        assert!(card["options"].as_object().unwrap().keys().all(|name| !name.starts_with(ACCOUNT_PREFIX)));

        // A restart knows the account before the cloud hub answers.
        let again = home.brain();
        assert!(again.board().account().is_none());
        again.sync_reach(Utc::now()).expect("the provider is still signed in");
        let kept = again.board().account().expect("the last answer came back from the row");
        assert_eq!(kept.plan.tier.as_deref(), Some("plus_agent"));
        assert!(again.board().speech(Use::Hearing).is_some());

        // The same answer again is not written again; the key going takes the account with it.
        let stored = |brain: &BrainService| brain.stored_row(&id).unwrap().unwrap().options.get(ACCOUNT_LAST).cloned();
        let before = stored(&brain);
        assert_eq!(brain.read_account().await, Looked::Fresh);
        assert_eq!(stored(&brain), before);
        brain.remove(&id, None).unwrap();
        assert_eq!(brain.read_account().await, Looked::Nobody);
        assert!(brain.board().account().is_none() && brain.board().reach().is_none());
    }

    /// The subscription is a hidden option, off in every home until a developer turns it on. A home signed in with
    /// DuoWave asks the cloud hub nothing of an account, shows none and has no question about a budget, whatever the
    /// cloud hub would say. Turned on while the gateway runs, the account is there at once.
    #[tokio::test]
    async fn a_home_without_the_subscription_asks_and_shows_nothing_of_an_account() {
        let (hub, url) = hub().await;
        hub.say(Some(spent()));
        let home = Home::new();
        let brain = Arc::new(home.brain());
        let id = brain.sign_in_plain(&url);
        with_own_key(&brain);
        let board = brain.board();
        assert!(!board.on(), "nobody turned it on");
        let keeper = tokio::spawn(keep_account(Arc::downgrade(&brain)));
        brain.recall_account();
        brain.account_looked(Utc::now());
        board.ask();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(brain.read_account().await, Looked::Nobody);
        assert!(hub.asked.lock().unwrap().is_empty(), "no account request is sent");
        assert!(board.reach().is_none() && board.account().is_none());

        let view = serde_json::to_value(brain.view()).unwrap();
        assert!(view.get("subscriptionOn").is_none());
        let cards = view["providers"].as_array().unwrap();
        let card = cards.iter().find(|card| card["id"] == json!(id)).expect("DuoWave's provider");
        assert!(card.get("subscription").is_none() && card.get("useLimits").is_none(), "{card}");
        assert!(Use::ALL.into_iter().all(|usage| brain.account_ask(usage).is_none()) && brain.tasks_held().is_none());
        assert_eq!(brain.account_choose(Use::Agent, Choice::Wait, None).unwrap_err().status.as_u16(), 409);
        assert_eq!(brain.account_link("topup", None, None, None, None).unwrap_err().status.as_u16(), 404);
        assert!(brain.stored_row(&id).unwrap().unwrap().options.keys().all(|name| !name.starts_with(ACCOUNT_PREFIX)));
        assert!(home.settings.get(&DUOWAVE_CHOICES, None).is_none());

        brain.set_subscription(true, None).unwrap();
        for _ in 0..500 {
            if board.account().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(brain.account_ask(Use::Agent).is_some(), "the account was asked at once");
        assert_eq!(serde_json::to_value(brain.view()).unwrap()["subscriptionOn"], true);
        keeper.abort();
    }

    /// Turned off again, the account leaves nothing behind: its last answer on the provider's row, the person's answers,
    /// what the card showed. Nothing is said of it, the sign-in stays and thinks on, and a restart keeps it off.
    #[tokio::test]
    async fn the_subscription_turned_off_leaves_nothing_of_the_account_behind() {
        use crate::dialog::BrainSource;
        let (hub, url) = hub().await;
        hub.say(Some(spent()));
        let home = Home::new();
        let brain = home.brain();
        let said = Arc::new(Said::default());
        let notices: Arc<dyn HomeNotices> = said.clone();
        brain.set_home_notices(notices);
        let id = signed_in(&brain, &url);
        with_own_key(&brain);
        assert_eq!(brain.read_account().await, Looked::Fresh);
        brain.note_account(Utc::now());
        brain.account_choose(Use::Agent, Choice::Own, None).unwrap();
        let kept = |brain: &BrainService| {
            let options = brain.stored_row(&id).unwrap().unwrap().options;
            options.keys().any(|name| name.starts_with(ACCOUNT_PREFIX))
        };
        assert!(kept(&brain) && home.settings.get(&DUOWAVE_CHOICES, None).is_some());
        said.take();

        brain.set_subscription(false, None).unwrap();
        brain.note_account(Utc::now());
        assert!(!kept(&brain) && home.settings.get(&DUOWAVE_CHOICES, None).is_none());
        assert!(said.take().is_empty(), "no budget is said to be back");
        let asked = hub.asked.lock().unwrap().len();
        assert_eq!(brain.read_account().await, Looked::Nobody);
        assert_eq!(hub.asked.lock().unwrap().len(), asked);
        let view = serde_json::to_value(brain.view()).unwrap();
        assert!(view.get("subscriptionOn").is_none() && view["providers"][0].get("subscription").is_none());
        assert!(brain.slot_of_as(&id, "duowave-fast", Use::Agent).is_some(), "the sign-in stays, and thinks on");
        assert!(!home.brain().board().on(), "a restart keeps it off");

        // On again: the account and its question are there anew, with none of the old answers.
        brain.set_subscription(true, None).unwrap();
        assert!(home.brain().board().on());
        assert_eq!(brain.read_account().await, Looked::Fresh);
        assert!(brain.account_ask(Use::Agent).is_some());
    }

    /// One call of a model through the provider's own client, marked as the router marks it. What it cost by the cloud
    /// hub's count, or the refusal's words.
    async fn call(
        brain: &BrainService,
        provider: &str,
        model: &str,
        usage: Use,
        seat: &'static str,
    ) -> Result<Option<u64>, String> {
        use crate::dialog::llm::{CallMark, LlmEvent, LlmMessage, LlmRequest};
        use crate::dialog::BrainSource;
        use futures::StreamExt;
        // A provider whose plan is over gives no model of its own: the caller takes what else the home has.
        let Some(slot) = brain.slot_of_as(provider, model, usage) else {
            return Err("the provider gives no model now".into());
        };
        let request = LlmRequest {
            system: "Answer with one word.".into(),
            messages: vec![LlmMessage::User("Say yes.".into())],
            model: Some(slot.model.clone()),
            mark: Some(CallMark { usage, seat, work: Some("stand-check-1".into()) }),
            ..LlmRequest::default()
        };
        let mut stream = slot.client.stream(request, tokio_util::sync::CancellationToken::new());
        let mut charged = None;
        while let Some(event) = stream.next().await {
            match event {
                Ok(LlmEvent::Turn(turn)) => charged = turn.usage.and_then(|usage| usage.charged),
                Ok(_) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(charged)
    }

    /// Against a stand of the cloud hub on this computer (the pretend one of `scripts/dev/cloud-hub.mjs`, or the cloud
    /// side's own): the account, a page of the cabinet, a call of the conversation and of a work, and the pocket each
    /// names. Not run with the other tests. It needs the stand, a file with a key of that stand, and a process started
    /// with the stand's address:
    ///
    /// ```text
    /// node scripts/dev/cloud-hub.mjs &
    /// DUOWAVE_DEV_CLOUD=http://127.0.0.1:3136 DUOWAVE_DEV_CABINET=http://127.0.0.1:3136 \
    ///   DUOWAVE_STAND_KEY_FILE=<a file with dw-anything> \
    ///   cargo test -p duowave-brain --lib a_stand_of_the_cloud_hub -- --ignored --nocapture
    /// ```
    ///
    /// What it prints never holds the key.
    #[tokio::test]
    #[ignore = "needs a stand of the cloud hub on this computer"]
    async fn a_stand_of_the_cloud_hub_answers_as_the_contract_says() {
        let stand = crate::core::account::dev_cloud().expect("DUOWAVE_DEV_CLOUD names the stand");
        let file = std::env::var("DUOWAVE_STAND_KEY_FILE").expect("DUOWAVE_STAND_KEY_FILE names a file with a key");
        let key = std::fs::read_to_string(file).expect("the key's file is read");
        let home = Home::new();
        let brain = home.brain();
        brain.set_subscription(true, None).unwrap();
        let input = super::super::ProviderInput::from_value(json!({ "preset": "duowave", "key": key.trim() }));
        let id = brain.add(&input, None).unwrap().id;

        // The preset's own address is asked: the stand stands in its place.
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let reach = brain.board().reach().expect("the provider reaches DuoWave");
        assert!(reach.base_url.starts_with(&stand.api), "{}", reach.base_url);
        let account = brain.board().account().expect("the stand speaks contract 2");
        let shares = |account: &Account| -> Vec<(String, u64, u64)> {
            account.budget.iter().map(|pocket| (pocket.id.clone(), pocket.used, pocket.limit)).collect()
        };
        println!("plan: {:?} {:?}, renews {}", account.plan.tier, account.plan.state, account.plan.renews);
        println!("pockets: {:?}", shares(&account));
        let view = serde_json::to_value(brain.view()).unwrap();
        let card = &view["providers"][0];
        println!("the card's access: {}", card["access"]);
        println!("the card's subscription: {}", card["subscription"]);
        assert_eq!(card["subscription"]["plan"]["state"], json!(account.plan.state));

        // A page of the cabinet with the way back and the language.
        for name in LINKS {
            let Some(page) = account.links.of(name) else { continue };
            let url = brain
                .account_link(name, Some("http://127.0.0.1:7780/#/settings/model"), Some("ru"), None, None)
                .unwrap();
            println!("page {name}: {url}");
            assert!(page.starts_with(&stand.cabinet) && url.starts_with(page), "{url}");
            assert!(url.contains("return_url=http%3A%2F%2F127.0.0.1%3A7780") && url.contains("lang=ru"), "{url}");
        }

        // The models, and a call of each use: what it cost, and the pocket that paid it.
        let models = brain.models(&id).await.expect("the stand names its models");
        println!("models: {models:?}");
        let model = models.first().expect("at least one model").clone();
        for (usage, seat) in [(Use::Talk, "fast"), (Use::Agent, "agent")] {
            let before = brain.board().account().map(|account| shares(&account)).unwrap_or_default();
            let answered = call(&brain, &id, &model, usage, seat).await;
            let after = brain.board().account().map(|account| shares(&account)).unwrap_or_default();
            let moved: Vec<_> = after.iter().filter(|pocket| !before.contains(pocket)).collect();
            println!(
                "{usage:?}: {answered:?}, pockets that moved: {moved:?}, state {:?}",
                brain.board().state(usage, Utc::now())
            );
            if account.room(usage, Utc::now()) == Some(true) {
                assert!(answered.is_ok(), "a use with budget is served: {answered:?}");
            }
        }

        // The account asked again: what the calls cost is counted off the pockets that cover them, never given back.
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let after = brain.board().account().expect("the stand still answers");
        println!("pockets after the calls: {:?}", shares(&after));
        for pocket in &account.budget {
            let now = after.pocket(&pocket.id).map(|pocket| pocket.used).unwrap_or_default();
            assert!(now >= pocket.used, "{}: {} before, {now} after", pocket.id, pocket.used);
        }
    }

    /// The sign-in told «Пробная неделя»; since then the person took a plan, let it end, and bought tokens. The card's
    /// line follows the account each time, without a new sign-in.
    #[tokio::test]
    async fn the_cards_line_follows_the_account_without_signing_in_again() {
        let (hub, url) = hub().await;
        let home = Home::new();
        let brain = home.brain();
        let id = signed_in(&brain, &url);
        let told = json!({ "access.active": "true", "access.tier": "trial", "access.plan": "Пробная неделя" });
        brain
            .db
            .with(|c| c.execute("UPDATE llm_providers SET options = ?2 WHERE id = ?1", params![id, told.to_string()]))
            .unwrap();
        brain.reload().unwrap();
        let access =
            |brain: &BrainService| serde_json::to_value(brain.view()).unwrap()["providers"][0]["access"].clone();
        assert_eq!(access(&brain), json!({ "active": true, "tier": "trial", "plan": "Пробная неделя" }));

        hub.say(Some(example(0)));
        assert_eq!(brain.read_account().await, Looked::Fresh);
        assert_eq!(
            access(&brain),
            json!({ "active": true, "tier": "plus_agent", "plan": "Плюс с агентом", "endsAt": "2027-01-24T09:00:00Z" })
        );

        // The plan is over and nothing is bought: no access, and the card says why.
        let mut over = example(0);
        over["plan"]["state"] = json!("ended");
        over["budget"] = json!([]);
        over["services"] = json!({});
        hub.say(Some(over.clone()));
        assert_eq!(brain.read_account().await, Looked::Fresh);
        assert_eq!(access(&brain)["active"], false);
        assert_eq!(access(&brain)["problem"], "ended");

        // Bought tokens pay the conversation without a plan: the access is there again.
        over["budget"] = json!([{ "id": "topup", "covers": ["talk", "agent"], "used": 0, "limit": 8000000 }]);
        hub.say(Some(over));
        assert_eq!(brain.read_account().await, Looked::Fresh);
        assert_eq!(access(&brain)["active"], true);
        assert!(access(&brain).get("problem").is_none());
    }

    #[tokio::test]
    async fn a_cloud_hub_of_contract_1_has_no_account_and_nothing_changes() {
        let (hub, url) = hub().await;
        let home = Home::new();
        let brain = home.brain();
        let id = signed_in(&brain, &url);
        hub.say(Some(example(0)));
        assert_eq!(brain.read_account().await, Looked::Fresh);
        // The cloud hub went back to contract 1: what it said before is over, on the board and on the row.
        hub.say(None);
        assert_eq!(brain.read_account().await, Looked::Old);
        assert!(brain.board().account().is_none());
        assert!(brain.stored_row(&id).unwrap().unwrap().options.keys().all(|name| !name.starts_with(ACCOUNT_PREFIX)));
        let view = serde_json::to_value(brain.view()).unwrap();
        assert!(view["providers"][0].get("subscription").is_none());
        // An answer that is no account is no account either, and the next question comes sooner than in an hour.
        hub.say(Some(json!({ "ok": true })));
        assert_eq!(brain.read_account().await, Looked::Failed);
        let now = Utc::now();
        let next = brain.next_look(Looked::Failed, now);
        assert_eq!(next, now + chrono::Duration::seconds(AGAIN_FIRST));
        assert_eq!(brain.next_look(Looked::Failed, now), now + chrono::Duration::seconds(2 * AGAIN_FIRST));
        assert_eq!(brain.next_look(Looked::Old, now), now + chrono::Duration::seconds(HOURLY));
    }

    #[tokio::test]
    async fn a_page_of_the_cabinet_takes_the_way_back_and_the_account_is_asked_often_until_it_changes() {
        let (hub, url) = hub().await;
        hub.say(Some(example(12_000_000)));
        let home = Home::new();
        let brain = home.brain();
        signed_in(&brain, &url);
        assert!(brain.account_link("topup", None, None, None, None).is_err(), "no account yet: no page");
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let now = Utc::now();
        // By itself: once an hour, or when the nearest date of the account comes.
        assert_eq!(brain.next_look(Looked::Fresh, now), now + chrono::Duration::seconds(HOURLY));

        let page =
            brain.account_link("topup", Some("http://localhost:7780/#/thinking"), Some("ru"), None, None).unwrap();
        assert_eq!(
            page,
            "https://my.duowave.app/topup?return_url=http%3A%2F%2Flocalhost%3A7780%2F%23%2Fthinking&lang=ru"
        );
        // A way back that is no place of the panel's is left out, and so is a language that is no tag.
        let bare = brain.account_link("plans", Some("http://evil.example/"), Some("ru; drop"), None, None).unwrap();
        assert_eq!(bare, "https://my.duowave.app/plans");
        assert_eq!(
            brain.account_link("manage", None, None, None, None).unwrap_err().status,
            axum::http::StatusCode::NOT_FOUND
        );
        assert_eq!(
            brain.account_link("nothing", None, None, None, None).unwrap_err().status,
            axum::http::StatusCode::NOT_FOUND
        );

        // The link was followed: every few seconds while the account is as it was.
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let now = Utc::now();
        assert_eq!(brain.next_look(Looked::Fresh, now), now + chrono::Duration::seconds(FOLLOWED_EVERY));
        // The tokens are bought: a new pocket. The quick asking ends, and the budget of tasks has room again.
        let mut bought = example(12_000_000);
        bought["budget"].as_array_mut().unwrap().push(json!({
            "id": "topup", "covers": ["talk", "hearing", "voice", "agent"], "used": 0, "limit": 8000000
        }));
        hub.say(Some(bought));
        assert_eq!(brain.board().state(Use::Agent, Utc::now()), UseState::Out);
        assert_eq!(brain.read_account().await, Looked::Fresh);
        let now = Utc::now();
        assert_eq!(brain.next_look(Looked::Fresh, now), now + chrono::Duration::seconds(HOURLY));
        assert_eq!(brain.board().state(Use::Agent, Utc::now()), UseState::Fine);
    }

    /// The loop of a running gateway asks at its start, with nobody calling it.
    #[tokio::test]
    async fn the_account_comes_by_itself_once_the_gateway_runs() {
        let (hub, url) = hub().await;
        hub.say(Some(example(0)));
        let home = Home::new();
        let brain = Arc::new(home.brain());
        signed_in(&brain, &url);
        tokio::spawn(keep_account(Arc::downgrade(&brain)));
        let board = brain.board();
        let mut changes = board.changes();
        let came = tokio::time::timeout(Duration::from_secs(5), async {
            while board.account().is_none() {
                changes.changed().await.unwrap();
            }
        });
        came.await.expect("the account came");
        assert_eq!(hub.asked.lock().unwrap().len(), 1);
    }

    /// What the event log was told, as a watcher of it sees.
    #[derive(Default)]
    struct Seen(Mutex<Vec<(String, Value)>>);

    impl course::Watch for Seen {
        fn seen(&self, event: &Event) {
            if event.kind == kinds::BUDGET_STATE || event.kind == kinds::BUDGET_CHOICE {
                let data = event.data.clone().unwrap_or(Value::Null);
                self.0.lock().unwrap().push((event.text.clone().unwrap_or_default(), data));
            }
        }
    }

    #[tokio::test]
    async fn the_event_log_is_told_when_a_budget_crosses_a_line_or_the_plan_changes() {
        let (hub, url) = hub().await;
        let home = Home::new();
        let seen = Arc::new(Seen::default());
        home.db.course().watch(seen.clone());
        let brain = home.brain();
        let id = signed_in(&brain, &url);
        let mut changes = home.events.subscribe();
        let told = || seen.0.lock().unwrap().drain(..).map(|(text, _)| text).collect::<Vec<_>>();

        // The first sight of the account is no change of it.
        hub.say(Some(example(6_000_000)));
        brain.read_account().await;
        brain.note_account(Utc::now());
        assert!(told().is_empty());
        let news = changes.try_recv().expect("the panel is told that the card changed");
        let GatewayEvent::BrainChanged { change, provider_id, .. } = &*news else { panic!("a change of «Мозг»") };
        assert_eq!((change.as_str(), provider_id.as_deref()), ("account", Some(id.as_str())));
        // Nothing new: nobody is told again.
        brain.note_account(Utc::now());
        assert!(changes.try_recv().is_err() && told().is_empty());

        // 80 % and more: near. All of it: out, with the share and the date.
        hub.say(Some(example(10_000_000)));
        brain.read_account().await;
        brain.note_account(Utc::now());
        assert_eq!(told(), vec!["agent near"]);
        hub.say(Some(example(12_500_000)));
        brain.read_account().await;
        brain.note_account(Utc::now());
        let out = seen.0.lock().unwrap().drain(..).collect::<Vec<_>>();
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].1,
            json!({
                "state": "out", "plan": "plus_agent", "plan_state": "active", "pocket": "agent", "uses": ["agent"],
                "share": 100, "resets": "2027-01-24T09:00:00Z"
            })
        );

        // Tokens are bought, the period turns, and the plan is another one.
        let mut next = example(0);
        next["plan"]["tier"] = json!("plus");
        next["budget"].as_array_mut().unwrap().push(json!({
            "id": "topup", "covers": ["talk", "agent"], "used": 0, "limit": 8000000
        }));
        hub.say(Some(next));
        brain.read_account().await;
        brain.note_account(Utc::now());
        assert_eq!(told(), vec!["plan plus", "agent full", "topup added"]);
    }

    #[test]
    fn the_way_back_is_a_place_of_the_panel_and_the_language_is_a_tag() {
        for good in [
            "https://home.example/panel",
            "http://localhost:7780/#/thinking",
            "http://127.0.0.1:7780/",
            "http://192.168.1.20:7780/",
            "http://duowave.local:7780/",
        ] {
            assert_eq!(return_url(good).as_deref(), Some(good), "{good}");
        }
        let long = format!("https://home.example/{}", "a".repeat(RETURN_URL_MAX));
        for bad in ["http://home.example/", "ftp://localhost/", "https://me:secret@home.example/", "panel", "", &long] {
            assert_eq!(return_url(bad), None, "{bad}");
        }
        assert_eq!(language(" pt-BR ").as_deref(), Some("pt-BR"));
        assert_eq!(language("ru; drop"), None);
        assert_eq!(language(""), None);
    }

    /// A person looks at the card: the account is wanted again only when the last answer is a minute old, and a
    /// refusal makes the next question due at once, though never within seconds of the last one.
    #[tokio::test]
    async fn a_look_and_a_refusal_bring_the_next_question_nearer() {
        let (hub, url) = hub().await;
        hub.say(Some(example(0)));
        let home = Home::new();
        let brain = home.brain();
        signed_in(&brain, &url);
        brain.read_account().await;
        let asked = Utc::now();
        let hourly = brain.next_look(Looked::Fresh, asked);
        assert_eq!(hourly, asked + chrono::Duration::seconds(HOURLY));
        brain.hurry(asked + chrono::Duration::seconds(1));
        let due = brain.account.lock().next_at.unwrap();
        assert_eq!(due, asked + chrono::Duration::seconds(SOONEST));
        // A look within the minute asks nobody; a later one does. What the sign-in asked for is taken first.
        let board = brain.board();
        let wanted = || tokio::time::timeout(Duration::from_millis(20), board.wanted());
        let _ = wanted().await;
        brain.account_looked(asked + chrono::Duration::seconds(LOOKED_EVERY - 1));
        assert!(wanted().await.is_err());
        brain.account_looked(asked + chrono::Duration::seconds(LOOKED_EVERY));
        assert!(wanted().await.is_ok());
    }

    /// Who hears the budget's lines, for the tests.
    #[derive(Default)]
    struct Said(Mutex<Vec<(String, String)>>);

    impl HomeNotices for Said {
        fn tell_home(&self, _key: &str, idem: &str, text: &str) {
            self.0.lock().unwrap().push((idem.to_string(), text.to_string()));
        }
    }

    impl Said {
        fn take(&self) -> Vec<String> {
            self.0.lock().unwrap().drain(..).map(|(_, text)| text).collect()
        }
    }

    /// The account without bought tokens, its tasks' budget spent to the end.
    fn spent() -> Value {
        example(12_500_000)
    }

    /// The person's own key as «Запасная».
    fn with_own_key(brain: &BrainService) {
        let input = super::super::ProviderInput::from_value(json!({ "preset": "openrouter", "key": "sk-test-0001" }));
        let id = brain.add(&input, None).unwrap().id;
        let choice = json!({ "backup": { "provider": id, "model": "test/model" } });
        brain.choose(choice.as_object().unwrap(), None).unwrap();
    }

    /// The end of the tasks' budget (stage 3): the question names what can be answered, the person's own key takes the
    /// tasks at their word and gives them back when the budget is full, and every step is in the event log.
    #[tokio::test]
    async fn the_tasks_go_to_the_persons_key_at_their_word_and_come_back_by_themselves() {
        let (hub, url) = hub().await;
        hub.say(Some(spent()));
        let home = Home::new();
        let seen = Arc::new(Seen::default());
        home.db.course().watch(seen.clone());
        let brain = home.brain();
        let said = Arc::new(Said::default());
        let notices: Arc<dyn HomeNotices> = said.clone();
        brain.set_home_notices(notices);
        signed_in(&brain, &url);
        brain.read_account().await;
        brain.note_account(Utc::now());

        // No key of their own yet: it is not offered by name, and asking for it says where one is chosen.
        let ask = brain.account_ask(Use::Agent).expect("the budget is spent");
        assert_eq!((ask.why, ask.page, ask.own.clone(), ask.waits), (HoldWhy::Budget, Some("topup"), None, true));
        assert!(ask.question.ends_with("Докупить токены или подождать?"), "{}", ask.question);
        assert!(brain.account_ask(Use::Talk).is_none(), "the conversation has its own budget");
        let refused = brain.account_choose(Use::Agent, Choice::Own, None).unwrap_err();
        assert!(refused.message.contains("Своего ключа нет"), "{}", refused.message);
        assert!(brain.tasks_held().is_some(), "the home's status says it");

        with_own_key(&brain);
        let ask = brain.account_ask(Use::Agent).unwrap();
        assert!(ask.own.as_deref().is_some_and(|key| ask.question.contains(key)), "{}", ask.question);
        seen.0.lock().unwrap().clear();
        brain.account_choose(Use::Agent, Choice::Own, None).unwrap();
        assert!(brain.account_ask(Use::Agent).is_none() && brain.tasks_held().is_none(), "answered");
        assert!(brain.board().own_key(Use::Agent, Utc::now()));
        let written = seen.0.lock().unwrap().drain(..).collect::<Vec<_>>();
        assert_eq!(written[0].0, "agent own");
        assert_eq!((&written[0].1["pocket"], &written[0].1["why"]), (&json!("agent"), &json!("budget")));
        // The answer outlives a restart of the gateway.
        assert!(home.settings.get(&DUOWAVE_CHOICES, None).is_some_and(|kept| kept.contains_key(&Use::Agent)));
        // Nothing holds the conversation: there is nothing to answer.
        assert!(brain.account_choose(Use::Talk, Choice::Wait, None).is_err());

        // The budget is full again: the tasks return by themselves, once, and the home says so.
        said.take();
        hub.say(Some(example(0)));
        brain.read_account().await;
        brain.note_account(Utc::now());
        brain.note_account(Utc::now());
        assert!(!brain.board().own_key(Use::Agent, Utc::now()));
        assert_eq!(said.take(), vec!["Бюджет задач обновился. Агент снова работает через DuoWave."]);
        let texts: Vec<String> = seen.0.lock().unwrap().drain(..).map(|(text, _)| text).collect();
        assert_eq!(texts.iter().filter(|text| *text == "agent back").count(), 1, "{texts:?}");
        assert!(home.settings.get(&DUOWAVE_CHOICES, None).unwrap_or_default().is_empty());
    }

    /// Waiting, then bought tokens: said once, and the page opened from the question is its answer in the log.
    #[tokio::test]
    async fn bought_tokens_let_the_tasks_go_on_and_are_told_once() {
        let (hub, url) = hub().await;
        hub.say(Some(spent()));
        let home = Home::new();
        let seen = Arc::new(Seen::default());
        home.db.course().watch(seen.clone());
        let brain = home.brain();
        let said = Arc::new(Said::default());
        let notices: Arc<dyn HomeNotices> = said.clone();
        brain.set_home_notices(notices);
        signed_in(&brain, &url);
        brain.read_account().await;
        brain.note_account(Utc::now());
        brain.account_choose(Use::Agent, Choice::Wait, None).unwrap();
        assert!(brain.account_ask(Use::Agent).is_some(), "another task asks anew");
        assert!(brain.tasks_held().is_none(), "the person knows: no row about it");
        seen.0.lock().unwrap().clear();
        brain.account_link("topup", None, None, Some(Use::Agent), None).unwrap();
        let written = seen.0.lock().unwrap().drain(..).collect::<Vec<_>>();
        assert_eq!((written[0].0.as_str(), &written[0].1["page"]), ("agent topup", &json!("topup")));

        said.take();
        let mut bought = spent();
        bought["budget"].as_array_mut().unwrap().push(json!({
            "id": "topup", "covers": ["talk", "agent"], "used": 0, "limit": 8000000
        }));
        hub.say(Some(bought));
        brain.read_account().await;
        brain.note_account(Utc::now());
        brain.note_account(Utc::now());
        assert_eq!(said.take(), vec!["Токены докуплены. Продолжаю."]);
        assert!(brain.board().lets(Use::Agent, Utc::now()));
    }

    /// The last share of a budget is said once; its end is asked by the work it stops, never announced.
    #[tokio::test]
    async fn the_last_share_is_told_and_the_end_is_not() {
        let (hub, url) = hub().await;
        let home = Home::new();
        let brain = home.brain();
        let said = Arc::new(Said::default());
        let notices: Arc<dyn HomeNotices> = said.clone();
        brain.set_home_notices(notices);
        signed_in(&brain, &url);
        for (used, words) in [
            (1_000_000, vec![]),
            (10_000_000, vec![]),
            (11_500_000, vec!["Бюджет задач почти закончился."]),
            (11_600_000, vec![]),
            (12_500_000, vec![]),
        ] {
            hub.say(Some(example(used)));
            brain.read_account().await;
            brain.note_account(Utc::now());
            assert_eq!(said.take(), words, "{used}");
        }
    }
}
