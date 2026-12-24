//! The panel's desks as the `state` table keeps them (docs/plans/desk.md; project desks: docs/plans/widgets-apps.md,
//! stage 2). One row a desk, kind `desk`: a person's own per role of the panel (`gateway:<person>`, `helper:<person>`),
//! and one per project, shared by everyone who sees the project (`project:<thread>`). The row's items are a list of
//! one: the layout, which the panel owns (shell/widgets.ts) and the gateway keeps whole.
//!
//! This module is the one owner of the row's shape: the gateway's routes (gateway/src/panel/desk.rs), a project's
//! deletion (threads.rs) and Thinking in a project's chat (chat.rs, `desk_note`) read through it. It also tells what
//! changed between two layouts, for the event log's `desk.change` (rule 4).
//!
//! A desk on the grid (docs/plans/desk-widgets.md, «Desks and apps that already exist») is still `v: 1`, with new fields
//! beside the old ones: `cells` (widget → `{col, row, size}` on a computer), `phone` (`{order?, sizes?}`, the phone's
//! own order and sizes) and the mark `grid: 1`. A desk without them reads as before.

use std::collections::BTreeSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::core::identity::principal::{Principal, PrincipalKind};
use crate::course::{self, kinds, Event, How};
use crate::platform::http::ApiError;
use crate::storage::Db;

/// The rows' kind in the `state` table.
pub const KIND: &str = "desk";
/// The events one write of a desk gives at most.
pub const CHANGES_MAX: usize = 20;
/// The apps of a desk Thinking is told of at most.
pub const APPS_MAX: usize = 12;
/// What a project's desk key begins with (`project:<thread>`).
pub const PROJECT: &str = "project:";
/// A widget's sizes on the grid, as the panel writes them: small 2×2 cells, wide 4×2, tall 2×4, large 4×4.
pub const SIZES: [&str; 4] = ["small", "wide", "tall", "large"];

/// A desk asked for: its row, its key as the panel names it, who asks (for the events), and its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub row: String,
    pub desk: String,
    pub who: String,
    pub project: Option<String>,
}

impl Row {
    /// The row of the desk a key names, for this person: their own (or the household's, without people) per role, or a
    /// project's they see; never a key's.
    pub fn of(chat: &super::chat::Chat, principal: &Principal, key: &str) -> Result<Row, ApiError> {
        let project = key.strip_prefix(PROJECT);
        let personal = key == "gateway" || key == "helper";
        if !personal && project.is_none_or(str::is_empty) {
            return Err(ApiError::not_found(crate::tr!(services::desk_exists_for)));
        }
        let who = match principal.kind {
            PrincipalKind::User => course::person(&principal.id),
            PrincipalKind::Household => course::HOUSEHOLD.to_string(),
            PrincipalKind::ApiKey | PrincipalKind::System => {
                return Err(ApiError::forbidden(crate::tr!(services::desk_exists_for_people)));
            }
        };
        match project {
            Some(thread) => {
                let thread = chat.own_project(principal, thread)?;
                Ok(Row { row: project_row(&thread.id), desk: key.to_string(), who, project: Some(thread.id) })
            }
            None => Ok(Row { row: format!("{key}:{}", principal.id), desk: key.to_string(), who, project: None }),
        }
    }
}

/// The changes a person made to a desk, as events of the log (rule 4).
pub fn told(db: &Db, row: &Row, old: Option<&Value>, new: Option<&Value>, why: Option<Why>, named: &[String]) {
    for change in changes(old, new, why, named) {
        let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, row.who.clone(), change.how)
            .data(change.data(&row.desk));
        db.course().write(event);
    }
}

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

/// Why the panel wrote its desk, as it says (`?why=`): a widget moved by hand, a widget's size changed by hand, the
/// desk laid out again («Расставить заново»), put back («Вернуть как было»), or laid on the grid, once, from the canvas
/// it had (docs/plans/desk-widgets.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Move,
    Size,
    Reset,
    Restore,
    Grid,
}

impl Why {
    /// The panel's word; any other is none.
    pub fn parse(word: &str) -> Option<Why> {
        match word {
            "move" => Some(Why::Move),
            "size" => Some(Why::Size),
            "reset" => Some(Why::Reset),
            "restore" => Some(Why::Restore),
            "grid" => Some(Why::Grid),
            _ => None,
        }
    }

    /// Whether the panel names the widgets it wrote for (`&widget=a,b`): the ones a person moved or sized.
    pub fn names_widgets(self) -> bool {
        matches!(self, Why::Move | Why::Size)
    }
}

/// One change of a desk, for its `desk.change` event: what (`add`, `land`, `remove`, `full`, `normal`, `lock`,
/// `unlock`, `move`, `resized`, `reset`, `restore`, `grid`), of which widget, the size a resized one took, whether the
/// change was the phone's own (its order or its sizes), and how it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskChange {
    pub what: &'static str,
    pub widget: Option<String>,
    pub size: Option<&'static str>,
    pub phone: bool,
    pub how: How,
}

impl DeskChange {
    fn of(what: &'static str, widget: Option<&str>, how: How) -> DeskChange {
        DeskChange { what, widget: widget.map(str::to_string), size: None, phone: false, how }
    }

    fn sized(mut self, size: &'static str) -> DeskChange {
        self.size = Some(size);
        self
    }

    fn on_phone(mut self) -> DeskChange {
        self.phone = true;
        self
    }

    /// Its event's data: the desk as the panel names it, what, and the widget, its size and `phone: true` when there
    /// are.
    pub fn data(&self, desk: &str) -> Value {
        let mut data = json!({ "desk": desk, "what": self.what });
        if let Some(widget) = &self.widget {
            data["widget"] = json!(widget);
        }
        if let Some(size) = self.size {
            data["size"] = json!(size);
        }
        if self.phone {
            data["phone"] = json!(true);
        }
        data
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

/// The widgets people put on a desk, in the order they came.
pub fn added(layout: &Value) -> Vec<String> {
    listed(Some(layout), "added")
}

/// The widgets people took off a desk.
pub fn hidden(layout: &Value) -> Vec<String> {
    listed(Some(layout), "hidden")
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

/// A layout's cells on the grid: widget → `{col, row, size}`.
fn cells(layout: Option<&Value>) -> Map<String, Value> {
    layout.and_then(|layout| layout.get("cells")).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Whether a cell moved: its column or its row.
fn moved_cell(old: Option<&Value>, new: &Value) -> bool {
    let Some(old) = old else { return true };
    ["col", "row"].iter().any(|field| old.get(field) != new.get(field))
}

/// A size of the grid's, as the panel wrote it; any other word is none.
fn size_of(value: Option<&Value>) -> Option<&'static str> {
    let word = value?.as_str()?;
    SIZES.into_iter().find(|size| *size == word)
}

/// The phone's own part of a layout: its field `order` (a list) or `sizes` (widget → size).
fn phone(layout: Option<&Value>, field: &str) -> Option<Value> {
    layout.and_then(|layout| layout.get("phone")).and_then(|phone| phone.get(field)).cloned()
}

/// Whether a desk is laid on the grid (`grid: 1`).
fn on_grid(layout: Option<&Value>) -> bool {
    layout.and_then(|layout| layout.get("grid")).and_then(Value::as_u64).is_some_and(|grid| grid >= 1)
}

/// The widgets in a layout's cells in reading order, rows top to bottom, then left to right.
pub fn reading_order(layout: &Value) -> Vec<String> {
    let number = |cell: &Value, field: &str| cell.get(field).and_then(Value::as_u64).unwrap_or(u64::MAX);
    let mut placed: Vec<(u64, u64, String)> =
        cells(Some(layout)).into_iter().map(|(key, cell)| (number(&cell, "row"), number(&cell, "col"), key)).collect();
    placed.sort();
    placed.into_iter().map(|(_, _, key)| key).collect()
}

/// What changed on a desk from `old` to `new` (none: no layout), as people did it: a widget added or landed from
/// «Примерка», removed, made full width or normal again, moved or sized by hand (`move`, `resized`: only the widgets
/// the panel names with `why=move` or `why=size`, one event each, its size before its place; the places the desk gives
/// itself are not a person's), the desk locked or unlocked, laid out again or put back (one event each, its places'
/// changes inside it). On the grid a move is a new column or row of the widget's cells, or a new place in the phone's
/// own order, and a size is its cells' size or the phone's own size (`phone`). The desk laid on the grid, once
/// (`why=grid`, or the mark `grid` new on a desk kept before), is one `grid` event, all it moved and sized inside it.
/// Zoom, the view, the order and the shortcuts are no change. At most [`CHANGES_MAX`].
pub fn changes(old: Option<&Value>, new: Option<&Value>, why: Option<Why>, named: &[String]) -> Vec<DeskChange> {
    let converted = old.is_some() && !on_grid(old) && on_grid(new);
    if why == Some(Why::Grid) || (converted && !matches!(why, Some(Why::Reset | Why::Restore))) {
        return vec![DeskChange::of("grid", None, How::Seen)];
    }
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
        // Changes by hand, of the widgets the panel names: one event a widget, its size before its place (a widget
        // made bigger may be shifted to fit). The panel sends a move and a size made together as `size`.
        if why.is_some_and(Why::names_widgets) {
            let (old_cells, new_cells) = (cells(old), cells(new));
            let (old_order, new_order) = (phone(old, "order"), phone(new, "order"));
            let (old_sizes, new_sizes) = (phone(old, "sizes"), phone(new, "sizes"));
            let sized =
                |cells: &Map<String, Value>, key: &str| cells.get(key).and_then(|cell| size_of(cell.get("size")));
            let phone_size =
                |sizes: &Option<Value>, key: &str| size_of(sizes.as_ref().and_then(|sizes| sizes.get(key)));
            let position = |order: &Option<Value>, key: &str| {
                order.as_ref().and_then(Value::as_array)?.iter().position(|entry| entry.as_str() == Some(key))
            };
            for key in named {
                let size = sized(&new_cells, key)
                    .filter(|size| old_cells.contains_key(key) && Some(*size) != sized(&old_cells, key));
                let phone_sized = phone_size(&new_sizes, key).filter(|size| Some(*size) != phone_size(&old_sizes, key));
                let moved = match new_cells.get(key) {
                    Some(cell) => moved_cell(old_cells.get(key), cell),
                    None => new_places.get(key).is_some_and(|place| moved_place(old_places.get(key), place)),
                };
                let at = position(&new_order, key);
                let change = DeskChange::of("move", Some(key), How::Said);
                if let Some(size) = size {
                    out.push(DeskChange { what: "resized", ..change }.sized(size));
                } else if let Some(size) = phone_sized {
                    out.push(DeskChange { what: "resized", ..change }.sized(size).on_phone());
                } else if moved {
                    out.push(change);
                } else if at.is_some() && at != position(&old_order, key) {
                    out.push(change.on_phone());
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

/// The apps a desk shows: the keys in its cells (in reading order) and the keys added to it, not taken away; one entry
/// an app (its card when it shows one), at most [`APPS_MAX`]. The panel's own widgets are not apps.
pub fn apps_on(layout: &Value) -> Vec<DeskApp> {
    let hidden = keys(Some(layout), "hidden");
    let mut on = reading_order(layout);
    for key in listed(Some(layout), "added") {
        if !on.contains(&key) {
            on.push(key);
        }
    }
    let mut apps: Vec<DeskApp> = Vec::new();
    for key in on.iter().filter(|key| !hidden.contains(*key)) {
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

    /// docs/plans/desk-widgets.md: on the grid a move is a new cell or a new place in the phone's order, a size by hand
    /// is `resized` with the size (the phone's own with `phone`), only for the widgets the panel names; the conversion
    /// is one `grid` event, whatever it moved.
    #[test]
    fn on_the_grid_moves_sizes_and_the_conversion_are_told_once_each() {
        let canvas = json!({ "v": 1, "added": ["core.notes", "package.p-0123456789ab.card.sales"], "hidden": [],
            "places": { "core.notes": { "x": 0, "y": 0 } } });
        let card = "package.p-0123456789ab.card.sales";
        let grid = json!({ "v": 1, "added": ["core.notes", card], "hidden": [], "places": canvas["places"].clone(),
            "grid": 1, "cells": {
                "core.hub": { "col": 0, "row": 0, "size": "large" },
                "core.notes": { "col": 4, "row": 0, "size": "small" },
                card: { "col": 6, "row": 0, "size": "wide" } },
            "phone": { "order": ["core.hub", "core.notes", card] } });
        // The conversion: one event, by the panel's word or by the mark that came; never twice for a grid desk.
        let converted = changes(Some(&canvas), Some(&grid), Some(Why::Grid), &[]);
        assert_eq!((whats(&converted), converted[0].how), (vec!["grid".to_string()], How::Seen));
        assert_eq!(whats(&changes(Some(&canvas), Some(&grid), None, &[])), ["grid"], "the mark came");
        assert_eq!(converted[0].data("gateway"), json!({ "desk": "gateway", "what": "grid" }));
        assert!(changes(Some(&grid), Some(&grid), None, &[]).is_empty());
        assert_eq!(
            whats(&changes(None, Some(&grid), None, &[])),
            ["add:core.notes".to_string(), format!("add:{card}")]
        );
        // A move by hand: the named widget's cell; another's cell the desk gave itself is none.
        let mut moved = grid.clone();
        moved["cells"]["core.notes"] = json!({ "col": 4, "row": 2, "size": "small" });
        moved["cells"][card] = json!({ "col": 8, "row": 0, "size": "wide" });
        assert!(changes(Some(&grid), Some(&moved), None, &[]).is_empty(), "no word, no move");
        assert_eq!(
            whats(&changes(Some(&grid), Some(&moved), Some(Why::Move), &["core.notes".into()])),
            ["move:core.notes"]
        );
        // Reordered on the phone: a move of the phone's own.
        let mut reordered = grid.clone();
        reordered["phone"]["order"] = json!([card, "core.hub", "core.notes"]);
        let phone_move = changes(Some(&grid), Some(&reordered), Some(Why::Move), &[card.into()]);
        assert_eq!((whats(&phone_move), phone_move[0].phone), (vec![format!("move:{card}")], true));
        // A size by hand on the computer, and the phone's own size.
        let mut sized = grid.clone();
        sized["cells"][card]["size"] = json!("large");
        sized["cells"]["core.notes"]["size"] = json!("tall");
        let resized = changes(Some(&grid), Some(&sized), Some(Why::Size), &[card.into()]);
        assert_eq!(whats(&resized), [format!("resized:{card}")], "only the named widget");
        assert_eq!(
            resized[0].data("gateway"),
            json!({ "desk": "gateway", "what": "resized", "widget": card, "size": "large" })
        );
        let mut small_on_phone = grid.clone();
        small_on_phone["phone"]["sizes"] = json!({ card: "small" });
        let on_phone = changes(Some(&grid), Some(&small_on_phone), Some(Why::Size), &[card.into()]);
        assert_eq!(
            on_phone[0].data("gateway"),
            json!({ "desk": "gateway", "what": "resized", "widget": card, "size": "small", "phone": true })
        );
        // A size the grid does not have, or the same size again, is no change.
        let mut odd = grid.clone();
        odd["cells"][card]["size"] = json!("huge");
        assert!(changes(Some(&grid), Some(&odd), Some(Why::Size), &[card.into()]).is_empty());
        assert!(changes(Some(&grid), Some(&grid), Some(Why::Size), &[card.into()]).is_empty());
        // A move and a size made together come as `size`: each widget is told once, its size before its place.
        let mut both = grid.clone();
        both["cells"]["core.notes"] = json!({ "col": 4, "row": 2, "size": "small" });
        both["cells"][card] = json!({ "col": 4, "row": 0, "size": "large" });
        assert_eq!(
            whats(&changes(Some(&grid), Some(&both), Some(Why::Size), &[card.into(), "core.notes".into()])),
            [format!("resized:{card}"), "move:core.notes".to_string()]
        );
        // The words of the panel.
        assert_eq!((Why::parse("size"), Why::parse("grid")), (Some(Why::Size), Some(Why::Grid)));
        assert!(Why::Size.names_widgets() && Why::Move.names_widgets() && !Why::Grid.names_widgets());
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
        // On the grid: what stands in the cells counts too, in reading order, then what was added.
        let grid = json!({ "added": ["package.p-0123456789ab.card.sales"], "hidden": ["package.p-aaaaaaaaaaaa.window"],
            "cells": {
                "package.p-ba9876543210.card.stock": { "col": 0, "row": 2, "size": "wide" },
                "package.p-cccccccccccc.window": { "col": 4, "row": 0, "size": "small" },
                "package.p-aaaaaaaaaaaa.window": { "col": 8, "row": 0, "size": "small" },
                "core.hub": { "col": 0, "row": 0, "size": "large" } } });
        let apps: Vec<String> = apps_on(&grid).into_iter().map(|on| on.app).collect();
        assert_eq!(apps, ["p-cccccccccccc", "p-ba9876543210", "p-0123456789ab"]);
        assert_eq!(
            reading_order(&grid),
            [
                "core.hub",
                "package.p-cccccccccccc.window",
                "package.p-aaaaaaaaaaaa.window",
                "package.p-ba9876543210.card.stock"
            ]
        );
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
