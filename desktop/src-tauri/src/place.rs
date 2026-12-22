//! The window's size and place (the owner, 13.11.2026; the size 14.12.2026). The first start opens it 1160 × 730
//! points inside, in the middle of the room the screen gives windows, and no more than 90 % of that room with its title,
//! so a small screen keeps a margin round it; after that it opens
//! where it was left: moved or resized, it is written down a second later, in `window.json` beside the app's
//! settings. A place on a screen that is gone opens as at the first start. Only the app does this: in a browser the
//! panel is a page, and its size is the browser's.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

/// The inner size the first start gives the window, in points.
const FIRST: (f64, f64) = (1160.0, 730.0);
/// The most of the room windows get that the first start takes, each way, the title included.
const ROOM: f64 = 0.9;
/// The window's title above its inner size, in points: about macOS's 28 and Windows' 32.
const TITLE: f64 = 32.0;
/// How much of a saved window must stay on some screen, in points, for it to open there.
const VISIBLE: f64 = 120.0;
/// Moves and resizes come many a second while a person drags: written once they stop for this long.
const SETTLE: Duration = Duration::from_secs(1);

/// Where the window stood: its top-left corner in the screens' pixels, its inner size in points.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub maximized: bool,
}

fn file(window: &WebviewWindow) -> Option<PathBuf> {
    window
        .app_handle()
        .path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("window.json"))
}

fn read(path: &Path) -> Option<Place> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// A screen that shows enough of the window at `place` for a person to take it by its title.
pub fn shows(monitors: &[Monitor], place: &Place) -> bool {
    monitors.iter().any(|monitor| {
        let scale = monitor.scale_factor();
        let (left, top) = (monitor.position().x as f64, monitor.position().y as f64);
        let (right, bottom) = (left + monitor.size().width as f64, top + monitor.size().height as f64);
        let (x, y) = (place.x as f64, place.y as f64);
        let (width, visible) = (place.width * scale, VISIBLE * scale);
        x + width >= left + visible && x <= right - visible && y >= top - 1.0 && y <= bottom - visible
    })
}

/// The first start's place on `monitor`: [`FIRST`] in the middle of the room windows get there, the whole window
/// with its title no more than [`ROOM`] of it each way.
pub fn first(monitor: &Monitor) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let (room_width, room_height) = (area.size.width as f64 * ROOM, area.size.height as f64 * ROOM);
    let width = (FIRST.0 * scale).min(room_width).round() as u32;
    let title = TITLE * scale;
    let height = (FIRST.1 * scale).min(room_height - title).max(0.0).round() as u32;
    let x = area.position.x + ((area.size.width.saturating_sub(width)) / 2) as i32;
    let outer = height + title.round() as u32;
    let y = area.position.y + ((area.size.height.saturating_sub(outer)) / 2) as i32;
    (PhysicalPosition::new(x, y), PhysicalSize::new(width, height))
}

/// Puts the hidden window where it was left, or where the first start puts it.
pub fn restore(window: &WebviewWindow) {
    let monitors = window.available_monitors().unwrap_or_default();
    if let Some(place) = file(window)
        .and_then(|path| read(&path))
        .filter(|place| shows(&monitors, place))
    {
        let _ = window.set_size(LogicalSize::new(place.width, place.height));
        let _ = window.set_position(PhysicalPosition::new(place.x, place.y));
        if place.maximized {
            let _ = window.maximize();
        }
        return;
    }
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    match monitor {
        Some(monitor) => {
            let (position, size) = first(&monitor);
            let _ = window.set_size(size);
            let _ = window.set_position(position);
        }
        None => {
            let _ = window.center();
        }
    }
}

pub fn now(window: &WebviewWindow) -> Option<Place> {
    // Minimized or full screen, it is not where it was left: the place before stays.
    if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
        return None;
    }
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?.to_logical::<f64>(scale);
    Some(Place {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized().unwrap_or(false),
    })
}

/// Writes the window's place down a second after it stops moving or changing size.
pub fn keep(window: &WebviewWindow) {
    let Some(path) = file(window) else { return };
    let moves = Arc::new(AtomicU64::new(0));
    let watched = window.clone();
    window.on_window_event(move |event| {
        if !matches!(event, tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)) {
            return;
        }
        let this = moves.fetch_add(1, Ordering::SeqCst) + 1;
        let (moves, window, path) = (moves.clone(), watched.clone(), path.clone());
        std::thread::spawn(move || {
            std::thread::sleep(SETTLE);
            if moves.load(Ordering::SeqCst) != this || !window.is_visible().unwrap_or(false) {
                return;
            }
            let Some(place) = now(&window) else { return };
            if read(&path) == Some(place) {
                return;
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(text) = serde_json::to_string(&place) {
                let _ = std::fs::write(&path, text);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: i32, y: i32, width: f64, height: f64) -> Place {
        Place {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn a_saved_place_reads_back() {
        let dir = std::env::temp_dir().join(format!("duowave-place-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("window.json");
        let saved = Place {
            x: -1200,
            y: 40,
            width: 1210.5,
            height: 860.0,
            maximized: true,
        };
        std::fs::write(&path, serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(read(&path), Some(saved));
        std::fs::write(&path, "{\"x\":1,\"y\":2,\"width\":3,\"height\":4}").unwrap();
        assert_eq!(read(&path), Some(place(1, 2, 3.0, 4.0)), "maximized is optional");
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(read(&path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn with_no_screens_no_place_shows() {
        assert!(!shows(&[], &place(0, 0, 800.0, 600.0)));
    }
}
