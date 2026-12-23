//! The strip over the windows (docs/plans/voice-pill.md; docs/plans/audio-interface-3.md, «К8»): the voice pill as an
//! island at the top of the screen. On a Mac with a notch it grows out of the notch; without one it hangs from the top
//! edge, in the middle. A window of its own: no frame, see-through, over every window and on every desktop, above the
//! menu bar, never taking the focus — the person types on where they are.
//!
//! Inside is the panel's page `#/voice-strip?notch=…&top=…`. The page decides what the pill shows and for how long
//! (the ear's talk, its problems, works' questions and results) and tells the gateway its pill's box
//! (`POST /api/v1/talk/voice/strip` → `channel::strip::bus()`). This window follows it: sized to the pill and always
//! there — when nothing goes on, the pill is a thin line at the top of the screen (28.11, the owner: «чтоб она там
//! висела всегда, в любом случае»; before, the island went away with the talk, and with DuoWave's window minimized
//! nothing showed it was there). The page's tap asks for DuoWave's window. Switched off in «Настройки» → «Голос и
//! слух» («Остров вверху экрана», decision 6; on the page itself since 05.12, the owner did not find it inside «Голос
//! компьютера»). It needs no ear of its own: works' questions and results come over the windows of a computer that
//! has none.
//!
//! What the page cannot know, this window tells it (`window.__duowaveStrip`, the event `duowave-strip`): whether
//! DuoWave's own window is in front — the page keeps to its line then, as that window shows the pill above its dock —
//! whether the mouse is over the strip, and the menu bar's height. WebKit tells a window that never takes the focus
//! neither that the mouse left nor, mostly, that it came: the page's own hover stuck, and an answer once touched stayed
//! for ever (28.11).
//!
//! 01.12, after drip (github.com/jrnxf/drip, the owner: the island lagged on a press and sometimes flickered): the
//! window has ONE size, as large as the island gets, and is never resized while the island moves; the page springs the
//! island inside it. The window takes the mouse only while it is over the island's box, as the page tells it, and
//! lets it through to the windows under it everywhere else. Before, every change of the island went page → gateway →
//! `setFrame`, the island waited for that, and WebKit drew the new size a frame late. And it is a panel that never
//! activates DuoWave: a click on the island no longer takes the keyboard from the program the person types in.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duowave::channel::strip::{bus, Fit};
use duowave::settings::definitions::{TalkVoice, TALK_VOICE};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, Shortcut};

use crate::engine::Gateway;

pub(crate) const LABEL: &str = "voice-strip";
/// DuoWave's own window (main.rs `WINDOW`): while it is in front, the strip is not needed.
const MAIN: &str = "main";
/// The window's one size (CSS px): the largest box the page may ask for (`Fit::MAX`), never wider than the screen.
const STRIP: (f64, f64) = Fit::MAX;
/// How often the strip looks whether DuoWave's own window came to the front or went away.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How often it looks where the mouse is: the capsule grows under the mouse at once (28.11, the owner, after
/// Vorssaint: «наводишь, он чуть-чуть больше становится, потом нажимаешь, он открывается»), and the window must take
/// the mouse before the click that follows it.
const MOUSE_EVERY: Duration = Duration::from_millis(30);

/// The primary screen's top in points: the notch's width and height (zeros without one) and the menu bar's height
/// (zero while it hides). The page lays the pill out by them: the line floats just under the notch, or in the middle
/// of the menu bar on a screen without one (28.11, the owner: on a Mac with a notch the line merged into it and could
/// not be seen).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Notch {
    width: f64,
    height: f64,
    bar: f64,
}

fn page(port: u16, notch: Notch) -> Option<Url> {
    Url::parse(&format!(
        "http://127.0.0.1:{port}/panel/#/voice-strip?notch={}&top={}&bar={}",
        notch.width.round(),
        notch.height.round(),
        notch.bar.round()
    ))
    .ok()
}

/// The primary screen's notch — `safeAreaInsets.top` and the room between `auxiliaryTopLeftArea` and
/// `auxiliaryTopRightArea` (macOS 12 and newer) — and its menu bar: what `frame` has above `visibleFrame`. Called on
/// the main thread.
#[cfg(target_os = "macos")]
fn notch() -> Notch {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, sel};
    use objc2_foundation::{NSEdgeInsets, NSRect};

    // SAFETY: AppKit's own screen list, read on the main thread; every selector is asked about before it is sent.
    unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return Notch::default();
        }
        let screen: *mut AnyObject = msg_send![screens, firstObject];
        if screen.is_null() {
            return Notch::default();
        }
        let screen = &*screen;
        let frame: NSRect = msg_send![screen, frame];
        let visible: NSRect = msg_send![screen, visibleFrame];
        let bar = (frame.origin.y + frame.size.height) - (visible.origin.y + visible.size.height);
        let found = Notch {
            bar: if bar.is_finite() { bar.clamp(0.0, 80.0) } else { 0.0 },
            ..Notch::default()
        };
        let knows: bool = msg_send![screen, respondsToSelector: sel!(auxiliaryTopLeftArea)];
        if !knows {
            return found;
        }
        let insets: NSEdgeInsets = msg_send![screen, safeAreaInsets];
        if insets.top <= 0.0 {
            return found;
        }
        let left: NSRect = msg_send![screen, auxiliaryTopLeftArea];
        let right: NSRect = msg_send![screen, auxiliaryTopRightArea];
        let width = frame.size.width - left.size.width - right.size.width;
        if width <= 0.0 || width >= frame.size.width {
            return found;
        }
        Notch {
            width,
            height: insets.top,
            ..found
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn notch() -> Notch {
    Notch::default()
}

/// What this window tells its page (see the top).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Told {
    front: bool,
    over: bool,
    /// The menu bar's height in points (0 while it hides, as over a full-screen program).
    bar: u32,
}

/// The menu bar's height as last read on the main thread.
static BAR: AtomicU32 = AtomicU32::new(0);

/// The page (re)loaded: it is told again, it knows nothing yet.
static RETELL: AtomicBool = AtomicBool::new(false);

fn tell(app: &AppHandle, told: Told) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.eval(format!(
            "window.__duowaveStrip={{front:{},over:{},bar:{}}};window.dispatchEvent(new Event('duowave-strip'));",
            told.front, told.over, told.bar
        ));
    }
}

/// The primary screen as the window was placed on it: a lid opened or closed, a display plugged in or out change it,
/// and the strip goes back to the top of the new one (28.11, the owner: after the lid it stayed where macOS put it
/// until DuoWave was opened again).
type Screen = (i32, i32, u32, u32, u32);

fn primary_screen(app: &AppHandle) -> Option<Screen> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let (at, size) = (monitor.position(), monitor.size());
    Some((
        at.x,
        at.y,
        size.width,
        size.height,
        (monitor.scale_factor() * 100.0).round() as u32,
    ))
}

/// Escape folds the open island, and so does a click in another program (28.11, the owner). Escape is registered only
/// while the island is open: the rest of the time it goes to the program in front, as always.
pub(crate) fn escape_key() -> Shortcut {
    Shortcut::new(None, Code::Escape)
}

/// The key the global-shortcut plugin hands over is this strip's Escape (hotkey.rs routes it here).
pub fn is_escape(shortcut: &Shortcut) -> bool {
    shortcut.id() == escape_key().id()
}

/// Escape went down while the island was open: the page folds it as its × would.
pub fn escape(app: &AppHandle) {
    fold(app);
}

fn fold(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.eval("window.dispatchEvent(new Event('duowave-strip-close'));");
    }
}

/// What «Управление экраном» does now, for the island (16.12, the owner: «статус в pill … какой шаг из скольких»): the
/// step's words, its state for the dot, how far it is; None — no work on the screen. The page keeps it in
/// `window.__duowaveTouch` and hears `duowave-touch`.
pub fn touch_status(app: &AppHandle, layer: Option<&duowave::computer::touch::port::Layer>) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let told = layer.map_or(serde_json::Value::Null, |layer| {
        serde_json::json!({
            "tone": layer.tone,
            "line": layer.word,
            "command": layer.command,
            "work": layer.work,
            // How far it is (the owner's choice of 21.12): its plan's entries done and all of them, and the acts
            // left at its limit's edge.
            "done": layer.count.plan.map(|plan| plan.0),
            "of": layer.count.plan.map(|plan| plan.1),
            "left": layer.count.left,
            // Held, its grey edge gone: the island folds into the pill until the mouse points at it (fix 29).
            "folded": layer.folded,
        })
    });
    let _ = window.eval(format!(
        "window.__duowaveTouch={told};window.dispatchEvent(new Event('duowave-touch'));"
    ));
}

/// A work began to act: the island folds without stopping anything (`duowave-strip-fold`).
fn fold_quietly(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.eval("window.dispatchEvent(new Event('duowave-strip-fold'));");
    }
}

fn hold_escape(app: &AppHandle, on: bool) {
    // Shared with dictation (hotkey.rs): registered while either holds it.
    crate::hotkey::hold_escape(app, crate::hotkey::STRIP, on);
}

/// A mouse button went down in another program since the loop last looked. The strip's own clicks are the app's and
/// never come here.
static CLICKED: AtomicBool = AtomicBool::new(false);

/// macOS: a global monitor of mouse downs, which needs no permission (key events would). Called once, on the main
/// thread; it lives as long as the app.
#[cfg(target_os = "macos")]
fn watch_clicks() {
    use block2::RcBlock;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use std::ptr::NonNull;

    // NSEventMaskLeftMouseDown | NSEventMaskRightMouseDown | NSEventMaskOtherMouseDown.
    const DOWNS: u64 = (1 << 1) | (1 << 3) | (1 << 25);
    let handler = RcBlock::new(|_event: NonNull<AnyObject>| CLICKED.store(true, Ordering::SeqCst));
    // SAFETY: NSEvent's class method, on the main thread; the block is copied by AppKit and kept with the monitor.
    unsafe {
        let _monitor: *mut AnyObject =
            msg_send![class!(NSEvent), addGlobalMonitorForEventsMatchingMask: DOWNS, handler: &*handler];
    }
}

#[cfg(not(target_os = "macos"))]
fn watch_clicks() {}

/// Where the island's box stands on the desktop, in physical pixels: in the middle of the screen's top edge, as the
/// page draws it in the window `place` puts there, worked out without asking the window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

fn rect_of(screen: Screen, fit: Fit) -> Rect {
    let (x, y, width, _, scale) = screen;
    let scale = f64::from(scale) / 100.0;
    let (w, h) = (fit.width.max(1.0) * scale, fit.height.max(1.0) * scale);
    Rect {
        left: f64::from(x) + ((f64::from(width) - w) / 2.0).round(),
        top: f64::from(y),
        width: w,
        height: h,
    }
}

/// The mouse is over the island's box (its see-through margin too: the pill's shadow).
/// The island's «Стоп» while a work acts: the right end of its box, as wide as the page draws it (voice-strip.tsx,
/// `STOP_ROOM`).
const STOP_ROOM: f64 = 120.0;

fn stop_of(rect: Rect, screen: Option<Screen>) -> Rect {
    let scale = screen.map_or(1.0, |screen| f64::from(screen.4) / 100.0);
    let width = (STOP_ROOM * scale).min(rect.width);
    Rect {
        left: rect.left + rect.width - width,
        width,
        ..rect
    }
}

/// Where the island takes the mouse now, as this system counts its desktop — in points on a Mac, in pixels elsewhere —
/// (left, top, width, height); None — nowhere.
static TAKES: Mutex<Option<(f64, f64, f64, f64)>> = Mutex::new(None);

fn takes() -> std::sync::MutexGuard<'static, Option<(f64, f64, f64, f64)>> {
    TAKES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn on_desktop(rect: Rect, screen: Screen) -> (f64, f64, f64, f64) {
    let scale = if cfg!(target_os = "macos") {
        (f64::from(screen.4) / 100.0).max(0.1)
    } else {
        1.0
    };
    (
        rect.left / scale,
        rect.top / scale,
        rect.width / scale,
        rect.height / scale,
    )
}

/// Whether a place of the desktop, as this system counts it, is where the island takes the mouse now.
pub fn takes_mouse_at(x: f64, y: f64) -> bool {
    takes().is_some_and(|(left, top, width, height)| x >= left && x < left + width && y >= top && y < top + height)
}

fn mouse_over(app: &AppHandle, rect: Rect) -> bool {
    let Ok(cursor) = app.cursor_position() else {
        return false;
    };
    cursor.x >= rect.left
        && cursor.x < rect.left + rect.width
        && cursor.y >= rect.top
        && cursor.y < rect.top + rect.height
}

/// What the strip's window was last sent to: a new port or another notch (another main screen) sends it again. The
/// menu bar's height is not in it: it changes with a full-screen program, and the page hears it (`Told::bar`) instead
/// of loading again, which flashed the window empty. The window's own address is not compared either: the page may
/// change its hash, and that must not reload it.
type Sent = (u16, i64, i64);
static SENT: Mutex<Option<Sent>> = Mutex::new(None);

fn sent() -> std::sync::MutexGuard<'static, Option<Sent>> {
    SENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The strip's window, made once per gateway and kept hidden until the page tells its pill's box: no frame,
/// see-through, over the others, on every desktop, not in the Dock's list, never the key window. A new gateway's
/// port: the same window goes to its page.
fn window(app: &AppHandle, port: u16) -> Option<tauri::WebviewWindow> {
    let notch = notch();
    BAR.store(notch.bar.round() as u32, Ordering::SeqCst);
    let url = page(port, notch)?;
    let key = (port, notch.width.round() as i64, notch.height.round() as i64);
    if let Some(open) = app.get_webview_window(LABEL) {
        if *sent() != Some(key) && open.navigate(url).is_ok() {
            *sent() = Some(key);
        }
        return Some(open);
    }
    *sent() = Some(key);
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("DuoWave")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        // It never becomes the key window (`never_activates`): the first click is the click, so the buttons work.
        .accept_first_mouse(true)
        .resizable(false)
        .inner_size(STRIP.0, STRIP.1)
        .visible(false)
        .on_page_load(|_, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                RETELL.store(true, Ordering::SeqCst);
            }
        });
    // Windows and Linux: a window that never takes the focus (macOS: `never_activates`).
    #[cfg(not(target_os = "macos"))]
    let builder = builder.focusable(false);
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            app.state::<Arc<Gateway>>()
                .note(&format!("the voice strip did not open: {error}"));
            return None;
        }
    };
    if !never_activates(&window) {
        // Not a panel after all: at least it never becomes the key window.
        let _ = window.set_focusable(false);
    }
    above_the_menu_bar(&window);
    // The mouse goes through until it is over the island (`follow`).
    let _ = window.set_ignore_cursor_events(true);
    Some(window)
}

/// A click on the island must not bring DuoWave forward nor take the keyboard from the program the person types in.
/// A plain window cannot do that on macOS: any click in it activates its app, and tao's window becomes the key window
/// on a click (`canBecomeKeyWindow` is its `focusable`). A non-activating panel can, as drip's island is one. The strip's
/// window becomes such a panel in place: its class is swapped for a subclass of NSPanel that never becomes the key or
/// the main window, and the non-activating style is set (the technique of tauri-nspanel). Only when NSPanel keeps no
/// instance data of its own beyond NSWindow's, which is what makes the swap safe; otherwise it is left as it is and
/// false comes back. Called once, on the main thread, before the window is shown.
///
/// Such a window is hidden, never closed. By the time of the swap WebKit already watches it, so its class is AppKit's
/// own watching one (`NSKVONotifying_TaoWindow`), and the swap takes that away: when the window goes, NSWindow's
/// `dealloc` raises an Objective-C exception, which Rust cannot catch, and the app aborts (23.12, while an update was
/// being installed: screen.rs took the layer's window for one of its own).
#[cfg(target_os = "macos")]
pub(crate) fn never_activates(window: &tauri::WebviewWindow) -> bool {
    use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
    use objc2::{class, msg_send, sel};
    use std::sync::OnceLock;

    // NSWindowStyleMaskNonactivatingPanel.
    const NON_ACTIVATING: usize = 1 << 7;
    static PANEL: OnceLock<Option<&'static AnyClass>> = OnceLock::new();

    extern "C-unwind" fn never(_this: &AnyObject, _cmd: Sel) -> Bool {
        Bool::NO
    }
    let Some(panel) = *PANEL.get_or_init(|| {
        let base = class!(NSPanel);
        if base.instance_size() != class!(NSWindow).instance_size() {
            return None;
        }
        if let Some(made) = AnyClass::get(c"DuoWaveStripPanel") {
            return Some(made);
        }
        let mut builder = ClassBuilder::new(c"DuoWaveStripPanel", base)?;
        // SAFETY: both selectors take no arguments and return BOOL, as `never` does.
        unsafe {
            builder.add_method(sel!(canBecomeKeyWindow), never as extern "C-unwind" fn(_, _) -> _);
            builder.add_method(sel!(canBecomeMainWindow), never as extern "C-unwind" fn(_, _) -> _);
        }
        Some(builder.register())
    }) else {
        return false;
    };
    let Ok(ns_window) = window.ns_window() else {
        return false;
    };
    if ns_window.is_null() {
        return false;
    }
    // SAFETY: the strip's own NSWindow, alive while the Tauri window is, on the main thread. Its memory is at least as
    // large as a panel's (checked), and the panel subclass adds no data: AppKit reads only NSWindow's part of it.
    unsafe {
        let object = &*(ns_window as *const AnyObject);
        if object.class().instance_size() < panel.instance_size() {
            return false;
        }
        AnyObject::set_class(object, panel);
        let mask: usize = msg_send![object, styleMask];
        let _: () = msg_send![object, setStyleMask: mask | NON_ACTIVATING];
        // A panel hides when its app goes to the background, and DuoWave mostly is there.
        let _: () = msg_send![object, setHidesOnDeactivate: false];
        // A style set after the window was made may not reach the window server's own mark that keeps a click from
        // activating the app: it is set as well where AppKit has the method (private, guarded).
        let prevents = sel!(_setPreventsActivation:);
        let knows: bool = msg_send![object, respondsToSelector: prevents];
        if knows {
            let _: () = msg_send![object, _setPreventsActivation: true];
        }
    }
    true
}

/// Its style (`focusable(false)`) keeps a click from it, on Windows not its showing (`front_without_focus`).
#[cfg(not(target_os = "macos"))]
pub(crate) fn never_activates(_window: &tauri::WebviewWindow) -> bool {
    false
}

/// Over the menu bar and over a full-screen program too, on every desktop, out of the window cycle (macOS): the
/// island grows out of the notch, which lies in the menu bar.
#[cfg(target_os = "macos")]
pub(crate) fn above_the_menu_bar(window: &tauri::WebviewWindow) {
    // NSStatusWindowLevel: above the menu bar (NSMainMenuWindowLevel 24), below the screen saver.
    const STATUS_LEVEL: isize = 25;
    // canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary.
    const EVERYWHERE: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
    if let Ok(ns_window) = window.ns_window() {
        if !ns_window.is_null() {
            // SAFETY: the strip's own NSWindow, alive while the Tauri window is; called on the main thread.
            unsafe {
                let ns_window = &*(ns_window as *const objc2::runtime::AnyObject);
                let _: () = objc2::msg_send![ns_window, setLevel: STATUS_LEVEL];
                let _: () = objc2::msg_send![ns_window, setCollectionBehavior: EVERYWHERE];
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn above_the_menu_bar(_window: &tauri::WebviewWindow) {}

/// The window in the middle of the primary screen's top edge, at its one size, in front. Called when it shows and when
/// the screen changes, never while the island moves.
fn place(app: &AppHandle, port: u16, front: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(window) = window(&app, port) else { return };
        let (width, height) = STRIP;
        if !set_frame(&window, width, height) {
            let _ = window.set_size(LogicalSize::new(width, height));
            if let Some(monitor) = window.primary_monitor().ok().flatten() {
                let scale = monitor.scale_factor();
                let x = monitor.position().x + ((monitor.size().width as f64 - width * scale) / 2.0).round() as i32;
                let _ = window.set_position(PhysicalPosition::new(x, monitor.position().y));
            }
        }
        if front {
            front_without_focus(&window);
        }
    });
}

/// Size and place in one step (macOS: `setFrame:display:`), top middle of the primary screen. Two steps — a new size,
/// then the place — showed one frame with the window wider than its place: the island jumped and was cut (28.11, the
/// owner: «вместо красивого круга видно квадрат обрезанный»). Called on the main thread.
#[cfg(target_os = "macos")]
fn set_frame(window: &tauri::WebviewWindow, width: f64, height: f64) -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let Ok(ns_window) = window.ns_window() else {
        return false;
    };
    if ns_window.is_null() {
        return false;
    }
    // SAFETY: AppKit's own screen list and the strip's own NSWindow, alive while the Tauri window is; main thread.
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
        let width = width.min(frame.size.width);
        let origin = NSPoint::new(
            (frame.origin.x + (frame.size.width - width) / 2.0).round(),
            frame.origin.y + frame.size.height - height,
        );
        let rect = NSRect::new(origin, NSSize::new(width, height));
        let ns_window = &*(ns_window as *const AnyObject);
        let _: () = msg_send![ns_window, setFrame: rect, display: true];
    }
    true
}

#[cfg(not(target_os = "macos"))]
fn set_frame(_window: &tauri::WebviewWindow, _width: f64, _height: f64) -> bool {
    false
}

/// The strip comes over every window without becoming the key window or bringing the app forward (27.11, the trial of
/// main: `show()` made it the key window, and macOS brought DuoWave's main window forward with each key press). Its
/// clicks do not either (`never_activates`).
#[cfg(target_os = "macos")]
pub(crate) fn front_without_focus(window: &tauri::WebviewWindow) {
    match window.ns_window() {
        Ok(ns_window) if !ns_window.is_null() => {
            // SAFETY: the strip's own NSWindow, alive while the Tauri window is; called on the main thread.
            unsafe {
                let ns_window = &*(ns_window as *const objc2::runtime::AnyObject);
                let _: () = objc2::msg_send![ns_window, orderFrontRegardless];
            }
        }
        _ => {
            let _ = window.show();
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn front_without_focus(window: &tauri::WebviewWindow) {
    let show = || {
        let _ = window.show();
    };
    match window.hwnd() {
        Ok(handle) => duowave_screen::own_windows::show_without_keys(handle.0 as isize, show),
        Err(_) => duowave_screen::own_windows::stay_in_front(show),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn front_without_focus(window: &tauri::WebviewWindow) {
    let _ = window.show();
}

fn hide(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.hide();
        }
    });
}

/// Makes the strip's window (hidden) for a gateway, so its page runs and can say when there is something to show.
fn open_page(app: &AppHandle, port: u16) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let _ = window(&app, port);
    });
}

/// DuoWave's own window is in front: it shows the pill above its dock itself. Minimized, hidden or behind another
/// program's window, it is not (28.11, the owner minimized it and wanted the island).
fn main_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN).is_some_and(|main| {
        main.is_visible().unwrap_or(false)
            && !main.is_minimized().unwrap_or(false)
            && main.is_focused().unwrap_or(false)
    })
}

/// What the strip's loop keeps between its looks: what is on the screen now; the screen the window was last placed
/// on; the island's box on the desktop, and whether the window takes the mouse there now; what the page was told last,
/// and whether DuoWave's own window was in front then; whether Escape is the strip's now (registered while the island
/// is open).
#[derive(Default)]
struct Looking {
    shown: bool,
    placed_on: Option<Screen>,
    rect: Option<Rect>,
    taking: Option<bool>,
    told: Option<Told>,
    front: bool,
    escape_held: bool,
    /// The island was folded for a work that acts: once per work, a talk the person opens during it stays.
    folded_for_work: bool,
}

/// One look as the loop's timer asked for it: only where the mouse is, or all of it; the page's box, and whether the
/// strip is wanted (the box shown and «Остров вверху экрана» on).
#[derive(Debug, Clone, Copy)]
struct Tick {
    only_mouse: bool,
    fit: Fit,
    wanted: bool,
}

fn looking(state: &Mutex<Looking>) -> std::sync::MutexGuard<'_, Looking> {
    state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One look, on the main thread. Tauri's getters (where the mouse is, the screen, whether DuoWave's window is in
/// front) and the global Escape wait for the main thread when asked from any other: asked from a worker of the async
/// runtime they held it, and when the app was left, the main thread waited for the gateway to stop while the worker
/// waited for the main thread. Neither moved; the runtime's network and timers stood with that worker, the panel froze
/// and the app did not end (03.12, twice). Here they answer at once.
fn look(app: &AppHandle, port: u16, state: &mut Looking, tick: Tick) {
    let Tick {
        only_mouse,
        fit,
        wanted,
    } = tick;
    if !only_mouse {
        state.front = main_in_front(app);
        // The menu bar's height, read where AppKit wants it read.
        BAR.store(notch().bar.round() as u32, Ordering::SeqCst);
    }
    // The island open over another program: Escape and a click elsewhere fold it.
    let open = state.shown && fit.open && !state.front;
    if open != state.escape_held {
        hold_escape(app, open);
        state.escape_held = open;
    }
    // While ScreenWave acts, the island takes the mouse over its «Стоп» only (docs/plans/screenwave-look.md, decision 2):
    // every other click goes to the program under it (touch.rs). While Dexter presses, «Стоп» lets go of the mouse too,
    // so a press of the work under it reaches the program there.
    // It folds once as the work begins, quietly: a talk goes on folded, and one the person opens with the key during
    // the work stays open (16.12, check 26.4: the work's own clicks folded it and closed the microphone at once).
    // Between works a click beside folds it as before.
    let acting = crate::touch::acts();
    let clicked = CLICKED.swap(false, Ordering::SeqCst);
    if acting {
        if open && !state.folded_for_work {
            fold_quietly(app);
        }
        state.folded_for_work = true;
    } else {
        state.folded_for_work = false;
        if clicked && open {
            fold(app);
        }
    }
    // While Dexter presses, «Стоп» takes no mouse either: what lies under it is the work's to press, and its press is
    // not taken for one on DuoWave's own window (hands.rs).
    let area = state
        .rect
        .map(|rect| if acting { stop_of(rect, state.placed_on) } else { rect })
        .filter(|_| !(acting && crate::layer::dexter_acting()));
    let over = state.shown && area.is_some_and(|rect| mouse_over(app, rect));
    *takes() = if state.shown {
        area.zip(state.placed_on).map(|(rect, screen)| on_desktop(rect, screen))
    } else {
        None
    };
    // The window takes the mouse over the island only; everywhere else it goes through to the windows under it.
    if state.taking != Some(over) {
        if let Some(window) = app.get_webview_window(LABEL) {
            if window.set_ignore_cursor_events(!over).is_ok() {
                state.taking = Some(over);
            }
        }
    }
    let now = Told {
        front: state.front,
        over,
        bar: BAR.load(Ordering::SeqCst),
    };
    let reloaded = RETELL.swap(false, Ordering::SeqCst);
    if reloaded || state.told != Some(now) {
        tell(app, now);
        state.told = Some(now);
    }
    if only_mouse {
        return;
    }
    if wanted {
        let screen = primary_screen(app);
        if !state.shown || state.placed_on != screen {
            // Another screen: `window` reads its notch again, and the page reloads with it.
            place(app, port, !state.shown);
            state.placed_on = screen;
        }
        // The island's box only moves where the window takes the mouse: the window stays.
        state.rect = screen.map(|screen| rect_of(screen, fit));
        state.shown = true;
    } else if state.shown {
        hide(app);
        state.shown = false;
        state.taking = None;
    }
}

/// Follows the gateway's strip: the page's pill box and the page's «open DuoWave»; and tells the page whether DuoWave's
/// own window is in front and whether the mouse is over the strip. The person's × is the page's own: the pill folds
/// back into the line, the window stays.
pub fn follow(app: &AppHandle) {
    let app = app.clone();
    let generation = Arc::new(AtomicUsize::new(0));
    let _ = app.run_on_main_thread(watch_clicks);
    std::thread::spawn(move || {
        let mut seen: Option<usize> = None;
        loop {
            std::thread::sleep(Duration::from_millis(700));
            let gateway = app.state::<Arc<Gateway>>();
            let core = gateway.app();
            let now = core.as_ref().map(|core| Arc::as_ptr(core) as usize);
            if now == seen {
                continue;
            }
            seen = now;
            let mine = generation.fetch_add(1, Ordering::SeqCst) + 1;
            hide(&app);
            // The gateway stopped in the middle of a work: its layer must not stay over the screen.
            crate::layer::put_away(&app);
            let Some(core) = core else { continue };
            let port = gateway.status().port;
            let settings = core.settings.clone();
            open_page(&app, port);
            let (app, generation) = (app.clone(), generation.clone());
            tauri::async_runtime::spawn(async move {
                let (mut fits, mut asked) = (bus().fits(), bus().panel_asked());
                let mut looks = tokio::time::interval(LOOK_EVERY);
                let mut mouse = tokio::time::interval(MOUSE_EVERY);
                mouse.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                let state = Arc::new(Mutex::new(Looking::default()));
                // A look sent to the main thread and not made yet: no other is sent meanwhile (the main thread may be
                // busy, leaving the app), and this loop never waits for it.
                let waiting = Arc::new(AtomicBool::new(false));
                loop {
                    let mut only_mouse = false;
                    tokio::select! {
                        changed = fits.changed() => {
                            if changed.is_err() {
                                return;
                            }
                        }
                        changed = asked.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            let app = app.clone();
                            let _ = app.clone().run_on_main_thread(move || crate::show_window(&app));
                            continue;
                        }
                        _ = looks.tick() => {}
                        _ = mouse.tick() => only_mouse = true,
                    }
                    if generation.load(Ordering::SeqCst) != mine {
                        let (on_main, state) = (app.clone(), state.clone());
                        let _ = app.run_on_main_thread(move || {
                            let mut state = looking(&state);
                            if state.escape_held {
                                hold_escape(&on_main, false);
                                state.escape_held = false;
                            }
                        });
                        return;
                    }
                    if waiting.swap(true, Ordering::SeqCst) {
                        continue;
                    }
                    let fit = *fits.borrow();
                    let wanted = !only_mouse && fit.shown && {
                        let voice: TalkVoice = settings.get(&TALK_VOICE, None).unwrap_or_default();
                        // While a screen work acts or asks, its island with «Стоп» shows whatever «Остров вверху
                        // экрана» says (fix 28 of docs/plans/continuous-talk-b9-fixes.md).
                        voice.strip || crate::touch::wants_island()
                    };
                    let tick = Tick {
                        only_mouse,
                        fit,
                        wanted,
                    };
                    let (on_main, state, done) = (app.clone(), state.clone(), waiting.clone());
                    let sent = app.run_on_main_thread(move || {
                        look(&on_main, port, &mut looking(&state), tick);
                        done.store(false, Ordering::SeqCst);
                    });
                    if sent.is_err() {
                        waiting.store(false, Ordering::SeqCst);
                    }
                }
            });
        }
    });
}
