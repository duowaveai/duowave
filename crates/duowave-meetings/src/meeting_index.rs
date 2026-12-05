//! The program's list of meetings: SQLite through rusqlite, in a database file the program gives (DuoWave its own
//! database, a program a file in its data folder). The tables are this crate's, all named `meeting_*`, and are
//! created when missing:
//!
//! - `meeting_list`: a row per meeting, its card (`meeting.json`), its folder and its notes;
//! - `meeting_segments`: the transcripts' lines, with their words' times;
//! - `meeting_schema`: the tables' version, for the changes to come.
//!
//! The search is a plain `LIKE` over the lines and the notes, folded to lower case here, as SQLite folds only ASCII:
//! «договор» finds «Договор». DuoWave's home search runs on top with its own index.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use rusqlite::types::Type;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::checkpoints::{MeetingInfo, Recorded, State};
use crate::summaries::Summary;
use crate::transcript::{Segment, Transcript, Who, Word};

/// The tables' version this crate writes.
const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meeting_schema (version INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS meeting_list (
    id TEXT PRIMARY KEY NOT NULL,
    folder TEXT NOT NULL,
    started TEXT NOT NULL,
    started_ms INTEGER NOT NULL,
    ended TEXT,
    length_ms INTEGER NOT NULL DEFAULT 0,
    language TEXT,
    state TEXT NOT NULL,
    summary_template TEXT,
    summary TEXT,
    summary_folded TEXT,
    title TEXT
);
CREATE INDEX IF NOT EXISTS meeting_list_started ON meeting_list (started_ms);
CREATE TABLE IF NOT EXISTS meeting_segments (
    meeting_id TEXT NOT NULL,
    id INTEGER NOT NULL,
    who TEXT NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    text TEXT NOT NULL,
    text_folded TEXT NOT NULL,
    words TEXT,
    language TEXT,
    PRIMARY KEY (meeting_id, id)
);
CREATE INDEX IF NOT EXISTS meeting_segments_time ON meeting_segments (meeting_id, start_ms);
";

/// A meeting's columns in `meeting_list`, as [`listed`] reads them.
const LISTED: &str = "id, folder, started, ended, length_ms, language, state, summary_template, title";
/// A line's columns in `meeting_segments`, as [`segment`] reads them.
const SEGMENT: &str = "id, who, start_ms, end_ms, text, words, language";
/// The most lines a search gives for one meeting.
pub const FOUND_LINES: usize = 20;

/// A meeting as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub folder: PathBuf,
    pub started: DateTime<FixedOffset>,
    pub ended: Option<DateTime<FixedOffset>>,
    pub length_ms: u64,
    pub language: Option<String>,
    pub state: State,
    /// The notes' template, when there are notes.
    pub summary_template: Option<String>,
    /// The notes' title ([`Summary::title`]).
    pub title: Option<String>,
}

/// A meeting the search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub meeting: Listed,
    /// Its lines that hold the words, by time: [`FOUND_LINES`] at most.
    pub segments: Vec<Segment>,
    /// Whether its notes hold them.
    pub in_summary: bool,
}

/// Why the index could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    /// The index keeps folders as text.
    #[error("a meeting's folder that is not UTF-8: {0}")]
    Folder(PathBuf),
    /// A newer program's tables: this one does not know how to read them.
    #[error("the meeting tables are of version {0}, newer than this program knows")]
    Newer(i64),
}

/// The index of meetings.
pub struct Index {
    connection: Mutex<Connection>,
}

/// A value the conversions below could not read, as rusqlite reports one.
fn unreadable(column: usize, why: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, why.into())
}

fn time(row: &Row, column: usize) -> rusqlite::Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(&row.get::<_, String>(column)?).map_err(|error| unreadable(column, error))
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn uncount(row: &Row, column: usize) -> rusqlite::Result<u64> {
    Ok(u64::try_from(row.get::<_, i64>(column)?).unwrap_or(0))
}

/// A row of `meeting_list`, in [`LISTED`]'s columns.
fn listed(row: &Row) -> rusqlite::Result<Listed> {
    Ok(Listed {
        id: row.get(0)?,
        folder: PathBuf::from(row.get::<_, String>(1)?),
        started: time(row, 2)?,
        ended: match row.get::<_, Option<String>>(3)? {
            Some(_) => Some(time(row, 3)?),
            None => None,
        },
        length_ms: uncount(row, 4)?,
        language: row.get(5)?,
        state: State::parse(&row.get::<_, String>(6)?).ok_or_else(|| unreadable(6, "an unknown state"))?,
        summary_template: row.get(7)?,
        title: row.get(8)?,
    })
}

/// A row of `meeting_segments`, in [`SEGMENT`]'s columns.
fn segment(row: &Row) -> rusqlite::Result<Segment> {
    let words = match row.get::<_, Option<String>>(5)? {
        Some(words) => serde_json::from_str::<Vec<Word>>(&words).map_err(|error| unreadable(5, error))?,
        None => Vec::new(),
    };
    Ok(Segment {
        id: row.get(0)?,
        who: Who::parse(&row.get::<_, String>(1)?).ok_or_else(|| unreadable(1, "an unknown side"))?,
        start_ms: uncount(row, 2)?,
        end_ms: uncount(row, 3)?,
        text: row.get(4)?,
        words,
        language: row.get(6)?,
    })
}

/// `%`, `_` and the escape itself taken literally in a `LIKE … ESCAPE '\'`.
fn literal(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

impl Index {
    /// The index in a database file, its tables created when missing.
    pub fn open(path: &Path) -> Result<Index, IndexError> {
        Index::with(Connection::open(path)?)
    }

    /// An index in memory: for tests, and a program that keeps none.
    pub fn open_in_memory() -> Result<Index, IndexError> {
        Index::with(Connection::open_in_memory()?)
    }

    fn with(connection: Connection) -> Result<Index, IndexError> {
        // The program's own connections may be writing to the same file.
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(SCHEMA)?;
        let version: Option<i64> =
            connection.query_row("SELECT MAX(version) FROM meeting_schema", [], |row| row.get(0)).optional()?.flatten();
        match version {
            None => {
                connection.execute("INSERT INTO meeting_schema (version) VALUES (?1)", [VERSION])?;
            }
            Some(version) if version > VERSION => return Err(IndexError::Newer(version)),
            Some(_) => {}
        }
        Ok(Index { connection: Mutex::new(connection) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps a finished or restored meeting: its card, its folder, its lines and its notes, in place of what the index
    /// held for it.
    pub fn put(&self, recorded: &Recorded) -> Result<(), IndexError> {
        let folder = recorded.folder.to_str().ok_or_else(|| IndexError::Folder(recorded.folder.clone()))?;
        let info = &recorded.info;
        let summary = recorded.summary.as_ref();
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM meeting_segments WHERE meeting_id = ?1", [&info.id])?;
        transaction.execute(
            "INSERT OR REPLACE INTO meeting_list (id, folder, started, started_ms, ended, length_ms, language, state, \
             summary_template, summary, summary_folded, title) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                info.id,
                folder,
                info.started.to_rfc3339(),
                info.started.timestamp_millis(),
                info.ended.map(|ended| ended.to_rfc3339()),
                count(info.length_ms),
                info.language,
                info.state.as_str(),
                info.summary_template.as_deref().or(summary.map(|summary| summary.template.as_str())),
                summary.map(|summary| summary.text.as_str()),
                summary.map(|summary| summary.text.to_lowercase()),
                summary.and_then(Summary::title),
            ],
        )?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO meeting_segments (meeting_id, id, who, start_ms, end_ms, text, text_folded, words, \
                 language) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for segment in &recorded.transcript.segments {
                let words = (!segment.words.is_empty())
                    .then(|| serde_json::to_string(&segment.words))
                    .transpose()
                    .map_err(|error| unreadable(7, error))?;
                insert.execute(params![
                    info.id,
                    segment.id,
                    segment.who.as_str(),
                    count(segment.start_ms),
                    count(segment.end_ms),
                    segment.text,
                    segment.text.to_lowercase(),
                    words,
                    segment.language,
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Keeps a meeting's notes; false when the index has no such meeting.
    pub fn set_summary(&self, id: &str, summary: &Summary) -> Result<bool, IndexError> {
        let changed = self.lock().execute(
            "UPDATE meeting_list SET summary_template = ?2, summary = ?3, summary_folded = ?4, title = ?5 WHERE id = ?1",
            params![id, summary.template, summary.text, summary.text.to_lowercase(), summary.title()],
        )?;
        Ok(changed > 0)
    }

    /// The meetings, the latest first.
    pub fn list(&self) -> Result<Vec<Listed>, IndexError> {
        let connection = self.lock();
        let mut query =
            connection.prepare(&format!("SELECT {LISTED} FROM meeting_list ORDER BY started_ms DESC, id"))?;
        let listed = query.query_map([], listed)?.collect::<Result<Vec<_>, _>>()?;
        Ok(listed)
    }

    /// A meeting as it was put: its card, its folder, its transcript and its notes.
    pub fn get(&self, id: &str) -> Result<Option<Recorded>, IndexError> {
        let connection = self.lock();
        let row = connection
            .query_row(&format!("SELECT {LISTED}, summary FROM meeting_list WHERE id = ?1"), [id], |row| {
                Ok((listed(row)?, row.get::<_, Option<String>>(9)?))
            })
            .optional()?;
        let Some((listed, summary)) = row else { return Ok(None) };
        let mut query = connection
            .prepare(&format!("SELECT {SEGMENT} FROM meeting_segments WHERE meeting_id = ?1 ORDER BY start_ms, id"))?;
        let segments = query.query_map([id], segment)?.collect::<Result<Vec<_>, _>>()?;
        let summary =
            summary.map(|text| Summary { template: listed.summary_template.clone().unwrap_or_default(), text });
        Ok(Some(Recorded {
            folder: listed.folder,
            info: MeetingInfo {
                id: listed.id,
                started: listed.started,
                ended: listed.ended,
                language: listed.language,
                state: listed.state,
                length_ms: listed.length_ms,
                summary_template: listed.summary_template,
            },
            transcript: Transcript::new(segments),
            summary,
        }))
    }

    /// Forgets a meeting (its folder stays: the program's to remove); false when the index had no such meeting.
    pub fn delete(&self, id: &str) -> Result<bool, IndexError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM meeting_segments WHERE meeting_id = ?1", [id])?;
        let deleted = transaction.execute("DELETE FROM meeting_list WHERE id = ?1", [id])?;
        transaction.commit()?;
        Ok(deleted > 0)
    }

    /// The meetings whose lines or notes hold `query` (whatever its case), the latest first, `limit` at most.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Found>, IndexError> {
        let folded = query.trim().to_lowercase();
        if folded.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", literal(&folded));
        let connection = self.lock();
        let mut meetings = connection.prepare(&format!(
            "SELECT {LISTED}, summary_folded LIKE ?1 ESCAPE '\\' FROM meeting_list \
             WHERE summary_folded LIKE ?1 ESCAPE '\\' \
             OR id IN (SELECT meeting_id FROM meeting_segments WHERE text_folded LIKE ?1 ESCAPE '\\') \
             ORDER BY started_ms DESC, id LIMIT ?2"
        ))?;
        let found = meetings
            .query_map(params![pattern, i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
                Ok((listed(row)?, row.get::<_, Option<bool>>(9)?.unwrap_or(false)))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut lines = connection.prepare(&format!(
            "SELECT {SEGMENT} FROM meeting_segments WHERE meeting_id = ?1 AND text_folded LIKE ?2 ESCAPE '\\' \
             ORDER BY start_ms, id LIMIT ?3"
        ))?;
        let mut results = Vec::with_capacity(found.len());
        for (meeting, in_summary) in found {
            let segments = lines
                .query_map(params![meeting.id, pattern, FOUND_LINES as i64], segment)?
                .collect::<Result<Vec<_>, _>>()?;
            results.push(Found { meeting, segments, in_summary });
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, TimeZone};

    use super::*;

    fn line(id: u32, who: Who, start_ms: u64, text: &str) -> Segment {
        Segment {
            id,
            who,
            start_ms,
            end_ms: start_ms + 1_500,
            text: text.into(),
            words: vec![Word {
                word: text.split_whitespace().next().unwrap_or("").into(),
                start_ms,
                end_ms: start_ms + 300,
            }],
            language: Some("ru".into()),
        }
    }

    fn meeting(id: &str, day: u32, state: State, lines: Vec<Segment>, summary: Option<Summary>) -> Recorded {
        let started = FixedOffset::east_opt(7 * 3600).unwrap().with_ymd_and_hms(2026, 12, day, 15, 0, 0).unwrap();
        Recorded {
            folder: PathBuf::from(format!("/meetings/{id}")),
            info: MeetingInfo {
                id: id.into(),
                started,
                ended: Some(started + TimeDelta::minutes(30)),
                language: Some("ru".into()),
                state,
                length_ms: 1_800_000,
                summary_template: summary.as_ref().map(|summary| summary.template.clone()),
            },
            transcript: Transcript::new(lines),
            summary,
        }
    }

    fn notes(text: &str) -> Summary {
        Summary { template: "standard_meeting".into(), text: text.into() }
    }

    #[test]
    fn meetings_are_kept_listed_found_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.sqlite");
        let index = Index::open(&path).unwrap();
        let first = meeting(
            "a",
            3,
            State::Finished,
            vec![line(0, Who::Others, 1_000, "Договор пришлём завтра."), line(1, Who::You, 4_000, "Хорошо.")],
            Some(notes("# Договор\n\nПодписать до пятницы, скидка 10%.")),
        );
        let second = meeting("b", 4, State::Cut, vec![line(0, Who::You, 500, "Где договор?")], None);
        index.put(&first).unwrap();
        index.put(&second).unwrap();

        let listed = index.list().unwrap();
        assert_eq!(listed.iter().map(|meeting| meeting.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(listed[1].title.as_deref(), Some("Договор"));
        assert_eq!(listed[0].state, State::Cut);
        assert_eq!(index.get("a").unwrap(), Some(first.clone()), "a meeting comes back as it was put");
        assert_eq!(index.get("nobody").unwrap(), None);

        let found = index.search("ДОГОВОР", 10).unwrap();
        assert_eq!(found.len(), 2, "the case of any script folded");
        assert_eq!(found[0].meeting.id, "b");
        assert_eq!(found[1].segments.iter().map(|segment| segment.id).collect::<Vec<_>>(), [0]);
        assert!(found[1].in_summary && !found[0].in_summary);
        let percent = index.search("10%", 10).unwrap();
        assert_eq!((percent.len(), percent[0].segments.len()), (1, 0), "a % is a %, found in the notes only");
        assert!(index.search("1_%", 10).unwrap().is_empty(), "and `_` is no wildcard");
        assert!(index.search("  ", 10).unwrap().is_empty());
        assert_eq!(index.search("договор", 1).unwrap().len(), 1);

        assert!(index.set_summary("b", &notes("# Где договор\n\nНе нашли.")).unwrap());
        assert!(!index.set_summary("nobody", &notes("# x")).unwrap());
        assert_eq!(index.list().unwrap()[0].title.as_deref(), Some("Где договор"));

        // Put again: replaced, not doubled.
        let mut again = first.clone();
        again.transcript.segments.truncate(1);
        index.put(&again).unwrap();
        assert_eq!(index.get("a").unwrap().unwrap().transcript.len(), 1);

        assert!(index.delete("a").unwrap());
        assert!(!index.delete("a").unwrap());
        assert!(index.search("пришлём", 10).unwrap().is_empty(), "its lines are gone too");
        drop(index);

        let reopened = Index::open(&path).unwrap();
        assert_eq!(reopened.list().unwrap().len(), 1, "kept in the file");
        let connection = Connection::open(&path).unwrap();
        let tables: Vec<String> = connection
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(tables, ["meeting_list", "meeting_schema", "meeting_segments"]);
        let version: i64 = connection.query_row("SELECT version FROM meeting_schema", [], |row| row.get(0)).unwrap();
        assert_eq!(version, VERSION);
    }

    #[test]
    fn a_newer_program_s_tables_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.sqlite");
        drop(Index::open(&path).unwrap());
        Connection::open(&path).unwrap().execute("UPDATE meeting_schema SET version = 9", []).unwrap();
        assert!(matches!(Index::open(&path), Err(IndexError::Newer(9))));
        assert!(Index::open_in_memory().unwrap().list().unwrap().is_empty());
    }
}
