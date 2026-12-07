//! The reader of the event log (docs/plans/course-and-lessons.md, «The reader and the panel»): a course's events by
//! time, a work's course with every work it went through, a request's course, a folder's events. One table, one SQL
//! (crate::course). Reading is the admin's: the events hold the works' tasks, paths and commands. A person with the
//! journal's right sees the courses their own phrases began.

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

crate::route_needs!(Arc<Db>);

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

fn view(id: Option<String>, events: Vec<Stored>) -> CourseView {
    let mut works: Vec<String> = Vec::new();
    for stored in &events {
        if let Some(work) = &stored.event.work {
            if !works.contains(work) {
                works.push(work.clone());
            }
        }
    }
    let next = (events.len() >= PAGE).then(|| events.iter().map(|stored| stored.id).max()).flatten();
    CourseView { course: id, events, works, next }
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
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<CourseView> {
    let principal = caller.permitted(JOURNAL_VIEW)?;
    if !course::valid_course(&id) || id == course::NONE {
        return Err(ApiError::bad_request(crate::tr!("Нет такого хода.")));
    }
    let after = query.get("after").and_then(|after| after.parse().ok());
    let view = blocking(move || course(&db, &id, after)).await?;
    checked(principal, view)
}

/// `?work=<id>`, `?request=<id>` or `?folder=<id>`: the course of a work or a request, a folder's last events.
async fn find(
    Uses(db): Uses<Arc<Db>>,
    caller: Caller,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult<CourseView> {
    let principal = caller.permitted(JOURNAL_VIEW)?;
    let given = |name: &str| query.get(name).map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let view = if let Some(work) = given("work") {
        blocking(move || of_work(&db, &work)).await?
    } else if let Some(request) = given("request") {
        let found = blocking(move || of_request(&db, &request)).await?;
        found.ok_or_else(|| ApiError::not_found(crate::tr!("У этого запроса нет хода.")))?
    } else if let Some(folder) = given("folder") {
        let limit = query.get("limit").and_then(|limit| limit.parse().ok()).unwrap_or(500);
        blocking(move || of_folder(&db, &folder, limit)).await?
    } else {
        return Err(ApiError::bad_request(crate::tr!("Нужна работа, запрос или папка.")));
    };
    checked(principal, view)
}

fn checked(principal: &Principal, view: CourseView) -> ApiResult<CourseView> {
    if !may_read(principal, &view) {
        return Err(ApiError::forbidden(crate::tr!("Этот ход виден только хозяину дома.")));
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

    #[test]
    fn the_admin_reads_any_course_and_a_person_their_own() {
        let (db, id) = db_with_a_course();
        let view = course(&db, &id, None).unwrap();
        assert!(may_read(&user_principal("p1", "Админ", Role::Admin, None), &view));
        assert!(may_read(&user_principal("p2", "Аня", Role::Member, None), &view));
        assert!(!may_read(&user_principal("p3", "Боря", Role::Member, None), &view));
    }
}
