//! The talk's things in the home's search (docs/architecture/search.md; docs/plans/home-search.md): the sources
//! «works» (what the workshop, the agents and the work systems did, with their results) and «chat» (the lines of the
//! people's chats and projects), and the connector that gives the model `find` and `open_found` over every source
//! the search has (`open_found`, not `open`: Thinking's card has a tool of that name, thinking/card.rs). The works
//! and the chat write their rows into the index where their own records change (works.rs, threads.rs), on the same
//! connection.

use std::sync::{Arc, Weak};

use chrono::{NaiveDate, TimeZone};
use futures::future::BoxFuture;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use super::layer::TalkLayer;
use super::results::{self, Results};
use super::works::Work;
use crate::core::identity::permissions::use_of;
use crate::dialog::connectors::{
    Connector, ConnectorKind, ConnectorManifest, ConnectorStatus, LineUse, Mark, ToolContext, ToolContribution, ToolRun,
};
use crate::dialog::llm::LlmTool;
use crate::search::{index, Found, Query, Row, Search, SearchSource, Seeker, HOUSEHOLD, LIMIT_MAX};
use crate::skills::capabilities::CapabilityName;
use crate::storage::Db;

/// The works' kind in the search.
pub const WORKS: &str = "works";
/// The chat's kind in the search.
pub const CHAT: &str = "chat";
/// The results' kind in the search (docs/plans/task-threads.md, section 5).
pub const RESULTS: &str = "results";
/// Lines before and after a found one that `open` gives with it.
const AROUND: i64 = 3;

/// A moment as the model reads it: the home's date and time.
pub fn when(at: u64) -> String {
    super::chat::home_zone()
        .timestamp_millis_opt(at as i64)
        .single()
        .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

// ───────── The works ─────────

/// A work as the index keeps it: the whole wish, what was added on the way, how it ended, the agent's answer. A work
/// is the home's, as the page «Работы» shows it to everyone.
pub fn work_row(work: &Work) -> Row {
    let mut parts = vec![work.brief.clone()];
    parts.extend(work.notes.iter().map(|note| note.text.clone()));
    // An agent's card: «что агент нашёл про кино» finds the work by a film's name (docs/plans/own-agent/result-cards.md).
    parts.extend(work.card.as_ref().map(|card| card.words.clone()));
    if let Some(result) = &work.result {
        parts.push(result.line.clone());
        parts.extend(result.summary.clone());
        parts.extend(result.data.clone());
    }
    // The system that did it, in words: «claude code», «t3code», «bb» — «что делал claude code» finds its works
    // (docs/plans/works-context.md). The system's spoken names are its card's, in «Сейчас».
    parts.extend(work.system.as_ref().map(|system| system.replace(['-', '_'], " ")));
    parts.retain(|part| !part.trim().is_empty());
    Row {
        kind: WORKS.into(),
        id: work.id.clone(),
        owner: HOUSEHOLD.into(),
        at: work.started_at,
        title: work.title.clone(),
        body: parts.join("\n"),
        state: Some(work.state.as_str().into()),
    }
}

/// Writes a work's row on the connection its record was just written on. A failure is said in the log and costs the
/// record nothing.
pub fn index_work(conn: &Connection, work: &Work) {
    if let Err(error) = index::put(conn, &work_row(work)) {
        tracing::warn!(target: "search", "work {} is not in the search: {error}", work.id);
    }
}

/// The works' rows whose works are gone (deleted, or a station's that ended over a month ago): out with them.
pub fn prune_works(conn: &Connection) {
    if let Err(error) = index::keep_only(conn, WORKS, "SELECT id FROM works") {
        tracing::warn!(target: "search", "the search keeps works that are gone: {error}");
    }
}

/// A work whole, for `open`.
fn work_text(work: &Work) -> String {
    let mut lines = vec![format!("Work {} (the works' tools take «{}»), {}.", work.id, work.id, work.state.as_str())];
    let mut times = format!("Started {}", when(work.started_at));
    if let Some(ended) = work.ended_at {
        times.push_str(&format!(", ended {}", when(ended)));
    }
    times.push_str(&format!(", on {}.", work.device()));
    lines.push(times);
    let by = work.system.as_deref().unwrap_or(&work.executor);
    lines.push(format!("Done by: {by}."));
    lines.push(format!("Wish: {}", work.brief));
    for note in &work.notes {
        lines.push(format!("Added: {}", note.text));
    }
    // The agent's card first: «дай ссылки на то, что он нашёл» is answered from it, with no new task.
    if let Some(card) = work.card.as_ref().filter(|card| !card.words.trim().is_empty()) {
        lines.push(format!("Its card, what it found:\n{}", card.words));
    }
    if let Some(result) = &work.result {
        if !result.line.trim().is_empty() {
            lines.push(format!("Result: {}", result.line));
        }
        if let Some(summary) = result.summary.as_deref().filter(|summary| !summary.trim().is_empty()) {
            lines.push(format!("Summary: {summary}"));
        }
        if let Some(data) = result.data.as_deref().filter(|data| !data.trim().is_empty()) {
            lines.push(format!("Answer:\n{data}"));
        }
    }
    if let Some(question) = &work.question {
        lines.push(format!("It asks: {}", question.text));
    }
    lines.join("\n")
}

/// The works as the search sees them.
pub struct WorksSource {
    layer: Weak<TalkLayer>,
}

impl WorksSource {
    pub fn new(layer: &Arc<TalkLayer>) -> Arc<WorksSource> {
        Arc::new(WorksSource { layer: Arc::downgrade(layer) })
    }
}

impl SearchSource for WorksSource {
    fn kind(&self) -> &'static str {
        WORKS
    }

    fn about(&self) -> &'static str {
        "what the workshop, the agents and the work systems did, with their results"
    }

    fn open(&self, id: &str, _who: &Seeker) -> Option<Found> {
        let work = self.layer.upgrade()?.works.get(id)?;
        Some(Found {
            kind: WORKS.into(),
            title: work.title.clone(),
            at: work.started_at,
            state: Some(work.state.as_str().into()),
            text: work_text(&work),
        })
    }

    fn rows(&self, from: usize, count: usize) -> Vec<Row> {
        let Some(layer) = self.layer.upgrade() else { return Vec::new() };
        layer.works.page(from, count).iter().map(work_row).collect()
    }
}

// ───────── The chat ─────────

const LINE: &str = "SELECT m.id, m.at, m.text, t.owner, t.kind, t.title, m.thread_id, m.who, m.card,
                        CASE m.side WHEN 1 THEN m.task END, w.title
                    FROM talk_messages m JOIN talk_threads t ON t.id = m.thread_id LEFT JOIN works w ON w.id = m.task";
/// The lines the search keeps: those with words, and those with files (their names are found:
/// docs/plans/chat-attach.md, 3.3).
const FOUND_LINES: &str = "m.text != '' OR m.card LIKE '%\"kind\":\"files\"%'";

/// A line of the chat as kept: its thread's owner, kind and title with it.
struct Line {
    id: i64,
    at: u64,
    text: String,
    owner: String,
    project: Option<String>,
    thread: String,
    who: String,
    /// The names of its files: «найди договор, что я присылал» finds the line with `Договор.docx`.
    files: Vec<String>,
    /// The task it was said inside of, and its title: the chat's column does not show it, and the lines around it are
    /// the task's (docs/plans/task-threads.md, section 2).
    inside: Option<(String, String)>,
}

fn line_of(row: &rusqlite::Row) -> rusqlite::Result<Line> {
    let kind: String = row.get(4)?;
    let title: String = row.get(5)?;
    Ok(Line {
        id: row.get(0)?,
        at: row.get::<_, i64>(1)?.max(0) as u64,
        text: row.get(2)?,
        owner: row.get(3)?,
        project: (kind == "project").then_some(title),
        thread: row.get(6)?,
        who: row.get(7)?,
        files: row
            .get::<_, Option<String>>(8)?
            .and_then(|card| serde_json::from_str::<serde_json::Value>(&card).ok())
            .map(|card| super::attach::names_of(&card))
            .unwrap_or_default(),
        inside: row
            .get::<_, Option<String>>(9)?
            .map(|task| Ok::<_, rusqlite::Error>((task, row.get::<_, Option<String>>(10)?.unwrap_or_default())))
            .transpose()?,
    })
}

/// A line's words and its files' names, as the search reads them.
fn words_of(line: &Line) -> String {
    let mut words = line.text.trim().to_string();
    for name in &line.files {
        if !words.is_empty() {
            words.push('\n');
        }
        words.push_str(name);
    }
    words
}

/// A line as the index keeps it: its words, whose its chat is, a project's name for its title.
fn line_row(line: Line) -> Row {
    let body = words_of(&line);
    Row {
        kind: CHAT.into(),
        id: line.id.to_string(),
        owner: line.owner,
        at: line.at,
        body,
        title: line.project.unwrap_or_default(),
        state: None,
    }
}

/// Writes a line's row on the connection it was just written on; a line without words (a card alone, a line the
/// memory's pause kept empty) has none. A failure is said in the log and costs the line nothing.
pub fn index_line(conn: &Connection, id: i64) {
    let indexed = (|| {
        let line = conn.query_row(&format!("{LINE} WHERE m.id = ?1"), [id], line_of).optional()?;
        match line {
            Some(line) if !words_of(&line).is_empty() => index::put(conn, &line_row(line)),
            _ => index::remove(conn, CHAT, &id.to_string()),
        }
    })();
    if let Err(error) = indexed {
        tracing::warn!(target: "search", "chat line {id} is not in the search: {error}");
    }
}

/// Writes the rows of all the lines of a thread again: a project renamed.
pub fn index_thread(conn: &Connection, thread: &str) {
    let ids: rusqlite::Result<Vec<i64>> = conn
        .prepare("SELECT id FROM talk_messages WHERE thread_id = ?1")
        .and_then(|mut statement| statement.query_map([thread], |row| row.get(0))?.collect());
    match ids {
        Ok(ids) => ids.into_iter().for_each(|id| index_line(conn, id)),
        Err(error) => tracing::warn!(target: "search", "the lines of {thread} are not in the search: {error}"),
    }
}

/// The rows of lines that are gone or lost their words: out with them.
pub fn prune_lines(conn: &Connection) {
    let kept = format!("SELECT CAST(m.id AS TEXT) FROM talk_messages m WHERE {FOUND_LINES}");
    if let Err(error) = index::keep_only(conn, CHAT, &kept) {
        tracing::warn!(target: "search", "the search keeps chat lines that are gone: {error}");
    }
}

/// The chat as the search sees it: the people's general chats, the home's shared one, the projects.
pub struct ChatSource {
    db: Arc<Db>,
}

impl ChatSource {
    pub fn new(db: Arc<Db>) -> Arc<ChatSource> {
        Arc::new(ChatSource { db })
    }

    /// A line and the lines around it where it was said, its task or its chat, in time order, and where the line stands
    /// among them.
    fn around(&self, id: i64) -> rusqlite::Result<Option<(usize, Vec<Line>)>> {
        self.db.with(|c| {
            let Some(line) = c.query_row(&format!("{LINE} WHERE m.id = ?1"), [id], line_of).optional()? else {
                return Ok(None);
            };
            let (place, whose) = match &line.inside {
                Some((task, _)) => ("m.task = ?1", task),
                None => ("m.thread_id = ?1 AND m.side = 0", &line.thread),
            };
            let lines = |sql: &str| -> rusqlite::Result<Vec<Line>> {
                let mut statement = c.prepare(&format!("{LINE} WHERE {place} AND {sql} LIMIT ?4"))?;
                let rows = statement.query_map(params![whose, line.at as i64, line.id, AROUND], line_of)?;
                rows.collect()
            };
            let mut all = lines("(m.at < ?2 OR (m.at = ?2 AND m.id < ?3)) ORDER BY m.at DESC, m.id DESC")?;
            all.reverse();
            let after = lines("(m.at > ?2 OR (m.at = ?2 AND m.id > ?3)) ORDER BY m.at, m.id")?;
            let at = all.len();
            all.push(line);
            all.extend(after);
            Ok(Some((at, all)))
        })
    }
}

impl SearchSource for ChatSource {
    fn kind(&self) -> &'static str {
        CHAT
    }

    fn about(&self) -> &'static str {
        "what was said with the home and its answers, in the chats and projects"
    }

    fn open(&self, id: &str, who: &Seeker) -> Option<Found> {
        let id: i64 = id.trim().parse().ok()?;
        let (at, all) = self.around(id).ok().flatten()?;
        let line = &all[at];
        if !who.sees(&line.owner) {
            return None;
        }
        let place = match &line.project {
            Some(project) => format!("The project «{project}»."),
            None if line.owner == HOUSEHOLD => "The home's shared chat.".to_string(),
            None => "The person's own chat.".to_string(),
        };
        let mut text = vec![place];
        if let Some((task, title)) = &line.inside {
            text.push(format!("Said inside the task [{task}] «{title}»."));
        }
        for (index, each) in all.iter().enumerate() {
            let words = words_of(each);
            if words.is_empty() {
                continue;
            }
            let mark = if index == at { "» " } else { "" };
            text.push(format!("{mark}{} {}: {}", when(each.at), each.who, words.replace('\n', " · ")));
        }
        Some(Found {
            kind: CHAT.into(),
            title: line.project.clone().unwrap_or_default(),
            at: line.at,
            state: None,
            text: text.join("\n"),
        })
    }

    fn rows(&self, from: usize, count: usize) -> Vec<Row> {
        let read = self.db.with(|c| {
            let mut statement = c.prepare(&format!("{LINE} WHERE {FOUND_LINES} ORDER BY m.id LIMIT ?1 OFFSET ?2"))?;
            let rows = statement.query_map(params![count as i64, from as i64], line_of)?;
            rows.collect::<rusqlite::Result<Vec<Line>>>()
        });
        match read {
            Ok(lines) => lines.into_iter().map(line_row).collect(),
            Err(error) => {
                tracing::warn!(target: "search", "the chat's lines are not read for the search: {error}");
                Vec::new()
            }
        }
    }
}

// ───────── The results ─────────

/// The results as the search sees them (talk/results.rs): what tasks made and what a person kept of a chat.
pub struct ResultsSource {
    results: Arc<Results>,
}

impl ResultsSource {
    pub fn new(results: Arc<Results>) -> Arc<ResultsSource> {
        Arc::new(ResultsSource { results })
    }
}

impl SearchSource for ResultsSource {
    fn kind(&self) -> &'static str {
        RESULTS
    }

    fn about(&self) -> &'static str {
        "the files, pages, cards and answers the tasks made or a person kept"
    }

    fn open(&self, id: &str, who: &Seeker) -> Option<Found> {
        let kept = self.results.get(id).filter(|kept| kept.removed_at.is_none() && who.sees(&kept.owner))?;
        let versions = self.results.versions(&kept.id);
        let mut lines = vec![format!("A {}, version {}.", kept.kind, kept.version)];
        if results::is_file(&kept.kind) {
            lines.push(format!("Its file: {}.", kept.of.id));
        }
        lines.extend(kept.task.as_ref().map(|task| format!("Made in the task of the work {task}.")));
        for version in versions.iter().rev() {
            if let Some(words) = &version.words {
                lines.push(format!("Version {}, {}, asked for: {words}", version.version, when(version.at)));
            }
        }
        let text = versions.first().and_then(|newest| self.results.text_of(&kept, newest));
        lines.extend(text.map(|text| format!("What it says:\n{text}")));
        Some(Found {
            kind: RESULTS.into(),
            title: kept.title,
            at: kept.updated_at,
            state: None,
            text: lines.join("\n"),
        })
    }

    fn rows(&self, from: usize, count: usize) -> Vec<Row> {
        self.results.all(from, count).iter().map(|kept| self.results.found_by(kept)).collect()
    }
}

// ───────── The tools ─────────

/// `find` and `open_found` for the model, over every source the search has.
pub struct SearchConnector {
    search: Weak<Search>,
}

impl SearchConnector {
    pub fn new(search: &Arc<Search>) -> SearchConnector {
        SearchConnector { search: Arc::downgrade(search) }
    }
}

impl Connector for SearchConnector {
    fn manifest(&self) -> ConnectorManifest {
        ConnectorManifest {
            id: "search".into(),
            // Not listed: nothing to set up; the kind is only a label.
            kind: ConnectorKind::Lookup,
            title: crate::tr!(services::search),
            description: crate::tr!(services::what_was_at),
            cloud: false,
            env: Vec::new(),
            capabilities: Some(vec![CapabilityName::Memory]),
            setup: None,
        }
    }

    fn listed(&self) -> bool {
        false
    }

    fn status(&self) -> BoxFuture<'_, ConnectorStatus> {
        Box::pin(async move {
            match self.search.upgrade() {
                Some(_) => ConnectorStatus::ready(crate::tr!(services::on)),
                None => ConnectorStatus::off(crate::tr!(services::not_running_3)),
            }
        })
    }

    fn tools(&self) -> Vec<ToolContribution> {
        let Some(search) = self.search.upgrade() else { return Vec::new() };
        let kinds = search.kinds();
        if kinds.is_empty() {
            return Vec::new();
        }
        vec![contribution(find_tool(&kinds), run_find(&search)), contribution(open_tool(), run_open(&search))]
    }
}

fn contribution(tool: LlmTool, run: ToolRun) -> ToolContribution {
    ToolContribution {
        // The home line gives the search to agents by `agent.search`, with the key's own view (docs/plans/agent-first.md,
        // §7): both tools only read.
        line: Some(LineUse { grant: crate::core::identity::permissions::AGENT_SEARCH, mark: Mark::Read }),
        app: None,
        tool,
        // The home's past is what the home remembers: the memory's right (a guest at a speaker has none).
        permission: use_of(CapabilityName::Memory),
        run,
        // Not offered after a text from outside the home: a page must not have the model read the home's past.
        read_only: false,
        plays: false,
        outside: false,
        spoken: false,
        kept: None,
    }
}

pub fn find_tool(kinds: &[(&'static str, &'static str)]) -> LlmTool {
    let list: Vec<String> = kinds.iter().map(|(kind, about)| format!("{kind} — {about}")).collect();
    let names: Vec<&str> = kinds.iter().map(|(kind, _)| *kind).collect();
    LlmTool {
        name: "find".into(),
        description: format!(
            "Search what was at home before: {}. Use it for any question about something done or said earlier that \
             «Сейчас» does not show. Give the words as they would be written in the thing, in several forms and \
             languages when unsure; turn «yesterday», «last week» into dates yourself; `kinds` narrows it (what an \
             agent or the workshop did and found is in works). Then `open_found` a hit.",
            list.join("; ")
        ),
        parameters: json!({
            "type": "object",
            "properties": {
                "words": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Words to look for, any of them: [\"лазада\", \"lazada\", \"платы\"]. None: all in the dates."
                },
                "since": { "type": "string", "description": "From this day, YYYY-MM-DD." },
                "until": { "type": "string", "description": "To this day, YYYY-MM-DD, itself included." },
                "kinds": { "type": "array", "items": { "type": "string", "enum": names } },
                "limit": { "type": "integer", "minimum": 1, "maximum": LIMIT_MAX }
            },
            "additionalProperties": false
        }),
    }
}

pub fn open_tool() -> LlmTool {
    LlmTool {
        name: "open_found".into(),
        description: "Read one thing `find` found, whole: a work with its result, a line of the chat with the lines \
                      around it."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": { "ref": { "type": "string", "description": "The hit's ref: \"works:17\"." } },
            "required": ["ref"],
            "additionalProperties": false
        }),
    }
}

/// A day of the home as the model wrote it (`YYYY-MM-DD`, a time after it is let go): the moment it begins, in ms.
fn day_start(text: &str) -> Option<u64> {
    let day = NaiveDate::parse_from_str(text.trim().get(..10)?, "%Y-%m-%d").ok()?;
    let start = super::chat::home_zone().from_local_datetime(&day.and_hms_opt(0, 0, 0)?).earliest()?;
    Some(start.timestamp_millis().max(0) as u64)
}

/// The question as the model asked it.
fn query_of(input: &Map<String, Value>) -> anyhow::Result<Query> {
    let strings = |key: &str| -> Vec<String> {
        match input.get(key) {
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            Some(Value::String(one)) => vec![one.clone()],
            _ => Vec::new(),
        }
        .into_iter()
        .map(|word| word.trim().to_string())
        .filter(|word| !word.is_empty())
        .collect()
    };
    let day = |key: &str| -> anyhow::Result<Option<u64>> {
        match input.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()) {
            None => Ok(None),
            Some(value) => day_start(value).map(Some).ok_or_else(|| anyhow::anyhow!("{key}: a day as YYYY-MM-DD")),
        }
    };
    let until = day("until")?.map(|start| start + 24 * 3600 * 1000);
    Ok(Query {
        words: strings("words"),
        since: day("since")?,
        until,
        kinds: strings("kinds"),
        limit: input.get("limit").and_then(Value::as_u64).unwrap_or(0) as usize,
    })
}

fn run_find(search: &Arc<Search>) -> ToolRun {
    let search = Arc::downgrade(search);
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let search = search.clone();
        Box::pin(async move {
            let search = search.upgrade().ok_or_else(|| anyhow::anyhow!("the search is not running"))?;
            let query = query_of(&input)?;
            let who = Seeker::of(&context.principal);
            let found = tokio::task::spawn_blocking(move || search.find(&query, &who)).await?;
            let hits: Vec<Value> = found
                .hits
                .iter()
                .map(|hit| {
                    let mut item = json!({ "ref": hit.reference, "kind": hit.kind, "when": when(hit.at) });
                    if !hit.title.is_empty() {
                        item["title"] = json!(hit.title);
                    }
                    if let Some(state) = &hit.state {
                        item["state"] = json!(state);
                    }
                    item["snippet"] = json!(hit.snippet);
                    item
                })
                .collect();
            Ok(json!({ "hits": hits, "more": found.more }).to_string())
        })
    })
}

fn run_open(search: &Arc<Search>) -> ToolRun {
    let search = Arc::downgrade(search);
    Arc::new(move |input: Map<String, Value>, context: ToolContext| -> BoxFuture<'static, anyhow::Result<String>> {
        let search = search.clone();
        Box::pin(async move {
            let search = search.upgrade().ok_or_else(|| anyhow::anyhow!("the search is not running"))?;
            let reference = input.get("ref").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
            if reference.is_empty() {
                anyhow::bail!("ref is empty");
            }
            let who = Seeker::of(&context.principal);
            let found = tokio::task::spawn_blocking(move || search.open(&reference, &who)).await?;
            Ok(match found {
                Some(found) => {
                    let mut item = json!({ "kind": found.kind, "when": when(found.at), "text": found.text });
                    if !found.title.is_empty() {
                        item["title"] = json!(found.title);
                    }
                    if let Some(state) = found.state {
                        item["state"] = json!(state);
                    }
                    item.to_string()
                }
                None => "Nothing by this ref: it is gone, or it is not this person's to see.".to_string(),
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::principal::{household_principal, user_principal};
    use crate::core::identity::roles::Role;
    use crate::talk::origin::{Activator, Origin};
    use crate::talk::threads::{self, NewMessage, Who};
    use crate::talk::works::{NewWork, WorkResult, WorkState, FOLDER};
    use crate::utils::time::now_ms;
    use tokio_util::sync::CancellationToken;

    fn home() -> (Arc<Db>, Arc<TalkLayer>, Arc<Search>) {
        let db = Arc::new(Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        let search = Search::new(db.clone());
        search.add(WorksSource::new(&layer));
        search.add(ChatSource::new(db.clone()));
        (db, layer, search)
    }

    /// The hand check of 01.12: an agent's work of the computer, done, its answer in the record.
    fn agent_work(layer: &TalkLayer) -> Work {
        let work = layer.works.create(NewWork {
            kind: FOLDER,
            face: None,
            executor: "folder".into(),
            target: None,
            title: "Найди платы на Лазаде".into(),
            brief: "Поищи на Лазаде платы для колонки".into(),
            origin: Origin::computer(Activator::Text),
            again: false,
        });
        layer
            .works
            .update(&work.id, |work| {
                work.state = WorkState::Done;
                work.result = Some(WorkResult {
                    line: "Готово: нашёл три платы.".into(),
                    summary: Some("Три платы до 3000 бат".into()),
                    data: Some("Raspberry Pi 5 — 2900 бат\nOrange Pi 5 — 2500 бат\nRock 5B — 2990 бат".into()),
                    ..WorkResult::default()
                })
            })
            .unwrap()
    }

    fn words(words: &[&str]) -> Query {
        Query { words: words.iter().map(|word| word.to_string()).collect(), ..Query::default() }
    }

    #[test]
    fn an_agents_work_is_found_by_its_words_and_its_answer_and_opened_whole() {
        let (_db, layer, search) = home();
        let work = agent_work(&layer);
        let found = search.find(&words(&["лазада", "lazada", "платы"]), &Seeker::Household);
        assert_eq!(found.hits.len(), 1);
        assert_eq!(found.hits[0].reference, format!("works:{}", work.id));
        assert_eq!(found.hits[0].title, "Найди платы на Лазаде");
        assert_eq!(found.hits[0].state.as_deref(), Some("done"));
        assert_eq!(search.find(&words(&["orange"]), &Seeker::Household).hits.len(), 1, "the agent's answer counts");
        let opened = search.open(&found.hits[0].reference, &Seeker::Household).unwrap();
        assert!(opened.text.contains("Rock 5B — 2990 бат"), "{}", opened.text);
        assert!(opened.text.starts_with(&format!("Work {} ", work.id)), "{}", opened.text);
        let tomorrow = Query { since: Some(now_ms() + 86_400_000), ..Query::default() };
        assert!(search.find(&tomorrow, &Seeker::Household).hits.is_empty());
        assert_eq!(search.find(&Query::default(), &Seeker::Household).hits.len(), 1, "no words: the newest");
    }

    #[test]
    fn a_work_stays_and_is_found_for_good_and_a_station_drops_it_after_a_month() {
        let (db, layer, search) = home();
        let work = agent_work(&layer);
        layer.works.update(&work.id, |work| work.ended_at = Some(1));
        // The next start holds only the last month's works, and reads an older one when it is asked for: its words
        // stay, the long answer goes.
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        search.add(WorksSource::new(&layer));
        assert!(layer.works.all(None, None).is_empty());
        let result = layer.works.get(&work.id).unwrap().result.unwrap();
        assert_eq!((result.line.as_str(), result.data), ("Готово: нашёл три платы.", None));
        let found = search.find(&words(&["лазада"]), &Seeker::Household);
        assert_eq!(found.hits.len(), 1);
        assert!(search.open(&found.hits[0].reference, &Seeker::Household).unwrap().text.contains("нашёл три платы"));
        assert_eq!(WorksSource::new(&layer).rows(0, 10).len(), 1, "the search written again knows it too");
        // A station has little room.
        let layer = TalkLayer::keeping(Some(db.clone()), EventBus::new(), crate::talk::works::Kept::Month);
        search.add(WorksSource::new(&layer));
        assert!(layer.works.get(&work.id).is_none());
        assert!(search.find(&words(&["лазада"]), &Seeker::Household).hits.is_empty());
    }

    /// docs/plans/task-threads.md, section 2: words said inside a task are found, and opened with the task's own lines
    /// around them; a line of the chat has only the chat's around it.
    #[test]
    fn a_line_said_inside_a_task_opens_among_the_tasks_lines() {
        let (db, layer, search) = home();
        let work = agent_work(&layer);
        let now = now_ms();
        let anna = threads::main_of(&db, "p-anna", now).unwrap();
        let said = |at: u64, text: &str, side: bool, task: bool| {
            let new = NewMessage {
                thread: anna.id.clone(),
                at,
                who: Some(Who::Person),
                text: text.into(),
                task: task.then(|| work.task.clone()),
                side,
                ..NewMessage::default()
            };
            threads::append(&db, new).unwrap().unwrap()
        };
        said(now - 9000, "Найди платы на Лазаде", false, true);
        said(now - 8000, "Только с доставкой до пятницы", true, true);
        said(now - 7000, "Какая сегодня погода?", false, false);
        let who = Seeker::Person("p-anna".into());
        let opened = |word: &str| {
            let query = Query { kinds: vec![CHAT.into()], ..words(&[word]) };
            let found = search.find(&query, &who);
            search.open(&found.hits[0].reference, &who).unwrap().text
        };
        let inside = opened("пятницы");
        assert!(inside.contains("Said inside the task") && inside.contains("Найди платы"), "{inside}");
        assert!(!inside.contains("погода"), "{inside}");
        let chat = opened("погода");
        assert!(chat.contains("Найди платы") && !chat.contains("пятницы"), "{chat}");
    }

    fn line(db: &Db, thread: &str, at: u64, who: Who, text: &str, episode: Option<&str>) -> i64 {
        threads::append(
            db,
            NewMessage {
                thread: thread.into(),
                at,
                who: Some(who),
                text: text.into(),
                episode_id: episode.map(str::to_string),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .unwrap()
        .id
    }

    #[test]
    fn a_chat_line_is_whose_its_chat_is_opens_with_the_lines_around_and_leaves_when_forgotten() {
        let (db, _layer, search) = home();
        let now = now_ms();
        let anna = threads::main_of(&db, "p-anna", now).unwrap();
        let shared = threads::main_of(&db, HOUSEHOLD, now).unwrap();
        line(&db, &anna.id, now - 5000, Who::Person, "Найди платы на Лазаде", Some("e1"));
        let answer = line(&db, &anna.id, now - 4000, Who::Character, "Делаю: поиск плат.", None);
        line(&db, &anna.id, now - 3000, Who::Person, "Спасибо", None);
        line(&db, &shared.id, now - 2000, Who::Person, "Какие платы купили?", None);
        let boards = Query { kinds: vec![CHAT.into()], ..words(&["плата"]) };
        let anna_seeks = Seeker::Person("p-anna".into());
        assert_eq!(search.find(&boards, &anna_seeks).hits.len(), 3);
        assert_eq!(search.find(&boards, &Seeker::Household).hits.len(), 1, "the room sees the shared chat only");

        let opened = search.open(&format!("chat:{answer}"), &anna_seeks).unwrap();
        assert!(opened.text.starts_with("The person's own chat."), "{}", opened.text);
        assert!(opened.text.contains("person: Найди платы на Лазаде"), "{}", opened.text);
        assert!(opened.text.contains("» "), "{}", opened.text);
        assert!(opened.text.contains("person: Спасибо"), "{}", opened.text);
        assert!(search.open(&format!("chat:{answer}"), &Seeker::Household).is_none());

        // «Забудь совсем»: the episode's words go from the search too.
        threads::erase_episode(&db, "e1").unwrap();
        assert!(search.find(&words(&["лазада"]), &anna_seeks).hits.is_empty());

        // A project: its name is its lines' title, renamed with it, and its lines go with it.
        let project = threads::create_project(&db, "p-anna", "Переезд", None, now).unwrap();
        line(&db, &project.id, now, Who::Person, "Коробки стоят на кухне", None);
        let moving = search.find(&words(&["переезд"]), &anna_seeks);
        assert_eq!(moving.hits.len(), 1);
        assert_eq!(moving.hits[0].title, "Переезд");
        threads::update_project(&db, &project.id, Some("Дача"), None, None).unwrap();
        assert!(search.find(&words(&["переезд"]), &anna_seeks).hits.is_empty());
        assert_eq!(search.find(&words(&["дача"]), &anna_seeks).hits.len(), 1);
        threads::delete_project(&db, &project.id).unwrap();
        assert!(search.find(&words(&["коробки"]), &anna_seeks).hits.is_empty());

        // Lines kept before the search existed: written once at the first start.
        db.with(|c| c.execute("DELETE FROM search_rows", [])).unwrap();
        assert_eq!(search.fill(), 3, "the lines left: the answer, «Спасибо» and the shared one");
        assert_eq!(search.find(&boards, &anna_seeks).hits.len(), 2);
    }

    fn context(principal: crate::core::identity::principal::Principal) -> ToolContext {
        ToolContext { principal, cancel: CancellationToken::new(), ear: None, origin: None, told: Default::default() }
    }

    #[tokio::test]
    async fn the_tools_find_by_days_and_open_by_ref_for_whoever_asks() {
        let (db, layer, search) = home();
        let work = agent_work(&layer);
        let anna = threads::main_of(&db, "p-anna", now_ms()).unwrap();
        line(&db, &anna.id, now_ms(), Who::Person, "Купи Анне плату на Лазаде", None);
        let tools = SearchConnector::new(&search).tools();
        let names: Vec<&str> = tools.iter().map(|tool| tool.tool.name.as_str()).collect();
        assert_eq!(names, ["find", "open_found"]);
        assert!(tools.iter().all(|tool| tool.permission == "use:memory" && !tool.read_only));
        assert!(tools[0].tool.description.contains("works — ") && tools[0].tool.description.contains("chat — "));
        let call = |name: &str, input: Value, who: crate::core::identity::principal::Principal| {
            let tool = tools.iter().find(|tool| tool.tool.name == name).unwrap();
            (tool.run)(input.as_object().unwrap().clone(), context(who))
        };
        let household = || household_principal(Role::Member, None);
        let today = when(now_ms())[..10].to_string();

        let found = call("find", json!({ "words": ["лазада"], "since": today, "until": today }), household());
        let found: Value = serde_json::from_str(&found.await.unwrap()).unwrap();
        assert_eq!(found["hits"].as_array().unwrap().len(), 1, "{found}");
        assert_eq!(found["hits"][0]["ref"], format!("works:{}", work.id));
        assert_eq!(found["hits"][0]["state"], "done");
        assert_eq!(found["more"], false);
        let mine = call("find", json!({ "words": "лазада" }), user_principal("p-anna", "Аня", Role::Admin, None));
        let mine: Value = serde_json::from_str(&mine.await.unwrap()).unwrap();
        assert_eq!(mine["hits"].as_array().unwrap().len(), 2, "her own line too: {mine}");

        let yesterday = when(now_ms() - 86_400_000)[..10].to_string();
        let before = call("find", json!({ "words": ["лазада"], "until": yesterday }), household());
        assert_eq!(before.await.unwrap(), r#"{"hits":[],"more":false}"#);
        assert!(call("find", json!({ "since": "вчера" }), household()).await.is_err());

        let opened = call("open_found", json!({ "ref": format!("works:{}", work.id) }), household()).await.unwrap();
        let opened: Value = serde_json::from_str(&opened).unwrap();
        assert!(opened["text"].as_str().unwrap().contains("Orange Pi 5"), "{opened}");
        let none = call("open_found", json!({ "ref": "works:999" }), household()).await.unwrap();
        assert!(none.starts_with("Nothing by this ref"));
    }
}
