//! «Журнал» and the agents' freedom: `/api/v1/outbox/…` (docs/plans/always-on.md, section 13). Reading takes
//! `journal.view`, as the requests' journal; changing the freedom or the judge takes `settings.edit`.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};

use super::{reason_words, state_words, Freedom, Item, JudgeMode, Outbox, Outcome, AGENT_FREEDOM, OUTBOX_JUDGE};
use crate::core::identity::permissions::{JOURNAL_VIEW, SETTINGS_EDIT};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::settings::definitions::{QuietHours, HOME_ZONE, QUIET_HOURS};
use crate::skills::own::do_not_disturb_skill;
use crate::talk::TalkLayer;

crate::route_needs!(Arc<Outbox>, Arc<TalkLayer>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/outbox", get(journal))
        .route("/api/v1/outbox/settings", get(settings).put(set_settings))
        .route("/api/v1/outbox/numbers", get(numbers))
        .route("/api/v1/outbox/{id}/reaction", post(react))
}

/// A line of «Журнал»: the item, what was done with it, and why, in plain words.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalLine {
    #[serde(flatten)]
    pub item: Item,
    pub words: String,
    pub reason_words: Option<String>,
}

impl JournalLine {
    pub fn of(item: Item) -> JournalLine {
        JournalLine { words: state_words(&item), reason_words: reason_words(&item), item }
    }
}

#[derive(Debug, Default, Deserialize)]
struct JournalQuery {
    source: Option<String>,
    limit: Option<usize>,
}

async fn journal(
    Uses(outbox): Uses<Arc<Outbox>>,
    caller: Caller,
    Query(query): Query<JournalQuery>,
) -> ApiResult<Vec<JournalLine>> {
    caller.permitted(JOURNAL_VIEW)?;
    let source = query.source.filter(|source| !source.is_empty());
    let lines = outbox.journal(source.as_deref(), query.limit.unwrap_or(100)).into_iter().map(JournalLine::of);
    Ok(ok(lines.collect()))
}

#[derive(Debug, Default, Deserialize)]
struct NumbersQuery {
    from: Option<u64>,
}

/// The days the numbers count by default.
const NUMBERS_DAYS: u64 = 30;

/// `GET /api/v1/outbox/numbers?from=` → the judge's numbers and «Чутьё»'s model steps (numbers.rs). With no journal,
/// none.
async fn numbers(
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Query(query): Query<NumbersQuery>,
) -> ApiResult<super::numbers::Numbers> {
    caller.permitted(JOURNAL_VIEW)?;
    let from = query.from.unwrap_or_else(|| crate::utils::time::now_ms().saturating_sub(NUMBERS_DAYS * super::DAY_MS));
    let numbers = match talk.sense().journal() {
        Some(journal) => super::numbers::numbers(journal, from),
        None => super::numbers::Numbers { from, ..Default::default() },
    };
    Ok(ok(numbers))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsView {
    judge: JudgeMode,
    /// The agent's id → its freedom; an agent not here has «Когда важно».
    freedom: BTreeMap<String, Freedom>,
    /// The home's quiet hours, minutes after midnight: nothing speaks first then, news wait for their end.
    quiet: QuietHours,
    /// «Не беспокоить»: until when it holds, ms since the epoch; none: off.
    dnd_until: Option<u64>,
    zone: ZoneView,
}

/// The home's time zone. `chosen` — by the person; none — the home keeps to `own`: this computer's, on a station hub
/// the station's; none of it — the gateway knows no zone by itself.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ZoneView {
    chosen: Option<String>,
    own: Option<String>,
}

fn view(outbox: &Outbox) -> SettingsView {
    SettingsView {
        judge: outbox.judge_mode(),
        freedom: outbox.settings().get(&AGENT_FREEDOM, None).unwrap_or_default(),
        quiet: outbox.settings().get(&QUIET_HOURS, None).unwrap_or_default(),
        dnd_until: do_not_disturb_skill::until(),
        zone: ZoneView {
            chosen: outbox.settings().get(&HOME_ZONE, None).filter(|zone| !zone.is_empty()),
            own: crate::dialog::llm::limits::unchosen_zone(),
        },
    }
}

async fn settings(Uses(outbox): Uses<Arc<Outbox>>, caller: Caller) -> ApiResult<SettingsView> {
    caller.permitted(JOURNAL_VIEW)?;
    Ok(ok(view(&outbox)))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsChange {
    judge: Option<JudgeMode>,
    /// One agent's freedom: `{"agent": "...", "freedom": "asked"}`.
    agent: Option<String>,
    freedom: Option<Freedom>,
    /// The quiet hours: `{"from": 1380, "to": 480}`; from = to — none.
    quiet: Option<QuietHours>,
    /// «Не беспокоить», as the words switch it.
    dnd: Option<bool>,
    /// The home's zone by its IANA name, «Europe/Lisbon»; empty — as on this computer.
    zone: Option<String>,
}

async fn set_settings(
    Uses(outbox): Uses<Arc<Outbox>>,
    caller: Caller,
    Body(change): Body<SettingsChange>,
) -> ApiResult<SettingsView> {
    caller.permitted(SETTINGS_EDIT)?;
    if let Some(judge) = change.judge {
        outbox.settings().set(&OUTBOX_JUDGE, &judge, caller.actor())?;
    }
    if let (Some(agent), Some(freedom)) = (change.agent.filter(|agent| !agent.trim().is_empty()), change.freedom) {
        let mut all = outbox.settings().get(&AGENT_FREEDOM, None).unwrap_or_default();
        all.insert(agent.trim().to_string(), freedom);
        outbox.settings().set(&AGENT_FREEDOM, &all, caller.actor())?;
    }
    if let Some(quiet) = change.quiet {
        if quiet.from >= 24 * 60 || quiet.to >= 24 * 60 {
            return Err(ApiError::bad_request(crate::tr!(always_on::quiet_hours_time)));
        }
        outbox.settings().set(&QUIET_HOURS, &quiet, caller.actor())?;
    }
    if let Some(on) = change.dnd {
        do_not_disturb_skill::note(on);
        outbox.look_again();
    }
    if let Some(zone) = change.zone {
        let zone = zone.trim();
        if !zone.is_empty() && zone.parse::<chrono_tz::Tz>().is_err() {
            return Err(ApiError::bad_request(crate::tr!(always_on::home_zone_unknown, zone = zone)));
        }
        outbox.settings().set(&HOME_ZONE, &zone.to_string(), caller.actor())?;
    }
    Ok(ok(view(&outbox)))
}

#[derive(Debug, Deserialize)]
struct ReactionBody {
    /// `skipped`, `heard`, `should_have_said` («Это надо было сказать»).
    reaction: String,
}

#[derive(Debug, Serialize)]
struct Reacted {
    /// «Это надо было сказать»: whether it was said now.
    said: bool,
}

async fn react(
    Uses(outbox): Uses<Arc<Outbox>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<ReactionBody>,
) -> ApiResult<Reacted> {
    caller.permitted(JOURNAL_VIEW)?;
    if body.reaction == super::reactions::SHOULD_HAVE_SAID {
        let said = matches!(outbox.should_have_said(&id).await, Outcome::Sent(_));
        return Ok(ok(Reacted { said }));
    }
    if !outbox.react(&id, &body.reaction) {
        return Err(ApiError::not_found(crate::tr!(always_on::there_is_no)));
    }
    Ok(ok(Reacted { said: false }))
}
