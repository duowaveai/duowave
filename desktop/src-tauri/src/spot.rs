//! Where a widget on the computer's desktop stands (docs/plans/home-screen-widgets.md, «Screens», 20.12): on which
//! screen and how far from that screen's nearest corner, in points. A place in the screens' common pixels (as the
//! main window keeps, place.rs) moved with every change of the screens: an external screen unplugged, its widgets
//! went to the laptop and that place was written over the old one; screens of two sharpnesses put a window twice as
//! far; screens rearranged in the system's settings sent it elsewhere. A spot is kept for each screen the widget
//! stood on, and the newest of the screens there are wins.
//!
//! The geometry here is plain numbers, in the unit `set_position` takes on this system: points on macOS, where tao
//! turns a window's pixels by the scale of the screen the window is on now (so pixels of two sharpnesses do not add
//! up), and pixels elsewhere, where every screen's pixels share one space.

use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, Monitor, PhysicalPosition, WebviewWindow};

/// The least of a widget's height that stays on its screen, in points.
const SHOWN: f64 = 40.0;

/// A screen's room for windows (its work area: no menu bar, no Dock or taskbar), in the system's unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// The screen's model as the system names it (macOS: «Monitor #41003»): the same screen plugged in again has it, at
    /// any resolution, so a widget by its right edge stays by it when the person picks «More space».
    pub key: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// The system's units in one point on this screen: 1 on macOS, the screen's scale elsewhere.
    pub unit: f64,
}

/// A window's rectangle in the system's unit: left, top, right, bottom.
pub type Rect = (f64, f64, f64, f64);

/// A widget's place on one screen, from the corner of the screen's room nearest the widget, in points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// From the right edge (else the left one) to the widget's right (left) edge.
    pub right: bool,
    /// From the bottom edge (else the top one) to the widget's top edge: a widget whose height follows its content
    /// keeps its top where it was.
    pub bottom: bool,
    pub dx: f64,
    pub dy: f64,
    /// The window's width; its height is the widget's own.
    pub width: f64,
    /// The screen's top-left among the others, in points: two screens of one model are told apart by it.
    #[serde(default)]
    pub screen_at: (f64, f64),
    /// When the person left it there, in milliseconds since 1970: the newest of the screens there are wins.
    #[serde(default)]
    pub seq: u64,
}

impl Screen {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }

    fn at(&self) -> (f64, f64) {
        (self.left / self.unit, self.top / self.unit)
    }
}

/// The spot of a window at `rect` on `screen`.
pub fn spot_of(screen: &Screen, rect: Rect, seq: u64) -> Spot {
    let (left, top, right, bottom) = rect;
    let to_right = (left + right) / 2.0 > screen.left + screen.width / 2.0;
    let to_bottom = (top + bottom) / 2.0 > screen.top + screen.height / 2.0;
    let dx = if to_right {
        screen.right() - right
    } else {
        left - screen.left
    };
    let dy = if to_bottom {
        screen.bottom() - top
    } else {
        top - screen.top
    };
    Spot {
        right: to_right,
        bottom: to_bottom,
        dx: dx / screen.unit,
        dy: dy / screen.unit,
        width: (right - left) / screen.unit,
        screen_at: screen.at(),
        seq,
    }
}

/// The window's top-left for `spot` on `screen`: the whole width on the screen when it fits, the top inside, at least
/// [`SHOWN`] of the height showing.
pub fn top_left(screen: &Screen, spot: &Spot) -> (f64, f64) {
    let width = spot.width * screen.unit;
    let x = if spot.right {
        screen.right() - spot.dx * screen.unit - width
    } else {
        screen.left + spot.dx * screen.unit
    };
    let y = if spot.bottom {
        screen.bottom() - spot.dy * screen.unit
    } else {
        screen.top + spot.dy * screen.unit
    };
    let x = x.clamp(screen.left, (screen.right() - width).max(screen.left));
    let y = y.clamp(screen.top, (screen.bottom() - SHOWN * screen.unit).max(screen.top));
    (x, y)
}

/// The spot to stand at among a widget's `spots` (by screen key) on the `screens` there are: the newest. Two screens
/// of one key: the one nearest where the spot's screen stood.
pub fn pick<'a>(spots: impl IntoIterator<Item = (&'a String, &'a Spot)>, screens: &[Screen]) -> Option<(usize, Spot)> {
    let (key, spot) = spots
        .into_iter()
        .filter(|(key, _)| screens.iter().any(|screen| &screen.key == *key))
        .max_by_key(|(_, spot)| spot.seq)?;
    let distance = |screen: &Screen| {
        let (x, y) = screen.at();
        (x - spot.screen_at.0).powi(2) + (y - spot.screen_at.1).powi(2)
    };
    let index = screens
        .iter()
        .enumerate()
        .filter(|(_, screen)| &screen.key == key)
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))?
        .0;
    Some((index, *spot))
}

/// The screen a window at `rect` is on: the one holding its middle, else the one it overlaps most.
pub fn screen_of(screens: &[Screen], rect: Rect) -> Option<usize> {
    let (left, top, right, bottom) = rect;
    let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
    if let Some(index) = screens
        .iter()
        .position(|screen| x >= screen.left && x < screen.right() && y >= screen.top && y < screen.bottom())
    {
        return Some(index);
    }
    let shared = |screen: &Screen| {
        let width = (right.min(screen.right()) - left.max(screen.left)).max(0.0);
        let height = (bottom.min(screen.bottom()) - top.max(screen.top)).max(0.0);
        width * height
    };
    screens
        .iter()
        .enumerate()
        .filter(|(_, screen)| shared(screen) > 0.0)
        .max_by(|(_, a), (_, b)| shared(a).total_cmp(&shared(b)))
        .map(|(index, _)| index)
}

pub fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

// ─── The system's unit ──────────────────────────────────────────────────────────────────────────

/// macOS: tao gives a screen's pixels as its points times its own scale, and a window's as its points times the scale
/// of the screen it is on now, so only points share one space.
const POINTS: bool = cfg!(target_os = "macos");

pub fn screens(monitors: &[Monitor]) -> Vec<Screen> {
    monitors
        .iter()
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let area = monitor.work_area();
            let to_unit = if POINTS { 1.0 / scale } else { 1.0 };
            Screen {
                key: monitor.name().cloned().unwrap_or_else(|| "screen".into()),
                left: area.position.x as f64 * to_unit,
                top: area.position.y as f64 * to_unit,
                width: area.size.width as f64 * to_unit,
                height: area.size.height as f64 * to_unit,
                unit: if POINTS { 1.0 } else { scale },
            }
        })
        .collect()
}

/// The screens as one line, to see when they change.
pub fn sign(screens: &[Screen]) -> String {
    screens
        .iter()
        .map(|screen| {
            format!(
                "{}@{},{},{},{}",
                screen.key, screen.left, screen.top, screen.width, screen.height
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub fn rect_of(window: &WebviewWindow) -> Option<Rect> {
    let at = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let to_unit = if POINTS { 1.0 / window.scale_factor().ok()? } else { 1.0 };
    let (left, top) = (at.x as f64 * to_unit, at.y as f64 * to_unit);
    Some((
        left,
        top,
        left + size.width as f64 * to_unit,
        top + size.height as f64 * to_unit,
    ))
}

pub fn put(window: &WebviewWindow, (x, y): (f64, f64)) {
    let _ = if POINTS {
        window.set_position(LogicalPosition::new(x, y))
    } else {
        window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
    };
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn screen(key: &str, left: f64, top: f64, width: f64, height: f64, unit: f64) -> Screen {
        Screen {
            key: key.into(),
            left,
            top,
            width,
            height,
            unit,
        }
    }

    #[test]
    fn a_spot_comes_back_where_it_was() {
        let dell = screen("Dell 2560x1440", 1512.0, 25.0, 2560.0, 1415.0, 1.0);
        let rect = (3700.0, 89.0, 4040.0, 237.0);
        let spot = spot_of(&dell, rect, 1);
        assert!(spot.right && !spot.bottom, "the nearest corner is the top right");
        assert_eq!((spot.dx, spot.dy, spot.width), (32.0, 64.0, 340.0));
        assert_eq!(top_left(&dell, &spot), (3700.0, 89.0));
    }

    #[test]
    fn the_corner_holds_when_the_screen_changes_size() {
        let wide = screen("Built-in 1512x982", 0.0, 25.0, 1512.0, 957.0, 1.0);
        let spot = spot_of(&wide, (1148.0, 600.0, 1488.0, 760.0), 1);
        assert!(spot.right && spot.bottom);
        let narrow = screen("Built-in 1512x982", 0.0, 25.0, 1280.0, 775.0, 1.0);
        assert_eq!(
            top_left(&narrow, &spot),
            (916.0, 418.0),
            "24 points from the right, the top 382 above the bottom"
        );
    }

    #[test]
    fn pixels_of_a_sharper_screen_count_as_points() {
        // Windows or Linux: a 2× screen's room in pixels.
        let sharp = screen("Built-in 1512x982", 0.0, 50.0, 3024.0, 1914.0, 2.0);
        let spot = spot_of(&sharp, (48.0, 178.0, 728.0, 478.0), 1);
        assert_eq!((spot.dx, spot.dy, spot.width), (24.0, 64.0, 340.0));
        let plain = screen("Built-in 1512x982", 0.0, 25.0, 1512.0, 957.0, 1.0);
        assert_eq!(top_left(&plain, &spot), (24.0, 89.0));
    }

    #[test]
    fn a_spot_stays_on_its_screen() {
        let small = screen("Small 800x600", 0.0, 0.0, 800.0, 600.0, 1.0);
        let far = Spot {
            right: false,
            bottom: false,
            dx: 2000.0,
            dy: 2000.0,
            width: 340.0,
            screen_at: (0.0, 0.0),
            seq: 1,
        };
        assert_eq!(top_left(&small, &far), (460.0, 560.0));
    }

    #[test]
    fn the_newest_spot_of_the_screens_there_are_wins() {
        let laptop = screen("Built-in 1512x982", 0.0, 25.0, 1512.0, 957.0, 1.0);
        let dell = screen("Dell 2560x1440", 1512.0, 25.0, 2560.0, 1415.0, 1.0);
        let mut spots = HashMap::new();
        spots.insert(laptop.key.clone(), spot_of(&laptop, (24.0, 89.0, 364.0, 237.0), 1));
        spots.insert(dell.key.clone(), spot_of(&dell, (3700.0, 89.0, 4040.0, 237.0), 2));
        assert_eq!(
            pick(&spots, &[laptop.clone(), dell.clone()]).map(|(at, _)| at),
            Some(1),
            "the Dell's is newer"
        );
        assert_eq!(
            pick(&spots, std::slice::from_ref(&laptop)).map(|(at, _)| at),
            Some(0),
            "the Dell unplugged: the laptop's"
        );
        assert_eq!(pick(&spots, &[]), None);
        let other = screen("LG 1920x1080", 0.0, 0.0, 1920.0, 1055.0, 1.0);
        assert_eq!(pick(&spots, &[other]), None, "a screen it never stood on has no spot");
    }

    #[test]
    fn two_screens_of_one_model_go_by_where_they_stand() {
        let left = screen("Dell 2560x1440", -2560.0, 0.0, 2560.0, 1415.0, 1.0);
        let right = screen("Dell 2560x1440", 1512.0, 0.0, 2560.0, 1415.0, 1.0);
        let mut spots = HashMap::new();
        spots.insert(right.key.clone(), spot_of(&right, (1600.0, 89.0, 1940.0, 237.0), 1));
        assert_eq!(pick(&spots, &[left, right]).map(|(at, _)| at), Some(1));
    }

    #[test]
    fn a_window_belongs_to_the_screen_of_its_middle() {
        let laptop = screen("Built-in 1512x982", 0.0, 25.0, 1512.0, 957.0, 1.0);
        let dell = screen("Dell 2560x1440", 1512.0, 25.0, 2560.0, 1415.0, 1.0);
        let screens = [laptop, dell];
        assert_eq!(screen_of(&screens, (1400.0, 100.0, 1740.0, 250.0)), Some(1));
        assert_eq!(screen_of(&screens, (100.0, 100.0, 440.0, 250.0)), Some(0));
        assert_eq!(
            screen_of(&screens, (100.0, -400.0, 440.0, 100.0)),
            Some(0),
            "half off the top: the one it overlaps"
        );
        assert_eq!(screen_of(&screens, (-900.0, 100.0, -500.0, 250.0)), None);
    }

    #[test]
    fn a_spot_reads_back() {
        let spot = Spot {
            right: true,
            bottom: false,
            dx: 24.0,
            dy: 64.0,
            width: 340.0,
            screen_at: (1512.0, 25.0),
            seq: 7,
        };
        let text = serde_json::to_string(&spot).unwrap();
        assert_eq!(serde_json::from_str::<Spot>(&text).unwrap(), spot);
    }
}
