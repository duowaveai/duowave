//! The layer over the screen while «Управление экраном» acts (docs/plans/touch-ux.md, «B», items 2 and 7): one window
//! of the app with the panel's page `#/screen-layer`. Most of the time a dot of the work's state just above and right
//! of the pointer's tip (16.12, the owner: the step's words were cut off there and stand in the pill; then the mark was
//! in the way too: «точечка — нормально»), every click going through it. A question stands in the pill only. «Покажи»'s marks and a try's
//! planned presses cover the main screen for their seconds, every click going through. The border (border.rs) stays the
//! frame of the whole screen; this is what the eye is on. Neither shows in Dexter's frames: DuoWave's own windows are
//! left out of them (touch/session.rs, `hidden_app_pid`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duowave::computer::touch::port::Layer;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::engine::Gateway;

const LABEL: &str = "screen-layer";
/// The badge in points: the dot with room for its ring.
const BADGE: (f64, f64) = (18.0, 18.0);
/// Where the badge sits from the pointer's tip.
const BESIDE: (f64, f64) = (6.0, -16.0);
/// How often the badge follows the pointer.
const FOLLOW_EVERY: Duration = Duration::from_millis(30);

/// What the layer shows now; None — nothing.
static NOW: Mutex<Option<Layer>> = Mutex::new(None);
static FOLLOWING: AtomicBool = AtomicBool::new(false);
/// The page loaded again: it is told again.
static LOADED: AtomicBool = AtomicBool::new(false);

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The layer as the work wants it. On the main thread.
pub fn show(app: &AppHandle, layer: Option<Layer>) {
    *locked(&NOW) = layer.clone();
    let Some(layer) = layer else {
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
        follow(app);
    } else {
        // «Покажи»'s marks and a try's: the whole main screen, every click going through.
        let (width, height) = screen(app).unwrap_or((1440.0, 900.0));
        let _ = window.set_size(LogicalSize::new(width, height));
        let _ = window.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = window.set_ignore_cursor_events(true);
    }
    crate::strip::front_without_focus(&window);
}

fn tell(window: &tauri::WebviewWindow, layer: &Layer) {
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

/// The main screen in points.
fn screen(app: &AppHandle) -> Option<(f64, f64)> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
    Some((size.width, size.height))
}

/// The pointer in points of the main screen.
fn pointer(app: &AppHandle) -> Option<(f64, f64)> {
    let at = app.cursor_position().ok()?;
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |monitor| monitor.scale_factor());
    Some((at.x / scale, at.y / scale))
}

/// The badge goes with the pointer while it is a badge.
fn follow(app: &AppHandle) {
    if FOLLOWING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(FOLLOW_EVERY);
            let badge = locked(&NOW).as_ref().is_some_and(|layer| layer.marks.is_empty());
            if !badge {
                break;
            }
            let Some((x, y)) = pointer(&app) else { continue };
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(window) = handle.get_webview_window(LABEL) {
                    let _ = window.set_position(LogicalPosition::new(x + BESIDE.0, y + BESIDE.1));
                }
            });
        }
        FOLLOWING.store(false, Ordering::SeqCst);
    });
}

fn window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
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
