//! What the writer does to an event before it is queued: no secrets and nothing long. A field named like a secret
//! with a text in it goes, a text shaped like a known key becomes `[secret]`, the line is cut to 500 characters and the
//! data to 4 KB. Numbers stay: `tokens_in` is a count, not a token.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::Event;

/// The line people read: at most this many characters.
pub const TEXT_MAX: usize = 500;
/// The data as JSON: at most this many bytes.
pub const DATA_MAX: usize = 4096;
/// A text inside the data, before the whole is measured.
const DATA_TEXT_MAX: usize = 1000;
/// A text inside data that is still too big.
const DATA_TEXT_SHORT: usize = 120;

pub(super) fn event(mut event: Event) -> Event {
    event.text = event.text.map(|text| cut(&redact(text.trim()), TEXT_MAX)).filter(|text| !text.is_empty());
    event.data = event.data.and_then(data);
    event
}

/// Known shapes of keys and tokens in a text replaced by `[secret]`.
pub fn redact(text: &str) -> String {
    static SHAPES: OnceLock<Regex> = OnceLock::new();
    let shapes = SHAPES.get_or_init(|| {
        Regex::new(concat!(
            r"sk-[A-Za-z0-9_\-]{16,}",
            r"|vgw_[0-9a-f]{12}_[A-Za-z0-9]{20,}",
            r"|gh[pousr]_[A-Za-z0-9]{20,}",
            r"|github_pat_[A-Za-z0-9_]{20,}",
            r"|xox[abpr]-[A-Za-z0-9\-]{10,}",
            r"|AKIA[0-9A-Z]{16}",
            r"|AIza[0-9A-Za-z_\-]{35}",
            r"|AQ\.[0-9A-Za-z_\-]{40,}",
            r"|eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}",
            r"|-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(-----END [A-Z ]*PRIVATE KEY-----|$)",
            r"|(?i:bearer)\s+[A-Za-z0-9._~+/\-]{16,}=*",
        ))
        .expect("the key shapes")
    });
    match shapes.is_match(text) {
        true => shapes.replace_all(text, "[secret]").into_owned(),
        false => text.to_string(),
    }
}

/// A field whose name says it holds a secret.
fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace('-', "_");
    [
        "secret",
        "token",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "private_key",
        "credential",
    ]
    .iter()
    .any(|word| name.contains(word))
}

fn data(value: Value) -> Option<Value> {
    let value = clean(value, DATA_TEXT_MAX);
    if value.is_null() || value.as_object().is_some_and(Map::is_empty) {
        return None;
    }
    if size(&value) <= DATA_MAX {
        return Some(value);
    }
    let short = clean(value, DATA_TEXT_SHORT);
    if size(&short) <= DATA_MAX {
        return Some(short);
    }
    // Still too big (a long list): only the short plain fields at the top stay.
    let mut kept = Map::new();
    if let Value::Object(fields) = short {
        for (name, field) in fields {
            if matches!(field, Value::Bool(_) | Value::Number(_) | Value::String(_)) {
                kept.insert(name, field);
            }
        }
    }
    kept.insert("cut".into(), Value::Bool(true));
    let kept = Value::Object(kept);
    Some(if size(&kept) <= DATA_MAX { kept } else { serde_json::json!({"cut": true}) })
}

fn clean(value: Value, longest: usize) -> Value {
    match value {
        Value::String(text) => Value::String(cut(&redact(&text), longest)),
        Value::Array(items) => Value::Array(items.into_iter().map(|item| clean(item, longest)).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .filter(|(name, field)| !(secret_name(name) && matches!(field, Value::String(_) | Value::Object(_))))
                .map(|(name, field)| (name, clean(field, longest)))
                .collect(),
        ),
        other => other,
    }
}

fn size(value: &Value) -> usize {
    serde_json::to_string(value).map(|text| text.len()).unwrap_or(usize::MAX)
}

/// At most `max` characters, the cut marked with «…».
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        None => text.to_string(),
        Some((at, _)) => {
            let end = text[..at].char_indices().last().map_or(0, |(i, _)| i);
            format!("{}…", &text[..end])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::{kinds, How};
    use serde_json::json;

    #[test]
    fn secrets_go_and_counts_stay() {
        let event = event(
            Event::new("c-000000000001", kinds::STEP_TOOL, "agent-x", How::Seen)
                .text("curl -H 'Authorization: Bearer abcdefghijklmnopqrstuvwxyz012345' https://x")
                .data(json!({
                    "command": "export OPENAI_API_KEY=sk-abcdefghijklmnopqrstuvwxyz",
                    "api_key": "plain",
                    "token": {"value": "x"},
                    "tokens_in": 120,
                    "path": "/home/user/.env",
                })),
        );
        let text = event.text.unwrap();
        assert!(!text.contains("abcdefghijklmnop") && text.contains("[secret]"), "{text}");
        let data = event.data.unwrap();
        assert_eq!(data["command"], json!("export OPENAI_API_KEY=[secret]"));
        assert!(data.get("api_key").is_none() && data.get("token").is_none());
        assert_eq!(data["tokens_in"], json!(120));
        assert_eq!(data["path"], json!("/home/user/.env"));
    }

    #[test]
    fn long_things_are_cut() {
        let long = "я".repeat(900);
        let event = event(
            Event::new("c-000000000001", kinds::STEP_SAYS, "agent-x", How::Told)
                .text(long.clone())
                .data(json!({"out": long, "list": vec!["x".repeat(200); 60], "n": 3})),
        );
        let text = event.text.unwrap();
        assert_eq!(text.chars().count(), TEXT_MAX);
        assert!(text.ends_with('…'));
        let data = event.data.unwrap();
        assert!(size(&data) <= DATA_MAX, "{}", size(&data));
        assert_eq!(data["n"], json!(3));
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("abcd", 3), "ab…");
    }

    #[test]
    fn empty_things_are_none() {
        let event = event(Event::new("none", kinds::LOG_DROPPED, "duowave", How::Seen).text("  ").data(json!({})));
        assert!(event.text.is_none() && event.data.is_none());
    }
}
