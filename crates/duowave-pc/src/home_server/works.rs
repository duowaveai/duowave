//! `/home/v1/works/*` (docs/plans/self-host.md, stage 2, 2.2; block В of docs/plans/router-and-works.md): this
//! computer's works in folders for its hub, over the home link, by the helpers' ability `works`. The hub begins a work
//! here and keeps its face — steps, questions, budget, deals, course — at home; the work runs here, in this computer's
//! folder, and what it tells waits in its numbered log (works/hub.rs) for the hub's next look. The letters are
//! [`Letter`]s (helpers/remote_works.rs). A hub hears only of its own works: another's, or one begun here, is answered
//! as if there were none.
//!
//! - `POST /home/v1/works/call` — a letter, its answer;
//! - `GET /home/v1/works/runs/{work}` → `{work, runs}`; `…/{n}/log?after=&limit=&trouble=&find=` → `{steps, next,
//!   going}`; `…/{n}/raw` — the run's file: a run's journal, read only when someone opens it at the hub.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Map, Value};

use super::serve::{allowed, Door, Needs};
use crate::helpers::contract::Ability;
use crate::helpers::remote_works::{Letter, Listed, ListedAgent, ListedFolder, Look, JOURNAL, PAGE, PATH};
use crate::platform::http::{ok, ApiError, ApiResult, Body, Caller, Provides, RouteState, Uses};
use crate::settings::SettingsService;
use crate::talk::folder::WorksPort;
use crate::works::{folders, FolderWorks, Record};

/// A look at the events reads at most this many works.
const LOOK_WORKS: usize = 64;

pub fn router<S>() -> Router<S>
where
    S: RouteState + Provides<Door> + Provides<Option<Arc<FolderWorks>>> + Provides<Arc<SettingsService>>,
{
    Router::new()
        .route(PATH, post(call))
        .route(&format!("{JOURNAL}/{{work}}"), get(runs))
        .route(&format!("{JOURNAL}/{{work}}/{{n}}/log"), get(log))
        .route(&format!("{JOURNAL}/{{work}}/{{n}}/raw"), get(raw))
}

/// Who the hub is: its link client, or its key at home.
pub fn hub_of(caller: &Caller) -> String {
    match (caller.link(), caller.principal()) {
        (Some(link), _) => format!("link:{}", link.client),
        (None, Some(principal)) => format!("key:{}", principal.id),
        _ => "here".to_string(),
    }
}

/// The works in folders here, for a caller the door lets in.
fn works_for(door: &Door, caller: &Caller, works: Option<Arc<FolderWorks>>) -> Result<Arc<FolderWorks>, ApiError> {
    allowed(door, caller, Needs::Ability(Ability::Works))?;
    works.ok_or_else(|| ApiError::unavailable(crate::tr!(works::this_computer_has)))
}

async fn call(
    Uses(door): Uses<Door>,
    Uses(works): Uses<Option<Arc<FolderWorks>>>,
    Uses(settings): Uses<Arc<SettingsService>>,
    caller: Caller,
    Body(letter): Body<Letter>,
) -> ApiResult<Value> {
    let works = works_for(&door, &caller, works)?;
    answer(&works, &settings, &hub_of(&caller), letter).map(ok)
}

/// The hub's work, or none for it.
fn mine(works: &FolderWorks, hub: &str, id: &str) -> Result<Record, ApiError> {
    works.hub_record(hub, id).ok_or_else(|| ApiError::not_found(crate::tr!(services::there_is_no_such)))
}

fn field(name: &str) -> ApiError {
    ApiError::field(name, crate::tr!(works::field_field_is, field = name))
}

/// This computer's work folders and agents, as a hub lists them: each folder with who does its works here.
pub fn listed(works: &FolderWorks, settings: &SettingsService) -> Listed {
    let setup = settings.get(&crate::router::who::WORK_SYSTEMS, None).unwrap_or_default();
    let folders = folders::offered(settings)
        .into_iter()
        .map(|folder| ListedFolder {
            system: crate::router::who::who_gets(&setup, None, Some(&folder.id)).to_string(),
            found: folder.found && !folder.hidden,
            id: folder.id,
            name: folder.name,
            names: folder.names,
        })
        .collect();
    let agents = WorksPort::agents(works).into_iter().map(|(id, title)| ListedAgent { id, title }).collect();
    Listed { folders, agents }
}

/// The answer to a letter of the hub `hub`: what the route gives, apart from the door's check.
pub fn answer(works: &FolderWorks, settings: &SettingsService, hub: &str, letter: Letter) -> Result<Value, ApiError> {
    let work = || -> Result<Record, ApiError> {
        let id = letter.work.as_deref().ok_or_else(|| field("work"))?;
        mine(works, hub, id)
    };
    let text = || letter.text.clone().unwrap_or_default();
    let done = |result: Result<(), String>| match result {
        Ok(()) => json!({}),
        Err(words) => json!({ "refused": words }),
    };
    Ok(match letter.verb.as_str() {
        "folders" => json!(listed(works, settings)),
        "start" => {
            let start = letter.start.clone().ok_or_else(|| field("start"))?;
            done(works.start_for_hub(hub, start, letter.word.clone()))
        }
        "add" => json!({ "added": works.add(&work()?.id, &text()) }),
        "again" => {
            let record = work()?;
            if let Some(word) = letter.word.clone() {
                works.set_word(&record.id, word);
            }
            let resume = letter.resume.clone().or(record.hub.map(|mark| mark.resume)).unwrap_or_default();
            done(works.again(&record.id, &text(), &resume))
        }
        "pushing" => {
            let record = work()?;
            if let Some(word) = letter.word.clone() {
                works.set_word(&record.id, word);
            }
            done(works.again_pushing(&record.id, &text()))
        }
        "switch" => {
            let set = letter.set.clone().ok_or_else(|| field("set"))?;
            done(works.switch_set(&work()?.id, &set))
        }
        "stop" => json!({ "stopped": works.stop(&work()?.id) }),
        "nudge" => {
            let record = work()?;
            if let Some(word) = letter.word.clone() {
                works.set_word(&record.id, word);
            }
            json!({ "nudged": works.nudge(&record.id) })
        }
        "signin" => json!({ "opened": works.open_signin(&work()?.id) }),
        "told" => {
            let record = work()?;
            json!({ "told": works.told_of(&record), "changes": works.changes_of(&record.id) })
        }
        "dealt" => {
            let record = work()?;
            let (run, deal) = (letter.run.ok_or_else(|| field("run"))?, letter.deal.ok_or_else(|| field("deal"))?);
            works.dealt(&record.id, run, deal);
            json!({})
        }
        "confirm" => {
            let folder = letter.folder.clone().ok_or_else(|| field("folder"))?;
            json!({ "done": works.confirm(&folder, letter.yes.unwrap_or(false)) })
        }
        "events" => {
            let mut looks = Map::new();
            for (id, after) in letter.since.iter().take(LOOK_WORKS) {
                let look = match works.hub_record(hub, id) {
                    None => Look::default(),
                    Some(record) => {
                        let (events, last, more) = works.hubs.since(&record.id, *after, PAGE);
                        let going = works.going_of(&record.id).is_some();
                        Look::of(events, last, going, works.doing(&record.id), more)
                    }
                };
                looks.insert(id.clone(), json!(look));
            }
            json!({ "works": looks })
        }
        other => return Err(ApiError::bad_request(crate::tr!(works::there_is_no_such_verb, verb = other))),
    })
}

async fn runs(
    Uses(door): Uses<Door>,
    Uses(works): Uses<Option<Arc<FolderWorks>>>,
    caller: Caller,
    Path(work): Path<String>,
) -> Result<Response, ApiError> {
    let works = works_for(&door, &caller, works)?;
    let record = mine(&works, &hub_of(&caller), &work)?;
    Ok(ok(crate::works::routes::runs_view(&works, record)?).into_response())
}

async fn log(
    Uses(door): Uses<Door>,
    Uses(works): Uses<Option<Arc<FolderWorks>>>,
    caller: Caller,
    Path((work, n)): Path<(String, u32)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, ApiError> {
    let works = works_for(&door, &caller, works)?;
    let record = mine(&works, &hub_of(&caller), &work)?;
    Ok(ok(crate::works::routes::log_view(&works, &record, n, &query)?).into_response())
}

async fn raw(
    Uses(door): Uses<Door>,
    Uses(works): Uses<Option<Arc<FolderWorks>>>,
    caller: Caller,
    Path((work, n)): Path<(String, u32)>,
) -> Result<Response, ApiError> {
    let works = works_for(&door, &caller, works)?;
    let record = mine(&works, &hub_of(&caller), &work)?;
    crate::works::routes::raw_file(&works, &record, n).await
}
