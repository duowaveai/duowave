//! Agents' cards pinned to a desk (docs/plans/widgets-apps.md, §9), the table `desk_pinned_cards` (migration 0027).
//! A person taps «Поставить на стол» under an agent's card in the chat: the card is kept here with the agent that may
//! update it (`card_update` on /mcp/home, never a pin of its own), and the desk's layout gets `pinned.<id>` in its
//! `added`. A project's pinned cards go with the project, as its desk does (desks.rs, `forget_project`).
//!
//! This module owns the table and the layout's part of a pin; the gateway's routes (gateway/src/panel/desk.rs) and
//! the home line (crates/duowave-apps/src/mcp/home_line.rs) go through it.

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};

use super::desks::KIND;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_iso;

/// What a pinned card's widget key begins with: `pinned.<id>`.
pub const KEY: &str = "pinned.";
/// A card bigger than this is not a card.
pub const CARD_MAX: usize = 64 * 1024;
/// The longest title.
pub const TITLE_MAX: usize = 120;

/// A pinned card as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Pinned {
    /// `pc-<12 hex>`.
    pub id: String,
    /// The agent's system: `agent-<key id>`.
    pub agent: String,
    /// The desk's row: `gateway:<person>`, `helper:<person>` or `project:<thread>`.
    pub desk: String,
    pub title: Option<String>,
    /// The card's parts, as the kit draws them.
    pub card: Value,
    /// Where it came from: a chat line or a work id.
    pub origin: Option<String>,
    /// `person-<id>` or `household`.
    pub created_by: String,
    pub created_at: String,
    /// When it last changed: the panel's `at`.
    pub updated_at: String,
}

impl Pinned {
    /// The widget's key in a desk's layout.
    pub fn key(&self) -> String {
        key_of(&self.id)
    }
}

/// The widget key of a pinned card.
pub fn key_of(id: &str) -> String {
    format!("{KEY}{id}")
}

/// A card to pin.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPinned {
    pub agent: String,
    pub desk: String,
    pub title: Option<String>,
    pub card: Value,
    pub origin: Option<String>,
    pub created_by: String,
}

const COLUMNS: &str = "id, agent, desk, title, card, origin, created_by, created_at, updated_at";

fn pinned_of(row: &Row) -> rusqlite::Result<Pinned> {
    let card: String = row.get(4)?;
    Ok(Pinned {
        id: row.get(0)?,
        agent: row.get(1)?,
        desk: row.get(2)?,
        title: row.get(3)?,
        card: serde_json::from_str(&card).unwrap_or(Value::Null),
        origin: row.get(5)?,
        created_by: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

/// The agent's system id: `agent-<key id>`, as a work's `system` names it; a bare key id is taken as one.
pub fn agent_id(given: &str) -> String {
    let given = given.trim();
    if given.starts_with("agent-") {
        given.to_string()
    } else {
        format!("agent-{given}")
    }
}

/// A layout with `key` on the desk: in `added`, and no longer hidden. No layout kept: a fresh one on the new start
/// set (`start: 2`, panel/src/shell/widgets.ts), so the desk's own starting widgets stay.
pub fn with_key(layout: Option<Value>, key: &str) -> Value {
    let mut layout = layout
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({ "v": 1, "hidden": [], "added": [], "places": {}, "order": [], "start": 2 }));
    let list = |layout: &mut Value, field: &str| -> Vec<Value> {
        layout.get(field).and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let mut added = list(&mut layout, "added");
    if !added.iter().any(|entry| entry.as_str() == Some(key)) {
        added.push(json!(key));
    }
    let hidden: Vec<Value> =
        list(&mut layout, "hidden").into_iter().filter(|entry| entry.as_str() != Some(key)).collect();
    layout["added"] = Value::Array(added);
    layout["hidden"] = Value::Array(hidden);
    layout
}

/// A layout without `key` anywhere: not added, not hidden, no place, out of the order and the fresh marks, no cells on
/// the grid and nothing of it in the phone's own order and sizes (docs/plans/desk-widgets.md).
pub fn without_key(mut layout: Value, key: &str) -> Value {
    for field in ["added", "hidden", "order"] {
        if let Some(list) = layout.get_mut(field).and_then(Value::as_array_mut) {
            list.retain(|entry| entry.as_str() != Some(key));
        }
    }
    for field in ["places", "fresh", "cells"] {
        if let Some(map) = layout.get_mut(field).and_then(Value::as_object_mut) {
            map.remove(key);
        }
    }
    if let Some(phone) = layout.get_mut("phone") {
        if let Some(order) = phone.get_mut("order").and_then(Value::as_array_mut) {
            order.retain(|entry| entry.as_str() != Some(key));
        }
        if let Some(sizes) = phone.get_mut("sizes").and_then(Value::as_object_mut) {
            sizes.remove(key);
        }
    }
    layout
}

/// A desk's layout written whole (a list of one, as the `state` table keeps its items): when.
pub(crate) fn keep_layout(c: &Connection, row: &str, layout: &Value, at: &str) -> rusqlite::Result<()> {
    let items = serde_json::to_string(std::slice::from_ref(layout)).unwrap_or_else(|_| "[]".into());
    c.execute(
        "INSERT INTO state (kind, device, items, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (kind, device) DO UPDATE SET items = excluded.items, updated_at = excluded.updated_at",
        params![KIND, row, items, at],
    )?;
    Ok(())
}

/// The layout kept in a row, inside a transaction.
pub(crate) fn layout_in(c: &Connection, row: &str) -> rusqlite::Result<Option<Value>> {
    let items: Option<String> = c
        .query_row("SELECT items FROM state WHERE kind = ?1 AND device = ?2", params![KIND, row], |found| found.get(0))
        .optional()?;
    Ok(items
        .and_then(|items| serde_json::from_str::<Vec<Value>>(&items).ok())
        .and_then(|mut items| items.pop())
        .filter(Value::is_object))
}

/// Pins a card: kept, and its key added to the desk's layout, in one transaction. The card and when the desk was
/// kept.
pub fn pin(db: &Db, new: NewPinned) -> rusqlite::Result<(Pinned, String)> {
    let at = now_iso();
    let pinned = Pinned {
        id: format!("pc-{}", random_hex(6)),
        agent: new.agent,
        desk: new.desk,
        title: new.title,
        card: new.card,
        origin: new.origin,
        created_by: new.created_by,
        created_at: at.clone(),
        updated_at: at.clone(),
    };
    db.transaction(|t| {
        t.execute(
            &format!("INSERT INTO desk_pinned_cards ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
            params![
                pinned.id,
                pinned.agent,
                pinned.desk,
                pinned.title,
                pinned.card.to_string(),
                pinned.origin,
                pinned.created_by,
                pinned.created_at,
                pinned.updated_at,
            ],
        )?;
        let layout = with_key(layout_in(t, &pinned.desk)?, &pinned.key());
        keep_layout(t, &pinned.desk, &layout, &at)
    })?;
    Ok((pinned, at))
}

/// One pinned card.
pub fn pinned(db: &Db, id: &str) -> rusqlite::Result<Option<Pinned>> {
    db.with(|c| {
        c.query_row(&format!("SELECT {COLUMNS} FROM desk_pinned_cards WHERE id = ?1"), [id], pinned_of).optional()
    })
}

/// An agent's pinned cards, the newest change first, at most `limit`.
pub fn of_agent(db: &Db, agent: &str, limit: usize) -> rusqlite::Result<Vec<Pinned>> {
    db.with(|c| {
        let mut statement = c.prepare(&format!(
            "SELECT {COLUMNS} FROM desk_pinned_cards WHERE agent = ?1 ORDER BY updated_at DESC, rowid DESC LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![agent, limit as i64], pinned_of)?;
        rows.collect()
    })
}

/// Whether an agent has any card pinned: its `card_update` is offered only then.
pub fn agent_has(db: &Db, agent: &str) -> bool {
    db.with(|c| c.query_row("SELECT 1 FROM desk_pinned_cards WHERE agent = ?1 LIMIT 1", [agent], |_| Ok(())).optional())
        .ok()
        .flatten()
        .is_some()
}

/// A pinned card's new look (and title, when given): when it changed. None: no such card.
pub fn update(db: &Db, id: &str, card: &Value, title: Option<&str>) -> rusqlite::Result<Option<String>> {
    let at = now_iso();
    let changed = db.with(|c| match title {
        Some(title) => c.execute(
            "UPDATE desk_pinned_cards SET card = ?2, title = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, card.to_string(), title, at],
        ),
        None => c.execute(
            "UPDATE desk_pinned_cards SET card = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, card.to_string(), at],
        ),
    })?;
    Ok((changed > 0).then_some(at))
}

/// Unpins a card: it goes, and its key leaves the desk's layout, in one transaction. When the desk was kept; none:
/// there was no such card.
pub fn unpin(db: &Db, id: &str) -> rusqlite::Result<Option<String>> {
    let Some(pinned) = pinned(db, id)? else { return Ok(None) };
    let at = now_iso();
    db.transaction(|t| {
        t.execute("DELETE FROM desk_pinned_cards WHERE id = ?1", [id])?;
        if let Some(layout) = layout_in(t, &pinned.desk)? {
            keep_layout(t, &pinned.desk, &without_key(layout, &pinned.key()), &at)?;
        }
        Ok(())
    })?;
    Ok(Some(at))
}

/// The cards pinned to a desk's row go (inside a project's deletion): how many.
pub fn forget_desk(c: &Connection, row: &str) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM desk_pinned_cards WHERE desk = ?1", [row])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(text: &str) -> Value {
        json!({ "big": { "value": text, "label": "Выручка" } })
    }

    #[test]
    fn a_pin_is_kept_on_its_desk_and_an_unpin_takes_it_away() {
        let db = Db::memory();
        let row = "project:t-0123456789ab";
        let new = |agent: &str| NewPinned {
            agent: agent_id(agent),
            desk: row.into(),
            title: Some("Выручка".into()),
            card: card("12 400"),
            origin: Some("w-1".into()),
            created_by: "person-u-barista".into(),
        };
        let (first, _) = pin(&db, new("a1b2c3d4e5f6")).unwrap();
        assert!(first.id.starts_with("pc-") && first.id.len() == 15, "{}", first.id);
        assert_eq!(first.agent, "agent-a1b2c3d4e5f6");
        assert_eq!(pinned(&db, &first.id).unwrap().as_ref(), Some(&first));
        assert!(agent_has(&db, "agent-a1b2c3d4e5f6") && !agent_has(&db, "agent-other"));
        // No layout before: a fresh one on the new start set, the key added.
        let layout = super::super::desks::kept(&db, row).unwrap().unwrap().0;
        assert_eq!(layout["added"], json!([first.key()]));
        assert_eq!(layout["start"], 2);
        let (second, _) = pin(&db, new("agent-a1b2c3d4e5f6")).unwrap();
        let at = update(&db, &second.id, &card("13 000"), None).unwrap().unwrap();
        let changed = pinned(&db, &second.id).unwrap().unwrap();
        assert_eq!((changed.card, changed.title, changed.updated_at), (card("13 000"), Some("Выручка".into()), at));
        assert_eq!(update(&db, "pc-000000000000", &card("1"), None).unwrap(), None);
        unpin(&db, &first.id).unwrap().unwrap();
        let layout = super::super::desks::kept(&db, row).unwrap().unwrap().0;
        assert_eq!(layout["added"], json!([second.key()]));
        assert_eq!(pinned(&db, &first.id).unwrap(), None);
        assert_eq!(unpin(&db, &first.id).unwrap(), None);
    }

    #[test]
    fn a_kept_layout_keeps_what_it_had() {
        let layout = json!({ "v": 1, "added": ["core.notes"], "hidden": ["pinned.pc-1"], "places": {}, "order": [] });
        let with = with_key(Some(layout.clone()), "pinned.pc-1");
        assert_eq!((with["added"].clone(), with["hidden"].clone()), (json!(["core.notes", "pinned.pc-1"]), json!([])));
        assert!(with.get("start").is_none(), "an old desk stays old");
        let mut placed = with.clone();
        placed["places"]["pinned.pc-1"] = json!({ "x": 0, "y": 0 });
        placed["order"] = json!(["pinned.pc-1", "core.notes"]);
        let without = without_key(placed, "pinned.pc-1");
        assert_eq!(without["added"], json!(["core.notes"]));
        assert_eq!((without["places"].clone(), without["order"].clone()), (json!({}), json!(["core.notes"])));
        // On the grid: its cells and the phone's own order and size go too, the rest stays.
        let grid = json!({ "v": 1, "added": ["pinned.pc-1"], "grid": 1,
            "cells": { "pinned.pc-1": { "col": 0, "row": 0, "size": "wide" }, "core.hub": { "col": 4, "row": 0, "size": "large" } },
            "phone": { "order": ["core.hub", "pinned.pc-1"], "sizes": { "pinned.pc-1": "small" } } });
        let without = without_key(grid, "pinned.pc-1");
        assert_eq!(without["cells"], json!({ "core.hub": { "col": 4, "row": 0, "size": "large" } }));
        assert_eq!(without["phone"], json!({ "order": ["core.hub"], "sizes": {} }));
        assert_eq!(without["grid"], json!(1));
    }
}
