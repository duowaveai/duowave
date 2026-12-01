//! The journal in the home's search (docs/architecture/search.md): a finished request — the phrase, the answer, how
//! it ended — is a thing «journal» the model can find («when did I ask about the weather in Phuket?»). It is whose its
//! chat is: the chat its phrase was said in (`origin.thread`), the home's shared one when it named none, as the chat
//! files it (talk/chat.rs). A request's row is written with the request (service.rs, `save`) while the words are kept
//! (not while the memory is off or paused, as the chat), and goes with it.

use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension};

use crate::search::{index, Found, Row, SearchSource, Seeker};
use crate::storage::Db;
use crate::talk::search_sources::when;

/// The journal's kind in the search.
pub const JOURNAL: &str = "journal";

/// A request as the search reads it, with whose its chat is.
const REQUEST: &str = "SELECT r.id, r.device, r.started_at, r.text, r.answer, r.status, r.error,
                              COALESCE(t.owner, 'household')
                       FROM requests r LEFT JOIN talk_threads t ON t.id = json_extract(r.origin, '$.thread')";

struct Request {
    id: String,
    device: String,
    at: u64,
    text: String,
    answer: String,
    status: String,
    error: String,
    owner: String,
}

fn ms_of(iso: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(iso).map(|at| at.timestamp_millis().max(0) as u64).unwrap_or(0)
}

fn request_of(row: &rusqlite::Row) -> rusqlite::Result<Request> {
    let text =
        |index: usize| -> rusqlite::Result<String> { Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default()) };
    Ok(Request {
        id: row.get(0)?,
        device: row.get(1)?,
        at: ms_of(&row.get::<_, String>(2)?),
        text: text(3)?,
        answer: text(4)?,
        status: row.get(5)?,
        error: text(6)?,
        owner: row.get(7)?,
    })
}

fn row_of(request: Request) -> Row {
    Row {
        kind: JOURNAL.into(),
        id: request.id,
        owner: request.owner,
        at: request.at,
        title: request.text,
        body: if request.answer.is_empty() { request.error } else { request.answer },
        state: Some(request.status),
    }
}

/// Writes a request's row on the connection it was just journaled on; one without a phrase has none. A failure is
/// said in the log and costs the journal nothing.
pub fn index_request(conn: &Connection, id: &str) {
    let indexed = (|| {
        let request = conn.query_row(&format!("{REQUEST} WHERE r.id = ?1"), [id], request_of).optional()?;
        match request {
            Some(request) if !request.text.trim().is_empty() => index::put(conn, &row_of(request)),
            _ => index::remove(conn, JOURNAL, id),
        }
    })();
    if let Err(error) = indexed {
        tracing::warn!(target: "search", "request {} is not in the search: {error}", id.chars().take(8).collect::<String>());
    }
}

/// The rows of requests the journal let go: out with them.
pub fn prune(conn: &Connection) {
    if let Err(error) = index::keep_only(conn, JOURNAL, "SELECT id FROM requests") {
        tracing::warn!(target: "search", "the search keeps requests the journal let go: {error}");
    }
}

/// The journal as the search sees it.
pub struct JournalSource {
    db: Arc<Db>,
}

impl JournalSource {
    pub fn new(db: Arc<Db>) -> Arc<JournalSource> {
        Arc::new(JournalSource { db })
    }
}

impl SearchSource for JournalSource {
    fn kind(&self) -> &'static str {
        JOURNAL
    }

    fn about(&self) -> &'static str {
        "the phrases said to the home and what it answered, by day and device"
    }

    fn open(&self, id: &str, who: &Seeker) -> Option<Found> {
        let request = self
            .db
            .with(|c| c.query_row(&format!("{REQUEST} WHERE r.id = ?1"), [id.trim()], request_of).optional())
            .ok()
            .flatten()?;
        if !who.sees(&request.owner) {
            return None;
        }
        let mut text = vec![
            format!("A request on {} at {}, {}.", request.device, when(request.at), request.status),
            format!("Said: {}", request.text),
        ];
        if !request.answer.is_empty() {
            text.push(format!("Answer: {}", request.answer));
        }
        if !request.error.is_empty() {
            text.push(format!("Error: {}", request.error));
        }
        Some(Found {
            kind: JOURNAL.into(),
            title: request.text,
            at: request.at,
            state: Some(request.status),
            text: text.join("\n"),
        })
    }

    fn rows(&self, from: usize, count: usize) -> Vec<Row> {
        let read = self.db.with(|c| {
            let mut statement = c.prepare(&format!(
                "{REQUEST} WHERE r.text IS NOT NULL AND r.text != '' ORDER BY r.started_at, r.id LIMIT ?1 OFFSET ?2"
            ))?;
            let rows = statement.query_map(params![count as i64, from as i64], request_of)?;
            rows.collect::<rusqlite::Result<Vec<Request>>>()
        });
        match read {
            Ok(requests) => requests.into_iter().map(row_of).collect(),
            Err(error) => {
                tracing::warn!(target: "search", "the journal is not read for the search: {error}");
                Vec::new()
            }
        }
    }
}
