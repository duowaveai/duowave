//! The desk's rules a phone's list stands on (docs/plans/phone-cards/README.md, sections 1, 7 and 8): what is on a desk,
//! in what order and in what size on a phone, and what a change from a phone writes. They are the panel's own
//! (panel/src/shell/widgets.ts, `onDesk` and `orderedOnDesk`; panel/src/screens/desk-cells.ts, `phoneOrder`, `phoneSize`,
//! `movedTo`, `dropAt`), over the layout the panel keeps on the hub. The contract's samples hold both to one answer.

use serde_json::{json, Map, Value};

use crate::plugins::manifest::TileSize;
use crate::talk::desks;

/// The hub's own widget: it leads the phone's order while nobody moved it.
pub const HUB: &str = "core.hub";

/// Which desks a widget is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    /// A person's own desk; on a project's when somebody put it there.
    Personal,
    /// A project's desk only, from the start.
    Project,
    /// A project's from the start, and a person's own when they put it there.
    Both,
}

/// What the rules ask of a widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stands {
    pub key: String,
    /// Its size on the computer's desk while nobody picked another, one of `sizes`.
    pub size: TileSize,
    pub sizes: Vec<TileSize>,
    pub on: On,
    /// It stands on a new desk (built-in ones only).
    pub start: bool,
    /// It stood on a desk of the old start set; an app's, when the app says so.
    pub initial: bool,
    /// It hides while there is nothing in it: after the rest, until a person moves it.
    pub hides_empty: bool,
}

fn list(layout: &Value, field: &str) -> Vec<String> {
    let items = layout.get(field).and_then(Value::as_array).into_iter().flatten();
    items.filter_map(Value::as_str).map(str::to_string).collect()
}

fn has(layout: &Value, field: &str, key: &str) -> bool {
    layout.get(field).and_then(Value::as_array).is_some_and(|list| list.iter().any(|entry| entry.as_str() == Some(key)))
}

fn filled(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(fields)) => !fields.is_empty(),
        _ => false,
    }
}

/// A desk nobody changed: nothing taken off, put on or moved, its look as at the start.
fn starting(layout: &Value) -> bool {
    let given = |field: &str| layout.get(field).is_some_and(|value| !value.is_null());
    let yes = |field: &str| layout.get(field) == Some(&Value::Bool(true));
    let untouched = ["hidden", "added", "places", "cells", "phone", "order"];
    !untouched.iter().any(|field| filled(layout.get(*field)))
        && !["zoom", "pan", "shortcuts", "offered"].iter().any(|field| given(field))
        && !yes("locked")
        && !yes("shortcutsBar")
}

/// A desk changed before the new start set: it has no mark `start: 2` and stands by the old set.
pub fn old_desk(layout: &Value) -> bool {
    layout.get("start").and_then(Value::as_u64) != Some(2) && !starting(layout)
}

/// Whether a widget stands on a desk: taken off, no; put on, yes; else by the desk's start set.
pub fn on_desk(widget: &Stands, layout: &Value, project: bool) -> bool {
    if has(layout, "hidden", &widget.key) {
        return false;
    }
    if has(layout, "added", &widget.key) {
        return true;
    }
    if project {
        return widget.on != On::Personal;
    }
    if widget.on == On::Project {
        return false;
    }
    if old_desk(layout) {
        widget.initial
    } else {
        widget.start
    }
}

/// The widgets on a desk in the order of its list: the ones somebody ordered first, then the rest as they came, those
/// that hide while empty last.
pub fn ordered<'a>(widgets: &'a [Stands], layout: &Value, project: bool) -> Vec<&'a Stands> {
    let mut shown: Vec<&Stands> = widgets.iter().filter(|widget| on_desk(widget, layout, project)).collect();
    let order = list(layout, "order");
    shown.sort_by_key(|widget| match order.iter().position(|key| *key == widget.key) {
        Some(at) => (0, at),
        None => (1 + usize::from(widget.hides_empty), 0),
    });
    shown
}

/// The computer's cells of a desk in their reading order.
fn cells(layout: &Value) -> Vec<String> {
    desks::reading_order(layout)
}

/// The phone's own order, once somebody moved a widget on a phone.
fn own_order(layout: &Value) -> Option<Vec<String>> {
    let order = layout.get("phone")?.get("order")?.as_array()?;
    Some(order.iter().filter_map(Value::as_str).map(str::to_string).collect())
}

/// The phone's order of the widgets on the desk (`keys`): its own, else the computer's reading order. A widget in
/// neither, new on the desk, goes first: after the hub when the hub leads.
pub fn phone_order(keys: &[String], layout: &Value) -> Vec<String> {
    let mut known: Vec<String> = Vec::new();
    for key in own_order(layout).unwrap_or_else(|| cells(layout)) {
        if keys.contains(&key) && !known.contains(&key) {
            known.push(key);
        }
    }
    let fresh: Vec<&String> = keys.iter().filter(|key| !known.contains(key)).collect();
    let leads = known.first().is_some_and(|key| key == HUB) || fresh.iter().any(|key| *key == HUB);
    let lead = leads.then(|| HUB.to_string());
    let rest = fresh.into_iter().chain(known.iter()).filter(|key| lead.as_ref() != Some(key)).cloned();
    lead.iter().cloned().chain(rest).collect()
}

fn size_in(value: Option<&Value>) -> Option<TileSize> {
    value.and_then(Value::as_str).and_then(TileSize::parse)
}

/// The size somebody picked for it on a phone, when it takes that.
fn own_size(widget: &Stands, layout: &Value) -> Option<TileSize> {
    let own = size_in(layout.get("phone").and_then(|phone| phone.get("sizes")?.get(&widget.key)));
    own.filter(|size| widget.sizes.contains(size))
}

/// The size of a widget the phone shows as a tile with a sign and a name: the small one until somebody picks another
/// there, whatever it is on the computer.
pub fn tile_size(widget: &Stands, layout: &Value) -> TileSize {
    own_size(widget, layout).unwrap_or(TileSize::Small)
}

/// A widget's size on the phone: its own there once somebody picked one, else one smaller than on the computer (wide
/// is small, large is wide, small and tall stay) when it takes that.
pub fn phone_size(widget: &Stands, layout: &Value) -> TileSize {
    if let Some(own) = own_size(widget, layout) {
        return own;
    }
    let there =
        size_in(layout.get("cells").and_then(|cells| cells.get(&widget.key)?.get("size"))).unwrap_or(widget.size);
    let smaller = match there {
        TileSize::Wide => TileSize::Small,
        TileSize::Large => TileSize::Wide,
        same => same,
    };
    if widget.sizes.contains(&smaller) {
        smaller
    } else {
        there
    }
}

/// The order with `key` in the place of `onto`, the ones between shifting by one; `None`: to the end. Onto itself or a
/// widget that is not there, or a key that is not: as it was.
pub fn moved(order: &[String], key: &str, onto: Option<&str>) -> Vec<String> {
    let at = |key: &str| order.iter().position(|entry| entry == key);
    let to = match onto {
        Some(onto) => at(onto),
        None => order.len().checked_sub(1),
    };
    let (Some(from), Some(to)) = (at(key), to) else { return order.to_vec() };
    let mut order = order.to_vec();
    let moved = order.remove(from);
    order.insert(to, moved);
    order
}

/// A change from a phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Move { key: String, onto: Option<String> },
    Size { key: String, size: TileSize },
    Remove { key: String },
    Add { key: String },
}

/// The layout after a change. `keys`: the widgets on the desk now, in the desk's order. The computer's cells stay as they
/// were, but for a widget taken off.
pub fn changed(layout: Option<Value>, change: &Change, keys: &[String]) -> Value {
    let mut layout = layout
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({ "v": 1, "hidden": [], "added": [], "places": {}, "order": [] }));
    let old = old_desk(&layout);
    match change {
        Change::Move { key, onto } => {
            // The widgets of the order this person does not see keep their turn.
            let mut all = keys.to_vec();
            all.extend(own_order(&layout).unwrap_or_default().into_iter().filter(|key| !keys.contains(key)));
            let order = moved(&phone_order(&all, &layout), key, onto.as_deref());
            object(&mut layout, "phone").insert("order".into(), json!(order));
        }
        Change::Size { key, size } => {
            let phone = object(&mut layout, "phone");
            let sizes = phone.entry("sizes").or_insert_with(|| json!({}));
            if !sizes.is_object() {
                *sizes = json!({});
            }
            sizes[key.as_str()] = json!(size.as_str());
        }
        Change::Remove { key } => {
            layout = crate::talk::pinned::without_key(layout, key);
            array(&mut layout, "hidden").push(json!(key));
        }
        Change::Add { key } => layout = crate::talk::pinned::with_key(Some(layout), key),
    }
    // A desk of the new start set is marked once it is changed, else it would stand by the old one.
    if !old {
        layout["start"] = json!(2);
    }
    layout
}

fn object<'a>(layout: &'a mut Value, field: &str) -> &'a mut Map<String, Value> {
    if !layout[field].is_object() {
        layout[field] = json!({});
    }
    layout[field].as_object_mut().expect("an object just made")
}

fn array<'a>(layout: &'a mut Value, field: &str) -> &'a mut Vec<Value> {
    if !layout[field].is_array() {
        layout[field] = json!([]);
    }
    layout[field].as_array_mut().expect("an array just made")
}

/// Whether a card has a part to draw, as the panel asks it (panel/src/cards/parts.tsx, `drawable`): without one it says
/// «nothing yet», and a widget that hides while empty is not shown.
pub fn drawable(card: &Value) -> bool {
    let some = |part: &str| filled(card.get(part));
    let given = |part: &str| card.get(part).is_some_and(|value| !value.is_null() && value != &json!(false));
    let text = |value: Option<&Value>| value.and_then(Value::as_str).is_some_and(|text| !text.is_empty());
    let said = |part: &str| match card.get(part) {
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        value => text(value),
    };
    let points = |value: Option<&Value>| {
        value.and_then(Value::as_array).map_or(0, |points| points.iter().filter(|point| point.is_number()).count())
    };
    let inside = |part: &str, field: &str| card.get(part).and_then(|part| part.get(field)).cloned();
    let file = |part: &str| text(inside(part, "name").as_ref()) || text(inside(part, "address").as_ref());
    let set = |set: &Value| {
        let lines = set.get("lines").and_then(Value::as_array).into_iter().flatten().take(4);
        lines.into_iter().any(|line| points(line.get("points")) > 0)
    };
    let series = card.get("series").filter(|series| series.is_object()).is_some_and(|series| {
        let tabs = series.get("tabs").and_then(Value::as_array).filter(|tabs| tabs.iter().any(Value::is_object));
        match tabs {
            Some(tabs) => tabs.iter().filter(|tab| tab.is_object()).take(3).any(set),
            None => set(series),
        }
    });
    // Shares with no value above zero draw nothing, in a ring and in a bar alike.
    let shared = |part: &str| {
        inside(part, "parts").and_then(|parts| parts.as_array().cloned()).is_some_and(|parts| {
            parts.iter().any(|part| part.get("value").and_then(Value::as_f64).is_some_and(|value| value > 0.0))
        })
    };
    ["big", "cap"].iter().any(|part| said(part))
        || points(inside("line", "points").as_ref()) > 1
        || points(inside("bars", "points").as_ref()) > 0
        || series
        || shared("donut")
        || shared("shares")
        || ["tiles", "clocks", "rings", "rows", "feed", "items", "buttons"].iter().any(|part| some(part))
        || ["picture", "model3d"].iter().any(|part| file(part))
        || filled(inside("table", "head").as_ref())
        || text(inside("file", "address").as_ref())
        || ["progress", "input", "choice", "toggle"].iter().any(|part| given(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget(key: &str) -> Stands {
        Stands {
            key: key.into(),
            size: TileSize::Wide,
            sizes: TileSize::ALL.to_vec(),
            on: On::Personal,
            start: false,
            initial: false,
            hides_empty: false,
        }
    }

    fn keys(widgets: &[&str]) -> Vec<String> {
        widgets.iter().map(|key| key.to_string()).collect()
    }

    fn names<'a>(widgets: &'a [Stands], layout: &Value, project: bool) -> Vec<&'a str> {
        ordered(widgets, layout, project).into_iter().map(|widget| widget.key.as_str()).collect()
    }

    #[test]
    fn a_desk_shows_its_start_set_and_what_people_put_on_it() {
        let widgets = [
            Stands { start: true, initial: true, ..widget(HUB) },
            widget("package.p-1.card.main"),
            Stands { start: true, hides_empty: true, ..widget("core.recent") },
            Stands { initial: true, ..widget("core.mode") },
            Stands { on: On::Project, ..widget("core.project-team") },
        ];
        // Nobody changed it: the new start set, by its mark or without one.
        assert_eq!(names(&widgets, &json!({ "v": 1 }), false), [HUB, "core.recent"]);
        // Changed before the new set: the old one. Changed after: the new one.
        assert_eq!(names(&widgets, &json!({ "v": 1, "hidden": ["x"] }), false), [HUB, "core.mode"]);
        assert_eq!(names(&widgets, &json!({ "v": 1, "hidden": ["x"], "start": 2 }), false), [HUB, "core.recent"]);
        let own = json!({ "v": 1, "start": 2, "added": ["package.p-1.card.main"], "hidden": ["core.hub"] });
        // One that hides while empty stands after the rest, until somebody orders it.
        assert_eq!(names(&widgets, &own, false), ["package.p-1.card.main", "core.recent"]);
        let mut by_hand = own.clone();
        by_hand["order"] = json!(["core.recent"]);
        assert_eq!(names(&widgets, &by_hand, false), ["core.recent", "package.p-1.card.main"]);
        // A project's desk: its own cards and what was put there.
        let project = json!({ "v": 1, "added": ["package.p-1.card.main"] });
        assert_eq!(names(&widgets, &project, true), ["package.p-1.card.main", "core.project-team"]);
    }

    #[test]
    fn the_phone_has_its_own_order_and_sizes() {
        let cell = |col: u32, row: u32, size: &str| json!({ "col": col, "row": row, "size": size });
        let layout =
            json!({ "cells": { "b": cell(4, 0, "large"), "a": cell(0, 0, "wide"), "gone": cell(0, 9, "small") } });
        let on = keys(&["a", "new", "b", HUB]);
        assert_eq!(phone_order(&on, &layout), [HUB, "new", "a", "b"], "the computer's order, a new one first");
        let own = json!({ "cells": layout["cells"], "phone": { "order": ["b", HUB, "a", "b"] } });
        assert_eq!(phone_order(&on, &own), ["new", "b", HUB, "a"], "the phone's own, the hub where it was put");

        let sized = |key: &str, layout: &Value| phone_size(&widget(key), layout).as_str();
        assert_eq!((sized("a", &layout), sized("b", &layout), sized("new", &layout)), ("small", "wide", "small"));
        assert_eq!(sized("a", &json!({ "phone": { "sizes": { "a": "tall" } } })), "tall");
        let two = Stands { sizes: vec![TileSize::Wide, TileSize::Large], ..widget("a") };
        assert_eq!(phone_size(&two, &json!({ "phone": { "sizes": { "a": "small" } } })), TileSize::Wide);
    }

    /// The contract's own moves, written by the panel's functions (docs/plans, not in the public tree).
    #[test]
    fn a_move_does_what_the_contract_s_samples_say() {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plans/phone-cards/samples/desk-moves.json");
        let Ok(samples) = std::fs::read_to_string(samples) else { return };
        let samples: Vec<Value> = serde_json::from_str(&samples).unwrap();
        assert!(!samples.is_empty());
        for sample in samples {
            let order: Vec<String> = serde_json::from_value(sample["order"].clone()).unwrap();
            let then = moved(&order, sample["key"].as_str().unwrap(), sample["onto"].as_str());
            assert_eq!(json!(then), sample["then"], "{sample}");
        }
    }

    #[test]
    fn a_change_from_a_phone_leaves_the_computer_s_desk_as_it_was() {
        let on = keys(&[HUB, "a", "b"]);
        let cells = json!({ "a": { "col": 0, "row": 0, "size": "wide" }, "b": { "col": 4, "row": 0, "size": "wide" } });
        let desk = json!({ "v": 1, "start": 2, "hidden": [], "added": ["a", "b"], "places": {}, "order": [],
            "cells": cells, "phone": { "order": [HUB, "a", "unseen", "b"], "sizes": { "a": "tall" } } });
        let after = |change: Change| changed(Some(desk.clone()), &change, &on);

        let onto = Some(HUB.to_string());
        let moved = after(Change::Move { key: "b".into(), onto });
        assert_eq!(moved["phone"]["order"], json!(["b", HUB, "a", "unseen"]), "one this person does not see stays");
        assert_eq!(moved["cells"], cells);
        let sized = after(Change::Size { key: "b".into(), size: TileSize::Large });
        assert_eq!(sized["phone"]["sizes"], json!({ "a": "tall", "b": "large" }));
        assert_eq!(sized["cells"], cells);
        let removed = after(Change::Remove { key: "a".into() });
        assert_eq!(
            (&removed["hidden"], &removed["added"], &removed["cells"]["a"], &removed["phone"]["sizes"]),
            (&json!(["a"]), &json!(["b"]), &Value::Null, &json!({}))
        );
        let back = changed(Some(removed), &Change::Add { key: "a".into() }, &on);
        assert_eq!((&back["hidden"], &back["added"]), (&json!([]), &json!(["b", "a"])));

        // A desk nobody changed gets the mark of the new start set; one of the old set stays by it.
        let remove = Change::Remove { key: "core.recent".into() };
        assert_eq!(changed(None, &remove, &on)["start"], 2);
        assert_eq!(changed(Some(json!({ "v": 1, "added": ["a"] })), &remove, &on).get("start"), None);
    }

    #[test]
    fn a_card_with_nothing_to_draw_is_told_from_one_with_something() {
        for nothing in [
            json!({}),
            json!({ "empty": "Пока пусто" }),
            json!({ "rows": [], "big": "" }),
            json!({ "line": { "points": [1] } }),
            json!({ "donut": { "parts": [{ "label": "a", "value": 0 }] } }),
            json!({ "shares": { "parts": [{ "label": "a", "value": 0 }] }, "empty": "Пока пусто" }),
            json!({ "series": { "lines": [{ "name": "a", "points": [] }] } }),
            json!({ "picture": { "caption": "без файла" } }),
        ] {
            assert!(!drawable(&nothing), "{nothing}");
        }
        for something in [
            json!({ "cap": "Тихо" }),
            json!({ "line": { "points": [1, 2] } }),
            json!({ "bars": { "points": [1] } }),
            json!({ "series": { "tabs": [{ "name": "Неделя", "lines": [{ "name": "a", "points": [1] }] }] } }),
            json!({ "toggle": { "text": "Свет", "on": false, "tap": "switch" } }),
            json!({ "table": { "head": ["Имя"], "rows": [] } }),
            json!({ "shares": { "parts": [{ "label": "a", "value": 0 }, { "label": "b", "value": 2 }] } }),
            json!({ "picture": { "name": "a.png" } }),
        ] {
            assert!(drawable(&something), "{something}");
        }
    }
}
