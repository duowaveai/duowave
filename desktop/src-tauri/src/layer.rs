//! The layer over the screen while «Управление экраном» acts (docs/plans/touch-ux.md, «B», items 2 and 7): one window
//! of the app with the panel's page `#/screen-layer`. Most of the time a dot of the work's state just above and right
//! of the pointer's tip (16.12, the owner: the step's words were cut off there and stand in the pill; then the mark was
//! in the way too: «точечка — нормально»), every click going through it. A question stands in the pill only. «Покажи»'s marks and a try's
//! planned presses cover the main screen for their seconds, every click going through. The border (border.rs) stays the
//! frame of the whole screen; this is what the eye is on. Neither shows in Dexter's frames: DuoWave's own windows are
//! left out of them (touch/session.rs, `hidden_app_pid`).
//!
//! ScreenWave (21.12, docs/plans/screenwave-look.md, decisions 3 and 4): the dot became a ring around the pointer's tip
//! that flashes on every press Dexter makes (hands.rs tells `flash`), none on a pause; «Покажи»'s labels are white cards
//! with × by their circles. The window takes the mouse over its cards only, so the × closes one and every other click
//! goes through, and not while Dexter's `act` plays (`dexter_acts`): its moves reach the program under them.
//!
//! On Windows the ring and DuoWave's other windows are left out of every capture while a work acts (`out_of_frames`).
//! X11 leaves nothing out, and a ring over the target would be in Dexter's way: there is none there, and «Покажи»'s
//! marks show only where something composes the windows. Wayland lets no program place its windows: no layer there.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use duowave::computer::touch::port::Layer;
use tauri::webview::PageLoadEvent;
#[cfg(target_os = "macos")]
use tauri::LogicalPosition;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::engine::Gateway;

/// Not «screen-…»: those are the windows of what the gateway shows (screen.rs), and screen.rs closes each it did not open.
/// It closed this one too, and the app went with it (`never_activates`).
pub(crate) const LABEL: &str = "touch-layer";
/// The badge in points: the ring around the pointer's tip with room for its flash.
const BADGE: (f64, f64) = (56.0, 56.0);
/// Where the badge sits from the pointer's tip: its middle on it.
const BESIDE: (f64, f64) = (-28.0, -28.0);
/// A card of «Покажи» from its mark's point, and its size, in points: as screen-layer.css draws it (`.layer-card`).
const CARD_FROM: (f64, f64) = (26.0, -16.0);
const CARD: (f64, f64) = (248.0, 56.0);
/// How often the badge follows the pointer.
const FOLLOW_EVERY: Duration = Duration::from_millis(30);

/// What the layer shows now; None — nothing.
static NOW: Mutex<Option<Layer>> = Mutex::new(None);
static FOLLOWING: AtomicBool = AtomicBool::new(false);
/// The page loaded again: it is told again.
static LOADED: AtomicBool = AtomicBool::new(false);
/// Dexter's `act` plays: the cards take no mouse.
static DEXTER: AtomicBool = AtomicBool::new(false);
/// The cards the person closed with ×, by their place among the marks; cleared when the marks change.
static CLOSED: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
/// The cards' boxes now, in points of the main screen: where the window takes the mouse.
static CARDS: Mutex<Vec<(f64, f64, f64, f64)>> = Mutex::new(Vec::new());
/// Whether the window takes the mouse now.
static TAKING: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();
/// The main screen, as it was when the layer was told last.
static MAIN: Mutex<Main> = Mutex::new(Main {
    at: PhysicalPosition::new(0, 0),
    size: PhysicalSize::new(1440, 900),
    scale: 1.0,
});

/// A screen: where it stands on the desktop and its size, in pixels, and the pixels in a point.
#[derive(Clone, Copy)]
struct Main {
    at: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

impl Main {
    /// Its size in points.
    fn points(&self) -> (f64, f64) {
        (
            f64::from(self.size.width) / self.scale,
            f64::from(self.size.height) / self.scale,
        )
    }

    /// A place of the desktop in points from this screen's corner, as the page counts. macOS counts its desktop so by
    /// itself, the others in pixels.
    fn place_of(&self, x: f64, y: f64) -> (f64, f64) {
        if cfg!(target_os = "macos") {
            return (x, y);
        }
        (
            (x - f64::from(self.at.x)) / self.scale,
            (y - f64::from(self.at.y)) / self.scale,
        )
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// No work is there to show: from any thread, not waited for.
pub fn put_away(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || show(&handle, None));
}

/// The layer as the work wants it. On the main thread.
pub fn show(app: &AppHandle, layer: Option<Layer>) {
    let _ = APP.set(app.clone());
    if let Some(monitor) = app.primary_monitor().ok().flatten() {
        *locked(&MAIN) = Main {
            at: *monitor.position(),
            size: *monitor.size(),
            scale: monitor.scale_factor(),
        };
    }
    let layer = layer.filter(shows);
    let before = std::mem::replace(&mut *locked(&NOW), layer.clone());
    if before.map(|before| before.marks) != layer.as_ref().map(|layer| layer.marks.clone()) {
        *locked(&CLOSED) = None;
    }
    cards_now();
    let Some(layer) = layer else {
        TAKING.store(false, Ordering::SeqCst);
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.hide();
        }
        return;
    };
    let Some(window) = window(app) else { return };
    tell(&window, &layer);
    if layer.marks.is_empty() {
        let _ = window.set_size(LogicalSize::new(BADGE.0, BADGE.1));
        let _ = window.set_ignore_cursor_events(true);
        TAKING.store(false, Ordering::SeqCst);
        // It lies on what Dexter aims at: one that stays in its frames is not drawn.
        #[cfg(target_os = "windows")]
        if !hide_from_capture(&window, true) {
            let _ = window.hide();
            return;
        }
    } else {
        // «Покажи»'s marks and a try's: the whole main screen, every click going through but over its cards.
        cover(&window);
    }
    follow(app);
    crate::strip::front_without_focus(&window);
}

/// Whether this desktop can show it. The ring lies on what Dexter aims at, so it needs its frames to leave it out; the
/// marks lie over the whole screen, so they need a see-through window.
#[cfg(target_os = "macos")]
fn shows(_layer: &Layer) -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
fn shows(layer: &Layer) -> bool {
    if layer.marks.is_empty() {
        duowave_screen::can_hide_from_capture()
    } else {
        duowave_screen::see_through()
    }
}

/// The window over the whole main screen.
#[cfg(target_os = "macos")]
fn cover(window: &WebviewWindow) {
    let (width, height) = locked(&MAIN).points();
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_position(LogicalPosition::new(0.0, 0.0));
}

/// Its place first: on the way to a screen with other points the window would change its size.
#[cfg(not(target_os = "macos"))]
fn cover(window: &WebviewWindow) {
    let main = *locked(&MAIN);
    let _ = window.set_position(main.at);
    let _ = window.set_size(main.size);
}

/// The badge at the pointer, its place as `pointer` gives it.
#[cfg(target_os = "macos")]
fn go_with(window: &WebviewWindow, (x, y): (f64, f64)) {
    let _ = window.set_position(LogicalPosition::new(x + BESIDE.0, y + BESIDE.1));
}

#[cfg(not(target_os = "macos"))]
fn go_with(window: &WebviewWindow, (x, y): (f64, f64)) {
    // Each screen has pixels of its own in a point: those of the one the badge is on.
    let scale = window.scale_factor().unwrap_or(1.0);
    let _ = window.set_position(PhysicalPosition::new(x + BESIDE.0 * scale, y + BESIDE.1 * scale));
}

/// While a work acts, DuoWave's windows are in no capture of the screen, as a Mac leaves them out of Dexter's frames;
/// after it they are in them again. A Windows without this shows them.
#[cfg(target_os = "windows")]
pub fn out_of_frames(app: &AppHandle, out: bool) {
    if !duowave_screen::can_hide_from_capture() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        for window in handle.webview_windows().values() {
            hide_from_capture(window, out);
        }
    });
}

/// Not tao's own call: an older Windows refuses that one to a window that lets the mouse through, and tao does not say so.
#[cfg(target_os = "windows")]
fn hide_from_capture(window: &WebviewWindow, hide: bool) -> bool {
    window
        .hwnd()
        .is_ok_and(|handle| duowave_screen::own_windows::hide_from_capture(handle.0 as isize, hide))
}

/// Dexter's `act` plays now, or is over.
pub fn dexter_acts(acts: bool) {
    DEXTER.store(acts, Ordering::SeqCst);
}

/// Dexter's `act` plays now: the island's «Стоп» and «Покажи»'s cards let its presses through to the program under them.
pub fn dexter_acting() -> bool {
    DEXTER.load(Ordering::SeqCst)
}

/// A press Dexter made went through: the ring flashes. From any thread.
pub fn flash() {
    let Some(app) = APP.get() else { return };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.eval("window.dispatchEvent(new Event('duowave-layer-flash'));");
        }
    });
}

/// Whether a place of the desktop, as this system counts it, is on a card that takes the mouse now.
pub fn takes_mouse_at(x: f64, y: f64) -> bool {
    !dexter_acting() && on_card(x, y)
}

fn on_card(x: f64, y: f64) -> bool {
    let (x, y) = locked(&MAIN).place_of(x, y);
    locked(&CARDS)
        .iter()
        .any(|(left, top, width, height)| x >= *left && x < left + width && y >= *top && y < top + height)
}

/// The cards' boxes from the marks up now: a placed mark with words has one, unless the person closed it.
fn cards_now() {
    let size = locked(&MAIN).points();
    let closed = locked(&CLOSED).clone().unwrap_or_default();
    let boxes = locked(&NOW)
        .as_ref()
        .map_or_else(Vec::new, |layer| card_boxes(&layer.marks, size, &closed));
    *locked(&CARDS) = boxes;
}

/// The cards' boxes in points: by each placed mark with words, kept on the screen.
fn card_boxes(
    marks: &[duowave::computer::touch::port::Mark],
    (width, height): (f64, f64),
    closed: &HashSet<usize>,
) -> Vec<(f64, f64, f64, f64)> {
    marks
        .iter()
        .enumerate()
        .filter(|(index, mark)| !closed.contains(index) && !mark.label.is_empty())
        .filter_map(|(_, mark)| mark.at)
        .map(|(x, y)| {
            let left = (x * width + CARD_FROM.0).clamp(0.0, (width - CARD.0).max(0.0));
            let top = (y * height + CARD_FROM.1).clamp(0.0, (height - CARD.1).max(0.0));
            (left, top, CARD.0, CARD.1)
        })
        .collect()
}

/// The page says which cards the person closed and where its cards stand as drawn: its title,
/// `closed:0,2|cards:300,120,180,40;…` (left, top, width, height in points). A short card takes the mouse over its own
/// box only, not over the widest one's; before the page has told, the boxes are reckoned from the marks.
fn told_by_page(title: &str) {
    let mut parts = title.split('|');
    let Some(list) = parts.next().and_then(|first| first.strip_prefix("closed:")) else {
        return;
    };
    let closed: HashSet<usize> = list.split(',').filter_map(|one| one.trim().parse().ok()).collect();
    *locked(&CLOSED) = Some(closed);
    match parts.find_map(|part| part.strip_prefix("cards:")) {
        Some(drawn) => *locked(&CARDS) = boxes_of(drawn),
        None => cards_now(),
    }
}

/// The boxes the page drew: `left,top,width,height` each, `;` between them.
fn boxes_of(list: &str) -> Vec<(f64, f64, f64, f64)> {
    list.split(';')
        .filter_map(|one| {
            let numbers: Vec<f64> = one.split(',').filter_map(|value| value.trim().parse().ok()).collect();
            match numbers[..] {
                [left, top, width, height] if width > 0.0 && height > 0.0 => Some((left, top, width, height)),
                _ => None,
            }
        })
        .collect()
}

fn tell(window: &WebviewWindow, layer: &Layer) {
    let marks: Vec<serde_json::Value> = layer
        .marks
        .iter()
        .map(|mark| {
            serde_json::json!({
                "kind": mark.kind,
                "x": mark.at.map(|at| at.0),
                "y": mark.at.map(|at| at.1),
                "w": mark.span.map(|span| span.0),
                "h": mark.span.map(|span| span.1),
                "label": mark.label,
            })
        })
        .collect();
    let told = serde_json::json!({ "tone": layer.tone, "word": layer.word, "marks": marks }).to_string();
    let _ = window.eval(format!(
        "window.__duowaveLayer={told};window.dispatchEvent(new Event('duowave-layer'));"
    ));
}

/// The pointer's place on the desktop, as this system counts it: in points on a Mac, in pixels elsewhere.
fn pointer(app: &AppHandle) -> Option<(f64, f64)> {
    let at = app.cursor_position().ok()?;
    if !cfg!(target_os = "macos") {
        return Some((at.x, at.y));
    }
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |monitor| monitor.scale_factor());
    Some((at.x / scale, at.y / scale))
}

/// While the layer is up: the badge goes with the pointer, and over a card the window takes the mouse.
fn follow(app: &AppHandle) {
    if FOLLOWING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(FOLLOW_EVERY);
            let Some(badge) = locked(&NOW).as_ref().map(|layer| layer.marks.is_empty()) else {
                break;
            };
            let Some((x, y)) = pointer(&app) else { continue };
            let handle = app.clone();
            if badge {
                let _ = app.run_on_main_thread(move || {
                    if let Some(window) = handle.get_webview_window(LABEL) {
                        go_with(&window, (x, y));
                    }
                });
                continue;
            }
            let take = takes_mouse_at(x, y);
            if TAKING.swap(take, Ordering::SeqCst) != take {
                let _ = app.run_on_main_thread(move || {
                    if let Some(window) = handle.get_webview_window(LABEL) {
                        let _ = window.set_ignore_cursor_events(!take);
                    }
                });
            }
        }
        TAKING.store(false, Ordering::SeqCst);
        FOLLOWING.store(false, Ordering::SeqCst);
    });
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(open) = app.get_webview_window(LABEL) {
        if LOADED.swap(false, Ordering::SeqCst) {
            if let Some(layer) = locked(&NOW).clone() {
                tell(&open, &layer);
            }
        }
        return Some(open);
    }
    let port = app.state::<Arc<Gateway>>().status().port;
    let url = Url::parse(&format!("http://127.0.0.1:{port}/panel/#/screen-layer")).ok()?;
    let handle = app.clone();
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("DuoWave")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        // The first click on the question is the answer: the window never becomes the key one (`never_activates`).
        .accept_first_mouse(true)
        .resizable(false)
        .inner_size(BADGE.0, BADGE.1)
        .visible(false)
        .on_document_title_changed(|_, title| told_by_page(&title))
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                if let (Some(window), Some(layer)) = (handle.get_webview_window(LABEL), locked(&NOW).clone()) {
                    tell(&window, &layer);
                } else {
                    LOADED.store(true, Ordering::SeqCst);
                }
            }
        });
    #[cfg(not(target_os = "macos"))]
    let builder = builder.focusable(false);
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            app.state::<Arc<Gateway>>()
                .note(&format!("the screen layer did not open: {error}"));
            return None;
        }
    };
    if !crate::strip::never_activates(&window) {
        let _ = window.set_focusable(false);
    }
    crate::strip::above_the_menu_bar(&window);
    Some(window)
}

#[cfg(test)]
mod tests {
    use super::*;
    use duowave::computer::touch::port::Mark;

    fn mark(at: Option<(f64, f64)>, label: &str) -> Mark {
        Mark {
            kind: "circle".into(),
            at,
            span: None,
            label: label.into(),
        }
    }

    #[test]
    fn a_place_of_the_desktop_is_counted_from_the_main_screens_corner() {
        let main = Main {
            at: PhysicalPosition::new(1920, -100),
            size: PhysicalSize::new(3000, 2000),
            scale: 2.0,
        };
        assert_eq!(main.points(), (1500.0, 1000.0));
        let (x, y) = main.place_of(2020.0, 100.0);
        // macOS counts its desktop in points, from this very corner.
        let wanted = if cfg!(target_os = "macos") {
            (2020.0, 100.0)
        } else {
            (50.0, 100.0)
        };
        assert_eq!((x, y), wanted);
    }

    #[test]
    fn the_page_tells_the_boxes_it_drew() {
        assert_eq!(
            boxes_of("300,120,180,40;10,20,248,56"),
            vec![(300.0, 120.0, 180.0, 40.0), (10.0, 20.0, 248.0, 56.0)]
        );
        assert!(boxes_of("").is_empty(), "no cards drawn");
        assert_eq!(
            boxes_of("1,2,3;4,5,0,6;7,8,9,10"),
            vec![(7.0, 8.0, 9.0, 10.0)],
            "broken and empty boxes are left out"
        );
    }

    #[test]
    fn a_card_stands_by_each_placed_mark_with_words_and_a_closed_one_is_gone() {
        let marks = [
            mark(Some((0.5, 0.5)), "Сетка здесь"),
            mark(Some((0.1, 0.1)), ""),
            mark(None, "В строке"),
            mark(Some((0.99, 0.99)), "У края"),
        ];
        let boxes = card_boxes(&marks, (1000.0, 800.0), &HashSet::new());
        assert_eq!(boxes.len(), 2, "no card for a mark without words or without a place");
        assert_eq!(boxes[0], (526.0, 384.0, CARD.0, CARD.1));
        assert_eq!(boxes[1].0, 1000.0 - CARD.0, "a card at the edge stays on the screen");
        let closed: HashSet<usize> = [0].into();
        assert_eq!(card_boxes(&marks, (1000.0, 800.0), &closed).len(), 1);
    }
}
