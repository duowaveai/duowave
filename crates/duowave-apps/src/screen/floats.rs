//! Desk widgets «на экране» (the 16.11 trial, brought back 20.12: docs/plans/floating-windows.md,
//! docs/plans/home-screen-widgets.md, variant А): a desk widget the person took off the desk onto this computer's screen.
//! The DuoWave app opens a window of its own for it: no frame, see-through around the card. It stands on the desktop
//! under the windows («На рабочий стол (под окнами)», the first choice) or over every window («Поверх окон»), and its
//! place can be pinned so that it does not move by accident («Закрепить»).
//!
//! The gateway keeps only the list; the app follows it as it follows the screen's windows, keeps it in its own settings
//! and gives it back at the next start (`restore`): the screen belongs to the computer, not to a person or a home. A
//! widget of a home whose centre is elsewhere (a station, a server: the panel's `?via=`) keeps that `via`, so its window
//! reads the widget through the same pass as the main window.
//!
//! A widget keeps its desk size on the screen (docs/plans/desk-widgets.md, «Desks and apps that already exist»): its
//! window is the box of one of the grid's four sizes (`Float::window_points`).

use std::sync::atomic::Ordering;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;

use crate::course::{self, kinds, Event, How};
use crate::plugins::manifest::TileSize;

use super::{locked, Screen};

/// No more widgets on the screen at once: each is a window of its own, and a window costs memory.
pub const MOST_FLOATS: usize = 6;

/// Where a widget's window stands. A new one stands on the desktop under the windows, as the system's own widgets (the
/// owner, 20.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// Over every window, on every desktop («Поверх окон»).
    Top,
    /// On the desktop under every window, as the system's own widgets («На рабочий стол (под окнами)»).
    #[default]
    Desktop,
}

/// A widget's system menu asked by its «···» or a right click: its window and the words of the menu, in the language of
/// the panel that asked. The words are the gateway's keyed texts, so the language packs bring them in every language;
/// the DuoWave app itself knows only Russian and English.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuAsked {
    pub id: String,
    pub words: MenuWords,
}

/// «На рабочий стол (под окнами)», «Поверх окон», «Закрепить», «Открыть в DuoWave», «Убрать с рабочего стола».
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuWords {
    pub on_desktop: String,
    pub over_windows: String,
    pub lock: String,
    pub open: String,
    pub off: String,
}

impl Layer {
    pub fn parse(word: &str) -> Option<Layer> {
        match word {
            "top" => Some(Layer::Top),
            "desktop" => Some(Layer::Desktop),
            _ => None,
        }
    }
}

/// A widget on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Float {
    /// Its window's number, for the app: `float-<id>`.
    #[serde(default)]
    pub id: String,
    /// The desk widget's key, as the panel names it (`plugin:widget`).
    pub widget: String,
    #[serde(default)]
    pub title: String,
    /// The home's centre the panel read the widget through (`?via=`): a station's key or `link:<id>`; none for this
    /// computer's own home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(default)]
    pub layer: Layer,
    /// «Закрепить место»: the window is not dragged and not resized; its buttons still work.
    #[serde(default)]
    pub locked: bool,
    /// The widget's size on the desk when it was put on the screen; none for one put there before the grid's sizes,
    /// or by a panel that did not say. A word this gateway does not know reads as none.
    #[serde(default, deserialize_with = "size_or_none", skip_serializing_if = "Option::is_none")]
    pub size: Option<TileSize>,
}

impl Float {
    /// The box of its window, width and height in points: the box of its size on a computer's desk, small 168 × 168,
    /// wide 352 × 168 (as wide as large, as high as small), tall 168 × 352 (as wide as small, as high as large), large
    /// 352 × 352. None without a size: the app keeps the box it gives an old widget.
    pub fn window_points(&self) -> Option<(u32, u32)> {
        self.size.map(TileSize::points)
    }
}

/// A saved size read as kindly as the rest of a saved widget: a word of a newer gateway, or no word, is none.
fn size_or_none<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<TileSize>, D::Error> {
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value.as_ref().and_then(Value::as_str).and_then(TileSize::parse))
}

/// What `set` changes; what is none stays.
#[derive(Debug, Clone, Copy, Default)]
pub struct FloatChange {
    pub layer: Option<Layer>,
    pub locked: Option<bool>,
}

fn clean_via(via: Option<&str>) -> Option<String> {
    via.map(str::trim)
        .filter(|via| !via.is_empty() && via.len() <= 200 && !via.chars().any(char::is_control))
        .map(str::to_string)
}

impl Screen {
    pub fn floats(&self) -> Vec<Float> {
        locked(&self.floats).clone()
    }

    /// The list as it changes, for the DuoWave app.
    pub fn subscribe_floats(&self) -> watch::Receiver<Vec<Float>> {
        self.float_changes.subscribe()
    }

    fn floats_told(&self) {
        self.float_changes.send_replace(self.floats());
        self.announce("floats");
    }

    /// The app's list from its settings, at the gateway's start: each gets a new window number; a broken entry, a twin
    /// and those past the most are dropped.
    pub fn restore_floats(&self, saved: Vec<Float>) {
        {
            let mut floats = locked(&self.floats);
            floats.clear();
            for float in saved {
                let widget = float.widget.trim().to_string();
                if widget.is_empty() || widget.len() > 200 || floats.len() >= MOST_FLOATS {
                    continue;
                }
                let via = clean_via(float.via.as_deref());
                if floats.iter().any(|there| there.widget == widget && there.via == via) {
                    continue;
                }
                floats.push(Float {
                    id: self.next.fetch_add(1, Ordering::SeqCst).to_string(),
                    title: super::title_of(&float.title),
                    widget,
                    via,
                    layer: float.layer,
                    locked: float.locked,
                    size: float.size,
                });
            }
        }
        self.floats_told();
    }

    /// A widget onto the screen, on the desktop under the windows, in its desk size; one already there stays where it
    /// is and takes a new size when the panel gives one.
    pub fn pin(&self, widget: &str, title: &str, via: Option<&str>, size: Option<TileSize>) -> Result<Float, String> {
        if !self.available() {
            return Err(crate::tr!(placement::no_screen_here));
        }
        let widget = widget.trim();
        if widget.is_empty() || widget.len() > 200 {
            return Err(crate::tr!(placement::which_widget));
        }
        let via = clean_via(via);
        let pinned = {
            let mut floats = locked(&self.floats);
            if let Some(there) = floats.iter_mut().find(|float| float.widget == widget && float.via == via) {
                if size.is_none() || there.size == size {
                    return Ok(there.clone());
                }
                there.size = size;
                there.clone()
            } else {
                if floats.len() >= MOST_FLOATS {
                    return Err(crate::tr!(placement::screen_full_of_widgets, most = MOST_FLOATS));
                }
                let float = Float {
                    id: self.next.fetch_add(1, Ordering::SeqCst).to_string(),
                    widget: widget.to_string(),
                    title: super::title_of(title),
                    via,
                    layer: Layer::Desktop,
                    locked: false,
                    size,
                };
                floats.push(float.clone());
                float
            }
        };
        self.floats_told();
        Ok(pinned)
    }

    /// «Поверх окон» / «На рабочий стол (под окнами)» and «Закрепить», by the window's number.
    pub fn set_float(&self, id: &str, change: FloatChange) -> Result<Float, String> {
        let changed = {
            let mut floats = locked(&self.floats);
            let Some(float) = floats.iter_mut().find(|float| float.id == id.trim()) else {
                return Err(crate::tr!(placement::no_such_widget_on_screen));
            };
            if let Some(layer) = change.layer {
                float.layer = layer;
            }
            if let Some(on) = change.locked {
                float.locked = on;
            }
            float.clone()
        };
        self.floats_told();
        Ok(changed)
    }

    /// A widget on the screen opens a place of the panel («Играть» opens the game's window): the app shows its main
    /// window there. Only the panel's own places, `#/<section>/…`.
    pub fn go(&self, place: &str) -> Result<(), String> {
        let place = place.trim();
        if !place.starts_with("#/") || place.len() > 400 || place.chars().any(char::is_control) {
            return Err(crate::tr!(placement::no_such_place_in_panel));
        }
        self.float_go.send_modify(|(seq, at)| {
            *seq += 1;
            *at = place.to_string();
        });
        Ok(())
    }

    /// What a person did with a widget on the screen, to the one event log (rule 4): `desk.change` with desk `screen`;
    /// `what` is `screen` (put on it), `off_screen` (back onto the desk only), `layer` or `lock`.
    pub fn note(&self, who: String, what: &str, float: &Float) {
        let event = Event::new(course::current().unwrap_or_default(), kinds::DESK_CHANGE, who, How::Said)
            .text(float.title.clone())
            .data(json!({
                "desk": "screen",
                "what": what,
                "widget": float.widget,
                "via": float.via,
                "layer": float.layer,
                "locked": float.locked,
                "size": float.size,
            }));
        self.write(event);
    }

    /// The places asked, for the DuoWave app: a number that grows and the place.
    pub fn subscribe_go(&self) -> watch::Receiver<(u64, String)> {
        self.float_go.subscribe()
    }

    /// A widget's «···» or a right click on it: the DuoWave app shows the system's menu at that window: «На рабочий
    /// стол (под окнами)», «Поверх окон», «Закрепить», «Открыть в DuoWave», «Убрать с рабочего стола». The menu is the
    /// system's, so it is never cut by the widget's small window.
    pub fn ask_menu(&self, id: &str) -> Result<(), String> {
        let id = id.trim();
        if !self.floats().iter().any(|float| float.id == id) {
            return Err(crate::tr!(placement::no_such_widget_on_screen));
        }
        // The words now, in the language of the panel that asked: the app shows them as they are.
        let words = MenuWords {
            on_desktop: crate::tr!(placement::float_menu_on_desktop),
            over_windows: crate::tr!(placement::float_menu_over_windows),
            lock: crate::tr!(placement::float_menu_lock),
            open: crate::tr!(placement::float_menu_open),
            off: crate::tr!(placement::float_menu_off),
        };
        self.float_menu.send_modify(|(seq, asked)| {
            *seq += 1;
            *asked = MenuAsked { id: id.to_string(), words };
        });
        Ok(())
    }

    /// The menus asked, for the DuoWave app: a number that grows and the window's number.
    pub fn subscribe_menu(&self) -> watch::Receiver<(u64, MenuAsked)> {
        self.float_menu.subscribe()
    }

    /// The widget itself is gone from this computer's own home (an agent's card was deleted): its window goes too, there
    /// is nothing left for it to show. The same key of another home stays.
    pub fn forget(&self, widget: &str) -> Vec<Float> {
        let own = self.floats().into_iter().find(|float| float.widget == widget && float.via.is_none());
        own.map(|float| self.unpin(&float.id)).unwrap_or_default()
    }

    /// Back onto the desk only: by its window's number or by the widget's key.
    pub fn unpin(&self, target: &str) -> Vec<Float> {
        let target = target.trim();
        let gone: Vec<Float> = {
            let mut floats = locked(&self.floats);
            let gone = floats.iter().filter(|float| float.id == target || float.widget == target).cloned().collect();
            floats.retain(|float| float.id != target && float.widget != target);
            gone
        };
        if !gone.is_empty() {
            self.floats_told();
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> std::sync::Arc<Screen> {
        let screen = Screen::new(None);
        screen.set_available(true);
        screen
    }

    #[test]
    fn a_widget_goes_on_the_screen_once_and_comes_back_by_number_or_key() {
        let screen = screen();
        let clock = screen.pin("core:clock", "Часы", None, None).unwrap();
        assert_eq!(screen.pin("core:clock", "Часы", None, None).unwrap(), clock, "pinned twice: the same window");
        assert_eq!(clock.layer, Layer::Desktop, "a new widget stands on the desktop under the windows");
        let weather = screen.pin("weather:now", "Погода", Some("link:hub"), None).unwrap();
        assert_eq!(weather.via.as_deref(), Some("link:hub"));
        let other_home = screen.pin("core:clock", "Часы", Some("st-1"), None).unwrap();
        assert_ne!(other_home.id, clock.id, "the same widget of another home is a window of its own");
        assert_eq!(screen.floats().len(), 3);
        assert_eq!(screen.unpin(&clock.id).len(), 1);
        assert_eq!(screen.unpin("weather:now"), [weather]);
        assert_eq!(screen.floats(), [other_home]);
        assert!(screen.unpin("nothing").is_empty());
    }

    #[test]
    fn a_widget_gone_from_its_home_leaves_the_screen_and_the_same_key_of_another_home_stays() {
        let screen = screen();
        let own = screen.pin("pinned.pc-1", "Цитаты", None, None).unwrap();
        let other = screen.pin("pinned.pc-1", "Цитаты", Some("link:hub"), None).unwrap();
        assert_eq!(screen.forget("pinned.pc-1"), [own]);
        assert_eq!(screen.floats(), [other]);
        assert!(screen.forget("pinned.pc-1").is_empty());
    }

    #[test]
    fn no_screen_no_widget_and_no_more_than_most() {
        assert!(Screen::new(None).pin("core:clock", "Часы", None, None).is_err());
        let screen = screen();
        for at in 0..MOST_FLOATS {
            screen.pin(&format!("w:{at}"), "w", None, None).unwrap();
        }
        assert!(screen.pin("w:more", "w", None, None).is_err());
        assert!(screen.pin(" ", "w", None, None).is_err());
    }

    #[test]
    fn a_widget_goes_to_the_desktop_and_is_pinned_in_place() {
        let screen = screen();
        let clock = screen.pin("core:clock", "Часы", None, None).unwrap();
        let down = screen.set_float(&clock.id, FloatChange { layer: Some(Layer::Desktop), locked: None }).unwrap();
        assert_eq!((down.layer, down.locked), (Layer::Desktop, false));
        let pinned = screen.set_float(&clock.id, FloatChange { layer: None, locked: Some(true) }).unwrap();
        assert_eq!((pinned.layer, pinned.locked), (Layer::Desktop, true), "the layer stays when only the pin changes");
        assert!(screen.set_float("nothing", FloatChange::default()).is_err());
    }

    #[test]
    fn the_saved_list_comes_back_cleaned() {
        let screen = screen();
        let saved = |widget: &str, via: Option<&str>| Float {
            id: "old".into(),
            widget: widget.into(),
            title: "Часы".into(),
            via: via.map(str::to_string),
            layer: Layer::Desktop,
            locked: true,
            size: Some(TileSize::Wide),
        };
        let mut list =
            vec![saved("core:clock", None), saved("core:clock", None), saved(" ", None), saved("w:1", Some("st"))];
        for at in 0..MOST_FLOATS {
            list.push(saved(&format!("more:{at}"), None));
        }
        let heard = screen.subscribe_floats();
        screen.restore_floats(list);
        let floats = screen.floats();
        assert_eq!(floats.len(), MOST_FLOATS, "no more than the most");
        assert_eq!(floats[0].widget, "core:clock");
        assert_eq!(floats[1].via.as_deref(), Some("st"), "a twin and an empty key are dropped");
        assert!(floats.iter().all(|float| float.id != "old" && float.layer == Layer::Desktop && float.locked));
        assert!(floats.iter().all(|float| float.size == Some(TileSize::Wide)), "each keeps its size");
        assert!(heard.has_changed().unwrap(), "the app hears the restored list");
    }

    #[test]
    fn a_widget_opens_only_the_panels_own_places() {
        let screen = screen();
        let mut asked = screen.subscribe_go();
        screen.go("#/apps/neon-snake").unwrap();
        assert!(asked.has_changed().unwrap());
        assert_eq!(asked.borrow_and_update().1, "#/apps/neon-snake");
        assert!(screen.go("https://example.com").is_err());
        assert!(screen.go("#/x\nalert(1)").is_err());
    }

    #[test]
    fn what_the_person_did_goes_to_the_one_log() {
        let screen = screen();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        {
            let seen = seen.clone();
            screen.set_course(std::sync::Arc::new(move |event| seen.lock().unwrap().push(event)));
        }
        let clock = screen.pin("core:clock", "Часы", Some("link:hub"), None).unwrap();
        screen.note("person-1".into(), "screen", &clock);
        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].kind.as_str(), events[0].who.as_str()), (kinds::DESK_CHANGE, "person-1"));
        let data = events[0].data.clone().unwrap();
        assert_eq!((data["desk"].as_str(), data["what"].as_str()), (Some("screen"), Some("screen")));
        assert_eq!((data["widget"].as_str(), data["via"].as_str()), (Some("core:clock"), Some("link:hub")));
    }

    #[test]
    fn a_menu_is_asked_only_for_a_widget_on_the_screen() {
        let screen = screen();
        let clock = screen.pin("core.clock", "Часы", None, None).unwrap();
        let mut asked = screen.subscribe_menu();
        screen.ask_menu(&clock.id).unwrap();
        assert!(asked.has_changed().unwrap());
        let menu = asked.borrow_and_update().1.clone();
        assert_eq!(menu.id, clock.id);
        assert_eq!(menu.words.lock, "Закрепить", "the words come with the request, in its language");
        assert!(screen.ask_menu("nothing").is_err());
        assert!(!asked.has_changed().unwrap());
    }

    /// docs/plans/desk-widgets.md: a widget on the screen keeps its desk size, its window the size's box; a pin of one
    /// already there takes a new size, and a saved size a newer gateway wrote reads as none.
    #[test]
    fn a_widget_keeps_its_desk_size_on_the_screen() {
        let screen = screen();
        let old = screen.pin("core:clock", "Часы", None, None).unwrap();
        assert_eq!((old.size, old.window_points()), (None, None), "no size said: the app's own box");
        let wide = screen.pin("weather:now", "Погода", None, Some(TileSize::Wide)).unwrap();
        assert_eq!(wide.window_points(), Some((352, 168)), "as wide as large, as high as small");
        let mut heard = screen.subscribe_floats();
        let tall = screen.pin("weather:now", "Погода", None, Some(TileSize::Tall)).unwrap();
        assert_eq!((tall.id.as_str(), tall.window_points()), (wide.id.as_str(), Some((168, 352))));
        assert!(heard.has_changed().unwrap(), "the app hears the new size");
        heard.mark_unchanged();
        assert_eq!(screen.pin("weather:now", "Погода", None, None).unwrap().size, Some(TileSize::Tall));
        assert!(!heard.has_changed().unwrap(), "no size said: it stays as it is");
        let saved: Vec<Float> = serde_json::from_value(serde_json::json!([
            { "widget": "a:1", "size": "large" }, { "widget": "a:2", "size": "giant" }, { "widget": "a:3" }
        ]))
        .unwrap();
        let sizes: Vec<Option<TileSize>> = saved.iter().map(|float| float.size).collect();
        assert_eq!(sizes, [Some(TileSize::Large), None, None]);
        assert_eq!(serde_json::to_value(&saved[0]).unwrap()["size"], "large");
        assert!(serde_json::to_value(&saved[2]).unwrap().get("size").is_none());
    }

    #[test]
    fn the_app_hears_the_list() {
        let screen = screen();
        let mut heard = screen.subscribe_floats();
        screen.pin("core:clock", "Часы", None, None).unwrap();
        assert!(heard.has_changed().unwrap());
        assert_eq!(heard.borrow_and_update()[0].widget, "core:clock");
    }
}
