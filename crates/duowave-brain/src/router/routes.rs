//! The router's API (docs/plans/router-and-works.md, «API»): the deals, their sums by day, a price written by hand;
//! the seats, the table, the frames and the budgets (stage 2). For whoever may change the gateway's settings — the
//! admin.
//!
//! - `GET /api/v1/router` → `{seats, placed, table, tableDefault, frames: {away}, budgets}`: the seats as set (only
//!   «Исполнитель» has its row here; «Мозг» keeps the rest), which seats a model is put on, the table that holds,
//!   whether it is the default, the regulator, the general budget.
//! - `PUT /api/v1/router/seats` — `{worker: {agent?, model?}}`; an empty agent — Claude Code, a model `auto` or empty —
//!   the agent's own. The answer is `GET`'s.
//! - `PUT /api/v1/router/table` — `{schema: 1, rules: [{id, seat, when?: {budget?, agent?, tools?}, model}]}`;
//!   `{}` — back to the default. It holds from the next ask. The answer is `GET`'s.
//! - `GET /api/v1/router/budgets` → `{works, agent, watch}`; `PUT` the same, each `{measure, limit, steps}`, `{}` —
//!   back to the defaults (five dollars a work, three an agent's day, thirty cents a watch's day).
//! - `GET /api/v1/router/day?key=agent:<key id>` → `{key, spent, limit, measure, step}`: what an agent spent today
//!   through DuoWave's model door, against the budget «Агент» (docs/plans/always-on.md, section 11).
//! - `PUT /api/v1/works/{id}/budget` — a work's own budget `{measure?, limit, steps?}`; `{}` or `null` takes it away.
//!   → `{work, budget, scope}`: its own budget, or none.
//!
//! - `GET /api/v1/router/deals?from=&to=&seat=&work=&limit=` — the deals, the newest first; `from` and `to` are ms
//!   since the epoch, a moment (RFC 3339) or a day `YYYY-MM-DD` (UTC; `to` a day — to its end).
//! - `GET /api/v1/router/stats?by=seat,model&from=&to=` — the days summed by `day`, `seat`, `provider`, `model`,
//!   `via`, `billing`, and the total.
//! - `GET /api/v1/router/prices/{provider}/{model}` — the price a deal of the model is counted at now, whether it is
//!   written by hand, and the price without the written one (the provider's or the snapshot's): what the panel shows
//!   before one writes a price or takes it away.
//! - `PUT /api/v1/router/prices/{provider}/{model}` — `{input, output, cacheRead?, cacheWrite?, context?}` in dollars
//!   per million tokens; `{}` takes the written price away. The model may hold slashes (`anthropic/claude-…`). The
//!   answer is the same as `GET`'s.
//! - `GET /api/v1/router/places?thread=` → `{from, to, thread, total, places: [{place, calls, percent}], money}`:
//!   «Что ушло из дома» on a desk (docs/plans/widgets-apps.md, stage 2). This month's deals (from the 1st, on the
//!   home's clock) by where the model was — `home`, `mine`, `cloud`, always the three, the percents adding up to 100
//!   (all 0 with no deal) —, of the whole home or of a chat the caller sees (404 otherwise). The right to talk
//!   (`use:chat`). `money` — `{spentUsdMicro, unpriced, compare: {provider, model, title}, savedUsdMicro}` — only for
//!   the admin and only when the home has a cloud model to compare with: what was spent, and about what the answers
//!   at home and in one's own cloud would have cost on that model (null: its price is unknown).

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::{get, put};
use axum::Router;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Map, Value};

use super::budgets::{Act, Budget, Budgets, Measure};
use super::deals::{day_of, By, Deal, DealsQuery, StatsQuery, Sums};
use super::policy::Table;
use super::pool::{Price, PriceSource, Written};
use super::seats::Seats;
use super::settings::{BUDGETS, ROUTER_SEATS, ROUTER_TABLE};
use super::Seat;
use crate::core::identity::permissions::{use_of, SETTINGS_EDIT};
use crate::core::identity::policy::can;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};
use crate::settings::SettingsService;
use crate::skills::capabilities::CapabilityName;
use crate::talk::TalkLayer;

/// The biggest price one may write: dollars per million tokens.
const PRICE_MAX: f64 = 100_000.0;
const DAY_MS: u64 = 86_400_000;

/// The router's routes use the router, the settings that keep its seats, table and budgets, and the talk layer: a
/// work's budget is set on a work it knows.
pub fn routes<S>() -> Router<S>
where
    S: RouteState
        + Provides<Arc<super::Router>>
        + Provides<Arc<SettingsService>>
        + Provides<Arc<TalkLayer>>
        + Provides<Arc<crate::dialog::DialogService>>,
{
    Router::new()
        .route("/api/v1/router", get(router_view))
        .route("/api/v1/router/seats", put(set_seats))
        .route("/api/v1/router/table", put(set_table))
        .route("/api/v1/router/budgets", get(budgets).put(set_budgets))
        .route("/api/v1/router/day", get(day))
        .route("/api/v1/work-sets", get(work_sets).put(set_work_sets))
        .route("/api/v1/works/{id}/budget", put(set_work_budget))
        .route("/api/v1/router/deals", get(deals))
        .route("/api/v1/router/stats", get(stats))
        .route("/api/v1/router/places", get(places))
        .route("/api/v1/router/prices/{provider}/{*model}", get(price_now).put(price))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RouterView {
    seats: Seats,
    /// The seats a model is put on, in order; the others are shown only in «Расход».
    placed: Vec<Seat>,
    table: Table,
    /// The table is the default built in: none is set, or the one set is not ours to read.
    table_default: bool,
    frames: Frames,
    budgets: Budgets,
}

#[derive(Debug, Serialize)]
struct Frames {
    away: crate::core::helpers::Away,
}

fn view_of(router: &super::Router) -> RouterView {
    let table = router.table();
    RouterView {
        seats: router.seats(),
        placed: Seat::PLACED.to_vec(),
        table_default: table == Table::default(),
        table,
        frames: Frames { away: router.away() },
        budgets: router.general(),
    }
}

async fn router_view(Uses(router): Uses<Arc<super::Router>>, caller: Caller) -> ApiResult<RouterView> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(view_of(&router)))
}

/// A body that is an object, or nothing: `{}` and `null` are «back to the default».
/// The sets of works (router/sets.rs): every one there is, one's own, the home's default.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetsView {
    sets: Vec<super::sets::ModelSet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
    own: Vec<super::sets::ModelSet>,
}

fn sets_view(sets: super::sets::WorkSets) -> SetsView {
    SetsView { sets: super::sets::all(&sets), default: sets.default, own: sets.own }
}

async fn work_sets(Uses(settings): Uses<Arc<SettingsService>>, caller: Caller) -> ApiResult<SetsView> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(sets_view(settings.get(&super::sets::WORK_SETS, None).unwrap_or_default())))
}

/// One's own sets and the home's default, whole: `{default?, own: [{id, title, models: {agent: {low, mid, high}}}]}`.
async fn set_work_sets(
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(asked): Body<super::sets::WorkSets>,
) -> ApiResult<SetsView> {
    caller.permitted(SETTINGS_EDIT)?;
    let mut asked = asked;
    for set in &mut asked.own {
        set.bundled = false;
    }
    super::sets::check_all(&asked).map_err(ApiError::bad_request)?;
    settings.set(&super::sets::WORK_SETS, &asked, caller.actor())?;
    Ok(ok(sets_view(asked)))
}

fn given(body: &Value) -> Option<&Value> {
    match body {
        Value::Null => None,
        Value::Object(map) if map.is_empty() => None,
        other => Some(other),
    }
}

async fn set_seats(
    Uses(router): Uses<Arc<super::Router>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<RouterView> {
    caller.permitted(SETTINGS_EDIT)?;
    match given(&body) {
        None => settings.forget(&ROUTER_SEATS)?,
        Some(body) => {
            let mut seats: Seats = serde_json::from_value(body.clone())
                .map_err(|_| ApiError::bad_request(crate::tr!("Места — поле worker с agent и model.")))?;
            let worker = &mut seats.worker;
            worker.agent = worker.agent.as_deref().map(str::trim).filter(|agent| !agent.is_empty()).map(Into::into);
            worker.model = worker.model.as_deref().map(str::trim).filter(|model| !model.is_empty()).map(Into::into);
            if worker.agent.as_deref().is_some_and(|agent| agent.len() > 100)
                || worker.model.as_deref().is_some_and(|model| model.len() > 200)
            {
                return Err(ApiError::field("worker", crate::tr!("Слишком длинное имя агента или модели.")));
            }
            // The agents a computer's works know (its port); a gateway without works takes the name as it is.
            let port = talk.folders().and_then(|folders| folders.port());
            if let (Some(agent), Some(port)) = (worker.agent.as_deref(), port) {
                if !port.agents().iter().any(|(id, _)| id == agent) {
                    return Err(ApiError::field(
                        "worker.agent",
                        crate::tr!("Такого агента нет: установите его карточку."),
                    ));
                }
            }
            settings.set(&ROUTER_SEATS, &seats, caller.actor())?;
        }
    }
    Ok(ok(view_of(&router)))
}

async fn set_table(
    Uses(router): Uses<Arc<super::Router>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<RouterView> {
    caller.permitted(SETTINGS_EDIT)?;
    match given(&body) {
        None => settings.forget(&ROUTER_TABLE)?,
        Some(body) => {
            let table: Table = serde_json::from_value(body.clone()).map_err(|error| {
                ApiError::bad_request(crate::tr!("Таблицу не прочитать: {error}", error = error.to_string()))
            })?;
            table.check().map_err(ApiError::bad_request)?;
            settings.set(&ROUTER_TABLE, &table, caller.actor())?;
        }
    }
    // From the next ask on, without waiting for the event.
    router.forget_view();
    Ok(ok(view_of(&router)))
}

async fn budgets(Uses(router): Uses<Arc<super::Router>>, caller: Caller) -> ApiResult<Budgets> {
    caller.permitted(SETTINGS_EDIT)?;
    Ok(ok(router.general()))
}

async fn set_budgets(
    Uses(router): Uses<Arc<super::Router>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<Budgets> {
    caller.permitted(SETTINGS_EDIT)?;
    match given(&body) {
        None => settings.forget(&BUDGETS)?,
        Some(body) => {
            let budgets: Budgets = serde_json::from_value(body.clone()).map_err(|_| {
                ApiError::bad_request(crate::tr!(
                    "Бюджеты задают поля works, agent и watch, у каждого measure, limit и steps."
                ))
            })?;
            budgets.check().map_err(|(field, why)| ApiError::field(field, why))?;
            settings.set(&BUDGETS, &budgets, caller.actor())?;
        }
    }
    Ok(ok(router.general()))
}

/// What an agent spent today against «Агент».
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Day {
    key: String,
    /// In the budget's measure: dollars or tokens.
    spent: f64,
    limit: f64,
    measure: Measure,
    /// The step the day reached: `cheaper` at 80%, `ask` at 100% (no turn till tomorrow).
    step: Option<Act>,
}

async fn day(
    Uses(router): Uses<Arc<super::Router>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Day> {
    caller.permitted(SETTINGS_EDIT)?;
    let key = query
        .get("key")
        .map(|key| key.trim())
        .filter(|key| key.strip_prefix("agent:").is_some_and(|id| !id.is_empty()))
        .ok_or_else(|| ApiError::field("key", "agent:<key id>"))?;
    let budget = router.general().agent;
    let since = crate::clock::day_start(crate::utils::time::now_ms(), crate::talk::chat::home_zone());
    let spent = router.spent_by_key(key, since);
    Ok(ok(Day {
        key: key.to_string(),
        spent: budget.used(&spent),
        limit: budget.limit,
        measure: budget.measure,
        step: budget.step(&spent).map(|step| step.act),
    }))
}

#[derive(Debug, Serialize)]
struct WorkBudget {
    work: String,
    budget: Option<Budget>,
}

async fn set_work_budget(
    Uses(router): Uses<Arc<super::Router>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<WorkBudget> {
    caller.permitted(SETTINGS_EDIT)?;
    let since = talk.began_at(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такой работы нет.")))?;
    let budget = match given(&body) {
        None => None,
        Some(body) => {
            let budget: Budget = serde_json::from_value(body.clone())
                .map_err(|_| ApiError::bad_request(crate::tr!("Бюджет — объект с полями measure, limit и steps.")))?;
            budget.check().map_err(ApiError::bad_request)?;
            Some(budget)
        }
    };
    router.budgets.set(&id, since, budget.as_ref(), crate::utils::time::now_ms())?;
    // A work waiting on its budget's question goes on when its budget grew: the door is asked again.
    if budget.is_some() {
        talk.budget_changed(&id);
    }
    Ok(ok(WorkBudget { work: id, budget }))
}

#[derive(Debug, Serialize)]
struct DealList {
    deals: Vec<Deal>,
}

async fn deals(
    Uses(router): Uses<Arc<super::Router>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<DealList> {
    caller.permitted(SETTINGS_EDIT)?;
    let given = |name: &str| query.get(name).map(|value| value.trim()).filter(|value| !value.is_empty());
    let limit = match given("limit") {
        Some(limit) => Some(limit.parse::<usize>().map_err(|_| ApiError::field("limit", "a whole number"))?),
        None => None,
    };
    let asked = DealsQuery {
        from: given("from").map(|from| moment(from, false)).transpose()?,
        to: given("to").map(|to| moment(to, true)).transpose()?,
        seat: given("seat").map(str::to_string),
        work: given("work").map(str::to_string),
        limit,
    };
    Ok(ok(DealList { deals: router.deals.list(&asked)? }))
}

/// A place's share of this month's answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaceShare {
    place: &'static str,
    calls: u64,
    percent: u64,
}

/// The cloud model the answers at home are compared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Compare {
    provider: String,
    model: String,
    title: String,
}

/// The money of this month's answers: the admin's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Money {
    spent_usd_micro: u64,
    unpriced: u64,
    compare: Compare,
    saved_usd_micro: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Places {
    from: u64,
    to: u64,
    thread: Option<String>,
    total: u64,
    places: Vec<PlaceShare>,
    money: Option<Money>,
}

/// The 1st of this month, 00:00, on the home's clock, in ms.
fn month_start(now: u64, zone: chrono_tz::Tz) -> u64 {
    use chrono::{Datelike, TimeZone};
    let Some(local) = zone.timestamp_millis_opt(now as i64).single() else { return 0 };
    let first = local.date_naive().with_day(1).and_then(|day| day.and_hms_opt(0, 0, 0));
    first
        .and_then(|first| zone.from_local_datetime(&first).earliest())
        .map(|start| start.timestamp_millis().max(0) as u64)
        .unwrap_or(0)
}

/// Percents of the counts that add up to 100 (the largest remainders get the points left), all 0 with none.
fn percents(counts: &[u64]) -> Vec<u64> {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return vec![0; counts.len()];
    }
    let mut out: Vec<u64> = counts.iter().map(|count| count * 100 / total).collect();
    let mut order: Vec<usize> = (0..counts.len()).collect();
    // The largest remainder first; the earlier place on a tie.
    order.sort_by_key(|at| std::cmp::Reverse(counts[*at] * 100 % total));
    let left = 100 - out.iter().sum::<u64>();
    for at in order.into_iter().take(left as usize) {
        out[at] += 1;
    }
    out
}

/// The home's cloud model to compare with: «умная», else «быстрая», when it is in someone else's cloud; and its
/// price, when it is known.
fn compare_of(
    router: &super::Router,
    profiles: &crate::dialog::llm::brain::BrainProfiles,
) -> Option<(Compare, Option<Price>)> {
    let profile = [profiles.smart.as_ref(), profiles.fast.as_ref()]
        .into_iter()
        .flatten()
        .find(|profile| profile.cloud && router.place_of(&profile.provider, true) == super::Place::Cloud)?;
    let book = router.pool.book(&profile.provider);
    let price = router.pool.price(&profile.provider, book.preset.as_deref(), &profile.model);
    let compare =
        Compare { provider: profile.provider.clone(), model: profile.model.clone(), title: profile.title.clone() };
    Some((compare, price))
}

/// The shares and, given the model to compare with, the money: what was spent everywhere, and what the answers at home
/// and in one's own cloud would have cost on that model, less what they cost (none: no price).
fn places_view(
    from: u64,
    to: u64,
    thread: Option<String>,
    sums: &[(String, Sums)],
    compare: Option<(Compare, Option<Price>)>,
) -> Places {
    let all = [super::Place::Home, super::Place::Mine, super::Place::Cloud];
    let of = |place: super::Place| sums.iter().find(|(name, _)| name == place.as_str()).map(|(_, sums)| sums);
    let counts: Vec<u64> = all.iter().map(|place| of(*place).map_or(0, |sums| sums.deals)).collect();
    let shares = all
        .iter()
        .zip(&counts)
        .zip(percents(&counts))
        .map(|((place, calls), percent)| PlaceShare { place: place.as_str(), calls: *calls, percent })
        .collect();
    let money = compare.map(|(compare, price)| {
        let near: Vec<&Sums> = [super::Place::Home, super::Place::Mine].into_iter().filter_map(of).collect();
        let tokens = near.iter().fold(super::Tokens::default(), |sum, sums| super::Tokens {
            input: sum.input + sums.tokens.input,
            output: sum.output + sums.tokens.output,
            cache_read: sum.cache_read + sums.tokens.cache_read,
            cache_write: sum.cache_write + sums.tokens.cache_write,
        });
        let spent_near: u64 = near.iter().map(|sums| sums.usd_micro).sum();
        Money {
            spent_usd_micro: sums.iter().map(|(_, sums)| sums.usd_micro).sum(),
            unpriced: sums.iter().map(|(_, sums)| sums.unpriced).sum(),
            compare,
            saved_usd_micro: price.and_then(|price| price.cost(&tokens)).map(|cost| cost.saturating_sub(spent_near)),
        }
    });
    Places { from, to, thread, total: counts.iter().sum(), places: shares, money }
}

/// «Что ушло из дома»: this month's answers by place, of the home or of a chat.
async fn places(
    Uses(router): Uses<Arc<super::Router>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(dialog): Uses<Arc<crate::dialog::DialogService>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Places> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?;
    let thread = match query.get("thread").map(|thread| thread.trim()).filter(|thread| !thread.is_empty()) {
        Some(wanted) => {
            let chat = talk.chat().ok_or_else(|| ApiError::not_found(crate::tr!("Такого чата нет.")))?;
            Some(chat.thread_for(principal, Some(wanted))?.id)
        }
        None => None,
    };
    let now = crate::utils::time::now_ms();
    let (from, to) = (month_start(now, crate::talk::chat::home_zone()), now + 1);
    let sums = router.deals.by_place(from, to, thread.as_deref())?;
    let compare = can(Some(principal), SETTINGS_EDIT).then(|| compare_of(&router, &dialog.brain().profiles)).flatten();
    Ok(ok(places_view(from, to, thread, &sums, compare)))
}

#[derive(Debug, Serialize)]
struct Stats {
    by: Vec<&'static str>,
    rows: Vec<Sums>,
    total: Sums,
}

async fn stats(
    Uses(router): Uses<Arc<super::Router>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<Stats> {
    caller.permitted(SETTINGS_EDIT)?;
    let given = |name: &str| query.get(name).map(|value| value.trim()).filter(|value| !value.is_empty());
    let mut by = Vec::new();
    for name in given("by").unwrap_or("").split(',').map(str::trim).filter(|name| !name.is_empty()) {
        let Some(one) = By::parse(name) else {
            let names: Vec<&str> = By::ALL.iter().map(|by| by.as_str()).collect();
            return Err(ApiError::field("by", crate::tr!("Итоги считаются по: {names}.", names = names.join(", "))));
        };
        if !by.contains(&one) {
            by.push(one);
        }
    }
    let from = given("from").map(|from| moment(from, false).map(day_of)).transpose()?;
    // `to` a day is that whole day; a moment — the day it falls in.
    let to = given("to").map(|to| moment(to, false).map(day_of)).transpose()?;
    let asked = StatsQuery { from, to, by: by.clone() };
    let rows = router.deals.stats(&asked)?;
    let total = router.deals.stats(&StatsQuery { by: Vec::new(), ..asked })?.into_iter().next().unwrap_or_default();
    Ok(ok(Stats { by: by.iter().map(|by| by.as_str()).collect(), rows, total }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PriceNow {
    provider: String,
    model: String,
    /// The price a deal of this model is counted at now: the written one, else the provider's or the snapshot's.
    price: Option<Price>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<u64>,
    /// A price is written by hand.
    written: bool,
    /// The price without the written one: the provider's or the snapshot's; what taking it away brings back.
    unwritten: Option<Price>,
    /// The provider signs in with a plan: its dollars are what the key would cost.
    plan: bool,
}

/// What the pool says of a model's price now.
fn price_of(router: &super::Router, provider: String, model: String) -> PriceNow {
    let book = router.pool.book(&provider);
    let preset = book.preset.as_deref();
    let price = router.pool.price(&provider, preset, &model);
    PriceNow {
        written: price.as_ref().is_some_and(|price| price.from == PriceSource::Manual),
        unwritten: router.pool.unwritten(&provider, preset, &model),
        context: router.pool.context(&provider, preset, &model),
        plan: book.plan,
        price,
        provider,
        model,
    }
}

/// The provider and the model of the path, trimmed and checked.
fn named(provider: String, model: String) -> Result<(String, String), ApiError> {
    let (provider, model) = (provider.trim().to_string(), model.trim().trim_start_matches('/').to_string());
    if provider.is_empty() || model.is_empty() || provider.len() > 200 || model.len() > 300 {
        return Err(ApiError::bad_request(crate::tr!("Нужны провайдер и модель.")));
    }
    Ok((provider, model))
}

async fn price_now(
    Uses(router): Uses<Arc<super::Router>>,
    caller: Caller,
    Path((provider, model)): Path<(String, String)>,
) -> ApiResult<PriceNow> {
    caller.permitted(SETTINGS_EDIT)?;
    let (provider, model) = named(provider, model)?;
    Ok(ok(price_of(&router, provider, model)))
}

async fn price(
    Uses(router): Uses<Arc<super::Router>>,
    caller: Caller,
    Path((provider, model)): Path<(String, String)>,
    Body(body): Body<Map<String, Value>>,
) -> ApiResult<PriceNow> {
    caller.permitted(SETTINGS_EDIT)?;
    let (provider, model) = named(provider, model)?;
    let written = written(&body)?;
    router.pool.write(&provider, &model, written.as_ref())?;
    Ok(ok(price_of(&router, provider, model)))
}

/// The price in the body; None — none written (it is taken away).
fn written(body: &Map<String, Value>) -> Result<Option<Written>, ApiError> {
    let dollars = |field: &str| -> Result<Option<f64>, ApiError> {
        match body.get(field) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => match number.as_f64() {
                Some(value) if value.is_finite() && (0.0..=PRICE_MAX).contains(&value) => Ok(Some(value)),
                _ => Err(ApiError::field(
                    field,
                    crate::tr!("Цена — число долларов за миллион токенов, от 0 до 100 000."),
                )),
            },
            Some(_) => {
                Err(ApiError::field(field, crate::tr!("Цена — число долларов за миллион токенов, от 0 до 100 000.")))
            }
        }
    };
    let price =
        Written {
            input: dollars("input")?,
            output: dollars("output")?,
            cache_read: dollars("cacheRead")?,
            cache_write: dollars("cacheWrite")?,
            context: match body.get("context") {
                None | Some(Value::Null) => None,
                Some(value) => Some(value.as_u64().filter(|context| *context > 0).ok_or_else(|| {
                    ApiError::field("context", crate::tr!("Предел контекста — целое число токенов."))
                })?),
            },
        };
    if price == Written::default() {
        return Ok(None);
    }
    if price.input.is_none() || price.output.is_none() {
        return Err(ApiError::bad_request(crate::tr!("Нужны цена входа и цена выхода.")));
    }
    Ok(Some(price))
}

/// A moment in ms since the epoch: a number of them, RFC 3339, or a day by UTC — its start, or with `end` its end
/// (the next day's start).
fn moment(text: &str, end: bool) -> Result<u64, ApiError> {
    if let Ok(ms) = text.parse::<u64>() {
        return Ok(ms);
    }
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Ok(at.with_timezone(&Utc).timestamp_millis().max(0) as u64);
    }
    if let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let start = day.and_hms_opt(0, 0, 0).map(|at| at.and_utc().timestamp_millis().max(0) as u64).unwrap_or(0);
        return Ok(if end { start + DAY_MS } else { start });
    }
    Err(ApiError::bad_request(crate::tr!("Время — число миллисекунд, момент RFC 3339 или день ГГГГ-ММ-ДД.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_moment_in_ms_a_moment_or_a_day() {
        assert_eq!(moment("1794700800000", false).unwrap(), 1_794_700_800_000);
        assert_eq!(moment("2026-11-15", false).unwrap(), 1_794_700_800_000);
        assert_eq!(moment("2026-11-15", true).unwrap(), 1_794_700_800_000 + DAY_MS);
        assert_eq!(moment("2026-11-15T03:00:00+03:00", false).unwrap(), 1_794_700_800_000);
        assert!(moment("вчера", false).is_err());
    }

    /// docs/plans/widgets-apps.md, stage 2: «Что ушло из дома» — the month's answers by place, the percents adding up to
    /// 100; the money only for the admin and only with a cloud model to compare with, saved at its price.
    #[tokio::test]
    async fn shares_by_place_this_month_and_money_only_for_admins() {
        use crate::core::identity::principal::{user_principal, Principal};
        use crate::core::identity::Role;
        use crate::dialog::llm::brain::{BrainProfile, BrainProfiles};
        use crate::router::Tokens;
        let db = Arc::new(crate::storage::Db::memory());
        let events = crate::core::events::EventBus::new();
        let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
        let env = super::super::pool::EnvModel { kind: crate::config::DialogProvider::None, base_url: None };
        let router = super::super::Router::new(db.clone(), settings, events.clone(), env);
        let talk = TalkLayer::new(Some(db.clone()), events.clone());
        let chat = crate::talk::chat::Chat::new(db, events, talk.clone(), None);
        let cashier = user_principal("u-cashier", "Кассир", Role::Member, None);
        let admin = user_principal("u-admin", "Администратор", Role::Admin, None);
        let own = chat.create_project(&admin, "Касса").unwrap();
        let (_, dialog) = crate::dialog::dialog_service::tests::scripted(Box::new(|_, _| Vec::new()));
        let asked = |who: &Principal, thread: Option<&str>| {
            let caller = Caller::local(Arc::new(crate::talk::routes::tests::Gateless), Some(who.clone()));
            let query: HashMap<String, String> =
                thread.map(|thread| ("thread".to_string(), thread.to_string())).into_iter().collect();
            places(Uses(router.clone()), Uses(talk.clone()), Uses(dialog.clone()), caller, Query(query))
        };
        let home = asked(&cashier, None).await.unwrap().1;
        assert_eq!((home.thread.as_deref(), home.total, home.money.as_ref()), (None, 0, None));
        assert!(home.from <= home.to && home.places.iter().all(|share| share.percent == 0));
        let shape = serde_json::to_value(&home).unwrap();
        assert_eq!(shape["places"][1], json!({ "place": "mine", "calls": 0, "percent": 0 }));
        assert_eq!((shape["thread"].clone(), shape["money"].clone()), (Value::Null, Value::Null));
        assert_eq!(asked(&cashier, Some(&own.id)).await.err().map(|refused| refused.status.as_u16()), Some(404));
        let mine = asked(&admin, Some(&own.id)).await.unwrap().1;
        assert_eq!((mine.thread, mine.money), (Some(own.id.clone()), None), "no cloud model: no money line");

        // The numbers: 2 at home, 1 in one's own cloud, 4 in the cloud.
        let sums = |deals: u64, input: u64, usd: u64, unpriced: u64| Sums {
            deals,
            tokens: Tokens { input, output: input / 2, cache_read: 0, cache_write: 0 },
            usd_micro: usd,
            unpriced,
            ..Sums::default()
        };
        let counted = [
            ("cloud".to_string(), sums(4, 4000, 3000, 1)),
            ("home".to_string(), sums(2, 2000, 0, 0)),
            ("mine".to_string(), sums(1, 1000, 100, 0)),
        ];
        let compare = Compare { provider: "openrouter".into(), model: "big".into(), title: "OpenRouter".into() };
        // A hand-written price: 1 $ the million in, 2 $ out: 3000 in and 1500 out are 6000 millionths.
        let price = Price {
            input: Some(1.0),
            output: Some(2.0),
            cache_read: None,
            cache_write: None,
            from: PriceSource::Manual,
        };
        let view = places_view(1, 2, None, &counted, Some((compare.clone(), Some(price))));
        let shares: Vec<(&str, u64, u64)> =
            view.places.iter().map(|share| (share.place, share.calls, share.percent)).collect();
        assert_eq!(shares, [("home", 2, 29), ("mine", 1, 14), ("cloud", 4, 57)]);
        assert_eq!(view.places.iter().map(|share| share.percent).sum::<u64>(), 100);
        assert_eq!(
            view.money,
            Some(Money { spent_usd_micro: 3100, unpriced: 1, compare: compare.clone(), saved_usd_micro: Some(5900) })
        );
        assert_eq!(places_view(1, 2, None, &counted, Some((compare, None))).money.unwrap().saved_usd_micro, None);
        assert_eq!(percents(&[1, 1, 1]), [34, 33, 33]);

        // The model to compare with: the smart one in someone else's cloud, priced by hand.
        router
            .pool
            .write("openrouter", "big", Some(&Written { input: Some(1.0), output: Some(2.0), ..Written::default() }))
            .unwrap();
        let profile = |model: &str, cloud: bool| BrainProfile {
            provider: "openrouter".into(),
            kind: crate::config::DialogProvider::OpenAi,
            title: "OpenRouter".into(),
            model: model.into(),
            cloud,
        };
        let profiles = BrainProfiles { fast: Some(profile("small", true)), smart: Some(profile("big", true)) };
        let (found, price) = compare_of(&router, &profiles).expect("a cloud model");
        assert_eq!((found.model.as_str(), price.and_then(|price| price.input)), ("big", Some(1.0)));
        let home_only = BrainProfiles { fast: Some(profile("small", false)), smart: None };
        assert!(compare_of(&router, &home_only).is_none());
    }

    #[test]
    fn reads_a_price_written_by_hand() {
        let body = |value: Value| value.as_object().cloned().unwrap();
        let full = written(&body(json!({"input": 3, "output": 15.5, "cacheRead": 0.3, "context": 200000}))).unwrap();
        assert_eq!(
            full,
            Some(Written {
                input: Some(3.0),
                output: Some(15.5),
                cache_read: Some(0.3),
                cache_write: None,
                context: Some(200000)
            })
        );
        assert_eq!(written(&body(json!({}))).unwrap(), None, "nothing: taken away");
        assert_eq!(written(&body(json!({"input": null, "output": null}))).unwrap(), None);
        assert!(written(&body(json!({"input": 3}))).is_err(), "the output's price too");
        assert!(written(&body(json!({"input": -1, "output": 1}))).is_err());
        assert!(written(&body(json!({"input": "3", "output": 1}))).is_err());
        assert!(written(&body(json!({"input": 1, "output": 1, "context": 1.5}))).is_err());
    }
}
