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
//! - A line may belong to a task (`task`, migration 0035; docs/plans/task-threads.md, section 2): the task's talk is
//!   lines of this same table, so its question or its end is one line, seen in the chat and in the task. A line said
//!   inside the task has `side`: the task shows it, the chat's column does not. Whatever reads the chat's column here
//!   leaves such lines out (`COLUMN`).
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
    /// The task it belongs to (migration 0035); none — a line of the chat alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// Said inside the task: the chat's column does not show it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub side: bool,
    /// What it points at: `{result, version, place?}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<Value>,
    /// The marks it carries (talk/marks.rs): `{id, marks[]}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marks: Option<Value>,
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
    pub task: Option<String>,
    pub side: bool,
    pub about: Option<Value>,
    pub marks: Option<Value>,
}

const THREAD_COLUMNS: &str =
    "id, kind, owner, title, folder, archived, created_at, updated_at, sub, leader, rules, paused_at, work_folder, made_by";
const MESSAGE_COLUMNS: &str =
    "id, thread_id, at, who, text, card, channel, device, said_by, request, episode_id, meta, task, side, about, marks";
/// The lines a chat's column shows: those said inside a task are the task's alone.
const COLUMN: &str = "side = 0";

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
        task: row.get(12)?,
        side: row.get(13)?,
        about: row.get::<_, Option<String>>(14)?.and_then(|about| serde_json::from_str(&about).ok()),
        marks: row.get::<_, Option<String>>(15)?.and_then(|marks| serde_json::from_str(&marks).ok()),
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
    let about = line.about.as_ref().filter(|about| !about.is_null()).map(|about| about.to_string());
    let marks = line.marks.as_ref().map(|marks| marks.to_string());
    db.transaction(|t| {
        let added = t.execute(
            "INSERT INTO talk_messages
                 (thread_id, at, who, text, card, channel, device, said_by, request, episode_id, meta, task, side, about,
                  marks)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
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
                line.task,
                line.side,
                about,
                marks,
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

/// The lines that stand before the line `?1` in a chat, or all of them with none. Lines stand by their time, and a card
/// (`Chat::app_card_line`) and a folded day (`fold_day`) are written after newer lines with a time before theirs: by
/// its number alone such a line would be on no page of the ones before. A line that is gone meanwhile is known by its number only.
const BEFORE: &str = "(?1 IS NULL OR CASE WHEN EXISTS (SELECT 1 FROM talk_messages WHERE id = ?1)
                 THEN (at, id) < (SELECT at, id FROM talk_messages WHERE id = ?1) ELSE id < ?1 END)";

/// The lines of these threads together in time order: the newest `limit` before the line `before`.
pub fn messages(db: &Db, threads: &[String], before: Option<i64>, limit: usize) -> rusqlite::Result<Vec<Message>> {
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    let marks = (0..threads.len()).map(|at| format!("?{}", at + 3)).collect::<Vec<_>>().join(", ");
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE thread_id IN ({marks}) AND {COLUMN} AND {BEFORE}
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

/// The chat's lines of one work in the threads (docs/plans/projects-board.md, §12, `?work=`): those whose card names
/// it, the newest `limit`, before `before`.
pub fn messages_of_work(
    db: &Db,
    threads: &[String],
    work: &str,
    before: Option<i64>,
    limit: usize,
) -> rusqlite::Result<Vec<Message>> {
    let its = "card IS NOT NULL AND json_valid(card) AND json_extract(card, '$.work') = ?3";
    messages_with(db, threads, its, work, before, limit)
}

/// The lines of these threads about one result: the words that point at it or mark it, and their answers.
pub fn messages_about(
    db: &Db,
    threads: &[String],
    result: &str,
    before: Option<i64>,
    limit: usize,
) -> rusqlite::Result<Vec<Message>> {
    let its = "(IFNULL(json_extract(about, '$.result') = ?3, 0) OR IFNULL(instr(marks, ?3) > 0, 0))";
    let or_answers =
        format!("({its} OR request IN (SELECT request FROM talk_messages WHERE request IS NOT NULL AND {its}))");
    messages_with(db, threads, &or_answers, result, before, limit)
}

/// The lines of these threads that `its` picks, `?3` in it being `of`: the newest `limit`, before `before`.
fn messages_with(
    db: &Db,
    threads: &[String],
    its: &str,
    of: &str,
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
             WHERE thread_id IN ({marks}) AND {COLUMN} AND {BEFORE}
               AND {its}
             ORDER BY at DESC, id DESC LIMIT ?2"
        ))?;
        let mut values: Vec<rusqlite::types::Value> =
            vec![before.map(rusqlite::types::Value::Integer).unwrap_or(rusqlite::types::Value::Null)];
        values.push(rusqlite::types::Value::Integer(limit as i64));
        values.push(rusqlite::types::Value::Text(of.to_string()));
        values.extend(threads.iter().map(|thread| rusqlite::types::Value::Text(thread.clone())));
        let rows = statement.query_map(rusqlite::params_from_iter(values), message_of)?;
        let mut found: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
        found.reverse();
        Ok(found)
    })
}

/// The lines of a task, those of the chat and those said inside it, in time order: the newest `limit` before the line
/// `before` (docs/plans/task-threads.md, section 2).
pub fn messages_of_task(db: &Db, task: &str, before: Option<i64>, limit: usize) -> rusqlite::Result<Vec<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE task = ?1 AND (?2 IS NULL OR (at, id) < (SELECT at, id FROM talk_messages WHERE id = ?2))
             ORDER BY at DESC, id DESC LIMIT ?3"
        ))?;
        let rows = statement.query_map(params![task, before, limit as i64], message_of)?;
        let mut found: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
        found.reverse();
        Ok(found)
    })
}

/// The person's last words inside each task of these chats since `since`, the newest first, `limit` tasks at most.
pub fn said_inside(db: &Db, threads: &[String], since: u64, limit: usize) -> rusqlite::Result<Vec<Message>> {
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages
             WHERE id IN (
                 SELECT MAX(id) FROM talk_messages
                 WHERE side = 1 AND task IS NOT NULL AND who = 'person' AND text != '' AND at >= ?1
                   AND thread_id IN ({})
                 GROUP BY task
             )
             ORDER BY at DESC, id DESC LIMIT ?2",
            marks(3, threads.len())
        ))?;
        let mut values: Vec<rusqlite::types::Value> = vec![(since as i64).into(), (limit as i64).into()];
        values.extend(threads.iter().map(|thread| thread.clone().into()));
        let rows = statement.query_map(rusqlite::params_from_iter(values), message_of)?;
        rows.collect()
    })
}

/// How many lines with words the talk of each of these tasks has: the task's row in the chat says it.
pub fn sizes_of_tasks(db: &Db, tasks: &[String]) -> rusqlite::Result<std::collections::HashMap<String, u64>> {
    if tasks.is_empty() {
        return Ok(Default::default());
    }
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT task, COUNT(*) FROM talk_messages WHERE task IN ({}) AND text != '' GROUP BY task",
            marks(1, tasks.len())
        ))?;
        let rows = statement.query_map(rusqlite::params_from_iter(tasks.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?.max(0) as u64))
        })?;
        rows.collect()
    })
}

/// The chat's line that holds a task's row: the last one that says a run of it began. None: the chat has no such line
/// (the task began by itself, or the chat folded that day).
pub fn row_line(db: &Db, task: &str) -> rusqlite::Result<Option<i64>> {
    db.with(|c| {
        c.query_row(
            "SELECT MAX(id) FROM talk_messages
             WHERE task = ?1 AND side = 0 AND json_extract(card, '$.kind') = 'work'
               AND json_extract(card, '$.state') IN ('queued', 'working', 'paused')
               AND json_extract(card, '$.asks') IS NULL",
            [task],
            |row| row.get(0),
        )
    })
}

/// The lines of a request are a task's: the phrase that began the task, words said to it in the chat.
pub fn give_to_task(db: &Db, request: &str, task: &str) -> rusqlite::Result<usize> {
    db.with(|c| c.execute("UPDATE talk_messages SET task = ?2 WHERE request = ?1 AND task IS NULL", [request, task]))
}

/// One line is a task's: a phrase no request carried.
pub fn give_line_to_task(db: &Db, line: i64, task: &str) -> rusqlite::Result<usize> {
    db.with(|c| c.execute("UPDATE talk_messages SET task = ?2 WHERE id = ?1 AND task IS NULL", params![line, task]))
}

/// A task goes on in another chat: its lines go along.
pub fn move_task(db: &Db, task: &str, thread: &str) -> rusqlite::Result<usize> {
    db.transaction(|t| {
        let moved = t.execute("UPDATE talk_messages SET thread_id = ?2 WHERE task = ?1", [task, thread])?;
        super::search_sources::index_thread(t, thread);
        Ok(moved)
    })
}

/// In a mark of who saw a thing: everyone. It was there before the marks were kept, so it is no news for anyone.
pub const EVERYONE: &str = "*";

/// This person looked at a task: its end until now is no news for them.
pub fn see_task(db: &Db, task: &str, who: &str, at: u64) -> rusqlite::Result<usize> {
    db.with(|c| {
        c.execute(
            "INSERT INTO talk_task_seen (task, who, at) VALUES (?1, ?2, ?3)
             ON CONFLICT (task, who) DO UPDATE SET at = MAX(at, excluded.at)",
            params![task, who, at as i64],
        )
    })
}

/// When this person looked at a task last, ms since the epoch. 0: never.
pub fn task_seen_at(db: &Db, task: &str, who: &str) -> rusqlite::Result<u64> {
    db.with(|c| {
        c.query_row(
            "SELECT COALESCE(MAX(at), 0) FROM talk_task_seen WHERE task = ?1 AND who IN (?2, ?3)",
            [task, who, EVERYONE],
            |row| number(row, 0),
        )
    })
}

/// This person said of a task's results that they are fine: what its runs made until now waits for nobody.
pub fn check_task(db: &Db, task: &str, who: &str, at: u64) -> rusqlite::Result<usize> {
    db.with(|c| {
        c.execute(
            "INSERT INTO talk_task_checks (task, who, at) VALUES (?1, ?2, ?3)
             ON CONFLICT (task) DO UPDATE SET who = excluded.who, at = excluded.at",
            params![task, who, at as i64],
        )
    })
}

/// It was said too early: the task's results wait again.
pub fn uncheck_task(db: &Db, task: &str) -> rusqlite::Result<usize> {
    db.with(|c| c.execute("DELETE FROM talk_task_checks WHERE task = ?1", [task]))
}

/// Who said that a task's results are fine (`EVERYONE`: nobody was asked), and when. None: nobody yet.
pub fn task_checked(db: &Db, task: &str) -> rusqlite::Result<Option<(String, u64)>> {
    db.with(|c| {
        c.query_row("SELECT who, at FROM talk_task_checks WHERE task = ?1", [task], |row| {
            Ok((row.get(0)?, number(row, 1)?))
        })
        .optional()
    })
}

/// A task's own folder in the home folder's `Agent`: the one it has, else `name` from now on.
pub fn folder_of_task(db: &Db, task: &str, name: &str) -> rusqlite::Result<String> {
    db.with(|c| {
        c.execute("INSERT OR IGNORE INTO talk_task_folders (task, folder) VALUES (?1, ?2)", [task, name])?;
        c.query_row("SELECT folder FROM talk_task_folders WHERE task = ?1", [task], |row| row.get(0))
    })
}

/// The folder of a task's own and where its files go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFolder {
    pub task: String,
    pub folder: String,
    /// The project the task became.
    pub project: Option<String>,
    /// When its files went there; none with a project: they still wait.
    pub moved_at: Option<u64>,
}

const TASK_FOLDER: &str = "SELECT task, folder, project, moved_at FROM talk_task_folders";

fn task_folder_of(row: &rusqlite::Row) -> rusqlite::Result<TaskFolder> {
    Ok(TaskFolder {
        task: row.get(0)?,
        folder: row.get(1)?,
        project: row.get(2)?,
        moved_at: row.get::<_, Option<i64>>(3)?.map(|at| at.max(0) as u64),
    })
}

/// What is known of a task's own folder; none: it was never told of one.
pub fn task_folder(db: &Db, task: &str) -> rusqlite::Result<Option<TaskFolder>> {
    db.with(|c| c.query_row(&format!("{TASK_FOLDER} WHERE task = ?1"), [task], task_folder_of).optional())
}

/// Every task's own folder.
pub fn task_folders(db: &Db) -> rusqlite::Result<Vec<TaskFolder>> {
    db.with(|c| c.prepare(TASK_FOLDER)?.query_map([], task_folder_of)?.collect())
}

/// The task became this project: its files are to go there. None: they stay where they are.
pub fn files_go_to(db: &Db, task: &str, project: Option<&str>) -> rusqlite::Result<usize> {
    let to = "UPDATE talk_task_folders SET project = ?2, moved_at = NULL WHERE task = ?1";
    db.with(|c| c.execute(to, params![task, project]))
}

/// The marks and the folders' names of tasks whose works are gone: out with them. The folders stay, the files are the
/// person's.
pub fn prune_seen(c: &Connection) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM talk_task_folders WHERE task NOT IN (SELECT task FROM works WHERE task IS NOT NULL)", [])?;
    c.execute("DELETE FROM talk_task_checks WHERE task NOT IN (SELECT task FROM works WHERE task IS NOT NULL)", [])?;
    c.execute("DELETE FROM talk_task_seen WHERE task NOT IN (SELECT task FROM works WHERE task IS NOT NULL)", [])
}

/// A task is deleted: the lines said inside it go, those of the chat stay the chat's.
pub fn forget_task(db: &Db, task: &str) -> rusqlite::Result<usize> {
    db.transaction(|t| {
        let gone = t.execute("DELETE FROM talk_messages WHERE task = ?1 AND side = 1", [task])?;
        t.execute("UPDATE talk_messages SET task = NULL WHERE task = ?1", [task])?;
        t.execute("DELETE FROM talk_task_seen WHERE task = ?1", [task])?;
        t.execute("DELETE FROM talk_task_checks WHERE task = ?1", [task])?;
        t.execute("DELETE FROM talk_task_folders WHERE task = ?1", [task])?;
        super::search_sources::prune_lines(t);
        Ok(gone)
    })
}

/// The last words of a thread: a sheet, or a card alone, has none.
pub fn last_line(db: &Db, thread: &str) -> rusqlite::Result<Option<Message>> {
    db.with(|c| {
        c.query_row(
            &format!(
                "SELECT {MESSAGE_COLUMNS} FROM talk_messages
                 WHERE thread_id = ?1 AND {COLUMN} AND text <> '' ORDER BY at DESC, id DESC LIMIT 1"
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

/// What a line keeps beside its words is this now. False — no such line.
pub fn set_meta(db: &Db, id: i64, meta: &Value) -> rusqlite::Result<bool> {
    db.with(|c| Ok(c.execute("UPDATE talk_messages SET meta = ?2 WHERE id = ?1", params![id, meta.to_string()])? > 0))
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
             WHERE thread_id IN ({}) AND {COLUMN} AND who = 'person' AND at >= ?1 AND text != ''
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
                "SELECT COALESCE(MAX(id), 0) FROM talk_messages
                 WHERE thread_id IN ({}) AND {COLUMN} AND who = 'person'",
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

/// The lines that carry a card of this work, in the chat or inside its task, in time order: the last one is drawn whole,
/// the earlier ones fold. Only the work's own cards: a sheet of its question (`sheet`) is a line beside them.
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

/// The person's phrase a request came of, if the chat kept it.
pub fn asked_by(db: &Db, request: &str) -> rusqlite::Result<Option<Message>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM talk_messages WHERE request = ?1 AND who = 'person' ORDER BY id LIMIT 1"
        ))?;
        let asked = statement.query_map([request], message_of)?.next().transpose();
        asked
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

/// Whether a person's line of any chat has the file of this address, given to the model with it (`attach::card`).
pub fn sent_open(db: &Db, address: &str) -> rusqlite::Result<bool> {
    db.with(|c| {
        c.query_row(
            "SELECT EXISTS (SELECT 1 FROM talk_messages, json_each(card, '$.files') AS file
             WHERE who = 'person' AND card IS NOT NULL AND instr(card, '\"open\":true') > 0
               AND json_extract(file.value, '$.address') = ?1 AND json_extract(file.value, '$.open'))",
            [address],
            |row| row.get(0),
        )
    })
}

/// The cards of the chats' lines whose JSON names `mark`: read once, as the hub starts.
pub fn pictured_cards(db: &Db, mark: &str) -> rusqlite::Result<Vec<String>> {
    db.with(|c| {
        let mut statement =
            c.prepare("SELECT card FROM talk_messages WHERE card IS NOT NULL AND instr(card, ?1) > 0")?;
        let rows = statement.query_map([mark], |row| row.get(0))?;
        rows.collect()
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
             WHERE t.kind = 'main' AND m.{COLUMN} AND m.at < ?1 AND m.who != 'system'
             ORDER BY m.thread_id, m.at, m.id",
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

/// One day of a general chat folds: its lines go, one line of the day stays in their place. A task's lines leave the
/// chat's column and stay in the task (docs/plans/task-threads.md, section 3).
pub fn fold_day(db: &Db, thread: &str, ids: &[i64], line: NewMessage) -> rusqlite::Result<()> {
    db.transaction(|t| {
        for id in ids {
            t.execute(
                "UPDATE talk_messages SET side = 1 WHERE id = ?1 AND thread_id = ?2 AND task IS NOT NULL",
                params![id, thread],
            )?;
            t.execute(
                "DELETE FROM talk_messages WHERE id = ?1 AND thread_id = ?2 AND task IS NULL",
                params![id, thread],
            )?;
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

    /// docs/plans/chat-flow.md, section 2: a card comes after newer lines and stands by its answer's time. Whatever line
    /// the page is cut at, the page before has the card with its answer.
    #[test]
    fn a_card_that_came_late_is_on_its_answers_page() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 10).unwrap().id;
        let here = std::slice::from_ref(&mine);
        let says = |at: u64, text: &str| append(&db, line(&mine, at, Who::Character, text)).unwrap().unwrap().id;
        says(100, "старое");
        says(200, "ответ");
        let next = says(300, "новый вопрос");
        let newest = says(400, "новый ответ");
        let card = says(201, "карточка");
        assert!(card > newest, "written last");
        let texts = |before: Option<i64>, limit: usize| -> Vec<String> {
            messages(&db, here, before, limit).unwrap().into_iter().map(|line| line.text).collect()
        };
        assert_eq!(texts(None, 50), ["старое", "ответ", "карточка", "новый вопрос", "новый ответ"]);
        assert_eq!(texts(None, 2), ["новый вопрос", "новый ответ"]);
        assert_eq!(texts(Some(next), 2), ["ответ", "карточка"], "the page before the edge");
        assert_eq!(texts(Some(card), 50), ["старое", "ответ"], "cut at the card itself");
        assert_eq!(texts(Some(card + 1), 50).len(), 5, "a line that is gone is known by its number");
    }

    /// docs/plans/task-threads.md, sections 2 and 3: a task's lines are the chat's and those said inside it; whatever
    /// reads the chat's column leaves the inside ones out, and a day that folds keeps a task's lines in the task.
    #[test]
    fn a_tasks_lines_are_the_chats_and_its_own_and_the_column_shows_only_the_chats() {
        let db = Db::memory();
        let mine = main_of(&db, "u-1", 10).unwrap().id;
        let task = |line: NewMessage, side: bool| NewMessage { task: Some("7".into()), side, ..line };
        let card = json!({ "kind": "work", "work": "7" });
        let began =
            NewMessage { request: Some("r-1".into()), ..line(&mine, 100, Who::Person, "Сделай меню") };
        append(&db, task(began, false)).unwrap();
        let end =
            NewMessage { card: Some(card.clone()), ..line(&mine, 200, Who::Character, "Готово: меню.") };
        append(&db, task(end, false)).unwrap();
        append(&db, line(&mine, 250, Who::Person, "Который час?")).unwrap();
        append(&db, task(line(&mine, 300, Who::Person, "Крупнее цены"), true)).unwrap();
        let end = NewMessage {
            card: Some(card), ..line(&mine, 400, Who::Character, "Готово: цены крупнее.")
        };
        let last = append(&db, task(end, true)).unwrap().unwrap();
        let texts = |lines: Vec<Message>| lines.into_iter().map(|line| line.text).collect::<Vec<_>>();
        let here = std::slice::from_ref(&mine);

        let column = ["Сделай меню", "Готово: меню.", "Который час?"];
        assert_eq!(texts(messages(&db, here, None, 50).unwrap()), column);
        assert_eq!(last_line(&db, &mine).unwrap().unwrap().text, "Который час?");
        assert_eq!(texts(messages_of_work(&db, here, "7", None, 50).unwrap()), ["Готово: меню."]);
        assert_eq!(texts(work_lines(&db, "7").unwrap()), ["Готово: меню.", "Готово: цены крупнее."]);
        assert_eq!(own_lines(&db, here, 0, 50).unwrap().len(), 2);
        let talk = ["Сделай меню", "Готово: меню.", "Крупнее цены", "Готово: цены крупнее."];
        assert_eq!(texts(messages_of_task(&db, "7", None, 50).unwrap()), talk);
        assert_eq!(texts(messages_of_task(&db, "7", Some(last.id), 2).unwrap()), talk[1..3], "older ones by pages");
        assert_eq!(texts(said_inside(&db, here, 0, 3).unwrap()), ["Крупнее цены"]);
        assert!(said_inside(&db, here, 301, 3).unwrap().is_empty());
        assert_eq!(sizes_of_tasks(&db, &["7".into()]).unwrap()["7"], 4);

        let days = old_main_days(&db, 1_000, |_| "1970-01-01".into()).unwrap();
        let (thread, _, lines) = &days[0];
        assert_eq!(lines.len(), 3, "the inside lines are no part of the chat's day");
        let ids: Vec<i64> = lines.iter().map(|line| line.id).collect();
        fold_day(&db, thread, &ids, line(&mine, 100, Who::System, "Меню и время.")).unwrap();
        assert_eq!(texts(messages(&db, here, None, 50).unwrap()), ["Меню и время."]);
        assert_eq!(texts(messages_of_task(&db, "7", None, 50).unwrap()), talk, "the task keeps its beginning");

        // The task goes to a project with its talk; deleted, it leaves nothing of its own.
        let cafe = create_project(&db, "u-1", "Кофейня", None, 30).unwrap().id;
        assert_eq!(move_task(&db, "7", &cafe).unwrap(), 4);
        assert!(messages_of_task(&db, "7", None, 50).unwrap().iter().all(|line| line.thread == cafe));
        assert_eq!(folder_of_task(&db, "7", "plan_w7").unwrap(), "plan_w7");
        assert_eq!(folder_of_task(&db, "7", "another_name_w7").unwrap(), "plan_w7", "a renamed task keeps its folder");
        assert_eq!(forget_task(&db, "7").unwrap(), 4);
        assert_eq!(folder_of_task(&db, "7", "anew_w7").unwrap(), "anew_w7", "a deleted task's name goes");
        assert!(messages_of_task(&db, "7", None, 50).unwrap().is_empty());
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
        let left = messages(&db, std::slice::from_ref(&mine), None, 50).unwrap();
        let texts: Vec<&str> = left.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Итог", "другой день"]);
        let older = messages(&db, &[mine], Some(left[1].id), 50).unwrap();
        assert_eq!(older.first().map(|line| line.text.as_str()), Some("Итог"), "the day is on the page before");
        assert_eq!(
            old_main_days(&db, 1000, |_| "2026-11-17".into()).unwrap().len(),
            1,
            "a folded day is not folded again"
        );
    }
}
