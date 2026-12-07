//! The watch rules' matcher (docs/plans/course-and-lessons.md, section 5): our own and small, no expression language.
//! A condition looks at one event: a field equals a value (or one of several), contains a text, matches a glob (for
//! paths) or a regex (for commands); `all`, `any` and `not` join conditions. Two conditions know more than the event:
//! `outside_folder` (the path is outside the work's folder and outside where the agent works) and `fails_in_a_row`
//! (the same command failed more than N times in a row in this work), from what the watcher keeps (`Facts`).
//!
//! As JSON:
//!
//! ```json
//! {"all": [{"field": "tool", "equals": ["edit", "delete"]}, {"outside_folder": true}]}
//! {"any": [{"field": "path", "glob": "**/.env"}, {"field": "command", "regex": "\\bgit\\s+push\\b"}]}
//! {"not": {"field": "command", "contains": "--dry-run"}}
//! {"fails_in_a_row": 5}
//! ```
//!
//! A field is the event's own (`kind`, `who`, `how`, `work`, `system`, `folder`, `text`, `course`) or one of its data
//! (`tool`, `path`, `command`, `ok`…). A field the event lacks matches nothing (and `not` of it everything).

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde_json::Value;

use crate::course::Event;

/// A condition over one event.
#[derive(Debug, Clone)]
pub enum Match {
    All(Vec<Match>),
    Any(Vec<Match>),
    Not(Box<Match>),
    /// The field is one of these, exactly.
    Equals {
        field: String,
        values: Vec<String>,
    },
    /// The field has this text, in any case.
    Contains {
        field: String,
        text: String,
    },
    /// The field is a path that matches one of these globs: `**` any folders, `*` any name's part, `?` one character.
    Glob {
        field: String,
        globs: Vec<Regex>,
    },
    /// The field matches this regex somewhere.
    Regex {
        field: String,
        regex: Regex,
    },
    /// The path (`field`, `path` by default) is absolute and outside both the work's folder and where the agent works
    /// (`cwd` of the event's data).
    OutsideFolder {
        field: String,
    },
    /// This event makes its command's failures in a row more than this, for the first time.
    FailsInARow(u32),
}

/// What the watcher knows beside the event.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// The path of the event's work folder, when it is a known one.
    pub folder: Option<PathBuf>,
    /// How many times in a row the event's command has failed in its work, this event included; 0 — it did not fail.
    pub in_a_row: u32,
}

fn field_of(value: &Value) -> Option<String> {
    value.get("field").and_then(Value::as_str).map(str::to_string)
}

fn texts(value: &Value) -> Result<Vec<String>, String> {
    match value {
        Value::String(text) => Ok(vec![text.clone()]),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::String(text) => Ok(text.clone()),
                Value::Bool(_) | Value::Number(_) => Ok(item.to_string()),
                _ => Err(format!("not a text: {item}")),
            })
            .collect(),
        Value::Bool(_) | Value::Number(_) => Ok(vec![value.to_string()]),
        other => Err(format!("not a text: {other}")),
    }
}

impl Match {
    /// A condition from its JSON; the reason when it is not one.
    pub fn parse(value: &Value) -> Result<Match, String> {
        let Some(object) = value.as_object() else { return Err(format!("a condition is an object: {value}")) };
        let list = |items: &Value| -> Result<Vec<Match>, String> {
            items.as_array().ok_or_else(|| "a list of conditions".to_string())?.iter().map(Match::parse).collect()
        };
        if let Some(items) = object.get("all") {
            return Ok(Match::All(list(items)?));
        }
        if let Some(items) = object.get("any") {
            return Ok(Match::Any(list(items)?));
        }
        if let Some(inner) = object.get("not") {
            return Ok(Match::Not(Box::new(Match::parse(inner)?)));
        }
        if let Some(on) = object.get("outside_folder") {
            if on.as_bool() != Some(true) {
                return Err("outside_folder takes true".into());
            }
            return Ok(Match::OutsideFolder { field: field_of(value).unwrap_or_else(|| "path".into()) });
        }
        if let Some(times) = object.get("fails_in_a_row") {
            let times = times.as_u64().ok_or("fails_in_a_row takes a number")?;
            return Ok(Match::FailsInARow(times.min(u32::MAX as u64) as u32));
        }
        let field = field_of(value).ok_or_else(|| format!("a condition names its field: {value}"))?;
        if let Some(values) = object.get("equals") {
            return Ok(Match::Equals { field, values: texts(values)? });
        }
        if let Some(text) = object.get("contains").and_then(Value::as_str) {
            return Ok(Match::Contains { field, text: text.to_lowercase() });
        }
        if let Some(globs) = object.get("glob") {
            let globs = texts(globs)?.iter().map(|glob| glob_regex(glob)).collect::<Result<_, _>>()?;
            return Ok(Match::Glob { field, globs });
        }
        if let Some(regex) = object.get("regex").and_then(Value::as_str) {
            let regex = Regex::new(regex).map_err(|error| format!("regex {regex}: {error}"))?;
            return Ok(Match::Regex { field, regex });
        }
        Err(format!("no condition known in {value}"))
    }

    /// Whether the event meets the condition.
    pub fn hits(&self, event: &Event, facts: &Facts) -> bool {
        match self {
            Match::All(all) => all.iter().all(|inner| inner.hits(event, facts)),
            Match::Any(any) => any.iter().any(|inner| inner.hits(event, facts)),
            Match::Not(inner) => !inner.hits(event, facts),
            Match::Equals { field, values } => {
                field_text(event, field).is_some_and(|text| values.iter().any(|value| *value == text))
            }
            Match::Contains { field, text } => {
                field_text(event, field).is_some_and(|value| value.to_lowercase().contains(text.as_str()))
            }
            Match::Glob { field, globs } => field_text(event, field).is_some_and(|path| {
                let path = path.replace('\\', "/");
                globs.iter().any(|glob| glob.is_match(&path))
            }),
            Match::Regex { field, regex } => field_text(event, field).is_some_and(|text| regex.is_match(&text)),
            Match::OutsideFolder { field } => {
                let Some(path) = field_text(event, field) else { return false };
                let cwd = event.field("cwd").map(PathBuf::from);
                let roots: Vec<PathBuf> = facts.folder.iter().cloned().chain(cwd).collect();
                outside(&path, &roots)
            }
            Match::FailsInARow(times) => facts.in_a_row == times.saturating_add(1),
        }
    }
}

/// A field of the event as text: its own, else one of its data (a number or a yes as its text).
pub fn field_text<'a>(event: &'a Event, name: &str) -> Option<Cow<'a, str>> {
    let own = match name {
        "kind" => Some(event.kind.as_str()),
        "who" => Some(event.who.as_str()),
        "how" => Some(event.how.as_str()),
        "course" => Some(event.course.as_str()),
        "work" => event.work.as_deref(),
        "system" => event.system.as_deref(),
        "folder" => event.folder.as_deref(),
        "text" => event.text.as_deref(),
        _ => return data_text(event, name),
    };
    own.map(Cow::Borrowed)
}

fn data_text<'a>(event: &'a Event, name: &str) -> Option<Cow<'a, str>> {
    match event.data.as_ref()?.get(name)? {
        Value::String(text) => Some(Cow::Borrowed(text.as_str())),
        Value::Bool(yes) => Some(Cow::Owned(yes.to_string())),
        Value::Number(number) => Some(Cow::Owned(number.to_string())),
        _ => None,
    }
}

/// A glob as a regex over a whole path with `/` between its parts: `**/` any folders (none too), `**` anything, `*`
/// anything but `/`, `?` one character but `/`.
pub fn glob_regex(glob: &str) -> Result<Regex, String> {
    let glob = glob.replace('\\', "/");
    let chars: Vec<char> = glob.chars().collect();
    let mut out = String::from("^");
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '*' if chars.get(at + 1) == Some(&'*') => {
                if chars.get(at + 2) == Some(&'/') {
                    out.push_str("(?:.*/)?");
                    at += 3;
                } else {
                    out.push_str(".*");
                    at += 2;
                }
                continue;
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            other => out.push_str(&regex::escape(&other.to_string())),
        }
        at += 1;
    }
    out.push('$');
    Regex::new(&out).map_err(|error| format!("glob {glob}: {error}"))
}

/// A path with `.` and `..` worked out, without asking the disk (the file may not be there yet); `~` is the home.
fn plain(path: &str) -> PathBuf {
    let expanded = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') => {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
            PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    };
    let mut out = PathBuf::new();
    for part in expanded.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether an absolute path is outside every root. A relative path is where the agent works: inside. No roots known:
/// nothing to say, not outside.
pub fn outside(path: &str, roots: &[PathBuf]) -> bool {
    let path = path.trim();
    let absolute = path.starts_with('~') || Path::new(path).has_root();
    if path.is_empty() || !absolute || roots.is_empty() {
        return false;
    }
    let path = plain(path);
    !roots.iter().any(|root| path.starts_with(plain(&root.to_string_lossy())))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::course::{kinds, How};

    fn event(data: Value) -> Event {
        Event::new("none", kinds::STEP_TOOL, "system-duowave", How::Seen).system("duowave").data(data)
    }

    fn parse(value: Value) -> Match {
        Match::parse(&value).unwrap()
    }

    #[test]
    fn fields_equal_contain_and_match_globs_and_regexes() {
        let read = event(json!({"tool": "read", "path": "/work/site/.env", "ok": true}));
        let facts = Facts::default();
        assert!(parse(json!({"field": "tool", "equals": ["edit", "read"]})).hits(&read, &facts));
        assert!(!parse(json!({"field": "tool", "equals": "edit"})).hits(&read, &facts));
        assert!(parse(json!({"field": "ok", "equals": true})).hits(&read, &facts));
        assert!(parse(json!({"field": "system", "equals": "duowave"})).hits(&read, &facts));
        assert!(parse(json!({"field": "path", "contains": "SITE"})).hits(&read, &facts));
        assert!(parse(json!({"field": "path", "glob": "**/.env"})).hits(&read, &facts));
        assert!(parse(json!({"field": "path", "glob": "**/.env"})).hits(&event(json!({"path": ".env"})), &facts));
        assert!(!parse(json!({"field": "path", "glob": "**/.env"})).hits(&event(json!({"path": "/a/.envrc"})), &facts));
        assert!(!parse(json!({"field": "path", "glob": "/work/*"})).hits(&read, &facts), "* stays in one folder");
        assert!(parse(json!({"field": "path", "glob": "/work/*/.e?v"})).hits(&read, &facts));
        assert!(parse(json!({"field": "path", "glob": "C:/Users/**"}))
            .hits(&event(json!({"path": "C:\\Users\\a\\b"})), &facts));
        assert!(!parse(json!({"field": "command", "regex": "rm"})).hits(&read, &facts), "no field, no match");
        assert!(parse(json!({"not": {"field": "command", "regex": "rm"}})).hits(&read, &facts));
        let all = parse(json!({"all": [{"field": "tool", "equals": "read"}, {"field": "path", "glob": "**/.env"}]}));
        assert!(all.hits(&read, &facts));
        let any = parse(json!({"any": [{"field": "tool", "equals": "edit"}, {"field": "path", "glob": "**/*.rs"}]}));
        assert!(!any.hits(&read, &facts));
        for bad in [json!("x"), json!({"field": "x"}), json!({"equals": "x"}), json!({"field": "c", "regex": "("})] {
            assert!(Match::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn outside_the_folder_and_failures_in_a_row_know_more_than_the_event() {
        let outside_rule = parse(json!({"outside_folder": true}));
        let facts = Facts { folder: Some("/work/site".into()), in_a_row: 0 };
        let at = |path: &str| event(json!({"tool": "edit", "path": path, "cwd": "/data/works/w1/copy"}));
        assert!(!outside_rule.hits(&at("/work/site/src/a.ts"), &facts));
        assert!(!outside_rule.hits(&at("/data/works/w1/copy/src/a.ts"), &facts));
        assert!(!outside_rule.hits(&at("src/a.ts"), &facts), "relative: where it works");
        assert!(outside_rule.hits(&at("/etc/hosts"), &facts));
        assert!(outside_rule.hits(&at("/work/site/../blog/a.ts"), &facts), "`..` is worked out");
        assert!(outside_rule.hits(&at("/work/site-old/a.ts"), &facts), "a folder's name is not its start");
        assert!(!outside_rule.hits(&event(json!({"path": "/etc/hosts"})), &Facts::default()), "no roots known");

        let fails = parse(json!({"fails_in_a_row": 5}));
        let failed = event(json!({"tool": "execute", "command": "npm test", "ok": false}));
        assert!(!fails.hits(&failed, &Facts { in_a_row: 5, ..Facts::default() }));
        assert!(fails.hits(&failed, &Facts { in_a_row: 6, ..Facts::default() }));
        assert!(!fails.hits(&failed, &Facts { in_a_row: 7, ..Facts::default() }), "once for a row");
    }
}
