//! The event log's SQL: one table, `course_events` (migration 0026).

use rusqlite::{params, params_from_iter, types::Value as Sql, Connection, OptionalExtension, Transaction};
use serde::Serialize;

use super::{kinds, Event, How, Keep, Owner};

/// A stored event: the event and its row's id (the reader's and the export's cursor).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stored {
    pub id: i64,
    #[serde(flatten)]
    pub event: Event,
}

/// What to read. Empty fields do not filter.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub course: Option<String>,
    /// Several courses at once (a work's chain).
    pub courses: Vec<String>,
    pub work: Option<String>,
    /// Several works at once (a task's runs).
    pub works: Vec<String>,
    pub folder: Option<String>,
    /// Kinds, exact (`work.end`) or by start (`step.`).
    pub kinds: Vec<String>,
    /// Rows after this id (paging, the export's cursor).
    pub after: Option<i64>,
    /// Events at or after this time (ms).
    pub since: Option<u64>,
    /// Events before this time (ms).
    pub until: Option<u64>,
    /// At most this many; 0 means 500.
    pub limit: usize,
    /// The newest first, before the limit (the end of a long course); they still come back oldest first.
    pub newest: bool,
}

pub(super) fn insert(tx: &Transaction, events: &[Event]) -> rusqlite::Result<()> {
    let mut insert = tx.prepare_cached(
        "INSERT INTO course_events (at, course, kind, who, how, work, system, folder, text, data, ref)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for event in events {
        insert.execute(params![
            event.at as i64,
            event.course,
            event.kind,
            event.who,
            event.how.as_str(),
            event.work,
            event.system,
            event.folder,
            event.text,
            event.data.as_ref().map(|data| data.to_string()),
            event.reference,
        ])?;
    }
    Ok(())
}

pub(super) fn read(connection: &Connection, filter: &Filter) -> rusqlite::Result<Vec<Stored>> {
    let mut wheres: Vec<String> = Vec::new();
    let mut values: Vec<Sql> = Vec::new();
    let mut courses: Vec<String> = filter.courses.clone();
    if let Some(course) = &filter.course {
        courses.push(course.clone());
    }
    if !courses.is_empty() {
        wheres.push(format!("course IN ({})", vec!["?"; courses.len()].join(", ")));
        values.extend(courses.into_iter().map(Sql::Text));
    }
    if let Some(work) = &filter.work {
        wheres.push("work = ?".into());
        values.push(Sql::Text(work.clone()));
    }
    if !filter.works.is_empty() {
        wheres.push(format!("work IN ({})", vec!["?"; filter.works.len()].join(", ")));
        values.extend(filter.works.iter().cloned().map(Sql::Text));
    }
    if let Some(folder) = &filter.folder {
        wheres.push("folder = ?".into());
        values.push(Sql::Text(folder.clone()));
    }
    if !filter.kinds.is_empty() {
        let mut any = Vec::new();
        for kind in &filter.kinds {
            if kind.ends_with('.') {
                any.push("substr(kind, 1, ?) = ?");
                values.push(Sql::Integer(kind.len() as i64));
            } else {
                any.push("kind = ?");
            }
            values.push(Sql::Text(kind.clone()));
        }
        wheres.push(format!("({})", any.join(" OR ")));
    }
    if let Some(after) = filter.after {
        wheres.push("id > ?".into());
        values.push(Sql::Integer(after));
    }
    if let Some(since) = filter.since {
        wheres.push("at >= ?".into());
        values.push(Sql::Integer(since as i64));
    }
    if let Some(until) = filter.until {
        wheres.push("at < ?".into());
        values.push(Sql::Integer(until as i64));
    }
    let limit = if filter.limit == 0 { 500 } else { filter.limit.min(5000) };
    let order = if filter.newest { "DESC" } else { "ASC" };
    let sql = format!(
        "SELECT id, at, course, kind, who, how, work, system, folder, text, data, ref FROM course_events {} \
         ORDER BY id {order} LIMIT {limit}",
        if wheres.is_empty() { String::new() } else { format!("WHERE {}", wheres.join(" AND ")) },
    );
    let mut statement = connection.prepare(&sql)?;
    let mut rows: Vec<Stored> = statement
        .query_map(params_from_iter(values), |row| {
            let data: Option<String> = row.get(10)?;
            let how: String = row.get(5)?;
            Ok(Stored {
                id: row.get(0)?,
                event: Event {
                    at: row.get::<_, i64>(1)?.max(0) as u64,
                    course: row.get(2)?,
                    kind: row.get(3)?,
                    who: row.get(4)?,
                    how: How::parse(&how).unwrap_or(How::Seen),
                    work: row.get(6)?,
                    system: row.get(7)?,
                    folder: row.get(8)?,
                    text: row.get(9)?,
                    data: data.and_then(|data| serde_json::from_str(&data).ok()),
                    reference: row.get(11)?,
                },
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    if filter.newest {
        rows.reverse();
    }
    Ok(rows)
}

pub(super) fn course_of(connection: &Connection, owner: Owner, id: &str) -> rusqlite::Result<Option<String>> {
    let table = match owner {
        Owner::Request => "requests",
        Owner::Work => "works",
        Owner::Inbox => "agent_inbox",
        Owner::Outbox => "agent_outbox",
        Owner::Deal => "model_deals",
    };
    connection
        .query_row(&format!("SELECT course FROM {table} WHERE id = ?1"), [id], |row| row.get::<_, Option<String>>(0))
        .optional()
        .map(Option::flatten)
}

pub(super) fn work_of_target(
    connection: &Connection,
    target: &str,
) -> rusqlite::Result<Option<(String, Option<String>)>> {
    connection
        .query_row(
            "SELECT id, course FROM works WHERE target = ?1 ORDER BY started_at DESC, CAST(id AS INTEGER) DESC LIMIT 1",
            [target],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

/// A rough size of the rows: their texts and the row's own cost.
const ROW_SIZE: &str = "COALESCE(SUM(LENGTH(course) + LENGTH(kind) + LENGTH(who) + LENGTH(how) + \
     IFNULL(LENGTH(work), 0) + IFNULL(LENGTH(system), 0) + IFNULL(LENGTH(folder), 0) + IFNULL(LENGTH(text), 0) + \
     IFNULL(LENGTH(data), 0) + IFNULL(LENGTH(ref), 0) + 40), 0)";

pub(super) fn keep(connection: &Connection, keep: Keep, now: u64) -> rusqlite::Result<usize> {
    let mut gone = 0;
    if keep.days > 0 {
        let before = now.saturating_sub(keep.days * 24 * 3600 * 1000) as i64;
        gone += connection.execute("DELETE FROM course_events WHERE at < ?1", [before])?;
    }
    if keep.rows > 0 {
        gone += connection.execute(
            "DELETE FROM course_events WHERE id <= (SELECT id FROM course_events ORDER BY id DESC LIMIT 1 OFFSET ?1)",
            [keep.rows as i64],
        )?;
    }
    if keep.bytes > 0 {
        let mut size: i64 =
            connection.query_row(&format!("SELECT {ROW_SIZE} FROM course_events"), [], |row| row.get(0))?;
        while size as u64 > keep.bytes {
            // The oldest tenth at a time, until it fits.
            let count: i64 = connection.query_row("SELECT COUNT(*) FROM course_events", [], |row| row.get(0))?;
            let chunk = (count / 10).max(1);
            let cut: Option<i64> = connection
                .query_row("SELECT id FROM course_events ORDER BY id LIMIT 1 OFFSET ?1", [chunk - 1], |row| row.get(0))
                .optional()?;
            let Some(cut) = cut else { break };
            gone += connection.execute("DELETE FROM course_events WHERE id <= ?1", [cut])?;
            size = connection.query_row(&format!("SELECT {ROW_SIZE} FROM course_events"), [], |row| row.get(0))?;
        }
    }
    Ok(gone)
}

/// A week.
const THIN_AFTER_MS: u64 = 7 * 24 * 3600 * 1000;

pub(super) fn thin(connection: &Connection, now: u64) -> rusqlite::Result<usize> {
    let before = now.saturating_sub(THIN_AFTER_MS) as i64;
    // The steps that tell the story stay: a refusal, a limit, a question, a run's start and end, a failed tool.
    let kept = [kinds::STEP_DENIED, kinds::STEP_LIMIT, kinds::STEP_ASKS, kinds::STEP_BEGIN, kinds::STEP_END];
    connection.execute(
        &format!(
            "DELETE FROM course_events WHERE at < ?1 AND substr(kind, 1, 5) = 'step.' AND kind NOT IN ({}) \
             AND NOT (kind = '{}' AND IFNULL(json_extract(CASE WHEN json_valid(data) THEN data END, '$.ok'), 1) = 0)",
            kept.iter().map(|kind| format!("'{kind}'")).collect::<Vec<_>>().join(", "),
            kinds::STEP_TOOL,
        ),
        [before],
    )
}
