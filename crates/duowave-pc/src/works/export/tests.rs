use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::core::events::EventBus;

fn tool_event() -> Stored {
    Stored {
        id: 42,
        event: Event::new("c-0123456789ab", kinds::STEP_TOOL, course::system("duowave"), How::Seen)
            .at(1_765_000_000_123)
            .work("7")
            .system("duowave")
            .folder("sayt")
            .text("execute npm test")
            .data(json!({"tool": "execute", "command": "npm test", "path": "/work/site", "ok": false, "ms": 1200}))
            .reference("steps:w1/1#4"),
    }
}

fn model_event() -> Stored {
    Stored {
        id: 43,
        event: Event::new("c-0123456789ab", kinds::MODEL, course::DUOWAVE, How::Told)
            .at(1_765_000_000_500)
            .data(json!({"model": "claude-sonnet", "input_tokens": 1200, "output_tokens": 80, "place": "work", "why": "a reason"})),
    }
}

fn attributes(record: &Value) -> Vec<(String, Value)> {
    record["attributes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|attribute| (attribute["key"].as_str().unwrap().to_string(), attribute["value"].clone()))
        .collect()
}

fn value_of(record: &Value, key: &str) -> Option<Value> {
    attributes(record).into_iter().find(|(name, _)| name == key).map(|(_, value)| value)
}

#[test]
fn the_body_is_otlp_logs_with_gen_ai_names() {
    let body = body(&[tool_event(), model_event()], ExportLevel::Course);
    let resource = &body["resourceLogs"][0];
    assert_eq!(
        resource["resource"]["attributes"][0],
        json!({"key": "service.name", "value": {"stringValue": "duowave"}})
    );
    let scope = &resource["scopeLogs"][0];
    assert_eq!(scope["scope"]["name"], "duowave.course");
    let records = scope["logRecords"].as_array().unwrap();
    assert_eq!(records.len(), 2);

    let tool = &records[0];
    assert_eq!(tool["timeUnixNano"], "1765000000123000000");
    assert_eq!(
        (tool["severityNumber"].as_u64(), tool["severityText"].as_str()),
        (Some(13), Some("WARN")),
        "a failed tool"
    );
    assert_eq!(tool["body"], json!({"stringValue": "step.tool"}), "no text at the course level");
    assert_eq!(value_of(tool, "duowave.id"), Some(json!({"intValue": "42"})));
    assert_eq!(value_of(tool, "duowave.course"), Some(json!({"stringValue": "c-0123456789ab"})));
    assert_eq!(value_of(tool, "duowave.kind"), Some(json!({"stringValue": "step.tool"})));
    assert_eq!(value_of(tool, "duowave.how"), Some(json!({"stringValue": "seen"})));
    assert_eq!(value_of(tool, "duowave.work"), Some(json!({"stringValue": "7"})));
    assert_eq!(value_of(tool, "duowave.system"), Some(json!({"stringValue": "duowave"})));
    assert_eq!(value_of(tool, "duowave.folder"), Some(json!({"stringValue": "sayt"})));
    assert_eq!(value_of(tool, "gen_ai.tool.name"), Some(json!({"stringValue": "execute"})));
    assert_eq!(value_of(tool, "duowave.data.ok"), Some(json!({"boolValue": false})));
    assert_eq!(value_of(tool, "duowave.data.ms"), Some(json!({"intValue": "1200"})));
    assert_eq!(value_of(tool, "duowave.data.command"), None, "no commands at the course level");
    assert_eq!(value_of(tool, "duowave.data.path"), None, "no paths at the course level");

    let model = &records[1];
    assert_eq!(value_of(model, "gen_ai.request.model"), Some(json!({"stringValue": "claude-sonnet"})));
    assert_eq!(value_of(model, "gen_ai.usage.input_tokens"), Some(json!({"intValue": "1200"})));
    assert_eq!(value_of(model, "gen_ai.usage.output_tokens"), Some(json!({"intValue": "80"})));
    assert_eq!(value_of(model, "duowave.data.place"), Some(json!({"stringValue": "work"})));
    assert_eq!(value_of(model, "duowave.data.why"), None);
    assert_eq!(model["severityText"], "INFO");
}

#[test]
fn the_texts_level_sends_the_line_and_all_the_data() {
    let tool = record(&tool_event(), ExportLevel::Texts);
    assert_eq!(tool["body"], json!({"stringValue": "execute npm test"}));
    assert_eq!(value_of(&tool, "duowave.data.command"), Some(json!({"stringValue": "npm test"})));
    assert_eq!(value_of(&tool, "duowave.data.path"), Some(json!({"stringValue": "/work/site"})));
    let lists = Stored {
        id: 1,
        event: Event::new(course::NONE, kinds::RULE, course::DUOWAVE, How::Seen).data(json!({"ids": [1, 2]})),
    };
    assert_eq!(
        value_of(&record(&lists, ExportLevel::Texts), "duowave.data.ids"),
        Some(json!({"stringValue": "[1,2]"}))
    );
    assert_eq!(value_of(&record(&lists, ExportLevel::Course), "duowave.data.ids"), None);
}

#[test]
fn addresses_get_their_logs_path() {
    assert_eq!(logs_url("https://otel.example:4318"), "https://otel.example:4318/v1/logs");
    assert_eq!(logs_url(" https://otel.example:4318/ "), "https://otel.example:4318/v1/logs");
    assert_eq!(logs_url("http://127.0.0.1:4318/v1/logs"), "http://127.0.0.1:4318/v1/logs");
    assert!(valid_address("http://localhost:4318"));
    assert!(!valid_address("otel.example:4318"));
    assert!(!valid_address("ftp://otel.example"));
    assert!(!valid_address(""));
}

fn write(db: &Db, n: usize) {
    for at in 0..n {
        db.course()
            .write(Event::new(course::NONE, kinds::STEP_SAYS, course::DUOWAVE, How::Told).text(format!("line {at}")));
    }
}

/// A cursor begins at the newest event: the past is not sent. Then what came after, in batches; a new address
/// begins again.
#[test]
fn the_cursor_starts_at_the_newest_and_moves_after_a_batch() {
    let db = Db::memory();
    let dir = tempfile::tempdir().unwrap();
    let cursor = dir.path().join("course-export.json");
    write(&db, 3);
    let (events, url) = next(&db, &cursor, "http://otel.example").unwrap();
    assert!(events.is_empty(), "the past stays");
    assert_eq!(url, "http://otel.example/v1/logs");
    let kept = Cursor::load(&cursor).unwrap();
    assert_eq!(kept.url, url);
    assert!(kept.after > 0);

    write(&db, BATCH + 2);
    let (events, _) = next(&db, &cursor, "http://otel.example").unwrap();
    assert_eq!(events.len(), BATCH);
    assert_eq!(events[0].id, kept.after + 1);
    Cursor { url: url.clone(), after: events.last().unwrap().id }.save(&cursor).unwrap();
    let (events, _) = next(&db, &cursor, "http://otel.example/").unwrap();
    assert_eq!(events.len(), 2);

    let (events, _) = next(&db, &cursor, "http://other.example").unwrap();
    assert!(events.is_empty(), "a new address begins at the newest");
    assert_eq!(Cursor::load(&cursor).unwrap().url, "http://other.example/v1/logs");
}

fn export(db: &Arc<Db>, dir: &Path) -> Arc<Export> {
    let settings = Arc::new(SettingsService::new(db.clone(), EventBus::new()));
    Export::new(db, settings, dir.join("course-export.json"))
}

#[test]
fn a_failure_is_an_event_at_most_every_ten_minutes() {
    let db = Arc::new(Db::memory());
    let dir = tempfile::tempdir().unwrap();
    let export = export(&db, dir.path());
    let failure = Failure { status: Some(503), error: "HTTP 503".into(), events: 12 };
    export.failed(&failure);
    export.failed(&failure);
    let failed = course::read(&db, &Filter { kinds: vec![kinds::EXPORT_FAILED.into()], ..Filter::default() }).unwrap();
    assert_eq!(failed.len(), 1);
    let event = &failed[0].event;
    assert_eq!((event.course.as_str(), event.who.as_str(), event.how), (course::NONE, course::DUOWAVE, How::Seen));
    assert_eq!(event.data, Some(json!({"status": 503, "error": "HTTP 503", "events": 12})));
    assert_eq!(export.view().error.as_deref(), Some("HTTP 503"));
}

#[test]
fn the_setting_wants_an_address_and_a_new_one_begins_again() {
    let db = Arc::new(Db::memory());
    let dir = tempfile::tempdir().unwrap();
    let export = export(&db, dir.path());
    assert!(!export.setting().on, "off by default");
    assert!(export
        .set(WorksExport { on: true, url: "otel.example".into(), level: ExportLevel::Course }, None)
        .is_err());
    Cursor { url: "http://otel.example/v1/logs".into(), after: 5 }.save(&export.cursor).unwrap();
    let view = export
        .set(WorksExport { on: true, url: " http://otel.example ".into(), level: ExportLevel::Texts }, None)
        .unwrap();
    assert_eq!(view.setting, WorksExport { on: true, url: "http://otel.example".into(), level: ExportLevel::Texts });
    assert!(Cursor::load(&export.cursor).is_none(), "switched on: from the newest");
    assert_eq!(
        serde_json::to_value(&view).unwrap(),
        json!({"on": true, "url": "http://otel.example", "level": "texts"})
    );
}

/// The whole way: a collector on this computer takes one batch, the cursor moves past it.
#[tokio::test]
async fn a_batch_goes_to_the_collector_and_the_cursor_moves() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let collector = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut got = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let n = socket.read(&mut buffer).await.unwrap();
            got.extend_from_slice(&buffer[..n]);
            let text = String::from_utf8_lossy(&got).to_string();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|n| n.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if got.len() >= end + 4 + length {
                    socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}").await.unwrap();
                    return (text[..end].to_string(), String::from_utf8_lossy(&got[end + 4..]).to_string());
                }
            }
            if n == 0 {
                panic!("the request ended early");
            }
        }
    });

    let db = Arc::new(Db::memory());
    let dir = tempfile::tempdir().unwrap();
    let export = export(&db, dir.path());
    export.set(WorksExport { on: true, url: address.clone(), level: ExportLevel::Course }, None).unwrap();
    assert_eq!(export.once().await, Ok(0), "the first look sets the cursor");
    write(&db, 2);
    assert_eq!(export.once().await, Ok(2));
    let (head, body) = collector.await.unwrap();
    assert!(head.starts_with("POST /v1/logs "), "{head}");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["resourceLogs"][0]["scopeLogs"][0]["logRecords"].as_array().unwrap().len(), 2);
    assert_eq!(body["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0]["body"]["stringValue"], "step.says");
    assert_eq!(export.once().await, Ok(0), "nothing new");
    assert!(export.view().sent_at.is_some());
}
