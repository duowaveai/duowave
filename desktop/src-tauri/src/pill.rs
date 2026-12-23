//! The dictation pill (docs/plans/dictation.md, Д7): a small window at the top middle of the screen, under the menu bar
//! and the notch, while a dictation goes on and for a moment after it — «Слушаю…», the words as they come, «Думаю…»,
//! where the text went. Inside is the panel's page `#/dictation-pill`, which hears the gateway's dictation stream; the
//! gateway says when the pill shows and when it goes (src/dictation). Like the strip (strip.rs) it is over every window
//! and desktop and never takes the focus: a click on its stop button must leave the cursor in the field the text is
//! for.

use std::sync::Arc;

use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindowBuilder};

use crate::engine::Gateway;

pub(crate) const LABEL: &str = "dictation-pill";
/// The window's size in CSS px: the pill and a little room for its shadow.
const SIZE: (f64, f64) = (360.0, 64.0);
/// The gap between the menu bar (or the notch) and the pill.
const GAP: f64 = 6.0;

fn page(app: &AppHandle) -> Option<Url> {
    let port = app.state::<Arc<Gateway>>().status().port;
    Url::parse(&format!("http://127.0.0.1:{port}/panel/#/dictation-pill")).ok()
}

/// The pill's window, made hidden when there is none; its page follows the gateway's port.
fn window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let url = page(app)?;
    if let Some(open) = app.get_webview_window(LABEL) {
        if open.url().ok().as_ref() != Some(&url) {
            let _ = open.navigate(url);
        }
        return Some(open);
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("DuoWave")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        .accept_first_mouse(true)
        .resizable(false)
        .inner_size(SIZE.0, SIZE.1)
        .visible(false);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.focusable(false);
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            app.state::<Arc<Gateway>>()
                .note(&format!("the dictation pill did not open: {error}"));
            return None;
        }
    };
    if !crate::strip::never_activates(&window) {
        let _ = window.set_focusable(false);
    }
    crate::strip::above_the_menu_bar(&window);
    Some(window)
}

/// Makes the pill's page now, hidden: it is ready to show at the first press of the key.
pub fn prepare(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        window(&app);
    });
}

/// Shows the pill in its place, or hides it.
pub fn show(app: &AppHandle, show: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if !show {
            if let Some(window) = app.get_webview_window(LABEL) {
                let _ = window.hide();
            }
            return;
        }
        let Some(window) = window(&app) else { return };
        if !set_frame(&window) {
            let _ = window.set_size(LogicalSize::new(SIZE.0, SIZE.1));
            if let Some(monitor) = window.primary_monitor().ok().flatten() {
                let scale = monitor.scale_factor();
                let x = monitor.position().x + ((monitor.size().width as f64 - SIZE.0 * scale) / 2.0).round() as i32;
                let y = monitor.position().y + (GAP * 2.0 * scale).round() as i32;
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
        }
        crate::strip::front_without_focus(&window);
    });
}

/// Size and place in one step (macOS): the middle of the primary screen, just under its menu bar and notch — the top
/// of `visibleFrame`. Called on the main thread.
#[cfg(target_os = "macos")]
fn set_frame(window: &tauri::WebviewWindow) -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let Ok(ns_window) = window.ns_window() else {
        return false;
    };
    if ns_window.is_null() {
        return false;
    }
    // SAFETY: AppKit's own screen list and the pill's own NSWindow, alive while the Tauri window is; main thread.
    unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return false;
        }
        let screen: *mut AnyObject = msg_send![screens, firstObject];
        if screen.is_null() {
            return false;
        }
        let frame: NSRect = msg_send![&*screen, frame];
        let visible: NSRect = msg_send![&*screen, visibleFrame];
        let (width, height) = SIZE;
        let top = visible.origin.y + visible.size.height;
        let origin = NSPoint::new(
            (frame.origin.x + (frame.size.width - width) / 2.0).round(),
            top - GAP - height,
        );
        let rect = NSRect::new(origin, NSSize::new(width, height));
        let ns_window = &*(ns_window as *const AnyObject);
        let _: () = msg_send![ns_window, setFrame: rect, display: true];
    }
    true
}

#[cfg(not(target_os = "macos"))]
fn set_frame(_window: &tauri::WebviewWindow) -> bool {
    false
}
