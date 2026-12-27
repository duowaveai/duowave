//! A task's talk as its page draws it (docs/plans/task-threads.md, sections 2 and 14).
//!
//! `GET /api/v1/talk/tasks/{task}/messages?before=&limit=` → `{lines, steps, more, kept, card, draft?, placed?, sheet?}`:
//! the task's lines in time order, those of the chat and those said inside it, the newest first page; `steps` are the
//! entries of its runs' plans done in that time, for the panel to put between the lines; `card` is its last run's as
//! «Сейчас» draws it, with the question it asks, `draft` and `placed` the thing of the Workshop it makes, as the chat's
//! card has them: a key it waits for is given on the task's page too; `sheet` is the sheet of that question while it
//! waits, taken out of the lines: the page shows it above them.
//!
//! A run's line is drawn here as `run`: whole, with the words of its end and what it made. The rows of tasks, a task's
//! page and what is done with it are the talk's own (`talk/task_routes.rs`).

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::get;
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::chat::{draft_of, drop_empty, placed_of, run_ended, DraftCard, Drawer, LineCard, LineView};
use super::{card_handed, origin_of, Beside, Client, ClientCard};
use crate::bus::Bus;
use crate::core::identity::permissions::use_of;
use crate::platform::http::{ok, ApiError, ApiResult, Caller, Uses};
use crate::plugins::workshop::Workshop;
use crate::skills::capabilities::CapabilityName;
use crate::skills::SkillsService;
use crate::stations::StationsService;
use crate::talk::chat::{names_a_rule, Chat};
use crate::talk::folder::answer_of;
use crate::talk::result_view::ResultView;
use crate::talk::tasks::{steps_of, Run, Step, Tasks, Whole};
use crate::talk::threads::{self, Message, Who};
use crate::talk::works::Work;
use crate::talk::TalkLayer;

crate::route_needs!(Arc<Chat>, Arc<TalkLayer>, Arc<Workshop>, Arc<StationsService>, Arc<SkillsService>, Arc<Bus>);

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new().route("/api/v1/talk/tasks/{task}/messages", get(messages))
}

/// The lines of a page when none are asked for.
const PAGE: usize = 60;

#[derive(Debug, Default, Deserialize)]
struct Wanted {
    before: Option<i64>,
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct Talk {
    lines: Vec<LineView>,
    steps: Vec<Step>,
    /// Older lines are there.
    more: bool,
    /// The words are kept now (the memory is on and not paused).
    kept: bool,
    card: ClientCard,
    #[serde(skip_serializing_if = "Option::is_none")]
    draft: Option<DraftCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    placed: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheet: Option<LineView>,
}

#[allow(clippy::too_many_arguments)]
async fn messages(
    Uses(chat): Uses<Arc<Chat>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    Uses(workshop): Uses<Arc<Workshop>>,
    Uses(stations): Uses<Arc<StationsService>>,
    Uses(skills): Uses<Arc<SkillsService>>,
    Uses(bus): Uses<Arc<Bus>>,
    caller: Caller,
    Path(task): Path<String>,
    Query(wanted): Query<Wanted>,
) -> ApiResult<Talk> {
    let principal = caller.permitted(&use_of(CapabilityName::Chat))?.clone();
    let gone = || ApiError::not_found(crate::tr!(services::there_is_no_such));
    let mut tasks = Tasks::new(&talk, &principal).ok_or_else(gone)?;
    let Whole { runs, current, .. } = tasks.one(&task).filter(|whole| whole.row.talk).ok_or_else(gone)?;

    let limit = wanted.limit.unwrap_or(PAGE).clamp(1, 200);
    let mut found = chat.lines_of_task(&task, wanted.before, limit + 1)?;
    let more = found.len() > limit;
    found.drain(..usize::from(more));
    found.retain(|line| !asks_by_sheet(line));

    let client = Client::asked(&caller, &bus, &talk);
    let by = Drawer {
        chat: &chat,
        talk: &talk,
        workshop: &workshop,
        stations: &stations,
        timers: &skills.timers,
        principal: &principal,
        client: &client,
    };
    let sheet = waiting_sheet(&by, &chat, &current);
    if let Some(sheet) = &sheet {
        found.retain(|line| line.id != sheet.id);
    }
    let mut lines = by.draw(&found);
    let ended: Vec<String> = lines.iter().filter_map(|line| run_ended(line).map(str::to_string)).collect();
    let mut made = tasks.made_by(&ended, false);
    let listed = tasks.runs(&runs);
    for line in &mut lines {
        as_run(line, &runs, &listed, &mut made);
    }
    if wanted.before.is_none() && talk.may_give_anywhere(&origin_of(&caller)) {
        if let (Some(line), Some(last)) = (lines.last_mut(), found.last()) {
            line.give = answered_quickly(last) && chat.phrase_of(&task, last.id).is_some();
        }
    }

    drop_empty(&found, &mut lines, &client);

    // The steps of the stretch of time this page is of: to its end, or to the first line of the page after it.
    let until = wanted.before.and_then(|before| threads::line(chat.db(), before).ok().flatten()).map(|line| line.at);
    let from = if more { found.first().map_or(0, |line| line.at) } else { 0 };
    let steps = steps_of(chat.db(), &runs, from, until);

    let asking = talk.waiting().iter().any(|work| work.id == current.id);
    let handed = talk.handover_of(&current.id).is_some();
    let beside = if sheet.is_some() { Beside::Sheet } else { Beside::Card };
    let card = card_handed(&current, asking, talk.work_notes(&current), &client, handed, beside);
    let (draft, placed) = (draft_of(&workshop, &current), placed_of(&workshop, &current));
    Ok(ok(Talk { lines, steps, more, kept: chat.words_kept(), card, draft, placed, sheet }))
}

/// The line of a question with a sheet: the sheet is a line of its own and says the same whole. The chat draws the
/// task's row by this one.
fn asks_by_sheet(line: &Message) -> bool {
    let card = line.card.as_ref().filter(|card| card.get("kind").and_then(Value::as_str) == Some("work"));
    card.and_then(|card| card.get("sheet")).and_then(Value::as_bool) == Some(true)
}

/// The sheet of the question the last run waits with.
fn waiting_sheet(by: &Drawer<'_>, chat: &Chat, current: &Work) -> Option<LineView> {
    let last = threads::sheet_lines(chat.db(), &current.id).ok()?.pop()?;
    let drawn = by.draw(std::slice::from_ref(&last)).pop()?;
    matches!(&drawn.card, Some(LineCard::Sheet { asks: true, .. })).then_some(drawn)
}

/// A work's line in its task's own talk: the run, and at its end the whole of what it answered and made.
fn as_run(line: &mut LineView, runs: &[Work], listed: &[Run], made: &mut HashMap<String, Vec<ResultView>>) {
    let over = run_ended(line).is_some();
    let Some(LineCard::Work { work, then, asked, path, .. }) = &line.card else { return };
    let answer = runs.iter().find(|run| run.id == *work).filter(|_| over).and_then(answer_of);
    let its = listed.iter().find(|run| run.work == *work);
    let card = LineCard::Run {
        agent: its.map(|run| run.agent.clone()).unwrap_or_default(),
        place: its.and_then(|run| run.place),
        answer: answer.filter(|answer| answer != line.text.trim()),
        results: if over { made.remove(work.as_str()).unwrap_or_default() } else { Vec::new() },
        work: work.clone(),
        then: then.clone(),
        asked: *asked,
        path: path.clone(),
    };
    line.card = Some(card);
}

/// A question the home answered itself, by its model, a skill or an app: not a run's line, not our own words in answer
/// to a tap or to a command («На паузе: …»).
fn answered_quickly(line: &Message) -> bool {
    let of = |field: &str| line.meta.as_ref().and_then(|meta| meta.get(field)).and_then(Value::as_str);
    let thought = of("by").is_some() && !of("name").is_some_and(names_a_rule);
    line.who == Who::Character && thought && line.card.as_ref().is_none_or(|card| card.get("work").is_none())
}
