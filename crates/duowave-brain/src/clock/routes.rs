//! «Расписание» as one list (docs/plans/always-on.md, section 13): `/api/v1/clock/…`. The apps' rhythms, the delayed
//! commands, the agents' follow-ups and watches, the regular tasks: a line says who set it and when it runs next, with
//! «Выключить» and «Удалить». An offered task («Утренняя сводка», home-agent.md stage 9) stays off until the person
//! turns it on: it is not even written before that.
//!
//! Who sees what: an admin (`settings.edit`) sees and changes every line; whoever sees the home's connections
//! (`connectors.view`) sees the apps' rhythms, the delayed commands and the home's own; a person sees and changes the
//! timers of their own chain — their regular tasks, the watches they asked for. A delayed command is cancelled from
//! home, as by voice.

use std::sync::Arc;

use axum::extract::Path;
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::rhythm::{Days, When};
use super::{rows, Clock, NewTimer, Timer, TimerKind, TimerView};
use crate::core::identity::permissions::{CONNECTORS_VIEW, SETTINGS_EDIT, STATION_VIEW};
use crate::core::identity::policy::can;
use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::talk::chat::Chat;

crate::route_needs!(Arc<Clock>, Arc<Chat>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/clock/timers", get(list))
        .route("/api/v1/clock/timers/{id}", post(switch).delete(remove))
        .route("/api/v1/clock/timers/{id}/run", post(run))
        .route("/api/v1/clock/offers/{id}", post(take))
}

/// «Утренняя сводка»: the offer's id.
pub const MORNING: &str = "morning";

/// A task offered and not yet taken: «Включить» writes it, on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub task: String,
    pub rhythm: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Schedule {
    timers: Vec<TimerView>,
    offers: Vec<Offer>,
}

/// The person a caller is, for their own chain: `person-<id>`.
fn person_of(principal: &Principal) -> Option<String> {
    (principal.kind == PrincipalKind::User).then(|| format!("person-{}", principal.id))
}

/// Whether the line is the caller's own: a timer of their chain.
fn own(timer: &Timer, principal: &Principal) -> bool {
    person_of(principal).is_some_and(|person| timer.root == person || timer.owner == person)
}

/// The home's own lines: an app's rhythm, a delayed command, the system's.
fn homes(timer: &Timer) -> bool {
    timer.owner.starts_with(rows::APP_PREFIX) || timer.owner.starts_with(rows::DEVICE_PREFIX) || timer.owner == "system"
}

fn sees(timer: &Timer, principal: &Principal) -> bool {
    can(Some(principal), SETTINGS_EDIT)
        || own(timer, principal)
        || (homes(timer) && can(Some(principal), CONNECTORS_VIEW))
}

/// Whether the caller may switch or remove the line: an admin any, a person their own, a delayed command from home.
fn may_change(caller: &Caller, timer: &Timer) -> Result<(), ApiError> {
    let principal = caller.signed_in()?;
    if can(Some(principal), SETTINGS_EDIT) || own(timer, principal) {
        return Ok(());
    }
    if timer.executor.as_deref() == Some(rows::LATER) {
        caller.zone_at_least(Zone::Home)?;
        caller.permitted(STATION_VIEW)?;
        return Ok(());
    }
    Err(ApiError::forbidden(crate::tr!("Это расписание меняет администратор.")))
}

/// The tasks offered to this person that they have not taken.
fn offers_for(clock: &Clock, principal: &Principal) -> Vec<Offer> {
    let Some(person) = person_of(principal) else { return Vec::new() };
    let taken = clock
        .of_owner(&person)
        .iter()
        .any(|timer| timer.data.get("offer").and_then(|offer| offer.as_str()) == Some(MORNING));
    if taken {
        return Vec::new();
    }
    vec![Offer {
        id: MORNING.into(),
        title: crate::tr!("Утренняя сводка"),
        task: morning_task(),
        rhythm: super::rhythm_words(Some(&morning_rhythm())),
    }]
}

fn morning_rhythm() -> When {
    When::At { at: "08:00".into(), days: Days::Daily }
}

fn morning_task() -> String {
    crate::tr!(
        "Собери короткую сводку на утро: погода на сегодня, дела и встречи на день, что важного пришло за ночь. Коротко и по делу."
    )
}

async fn list(Uses(clock): Uses<Arc<Clock>>, caller: Caller) -> ApiResult<Schedule> {
    let principal = caller.signed_in()?;
    let seen: Vec<String> =
        clock.all().into_iter().filter(|timer| sees(timer, principal)).map(|timer| timer.id).collect();
    let timers = clock.views().into_iter().filter(|view| seen.contains(&view.id)).collect();
    Ok(ok(Schedule { timers, offers: offers_for(&clock, principal) }))
}

#[derive(Debug, Deserialize)]
struct SwitchBody {
    on: bool,
}

async fn switch(
    Uses(clock): Uses<Arc<Clock>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<SwitchBody>,
) -> ApiResult<TimerView> {
    let timer = clock.get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такого таймера нет.")))?;
    may_change(&caller, &timer)?;
    clock.switch_any(&id, body.on).map_err(ApiError::bad_request)?;
    let view = clock.views().into_iter().find(|view| view.id == id);
    view.map(ok).ok_or_else(|| ApiError::not_found(crate::tr!("Такого таймера нет.")))
}

/// «Запустить сейчас»: the line runs at once, as at its time.
async fn run(Uses(clock): Uses<Arc<Clock>>, caller: Caller, Path(id): Path<String>) -> ApiResult<bool> {
    let timer = clock.get(&id).ok_or_else(|| ApiError::not_found(crate::tr!("Такого таймера нет.")))?;
    may_change(&caller, &timer)?;
    clock.run_now(&id, crate::utils::time::now_ms()).map_err(ApiError::bad_request)?;
    Ok(ok(true))
}

async fn remove(Uses(clock): Uses<Arc<Clock>>, caller: Caller, Path(id): Path<String>) -> ApiResult<bool> {
    let Some(timer) = clock.get(&id) else { return Ok(ok(false)) };
    may_change(&caller, &timer)?;
    clock.remove_any(&id).map(ok).map_err(ApiError::bad_request)
}

/// «Включить» on an offered task: written for this person, on, in their general chat.
async fn take(
    Uses(clock): Uses<Arc<Clock>>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<TimerView> {
    let principal = caller.signed_in()?;
    let person =
        person_of(principal).ok_or_else(|| ApiError::forbidden(crate::tr!("Это предложение для человека.")))?;
    if id != MORNING || offers_for(&clock, principal).is_empty() {
        return Err(ApiError::not_found(crate::tr!("Такого предложения нет.")));
    }
    let thread = chat.main_of(principal)?.id;
    let timer = NewTimer {
        title: crate::tr!("Утренняя сводка"),
        data: json!({ "offer": MORNING, "thread": thread }),
        root: person.clone(),
        ..NewTimer::every(
            &person,
            &crate::inbox::keys::thread(&thread),
            TimerKind::Every,
            morning_rhythm(),
            &morning_task(),
        )
    };
    let timer = clock.set(timer).map_err(ApiError::bad_request)?;
    let view = clock.views().into_iter().find(|view| view.id == timer.id);
    view.map(created).ok_or_else(|| ApiError::not_found(crate::tr!("Такого таймера нет.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::user_principal;
    use crate::core::identity::roles::Role;
    use crate::inbox::Inbox;
    use crate::storage::Db;

    fn clock() -> Arc<Clock> {
        let db = Arc::new(Db::memory());
        Clock::new(db.clone(), Inbox::new(db, false), Arc::new(|| chrono_tz::Europe::Moscow), Arc::new(|| true))
    }

    /// «Утренняя сводка» is offered to a person until they take it; a person sees their own timers and the home's, not
    /// another person's.
    #[test]
    fn offers_the_morning_summary_once_and_shows_a_person_their_own() {
        let clock = clock();
        let anna = user_principal("anna", "Анна", Role::Member, None);
        let boris = user_principal("boris", "Борис", Role::Member, None);
        assert_eq!(offers_for(&clock, &anna)[0].id, MORNING);
        let timer = clock
            .set(NewTimer {
                data: json!({ "offer": MORNING }),
                root: "person-anna".into(),
                ..NewTimer::every("person-anna", "thread-t1", TimerKind::Every, morning_rhythm(), &morning_task())
            })
            .unwrap();
        assert!(offers_for(&clock, &anna).is_empty(), "taken");
        assert_eq!(offers_for(&clock, &boris).len(), 1, "still offered to another");
        assert!(sees(&timer, &anna) && !sees(&timer, &boris));
        assert_eq!(timer.next_at.map(|next| next > 0), Some(true));
    }
}
