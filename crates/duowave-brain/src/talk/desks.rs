//! The panel's desks as the `state` table keeps them (docs/plans/desk.md; project desks: docs/plans/widgets-apps.md,
//! stage 2). One row a desk, kind `desk`: a person's own per role of the panel (`gateway:<person>`, `helper:<person>`),
//! and one per project, shared by everyone who sees the project (`project:<thread>`). The row's items are a list of
//! one: the layout, which the panel owns (shell/widgets.ts) and the gateway keeps whole.
//!
//! This module is the one owner of the row's shape: the gateway's routes (gateway/src/panel/desk.rs), a project's
//! deletion (threads.rs) and Thinking in a project's chat (chat.rs, `desk_note`) read through it. It also tells what
//! changed between two layouts, for the event log's `desk.change` (rule 4).

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::course::How;
use crate::storage::Db;

/// The rows' kind in the `state` table.
pub const KIND: &str = "desk";
/// The events one write of a desk gives at most.
pub const CHANGES_MAX: usize = 20;
/// The apps of a desk Thinking is told of at most.
pub const APPS_MAX: usize = 12;
/// What a project's desk key begins with (`project:<thread>`).
pub const PROJECT: &str = "project:";

/// The row of a project's desk.
pub fn project_row(thread: &str) -> String {
    format!("{PROJECT}{thread}")
}

/// The layout kept in a row, and when it was kept: the last of the stored list (none in it, or not JSON: `null`, the
/// panel lays out its starting desk). None: no row.
pub fn kept(db: &Db, row: &str) -> rusqlite::Result<Option<(Value, String)>> {
    let found: Option<(String, String)> = db.with(|c| {
        c.query_row(
            "SELECT items, updated_at FROM state WHERE kind = ?1 AND device = ?2",
            params![KIND, row],
            |found| Ok((found.get(0)?, found.get(1)?)),
        )
        .optional()
    })?;
    Ok(found.map(|(items, at)| {
        let layout = serde_json::from_str::<Vec<Value>>(&items).ok().and_then(|mut items| items.pop());
        (layout.unwrap_or(Value::Null), at)
    }))
}

/// Every desk kept: its row and its layout (`null`: the panel lays out its starting desk).
pub fn rows(db: &Db) -> rusqlite::Result<Vec<(String, Value)>> {
    let found: Vec<(String, String)> = db.with(|c| {
        let mut statement = c.prepare("SELECT device, items FROM state WHERE kind = ?1 ORDER BY device")?;
        let rows = statement.query_map(params![KIND], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    })?;
    Ok(found
        .into_iter()
        .map(|(row, items)| {
            let layout = serde_json::from_str::<Vec<Value>>(&items).ok().and_then(|mut items| items.pop());
            (row, layout.unwrap_or(Value::Null))
        })
        .collect())
}

/// A desk's layout changed in one transaction (`change` gets the kept one, none when there is none): the old one, the
/// new one and when it was kept.
pub fn rewrite(
    db: &Db,
    row: &str,
    change: impl FnOnce(Option<Value>) -> Value,
) -> rusqlite::Result<(Option<Value>, Value, String)> {
    let at = crate::utils::time::now_iso();
    db.transaction(|t| {
        let old = super::pinned::layout_in(t, row)?;
        let new = change(old.clone());
        super::pinned::keep_layout(t, row, &new, &at)?;
        Ok((old, new, at.clone()))
    })
}

/// A project's desk goes with the project, its pinned cards with it (inside its deletion's transaction). How many
/// desk rows went.
pub fn forget_project(c: &Connection, thread: &str) -> rusqlite::Result<usize> {
    // The agents' cards pinned to it go too (pinned.rs).
    super::pinned::forget_desk(c, &project_row(thread))?;
    c.execute("DELETE FROM state WHERE kind = ?1 AND device = ?2", params![KIND, project_row(thread)])
}

/// Why the panel wrote its desk, as it says (`?why=`): a widget moved by hand, the desk laid out again («Расставить
/// заново»), or put back («Вернуть как было»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Move,
    Reset,
    Restore,
}

impl Why {
    /// The panel's word; any other is none.
    pub fn parse(word: &str) -> Option<Why> {
        match word {
            "move" => Some(Why::Move),
            "reset" => Some(Why::Reset),
            "restore" => Some(Why::Restore),
            _ => None,
        }
    }
}

/// One change of a desk, for its `desk.change` event: what (`add`, `land`, `remove`, `full`, `normal`, `lock`,
/// `unlock`, `move`, `reset`, `restore`), of which widget, and how it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskChange {
    pub what: &'static str,
    pub widget: Option<String>,
    pub how: How,
}

impl DeskChange {
    fn of(what: &'static str, widget: Option<&str>, how: How) -> DeskChange {
        DeskChange { what, widget: widget.map(str::to_string), how }
    }
}

/// The keys of a layout's field: a list's items, or an object's keys (`fresh` is widget → when); missing — none.
fn keys(layout: Option<&Value>, field: &str) -> BTreeSet<String> {
    match layout.and_then(|layout| layout.get(field)) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(Value::Object(object)) => object.keys().cloned().collect(),
        _ => BTreeSet::new(),
    }
}

/// A list's items in their order.
fn listed(layout: Option<&Value>, field: &str) -> Vec<String> {
    layout
        .and_then(|layout| layout.get(field))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

fn places(layout: Option<&Value>) -> Map<String, Value> {
    layout.and_then(|layout| layout.get("places")).and_then(Value::as_object).cloned().unwrap_or_default()
}

fn full(place: Option<&Value>) -> bool {
    place.and_then(|place| place.get("full")).and_then(Value::as_bool).unwrap_or(false)
}

fn locked(layout: Option<&Value>) -> bool {
    layout.and_then(|layout| layout.get("locked")).and_then(Value::as_bool).unwrap_or(false)
}

/// Whether a place moved: its x, y or width.
fn moved_place(old: Option<&Value>, new: &Value) -> bool {
    let Some(old) = old else { return true };
    ["x", "y", "w"].iter().any(|field| old.get(field) != new.get(field))
}

/// What changed on a desk from `old` to `new` (none: no layout), as people did it: a widget added or landed from
/// «Примерка», removed, made full width or normal again, moved by hand (only the widgets the panel names with
/// `why=move`: the places the desk gives itself are not a person's), the desk locked or unlocked, laid out again or put
/// back (one event each, its places' changes inside it). Zoom, the view, the order and the shortcuts are no change.
/// At most [`CHANGES_MAX`].
pub fn changes(old: Option<&Value>, new: Option<&Value>, why: Option<Why>, moved: &[String]) -> Vec<DeskChange> {
    let mut out = Vec::new();
    match why {
        Some(Why::Reset) => out.push(DeskChange::of("reset", None, How::Said)),
        Some(Why::Restore) => out.push(DeskChange::of("restore", None, How::Said)),
        _ => {}
    }
    let (old_added, old_hidden, old_fresh) = (keys(old, "added"), keys(old, "hidden"), keys(old, "fresh"));
    let new_fresh = keys(new, "fresh");
    for key in listed(new, "added") {
        if old_added.contains(&key) {
            continue;
        }
        let landed = new_fresh.contains(&key) && !old_fresh.contains(&key);
        out.push(if landed {
            DeskChange::of("land", Some(&key), How::Seen)
        } else {
            DeskChange::of("add", Some(&key), How::Said)
        });
    }
    for key in listed(new, "hidden") {
        if !old_hidden.contains(&key) {
            out.push(DeskChange::of("remove", Some(&key), How::Said));
        }
    }
    // Laid out again or put back: the places are the button's, said by its own event.
    if !matches!(why, Some(Why::Reset | Why::Restore)) {
        let (old_places, new_places) = (places(old), places(new));
        for (key, place) in &new_places {
            let was = old_places.get(key);
            match (full(was), full(Some(place))) {
                (false, true) => out.push(DeskChange::of("full", Some(key), How::Said)),
                (true, false) => out.push(DeskChange::of("normal", Some(key), How::Said)),
                _ => {}
            }
        }
        if why == Some(Why::Move) {
            for key in moved {
                if let Some(place) = new_places.get(key) {
                    if moved_place(old_places.get(key), place) {
                        out.push(DeskChange::of("move", Some(key), How::Said));
                    }
                }
            }
        }
    }
    match (locked(old), locked(new)) {
        (false, true) => out.push(DeskChange::of("lock", None, How::Said)),
        (true, false) => out.push(DeskChange::of("unlock", None, How::Said)),
        _ => {}
    }
    out.truncate(CHANGES_MAX);
    out
}

/// An app on a desk: its card (`package.<app>.card.<card>`), or its window (none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskApp {
    pub app: String,
    pub card: Option<String>,
}

/// The apps a desk shows: the keys added to it and not taken away; one entry an app (its card when it shows one), at
/// most [`APPS_MAX`]. The panel's own widgets are not apps.
pub fn apps_on(layout: &Value) -> Vec<DeskApp> {
    let hidden = keys(Some(layout), "hidden");
    let mut apps: Vec<DeskApp> = Vec::new();
    for key in listed(Some(layout), "added").iter().filter(|key| !hidden.contains(*key)) {
        let Some((app, rest)) = key.strip_prefix("package.").and_then(|rest| rest.split_once('.')) else { continue };
        if app.is_empty() || rest.is_empty() {
            continue;
        }
        let card = rest.strip_prefix("card.").filter(|card| !card.is_empty()).map(str::to_string);
        if let Some(known) = apps.iter_mut().find(|known| known.app == app) {
            if known.card.is_none() {
                known.card = card;
            }
        } else if apps.len() < APPS_MAX {
            apps.push(DeskApp { app: app.to_string(), card });
        }
    }
    apps
}

/// Whether an app stands on a person's own desk now (`gateway:<person>` or `helper:<person>`): its card under an
/// answer offers «Поставить на стол» while it does not (docs/plans/landing-chat-tasks.md, §4.3).
pub fn app_on(db: &Db, person: &str, app: &str) -> bool {
    ["gateway", "helper"].iter().any(|role| {
        kept(db, &format!("{role}:{person}"))
            .ok()
            .flatten()
            .is_some_and(|(layout, _)| apps_on(&layout).iter().any(|on| on.app == app))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn whats(changes: &[DeskChange]) -> Vec<String> {
        changes
            .iter()
            .map(|change| match &change.widget {
                Some(widget) => format!("{}:{widget}", change.what),
                None => change.what.to_string(),
            })
            .collect()
    }

    #[test]
    fn each_change_a_person_made_is_told_and_the_desk_s_own_are_not() {
        let old = json!({ "v": 1, "added": ["core.notes"], "hidden": [], "places": {
            "core.notes": { "x": 0, "y": 0 }, "core.works": { "x": 340, "y": 0, "w": 400 } } });
        // Nothing kept before: what stands is added.
        assert_eq!(whats(&changes(None, Some(&old), None, &[])), ["add:core.notes"]);
        // Added from «+», landed from «Примерка», removed.
        let new = json!({ "v": 1, "added": ["core.notes", "core.timers", "package.p-0123456789ab.card.sales"],
            "hidden": ["core.recent"], "fresh": { "package.p-0123456789ab.card.sales": 1 },
            "places": old["places"].clone() });
        let found = changes(Some(&old), Some(&new), None, &[]);
        assert_eq!(whats(&found), ["add:core.timers", "land:package.p-0123456789ab.card.sales", "remove:core.recent"]);
        assert_eq!(found.iter().map(|change| change.how).collect::<Vec<_>>(), [How::Said, How::Seen, How::Said]);
        // A move only when the panel says so; the desk's own places, zoom and view are no change.
        let mut moved = old.clone();
        moved["places"]["core.notes"] = json!({ "x": 20, "y": 0 });
        moved["places"]["core.memory"] = json!({ "x": 0, "y": 400 });
        moved["zoom"] = json!(0.8);
        moved["pan"] = json!({ "x": 10, "y": 10 });
        moved["order"] = json!(["core.works"]);
        assert!(changes(Some(&old), Some(&moved), None, &[]).is_empty());
        let by_hand = changes(Some(&old), Some(&moved), Some(Why::Move), &["core.notes".into(), "core.works".into()]);
        assert_eq!(whats(&by_hand), ["move:core.notes"], "the works did not move");
        // Full width and back; the lock.
        let mut wide = old.clone();
        wide["places"]["core.works"] = json!({ "x": -660, "y": 0, "full": true });
        wide["locked"] = json!(true);
        assert_eq!(whats(&changes(Some(&old), Some(&wide), None, &[])), ["full:core.works", "lock"]);
        assert_eq!(whats(&changes(Some(&wide), Some(&old), None, &[])), ["normal:core.works", "unlock"]);
        // Laid out again, put back: one event, the places inside it; taken away whole: nothing a person removed.
        assert_eq!(whats(&changes(Some(&wide), Some(&old), Some(Why::Reset), &[])), ["reset", "unlock"]);
        assert_eq!(whats(&changes(Some(&old), Some(&wide), Some(Why::Restore), &[])), ["restore", "lock"]);
        assert!(changes(Some(&old), None, None, &[]).is_empty());
        // Missing fields are empty; at most 20.
        let many: Vec<String> = (0..30).map(|n| format!("core.w{n}")).collect();
        assert_eq!(changes(Some(&json!({})), Some(&json!({ "added": many })), None, &[]).len(), CHANGES_MAX);
    }

    #[test]
    fn a_desk_s_apps_are_its_cards_and_windows_once_each() {
        let layout = json!({ "added": [
            "core.notes",
            "package.p-0123456789ab.main",
            "package.p-0123456789ab.card.sales",
            "package.p-ba9876543210.card.stock",
            "package.p-aaaaaaaaaaaa.card.gone",
            "package.p-cccccccccccc.window"
        ], "hidden": ["package.p-aaaaaaaaaaaa.card.gone"] });
        assert_eq!(
            apps_on(&layout),
            [
                DeskApp { app: "p-0123456789ab".into(), card: Some("sales".into()) },
                DeskApp { app: "p-ba9876543210".into(), card: Some("stock".into()) },
                DeskApp { app: "p-cccccccccccc".into(), card: None },
            ]
        );
        let many: Vec<String> = (0..20).map(|n| format!("package.p-{n:012}.card.c")).collect();
        assert_eq!(apps_on(&json!({ "added": many })).len(), APPS_MAX);
        assert!(apps_on(&json!({})).is_empty());
    }

    #[test]
    fn a_kept_desk_is_read_and_a_project_s_is_forgotten() {
        let db = Db::memory();
        assert_eq!(kept(&db, &project_row("t-0123456789ab")).unwrap(), None);
        db.with(|c| {
            c.execute(
                "INSERT INTO state (kind, device, items, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![KIND, project_row("t-0123456789ab"), r#"[{"v":1}]"#, "2026-12-07T10:00:00Z"],
            )
        })
        .unwrap();
        assert_eq!(
            kept(&db, "project:t-0123456789ab").unwrap(),
            Some((serde_json::json!({ "v": 1 }), "2026-12-07T10:00:00Z".to_string()))
        );
        assert_eq!(db.with(|c| forget_project(c, "t-0123456789ab")).unwrap(), 1);
        assert_eq!(kept(&db, "project:t-0123456789ab").unwrap(), None);
    }
}
