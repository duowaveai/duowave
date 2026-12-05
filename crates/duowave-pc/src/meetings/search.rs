//! Meetings in the home's search (docs/architecture/search.md): a recorded meeting is a thing «meetings» the model and
//! the agent can find («what did we agree with the client on Friday?») and open whole. Its row holds the notes and the
//! transcript, who said what. It is whose the person was who recorded it (library.rs, `owner`), so the household's
//! voice at a speaker never reads a person's meeting aloud. Written when a meeting is saved and when its notes are
//! made; it goes with the meeting.

use std::sync::{Arc, Weak};

use duowave_meetings::checkpoints::{Recorded, State};
use duowave_meetings::transcript::Who;

use super::library::Library;
use super::MeetingsService;
use crate::search::{index, Found, Row, SearchSource, Seeker, OPEN_MAX};
use crate::storage::Db;
use crate::talk::search_sources::when;

/// The meetings' kind in the search.
pub const MEETINGS: &str = "meetings";

fn side(who: Who) -> &'static str {
    match who {
        Who::You => "You",
        Who::Others => "Others",
    }
}

fn started_ms(recorded: &Recorded) -> u64 {
    recorded.info.started.timestamp_millis().max(0) as u64
}

/// The notes' title, or when the meeting was.
fn title_of(recorded: &Recorded) -> String {
    recorded
        .summary
        .as_ref()
        .and_then(|summary| summary.title().map(str::to_string))
        .unwrap_or_else(|| format!("A meeting on {}", when(started_ms(recorded))))
}

/// What the model reads of a meeting: its notes first, then the transcript, a line for each side's piece.
fn text_of(recorded: &Recorded) -> String {
    let mut text = Vec::new();
    if let Some(summary) = &recorded.summary {
        text.push(format!("Notes:\n{}", summary.text));
    }
    if !recorded.transcript.is_empty() {
        let lines: Vec<String> = recorded
            .transcript
            .segments
            .iter()
            .map(|segment| format!("{}: {}", side(segment.who), segment.text))
            .collect();
        text.push(format!("Transcript:\n{}", lines.join("\n")));
    }
    text.join("\n\n")
}

fn state_of(recorded: &Recorded) -> String {
    match recorded.info.state {
        State::Recording => "recording",
        State::Finished => "finished",
        State::Cut => "cut",
    }
    .to_string()
}

pub fn row_of(recorded: &Recorded, owner: &str) -> Row {
    Row {
        kind: MEETINGS.into(),
        id: recorded.info.id.clone(),
        owner: owner.into(),
        at: started_ms(recorded),
        title: title_of(recorded),
        body: text_of(recorded),
        state: Some(state_of(recorded)),
    }
}

/// Writes a meeting's row; a failure is said in the log and costs the meeting nothing.
pub fn put(db: &Db, recorded: &Recorded) {
    let row = row_of(recorded, &Library::owner(&recorded.folder));
    if let Err(error) = db.with(|conn| index::put(conn, &row)) {
        tracing::warn!(target: "search", "a meeting is not in the search: {error}");
    }
}

/// A removed meeting leaves the search.
pub fn remove(db: &Db, id: &str) {
    if let Err(error) = db.with(|conn| index::remove(conn, MEETINGS, id)) {
        tracing::warn!(target: "search", "a removed meeting stays in the search: {error}");
    }
}

/// The meetings as the search sees them: the library the service opens when the gateway starts, after the search is
/// made. Before it, and on a gateway without a data folder, there are none.
pub struct MeetingsSource {
    service: Weak<MeetingsService>,
}

impl MeetingsSource {
    pub fn new(service: &Arc<MeetingsService>) -> Arc<MeetingsSource> {
        Arc::new(MeetingsSource { service: Arc::downgrade(service) })
    }

    fn library(&self) -> Option<Arc<Library>> {
        self.service.upgrade()?.library()
    }
}

impl SearchSource for MeetingsSource {
    fn kind(&self) -> &'static str {
        MEETINGS
    }

    fn about(&self) -> &'static str {
        "meetings and calls recorded on this computer: their notes and the transcript, who said what"
    }

    fn open(&self, id: &str, who: &Seeker) -> Option<Found> {
        let recorded = self.library()?.get(id.trim())?;
        if !who.sees(&Library::owner(&recorded.folder)) {
            return None;
        }
        let mut text = format!(
            "A meeting on {}, {} min.\n\n{}",
            when(started_ms(&recorded)),
            recorded.info.length_ms.div_ceil(60_000),
            text_of(&recorded)
        );
        if text.chars().count() > OPEN_MAX {
            text = text.chars().take(OPEN_MAX).collect::<String>() + "…";
        }
        Some(Found {
            kind: MEETINGS.into(),
            title: title_of(&recorded),
            at: started_ms(&recorded),
            state: Some(state_of(&recorded)),
            text,
        })
    }

    fn rows(&self, from: usize, count: usize) -> Vec<Row> {
        let Some(library) = self.library() else { return Vec::new() };
        library
            .list()
            .into_iter()
            .skip(from)
            .take(count)
            .filter_map(|listed| library.get(&listed.id))
            .map(|recorded| row_of(&recorded, &Library::owner(&recorded.folder)))
            .collect()
    }
}
