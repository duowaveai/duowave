//! The reader of the event log (docs/plans/course-and-lessons.md, «The reader and the panel»): a course's events by
//! time, a work's course with every work it went through, a task's runs, a request's course, a folder's events. One
//! table, one SQL (crate::course). Reading is the admin's: the events hold the works' tasks, paths and commands. A person with the
//! journal's right sees the courses their own phrases began.
//!
//! The story people read is the kinds the list marks as shown (`kinds::in_story`): the system's own bookkeeping stays
//! in the log and out of «Шаги». Who did a step goes out by the name people read (`names`), not by its id (the hand
//! check of 11.12, N40: «agent-4941e145d195» under the steps of a work).

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::routing::get;
use axum::Router;
use serde::Serialize;

use crate::core::identity::permissions::{JOURNAL_VIEW, SETTINGS_EDIT};
use crate::core::identity::principal::Principal;
use crate::core::identity::roles::Role;
use crate::course::{self, kinds, Filter, Owner, Stored};
use crate::platform::http::{ok, ApiError, ApiResult, Caller, Uses};
use crate::storage::Db;
use crate::talk::TalkLayer;

crate::route_needs!(Arc<Db>, Arc<TalkLayer>);

/// At most this many events in one answer; the panel asks for the next page with `after`.
const PAGE: usize = 2000;

pub fn routes<S: RouteNeeds>() -> Router<S> {
    Router::new().route("/api/v1/courses", get(find)).route("/api/v1/courses/{id}", get(one))
}

/// A course as the panel shows it: its events in order, the works it went through, its first phrase.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseView {
    /// The course's id; none for a work begun before the event log, whose events are read by the work.
    pub course: Option<String>,
    pub events: Vec<Stored>,
    /// The works of the course, in the order they began: a handoff's chain.
    pub works: Vec<String>,
    /// The id to ask for the next page with (`after`), when there are more events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<i64>,
    /// The names people read for the systems and agents the events name, by id; an id the home no longer has is not
    /// here.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub names: HashMap<String, String>,
}

/// The events of one course, oldest first; `after` pages.
pub fn course(db: &Db, id: &str, after: Option<i64>) -> rusqlite::Result<CourseView> {
    let filter = Filter { course: Some(id.to_string()), after, limit: PAGE, ..Filter::default() };
    let mut events = course::read(db, &filter)?;
    events.sort_by_key(|stored| (stored.event.at, stored.id));
    Ok(view(Some(id.to_string()), events))
}

/// A work's course: the course it belongs to, or, for a work begun before the event log, its own events.
pub fn of_work(db: &Db, work: &str) -> rusqlite::Result<CourseView> {
    match course::course_of(db, Owner::Work, work) {
        Some(id) => course(db, &id, None),
        None => {
            let events = course::read(db, &Filter { work: Some(work.to_string()), limit: PAGE, ..Filter::default() })?;
            Ok(view(None, events))
        }
    }
}

/// The steps of these works and of no other: a task's runs, whichever courses they went through.
pub fn of_works(db: &Db, works: Vec<String>, after: Option<i64>) -> rusqlite::Result<CourseView> {
    Ok(view(None, course::read(db, &Filter { works, after, limit: PAGE, ..Filter::default() })?))
}

/// A request's course; none when the request began none (older than the event log).
pub fn of_request(db: &Db, request: &str) -> rusqlite::Result<Option<CourseView>> {
    match course::course_of(db, Owner::Request, request) {
        Some(id) => course(db, &id, None).map(Some),
        None => Ok(None),
    }
}

/// A folder's last events, oldest first.
pub fn of_folder(db: &Db, folder: &str, limit: usize) -> rusqlite::Result<CourseView> {
    let limit = limit.clamp(1, PAGE);
    let events =
        course::read(db, &Filter { folder: Some(folder.to_string()), limit, newest: true, ..Filter::default() })?;
    Ok(view(None, events))
}

/// The story of the events read: the works and the next page by all of them, the events people read by the kinds' list.
fn view(id: Option<String>, mut events: Vec<Stored>) -> CourseView {
    let mut works: Vec<String> = Vec::new();
    for stored in &events {
        if let Some(work) = &stored.event.work {
            if !works.contains(work) {
                works.push(work.clone());
            }
        }
    }
    let next = (events.len() >= PAGE).then(|| events.iter().map(|stored| stored.id).max()).flatten();
    events.retain(|stored| kinds::in_story(&stored.event.kind));
    CourseView { course: id, events, works, next, names: HashMap::new() }
}

/// The view with the names of the systems its events name: who did a step, whom a work was handed to.
fn named(mut view: CourseView, names: &HashMap<String, String>) -> CourseView {
    for stored in &view.events {
        let event = &stored.event;
        let to = event.data.as_ref().and_then(|data| data.get("to_system")).and_then(serde_json::Value::as_str);
        for id in event.system.as_deref().into_iter().chain(to) {
            if let Some(name) = names.get(id).cloned().or_else(|| crate::talk::systems::called_aside(id)) {
                view.names.insert(id.to_string(), name);
            }
        }
    }
    view
}

/// Who may read a course: the admin (the settings' right) any; a person with the journal's right the courses their
/// own phrases began.
fn may_read(principal: &Principal, view: &CourseView) -> bool {
    if principal.role == Some(Role::Admin) || crate::core::identity::policy::can(Some(principal), SETTINGS_EDIT) {
        return true;
    }
    let me = course::person(&principal.id);
    view.events.iter().any(|stored| stored.event.kind == kinds::PHRASE && stored.event.who == me)
}

async fn one(
    Uses(db): Uses<Arc<Db>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<CourseView> {
    let principal = caller.permitted(JOURNAL_VIEW)?;
    if !course::valid_course(&id) || id == course::NONE {
        return Err(ApiError::bad_request(crate::tr!(works::no_such_course)));
    }
    let after = query.get("after").and_then(|after| after.parse().ok());
    let view = blocking(move || course(&db, &id, after)).await?;
    checked(principal, named(view, &talk.system_names()))
}

/// `?work=<id>`, `?request=<id>`, `?task=<id>` or `?folder=<id>`: the course of a work or a request, the steps of a
/// task's runs (paged with `after`), a folder's last events.
async fn find(
    Uses(db): Uses<Arc<Db>>,
    Uses(talk): Uses<Arc<TalkLayer>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<CourseView> {
    let principal = caller.permitted(JOURNAL_VIEW)?;
    let given = |name: &str| query.get(name).map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let view = if let Some(work) = given("work") {
        blocking(move || of_work(&db, &work)).await?
    } else if let Some(request) = given("request") {
        let found = blocking(move || of_request(&db, &request)).await?;
        found.ok_or_else(|| ApiError::not_found(crate::tr!(works::this_request_has)))?
    } else if let Some(task) = given("task") {
        let after = query.get("after").and_then(|after| after.parse().ok());
        let runs = talk.works().in_task(&task).into_iter().map(|run| run.id).collect::<Vec<_>>();
        if runs.is_empty() {
            return Err(ApiError::not_found(crate::tr!(works::no_such_course)));
        }
        blocking(move || of_works(&db, runs, after)).await?
    } else if let Some(folder) = given("folder") {
        let limit = query.get("limit").and_then(|limit| limit.parse().ok()).unwrap_or(500);
        blocking(move || of_folder(&db, &folder, limit)).await?
    } else {
        return Err(ApiError::bad_request(crate::tr!(works::work_request_or)));
    };
    checked(principal, named(view, &talk.system_names()))
}

fn checked(principal: &Principal, view: CourseView) -> ApiResult<CourseView> {
    if !may_read(principal, &view) {
        return Err(ApiError::forbidden(crate::tr!(works::only_home_s)));
    }
    Ok(ok(view))
}

/// The database is synchronous: off the async threads.
async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(read).await.map_err(ApiError::internal)?.map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::identity::principal::user_principal;
    use crate::course::{Event, How};

    fn db_with_a_course() -> (Db, String) {
        let db = Db::memory();
        let id = course::new_course();
        db.with(|c| {
            c.execute(
                "INSERT INTO works (id, kind, executor, title, state, origin, device, started_at, updated_at, course)
                 VALUES ('7', 'folder', 'folder', 't', 'done', 'panel', 'panel', 1, 1, ?1),
                        ('8', 'folder', 'folder', 't', 'done', 'panel', 'panel', 1, 1, NULL)",
                [&id],
            )
        })
        .unwrap();
        let log = db.course();
        log.write(Event::new(&id, kinds::WORK_START, course::person("p2"), How::Said).work("7").at(2000));
        log.write(Event::new(&id, kinds::PHRASE, course::person("p2"), How::Said).text("сделай").at(1000));
        log.write(Event::new(&id, kinds::HANDOFF, course::DUOWAVE, How::Seen).work("7").at(3000));
        log.write(Event::new(&id, kinds::WORK_START, course::system("claude"), How::Said).work("9").at(3100));
        log.write(
            Event::new(course::NONE, kinds::STEP_TOOL, course::system("duowave"), How::Seen).work("8").folder("f1"),
        );
        (db, id)
    }

    #[test]
    fn a_course_reads_in_time_with_its_works_and_a_work_finds_its_course() {
        let (db, id) = db_with_a_course();
        let view = course(&db, &id, None).unwrap();
        let kinds: Vec<&str> = view.events.iter().map(|stored| stored.event.kind.as_str()).collect();
        assert_eq!(kinds, vec!["phrase", "work.start", "handoff", "work.start"]);
        assert_eq!(view.works, vec!["7", "9"]);
        assert_eq!(view.next, None);
        assert_eq!(of_work(&db, "7").unwrap(), view);
        let old = of_work(&db, "8").unwrap();
        assert_eq!(old.course, None);
        assert_eq!(old.events.len(), 1);
        assert_eq!(of_folder(&db, "f1", 10).unwrap().events.len(), 1);
        assert_eq!(of_request(&db, "r-none").unwrap(), None);
    }

    /// The page of a task tells of its own runs: another task of the same talk is in the same course.
    #[test]
    fn a_tasks_steps_are_its_runs_alone() {
        let (db, id) = db_with_a_course();
        let runs = of_works(&db, vec!["7".into(), "8".into()], None).unwrap();
        let works: Vec<_> = runs.events.iter().map(|stored| stored.event.work.clone().unwrap()).collect();
        assert_eq!((works, runs.course), (vec!["7".to_string(), "7".into(), "8".into()], None));
        assert_eq!(runs.works, ["7", "8"]);
        assert!(course(&db, &id, None).unwrap().works.contains(&"9".to_string()), "the course has another's");
        let after = runs.events[1].id;
        assert_eq!(of_works(&db, vec!["7".into(), "8".into()], Some(after)).unwrap().events.len(), 1);
    }

    /// The hand check of 11.12, N40: «Шаги» showed `pick` as it is written, and «agent-4941e145d195» under the steps. The
    /// story is the kinds the list shows; who did a step goes by the name people read.
    #[test]
    fn the_story_is_the_kinds_shown_and_names_who_did_a_step() {
        let (db, id) = db_with_a_course();
        let log = db.course();
        log.write(Event::new(&id, kinds::PICK, course::person("p2"), How::Guessed).work("11").text("сделай").at(1500));
        log.write(
            Event::new(&id, kinds::HANDOFF, course::DUOWAVE, How::Seen)
                .work("7")
                .system("agent-a1")
                .data(serde_json::json!({ "to_system": "claude" }))
                .at(3050),
        );
        let view = course(&db, &id, None).unwrap();
        assert!(view.events.iter().all(|stored| stored.event.kind != kinds::PICK), "the system's own is left out");
        assert!(view.works.contains(&"11".to_string()), "its work is still the course's");
        let names = HashMap::from([
            ("agent-a1".to_string(), "Агент".to_string()),
            ("claude".to_string(), "Claude Code".to_string()),
            ("bb".to_string(), "bb".to_string()),
        ]);
        let named = named(view, &names);
        assert_eq!(named.names.get("agent-a1").map(String::as_str), Some("Агент"));
        assert_eq!(named.names.get("claude").map(String::as_str), Some("Claude Code"), "whom it was handed to");
        assert!(!named.names.contains_key("bb"), "only the names its events name");
    }

    #[test]
    fn the_admin_reads_any_course_and_a_person_their_own() {
        let (db, id) = db_with_a_course();
        let view = course(&db, &id, None).unwrap();
        assert!(may_read(&user_principal("p1", "Админ", Role::Admin, None), &view));
        assert!(may_read(&user_principal("p2", "Аня", Role::Member, None), &view));
        assert!(!may_read(&user_principal("p3", "Боря", Role::Member, None), &view));
    }
}
