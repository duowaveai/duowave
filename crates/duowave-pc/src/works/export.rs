//! The event log's export (docs/plans/course-and-lessons.md, section 6): the events of `course_events` sent out as
//! OpenTelemetry logs, OTLP over HTTP with JSON (`POST <address>/v1/logs`), to a collector the admin names. Off by
//! default. The JSON is built here by hand: no OpenTelemetry crates.
//!
//! Two levels. `course` sends the shape of what happened: kinds, how, ids, tools, outcomes, numbers. No texts, no
//! commands, no paths. `texts` sends everything the event holds: its line and all its data.
//!
//! A cursor (`course-export.json` beside the works' folder) keeps the last id sent and the address it was sent to.
//! A new address, or the export switched on again, starts from the newest event: the past is not sent. Batches of at
//! most 500, every ten seconds. A failure waits longer each time, up to ten minutes, and writes one `export.failed`
//! event at most every ten minutes. Nothing waits for the export.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::course::{self, kinds, Event, Filter, How, Stored};
use crate::platform::http::ApiError;
use crate::settings::definitions::{ExportLevel, WorksExport, WORKS_EXPORT};
use crate::settings::SettingsService;
use crate::storage::Db;
use crate::utils::time::now_ms;

/// At most this many events in one request.
pub const BATCH: usize = 500;
/// How often the export looks for new events.
const EVERY: Duration = Duration::from_secs(10);
/// The longest wait after failures.
const LONGEST: Duration = Duration::from_secs(600);
/// At most one `export.failed` event in this time.
const FAILED_EVERY_MS: u64 = 10 * 60 * 1000;
/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Data fields that are words of a list, not of a person or an agent: the `course` level keeps them. Every other
/// string (a command, a path, a title, a reason, an error) goes only at the `texts` level.
const PLAIN_WORDS: &[&str] = &[
    "action", "billing", "channel", "done", "event", "executor", "from", "kind", "limit", "model", "outcome", "place",
    "protocol", "provider", "rule", "seat", "severity", "source", "state", "to", "tool", "verdict", "version", "way",
];

/// Where the export stopped: the last id sent, to this address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub url: String,
    pub after: i64,
}

impl Cursor {
    pub fn load(path: &Path) -> Option<Cursor> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let fresh = path.with_extension("json.part");
        std::fs::write(&fresh, serde_json::to_vec(self).unwrap_or_default())?;
        std::fs::rename(&fresh, path)
    }
}

/// The address requests go to: the collector's, `/v1/logs` added when it is not there.
pub fn logs_url(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    if address.ends_with("/v1/logs") {
        address.to_string()
    } else {
        format!("{address}/v1/logs")
    }
}

/// Whether an address can be one: http or https with a host.
pub fn valid_address(address: &str) -> bool {
    url::Url::parse(address.trim()).ok().is_some_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|host| !host.is_empty())
    })
}

fn string(value: impl Into<String>) -> Value {
    json!({ "stringValue": value.into() })
}

fn attribute(key: &str, value: Value) -> Value {
    json!({ "key": key, "value": value })
}

/// A data value as an OTLP value: ints as strings (int64 in JSON), the rest as they are; lists and maps as their JSON
/// text.
fn any_value(value: &Value) -> Option<Value> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(flag) => json!({ "boolValue": flag }),
        Value::Number(number) => match number.as_i64() {
            Some(int) => json!({ "intValue": int.to_string() }),
            None => json!({ "doubleValue": number.as_f64().unwrap_or_default() }),
        },
        Value::String(text) => string(text.clone()),
        other => string(other.to_string()),
    })
}

/// A data field's name in the OpenTelemetry GenAI words, where there is one.
fn gen_ai_name(kind: &str, key: &str) -> Option<&'static str> {
    match key {
        "model" => Some("gen_ai.request.model"),
        "input_tokens" | "tokens_in" | "inputTokens" => Some("gen_ai.usage.input_tokens"),
        "output_tokens" | "tokens_out" | "outputTokens" => Some("gen_ai.usage.output_tokens"),
        "tool" if kind == kinds::STEP_TOOL || kind == kinds::STEP_DENIED || kind == kinds::STEP_ASKS => {
            Some("gen_ai.tool.name")
        }
        _ => None,
    }
}

/// Whether a data field goes at this level: at `course` numbers, flags and the plain words of a list only.
fn sent(level: ExportLevel, key: &str, value: &Value) -> bool {
    match level {
        ExportLevel::Texts => true,
        ExportLevel::Course => match value {
            Value::Bool(_) | Value::Number(_) => true,
            Value::String(_) => PLAIN_WORDS.contains(&key),
            _ => false,
        },
    }
}

/// How bad an event is, as OpenTelemetry counts: what went wrong is a warning, a failed end an error.
fn severity(event: &Event) -> (u8, &'static str) {
    let outcome = event.field("outcome");
    match event.kind.as_str() {
        kinds::WORK_END | kinds::STEP_END if outcome == Some("failed") => (17, "ERROR"),
        kinds::RULE
        | kinds::STEP_DENIED
        | kinds::STEP_RETRY
        | kinds::STEP_LIMIT
        | kinds::EXPORT_FAILED
        | kinds::LOG_DROPPED => (13, "WARN"),
        kinds::STEP_TOOL if event.data.as_ref().and_then(|data| data.get("ok")) == Some(&Value::Bool(false)) => {
            (13, "WARN")
        }
        _ => (9, "INFO"),
    }
}

/// One event as an OTLP log record.
pub fn record(stored: &Stored, level: ExportLevel) -> Value {
    let event = &stored.event;
    let (number, text) = severity(event);
    let body = match (level, &event.text) {
        (ExportLevel::Texts, Some(text)) => text.clone(),
        _ => event.kind.clone(),
    };
    let mut attributes = vec![
        attribute("duowave.id", json!({ "intValue": stored.id.to_string() })),
        attribute("duowave.course", string(event.course.clone())),
        attribute("duowave.kind", string(event.kind.clone())),
        attribute("duowave.how", string(event.how.as_str())),
        attribute("duowave.who", string(event.who.clone())),
    ];
    for (key, value) in
        [("duowave.work", &event.work), ("duowave.system", &event.system), ("duowave.folder", &event.folder)]
    {
        if let Some(value) = value {
            attributes.push(attribute(key, string(value.clone())));
        }
    }
    if let Some(reference) = &event.reference {
        attributes.push(attribute("duowave.ref", string(reference.clone())));
    }
    if let Some(Value::Object(data)) = &event.data {
        for (key, value) in data {
            if !sent(level, key, value) {
                continue;
            }
            let Some(value) = any_value(value) else { continue };
            let name =
                gen_ai_name(&event.kind, key).map(str::to_string).unwrap_or_else(|| format!("duowave.data.{key}"));
            attributes.push(attribute(&name, value));
        }
    }
    let nanos = (u128::from(event.at) * 1_000_000).to_string();
    json!({
        "timeUnixNano": nanos,
        "observedTimeUnixNano": nanos,
        "severityNumber": number,
        "severityText": text,
        "body": string(body),
        "attributes": attributes,
    })
}

/// A batch of events as the body of `POST /v1/logs`.
pub fn body(events: &[Stored], level: ExportLevel) -> Value {
    json!({
        "resourceLogs": [{
            "resource": { "attributes": [
                attribute("service.name", string("duowave")),
                attribute("service.version", string(crate::VERSION)),
            ] },
            "scopeLogs": [{
                "scope": { "name": "duowave.course", "version": "1" },
                "logRecords": events.iter().map(|stored| record(stored, level)).collect::<Vec<_>>(),
            }],
        }],
    })
}

/// Why a batch did not go.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    /// The collector's answer; none when there was no answer.
    pub status: Option<u16>,
    pub error: String,
    pub events: usize,
}

/// What the panel shows of the export: its setting, and how the last try went.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportView {
    #[serde(flatten)]
    pub setting: WorksExport,
    /// When a batch last went (ms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<u64>,
    /// The last failure's words, until a batch goes again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Default)]
struct Status {
    sent_at: Option<u64>,
    error: Option<String>,
    failed_noted_at: Option<u64>,
}

/// The export, live.
pub struct Export {
    db: Weak<Db>,
    settings: Arc<SettingsService>,
    cursor: PathBuf,
    status: Mutex<Status>,
}

impl Export {
    /// The export of this database's events, its cursor in `cursor`.
    pub fn new(db: &Arc<Db>, settings: Arc<SettingsService>, cursor: PathBuf) -> Arc<Export> {
        Arc::new(Export { db: Arc::downgrade(db), settings, cursor, status: Mutex::new(Status::default()) })
    }

    fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn setting(&self) -> WorksExport {
        self.settings.get(&WORKS_EXPORT, None).unwrap_or_default()
    }

    pub fn view(&self) -> ExportView {
        let status = self.status();
        ExportView { setting: self.setting(), sent_at: status.sent_at, error: status.error.clone() }
    }

    /// The setting changed by the admin. Switched on again, or to a new address: from the newest event on.
    pub fn set(&self, setting: WorksExport, actor: Option<crate::core::events::Actor>) -> Result<ExportView, ApiError> {
        let setting = WorksExport { url: setting.url.trim().to_string(), ..setting };
        if setting.on && !valid_address(&setting.url) {
            return Err(ApiError::bad_request(crate::tr!("Нужен адрес, который начинается с http:// или https://.")));
        }
        let was = self.setting();
        if (setting.on && !was.on) || setting.url != was.url {
            let _ = std::fs::remove_file(&self.cursor);
        }
        self.settings.set(&WORKS_EXPORT, &setting, actor)?;
        {
            let mut status = self.status();
            status.sent_at = None;
            status.error = None;
        }
        Ok(self.view())
    }

    /// One batch: read, sent, the cursor moved. How many went; none while off.
    pub async fn once(&self) -> Result<usize, Failure> {
        let setting = self.setting();
        if !setting.on || !valid_address(&setting.url) {
            return Ok(0);
        }
        let Some(db) = self.db.upgrade() else { return Ok(0) };
        let read = {
            let (cursor, url) = (self.cursor.clone(), setting.url.clone());
            tokio::task::spawn_blocking(move || next(&db, &cursor, &url)).await
        };
        let (events, url) = match read {
            Ok(Ok(found)) => found,
            Ok(Err(error)) => return Err(Failure { status: None, error: error.to_string(), events: 0 }),
            Err(error) => return Err(Failure { status: None, error: error.to_string(), events: 0 }),
        };
        let Some(last) = events.last().map(|stored| stored.id) else { return Ok(0) };
        let body = body(&events, setting.level);
        let answer = crate::utils::http::client().post(&url).timeout(TIMEOUT).json(&body).send().await;
        let count = events.len();
        match answer {
            Ok(answer) if answer.status().is_success() => {
                if let Err(error) = (Cursor { url, after: last }).save(&self.cursor) {
                    tracing::warn!(target: "works", "export: the cursor is not kept: {error}");
                }
                let mut status = self.status();
                status.sent_at = Some(now_ms());
                status.error = None;
                Ok(count)
            }
            Ok(answer) => {
                let status = answer.status().as_u16();
                let said: String = answer.text().await.unwrap_or_default().chars().take(200).collect();
                Err(Failure {
                    status: Some(status),
                    error: format!("HTTP {status} {said}").trim().to_string(),
                    events: count,
                })
            }
            Err(error) => Err(Failure { status: None, error: crate::utils::http::why_failed(&error), events: count }),
        }
    }

    /// A failure noted: in the panel, and as an `export.failed` event at most every ten minutes.
    fn failed(&self, failure: &Failure) {
        let now = now_ms();
        let note = {
            let mut status = self.status();
            status.error = Some(failure.error.clone());
            let note = status.failed_noted_at.is_none_or(|at| now.saturating_sub(at) >= FAILED_EVERY_MS);
            if note {
                status.failed_noted_at = Some(now);
            }
            note
        };
        tracing::warn!(target: "works", "export: {} event(s) did not go: {}", failure.events, failure.error);
        if let (true, Some(db)) = (note, self.db.upgrade()) {
            db.course().write(failed_event(failure));
        }
    }

    /// The export's loop, until `cancel`: every ten seconds, at once while a full batch went, longer after failures.
    pub fn start(self: &Arc<Self>, cancel: CancellationToken) {
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut wait = EVERY;
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(wait) => {}
                }
                let Some(export) = me.upgrade() else { break };
                wait = match export.once().await {
                    Ok(count) if count >= BATCH => Duration::from_millis(200),
                    Ok(_) => EVERY,
                    Err(failure) => {
                        export.failed(&failure);
                        (wait.max(EVERY) * 2).min(LONGEST)
                    }
                };
            }
        });
    }
}

/// The events to send now, after the cursor, and where to. No cursor for this address: it is set to the newest event,
/// and nothing goes this time. Blocking: the database.
pub fn next(db: &Db, cursor: &Path, address: &str) -> rusqlite::Result<(Vec<Stored>, String)> {
    let url = logs_url(address);
    let Some(kept) = Cursor::load(cursor).filter(|kept| kept.url == url) else {
        let newest = course::read(db, &Filter { limit: 1, newest: true, ..Filter::default() })?;
        let fresh = Cursor { url: url.clone(), after: newest.last().map_or(0, |stored| stored.id) };
        if let Err(error) = fresh.save(cursor) {
            tracing::warn!(target: "works", "export: the cursor is not kept: {error}");
        }
        return Ok((Vec::new(), url));
    };
    let events = course::read(db, &Filter { after: Some(kept.after), limit: BATCH, ..Filter::default() })?;
    Ok((events, url))
}

/// The `export.failed` event of a failure: of no course, by DuoWave.
pub fn failed_event(failure: &Failure) -> Event {
    let mut data = Map::new();
    if let Some(status) = failure.status {
        data.insert("status".into(), json!(status));
    }
    data.insert("error".into(), json!(course::cut(&failure.error, 300)));
    data.insert("events".into(), json!(failure.events));
    Event::new(course::NONE, kinds::EXPORT_FAILED, course::DUOWAVE, How::Seen).data(Value::Object(data))
}

#[cfg(test)]
mod tests;
