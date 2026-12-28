//! The routes of the board of «Проекты» (docs/plans/projects-board.md, §12). They stand here, beside the works'
//! routes, because the card shows its works as the page «Работы» does (`routes::Shelf`).
//!
//! - `GET /api/v1/board` → `{rows}`: every piece of work under way the caller sees, a row each (`board::rows`).
//! - `GET /api/v1/board/{row}` → the card: the row, the plan, the current work and the others under way, the chips of
//!   who can lead, the results, the count of files in `output`, the rule line, and what the caller may do (`can`).
//! - `POST /api/v1/board/{row}/do {action, to?, rule?, on?}` → the card again: `pause`, `resume`, `lead`, `rule`,
//!   `promote`.
//!
//! **Rights** (§12): a row as its thread or its task is seen. Pausing and changing the leader: who began the work, the
//! leader when a person, the one who made the project, or an admin. Switching a rule so that nothing is asked: an admin
//! only, by a tap, never by voice, an agent or an app (§5).

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::Path;
use axum::routing::{get, post};
use axum::Router;
use serde::Serialize;
use serde_json::{json, Value};

use super::board::{self, Reader, Row, RowKind};
use super::chat::{owner_of, Chat};
use super::routes::{Shelf, WorkItem};
use super::systems::agent_titles;
use super::threads::{Field, Thread};
use super::works::{made, Work};
use super::{Parts, TalkLayer};
use crate::core::identity::permissions::use_of;
use crate::core::identity::{Principal, Role};
use crate::memory::MemoryService;
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Uses};
use crate::skills::capabilities::CapabilityName;
use crate::utils::time::now_ms;

crate::route_needs!(Parts, Arc<TalkLayer>, Arc<Chat>, Arc<MemoryService>, Arc<crate::clock::Clock>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/board", get(board_rows))
        .route("/api/v1/board/{row}", get(board_card))
        .route("/api/v1/board/{row}/do", post(board_do))
}

/// The results shown at most (R1): the panel shows six and «Ещё N».
const RESULTS_MOST: usize = 60;

/// A chip of «Кто ведёт» (C3, §7).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chip {
    /// `agent:<id>`, `system:<id>`, `person:<id>`.
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub mark: String,
    /// Ready now: an agent away stands dimmed.
    pub ready: bool,
    /// It leads now.
    pub leads: bool,
}

/// A thing the works made (R1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub at: u64,
    pub work: String,
    pub work_title: String,
}

/// «Открыть папку · 14 файлов» (R1): the project's `output`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Files {
    pub address: String,
    pub count: usize,
}

/// The timer of the card (§5 and §9): a task's own one heads the rule line with its title and switches the timer; a
/// project's `every` one shows its rhythm and makes the line «Напоминать вслух» (`aloud`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerLine {
    pub id: String,
    pub title: String,
    /// `own` — set by the agent in this task; `every` — the project's rhythm.
    pub kind: &'static str,
    pub on: bool,
    /// «Каждый день в 08:00».
    pub rhythm: String,
}

/// What the caller may do with the row.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanDo {
    pub pause: bool,
    pub resume: bool,
    pub stop: bool,
    pub lead: bool,
    /// Turn a rule back on (asking again): who may lead.
    pub rule_on: bool,
    /// Switch a rule so that nothing is asked: an admin only.
    pub rule_off: bool,
    pub promote: bool,
    pub share: bool,
    pub unshare: bool,
}

/// The card of a row (§12).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Card {
    row: Row,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<super::plans::Plan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    work: Option<WorkItem>,
    /// The other works under way (C8).
    others: Vec<WorkItem>,
    leaders: Vec<Chip>,
    results: Vec<Made>,
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<Files>,
    /// The rule line (C7, §5): the project's or the task's rules; none — the home's own rights decide.
    #[serde(skip_serializing_if = "Option::is_none")]
    rules: Option<Value>,
    /// The task's own timer, else the project's `every` one (§9).
    #[serde(skip_serializing_if = "Option::is_none")]
    timer: Option<TimerLine>,
    /// The week of the project's `every` timer (§9): the kit's card, `tiles` a day each and «5 из 7».
    #[serde(skip_serializing_if = "Option::is_none")]
    week: Option<Value>,
    can: CanDo,
}

pub(super) fn signed_in(caller: &Caller) -> Result<Principal, ApiError> {
    Ok(caller.permitted(&use_of(CapabilityName::Chat))?.clone())
}

pub(super) fn reader_of(principal: &Principal) -> Reader {
    Reader { id: owner_of(principal), name: principal.name.clone(), admin: principal.role == Some(Role::Admin) }
}

/// The home's people who may lead or answer: active, not guests. Their ids and names.
fn people(chat: &Chat) -> Vec<(String, String)> {
    chat.db()
        .with(|c| {
            let mut statement = c.prepare(
                "SELECT id, name FROM users WHERE status = 'active' AND role != 'guest' ORDER BY created_at",
            )?;
            let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
}

async fn board_rows(Uses(talk): Uses<Arc<TalkLayer>>, Uses(chat): Uses<Arc<Chat>>, caller: Caller) -> ApiResult<Value> {
    let principal = signed_in(&caller)?;
    let reader = reader_of(&principal);
    let named: HashMap<String, String> = people(&chat).into_iter().collect();
    let rows = board::rows(&talk, &reader, chat.threads_of(&principal)?, &|id| named.get(id).cloned());
    // Several people (§10): «Общий проект» in «Новый проект» shows only then.
    Ok(ok(json!({ "rows": rows, "many": named.len() > 1 })))
}

/// A row by its id, as the caller sees it: a project's thread, or a task's work. The answer of one lookup, never kept:
/// its size does not matter.
#[allow(clippy::large_enum_variant)]
enum Found {
    Project(Thread),
    Task(Work),
}

fn found(talk: &TalkLayer, chat: &Chat, principal: &Principal, row: &str) -> Result<Found, ApiError> {
    if let Some(id) = board::task_work(row) {
        let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
        let work = board::work_of_row(talk, id, &asking).filter(|work| board::sees_task(work, &reader_of(principal)));
        return work.map(Found::Task).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)));
    }
    Ok(Found::Project(chat.own_project(principal, row)?))
}

async fn board_card(
    Uses(parts): Uses<Parts>,
    Uses(chat): Uses<Arc<Chat>>,
    caller: Caller,
    Path(row): Path<String>,
) -> ApiResult<Card> {
    let principal = signed_in(&caller)?;
    let found = found(&parts.talk, &chat, &principal, &row)?;
    Ok(ok(card(&parts, &chat, &caller, &principal, found)))
}

/// The card of a task's run, for the task's own page (talk/task_routes.rs).
pub(super) fn card_of_run(parts: &Parts, chat: &Chat, caller: &Caller, principal: &Principal, run: Work) -> Card {
    card(parts, chat, caller, principal, Found::Task(run))
}

fn card(parts: &Parts, chat: &Chat, caller: &Caller, principal: &Principal, found: Found) -> Card {
    let talk = &parts.talk;
    let reader = reader_of(principal);
    let people = people(chat);
    let named: HashMap<String, String> = people.iter().cloned().collect();
    let name_of = |id: &str| named.get(id).cloned();
    talk.settle();
    let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
    let (row, works, thread) = match found {
        Found::Project(thread) => {
            let works = board::works_of_thread(talk, &thread.id);
            (board::project_row(talk, &reader, &thread, &works, &asking, &name_of), works, Some(thread))
        }
        Found::Task(work) => (board::task_row(talk, &reader, &work, &asking), vec![work], None),
    };
    let current = row.work.as_deref().and_then(|id| works.iter().find(|work| work.id == id)).cloned();
    let shelf = Shelf::new(parts, caller);
    let others: Vec<WorkItem> = works
        .iter()
        .filter(|work| Some(work.id.as_str()) != row.work.as_deref() && board::under_way(work, &asking))
        .cloned()
        .map(|work| shelf.item(work))
        .collect();
    let leaders = chips(talk, thread.as_ref(), current.as_ref(), &people, &name_of);
    let results = results(&works);
    let files = thread.as_ref().and_then(Thread::folder_name).and_then(|project| {
        let count = chat.files()?.output_count(&project)?;
        Some(Files { address: format!("files/project/{project}/output"), count })
    });
    let rules = match &thread {
        Some(thread) => thread.rules.clone(),
        None => current.as_ref().and_then(|work| work.rules.clone()),
    };
    let in_project = thread.is_none() && works.iter().any(|work| talk.project_of(work).is_some());
    let can = can_do(talk, &reader, thread.as_ref(), current.as_ref(), &row, people.len() > 1, in_project);
    let own = current.as_ref().and_then(|work| talk.work_timer(&work.id));
    let every = thread.as_ref().and_then(|thread| talk.thread_timer(&thread.id));
    let week =
        every.as_ref().and_then(|timer| super::on_time::week_card(timer, &works, now_ms(), super::chat::home_zone()));
    let timer = match (own, every) {
        (Some(timer), _) => Some(timer_line(timer, "own")),
        (None, Some(timer)) => Some(timer_line(timer, "every")),
        (None, None) => None,
    };
    Card {
        plan: current.as_ref().and_then(|work| work.plan.clone()),
        work: current.map(|work| shelf.item(work)),
        row,
        others,
        leaders,
        results,
        files,
        rules,
        timer,
        week,
        can,
    }
}

fn timer_line(timer: crate::clock::Timer, kind: &'static str) -> TimerLine {
    TimerLine {
        rhythm: crate::clock::rhythm_title(timer.rhythm.as_ref()),
        id: timer.id,
        title: timer.title,
        kind,
        on: timer.enabled,
    }
}

/// The chips of «Кто ведёт» (§7): for a project tied to a work folder, the folder's agents; else the home's agents in
/// their order, each named as «Кто берёт задачи» names it («Агент», «Простой агент», a linked one by its own name) —
/// never the character, who is the face and leads nothing (the hand check of 11.12, finding 26). Two of one name are
/// told apart by where they are. While a work is under way, its leader and the takers its hand-over reaches
/// (`TalkLayer::takers_of`, the list `/works/{id}/hand` returns) — no other. In a shared project, the people after them.
fn chips(
    talk: &TalkLayer,
    thread: Option<&Thread>,
    current: Option<&Work>,
    people: &[(String, String)],
    name_of: &dyn Fn(&str) -> Option<String>,
) -> Vec<Chip> {
    let leads = thread
        .and_then(|thread| thread.leader.clone())
        .or_else(|| current.map(|work| board::leader_of_work(talk, work).id));
    let mut chips = Vec::new();
    let folder = thread.and_then(|thread| thread.work_folder.clone());
    let under_way = current.filter(|work| work.going() || work.state.queued() || work.state.paused());
    if let Some(work) = under_way {
        // A work under way: who leads it, then whom the hand-over can give it to — the one list `/works/{id}/hand`
        // returns, so a chip is never a leader the hand-over cannot reach (the hand check of 11.12, finding 28).
        let listed = talk.listed_agents();
        let titles = agent_titles(&listed);
        let title_of = |id: &str, title: String| {
            listed
                .iter()
                .zip(&titles)
                .find(|(agent, _)| agent.id == id)
                .map(|(_, title)| title.clone())
                .unwrap_or(title)
        };
        let now = board::leader_of_work(talk, work);
        let takers = talk.takers_of(work).into_iter().map(|taker| (taker.id, taker.title));
        for (key, title) in std::iter::once((now.mark.clone(), now.title.clone())).chain(takers) {
            let kind = if listed.iter().any(|agent| agent.id == key) { "agent" } else { "system" };
            let id = format!("{kind}:{key}");
            if chips.iter().any(|chip: &Chip| chip.mark == key) {
                continue;
            }
            chips.push(Chip {
                leads: id == now.id,
                id,
                kind,
                title: title_of(&key, title),
                ready: listed.iter().find(|agent| agent.id == key).is_none_or(|agent| agent.ready),
                mark: key,
            });
        }
    } else if folder.is_some() {
        let agents = talk.folders().and_then(|folders| folders.giving()).map(|port| port.agents()).unwrap_or_default();
        for (id, title) in agents {
            let id = format!("system:{id}");
            chips.push(Chip {
                leads: leads.as_deref() == Some(id.as_str()),
                mark: id[7..].to_string(),
                id,
                kind: "system",
                title,
                ready: true,
            });
        }
    } else {
        let listed = talk.listed_agents();
        for (agent, title) in listed.iter().zip(agent_titles(&listed)) {
            let id = format!("agent:{}", agent.id);
            chips.push(Chip {
                leads: leads.as_deref() == Some(id.as_str()),
                id,
                kind: "agent",
                title,
                mark: agent.id.clone(),
                ready: agent.ready,
            });
        }
    }
    if thread.is_some_and(Thread::shared) {
        for (id, name) in people {
            let leader = format!("person:{id}");
            let title = name_of(id).unwrap_or_else(|| name.clone());
            let mark = title.chars().next().map(|letter| letter.to_uppercase().collect()).unwrap_or_default();
            chips.push(Chip {
                leads: leads.as_deref() == Some(leader.as_str()),
                id: leader,
                kind: "person",
                title,
                mark,
                ready: true,
            });
        }
    }
    chips
}

/// The things the works made, the newest first (R1): not their cards, which are the card's.
fn results(works: &[Work]) -> Vec<Made> {
    let mut things: Vec<Made> = works
        .iter()
        .flat_map(|work| {
            work.made.iter().filter(|thing| thing.kind != made::CARD).map(|thing| Made {
                kind: thing.kind.clone(),
                id: thing.id.clone(),
                title: thing.title.clone(),
                at: thing.at,
                work: work.id.clone(),
                work_title: work.title.clone(),
            })
        })
        .collect();
    things.sort_by_key(|thing| std::cmp::Reverse(thing.at));
    things.truncate(RESULTS_MOST);
    things
}

/// Who may pause and change the leader (§12): who began the work, the leader when a person, the one who made the
/// project, the owner of a project of one's own, or an admin.
pub(super) fn may_lead(reader: &Reader, thread: Option<&Thread>, current: Option<&Work>) -> bool {
    if reader.admin {
        return true;
    }
    let began =
        current.and_then(|work| work.origin.who.as_deref()).is_some_and(|who| who == reader.name || who == reader.id);
    let Some(thread) = thread else { return began || current.is_some_and(|work| work.origin.who.is_none()) };
    let leads = thread.leader.as_deref().and_then(|leader| leader.strip_prefix("person:")) == Some(reader.id.as_str());
    let made = thread.made_by.as_deref() == Some(reader.id.as_str());
    let own = !thread.shared() && thread.owner == reader.id;
    began || leads || made || own
}

/// What the reader may do with the row. `many`: the home has several people; with one, sharing does not show (§10).
/// `in_project`: a task that is in a project already, so none is made of it.
fn can_do(
    talk: &TalkLayer,
    reader: &Reader,
    thread: Option<&Thread>,
    current: Option<&Work>,
    row: &Row,
    many: bool,
    in_project: bool,
) -> CanDo {
    let lead = may_lead(reader, thread, current);
    let paused = row.paused || current.is_some_and(|work| work.state.paused());
    let pausable = match thread {
        Some(thread) => !paused && board::works_of_thread(talk, &thread.id).iter().any(|work| talk.can_pause(work)),
        None => current.is_some_and(|work| talk.can_pause(work)),
    };
    let shared = thread.is_some_and(Thread::shared);
    CanDo {
        pause: lead && pausable,
        resume: lead
            && (row.paused || current.is_some_and(|work| work.state.paused() && !TalkLayer::keeps_a_gate(work))),
        stop: lead
            && current.is_some_and(|work| {
                (work.going() || work.state.queued() || TalkLayer::waits_for_person(work)) && talk.can_stop(work)
            }),
        lead,
        rule_on: lead,
        rule_off: reader.admin,
        promote: lead && row.kind == RowKind::Task && !in_project,
        share: many && thread.is_some_and(|thread| !shared && thread.owner == reader.id),
        unshare: shared
            && (reader.admin || thread.and_then(|thread| thread.made_by.as_deref()) == Some(reader.id.as_str())),
    }
}

/// `POST /api/v1/board/{row}/do`.
async fn board_do(
    Uses(parts): Uses<Parts>,
    Uses(chat): Uses<Arc<Chat>>,
    Uses(clock): Uses<Arc<crate::clock::Clock>>,
    caller: Caller,
    Path(row): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<Card> {
    let principal = signed_in(&caller)?;
    let reader = reader_of(&principal);
    let talk = parts.talk.clone();
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let found = found(&talk, &chat, &principal, &row)?;
    let (thread, current) = match &found {
        Found::Project(thread) => {
            let works = board::works_of_thread(&talk, &thread.id);
            let asking: Vec<String> = talk.waiting().into_iter().map(|work| work.id).collect();
            (Some(thread.clone()), board::current(&works, &asking).cloned())
        }
        Found::Task(work) => (None, Some(work.clone())),
    };
    if !may_lead(&reader, thread.as_ref(), current.as_ref()) {
        return Err(ApiError::forbidden(crate::tr!(works::only_one_who)));
    }
    let who = crate::course::person(&reader.id);
    let said = crate::course::How::Said;
    let found = match (action.as_str(), found) {
        ("pause", Found::Project(thread)) => {
            let thread = chat.set_field(&principal, &thread.id, Field::Paused(Some(now_ms())), said)?;
            talk.pause_project_works(&thread.id, &who);
            Found::Project(thread)
        }
        ("resume", Found::Project(thread)) => {
            let thread = chat.set_field(&principal, &thread.id, Field::Paused(None), said)?;
            talk.resume_project_works(&thread.id, &who);
            Found::Project(thread)
        }
        ("pause", Found::Task(work)) => {
            let paused = talk.pause_work(&work.id, &who, false).map_err(ApiError::conflict)?;
            talk.button_acted(&super::routes::typed(&caller), &work, crate::sense::Act::Pause);
            Found::Task(paused)
        }
        ("resume", Found::Task(work)) => {
            let resumed = talk.resume_work(&work.id, &who).map_err(ApiError::conflict)?;
            talk.button_acted(&super::routes::typed(&caller), &work, crate::sense::Act::Resume);
            Found::Task(resumed)
        }
        ("lead", found) => lead(&talk, &chat, &caller, &principal, found, current.as_ref(), &body).await?,
        ("rule", found) if body.get("rule").and_then(Value::as_str) == Some(TIMER_RULE) => {
            own_timer(&talk, &chat, &clock, &principal, found, current.as_ref(), &body)?
        }
        ("rule", found) => rule(&talk, &chat, &principal, &reader, found, &body)?,
        ("promote", Found::Task(work)) => Found::Project(chat.promote(&principal, &work.id)?),
        _ => return Err(ApiError::field("action", crate::tr!(works::no_such_action))),
    };
    Ok(ok(card(&parts, &chat, &caller, &principal, found)))
}

/// `lead {to}` (§7): a project's leader for the works to come; with a work under way and an agent's or a system's
/// chip, today's hand-over of it (its plan carried). A person's chip hands no work over: it changes who answers.
async fn lead(
    talk: &Arc<TalkLayer>,
    chat: &Chat,
    caller: &Caller,
    principal: &Principal,
    found: Found,
    current: Option<&Work>,
    body: &Value,
) -> Result<Found, ApiError> {
    let to = body.get("to").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    let (kind, key) = to.split_once(':').unwrap_or_default();
    let known = matches!(kind, "agent" | "system" | "person") && !key.is_empty();
    if !to.is_empty() && !known {
        return Err(ApiError::field("to", crate::tr!(works::no_such_leader)));
    }
    if kind == "person" && !matches!(&found, Found::Project(thread) if thread.shared()) {
        return Err(ApiError::field("to", crate::tr!(works::person_leads_only)));
    }
    let going = current.filter(|work| work.going() || work.state.queued() || work.state.paused());
    if let (Some(work), "agent" | "system") = (going, kind) {
        let now = board::leader_of_work(talk, work);
        if now.id != to {
            let origin = super::routes::typed(caller);
            talk.hand(origin, &work.id, Some(key), false).await.map_err(|refusal| {
                ApiError::conflict(refusal.for_person(super::pack::of(talk.lang(crate::core::origin::COMPUTER))))
            })?;
        }
    }
    Ok(match found {
        Found::Project(thread) => {
            let leader = (!to.is_empty()).then_some(to);
            Found::Project(chat.set_field(principal, &thread.id, Field::Leader(leader), crate::course::How::Said)?)
        }
        Found::Task(work) => Found::Task(talk.works().get(&work.id).unwrap_or(work)),
    })
}

/// The rule line's own timer (§5): `rule {rule: "timer", on}` switches the timer the agent set in the current work.
const TIMER_RULE: &str = "timer";

/// `rule {rule: "timer", on}` (§5, §9): the timer an agent set in the current work, on or off. Who may lead switches
/// it; the switch is written as the line's rule `timer` (`audit_log`, `work.rule`).
fn own_timer(
    talk: &TalkLayer,
    chat: &Chat,
    clock: &crate::clock::Clock,
    principal: &Principal,
    found: Found,
    current: Option<&Work>,
    body: &Value,
) -> Result<Found, ApiError> {
    let on = body.get("on").and_then(Value::as_bool).ok_or_else(|| ApiError::field("on", "on: true or false"))?;
    let work = current.ok_or_else(|| ApiError::conflict(crate::tr!(works::this_row_has)))?;
    let timer = talk.work_timer(&work.id).ok_or_else(|| ApiError::conflict(crate::tr!(always_on::there_is_no_such)))?;
    clock.switch_any(&timer.id, on).map_err(ApiError::conflict)?;
    let thread = match &found {
        Found::Project(thread) => Some(thread.id.as_str()),
        Found::Task(_) => None,
    };
    super::rules_line::audit(chat.db(), principal, thread, Some(&work.id), TIMER_RULE, on);
    Ok(found)
}

/// `rule {rule, on}` (§5): one rule of the project's or the task's line. Off — nothing asked — an admin's only.
fn rule(
    talk: &TalkLayer,
    chat: &Chat,
    principal: &Principal,
    reader: &Reader,
    found: Found,
    body: &Value,
) -> Result<Found, ApiError> {
    let name = body.get("rule").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    if !super::rules_line::known(&name) {
        return Err(ApiError::field("rule", crate::tr!(works::no_such_rule)));
    }
    let on = body.get("on").and_then(Value::as_bool).ok_or_else(|| ApiError::field("on", "on: true or false"))?;
    if super::rules_line::asks(&name) && !on && !reader.admin {
        return Err(ApiError::forbidden(crate::tr!(works::only_admin_can)));
    }
    let set = |rules: Option<Value>| {
        let mut rules = rules.filter(Value::is_object).unwrap_or_else(|| json!({}));
        rules[name.as_str()] = json!(on);
        rules
    };
    let changed = match found {
        Found::Project(thread) => {
            let rules = set(thread.rules.clone());
            let thread = chat.set_field(principal, &thread.id, Field::Rules(Some(rules)), crate::course::How::Said)?;
            super::rules_line::audit(chat.db(), principal, Some(&thread.id), None, &name, on);
            Found::Project(thread)
        }
        Found::Task(work) => {
            let rules = set(work.rules.clone());
            let changed = talk.set_work_rules(&work.id, rules).unwrap_or(work);
            super::rules_line::audit(chat.db(), principal, None, Some(&changed.id), &name, on);
            Found::Task(changed)
        }
    };
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::super::threads::{self, ThreadKind};
    use super::*;

    fn thread(owner: &str, made_by: Option<&str>, leader: Option<&str>) -> Thread {
        Thread {
            id: "t-1".into(),
            kind: ThreadKind::Project,
            owner: owner.into(),
            title: "Ремонт".into(),
            folder: Some("Projects/Ремонт".into()),
            archived: false,
            created_at: 0,
            updated_at: 0,
            sub: None,
            leader: leader.map(str::to_string),
            rules: None,
            paused_at: None,
            work_folder: None,
            made_by: made_by.map(str::to_string),
        }
    }

    fn reader(id: &str, admin: bool) -> Reader {
        Reader { id: id.into(), name: format!("name-{id}"), admin }
    }

    #[test]
    fn who_may_lead_a_project() {
        let shared = thread(threads::HOUSEHOLD, Some("u-1"), Some("person:u-2"));
        assert!(may_lead(&reader("u-1", false), Some(&shared), None), "who made it");
        assert!(may_lead(&reader("u-2", false), Some(&shared), None), "the person who leads");
        assert!(!may_lead(&reader("u-3", false), Some(&shared), None), "another person");
        assert!(may_lead(&reader("u-3", true), Some(&shared), None), "an admin");
        let own = thread("u-3", None, None);
        assert!(may_lead(&reader("u-3", false), Some(&own), None), "one's own project");
    }

    /// The hand check of 11.12, finding 26: «Кто ведёт» showed two chips both «ГЛаДОС (демо)», «этот компьютер» and
    /// «хаб». The chips name the agents as «Кто берёт задачи» does, never the character.
    #[test]
    fn the_leader_chips_name_the_agents_not_the_character() {
        use super::super::systems::{called_aside, ListedAgent};
        let agent = |id: &str, title: &str, kind: &'static str| ListedAgent {
            id: id.into(),
            title: title.into(),
            kind,
            ready: true,
            computer: kind != "simple",
        };
        let listed = [agent("agent-a", "Агент", "box"), agent("agent-s", "Простой агент", "simple")];
        assert_eq!(agent_titles(&listed), ["Агент", "Простой агент"]);
        let twins = [agent("agent-a", "Агент", "box"), agent("agent-t", "Агент", "turbo")];
        assert_eq!(agent_titles(&twins), ["Агент · этот компьютер", "Агент · Турбо"], "one name, told apart by place");
        // One the home has no more is named too, by the word for it: an id is no name.
        assert_eq!(called_aside("agent-0123456789ab").as_deref(), Some("Агент"));
        assert_eq!(called_aside("workshop").as_deref(), Some("Мастерская"));
        assert_eq!(called_aside("touch").as_deref(), Some("ScreenWave"));
        assert_eq!(called_aside("bb"), None);
    }
}
