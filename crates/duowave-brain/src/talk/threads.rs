//! The chat's store (docs/plans/own-agent/home-agent.md, stages 6 and 8; migration 0021): the threads and their lines.
//!
//! - A person has one general chat (`main`), made the first time something lands in it. What a room heard from
//!   nobody the home knows (a station's phrase: the household's voice) goes to the home's shared general chat, owner
//!   `household`. A person's «Чат» shows their own general chat and the home's shared one together: the room's talk
//!   is what anyone at home could hear (the memory's rule «кто мог слышать»), the panel's and the phone's are theirs.
//! - A project is a thread of its own (`project`) with a name and a folder `Projects/<name>` in DuoWave's home
//!   folder. It belongs to the person who opened it. Archived, it keeps its words; deleted, its lines go (its folder
//!   stays: files are the person's).
//! - A line is a phrase (`person`), an answer or a work's line (`character`), or a day of the general chat folded into
//!   one line (`system`). A line may carry a card (JSON): `{kind: work, work, state}` — a work's card, drawn from the
//!   work as it is now. While the memory is paused the words are not kept: the line keeps its card only.
//! - A request of the journal writes its words once: the pair (request, who) is unique.
//! - A line with words is in the home's search (search_sources.rs): written, moved, emptied, folded and deleted there
//!   in the same transaction as here.

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage::Db;
use crate::utils::ids::random_hex;

/// The owner of the home's shared general chat: the household's voice, nobody the home knows.
pub const HOUSEHOLD: &str = "household";

/// The longest project name.
pub const TITLE_MAX: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreadKind {
    Main,
    Project,
}

impl ThreadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ThreadKind::Main => "main",
            ThreadKind::Project => "project",
        }
    }

    fn parse(value: &str) -> ThreadKind {
        if value == "project" {
            ThreadKind::Project
        } else {
            ThreadKind::Main
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub id: String,
    pub kind: ThreadKind,
    pub owner: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub archived: bool,
    pub created_at: u64,
    pub updated_at: u64,
    /// The line under the title, the person's own (docs/plans/projects-board.md, §11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// Who leads its works (§7): `agent:<id>`, `system:<id>` or `person:<id>`; none — the home's order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    /// Its rule line (§5); none — the home's rights decide.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<Value>,
    /// When it was paused (§6): its works and timers are held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<u64>,
    /// The work folder its tasks go to, by id (§11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_folder: Option<String>,
    /// Who made it: a person's id; none — a station, an agent, or before the board.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
}

impl Thread {
    /// A project of the whole home: every person sees it.
    pub fn shared(&self) -> bool {
        self.owner == HOUSEHOLD
    }

    /// A project's folder by its own name, `<name>` of `Projects/<name>`; none for a folder elsewhere.
    pub fn folder_name(&self) -> Option<String> {
        let folder = self.folder.as_deref()?.strip_prefix(super::chat::PROJECTS)?.strip_prefix('/')?;
        (!folder.is_empty() && !folder.contains('/')).then(|| folder.to_string())
    }
}

/// A field of a project the board sets (docs/plans/projects-board.md, §11): its column and its new value.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Sub(Option<String>),
    Leader(Option<String>),
    Rules(Option<Value>),
    Paused(Option<u64>),
    WorkFolder(Option<String>),
    MadeBy(Option<String>),
    /// The thread's owner: `household` when shared, a person when back to one's own.
    Owner(String),
}

impl Field {
    /// The field's name in the event log (`project.change`).
    pub fn name(&self) -> &'static str {
        match self {
            Field::Sub(_) => "sub",
            Field::Leader(_) => "leader",
            Field::Rules(_) => "rules",
            Field::Paused(_) => "paused",
            Field::WorkFolder(_) => "work_folder",
            Field::MadeBy(_) => "made_by",
            Field::Owner(_) => "shared",
        }
    }
}

/// Who a line is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Person,
    Character,
    System,
}

impl Who {
    pub fn as_str(self) -> &'static str {
        match self {
            Who::Person => "person",
            Who::Character => "character",
            Who::System => "system",
        }
    }

    fn parse(value: &str) -> Who {
        match value {
            "person" => Who::Person,
            "system" => Who::System,
            _ => Who::Character,
        }
    }
}

/// A line as it is kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: i64,
    pub thread: String,
    pub at: u64,
    pub who: Who,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_id: Option<String>,
    /// How a phrase came in, who thought an answer (migration 0031, docs/plans/landing-chat-tasks.md §1). None: an
    /// old line, or a work's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
}

/// A line to keep.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewMessage {
    pub thread: String,
    pub at: u64,
    pub who: Option<Who>,
    pub text: String,
    pub card: Option<Value>,
    pub channel: Option<String>,
    pub device: Option<String>,
    pub said_by: Option<String>,
    pub request: Option<String>,
    pub episode_id: Option<String>,
    pub meta: Option<Value>,
}

const THREAD_COLUMNS: &str =
    "id, kind, owner, title, folder, archived, created_at, updated_at, sub, leader, rules, paused_at, work_folder, made_by";
const MESSAGE_COLUMNS: &str = "id, thread_id, at, who, text, card, channel, device, said_by, request, episode_id, meta";

fn number(row: &Row, index: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(index).map(|value| value.max(0) as u64)
}

fn thread_of(row: &Row) -> rusqlite::Result<Thread> {
    Ok(Thread {
        id: row.get(0)?,
        kind: ThreadKind::parse(&row.get::<_, String>(1)?),
        owner: row.get(2)?,
        title: row.get(3)?,
        folder: row.get(4)?,
        archived: row.get::<_, i64>(5)? != 0,
        created_at: number(row, 6)?,
        updated_at: number(row, 7)?,
        sub: row.get(8)?,
        leader: row.get(9)?,
        rules: row.get::<_, Option<String>>(10)?.and_then(|rules| serde_json::from_str(&rules).ok()),
        paused_at: row.get::<_, Option<i64>>(11)?.map(|at| at.max(0) as u64),
        work_folder: row.get(12)?,
        made_by: row.get(13)?,
    })
}

fn message_of(row: &Row) -> rusqlite::Result<Message> {
    let card: Option<String> = row.get(5)?;
    Ok(Message {
        id: row.get(0)?,
        thread: row.get(1)?,
        at: number(row, 2)?,
        who: Who::parse(&row.get::<_, String>(3)?),
        text: row.get(4)?,
        card: card.and_then(|card| serde_json::from_str(&card).ok()),
        channel: row.get(6)?,
        device: row.get(7)?,
        said_by: row.get(8)?,
        request: row.get(9)?,
        episode_id: row.get(10)?,
        meta: row.get::<_, Option<String>>(11)?.and_then(|meta| serde_json::from_str(&meta).ok()),
    })
}

/// A new thread's id: `t-` and 12 hex digits.
fn new_id() -> String {
    format!("t-{}", random_hex(6))
}

/// One thread.
pub fn thread(db: &Db, id: &str) -> rusqlite::Result<Option<Thread>> {
    db.with(|c| one_thread(c, id))
}

fn one_thread(c: &Connection, id: &str) -> rusqlite::Result<Option<Thread>> {
    c.query_row(&format!("SELECT {THREAD_COLUMNS} FROM talk_threads WHERE id = ?1"), [id], thread_of).optional()
}

/// Whether a work was asked for in a project's chat: its origin names a project thread. «Примерка» tells a thing for
/// work from one for the home by it (docs/plans/widgets-apps.md, §2).
pub fn work_in_project(db: &Db, work: &str) -> bool {
    db.with(|c| {
        c.query_row(
            "SELECT 1 FROM works w JOIN talk_threads t
               ON t.id = (CASE WHEN json_valid(w.origin) THEN json_extract(w.origin, '$.thread') END)
             WHERE w.id = ?1 AND t.kind = 'project'",
            [work],
            |_| Ok(()),
        )
        .optional()
    })
    .ok()
    .flatten()
    .is_some()
}

/// The project a work was asked for in: its origin's thread, when that thread is a project. A widget made there lands
/// on the project's desk (docs/plans/widgets-apps.md, stage 2, section 5).
pub fn project_of_work(db: &Db, work: &str) -> Option<String> {
    db.with(|c| {
        c.query_row(
            "SELECT t.id FROM works w JOIN talk_threads t
               ON t.id = (CASE WHEN json_valid(w.origin) THEN json_extract(w.origin, '$.thread') END)
             WHERE w.id = ?1 AND t.kind = 'project'",
            [work],
            |row| row.get::<_, String>(0),
        )
        .optional()
    })
    .ok()
    .flatten()
}

/// The general chat of `owner` (a person's id, or `household`), made when there is none yet.
pub fn main_of(db: &Db, owner: &str, now: u64) -> rusqlite::Result<Thread> {
    db.with(|c| {
        let found = c
            .query_row(
                &format!("SELECT {THREAD_COLUMNS} FROM talk_threads WHERE kind = 'main' AND owner = ?1"),
                [owner],
                thread_of,
            )
            .optional()?;
        if let Some(found) = found {
            return Ok(found);
        }
        let id = new_id();
        c.execute(
            "INSERT INTO talk_threads (id, kind, owner, title, created_at, updated_at) VALUES (?1, 'main', ?2, '', ?3, ?3)
             ON CONFLICT DO NOTHING",
            params![id, owner, now as i64],
        )?;
        c.query_row(
            &format!("SELECT {THREAD_COLUMNS} FROM talk_threads WHERE kind = 'main' AND owner = ?1"),
            [owner],
            thread_of,
        )
    })
}

/// A new project of `owner`.
pub fn create_project(db: &Db, owner: &str, title: &str, folder: Option<&str>, now: u64) -> rusqlite::Result<Thread> {
    let id = new_id();
    db.with(|c| {
        c.execute(
            "INSERT INTO talk_threads (id, kind, owner, title, folder, created_at, updated_at)
             VALUES (?1, 'project', ?2, ?3, ?4, ?5, ?5)",
            params![id, owner, title, folder, now as i64],
        )?;
        one_thread(c, &id).map(|thread| thread.expect("the project just made is there"))
    })
}

/// The threads `owner` sees: their general chat and the home's shared one, then their projects and the home's (made
/// at a station, by nobody the home knows), the latest first.
pub fn threads_of(db: &Db, owner: &str) -> rusqlite::Result<Vec<Thread>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {THREAD_COLUMNS} FROM talk_threads
             WHERE owner = ?1 OR owner = ?2
             ORDER BY kind = 'project', updated_at DESC"
        ))?;
        let rows = statement.query_map(params![owner, HOUSEHOLD], thread_of)?;
        rows.collect()
    })
}

/// Every project of the home, the latest first: a station's phrase may name any of them.
pub fn all_projects(db: &Db) -> rusqlite::Result<Vec<Thread>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {THREAD_COLUMNS} FROM talk_threads WHERE kind = 'project' ORDER BY updated_at DESC"
        ))?;
        let rows = statement.query_map([], thread_of)?;
        rows.collect()
    })
}

/// The projects whose folder is `folder` (`Projects/<name>`, the bus's `files/project/<name>`): one, or none for a
/// folder made by hand; more only if two projects were given one folder.
pub fn projects_of_folder(db: &Db, folder: &str) -> rusqlite::Result<Vec<Thread>> {
    db.with(|c| {
        let mut statement =
            c.prepare(&format!("SELECT {THREAD_COLUMNS} FROM talk_threads WHERE kind = 'project' AND folder = ?1"))?;
        let rows = statement.query_map([folder], thread_of)?;
        rows.collect()
    })
}

/// A project by its name, the person's own: the same name in any case.
pub fn project_named(db: &Db, owner: &str, title: &str) -> rusqlite::Result<Option<Thread>> {
    let wanted = title.trim().to_lowercase();
    Ok(threads_of(db, owner)?
        .into_iter()
        .find(|thread| thread.kind == ThreadKind::Project && thread.title.to_lowercase() == wanted))
}

/// A project's new name, folder or place in the archive.
pub fn update_project(
    db: &Db,
    id: &str,
    title: Option<&str>,
    folder: Option<&str>,
    archived: Option<bool>,
) -> rusqlite::Result<Option<Thread>> {
    db.with(|c| {
        if let Some(title) = title {
            c.execute("UPDATE talk_threads SET title = ?2 WHERE id = ?1 AND kind = 'project'", params![id, title])?;
            // The project's name is its lines' title in the search.
            super::search_sources::index_thread(c, id);
        }
        if let Some(folder) = folder {
            c.execute("UPDATE talk_threads SET folder = ?2 WHERE id = ?1 AND kind = 'project'", params![id, folder])?;
        }
        if let Some(archived) = archived {
            c.execute(
                "UPDATE talk_threads SET archived = ?2 WHERE id = ?1 AND kind = 'project'",
                params![id, archived],
            )?;
        }
        one_thread(c, id)
    })
}

/// A field of a project set (docs/plans/projects-board.md, §11): the project as it is now, or None when there is no
/// such project.
pub fn set_field(db: &Db, id: &str, field: &Field) -> rusqlite::Result<Option<Thread>> {
    db.with(|c| {
        let at = |value: Option<u64>| value.map(|at| at as i64);
        match field {
            Field::Sub(value) => {
                c.execute("UPDATE talk_threads SET sub = ?2 WHERE id = ?1 AND kind = 'project'", params![id, value])?
            }
            Field::Leader(value) => {
                c.execute("UPDATE talk_threads SET leader = ?2 WHERE id = ?1 AND kind = 'project'", params![id, value])?
            }
            Field::Rules(value) => c.execute(
                "UPDATE talk_threads SET rules = ?2 WHERE id = ?1 AND kind = 'project'",
                params![id, value.as_ref().map(Value::to_string)],
            )?,
            Field::Paused(value) => c.execute(
                "UPDATE talk_threads SET paused_at = ?2 WHERE id = ?1 AND kind = 'project'",
                params![id, at(*value)],
            )?,
            Field::WorkFolder(value) => c.execute(
                "UPDATE talk_threads SET work_folder = ?2 WHERE id = ?1 AND kind = 'project'",
                params![id, value],
            )?,
            Field::MadeBy(value) => c.execute(
                "UPDATE talk_threads SET made_by = ?2 WHERE id = ?1 AND kind = 'project'",
                params![id, value],
            )?,
            Field::Owner(owner) => {
                c.execute("UPDATE talk_threads SET owner = ?2 WHERE id = ?1 AND kind = 'project'", params![id, owner])?
            }
        };
        one_thread(c, id)
    })
}

/// The projects that are paused: the clock holds their timers (docs/plans/projects-board.md, §6).
pub fn paused_projects(db: &Db) -> Vec<String> {
    db.with(|c| {
        let mut statement =
            c.prepare("SELECT id FROM talk_threads WHERE kind = 'project' AND paused_at IS NOT NULL")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<String>>>()
    })
    .unwrap_or_default()
}

/// A project and its lines go. A general chat is never deleted.
pub fn delete_project(db: &Db, id: &str) -> rusqlite::Result<bool> {
    db.transaction(|t| {
        let found = t
            .query_row("SELECT kind FROM talk_threads WHERE id = ?1", [id], |row| row.get::<_, String>(0))
            .optional()?;
        if found.as_deref() != Some("project") {
            return Ok(false);
        }
        t.execute("DELETE FROM talk_messages WHERE thread_id = ?1", [id])?;
        t.execute("DELETE FROM talk_threads WHERE id = ?1", [id])?;
        // Its desk goes with it (docs/plans/widgets-apps.md, stage 2).
        super::desks::forget_project(t, id)?;
        super::search_sources::prune_lines(t);
        Ok(true)
    })
}

/// Keeps a line; the thread's time moves to it. None — this request's line of this kind is kept already.
pub fn append(db: &Db, line: NewMessage) -> rusqlite::Result<Option<Message>> {
    let who = line.who.unwrap_or(Who::Character);
    let card = line.card.as_ref().map(|card| card.to_string());
    let meta = line.meta.as_ref().filter(|meta| !meta.is_null()).map(|meta| meta.to_string());
    db.transaction(|t| {
        let added = t.execute(
            "INSERT INTO talk_messages
                 (thread_id, at, who, text, card, channel, device, said_by, request, episode_id, meta)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT DO NOTHING",
            params![
                line.thread,
                line.at as i64,
                who.as_str(),
                line.text,
                card,
                line.channel,
                line.device,
                line.said_by,
                line.request,
                line.episode_id,
                meta,
            ],
        )?;
        if added == 0 {
            return Ok(None);
        }
        let id = t.last_insert_rowid();
        t.execute(
            "UPDATE talk_threads SET updated_at = MAX(updated_at, ?2) WHERE id = ?1",
            params![line.thread, line.at as i64],
        )?;
        super::search_sources::index_line(t, id);
        t.query_row(&format!("SELECT {MESSAGE_COLUMNS} FROM talk_messages WHERE id = ?1"), [id], message_of).map(Some)
    })
}

/// The lines of these threads together in time order: the newest `limit` before the line `before`.
pub fn messages(db: &Db, threads: &[String], before: Option<i64>, limit: usize) -> rusqlite::Result<Vec<Message>> {
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    let marks = (0..threads.len()).map(|at| format!("?{}", at + 3)).collect::<Vec<_>>().join(", ");
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE thread_id IN ({marks}) AND (?1 IS NULL OR id < ?1)
             ORDER BY at DESC, id DESC LIMIT ?2"
        ))?;
        let mut values: Vec<rusqlite::types::Value> =
            vec![before.map(rusqlite::types::Value::Integer).unwrap_or(rusqlite::types::Value::Null)];
        values.push(rusqlite::types::Value::Integer(limit as i64));
        values.extend(threads.iter().map(|thread| rusqlite::types::Value::Text(thread.clone())));
        let rows = statement.query_map(rusqlite::params_from_iter(values), message_of)?;
        let mut found: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
        found.reverse();
        Ok(found)
    })
}

/// The lines of one work in the threads (docs/plans/projects-board.md, §12, `?work=`): those whose card names it, the
/// newest `limit`, before `before`.
pub fn messages_of_work(
    db: &Db,
    threads: &[String],
    work: &str,
    before: Option<i64>,
    limit: usize,
) -> rusqlite::Result<Vec<Message>> {
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    let marks = (0..threads.len()).map(|at| format!("?{}", at + 4)).collect::<Vec<_>>().join(", ");
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE thread_id IN ({marks}) AND (?1 IS NULL OR id < ?1)
               AND card IS NOT NULL AND json_valid(card) AND json_extract(card, '$.work') = ?3
             ORDER BY at DESC, id DESC LIMIT ?2"
        ))?;
        let mut values: Vec<rusqlite::types::Value> =
            vec![before.map(rusqlite::types::Value::Integer).unwrap_or(rusqlite::types::Value::Null)];
        values.push(rusqlite::types::Value::Integer(limit as i64));
        values.push(rusqlite::types::Value::Text(work.to_string()));
        values.extend(threads.iter().map(|thread| rusqlite::types::Value::Text(thread.clone())));
        let rows = statement.query_map(rusqlite::params_from_iter(values), message_of)?;
        let mut found: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
        found.reverse();
        Ok(found)
    })
}

/// The last line of a thread.
pub fn last_line(db: &Db, thread: &str) -> rusqlite::Result<Option<Message>> {
    db.with(|c| {
        c.query_row(
            &format!(
                "SELECT {MESSAGE_COLUMNS} FROM talk_messages WHERE thread_id = ?1 ORDER BY at DESC, id DESC LIMIT 1"
            ),
            [thread],
            message_of,
        )
        .optional()
    })
}

/// One line by its id.
pub fn line(db: &Db, id: i64) -> rusqlite::Result<Option<Message>> {
    db.with(|c| {
        c.query_row(&format!("SELECT {MESSAGE_COLUMNS} FROM talk_messages WHERE id = ?1"), [id], message_of).optional()
    })
}

/// A line's card changes in place (an answer to it); its words and its time stay. False — no such line.
pub fn set_card(db: &Db, id: i64, card: &Value) -> rusqlite::Result<bool> {
    db.with(|c| Ok(c.execute("UPDATE talk_messages SET card = ?2 WHERE id = ?1", params![id, card.to_string()])? > 0))
}

/// A line says something else now, at `at`: a work's question asked again in other words takes its unanswered line's
/// place (the hand check of 11.12, finding 24). False — no such line.
pub fn set_line(db: &Db, id: i64, text: &str, card: &Value, at: u64) -> rusqlite::Result<bool> {
    db.transaction(|t| {
        let changed = t.execute(
            "UPDATE talk_messages SET text = ?2, card = ?3, at = ?4 WHERE id = ?1",
            params![id, text, card.to_string(), at as i64],
        )? > 0;
        if changed {
            t.execute(
                "UPDATE talk_threads SET updated_at = MAX(updated_at, ?2)
                 WHERE id = (SELECT thread_id FROM talk_messages WHERE id = ?1)",
                params![id, at as i64],
            )?;
            super::search_sources::index_line(t, id);
        }
        Ok(changed)
    })
}

/// `?first, ?first+1, …` for a list of `count` values.
fn marks(first: usize, count: usize) -> String {
    (0..count).map(|at| format!("?{}", at + first)).collect::<Vec<_>>().join(", ")
}

/// The person's own phrases (`who = person`) in these threads since `since`, the newest `limit`, the newest first.
pub fn own_lines(db: &Db, threads: &[String], since: u64, limit: usize) -> rusqlite::Result<Vec<Message>> {
    if threads.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE thread_id IN ({}) AND who = 'person' AND at >= ?1 AND text != ''
             ORDER BY at DESC, id DESC LIMIT ?2",
            marks(3, threads.len())
        ))?;
        let mut values: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Integer(since as i64), rusqlite::types::Value::Integer(limit as i64)];
        values.extend(threads.iter().map(|thread| rusqlite::types::Value::Text(thread.clone())));
        let rows = statement.query_map(rusqlite::params_from_iter(values), message_of)?;
        rows.collect()
    })
}

/// The newest own phrase's id in these threads (0 — none): a mark that something was said since.
pub fn newest_own(db: &Db, threads: &[String]) -> rusqlite::Result<i64> {
    if threads.is_empty() {
        return Ok(0);
    }
    db.with(|c| {
        c.query_row(
            &format!(
                "SELECT COALESCE(MAX(id), 0) FROM talk_messages WHERE thread_id IN ({}) AND who = 'person'",
                marks(1, threads.len())
            ),
            rusqlite::params_from_iter(threads.iter()),
            |row| row.get::<_, i64>(0),
        )
    })
}

/// The lines of a thread with a card of this kind from this app (`card.app`), at or after `since`, the newest first.
pub fn app_cards(
    db: &Db,
    thread: &str,
    kind: &str,
    app: &str,
    since: u64,
    limit: usize,
) -> rusqlite::Result<Vec<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE thread_id = ?1 AND card IS NOT NULL AND json_extract(card, '$.kind') = ?2
               AND json_extract(card, '$.app') = ?3 AND at >= ?4
             ORDER BY at DESC, id DESC LIMIT ?5"
        ))?;
        let rows = statement.query_map(params![thread, kind, app, since as i64, limit as i64], message_of)?;
        rows.collect()
    })
}

/// The lines that carry a card of this work, in time order: the last one is drawn whole, the earlier ones fold. Only
/// the work's own cards: a sheet of its question (`sheet`) is a line beside them.
pub fn work_lines(db: &Db, work: &str) -> rusqlite::Result<Vec<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE card IS NOT NULL AND json_extract(card, '$.work') = ?1
               AND COALESCE(json_extract(card, '$.kind'), 'work') = 'work' ORDER BY at, id"
        ))?;
        let rows = statement.query_map([work], message_of)?;
        rows.collect()
    })
}

/// The lines that carry an outbox item's card (`card.kind` `outbox`, `card.id`). A person's tap is rare: no index.
pub fn outbox_lines(db: &Db, item: &str) -> rusqlite::Result<Vec<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE card IS NOT NULL AND json_extract(card, '$.kind') = 'outbox' AND json_extract(card, '$.id') = ?1
             ORDER BY at, id"
        ))?;
        let rows = statement.query_map([item], message_of)?;
        rows.collect()
    })
}

/// A request's answer line (`who = character`), if the chat kept it; and whether a card of the kit's parts (`result`)
/// already stands right under it — one card an answer (docs/plans/landing-chat-tasks.md §4.3).
pub fn answer_of(db: &Db, request: &str) -> rusqlite::Result<Option<(Message, bool)>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages WHERE request = ?1 AND who = 'character' ORDER BY id LIMIT 1"
        ))?;
        let Some(answer) = statement.query_map([request], message_of)?.next().transpose()? else { return Ok(None) };
        let carded: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM talk_messages
             WHERE thread_id = ?1 AND at > ?2 AND at <= ?2 + 50 AND card IS NOT NULL
               AND json_extract(card, '$.kind') = 'result')",
            params![answer.thread, answer.at as i64],
            |row| row.get(0),
        )?;
        Ok(Some((answer, carded)))
    })
}

/// The sheet lines of a work (`card.kind` `sheet`), oldest first. A work has few: no index.
pub fn sheet_lines(db: &Db, work: &str) -> rusqlite::Result<Vec<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE card IS NOT NULL AND json_extract(card, '$.kind') = 'sheet' AND json_extract(card, '$.work') = ?1
             ORDER BY at, id"
        ))?;
        let rows = statement.query_map([work], message_of)?;
        rows.collect()
    })
}

/// A computer's timer is gone (docs/plans/landing-chat-tasks.md §4.4): its line (`card.kind` `timer`, `card.timer`)
/// keeps how it ended — `rang` at `at`, `cancelled`, `missed` — as a work's line keeps `then`. The threads whose line
/// changed. A timer is rare: no index.
pub fn end_timer_line(db: &Db, timer: &str, end: &str, at: u64) -> rusqlite::Result<Vec<String>> {
    db.with(|c| {
        let mut statement = c.prepare(
            "SELECT id, thread_id, card FROM talk_messages
             WHERE card IS NOT NULL AND json_extract(card, '$.kind') = 'timer' AND json_extract(card, '$.timer') = ?1",
        )?;
        let found = statement
            .query_map([timer], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut changed = Vec::new();
        for (id, thread, card) in found {
            let Ok(mut card) = serde_json::from_str::<Value>(&card) else { continue };
            card["end"] = Value::String(end.to_string());
            card["endAt"] = Value::from(at);
            c.execute("UPDATE talk_messages SET card = ?2 WHERE id = ?1", params![id, card.to_string()])?;
            changed.push(thread);
        }
        Ok(changed)
    })
}

/// A line moves to another thread («перенеси в „Переезд“»).
pub fn move_line(db: &Db, id: i64, thread: &str) -> rusqlite::Result<bool> {
    db.with(|c| {
        let moved = c.execute("UPDATE talk_messages SET thread_id = ?2 WHERE id = ?1", params![id, thread])? > 0;
        // Its chat's owner and name come with it.
        super::search_sources::index_line(c, id);
        Ok(moved)
    })
}

/// The lines with the memory's copy `episode` lose their words («Забудь совсем», decision 7): a card stays.
pub fn erase_episode(db: &Db, episode: &str) -> rusqlite::Result<usize> {
    db.transaction(|t| {
        let cleared =
            t.execute("UPDATE talk_messages SET text = '' WHERE episode_id = ?1 AND card IS NOT NULL", [episode])?;
        let removed = t.execute("DELETE FROM talk_messages WHERE episode_id = ?1 AND card IS NULL", [episode])?;
        // Forgotten for the search too.
        super::search_sources::prune_lines(t);
        Ok(cleared + removed)
    })
}

/// The general chats' lines older than `before` on a day not folded yet, by day (`YYYY-MM-DD` of `day_of`): D2 keeps
/// a general chat's words for 7 days, then one line per day.
pub fn old_main_days(
    db: &Db,
    before: u64,
    day_of: impl Fn(u64) -> String,
) -> rusqlite::Result<Vec<(String, String, Vec<Message>)>> {
    let lines: Vec<Message> = db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {} FROM talk_messages m JOIN talk_threads t ON t.id = m.thread_id
             WHERE t.kind = 'main' AND m.at < ?1 AND m.who != 'system' ORDER BY m.thread_id, m.at, m.id",
            MESSAGE_COLUMNS.split(", ").map(|column| format!("m.{column}")).collect::<Vec<_>>().join(", ")
        ))?;
        let rows = statement.query_map([before as i64], message_of)?;
        rows.collect()
    })?;
    let mut days: Vec<(String, String, Vec<Message>)> = Vec::new();
    for line in lines {
        let day = day_of(line.at);
        match days.last_mut() {
            Some((thread, last, group)) if *thread == line.thread && *last == day => group.push(line),
            _ => days.push((line.thread.clone(), day, vec![line])),
        }
    }
    Ok(days)
}

/// One day of a general chat folds: its lines go, one line of the day stays in their place.
pub fn fold_day(db: &Db, thread: &str, ids: &[i64], line: NewMessage) -> rusqlite::Result<()> {
    db.transaction(|t| {
        for id in ids {
            t.execute("DELETE FROM talk_messages WHERE id = ?1 AND thread_id = ?2", params![id, thread])?;
        }
        let card = line.card.as_ref().map(|card| card.to_string());
        t.execute(
            "INSERT INTO talk_messages (thread_id, at, who, text, card) VALUES (?1, ?2, 'system', ?3, ?4)",
            params![thread, line.at as i64, line.text, card],
        )?;
        let day = t.last_insert_rowid();
        super::search_sources::prune_lines(t);
        super::search_sources::index_line(t, day);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(thread: &str, at: u64, who: Who, text: &str) -> NewMessage {
        NewMessage { thread: thread.into(), at, who: Some(who), text: text.into(), ..NewMessage::default() }
    }

    #[test]
    fn a_general_chat_is_made_once_and_projects_belong_to_their_owner() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 10).unwrap();
        assert_eq!((mine.kind, mine.owner.as_str()), (ThreadKind::Main, "u-1"));
        assert_eq!(main_of(&db, "u-1", 20).unwrap().id, mine.id, "one general chat per person");
        let home = main_of(&db, HOUSEHOLD, 10).unwrap();
        let moving = create_project(&db, "u-1", "Переезд", Some("Projects/Переезд"), 30).unwrap();
        create_project(&db, "u-2", "Чужой", None, 40).unwrap();

        let shared = create_project(&db, HOUSEHOLD, "Дача", None, 50).unwrap();
        let seen: Vec<String> = threads_of(&db, "u-1").unwrap().into_iter().map(|thread| thread.id).collect();
        assert!(seen.contains(&mine.id) && seen.contains(&home.id) && seen.contains(&moving.id), "{seen:?}");
        assert!(seen.contains(&shared.id), "a project made at a station is the whole home's");
        assert_eq!(seen.len(), 4, "another person's project is not seen");
        assert_eq!(all_projects(&db).unwrap().len(), 3);
        assert_eq!(project_named(&db, "u-1", "переезд").unwrap().map(|thread| thread.id), Some(moving.id.clone()));
        assert_eq!(project_named(&db, "u-2", "Переезд").unwrap(), None);

        let archived = update_project(&db, &moving.id, Some("Переезд в Тбилиси"), None, Some(true)).unwrap().unwrap();
        assert!(archived.archived);
        assert_eq!(archived.title, "Переезд в Тбилиси");
        assert!(!delete_project(&db, &mine.id).unwrap(), "a general chat is never deleted");
        assert!(delete_project(&db, &moving.id).unwrap());
        assert_eq!(thread(&db, &moving.id).unwrap(), None);
    }

    /// A work asked for in a project's chat is a work thing; one of the general chat, of a station or of nothing known
    /// is not.
    #[test]
    fn a_work_is_in_a_project_when_its_origin_names_a_project_thread() {
        use crate::core::origin::{Activator, Origin};
        use crate::talk::works::{NewWork, Works};
        let db = std::sync::Arc::new(Db::memory());
        let project = create_project(&db, "u-1", "Кофейня", None, 10).unwrap();
        let general = main_of(&db, "u-1", 10).unwrap();
        let works = Works::open(Some(db.clone()));
        let new = |thread: Option<&str>| NewWork {
            kind: "app",
            face: None,
            executor: "workshop".into(),
            target: None,
            title: "Выручка".into(),
            brief: "Выручка за день".into(),
            origin: Origin::computer(Activator::Text).in_thread(thread.map(str::to_string)),
            again: false,
        };
        let at_work = works.create(new(Some(&project.id)));
        let at_home = works.create(new(Some(&general.id)));
        let nowhere = works.create(new(None));
        assert!(work_in_project(&db, &at_work.id));
        assert!(!work_in_project(&db, &at_home.id) && !work_in_project(&db, &nowhere.id));
        assert!(!work_in_project(&db, "no-such-work"));
    }

    #[test]
    fn a_work_names_its_project() {
        use crate::core::origin::{Activator, Origin};
        use crate::talk::works::{NewWork, Works};
        let db = std::sync::Arc::new(Db::memory());
        let project = create_project(&db, "u-1", "Кофейня", None, 10).unwrap();
        let general = main_of(&db, "u-1", 10).unwrap();
        let works = Works::open(Some(db.clone()));
        let new = |thread: Option<&str>| NewWork {
            kind: "app",
            face: None,
            executor: "workshop".into(),
            target: None,
            title: "Выручка".into(),
            brief: "Выручка за день".into(),
            origin: Origin::computer(Activator::Text).in_thread(thread.map(str::to_string)),
            again: false,
        };
        let at_work = works.create(new(Some(&project.id)));
        let at_home = works.create(new(Some(&general.id)));
        assert_eq!(project_of_work(&db, &at_work.id), Some(project.id.clone()));
        assert_eq!(project_of_work(&db, &at_home.id), None, "a general chat is no project");
        assert_eq!(project_of_work(&db, "no-such-work"), None);
    }

    #[test]
    fn deleting_a_project_forgets_its_desk() {
        let db = Db::memory();
        let project = create_project(&db, "u-1", "Кофейня", None, 10).unwrap();
        let other = create_project(&db, "u-1", "Ремонт", None, 10).unwrap();
        for thread in [&project.id, &other.id] {
            db.with(|c| {
                c.execute(
                    "INSERT INTO state (kind, device, items, updated_at) VALUES ('desk', ?1, '[{\"v\":1}]', 'now')",
                    [super::super::desks::project_row(thread)],
                )
            })
            .unwrap();
        }
        assert!(delete_project(&db, &project.id).unwrap());
        assert_eq!(super::super::desks::kept(&db, &super::super::desks::project_row(&project.id)).unwrap(), None);
        assert!(super::super::desks::kept(&db, &super::super::desks::project_row(&other.id)).unwrap().is_some());
    }

    #[test]
    fn lines_come_together_in_time_order_and_a_request_writes_its_words_once() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 0).unwrap().id;
        let home = main_of(&db, HOUSEHOLD, 0).unwrap().id;
        append(&db, line(&home, 100, Who::Person, "Ди, найди подарок маме")).unwrap();
        append(&db, line(&mine, 200, Who::Person, "А можно к четвергу?")).unwrap();
        let said = NewMessage { request: Some("r-1".into()), ..line(&mine, 300, Who::Character, "Можно.") };
        assert!(append(&db, said.clone()).unwrap().is_some());
        assert_eq!(append(&db, said).unwrap(), None, "the same request's answer is kept once");

        let both = messages(&db, &[mine.clone(), home.clone()], None, 50).unwrap();
        let texts: Vec<&str> = both.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Ди, найди подарок маме", "А можно к четвергу?", "Можно."]);
        let page = messages(&db, &[mine.clone(), home.clone()], None, 2).unwrap();
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].text, "А можно к четвергу?", "a page is the newest lines, in time order");
        let older = messages(&db, &[mine.clone(), home], Some(page[0].id), 50).unwrap();
        assert_eq!(older.len(), 1);
        assert_eq!(thread(&db, &mine).unwrap().unwrap().updated_at, 300, "the thread's time is its last line's");
    }

    #[test]
    fn a_work_s_lines_are_found_and_an_erase_leaves_the_card() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 0).unwrap().id;
        let card = json!({ "kind": "work", "work": "w-1", "state": "working" });
        append(
            &db,
            NewMessage {
                card: Some(card.clone()),
                episode_id: Some("e-1".into()),
                ..line(&mine, 10, Who::Character, "Разбираю.")
            },
        )
        .unwrap();
        append(&db, NewMessage { episode_id: Some("e-1".into()), ..line(&mine, 5, Who::Person, "Разбери почту") })
            .unwrap();
        append(&db, NewMessage { card: Some(card), ..line(&mine, 20, Who::Character, "Готово.") }).unwrap();
        assert_eq!(work_lines(&db, "w-1").unwrap().len(), 2);
        assert_eq!(erase_episode(&db, "e-1").unwrap(), 2);
        let left = messages(&db, &[mine], None, 50).unwrap();
        let texts: Vec<&str> = left.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["", "Готово."], "the phrase goes, the answer's card stays without its words");
    }

    #[test]
    fn old_days_of_a_general_chat_fold_into_one_line() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 0).unwrap().id;
        let moving = create_project(&db, "u-1", "Переезд", None, 0).unwrap().id;
        for (at, text) in [(1, "утро"), (2, "день"), (100, "другой день")] {
            append(&db, line(&mine, at, Who::Person, text)).unwrap();
        }
        append(&db, line(&moving, 1, Who::Person, "в проекте")).unwrap();
        let days =
            old_main_days(&db, 1000, |at| if at < 50 { "2026-11-17".into() } else { "2026-11-18".into() }).unwrap();
        assert_eq!(days.len(), 2, "a project's words are not folded");
        let (thread, day, lines) = &days[0];
        assert_eq!((thread.as_str(), day.as_str(), lines.len()), (mine.as_str(), "2026-11-17", 2));
        let ids: Vec<i64> = lines.iter().map(|line| line.id).collect();
        let folded =
            NewMessage { card: Some(json!({ "kind": "day", "day": day })), ..line(&mine, 1, Who::System, "Итог") };
        fold_day(&db, &mine, &ids, folded).unwrap();
        let left = messages(&db, &[mine], None, 50).unwrap();
        let texts: Vec<&str> = left.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Итог", "другой день"]);
        assert_eq!(
            old_main_days(&db, 1000, |_| "2026-11-17".into()).unwrap().len(),
            1,
            "a folded day is not folded again"
        );
    }
}
