//! What an older DuoWave left in a base that has the tasks already (docs/plans/task-threads.md, section 13).
//!
//! A person may put an older version over a newer one and update again; a trial one works on the same base as the usual
//! one. The older one knows nothing of the tasks: its works name none, the chat's lines about them neither, and what
//! they made is no result. The migrations ran once and never look again, so every start looks. With nothing to do it is
//! one question to the table.

use rusqlite::{params, Transaction};

use super::threads::EVERYONE;
use crate::storage::Db;

/// Gives a task to the works that name none, as a work begun here has one: a run of the task it went on from, or of the
/// one that made the same thing before; else a task of its own. The chat's lines about them become their talk's, and
/// what ended there is no news: it ended in front of the person. The ids of those works, the oldest first: what they
/// made becomes results once the files can be read (`TalkLayer::keep_older`).
pub(super) fn adopt(db: &Db) -> Vec<String> {
    let adopted = db.transaction(|t| {
        let works = without_task(t)?;
        if works.is_empty() {
            return Ok(works);
        }
        // The oldest first: the one a work went on from has its task by then.
        for id in &works {
            t.execute(
                "UPDATE works SET task = COALESCE(
                     (SELECT before.task FROM works before WHERE before.id = works.from_work AND before.id != works.id),
                     (
                         SELECT before.task FROM works before
                         WHERE works.again = 1
                             AND before.executor = works.executor
                             AND before.target = works.target
                             AND (before.started_at, CAST(before.id AS INTEGER))
                                 < (works.started_at, CAST(works.id AS INTEGER))
                         ORDER BY before.started_at DESC, CAST(before.id AS INTEGER) DESC
                         LIMIT 1
                     ),
                     id
                 )
                 WHERE id = ?1",
                [id],
            )?;
        }
        let these = serde_json::json!(works).to_string();
        // The lines that carry such a work's card, then the phrase each of those answers was to: the two share the
        // journal's request.
        t.execute(
            "UPDATE talk_messages
             SET task = (
                 SELECT w.task FROM works w WHERE w.id = CAST(json_extract(talk_messages.card, '$.work') AS TEXT)
             )
             WHERE task IS NULL AND json_valid(card)
                 AND CAST(json_extract(card, '$.work') AS TEXT) IN (SELECT value FROM json_each(?1))",
            [&these],
        )?;
        t.execute(
            "UPDATE talk_messages
             SET task = (
                 SELECT answer.task FROM talk_messages answer
                 WHERE answer.request = talk_messages.request AND answer.who = 'character' AND answer.task IS NOT NULL
             )
             WHERE task IS NULL AND who = 'person' AND request IN (
                 SELECT answer.request FROM talk_messages answer
                 WHERE answer.who = 'character' AND answer.request IS NOT NULL AND json_valid(answer.card)
                     AND CAST(json_extract(answer.card, '$.work') AS TEXT) IN (SELECT value FROM json_each(?1))
             )",
            [&these],
        )?;
        t.execute(
            "INSERT INTO talk_task_seen (task, who, at)
             SELECT task, ?2, MAX(ended_at) FROM works
             WHERE ended_at IS NOT NULL AND id IN (SELECT value FROM json_each(?1))
             GROUP BY task
             ON CONFLICT (task, who) DO UPDATE SET at = MAX(at, excluded.at)",
            params![these, EVERYONE],
        )?;
        t.execute(
            "INSERT INTO talk_task_checks (task, who, at)
             SELECT task, ?2, MAX(ended_at) FROM works
             WHERE ended_at IS NOT NULL AND id IN (SELECT value FROM json_each(?1))
             GROUP BY task
             ON CONFLICT (task) DO UPDATE SET at = MAX(at, excluded.at)",
            params![these, EVERYONE],
        )?;
        Ok(works)
    });
    match adopted {
        Ok(works) => {
            if !works.is_empty() {
                tracing::info!(target: "talk", "{} work(s) of an older version have their tasks now", works.len());
            }
            works
        }
        Err(error) => {
            tracing::warn!(target: "talk", "the works of an older version have no tasks: {error}");
            Vec::new()
        }
    }
}

fn without_task(t: &Transaction) -> rusqlite::Result<Vec<String>> {
    let mut statement =
        t.prepare("SELECT id FROM works WHERE task IS NULL ORDER BY started_at, CAST(id AS INTEGER)")?;
    let rows = statement.query_map([], |row| row.get(0))?;
    rows.collect()
}
